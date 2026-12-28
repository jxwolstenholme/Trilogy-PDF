//! Measurements that come from elsewhere: pasted, or read from a file of comments.
use std::collections::{HashMap, HashSet};

use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document, ObjRef};

use crate::{Kind, Measurement, Result, Scale};

/// The measurements that read, by the annotation each is.
pub fn readable(doc: &Document) -> HashMap<ObjRef, Dict> {
    let pages = pages(doc);
    crate::list(doc)
        .measurements
        .iter()
        .filter_map(|m| {
            let r = at(&pages, m)?;
            Some((r, doc.get(r).as_dict()?.clone()))
        })
        .collect()
}

/// Put back those of `before` (from [`readable`]) that an import replaced with a comment that
/// doesn't read as a measurement. Returns how many.
pub fn keep(doc: &mut Document, before: HashMap<ObjRef, Dict>) -> Result<usize> {
    let after = readable(doc);
    let mut kept = 0usize;
    for (r, mut was) in before.into_iter().filter(|(r, _)| !after.contains_key(r)) {
        let now = doc.get(r).as_dict().cloned();
        // One that was deleted stays deleted.
        let Some(now) = now else { continue };
        // The import took its pop-up off the page, and may have brought another.
        match now.get(b"Popup") {
            Some(popup) => was.set(b"Popup".to_vec(), popup.clone()),
            None => {
                was.remove(b"Popup");
            }
        }
        doc.update_dict(r, |d| *d = was).map_err(|e| crate::invalid(&e.to_string()))?;
        kept = kept.saturating_add(1);
    }
    Ok(kept)
}

/// What [`settle`] changed: how many figures, and the first of them before and after.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    pub count: usize,
    pub was: String,
    pub now: String,
}

/// Work out the measurements among `placed` again, and draw what they come to. With `page_scale`
/// each keeps its own while a point of it lies where that is set, else takes the scale its page has where it starts, or keeps its own where the page has none: the
/// rule of [`crate::schedule`]. Without, each keeps its own, and a figure that isn't what its own
/// scale gives is put right.
pub fn settle(doc: &mut Document, placed: &[ObjRef], page_scale: bool, meta: &Meta) -> Result<Settled> {
    let placed: HashSet<ObjRef> = placed.iter().copied().collect();
    let sheets = pdfcraft_model::pages(doc);
    let pages = pages(doc);
    let mut out = Settled::default();
    if page_scale {
        let landed = crate::list(doc).measurements.into_iter().filter(|m| at(&pages, m).is_some_and(|r| placed.contains(&r)));
        for m in landed.collect::<Vec<_>>() {
            crate::reshape::keep_scale(doc, m.page, m.index, None)?;
        }
    }
    for m in crate::list(doc).measurements {
        let Some(r) = at(&pages, &m).filter(|r| placed.contains(r)) else { continue };
        if matches!(m.reading.kind, Kind::Angle | Kind::Count) {
            continue;
        }
        let Some(d) = doc.get(r).as_dict().cloned() else { continue };
        let page = sheets.get(m.page).filter(|_| page_scale);
        let set = page.and_then(|p| {
            crate::viewport_scale(doc, p, crate::scale_point(doc, p, &crate::reshape::from_scale(doc, &d, m.reading.kind, &m.points))?).ok().flatten()
        });
        let scale: Scale = set.unwrap_or_else(|| m.scale.clone());
        // One another program made keeps the figure it came with while its scale stays.
        let shown = crate::text(doc, &d, b"PCMeasureValue");
        let same = scale == m.scale;
        if same && (shown.is_empty() || shown == m.reading.label) {
            continue;
        }
        // A volume whose depth can't be converted keeps the scale it was measured with.
        let Ok((info, extras)) = crate::extras::under(&m, &scale) else { continue };
        crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)?;
        if !same && info.label != m.reading.label {
            if out.count == 0 {
                (out.was, out.now) = (m.reading.label.clone(), info.label.clone());
            }
            out.count = out.count.saturating_add(1);
        }
    }
    Ok(out)
}

/// How many of `placed` say they are measurements but can't be read as one, as those without a scale.
pub fn unreadable(doc: &Document, placed: &[ObjRef]) -> usize {
    let placed: HashSet<ObjRef> = placed.iter().copied().collect();
    let pages = pages(doc);
    let at = |page: usize, index: usize| pages.get(page).and_then(|p| p.get(index)).copied().flatten();
    crate::list(doc).unsupported.iter().filter(|u| at(u.page, u.index).is_some_and(|r| placed.contains(&r))).count()
}

/// The annotations of each page.
fn pages(doc: &Document) -> Vec<Vec<Option<ObjRef>>> {
    pdfcraft_model::pages(doc)
        .iter()
        .map(|p| {
            let all = p.dict.get(b"Annots").map(|a| doc.resolve(a));
            all.as_deref().and_then(pdfcraft_cos::Object::as_array).into_iter().flatten().map(pdfcraft_cos::Object::as_ref).collect()
        })
        .collect()
}

fn at(pages: &[Vec<Option<ObjRef>>], m: &Measurement) -> Option<ObjRef> {
    *pages.get(m.page)?.get(m.index)?
}
