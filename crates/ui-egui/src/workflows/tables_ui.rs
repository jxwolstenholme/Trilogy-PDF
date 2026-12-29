//! Export to Excel: finds the tables on the chosen pages, with what is in the boxes the person drew in place of those
//! they overlap, shows each one with a tick box and a preview, and writes those ticked to one workbook. The search runs
//! on the host's job queue; a change of pages, boxes or document starts it again.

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
use craft::ui::list::{CellStatus, ListRow};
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
use pdfcraft_engine::tables::{self, Area, Cell, Dates, Found, Joined, MAX_AREAS, Note};

use super::job_count::JobCount;
use super::table_columns::{self, Change, Picture};
use crate::i18n::{current, fmt, trn};
use crate::{PdfCraftApp, QuickTool};

/// The rows of a table in view at once in the preview, which scrolls to the rest, and the columns it shows.
pub(super) const PREVIEW: (u16, usize) = (12, 26);

/// A table found: its page and box, which stay the same when others are found beside it.
type Place = (usize, [f64; 4]);

/// What the dialog searches and how it exports.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choices {
    range: PageRange,
    /// The boxes drawn round tables: each is a table, in place of those found that it overlaps.
    boxes: Vec<Area>,
    /// Join tables that carry on over pages.
    join: bool,
    /// Write dates as dates, read day/month/year.
    uk_dates: bool,
    /// The tables left unticked.
    off: Vec<Place>,
    /// Which table the preview shows.
    shown: usize,
    /// The box whose table the preview goes to once it is found.
    look_at: Option<usize>,
}

impl Choices {
    fn dates(&self) -> Dates {
        if self.uk_dates { Dates::DayFirst } else { Dates::Text }
    }

    /// What stays from one document to the next.
    fn kept(&self) -> Self {
        Self { join: self.join, uk_dates: self.uk_dates, ..Self::default() }
    }
}

impl Default for Choices {
    fn default() -> Self {
        Self { range: PageRange::default(), boxes: Vec::new(), join: true, uk_dates: false, off: Vec::new(), shown: 0, look_at: None }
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
pub(super) struct Key {
    pub generation: u64,
    pub pages: Vec<usize>,
    pub boxes: Vec<Area>,
}

/// What the dialog closed for.
#[derive(Debug)]
pub(crate) enum Answer {
    Export(Vec<Joined>, Dates),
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
    finder: Finder,
}

/// Looks for tables off the window's thread, and keeps what it found last.
pub(super) struct Finder {
    key: Option<Key>,
    queue: Search,
    /// The serial of the search for `key`; a result of any other is stale.
    serial: u64,
    wake: Wake,
    done: Arc<AtomicUsize>,
    pub found: Option<Result<Found, String>>,
    /// The found tables as they would go in the workbook, for the `join` they were worked out with.
    joined: Option<(bool, Vec<Joined>)>,
    pub looks: Vec<Look>,
    /// What was read in each box, kept while a change to it is searched for.
    pub pictures: Vec<(Place, Picture)>,
}

/// What a table's cells become in the workbook.
pub(super) struct Look {
    /// The cells with a date, and those with something like one that can't be read for sure.
    pub dates: [usize; 2],
    /// The columns with numbers, with dates as text and with dates as dates.
    pub numeric: [Vec<bool>; 2],
}

impl Look {
    fn of(table: &Joined) -> Self {
        let numeric = [Dates::Text, Dates::DayFirst].map(|dates| {
            let sheet = table.sheet(String::new(), dates);
            let number = |c: usize| sheet.rows.iter().skip(table.headings).any(|r| matches!(r.cells.get(c), Some(Cell::Number(..))));
            (0..table.rows.first().map_or(0, Vec::len)).map(number).collect()
        });
        Look { dates: table.dates(), numeric }
    }
}

impl Finder {
    pub fn new(app: &PdfCraftApp) -> Self {
        let wake = app.wake.clone();
        let options = QueueOptions { lanes: 1, name: "tables", ..QueueOptions::default() };
        Finder {
            key: None,
            queue: JobQueue::new(app.host.jobs_shared().clone(), wake.clone(), options),
            serial: 0,
            wake,
            done: Arc::default(),
            found: None,
            joined: None,
            looks: Vec::new(),
            pictures: Vec::new(),
        }
    }

    /// Starts a search when `key` is not the one searched for, cancelling the old one, and takes a result that arrived.
    /// Whether the tables were put together anew.
    pub fn update(&mut self, key: Key, join: bool, source: impl FnOnce() -> ExportSource) -> bool {
        if self.key.as_ref() != Some(&key) {
            self.queue.reprioritize(|_, _| None);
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
                if let (Ok(found), Some(key)) = (&finished.result, &self.key) {
                    self.pictures = pictures(found, &key.boxes);
                }
                self.found = Some(finished.result);
                self.joined = None;
            }
        }
        if let Some(Ok(found)) = &self.found
            && self.joined.as_ref().is_none_or(|(with, _)| *with != join)
        {
            let joined = tables::joined(&found.tables, join);
            self.looks = joined.iter().map(Look::of).collect();
            self.joined = Some((join, joined));
            return true;
        }
        false
    }

    pub fn tables(&self) -> &[Joined] {
        self.joined.as_ref().map_or(&[], |(_, t)| t)
    }
}

impl TablesDialog {
    /// Keeps the search to what the choices ask for, and shows the table of a box just made.
    fn update(&mut self, key: Key, source: impl FnOnce() -> ExportSource) {
        if self.finder.update(key, self.choices.join, source)
            && let Some(i) = self.choices.look_at.take()
            && let Some(Ok(found)) = &self.finder.found
        {
            let table = found.areas.get(i).and_then(|a| a.table);
            self.choices.shown = self.finder.tables().iter().position(|j| table.is_some_and(|t| j.parts.contains(&t))).unwrap_or(0);
        }
    }

    /// The tables that go in the workbook.
    fn ticked(&self) -> Vec<Joined> {
        let Some(Ok(found)) = &self.finder.found else { return Vec::new() };
        self.finder.tables().iter().filter(|t| is_on(&self.choices, found, t)).cloned().collect()
    }
}

/// What was read in each of `boxes`.
fn pictures(found: &Found, boxes: &[Area]) -> Vec<(Place, Picture)> {
    let picture = |(area, read): (&Area, &tables::Marked)| {
        let table = found.tables.get(read.table?)?;
        Some(((area.page, area.rect), Picture { words: read.words.clone(), parts: table.parts.clone(), sideways: table.sideways }))
    };
    boxes.iter().zip(&found.areas).filter_map(picture).collect()
}

/// Where the parts of `table` are.
fn places<'a>(found: &'a Found, table: &'a Joined) -> impl Iterator<Item = Place> + 'a {
    table.parts.iter().filter_map(|p| found.tables.get(*p)).map(|t| (t.page, t.rect))
}

fn is_on(choices: &Choices, found: &Found, table: &Joined) -> bool {
    places(found, table).any(|p| !choices.off.contains(&p))
}

fn tick(choices: &mut Choices, found: &Found, table: &Joined, on: bool) {
    for p in places(found, table) {
        choices.off.retain(|o| *o != p);
        if !on {
            choices.off.push(p);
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
            done: self.finder.done.load(Ordering::Relaxed),
            found: self.finder.found.as_ref(),
            tables: self.finder.tables(),
            looks: &self.finder.looks,
            pictures: &self.finder.pictures,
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
                matches!(view.found, Some(Ok(found)) if view.tables.iter().any(|t| is_on(choices, found, t)))
            });
        if draw && !measuring {
            return Some(DialogResult::Ok(Answer::DrawBox));
        }
        match out.closed {
            Some(CloseReason::Activated) => Some(DialogResult::Ok(Answer::Export(self.ticked(), self.choices.dates()))),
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
    looks: &'a [Look],
    pictures: &'a [(Place, Picture)],
}

/// The dialog's rows. Whether the person asked to draw a box.
fn body(ui: &mut Ui, choices: &mut Choices, view: &View<'_>) -> bool {
    let mut draw = false;
    Stack::new().fill_width().show(ui, |ui, _| {
        let range = PageRangeOptions::new(tl!("Pages"), choices.range, view.count).choices(PageRangeChoices::CurrentFromTo);
        if let Some(next) = range.current(view.page).show(ui).changed {
            choices.range = next;
        }
        if !choices.boxes.is_empty() {
            boxes(ui, &mut choices.boxes, view.pictures);
        }
        Row::new().show(ui, |ui, _| {
            let more = choices.boxes.len() < MAX_AREAS;
            draw = clicked(&Button::new(tl!("Draw a box round a table").to_owned()).enabled(more).show(ui));
            let [width, height] = view.size;
            let whole = more && width > 0.0 && height > 0.0;
            if clicked(&Button::new(tl!("Take this whole page as one table").to_owned()).enabled(whole).show(ui)) {
                choices.look_at = Some(choices.boxes.len());
                choices.boxes.push(Area { page: view.page, rect: [0.0, 0.0, width, height], parts: None });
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
                for (tone, text) in notes(found, &choices.boxes) {
                    Notice::new(tone, text).layout(NoticeLayout::Inline).show(ui);
                }
                if !view.tables.is_empty() {
                    results(ui, choices, found, view);
                }
            }
        }
    });
    draw
}

/// A name over the rows it is for.
pub(super) fn heading(ui: &mut Ui, text: &str) {
    Text::new(text.to_owned()).role(TypeRole::BodyStrong).show(ui);
}

/// The boxes drawn, each to be moved, sized or removed by its numbers, with the lines between its columns.
fn boxes(ui: &mut Ui, boxes: &mut Vec<Area>, pictures: &[(Place, Picture)]) {
    let mut remove = None;
    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
        for (i, a) in boxes.iter_mut().enumerate() {
            let title = fmt(tl!("Box {n} on page {page}"), &[("n", &(i + 1).to_string()), ("page", &(a.page + 1).to_string())]);
            heading(ui, &title);
            FieldGroup::new(title.clone()).show(ui, |ui, _| {
                let read = pictures.iter().find(|(p, _)| *p == (a.page, a.rect)).map(|(_, p)| p);
                let [x0, y0, x1, y1] = a.rect;
                Row::new().show(ui, |ui, _| {
                    let [left, top, right, bottom] = &mut a.rect;
                    edge(ui, i, tl!("Left"), left, 0.0, x1 - 1.0);
                    edge(ui, i, tl!("Top"), top, 0.0, y1 - 1.0);
                    edge(ui, i, tl!("Right"), right, x0 + 1.0, f64::from(f32::MAX));
                    edge(ui, i, tl!("Bottom"), bottom, y0 + 1.0, f64::from(f32::MAX));
                });
                if let Some(read) = read {
                    let parts = a.parts.clone().unwrap_or_else(|| read.parts.clone());
                    match table_columns::show(ui, i + 1, a.rect, read, &parts, a.parts.is_some()) {
                        Some(Change::Set(parts)) => a.parts = Some(parts),
                        Some(Change::Found) => a.parts = None,
                        None => {}
                    }
                }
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
pub(super) fn notes(found: &Found, boxes: &[Area]) -> Vec<(Tone, String)> {
    let empty: Vec<usize> = boxes.iter().zip(&found.areas).filter(|(_, m)| m.table.is_none()).map(|(a, _)| a.page).collect();
    let on = |note: Note, in_box: bool| -> Vec<usize> {
        let of = |p: &usize| note != Note::NoText || empty.contains(p) == in_box;
        found.notes.iter().filter(|(_, n)| *n == note).map(|(p, _)| *p).filter(of).collect()
    };
    let said = [
        (
            Tone::Warn,
            on(Note::NoText, true),
            tl!("There is no text in the box on these pages: {pages}. If a page is a scan, recognize its text first (Recognize text)."),
        ),
        (
            Tone::Warn,
            on(Note::NoText, false),
            tl!("These pages have no text: {pages}. If they are scans, recognize their text first (Recognize text)."),
        ),
        (
            Tone::Warn,
            on(Note::Damaged, false),
            tl!("These pages are damaged in the file: {pages}. A table on them, or part of one, may be missing. Ask for a new copy of the file."),
        ),
        (Tone::Info, on(Note::NoTable, false), tl!("No table was found on these pages: {pages}. Draw a box round a table to take it anyway.")),
        (
            Tone::Warn,
            on(Note::PartlyRead, false),
            tl!("These pages have too much on them to read in full: {pages}. A table, or part of one, may be missing."),
        ),
        (
            Tone::Warn,
            on(Note::UnknownLetters, false),
            tl!("The file doesn't say what some letters are in the tables on these pages: {pages}. Check them against the page."),
        ),
        (
            Tone::Warn,
            on(Note::Crowded, false),
            tl!(
                "Some cells on these pages hold two or more figures, kept as text: {pages}. The columns or rows could not be told apart. Correct the columns, or draw a box."
            ),
        ),
        (
            Tone::Warn,
            on(Note::LeftOut, false),
            tl!(
                "Lines with figures close to a table were left out on these pages: {pages}. One may be a total. Draw a box round all of the table to take them."
            ),
        ),
        (
            Tone::Warn,
            on(Note::Marked, false),
            tl!(
                "Some figures on these pages have a footnote mark, a word or a name in the same cell: {pages}. They stay as text, so Excel doesn't add them up."
            ),
        ),
        (
            Tone::Warn,
            on(Note::ColumnAlone, false),
            tl!(
                "These pages have one column of figures and no table: {pages}. It may be a column of the table on the page before, so that table may have a column missing."
            ),
        ),
        (
            Tone::Warn,
            on(Note::InPieces, false),
            tl!(
                "On these pages a table may be the rest of the one before it, or its first row may not belong to the row it was joined to: {pages}. Check them before you add up one sheet. To take a table as one, draw a box round all of it."
            ),
        ),
        (
            Tone::Warn,
            on(Note::WordsLeftOut, false),
            tl!(
                "Words close to a table were left out on these pages: {pages}. They may be its headings or the rest of a name. Draw a box round all of the table to take them."
            ),
        ),
        (
            Tone::Warn,
            on(Note::HeadingsAgain, false),
            tl!(
                "On these pages a table may be two: {pages}. Its headings stand again part of the way down, or it was joined to the page before after a total or under a new title. Check it before you add up a column. To part them, draw a box round each, or untick Join tables that carry on over pages."
            ),
        ),
    ];
    said.into_iter()
        .filter(|(_, pages, _)| !pages.is_empty())
        .map(|(tone, pages, text)| (tone, fmt(text, &[("pages", &page_list(&pages))])))
        .collect()
}

/// "Pages 3-5 · 40 rows, 6 columns".
pub(super) fn title(table: &Joined) -> String {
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
fn results(ui: &mut Ui, choices: &mut Choices, found: &Found, view: &View<'_>) {
    let tables = view.tables;
    // Whether joining changes anything.
    if tables.len() < found.tables.len() || !choices.join {
        Checkbox::new(Bind::bound(&mut choices.join)).label(tl!("Join tables that carry on over pages").to_owned()).show(ui);
    }
    let titles: Vec<String> = tables.iter().enumerate().map(|(i, t)| format!("{}. {}", i + 1, title(t))).collect();
    heading(ui, tl!("Tables to export"));
    FieldGroup::new(tl!("Tables to export").to_owned()).show(ui, |ui, _| {
        if tables.len() > 1 {
            let mut all = tables.iter().all(|t| is_on(choices, found, t));
            if Checkbox::new(Bind::bound(&mut all)).label(tl!("All tables").to_owned()).show(ui).value().is_some() {
                for t in tables {
                    tick(choices, found, t, all);
                }
            }
        }
        Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
            for (t, name) in tables.iter().zip(&titles) {
                let mut on = is_on(choices, found, t);
                if Checkbox::new(Bind::bound(&mut on)).label(name.clone()).show(ui).value().is_some() {
                    tick(choices, found, t, on);
                }
            }
        });
    });
    let ticked = view.tables.iter().zip(view.looks).filter(|(t, _)| is_on(choices, found, t));
    let count = ticked.fold([0; 2], |n, (_, l)| [n[0] + l.dates[0], n[1] + l.dates[1]]);
    dates(ui, &mut choices.uk_dates, count);
    choices.shown = choices.shown.min(tables.len().saturating_sub(1));
    heading(ui, tl!("Preview"));
    if tables.len() > 1 {
        let entries: Vec<Entry<usize>> = titles.iter().enumerate().map(|(i, t)| Entry::new(i, t.clone())).collect();
        Select::new(tl!("Preview").to_owned(), Bind::bound(&mut choices.shown), &entries).show(ui);
    }
    let Some((table, look)) = tables.get(choices.shown).zip(view.looks.get(choices.shown)) else { return };
    let [text, dated] = &look.numeric;
    preview(ui, table, if choices.uk_dates { dated } else { text });
    // The parts of it that are not boxes yet.
    let new: Vec<Area> = table
        .parts
        .iter()
        .filter(|p| !found.areas.iter().any(|a| a.table == Some(**p)))
        .filter_map(|p| found.tables.get(*p))
        .map(|t| Area { page: t.page, rect: t.rect, parts: Some(t.parts.clone()) })
        .collect();
    if !new.is_empty() {
        let room = choices.boxes.len() + new.len() <= MAX_AREAS;
        if clicked(&Button::new(tl!("Correct the columns of this table").to_owned()).enabled(room).show(ui)) {
            choices.look_at = Some(choices.boxes.len());
            choices.boxes.extend(new);
        }
    }
}

/// The choice of dates as dates, when the tables have any ([`Look::dates`]), and what stays text.
pub(super) fn dates(ui: &mut Ui, uk_dates: &mut bool, [read, unread]: [usize; 2]) {
    if read + unread == 0 {
        return;
    }
    Checkbox::new(Bind::bound(uk_dates)).label(tl!("UK dates (day/month/year)").to_owned()).show(ui);
    if *uk_dates {
        if unread > 0 {
            let text = trn(
                current(),
                unread as u64,
                "{n} date can't be read for sure, such as one with a two-figure year, and stays as text.",
                "{n} dates can't be read for sure, such as those with a two-figure year, and stay as text.",
            );
            Notice::new(Tone::Warn, text).layout(NoticeLayout::Inline).show(ui);
        }
    } else {
        let text = trn(
            current(),
            (read + unread) as u64,
            "{n} date stays as text. Tick the box to write it as an Excel date.",
            "{n} dates stay as text. Tick the box to write them as Excel dates.",
        );
        Text::new(text).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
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

/// `table`, under the letters a spreadsheet gives its columns, with the columns of numbers set right.
pub(super) fn preview(ui: &mut Ui, table: &Joined, numeric: &[bool]) {
    let columns = table.rows.first().map_or(0, Vec::len);
    let keys: Vec<(ColumnKey, String)> = (0..).map(ColumnKey::index).zip(('A'..='Z').map(String::from)).take(columns.min(PREVIEW.1)).collect();
    let numeric = |c: usize| numeric.get(c) == Some(&true);
    let spec = |(c, (key, letter)): (usize, &(ColumnKey, String))| {
        let spec = ColumnSpec::new(key.clone(), letter.clone(), ColumnWidth::Content);
        if numeric(c) { spec.numeric() } else { spec }
    };
    Table::<usize>::new(tl!("Preview of the table").to_owned(), keys.iter().enumerate().map(spec).collect())
        .select(SelectMode::None)
        .sizing(Sizing::Content)
        .max_rows(PREVIEW.0)
        .striped(true)
        .show_items(ui, &Lines(&table.rows), &mut |at, icx| {
            let Some(line) = table.rows.get(*at) else { return ListRow::new("") };
            let row = ListRow::new(line.first().cloned().unwrap_or_default()).cells(icx.cells()).striped(icx.row.striped);
            keys.iter().zip(line).enumerate().skip(1).fold(row, |row, (c, ((key, _), text))| {
                // A figure that stays text among numbers is marked: it is in no sum.
                if *at >= table.headings && numeric(c) && tables::stays_text(text) {
                    row.cell_status(key.clone(), CellStatus::new(Tone::Warn, text.clone()).tip(tl!("This figure stays as text")))
                } else {
                    row.cell(key.clone(), text.clone())
                }
            })
        });
    if columns > PREVIEW.1 {
        let text = fmt(
            tl!("Showing {c} of {columns} columns. All of them are exported."),
            &[("c", &PREVIEW.1.to_string()), ("columns", &columns.to_string())],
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
        app.tables = TablesState { choices: app.tables.choices.kept(), doc: Some(doc) };
    }
    reopen(app, doc);
}

fn reopen(app: &mut PdfCraftApp, doc: DocId) {
    let dialog = TablesDialog { doc, choices: app.tables.choices.clone(), count: 0, page: 0, size: [0.0; 2], finder: Finder::new(app) };
    crate::dialogs::host::open(app, dialog);
}

/// Once per pass: gives the open dialog the document as it is, and acts on its answer.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    if let Some(result) = app.dialogs.take::<TablesDialog>() {
        match result {
            DialogResult::Ok(Answer::Export(tables, dates)) => export(app, tables, dates),
            DialogResult::Ok(Answer::DrawBox) => {
                app.quick_tool = QuickTool::TableBox;
                app.table_panel.for_dialog = true;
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
    let key =
        Key { generation: document.edit_generation(), pages: dialog.choices.range.pages(count, page, &[]), boxes: dialog.choices.boxes.clone() };
    dialog.update(key, || document.export_source());
}

/// A box was drawn on `page` of `doc`: the dialog comes back with it when it asked for one, and the Extract tables
/// panel takes it otherwise.
pub(crate) fn box_drawn(app: &mut PdfCraftApp, doc: DocId, page: usize, rect: [f32; 4]) {
    if !std::mem::take(&mut app.table_panel.for_dialog) {
        super::table_panel::box_drawn(app, doc, page, rect);
        return;
    }
    app.quick_tool = QuickTool::Select;
    // The tool outlives the tab it was chosen on.
    if !app.may_copy(doc) {
        return;
    }
    if app.tables.doc != Some(doc) {
        app.tables = TablesState { choices: app.tables.choices.kept(), doc: Some(doc) };
    }
    let choices = &mut app.tables.choices;
    choices.look_at = Some(choices.boxes.len());
    choices.boxes.push(Area { page, rect: rect.map(f64::from), parts: None });
    reopen(app, doc);
}

/// Asks where, then writes `tables` to a workbook there.
pub(super) fn export(app: &mut PdfCraftApp, tables: Vec<Joined>, dates: Dates) {
    let count = tables.len();
    save(app, ["XLSX", "xlsx"], tl!("Export to Excel"), count, move || tables::workbook_with(&tables, dates));
}

/// Asks where, then writes `table` to a CSV file there.
pub(super) fn export_csv(app: &mut PdfCraftApp, table: Joined) {
    save(app, ["CSV", "csv"], tl!("Save table as CSV"), 1, move || tables::csv(&table));
}

/// Asks where to save a file of this `kind` (its name and extension), then writes there what `make` gives, off the
/// window's thread.
fn save(
    app: &mut PdfCraftApp,
    [kind, extension]: [&'static str; 2],
    title: &str,
    count: usize,
    make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
) {
    let Some((_, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_owned();
    let folder = super::files::document_folder(doc.path.as_deref());
    let mut request = PickRequest::save("export.tables").title(title).filter(kind, &[extension]).file_name(format!("{stem}.{extension}"));
    if let Some(folder) = folder {
        request = request.default_directory(folder);
    }
    app.pick_file(request, None, move |app, _, picked| {
        let Some(path) = picked.first_path() else { return };
        let (host, lang) = (app.host.clone(), current());
        app.export_jobs.submit(id, Priority::VISIBLE, move |_| {
            // Runs on a worker thread: the message is in the window's language.
            crate::i18n::set_current(lang);
            let written = make().and_then(|bytes| host.files().write(&path, &bytes, WriteIntent::SaveAs).map(|_| ()).map_err(|e| e.to_string()));
            match written {
                Ok(()) => {
                    let count = trn(lang, count as u64, "Exported {n} table", "Exported {n} tables");
                    fmt(tl!("{msg} to {dir}"), &[("msg", &count), ("dir", &path.display().to_string())])
                }
                Err(e) => fmt(tl!("Export stopped: {e}"), &[("e", &e)]),
            }
        });
        app.export_status = Some(Arc::new(JobCount::default()));
    });
}
