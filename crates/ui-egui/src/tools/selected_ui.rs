//! What is selected on the page, and how it looks: a section the Measure and Mark up drawings panels share, so what has been
//! drawn is changed where it was drawn from.

use craft::behavior::{EditEvent, IconId};
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::form::{Field, SliderField};
use craft::ui::layout_components::Row;
use craft::ui::notices::Notice;
use craft::ui::sections::Section;
use pdfcraft_engine::Edit;
use pdfcraft_render::Annotation;

use crate::PdfCraftApp;
use crate::comment_props::has_own_fill;
use crate::comments::{self, is_count};

/// How a comment is changed on the page.
fn how(a: &Annotation) -> &'static str {
    match a.subtype.as_str() {
        _ if a.locked => tl!("It is locked. Untick Locked in its properties to change it."),
        _ if is_count(a) => tl!("Drag a dot to move it, or carry on counting to add and take away."),
        _ if matches!(a.measure_kind.as_deref(), Some("radius" | "diameter")) => {
            tl!("Drag it to move it. To change its size, delete it and measure the curve again.")
        }
        "Line" | "PolyLine" | "Polygon" => tl!("Drag a corner or an end to change its shape, or a line of it to move it."),
        "Square" | "Circle" | "FreeText" | "Stamp" | "Ink" => tl!("Drag a handle to resize it, or drag it to move it."),
        _ => tl!("Double-click it to read or change its text."),
    }
}

/// A slider that answers once it is let go, so that a drag is one step of Undo; `at` tells what it is of.
fn slider(
    ui: &mut egui::Ui,
    at: impl std::hash::Hash + std::fmt::Debug,
    label: &'static str,
    value: f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &'static str,
) -> Option<f64> {
    let id = ui.scope_id().with(at);
    let mut shown = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(value);
    let out = SliderField::new(label, Bind::bound(&mut shown), range).unit(unit).show(ui);
    let mut done = None;
    let mut dropped = false;
    for event in out.events.iter() {
        match event {
            EditEvent::Commit { after, .. } | EditEvent::Set { after, .. } => done = Some(*after),
            EditEvent::Cancel { .. } => dropped = true,
            _ => {}
        }
    }
    if done.is_some() || dropped || (shown - value).abs() < 1e-9 {
        ui.data_mut(|d| d.remove::<f64>(id));
    } else {
        ui.data_mut(|d| d.insert_temp(id, shown));
    }
    done.filter(|v| (v - value).abs() > 1e-6)
}

/// The section of what is selected; nothing without a selection.
pub(crate) fn section(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let Some((page, at)) = app.views[index].session.comments.primary() else { return };
    let Some(a) = doc.info.annotations.iter().find(|a| (a.page, a.index) == (page, at)) else { return };
    let Some(props) = doc.comment_props(page, at) else { return };
    let count = app.views[index].session.comments.selection().len();
    let editable = doc.allows_annotation();
    let title = if count > 1 {
        crate::i18n::fmt(tl!("{n} selected"), &[("n", &count.to_string())])
    } else {
        let reading = a.contents.clone().filter(|_| comments::is_measurement(a)).filter(|t| !t.is_empty());
        reading.unwrap_or_else(|| tl!(crate::comments_panel::kind_label(a)).to_owned())
    };
    let figured = count == 1 && editable && props.figure.is_some() && !props.locked;
    let hint = if count > 1 { tl!("What you change here applies to all of them.") } else { how(a) };
    let counted = count == 1 && editable && !a.locked && is_count(a);
    let changes = editable && props.restylable && !props.locked;
    let ctx = ui.ctx().clone();
    let mut resume = false;
    Section::new(tl!("Selected on the page")).show(ui, |ui, _| {
        Notice::new(Tone::Info, title.clone())
            .lines(std::iter::once(hint).chain(figured.then(|| tl!("Drag its text to move it, or the round handle above the text to turn it."))))
            .show(ui);
        if counted {
            resume = Button::new(tl!("Carry on counting")).show(ui).clicked();
        }
        if changes {
            look(app, ui, &ctx, (page, at), &props, counted);
        }
        Row::new().wrap(true).show(ui, |ui, _| {
            if Button::new(tl!("More properties…")).show(ui).clicked() {
                app.open_comment_props(&ctx, page, at);
            }
            if Button::new(tl!("Delete")).icon(IconId::new("trash-2")).enabled(editable && !props.locked).show(ui).clicked()
                && let Some(doc) = app.session.get(id)
                && let Some(edit) = comments::delete_selected(&mut app.views[index].session.comments, &doc.info)
            {
                app.apply_edit(&ctx, edit);
            }
        });
    });
    if resume {
        crate::measure_ui::resume_count(app, index, (page, at));
    }
}

/// The size and colour of the text of what is selected: a measurement's figure, or a text box's words, whose colour is
/// the comment's own.
fn text(app: &mut PdfCraftApp, ui: &mut egui::Ui, ctx: &egui::Context, at: (usize, usize), props: &pdfcraft_engine::CommentProps) {
    let Some(size) = props.figure.map(|f| f.size).or(props.font_size) else { return };
    if let Some(size) = slider(ui, ("text", at), tl!("Text size"), size, comments::TEXT_SIZES, "pt") {
        app.restyle_selection(
            ctx,
            |_| true,
            |c| c.figure.is_some() || c.font_size.is_some(),
            |page, index| Edit::FontSizeAnnotation { page, index, size: size.round() },
        );
    }
    let Some(figure) = props.figure else { return };
    let doc = app.active_ids().and_then(|(_, id)| app.session.get(id));
    let turned = doc.and_then(|d| d.info.pages.get(at.0)).map_or(0, |p| p.rotation);
    let shown = figure.shown_angle(turned.into());
    let colour = Field::new(tl!("Text colour"))
        .id_salt("selected-text-colour")
        .show(ui, |ui, _| comments::figure_choice(ui, figure.color, "selected.text", &app.recent_colours));
    let Some(colour) = colour.inner else { return };
    if let Some(c) = colour.choice {
        figure_colour(app, ctx, c);
    }
    if let Some(request) = colour.request {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app: &mut PdfCraftApp, ctx: &egui::Context, c| {
            figure_colour(app, ctx, Some(comments::to_rgb(c)));
        });
    }
    if let Some(angle) = slider(ui, ("angle", at), tl!("Text angle"), shown, -180.0..=180.0, "°") {
        let edit = |page, index| Edit::PlaceFigure { page, index, center: None, angle: Some(angle.round()) };
        app.restyle_selection(ctx, |_| true, |c| c.figure.is_some(), edit);
    }
    let moved = figure.offset.is_some() || shown != 0.0;
    if Button::new(tl!("Put the text back")).enabled(moved).tooltip(tl!("Back to its usual place above the measurement, level.")).show(ui).clicked() {
        app.restyle_selection(ctx, |_| true, |c| c.figure.is_some(), |page, index| Edit::PutFigureBack { page, index });
    }
}

/// Give the figures of the selected measurements this colour (`None`: each its line's), as one undo step.
fn figure_colour(app: &mut PdfCraftApp, ctx: &egui::Context, color: Option<pdfcraft_engine::Rgb>) {
    app.restyle_selection(
        ctx,
        |_| true,
        |c| c.figure.is_some_and(|f| f.color != color),
        |page, index| Edit::TextColorAnnotation { page, index, color },
    );
}

/// The colour, opacity, fill, text and thickness of what is selected; each change goes to all of it.
fn look(app: &mut PdfCraftApp, ui: &mut egui::Ui, ctx: &egui::Context, at: (usize, usize), props: &pdfcraft_engine::CommentProps, dots: bool) {
    let line = comments::labelled_palette(
        ui,
        if props.font_size.is_some() { tl!("Text colour") } else { tl!("Colour") },
        props.color,
        "selected.colour",
        &app.recent_colours,
    );
    if let Some(c) = line.picked {
        app.colour_selection(ctx, c, |_| true);
    }
    if let Some(request) = line.request {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app: &mut PdfCraftApp, ctx: &egui::Context, c| {
            app.colour_selection(ctx, comments::to_rgb(c), |_| true);
        });
    }
    // The line of a filled shape and its fill each have their own; text and what has no fill are as faint throughout.
    let filled = has_own_fill(props);
    let whole = if filled { tl!("Line opacity") } else { tl!("Opacity") };
    if let Some(percent) = slider(ui, ("opacity", at), whole, props.opacity * 100.0, 10.0..=100.0, "%") {
        app.line_opacity_selection(ctx, percent / 100.0);
    }
    if props.fillable {
        let fill = Field::new(tl!("Fill"))
            .id_salt("selected-fill")
            .show(ui, |ui, _| comments::fill_choice(ui, props.fill, "selected.fill", &app.recent_colours));
        if let Some(fill) = fill.inner {
            if let Some(c) = fill.choice {
                app.fill_selection(ctx, c, |_| true);
            }
            if let Some(request) = fill.request {
                app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app: &mut PdfCraftApp, ctx: &egui::Context, c| {
                    app.fill_selection(ctx, Some(comments::to_rgb(c)), |_| true);
                });
            }
        }
        if props.fill.is_some() {
            let percent = props.fill_opacity.unwrap_or(props.opacity) * 100.0;
            if let Some(strength) = slider(ui, ("fill", at), tl!("Fill opacity"), percent, 5.0..=100.0, "%") {
                app.restyle_selection(
                    ctx,
                    |_| true,
                    |c| c.fill.is_some(),
                    |page, index| Edit::PartOpacity { page, index, fill: Some(strength / 100.0), text: None },
                );
            }
        }
    }
    text(app, ui, ctx, at, props);
    if let Some(width) = props.width
        && let Some(width) = slider(ui, ("width", at), if dots { tl!("Dot size") } else { tl!("Line thickness") }, width, 0.25..=12.0, "")
    {
        app.restyle_selection(
            ctx,
            |_| true,
            |c| c.width.is_some(),
            |page, index| Edit::StyleAnnotation { page, index, color: None, opacity: None, width: Some(width), endings: None },
        );
    }
}
