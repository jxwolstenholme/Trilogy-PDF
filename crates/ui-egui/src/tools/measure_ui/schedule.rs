//! What measured areas are for, in the Measure panel, and the area schedule: a panel that floats or docks, with the
//! areas' details to edit in place and its exports.

use std::cell::RefCell;
use std::sync::Arc;

use super::{MeasureView, refresh_listing, whole_text::WholeText};
use crate::panels::right::PanelResult;
use crate::{PdfCraftApp, i18n};
use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, IconId, ItemSource, Selection};
use craft::host::{PickRequest, Picked, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::tooltip::DELAY;
use craft::ui::contract::{
    Bind, CollectionEvent, ColumnSpec, EditResponse, Entry, LeastWidth, Props as _, Scroll, Show as _, ShowCollection as _, ShowContainer as _,
    ShownRow, Sizing,
};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ListRow;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::pickers::{ComboBox, Select};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::sections::Section;
use craft::ui::table::Table;
use craft::ui::text::TextField;
use pdfcraft_engine::measure::details::{Basis, Change};
use pdfcraft_engine::measure::schedule::{self, Cell, Note, Schedule};
use pdfcraft_engine::measure::{Kind, Measurement};
use pdfcraft_engine::{DocId, Edit};

/// Uses offered before the file has any of its own.
const USUAL_USES: [&str; 5] = ["Office", "Retail", "Residential", "Industrial", "Circulation"];

/// The basis picked for the selected areas; `Several` while they differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Pick {
    Several,
    #[default]
    None,
    Of(Basis),
}

/// The details fields as they stand, and as the selected areas have them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Fields {
    name: String,
    floor: String,
    usage: String,
    basis: Pick,
}

/// The details of the selected areas while they are typed.
#[derive(Default)]
pub(crate) struct Draft {
    areas: Vec<(usize, usize)>,
    /// The edit generation the areas were read at.
    generation: u64,
    shown: Fields,
    was: Fields,
    /// Which of the name, the floor and the use differ between the areas.
    several: [bool; 3],
    /// What the areas had before the change that has been asked for and not yet made.
    asked: Option<Fields>,
}

impl Draft {
    /// The details of `areas`, blank where they differ.
    fn of(areas: &[&Measurement], generation: u64) -> Self {
        let mut several = [false; 3];
        let shared = |of: fn(&Measurement) -> &str, differs: &mut bool| {
            let first = areas.first().map(|m| of(m)).unwrap_or_default();
            *differs = areas.iter().any(|m| of(m) != first);
            if *differs { String::new() } else { first.to_owned() }
        };
        let [name, floor, usage] = &mut several;
        let basis = |m: &Measurement| m.details.basis.map_or(Pick::None, Pick::Of);
        let first = areas.first().map(|m| basis(m)).unwrap_or_default();
        let was = Fields {
            name: shared(|m| &m.label, name),
            floor: shared(|m| &m.details.floor, floor),
            usage: shared(|m| &m.details.usage, usage),
            basis: if areas.iter().all(|m| basis(m) == first) { first } else { Pick::Several },
        };
        Draft { areas: areas.iter().map(|m| (m.page, m.index)).collect(), generation, shown: was.clone(), was, several, asked: None }
    }

    /// The edit that gives the areas what has been typed, if anything has. What it asks for counts as done.
    fn take(&mut self) -> Option<Edit> {
        let typed = |now: &String, was: &String| (now.trim() != was.trim()).then(|| now.clone());
        let change = Change {
            name: typed(&self.shown.name, &self.was.name),
            floor: typed(&self.shown.floor, &self.was.floor),
            usage: typed(&self.shown.usage, &self.was.usage),
            basis: match self.shown.basis {
                basis if basis == self.was.basis => None,
                Pick::Several => None,
                Pick::None => Some(None),
                Pick::Of(basis) => Some(Some(basis)),
            },
        };
        let before = std::mem::replace(&mut self.was, self.shown.clone());
        if change.is_empty() {
            return None;
        }
        self.asked = Some(before);
        Some(Edit::SetAreaDetails { items: self.areas.clone(), change })
    }

    /// The change asked for was not made: the fields show what the areas have, but for what has been typed since.
    fn refused(&mut self) {
        let Some(before) = self.asked.take() else { return };
        fn back<T: Clone + PartialEq>(shown: &mut T, was: &mut T, before: T) {
            if shown == was {
                *shown = before.clone();
            }
            *was = before;
        }
        back(&mut self.shown.name, &mut self.was.name, before.name);
        back(&mut self.shown.floor, &mut self.was.floor, before.floor);
        back(&mut self.shown.usage, &mut self.was.usage, before.usage);
        back(&mut self.shown.basis, &mut self.was.basis, before.basis);
    }
}

/// What the details section was asked for this pass.
#[derive(Default)]
pub(super) struct Asked {
    pub edit: Option<Edit>,
    /// Open the schedule.
    pub open: bool,
}

/// The name, floor, use and basis of the selected areas, and the way to the schedule. A field is saved on Enter or when
/// it is left. `queued`: an edit still waits to be made.
pub(super) fn details_section(ui: &mut egui::Ui, state: &mut MeasureView, selected: &[(usize, usize)], editable: bool, queued: bool) -> Asked {
    let Some((generation, Ok(listing))) = state.listing.as_ref() else { return Asked::default() };
    let areas: Vec<&Measurement> = listing.measurements.iter().filter(|m| m.reading.kind == Kind::Area).collect();
    let mut edit = follow_areas(&mut state.details, &areas, *generation, selected, queued);
    match state.details.areas.len() {
        0 => {
            Notice::new(Tone::Neutral, tl!("Select one or more measured areas to give them a name, floor, use and basis.")).show(ui);
        }
        n => {
            if n > 1 {
                let said = i18n::fmt(tl!("{n} areas selected. A change is made to all of them."), &[("n", &n.to_string())]);
                Notice::new(Tone::Neutral, said).show(ui);
            }
            if fields(ui, &mut state.details, &areas, editable) {
                edit = edit.or_else(|| state.details.take());
            }
        }
    }
    Asked { edit, open: Button::new(tl!("Area schedule…")).show(ui).clicked() }
}

/// The least width of a column of details fields: with room for more columns than one, they stand side by side.
const FIELD_WIDTH: f32 = 150.0;

/// Makes `draft` that of the areas `selected` of `areas`, which are of the file at `generation`. An edit comes back when
/// something was still typed for the areas selected until now.
fn follow_areas(draft: &mut Draft, areas: &[&Measurement], generation: u64, selected: &[(usize, usize)], queued: bool) -> Option<Edit> {
    let chosen: Vec<&Measurement> = areas.iter().copied().filter(|m| selected.contains(&(m.page, m.index))).collect();
    let same = draft.areas.len() == chosen.len() && chosen.iter().zip(&draft.areas).all(|(m, at)| (m.page, m.index) == *at);
    let mut edit = None;
    if !same || draft.generation != generation {
        // Typed for the areas that were selected until now: saved for them, unless the file has changed under them.
        if !same && draft.generation == generation {
            edit = draft.take();
        }
        *draft = Draft::of(&chosen, generation);
    } else if !queued {
        // Still the file it was, with nothing left to do: the change was refused.
        draft.refused();
    }
    edit
}

/// The fields of the areas of `draft`, side by side where there is room. True when one was finished this pass.
fn fields(ui: &mut egui::Ui, draft: &mut Draft, areas: &[&Measurement], editable: bool) -> bool {
    // One column, two or four: never three and a field left over.
    let across = match (ui.available_width() / FIELD_WIDTH) as usize {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 4,
    };
    let mut saved = false;
    ui.columns(across, |cols| {
        for (at, detail) in Detail::ALL.into_iter().enumerate() {
            if let Some(ui) = cols.get_mut(at % across) {
                saved |= field(ui, draft, areas, editable, detail);
            }
        }
    });
    saved
}

/// Whether a field was left, entered or picked from its list this pass.
fn finished(edit: &EditResponse<String>) -> bool {
    edit.submitted || edit.text_lost_focus || edit.events.ended().is_some()
}

/// A detail of an area, each with a field of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Detail {
    Name,
    Floor,
    Use,
    Basis,
}

impl Detail {
    const ALL: [Self; 4] = [Self::Name, Self::Floor, Self::Use, Self::Basis];

    /// The detail beside it, where Tab goes from its field in a row.
    fn beside(self, forward: bool) -> Option<Self> {
        let at = Self::ALL.iter().position(|detail| *detail == self)?;
        Self::ALL.get(if forward { at + 1 } else { at.checked_sub(1)? }).copied()
    }

    /// Its column's position in [`KEYS`].
    fn column(self) -> usize {
        match self {
            Self::Name => 1,
            Self::Floor => 2,
            Self::Use => 3,
            Self::Basis => 4,
        }
    }
}

/// The entries of a list of names: those the file's areas have by `of`, then the `usual` ones, each once.
fn known(areas: &[&Measurement], of: fn(&Measurement) -> &str, usual: &[&str]) -> Vec<Entry<String>> {
    let mut names: Vec<&str> = Vec::new();
    for name in areas.iter().map(|m| of(m)).chain(usual.iter().copied()) {
        if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name);
        }
    }
    names.into_iter().map(|n| Entry::new(n.to_owned(), n.to_owned())).collect()
}

fn floors(areas: &[&Measurement]) -> Vec<Entry<String>> {
    known(areas, |m| &m.details.floor, &[])
}

fn uses(areas: &[&Measurement]) -> Vec<Entry<String>> {
    known(areas, |m| &m.details.usage, &USUAL_USES.map(|u| tl!(u)))
}

/// The bases to pick from.
fn bases() -> Vec<Entry<Pick>> {
    let basis = |basis: Basis, name: &'static str| Entry::new(Pick::Of(basis), name);
    vec![
        Entry::new(Pick::None, tl!("None")),
        basis(Basis::Gia, tl!("GIA (gross internal)")),
        basis(Basis::Nia, tl!("NIA (net internal)")),
        basis(Basis::Gea, tl!("GEA (gross external)")),
    ]
}

/// The bases to pick from in the table, where a closed box has room for the initials alone.
fn short_bases() -> Vec<Entry<Pick>> {
    let short = |entry: Entry<Pick>| match entry.value().copied() {
        Some(Pick::Of(basis)) => entry.closed_label(basis.name()),
        _ => entry,
    };
    bases().into_iter().map(short).collect()
}

/// The field of `detail`. True when it was finished this pass.
fn field(ui: &mut egui::Ui, draft: &mut Draft, areas: &[&Measurement], editable: bool, detail: Detail) -> bool {
    let target = (draft.areas.clone(), draft.generation);
    let hint = |several: bool| if several { tl!("Several values") } else { "" };
    let combo = |ui: &mut egui::Ui, label: &'static str, salt: &str, value: &mut String, options: &[Entry<String>], several: bool| {
        let mut saved = false;
        Field::new(label).id_salt(salt).show(ui, |ui, _| {
            let out =
                ComboBox::new(label, Bind::bound(value), options).placeholder(hint(several)).edit_target((salt, &target)).enabled(editable).show(ui);
            saved = finished(&out.edit);
        });
        saved
    };
    match detail {
        Detail::Name => {
            let mut saved = false;
            Field::new(tl!("Name")).id_salt("area-name").show(ui, |ui, _| {
                let name = TextField::new(tl!("Name"), Bind::bound(&mut draft.shown.name));
                saved = finished(&name.placeholder(hint(draft.several[0])).enabled(editable).submits().show(ui));
            });
            saved
        }
        Detail::Floor => {
            let floors = floors(areas);
            combo(ui, tl!("Floor"), "area-floor", &mut draft.shown.floor, &floors, draft.several[1])
        }
        Detail::Use => {
            let uses = uses(areas);
            combo(ui, tl!("Use"), "area-use", &mut draft.shown.usage, &uses, draft.several[2])
        }
        Detail::Basis => {
            let mut bases = bases();
            if draft.was.basis == Pick::Several {
                bases.insert(0, Entry::new(Pick::Several, tl!("Several values")));
            }
            let before = draft.shown.basis;
            Field::new(tl!("Basis")).id_salt("area-basis").show(ui, |ui, _| {
                Select::new(tl!("Basis"), Bind::bound(&mut draft.shown.basis), &bases).enabled(editable).show(ui);
            });
            draft.shown.basis != before
        }
    }
}

/// The keys of the schedule's columns, in the order of [`schedule::COLUMNS`].
const KEYS: [ColumnKey; schedule::COLUMNS.len()] = [
    ColumnKey::new("page"),
    NAME,
    ColumnKey::new("floor"),
    ColumnKey::new("use"),
    ColumnKey::new("basis"),
    ColumnKey::new("m2"),
    ColumnKey::new("sq_ft"),
    ColumnKey::new("net_to_gross"),
    ColumnKey::new("notes"),
];

/// The column that names the row.
const NAME: ColumnKey = ColumnKey::new("name");

/// The order the columns are shown in, as positions in [`KEYS`]: the name leads.
const WIDE: [usize; schedule::COLUMNS.len()] = [1, 2, 3, 4, 0, 5, 6, 7, 8];

/// The order in a sidebar: the name and the figures are in view, the rest is a scroll sideways away.
const NARROW: [usize; schedule::COLUMNS.len()] = [1, 5, 6, 7, 2, 3, 4, 0, 8];

/// The narrowest the table gets before it scrolls sideways: its figures and some of each text.
const LEAST_TABLE: u16 = 600;

/// The table's width where it scrolls sideways.
const NARROW_TABLE: u16 = 760;

/// The width of the name where the table scrolls sideways, at least.
const NARROW_NAME: f32 = 110.0;

/// What the name leaves of a sidebar's width: the two figures beside it.
const FIGURES: f32 = 210.0;

/// The width of the basis: a list with its initials picked.
const BASIS: f32 = 98.0;

/// The most of the table's width the page numbers take.
const PAGE_SHARE: f32 = 0.08;

/// The figures take the width they need; the texts share what is left, and are cut to it. `narrow`: the name's width where
/// the table scrolls sideways.
fn columns(order: &[usize], narrow: Option<f32>) -> Vec<ColumnSpec> {
    let names = [tl!("Page"), tl!("Name"), tl!("Floor"), tl!("Use"), tl!("Basis"), tl!("m²"), tl!("sq ft"), tl!("Net to gross"), tl!("Notes")];
    let all: Vec<_> = KEYS.into_iter().zip(names).collect();
    order
        .iter()
        .filter_map(|at| all.get(*at).cloned().map(|(key, name)| (*at, key, name)))
        .map(|(at, key, name)| {
            let width = match at {
                1 => narrow.map_or(ColumnWidth::fill(2.5), ColumnWidth::Fixed),
                4 => ColumnWidth::Fixed(BASIS),
                2 | 3 | 8 => ColumnWidth::fill(1.5),
                _ => ColumnWidth::Content,
            };
            let column = ColumnSpec::new(key, name, width);
            let column = if at == 0 { column.at_most(PAGE_SHARE) } else { column };
            if matches!(at, 5..=7) { column.numeric() } else { column }
        })
        .collect()
}

/// A figure as it is read: two decimals, commas between thousands.
fn figure(v: f64) -> String {
    let fixed = format!("{:.2}", v.abs());
    let (whole, part) = fixed.split_once('.').unwrap_or((&fixed, "00"));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    let sign = if v < 0.0 && fixed.chars().any(|c| matches!(c, '1'..='9')) { "-" } else { "" };
    format!("{sign}{out}.{part}")
}

fn note_text(note: &Note) -> String {
    i18n::trn(i18n::current(), note.count as u64, note.one, note.many).replace("{pages}", &note.pages)
}

fn shown(cell: &Cell) -> String {
    match cell {
        Cell::Blank => String::new(),
        Cell::Text(t) => t.clone(),
        Cell::Fixed(t) => i18n::t(t).to_owned(),
        Cell::Notes(notes) => notes.iter().map(note_text).collect::<Vec<_>>().join("; "),
        Cell::Whole(n) => n.to_string(),
        Cell::Area(v) => figure(*v),
        Cell::Ratio(v) => format!("{:.1}%", v * 100.0),
    }
}

/// The area schedule of the file in front, kept up to date while its panel shows.
#[derive(Default)]
pub(crate) struct AreaSchedule {
    /// The document and edit generation shown.
    of: Option<(DocId, u64)>,
    schedule: Arc<Schedule>,
    lines: Vec<schedule::Line>,
    error: Option<String>,
    selection: Selection<usize>,
    /// What was selected on the drawing when the rows were last matched to it.
    seen: Vec<(usize, usize)>,
    details: Draft,
    /// The frame in which the pointer was last over the table.
    pointed: Option<u64>,
    /// The table's focus id.
    table: Option<egui::Id>,
    /// The field to put the caret in once the picked row shows its fields.
    enter: Option<Detail>,
}

impl AreaSchedule {
    /// Works the schedule out again when the file in front is another one or has changed. True when it was.
    fn refresh(&mut self, id: DocId, doc: &pdfcraft_engine::Document) -> bool {
        let now = Some((id, doc.edit_generation()));
        if self.of == now {
            return false;
        }
        if self.of.is_none_or(|(of, _)| of != id) {
            self.details = Draft::default();
        }
        self.of = now;
        match doc.area_schedule() {
            Ok(schedule) => {
                self.lines = schedule::table(&schedule);
                self.schedule = Arc::new(schedule);
                self.error = None;
            }
            Err(e) => {
                (self.lines, self.schedule) = (Vec::new(), Arc::default());
                self.error = Some(e);
            }
        }
        true
    }

    /// The areas of the rows picked, as (page, index); the totals below them are not areas.
    fn picked(&self) -> Vec<(usize, usize)> {
        let mut at = self.selection.items.clone();
        at.sort_unstable();
        at.iter().filter_map(|i| self.schedule.rows.get(*i)).map(|r| (r.page, r.index)).collect()
    }

    /// Picks the rows of the areas `selected` on the drawing.
    fn follow(&mut self, selected: Vec<(usize, usize)>) {
        let rows = self.schedule.rows.iter().enumerate();
        let items: Vec<usize> = rows.filter(|(_, r)| selected.contains(&(r.page, r.index))).map(|(i, _)| i).collect();
        let keep = |at: Option<usize>| at.filter(|i| items.contains(i)).or(items.first().copied());
        let (lead, anchor) = (keep(self.selection.lead), keep(self.selection.anchor));
        self.selection = Selection::new(items, lead, anchor);
        self.seen = selected;
    }

    /// Every area listed, as (page, index).
    pub(crate) fn areas(&self) -> Vec<(usize, usize)> {
        self.schedule.rows.iter().map(|r| (r.page, r.index)).collect()
    }

    /// Whether the table has the keyboard.
    pub(crate) fn focused(&self, ctx: &egui::Context) -> bool {
        self.table.is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
    }

    /// Whether the pointer rests on the table, whose rows have a card of their own for a cut text.
    pub(crate) fn pointed_at(&self, frame: u64) -> bool {
        self.pointed.is_some_and(|at| frame <= at.saturating_add(1))
    }
}

/// The body of the schedule's panel: the notes, the details of the picked areas, then the table. Rows and areas are
/// selected together, here and on the drawing.
pub(crate) fn body(app: &mut PdfCraftApp, ui: &mut egui::Ui) -> PanelResult {
    let mut result = PanelResult::default();
    let Some((index, id)) = app.active_ids() else { return result };
    let Some(doc) = app.session.get(id) else { return result };
    let Some(view) = app.views.get_mut(index) else { return result };
    let state = &mut app.area_schedule;
    let changed = state.refresh(id, doc);
    let selected = view.session.comments.selection();
    if changed || selected != state.seen {
        state.follow(selected);
    }
    let editable = doc.allows_annotation();
    refresh_listing(&mut view.session.measure, doc);

    if let Some(error) = &state.error {
        Notice::new(Tone::Bad, error.clone()).layout(NoticeLayout::Inline).show(ui);
    }
    if state.schedule.rows.is_empty() {
        Notice::new(Tone::Info, tl!("No areas have been measured in this file yet.")).layout(NoticeLayout::Inline).show(ui);
    }
    for note in schedule::notes(&state.schedule) {
        let tone = if note.aside { Tone::Neutral } else { Tone::Warn };
        Notice::new(tone, note_text(&note)).layout(NoticeLayout::Inline).show(ui);
    }
    if state.schedule.rows.is_empty() {
        return result;
    }
    let picked = state.picked();
    let width = ui.available_width();
    let narrow = (width < f32::from(LEAST_TABLE)).then(|| (width - FIGURES).max(NARROW_NAME));
    let mut areas: Vec<&Measurement> = Vec::new();
    let mut saved = false;
    if let Some((generation, Ok(listing))) = view.session.measure.listing.as_ref() {
        areas = listing.measurements.iter().filter(|m| m.reading.kind == Kind::Area).collect();
        let draft = &mut state.details;
        result.edit = follow_areas(draft, &areas, *generation, &picked, false);
        // As high whatever is picked, so the rows stay under the pointer from one click to the next.
        let title = match picked.len() {
            0 => tl!("Details: pick an area to edit").to_owned(),
            1 => tl!("Details of the area picked").to_owned(),
            n => i18n::fmt(tl!("Details of the {n} areas picked"), &[("n", &n.to_string())]),
        };
        let editable = editable && !picked.is_empty();
        // With room for all columns one area is edited in its row, and this is for several at once.
        let salt = if narrow.is_some() { "area-details-narrow" } else { "area-details-wide" };
        let section = Section::new(title).id_salt(salt).initially_open(narrow.is_some());
        saved = section.show(ui, |ui, _| fields(ui, draft, &areas, editable)).inner.unwrap_or(false);
    }

    // One area picked is edited in its row.
    let live = if editable && picked.len() == 1 && state.details.areas == picked {
        state.schedule.rows.iter().position(|r| picked.contains(&(r.page, r.index)))
    } else {
        None
    };
    if live.is_some() && state.focused(ui.ctx()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2)) {
        state.enter = Some(Detail::Name);
    }
    let row_fields = RowFields { live, floors: floors(&areas), uses: uses(&areas), bases: short_bases() };
    let (rows, lines, selection, draft) = (&state.schedule.rows, &state.lines, &mut state.selection, &mut state.details);
    let mut shown = Shown::default();
    let place = ui.available_rect_before_wrap();
    if let Some(name) = narrow {
        let least = NARROW_TABLE.saturating_add((name - NARROW_NAME) as u16);
        Stack::new().fill().scroll(Scroll::horizontal()).show(ui, |ui, _| {
            Stack::new()
                .sizing(Sizing::RoleWidth(LeastWidth::Points(least)))
                .show(ui, |ui, _| shown = table(ui, rows, lines, selection, draft, &row_fields, narrow));
        });
    } else {
        shown = table(ui, rows, lines, selection, draft, &row_fields, None);
    }
    state.table = shown.table;
    if ui.rect_contains_pointer(place) {
        state.pointed = Some(ui.ctx().cumulative_frame_nr());
    }
    if shown.enter.is_some() {
        state.enter = shown.enter;
    } else if let Some(detail) = state.enter
        && let Some((_, id)) = shown.ids.iter().find(|(of, _)| *of == detail)
    {
        if focus::request(ui.ctx(), FocusTarget::Id(*id)) {
            state.enter = None;
        }
    } else if shown.submitted
        && let Some(id) = shown.table
    {
        // Enter gives the keyboard back to the rows, so the arrows go on to the next one.
        focus::request(ui.ctx(), FocusTarget::Id(id));
    }
    if saved || shown.finished {
        result.edit = result.edit.take().or_else(|| state.details.take());
    }
    let now = state.picked();
    if now != picked {
        let lead = state.selection.lead.and_then(|i| state.schedule.rows.get(i)).map(|r| r.page);
        view.session.comments.select_keys(&now);
        state.seen = view.session.comments.selection();
        if let Some(page) = lead.or(now.first().map(|(page, _)| *page))
            && view.current() != page
        {
            view.go_to_page(page);
        }
        app.quick_tool = crate::QuickTool::Select;
    }
    result
}

/// The rows of the schedule: its areas, then the totals. Type-ahead goes by the name.
struct Rows<'a> {
    areas: &'a [schedule::Row],
    len: usize,
}

impl DisplayOrder<usize> for Rows<'_> {
    fn len(&self) -> usize {
        self.len
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.len).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        self.areas.get(at).map(|r| std::borrow::Cow::Borrowed(r.name.as_str()))
    }
}

impl ItemSource<usize> for Rows<'_> {}

/// What the fields in the table's rows offer.
struct RowFields {
    /// The row that shows fields in place of its texts: that of the one area picked.
    live: Option<usize>,
    floors: Vec<Entry<String>>,
    uses: Vec<Entry<String>>,
    bases: Vec<Entry<Pick>>,
}

/// What happened in the table this pass.
#[derive(Default)]
struct Shown {
    /// The table's focus id.
    table: Option<egui::Id>,
    /// The fields of the live row.
    ids: Vec<(Detail, egui::Id)>,
    /// The detail to go to: its text was clicked in a row that had no fields yet, or Tab left the field beside it.
    enter: Option<Detail>,
    /// A field was left, entered or picked from its list.
    finished: bool,
    /// Enter was pressed in a field.
    submitted: bool,
}

/// What a field in a row did this pass.
enum CellEdit {
    Text { id: egui::Id, typed: Option<String>, finished: bool, submitted: bool, escaped: bool, tab: Option<bool> },
    Basis { id: egui::Id, picked: Option<Pick> },
}

impl CellEdit {
    fn text(edit: &EditResponse<String>) -> Self {
        let (typed, finished) = (edit.value().cloned(), finished(edit));
        Self::Text { id: edit.response.id, typed, finished, submitted: edit.submitted, escaped: edit.escaped, tab: edit.left_by_tab }
    }
}

/// The areas, then the totals, as the exports have them. The row of the one area picked has the fields of `draft` in
/// place of its texts; a click on a text of another row picks it and goes to that field.
fn table(
    ui: &mut egui::Ui,
    areas: &[schedule::Row],
    lines: &[schedule::Line],
    selection: &mut Selection<usize>,
    draft: &mut Draft,
    fields: &RowFields,
    narrow: Option<f32>,
) -> Shown {
    let order = if narrow.is_some() { &NARROW } else { &WIDE };
    let rows = Rows { areas, len: lines.len() };
    let text = |at: usize, line: &schedule::Line, column: usize| cell_text(line, column, at < areas.len(), narrow.is_some());
    let edits: RefCell<Vec<(Detail, CellEdit)>> = RefCell::new(Vec::new());
    let now = draft.shown.clone();
    let target = (draft.areas.clone(), draft.generation);
    let out = Table::<usize>::new(tl!("Area schedule"), columns(order, narrow)).selection(Bind::bound(selection)).striped(true).show_items(
        ui,
        &rows,
        &mut |at, icx| {
            let Some(line) = lines.get(*at) else { return ListRow::spacer() };
            let row = ListRow::new(text(*at, line, 1)).cells(icx.cells()).state(icx.row.clone());
            let row = if line.heading { row.section_heading() } else { row };
            let live = fields.live == Some(*at);
            let texts = KEYS.into_iter().enumerate().filter(|(column, _)| *column != 1 && !(live && matches!(column, 2..=4)));
            let row = texts.fold(row, |row, (column, key)| row.cell(key, text(*at, line, column)));
            if !live {
                return row;
            }
            let edits = &edits;
            let said = move |detail: Detail, edit: CellEdit| edits.borrow_mut().push((detail, edit));
            let combo = |label: &'static str, detail: Detail, value: &String, options| {
                ComboBox::new(label, Bind::given(value.clone()), options).edit_target((detail, &target))
            };
            let name = TextField::new(tl!("Name"), Bind::given(now.name.clone())).placeholder(tl!("Unnamed area")).select_on_focus().submits();
            let basis = Select::new(tl!("Basis"), Bind::given(now.basis), &fields.bases);
            let [_, name_key, floor_key, use_key, basis_key, ..] = KEYS;
            row.cell_field(name_key, name.edit_target((Detail::Name, &target)), move |out| said(Detail::Name, CellEdit::text(&out)))
                .cell_field(floor_key, combo(tl!("Floor"), Detail::Floor, &now.floor, &fields.floors), move |out| {
                    said(Detail::Floor, CellEdit::text(&out.edit));
                })
                .cell_field(use_key, combo(tl!("Use"), Detail::Use, &now.usage, &fields.uses), move |out| {
                    said(Detail::Use, CellEdit::text(&out.edit));
                })
                .cell_field(basis_key, basis, move |out| {
                    said(Detail::Basis, CellEdit::Basis { id: out.response.id, picked: out.value().copied() });
                })
        },
    );
    whole_text(ui, lines, order, &out.shown, fields.live, &text);
    let mut said = Shown { table: Some(out.response.id), ..Shown::default() };
    if out.events.iter().any(|event| matches!(event, CollectionEvent::Selection { .. })) {
        said.enter = clicked(ui, &out.shown, areas.len());
    }
    for (detail, edit) in edits.into_inner() {
        match edit {
            CellEdit::Text { id, typed, finished, submitted, escaped, tab } => {
                said.ids.push((detail, id));
                said.enter = said.enter.or(tab.and_then(|forward| detail.beside(forward)));
                said.finished |= finished && !escaped;
                said.submitted |= submitted;
                let (value, was) = match detail {
                    Detail::Name => (&mut draft.shown.name, &draft.was.name),
                    Detail::Floor => (&mut draft.shown.floor, &draft.was.floor),
                    Detail::Use => (&mut draft.shown.usage, &draft.was.usage),
                    Detail::Basis => continue,
                };
                if escaped {
                    value.clone_from(was);
                } else if let Some(typed) = typed {
                    *value = typed;
                }
            }
            CellEdit::Basis { id, picked } => {
                said.ids.push((detail, id));
                if let Some(basis) = picked.filter(|basis| *basis != draft.shown.basis) {
                    draft.shown.basis = basis;
                    said.finished = true;
                }
            }
        }
    }
    said
}

/// The detail whose text is under a plain click on one of the first `areas` rows.
fn clicked(ui: &egui::Ui, rows: &[ShownRow<usize>], areas: usize) -> Option<Detail> {
    let at = ui.input(|i| {
        let click = i.pointer.primary_down() || i.pointer.primary_released();
        i.pointer.interact_pos().filter(|_| click && i.modifiers.is_none())
    })?;
    let row = rows.iter().find(|r| r.key < areas && r.rect.contains(at))?;
    let on = |detail: &Detail| row.cells.iter().any(|(key, rect)| KEYS.get(detail.column()) == Some(key) && rect.x_range().contains(at.x));
    Detail::ALL.into_iter().find(on)
}

/// The text of `line` in `column`. `area`: the line is an area, not a total. `narrow`: the texts after the name are out of
/// view, so what a total is of stands in the name's place.
fn cell_text(line: &schedule::Line, column: usize, area: bool, narrow: bool) -> String {
    let text = |column: usize| line.cells.get(column).map(shown).unwrap_or_default();
    let own = text(column);
    if column != 1 || line.heading {
        return own;
    }
    if area {
        return if own.is_empty() { tl!("Unnamed area").to_owned() } else { own };
    }
    let of: Vec<String> = if narrow { [2, 3, 4].map(text).into_iter().filter(|t| !t.is_empty()).collect() } else { Vec::new() };
    if of.is_empty() { own } else { of.join(", ") }
}

/// All of the text the pointer rests on when its column cuts it, over the columns of texts: the figures stay in view.
fn whole_text(
    ui: &mut egui::Ui,
    lines: &[schedule::Line],
    order: &[usize],
    rows: &[ShownRow<usize>],
    live: Option<usize>,
    shown: &dyn Fn(usize, &schedule::Line, usize) -> String,
) {
    let Some(at) = ui.input(|i| i.pointer.hover_pos()) else { return };
    let Some(row) = rows.iter().find(|r| r.hovered && live != Some(r.key)) else { return };
    let Some(line) = lines.get(row.key) else { return };
    let cell = |column: usize| KEYS.get(column).and_then(|key| row.cells.iter().find(|(k, _)| k == key)).map(|(_, rect)| *rect);
    let is_text = |column: &usize| matches!(column, 1..=4 | 8);
    let Some((place, column, room)) = order.iter().enumerate().find_map(|(i, c)| cell(*c).filter(|r| r.contains(at)).map(|r| (i, *c, r))) else {
        return;
    };
    if !is_text(&column) {
        return;
    }
    // It can cover the texts beside it, up to the figures on each side.
    let (before, after) = order.split_at(place);
    let first = before.iter().rev().take_while(|c| is_text(c)).last().copied().unwrap_or(column);
    let last = after.iter().take_while(|c| is_text(c)).last().copied().unwrap_or(column);
    let (Some(from), Some(to)) = (cell(first), cell(last)) else { return };
    let text = shown(row.key, line, column);
    let left_to_rest = DELAY - f64::from(ui.input(|i| i.pointer.time_since_last_movement()));
    if left_to_rest > 0.0 {
        ui.ctx().request_repaint_after_secs(left_to_rest as f32);
        return;
    }
    let clip = ui.clip_rect();
    let over = egui::Rect::from_x_y_ranges(from.left()..=to.right(), clip.y_range());
    WholeText::new(&text).cell(room).over(over).at(at).strong(line.heading).show_at(ui, over);
}

/// The panel's pinned footer: the exports.
pub(crate) fn footer(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((_, id)) = app.active_ids() else { return };
    // Before the body's first pass there is nothing of this file to export.
    let ready = app.area_schedule.of.is_some_and(|(of, _)| of == id) && !app.area_schedule.schedule.rows.is_empty();
    let excel = Button::new(tl!("Export to Excel…")).enabled(ready).show(ui).clicked();
    let csv = Button::new(tl!("Export to CSV…")).enabled(ready).show(ui).clicked();
    if !excel && !csv {
        return;
    }
    let schedule = Arc::clone(&app.area_schedule.schedule);
    if csv {
        save(app, schedule::csv(&schedule).into_bytes(), "area schedule.csv", "CSV", "csv");
        return;
    }
    let file = app.session.get(id).map(|d| d.name.clone()).unwrap_or_default();
    match pdfcraft_engine::area_schedule::workbook(&schedule, &file, &app.session.report_date()) {
        Ok(bytes) => save(app, bytes, "area schedule.xlsx", "Excel", "xlsx"),
        Err(e) => app.notify_error(e),
    }
}

/// The button in the panel's header that docks it in the sidebar, or floats it when it is docked.
pub(crate) fn header(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let docked = crate::side_panels::schedule_docked(app);
    let (icon, label) = if docked { ("maximize_2", tl!("Undock from the sidebar")) } else { ("panel-right", tl!("Dock in the sidebar")) };
    if IconButton::new(IconSpec::svg(IconId::new(icon))).label(label).show(ui).clicked() {
        crate::side_panels::dock_schedule(app, !docked);
    }
}

/// Open the schedule where it was last: floating the first time.
pub(super) fn open(app: &mut PdfCraftApp) {
    app.choose_right_panel(Some(crate::RightPanel::AreaSchedule));
}

/// Ask where to, then write `bytes` there.
fn save(app: &mut PdfCraftApp, bytes: Vec<u8>, name: &str, kind: &str, extension: &'static str) {
    let request = PickRequest::save("area-schedule").file_name(name).filter(kind, &[extension]);
    app.pick_file(request, None, move |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
        let Some(path) = picked.first_path() else { return };
        // A browser answers with a name, not a path to write: the files service hands the bytes over as a download.
        let written = match picked {
            Picked::Saved { .. } => craft::atomic::atomic_write(&path, &bytes).map_err(|e| e.to_string()),
            _ => app.host.files().write(&path, &bytes, WriteIntent::SaveAs).map(|_| ()).map_err(|e| e.to_string()),
        };
        match written {
            Ok(()) => app.notify(tl!("Saved the area schedule.")),
            Err(e) => app.notify_error(e),
        }
    });
}
