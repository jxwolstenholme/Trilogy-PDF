//! Tables on pages: listing them, and writing them to an Excel file.

use pdfcraft_engine::tables::{self, Area, Found, Joined, MAX_AREAS, Note};
use serde_json::{Value, json};

use crate::json::{Args, one_based};
use crate::{Automation, Result, ToolError, failed, write_atomic};

/// The most characters of cells one answer lists.
const MAX_LISTED: usize = 400_000;

impl Automation {
    /// The tables that `doc`, `pages`, `boxes` and `join` ask for, and what was found on the way.
    fn wanted_tables(&self, a: &Args) -> Result<(Vec<Joined>, Found)> {
        let doc = self.doc_to_copy(a)?;
        let count = doc.info.pages.len();
        let areas = areas(a, count)?;
        let pages = match a.opt_ints("pages")? {
            Some(_) if !areas.is_empty() => return Err(ToolError::InvalidArgs("give pages or boxes, not both".into())),
            Some(_) => self.pages(a, "pages")?,
            None => (0..count).collect(),
        };
        let join = a.opt_bool("join")?.unwrap_or(true);
        let found = tables::find(&doc.export_source(), &pages, &areas, |_| true).map_err(failed)?;
        Ok((tables::joined(&found.tables, join), found))
    }

    pub(crate) fn doc_tables(&self, a: &Args) -> Result<Value> {
        let (tables, found) = self.wanted_tables(a)?;
        let mut left = MAX_LISTED;
        let mut cut = false;
        let listed: Vec<Value> = tables
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut v = about(i, t);
                v["boxes"] = t.parts.iter().filter_map(|p| found.tables.get(*p)).map(|p| json!({ "page": p.page + 1, "rect": p.rect })).collect();
                let size: usize = t.rows.iter().flatten().map(|c| c.len() + 4).sum();
                if size <= left {
                    left -= size;
                    v["cells"] = json!(t.rows);
                } else {
                    cut = true;
                }
                v
            })
            .collect();
        let mut warnings = warnings(&found);
        if cut {
            warnings.push("Some tables are too long to list here: they have no cells. doc_export_tables writes them in full.".into());
        }
        Ok(json!({ "count": listed.len(), "tables": listed, "pages": page_notes(&found), "warnings": warnings }))
    }

    pub(crate) fn doc_export_tables(&self, a: &Args) -> Result<Value> {
        let path = self.resolve(a.str("path")?, true)?;
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx")) {
            return Err(ToolError::InvalidArgs("path must end in .xlsx".into()));
        }
        let (tables, found) = self.wanted_tables(a)?;
        let warnings = warnings(&found);
        if tables.is_empty() {
            return Err(failed(if warnings.is_empty() { "no table was found".to_owned() } else { warnings.join(" ") }));
        }
        let picked: Vec<(usize, Joined)> = match a.opt_ints("tables")? {
            None => tables.into_iter().enumerate().collect(),
            Some(numbers) => {
                let mut wanted = one_based(&numbers)?;
                wanted.sort_unstable();
                wanted.dedup();
                if let Some(n) = wanted.iter().find(|n| **n >= tables.len()) {
                    return Err(ToolError::InvalidArgs(format!("there is no table {}: {} were found", n + 1, tables.len())));
                }
                tables.into_iter().enumerate().filter(|(i, _)| wanted.binary_search(i).is_ok()).collect()
            }
        };
        if picked.is_empty() {
            return Err(ToolError::InvalidArgs("tables must list at least one table".into()));
        }
        let about: Vec<Value> = picked.iter().map(|(i, t)| about(*i, t)).collect();
        let bytes = tables::workbook(&picked.into_iter().map(|(_, t)| t).collect::<Vec<_>>()).map_err(failed)?;
        write_atomic(&path, &bytes)?;
        Ok(json!({ "path": path.to_string_lossy(), "bytes": bytes.len(), "tables": about, "pages": page_notes(&found), "warnings": warnings }))
    }
}

/// `boxes`: `[{page, rect: [left, top, right, bottom]}]`.
fn areas(a: &Args, count: usize) -> Result<Vec<Area>> {
    let Some(value) = a.get("boxes") else { return Ok(Vec::new()) };
    let wrong = || Args::wrong("boxes", "a list of {page, rect: [left, top, right, bottom]} in points from the top left of the page");
    let list = value.as_array().filter(|l| !l.is_empty()).ok_or_else(wrong)?;
    if list.len() > MAX_AREAS {
        return Err(ToolError::InvalidArgs(format!("at most {MAX_AREAS} boxes can be taken at once")));
    }
    list.iter()
        .map(|b| {
            let page =
                b.get("page").and_then(Value::as_u64).and_then(|p| usize::try_from(p).ok()).and_then(|p| p.checked_sub(1)).ok_or_else(wrong)?;
            let sides: Option<Vec<f64>> = b.get("rect").and_then(Value::as_array).and_then(|r| r.iter().map(Value::as_f64).collect());
            let rect: [f64; 4] = sides.and_then(|s| s.try_into().ok()).ok_or_else(wrong)?;
            if page >= count {
                return Err(ToolError::InvalidArgs(format!("page {} is out of range: the document has {count} pages", page + 1)));
            }
            if !(rect[0] < rect[2] && rect[1] < rect[3]) {
                return Err(wrong());
            }
            Ok(Area { page, rect })
        })
        .collect()
}

fn about(at: usize, t: &Joined) -> Value {
    json!({
        "table": at + 1,
        "first_page": t.pages[0] + 1,
        "last_page": t.pages[1] + 1,
        "rows": t.rows.len(),
        "columns": t.rows.first().map_or(0, Vec::len),
        "heading_rows": t.headings,
        "repeated_heading_rows_dropped": t.repeated,
    })
}

fn page_notes(found: &Found) -> Value {
    found.notes.iter().map(|(p, n)| json!({ "page": p + 1, "note": n.id() })).collect()
}

fn warnings(found: &Found) -> Vec<String> {
    [
        (Note::NoText, "has no text to take. If it is a scan, recognize its text first (ocr_recognize)."),
        (Note::NoTable, "has no table that could be found. Give a box to take part of a page as a table."),
        (Note::PartlyRead, "has more on it than can be read in full: a table, or part of one, may be missing."),
        (Note::UnknownLetters, "has letters in its tables that the file does not say the meaning of: check them against the page."),
    ]
    .into_iter()
    .filter_map(|(note, text)| {
        let pages: Vec<String> = found.notes.iter().filter(|(_, n)| *n == note).map(|(p, _)| (p + 1).to_string()).collect();
        match pages.as_slice() {
            [] => None,
            [one] => Some(format!("Page {one} {text}")),
            several => Some(format!("Each of pages {} {text}", several.join(", "))),
        }
    })
    .collect()
}
