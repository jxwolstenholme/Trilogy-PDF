//! What is drawn as a detail of a fitting: the rim of a bath, a pan, the edge of a tray. Its line runs close along another, as
//! the two faces of a wall do, but it goes round something far smaller than a room. All lengths are real metres.
use super::index::{Index, Piece};
use super::planar::{Groups, Quick, Welder, turn};
use super::steps::Steps;
use super::{at, cross, dot, outline, sub, unit};
use crate::{Point, distance};

/// The largest fitting: a corner bath, a double tray.
const LARGEST: [f64; 2] = [2.3, 1.5];
/// The widest rim.
const RIM: f64 = 0.13;
/// A turn of more than this is a corner, of less one step of a curve.
const CORNER: f64 = 0.9;
/// How far a line turns round curves, at least, to be rounded: one corner. No wall round something so small is.
const ROUND: f64 = 1.4;

/// For each piece, whether it is part of a small closed line on its own that has a rounded corner, or that lies just
/// inside another.
pub(super) fn details(pieces: &[Piece], index: &Index, eps: f64, steps: &Steps) -> Vec<bool> {
    let mut out = vec![false; pieces.len()];
    if !steps.take(pieces.len()) {
        return out;
    }
    let mut welder = Welder::new(eps);
    let ends: Vec<[u32; 2]> = pieces.iter().map(|p| [welder.add(p[0]), welder.add(p[1])]).collect();
    // The same line drawn twice is one.
    let mut once: Vec<([u32; 2], usize)> =
        ends.iter().enumerate().map(|(i, [a, b])| ([*a.min(b), *a.max(b)], i)).filter(|(e, _)| e[0] != e[1]).collect();
    once.sort_unstable();
    once.dedup_by_key(|(e, _)| *e);
    let vertices = ends.iter().flatten().max().map_or(0, |v| *v as usize + 1);
    let mut groups = Groups::new(vertices);
    let mut meet: Vec<(u32, Point)> = Vec::with_capacity(once.len().saturating_mul(2));
    for ([a, b], i) in &once {
        groups.join(*a as usize, *b as usize);
        let p = at(pieces, *i);
        let away = unit(sub(p[1], p[0]));
        let [from, to] = at(&ends, *i);
        meet.push((from, away));
        meet.push((to, [-away[0], -away[1]]));
    }
    meet.sort_by_key(|(v, _)| *v);
    // Of each line on its own: where it lies, whether it is closed, and how far it turns round curves.
    let mut rings: Quick<usize, Ring> = Quick::default();
    for at_one in meet.chunk_by(|a, b| a.0 == b.0) {
        let Some((v, _)) = at_one.first() else { continue };
        let ring = rings.entry(groups.of(*v as usize)).or_default();
        match at_one {
            [(_, a), (_, b)] => {
                let by = turn(*a, [-b[0], -b[1]]).abs();
                ring.curved += if by < CORNER { by } else { 0.0 };
            }
            _ => ring.open = true,
        }
    }
    for (piece, [a, _]) in pieces.iter().zip(&ends) {
        rings.entry(groups.of(*a as usize)).or_default().points.extend(piece);
    }
    let boxes = boxes(pieces, eps);
    let inside = |[low, high]: [Point; 2]| {
        let mut found = false;
        index.near([[low[0] - RIM, low[1] - RIM], [high[0] + RIM, high[1] + RIM]], |i| {
            found |= boxes.get(i).is_some_and(|b| b.is_some_and(|b| rim(b, [low, high])))
        });
        found
    };
    let detail = |ring: &Ring| {
        let [low, high] = outline::bounds(&ring.points);
        let size = [high[0] - low[0], high[1] - low[1]];
        // The room itself is no detail, however small.
        let clicked = ring
            .points
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|p| matches!(p, [a, b] if (a[1] > 0.0) != (b[1] > 0.0) && a[0] - a[1] * (b[0] - a[0]) / (b[1] - a[1]) > 0.0));
        let clicked = clicked.count() % 2 == 1;
        !ring.open
            && !clicked
            && size[0].hypot(size[1]) <= LARGEST[0].hypot(LARGEST[1])
            && steps.take(64)
            && (ring.curved > ROUND || inside([low, high]))
    };
    let found: Quick<usize, bool> = rings.iter().map(|(g, ring)| (*g, detail(ring))).collect();
    for (slot, [a, _]) in out.iter_mut().zip(&ends) {
        *slot = found.get(&groups.of(*a as usize)).copied().unwrap_or_default();
    }
    hung(pieces, index, eps, &mut out);
    out
}

#[derive(Default)]
struct Ring {
    points: Vec<Point>,
    open: bool,
    curved: f64,
}

/// Mark the flat boxes that hang along a wall: a radiator, a towel rail, a shelf.
fn hung(pieces: &[Piece], index: &Index, eps: f64, out: &mut [bool]) {
    /// The thickest of them. The leaf of a wall is thicker.
    const THICK: f64 = 0.09;
    /// How far off the wall.
    const OFF: f64 = 0.15;
    for (i, four) in pieces.windows(4).enumerate() {
        let long = four.iter().map(|p| distance(p[0], p[1]));
        let (most, least) = (long.clone().fold(0.0, f64::max), long.fold(f64::MAX, f64::min));
        if least > THICK || !(0.3..=LARGEST[0]).contains(&most) || !closed(four, eps) {
            continue;
        }
        let along = four.iter().filter(|p| distance(p[0], p[1]) > most * 0.9).any(|[a, b]| {
            let d = unit(sub(*b, *a));
            [0.1, 0.5, 0.9].iter().all(|t| {
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let mut beside = false;
                index.near([[p[0] - OFF, p[1] - OFF], [p[0] + OFF, p[1] + OFF]], |j| {
                    let [q, r] = at(pieces, j);
                    let (from, to) = (dot(d, sub(q, p)), dot(d, sub(r, p)));
                    beside |= !(i..i.saturating_add(4)).contains(&j)
                        && cross(d, unit(sub(r, q))).abs() < 0.05
                        && from.min(to) <= 0.0
                        && from.max(to) >= 0.0
                        && distance(q, r) > most
                        && cross(d, sub(q, p)).abs() <= OFF;
                });
                beside
            })
        });
        if along {
            out.iter_mut().skip(i).take(4).for_each(|slot| *slot = true);
        }
    }
}

/// Whether `pieces` run one into the next and back to the first.
fn closed(pieces: &[Piece], eps: f64) -> bool {
    let next = pieces.iter().skip(1).chain(pieces.first());
    pieces.iter().zip(next).all(|(a, b)| distance(a[1], b[0]) <= eps * 2.0)
}

/// For each piece, the bounds of the small closed shape of four sides it was drawn as part of.
fn boxes(pieces: &[Piece], eps: f64) -> Vec<Option<[Point; 2]>> {
    let mut out = vec![None; pieces.len()];
    for (i, four) in pieces.windows(4).enumerate() {
        if closed(four, eps) {
            let bounds = outline::bounds(&four.concat());
            out.iter_mut().skip(i).take(4).for_each(|slot| *slot = Some(bounds));
        }
    }
    out
}

/// Whether `inner` lies just inside `outer` on every side.
fn rim(outer: [Point; 2], inner: [Point; 2]) -> bool {
    (0..2).all(|k| {
        let (low, high) = (at(&inner[0], k) - at(&outer[0], k), at(&outer[1], k) - at(&inner[1], k));
        low > 0.002 && high > 0.002 && low.max(high) <= RIM * 1.5
    })
}
