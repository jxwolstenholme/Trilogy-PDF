//! Where the columns of unruled text lie: the gutters no text crosses, and which column a piece
//! of text belongs to.

use super::value::is_figure;
use super::words::{Chunk, Rect};

/// More columns than this on one page is not a table.
const MAX_COLUMNS: usize = 256;
/// Lines compared with a piece of text to tell whether it spans columns.
const SPAN_SAMPLE: usize = 40;

/// Whether `c` lies over several cells of most of the other lines: a heading merged over its
/// sub-headings, a sentence under the table.
fn spans(c: &Chunk, own: usize, lines: &[Vec<&Chunk>], step: usize) -> bool {
    let (mut over, mut seen) = (0usize, 0usize);
    for (_, l) in lines.iter().enumerate().step_by(step).filter(|(i, _)| *i != own) {
        seen += 1;
        // A line's pieces are in order, so only the first ones past its left end can lie under it.
        let from = l.partition_point(|o| o.rect[2] <= c.rect[0]);
        over += usize::from(l.get(from + 1).is_some_and(|o| o.rect[0] < c.rect[2]));
    }
    seen > 0 && over * 2 >= seen
}

/// The gutters between the columns `lines` (each one text line's pieces) line up in, as the x
/// each column ends at. `figures_only` is for text a ruled cell already holds: there only
/// figures side by side in most lines are columns.
pub(super) fn gutters(lines: &[Vec<&Chunk>], h: f64, figures_only: bool) -> Vec<f64> {
    // A line of one piece shows no gap: a title, a wrapped line, a long note.
    let rows: Vec<Vec<&Chunk>> = lines.iter().filter(|l| l.len() > 1).cloned().collect();
    if rows.is_empty() {
        return Vec::new();
    }
    let step = rows.len().div_ceil(SPAN_SAMPLE).max(1);
    let solid: Vec<[f64; 2]> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.iter().map(move |c| (i, *c)))
        .filter(|(i, c)| !spans(c, *i, &rows, step))
        .map(|(_, c)| [c.rect[0], c.rect[2]])
        .collect();
    // How many pieces cover each stretch between two edges.
    let mut edges: Vec<(f64, i64)> = solid.iter().flat_map(|s| [(s[0], 1), (s[1], -1)]).collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    let allowed = if rows.len() >= 4 { (rows.len() as i64 / 10).max(1) } else { 0 };
    let mut open: Vec<(f64, f64, i64)> = Vec::new();
    let mut cover = 0i64;
    for pair in edges.windows(2) {
        let [(a, d), (b, _)] = pair else { continue };
        cover += d;
        if b > a {
            open.push((*a, *b, cover));
        }
    }
    let mut cuts: Vec<f64> = Vec::new();
    let mut k = 0;
    while let Some(&(from, ..)) = open.get(k) {
        // The stretches in a row that few pieces cover.
        let run: Vec<(f64, f64, i64)> = open.iter().skip(k).take_while(|s| s.2 <= allowed).copied().collect();
        if run.is_empty() {
            k += 1;
            continue;
        }
        k += run.len();
        let clear: Vec<&(f64, f64, i64)> = run.iter().filter(|s| s.2 == 0 && s.1 - s.0 >= 0.25 * h).collect();
        if clear.is_empty() {
            // One long text runs over the gutter: still a gutter when it goes right across.
            let to = run.last().map_or(from, |s| s.1);
            let inside = solid.iter().any(|s| s[0] < to && s[1] > from && (s[0] > from - 0.5 * h || s[1] < to + 0.5 * h));
            if !inside && to - from >= 0.25 * h {
                cuts.push((from + to) / 2.0);
            }
        } else {
            cuts.extend(clear.iter().map(|s| (s.0 + s.1) / 2.0));
        }
    }
    if cuts.len() >= MAX_COLUMNS {
        return Vec::new();
    }
    if figures_only {
        cuts.retain(|&x| {
            let (mut both, mut with_text) = (0usize, 0usize);
            for l in lines.iter().filter(|l| !l.is_empty()) {
                with_text += 1;
                let left = l.iter().rfind(|c| c.rect[2] <= x).is_some_and(|c| is_figure(&c.text));
                let right = l.iter().find(|c| c.rect[0] >= x).is_some_and(|c| is_figure(&c.text));
                both += usize::from(left && right);
            }
            both >= 2 && both * 5 >= with_text * 3
        });
    }
    cuts
}

/// A column: the stretch of the page it takes, the ruled column it is in, and the stretch its
/// own text fills.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    pub from: f64,
    pub to: f64,
    pub slab: usize,
    pub text: Option<[f64; 2]>,
}

impl Column {
    /// How much of the narrower of `r` and this column's text the two share, 0 to 1.
    pub(super) fn shared(&self, r: &Rect) -> f64 {
        let [a, b] = self.text.unwrap_or([self.from, self.to]);
        let least = (b - a).min(r[2] - r[0]).max(0.1);
        ((b.min(r[2]) - a.max(r[0])) / least).clamp(0.0, 1.0)
    }

    fn holds(&self, r: &Rect) -> bool {
        self.from <= r[0] && r[2] <= self.to
    }
}

/// The columns (indices into `columns`, within `allowed`) that the pieces of one line go in,
/// left to right. A piece over several columns goes in the first; a figure in the one it sits
/// in. `merged` is for a ruled cell that covers several columns.
pub(super) fn place(chunks: &[Chunk], columns: &[Column], allowed: std::ops::Range<usize>, merged: bool) -> Vec<usize> {
    let first = allowed.start;
    if allowed.len() <= 1 {
        return vec![first; chunks.len()];
    }
    let own: Vec<(usize, &Column)> = columns.iter().enumerate().filter(|(i, _)| allowed.contains(i)).collect();
    if let (true, [only]) = (merged, chunks)
        && !is_figure(&only.text)
    {
        return vec![first];
    }
    let mut out: Vec<usize> = Vec::with_capacity(chunks.len());
    for c in chunks {
        let after = out.last().map_or(first, |l| l + 1);
        let best = |from: usize| {
            own.iter()
                .filter(|(i, _)| *i >= from)
                .map(|(i, col)| (*i, col.shared(&c.rect)))
                .filter(|(_, s)| *s > 0.0)
                .reduce(|a, b| if b.1 > a.1 { b } else { a })
                .map(|(i, _)| i)
        };
        let inside = own.iter().find(|(_, col)| col.holds(&c.rect)).map(|(i, _)| *i);
        let middle = (c.rect[0] + c.rect[2]) / 2.0;
        let nearest = || own.iter().take_while(|(i, col)| *i == first || col.from <= middle).last().map_or(first, |(i, _)| *i);
        let covered = || own.iter().find(|(i, col)| *i >= after && col.shared(&c.rect) >= 0.4).map(|(i, _)| *i);
        let at = match inside {
            Some(i) => i,
            None if is_figure(&c.text) => best(first).unwrap_or_else(nearest),
            None => covered().or_else(|| best(after)).unwrap_or_else(nearest),
        };
        out.push(at);
    }
    out
}
