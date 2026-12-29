//! Finds the tables on a page and reads them into rows and columns, for Export to Excel.
//!
//! A page is its letters and its straight lines ([`PageInput`]). [`find`] gives the tables that
//! are there, ruled or lined up by white space; [`take`] reads one area the person marked,
//! whatever is in it. Either way every word in a table's area is in exactly one of its cells.
//! [`joined`] puts together tables that carry on over pages, and [`sheets`] turns tables into
//! worksheets.

mod aligned;
mod bands;
mod columns;
mod grid;
mod parted;
#[cfg(test)]
mod parting_tests;
mod plain;
mod sheets;
mod spacing;
mod value;
mod words;

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;

pub use sheets::{Dates, Joined, joined, joins_unsurely, may_be_two, sheets, sheets_with};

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
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// 0-based.
    pub page: usize,
    /// Where it is, in the space of [`Glyph::rect`].
    pub rect: [f64; 4],
    /// Where each column's text starts and ends, along the text.
    pub columns: Vec<[f64; 2]>,
    /// Where its columns part, for [`take_at`]: on the page, across it or, when `sideways`, down it.
    pub parts: Vec<f64>,
    /// The text runs up or down the page.
    pub sideways: bool,
    /// Each row has a text for every column, empty where the cell is.
    pub rows: Vec<Vec<String>>,
    /// How many of the first rows are headings.
    pub headings: usize,
    /// The lines of text above it on the page, nearest first: its title and the page's heading.
    pub above: Vec<String>,
    /// The lines of text under it on the page, nearest first, and how many letter heights down
    /// each is.
    pub below: Vec<(f64, String)>,
    /// Lines with figures close above or below it that are in no table.
    pub left_out: usize,
    /// The cells, by row and column, where a figure stands apart from a text beside it: it may
    /// be another column's.
    pub apart: Vec<[usize; 2]>,
    /// The table over it on the page has the same width or columns and this one no headings of
    /// its own, so the two may be one table; or its first row may not be the rest of the last
    /// one on the page before, which it joins: see [`joins_unsurely`].
    pub in_pieces: bool,
    /// Lines of words close to it that are in no table, though they look like its own: headings
    /// over its columns where it has none, or the rest of its last row.
    pub words_left_out: usize,
    /// Its headings stand again among its rows, or it goes on the table of the page before though
    /// something says that one is over: it may be two tables. See [`may_be_two`].
    pub headings_again: bool,
}

impl Table {
    /// How many cells hold two or more figures: columns or rows that could not be told apart.
    pub fn crowded(&self) -> usize {
        self.rows.iter().flatten().filter(|t| value::is_crowded(t)).count()
    }

    /// How many cells hold a figure that stays text for a raised mark (`125¹`), a word (`£50 pa`)
    /// or a name beside it, so that it is in no sum. In the first column, where a name can have a
    /// figure (`Fees at 5%`), only one that stands apart from it counts.
    pub fn marked(&self) -> usize {
        let apart: std::collections::HashSet<[usize; 2]> = self.apart.iter().copied().collect();
        let body = self.rows.iter().enumerate().skip(self.headings).flat_map(|(r, row)| row.iter().enumerate().map(move |(c, t)| (r, c, t)));
        body.filter(|(r, c, t)| {
            let stays = value::is_marked(t) || value::is_worded(t);
            (*c > 0 && stays) || (apart.contains(&[*r, *c]) && !value::is_crowded(t))
        })
        .count()
    }
}

/// Whether `text` holds figures that go in the workbook as text: with a mark or a word, or more
/// than one.
pub fn stays_text(text: &str) -> bool {
    value::is_crowded(text) || value::is_marked(text) || value::is_worded(text)
}

/// The tables of a page, top to bottom.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTables {
    /// 0-based.
    pub page: usize,
    pub tables: Vec<Table>,
    /// The page has too many words or lines (a dense drawing) for all of them to be looked at,
    /// so a table may have been missed.
    pub partly_read: bool,
    /// The lines with figures in no table, above all the tables: see [`rest_of`].
    pub top: Vec<LooseLine>,
    /// It has no table, and one column of figures: after a page with a table, it can be the
    /// column that had no room there.
    pub lone_column: bool,
}

/// A line of text in no table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LooseLine {
    /// On the page.
    pub rect: [f64; 4],
    /// Its pieces and where they are, along the text.
    pieces: Vec<([f64; 4], String)>,
}

/// More words than this and the page is not looked at.
const MAX_WORDS: usize = 100_000;
/// The most boxes of ruled lines looked at on one page.
const MAX_FRAMES: usize = 2_000;
/// The most words and ruled cells read over all the boxes of one page, which can be nested.
const MAX_WORK: usize = 1_000_000;
/// The most places columns can be parted at by hand.
const MAX_PARTS: usize = 1_000;
/// The most tables one page gives.
const MAX_TABLES: usize = 500;
/// The most tests of whether two lines meet.
const MAX_CROSSINGS: usize = 40_000_000;

/// The tables on `page`.
pub fn find(page: usize, input: &PageInput) -> PageTables {
    let turn = Turn::of(&input.glyphs);
    let lines = rules(input, turn);
    let words = words(input, turn, &lines.vertical, &[]);
    if words.len() > MAX_WORDS {
        return PageTables { page, partly_read: true, ..PageTables::default() };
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
        claim(&mut used, &at);
        grids.extend(parted::at_headings(grid));
    }

    let rest: Vec<usize> = (0..words.len()).filter(|i| !used.get(*i).copied().unwrap_or(true)).collect();
    for (at, grid) in spaced(&words, &rest) {
        claim(&mut used, &at);
        grids.extend(parted::at_headings(grid));
    }
    grids.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]).then(a.rect[0].total_cmp(&b.rect[0])));
    let partly_read = lines.too_many || !complete || grids.len() > MAX_TABLES;
    grids.truncate(MAX_TABLES);
    let rest: Vec<usize> = (0..words.len()).filter(|i| !used.get(*i).copied().unwrap_or(true)).collect();
    let rest = text_lines(&words, &rest);
    let mut tables: Vec<Table> = grids.into_iter().map(|g| table(page, turn, g)).collect();
    let lone_column = tables.is_empty() && is_lone_column(&words, &rest);
    let top = beside_tables(&words, &rest, turn, &mut tables);
    tell_pieces(turn, &mut tables);
    PageTables { page, tables, partly_read, top, lone_column }
}

/// Whether most of `lines`, all the text of a page, are single figures that line up.
fn is_lone_column(words: &[Word], lines: &[Line]) -> bool {
    const LEAST: usize = 3;
    let mut figures: Vec<Rect> = Vec::new();
    for l in lines {
        if let [c] = chunks(words, &l.words, |_, _| false).as_slice()
            && value::is_figure(&c.text)
        {
            figures.push(c.rect);
        }
    }
    let Some(h) = figures.first().map(|r| r[3] - r[1]) else { return false };
    let places: [fn(&Rect) -> f64; 3] = [|r| r[0], |r| r[2], |r| centre(r)[0]];
    let lined_up = |of: fn(&Rect) -> f64| {
        let mut at: Vec<f64> = figures.iter().map(of).collect();
        at.sort_by(f64::total_cmp);
        let middle = at.get(at.len() / 2).copied().unwrap_or(0.0);
        at.iter().filter(|x| (**x - middle).abs() <= 0.3 * h).count()
    };
    places.into_iter().map(lined_up).max().is_some_and(|n| n >= LEAST && n * 5 >= lines.len() * 3)
}

/// Marks the words `at` as in a table.
fn claim(used: &mut [bool], at: &[usize]) {
    for i in at {
        if let Some(u) = used.get_mut(*i) {
            *u = true;
        }
    }
}

/// Tells each table that can be the rest of the one over it that it can.
fn tell_pieces(turn: Turn, tables: &mut [Table]) {
    const SAME_END: f64 = 5.0;
    let near = |a: f64, b: f64| (a - b).abs() <= SAME_END;
    let boxes: Vec<Rect> = tables.iter().map(|t| turn.into_frame(&t.rect)).collect();
    // The cells of its headings; none when its first row can as well be one of figures, with
    // nothing yet in their place.
    let headings = |t: &Table| -> Vec<String> {
        let rows = t.rows.get(..t.headings).unwrap_or_default();
        let several = rows.iter().any(|r| r.iter().filter(|t| !t.is_empty()).nth(1).is_some());
        let figures = rows.iter().any(|r| r.iter().skip(1).any(|t| bands::is_no_figure(t)));
        if several && !figures { rows.concat().into_iter().filter(|t| !t.is_empty()).collect() } else { Vec::new() }
    };
    let pieces: Vec<bool> = tables
        .iter()
        .zip(&boxes)
        .map(|(t, b)| {
            let over = tables.iter().zip(&boxes).filter(|(_, a)| a[3] <= b[1] + RULE_TOL && a[0] < b[2] && b[0] < a[2]);
            let Some((o, a)) = over.max_by(|(_, a), (_, b)| a[3].total_cmp(&b[3])) else { return false };
            let (own, known) = (headings(t), headings(o));
            let columns = o.columns.len() == t.columns.len() && sheets::same_places(o, t);
            let width = near(a[0], b[0]) && near(a[2], b[2]);
            // Headings unlike those over the same columns can be a row of words.
            (own.is_empty() && (width || columns)) || (columns && !known.is_empty() && !own.iter().any(|h| known.contains(h)))
        })
        .collect();
    for (t, piece) in tables.iter_mut().zip(pieces) {
        t.in_pieces = piece;
    }
}

/// Whether one of `over`, the lines above a table `rect`, has a text over each of most of its
/// `columns`, with nothing but lines of text close under one another from there to the table.
fn has_words_over(words: &[Word], over: &[Line], rect: &Rect, columns: &[[f64; 2]]) -> bool {
    /// How far apart the lines are at most, in letter heights.
    const CLOSE: f64 = 2.0;
    /// How many lines a row cut by the end of the page before can have between.
    const MOST: usize = 12;
    let mut top = rect[1];
    for l in over.iter().rev().filter(|l| l.rect[0] < rect[2] && rect[0] < l.rect[2]).take(MOST) {
        if top - l.rect[3] > CLOSE * (l.rect[3] - l.rect[1]) {
            return false;
        }
        top = l.rect[1];
        let pieces = chunks(words, &l.words, |_, _| false);
        let over = |c: &&[f64; 2]| pieces.iter().any(|p| p.rect[0] < c[1] && c[0] < p.rect[2] && !value::is_figure(&p.text));
        if pieces.len() > 1 && columns.iter().filter(over).count() * 2 > columns.len() {
            return true;
        }
    }
    false
}

/// How many of `under`, the lines from a table `rect` on, are set as close under it as the lines
/// of one text, each in one of its `columns` and from where that begins.
fn words_under(under: &[Line], rect: &Rect, columns: &[[f64; 2]]) -> usize {
    const CLOSE: f64 = 0.35;
    let mut foot = rect[3];
    let below = under.iter().filter(|l| l.rect[1] < rect[3] + 40.0 * (l.rect[3] - l.rect[1]) && centre(&l.rect)[1] > rect[3]);
    below
        .take_while(|l| {
            let h = l.rect[3] - l.rect[1];
            let own = columns.iter().any(|c| (c[0] - l.rect[0]).abs() <= 0.1 * h && l.rect[2] <= c[1] + h);
            let close = l.rect[1] - foot <= CLOSE * h;
            foot = l.rect[3];
            own && close
        })
        .count()
}

/// Tells each table the lines of text above it and how many lines with figures near it are in
/// no table. Gives the lines with figures above all the tables.
fn beside_tables(words: &[Word], rest: &[Line], turn: Turn, tables: &mut [Table]) -> Vec<LooseLine> {
    /// The most lines looked at for a title.
    const ABOVE: usize = 8;
    /// How far off a line can be and still look like the table's, in letter heights.
    const NEAR: f64 = 14.0;
    const MOST_AT_TOP: usize = 40;
    let boxes: Vec<Rect> = tables.iter().map(|t| turn.into_frame(&t.rect)).collect();
    let first = boxes.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let text = |l: &Line| l.words.iter().filter_map(|&i| words.get(i)).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    for (t, b) in tables.iter_mut().zip(&boxes) {
        let end = rest.partition_point(|l| centre(&l.rect)[1] < b[1]);
        t.above = rest.get(..end).unwrap_or_default().iter().rev().take(ABOVE).map(text).collect();
        let under = rest.get(end..).unwrap_or_default().iter().filter(|l| centre(&l.rect)[1] > b[3]);
        t.below = under.take(ABOVE).map(|l| ((l.rect[1] - b[3]) / (l.rect[3] - l.rect[1]).max(0.1), text(l))).collect();
        // A single text at the top can be the rest of a name, not a heading of the columns.
        let of_columns = |r: &&Vec<String>| has_figure(r) || r.iter().filter(|c| !c.is_empty()).nth(1).is_some();
        let first = t.rows.iter().find(of_columns).is_some_and(|r| has_figure(r));
        t.words_left_out = usize::from(first && has_words_over(words, rest.get(..end).unwrap_or_default(), b, &t.columns))
            + words_under(rest.get(end..).unwrap_or_default(), b, &t.columns);
    }
    let mut top = Vec::new();
    for l in rest {
        let pieces = chunks(words, &l.words, |_, _| false);
        let h = l.rect[3] - l.rect[1];
        // One figure alone, as a total with no name, counts when it lines up with a column.
        let lined_up = |t: &Table| match pieces.as_slice() {
            [p] => value::is_amount(&p.text) && fits(&[(&p.rect, p.text.as_str())], &t.columns, h).is_some(),
            _ => pieces.iter().any(|p| value::is_figure(&p.text)),
        };
        let from = |b: &Rect| (b[1] - l.rect[3]).max(l.rect[1] - b[3]);
        let held: Vec<bool> = tables.iter().map(lined_up).collect();
        let near =
            boxes.iter().enumerate().filter(|(i, b)| from(b) <= NEAR * h && l.rect[0] < b[2] && b[0] < l.rect[2] && held.get(*i) == Some(&true));
        if let Some(t) = near.min_by(|a, b| from(a.1).total_cmp(&from(b.1))).and_then(|(i, _)| tables.get_mut(i)) {
            t.left_out += 1;
        }
        if pieces.len() > 1 && pieces.iter().any(|p| value::is_figure(&p.text)) && l.rect[3] <= first && top.len() < MOST_AT_TOP {
            top.push(LooseLine { rect: turn.onto_page(&l.rect), pieces: pieces.into_iter().map(|p| (p.rect, p.text)).collect() });
        }
    }
    top
}

/// Everything in `area` of `page` as one table; `None` when there is no text in it.
pub fn take(page: usize, input: &PageInput, area: [f64; 4]) -> Option<Table> {
    taken(page, input, area, None)
}

/// As [`take`], with the columns parted where the person says and nowhere else: places on the
/// page as [`Table::parts`] gives them, in any order. Those outside `area` do nothing.
pub fn take_at(page: usize, input: &PageInput, area: [f64; 4], parts: &[f64]) -> Option<Table> {
    taken(page, input, area, Some(parts))
}

fn taken(page: usize, input: &PageInput, area: [f64; 4], parts: Option<&[f64]>) -> Option<Table> {
    let turn = Turn::of(&input.glyphs);
    let area = turn.into_frame(&area);
    let mut lines = rules(input, turn);
    let parts: Option<Vec<f64>> = parts.map(|p| p.iter().take(MAX_PARTS).filter(|x| x.is_finite()).map(|x| turn.along(*x)).collect());
    let words = words(input, turn, &lines.vertical, parts.as_deref().unwrap_or_default());
    let index = Index::new(&words);
    let at = index.within(&words, &area);
    if at.is_empty() || at.len() > MAX_WORDS {
        return None;
    }
    let text = bounds(&words, &at)?;
    if parts.is_some() {
        lines.vertical.clear();
    }
    let clip = |r: &Rule, level: usize, along: usize| -> Option<Rule> {
        let inside = area[level] - RULE_TOL <= r.at && r.at <= area[level + 2] + RULE_TOL;
        let (from, to) = (r.from.max(area[along]), r.to.min(area[along + 2]));
        (inside && to - from > RULE_TOL).then_some(Rule { at: r.at, from, to })
    };
    let horizontal: Vec<Rule> = lines.horizontal.iter().filter_map(|r| clip(r, 1, 0)).collect();
    let vertical: Vec<Rule> = lines.vertical.iter().filter_map(|r| clip(r, 0, 1)).collect();
    if let Some(parts) = parts {
        // The lines across that go most of the way still part the rows.
        let wide = text[2] - text[0];
        let across: Vec<Rule> = horizontal.into_iter().filter(|r| r.to.min(text[2]) - r.from.max(text[0]) >= 0.8 * wide).collect();
        let frame = if across.len() > 2 { Frame::ruled(&across, &[], text) } else { None };
        let frame = frame.unwrap_or_else(|| Frame::open(text)).parted_at(&parts);
        return Some(table(page, turn, build(&words, &at, &frame)));
    }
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

/// The words in `area`, at most `most`, with their boxes on the page.
pub fn words_in(input: &PageInput, area: [f64; 4], most: usize) -> Vec<([f64; 4], String)> {
    let turn = Turn::of(&input.glyphs);
    let words = words(input, turn, &rules(input, turn).vertical, &[]);
    words.into_iter().map(|w| (turn.onto_page(&w.rect), w.text)).filter(|(r, _)| holds(&area, centre(r))).take(most).collect()
}

/// The lines at the top of `next` that carry on `last`, the last table of the page before, as a
/// table of the same columns: a total alone on the last page. `None` when the first line with
/// figures there does not line up with the columns.
pub fn rest_of(last: &Table, next: &PageTables) -> Option<Table> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut rect: Option<Rect> = None;
    if next.page != last.page + 1 {
        return None;
    }
    for l in &next.top {
        let h = l.pieces.iter().map(|(r, _)| r[3] - r[1]).fold(0.0, f64::max);
        let pieces: Vec<(&Rect, &str)> = l.pieces.iter().map(|(r, t)| (r, t.as_str())).collect();
        let Some(at) = fits(&pieces, &last.columns, h) else { break };
        let mut row = vec![String::new(); last.columns.len()];
        for (c, (_, t)) in at.into_iter().zip(&l.pieces) {
            if let Some(cell) = row.get_mut(c) {
                cell.clone_from(t);
            }
        }
        rows.push(row);
        rect = Some(rect.map_or(l.rect, |r| join(&r, &l.rect)));
    }
    let rect = rect?;
    Some(Table {
        page: next.page,
        rect,
        columns: last.columns.clone(),
        parts: last.parts.clone(),
        sideways: last.sideways,
        above: last.above.clone(),
        rows,
        ..Table::default()
    })
}

/// The columns the pieces of a line with figures go in, one each, when every figure begins,
/// ends or is centred where the text of its column does and every other text is in a column.
fn fits(pieces: &[(&Rect, &str)], columns: &[[f64; 2]], h: f64) -> Option<Vec<usize>> {
    let near = |a: f64, b: f64| (a - b).abs() <= 0.6 * h;
    let mut out: Vec<usize> = Vec::new();
    let mut figures = false;
    for (r, text) in pieces {
        let figure = value::is_figure(text);
        figures |= figure;
        let shared = |c: &[f64; 2]| r[2].min(c[1]) - r[0].max(c[0]);
        let (i, c) = columns.iter().enumerate().max_by(|a, b| shared(a.1).total_cmp(&shared(b.1)))?;
        let lined_up = near(r[0], c[0]) || near(r[2], c[1]) || near(r[0] + r[2], c[0] + c[1]);
        let crosses =
            columns.get(i + 1).is_some_and(|n| r[2] > n[0] + h) || i.checked_sub(1).and_then(|k| columns.get(k)).is_some_and(|p| r[0] < p[1] - h);
        if shared(c) <= 0.0 || crosses || (figure && !lined_up) || out.last().is_some_and(|l| *l >= i) {
            return None;
        }
        out.push(i);
    }
    figures.then_some(out)
}

fn table(page: usize, turn: Turn, grid: Grid) -> Table {
    let parts = grid.columns.windows(2).filter_map(|w| w.first().zip(w.last())).map(|(a, b)| turn.along((a[1] + b[0]) / 2.0)).collect();
    Table {
        page,
        rect: turn.onto_page(&grid.rect),
        headings: headings(&grid.rows),
        headings_again: parted::has_headings_again(&grid.rows),
        columns: grid.columns,
        parts,
        sideways: turn.sideways(),
        rows: grid.rows,
        apart: grid.apart,
        ..Table::default()
    }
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
    // Under a row that names every column, one with a name of its own is not a heading: a
    // vacant unit's row has no figure in it.
    let named = |r: &Vec<String>| r.first().is_some_and(|t| !t.is_empty());
    let rows_above = rows.get(..above).unwrap_or_default();
    let full = rows_above.iter().position(|r| r.iter().all(|t| !t.is_empty()));
    let above = full.map_or(above, |f| f + 1 + rows_above.iter().skip(f + 1).take_while(|r| !named(r)).count());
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
    // The text over the first line, or under it when there is none.
    let heading = |group: &[Rule]| -> String {
        let Some(first) = group.first() else { return String::new() };
        let h = 14.0;
        let over = index.within(words, &[first.from, first.at - h, first.to, first.at]);
        let under = group.get(1).map(|n| index.within(words, &[first.from, first.at, first.to, n.at]));
        let at = if over.is_empty() { under.unwrap_or_default() } else { over };
        text_lines(words, &at)
            .last()
            .map(|l| l.words.iter().filter_map(|&i| words.get(i)).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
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
            lines.len() <= 2 || split * 2 >= lines.len() || bands::is_one_row(words, &lines, &heading(&group))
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

/// How far below its table a line that lines up with it can be, in letter heights: a total set
/// apart by a blank line or two.
const SET_APART: f64 = 8.0;

/// A ruled table with the lines of text just outside it that fill its columns: headings above
/// the first line, totals under the last.
fn with_lines_beside(words: &[Word], index: &Index, lines: &Lines, at: Vec<usize>, grid: Grid) -> (Vec<usize>, Grid) {
    const MOST_ABOVE: usize = 2;
    const MOST_BELOW: usize = 12;
    let h = typical_height(words, &at);
    let mut best = (at, grid);
    let mut area = lines.rect;
    // A line with a piece in several columns is a row; under one, with `rest`, a single text is
    // the rest of a cell of it.
    let mut longer = |above: bool, rest: bool| -> bool {
        let far = SET_APART * h + h;
        let near = if above { [area[0] - h, area[1] - far, area[2] + h, area[1]] } else { [area[0] - h, area[3], area[2] + h, area[3] + far] };
        let outside: Vec<usize> = index.within(words, &near).into_iter().filter(|i| !best.0.contains(i)).collect();
        let text = text_lines(words, &outside);
        let Some(line) = (if above { text.last() } else { text.first() }) else { return false };
        // The whole text line, so that one that runs on past the table is seen to.
        let whole = index.within(words, &[f64::NEG_INFINITY, line.rect[1], f64::INFINITY, line.rect[3]]);
        let gap = if above { area[1] - line.rect[3] } else { line.rect[1] - area[3] };
        let pieces = chunks(words, &line.words, |_, _| false);
        let apart = whole
            .iter()
            .filter(|i| !line.words.contains(i))
            .filter_map(|&i| words.get(i))
            .all(|w| w.rect[2] < area[0] - 3.0 * h || w.rect[0] > area[2] + 3.0 * h);
        let fitting = || fits(&pieces.iter().map(|p| (&p.rect, p.text.as_str())).collect::<Vec<_>>(), &best.1.columns, h).is_some();
        let near = if rest { gap <= 0.5 * h } else { gap <= h || (!above && gap <= SET_APART * h && fitting()) };
        if !near || (pieces.len() < 2) != rest || pieces.len() > best.1.columns.len() || !apart {
            return false;
        }
        let wider = join(&area, &line.rect);
        let Some(frame) = Frame::ruled(&lines.horizontal, &lines.vertical, wider) else { return false };
        let mut at = best.0.clone();
        at.extend(line.words.iter());
        at.sort_unstable();
        let grid = build(words, &at, &frame);
        let first = if above { grid.rows.first() } else { grid.rows.last() };
        let cells = first.map_or(0, |r| r.iter().filter(|t| !t.is_empty()).count());
        // Two headings with no more than a space between are one piece, and two cells.
        let one_each = cells == pieces.len() || (above && cells > pieces.len());
        let rows = best.1.rows.len() + usize::from(!rest);
        let good = grid.columns.len() == best.1.columns.len() && grid.rows.len() == rows && (one_each || rest);
        if good {
            best = (at, grid);
            area = wider;
        }
        good
    };
    let above = (0..MOST_ABOVE).take_while(|_| longer(true, false)).count();
    let below = (0..MOST_BELOW).take_while(|_| longer(false, false)).count();
    if below > 0 {
        let _ = (0..MOST_BELOW).take_while(|_| longer(false, true)).count();
    }
    with_headings_stacked(words, index, lines, best, above)
}

/// A ruled table whose first `above` rows are over its lines, with the lines of text set close
/// on one another there as one row of headings: a heading of three lines beside one of one.
fn with_headings_stacked(words: &[Word], index: &Index, lines: &Lines, (mut at, grid): (Vec<usize>, Grid), above: usize) -> (Vec<usize>, Grid) {
    const MOST: usize = 6;
    const CLOSE: f64 = 0.5;
    let h = typical_height(words, &at);
    let Some(own) = bounds(words, &at) else { return (at, grid) };
    if above == 0 || grid.rows.iter().take(above).any(|r| has_figure(r)) {
        return (at, grid);
    }
    let high = own[1].min(lines.rect[1]) - MOST as f64 * 1.5 * h;
    let over = index.within(words, &[own[0] - h, high, own[2] + h, lines.rect[1]]);
    let taken = at.iter().filter(|i| over.contains(i)).count();
    let mut heads: Vec<usize> = Vec::new();
    let mut top: Option<f64> = None;
    for l in text_lines(words, &over).iter().rev().take(MOST) {
        let pieces = chunks(words, &l.words, |_, _| false);
        // Each over one column, none a figure, and no title: a line of one piece is beside
        // others.
        let columns = |r: &Rect| grid.columns.iter().filter(|c| c[0] < r[2] && r[0] < c[1]).count();
        let far = top.is_some_and(|t| t - l.rect[3] > if pieces.len() > 1 { CLOSE * h } else { 0.0 });
        if far || pieces.iter().any(|p| value::is_figure(&p.text) || columns(&p.rect) != 1) {
            break;
        }
        heads.extend(&l.words);
        top = Some(top.map_or(l.rect[1], |t| t.min(l.rect[1])));
    }
    if heads.len() < taken || heads.is_empty() {
        return (at, grid);
    }
    let own_words = at.clone();
    at.extend(heads);
    at.sort_unstable();
    at.dedup();
    let area = bounds(words, &at).map_or(lines.rect, |b| join(&b, &lines.rect));
    let whole = Frame::ruled(&lines.horizontal, &lines.vertical, area).map(|f| build(words, &at, &f));
    // The rows under the headings are as they were; the headings are one row.
    let under = grid.rows.get(above..).unwrap_or_default();
    let same = |g: &Grid| g.columns.len() == grid.columns.len() && g.rows.len() > under.len() && g.rows.ends_with(under);
    let Some(mut whole) = whole.filter(same) else { return (own_words, grid) };
    let more = whole.rows.len() - under.len();
    let heads: Vec<Vec<String>> = whole.rows.drain(..more).collect();
    let one =
        (0..whole.columns.len()).map(|c| heads.iter().filter_map(|r| r.get(c)).filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" "));
    let one = one.collect();
    whole.rows.insert(0, one);
    let top = whole.ys.drain(..more.min(whole.ys.len())).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    whole.ys.splice(..0, top);
    whole.apart = whole.apart.iter().filter(|[r, _]| *r >= more).map(|[r, c]| [r + 1 - more, *c]).collect();
    (at, whole)
}

/// The tables lined up by white space among the words `at`, each with its words.
fn spaced(words: &[Word], at: &[usize]) -> Vec<(Vec<usize>, Grid)> {
    let lines = text_lines(words, at);
    let h = typical_height(words, at);
    let split: Vec<bool> = lines.iter().map(|l| chunks(words, &l.words, |_, _| false).len() > 1).collect();
    let is_split = |i: usize| split.get(i).copied().unwrap_or(false);
    let gap = |i: usize| lines.get(i).zip(lines.get(i + 1)).map_or(f64::INFINITY, |(a, b)| b.rect[1] - a.rect[3]);
    let mut out: Vec<Found> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if !is_split(i) {
            i += 1;
            continue;
        }
        // Lines close to one another, with at most a few single texts among the split ones.
        // One beside the text above it, not under it, is no more of them.
        let (mut last, mut j, mut single) = (i, i, 0);
        while j + 1 < lines.len() && gap(j) <= 2.0 * h && single < 4 {
            let under = gap(j) > -0.25 * h;
            j += 1;
            if is_split(j) {
                (last, single) = (j, 0);
            } else {
                single += usize::from(under);
            }
        }
        let from = out.last().map_or(0, |(_, r)| r.end);
        look(words, &lines, i..last + 1, from, 0, &mut out);
        i = last + 1;
    }
    let mut tables = Vec::new();
    let mut found = out.into_iter().peekable();
    let mut taken = 0;
    while let Some((mut grid, mut run)) = found.next() {
        // Headings set apart from the figures under them.
        if !grid.rows.iter().any(|r| has_figure(r))
            && let Some((below, r)) = found.peek()
            && r.start <= run.end + 1
            && (run.end - 1..r.start).all(|i| gap(i) <= SET_APART * h)
            && let Some(whole) = read(words, &lines, &(run.start..r.end))
            && whole.columns.len() == below.columns.len()
            && whole.rows.len() >= grid.rows.len() + below.rows.len()
        {
            (grid, run) = (whole, run.start..r.end);
            found.next();
        }
        (grid, run) = with_headings_above(words, &lines, &split, grid, run, taken);
        let (grid, run) = with_what_follows(words, &lines, &split, grid, run);
        taken = run.end;
        while found.next_if(|(_, r)| r.start < run.end).is_some() {}
        let at = words_of(&lines, &run);
        match side_by_side(words, &at, &grid) {
            Some(two) => tables.extend(two),
            None => tables.push((at, grid)),
        }
    }
    tables
}

/// A table and the text lines it is made of.
type Found = (Grid, std::ops::Range<usize>);

fn words_of(lines: &[Line], run: &std::ops::Range<usize>) -> Vec<usize> {
    lines.get(run.clone()).unwrap_or_default().iter().flat_map(|l| l.words.iter().copied()).collect()
}

fn read(words: &[Word], lines: &[Line], run: &std::ops::Range<usize>) -> Option<Grid> {
    let at = words_of(lines, run);
    Some(build(words, &at, &Frame::open(bounds(words, &at)?)))
}

/// `grid`, the text lines `run`, with the headings of its columns when they stand apart above it,
/// and the name of its first section between. Lines before `from` are taken.
fn with_headings_above(words: &[Word], lines: &[Line], split: &[bool], grid: Grid, run: std::ops::Range<usize>, from: usize) -> Found {
    const MOST: usize = 3;
    let headed = grid.rows.first().is_some_and(|r| !has_figure(r) && r.iter().filter(|t| !t.is_empty()).count() > 1);
    let clear = |i: usize| {
        let (Some(l), Some(below)) = (lines.get(i), lines.get(i + 1)) else { return f64::INFINITY };
        (below.rect[1] - l.rect[3]) / (l.rect[3] - l.rect[1]).max(0.1)
    };
    // The line of headings nearest above, past one single text at most.
    let last = (from..run.start).rev().take(2).find(|i| split.get(*i).copied().unwrap_or(false));
    let Some(last) = last.filter(|l| !headed && (*l..run.start).all(|i| clear(i) <= SET_APART)) else { return (grid, run) };
    let plain = |i: &usize| {
        split.get(*i).copied().unwrap_or(false)
            && lines
                .get(*i)
                .is_some_and(|l| !chunks(words, &l.words, |_, _| false).iter().any(|c| value::is_figure(&c.text) && !value::is_year(&c.text)))
    };
    let first = (from..=last).rev().take(MOST).take_while(|i| plain(i) && (*i == last || clear(*i) <= 1.5)).last();
    let Some(longer) = first.map(|f| f..run.end) else { return (grid, run) };
    match read(words, lines, &longer).filter(|g| g.columns.len() == grid.columns.len() && g.rows.len() > grid.rows.len()) {
        Some(g) => (g, longer),
        None => (grid, run),
    }
}

/// `grid`, the text lines `run`, with the lines after it that go on in the same columns past a
/// blank line or two: a total, or a section under a heading of its own.
fn with_what_follows(words: &[Word], lines: &[Line], split: &[bool], grid: Grid, run: std::ops::Range<usize>) -> Found {
    /// Lines of one text there can be before the next line with figures.
    const SINGLE: usize = 3;
    let mut end = run.end;
    let left = grid.columns.first().map_or(0.0, |c| c[0]);
    loop {
        let mut k = end;
        // Section headings, set over the names.
        let goes_on = loop {
            let (Some(l), Some(above)) = (lines.get(k), k.checked_sub(1).and_then(|p| lines.get(p))) else { break false };
            let h = l.rect[3] - l.rect[1];
            if l.rect[1] - above.rect[3] > SET_APART * h || k - end > SINGLE {
                break false;
            }
            if split.get(k).copied().unwrap_or(false) {
                let pieces = chunks(words, &l.words, |_, _| false);
                break fits(&pieces.iter().map(|p| (&p.rect, p.text.as_str())).collect::<Vec<_>>(), &grid.columns, h).is_some();
            }
            let over_names = (l.rect[0] - left).abs() <= 2.5 * h && grid.columns.get(1).is_some_and(|c| l.rect[2] <= c[1]);
            if !over_names {
                break false;
            }
            k += 1;
        };
        if !goes_on {
            break;
        }
        end = k + 1;
    }
    if end > run.end {
        let longer = run.start..end;
        if let Some(g) = read(words, lines, &longer).filter(|g| g.columns.len() == grid.columns.len() && g.rows.len() > grid.rows.len()) {
            return with_single_below(words, lines, g, longer);
        }
    }
    (grid, run)
}

/// `grid`, whose words are `at`, as the two tables it is when a gutter far wider than the others
/// parts it, each side has names and figures of its own, and one side has rows the other has not.
fn side_by_side(words: &[Word], at: &[usize], grid: &Grid) -> Option<[(Vec<usize>, Grid); 2]> {
    const WIDE: f64 = 8.0;
    const WIDER: f64 = 2.5;
    let h = typical_height(words, at);
    let mut gaps: Vec<(f64, f64)> =
        grid.columns.windows(2).filter_map(|w| w.first().zip(w.last())).map(|(a, b)| (b[0] - a[1], (a[1] + b[0]) / 2.0)).collect();
    let k = gaps.iter().enumerate().max_by(|a, b| a.1.0.total_cmp(&b.1.0))?.0;
    let (widest, middle) = gaps.swap_remove(k);
    if k == 0 || k + 3 > grid.columns.len() || widest < WIDE * h || gaps.iter().any(|g| g.0 * WIDER > widest) {
        return None;
    }
    let (left, right): (Vec<usize>, Vec<usize>) = at.iter().partition(|&&i| words.get(i).is_some_and(|w| centre(&w.rect)[0] < middle));
    let side = |at: Vec<usize>| -> Option<(Vec<usize>, Grid)> {
        let g = build(words, &at, &Frame::open(bounds(words, &at)?));
        // Names first: text, or whole numbers as years and unit numbers are.
        let body = || g.rows.iter().skip(1).filter_map(|r| r.first()).filter(|t| !t.is_empty());
        let named = body().count() > 1 && body().all(|t| !value::is_amount(t));
        let own = g.rows.iter().skip(1).any(|r| r.iter().skip(1).any(|t| value::is_figure(t)));
        (named && own && is_spaced_table(&g, 3)).then_some((at, g))
    };
    let (a, b) = (side(left)?, side(right)?);
    (a.1.rows.len() != b.1.rows.len()).then_some([a, b])
}

/// The box of line `i` when it is a single text close to line `beside` of the table `grid` and
/// not further left.
fn single_beside(words: &[Word], lines: &[Line], i: usize, beside: usize, grid: &Grid) -> Option<Rect> {
    let (l, b) = (lines.get(i)?, lines.get(beside)?);
    let gap = if i < beside { b.rect[1] - l.rect[3] } else { l.rect[1] - b.rect[3] };
    let close = gap <= 1.5 * (l.rect[3] - l.rect[1]) && l.rect[0] >= grid_left(b, l, grid);
    (close && chunks(words, &l.words, |_, _| false).len() == 1).then_some(l.rect)
}

/// Whether a text is over or under columns after the first.
fn stands_over(grid: &Grid, r: &Rect) -> bool {
    grid.columns.first().is_some_and(|c| r[0] > c[1]) && grid.columns.last().is_some_and(|c| r[2] <= c[1] + 2.0)
}

/// `grid`, the lines `run`, with the single texts just under it that carry on a cell, or that
/// are a total with no name.
fn with_single_below(words: &[Word], lines: &[Line], mut grid: Grid, mut run: std::ops::Range<usize>) -> Found {
    while run.end < lines.len() {
        let Some(rect) = single_beside(words, lines, run.end, run.end - 1, &grid) else { break };
        let longer = run.start..run.end + 1;
        let next = read(words, lines, &longer)
            .filter(|g| g.columns.len() == grid.columns.len() && (stands_over(&grid, &rect) || g.rows.len() == grid.rows.len()));
        match next {
            Some(g) => (run, grid) = (longer, g),
            None => break,
        }
    }
    (grid, run)
}

/// Adds the table that the text lines `run` make, or those its parts make when a wider gap
/// parts them. Lines before `from` are taken.
fn look(words: &[Word], lines: &[Line], run: std::ops::Range<usize>, from: usize, depth: usize, out: &mut Vec<Found>) {
    let read = |run: &std::ops::Range<usize>| read(words, lines, run);
    let Some(grid) = read(&run) else { return };
    if is_spaced_table(&grid, 3) {
        let (mut run, mut grid) = (run, grid);
        (grid, run) = with_single_below(words, lines, grid, run);
        // So is a single text just above that carries on into a cell or stands over columns.
        while run.start > from {
            let Some(rect) = single_beside(words, lines, run.start - 1, run.start, &grid) else { break };
            let longer = run.start - 1..run.end;
            match read(&longer).filter(|g| g.columns.len() == grid.columns.len() && (stands_over(&grid, &rect) || g.rows.len() == grid.rows.len())) {
                Some(g) => (run, grid) = (longer, g),
                None => break,
            }
        }
        // A section's heading over the first of its figures, where the table has none.
        if run.start > from
            && grid.rows.first().is_some_and(|r| has_figure(r))
            && let (Some(l), Some(first)) = (lines.get(run.start - 1), lines.get(run.start))
        {
            let h = first.rect[3] - first.rect[1];
            let own = l.rect[3] - l.rect[1];
            let edge = |c: usize, k: usize| grid.columns.get(c).and_then(|c| c.get(k)).copied().unwrap_or(0.0);
            let section = first.rect[1] - l.rect[3] <= h
                && (own - h).abs() <= 0.15 * h
                && (l.rect[0] - edge(0, 0)).abs() <= 2.5 * h
                && l.rect[2] < edge(1, 0)
                && chunks(words, &l.words, |_, _| false).len() == 1;
            let longer = run.start - 1..run.end;
            if section && let Some(g) = read(&longer).filter(|g| g.columns.len() == grid.columns.len() && g.rows.len() == grid.rows.len() + 1) {
                (run, grid) = (longer, g);
            }
        }
        out.push((grid, run));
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
        let from = out.last().map_or(from, |(_, r)| from.max(r.end));
        look(words, lines, k.max(from)..run.end.max(from), from, depth + 1, out);
    }
}

/// The left end a line may have to belong with the line beside it of the table `grid`.
fn grid_left(beside: &Line, line: &Line, grid: &Grid) -> f64 {
    let first = grid.columns.first().map_or(f64::INFINITY, |c| c[0]);
    beside.rect[0].min(first) - 0.5 * (line.rect[3] - line.rect[1])
}
