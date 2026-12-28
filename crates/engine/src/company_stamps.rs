//! Stamps people keep and share: ones made of words, or of a picture. The window and the
//! automation tools place them, and write and read a stamp set's file, through this module.

use std::sync::Arc;

use pdfcraft_annot::{NewAnnotation, Shape, StampKind, Style, readable_ink, stamp_line_fits, words_stamp_size};
use pdfcraft_render::PageInfo;
use serde::{Deserialize, Serialize};

use crate::{Edit, MAX_STAMP_LINE, MarkFile, Rgb, Session, guard, mark_source};

/// The largest picture a stamp keeps, in bytes.
pub const MAX_PICTURE_BYTES: usize = 4 << 20;
/// The most pixels a stamp's picture has. An A3 sheet scanned at 600 dpi has 70 million; a small file can claim far
/// more, and would take gigabytes to read.
pub const MAX_PICTURE_PIXELS: u64 = 80_000_000;
/// How many stamps a set holds, and how many a person has once a set is loaded.
pub const MAX_STAMPS: usize = 200;
/// The most a person's stamps take up in the settings file, as [`stored_size`] counts it: five eighths of the largest
/// file the settings store writes (16 MB; 4 MB in a browser), which leaves room for a signature picture of the largest
/// size and everything else. The window's `settings` module checks it against the store's own limit.
pub const MAX_STORED_BYTES: usize = if cfg!(target_arch = "wasm32") { 5 << 19 } else { 10 << 20 };
/// The largest stamp set file read, in bytes. A set is written with at most [`MAX_STORED_BYTES`] of stamps, so every
/// saved set loads; the rest is for a file someone laid out by hand.
pub const MAX_SET_BYTES: usize = MAX_STORED_BYTES + (1 << 20);
/// The most words on a stamp, and the longest name or category, in characters.
pub const MAX_WORDS: usize = 60;
pub const MAX_NAME: usize = 255;
/// The version of the set's file this build writes and the newest it reads.
const SET_VERSION: u64 = 1;

/// A stamp of someone's own words: what it says, its colour, and what it adds when it is placed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StampWords {
    pub words: String,
    /// Red, green and blue, 0 to 1.
    pub color: Rgb,
    #[serde(default)]
    pub name: bool,
    #[serde(default)]
    pub date: bool,
    #[serde(default)]
    pub time: bool,
}

/// A stamp of the person's own: words, or a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomStamp {
    pub category: String,
    pub name: String,
    /// The picture's file name; empty for a stamp of words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// The page of a PDF (0-based).
    #[serde(default)]
    pub page: usize,
    /// The picture: a PDF or an image; empty for a stamp of words.
    #[serde(default, with = "b64", skip_serializing_if = "no_bytes")]
    pub data: Arc<Vec<u8>>,
    /// A line under the picture, filled in when the stamp is placed (#1741): `{name}`,
    /// `{date}` and `{time}` become the author and now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// What a stamp of words says; `None` for a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<StampWords>,
}

fn no_bytes(data: &Arc<Vec<u8>>) -> bool {
    data.is_empty()
}

mod b64 {
    use std::sync::Arc;

    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(v.as_slice()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        let s = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD.decode(s).map(Arc::new).map_err(serde::de::Error::custom)
    }
}

/// Why a stamp, or a set of them, can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StampError {
    #[error("that file is too large to be a stamp set (at most {} MB)", megabytes(MAX_SET_BYTES))]
    TooLarge,
    #[error("that file is not a stamp set")]
    NotASet,
    #[error("that stamp set is damaged")]
    Damaged,
    #[error("that stamp set was made by a newer version of Trilogy PDF")]
    Newer,
    #[error("there are no stamps in the set")]
    Empty,
    #[error("that is more than {MAX_STAMPS} stamps")]
    TooMany,
    /// The stamps would take this many bytes to keep.
    #[error("the stamps would take up {} MB, and there is room for {} MB", megabytes(*.0), megabytes(MAX_STORED_BYTES))]
    TooHeavy(usize),
    #[error("the stamp \"{name}\" can't be used: {reason}")]
    Stamp { name: String, reason: StampProblem },
}

/// What is wrong with one stamp.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StampProblem {
    #[error("it needs a name and a category of at most {MAX_NAME} characters")]
    Name,
    #[error("it needs between 1 and {MAX_WORDS} characters of words")]
    Words,
    #[error("its colour isn't one")]
    Colour,
    #[error("its line is longer than {MAX_STAMP_LINE} characters")]
    Line,
    #[error("its picture is larger than {} MB", MAX_PICTURE_BYTES >> 20)]
    Large,
    #[error("its picture is {0} x {1} pixels, and at most {most} million fit", most = MAX_PICTURE_PIXELS / 1_000_000)]
    Pixels(u32, u32),
    #[error("its picture can't be read ({0})")]
    Picture(String),
}

impl StampWords {
    /// The words as a stamp shows them: on one line, without control characters or space around.
    fn tidy(&self) -> String {
        one_line(&self.words)
    }

    fn check(&self) -> Result<(), StampProblem> {
        if self.tidy() != self.words || !(1..=MAX_WORDS).contains(&self.words.chars().count()) {
            return Err(StampProblem::Words);
        }
        if !self.color.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(StampProblem::Colour);
        }
        Ok(())
    }

    /// The colour the stamp is drawn in: its own, darkened if it is too pale to read.
    pub fn ink(&self) -> Rgb {
        readable_ink(self.color)
    }
}

impl CustomStamp {
    /// A stamp of `words`, filed under `category` and named by what it says; refused when the words or colour won't do.
    pub fn from_words(category: &str, words: StampWords) -> Result<Self, StampError> {
        let words = StampWords { words: words.tidy(), ..words };
        let stamp = Self {
            category: one_line(category),
            name: words.words.clone(),
            file: String::new(),
            page: 0,
            data: Arc::default(),
            line: None,
            words: Some(words),
        };
        stamp.check().map(|()| stamp)
    }

    /// Whether the stamp can be placed: its texts within the limits, and its picture one that placing it can read.
    pub fn check(&self) -> Result<(), StampError> {
        let bad = |reason| StampError::Stamp { name: self.name.chars().take(MAX_WORDS).collect(), reason };
        let label = |s: &str| !s.trim().is_empty() && s.chars().count() <= MAX_NAME && !s.contains(char::is_control);
        if !label(&self.name) || !label(&self.category) {
            return Err(bad(StampProblem::Name));
        }
        if let Some(words) = &self.words {
            return words.check().map_err(bad);
        }
        if self.line.as_ref().is_some_and(|l| l.chars().count() > MAX_STAMP_LINE) {
            return Err(bad(StampProblem::Line));
        }
        if self.data.len() > MAX_PICTURE_BYTES {
            return Err(bad(StampProblem::Large));
        }
        if let Some((w, h)) = too_many_pixels(&self.data) {
            return Err(bad(StampProblem::Pixels(w, h)));
        }
        readable_picture(&self.picture()).map_err(|e| bad(StampProblem::Picture(e)))
    }

    /// Whether a stamp kept in the settings is worth keeping: [`Self::check`] without reading the picture, which
    /// takes too long for every start.
    pub fn could_be_placed(&self) -> bool {
        match &self.words {
            Some(words) => words.check().is_ok(),
            None => !self.data.is_empty() && self.data.len() <= MAX_PICTURE_BYTES,
        }
    }

    fn picture(&self) -> MarkFile {
        MarkFile { name: self.file.clone(), bytes: self.data.clone(), page: self.page }
    }

    /// Whether `other` is the same stamp. The picture's file name doesn't count: it is never shown.
    fn same(&self, other: &Self) -> bool {
        self.category == other.category
            && self.name == other.name
            && self.page == other.page
            && self.line == other.line
            && self.words == other.words
            && self.data == other.data
    }

    /// The line the stamp takes when `author` places it now, if it has one.
    pub fn filled_line(&self, session: &Session, author: &str) -> Option<String> {
        match (&self.words, &self.line) {
            (Some(words), _) => session.stamp_signature(author, words.name, words.date, words.time),
            (None, line) => line.as_deref().filter(|l| !l.trim().is_empty()).map(|l| session.stamp_line(l, author)),
        }
    }

    /// The edit that places the stamp centred at `at` (view space) on `page`, with its `line` already filled in.
    pub fn edit(&self, info: &PageInfo, page: usize, at: [f64; 2], line: Option<String>, author: &str) -> Edit {
        match &self.words {
            Some(words) => {
                let shape = Shape::WordStamp {
                    rect: centred(info, at, words_stamp_size(&words.words, line.as_deref())),
                    words: words.words.clone(),
                    by: line,
                };
                let style = Style { color: words.ink(), ..Style::default_for(&shape) };
                Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: author.to_owned() })
            }
            None => {
                let [x, y] = info.view_to_user_f64(at[0], at[1]);
                Edit::AddCustomStamp { page, rect: [x, y, x, y], name: self.name.clone(), file: self.picture(), author: author.to_owned(), line }
            }
        }
    }
}

/// The edit that places a built-in stamp centred at `at` (view space) on `page`, with the line `by` already filled in.
pub fn builtin_edit(info: &PageInfo, page: usize, at: [f64; 2], stamp: StampKind, by: Option<String>, author: &str) -> Edit {
    let shape = builtin_shape(info, at, stamp, by);
    Edit::AddAnnotation(NewAnnotation { page, style: Style::default_for(&shape), shape, contents: String::new(), author: author.to_owned() })
}

/// A built-in stamp centred at `at` (view space); `by` is left out of one that isn't signed.
pub fn builtin_shape(info: &PageInfo, at: [f64; 2], stamp: StampKind, by: Option<String>) -> Shape {
    let by = by.filter(|_| stamp.signed());
    Shape::Stamp { rect: centred(info, at, stamp.size_with(by.as_deref())), stamp, by }
}

/// The user-space box of a stamp `size` large as the page is shown, centred at `at` in view space, so it is upright
/// however the page is turned.
fn centred(info: &PageInfo, at: [f64; 2], (w, h): (f64, f64)) -> [f64; 4] {
    let a = info.view_to_user_f64(at[0] - w / 2.0, at[1] - h / 2.0);
    let b = info.view_to_user_f64(at[0] + w / 2.0, at[1] + h / 2.0);
    [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
}

/// `text` on one line: runs of space and control characters become one space, and none is left at the ends.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Session {
    /// The line of a stamp that says who placed it and when, such as "By Ada at 2:14 pm, 2 Oct 2026", with the
    /// parts asked for. `None` when nothing is left to say, as when only the name is wanted and there is none. A name
    /// too long for the stamp is cut, never the date and time.
    pub fn stamp_signature(&self, author: &str, name: bool, date: bool, time: bool) -> Option<String> {
        let (day, clock) = self.stamp_date_time();
        let who = if name { one_line(author) } else { String::new() };
        let when = |by: bool| match (time, date) {
            (true, true) => format!("{}{clock}, {day}", if by { " at " } else { "" }),
            (true, false) => format!("{}{clock}", if by { " at " } else { "" }),
            (false, true) => format!("{}{day}", if by { ", " } else { "" }),
            (false, false) => String::new(),
        };
        if who.is_empty() {
            return Some(when(false)).filter(|w| !w.is_empty());
        }
        let when = when(true);
        let whole = format!("By {who}{when}");
        if whole.chars().count() <= MAX_STAMP_LINE && stamp_line_fits(&whole) {
            return Some(whole);
        }
        let mut kept: Vec<char> = who.chars().take(MAX_STAMP_LINE).collect();
        loop {
            kept.pop();
            let line = format!("By {}…{when}", kept.iter().collect::<String>().trim_end());
            if kept.is_empty() || stamp_line_fits(&line) {
                return Some(line);
            }
        }
    }
}

/// The size of the picture in `bytes`, if it is one with more than [`MAX_PICTURE_PIXELS`]. Only its header is read.
pub fn too_many_pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    crate::pictures::image_dimensions(bytes).filter(|(w, h)| u64::from(*w) * u64::from(*h) > MAX_PICTURE_PIXELS)
}

/// Whether placing the stamp could read its picture, brought in the way placing does.
fn readable_picture(file: &MarkFile) -> Result<(), String> {
    guard(|| {
        let mut doc = pdfcraft_create::blank(100.0, 100.0, 1).map_err(|e| e.to_string())?;
        let (w, h) = mark_source(&mut doc, file).map_err(|e| e.to_string())?.size;
        if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() { Ok(()) } else { Err("it has no size".to_owned()) }
    })?
}

#[derive(Serialize)]
struct SetOut<'a> {
    trilogy_stamp_set: u64,
    stamps: &'a [CustomStamp],
}

#[derive(Deserialize)]
struct SetHead {
    trilogy_stamp_set: Option<u64>,
}

#[derive(Deserialize)]
struct SetIn {
    stamps: Vec<CustomStamp>,
}

/// `stamps` as a stamp set's file. Refused when a colleague couldn't load the result.
pub fn write_set(stamps: &[CustomStamp]) -> Result<Vec<u8>, StampError> {
    check_all(stamps)?;
    let bytes = serde_json::to_vec(&SetOut { trilogy_stamp_set: SET_VERSION, stamps }).map_err(|_| StampError::Damaged)?;
    if bytes.len() > MAX_SET_BYTES { Err(StampError::TooLarge) } else { Ok(bytes) }
}

/// A stamp set's file, and what it leaves out.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedSet {
    pub file: Vec<u8>,
    /// How many stamps are in the file.
    pub saved: usize,
    /// The name of each stamp that isn't, and why.
    pub left_out: Vec<(String, StampError)>,
}

/// The stamps of `library` that a colleague could load, as a stamp set's file: all of them unless one can't be used,
/// or there are more than a set holds, when the first ones go in. Refused only when none can.
pub fn write_what_fits(library: &[CustomStamp]) -> Result<SavedSet, StampError> {
    let mut stamps: Vec<CustomStamp> = Vec::new();
    let mut left_out = Vec::new();
    let mut size = stored_size([]);
    for stamp in library {
        let with = size.saturating_add(stored_stamp(stamp));
        match check_room(stamps.len() + 1, with).and_then(|()| stamp.check()) {
            Ok(()) => {
                stamps.push(stamp.clone());
                size = with;
            }
            Err(e) => left_out.push((stamp.name.clone(), e)),
        }
    }
    match (stamps.is_empty(), left_out.first()) {
        (true, Some((_, e))) => Err(e.clone()),
        _ => Ok(SavedSet { file: write_set(&stamps)?, saved: stamps.len(), left_out }),
    }
}

/// The letters of `text` a stamp can't print, each once: they would come out as "?".
pub fn unprintable(text: &str) -> String {
    let mut found = String::new();
    for c in pdfcraft_annot::appearance::undrawable_on_stamp(text) {
        if !found.contains(c) {
            found.push(c);
        }
    }
    found
}

/// The stamps of a set's file, all of them or none: the file can come from anyone.
pub fn read_set(bytes: &[u8]) -> Result<Vec<CustomStamp>, StampError> {
    if bytes.len() > MAX_SET_BYTES {
        return Err(StampError::TooLarge);
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let head: SetHead = serde_json::from_slice(bytes).map_err(|_| {
        // One that starts as a set was one; anything else isn't.
        if bytes.starts_with(b"{\"trilogy_stamp_set\"") { StampError::Damaged } else { StampError::NotASet }
    })?;
    match head.trilogy_stamp_set {
        None => return Err(StampError::NotASet),
        Some(v) if v > SET_VERSION => return Err(StampError::Newer),
        Some(_) => {}
    }
    let set: SetIn = serde_json::from_slice(bytes).map_err(|_| StampError::Damaged)?;
    check_all(&set.stamps)?;
    Ok(set.stamps)
}

/// The set in the file at `path`; the outer error is the file system's own.
pub fn read_set_file(path: &std::path::Path) -> std::io::Result<Result<Vec<CustomStamp>, StampError>> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    // One byte past the limit is enough to refuse it, whatever size the file says it is.
    std::fs::File::open(path)?.take(MAX_SET_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(read_set(&bytes))
}

fn check_all(stamps: &[CustomStamp]) -> Result<(), StampError> {
    if stamps.is_empty() {
        return Err(StampError::Empty);
    }
    check_room(stamps.len(), stored_size(stamps))?;
    stamps.iter().try_for_each(CustomStamp::check)
}

/// The most bytes `stamps` can take in the settings, where they are JSON inside the string of another file, which may
/// escape each quote and backslash again. A set's file holds the same JSON once, so it takes no more.
pub fn stored_size<'a>(stamps: impl IntoIterator<Item = &'a CustomStamp>) -> usize {
    stamps.into_iter().fold(2, |sum: usize, stamp| sum.saturating_add(stored_stamp(stamp)))
}

/// One stamp's part of [`stored_size`], without encoding its picture.
fn stored_stamp(stamp: &CustomStamp) -> usize {
    /// The picture's key, its quotes and its comma.
    const PICTURE: usize = r#"\"data\":\"\","#.len();
    let json = serde_json::to_string(&CustomStamp { data: Arc::default(), ..stamp.clone() }).unwrap_or_default();
    let escaped = json.bytes().filter(|b| matches!(b, b'"' | b'\\')).count();
    let picture = if stamp.data.is_empty() { 0 } else { PICTURE + stamp.data.len().div_ceil(3) * 4 };
    json.len() + escaped + picture + 1
}

/// `bytes` in MB with one decimal at most, rounded up so a size over a limit never reads as the limit.
pub fn megabytes(bytes: usize) -> String {
    let tenths = (bytes as u128 * 10).div_ceil(1 << 20);
    if tenths.is_multiple_of(10) { (tenths / 10).to_string() } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

/// Whether one person can load as many as `count` stamps that take up `bytes`.
fn check_room(count: usize, bytes: usize) -> Result<(), StampError> {
    if count > MAX_STAMPS { Err(StampError::TooMany) } else { check_size(bytes) }
}

fn check_size(bytes: usize) -> Result<(), StampError> {
    if bytes > MAX_STORED_BYTES { Err(StampError::TooHeavy(bytes)) } else { Ok(()) }
}

/// Whether `library` has room for `stamp`, which the person is making.
pub fn room_for(library: &[CustomStamp], stamp: &CustomStamp) -> Result<(), StampError> {
    check_size(stored_size(library.iter().chain([stamp])))
}

/// Add one stamp the person just made to `library` and return where it is. Words they already have are that stamp;
/// a picture is always a new one. Refused, with `library` as it was, when it has no room; the number of stamps a set
/// holds doesn't stop anyone making more of their own.
pub fn keep_stamp(library: &mut Vec<CustomStamp>, stamp: CustomStamp) -> Result<usize, StampError> {
    if let Some(at) = library.iter().position(|s| stamp.words.is_some() && s.same(&stamp)) {
        return Ok(at);
    }
    let label = |s: &str| one_line(s).chars().take(MAX_NAME).collect::<String>();
    let stamp = CustomStamp { name: label(&stamp.name), category: label(&stamp.category), ..stamp };
    room_for(library, &stamp)?;
    library.push(stamp);
    Ok(library.len() - 1)
}

/// Add the stamps of `more` that `library` doesn't hold already, and say how many that was. `library` is left as it
/// is when it can't take them all.
pub fn add_stamps(library: &mut Vec<CustomStamp>, more: Vec<CustomStamp>) -> Result<usize, StampError> {
    let mut new: Vec<CustomStamp> = Vec::new();
    for stamp in more {
        if !library.iter().chain(&new).any(|s| s.same(&stamp)) {
            new.push(stamp);
        }
    }
    if new.is_empty() {
        return Ok(0);
    }
    check_room(library.len() + new.len(), stored_size(library.iter().chain(&new)))?;
    let added = new.len();
    library.append(&mut new);
    Ok(added)
}
