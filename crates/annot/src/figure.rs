//! The figure written beside a measurement's line: its size and its colour.

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

use crate::AnnotError;
use crate::appearance::{arrow_size, border_width, text_width};
use crate::create::{bounds, ending_draws, finite, grow, num_array, rgb};
use crate::draw::{redraw_or_restore, with_direct_values};
use crate::info::{drawn_color, line_endings_of};
use crate::lookup::{annot_dict, annot_ref, annotation_flags, annots, page_ref};
use crate::modify::{four, pair_points, set_style, touch, unlocked};
use crate::types::{FIGURE_SIZE, FLAG_LOCKED, FigureBox, FigureStyle, Meta, Rgb, StyleChange};

const SIZE: &[u8] = b"PCMeasureTextSize";
const COLOR: &[u8] = b"PCMeasureTextColor";
const ANGLE: &[u8] = b"PCMeasureTextAngle";
const TURN: &[u8] = b"PCMeasureTextTurn";
const OFFSET: &[u8] = b"PCMeasureTextOffset";
/// Farther than this from what it is of, a figure is taken for damaged data: the widest page there is.
const FARTHEST: f64 = 14_400.0;

/// The sizes text can have, in points.
pub(crate) const SIZES: std::ops::RangeInclusive<f64> = 1.0..=400.0;

/// How the figure of the measurement `d` is written; `None` for anything that has none, as a count.
pub(crate) fn figure_of(d: &Dict) -> Option<FigureStyle> {
    let lines = matches!(d.name(b"Subtype"), Some(b"Line" | b"PolyLine" | b"Polygon"));
    (lines && d.contains(b"PCMeasureValue")).then(|| style_of(d))
}

fn style_of(d: &Dict) -> FigureStyle {
    let number = |key: &[u8]| d.get(key).and_then(Object::as_f64).filter(|v| v.is_finite());
    let turn = d.get(TURN).and_then(Object::as_int).map_or(0, |t| t.rem_euclid(360) / 90 * 90);
    let offset = d.get(OFFSET).and_then(Object::as_array).filter(|a| a.len() == 2).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]));
    FigureStyle {
        size: number(SIZE).filter(|s| SIZES.contains(s)).unwrap_or(FIGURE_SIZE),
        color: drawn_color(d, COLOR),
        angle: number(ANGLE).map_or(0.0, level),
        turn: u16::try_from(turn).unwrap_or(0),
        offset: offset.filter(|o| o.iter().all(|v| v.is_finite() && v.abs() <= FARTHEST)),
    }
}

impl FigureStyle {
    /// How far the figure is turned anticlockwise from level on a page shown turned `rotation` degrees clockwise.
    pub fn shown_angle(&self, rotation: i64) -> f64 {
        level(f64::from(self.turn) + self.angle - rotation as f64)
    }
}

/// An angle as one over -180 to 180 degrees.
fn level(angle: f64) -> f64 {
    let a = angle.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// Save how the figure of `d` is written, before it is drawn.
pub fn write_figure(d: &mut Dict, figure: FigureStyle) {
    let size = if figure.size.is_finite() { figure.size.clamp(*SIZES.start(), *SIZES.end()) } else { FIGURE_SIZE };
    let angle = if figure.angle.is_finite() { level(figure.angle) } else { 0.0 };
    let mut put = |key: &[u8], value: Option<Object>| match value {
        Some(value) => d.set(key.to_vec(), value),
        None => {
            d.remove(key);
        }
    };
    put(SIZE, ((size - FIGURE_SIZE).abs() > 1e-9).then_some(Object::Real(size)));
    put(COLOR, figure.color.filter(|c| c.iter().all(|v| v.is_finite())).map(rgb));
    put(ANGLE, (angle.abs() > 1e-6).then_some(Object::Real(angle)));
    put(TURN, (!figure.turn.is_multiple_of(360)).then_some(Object::Int(i64::from(figure.turn))));
    put(OFFSET, figure.offset.filter(|o| o.iter().all(|v| v.is_finite())).map(|o| num_array(&o)));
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

fn label_of(d: &Dict) -> Option<String> {
    d.get(b"PCMeasureValue").and_then(Object::as_string).map(pdfcraft_cos::PdfString::to_text)
}

/// The box of the points a measurement is drawn through, and the margin its line needs around them.
fn measured(d: &Dict) -> Option<([f64; 4], f64)> {
    let key: &[u8] = if d.name(b"Subtype") == Some(b"Line") { b"L" } else { b"Vertices" };
    let around = bounds(pair_points(d, key)?.into_iter())?;
    let line = border_width(d);
    let ends = line_endings_of(d).is_some_and(|ends| ends.iter().any(|e| ending_draws(*e)));
    Some((around, line / 2.0 + 1.0 + if ends { arrow_size(line) } else { 0.0 }))
}

/// Whether a figure has a place or a direction of its own: without one it is level above the annotation's rectangle.
pub(crate) fn placed(figure: &FigureStyle) -> bool {
    figure.angle != 0.0 || figure.turn != 0 || figure.offset.is_some()
}

fn middle_of(r: [f64; 4]) -> [f64; 2] {
    [f64::midpoint(r[0], r[2]), f64::midpoint(r[1], r[3])]
}

/// Where the figure `label` of `d`, written as `figure`, is.
fn box_of(d: &Dict, figure: &FigureStyle, label: &str) -> Option<FigureBox> {
    let (around, margin) = measured(d)?;
    let half = [text_width(label, figure.size).mul_add(0.5, figure.size * 0.15), figure.size * 0.55];
    let turn = f64::from(figure.turn);
    let middle = middle_of(around);
    let center = if let Some([dx, dy]) = figure.offset {
        [middle[0] + dx, middle[1] + dy]
    } else {
        let (sin, cos) = turn.to_radians().sin_cos();
        let (up, wide, high) = ([-sin, cos], around[2] - around[0], around[3] - around[1]);
        let edge = (up[0].abs() * wide + up[1].abs() * high) / 2.0;
        // Turned, it stands clear of the line by as much as it reaches down.
        let (lean, level) = figure.angle.to_radians().sin_cos();
        let lift = edge + margin + 2.0 + level.abs() * half[1] + lean.abs() * half[0];
        [middle[0] + up[0] * lift, middle[1] + up[1] * lift]
    };
    Some(FigureBox { center, half, angle: self::level(turn + figure.angle) })
}

/// The rectangle that holds a measurement and its figure `label`, once that has a place of its own.
pub fn figure_rect(d: &Dict, label: &str) -> Option<[f64; 4]> {
    let figure = style_of(d);
    placed(&figure).then(|| rect_with(d, &figure, label)).flatten()
}

fn rect_with(d: &Dict, figure: &FigureStyle, label: &str) -> Option<[f64; 4]> {
    let (around, margin) = measured(d)?;
    let base = grow(around, margin);
    let rect = if placed(figure) {
        let text = grow(bounds(box_of(d, figure, label)?.corners().into_iter())?, 1.0);
        [base[0].min(text[0]), base[1].min(text[1]), base[2].max(text[2]), base[3].max(text[3])]
    } else {
        let (middle, half) = (f64::midpoint(base[0], base[2]), width(label, figure.size) / 2.0);
        [base[0].min(middle - half), base[1], base[2].max(middle + half), base[3] + room(figure.size)]
    };
    finite(&rect).then_some(rect)
}

/// Make the rectangle of `d` hold its figure again after its line changed, when that has a place of its own.
pub(crate) fn refit(d: &mut Dict) {
    if figure_of(d).is_some()
        && let Some(rect) = label_of(d).and_then(|label| figure_rect(d, &label))
    {
        d.set(b"Rect".to_vec(), num_array(&rect));
    }
}

/// Where the text of `value` starts and which way it runs, as a text matrix, when the figure of `d` has a place of its own.
pub(crate) fn text_matrix(d: &Dict, value: &str) -> Option<[f64; 6]> {
    let figure = figure_of(d).filter(placed)?;
    let at = box_of(d, &figure, value)?;
    let (sin, cos) = at.angle.to_radians().sin_cos();
    let [x, y] = at.at(-text_width(value, figure.size) / 2.0, -0.35 * figure.size);
    Some([cos, sin, -sin, cos, x, y])
}

/// Where the figure of `d` is; `None` where it can't be moved.
fn box_in(d: &Dict) -> Option<FigureBox> {
    let (figure, label) = (figure_of(d)?, label_of(d)?);
    let mut found = box_of(d, &figure, &label)?;
    // One where it always was is placed by the rectangle, which another program may have made larger.
    if !placed(&figure) {
        let rect = four(&d.get(b"Rect")?.as_array()?.iter().filter_map(Object::as_f64).collect::<Vec<_>>())?;
        found.center = [f64::midpoint(rect[0], rect[2]), figure.size.mul_add(0.35, rect[3] - drop_of(figure.size))];
    }
    Some(found)
}

/// Where the figures of the measurements on `page` are, each by its position in `/Annots`. Those of locked measurements
/// are left out.
pub fn figures(doc: &Document, page: usize) -> Vec<(usize, FigureBox)> {
    let Ok(p) = page_ref(doc, page) else { return Vec::new() };
    let mut out = Vec::new();
    for (index, entry) in annots(doc, p).iter().enumerate() {
        let entry = doc.resolve(entry);
        let Some(d) = entry.as_dict().filter(|d| d.contains(b"PCMeasureValue")) else { continue };
        if annotation_flags(doc, d) & FLAG_LOCKED == 0
            && let Some(found) = box_in(&with_direct_values(doc, d))
        {
            out.push((index, found));
        }
    }
    out
}

fn change(doc: &mut Document, r: ObjRef, new: FigureStyle, meta: &Meta) -> Result<(), AnnotError> {
    unlocked(doc, r)?;
    let before = annot_dict(doc, r);
    let direct = with_direct_values(doc, &before);
    let rect = label_of(&direct).and_then(|label| rect_with(&direct, &new, &label));
    let rect = rect.ok_or_else(|| AnnotError::Invalid("the points of the measurement can't be read".into()))?;
    doc.update_dict(r, |d| {
        write_figure(d, new);
        d.set(b"Rect".to_vec(), num_array(&rect));
        touch(d, meta);
    })?;
    redraw_or_restore(doc, r, before)
}

fn measurement(doc: &mut Document, page: usize, index: usize) -> Result<(ObjRef, Dict, FigureStyle), AnnotError> {
    let (_, r) = annot_ref(doc, page, index)?;
    let d = with_direct_values(doc, &annot_dict(doc, r)).into_owned();
    let figure =
        figure_of(&d).ok_or_else(|| AnnotError::Invalid("only a measurement's value can be moved or turned, and a count has none".into()))?;
    Ok((r, d, figure))
}

/// Move the middle of a measurement's figure to `center` (user space), turn it to `angle` degrees anticlockwise from level on
/// the page as shown, or both. It keeps that place beside the measurement when that is moved or reshaped.
pub fn place_figure(
    doc: &mut Document,
    page: usize,
    index: usize,
    center: Option<[f64; 2]>,
    angle: Option<f64>,
    meta: &Meta,
) -> Result<(), AnnotError> {
    let (r, d, mut figure) = measurement(doc, page, index)?;
    if angle.is_some_and(|a| !a.is_finite()) || center.is_some_and(|c| !finite(&c)) {
        return Err(AnnotError::Invalid("invalid place for the measurement's value".into()));
    }
    let mut center = center;
    if let Some(angle) = angle {
        let turn = page_turn(doc, page);
        // One from before figures were level on turned pages turns about its middle.
        if center.is_none() && figure.offset.is_none() && figure.turn != turn {
            center = box_in(&d).map(|b| b.center);
        }
        (figure.angle, figure.turn) = (level(angle), turn);
    }
    if let Some(center) = center {
        let (around, _) = measured(&d).ok_or_else(|| AnnotError::Invalid("the points of the measurement can't be read".into()))?;
        let middle = middle_of(around);
        let offset = [center[0] - middle[0], center[1] - middle[1]];
        if offset.iter().any(|v| v.abs() > FARTHEST) {
            return Err(AnnotError::Invalid("the measurement's value would be off the page".into()));
        }
        figure.offset = Some(offset);
    }
    change(doc, r, figure, meta)
}

/// Put a measurement's figure back where new ones go: level above what is measured, on the page as it is shown now.
pub fn put_figure_back(doc: &mut Document, page: usize, index: usize, meta: &Meta) -> Result<(), AnnotError> {
    let (r, _, figure) = measurement(doc, page, index)?;
    change(doc, r, FigureStyle { angle: 0.0, turn: page_turn(doc, page), offset: None, ..figure }, meta)
}

/// How far `page` is shown turned clockwise.
fn page_turn(doc: &Document, page: usize) -> u16 {
    let turn = pdfcraft_model::page_at(doc, page).map_or(0, |p| p.rotation(doc).rem_euclid(360));
    u16::try_from(turn).unwrap_or(0)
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
