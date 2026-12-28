//! Tables into worksheets, those that carry on over pages joined.

use std::collections::HashMap;

use super::bands::is_no_figure;
use super::value::{Dated, column, dated, is_amount, is_figure, number};
use super::{Table, has_figure};
use crate::xlsx::{Cell, NumberFormat, Row, Sheet};

/// What dates become in a worksheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dates {
    /// Text, as the page has them.
    #[default]
    Text,
    /// Dates, read as the UK writes them: day, month, year. One that can't be read for sure
    /// stays text.
    DayFirst,
}

/// A table as it goes in the workbook: one, or several joined.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    /// 0-based: the first and last page it is on.
    pub pages: [usize; 2],
    /// Which of the given tables it is made of.
    pub parts: Vec<usize>,
    pub rows: Vec<Vec<String>>,
    pub headings: usize,
    /// Heading rows left out because they repeat the first page's.
    pub repeated: usize,
}

fn words_of(row: &[String]) -> impl Iterator<Item = Vec<&str>> {
    row.iter().map(|t| t.split_whitespace().collect())
}

fn same_row(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && words_of(a).eq(words_of(b))
}

/// Whether each column of `b` lies under the same one of `a`.
pub(super) fn same_places(a: &Table, b: &Table) -> bool {
    const NEAR: f64 = 3.0;
    a.columns.iter().zip(&b.columns).all(|(p, q)| p[0] - NEAR <= q[1] && q[0] - NEAR <= p[1])
}

/// A line above a table as a title, without what changes from page to page: `Page 2 of 5`,
/// `(continued)`. Empty when nothing is left, or when it reads as a sentence.
fn title(line: &str) -> String {
    let words: Vec<String> = line
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '|' | ',' | '-' | '–' | '/'))
        .filter(|w| !w.is_empty())
        .map(|w| w.trim_end_matches('.').to_lowercase())
        .collect();
    let number = |w: Option<&String>| w.is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()));
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while let Some(w) = words.get(i) {
        let (page, of) = (matches!(w.as_str(), "page" | "sheet" | "p") && number(words.get(i + 1)), words.get(i + 1).is_some_and(|w| w == "of"));
        i += if page {
            2
        } else if number(Some(w)) && of && number(words.get(i + 2)) {
            3
        } else if w == "of" && i > 0 && number(words.get(i + 1)) && number(words.get(i - 1)) {
            2
        } else if matches!(w.as_str(), "continued" | "cont'd" | "cont’d" | "contd" | "cont") {
            1
        } else {
            out.push(w);
            1
        };
    }
    let sentence = out.len() > 12 || line.trim_end().ends_with(['.', ':', ';']);
    if sentence || out.iter().all(|w| w.bytes().all(|b| b.is_ascii_digit())) { String::new() } else { out.join(" ") }
}

/// Whether the headings of `first` stand over `next` in a line that is not in it: the rest of a row
/// cut by the end of the page before can be between.
fn has_headings_over(first: &Table, next: &Table) -> bool {
    let headings = first.rows.get(..first.headings).unwrap_or_default();
    let row = headings.iter().rev().find(|r| r.iter().filter(|t| !t.is_empty()).nth(1).is_some());
    let words = |r: &Vec<String>| r.iter().flat_map(|t| t.split_whitespace()).map(String::from).collect::<Vec<_>>();
    row.map(words).is_some_and(|h| next.above.iter().any(|l| l.split_whitespace().eq(h.iter().map(String::as_str))))
}

/// Whether the line over `next` is a title that nothing above `first` says: Building B after
/// Building A.
fn other_title(first: &Table, next: &Table) -> bool {
    if has_headings_over(first, next) {
        return false;
    }
    let titles = |t: &Table| t.above.iter().map(|l| title(l)).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let known = titles(first);
    !known.is_empty() && titles(next).first().is_some_and(|t| !known.contains(t))
}

/// Whether `text` can't end where it does, or `next` can't begin a text.
fn breaks_off(text: &str, next: &str) -> bool {
    const OPEN: [&str; 15] = ["of", "for", "the", "and", "&", "to", "in", "at", "with", "by", "on", "from", "or", "a", "t/a"];
    let end = text.split_whitespace().next_back().unwrap_or_default();
    let open = text.matches('(').count() > text.matches(')').count();
    open || end.ends_with([',', '-', '/'])
        || OPEN.contains(&end.to_lowercase().as_str())
        || next.starts_with(|c: char| c.is_lowercase() || matches!(c, '&' | '('))
}

/// Whether `row`, the first of a page, is the rest of `above`, the last of the page before: it
/// has no name of its own, and texts alone, each under a text to go on from. Figures are never
/// moved: one with no name is a row's own.
fn goes_on(above: &[String], row: &[String]) -> bool {
    let mut texts = row.iter().zip(above).filter(|(t, _)| !t.is_empty()).peekable();
    texts.peek().is_some()
        && row.first().is_some_and(String::is_empty)
        && above.first().is_some_and(|t| !t.is_empty())
        && texts.all(|(t, over)| !over.is_empty() && !is_figure(over) && !is_figure(t))
}

/// What `row` has after the words of `heading`, by column, when that is all it has besides them:
/// the rest of the row above, close under the headings repeated on its page.
fn after_heading(heading: &[String], row: &[String]) -> Option<Vec<String>> {
    if heading.len() != row.len() {
        return None;
    }
    let rest: Vec<String> =
        words_of(heading).zip(words_of(row)).map(|(h, r)| r.strip_prefix(h.as_slice()).map(|r| r.join(" "))).collect::<Option<_>>()?;
    rest.iter().any(|t| !t.is_empty()).then_some(rest)
}

/// How a table goes on from the one on the page before.
struct Rest {
    /// How many of its first rows repeat the headings.
    repeated: usize,
    /// The rest of the last row, when it is in the last of those.
    row: Option<Vec<String>>,
}

/// How `next` carries on the table `first` starts, where `last` is the part before it; `None`
/// when it does not.
fn carries_on(first: &Table, last: &Table, next: &Table) -> Option<Rest> {
    if next.page != last.page + 1 || next.columns.len() != first.columns.len() {
        return None;
    }
    if other_title(first, next) {
        return None;
    }
    let several = |r: &Vec<String>| r.iter().filter(|t| !t.is_empty()).nth(1).is_some();
    // All the heading rows, or those under a title that only the first page has. Some of them
    // alone would put figures under headings that are not theirs.
    let headings = first.rows.get(..first.headings).unwrap_or_default();
    let repeats = |h: &[Vec<String>]| h.iter().any(several) && h.len() <= next.rows.len() && h.iter().zip(&next.rows).all(|(a, b)| same_row(a, b));
    let titles = headings.iter().take_while(|r| !several(r)).count();
    if let Some(h) = (0..=titles).filter_map(|title| headings.get(title..)).find(|h| repeats(h)) {
        return Some(Rest { repeated: h.len(), row: None });
    }
    let end = last.rows.last().map_or(&[][..], Vec::as_slice);
    if let (Some((heading, over)), true) = (headings.split_last(), next.rows.len() >= headings.len())
        && several(heading)
        && over.iter().zip(&next.rows).all(|(a, b)| same_row(a, b))
        && let Some(row) = next.rows.get(over.len()).and_then(|r| after_heading(heading, r)).filter(|r| goes_on(end, r))
    {
        return Some(Rest { repeated: headings.len(), row: Some(row) });
    }
    // No heading of its own: a row of several texts over figures would be another table's,
    // unless the first page has the same row among its own.
    let known = |r: &Vec<String>| first.rows.iter().skip(first.headings).any(|f| same_row(f, r));
    let own_heading = next.rows.iter().take(next.headings.max(1)).any(|r| !has_figure(r) && several(r) && !known(r) && !goes_on(end, r));
    (!own_heading && same_places(last, next)).then_some(Rest { repeated: 0, row: None })
}

/// Whether `next` can be the rest of `last` though [`joined`] keeps them apart: on the next page,
/// as wide or with the same columns, and no headings of its own.
fn apart_unsurely(last: &Table, next: &Table) -> bool {
    const SAME_END: f64 = 5.0;
    let near = |a: f64, b: f64| (a - b).abs() <= SAME_END;
    let columns = last.columns.len() == next.columns.len() && same_places(last, next);
    let ends = |t: &Table| t.columns.first().zip(t.columns.last()).map(|(a, b)| [a[0], b[1]]);
    let width = ends(last).zip(ends(next)).is_some_and(|(a, b)| near(a[0], b[0]) && near(a[1], b[1]));
    let first = next.rows.first().is_some_and(|r| has_figure(r));
    next.page == last.page + 1 && first && (columns || width)
}

/// Whether what [`joined`] does with `next`, the first table of the page after `last`, may be
/// wrong. It keeps apart what may be one table; or it puts the first row of `next` in the last of
/// `last` with nothing in the words to show that they are one: `Vacant` under a tenant can be a
/// row.
pub fn joins_unsurely(last: &Table, next: &Table) -> bool {
    let end = last.rows.last().map_or(&[][..], Vec::as_slice);
    let on = carries_on(last, last, next);
    let Some(on) = on else { return apart_unsurely(last, next) };
    if on.row.is_some() {
        return false;
    }
    // Words with no figure at the end of a page can be the start of the next one's first row.
    let several = end.iter().filter(|t| !t.is_empty()).nth(1).is_some();
    let begun = several && last.rows.len() > last.headings && !end.iter().any(|t| is_figure(t) || is_no_figure(t));
    next.rows.get(on.repeated).is_some_and(|row| {
        (begun && has_figure(row)) || goes_on(end, row) && !row.iter().zip(end).any(|(t, over)| !t.is_empty() && breaks_off(over, t))
    })
}

/// Which of `rows` are totals: not of a part of a table or of a page. `Total` before other words
/// can be a tenant's name, so there are figures over such a row and none is more than its own.
fn totals<'a>(rows: impl Iterator<Item = &'a Vec<String>>) -> Vec<usize> {
    const PART: [&str; 11] = ["sub", "subtotal", "page", "sheet", "carried", "brought", "forward", "c/f", "b/f", "running", "cumulative"];
    const COMPANY: [&str; 4] = ["ltd", "limited", "plc", "llp"];
    let mut out = Vec::new();
    let mut most: Vec<f64> = Vec::new();
    for (i, row) in rows.enumerate() {
        let name = row.iter().find(|t| !t.is_empty()).map(|t| t.to_lowercase()).unwrap_or_default();
        let words: Vec<&str> =
            name.split(|c: char| c.is_whitespace() || matches!(c, '-' | '\u{2013}' | ':' | '(' | ')' | '.')).filter(|w| !w.is_empty()).collect();
        let total = |w: Option<&&str>| w.is_some_and(|w| matches!(*w, "total" | "totals"));
        let values: Vec<Option<f64>> = row.iter().map(|t| number(t).map(|n| n.value)).collect();
        let over_all = || most.iter().any(|m| m.is_finite()) && values.iter().zip(&most).all(|(v, m)| v.is_none_or(|v| v >= *m));
        let named = total(words.last()) || (total(words.first()) && over_all());
        if named && has_figure(row) && !words.iter().any(|w| PART.contains(w) || COMPANY.contains(w)) {
            out.push(i);
            most.clear();
            continue;
        }
        most.resize(most.len().max(values.len()), f64::NEG_INFINITY);
        for (m, v) in most.iter_mut().zip(values) {
            *m = v.map_or(*m, |v| m.max(v));
        }
    }
    out
}

/// Whether a line close under `last` is the title of `next`, left behind at the foot of the
/// page: a few words that are no note or footer. The rest of a name cut by the end of the page is
/// close under it, or has more words left over.
fn has_title_under(last: &Table, next: &Table) -> bool {
    /// How far under the table it is, in letter heights.
    const NEAR: std::ops::RangeInclusive<f64> = 0.8..=6.0;
    const MOST_WORDS: usize = 8;
    const SMALL: [&str; 8] = ["of", "the", "and", "at", "to", "in", "on", "for"];
    const NOTE: [&str; 7] = ["continue", "overleaf", "note", "source", "carried", "over", "e&oe"];
    if last.words_left_out + next.words_left_out > 0 {
        return false;
    }
    let footers: Vec<String> = next.below.iter().map(|(_, l)| title(l)).collect();
    let known: Vec<String> = last.above.iter().chain(&next.above).map(|l| title(l)).collect();
    let line = last.below.first().filter(|(down, l)| NEAR.contains(down) && !title(l).is_empty()).map(|(_, l)| l);
    line.is_some_and(|l| {
        let t = title(l);
        // Building B, not: Rents exclude VAT.
        let capitals = l.split_whitespace().all(|w| SMALL.contains(&w) || !w.starts_with(char::is_lowercase));
        l.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
            && t.split(' ').count() <= MOST_WORDS
            && capitals
            && !l.to_lowercase().split_whitespace().any(|w| NOTE.iter().any(|n| w.starts_with(n)))
            && !l.split_whitespace().any(is_amount)
            && !footers.contains(&t)
            && !known.contains(&t)
    })
}

/// Which of `tables` [`joined`] puts to the one on the page before though they may be two: under
/// the headings again, after a total, or with a title that is the second's alone.
pub fn may_be_two(tables: &[Table]) -> Vec<usize> {
    let titles = |t: &Table| t.above.iter().map(|l| title(l)).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let mut out = Vec::new();
    for j in joined(tables, true) {
        let Some(first) = j.parts.first().and_then(|i| tables.get(*i)) else { continue };
        let parts: Vec<&Table> = j.parts.iter().filter_map(|i| tables.get(*i)).collect();
        let grand = |r: &Vec<String>| {
            let name = r.iter().find(|t| !t.is_empty()).map(|t| t.to_lowercase()).unwrap_or_default();
            ["grand", "overall", "combined"].iter().any(|w| name.contains(w))
        };
        let rows: Vec<&Vec<String>> = parts.iter().flat_map(|t| &t.rows).collect();
        let totals: Vec<(usize, bool)> = totals(rows.iter().copied()).into_iter().map(|i| (i, rows.get(i).is_some_and(|r| grand(r)))).collect();
        let mut end = 0;
        for pair in j.parts.windows(2) {
            let Some((last, (at, next))) = pair.first().zip(pair.last()).and_then(|(a, b)| tables.get(*a).zip(tables.get(*b).map(|t| (*b, t))))
            else {
                continue;
            };
            end += last.rows.len();
            if carries_on(first, last, next).is_none_or(|on| on.repeated == 0) {
                continue;
            }
            // Of several totals each is a part's, and a grand total is of all of them.
            let (over, under) = totals.split_at(totals.partition_point(|(i, _)| *i < end));
            let ended = matches!(over, [(i, _)] if i + 1 == end) && under.len() < 2 && !under.iter().any(|(_, grand)| *grand);
            let own = titles(next).into_iter().next().filter(|_| titles(first).is_empty() && !has_headings_over(first, next));
            let titled = own.is_some_and(|t| !titles(last).contains(&t));
            if ended || titled || has_title_under(last, next) {
                out.push(at);
            }
        }
    }
    out
}

/// `tables`, in page order, with the last table of a page joined to the first of the next page
/// where that one carries it on: the same columns, under the same headings or none. With `join`
/// off each stays on its own. A row whose text goes on over the page is put together.
pub fn joined(tables: &[Table], join: bool) -> Vec<Joined> {
    let mut out: Vec<Joined> = Vec::new();
    for (i, t) in tables.iter().enumerate() {
        let first_on_page = i == 0 || tables.get(i - 1).is_some_and(|p| p.page != t.page);
        let on = out.last().filter(|_| join && first_on_page).and_then(|j| {
            let (first, last) = (tables.get(*j.parts.first()?)?, tables.get(*j.parts.last()?)?);
            carries_on(first, last, t)
        });
        match (on, out.last_mut()) {
            (Some(Rest { repeated, row }), Some(j)) => {
                j.pages[1] = t.page;
                j.parts.push(i);
                let mut rows = t.rows.iter().skip(repeated).cloned().peekable();
                // A row cut at the foot of the page before is one row.
                if let Some(end) = j.rows.last_mut()
                    && let Some(rest) = row.or_else(|| rows.next_if(|r| goes_on(end, r)))
                {
                    for (cell, t) in end.iter_mut().zip(rest).filter(|(_, t)| !t.is_empty()) {
                        cell.push(' ');
                        cell.push_str(&t);
                    }
                }
                j.rows.extend(rows);
                j.repeated += repeated;
            }
            _ => out.push(Joined { pages: [t.page; 2], parts: vec![i], rows: t.rows.clone(), headings: t.headings, repeated: 0 }),
        }
    }
    out
}

impl Joined {
    /// How many cells hold a date, and how many something like one that [`Dates::DayFirst`]
    /// leaves as text because the day can't be told for sure.
    pub fn dates(&self) -> [usize; 2] {
        self.rows.iter().flatten().fold([0; 2], |[read, left], t| match dated(t) {
            Dated::Day(_) => [read + 1, left],
            Dated::Unclear => [read, left + 1],
            Dated::No => [read, left],
        })
    }

    /// The table as a worksheet called `name`.
    pub fn sheet(&self, name: String, dates: Dates) -> Sheet {
        let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let text = |r: &Vec<String>, c: usize| r.get(c).cloned().unwrap_or_default();
        let mut rows: Vec<Row> = (0..self.rows.len()).map(|r| Row { cells: Vec::with_capacity(columns), bold: r < self.headings }).collect();
        let mut widths = Vec::with_capacity(columns);
        for c in 0..columns {
            let texts: Vec<String> = self.rows.iter().map(|r| text(r, c)).collect();
            let (head, body) = texts.split_at(self.headings.min(texts.len()));
            let heading = head.join(" ");
            let strs = |t: &[String]| -> Vec<Cell> { column(heading.trim(), &t.iter().map(String::as_str).collect::<Vec<_>>()) };
            for (row, cell) in rows.iter_mut().zip(strs(head).into_iter().chain(strs(body))) {
                row.cells.push(match &cell {
                    Cell::Text(t) if dates == Dates::DayFirst => match dated(t) {
                        Dated::Day(v) => Cell::Number(v, NumberFormat::date()),
                        _ => cell,
                    },
                    _ => cell,
                });
            }
            let longest = texts.iter().map(|t| t.chars().count()).max().unwrap_or(0);
            widths.push((longest as f64 + 2.0).clamp(9.0, 60.0));
        }
        Sheet { name, rows, widths }
    }
}

/// The worksheets for `tables`, one each, named by page, with dates as text.
pub fn sheets(tables: &[Joined]) -> Vec<Sheet> {
    sheets_with(tables, Dates::Text)
}

/// As [`sheets`], with dates as `dates` says.
pub fn sheets_with(tables: &[Joined], dates: Dates) -> Vec<Sheet> {
    let mut on_page: HashMap<usize, usize> = HashMap::new();
    for t in tables {
        *on_page.entry(t.pages[0]).or_default() += 1;
    }
    let mut seen: HashMap<usize, usize> = HashMap::new();
    tables
        .iter()
        .map(|t| {
            let [first, last] = t.pages;
            let nth = seen.entry(first).or_default();
            *nth += 1;
            let mut name = if first == last { format!("Page {}", first + 1) } else { format!("Pages {}-{}", first + 1, last + 1) };
            if on_page.get(&first).is_some_and(|n| *n > 1) {
                name.push_str(&format!(" table {nth}"));
            }
            t.sheet(name, dates)
        })
        .collect()
}
