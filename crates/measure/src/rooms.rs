//! The room round a point of a drawing: its walls' inside faces, with the openings closed.
//!
//! The lines near the point are cut up where they meet, which gives the closed regions of the drawing. Lines that aren't
//! walls (dashes, door swings, hatching, text, and lines with nothing alongside as a wall's other face would be) let the
//! region through to the next. Where walls end facing each other the opening between them is closed, and what then encloses
//! the point is the room. When that leaks, single lines are taken for walls too, as on a drawing that has no others.
use pdfcraft_cos::Document;
use serde::Serialize;

use crate::snap::{Geometry, Look};
use crate::{MAX_POINTS, Point, Scale, cutouts, distance, length::LengthUnit};
use index::Piece;
use lines::Drawn;
use planar::{Half, Kind, LONE, Level, Line, NEVER, OUTSIDE, Planar, WALL, twin};

mod index;
mod lines;
mod openings;
mod outline;
mod planar;

/// The most line pieces of a drawing looked at round one point.
pub const MAX_LINES: usize = 300_000;
/// The widest opening closed unless asked otherwise, in metres: a door, not a double one.
pub const DEFAULT_GAP: f64 = 1.2;
/// Ends closer than this were meant to meet, in metres.
const JOINT: f64 = 0.05;
/// How far lines may be apart and still touch, in user units: the ends a drawing program writes are rounded.
const TOUCH: f64 = 0.03;
/// How far round the point is looked, in metres, before the whole page is.
const REACHES: [f64; 3] = [9.0, 24.0, 60.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// The widest opening closed, in metres.
    pub gap: f64,
    /// Take single lines for walls from the start, not only when nothing else closes the room.
    pub single_lines: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { gap: DEFAULT_GAP, single_lines: false }
    }
}

/// A room found on a page, in user space.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Room {
    /// The corners along the inside faces of the walls.
    pub outline: Vec<Point>,
    /// The closed shapes inside it, such as columns: what may be cut out.
    pub shapes: Vec<Vec<Point>>,
    /// The straight lines the openings were closed with.
    pub openings: Vec<[Point; 2]>,
    /// Single lines were taken for walls.
    pub single_lines: bool,
    /// Single lines that cross the room were not taken for walls.
    pub crossed: bool,
}

/// Why no room was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoRoom {
    #[error("This drawing has no lines to follow, as on a scan. Use the Area tool and click the corners.")]
    NoLines,
    #[error(
        "The room isn't closed: there is an opening wider than the largest one closed, or a gap in the walls. Try a wider opening, or use the Area tool."
    )]
    Open,
    #[error("That is outside the building or open to the edge of the sheet. Click inside a room.")]
    SheetEdge,
    #[error("That is on a line or inside a wall. Click in the open part of the room.")]
    OnWall,
    #[error("There are too many lines here to follow (the limit is 300,000). Use the Area tool.")]
    TooMany,
    #[error("The outline can't be told from the lines here. Use the Area tool.")]
    Unclear,
    #[error("Set the scale of this page first, so the room can be measured.")]
    NoScale,
    #[error("The page can't be read.")]
    NoPage,
    #[error("The widest opening must be from 0 to 20 metres.")]
    BadGap,
}

/// Too much is drawn to look at it all.
struct TooMany;
impl From<TooMany> for NoRoom {
    fn from(_: TooMany) -> Self {
        Self::TooMany
    }
}

fn at<T: Copy + Default>(list: &[T], i: usize) -> T {
    list.get(i).copied().unwrap_or_default()
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn unit(v: Point) -> Point {
    let long = v[0].hypot(v[1]);
    if long > 0.0 { [v[0] / long, v[1] / long] } else { [0.0, 0.0] }
}
/// The point of a line nearest to `p`, and how far along it is.
fn foot(p: Point, [a, b]: Piece) -> (f64, Point) {
    let v = sub(b, a);
    let long = dot(v, v);
    let t = if long > 0.0 { (dot(sub(p, a), v) / long).clamp(0.0, 1.0) } else { 0.0 };
    (t, [a[0] + v[0] * t, a[1] + v[1] * t])
}

/// How long a unit of the scale is in metres. A unit nobody knows is taken for metres.
pub fn metres(scale: &Scale) -> f64 {
    LengthUnit::from_label(scale.unit.trim()).map_or(1.0, LengthUnit::metres)
}

/// [`find`] on a page of `doc`, whose lines are `geometry`, with the scale set over `click`.
pub fn find_on_page(doc: &Document, page: usize, geometry: &Geometry, click: Point, options: Options) -> Result<(Room, Scale), NoRoom> {
    let scale = crate::scale_set_at(doc, page, click).map_err(|_| NoRoom::NoPage)?.ok_or(NoRoom::NoScale)?;
    let p = crate::page(doc, page).map_err(|_| NoRoom::NoPage)?;
    let (w, h) = p.display_size(doc);
    let corner = |x, y| crate::view_to_user(doc, page, [x, y]).map_err(|_| NoRoom::NoPage);
    let sheet = [corner(0.0, 0.0)?, corner(w, h)?];
    Ok((find(geometry, click, sheet, &scale, options)?, scale))
}

/// The room round `click`, a point of the page `geometry` is of, in user space. `sheet` is the page's box there.
pub fn find(geometry: &Geometry, click: Point, sheet: [Point; 2], scale: &Scale, options: Options) -> Result<Room, NoRoom> {
    if !options.gap.is_finite() || !(0.0..=20.0).contains(&options.gap) {
        return Err(NoRoom::BadGap);
    }
    if crate::check_points(&[click, sheet[0], sheet[1]]).is_err() || scale.validate().is_err() {
        return Err(NoRoom::Unclear);
    }
    // Everything is worked out in real metres round the click.
    let by = scale.distance_factor * metres(scale);
    let per = [scale.x * by, scale.y * by];
    let real = |p: Point| [(p[0] - click[0]) * per[0], (p[1] - click[1]) * per[1]];
    let page = [real(sheet[0]), real(sheet[1])];
    let page = [[page[0][0].min(page[1][0]), page[0][1].min(page[1][1])], [page[0][0].max(page[1][0]), page[0][1].max(page[1][1])]];
    if !(0..2).all(|k| (page[0][k]..=page[1][k]).contains(&0.0)) {
        return Err(NoRoom::SheetEdge);
    }
    let point = (per[0] * per[1]).sqrt();
    let all: Vec<Drawn> = geometry
        .painted()
        .filter(|(_, look)| !look.invisible)
        .map(|(ends, look)| Drawn { ends: ends.map(real), look })
        .filter(|d| clip(d.ends, page).is_some())
        .collect();
    // A page of a few lines is a scan with a stamp or a frame.
    let few = all.len() < 3;
    if few || geometry.truncated {
        return Err(if few && !geometry.truncated { NoRoom::NoLines } else { NoRoom::TooMany });
    }
    let search = Search { page, eps: TOUCH * point, point, options };
    let found = search.room(&all)?;
    let user = |p: Point| [p[0] / per[0] + click[0], p[1] / per[1] + click[1]];
    let back = |ring: Vec<Point>| ring.into_iter().map(user).collect::<Vec<_>>();
    Ok(Room {
        outline: back(found.outline),
        shapes: found.shapes.into_iter().map(back).collect(),
        openings: found.openings.into_iter().map(|o| o.map(user)).collect(),
        ..found
    })
}

/// The part of a line inside a box.
fn clip([a, b]: Piece, area: [Point; 2]) -> Option<Piece> {
    let v = sub(b, a);
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for ((a, v), (low, high)) in a.iter().zip(v).zip(area[0].iter().zip(area[1])) {
        if v.abs() < 1e-12 {
            if a < low || *a > high {
                return None;
            }
            continue;
        }
        let (p, q) = ((low - a) / v, (high - a) / v);
        from = from.max(p.min(q));
        to = to.min(p.max(q));
    }
    let on = |t: f64| [a[0] + v[0] * t, a[1] + v[1] * t];
    (from < to).then(|| [if from > 0.0 { on(from) } else { a }, if to < 1.0 { on(to) } else { b }])
}

struct Search {
    page: [Point; 2],
    /// Points this close are one.
    eps: f64,
    /// A user unit in metres.
    point: f64,
    options: Options,
}

/// The lines round the click, cut up, and what they were cut from.
struct Part {
    drawn: Vec<Drawn>,
    plan: Planar,
    whole: bool,
}

impl Search {
    fn room(&self, all: &[Drawn]) -> Result<Room, NoRoom> {
        let mut parts: Vec<Part> = Vec::new();
        let mut why = NoRoom::Open;
        let levels: &[Level] = if self.options.single_lines { &[LONE] } else { &[WALL, LONE] };
        for &level in levels {
            for (n, reach) in REACHES.iter().copied().chain([f64::MAX]).enumerate() {
                if parts.len() <= n {
                    if parts.last().is_some_and(|p| p.whole) {
                        break;
                    }
                    // Most of the sheet takes as long to look at as all of it.
                    let most = all.iter().filter(|d| clip(d.ends, self.area(reach)).is_some()).count() > all.len() / 2;
                    let reach = if most && all.len() > 50_000 { f64::MAX } else { reach };
                    parts.push(self.part(all, reach)?);
                }
                let Some(part) = parts.get(n) else { break };
                match self.look(part, level) {
                    Ok(room) => return Ok(room),
                    // It may close further out.
                    Err(NoRoom::Open) if !part.whole => {}
                    Err(e @ (NoRoom::OnWall | NoRoom::TooMany)) => return Err(e),
                    Err(e) => {
                        why = e;
                        break;
                    }
                }
            }
        }
        // Next to nothing drawn on the page is a scan with a frame or a stamp on it.
        Err(if why == NoRoom::Open && all.len() < 12 { NoRoom::NoLines } else { why })
    }

    /// The part of the page up to `reach` from the click.
    fn area(&self, reach: f64) -> [Point; 2] {
        let [low, high] = self.page;
        [[low[0].max(-reach), low[1].max(-reach)], [high[0].min(reach), high[1].min(reach)]]
    }

    /// The lines up to `reach` from the click.
    fn part(&self, all: &[Drawn], reach: f64) -> Result<Part, NoRoom> {
        let area = self.area(reach);
        let whole = area == self.page;
        let mut drawn = Vec::new();
        for d in all {
            if let Some(ends) = clip(d.ends, area).filter(|e| distance(e[0], e[1]) > 1e-9) {
                if drawn.len() >= MAX_LINES {
                    return Err(NoRoom::TooMany);
                }
                drawn.push(Drawn { ends, ..*d });
            }
        }
        let mut lines = lines::classify(&drawn, self.eps)?;
        let joints = lines::joints(&lines, JOINT, self.eps)?;
        lines.extend(joints);
        let mut plan = Planar::new(&lines, self.eps)?;
        lines::text(&mut plan, self.point);
        Ok(Part { drawn, plan, whole })
    }

    fn look(&self, part: &Part, level: Level) -> Result<Room, NoRoom> {
        let click = [0.0, 0.0];
        let mut on_line = false;
        part.plan.index.near([click, click], |i| {
            let near = distance(click, foot(click, part.plan.piece(i)).1);
            on_line |= near <= self.eps && part.plan.edges.get(i).is_some_and(|e| e.level >= level);
        });
        if on_line {
            return Err(NoRoom::OnWall);
        }
        let found = self.enclosing(part, level, None);
        // Inside a table or a column, the room is what is round it.
        if let Ok((room, _)) = &found
            && let Some(island) = self.small_island(part, level, room)
            && let Ok((round, _)) = self.enclosing(part, level, Some(&island))
        {
            return Ok(round);
        }
        let (room, thickness) = found?;
        if thickness {
            return Err(NoRoom::OnWall);
        }
        Ok(room)
    }

    /// The vertices of the shape the click is in, if it stands free and is no bigger than furniture.
    fn small_island(&self, part: &Part, level: Level, room: &Room) -> Option<Vec<bool>> {
        const FURNITURE: f64 = 2.6;
        let small = |[low, high]: [Point; 2]| (high[0] - low[0]).max(high[1] - low[1]) <= FURNITURE;
        if !small(outline::bounds(&room.outline)) {
            return None;
        }
        let plan = &part.plan;
        let mut groups = plan.connected(|e| e.level >= level);
        let first = room.outline.first()?;
        let v = (0..plan.points.len()).min_by(|a, b| distance(at(&plan.points, *a), *first).total_cmp(&distance(at(&plan.points, *b), *first)))?;
        let group = groups.of(v);
        let on: Vec<bool> = (0..plan.points.len()).map(|v| groups.of(v) == group).collect();
        let points: Vec<Point> = plan.points.iter().zip(&on).filter(|(_, on)| **on).map(|(p, _)| *p).collect();
        small(outline::bounds(&points)).then_some(on)
    }

    /// The room the lines of `level` and up enclose the click in, and whether it is no more than the inside of a wall.
    /// Lines between the vertices of `without` don't count.
    fn enclosing(&self, part: &Part, level: Level, without: Option<&[bool]>) -> Result<(Room, bool), NoRoom> {
        let plan = &part.plan;
        let stops = |e: &planar::Edge| e.level >= level && !without.is_some_and(|w| at(w, e.a as usize));
        // Everything reached without crossing a wall.
        let inside = flood(plan, plan.region_at([0.0, 0.0]), |h| !stops(&plan.edge(h)));
        let is_inside = |h: Half| at(&inside, plan.region(h) as usize);
        let walls: Vec<Line> = plan
            .edges
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                let h = (*i as Half).saturating_mul(2);
                stops(e) && (is_inside(h) || is_inside(twin(h)))
            })
            .map(|(i, e)| Line { ends: plan.piece(i), level: e.level, kind: e.kind })
            .collect();
        let bare = Planar::new(&walls, self.eps)?;
        let around = bare.region_at([0.0, 0.0]);
        // A region with no outline of its own has only islands, which are walls too.
        let starts = bare.loops(around);
        let single = level < WALL;
        let closures = openings::closures(&bare, starts, self.options.gap, single, self.eps)?;
        let closed = Planar::new(&openings::closed(&bare, &closures), self.eps)?;
        let own = closed.region_at([0.0, 0.0]);
        if own == OUTSIDE {
            return Err(NoRoom::Open);
        }
        let own = self.with_pockets(&closed, own);
        let halves = self.boundary(&closed, &own);
        let (outer, holes) = halves.split_first().ok_or(NoRoom::Unclear)?;
        let largest = |rings: Vec<Vec<Point>>| rings.into_iter().max_by(|a, b| outline::area(a).abs().total_cmp(&outline::area(b).abs()));
        let outer = largest(outer.clone()).ok_or(NoRoom::Unclear)?;
        let holes: Vec<Vec<Point>> = holes.iter().flatten().cloned().collect();
        self.within_sheet(&outer, &holes, single)?;
        let outer = self.without_recesses(part, outer, single);
        let outer = self.few_enough(outer)?;
        if outline::crosses_itself(&outer) {
            return Err(NoRoom::Unclear);
        }
        let size = outline::area(&outer).abs();
        let around: f64 = outer.iter().zip(outer.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).sum();
        // A strip as thin as a wall and much longer than wide.
        let strip = 2.0 * size / around < 0.35 && around * around > 40.0 * size;
        let shapes = self.shapes(part, &outer, holes);
        let openings = closures
            .iter()
            .enumerate()
            .filter(|(n, (_, opening))| *opening && self.bounds_room(&closed, &own, *n as u32))
            .map(|(_, (ends, _))| *ends)
            .collect();
        let crossed = !single && self.crossed(part, &outer, &shapes);
        Ok((Room { outline: outer, shapes, openings, single_lines: single, crossed }, strip))
    }

    /// The region `own`, and those only reached from it through closures and no bigger than an opening: the space between
    /// a free-standing piece of wall and the wall beside it.
    fn with_pockets(&self, plan: &Planar, own: u32) -> Vec<bool> {
        let mut inside = vec![false; plan.regions()];
        let set = |list: &mut Vec<bool>, r: usize| {
            if let Some(slot) = list.get_mut(r) {
                *slot = true;
            }
        };
        set(&mut inside, own as usize);
        let closes = |h: Half| matches!(plan.edge(h).kind, Kind::Closure(_));
        let most = self.options.gap.max(0.5) * lines::WALL_MOST * 1.5;
        for h in plan.loops(own).iter().flat_map(|h| plan.walk(*h)).filter(|h| closes(*h)) {
            let beyond = plan.region(twin(h));
            if beyond == OUTSIDE || at(&inside, beyond as usize) {
                continue;
            }
            let halves: Vec<Half> = plan.loops(beyond).iter().flat_map(|h| plan.walk(*h)).collect();
            let ways: Vec<Half> = halves.iter().copied().filter(|h| closes(*h)).collect();
            let size = plan.loops(beyond).first().map_or(0.0, |h| outline::area(&plan.ring(*h)));
            if ways.len() > 1 && ways.iter().all(|h| plan.region(twin(*h)) == own) && size <= most {
                set(&mut inside, beyond as usize);
            }
        }
        inside
    }

    /// The outlines round the regions `inside`, the outer one first.
    fn boundary(&self, plan: &Planar, inside: &[bool]) -> Vec<Vec<Vec<Point>>> {
        let regions: Vec<u32> = (0..plan.regions() as u32).filter(|r| at(inside, *r as usize)).collect();
        if let [one] = regions.as_slice() {
            return plan.loops(*one).iter().map(|h| outline::rings(plan, *h, self.eps)).collect();
        }
        // Several regions: without the edges between them they are one.
        let lines: Vec<Line> = plan
            .edges
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                let h = (*i as Half).saturating_mul(2);
                let side = |h: Half| at(inside, plan.region(h) as usize);
                side(h) != side(twin(h))
            })
            .map(|(i, e)| Line { ends: plan.piece(i), level: e.level, kind: e.kind })
            .collect();
        let Ok(merged) = Planar::new(&lines, self.eps) else { return Vec::new() };
        let own = merged.region_at([0.0, 0.0]);
        if own == OUTSIDE {
            return Vec::new();
        }
        merged.loops(own).iter().map(|h| outline::rings(&merged, *h, self.eps)).collect()
    }

    fn bounds_room(&self, plan: &Planar, inside: &[bool], closure: u32) -> bool {
        plan.edges.iter().enumerate().any(|(i, e)| {
            let h = (i as Half).saturating_mul(2);
            e.kind == Kind::Closure(closure) && at(inside, plan.region(h) as usize) != at(inside, plan.region(twin(h)) as usize)
        })
    }

    /// Refuse the space between a building and the frame of its sheet.
    fn within_sheet(&self, outer: &[Point], holes: &[Vec<Point>], single: bool) -> Result<(), NoRoom> {
        let ([low, high], [from, to]) = (outline::bounds(outer), self.page);
        let covers = |share: f64| (high[0] - low[0]) >= share * (to[0] - from[0]) && (high[1] - low[1]) >= share * (to[1] - from[1]);
        let size = outline::area(outer).abs();
        let sheet = ((to[0] - from[0]) * (to[1] - from[1])).max(1e-9);
        let largest = holes.iter().map(|h| outline::area(h).abs()).fold(0.0, f64::max);
        let frame = covers(0.9)
            || size >= 0.65 * sheet && !holes.is_empty()
            || largest >= 0.5 * size && covers(0.6)
            || single && largest >= 0.25 * size && covers(0.4);
        if frame { Err(NoRoom::SheetEdge) } else { Ok(()) }
    }

    /// The outline run straight across the recesses in which a window or a door threshold is drawn.
    fn without_recesses(&self, part: &Part, mut ring: Vec<Point>, single: bool) -> Vec<Point> {
        let mut i = 0;
        while i < ring.len() && ring.len() >= 6 {
            let n = ring.len();
            let p = |k: usize| at(&ring, (i + k) % n);
            let [before, a, b, c, d, after] = [p(0), p(1), p(2), p(3), p(4), p(5)];
            let ahead = unit(sub(d, a));
            let normal = [ahead[1], -ahead[0]];
            let (deep, deeper) = (dot(sub(b, a), normal), dot(sub(c, a), normal));
            let level = |v: Point| dot(unit(v), ahead) > 0.995;
            let recess = level(sub(a, before))
                && level(sub(after, d))
                && level(sub(c, b))
                && (0.01..=lines::WALL_MOST).contains(&deep)
                && (deep - deeper).abs() < 0.03
                && dot(sub(b, a), ahead).abs() < 0.05
                && dot(sub(c, d), ahead).abs() < 0.05;
            if recess && self.is_opening(part, [b, c], normal, deep, single) {
                for k in [(i + 2) % n, (i + 3) % n] {
                    if let Some(point) = ring.get_mut(k) {
                        *point = [f64::NAN; 2];
                    }
                }
                ring.retain(|p| p[0].is_finite());
                ring = outline::straighten(&ring, self.eps);
                i = 0;
            } else {
                i += 1;
            }
        }
        ring
    }

    /// Whether the back of a recess is a window or a threshold: more lines of the same length behind it, or, for one no
    /// wider than an opening, nothing behind it.
    fn is_opening(&self, part: &Part, [b, c]: Piece, outwards: Point, deep: f64, single: bool) -> bool {
        let wide = distance(b, c);
        let middle = [(b[0] + c[0]) * 0.5, (b[1] + c[1]) * 0.5];
        let reach = lines::WALL_MOST.max(deep);
        let to = [middle[0] + outwards[0] * reach, middle[1] + outwards[1] * reach];
        let mut behind = false;
        let mut same = false;
        part.plan.index.near([middle, to], |i| {
            let e = at(&part.plan.edges, i);
            if e.level == NEVER {
                return;
            }
            let piece = part.plan.piece(i);
            let run = sub(piece[1], piece[0]);
            let (s, t) = (cross(outwards, sub(piece[0], middle)), cross(outwards, sub(piece[1], middle)));
            if (s > 0.0) == (t > 0.0) {
                return;
            }
            let off = dot(outwards, sub(piece[0], middle)) + dot(outwards, run) * (s / (s - t));
            if off > (self.eps * 3.0).max(0.004) && off <= reach {
                behind = true;
            }
        });
        for d in &part.drawn {
            let off = d.ends.map(|p| dot(outwards, sub(p, middle)));
            let side = d.ends.map(|p| cross(outwards, sub(p, middle)).abs());
            let level = (off[0] - off[1]).abs() < 0.01 && off[0] > (self.eps * 2.0).max(0.004) && off[0] <= 0.5;
            same |= level && side.iter().all(|s| (s - wide * 0.5).abs() < 0.03) && !d.look.dashed;
        }
        same || !behind && !single && wide <= self.options.gap
    }

    fn few_enough(&self, ring: Vec<Point>) -> Result<Vec<Point>, NoRoom> {
        let mut eps = self.eps;
        let mut out = ring;
        while out.len() > MAX_POINTS {
            eps *= 2.0;
            if eps > self.point * 0.5 {
                return Err(NoRoom::TooMany);
            }
            out = outline::straighten(&out, eps);
        }
        Ok(out)
    }

    /// The closed shapes inside the room that may be cut out of it.
    fn shapes(&self, part: &Part, outer: &[Point], holes: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
        let size = outline::area(outer).abs();
        let mut found: Vec<Vec<Point>> = holes;
        found.extend(closed_paths(&part.drawn, self.eps));
        let [low, high] = outline::bounds(outer);
        let mut shapes: Vec<(f64, Vec<Point>)> = found
            .into_iter()
            .filter(|ring| {
                let [l, h] = outline::bounds(ring);
                l[0] >= low[0] && l[1] >= low[1] && h[0] <= high[0] && h[1] <= high[1]
            })
            .map(|ring| outline::straighten(&ring, self.eps))
            .filter(|ring| ring.len() > 2 && ring.len() <= MAX_POINTS / 4 && outline::plain_shape(ring) && !self.is_text(part, ring))
            .map(|ring| (outline::area(&ring).abs(), ring))
            .filter(|(area, ring)| *area <= size * 0.6 && ring.iter().all(|p| cutouts::contains(outer, *p)) && !outline::crosses_itself(ring))
            .collect();
        shapes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<Vec<Point>> = Vec::new();
        let mut points = outer.len();
        for (_, ring) in shapes {
            // One inside another is part of it.
            let middle = |ring: &[Point]| {
                let [l, h] = outline::bounds(ring);
                [(l[0] + h[0]) * 0.5, (l[1] + h[1]) * 0.5]
            };
            let nested = out.iter().any(|o| cutouts::contains(o, middle(&ring)) || ring.iter().any(|p| cutouts::contains(o, *p)));
            points = points.saturating_add(ring.len());
            if !nested && points <= MAX_POINTS {
                out.push(ring);
            }
        }
        out
    }

    /// Whether what is drawn at a corner of `ring` was told to be text, a door or a pattern.
    fn is_text(&self, part: &Part, ring: &[Point]) -> bool {
        let Some(&corner) = ring.first() else { return true };
        let mut any = false;
        let mut all = true;
        part.plan.index.near([corner, corner], |i| {
            if distance(corner, foot(corner, part.plan.piece(i)).1) <= self.eps * 2.0 {
                any = true;
                all &= at(&part.plan.edges, i).level == NEVER;
            }
        });
        any && all
    }

    /// Whether single lines of some length run through the room.
    fn crossed(&self, part: &Part, outer: &[Point], shapes: &[Vec<Point>]) -> bool {
        let long: f64 = part
            .plan
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.level == LONE)
            .map(|(i, _)| part.plan.piece(i))
            .filter(|[a, b]| {
                let middle = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                let edge = |ring: &[Point]| {
                    ring.iter().zip(ring.iter().cycle().skip(1)).any(|(p, q)| distance(middle, foot(middle, [*p, *q]).1) < self.eps * 2.0)
                };
                cutouts::contains(outer, middle) && !edge(outer) && !shapes.iter().any(|s| cutouts::contains(s, middle) || edge(s))
            })
            .map(|[a, b]| distance(a, b))
            .sum();
        long > 1.5
    }
}

/// The regions reached from `from` over the edges `passes` allows.
fn flood(plan: &Planar, from: u32, passes: impl Fn(Half) -> bool) -> Vec<bool> {
    let mut inside = vec![false; plan.regions()];
    let mut next = vec![from];
    while let Some(region) = next.pop() {
        match inside.get_mut(region as usize) {
            Some(slot) if !*slot => *slot = true,
            _ => continue,
        }
        for h in plan.loops(region).iter().flat_map(|h| plan.walk(*h)) {
            let beyond = plan.region(twin(h));
            if beyond != region && !at(&inside, beyond as usize) && passes(h) {
                next.push(beyond);
            }
        }
    }
    inside
}

/// The closed shapes drawn in one go: with a pen or a dark fill, as a column is.
fn closed_paths(drawn: &[Drawn], eps: f64) -> Vec<Vec<Point>> {
    let shows = |look: &Look| !look.dashed && (look.stroked || look.fill.is_some_and(|f| f < 0.7));
    let mut out = Vec::new();
    let mut run: Vec<Point> = Vec::new();
    let mut last: Option<Point> = None;
    for d in drawn {
        let [a, b] = d.ends;
        if !shows(&d.look) || last.is_none_or(|p| distance(p, a) > eps) {
            run.clear();
        }
        if shows(&d.look) {
            run.push(a);
            last = Some(b);
            if run.len() > 2 && run.first().is_some_and(|p| distance(*p, b) <= eps) {
                out.push(std::mem::take(&mut run));
                last = None;
            }
        } else {
            last = None;
        }
    }
    out
}

#[cfg(test)]
mod tests;
