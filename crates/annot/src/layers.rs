//! Comments and measurements on named layers: optional content groups (ISO 32000-2 §8.11) an
//! annotation joins through its `/OC` entry (Table 166), so any viewer can show or hide them.

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};

use crate::AnnotError;
use crate::lookup::annot_ref;
use crate::modify::unlocked;

/// The longest layer name, in bytes.
pub const MAX_LAYER_NAME: usize = 256;

/// A name as a layer is stored under: trimmed, not empty, printable.
fn checked(name: &str) -> Result<&str, AnnotError> {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_LAYER_NAME || name.chars().any(char::is_control) {
        return Err(AnnotError::Invalid(format!("a layer needs a printable name of at most {MAX_LAYER_NAME} bytes")));
    }
    Ok(name)
}

/// The catalog's `/OCProperties` and, when it is an object of its own, its reference.
fn properties(doc: &Document) -> (Option<ObjRef>, Dict) {
    let catalog = doc.root().and_then(|r| doc.get(r).as_dict().cloned()).unwrap_or_default();
    let entry = catalog.get(b"OCProperties");
    (entry.and_then(Object::as_ref), entry.map(|p| doc.resolve(p)).and_then(|p| p.as_dict().cloned()).unwrap_or_default())
}

fn array(doc: &Document, d: &Dict, key: &[u8]) -> Vec<Object> {
    d.get(key).map(|v| doc.resolve(v)).and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

fn name_of(doc: &Document, layer: ObjRef) -> Option<String> {
    let group = doc.get(layer);
    let d = group.as_dict().filter(|d| d.name(b"Type") == Some(b"OCG".as_slice()))?;
    d.get(b"Name").and_then(|n| doc.resolve(n).as_string().map(PdfString::to_text))
}

/// The document's layers, in `/OCGs` order.
pub fn layers(doc: &Document) -> Vec<(ObjRef, String)> {
    let (_, props) = properties(doc);
    array(doc, &props, b"OCGs").iter().filter_map(Object::as_ref).filter_map(|r| name_of(doc, r).map(|n| (r, n))).collect()
}

/// The layer called `name`, made (shown, listed last in the Layers panel) when there is none.
pub fn ensure_layer(doc: &mut Document, name: &str) -> Result<ObjRef, AnnotError> {
    let name = checked(name)?;
    if let Some((r, _)) = layers(doc).into_iter().find(|(_, n)| n == name) {
        return Ok(r);
    }
    let root = doc.root().ok_or(AnnotError::NoPageTree)?;
    let mut group = Dict::new();
    group.set(b"Type".to_vec(), Object::name("OCG"));
    group.set(b"Name".to_vec(), PdfString::text(name));
    let layer = doc.add(Object::Dict(group));
    let (at, mut props) = properties(doc);
    let mut config = props.get(b"D").map(|d| doc.resolve(d)).and_then(|d| d.as_dict().cloned()).unwrap_or_default();
    // `/ON` as well as `/Order`: with `/BaseState /OFF` a layer no list names is hidden.
    for key in [b"ON".as_slice(), b"Order"] {
        let mut list = array(doc, &config, key);
        list.push(Object::Ref(layer));
        config.set(key.to_vec(), Object::Array(list));
    }
    let mut all = array(doc, &props, b"OCGs");
    all.push(Object::Ref(layer));
    props.set(b"OCGs".to_vec(), Object::Array(all));
    props.set(b"D".to_vec(), Object::Dict(config));
    match at {
        Some(r) => doc.set(r, Object::Dict(props)),
        None => doc.update_dict(root, |c| c.set(b"OCProperties".to_vec(), Object::Dict(props)))?,
    }
    Ok(layer)
}

/// The name of the layer an annotation dictionary is on. A membership dictionary (`/OCMD`) names
/// no single layer, so it reads as none.
pub fn layer_of(doc: &Document, annotation: &Dict) -> Option<String> {
    name_of(doc, annotation.get(b"OC")?.as_ref()?)
}

/// The one layer an annotation dictionary shows and hides with: its `/OC`, or the only group of a membership dictionary that
/// shows with it. `None` for no layer and for several.
pub(crate) fn shown_with(doc: &Document, annotation: &Dict) -> Option<ObjRef> {
    let group = annotation.reference(b"OC")?;
    let of = doc.get(group);
    let of = of.as_dict()?;
    if of.name(b"Type") != Some(b"OCMD".as_slice()) {
        return Some(group);
    }
    if of.name(b"P").is_some_and(|p| p.ends_with(b"Off")) || of.get(b"VE").is_some() {
        return None;
    }
    of.reference(b"OCGs").filter(|r| !matches!(&*doc.get(*r), Object::Array(_))).or_else(|| match array(doc, of, b"OCGs").as_slice() {
        [Object::Ref(one)] => Some(*one),
        _ => None,
    })
}

/// Put annotation `index` of `page` on the layer called `name`, made when missing, or take it off
/// its layer. A locked annotation is refused.
pub fn set_layer(doc: &mut Document, page: usize, index: usize, name: Option<&str>) -> Result<(), AnnotError> {
    let (_, r) = annot_ref(doc, page, index)?;
    unlocked(doc, r)?;
    let layer = name.map(|n| ensure_layer(doc, n)).transpose()?;
    put_on(doc, r, layer)
}

/// Put the annotation `r` on `layer`, or on none.
pub fn put_on(doc: &mut Document, r: ObjRef, layer: Option<ObjRef>) -> Result<(), AnnotError> {
    doc.update_dict(r, |d| set_membership(d, layer))?;
    layer_appearance(doc, r)
}

fn set_membership(d: &mut Dict, layer: Option<ObjRef>) {
    match layer {
        Some(layer) => d.set(b"OC".to_vec(), Object::Ref(layer)),
        None => {
            d.remove(b"OC");
        }
    }
}

/// The normal appearances of an annotation dictionary, as (state, stream): the one it has, with
/// no state, or one for each state it can be in.
fn normal_appearances(doc: &Document, d: &Dict) -> Vec<(Option<Vec<u8>>, ObjRef)> {
    let ap = d.get(b"AP").map(|a| doc.resolve(a));
    let Some(normal) = ap.as_deref().and_then(Object::as_dict).and_then(|ap| ap.get(b"N")) else { return Vec::new() };
    match (normal.as_ref(), &*doc.resolve(normal)) {
        (Some(r), Object::Stream(_)) => vec![(None, r)],
        (_, Object::Dict(states)) => states.iter().filter_map(|(state, v)| Some((Some(state.to_vec()), v.as_ref()?))).collect(),
        _ => Vec::new(),
    }
}

/// Whether an annotation on a layer has an appearance that doesn't say so.
pub(crate) fn appearance_off_layer(doc: &Document, d: &Dict) -> bool {
    d.reference(b"OC").is_some_and(|layer| {
        normal_appearances(doc, d).iter().any(|(_, r)| matches!(&*doc.get(*r), Object::Stream(s) if s.dict.reference(b"OC") != Some(layer)))
    })
}

/// Name the layer of the annotation `r` in its appearances too (ISO 32000-2 Table 93), for
/// viewers that draw them without looking at the annotation's own `/OC`. Each is changed in a
/// copy, as annotations can share one.
pub(crate) fn layer_appearance(doc: &mut Document, r: ObjRef) -> Result<(), AnnotError> {
    let Some(d) = doc.get(r).as_dict().cloned() else { return Ok(()) };
    let layer = d.reference(b"OC");
    let mut normal = Dict::new();
    let mut only = None;
    for (state, stream) in normal_appearances(doc, &d) {
        let Object::Stream(mut drawn) = (*doc.get(stream)).clone() else { continue };
        let kept = drawn.dict.reference(b"OC") == layer;
        if !kept {
            set_membership(&mut drawn.dict, layer);
        }
        let named = Object::Ref(if kept { stream } else { doc.add(Object::Stream(drawn)) });
        match state {
            Some(state) => normal.set(state, named),
            None => only = Some(named),
        }
    }
    let normal = match only {
        Some(one) => one,
        None if normal.is_empty() => return Ok(()),
        None => Object::Dict(normal),
    };
    let mut ap = d.get(b"AP").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().cloned()).unwrap_or_default();
    ap.set(b"N".to_vec(), normal);
    doc.update_dict(r, |d| d.set(b"AP".to_vec(), Object::Dict(ap)))?;
    Ok(())
}
