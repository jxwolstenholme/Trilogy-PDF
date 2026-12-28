//! Rows told by the white between them, where no lines are drawn and a text can begin above the
//! figures of its row: cells set at the foot or half way down.

use std::collections::BTreeMap;

use super::value::is_figure;
use super::words::{Chunk, Rect};

/// A line of text and its pieces with their columns.
pub(super) struct Level<'a> {
    pub rect: Rect,
    pub pieces: Vec<(usize, &'a Chunk)>,
}

/// Which of `lines` make each row from the one with the first figures on, when the white between
/// the rows is plainly more than any inside them; `None` when it does not tell. `h` is a letter's
/// height, and `wraps` whether the second piece, in that column, had no room on the line of the
/// first.
pub(super) fn rows_by_white(lines: &[Level], h: f64, wraps: impl Fn(usize, &Chunk, &Chunk) -> bool) -> Option<Vec<Vec<usize>>> {
    /// How many rows with figures there have to be.
    const LEAST: usize = 3;
    /// How much more white there is between rows than in them, in letter heights.
    const MORE: f64 = 0.15;
    let mut held: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (c, p) in lines.iter().flat_map(|l| &l.pieces) {
        let n = held.entry(*c).or_default();
        n.0 += usize::from(is_figure(&p.text));
        n.1 += 1;
    }
    let of_figures = |c: &usize| held.get(c).is_some_and(|(figures, all)| figures * 2 > *all);
    let has_figure = |l: &Level| l.pieces.iter().any(|(c, p)| of_figures(c) && is_figure(&p.text));
    // The white over each line, below everything above it.
    let mut foot = f64::NEG_INFINITY;
    let mut white: Vec<f64> = Vec::with_capacity(lines.len());
    for l in lines {
        white.push(l.rect[1] - foot);
        foot = foot.max(l.rect[3]);
    }
    let figures: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| has_figure(l)).map(|(i, _)| i).collect();
    if figures.len() < LEAST {
        return None;
    }
    let most = |from: usize, to: usize| white.get(from + 1..=to).unwrap_or_default().iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let between = figures.windows(2).filter_map(|w| w.first().zip(w.last())).map(|(a, b)| most(*a, *b)).fold(f64::INFINITY, f64::min);
    let starts = |w: f64| w > between - 0.05 * h;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut inside = f64::NEG_INFINITY;
    for (i, w) in white.iter().enumerate() {
        match rows.last_mut().filter(|_| !starts(*w)) {
            Some(r) => {
                r.push(i);
                inside = inside.max(*w);
            }
            None => rows.push(vec![i]),
        }
    }
    let first = *figures.first()?;
    rows.retain(|r| r.last().is_some_and(|l| *l >= first));
    let several = rows.iter().any(|r| r.len() > 1);
    let one_cell = |r: &Vec<usize>| {
        let mut above: BTreeMap<usize, &Chunk> = BTreeMap::new();
        r.iter()
            .filter_map(|i| lines.get(*i))
            .flat_map(|l| &l.pieces)
            .all(|(c, p)| above.insert(*c, p).is_none_or(|a| !of_figures(c) && wraps(*c, a, p)))
    };
    (several && inside < between - MORE * h && rows.iter().all(one_cell)).then_some(rows)
}
