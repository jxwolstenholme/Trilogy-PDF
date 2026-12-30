//! Moving the points of a measurement that is already saved.
use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, Object};

use crate::{Extras, Kind, MeasureError, Point, Result, Scale, angle, cutouts, distance, invalid, open_polygon};

/// Points this close to where they were haven't been moved: a view keeps them less exactly than the file does.
const STILL: f64 = 0.002;

/// The kind of the measurement `d`, if its corners can be moved.
fn shaped(doc: &Document, d: &Dict) -> Option<crate::Kind> {
    crate::claimed_kind(doc, d).filter(|k| k.is_polygon()).filter(|_| d.contains(b"Measure"))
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
    on_sheet(doc, page, points, "the area would be off the page")
}

/// Refuse, saying `off_page`, points of which nothing would be seen on the page.
fn on_sheet(doc: &Document, page: usize, points: &[Point], off_page: &str) -> Result<()> {
    let (w, h) = crate::page(doc, page)?.display_size(doc);
    let sheet = [crate::view_to_user(doc, page, [0.0, 0.0])?, crate::view_to_user(doc, page, [w, h])?];
    let off = |k: usize| {
        let of = |s: &[Point], pick: fn(f64, f64) -> f64, from: f64| s.iter().filter_map(|p| p.get(k)).copied().fold(from, pick);
        of(points, f64::max, f64::MIN) <= of(&sheet, f64::min, f64::MAX) || of(points, f64::min, f64::MAX) >= of(&sheet, f64::max, f64::MIN)
    };
    if off(0) || off(1) { Err(invalid(off_page)) } else { Ok(()) }
}

/// Whether an outline is a line and no area: narrower across than anybody could draw.
fn flat(points: &[Point]) -> bool {
    let longest = points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).fold(0.0, f64::max);
    cutouts::covered(points, &[points.to_vec()]).is_ok_and(|area| area <= longest * 1e-5)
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
    // The scale of the part it is from is what the schedule has to find for it, also after a time wholly in another part.
    let part = part(doc, page, index);
    let (first, away) = start(doc, page, &points, &scale, part)?;
    let points = starting_at(&points, first);
    pdfcraft_annot::set_measured_points(doc, page, index, &points, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    mark(&mut d, AWAY, away.then_some(1));
    // The new box has no room for the caption yet.
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, pdfcraft_annot::figure_room(&d)) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)
}

/// Give the measurement at `page` and `index` the points `points` (user space), and work its value out again: the corners of
/// an area or a volume ([`set_outline`]), the ends of a distance, the points along a perimeter, the arm, apex and arm of an
/// angle, or the dots of a count, which can be more or fewer than it had. Its scale, description, layer and look stay. What
/// would measure nothing or be off the page is refused, as are a radius and a diameter, whose circle comes from other points
/// than are drawn.
pub fn set_points(doc: &mut Document, page: usize, index: usize, points: &[Point], meta: &Meta) -> Result<()> {
    let (_, d) = crate::annot(doc, page, index)?;
    let kind = crate::saved_kind(doc, &d, &mut crate::circle::Fits::default(), &mut 0, usize::MAX);
    match kind.ok_or_else(|| invalid("there is no measurement there"))? {
        Kind::Area | Kind::Volume => set_outline(doc, page, index, points, None, meta),
        Kind::Radius | Kind::Diameter => Err(invalid("a radius or a diameter can't be reshaped: delete it and measure the curve again")),
        _ if crate::extras::locked(doc, &d) => Err(invalid("the measurement is locked")),
        Kind::Angle => set_angle(doc, (page, index), &d, points, meta),
        Kind::Count => set_count(doc, (page, index), points, meta),
        kind @ (Kind::Distance | Kind::Perimeter) => set_length(doc, (page, index), (&d, kind), points, meta),
    }
}

/// Whether [`set_points`] can give the annotation at `page` and `index` other points or says why not: it is a measurement.
pub fn is_measured(doc: &Document, page: usize, index: usize) -> bool {
    crate::annot(doc, page, index).is_ok_and(|(_, d)| match crate::claimed_kind(doc, &d) {
        Some(Kind::Angle | Kind::Count) => true,
        Some(_) => d.contains(b"Measure"),
        None => false,
    })
}

const OFF_PAGE: &str = "the measurement would be off the page";

fn set_length(doc: &mut Document, (page, index): (usize, usize), (d, kind): (&Dict, Kind), points: &[Point], meta: &Meta) -> Result<()> {
    let scale = Scale::read(doc, d.get(b"Measure").ok_or_else(|| invalid("measurement has no scale"))?)?;
    let points = still(points, &crate::vertices(doc, d, kind)?);
    crate::validate_geometry(kind, &points)?;
    on_sheet(doc, page, &points, OFF_PAGE)?;
    let info = crate::reading(kind, &points, &scale)?;
    let part = part(doc, page, index);
    let (first, away) = start(doc, page, &points, &scale, part)?;
    pdfcraft_annot::set_measured_points(doc, page, index, &points, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    mark(&mut d, AWAY, away.then_some(1));
    mark(&mut d, FROM, first.filter(|first| *first > 0).and_then(|first| i64::try_from(first).ok()));
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, pdfcraft_annot::figure_room(&d)) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &Extras::default(), meta)
}

fn set_angle(doc: &mut Document, (page, index): (usize, usize), d: &Dict, points: &[Point], meta: &Meta) -> Result<()> {
    let was = crate::vertices(doc, d, Kind::Angle)?;
    if points.len() != was.len() {
        return Err(invalid("an angle has three points: a point on one side, the corner, and a point on the other side"));
    }
    let points = still(points, &was);
    angle::validate(&points)?;
    on_sheet(doc, page, &points, OFF_PAGE)?;
    let scale = match d.get(b"Measure") {
        Some(own) => Scale::read(doc, own)?,
        None => crate::scale_here(doc, &crate::page(doc, page)?, &points),
    };
    let info = angle::reading(&points, &scale)?;
    if info.value < angle::MIN_DEGREES {
        return Err(MeasureError::AngleTooSmall { degrees: info.value, min: angle::MIN_DEGREES });
    }
    // An arc drawn at a distance of its own keeps it; one at the usual distance keeps to that.
    let mut drawn = points.clone();
    if let (Some(set), Ok((apex, side, _))) = (own_radius(doc, d, &was), angle::arms(&points)) {
        drawn.push([side[0].mul_add(set, apex[0]), side[1].mul_add(set, apex[1])]);
    }
    let path = angle::path(&drawn)?;
    pdfcraft_annot::set_measured_points(doc, page, index, &path, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, pdfcraft_annot::figure_room(&d)) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::relabel(doc, (r, d), &info.label, meta)
}

/// How far from its corner the arc of the saved angle `d` with the points `was` is drawn, when that was chosen for it.
fn own_radius(doc: &Document, d: &Dict, was: &[Point]) -> Option<f64> {
    let vertices = doc.resolve(d.get(b"Vertices")?);
    let at = |i: usize| vertices.as_array().and_then(|v| v.get(i)).and_then(|v| doc.resolve(v).as_f64());
    let radius = distance(*was.get(1)?, [at(6)?, at(7)?]);
    (radius.is_finite() && (radius - angle::radius(was).ok()?).abs() > STILL).then_some(radius)
}

fn set_count(doc: &mut Document, (page, index): (usize, usize), points: &[Point], meta: &Meta) -> Result<()> {
    crate::validate_geometry(Kind::Count, points)?;
    on_sheet(doc, page, points, OFF_PAGE)?;
    let info = crate::extras::count(points)?;
    pdfcraft_annot::set_dots(doc, page, index, points, meta).map_err(|e| invalid(&e.to_string()))?;
    let found = crate::annot(doc, page, index)?;
    crate::extras::relabel(doc, found, &info.label, meta)
}

/// Which point of a length its scale is looked up at, counted from 0, when that isn't the first: an area starts at another
/// corner instead, but a length has its direction. For a radius or a diameter the ends of its line come after its points.
const FROM: &[u8] = b"PCMeasureFrom";

/// Set on a measurement that was moved out of the part of the page its scale is from, until it is recalculated: its own scale
/// tells which part that was, also when the part it is in now has another. Without it, a scale that isn't its own means that
/// the scale of its part was corrected.
const AWAY: &[u8] = b"PCMeasureAway";

/// The part of its page a measurement goes by: which of the scales set there, if any is, and whether it is [`AWAY`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    set: Option<usize>,
    away: bool,
}

/// The part of the page that the measurement at `page` and `index` goes by, for [`keep_scale`] after it is moved. `None` for
/// what isn't a measurement with a scale.
pub fn part(doc: &Document, page: usize, index: usize) -> Option<Part> {
    let (_, d) = crate::annot(doc, page, index).ok()?;
    let (kind, points) = scaled(doc, &d)?;
    let p = crate::page(doc, page).ok()?;
    let at = crate::scale_point(doc, &p, &from_scale(doc, &d, kind, &points))?;
    Some(Part { set: over(&crate::viewports(doc, &p), at), away: d.contains(AWAY) })
}

/// The kind and the points of the measurement `d`, if it has a scale.
fn scaled(doc: &Document, d: &Dict) -> Option<(Kind, Vec<Point>)> {
    // A radius or a diameter is a length once it is moved off the points it was fitted to.
    let kind = crate::saved_kind(doc, d, &mut crate::circle::Fits::default(), &mut 0, usize::MAX)?;
    if matches!(kind, Kind::Angle | Kind::Count) || !d.contains(b"Measure") {
        return None;
    }
    crate::vertices(doc, d, kind).ok().map(|points| (kind, points))
}

/// After the measurement at `page` and `index` was moved as a whole from the part `was`: let its scale be found in that part,
/// or where its own is set, if one of its points lies there. One that was pasted (`None`) comes from no part of this page, and
/// goes by its own scale before the part it landed in. What isn't a measurement with a scale stays as it is.
pub fn keep_scale(doc: &mut Document, page: usize, index: usize, was: Option<Part>) -> Result<()> {
    let Ok((r, mut d)) = crate::annot(doc, page, index) else { return Ok(()) };
    let Some((kind, points)) = scaled(doc, &d) else { return Ok(()) };
    let Some(Ok(own)) = d.get(b"Measure").map(|m| Scale::read(doc, m)) else { return Ok(()) };
    let was = was.or_else(|| part(doc, page, index).map(|landed| Part { away: true, ..landed }));
    let before = d.clone();
    if kind.is_polygon() {
        let (first, away) = start(doc, page, &points, &own, was)?;
        mark(&mut d, AWAY, away.then_some(1));
        if first.is_some_and(|first| first > 0) {
            let numbers = starting_at(&points, first).iter().flatten().map(|v| Object::Real(*v)).collect();
            d.set(crate::vertex_key(kind).to_vec(), Object::Array(numbers));
        }
    } else {
        let (first, away) = start(doc, page, &all_points(doc, &d, kind, &points), &own, was)?;
        mark(&mut d, AWAY, away.then_some(1));
        mark(&mut d, FROM, first.filter(|first| *first > 0).and_then(|first| i64::try_from(first).ok()));
    }
    if d == before { Ok(()) } else { doc.update_dict(r, |target| *target = d).map_err(|e| invalid(&e.to_string())) }
}

fn mark(d: &mut Dict, key: &[u8], value: Option<i64>) {
    match value {
        Some(value) => d.set(key.to_vec(), Object::Int(value)),
        None => {
            d.remove(key);
        }
    }
}

/// `d` is measured by another scale now: that of the part it is in.
pub(crate) fn settled(d: &mut Dict) {
    mark(d, AWAY, None);
}

/// The points of a measurement, and for a circle the ends of the line that is drawn on it.
fn all_points(doc: &Document, d: &Dict, kind: Kind, points: &[Point]) -> Vec<Point> {
    let line = crate::circle::is_circular(kind).then(|| crate::vertices(doc, d, Kind::Distance).ok()).flatten();
    [points, line.as_deref().unwrap_or_default()].concat()
}

/// The points of the measurement `d`, from the one its scale is looked up at.
pub(crate) fn from_scale(doc: &Document, d: &Dict, kind: Kind, points: &[Point]) -> Vec<Point> {
    let mut points = all_points(doc, d, kind, points);
    if !kind.is_polygon()
        && let Some(from) = d.get(FROM).and_then(|n| doc.resolve(n).as_int()).and_then(|n| usize::try_from(n).ok())
        && from < points.len()
    {
        points.rotate_left(from);
    }
    points
}

/// Which of `viewports` sets the scale at `at`.
fn over(viewports: &[crate::Viewport], at: Point) -> Option<usize> {
    viewports.iter().position(|(b, _)| crate::within(b, at))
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
    let (first, _) = start(doc, page, &points, own, None)?;
    Ok(starting_at(&points, first))
}

/// Which of `points` the scale of a measurement that has `own` is to be looked up at, or `None` when it makes no difference,
/// and whether it is [`AWAY`] then. That is one still in the part `was`, or one with its own scale set over it: the other way
/// round for one that was away.
fn start(doc: &Document, page: usize, points: &[Point], own: &Scale, was: Option<Part>) -> Result<(Option<usize>, bool)> {
    let p = crate::page(doc, page)?;
    let (viewports, user_unit) = (crate::viewports(doc, &p), p.user_unit(doc));
    let find = |fits: &dyn Fn(Option<usize>) -> bool| {
        let under = |points: &[Point]| crate::scale_point(doc, &p, points).is_some_and(|at| fits(over(&viewports, at)));
        if under(points) { Some(0) } else { points.iter().position(|at| crate::on_page(doc, &p, *at) && under(&[*at])) }
    };
    let under_own = || find(&|set| is_own(own, set.and_then(|at| viewports.get(at)).and_then(|(_, scale)| scale.as_ref()), user_unit));
    let in_part = || was.and_then(|was| find(&|set| set == was.set));
    if was.is_some_and(|was| !was.away)
        && let Some(first) = in_part()
    {
        return Ok((Some(first), false));
    }
    Ok(under_own().map_or_else(|| (in_part(), true), |first| (Some(first), false)))
}

/// The outline `points` from its corner `first`.
fn starting_at(points: &[Point], first: Option<usize>) -> Vec<Point> {
    // The first corner again at the end is one corner, and not where it starts any more.
    let open = open_polygon(points);
    match first.filter(|first| (1..open.len()).contains(first)) {
        Some(first) => {
            let mut points = open.to_vec();
            points.rotate_left(first);
            points
        }
        None => points.to_vec(),
    }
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
