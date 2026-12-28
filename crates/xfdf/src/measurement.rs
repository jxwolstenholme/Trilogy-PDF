//! What a measurement is besides its outline, carried through XFDF in PdfCraft's own attribute: its
//! scale (`/Measure`, ISO 32000-2 §12.9), its `/PCMeasure…` keys and the name of its layer. XFDF
//! has no attribute for any of them, and without them a measured area comes back as a plain polygon.
//! (FDF needs none of this: it carries the comment's own dictionary, scale and all. The layer is an
//! object of the file it came from, so there it is lost.)
//!
//! They travel in one attribute, so a copy has all of them or none: an area without its cut-outs
//! would read too large. A file is not trusted: the scale is built again from the entries §12.9
//! gives a rectilinear one, each checked, and nothing else in it is taken.

use super::common::{esc, text_of};
use super::xfdf::own_attr;
use super::{Dict, Document, Object, PdfString};

/// The attribute, in PdfCraft's namespace.
const ATTR: &str = "measurement";
/// At most this much text in it is read: the most points an area can have, several times over.
const MAX_TEXT: usize = 1 << 20;
const LAYER: &[u8] = b"Layer";
const KEYS: &[u8] = b"PCMeasure";
/// The factors a scale can have, as `pdfcraft-measure` reads them.
const FACTORS: std::ops::RangeInclusive<f64> = 1e-12..=1e12;

/// The scale `o` as a dictionary of its own, or `None` when it isn't one that can be measured with.
fn scale(doc: &Document, o: &Object) -> Option<Dict> {
    let o = doc.resolve(o);
    let from = o.as_dict()?;
    let entry = |key: &[u8]| from.get(key).map(|v| doc.resolve(v));
    if entry(b"Subtype").is_some_and(|s| s.as_name() != Some(b"RL")) {
        return None;
    }
    let mut out = Dict::new();
    out.set(b"Type".to_vec(), Object::name("Measure"));
    out.set(b"Subtype".to_vec(), Object::name("RL"));
    out.set(b"R".to_vec(), entry(b"R").map_or(Some(portable_text("")), |r| short(&r, 256))?);
    for key in [&b"X"[..], b"D", b"A"] {
        out.set(key.to_vec(), formats(doc, from.get(key)?)?);
    }
    for key in [&b"Y"[..], b"T", b"S"] {
        if let Some(v) = from.get(key) {
            out.set(key.to_vec(), formats(doc, v)?);
        }
    }
    for key in [&b"CYX"[..], b"PCPageScale"] {
        if let Some(v) = entry(key) {
            out.set(key.to_vec(), Object::Real(v.as_f64().filter(|f| FACTORS.contains(f))?));
        }
    }
    Some(out)
}

/// A number format array: what a value is multiplied by and how it is written.
fn formats(doc: &Document, o: &Object) -> Option<Object> {
    let o = doc.resolve(o);
    let all = o.as_array().filter(|a| (1..=8).contains(&a.len()))?;
    all.iter()
        .map(|f| {
            let f = doc.resolve(f);
            let from = f.as_dict()?;
            let entry = |key: &[u8]| from.get(key).map(|v| doc.resolve(v));
            let mut out = Dict::new();
            out.set(b"Type".to_vec(), Object::name("NumberFormat"));
            let unit = entry(b"U")?;
            out.set(b"U".to_vec(), short(&unit, 64)?);
            out.set(b"C".to_vec(), Object::Real(entry(b"C")?.as_f64().filter(|f| FACTORS.contains(f))?));
            for (key, names) in [(&b"F"[..], &["D", "F", "R", "T"][..]), (b"O", &["S", "P"])] {
                if let Some(v) = entry(key) {
                    let name = names.iter().find(|n| v.as_name() == Some(n.as_bytes()))?;
                    out.set(key.to_vec(), Object::name(name));
                }
            }
            if let Some(v) = entry(b"D") {
                out.set(b"D".to_vec(), Object::Int(v.as_int().filter(|d| (1..=1_000_000_000).contains(d))?));
            }
            if let Some(v) = entry(b"FD") {
                out.set(b"FD".to_vec(), Object::Bool(matches!(*v, Object::Bool(true))));
            }
            for key in [&b"RT"[..], b"RD", b"PS", b"SS"] {
                if let Some(v) = entry(key) {
                    out.set(key.to_vec(), short(&v, 16)?);
                }
            }
            Some(Object::Dict(out))
        })
        .collect::<Option<Vec<_>>>()
        .map(Object::Array)
}

/// Printable text of at most `most` characters.
fn short(o: &Object, most: usize) -> Option<Object> {
    let text = o.as_string()?.to_text();
    (text.chars().count() <= most && !text.chars().any(char::is_control)).then(|| portable_text(&text))
}

/// Hexadecimal, so XML can hold it whatever its letters.
fn portable_text(text: &str) -> Object {
    Object::String(PdfString { hex: true, ..PdfString::text(text) })
}

/// `o` with everything it refers to written out, as only XML text can hold it: strings in
/// hexadecimal, as an accent makes raw bytes XML can't. `None` for a stream or endless nesting.
fn written_out(doc: &Document, o: &Object, depth: usize) -> Option<Object> {
    let o = doc.resolve(o);
    Some(match &*o {
        Object::Ref(_) | Object::Stream(_) => return None,
        Object::Array(_) | Object::Dict(_) if depth == 0 => return None,
        Object::Array(a) => Object::Array(a.iter().map(|v| written_out(doc, v, depth - 1)).collect::<Option<_>>()?),
        Object::Dict(d) => {
            let mut out = Dict::new();
            for (k, v) in d.iter() {
                out.set(k.clone(), written_out(doc, v, depth - 1)?);
            }
            Object::Dict(out)
        }
        Object::String(s) => Object::String(PdfString { hex: true, ..s.clone() }),
        other => other.clone(),
    })
}

/// The attribute for `d`, to write in its element; empty for a comment that isn't a measurement
/// or whose scale can't be carried.
pub(crate) fn attribute(doc: &Document, d: &Dict) -> String {
    let mut out = Dict::new();
    if let Some(m) = d.get(b"Measure") {
        let Some(m) = scale(doc, m) else { return String::new() };
        out.set(b"Measure".to_vec(), Object::Dict(m));
    } else if !d.contains(b"PCMeasureKind") {
        return String::new();
    }
    for (k, v) in d.iter().filter(|(k, _)| k.starts_with(KEYS)) {
        let Some(v) = written_out(doc, v, 4) else { return String::new() };
        out.set(k.clone(), v);
    }
    if let Some(layer) = pdfcraft_annot::layer_of(doc, d) {
        out.set(LAYER.to_vec(), portable_text(&layer));
    }
    let mut bytes = Vec::new();
    pdfcraft_cos::serialize(&Object::Dict(out), &mut bytes);
    match String::from_utf8(bytes) {
        Ok(text) if text.len() <= MAX_TEXT => format!(" pdfcraft:{ATTR}=\"{}\"", esc(&text)),
        _ => String::new(),
    }
}

/// Give `d` what the attribute of its element `node` holds, all of it or nothing, and return the
/// name of the layer it is to go on.
pub(crate) fn read(doc: &Document, node: &craft_xml::El, ns: &[(String, String)], d: &mut Dict) -> Option<String> {
    let text = own_attr(node, ns, ATTR).filter(|t| t.len() <= MAX_TEXT)?;
    let Ok(Object::Dict(keys)) = pdfcraft_cos::Lexer::new(text.as_bytes(), 0).object() else { return None };
    let keys = checked(doc, &keys)?;
    for (k, v) in keys.iter().filter(|(k, _)| k.as_slice() != LAYER) {
        d.set(k.clone(), v.clone());
    }
    text_of(doc, &keys, LAYER)
}

/// Move the points a measurement keeps in its own keys, which are in user space as its outline is.
pub(crate) fn translate(d: &mut Dict, shift: impl Fn(&Object) -> Option<Object>) {
    if let Some(moved) = d.get(b"PCMeasurePoints").and_then(&shift) {
        d.set(b"PCMeasurePoints".to_vec(), moved);
    }
    if let Some(Object::Array(rings)) = d.get(b"PCMeasureCutouts") {
        let moved = rings.iter().map(|r| shift(r).unwrap_or_else(|| r.clone())).collect();
        d.set(b"PCMeasureCutouts".to_vec(), Object::Array(moved));
    }
}

/// The attribute's entries that are taken, or `None` when one of them can't be: the numbers of a
/// file from elsewhere mean what they say or nothing at all.
fn checked(doc: &Document, keys: &Dict) -> Option<Dict> {
    let mut out = Dict::new();
    match keys.get(b"Measure") {
        // Written out, never a reference: one would point at whatever has that number here.
        Some(m @ Object::Dict(_)) => out.set(b"Measure".to_vec(), Object::Dict(scale(doc, &written_out_only(m, 4)?)?)),
        Some(_) => return None,
        None if keys.contains(b"PCMeasureKind") => {}
        None => return None,
    }
    for (k, v) in keys.iter().filter(|(k, _)| k.starts_with(KEYS)) {
        out.set(k.clone(), written_out_only(v, 4)?);
    }
    if let Some(layer) = keys.get(LAYER).filter(|l| matches!(l, Object::String(_))) {
        out.set(LAYER.to_vec(), layer.clone());
    }
    Some(out)
}

/// `o`, when nothing in it is a reference or a stream.
fn written_out_only(o: &Object, depth: usize) -> Option<Object> {
    match o {
        Object::Ref(_) | Object::Stream(_) => return None,
        Object::Array(_) | Object::Dict(_) if depth == 0 => return None,
        Object::Array(a) => a.iter().try_for_each(|v| written_out_only(v, depth - 1).map(drop))?,
        Object::Dict(d) => d.iter().try_for_each(|(_, v)| written_out_only(v, depth - 1).map(drop))?,
        _ => {}
    }
    Some(o.clone())
}
