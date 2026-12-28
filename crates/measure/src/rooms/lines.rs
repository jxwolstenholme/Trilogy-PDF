//! Which of a drawing's lines are walls. All lengths are real metres.
use super::details::details;
use super::index::{Index, Piece};
use super::planar::{Edge, Groups, Kind, LONE, Level, Line, NEVER, Planar, Quick, WALL, Welder, turn};
use super::steps::Steps;
use super::{TooMany, at, cross, dot, foot, middle, sub, unit};
use crate::snap::Look;
use crate::{Point, distance};

/// The thickest wall whose two faces are taken for one.
pub(super) const WALL_MOST: f64 = 0.7;
/// The thickest wall an opening is closed in.
pub(super) const WALL_THICK: f64 = 1.0;
/// Two faces closer than this need no further proof that they are one wall's.
pub(super) const WALL_USUAL: f64 = 0.35;
/// The longest side of what may be clicked on by mistake: a table, a bed, a column.
pub(super) const FURNITURE: f64 = 2.6;
/// The radius of a door swing.
const DOOR: std::ops::RangeInclusive<f64> = 0.35..=1.7;

/// The thickest door leaf. What joins two lines further apart is the end of a wall.
const LEAF: f64 = 0.065;

/// A drawn line piece within the part of the page looked at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drawn {
    pub ends: Piece,
    pub look: Look,
}

fn length(p: Piece) -> f64 {
    distance(p[0], p[1])
}
fn along(p: Piece) -> Point {
    unit(sub(p[1], p[0]))
}
fn set<T>(list: &mut [T], i: usize, value: T) {
    if let Some(slot) = list.get_mut(i) {
        *slot = value;
    }
}

/// The lines, each as likely a wall as it looks.
pub(super) fn classify(drawn: &[Drawn], eps: f64, steps: &Steps) -> Result<Vec<Line>, TooMany> {
    let pieces: Vec<Piece> = drawn.iter().map(|d| d.ends).collect();
    let index = Index::new(&pieces, eps, steps)?;
    let mut never: Vec<bool> = drawn.iter().map(|d| d.look.dashed).collect();
    let swings = door_swings(&pieces, &index, eps, &mut never);
    crossed_boxes(&pieces, &index, eps, &mut never);
    let straight = straight_runs(&pieces, eps);
    hatching(&pieces, &index, &straight, eps, &mut never, steps);
    let details = details(&pieces, &index, eps, steps);
    let apart: Vec<bool> = never.iter().zip(&details).map(|(a, b)| *a || *b).collect();
    let paired = paired(drawn, &pieces, &index, eps, &apart);
    let weights = Weights::of(drawn, &pieces, &paired);
    // A run broken into pieces is one line: it is a wall if a good part of it is.
    let mut votes: Quick<u32, (f64, f64)> = Quick::default();
    for (i, piece) in pieces.iter().enumerate() {
        let vote = votes.entry(at(&straight, i)).or_default();
        let long = length(*piece);
        vote.0 += long;
        vote.1 += long * at(&paired, i);
    }
    let lines = drawn.iter().enumerate().map(|(i, d)| {
        let (long, beside) = votes.get(&at(&straight, i)).copied().unwrap_or_default();
        let own = at(&paired, i);
        let wall = beside >= long * 0.35 || own >= 0.6 && length(d.ends) > 0.1 || weights.heavy(d.look);
        let level = if at(&never, i) || at(&swings, i) {
            NEVER
        } else if wall && !at(&details, i) {
            WALL
        } else {
            LONE
        };
        Line { ends: d.ends, level, kind: Kind::Drawn }
    });
    let mut lines: Vec<Line> = lines.collect();
    // The end of a wall, at an opening, runs from one of its faces to the other.
    let caps: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            let cap = at(&lines, i);
            let d = along(cap.ends);
            cap.level == LONE
                && !at(&details, i)
                && length(cap.ends) <= WALL_MOST
                && cap.ends.iter().all(|end| {
                    let mut meets = false;
                    index.near([*end, *end], |j| {
                        let face = at(&lines, j);
                        meets |= face.level == WALL && cross(along(face.ends), d).abs() > 0.5 && distance(foot(*end, face.ends).1, *end) <= eps * 2.0;
                    });
                    meets
                })
        })
        .collect();
    for i in caps {
        if let Some(line) = lines.get_mut(i) {
            line.level = WALL;
        }
    }
    Ok(lines)
}

/// Runs of pieces that carry straight on from one to the next, by number.
fn straight_runs(pieces: &[Piece], eps: f64) -> Vec<u32> {
    let mut welder = Welder::new(eps);
    let mut ends: Vec<(u32, u32, Point, f64)> = Vec::with_capacity(pieces.len().saturating_mul(2));
    for (i, p) in pieces.iter().enumerate() {
        let (d, long) = (along(*p), length(*p));
        ends.push((welder.add(p[0]), i as u32, d, long));
        ends.push((welder.add(p[1]), i as u32, [-d[0], -d[1]], long));
    }
    ends.sort_by_key(|e| (e.0, e.1));
    let mut groups = Groups::new(pieces.len());
    for meeting in ends.chunk_by(|a, b| a.0 == b.0).filter(|m| m.len() > 1) {
        for (n, a) in meeting.iter().enumerate().take(16) {
            for b in meeting.iter().skip(n.saturating_add(1)).take(16) {
                // Short pieces are only as straight as their rounded ends allow.
                let slack = (0.03 + eps / a.3.max(eps) + eps / b.3.max(eps)).min(0.15);
                if turn(a.2, [-b.2[0], -b.2[1]]).abs() <= slack {
                    groups.join(a.1 as usize, b.1 as usize);
                }
            }
        }
    }
    (0..pieces.len()).map(|i| groups.of(i) as u32).collect()
}

/// How much of each line has another alongside it, as the two faces of a wall do: 0 to 1.
fn paired(drawn: &[Drawn], pieces: &[Piece], index: &Index, eps: f64, never: &[bool]) -> Vec<f64> {
    // The nearest line alongside at each of a few points of every line: how far, on which side, and which.
    let mut nearest: Vec<(f64, f64, u32)> = vec![(f64::MAX, 0.0, 0); pieces.len()];
    let mut samples: Vec<Vec<(f64, f64, u32)>> = vec![Vec::new(); pieces.len()];
    for (i, piece) in pieces.iter().enumerate() {
        if at(never, i) {
            continue;
        }
        let (d, long) = (along(*piece), length(*piece));
        let n = ((long / 0.4).ceil() as usize).clamp(1, 24);
        let mut found = Vec::with_capacity(n);
        for k in 0..n {
            let t = long * (k as f64 + 0.5) / n as f64;
            let from = [piece[0][0] + d[0] * t, piece[0][1] + d[1] * t];
            let mut best = (f64::MAX, 0.0, 0);
            for side in [1.0, -1.0] {
                let across = [-d[1] * side, d[0] * side];
                let to = [from[0] + across[0] * WALL_MOST, from[1] + across[1] * WALL_MOST];
                index.near([from, to], |j| {
                    let other = at(pieces, j);
                    if j == i || at(never, j) {
                        return;
                    }
                    let e = along(other);
                    // Pieces of two concentric curves aren't quite parallel.
                    let slack = if long < 0.6 && length(other) < 0.9 { 0.3 } else { 0.06 };
                    if cross(d, e).abs() > slack {
                        return;
                    }
                    let run = dot(sub(other[1], other[0]), d);
                    let s = -dot(sub(other[0], from), d) / run;
                    if !(-0.001..=1.001).contains(&s) {
                        return;
                    }
                    let far = dot(sub(other[0], from), across) + s * dot(sub(other[1], other[0]), across);
                    if far > (eps * 2.0).max(0.008) && far <= WALL_MOST && far < best.0 {
                        best = (far, side, j as u32);
                    }
                });
            }
            if best.0 < at(&nearest, i).0 {
                set(&mut nearest, i, best);
            }
            found.push(best);
        }
        set(&mut samples, i, found);
    }
    samples
        .iter()
        .zip(drawn)
        .map(|(found, _)| {
            let pairs = found.iter().filter(|(far, _, j)| {
                // Further off, it counts only if the other isn't already closer to a face of its own: a worktop's front runs
                // alongside a wall too.
                *far <= WALL_USUAL || *far <= WALL_MOST && at(&nearest, *j as usize).0 >= far * 0.75
            });
            pairs.count() as f64 / found.len().max(1) as f64
        })
        .collect()
}

/// The line widths of the drawing, when walls are drawn heavier than the rest.
struct Weights {
    /// From this width on a line is a wall's.
    wall: Option<f32>,
}
impl Weights {
    fn of(drawn: &[Drawn], pieces: &[Piece], paired: &[f64]) -> Self {
        let mut widths: Vec<(f32, f64, f64)> = drawn
            .iter()
            .zip(pieces)
            .zip(paired)
            .filter(|((d, _), _)| d.look.stroked && !d.look.dashed)
            .map(|((d, p), share)| (d.look.width, length(*p), length(*p) * share))
            .collect();
        widths.sort_by(|a, b| b.0.total_cmp(&a.0));
        let total: f64 = widths.iter().map(|w| w.1).sum();
        let walls: f64 = widths.iter().map(|w| w.2).sum();
        let reach = |share: f64, of: fn(&(f32, f64, f64)) -> f64| {
            let mut sum = 0.0;
            widths.iter().find(|w| {
                sum += of(w);
                sum >= share
            })
        };
        // Where hardly anything is drawn with two faces, the heaviest fifth is what there is to go by.
        let usual = if walls > total * 0.2 { reach(walls * 0.5, |w| w.2) } else { reach(total * 0.2, |w| w.1) };
        let Some(&(usual, ..)) = usual.filter(|w| w.0 > 0.0) else { return Self { wall: None } };
        let light: f64 = widths.iter().filter(|w| w.0 <= usual * 0.6).map(|w| w.1).sum();
        Self { wall: (light > total * 0.03).then_some(usual * 0.8) }
    }
    fn heavy(&self, look: Look) -> bool {
        self.wall.is_some_and(|w| look.stroked && look.width >= w)
    }
}

/// Lines repeated at even steps, six or more: hatching, floor tiles, stair treads.
fn hatching(pieces: &[Piece], index: &Index, straight: &[u32], eps: f64, never: &mut [bool], steps: &Steps) {
    const LEAST: usize = 6;
    struct Row {
        off: f64,
        from: f64,
        to: f64,
        run: u32,
    }
    // Each run as one line, at an angle from 0 to a half turn.
    let mut runs: Quick<u32, (f64, usize)> = Quick::default();
    for (i, p) in pieces.iter().enumerate() {
        let best = runs.entry(at(straight, i)).or_insert((0.0, i));
        if length(*p) > best.0 {
            *best = (length(*p), i);
        }
    }
    let mut extent: Quick<u32, (f64, f64)> = Quick::default();
    let heading = |run: u32| {
        let d = along(at(pieces, runs.get(&run).copied().unwrap_or_default().1));
        if d[1] < -1e-9 || d[1].abs() <= 1e-9 && d[0] < 0.0 { [-d[0], -d[1]] } else { d }
    };
    for (i, p) in pieces.iter().enumerate() {
        let run = at(straight, i);
        let d = heading(run);
        for end in p {
            let t = dot(*end, d);
            let e = extent.entry(run).or_insert((t, t));
            *e = (e.0.min(t), e.1.max(t));
        }
    }
    let mut angles: Vec<(f64, u32)> =
        extent.iter().filter(|(_, e)| e.1 - e.0 >= 0.05).map(|(run, _)| (heading(*run)[1].atan2(heading(*run)[0]), *run)).collect();
    angles.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut hatched: Vec<u32> = Vec::new();
    let mut kept: Vec<u32> = Vec::new();
    // Whether a line in another direction starts where a line along `d` ends.
    let corner = |p: Point, d: Point| {
        let mut turns = false;
        index.near([p, p], |j| {
            let other = at(pieces, j);
            turns |= other.iter().any(|e| distance(*e, p) <= eps * 2.0) && cross(along(other), d).abs() > 0.5;
        });
        turns
    };
    for family in angles.chunk_by(|a, b| b.0 - a.0 < 0.004) {
        let Some(d) = family.get(family.len() / 2).map(|f| heading(f.1)) else { continue };
        let normal = [-d[1], d[0]];
        let mut rows: Vec<Row> = family
            .iter()
            .map(|&(_, run)| {
                let p = at(pieces, runs.get(&run).copied().unwrap_or_default().1);
                let (from, to) = extent.get(&run).copied().unwrap_or_default();
                Row { off: dot(middle(p), normal), from, to, run }
            })
            .collect();
        rows.sort_by(|a, b| a.off.total_cmp(&b.off));
        let slack = |step: f64| (step * 0.03).max(eps * 2.0).min(step * 0.2);
        let beside = |a: &Row, b: &Row| a.to.min(b.to) - a.from.max(b.from) >= 0.4 * (a.to - a.from).min(b.to - b.from);
        // The row a step on from `row`.
        let step_on = |row: &Row, step: f64| {
            let want = row.off + step;
            let first = rows.partition_point(|r| r.off < want - slack(step));
            rows.iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, r)| r.off <= want + slack(step))
                .take(64)
                .find(|(_, r)| beside(row, r))
                .map(|(i, _)| i)
        };
        let mut done = vec![false; rows.len()];
        for (i, row) in rows.iter().enumerate() {
            if at(&done, i) || !steps.take(200) {
                continue;
            }
            let next = rows.iter().skip(i.saturating_add(1)).take_while(|r| r.off <= row.off + WALL_MOST).take(200);
            let ahead: Vec<f64> =
                next.filter(|r| r.off - row.off > (eps * 3.0).max(0.005) && beside(row, r)).map(|r| r.off - row.off).take(12).collect();
            for step in ahead {
                let mut members = vec![i];
                let mut last = row;
                while members.len() < rows.len()
                    && steps.take(32)
                    && let Some(n) = step_on(last, step)
                    && let Some(r) = rows.get(n)
                {
                    members.push(n);
                    last = r;
                }
                if members.len() < LEAST {
                    continue;
                }
                for &m in &members {
                    set(&mut done, m, true);
                    hatched.extend(rows.get(m).map(|r| r.run));
                }
                // Where the step is as wide as the wall is thick, the pattern runs on over both of the wall's faces. Those turn
                // corners at both ends; the pattern's own lines just stop.
                let turns = |m: Option<&usize>| {
                    m.and_then(|m| rows.get(*m))
                        .is_some_and(|r| [r.from, r.to].iter().all(|t| corner([d[0] * t + normal[0] * r.off, d[1] * t + normal[1] * r.off], d)))
                };
                let back = || members.iter().rev();
                for ends in [[members.first(), members.get(1), members.get(2)], [back().next(), back().nth(1), back().nth(2)]] {
                    let [outer, inner, own] = ends;
                    if turns(outer) && turns(inner) && !turns(own) {
                        kept.extend([outer, inner].into_iter().flatten().filter_map(|m| rows.get(*m)).map(|r| r.run));
                    }
                }
                for (m, away) in [(members.first(), -1.0), (members.last(), 1.0)] {
                    let Some(r) = m.and_then(|m| rows.get(*m)) else { continue };
                    let others = |reach: f64| {
                        let side = |o: &Row| (o.off - r.off) * reach.signum();
                        let near = |o: &Row| side(o) > (eps * 3.0).max(0.02) && side(o) <= reach.abs() && o.to - o.from >= 0.5 * (r.to - r.from);
                        let first = rows.partition_point(|o| o.off < r.off - WALL_MOST);
                        let within = rows.iter().enumerate().skip(first).take_while(|(_, o)| o.off <= r.off + WALL_MOST).take(2000);
                        let mut found: Vec<f64> =
                            within.filter(|(k, o)| members.binary_search(k).is_err() && near(o) && beside(r, o)).map(|(_, o)| o.off).collect();
                        found.sort_by(f64::total_cmp);
                        found.dedup_by(|a, b| (*a - *b).abs() < (eps * 3.0).max(0.02));
                        found.len()
                    };
                    let point = |t: f64| [d[0] * t + normal[0] * r.off, d[1] * t + normal[1] * r.off];
                    // It may be the wall the pattern starts from: that has its other face beyond, or on this side of it, or
                    // turns a corner, where the pattern's own lines run up to another.
                    let beyond = others(WALL_MOST * away);
                    if beyond == 1
                        || beyond == 0 && others(-step * 0.95 * away) == 1
                        || beyond > 1 && [r.from, r.to].iter().any(|t| corner(point(*t), d))
                    {
                        kept.push(r.run);
                    }
                }
                break;
            }
        }
    }
    hatched.sort_unstable();
    kept.sort_unstable();
    for (i, run) in straight.iter().enumerate() {
        if hatched.binary_search(run).is_ok() && kept.binary_search(run).is_err() {
            set(never, i, true);
        }
    }
}

/// The circle through three points: its centre and radius.
fn circle(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let (p, q) = (sub(b, a), sub(c, a));
    let d = 2.0 * cross(p, q);
    if d.abs() < 1e-12 {
        return None;
    }
    let (pp, qq) = (dot(p, p), dot(q, q));
    let off = [(q[1] * pp - p[1] * qq) / d, (p[0] * qq - q[0] * pp) / d];
    Some(([a[0] + off[0], a[1] + off[1]], off[0].hypot(off[1])))
}

/// The lines of door swings: an arc of a door's size, with the leaf from its centre to one of its ends.
fn door_swings(pieces: &[Piece], index: &Index, eps: f64, never: &mut [bool]) -> Vec<bool> {
    let mut out = vec![false; pieces.len()];
    let mut from = 0usize;
    while from < pieces.len() {
        // As far as the pieces follow one another, bending the same way.
        let mut to = from;
        let mut bend = 0.0f64;
        while let (Some(a), Some(b)) = (pieces.get(to), pieces.get(to.saturating_add(1))) {
            let t = turn(along(*a), along(*b));
            if distance(a[1], b[0]) > eps || !(0.01..=0.5).contains(&t.abs()) || bend != 0.0 && bend.signum() != t.signum() {
                break;
            }
            bend += t;
            to = to.saturating_add(1);
        }
        if to > from.saturating_add(1) {
            let arc = from..to.saturating_add(1);
            if (0.4..=3.3).contains(&bend.abs()) {
                swing(pieces, index, arc, &mut out, never);
            }
        }
        from = to.saturating_add(1);
    }
    out
}

fn swing(pieces: &[Piece], index: &Index, arc: std::ops::Range<usize>, out: &mut [bool], never: &mut [bool]) {
    let Some(run) = pieces.get(arc.clone()) else { return };
    let (Some(first), Some(half), Some(last)) = (run.first(), run.get(run.len() / 2), run.last()) else { return };
    let ends = [first[0], last[1]];
    let Some((centre, r)) = circle(ends[0], half[0], ends[1]) else { return };
    if !DOOR.contains(&r) || run.iter().any(|p| (distance(p[1], centre) - r).abs() > r * 0.04) {
        return;
    }
    if arc_wall(pieces, index, &arc, centre, r) {
        return;
    }
    let near = r * 0.13;
    let mut leaf: Vec<usize> = Vec::new();
    for tip in ends {
        let d = unit(sub(tip, centre));
        let within = |p: Point| {
            let v = sub(p, centre);
            (-near..=r * 1.08).contains(&dot(v, d)) && cross(d, v).abs() <= near
        };
        let mut long: Vec<usize> = Vec::new();
        let mut short: Vec<usize> = Vec::new();
        // The leaf may lie on either side of the line from the hinge.
        for side in [-near, 0.0, near] {
            let shift = |p: Point| [p[0] - d[1] * side, p[1] + d[0] * side];
            index.near([shift(centre), shift(tip)], |j| {
                let p = at(pieces, j);
                if arc.contains(&j) || !within(p[0]) || !within(p[1]) {
                    return;
                }
                if length(p) >= r * 0.7 && cross(along(p), d).abs() < 0.1 {
                    long.push(j);
                } else if length(p) <= LEAF {
                    short.push(j);
                }
            });
        }
        if long.is_empty() {
            continue;
        }
        let touches = |p: Point| long.iter().any(|&j| at(pieces, j).iter().any(|e| distance(*e, p) < 0.004));
        short.retain(|&j| at(pieces, j).iter().all(|p| touches(*p)));
        leaf.append(&mut long);
        leaf.append(&mut short);
    }
    if leaf.is_empty() {
        return;
    }
    for i in arc.chain(leaf) {
        set(out, i, true);
        set(never, i, true);
    }
}

/// The cross drawn from corner to corner of a box, as in a shower tray, a shaft or a lift, and the drain at its middle: they
/// say what the box is, and are no walls.
fn crossed_boxes(pieces: &[Piece], index: &Index, eps: f64, never: &mut [bool]) {
    /// How far lines may be off and still meet.
    const OFF: f64 = 0.03;
    /// How far from the middle a drain reaches.
    const DRAIN: f64 = 0.16;
    let off = OFF.max(eps * 2.0);
    // Whether a line runs along the side from `a` to `b`, all the way.
    let side = |a: Point, b: Point| {
        let mut found = false;
        index.near([middle([a, b]); 2], |j| {
            let p = at(pieces, j);
            found |= [a, b].iter().all(|c| distance(foot(*c, p).1, *c) <= off);
        });
        found
    };
    for (i, a) in pieces.iter().enumerate() {
        let long = length(*a);
        if !(0.6..=5.0).contains(&long) {
            continue;
        }
        let mid = middle(*a);
        let mut other = None;
        index.near([mid, mid], |j| {
            let b = at(pieces, j);
            if j > i && distance(middle(b), mid) <= off && (length(b) - long).abs() <= off && cross(along(*a), along(b)).abs() > 0.15 {
                other = Some((j, b));
            }
        });
        let Some((j, b)) = other else { continue };
        let corners = [a[0], b[0], a[1], b[1]];
        if (0..4).filter(|k| side(at(&corners, *k), at(&corners, (k + 1) % 4))).count() < 4 {
            continue;
        }
        set(never, i, true);
        set(never, j, true);
        let reach = [[mid[0] - DRAIN, mid[1]], [mid[0] + DRAIN, mid[1]]];
        for by in [-DRAIN, -DRAIN * 0.5, 0.0, DRAIN * 0.5, DRAIN] {
            index.near(reach.map(|p| [p[0], p[1] + by]), |k| {
                if at(pieces, k).iter().all(|p| distance(*p, mid) <= DRAIN) {
                    set(never, k, true);
                }
            });
        }
    }
}

/// Whether the `arc` round `centre` is the face of a curved wall, which has another face alongside: another arc round the
/// same point. A basin under a door swing has a side alongside too, but not all the way.
fn arc_wall(pieces: &[Piece], index: &Index, arc: &std::ops::Range<usize>, centre: Point, r: f64) -> bool {
    let Some(run) = pieces.get(arc.clone()) else { return false };
    let spots = [0.1, 0.3, 0.5, 0.7, 0.9].map(|t| (run.len() as f64 * t) as usize);
    let mut offs = spots.iter().map(|spot| {
        let mid = run.get(*spot).map_or(centre, |p| middle(*p));
        let radial = unit(sub(mid, centre));
        let probe = |by: f64| [mid[0] + radial[0] * by, mid[1] + radial[1] * by];
        let mut found: Vec<f64> = Vec::new();
        index.near([probe(-0.4), probe(0.4)], |j| {
            let p = at(pieces, j);
            let far = p.map(|p| distance(p, centre));
            let off = distance(middle(p), centre) - r;
            if !arc.contains(&j)
                && length(p) < r * 0.5
                && (0.03..0.4).contains(&off.abs())
                && far[0].max(far[1]) < r + 0.4
                && (far[0] - far[1]).abs() < 0.02
                && cross(along(p), radial).abs() > 0.9
            {
                found.push(off);
            }
        });
        found
    });
    let first = offs.next().unwrap_or_default();
    let rest: Vec<Vec<f64>> = offs.collect();
    first.iter().any(|off| rest.iter().all(|found| found.iter().any(|o| (o - off).abs() < 0.02)))
}

/// Take small shapes in rows out: letters and figures, stipple, dashes drawn one by one.
pub(super) fn text(plan: &mut Planar, pt: f64) {
    let most = (14.0 * pt).max(0.7);
    let mut groups = plan.connected(|_| true);
    let mut boxes: Quick<usize, [f64; 4]> = Quick::default();
    for (v, p) in plan.points.iter().enumerate() {
        let b = boxes.entry(groups.of(v)).or_insert([p[0], p[1], p[0], p[1]]);
        *b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    let size = |b: &[f64; 4]| (b[2] - b[0]).max(b[3] - b[1]);
    let mut small: Vec<(usize, [f64; 4])> = boxes.into_iter().filter(|(_, b)| size(b) <= most && size(b) > 0.0).collect();
    small.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.0.cmp(&b.0)));
    let apart = |b: &[f64; 4], o: &[f64; 4]| {
        let gap = |k: usize| (at(o, k) - at(b, k + 2)).max(at(b, k) - at(o, k + 2)).max(0.0);
        gap(0).hypot(gap(1))
    };
    // By size, a step for each time as large again as makes two alike, and by place in cells of a few times that size.
    const ALIKE: f64 = 1.7;
    let step = |size: f64| size.log(ALIKE).floor() as i32;
    let cell = |step: i32| 6.0 * ALIKE.powi(step);
    let mut cells: Quick<(i32, i64, i64), Vec<u32>> = Quick::default();
    for (i, (_, b)) in small.iter().enumerate() {
        let n = step(size(b));
        let place = |k: usize| ((at(b, k) + at(b, k + 2)) * 0.5 / cell(n)).floor() as i64;
        cells.entry((n, place(0), place(1))).or_default().push(i as u32);
    }
    // The shapes about as big as the one at `i` within `reach`, at most its own size, of it.
    let beside = |i: usize, reach: f64| {
        let b = at(&small, i).1;
        let own = size(&b);
        let n = step(own);
        let (cells, small) = (&cells, &small);
        let near = (n.saturating_sub(1)..=n.saturating_add(1)).flat_map(move |n| {
            let range = |k: usize| {
                let middle = (at(&b, k) + at(&b, k + 2)) * 0.5;
                let far = own * (1.0 + (1.0 + ALIKE) * 0.5);
                ((middle - far) / cell(n)).floor() as i64..=((middle + far) / cell(n)).floor() as i64
            };
            let rows = range(1);
            range(0).flat_map(move |x| rows.clone().filter_map(move |y| cells.get(&(n, x, y)))).flatten()
        });
        near.map(|j| *j as usize)
            .take(4000)
            .filter(move |&j| {
                let o = at(small, j).1;
                j != i && (own / ALIKE..=own * ALIKE).contains(&size(&o)) && apart(&b, &o) <= reach
            })
            .take(64)
    };
    let steps = plan.index.steps();
    let mut row: Vec<usize> = Vec::new();
    for (i, (group, b)) in small.iter().enumerate() {
        if !steps.take(200) {
            return;
        }
        if beside(i, size(b) * 0.9).take(2).count() == 2 {
            row.push(*group);
            // The first and last of a row have only one beside them.
            row.extend(beside(i, size(b) * 0.5).map(|j| at(&small, j).0));
        }
    }
    row.sort_unstable();
    let points: Vec<bool> = (0..plan.points.len()).map(|v| row.binary_search(&groups.of(v)).is_ok()).collect();
    for e in &mut plan.edges {
        if at(&points, e.a as usize) {
            e.level = NEVER;
        }
    }
}

/// Joints across gaps up to `most` between a line's loose end and the line it was meant to meet.
pub(super) fn joints(lines: &[Line], most: f64, eps: f64, steps: &Steps) -> Result<Vec<Line>, TooMany> {
    let pieces: Vec<Piece> = lines.iter().map(|l| l.ends).collect();
    let index = Index::new(&pieces, eps, steps)?;
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| l.level > NEVER) {
        for end in line.ends {
            let mut loose = true;
            let mut corner: Option<(f64, Point, Level)> = None;
            let mut body: Option<(f64, Point, Level)> = None;
            for probe in [[[end[0] - most, end[1]], [end[0] + most, end[1]]], [[end[0], end[1] - most], [end[0], end[1] + most]]].into_iter().chain([
                [[end[0] - most, end[1] - most], [end[0] + most, end[1] + most]],
                [[end[0] - most, end[1] + most], [end[0] + most, end[1] - most]],
            ]) {
                index.near(probe, |j| {
                    if j == i || !loose {
                        return;
                    }
                    let other = at(lines, j);
                    let (_, near) = foot(end, other.ends);
                    let far = distance(end, near);
                    if far <= eps {
                        loose = false;
                    }
                    if other.level < line.level || far > most {
                        return;
                    }
                    if body.is_none_or(|(b, ..)| far < b) {
                        body = Some((far, near, other.level));
                    }
                    for e in other.ends {
                        let far = distance(end, e);
                        if far <= most && corner.is_none_or(|(b, ..)| far < b) {
                            corner = Some((far, e, other.level));
                        }
                    }
                });
            }
            if let Some((_, to, level)) = corner.or(body).filter(|_| loose) {
                out.push(Line { ends: [end, to], level: level.min(line.level), kind: Kind::Joint });
            }
        }
    }
    Ok(out)
}

/// Take single lines for walls where they carry a wall on: round a chimney breast, or along a wall too thick for its two
/// faces to be told to belong together. From where a wall's line stops, that is the shortest way along single lines to
/// another place on a wall.
pub(super) fn carry_on(plan: &mut Planar) {
    const FAR: f64 = 60.0;
    const MOST: usize = 600;
    let steps = plan.index.steps().clone();
    let mut ways: Vec<Vec<(u32, u32)>> = vec![Vec::new(); plan.points.len()];
    let mut walls: Vec<u32> = vec![0; plan.points.len()];
    for (i, e) in plan.edges.iter().enumerate().filter(|(_, e)| e.level > NEVER) {
        for (v, other) in [(e.a, e.b), (e.b, e.a)] {
            if let Some(ways) = ways.get_mut(v as usize) {
                ways.push((other, i as u32));
            }
            if e.level >= WALL
                && let Some(n) = walls.get_mut(v as usize)
            {
                *n = n.saturating_add(1);
            }
        }
    }
    // A line drawn a little past the corner it was meant for doesn't stop there.
    let past = |e: &Edge| at(&walls, e.a as usize).max(at(&walls, e.b as usize)) > 2 && distance(plan.point(e.a), plan.point(e.b)) < 0.1;
    let stops = |v: u32| {
        let mut own = ways.get(v as usize).into_iter().flatten().filter_map(|(_, e)| plan.edges.get(*e as usize)).filter(|e| e.level >= WALL);
        at(&walls, v as usize) == 1 && !own.any(past)
    };
    let ends: Vec<u32> = (0..plan.points.len() as u32).filter(|v| stops(*v)).collect();
    let none = Vec::new();
    for start in ends {
        let near = |v: u32| ways.get(v as usize).unwrap_or(&none);
        if near(start).len() < 2 || !steps.take(near(start).len()) {
            continue;
        }
        let mut best: Quick<u32, (f64, u32)> = Quick::default();
        best.insert(start, (0.0, u32::MAX));
        let mut next = std::collections::BTreeSet::from([(0u64, start)]);
        let mut looked = 0;
        let mut goal = None;
        while let Some((_, v)) = next.pop_first() {
            looked += 1;
            if looked > MOST || !steps.take(near(v).len().saturating_add(4)) {
                break;
            }
            if v != start && at(&walls, v as usize) > 0 {
                goal = Some(v);
                break;
            }
            let so_far = best.get(&v).map_or(0.0, |b| b.0);
            for &(to, edge) in near(v).iter().filter(|(_, e)| at(&plan.edges, *e as usize).level < WALL) {
                let far = so_far + length(plan.piece(edge as usize));
                if far <= FAR && best.get(&to).is_none_or(|(b, _)| far < *b) {
                    best.insert(to, (far, edge));
                    next.insert(((far * 1e6) as u64, to));
                }
            }
        }
        let mut path = Vec::new();
        let mut v = goal;
        while let Some(now) = v
            && let Some(&(_, edge)) = best.get(&now)
            && let Some(e) = plan.edges.get(edge as usize)
        {
            path.push(edge);
            v = Some(if e.a == now { e.b } else { e.a });
        }
        // No further than a wall is thick may be the end of a wall at an opening. One that doesn't quite meet the faces is
        // closed with the opening.
        let cap = goal.is_some_and(|v| best.get(&v).is_some_and(|b| b.0 <= WALL_MOST));
        if cap && path.iter().any(|e| at(&plan.edges, *e as usize).kind == Kind::Joint) {
            continue;
        }
        for edge in path {
            if let Some(e) = plan.edges.get_mut(edge as usize) {
                e.level = WALL;
            }
        }
    }
}
