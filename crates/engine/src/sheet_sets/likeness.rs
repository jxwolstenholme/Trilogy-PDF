//! Whether two sheets matched by their numbers look like two different drawings: a net under the reading of numbers, for
//! a pair that no revision explains.
//!
//! It goes by what the sheets themselves show, never by their numbers: their titles, then their dimensions and other
//! text, and when there is hardly any text, where their lines are. Anything a revision does to a drawing, to change half
//! of it, move it or scale it, leaves enough in common.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::{Clues, number};

/// The most words of a sheet looked at.
const MAX_WORDS: usize = 3000;
/// Fewer words than this say nothing about a sheet.
const MIN_WORDS: usize = 15;
/// How close two words are at one place, as a share of the sheet.
const PLACE: f32 = 0.01;
/// The sheets two sets need before a word on most of them counts as part of the border and the general notes.
const MIN_SHEETS: usize = 6;

/// What tells a sheet from others.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Signature {
    words: Vec<Mark>,
    /// In the title block, the bookmark and the file name.
    titles: [Option<String>; 3],
}

/// A word and where it is, as shares of the sheet's size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    word: u64,
    has_digit: bool,
    at: [f32; 2],
}

impl Signature {
    /// `words` as they are placed on the sheet, `size` large.
    pub(super) fn of(words: &[(String, [f32; 4])], size: (f64, f64), clues: &Clues) -> Self {
        let share = |v: f32, of: f64| if of > 0.0 { v / of as f32 } else { 0.0 };
        let words = words
            .iter()
            .filter(|(text, rect)| text.chars().filter(|c| c.is_alphanumeric()).count() >= 2 && rect.iter().all(|v| v.is_finite()))
            .take(MAX_WORDS)
            .map(|(text, [x, y, ..])| {
                let mut hasher = DefaultHasher::new();
                text.hash(&mut hasher);
                Mark { word: hasher.finish(), has_digit: text.chars().any(|c| c.is_ascii_digit()), at: [share(*x, size.0), share(*y, size.1)] }
            })
            .collect();
        let name = |text: Option<&str>| text.map(|t| t.chars().take(200).collect::<String>());
        Self { words, titles: [clues.frames.iter().find_map(number::title), name(clues.bookmark), name(clues.file_name)] }
    }
}

/// The words on more than half of the sheets, when there are enough of them: borders, general notes and a common grid.
pub(super) fn common_words<'a>(sheets: impl Iterator<Item = &'a Signature>) -> HashSet<u64> {
    let mut on: HashMap<u64, usize> = HashMap::new();
    let mut count = 0;
    for sheet in sheets {
        count += 1;
        for word in sheet.words.iter().map(|m| m.word).collect::<HashSet<_>>() {
            *on.entry(word).or_default() += 1;
        }
    }
    if count < MIN_SHEETS { HashSet::new() } else { on.into_iter().filter(|(_, n)| n * 2 > count).map(|(word, _)| word).collect() }
}

/// Why two sheets look like different drawings, if they do. `common` is what [`common_words`] gave, `lines` how much of
/// their linework is in the same parts of the sheet.
pub(super) fn different(old: &Signature, new: &Signature, common: &HashSet<u64>, lines: Option<f64>) -> Option<&'static str> {
    // Files are named in as many ways as there are people, so a file's name only counts when it says another place.
    let titled = |i: usize| matches!((old.titles.get(i), new.titles.get(i)), (Some(Some(a)), Some(Some(b))) if other_title(a, b, i < 2));
    if (0..3).any(titled) {
        return Some("their titles differ");
    }
    let own = |s: &Signature| s.words.iter().filter(|m| !common.contains(&m.word)).copied().collect::<Vec<_>>();
    let (a, b) = (own(old), own(new));
    // Dimensions and levels tell drawings apart; the words of notes are much the same on all of them.
    let figures = |all: &[Mark]| all.iter().filter(|m| m.has_digit).copied().collect::<Vec<_>>();
    let (x, y) = (figures(&a), figures(&b));
    let (a, b) = if x.len().min(y.len()) >= MIN_WORDS { (x, y) } else { (a, b) };
    let least = a.len().min(b.len());
    if least < MIN_WORDS {
        // Hardly any text on either: a scan, or text drawn as lines.
        return (a.len().max(b.len()) < MIN_WORDS && lines.is_some_and(|share| share < 0.2))
            .then_some("hardly any of their lines are in the same place");
    }
    let mut by_word: HashMap<u64, Vec<[f32; 2]>> = HashMap::new();
    for mark in &b {
        by_word.entry(mark.word).or_default().push(mark.at);
    }
    let (mut anywhere, mut in_place) = (0usize, 0usize);
    let mut left: HashMap<u64, usize> = by_word.iter().map(|(word, all)| (*word, all.len())).collect();
    for mark in &a {
        if let Some(n) = left.get_mut(&mark.word).filter(|n| **n > 0) {
            *n -= 1;
            anywhere += 1;
        }
        let near = |at: &[f32; 2]| (at[0] - mark.at[0]).abs() <= PLACE && (at[1] - mark.at[1]).abs() <= PLACE;
        in_place += usize::from(by_word.get(&mark.word).is_some_and(|all| all.iter().take(100).any(near)));
    }
    // A drawing moved or scaled on its sheet keeps its text, and one with other text keeps some of it in place.
    (anywhere * 2 < least && in_place * 5 < least).then_some("hardly any of their text is the same")
}

/// Whether two titles are clearly those of different drawings: another storey, side or section, or, by their `wording`, no
/// word in common.
fn other_title(a: &str, b: &str, wording: bool) -> bool {
    let words = |t: &str| t.to_uppercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let (a, b) = (words(a), words(b));
    let apart = |of: fn(&[String]) -> HashSet<String>| {
        let (x, y) = (of(&a), of(&b));
        !x.is_empty() && !y.is_empty() && x.is_disjoint(&y)
    };
    if apart(storeys) || apart(sides) || apart(sections) {
        return true;
    }
    let long = |all: &[String]| all.iter().filter(|w| w.chars().count() >= 4 && w.chars().all(char::is_alphabetic)).cloned().collect::<Vec<_>>();
    let (x, y) = (long(&a), long(&b));
    // "Elevation" and "Elevations" are one word.
    let alike = |p: &String, q: &String| p.chars().take(4).eq(q.chars().take(4));
    // One floor in other words: "Ground Floor Plan" and "Level 00 General Arrangement".
    let floor = !storeys(&a).is_disjoint(&storeys(&b));
    wording && !floor && x.len() >= 2 && y.len() >= 2 && !x.iter().any(|p| y.iter().any(|q| alike(p, q)))
}

fn storeys(words: &[String]) -> HashSet<String> {
    const NAMES: [(&str, &str); 13] = [
        ("GROUND", "0"),
        ("FIRST", "1"),
        ("SECOND", "2"),
        ("THIRD", "3"),
        ("FOURTH", "4"),
        ("FIFTH", "5"),
        ("SIXTH", "6"),
        ("SEVENTH", "7"),
        ("EIGHTH", "8"),
        ("NINTH", "9"),
        ("TENTH", "10"),
        ("ROOF", "ROOF"),
        ("BASEMENT", "BASEMENT"),
    ];
    let digits = |s: &str| (!s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.trim_start_matches('0').to_owned());
    let count = |s: &str| digits(s).map(|n| if n.is_empty() { "0".to_owned() } else { n });
    let mut out = HashSet::new();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1).map(String::as_str).unwrap_or_default();
        if let Some((_, name)) = NAMES.iter().find(|(name, _)| word == name) {
            out.insert((*name).to_owned());
        } else if matches!(word.as_str(), "LEVEL" | "FLOOR") {
            out.extend(count(next));
        } else if let Some(n) = word.strip_prefix('L').and_then(count) {
            out.insert(n);
        } else if let Some(n) = ["ST", "ND", "RD", "TH"].iter().find_map(|end| word.strip_suffix(end)).and_then(count) {
            out.insert(n);
        }
    }
    out
}

fn sides(words: &[String]) -> HashSet<String> {
    words.iter().filter(|w| matches!(w.as_str(), "NORTH" | "SOUTH" | "EAST" | "WEST")).cloned().collect()
}

/// `A` of "Section A-A", `2` of "Elevation 2".
fn sections(words: &[String]) -> HashSet<String> {
    const KINDS: [&str; 10] = ["SECTION", "ELEVATION", "DETAIL", "STAIR", "CORE", "BLOCK", "ZONE", "UNIT", "PART", "PHASE"];
    let pairs = words.iter().zip(words.iter().skip(1));
    pairs.filter(|(kind, name)| KINDS.contains(&kind.as_str()) && name.chars().count() <= 2).map(|(kind, name)| format!("{kind} {name}")).collect()
}

/// How much of the ink of two pictures `width` pixels wide is in the same parts of them, from 0 to 1. `None` when there is
/// too little of it to tell.
pub(super) fn ink_in_common(a: &[u8], b: &[u8], width: usize) -> Option<f64> {
    const CELL: usize = 48;
    let across = width.div_ceil(CELL).max(1);
    let cells = |picture: &[u8]| {
        let mut out: Vec<u64> = vec![0; across * (picture.len() / 4 / width.max(1)).div_ceil(CELL).max(1)];
        for (y, row) in picture.chunks_exact(width.max(1) * 4).enumerate() {
            for (cell, pixels) in row.chunks(CELL * 4).enumerate() {
                let ink = pixels.as_chunks::<4>().0.iter().filter(|p| p.iter().take(3).any(|v| *v < 160)).count() as u64;
                if let Some(sum) = out.get_mut(y / CELL * across + cell) {
                    *sum += ink;
                }
            }
        }
        out
    };
    let (a, b) = (cells(a), cells(b));
    let inked = |all: &[u64]| all.iter().filter(|n| **n > 0).count();
    let least = a.iter().sum::<u64>().min(b.iter().sum());
    let shared: u64 = a.iter().zip(&b).map(|(a, b)| a.min(b)).sum();
    (inked(&a).min(inked(&b)) >= 30).then(|| shared as f64 / least.max(1) as f64)
}
