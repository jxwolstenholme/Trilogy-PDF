//! Tables on pages: listing them, and writing them to an Excel or CSV file.

use pdfcraft_engine::tables::{self, Area, Dates, Found, Joined, MAX_AREAS, Note, Table};
use serde_json::{Value, json};

use crate::json::{Args, one_based};
use crate::{Automation, Result, ToolError, failed, write_atomic};

/// The most lines between columns one box takes.
const MAX_COLUMN_LINES: usize = 200;
/// The most characters of cells one answer lists.
const MAX_LISTED: usize = 400_000;

impl Automation {
    /// The tables that `doc`, `pages`, `boxes`, `others` and `join` ask for, and what was found
    /// on the way.
    fn wanted_tables(&self, a: &Args) -> Result<(Vec<Joined>, Found)> {
        let doc = self.doc_to_copy(a)?;
        let count = doc.info.pages.len();
        let areas = areas(a, count)?;
        let others = a.opt_bool("others")?.unwrap_or(false);
        let pages = match a.opt_ints("pages")? {
            Some(_) if !areas.is_empty() && !others => {
                return Err(ToolError::InvalidArgs("give pages or boxes, not both, unless others is true".into()));
            }
            Some(_) => self.pages(a, "pages")?,
            None if !areas.is_empty() && !others => Vec::new(),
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
                let mut v = about(i, t, &found.tables);
                v["boxes"] = t
                    .parts
                    .iter()
                    .filter_map(|p| found.tables.get(*p))
                    .map(|p| json!({ "page": p.page + 1, "rect": p.rect, "columns": p.parts }))
                    .collect();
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
        let is = |kind: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(kind));
        let csv = is("csv");
        if !csv && !is("xlsx") {
            return Err(ToolError::InvalidArgs("path must end in .xlsx or .csv".into()));
        }
        let dates = match a.opt_str("dates")? {
            None | Some("text") => Dates::Text,
            Some("uk") => Dates::DayFirst,
            Some(_) => return Err(Args::wrong("dates", "\"text\" or \"uk\"")),
        };
        if csv && dates == Dates::DayFirst {
            return Err(ToolError::InvalidArgs("a .csv file has dates as the page writes them: dates goes with .xlsx".into()));
        }
        let (tables, found) = self.wanted_tables(a)?;
        let mut warnings = warnings(&found);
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
        if csv && picked.len() > 1 {
            return Err(ToolError::InvalidArgs(format!("a .csv file holds one table and there are {}: pick one with tables", picked.len())));
        }
        let about: Vec<Value> = picked.iter().map(|(i, t)| about(*i, t, &found.tables)).collect();
        let picked: Vec<Joined> = picked.into_iter().map(|(_, t)| t).collect();
        let [read, unread] = picked.iter().map(Joined::dates).fold([0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
        match dates {
            Dates::DayFirst if unread > 0 => warnings.push(format!(
                "{unread} cells look like dates but do not say which day for sure (a year of two figures, no day or no year), so they were left as text."
            )),
            Dates::Text if !csv && read + unread > 0 => {
                warnings.push(format!("{} dates were left as text. dates: \"uk\" writes them as dates, read day/month/year.", read + unread));
            }
            _ => {}
        }
        let bytes = match picked.first().filter(|_| csv) {
            Some(table) => tables::csv(table).map_err(failed)?,
            None => tables::workbook_with(&picked, dates).map_err(failed)?,
        };
        write_atomic(&path, &bytes)?;
        let mut out =
            json!({ "path": path.to_string_lossy(), "bytes": bytes.len(), "tables": about, "pages": page_notes(&found), "warnings": warnings });
        if dates == Dates::DayFirst {
            out["dates_written"] = json!(read);
            out["dates_left_as_text"] = json!(unread);
        }
        Ok(out)
    }
}

/// `boxes`: `[{page, rect: [left, top, right, bottom], columns?: [place, ...]}]`.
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
            let parts = match b.get("columns").filter(|c| !c.is_null()) {
                None => None,
                Some(c) => {
                    let places: Option<Vec<f64>> = c.as_array().and_then(|c| c.iter().map(Value::as_f64).collect());
                    Some(places.filter(|p| p.len() <= MAX_COLUMN_LINES).ok_or_else(|| {
                        Args::wrong("columns", "a list of at most 200 places where the columns part, in points from the left of the page (from its top where the text runs up or down)")
                    })?)
                }
            };
            Ok(Area { page, rect, parts })
        })
        .collect()
}

fn about(at: usize, t: &Joined, found: &[Table]) -> Value {
    let sum = |of: fn(&Table) -> usize| t.parts.iter().filter_map(|p| found.get(*p)).map(of).sum::<usize>();
    json!({
        "table": at + 1,
        "first_page": t.pages[0] + 1,
        "last_page": t.pages[1] + 1,
        "rows": t.rows.len(),
        "columns": t.rows.first().map_or(0, Vec::len),
        "heading_rows": t.headings,
        "repeated_heading_rows_dropped": t.repeated,
        "cells_with_two_figures": sum(Table::crowded),
        "figure_lines_left_out": sum(|t| t.left_out),
        "word_lines_left_out": sum(|t| t.words_left_out),
        "figures_kept_as_text": sum(Table::marked),
    })
}

fn page_notes(found: &Found) -> Value {
    found.notes.iter().map(|(p, n)| json!({ "page": p + 1, "note": n.id() })).collect()
}

fn warnings(found: &Found) -> Vec<String> {
    [
        (Note::NoText, "has no text to take. If it is a scan, recognize its text first (ocr_recognize)."),
        (Note::Damaged, "is damaged in the file: some or all of its content is missing or can't be read, so a table, or part of one, may be missing."),
        (Note::NoTable, "has no table that could be found. Give a box to take part of a page as a table."),
        (Note::PartlyRead, "has more on it than can be read in full: a table, or part of one, may be missing."),
        (Note::UnknownLetters, "has letters in its tables that the file does not say the meaning of: check them against the page."),
        (
            Note::Crowded,
            "has cells holding two or more figures, kept as text: columns or rows that could not be told apart. Give a box with columns to part them.",
        ),
        (Note::LeftOut, "has lines with figures close to a table that are in no table, such as a total: give a box round all of it to take them."),
        (Note::Marked, "has figures with a footnote mark (125\u{b9}), a word (\u{a3}50 pa), a name or other words that may be another column's in the same cell, kept as text: Excel does not add them up."),
        (
            Note::ColumnAlone,
            "has one column of figures and no table. It may be a column of the table on the page before that had no room there, so that table may have a column missing.",
        ),
        (
            Note::InPieces,
            "has a table that may be the rest of the one before it, or a first row that may not be part of the row it was joined to: check before adding up one sheet. Give a box round all of it to take it as one table.",
        ),
        (
            Note::WordsLeftOut,
            "has words close to a table that were left out of it, such as its headings or the rest of a name: check the table against the page. Give a box round all of it to take them.",
        ),
        (
            Note::HeadingsAgain,
            "has a table that may be two: its headings stand again part of the way down, or it was joined to the one on the page before though that one ends in a total or this one has a title of its own. Check before adding up a column. To part them, give a box round each, or set join to false for tables on different pages.",
        ),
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
