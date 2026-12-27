//! Where walls end, and the straight lines that close the openings between them. All lengths are real metres.
use super::furniture::frame;
use super::index::{Index, Piece};
use super::lines::WALL_THICK;
use super::outline::straighten;
use super::planar::{Groups, Half, Kind, Line, Planar, Quick, WALL};
use super::{TooMany, at, cross, dot, sub, unit};
use crate::{Point, distance};
use std::collections::BTreeSet;

/// The most wall ends looked at.
const MAX_ENDS: usize = 500_000;
/// How far out of line the faces on both sides of an opening may be.
const OUT_OF_LINE: f64 = 0.15;

/// A corner at which a wall stops.
struct WallEnd {
    at: Point,
    /// The way the wall was going.
    ahead: Point,
    /// The room is on the left of that way.
    left: bool,
    /// How thick the wall is here: 0 where its line just stops.
    thick: f64,
    /// How long its face is.
    face: f64,
    /// On a shape of its own no bigger than a column.
    column: bool,
    /// Which of the loops it is on.
    own: usize,
}

/// How far a closure can be relied on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Trust {
    /// It starts or ends at what may well be furniture.
    Doubtful,
    /// It starts or ends at a thin piece that stands on its own: a partition with a door at each end, or a screen.
    Likely,
    Sure,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Closure {
    pub ends: Piece,
    /// An opening, rather than the end of a wall left open.
    pub opening: bool,
    /// From the end of a wall to the end of another.
    pub between: bool,
    pub trust: Trust,
    /// How thick the free-standing piece at an end is, if there is one.
    pub narrow: f64,
}

/// A free-standing shape no wider than this may be furniture.
const BLOCK: f64 = 1.2;
/// One no longer than this may be, whatever its shape.
const SMALL: f64 = 3.0;
/// One no thicker than this is likely a partition.
const THIN: f64 = 0.17;

/// The thickest thing that hangs on a wall.
const HUNG: f64 = 0.25;

/// The wall ends round a closed loop with the room on its left.
fn wall_ends(ring: &[Point], island: bool, own: usize, out: &mut Vec<WallEnd>) {
    let n = ring.len();
    if n < 2 {
        return;
    }
    let point = |i: usize| at(ring, i % n);
    let extent = |k: fn(&Point) -> f64| ring.iter().map(k).fold(f64::MIN, f64::max) - ring.iter().map(k).fold(f64::MAX, f64::min);
    let (w, h) = (extent(|p| p[0]), extent(|p| p[1]));
    let column = island && w.max(h) <= 1.2 && w.max(h) < 2.0 * w.min(h);
    for i in 0..n {
        let (before, corner) = (point(i.saturating_add(n - 1)), point(i));
        let ahead = unit(sub(corner, before));
        for step in 1..n.min(14) {
            let j = i.saturating_add(step);
            let (this, next) = (point(j - 1), point(j));
            let off = sub(this, corner);
            // The wall is on the right.
            let depth = -cross(ahead, off);
            if !(-0.02..=WALL_THICK).contains(&depth) || dot(ahead, off) > OUT_OF_LINE || dot(ahead, off) < -WALL_THICK {
                break;
            }
            let back = sub(next, this);
            if dot(unit(back), ahead) < -0.96 && (depth > 0.02 || step == 1) {
                let thick = depth.max(0.0);
                out.push(WallEnd { at: corner, ahead, left: true, thick, face: distance(before, corner), column, own });
                let ahead = unit([-back[0], -back[1]]);
                out.push(WallEnd { at: this, ahead, left: false, thick, face: distance(this, next), column, own });
                break;
            }
        }
    }
}

/// Whether the shape `ring`, whose edges are `own`, hangs just off a wall, along the longest of its sides.
fn on_a_wall(plan: &Planar, ring: &[Point], own: &BTreeSet<u32>) -> bool {
    /// How far off.
    const OFF: f64 = 0.15;
    let sides = || ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| [*a, *b]);
    let longest = sides().map(|[a, b]| distance(a, b)).fold(0.0, f64::max);
    sides().filter(|[a, b]| distance(*a, *b) > longest * 0.9).any(|[a, b]| {
        let d = unit(sub(b, a));
        [0.15, 0.5, 0.85].iter().all(|t| {
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            [1.0, -1.0].iter().any(|side| {
                let mut beside = false;
                plan.index.near([p, [p[0] - d[1] * side * OFF, p[1] + d[0] * side * OFF]], |i| {
                    let [q, r] = plan.piece(i);
                    let (from, to) = (dot(d, sub(q, p)), dot(d, sub(r, p)));
                    let far = cross(d, sub(q, p)) * side;
                    beside |= !own.contains(&(i as u32))
                        && cross(d, unit(sub(r, q))).abs() < 0.05
                        && from.min(to) <= 0.0
                        && from.max(to) >= 0.0
                        && (0.0..=OFF).contains(&far);
                });
                beside
            })
        })
    })
}

/// Whether nothing crosses the line between `a` and `b` short of its ends.
fn clear(plan: &Planar, [a, b]: Piece) -> bool {
    let long = distance(a, b);
    let d = unit(sub(b, a));
    let mut free = true;
    plan.index.near([a, b], |i| {
        let [p, q] = plan.piece(i);
        let (s, t) = (cross(d, sub(p, a)), cross(d, sub(q, a)));
        if (s > 0.0) != (t > 0.0) {
            let x = dot(d, sub(p, a)) + (dot(d, sub(q, a)) - dot(d, sub(p, a))) * (s / (s - t));
            free &= x < 0.02 || x > long - 0.02;
        }
    });
    free
}

/// What closes the openings up to `most` wide of the region the loops of `plan` in `starts` bound, the first of them
/// from the outside if it is `enclosed`.
pub(super) fn closures(plan: &Planar, starts: &[Half], enclosed: bool, most: f64, single: bool, eps: f64) -> Result<Vec<Closure>, TooMany> {
    let steps = plan.index.steps();
    let mut ends: Vec<WallEnd> = Vec::new();
    // Per loop: how thick it is if it stands free and may be furniture.
    let mut blocks: Vec<Option<f64>> = Vec::with_capacity(starts.len());
    let mut loop_of: Quick<u32, usize> = Quick::default();
    let mut hung: BTreeSet<u32> = BTreeSet::new();
    for (n, h) in starts.iter().enumerate() {
        let ring = straighten(&plan.ring(*h), eps);
        let (long, narrow, fills) = frame(&ring);
        blocks.push(((n > 0 || !enclosed) && (narrow <= BLOCK && fills >= 0.8 || long <= SMALL)).then_some(narrow));
        if at(&blocks, n).is_some() {
            loop_of.extend(plan.walk(*h).map(|h| (h / 2, n)));
        }
        // A towel rail or a radiator is no wall for an opening to end at.
        let fixed = at(&blocks, n).is_some_and(|narrow| narrow <= HUNG) && on_a_wall(plan, &ring, &plan.walk(*h).map(|h| h / 2).collect());
        if fixed {
            hung.extend(plan.walk(*h).map(|h| h / 2));
        } else {
            wall_ends(&ring, n > 0, n, &mut ends);
        }
    }
    if ends.len() > MAX_ENDS {
        return Err(TooMany);
    }
    let spots: Vec<Piece> = ends.iter().map(|e| [e.at, e.at]).collect();
    let index = Index::new(&spots, 0.05, steps)?;
    // Those within `reach` ahead of an end and `aside` of its line.
    let ahead_of = |end: &WallEnd, reach: f64, aside: f64, take: &mut dyn FnMut(usize, &WallEnd, f64, f64)| {
        let mut lane = -aside;
        while lane <= aside + 1e-9 {
            let shift = |by: f64| [end.at[0] + end.ahead[0] * by - end.ahead[1] * lane, end.at[1] + end.ahead[1] * by + end.ahead[0] * lane];
            index.near([shift(0.0), shift(reach)], |j| {
                if let Some(other) = ends.get(j) {
                    let off = sub(other.at, end.at);
                    let (along, side) = (dot(end.ahead, off), cross(end.ahead, off));
                    if along <= reach && side.abs() <= aside {
                        take(j, other, along, side);
                    }
                }
            });
            lane += 0.05;
        }
    };
    let mut out: Vec<(Closure, [usize; 2])> = Vec::new();
    // Both ends of an opening ask for the same line.
    let mut known: Quick<[i64; 4], ()> = Quick::default();
    let mut add = |[a, b]: Piece, opening: bool, between: bool, on: [usize; 2]| {
        let [a, b] = if (a[0], a[1]) <= (b[0], b[1]) { [a, b] } else { [b, a] };
        let key = [a[0], a[1], b[0], b[1]].map(|v| (v * 1e6).round() as i64);
        if distance(a, b) > eps && known.insert(key, ()).is_none() {
            out.push((Closure { ends: [a, b], opening, between, trust: Trust::Sure, narrow: 0.0 }, on));
        }
    };
    let mut met = vec![false; ends.len()];
    // Pieces of one wall with openings between them stand or fall together.
    let mut chains = Groups::new(starts.len());
    for (i, end) in ends.iter().enumerate() {
        let mut best: Option<(f64, usize, Point)> = None;
        ahead_of(end, most, OUT_OF_LINE, &mut |j, other, along, side| {
            let sides = end.left != other.left || end.thick <= 0.0 || other.thick <= 0.0;
            let gap = distance(end.at, other.at);
            if along > 0.02 && sides && dot(end.ahead, other.ahead) < -0.97 && gap <= most {
                let cost = gap + side.abs() * 4.0;
                if best.is_none_or(|(b, ..)| cost < b) && clear(plan, [end.at, other.at]) {
                    best = Some((cost, j, other.at));
                }
            }
        });
        if let Some((_, j, to)) = best {
            let other = ends.get(j);
            add([end.at, to], true, true, [end.own, other.map_or(end.own, |o| o.own)]);
            // The end of a cistern or a boiler, which hardly comes out from the wall, is no wall for a basin to carry on.
            let boxy = |e: &WallEnd| e.thick >= 0.35 && e.face < 0.25;
            if let Some(other) = other
                && !boxy(end)
                && !boxy(other)
                && (end.thick - other.thick).abs() <= 0.12
                && end.thick.min(other.thick) >= 0.5 * end.thick.max(other.thick)
            {
                chains.join(end.own, other.own);
            }
            for k in [i, j] {
                if let Some(m) = met.get_mut(k) {
                    *m = true;
                }
            }
        }
    }
    let mut anchored: Vec<bool> = vec![false; starts.len()];
    for n in (0..starts.len()).filter(|n| at(&blocks, *n).is_none()) {
        let chain = chains.of(n);
        if let Some(slot) = anchored.get_mut(chain) {
            *slot = true;
        }
    }
    let mut free = |n: usize| at(&blocks, n).filter(|_| !at(&anchored, chains.of(n)));
    for (end, met) in ends.iter().zip(&met) {
        // The two faces of a wall that stop side by side, with nothing across.
        let mut mate: Option<(f64, Point)> = None;
        if end.thick <= 0.0 {
            let across = |s: f64| [end.at[0] - end.ahead[1] * WALL_THICK * s, end.at[1] + end.ahead[0] * WALL_THICK * s];
            index.near([across(-1.0), across(1.0)], |j| {
                if let Some(other) = ends.get(j) {
                    let off = sub(other.at, end.at);
                    let (along, side) = (dot(end.ahead, off).abs(), cross(end.ahead, off).abs());
                    if other.thick <= 0.0 && side > 0.02 && side <= WALL_THICK && along < 0.05 && dot(end.ahead, other.ahead) > 0.97 {
                        let nearer = mate.is_none_or(|(b, _)| side < b);
                        if nearer && clear(plan, [end.at, other.at]) {
                            mate = Some((side, other.at));
                        }
                    }
                }
            });
            if let Some((_, to)) = mate {
                add([end.at, to], false, true, [end.own, end.own]);
            }
        }
        let thick = mate.map_or(end.thick, |(t, _)| t);
        let a_wall = thick > 0.02 || single && end.face >= 0.3;
        if *met || end.column || !a_wall || end.face < thick * 1.5 {
            continue;
        }
        // No wall end opposite: on to the wall the opening runs up to.
        let to = [end.at[0] + end.ahead[0] * most, end.at[1] + end.ahead[1] * most];
        let mut hit: Option<(f64, bool, Option<usize>)> = None;
        // Beyond what stands free in between.
        let mut past: Option<(f64, bool)> = None;
        plan.index.near([end.at, to], |k| {
            if hung.contains(&(k as u32)) {
                return;
            }
            let [p, q] = plan.piece(k);
            let (s, t) = (cross(end.ahead, sub(p, end.at)), cross(end.ahead, sub(q, end.at)));
            if s.min(t) <= eps && s.max(t) >= -eps && (s - t).abs() > 1e-9 {
                let share = (s / (s - t)).clamp(0.0, 1.0);
                let x = dot(end.ahead, sub(p, end.at)) + dot(end.ahead, sub(q, p)) * share;
                if x <= 0.02 || x > most {
                    return;
                }
                let across = dot(end.ahead, unit(sub(q, p))).abs() < 0.5;
                let on = loop_of.get(&(k as u32)).copied().filter(|n| free(*n).is_some());
                if hit.is_none_or(|(b, ..)| x < b) {
                    hit = Some((x, across, on));
                }
                if on.is_none() && past.is_none_or(|(b, _)| x < b) {
                    past = Some((x, across));
                }
            }
        });
        let to = |x: f64| [end.at, [end.at[0] + end.ahead[0] * x, end.at[1] + end.ahead[1] * x]];
        if let Some((x, true, on)) = hit {
            add(to(x), true, false, [end.own, on.unwrap_or(end.own)]);
            if let (Some(_), Some((x, true))) = (on, past) {
                add(to(x), true, false, [end.own, end.own]);
            }
        }
    }
    let judged = out.into_iter().map(|(closure, on)| {
        // A shape's own opening is as good as the shape: the door of a small room that stands free.
        let own = closure.between && on[0] == on[1];
        let narrow = on.into_iter().filter(|_| !own).filter_map(&mut free).fold(None, |most: Option<f64>, n| Some(most.map_or(n, |m| m.max(n))));
        let trust = match narrow {
            None => Trust::Sure,
            Some(n) if n <= THIN => Trust::Likely,
            Some(_) => Trust::Doubtful,
        };
        Closure { trust, narrow: narrow.unwrap_or_default(), ..closure }
    });
    Ok(judged.collect())
}

/// The lines of `plan` with the closures added.
pub(super) fn closed(plan: &Planar, closures: &[Closure]) -> Vec<Line> {
    let drawn = plan.edges.iter().enumerate().map(|(i, e)| Line { ends: plan.piece(i), level: e.level, kind: e.kind });
    let added = closures.iter().enumerate().map(|(i, c)| Line { ends: c.ends, level: WALL, kind: Kind::Closure(i as u32) });
    drawn.chain(added).collect()
}
