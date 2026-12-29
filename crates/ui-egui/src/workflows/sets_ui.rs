//! Compare drawing sets: choose the older and the newer set, check which sheets pair, then compare and overlay every
//! pair into one new document. Reading the sets and comparing them each run on the job queue with a progress card and
//! Cancel, so the window stays free; the work itself is [`pdfcraft_engine::sheet_sets`].

use std::cell::Cell;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource, Selection, Value};
use craft::host::{PickRequest, Picked};
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, ColumnSpec, Entry, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::Text;
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ListRow;
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::pickers::Select;
use craft::ui::table::Table;
use egui::Ui;
use pdfcraft_engine::EditError;
use pdfcraft_engine::sheet_sets::{
    Doubt, DrawingSet, NumberSource, Pairing, PairingRow, RowFlag, SetFile, SetsJob, SetsOptions, SetsOutcome, SheetStatus, read_set, same_files,
};

use super::job_count::JobCount;
use super::overlay_ui::COLOURS;
use crate::notices::{self, ProgressKey, ProgressNotice};
use crate::{PdfCraftApp, RightPanel};

/// File names listed before the rest are only counted.
const NAMED_FILES: usize = 3;

/// The two sets, the older first.
type Sets = [Arc<DrawingSet>; 2];

/// What a finished job brings: the sets read, or the comparison made.
pub(crate) enum Finished {
    Read(Result<Sets, EditError>, SetsOptions),
    Compared(Result<SetsOutcome, EditError>),
}

/// The running job.
pub(crate) struct SetsRun {
    progress: Arc<JobCount>,
    comparing: bool,
    /// Whether the new set is being read, after the old one.
    reading_new: Arc<AtomicBool>,
}

/// A file picked for a set. A path is read on the job's thread, since a set can be a hundred large files.
#[derive(Clone)]
pub enum Source {
    #[cfg(not(target_arch = "wasm32"))]
    Path(PathBuf),
    Contents(String, Arc<Vec<u8>>),
}

impl Source {
    fn name(&self) -> String {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Path(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Self::Contents(name, _) => name.clone(),
        }
    }
}

/// A list of `entries` with its label in view; what was picked.
pub(super) fn labelled<T: Value + 'static>(ui: &mut Ui, label: &'static str, value: Bind<'_, T>, entries: &[Entry<T>], enabled: bool) -> Option<T> {
    let mut value = Some(value);
    let field = Field::new(label).show(ui, |ui, _| Select::new(label, value.take()?, entries).enabled(enabled).show(ui).value().cloned());
    field.inner.flatten()
}

/// How the overlays are drawn, as the first dialog asks it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    /// Lined up from the top left corner at the size drawn, and not by the sheets' edges.
    as_drawn: bool,
    /// An entry of [`COLOURS`].
    colours: usize,
}

/// The first dialog: the files of each set. A press on a Choose button is left in `asked` for [`pass`], which asks for
/// the files and puts them in `files`.
pub(crate) struct ChooseSets {
    id: DialogId,
    files: [Vec<Source>; 2],
    choices: Choices,
    asked: Option<usize>,
}

/// The names of `files` in a line.
fn listed(files: &[Source]) -> String {
    if files.is_empty() {
        return tl!("No files chosen").to_owned();
    }
    let names = files.iter().take(NAMED_FILES).map(Source::name).collect::<Vec<_>>().join(", ");
    match files.len().saturating_sub(NAMED_FILES) {
        0 => names,
        more => crate::i18n::fmt(tl!("{names} and {n} more"), &[("names", &names), ("n", &more.to_string())]),
    }
}

impl StackDialog for ChooseSets {
    type Result = (Choices, [Vec<Source>; 2]);

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some("overlay-sets")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Self::Result>> {
        let asked = Cell::new(None);
        let files = &self.files;
        let ready = files.iter().all(|f| !f.is_empty());
        let shown = FormDialog::new(tl!("Compare Drawing Sets"), Bind::bound(&mut self.choices))
            .ok_label(tl!("Read Sheets"))
            .ok_enabled(ready)
            .ok_reason(tl!("Choose the files of both sets first"))
            .show(ui, |ui, _, choices| {
                Text::new(tl!(
                    "Sheets are matched by the drawing number in their title block. You can correct the matches before anything is compared."
                ))
                .show(ui);
                let sets = [(tl!("Old set:"), tl!("Choose old set…")), (tl!("New set:"), tl!("Choose new set…"))];
                for (at, ((title, button), files)) in sets.into_iter().zip(files).enumerate() {
                    Row::new().show(ui, |ui, _| {
                        Text::new(title).show(ui);
                        if Button::new(button).show(ui).clicked() {
                            asked.set(Some(at));
                        }
                    });
                    Text::new(listed(files)).show(ui);
                }
                let places = [
                    Entry::new(false, tl!("The sheet edges (same drawing, any sheet size)")),
                    Entry::new(true, tl!("The top left corner, at the size drawn")),
                ];
                labelled(ui, tl!("Line up by:"), Bind::bound(&mut choices.as_drawn), &places, true);
                let colours: Vec<Entry<usize>> = COLOURS.iter().enumerate().map(|(i, (_, name, ..))| Entry::new(i, tl!(name))).collect();
                labelled(ui, tl!("Colours:"), Bind::bound(&mut choices.colours), &colours, true);
                true
            });
        self.asked = asked.get();
        match (shown.accepted, shown.closed) {
            (Some(choices), _) => Some(DialogResult::Ok((choices, std::mem::take(&mut self.files)))),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }
}

/// A row by its sheets, which stay when the rows are sorted again.
type RowKey = (Option<usize>, Option<usize>);

fn key(row: &PairingRow) -> RowKey {
    (row.old, row.new)
}

/// The second dialog: every pair and every sheet without one, to correct before the sets are compared.
pub(crate) struct CheckPairs {
    id: DialogId,
    sets: Sets,
    options: SetsOptions,
    pairing: Pairing,
    selection: Selection<RowKey>,
}

/// A sheet by its number, file and page.
fn sheet_name(set: &DrawingSet, at: usize) -> String {
    let Some((file, page)) = set.place(at) else { return String::new() };
    let place = crate::i18n::fmt(tl!("{file}, page {n}"), &[("file", file), ("n", &page.to_string())]);
    let number = set.sheets.get(at).and_then(|s| s.number.as_ref());
    match number.map(|n| (&n.number, &n.revision)) {
        Some((number, Some(revision))) => format!("{number} ({revision}) - {place}"),
        Some((number, None)) => format!("{number} - {place}"),
        None => place,
    }
}

/// Where a sheet's number was read.
fn source_name(source: NumberSource) -> &'static str {
    match source {
        NumberSource::TitleBlock => tl!("Title block"),
        NumberSource::PageLabel => tl!("Page label"),
        NumberSource::Bookmark => tl!("Bookmark"),
        NumberSource::FileName => tl!("File name"),
    }
}

/// Where the numbers of a row's sheets were read: once when both were read in the same place.
fn sources(sets: &Sets, row: &PairingRow) -> String {
    let of = |set: &DrawingSet, i: Option<usize>| i.and_then(|i| set.sheets.get(i)?.number.as_ref()).map(|n| source_name(n.source));
    match (of(&sets[0], row.old), of(&sets[1], row.new)) {
        (Some(old), Some(new)) if old != new => format!("{old} / {new}"),
        (Some(one), _) | (None, Some(one)) => one.to_owned(),
        (None, None) => tl!("Not found").to_owned(),
    }
}

/// Why a number may be wrong.
fn why(doubt: &Doubt) -> String {
    let with = |text: &'static str, other: &str| crate::i18n::fmt(text, &[("number", other)]);
    match doubt {
        Doubt::Unfinished => tl!("looks like only part of a number").to_owned(),
        Doubt::Weak => tl!("may be a level, revision or project number").to_owned(),
        Doubt::Apart => tl!("may be the number of another box").to_owned(),
        Doubt::Named(NumberSource::FileName, other) => with(tl!("the file name says {number}"), other),
        Doubt::Named(NumberSource::Bookmark, other) => with(tl!("the bookmark says {number}"), other),
        Doubt::Named(_, other) => with(tl!("the page label says {number}"), other),
        Doubt::Rival(other) => with(tl!("the title block gives {number} too"), other),
    }
}

/// What a row's last column says.
fn remark(sets: &Sets, pairing: &Pairing, at: usize, row: &PairingRow) -> String {
    let doubt = || {
        let of = |set: &DrawingSet, i: Option<usize>| set.sheets.get(i?)?.number.as_ref()?.doubt.as_ref().map(why);
        let why = of(&sets[0], row.old).or_else(|| of(&sets[1], row.new)).unwrap_or_default();
        crate::i18n::fmt(tl!("Check: {why}"), &[("why", &why)])
    };
    let kin = |set: &DrawingSet| {
        let number = &set.sheets.get(pairing.kin(at)?)?.number.as_ref()?.number;
        Some(crate::i18n::fmt(tl!("May be {number} with another revision"), &[("number", number)]))
    };
    let said = match (row.include, pairing.flag(at), key(row)) {
        (false, ..) => tl!("Left out"),
        (_, Some(RowFlag::SameNumber), _) => tl!("More than one sheet has this number: choose its match"),
        (_, Some(RowFlag::NoNumber), _) => tl!("No drawing number found: choose its match"),
        (_, Some(RowFlag::Doubtful), _) => return doubt(),
        (_, None, (Some(_), None)) => return kin(&sets[1]).unwrap_or_else(|| tl!("Only in the old set").to_owned()),
        (_, None, (None, _)) => return kin(&sets[0]).unwrap_or_else(|| tl!("Only in the new set").to_owned()),
        _ if pairing.differs(row) => tl!("Matched by you: the numbers differ"),
        _ if row.settled.is_some() => tl!("Confirmed by you"),
        _ => tl!("Will be compared"),
    };
    said.to_owned()
}

/// The rows' places in the order the list shows them: those that need a person first. They stay there once settled, so
/// that a row doesn't jump away from under the hand.
fn shown_order(pairing: &Pairing) -> Vec<usize> {
    let mut order: Vec<usize> = (0..pairing.rows().len()).collect();
    order.sort_by_key(|at| pairing.rows().get(*at).is_none_or(|row| pairing.flagged(row).is_none()));
    order
}

/// Gives the sheets of row `at` the partner chosen in the list of set `side` (0 the older), or none. What row to
/// select then.
fn choose(pairing: &mut Pairing, at: usize, side: usize, sheet: Option<usize>) -> Option<RowKey> {
    let row = pairing.rows().get(at).copied()?;
    let (old, new) = if side == 0 { (sheet, row.new) } else { (row.old, sheet) };
    let done = match (old, new) {
        (Some(old), Some(new)) => pairing.pair(old, new),
        _ => pairing.part(at),
    };
    done.then_some((old, new))
}

/// The rows as the list shows them, each with its name.
struct Rows<'a>(&'a [(usize, PairingRow)], &'a [String]);

impl DisplayOrder<RowKey> for Rows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> RowKey {
        self.0.get(at).map(|(_, row)| key(row)).unwrap_or_default()
    }

    fn index_of(&self, wanted: &RowKey) -> Option<usize> {
        self.0.iter().position(|(_, row)| key(row) == *wanted)
    }

    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        self.1.get(at).map(|name| std::borrow::Cow::Borrowed(name.as_str()))
    }
}

impl ItemSource<RowKey> for Rows<'_> {}

const OLD: ColumnKey = ColumnKey::new("old");
const NEW: ColumnKey = ColumnKey::new("new");
const SOURCE: ColumnKey = ColumnKey::new("source");
const REMARK: ColumnKey = ColumnKey::new("remark");

impl CheckPairs {
    fn new(sets: Sets, options: SetsOptions) -> Self {
        let pairing = Pairing::of(&sets[0].numbers(), &sets[1].numbers());
        let first = shown_order(&pairing).first().copied().unwrap_or(0);
        let selection = pairing.rows().get(first).map(|r| Selection::single(key(r))).unwrap_or_default();
        Self { id: dialog_id("overlay-sets-pairs"), sets, options, pairing, selection }
    }
}

impl StackDialog for CheckPairs {
    type Result = SetsJob;

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some("overlay-sets-pairs")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<SetsJob>> {
        let Self { sets, pairing, selection, options, .. } = self;
        let sets = &*sets;
        let any = pairing.rows().iter().any(|r| r.include);
        let shown = FormDialog::new(tl!("Check the Matches"), Bind::bound(pairing))
            .ok_label(tl!("Compare"))
            .ok_enabled(any)
            .ok_reason(tl!("Every sheet is left out"))
            .shaped(|dialog| dialog.roomy(true).resizable(true).overlay(|overlay| overlay.size(egui::vec2(1160.0, 720.0))))
            .show(ui, |ui, _, pairing| {
                body(ui, sets, pairing, selection);
                true
            });
        match (shown.accepted, shown.closed) {
            (Some(pairing), _) => {
                let [old, new] = sets.clone();
                Some(DialogResult::Ok(SetsJob { old, new, pairing, options: *options }))
            }
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }
}

/// How the sheets pair, in a sentence, and the files that could not be opened.
fn overview(ui: &mut Ui, sets: &Sets, pairing: &Pairing) {
    let rows = pairing.rows();
    let count = |of: &dyn Fn(usize, &PairingRow) -> bool| rows.iter().enumerate().filter(|(i, r)| of(*i, r)).count().to_string();
    let said = crate::i18n::fmt(
        tl!("Matched: {pairs}. Only in the old set: {old}. Only in the new set: {new}. To check: {check}."),
        &[
            ("pairs", &count(&|_, r| r.old.is_some() && r.new.is_some())),
            ("old", &count(&|i, r| r.new.is_none() && pairing.flag(i).is_none())),
            ("new", &count(&|i, r| r.old.is_none() && pairing.flag(i).is_none())),
            ("check", &count(&|i, _| pairing.flag(i).is_some())),
        ],
    );
    Text::new(said).show(ui);
    if (0..rows.len()).any(|i| pairing.flag(i).is_some()) {
        Text::new(tl!("The lines to check come first. They are not compared until you match or confirm them.")).show(ui);
    }
    let same = same_files(&sets[0], &sets[1]);
    if let Some(first) = same.first() {
        let text = tl!("Warning: {name} is the same file in both sets. Check that you chose the right files.");
        Text::new(crate::i18n::fmt(text, &[("name", first)])).show(ui);
    }
    let unread: Vec<String> = sets.iter().flat_map(|s| &s.unreadable).map(|(name, why)| format!("{name} ({why})")).collect();
    if !unread.is_empty() {
        let mut names = unread.iter().take(NAMED_FILES).cloned().collect::<Vec<_>>().join(", ");
        if let Some(more) = unread.len().checked_sub(NAMED_FILES).filter(|n| *n > 0) {
            names = crate::i18n::fmt(tl!("{names} and {n} more"), &[("names", &names), ("n", &more.to_string())]);
        }
        Text::new(crate::i18n::fmt(tl!("Couldn't open: {names}. Their sheets are missing here."), &[("names", &names)])).show(ui);
    }
}

fn body(ui: &mut Ui, sets: &Sets, pairing: &mut Pairing, selection: &mut Selection<RowKey>) {
    overview(ui, sets, pairing);
    let chosen = selection.items.first().and_then(|k| pairing.rows().iter().position(|r| key(r) == *k));
    let row = chosen.and_then(|at| pairing.rows().get(at)).copied().unwrap_or(PairingRow { old: None, new: None, include: true, settled: None });
    // The row's two sheets, each a list to choose another from; a sheet on its own is only given a partner.
    let mut changed = None;
    let lists = [(tl!("Old sheet:"), row.old, row.new), (tl!("New sheet:"), row.new, row.old)];
    for (side, ((label, held, other), set)) in lists.into_iter().zip(sets).enumerate() {
        let mut entries = vec![Entry::new(None, tl!("None"))];
        entries.extend((0..set.sheets.len()).map(|i| Entry::new(Some(i), sheet_name(set, i))));
        let pick = labelled(ui, label, Bind::given(held), &entries, other.is_some());
        if let Some(sheet) = pick.filter(|s| *s != held) {
            changed = Some((side, sheet));
        }
    }
    let mut include = row.include;
    if Checkbox::new(Bind::bound(&mut include)).label(tl!("Include in the comparison")).enabled(chosen.is_some()).show(ui).value().is_some()
        && let Some(at) = chosen
    {
        pairing.set_included(at, include);
    }
    // Only a row that needs a person has something to confirm.
    if let Some(at) = chosen.filter(|_| pairing.flagged(&row).is_some()) {
        let label = if row.old.is_some() && row.new.is_some() { tl!("These are the same sheet") } else { tl!("This sheet has no match") };
        let mut settled = row.settled.is_some();
        if Checkbox::new(Bind::bound(&mut settled)).label(label).show(ui).value().is_some() {
            pairing.confirm(at, settled);
        }
    }
    let doubtful = (0..pairing.rows().len())
        .filter(|i| pairing.flag(*i) == Some(RowFlag::Doubtful) && pairing.rows().get(*i).is_some_and(|r| r.old.is_some() && r.new.is_some()))
        .count();
    if doubtful > 1 && Button::new(tl!("Confirm all doubtful matches")).show(ui).clicked() {
        pairing.confirm_all();
    }
    if let (Some((side, sheet)), Some(at)) = (changed, chosen)
        && let Some(next) = choose(pairing, at, side, sheet)
    {
        *selection = Selection::single(next);
    }
    let rows: Vec<(usize, PairingRow)> = shown_order(pairing).into_iter().filter_map(|at| Some((at, *pairing.rows().get(at)?))).collect();
    let name = |set: &DrawingSet, i: Option<usize>| i.map_or_else(|| tl!("None").to_owned(), |i| sheet_name(set, i));
    let [old, new] = sets;
    let names: Vec<String> = rows.iter().map(|(_, r)| if r.old.is_some() { name(old, r.old) } else { name(new, r.new) }).collect();
    Stack::new().fill_width().show(ui, |ui, _| {
        let columns = vec![
            ColumnSpec::new(OLD, tl!("Old sheet"), ColumnWidth::fill(1.0)).resizable(),
            ColumnSpec::new(NEW, tl!("New sheet"), ColumnWidth::fill(1.0)).resizable(),
            ColumnSpec::new(SOURCE, tl!("Number read from"), ColumnWidth::fill(0.6)).resizable(),
            ColumnSpec::new(REMARK, tl!("Note"), ColumnWidth::fill(1.4)).resizable(),
        ];
        Table::<RowKey>::new(tl!("Sheets"), columns)
            .select(SelectMode::Single)
            .selection(Bind::bound(selection))
            .sizing(Sizing::FillWidth)
            .max_rows(12)
            .striped(true)
            .show_items(ui, &Rows(&rows, &names), &mut |_, icx| {
                let Some((at, row)) = rows.get(icx.at) else { return ListRow::new("") };
                ListRow::new(name(old, row.old))
                    .cells(icx.cells())
                    .state(icx.row.clone())
                    .cell(NEW, name(new, row.new))
                    .cell(SOURCE, sources(sets, row))
                    .cell(REMARK, remark(sets, pairing, *at, row))
            });
    });
}

/// Opens the first dialog, unless sets are being read or compared.
pub(crate) fn open(app: &mut PdfCraftApp) {
    if app.sets_run.is_some() {
        app.notify_tr("Drawing sets are already being compared");
        return;
    }
    crate::dialogs::host::open(
        app,
        ChooseSets { id: dialog_id("overlay-sets"), files: Default::default(), choices: Choices::default(), asked: None },
    );
}

/// Once per frame: asks for the files a press in the first dialog wants, and takes both dialogs' answers.
pub(crate) fn pass(app: &mut PdfCraftApp) {
    if let Some(side) = app.dialogs.get_mut::<ChooseSets>().and_then(|d| d.asked.take()) {
        let title = if side == 0 { tl!("Choose the PDFs of the old set") } else { tl!("Choose the PDFs of the new set") };
        let request = PickRequest::open_many(if side == 0 { "sets.old" } else { "sets.new" }).title(title).filter("PDF", &["pdf"]);
        app.pick_file(request, None, move |app, _, picked| {
            let files: Vec<Source> = match picked {
                #[cfg(not(target_arch = "wasm32"))]
                Picked::Paths(paths) => paths.into_iter().map(Source::Path).collect(),
                Picked::Contents(files) => files.into_iter().map(|(name, bytes)| Source::Contents(name, Arc::new(bytes))).collect(),
                _ => Vec::new(),
            };
            if let Some(held) = app.dialogs.get_mut::<ChooseSets>().and_then(|d| d.files.get_mut(side))
                && !files.is_empty()
            {
                *held = files;
            }
        });
    }
    if let Some(DialogResult::Ok((choices, files))) = app.dialogs.take::<ChooseSets>() {
        let mut options = SetsOptions { fit: !choices.as_drawn, ..SetsOptions::default() };
        if let Some((.., old, new)) = COLOURS.get(choices.colours) {
            (options.old_colour, options.new_colour) = (*old, *new);
        }
        let new_one = Arc::new(AtomicBool::new(false));
        let turn = new_one.clone();
        start(app, false, new_one, move |going| Finished::Read(read(files, &turn, going), options));
    }
    if let Some(DialogResult::Ok(job)) = app.dialogs.take::<CheckPairs>() {
        start(app, true, Arc::default(), move |going| Finished::Compared(job.run(going)));
    }
}

/// Reads both sets, one after the other on one progress count.
fn read(files: [Vec<Source>; 2], reading_new: &AtomicBool, going: &mut dyn FnMut(usize, usize) -> bool) -> Result<Sets, EditError> {
    let [old, new] = files;
    let old = read_one(old, going)?;
    reading_new.store(true, Ordering::Release);
    let new = read_one(new, going)?;
    Ok([Arc::new(old), Arc::new(new)])
}

fn read_one(files: Vec<Source>, going: &mut dyn FnMut(usize, usize) -> bool) -> Result<DrawingSet, EditError> {
    #[cfg(not(target_arch = "wasm32"))]
    let mut unreadable: Vec<(String, String)> = Vec::new();
    let mut held = Vec::with_capacity(files.len());
    for file in files {
        if !going(0, 0) {
            return Err(EditError::Cancelled);
        }
        let name = file.name();
        match file {
            Source::Contents(_, bytes) => held.push(SetFile { name, bytes, password: None }),
            #[cfg(not(target_arch = "wasm32"))]
            Source::Path(path) => match std::fs::read(&path) {
                Ok(bytes) => held.push(SetFile { name, bytes: Arc::new(bytes), password: None }),
                Err(e) => unreadable.push((name, e.to_string())),
            },
        }
    }
    let set = read_set(held, going)?;
    #[cfg(not(target_arch = "wasm32"))]
    let set = DrawingSet { unreadable: set.unreadable.into_iter().chain(unreadable).collect(), ..set };
    Ok(set)
}

/// Runs `work` on the job queue, showing its progress.
fn start(
    app: &mut PdfCraftApp,
    comparing: bool,
    reading_new: Arc<AtomicBool>,
    work: impl FnOnce(&mut dyn FnMut(usize, usize) -> bool) -> Finished + Send + 'static,
) {
    let progress = Arc::new(JobCount::default());
    let (count, wake) = (progress.clone(), app.wake.clone());
    app.sets_jobs.submit((), Default::default(), move |_| {
        let ran = pdfcraft_engine::guard(|| {
            work(&mut |done, total| {
                if count.read() != (done, total) {
                    count.set(done, total);
                    wake.wake();
                }
                !count.cancelled()
            })
        });
        ran.unwrap_or_else(|message| Finished::Compared(Err(EditError::Invalid(message))))
    });
    app.sets_run = Some(SetsRun { progress, comparing, reading_new });
    post_progress(app);
}

/// Stops the running job; nothing is made.
pub(crate) fn cancel(app: &mut PdfCraftApp) {
    if let Some(run) = &app.sets_run {
        run.progress.cancel();
        post_progress(app);
    }
}

fn post_progress(app: &mut PdfCraftApp) {
    let Some(run) = &app.sets_run else { return };
    let (done, total) = run.progress.read();
    let cancelling = run.progress.cancelled();
    let label = if cancelling {
        tl!("Cancelling…").to_owned()
    } else if total == 0 {
        if run.reading_new.load(Ordering::Acquire) { tl!("Opening the new set…") } else { tl!("Opening the old set…") }.to_owned()
    } else {
        let (d, t) = (done.saturating_add(1).min(total).to_string(), total.to_string());
        let text = match (run.comparing, run.reading_new.load(Ordering::Acquire)) {
            (true, _) => tl!("Comparing sheet {d} of {t}…"),
            (false, false) => tl!("Reading sheet {d} of {t} of the old set…"),
            (false, true) => tl!("Reading sheet {d} of {t} of the new set…"),
        };
        crate::i18n::fmt(text, &[("d", &d), ("t", &t)])
    };
    let fraction = if total == 0 { 0.0 } else { done.min(total) as f32 / total as f32 };
    notices::set_progress(app, ProgressKey::DrawingSets, ProgressNotice { label, fraction, cancellable: !cancelling });
}

/// Moves the progress card, and takes a finished job's result: the sets go to the second dialog, the comparison opens.
pub(crate) fn poll(app: &mut PdfCraftApp) {
    let Some(run) = &app.sets_run else { return };
    let progress = run.progress.clone();
    #[cfg(target_arch = "wasm32")]
    app.sets_jobs.run_inline(1);
    let Some(finished) = app.sets_jobs.try_recv() else {
        if progress.take_change().is_some() {
            post_progress(app);
        }
        return;
    };
    notices::end_progress(app, ProgressKey::DrawingSets);
    app.sets_run = None;
    match finished.result {
        // Cancelled when the work was already done: still cancelled.
        _ if progress.cancelled() => app.notify_tr("Comparing the drawing sets was cancelled"),
        Finished::Read(Ok(sets), options) if sets.iter().any(|s| !s.sheets.is_empty()) => {
            crate::dialogs::host::open(app, CheckPairs::new(sets, options));
        }
        Finished::Read(Ok(sets), _) => {
            let why = sets.iter().flat_map(|s| &s.unreadable).next().map(|(name, why)| format!("{name}: {why}")).unwrap_or_default();
            app.notify_error(crate::i18n::fmt(tl!("No sheets could be read. {why}"), &[("why", &why)]));
        }
        Finished::Compared(Ok(out)) => land(app, &out),
        Finished::Read(Err(e), _) | Finished::Compared(Err(e)) => app.notify_error(e.to_string()),
    }
}

/// Opens the result at its summary, with its bookmarks listed beside it.
fn land(app: &mut PdfCraftApp, out: &SetsOutcome) {
    if let Err(e) = app.open_new_document(tl!("Drawing set comparison.pdf"), out.bytes.clone()) {
        return app.notify_error(e);
    }
    app.set_right(Some(RightPanel::Bookmarks));
    let count = |status: SheetStatus| out.count(status).to_string();
    let mut said = crate::i18n::fmt(
        tl!("Changed: {changed}. Unchanged: {same}. Added: {added}. Removed: {removed}. Not compared: {not}. Left out: {out}."),
        &[
            ("changed", &count(SheetStatus::Changed)),
            ("same", &count(SheetStatus::Unchanged)),
            ("added", &count(SheetStatus::Added)),
            ("removed", &count(SheetStatus::Removed)),
            ("not", &count(SheetStatus::NotCompared)),
            ("out", &count(SheetStatus::LeftOut)),
        ],
    );
    let different = out.sheets.iter().filter(|s| s.different).count();
    if different > 0 {
        said.push(' ');
        said.push_str(&crate::i18n::fmt(tl!("Check first: {count} may be different drawings."), &[("count", &different.to_string())]));
    }
    app.notify(said);
}
