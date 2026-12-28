//! Where the columns of unruled text lie: the gutters no text crosses, and which column a piece
//! of text belongs to.

use super::value::{is_figure, is_year};
use super::words::{Chunk, Rect, Word};

/// More columns than this on one page is not a table.
const MAX_COLUMNS: usize = 256;
/// Lines compared with a piece of text to tell whether it spans columns.
const SPAN_SAMPLE: usize = 40;

/// Whether `c` lies over several cells of most of the other lines: a heading merged over its
/// sub-headings, a sentence under the table.
fn spans(c: &Chunk, own: usize, lines: &[Vec<&Chunk>], step: usize) -> bool {
    let (mut over, mut seen) = (0usize, 0usize);
    for (_, l) in lines.iter().enumerate().step_by(step).filter(|(i, _)| *i != own) {
        seen += 1;
        // A line's pieces are in order, so only the first ones past its left end can lie under it.
        let from = l.partition_point(|o| o.rect[2] <= c.rect[0]);
        over += usize::from(l.get(from + 1).is_some_and(|o| o.rect[0] < c.rect[2]));
    }
    seen > 0 && over * 2 >= seen
}

/// Where columns part.
#[derive(Debug, Default)]
pub(super) struct Gutters {
    /// The x each column but the last ends at.
    pub at: Vec<f64>,
    /// Where each column's text is in the rows of figures, when those tell the columns. The
    /// headings do not: one set left over figures set right lies in the gap beside its column.
    pub rows: Vec<Option<[f64; 2]>>,
}

/// Whether a line's pieces have a figure among them other than a year, which can be a heading.
fn has_figure(l: &[&Chunk]) -> bool {
    l.iter().any(|c| is_figure(&c.text) && !is_year(&c.text))
}

/// The gutters between the columns `lines` (each one text line's pieces) line up in.
/// `figures_only` is for text a ruled cell already holds: there only figures side by side in
/// most lines are columns.
pub(super) fn gutters(lines: &[Vec<&Chunk>], h: f64, figures_only: bool) -> Gutters {
    // A line of one piece shows no gap: a title, a wrapped line, a long note.
    let rows: Vec<Vec<&Chunk>> = lines.iter().filter(|l| l.len() > 1).cloned().collect();
    if figures_only {
        return Gutters { at: clear_of(&rows, lines, h, true), rows: Vec::new() };
    }
    let (figures, others): (Vec<_>, Vec<_>) = rows.iter().cloned().partition(|l| has_figure(l));
    if figures.len() < 2 {
        return Gutters { at: clear_of(&rows, lines, h, false), rows: Vec::new() };
    }
    let mut first = clear_of(&figures, lines, h, false);
    lined_up(&figures, &mut first, h);
    if first.is_empty() {
        return Gutters::default();
    }
    // Each column's text, from the rows of figures.
    let mut text: Vec<Option<[f64; 2]>> = vec![None; first.len() + 1];
    for c in figures.iter().flatten() {
        let k = first.partition_point(|x| *x <= c.rect[0]);
        if first.get(k).is_none_or(|x| c.rect[2] <= *x)
            && let Some(t) = text.get_mut(k)
        {
            *t = Some(t.map_or([c.rect[0], c.rect[2]], |t| [t[0].min(c.rect[0]), t[1].max(c.rect[2])]));
        }
    }
    let mut out = Gutters { at: Vec::new(), rows: Vec::new() };
    for (k, t) in text.iter().enumerate() {
        out.rows.push(*t);
        let Some(&x) = first.get(k) else { break };
        let (Some(a), Some(b)) = (t, text.get(k + 1).copied().flatten()) else {
            out.at.push(x);
            continue;
        };
        // A column no row of figures has anything in: a text in the gap, beside one in the
        // column before and one in the column after.
        let own = others.iter().find_map(|l| {
            let c = l.iter().find(|c| c.rect[0] >= a[1] && c.rect[2] <= b[0] && a[1] < b[0])?;
            let over = |t: &[f64; 2]| l.iter().any(|o| o.rect[0] < t[1] && t[0] < o.rect[2]);
            (over(a) && over(&b)).then_some([c.rect[0], c.rect[2]])
        });
        if let Some(c) = own {
            out.at.push((a[1] + c[0]) / 2.0);
            out.rows.push(Some(c));
            out.at.push((c[1] + b[0]) / 2.0);
            continue;
        }
        out.at.push(x);
    }
    let first = lines.iter().position(|l| has_figure(l)).unwrap_or(0);
    let body: Vec<&Chunk> = lines.iter().skip(first).flatten().copied().collect();
    let out = with_columns_between(out, &body, h);
    if out.at.len() >= MAX_COLUMNS { Gutters::default() } else { out }
}

/// `found` with the columns whose text is on no line of figures: comments of two lines beside a
/// row's figures set half way down. `body` is all the pieces from the first figures on.
fn with_columns_between(found: Gutters, body: &[&Chunk], h: f64) -> Gutters {
    const LEAST: usize = 2;
    const CLEAR: f64 = 0.25;
    let mut out = Gutters { at: Vec::new(), rows: Vec::new() };
    let near = |a: f64, b: f64| (a - b).abs() <= 0.3 * h;
    // The last place with text before, and whether a gutter is owed after it.
    let mut before = f64::NEG_INFINITY;
    let mut told = body.iter().map(|c| c.rect).collect::<Vec<Rect>>();
    told.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for k in 0..=found.rows.len() {
        let own = found.rows.get(k).copied();
        let after = match own {
            Some(Some(t)) => t[0],
            None => f64::INFINITY,
            // A column whose place is not known: nothing is looked for beside it.
            Some(None) => {
                out.rows.push(None);
                out.at.extend(found.at.get(k));
                before = f64::INFINITY;
                continue;
            }
        };
        // The stretches the pieces wholly in the clear fill.
        let from = told.partition_point(|r| r[0] < before + CLEAR * h);
        let mut stretches: Vec<Vec<Rect>> = Vec::new();
        for r in told.iter().skip(from).take_while(|r| r[0] < after).filter(|r| r[2] <= after - CLEAR * h) {
            match stretches.last_mut().filter(|s| s.iter().map(|s| s[2]).fold(f64::NEG_INFINITY, f64::max) + CLEAR * h > r[0]) {
                Some(s) => s.push(*r),
                None => stretches.push(vec![*r]),
            }
        }
        let in_line = |s: &Vec<Rect>| {
            let edges: [fn(&Rect) -> f64; 3] = [|r| r[0], |r| r[2], |r| (r[0] + r[2]) / 2.0];
            s.first()
                .is_some_and(|_| edges.iter().any(|e| s.iter().take(SPAN_SAMPLE).any(|a| s.iter().filter(|b| near(e(a), e(b))).count() >= LEAST)))
        };
        let more: Vec<[f64; 2]> = stretches
            .iter()
            .filter(|s| in_line(s))
            .map(|s| [s.iter().map(|r| r[0]).fold(f64::INFINITY, f64::min), s.iter().map(|r| r[2]).fold(f64::NEG_INFINITY, f64::max)])
            .collect();
        // The gutter that was there goes, for one on each side of what is new.
        if !more.is_empty() && out.at.len() == out.rows.len() {
            out.at.pop();
        }
        for m in more {
            if !out.rows.is_empty() {
                out.at.push((before + m[0]) / 2.0);
            }
            out.rows.push(Some(m));
            before = m[1];
        }
        let Some(t) = own else { break };
        if !out.rows.is_empty() && out.at.len() < out.rows.len() {
            out.at.push((before + after) / 2.0);
        }
        out.rows.push(t);
        out.at.extend(found.at.get(k));
        before = t.map_or(f64::INFINITY, |t| t[1]);
    }
    out
}

/// Adds to `cuts`, in order, those between two columns that reach over one another: a long name
/// in one row, a wide total in another. Figures of several rows ending, beginning or centred at
/// one place tell them.
fn lined_up(rows: &[Vec<&Chunk>], cuts: &mut Vec<f64>, h: f64) {
    /// The most looked for in one stretch between two gutters.
    const MOST: usize = 8;
    let near = |a: f64, b: f64| (a - b).abs() <= 0.15 * h;
    for _ in 0..MOST {
        let mut more: Vec<f64> = Vec::new();
        for k in 0..=cuts.len() {
            let from = k.checked_sub(1).and_then(|k| cuts.get(k)).copied().unwrap_or(f64::NEG_INFINITY);
            let to = cuts.get(k).copied().unwrap_or(f64::INFINITY);
            // The pieces side by side in it.
            let pairs: Vec<[&Chunk; 2]> = rows
                .iter()
                .flat_map(|l| l.windows(2))
                .filter_map(|w| w.first().copied().zip(w.last().copied()))
                .filter(|(a, b)| from < (a.rect[0] + a.rect[2]) / 2.0 && (b.rect[0] + b.rect[2]) / 2.0 < to)
                .map(|(a, b)| [a, b])
                .collect();
            let lines_up = |of: &[&[&Chunk; 2]]| {
                [1, 0].into_iter().any(|side| {
                    let c: Vec<Rect> = of.iter().filter_map(|p| p.get(side)).filter(|c| is_figure(&c.text)).map(|c| c.rect).collect();
                    let least = 2.max(c.len().div_ceil(2));
                    let edges: [fn(&Rect) -> f64; 3] = [|r| r[0], |r| r[2], |r| (r[0] + r[2]) / 2.0];
                    let at_one = |e: fn(&Rect) -> f64| c.iter().any(|a| c.iter().filter(|b| near(e(a), e(b))).count() >= least);
                    c.len() * 2 >= of.len() && edges.into_iter().any(at_one)
                })
            };
            // The place most of them part at.
            let mut best: Option<(usize, f64)> = None;
            for at in pairs.iter().take(SPAN_SAMPLE).map(|[_, b]| b.rect[0] - 0.05 * h) {
                let parted: Vec<&[&Chunk; 2]> = pairs.iter().filter(|[a, b]| a.rect[2] <= at && at <= b.rect[0]).collect();
                if parted.len() >= 2 && best.is_none_or(|b| parted.len() > b.0) && lines_up(&parted) {
                    best = Some((parted.len(), at));
                }
            }
            more.extend(best.map(|b| b.1));
        }
        if more.is_empty() || cuts.len() + more.len() > MAX_COLUMNS {
            return;
        }
        cuts.extend(more);
        cuts.sort_by(f64::total_cmp);
    }
}

/// The gutters of `rows`, the lines of `lines` that tell the columns.
fn clear_of(rows: &[Vec<&Chunk>], lines: &[Vec<&Chunk>], h: f64, figures_only: bool) -> Vec<f64> {
    if rows.is_empty() {
        return Vec::new();
    }
    let step = rows.len().div_ceil(SPAN_SAMPLE).max(1);
    let solid: Vec<[f64; 2]> = rows
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.iter().map(move |c| (i, *c)))
        .filter(|(i, c)| !spans(c, *i, rows, step))
        .map(|(_, c)| [c.rect[0], c.rect[2]])
        .collect();
    // Two columns of figures can be nearer than a figure and a text: the figures say where each ends.
    let figures = |ends: bool| {
        let mut at: Vec<f64> = rows.iter().flatten().filter(|c| is_figure(&c.text)).map(|c| if ends { c.rect[2] } else { c.rect[0] }).collect();
        at.sort_by(f64::total_cmp);
        at
    };
    let (starts, ends) = (figures(false), figures(true));
    let has = |at: &[f64], x: f64| at.get(at.partition_point(|v| *v < x - 0.01)).is_some_and(|v| *v <= x + 0.01);
    let wide = |a: f64, b: f64| b - a >= if has(&ends, a) && has(&starts, b) { 0.1 * h } else { 0.25 * h };
    // How many pieces cover each stretch between two edges.
    let mut edges: Vec<(f64, i64)> = solid.iter().flat_map(|s| [(s[0], 1), (s[1], -1)]).collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    let allowed = if rows.len() >= 4 { (rows.len() as i64 / 10).max(1) } else { 0 };
    let mut open: Vec<(f64, f64, i64)> = Vec::new();
    let mut cover = 0i64;
    for pair in edges.windows(2) {
        let [(a, d), (b, _)] = pair else { continue };
        cover += d;
        if b > a {
            open.push((*a, *b, cover));
        }
    }
    let mut cuts: Vec<f64> = Vec::new();
    let mut k = 0;
    while let Some(&(from, ..)) = open.get(k) {
        // The stretches in a row that few pieces cover.
        let run: Vec<(f64, f64, i64)> = open.iter().skip(k).take_while(|s| s.2 <= allowed).copied().collect();
        if run.is_empty() {
            k += 1;
            continue;
        }
        k += run.len();
        let clear: Vec<&(f64, f64, i64)> = run.iter().filter(|s| s.2 == 0 && wide(s.0, s.1)).collect();
        if clear.is_empty() {
            // One long text runs over the gutter: still a gutter when it goes right across.
            let to = run.last().map_or(from, |s| s.1);
            let inside = solid.iter().any(|s| s[0] < to && s[1] > from && (s[0] > from - 0.5 * h || s[1] < to + 0.5 * h));
            if !inside && to - from >= 0.25 * h {
                cuts.push((from + to) / 2.0);
            }
        } else {
            cuts.extend(clear.iter().map(|s| (s.0 + s.1) / 2.0));
        }
    }
    if cuts.len() >= MAX_COLUMNS {
        return Vec::new();
    }
    if figures_only {
        cuts.retain(|&x| {
            let (mut both, mut with_text) = (0usize, 0usize);
            for l in lines.iter().filter(|l| !l.is_empty()) {
                with_text += 1;
                let left = l.iter().rfind(|c| c.rect[2] <= x).is_some_and(|c| is_figure(&c.text));
                let right = l.iter().find(|c| c.rect[0] >= x).is_some_and(|c| is_figure(&c.text));
                both += usize::from(left && right);
            }
            both >= 2 && both * 5 >= with_text * 3
        });
    }
    cuts
}

/// A column: the stretch of the page it takes, the ruled column it is in, and the stretch its
/// own text fills.
#[derive(Clone, Copy, Debug)]
pub(super) struct Column {
    pub from: f64,
    pub to: f64,
    pub slab: usize,
    pub text: Option<[f64; 2]>,
    /// Where its text is in the rows of figures, when those told the columns.
    pub rows: Option<[f64; 2]>,
}

impl Column {
    /// How much of the narrower of `r` and this column's text the two share, 0 to 1.
    pub(super) fn shared(&self, r: &Rect) -> f64 {
        let [a, b] = self.text.unwrap_or([self.from, self.to]);
        let least = (b - a).min(r[2] - r[0]).max(0.1);
        ((b.min(r[2]) - a.max(r[0])) / least).clamp(0.0, 1.0)
    }

    fn holds(&self, r: &Rect) -> bool {
        self.from <= r[0] && r[2] <= self.to
    }
}

/// The columns (indices into `columns`, within `allowed`) that the pieces of one line go in,
/// left to right. A piece over several columns goes in the first; a figure in the one it sits
/// in. `merged` is for a ruled cell that covers several columns.
pub(super) fn place(chunks: &[Chunk], columns: &[Column], allowed: std::ops::Range<usize>, merged: bool) -> Vec<usize> {
    let first = allowed.start;
    if allowed.len() <= 1 {
        return vec![first; chunks.len()];
    }
    let own: Vec<(usize, &Column)> = columns.iter().enumerate().filter(|(i, _)| allowed.contains(i)).collect();
    if let (true, [only]) = (merged, chunks)
        && !is_figure(&only.text)
    {
        return vec![first];
    }
    let mut out: Vec<usize> = Vec::with_capacity(chunks.len());
    for c in chunks {
        let after = out.last().map_or(first, |l| l + 1);
        let best = |from: usize| {
            own.iter()
                .filter(|(i, _)| *i >= from)
                .map(|(i, col)| (*i, col.shared(&c.rect)))
                .filter(|(_, s)| *s > 0.0)
                .reduce(|a, b| if b.1 > a.1 { b } else { a })
                .map(|(i, _)| i)
        };
        let inside = own.iter().find(|(_, col)| col.holds(&c.rect)).map(|(i, _)| *i);
        let middle = (c.rect[0] + c.rect[2]) / 2.0;
        let nearest = || own.iter().take_while(|(i, col)| *i == first || col.from <= middle).last().map_or(first, |(i, _)| *i);
        let covered = || own.iter().find(|(i, col)| *i >= after && col.shared(&c.rect) >= 0.4).map(|(i, _)| *i);
        let at = match inside {
            Some(i) => i,
            None if is_figure(&c.text) => best(first).unwrap_or_else(nearest),
            None => covered().or_else(|| best(after)).unwrap_or_else(nearest),
        };
        out.push(at);
    }
    out
}

/// Whether two stretches begin, or end, at the same place.
fn in_line(a: [f64; 2], b: [f64; 2], h: f64) -> bool {
    (a[0] - b[0]).abs() <= 0.3 * h || (a[1] - b[1]).abs() <= 0.3 * h
}

/// The columns (indices into `columns`, which the rows of figures told) that the pieces of a
/// line with no figure in it go in: headings and wrapped text. `grouped` says the next line has
/// more pieces than this one, so a piece may stand over several of them. `None` when there are
/// more pieces than columns.
pub(super) fn head(chunks: &[Chunk], columns: &[Column], h: f64, grouped: bool) -> Option<Vec<usize>> {
    let texts: Vec<[f64; 2]> = columns.iter().map(|c| c.rows).collect::<Option<_>>()?;
    let (k, n) = (chunks.len(), texts.len());
    if k == 0 || k > n || n > MAX_COLUMNS {
        return None;
    }
    let end = |i: Option<usize>| i.and_then(|i| texts.get(i)).copied();
    // One for each column, in order, when none is past its neighbour's text.
    let near = |i: usize, c: &Chunk| {
        let before = end(i.checked_sub(1)).map_or(f64::NEG_INFINITY, |t| t[0]);
        let after = end(Some(i + 1)).map_or(f64::INFINITY, |t| t[1]);
        before < c.rect[0] && c.rect[2] < after
    };
    if k == n && chunks.iter().enumerate().all(|(i, c)| near(i, c)) {
        return Some((0..n).collect());
    }
    // How far a piece is from the middle of the columns `i` to `to`, by their figures or by all
    // their text.
    let off = |c: &Chunk, i: usize, to: usize| -> f64 {
        let of =
            |t: &dyn Fn(usize) -> Option<[f64; 2]>| t(i).zip(t(to)).map_or(f64::INFINITY, |(a, b)| (a[0] + b[1] - c.rect[0] - c.rect[2]).abs() / 2.0);
        let all = |i: usize| columns.get(i).and_then(|c| c.text).zip(texts.get(i)).map(|(a, b)| [a[0].min(b[0]), a[1].max(b[1])]);
        of(&|i| texts.get(i).copied()).min(of(&all))
    };
    // Otherwise the places, left to right, that cost least.
    let cost = |c: &Chunk, i: usize| -> f64 {
        let Some(&t) = texts.get(i) else { return f64::INFINITY };
        let r = [c.rect[0], c.rect[2]];
        // A heading over a group stands in the middle of two columns, and is in the first.
        if grouped && off(c, i, i + 1) <= 0.25 * h && off(c, i, i).min(off(c, i + 1, i + 1)) > 2.0 * off(c, i, i + 1) {
            return -4.0;
        }
        let shared = |t: [f64; 2]| (r[1].min(t[1]) - r[0].max(t[0])) / (t[1] - t[0]).min(r[1] - r[0]).max(0.1);
        let own = shared(t);
        if own > 0.0 {
            let first = texts.iter().position(|t| shared(*t) >= 0.4) == Some(i);
            let lead = if grouped { texts.iter().position(|t| shared(*t) > 0.0) == Some(i) } else { first };
            return -own.min(1.0) - if in_line(r, t, h) { 1.0 } else { 0.0 } - if lead { 1.5 } else { 0.0 };
        }
        // In the gap before a column it is that column's, set left over figures set right,
        // unless it stands over both sides of the gap.
        let before = end(i.checked_sub(1)).is_none_or(|p| p[1] <= r[0]);
        let after = end(Some(i + 1)).is_some_and(|q| r[1] <= q[0]);
        if r[1] <= t[0] && before {
            0.5
        } else if t[1] <= r[0] && after && grouped {
            0.2
        } else {
            5.0 + (r[0] - t[1]).max(t[0] - r[1]) / h
        }
    };
    let mut best: Vec<f64> = vec![0.0; n + 1];
    let mut took: Vec<Vec<bool>> = Vec::with_capacity(k);
    for (j, c) in chunks.iter().enumerate() {
        // `best[i]`: the least the pieces up to this one cost in the first `i` columns.
        let mut next = vec![f64::INFINITY; n + 1];
        let mut took_now = vec![false; n + 1];
        for i in j + 1..=n {
            let here = best.get(i - 1).copied().unwrap_or(f64::INFINITY) + cost(c, i - 1);
            let skip = next.get(i - 1).copied().unwrap_or(f64::INFINITY);
            if let (Some(b), Some(t)) = (next.get_mut(i), took_now.get_mut(i)) {
                (*b, *t) = if here < skip { (here, true) } else { (skip, false) };
            }
        }
        best = next;
        took.push(took_now);
    }
    let mut out = vec![0usize; k];
    let mut i = n;
    for (j, t) in took.iter().enumerate().rev() {
        while i > 0 && !t.get(i).copied().unwrap_or(true) {
            i -= 1;
        }
        i = i.checked_sub(1)?;
        if let Some(o) = out.get_mut(j) {
            *o = i;
        }
    }
    Some(out)
}

/// `chunks`, a line of headings, with those cut that run from one column's over the end of its
/// figures into the next column's: two headings with no more than a space between. Only when
/// that gives every column but the first its heading. For lines above all the figures.
pub(super) fn cut_headings(chunks: Vec<Chunk>, columns: &[Column], words: &[Word], h: f64) -> Vec<Chunk> {
    let Some(texts) = columns.iter().map(|c| c.rows).collect::<Option<Vec<[f64; 2]>>>() else { return chunks };
    if chunks.len() + 1 >= texts.len() {
        return chunks;
    }
    let mut out: Vec<Chunk> = Vec::new();
    for c in &chunks {
        let mut part: Option<Chunk> = None;
        for &i in &c.words {
            let Some(w) = words.get(i) else { continue };
            let cut = part.as_ref().is_some_and(|p| texts.iter().any(|t| p.rect[2] <= t[1] + 0.1 * h && t[1] <= w.rect[0] + 0.1 * h));
            match part.as_mut().filter(|_| !cut) {
                Some(p) => {
                    p.words.push(i);
                    p.rect = super::words::join(&p.rect, &w.rect);
                    p.text.push(' ');
                    p.text.push_str(&w.text);
                }
                None => out.extend(part.replace(Chunk { words: vec![i], rect: w.rect, text: w.text.clone() })),
            }
        }
        out.extend(part);
    }
    if out.len() + 1 >= texts.len() && out.len() <= texts.len() { out } else { chunks }
}
