//! What becomes of measurements that are pasted, or read from a file of comments.
use std::collections::HashMap;

use crate::measure::carried::{self, Settled};
use pdfcraft_cos::{Dict, Document, ObjRef};

use super::{EditCtx, EditError};
use crate::EditNotice;

/// Pasted measurements go by the scale of the page they land on, as the area schedule reads them.
pub(super) fn pasted(doc: &mut Document, report: &pdfcraft_xfdf::Report, cx: &mut EditCtx) -> Result<(), EditError> {
    let settled = carried::settle(doc, &report.placed, true, &cx.meta())?;
    let unreadable = carried::unreadable(doc, &report.placed);
    note(doc, report, Carried { rescaled: settled, kept: 0, unreadable }, cx);
    Ok(())
}

/// Imported measurements keep their own scale, and never replace one that reads with one that doesn't.
pub(super) fn imported(doc: &mut Document, before: HashMap<ObjRef, Dict>, report: &pdfcraft_xfdf::Report, cx: &mut EditCtx) -> Result<(), EditError> {
    let kept = carried::keep(doc, before)?;
    carried::settle(doc, &report.placed, false, &cx.meta())?;
    let unreadable = carried::unreadable(doc, &report.placed);
    note(doc, report, Carried { rescaled: Settled::default(), kept, unreadable }, cx);
    Ok(())
}

fn note(doc: &mut Document, report: &pdfcraft_xfdf::Report, carried: Carried, cx: &mut EditCtx) {
    if report.off_layer > 0 {
        doc.note_repair(format!("{} imported comment(s) are on no layer: the name of theirs can't be used", report.off_layer));
    }
    if carried != Carried::default() {
        cx.notices.push(EditNotice::Measurements(carried));
    }
}

/// What a paste or an import did with measurements that should be known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    /// Pasted ones that took the scale of their new page and read differently by it.
    pub rescaled: Settled,
    /// Ones already here that were kept, as the file had them without a scale that can be used.
    pub kept: usize,
    /// Ones brought in without a scale that can be used, so without a figure.
    pub unreadable: usize,
}

impl std::fmt::Display for Carried {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        if self.rescaled.count > 0 {
            parts.push(format!(
                "{} the scale of the page pasted onto, so the figures changed: {} is now {}",
                count(self.rescaled.count, "measurement took", "measurements took"),
                self.rescaled.was,
                self.rescaled.now
            ));
        }
        if self.kept > 0 {
            parts.push(format!(
                "the file had {} without a scale that can be used, so the ones here were kept",
                count(self.kept, "measurement", "measurements")
            ));
        }
        if self.unreadable > 0 {
            parts.push(format!(
                "{} in without a scale that can be used, so without a figure",
                count(self.unreadable, "measurement came", "measurements came")
            ));
        }
        f.write_str(&parts.join("; "))
    }
}
