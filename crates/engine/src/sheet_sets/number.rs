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

/// Why a number that was read may not be the sheet's drawing number. A person confirms such a number before anything is
/// concluded from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// It seems to go on on another line that could not be read with it.
    Unfinished,
    /// It could as well be a level, a revision or a project number.
    Weak,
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
/// The most lines one number is read from.
const MAX_LINES: usize = 4;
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
    .filter_map(|(source, text)| {
        let (number, revision) = in_name(text?)?;
        let doubt = weak(&number).then_some(Doubt::Weak);
        let plain = text?.trim_start().starts_with(number.as_str()) && has_letter(&number) || number.contains(separator);
        Some((SheetNumber { number, revision, source, doubt }, plain))
    })
    .collect::<Vec<_>>();
    let Some(mut read) = in_title_block(clues.frames, &named) else { return named.into_iter().next().map(|(n, _)| n) };
    // Another place that plainly names the sheet has to agree: `scan_p005` and `2205 Tender` don't name one.
    if read.doubt.is_none()
        && let Some((other, _)) = named.iter().find(|(n, plain)| *plain && n.doubt.is_none() && !agree(&n.key(), &read.key()))
    {
        read.doubt = Some(Doubt::Named(other.source, other.number.clone()));
    }
    Some(read)
}

/// Whether two readings can be one sheet's: the same number, or one of them with the project's in front.
fn agree(a: &[String], b: &[String]) -> bool {
    a.ends_with(b) || b.ends_with(a)
}

/// Whether a number is so short that it may be a level, a zone or a revision: `L01`, `P02`.
fn weak(number: &str) -> bool {
    !number.contains(separator) && matches!(key_of(number).as_slice(), [a, b] if has_letter(a) && has_digit(b) && b.len() <= 2)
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
    !paper && !date && !named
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
    /// How far from the sheet's bottom right corner, as a share of its size.
    distance: f64,
}

/// A number as it stands in a title block.
struct Reading {
    number: String,
    revision: Option<String>,
    doubt: Option<Doubt>,
}

/// A word without the punctuation around it, its hyphens kept.
fn clean(text: &str) -> String {
    text.trim_matches(|c: char| !matches!(c, '-' | '_') && !c.is_alphanumeric()).to_owned()
}

/// The words that start at `first`, joined up to a revision or to text that doesn't belong. `None` when it counts sheets.
fn joined_words(words: &Words, first: &Word) -> Option<(String, Option<String>)> {
    let mut text = clean(&first.text);
    let mut found = None;
    let run = words.run(first, height(&first.rect) * 1.2);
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
    Some((text, found))
}

/// The first word of the line right under `of`, set in the same size and from the same edge: where a long number goes on.
fn next_line<'a>(words: &Words<'a>, of: &Word) -> Option<&'a Word> {
    let h = height(&of.rect);
    words
        .0
        .iter()
        .filter(|w| {
            let gap = w.rect[1] - of.rect[3];
            (-0.3 * h..=h).contains(&gap) && (height(&w.rect) - h).abs() <= h * 0.2 && (w.rect[0] - of.rect[0]).abs() <= h * 1.5
        })
        .min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))
        .copied()
}

/// The number that starts at `first`: its words joined, over as many lines as it takes.
fn number_from(words: &Words, first: &Word) -> Option<Reading> {
    if other_caption(&first.text) {
        return None;
    }
    let (mut text, mut found) = joined_words(words, first)?;
    let mut doubt = None;
    let mut line = first;
    for _ in 1..MAX_LINES {
        let open = text.ends_with(separator);
        let next = next_line(words, line).filter(|_| found.is_none());
        let more = next.and_then(|w| Some((w, joined_words(words, w)?)));
        let Some((word, (more, revised))) = more.filter(|(_, (t, _))| number_like(t.trim_matches(separator)) || (open && short_parts(t))) else {
            break;
        };
        // "DR-A-1001" under "1234-ABC-XX-01" ends a reference that has no type of drawing yet.
        let ends =
            more.split(separator).next().is_some_and(drawing_type) && text.split(separator).count() >= 3 && !text.split(separator).any(drawing_type);
        if open || more.starts_with(separator) {
            text.push_str(if open { more.trim_start_matches(separator) } else { &more });
        } else if ends {
            text = format!("{text}-{more}");
        } else if revision(&more).is_some() {
            found = revision(&more);
            break;
        } else {
            // Another number of the same size: the rest of this one, or the next in a list.
            doubt = Some(Doubt::Unfinished);
            break;
        }
        (found, line) = (revised, word);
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
    let revision = joined.or(found);
    if !number_like(number) {
        return None;
    }
    // "2205 P01" is drawing 2205 in revision P01, or drawing P01 of project 2205.
    let bare = !has_letter(number)
        && revision.as_deref().is_some_and(|r| r.starts_with(['P', 'C', 'T']) && r.len() > 1)
        && !text.to_ascii_uppercase().contains("REV");
    let doubt = doubt.or_else(|| (bare || revision_shaped(number)).then_some(Doubt::Weak));
    Some(Reading { number: number.to_owned(), revision, doubt })
}

/// Whether a line could be the middle of a number: `XX`, `XX-01-DR-`.
fn short_parts(text: &str) -> bool {
    text.contains(separator) && text.split(separator).all(|p| p.chars().count() <= 6 && p.chars().all(char::is_alphanumeric))
}

/// Whether a number is written as a revision is, `P02`.
fn revision_shaped(number: &str) -> bool {
    revision(number).is_some()
}

/// The number the caption at `rect` is for.
fn value_of(words: &Words, rect: &[f64; 4]) -> Option<(Reading, [f64; 4])> {
    let h = height(rect);
    let right = words.right(rect).filter(|(w, gap)| *gap <= h * 12.0 && letters(&w.text) != "OF");
    let right =
        right.filter(|(w, _)| has_digit(&w.text) || letters(&w.text).len() <= 3).and_then(|(w, gap)| number_from(words, w).map(|n| (gap, n, w.rect)));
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
        number_from(words, first).map(|n| (*gap, n, first.rect))
    });
    let nearest = match (right, under) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0.max(h) { a } else { b }),
        (a, b) => a.or(b),
    };
    nearest.map(|(_, reading, rect)| (reading, rect))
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

fn in_title_block(frames: &[Frame], named: &[(SheetNumber, bool)]) -> Option<SheetNumber> {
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
            let Some((Reading { number, revision, doubt }, at)) = value_of(&words, &rect) else { continue };
            let (in_place, distance) = place(&at);
            let revision = revision.or_else(|| revision_near(&words, &at));
            claims.push(Claim { number, revision, doubt, rect: at, weight, in_place, distance });
        }
        // A whole ISO 19650 reference says what it is without a caption.
        let whole = |text: &str| text.split(['-', '_']).count() >= 6 && text.split(['-', '_']).any(|p| p.eq_ignore_ascii_case("DR"));
        for word in words.0.iter().filter(|w| whole(&w.text)).take(MAX_CAPTIONS) {
            let (number, revision) = split_revision(word.text.trim_matches(|c: char| !c.is_alphanumeric()));
            let (in_place, distance) = place(&word.rect);
            if in_place && number_like(number) {
                let revision = revision.or_else(|| revision_near(&words, &word.rect));
                claims.push(Claim { number: number.to_owned(), revision, doubt: None, rect: word.rect, weight: 0, in_place, distance });
            }
        }
    }
    let best = claims.iter().map(|c| (c.in_place, c.weight)).max()?;
    let others: Vec<(String, f64)> =
        claims.iter().filter(|c| c.in_place && (c.in_place, c.weight) != best).map(|c| (c.number.clone(), height(&c.rect))).collect();
    claims.retain(|c| (c.in_place, c.weight) == best);
    // The sheet's own number is the largest: references to other drawings are listed in small text.
    let tallest = claims.iter().map(|c| height(&c.rect)).fold(0.0, f64::max);
    claims.retain(|c| height(&c.rect) >= tallest * 0.85);
    claims.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let first = claims.first()?;
    let agreed = claims.iter().all(|c| key_of(&c.number) == key_of(&first.number));
    let chosen = if agreed { Some(first) } else { claims.iter().find(|c| named.iter().any(|(n, _)| n.key() == key_of(&c.number))) }?;
    // A sheet number and a drawing number in one title block, each as large as the other: either may be the one.
    let key = key_of(&chosen.number);
    let rival = others.into_iter().find(|(number, tall)| *tall >= tallest * 0.85 && !agree(&key_of(number), &key));
    let doubt = chosen.doubt.clone().or_else(|| rival.map(|(number, _)| Doubt::Rival(number)));
    Some(SheetNumber { number: chosen.number.clone(), revision: chosen.revision.clone(), source: NumberSource::TitleBlock, doubt })
}

#[cfg(test)]
mod tests;
