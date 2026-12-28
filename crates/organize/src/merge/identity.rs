//! When two markups are the same markup: what a markup says and shows, read so that the copies
//! other PDF programs save (numbers written another way, names given anew, private keys dropped)
//! still read as the same.

use std::collections::{HashMap, HashSet};

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};

use super::MERGED_FROM;

/// How far apart, in points, two coordinates of the same markup may be.
const NEAR: f64 = 0.05;
/// How far apart two colour values or opacities, 0 to 1, may be: programs round them to 8 bits or
/// to whole percents.
const SHADE: f64 = 0.0055;
/// The side of the squares that markups are looked up by, in points.
const CELL: f64 = 16.0;
/// How deep and how many values of an entry are read. One past this reads as far as it goes.
const DEPTH: usize = 6;
const MAX_VALUES: usize = 200_000;
/// How much of the attached files and stamps' pictures of one document is read to tell them apart.
const MAX_ART_BYTES: usize = 512 << 20;
const MAX_ART_OBJECTS: usize = 512;

/// What a markup says and shows, in parts that are compared each in its own way.
#[derive(Clone, Debug, Default)]
pub(super) struct Look {
    /// Compared exactly: the type, the text, the author, the status, the layer.
    words: Vec<u8>,
    /// Coordinates and widths, in points.
    coords: Vec<f64>,
    /// Its colours and the formatting of its text.
    face: Face,
    /// Scales and the like, compared by proportion.
    fine: Vec<f64>,
    /// The picture of a stamp, or the content of an attached file.
    art: Option<u128>,
    /// `/M` as written.
    modified: Option<String>,
}

/// The part of a [`Look`] that giving a markup another colour changes.
#[derive(Clone, Debug, Default)]
pub(super) struct Face {
    /// Colours and opacity.
    shades: Vec<f64>,
    /// The formatted text, when it is given: a program that keeps only plain text drops it.
    rich: Option<u128>,
}

impl Face {
    fn read(doc: &Document, d: &Dict) -> Self {
        let mut look = Look::default();
        look.read_drawing(doc, d);
        look.read_formatting(doc, d);
        look.face
    }

    /// `dated`: whether both have the same date of change; `None` when one has none.
    fn same(&self, other: &Self, dated: Option<bool>) -> bool {
        near(&self.shades, &other.shades, SHADE)
            && match (self.rich, other.rich) {
                (Some(a), Some(b)) => a == b,
                (None, None) => true,
                // A program may write formatting out where there was none, or keep only the plain
                // text; a person who formats the text changes its date.
                (Some(_), None) => dated == Some(true),
                (None, Some(_)) => dated != Some(false),
            }
    }

    fn object(&self) -> Object {
        let mut d = Dict::new();
        d.set(b"Shades".to_vec(), Object::Array(self.shades.iter().map(|v| Object::Real(*v)).collect()));
        if let Some(rich) = self.rich {
            d.set(b"Text".to_vec(), PdfString::literal(format!("{rich:032x}").into_bytes()));
        }
        Object::Dict(d)
    }

    fn noted(doc: &Document, origin: &Dict, key: &[u8]) -> Option<Self> {
        let held = doc.resolve(origin.get(key)?);
        let d = held.as_dict()?;
        let mut shades = Vec::new();
        numbers(doc, d.get(b"Shades")?, 1, &mut shades);
        Some(Self { shades, rich: text(doc, d, b"Text").and_then(|k| u128::from_str_radix(&k, 16).ok()) })
    }
}

fn near(a: &[f64], b: &[f64], by: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by)
}

/// 128-bit FNV-1a: stable between versions, as it is saved in the document.
struct Fnv(u128);

impl Fnv {
    fn new() -> Self {
        Self(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u128::from(*b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    }
}

pub(super) fn text(doc: &Document, d: &Dict, key: &[u8]) -> Option<String> {
    let held = doc.resolve(d.get(key)?);
    let s = held.as_string()?.to_text();
    let s = s.trim_matches('\0').replace("\r\n", "\n").replace('\r', "\n");
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn numbers(doc: &Document, o: &Object, depth: usize, out: &mut Vec<f64>) {
    let held = doc.resolve(o);
    match &*held {
        Object::Array(items) if depth > 0 => {
            for item in items {
                if out.len() >= MAX_VALUES {
                    return;
                }
                numbers(doc, item, depth.saturating_sub(1), out);
            }
        }
        other => out.extend(other.as_f64().filter(|v| v.is_finite())),
    }
}

/// Every value of `o`: words and structure to `words`, numbers to `fine`. `left` bounds how many.
fn flatten(doc: &Document, o: &Object, depth: usize, left: &mut usize, words: &mut Vec<u8>, fine: &mut Vec<f64>) {
    let Some(next) = left.checked_sub(1) else { return };
    *left = next;
    let held = doc.resolve(o);
    match &*held {
        Object::Name(n) => words.extend_from_slice(n),
        Object::String(s) => words.extend_from_slice(s.to_text().as_bytes()),
        Object::Bool(b) => words.push(if *b { b'1' } else { b'0' }),
        Object::Array(items) if depth > 0 => {
            words.push(b'[');
            for item in items {
                flatten(doc, item, depth.saturating_sub(1), left, words, fine);
            }
            words.push(b']');
        }
        Object::Dict(d) if depth > 0 => {
            words.push(b'<');
            let mut entries: Vec<_> = d.iter().filter(|(k, _)| k.as_slice() != b"Type").collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            for (key, value) in entries {
                words.extend_from_slice(key);
                flatten(doc, value, depth.saturating_sub(1), left, words, fine);
            }
            words.push(b'>');
        }
        other => fine.extend(other.as_f64().filter(|v| v.is_finite())),
    }
    words.push(0);
}

/// Reads what stamps and attachments of one document hold, each once however many show it.
#[derive(Default)]
pub(super) struct Art {
    read: HashMap<ObjRef, Option<u128>>,
    bytes: usize,
}

impl Art {
    /// The picture that makes a stamp the stamp it is, or the file or sound that is attached.
    fn of(&mut self, doc: &Document, d: &Dict, subtype: &[u8]) -> Option<u128> {
        match subtype {
            b"Stamp" => {
                let ap = doc.resolve(d.get(b"AP")?);
                self.held(doc, ap.as_dict()?.get(b"N")?)
            }
            b"FileAttachment" => {
                let file = doc.resolve(d.get(b"FS")?);
                let files = doc.resolve(file.as_dict()?.get(b"EF")?);
                let files = files.as_dict()?;
                self.held(doc, files.get(b"UF").or_else(|| files.get(b"F"))?)
            }
            b"Sound" => self.held(doc, d.get(b"Sound")?),
            _ => None,
        }
    }

    fn held(&mut self, doc: &Document, o: &Object) -> Option<u128> {
        let Some(r) = o.as_ref() else { return self.hash(doc, o) };
        if let Some(known) = self.read.get(&r) {
            return *known;
        }
        let hash = self.hash(doc, o);
        self.read.insert(r, hash);
        hash
    }

    /// What the objects `o` leads to hold: dictionaries in key order, streams as decoded. `None`
    /// when it holds no stream or the document has had [`MAX_ART_BYTES`] read already.
    fn hash(&mut self, doc: &Document, o: &Object) -> Option<u128> {
        let mut hash = Fnv::new();
        let mut seen = HashSet::new();
        let mut pending = vec![o.clone()];
        let mut any = false;
        while let Some(o) = pending.pop() {
            if let Some(r) = o.as_ref()
                && (!seen.insert(r) || seen.len() > MAX_ART_OBJECTS)
            {
                continue;
            }
            let held = doc.resolve(&o);
            if let Object::Stream(s) = &*held {
                let left = MAX_ART_BYTES.checked_sub(self.bytes).filter(|left| *left > 0)?;
                let data = s.decoded_within(left).unwrap_or_else(|_| s.raw.iter().copied().take(left).collect());
                self.bytes = self.bytes.saturating_add(data.len());
                hash.write(&data);
                any = true;
            }
            match &*held {
                Object::Array(items) => pending.extend(items.iter().rev().cloned()),
                Object::Name(n) => hash.write(n),
                Object::String(s) => hash.write(&s.bytes),
                other => {
                    if let Some(v) = other.as_f64() {
                        hash.write(format!("{v:.3}").as_bytes());
                    } else if let Some(d) = other.as_dict() {
                        // How a stream is stored, its layer and its place in the document are not
                        // what it shows.
                        let mut kept: Vec<_> = d.iter().filter(|(k, _)| !NOT_SHOWN.contains(&k.as_slice())).collect();
                        kept.sort_by(|a, b| b.0.cmp(a.0));
                        for (key, value) in kept {
                            hash.write(key);
                            pending.push(value.clone());
                        }
                    }
                }
            }
        }
        any.then_some(hash.0)
    }
}

/// Entries that [`Art`] leaves out.
const NOT_SHOWN: [&[u8]; 11] =
    [b"Type", b"Length", b"Filter", b"DecodeParms", b"OC", b"Name", b"Parent", b"P", b"StructParent", b"StructParents", b"Params"];

impl Look {
    pub(super) fn read(doc: &Document, d: &Dict, subtype: &[u8], art: &mut Art) -> Self {
        let mut look = Look { modified: text(doc, d, b"M"), ..Self::default() };
        let mut left = MAX_VALUES;
        look.words.extend_from_slice(subtype);
        look.words.push(0);
        for key in [b"T".as_slice(), b"Contents", b"Subj", b"State", b"StateModel"] {
            look.words.extend_from_slice(text(doc, d, key).unwrap_or_default().as_bytes());
            look.words.push(0);
        }
        // `/None` is what a line without ends means; a program may write it out.
        let plain = |o: &Object| match &*doc.resolve(o) {
            Object::Name(n) => n.as_slice() == b"None",
            Object::Array(a) => a.iter().all(|e| doc.resolve(e).as_name() == Some(b"None".as_slice())),
            _ => false,
        };
        for key in [b"IT".as_slice(), b"Name", b"LE", b"Sy", b"Cap", b"CP", b"CO", b"LL", b"LLE", b"LLO", b"Q", b"BE", b"Measure"] {
            if let Some(v) = d.get(key).filter(|v| key != b"LE" || !plain(v)) {
                look.words.extend_from_slice(key);
                flatten(doc, v, DEPTH, &mut left, &mut look.words, &mut look.fine);
            }
        }
        let mut own: Vec<_> = d.iter().filter(|(k, _)| k.starts_with(b"PCMeasure")).collect();
        own.sort_by(|a, b| a.0.cmp(b.0));
        for (key, value) in own {
            look.words.extend_from_slice(key);
            flatten(doc, value, DEPTH, &mut left, &mut look.words, &mut look.fine);
        }
        let layer = d.get(b"OC").map(|o| doc.resolve(o)).and_then(|g| g.as_dict().and_then(|g| crate::layer_name(doc, g)));
        look.words.extend_from_slice(layer.unwrap_or_default().as_bytes());
        look.words.push(0);
        look.read_place(doc, d, subtype);
        look.read_drawing(doc, d);
        look.read_turn(doc, d, subtype);
        look.art = art.of(doc, d, subtype);
        look.read_formatting(doc, d);
        look
    }

    fn read_formatting(&mut self, doc: &Document, d: &Dict) {
        self.face.rich = d.get(b"RC").map(|o| doc.resolve(o)).and_then(|rc| {
            let rc = match &*rc {
                Object::String(s) => s.to_text(),
                Object::Stream(s) => String::from_utf8_lossy(&s.decoded_within(1 << 20).ok()?).into_owned(),
                _ => return None,
            };
            let mut hash = Fnv::new();
            for word in rc.split_whitespace() {
                hash.write(word.as_bytes());
            }
            Some(hash.0)
        });
    }

    /// Where it is: its own points when it has them, as `/Rect` then only surrounds them.
    fn read_place(&mut self, doc: &Document, d: &Dict, subtype: &[u8]) {
        for key in [b"L".as_slice(), b"Vertices", b"InkList", b"QuadPoints", b"CL"] {
            if let Some(v) = d.get(key) {
                numbers(doc, v, 3, &mut self.coords);
            }
        }
        if !self.coords.is_empty() && subtype != b"FreeText" {
            return;
        }
        let mut rect = Vec::new();
        if let Some(v) = d.get(b"Rect") {
            numbers(doc, v, 1, &mut rect);
        }
        if let [a, b, c, e] = rect[..] {
            let (left, top) = (a.min(c), b.max(e));
            self.coords.extend([left, top]);
            // An icon is drawn at one size from that corner, whatever the rectangle.
            if !matches!(subtype, b"Text" | b"FileAttachment" | b"Sound") {
                self.coords.extend([a.max(c), b.min(e)]);
            }
        }
    }

    /// How far it is turned, and how far inside `/Rect` it is drawn.
    fn read_turn(&mut self, doc: &Document, d: &Dict, subtype: &[u8]) {
        let turn = d.get(b"Rotate").and_then(|v| doc.resolve(v).as_f64()).filter(|v| v.is_finite()).unwrap_or(0.0);
        self.coords.push(turn.rem_euclid(360.0));
        if matches!(subtype, b"FreeText" | b"Square" | b"Circle" | b"Caret") {
            let mut inset = Vec::new();
            if let Some(v) = d.get(b"RD") {
                numbers(doc, v, 1, &mut inset);
            }
            inset.resize(4, 0.0);
            self.coords.append(&mut inset);
        }
    }

    /// Its colours, opacity and line.
    fn read_drawing(&mut self, doc: &Document, d: &Dict) {
        for key in [b"C".as_slice(), b"IC"] {
            let mut colour = Vec::new();
            if let Some(v) = d.get(key) {
                numbers(doc, v, 1, &mut colour);
            }
            // How many numbers there are says which colour space they are in.
            self.face.shades.push(colour.len() as f64);
            self.face.shades.extend(colour);
        }
        let number = |key: &[u8]| d.get(key).and_then(|v| doc.resolve(v).as_f64()).filter(|v| v.is_finite());
        let opacity = number(b"CA").unwrap_or(1.0);
        self.face.shades.extend([opacity, number(b"ca").unwrap_or(opacity)]);
        // The text's font, size and colour, in whatever order: "/Helv 12 Tf 1 0 0 rg".
        let mut size = Vec::new();
        for token in text(doc, d, b"DA").unwrap_or_default().split_whitespace() {
            match token.parse::<f64>() {
                Ok(v) if v.is_finite() => size.push(v),
                _ if token.starts_with('/') => self.words.extend_from_slice(token.as_bytes()),
                _ if token == "Tf" => self.coords.append(&mut size),
                _ => self.face.shades.append(&mut size),
            }
        }
        let style = d.get(b"BS").map(|v| doc.resolve(v));
        let style = style.as_deref().and_then(Object::as_dict);
        let mut border = Vec::new();
        if let Some(v) = d.get(b"Border") {
            numbers(doc, v, 1, &mut border);
        }
        let width = style.and_then(|s| s.get(b"W")).and_then(|w| doc.resolve(w).as_f64()).or(border.get(2).copied());
        self.coords.push(width.unwrap_or(1.0));
        let dashed = style.is_some_and(|s| s.get(b"S").is_some_and(|v| doc.resolve(v).as_name() == Some(b"D".as_slice())));
        self.words.push(if dashed { b'D' } else { b'S' });
        if let Some(dash) = style.filter(|_| dashed).and_then(|s| s.get(b"D")) {
            numbers(doc, dash, 1, &mut self.coords);
        }
    }

    /// Whether both say and show the same, but for their colours and the formatting of their text.
    pub(super) fn same_but_face(&self, other: &Look) -> bool {
        let fine = self.fine.len() == other.fine.len()
            && self.fine.iter().zip(&other.fine).all(|(a, b)| (a - b).abs() <= 1e-9_f64.max(a.abs().max(b.abs()) * 1e-5));
        self.words == other.words
            && near(&self.coords, &other.coords, NEAR)
            && fine
            // Saved again, a picture may be stored another way: the same date says it is the same.
            && (self.art.is_none() || other.art.is_none() || self.art == other.art || self.same_date(other))
    }

    /// [`Self::same_date`], or `None` when one of them has no date.
    fn dated(&self, other: &Look) -> Option<bool> {
        self.modified.as_ref().zip(other.modified.as_ref()).map(|(a, b)| a == b)
    }

    /// Both have the same date of change, and have one.
    pub(super) fn same_date(&self, other: &Look) -> bool {
        self.modified.is_some() && self.modified == other.modified
    }

    /// The content as a number that is the same whenever the same file is read. `was`: with this
    /// face instead of its own.
    fn key(&self, was: Option<&Face>) -> u128 {
        let face = was.unwrap_or(&self.face);
        let mut hash = Fnv::new();
        hash.write(&self.words);
        for (values, places) in [(&self.coords, 2), (&face.shades, 3)] {
            hash.write(b"|");
            for v in values {
                // `+ 0.0` reads -0 as 0.
                hash.write(format!("{:.places$} ", v + 0.0).as_bytes());
            }
        }
        for v in &self.fine {
            hash.write(format!("{v:.6e} ").as_bytes());
        }
        hash.write(&face.rich.unwrap_or_default().to_le_bytes());
        hash.write(&self.art.unwrap_or_default().to_le_bytes());
        hash.0
    }

    /// The square of the page it is looked up by.
    pub(super) fn cell(&self) -> (i64, i64) {
        let at = |i: usize| self.coords.get(i).map_or(0, |v| (v / CELL).floor().clamp(-1e9, 1e9) as i64);
        (at(0), at(1))
    }

    /// The words alone as a number, to look it up by.
    pub(super) fn words_key(&self) -> u128 {
        let mut hash = Fnv::new();
        hash.write(&self.words);
        hash.0
    }
}

/// How much of a picture's data, at each end, tells it from another.
const PICTURE_ENDS: usize = 4096;

/// What the page `obj`, whose attributes are `attrs`, draws as one number: its content, and the
/// pictures and forms it can draw. `None` when it draws nothing or can't be read.
pub(super) fn page_print(doc: &Document, obj: ObjRef, attrs: &Dict) -> Option<u128> {
    let page = doc.get(obj);
    let (content, _) = crate::prune::content_bytes(doc, page.as_dict()?.get(b"Contents")?).ok()?;
    if content.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    let mut hash = Fnv::new();
    // The same content in other pieces is joined by other blanks.
    content.split(u8::is_ascii_whitespace).filter(|w| !w.is_empty()).for_each(|w| {
        hash.write(w);
        hash.write(b" ");
    });
    let resources = attrs.get(b"Resources").or_else(|| page.as_dict().and_then(|p| p.get(b"Resources"))).map(|r| doc.resolve(r));
    let drawn = resources.as_deref().and_then(Object::as_dict).and_then(|r| r.get(b"XObject")).map(|x| doc.resolve(x));
    let mut drawn: Vec<_> = drawn.as_deref().and_then(Object::as_dict).into_iter().flat_map(|d| d.iter()).collect();
    drawn.sort_by(|a, b| a.0.cmp(b.0));
    for (name, picture) in drawn {
        hash.write(name);
        if let Object::Stream(s) = &*doc.resolve(picture) {
            hash.write(&s.raw.len().to_le_bytes());
            hash.write(s.raw.get(..PICTURE_ENDS).unwrap_or(&s.raw));
            hash.write(s.raw.len().checked_sub(PICTURE_ENDS).and_then(|from| s.raw.get(from..)).unwrap_or_default());
        }
    }
    Some(hash.0)
}

/// What a merge noted on a markup it added: what the markup was in the copy it came from.
#[derive(Clone, Debug, Default)]
pub(super) struct Origin {
    pub(super) key: Option<u128>,
    /// Its `/NM` there, when it could not be kept.
    pub(super) name: Option<String>,
    /// Its colours before a merge gave it its person's, and those it was given. `None` when it has
    /// been given other colours since, as those are then somebody's own choice.
    recoloured: Option<(Face, Face)>,
}

impl Origin {
    /// What is noted on `d`, which shows `look`.
    pub(super) fn read(doc: &Document, d: &Dict, look: &Look) -> Self {
        let held = d.get(MERGED_FROM).map(|o| doc.resolve(o));
        let Some(o) = held.as_deref().and_then(Object::as_dict) else { return Self::default() };
        let recoloured = Face::noted(doc, o, b"Was").zip(Face::noted(doc, o, b"Given"));
        Self {
            key: text(doc, o, b"Key").and_then(|k| u128::from_str_radix(&k, 16).ok()),
            name: text(doc, o, b"NM"),
            // A program that keeps only plain text may have dropped the formatting since.
            recoloured: recoloured.filter(|(_, given)| {
                look.face.same(given, Some(false)) || (look.face.rich.is_none() && near(&look.face.shades, &given.shades, SHADE))
            }),
        }
    }

    /// The colours of `look` before a merge gave it its person's.
    fn first<'a>(&'a self, look: &'a Look) -> &'a Face {
        self.recoloured.as_ref().map_or(&look.face, |(was, _)| was)
    }

    /// Note on `o` the colours it had and was given, for a comment that goes on to another document.
    pub(super) fn carry(&self, o: &mut Dict) {
        if let Some((was, given)) = &self.recoloured {
            o.set(b"Was".to_vec(), was.object());
            o.set(b"Given".to_vec(), given.object());
        }
    }
}

/// The colour that the note `o` says a person was given.
pub(super) fn given(doc: &Document, o: &Dict) -> Option<[f64; 3]> {
    let mut colour = Vec::new();
    numbers(doc, o.get(b"Colour")?, 1, &mut colour);
    let [r, g, b] = colour[..] else { return None };
    Some([r, g, b].map(|v| v.clamp(0.0, 1.0)))
}

/// Note on `d`, a merged comment that was `was` and has just been given `colour`, what it was.
pub(super) fn note_colour(doc: &Document, d: &Dict, was: &Dict, colour: [f64; 3]) -> Option<Dict> {
    let mut origin = doc.resolve(d.get(MERGED_FROM)?).as_dict()?.clone();
    let look = Look { face: Face::read(doc, was), ..Look::default() };
    // Recoloured before and left so: what it was before that is still what it was.
    let first = Origin::read(doc, was, &look).recoloured.map_or(look.face, |(first, _)| first);
    origin.set(b"Colour".to_vec(), Object::Array(colour.iter().map(|v| Object::Real(*v)).collect()));
    origin.set(b"Was".to_vec(), first.object());
    origin.set(b"Given".to_vec(), Face::read(doc, d).object());
    Some(origin)
}

/// Whether two markups say the same and had the same colours before a merge gave either of them its
/// person's.
pub(super) fn same_at_first((a, a_from): (&Look, &Origin), (b, b_from): (&Look, &Origin)) -> bool {
    a.same_but_face(b) && a_from.first(a).same(b_from.first(b), a.dated(b))
}

/// Whether two markups say the same and one shows, or had, the colours of the other. Two that both
/// were given a colour are told apart by those they had: that they look alike now is the merge's
/// doing.
pub(super) fn same_as_shown((a, a_from): (&Look, &Origin), (b, b_from): (&Look, &Origin)) -> bool {
    let dated = a.dated(b);
    let both = a_from.recoloured.is_some() && b_from.recoloured.is_some();
    a.same_but_face(b) && (a_from.first(a).same(&b.face, dated) || a.face.same(b_from.first(b), dated) || (!both && a.face.same(&b.face, dated)))
}

/// The content as a number, with the colours it had before a merge gave it its person's.
pub(super) fn key(look: &Look, from: &Origin) -> u128 {
    look.key(Some(from.first(look)))
}
