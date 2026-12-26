//! A sheet's drawing number and revision, read from its title block, its page label, its bookmark or its file's name.
//!
//! Pure text and geometry: nothing here opens a document. A number is only given when one reading stands out. When two
//! are as good as each other there is no answer, so that a person decides instead of a guess.

/// Where a drawing number was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberSource {
    TitleBlock,
    PageLabel,
    Bookmark,
    FileName,
}

/// A sheet's drawing number, without its revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetNumber {
    pub number: String,
    pub revision: Option<String>,
    pub source: NumberSource,
}

impl SheetNumber {
    /// What two numbers of the same sheet have in common: their runs of letters and of digits, whatever separates
    /// them (`A-201`, `A 201` and `a201`). `A-1-01` and `A-10-1` stay apart.
    pub fn key(&self) -> Vec<String> {
        key_of(&self.number)
    }
}

/// A word on a sheet: its box in points, origin at the top left, y down, upright.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// [x0, y0, x1, y1]
    pub rect: [f64; 4],
}

/// The words of a sheet that read in one direction, on the sheet turned so that they are upright: a title block set
/// sideways along the edge has a frame of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub words: Vec<Word>,
    pub size: (f64, f64),
}

/// What there is to read a sheet's number from.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clues<'a> {
    pub frames: &'a [Frame],
    pub label: &'a str,
    /// The first bookmark that goes to the page.
    pub bookmark: Option<&'a str>,
    /// The file's name, when the file is this one sheet.
    pub file_name: Option<&'a str>,
}

/// Captions looked at on one sheet. A real sheet has a handful; the rest of a hostile page is not worth its time.
const MAX_CAPTIONS: usize = 200;
/// The longest text read as a drawing number.
const MAX_NUMBER: usize = 60;
/// The longest label, bookmark or file name looked at.
const MAX_NAME: usize = 400;

/// The drawing number `clues` give: the title block's, else the page label's, the bookmark's or the file name's.
pub fn read_number(clues: &Clues) -> Option<SheetNumber> {
    let named = [
        (NumberSource::PageLabel, Some(clues.label)),
        (NumberSource::Bookmark, clues.bookmark),
        (NumberSource::FileName, clues.file_name.map(without_extension)),
    ]
    .into_iter()
    .filter_map(|(source, text)| in_name(text?).map(|(number, revision)| SheetNumber { number, revision, source }))
    .collect::<Vec<_>>();
    let read = in_title_block(clues.frames, &named);
    read.or_else(|| named.into_iter().next())
}

fn without_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("pdf") => stem,
        _ => name,
    }
}

// ── numbers and revisions as text ───────────────────────────────────────────────────────────

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

fn has_letter(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
}

fn separator(c: char) -> bool {
    matches!(c, '-' | '_' | '/' | '.' | '\\' | '\u{2010}'..='\u{2015}' | '\u{2212}')
}

fn key_of(number: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for c in number.chars() {
        let kind = c.is_alphanumeric().then_some(c.is_numeric());
        if let Some(digit) = kind {
            if last != Some(digit) {
                out.push(String::new());
            }
            if let Some(run) = out.last_mut() {
                run.extend(c.to_uppercase());
            }
        }
        last = kind;
    }
    out
}

/// A revision written on its own: `P01`, `C02`, `T1`, `P01.1`, `Rev B`, `RevB`. Upper case, without `Rev`.
fn revision(text: &str) -> Option<String> {
    let text = text.trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_ascii_uppercase();
    if let Some(rest) = text.strip_prefix("REVISION").or_else(|| text.strip_prefix("REV")) {
        let rest = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        return ((1..=5).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')).then(|| rest.to_owned());
    }
    let digits = text.strip_prefix(['P', 'C', 'T'])?;
    let (whole, part) = digits.split_once('.').map_or((digits, None), |(w, p)| (w, Some(p)));
    let short = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    (short(whole) && part.is_none_or(short)).then_some(text)
}

/// `text` without the revision joined to its end, and the revision: `A-201-P01`, `…-2001-S2-P02`, `A201RevB`. A single
/// letter or digit joined by a hyphen (`A-201-B`, `A-201-C1`) may be part of the number, so it stays.
fn split_revision(text: &str) -> (&str, Option<String>) {
    if let Some(at) = text.to_ascii_uppercase().rfind("REV").filter(|at| *at > 0)
        && let (Some(head), Some(tail)) = (text.get(..at), text.get(at..))
        && has_digit(head)
        && let Some(found) = revision(tail)
    {
        return (head.trim_end_matches(separator), Some(found));
    }
    // `P01.1` holds a separator of its own, so the last two pieces are tried first.
    let cuts = text.char_indices().rev().filter(|(_, c)| separator(*c)).take(2).collect::<Vec<_>>();
    for (at, _) in cuts.into_iter().rev() {
        let Some((head, tail)) = text.split_at_checked(at) else { continue };
        let tail = tail.trim_start_matches(separator);
        let plain = tail.len() >= 3 || tail.starts_with(['P', 'p']);
        if let Some(found) = revision(tail).filter(|_| plain && has_digit(head)) {
            // The suitability code of ISO 19650 goes with the revision.
            let head = match head.rsplit_once('-') {
                Some((rest, code)) if has_digit(rest) && code.len() == 2 && code.starts_with(['S', 's']) && has_digit(code) => rest,
                _ => head,
            };
            return (head, Some(found));
        }
    }
    (text, None)
}

/// Whether `text` could be a sheet's drawing number: a digit, nothing a number doesn't hold, and not a date or a paper
/// size.
fn number_like(text: &str) -> bool {
    let letters_and_digits = text.chars().all(|c| c.is_alphanumeric() || separator(c));
    if text.is_empty() || text.len() > MAX_NUMBER || !letters_and_digits || !has_digit(text) {
        return false;
    }
    let paper = text.strip_prefix(['A', 'a']).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4"));
    let parts: Vec<&str> = text.split(separator).collect();
    let digits = |n: &str, most: usize| n.len() <= most && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let date = match parts.as_slice() {
        [a, b, c] => {
            (digits(a, 2) && digits(b, 2) && digits(c, 4) && c.len() != 3 && c.len() != 1)
                || (a.len() == 4 && digits(a, 4) && digits(b, 2) && digits(c, 2))
        }
        _ => false,
    };
    !paper && !date
}

/// The number at the start of `joined` when a title follows it: `A-201-Ground-Floor` is `A-201`.
fn without_title(joined: &str) -> &str {
    let mut end = 0;
    let mut seen = false;
    for part in joined.split_inclusive(separator) {
        let word = part.trim_end_matches(separator);
        if seen && word.chars().count() >= 4 && !has_digit(word) {
            return joined.get(..end).unwrap_or(joined).trim_end_matches(separator);
        }
        seen |= has_digit(word);
        end += part.len();
    }
    joined
}

/// The drawing number and revision in a label, a bookmark or a file name, where a number needs a letter as well as a
/// digit: a plain count is a page's place. `None` when nothing in it, or more than one thing, could be the number.
fn in_name(text: &str) -> Option<(String, Option<String>)> {
    let text: String = text.chars().take(MAX_NAME).collect();
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '_' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' | ';'))
        .filter(|t| !t.is_empty())
        .collect();
    // (its place, the number, the revision joined to it)
    let mut found: Vec<(usize, String, Option<String>)> = Vec::new();
    let mut revisions: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    while let Some(token) = tokens.get(i) {
        let next = tokens.get(i + 1).copied();
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        if matches!(word.to_ascii_uppercase().as_str(), "REV" | "REVISION") {
            if let Some(r) = next.and_then(|n| revision(&format!("REV{n}"))) {
                revisions.push((i, r));
                i += 1;
            }
        } else if (1..=2).contains(&word.len())
            && word.bytes().all(|b| b.is_ascii_uppercase())
            && next.is_some_and(|n| n.len() >= 2 && n.bytes().all(|b| b.is_ascii_digit()))
            && word != "NO"
        {
            found.push((i, format!("{word}-{}", next.unwrap_or_default()), None));
            i += 1;
        } else if let Some(r) = revision(word) {
            revisions.push((i, r));
        } else {
            let (number, r) = split_revision(without_title(word));
            // "Block B2 zone C4": a letter and a digit in the middle of a title name a part of the building.
            let place = i > 0 && number.chars().count() == 2;
            if number_like(number) && has_letter(number) && !place && !(number.len() == word.len() && ordinal(number)) {
                found.push((i, number.to_owned(), r));
            }
        }
        i += 1;
    }
    // `P01` alone may be a plumbing sheet: a revision with no number before it is one when nothing else is.
    if found.is_empty() {
        let (at, first) = revisions.first()?;
        let word = tokens.get(*at)?.trim_matches(|c: char| !c.is_alphanumeric());
        let alone = *at == 0 && revision(word).is_some() && !word.to_ascii_uppercase().starts_with("REV");
        return alone.then(|| (first.clone(), revisions.get(1).map(|(_, r)| r.clone())));
    }
    let hyphened = |(_, n, _): &&(usize, String, Option<String>)| n.contains('-');
    let (at, number, joined) = match found.as_slice() {
        [only] => only,
        [first, ..] if first.0 == 0 => first,
        _ => {
            let mut hyphened = found.iter().filter(hyphened);
            hyphened.next().filter(|_| hyphened.next().is_none())?
        }
    };
    let after = revisions.iter().find(|(place, _)| place > at).map(|(_, r)| r.clone());
    Some((number.clone(), joined.clone().or(after)))
}

/// `1st`, `2nd`, `3rd`, `4th`: a storey, not a sheet.
fn ordinal(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    ["st", "nd", "rd", "th"].iter().any(|end| text.strip_suffix(end).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

// ── the title block ─────────────────────────────────────────────────────────────────────────

fn height(r: &[f64; 4]) -> f64 {
    r[3] - r[1]
}

/// Whether two boxes sit on one line: they share half the height of the shorter.
fn beside(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[3].min(b[3]) - a[1].max(b[1]) >= height(a).min(height(b)) * 0.5
}

fn overlap_x(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2]
}

/// The words of a frame a title block could be read from.
struct Words<'a>(Vec<&'a Word>);

impl<'a> Words<'a> {
    fn of(frame: &'a Frame) -> Self {
        Self(
            frame
                .words
                .iter()
                .filter(|w| w.rect.iter().all(|v| v.is_finite()) && height(&w.rect) > 0.1 && w.rect[2] >= w.rect[0] && !w.text.trim().is_empty())
                .collect(),
        )
    }

    /// The nearest word on `of`'s line to its right, and the gap to it.
    fn right(&self, of: &[f64; 4]) -> Option<(&'a Word, f64)> {
        let slack = height(of) * 0.3;
        self.0
            .iter()
            .filter(|w| w.rect != *of && w.rect[0] >= of[2] - slack && beside(of, &w.rect))
            .map(|w| (*w, w.rect[0] - of[2]))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The nearest word on `of`'s line to its left, and the gap to it.
    fn left(&self, of: &[f64; 4]) -> Option<(&'a Word, f64)> {
        let slack = height(of) * 0.3;
        self.0
            .iter()
            .filter(|w| w.rect != *of && w.rect[2] <= of[0] + slack && beside(of, &w.rect))
            .map(|w| (*w, of[0] - w.rect[2]))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The nearest word right above `of`.
    fn above(&self, of: &[f64; 4]) -> Option<&'a Word> {
        self.0
            .iter()
            .filter(|w| w.rect[3] <= of[1] + height(of) * 0.3 && overlap_x(&w.rect, of))
            .max_by(|a, b| a.rect[3].total_cmp(&b.rect[3]))
            .copied()
    }

    /// The words on `of`'s line from it to the right, while each gap is at most `gap`.
    fn run(&self, of: &'a Word, gap: f64) -> Vec<(&'a Word, f64)> {
        let mut out = vec![(of, 0.0)];
        while out.len() < 40
            && let Some((last, _)) = out.last()
            && let Some(next) = self.right(&last.rect).filter(|(w, g)| *g <= gap && w.rect[0] > last.rect[0])
        {
            out.push(next);
        }
        out
    }
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_uppercase).collect()
}

/// The box of the "Drawing No" caption that starts at `word`, and how much its wording says: a drawing number over a
/// sheet or a document number.
fn caption(words: &Words, word: &Word) -> Option<([f64; 4], u8)> {
    const NOUNS: [(&str, u8); 6] = [("DRAWING", 2), ("DWG", 2), ("DRG", 2), ("SHEET", 1), ("DOCUMENT", 1), ("DOC", 1)];
    const NUMBER: [&str; 7] = ["NO", "NUMBER", "NUM", "NR", "NOS", "REF", "REFERENCE"];
    let text = letters(&word.text);
    let (noun, weight) = NOUNS.iter().find(|(noun, _)| text.starts_with(noun))?;
    let rest = text.strip_prefix(noun)?;
    let rect = if rest.is_empty() {
        let (next, gap) = words.right(&word.rect)?;
        if gap > height(&word.rect) * 1.2 || !NUMBER.contains(&letters(&next.text).as_str()) {
            return None;
        }
        [word.rect[0], word.rect[1].min(next.rect[1]), next.rect[2], word.rect[3].max(next.rect[3])]
    } else {
        NUMBER.contains(&rest).then_some(word.rect)?
    };
    // "See drawing no. S-900": a caption starts its own line of text.
    let inside_text = words.left(&word.rect).is_some_and(|(_, gap)| gap < height(&word.rect) * 0.8);
    (!inside_text).then_some((rect, *weight))
}

/// A drawing number read beside or below a caption.
struct Claim {
    number: String,
    revision: Option<String>,
    rect: [f64; 4],
    weight: u8,
    /// Whether it is where title blocks are: along the right or the bottom edge.
    in_place: bool,
    /// How far from the sheet's bottom right corner, as a share of its size.
    distance: f64,
}

/// The number that starts at `first`: its words joined, up to a revision or to text that doesn't belong.
fn number_from(words: &Words, first: &Word) -> Option<(String, Option<String>)> {
    let h = height(&first.rect);
    let clean = |t: &str| t.trim_matches(|c: char| c != '-' && !c.is_alphanumeric()).to_owned();
    let mut text = clean(&first.text);
    let mut found = None;
    let run = words.run(first, h * 1.2);
    for (word, _) in run.iter().skip(1) {
        let next = clean(&word.text);
        if next.is_empty() && !word.text.contains('/') {
            break;
        }
        if next.eq_ignore_ascii_case("of") {
            return None;
        }
        let open = text.ends_with(separator) || next.starts_with(separator) || next.is_empty();
        if open {
            text.push_str(if next.is_empty() { "/" } else { &next });
        } else if let Some(r) = revision(&next).filter(|_| has_digit(&text)) {
            found = Some(r);
            break;
        } else if !has_digit(&text) && text.chars().count() <= 3 && has_digit(&next) {
            text = format!("{text}-{next}");
        } else {
            break;
        }
    }
    if !has_digit(&text) || text.chars().filter(|c| c.is_alphanumeric()).count() < 5 {
        // A cell for each part of the reference: project, originator, volume, level, type, role, number.
        let cells: Vec<String> = words
            .run(first, h * 12.0)
            .iter()
            .map(|(w, _)| clean(&w.text))
            .take_while(|t| t.chars().count() <= 8 && !t.is_empty() && t.chars().all(char::is_alphanumeric))
            .collect();
        if cells.len() >= 5
            && cells.iter().skip(4).any(|c| has_digit(c))
            && cells.iter().any(|c| matches!(c.to_ascii_uppercase().as_str(), "DR" | "SK" | "M2" | "M3" | "SH"))
        {
            text = cells.join("-");
        }
    }
    let text = text.trim_matches(separator);
    let (number, joined) = split_revision(text);
    number_like(number).then(|| (number.to_owned(), joined.or(found)))
}

/// The number the caption at `rect` is for.
fn value_of(words: &Words, rect: &[f64; 4]) -> Option<(String, Option<String>, [f64; 4])> {
    let h = height(rect);
    let right = words.right(rect).filter(|(w, gap)| *gap <= h * 12.0 && letters(&w.text) != "OF");
    let right = right
        .filter(|(w, _)| has_digit(&w.text) || letters(&w.text).len() <= 3)
        .and_then(|(w, gap)| number_from(words, w).map(|(n, r)| (gap, n, r, w.rect)));
    let mut under: Vec<(&Word, f64)> = words
        .0
        .iter()
        .filter(|w| {
            w.rect[1] >= rect[3] - h * 0.3 && w.rect[1] - rect[3] <= h * 8.0 && w.rect[2] > rect[0] - h * 2.0 && w.rect[0] < rect[2] + h * 8.0
        })
        .map(|w| (*w, w.rect[1] - rect[3]))
        .collect();
    under.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.rect[0].total_cmp(&b.0.rect[0])));
    let under = under.first().and_then(|(nearest, gap)| {
        // The line's first word that belongs to this cell.
        let first = under.iter().map(|(w, _)| *w).filter(|w| beside(&w.rect, &nearest.rect)).min_by(|a, b| a.rect[0].total_cmp(&b.rect[0]))?;
        // Another caption between the two, or in front of the value, has the better claim to it.
        let above = words.above(&first.rect).is_none_or(|w| w.rect[1] < rect[3] && w.rect[3] > rect[1]);
        let named = words.left(&first.rect).is_some_and(|(w, gap)| gap < height(&first.rect) * 3.0 && w.text.ends_with(':'));
        if !above || named {
            return None;
        }
        number_from(words, first).map(|(n, r)| (*gap, n, r, first.rect))
    });
    let nearest = match (right, under) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0.max(h) { a } else { b }),
        (a, b) => a.or(b),
    };
    nearest.map(|(_, number, revision, rect)| (number, revision, rect))
}

/// The revision nearest to a number, from a "Rev" caption close by.
fn revision_near(words: &Words, number: &[f64; 4]) -> Option<String> {
    let reach = height(number) * 30.0;
    let value = |w: &Word| {
        let text = letters(&w.text);
        let short = (1..=3).contains(&text.len()) && (has_digit(&text) || text.len() == 1);
        short.then_some(text)
    };
    words
        .0
        .iter()
        .filter(|w| {
            matches!(letters(&w.text).as_str(), "REV" | "REVISION")
                && (w.rect[0] - number[2]).abs() <= reach
                && (w.rect[1] - number[1]).abs() <= height(number) * 4.0
        })
        .filter_map(|w| {
            let h = height(&w.rect);
            let right = words.right(&w.rect).filter(|(_, gap)| *gap <= h * 3.0).and_then(|(v, _)| value(v));
            let under = || {
                let mut under: Vec<&&Word> = words
                    .0
                    .iter()
                    .filter(|v| {
                        v.rect[1] >= w.rect[3] - h * 0.3
                            && v.rect[1] - w.rect[3] <= h * 4.0
                            && v.rect[2] > w.rect[0] - h
                            && v.rect[0] < w.rect[2] + h * 3.0
                    })
                    .collect();
                under.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
                under.first().and_then(|v| value(v))
            };
            Some(((w.rect[0] - number[2]).abs(), right.or_else(under)?))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, r)| r)
}

fn in_title_block(frames: &[Frame], named: &[SheetNumber]) -> Option<SheetNumber> {
    let mut claims: Vec<Claim> = Vec::new();
    for frame in frames {
        let words = Words::of(frame);
        let (w, h) = (frame.size.0.max(1.0), frame.size.1.max(1.0));
        if !(w.is_finite() && h.is_finite()) {
            continue;
        }
        let place = |r: &[f64; 4]| {
            let (right, down) = (1.0 - r[2] / w, 1.0 - r[3] / h);
            (right < 0.35 || down < 0.3, right.max(0.0).hypot(down.max(0.0)))
        };
        let mut starts: Vec<&Word> =
            words.0.iter().filter(|w| ["DRAW", "DWG", "DRG", "SHEET", "DOC"].iter().any(|n| letters(&w.text).starts_with(n))).copied().collect();
        starts.sort_by(|a, b| place(&a.rect).1.total_cmp(&place(&b.rect).1));
        for start in starts.into_iter().take(MAX_CAPTIONS) {
            let Some((rect, weight)) = caption(&words, start) else { continue };
            let Some((number, revision, at)) = value_of(&words, &rect) else { continue };
            let (in_place, distance) = place(&at);
            let revision = revision.or_else(|| revision_near(&words, &at));
            claims.push(Claim { number, revision, rect: at, weight, in_place, distance });
        }
        // A whole ISO 19650 reference says what it is without a caption.
        let whole = |text: &str| text.split('-').count() >= 6 && text.split('-').any(|p| p.eq_ignore_ascii_case("DR"));
        for word in words.0.iter().filter(|w| whole(&w.text)).take(MAX_CAPTIONS) {
            let (number, revision) = split_revision(word.text.trim_matches(|c: char| !c.is_alphanumeric()));
            let (in_place, distance) = place(&word.rect);
            if in_place && number_like(number) {
                let revision = revision.or_else(|| revision_near(&words, &word.rect));
                claims.push(Claim { number: number.to_owned(), revision, rect: word.rect, weight: 0, in_place, distance });
            }
        }
    }
    let best = claims.iter().map(|c| (c.in_place, c.weight)).max()?;
    claims.retain(|c| (c.in_place, c.weight) == best);
    // The sheet's own number is the largest: references to other drawings are listed in small text.
    let tallest = claims.iter().map(|c| height(&c.rect)).fold(0.0, f64::max);
    claims.retain(|c| height(&c.rect) >= tallest * 0.85);
    claims.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let first = claims.first()?;
    let agreed = claims.iter().all(|c| key_of(&c.number) == key_of(&first.number));
    let chosen = if agreed { Some(first) } else { claims.iter().find(|c| named.iter().any(|n| n.key() == key_of(&c.number))) }?;
    Some(SheetNumber { number: chosen.number.clone(), revision: chosen.revision.clone(), source: NumberSource::TitleBlock })
}

#[cfg(test)]
mod tests;
