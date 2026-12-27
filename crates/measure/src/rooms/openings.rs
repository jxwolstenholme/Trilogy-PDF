//! Where walls end, and the straight lines that close the openings between them. All lengths are real metres.
use super::index::{Index, Piece};
use super::lines::WALL_MOST;
use super::outline::straighten;
use super::planar::{Half, Kind, Line, Planar, Quick, WALL};
use super::{TooMany, at, cross, dot, sub, unit};
use crate::{Point, distance};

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
}

/// The wall ends round a closed loop with the room on its left.
fn wall_ends(ring: &[Point], island: bool, out: &mut Vec<WallEnd>) {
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
            if !(-0.02..=WALL_MOST).contains(&depth) || dot(ahead, off) > OUT_OF_LINE || dot(ahead, off) < -WALL_MOST {
                break;
            }
            let back = sub(next, this);
            if dot(unit(back), ahead) < -0.96 && (depth > 0.02 || step == 1) {
                let thick = depth.max(0.0);
                out.push(WallEnd { at: corner, ahead, left: true, thick, face: distance(before, corner), column });
                let ahead = unit([-back[0], -back[1]]);
                out.push(WallEnd { at: this, ahead, left: false, thick, face: distance(this, next), column });
                break;
            }
        }
    }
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

/// What closes the openings up to `most` wide of the region the loops of `plan` in `starts` bound. The third of each is
/// whether it is an opening, rather than the end of a wall left open.
pub(super) fn closures(plan: &Planar, starts: &[Half], most: f64, single: bool, eps: f64) -> Result<Vec<(Piece, bool)>, TooMany> {
    let mut ends: Vec<WallEnd> = Vec::new();
    for (n, h) in starts.iter().enumerate() {
        wall_ends(&straighten(&plan.ring(*h), eps), n > 0, &mut ends);
    }
    if ends.len() > MAX_ENDS {
        return Err(TooMany);
    }
    let spots: Vec<Piece> = ends.iter().map(|e| [e.at, e.at]).collect();
    let index = Index::new(&spots, 0.05)?;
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
    let mut out: Vec<(Piece, bool)> = Vec::new();
    // Both ends of an opening ask for the same line.
    let mut known: Quick<[i64; 4], ()> = Quick::default();
    let mut add = |[a, b]: Piece, opening: bool| {
        let [a, b] = if (a[0], a[1]) <= (b[0], b[1]) { [a, b] } else { [b, a] };
        let key = [a[0], a[1], b[0], b[1]].map(|v| (v * 1e6).round() as i64);
        if distance(a, b) > eps && known.insert(key, ()).is_none() {
            out.push(([a, b], opening));
        }
    };
    let mut met = vec![false; ends.len()];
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
            add([end.at, to], true);
            for k in [i, j] {
                if let Some(m) = met.get_mut(k) {
                    *m = true;
                }
            }
        }
    }
    for (end, met) in ends.iter().zip(&met) {
        // The two faces of a wall that stop side by side, with nothing across.
        let mut mate: Option<(f64, Point)> = None;
        if end.thick <= 0.0 {
            let across = |s: f64| [end.at[0] - end.ahead[1] * WALL_MOST * s, end.at[1] + end.ahead[0] * WALL_MOST * s];
            index.near([across(-1.0), across(1.0)], |j| {
                if let Some(other) = ends.get(j) {
                    let off = sub(other.at, end.at);
                    let (along, side) = (dot(end.ahead, off).abs(), cross(end.ahead, off).abs());
                    if other.thick <= 0.0 && side > 0.02 && side <= WALL_MOST && along < 0.05 && dot(end.ahead, other.ahead) > 0.97 {
                        let nearer = mate.is_none_or(|(b, _)| side < b);
                        if nearer && clear(plan, [end.at, other.at]) {
                            mate = Some((side, other.at));
                        }
                    }
                }
            });
            if let Some((_, to)) = mate {
                add([end.at, to], false);
            }
        }
        let thick = mate.map_or(end.thick, |(t, _)| t);
        let a_wall = thick > 0.02 || single && end.face >= 0.3;
        if *met || end.column || !a_wall || end.face < thick * 1.5 {
            continue;
        }
        // No wall end opposite: on to the wall the opening runs up to.
        let to = [end.at[0] + end.ahead[0] * most, end.at[1] + end.ahead[1] * most];
        let mut hit: Option<(f64, bool)> = None;
        plan.index.near([end.at, to], |k| {
            let [p, q] = plan.piece(k);
            let (s, t) = (cross(end.ahead, sub(p, end.at)), cross(end.ahead, sub(q, end.at)));
            if s.min(t) <= eps && s.max(t) >= -eps && (s - t).abs() > 1e-9 {
                let share = (s / (s - t)).clamp(0.0, 1.0);
                let x = dot(end.ahead, sub(p, end.at)) + dot(end.ahead, sub(q, p)) * share;
                if x > 0.02 && x <= most && hit.is_none_or(|(b, _)| x < b) {
                    hit = Some((x, dot(end.ahead, unit(sub(q, p))).abs() < 0.5));
                }
            }
        });
        if let Some((x, true)) = hit {
            add([end.at, [end.at[0] + end.ahead[0] * x, end.at[1] + end.ahead[1] * x]], true);
        }
    }
    Ok(out)
}

/// The lines of `plan` with the closures added.
pub(super) fn closed(plan: &Planar, closures: &[(Piece, bool)]) -> Vec<Line> {
    let drawn = plan.edges.iter().enumerate().map(|(i, e)| Line { ends: plan.piece(i), level: e.level, kind: e.kind });
    let added = closures.iter().enumerate().map(|(i, (ends, _))| Line { ends: *ends, level: WALL, kind: Kind::Closure(i as u32) });
    drawn.chain(added).collect()
}
