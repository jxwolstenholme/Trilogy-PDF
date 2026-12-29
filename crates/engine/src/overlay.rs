//! Overlay two drawings: a new document whose pages draw the older revision in one colour and the
//! newer one in another. Lines both share turn dark, so what stays coloured is what changed.
//!
//! The result stays vector: each page is copied as a form XObject (ISO 32000-2 §8.10) into an
//! isolated transparency group (§11.6.6) that turns it to shades of grey and then to shades of its
//! colour, and the newer group multiplies onto the older one. Each revision is an optional content
//! group of its own (§8.11), so the Layers panel shows or hides it.

use pdfcraft_cos::{Dict, Document, ObjRef, Object, Stream};

use crate::{DocId, EditError, Rgb, Session};

/// Where the newer drawing goes on the older one, in display points: origin at the page's top
/// left, y down. It is scaled and turned about that origin, then moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub scale: f64,
    /// Clockwise, in degrees.
    pub degrees: f64,
    pub offset: [f64; 2],
}

impl Default for Placement {
    fn default() -> Self {
        Self { scale: 1.0, degrees: 0.0, offset: [0.0; 2] }
    }
}

impl Placement {
    /// The placement that puts points of the newer drawing on the same points of the older one,
    /// as `(newer, older)` pairs: one pair moves it; two also scale and turn it.
    pub fn from_points(pairs: &[([f64; 2], [f64; 2])]) -> Result<Self, EditError> {
        let placement = match pairs {
            [(new, old)] => Self { offset: [old[0] - new[0], old[1] - new[1]], ..Self::default() },
            [(new_a, old_a), (new_b, old_b)] => {
                let across = |a: &[f64; 2], b: &[f64; 2]| (b[0] - a[0], b[1] - a[1]);
                let (nx, ny) = across(new_a, new_b);
                let (ox, oy) = across(old_a, old_b);
                if nx.hypot(ny) < 1.0 || ox.hypot(oy) < 1.0 {
                    return Err(EditError::Invalid("the two alignment points need to be further apart".into()));
                }
                let turned = Self { scale: ox.hypot(oy) / nx.hypot(ny), degrees: (oy.atan2(ox) - ny.atan2(nx)).to_degrees(), offset: [0.0; 2] };
                let at = turned.apply(*new_a);
                Self { offset: [old_a[0] - at[0], old_a[1] - at[1]], ..turned }
            }
            _ => return Err(EditError::Invalid("aligning drawings takes one or two pairs of points".into())),
        };
        placement.validate()?;
        Ok(placement)
    }

    /// Where a point of the newer drawing lands.
    pub fn apply(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        [(x * cos - y * sin) * self.scale + self.offset[0], (x * sin + y * cos) * self.scale + self.offset[1]]
    }

    fn validate(&self) -> Result<(), EditError> {
        let finite = [self.scale, self.degrees, self.offset[0], self.offset[1]].iter().all(|v| v.is_finite());
        if !finite || !(0.01..=100.0).contains(&self.scale) || self.offset.iter().any(|v| v.abs() > 1e6) {
            return Err(EditError::Invalid("the alignment's scale must be 0.01 to 100 and its offset at most 1000000 points".into()));
        }
        Ok(())
    }
}

/// How to overlay two documents.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayOptions {
    pub old_colour: Rgb,
    pub new_colour: Rgb,
    pub placement: Placement,
    /// Scale each newer page to the older page's width before `placement`, for the same drawing
    /// on two sheet sizes (A1 and A3).
    pub fit: bool,
    /// The 0-based pages to lay on each other, as `(older, newer)`. Empty: page n on page n, with
    /// a page only one document has drawn alone.
    pub pages: Vec<(usize, usize)>,
}

impl Default for OverlayOptions {
    fn default() -> Self {
        Self { old_colour: [0.88, 0.11, 0.14], new_colour: [0.0, 0.42, 0.9], placement: Placement::default(), fit: true, pages: Vec::new() }
    }
}

/// One revision's page: its size as displayed, in points.
pub(crate) struct Sheet<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) page: usize,
    pub(crate) size: (f64, f64),
}

/// The layers of the older and the newer revision in the document an overlay goes into.
pub(crate) struct Revisions {
    old: ObjRef,
    new: ObjRef,
}

/// An overlay not yet on a page: its content, and the resources that names.
pub(crate) struct Drawn {
    content: String,
    resources: Dict,
}

impl Revisions {
    /// Adds the two layers to `out`, each named for the file or files its revision came from.
    pub(crate) fn add(out: &mut Document, old: &str, new: &str) -> Result<Self, EditError> {
        Ok(Self {
            old: pdfcraft_annot::ensure_layer(out, &layer_name("Old", old))?,
            new: pdfcraft_annot::ensure_layer(out, &layer_name("New", new))?,
        })
    }

    /// Draws `new` over `old`, for a page of the older sheet's size; a sheet without a partner is drawn alone.
    pub(crate) fn draw(&self, out: &mut Document, old: Option<&Sheet>, new: Option<&Sheet>, options: &OverlayOptions) -> Result<Drawn, EditError> {
        let size = old.or(new).map_or((0.0, 0.0), |s| s.size);
        let (w, h) = size;
        let mut forms = Dict::new();
        let mut content = String::new();
        if let Some(s) = old {
            let form = tinted(out, s, size, options.old_colour, matrix(&Placement::default(), 1.0, s.size, h))?;
            forms.set(b"Old".to_vec(), Object::Ref(form));
            content.push_str("/OC /LayerOld BDC\nq /Over gs /Old Do Q\nEMC\n");
        }
        if let Some(s) = new {
            let fit = if options.fit && old.is_some() && s.size.0 > 0.0 { w / s.size.0 } else { 1.0 };
            let placement = if old.is_some() { options.placement } else { Placement::default() };
            let form = tinted(out, s, size, options.new_colour, matrix(&placement, fit, s.size, h))?;
            forms.set(b"New".to_vec(), Object::Ref(form));
            content.push_str("/OC /LayerNew BDC\nq /Over gs /New Do Q\nEMC\n");
        }
        let resources = dict(vec![
            ("XObject", Object::Dict(forms)),
            ("ExtGState", Object::Dict(dict(vec![("Over", blend("Multiply"))]))),
            ("Properties", Object::Dict(dict(vec![("LayerOld", Object::Ref(self.old)), ("LayerNew", Object::Ref(self.new))]))),
        ]);
        Ok(Drawn { content, resources })
    }
}

impl Drawn {
    /// Makes this what `page` draws.
    pub(crate) fn put_on(self, out: &mut Document, page: ObjRef) -> Result<(), EditError> {
        let group = dict(vec![("Type", Object::name("Group")), ("S", Object::name("Transparency")), ("CS", Object::name("DeviceRGB"))]);
        let stream = out.add(Object::Stream(Stream::flate(Dict::new(), self.content.as_bytes())));
        out.update_dict(page, |d| {
            d.set(b"Contents".to_vec(), Object::Ref(stream));
            d.set(b"Resources".to_vec(), Object::Dict(self.resources));
            d.set(b"Group".to_vec(), Object::Dict(group));
        })
        .map_err(|e| EditError::Invalid(e.to_string()))
    }
}

fn reals(v: &[f64]) -> Object {
    Object::Array(v.iter().map(|v| Object::Real(*v)).collect())
}

fn dict(entries: Vec<(&str, Object)>) -> Dict {
    let mut d = Dict::new();
    for (k, v) in entries {
        d.set(k.as_bytes().to_vec(), v);
    }
    d
}

fn blend(mode: &str) -> Object {
    Object::Dict(dict(vec![("Type", Object::name("ExtGState")), ("BM", Object::name(mode))]))
}

/// `sheet` drawn in shades of `colour` on white, as a transparency group the size of the page.
fn tinted(out: &mut Document, sheet: &Sheet, page: (f64, f64), colour: Rgb, matrix: [f64; 6]) -> Result<ObjRef, EditError> {
    let (form, size) = pdfcraft_organize::page_as_form(out, sheet.doc, sheet.page)?;
    // The form is in user-space units, which `/UserUnit` may make other than points.
    let unit = if size.0 > 0.0 { sheet.size.0 / size.0 } else { 1.0 };
    let [a, b, c, d, e, f] = matrix;
    let (w, h) = page;
    let [red, green, blue] = colour;
    // White paper, in a `q … Q` of its own: a form starts with its caller's graphics state, and a
    // page that names no colour counts on black. Then the drawing; its colours taken out; then black raised to `colour`, which leaves
    // white white.
    let content = format!(
        "q 1 1 1 rg 0 0 {w:.4} {h:.4} re f Q\nq {:.8} {:.8} {:.8} {:.8} {e:.4} {f:.4} cm /Page Do Q\n\
         /Grey gs 0.5 0.5 0.5 rg 0 0 {w:.4} {h:.4} re f\n/Tint gs {red:.4} {green:.4} {blue:.4} rg 0 0 {w:.4} {h:.4} re f\n",
        a * unit,
        b * unit,
        c * unit,
        d * unit,
    );
    let resources = dict(vec![
        ("XObject", Object::Dict(dict(vec![("Page", Object::Ref(form))]))),
        ("ExtGState", Object::Dict(dict(vec![("Grey", blend("Saturation")), ("Tint", blend("Screen"))]))),
    ]);
    let group = dict(vec![
        ("Type", Object::name("Group")),
        ("S", Object::name("Transparency")),
        ("CS", Object::name("DeviceRGB")),
        ("I", Object::Bool(true)),
    ]);
    let form = dict(vec![
        ("Type", Object::name("XObject")),
        ("Subtype", Object::name("Form")),
        ("BBox", reals(&[0.0, 0.0, w, h])),
        ("Group", Object::Dict(group)),
        ("Resources", Object::Dict(resources)),
    ]);
    Ok(out.add(Object::Stream(Stream::flate(form, content.as_bytes()))))
}

/// The content matrix, on a page `height` tall, of a sheet `size.1` tall placed by `p` after
/// scaling by `fit`: both y axes point up there and down in display points.
fn matrix(p: &Placement, fit: f64, size: (f64, f64), height: f64) -> [f64; 6] {
    let p = Placement { scale: p.scale * fit, ..*p };
    let at = |x: f64, y: f64| {
        let [x, y] = p.apply([x, size.1 - y]);
        [x, height - y]
    };
    let ([ox, oy], [ax, ay], [bx, by]) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0));
    [ax - ox, ay - oy, bx - ox, by - oy, ox, oy]
}

/// A layer's name: which revision, and the file it came from.
fn layer_name(revision: &str, file: &str) -> String {
    let mut name: String = format!("{revision}: {file}").chars().filter(|c| !c.is_control()).collect();
    while name.len() > pdfcraft_annot::MAX_LAYER_NAME {
        name.pop();
    }
    name
}

impl Session {
    /// The bytes of a new document that overlays `new` on `old` (see [`OverlayOptions`]).
    /// Comments and measurements are not copied; the pages' own drawing is. Both documents must
    /// allow copying their pages.
    pub fn overlay(&self, old: DocId, new: DocId, options: &OverlayOptions) -> Result<std::sync::Arc<Vec<u8>>, EditError> {
        options.placement.validate()?;
        if options.old_colour.iter().chain(&options.new_colour).any(|v| !(0.0..=1.0).contains(v)) {
            return Err(EditError::Invalid("overlay colours must be between 0 and 1".into()));
        }
        let (a, b) = (self.cos(old)?, self.cos(new)?);
        if [a, b].iter().any(|d| d.permissions().is_some_and(|p| !p.extract_pages())) {
            return Err(EditError::NotPermitted("copying pages into an overlay"));
        }
        let (a_doc, b_doc) = (self.get(old).ok_or(EditError::NoDocument)?, self.get(new).ok_or(EditError::NoDocument)?);
        let sheet = |of: &crate::Document, page: usize| of.info.pages.get(page).map(|p| (f64::from(p.width), f64::from(p.height)));
        let pairs: Vec<(Option<Sheet>, Option<Sheet>)> = if options.pages.is_empty() {
            (0..a_doc.info.pages.len().max(b_doc.info.pages.len()))
                .map(|page| {
                    (sheet(a_doc, page).map(|size| Sheet { doc: a, page, size }), sheet(b_doc, page).map(|size| Sheet { doc: b, page, size }))
                })
                .collect()
        } else {
            options
                .pages
                .iter()
                .map(|(x, y)| {
                    let missing = |n: usize| EditError::Invalid(format!("there is no page {}", n.saturating_add(1)));
                    let one = sheet(a_doc, *x).map(|size| Sheet { doc: a, page: *x, size }).ok_or_else(|| missing(*x))?;
                    let two = sheet(b_doc, *y).map(|size| Sheet { doc: b, page: *y, size }).ok_or_else(|| missing(*y))?;
                    Ok((Some(one), Some(two)))
                })
                .collect::<Result<_, EditError>>()?
        };
        // Pages the size of the older sheet, so its measurements and scale still fit.
        let sizes: Vec<(f64, f64, Dict, Vec<u8>)> =
            pairs.iter().filter_map(|(x, y)| x.as_ref().or(y.as_ref())).map(|s| (s.size.0, s.size.1, Dict::new(), Vec::new())).collect();
        let mut out = pdfcraft_create::from_contents(&sizes).map_err(|e| EditError::Invalid(e.to_string()))?;
        // Two pages of one file: the file's name alone would call both layers the same.
        let named = |name: &str, page: Option<usize>| match page.filter(|_| old == new) {
            Some(page) => format!("page {} of {name}", page.saturating_add(1)),
            None => name.to_owned(),
        };
        let only = if let [pair] = options.pages[..] { Some(pair) } else { None };
        let revisions = Revisions::add(&mut out, &named(&a_doc.name, only.map(|p| p.0)), &named(&b_doc.name, only.map(|p| p.1)))?;
        let refs = pdfcraft_annot::page_refs(&out)?;
        for (page, (x, y)) in refs.iter().zip(&pairs) {
            revisions.draw(&mut out, x.as_ref(), y.as_ref(), options)?.put_on(&mut out, *page)?;
        }
        self.write_new(&out)
    }
}
