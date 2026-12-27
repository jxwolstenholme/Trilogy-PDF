//! Export to Excel: finds the tables on the chosen pages, or in the boxes the person drew, shows each one with a tick
//! box and a preview, and writes those ticked to one workbook. The search runs on the host's job queue; a change of
//! pages, boxes or document starts it again.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource};
use craft::host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use craft::host::{PickRequest, Wake, WriteIntent};
use craft::pages::PageRange;
use craft::pages::ui::range::{PageRangeChoices, PageRangeOptions};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{
    Bind, ColumnSpec, Entry, Props as _, Scroll, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing, clicked,
};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Spinner, Text};
use craft::ui::form::{Field, FieldGroup};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ListRow;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::pickers::Select;
use craft::ui::runtime::overlay::CloseReason;
use craft::ui::style::TypeRole;
use craft::ui::table::Table;
use craft::ui::text::NumberField;
use egui::Ui;
use pdfcraft_engine::DocId;
use pdfcraft_engine::export::ExportSource;
use pdfcraft_engine::tables::{self, Area, Found, Joined, MAX_AREAS, Note};

use super::job_count::JobCount;
use crate::i18n::{current, fmt, trn};
use crate::{PdfCraftApp, QuickTool};

/// The rows and columns of a table the preview shows.
const PREVIEW: (usize, usize) = (12, 16);

/// What the dialog searches and how it exports.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choices {
    range: PageRange,
    /// The boxes drawn round tables; with any, only what is in them is taken.
    boxes: Vec<Area>,
    /// Join tables that carry on over pages.
    join: bool,
    /// The tables left unticked, by their place among those found.
    off: BTreeSet<usize>,
    /// Which table the preview shows.
    shown: usize,
}

impl Default for Choices {
    fn default() -> Self {
        Self { range: PageRange::default(), boxes: Vec::new(), join: true, off: BTreeSet::new(), shown: 0 }
    }
}

/// The choices kept between openings, and the document the boxes were drawn on.
#[derive(Default)]
pub(crate) struct TablesState {
    choices: Choices,
    doc: Option<DocId>,
}

/// What a search is for: a change in any part starts a new one.
#[derive(Clone, PartialEq)]
struct Key {
    generation: u64,
    pages: Vec<usize>,
    boxes: Vec<Area>,
}

/// What the dialog closed for.
#[derive(Debug)]
pub(crate) enum Answer {
    Export(Vec<Joined>),
    DrawBox,
}

type Search = JobQueue<u64, Result<Found, String>>;

pub(crate) struct TablesDialog {
    doc: DocId,
    choices: Choices,
    count: usize,
    page: usize,
    /// The size of the current page, for a box round the whole of it.
    size: [f64; 2],
    key: Option<Key>,
    queue: Search,
    /// The serial of the search for `key`; a result of any other is stale.
    serial: u64,
    wake: Wake,
    done: Arc<AtomicUsize>,
    found: Option<Result<Found, String>>,
    /// The found tables as they would go in the workbook, for the `join` they were worked out with.
    joined: Option<(bool, Vec<Joined>)>,
}

impl TablesDialog {
    /// Starts a search when `key` is not the one searched for, cancelling the old one, and takes a result that arrived.
    fn update(&mut self, key: Key, source: impl FnOnce() -> ExportSource) {
        if self.key.as_ref() != Some(&key) {
            self.queue.reprioritize(|_, _| None);
            // Ticks are of the tables that were found; new ones start ticked.
            if self.key.is_some() {
                self.choices.off.clear();
            }
            self.key = Some(key.clone());
            self.found = None;
            self.joined = None;
            self.serial += 1;
            let source = source();
            let done = Arc::new(AtomicUsize::new(0));
            self.done = done.clone();
            let wake = self.wake.clone();
            self.queue.submit(self.serial, Priority::VISIBLE, move |cancel: &Cancel| {
                tables::find(&source, &key.pages, &key.boxes, |n| {
                    done.store(n, Ordering::Relaxed);
                    wake.wake();
                    !cancel.is_cancelled()
                })
            });
        }
        while let Some(finished) = self.queue.try_recv() {
            if finished.key == self.serial {
                self.found = Some(finished.result);
                self.joined = None;
            }
        }
        if let Some(Ok(found)) = &self.found
            && self.joined.as_ref().is_none_or(|(join, _)| *join != self.choices.join)
        {
            self.joined = Some((self.choices.join, tables::joined(&found.tables, self.choices.join)));
        }
    }

    fn tables(&self) -> &[Joined] {
        self.joined.as_ref().map_or(&[], |(_, t)| t)
    }

    /// The tables that go in the workbook.
    fn ticked(&self) -> Vec<Joined> {
        self.tables().iter().filter(|t| is_on(&self.choices, t)).cloned().collect()
    }
}

fn is_on(choices: &Choices, table: &Joined) -> bool {
    table.parts.iter().any(|p| !choices.off.contains(p))
}

fn tick(choices: &mut Choices, table: &Joined, on: bool) {
    for p in &table.parts {
        if on {
            choices.off.remove(p);
        } else {
            choices.off.insert(*p);
        }
    }
}

impl StackDialog for TablesDialog {
    type Result = Answer;

    fn id(&self) -> DialogId {
        dialog_id("export.xlsx")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Answer>> {
        let measuring = craft::ui::runtime::measure::active(ui.ctx());
        let mut draw = false;
        let view = View {
            count: self.count,
            page: self.page,
            size: self.size,
            done: self.done.load(Ordering::Relaxed),
            found: self.found.as_ref(),
            tables: self.joined.as_ref().map_or(&[], |(_, t)| t),
        };
        let out = FormDialog::new(tl!("Export to Excel").to_owned(), Bind::bound(&mut self.choices))
            .ok_label(tl!("Export…").to_owned())
            .shaped(|d| d.roomy(true))
            .show(ui, |ui, cx, choices| {
                draw = body(ui, choices, &view) || draw;
                // A measuring run closes nothing: the real run of the pass does.
                if draw && !measuring {
                    cx.request_close_as(CloseReason::Activated);
                }
                view.tables.iter().any(|t| is_on(choices, t))
            });
        if draw && !measuring {
            return Some(DialogResult::Ok(Answer::DrawBox));
        }
        match out.closed {
            Some(CloseReason::Activated) => Some(DialogResult::Ok(Answer::Export(self.ticked()))),
            Some(_) => Some(DialogResult::Cancel),
            None => None,
        }
    }
}

/// What the dialog shows besides its choices.
struct View<'a> {
    count: usize,
    page: usize,
    size: [f64; 2],
    done: usize,
    found: Option<&'a Result<Found, String>>,
    tables: &'a [Joined],
}

/// The dialog's rows. Whether the person asked to draw a box.
fn body(ui: &mut Ui, choices: &mut Choices, view: &View<'_>) -> bool {
    let mut draw = false;
    Stack::new().fill_width().show(ui, |ui, _| {
        if choices.boxes.is_empty() {
            let range = PageRangeOptions::new(tl!("Pages"), choices.range.clone(), view.count).choices(PageRangeChoices::CurrentFromTo);
            if let Some(next) = range.current(view.page).show(ui).changed {
                choices.range = next;
            }
        } else {
            boxes(ui, &mut choices.boxes);
        }
        Row::new().show(ui, |ui, _| {
            let more = choices.boxes.len() < MAX_AREAS;
            draw = clicked(&Button::new(tl!("Draw a box round a table").to_owned()).enabled(more).show(ui));
            let [width, height] = view.size;
            let whole = more && width > 0.0 && height > 0.0;
            if clicked(&Button::new(tl!("Take this whole page as one table").to_owned()).enabled(whole).show(ui)) {
                choices.boxes.push(Area { page: view.page, rect: [0.0, 0.0, width, height] });
            }
        });
        match view.found {
            None => {
                Row::new().show(ui, |ui, _| {
                    Spinner::new().show(ui);
                    Text::new(fmt(tl!("Looking for tables… {n} pages read"), &[("n", &view.done.to_string())])).show(ui);
                });
            }
            Some(Err(e)) => {
                Notice::new(Tone::Bad, fmt(tl!("Couldn't look for tables: {e}"), &[("e", e)])).layout(NoticeLayout::Inline).show(ui);
            }
            Some(Ok(found)) => {
                for (tone, text) in notes(found, !choices.boxes.is_empty()) {
                    Notice::new(tone, text).layout(NoticeLayout::Inline).show(ui);
                }
                if !view.tables.is_empty() {
                    results(ui, choices, found, view.tables);
                }
            }
        }
    });
    draw
}

/// The boxes drawn, each to be moved, sized or removed by its numbers.
fn boxes(ui: &mut Ui, boxes: &mut Vec<Area>) {
    let mut remove = None;
    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
        for (i, a) in boxes.iter_mut().enumerate() {
            let title = fmt(tl!("Box {n} on page {page}"), &[("n", &(i + 1).to_string()), ("page", &(a.page + 1).to_string())]);
            FieldGroup::new(title.clone()).show(ui, |ui, _| {
                let [x0, y0, x1, y1] = a.rect;
                Row::new().show(ui, |ui, _| {
                    let [left, top, right, bottom] = &mut a.rect;
                    edge(ui, i, tl!("Left"), left, 0.0, x1 - 1.0);
                    edge(ui, i, tl!("Top"), top, 0.0, y1 - 1.0);
                    edge(ui, i, tl!("Right"), right, x0 + 1.0, f64::from(f32::MAX));
                    edge(ui, i, tl!("Bottom"), bottom, y0 + 1.0, f64::from(f32::MAX));
                });
                if clicked(&Button::new(fmt(tl!("Remove box {n}"), &[("n", &(i + 1).to_string())])).show(ui)) {
                    remove = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        boxes.remove(i);
    }
}

/// One edge of a box, in points from the page's top left. An emptied field keeps the edge.
fn edge(ui: &mut Ui, of: usize, label: &str, value: &mut f64, least: f64, most: f64) {
    let most = most.max(least);
    let mut typed = Some(*value);
    Field::new(label.to_owned()).id_salt(("table box", of, label)).show(ui, |ui, _| {
        NumberField::new(label.to_owned(), Bind::bound(&mut typed)).range(least..=most).unit("pt").show(ui);
    });
    if let Some(v) = typed.filter(|v| v.is_finite()) {
        *value = v.max(least).min(most);
    }
}

/// `pages` (0-based, in order) as people write them: "1, 3-5".
fn page_list(pages: &[usize]) -> String {
    let mut runs: Vec<[usize; 2]> = Vec::new();
    for p in pages {
        match runs.last_mut() {
            Some(r) if r[1] + 1 == *p || r[1] == *p => r[1] = *p,
            _ => runs.push([*p; 2]),
        }
    }
    runs.iter().map(|[a, b]| if a == b { (a + 1).to_string() } else { format!("{}-{}", a + 1, b + 1) }).collect::<Vec<_>>().join(", ")
}

/// What the person has to know about the pages searched.
fn notes(found: &Found, boxed: bool) -> Vec<(Tone, String)> {
    [Note::NoText, Note::NoTable, Note::PartlyRead, Note::UnknownLetters]
        .into_iter()
        .filter_map(|note| {
            let pages: Vec<usize> = found.notes.iter().filter(|(_, n)| *n == note).map(|(p, _)| *p).collect();
            if pages.is_empty() {
                return None;
            }
            let (tone, text) = match note {
                Note::NoText if boxed => (
                    Tone::Warn,
                    tl!("There is no text in the box on these pages: {pages}. If a page is a scan, recognize its text first (Recognize text)."),
                ),
                Note::NoText => {
                    (Tone::Warn, tl!("These pages have no text: {pages}. If they are scans, recognize their text first (Recognize text)."))
                }
                Note::NoTable => (Tone::Info, tl!("No table was found on these pages: {pages}. Draw a box round a table to take it anyway.")),
                Note::PartlyRead => {
                    (Tone::Warn, tl!("These pages have too much on them to read in full: {pages}. A table, or part of one, may be missing."))
                }
                Note::UnknownLetters => (
                    Tone::Warn,
                    tl!("The file doesn't say what some letters are in the tables on these pages: {pages}. Check them against the page."),
                ),
            };
            Some((tone, fmt(text, &[("pages", &page_list(&pages))])))
        })
        .collect()
}

/// "Pages 3-5 · 40 rows, 6 columns".
fn title(table: &Joined) -> String {
    let [first, last] = table.pages;
    let place = if first == last {
        fmt(tl!("Page {n}"), &[("n", &(first + 1).to_string())])
    } else {
        fmt(tl!("Pages {first}-{last}"), &[("first", &(first + 1).to_string()), ("last", &(last + 1).to_string())])
    };
    let rows = trn(current(), table.rows.len() as u64, "{n} row", "{n} rows");
    let columns = trn(current(), table.rows.first().map_or(0, Vec::len) as u64, "{n} column", "{n} columns");
    format!("{place} · {rows}, {columns}")
}

/// The tables found, each with its tick box, and a preview of one.
fn results(ui: &mut Ui, choices: &mut Choices, found: &Found, tables: &[Joined]) {
    // Whether joining changes anything.
    if tables.len() < found.tables.len() || !choices.join {
        Checkbox::new(Bind::bound(&mut choices.join)).label(tl!("Join tables that carry on over pages").to_owned()).show(ui);
    }
    let titles: Vec<String> = tables.iter().enumerate().map(|(i, t)| format!("{}. {}", i + 1, title(t))).collect();
    FieldGroup::new(tl!("Tables to export").to_owned()).show(ui, |ui, _| {
        if tables.len() > 1 {
            let mut all = tables.iter().all(|t| is_on(choices, t));
            if Checkbox::new(Bind::bound(&mut all)).label(tl!("All tables").to_owned()).show(ui).value().is_some() {
                for t in tables {
                    tick(choices, t, all);
                }
            }
        }
        Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
            for (t, name) in tables.iter().zip(&titles) {
                let mut on = is_on(choices, t);
                if Checkbox::new(Bind::bound(&mut on)).label(name.clone()).show(ui).value().is_some() {
                    tick(choices, t, on);
                }
            }
        });
    });
    choices.shown = choices.shown.min(tables.len().saturating_sub(1));
    if tables.len() > 1 {
        let entries: Vec<Entry<usize>> = titles.iter().enumerate().map(|(i, t)| Entry::new(i, t.clone())).collect();
        Select::new(tl!("Preview").to_owned(), Bind::bound(&mut choices.shown), &entries).show(ui);
    }
    if let Some(table) = tables.get(choices.shown) {
        preview(ui, table);
    }
}

struct Lines<'a>(&'a [Vec<String>]);

impl DisplayOrder<usize> for Lines<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        self.0.get(at)?.first().map(|t| std::borrow::Cow::Borrowed(t.as_str()))
    }
}

impl ItemSource<usize> for Lines<'_> {}

/// The first rows and columns of `table`, under the letters a spreadsheet gives its columns.
fn preview(ui: &mut Ui, table: &Joined) {
    let (rows, columns) = (table.rows.len(), table.rows.first().map_or(0, Vec::len));
    let shown = table.rows.get(..rows.min(PREVIEW.0)).unwrap_or_default();
    let keys: Vec<(ColumnKey, String)> = (0..).map(ColumnKey::index).zip(('A'..='Z').map(String::from)).take(columns.min(PREVIEW.1)).collect();
    let specs = keys.iter().map(|(key, letter)| ColumnSpec::new(key.clone(), letter.clone(), ColumnWidth::Content)).collect();
    Table::<usize>::new(tl!("Preview of the table").to_owned(), specs)
        .select(SelectMode::None)
        .sizing(Sizing::Content)
        .natural_height(true)
        .striped(true)
        .show_items(ui, &Lines(shown), &mut |at, icx| {
            let Some(line) = shown.get(*at) else { return ListRow::new("") };
            let row = ListRow::new(line.first().cloned().unwrap_or_default()).cells(icx.cells()).striped(icx.row.striped);
            keys.iter().zip(line).skip(1).fold(row, |row, ((key, _), text)| row.cell(key.clone(), text.clone()))
        });
    if rows > PREVIEW.0 || columns > PREVIEW.1 {
        let sizes = [rows.min(PREVIEW.0), rows, columns.min(PREVIEW.1), columns].map(|n| n.to_string());
        let text = fmt(
            tl!("Showing {r} of {rows} rows and {c} of {columns} columns. All of them are exported."),
            &[("r", &sizes[0]), ("rows", &sizes[1]), ("c", &sizes[2]), ("columns", &sizes[3])],
        );
        Text::new(text).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    }
}

/// Opens the dialog over the active document. Boxes drawn on another document are dropped.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context) {
    // What's typed in a form field is part of the document (#166).
    if !app.commit_form_typing(ctx) {
        return;
    }
    let Some((_, doc)) = app.active_ids() else { return };
    if !app.may_copy(doc) {
        return;
    }
    if app.tables.doc != Some(doc) {
        app.tables = TablesState { choices: Choices { join: app.tables.choices.join, ..Choices::default() }, doc: Some(doc) };
    }
    reopen(app, doc);
}

fn reopen(app: &mut PdfCraftApp, doc: DocId) {
    let wake = app.wake.clone();
    let options = QueueOptions { lanes: 1, name: "tables", ..QueueOptions::default() };
    let queue = JobQueue::new(app.host.jobs_shared().clone(), wake.clone(), options);
    let dialog = TablesDialog {
        doc,
        choices: app.tables.choices.clone(),
        count: 0,
        page: 0,
        size: [0.0; 2],
        key: None,
        queue,
        serial: 0,
        wake,
        done: Arc::default(),
        found: None,
        joined: None,
    };
    crate::dialogs::host::open(app, dialog);
}

/// Once per pass: gives the open dialog the document as it is, and acts on its answer.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    if let Some(result) = app.dialogs.take::<TablesDialog>() {
        match result {
            DialogResult::Ok(Answer::Export(tables)) => export(app, tables),
            DialogResult::Ok(Answer::DrawBox) => {
                app.quick_tool = QuickTool::TableBox;
                app.notify_tr("Drag a box round the table");
            }
            _ => {}
        }
    }
    let Some((doc, choices)) = app.dialogs.get::<TablesDialog>().map(|d| (d.doc, d.choices.clone())) else { return };
    app.tables = TablesState { choices, doc: Some(doc) };
    let page = app.active_ids().filter(|(_, id)| *id == doc).and_then(|(view, _)| app.views.get(view)).map(crate::DocView::current);
    let (Some(page), Some(document)) = (page, app.session.get(doc)) else {
        app.dialogs.cancel::<TablesDialog>(ctx);
        return;
    };
    let count = document.info.pages.len();
    let Some(dialog) = app.dialogs.get_mut::<TablesDialog>() else { return };
    dialog.count = count;
    dialog.page = page;
    dialog.size = document.info.pages.get(page).map_or([0.0; 2], |p| [f64::from(p.width), f64::from(p.height)]);
    dialog.choices.boxes.retain(|a| a.page < count);
    let key = Key {
        generation: document.edit_generation(),
        pages: if dialog.choices.boxes.is_empty() { dialog.choices.range.pages(count, page, &[]) } else { Vec::new() },
        boxes: dialog.choices.boxes.clone(),
    };
    dialog.update(key, || document.export_source());
}

/// A box was drawn on `page` of `doc`: the dialog comes back with it.
pub(crate) fn box_drawn(app: &mut PdfCraftApp, doc: DocId, page: usize, rect: [f32; 4]) {
    app.quick_tool = QuickTool::Select;
    // The tool outlives the tab it was chosen on.
    if !app.may_copy(doc) {
        return;
    }
    if app.tables.doc != Some(doc) {
        app.tables = TablesState { choices: Choices { join: app.tables.choices.join, ..Choices::default() }, doc: Some(doc) };
    }
    let choices = &mut app.tables.choices;
    choices.boxes.push(Area { page, rect: rect.map(f64::from) });
    choices.off.clear();
    choices.shown = 0;
    reopen(app, doc);
}

/// Asks where, then writes `tables` to a workbook there.
fn export(app: &mut PdfCraftApp, tables: Vec<Joined>) {
    let Some((_, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_owned();
    let folder = super::files::document_folder(doc.path.as_deref());
    let mut request = PickRequest::save("export.tables").title(tl!("Export to Excel")).filter("XLSX", &["xlsx"]).file_name(format!("{stem}.xlsx"));
    if let Some(folder) = folder {
        request = request.default_directory(folder);
    }
    app.pick_file(request, None, move |app, _, picked| {
        let Some(path) = picked.first_path() else { return };
        let (host, lang) = (app.host.clone(), current());
        app.export_jobs.submit(id, Priority::VISIBLE, move |_| {
            // Runs on a worker thread: the message is in the window's language.
            crate::i18n::set_current(lang);
            let written = tables::workbook(&tables)
                .and_then(|bytes| host.files().write(&path, &bytes, WriteIntent::SaveAs).map(|_| ()).map_err(|e| e.to_string()));
            match written {
                Ok(()) => {
                    let count = trn(lang, tables.len() as u64, "Exported {n} table", "Exported {n} tables");
                    fmt(tl!("{msg} to {dir}"), &[("msg", &count), ("dir", &path.display().to_string())])
                }
                Err(e) => fmt(tl!("Export stopped: {e}"), &[("e", &e)]),
            }
        });
        app.export_status = Some(Arc::new(JobCount::default()));
    });
}
