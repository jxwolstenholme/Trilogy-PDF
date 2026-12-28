//! Puts the words of a table's area into rows and columns, from the ruled lines where there are
//! any and from the white space where there are none. Every word given goes into one cell.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::columns::{Column, Gutters, cut_headings, gutters, head, place};
use super::spacing::{Level, rows_by_white};
use super::value::{is_amount, is_date, is_figure, is_sign, is_year};
use super::words::{Chunk, Line, RULE_TOL, Rect, Rule, Word, centre, chunks, text_lines, typical_height};

/// The most cells the ruled lines of one table may make.
const MAX_FRAME: usize = 500_000;
/// The most columns the ruled lines of one table may make.
const MAX_COLUMNS: usize = 1_000;

/// The cells ruled lines make: `xs` and `ys` are the edges, from the table's outside in.
pub(super) struct Frame {
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Which of `xs` and `ys` are drawn, not just where the area ends.
    xs_drawn: Vec<bool>,
    ys_drawn: Vec<bool>,
    /// By cell: a line is drawn along its left edge, and along its top.
    left: Vec<bool>,
    top: Vec<bool>,
    /// Where the person parts the columns, in order: these and no others.
    parts: Option<Vec<f64>>,
}

/// Positions within [`RULE_TOL`] of one another as one.
fn grouped(mut at: Vec<f64>) -> Vec<f64> {
    at.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, f64, f64)> = Vec::new(); // (first, sum, count)
    for x in at {
        match out.last_mut() {
            Some((first, sum, n)) if x - *first <= RULE_TOL => {
                *sum += x;
                *n += 1.0;
            }
            _ => out.push((x, x, 1.0)),
        }
    }
    out.into_iter().map(|(_, sum, n)| sum / n).collect()
}

/// `at` with `lo` and `hi` as its ends, and which of them are lines.
fn with_ends(mut at: Vec<f64>, lo: f64, hi: f64) -> (Vec<f64>, Vec<bool>) {
    at.retain(|v| lo - RULE_TOL <= *v && *v <= hi + RULE_TOL);
    let mut drawn = vec![true; at.len()];
    if at.first().is_none_or(|f| *f > lo + RULE_TOL) {
        at.insert(0, lo);
        drawn.insert(0, false);
    }
    if at.len() < 2 || at.last().is_none_or(|l| *l < hi - RULE_TOL) {
        at.push(hi);
        drawn.push(false);
    }
    (at, drawn)
}

/// Marks in `out` (by band, then slab) the edges `rules` run along for at least half a cell.
fn draw(rules: &[Rule], at: &[f64], across: &[f64], mut mark: impl FnMut(usize, usize)) {
    let bands = across.len().saturating_sub(1);
    let mut covered = vec![0.0f64; bands * at.len()];
    for r in rules {
        let k = at.partition_point(|x| *x < r.at);
        let near = [k.checked_sub(1), Some(k)].into_iter().flatten().filter_map(|i| at.get(i).map(|x| (i, (x - r.at).abs())));
        let Some((i, d)) = near.reduce(|a, b| if b.1 < a.1 { b } else { a }) else { continue };
        if d > RULE_TOL {
            continue;
        }
        let first = across.partition_point(|y| *y <= r.from).saturating_sub(1);
        for b in first..bands {
            let (Some(&lo), Some(&hi)) = (across.get(b), across.get(b + 1)) else { break };
            if lo >= r.to {
                break;
            }
            if let Some(c) = covered.get_mut(b * at.len() + i) {
                *c = c.max((hi.min(r.to) - lo.max(r.from)) / (hi - lo).max(0.1));
            }
        }
    }
    for (n, _) in covered.iter().enumerate().filter(|(_, c)| **c >= 0.5) {
        mark(n / at.len(), n % at.len());
    }
}

impl Frame {
    /// An area with no lines in it.
    pub(super) fn open(area: Rect) -> Frame {
        let ends = |a: f64, b: f64| vec![a, b.max(a + 0.1)];
        Frame {
            xs: ends(area[0], area[2]),
            ys: ends(area[1], area[3]),
            xs_drawn: vec![false; 2],
            ys_drawn: vec![false; 2],
            left: vec![false],
            top: vec![false],
            parts: None,
        }
    }

    /// This area with its columns parted at `at` alone.
    pub(super) fn parted_at(mut self, at: &[f64]) -> Frame {
        let (Some(&from), Some(&to)) = (self.xs.first(), self.xs.last()) else { return self };
        let mut at: Vec<f64> = at.iter().copied().filter(|x| from < *x && *x < to).take(MAX_COLUMNS - 1).collect();
        at.sort_by(f64::total_cmp);
        at.dedup();
        self.parts = Some(at);
        self
    }

    /// The cells the lines make in `area`; `None` when they are too many to be a table's.
    pub(super) fn ruled(horizontal: &[Rule], vertical: &[Rule], area: Rect) -> Option<Frame> {
        let (xs, xs_drawn) = with_ends(grouped(vertical.iter().map(|r| r.at).collect()), area[0], area[2]);
        let (ys, ys_drawn) = with_ends(grouped(horizontal.iter().map(|r| r.at).collect()), area[1], area[3]);
        let cells = (xs.len() - 1).checked_mul(ys.len() - 1).filter(|n| *n <= MAX_FRAME && xs.len() <= MAX_COLUMNS)?;
        let mut f = Frame { left: vec![false; cells], top: vec![false; cells], xs, ys, xs_drawn, ys_drawn, parts: None };
        let slabs = f.slabs();
        let set = |list: &mut Vec<bool>, band: usize, slab: usize| {
            if slab < slabs
                && let Some(b) = list.get_mut(band * slabs + slab)
            {
                *b = true;
            }
        };
        let (mut left, mut top) = (std::mem::take(&mut f.left), std::mem::take(&mut f.top));
        draw(vertical, &f.xs, &f.ys, |band, slab| set(&mut left, band, slab));
        draw(horizontal, &f.ys, &f.xs, |slab, band| set(&mut top, band, slab));
        (f.left, f.top) = (left, top);
        Some(f)
    }

    /// Whether lines part it inside into rows, and into columns.
    pub(super) fn drawn_inside(&self) -> (bool, bool) {
        (self.ys.len() > 2, self.xs.len() > 2)
    }

    /// How many cells the lines make.
    pub(super) fn cells(&self) -> usize {
        self.slabs() * self.bands()
    }

    fn slabs(&self) -> usize {
        self.xs.len() - 1
    }

    fn bands(&self) -> usize {
        self.ys.len() - 1
    }

    /// How many of the cells the lines make have a word in them.
    pub(super) fn filled(&self, words: &[Word], at: &[usize]) -> usize {
        let regions = self.regions();
        at.iter().filter_map(|&i| words.get(i)).map(|w| regions.at(self.cell(centre(&w.rect))).0).collect::<BTreeSet<_>>().len()
    }

    /// The cell at `p`, and for a point outside the nearest one.
    fn cell(&self, p: [f64; 2]) -> (usize, usize) {
        let at = |edges: &[f64], v: f64| edges.partition_point(|e| *e <= v).saturating_sub(1).min(edges.len().saturating_sub(2));
        (at(&self.ys, p[1]), at(&self.xs, p[0]))
    }

    /// Each cell's region: the merged cells no line parts, by their first cell.
    fn regions(&self) -> Regions {
        let (bands, slabs) = (self.bands(), self.slabs());
        let mut of: Vec<usize> = (0..bands * slabs).collect();
        fn root(of: &mut [usize], mut i: usize) -> usize {
            while let Some(&p) = of.get(i).filter(|p| **p != i) {
                let above = of.get(p).copied().unwrap_or(p);
                if let Some(slot) = of.get_mut(i) {
                    *slot = above;
                }
                i = above;
            }
            i
        }
        for band in 0..bands {
            for slab in 0..slabs {
                let i = band * slabs + slab;
                let mut unite = |j: usize| {
                    let (a, b) = (root(&mut of, i), root(&mut of, j));
                    if let Some(slot) = of.get_mut(a.max(b)) {
                        *slot = a.min(b);
                    }
                };
                if slab > 0 && !self.left.get(i).copied().unwrap_or(true) {
                    unite(i - 1);
                }
                if band > 0 && !self.top.get(i).copied().unwrap_or(true) {
                    unite(i - slabs);
                }
            }
        }
        let mut spans = vec![[usize::MAX, 0, usize::MAX, 0]; bands * slabs];
        for i in 0..bands * slabs {
            let r = root(&mut of, i);
            if let Some(slot) = of.get_mut(i) {
                *slot = r;
            }
            if let Some(s) = spans.get_mut(r) {
                let (band, slab) = (i / slabs, i % slabs);
                *s = [s[0].min(band), s[1].max(band), s[2].min(slab), s[3].max(slab)];
            }
        }
        Regions { of, spans, slabs }
    }
}

struct Regions {
    of: Vec<usize>,
    /// By region: its first and last band, first and last slab.
    spans: Vec<[usize; 4]>,
    slabs: usize,
}

impl Regions {
    fn at(&self, (band, slab): (usize, usize)) -> (usize, [usize; 4]) {
        let r = self.of.get(band * self.slabs + slab).copied().unwrap_or(0);
        (r, self.spans.get(r).copied().unwrap_or([band, band, slab, slab]))
    }
}

/// A table's cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Grid {
    pub rows: Vec<Vec<String>>,
    /// Where each column starts and ends.
    pub columns: Vec<[f64; 2]>,
    pub rect: Rect,
    /// The cells, by row and column, where a figure stands apart from a text beside it.
    pub apart: Vec<[usize; 2]>,
    /// The top and bottom of each row's text.
    pub ys: Vec<[f64; 2]>,
}

/// The pieces of one region on one text line, and the columns they go in.
struct Part {
    chunks: Vec<Chunk>,
    columns: Vec<usize>,
    /// First and last slab of the region.
    slabs: [usize; 2],
    /// The region's first and last band.
    bands: [usize; 2],
    region: usize,
}

struct TextLine {
    band: usize,
    rect: Rect,
    parts: Vec<Part>,
}

impl TextLine {
    /// The pieces before they are in columns.
    fn pieces_in_order(&self) -> impl Iterator<Item = &Chunk> {
        self.parts.iter().flat_map(|p| &p.chunks)
    }

    fn pieces(&self) -> impl Iterator<Item = (usize, &Chunk)> {
        self.parts.iter().flat_map(|p| p.columns.iter().copied().zip(&p.chunks))
    }
}

/// The words `at` (indices into `words`) as a table in `frame`.
pub(super) fn build(words: &[Word], at: &[usize], frame: &Frame) -> Grid {
    let h = typical_height(words, at);
    let regions = frame.regions();
    let region_of = |i: usize| words.get(i).map(|w| regions.at(frame.cell(centre(&w.rect)))).unwrap_or((0, [0; 4]));

    // A cell merged over several rows has its text at any height, so it takes no part in the
    // rows' text lines.
    let mut by_band: Vec<Vec<usize>> = vec![Vec::new(); frame.bands()];
    let mut merged: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &i in at {
        let (region, [b0, b1, ..]) = region_of(i);
        if b0 == b1 {
            if let Some(b) = by_band.get_mut(b0) {
                b.push(i);
            }
        } else {
            merged.entry(region).or_default().push(i);
        }
    }
    let part_line = |line: &Line, band: usize| -> TextLine {
        let mut groups: Vec<(usize, [usize; 4], Vec<usize>)> = Vec::new();
        for &i in &line.words {
            let (region, span) = region_of(i);
            match groups.iter_mut().find(|g| g.0 == region) {
                Some(g) => g.2.push(i),
                None => groups.push((region, span, vec![i])),
            }
        }
        let parts = groups
            .into_iter()
            .map(|(region, [b0, b1, s0, s1], at)| Part {
                chunks: chunks(words, &at, |_, _| false),
                columns: Vec::new(),
                slabs: [s0, s1],
                bands: [b0, b1],
                region,
            })
            .collect();
        TextLine { band, rect: line.rect, parts }
    };
    let mut lines: Vec<TextLine> = by_band
        .iter()
        .enumerate()
        .flat_map(|(b, at)| text_lines(words, at).into_iter().map(move |l| (b, l)))
        .map(|(b, l)| part_line(&l, b))
        .collect();
    let mut tall: Vec<TextLine> =
        merged.values().flat_map(|at| text_lines(words, at)).map(|l| part_line(&l, frame.cell(centre(&l.rect)).0)).collect();

    // The columns: the ruled ones, and those white space makes inside them.
    let mut columns: Vec<Column> = Vec::new();
    for slab in 0..frame.slabs() {
        let own: Vec<Vec<&Chunk>> = lines
            .iter()
            .chain(&tall)
            .map(|l| l.parts.iter().filter(|p| p.slabs == [slab, slab]).flat_map(|p| &p.chunks).collect::<Vec<_>>())
            .filter(|l| !l.is_empty())
            .collect();
        let drawn = |k: usize| frame.xs_drawn.get(k).copied().unwrap_or(false);
        let boxed = frame.slabs() > 1 && drawn(slab) && drawn(slab + 1);
        let (from, to) = (frame.xs.get(slab).copied().unwrap_or(0.0), frame.xs.get(slab + 1).copied().unwrap_or(0.0));
        let found = match &frame.parts {
            Some(at) => Gutters { at: at.clone(), rows: Vec::new() },
            None => gutters(&own, h, boxed),
        };
        let mut edges = vec![from];
        edges.extend(found.at);
        edges.push(to);
        for (k, pair) in edges.windows(2).enumerate() {
            let rows = found.rows.get(k).copied().flatten();
            let mut c = Column { from: pair[0], to: pair[1], slab, text: None, rows };
            for r in own.iter().flatten().map(|c| c.rect) {
                if c.from - 0.1 <= r[0] && r[2] <= c.to + 0.1 {
                    c.text = Some(c.text.map_or([r[0], r[2]], |t| [t[0].min(r[0]), t[1].max(r[2])]));
                }
            }
            columns.push(c);
        }
    }
    let plain = |l: &TextLine| l.pieces_in_order().all(|c| !is_figure(&c.text) || is_year(&c.text));
    let counts: Vec<(usize, bool)> = lines.iter().map(|l| (l.pieces_in_order().count(), plain(l))).collect();
    let first_figures = counts.iter().position(|c| !c.1).unwrap_or(0);
    // The regions with cells side by side that no line parts, as the rows under ruled headings.
    let open: BTreeSet<usize> = lines.iter().chain(&tall).flat_map(|l| &l.parts).filter(|p| p.chunks.len() > 1).map(|p| p.region).collect();
    for (n, l) in lines.iter_mut().chain(&mut tall).enumerate() {
        let headings = counts.get(n).is_some_and(|c| c.1);
        // Whether the line under it has more pieces and no figures either.
        let grouped = headings && counts.get(n).zip(counts.get(n + 1)).is_some_and(|(a, b)| b.1 && b.0 > a.0);
        for part in &mut l.parts {
            let first = columns.partition_point(|c| c.slab < part.slabs[0]);
            let end = columns.partition_point(|c| c.slab <= part.slabs[1]).max(first + 1);
            let given = frame.parts.is_some();
            part.chunks = part.chunks.drain(..).flat_map(|c| cut_at_columns(c, words, &columns, given && !headings)).collect();
            let own = columns.get(first..end).filter(|own| headings && part.slabs[0] == part.slabs[1] && own.len() > 1);
            let heads = own.and_then(|own| {
                if n < first_figures {
                    part.chunks = cut_headings(std::mem::take(&mut part.chunks), own, words, h);
                }
                // Under the figures, text that begins where a column's does and ends in it is no
                // heading of a group.
                let begins = |c: &Chunk| own.iter().filter_map(|o| o.rows).any(|t| (c.rect[0] - t[0]).abs() <= 0.1 * h && c.rect[2] <= t[1]);
                head(&part.chunks, own, h, grouped && (n < first_figures || !part.chunks.iter().any(begins)))
            });
            part.columns = match heads {
                Some(at) => at.into_iter().map(|i| i + first).collect(),
                None => place(&part.chunks, &columns, first..end, part.slabs[0] != part.slabs[1] && !open.contains(&part.region)),
            };
        }
    }

    // The rows: one for each ruled one, or as many as its text lines make.
    let filled = by_band.iter().filter(|b| !b.is_empty()).count();
    let mut rows: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut k = 0;
    while let Some(band) = lines.get(k).map(|l| l.band) {
        let end = k + lines.iter().skip(k).take_while(|l| l.band == band).count();
        let own = lines.get(k..end).unwrap_or_default();
        let drawn = |k: usize| frame.ys_drawn.get(k).copied().unwrap_or(false);
        let ruled = drawn(band) && drawn(band + 1);
        if own.len() > 1 && !(ruled && one_row(own, &columns, words, filled)) {
            rows.extend(rows_of(own, &columns, words, h).into_iter().map(|r| (band, r.into_iter().map(|i| i + k).collect())));
        } else {
            rows.push((band, (k..end).collect()));
        }
        k = end;
    }
    // A merged cell may be the only text in its first row.
    let mut starts: Vec<usize> = Vec::new();
    for part in tall.iter().flat_map(|l| &l.parts) {
        starts.push(part.bands[0]);
    }
    for l in &tall {
        starts.push(l.band);
    }
    for band in starts {
        if !rows.iter().any(|r| r.0 == band) {
            rows.push((band, Vec::new()));
        }
    }
    rows.sort_by_key(|r| r.0);

    let mut cells: Vec<Vec<Vec<&str>>> = vec![vec![Vec::new(); columns.len()]; rows.len()];
    let mut put = |row: usize, column: usize, text| {
        if let Some(c) = cells.get_mut(row).and_then(|r| r.get_mut(column)) {
            c.push(text);
        }
    };
    let mut apart: BTreeSet<[usize; 2]> = BTreeSet::new();
    for (r, (_, members)) in rows.iter().enumerate() {
        for &i in members {
            let found = lines.get(i).into_iter().flat_map(|l| stands_apart(l, words)).chain(in_line_with(&lines, i, words));
            apart.extend(found.map(|c| [r, c]));
        }
        for (column, chunk) in members.iter().filter_map(|&i| lines.get(i)).flat_map(TextLine::pieces) {
            put(r, column, chunk.text.as_str());
        }
    }
    // Figures one under the other in a cell with no lines between belong to the rows beside
    // them; other text is the merged cell's own and goes in its first row.
    let mut figures: HashMap<usize, usize> = HashMap::new();
    for p in tall.iter().flat_map(|l| &l.parts).filter(|p| p.chunks.iter().any(|c| is_figure(&c.text))) {
        *figures.entry(p.region).or_default() += 1;
    }
    for l in &tall {
        for p in &l.parts {
            let band = if figures.get(&p.region).is_some_and(|n| *n > 1) { l.band } else { p.bands[0] };
            let row = rows.iter().position(|r| r.0 == band).unwrap_or(0);
            for (column, chunk) in p.columns.iter().zip(&p.chunks) {
                put(row, *column, chunk.text.as_str());
            }
        }
    }
    // A figure on a line of its own among the words of a cell's other lines is another column's.
    for (r, (_, members)) in rows.iter().enumerate() {
        apart.extend(among_words(&lines, members).into_iter().map(|c| [r, c]));
    }
    let ys: Vec<[f64; 2]> = rows
        .iter()
        .enumerate()
        .filter(|(r, _)| cells.get(*r).is_some_and(|c| c.iter().any(|c| !c.is_empty())))
        .map(|(_, (band, members))| {
            let own = members.iter().filter_map(|&i| lines.get(i)).map(|l| [l.rect[1], l.rect[3]]);
            own.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]).unwrap_or_else(|| {
                let at = |k: usize| frame.ys.get(k).copied().unwrap_or(0.0);
                [at(*band), at(band + 1)]
            })
        })
        .collect();
    // Rows and columns with nothing in them go, so the rest move up.
    let row_of = |r: usize| cells.iter().take(r).filter(|r| r.iter().any(|c| !c.is_empty())).count();
    let apart: Vec<[usize; 2]> = apart.into_iter().map(|[r, c]| [row_of(r), c]).collect();
    let rows: Vec<Vec<String>> =
        cells.into_iter().filter(|r| r.iter().any(|c| !c.is_empty())).map(|r| r.into_iter().map(|c| in_one_cell(&c)).collect()).collect();
    let used: Vec<bool> = (0..columns.len()).map(|c| rows.iter().any(|r| r.get(c).is_some_and(|t| !t.is_empty()))).collect();
    let keep = |c: usize| used.get(c).copied().unwrap_or(false);
    Grid {
        ys,
        apart: apart.into_iter().map(|[r, c]| [r, used.iter().take(c).filter(|u| **u).count()]).collect(),
        rows: rows.into_iter().map(|r| r.into_iter().enumerate().filter(|(c, _)| keep(*c)).map(|(_, t)| t).collect()).collect(),
        columns: columns.iter().enumerate().filter(|(c, _)| keep(*c)).map(|(_, c)| c.text.unwrap_or([c.from, c.to])).collect(),
        rect: [
            frame.xs.first().copied().unwrap_or(0.0),
            frame.ys.first().copied().unwrap_or(0.0),
            frame.xs.last().copied().unwrap_or(0.0),
            frame.ys.last().copied().unwrap_or(0.0),
        ],
    }
}

/// The columns in which `line` has a figure and a text side by side with more than the space
/// between words from one to the other.
fn stands_apart(line: &TextLine, words: &[Word]) -> impl Iterator<Item = usize> {
    let pieces: Vec<(usize, &Chunk)> = line.pieces().collect();
    let inside = |c: &Chunk| c.words.iter().skip(1).any(|&i| words.get(i).is_some_and(|w| w.apart));
    let beside =
        |a: &Chunk, b: &Chunk| is_figure(&a.text) != is_figure(&b.text) && b.words.first().and_then(|&i| words.get(i)).is_some_and(|w| w.apart);
    let mut out: Vec<usize> = pieces.iter().filter(|(_, c)| inside(c)).map(|(k, _)| *k).collect();
    out.extend(pieces.windows(2).filter_map(|w| match w {
        [(k, a), (n, b)] if k == n && beside(a, b) => Some(*k),
        _ => None,
    }));
    out.into_iter()
}

/// The columns in which the text lines `members` of one row have an amount alone on a line, and
/// words on others.
fn among_words(lines: &[TextLine], members: &[usize]) -> BTreeSet<usize> {
    let pieces = || members.iter().filter_map(|&i| lines.get(i).map(|l| (i, l))).flat_map(|(i, l)| l.pieces().map(move |(c, p)| (i, c, p)));
    let words: Vec<(usize, usize)> = pieces().filter(|(_, _, p)| !is_figure(&p.text) && !is_sign(&p.text)).map(|(i, c, _)| (i, c)).collect();
    let amounts = pieces().filter(|(_, _, p)| is_amount(&p.text) && !is_date(&p.text));
    amounts.filter(|(i, c, _)| words.iter().any(|(k, w)| w == c && k != i)).map(|(_, c, _)| c).collect()
}

/// The columns in which line `own` has a figure and a text side by side though the figure is
/// where other lines have a column of figures: the next column, which this line has nothing in,
/// or one in the same cells, told by where figures of different lengths end.
fn in_line_with(lines: &[TextLine], own: usize, words: &[Word]) -> Vec<usize> {
    /// How many lines above and below are looked at.
    const NEARBY: usize = 60;
    let Some(line) = lines.get(own) else { return Vec::new() };
    let near = own.saturating_sub(NEARBY)..own + NEARBY + 1;
    let others = || lines.iter().enumerate().skip(near.start).take(near.len()).filter(move |(i, _)| *i != own).map(|(_, l)| l);
    let word = |i: &usize| words.get(*i);
    let next_has = |column: usize, w: &Word| {
        line.pieces().all(|(c, _)| c != column + 1)
            && others().flat_map(TextLine::pieces).any(|(c, p)| {
                let shared = p.rect[2].min(w.rect[2]) - p.rect[0].max(w.rect[0]);
                c == column + 1 && is_figure(&p.text) && 2.0 * shared > (p.rect[2] - p.rect[0]).min(w.rect[2] - w.rect[0])
            })
    };
    let ends_with = |column: usize, w: &Word| {
        let tol = 0.06 * w.height();
        let same = |v: &&Word| is_figure(&v.text) && (v.rect[2] - w.rect[2]).abs() <= tol;
        let one = |l: &TextLine| l.pieces().filter(|(c, _)| *c == column).flat_map(|(_, p)| &p.words).filter_map(word).find(same).map(|v| v.rect[0]);
        let lefts: Vec<f64> = others().filter_map(one).collect();
        lefts.len() >= 2 && lefts.iter().any(|x| (x - w.rect[0]).abs() > 4.0 * tol)
    };
    // Figures that begin at one place after different words.
    let begins_with = |column: usize, w: &Word| {
        let tol = 0.06 * w.height();
        let own_words =
            |l: &TextLine| -> Vec<&Word> { l.pieces().filter(|(c, _)| *c == column).flat_map(|(_, p)| &p.words).filter_map(word).collect() };
        let before = |words: &[&Word]| words.iter().take_while(|v| v.rect[0] < w.rect[0] - tol).map(|v| v.text.clone()).collect::<Vec<_>>();
        let own = before(&own_words(line));
        let begins = |words: &[&Word]| words.iter().any(|v| is_figure(&v.text) && (v.rect[0] - w.rect[0]).abs() <= tol);
        let found: Vec<Vec<String>> = others().map(own_words).filter(|v| begins(v)).map(|v| before(&v)).collect();
        !own.is_empty() && is_amount(&w.text) && found.len() >= 2 && found.iter().any(|f| *f != own)
    };
    let mixed = |p: &Chunk| p.words.iter().filter_map(word).any(|w| !is_figure(&w.text) && !is_sign(&w.text));
    let found = line.pieces().filter(|(_, p)| mixed(p)).filter(|(c, p)| {
        let mut figures = p.words.iter().filter_map(word).filter(|w| is_figure(&w.text));
        figures.any(|w| next_has(*c, w) || ends_with(*c, w) || begins_with(*c, w))
    });
    found.map(|(c, _)| c).collect()
}

/// The lines of a cell as one text. A figure a narrow cell broke in the middle is put together:
/// `24/12/202` and `6` are 24/12/2026.
fn in_one_cell(lines: &[&str]) -> String {
    let mut out = String::new();
    for l in lines {
        let last = out.rsplit(' ').next().unwrap_or_default();
        let next = l.split(' ').next().unwrap_or_default();
        let broken = !last.is_empty() && last.contains(['/', ',', '.']) && !is_figure(last) && is_figure(&format!("{last}{next}"));
        if !out.is_empty() && !broken {
            out.push(' ');
        }
        out.push_str(l);
    }
    out
}

/// The column with the most of `r` in it.
fn column_of(columns: &[Column], r: &Rect) -> Option<usize> {
    let from = columns.partition_point(|c| c.to <= r[0]);
    let near = columns.iter().enumerate().skip(from).take_while(|(_, c)| c.from < r[2]);
    near.max_by(|a, b| a.1.shared(r).total_cmp(&b.1.shared(r))).map(|(i, _)| i)
}

/// `chunk` in two or more where a wide space in it falls between two columns: narrow columns can
/// be nearer one another than the cells of wider ones. With `given`, columns the person parted,
/// any space a line goes through.
fn cut_at_columns(chunk: Chunk, words: &[Word], columns: &[Column], given: bool) -> Vec<Chunk> {
    /// Wider than the space between two words, in letter heights.
    const WIDE: f64 = 0.4;
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut last: Option<&Word> = None;
    for &i in &chunk.words {
        let Some(w) = words.get(i) else { continue };
        let cut = last.is_none_or(|p| {
            if given {
                let from = columns.partition_point(|c| c.to < centre(&p.rect)[0]);
                return columns
                    .get(from)
                    .is_some_and(|c| c.to < centre(&w.rect)[0] && (is_figure(&w.text) || is_figure(&p.text) || c.to <= w.rect[0]));
            }
            let wide = w.apart || w.rect[0] - p.rect[2] > WIDE * w.height().min(p.height());
            wide && !is_sign(&p.text) && column_of(columns, &p.rect) != column_of(columns, &w.rect)
        });
        match out.last_mut().filter(|_| !cut) {
            Some(c) => c.push(i),
            None => out.push(vec![i]),
        }
        last = Some(w);
    }
    if out.len() < 2 {
        return vec![chunk];
    }
    out.into_iter().flat_map(|at| chunks(words, &at, |_, _| false)).collect()
}

/// Whether the text of a line is too long for the next line's first word to have gone on it.
fn wrapped(above: &Chunk, below: &Chunk, column: &Column, words: &[Word]) -> bool {
    wrapped_by(above, below, column, words, 0.05)
}

/// As [`wrapped`], with the word too long by at least `more` letter heights.
fn wrapped_by(above: &Chunk, below: &Chunk, column: &Column, words: &[Word], more: f64) -> bool {
    let Some(first) = below.words.first().and_then(|&i| words.get(i)) else { return false };
    let space = 0.25 * first.height();
    let right = column.text.map_or(column.to, |t| t[1]);
    above.rect[2] + space + (first.rect[2] - first.rect[0]) > right + more * first.height()
}

/// Whether `below`, which could be a cell of its own, reads as the rest of `above`: that one all
/// but fills the column, and the next word had no room.
fn carries_on(above: &Chunk, below: &Chunk, column: &Column, words: &[Word]) -> bool {
    let room = column.text.map_or(column.to - column.from, |t| t[1] - t[0]);
    wrapped(above, below, column, words) && above.rect[2] - above.rect[0] >= 0.8 * room
}

/// Whether two pieces of one column line up as lines of one cell's text do.
fn aligned(a: &Rect, b: &Rect, h: f64) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= 0.5 * h;
    near(a[0], b[0]) || near(a[2], b[2]) || near((a[0] + a[2]) / 2.0, (b[0] + b[2]) / 2.0)
}

/// Whether the text lines of a ruled row are one row whose text wraps, not several rows with no
/// lines between. `bands` is how many ruled rows the table has.
fn one_row(lines: &[TextLine], columns: &[Column], words: &[Word], bands: usize) -> bool {
    let several = |l: &TextLine| {
        let mut p = l.pieces().map(|(c, _)| c);
        p.next().is_some_and(|first| p.any(|c| c != first))
    };
    // Whole figures one under the other, beside other text, are different rows' figures. Where
    // lines part the table's rows, only those with a name each are: rent steps in one cell are not.
    let name = lines.iter().flat_map(TextLine::pieces).map(|(c, _)| c).min().unwrap_or(0);
    let named = |l: &TextLine| bands <= 2 || l.pieces().any(|(c, _)| c == name);
    let mut figures = vec![0usize; columns.len()];
    for l in lines.iter().filter(|l| several(l) && named(l)) {
        for c in l.pieces().filter(|(_, p)| is_figure(&p.text)).map(|(c, _)| c).collect::<BTreeSet<_>>() {
            if let Some(n) = figures.get_mut(c) {
                *n += 1;
            }
        }
    }
    if figures.iter().any(|n| *n > 1) {
        return false;
    }
    if bands > 2 {
        return true;
    }
    let (mut pairs, mut full) = (0usize, 0usize);
    for w in lines.windows(2) {
        let [a, b] = w else { continue };
        for (c, below) in b.pieces() {
            for (_, above) in a.pieces().filter(|(k, _)| *k == c) {
                pairs += 1;
                full += usize::from(columns.get(c).is_some_and(|col| wrapped(above, below, col, words)));
            }
        }
    }
    full * 5 >= pairs * 3
}

/// The rows of `lines`, where no ruled lines say: by the white between them from the first figures
/// on, when that tells, and by what the lines hold.
fn rows_of(lines: &[TextLine], columns: &[Column], words: &[Word], h: f64) -> Vec<Vec<usize>> {
    /// How much wider than usual a font's space can be, in letter heights.
    const WIDE_SPACE: f64 = 0.15;
    let rows = split_rows(lines, columns, words, h);
    let levels: Vec<Level> = lines.iter().map(|l| Level { rect: l.rect, pieces: l.pieces().collect() }).collect();
    let wraps = |c: usize, a: &Chunk, b: &Chunk| columns.get(c).is_some_and(|col| wrapped_by(a, b, col, words, -WIDE_SPACE));
    let Some(body) = rows_by_white(&levels, h, wraps) else { return rows };
    let first = body.first().and_then(|r| r.first()).copied().unwrap_or(0);
    let above = rows.into_iter().map(|r| r.into_iter().filter(|i| *i < first).collect::<Vec<_>>()).filter(|r| !r.is_empty());
    above.chain(body).collect()
}

/// Which text lines (indices into `lines`) make each row, where no ruled lines say.
fn split_rows(lines: &[TextLine], columns: &[Column], words: &[Word], h: f64) -> Vec<Vec<usize>> {
    let figure_in = |l: &TextLine, c: usize| l.pieces().any(|(k, p)| k == c && is_figure(&p.text));
    let has_figure = |l: &TextLine| l.pieces().any(|(_, p)| is_figure(&p.text));
    let pitch = |a: &TextLine, b: &TextLine| centre(&b.rect)[1] - centre(&a.rect)[1];

    // How far apart rows are: from the lines that must be rows of their own.
    let mut apart: Vec<f64> = lines
        .windows(2)
        .filter_map(|w| {
            let [a, b] = w else { return None };
            let both = a.pieces().any(|(c, p)| is_figure(&p.text) && figure_in(b, c));
            both.then(|| pitch(a, b))
        })
        .collect();
    apart.sort_by(f64::total_cmp);
    let all: Vec<f64> = lines.windows(2).filter_map(|w| w.first().zip(w.last()).map(|(a, b)| pitch(a, b))).filter(|p| *p > 0.5 * h).collect();
    let least = all.iter().copied().fold(f64::INFINITY, f64::min);
    let most = all.iter().copied().fold(0.0, f64::max);
    let row_pitch = apart.get(apart.len() / 2).copied();
    // Lines set closer than rows are belong together.
    let close = |p: f64| match row_pitch {
        Some(r) => p < 0.85 * r,
        None => most > 1.25 * least && p <= 1.1 * least,
    };
    let populated = lines.iter().flat_map(TextLine::pieces).map(|(c, _)| c).collect::<BTreeSet<_>>().len();
    // A line in the first column alone, under a text with room for it, is a sub-heading; a
    // table that has some is likely to have others.
    let alone = |l: &TextLine| {
        let mut own = l.pieces();
        own.next().is_some_and(|p| p.0 == 0) && own.next().is_none()
    };
    let runs_on = |b: &Chunk| b.text.starts_with(|ch: char| ch.is_lowercase() || matches!(ch, '(' | '&' | '/'));
    let headed = lines.windows(2).enumerate().any(|(i, w)| {
        let [a, b] = w else { return false };
        let pair = a.pieces().find(|p| p.0 == 0).zip(b.pieces().find(|p| p.0 == 0)).zip(columns.first());
        // The first line of all has none above it to tell by, so the one below it does.
        pair.is_some_and(|(((_, above), (_, below)), col)| {
            !runs_on(below) && !carries_on(above, below, col, words) && (alone(b) || (i == 0 && alone(a)))
        })
    });

    // The columns that hold text, going by the lines with a name: a date or a number there is
    // part of a text that wraps (`10 years from` over `25/12/2016`).
    let named = |l: &TextLine| l.pieces().any(|(c, _)| c == 0);
    let mut held = vec![(0usize, 0usize); columns.len()];
    for (c, p) in lines.iter().filter(|l| named(l)).flat_map(TextLine::pieces) {
        if let Some((figures, all)) = held.get_mut(c) {
            *figures += usize::from(is_figure(&p.text));
            *all += 1;
        }
    }
    let holds_text = |c: usize| held.get(c).is_some_and(|(figures, all)| *all > 1 && figures * 4 <= *all);

    let first_figures = lines.iter().position(|l| l.pieces().any(|(_, p)| is_figure(&p.text) && !is_year(&p.text))).unwrap_or(0);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let joins = rows.last().is_some_and(|row| {
            let members = || row.iter().filter_map(|&p| lines.get(p));
            let Some(prev) = members().next_back() else { return false };
            // What each piece of this line stands under in the row so far.
            let mut under: Vec<(usize, &Chunk, &TextLine, &Chunk)> = Vec::new();
            for (c, piece) in l.pieces() {
                let above = members().rev().find_map(|m| m.pieces().filter(|(k, _)| *k == c).last().map(|(_, a)| (m, a)));
                under.extend(above.map(|(m, a)| (c, piece, m, a)));
            }
            if under.is_empty() {
                // Set half a line lower: a cell centred beside one with more lines.
                let least = (prev.rect[3] - prev.rect[1]).min(l.rect[3] - l.rect[1]);
                return prev.rect[3] - l.rect[1] > 0.25 * least;
            }
            let limit = row_pitch.map_or(2.0 * h, |r| 1.15 * r);
            // Two figures, or a figure and a text, in one column are two rows' cells. Text goes
            // on only right under what it goes on from, and in line with it.
            let rest = |c: usize, a: &Chunk, b: &Chunk| is_figure(&b.text) && !is_figure(&a.text) && c > 0 && holds_text(c) && !named(l);
            let own_cell = |c: usize, a: &Chunk, b: &Chunk| (is_figure(&a.text) || is_figure(&b.text)) && !rest(c, a, b);
            if under.iter().any(|(c, b, m, a)| own_cell(*c, a, b) || pitch(m, l) > limit || !aligned(&a.rect, &b.rect, h)) {
                return false;
            }
            let near = under.iter().all(|(_, _, m, _)| close(pitch(m, l)));
            // One cell's lines are not set far apart.
            if !near && under.iter().any(|(_, _, m, _)| pitch(m, l) > 1.4 * h) {
                return false;
            }
            let full = |c: usize, a: &Chunk, b: &Chunk| columns.get(c).is_some_and(|col| wrapped(a, b, col, words));
            let pieces = l.pieces().count();
            if under.len() == pieces {
                let some = pieces < populated;
                let sub_heading = headed && under.iter().all(|(c, ..)| *c == 0);
                let wraps = !named(l) && under.iter().any(|(c, b, _, a)| (rest(*c, a, b) || runs_on(b)) && full(*c, a, b));
                return (near && row_pitch.is_some())
                    || (some && near && wraps && under.iter().all(|(c, b, _, a)| full(*c, a, b)))
                    || (some
                        && under.iter().all(|(c, b, _, a)| {
                            (runs_on(b) || rest(*c, a, b)) && (near || full(*c, a, b))
                                || (!sub_heading && columns.get(*c).is_some_and(|col| carries_on(a, b, col, words)))
                        }));
            }
            // Headings of several lines, those of the names set beside the last.
            let heading = |l: &TextLine| l.pieces().all(|(_, p)| !is_figure(&p.text));
            let new = l.pieces().filter(|(c, _)| under.iter().all(|u| u.0 != *c)).all(|(c, _)| c == 0);
            if i < first_figures && near && row_pitch.is_some() && new && under.len() > 1 && members().all(heading) {
                return true;
            }
            // A text that starts above the line its row's figures are on.
            let above = prev.pieces().count();
            row.len() == 1
                && under.len() == above
                && !has_figure(prev)
                && under.iter().all(|(c, b, _, a)| full(*c, a, b) && (runs_on(b) || (near && above == 1)))
        });
        match rows.last_mut().filter(|_| joins) {
            Some(r) => r.push(i),
            None => rows.push(vec![i]),
        }
    }
    rows
}
