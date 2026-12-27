//! Tables into worksheets, those that carry on over pages joined.

use std::collections::HashMap;

use super::value::{Dated, column, dated};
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
fn same_places(a: &Table, b: &Table) -> bool {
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

/// Whether the line over `next` is a title that nothing above `first` says: Building B after
/// Building A.
fn other_title(first: &Table, next: &Table) -> bool {
    let titles = |t: &Table| t.above.iter().map(|l| title(l)).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let known = titles(first);
    !known.is_empty() && titles(next).first().is_some_and(|t| !known.contains(t))
}

/// How many of `next`'s first rows repeat `first`'s headings, when `next` carries on the table
/// `first` starts and `last` is the part before it; `None` when it does not.
fn carries_on(first: &Table, last: &Table, next: &Table) -> Option<usize> {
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
        return Some(h.len());
    }
    // No heading of its own: a row of several texts over figures would be another table's,
    // unless the first page has the same row among its own.
    let known = |r: &Vec<String>| first.rows.iter().skip(first.headings).any(|f| same_row(f, r));
    let own_heading = next.rows.iter().take(next.headings.max(1)).any(|r| !has_figure(r) && several(r) && !known(r));
    (!own_heading && same_places(last, next)).then_some(0)
}

/// `tables`, in page order, with the last table of a page joined to the first of the next page
/// where that one carries it on: the same columns, under the same headings or none. With `join`
/// off each stays on its own.
pub fn joined(tables: &[Table], join: bool) -> Vec<Joined> {
    let mut out: Vec<Joined> = Vec::new();
    for (i, t) in tables.iter().enumerate() {
        let first_on_page = i == 0 || tables.get(i - 1).is_some_and(|p| p.page != t.page);
        let on = out.last().filter(|_| join && first_on_page).and_then(|j| {
            let (first, last) = (tables.get(*j.parts.first()?)?, tables.get(*j.parts.last()?)?);
            carries_on(first, last, t)
        });
        match (on, out.last_mut()) {
            (Some(repeated), Some(j)) => {
                j.pages[1] = t.page;
                j.parts.push(i);
                j.rows.extend(t.rows.iter().skip(repeated).cloned());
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
            let strs = |t: &[String]| -> Vec<Cell> { column(&t.iter().map(String::as_str).collect::<Vec<_>>()) };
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
