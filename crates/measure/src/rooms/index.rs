//! A grid over line pieces, to find those near a point or along a line without looking at them all.
use super::TooMany;
use super::steps::Steps;
use crate::Point;

/// The most cells along a side.
const SIDE: usize = 1024;
/// The most entries the cells hold together.
const MAX_ENTRIES: usize = 16_000_000;

pub(super) type Piece = [Point; 2];

#[derive(Default)]
pub(super) struct Index {
    origin: Point,
    cell: f64,
    cols: usize,
    rows: usize,
    /// Per cell, where its pieces start in `items`; one more entry than cells.
    start: Vec<u32>,
    items: Vec<u32>,
    /// How far from a line its pieces are still found.
    pad: f64,
    steps: Steps,
}

impl Index {
    /// An index that finds a piece from as far as `pad` away.
    pub fn new(pieces: &[Piece], pad: f64, steps: &Steps) -> Result<Self, TooMany> {
        let mut low = [f64::MAX; 2];
        let mut high = [f64::MIN; 2];
        for [x, y] in pieces.iter().flatten() {
            low = [low[0].min(*x), low[1].min(*y)];
            high = [high[0].max(*x), high[1].max(*y)];
        }
        if pieces.is_empty() {
            return Ok(Self { steps: steps.clone(), ..Self::default() });
        }
        let (w, h) = (high[0] - low[0] + 4.0 * pad, high[1] - low[1] + 4.0 * pad);
        let cell = (w * h / pieces.len() as f64).sqrt().max(w.max(h) / SIDE as f64).max(pad * 2.0).max(1e-9);
        let count = |extent: f64| ((extent / cell) as usize).min(SIDE).saturating_add(1);
        let mut index = Self {
            origin: [low[0] - 2.0 * pad, low[1] - 2.0 * pad],
            cell,
            cols: count(w),
            rows: count(h),
            start: Vec::new(),
            items: Vec::new(),
            pad,
            steps: steps.clone(),
        };
        let mut counts = vec![0u32; index.cols.saturating_mul(index.rows).saturating_add(1)];
        let mut entries = 0usize;
        for &piece in pieces {
            index.along(piece, |at| {
                entries = entries.saturating_add(1);
                if let Some(n) = counts.get_mut(at) {
                    *n = n.saturating_add(1);
                }
                true
            });
            if entries > MAX_ENTRIES || !steps.take(4) {
                return Err(TooMany);
            }
        }
        let mut sum = 0u32;
        for n in &mut counts {
            let own = *n;
            *n = sum;
            sum = sum.saturating_add(own);
        }
        let mut next = counts.clone();
        let mut items = vec![0u32; sum as usize];
        for (i, &piece) in pieces.iter().enumerate() {
            index.along(piece, |at| {
                if let Some(slot) = next.get_mut(at) {
                    if let Some(item) = items.get_mut(*slot as usize) {
                        *item = i as u32;
                    }
                    *slot = slot.saturating_add(1);
                }
                true
            });
        }
        index.start = counts;
        index.items = items;
        Ok(index)
    }

    fn clamped(&self, v: f64, axis: usize) -> usize {
        let (origin, most) = if axis == 0 { (self.origin[0], self.cols) } else { (self.origin[1], self.rows) };
        // A cast from a negative number gives 0.
        (((v - origin) / self.cell) as usize).min(most.saturating_sub(1))
    }

    /// Visit the cells within the pad of `piece`, column by column in its direction, until `visit` returns false.
    fn along(&self, [a, b]: Piece, mut visit: impl FnMut(usize) -> bool) {
        let pad = self.pad;
        let (c0, c1) = (self.clamped(a[0].min(b[0]) - pad, 0), self.clamped(a[0].max(b[0]) + pad, 0));
        let slope = if (b[0] - a[0]).abs() < 1e-12 { None } else { Some((b[1] - a[1]) / (b[0] - a[0])) };
        let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
        let backwards = a[0] > b[0];
        for step in 0..=c1.saturating_sub(c0) {
            let c = if backwards { c1.saturating_sub(step) } else { c0.saturating_add(step) };
            let (mut low, mut high) = (y0, y1);
            if let Some(slope) = slope {
                let left = self.origin[0] + c as f64 * self.cell - pad;
                let at = |x: f64| a[1] + (x - a[0]) * slope;
                let (p, q) = (at(left), at(left + self.cell + 2.0 * pad));
                low = low.max(p.min(q));
                high = high.min(p.max(q));
            }
            for r in self.clamped(low - pad, 1)..=self.clamped(high + pad, 1) {
                if !visit(r.saturating_mul(self.cols).saturating_add(c)) {
                    return;
                }
            }
        }
    }

    fn cell_items(&self, at: usize) -> &[u32] {
        let (Some(&from), Some(&to)) = (self.start.get(at), self.start.get(at.saturating_add(1))) else { return &[] };
        self.items.get(from as usize..to as usize).unwrap_or_default()
    }

    pub fn steps(&self) -> &Steps {
        &self.steps
    }

    pub fn cells(&self) -> impl Iterator<Item = &[u32]> + '_ {
        (0..self.start.len().saturating_sub(1)).map(|at| self.cell_items(at))
    }

    /// Visit what may be within the pad of the line `probe`; a piece can come up more than once.
    pub fn near(&self, probe: Piece, mut visit: impl FnMut(usize)) {
        if self.items.is_empty() {
            return;
        }
        self.along(probe, |at| {
            let items = self.cell_items(at);
            let more = self.steps.take(items.len().saturating_add(1));
            if more {
                items.iter().for_each(|&i| visit(i as usize));
            }
            more
        });
    }

    /// Visit what may be left of `from` at its height, nearest cells first, until `visit` returns the x of a hit: the
    /// search then ends with the cell the hit is in.
    pub fn leftwards(&self, from: Point, mut visit: impl FnMut(usize) -> Option<f64>) {
        if self.items.is_empty() {
            return;
        }
        let r = self.clamped(from[1], 1);
        let mut hit = f64::MIN;
        for c in (0..=self.clamped(from[0], 0)).rev() {
            if hit > self.origin[0] + (c as f64 + 1.0) * self.cell {
                return;
            }
            let items = self.cell_items(r.saturating_mul(self.cols).saturating_add(c));
            if !self.steps.take(items.len().saturating_add(1)) {
                return;
            }
            for &i in items {
                if let Some(x) = visit(i as usize) {
                    hit = hit.max(x);
                }
            }
        }
    }
}
