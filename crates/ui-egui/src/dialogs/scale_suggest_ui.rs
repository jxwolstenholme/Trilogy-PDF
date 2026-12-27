//! Suggest scales: what each page's title block says its drawing scale is, to look over and tick. Pages are read on the
//! host's job queue; nothing in the document changes until the person sets the ticked ones, as one step.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use craft::behavior::overlay::MinWidth;
use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource};
use craft::host::Wake;
use craft::host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{
    Bind, CollectionEvent, ColumnSpec, Politeness, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, SpaceAction,
    ToggleColumn,
};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Spinner, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Row;
use craft::ui::list::{CellStatus, ListRow, RowInk, ToggleCell, ToggleState};
use craft::ui::notices::Notice;
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::table::Table;
use craft::ui::text::TextField;
use egui::Ui;
use pdfcraft_engine::scale_suggest::{self, Message, PageScale, Reason, Suggestion, ratio_text};
use pdfcraft_engine::{DocId, export::ExportSource};

use crate::PdfCraftApp;

const USE: ColumnKey = ColumnKey::new("use");
const PAGE: ColumnKey = ColumnKey::new("page");
const SCALE: ColumnKey = ColumnKey::new("scale");
const NOW: ColumnKey = ColumnKey::new("now");
const FROM: ColumnKey = ColumnKey::new("from");
/// Wide enough for a reason to be read beside its page.
const MIN_WIDTH: f32 = 680.0;
/// Rows shown before the list scrolls.
const ROWS_SHOWN: u16 = 10;

/// What the person chooses in the dialog.
#[derive(Clone, Default, PartialEq)]
struct Draft {
    /// The pages, as typed: "1-4, 7"; blank for all.
    pages: String,
    /// The ticks set or taken off by hand, by page (0-based).
    ticks: BTreeMap<usize, bool>,
    rescale: bool,
}

/// What the document already has.
#[derive(Default)]
struct Already {
    /// The scales set on each page, as they are worded.
    scales: Vec<Vec<String>>,
    /// The pages with a scale for a part of them.
    parts: BTreeSet<usize>,
    /// The pages with measurements.
    measured: BTreeSet<usize>,
}

impl Already {
    fn on(&self, page: usize) -> &[String] {
        self.scales.get(page).map(Vec::as_slice).unwrap_or_default()
    }

    fn in_part(&self, page: usize) -> bool {
        self.parts.contains(&page)
    }
}

type Read = Result<Vec<PageScale>, String>;

/// Suggest scales, owned by the dialog host. Its answer is the pages and the 1:N for each.
pub(crate) struct ScaleSuggestDialog {
    draft: Draft,
    doc: DocId,
    /// The edit generation everything below is of.
    generation: Option<u64>,
    /// How many pages the document has.
    count: usize,
    already: Already,
    found: BTreeMap<usize, Result<Suggestion, Reason>>,
    /// Why the pages could not be read, and the pages as they were typed.
    failed: Option<(String, String)>,
    queue: JobQueue<u64, Read>,
    /// The serial of the running read, and its pages; a result of any other is stale.
    serial: u64,
    reading: Option<Vec<usize>>,
    done: Arc<AtomicUsize>,
    wake: Wake,
}

/// What the person asked to set.
pub(crate) struct Chosen {
    doc: DocId,
    /// The edit generation the pages were read at.
    generation: Option<u64>,
    scales: Vec<(usize, f64)>,
    rescale: bool,
}

impl ScaleSuggestDialog {
    fn new(doc: DocId, queue: JobQueue<u64, Read>, wake: Wake) -> Self {
        ScaleSuggestDialog {
            draft: Draft::default(),
            doc,
            generation: None,
            count: 0,
            already: Already::default(),
            found: BTreeMap::new(),
            failed: None,
            queue,
            serial: 0,
            reading: None,
            done: Arc::default(),
            wake,
        }
    }

    /// The pages asked for.
    fn pages(&self) -> Result<Vec<usize>, String> {
        if self.draft.pages.trim().is_empty() {
            return Ok((0..self.count).collect());
        }
        craft::pages::parse_pages(&self.draft.pages, self.count).map_err(|e| e.to_string())
    }

    /// Reads the pages asked for that have not been read, away from the window, and takes what was read.
    fn update(&mut self, source: impl FnOnce() -> ExportSource) {
        while let Some(finished) = self.queue.try_recv() {
            if finished.key != self.serial || self.reading.take().is_none() {
                continue;
            }
            match finished.result {
                Ok(pages) => self.found.extend(pages.into_iter().map(|p| (p.page, p.finding))),
                Err(why) => self.failed = Some((self.draft.pages.clone(), why)),
            }
        }
        self.failed.take_if(|(pages, _)| *pages != self.draft.pages);
        let wanted: Vec<usize> = self.pages().unwrap_or_default().into_iter().filter(|p| !self.found.contains_key(p)).collect();
        if self.failed.is_some() || self.reading.as_ref().map_or(wanted.is_empty(), |now| *now == wanted) {
            return;
        }
        self.queue.reprioritize(|_, _| None);
        self.serial = self.serial.wrapping_add(1);
        self.reading = None;
        if wanted.is_empty() {
            return;
        }
        let (done, wake, source) = (Arc::new(AtomicUsize::new(0)), self.wake.clone(), source());
        self.done = done.clone();
        self.reading = Some(wanted.clone());
        self.queue.submit(self.serial, Priority::VISIBLE, move |cancel: &Cancel| {
            scale_suggest::suggest(source, &wanted, |n| {
                done.store(n, Ordering::Relaxed);
                wake.wake();
                !cancel.is_cancelled()
            })
        });
    }

    /// Forgets what was read, for a document that has changed.
    fn start_over(&mut self, generation: u64, count: usize, already: Already) {
        self.queue.reprioritize(|_, _| None);
        self.serial = self.serial.wrapping_add(1);
        (self.generation, self.count, self.already) = (Some(generation), count, already);
        (self.reading, self.failed) = (None, None);
        self.found.clear();
    }
}

/// One page of the list.
struct Line {
    page: usize,
    ratio: Option<f64>,
    /// Whether nothing speaks against it.
    certain: bool,
    ticked: bool,
    scale: String,
    now: String,
    from: String,
}

/// `message` in the language of the window.
fn said(message: &Message) -> String {
    let args: Vec<(&str, &str)> = message.args.iter().map(|(name, value)| (*name, value.as_str())).collect();
    crate::i18n::fmt(tl!(message.text), &args)
}

fn line(page: usize, finding: &Result<Suggestion, Reason>, already: &Already, ticks: &BTreeMap<usize, bool>) -> Line {
    let now = already.on(page);
    let (ratio, scale, mut from) = match finding {
        Ok(s) => {
            let mut from = vec![format!("\u{201c}{}\u{201d}", s.words)];
            from.extend(s.notes().iter().map(said));
            (Some(s.ratio), ratio_text(s.ratio), from.join("\n"))
        }
        Err(why) => (None, tl!("No suggestion").to_owned(), said(&why.message())),
    };
    let certain = finding.as_ref().is_ok_and(Suggestion::certain);
    // A page that has a scale is only changed when somebody says so, and a scale with a doubt only set then.
    let ticked = ratio.is_some() && ticks.get(&page).copied().unwrap_or(certain && now.is_empty());
    if ratio.is_some() && !now.is_empty() {
        from.push('\n');
        from.push_str(if already.in_part(page) {
            tl!("Ticking it sets this scale over the whole page, the part that has its own scale included.")
        } else {
            tl!("Ticking it replaces the scale that is set.")
        });
    }
    Line { page, ratio, certain, ticked, scale, now: if now.is_empty() { tl!("Not set").to_owned() } else { now.join(", ") }, from }
}

/// The lines as the table's rows, keyed by page.
struct Lines<'a>(&'a [Line]);

impl DisplayOrder<usize> for Lines<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> usize {
        self.0.get(at).map_or(usize::MAX, |l| l.page)
    }
}

impl ItemSource<usize> for Lines<'_> {
    fn toggled(&self, at: usize, column: &ColumnKey) -> bool {
        *column == USE && self.0.get(at).is_some_and(|l| l.ticked)
    }

    fn toggle_enabled(&self, at: usize, column: &ColumnKey) -> bool {
        *column == USE && self.0.get(at).is_some_and(|l| l.ratio.is_some())
    }
}

/// The table; the page whose tick was changed, and to what.
fn table(ui: &mut Ui, lines: &[Line]) -> Vec<(usize, bool)> {
    let columns = vec![
        ColumnSpec::toggle(USE, tl!("Use"), ToggleColumn::sweepable()),
        ColumnSpec::new(PAGE, tl!("Page"), ColumnWidth::Content),
        ColumnSpec::new(SCALE, tl!("Suggested"), ColumnWidth::Content),
        ColumnSpec::new(NOW, tl!("Set now"), ColumnWidth::Content),
        ColumnSpec::new(FROM, tl!("What the sheet says"), ColumnWidth::fill(1.0)),
    ];
    let source = Lines(lines);
    let out = Table::<usize>::new(tl!("Suggested scales"), columns)
        .select(SelectMode::None)
        .space(SpaceAction::ToggleCell)
        .max_rows(ROWS_SHOWN)
        .show_items(ui, &source, &mut |_, icx| {
            let Some(line) = lines.get(icx.at) else { return ListRow::new("") };
            let name = crate::i18n::fmt(tl!("Page {page}"), &[("page", &line.page.saturating_add(1).to_string())]);
            let row = ListRow::new(name).cells(icx.cells()).state(icx.row.clone()).cell(NOW, line.now.clone()).cell_lines(FROM, line.from.clone());
            let row = if line.ratio.is_some() && !line.certain {
                row.cell_status(SCALE, CellStatus::new(Tone::Warn, line.scale.clone()).tip(tl!("Check this one before you tick it.")))
            } else {
                row.cell(SCALE, line.scale.clone())
            };
            if line.ratio.is_some() {
                row.toggle(ToggleCell::check(USE, ToggleState::of(line.ticked), tl!("Set the scale of {row}")))
            } else {
                row.ink(RowInk::Muted)
            }
        });
    out.events.iter().filter_map(|e| if let CollectionEvent::Toggle(edit) = e { edit.landed() } else { None }).map(|c| (c.key, c.on)).collect()
}

impl StackDialog for ScaleSuggestDialog {
    type Result = Chosen;

    fn id(&self) -> DialogId {
        dialog_id("suggest-scales")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Chosen>> {
        let pages = self.pages();
        let shown: Vec<usize> = pages.as_ref().map(|p| p.iter().copied().filter(|p| self.found.contains_key(p)).collect()).unwrap_or_default();
        let ScaleSuggestDialog { draft, already, found, failed, reading, done, .. } = self;
        let lines_of = |ticks: &BTreeMap<usize, bool>| -> Vec<Line> {
            shown.iter().filter_map(|p| found.get(p).map(|finding| line(*p, finding, already, ticks))).collect()
        };
        let chosen = |ticks: &BTreeMap<usize, bool>| -> Vec<(usize, f64)> {
            lines_of(ticks).iter().filter(|l| l.ticked).filter_map(|l| l.ratio.map(|n| (l.page, n))).collect()
        };
        let count = chosen(&draft.ticks).len();
        let ok = match count {
            1 => tl!("Set 1 scale").to_owned(),
            n => crate::i18n::fmt(tl!("Set {n} scales"), &[("n", &n.to_string())]),
        };
        let out = FormDialog::new(tl!("Suggest Scales").to_owned(), Bind::bound(draft))
            .ok_label(ok)
            .ok_enabled(count > 0 && reading.is_none())
            .ok_reason(tl!("Tick the pages to set.").to_owned())
            .enter_confirms(false)
            .shaped(|d| d.roomy(true).resizable(true).overlay(|o| o.min_width(MinWidth::Points(MIN_WIDTH))))
            .show(ui, |ui, _, draft| {
                Field::new(tl!("Pages")).id_salt("suggest-scales-pages").show(ui, |ui, _| {
                    TextField::new(tl!("Pages"), Bind::bound(&mut draft.pages)).placeholder(tl!("All pages")).show(ui);
                });
                match (&pages, &*failed, &*reading) {
                    (Err(why), ..) | (_, Some((_, why)), _) => {
                        Notice::new(Tone::Bad, why.clone()).announce(Politeness::Polite).show(ui);
                    }
                    (_, _, Some(wanted)) => {
                        Row::new().show(ui, |ui, _| {
                            Spinner::new().show(ui);
                            let (n, all) = (done.load(Ordering::Relaxed).to_string(), wanted.len().to_string());
                            Text::new(crate::i18n::fmt(tl!("Reading title blocks… {n} of {all} pages"), &[("n", &n), ("all", &all)])).show(ui);
                        });
                    }
                    _ => {}
                }
                let lines = lines_of(&draft.ticks);
                if !lines.is_empty() {
                    draft.ticks.extend(table(ui, &lines));
                }
                Checkbox::new(Bind::bound(&mut draft.rescale)).label(tl!("Correct existing measurements too")).show(ui);
                let kept = chosen(&draft.ticks).iter().filter(|(page, _)| already.measured.contains(page)).count();
                if kept > 0 && !draft.rescale {
                    let kept = match kept {
                        1 => tl!("1 of the ticked pages has measurements. They keep their values unless you tick the box above.").to_owned(),
                        n => crate::i18n::fmt(
                            tl!("{n} of the ticked pages have measurements. They keep their values unless you tick the box above."),
                            &[("n", &n.to_string())],
                        ),
                    };
                    Text::new(kept).shade(Shade::Muted).show(ui);
                }
                Notice::new(
                    Tone::Warn,
                    tl!("These are read from the sheets and can be wrong. Check one printed dimension on each page before you rely on it."),
                )
                .show(ui);
                true
            });
        if out.accepted.is_some() {
            return Some(DialogResult::Ok(Chosen {
                doc: self.doc,
                generation: self.generation,
                scales: chosen(&self.draft.ticks),
                rescale: self.draft.rescale,
            }));
        }
        out.closed.map(|_| DialogResult::Cancel)
    }
}

impl PdfCraftApp {
    /// Opens Suggest scales for the active document, which starts reading its pages.
    pub(crate) fn open_scale_suggest(&mut self) {
        let Some((_, id)) = self.active_ids() else { return };
        if self.session.get(id).is_some_and(|doc| !doc.allows_copying()) {
            self.notify_error(tl!(scale_suggest::COPY_REFUSED));
            return;
        }
        let wake = self.wake.clone();
        let options = QueueOptions { lanes: 1, name: "suggest-scales", ..QueueOptions::default() };
        let queue = JobQueue::new(self.host.jobs_shared().clone(), wake.clone(), options);
        crate::dialogs::host::open(self, ScaleSuggestDialog::new(id, queue, wake));
    }

    /// Feeds the open dialog its document, and sets the scales it was answered with.
    pub(crate) fn scale_suggest_pass(&mut self, ctx: &egui::Context) {
        if let Some(DialogResult::Ok(chosen)) = self.dialogs.take::<ScaleSuggestDialog>() {
            self.set_suggested_scales(ctx, &chosen);
            return;
        }
        let units = self.units;
        let active = self.active_ids().map(|(_, id)| id);
        let Some(dialog) = self.dialogs.get_mut::<ScaleSuggestDialog>() else { return };
        let Some(doc) = active.filter(|id| *id == dialog.doc).and_then(|id| self.session.get(id)) else {
            self.dialogs.cancel::<ScaleSuggestDialog>(ctx);
            return;
        };
        if dialog.generation != Some(doc.edit_generation()) {
            let name = |page: usize, scale: Option<pdfcraft_engine::measure::Scale>| {
                scale.and_then(|s| crate::measure_ui::scale_name(doc, page, s, units)).unwrap_or_else(|| tl!("A scale that can't be read").to_owned())
            };
            let scales = scale_suggest::scales_set(doc).into_iter().enumerate();
            let mut parts = BTreeSet::new();
            let mut named = |page: usize, set: scale_suggest::ViewportScale| {
                let name = name(page, set.scale);
                if !set.part {
                    return name;
                }
                parts.insert(page);
                crate::i18n::fmt(tl!("{scale} on part of the page"), &[("scale", &name)])
            };
            let scales = scales.map(|(page, set)| set.into_iter().map(|s| named(page, s)).collect::<BTreeSet<_>>().into_iter().collect()).collect();
            let measured = doc.measurements().map(|l| l.measurements.iter().map(|m| m.page).collect()).unwrap_or_default();
            dialog.start_over(doc.edit_generation(), doc.info.pages.len(), Already { scales, parts, measured });
        }
        dialog.update(|| doc.export_source());
    }

    fn set_suggested_scales(&mut self, ctx: &egui::Context, chosen: &Chosen) {
        let Some((view, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        if id != chosen.doc || Some(doc.edit_generation()) != chosen.generation {
            self.notify_tr("The document changed while the scales were being looked over, so none were set. Read them again.");
            return;
        }
        match scale_suggest::scale_edit(doc, &chosen.scales, chosen.rescale) {
            Ok(edit) => {
                if self.apply_edit(ctx, edit) {
                    // The panel shows the new scale of the page in view.
                    self.views[view].session.measure.scale_changed();
                    let pages: Vec<usize> = chosen.scales.iter().map(|(page, _)| *page).collect();
                    let number = |page: &usize| page.saturating_add(1).to_string();
                    match pages.as_slice() {
                        [one] => self
                            .notify_fmt("Scale set on page {page}. Check one printed dimension on it before you measure.", &[("page", &number(one))]),
                        [a, b] => self.notify_fmt(
                            "Scale set on pages {a} and {b}. Check one printed dimension on each before you measure.",
                            &[("a", &number(a)), ("b", &number(b))],
                        ),
                        _ => self.notify_fmt(
                            "Scale set on pages {pages}. Check one printed dimension on each before you measure.",
                            &[("pages", &craft::pages::format_pages(&pages))],
                        ),
                    }
                }
            }
            Err(why) => self.notify_error(why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_read_before_a_change_are_not_set_after_it() {
        let ctx = egui::Context::default();
        let mut app = PdfCraftApp::for_unit_tests();
        app.set_option(&ctx, "language", "en").unwrap();
        let bytes = pdfcraft_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 1190.55 841.89] >>")
            .obj("<< /Type /Page /Parent 2 0 R >>")
            .obj("<< /Type /Page /Parent 2 0 R >>")
            .build();
        app.open_bytes(&ctx, "set.pdf", None, bytes).unwrap();
        let (_, id) = app.active_ids().unwrap();
        let chosen = |app: &PdfCraftApp| Chosen {
            doc: id,
            generation: app.session.get(id).map(pdfcraft_engine::Document::edit_generation),
            scales: vec![(0, 100.0)],
            rescale: false,
        };
        let set = |app: &PdfCraftApp| scale_suggest::scales_set(app.session.get(id).unwrap()).iter().filter(|p| !p.is_empty()).count();

        let before = chosen(&app);
        // The page that was first has gone: its scale would land on the next one.
        assert!(app.apply_edit(&ctx, pdfcraft_engine::Edit::DeletePages { pages: vec![0] }));
        app.set_suggested_scales(&ctx, &before);
        assert_eq!(set(&app), 0);
        let now = chosen(&app);
        app.set_suggested_scales(&ctx, &now);
        assert_eq!(set(&app), 1);
    }
}
