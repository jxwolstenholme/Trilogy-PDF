//! Whether an outline has something to go by all the way round: the face of a wall, or a doorway from one wall to another.
//! What hasn't is pointed out rather than passed over. All lengths are real metres.
use super::index::Piece;
use super::parts::{Around, LAYER, Space, Told};
use super::planar::{Half, turn};
use super::{at, cross, dot, foot, outline, sub, unit};
use crate::{Point, distance};

/// How far apart the outline is looked at.
const STEP: f64 = 0.08;
/// A stretch shorter than this isn't worth pointing out.
const SHORT: f64 = 0.12;
/// The thickest divider of a cubicle.
const DIVIDER: f64 = 0.06;
/// The most places of an outline looked at.
const MOST: usize = 20_000;

/// The stretches of `outer` that follow no wall and close no doorway. `openings` are the lines it was closed with, and
/// `shown` tells the spaces beside it that are offered as a choice already.
pub(super) fn missing<F: Fn(Half) -> bool>(
    around: &Around<'_, F>,
    spaces: &[Space],
    told: &Told,
    outer: &[Point],
    openings: &[Piece],
    shown: &dyn Fn(usize) -> bool,
) -> Vec<Piece> {
    let plan = around.plan;
    let mut of = vec![0usize; plan.regions()];
    for (n, space) in spaces.iter().enumerate() {
        for r in &space.regions {
            if let Some(slot) = of.get_mut(*r as usize) {
                *slot = n;
            }
        }
    }
    let touch = around.eps * 2.0;
    // A lining or a plaster line has the wall behind it, and a cubicle's divider is hardly there at all.
    let lining = |s: &Space| {
        s.thick() <= LAYER
            && s.area / s.thick().max(1e-6) > 1.2
            && s.neighbours().filter(|(m, _)| told.wall(*m)).map(|(_, l)| l).sum::<f64>() > s.around * 0.25
    };
    let solid: Vec<bool> = spaces
        .iter()
        .enumerate()
        .map(|(n, s)| {
            told.wall(n) || told.open(n) || n > 0 && s.around > 0.0 && (lining(s) || s.thick() <= DIVIDER && s.area / s.thick().max(1e-6) > 0.6)
        })
        .collect();
    let walled = |n: usize| at(&solid, n);
    let on_wall = |p: Point| {
        let mut found = false;
        plan.index.near([p, p], |i| {
            let h = (i as Half).saturating_mul(2);
            if (around.stops)(h) && distance(p, foot(p, plan.piece(i)).1) <= touch.max(0.01) {
                found |= [h, h | 1].iter().any(|h| walled(at(&of, plan.region(*h) as usize)));
            }
        });
        found
    };
    let round = outline::area(outer).signum();
    let mut out: Vec<Piece> = Vec::new();
    let mut looked = 0usize;
    let sides = outer.iter().zip(outer.iter().cycle().skip(1));
    let after = outer.iter().cycle().skip(2).zip(outer.iter().cycle().skip(outer.len().saturating_sub(1)));
    for ((a, b), (next, last)) in sides.zip(after) {
        let (long, d) = (distance(*a, *b), unit(sub(*b, *a)));
        // One step of a curve: a wall that is curved has a thickness, so what is open isn't right behind it.
        let bends = |p: Point, q: Point| (0.02..0.5).contains(&turn(unit(sub(q, p)), d).abs());
        let curve = long < 0.4 && (bends(*b, *next) || bends(*last, *a));
        let n = ((long / STEP).ceil() as usize).clamp(1, 2000);
        looked = looked.saturating_add(n);
        if looked > MOST || !around.steps.take(n) {
            break;
        }
        let point = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
        let mut from: Option<f64> = None;
        for k in 0..=n {
            let t = long * (k as f64 + 0.5) / n as f64;
            let sound = k == n || {
                let p = point(t);
                let mut line = false;
                plan.index.near([p, p], |i| {
                    let piece = plan.piece(i);
                    line |= (around.stops)((i as Half).saturating_mul(2))
                        && distance(p, foot(p, piece).1) <= touch
                        && cross(d, unit(sub(piece[1], piece[0]))).abs() < 0.2;
                });
                if line {
                    let off = touch * 1.5;
                    let beyond = [p[0] + d[1] * round * off, p[1] - d[0] * round * off];
                    let n = at(&of, plan.region_at(beyond) as usize);
                    walled(n) && !(curve && told.open(n)) || shown(n)
                } else {
                    // Where it isn't one of the closing lines, it runs across a window or a threshold.
                    openings.iter().find(|o| distance(p, foot(p, **o).1) <= touch).is_none_or(|o| o.iter().all(|end| on_wall(*end)))
                }
            };
            let start = long * k as f64 / n as f64;
            if !sound {
                from.get_or_insert(start);
            } else if let Some(from) = from.take() {
                out.push([point(from), point(start)]);
            }
        }
    }
    joined(out)
}

/// Stretches that follow one another straight on taken together, and the short ones left out.
fn joined(pieces: Vec<Piece>) -> Vec<Piece> {
    // A curve is many short sides: what counts is how long it is altogether.
    let mut runs: Vec<Vec<Piece>> = Vec::new();
    for piece in pieces {
        match runs.last_mut().filter(|run| run.last().is_some_and(|last| distance(last[1], piece[0]) < 1e-6)) {
            Some(run) => run.push(piece),
            None => runs.push(vec![piece]),
        }
    }
    let long = |run: &[Piece]| run.iter().map(|p| distance(p[0], p[1])).sum::<f64>();
    let mut out: Vec<Piece> = Vec::new();
    for piece in runs.into_iter().filter(|run| long(run) >= SHORT).flatten() {
        match out.last_mut() {
            Some(last) if distance(last[1], piece[0]) < 1e-6 && dot(unit(sub(last[1], last[0])), unit(sub(piece[1], piece[0]))) > 0.9999 => {
                last[1] = piece[1];
            }
            _ => out.push(piece),
        }
    }
    out
}
