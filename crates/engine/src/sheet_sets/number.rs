//! A sheet's drawing number and revision, read from its title block, its page label, its bookmark or its file's name.
//!
//! Pure text and geometry: nothing here opens a document. A number is only given when one reading stands out. When two
//! are as good as each other there is no answer, so that a person decides instead of a guess.

use std::collections::HashMap;

/// Where a drawing number was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberSource {
    TitleBlock,
    PageLabel,
    Bookmark,
    FileName,
}

/// Why a number that was read may not be the sheet's drawing number. A person confirms such a number before anything is
/// concluded from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// It looks like only a part of a longer number.
    Unfinished,
    /// It could as well be a level, a revision or a project number.
    Weak,
    /// It is away from the caption, or in the row under an empty box: it may be another box's number.
    Apart,
    /// The title block says one thing and this other place another.
    Named(NumberSource, String),
    /// The title block gives this number too.
    Rival(String),
}

/// A sheet's drawing number, without its revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetNumber {
    pub number: String,
    pub revision: Option<String>,
    pub source: NumberSource,
    pub doubt: Option<Doubt>,
}

impl SheetNumber {
    /// What two numbers of the same sheet have in common: their runs of letters and of digits, whatever separates
    /// them (`A-201`, `A 201` and `a201`). `A-1-01` and `A-10-1` stay apart.
    pub fn key(&self) -> Vec<String> {
        key_of(&self.number)
    }
}

/// `words` with those that the text reader parted at an underscore whole again: `1234`, `_`, `ABC`.
pub(super) fn rejoin(words: Vec<Word>) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::with_capacity(words.len());
    for word in words {
        match out.last_mut() {
            // A longer run of underscores is a blank to fill in.
            Some(last)
                if (word.text == "_" || last.text.ends_with('_') && !last.text.ends_with("__"))
                    && !(word.text.starts_with("__") || last.text.ends_with("__"))
                    && beside(&last.rect, &word.rect)
                    && (word.rect[0] - last.rect[2]).abs() <= height(&last.rect).max(height(&word.rect)) * 0.15 =>
            {
                last.text.push_str(&word.text);
                last.rect = around(&last.rect, &word.rect);
            }
            _ => out.push(word),
        }
    }
    out
}

/// The box around two.
fn around(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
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
    /// Straight lines across and down the sheet, [x0, y0, x1, y1] as the words' boxes: the lines around a title block's
    /// boxes. Empty when they weren't looked at.
    pub rules: Vec<[f64; 4]>,
    /// How many quarter turns clockwise its words read on the sheet as it lies.
    pub quarter: usize,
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

/// How many sheets have to be numbered in a short style before the set's use of it says that it is one.
const MIN_STYLE: usize = 4;
/// Captions looked at on one sheet. A real sheet has a handful; the rest of a hostile page is not worth its time.
const MAX_CAPTIONS: usize = 200;
/// The most lines one number is read from.
const MAX_LINES: usize = 4;
/// The longest text read as a drawing number.
const MAX_NUMBER: usize = 60;
/// The longest label, bookmark or file name looked at.
const MAX_NAME: usize = 400;

/// Whether the lines around the title block's boxes could say more than its words do: a caption says that there is a
/// number, and none stands plainly under it or beside it.
pub(super) fn wants_rules(clues: &Clues) -> bool {
    in_title_block(clues.frames, &[]).1
}

/// The drawing number `clues` give: the title block's, else the page label's, the bookmark's or the file name's.
pub fn read_number(clues: &Clues) -> Option<SheetNumber> {
    let named = [
        (NumberSource::PageLabel, Some(clues.label)),
        (NumberSource::Bookmark, clues.bookmark),
        (NumberSource::FileName, clues.file_name.map(without_extension)),
    ]
    .into_iter()
    .filter_map(|(source, text)| {
        let (number, revision) = in_name(text?)?;
        let doubt = weak(&number).then_some(Doubt::Weak).or_else(|| partial(&number).then_some(Doubt::Unfinished));
        let plain = text?.trim_start().starts_with(number.as_str()) && has_letter(&number) || number.contains(separator);
        let plain = plain && !general(&number);
        Some((SheetNumber { number, revision, source, doubt }, plain))
    })
    .collect::<Vec<_>>();
    let Some(mut read) = in_title_block(clues.frames, &named).0 else { return named.into_iter().next().map(|(n, _)| n) };
    // Another place that plainly names the sheet has to agree: `scan_p005` and `2205 Tender` don't name one. It may give
    // the revision too: `A-101-B`.
    let revision = read.revision.as_deref().map(key_of).unwrap_or_default();
    let same = |key: &[String]| agree(key, &read.key()) || key.strip_suffix(revision.as_slice()).is_some_and(|k| agree(k, &read.key()));
    if matches!(read.doubt, None | Some(Doubt::Unfinished))
        && let Some((other, _)) = named.iter().find(|(n, plain)| *plain && n.doubt.is_none() && !same(&n.key()))
    {
        read.doubt = Some(Doubt::Named(other.source, other.number.clone()));
    }
    Some(read)
}

/// Takes back the doubt about short numbers when the set's own numbering shows that they are its style: several sheets
/// that count `C01`, `C02`, `C03`, where a revision or a project number would repeat.
pub(super) fn trust_style(numbers: &mut [&mut SheetNumber]) {
    let style = |n: &SheetNumber| {
        let digits = |part: String| if has_digit(&part) { "#".to_owned() } else { part };
        (n.source == NumberSource::TitleBlock).then(|| n.key().into_iter().map(digits).collect::<Vec<_>>())
    };
    let mut seen: HashMap<Vec<String>, HashMap<Vec<String>, usize>> = HashMap::new();
    for number in numbers.iter() {
        if let Some(style) = style(number) {
            *seen.entry(style).or_default().entry(number.key()).or_default() += 1;
        }
    }
    for number in numbers.iter_mut().filter(|n| n.doubt == Some(Doubt::Weak)) {
        let counts = style(number).and_then(|s| seen.get(&s)).is_some_and(|all| all.len() >= MIN_STYLE && all.values().all(|n| *n == 1));
        // A number that is also the sheet's revision was read from the wrong cell.
        if counts && number.revision.as_ref() != Some(&number.number) {
            number.doubt = None;
        }
    }
}

/// Whether two readings can be one sheet's: the same number, or one of them with the project's in front.
fn agree(a: &[String], b: &[String]) -> bool {
    a.ends_with(b) || b.ends_with(a)
}

/// Whether a number is so short that it may be a level, a zone or a revision: `L01`, `P02`.
fn weak(number: &str) -> bool {
    !number.contains(separator) && matches!(key_of(number).as_slice(), [a, b] if has_letter(a) && has_digit(b) && b.len() <= 2)
}

/// Whether a number looks like the start of a longer reference, `1234-ABC-XX-01-DR-A`: it stops at a word where the count
/// of the drawing should be, or after a place in a building with no type of drawing.
fn partial(number: &str) -> bool {
    let parts: Vec<&str> = number.split(separator).filter(|p| !p.is_empty()).collect();
    let [head @ .., before, last] = parts.as_slice() else { return false };
    let count = |p: &str| p.len() >= 3 && p.bytes().all(|b| b.is_ascii_digit());
    let typed = parts.iter().any(|p| drawing_type(p));
    if !has_digit(last) {
        // One letter after the count is a revision or a variant, `A-101-C`; after anything else it is a role.
        return last.chars().count() > 1 || typed && !count(before) || parts.len() >= 5 && !count(before);
    }
    let company = head.get(1).is_some_and(|p| p.chars().count() >= 3 && p.chars().all(char::is_alphabetic));
    let everywhere = parts.iter().any(|p| ["XX", "ZZ"].iter().any(|w| p.eq_ignore_ascii_case(w)));
    !typed && last.chars().count() <= 2 && !count(before) && (parts.len() >= 4 && company || parts.len() >= 3 && everywhere)
}

/// Whether a name is one a person gives any file: `Drawing-01`, `Tender-Issue-2-1`.
fn general(name: &str) -> bool {
    const WORDS: [&str; 26] = [
        "DRAWING", "DRAWINGS", "DWG", "SHEET", "PAGE", "PLAN", "PLANS", "SCAN", "SET", "PACK", "PACKAGE", "TENDER", "ISSUE", "REVIEW", "DRAFT",
        "FINAL", "COPY", "FILE", "DOCUMENT", "DOC", "PRINT", "IMAGE", "IMG", "PART", "VOLUME", "PDF",
    ];
    name.split(separator).any(|p| WORDS.iter().any(|w| p.eq_ignore_ascii_case(w)))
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
/// letter or digit joined by a hyphen (`A-201-B`, `A-201-C1`) may be part of the number, so it stays, and so does what
/// follows a bare project number: `2205-P01` and `2205-P02` are two drawings.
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
        if let Some(found) = revision(tail).filter(|_| plain && has_digit(head) && has_letter(head)) {
            // The suitability code of ISO 19650 goes with the revision.
            let head = match head.rsplit_once(separator) {
                Some((rest, code)) if has_digit(rest) && has_letter(rest) && code.len() == 2 && code.starts_with(['S', 's']) && has_digit(code) => {
                    rest
                }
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
    // "Rev-P02", "Job-1234": another caption with its value.
    let named = text.split(separator).next().is_some_and(other_caption);
    // "3/20" counts sheets.
    let count = text.split_once('/').is_some_and(|(n, of)| {
        let short = |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        short(n) && short(of) && n.parse::<u16>().ok() <= of.parse::<u16>().ok()
    });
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
    !paper && !date && !named && !count
}

/// Whether a word is the caption of something else in a title block, whose value is no drawing number.
fn other_caption(word: &str) -> bool {
    const OTHERS: [&str; 21] = [
        "REV",
        "REVISION",
        "REVISIONS",
        "JOB",
        "PROJECT",
        "PROJ",
        "CONTRACT",
        "SCALE",
        "SCALES",
        "STATUS",
        "SUITABILITY",
        "DATE",
        "DATED",
        "SIZE",
        "DRAWN",
        "CHECKED",
        "CHKD",
        "APPROVED",
        "ISSUE",
        "ISSUED",
        "PURPOSE",
    ];
    OTHERS.contains(&letters(word).as_str())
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
    if let Some(whole) = whole_reference(&text) {
        return Some(whole);
    }
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '_' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ':' | ';'))
        .filter(|t| !t.is_empty())
        .collect();
    // (its place, the number, the revision joined to it)
    let mut found: Vec<(usize, String, Option<String>)> = Vec::new();
    let mut revisions: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    // The word before was another caption: what follows is its value.
    let mut other = false;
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
        } else if other_caption(word) || (other && word.eq_ignore_ascii_case("no")) {
            other = true;
            i += 1;
            continue;
        } else if !other {
            let (number, r) = split_revision(without_title(word));
            // "Proposed plan L01", "Block B2 zone C4": in the middle of a title they name a part of the building.
            let place = i > 0 && (weak(number) || number.starts_with(|c: char| c.is_ascii_digit()) && !number.contains(separator));
            if number_like(number) && has_letter(number) && !place && !(number.len() == word.len() && ordinal(number)) {
                found.push((i, number.to_owned(), r));
            }
        }
        other = false;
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

/// The first word of a name that is a whole reference written with underscores, as `1234_ABC_XX_01_DR_A_1001_P02`. With
/// fewer parts an underscore may as well stand before a title or a revision.
fn whole_reference(text: &str) -> Option<(String, Option<String>)> {
    text.split_whitespace().filter(|w| w.contains('_') && !w.contains('-')).find_map(|word| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        let (number, revision) = split_revision(without_title(word));
        let parts: Vec<&str> = number.split('_').collect();
        let whole = parts.len() >= 5 && parts.iter().any(|p| drawing_type(p)) && parts.last().is_some_and(|p| has_digit(p));
        (whole && number_like(number)).then(|| (number.to_owned(), revision))
    })
}

/// The part of a full reference that says it is a drawing, a sketch or a model's sheet.
fn drawing_type(part: &str) -> bool {
    ["DR", "SK", "M2", "M3", "SH"].iter().any(|t| part.eq_ignore_ascii_case(t))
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
    doubt: Option<Doubt>,
    rect: [f64; 4],
    weight: u8,
    /// Whether it is where title blocks are: along the right or the bottom edge.
    in_place: bool,
    /// It isn't under or beside its caption, and no line around them says that they are in one box.
    apart: bool,
    /// How far from the sheet's bottom right corner, as a share of its size.
    distance: f64,
}

/// A number as it stands in a title block.
struct Reading {
    number: String,
    revision: Option<String>,
    doubt: Option<Doubt>,
}

/// A word without the punctuation around it, its hyphens kept. `(PL)100` is `PL-100`.
fn clean(text: &str) -> String {
    if let Some((kind, count)) = text.strip_prefix('(').and_then(|t| t.split_once(')'))
        && (1..=4).contains(&kind.chars().count())
        && kind.chars().all(char::is_alphabetic)
        && count.starts_with(|c: char| c.is_ascii_digit() || separator(c))
    {
        return format!("{kind}-{}", clean(count).trim_start_matches(separator));
    }
    text.trim_matches(|c: char| !matches!(c, '-' | '_') && !c.is_alphanumeric()).to_owned()
}

/// What could be a number, or a part of one, on one line.
struct Line {
    text: String,
    revision: Option<String>,
    rect: [f64; 4],
    /// Nothing else follows it on the line, as a title's words would.
    whole: bool,
}

/// The words that start at `first`, joined up to a revision or to text that doesn't belong. `None` when it counts sheets.
fn joined_words(words: &Words, first: &Word) -> Option<Line> {
    let mut line = Line { text: clean(&first.text), revision: None, rect: first.rect, whole: true };
    let run = words.run(first, height(&first.rect) * 1.2);
    let mut skip = 1;
    // "2205 PL 100": a project, a type of drawing and a count.
    if let [_, (kind, _), (count, _), ..] = run.as_slice() {
        let (kind, counted) = (clean(&kind.text), clean(&count.text));
        let digits = |s: &str, least: usize| s.len() >= least && s.bytes().all(|b| b.is_ascii_digit());
        let typed = (1..=3).contains(&kind.len()) && kind.bytes().all(|b| b.is_ascii_uppercase());
        if digits(&line.text, 3) && typed && !["OF", "NO", "REV"].contains(&kind.as_str()) && digits(&counted, 2) {
            line.text = format!("{}-{kind}-{counted}", line.text);
            line.rect = around(&line.rect, &count.rect);
            skip = 3;
        }
    }
    for (word, _) in run.iter().skip(skip) {
        let next = clean(&word.text);
        if next.is_empty() && !word.text.contains('/') {
            break;
        }
        if next.eq_ignore_ascii_case("of") {
            return None;
        }
        let open = line.text.ends_with(separator) || next.starts_with(separator) || next.is_empty();
        if open {
            line.text.push_str(if next.is_empty() { "/" } else { &next });
        } else if let Some(r) = revision(&next).filter(|_| has_digit(&line.text)) {
            line.revision = Some(r);
            break;
        } else if !has_digit(&line.text) && line.text.chars().count() <= 3 && has_digit(&next) {
            line.text = format!("{}-{next}", line.text);
        } else {
            line.whole = matches!(letters(&next).as_str(), "REV" | "REVISION");
            break;
        }
        line.rect = around(&line.rect, &word.rect);
    }
    Some(line)
}

/// The first word of the next line of the cell that `of` is in, when it is set in the same size and isn't what another
/// caption names, and the gap to it as a share of the text's height.
fn next_line<'a>(words: &Words<'a>, of: &[f64; 4]) -> Option<(&'a Word, f64)> {
    let h = height(of);
    let below = |w: &&&Word| {
        let gap = w.rect[1] - of[3];
        (-0.3 * h..=2.5 * h).contains(&gap) && w.rect[0] < of[2] + h && w.rect[2] > of[0] - h && !beside(of, &w.rect)
    };
    let nearest = words.0.iter().filter(below).min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))?;
    if (height(&nearest.rect) - h).abs() > h * 0.2 {
        return None;
    }
    let mut first = *nearest;
    while let Some((left, _)) = words.left(&first.rect).filter(|(w, gap)| *gap <= h * 1.2 && w.rect[0] < first.rect[0]) {
        first = left;
    }
    (!has_caption(words, first)).then(|| (first, (nearest.rect[1] - of[3]) / h))
}

/// Whether the text to the left of `value` names it as something else: "Job No.  1234".
fn has_caption(words: &Words, value: &Word) -> bool {
    let h = height(&value.rect);
    let mut at = value;
    let mut reach = h * 15.0;
    for _ in 0..4 {
        let Some((left, _)) = words.left(&at.rect).filter(|(w, gap)| *gap <= reach && w.rect[0] < at.rect[0]) else { return false };
        let text = letters(&left.text);
        if left.text.ends_with(':')
            || other_caption(&text)
            || ["NO", "NUMBER", "NR", "REF", "TITLE", "CLIENT", "BY", "SHEET"].contains(&text.as_str())
        {
            return true;
        }
        (at, reach) = (left, h * 1.2);
    }
    false
}

/// Whether `text` is a whole reference by its parts: a type of drawing after where it is, and a count at the end.
fn reference(text: &str) -> bool {
    let parts: Vec<&str> = text.split(separator).collect();
    let short = parts.iter().all(|p| (1..=6).contains(&p.chars().count()) && p.chars().all(char::is_alphanumeric));
    let typed = parts.iter().skip(2).rev().skip(1).any(|p| drawing_type(p));
    (5..=9).contains(&parts.len()) && short && typed && parts.last().is_some_and(|p| has_digit(p))
}

/// Whether two lines of a cell are set from the same left edge, middle or right edge.
fn aligned(a: &[f64; 4], b: &[f64; 4]) -> bool {
    let near = height(a) * 1.5;
    (a[0] - b[0]).abs() <= near || (a[2] - b[2]).abs() <= near || ((a[0] + a[2]) - (b[0] + b[2])).abs() <= near * 2.0
}

/// The number that starts at `first`: its words joined, over as many lines as it takes.
fn number_from(words: &Words, first: &Word) -> Option<Reading> {
    let Line { mut text, revision: mut found, mut rect, .. } = joined_words(words, first)?;
    // The next box's revision may be as close to the first line as the last one's own: the number goes on all the same.
    let beside_it = if partial(&text) || text.ends_with(separator) { found.take() } else { None };
    let mut doubt = None;
    let mut below: Vec<(Line, f64)> = Vec::new();
    while below.len() + 1 < MAX_LINES
        && below.last().is_none_or(|(line, _)| line.revision.is_none())
        && let Some((word, gap)) = next_line(words, below.last().map_or(&rect, |(line, _)| &line.rect))
        && let Some(line) = joined_words(words, word)
    {
        below.push((line, gap));
    }
    let mut below = below.into_iter().peekable();
    while found.is_none()
        && let Some((line, gap)) = below.next()
    {
        let part = line.text.trim_matches(separator);
        let open = text.ends_with(separator) || line.text.starts_with(separator);
        let joined = |more: &str| format!("{}-{}", text.trim_end_matches(separator), more.trim_start_matches(separator));
        if open && ((line.whole && (number_like(part) || short_parts(&line.text))) || reference(&joined(&line.text))) {
            text =
                if text.ends_with(separator) { format!("{text}{}", line.text.trim_start_matches(separator)) } else { format!("{text}{}", line.text) };
            (found, rect) = (line.revision, line.rect);
            continue;
        }
        if !line.whole || !aligned(&rect, &line.rect) {
            break;
        }
        // "DR-A-1001" under "1234-ABC-XX-01", with no hyphen at either end: lines that only together make a reference.
        // One that starts with the project is a reference of its own: the next of a list.
        let own = |t: &str| reference(t) && t.split(separator).count() >= 6;
        if !reference(&text) && !own(part) {
            let mut all = joined(&line.text);
            let mut revised = line.revision.clone();
            while !reference(&all)
                && revised.is_none()
                && let Some((next, _)) = below.next_if(|(next, _)| next.whole && !own(&next.text))
            {
                all = format!("{}-{}", all.trim_end_matches(separator), next.text.trim_start_matches(separator));
                revised = next.revision;
            }
            if reference(&all) {
                (text, found) = (all, revised);
                break;
            }
        }
        if revision(&line.text).is_some() {
            found = revision(&line.text);
        } else if number_like(part) && gap <= 1.0 {
            // Another number of the same size: the rest of this one, or the next in a list.
            doubt = Some(Doubt::Unfinished);
        }
        break;
    }
    if text.ends_with(separator) {
        doubt = Some(Doubt::Unfinished);
    }
    if !has_digit(&text) || text.chars().filter(|c| c.is_alphanumeric()).count() < 5 {
        // A cell for each part of the reference: project, originator, volume, level, type, role, number.
        let cells: Vec<String> = words
            .run(first, height(&first.rect) * 12.0)
            .iter()
            .map(|(w, _)| clean(&w.text))
            .take_while(|t| t.chars().count() <= 8 && !t.is_empty() && t.chars().all(char::is_alphanumeric))
            .collect();
        if cells.len() >= 5 && cells.iter().skip(4).any(|c| has_digit(c)) && cells.iter().any(|c| drawing_type(c)) {
            text = cells.join("-");
        }
    }
    let text = text.trim_matches(separator);
    let (number, joined) = split_revision(text);
    let shaped = revision(number).is_some();
    let revision = joined.or(found).or(beside_it);
    if !number_like(number) {
        return None;
    }
    // "2205 P01" is drawing 2205 in revision P01, or drawing P01 of project 2205.
    let bare = !has_letter(number)
        && revision.as_deref().is_some_and(|r| r.starts_with(['P', 'C', 'T']) && r.len() > 1)
        && !text.to_ascii_uppercase().contains("REV");
    // "1234-A" is a project's number and a role as well as sheet 1234 A.
    let role =
        matches!(number.split(separator).collect::<Vec<_>>().as_slice(), [n, a] if n.len() >= 4 && !has_letter(n) && a.len() == 1 && has_letter(a));
    let doubt = doubt.or_else(|| partial(number).then_some(Doubt::Unfinished)).or_else(|| (bare || role || shaped).then_some(Doubt::Weak));
    Some(Reading { number: number.to_owned(), revision, doubt })
}

/// Whether a line could be the middle of a number: `XX`, `XX-01-DR-`.
fn short_parts(text: &str) -> bool {
    text.contains(separator) && text.split(separator).all(|p| p.chars().count() <= 6 && p.chars().all(char::is_alphanumeric))
}

/// The first word of what stands right over the caption at `rect`, in larger text, among the words that `own` allows.
fn over<'a>(words: &Words<'a>, rect: &[f64; 4], own: &dyn Fn(&Word) -> bool) -> Option<&'a Word> {
    let h = height(rect);
    let away = |w: &Word| rect[1] - w.rect[3];
    let near = |w: &Word| {
        (-0.3 * h..=4.0 * h).contains(&away(w))
            && height(&w.rect) >= h * 1.2
            && w.rect[2] > rect[0] - h * 2.0
            && w.rect[0] < rect[2] + h * 40.0
            && own(w)
    };
    let first_of = |line: &[f64; 4], allowed: &dyn Fn(&Word) -> bool| {
        words.0.iter().filter(|w| allowed(w) && beside(line, &w.rect)).min_by(|a, b| a.rect[0].total_cmp(&b.rect[0])).copied()
    };
    let nearest = words.0.iter().filter(|w| near(w)).min_by(|a, b| away(a).total_cmp(&away(b)))?;
    let mut first = first_of(&nearest.rect, &near)?;
    // A number on more than one line: its first.
    for _ in 1..MAX_LINES {
        let tall = height(&first.rect);
        let line = |w: &Word| {
            let gap = first.rect[1] - w.rect[3];
            (-0.3 * tall..=0.9 * tall).contains(&gap) && (height(&w.rect) - tall).abs() <= tall * 0.2 && w.rect[2] > rect[0] - h * 2.0 && own(w)
        };
        let Some(higher) = words.0.iter().filter(|w| line(w) && w.rect[0] < first.rect[2] + tall).max_by(|a, b| a.rect[3].total_cmp(&b.rect[3]))
        else {
            break;
        };
        let Some(start) = first_of(&higher.rect, &line).filter(|w| !has_caption(words, w)) else { break };
        first = start;
    }
    Some(first)
}

/// The rows of captions that a title block is made of, and for each whether it is under its values (`Some(true)`), over
/// them, or neither plainly.
fn caption_rows(words: &Words) -> Vec<([f64; 4], Option<bool>)> {
    const NAMES: [&str; 9] = ["TITLE", "CLIENT", "DRAWING", "DWG", "DRG", "SHEET", "DOCUMENT", "CAD", "FILE"];
    let mut out: Vec<([f64; 4], Option<bool>)> = Vec::new();
    let captions = words.0.iter().filter(|w| other_caption(&w.text) || NAMES.contains(&letters(&w.text).as_str())).take(MAX_CAPTIONS * 2);
    let starting = captions.filter(|w| words.left(&w.rect).is_none_or(|(_, gap)| gap >= height(&w.rect) * 0.8));
    for word in starting {
        let same = |r: &[f64; 4]| beside(r, &word.rect) && (height(r) - height(&word.rect)).abs() <= height(r) * 0.2;
        match out.iter_mut().find(|(r, _)| same(r)) {
            Some((r, _)) => *r = [r[0].min(word.rect[0]), r[1], r[2].max(word.rect[2]), r[3]],
            None => out.push((word.rect, None)),
        }
    }
    for (row, under) in &mut out {
        let h = height(row);
        let value = |w: &&&Word| height(&w.rect) >= h * 1.2 && w.rect[2] > row[0] - h && w.rect[0] < row[2] + h * 20.0 && !beside(row, &w.rect);
        let nearest = |gap: &dyn Fn(&Word) -> f64| {
            words.0.iter().filter(value).map(|w| gap(w)).filter(|g| (-0.3 * h..=8.0 * h).contains(g)).min_by(f64::total_cmp)
        };
        let above = nearest(&|w| row[1] - w.rect[3]).map(|g| g.max(h * 0.2));
        let below = nearest(&|w| w.rect[1] - row[3]).map(|g| g.max(h * 0.2));
        *under = match (above, below) {
            (Some(a), b) if b.is_none_or(|b| a * 1.5 < b) => Some(true),
            (a, Some(b)) if a.is_none_or(|a| b * 1.5 < a) => Some(false),
            _ => None,
        };
    }
    out
}

/// Whether the caption at `rect` is under its value, as the captions around it are.
fn under_its_value(rows: &[([f64; 4], Option<bool>)], rect: &[f64; 4]) -> bool {
    let near = |r: &[f64; 4]| (r[1] - rect[1]).abs() <= height(rect) * 60.0 && (r[0] - rect[0]).abs() <= height(rect) * 120.0;
    let say = |what: bool| rows.iter().filter(|(r, under)| near(r) && *under == Some(what)).count();
    let own = rows.iter().find(|(r, _)| beside(r, rect)).and_then(|(_, under)| *under);
    own != Some(false) && say(true) >= 2 && say(true) > say(false)
}

/// The number the caption at `rect` is for, where it is, and whether it is apart from the caption with nothing to say
/// that they belong together: the lines around the boxes, when they weren't looked at, could.
fn value_of(words: &Words, rules: &[[f64; 4]], rect: &[f64; 4], under_values: bool) -> Option<(Reading, [f64; 4], bool)> {
    let h = height(rect);
    let right = words.right(rect).filter(|(w, gap)| *gap <= h * 12.0 && letters(&w.text) != "OF");
    let right =
        right.filter(|(w, _)| has_digit(&w.text) || letters(&w.text).len() <= 3).and_then(|(w, gap)| number_from(words, w).map(|n| (gap, n, w.rect)));
    // Where the next box's caption starts, on the same line: what is under or after it is that one's.
    let next = words.0.iter().filter(|w| beside(rect, &w.rect) && w.rect[0] > rect[2] + h * 1.2).map(|w| w.rect[0]).min_by(f64::total_cmp);
    let own = |w: &Word| next.is_none_or(|x| w.rect[0] < x - h * 0.5);
    if under_values {
        // What is below is the next row's.
        let bounds = box_around(rules, rect);
        let first = over(words, rect, &|w| own(w) && bounds.is_none_or(|b| w.rect[0] >= b[0] - h && w.rect[2] <= b[2] + h))?;
        return number_from(words, first).map(|n| (n, first.rect, false));
    }
    let below = |w: &Word| w.rect[1] - rect[3];
    let first_of = |under: &dyn Fn(&Word) -> bool| {
        let nearest = words.0.iter().filter(|w| under(w)).min_by(|a, b| below(a).total_cmp(&below(b)))?;
        // The line's first word that belongs to this cell.
        words.0.iter().filter(|w| under(w) && beside(&w.rect, &nearest.rect)).min_by(|a, b| a.rect[0].total_cmp(&b.rect[0])).copied()
    };
    let bounds = box_around(rules, rect);
    let inside = |b: &[f64; 4], w: &Word| {
        let (x, y) = ((w.rect[0] + w.rect[2]) / 2.0, (w.rect[1] + w.rect[3]) / 2.0);
        x > b[0] && x < b[2] && y > b[1] && y < b[3]
    };
    let in_box = bounds.and_then(|b| first_of(&|w| below(w) >= -h * 0.3 && inside(&b, w) && own(w)));
    let under = in_box
        .or_else(|| {
            // How far a box may reach when no lines show it.
            let reach = if bounds.is_some() { 8.0 } else { 40.0 };
            let over = |w: &Word| bounds.is_none_or(|b| (b[0]..=b[2]).contains(&((w.rect[0] + w.rect[2]) / 2.0)));
            first_of(&|w| {
                over(w) && (-h * 0.3..=h * 8.0).contains(&below(w)) && w.rect[2] > rect[0] - h * 2.0 && w.rect[0] < rect[2] + h * reach && own(w)
            })
        })
        .and_then(|first| {
            // Another caption between the two, or in front of the value, has the better claim to it.
            let above = words.above(&first.rect).filter(|w| !(w.rect[1] < rect[3] && w.rect[3] > rect[1]));
            let higher = above.is_some_and(|w| w.rect[3] <= rect[1] + h * 0.3);
            if above.is_some() && !higher || words.left(&first.rect).is_some_and(|(w, gap)| gap < height(&first.rect) * 3.0 && w.text.ends_with(':'))
            {
                return None;
            }
            let apart = in_box.is_none() && (higher || first.rect[0] >= rect[2] + h * 8.0);
            // Its own box is there and holds nothing, or it is smaller than what names it.
            if apart && (bounds.is_some() || height(&first.rect) < h || above.is_some_and(|w| other_caption(&w.text))) {
                return None;
            }
            let mut read = number_from(words, first)?;
            // Figures may as well be the project's number, in a box without a caption.
            if apart && !has_letter(&read.number) {
                read.doubt = read.doubt.or(Some(Doubt::Apart));
            }
            // Its box is there, large enough for a number, and holds none; or without lines, it is a whole row further down.
            let next_row = in_box.is_none()
                && match bounds {
                    Some(b) => b[3] - rect[3] >= height(&first.rect) * 0.7,
                    None => below(first) > (h * 3.0).max(height(&first.rect)),
                };
            if next_row {
                read.doubt = read.doubt.or(Some(Doubt::Apart));
            }
            Some((below(first), read, first.rect, apart || in_box.is_none() && below(first) > h * 1.5))
        });
    match (right, under) {
        (Some((gap, ..)), Some((under, read, at, apart))) if gap > under.max(h) => Some((read, at, apart)),
        (Some((_, read, at)), _) => Some((read, at, false)),
        (None, under) => under.map(|(_, read, at, apart)| (read, at, apart)),
    }
}

/// The part of a full reference that a caption names, by its place in it: project, originator, zone, level, type, role
/// and number.
fn part_of(caption: &str) -> Option<usize> {
    const PARTS: [&[&str]; 7] = [
        &["PROJECT", "PROJ"],
        &["ORIG", "COMPANY"],
        &["ZONE", "VOL", "FUNCTION", "SYSTEM"],
        &["LEVEL", "LOCATION", "LVL", "SPATIAL"],
        &["TYPE", "FORM"],
        &["ROLE", "DISC"],
        &["NUMBER", "NO", "NUM", "NR", "SEQ"],
    ];
    let text = letters(caption);
    PARTS.iter().position(|names| names.iter().any(|name| text.starts_with(name)))
}

/// The references set in a row of boxes, each part under or over a caption of its own.
fn in_parts(words: &Words) -> impl Iterator<Item = (String, [f64; 4])> {
    let starts = words.0.iter().filter(|w| part_of(&w.text) == Some(1)).take(MAX_CAPTIONS);
    starts.filter_map(|start| {
        let h = height(&start.rect);
        let mut line: Vec<&Word> = words.0.iter().filter(|w| beside(&start.rect, &w.rect)).copied().collect();
        line.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        let at = line.iter().position(|w| w.rect == start.rect)?;
        let from = line.get(..at)?.iter().rposition(|w| part_of(&w.text) == Some(0))?;
        // The captions with their places, and where the last one's box ends at the latest.
        let mut captions: Vec<(usize, [f64; 4])> = Vec::new();
        let mut end = f64::INFINITY;
        for word in line.iter().skip(from) {
            let last = captions.last().map(|(part, _)| *part);
            match part_of(&word.text) {
                Some(6) if last.is_none_or(|l| l < 4) => {}
                Some(part) if last.is_none_or(|l| part > l) => captions.push((part, word.rect)),
                None if last == Some(6) => {
                    end = word.rect[0];
                    break;
                }
                _ => {}
            }
        }
        let (first, last) = (captions.first()?.1, captions.last().filter(|(part, _)| *part == 6)?.1);
        if captions.len() < 6 {
            return None;
        }
        let widest = captions.windows(2).filter_map(|w| Some(w.last()?.1[0] - w.first()?.1[0])).fold(0.0, f64::max);
        let end = end.min(last[0] + widest);
        let middle = |w: &Word| (w.rect[0] + w.rect[2]) / 2.0;
        let cells = |under: bool| {
            let away = |w: &Word| if under { w.rect[1] - first[3] } else { first[1] - w.rect[3] };
            let near =
                |w: &&&Word| (-0.3 * h..=6.0 * h).contains(&away(w)) && middle(w) > first[0] - h && middle(w) < end && !beside(&first, &w.rect);
            let nearest = words.0.iter().filter(near).min_by(|a, b| away(a).total_cmp(&away(b)))?;
            let mut parts: Vec<String> = vec![String::new(); captions.len()];
            let mut rect = nearest.rect;
            for word in words.0.iter().filter(near).filter(|w| beside(&nearest.rect, &w.rect)) {
                let text = word.text.trim_matches(|c: char| !c.is_alphanumeric());
                let cell = captions.iter().rposition(|(_, r)| r[0] - h <= middle(word))?;
                let part = parts.get_mut(cell).filter(|_| !text.is_empty());
                let Some(part) = part else { continue };
                if !part.is_empty() {
                    return None;
                }
                part.push_str(text);
                rect = around(&rect, &word.rect);
            }
            let number = parts.join("-");
            (parts.iter().all(|p| !p.is_empty()) && reference(&number) && number_like(&number)).then_some((number, rect))
        };
        cells(true).or_else(|| cells(false))
    })
}

/// The box that the lines `rules` draw around the caption at `rect`.
fn box_around(rules: &[[f64; 4]], rect: &[f64; 4]) -> Option<[f64; 4]> {
    let h = height(rect);
    let (x, y) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let down = || rules.iter().filter(|r| r[2] - r[0] < 1.0 && r[1] <= y && r[3] >= y).map(|r| r[0]);
    let across = || rules.iter().filter(|r| r[3] - r[1] < 1.0 && r[0] <= x && r[2] >= x).map(|r| r[1]);
    let before = |all: &mut dyn Iterator<Item = f64>, edge: f64| all.filter(|v| *v <= edge + h * 0.3).max_by(f64::total_cmp);
    let after = |all: &mut dyn Iterator<Item = f64>, edge: f64| all.filter(|v| *v >= edge - h * 0.3).min_by(f64::total_cmp);
    let found = [before(&mut down(), rect[0])?, before(&mut across(), rect[1])?, after(&mut down(), rect[2])?, after(&mut across(), rect[3])?];
    // The sheet's border or the plan's walls are no box of a title block.
    (found[2] - found[0] <= h * 100.0 && height(&found) <= h * 30.0).then_some(found)
}

/// The revision nearest to a number, from a "Rev" caption close by.
fn revision_near(words: &Words, number: &[f64; 4], under_values: bool) -> Option<String> {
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
            if under_values {
                return Some(((w.rect[0] - number[2]).abs(), over(words, &w.rect, &|v| v.rect[0] < w.rect[2] + h * 12.0).and_then(value)?));
            }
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

/// The drawing's title, from the "Drawing title" cell of a title block.
pub(super) fn title(frame: &Frame) -> Option<String> {
    let words = Words::of(frame);
    let rows = caption_rows(&words);
    let captions = words.0.iter().filter_map(|w| {
        let kind = |t: &str| matches!(t, "DRAWING" | "DWG" | "DRG" | "SHEET");
        let text = letters(&w.text);
        let before = words.left(&w.rect).filter(|(_, gap)| *gap <= height(&w.rect) * 1.2).map(|(w, _)| (letters(&w.text), w.rect));
        match (text.strip_suffix("TITLE")?, before) {
            ("", None) => Some(w.rect),
            ("", Some((kind_of, rect))) if kind(&kind_of) => Some(around(&rect, &w.rect)),
            (kind_of, _) if kind(kind_of) => Some(w.rect),
            _ => None,
        }
    });
    captions.take(MAX_CAPTIONS).find_map(|caption| {
        let h = height(&caption);
        let right = words.right(&caption).filter(|(_, gap)| *gap <= h * 6.0).map(|(w, _)| w);
        let under = |w: &&&Word| {
            let gap = w.rect[1] - caption[3];
            (-0.3 * h..=6.0 * h).contains(&gap) && w.rect[2] > caption[0] - h && w.rect[0] < caption[2] + h * 6.0
        };
        let order = |a: &&&Word, b: &&&Word| (a.rect[1] - b.rect[1]).total_cmp(&0.0).then(a.rect[0].total_cmp(&b.rect[0]));
        let mut line = if under_its_value(&rows, &caption) { over(&words, &caption, &|_| true) } else { right }
            .or_else(|| words.0.iter().filter(under).min_by(order).copied());
        let mut said: Vec<&str> = Vec::new();
        for _ in 0..3 {
            let Some(first) = line else { break };
            let run = words.run(first, height(&first.rect) * 1.2);
            said.extend(run.iter().map(|(w, _)| w.text.as_str()));
            let all = run.iter().fold(first.rect, |all, (w, _)| around(&all, &w.rect));
            line = next_line(&words, &all).filter(|(_, gap)| *gap <= 1.2).map(|(w, _)| w);
        }
        let title = said.join(" ");
        has_letter(&title).then_some(title)
    })
}

/// The number in the title block, and whether the lines around its boxes could say more than was read.
fn in_title_block(frames: &[Frame], named: &[(SheetNumber, bool)]) -> (Option<SheetNumber>, bool) {
    let mut claims: Vec<Claim> = Vec::new();
    // What the best caption without a number says.
    let mut unread = 0;
    for frame in frames {
        let words = Words::of(frame);
        let rows = caption_rows(&words);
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
            let under_values = under_its_value(&rows, &rect);
            let Some((Reading { number, revision, doubt }, at, apart)) = value_of(&words, &frame.rules, &rect, under_values) else {
                if place(&rect).0 {
                    unread = unread.max(weight);
                }
                continue;
            };
            let (in_place, distance) = place(&at);
            // "2205-100" and "P02" side by side are two boxes when a caption says that the second is the revision.
            let near = revision_near(&words, &at, under_values);
            let settled = doubt == Some(Doubt::Weak) && near.is_some() && near == revision && number.contains(separator) && !has_letter(&number);
            let doubt = doubt.filter(|_| !settled);
            let revision = revision.or(near);
            claims.push(Claim { number, revision, doubt, rect: at, weight, in_place, apart, distance });
        }
        claims.extend(in_parts(&words).map(|(number, rect)| {
            let (in_place, distance) = place(&rect);
            Claim { number, revision: revision_near(&words, &rect, false), doubt: None, rect, weight: 2, in_place, apart: false, distance }
        }));
        // A whole ISO 19650 reference says what it is without a caption.
        let whole = |text: &str| text.split(['-', '_']).count() >= 6 && text.split(['-', '_']).any(|p| p.eq_ignore_ascii_case("DR"));
        for word in words.0.iter().filter(|w| whole(&w.text)).take(MAX_CAPTIONS) {
            let (number, revision) = split_revision(word.text.trim_matches(|c: char| !c.is_alphanumeric()));
            let (in_place, distance) = place(&word.rect);
            if in_place && number_like(number) {
                let revision = revision.or_else(|| revision_near(&words, &word.rect, false));
                let doubt = partial(number).then_some(Doubt::Unfinished);
                claims.push(Claim { number: number.to_owned(), revision, doubt, rect: word.rect, weight: 0, in_place, apart: false, distance });
            }
        }
    }
    let chosen = chosen(claims, named);
    let wanted = chosen.as_ref().map_or(unread > 0, |(claim, _)| claim.apart || unread > claim.weight);
    let number = chosen.map(|(claim, doubt)| SheetNumber { number: claim.number, revision: claim.revision, source: NumberSource::TitleBlock, doubt });
    (number, wanted)
}

/// The claim that stands out, and the doubt there is about it.
fn chosen(mut claims: Vec<Claim>, named: &[(SheetNumber, bool)]) -> Option<(Claim, Option<Doubt>)> {
    let best = claims.iter().map(|c| (c.in_place, c.weight)).max()?;
    let others: Vec<(String, f64)> =
        claims.iter().filter(|c| c.in_place && (c.in_place, c.weight) != best).map(|c| (c.number.clone(), height(&c.rect))).collect();
    claims.retain(|c| (c.in_place, c.weight) == best);
    // The sheet's own number is the largest: references to other drawings are listed in small text.
    let tallest = claims.iter().map(|c| height(&c.rect)).fold(0.0, f64::max);
    claims.retain(|c| height(&c.rect) >= tallest * 0.85);
    claims.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let first = key_of(&claims.first()?.number);
    let agreed = claims.iter().all(|c| key_of(&c.number) == first);
    let chosen = claims.into_iter().find(|c| agreed || named.iter().any(|(n, _)| n.key() == key_of(&c.number)))?;
    // A sheet number and a drawing number in one title block, each as large as the other: either may be the one.
    let key = key_of(&chosen.number);
    // "1" or "01" under "Sheet No." counts the sheets, however large it is, when the drawing number is more than figures.
    let full = chosen.weight > 1 && (has_letter(&chosen.number) || chosen.number.contains(separator));
    let counts = |number: &str| full && number.len() <= 3 && number.bytes().all(|b| b.is_ascii_digit());
    let rival = others
        .into_iter()
        .find(|(number, tall)| *tall >= tallest * 0.85 && !counts(number) && !agree(&key_of(number), &key) && !key.starts_with(&key_of(number)));
    let doubt = chosen.doubt.clone().or_else(|| rival.map(|(number, _)| Doubt::Rival(number)));
    Some((chosen, doubt))
}

#[cfg(test)]
mod tests;
