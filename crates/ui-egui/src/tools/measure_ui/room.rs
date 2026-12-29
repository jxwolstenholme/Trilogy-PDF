//! Room area: click in a room, look at the outline found for it, then add it or drop it.
use super::{MeasureTool, MeasureView, area_style};
use craft::host::{
    Host, Wake,
    queue::{JobQueue, Priority, QueueOptions},
};
use craft::theme::variant::Tone;
use craft::ui::{
    buttons::Button,
    canvas::{ToolAction, ToolContext, ToolPointer},
    choice::Checkbox,
    contract::{Bind, Props as _, Show as _, ShowContainer as _},
    form::Field,
    layout_components::Row,
    notices::Notice,
    primitives::{Draw, HAlign, PaintShape, StrokeWidth, TextRun, glyph},
    text::NumberField,
};
use pdfcraft_engine::{
    Document, Edit, FoundRoom, RoomSearch,
    measure::{
        self, Point,
        length::LengthUnit,
        rooms::{DEFAULT_GAP, Doubt, NoRoom, Options},
        snap::Geometry,
    },
};
use std::sync::Arc;

/// A search: where, for what, and in which state of the document.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    page: usize,
    at: Point,
    options: Options,
    drawing: Drawing,
}
/// The state of a document and of its layers.
type Drawing = (u64, u64);
fn drawing(doc: &Document) -> Drawing {
    (doc.edit_generation(), doc.layers_shown())
}
type Answer = (Ask, RoomSearch);

/// What the Room area tool is at.
pub struct RoomState {
    /// The widest opening closed, in metres.
    gap: f64,
    /// Take columns and other closed shapes off the area.
    pub(crate) cut_out: bool,
    /// Take single lines for walls from the start.
    pub(crate) single_lines: bool,
    /// The queue that looks for rooms away from the window, which a dense drawing would hold up.
    searches: Option<JobQueue<(), Answer>>,
    /// The search the person is waiting for or has the answer to.
    wanted: Option<Ask>,
    /// Where the last click was, to look there again with other settings.
    last: Option<(usize, Point)>,
    /// The search under way; its answer is dropped when it isn't the one wanted any more.
    running: Option<Ask>,
    /// The lines of a page in a state of the document, from the last search.
    lines: Option<(usize, Drawing, Arc<Geometry>)>,
    found: Option<FoundRoom>,
    /// What `MeasureView::reading` was worked out with: cut-outs, deduction.
    read_with: Option<(bool, bool)>,
}
impl Default for RoomState {
    fn default() -> Self {
        Self {
            gap: DEFAULT_GAP,
            cut_out: false,
            single_lines: false,
            searches: None,
            wanted: None,
            last: None,
            running: None,
            lines: None,
            found: None,
            read_with: None,
        }
    }
}
impl RoomState {
    /// Whether a room is shown or waited for.
    pub(super) fn under_way(&self) -> bool {
        self.found.is_some() || self.wanted.is_some()
    }
    /// Forget the room shown or waited for.
    pub(super) fn drop_room(&mut self) {
        self.wanted = None;
        self.last = None;
        self.found = None;
        self.read_with = None;
    }
    pub(crate) fn found(&self) -> Option<&FoundRoom> {
        self.found.as_ref()
    }
    fn searching(&self) -> bool {
        self.wanted.is_some() && self.found.is_none() && self.running.is_some()
    }
    /// Build the queue of searches on first use.
    pub(super) fn prepare(&mut self, host: &Host, wake: &Wake) {
        let options = QueueOptions { name: "measure-room", ..QueueOptions::default() };
        self.searches.get_or_insert_with(|| JobQueue::new(host.jobs_shared().clone(), wake.clone(), options));
    }
}

fn why(e: NoRoom) -> &'static str {
    match e {
        NoRoom::NoLines => tl!("This drawing has no lines to follow, as on a scan. Use the Area tool and click the corners."),
        NoRoom::Open => tl!(
            "The room isn't closed: there is an opening wider than the largest one closed, or a gap in the walls. Try a wider opening, or use the Area tool."
        ),
        NoRoom::SheetEdge => tl!("That is outside the building or open to the edge of the sheet. Click inside a room."),
        NoRoom::OnWall => {
            tl!("That is on a line, inside a wall or on something in the room, such as a column. Click in the open part of the room.")
        }
        NoRoom::TooBusy => tl!("The drawing is too busy here to be sure of the room. Use the Area tool and click the corners."),
        NoRoom::TooMany => tl!("There are too many lines here to follow (the limit is 300,000). Use the Area tool."),
        NoRoom::Unclear => tl!("The outline can't be told from the lines here. Use the Area tool."),
        NoRoom::NoScale => tl!("Set the scale of this page first, so the room can be measured."),
        NoRoom::NoPage => tl!("The page can't be read."),
        NoRoom::BadGap => tl!("The widest opening must be from 0 to 20 metres."),
    }
}

fn doubt(d: Doubt) -> &'static str {
    match d {
        Doubt::CheckEdge => {
            tl!("Part of the outline follows no wall and closes no doorway. Check this edge, which is marked on the page.")
        }
        Doubt::SingleLines => {
            tl!("Single lines were taken for walls, because nothing else closes the room. Check that the outline follows walls and not a grid line.")
        }
        Doubt::LinesInside => {
            tl!("There are lines inside the outline that could be walls. If one of them is a wall, the room is smaller than this.")
        }
        Doubt::CloseLines => tl!(
            "Two lines close together across the room were taken for a wall. If they are pipes, a screen or the front of a row of cubicles, the room is larger than this."
        ),
        Doubt::FreeStanding => tl!("Something that stands on its own was taken for a wall. If it is furniture, the room is larger than this."),
        Doubt::WideOpening => {
            tl!("The outline runs on through an opening wider than the widest one closed. If that is where the room ends, it is smaller than this.")
        }
        Doubt::Small => tl!("This is small enough to be a cupboard, a shaft or a piece of furniture. Check that it is the space you meant."),
    }
}

/// Look for the room at `at` (user space) on `page`.
fn ask(state: &mut MeasureView, doc: &Document, page: usize, at: Point) {
    state.cancel();
    state.error = None;
    let options = Options { gap: state.room.gap, single_lines: state.room.single_lines };
    state.room.last = Some((page, at));
    state.room.wanted = Some(Ask { page, at, options, drawing: drawing(doc) });
    advance(state, doc);
}

/// Take in a finished search, and start the one wanted when nothing is under way.
pub(super) fn advance(state: &mut MeasureView, doc: &Document) {
    let now = drawing(doc);
    // An edit or a layer switched may have changed what the room was found in.
    if state.room.wanted.is_some_and(|w| w.drawing != now) {
        state.room.drop_room();
        state.reading = None;
    }
    if let Some(done) = state.room.searches.as_ref().and_then(|queue| queue.try_recv()) {
        let (asked, answer) = done.result;
        state.room.running = None;
        if let Some(lines) = answer.lines.filter(|_| asked.drawing == now) {
            state.room.lines = Some((asked.page, now, lines));
        }
        if state.room.wanted == Some(asked) {
            match answer.found {
                Ok(found) => {
                    state.scale = Some(found.scale.clone());
                    state.room.found = Some(found);
                    state.room.read_with = None;
                    state.error = None;
                }
                Err(e) => {
                    state.room.wanted = None;
                    state.error = Some(why(e).into());
                }
            }
        }
    }
    if let Some(wanted) = state.room.wanted.filter(|_| state.room.found.is_none() && state.room.running.is_none())
        && let Some(queue) = &state.room.searches
    {
        let lines = state.room.lines.as_ref().filter(|(p, g, _)| (*p, *g) == (wanted.page, now)).map(|(_, _, l)| l.clone());
        let job = doc.room_job(wanted.page, wanted.at, wanted.options, lines);
        queue.submit((), Priority::VISIBLE, move |_cancel| {
            // The queue delivers nothing for a panicked job, so the guard reports the stop.
            let stopped = |_| RoomSearch { lines: None, found: Err(NoRoom::Unclear) };
            (wanted, pdfcraft_engine::guard(job).unwrap_or_else(stopped))
        });
        // Without lanes (the web) the owner runs the job.
        #[cfg(target_arch = "wasm32")]
        queue.run_inline(1);
        state.room.running = Some(wanted);
    }
    let with = (state.room.cut_out, state.deduct);
    if state.room.read_with != Some(with)
        && let Some(found) = &state.room.found
    {
        match found.reading(with.0, with.1) {
            Ok(reading) => state.reading = Some(reading),
            Err(e) => state.error = Some(e),
        }
        state.room.read_with = Some(with);
    }
}

/// Count a part of the room shown as floor, or leave it out.
fn count(state: &mut MeasureView, part: usize, floor: bool) {
    let Some(found) = &mut state.room.found else { return };
    state.error = None;
    if !found.count_part(part, floor) {
        state.error = Some(tl!("No plain outline is left with that choice. Use the Area tool and click the corners.").into());
    }
    state.room.read_with = None;
}

/// What the part numbered `part` (from 0) measures and how it is counted, in words.
fn part_words(found: &FoundRoom, part: usize, counted: bool) -> String {
    let area = found.part_reading(part).map(|r| r.label).unwrap_or_default();
    let words = if counted { tl!("{n}. Counted as floor: {area}") } else { tl!("{n}. Left out: {area}") };
    crate::i18n::fmt(words, &[("n", &part.saturating_add(1).to_string()), ("area", &area)])
}

/// The edit that adds the room shown as an area; the tool is then ready for the next.
fn accept(state: &mut MeasureView, author: &str) -> Option<Edit> {
    let found = state.room.found.take()?;
    let edit = found.edit(state.room.cut_out, state.deduct, area_style(state), &state.label, author);
    state.cancel();
    Some(edit)
}

impl MeasureTool<'_> {
    /// A click on a doubtful part counts it in or leaves it out, one in the room shown adds it; anywhere else it looks for the
    /// room there.
    pub(super) fn press_room(&mut self, pointer: &ToolPointer, cx: &ToolContext<'_>) -> ToolAction {
        let Some((page, at, _)) = self.locate(pointer.pos, cx) else { return ToolAction::Done };
        // The second click of a double click means nothing more than the first.
        if pointer.clicks > 1 {
            return ToolAction::Done;
        }
        let shown = self.view.room.found().filter(|f| f.page == page);
        let part = shown.and_then(|f| f.room.parts.iter().enumerate().find(|(_, p)| p.contains(at)).map(|(i, p)| (i, !p.counted)));
        if let Some((part, floor)) = part {
            count(self.view, part, floor);
            advance(self.view, self.doc);
        } else if shown.is_some_and(|f| measure::cutouts::contains(&f.room.outline, at)) {
            self.accept_room();
        } else {
            ask(self.view, self.doc, page, at);
        }
        ToolAction::Done
    }

    /// Whether there was a room to add.
    pub(super) fn accept_room(&mut self) -> bool {
        let edit = accept(self.view, &self.author);
        let any = edit.is_some();
        self.edit = edit.or(self.edit.take());
        any
    }

    pub(super) fn paint_room(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let (Some(style), Some(found)) = (cx.style(), self.view.room.found()) else { return };
        let accent = style.color(style.tokens.color.accent.solid);
        let good = style.color(style.tokens.color.status.good.solid);
        let colours = &style.tokens.color;
        let side = draw.width(StrokeWidth::Heavy);
        let screen = |p: &Point| self.pages.to_screen(found.page, self.pages.to_doc(found.page, *p));
        let closed = |ring: &[Point]| ring.iter().chain(ring.first()).filter_map(screen).collect::<Vec<egui::Pos2>>();
        for (i, part) in found.room.parts.iter().enumerate() {
            let ring: Vec<egui::Pos2> = part.outline.iter().filter_map(screen).collect();
            let (tone, solid) = if part.counted { (Tone::Accent, colours.accent.solid) } else { (Tone::Warn, colours.status.warn.solid) };
            if part.holes.is_empty() {
                draw.fill(&PaintShape::Polygon(ring.clone()), style.color(solid.faded(0.3)));
            }
            for ring in [&part.outline].into_iter().chain(&part.holes) {
                draw.stroke(&PaintShape::Path(closed(ring)), StrokeWidth::Medium, style.color(solid));
            }
            // One that runs all round the room has the room in its middle.
            let middle = egui::Rect::from_points(&ring).center();
            let at = if part.holes.is_empty() { middle } else { ring.first().copied().unwrap_or(middle) };
            let words = part_words(found, i, part.counted);
            let run = TextRun::new(words).color(style.tone_on_fill(tone)).align(HAlign::Center);
            let plate = egui::Rect::from_center_size(at, draw.layout(&run, cx.rect.width()).galley.size() + egui::vec2(side, side));
            draw.fill(&PaintShape::Rect(plate, egui::CornerRadius::ZERO), style.tone_fill(tone));
            draw.text(plate, &run);
        }
        let outline = closed(&found.room.outline);
        draw.stroke(&PaintShape::Path(outline.clone()), StrokeWidth::Heavy, accent);
        outline.iter().for_each(|p| draw.fill(&glyph::dot(*p, side), accent));
        if self.view.room.cut_out {
            found.room.shapes.iter().for_each(|s| draw.stroke(&PaintShape::Path(closed(s)), StrokeWidth::Medium, accent));
        }
        // Where an opening was closed, so it can be checked.
        for opening in &found.room.openings {
            draw.stroke(&PaintShape::Path(opening.iter().filter_map(screen).collect()), StrokeWidth::Heavy, good);
        }
        self.paint_check(draw, cx, &found.room.check.iter().filter_map(|[a, b]| Some([screen(a)?, screen(b)?])).collect::<Vec<_>>());
        if let (Some(reading), Some(at)) = (&self.view.reading, self.view.room.wanted.and_then(|w| screen(&w.at))) {
            let rect = egui::Rect::from_min_size(at, egui::vec2((cx.rect.right() - at.x).max(0.0), cx.slop * 2.0));
            draw.text(rect, &TextRun::new(reading.label.clone()).color(accent));
        }
    }
}

impl MeasureTool<'_> {
    /// Mark the stretches of the outline that follow no wall, with words at the longest, over everything else.
    fn paint_check(&self, draw: &Draw<'_>, cx: &ToolContext<'_>, edges: &[[egui::Pos2; 2]]) {
        let Some(style) = cx.style() else { return };
        let warn = style.color(style.tokens.color.status.warn.solid);
        let side = draw.width(StrokeWidth::Heavy);
        for [a, b] in edges {
            let across = (*b - *a).normalized().rot90() * side * 1.5;
            draw.fill(&PaintShape::Polygon(vec![*a + across, *b + across, *b - across, *a - across]), warn);
        }
        let long = |e: &&[egui::Pos2; 2]| e[0].distance(e[1]);
        let Some([a, b]) = edges.iter().max_by(|a, b| long(a).total_cmp(&long(b))) else { return };
        let run = TextRun::new(tl!("Check this edge")).color(style.tone_on_fill(Tone::Warn)).align(HAlign::Center);
        let size = draw.layout(&run, cx.rect.width()).galley.size() + egui::vec2(side, side);
        let plate = egui::Rect::from_center_size(a.lerp(*b, 0.5), size);
        draw.fill(&PaintShape::Rect(plate, egui::CornerRadius::ZERO), style.tone_fill(Tone::Warn));
        draw.text(plate, &run);
    }
}

/// How the room is looked for, and what to do with the one found. The edit that adds it, when asked to.
pub(super) fn section(ui: &mut egui::Ui, state: &mut MeasureView, doc: &Document, author: &str) -> Option<Edit> {
    advance(state, doc);
    let mut add = false;
    let mut chosen = None;
    if let Some(found) = state.room.found() {
        let room = &found.room;
        let mut lines = Vec::new();
        if !room.openings.is_empty() {
            lines.push(crate::i18n::fmt(tl!("Openings closed: {n}"), &[("n", &room.openings.len().to_string())]));
        }
        if !room.shapes.is_empty() {
            let words = if state.room.cut_out { tl!("Closed shapes taken off: {n}") } else { tl!("Closed shapes inside, not taken off: {n}") };
            lines.push(crate::i18n::fmt(words, &[("n", &room.shapes.len().to_string())]));
        }
        // What may be wrong comes before what was done.
        let mut said: Vec<String> = room.doubts.iter().map(|d| doubt(*d).to_owned()).collect();
        said.append(&mut lines);
        let notice = if room.doubts.is_empty() && room.parts.is_empty() {
            Notice::new(Tone::Neutral, tl!("Check the outline, then add it."))
        } else if room.doubts.is_empty() {
            Notice::new(Tone::Neutral, tl!("The shaded parts could be floor or wall. Choose which count, then add the area."))
        } else {
            Notice::new(Tone::Warn, tl!("This area may be wrong. Check the outline before you add it."))
        };
        notice.lines(said).show(ui);
        for (i, part) in room.parts.iter().enumerate() {
            let mut floor = part.counted;
            Checkbox::new(Bind::bound(&mut floor)).label(part_words(found, i, part.counted)).show(ui);
            if floor != part.counted {
                chosen = Some((i, floor));
            }
        }
        Row::new().wrap(true).show(ui, |ui, _| {
            add = Button::new(tl!("Add room area")).enabled(doc.allows_annotation()).show(ui).clicked();
            if Button::new(tl!("Discard outline")).show(ui).clicked() {
                state.cancel();
            }
        });
    } else if state.room.searching() {
        Notice::new(Tone::Neutral, tl!("Following the walls…")).show(ui);
    }
    if let Some((part, floor)) = chosen {
        count(state, part, floor);
        advance(state, doc);
    }
    let unit = LengthUnit::from_label(state.unit.trim());
    let metres = unit.map_or(1.0, LengthUnit::metres);
    let name = crate::i18n::fmt(tl!("Widest opening to close ({unit})"), &[("unit", unit.map_or("m", LengthUnit::label))]);
    let mut gap = Some((state.room.gap / metres * 1e6).round() / 1e6);
    let before = gap;
    Field::new(name.clone()).id_salt("measure-room-gap").show(ui, |ui, _| {
        NumberField::new(name.clone(), Bind::bound(&mut gap)).range(0.0..=20.0 / metres).show(ui);
    });
    let mut changed = false;
    if let Some(typed) = gap.filter(|_| gap != before) {
        state.room.gap = (typed * metres).clamp(0.0, 20.0);
        changed = true;
    }
    Checkbox::new(Bind::bound(&mut state.room.cut_out)).label(tl!("Take off columns and closed shapes")).show(ui);
    let single = state.room.single_lines;
    Checkbox::new(Bind::bound(&mut state.room.single_lines)).label(tl!("Single lines are walls")).show(ui);
    changed |= single != state.room.single_lines;
    // The same click, looked at again; one that found nothing may do now.
    if changed && let Some((page, at)) = state.room.last {
        ask(state, doc, page, at);
    }
    add.then(|| accept(state, author)).flatten()
}
