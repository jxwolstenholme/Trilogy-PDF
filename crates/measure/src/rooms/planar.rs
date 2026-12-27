//! Lines cut up where they meet, and the closed regions they make.
use super::index::{Index, Piece};
use super::steps::Steps;
use super::{TooMany, at, cross, dot, foot, sub};
use crate::{Point, distance};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// The most pairs of lines compared.
const MAX_PAIRS: usize = 60_000_000;
/// The most pieces the lines are cut into.
const MAX_PIECES: usize = 3_000_000;

/// A quick hash for keys of small whole numbers.
#[derive(Default)]
pub(super) struct Mix(u64);
impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u64(u64::from(*b)));
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }
}
pub(super) type Quick<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

/// Points taken as one when they are closer than `within`.
pub(super) struct Welder {
    within: f64,
    cells: Quick<(i64, i64), Vec<u32>>,
    pub points: Vec<Point>,
}
impl Welder {
    pub fn new(within: f64) -> Self {
        Self { within, cells: Quick::default(), points: Vec::new() }
    }
    fn cell(&self, p: Point) -> (i64, i64) {
        let side = self.within * 2.0;
        ((p[0] / side).floor() as i64, (p[1] / side).floor() as i64)
    }
    pub fn find(&self, p: Point) -> Option<u32> {
        let (x, y) = self.cell(p);
        let mut best: Option<(f64, u32)> = None;
        for cell in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy)))) {
            for &i in self.cells.get(&cell).into_iter().flatten() {
                let d = distance(at(&self.points, i as usize), p);
                if d <= self.within && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, i));
                }
            }
        }
        best.map(|(_, i)| i)
    }
    pub fn add(&mut self, p: Point) -> u32 {
        if let Some(i) = self.find(p) {
            return i;
        }
        let i = self.points.len() as u32;
        self.points.push(p);
        self.cells.entry(self.cell(p)).or_default().push(i);
        i
    }
}

/// Which of a number of things are connected.
pub(super) struct Groups(Vec<u32>);
impl Groups {
    pub fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    pub fn of(&mut self, i: usize) -> usize {
        let mut i = i;
        while let Some(&up) = self.0.get(i)
            && up as usize != i
        {
            let top = self.0.get(up as usize).copied().unwrap_or(up);
            if let Some(slot) = self.0.get_mut(i) {
                *slot = top;
            }
            i = top as usize;
        }
        i
    }
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        if let Some(slot) = self.0.get_mut(a.max(b)) {
            *slot = a.min(b) as u32;
        }
    }
}

/// How likely a line is a wall.
pub(super) type Level = u8;
/// Not a wall whatever else: dashes, door swings, hatching, text.
pub(super) const NEVER: Level = 0;
/// Nothing alongside it, as the other face of a wall would be: a dimension or grid line, or a wall drawn as one line.
pub(super) const LONE: Level = 1;
pub(super) const WALL: Level = 2;

/// What put a line there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Drawn,
    /// The edge of the part of the page looked at.
    Frame,
    /// Joins two ends that all but meet.
    Joint,
    /// Closes an opening, by number.
    Closure(u32),
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Line {
    pub ends: Piece,
    pub level: Level,
    pub kind: Kind,
}

/// One side of an edge: `2 * edge` runs from its first vertex to its second, `2 * edge + 1` back. Its region is on its left.
pub(super) type Half = u32;
pub(super) fn twin(h: Half) -> Half {
    h ^ 1
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Edge {
    pub a: u32,
    pub b: u32,
    pub level: Level,
    pub kind: Kind,
}

/// The region outside everything.
pub(super) const OUTSIDE: u32 = 0;

#[derive(Default)]
pub(super) struct Planar {
    pub points: Vec<Point>,
    pub edges: Vec<Edge>,
    pub index: Index,
    next: Vec<Half>,
    /// Per half: the region on its left.
    region: Vec<u32>,
    /// Per region, a half of each of its loops: its outline first, if it has one.
    loops: Vec<Vec<Half>>,
}

/// Where two lines cross.
fn crossing([a, b]: Piece, [c, d]: Piece) -> Option<(f64, f64, Point)> {
    let (r, s) = (sub(b, a), sub(d, c));
    let denominator = cross(r, s);
    if denominator.abs() < 1e-14 {
        return None;
    }
    let (t, u) = (cross(sub(c, a), s) / denominator, cross(sub(c, a), r) / denominator);
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u, [a[0] + t * r[0], a[1] + t * r[1]]))
}

/// Where each line is cut: (line, how far along, the point).
type Cuts = Vec<(u32, f64, Point)>;

fn cut_pair(cuts: &mut Cuts, lines: &[Line], (i, j): (u32, u32), eps: f64) {
    let (p, q) = (at(lines, i as usize).ends, at(lines, j as usize).ends);
    let range = |a: f64, b: f64| (a.min(b), a.max(b));
    let apart = |(a0, a1): (f64, f64), (b0, b1): (f64, f64)| a1 + eps < b0 || b1 + eps < a0;
    if apart(range(p[0][0], p[1][0]), range(q[0][0], q[1][0])) || apart(range(p[0][1], p[1][1]), range(q[0][1], q[1][1])) {
        return;
    }
    for (ends, of, other) in [(p, q, j), (q, p, i)] {
        for end in ends {
            let (t, near) = foot(end, of);
            if distance(end, near) <= eps {
                cuts.push((other, t, end));
            }
        }
    }
    if let Some((t, u, x)) = crossing(p, q)
        && [p[0], p[1], q[0], q[1]].iter().all(|e| distance(*e, x) > eps)
    {
        cuts.push((i, t, x));
        cuts.push((j, u, x));
    }
}

impl Planar {
    pub fn new(lines: &[Line], eps: f64, steps: &Steps) -> Result<Self, TooMany> {
        let pieces: Vec<Piece> = lines.iter().map(|l| l.ends).collect();
        let index = Index::new(&pieces, eps, steps)?;
        let mut cuts: Cuts = Vec::new();
        let mut pairs = 0usize;
        for cell in index.cells() {
            let here = cell.len().saturating_mul(cell.len()) / 2;
            pairs = pairs.saturating_add(here);
            if !steps.take(here) || pairs > MAX_PAIRS || cuts.len() > MAX_PIECES {
                return Err(TooMany);
            }
            for (n, &i) in cell.iter().enumerate() {
                for &j in cell.iter().skip(n.saturating_add(1)) {
                    cut_pair(&mut cuts, lines, (i, j), eps);
                }
            }
        }
        cuts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut welder = Welder::new(eps);
        let ends: Vec<[u32; 2]> = lines.iter().map(|l| l.ends.map(|p| welder.add(p))).collect();
        let mut edges: Vec<Edge> = Vec::with_capacity(lines.len().saturating_add(cuts.len() / 2));
        let mut known: Quick<(u32, u32), u32> = Quick::default();
        let mut cuts = cuts.into_iter().peekable();
        for (i, (line, [from, to])) in lines.iter().zip(ends).enumerate() {
            let mut last = from;
            let mut add = |a: u32, b: u32| {
                if a == b {
                    return;
                }
                let n = *known.entry((a.min(b), a.max(b))).or_insert(edges.len() as u32) as usize;
                match edges.get_mut(n) {
                    // Drawn twice: the likelier wall counts.
                    Some(e) => {
                        if line.level > e.level {
                            e.level = line.level;
                        }
                        if line.kind == Kind::Drawn {
                            e.kind = Kind::Drawn;
                        }
                    }
                    None => edges.push(Edge { a, b, level: line.level, kind: line.kind }),
                }
            };
            while let Some((_, _, p)) = cuts.next_if(|c| c.0 as usize <= i) {
                let v = welder.add(p);
                add(last, v);
                last = v;
            }
            add(last, to);
            if edges.len() > MAX_PIECES || !steps.take(1) {
                return Err(TooMany);
            }
        }
        if !steps.take(edges.len().saturating_mul(20)) {
            return Err(TooMany);
        }
        let points = welder.points;
        let pieces: Vec<Piece> = edges.iter().map(|e| [at(&points, e.a as usize), at(&points, e.b as usize)]).collect();
        let index = Index::new(&pieces, eps, steps)?;
        let mut out = Self { points, edges, index, ..Self::default() };
        out.trace();
        Ok(out)
    }

    pub fn edge(&self, h: Half) -> Edge {
        at(&self.edges, (h / 2) as usize)
    }
    pub fn from(&self, h: Half) -> u32 {
        let e = self.edge(h);
        if h & 1 == 0 { e.a } else { e.b }
    }
    pub fn point(&self, v: u32) -> Point {
        at(&self.points, v as usize)
    }
    pub fn piece(&self, edge: usize) -> Piece {
        let e = at(&self.edges, edge);
        [self.point(e.a), self.point(e.b)]
    }
    pub fn next(&self, h: Half) -> Half {
        at(&self.next, h as usize)
    }
    pub fn region(&self, h: Half) -> u32 {
        at(&self.region, h as usize)
    }
    pub fn regions(&self) -> usize {
        self.loops.len()
    }
    /// A half of each loop of `region`.
    pub fn loops(&self, region: u32) -> &[Half] {
        self.loops.get(region as usize).map_or(&[], Vec::as_slice)
    }
    /// The halves of the loop `h` is on.
    pub fn walk(&self, h: Half) -> impl Iterator<Item = Half> + '_ {
        let mut now = Some(h);
        std::iter::from_fn(move || {
            let this = now?;
            let next = self.next(this);
            now = (next != h).then_some(next);
            Some(this)
        })
        .take(self.next.len())
    }
    pub fn ring(&self, h: Half) -> Vec<Point> {
        self.walk(h).map(|h| self.point(self.from(h))).collect()
    }

    /// Which vertices are connected through edges `counts` allows.
    pub fn connected(&self, counts: impl Fn(&Edge) -> bool) -> Groups {
        let mut groups = Groups::new(self.points.len());
        self.edges.iter().filter(|e| counts(e)).for_each(|e| groups.join(e.a as usize, e.b as usize));
        groups
    }

    /// The half facing `from` of the nearest edge to its left that `counts` allows.
    fn left_of(&self, from: Point, counts: impl Fn(usize) -> bool) -> Option<Half> {
        let mut best: Option<(f64, Half)> = None;
        self.index.leftwards(from, |i| {
            let [a, b] = self.piece(i);
            if (a[1] > from[1]) == (b[1] > from[1]) || !counts(i) {
                return None;
            }
            let x = a[0] + (b[0] - a[0]) * ((from[1] - a[1]) / (b[1] - a[1]));
            if x >= from[0] {
                return None;
            }
            // The half that runs down has what is right of the edge on its left.
            let half = (i as Half).saturating_mul(2).saturating_add(u32::from(b[1] > a[1]));
            if best.is_none_or(|(b, _)| x > b) {
                best = Some((x, half));
            }
            Some(x)
        });
        best.map(|(_, h)| h)
    }

    /// The region `p` is in.
    pub fn region_at(&self, p: Point) -> u32 {
        self.left_of(p, |_| true).map_or(OUTSIDE, |h| self.region(h))
    }

    /// Follow every loop, and find which loops bound the same region.
    fn trace(&mut self) {
        let halves = self.edges.len().saturating_mul(2);
        // Halves by the vertex they leave, counterclockwise.
        let mut leaving: Vec<(u32, f64, Half)> = (0..halves as u32)
            .map(|h| {
                let d = sub(self.point(self.from(twin(h))), self.point(self.from(h)));
                (self.from(h), d[1].atan2(d[0]), h)
            })
            .collect();
        leaving.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        self.next = vec![0; halves];
        for around in leaving.chunk_by(|a, b| a.0 == b.0) {
            // Arriving along the twin of one, the walk leaves by the next clockwise.
            let before = around.iter().cycle().skip(around.len().saturating_sub(1));
            for (this, before) in around.iter().zip(before) {
                if let Some(slot) = self.next.get_mut(twin(this.2) as usize) {
                    *slot = before.2;
                }
            }
        }
        const NONE: u32 = u32::MAX;
        let mut loop_of = vec![NONE; halves];
        let mut starts: Vec<(Half, f64)> = Vec::new();
        for h in 0..halves as u32 {
            if at(&loop_of, h as usize) != NONE {
                continue;
            }
            let n = starts.len() as u32;
            let origin = self.point(self.from(h));
            let mut area = 0.0;
            let mut now = h;
            loop {
                if let Some(slot) = loop_of.get_mut(now as usize) {
                    *slot = n;
                }
                let next = self.next(now);
                area += cross(sub(self.point(self.from(now)), origin), sub(self.point(self.from(next)), origin));
                now = next;
                if now == h || at(&loop_of, now as usize) != NONE {
                    break;
                }
            }
            starts.push((h, area * 0.5));
        }
        self.loops = vec![Vec::new()];
        let mut region_of = vec![NONE; starts.len()];
        let mut holes: Vec<(f64, Point, u32)> = Vec::new();
        let tiny = 1e-12;
        for (n, (h, area)) in starts.iter().enumerate() {
            if *area > tiny {
                if let Some(slot) = region_of.get_mut(n) {
                    *slot = self.loops.len() as u32;
                }
                self.loops.push(vec![*h]);
            } else {
                let corner = self.walk(*h).map(|h| self.point(self.from(h))).min_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
                let corner = corner.unwrap_or_default();
                holes.push((corner[0], corner, n as u32));
            }
        }
        // From the left: what is left of an island's leftmost corner has its region already.
        holes.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, corner, n) in holes {
            // Its own edges are at or right of the corner, whatever the rounding of where they pass it says.
            let other = |i: usize| [0, 1].iter().all(|side| at(&loop_of, i.saturating_mul(2).saturating_add(*side)) != n);
            let beside = self.left_of(corner, other).map(|h| at(&loop_of, h as usize));
            let region = beside.map(|l| at(&region_of, l as usize)).filter(|r| *r != NONE).unwrap_or(OUTSIDE);
            if let Some(slot) = region_of.get_mut(n as usize) {
                *slot = region;
            }
            if let (Some(loops), Some((h, _))) = (self.loops.get_mut(region as usize), starts.get(n as usize)) {
                loops.push(*h);
            }
        }
        self.region = loop_of.iter().map(|l| region_of.get(*l as usize).copied().unwrap_or(OUTSIDE)).collect();
    }
}

/// The turn from direction `a` to `b`: positive to the left, in radians.
pub(super) fn turn(a: Point, b: Point) -> f64 {
    cross(a, b).atan2(dot(a, b))
}
