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
pub use doubts::Doubt;
use index::Piece;
use lines::Drawn;
use openings::{Closure, Trust};
use planar::{Half, Kind, LONE, Level, Line, NEVER, OUTSIDE, Planar, WALL, twin};
use steps::Steps;

mod details;
mod doubts;
mod evidence;
mod furniture;
mod index;
mod lines;
mod openings;
mod outline;
mod parts;
mod planar;
mod steps;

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
/// An opening up to this wide, in metres, may be where a room ends though it isn't closed.
const WIDE: f64 = 3.0;
/// The most steps one search takes: about two seconds' work.
const MOST_STEPS: u64 = 80_000_000;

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
    /// What may be wrong with it, the same way of being wrong once.
    pub doubts: Vec<Doubt>,
    /// What along its walls could be floor, with furniture on it, or wall. The outline takes in those counted.
    pub parts: Vec<Part>,
    /// The stretches of the outline that follow no wall and close no doorway from wall to wall, to be looked at.
    pub check: Vec<[Point; 2]>,
}

/// A strip, block or bay beside a room that the lines don't tell for floor or wall.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Part {
    pub outline: Vec<Point>,
    /// What its outline goes round without it: the room, for one that runs all along the walls.
    pub holes: Vec<Vec<Point>>,
    /// Whether it is counted as floor.
    pub counted: bool,
}
impl Part {
    /// Its area in square user units.
    pub fn area(&self) -> f64 {
        outline::area(&self.outline).abs() - self.holes.iter().map(|h| outline::area(h).abs()).sum::<f64>()
    }
    pub fn contains(&self, at: Point) -> bool {
        cutouts::contains(&self.outline, at) && !self.holes.iter().any(|h| cutouts::contains(h, at))
    }
}
impl Room {
    /// The room with its parts counted as `counted` says, in their order; those it doesn't name stay as they are. `None`
    /// when that leaves no plain outline.
    pub fn choose(&self, counted: &[bool]) -> Option<Self> {
        let mut parts = self.parts.clone();
        parts.iter_mut().zip(counted).for_each(|(p, c)| p.counted = *c);
        if parts == self.parts {
            return Some(self.clone());
        }
        let choices: Vec<parts::Choice<'_>> = parts.iter().map(|p| (p.outline.as_slice(), p.holes.as_slice(), p.counted)).collect();
        let outline = parts::chosen(&self.outline, &choices, TOUCH)?;
        if outline.len() > MAX_POINTS {
            return None;
        }
        let edge = |p: &Point| outline.iter().zip(outline.iter().cycle().skip(1)).any(|(a, b)| distance(*p, foot(*p, [*a, *b]).1) <= TOUCH);
        let shapes = self.shapes.iter().filter(|s| s.iter().all(|p| cutouts::contains(&outline, *p) || edge(p))).cloned().collect();
        let check: Vec<[Point; 2]> = self.check.iter().filter(|c| edge(&middle(**c))).copied().collect();
        let mut doubts = self.doubts.clone();
        doubts.retain(|d| *d != Doubt::CheckEdge || !check.is_empty());
        Some(Self { outline, shapes, parts, openings: self.openings.clone(), doubts, check })
    }
    fn doubt(&mut self, doubt: Doubt) {
        if let Err(place) = self.doubts.binary_search(&doubt) {
            self.doubts.insert(place, doubt);
        }
    }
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
    #[error("That is on a line, inside a wall or on something in the room, such as a column. Click in the open part of the room.")]
    OnWall,
    #[error("There are too many lines here to follow (the limit is 300,000). Use the Area tool.")]
    TooMany,
    #[error("The drawing is too busy here to be sure of the room. Use the Area tool and click the corners.")]
    TooBusy,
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
fn middle([a, b]: Piece) -> Point {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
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
    find_within(geometry, click, sheet, scale, options, &Steps::new(MOST_STEPS))
}

/// [`find`] in no more than so many steps.
fn find_within(geometry: &Geometry, click: Point, sheet: [Point; 2], scale: &Scale, options: Options, steps: &Steps) -> Result<Room, NoRoom> {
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
    let search = Search { page, eps: TOUCH * point, point, options, steps: steps.clone() };
    let found = search.room(&all);
    // Whatever came of a search cut short, it isn't to be relied on.
    let found = if steps.spent() { Err(NoRoom::TooBusy) } else { found }?;
    let user = |p: Point| [p[0] / per[0] + click[0], p[1] / per[1] + click[1]];
    let back = |ring: Vec<Point>| ring.into_iter().map(user).collect::<Vec<_>>();
    Ok(Room {
        outline: back(found.outline),
        shapes: found.shapes.into_iter().map(back).collect(),
        openings: found.openings.into_iter().map(|o| o.map(user)).collect(),
        check: found.check.into_iter().map(|c| c.map(user)).collect(),
        parts: found.parts.into_iter().map(|p| Part { outline: back(p.outline), holes: p.holes.into_iter().map(back).collect(), ..p }).collect(),
        ..found
    })
}

/// The part of a line inside a box.
pub(crate) fn clip([a, b]: Piece, area: [Point; 2]) -> Option<Piece> {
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
    steps: Steps,
}

/// What is at the back of a recess in the outline.
#[derive(Clone, Copy, PartialEq)]
enum Back {
    Wall,
    Opening,
    /// Nothing is behind it, as at an opening, but it is wider than those closed.
    TooWide,
}

/// A way round the click.
struct Closed {
    outer: Vec<Point>,
    holes: Vec<Vec<Point>>,
    openings: Vec<[Point; 2]>,
}

/// The lines round the click, cut up, and what they were cut from.
struct Near {
    drawn: Vec<Drawn>,
    plan: Planar,
    whole: bool,
}

impl Search {
    fn room(&self, all: &[Drawn]) -> Result<Room, NoRoom> {
        let mut parts: Vec<Near> = Vec::new();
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
                    parts.push(self.near(all, reach)?);
                }
                let Some(near) = parts.get(n) else { break };
                match self.look(near, level) {
                    Ok(room) => return Ok(room),
                    // It may close further out.
                    Err(NoRoom::Open) if !near.whole => {}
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
    fn near(&self, all: &[Drawn], reach: f64) -> Result<Near, NoRoom> {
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
        let mut lines = lines::classify(&drawn, self.eps, &self.steps)?;
        let joints = lines::joints(&lines, JOINT, self.eps, &self.steps)?;
        lines.extend(joints);
        // What is cut off here is closed, or the inside of a wall would be one with the outdoors.
        let [[l, b], [r, t]] = area;
        let corners = [[l, b], [r, b], [r, t], [l, t]];
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        lines.extend(sides.map(|(p, q)| Line { ends: [*p, *q], level: WALL, kind: Kind::Frame }));
        let mut plan = Planar::new(&lines, self.eps, &self.steps)?;
        lines::text(&mut plan, self.point);
        lines::carry_on(&mut plan);
        Ok(Near { drawn, plan, whole })
    }

    fn look(&self, near: &Near, level: Level) -> Result<Room, NoRoom> {
        let click = [0.0, 0.0];
        let mut on_line = false;
        near.plan.index.near([click, click], |i| {
            let off = distance(click, foot(click, near.plan.piece(i)).1);
            on_line |= off <= self.eps && near.plan.edges.get(i).is_some_and(|e| e.level >= level);
        });
        if on_line {
            return Err(NoRoom::OnWall);
        }
        let (mut room, strip) = self.reading(near, level)?;
        if strip {
            return Err(NoRoom::OnWall);
        }
        // With every line for a wall, the room may be a part of this.
        if level == WALL
            && let Ok((least, _)) = self.reading(near, LONE)
            && self.loses_a_room(&room.outline, &least.outline)
        {
            room.doubt(Doubt::LinesInside);
        }
        if level == WALL {
            self.show_the_rest(near, &mut room);
        }
        self.fit_parts(&mut room);
        self.beside_a_bed(&mut room);
        Ok(room)
    }

    /// Count what looks like a column against the wall but stands right beside something larger: the table next to a bed.
    fn beside_a_bed(&self, room: &mut Room) {
        /// How far a table stands from its bed.
        const NEXT: f64 = 0.1;
        let beds: Vec<Vec<Point>> = room.parts.iter().filter(|p| p.counted && p.area() > 1.0).map(|p| p.outline.clone()).collect();
        let table = |p: &Part| {
            let beside = |bed: &Vec<Point>| p.outline.iter().filter(|c| parts::on_edge(bed, **c, NEXT * 0.5)).count() > 1;
            let (long, short, _) = furniture::frame(&p.outline);
            !p.counted && p.outline.len() < 6 && short >= 0.25 && long <= 0.6 && beds.iter().any(beside)
        };
        let mut parts = room.parts.clone();
        let tables = parts.iter_mut().filter(|p| table(p)).map(|p| p.counted = true).count();
        let choices: Vec<parts::Choice<'_>> = parts.iter().map(|p| (p.outline.as_slice(), p.holes.as_slice(), p.counted)).collect();
        if tables > 0
            && let Some(outline) = parts::chosen(&room.outline, &choices, self.eps)
        {
            *room = Room { outline, parts, ..std::mem::take(room) };
        }
    }

    /// Keep of each part what the outline takes in, or for one left out what it doesn't, so that choosing it changes that and
    /// nothing else. A bed against a window may have been found with the window's opening.
    fn fit_parts(&self, room: &mut Room) {
        let worth = part_worth(outline::area(&room.outline).abs());
        let parts = std::mem::take(&mut room.parts).into_iter().flat_map(|part| self.fitted(part, &room.outline));
        room.parts = parts.filter(|p| p.area() > worth).collect();
    }
    fn fitted(&self, part: Part, outline: &[Point]) -> Vec<Part> {
        let own = parts::pieces(&part, outline, part.counted, self.eps, &self.steps);
        let kept = own.iter().map(Part::area).sum::<f64>();
        if (kept - part.area()).abs() < 0.002 { vec![part] } else { own }
    }

    /// Add what is counted only because its front is a line on its own, which isn't taken for a wall.
    fn show_the_rest(&self, near: &Near, room: &mut Room) {
        let plan = &near.plan;
        let stops = |h: Half| plan.edge(h).level >= LONE;
        let start = plan.region_at([0.0, 0.0]);
        let around = parts::Around { plan, stops, outer: Some(&room.outline), start, counted: &[], eps: self.eps, steps: &self.steps };
        let worth = part_worth(outline::area(&room.outline).abs());
        let on = |ring: &[Point], p: Point| cutouts::contains(ring, p) || on_ring(ring, p, self.eps * 2.0);
        let whole = around.find().into_iter().filter(|p| p.apart).map(|p| Part { outline: p.outline, holes: p.holes, counted: true });
        for part in whole.flat_map(|p| self.fitted(p, &room.outline)).collect::<Vec<_>>() {
            let inside = part.outline.iter().all(|p| on(&room.outline, *p));
            if !inside || part.area() <= worth || room.parts.len() >= furniture::MOST {
                continue;
            }
            // Some of it may be known, as the units of a worktop whose first one has a line of its own.
            let more = |q: &Part| q.counted && q.outline.iter().all(|p| on(&part.outline, *p));
            let apart = |q: &Part| parts::apart(&part.outline, &q.outline, self.eps, &self.steps);
            if room.parts.iter().all(|q| more(q) || apart(q)) {
                room.parts.retain(|q| !more(q));
                room.parts.push(part);
            }
        }
    }

    /// Whether `least` leaves out of `most` something as large as a room, which is more than furniture does.
    fn loses_a_room(&self, most: &[Point], least: &[Point]) -> bool {
        outline::area(least).abs() < outline::area(most).abs() * 0.98
            && parts::between(most, least, self.eps, &self.steps).iter().any(|ring| parts::roomy(ring))
    }

    /// [`Self::enclosing`] the click, or what it is on if that is a piece of furniture or a column, and whether it is no
    /// more than the inside of a wall.
    fn reading(&self, near: &Near, level: Level) -> Result<(Room, bool), NoRoom> {
        let stops = |h: Half| near.plan.edge(h).level >= level;
        let mut without: Option<Vec<bool>> = None;
        for _ in 0..6 {
            let (mut room, strip) = self.settled(near, level, without.as_deref())?;
            let [low, high] = outline::bounds(&room.outline);
            let (w, h) = (high[0] - low[0], high[1] - low[1]);
            if w.max(h) > lines::FURNITURE {
                return Ok((room, strip));
            }
            // A room this small has walls round it, which have another face. A column or a table is all there is.
            let walls = w.min(h) >= 0.5 && furniture::walled(&near.plan, &room.outline, &stops) >= 0.6;
            let Some(island) = (!walls).then(|| self.small_island(near, level, &room, without.as_deref())).flatten() else {
                if !walls && level == WALL || outline::area(&room.outline).abs() < 1.5 {
                    room.doubt(Doubt::Small);
                }
                return Ok((room, strip));
            };
            without = Some(island);
        }
        Err(NoRoom::OnWall)
    }

    /// The vertices of the shape round `room`, which is `without` some already, if it stands free and is no bigger than
    /// furniture.
    fn small_island(&self, near: &Near, level: Level, room: &Room, without: Option<&[bool]>) -> Option<Vec<bool>> {
        let plan = &near.plan;
        let gone = |v: usize| without.is_some_and(|w| at(w, v));
        let mut groups = plan.connected(|e| e.level >= level);
        let first = room.outline.first()?;
        let far = |v: usize| distance(at(&plan.points, v), *first);
        let v = (0..plan.points.len()).filter(|v| !gone(*v)).min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
        let group = groups.of(v);
        let mut on: Vec<bool> = (0..plan.points.len()).map(|v| groups.of(v) == group).collect();
        let points: Vec<Point> = plan.points.iter().zip(&on).filter(|(_, on)| **on).map(|(p, _)| *p).collect();
        let [low, high] = outline::bounds(&points);
        if (high[0] - low[0]).max(high[1] - low[1]) > lines::FURNITURE {
            return None;
        }
        on.iter_mut().enumerate().for_each(|(v, on)| *on |= gone(v));
        Some(on)
    }

    /// [`Self::enclosing`], once what stands against the walls is part of the room.
    fn settled(&self, near: &Near, level: Level, without: Option<&[bool]>) -> Result<(Room, bool), NoRoom> {
        let found = self.grown(near, level, without, vec![false; near.plan.regions()]);
        // A basin and a bath are far enough apart for a doorway, and what is between them would be lost.
        let apart = self.apart(near, level, without);
        if !apart.contains(&true) {
            return found;
        }
        let (Ok((least, _)), Ok((mut most, strip))) = (&found, self.grown(near, level, without, apart)) else { return found };
        let size = |room: &Room| outline::area(&room.outline).abs();
        // More than a corner of the room is another room, behind an opening between two things.
        if size(&most) < size(least) * 1.005 || size(&most) > (size(least) * 1.5).max(size(least) + 2.0) {
            return found;
        }
        let corners = parts::between(&most.outline, &least.outline, self.eps, &self.steps);
        let corners = corners.into_iter().map(|outline| Part { outline, holes: Vec::new(), counted: true });
        let worth = part_worth(size(&most));
        let known = |p: &Part| most.parts.iter().any(|q| p.outline.iter().all(|c| q.contains(*c) || on_ring(&q.outline, *c, self.eps * 2.0)));
        let corners: Vec<Part> = corners.filter(|p| p.area() > worth && !known(p)).collect();
        most.parts.extend(corners);
        Ok((most, strip))
    }

    /// The regions of what stands against the walls round all that is reached from the click.
    fn apart(&self, near: &Near, level: Level, without: Option<&[bool]>) -> Vec<bool> {
        let plan = &near.plan;
        let stops = |h: Half| {
            let e = plan.edge(h);
            e.level >= level && !without.is_some_and(|w| at(w, e.a as usize))
        };
        let mut apart = vec![false; plan.regions()];
        let around = parts::Around { plan, stops, outer: None, start: plan.region_at([0.0, 0.0]), counted: &[], eps: self.eps, steps: &self.steps };
        for r in around.find().into_iter().filter(|p| p.apart).flat_map(|p| p.regions) {
            if let Some(slot) = apart.get_mut(r as usize) {
                *slot = true;
            }
        }
        apart
    }

    /// [`Self::enclosing`] with the regions `taken` for floor, and those found to be while they add up.
    fn grown(&self, near: &Near, level: Level, without: Option<&[bool]>, mut taken: Vec<bool>) -> Result<(Room, bool), NoRoom> {
        let mut best = None;
        for _ in 0..4 {
            let (room, strip, more) = match self.enclosing(near, level, without, &taken) {
                Ok(found) => found,
                Err(e) => return best.ok_or(e),
            };
            best = Some((room, strip));
            let new: Vec<u32> = more.into_iter().filter(|r| !at(&taken, *r as usize)).collect();
            if new.is_empty() {
                break;
            }
            new.into_iter().filter_map(|r| taken.get_mut(r as usize).map(|slot| *slot = true)).for_each(drop);
        }
        best.ok_or(NoRoom::Unclear)
    }

    /// The room the lines of `level` and up enclose the click in, whether it is no more than the inside of a wall, and the
    /// regions beside it that are floor under something. Lines between the vertices of `without` don't count, and the
    /// regions `taken` are floor.
    fn enclosing(&self, near: &Near, level: Level, without: Option<&[bool]>, taken: &[bool]) -> Result<(Room, bool, Vec<u32>), NoRoom> {
        let plan = &near.plan;
        let single = level < WALL;
        let stops = |h: Half| {
            let e = plan.edge(h);
            e.level >= level && !without.is_some_and(|w| at(w, e.a as usize))
        };
        // Everything reached without crossing a wall.
        let start = plan.region_at([0.0, 0.0]);
        let mut inside = flood(plan, start, |h| !stops(h));
        inside.iter_mut().zip(taken).for_each(|(slot, taken)| *slot |= taken);
        let mut counted = if single { vec![false; plan.regions()] } else { furniture::count_in(plan, &mut inside, &stops) };
        counted.iter_mut().zip(taken).for_each(|(slot, taken)| *slot |= taken);
        let side = |list: &[bool], h: Half| at(list, plan.region(h) as usize);
        let walls: Vec<Line> = plan
            .edges
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                let h = (*i as Half).saturating_mul(2);
                let sides = [side(&inside, h), side(&inside, twin(h))];
                stops(h)
                    && e.kind != Kind::Frame
                    && (sides[0] || sides[1])
                    && !(sides[0] && sides[1] && (side(&counted, h) || side(&counted, twin(h))))
            })
            .map(|(i, e)| Line { ends: plan.piece(i), level: e.level, kind: e.kind })
            .collect();
        let bare = Planar::new(&walls, self.eps, &self.steps)?;
        let around = bare.region_at([0.0, 0.0]);
        // A region with no outline of its own has only islands, which are walls too.
        let starts = bare.loops(around);
        let closures = |gap: f64| openings::closures(&bare, starts, around != OUTSIDE, gap, single, self.eps);
        let all = closures(self.options.gap)?;
        let trusted = |least: Trust| all.iter().filter(|c| c.trust >= least).copied().collect::<Vec<_>>();
        let size = |found: &Result<Closed, NoRoom>| found.as_ref().ok().map(|c| outline::area(&c.outer).abs());
        let any = |trust: Trust| all.iter().any(|c| c.trust == trust);
        let mut doubts = Vec::new();
        let mut found = self.closed(&bare, trusted(Trust::Likely));
        if any(Trust::Doubtful) {
            let least = self.closed(&bare, all.clone());
            if found.is_err() {
                found = least;
                doubts.push(Doubt::FreeStanding);
            } else if let (Ok(most), Ok(least)) = (&found, &least)
                && self.loses_a_room(&most.outer, &least.outer)
                && all.iter().any(|c| c.trust == Trust::Doubtful && c.narrow < 0.45)
            {
                doubts.push(Doubt::LinesInside);
            }
        }
        if any(Trust::Likely)
            && let (Some(size), Some(most)) = (size(&found), size(&self.closed(&bare, trusted(Trust::Sure))))
            && most > size * 1.01
        {
            doubts.push(Doubt::FreeStanding);
        }
        let found = found?;
        if !single && self.options.gap < WIDE {
            let wide = closures(WIDE)?.into_iter().filter(|c| c.between && c.opening && c.trust == Trust::Sure);
            let mut with: Vec<Closure> = wide.filter(|c| distance(c.ends[0], c.ends[1]) > self.options.gap).collect();
            if !with.is_empty() {
                with.extend(trusted(Trust::Likely));
                if size(&self.closed(&bare, with)).is_some_and(|s| s > 1.0 && s < outline::area(&found.outer).abs() - 0.1) {
                    doubts.push(Doubt::WideOpening);
                }
            }
        }
        let Closed { outer, holes, openings } = found;
        self.within_sheet(&outer, &holes, single)?;
        let (outer, deep, niches) = self.without_recesses(near, outer, single);
        if deep {
            doubts.push(Doubt::WideOpening);
        }
        let outer = self.few_enough(outer)?;
        if outline::crosses_itself(&outer) {
            return Err(NoRoom::Unclear);
        }
        let size = outline::area(&outer).abs();
        let around: f64 = outer.iter().zip(outer.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).sum();
        // A strip as thin as a wall and much longer than wide.
        let strip = 2.0 * size / around < 0.35 && around * around > 40.0 * size;
        let islands: Vec<[Point; 2]> = holes.iter().map(|h| outline::bounds(h)).filter(|b| large(*b)).collect();
        let shapes = self.shapes(near, &outer, holes);
        // Walls that stand in the room with rooms of their own inside, as round a lift and stairs.
        let rooms = |[low, high]: [Point; 2]| {
            near.plan.edges.iter().enumerate().filter(|(_, e)| e.level == WALL && e.kind == Kind::Drawn).any(|(i, _)| {
                let [a, b] = near.plan.piece(i);
                distance(a, b) > 0.5 && [a, b].iter().all(|p| (0..2).all(|k| (at(&low, k) + TOUCH..=at(&high, k) - TOUCH).contains(&at(p, k))))
            })
        };
        let known = |[low, high]: [Point; 2]| {
            let most = (high[0] - low[0]) * (high[1] - low[1]);
            shapes.iter().any(|s| {
                outline::area(s).abs() > most * 0.5
                    && s.iter().all(|p| (0..2).all(|k| (at(&low, k) - TOUCH..=at(&high, k) + TOUCH).contains(&at(p, k))))
            })
        };
        if !single && islands.into_iter().any(|b| !known(b) || rooms(b)) {
            doubts.push(Doubt::LinesInside);
        }
        let around = parts::Around { plan, stops: &stops, outer: Some(&outer), start, counted: &counted, eps: self.eps, steps: &self.steps };
        let (parts, thin, check) = around.look(&openings);
        if !check.is_empty() {
            doubts.push(Doubt::CheckEdge);
        }
        let more = parts.iter().filter(|p| p.counted).flat_map(|p| p.regions.iter().copied()).collect();
        let worth = part_worth(size);
        let mut parts: Vec<Part> =
            parts.into_iter().map(|p| Part { outline: p.outline, holes: p.holes, counted: p.counted }).filter(|p| p.area() > worth).collect();
        // A doorway whose wall has lines drawn on through it looks the same as a niche.
        parts.extend(niches.into_iter().map(|outline| Part { outline, holes: Vec::new(), counted: true }).filter(|p| p.area() > worth));
        if thin {
            doubts.push(Doubt::CloseLines);
        }
        if single {
            doubts.push(Doubt::SingleLines);
        }
        let mut room = Room { outline: outer, shapes, openings, doubts: Vec::new(), parts, check };
        doubts.into_iter().for_each(|d| room.doubt(d));
        Ok((room, strip, more))
    }

    /// The outline round the click with `closures` added to the walls.
    fn closed(&self, bare: &Planar, closures: Vec<Closure>) -> Result<Closed, NoRoom> {
        let closed = Planar::new(&openings::closed(bare, &closures), self.eps, &self.steps)?;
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
        let openings =
            closures.iter().enumerate().filter(|(n, c)| c.opening && self.bounds_room(&closed, &own, *n as u32)).map(|(_, c)| c.ends).collect();
        Ok(Closed { outer, holes, openings })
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
        let Ok(merged) = Planar::new(&lines, self.eps, &self.steps) else { return Vec::new() };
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

    /// The outline run straight across the recesses in which a window or a door threshold is drawn, and whether there is one
    /// that may be an opening but is too wide to close.
    fn without_recesses(&self, near: &Near, mut ring: Vec<Point>, single: bool) -> (Vec<Point>, bool, Vec<Vec<Point>>) {
        let mut wide = false;
        let mut niches: Vec<Vec<Point>> = Vec::new();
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
                && (0.01..=lines::WALL_THICK).contains(&deep)
                && (deep - deeper).abs() < 0.03
                && dot(sub(b, a), ahead).abs() < 0.05
                && dot(sub(c, d), ahead).abs() < 0.05;
            let back = if recess { self.behind(near, [b, c], normal, deep, single) } else { Back::Wall };
            wide |= back == Back::TooWide;
            let broad = distance(b, c);
            if recess && back == Back::Wall && !single && deep <= lines::WALL_USUAL && (0.6..=self.options.gap).contains(&broad) && niches.len() < 100
            {
                niches.push(vec![a, b, c, d]);
            }
            if let Some((from, to, corner)) = self.corner_recess(near, &ring, i, single) {
                for k in [from, to] {
                    if let Some(point) = ring.get_mut(k) {
                        *point = [f64::NAN; 2];
                    }
                }
                if let Some(point) = ring.get_mut(from) {
                    *point = corner;
                }
                ring.retain(|p| p[0].is_finite());
                ring = outline::straighten(&ring, self.eps);
                i = 0;
            } else if back == Back::Opening {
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
        (ring, wide, niches)
    }

    /// A doorway right in the corner of the room at point `i` of `ring`: the wall it is in is met on one side only, and on the
    /// other the next wall runs on through it. Which two points of the ring to take out, and the corner to put in their place.
    fn corner_recess(&self, near: &Near, ring: &[Point], i: usize, single: bool) -> Option<(usize, usize, Point)> {
        let n = ring.len();
        if n < 6 {
            return None;
        }
        let p = |k: usize| at(ring, (i + k) % n);
        // Either way round: the wall's end `a`, the recess's back from `b` to `c`, and on along the other wall to `d`.
        for (points, from, to) in
            [([p(0), p(1), p(2), p(3), p(4)], (i + 2) % n, (i + 3) % n), ([p(4), p(3), p(2), p(1), p(0)], (i + 2) % n, (i + 1) % n)]
        {
            let [before, a, b, c, d] = points;
            let ahead = unit(sub(a, before));
            let out = unit(sub(b, a));
            let (deep, wide) = (distance(a, b), distance(b, c));
            let turned = dot(ahead, out).abs() < 0.05 && dot(unit(sub(c, b)), ahead) > 0.995 && dot(unit(sub(d, c)), out) < -0.995;
            let door = (0.02..=lines::WALL_USUAL).contains(&deep) && (0.5..=self.options.gap).contains(&wide) && distance(c, d) > deep + 0.05;
            if turned && door && distance(before, a) > 0.02 && self.behind(near, [b, c], out, deep, single) == Back::Opening {
                return Some((from, to, [c[0] - out[0] * deep, c[1] - out[1] * deep]));
            }
        }
        None
    }

    /// What the back of a recess is. A window or a threshold has more lines of the same length behind it, or, when it is no
    /// wider than an opening, nothing.
    fn behind(&self, near: &Near, [b, c]: Piece, outwards: Point, deep: f64, single: bool) -> Back {
        let wide = distance(b, c);
        let middle = [(b[0] + c[0]) * 0.5, (b[1] + c[1]) * 0.5];
        let reach = lines::WALL_MOST.max(deep);
        let to = [middle[0] + outwards[0] * reach, middle[1] + outwards[1] * reach];
        let mut behind = false;
        let mut same = false;
        // Sliding panes: short of the opening each, together as wide.
        let mut panes: Vec<(f64, f64, f64)> = Vec::new();
        near.plan.index.near([middle, to], |i| {
            let e = at(&near.plan.edges, i);
            if e.level == NEVER {
                return;
            }
            let piece = near.plan.piece(i);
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
        for d in &near.drawn {
            let off = d.ends.map(|p| dot(outwards, sub(p, middle)));
            let side = d.ends.map(|p| cross(outwards, sub(p, middle)).abs());
            let level = (off[0] - off[1]).abs() < 0.01 && off[0] > (self.eps * 2.0).max(0.004) && off[0] <= 0.5;
            same |= level && side.iter().all(|s| (s - wide * 0.5).abs() < 0.03) && !d.look.dashed;
            let along = d.ends.map(|p| cross(outwards, sub(p, middle)));
            let (from, to) = (along[0].min(along[1]), along[0].max(along[1]));
            if level && !d.look.dashed && from > -wide * 0.5 - 0.03 && to < wide * 0.5 + 0.03 && to - from > 0.3 && panes.len() < 64 {
                panes.push((from, to, off[0]));
            }
        }
        panes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let reached = panes.iter().fold(-wide * 0.5, |reached, p| if p.0 <= reached + 0.03 { reached.max(p.1) } else { reached });
        let apart = panes.iter().any(|p| panes.iter().any(|q| (p.2 - q.2).abs() > 0.01 && (p.0 - q.0).abs() > 0.3));
        same |= apart && reached >= wide * 0.5 - 0.03;
        if same || !behind && !single && wide <= self.options.gap {
            Back::Opening
        } else if !behind && !single {
            Back::TooWide
        } else {
            Back::Wall
        }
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
    fn shapes(&self, near: &Near, outer: &[Point], holes: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
        let size = outline::area(outer).abs();
        let mut found: Vec<Vec<Point>> = holes;
        found.extend(closed_paths(&near.drawn, self.eps));
        let [low, high] = outline::bounds(outer);
        let mut shapes: Vec<(f64, Vec<Point>)> = found
            .into_iter()
            .filter(|ring| {
                let [l, h] = outline::bounds(ring);
                l[0] >= low[0] && l[1] >= low[1] && h[0] <= high[0] && h[1] <= high[1]
            })
            .map(|ring| outline::straighten(&ring, self.eps))
            .filter(|ring| ring.len() > 2 && ring.len() <= MAX_POINTS / 4 && outline::plain_shape(ring) && !self.is_text(near, ring))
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
    fn is_text(&self, near: &Near, ring: &[Point]) -> bool {
        let Some(&corner) = ring.first() else { return true };
        let mut any = false;
        let mut all = true;
        near.plan.index.near([corner, corner], |i| {
            if distance(corner, foot(corner, near.plan.piece(i)).1) <= self.eps * 2.0 {
                any = true;
                all &= at(&near.plan.edges, i).level == NEVER;
            }
        });
        any && all
    }
}

/// Whether what is within `low` to `high` is larger than furniture.
fn large([low, high]: [Point; 2]) -> bool {
    let (w, h) = (high[0] - low[0], high[1] - low[1]);
    w.max(h) > lines::FURNITURE && w.min(h) > 1.5
}

/// The smallest part of a room of `size` square metres worth asking about.
fn part_worth(size: f64) -> f64 {
    size * 0.001 + 0.02
}
fn on_ring(ring: &[Point], p: Point, within: f64) -> bool {
    ring.iter().zip(ring.iter().cycle().skip(1)).any(|(a, b)| distance(p, foot(p, [*a, *b]).1) <= within)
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
