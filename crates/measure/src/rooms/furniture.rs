//! What is drawn against the walls of a room without being a wall. All lengths are real metres.
use super::index::Piece;
use super::lines::{WALL_MOST, WALL_USUAL};
use super::planar::{Half, OUTSIDE, Planar, twin};
use super::{at, cross, dot, outline, sub, unit};
use crate::{Point, distance};
use std::collections::BTreeSet;

/// Two faces closer than this are more likely the front of a cupboard or a pane than a wall.
const FRONT: f64 = 0.07;
/// As shallow as this, it is a layer of a wall or a skirting.
const SHALLOW: f64 = 0.3;
/// As deep as this, it is not furniture against a wall.
const DEEP: f64 = 1.2;
/// The longest side of a pier or a column beside a wall.
const PIER: f64 = 0.65;
/// The most regions and edges looked at for one piece.
const MOST: usize = 400;

/// The distances of the wall faces alongside a face at `from`, within `reach` on the side `across` points to.
pub(super) fn faces(plan: &Planar, from: Point, across: Point, reach: f64, stops: &impl Fn(Half) -> bool) -> Vec<f64> {
    let ahead = [across[1], -across[0]];
    let mut found: Vec<f64> = Vec::new();
    plan.index.near([from, [from[0] + across[0] * reach, from[1] + across[1] * reach]], |i| {
        if !stops((i as Half).saturating_mul(2)) {
            return;
        }
        let [p, q] = plan.piece(i);
        let (s, t) = (dot(ahead, sub(p, from)), dot(ahead, sub(q, from)));
        if (s > 0.0) == (t > 0.0) || dot(unit(sub(q, p)), across).abs() > 0.3 {
            return;
        }
        let far = dot(across, sub(p, from)) + dot(across, sub(q, p)) * (s / (s - t));
        if far > 0.008 && far <= reach {
            found.push(far);
        }
    });
    found.sort_by(f64::total_cmp);
    found.dedup_by(|a, b| (*a - *b).abs() < 0.006);
    found
}

/// Points along a line, no further apart than a step, each standing for as much of it.
pub(super) fn samples([a, b]: Piece) -> impl Iterator<Item = (Point, f64)> {
    let long = distance(a, b);
    let n = ((long / 0.3).ceil() as usize).clamp(1, 40);
    (0..n).map(move |k| {
        let t = (k as f64 + 0.5) / n as f64;
        ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], long / n as f64)
    })
}

/// The regions reached from `seed` without crossing a wall, unless they are many.
fn cell(plan: &Planar, seed: u32, stops: &impl Fn(Half) -> bool) -> Option<BTreeSet<u32>> {
    let mut found = BTreeSet::from([seed]);
    let mut next = vec![seed];
    while let Some(region) = next.pop() {
        for h in plan.loops(region).iter().flat_map(|h| plan.walk(*h)).filter(|h| !stops(*h)) {
            let beyond = plan.region(twin(h));
            if beyond == OUTSIDE || found.len() > MOST {
                return None;
            }
            if found.insert(beyond) {
                next.push(beyond);
            }
        }
    }
    Some(found)
}

/// The halves round the outside of some regions, which are on their left.
fn round(plan: &Planar, regions: &BTreeSet<u32>) -> Option<Vec<Half>> {
    let edge = |h: Half| !regions.contains(&plan.region(twin(h)));
    let halves: Vec<Half> = regions.iter().flat_map(|r| plan.loops(*r)).flat_map(|h| plan.walk(*h)).filter(|h| edge(*h)).take(MOST + 1).collect();
    if halves.len() > MOST {
        return None;
    }
    let mut left: BTreeSet<Half> = halves.iter().copied().collect();
    let mut best: Option<(f64, Vec<Half>)> = None;
    while let Some(start) = left.pop_first() {
        let mut path = vec![start];
        let mut now = start;
        // Round each corner past the edges that lie inside.
        for _ in 0..MOST * 8 {
            now = plan.next(now);
            if edge(now) {
                if now == start {
                    break;
                }
                left.remove(&now);
                path.push(now);
            } else {
                now = twin(now);
            }
        }
        let ring: Vec<Point> = path.iter().map(|h| plan.point(plan.from(*h))).collect();
        let area = outline::area(&ring);
        if best.as_ref().is_none_or(|(b, _)| area > *b) {
            best = Some((area, path));
        }
    }
    best.map(|(_, path)| path)
}

/// Whether the walls run straight on past both places where the outline `ring` meets them: they are the room's, and what
/// `shared` lets see into the room stands in front.
fn in_front(plan: &Planar, ring: &[Half], shared: &impl Fn(Half) -> bool, stops: &impl Fn(Half) -> bool) -> bool {
    let n = ring.len();
    let mut meets = 0;
    for i in 0..n {
        let (this, next) = (at(ring, i), at(ring, (i + 1) % n));
        if shared(this) == shared(next) {
            continue;
        }
        meets += 1;
        let v = plan.from(next);
        // Along the wall, away from the piece.
        let wall = if shared(this) { next } else { twin(this) };
        let far = plan.point(plan.from(twin(wall)));
        let here = plan.point(v);
        let away = unit(sub(here, far));
        let mut on = false;
        let mut around = twin(this);
        for _ in 0..64 {
            let to = plan.point(plan.from(twin(around)));
            on |= stops(around) && dot(unit(sub(to, here)), away) > 0.995;
            around = plan.next(twin(around));
            if around == twin(this) {
                break;
            }
        }
        if !on {
            return false;
        }
    }
    meets == 2
}

/// The piece against a wall that `seed` is in, if it is one.
fn piece(plan: &Planar, seed: u32, inside: &[bool], stops: &impl Fn(Half) -> bool) -> Option<BTreeSet<u32>> {
    let mut regions = cell(plan, seed, stops)?;
    for layer in 0..4 {
        let ring = round(plan, &regions)?;
        let shared = |h: Half| at(inside, plan.region(twin(h)) as usize);
        if !in_front(plan, &ring, &shared, stops) {
            return None;
        }
        let long = |h: Half| distance(plan.point(plan.from(h)), plan.point(plan.from(twin(h))));
        let mut backed = 0.0;
        let mut open = 0.0;
        let mut behind: std::collections::BTreeMap<u32, f64> = std::collections::BTreeMap::new();
        for h in ring.iter().copied().filter(|h| !shared(*h)) {
            let ends = [plan.point(plan.from(h)), plan.point(plan.from(twin(h)))];
            let d = unit(sub(ends[1], ends[0]));
            for (p, share) in samples(ends) {
                let walled = !faces(plan, p, [d[1], -d[0]], WALL_MOST, stops).is_empty();
                *(if walled { &mut backed } else { &mut open }) += share;
            }
            *behind.entry(plan.region(twin(h))).or_default() += long(h);
        }
        if open > backed * 0.15 {
            return None;
        }
        // The sides of a rectangle as large and as long round.
        let points: Vec<Point> = ring.iter().map(|h| plan.point(plan.from(*h))).collect();
        let (area, half) = (outline::area(&points), ring.iter().map(|h| long(*h)).sum::<f64>() * 0.5);
        let short = half * 0.5 - (half * half * 0.25 - area).max(0.0).sqrt();
        if short >= SHALLOW {
            return (short <= DEEP && half - short > PIER).then(|| filled(plan, regions, &ring));
        }
        if layer == 0 && short >= FRONT {
            return None;
        }
        // A thin front: what is behind it belongs to it.
        let next = behind.into_iter().filter(|(r, _)| *r != OUTSIDE).max_by(|a, b| a.1.total_cmp(&b.1))?.0;
        regions.extend(cell(plan, next, stops)?);
    }
    None
}

/// The regions with all they have inside `ring`, such as a sink in a worktop.
fn filled(plan: &Planar, mut regions: BTreeSet<u32>, ring: &[Half]) -> BTreeSet<u32> {
    let edges: BTreeSet<Half> = ring.iter().map(|h| h / 2).collect();
    let mut next: Vec<u32> = regions.iter().copied().collect();
    while let Some(region) = next.pop() {
        for h in plan.loops(region).iter().flat_map(|h| plan.walk(*h)).filter(|h| !edges.contains(&(h / 2))) {
            let beyond = plan.region(twin(h));
            if beyond != OUTSIDE && regions.insert(beyond) {
                next.push(beyond);
            }
        }
    }
    regions
}

/// Count into the room `inside` what stands against its walls. The regions added.
pub(super) fn count_in(plan: &Planar, inside: &mut [bool], stops: &impl Fn(Half) -> bool) -> Vec<bool> {
    let mut added = vec![false; plan.regions()];
    let mut seen = vec![false; plan.regions()];
    let mut next: Vec<u32> = (0..plan.regions() as u32).filter(|r| *r != OUTSIDE && at(inside, *r as usize)).collect();
    while let Some(region) = next.pop() {
        for h in plan.loops(region).iter().flat_map(|h| plan.walk(*h)).filter(|h| stops(*h)) {
            let seed = plan.region(twin(h));
            if seed == OUTSIDE || at(inside, seed as usize) || at(&seen, seed as usize) {
                continue;
            }
            if let Some(slot) = seen.get_mut(seed as usize) {
                *slot = true;
            }
            for r in piece(plan, seed, inside, stops).into_iter().flatten() {
                for list in [&mut *inside, &mut added] {
                    if let Some(slot) = list.get_mut(r as usize) {
                        *slot = true;
                    }
                }
                next.push(r);
            }
        }
    }
    added
}

/// Whether a good part of `ring`, which has the room on its left, has more faces close behind it than a wall has.
pub(super) fn layered(plan: &Planar, ring: &[Point], stops: &impl Fn(Half) -> bool) -> bool {
    let mut close = 0.0;
    let mut all = 0.0;
    each_side(ring, |p, outwards, share| {
        all += share;
        let faces = faces(plan, p, outwards, WALL_MOST + WALL_USUAL, stops);
        // Further off than most walls are thick, it is more likely the wall behind that has the two faces.
        let near = faces.iter().filter(|f| **f <= WALL_USUAL + 0.15).count();
        if near > 1 || faces.len() > 1 && faces.first().is_some_and(|f| *f > WALL_USUAL) || faces.first().is_some_and(|f| *f < FRONT) {
            close += share;
        }
    });
    close > 1.5 && close > all * 0.15
}

/// How much of `ring` has a wall's other face behind it, from 0 to 1.
pub(super) fn walled(plan: &Planar, ring: &[Point], stops: &impl Fn(Half) -> bool) -> f64 {
    let mut walled = 0.0;
    let mut all = 0.0;
    each_side(ring, |p, outwards, share| {
        all += share;
        if faces(plan, p, outwards, WALL_MOST, stops).iter().any(|f| *f > 0.06) {
            walled += share;
        }
    });
    if all > 0.0 { walled / all } else { 0.0 }
}

fn each_side(ring: &[Point], mut visit: impl FnMut(Point, Point, f64)) {
    let turn = outline::area(ring).signum();
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let d = unit(sub(*b, *a));
        for (p, share) in samples([*a, *b]) {
            visit(p, [d[1] * turn, -d[0] * turn], share);
        }
    }
}

/// How long and how wide a shape is along its longest side, and how much of that it fills.
pub(super) fn frame(ring: &[Point]) -> (f64, f64, f64) {
    let sides = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| sub(*b, *a));
    let d = unit(sides.max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b))).unwrap_or_default());
    let extent = |k: &dyn Fn(&Point) -> f64| ring.iter().map(k).fold(f64::MIN, f64::max) - ring.iter().map(k).fold(f64::MAX, f64::min);
    let (long, wide) = (extent(&|p| dot(d, *p)), extent(&|p| cross(d, *p)));
    let fills = if long * wide > 1e-9 { outline::area(ring).abs() / (long * wide) } else { 1.0 };
    (long.max(wide), long.min(wide), fills)
}
