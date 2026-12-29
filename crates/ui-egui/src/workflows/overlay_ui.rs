//! Overlay pages: choose any two pages, of one open file or of two, see them laid on each other, then open a new
//! document that draws each in a colour of its own, on a layer of its own. The preview is the document that OK makes,
//! so it never shows something else. Lining up by points takes two clicks on each page, made with the Measure tools so
//! they snap to its lines.

use std::sync::Arc;

use craft::host::queue::{JobQueue, Priority, QueueOptions};
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, Show as _, ShowContainer as _};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ThumbAspect;
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::text::NumberField;
use egui::{Rect, Ui, pos2, vec2};
use pdfcraft_engine::overlay::{OverlayOptions, Placement};
use pdfcraft_engine::{DocId, Rgb};
use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest, RequestKind};

use super::sets_ui::labelled;
use crate::measure_ui::Tool;
use crate::{PdfCraftApp, QuickTool, RightPanel};

const DIALOG_KEY: &str = "overlay";
/// The dialog's size: wide, so that a landscape sheet is legible in the preview.
const DIALOG_SIZE: egui::Vec2 = vec2(1000.0, 780.0);
/// The preview's largest height, and the part of the window's height it may take.
const PREVIEW_HEIGHT: (f32, f32) = (460.0, 0.45);

/// The colour pairs offered: the older revision's, the newer one's.
pub(super) const COLOURS: [(&str, &str, Rgb, Rgb); 4] = [
    ("red_blue", "Old in red, new in blue", [0.88, 0.11, 0.14], [0.0, 0.42, 0.9]),
    ("red_green", "Old in red, new in green", [0.88, 0.11, 0.14], [0.0, 0.55, 0.25]),
    ("magenta_cyan", "Old in magenta, new in cyan", [0.85, 0.0, 0.55], [0.0, 0.6, 0.75]),
    ("orange_blue", "Old in orange, new in blue", [0.85, 0.42, 0.0], [0.0, 0.3, 0.75]),
];

/// Two points on one page of a drawing, in display points.
type Pair = (usize, [[f64; 2]; 2]);

/// Two drawings being lined up by matching points.
pub(crate) struct Aligning {
    old: DocId,
    new: DocId,
    /// The page of the older drawing to show when its points are asked for.
    old_page: usize,
    options: OverlayOptions,
    /// The points picked on the newer drawing; the older one's follow.
    picked: Option<Pair>,
}

/// A page of an open file, counted from 0.
type PageOf = (DocId, usize);

/// How the two pages are lined up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Align {
    #[default]
    Edges,
    AsDrawn,
    Points,
}

/// What the dialog asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    old: PageOf,
    new: PageOf,
    /// Every page of the two files, in order, and not only the two chosen.
    every: bool,
    align: Align,
    /// An entry of [`COLOURS`].
    colours: usize,
}

impl Default for Choice {
    fn default() -> Self {
        Self { old: (DocId(0), 0), new: (DocId(0), 0), every: false, align: Align::default(), colours: 0 }
    }
}

impl Choice {
    fn options(&self) -> OverlayOptions {
        let mut options = OverlayOptions { fit: self.align == Align::Edges, ..OverlayOptions::default() };
        if !self.every_page() {
            options.pages = vec![(self.old.1, self.new.1)];
        }
        if let Some((.., old, new)) = COLOURS.get(self.colours) {
            (options.old_colour, options.new_colour) = (*old, *new);
        }
        options
    }

    /// "Every page" lays page n on page n, which in a single file is each page on itself.
    fn every_page(&self) -> bool {
        self.every && self.old.0 != self.new.0
    }
}

/// An open file: its name and how many pages it has.
struct Open {
    id: DocId,
    name: String,
    pages: usize,
}

/// What the preview shows.
#[derive(Default)]
enum Preview {
    #[default]
    Waiting,
    Ready(egui::TextureHandle),
    Failed(String),
}

type Rendered = Result<egui::ColorImage, String>;

pub(crate) struct OverlayDialog {
    files: Vec<Open>,
    choice: Choice,
    /// What the preview is of, and which one it is: a picture that arrives for an earlier one is dropped.
    shown: Option<Choice>,
    serial: u64,
    /// The overlay the preview is a picture of, and its page's size in points.
    made: Option<(Arc<Vec<u8>>, egui::Vec2)>,
    /// The room for the picture, in pixels, as last shown, and as the picture was made for. Drawn at any other size, a
    /// thin line would lose its colour, which is what the preview is for.
    room: egui::Vec2,
    drawn_for: egui::Vec2,
    preview: Preview,
    renders: JobQueue<u64, Rendered>,
}

/// The file and page lists of one side.
fn side(ui: &mut Ui, label: &'static str, page_label: &'static str, files: &[Open], held: &mut PageOf) {
    let entries: Vec<Entry<u64>> = files.iter().map(|f| Entry::new(f.id.0, f.name.clone())).collect();
    Row::new().show(ui, |ui, _| {
        if let Some(id) = labelled(ui, label, Bind::given(held.0.0), &entries, true).filter(|id| *id != held.0.0) {
            held.0 = DocId(id);
        }
        let count = files.iter().find(|f| f.id == held.0).map_or(1, |f| f.pages.max(1));
        held.1 = held.1.min(count - 1);
        Field::new(page_label).show(ui, |ui, _| {
            Row::new().show(ui, |ui, _| {
                let page = NumberField::new(page_label, Bind::given(Some((held.1 + 1) as f64))).range(1.0..=count as f64).step(1.0).show(ui);
                if let Some(n) = page.edit.events.landed().cloned().flatten() {
                    held.1 = (n.round().max(1.0) as usize).min(count) - 1;
                }
                Text::new(crate::i18n::fmt(tl!("of {pages}"), &[("pages", &count.to_string())])).shade(Shade::Muted).show(ui);
            });
        });
    });
}

/// Shows the preview; the room it has, in pixels.
fn show_preview(ui: &mut Ui, preview: &Preview, room: &mut egui::Vec2) {
    let height = PREVIEW_HEIGHT.0.min(ui.ctx().content_rect().height() * PREVIEW_HEIGHT.1);
    Stack::new().fill_width().show(ui, |ui, _| {
        let width = ui.available_width();
        *room = (vec2(width, height) * ui.ctx().pixels_per_point()).floor();
        let aspect = ThumbAspect::from_ratio(width / height.max(1.0));
        let note = match preview {
            Preview::Ready(_) => None,
            Preview::Waiting => Some(tl!("Preparing the preview…").to_owned()),
            Preview::Failed(why) => Some(why.clone()),
        };
        let mut picture = Picture::painter(tl!("Preview of the overlay"), aspect, |cx, rect| {
            let Preview::Ready(texture) = preview else { return };
            // A pixel of the picture to a pixel of the screen, unless the room has just shrunk.
            let size = texture.size_vec2() / cx.painter.ctx().pixels_per_point();
            let k = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0)).min(1.0);
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            cx.painter.image(texture.id(), Rect::from_center_size(rect.center(), vec2(size.x * k, size.y * k)), whole, egui::Color32::WHITE);
        })
        .extent(PictureSize::Fill);
        if let Some(note) = note {
            picture = picture.placeholder(note);
        }
        picture.show(ui);
    });
}

impl StackDialog for OverlayDialog {
    type Result = Choice;

    fn id(&self) -> DialogId {
        dialog_id(DIALOG_KEY)
    }

    fn key(&self) -> Option<&str> {
        Some(DIALOG_KEY)
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Choice>> {
        let Self { files, choice, preview, room, .. } = self;
        let same = choice.old == choice.new;
        let shown = FormDialog::new(tl!("Overlay Pages"), Bind::bound(choice))
            .ok_label(tl!("Overlay"))
            .ok_enabled(!same)
            .ok_reason(tl!("Choose two different pages"))
            .shaped(|dialog| dialog.roomy(true).resizable(true).overlay(|overlay| overlay.size(DIALOG_SIZE)))
            .show(ui, |ui, _, choice| {
                side(ui, tl!("Old file:"), tl!("Old page:"), files, &mut choice.old);
                side(ui, tl!("New file:"), tl!("New page:"), files, &mut choice.new);
                Row::new().show(ui, |ui, _| {
                    if Button::new(tl!("Swap old and new")).show(ui).clicked() {
                        std::mem::swap(&mut choice.old, &mut choice.new);
                    }
                    if choice.old.0 != choice.new.0 {
                        let pages = [Entry::new(false, tl!("Only these two pages")), Entry::new(true, tl!("Every page, in order"))];
                        labelled(ui, tl!("Pages:"), Bind::bound(&mut choice.every), &pages, true);
                    }
                });
                let align = [
                    Entry::new(Align::Edges, tl!("The sheet edges (same drawing, any sheet size)")),
                    Entry::new(Align::AsDrawn, tl!("The top left corner, at the size drawn")),
                    Entry::new(Align::Points, tl!("Two points I click on each drawing")),
                ];
                let colours: Vec<Entry<usize>> = COLOURS.iter().enumerate().map(|(i, (_, name, ..))| Entry::new(i, tl!(name))).collect();
                Row::new().show(ui, |ui, _| {
                    labelled(ui, tl!("Line up by:"), Bind::bound(&mut choice.align), &align, true);
                    labelled(ui, tl!("Colours:"), Bind::bound(&mut choice.colours), &colours, true);
                });
                show_preview(ui, preview, room);
                let note = if choice.align == Align::Points {
                    tl!("The preview is not lined up yet: you click the points after choosing Overlay.")
                } else {
                    tl!("Lines on both pages turn dark; what stays coloured has changed. Each page is a layer you can hide.")
                };
                Text::new(note).shade(Shade::Muted).show(ui);
                true
            });
        match (shown.accepted, shown.closed) {
            (Some(choice), _) => Some(DialogResult::Ok(choice)),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }
}

/// The two pages to offer first: the two selected; else the page in hand over the one another open file shows; else
/// that page and its neighbour.
fn first_pages(app: &PdfCraftApp, page: Option<usize>) -> Option<(PageOf, PageOf)> {
    let (at, id) = app.active_ids()?;
    let view = app.views.get(at)?;
    let mut picked = view.selected.items.clone();
    picked.sort_unstable();
    if let [old, new] = picked[..]
        && page.is_none_or(|p| picked.contains(&p))
    {
        return Some(((id, old), (id, new)));
    }
    let new = page.or_else(|| view.target_pages().last().copied()).unwrap_or_else(|| view.current());
    let others = || app.views.iter().filter(|v| v.id != id);
    if let Some(other) = others().find(|v| Some(v.id) == app.compare_old).or_else(|| others().next()) {
        return Some(((other.id, other.current()), (id, new)));
    }
    Some(match new.checked_sub(1) {
        Some(before) => ((id, before), (id, new)),
        None => ((id, 0), (id, usize::from(view.page_count() > 1))),
    })
}

/// Opens the Overlay Pages dialog, for `page` of the active file if one was pointed at.
pub(crate) fn open_dialog(app: &mut PdfCraftApp, page: Option<usize>) {
    let Some((old, new)) = first_pages(app, page) else { return };
    let files =
        app.views.iter().filter_map(|v| app.session.get(v.id)).map(|d| Open { id: d.id, name: d.name.clone(), pages: d.info.pages.len() }).collect();
    let options = QueueOptions { lanes: 1, name: "overlay-preview", ..QueueOptions::default() };
    let renders = JobQueue::new(app.host.jobs_shared().clone(), app.wake.clone(), options);
    let choice = Choice { old, new, ..Choice::default() };
    let (room, preview) = (egui::Vec2::ZERO, Preview::default());
    crate::dialogs::host::open(app, OverlayDialog { files, choice, shown: None, serial: 0, made: None, room, drawn_for: room, preview, renders });
}

/// Once per frame: keeps the dialog's preview up to date, and takes its answer and the points clicked while drawings
/// are being lined up.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    if let Some(dialog) = app.dialogs.get_mut::<OverlayDialog>() {
        update_preview(dialog, &app.session, ctx);
    }
    if let Some(DialogResult::Ok(choice)) = app.dialogs.take::<OverlayDialog>() {
        answered(app, &choice);
    }
    if app.aligning.is_some() {
        align(app, ctx);
    }
}

fn update_preview(dialog: &mut OverlayDialog, session: &pdfcraft_engine::Session, ctx: &egui::Context) {
    if dialog.shown.as_ref() != Some(&dialog.choice) {
        let choice = dialog.choice.clone();
        let options = OverlayOptions { pages: vec![(choice.old.1, choice.new.1)], ..choice.options() };
        dialog.made = None;
        dialog.drawn_for = egui::Vec2::ZERO;
        dialog.preview = match session.overlay(choice.old.0, choice.new.0, &options) {
            Ok(bytes) => {
                let page = session.get(choice.old.0).and_then(|d| d.info.pages.get(choice.old.1));
                dialog.made = page.map(|p| (bytes, vec2(p.width.max(1.0), p.height.max(1.0))));
                Preview::Waiting
            }
            Err(e) => Preview::Failed(e.to_string()),
        };
        dialog.shown = Some(choice);
    }
    if let Some((bytes, page)) = dialog.made.as_ref().filter(|_| dialog.room != dialog.drawn_for && dialog.room.min_elem() >= 1.0) {
        let (bytes, scale) = (bytes.clone(), (dialog.room / *page).min_elem());
        dialog.serial = dialog.serial.wrapping_add(1);
        dialog.renders.reprioritize(|_, _| None);
        dialog.renders.submit(dialog.serial, Priority::VISIBLE, move |_| render(bytes, scale));
        dialog.drawn_for = dialog.room;
    }
    #[cfg(target_arch = "wasm32")]
    dialog.renders.run_inline(1);
    while let Some(done) = dialog.renders.try_recv() {
        // A picture of an earlier choice is dropped: `made` is only kept with the choice it is of.
        if done.key == dialog.serial && dialog.drawn_for != egui::Vec2::ZERO {
            dialog.preview = match done.result {
                Ok(image) => Preview::Ready(ctx.load_texture("overlay-preview", image, egui::TextureOptions::LINEAR)),
                Err(why) => Preview::Failed(why),
            };
            ctx.request_repaint();
        }
    }
}

/// The only page of the overlay in `bytes`, at `scale` pixels a point.
fn render(bytes: Arc<Vec<u8>>, scale: f32) -> Rendered {
    pdfcraft_engine::guard(|| {
        let request = RenderRequest { page: 0, kind: RequestKind::Pixels, tile: None, scale, tag: 0, preview: false };
        let page = PageRenderer::new(bytes, RenderConfig::default()).render(request);
        match page.error {
            Some(why) => Err(why),
            None => Ok(crate::canvas::texture_image([page.width as usize, page.height as usize], page.rgba)),
        }
    })
    .unwrap_or_else(Err)
}

fn answered(app: &mut PdfCraftApp, choice: &Choice) {
    let ((old, old_page), (new, new_page)) = (choice.old, choice.new);
    if old != new {
        app.compare_old = Some(old);
    }
    let options = choice.options();
    if choice.align == Align::Points {
        app.aligning = Some(Aligning { old, new, old_page, options, picked: None });
        ask_points(app, new, new_page, tl!("Click two points on the new drawing that are also on the old one, such as grid crossings."));
    } else {
        finish(app, old, new, &options);
    }
}

/// Show `page` of `id` with the point-picking tool in hand.
fn ask_points(app: &mut PdfCraftApp, id: DocId, page: usize, message: &str) {
    let Some(at) = app.views.iter().position(|v| v.id == id) else { return };
    app.active = Some(at);
    app.views[at].go_to_page(page);
    app.views[at].session.measure.cancel();
    app.views[at].session.measure.aligned = None;
    app.quick_tool = QuickTool::Measure(Tool::Align);
    app.notify(message);
}

/// Moves lining up on once the drawing in front has its two points. Another tool, or a closed file, ends it.
fn align(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some(state) = app.aligning.as_ref() else { return };
    let (old, new, old_page) = (state.old, state.new, state.old_page);
    let first = state.picked.is_none();
    let wanted = if first { new } else { old };
    let at = app.views.iter().position(|v| v.id == wanted);
    let open = app.views.iter().any(|v| v.id == old);
    let Some(at) = at.filter(|_| open && app.quick_tool == QuickTool::Measure(Tool::Align)) else {
        app.aligning = None;
        return;
    };
    let Some(points) = app.views[at].session.measure.aligned.take() else { return };
    ctx.request_repaint();
    if first {
        if let Some(state) = app.aligning.as_mut() {
            state.picked = Some(points);
        }
        ask_points(app, old, old_page, tl!("Now click the same two points on the old drawing, in the same order."));
        return;
    }
    let Some(Aligning { mut options, picked: Some(picked), .. }) = app.aligning.take() else { return };
    app.quick_tool = QuickTool::Select;
    match Placement::from_points(&[(picked.1[0], points.1[0]), (picked.1[1], points.1[1])]) {
        Ok(placement) => {
            options.placement = placement;
            if !options.pages.is_empty() {
                // The pages clicked are the ones to lay on each other, whichever were showing before.
                options.pages = vec![(points.0, picked.0)];
            }
            finish(app, old, new, &options);
        }
        Err(e) => app.notify_error(e.to_string()),
    }
}

/// Make the overlay and open it, with its two layers listed beside it.
fn finish(app: &mut PdfCraftApp, old: DocId, new: DocId, options: &OverlayOptions) {
    let name = app.session.get(new).map(|d| d.name.trim_end_matches(".pdf").to_owned()).unwrap_or_default();
    let name = crate::i18n::fmt(tl!("{name} overlay.pdf"), &[("name", &name)]);
    match app.session.overlay(old, new, options) {
        Ok(bytes) => match app.open_new_document(&name, bytes) {
            Ok(()) => app.set_right(Some(RightPanel::Layers)),
            Err(e) => app.notify_error(e),
        },
        Err(e) => app.notify_error(e.to_string()),
    }
}
