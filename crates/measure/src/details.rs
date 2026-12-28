//! What a measured area is for: its name, floor, use and basis of measurement.
//!
//! The name is the measurement's own label. ISO 32000-2 has no key for the rest, so they are kept
//! in a private dictionary on the annotation, where they stay with the area whatever is done to
//! its outline.
use std::collections::{BTreeSet, HashMap};

use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use serde::Serialize;

use crate::{Kind, Result, extras, invalid, text};

const KEY: &[u8] = b"PCMeasureDetails";
const LABEL: &[u8] = b"PCMeasureLabel";
/// The most characters a name, a floor or a use has.
pub const MAX_TEXT: usize = 128;

/// What an area was measured to: the RICS bases of floor area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Basis {
    /// Gross internal area.
    Gia,
    /// Net internal area.
    Nia,
    /// Gross external area.
    Gea,
}
impl Basis {
    pub const ALL: [Self; 3] = [Self::Gia, Self::Nia, Self::Gea];
    pub fn name(self) -> &'static str {
        match self {
            Self::Gia => "GIA",
            Self::Nia => "NIA",
            Self::Gea => "GEA",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// An area's floor, use and basis; empty is not given.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Details {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub floor: String,
    #[serde(rename = "use", skip_serializing_if = "String::is_empty")]
    pub usage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<Basis>,
}
impl Details {
    pub fn is_empty(&self) -> bool {
        self.floor.is_empty() && self.usage.is_empty() && self.basis.is_none()
    }

    pub(crate) fn read(doc: &Document, d: &Dict, kind: Kind) -> Self {
        let Some(o) = d.get(KEY).filter(|_| kind == Kind::Area) else { return Self::default() };
        let o = doc.resolve(o);
        let Some(saved) = o.as_dict() else { return Self::default() };
        let basis = saved.get(b"Basis").map(|b| doc.resolve(b));
        Self {
            floor: shown(&text(doc, saved, b"Floor")),
            usage: shown(&text(doc, saved, b"Use")),
            basis: basis.as_deref().and_then(Object::as_name).and_then(|b| Basis::from_name(std::str::from_utf8(b).ok()?)),
        }
    }
}

/// Text out of a file on one line, no longer than what [`set`] writes.
pub(crate) fn shown(s: &str) -> String {
    let clipped: String = s.chars().take(MAX_TEXT * 4).map(|c| if c.is_control() { ' ' } else { c }).collect();
    clipped.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}

/// New details for areas. `None` leaves what each area has; an empty text, or `Some(None)`, takes it away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub name: Option<String>,
    pub floor: Option<String>,
    pub usage: Option<String>,
    pub basis: Option<Option<Basis>>,
}
impl Change {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    /// The change with its texts trimmed, or why it can't be made.
    fn checked(&self) -> Result<Self> {
        let clean = |s: &Option<String>| -> Result<Option<String>> {
            let Some(s) = s else { return Ok(None) };
            let s = s.trim();
            if s.chars().count() > MAX_TEXT || s.chars().any(char::is_control) {
                return Err(invalid("a name, floor or use is one line of at most 128 characters"));
            }
            Ok(Some(s.to_owned()))
        };
        Ok(Self { name: clean(&self.name)?, floor: clean(&self.floor)?, usage: clean(&self.usage)?, basis: self.basis })
    }
}

/// Give the areas at `items`, as (page, index), the details of `change`. One that isn't a saved
/// area, or is locked, refuses the change for all of them.
pub fn set(doc: &mut Document, items: &[(usize, usize)], change: &Change, meta: &Meta) -> Result<()> {
    if change.is_empty() {
        return Err(invalid("give a name, floor, use or basis to set"));
    }
    if items.is_empty() {
        return Err(invalid("choose the areas to change"));
    }
    let change = change.checked()?;
    let mut updates: Vec<(ObjRef, Dict)> = Vec::new();
    let mut done = BTreeSet::new();
    let mut found = Areas::default();
    for &(page, index) in items {
        let r = found.at(doc, page, index)?;
        if done.insert(r) {
            let object = doc.get(r);
            let d = object.as_dict().ok_or_else(|| invalid("invalid annotation dictionary"))?;
            updates.push((r, changed(doc, d, &change, meta)));
        }
    }
    for (r, new) in updates {
        doc.update_dict(r, |target| *target = new).map_err(|e| invalid(&e.to_string()))?;
    }
    Ok(())
}

/// The annotation lists of the pages asked about, so many areas of one page read it once.
#[derive(Default)]
struct Areas {
    pages: Option<Vec<pdfcraft_model::Page>>,
    lists: HashMap<usize, Vec<Object>>,
}
impl Areas {
    fn at(&mut self, doc: &Document, page: usize, index: usize) -> Result<ObjRef> {
        let missing = || invalid(&format!("page {} has no saved area number {}", page.saturating_add(1), index.saturating_add(1)));
        if !self.lists.contains_key(&page) {
            let pages = self.pages.get_or_insert_with(|| pdfcraft_model::pages(doc));
            let list = pages.get(page).and_then(|p| p.dict.get(b"Annots")).and_then(|o| doc.resolve(o).as_array().cloned());
            self.lists.insert(page, list.unwrap_or_default());
        }
        let item = self.lists.get(&page).and_then(|l| l.get(index)).ok_or_else(missing)?;
        let r = item.as_ref().ok_or_else(|| invalid("inline measurement annotations cannot be edited yet"))?;
        let object = doc.get(r);
        let d = object.as_dict().ok_or_else(missing)?;
        if crate::claimed_kind(doc, d) != Some(Kind::Area) {
            return Err(missing());
        }
        if extras::locked(doc, d) {
            return Err(invalid(&format!("area {} on page {} is locked", index.saturating_add(1), page.saturating_add(1))));
        }
        Ok(r)
    }
}

/// `d` with `change` made. Keys of the private dictionary this version doesn't know stay.
fn changed(doc: &Document, d: &Dict, change: &Change, meta: &Meta) -> Dict {
    let mut out = d.clone();
    let put = |d: &mut Dict, key: &[u8], value: &Option<String>| match value {
        Some(s) if s.is_empty() => {
            d.remove(key);
        }
        Some(s) => d.set(key.to_vec(), PdfString::text(s)),
        None => {}
    };
    put(&mut out, LABEL, &change.name);
    let mut saved = d.get(KEY).and_then(|o| doc.resolve(o).as_dict().cloned()).unwrap_or_default();
    put(&mut saved, b"Floor", &change.floor);
    put(&mut saved, b"Use", &change.usage);
    match change.basis {
        Some(Some(basis)) => saved.set(b"Basis".to_vec(), Object::name(basis.name())),
        Some(None) => {
            saved.remove(b"Basis");
        }
        None => {}
    }
    if saved.is_empty() {
        out.remove(KEY);
    } else {
        out.set(KEY.to_vec(), Object::Dict(saved));
    }
    if let Some(date) = &meta.date {
        out.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
    }
    out
}
