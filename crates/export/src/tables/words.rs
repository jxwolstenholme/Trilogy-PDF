//! A page's words, text lines and ruled lines, in the frame its text reads in.

use super::value::is_figure;
use super::{Glyph, PageInput};

pub(super) type Rect = [f64; 4];

pub(super) fn centre(r: &Rect) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

pub(super) fn join(a: &Rect, b: &Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

pub(super) fn holds(area: &Rect, p: [f64; 2]) -> bool {
    area[0] <= p[0] && p[0] <= area[2] && area[1] <= p[1] && p[1] <= area[3]
}

/// Which way the page's text runs, in quarter turns clockwise. A drawing sheet often has its
/// schedule turned on its side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Turn(u8);

impl Turn {
    /// The way most of `glyphs` run.
    pub(super) fn of(glyphs: &[Glyph]) -> Turn {
        let mut counts = [0usize; 4];
        for g in glyphs.iter().filter(|g| !g.text.trim().is_empty()) {
            if let Some(n) = counts.get_mut(usize::from(Turn::of_direction(g.direction).0)) {
                *n += 1;
            }
        }
        // Text the right way up wins a tie.
        let best = (0..4u8).rev().max_by_key(|&k| counts.get(usize::from(k)).copied().unwrap_or(0));
        Turn(best.unwrap_or(0))
    }

    fn of_direction([dx, dy]: [f64; 2]) -> Turn {
        Turn(if dx.abs() >= dy.abs() {
            if dx >= 0.0 { 0 } else { 2 }
        } else if dy > 0.0 {
            1
        } else {
            3
        })
    }

    fn point(self, [x, y]: [f64; 2]) -> [f64; 2] {
        match self.0 {
            1 => [y, -x],
            2 => [-x, -y],
            3 => [-y, x],
            _ => [x, y],
        }
    }

    /// `r` of the page as the reading frame has it.
    pub(super) fn into_frame(self, r: &Rect) -> Rect {
        let (a, b) = (self.point([r[0], r[1]]), self.point([r[2], r[3]]));
        [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
    }

    /// The inverse of [`Turn::into_frame`].
    pub(super) fn onto_page(self, r: &Rect) -> Rect {
        Turn((4 - self.0) % 4).into_frame(r)
    }
}

/// One word, or the part of one that lies in one ruled cell.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    pub text: String,
    pub rect: Rect,
}

impl Word {
    pub(super) fn height(&self) -> f64 {
        self.rect[3] - self.rect[1]
    }
}

/// A horizontal line (`at` is its y, `from..to` its x) or a vertical one (the other way round).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rule {
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

/// Two rules this close are one: the edges of a thin bar, a double line, a shaded cell's edge
/// beside its border.
pub(super) const RULE_TOL: f64 = 3.5;

/// More ruled lines than this and the page is a drawing whose lines say nothing about tables.
const MAX_RULES: usize = 20_000;
/// The most line pieces read from a page.
const MAX_PIECES: usize = 2_000_000;

pub(super) struct Rules {
    pub horizontal: Vec<Rule>,
    pub vertical: Vec<Rule>,
    /// There were more than [`MAX_RULES`]: none are used.
    pub too_many: bool,
}

pub(super) fn rules(input: &PageInput, turn: Turn) -> Rules {
    let (mut horizontal, mut vertical) = (Vec::new(), Vec::new());
    let mut too_many = input.lines.len() > MAX_PIECES;
    for line in input.lines.iter().take(MAX_PIECES) {
        let r = turn.into_frame(line);
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if !r.iter().all(|v| v.is_finite()) || w.min(h) > 1.0 || w.max(h) <= 1.0 {
            continue;
        }
        if w >= h {
            horizontal.push(Rule { at: (r[1] + r[3]) / 2.0, from: r[0], to: r[2] });
        } else {
            vertical.push(Rule { at: (r[0] + r[2]) / 2.0, from: r[1], to: r[3] });
        }
    }
    let (mut horizontal, mut vertical) = (merged(horizontal), merged(vertical));
    if horizontal.len() + vertical.len() > MAX_RULES {
        too_many = true;
    }
    if too_many {
        (horizontal, vertical) = (Vec::new(), Vec::new());
    }
    Rules { horizontal, vertical, too_many }
}

/// The pieces that lie end to end or on each other as single rules, short ones left out.
fn merged(mut pieces: Vec<Rule>) -> Vec<Rule> {
    // A rule shorter than this is a tick or part of a letter.
    const SHORTEST: f64 = 5.0;
    const END_GAP: f64 = 3.0;
    const SAME: f64 = 1.0;
    pieces.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
    let mut out: Vec<Rule> = Vec::new();
    let mut start = 0;
    while let Some(first) = pieces.get(start) {
        let end = start + pieces.iter().skip(start).take_while(|p| p.at - first.at <= SAME).count();
        let mut level: Vec<Rule> = pieces.get(start..end).unwrap_or_default().to_vec();
        level.sort_by(|a, b| a.from.total_cmp(&b.from));
        let mut current: Option<Rule> = None;
        for p in level {
            match &mut current {
                Some(c) if p.from <= c.to + END_GAP => c.to = c.to.max(p.to),
                _ => out.extend(current.replace(p)),
            }
        }
        out.extend(current);
        start = end.max(start + 1);
    }
    out.retain(|r| r.to - r.from >= SHORTEST);
    out
}

/// The page's words. A word that runs across a ruled vertical line is two: figures set tight
/// against a cell's edge can touch the next cell's.
pub(super) fn words(input: &PageInput, turn: Turn, vertical: &[Rule]) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut current: Option<Word> = None;
    let mut last: Rect = [0.0; 4];
    let mut lines: Vec<Rule> = vertical.to_vec();
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    for g in &input.glyphs {
        let rect = turn.into_frame(&g.rect);
        if g.text.trim().is_empty() || !rect.iter().all(|v| v.is_finite()) {
            out.extend(current.take());
            continue;
        }
        let ruled_off = || {
            let (a, b) = (centre(&last), centre(&rect));
            let (lo, hi) = (a[0].min(b[0]), a[0].max(b[0]));
            let k = lines.partition_point(|l| l.at <= lo);
            lines.iter().skip(k).take_while(|l| l.at < hi).any(|l| l.from <= b[1] && b[1] <= l.to)
        };
        match &mut current {
            Some(w) if !g.starts_word && !ruled_off() => {
                w.text.push_str(g.text.trim());
                w.rect = join(&w.rect, &rect);
            }
            _ => out.extend(current.replace(Word { text: g.text.trim().to_string(), rect })),
        }
        last = rect;
    }
    out.extend(current);
    out
}

/// Words side by side on the page: indices into the words, left to right, and their box.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub words: Vec<usize>,
    pub rect: Rect,
}

/// The middle height of the words `at`, for distances measured in letters.
pub(super) fn typical_height(words: &[Word], at: &[usize]) -> f64 {
    let mut h: Vec<f64> = at.iter().filter_map(|&i| words.get(i)).map(Word::height).collect();
    h.sort_by(f64::total_cmp);
    h.get(h.len() / 2).copied().unwrap_or(10.0).max(1.0)
}

/// The words `at` as text lines, top to bottom.
pub(super) fn text_lines(words: &[Word], at: &[usize]) -> Vec<Line> {
    let h = typical_height(words, at);
    // Text turned on its side beside upright text (a heading written up the page) would join
    // every line it passes, so it makes lines of its own.
    let (tall, upright): (Vec<usize>, Vec<usize>) = at.iter().copied().partition(|&i| words.get(i).is_some_and(|w| w.height() > 2.5 * h));
    let mut lines = level(words, upright);
    lines.extend(level(words, tall));
    lines.sort_by(|a, b| centre(&a.rect)[1].total_cmp(&centre(&b.rect)[1]));
    lines
}

fn level(words: &[Word], mut at: Vec<usize>) -> Vec<Line> {
    let rect = |i: usize| words.get(i).map_or([0.0; 4], |w| w.rect);
    at.sort_by(|&a, &b| centre(&rect(a))[1].total_cmp(&centre(&rect(b))[1]).then(rect(a)[0].total_cmp(&rect(b)[0])));
    // Each line with the box of its tallest word, which small raised or lowered text sits beside.
    let mut lines: Vec<(Line, Rect)> = Vec::new();
    for i in at {
        let r = rect(i);
        if let Some((line, core)) = lines.last_mut() {
            let overlap = core[3].min(r[3]) - core[1].max(r[1]);
            if overlap > 0.5 * (core[3] - core[1]).min(r[3] - r[1]) {
                line.words.push(i);
                line.rect = join(&line.rect, &r);
                if r[3] - r[1] > core[3] - core[1] {
                    *core = r;
                }
                continue;
            }
        }
        lines.push((Line { words: vec![i], rect: r }, r));
    }
    let mut out: Vec<Line> = lines.into_iter().map(|(l, _)| l).collect();
    for l in &mut out {
        l.words.sort_by(|&a, &b| rect(a)[0].total_cmp(&rect(b)[0]));
    }
    out
}

/// Words that read on from one another: a cell's text on one line.
#[derive(Clone, Debug)]
pub(super) struct Chunk {
    pub words: Vec<usize>,
    pub rect: Rect,
    pub text: String,
}

/// A gap between words wider than this many letter heights parts two cells.
const CELL_GAP: f64 = 0.7;
/// Between two whole figures a narrower gap does: `1,250 3,400` is never one cell's text.
const FIGURE_GAP: f64 = 0.34;
/// Between a text and an amount or a date, wider than any space in a sentence that isn't stretched.
const AMOUNT_GAP: f64 = 0.45;

/// A currency sign or bracket that belongs to the figure after it.
pub(super) fn is_sign(text: &str) -> bool {
    matches!(text, "£" | "€" | "$" | "£(" | "(£" | "-£" | "£-" | "(")
}

/// `line` cut where a gap or a ruled line parts it. A currency sign stays with the figure it
/// belongs to however far away it is set.
pub(super) fn chunks(words: &[Word], line: &[usize], parted: impl Fn(usize, usize) -> bool) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = Vec::new();
    let mut last: Option<usize> = None;
    for &i in line {
        let Some(w) = words.get(i) else { continue };
        let joins = last.zip(out.last()).is_some_and(|(p, c)| {
            if parted(p, i) {
                return false;
            }
            let gap = w.rect[0] - c.rect[2];
            let h = words.get(p).map_or(w.height(), |p| p.height().min(w.height()));
            let sign = is_sign(&c.text) && w.text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '(' | '-'));
            let least = match (is_figure(&c.text), is_figure(&w.text)) {
                (true, true) => FIGURE_GAP,
                (false, true) if w.text.len() > 3 => AMOUNT_GAP,
                _ => CELL_GAP,
            };
            sign || gap < least * h
        });
        match out.last_mut().filter(|_| joins) {
            Some(c) => {
                c.words.push(i);
                c.rect = join(&c.rect, &w.rect);
                c.text.push(' ');
                c.text.push_str(&w.text);
            }
            None => out.push(Chunk { words: vec![i], rect: w.rect, text: w.text.clone() }),
        }
        last = Some(i);
    }
    out
}
