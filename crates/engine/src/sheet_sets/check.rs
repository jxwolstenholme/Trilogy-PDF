//! Whether two sheets look the same.
//!
//! The answer is "the same" only when nothing visible differs, so every doubt counts against it: the sheets are drawn
//! as the viewer draws them, comments and fields included, and compared pixel by pixel with next to no tolerance, first
//! at a plotter's proof resolution and, when nothing was found, again at twice that. A page whose drawing left
//! something out can't be vouched for, whatever its pixels say, unless both files describe it in the same words.
//!
//! Sheets are drawn in tiles, so a pair of A0 sheets needs the memory of two tiles and not of two sheets.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use pdfcraft_cos::{Dict, ObjRef, Object};
use pdfcraft_render::{PageRenderer, RenderRequest, RenderWarning, RequestKind, Tile, Unread, device_pixels};

use crate::{Document, EditError};

/// Dots per inch of the first look, and of the second when the first finds nothing.
const FIRST_DPI: f64 = 150.0;
const SECOND_DPI: f64 = 300.0;
/// The most pixels the second look draws of a sheet; a larger one gets as many dots per inch as this allows.
const MAX_SECOND_PIXELS: f64 = 160.0e6;
/// A side of a tile, in pixels.
const TILE: u32 = 4096;
/// How far from a tile's edge a pixel's surroundings are cut off. Tiles overlap by twice as much, so that each pixel is
/// judged in one that shows them.
const EDGE: u32 = 2;
/// How far a colour channel may be off, of 255: what rounding a coordinate or a scale does, and no eye sees.
const TOLERANCE: u8 = 2;
/// Objects compared before two pages count as described differently.
const MAX_OBJECTS: usize = 200_000;
const MAX_DEPTH: usize = 100;

/// What comparing two sheets came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Same,
    /// Something visible differs; `marks_only` when it is in comments, stamps or form fields, which an overlay leaves out.
    Different {
        marks_only: bool,
        /// What a comment or a field says differs, which its icon may not show.
        marks_text: bool,
        /// Nothing moved or grew by more than a pixel of the first look: the other way to round a coordinate, or a line
        /// moved by a fifth of a millimetre.
        tiny: bool,
        /// Both files draw the same shapes and words, in other colours.
        colours_only: bool,
    },
    /// Nothing was found to differ, but the check wasn't complete.
    Unsure(String),
}

/// A sheet and what draws it.
pub(super) struct Side<'a> {
    pub(super) doc: &'a Document,
    pub(super) page: usize,
    pub(super) renderer: &'a mut PageRenderer,
}

/// What draws `doc`'s pages as the viewer does, but with no font of this computer.
pub(super) fn renderer(doc: &Document) -> PageRenderer {
    PageRenderer::new(doc.display.clone(), pdfcraft_render::RenderConfig { system_fonts: false, ..doc.config.clone() })
}

/// Compares two sheets, the newer one scaled by `scale` about its top left corner. `going` is asked between tiles, and
/// `false` stops the work with [`EditError::Cancelled`].
pub(super) fn compare(old: &mut Side, new: &mut Side, scale: f64, going: &mut dyn FnMut() -> bool) -> Result<Verdict, EditError> {
    let marks_text = said(old) != said(new);
    let first = drawn_alike(old, new, scale, FIRST_DPI, going)?;
    if !first.alike {
        return Ok(Verdict::Different {
            marks_only: marks_only(old, new, scale, going)?,
            marks_text,
            // Other words are no rounding, however small they are set.
            tiny: first.nearly && !marks_text && words(old) == words(new),
            colours_only: scale == 1.0 && !marks_text && described_alike(old, new, true),
        });
    }
    if !marks_text && scale == 1.0 && described_alike(old, new, false) {
        return Ok(Verdict::Same);
    }
    let close = alike_up_close(old, new, scale, going)?;
    let same_words = words(old) == words(new);
    if marks_text || !close {
        return Ok(Verdict::Different {
            marks_only: marks_text && close && same_words && first.left_out.is_none(),
            marks_text,
            tiny: !marks_text && same_words,
            colours_only: false,
        });
    }
    if let Some(why) = first.left_out {
        return Ok(Verdict::Unsure(why.into()));
    }
    // Text drawn in a font that is missing can look the same whatever it says.
    if !same_words {
        return Ok(Verdict::Unsure("the sheets look the same, but the text in the two files differs".into()));
    }
    Ok(Verdict::Same)
}

/// Both sheets' extent on the older one's page, in points.
fn extent(old: &Side, new: &Side, scale: f64) -> (f64, f64) {
    let size = |s: &Side| s.doc.info.pages.get(s.page).map_or((0.0, 0.0), |p| (f64::from(p.width), f64::from(p.height)));
    let ((w, h), (nw, nh)) = (size(old), size(new));
    (w.max(nw * scale), h.max(nh * scale))
}

/// The second look.
fn alike_up_close(old: &mut Side, new: &mut Side, scale: f64, going: &mut dyn FnMut() -> bool) -> Result<bool, EditError> {
    let (w, h) = extent(old, new, scale);
    let most = (MAX_SECOND_PIXELS / (w * h).max(1.0)).sqrt() * 72.0;
    let dpi = SECOND_DPI.min(most);
    Ok(dpi <= FIRST_DPI || drawn_alike(old, new, scale, dpi, going)?.alike)
}

struct Drawn {
    alike: bool,
    /// They are alike but for a pixel's shift.
    nearly: bool,
    /// Why the pictures don't show all of both sheets, when they don't.
    left_out: Option<&'static str>,
}

fn drawn_alike(old: &mut Side, new: &mut Side, scale: f64, dpi: f64, going: &mut dyn FnMut() -> bool) -> Result<Drawn, EditError> {
    let (w, h) = extent(old, new, scale);
    let per_point = (dpi / 72.0) as f32;
    let (width, height) = (device_pixels(w as f32, per_point), device_pixels(h as f32, per_point));
    let (mut alike, mut left_out) = (true, None);
    let starts = |side: u32| (0..side).step_by((TILE - 2 * EDGE) as usize).filter(move |at| *at == 0 || side - at > 2 * EDGE);
    for y in starts(height) {
        for x in starts(width) {
            if !going() {
                return Err(EditError::Cancelled);
            }
            let tile = Tile { x, y, w: TILE.min(width - x), h: TILE.min(height - y) };
            let mut draw = |side: &mut Side, scale: f64| {
                let request = RenderRequest { page: side.page, scale: (dpi / 72.0 * scale) as f32, tile: Some(tile), ..Default::default() };
                let out = side.renderer.render(request);
                match out.error {
                    Some(why) => Err(EditError::Invalid(why)),
                    None => {
                        left_out = left_out.or_else(|| omission(side.renderer.unread(), &out.warnings));
                        Ok(out.rgba)
                    }
                }
            };
            let (a, b) = (draw(old, 1.0)?, draw(new, scale)?);
            let cut = |at: u32, len: u32, side: u32| {
                let first = if at > 0 { EDGE } else { 0 };
                let last = if at + len < side { len.saturating_sub(EDGE) } else { len };
                first as usize..last as usize
            };
            match tiles(&a, &b, tile.w as usize, &cut(x, tile.w, width), &cut(y, tile.h, height)) {
                Tiles::Alike => {}
                Tiles::Nearly => alike = false,
                Tiles::Different => return Ok(Drawn { alike: false, nearly: false, left_out }),
            }
        }
    }
    Ok(Drawn { alike, nearly: true, left_out })
}

#[derive(PartialEq, Eq)]
enum Tiles {
    Alike,
    Nearly,
    Different,
}

/// Compares the pixels in `columns` and `rows` of two pictures `width` pixels wide.
fn tiles(a: &[u8], b: &[u8], width: usize, columns: &Range<usize>, rows: &Range<usize>) -> Tiles {
    if a.len() != b.len() {
        return Tiles::Different;
    }
    let mut out = Tiles::Alike;
    for (i, (p, q)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        if p.iter().zip(q).any(|(p, q)| p.abs_diff(*q) > TOLERANCE) {
            let at = (i.checked_rem(width).unwrap_or(0), i.checked_div(width).unwrap_or(0));
            if !(columns.contains(&at.0) && rows.contains(&at.1)) {
                continue;
            }
            if [0, 1].into_iter().any(|reach| !(held(a, b, at, width, reach) && held(b, a, at, width, reach))) {
                return Tiles::Different;
            }
            out = Tiles::Nearly;
        }
    }
    out
}

/// Whether what the first picture has within `reach` pixels of `at` is in the second one within a pixel more: ink, and
/// the light between ink, that moved by up to a pixel is, however it is spread over the pixels it falls on. A mark that is
/// new, gone or clearly thicker is not.
fn held(a: &[u8], b: &[u8], at: (usize, usize), width: usize, reach: usize) -> bool {
    let (dark, light) = sums(a, at, width, reach);
    let (most_dark, most_light) = sums(b, at, width, reach + 1);
    // Rounding each pixel's cover, and crossing lines, which cover less than their sum.
    let slack = u32::from(TOLERANCE) * ((2 * reach + 3) * (2 * reach + 3)) as u32;
    let fits = |has: [u32; 3], most: [u32; 3]| has.iter().zip(most).all(|(has, most)| *has <= most + most / 8 + slack);
    fits(dark, most_dark) && fits(light, most_light)
}

/// How dark and how light the pixels within `reach` of `at` are together, by colour.
fn sums(picture: &[u8], (x, y): (usize, usize), width: usize, reach: usize) -> ([u32; 3], [u32; 3]) {
    let (mut dark, mut light) = ([0u32; 3], [0u32; 3]);
    let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
    for row in y.saturating_sub(reach)..=y + reach {
        let Some(pixels) = picture.get((row * width + left) * 4..(row * width + right) * 4) else { continue };
        for pixel in pixels.chunks_exact(4) {
            for ((dark, light), v) in dark.iter_mut().zip(&mut light).zip(pixel) {
                *dark += u32::from(255 - *v);
                *light += u32::from(*v);
            }
        }
    }
    (dark, light)
}

/// What a drawing with these warnings doesn't show.
fn omission(unread: Unread, warnings: &[RenderWarning]) -> Option<&'static str> {
    if unread.picture {
        return Some("a picture on the sheet could not be read, so it can't be checked");
    }
    if unread.font {
        return Some("a font on the sheet could not be read, so its text can't be checked");
    }
    warnings.iter().find_map(|w| match w {
        RenderWarning::ContentTruncated => Some("part of the sheet could not be drawn, so it can't be checked"),
        RenderWarning::ColourFallback => Some("a colour on the sheet could not be worked out, so it can't be checked"),
        RenderWarning::MalformedIndexedImage => Some("a picture on the sheet is damaged, so it can't be checked"),
        RenderWarning::Type3WidthsMissing => None,
    })
}

/// Whether two sheets that look different are the same without their comments, stamps and form fields.
fn marks_only(old: &Side, new: &Side, scale: f64, going: &mut dyn FnMut() -> bool) -> Result<bool, EditError> {
    let bare = |side: &Side| {
        let marks = marks(side);
        let any = !marks.is_empty();
        let config = pdfcraft_render::RenderConfig {
            hide_comments: true,
            system_fonts: false,
            annotations: Arc::new(marks.iter().filter_map(|r| Some((i32::try_from(r.num).ok()?, i32::from(r.generation), false))).collect()),
            ..side.doc.config.clone()
        };
        (any, PageRenderer::new(side.doc.display.clone(), config))
    };
    let ((any_old, mut a), (any_new, mut b)) = (bare(old), bare(new));
    if !(any_old || any_new) {
        return Ok(false);
    }
    let (mut old, mut new) = (Side { renderer: &mut a, ..*old }, Side { renderer: &mut b, ..*new });
    let bare = drawn_alike(&mut old, &mut new, scale, FIRST_DPI, going)?;
    Ok(bare.alike && bare.left_out.is_none() && alike_up_close(&mut old, &mut new, scale, going)?)
}

/// The annotation objects of a page.
fn marks(side: &Side) -> Vec<ObjRef> {
    let Some(editor) = side.doc.editor.as_ref() else { return Vec::new() };
    let Some(page) = pdfcraft_model::page_at(&editor.cos, side.page) else { return Vec::new() };
    let annots = page.dict.get(b"Annots").cloned().map(|a| editor.cos.resolve(&a));
    annots.and_then(|a| a.as_array().map(|a| a.iter().filter_map(Object::as_ref).collect())).unwrap_or_default()
}

/// What the comments and fields of a page say, whether or not it shows: a sticky note is an icon.
fn said(side: &Side) -> Vec<String> {
    let Some(editor) = side.doc.editor.as_ref() else { return Vec::new() };
    let cos = &editor.cos;
    let Some(annots) = pdfcraft_model::page_at(cos, side.page).and_then(|p| p.dict.get(b"Annots").map(|a| cos.resolve(a))) else {
        return Vec::new();
    };
    let text = |d: &Dict, key: &[u8]| {
        let said = d.get(key).map(|o| cos.resolve(o)).and_then(|o| o.as_string().map(|s| s.to_text()))?;
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        (!said.is_empty()).then_some(said)
    };
    let mut out: Vec<String> = Vec::new();
    for mark in annots.as_array().into_iter().flatten() {
        let mark = cos.resolve(mark);
        let Some(d) = mark.as_dict() else { continue };
        match d.name(b"Subtype") {
            Some(b"Link" | b"Popup") => {}
            Some(b"Widget") => {
                let parent = || d.get(b"Parent").map(|p| cos.resolve(p)).and_then(|p| text(p.as_dict()?, b"V"));
                out.extend(text(d, b"V").or_else(parent));
            }
            _ => out.extend(text(d, b"Contents")),
        }
    }
    out.sort_unstable();
    out
}

/// A page's words in reading order.
fn words(side: &mut Side) -> Vec<String> {
    let out = side.renderer.render(RenderRequest { page: side.page, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
    let mut words: Vec<String> = out.text.map(|t| crate::js::words_with(&t, |x, y| [x, y]).into_iter().map(|(w, _)| w).collect()).unwrap_or_default();
    // The order can differ when nothing visible does.
    words.sort_unstable();
    words
}

/// Whether both files describe the page, and which of its layers show, in the same objects: then it draws the same
/// whatever a renderer makes of it. With `any_colour` the operators that choose a colour may differ.
fn described_alike(old: &Side, new: &Side, any_colour: bool) -> bool {
    let (Some(a), Some(b)) = (old.doc.editor.as_ref(), new.doc.editor.as_ref()) else { return false };
    let page = |cos: &pdfcraft_cos::Document, page: usize| {
        let mut dict = pdfcraft_model::page_at(cos, page)?.dict;
        for key in [b"Parent".as_slice(), b"LastModified", b"Metadata", b"PieceInfo", b"StructParents", b"Tabs", b"Thumb", b"B", b"AA"] {
            dict.remove(key);
        }
        Some(Object::Dict(dict))
    };
    let layers = |cos: &pdfcraft_cos::Document| {
        cos.root().and_then(|r| cos.get(r).as_dict().and_then(|c| c.get(b"OCProperties").cloned())).unwrap_or(Object::Null)
    };
    let (Some(p), Some(q)) = (page(&a.cos, old.page), page(&b.cos, new.page)) else { return false };
    let mut same = Same { a: &a.cos, b: &b.cos, seen: HashSet::new(), left: MAX_OBJECTS, any_colour };
    same.objects(&p, &q, 0) && same.objects(&layers(&a.cos), &layers(&b.cos), 0)
}

/// Compares object graphs of two files.
struct Same<'a> {
    a: &'a pdfcraft_cos::Document,
    b: &'a pdfcraft_cos::Document,
    seen: HashSet<(ObjRef, ObjRef)>,
    left: usize,
    any_colour: bool,
}

impl Same<'_> {
    fn objects(&mut self, p: &Object, q: &Object, depth: usize) -> bool {
        if depth > MAX_DEPTH || self.left == 0 {
            return false;
        }
        self.left -= 1;
        match (p, q) {
            (Object::Ref(x), Object::Ref(y)) => {
                // A pair met before is being compared already, or was the same.
                if !self.seen.insert((*x, *y)) {
                    return true;
                }
                let (x, y) = (self.a.get(*x), self.b.get(*y));
                self.objects(&x, &y, depth + 1)
            }
            (Object::Ref(x), _) => {
                let x = self.a.get(*x);
                self.objects(&x, q, depth + 1)
            }
            (_, Object::Ref(y)) => {
                let y = self.b.get(*y);
                self.objects(p, &y, depth + 1)
            }
            (Object::Array(x), Object::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| self.objects(p, q, depth + 1)),
            (Object::Dict(x), Object::Dict(y)) => self.dicts(x, y, depth),
            (Object::Stream(x), Object::Stream(y)) if x.raw[..] == y.raw[..] => self.dicts(&x.dict, &y.dict, depth),
            (Object::Stream(x), Object::Stream(y)) if self.any_colour => {
                let bare = |d: &Dict| {
                    let mut d = d.clone();
                    for key in [b"Length".as_slice(), b"Filter", b"DecodeParms"] {
                        d.remove(key);
                    }
                    d
                };
                x.dict.name(b"Subtype") != Some(b"Image") && uncoloured(x) == uncoloured(y) && self.dicts(&bare(&x.dict), &bare(&y.dict), depth)
            }
            _ => p == q,
        }
    }

    fn dicts(&mut self, x: &Dict, y: &Dict, depth: usize) -> bool {
        // An annotation's way back to its page, where it leads and when it was made never show. Only an annotation's:
        // elsewhere the same keys can be a font's or a picture's name.
        let annotation = |d: &Dict| d.contains(b"Rect") && d.contains(b"Subtype");
        let mark = annotation(x) && annotation(y);
        let counts = |k: &[u8]| !(mark && matches!(k, b"P" | b"Parent" | b"StructParent" | b"M" | b"NM" | b"CreationDate" | b"A" | b"AA" | b"Dest"));
        let keys = |d: &Dict| d.iter().filter(|(k, _)| counts(k)).count();
        keys(x) == keys(y) && x.iter().filter(|(k, _)| counts(k)).all(|(k, v)| y.get(k).is_some_and(|w| self.objects(v, w, depth + 1)))
    }
}

/// An operator of a content stream with its operands.
type Operation = (Vec<u8>, Vec<Object>);

/// The operators of a content stream but those that choose a colour, or its bytes when they can't all be read.
fn uncoloured(stream: &pdfcraft_cos::Stream) -> Result<Vec<Operation>, Vec<u8>> {
    let Ok(data) = stream.decoded() else { return Err(stream.raw.to_vec()) };
    let parsed = pdfcraft_content::parse(&data);
    if parsed.skipped > 0 || parsed.ops.iter().any(|op| op.inline.is_some()) {
        return Err(data.to_vec());
    }
    let colour = |op: &pdfcraft_content::Op| ["g", "G", "rg", "RG", "k", "K", "cs", "CS", "sc", "SC", "scn", "SCN"].iter().any(|c| op.is(c));
    Ok(parsed.ops.into_iter().filter(|op| !colour(op)).map(|op| (op.op, op.operands)).collect())
}
