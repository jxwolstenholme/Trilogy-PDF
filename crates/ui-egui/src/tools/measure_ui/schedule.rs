//! What measured areas are for, in the Measure panel, and the area schedule window with its exports.

use std::sync::Arc;

use super::{MeasureView, panel::PanelRows, whole_text::WholeText};
use crate::{PdfCraftApp, i18n};
use craft::behavior::{ColumnKey, ColumnWidth, Selection};
use craft::host::{PickRequest, Picked, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::tooltip::DELAY;
use craft::ui::contract::{
    Bind, ColumnSpec, EditResponse, Entry, LeastWidth, Props as _, Scroll, Show as _, ShowCollection as _, ShowContainer as _, ShownRow, Sizing,
};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ListRow;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::form_dialogs::{FormButtons, FormDialog};
use craft::ui::pickers::{ComboBox, Select};
use craft::ui::sections::{DialogRole, FooterButton};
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
    /// Open the schedule window.
    pub open: bool,
}

/// The name, floor, use and basis of the selected areas, and the way to the schedule. A field is saved on Enter or when
/// it is left. `queued`: an edit still waits to be made.
pub(super) fn details_section(ui: &mut egui::Ui, state: &mut MeasureView, selected: &[(usize, usize)], editable: bool, queued: bool) -> Asked {
    let mut asked = Asked::default();
    let Some((generation, Ok(listing))) = state.listing.as_ref() else { return asked };
    let areas: Vec<&Measurement> = listing.measurements.iter().filter(|m| m.reading.kind == Kind::Area).collect();
    let chosen: Vec<&Measurement> = areas.iter().copied().filter(|m| selected.contains(&(m.page, m.index))).collect();
    let draft = &mut state.details;
    let same = draft.areas.len() == chosen.len() && chosen.iter().zip(&draft.areas).all(|(m, at)| (m.page, m.index) == *at);
    if !same || draft.generation != *generation {
        // Typed for the areas that were selected until now: saved for them, unless the file has changed under them.
        if !same && draft.generation == *generation {
            asked.edit = draft.take();
        }
        *draft = Draft::of(&chosen, *generation);
    } else if !queued {
        // Still the file it was, with nothing left to do: the change was refused.
        draft.refused();
    }
    if chosen.is_empty() {
        Notice::new(Tone::Neutral, tl!("Select one or more measured areas to give them a name, floor, use and basis.")).show(ui);
    } else {
        if chosen.len() > 1 {
            let n = chosen.len().to_string();
            Notice::new(Tone::Neutral, i18n::fmt(tl!("{n} areas selected. A change is made to all of them."), &[("n", &n)])).show(ui);
        }
        let saved = fields(ui, draft, &areas, editable);
        if saved && asked.edit.is_none() {
            asked.edit = draft.take();
        }
    }
    asked.open = Button::new(tl!("Area schedule…")).show(ui).clicked();
    asked
}

/// Whether a field was left, entered or picked from its list this pass.
fn finished(edit: &EditResponse<String>) -> bool {
    edit.submitted || edit.text_lost_focus || edit.events.ended().is_some()
}

/// The fields themselves. True when one was finished this pass.
fn fields(ui: &mut egui::Ui, draft: &mut Draft, areas: &[&Measurement], editable: bool) -> bool {
    let target = (draft.areas.clone(), draft.generation);
    let hint = |several: bool| if several { tl!("Several values") } else { "" };
    let mut saved = false;
    Field::new(tl!("Name")).id_salt("area-name").show(ui, |ui, _| {
        let out =
            TextField::new(tl!("Name"), Bind::bound(&mut draft.shown.name)).placeholder(hint(draft.several[0])).enabled(editable).submits().show(ui);
        saved |= finished(&out);
    });
    let known = |of: fn(&Measurement) -> &str, usual: &[&str]| -> Vec<Entry<String>> {
        let mut names: Vec<&str> = Vec::new();
        for name in areas.iter().map(|m| of(m)).chain(usual.iter().copied()) {
            if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                names.push(name);
            }
        }
        names.into_iter().map(|n| Entry::new(n.to_owned(), n.to_owned())).collect()
    };
    let floors = known(|m| &m.details.floor, &[]);
    let uses = known(|m| &m.details.usage, &USUAL_USES.map(|u| tl!(u)));
    let mut combo = |ui: &mut egui::Ui, label: &'static str, salt: &str, value: &mut String, options: &[Entry<String>], several: bool| {
        Field::new(label).id_salt(salt).show(ui, |ui, _| {
            let out =
                ComboBox::new(label, Bind::bound(value), options).placeholder(hint(several)).edit_target((salt, &target)).enabled(editable).show(ui);
            saved |= finished(&out.edit);
        });
    };
    combo(ui, tl!("Floor"), "area-floor", &mut draft.shown.floor, &floors, draft.several[1]);
    combo(ui, tl!("Use"), "area-use", &mut draft.shown.usage, &uses, draft.several[2]);
    let mut bases = vec![
        Entry::new(Pick::None, tl!("None")),
        Entry::new(Pick::Of(Basis::Gia), tl!("GIA (gross internal)")),
        Entry::new(Pick::Of(Basis::Nia), tl!("NIA (net internal)")),
        Entry::new(Pick::Of(Basis::Gea), tl!("GEA (gross external)")),
    ];
    if draft.was.basis == Pick::Several {
        bases.insert(0, Entry::new(Pick::Several, tl!("Several values")));
    }
    let before = draft.shown.basis;
    Field::new(tl!("Basis")).id_salt("area-basis").show(ui, |ui, _| {
        Select::new(tl!("Basis"), Bind::bound(&mut draft.shown.basis), &bases).enabled(editable).show(ui);
    });
    saved || draft.shown.basis != before
}

/// The columns of the schedule window, in the order of [`schedule::COLUMNS`].
const KEYS: [ColumnKey; schedule::COLUMNS.len()] = [
    ColumnKey::new("page"),
    ColumnKey::new("name"),
    ColumnKey::new("floor"),
    ColumnKey::new("use"),
    ColumnKey::new("basis"),
    ColumnKey::new("m2"),
    ColumnKey::new("sq_ft"),
    ColumnKey::new("net_to_gross"),
    ColumnKey::new("notes"),
];

/// The narrowest the table gets before it scrolls sideways: its figures and some of each text.
const LEAST_TABLE: u16 = 600;

/// The most of the table's width the page numbers take.
const PAGE_SHARE: f32 = 0.08;

/// The figures take the width they need; the texts share what is left, and are cut to it.
fn columns() -> Vec<ColumnSpec> {
    let names = [tl!("Page"), tl!("Name"), tl!("Floor"), tl!("Use"), tl!("Basis"), tl!("m²"), tl!("sq ft"), tl!("Net to gross"), tl!("Notes")];
    KEYS.into_iter()
        .zip(names)
        .enumerate()
        .map(|(at, (key, name))| {
            let width = match at {
                1 => ColumnWidth::fill(3.0),
                8 => ColumnWidth::fill(2.0),
                2 | 3 => ColumnWidth::fill(1.0),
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

/// The schedule window's id.
fn window_id() -> DialogId {
    dialog_id("area-schedule")
}

/// What the window's buttons ask of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Excel,
    Csv,
    Details,
}

/// The area schedule of the file in front, kept up to date while it is open.
pub(crate) struct ScheduleDialog {
    /// The document and edit generation shown.
    of: Option<(DocId, u64)>,
    schedule: Arc<Schedule>,
    lines: Vec<schedule::Line>,
    error: Option<String>,
    selection: Selection<usize>,
    wanted: Option<Wanted>,
}

impl ScheduleDialog {
    /// The areas picked in the table, as (page, index); the totals below them are not areas.
    fn picked(&self) -> Vec<(usize, usize)> {
        let mut at = self.selection.items.clone();
        at.sort_unstable();
        at.iter().filter_map(|i| self.schedule.rows.get(*i)).map(|r| (r.page, r.index)).collect()
    }
}

impl StackDialog for ScheduleDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        window_id()
    }

    fn show(&mut self, ui: &mut egui::Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let picked = self.picked().len();
        let empty = self.schedule.rows.is_empty();
        let ScheduleDialog { schedule, lines, error, selection, wanted, .. } = self;
        let mut unused = false;
        let button = |label: &str, on: bool| FooterButton::new(label.to_owned(), DialogRole::Other).enabled(on);
        let out = FormDialog::new(tl!("Area schedule").to_owned(), Bind::bound(&mut unused))
            .buttons(FormButtons::Close)
            .collection_body(true)
            .extra_buttons([
                button(tl!("Export to Excel…"), !empty),
                button(tl!("Export to CSV…"), !empty),
                button(tl!("Edit details of selected"), picked > 0),
            ])
            .shaped(|dialog| dialog.roomy(true).resizable(true).overlay(|overlay| overlay.size(egui::vec2(1040.0, 700.0))))
            .show(ui, |ui, _, _| {
                if let Some(error) = error {
                    Notice::new(Tone::Bad, error.clone()).layout(NoticeLayout::Inline).show(ui);
                }
                if empty {
                    Notice::new(Tone::Info, tl!("No areas have been measured in this file yet.")).layout(NoticeLayout::Inline).show(ui);
                }
                for note in schedule::notes(schedule) {
                    let tone = if note.aside { Tone::Neutral } else { Tone::Warn };
                    Notice::new(tone, note_text(&note)).layout(NoticeLayout::Inline).show(ui);
                }
                if !empty {
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                        *selection = Selection::new((0..schedule.rows.len()).collect(), Some(0), Some(0));
                    }
                    let narrow = ui.available_width() < f32::from(LEAST_TABLE);
                    if narrow {
                        Stack::new().fill().scroll(Scroll::horizontal()).show(ui, |ui, _| {
                            Stack::new().sizing(Sizing::RoleWidth(LeastWidth::Points(LEAST_TABLE))).show(ui, |ui, _| table(ui, lines, selection));
                        });
                    } else {
                        table(ui, lines, selection);
                    }
                }
                true
            });
        // The first extra button is 2; a pass without a press asks for nothing.
        *wanted = match out.picked {
            Some(2) => Some(Wanted::Excel),
            Some(3) => Some(Wanted::Csv),
            Some(4) => Some(Wanted::Details),
            _ => *wanted,
        };
        out.closed.map(|_| DialogResult::Cancel)
    }
}

/// The areas, then the totals, as the exports have them.
fn table(ui: &mut egui::Ui, lines: &[schedule::Line], selection: &mut Selection<usize>) {
    let out = Table::<usize>::new(tl!("Area schedule"), columns()).selection(Bind::bound(selection)).striped(true).show_items(
        ui,
        &PanelRows(lines.len()),
        &mut |at, icx| {
            let Some(line) = lines.get(*at) else { return ListRow::spacer() };
            let mut cells = line.cells.iter().map(shown);
            let row = ListRow::new(cells.next().unwrap_or_default()).cells(icx.cells()).striped(icx.row.striped);
            let row = if line.heading { row.section_heading() } else { row };
            KEYS.into_iter().skip(1).zip(cells).fold(row, |row, (key, text)| row.cell(key, text))
        },
    );
    whole_text(ui, lines, &out.shown);
}

/// All of the text the pointer rests on when its column cuts it, over the columns of texts: the figures stay in view.
fn whole_text(ui: &mut egui::Ui, lines: &[schedule::Line], rows: &[ShownRow<usize>]) {
    let Some(at) = ui.input(|i| i.pointer.hover_pos()) else { return };
    let Some(row) = rows.iter().find(|r| r.hovered) else { return };
    let Some(line) = lines.get(row.key) else { return };
    let cell = |key: &ColumnKey| row.cells.iter().find(|(k, _)| k == key).map(|(_, rect)| *rect);
    let keys = KEYS;
    let [_, name, floor, usage, basis, m2, _, _, notes] = &keys;
    let Some((column, room)) = keys.iter().enumerate().find_map(|(i, key)| cell(key).filter(|r| r.contains(at)).map(|r| (i, r))) else { return };
    // Which columns it can cover: the texts before the figures, or the notes after them.
    let key = keys.get(column);
    let across = match key {
        Some(key) if [name, floor, usage, basis].contains(&key) => cell(name).zip(cell(m2)).map(|(from, to)| (from.left(), to.left())),
        Some(key) if key == notes => Some((room.left(), room.right())),
        _ => None,
    };
    let (Some((left, right)), Some(text)) = (across, line.cells.get(column).map(shown)) else { return };
    let left_to_rest = DELAY - f64::from(ui.input(|i| i.pointer.time_since_last_movement()));
    if left_to_rest > 0.0 {
        ui.ctx().request_repaint_after_secs(left_to_rest as f32);
        return;
    }
    let clip = ui.clip_rect();
    let over = egui::Rect::from_x_y_ranges(left..=right, clip.y_range());
    WholeText::new(&text).cell(room).over(over).at(at).strong(line.heading).show_at(ui, over);
}

/// Open the schedule of the file in front.
pub(super) fn open(app: &mut PdfCraftApp) {
    let dialog = ScheduleDialog { of: None, schedule: Arc::default(), lines: Vec::new(), error: None, selection: Selection::default(), wanted: None };
    crate::dialogs::host::open(app, dialog);
    refresh(app);
}

/// Works the schedule out again when the window is new or the file has changed. False when there is no window or no file.
fn refresh(app: &mut PdfCraftApp) -> bool {
    let doc = app.active_ids().and_then(|(_, id)| app.session.get(id).map(|d| (id, d)));
    let Some(dialog) = app.dialogs.get_mut::<ScheduleDialog>() else { return false };
    let Some((id, doc)) = doc else { return false };
    let now = Some((id, doc.edit_generation()));
    if dialog.of != now {
        dialog.of = now;
        dialog.selection = Selection::default();
        match doc.area_schedule() {
            Ok(schedule) => {
                dialog.lines = schedule::table(&schedule);
                dialog.schedule = Arc::new(schedule);
                dialog.error = None;
            }
            Err(e) => {
                (dialog.lines, dialog.schedule) = (Vec::new(), Arc::default());
                dialog.error = Some(e);
            }
        }
    }
    true
}

/// Whether the window is open.
pub(crate) fn is_open(app: &PdfCraftApp) -> bool {
    app.dialogs.get::<ScheduleDialog>().is_some()
}

/// Once per frame while the window is open: keeps it up to date and does what its buttons ask.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let _ = app.dialogs.take_by_id::<ScheduleDialog>(window_id());
    if app.dialogs.get::<ScheduleDialog>().is_none() {
        return;
    }
    if !refresh(app) {
        app.dialogs.cancel::<ScheduleDialog>(ctx);
        return;
    }
    let file = app.active_ids().and_then(|(_, id)| app.session.get(id)).map(|d| d.name.clone()).unwrap_or_default();
    let date = app.session.report_date();
    let Some(dialog) = app.dialogs.get_mut::<ScheduleDialog>() else { return };
    let (schedule, picked) = (dialog.schedule.clone(), dialog.picked());
    match dialog.wanted.take() {
        None => {}
        Some(Wanted::Details) => {
            app.dialogs.cancel::<ScheduleDialog>(ctx);
            select(app, &picked);
        }
        Some(Wanted::Excel) => match pdfcraft_engine::area_schedule::workbook(&schedule, &file, &date) {
            Ok(bytes) => save(app, bytes, "area schedule.xlsx", "Excel", "xlsx"),
            Err(e) => app.notify_error(e),
        },
        Some(Wanted::Csv) => save(app, schedule::csv(&schedule).into_bytes(), "area schedule.csv", "CSV", "csv"),
    }
}

/// Select `areas` in the document, with the Measure panel open to edit what they are for.
fn select(app: &mut PdfCraftApp, areas: &[(usize, usize)]) {
    let Some(((view, _), (page, _))) = app.active_ids().zip(areas.first().copied()) else { return };
    app.quick_tool = crate::QuickTool::Select;
    if let Some(view) = app.views.get_mut(view) {
        view.go_to_page(page);
        view.session.comments.select_keys(areas);
    }
    app.left = crate::LeftPanel::Tool("measure");
    app.set_left_open(true);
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
