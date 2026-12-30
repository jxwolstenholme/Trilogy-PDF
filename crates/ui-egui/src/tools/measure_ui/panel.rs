//! The Measure panel: the tools, the drawing scale, the layer and look of new measurements, and the take-off so far.

use super::{
    DEFAULT_LAYER, Line, MeasureView, RATIOS, Resized, ScaleScope, Tool, format_ratio, page_unit_of, parse_ratio, ratio_of_fields, refresh_listing,
    saved_area, scale_fields, set_ratio, sync_ratio_text,
};
use crate::{LeftPanel, PdfCraftApp, QuickTool};
use craft::behavior::{CancelReason, DisplayOrder, EditEvent, IconId, ItemSource, Selection};
use craft::host::{PickRequest, Picked, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::{
    buttons::Button,
    choice::Checkbox,
    contract::{Bind, CollectionEvent, EditResponse, Entry, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing},
    form::{Field, Help, SliderField},
    layout_components::Row,
    list::{List, ListRow, RowEvent, RowInk, TrailingFace, TrailingPart},
    notices::Notice,
    pickers::{ComboBox, Select, UnitSelect},
    primitives::IconSpec,
    runtime::env::UnitKind,
    runtime::requests::ColorRequest,
    sections::Section,
    text::{NumberField, TextField},
};
use pdfcraft_engine::{
    Document, Edit,
    measure::{self, Kind, PageUnit, Scale, Total},
    scale_suggest::PageRatio,
};

/// The part of a layer's row that shows or hides it.
const EYE: TrailingPart = TrailingPart::new(0);

/// The part of a cut-out's row that puts it back.
const REMOVE: TrailingPart = TrailingPart::new(0);

/// How much smaller than drawn a sheet can be, as (label, how many times): paper sizes step by the square root of two.
const REDUCTIONS: [(&str, f64); 5] = [
    ("Full size", 1.0),
    ("One size down (A1 on A2)", std::f64::consts::SQRT_2),
    ("Two sizes down (A1 on A3)", 2.0),
    ("Three sizes down (A0 on A3)", 2.0 * std::f64::consts::SQRT_2),
    ("Four sizes down (A0 on A4)", 4.0),
];

/// The unit select's entry for a page unit.
fn unit_kind(unit: PageUnit) -> UnitKind {
    match unit {
        PageUnit::Pt => UnitKind::Points,
        PageUnit::In => UnitKind::Inches,
        PageUnit::Mm => UnitKind::Millimetres,
        PageUnit::Cm => UnitKind::Centimetres,
    }
}

/// The page unit a unit select entry stands for.
fn page_unit_of_kind(kind: UnitKind) -> Option<PageUnit> {
    PageUnit::ALL.into_iter().find(|u| unit_kind(*u) == kind)
}

/// What the scale to set is given by.
#[derive(Clone, Copy)]
enum Source {
    /// 1:N, for the paper as it is.
    Ratio(f64),
    /// The line drawn and its real length.
    Line,
    /// The page length and the real distance.
    Fields,
}

/// What the panel was asked to do this pass, done once it has let go of the document.
#[derive(Default)]
struct Asked {
    tool: Option<Tool>,
    /// Set the scale.
    scale: Option<Source>,
    /// The sheet size before another was chosen, which gives `scale`.
    resized: Option<f64>,
    /// Read the scales from the title blocks.
    suggest: bool,
    /// Show the page and select the measurement there: (page, index).
    select: Option<(usize, usize)>,
    /// Turn this layer of the document on or off.
    layer: Option<(usize, bool)>,
    /// Move the selected comments and measurements to the panel's layer.
    assign: bool,
    /// Go to this page.
    page: Option<usize>,
    /// What is cut out of the area at (page, index) from now on.
    cutouts: Option<(usize, usize, Vec<Vec<measure::Point>>)>,
    colour: Option<(Paint, ColorRequest)>,
    export: bool,
    export_totals: bool,
}

/// Draw the measurement panel.
pub(crate) fn panel(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((index, id)) = app.active_ids() else {
        Notice::new(Tone::Info, tl!("Open a PDF to measure it.")).show(ui);
        return;
    };
    let current = match app.quick_tool {
        QuickTool::Measure(t) => Some(t),
        _ => None,
    };
    let mut asked = Asked::default();
    let Some(doc) = app.session.get(id) else { return };
    let units = app.units;
    let page = app.views[index].current();
    let selected = app.views[index].session.comments.selection().len();
    let primary = app.views[index].session.comments.primary();
    let state = &mut app.views[index].session.measure;
    keep_line(state, current, ui.ctx().cumulative_frame_nr());
    refresh(state, doc, page, units);
    match current {
        Some(tool) => reading(ui, state, tool),
        None => {
            Notice::new(Tone::Neutral, tl!("Choose a tool from the measuring toolbar above the page, then click on the drawing.")).show(ui);
        }
    }
    if let Some(error) = &state.error {
        Notice::new(Tone::Bad, error.clone()).show(ui);
    }
    if current.is_none() {
        crate::selected_ui::section(app, ui);
    }
    let Some(doc) = app.session.get(id) else { return };
    let state = &mut app.views[index].session.measure;
    let room = if current == Some(Tool::Room) { super::room::section(ui, state, doc, &app.comment_prefs.author) } else { None };
    // What changes from one take-off to the next stays by the tools; the results come before the settings
    // that are chosen once.
    next_measurement(ui, state, doc, current, selected, &mut asked);
    let cutting = current.is_some_and(Tool::cuts);
    if let Some(area) = primary.or(state.cut_area.filter(|_| cutting)).and_then(|at| saved_area(state, at)).filter(|m| !m.extras.cutouts.is_empty()) {
        Section::new(tl!("Cut-outs")).show(ui, |ui, _| cutouts_section(ui, area, doc.allows_annotation(), &mut asked));
    }
    let chosen = app.views[index].session.comments.selection();
    let queued = app.views[index].session.pending_edit.is_some();
    let state = &mut app.views[index].session.measure;
    let details = Section::new(tl!("Area details"))
        .show(ui, |ui, _| super::schedule::details_section(ui, state, &chosen, doc.allows_annotation(), queued))
        .inner;
    Section::new(tl!("Drawing scale")).show(ui, |ui, _| scale_section(ui, state, doc, page, units, &mut asked));
    if doc.info.pages.len() > 1 {
        Section::new(tl!("Scales in this file")).show(ui, |ui, _| scales_section(ui, state, page, &mut asked));
    }
    Section::new(tl!("Totals by layer")).show(ui, |ui, _| totals_section(ui, state, doc, &mut asked));
    Section::new(tl!("Measurements in this file")).show(ui, |ui, _| listing_section(ui, state, &mut asked));
    // With something selected the look above is the selection's; a second one here would be mistaken for it.
    if current.is_some() || chosen.is_empty() {
        Section::new(tl!("New measurements")).show(ui, |ui, _| new_section(ui, state, current, &app.recent_colours, &mut asked));
    }
    if state.snap_enabled {
        Section::new(tl!("Snapping")).initially_open(false).show(ui, |ui, _| snap_section(ui, state));
    }
    let mut edit = room;
    if let Some(source) = asked.scale.filter(|_| doc.allows_annotation()) {
        let on = state.calibration.as_ref().filter(|_| matches!(source, Source::Line)).map_or(page, |line| line.page);
        match scale_from(state, doc, on, units, source) {
            Ok(made) => {
                edit = Some(made);
                state.own_edit = Some(asked.resized);
                // A line across the page in view and the next one: show what was set.
                if on != page && state.scale_scope == ScaleScope::This {
                    asked.page = Some(on);
                }
                // The next scale is for the page shown unless somebody says otherwise again.
                if !scale_targets(state, page, doc.info.pages.len()).is_ok_and(|on| on.contains(&page)) {
                    state.seeded_page = None;
                }
                state.scale_scope = ScaleScope::This;
                state.calibration = None;
                state.unread_number = false;
                state.error = None;
                // The line just calibrated from has done its work: the next click measures.
                if current == Some(Tool::Calibrate) {
                    asked.tool = Some(Tool::Distance);
                }
            }
            Err(e) => state.error = Some(e),
        }
    }
    if asked.assign {
        let layer = Some(state.layer.trim().to_owned()).filter(|l| !l.is_empty());
        edit = Some(Edit::SetLayer { items: app.views[index].session.comments.selection(), layer });
    }
    if let Some((page, index, cutouts)) = asked.cutouts {
        edit = Some(Edit::SetCutouts { page, index, cutouts });
    }
    let details = details.unwrap_or_default();
    // Details typed until this moment are kept too: a field is left by the click that asks for something else.
    edit = match (details.edit, edit) {
        (Some(details), Some(asked)) => Some(Edit::Batch { label: asked.label().to_string(), edits: vec![details, asked] }),
        (details, asked) => asked.or(details),
    };
    if details.open {
        super::schedule::open(app);
    }
    if let Some(to) = asked.page {
        app.views[index].go_to_page(to);
    }
    if edit.is_some() {
        app.views[index].session.pending_edit = edit;
    }
    if let Some((layer, visible)) = asked.layer
        && app.session.set_layer_visible(id, layer, visible)
    {
        app.views[index].invalidate_content();
    }
    if let Some((page, annotation)) = asked.select {
        app.views[index].go_to_page(page);
        app.views[index].session.comments.select_only((page, annotation));
        app.quick_tool = QuickTool::Select;
    }
    if let Some(tool) = asked.tool {
        start(app, index, tool);
    }
    if let Some(request) = asked.colour {
        ask_colour(app, index, request);
    }
    if asked.suggest {
        app.run_command(ui.ctx(), "measure.suggest_scales");
    }
    if asked.export {
        export_csv(app, false);
    }
    if asked.export_totals {
        export_csv(app, true);
    }
}

/// Take up `tool` with nothing measured yet.
pub(super) fn start(app: &mut PdfCraftApp, index: usize, tool: Tool) {
    let session = &mut app.views[index].session;
    let state = &mut session.measure;
    if tool.cuts() {
        state.cut_area = session.comments.primary();
    }
    state.cancel();
    state.error = None;
    if tool == Tool::Calibrate {
        state.calibration = None;
    }
    app.quick_tool = QuickTool::Measure(tool);
}

/// Take up the count tool with the dots of the saved count at `(page, index)`, to add to them and take some away.
pub(crate) fn resume_count(app: &mut PdfCraftApp, index: usize, at: (usize, usize)) {
    let Some(doc) = app.views.get(index).and_then(|_| app.active_ids()).and_then(|(_, id)| app.session.get(id)) else { return };
    let state = &mut app.views[index].session.measure;
    refresh_listing(state, doc);
    let Some((_, Ok(listing))) = state.listing.as_ref() else { return };
    let saved = listing.measurements.iter().find(|m| (m.page, m.index) == at && m.reading.kind == Kind::Count);
    let Some(points) = saved.map(|m| m.points.clone()) else { return };
    start(app, index, Tool::Count);
    let state = &mut app.views[index].session.measure;
    // In hand already as far as the pages are concerned, which otherwise start a tool with nothing placed.
    state.tool = Some(Tool::Count);
    state.page = Some(at.0);
    state.points = points;
    state.resumed = Some(at);
}

/// Let go of a line drawn to calibrate from once it is given up: for another tool, or by closing the panel or going to
/// another document since the panel asked for its length.
fn keep_line(state: &mut MeasureView, tool: Option<Tool>, frame: u64) {
    let away = state.shown_in.replace(frame).is_none_or(|last| last.saturating_add(1) < frame);
    if tool != Some(Tool::Calibrate) || away && state.calibration.as_ref().is_some_and(|line| line.asked) {
        state.calibration = None;
    }
    if let Some(line) = state.calibration.as_mut() {
        line.asked = true;
    }
}

/// Bring what the panel shows of the document up to date: the saved measurements and their totals after an edit, the
/// scale fields on a page not shown before or whose scale was changed elsewhere, as by Undo.
fn refresh(state: &mut MeasureView, doc: &Document, page: usize, units: crate::units::Unit) {
    refresh_listing(state, doc);
    if state.scales_at != Some(doc.edit_generation()) {
        state.scales_at = Some(doc.edit_generation());
        let now = doc.measurement_page_scales();
        state.scales = scales_by_page(doc, &now, units);
        sheet_size_of(state, now);
    }
    let arrived = state.seeded_page != Some(page);
    if arrived || state.seeded_scale.as_ref().is_none_or(|(at, ..)| *at != doc.edit_generation()) {
        // A line on a page left behind is given up.
        if state.seeded_page.is_some_and(|before| before != page) && state.calibration.as_ref().is_some_and(|line| line.page != page) {
            state.calibration = None;
        }
        state.seeded_page = Some(page);
        // One page unit (the one the scale's unit gives) and what it measures.
        if let Ok(a) = doc.measurement_to_user(page, [0.0, 0.0])
            && let Ok(scale) = doc.measurement_scale_or(page, a, units.per_point(), units.label())
            && let Ok(b) = doc.measurement_to_user(page, [page_unit_of(None, &scale.unit, units).points(), 0.0])
            && let Ok(reading) = measure::reading(Kind::Distance, &[a, b], &scale)
        {
            let set = doc.measurement_scale_set(page, a).is_ok_and(|set| set.is_some());
            let before = state.seeded_scale.replace((doc.edit_generation(), scale.clone(), set));
            // What is entered and not applied outlives edits that leave the scale alone.
            if !arrived && before.is_some_and(|(_, before, was)| before == scale && was == set) {
                return;
            }
            // The fields keep the units a scale just set was entered in.
            if !arrived && set && fields_give(state, reading.value / page_unit_of(None, &scale.unit, units).points(), &scale.unit, units) {
                state.blank = None;
                if !state.ratio_dirty {
                    sync_ratio_text(state, units);
                }
                return;
            }
            state.drawing_points = 1.0;
            state.real_distance = reading.value;
            state.unit = scale.unit;
            state.page_unit = None;
            state.precision = scale.precision;
            state.blank = (!set).then(|| scale_fields(state));
        }
        // One typed and not applied yet is still what the person wants, now for this page.
        if !state.ratio_dirty {
            sync_ratio_text(state, units);
        }
    }
}

/// The scale the fields give, as "1 in = 1 ft".
fn fields_text(state: &MeasureView, units: crate::units::Unit) -> Option<String> {
    let page_unit = page_unit_of(state.page_unit, &state.unit, units);
    let scale = Scale::ratio([0.0, 0.0], [1.0, 0.0], state.drawing_points, page_unit, state.real_distance, &state.unit, state.precision);
    scale.ok().map(|scale| scale.ratio)
}

/// Take the scales the pages have `now`. When Undo or Redo changed them over a choice of sheet size, the size goes back
/// or on with them.
fn sheet_size_of(state: &mut MeasureView, now: Vec<Option<Scale>>) {
    let before = std::mem::replace(&mut state.page_scales, now);
    let own = state.own_edit.take();
    if before == state.page_scales {
        return;
    }
    match own {
        Some(Some(size)) => {
            let made = Resized { scales: [before, state.page_scales.clone()], reduction: [size, state.reduction] };
            if !state.resized.contains(&made) {
                state.resized.push(made);
            }
        }
        // Another scale was set, which can be one there was before.
        Some(None) => {}
        None => {
            let back = |r: &Resized| match (&r.scales, r.reduction) {
                ([from, to], [small, large]) if *to == before && *from == state.page_scales && large == state.reduction => Some(small),
                ([from, to], [small, large]) if *from == before && *to == state.page_scales && small == state.reduction => Some(large),
                _ => None,
            };
            if let Some(size) = state.resized.iter().rev().find_map(back) {
                state.reduction = size;
            }
        }
    }
}

/// Whether the scale fields say that a point on the page is `per_point` of `unit`.
fn fields_give(state: &MeasureView, per_point: f64, unit: &str, units: crate::units::Unit) -> bool {
    let given = state.real_distance / (state.drawing_points * page_unit_of(state.page_unit, &state.unit, units).points());
    state.unit.trim() == unit && (given - per_point).abs() <= per_point.abs() * 1e-6
}

pub(super) fn tool_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Distance => tl!("Distance"),
        Tool::Perimeter => tl!("Perimeter"),
        Tool::Area => tl!("Area"),
        Tool::Room => tl!("Room area"),
        Tool::Rectangle => tl!("Rectangle"),
        Tool::Cutout => tl!("Cut out rectangle"),
        Tool::CutoutShape => tl!("Cut out shape"),
        Tool::Volume => tl!("Volume"),
        Tool::Count => tl!("Count"),
        Tool::Angle => tl!("Angle"),
        Tool::Radius => tl!("Radius"),
        Tool::Diameter => tl!("Diameter"),
        Tool::Calibrate => tl!("Calibrate"),
        Tool::Align => tl!("Line up"),
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Distance => tl!("Distance"),
        Kind::Perimeter => tl!("Perimeter"),
        Kind::Area => tl!("Area"),
        Kind::Volume => tl!("Volume"),
        Kind::Count => tl!("Count"),
        Kind::Angle => tl!("Angle"),
        Kind::Radius => tl!("Radius"),
        Kind::Diameter => tl!("Diameter"),
    }
}

/// How the tool in hand works, or what it reads so far.
fn reading(ui: &mut egui::Ui, state: &MeasureView, tool: Tool) {
    let Some(reading) = &state.reading else {
        Notice::new(Tone::Neutral, tool.hint())
            .lines([tl!("Hold Shift for 45° steps. Backspace removes the last point. Escape starts again, and once more puts the tool away.")])
            .show(ui);
        return;
    };
    let mut lines = Vec::new();
    if matches!(tool, Tool::Distance | Tool::Calibrate) {
        lines.push(format!("X: {:.3}   Y: {:.3}", reading.delta_x, reading.delta_y));
        lines.push(format!("{}: {:.2}°", tl!("Angle"), reading.angle));
    }
    if let Some(scale) = state.scale.as_ref().filter(|_| tool != Tool::Count) {
        lines.push(scale.ratio.clone());
    }
    Notice::new(Tone::Neutral, reading.label.clone()).lines(lines).show(ui);
}

/// Whether the scale set on `page` is a plain drawing scale, its N; and how it is worded.
pub(super) fn scale_status(doc: &Document, page: usize, units: crate::units::Unit) -> Option<String> {
    let at = doc.info.pages.get(page).map(|p| p.view_to_user(p.width / 2.0, p.height / 2.0))?;
    let scale = doc.measurement_scale_set(page, [f64::from(at[0]), f64::from(at[1])]).ok()??;
    scale_name(doc, page, scale, units)
}

/// `scale` of `page` as it is worded: "1:50" for a plain drawing scale.
pub(crate) fn scale_name(doc: &Document, page: usize, scale: Scale, units: crate::units::Unit) -> Option<String> {
    let a = doc.measurement_to_user(page, [0.0, 0.0]).ok()?;
    let b = doc.measurement_to_user(page, [PageUnit::Mm.points(), 0.0]).ok()?;
    let mut read = MeasureView { drawing_points: 1.0, page_unit: Some(PageUnit::Mm), unit: scale.unit.clone(), ..MeasureView::default() };
    read.real_distance = measure::reading(Kind::Distance, &[a, b], &scale).ok()?.value;
    Some(ratio_of_fields(&read, units).map_or(scale.ratio, format_ratio))
}

/// The scales set in the file, in the order they first come up, and the pages with each.
fn scales_by_page(doc: &Document, scales: &[Option<Scale>], units: crate::units::Unit) -> Vec<(Option<String>, Vec<usize>)> {
    let mut same: Vec<(&Option<Scale>, Vec<usize>)> = Vec::new();
    for (page, scale) in scales.iter().enumerate() {
        match same.iter_mut().find(|(s, _)| **s == *scale) {
            Some((_, pages)) => pages.push(page),
            None => same.push((scale, vec![page])),
        }
    }
    let mut named: Vec<(Option<String>, Vec<usize>)> = Vec::new();
    for (scale, pages) in same {
        // Two that read the same, such as one in metres and one in millimetres, are one to a reader.
        let name = scale.clone().zip(pages.first()).and_then(|(scale, page)| scale_name(doc, *page, scale, units));
        match named.iter_mut().find(|(n, _)| *n == name) {
            Some((_, all)) => all.extend(pages),
            None => named.push((name, pages)),
        }
    }
    named
}

/// Which pages are at which scale; a pick goes to the first of them.
fn scales_section(ui: &mut egui::Ui, state: &MeasureView, page: usize, asked: &mut Asked) {
    let mut selection = Selection::default();
    let out = List::new(tl!("Scales in this file"))
        .select(SelectMode::Single)
        .sizing(Sizing::Content)
        .natural_height(true)
        .selection(Bind::bound(&mut selection))
        .show_items(ui, &PanelRows(state.scales.len()), &mut |&at, icx| match state.scales.get(at) {
            Some((name, pages)) => {
                let words = if pages.len() == 1 { tl!("Page {pages}") } else { tl!("Pages {pages}") };
                let on = crate::i18n::fmt(words, &[("pages", &craft::pages::format_pages(pages))]);
                let row = ListRow::new(on).cells(icx.cells()).state(icx.row.clone());
                match name {
                    Some(name) => row.trailing(name.clone()),
                    None => row.trailing(tl!("Not set")).ink(RowInk::Dimmed),
                }
            }
            None => ListRow::spacer(),
        });
    if out.events.iter().any(|e| !matches!(e, CollectionEvent::Column(_)))
        && let Some((_, pages)) = selection.lead.and_then(|at| state.scales.get(at))
    {
        // Again on the page shown, it goes to the next one with that scale.
        asked.page = pages.iter().find(|p| **p > page).or(pages.first()).copied().filter(|p| *p != page);
    }
}

/// What is left of an area, and what was cut out of it.
fn cutouts_section(ui: &mut egui::Ui, area: &measure::Measurement, editable: bool, asked: &mut Asked) {
    let size = |outline: &[measure::Point]| measure::reading(Kind::Area, outline, &area.scale).map(|r| r.label).unwrap_or_default();
    let whole = crate::i18n::fmt(tl!("{area} before cut-outs"), &[("area", &size(&area.points))]);
    Notice::new(Tone::Neutral, area.reading.label.clone()).lines([whole]).show(ui);
    let cutouts = &area.extras.cutouts;
    let out = List::<usize>::new(tl!("Cut-outs"))
        .sizing(Sizing::Content)
        .natural_height(true)
        .selection(Bind::given(Selection::default()))
        .show_items(ui, &PanelRows(cutouts.len()), &mut |&at, icx| {
            let name = crate::i18n::fmt(tl!("Cut-out {n}"), &[("n", &at.saturating_add(1).to_string())]);
            let row = ListRow::new(name).cells(icx.cells()).state(icx.row.clone()).trailing(cutouts.get(at).map(|c| size(c)).unwrap_or_default());
            if editable {
                row.trailing_part(REMOVE, TrailingFace::Icon(IconSpec::svg(IconId::new("trash-2"))), tl!("Put this part back"))
            } else {
                row
            }
        });
    let without = |at: usize| cutouts.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, c)| c.clone()).collect();
    for event in out.events {
        if let CollectionEvent::Item(at, RowEvent::Trailing { part, .. }) = event
            && part == REMOVE
        {
            asked.cutouts = Some((area.page, area.index, without(at)));
        }
    }
    if Button::new(tl!("Remove all cut-outs")).enabled(editable).show(ui).clicked() {
        asked.cutouts = Some((area.page, area.index, Vec::new()));
    }
}

fn scale_section(ui: &mut egui::Ui, state: &mut MeasureView, doc: &Document, page: usize, units: crate::units::Unit, asked: &mut Asked) {
    let paper = doc.info.pages.get(page).map(|p| {
        let mm = |points: f32| format!("{:.0}", f64::from(points) / PageUnit::Mm.points());
        crate::i18n::fmt(tl!("This page is {w} × {h} mm."), &[("w", &mm(p.width)), ("h", &mm(p.height))])
    });
    match scale_status(doc, page, units) {
        Some(scale) => Notice::new(Tone::Good, crate::i18n::fmt(tl!("This page is set to {scale}."), &[("scale", &scale)])).lines(paper).show(ui),
        None => Notice::new(Tone::Warn, tl!("No scale is set on this page, so lengths are read as true size on paper.")).lines(paper).show(ui),
    };
    let editable = doc.allows_annotation();
    if let Some(Line { real: typed, unit, .. }) = state.calibration.as_mut() {
        Notice::new(Tone::Info, tl!("Now enter the real length of the line you drew, such as 5400 mm, 5.4 m or 17' 8\".")).show(ui);
        let field = Field::new(tl!("Real length"))
            .id_salt("measure-calibrated")
            .help(Help::Text(crate::i18n::fmt(tl!("A number without a unit is in {unit}."), &[("unit", unit)]).into()))
            .show(ui, |ui, _| TextField::new(tl!("Real length"), Bind::bound(typed)).submits().show(ui));
        let entered = field.inner.as_ref().is_some_and(|t| t.submitted);
        if Button::new(tl!("Set scale from this line")).enabled(!typed.trim().is_empty()).show(ui).clicked() || entered {
            asked.scale = Some(Source::Line);
        }
    }
    // "1:N" fills the fields below and applies on Enter, as does picking a common scale at once. Typed and left, it
    // waits for the button, so what is chosen below goes with it.
    let before = state.ratio_text.clone();
    // Fields that give no 1:N, such as 1 in = 1 ft, are said in their own words: that is what Apply scale sets.
    let shown = if state.ratio_text.is_empty() && state.blank.as_ref() != Some(&scale_fields(state)) { fields_text(state, units) } else { None };
    let ratio_text = &mut state.ratio_text;
    let typed = Field::new(tl!("Drawing scale")).id_salt("measure-ratio").show(ui, |ui, _| {
        TextField::new(tl!("Scale"), Bind::bound(ratio_text)).placeholder(shown.clone().unwrap_or_default()).submits().enabled(editable).show(ui)
    });
    if state.ratio_text != before {
        type_ratio(state);
    }
    if typed.inner.as_ref().is_some_and(|t| t.submitted) && state.ratio_dirty {
        apply_typed(state, asked);
    }
    if state.ratio_dirty {
        let text = match parse_ratio(&state.ratio_text) {
            Some(n) => waiting(state, n, page, doc.info.pages.len()),
            None => tl!("Enter a scale such as 1:50.").to_owned(),
        };
        Notice::new(Tone::Info, text).show(ui);
    }
    let ratios: Vec<Entry<String>> = RATIOS.iter().map(|&n| Entry::new(format_ratio(n), format_ratio(n))).collect();
    // While something else waits none of them is in use, and each can be picked.
    let in_use = if state.ratio_dirty || state.calibration.is_some() { String::new() } else { state.ratio_text.clone() };
    let common = Field::new(tl!("Common scales"))
        .id_salt("measure-common")
        .show(ui, |ui, _| Select::new(tl!("Common scales"), Bind::given(in_use.clone()), &ratios).enabled(editable).show(ui));
    if let Some(text) = common.inner.as_ref().and_then(|c| c.value())
        && (state.ratio_dirty || state.calibration.is_some() || *text != state.ratio_text)
    {
        state.ratio_text.clone_from(text);
        type_ratio(state);
        apply_typed(state, asked);
    }
    let sizes: Vec<Entry<usize>> = REDUCTIONS.iter().enumerate().map(|(i, (name, _))| Entry::new(i, tl!(name))).collect();
    let at = REDUCTIONS.iter().position(|(_, by)| (by - state.reduction).abs() < 1e-9).unwrap_or(0);
    let size = Field::new(tl!("Sheet printed at"))
        .id_salt("measure-reduction")
        .show(ui, |ui, _| Select::new(tl!("Sheet printed at"), Bind::given(at), &sizes).enabled(editable).show(ui));
    if let Some((_, by)) = size.inner.as_ref().and_then(|c| c.value()).and_then(|i| REDUCTIONS.get(*i))
        && (by - state.reduction).abs() > 1e-9
    {
        // The scale already chosen is the drawing's own: only what the paper makes of it changes.
        let chosen = ratio_of_fields(state, units).filter(|_| !state.ratio_dirty).map(|n| n / state.reduction * by);
        let before = std::mem::replace(&mut state.reduction, *by);
        match chosen {
            // A line gives the scale of the paper as it is; this is for when it is given up.
            Some(n) if state.calibration.is_some() => _ = set_ratio(state, n),
            Some(n) => {
                state.ratio_dirty = true;
                asked.scale = Some(Source::Ratio(n));
                asked.resized = Some(before);
            }
            None => {}
        }
    }
    if doc.info.pages.len() > 1 {
        let scopes = [
            Entry::new(ScaleScope::This, tl!("This page")),
            Entry::new(ScaleScope::Pages, tl!("Some pages")),
            Entry::new(ScaleScope::All, tl!("All pages")),
        ];
        Field::new(tl!("Set scale on")).id_salt("measure-scale-scope").show(ui, |ui, _| {
            Select::new(tl!("Set scale on"), Bind::bound(&mut state.scale_scope), &scopes).show(ui);
        });
        if state.scale_scope == ScaleScope::Pages {
            Field::new(tl!("Pages")).id_salt("measure-scale-pages").show(ui, |ui, _| {
                TextField::new(tl!("Pages"), Bind::bound(&mut state.scale_pages)).placeholder(tl!("1-4, 7")).show(ui);
            });
        }
    }
    Checkbox::new(Bind::bound(&mut state.update_existing)).label(tl!("Correct existing measurements too")).show(ui);
    let mut apply = false;
    Row::new().wrap(true).show(ui, |ui, _| {
        if Button::new(tl!("Calibrate from two points")).show(ui).clicked() {
            asked.tool = Some(Tool::Calibrate);
        }
        asked.suggest |= Button::new(tl!("Suggest scales from title blocks…")).enabled(editable).show(ui).clicked();
        apply |= Button::new(tl!("Apply scale")).enabled(editable).show(ui).clicked();
    });
    let fields = scale_fields(state);
    let more = Section::new(tl!("More scale options")).initially_open(false).show(ui, |ui, _| advanced_scale(ui, state, units));
    // A hand edit of the fields leaves the 1:N field showing the old ratio, or one typed before: say the new one. The
    // unit is also a line's, whose length can be typed without one.
    let after = scale_fields(state);
    if after != fields {
        if (after.0, after.1, after.3) != (fields.0, fields.1, fields.3) {
            state.calibration = None;
        } else if let Some(line) = state.calibration.as_mut() {
            line.unit.clone_from(&state.unit);
        }
        sync_ratio_text(state, units);
    }
    if !apply {
        return;
    }
    // Whichever was entered last is applied.
    if more.inner.unwrap_or(false) || std::mem::take(&mut state.unread_number) {
        state.unread_number = false;
        state.error = Some(not_a_number());
    } else if state.ratio_dirty {
        apply_typed(state, asked);
    } else if state.calibration.is_some() {
        asked.scale = Some(Source::Line);
    } else if state.blank.as_ref() == Some(&after) {
        state.error = Some(tl!("Enter a scale such as 1:50.").into());
    } else {
        asked.scale = Some(Source::Fields);
    }
}

/// The text of the "1:N" field was entered: it is what waits to be applied, and nothing entered before is.
fn type_ratio(state: &mut MeasureView) {
    state.ratio_dirty = true;
    state.calibration = None;
    state.unread_number = false;
}

/// Ask for the scale typed as "1:N" to be applied, or say that it can't be read. It waits until it is applied.
fn apply_typed(state: &mut MeasureView, asked: &mut Asked) {
    match parse_ratio(&state.ratio_text) {
        Some(n) => asked.scale = Some(Source::Ratio(n * state.reduction)),
        None => state.error = Some(tl!("Enter a scale such as 1:50.").into()),
    }
}

/// That 1:`n` is typed and not applied, and to which pages it will be.
fn waiting(state: &MeasureView, n: f64, page: usize, count: usize) -> String {
    let scale = format_ratio(n);
    let listed = craft::pages::parse_pages(&state.scale_pages, count).ok().filter(|pages| !pages.is_empty());
    match (state.scale_scope, listed) {
        (ScaleScope::This, _) if count > 1 => crate::i18n::fmt(
            tl!("{scale} is not applied yet. Press Enter in the field or choose Apply scale to set it on page {page}."),
            &[("scale", &scale), ("page", &page.saturating_add(1).to_string())],
        ),
        (ScaleScope::Pages, Some(pages)) => crate::i18n::fmt(
            tl!("{scale} is not applied yet. Press Enter in the field or choose Apply scale to set it on these pages: {pages}."),
            &[("scale", &scale), ("pages", &craft::pages::format_pages(&pages))],
        ),
        (ScaleScope::All, _) if count > 1 => crate::i18n::fmt(
            tl!("{scale} is not applied yet. Press Enter in the field or choose Apply scale to set it on all pages."),
            &[("scale", &scale)],
        ),
        _ => crate::i18n::fmt(tl!("{scale} is not applied yet. Press Enter in the field or choose Apply scale."), &[("scale", &scale)]),
    }
}

/// The scale as "this much paper is this much building", its decimals and the part of the page it covers. Whether one of
/// the numbers is still being typed and can't be read as it is.
fn advanced_scale(ui: &mut egui::Ui, state: &mut MeasureView, units: crate::units::Unit) -> bool {
    let mut unfinished = false;
    let mut unread = state.unread_number;
    let mut look = |shown: Option<&EditResponse<Option<f64>>>, value: Option<f64>| {
        let Some(shown) = shown else { return };
        unfinished |= shown.unparsed;
        // A field left empty or on something that is no number shows its old value again.
        let refused = matches!(shown.events.last(), Some(EditEvent::Cancel { reason, .. }) if *reason != CancelReason::Escape);
        if refused || value.is_none() {
            unread = true;
        } else if !shown.events.is_empty() {
            unread = false;
        }
    };
    let page_unit = page_unit_of(state.page_unit, &state.unit, units);
    let unit_entries: Vec<Entry<UnitKind>> = PageUnit::ALL.iter().map(|&u| Entry::new(unit_kind(u), u.label())).collect();
    let mut drawing = Some(state.drawing_points);
    let mut picked_unit = unit_kind(page_unit);
    let shown = Field::new(tl!("Page length")).id_salt("measure-page-length").show(ui, |ui, _| {
        UnitSelect::new(tl!("Page length"), Bind::bound(&mut drawing), Bind::bound(&mut picked_unit), &unit_entries).range(0.000001..=1e9).show(ui)
    });
    look(shown.inner.as_deref(), drawing);
    state.drawing_points = drawing.unwrap_or(state.drawing_points);
    if picked_unit != unit_kind(page_unit) {
        state.page_unit = page_unit_of_kind(picked_unit);
    }
    let mut real = Some(state.real_distance);
    let shown = Field::new(tl!("Real distance"))
        .id_salt("measure-real")
        .show(ui, |ui, _| NumberField::new(tl!("Real distance"), Bind::bound(&mut real)).range(0.000001..=1e9).show(ui));
    look(shown.inner.as_deref(), real);
    state.real_distance = real.unwrap_or(state.real_distance);
    Field::new(tl!("Unit")).id_salt("measure-unit").show(ui, |ui, _| {
        TextField::new(tl!("Unit"), Bind::bound(&mut state.unit)).show(ui);
    });
    let mut precision = Some(f64::from(state.precision));
    let shown = Field::new(tl!("Decimals"))
        .id_salt("measure-decimals")
        .show(ui, |ui, _| NumberField::new(tl!("Decimals"), Bind::bound(&mut precision)).range(0.0..=6.0).step(1.0).show(ui));
    look(shown.inner.as_deref(), precision);
    state.precision = precision.map_or(state.precision, |p| p.round().clamp(0.0, 6.0) as u8);
    Checkbox::new(Bind::bound(&mut state.whole_page)).label(tl!("Entire page")).show(ui);
    if !state.whole_page {
        Notice::new(Tone::Neutral, tl!("Viewport rectangle in page points (x, y, width, height)")).show(ui);
        for (i, name) in [tl!("X"), tl!("Y"), tl!("Width"), tl!("Height")].into_iter().enumerate() {
            if let Some(v) = state.rect.get_mut(i) {
                let mut value = Some(*v);
                let shown = NumberField::new(name, Bind::bound(&mut value)).range(0.0..=1e9).show(ui);
                look(Some(&shown), value);
                *v = value.unwrap_or(*v);
            }
        }
    }
    Field::new(tl!("Viewport")).id_salt("measure-viewport").show(ui, |ui, _| {
        TextField::new(tl!("Viewport"), Bind::bound(&mut state.name)).show(ui);
    });
    // Said once the pointer is up: a line more in the panel would move the button being clicked from under it.
    if unread && state.error.is_none() && !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        state.error = Some(not_a_number());
    }
    state.unread_number = unread;
    unfinished
}

fn not_a_number() -> String {
    tl!("A number of the scale could not be read, so it was not used. Enter it again, such as 2.5.").into()
}

/// A typed length and its unit; a bare number is in `unit`.
fn real_length(typed: &str, unit: &str) -> Result<(f64, String), String> {
    let length = measure::length::parse_length(typed).map_err(|e| e.to_string())?;
    Ok((length.value, length.unit.map_or_else(|| unit.to_owned(), |u| u.label().to_owned())))
}

/// The pages the panel's scale is for, with `page` the one shown.
fn scale_targets(state: &MeasureView, page: usize, count: usize) -> Result<Vec<usize>, String> {
    match state.scale_scope {
        ScaleScope::This => Ok(vec![page]),
        ScaleScope::All => Ok((0..count).collect()),
        ScaleScope::Pages => {
            let pages = craft::pages::parse_pages(&state.scale_pages, count).map_err(|e| e.to_string())?;
            if pages.is_empty() { Err(tl!("Enter the pages this scale is for, such as 1-4, 7.").into()) } else { Ok(pages) }
        }
    }
}

/// The edit that sets the scale `source` gives, with the scale fields brought to say it. When it can't be made they stay
/// as they were, and what was entered goes on waiting.
fn scale_from(state: &mut MeasureView, doc: &Document, page: usize, units: crate::units::Unit, source: Source) -> Result<Edit, String> {
    let before = (state.drawing_points, state.real_distance, state.unit.clone(), state.page_unit);
    let text = state.ratio_text.clone();
    let dirty = state.ratio_dirty;
    let set = match source {
        Source::Ratio(n) => set_ratio(state, n).then_some(()).ok_or_else(|| tl!("Enter a scale such as 1:50.").to_owned()),
        Source::Line => set_from_line(state, units),
        Source::Fields => Ok(()),
    };
    let made = set.and_then(|()| scale_edit(state, doc, page, units));
    if made.is_err() {
        (state.drawing_points, state.real_distance, state.unit, state.page_unit) = before;
        (state.ratio_text, state.ratio_dirty) = (text, dirty);
    }
    made
}

/// Bring the scale fields to say that the line drawn is as long as was typed.
fn set_from_line(state: &mut MeasureView, units: crate::units::Unit) -> Result<(), String> {
    let line = state.calibration.as_ref().filter(|line| !line.real.trim().is_empty());
    let line = line.ok_or_else(|| tl!("Enter the real length of the line you drew, such as 5400 mm, or put it aside with Escape.").to_owned())?;
    let paper = line.paper;
    let (length, unit) = real_length(&line.real, &line.unit)?;
    state.drawing_points = paper / page_unit_of(state.page_unit, &unit, units).points();
    state.real_distance = length;
    state.unit = unit;
    sync_ratio_text(state, units);
    Ok(())
}

/// The edit that puts the panel's scale on the pages it is for, and corrects the measurements there.
fn scale_edit(state: &MeasureView, doc: &Document, page: usize, units: crate::units::Unit) -> Result<Edit, String> {
    let page_unit = page_unit_of(state.page_unit, &state.unit, units);
    let set = |page: usize| -> Result<Edit, String> {
        let (paper, real) = ((state.drawing_points, page_unit), (state.real_distance, state.unit.as_str()));
        let part = (!state.whole_page).then_some(state.rect);
        PageRatio { page, name: &state.name, paper, real, precision: state.precision, part }.edit(doc)
    };
    let pages = scale_targets(state, page, doc.info.pages.len())?;
    let mut edits: Vec<Edit> = pages.iter().copied().map(set).collect::<Result<_, _>>()?;
    if state.update_existing {
        let listing = state.listing.as_ref().and_then(|(_, l)| l.as_ref().ok());
        let measured = |page: usize| listing.is_some_and(|l| l.measurements.iter().any(|m| m.page == page));
        if state.scale_scope == ScaleScope::All {
            edits.extend(pages.iter().any(|p| measured(*p)).then_some(Edit::RescaleMeasurements { page: None }));
        } else {
            edits.extend(pages.iter().filter(|p| measured(**p)).map(|p| Edit::RescaleMeasurements { page: Some(*p) }));
        }
    }
    Ok(match <[Edit; 1]>::try_from(edits) {
        Ok([edit]) => edit,
        Err(edits) => Edit::Batch { label: "Set drawing scale".into(), edits },
    })
}

/// The layer the next measurement goes on, and what its tool needs to know first.
fn next_measurement(ui: &mut egui::Ui, state: &mut MeasureView, doc: &Document, current: Option<Tool>, selected: usize, asked: &mut Asked) {
    layer_field(ui, doc, &mut state.layer, DEFAULT_LAYER, "measure-layer");
    if selected > 0 && Button::new(tl!("Move selection to this layer")).enabled(doc.allows_annotation()).show(ui).clicked() {
        asked.assign = true;
    }
    if current == Some(Tool::Volume) {
        let mut depth = Some(state.depth);
        let name = crate::i18n::fmt(tl!("Depth ({unit})"), &[("unit", &state.unit)]);
        Field::new(name.clone()).id_salt("measure-depth").show(ui, |ui, _| {
            NumberField::new(name.clone(), Bind::bound(&mut depth)).range(0.000001..=1e6).show(ui);
        });
        state.depth = depth.unwrap_or(state.depth);
    }
    if current.is_some_and(|t| t.kind().is_polygon() && !t.cuts()) {
        Checkbox::new(Bind::bound(&mut state.deduct)).label(tl!("Deduct from the total (openings, voids)")).show(ui);
    }
    Checkbox::new(Bind::bound(&mut state.snap_enabled)).label(tl!("Snap to drawing")).show(ui);
}

/// What of the next measurements a colour is picked for.
#[derive(Clone, Copy)]
pub(super) enum Paint {
    Line,
    Figure,
}

/// Open the colour picker for the next measurements of the tab `index`.
pub(super) fn ask_colour(app: &mut PdfCraftApp, index: usize, (paint, request): (Paint, ColorRequest)) {
    app.open_colour_picker(crate::colour_picker::PickerHost::App, request, move |app: &mut PdfCraftApp, _: &egui::Context, colour| {
        let Some(view) = app.views.get_mut(index) else { return };
        let colour = crate::comments::colours::to_rgb(colour);
        match paint {
            Paint::Line => view.session.measure.color = colour,
            Paint::Figure => view.session.measure.figure.color = Some(colour),
        }
    });
}

/// How the next measurements are drawn; the toolbar offers it too, and `key` tells the two places apart.
pub(super) fn look_controls(
    ui: &mut egui::Ui,
    state: &mut MeasureView,
    current: Option<Tool>,
    recent: &crate::comments::RecentColours,
    key: &str,
) -> Option<(Paint, ColorRequest)> {
    let pick = crate::comments::colours::labelled_palette(ui, tl!("Colour"), Some(state.color), &format!("{key}.colour"), recent);
    if let Some(colour) = pick.picked {
        state.color = colour;
    }
    let mut asked = pick.request.map(|r| (Paint::Line, r));
    opacity_controls(ui, state, current);
    SliderField::new(tl!("Line thickness"), Bind::bound(&mut state.width), 0.25..=8.0).show(ui);
    // A count is dots alone.
    if current != Some(Tool::Count) {
        let mut size = state.figure.size;
        SliderField::new(tl!("Text size"), Bind::bound(&mut size), crate::comments::TEXT_SIZES).unit("pt").show(ui);
        state.figure.size = size.round();
        let colour = Field::new(tl!("Text colour"))
            .id_salt(format!("{key}-text-colour"))
            .show(ui, |ui, _| crate::comments::figure_choice(ui, state.figure.color, &format!("{key}.text"), recent));
        if let Some(colour) = colour.inner {
            if let Some(c) = colour.choice {
                state.figure.color = c;
            }
            asked = asked.or(colour.request.map(|r| (Paint::Figure, r)));
        }
    }
    asked
}

fn opacity_controls(ui: &mut egui::Ui, state: &mut MeasureView, current: Option<Tool>) {
    let areas = current.is_none_or(|t| t.kind().is_polygon());
    let opacity = if areas && state.fill { tl!("Line opacity") } else { tl!("Opacity") };
    SliderField::new(opacity, Bind::bound(&mut state.opacity), 10.0..=100.0).unit("%").show(ui);
    if areas {
        Checkbox::new(Bind::bound(&mut state.fill)).label(tl!("Tint measured areas")).show(ui);
        if state.fill {
            SliderField::new(tl!("Fill opacity"), Bind::bound(&mut state.fill_opacity), 5.0..=100.0).unit("%").show(ui);
        }
    }
}

/// The label and look the next measurements take.
fn new_section(ui: &mut egui::Ui, state: &mut MeasureView, current: Option<Tool>, recent: &crate::comments::RecentColours, asked: &mut Asked) {
    Field::new(tl!("Label")).id_salt("measure-label").show(ui, |ui, _| {
        TextField::new(tl!("Label"), Bind::bound(&mut state.label)).show(ui);
    });
    asked.colour = look_controls(ui, state, current, recent, "measure");
}

/// A layer to pick or name, offering the document's own and `usual`. Empty is no layer.
pub(crate) fn layer_field(ui: &mut egui::Ui, doc: &Document, layer: &mut String, usual: &str, salt: &str) {
    let mut names: Vec<&str> = doc.info.layers.iter().map(|l| l.name.as_str()).collect();
    if !names.contains(&usual) {
        names.insert(0, usual);
    }
    let entries: Vec<Entry<String>> = names.into_iter().map(|n| Entry::new(n.to_owned(), n.to_owned())).collect();
    Field::new(tl!("Layer")).id_salt(salt).show(ui, |ui, _| {
        ComboBox::new(tl!("Layer"), Bind::bound(layer), &entries).placeholder(tl!("No layer")).show(ui);
    });
}

/// What a point snaps to, and from how far.
fn snap_section(ui: &mut egui::Ui, state: &mut MeasureView) {
    Checkbox::new(Bind::bound(&mut state.snaps.endpoints)).label(tl!("Endpoints")).show(ui);
    Checkbox::new(Bind::bound(&mut state.snaps.midpoints)).label(tl!("Midpoints")).show(ui);
    Checkbox::new(Bind::bound(&mut state.snaps.intersections)).label(tl!("Intersections")).show(ui);
    Checkbox::new(Bind::bound(&mut state.snaps.paths)).label(tl!("Paths")).show(ui);
    SliderField::new(tl!("Sensitivity"), Bind::bound(&mut state.sensitivity), 1.0..=20.0).show(ui);
}

/// A line of the totals: a layer, then what is measured on it.
enum TotalLine<'a> {
    Layer(Option<&'a str>),
    Total(&'a Total),
}

/// A total as it is read out: "96.00 m² (1033.34 ft²)", or how many for a count.
fn total_text(total: &Total) -> String {
    if total.kind == Kind::Count {
        return format!("{}", total.value);
    }
    let unit = |u: &str| u.replace("^2", "²").replace("^3", "³");
    let main = format!("{:.2} {}", total.value, unit(&total.unit));
    match (&total.converted, &total.converted_unit) {
        (Some(value), Some(other)) => format!("{main} ({value:.2} {})", unit(other)),
        _ => main,
    }
}

fn totals_section(ui: &mut egui::Ui, state: &MeasureView, doc: &Document, asked: &mut Asked) {
    if state.totals.is_empty() {
        Notice::new(Tone::Neutral, tl!("Nothing measured yet.")).show(ui);
        return;
    }
    let mut lines = Vec::new();
    let mut last = None;
    for total in &state.totals {
        let layer = total.layer.as_deref();
        if last != Some(layer) {
            lines.push(TotalLine::Layer(layer));
            last = Some(layer);
        }
        lines.push(TotalLine::Total(total));
    }
    let layer_at = |name: &str| doc.info.layers.iter().position(|l| l.name == name);
    let out = List::<usize>::new(tl!("Totals by layer"))
        .sizing(Sizing::Content)
        .natural_height(true)
        .selection(Bind::given(Selection::default()))
        .show_items(ui, &PanelRows(lines.len()), &mut |&at, icx| match lines.get(at) {
            Some(TotalLine::Layer(name)) => {
                let row = ListRow::new(name.map_or_else(|| tl!("No layer").to_owned(), str::to_owned))
                    .section_heading()
                    .cells(icx.cells())
                    .state(icx.row.clone());
                match name.and_then(layer_at).and_then(|i| doc.info.layers.get(i)) {
                    Some(l) => {
                        let (icon, tip) = if l.visible { ("eye", tl!("Hide layer")) } else { ("eye_off", tl!("Show layer")) };
                        let row = row.trailing_part(EYE, TrailingFace::Icon(IconSpec::svg(IconId::new(icon))), tip);
                        if l.visible { row } else { row.ink(RowInk::Dimmed) }
                    }
                    None => row,
                }
            }
            Some(TotalLine::Total(t)) => ListRow::new(kind_label(t.kind)).cells(icx.cells()).state(icx.row.clone()).trailing(total_text(t)),
            None => ListRow::spacer(),
        });
    for event in out.events {
        if let CollectionEvent::Item(at, RowEvent::Trailing { part, .. }) = event
            && part == EYE
            && let Some(TotalLine::Layer(Some(name))) = lines.get(at)
            && let Some(layer) = layer_at(name)
        {
            asked.layer = doc.info.layers.get(layer).map(|l| (layer, !l.visible));
        }
    }
    asked.export_totals = Button::new(tl!("Export totals as CSV")).show(ui).clicked();
}

fn listing_section(ui: &mut egui::Ui, state: &MeasureView, asked: &mut Asked) {
    match state.listing.as_ref().map(|(_, l)| l) {
        None => {}
        Some(Ok(listing)) => {
            Notice::new(Tone::Neutral, crate::i18n::fmt(tl!("Saved measurements: {n}"), &[("n", &listing.measurements.len().to_string())])).show(ui);
            if !listing.unsupported.is_empty() {
                let reasons: Vec<String> = listing
                    .unsupported
                    .iter()
                    .map(|u| {
                        crate::i18n::fmt(tl!("Page {page}: {reason}"), &[("page", &u.page.saturating_add(1).to_string()), ("reason", &u.reason)])
                    })
                    .collect();
                Notice::new(Tone::Warn, crate::i18n::fmt(tl!("Unsupported measurements: {n}"), &[("n", &listing.unsupported.len().to_string())]))
                    .lines(reasons)
                    .show(ui);
            }
            if !listing.measurements.is_empty() {
                let source = PanelRows(listing.measurements.len());
                let mut selection = Selection::default();
                // Let the list take its rows' height so the containing panel can scroll all the controls.
                let out = List::new(tl!("Saved measurements"))
                    .select(SelectMode::Single)
                    .sizing(Sizing::Content)
                    .natural_height(true)
                    .selection(Bind::bound(&mut selection))
                    .show_items(ui, &source, &mut |&at, icx| {
                        let text = listing
                            .measurements
                            .get(at)
                            .map(|m| {
                                crate::i18n::fmt(
                                    tl!("Page {page}: {reading} {label}"),
                                    &[("page", &m.page.saturating_add(1).to_string()), ("reading", &m.reading.label), ("label", &m.label)],
                                )
                            })
                            .unwrap_or_default();
                        ListRow::new(text).striped(icx.at % 2 == 1)
                    });
                // Only the pass's own pick selects; a drained event list is empty on a second pass.
                if out.events.iter().any(|e| !matches!(e, CollectionEvent::Column(_)))
                    && let Some(m) = selection.lead.and_then(|at| listing.measurements.get(at))
                {
                    asked.select = Some((m.page, m.index));
                }
            }
        }
        Some(Err(e)) => {
            Notice::new(Tone::Bad, e.clone()).show(ui);
        }
    }
    asked.export = Button::new(tl!("Export measurements as CSV")).show(ui).clicked();
}

/// Rows of the panel's lists as an item source, keyed by position.
pub(super) struct PanelRows(pub(super) usize);

impl DisplayOrder<usize> for PanelRows {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }
}

impl ItemSource<usize> for PanelRows {}

pub(crate) fn command(app: &mut PdfCraftApp, id: &str) {
    app.left = LeftPanel::Tool("measure");
    app.set_left_open(true);
    if let Some((index, _)) = app.active_ids() {
        if let Some(tool) = id.strip_prefix("measure.").and_then(Tool::from_name) {
            start(app, index, tool);
        }
        if id == "measure.suggest_scales" {
            app.open_scale_suggest();
        }
        if id == "measure.rescale" {
            app.views[index].session.pending_edit = Some(Edit::RescaleMeasurements { page: None });
        }
    }
    if id == "measure.schedule" {
        super::schedule::open(app);
    }
    if id == "measure.export" {
        export_csv(app, false);
    }
}

/// Ask where to, then write the measurements there, or what they add up to with `totals`.
fn export_csv(app: &mut PdfCraftApp, totals: bool) {
    let Some((_, id)) = app.active_ids() else { return };
    let result = app.session.get(id).ok_or_else(|| "no such document".to_string()).and_then(|d| d.measurements());
    match result {
        Err(e) => app.notify(&e),
        Ok(listing) => {
            let csv = if totals { measure::totals_csv(&listing.measurements) } else { measure::csv(&listing.measurements) };
            if !listing.unsupported.is_empty() {
                app.notify(crate::i18n::fmt(
                    tl!("{n} measurements use an unsupported format and are left out."),
                    &[("n", &listing.unsupported.len().to_string())],
                ));
            }
            let request = PickRequest::save("measurements").file_name(if totals { "totals.csv" } else { "measurements.csv" }).filter("CSV", &["csv"]);
            app.pick_file(request, None, move |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
                let Some(path) = picked.first_path() else { return };
                // A browser answers with a name, not a path to write: the files service hands the bytes over as a download.
                let written = match picked {
                    Picked::Saved { .. } => {
                        craft::atomic::atomic_write(&path, csv.as_bytes()).map(|()| tl!("Saved measurements.")).map_err(|e| e.to_string())
                    }
                    _ => app
                        .host
                        .files()
                        .write(&path, csv.as_bytes(), WriteIntent::SaveAs)
                        .map(|_| tl!("Downloaded measurements."))
                        .map_err(|e| e.to_string()),
                };
                match written {
                    Ok(done) => app.notify(done),
                    Err(e) => app.notify(e),
                }
            });
        }
    }
}
