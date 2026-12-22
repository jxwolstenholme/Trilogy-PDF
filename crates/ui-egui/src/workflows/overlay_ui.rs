//! Overlay drawings: choose the older revision and how the two sheets line up, then open a new document that draws one
//! revision in each colour, on a layer of its own. Lining up by points takes two clicks on each drawing, made with the
//! Measure tools so they snap to its lines.

use craft::ui::dialog::{DialogResult, dialog_id};
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use pdfcraft_engine::overlay::{OverlayOptions, Placement};
use pdfcraft_engine::{DocId, Rgb};

use crate::measure_ui::Tool;
use crate::{PdfCraftApp, QuickTool, RightPanel};

const DIALOG_KEY: &str = "overlay";

/// The colour pairs offered: the older revision's, the newer one's.
const COLOURS: [(&str, &str, Rgb, Rgb); 4] = [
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
    options: OverlayOptions,
    /// The points picked on the newer drawing; the older one's follow.
    picked: Option<Pair>,
}

fn key(id: DocId) -> String {
    id.0.to_string()
}

/// Opens the Overlay Drawings dialog: the active file is the newer revision.
pub(crate) fn open_dialog(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some((_, new)) = app.active_ids() else { return };
    let others: Vec<(String, String)> =
        app.views.iter().filter(|v| v.id != new).filter_map(|v| app.session.get(v.id).map(|d| (key(d.id), d.name.clone()))).collect();
    let old = app.compare_old.map(key).filter(|k| others.iter().any(|(o, _)| o == k)).or_else(|| others.first().map(|(k, _)| k.clone()));
    let new_name = app.session.get(new).map(|d| d.name.clone()).unwrap_or_default();
    let fields = DialogFields::from_pairs([("old", old.unwrap_or_default())]);
    let dialog = HostedParamDialog::new(ctx, DIALOG_KEY, fields, move |fields: &mut DialogFields| {
        let chosen = fields.text("old").filter(|o| !o.is_empty()).map(str::to_owned);
        let picked = |field: &str, first: &str| Some(fields.text(field).filter(|v| !v.is_empty()).unwrap_or(first).to_owned());
        let options = others.iter().map(|(key, name)| (key.clone(), name.clone().into())).collect();
        let align = vec![
            ("fit".to_owned(), tl!("The sheet edges (same drawing, any sheet size)").into()),
            ("true".to_owned(), tl!("The top left corner, at the size drawn").into()),
            ("points".to_owned(), tl!("Two points I click on each drawing").into()),
        ];
        let pages = vec![
            ("all".to_owned(), tl!("Every page, in order").into()),
            ("shown".to_owned(), tl!("Only the page each file is showing").into()),
        ];
        let colours = COLOURS.iter().map(|(key, name, ..)| ((*key).to_owned(), tl!(name).into())).collect();
        let params = vec![
            Param::new("old", tl!("Old drawing:").to_string(), ParamKind::choice(options, chosen.clone())),
            Param::read_only_text("new", tl!("New drawing:").to_string(), new_name.clone()),
            Param::new("align", tl!("Line up by:").to_string(), ParamKind::choice(align, picked("align", "fit"))),
            Param::new("pages", tl!("Pages:").to_string(), ParamKind::choice(pages, picked("pages", "all"))),
            Param::new("colours", tl!("Colours:").to_string(), ParamKind::choice(colours, picked("colours", COLOURS[0].0))),
        ];
        ParamDialog::new(DIALOG_KEY, tl!("Overlay Drawings").to_string(), params)
            .ok_label(tl!("Overlay").into())
            .ok_enabled(chosen.is_some())
            .ok_reason(tl!("Open the older drawing first").into())
            .footer_note(tl!("Lines on both drawings turn dark; what stays coloured has changed. Each drawing is a layer you can hide.").to_string())
    });
    crate::dialogs::host::open(app, dialog);
}

/// Once per frame: takes the dialog's answer, and the points clicked while drawings are being lined up.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    if let Some(DialogResult::Ok(result)) = app.dialogs.take_by_id::<HostedParamDialog>(dialog_id(DIALOG_KEY)) {
        answered(app, &result.fields);
    }
    if app.aligning.is_some() {
        align(app, ctx);
    }
}

fn answered(app: &mut PdfCraftApp, fields: &DialogFields) {
    let Some((_, new)) = app.active_ids() else { return };
    let chosen = fields.text("old").unwrap_or_default();
    let Some(old) = app.views.iter().find(|v| key(v.id) == chosen).map(|v| v.id) else { return };
    app.compare_old = Some(old);
    let shown = |id: DocId| app.views.iter().find(|v| v.id == id).map_or(0, crate::DocView::current);
    let mut options = OverlayOptions::default();
    if fields.text("pages") == Some("shown") {
        options.pages = vec![(shown(old), shown(new))];
    }
    if let Some((.., a, b)) = fields.text("colours").and_then(|picked| COLOURS.iter().find(|(key, ..)| *key == picked)) {
        (options.old_colour, options.new_colour) = (*a, *b);
    }
    match fields.text("align") {
        Some("points") => {
            options.fit = false;
            app.aligning = Some(Aligning { old, new, options, picked: None });
            ask_points(app, new, tl!("Click two points on the new drawing that are also on the old one, such as grid crossings."));
        }
        align => {
            options.fit = align != Some("true");
            finish(app, old, new, &options);
        }
    }
}

/// Show `id` with the point-picking tool in hand.
fn ask_points(app: &mut PdfCraftApp, id: DocId, message: &str) {
    let Some(at) = app.views.iter().position(|v| v.id == id) else { return };
    app.active = Some(at);
    app.views[at].session.measure.cancel();
    app.views[at].session.measure.aligned = None;
    app.quick_tool = QuickTool::Measure(Tool::Align);
    app.notify(message);
}

/// Moves lining up on once the drawing in front has its two points. Another tool, or a closed file, ends it.
fn align(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some(state) = app.aligning.as_ref() else { return };
    let (old, new) = (state.old, state.new);
    let wanted = if state.picked.is_none() { new } else { old };
    let at = app.views.iter().position(|v| v.id == wanted);
    let open = app.views.iter().any(|v| v.id == old);
    let Some(at) = at.filter(|_| open && app.quick_tool == QuickTool::Measure(Tool::Align)) else {
        app.aligning = None;
        return;
    };
    let Some(points) = app.views[at].session.measure.aligned.take() else { return };
    ctx.request_repaint();
    if wanted == new {
        if let Some(state) = app.aligning.as_mut() {
            state.picked = Some(points);
        }
        ask_points(app, old, tl!("Now click the same two points on the old drawing, in the same order."));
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
