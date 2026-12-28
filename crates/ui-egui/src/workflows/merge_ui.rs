//! Merge marked-up copies: choose the open files and PDFs on disk that are copies of the drawing in front, see whose
//! comments each has, and bring them in as one undo step. What the window says comes from the merge itself, run on a
//! throwaway copy of the drawing in the background ([`pdfcraft_engine::merge`]) each time a choice changes; Merge then
//! puts that result in the drawing.

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::Arc;

use craft::host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use craft::host::{PickRequest, Picked, Wake};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::{Checkbox, Swatch, SwatchShape};
use craft::ui::contract::{Bind, LeastWidth, Props as _, Scroll, Show as _, ShowContainer as _, clicked};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Spinner, Text};
use craft::ui::form::FieldGroup;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;
use egui::Ui;
use pdfcraft_engine::merge::{
    CopyOutcome, CopyReport, CopySource, Entry, MAX_BYTES, MAX_COPIES, MarkupCopy, MergeJob, MergeReady, MergeReport, MergeRequest, Person,
    PersonColour, TOO_LARGE,
};
use pdfcraft_engine::{DocId, SourceProblem};

use crate::PdfCraftApp;
use crate::i18n::{current, fmt, trn};

/// How many comments the window lists one by one.
const LISTED: usize = 50;
/// How tall the lists get before they scroll, in points.
const LIST_ROOM: f32 = 360.0;

/// What a person ticks for one copy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tick {
    merge: bool,
    even_if_different: bool,
}

/// The window's choices, in step with its copies.
#[derive(Clone, Debug, Default, PartialEq)]
struct Choices {
    copies: Vec<Tick>,
    colours: bool,
}

/// A copy the window offers.
struct Offered {
    name: String,
    source: Source,
    /// What the last preview with it said of it. It stays while the next is made, so that what is
    /// ticked beside it doesn't go away under the keyboard.
    report: Option<CopyReport>,
}

#[derive(Clone)]
enum Source {
    Ready(CopySource),
    /// Not read yet: the first run that needs it reads it.
    #[cfg(not(target_arch = "wasm32"))]
    Path(PathBuf),
}

/// What a run in the background gives back.
struct Prepared {
    merge: Result<MergeReady, String>,
    /// The files it read, by their place among the window's copies.
    read: Vec<(usize, CopySource)>,
}

/// The window, owned by the dialog host.
pub(crate) struct MergeDialog {
    doc: DocId,
    generation: u64,
    offered: Vec<Offered>,
    choices: Choices,
    /// The choices the running or finished preview is for.
    asked: Option<Choices>,
    queue: JobQueue<u64, Prepared>,
    serial: u64,
    /// The preview for `asked`, once it is there; its copies are the ticked ones, in order.
    shown: Option<Result<MergeReady, String>>,
    add_files: bool,
    merge: bool,
    /// What was merged: the window then only says so.
    done: Option<MergeReport>,
}

impl MergeDialog {
    /// The preview for the choices as they are now, once it is ready.
    fn preview(&self) -> Option<&Result<MergeReady, String>> {
        self.shown.as_ref().filter(|_| self.asked.as_ref() == Some(&self.choices))
    }

    fn offer(&mut self, name: String, source: Source, merge: bool) {
        self.offered.push(Offered { name, source, report: None });
        self.choices.copies.push(Tick { merge, even_if_different: false });
    }

    /// Take the preview that finished. Whether another has to be made, as a choice changed since.
    fn wants_preview(&mut self) -> bool {
        while let Some(finished) = self.queue.try_recv() {
            for (at, source) in finished.result.read {
                if let Some(o) = self.offered.get_mut(at) {
                    o.source = Source::Ready(source);
                }
            }
            if finished.key == self.serial {
                if let (Ok(ready), Some(asked)) = (&finished.result.merge, &self.asked) {
                    let ticked = self.offered.iter_mut().zip(&asked.copies).filter(|(_, tick)| tick.merge);
                    for ((o, _), report) in ticked.zip(&ready.report.copies) {
                        o.report = Some(report.clone());
                    }
                }
                self.shown = Some(finished.result.merge);
            }
        }
        self.asked.as_ref() != Some(&self.choices)
    }

    /// Start a preview for the choices as they are now with `job`, the drawing as it is now, dropping the one running.
    fn start(&mut self, job: Result<MergeJob, String>, host: Arc<craft::host::Host>, wake: Wake) {
        self.queue.reprioritize(|_, _| None);
        self.serial = self.serial.saturating_add(1);
        self.asked = Some(self.choices.clone());
        self.shown = None;
        let job = match job {
            Ok(job) => job,
            Err(why) => {
                self.shown = Some(Err(why));
                return;
            }
        };
        let wanted: Vec<(usize, String, Source, bool)> = self
            .offered
            .iter()
            .zip(&self.choices.copies)
            .enumerate()
            .filter(|(_, (_, tick))| tick.merge)
            .map(|(at, (o, tick))| (at, o.name.clone(), o.source.clone(), tick.even_if_different))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let colours = self.choices.colours;
        #[cfg(target_arch = "wasm32")]
        drop(host);
        self.queue.submit(self.serial, Priority::VISIBLE, move |cancel: &Cancel| {
            let mut read = Vec::new();
            let mut size = 0usize;
            let mut copies = Vec::with_capacity(wanted.len());
            for (at, name, source, even_if_different) in wanted {
                let (source, fresh) = match source {
                    Source::Ready(source) => (source, false),
                    #[cfg(not(target_arch = "wasm32"))]
                    Source::Path(path) => {
                        if cancel.is_cancelled() || size > MAX_BYTES {
                            break;
                        }
                        let source = match host.files().read(&path) {
                            Ok(bytes) => CopySource::File { bytes: Arc::new(bytes), password: None },
                            Err(e) => CopySource::Unread(e.to_string()),
                        };
                        (source, true)
                    }
                };
                if fresh {
                    read.push((at, source.clone()));
                }
                if let CopySource::File { bytes, .. } = &source {
                    size = size.saturating_add(bytes.len());
                }
                copies.push(MarkupCopy { name, source, even_if_different });
            }
            if size > MAX_BYTES {
                // Not kept, so that unticking some leaves room for the others.
                return Prepared { merge: Err(TOO_LARGE.to_owned()), read: Vec::new() };
            }
            let merge = job.with(MergeRequest { copies, colours }).run(|_, _| !cancel.is_cancelled()).map_err(|e| e.to_string());
            wake.wake();
            Prepared { merge, read }
        });
    }
}

fn who(name: &str) -> String {
    if name.is_empty() { tl!("No name").to_string() } else { name.to_owned() }
}

/// "Ana: 3 comments, 1 of them a reply or status", for each person.
fn people(people: &[Person]) -> Vec<String> {
    let line = |p: &Person| {
        let count = trn(current(), p.markups as u64, "{n} comment", "{n} comments");
        let line = fmt(tl!("{who}: {count}"), &[("who", &who(&p.name)), ("count", &count)]);
        if p.replies == 0 {
            return line;
        }
        let replies = trn(current(), p.replies as u64, "{n} is a reply or status", "{n} are replies or statuses");
        format!("{line} ({replies})")
    };
    people.iter().map(line).collect()
}

/// How a copy's pages differ from the drawing's; empty when they don't.
fn differences(c: &CopyReport) -> String {
    let mut out = Vec::new();
    if c.survey.pages != c.survey.own_pages {
        out.push(fmt(
            tl!("Number of pages: {theirs} in this copy, {own} in the drawing."),
            &[("theirs", &c.survey.pages.to_string()), ("own", &c.survey.own_pages.to_string())],
        ));
    }
    if !c.survey.sizes_differ.is_empty() {
        out.push(fmt(tl!("Pages of another size: {pages}."), &[("pages", &numbers(&c.survey.sizes_differ))]));
    }
    out.join(" ")
}

/// "1, 4, 7", the first ten.
fn numbers(pages: &[usize]) -> String {
    let mut out: Vec<String> = pages.iter().take(10).map(|p| p.saturating_add(1).to_string()).collect();
    if pages.len() > out.len() {
        out.push("…".into());
    }
    out.join(", ")
}

/// What may be wrong with a copy that is merged all the same.
fn doubts(c: &CopyReport) -> Vec<String> {
    let mut out = Vec::new();
    if c.survey.damaged {
        out.push(tl!("This copy is damaged. Comments may be missing from it.").to_string());
    }
    if !c.doubts.moved.is_empty() {
        let pages = numbers(&c.doubts.moved);
        out.push(fmt(
            tl!("The pages of this copy look reordered. Its comments may land on the wrong page. Pages that show another page of the drawing: {pages}."),
            &[("pages", &pages)],
        ));
    }
    if !c.doubts.other.is_empty() {
        let pages = numbers(&c.doubts.other);
        out.push(fmt(
            tl!("This may be a copy of another drawing, or of another version. Pages whose text is not the drawing's: {pages}."),
            &[("pages", &pages)],
        ));
    }
    out
}

/// The totals, one line each; only those there is something to say about.
fn totals(r: &MergeReport, done: bool) -> Vec<String> {
    let lang = current();
    let n = |v: usize| v as u64;
    let mut out = Vec::new();
    out.push(match (r.added, done) {
        (0, true) => tl!("Nothing was added.").to_string(),
        (0, false) => tl!("There is nothing new to add.").to_string(),
        (a, true) => trn(lang, n(a), "{n} comment was added.", "{n} comments were added."),
        (a, false) => trn(lang, n(a), "{n} comment will be added.", "{n} comments will be added."),
    });
    if r.edited > 0 {
        out.push(trn(
            lang,
            n(r.edited),
            "{n} of them is a changed version of a comment the drawing has: both are kept.",
            "{n} of them are changed versions of comments the drawing has: both are kept.",
        ));
    }
    if r.duplicates > 0 {
        out.push(trn(lang, n(r.duplicates), "{n} is already there and is skipped.", "{n} are already there and are skipped."));
    }
    if r.refused > 0 {
        out.push(trn(lang, n(r.refused), "{n} can't be brought in:", "{n} can't be brought in:"));
    }
    out
}

/// What a person should look at after a merge.
fn cautions(r: &MergeReport) -> Vec<String> {
    let lang = current();
    [
        (r.off_page, "{n} comment lies outside its page.", "{n} comments lie outside their page."),
        (r.hidden, "{n} comment is on a layer that is hidden.", "{n} comments are on layers that are hidden."),
        (r.actions_dropped, "{n} comment came without the action it had.", "{n} comments came without the actions they had."),
        (r.ungrouped, "{n} measurement is not in its measurement group.", "{n} measurements are not in their measurement groups."),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, one, many)| trn(lang, count as u64, one, many))
    .collect()
}

/// "Page 2, Ana: move this wall (review.pdf)", and why it could not come.
fn listed(e: &Entry) -> String {
    let text = if e.text.is_empty() { tl!("(no text)").to_string() } else { e.text.clone() };
    let line = fmt(
        tl!("Page {page}, {who}: {text} ({copy})"),
        &[("page", &e.page.saturating_add(1).to_string()), ("who", &who(&e.author)), ("text", &text), ("copy", &e.copy)],
    );
    // The reason is the engine's own sentence, in English.
    if e.why.is_empty() { line } else { format!("{line} — {}", e.why) }
}

fn caption(ui: &mut Ui, text: String) {
    Text::new(text).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
}

fn notice(ui: &mut Ui, tone: Tone, text: String) {
    Notice::new(tone, text).layout(NoticeLayout::Inline).show(ui);
}

/// Who has which colour.
fn colours(ui: &mut Ui, people: &[PersonColour]) {
    for p in people {
        Row::new().show(ui, |ui, _| {
            let name = who(&p.name);
            let label = fmt(tl!("Colour of {who}"), &[("who", &name)]);
            Swatch::new(label, crate::tools::comments::colours::to_srgba(p.colour)).shape(SwatchShape::Round).cell().show(ui);
            let kept = trn(current(), p.kept as u64, "{n} keeps its own colour", "{n} keep their own colour");
            Text::new(if p.kept > 0 { format!("{name} ({kept})") } else { name }).show(ui);
        });
    }
}

/// One copy: its tick, whose comments it has, and what stands in the way.
fn copy(ui: &mut Ui, name: &str, tick: &mut Tick, report: Option<&CopyReport>) {
    Stack::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut tick.merge)).label(name.to_owned()).show(ui);
        let Some(report) = report.filter(|_| tick.merge) else { return };
        if let CopyOutcome::Unusable(why) = &report.outcome {
            notice(ui, Tone::Bad, fmt(tl!("This copy can't be merged: {why}"), &[("why", why)]));
            if *why == SourceProblem::Password.to_string() {
                caption(ui, tl!("Open it first, then choose it here.").to_string());
            }
            return;
        }
        let people = people(&report.people);
        caption(ui, if people.is_empty() { tl!("No comments").to_string() } else { people.join("; ") });
        for line in doubts(report) {
            notice(ui, Tone::Warn, line);
        }
        if report.survey.differs() {
            notice(ui, Tone::Warn, differences(report));
            // One control says both, so that the list can't scroll one of them out of sight.
            let label = if tick.even_if_different {
                tl!("Merge {name} all the same")
            } else {
                tl!("It will be left out unless you tick this: merge {name} all the same")
            };
            Checkbox::new(Bind::bound(&mut tick.even_if_different)).label(fmt(label, &[("name", name)])).show(ui);
        }
    });
}

/// The window's contents while choosing. Whether Merge can be pressed.
fn choosing(ui: &mut Ui, offered: &[Offered], choices: &mut Choices, add_files: &mut bool, preview: Option<&Result<MergeReady, String>>) -> bool {
    let report = preview.and_then(|p| p.as_ref().ok()).map(|r| &r.report);
    let any = choices.copies.iter().any(|t| t.merge);
    Text::new(tl!("Choose the marked-up copies of this drawing. Each comment goes to the page with the same number.").to_string()).show(ui);
    // As wide as the lines of text around it: a long file name wraps, and the window stays as it is.
    Stack::new().width(LeastWidth::Line).scroll(Scroll::vertical()).room_height(LIST_ROOM).show(ui, |ui, _| {
        FieldGroup::new(tl!("Marked-up copies")).show(ui, |ui, _| {
            if offered.is_empty() {
                caption(ui, tl!("Open the copies first, or add their files here.").to_string());
            }
            for (o, tick) in offered.iter().zip(&mut choices.copies) {
                copy(ui, &o.name, tick, o.report.as_ref());
            }
        });
    });
    if clicked(&Button::new(tl!("Add files…").to_string()).enabled(offered.len() < MAX_COPIES).show(ui)) {
        *add_files = true;
    }
    Checkbox::new(Bind::bound(&mut choices.colours)).label(tl!("A colour for each person").to_string()).show(ui);
    caption(ui, tl!("Only what is merged now changes colour. Comments the drawing has already keep theirs.").to_string());
    match preview {
        Some(Err(why)) => notice(ui, Tone::Bad, why.clone()),
        Some(Ok(ready)) => {
            colours(ui, &ready.report.colours);
            said(ui, &ready.report, false);
        }
        None if any => {
            Row::new().show(ui, |ui, _| {
                Spinner::new().show(ui);
                Text::new(tl!("Reading the copies…").to_string()).show(ui);
            });
        }
        None => {}
    }
    report.is_some_and(|r| r.added > 0)
}

/// What a merge does or did, with the comments it can't bring in and why.
fn said(ui: &mut Ui, report: &MergeReport, done: bool) {
    for line in totals(report, done) {
        Text::new(line).show(ui);
    }
    entries(ui, &report.refused_list, report.refused);
    for line in cautions(report) {
        notice(ui, Tone::Warn, line);
    }
    if report.breaks_signature {
        let line = if done {
            tl!("The merge made the drawing's signature invalid. Undo brings it back.")
        } else {
            tl!(
                "This drawing is signed or certified, and what the copies bring is more than its signature allows. To keep the signature, choose Cancel."
            )
        };
        notice(ui, Tone::Bad, line.to_string());
    }
}

fn entries(ui: &mut Ui, list: &[Entry], all: usize) {
    for e in list.iter().take(LISTED) {
        caption(ui, listed(e));
    }
    let left = all.saturating_sub(list.len().min(LISTED));
    if left > 0 {
        caption(ui, trn(current(), left as u64, "and {n} more", "and {n} more"));
    }
}

/// The window's contents once the copies are merged.
fn merged(ui: &mut Ui, report: &MergeReport) {
    Stack::new().scroll(Scroll::vertical()).room_height(LIST_ROOM).show(ui, |ui, _| {
        said(ui, report, true);
        if !report.edited_list.is_empty() {
            FieldGroup::new(tl!("Changed in a copy")).show(ui, |ui, _| entries(ui, &report.edited_list, report.edited));
        }
        if !report.colours.is_empty() {
            FieldGroup::new(tl!("Colours")).show(ui, |ui, _| colours(ui, &report.colours));
        }
        for c in &report.copies {
            for line in doubts(c) {
                notice(ui, Tone::Warn, format!("{}: {line}", c.name));
            }
            let why = match &c.outcome {
                CopyOutcome::Merged => continue,
                CopyOutcome::HeldBack => differences(c),
                CopyOutcome::Unusable(why) => why.clone(),
            };
            notice(ui, Tone::Warn, fmt(tl!("{name} was not merged: {why}"), &[("name", &c.name), ("why", &why)]));
        }
    });
}

impl StackDialog for MergeDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        dialog_id("merge-markups")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let title = tl!("Merge Marked-up Copies").to_string();
        let Self { offered, choices, asked, shown, add_files, merge, done, .. } = self;
        if let Some(report) = done {
            let close = FooterButton::new(tl!("Close").to_string(), DialogRole::Cancel);
            let form = FormDialog::new(title, Bind::bound(choices)).shaped(|d| d.roomy(true).buttons([close]));
            let out = form.show(ui, |ui, _, _| {
                merged(ui, report);
                true
            });
            return out.closed.map(|_| DialogResult::Cancel);
        }
        let ready = asked.as_ref() == Some(&*choices);
        let preview = shown.as_ref().filter(|_| ready);
        let can = preview.is_some_and(|p| p.as_ref().is_ok_and(|r| r.report.added > 0));
        let breaks = preview.is_some_and(|p| p.as_ref().is_ok_and(|r| r.report.breaks_signature));
        let out = FormDialog::new(title, Bind::bound(choices))
            .ok_label(tl!("Merge").to_string())
            .ok_enabled(can)
            .ok_reason(tl!("Choose a copy with comments this drawing doesn't have").to_string())
            .accept_stays_open(true)
            // Beside the button, where it is seen however long the list above is.
            .footer_extra(move |ui| {
                if breaks {
                    notice(ui, Tone::Bad, tl!("Merging makes the signature invalid.").to_string());
                }
            })
            .shaped(|d| d.roomy(true))
            .show(ui, |ui, _, choices| choosing(ui, offered, choices, add_files, preview));
        if out.picked == Some(0) && can {
            *merge = true;
        }
        out.closed.map(|_| DialogResult::Cancel)
    }
}

/// Opens the window for the drawing in front, offering the other open files.
pub(crate) fn open_dialog(app: &mut PdfCraftApp, ctx: &egui::Context) {
    // What's typed in a form field is part of the document (#166).
    if !app.commit_form_typing(ctx) {
        return;
    }
    let Some((_, doc)) = app.active_ids() else { return };
    let Some(generation) = app.session.get(doc).map(pdfcraft_engine::Document::edit_generation) else { return };
    let queue =
        JobQueue::new(app.host.jobs_shared().clone(), app.wake.clone(), QueueOptions { lanes: 1, name: "merge-markups", ..QueueOptions::default() });
    let mut dialog = MergeDialog {
        doc,
        generation,
        offered: Vec::new(),
        choices: Choices::default(),
        asked: None,
        queue,
        serial: 0,
        shown: None,
        add_files: false,
        merge: false,
        done: None,
    };
    for view in app.views.iter().filter(|v| v.id != doc).take(MAX_COPIES) {
        if let Ok(copy) = app.session.markup_copy(view.id) {
            dialog.offer(copy.name, Source::Ready(copy.source), false);
        }
    }
    crate::dialogs::host::open(app, dialog);
}

/// Once per frame: keeps the window's preview up to date, asks for files, and merges.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some(dialog) = app.dialogs.get::<MergeDialog>() else { return };
    let (doc, generation, done) = (dialog.doc, dialog.generation, dialog.done.is_some());
    // The window belongs to the drawing as it was when it opened.
    let belongs = app.active_ids().map(|(_, id)| id) == Some(doc);
    if !belongs || (!done && app.session.get(doc).is_none_or(|d| d.edit_generation() != generation)) {
        app.dialogs.cancel::<MergeDialog>(ctx);
        return;
    }
    if done {
        return;
    }
    let Some(dialog) = app.dialogs.get_mut::<MergeDialog>() else { return };
    if dialog.wants_preview() {
        let job = app.session.merge_job(doc, MergeRequest::default()).map_err(|e| e.to_string());
        dialog.start(job, app.host.clone(), app.wake.clone());
    }
    if std::mem::take(&mut dialog.add_files) {
        ask_for_files(app);
        return;
    }
    if !std::mem::take(&mut dialog.merge) || dialog.preview().is_none() {
        return;
    }
    let Some(Ok(ready)) = dialog.shown.take() else { return };
    match app.session.apply_merge(doc, ready) {
        Ok(report) => {
            if let Some(d) = app.session.get(doc) {
                for v in app.views.iter_mut().filter(|v| v.id == doc) {
                    v.document_changed(ctx, &d.info);
                }
            }
            if let Some(dialog) = app.dialogs.get_mut::<MergeDialog>() {
                dialog.done = Some(report);
            }
        }
        Err(e) => {
            app.dialogs.cancel::<MergeDialog>(ctx);
            app.notify_error(e.to_string());
        }
    }
}

fn ask_for_files(app: &mut PdfCraftApp) {
    let request = PickRequest::open_many("comment.merge").title(tl!("Marked-up copies")).filter("PDF", &["pdf"]);
    app.pick_file(request, None, |app, _, picked| {
        let Some(dialog) = app.dialogs.get_mut::<MergeDialog>() else { return };
        let files: Vec<(String, Source)> = match picked {
            #[cfg(not(target_arch = "wasm32"))]
            Picked::Paths(paths) => paths.into_iter().map(|p| (crate::files::name_of(&p), Source::Path(p))).collect(),
            Picked::Contents(files) => {
                files.into_iter().map(|(name, bytes)| (name, Source::Ready(CopySource::File { bytes: Arc::new(bytes), password: None }))).collect()
            }
            _ => Vec::new(),
        };
        let room = MAX_COPIES.saturating_sub(dialog.offered.len());
        let left = files.len().saturating_sub(room);
        for (name, source) in files.into_iter().take(room) {
            dialog.offer(name, source, true);
        }
        if left > 0 {
            app.notify_fmt("At most {n} copies can be merged at once", &[("n", &MAX_COPIES.to_string())]);
        }
    });
}
