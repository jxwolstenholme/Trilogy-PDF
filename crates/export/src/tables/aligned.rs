//! Where a cell begins though no wide gap says so: figures that end, or texts that begin, where
//! others down the page do. A long name can come within a few points of the rent beside it.

use super::value::{is_amount, is_date, is_figure, is_sign};
use super::words::{CELL_GAP, Line, Word, text_lines};

/// More words than this and none is looked at.
const MOST_WORDS: usize = 100_000;
/// How many lines above and below are looked at for others that line up.
const NEARBY: usize = 30;
/// How near two edges are that line up, in letter heights.
const TOLERANCE: f64 = 0.12;
/// The same where the gap before says nothing, being no wider than a space.
const EXACT: f64 = 0.06;
/// How much wider than the space between two words a gap is that stands out.
const WIDER: f64 = 1.15;
/// The space between two words, in letter heights, when the page has none to tell by.
const SPACE: f64 = 0.3;

/// A word as it stands in its line.
struct Placed {
    word: usize,
    /// The gap before it, in letter heights; none for the first of its line.
    gap: f64,
    /// Its left and right edges, and the right one of the figure in a bracket that hangs over.
    left: f64,
    right: f64,
    inner: f64,
    height: f64,
    figure: bool,
    /// More than the space between words is before it.
    apart: bool,
}

/// Marks the words that begin a cell of their own by lining up with others ([`Word::begins`]),
/// and those with a gap before them that stands out, beside a figure ([`Word::apart`]).
pub(super) fn mark(words: &mut [Word]) {
    if words.len() > MOST_WORDS {
        return;
    }
    let all: Vec<usize> = (0..words.len()).collect();
    let lines = text_lines(words, &all);
    let mut placed: Vec<Vec<Placed>> = lines.iter().map(|l| place(words, l)).collect();
    let space = usual_space(words, &placed);
    for l in &mut placed {
        // Stretched to fill its line, a sentence has all its spaces alike.
        let stretched = least_gap(words, l).unwrap_or(0.0);
        for p in l.iter_mut().skip(1) {
            p.apart = p.gap > WIDER * space.max(stretched.min(CELL_GAP));
        }
    }
    let edges: Vec<Edges> = placed.iter().map(|l| Edges::of(l)).collect();
    let mut begins: Vec<usize> = Vec::new();
    for (own, l) in placed.iter().enumerate() {
        let near = Near { lines: &placed, edges: &edges, own };
        for pair in l.windows(2) {
            let [before, p] = pair else { continue };
            let Some(w) = words.get(p.word) else { continue };
            if p.gap >= CELL_GAP {
                continue;
            }
            let begins_one =
                if p.figure { near.has_figures_with(p, &w.text) } else { near.has_texts_with(p, l) || (p.apart && near.follows(words, before, p)) };
            if begins_one {
                begins.push(p.word);
            }
        }
    }
    for i in begins {
        if let Some(w) = words.get_mut(i) {
            w.begins = true;
        }
    }
    for pair in placed.iter().flat_map(|l| l.windows(2)) {
        let [a, b] = pair else { continue };
        if b.apart
            && (a.figure || b.figure)
            && let Some(w) = words.get_mut(b.word)
        {
            w.apart = true;
        }
    }
}

fn place(words: &[Word], line: &Line) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::with_capacity(line.words.len());
    let mut last: Option<&Word> = None;
    for &i in &line.words {
        let Some(w) = words.get(i) else { continue };
        // A sign and its figure are one, where the sign is.
        if let Some(p) = out.last_mut().filter(|_| last.is_some_and(|l| is_sign(&l.text)) && is_figure(&w.text)) {
            (p.right, p.inner, p.figure) = (w.rect[2], w.rect[2], true);
            last = Some(w);
            continue;
        }
        let gap = last.map_or(f64::INFINITY, |p| (w.rect[0] - p.rect[2]) / p.height().min(w.height()).max(0.1));
        // Rows of positives and negatives often line up by their digits, the bracket past them.
        let letter = (w.rect[2] - w.rect[0]) / w.text.chars().count().max(1) as f64;
        let inner = if w.text.ends_with(')') { w.rect[2] - 0.65 * letter } else { w.rect[2] };
        out.push(Placed { word: i, gap, left: w.rect[0], right: w.rect[2], inner, height: w.height(), figure: is_figure(&w.text), apart: false });
        last = Some(w);
    }
    out
}

/// The middle one of the spaces between two words that are no figures; of a few, the least.
fn usual_space(words: &[Word], lines: &[Vec<Placed>]) -> f64 {
    const ENOUGH: usize = 4;
    let mut gaps: Vec<f64> = lines.iter().flat_map(|l| between_texts(words, l)).collect();
    gaps.sort_by(f64::total_cmp);
    let at = if gaps.len() < ENOUGH { 0 } else { gaps.len() / 2 };
    gaps.get(at).copied().unwrap_or(SPACE)
}

fn between_texts<'a>(words: &'a [Word], line: &'a [Placed]) -> impl Iterator<Item = f64> + 'a {
    let sign = |p: &Placed| words.get(p.word).is_some_and(|w| is_sign(&w.text));
    line.windows(2).filter_map(move |w| match w {
        [a, b] if !a.figure && !b.figure && !sign(a) && !sign(b) && (0.1..CELL_GAP).contains(&b.gap) => Some(b.gap),
        _ => None,
    })
}

/// The least space between the texts of a line with several.
fn least_gap(words: &[Word], line: &[Placed]) -> Option<f64> {
    const SEVERAL: usize = 3;
    let gaps: Vec<f64> = between_texts(words, line).collect();
    (gaps.len() >= SEVERAL).then(|| gaps.into_iter().fold(f64::INFINITY, f64::min))
}

/// Where the figures and texts of one line begin and end, each list in order.
#[derive(Default)]
struct Edges {
    /// Of the figures that stand apart from what is before them.
    ends: Vec<f64>,
    begins: Vec<f64>,
    middles: Vec<f64>,
    /// The left ends of the texts with a wide gap before them.
    texts: Vec<f64>,
    /// Every figure's right end, with its place in the line.
    figures: Vec<(f64, usize)>,
}

impl Edges {
    fn of(line: &[Placed]) -> Edges {
        let mut e = Edges::default();
        for (k, p) in line.iter().enumerate() {
            if p.figure {
                e.figures.push((p.right, k));
            }
            if k > 0 && p.figure && p.apart {
                e.ends.extend([p.right, p.inner]);
                e.begins.push(p.left);
                e.middles.push((p.left + p.right) / 2.0);
            } else if k > 0 && !p.figure && p.gap >= CELL_GAP {
                e.texts.push(p.left);
            }
        }
        for list in [&mut e.ends, &mut e.begins, &mut e.middles, &mut e.texts] {
            list.sort_by(f64::total_cmp);
        }
        e.figures.sort_by(|a, b| a.0.total_cmp(&b.0));
        e
    }
}

/// Whether `list`, in order, has a place within `tol` of `at`.
fn has(list: &[f64], at: f64, tol: f64) -> bool {
    list.get(list.partition_point(|v| *v < at - tol)).is_some_and(|v| *v <= at + tol)
}

/// The lines near one, but not that one.
struct Near<'a> {
    lines: &'a [Vec<Placed>],
    edges: &'a [Edges],
    own: usize,
}

impl<'a> Near<'a> {
    fn edges(&self) -> impl Iterator<Item = (usize, &'a Edges)> {
        let (from, to, own) = (self.own.saturating_sub(NEARBY), self.own + NEARBY + 1, self.own);
        self.edges.iter().enumerate().skip(from).take(to - from).filter(move |(i, _)| *i != own)
    }

    /// Whether the figure `p`, which reads `text`, is one of a column: others that stand clear of
    /// the text before them begin, end or are centred where it does.
    fn has_figures_with(&self, p: &Placed, text: &str) -> bool {
        let count = |of: &dyn Fn(&Edges) -> bool| self.edges().filter(|(_, e)| of(e)).count();
        // `5` of `Unit 5`, no further off than any word, is the unit's: more has to say it is not.
        let clear = p.apart || ((is_amount(text) || is_sign(text)) && !is_date(text));
        let (tol, least) = if clear { (TOLERANCE * p.height, 2) } else { (EXACT * p.height, 3) };
        let (middle, exact) = ((p.left + p.right) / 2.0, if p.apart { tol } else { EXACT * p.height });
        count(&|e| has(&e.ends, p.right, tol) || has(&e.ends, p.inner, tol)) >= least
            || count(&|e| has(&e.begins, p.left, tol)) >= least
            || (clear && count(&|e| has(&e.middles, middle, exact)) >= 3)
    }

    /// Whether the text `p` of `line` begins where others with a wide gap before them do. One no
    /// further off than any word has to be in a row of figures, not a sentence.
    fn has_texts_with(&self, p: &Placed, line: &[Placed]) -> bool {
        let (tol, least) = if p.apart { (TOLERANCE * p.height, 2) } else { (EXACT * p.height, 3) };
        let in_row = || {
            let figures = line.iter().filter(|f| f.figure && f.apart && f.left > p.right);
            figures.filter(|f| self.edges().filter(|(_, e)| has(&e.ends, f.right, tol) || has(&e.begins, f.left, tol)).count() >= least).count() > 0
        };
        self.edges().filter(|(_, e)| has(&e.texts, p.left, tol)).count() >= least && (p.apart || in_row())
    }

    /// Whether the text `p` stands apart after `f`, a figure or a heading over figures, as the
    /// next column's does: figures of other lines end where `f` does, and other texts begin after them where `p` does. The
    /// numbers of a list and what they number, set left, end at different places or are all of one width.
    fn follows(&self, words: &[Word], f: &Placed, p: &Placed) -> bool {
        let text = |p: &Placed| words.get(p.word).map_or("", |w| w.text.as_str());
        let tol = TOLERANCE * p.height;
        let (mut ends, mut widths, mut others) = (0usize, !f.figure || is_amount(text(f)), 0usize);
        for (n, e) in self.edges() {
            let Some(&(_, k)) = e.figures.get(e.figures.partition_point(|v| v.0 < f.right - tol)).filter(|v| v.0 <= f.right + tol) else { continue };
            let Some((q, next)) = self.lines.get(n).and_then(|l| l.get(k).map(|q| (q, l.get(k + 1)))) else { continue };
            ends += 1;
            widths |= (q.left - f.left).abs() > 2.0 * tol;
            others += usize::from(next.is_some_and(|t| !t.figure && (t.left - p.left).abs() <= tol && text(t) != text(p)));
        }
        ends >= 2 && widths && others >= if f.figure { 1 } else { 2 }
    }
}
