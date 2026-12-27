//! A page's words put together as they are seen: runs of text on one line with no wide gap, each in the frame of its
//! own writing direction, so that text turned up the side of a sheet reads like any other.

use std::collections::BTreeMap;

use pdfcraft_render::{PageText, TextGlyph};

use super::tokens::{self, Tok, Token};

/// A gap this wide, in text heights, parts two words.
const WORD_GAP: f64 = 0.15;
/// A gap this wide parts two phrases: a word space is about a quarter of the height, a cell of a title block has more
/// round it.
const PHRASE_GAP: f64 = 1.2;
/// A gap this wide before "A3" in "1:100 A3" makes it the next cell's.
const CELL_GAP: f64 = 0.6;
/// How far apart, in text heights, the middles of two letters of one line can be.
const LINE_DRIFT: f64 = 0.4;

/// A box: left, top, right, bottom.
pub(super) type Rect = [f64; 4];

pub(super) struct Phrase {
    /// The writing direction, in whole degrees. Boxes of phrases with different ones do not compare.
    pub turn: i32,
    /// Where it is, x along the writing and y towards the next line.
    pub rect: Rect,
    /// Where it is on the page as shown.
    pub on_page: Rect,
    /// The height of its letters.
    pub height: f64,
    pub chars: Vec<char>,
    /// The left end of each of `chars`, along the writing.
    pub starts: Vec<f64>,
    /// Where in `chars` a gap wider than between words stands before a letter.
    wide: Vec<usize>,
    pub tokens: Vec<Token>,
}

impl Phrase {
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// The characters from the first of `tokens` to the last.
    pub fn words_of(&self, tokens: &[Token]) -> String {
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else { return String::new() };
        self.chars.get(first.from..last.to).unwrap_or_default().iter().collect::<String>().trim().to_owned()
    }

    /// Whether nothing in it is unknown to a stated scale, and some of it is a ratio, a size or a word for no scale.
    pub fn states(&self) -> bool {
        self.tokens.iter().all(|t| !matches!(t.tok, Tok::Word | Tok::Scale)) && self.tokens.iter().any(|t| says(t.tok))
    }
}

/// Whether a token says something about a scale by itself.
pub(super) fn says(tok: Tok) -> bool {
    matches!(tok, Tok::Ratio { .. } | Tok::Size(_) | Tok::NotToScale | Tok::Varies | Tok::Bad)
}

pub(super) fn grow(a: &mut Rect, b: &Rect) {
    *a = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
}

/// A letter in its direction's frame.
struct Letter<'a> {
    glyph: &'a TextGlyph,
    rect: Rect,
}

impl Letter<'_> {
    fn height(&self) -> f64 {
        self.rect[3] - self.rect[1]
    }

    fn middle(&self) -> f64 {
        self.rect[1].midpoint(self.rect[3])
    }
}

/// The glyph's direction and its box along it; `None` for a blank and for one that is nowhere.
fn letter(glyph: &TextGlyph) -> Option<(i32, Letter<'_>)> {
    if glyph.text.trim().is_empty() {
        return None;
    }
    let [dx, dy] = glyph.direction.map(f64::from);
    let turn = dy.atan2(dx).to_degrees().round();
    // -180 and 180 are one direction.
    let turn = if turn <= -180.0 { 180.0 } else { turn };
    let (sin, cos) = turn.to_radians().sin_cos();
    let mut rect = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for [x, y] in glyph.quad.map(|p| p.map(f64::from)) {
        let (along, across) = (x * cos + y * sin, y * cos - x * sin);
        grow(&mut rect, &[along, across, along, across]);
    }
    let sound = rect.iter().all(|v| v.is_finite() && v.abs() < 1e7) && rect[3] - rect[1] > 1e-3;
    sound.then_some((turn as i32, Letter { glyph, rect }))
}

/// The phrases of a page.
pub(super) fn read(text: &PageText) -> Vec<Phrase> {
    let mut by_turn: BTreeMap<i32, Vec<Letter>> = BTreeMap::new();
    for (turn, letter) in text.glyphs.iter().filter_map(letter) {
        by_turn.entry(turn).or_default().push(letter);
    }
    let mut out = Vec::new();
    for (turn, mut letters) in by_turn {
        letters.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
        let mut line: Vec<Letter> = Vec::new();
        for letter in letters {
            let same = line.first().is_none_or(|f| letter.middle() - f.middle() <= LINE_DRIFT * f.height().min(letter.height()));
            if !same {
                split(turn, std::mem::take(&mut line), &mut out);
            }
            line.push(letter);
        }
        split(turn, line, &mut out);
    }
    out
}

/// The phrases of one line's letters.
fn split(turn: i32, mut line: Vec<Letter>, out: &mut Vec<Phrase>) {
    line.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    let mut open: Option<Phrase> = None;
    for letter in line {
        let height = letter.height();
        let gap = open.as_ref().map(|p| letter.rect[0] - p.rect[2]);
        let on_page = letter.glyph.rect.map(f64::from);
        let phrase = match open.as_mut().filter(|p| gap.is_some_and(|g| g <= PHRASE_GAP * height.max(p.height))) {
            Some(p) => {
                if gap.is_some_and(|g| g > WORD_GAP * height.min(p.height)) {
                    p.chars.push(' ');
                    p.starts.push(letter.rect[0]);
                }
                if gap.is_some_and(|g| g > CELL_GAP * height.max(p.height)) {
                    p.wide.push(p.chars.len());
                }
                grow(&mut p.rect, &letter.rect);
                grow(&mut p.on_page, &on_page);
                p.height = p.height.max(height);
                p
            }
            None => {
                out.extend(open.take().map(finish));
                open.insert(Phrase {
                    turn,
                    rect: letter.rect,
                    on_page,
                    height,
                    chars: Vec::new(),
                    starts: Vec::new(),
                    wide: Vec::new(),
                    tokens: Vec::new(),
                })
            }
        };
        for c in letter.glyph.text.chars().filter(|c| !c.is_control()) {
            phrase.chars.push(if c.is_whitespace() { ' ' } else { c });
            phrase.starts.push(letter.rect[0]);
        }
    }
    out.extend(open.map(finish));
}

fn finish(mut phrase: Phrase) -> Phrase {
    phrase.tokens = tokens::read(&phrase.chars);
    let mut last = None;
    for token in &mut phrase.tokens {
        if matches!(token.tok, Tok::Size(_)) && matches!(last, Some(Tok::Ratio { .. })) && phrase.wide.contains(&token.from) {
            token.tok = Tok::Apart;
        }
        last = Some(token.tok);
    }
    phrase
}
