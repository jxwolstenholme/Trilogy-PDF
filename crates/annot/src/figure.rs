//! The figure written beside a measurement's line: its size and its colour.

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

use crate::AnnotError;
use crate::create::{bounds, num_array, rgb};
use crate::draw::{redraw_or_restore, with_direct_values};
use crate::info::drawn_color;
use crate::lookup::{annot_dict, annot_ref};
use crate::modify::{four, pair_points, set_style, touch, unlocked};
use crate::types::{FIGURE_SIZE, FigureStyle, Meta, Rgb, StyleChange};

const SIZE: &[u8] = b"PCMeasureTextSize";
const COLOR: &[u8] = b"PCMeasureTextColor";

/// The sizes text can have, in points.
pub(crate) const SIZES: std::ops::RangeInclusive<f64> = 1.0..=400.0;

/// How the figure of the measurement `d` is written; `None` for anything that has none, as a count.
pub(crate) fn figure_of(d: &Dict) -> Option<FigureStyle> {
    let lines = matches!(d.name(b"Subtype"), Some(b"Line" | b"PolyLine" | b"Polygon"));
    (lines && d.contains(b"PCMeasureValue")).then(|| style_of(d))
}

fn style_of(d: &Dict) -> FigureStyle {
    let size = d.get(SIZE).and_then(Object::as_f64).filter(|s| SIZES.contains(s)).unwrap_or(FIGURE_SIZE);
    FigureStyle { size, color: drawn_color(d, COLOR) }
}

/// Save how the figure of `d` is written, before it is drawn.
pub fn write_figure(d: &mut Dict, figure: FigureStyle) {
    let size = if figure.size.is_finite() { figure.size.clamp(*SIZES.start(), *SIZES.end()) } else { FIGURE_SIZE };
    d.remove(SIZE);
    if (size - FIGURE_SIZE).abs() > 1e-9 {
        d.set(SIZE.to_vec(), Object::Real(size));
    }
    d.remove(COLOR);
    if let Some(c) = figure.color.filter(|c| c.iter().all(|v| v.is_finite())) {
        d.set(COLOR.to_vec(), rgb(c));
    }
}

/// The figure of `d` takes the line's colour again.
pub(crate) fn follow_line(d: &mut Dict) {
    d.remove(COLOR);
}

/// How far below the top of the annotation's rectangle a figure of this size stands.
pub(crate) fn drop_of(size: f64) -> f64 {
    size + 2.0
}

fn room(size: f64) -> f64 {
    size.mul_add(1.2, 4.0)
}

/// The room the figure of `d` needs above what is measured.
pub fn figure_room(d: &Dict) -> f64 {
    room(style_of(d).size)
}

fn width(label: &str, size: f64) -> f64 {
    (label.len() as f64 * 0.6 * size).max(40.0)
}

/// The width kept for `label` as the figure of `d`.
pub fn figure_width(d: &Dict, label: &str) -> f64 {
    width(label, style_of(d).size)
}

/// The rectangle of `d` once its figure has the size `new`: what is measured stays where it is, and the room
/// above it and to its sides follows the figure.
fn resized(d: &Dict, new: f64) -> Option<[f64; 4]> {
    let numbers: Vec<f64> = d.get(b"Rect")?.as_array()?.iter().filter_map(Object::as_f64).collect();
    let [x0, y0, x1, y1] = four(&numbers)?;
    let label = d.get(b"PCMeasureValue").and_then(Object::as_string).map(pdfcraft_cos::PdfString::to_text)?;
    let half = width(&label, new) / 2.0;
    let key: &[u8] = if d.name(b"Subtype") == Some(b"Line") { b"L" } else { b"Vertices" };
    // The line's own margin is the one under it, where there is no figure.
    let (left, right) = match pair_points(d, key).and_then(|p| bounds(p.into_iter())) {
        Some(b) => {
            let margin = (b[1] - y0).max(0.0);
            (b[0] - margin, b[2] + margin)
        }
        None => (x0, x1),
    };
    let middle = f64::midpoint(left, right);
    let rect = [left.min(middle - half), y0, right.max(middle + half), y1 + room(new) - room(style_of(d).size)];
    rect.iter().all(|v| v.is_finite()).then_some(rect)
}

fn change(doc: &mut Document, r: ObjRef, new: FigureStyle, meta: &Meta) -> Result<(), AnnotError> {
    unlocked(doc, r)?;
    let before = annot_dict(doc, r);
    let direct = with_direct_values(doc, &before);
    let rect = resized(&direct, new.size).ok_or_else(|| AnnotError::Invalid("the measurement's rectangle can't be read".into()))?;
    doc.update_dict(r, |d| {
        write_figure(d, new);
        d.set(b"Rect".to_vec(), num_array(&rect));
        touch(d, meta);
    })?;
    redraw_or_restore(doc, r, before)
}

/// Write the figure of the measurement `r` in this size (pt). `None` when it isn't one.
pub(crate) fn set_size(doc: &mut Document, r: ObjRef, size: f64, meta: &Meta) -> Option<Result<(), AnnotError>> {
    let figure = figure_of(&with_direct_values(doc, &annot_dict(doc, r)))?;
    Some(change(doc, r, FigureStyle { size, ..figure }, meta))
}

/// Give a measurement's figure a colour of its own (`None`: its line's again), or the text of a text box, typewriter
/// text or callout another colour.
pub fn set_text_color(doc: &mut Document, page: usize, index: usize, color: Option<Rgb>, meta: &Meta) -> Result<(), AnnotError> {
    let (_, r) = annot_ref(doc, page, index)?;
    if color.is_some_and(|c| c.iter().any(|v| !v.is_finite())) {
        return Err(AnnotError::Invalid("invalid colour".into()));
    }
    let d = annot_dict(doc, r);
    if let Some(figure) = figure_of(&with_direct_values(doc, &d)) {
        return change(doc, r, FigureStyle { color, ..figure }, meta);
    }
    match color {
        Some(_) if d.name(b"Subtype") == Some(b"FreeText") => set_style(doc, page, index, StyleChange { color, ..StyleChange::default() }, meta),
        _ => Err(AnnotError::Invalid("only measurements, text boxes, typewriter text and callouts have a text colour".into())),
    }
}
