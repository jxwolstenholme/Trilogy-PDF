//! Whether two sheets look the same.
//!
//! The answer is "the same" only when nothing visible differs, so every doubt counts against it: the sheets are drawn
//! as the viewer draws them, comments and fields included, and compared pixel by pixel with next to no tolerance, first
//! at a plotter's proof resolution and, when nothing was found, again at twice that. A page whose drawing left
//! something out can't be vouched for, whatever its pixels say, unless both files describe it in the same words.
//!
//! Sheets are drawn in tiles, so a pair of A0 sheets needs the memory of two tiles and not of two sheets.

use std::collections::HashSet;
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
        /// Nothing moved or grew by more than a pixel of the first look: the other way to round a coordinate, or a line
        /// moved by a fifth of a millimetre.
        tiny: bool,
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
    let first = drawn_alike(old, new, scale, FIRST_DPI, going)?;
    if !first.alike {
        return Ok(Verdict::Different { marks_only: marks_only(old, new, scale, going)?, tiny: first.nearly });
    }
    let as_written = scale == 1.0 && described_alike(old, new);
    if as_written {
        return Ok(Verdict::Same);
    }
    if let Some(why) = first.left_out {
        return Ok(Verdict::Unsure(why.into()));
    }
    if !alike_up_close(old, new, scale, going)? {
        return Ok(Verdict::Different { marks_only: false, tiny: true });
    }
    // Text drawn in a font that is missing can look the same whatever it says.
    if words(old) != words(new) {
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
    for y in (0..height).step_by(TILE as usize) {
        for x in (0..width).step_by(TILE as usize) {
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
            match tiles(&a, &b, tile.w as usize) {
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

/// Compares two pictures `width` pixels wide.
fn tiles(a: &[u8], b: &[u8], width: usize) -> Tiles {
    if a.len() != b.len() {
        return Tiles::Different;
    }
    let mut out = Tiles::Alike;
    for (i, (p, q)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        if p.iter().zip(q).any(|(p, q)| p.abs_diff(*q) > TOLERANCE) {
            if !(within(p, b, i, width) && within(q, a, i, width)) {
                return Tiles::Different;
            }
            out = Tiles::Nearly;
        }
    }
    out
}

/// Whether the colour of pixel `at` lies between those the other picture has there and on the pixels around.
fn within(pixel: &[u8], other: &[u8], at: usize, width: usize) -> bool {
    let (mut low, mut high) = ([255u8; 4], [0u8; 4]);
    let column = at.checked_rem(width).unwrap_or(0);
    let around = (0..9usize).filter(|k| (k % 3 != 0 || column > 0) && (k % 3 != 2 || column + 1 < width));
    for k in around {
        // From the pixel above and to the left.
        let Some(i) = (at + (k / 3) * width + k % 3).checked_sub(width + 1) else { continue };
        let Some(near) = other.get(i * 4..i * 4 + 4) else { continue };
        for ((low, high), v) in low.iter_mut().zip(&mut high).zip(near) {
            *low = (*low).min(*v);
            *high = (*high).max(*v);
        }
    }
    pixel.iter().zip(low.iter().zip(high)).all(|(v, (low, high))| (low.saturating_sub(TOLERANCE)..=high.saturating_add(TOLERANCE)).contains(v))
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

/// A page's words in reading order.
fn words(side: &mut Side) -> Vec<String> {
    let out = side.renderer.render(RenderRequest { page: side.page, kind: RequestKind::Text, scale: 1.0, ..Default::default() });
    let mut words: Vec<String> = out.text.map(|t| crate::js::words_with(&t, |x, y| [x, y]).into_iter().map(|(w, _)| w).collect()).unwrap_or_default();
    // The order can differ when nothing visible does.
    words.sort_unstable();
    words
}

/// Whether both files describe the page, and which of its layers show, in the same objects: then it draws the same
/// whatever a renderer makes of it.
fn described_alike(old: &Side, new: &Side) -> bool {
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
    let mut same = Same { a: &a.cos, b: &b.cos, seen: HashSet::new(), left: MAX_OBJECTS };
    same.objects(&p, &q, 0) && same.objects(&layers(&a.cos), &layers(&b.cos), 0)
}

/// Compares object graphs of two files.
struct Same<'a> {
    a: &'a pdfcraft_cos::Document,
    b: &'a pdfcraft_cos::Document,
    seen: HashSet<(ObjRef, ObjRef)>,
    left: usize,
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
            (Object::Stream(x), Object::Stream(y)) => x.raw[..] == y.raw[..] && self.dicts(&x.dict, &y.dict, depth),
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
