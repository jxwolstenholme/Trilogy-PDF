//! The Mark up drawings panel: a set of ready-made comment tools (a red cloud, a tinted area, a callout), each one click
//! or one key away, which people edit, keep and hand to the rest of their team as a file.

use craft::behavior::{IconId, Selection};
use craft::host::{PickRequest, Picked, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{ActivateOn, Bind, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing};
use craft::ui::form::{Field, SliderField};
use craft::ui::layout_components::Row;
use craft::ui::list::{HueTarget, List, ListRow, RowEvent, TrailingFace, TrailingPart};
use craft::ui::notices::Notice;
use craft::ui::primitives::IconSpec;
use craft::ui::sections::Section;
use craft::ui::style::DataColor;
use craft::ui::text::TextField;
use pdfcraft_engine::{BorderShape, Edit, Rgb, Style};
use serde_json::{Value, json};

use crate::app::settings::rgb_triple;
use crate::comments::{self, CommentPrefs, CommentTool};
use crate::panels::tools::Rows;
use crate::{PdfCraftApp, QuickTool};

/// How many tools a set holds, and how many bytes of a set's file are read.
const MAX_TOOLS: usize = 100;
const MAX_SET_BYTES: u64 = 1 << 20;
/// The longest name of a tool, in characters.
const MAX_NAME: usize = 60;
/// The layer the panel offers beside the document's own.
const USUAL_LAYER: &str = "Markups";

const REMOVE: TrailingPart = TrailingPart::new(0);
const TO_TOP: TrailingPart = TrailingPart::new(1);

const RED: Rgb = [0.85, 0.1, 0.1];
const BLUE: Rgb = [0.1, 0.35, 0.85];
const GREEN: Rgb = [0.1, 0.6, 0.25];
const YELLOW: Rgb = [1.0, 0.85, 0.0];
const WHITE: Rgb = [1.0; 3];

/// A comment tool with its look, under a name of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkupTool {
    pub name: String,
    pub tool: CommentTool,
    pub style: Style,
    pub font_size: Option<f64>,
}

/// The panel's state, kept between runs.
pub(crate) struct Markup {
    pub tools: Vec<MarkupTool>,
    /// The layer new markups go on, by name; empty for none.
    pub layer: String,
    /// The name the tool in hand is to be kept under.
    name: String,
}

impl Default for Markup {
    fn default() -> Self {
        Self { tools: starters(), layer: String::new(), name: String::new() }
    }
}

/// The set a new installation starts with.
fn starters() -> Vec<MarkupTool> {
    let prefs = CommentPrefs::default();
    let make = |name: &str, tool: CommentTool, color: Rgb, width: f64, fill: Option<(Rgb, f64)>| {
        let style = Style { color, width, fill: fill.map(|(c, _)| c), fill_opacity: fill.map(|(_, o)| o), ..prefs.style(tool) };
        MarkupTool { name: name.to_owned(), tool, style, font_size: prefs.font_size(tool) }
    };
    vec![
        make(tl!("Revision cloud"), CommentTool::CloudRectangle, RED, 2.0, None),
        make(tl!("Note"), CommentTool::TextBox, RED, 1.0, Some((WHITE, 1.0))),
        make(tl!("Callout"), CommentTool::Callout, RED, 1.0, Some((WHITE, 1.0))),
        make(tl!("Arrow"), CommentTool::Arrow, RED, 2.0, None),
        make(tl!("Freehand pen"), CommentTool::Ink, RED, 2.0, None),
        make(tl!("Highlighter"), CommentTool::FreehandHighlight, YELLOW, prefs.style(CommentTool::FreehandHighlight).width, None),
        make(tl!("Demolition"), CommentTool::Polygon, RED, 1.5, Some((RED, 0.25))),
        make(tl!("New work"), CommentTool::Polygon, GREEN, 1.5, Some((GREEN, 0.25))),
        make(tl!("Query"), CommentTool::CloudRectangle, BLUE, 2.0, Some((BLUE, 0.1))),
        make(tl!("Box"), CommentTool::Rectangle, RED, 2.0, None),
        make(tl!("Oval revision cloud"), CommentTool::CloudOval, RED, 2.0, None),
        make(tl!("Revision cloud of any shape"), CommentTool::Cloud, RED, 2.0, None),
    ]
}

/// `tools` as the settings and a set's file keep them.
pub(crate) fn encode(tools: &[MarkupTool]) -> Value {
    let list = tools
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "tool": t.tool.command(),
                "color": t.style.color,
                "opacity": t.style.opacity,
                "width": t.style.width,
                "fill": t.style.fill,
                "fill_opacity": t.style.fill_opacity,
                "text_opacity": t.style.text_opacity,
                "border_color": t.style.border_color,
                "border_shape": t.style.border_shape.name(),
                "font_size": t.font_size,
            })
        })
        .collect::<Vec<_>>();
    json!({ "markup_tools": list })
}

/// The tools of an [`encode`]d set. A tool this version doesn't know is left out, and each value goes through the clamps
/// of the comment preferences, as the file can come from anyone. `None` when `v` is no set at all.
pub(crate) fn decode(v: &Value) -> Option<Vec<MarkupTool>> {
    let read = |e: &Value| {
        let tool = CommentTool::from_command(e.get("tool")?.as_str()?)?;
        let name: String = e.get("name")?.as_str()?.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
        let mut prefs = CommentPrefs::default();
        let number = |key: &str| e.get(key).and_then(Value::as_f64);
        let colour = |key: &str| e.get(key).and_then(rgb_triple);
        if let Some(c) = colour("color") {
            prefs.set_color(tool, c);
        }
        if let Some(o) = number("opacity") {
            prefs.set_opacity(tool, o);
        }
        if let Some(w) = number("width") {
            prefs.set_width(tool, w);
        }
        prefs.set_fill(tool, colour("fill"));
        prefs.set_part_opacity(tool, number("fill_opacity"), number("text_opacity"));
        prefs.set_border_color(tool, colour("border_color"));
        if let Some(shape) = e.get("border_shape").and_then(Value::as_str).and_then(BorderShape::parse) {
            prefs.set_border_shape(tool, shape);
        }
        if let Some(size) = number("font_size") {
            prefs.set_font_size(tool, size);
        }
        (!name.is_empty()).then(|| MarkupTool { name, tool, style: prefs.style(tool), font_size: prefs.font_size(tool) })
    };
    Some(v.get("markup_tools")?.as_array()?.iter().filter_map(read).take(MAX_TOOLS).collect())
}

/// Take up the set's tool at `at` (from 0): its look becomes the comment tool's, and the tool is in hand.
pub(crate) fn pick(app: &mut PdfCraftApp, ctx: &egui::Context, at: usize) {
    let Some(tool) = app.markup.tools.get(at).cloned() else {
        app.notify_tr("There is no markup tool at that number");
        return;
    };
    app.comment_prefs.set_style(tool.tool, tool.style);
    if let Some(size) = tool.font_size {
        app.comment_prefs.set_font_size(tool.tool, size);
    }
    app.run_command(ctx, tool.tool.command());
}

/// `markup.tool.N`: the set's Nth tool.
pub(crate) fn command(app: &mut PdfCraftApp, ctx: &egui::Context, id: &str) {
    if let Some(at) = id.strip_prefix("markup.tool.").and_then(|n| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(1)) {
        pick(app, ctx, at);
    }
}

/// The set's tool in hand: its comment tool with its look, unless the look has been changed since.
fn in_hand(app: &PdfCraftApp) -> Option<usize> {
    let QuickTool::Comment(tool) = app.quick_tool else { return None };
    let style = app.comment_prefs.style(tool);
    app.markup.tools.iter().position(|t| t.tool == tool && t.style == style)
}

/// Draw the Mark up drawings panel.
pub(crate) fn panel(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let ids = app.active_ids();
    if ids.is_none() {
        Notice::new(Tone::Info, tl!("Open a PDF to mark it up.")).show(ui);
    }
    if app.quick_tool == QuickTool::Select {
        crate::selected_ui::section(app, ui);
    }
    if ids.is_some() {
        clouds(app, ui);
    }
    tool_list(app, ui);
    if let Some((index, id)) = ids
        && let Some(doc) = app.session.get(id)
    {
        let mut layer = std::mem::take(&mut app.markup.layer);
        crate::measure_ui::layer_field(ui, doc, &mut layer, USUAL_LAYER, "markup-layer");
        app.markup.layer = layer;
        let selected = app.views.get(index).map(|v| v.session.comments.selection()).unwrap_or_default();
        if !selected.is_empty() && Button::new(tl!("Move selection to this layer")).enabled(doc.allows_annotation()).show(ui).clicked() {
            let layer = Some(app.markup.layer.trim().to_owned()).filter(|l| !l.is_empty());
            app.views[index].session.pending_edit = Some(Edit::SetLayer { items: selected, layer });
        }
    }
    if let QuickTool::Comment(tool) = app.quick_tool {
        Section::new(tl!("Tool in hand")).show(ui, |ui, _| look(app, ui, tool));
    }
    Section::new(tl!("Share this tool set")).initially_open(false).show(ui, |ui, _| sharing(app, ui));
}

/// The three ways to draw a cloud, whichever of them the person's own set has.
fn clouds(app: &PdfCraftApp, ui: &mut egui::Ui) {
    Field::new(tl!("Draw a cloud")).id_salt("markup-clouds").show(ui, |ui, _| {
        Row::new().show(ui, |ui, _| {
            for tool in [CommentTool::CloudRectangle, CommentTool::CloudOval, CommentTool::Cloud] {
                let tip = match tool {
                    CommentTool::CloudRectangle => tl!("Drag from corner to corner. Hold Shift for a square."),
                    CommentTool::CloudOval => tl!("Drag from corner to corner. Hold Shift for a circle."),
                    _ => tl!("Click each corner. Click the first corner, press Enter or double-click to finish."),
                };
                IconButton::command(IconId::new(tool.icon()), tool.command())
                    .label(tl!(tool.label()))
                    .tooltip(format!("{}\n{tip}", tl!(tool.label())))
                    .selected(app.quick_tool == QuickTool::Comment(tool))
                    .show(ui);
            }
        });
    });
}

fn tool_list(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let current = in_hand(app);
    let tools = &app.markup.tools;
    let out = List::<usize>::new(tl!("Markup tools"))
        .select(SelectMode::Single)
        .activate(ActivateOn::Click)
        .sizing(Sizing::Content)
        .natural_height(true)
        .selection(Bind::given(Selection::new(current.into_iter().collect(), current, current)))
        .show_items(ui, &Rows(tools.len()), &mut |&at, icx| {
            let Some(t) = tools.get(at) else { return ListRow::spacer() };
            let icon = |name: &'static str| TrailingFace::Icon(IconSpec::svg(IconId::new(name)));
            let mut row = ListRow::new(t.name.clone())
                .cells(icx.cells())
                .state(icx.row.clone())
                .icon(IconSpec::svg(IconId::new(t.tool.icon())))
                .hue(DataColor::new(comments::color32(t.style.color)), HueTarget::Icon)
                .tooltip(tl!(t.tool.label()));
            if at > 0 {
                row = row.trailing_part_revealed(TO_TOP, icon("chevrons-up"), tl!("Move to the top"));
            }
            row = row.trailing_part_revealed(REMOVE, icon("trash-2"), tl!("Remove from the set"));
            let key = pdfcraft_engine::commands::command(&format!("markup.tool.{}", at + 1)).and_then(|c| c.shortcut_for(cfg!(target_os = "macos")));
            match key {
                Some(key) => row.trailing(key.label(cfg!(target_os = "macos"))),
                None => row,
            }
        });
    for event in out.events {
        match event {
            CollectionEvent::Activate(at) => pick(app, ui.ctx(), at),
            CollectionEvent::Item(at, RowEvent::Trailing { part, .. }) if at < app.markup.tools.len() => {
                let tool = app.markup.tools.remove(at);
                if part == TO_TOP {
                    app.markup.tools.insert(0, tool);
                }
            }
            _ => {}
        }
    }
}

/// The look of the comment tool in hand, and keeping it as a tool of the set.
fn look(app: &mut PdfCraftApp, ui: &mut egui::Ui, tool: CommentTool) {
    let style = app.comment_prefs.style(tool);
    let line = comments::colours::labelled_palette(
        ui,
        if app.comment_prefs.font_size(tool).is_some() { tl!("Text colour") } else { tl!("Colour") },
        Some(style.color),
        "markup.colour",
        &app.recent_colours,
    );
    if let Some(c) = line.picked {
        app.comment_prefs.set_color(tool, c);
    }
    if let Some(request) = line.request {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, move |app: &mut PdfCraftApp, _: &egui::Context, c| {
            app.comment_prefs.set_color(tool, comments::colours::to_rgb(c));
        });
    }
    if let Some(mut size) = app.comment_prefs.font_size(tool) {
        let before = size;
        SliderField::new(tl!("Text size"), Bind::bound(&mut size), comments::TEXT_SIZES).unit("pt").show(ui);
        if (size - before).abs() > f64::EPSILON {
            app.comment_prefs.set_font_size(tool, size.round());
        }
    }
    let filled = tool.has_fill() && style.fill.is_some();
    let fill_opacity = style.fill_opacity.unwrap_or(style.opacity);
    let mut percent = style.opacity * 100.0;
    let before = percent;
    let label = if filled { tl!("Line opacity") } else { tl!("Opacity") };
    SliderField::new(label, Bind::bound(&mut percent), 10.0..=100.0).unit("%").show(ui);
    if (percent - before).abs() > f64::EPSILON {
        app.comment_prefs.set_opacity(tool, percent / 100.0);
        // The fill stays as it is; without one, a fill chosen later starts out like the line.
        let text = style.text_opacity.filter(|_| filled);
        app.comment_prefs.set_part_opacity(tool, filled.then_some(fill_opacity), text);
    }
    if tool.has_fill() {
        let fill = Field::new(tl!("Fill"))
            .id_salt("markup-fill")
            .show(ui, |ui, _| comments::fill_choice(ui, style.fill, "markup.fill", &app.recent_colours));
        if let Some(fill) = fill.inner {
            if let Some(c) = fill.choice {
                app.comment_prefs.set_fill(tool, c);
            }
            if let Some(request) = fill.request {
                app.open_colour_picker(crate::colour_picker::PickerHost::App, request, move |app: &mut PdfCraftApp, _: &egui::Context, c| {
                    app.comment_prefs.set_fill(tool, Some(comments::colours::to_rgb(c)));
                });
            }
        }
        if style.fill.is_some() {
            let mut percent = fill_opacity * 100.0;
            let before = percent;
            SliderField::new(tl!("Fill opacity"), Bind::bound(&mut percent), 5.0..=100.0).unit("%").show(ui);
            if (percent - before).abs() > f64::EPSILON {
                app.comment_prefs.set_part_opacity(tool, Some(percent / 100.0), style.text_opacity);
            }
        }
    }
    if tool.has_width() {
        let mut width = style.width;
        SliderField::new(tl!("Line thickness"), Bind::bound(&mut width), 0.5..=12.0).show(ui);
        if (width - style.width).abs() > f64::EPSILON {
            app.comment_prefs.set_width(tool, width);
        }
    }
    let named = Field::new(tl!("Keep as"))
        .id_salt("markup-name")
        .show(ui, |ui, _| TextField::new(tl!("Name of the markup tool"), Bind::bound(&mut app.markup.name)).limit(MAX_NAME).submits().show(ui));
    let name = app.markup.name.trim().to_owned();
    let room = app.markup.tools.len() < MAX_TOOLS;
    let add = Button::new(tl!("Add to my tools")).enabled(!name.is_empty() && room).show(ui).clicked();
    if (add || named.inner.as_ref().is_some_and(|t| t.submitted)) && !name.is_empty() && room {
        let made = MarkupTool { name, tool, style: app.comment_prefs.style(tool), font_size: app.comment_prefs.font_size(tool) };
        // A name kept again is the same tool with a new look.
        match app.markup.tools.iter_mut().find(|t| t.name == made.name) {
            Some(same) => *same = made,
            None => app.markup.tools.push(made),
        }
        app.markup.name.clear();
    }
}

fn sharing(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    Notice::new(Tone::Neutral, tl!("Save the set to a file and send it to your team, so everyone marks up the same way.")).show(ui);
    Row::new().wrap(true).show(ui, |ui, _| {
        if Button::new(tl!("Save tool set…")).show(ui).clicked() {
            save_set(app);
        }
        if Button::new(tl!("Load tool set…")).show(ui).clicked() {
            load_set(app);
        }
        if Button::new(tl!("Reset to the starter set")).show(ui).clicked() {
            app.markup.tools = starters();
        }
    });
}

fn save_set(app: &mut PdfCraftApp) {
    let text = encode(&app.markup.tools).to_string();
    let request = PickRequest::save("markup-tools").file_name("markup-tools.json").filter("JSON", &["json"]);
    app.pick_file(request, None, move |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
        let Some(path) = picked.first_path() else { return };
        let written = match picked {
            Picked::Saved { .. } => craft::atomic::atomic_write(&path, text.as_bytes()).map_err(|e| e.to_string()),
            _ => app.host.files().write(&path, text.as_bytes(), WriteIntent::SaveAs).map(|_| ()).map_err(|e| e.to_string()),
        };
        match written {
            Ok(()) => app.notify_tr("Saved the markup tool set"),
            Err(e) => app.notify(e),
        }
    });
}

fn load_set(app: &mut PdfCraftApp) {
    let request = PickRequest::open("markup-tools").filter("JSON", &["json"]);
    app.pick_file(request, None, |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
        let Some(path) = picked.first_path() else { return };
        match read_set(&path) {
            Ok(tools) => {
                app.markup.tools = tools;
                app.notify_tr("Loaded the markup tool set");
            }
            Err(e) => app.notify(e),
        }
    });
}

/// The tools of the set in the file at `path`.
fn read_set(path: &std::path::Path) -> Result<Vec<MarkupTool>, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_SET_BYTES {
        return Err(tl!("That file is too large to be a markup tool set.").to_owned());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let set = serde_json::from_str::<Value>(&text).ok().as_ref().and_then(decode).filter(|tools| !tools.is_empty());
    set.ok_or_else(|| tl!("That file is not a markup tool set.").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_set_survives_its_file() {
        assert_eq!(decode(&encode(&starters())), Some(starters()));
    }

    #[test]
    fn a_hostile_set_is_clamped_or_refused() {
        assert_eq!(decode(&json!({ "something": "else" })), None);
        let set = json!({ "markup_tools": [
            { "name": "Huge", "tool": "comment.cloud", "color": [9.0, -3.0, 0.5], "width": 1e12, "opacity": -4.0 },
            { "name": "Unknown", "tool": "comment.laser" },
            { "name": " ", "tool": "comment.ink" },
            7,
        ]});
        let tools = decode(&set).expect("a set");
        assert_eq!(tools.len(), 1);
        let style = &tools[0].style;
        assert!(style.color.iter().all(|c| (0.0..=1.0).contains(c)));
        assert!(style.width < 1000.0 && style.opacity > 0.0);
    }
}
