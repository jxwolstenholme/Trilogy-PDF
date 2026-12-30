//! The measuring toolbar: a row of icons above the pages with every measuring tool, shown while the Measure panel is open
//! or a measuring tool is in hand, so the panel is left to scales, layers and results.

use craft::behavior::IconId;
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{Button, IconButton, ToggleButton};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Divider;

use super::{Tool, panel};
use crate::{LeftPanel, PdfCraftApp, QuickTool};

/// The tools as the bar shows them, those that belong together side by side: lengths, areas, what is cut out of them,
/// counts, curves and angles, and the scale.
const GROUPS: [&[Tool]; 6] = [
    &[Tool::Distance, Tool::Perimeter],
    &[Tool::Area, Tool::Rectangle, Tool::Volume],
    &[Tool::Cutout, Tool::CutoutShape],
    &[Tool::Count],
    &[Tool::Angle, Tool::Radius, Tool::Diameter],
    &[Tool::Calibrate],
];

fn icon(tool: Tool) -> &'static str {
    match tool {
        Tool::Distance | Tool::Align => "measure-distance",
        Tool::Perimeter => "measure-perimeter",
        Tool::Area | Tool::Room => "measure-area",
        Tool::Rectangle => "measure-rectangle",
        Tool::Cutout => "measure-cutout",
        Tool::CutoutShape => "measure-cutout-shape",
        Tool::Volume => "measure-volume",
        Tool::Count => "measure-count",
        Tool::Angle => "measure-angle",
        Tool::Radius => "measure-radius",
        Tool::Diameter => "measure-diameter",
        Tool::Calibrate => "measure-calibrate",
    }
}

/// Whether the bar shows: with the Measure panel open, or a tool of it in hand.
pub(crate) fn visible(app: &PdfCraftApp) -> bool {
    let measuring = matches!(app.quick_tool, QuickTool::Measure(t) if t != Tool::Align);
    app.active_ids().is_some() && (measuring || app.left_open() && app.left == LeftPanel::Tool("measure"))
}

/// Draw the measuring toolbar.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let editable = doc.allows_annotation();
    let page = app.views[index].current();
    let scale = panel::scale_status(doc, page, app.units);
    let current = match app.quick_tool {
        QuickTool::Measure(t) => Some(t),
        _ => None,
    };
    let selecting = app.quick_tool == QuickTool::Select;
    let state = &mut app.views[index].session.measure;
    let recent = &app.recent_colours;
    let (mut picked, mut scales, mut colour) = (None, false, None);
    Bar::new(tl!("Measuring tools"), BarKind::Tool).show(ui, |ui, _| {
        IconButton::command(IconId::new("mouse_pointer_2"), "view.select_tool")
            .label(tl!("Select and edit"))
            .tooltip(tl!("Select a measurement or a markup to move it, change its shape or its look, or delete it."))
            .selected(selecting)
            .show(ui);
        for group in GROUPS {
            Divider::vertical().show(ui);
            for &tool in group {
                let button = IconButton::new(IconId::new(icon(tool)))
                    .label(panel::tool_label(tool))
                    .tooltip(format!("{}\n{}", panel::tool_label(tool), tool.hint()))
                    .selected(current == Some(tool))
                    .enabled(editable);
                if button.show(ui).clicked() {
                    picked = Some(tool);
                }
            }
        }
        Divider::vertical().show(ui);
        ToggleButton::new(tl!("Snap to the drawing"), Bind::bound(&mut state.snap_enabled))
            .icon(IconId::new("measure-snap"))
            .icon_only()
            .tooltip(tl!("Snap to the ends, middles and crossings of the lines on the drawing."))
            .show(ui);
        crate::comments::popover_from(
            ui,
            tl!("Look of new measurements"),
            |ui| {
                let button = IconButton::new(IconId::new("settings-2")).label(tl!("Look of new measurements"));
                button
                    .tooltip(tl!("The colour, opacity, thickness and text of what you measure next. Select a measurement to change its own."))
                    .show(ui)
                    .response
            },
            |ui| {
                colour = panel::look_controls(ui, state, current, recent, "measure.bar").or(colour.take());
                false
            },
        );
        let scale = match &scale {
            Some(scale) => crate::i18n::fmt(tl!("Scale {scale}"), &[("scale", scale)]),
            None => tl!("No scale set").to_owned(),
        };
        scales = Button::new(scale).tooltip(tl!("Set the drawing scale of this page in the Measure panel.")).show(ui).clicked();
    });
    if let Some(request) = colour {
        panel::ask_colour(app, index, request);
    }
    if let Some(tool) = picked {
        panel::start(app, index, tool);
    }
    if scales {
        app.left = LeftPanel::Tool("measure");
        app.set_left_open(true);
    }
}
