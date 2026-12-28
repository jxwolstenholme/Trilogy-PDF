//! Two tables that were read as one: the second begins where the headings stand again.

use super::bands::is_no_figure;
use super::grid::Grid;
use super::has_figure;

/// What `row` has before the headings `heading` in each cell, when it has them all: a title or
/// a note set close over them.
fn before(heading: &[String], row: &[String]) -> Option<Vec<String>> {
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    let over = |(h, r): (&String, &String)| {
        let (h, r) = (words(h), words(r));
        let over = r.strip_suffix(h.as_slice())?;
        (!h.is_empty() || over.is_empty()).then(|| over.join(" "))
    };
    (heading.len() == row.len()).then(|| heading.iter().zip(row).map(over).collect::<Option<_>>())?
}

fn texts(row: &[String]) -> usize {
    row.iter().filter(|t| !t.is_empty()).count()
}

/// The first of `rows` with several texts, and its place, when it has headings: no figure, and
/// nothing that stands for one.
fn heading_of(rows: &[Vec<String>]) -> Option<(usize, &[String])> {
    let (i, row) = rows.iter().enumerate().find(|(_, r)| texts(r) > 1)?;
    let headings = !rows.iter().take(i + 1).any(|r| has_figure(r)) && !row.iter().any(|t| is_no_figure(t));
    headings.then_some((i, row.as_slice()))
}

/// Whether most of the headings of `rows` are in one of the rows under the first figures.
pub(super) fn has_headings_again(rows: &[Vec<String>]) -> bool {
    let Some((_, heading)) = heading_of(rows) else { return false };
    let known: Vec<&String> = heading.iter().filter(|t| !t.is_empty()).collect();
    let body = rows.iter().skip_while(|r| !has_figure(r)).filter(|r| !has_figure(r));
    let said = |r: &Vec<String>| known.iter().filter(|h| r.iter().any(|t| t.ends_with(h.as_str()))).count();
    body.map(said).any(|n| n > 1 && n * 2 > known.len())
}

/// `grid` as the tables it is made of: each begins at the headings of the first, with the title
/// over them.
pub(super) fn at_headings(grid: Grid) -> Vec<Grid> {
    let Some((from, heading)) = heading_of(&grid.rows) else { return vec![grid] };
    let again: Vec<usize> = grid.rows.iter().enumerate().skip(from + 1).filter(|(_, r)| before(heading, r).is_some()).map(|(i, _)| i).collect();
    // A row said again right under itself is no table's end: there are figures between.
    let mut starts: Vec<usize> = Vec::new();
    for at in again {
        let last = starts.last().copied().unwrap_or(0);
        let figures = |rows: Option<&[Vec<String>]>| rows.unwrap_or_default().iter().any(|r| has_figure(r));
        if !figures(grid.rows.get(last..at)) || !figures(grid.rows.get(at..)) {
            continue;
        }
        // The single texts over it are its title from the widest white on; before it, the end of
        // the table above.
        let single = grid.rows.get(last + 1..at).unwrap_or_default().iter().rev().take_while(|r| texts(r) == 1 && !has_figure(r)).count();
        let white = |i: usize| grid.ys.get(i).zip(i.checked_sub(1).and_then(|p| grid.ys.get(p))).map_or(0.0, |(y, over)| y[0] - over[1]);
        starts.push((at - single..=at).max_by(|a, b| white(*a).total_cmp(&white(*b)).then(b.cmp(a))).unwrap_or(at));
    }
    if starts.is_empty() || grid.ys.len() != grid.rows.len() {
        return vec![grid];
    }
    starts.insert(0, 0);
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain([grid.rows.len()]).collect();
    starts
        .into_iter()
        .zip(ends)
        .map(|(from, to)| {
            let mut rows = grid.rows.get(from..to).unwrap_or_default().to_vec();
            let mut ys = grid.ys.get(from..to).unwrap_or_default().to_vec();
            let mut rect = grid.rect;
            if from > 0 {
                rect[1] = ys.first().map_or(rect[1], |y| y[0]);
            }
            if to < grid.rows.len() {
                rect[3] = ys.iter().map(|y| y[1]).fold(rect[1], f64::max);
            }
            // A title set close over the headings is no part of them.
            let mut more = 0;
            if let Some((over, y)) = rows.first().and_then(|r| before(heading, r)).zip(ys.first().copied()).filter(|(o, _)| texts(o) > 0) {
                rows.splice(..1, [over, heading.to_vec()]);
                ys.insert(0, y);
                more = 1;
            }
            Grid {
                rows,
                columns: grid.columns.clone(),
                rect,
                apart: grid.apart.iter().filter(|[r, _]| (from..to).contains(r)).map(|[r, c]| [r - from + more, *c]).collect(),
                ys,
            }
        })
        .collect()
}
