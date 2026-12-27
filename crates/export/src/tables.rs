//! Finds the tables on a page and reads them into rows and columns, for Export to Excel.
//!
//! A page is its letters and its straight lines ([`PageInput`]). [`find`] gives the tables that
//! are there, ruled or lined up by white space; [`take`] reads one area the person marked,
//! whatever is in it. Either way every word in a table's area is in exactly one of its cells.
//! [`joined`] puts together tables that carry on over pages, and [`sheets`] turns tables into
//! worksheets.

mod columns;
mod grid;
mod sheets;
mod value;
mod words;

#[cfg(test)]
mod tests;

pub use sheets::{Joined, joined, sheets};

use grid::{Frame, Grid, build};
use words::{Line, RULE_TOL, Rect, Rule, Turn, Word, centre, chunks, holds, join, rules, text_lines, typical_height, words};

/// A letter (or a ligature) of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub text: String,
    /// Its box `[x0, y0, x1, y1]` on the page as shown: points from the top left, y down.
    pub rect: [f64; 4],
    /// The way the text runs: `[1, 0]` is left to right.
    pub direction: [f64; 2],
    /// A space or a line break comes before it.
    pub starts_word: bool,
}

/// What a page shows, as far as tables go.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageInput {
    /// In reading order.
    pub glyphs: Vec<Glyph>,
    /// The straight lines drawn on it, and the edges of what is filled, as boxes in the space of
    /// [`Glyph::rect`]. Lines that are neither level nor upright are ignored.
    pub lines: Vec<[f64; 4]>,
}

/// A table read from a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// 0-based.
    pub page: usize,
    /// Where it is, in the space of [`Glyph::rect`].
    pub rect: [f64; 4],
    /// Where each column's text starts and ends, along the text.
    pub columns: Vec<[f64; 2]>,
    /// Each row has a text for every column, empty where the cell is.
    pub rows: Vec<Vec<String>>,
    /// How many of the first rows are headings.
    pub headings: usize,
}

/// The tables of a page, top to bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTables {
    pub tables: Vec<Table>,
    /// The page has too many words or lines (a dense drawing) for all of them to be looked at,
    /// so a table may have been missed.
    pub partly_read: bool,
}

/// More words than this and the page is not looked at.
const MAX_WORDS: usize = 100_000;
/// The most boxes of ruled lines looked at on one page.
const MAX_FRAMES: usize = 2_000;
/// The most words and ruled cells read over all the boxes of one page, which can be nested.
const MAX_WORK: usize = 1_000_000;
/// The most tables one page gives.
const MAX_TABLES: usize = 500;
/// The most tests of whether two lines meet.
const MAX_CROSSINGS: usize = 40_000_000;

/// The tables on `page`.
pub fn find(page: usize, input: &PageInput) -> PageTables {
    let turn = Turn::of(&input.glyphs);
    let lines = rules(input, turn);
    let words = words(input, turn, &lines.vertical);
    if words.len() > MAX_WORDS {
        return PageTables { tables: Vec::new(), partly_read: true };
    }
    let index = Index::new(&words);
    let mut used = vec![false; words.len()];
    let mut grids: Vec<Grid> = Vec::new();

    let (frames, mut complete) = frames(&lines.horizontal, &lines.vertical, &words, &index);
    let mut work = 0;
    let mut found: Vec<(usize, Vec<usize>, Grid)> = frames
        .iter()
        .filter_map(|f| {
            if work > MAX_WORK {
                complete = false;
                return None;
            }
            let at = index.within(&words, &f.rect);
            let frame = Frame::ruled(&f.horizontal, &f.vertical, f.rect)?;
            work += at.len() + frame.cells();
            let grid = build(&words, &at, &frame);
            let (rows, columns) = frame.drawn_inside();
            let good = if columns && rows { is_ruled_table(&grid) } else { is_spaced_table(&grid, if rows { 2 } else { 3 }) };
            if !good {
                return None;
            }
            let boxes = frame.filled(&words, &at);
            let (at, grid) = with_lines_beside(&words, &index, f, at, grid);
            Some((boxes, at, grid))
        })
        .collect();
    // The one with most ruled cells filled first: a box round the whole page gives way to the table inside it.
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, at, grid) in found {
        if at.iter().any(|&i| used.get(i).copied().unwrap_or(true)) {
            continue;
        }
        for i in at {
            if let Some(u) = used.get_mut(i) {
                *u = true;
            }
        }
        grids.push(grid);
    }

    let rest: Vec<usize> = (0..words.len()).filter(|i| !used.get(*i).copied().unwrap_or(true)).collect();
    grids.extend(spaced(&words, &rest));
    grids.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]).then(a.rect[0].total_cmp(&b.rect[0])));
    let partly_read = lines.too_many || !complete || grids.len() > MAX_TABLES;
    grids.truncate(MAX_TABLES);
    PageTables { tables: grids.into_iter().map(|g| table(page, turn, g)).collect(), partly_read }
}

/// Everything in `area` of `page` as one table; `None` when there is no text in it.
pub fn take(page: usize, input: &PageInput, area: [f64; 4]) -> Option<Table> {
    let turn = Turn::of(&input.glyphs);
    let area = turn.into_frame(&area);
    let lines = rules(input, turn);
    let words = words(input, turn, &lines.vertical);
    let index = Index::new(&words);
    let at = index.within(&words, &area);
    if at.is_empty() || at.len() > MAX_WORDS {
        return None;
    }
    let clip = |r: &Rule, level: usize, along: usize| -> Option<Rule> {
        let inside = area[level] - RULE_TOL <= r.at && r.at <= area[level + 2] + RULE_TOL;
        let (from, to) = (r.from.max(area[along]), r.to.min(area[along + 2]));
        (inside && to - from > RULE_TOL).then_some(Rule { at: r.at, from, to })
    };
    let horizontal: Vec<Rule> = lines.horizontal.iter().filter_map(|r| clip(r, 1, 0)).collect();
    let vertical: Vec<Rule> = lines.vertical.iter().filter_map(|r| clip(r, 0, 1)).collect();
    let text = bounds(&words, &at)?;
    let (frames, _) = frames(&horizontal, &vertical, &words, &index);
    let frame = frames
        .iter()
        .map(|f| (at.iter().filter(|&&i| words.get(i).is_some_and(|w| holds(&f.rect, centre(&w.rect)))).count(), f))
        .max_by_key(|(n, _)| *n)
        .filter(|(n, _)| n * 2 >= at.len())
        .and_then(|(_, f)| Frame::ruled(&f.horizontal, &f.vertical, join(&f.rect, &text)))
        .unwrap_or_else(|| Frame::open(text));
    Some(table(page, turn, build(&words, &at, &frame)))
}

fn table(page: usize, turn: Turn, grid: Grid) -> Table {
    Table { page, rect: turn.onto_page(&grid.rect), headings: headings(&grid.rows), columns: grid.columns, rows: grid.rows }
}

/// Whether `row` holds a figure that is not a year (`2024` can head a column).
fn has_figure(row: &[String]) -> bool {
    row.iter().any(|t| value::is_figure(t) && !value::is_year(t))
}

/// How many of the first rows are headings: those above the first row with a figure, but not a
/// sub-heading of the rows under it.
fn headings(rows: &[Vec<String>]) -> usize {
    const MOST: usize = 4;
    let above = match rows.iter().position(|r| has_figure(r)) {
        Some(n) => n.min(MOST),
        None => usize::from(rows.len() > 1),
    };
    let sub_heading = |r: &&Vec<String>| r.iter().skip(1).all(String::is_empty);
    let above = rows.get(..above).unwrap_or_default();
    let under = above.iter().rev().take_while(sub_heading).count();
    // A lone title is the only heading there is.
    if under < above.len() { above.len() - under } else { above.len() }
}

fn filled(grid: &Grid) -> usize {
    grid.rows.iter().flatten().filter(|t| !t.is_empty()).count()
}

fn bounds(words: &[Word], at: &[usize]) -> Option<Rect> {
    at.iter().filter_map(|&i| words.get(i)).map(|w| w.rect).reduce(|a, b| join(&a, &b))
}

/// Words by height on the page, to find those in an area without a look at all of them.
struct Index(Vec<(f64, usize)>);

impl Index {
    fn new(words: &[Word]) -> Index {
        let mut at: Vec<(f64, usize)> = words.iter().enumerate().map(|(i, w)| (centre(&w.rect)[1], i)).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        Index(at)
    }

    /// The words whose middle is in `area`, in their own order.
    fn within(&self, words: &[Word], area: &Rect) -> Vec<usize> {
        let from = self.0.partition_point(|(y, _)| *y < area[1]);
        let mut at: Vec<usize> = self
            .0
            .iter()
            .skip(from)
            .take_while(|(y, _)| *y <= area[3])
            .filter(|(_, i)| words.get(*i).is_some_and(|w| holds(area, centre(&w.rect))))
            .map(|(_, i)| *i)
            .collect();
        at.sort_unstable();
        at
    }
}

/// Ruled lines that belong together.
struct Lines {
    horizontal: Vec<Rule>,
    vertical: Vec<Rule>,
    rect: Rect,
}

/// The groups of lines that meet, and of level lines set one over another with text between, as
/// many financial tables have. The flag is false when a limit left some out.
fn frames(horizontal: &[Rule], vertical: &[Rule], words: &[Word], index: &Index) -> (Vec<Lines>, bool) {
    let mut of: Vec<usize> = (0..horizontal.len() + vertical.len()).collect();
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
    let mut order: Vec<usize> = (0..vertical.len()).collect();
    let at = |k: usize| vertical.get(k).map_or(0.0, |r| r.at);
    order.sort_by(|&a, &b| at(a).total_cmp(&at(b)));
    let mut left = MAX_CROSSINGS;
    let mut met = vec![false; horizontal.len()];
    for (i, h) in horizontal.iter().enumerate() {
        let from = order.partition_point(|&k| at(k) < h.from - RULE_TOL);
        for &k in order.iter().skip(from).take_while(|&&k| at(k) <= h.to + RULE_TOL) {
            left = left.saturating_sub(1);
            if left == 0 {
                break;
            }
            if vertical.get(k).is_some_and(|v| v.from - RULE_TOL <= h.at && h.at <= v.to + RULE_TOL) {
                let (a, b) = (root(&mut of, i), root(&mut of, horizontal.len() + k));
                if let Some(slot) = of.get_mut(a.max(b)) {
                    *slot = a.min(b);
                }
                if let Some(m) = met.get_mut(i) {
                    *m = true;
                }
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Lines> = std::collections::BTreeMap::new();
    let mut add = |of: &mut [usize], i: usize, r: &Rule, level: bool| {
        let rect = if level { [r.from, r.at, r.to, r.at] } else { [r.at, r.from, r.at, r.to] };
        let g = groups.entry(root(of, i)).or_insert_with(|| Lines { horizontal: Vec::new(), vertical: Vec::new(), rect });
        g.rect = join(&g.rect, &rect);
        if level { g.horizontal.push(*r) } else { g.vertical.push(*r) }
    };
    for (i, r) in horizontal.iter().enumerate().filter(|(i, _)| met.get(*i).copied().unwrap_or(false)) {
        add(&mut of, i, r, true);
    }
    for (k, r) in vertical.iter().enumerate() {
        add(&mut of, horizontal.len() + k, r, false);
    }
    let mut out: Vec<Lines> = groups.into_values().filter(|g| !g.horizontal.is_empty() && !g.vertical.is_empty()).collect();
    let loose: Vec<Rule> = horizontal.iter().zip(&met).filter(|(_, m)| !**m).map(|(r, _)| *r).collect();
    out.extend(level_groups(&loose, words, index));
    out.retain(|g| g.rect[3] - g.rect[1] > 2.0 * RULE_TOL && g.rect[2] - g.rect[0] > 2.0 * RULE_TOL);
    let complete = left > 0 && out.len() <= MAX_FRAMES;
    let size = |g: &Lines| (g.rect[2] - g.rect[0]) * (g.rect[3] - g.rect[1]);
    out.sort_by(|a, b| size(b).total_cmp(&size(a)));
    out.truncate(MAX_FRAMES);
    (out, complete)
}

/// Three or more level lines of one length, one over another, with rows of text between.
fn level_groups(lines: &[Rule], words: &[Word], index: &Index) -> Vec<Lines> {
    const SAME_END: f64 = 5.0;
    let mut out = Vec::new();
    let mut lines = lines.to_vec();
    // Lines of one place side by side, each group from the top down.
    lines.sort_by(|a, b| {
        let place = |r: &Rule| ((r.from / (2.0 * SAME_END)).round(), (r.to / (2.0 * SAME_END)).round());
        let (p, q) = (place(a), place(b));
        p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)).then(a.at.total_cmp(&b.at))
    });
    let mut group: Vec<Rule> = Vec::new();
    let mut close = |group: &mut Vec<Rule>| {
        let lines = std::mem::take(group);
        if let (Some(first), Some(last)) = (lines.first(), lines.last())
            && lines.len() >= 3
        {
            let from = lines.iter().map(|r| r.from).fold(f64::INFINITY, f64::min);
            let to = lines.iter().map(|r| r.to).fold(f64::NEG_INFINITY, f64::max);
            let rect = [from, first.at, to, last.at];
            out.push(Lines { horizontal: lines, vertical: Vec::new(), rect });
        }
    };
    for r in lines {
        let goes_on = group.last().is_some_and(|p| {
            if (p.from - r.from).abs() > SAME_END || (p.to - r.to).abs() > SAME_END || r.at < p.at {
                return false;
            }
            let at = index.within(words, &[p.from, p.at, p.to, r.at]);
            if at.is_empty() {
                return r.at - p.at <= 14.0;
            }
            let lines = text_lines(words, &at);
            let split = lines.iter().filter(|l| chunks(words, &l.words, |_, _| false).len() > 1).count();
            // A band may hold just a sub-heading.
            lines.len() <= 2 || split * 2 >= lines.len()
        });
        if !goes_on {
            close(&mut group);
        }
        group.push(r);
    }
    close(&mut group);
    out
}

/// Whether the cells ruled lines make hold a table, not a single box or a page border.
fn is_ruled_table(grid: &Grid) -> bool {
    let several = grid.rows.iter().any(|r| r.iter().filter(|t| !t.is_empty()).nth(1).is_some());
    grid.rows.len() >= 2 && grid.columns.len() >= 2 && filled(grid) >= 3 && several
}

/// A list's marker: `1.`, `(a)`, `2.3.1`, a bullet.
fn is_marker(text: &str) -> bool {
    let t = text.trim();
    if matches!(t, "•" | "·" | "▪" | "●" | "○" | "◦" | "-" | "–" | "—" | "*" | "\u{f0b7}") {
        return true;
    }
    let inner = t.trim_start_matches('(').trim_end_matches([')', '.']);
    let clause = inner.contains('.') && inner.split('.').all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    clause || (inner.len() < t.len() && (1..=4).contains(&inner.len()) && inner.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Whether text lined up by white space reads as a table and not as columns of prose, a list or
/// a letter's address lines. `least` is how many rows a table of two columns needs.
fn is_spaced_table(grid: &Grid, least: usize) -> bool {
    let columns = grid.columns.len();
    let rows = grid.rows.len();
    if columns < 2 || rows < 2 || (columns == 2 && rows < least) {
        return false;
    }
    let several = grid.rows.iter().filter(|r| r.iter().filter(|t| !t.is_empty()).nth(1).is_some()).count();
    if several < 2 || several * 2 < rows {
        return false;
    }
    let texts = |c: usize| grid.rows.iter().filter_map(move |r| r.get(c)).filter(|t| !t.is_empty());
    let figures = (1..columns).any(|c| {
        let n = texts(c).filter(|t| value::is_figure(t)).count();
        n >= 1 && n * 2 >= texts(c).count().saturating_sub(1)
    });
    if figures {
        return true;
    }
    let markers = texts(0).filter(|t| is_marker(t) || value::is_figure(t)).count() * 5 >= texts(0).count() * 4;
    if markers && columns == 2 {
        return false;
    }
    let words: usize = grid.rows.iter().flatten().map(|t| t.split_whitespace().count()).sum();
    let most = if columns == 2 { 3.0 } else { 4.0 };
    words as f64 <= most * filled(grid) as f64
}

/// A ruled table with the lines of text just outside it that fill its columns: headings above
/// the first line, totals under the last.
fn with_lines_beside(words: &[Word], index: &Index, lines: &Lines, at: Vec<usize>, grid: Grid) -> (Vec<usize>, Grid) {
    let h = typical_height(words, &at);
    let mut best = (at, grid);
    let mut area = lines.rect;
    for above in [true, false, true, false] {
        let near =
            if above { [area[0] - h, area[1] - 2.2 * h, area[2] + h, area[1]] } else { [area[0] - h, area[3], area[2] + h, area[3] + 2.2 * h] };
        let outside = index.within(words, &near);
        let text = text_lines(words, &outside);
        let Some(line) = (if above { text.last() } else { text.first() }) else { continue };
        // The whole text line, so that one that runs on past the table is seen to.
        let whole = index.within(words, &[f64::NEG_INFINITY, line.rect[1], f64::INFINITY, line.rect[3]]);
        let gap = if above { area[1] - line.rect[3] } else { line.rect[1] - area[3] };
        let pieces = chunks(words, &line.words, |_, _| false);
        let apart = whole
            .iter()
            .filter(|i| !line.words.contains(i))
            .filter_map(|&i| words.get(i))
            .all(|w| w.rect[2] < area[0] - 3.0 * h || w.rect[0] > area[2] + 3.0 * h);
        if gap > h || pieces.len() < 2 || pieces.len() > best.1.columns.len() || !apart {
            continue;
        }
        let wider = join(&area, &line.rect);
        let Some(frame) = Frame::ruled(&lines.horizontal, &lines.vertical, wider) else { continue };
        let mut at = best.0.clone();
        at.extend(line.words.iter().filter(|i| !best.0.contains(i)));
        at.sort_unstable();
        let grid = build(words, &at, &frame);
        let first = if above { grid.rows.first() } else { grid.rows.last() };
        let one_each = first.is_some_and(|r| r.iter().filter(|t| !t.is_empty()).count() == pieces.len());
        if grid.columns.len() == best.1.columns.len() && grid.rows.len() == best.1.rows.len() + 1 && one_each {
            best = (at, grid);
            area = wider;
        }
    }
    best
}

/// The tables lined up by white space among the words `at`.
fn spaced(words: &[Word], at: &[usize]) -> Vec<Grid> {
    let lines = text_lines(words, at);
    let h = typical_height(words, at);
    let split: Vec<bool> = lines.iter().map(|l| chunks(words, &l.words, |_, _| false).len() > 1).collect();
    let is_split = |i: usize| split.get(i).copied().unwrap_or(false);
    let gap = |i: usize| lines.get(i).zip(lines.get(i + 1)).map_or(f64::INFINITY, |(a, b)| b.rect[1] - a.rect[3]);
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !is_split(i) {
            i += 1;
            continue;
        }
        // Lines close to one another, with at most a few single texts among the split ones.
        let (mut last, mut j) = (i, i);
        while j + 1 < lines.len() && gap(j) <= 2.0 * h && j + 1 - last <= 4 {
            j += 1;
            if is_split(j) {
                last = j;
            }
        }
        let from = out.last().map_or(0, |(_, end): &(Grid, usize)| *end);
        look(words, &lines, i..last + 1, from, 0, &mut out);
        i = last + 1;
    }
    out.into_iter().map(|(g, _)| g).collect()
}

/// Adds the table that the text lines `run` make, or those its parts make when a wider gap
/// parts them. Lines before `from` are taken. Each table comes with the line after its last.
fn look(words: &[Word], lines: &[Line], run: std::ops::Range<usize>, from: usize, depth: usize, out: &mut Vec<(Grid, usize)>) {
    let read = |run: &std::ops::Range<usize>| -> Option<Grid> {
        let at: Vec<usize> = lines.get(run.clone())?.iter().flat_map(|l| l.words.iter().copied()).collect();
        Some(build(words, &at, &Frame::open(bounds(words, &at)?)))
    };
    let Some(grid) = read(&run) else { return };
    if is_spaced_table(&grid, 3) {
        let (mut run, mut grid) = (run, grid);
        // A single text just under it that carries on a cell, and one just above that carries
        // on into a cell or stands over columns, are part of it. So is a total with no name.
        let single = |i: usize, beside: usize| {
            let (l, b) = (lines.get(i)?, lines.get(beside)?);
            let gap = if i < beside { b.rect[1] - l.rect[3] } else { l.rect[1] - b.rect[3] };
            (gap <= 1.5 * (l.rect[3] - l.rect[1]) && l.rect[0] >= grid_left(b, l) && chunks(words, &l.words, |_, _| false).len() == 1)
                .then_some(l.rect)
        };
        let over =
            |grid: &Grid, r: &Rect| grid.columns.first().is_some_and(|c| r[0] > c[1]) && grid.columns.last().is_some_and(|c| r[2] <= c[1] + 2.0);
        while run.end < lines.len() {
            let Some(rect) = single(run.end, run.end - 1) else { break };
            let longer = run.start..run.end + 1;
            match read(&longer).filter(|g| g.columns.len() == grid.columns.len() && (over(&grid, &rect) || g.rows.len() == grid.rows.len())) {
                Some(g) => (run, grid) = (longer, g),
                None => break,
            }
        }
        while run.start > from {
            let Some(rect) = single(run.start - 1, run.start) else { break };
            let longer = run.start - 1..run.end;
            match read(&longer).filter(|g| g.columns.len() == grid.columns.len() && (over(&grid, &rect) || g.rows.len() == grid.rows.len())) {
                Some(g) => (run, grid) = (longer, g),
                None => break,
            }
        }
        out.push((grid, run.end));
        return;
    }
    // The widest gap between two lines, when it stands out.
    let gaps: Vec<(usize, f64)> =
        (run.start..run.end.saturating_sub(1)).filter_map(|i| Some((i + 1, lines.get(i + 1)?.rect[1] - lines.get(i)?.rect[3]))).collect();
    let mut sorted: Vec<f64> = gaps.iter().map(|g| g.1).collect();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let Some(&(k, widest)) = gaps.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return };
    let height = lines.get(run.start).map_or(10.0, |l| l.rect[3] - l.rect[1]);
    if depth < 12 && widest > usual + 0.3 * height {
        look(words, lines, run.start..k, from, depth + 1, out);
        let from = out.last().map_or(from, |(_, end)| from.max(*end));
        look(words, lines, k.max(from)..run.end.max(from), from, depth + 1, out);
    }
}

/// The left end a line may have to belong with the table line beside it.
fn grid_left(beside: &Line, line: &Line) -> f64 {
    beside.rect[0] - 0.5 * (line.rect[3] - line.rect[1])
}
