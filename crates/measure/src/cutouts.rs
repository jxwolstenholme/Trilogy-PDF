//! Parts cut out of an area or a volume, such as columns, cores and risers in a floor.
//!
//! ISO 32000-2 §12.5.6.9 gives a polygon one outline, so the cut-outs are kept beside it in a
//! private key. What is taken away is the part of the boundary they cover: a cut-out that runs past
//! the edge, or over another one, is never taken away twice or for more than is there.
use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, Object};

use crate::{Extras, Kind, MAX_POINTS, Point, Result, Scale, check_points, invalid, nums, open_polygon, snap, validate_geometry};

const KEY: &[u8] = b"PCMeasureCutouts";

pub(crate) fn validate(cutouts: &[Vec<Point>]) -> Result<()> {
    if cutouts.iter().map(Vec::len).sum::<usize>() > MAX_POINTS {
        return Err(invalid("the cut-outs of a measurement have too many points"));
    }
    cutouts.iter().try_for_each(|c| {
        check_points(c)?;
        validate_geometry(Kind::Area, c).map_err(|e| invalid(&format!("a cut-out can't be used: {e}")))
    })
}

/// How many points the cut-outs saved in `d` have, without reading them.
pub(crate) fn saved_points(doc: &Document, d: &Dict) -> usize {
    let Some(o) = d.get(KEY) else { return 0 };
    let all = doc.resolve(o);
    let mut points = 0usize;
    for ring in all.as_array().into_iter().flatten().take(MAX_POINTS) {
        points = points.saturating_add(doc.resolve(ring).as_array().map_or(1, |a| a.len() / 2));
        if points > MAX_POINTS {
            break;
        }
    }
    points.min(MAX_POINTS)
}

pub(crate) fn read(doc: &Document, d: &Dict) -> Result<Vec<Vec<Point>>> {
    let Some(o) = d.get(KEY) else { return Ok(Vec::new()) };
    let bad = || invalid("invalid cut-out");
    let all = doc.resolve(o);
    let rings = all.as_array().ok_or_else(bad)?;
    let mut left = MAX_POINTS;
    rings
        .iter()
        .map(|ring| {
            let ring = doc.resolve(ring);
            let ring = ring.as_array().filter(|a| !a.is_empty() && a.len().is_multiple_of(2)).ok_or_else(bad)?;
            left = left.checked_sub(ring.len() / 2).ok_or_else(bad)?;
            let v: Vec<f64> = ring.iter().map(|n| doc.resolve(n).as_f64().ok_or_else(bad)).collect::<Result<_>>()?;
            Ok(v.as_chunks::<2>().0.to_vec())
        })
        .collect()
}

pub(crate) fn write(d: &mut Dict, cutouts: &[Vec<Point>]) {
    if cutouts.is_empty() {
        d.remove(KEY);
    } else {
        d.set(KEY.to_vec(), Object::Array(cutouts.iter().map(|c| nums(c.iter().flatten().copied())).collect()));
    }
}

/// Whether `at` is inside the outline.
pub fn contains(outline: &[Point], at: Point) -> bool {
    edges(outline).filter(|(a, b)| (a[1] > at[1]) != (b[1] > at[1]) && at[0] < x_at(*a, *b, at[1])).count() % 2 == 1
}

fn edges(outline: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    outline.iter().copied().zip(outline.iter().copied().cycle().skip(1)).take(outline.len())
}

/// Where the line through `a` and `b`, which is not level, is at height `y`.
fn x_at(a: Point, b: Point, y: f64) -> f64 {
    a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1]))
}

/// An edge from its lower to its upper end, and the outline it is of: 0 for the boundary.
struct Edge {
    outline: usize,
    low: Point,
    high: Point,
}

/// How much of `boundary`, in square user units, the cut-outs cover together.
///
/// Between two heights at which nothing starts, ends or crosses, every edge is straight and keeps its
/// place in the row, so the covered width halfway up, times the height, is exact.
pub fn covered(boundary: &[Point], cutouts: &[Vec<Point>]) -> Result<f64> {
    let mut all: Vec<Edge> = Vec::new();
    for (outline, points) in std::iter::once(boundary).chain(cutouts.iter().map(Vec::as_slice)).enumerate() {
        check_points(points)?;
        all.extend(edges(points).filter(|(a, b)| a[1] != b[1]).map(|(a, b)| {
            let (low, high) = if a[1] < b[1] { (a, b) } else { (b, a) };
            Edge { outline, low, high }
        }));
    }
    all.sort_by(|a, b| a.low[1].total_cmp(&b.low[1]));
    // Outlines somebody drew cross in few places; a file built to cross everywhere is refused.
    let mut budget = all.len().saturating_mul(all.len()).saturating_mul(16).saturating_add(10_000);
    let mut spend = |n: usize| -> Result<()> {
        budget = budget.checked_sub(n).ok_or_else(|| invalid("the cut-outs cross too often to measure"))?;
        Ok(())
    };
    let mut heights: Vec<f64> = all.iter().flat_map(|e| [e.low[1], e.high[1]]).collect();
    for (i, a) in all.iter().enumerate() {
        for b in all.iter().skip(i + 1).take_while(|b| b.low[1] < a.high[1]) {
            if let Some(at) = snap::intersection(a.low, a.high, b.low, b.high) {
                heights.push(at[1]);
            }
        }
    }
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    let mut coming = all.iter().peekable();
    let mut row: Vec<&Edge> = Vec::new();
    let mut inside = vec![false; cutouts.len().saturating_add(1)];
    let mut area = 0.0;
    for band in heights.windows(2) {
        let [from, to] = band else { continue };
        row.retain(|e| e.high[1] > *from);
        while let Some(e) = coming.next_if(|e| e.low[1] <= *from) {
            row.push(e);
        }
        spend(row.len().saturating_add(1))?;
        let middle = from + (to - from) * 0.5;
        let mut across: Vec<(f64, usize)> = row.iter().map(|e| (x_at(e.low, e.high, middle), e.outline)).collect();
        across.sort_by(|a, b| a.0.total_cmp(&b.0));
        inside.fill(false);
        let mut cuts = 0usize;
        let mut last = 0.0;
        let mut width = 0.0;
        for (x, outline) in across {
            if cuts > 0 && inside.first() == Some(&true) {
                width += x - last;
            }
            last = x;
            if let Some(on) = inside.get_mut(outline) {
                *on = !*on;
                if outline > 0 {
                    cuts = if *on { cuts.saturating_add(1) } else { cuts.saturating_sub(1) };
                }
            }
        }
        area += width * (to - from);
    }
    if area.is_finite() { Ok(area) } else { Err(invalid("the cut-outs are too large to measure")) }
}

/// Make `cutouts` (outlines in user space) the parts cut out of the area or volume at `page` and
/// `index`, in place of those it has, and work its value out again. None puts it back whole. A new
/// one has to cover some of the area, and something of the area has to be left.
pub fn set_cutouts(doc: &mut Document, page: usize, index: usize, cutouts: &[Vec<Point>], meta: &Meta) -> Result<()> {
    let (r, d) = crate::annot(doc, page, index)?;
    let kind =
        crate::claimed_kind(doc, &d).filter(|k| k.is_polygon()).ok_or_else(|| invalid("only an area or a volume can have parts cut out of it"))?;
    if crate::extras::locked(doc, &d) {
        return Err(invalid("the measurement is locked"));
    }
    let scale = Scale::read(doc, d.get(b"Measure").ok_or_else(|| invalid("measurement has no scale"))?)?;
    let points = crate::vertices(doc, &d, kind)?;
    let boundary = open_polygon(&points);
    let had = Extras::read(doc, &d, kind)?;
    let cutouts: Vec<Vec<Point>> = cutouts.iter().map(|c| open_polygon(c).to_vec()).collect();
    validate(&cutouts)?;
    for new in cutouts.iter().filter(|c| !had.cutouts.contains(c)) {
        if covered(boundary, std::slice::from_ref(new))? <= 1e-6 {
            return Err(invalid("the cut-out is outside the area"));
        }
    }
    let extras = Extras { cutouts, ..had };
    let info = crate::reading_with(kind, &points, &scale, &extras)?;
    if info.area <= info.gross.unwrap_or(info.area) * 1e-9 {
        return Err(invalid("the cut-outs leave nothing of the area"));
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)
}
