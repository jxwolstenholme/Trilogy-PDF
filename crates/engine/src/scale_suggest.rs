//! Suggest scales from the title block: the drawing scale each page states, read from its words and where they stand,
//! and corrected for a sheet printed at another size than it was drawn at.
//!
//! A wrong scale makes every length on the page wrong without looking it, so only a scale the sheet states plainly is
//! suggested: beside or under the word "Scale", with its sheet size ("1:50 @ A1"), or alone in a cell of the title
//! block. Anything else (several scales, "as shown", "NTS", a size that does not explain the page) gives a
//! [`Reason`] instead. Nothing here changes a document: [`scale_edit`] makes the edit for the scales somebody chose.

use std::collections::BTreeSet;
use std::fmt;

use pdfcraft_render::{PageRenderer, PageText, text::TextFilter};

use crate::export::ExportSource;
pub use crate::measure::ViewportScale;
use crate::measure::{PageUnit, Scale};
use crate::{Document, Edit, EditError};

mod lines;
mod phrases;
mod resolve;
mod tokens;

#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod tests;

/// The N of a 1:N that [`scale_edit`] sets.
const RATIOS: std::ops::RangeInclusive<f64> = 1e-3..=1e9;
/// Most characters of a sheet's own words that are quoted.
const MAX_QUOTE: usize = 80;
/// The most that bleed and crop marks add to a sheet's width or height, in mm; less than from one A size to the next.
const MAX_BLEED: f64 = 40.0;
/// With fewer words than this on it and no scale, a page is probably a picture with a stamp or a title added.
const FEW_WORDS: usize = 10;

/// Why the title blocks of a file that does not allow copying are not read: the suggestions quote them.
pub const COPY_REFUSED: &str =
    "The title blocks can't be read, because this file does not allow its text to be copied. Set the scale by hand in the Measure panel.";

/// A sentence with gaps, so a frontend can put it in its own language: `{name}` stands for the argument of that name.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: &'static str,
    pub args: Vec<(&'static str, String)>,
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.text;
        while let Some((before, after)) = rest.split_once('{') {
            f.write_str(before)?;
            let Some((name, tail)) = after.split_once('}') else {
                rest = after;
                break;
            };
            f.write_str(self.args.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v))?;
            rest = tail;
        }
        f.write_str(rest)
    }
}

/// The scale a page states, for this page's size.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    /// The N of the 1:N that lengths on this page are at.
    pub ratio: f64,
    /// The N the sheet states.
    pub stated: f64,
    /// The words it came from.
    pub words: String,
    /// The A size the stated scale is for, when the sheet says (1 for A1).
    pub drawn_on: Option<u8>,
    /// This page's A size, when it is one.
    pub page_size: Option<u8>,
    /// Other ratios on the sheet, taken for gradients, mixes and the like.
    pub passed_over: Vec<String>,
    /// What speaks against it. With any, somebody has to look before it is used.
    pub doubts: Vec<Doubt>,
}

/// What speaks against a suggestion being the scale of the whole page.
#[derive(Clone, Debug, PartialEq)]
pub enum Doubt {
    /// No paper size is stated.
    NoPaperSize,
    /// It is not in a title block that can be made out.
    NoTitleBlock,
    /// It stands with words that may make it the scale of one view.
    OneView { words: String },
    /// "Unless noted otherwise".
    Unless,
    /// Another "Scale" label has no scale that can be read.
    OtherLabel,
    /// Its letters are too small to read on this page.
    TooSmall,
    /// Views are titled with other scales.
    OtherViews { scales: Vec<String> },
}

impl Doubt {
    pub fn message(&self) -> Message {
        let (text, args) = match self {
            Self::NoPaperSize => ("The sheet does not say what paper size its scale is for. If this is a reduced print, the scale is wrong.", vec![]),
            Self::NoTitleBlock => ("It is not in a title block that could be made out, so it may be for one view only.", vec![]),
            Self::OneView { words } => ("It stands with \"{words}\", so it may be for one view only.", vec![("words", words.clone())]),
            Self::Unless => ("The sheet says \"unless noted otherwise\", so parts of it can be at another scale.", vec![]),
            Self::OtherLabel => ("Another \"Scale\" label on the sheet has no scale that can be read.", vec![]),
            Self::TooSmall => ("Its letters are too small to read at this size, so it may belong to a drawing shown here as a small figure.", vec![]),
            Self::OtherViews { scales } => {
                ("Some views look to be at other scales: {scales}. One scale for the page is wrong for them.", vec![("scales", scales.join(", "))])
            }
        };
        Message { text, args }
    }
}

impl Suggestion {
    /// Whether [`Self::ratio`] was worked out from the sheet's scale rather than stated.
    pub fn adjusted(&self) -> bool {
        self.drawn_on.is_some() && self.drawn_on != self.page_size
    }

    /// Whether nothing speaks against it, so that it may start ticked.
    pub fn certain(&self) -> bool {
        self.doubts.is_empty()
    }

    /// What to know before using it, the doubts first.
    pub fn notes(&self) -> Vec<Message> {
        let mut out: Vec<Message> = self.doubts.iter().map(Doubt::message).collect();
        match (self.drawn_on, self.page_size) {
            (Some(drawn), Some(page)) if drawn != page => out.push(Message {
                text: "The sheet says {stated} at A{drawn}; this page is A{page}, so it is {ratio} here.",
                args: vec![
                    ("stated", ratio_text(self.stated)),
                    ("drawn", drawn.to_string()),
                    ("page", page.to_string()),
                    ("ratio", ratio_text(self.ratio)),
                ],
            }),
            _ => {}
        }
        if !self.passed_over.is_empty() {
            out.push(Message { text: "Other ratios on the sheet were not used: {ratios}.", args: vec![("ratios", self.passed_over.join(", "))] });
        }
        out
    }
}

/// Why no scale is suggested for a page.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// Nothing on the page is text.
    NoText,
    /// The page's text could not be read, or not all of it.
    Unreadable(String),
    /// No scale is stated; `few_words` when there is next to no text to state it.
    NotFound { few_words: bool },
    /// The sheet, or a part of it, says it is not to scale.
    NotToScale { words: String },
    /// The scale is given as "as shown", "varies" and the like.
    Varies { words: String },
    /// More than one scale is stated.
    Competing { scales: Vec<String> },
    /// Something is stated that can't be read for certain.
    Unclear { words: String },
    /// There is a "Scale" label, and no scale with it that can be read; the words there, if any.
    Unread { words: String },
    /// The only scale stated is in the title of a view.
    OneView { words: String },
    /// No paper size is stated, and this page (in mm) is not a standard one.
    OddPage { words: String, width: f64, height: f64 },
    /// The page shows a part of a larger sheet (both in mm).
    Cropped { shown: [f64; 2], whole: [f64; 2] },
    /// The scale is for a paper size, and this page (in mm) is not one it can be worked out for.
    PageSize { words: String, width: f64, height: f64 },
}

impl Reason {
    /// Whether text recognition may find the scale.
    pub fn needs_recognition(&self) -> bool {
        matches!(self, Self::NoText | Self::NotFound { few_words: true })
    }

    pub fn message(&self) -> Message {
        let quote = |words: &String| vec![("words", words.clone())];
        let (text, args) = match self {
            Self::NoText => ("There is no text on this page, so it is probably a scan. Recognize text first, then read the scales again.", vec![]),
            Self::Unreadable(why) => ("This page can't be read in full: {why}", vec![("why", why.clone())]),
            Self::NotFound { few_words: true } => {
                ("No scale found, and there is hardly any text on this page. If it is a scan, recognize text first.", vec![])
            }
            Self::NotFound { few_words: false } => ("No scale is stated beside \"Scale\" or in the title block.", vec![]),
            Self::NotToScale { words } => ("Not to scale, or not all of it. The sheet says \"{words}\".", quote(words)),
            Self::Varies { words } => ("There is no one scale for the sheet. It says \"{words}\".", quote(words)),
            Self::Competing { scales } => ("The sheet states several scales: {scales}.", vec![("scales", scales.join(", "))]),
            Self::Unclear { words } => ("The sheet's scale can't be read for certain: \"{words}\".", quote(words)),
            Self::Unread { words } if words.is_empty() => {
                ("The sheet has a \"Scale\" label, but no scale beside or under it that can be read.", vec![])
            }
            Self::Unread { words } => ("The sheet has a \"Scale\" label, but no scale that can be read there. It says \"{words}\".", quote(words)),
            Self::OneView { words } => ("The only scale stated is in the title of a view: \"{words}\".", quote(words)),
            Self::OddPage { words, width, height } => (
                "The sheet says \"{words}\" without a paper size, and this page is {w} × {h} mm, which is no standard size, so the scale can't be checked.",
                vec![("words", words.clone()), ("w", format!("{width:.0}")), ("h", format!("{height:.0}"))],
            ),
            Self::Cropped { shown, whole } => (
                "This page is cropped: it shows {w} × {h} mm of a sheet of {across} × {down} mm, so its paper size can't be relied on.",
                vec![
                    ("w", format!("{:.0}", shown[0])),
                    ("h", format!("{:.0}", shown[1])),
                    ("across", format!("{:.0}", whole[0])),
                    ("down", format!("{:.0}", whole[1])),
                ],
            ),
            Self::PageSize { words, width, height } => (
                "The sheet says \"{words}\", but this page is {w} × {h} mm, which is not that paper size or a standard reduction of it.",
                vec![("words", words.clone()), ("w", format!("{width:.0}")), ("h", format!("{height:.0}"))],
            ),
        };
        Message { text, args }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message().fmt(f)
    }
}

/// What was found on one page (0-based).
#[derive(Clone, Debug, PartialEq)]
pub struct PageScale {
    pub page: usize,
    pub finding: Result<Suggestion, Reason>,
}

/// "1:100", or "1:141.42" for a scale no rule has.
pub fn ratio_text(n: f64) -> String {
    let short = (n * 100.0).round() / 100.0;
    // Under 1 two decimals would lose the number.
    if n < 1.0 { format!("1:{n}") } else { format!("1:{short}") }
}

/// The scales stated on `pages` (0-based; every page when empty), in page order and each once. `progress` is told how
/// many pages are read before each one, and stops the work by answering `false`.
pub fn suggest(source: ExportSource, pages: &[usize], progress: impl FnMut(usize) -> bool) -> Result<Vec<PageScale>, String> {
    crate::guard(|| read_pages(source, pages, progress))?
}

fn read_pages(source: ExportSource, pages: &[usize], mut progress: impl FnMut(usize) -> bool) -> Result<Vec<PageScale>, String> {
    let wanted: BTreeSet<usize> = if pages.is_empty() { (0..source.pages).collect() } else { pages.iter().copied().collect() };
    if wanted.last().is_some_and(|last| *last >= source.pages) {
        return Err("the page is not in the document".into());
    }
    let sizes = source.sizes;
    let boxes = pdfcraft_cos::Document::open_with_password(source.bytes.clone(), source.config.password.as_deref())
        .ok()
        .and_then(|doc| pdfcraft_organize::page_boxes(&doc).ok())
        .unwrap_or_default();
    let mut renderer = PageRenderer::new(source.bytes, source.config);
    let mut out = Vec::new();
    for page in wanted {
        if !progress(out.len()) {
            return Err("reading the scales was cancelled".into());
        }
        let (width, height) = sizes.get(page).copied().unwrap_or_default();
        let finding = match renderer.filtered_text(page, TextFilter::default()) {
            Ok(text) => read_page(&text, [f64::from(width), f64::from(height)]).and_then(|s| match boxes.get(page) {
                Some([media, crop, ..]) => uncropped(*media, *crop, f64::from(width.max(height)), s),
                None => Ok(s),
            }),
            Err(why) => Err(Reason::Unreadable(why)),
        };
        out.push(PageScale { page, finding });
    }
    Ok(out)
}

/// `found`, unless the page shows only a part of its sheet: its size then says nothing about a reduced print.
/// `longer` is its longer side in points as shown, which its boxes need not be in.
fn uncropped(media: [f64; 4], crop: [f64; 4], longer: f64, found: Suggestion) -> Result<Suggestion, Reason> {
    let unit = longer / (crop[2] - crop[0]).max(crop[3] - crop[1]).max(1e-6);
    let size = |b: [f64; 4]| [b[2] - b[0], b[3] - b[1]].map(|v| v * unit * 25.4 / 72.0);
    let (shown, whole) = (size(crop), size(media));
    let cut = shown.iter().zip(whole).any(|(s, w)| w - s > MAX_BLEED);
    if cut { Err(Reason::Cropped { shown, whole }) } else { Ok(found) }
}

/// The scale stated by the text of a page of `size` points.
fn read_page(text: &PageText, size: [f64; 2]) -> Result<Suggestion, Reason> {
    if text.truncated {
        return Err(Reason::Unreadable("it holds more than can be read".into()));
    }
    let phrases = phrases::read(text);
    if phrases.is_empty() {
        return Err(Reason::NoText);
    }
    resolve::resolve(&phrases, size)
}

/// The scales already set on each page.
pub fn scales_set(doc: &Document) -> Vec<Vec<ViewportScale>> {
    doc.editor.as_ref().map(|e| crate::measure::viewport_scales(&e.cos)).unwrap_or_default()
}

/// A plain drawing scale for a page or a part of it.
pub struct PageRatio<'a> {
    pub page: usize,
    pub name: &'a str,
    /// This much paper...
    pub paper: (f64, PageUnit),
    /// ...is this much in the real world.
    pub real: (f64, &'a str),
    pub precision: u8,
    /// Left, top, width and height of the part, in display points; the whole page without one.
    pub part: Option<[f64; 4]>,
}

impl PageRatio<'_> {
    /// The edit that sets it on `doc`.
    pub fn edit(&self, doc: &Document) -> Result<Edit, String> {
        self.edit_at(doc, doc.page_user_unit(self.page))
    }

    /// [`Self::edit`] on a page with `unit` points to its own unit.
    fn edit_at(&self, doc: &Document, unit: f64) -> Result<Edit, String> {
        let info = doc.info.pages.get(self.page).ok_or("the page is not in the document")?;
        let scale = Scale::ratio([0.0, 0.0], [1.0 / unit, 0.0], self.paper.0, self.paper.1, self.real.0, self.real.1, self.precision)
            .map_err(|e| e.to_string())?;
        let [x, y, w, h] = self.part.unwrap_or([0.0, 0.0, f64::from(info.width), f64::from(info.height)]);
        let a = info.view_to_user(x as f32, y as f32);
        let b = info.view_to_user((x + w) as f32, (y + h) as f32);
        Ok(Edit::SetMeasurementScale {
            page: self.page,
            bbox: [f64::from(a[0].min(b[0])), f64::from(a[1].min(b[1])), f64::from(a[0].max(b[0])), f64::from(a[1].max(b[1]))],
            name: self.name.to_owned(),
            scale,
        })
    }
}

/// The one edit that sets each page (0-based) of `chosen` to its 1:N, in metres. Measurements already on those pages
/// keep the values they have, unless `rescale`.
pub fn scale_edit(doc: &Document, chosen: &[(usize, f64)], rescale: bool) -> Result<Edit, String> {
    if chosen.is_empty() {
        return Err("no pages were chosen".into());
    }
    let mut seen = BTreeSet::new();
    let mut edits = Vec::new();
    // Read once: asked of the document for each page, a thousand sheets take a minute.
    let units = doc.page_user_units();
    for &(page, n) in chosen {
        if !seen.insert(page) {
            return Err(format!("page {} was given two scales", page.saturating_add(1)));
        }
        if !RATIOS.contains(&n) {
            return Err(format!("1:{n} is not a scale that can be set"));
        }
        let ratio = PageRatio { page, name: "Drawing scale", paper: (1.0, PageUnit::Mm), real: (n / 1000.0, "m"), precision: 2, part: None };
        edits.push(ratio.edit_at(doc, units.get(page).copied().unwrap_or(1.0))?);
    }
    if rescale {
        let measured: BTreeSet<usize> = doc.measurements()?.measurements.iter().map(|m| m.page).collect();
        edits.extend(seen.intersection(&measured).map(|page| Edit::RescaleMeasurements { page: Some(*page) }));
    }
    Ok(Edit::Batch { label: "Set drawing scales".into(), edits })
}

impl Document {
    /// [`suggest`] on this document as it is now. Its words are quoted, so it must allow copying them.
    pub fn suggest_scales(&self, pages: &[usize]) -> Result<Vec<PageScale>, EditError> {
        if !self.allows_copying() {
            return Err(EditError::Invalid(COPY_REFUSED.into()));
        }
        suggest(self.export_source(), pages, |_| true).map_err(EditError::Invalid)
    }
}
