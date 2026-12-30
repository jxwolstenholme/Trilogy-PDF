//! A measurement's figure moved and turned by hand: under Select it is dragged by its text, and turned by the round handle
//! above it once its measurement is selected.

use craft::behavior::kurbo::Point;
use craft::behavior::{Cursor, CursorIcon};
use craft::ui::canvas::ToolContext;
use craft::ui::primitives::{Draw, PaintShape, StrokeWidth};
use egui::Pos2;
use pdfcraft_engine::{Document, FigureBox};

use super::Edit;
use super::bridge::PageMap;

/// How far above the figure its handle is, in screen points.
const STEM: f32 = 20.0;
/// How near the handle a press takes it, in screen points.
const REACH: f32 = 9.0;
/// A figure turned this near to level or upright, in degrees, is made so.
const NEAR: f64 = 3.0;
/// The steps a figure turns by with Shift held, in degrees.
const STEP: f64 = 15.0;

/// A figure under the pointer's gesture.
#[derive(Clone, Copy, Debug)]
struct Held {
    key: (usize, usize),
    was: FigureBox,
    now: FigureBox,
    /// Where it was taken, in user space; `None` for the handle, which turns it.
    from: Option<[f64; 2]>,
    /// Where the button went down, until the pointer has left it by enough to be a drag.
    pressed: Option<Pos2>,
}

/// The figures of the pages in view, and the one being moved.
#[derive(Default)]
pub(crate) struct FigureView {
    /// The edit generation and the pages `found` is of.
    of: Option<(u64, Vec<usize>)>,
    found: Vec<((usize, usize), FigureBox)>,
    held: Option<Held>,
    edit: Option<Edit>,
}

impl FigureView {
    /// Look up the figures on `pages` again if the document or the pages in view changed.
    pub(crate) fn refresh(&mut self, doc: &Document, pages: impl Iterator<Item = usize>) {
        let of = (doc.edit_generation(), pages.collect::<Vec<_>>());
        if self.of.as_ref() == Some(&of) {
            return;
        }
        let hidden = |key: (usize, usize)| doc.info.annotations.iter().any(|a| (a.page, a.index) == key && a.on_hidden_layer(&doc.info));
        self.found = of.1.iter().flat_map(|&page| doc.figure_boxes(page).into_iter().map(move |(index, at)| ((page, index), at))).collect();
        self.found.retain(|(key, _)| !hidden(*key));
        self.of = Some(of);
    }

    /// The layers changed: the figures on them come and go.
    pub(crate) fn forget(&mut self) {
        self.of = None;
    }

    fn of(&self, key: (usize, usize)) -> Option<FigureBox> {
        self.found.iter().find(|(k, _)| *k == key).map(|(_, at)| *at)
    }

    /// The figure on `page` drawn last under the user-space point `at`.
    fn under(&self, page: usize, at: [f64; 2], slack: f64) -> Option<((usize, usize), FigureBox)> {
        self.found.iter().filter(|((p, _), f)| *p == page && f.contains(at, slack)).max_by_key(|((_, i), _)| *i).copied()
    }

    /// What a press at `pos` takes, `selected` being the one comment selected.
    fn target(&self, map: &PageMap<'_>, selected: Option<(usize, usize)>, pos: Pos2) -> Option<Held> {
        if let Some(key) = selected
            && let Some(was) = self.of(key)
            && handle(map, key.0, &was).is_some_and(|(_, knob)| knob.distance(pos) <= REACH)
        {
            return Some(Held { key, was, now: was, from: None, pressed: Some(pos) });
        }
        let page = map.page_at(point(pos))?;
        let at = user(map, page, pos)?;
        let (key, was) = self.under(page, at, user_len(map, page, 2.0))?;
        // The corners of the measurement that is selected come before its figure.
        let corner = |p: &[f32; 2]| screen(map, page, p.map(f64::from)).is_some_and(|c| c.distance(pos) <= 6.0);
        let own = map.info.annotations.iter().find(|a| (a.page, a.index) == key)?;
        (selected != Some(key) || !own.points.iter().any(corner)).then_some(Held { key, was, now: was, from: Some(at), pressed: Some(pos) })
    }

    /// A press at `pos`: the comment whose figure it took, to be selected.
    pub(super) fn press(&mut self, map: &PageMap<'_>, selected: Option<(usize, usize)>, pos: Pos2) -> Option<(usize, usize)> {
        self.held = self.target(map, selected, pos);
        self.held.map(|h| h.key)
    }

    pub(super) fn holds(&self) -> bool {
        self.held.is_some()
    }

    pub(super) fn drag(&mut self, map: &PageMap<'_>, pos: Pos2, slop: f32, steps: bool) {
        let Some(held) = self.held.as_mut() else { return };
        if held.pressed.is_some_and(|at| at.distance(pos) <= slop) {
            return;
        }
        held.pressed = None;
        let Some(at) = user(map, held.key.0, pos) else { return };
        let middle = held.was.center;
        match held.from {
            Some(from) => held.now.center = [middle[0] + at[0] - from[0], middle[1] + at[1] - from[1]],
            None => {
                // The handle is above the figure, a quarter turn on from the way it reads.
                let towards = (at[1] - middle[1]).atan2(at[0] - middle[0]).to_degrees() - 90.0;
                if towards.is_finite() {
                    held.now.angle = snapped(towards, steps);
                }
            }
        }
    }

    pub(super) fn release(&mut self, map: &PageMap<'_>) {
        let Some(Held { key: (page, index), was, now, from, .. }) = self.held.take() else { return };
        if was == now {
            return;
        }
        let turn = map.info.pages.get(page).map_or(0.0, |p| f64::from(p.rotation));
        // Turned about its middle, which stays where it is.
        let angle = from.is_none().then_some(now.angle - turn);
        self.edit = Some(Edit::PlaceFigure { page, index, center: Some(now.center), angle });
    }

    pub(super) fn cancel(&mut self) {
        self.held = None;
    }

    pub(super) fn take_edit(&mut self) -> Option<Edit> {
        self.edit.take()
    }

    pub(super) fn cursor(&self, map: &PageMap<'_>, selected: Option<(usize, usize)>, pos: Option<Pos2>) -> Option<Cursor> {
        let held = self.held.is_some();
        let over = self.held.or_else(|| self.target(map, selected, pos?))?;
        Some(Cursor::System(match over.from {
            Some(_) => CursorIcon::Move,
            None if held => CursorIcon::Grabbing,
            None => CursorIcon::Grab,
        }))
    }

    /// The frame and the handle of the selected measurement's figure, where they are during a drag.
    pub(super) fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>, map: &PageMap<'_>, selected: Option<(usize, usize)>) {
        let Some(style) = cx.style() else { return };
        let Some((page, at)) = self.held.map(|h| (h.key.0, h.now)).or_else(|| selected.and_then(|key| Some((key.0, self.of(key)?)))) else { return };
        let accent = style.color(style.tokens.color.accent.solid);
        let mut frame: Vec<Pos2> = at.corners().iter().filter_map(|c| screen(map, page, *c)).collect();
        frame.extend(frame.first().copied());
        draw.dashed(&frame, draw.dashes(), StrokeWidth::Thin, accent);
        if let Some((foot, knob)) = handle(map, page, &at) {
            draw.stroke(&PaintShape::Path(vec![foot, knob]), StrokeWidth::Thin, accent);
            draw.fill(&PaintShape::Circle(knob, 5.0), accent);
        }
    }
}

fn point(pos: Pos2) -> Point {
    Point::new(f64::from(pos.x), f64::from(pos.y))
}

fn user(map: &PageMap<'_>, page: usize, pos: Pos2) -> Option<[f64; 2]> {
    Some(map.to_user(page, map.to_page(page, point(pos))?))
}

fn screen(map: &PageMap<'_>, page: usize, at: [f64; 2]) -> Option<Pos2> {
    map.to_screen(page, map.to_doc(page, at))
}

/// A length on screen in the user space of `page`.
fn user_len(map: &PageMap<'_>, page: usize, len: f32) -> f64 {
    let (o, p) = (map.to_user(page, Point::ZERO), map.to_user(page, Point::new(map.doc_len(len), 0.0)));
    (p[0] - o[0]).hypot(p[1] - o[1])
}

/// Where the handle's stem leaves the figure, and the handle, on screen.
fn handle(map: &PageMap<'_>, page: usize, at: &FigureBox) -> Option<(Pos2, Pos2)> {
    let top = at.half[1];
    Some((screen(map, page, at.at(0.0, top))?, screen(map, page, at.at(0.0, top + user_len(map, page, STEM)))?))
}

/// The angle a figure is given for one the handle points at: in steps, or whole degrees that keep to level and upright.
fn snapped(angle: f64, steps: bool) -> f64 {
    if steps {
        return (angle / STEP).round() * STEP;
    }
    let square = (angle / 90.0).round() * 90.0;
    if (angle - square).abs() <= NEAR { square } else { angle.round() }
}
