//! What stands along the walls of a room and could be furniture or a piece of wall: the same lines on paper. Rather than
//! settle it unseen, both readings are worked out, and whoever asked can choose. All lengths are real metres.
use super::furniture::{MOST, frame};
use super::index::Piece;
use super::planar::{Groups, Half, Kind, Line, OUTSIDE, Planar, WALL, twin};
use super::steps::Steps;
use super::{Part, at, cross, dot, evidence, foot, outline, sub, unit};
use crate::{Point, cutouts, distance};
use std::collections::{BTreeMap, BTreeSet};

/// The thickest wall.
const WALL_DEEP: f64 = 0.75;
/// The deepest thing taken for a part: a bed.
const DEEP: f64 = 2.05;
/// The largest, in square metres.
const LARGEST: f64 = 8.0;
/// A strip thinner than this has something behind it: a front, a skirting, a pane.
const FRONT: f64 = 0.07;
/// The deepest layer on a wall: a skirting, a lining, the leaf of a cavity wall.
pub(super) const LAYER: f64 = 0.26;
/// How long a side has to be to say anything.
const SHORT: f64 = 0.04;

/// An outline, what it goes round without, and the regions of the plan inside.
type Shape = (Vec<Point>, Vec<Vec<Point>>, Vec<u32>);

/// Something that may belong to the room or to its walls.
pub(super) struct Found {
    /// The regions of the plan it is made of.
    pub regions: Vec<u32>,
    pub outline: Vec<Point>,
    pub holes: Vec<Vec<Point>>,
    /// Whether it is taken for floor.
    pub counted: bool,
    /// Whether it stands in the room, rather than being a layer on a wall, the end of one or a bay in one.
    pub apart: bool,
}

/// What is beyond a side of a space.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Room,
    /// The outdoors, another room, a shaft.
    Open,
    Space(u32),
}

/// A space closed all round by lines that stop: a room, the inside of a wall, a piece of furniture.
#[derive(Default)]
pub(super) struct Space {
    pub halves: Vec<Half>,
    pub regions: Vec<u32>,
    pub area: f64,
    pub around: f64,
    beside: BTreeMap<Side, f64>,
    marked: bool,
    /// The area of what lies in it on its own, as a hob in a worktop, and how long round that is.
    within: [f64; 2],
}
impl Space {
    /// How thick it is: the short side of a rectangle as large and as long round.
    pub fn thick(&self) -> f64 {
        thickness(self.area + self.within[0], self.around - self.within[1])
    }
    fn on(&self, side: Side) -> f64 {
        self.beside.get(&side).copied().unwrap_or(0.0)
    }
    pub fn neighbours(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        self.beside.iter().filter_map(|(s, l)| if let Side::Space(n) = s { Some((*n as usize, *l)) } else { None })
    }
}
fn thickness(area: f64, around: f64) -> f64 {
    let half = around * 0.5;
    half * 0.5 - (half * half * 0.25 - area).max(0.0).sqrt()
}

/// The room and the lines round it.
pub(super) struct Around<'a, F: Fn(Half) -> bool> {
    pub plan: &'a Planar,
    pub stops: F,
    /// The outline found; without one, all that is reached from the click is the room.
    pub outer: Option<&'a [Point]>,
    /// The region of the click.
    pub start: u32,
    /// The regions taken for furniture already.
    pub counted: &'a [bool],
    pub eps: f64,
    pub steps: &'a Steps,
}

impl<F: Fn(Half) -> bool> Around<'_, F> {
    pub fn length(&self, h: Half) -> f64 {
        distance(self.plan.point(self.plan.from(h)), self.plan.point(self.plan.from(twin(h))))
    }
    /// The way a half runs.
    fn ahead(&self, h: Half) -> Point {
        unit(sub(self.plan.point(self.plan.from(twin(h))), self.plan.point(self.plan.from(h))))
    }
    /// Whether just beyond the middle of `h` is within the outline.
    fn within(&self, h: Half, [low, high]: [Point; 2]) -> bool {
        let Some(outer) = self.outer else { return true };
        let (a, b) = (self.plan.point(self.plan.from(h)), self.plan.point(self.plan.from(twin(h))));
        let d = self.ahead(h);
        let off = (self.eps * 2.0).max(0.004);
        let p = [(a[0] + b[0]) * 0.5 + d[1] * off, (a[1] + b[1]) * 0.5 - d[0] * off];
        (0..2).all(|k| (at(&low, k)..=at(&high, k)).contains(&at(&p, k))) && self.steps.take(outer.len() / 8 + 1) && cutouts::contains(outer, p)
    }

    /// Tells of a half whether just across it is a slit that only the outline shuts off: the floor behind a radiator is no
    /// other room, and what stands before it no wall.
    fn slits(&self) -> impl Fn(Half) -> bool + use<'_, F> {
        /// Narrower than any cupboard.
        const NARROW: f64 = 0.2;
        let plan = self.plan;
        let halves = || (0..plan.edges.len() as Half).map(|i| i.saturating_mul(2)).filter(|h| (self.stops)(*h));
        let drawn = halves().map(|h| Line { ends: plan.piece((h / 2) as usize), level: WALL, kind: Kind::Drawn });
        let lines: Vec<Line> = self.outer.map(|outer| drawn.chain(sides(outer)).collect()).unwrap_or_default();
        let cut = Planar::new(&lines, self.eps, self.steps).ok();
        let narrow: Vec<bool> = cut
            .iter()
            .flat_map(|cut| (0..cut.regions() as u32).map(move |r| (cut, r)))
            .map(|(cut, r)| {
                let rings = || cut.loops(r).iter().map(|h| cut.ring(*h));
                let around = rings().map(|ring| sides(&ring).map(|l| distance(l.ends[0], l.ends[1])).sum::<f64>()).sum();
                r != OUTSIDE && thickness(rings().map(|ring| outline::area(&ring)).sum::<f64>().abs(), around) <= NARROW
            })
            .collect();
        let off = self.eps * 4.0;
        move |h| {
            let (p, d) = (super::middle([plan.point(plan.from(h)), plan.point(plan.from(twin(h)))]), self.ahead(h));
            cut.as_ref().is_some_and(|cut| at(&narrow, cut.region_at([p[0] + d[1] * off, p[1] - d[0] * off]) as usize))
        }
    }

    /// The spaces the lines make, the room's own first.
    fn spaces(&self) -> Vec<Space> {
        let plan = self.plan;
        let mut groups = Groups::new(plan.regions());
        let halves = (plan.edges.len() as u32).saturating_mul(2);
        for h in (0..halves).step_by(2).filter(|h| !(self.stops)(*h)) {
            groups.join(plan.region(h) as usize, plan.region(twin(h)) as usize);
        }
        let own = groups.of(self.start as usize);
        let outside = groups.of(OUTSIDE as usize);
        let mut number: BTreeMap<usize, u32> = BTreeMap::from([(own, 0)]);
        let mut spaces: Vec<Space> = vec![Space::default()];
        let mut of = vec![0u32; plan.regions()];
        for r in 0..plan.regions() {
            let g = groups.of(r);
            let n = *number.entry(g).or_insert_with(|| {
                spaces.push(Space::default());
                (spaces.len() - 1) as u32
            });
            if let Some(slot) = of.get_mut(r) {
                *slot = n;
            }
            if let Some(space) = spaces.get_mut(n as usize) {
                space.regions.push(r as u32);
                space.marked |= at(self.counted, r);
            }
        }
        let outside = number.get(&outside).copied().unwrap_or(0);
        let bounds = outline::bounds(self.outer.unwrap_or_default());
        let slit = self.slits();
        for h in 0..halves {
            let (n, m) = (at(&of, plan.region(h) as usize), at(&of, plan.region(twin(h)) as usize));
            let long = self.length(h);
            // The area to the left of every side, those not stopping included: they cancel out.
            let [a, b] = [plan.point(plan.from(h)), plan.point(plan.from(twin(h)))];
            let beyond = match m {
                _ if n == m || n == 0 => None,
                0 if self.within(h, bounds) || slit(h) => Some(Side::Room),
                0 => Some(Side::Open),
                m if m == outside => Some(Side::Open),
                m => Some(Side::Space(m)),
            };
            if let Some(space) = spaces.get_mut(n as usize) {
                space.area += cross(a, b) * 0.5;
                if let Some(side) = beyond {
                    space.around += long;
                    space.halves.push(h);
                    *space.beside.entry(side).or_default() += long;
                }
            }
        }
        if outside > 0
            && let Some(space) = spaces.get_mut(outside as usize)
        {
            space.area = f64::MAX;
        }
        let alone: Vec<(usize, [f64; 2])> = spaces
            .iter()
            .filter(|s| s.beside.len() == 1 && s.area <= LARGEST)
            .filter_map(|s| s.neighbours().next().map(|(m, long)| (m, [s.area, long])))
            .collect();
        for (m, [area, long]) in alone {
            if let Some(space) = spaces.get_mut(m).filter(|s| s.beside.len() > 1) {
                space.within = [space.within[0] + area, space.within[1] + long];
            }
        }
        spaces
    }

    /// Whether the side of `space` towards the room has a corner that sticks out into it: one of its own, or its end beside
    /// something in front of it, as at the back of a sofa.
    fn sticks_out(&self, spaces: &[Space], what: &Told, space: &Space) -> bool {
        let bounds = outline::bounds(self.outer.unwrap_or_default());
        let room = |h: Half| space.on(Side::Room) > 0.0 && self.faces_room(spaces, h, bounds);
        let front = |h: Half| {
            let beyond = self.plan.region(twin(h));
            space.neighbours().any(|(m, _)| {
                what.near(m) && !what.shut(m) && spaces.get(m).is_some_and(|s| s.thick() > FRONT && s.regions.binary_search(&beyond).is_ok())
            })
        };
        let sides: Vec<(Half, bool)> = space.halves.iter().filter(|h| self.length(**h) > SHORT).map(|h| (*h, room(*h))).collect();
        let sides: Vec<(Half, bool)> = sides.into_iter().filter(|(h, room)| *room || front(*h)).collect();
        let from: BTreeMap<u32, (Half, bool)> = sides.iter().map(|(h, room)| (self.plan.from(*h), (*h, *room))).collect();
        let end = |h: Half, room: bool| room && self.length(h) <= LAYER;
        sides.iter().any(|(h, own)| {
            from.get(&self.plan.from(twin(*h)))
                .is_some_and(|(next, also)| cross(self.ahead(*h), self.ahead(*next)) > 0.5 && (*own && *also || end(*h, *own) || end(*next, *also)))
        })
    }
    fn faces_room(&self, spaces: &[Space], h: Half, bounds: [Point; 2]) -> bool {
        let beyond = self.plan.region(twin(h));
        spaces.first().is_some_and(|s| s.regions.binary_search(&beyond).is_ok()) && self.within(h, bounds)
    }

    /// What may belong to the room or to its walls.
    pub fn find(&self) -> Vec<Found> {
        self.look(&[]).0
    }

    /// [`Self::find`], whether something thin was taken for a wall, and the stretches of the outline, closed with `openings`,
    /// that have nothing to go by.
    pub fn look(&self, openings: &[Piece]) -> (Vec<Found>, bool, Vec<Piece>) {
        let spaces = self.spaces();
        if !self.steps.take(spaces.len().saturating_add(self.plan.edges.len())) {
            return (Vec::new(), false, Vec::new());
        }
        let mut what = Told::new(&spaces);
        if self.outer.is_none() {
            what.long_walls(&spaces);
        }
        let layer: Vec<bool> =
            spaces.iter().enumerate().map(|(n, s)| what.near(n) && !s.marked && !what.shut(n) && self.is_layer(&spaces, &what, s)).collect();
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut found = Vec::new();
        for n in (1..spaces.len()).filter(|n| what.near(*n) || spaces.get(*n).is_some_and(|s| s.marked)) {
            let marked = spaces.get(n).is_some_and(|s| s.marked);
            if seen.contains(&n) || what.shut(n) && !marked || spaces.get(n).is_none_or(|s| s.on(Side::Room) <= 0.0 && !s.marked) {
                continue;
            }
            let flat = at(&layer, n);
            let joins = |m: usize| {
                let thin = || spaces.get(m).is_some_and(|s| s.thick() <= LAYER);
                m > 0 && (!what.shut(m) || spaces.get(m).is_some_and(|s| s.marked)) && at(&layer, m) == flat && (!flat || !what.near(m) || thin())
                    || flat && m > 0 && !what.shut(m) && !what.near(m) && thin()
            };
            let mut cluster = BTreeSet::from([n]);
            let mut next = vec![n];
            while let Some(i) = next.pop() {
                for (m, _) in spaces.get(i).into_iter().flat_map(Space::neighbours) {
                    if joins(m) && cluster.len() <= MOST && cluster.insert(m) {
                        next.push(m);
                    }
                }
            }
            seen.extend(cluster.iter().copied());
            if let Some(part) = self.judged(&spaces, &what, &cluster, flat) {
                found.push(part);
            } else if marked || cluster.iter().any(|n| spaces.get(*n).is_some_and(|s| s.marked)) {
                // Counted already, so it is shown.
                let bounds = outline::bounds(self.outer.unwrap_or_default());
                let here = |s: &Space| s.halves.iter().any(|h| self.within(twin(*h), bounds));
                let only: BTreeSet<usize> = cluster.into_iter().filter(|n| spaces.get(*n).is_some_and(|s| s.marked && here(s))).collect();
                found.extend(self.drawn(&spaces, &only).map(|(outline, holes, regions)| Found {
                    regions,
                    outline,
                    holes,
                    counted: true,
                    apart: true,
                }));
            }
        }
        let thin = self.outer.is_some() && spaces.iter().enumerate().any(|(n, s)| what.near(n) && slight(&spaces, &what, s));
        let missing = self.outer.map_or_else(Vec::new, |outer| {
            let shown = |n: usize| spaces.get(n).is_some_and(|s| found.iter().any(|f| s.regions.iter().any(|r| f.regions.contains(r))));
            evidence::missing(self, &spaces, &what, outer, openings, &shown)
        });
        (found, thin, missing)
    }

    /// Whether `space` is a thin strip along a wall from corner to corner.
    fn is_layer(&self, spaces: &[Space], what: &Told, space: &Space) -> bool {
        let thick = space.thick();
        if thick > LAYER || space.area / thick.max(1e-6) < thick * 4.0 || self.sticks_out(spaces, what, space) {
            return false;
        }
        // A front has a cupboard behind it.
        let (mut wall, mut behind) = (0.0, 0.0);
        for (m, long) in space.neighbours() {
            let deep = spaces.get(m).is_some_and(|s| s.thick() > LAYER);
            *(if what.shut(m) || !deep { &mut wall } else { &mut behind }) += long;
        }
        thick >= FRONT || behind <= wall
    }

    fn drawn(&self, spaces: &[Space], cluster: &BTreeSet<usize>) -> Option<Shape> {
        let own = |side: &Side| matches!(side, Side::Space(m) if cluster.contains(&(*m as usize)));
        let regions: BTreeSet<u32> = cluster.iter().filter_map(|n| spaces.get(*n)).flat_map(|s| s.regions.iter().copied()).collect();
        if !cluster.iter().filter_map(|n| spaces.get(*n)).any(|s| s.beside.keys().any(|side| !own(side))) {
            return None;
        }
        let edges: BTreeSet<usize> = cluster
            .iter()
            .filter_map(|n| spaces.get(*n))
            .flat_map(|s| s.halves.iter())
            .filter(|h| !regions.contains(&self.plan.region(twin(**h))))
            .map(|h| (*h / 2) as usize)
            .collect();
        let lines: Vec<Line> = edges.into_iter().map(|i| Line { ends: self.plan.piece(i), level: WALL, kind: Kind::Drawn }).collect();
        let (outline, holes) = round(&lines, self.eps, self.steps)?;
        Some((outline, holes, regions.into_iter().collect()))
    }

    /// The part `cluster` makes, if it may be one, and how it is taken.
    fn judged(&self, spaces: &[Space], what: &Told, cluster: &BTreeSet<usize>, flat: bool) -> Option<Found> {
        if cluster.len() > MOST {
            return None;
        }
        let mut beside = [0.0f64; 3];
        let mut area = 0.0;
        for space in cluster.iter().filter_map(|n| spaces.get(*n)) {
            area += space.area;
            for (side, long) in &space.beside {
                let slot = match side {
                    Side::Room => 0,
                    Side::Open => 1,
                    Side::Space(m) if cluster.contains(&(*m as usize)) => continue,
                    Side::Space(m) if what.open(*m as usize) => 1,
                    Side::Space(_) => 2,
                };
                if let Some(slot) = beside.get_mut(slot) {
                    *slot += *long;
                }
            }
        }
        let [room, open, wall] = beside;
        let around = room + open + wall;
        let thick = thickness(area, around);
        if area > LARGEST || thick > DEEP || room <= SHORT || open > (open + wall) * 0.15 || wall < around * 0.02 {
            return None;
        }
        let (outline, holes, regions) = self.drawn(spaces, cluster)?;
        let long = area / thick.max(1e-6);
        // Out from a wall into the room, and as thin as one.
        let stub = room > around * 0.75 && thick <= 0.4 && long > thick * 2.5;
        // All round the room, as the inside leaf of a cavity wall is.
        let leaf = thick <= 0.4 && room > spaces.iter().map(|s| s.on(Side::Room)).sum::<f64>() * 0.5;
        let flush = leaf || self.is_flush(spaces, cluster);
        let marked = cluster.iter().any(|n| spaces.get(*n).is_some_and(|s| s.marked));
        // A column against the wall: about square, with nothing drawn on it. A pan or a basin is round at its front.
        let column = {
            let (long, short, fills) = frame(&outline);
            let plain = cluster.len() == 1
                && regions.len() == 1
                && holes.is_empty()
                && cluster.iter().all(|n| spaces.get(*n).is_some_and(|s| s.within[1] <= 0.0));
            plain && outline.len() < 6 && long <= 0.6 && short >= 0.25 && (long > 0.45 || long <= short * 1.4) && fills > 0.9
        };
        let apart = !flat && !stub && !flush && !column;
        Some(Found { regions, outline, holes, counted: apart || marked, apart })
    }

    /// Whether the wall runs on along the front of `cluster` at both its ends, so that it lies in the wall.
    fn is_flush(&self, spaces: &[Space], cluster: &BTreeSet<usize>) -> bool {
        let bounds = outline::bounds(self.outer.unwrap_or_default());
        let front: Vec<Half> = cluster
            .iter()
            .filter_map(|n| spaces.get(*n))
            .filter(|s| s.on(Side::Room) > 0.0)
            .flat_map(|s| s.halves.iter().copied())
            .filter(|h| self.faces_room(spaces, *h, bounds))
            .collect();
        let starts: BTreeSet<u32> = front.iter().map(|h| self.plan.from(*h)).collect();
        let ends: BTreeSet<u32> = front.iter().map(|h| self.plan.from(twin(*h))).collect();
        let (mut met, mut on) = (0, 0);
        for h in front {
            for (end, away) in [(h, true), (twin(h), false)] {
                let v = self.plan.from(end);
                if if away { ends.contains(&v) } else { starts.contains(&v) } {
                    continue;
                }
                met += 1;
                let d = self.ahead(end);
                let mut around = end;
                for _ in 0..64 {
                    around = self.plan.next(twin(around));
                    if around == end {
                        break;
                    }
                    if (self.stops)(around) && dot(self.ahead(around), d) < -0.995 {
                        on += 1;
                        break;
                    }
                }
            }
        }
        met > 0 && met == on
    }
}

/// Whether what is taken for a wall between the room and another is thinner than walls are, or thin and shut off at its ends
/// by walls that run on, as a pipe or a cable tray across the room is.
fn slight(spaces: &[Space], what: &Told, space: &Space) -> bool {
    let thick = space.thick();
    let beyond = space.on(Side::Open) + space.neighbours().filter(|(m, _)| what.open(*m)).map(|(_, l)| l).sum::<f64>();
    if space.marked || space.on(Side::Room).min(beyond) < 1.0 || thick > 0.15 {
        return false;
    }
    let ends: Vec<(usize, f64)> = space.neighbours().filter(|(m, l)| !what.open(*m) && *l <= thick * 2.5).collect();
    let wall = |(m, _): &(usize, f64)| what.shut(*m) && spaces.get(*m).is_some_and(|s| s.thick() > thick * 1.4);
    let long: f64 = ends.iter().map(|(_, l)| l).sum();
    thick < 0.04 || space.area / thick.max(1e-6) > 1.5 && long > thick * 1.6 && ends.iter().any(wall)
}

/// Whether `space` has only its back, `out` long, to what is open: a basin against a wall that is itself open somewhere. A
/// wall has the room along one side and the open along the other.
fn backs_on(space: &Space, out: f64) -> bool {
    let thick = space.thick();
    space.area <= 0.8 && thick >= 0.15 && space.area <= thick * thick * 3.0 && space.around > out * 1.9
}

/// What the spaces round a room were told to be.
pub(super) struct Told {
    open: Vec<bool>,
    wall: Vec<bool>,
    near: Vec<bool>,
}
impl Told {
    fn new(spaces: &[Space]) -> Self {
        let mut near: Vec<bool> = spaces.iter().enumerate().map(|(n, s)| n > 0 && s.on(Side::Room) > SHORT).collect();
        // What is behind a thin front is as good as in the room.
        for _ in 0..3 {
            let more: Vec<usize> = spaces
                .iter()
                .enumerate()
                .filter(|(n, s)| at(&near, *n) && s.thick() < FRONT)
                .flat_map(|(_, s)| s.neighbours())
                .filter(|(_, long)| *long > SHORT)
                .map(|(m, _)| m)
                .collect();
            for m in more {
                if let Some(slot) = near.get_mut(m) {
                    *slot = m > 0;
                }
            }
        }
        // A bed is as large as a small room, but nothing is between it and this one.
        let large = |s: &Space| s.area > LARGEST && s.thick() > WALL_DEEP || s.thick() > if s.on(Side::Room) > s.around * 0.2 { DEEP } else { 1.35 };
        let mut open: Vec<bool> = spaces.iter().enumerate().map(|(n, s)| n > 0 && large(s)).collect();
        let borders = |s: &Space, open: &[bool]| s.on(Side::Open) + s.neighbours().filter(|(m, _)| at(open, *m)).map(|(_, l)| l).sum::<f64>();
        let walls = |open: &[bool]| -> Vec<bool> {
            let wall = |(n, s): (usize, &Space)| {
                let out = borders(s, open);
                n > 0 && !at(open, n) && s.thick() <= WALL_DEEP && (out >= 0.3 || out > s.around * 0.15) && !(at(&near, n) && backs_on(s, out))
            };
            spaces.iter().enumerate().map(wall).collect()
        };
        let first = walls(&open);
        // A cupboard or a shaft behind a wall. Behind something thicker it is the back of it, as of a wardrobe with a rail.
        let deep = |m: usize| at(&near, m) && !at(&first, m) && spaces.get(m).is_some_and(|s| s.thick() >= LAYER);
        let shaft = |n: usize, s: &Space| {
            n > 0
                && !at(&near, n)
                && !at(&first, n)
                && s.thick() >= 0.3
                && s.area >= 0.25
                && s.beside.len() > 1
                && !s.neighbours().any(|(m, _)| deep(m))
        };
        for (n, s) in spaces.iter().enumerate() {
            if shaft(n, s)
                && let Some(slot) = open.get_mut(n)
            {
                *slot = true;
            }
        }
        // Half of a deep cupboard has the other half behind it, as a wall has a shaft: only a thin one is a wall.
        let wall = walls(&open).into_iter().zip(first).zip(spaces).map(|((now, first), s)| first || now && s.thick() < LAYER).collect();
        Self { open, wall, near }
    }
    /// With all that is reached for the room, a wall has it on both sides.
    fn long_walls(&mut self, spaces: &[Space]) {
        for ((n, s), wall) in spaces.iter().enumerate().zip(&mut self.wall) {
            let thick = s.thick();
            let long = s.area / thick.max(1e-6);
            let seen = s.on(Side::Room) + s.on(Side::Open);
            *wall |= n > 0 && !at(&self.open, n) && thick <= 0.45 && (long > 2.5 && seen > s.around * 0.5 || long > 1.2 && seen > s.around * 0.66);
        }
    }
    pub fn wall(&self, n: usize) -> bool {
        at(&self.wall, n)
    }
    pub fn open(&self, n: usize) -> bool {
        at(&self.open, n)
    }
    /// Neither the room nor anything in it.
    fn shut(&self, n: usize) -> bool {
        n == 0 || at(&self.open, n) || at(&self.wall, n)
    }
    fn near(&self, n: usize) -> bool {
        at(&self.near, n)
    }
}

/// The pieces of `outer` that `inner` hasn't. Lengths are in metres.
pub(super) fn between(outer: &[Point], inner: &[Point], eps: f64, steps: &Steps) -> Vec<Vec<Point>> {
    let lines: Vec<Line> = sides(outer).chain(sides(inner)).collect();
    let Ok(plan) = Planar::new(&lines, eps, steps) else { return Vec::new() };
    let own = |r: &u32| {
        let p = middle(&plan, *r);
        p.is_some_and(|p| cutouts::contains(outer, p) && !cutouts::contains(inner, p))
    };
    (0..plan.regions() as u32).filter(own).filter_map(|r| plan.loops(r).first()).map(|h| outline::straighten(&plan.ring(*h), eps)).collect()
}
/// The pieces of `part` that are in `outer`, or that aren't.
pub(super) fn pieces(part: &Part, outer: &[Point], inside: bool, eps: f64, steps: &Steps) -> Vec<Part> {
    let lines: Vec<Line> = sides(&part.outline).chain(part.holes.iter().flat_map(|h| sides(h))).chain(sides(outer)).collect();
    let Ok(plan) = Planar::new(&lines, eps, steps) else { return Vec::new() };
    let own: Vec<bool> =
        (0..plan.regions() as u32).map(|r| middle(&plan, r).is_some_and(|p| part.contains(p) && cutouts::contains(outer, p) == inside)).collect();
    let side = |h: Half| at(&own, plan.region(h) as usize);
    let mut groups = Groups::new(plan.regions());
    let halves = || (0..(plan.edges.len() as u32).saturating_mul(2)).step_by(2);
    for h in halves().filter(|h| side(*h) && side(twin(*h))) {
        groups.join(plan.region(h) as usize, plan.region(twin(h)) as usize);
    }
    let mut round_of: BTreeMap<usize, Vec<Line>> = BTreeMap::new();
    for h in halves().filter(|h| side(*h) != side(twin(*h))) {
        let own = plan.region(if side(h) { h } else { twin(h) });
        round_of.entry(groups.of(own as usize)).or_default().push(Line { ends: plan.piece((h / 2) as usize), level: WALL, kind: Kind::Drawn });
    }
    let made = round_of.into_values().filter_map(|lines| round(&lines, eps, steps));
    made.map(|(outline, holes)| Part { outline, holes, counted: part.counted }).collect()
}
/// Whether nothing is in both `a` and `b`.
pub(super) fn apart(a: &[Point], b: &[Point], eps: f64, steps: &Steps) -> bool {
    let ([al, ah], [bl, bh]) = (outline::bounds(a), outline::bounds(b));
    if (0..2).any(|k| at(&al, k) > at(&bh, k) - eps || at(&bl, k) > at(&ah, k) - eps) {
        return true;
    }
    let lines: Vec<Line> = sides(a).chain(sides(b)).collect();
    let Ok(plan) = Planar::new(&lines, eps, steps) else { return false };
    let mut inner = (0..plan.regions() as u32).filter_map(|r| middle(&plan, r));
    !inner.any(|p| cutouts::contains(a, p) && cutouts::contains(b, p))
}
fn sides(ring: &[Point]) -> impl Iterator<Item = Line> + '_ {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| Line { ends: [*a, *b], level: WALL, kind: Kind::Drawn })
}
/// Whether `ring` is as large as a room.
pub(super) fn roomy(ring: &[Point]) -> bool {
    let area = outline::area(ring).abs();
    let around = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).sum();
    area > 4.0 && thickness(area, around) > 1.5
}

/// The outline round what `lines` enclose, and what it leaves out.
fn round(lines: &[Line], eps: f64, steps: &Steps) -> Option<(Vec<Point>, Vec<Vec<Point>>)> {
    let plan = Planar::new(lines, eps, steps).ok()?;
    // Across every line is the other side.
    let mut within: Vec<Option<bool>> = vec![None; plan.regions()];
    let mut next = vec![(OUTSIDE, false)];
    while let Some((region, side)) = next.pop() {
        match within.get_mut(region as usize) {
            Some(slot @ None) => *slot = Some(side),
            _ => continue,
        }
        for h in plan.loops(region).iter().flat_map(|h| plan.walk(*h)) {
            let beyond = plan.region(twin(h));
            if beyond != region {
                next.push((beyond, !side));
            }
        }
    }
    let largest = |rings: Vec<Vec<Point>>| rings.into_iter().max_by(|a, b| outline::area(a).abs().total_cmp(&outline::area(b).abs()));
    let outer = largest(plan.loops(OUTSIDE).iter().flat_map(|h| outline::rings(&plan, *h, eps)).collect())?;
    let holes = (1..plan.regions() as u32)
        .filter(|r| within.get(*r as usize).copied().flatten() == Some(false))
        .filter_map(|r| plan.loops(r).first())
        .filter_map(|h| largest(outline::rings(&plan, *h, eps)))
        .filter(|ring| ring.iter().all(|p| cutouts::contains(&outer, *p) || on_edge(&outer, *p, eps)))
        .collect();
    Some((outer, holes))
}
pub(super) fn on_edge(ring: &[Point], p: Point, eps: f64) -> bool {
    ring.iter().zip(ring.iter().cycle().skip(1)).any(|(a, b)| distance(p, foot(p, [*a, *b]).1) <= eps * 2.0)
}

/// A part's outline, what that leaves out, and whether it is counted.
pub(super) type Choice<'a> = (&'a [Point], &'a [Vec<Point>], bool);

/// `outer` with the parts counted taken in and the others left out. Lengths are in what `eps` is.
pub(super) fn chosen(outer: &[Point], parts: &[Choice<'_>], eps: f64) -> Option<Vec<Point>> {
    let steps = Steps::new(20_000_000);
    let mut lines: Vec<Line> = sides(outer).collect();
    for (outline, holes, _) in parts {
        lines.extend(sides(outline));
        holes.iter().for_each(|h| lines.extend(sides(h)));
    }
    let plan = Planar::new(&lines, eps, &steps).ok()?;
    let inside: Vec<bool> = (0..plan.regions() as u32)
        .map(|r| {
            let Some(p) = middle(&plan, r) else { return false };
            let on = |outline: &[Point], holes: &[Vec<Point>]| cutouts::contains(outline, p) && !holes.iter().any(|h| cutouts::contains(h, p));
            match parts.iter().find(|(outline, holes, _)| on(outline, holes)) {
                Some((_, _, counted)) => *counted,
                None => cutouts::contains(outer, p),
            }
        })
        .collect();
    let side = |h: Half| at(&inside, plan.region(h) as usize);
    let edges: Vec<Line> = plan
        .edges
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let h = (*i as Half).saturating_mul(2);
            side(h) != side(twin(h))
        })
        .map(|(i, _)| Line { ends: plan.piece(i), level: WALL, kind: Kind::Drawn })
        .collect();
    let (ring, _) = round(&edges, eps, &steps)?;
    (ring.len() > 2 && !outline::crosses_itself(&ring)).then_some(ring)
}

/// A point inside `region`, as far from its edge as there is room for.
fn middle(plan: &Planar, region: u32) -> Option<Point> {
    let ring = plan.ring(*plan.loops(region).first().filter(|_| region != OUTSIDE)?);
    let sides = || ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| [*a, *b]);
    let long = sides().max_by(|a, b| distance(a[0], a[1]).total_cmp(&distance(b[0], b[1])))?;
    let d = unit(sub(long[1], long[0]));
    let mut off = outline::area(&ring) / sides().map(|[a, b]| distance(a, b)).sum::<f64>().max(1e-12);
    // What lies in it, as the room does in the lining of its walls, may be there.
    for _ in 0..12 {
        let p = [(long[0][0] + long[1][0]) * 0.5 - d[1] * off, (long[0][1] + long[1][1]) * 0.5 + d[0] * off];
        if plan.region_at(p) == region {
            return Some(p);
        }
        off *= 0.5;
    }
    None
}
