//! Groups that come along when measurements are copied in from another document.

use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use std::collections::HashMap;

use super::{DEFAULT_GROUP, Entry, Fitting, MAX_NEW_COORDINATES, add_group, coordinates, geometry, on_pages, read, write};

/// What [`carry`] did with the measurements that were in a group of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    pub grouped: usize,
    /// How many stay in the default group: the groups here can't be changed, the measurement has no
    /// shape that can be read, or there are too many groups or points.
    pub left_out: usize,
}

/// Put measurements copied from `src` into groups of `dst` with the names they were in there:
/// `copied` pairs each one in `src` with its copy. A group that isn't here yet is made, with the
/// settings it has there. Nothing is written when none was in a group.
pub fn carry(dst: &mut Document, src: &Document, copied: &[(ObjRef, ObjRef)], meta: &Meta) -> Carried {
    let theirs = read(src);
    let grouped: Vec<(ObjRef, u32)> = copied.iter().map(|(from, to)| (*to, theirs.group_of(*from))).filter(|(_, g)| *g != DEFAULT_GROUP).collect();
    let mut out = Carried::default();
    if grouped.is_empty() {
        return out;
    }
    let mut record = read(dst);
    if record.read_only() || on_pages(dst).truncated {
        out.left_out = grouped.len();
        return out;
    }
    let mut same: HashMap<u32, Option<u32>> = HashMap::new();
    let mut fitting = Fitting::new();
    let mut points = 0usize;
    for (to, group) in &grouped {
        let shape = geometry(dst, *to, &mut fitting).map(|g| points.saturating_add(coordinates(&g))).filter(|p| *p <= MAX_NEW_COORDINATES);
        let Some(shape) = shape.filter(|_| !record.by_annot.contains_key(to)) else {
            out.left_out = out.left_out.saturating_add(1);
            continue;
        };
        let here = *same.entry(*group).or_insert_with(|| {
            let theirs = theirs.group(*group)?;
            let name = theirs.name.trim().to_lowercase();
            if let Some(g) = record.groups.iter().find(|g| g.name.trim().to_lowercase() == name) {
                return Some(g.id);
            }
            add_group(&mut record, &theirs.name).ok()
        });
        let Some(here) = here else {
            out.left_out = out.left_out.saturating_add(1);
            continue;
        };
        points = shape;
        record.push(Entry { dict: Dict::new(), annot: Some(*to), group: here });
        out.grouped = out.grouped.saturating_add(1);
    }
    for (theirs_id, here) in same {
        if let (Some(here), Some(dict)) = (here, theirs.group_dicts.get(&theirs_id))
            && !record.group_dicts.contains_key(&here)
        {
            record.group_dicts.insert(here, settings(src, dict));
        }
    }
    if out.grouped > 0 && write(dst, &record, meta).is_err() {
        out.left_out = out.left_out.saturating_add(out.grouped);
        out.grouped = 0;
    }
    out
}

/// The plain values of a stored group; its id and name are set when it is written.
fn settings(src: &Document, dict: &Dict) -> Dict {
    let mut out = Dict::new();
    for (key, value) in dict.iter() {
        let value = src.resolve(value);
        if matches!(&*value, Object::Name(_) | Object::String(_) | Object::Int(_) | Object::Real(_) | Object::Bool(_)) {
            out.set(key.clone(), (*value).clone());
        }
    }
    out
}
