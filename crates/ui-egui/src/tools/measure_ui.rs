//! Measure objects: page-space clicks, live readings and persistent drawing scales.
use crate::comments::PageMap;
use craft::behavior::{CancelReason, Cursor, CursorIcon, geometry::turn_to_45, kurbo};
use craft::host::{
    Host, Wake,
    queue::{JobQueue, Priority, QueueOptions},
};
use craft::ui::{
    canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer},
    primitives::{Draw, PaintShape, StrokeWidth, TextRun, glyph},
};
use pdfcraft_engine::{
    Document, Edit, FigureStyle, Style,
    measure::{self, Kind, NewMeasurement, PageUnit, Point, Reading, Scale},
};

pub(crate) mod bar;
mod carried;
mod panel;
mod ratio;
mod room;
mod schedule;
mod whole_text;
pub(crate) use carried::message as carried_message;
pub(crate) use panel::{command, layer_field, panel, resume_count, scale_name};
use ratio::RATIO_RANGE;
pub(crate) use ratio::parse_ratio;
pub(crate) use schedule::{AreaSchedule, body as schedule_body, footer as schedule_footer, header as schedule_header};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Distance,
    Perimeter,
    Area,
    /// An area whose outline is found from a click inside the room ([`room`]); not offered yet.
    Room,
    /// An area given by two opposite corners.
    Rectangle,
    /// A rectangle taken out of an area already measured: a column, a core.
    Cutout,
    /// The same with any outline.
    CutoutShape,
    Volume,
    Count,
    Angle,
    Radius,
    Diameter,
    Calibrate,
    /// Two points to line one drawing up with another by ([`crate::overlay_ui`]); not offered on the toolbar.
    Align,
}
impl Tool {
    /// Every tool that is offered.
    pub const ALL: [Self; 12] = [
        Self::Distance,
        Self::Perimeter,
        Self::Area,
        Self::Rectangle,
        Self::Cutout,
        Self::CutoutShape,
        Self::Volume,
        Self::Count,
        Self::Angle,
        Self::Radius,
        Self::Diameter,
        Self::Calibrate,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::Perimeter => "perimeter",
            Self::Area => "area",
            Self::Room => "room",
            Self::Rectangle => "rectangle",
            Self::Cutout => "cutout",
            Self::CutoutShape => "cutout_shape",
            Self::Volume => "volume",
            Self::Count => "count",
            Self::Angle => "angle",
            Self::Radius => "radius",
            Self::Diameter => "diameter",
            Self::Calibrate => "calibrate",
            Self::Align => "align",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == s)
    }
    fn kind(self) -> Kind {
        match self {
            Self::Distance | Self::Calibrate | Self::Align => Kind::Distance,
            Self::Perimeter => Kind::Perimeter,
            Self::Area | Self::Room | Self::Rectangle | Self::Cutout | Self::CutoutShape => Kind::Area,
            Self::Volume => Kind::Volume,
            Self::Count => Kind::Count,
            Self::Angle => Kind::Angle,
            Self::Radius => Kind::Radius,
            Self::Diameter => Kind::Diameter,
        }
    }
    /// Whether it changes a measured area rather than measuring something new.
    fn cuts(self) -> bool {
        matches!(self, Self::Cutout | Self::CutoutShape)
    }
    /// Whether its two clicks are opposite corners.
    fn is_rectangle(self) -> bool {
        matches!(self, Self::Rectangle | Self::Cutout)
    }
    /// How many clicks complete the measurement by themselves; `None` when Enter or a double click does.
    fn completes_at(self) -> Option<usize> {
        match self {
            Self::Distance | Self::Rectangle | Self::Cutout | Self::Calibrate | Self::Align => Some(2),
            Self::Angle => Some(3),
            _ => None,
        }
    }
    /// The fewest clicks it can be read from.
    fn minimum(self) -> usize {
        match self {
            Self::Count | Self::Room => 1,
            Self::Distance | Self::Perimeter | Self::Rectangle | Self::Cutout | Self::Calibrate | Self::Align => 2,
            Self::Area | Self::CutoutShape | Self::Volume | Self::Angle | Self::Radius | Self::Diameter => 3,
        }
    }
    /// Whether a click on the first point closes the outline.
    fn closes(self) -> bool {
        matches!(self, Self::Area | Self::CutoutShape | Self::Volume)
    }
    /// What to do with it, for the panel.
    fn hint(self) -> &'static str {
        match self {
            Self::Distance => tl!("Click the two ends of the length."),
            Self::Perimeter => tl!("Click along the route. Enter or a double click finishes."),
            Self::Area => tl!("Click each corner. Click the first corner, press Enter or double-click to finish."),
            Self::Room => tl!("Click inside a room. Check the outline, then click in it again or press Enter to add it."),
            Self::Rectangle => tl!("Click two opposite corners."),
            Self::Cutout => tl!("Click two opposite corners of each column or core inside a measured area. Keep going for as many as you need."),
            Self::CutoutShape => tl!("Click round each part to take out of a measured area. Click its first corner or press Enter to finish it."),
            Self::Volume => tl!("Enter the depth, then click each corner of the area. Enter finishes."),
            Self::Count => tl!("Click each item, or a dot to take it away. Enter finishes the count."),
            Self::Angle => tl!("Click a point on one side, the corner, then a point on the other side."),
            Self::Radius | Self::Diameter => tl!("Click three or more points on the curve. Enter finishes."),
            Self::Align => tl!("Click two points that are on both drawings, such as grid crossings."),
            Self::Calibrate => tl!("Click both ends of a dimension you know, then enter its real length."),
        }
    }
}
/// The layer new measurements go on until another is chosen.
pub(crate) const DEFAULT_LAYER: &str = "Measurements";

/// The snapping geometry of one page read by a queued job: (page, edit generation, geometry or why not).
type PathsRead = (usize, u64, Result<measure::snap::Geometry, String>);

/// Which pages a scale is set on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleScope {
    /// The one shown.
    This,
    /// Those typed, as in a set where the plans are at one scale and the details at another.
    Pages,
    All,
}

pub struct MeasureView {
    pub points: Vec<Point>,
    pub page: Option<usize>,
    pub tool: Option<Tool>,
    pub reading: Option<Reading>,
    pub scale: Option<Scale>,
    pub error: Option<String>,
    pub snaps: measure::snap::SnapOptions,
    pub snap_enabled: bool,
    pub sensitivity: f64,
    /// The page side of the drawing scale, in its page unit ([`page_unit_of`]).
    pub drawing_points: f64,
    pub real_distance: f64,
    pub unit: String,
    /// The unit picked for the page side of the scale; `None` follows `unit`.
    pub page_unit: Option<PageUnit>,
    /// The "1:N" field of the drawing scale, as typed.
    pub ratio_text: String,
    /// The "1:N" field was edited and not yet applied.
    /// `ratio_text` was typed and is not applied yet.
    ratio_dirty: bool,
    pub precision: u8,
    pub name: String,
    pub whole_page: bool,
    pub rect: [f64; 4],
    pub label: String,
    /// The layer new measurements go on, by name; empty for none.
    pub layer: String,
    pub color: [f64; 3],
    pub width: f64,
    /// How opaque the lines, dots and figures of new measurements are, in percent.
    pub opacity: f64,
    /// Tint what an area or a volume covers.
    pub fill: bool,
    /// How opaque that tint is, in percent.
    pub fill_opacity: f64,
    /// How the figures of new measurements are written.
    pub figure: FigureStyle,
    /// The depth of the next volume, in the scale's unit.
    pub depth: f64,
    /// The next area or volume is taken away from its layer's total.
    pub deduct: bool,
    /// The pages the next scale is set on.
    pub scale_scope: ScaleScope,
    /// Those of [`ScaleScope::Pages`], as typed: "1-4, 7".
    pub scale_pages: String,
    /// A new scale also corrects the measurements already there.
    pub update_existing: bool,
    /// How many times smaller than drawn the sheet is: 2 for an A1 drawing on A3.
    pub reduction: f64,
    /// A number typed for the scale couldn't be read, and its field went back to the one before.
    unread_number: bool,
    /// A calibration line has been drawn and waits for its real length.
    calibration: Option<Line>,
    /// The frame the panel was last drawn in.
    shown_in: Option<u64>,
    /// The page and the two points, in display points, clicked with [`Tool::Align`].
    pub(crate) aligned: Option<(usize, [Point; 2])>,
    /// The totals by layer, as last worked out.
    pub(crate) totals: Vec<measure::Total>,
    /// What the selected areas are for, as typed so far.
    details: schedule::Draft,
    /// The area, by page and index, that parts are cut out of before any other they fall in: the one selected when the
    /// tool was taken up, then the one last cut.
    cut_area: Option<(usize, usize)>,
    /// The saved count, by page and index, that `points` are the dots of from now on, while it is carried on with.
    resumed: Option<(usize, usize)>,
    /// The scales set in the file and the pages (0-based) with each, as last worked out; `None` is no scale.
    scales: Vec<(Option<String>, Vec<usize>)>,
    /// The edit generation `scales` is of.
    scales_at: Option<u64>,
    seeded_page: Option<usize>,
    /// The scale the page in view was last seen with, whether it is one set there, and the edit generation that was at.
    seeded_scale: Option<(u64, Scale, bool)>,
    /// The scale fields as they are on a page with no scale. While they are still so, nothing has been entered.
    blank: Option<Fields>,
    /// The scale set on each page, as last seen.
    page_scales: Vec<Option<Scale>>,
    /// The panel has set a scale since `page_scales`; with the sheet size before it, when choosing another did it.
    own_edit: Option<Option<f64>>,
    /// The scales set by choosing a sheet size, for Undo and Redo.
    resized: Vec<Resized>,
    /// Snapping geometry (or why it failed) per (page, edit generation): extraction is not
    /// repeated on every hover frame.
    paths: Option<PathsRead>,
    /// The queue that reads snapping geometry away from the window: a heavy drawing takes
    /// seconds, which would freeze it. The tool builds it from the host on first use.
    reads: Option<JobQueue<(), PathsRead>>,
    /// The (page, edit generation) whose snapping geometry `reads` is reading.
    pending_read: Option<(usize, u64)>,
    /// Saved measurements per edit generation, for the panel.
    listing: Option<(u64, Result<measure::Listing, String>)>,
    /// The room found by [`Tool::Room`], and how it is looked for.
    pub(crate) room: room::RoomState,
    /// The pointer's page, point (user space) and snap kind at its last hover or press. It lives here, not on the tool: the
    /// tool is rebuilt every pass, and a pass without a hover of its own (a second pass of the frame, or a pointer at rest)
    /// still shows the point the pointer rests on.
    hover: Option<(usize, Point, Option<measure::snap::SnapKind>)>,
}
/// The page length, the real distance, its unit and the page's.
type Fields = (f64, f64, String, Option<PageUnit>);

/// What choosing a sheet size changed: each before and after.
#[derive(Clone, Debug, PartialEq)]
struct Resized {
    scales: [Vec<Option<Scale>>; 2],
    reduction: [f64; 2],
}
/// A line drawn over a length that is known.
#[derive(Clone, Debug)]
struct Line {
    page: usize,
    /// How long it is on the page, in points.
    paper: f64,
    /// Its real length, as typed so far.
    real: String,
    /// The unit that length is in when it names none.
    unit: String,
    /// The panel has asked for its length.
    asked: bool,
}
impl Default for MeasureView {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            page: None,
            tool: None,
            reading: None,
            scale: None,
            error: None,
            snaps: Default::default(),
            snap_enabled: true,
            sensitivity: 6.0,
            drawing_points: 1.0,
            real_distance: 1.0,
            unit: "in".into(),
            page_unit: None,
            ratio_text: String::new(),
            ratio_dirty: false,
            precision: 2,
            name: "Drawing scale".into(),
            whole_page: true,
            rect: [0.0, 0.0, 100.0, 100.0],
            label: String::new(),
            layer: DEFAULT_LAYER.into(),
            color: [0.0, 0.47, 0.84],
            width: 1.5,
            opacity: 100.0,
            fill: true,
            fill_opacity: 20.0,
            figure: FigureStyle::default(),
            depth: 1.0,
            deduct: false,
            scale_scope: ScaleScope::This,
            scale_pages: String::new(),
            update_existing: true,
            reduction: 1.0,
            unread_number: false,
            calibration: None,
            shown_in: None,
            aligned: None,
            totals: Vec::new(),
            details: schedule::Draft::default(),
            cut_area: None,
            resumed: None,
            scales: Vec::new(),
            scales_at: None,
            seeded_page: None,
            seeded_scale: None,
            blank: None,
            page_scales: Vec::new(),
            own_edit: None,
            resized: Vec::new(),
            paths: None,
            reads: None,
            pending_read: None,
            listing: None,
            room: room::RoomState::default(),
            hover: None,
        }
    }
}
impl MeasureView {
    /// The document's scales were changed elsewhere: the scale fields show the one of the page in view again.
    pub(crate) fn scale_changed(&mut self) {
        self.seeded_page = None;
        self.ratio_dirty = false;
        self.calibration = None;
        self.own_edit = Some(None);
    }
}
/// The unit of the page side of a drawing scale: the one picked, else the real-world unit when it
/// is pt, in, mm or cm (a plan at 1:50 in millimetres is 1 mm = 50 mm), else the display unit.
pub(crate) fn page_unit_of(picked: Option<PageUnit>, unit: &str, display: crate::units::Unit) -> PageUnit {
    picked.or_else(|| PageUnit::from_label(unit)).or_else(|| PageUnit::from_label(display.label())).unwrap_or(PageUnit::Pt)
}
/// Drawing scales an architect's rule offers, as the N of 1:N.
pub(crate) const RATIOS: [f64; 15] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 1250.0, 2500.0];
/// "1:200", or "1:2.5" for a ratio that isn't a whole number: the number as it is, so the field shows exactly what applies.
pub(crate) fn format_ratio(n: f64) -> String {
    format!("1:{n}")
}
/// The N of 1:N the scale fields stand for, when they are a plain drawing scale (real distance in m or mm).
/// Nothing where no scale is set and none has been entered.
fn ratio_of_fields(state: &MeasureView, display: crate::units::Unit) -> Option<f64> {
    if state.blank.as_ref() == Some(&scale_fields(state)) {
        return None;
    }
    let real_mm = match state.unit.trim() {
        "m" => state.real_distance * 1000.0,
        "mm" => state.real_distance,
        _ => return None,
    };
    let paper_mm = state.drawing_points * page_unit_of(state.page_unit, &state.unit, display).points() * 25.4 / 72.0;
    let n = real_mm / paper_mm;
    // Float noise from the unit conversions is rounded away; anything that isn't a clean ratio isn't one.
    let clean = (n * 1e6).round() / 1e6;
    (RATIO_RANGE.contains(&clean) && (clean - n).abs() <= 1e-9 * n).then_some(clean)
}
/// Make the "1:N" field and the common scale picked in its list say what the scale fields now hold: the ratio, or nothing.
fn sync_ratio_text(state: &mut MeasureView, display: crate::units::Unit) {
    state.ratio_text = ratio_of_fields(state, display).map(|n| format_ratio(drawn_ratio(state, n))).unwrap_or_default();
    state.ratio_dirty = false;
}
/// The scale the drawing itself states, given the 1:`n` its paper measures at: twice the detail on a sheet half the size.
fn drawn_ratio(state: &MeasureView, n: f64) -> f64 {
    let drawn = n / state.reduction;
    let clean = (drawn * 1e6).round() / 1e6;
    if (clean - drawn).abs() <= 1e-9 * drawn { clean } else { drawn }
}
/// What the scale fields hold, to notice a hand edit.
fn scale_fields(state: &MeasureView) -> Fields {
    (state.drawing_points, state.real_distance, state.unit.clone(), state.page_unit)
}
/// Fill the scale fields for 1:N: 1 mm on the page is N mm, shown in metres. Returns `false`, changing nothing, when `n` is not a usable ratio.
pub(crate) fn set_ratio(state: &mut MeasureView, n: f64) -> bool {
    if !RATIO_RANGE.contains(&n) {
        return false;
    }
    state.unit = "m".into();
    state.page_unit = Some(PageUnit::Mm);
    state.drawing_points = 1.0;
    state.real_distance = n / 1000.0;
    state.ratio_text = format_ratio(drawn_ratio(state, n));
    state.ratio_dirty = false;
    true
}
impl MeasureView {
    pub fn cancel(&mut self) {
        self.points.clear();
        self.page = None;
        self.reading = None;
        self.scale = None;
        self.resumed = None;
        self.room.drop_room();
    }

    /// Whether something has been started that Escape gives up: points placed, a line to calibrate from, a room found.
    fn under_way(&self) -> bool {
        !self.points.is_empty() || self.calibration.is_some() || self.room.under_way()
    }
}
/// Snaps `point` to the page's drawn geometry (endpoints, midpoints, intersections, paths),
/// recording in `state` why it couldn't when the content is too complex or unreadable.
fn snap_to_content(
    state: &mut MeasureView,
    doc: &Document,
    page: usize,
    view_xy: [f32; 2],
    pixels_per_unit: f32,
    point: Point,
) -> Option<(Point, measure::snap::SnapKind)> {
    let reading = tl!("Reading the drawing for snapping…");
    if !load_paths(state, doc, page) {
        state.error = Some(reading.into());
        return None;
    }
    if state.error.as_deref() == Some(reading) {
        state.error = None;
    }
    if let Some((_, _, Err(e))) = &state.paths {
        state.error = Some(e.clone());
    }
    if let Some((_, _, Ok(paths))) = &state.paths {
        if paths.truncated {
            state.error = Some(tl!("This drawing exceeds the snapping limit; only the first paths are used.").into());
        } else if paths.unreadable > 0 {
            state.error = Some(tl!("Some page content couldn't be read; snapping uses the rest.").into());
        }
        let tolerance = doc
            .measurement_to_user(page, [f64::from(view_xy[0]) + state.sensitivity / f64::from(pixels_per_unit), f64::from(view_xy[1])])
            .map(|p| measure::distance(point, p))
            .unwrap_or(state.sensitivity / f64::from(pixels_per_unit));
        if state.snaps.intersections && paths.intersection_limited(point, tolerance) {
            state.error = Some(tl!("This area has too many overlapping paths; intersection snapping is limited.").into());
        }
        if let Ok(Some(hit)) = paths.snap(point, tolerance, state.snaps) {
            return Some((hit.point, hit.kind));
        }
    }
    None
}

/// A file smaller than this may have its snapping geometry read on the spot.
const SNAP_SMALL_FILE: usize = 8 * 1024 * 1024;

/// Whether the snapping geometry of `page` as it is now is at hand, starting (on the queue) or
/// collecting the read when it isn't.
fn load_paths(state: &mut MeasureView, doc: &Document, page: usize) -> bool {
    // An edit or a layer switched off or on: read again, once.
    let generation = doc.measurement_paths_generation();
    let current = |p: usize, g: u64| p == page && g == generation;
    if state.paths.as_ref().is_some_and(|(p, g, _)| current(*p, *g)) {
        return true;
    }
    // One read at a time, each being a whole page: one of another page or edit is let finish, and
    // its answer dropped.
    if state.pending_read.is_some() {
        let Some(done) = state.reads.as_ref().and_then(|queue| queue.try_recv()) else { return false };
        let (read_page, read_generation, answer) = done.result;
        state.pending_read = None;
        if current(read_page, read_generation) {
            state.paths = Some((read_page, read_generation, answer));
            return true;
        }
    }
    start_read(state, doc, page, generation)
}

/// What the window itself reads of `page`: a small file's page, if it is within what a frame can
/// afford. A small file can still hold millions of segments.
fn read_on_the_spot(doc: &Document, page: usize) -> Option<Result<measure::snap::Geometry, String>> {
    if doc.bytes.len() >= SNAP_SMALL_FILE {
        return None;
    }
    let read = doc.measurement_paths_within(page, measure::snap::Limits::WITHIN_A_FRAME);
    (!read.as_ref().is_ok_and(|g| g.truncated)).then_some(read)
}

/// Read `page`'s geometry, on the queue unless it is little. Whether it is at hand already.
fn start_read(state: &mut MeasureView, doc: &Document, page: usize, generation: u64) -> bool {
    if let Some(read) = read_on_the_spot(doc, page) {
        state.paths = Some((page, generation, read));
        return true;
    }
    let Some(queue) = state.reads.as_ref() else {
        state.paths = Some((page, generation, Err("the snapping read has no queue".into())));
        return true;
    };
    let job = doc.measurement_paths_job(page);
    queue.submit((), Priority::VISIBLE, move |_cancel| {
        // The queue delivers nothing for a panicked job, so the guard reports the stop.
        let read = pdfcraft_engine::guard(job).unwrap_or_else(|_| Err("the snapping read stopped unexpectedly".into()));
        (page, generation, read)
    });
    // Without lanes (the web) the owner runs the job.
    #[cfg(target_arch = "wasm32")]
    queue.run_inline(1);
    state.pending_read = Some((page, generation));
    false
}

/// Whether a click may place a point: with snapping on, not while the drawing is being read, as
/// the point would land unsnapped.
fn takes_clicks(state: &MeasureView) -> bool {
    !state.snap_enabled || state.pending_read.is_none()
}

/// The Measure tools on a page: a click places a vertex, Enter or a double click finishes a
/// perimeter or area, Shift turns the next vertex onto a 45-degree ray.
pub(crate) struct MeasureTool<'a> {
    view: &'a mut MeasureView,
    doc: &'a Document,
    pages: &'a PageMap<'a>,
    tool: Tool,
    units: crate::units::Unit,
    author: String,
    edit: Option<Edit>,
    /// Escape was pressed with nothing under way: the tool is put away.
    left: bool,
}

impl<'a> MeasureTool<'a> {
    /// The tool for `tool` over `view`. A different tool than the last drops the measurement in
    /// progress. `host` and `wake` build the snapping read queue on first use.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        view: &'a mut MeasureView,
        doc: &'a Document,
        pages: &'a PageMap<'a>,
        tool: Tool,
        units: crate::units::Unit,
        author: &str,
        host: &Host,
        wake: Wake,
    ) -> Self {
        if view.tool != Some(tool) {
            view.cancel();
            view.tool = Some(tool);
            view.hover = None;
        }
        if tool.cuts() {
            refresh_listing(view, doc);
        }
        if tool == Tool::Room {
            view.room.prepare(host, &wake);
            room::advance(view, doc);
        }
        view.reads
            .get_or_insert_with(|| JobQueue::new(host.jobs_shared().clone(), wake, QueueOptions { name: "measure-snap", ..QueueOptions::default() }));
        Self { view, doc, pages, tool, units, author: author.into(), edit: None, left: false }
    }

    /// The measurement the tool finished this pass, for the page body to apply.
    pub(crate) fn take_edit(&mut self) -> Option<Edit> {
        self.edit.take()
    }

    /// Whether the person has put the tool away with Escape.
    pub(crate) fn left(&self) -> bool {
        self.left
    }

    /// The page, user-space point and snap kind under `pos`, snapped to the drawing and turned
    /// onto a 45-degree ray from the last vertex while Shift is held.
    fn locate(&mut self, pos: egui::Pos2, cx: &ToolContext<'_>) -> Option<(usize, Point, Option<measure::snap::SnapKind>)> {
        let space = cx.space()?;
        let screen = kurbo::Point::new(f64::from(pos.x), f64::from(pos.y));
        let page = self.pages.page_at(screen)?;
        let displayed = self.pages.to_page(page, screen)?;
        let mut point = self.pages.to_user(page, displayed);
        let mut snap = None;
        // A room is looked for from the point itself.
        if self.view.snap_enabled && self.tool != Tool::Room {
            let [vx, vy] = self.doc.measurement_to_view(page, point).ok()?;
            if let Some((snapped, kind)) =
                snap_to_content(self.view, self.doc, page, [vx as f32, vy as f32], (space.view.zoom as f32).max(1e-6), point)
            {
                point = snapped;
                snap = Some(kind);
            }
        }
        if cx.mods.shift
            && self.view.page == Some(page)
            && let Some(last) = self.view.points.last()
        {
            let turned = turn_to_45(kurbo::Point::new(last[0], last[1]), kurbo::Point::new(point[0], point[1]));
            let held = [turned.x, turned.y];
            // Turned off what it snapped to, the point is no longer that target: don't name it.
            if measure::distance(held, point) > 1e-6 {
                snap = None;
            }
            point = held;
        }
        Some((page, point, snap))
    }

    /// The vertices placed, and the pointer's point as the next one when `with_hover`.
    fn vertices(&self, with_hover: bool) -> Vec<Point> {
        let mut points = self.view.points.clone();
        if with_hover
            && let Some((page, p, _)) = self.view.hover
            && self.view.page == Some(page)
            && points.last().is_none_or(|last| measure::distance(*last, p) > 1e-6)
        {
            points.push(p);
        }
        points
    }

    /// What `points` measure: themselves, or the four corners a rectangle's two stand for, square to the page as shown.
    fn outline(&self, points: Vec<Point>) -> Vec<Point> {
        match (self.tool, self.view.page) {
            (tool, Some(page)) if tool.is_rectangle() => rectangle(self.doc, page, &points).unwrap_or(points),
            _ => points,
        }
    }

    /// The live reading of the vertices with the pointer's point as the next one.
    fn refresh_reading(&mut self) {
        let Some(page) = self.view.page.filter(|_| !self.view.points.is_empty()) else { return };
        let points = self.outline(self.vertices(true));
        // The first corner on the page can still be to come, so the scale is looked up as the outline grows.
        self.view.scale = scale_of(self.doc, page, &points, self.units).ok();
        // An angle or a circle reads nothing until it has its three points.
        if points.len() < self.tool.minimum() && !self.tool.closes() {
            self.view.reading = None;
            return;
        }
        let kind = if points.len() < self.tool.minimum() { Kind::Perimeter } else { self.tool.kind() };
        if let Some(scale) = &self.view.scale {
            match measure::reading_with(kind, &points, scale, &extras(self.view, self.tool, kind)) {
                Ok(reading) => self.view.reading = Some(reading),
                Err(e) => self.view.error = Some(e.to_string()),
            }
        }
    }

    fn finish(&mut self, page: usize) {
        finish(self.view, &mut self.edit, self.doc, page, self.tool, &self.author, self.units);
    }
}

impl CanvasTool for MeasureTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        if !self.doc.allows_annotation() {
            return ToolAction::Ignored;
        }
        if self.tool == Tool::Room {
            return self.press_room(pointer, cx);
        }
        let Some((page, point, snap)) = self.locate(pointer.pos, cx) else { return ToolAction::Done };
        self.view.hover = Some((page, point, snap));
        if !takes_clicks(self.view) {
            return ToolAction::Done;
        }
        if self.view.page != Some(page) {
            self.view.cancel();
            self.view.page = Some(page);
        }
        // A click on a dot takes it away again. The second of a double click finishes the count instead.
        if self.tool == Tool::Count && pointer.clicks < 2 {
            let shown = |p: &Point| self.pages.to_screen(page, self.pages.to_doc(page, *p));
            let hit = self.view.points.iter().rposition(|p| shown(p).is_some_and(|at| at.distance(pointer.pos) <= cx.slop));
            if let Some(hit) = hit {
                self.view.points.remove(hit);
                self.refresh_reading();
                return ToolAction::Done;
            }
        }
        if self.view.points.is_empty() {
            match scale_of(self.doc, page, &[point], self.units) {
                Ok(_) => self.view.error = None,
                Err(e) => {
                    self.view.error = Some(e);
                    return ToolAction::Done;
                }
            }
        }
        // A press within the click distance of the first vertex closes an area.
        let closes = self.tool.closes()
            && self.view.points.len() >= 3
            && self
                .view
                .points
                .first()
                .and_then(|first| self.pages.to_screen(page, self.pages.to_doc(page, *first)))
                .is_some_and(|first| first.distance(pointer.pos) <= cx.slop);
        let repeats = self.view.points.last().is_some_and(|last| measure::distance(*last, point) < 1e-6);
        if !closes && !repeats && self.view.points.len() < measure::MAX_POINTS {
            self.view.points.push(point);
        }
        let finishes = closes || self.tool.completes_at() == Some(self.view.points.len());
        if finishes || pointer.clicks == 2 && self.tool.completes_at().is_none() && !self.view.points.is_empty() {
            self.finish(page);
        }
        self.refresh_reading();
        ToolAction::Done
    }

    fn drag(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn release(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.view.hover = self.locate(pointer.pos, cx);
        self.refresh_reading();
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {
        self.view.cancel();
        self.view.hover = None;
    }

    fn claims(&self) -> ToolClaims {
        // Backspace removes a vertex only while there is one; otherwise it stays the app's.
        if self.view.points.is_empty() { ToolClaims::NONE } else { ToolClaims::NONE.deletes() }
    }

    fn key(&mut self, key: &ToolKey, _cx: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Submit if self.tool == Tool::Room => self.accept_room(),
            ToolKey::Submit => match self.view.page {
                Some(page) if self.tool.completes_at().is_none() && !self.view.points.is_empty() => {
                    self.finish(page);
                    true
                }
                _ => false,
            },
            ToolKey::Delete { forward: false, .. } => {
                let popped = self.view.points.pop().is_some();
                self.refresh_reading();
                popped
            }
            ToolKey::Cancel => {
                self.left = self.tool != Tool::Align && !self.view.under_way();
                self.view.cancel();
                self.view.calibration = None;
                self.view.hover = None;
                true
            }
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let Some(style) = cx.style() else { return };
        let accent = style.color(style.tokens.color.accent.solid);
        let good = style.color(style.tokens.color.status.good.solid);
        let screen = |page: usize, p: Point| self.pages.to_screen(page, self.pages.to_doc(page, p));
        if self.tool == Tool::Room {
            self.paint_room(draw, cx);
            return;
        }
        // The area a part would come out of stands out, before the first click too.
        if self.tool.cuts()
            && let Some((page, points)) = match (self.view.page, self.view.hover) {
                (Some(page), _) if !self.view.points.is_empty() => Some((page, self.outline(self.vertices(cx.pointer.is_some())))),
                (_, Some((page, at, _))) if cx.pointer.is_some() => Some((page, vec![at])),
                _ => None,
            }
            && let Some(area) = cut_target(self.view, self.doc, page, &points)
        {
            let mut around: Vec<egui::Pos2> = area.points.iter().filter_map(|&p| screen(page, p)).collect();
            around.extend(around.first().copied());
            draw.stroke(&PaintShape::Path(around), StrokeWidth::Heavy, good);
        }
        if let Some(page) = self.view.page
            && !self.view.points.is_empty()
        {
            let vertices = self.outline(self.vertices(cx.pointer.is_some()));
            let positions: Vec<egui::Pos2> = vertices.iter().filter_map(|&p| screen(page, p)).collect();
            // A count is its dots alone.
            if self.tool != Tool::Count {
                draw.stroke(&PaintShape::Path(positions.clone()), StrokeWidth::Medium, accent);
            }
            if (self.tool.closes() || self.tool.is_rectangle() && positions.len() == 4)
                && let (Some(a), Some(b)) = (positions.first(), positions.last())
            {
                draw.stroke(&PaintShape::Path(vec![*b, *a]), StrokeWidth::Medium, accent);
            }
            let side = draw.width(StrokeWidth::Heavy);
            for &p in &positions {
                draw.fill(&glyph::dot(p, side), accent);
            }
        }
        // The hover outlives the pass that set it, but a pointer that has left the canvas shows none.
        let Some((hover_page, hover_point, snap)) = self.view.hover.filter(|_| cx.pointer.is_some()) else { return };
        let Some(at) = screen(hover_page, hover_point) else { return };
        let label = |text: String, at: egui::Pos2, color| {
            let rect = egui::Rect::from_min_size(at, egui::vec2((cx.rect.right() - at.x).max(0.0), cx.slop * 2.0));
            draw.text(rect, &TextRun::new(text).color(color));
        };
        // Where the next point lands, the first one included (#6116): it snaps before any is placed.
        if let Some(kind) = snap {
            draw.stroke(&PaintShape::Circle(at, cx.slop), StrokeWidth::Thin, good);
            let name = tl!(match kind {
                measure::snap::SnapKind::Endpoint => "Endpoint",
                measure::snap::SnapKind::Midpoint => "Midpoint",
                measure::snap::SnapKind::Intersection => "Intersection",
                measure::snap::SnapKind::Path => "Path",
            });
            label(name.to_string(), at + egui::vec2(cx.slop, -cx.slop * 3.0), good);
        }
        if self.view.page == Some(hover_page)
            && !self.view.points.is_empty()
            && let Some(reading) = &self.view.reading
        {
            label(reading.label.clone(), at + egui::vec2(cx.slop, cx.slop), accent);
        }
    }

    fn cursor(&self, _cx: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Measure panel's Apply scale and Export commands")
    }
}

/// The four corners of the rectangle with `points` at opposite corners, its sides along the page's as it is shown;
/// `None` unless there are two.
fn rectangle(doc: &Document, page: usize, points: &[Point]) -> Option<Vec<Point>> {
    let [a, b] = points else { return None };
    let ([ax, ay], [bx, by]) = (doc.measurement_to_view(page, *a).ok()?, doc.measurement_to_view(page, *b).ok()?);
    [[ax, ay], [bx, ay], [bx, by], [ax, by]].into_iter().map(|corner| doc.measurement_to_user(page, corner).ok()).collect()
}

/// The scale an outline through `points` measures with; true size in the chosen unit where the page has none.
fn scale_of(doc: &Document, page: usize, points: &[Point], units: crate::units::Unit) -> Result<Scale, String> {
    doc.measurement_scale_for_or(page, points, units.per_point(), units.label())
}

/// The depth and deduction the panel holds, as far as `kind` takes them.
fn extras(state: &MeasureView, tool: Tool, kind: Kind) -> measure::Extras {
    // A part being cut out reads as what it takes away.
    let deduct = kind.is_polygon() && (state.deduct || tool.cuts());
    measure::Extras { depth: (kind == Kind::Volume).then_some(state.depth), deduct, ..measure::Extras::default() }
}

fn finish(state: &mut MeasureView, pending: &mut Option<Edit>, doc: &Document, page: usize, tool: Tool, author: &str, units: crate::units::Unit) {
    if tool == Tool::Align {
        if let [a, b] = state.points.as_slice()
            && let (Ok(a), Ok(b)) = (doc.measurement_to_view(page, *a), doc.measurement_to_view(page, *b))
        {
            state.aligned = Some((page, [a, b]));
        }
        state.cancel();
        return;
    }
    if tool == Tool::Calibrate {
        if let [a, b] = state.points.as_slice() {
            let a = doc.measurement_to_view(page, *a);
            let b = doc.measurement_to_view(page, *b);
            if let (Ok(a), Ok(b)) = (a, b) {
                state.calibration =
                    Some(Line { page, paper: measure::distance(a, b), real: String::new(), unit: units.label().to_owned(), asked: false });
                // What was typed before it has given way to it.
                state.unread_number = false;
                if state.ratio_dirty {
                    sync_ratio_text(state, units);
                }
            }
        }
        state.cancel();
        return;
    }
    if state.points.len() < tool.minimum() {
        state.error = Some(crate::i18n::fmt(tl!("This measurement needs at least {n} points."), &[("n", &tool.minimum().to_string())]));
        return;
    }
    let points = if tool.is_rectangle() { rectangle(doc, page, &state.points).unwrap_or_default() } else { state.points.clone() };
    let scale = match scale_of(doc, page, &points, units) {
        Ok(scale) => scale,
        Err(e) => {
            state.error = Some(e);
            return;
        }
    };
    let kind = tool.kind();
    if let Some((page, index)) = state.resumed.filter(|_| tool == Tool::Count) {
        *pending = Some(Edit::ReshapeAnnotation { page, index, points });
        state.cancel();
        return;
    }
    if tool.cuts() {
        match cut_target(state, doc, page, &points).map(|m| (m.index, m.extras.cutouts.clone())) {
            Some((index, mut cutouts)) => {
                cutouts.push(points);
                state.cut_area = Some((page, index));
                *pending = Some(Edit::SetCutouts { page, index, cutouts });
            }
            None => state.error = Some(tl!("Draw it inside an area you have measured.").into()),
        }
        state.cancel();
        return;
    }
    let style = match kind {
        kind if kind.is_polygon() => area_style(state),
        Kind::Count => Style { width: measure::COUNT_DOT, ..line_style(state) },
        _ => line_style(state),
    };
    *pending = Some(Edit::AddMeasurement(NewMeasurement {
        page,
        kind,
        points,
        scale,
        style,
        label: state.label.clone(),
        author: author.into(),
        extras: extras(state, tool, kind),
    }));
    state.cancel();
}

/// How the lines of the next measurement are drawn.
fn line_style(state: &MeasureView) -> Style {
    Style { color: state.color, width: state.width, opacity: state.opacity / 100.0, figure: state.figure, ..Style::default() }
}

/// How the next area is drawn.
fn area_style(state: &MeasureView) -> Style {
    let tint = state.fill.then_some((state.color, state.fill_opacity / 100.0));
    Style { fill: tint.map(|t| t.0), fill_opacity: tint.map(|t| t.1), ..line_style(state) }
}

/// Bring the saved measurements and their totals up to date after an edit.
fn refresh_listing(state: &mut MeasureView, doc: &Document) {
    if state.listing.as_ref().is_none_or(|(g, _)| *g != doc.edit_generation()) {
        let listing = doc.measurements();
        state.totals = listing.as_ref().map(|l| measure::totals(&l.measurements)).unwrap_or_default();
        state.listing = Some((doc.edit_generation(), listing));
    }
}

/// The saved area or volume at `page` and `index`.
fn saved_area(state: &MeasureView, (page, index): (usize, usize)) -> Option<&measure::Measurement> {
    let (_, Ok(listing)) = state.listing.as_ref()? else { return None };
    listing.measurements.iter().find(|m| m.page == page && m.index == index && m.reading.kind.is_polygon())
}

/// The area the part outlined by `points` is cut out of: of those shown that it covers some of (or, before it has three
/// corners, that a corner is in), the one already being cut, else one on the panel's layer, else the last drawn.
fn cut_target<'a>(state: &'a MeasureView, doc: &Document, page: usize, points: &[Point]) -> Option<&'a measure::Measurement> {
    let (_, Ok(listing)) = state.listing.as_ref()? else { return None };
    let hidden = |m: &measure::Measurement| m.layer.as_ref().is_some_and(|name| doc.info.layers.iter().any(|l| l.name == *name && !l.visible));
    let ring = [points.to_vec()];
    let falls_in = |m: &measure::Measurement| match points {
        [_, _, _, ..] => measure::cutouts::covered(measure::open_polygon(&m.points), &ring).is_ok_and(|area| area > 1e-6),
        _ => points.iter().any(|p| measure::cutouts::contains(&m.points, *p)),
    };
    listing
        .measurements
        .iter()
        .filter(|m| m.page == page && m.reading.kind.is_polygon() && !hidden(m) && falls_in(m))
        .max_by_key(|m| (state.cut_area == Some((m.page, m.index)), m.layer.as_deref() == Some(state.layer.trim()), m.index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::host::{Jobs, ManualJobs};
    use std::sync::Arc;

    /// A snapping read queue that runs a job only when the test says so.
    fn manual_reads() -> JobQueue<(), PathsRead> {
        let jobs: Arc<dyn Jobs> = Arc::new(ManualJobs::new());
        JobQueue::new(jobs, Wake::none(), QueueOptions { lanes: 0, name: "measure-snap", ..QueueOptions::default() })
    }

    /// What Apply scale builds from the panel's fields, then a distance read with it.
    fn measured(state: &MeasureView, from: Point, to: Point) -> f64 {
        let page_unit = page_unit_of(state.page_unit, &state.unit, crate::units::Unit::Points);
        let scale = Scale::ratio([0.0, 0.0], [1.0, 0.0], state.drawing_points, page_unit, state.real_distance, &state.unit, 4).expect("scale");
        measure::reading(Kind::Distance, &[from, to], &scale).expect("reading").value
    }

    /// A one-page PDF of `lines` short lines, written out uncompressed.
    fn lined_pdf(lines: usize) -> Vec<u8> {
        padded_lined_pdf(lines, 0)
    }

    /// [`lined_pdf`], with `padding` more bytes in the file that aren't on the page.
    fn padded_lined_pdf(lines: usize, padding: usize) -> Vec<u8> {
        let content = "10 10 m 200 200 l S\n".repeat(lines);
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut pdf = b"%PDF-1.7\n".to_vec();
        pdf.extend_from_slice(format!("%{}\n", "x".repeat(padding)).as_bytes());
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
        pdf
    }

    /// A big file's geometry is read on the queue, which the window doesn't wait for; a small
    /// file's is there at once.
    #[test]
    fn only_a_small_file_is_read_for_snapping_on_the_window_thread() {
        let mut session = pdfcraft_engine::Session::new();

        let small = session.open_new("small.pdf", Arc::new(lined_pdf(10))).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(load_paths(&mut state, session.get(small).unwrap(), 0), "there at once");
        assert!(state.pending_read.is_none());

        // However little is on its page.
        let big = padded_lined_pdf(10, SNAP_SMALL_FILE);
        assert!(big.len() >= SNAP_SMALL_FILE);
        let big = session.open_new("big.pdf", Arc::new(big)).unwrap();
        let doc = session.get(big).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0), "started, and not waited for");
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(0));
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(load_paths(&mut state, doc, 0));
        assert!(state.pending_read.is_none());
        let geometry = state.paths.as_ref().and_then(|(_, _, g)| g.as_ref().ok()).expect("read");
        assert!(geometry.segment_count() > 0);
    }

    /// Switching a layer reads a big drawing again once, not each time the pointer moves.
    #[test]
    fn a_layer_switched_off_or_on_reads_the_drawing_once() {
        let lines = "10 10 m 200 200 l S\n".repeat(measure::snap::Limits::WITHIN_A_FRAME.segments + 1);
        let pdf = pdfcraft_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /Order [5 0 R] >> >> >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Properties << /L 5 0 R >> >> >>")
            .stream("", format!("{lines} /OC /L BDC 10 250 m 200 250 l S EMC"))
            .obj("<< /Type /OCG /Name (Existing) >>")
            .build();
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("plan.pdf", Arc::new(pdf)).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        let snaps = |state: &MeasureView| {
            let paths = state.paths.as_ref().and_then(|(_, _, g)| g.as_ref().ok()).expect("read");
            paths.snap([100.0, 251.0], 5.0, state.snaps).unwrap().is_some()
        };
        for on in [true, false, true] {
            session.set_layer_visible(id, 0, on);
            let doc = session.get(id).unwrap();
            assert!(!load_paths(&mut state, doc, 0), "nothing of the old layers is used meanwhile");
            assert!(!takes_clicks(&state));
            assert!(!load_paths(&mut state, doc, 0));
            assert_eq!(state.reads.as_ref().map(|q| q.run_inline(9)), Some(1), "one read");
            for _ in 0..3 {
                assert!(load_paths(&mut state, doc, 0) && state.pending_read.is_none(), "then it is at hand");
            }
            assert_eq!(snaps(&state), on);
        }
    }

    /// A small file can hold more than a frame can read: it goes to the queue, and comes whole.
    #[test]
    fn a_small_file_past_a_frames_limits_is_read_on_a_thread() {
        let lines = measure::snap::Limits::WITHIN_A_FRAME.segments + 1;
        let pdf = lined_pdf(lines);
        assert!(pdf.len() < SNAP_SMALL_FILE);
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("small.pdf", Arc::new(pdf)).unwrap();
        let doc = session.get(id).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0), "not read on the window's thread");
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(load_paths(&mut state, doc, 0));
        let geometry = state.paths.as_ref().and_then(|(_, _, g)| g.as_ref().ok()).expect("read");
        assert_eq!(geometry.segment_count(), lines);
        assert!(!geometry.truncated);
    }

    /// A read of another page is let finish before the next starts, and only then is it dropped.
    #[test]
    fn only_one_snapping_read_runs_at_a_time() {
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("big.pdf", Arc::new(lined_pdf(SNAP_SMALL_FILE / 20 + 1))).unwrap();
        let doc = session.get(id).unwrap();
        let reads = manual_reads();
        reads.submit((), Priority::VISIBLE, |_| (9, 9, Ok(measure::snap::Geometry::default())));
        let mut state = MeasureView { reads: Some(reads), pending_read: Some((9, 9)), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0));
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(9), "waits for it");
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(!load_paths(&mut state, doc, 0));
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(0), "then reads this page");
        assert!(state.paths.is_none(), "the other page's answer is dropped");
    }

    #[test]
    fn the_reading_message_goes_when_the_drawing_is_read() {
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("small.pdf", Arc::new(lined_pdf(10))).unwrap();
        let doc = session.get(id).unwrap();
        let mut state = MeasureView { error: Some(tl!("Reading the drawing for snapping…").into()), ..MeasureView::default() };
        let _ = snap_to_content(&mut state, doc, 0, [5.0, 5.0], 1.0, [5.0, 5.0]);
        assert_eq!(state.error, None);
    }

    #[test]
    fn clicks_wait_for_the_drawing_only_with_snapping_on() {
        let mut state = MeasureView { pending_read: Some((0, 0)), ..MeasureView::default() };
        assert!(!takes_clicks(&state));
        state.snap_enabled = false;
        assert!(takes_clicks(&state));
        state.snap_enabled = true;
        state.pending_read = None;
        assert!(takes_clicks(&state));
    }

    #[test]
    fn typed_ratios_are_read_leniently() {
        assert_eq!(parse_ratio("1:200"), Some(200.0));
        assert_eq!(parse_ratio(" 1 : 50 "), Some(50.0));
        assert_eq!(parse_ratio("1/20"), Some(20.0));
        assert_eq!(parse_ratio("250"), Some(250.0));
        assert_eq!(parse_ratio("1:2,5"), Some(2.5));
        assert_eq!(parse_ratio("2:1"), Some(0.5));
        assert_eq!(parse_ratio("1:0.001"), Some(1e-3));
    }

    #[test]
    fn invalid_ratios_are_refused() {
        for bad in [
            "", " ", ":", "1:", ":50", "1:0", "0", "-5", "1:-5", "0:5", "abc", "1:abc", "1:50:2", "1:inf", "NaN", "1e12", "1:1e12", "1:0.0001",
            "1:1e-6",
        ] {
            assert_eq!(parse_ratio(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ratios_are_written_as_people_say_them() {
        // Nothing is rounded away: the field reads the ratio that applies.
        for n in RATIOS.into_iter().chain([2.5, 0.5, 1.234, 0.001, 333.333333]) {
            assert_eq!(parse_ratio(&format_ratio(n)), Some(n), "1:{n}");
        }
    }

    #[test]
    fn every_offered_ratio_reads_paper_length_times_n_in_metres_whatever_the_unit_was() {
        for unit in ["mm", "cm", "m", "km", "in", "ft"] {
            for n in RATIOS {
                let mut state = MeasureView { unit: unit.into(), ..Default::default() };
                assert!(set_ratio(&mut state, n));
                assert_eq!(state.unit, "m");
                // 72 pt is one inch of paper: 25.4 mm x N, shown in metres.
                let v = measured(&state, [0.0, 0.0], [0.0, 72.0]);
                let expected = 25.4 * n / 1000.0;
                assert!((v - expected).abs() < 1e-9 * expected.max(1.0), "1:{n} in {unit} gave {v}, wanted {expected}");
            }
        }
    }

    #[test]
    fn the_smallest_ratio_keeps_the_real_distance_within_its_field() {
        let mut state = MeasureView::default();
        assert!(set_ratio(&mut state, parse_ratio("1:0.001").expect("ratio")));
        // The real-distance field accepts 0.000001 and no less.
        assert!(state.real_distance >= 0.000001, "{}", state.real_distance);
        assert!(!set_ratio(&mut state, 1e-4));
    }

    #[test]
    fn the_ratio_field_follows_the_scale_fields() {
        let display = crate::units::Unit::Points;
        let mut state = MeasureView::default();
        for n in [50.0, 2.5, 1.234, 0.001, 1e9] {
            assert!(set_ratio(&mut state, n));
            sync_ratio_text(&mut state, display);
            assert_eq!(state.ratio_text, format_ratio(n), "1:{n}");
        }
        // A hand edit that is still a drawing scale reads as its ratio, in another page unit too.
        assert!(set_ratio(&mut state, 50.0));
        state.page_unit = Some(PageUnit::Cm);
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1:5");
        state.page_unit = Some(PageUnit::Mm);
        state.real_distance = 0.1;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1:100");
        // One that isn't (another unit, or no ratio at all) empties it.
        state.unit = "ft".into();
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
        state.unit = "m".into();
        state.real_distance = 0.1 / 3.0;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
        state.drawing_points = 0.0;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
    }
}
