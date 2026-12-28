//! Moving the corners of an area or a volume that is already saved.
use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document};

use crate::{Extras, Kind, Point, Result, Scale, cutouts, distance, invalid, open_polygon};

/// Points this close to where they were haven't been moved: a view keeps them less exactly than the file does.
const STILL: f64 = 0.002;

/// The kind of the measurement `d`, if its corners can be moved.
fn shaped(doc: &Document, d: &Dict) -> Option<crate::Kind> {
    crate::claimed_kind(doc, d).filter(|k| k.is_polygon()).filter(|_| d.contains(b"Measure"))
}

/// Whether the annotation at `page` and `index` is an area or a volume, whose corners [`set_outline`] moves.
pub fn is_shaped(doc: &Document, page: usize, index: usize) -> bool {
    crate::annot(doc, page, index).is_ok_and(|(_, d)| shaped(doc, &d).is_some())
}

/// Refuse a shape whose area would be nonsense, or that nobody could see.
fn sound(doc: &Document, page: usize, kind: Kind, points: &[Point]) -> Result<()> {
    crate::check_points(points)?;
    if points.len() < 3 {
        return Err(invalid("too few points: an area needs at least three corners"));
    }
    if crosses(points) {
        return Err(invalid("a corner can't go there: the sides of the area would cross"));
    }
    crate::validate_geometry(kind, points)?;
    let (w, h) = crate::page(doc, page)?.display_size(doc);
    let sheet = [crate::view_to_user(doc, page, [0.0, 0.0])?, crate::view_to_user(doc, page, [w, h])?];
    let off = |k: usize| {
        let of = |s: &[Point], pick: fn(f64, f64) -> f64, from: f64| s.iter().filter_map(|p| p.get(k)).copied().fold(from, pick);
        of(points, f64::max, f64::MIN) <= of(&sheet, f64::min, f64::MAX) || of(points, f64::min, f64::MAX) >= of(&sheet, f64::max, f64::MIN)
    };
    if off(0) || off(1) { Err(invalid("the area would be off the page")) } else { Ok(()) }
}

/// Whether two sides of an outline that aren't neighbours meet.
fn crosses(points: &[Point]) -> bool {
    let n = points.len();
    let side = |i: usize| points.get(i).copied().zip(points.get((i + 1) % n).copied());
    (0..n).any(|i| {
        (i + 2..n).filter(|j| i > 0 || j + 1 < n).any(|j| {
            let (Some((a, b)), Some((c, d))) = (side(i), side(j)) else { return false };
            crate::snap::intersection(a, b, c, d).is_some()
        })
    })
}

/// What the cut-outs `now` of `outline` run into that `was`, those before in the outline before, didn't already.
fn clashes((outline, now): (&[Point], &[Vec<Point>]), (before, was): (&[Point], &[Vec<Point>])) -> Result<()> {
    const PART: f64 = 1e-6;
    let size = |ring: &Vec<Point>| cutouts::covered(ring, std::slice::from_ref(ring));
    let past = |outline: &[Point], hole: &Vec<Point>| {
        Ok::<_, crate::MeasureError>(cutouts::covered(outline, std::slice::from_ref(hole))? < size(hole)? * (1.0 - PART))
    };
    let over =
        |a: &Vec<Point>, b: &Vec<Point>| Ok::<_, crate::MeasureError>(cutouts::covered(a, std::slice::from_ref(b))? > size(a)?.min(size(b)?) * PART);
    for (i, hole) in now.iter().enumerate() {
        if past(outline, hole)? && !was.get(i).map_or(Ok(false), |h| past(before, h))? {
            return Err(invalid("a corner can't go there: what is cut out would run past the edge of the area"));
        }
        for (j, other) in now.iter().enumerate().skip(i.saturating_add(1)) {
            let already = was.get(i).zip(was.get(j)).map_or(Ok(false), |(a, b)| over(a, b))?;
            if over(hole, other)? && !already {
                return Err(invalid("a corner can't go there: the cut-outs would run into each other"));
            }
        }
    }
    Ok(())
}

/// Give the area or volume at `page` and `index` the corners `points` (user space), and work its value out again. What is
/// cut out of it stays where it is unless `holes` moves it too, and its scale, depth, description, layer and look stay. A
/// shape that crosses itself or its cut-outs, or that is off the page, is refused.
pub fn set_outline(doc: &mut Document, page: usize, index: usize, points: &[Point], holes: Option<&[Vec<Point>]>, meta: &Meta) -> Result<()> {
    let (_, d) = crate::annot(doc, page, index)?;
    let kind = shaped(doc, &d).ok_or_else(|| invalid("only an area or a volume has corners to move"))?;
    if crate::extras::locked(doc, &d) {
        return Err(invalid("the measurement is locked"));
    }
    let scale = Scale::read(doc, d.get(b"Measure").ok_or_else(|| invalid("measurement has no scale"))?)?;
    let was = crate::vertices(doc, &d, kind)?;
    let mut points = still(points, &was);
    // One saved with its first corner again at the end has that corner twice: both go where either went.
    if open_polygon(&was).len() < was.len()
        && points.len() == was.len()
        && let Some(end) = points.pop()
        && let (Some(first), Some(old)) = (points.first_mut(), was.first())
        && *first == *old
    {
        *first = end;
    }
    let points = open_polygon(&points).to_vec();
    sound(doc, page, kind, &points)?;
    let had = Extras::read(doc, &d, kind)?;
    let holes = holes.map_or_else(|| Ok(had.cutouts.clone()), |holes| moved(holes, &had.cutouts))?;
    clashes((&points, &holes), (open_polygon(&was), &had.cutouts))?;
    let extras = Extras { cutouts: holes, ..had };
    let info = crate::reading_with(kind, &points, &scale, &extras)?;
    if !extras.cutouts.is_empty() && info.area <= info.gross.unwrap_or(info.area) * 1e-9 {
        return Err(invalid("the cut-outs leave nothing of the area"));
    }
    // The scale found for it stays the one it had, also where the corner that was looked up has moved.
    let had = scale_found(doc, page, &was)?;
    let points = starting_under(doc, page, points, had.as_ref())?;
    pdfcraft_annot::set_measured_points(doc, page, index, &points, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    // The new box has no room for the caption yet.
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, 16.0) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)
}

/// The scale that is set where [`crate::scale_for`] looks for the one of `points`.
fn scale_found(doc: &Document, page: usize, points: &[Point]) -> Result<Option<Scale>> {
    let p = crate::page(doc, page)?;
    let at = crate::scale_point(doc, &p, points);
    Ok(at.and_then(|at| set_at(&crate::viewports(doc, &p), at).cloned()))
}

fn set_at(viewports: &[crate::Viewport], at: Point) -> Option<&Scale> {
    viewports.iter().find(|(b, _)| crate::within(b, at)).and_then(|(_, scale)| scale.as_ref())
}

/// The outline `points` starting at a corner on the page where `scale` is what is set (`None` for no scale), so that the
/// schedule and [`crate::rescale`], which go by where an area starts, find that one for it. As it is where none is.
pub(crate) fn starting_under(doc: &Document, page: usize, mut points: Vec<Point>, scale: Option<&Scale>) -> Result<Vec<Point>> {
    /// A corner on the page is looked up this close to where it is.
    const THERE: f64 = 0.03;
    if scale_found(doc, page, &points)?.as_ref() == scale {
        return Ok(points);
    }
    let p = crate::page(doc, page)?;
    let viewports = crate::viewports(doc, &p);
    let under = |corner: &Point| {
        let at = crate::scale_point(doc, &p, std::slice::from_ref(corner));
        at.is_some_and(|at| distance(at, *corner) <= THERE && set_at(&viewports, at) == scale)
    };
    let first = open_polygon(&points).iter().position(under).unwrap_or(0);
    if first > 0 {
        // The first corner again at the end is one corner, and not where it starts any more.
        points.truncate(open_polygon(&points).len());
        points.rotate_left(first);
    }
    Ok(points)
}

/// The cut-outs `holes` with the corners that weren't moved exactly where `had` has them.
fn moved(holes: &[Vec<Point>], had: &[Vec<Point>]) -> Result<Vec<Vec<Point>>> {
    let holes: Vec<Vec<Point>> =
        holes.iter().enumerate().map(|(i, h)| open_polygon(&still(h, had.get(i).map_or(&[], Vec::as_slice))).to_vec()).collect();
    if holes.iter().zip(had).any(|(new, old)| new != old && crosses(new)) {
        return Err(invalid("a corner can't go there: the sides of the cut-out would cross"));
    }
    cutouts::validate(&holes)?;
    Ok(holes)
}

/// [`cutouts::set_cutouts`] with the corners that weren't moved exactly where they were. Moving them over the edge or over
/// another cut-out is refused; a new one may be put there.
pub fn set_holes(doc: &mut Document, page: usize, index: usize, holes: &[Vec<Point>], meta: &Meta) -> Result<()> {
    let (_, d) = crate::annot(doc, page, index)?;
    let had = cutouts::read(doc, &d)?;
    let holes = moved(holes, &had)?;
    // As many as before are the same ones with corners moved.
    if holes.len() == had.len()
        && let Some(kind) = shaped(doc, &d)
    {
        let points = crate::vertices(doc, &d, kind)?;
        clashes((open_polygon(&points), &holes), (open_polygon(&points), &had))?;
    }
    cutouts::set_cutouts(doc, page, index, &holes, meta)
}

fn still(points: &[Point], was: &[Point]) -> Vec<Point> {
    if points.len() != was.len() {
        return points.to_vec();
    }
    points.iter().zip(was).map(|(new, old)| if distance(*new, *old) <= STILL { *old } else { *new }).collect()
}
