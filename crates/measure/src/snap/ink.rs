//! How drawn lines are painted, as far as it tells a wall from a grid line or a mask.
use pdfcraft_content::{Matrix, Op};
use pdfcraft_cos::Object;

use crate::Point;

/// Brighter than this can't be told from the paper.
const PAPER: f32 = 0.97;

/// How a path is painted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub stroked: bool,
    pub dashed: bool,
    /// The line width in user space; 0 for a path that is only filled.
    pub width: f32,
    /// How bright the fill is, from 0 (black) to 1 (white); `None` without a fill.
    pub fill: Option<f32>,
    /// Painted like the paper: a mask behind a text, or the page's background.
    pub invisible: bool,
}

/// The parts of the graphics state [`Look`] is made from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ink {
    width: f32,
    dashed: bool,
    stroke: f32,
    fill: f32,
}
impl Default for Ink {
    fn default() -> Self {
        Self { width: 1.0, dashed: false, stroke: 0.0, fill: 0.0 }
    }
}
impl Ink {
    /// Follow an operator that changes the pen or the brush; any other does nothing.
    pub fn set(&mut self, op: &str, given: &Op) {
        match op {
            "w" => {
                if let Some([w]) = given.nums::<1>() {
                    self.width = (w as f32).abs();
                }
            }
            "d" => {
                let on = |o: &Object| o.as_f64().is_some_and(|v| v > 0.0);
                self.dashed = given.operands.first().and_then(Object::as_array).is_some_and(|a| a.iter().any(on));
            }
            "G" | "RG" | "K" | "SC" | "SCN" => self.stroke = brightness(given),
            "g" | "rg" | "k" | "sc" | "scn" => self.fill = brightness(given),
            "CS" => self.stroke = 0.0,
            "cs" => self.fill = 0.0,
            _ => {}
        }
    }
    /// What the painting operator `op` makes of a path.
    pub fn look(&self, op: &str, m: Matrix) -> Look {
        let stroked = matches!(op, "S" | "s" | "B" | "B*" | "b" | "b*");
        let filled = !matches!(op, "S" | "s");
        let (ox, oy) = m.apply(0.0, 0.0);
        let (ax, ay) = m.apply(1.0, 0.0);
        let (bx, by) = m.apply(0.0, 1.0);
        let across = ((ax - ox) * (by - oy) - (ay - oy) * (bx - ox)).abs().sqrt();
        Look {
            stroked,
            dashed: stroked && self.dashed,
            width: if stroked { self.width * across as f32 } else { 0.0 },
            fill: filled.then_some(self.fill),
            invisible: !(stroked && self.stroke <= PAPER || filled && self.fill <= PAPER),
        }
    }
}

/// The brightness of the colour an operator sets: a pattern counts as mid grey.
fn brightness(op: &Op) -> f32 {
    let v: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).map(|v| v.clamp(0.0, 1.0)).collect();
    let bright = match v.as_slice() {
        [g] => *g,
        [r, g, b] => 0.3 * r + 0.59 * g + 0.11 * b,
        [c, m, y, k] => (1.0 - k) * (1.0 - (0.3 * c + 0.59 * m + 0.11 * y)),
        _ => 0.5,
    };
    bright as f32
}

/// The box round what a clipping path lets show, in user space: all of it for an upright rectangle, a little more
/// than it for any other shape. `None` lets everything show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Clip(Option<[Point; 2]>);
impl Clip {
    /// What holds once a path of these segments has been painted: clipped to it as well if it `clips`, which is then done.
    pub fn after(self, clips: &mut bool, path: &[[f32; 4]]) -> Self {
        if !std::mem::take(clips) {
            return self;
        }
        self.within(path.iter().flat_map(|s| [[s[0], s[1]], [s[2], s[3]]]).map(|p| p.map(f64::from)))
    }
    /// Clipped to the box round `points` as well; no points let nothing show.
    pub fn within(self, points: impl IntoIterator<Item = Point>) -> Self {
        let [mut low, mut high] = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for p in points {
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        }
        if let Some([l, h]) = self.0 {
            low = [low[0].max(l[0]), low[1].max(l[1])];
            high = [high[0].min(h[0]), high[1].min(h[1])];
        }
        Self(Some([low, high]))
    }
    /// What shows of a line. One along the edge of the box does.
    pub fn shown(self, line: [Point; 2]) -> Option<[Point; 2]> {
        const EDGE: f64 = 0.01;
        let Some([low, high]) = self.0 else { return Some(line) };
        if low[0] > high[0] || low[1] > high[1] {
            return None;
        }
        crate::rooms::clip(line, [low.map(|v| v - EDGE), high.map(|v| v + EDGE)])
    }
}
