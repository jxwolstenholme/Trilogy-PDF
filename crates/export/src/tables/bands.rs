//! What stands between two level lines of one length: a row of the table they rule, or the text
//! from the end of one table to the start of the next.

use super::value::{is_amount, is_figure};
use super::words::{Chunk, Line, Rect, Word, chunks, typical_height};

/// Whether `lines`, all the text between two such lines, are one row, however many of them its
/// texts take: the pieces stand in columns, and each column's read as one cell. `heading` is the
/// text of the table's first row.
pub(super) fn is_one_row(words: &[Word], lines: &[Line], heading: &str) -> bool {
    let pieces: Vec<Vec<Chunk>> = lines.iter().map(|l| chunks(words, &l.words, |_, _| false)).collect();
    let all: Vec<usize> = lines.iter().flat_map(|l| l.words.iter().copied()).collect();
    let h = typical_height(words, &all);
    let columns = columns(pieces.iter().flatten().map(|c| c.rect), h);
    if columns.len() < 2 {
        return false;
    }
    let texts = |l: &[Chunk]| l.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ");
    if pieces.iter().any(|l| l.len() > 1 && texts(l) == heading) {
        return false;
    }
    let mut figures = false;
    for (n, [from, to]) in columns.iter().enumerate() {
        let own: Vec<&Chunk> = pieces.iter().flatten().filter(|c| *from <= c.rect[0] && c.rect[2] <= *to).collect();
        let amounts = own.iter().filter(|c| is_amount(&c.text)).count();
        // A heading under an amount, or a note over one, is not its cell's.
        if n > 0 && amounts > 0 && amounts < own.len() {
            return false;
        }
        figures |= own.iter().any(|c| is_figure(&c.text) || is_no_figure(&c.text));
        if !evenly_set(&own, h) {
            return false;
        }
    }
    // With no figure, a title over headings looks like a row whose last line has the other cells.
    let last_alone = pieces.split_last().is_some_and(|(last, above)| last.len() > 1 && above.iter().all(|l| l.len() == 1));
    figures || !last_alone
}

/// What a row can have in the place of a figure.
pub(super) fn is_no_figure(text: &str) -> bool {
    matches!(text.to_lowercase().as_str(), "-" | "–" | "—" | "nil" | "n/a" | "tbc" | "tba" | "poa")
}

/// The stretches the boxes fill, those with white between them apart.
fn columns(boxes: impl Iterator<Item = Rect>, h: f64) -> Vec<[f64; 2]> {
    let mut at: Vec<[f64; 2]> = boxes.map(|r| [r[0], r[2]]).collect();
    at.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for [from, to] in at {
        match out.last_mut() {
            Some(c) if from <= c[1] + 0.25 * h => c[1] = c[1].max(to),
            _ => out.push([from, to]),
        }
    }
    out
}

/// Whether the lines of a text follow one another as those of one cell do: close, evenly and all
/// of one size.
fn evenly_set(own: &[&Chunk], h: f64) -> bool {
    let steps: Vec<f64> =
        own.windows(2).filter_map(|w| w.first().zip(w.last())).map(|(a, b)| b.rect[3] - a.rect[3]).filter(|s| *s > 0.5 * h).collect();
    let least = steps.iter().copied().fold(f64::INFINITY, f64::min);
    let most = steps.iter().copied().fold(0.0, f64::max);
    let height = |c: &&Chunk| c.rect[3] - c.rect[1];
    let small = own.iter().map(height).fold(f64::INFINITY, f64::min);
    let tall = own.iter().map(height).fold(0.0, f64::max);
    most <= 1.9 * h && most <= 1.3 * least && tall <= 1.2 * small
}
