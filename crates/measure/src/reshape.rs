//! Moving the corners of an area or a volume that is already saved.
use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, Object};

use crate::{Extras, Kind, Measurement, Point, Result, Scale, cutouts, distance, invalid, open_polygon};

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
    if flat(points) {
        return Err(invalid("the corners lie on one line, so there is no area between them"));
    }
    let (w, h) = crate::page(doc, page)?.display_size(doc);
    let sheet = [crate::view_to_user(doc, page, [0.0, 0.0])?, crate::view_to_user(doc, page, [w, h])?];
    let off = |k: usize| {
        let of = |s: &[Point], pick: fn(f64, f64) -> f64, from: f64| s.iter().filter_map(|p| p.get(k)).copied().fold(from, pick);
        of(points, f64::max, f64::MIN) <= of(&sheet, f64::min, f64::MAX) || of(points, f64::min, f64::MAX) >= of(&sheet, f64::max, f64::MIN)
    };
    if off(0) || off(1) { Err(invalid("the area would be off the page")) } else { Ok(()) }
}

/// Whether an outline is a line and no area: narrower across than anybody could draw.
fn flat(points: &[Point]) -> bool {
    const NARROWEST: f64 = 1e-5;
    let longest = points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).fold(0.0, f64::max);
    cutouts::covered(points, &[points.to_vec()]).is_ok_and(|area| area <= longest * NARROWEST)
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
    // One that is smaller than its cut-outs has no place for them wherever it is.
    let largest = now.iter().map(size).try_fold(0.0, |most: f64, one| one.map(|one| most.max(one)))?;
    if outline != before && size(&outline.to_vec())? < largest {
        return Err(invalid("the area would be smaller than what is cut out of it"));
    }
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
/// shape that crosses itself or its cut-outs, that is flat or off the page, or `holes` that aren't as many as the cut-outs it
/// has, are refused.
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
    if let Some(given) = holes.map(<[_]>::len).filter(|given| *given != had.cutouts.len()) {
        let has = had.cutouts.len();
        let many = |n: usize| if n == 1 { format!("{n} cut-out") } else { format!("{n} cut-outs") };
        return Err(invalid(&format!("the area has {}, and outlines were given for {given}: give one for each, in order", many(has))));
    }
    let holes = holes.map_or_else(|| Ok(had.cutouts.clone()), |holes| moved(holes, &had.cutouts))?;
    clashes((&points, &holes), (open_polygon(&was), &had.cutouts))?;
    let extras = Extras { cutouts: holes, ..had };
    let info = crate::reading_with(kind, &points, &scale, &extras)?;
    if !extras.cutouts.is_empty() && info.area <= info.gross.unwrap_or(info.area) * 1e-9 {
        return Err(invalid("the cut-outs leave nothing of the area"));
    }
    // Its own scale is what the schedule has to find for it, also after a time wholly in a part with another. Where none of its
    // corners has that one, the scale found stays the one it was.
    let user_unit = crate::page(doc, page)?.user_unit(doc);
    let points = match starting_where(doc, page, &points, |set| is_own(&scale, set, user_unit))? {
        Some(points) => points,
        None => {
            let had = scale_found(doc, page, &was)?;
            starting_where(doc, page, &points, |set| set == had.as_ref())?.unwrap_or(points)
        }
    };
    pdfcraft_annot::set_measured_points(doc, page, index, &points, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    // The new box has no room for the caption yet.
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, 16.0) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)
}

/// Which point of a length its scale is looked up at, counted from 0, when that isn't the first: an area starts at another
/// corner instead, but a length has its direction.
const FROM: &[u8] = b"PCMeasureFrom";

/// After the measurement at `page` and `index` was moved as a whole: let its scale be found where its own is set, if one of its
/// points lies there. What isn't a measurement with a scale stays as it is.
pub fn keep_scale(doc: &mut Document, page: usize, index: usize) -> Result<()> {
    let Ok((r, d)) = crate::annot(doc, page, index) else { return Ok(()) };
    // A radius or a diameter is a length once it is moved off the points it was fitted to.
    let kind = match crate::claimed_kind(doc, &d) {
        Some(Kind::Distance | Kind::Radius | Kind::Diameter) => Kind::Distance,
        Some(kind @ (Kind::Perimeter | Kind::Area | Kind::Volume)) => kind,
        _ => return Ok(()),
    };
    let Some(Ok(own)) = d.get(b"Measure").map(|m| Scale::read(doc, m)) else { return Ok(()) };
    let Ok(points) = crate::vertices(doc, &d, kind) else { return Ok(()) };
    let changed = if kind.is_polygon() {
        let starting = starting_under(doc, page, points.clone(), &own)?;
        let numbers = || starting.iter().flatten().map(|v| Object::Real(*v)).collect();
        (starting != points).then(|| (crate::vertex_key(kind), Some(Object::Array(numbers()))))
    } else {
        let p = crate::page(doc, page)?;
        let (viewports, user_unit) = (crate::viewports(doc, &p), p.user_unit(doc));
        let owned = |at: Point| {
            crate::on_page(doc, &p, at) && crate::scale_point(doc, &p, &[at]).is_some_and(|at| is_own(&own, set_at(&viewports, at), user_unit))
        };
        let from = points.iter().position(|at| owned(*at)).filter(|from| *from > 0).and_then(|from| i64::try_from(from).ok());
        (from.is_some() || d.contains(FROM)).then_some((FROM, from.map(Object::Int)))
    };
    let Some((key, value)) = changed else { return Ok(()) };
    let set = |d: &mut Dict| match value {
        Some(value) => d.set(key.to_vec(), value),
        None => {
            d.remove(key);
        }
    };
    doc.update_dict(r, set).map_err(|e| invalid(&e.to_string()))
}

/// The points of the measurement `m`, whose annotation is `d`, from the one its scale is looked up at.
pub(crate) fn from_scale(doc: &Document, d: &Dict, m: &Measurement) -> Vec<Point> {
    let mut points = m.points.clone();
    if matches!(m.reading.kind, Kind::Distance | Kind::Perimeter)
        && let Some(from) = d.get(FROM).and_then(|n| doc.resolve(n).as_int()).and_then(|n| usize::try_from(n).ok())
        && from < points.len()
    {
        points.rotate_left(from);
    }
    points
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

/// Whether `set`, the scale set over a place (`None` for none), gives the figures that `own` does.
fn is_own(own: &Scale, set: Option<&Scale>, user_unit: f64) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= b.abs() * 1e-9;
    set.map_or_else(
        || crate::schedule::on_paper(own, user_unit),
        |set| {
            let lengths =
                near(own.x * own.distance_factor, set.x * set.distance_factor) && near(own.y * own.distance_factor, set.y * set.distance_factor);
            lengths
                && near(own.x * own.y * own.area_factor, set.x * set.y * set.area_factor)
                && (&own.unit, &own.area_unit) == (&set.unit, &set.area_unit)
        },
    )
}

/// The outline `points` starting at a corner on the page with its own scale `own` set over it, so that the schedule and
/// [`crate::rescale`], which go by where an area starts, find that one for it. As it is where no corner has it.
pub(crate) fn starting_under(doc: &Document, page: usize, points: Vec<Point>, own: &Scale) -> Result<Vec<Point>> {
    let user_unit = crate::page(doc, page)?.user_unit(doc);
    Ok(starting_where(doc, page, &points, |set| is_own(own, set, user_unit))?.unwrap_or(points))
}

/// The outline `points` starting at a corner on the page where the scale that is set `fits` (`None` for no scale), or `None`
/// when it has no such corner.
fn starting_where(doc: &Document, page: usize, points: &[Point], fits: impl Fn(Option<&Scale>) -> bool) -> Result<Option<Vec<Point>>> {
    let p = crate::page(doc, page)?;
    let viewports = crate::viewports(doc, &p);
    let under = |at: Option<Point>| at.is_some_and(|at| fits(set_at(&viewports, at)));
    if under(crate::scale_point(doc, &p, points)) {
        return Ok(Some(points.to_vec()));
    }
    let open = open_polygon(points);
    let Some(first) = open.iter().position(|corner| crate::on_page(doc, &p, *corner) && under(crate::scale_point(doc, &p, &[*corner]))) else {
        return Ok(None);
    };
    // The first corner again at the end is one corner, and not where it starts any more.
    let mut points = open.to_vec();
    points.rotate_left(first);
    Ok(Some(points))
}

/// The cut-outs `holes` with the corners that weren't moved exactly where `had` has them.
fn moved(holes: &[Vec<Point>], had: &[Vec<Point>]) -> Result<Vec<Vec<Point>>> {
    let holes: Vec<Vec<Point>> =
        holes.iter().enumerate().map(|(i, h)| open_polygon(&still(h, had.get(i).map_or(&[], Vec::as_slice))).to_vec()).collect();
    if holes.iter().zip(had).any(|(new, old)| new != old && crosses(new)) {
        return Err(invalid("a corner can't go there: the sides of the cut-out would cross"));
    }
    if holes.iter().any(|new| !had.contains(new) && flat(new)) {
        return Err(invalid("the corners of the cut-out lie on one line, so there is nothing to cut out"));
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
