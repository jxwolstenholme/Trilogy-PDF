//! From the edges round a region to a clean outline on the drawing's lines.
use super::planar::{Half, Kind, Planar, Quick, turn, twin};
use super::{at, cross, dot, sub, unit};
use crate::{Point, distance};

pub(super) fn area(ring: &[Point]) -> f64 {
    let origin = ring.first().copied().unwrap_or_default();
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| cross(sub(*a, origin), sub(*b, origin))).sum::<f64>() * 0.5
}
/// Low corner, then high corner.
pub(super) fn bounds(ring: &[Point]) -> [Point; 2] {
    ring.iter().fold([[f64::MAX; 2], [f64::MIN; 2]], |[l, h], p| [[l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]])
}

/// How far `p` is from the line from `a` to `b`, short of or past its ends included.
fn off_line(p: Point, a: Point, b: Point) -> f64 {
    distance(p, super::foot(p, [a, b]).1)
}

/// Keep of the open run `points` those needed to stay within `eps` of it.
fn thin(points: &[Point], eps: f64, keep: &mut Vec<Point>) {
    let mut spans = vec![(0usize, points.len().saturating_sub(1))];
    let mut kept = vec![false; points.len()];
    while let Some((from, to)) = spans.pop() {
        let (a, b) = (at(points, from), at(points, to));
        let inner = points.iter().enumerate().take(to).skip(from.saturating_add(1));
        let far = inner.map(|(i, p)| (off_line(*p, a, b), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = far
            && d > eps
        {
            if let Some(k) = kept.get_mut(i) {
                *k = true;
            }
            spans.push((from, i));
            spans.push((i, to));
        }
    }
    keep.extend(points.first());
    keep.extend(points.iter().zip(kept).filter(|(_, k)| *k).map(|(p, _)| *p));
}

/// The closed `ring` without the points along its straight sides.
pub(super) fn straighten(ring: &[Point], eps: f64) -> Vec<Point> {
    let Some(first) = ring.first() else { return Vec::new() };
    let far = ring.iter().enumerate().max_by(|a, b| distance(*a.1, *first).total_cmp(&distance(*b.1, *first))).map_or(0, |(i, _)| i);
    let mut out = Vec::new();
    thin(ring.get(..=far).unwrap_or_default(), eps, &mut out);
    let rest: Vec<Point> = ring.iter().skip(far).chain([first]).copied().collect();
    thin(&rest, eps, &mut out);
    out.dedup_by(|a, b| distance(*a, *b) < 1e-9);
    // The two points the runs were split at may lie along a side themselves.
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, p, b) = (at(&out, (i + n - 1) % n), at(&out, i), at(&out, (i + 1) % n));
        if off_line(p, a, b) <= eps && dot(sub(p, a), sub(b, p)) > 0.0 {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// The outlines the loop of `h` makes once lines with the region on both sides are left out, each closed and touching
/// itself nowhere, with joints between loose ends replaced by the corner they stand for.
pub(super) fn rings(plan: &Planar, h: Half, eps: f64) -> Vec<Vec<Point>> {
    let own = plan.region(h);
    let mut path: Vec<(u32, bool)> = Vec::new();
    let mut seen: Quick<u32, usize> = Quick::default();
    let mut out: Vec<Vec<(u32, bool)>> = Vec::new();
    for half in plan.walk(h).filter(|h| plan.region(twin(*h)) != own) {
        let v = plan.from(half);
        // Back at a vertex: what lies between is an outline of its own.
        if let Some(&start) = seen.get(&v) {
            let part = path.split_off(start.min(path.len()));
            part.iter().for_each(|(v, _)| {
                seen.remove(v);
            });
            if part.len() > 2 {
                out.push(part);
            }
        }
        seen.insert(v, path.len());
        path.push((v, plan.edge(half).kind == Kind::Joint));
    }
    if path.len() > 2 {
        out.push(path);
    }
    out.into_iter().map(|part| clean(plan, &part, eps)).filter(|r| r.len() > 2).collect()
}

fn clean(plan: &Planar, part: &[(u32, bool)], eps: f64) -> Vec<Point> {
    let points: Vec<Point> = part.iter().map(|(v, _)| plan.point(*v)).collect();
    let joints: Vec<[Point; 2]> =
        part.iter().enumerate().filter(|(_, (_, joint))| *joint).map(|(i, _)| [at(&points, i), at(&points, (i + 1) % points.len().max(1))]).collect();
    let mut ring = straighten(&points, eps);
    for [a, b] in joints {
        let n = ring.len();
        let Some(i) = (0..n).find(|i| distance(at(&ring, *i), a) <= eps && distance(at(&ring, (i + 1) % n), b) <= eps) else { continue };
        if n < 4 {
            break;
        }
        let j = (i + 1) % n;
        let (before, after) = (at(&ring, (i + n - 1) % n), at(&ring, (j + 1) % n));
        let (d, e) = (unit(sub(a, before)), unit(sub(b, after)));
        let bent = cross(d, e);
        if bent.abs() > 0.2 {
            // Two lines that all but meet: their corner.
            let t = cross(sub(b, a), e) / bent;
            let corner = [a[0] + d[0] * t, a[1] + d[1] * t];
            if distance(corner, a).max(distance(corner, b)) <= 1.5 * distance(a, b) {
                if let Some(p) = ring.get_mut(i) {
                    *p = corner;
                }
                ring.remove(j);
            }
        }
    }
    straighten(&ring, eps)
}

/// Whether the outline crosses or touches itself.
pub(super) fn crosses_itself(ring: &[Point]) -> bool {
    crate::validate_geometry(crate::Kind::Area, ring).is_err()
}

/// Whether a closed shape is as simple as a column or a core: a round one, or one of few corners. The drawing's text and
/// most furniture are neither.
pub(super) fn plain_shape(ring: &[Point]) -> bool {
    let [low, high] = bounds(ring);
    let (w, h) = (high[0] - low[0], high[1] - low[1]);
    let size = area(ring).abs();
    // A sliver is a line drawn with a thickness.
    let around: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| distance(*a, *b)).sum();
    if size < 0.01 || w.min(h) < 0.08 || size < around * around * 0.02 {
        return false;
    }
    if ring.len() <= 12 {
        return true;
    }
    let centre = [(low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5];
    let r = (w + h) * 0.25;
    let round = ring.iter().all(|p| (distance(*p, centre) - r).abs() < r * 0.06);
    let bends_one_way = {
        let sides: Vec<Point> = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| sub(*b, *a)).collect();
        let turns = sides.iter().zip(sides.iter().cycle().skip(1)).map(|(a, b)| turn(*a, *b));
        let (left, right) = turns.fold((0.0, 0.0), |(l, r), t: f64| (l + t.max(0.0), r + (-t).max(0.0)));
        left.min(right) < 0.1
    };
    round && bends_one_way
}
