//! Counts, volumes, deducted areas, totals by layer, and recalculating saved measurements after
//! the drawing scale changes.
//!
//! ISO 32000-2 §12.5.6.9 names no intent for a count or a volume, so each is recognised by
//! `/PCMeasureKind`. A volume is also a `/PolygonDimension` with its `/Measure`, so a reader that
//! knows no volumes shows the area it is measured over.
use std::collections::BTreeMap;

use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use serde::Serialize;

use crate::length::LengthUnit;
use crate::{
    Kind, Listing, MAX_POINTS, Measurement, Point, Reading, Result, Scale, angle, cutouts, format_value, invalid, nums, open_polygon, scale_for,
};

const COUNT: &str = "Count";
const VOLUME: &str = "Volume";
const DEPTH_KEY: &[u8] = b"PCMeasureDepth";
const DEDUCT_KEY: &[u8] = b"PCMeasureDeduct";

/// How wide a count's dots are drawn, in points, unless a style says otherwise.
pub const COUNT_DOT: f64 = 9.0;

/// What an area or a volume is measured with besides its boundary.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Extras {
    /// A volume's depth, in the scale's distance unit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// Taken away from its layer's total, as an opening in a wall or a stair in a floor is: its
    /// value is below zero.
    pub deduct: bool,
    /// The outlines, in user space, of what is cut out of the area: columns, cores, risers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<Vec<Point>>,
}

impl Extras {
    pub(crate) fn validate(&self, kind: Kind) -> Result<()> {
        match self.depth {
            None if kind == Kind::Volume => return Err(invalid("a volume needs a depth")),
            Some(_) if kind != Kind::Volume => return Err(invalid("only a volume has a depth")),
            Some(d) if !d.is_finite() || !(1e-9..=1e9).contains(&d) => return Err(invalid("a depth must be a positive number")),
            _ => {}
        }
        if self.deduct && !kind.is_polygon() {
            return Err(invalid("only an area or a volume can be deducted"));
        }
        if !self.cutouts.is_empty() && !kind.is_polygon() {
            return Err(invalid("only an area or a volume can have parts cut out of it"));
        }
        cutouts::validate(&self.cutouts)
    }

    pub(crate) fn read(doc: &Document, d: &Dict, kind: Kind) -> Result<Self> {
        if !kind.is_polygon() {
            return Ok(Self::default());
        }
        let extras = Self {
            depth: if kind == Kind::Volume { d.get(DEPTH_KEY).and_then(|o| doc.resolve(o).as_f64()) } else { None },
            deduct: d.get(DEDUCT_KEY).is_some_and(|o| matches!(*doc.resolve(o), Object::Bool(true))),
            cutouts: cutouts::read(doc, d)?,
        };
        extras.validate(kind)?;
        Ok(extras)
    }

    /// `area`, a reading of the boundary `points`, as the area or volume this makes of it. A volume still
    /// without a depth reads as nothing.
    pub(crate) fn apply(&self, kind: Kind, scale: &Scale, points: &[Point], mut area: Reading) -> Result<Reading> {
        area.kind = kind;
        if !self.cutouts.is_empty() {
            let cut = cutouts::covered(open_polygon(points), &self.cutouts)? * scale.x * scale.y * scale.area_factor;
            area.gross = Some(area.area);
            area.area = (area.area - cut).max(0.0);
            area.value = area.area;
            area.label = format_value(scale, area.area, true);
        }
        let sign = if self.deduct { -1.0 } else { 1.0 };
        if kind == Kind::Volume {
            let base = area.area / scale.area_factor * scale.distance_factor * scale.distance_factor;
            area.value = base * self.depth.unwrap_or_default() * sign;
            area.unit = format!("{}^3", scale.unit);
            area.label = format!("{:.*} {}", usize::from(scale.precision), area.value, superscript(&area.unit));
        } else if self.deduct {
            area.value = -area.value;
            area.label = format!("-{}", format_value(scale, area.area, true));
        }
        if !area.value.is_finite() {
            return Err(invalid("measurement overflows its scale"));
        }
        Ok(area)
    }
}

/// A unit as it is shown: "m²" for the "m^2" a scale is saved with.
pub(crate) fn superscript(unit: &str) -> String {
    unit.replace("^2", "²").replace("^3", "³")
}

pub(crate) fn write(d: &mut Dict, kind: Kind, extras: &Extras) {
    match kind {
        Kind::Count => d.set(angle::KIND_KEY.to_vec(), Object::name(COUNT)),
        Kind::Volume => d.set(angle::KIND_KEY.to_vec(), Object::name(VOLUME)),
        _ => {}
    }
    if let Some(depth) = extras.depth {
        d.set(DEPTH_KEY.to_vec(), Object::Real(depth));
    }
    if extras.deduct {
        d.set(DEDUCT_KEY.to_vec(), Object::Bool(true));
    }
    cutouts::write(d, &extras.cutouts);
}

/// The count or volume an annotation is marked as.
pub(crate) fn claimed(doc: &Document, d: &Dict) -> Option<Kind> {
    let kind = doc.resolve(d.get(angle::KIND_KEY)?);
    let subtype = doc.resolve(d.get(b"Subtype")?);
    match (kind.as_name()?, subtype.as_name()?) {
        (b"Count", b"Ink") => Some(Kind::Count),
        (b"Volume", b"Polygon") => Some(Kind::Volume),
        _ => None,
    }
}

pub(crate) fn count(points: &[Point]) -> Result<Reading> {
    let value = u32::try_from(points.len()).map(f64::from).map_err(|_| invalid("too many points"))?;
    Ok(Reading {
        kind: Kind::Count,
        value,
        unit: "count".into(),
        label: format!("Count: {value}"),
        delta_x: 0.0,
        delta_y: 0.0,
        angle: 0.0,
        length: 0.0,
        area: 0.0,
        circle: None,
        gross: None,
    })
}

/// A count's points: where each stroke of its ink list starts.
pub(crate) fn counted(doc: &Document, strokes: &[Object]) -> Result<Vec<Point>> {
    if strokes.len() > MAX_POINTS {
        return Err(invalid("a count has too many points"));
    }
    strokes
        .iter()
        .map(|s| {
            let s = doc.resolve(s);
            let at = |i: usize| s.as_array().and_then(|a| a.get(i)).and_then(|v| doc.resolve(v).as_f64());
            at(0).zip(at(1)).map(|(x, y)| [x, y]).ok_or_else(|| invalid("invalid count point"))
        })
        .collect()
}

/// What the measurements of one kind on one layer add up to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Total {
    /// `None` for measurements on no layer.
    pub layer: Option<String>,
    pub kind: Kind,
    /// How many measurements it adds up; `value` is how many points for a count.
    pub measurements: usize,
    pub value: f64,
    pub unit: String,
    /// `value` in the unit a surveyor reads beside it: ft² for m², m for ft, and the reverse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub converted: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub converted_unit: Option<String>,
}

const FEET_PER_METRE: f64 = 1.0 / 0.3048;

/// `value` of `unit` in the other system.
fn converted(value: f64, unit: &str) -> Option<(f64, &'static str)> {
    let (base, power) = match unit.split_once('^') {
        Some((base, "2")) => (base, 2),
        Some((base, "3")) => (base, 3),
        Some(_) => return None,
        None => (unit, 1),
    };
    let (metres, to_feet) = match base {
        "mm" => (0.001, true),
        "cm" => (0.01, true),
        "m" => (1.0, true),
        "in" => (0.0254, false),
        "ft" => (0.3048, false),
        "yd" => (0.9144, false),
        _ => return None,
    };
    let factor: f64 = if to_feet { metres * FEET_PER_METRE } else { metres };
    let unit = match (to_feet, power) {
        (true, 1) => "ft",
        (true, 2) => "ft^2",
        (true, _) => "ft^3",
        (false, 1) => "m",
        (false, 2) => "m^2",
        (false, _) => "m^3",
    };
    Some((value * factor.powi(power), unit))
}

/// The measurements added up by layer, kind and unit, in that order, those on no layer first.
/// Deducted areas and volumes are taken away. Angles, radii and diameters add up to nothing useful,
/// so they have no total.
pub fn totals(measurements: &[Measurement]) -> Vec<Total> {
    let mut sums: BTreeMap<(Option<&str>, &str, &str), Total> = BTreeMap::new();
    for m in measurements {
        let kind = m.reading.kind;
        if matches!(kind, Kind::Angle | Kind::Radius | Kind::Diameter) {
            continue;
        }
        let total = sums.entry((m.layer.as_deref(), kind.name(), &m.reading.unit)).or_insert_with(|| Total {
            layer: m.layer.clone(),
            kind,
            measurements: 0,
            value: 0.0,
            unit: m.reading.unit.clone(),
            converted: None,
            converted_unit: None,
        });
        total.measurements += 1;
        total.value += m.reading.value;
    }
    let mut out: Vec<Total> = sums.into_values().collect();
    for t in &mut out {
        if let Some((value, unit)) = converted(t.value, &t.unit) {
            t.converted = Some(value);
            t.converted_unit = Some(unit.into());
        }
    }
    out
}

/// [`totals`] as spreadsheet-safe CSV.
pub fn totals_csv(measurements: &[Measurement]) -> String {
    let mut out = "Layer,Type,Measurements,Total,Unit,Converted,Converted unit\r\n".to_string();
    for t in totals(measurements) {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\r\n",
            crate::csv_field(t.layer.as_deref().unwrap_or_default()),
            t.kind.name(),
            t.measurements,
            t.value,
            crate::csv_field(&t.unit),
            t.converted.map(|v| v.to_string()).unwrap_or_default(),
            crate::csv_field(t.converted_unit.as_deref().unwrap_or_default()),
        ));
    }
    out
}

/// A length of one unit in another, or `None` when either is not a unit of length.
fn unit_factor(from: &str, to: &str) -> Option<f64> {
    if from == to {
        return Some(1.0);
    }
    let metres = |u: &str| LengthUnit::from_label(u).map(LengthUnit::metres);
    Some(metres(from)? / metres(to)?)
}

/// ISO 32000-2 Table 167: ReadOnly, Locked and LockedContents.
const LOCKED: i64 = 64 | 128 | 512;

/// Recalculate the measurements on `page` (every page with `None`) with the scale now in force
/// where each starts (a length that was moved: in the part it is from, if a point of it lies there), and draw their new values. Counts and angles have no scale, and locked
/// measurements and ones that can't be read stay as they are. Returns how many changed.
pub fn rescale(doc: &mut Document, page: Option<usize>, meta: &Meta) -> Result<usize> {
    let Listing { measurements, .. } = crate::list(doc);
    let mut changed = 0;
    for m in measurements {
        if page.is_some_and(|p| p != m.page) || matches!(m.reading.kind, Kind::Angle | Kind::Count) {
            continue;
        }
        if m.points.is_empty() {
            continue;
        }
        let Ok((r, d)) = crate::annot(doc, m.page, m.index) else { continue };
        let scale = scale_for(doc, m.page, &crate::reshape::from_scale(doc, &d, m.reading.kind, &m.points))?;
        if scale == m.scale {
            continue;
        }
        if locked(doc, &d) {
            continue;
        }
        // One another program made keeps the appearance it came with, which shows its old value.
        if !d.contains(b"PCMeasureValue") && d.contains(b"AP") {
            continue;
        }
        let (info, extras) = under(&m, &scale)?;
        restate(doc, (r, d), &info, &scale, &extras, meta)?;
        changed += 1;
    }
    Ok(changed)
}

/// What a measurement reads with `scale` in place of its own, and what else it is measured with then.
pub(crate) fn under(m: &Measurement, scale: &Scale) -> Result<(Reading, Extras)> {
    let mut extras = m.extras.clone();
    // A depth stays the same length when the new scale counts in another unit.
    if let Some(depth) = extras.depth {
        let factor = unit_factor(&m.scale.unit, &scale.unit).ok_or_else(|| invalid("a volume's depth can't be converted to the new scale's unit"))?;
        extras.depth = Some(depth * factor);
    }
    Ok((crate::reading_with(m.reading.kind, &m.points, scale, &extras)?, extras))
}

/// Whether an annotation is kept from being changed.
pub(crate) fn locked(doc: &Document, d: &Dict) -> bool {
    d.get(b"F").and_then(|f| doc.resolve(f).as_int()).is_some_and(|f| f & LOCKED != 0)
}

/// Save what a measurement now reads, with the scale and extras it reads with, and draw it again.
pub(crate) fn restate(doc: &mut Document, (r, mut d): (ObjRef, Dict), info: &Reading, scale: &Scale, extras: &Extras, meta: &Meta) -> Result<()> {
    write(&mut d, info.kind, extras);
    if d.get(b"Measure").and_then(|m| Scale::read(doc, m).ok()).as_ref() != Some(scale) {
        crate::reshape::settled(&mut d);
    }
    d.set(b"Measure".to_vec(), Object::Dict(scale.dictionary()?));
    relabel(doc, (r, d), &info.label, meta)
}

/// Save `label` as what a measurement now reads, and draw it again.
pub(crate) fn relabel(doc: &mut Document, (r, mut d): (ObjRef, Dict), label: &str, meta: &Meta) -> Result<()> {
    // The comment's text is the value until somebody writes their own.
    let old = crate::text(doc, &d, b"PCMeasureValue");
    if old.is_empty() || crate::text(doc, &d, b"Contents") == old {
        d.set(b"Contents".to_vec(), PdfString::text(label));
        d.remove(b"RC");
    }
    d.set(b"PCMeasureValue".to_vec(), PdfString::text(label));
    // One another program made has no room for the caption yet.
    if let Some(rect) = widened(doc, &d, label, if old.is_empty() { pdfcraft_annot::figure_room(&d) } else { 0.0 }) {
        d.set(b"Rect".to_vec(), rect);
    }
    if let Some(date) = &meta.date {
        d.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
    }
    doc.update_dict(r, |target| *target = d).map_err(|e| invalid(&e.to_string()))?;
    pdfcraft_annot::set_appearance(doc, r)?;
    Ok(())
}

/// An annotation's rectangle, wide enough for the caption `label` and `above` taller.
pub(crate) fn widened(doc: &Document, d: &Dict, label: &str, above: f64) -> Option<Object> {
    // A figure moved or turned by hand has its own place beside what is measured.
    if let Some(rect) = pdfcraft_annot::figure_rect(d, label) {
        return Some(nums(rect));
    }
    let rect = doc.resolve(d.get(b"Rect")?);
    let v: Vec<f64> = rect.as_array()?.iter().map(Object::as_f64).collect::<Option<_>>()?;
    let [x0, y0, x1, y1] = v.as_slice() else { return None };
    let half = pdfcraft_annot::figure_width(d, label) / 2.0;
    let cx = (x0 + x1) * 0.5;
    Some(nums([x0.min(cx - half), *y0, x1.max(cx + half), y1 + above]))
}
