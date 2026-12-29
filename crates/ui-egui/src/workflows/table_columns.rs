//! The picture of a box drawn round a table, with the lines between its columns to move, add and remove: by the
//! pointer, by the arrow keys and Delete on the line with the focus, and by assistive technology as a slider each.

use craft::ui::buttons::Button;
use craft::ui::contract::{Props as _, Show as _, ShowContainer as _, clicked};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::runtime::env::Env;
use craft::ui::style::TypeRole;
use egui::accesskit::Action;
use egui::{Align2, EventFilter, FontId, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};

use crate::i18n::fmt;

/// The most of the window the picture takes, down.
const TALLEST: f32 = 220.0;
/// The most a point on the page is drawn as.
const LARGEST: f32 = 1.5;
/// Under this width the buttons stand one under the other.
const NARROW: f32 = 480.0;
/// How close a line comes to another, or to the edge of the box, in points on the page.
const LEAST: f64 = 1.0;

/// What was read in a box.
#[derive(Clone, Debug, Default)]
pub(super) struct Picture {
    pub words: Vec<([f64; 4], String)>,
    /// Where its columns part.
    pub parts: Vec<f64>,
    /// Its text runs up or down the page, so the lines between its columns go across.
    pub sideways: bool,
}

/// What the person did.
pub(super) enum Change {
    /// The columns part here.
    Set(Vec<f64>),
    /// Back to where the app parts them.
    Found,
}

/// The picture of box `n` (from 1), which is `rect` on its page, with its columns parted at `parts`.
pub(super) fn show(ui: &mut Ui, n: usize, rect: [f64; 4], picture: &Picture, parts: &[f64], own: bool) -> Option<Change> {
    let mut parts = parts.to_vec();
    parts.sort_by(f64::total_cmp);
    let mut change = None;
    let hint = tl!("Drag a line to move it, or move to it with Tab and use the arrow keys. Delete removes it.");
    Text::new(hint).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    if let Some(moved) = paint(ui, n, rect, picture, &parts) {
        change = Some(Change::Set(moved));
    }
    let mut buttons = |ui: &mut Ui| {
        let add = fmt(tl!("Add a column line to box {n}"), &[("n", &n.to_string())]);
        if clicked(&Button::new(add).show(ui)) {
            change = widest(rect, picture.sideways, &parts).map(|at| {
                let mut more = parts.clone();
                more.push(at);
                more.sort_by(f64::total_cmp);
                Change::Set(more)
            });
        }
        let back = fmt(tl!("Find the columns of box {n} again"), &[("n", &n.to_string())]);
        if clicked(&Button::new(back).enabled(own).show(ui)) {
            change = Some(Change::Found);
        }
    };
    // Side by side their names would be cut short in a sidebar.
    if ui.available_width() < NARROW {
        Stack::new().show(ui, |ui, _| buttons(ui));
    } else {
        Row::new().show(ui, |ui, _| buttons(ui));
    }
    change
}

/// The ends of the box the way its columns follow one another.
fn ends(rect: [f64; 4], sideways: bool) -> [f64; 2] {
    if sideways { [rect[1], rect[3]] } else { [rect[0], rect[2]] }
}

/// The middle of the widest column; `None` when none is wide enough for a line.
fn widest(rect: [f64; 4], sideways: bool, parts: &[f64]) -> Option<f64> {
    let [from, to] = ends(rect, sideways);
    let edges: Vec<f64> = std::iter::once(from).chain(parts.iter().copied()).chain(std::iter::once(to)).collect();
    let gaps = edges.windows(2).filter_map(|w| w.first().zip(w.last())).map(|(a, b)| (b - a, (a + b) / 2.0));
    gaps.max_by(|a, b| a.0.total_cmp(&b.0)).filter(|g| g.0 > 2.0 * LEAST).map(|g| g.1)
}

fn paint(ui: &mut Ui, n: usize, rect: [f64; 4], picture: &Picture, parts: &[f64]) -> Option<Vec<f64>> {
    let env = Env::of(ui);
    let colors = &env.tokens.color;
    let color = |c: craft::theme::Rgba| egui::Color32::from_rgba_unmultiplied(c.0[0], c.0[1], c.0[2], c.0[3]);
    let (paper, edge, ink, muted) = (color(colors.surface.sunken), color(colors.line.border), color(colors.text.normal), color(colors.text.muted));
    let (mark, ring) = (color(colors.accent.text), color(colors.line.focus));
    let [wide, high] = [(rect[2] - rect[0]) as f32, (rect[3] - rect[1]) as f32];
    if !(wide > 0.0 && high > 0.0) {
        return None;
    }
    let across = (ui.available_width() / wide).min(LARGEST);
    // The lines have to be in view from end to end; the rows further down need not be.
    let scale = if picture.sideways { across.min(TALLEST / high) } else { across };
    let (frame, back) = ui.allocate_exact_size(vec2(wide * scale, (high * scale).min(TALLEST)), Sense::hover());
    let name = fmt(tl!("The words in box {n} and the lines between its columns"), &[("n", &n.to_string())]);
    back.widget_info(|| WidgetInfo::labeled(egui::Role::Image, true, &name));
    let painter = ui.painter_at(frame.expand(2.0));
    painter.rect_filled(frame, 0.0, paper);
    painter.rect_stroke(frame, 0.0, Stroke::new(1.0, edge), StrokeKind::Outside);
    let at = |x: f64, y: f64| pos2(frame.left() + (x - rect[0]) as f32 * scale, frame.top() + (y - rect[1]) as f32 * scale);
    let inside = painter.with_clip_rect(frame);
    for (r, text) in &picture.words {
        let word = Rect::from_min_max(at(r[0], r[1]), at(r[2], r[3]));
        if !word.intersects(frame) {
            continue;
        }
        if picture.sideways {
            inside.rect_filled(word.shrink(word.width() * 0.2), 1.0, muted);
        } else {
            // A width the word has on the page, so that the gaps are those of the page.
            let size = word.height().max(1.0);
            let galley = inside.layout_no_wrap(text.clone(), FontId::proportional(size), ink);
            let fitted = FontId::proportional((size * word.width() / galley.size().x.max(1.0)).min(size));
            inside.text(word.left_center(), Align2::LEFT_CENTER, text, fitted, ink);
        }
    }
    // The lines take no room. A measuring pass is a disabled one, and a line shown in it would lose the focus.
    if craft::ui::runtime::measure::active(ui.ctx()) {
        return None;
    }
    let [from, to] = ends(rect, picture.sideways);
    let mut out = None;
    for (i, &part) in parts.iter().enumerate() {
        let least = i.checked_sub(1).and_then(|k| parts.get(k)).map_or(from, |p| *p) + LEAST;
        let most = (parts.get(i + 1).map_or(to, |p| *p) - LEAST).max(least);
        let id = ui.scope_id().with(("column line", n, i));
        let dragged: Option<f64> = ui.data(|d| d.get_temp(id));
        let place = dragged.unwrap_or(part);
        let line = |v: f64| if picture.sideways { frame.top() + (v - from) as f32 * scale } else { frame.left() + (v - from) as f32 * scale };
        let (a, b) = if picture.sideways {
            (pos2(frame.left(), line(place)), pos2(frame.right(), line(place)))
        } else {
            (pos2(line(place), frame.top()), pos2(line(place), frame.bottom()))
        };
        let response = ui.interact(Rect::from_two_pos(a, b).expand(4.0), id, Sense::click_and_drag());
        let name = fmt(tl!("Column line {i} of box {n}"), &[("i", &(i + 1).to_string()), ("n", &n.to_string())]);
        response.widget_info(|| WidgetInfo::slider(true, place, &name));
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_min_numeric_value(least);
            node.set_max_numeric_value(most);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
        });
        let strong = response.has_focus() || response.hovered() || response.dragged();
        painter.line_segment([a, b], Stroke::new(if strong { 3.0 } else { 1.5 }, mark));
        if response.has_focus() {
            painter.rect_stroke(Rect::from_two_pos(a, b).expand(3.0), 2.0, Stroke::new(1.5, ring), StrokeKind::Outside);
        }
        let resize = if picture.sideways { egui::CursorIcon::ResizeVertical } else { egui::CursorIcon::ResizeHorizontal };
        let response = response.on_hover_cursor(resize);
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let moved_to = |v: f64| {
            let mut all = parts.to_vec();
            if let Some(p) = all.get_mut(i) {
                *p = v.max(least).min(most);
            }
            all
        };
        if response.dragged() {
            let by = if picture.sideways { response.drag_delta().y } else { response.drag_delta().x };
            let next = (place + f64::from(by / scale)).max(least).min(most);
            ui.data_mut(|d| d.insert_temp(id, next));
        }
        if response.drag_stopped() {
            ui.data_mut(|d| d.remove::<f64>(id));
            if (place - part).abs() > 0.01 {
                out = Some(moved_to(place));
            }
        }
        let mut step = 0.0;
        if response.has_focus() {
            let filter = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            let (less, more) = if picture.sideways { (Key::ArrowUp, Key::ArrowDown) } else { (Key::ArrowLeft, Key::ArrowRight) };
            step = ui.input_mut(|input| {
                let mut count =
                    |k: Key| input.count_and_consume_key(Modifiers::SHIFT, k) as f64 * 10.0 + input.count_and_consume_key(Modifiers::NONE, k) as f64;
                count(more) - count(less)
            });
            let gone = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace));
            if gone {
                let fewer: Vec<f64> = parts.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, p)| *p).collect();
                announce(ui.ctx(), fmt(tl!("Column line {i} removed"), &[("i", &(i + 1).to_string())]), Politeness::Polite);
                // The focus goes to the line that takes its place.
                if i > 0 && i == fewer.len() {
                    ui.memory_mut(|m| m.request_focus(ui.scope_id().with(("column line", n, i - 1))));
                }
                out = Some(fewer);
                continue;
            }
        }
        step += ui.input(|input| {
            input.num_accesskit_action_requests(id, Action::Increment) as f64 - input.num_accesskit_action_requests(id, Action::Decrement) as f64
        });
        if step.abs() > 0.0 {
            out = Some(moved_to(part + step));
        }
    }
    out
}
