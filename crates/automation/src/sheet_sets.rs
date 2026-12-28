//! `doc_overlay_sets`: compare two sets of drawings, or list which sheets would be compared.

use std::sync::Arc;

use pdfcraft_engine::sheet_sets::{
    Doubt, DrawingSet, NumberSource, Pairing, RowFlag, SetFile, SetsJob, SetsOptions, Settled, SheetResult, read_set, same_files,
};
use serde_json::{Value, json};

use crate::json::Args;
use crate::paths::read_input;
use crate::{Automation, Result, ToolError, failed};

/// The most files one set may name.
const MAX_FILES: usize = 2000;

impl Automation {
    pub(crate) fn doc_overlay_sets(&mut self, a: &Args) -> Result<Value> {
        let (old, new) = (self.set_files(a, "old_paths", "old_passwords")?, self.set_files(a, "new_paths", "new_passwords")?);
        if old.is_empty() || new.is_empty() {
            return Err(ToolError::InvalidArgs("old_paths and new_paths must each name a file".into()));
        }
        let mut options = SetsOptions::default();
        for (key, colour) in [("old_color", &mut options.old_colour), ("new_color", &mut options.new_colour)] {
            if let Some(c) = a.opt_str(key)? {
                *colour = crate::comments::parse_color(c)?;
            }
        }
        options.fit = a.opt_bool("fit")?.unwrap_or(options.fit);
        let preview = a.opt_bool("preview")?.unwrap_or(false);
        let name = a.opt_str("name")?.unwrap_or("Drawing sets.pdf").to_owned();
        let read = |files| read_set(files, |_, _| true).map(Arc::new).map_err(failed);
        let (old, new) = (read(old)?, read(new)?);
        let mut pairing = Pairing::of(&old.numbers(), &new.numbers());
        for pair in a.get("pairs").map(pairs).transpose()?.unwrap_or_default() {
            if !pairing.pair(pair.0, pair.1) {
                return Err(ToolError::InvalidArgs(format!("there is no sheet {} in the old set or {} in the new one", pair.0 + 1, pair.1 + 1)));
            }
        }
        for (key, which) in [("leave_out_old", 0), ("leave_out_new", 1)] {
            for sheet in a.opt_ints(key)?.unwrap_or_default() {
                let wanted = usize::try_from(sheet).ok().and_then(|n| n.checked_sub(1));
                let of = |row: &pdfcraft_engine::sheet_sets::PairingRow| if which == 0 { row.old } else { row.new };
                let row = pairing.rows().iter().position(|r| wanted.is_some() && of(r) == wanted);
                let row = row.ok_or_else(|| ToolError::InvalidArgs(format!("{key}: there is no sheet {sheet}")))?;
                pairing.set_included(row, false);
            }
        }
        if preview {
            return Ok(listing(&old, &new, &pairing));
        }
        let out = SetsJob { old, new, pairing, options }.run(|_, _| true).map_err(failed)?;
        let id = self.session.open_new(name, out.bytes).map_err(failed)?;
        let mut result = crate::json::summary(self.session.get(id).ok_or_else(|| failed("the document vanished"))?);
        result["sheets"] = out.sheets.iter().map(sheet).collect();
        result["warnings"] = json!(out.warnings);
        Ok(result)
    }

    /// The files of one set, each path held to the root.
    fn set_files(&self, a: &Args, key: &str, passwords: &str) -> Result<Vec<SetFile>> {
        let paths = a.strs(key)?;
        if paths.len() > MAX_FILES {
            return Err(ToolError::InvalidArgs(format!("{key} can name at most {MAX_FILES} files")));
        }
        let given = match a.get(passwords) {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(v)) if v.len() == paths.len() && v.iter().all(|x| x.is_string() || x.is_null()) => v.clone(),
            Some(_) => return Err(ToolError::InvalidArgs(format!("{passwords} must list a password (or null) for each path"))),
        };
        let paths = paths.into_iter().map(|p| self.resolve(p, false)).collect::<Result<Vec<_>>>()?;
        let files = paths.iter().enumerate().map(|(i, path)| {
            Ok(SetFile {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                bytes: Arc::new(read_input(path)?),
                password: given.get(i).and_then(Value::as_str).map(str::to_owned),
            })
        });
        files.collect()
    }
}

/// `[old sheet, new sheet]` pairs, counted from 1, as 0-based places.
fn pairs(value: &Value) -> Result<Vec<(usize, usize)>> {
    let at = |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
    let read = |pair: &Value| match pair.as_array()?.as_slice() {
        [old, new] => Some((at(old)?, at(new)?)),
        _ => None,
    };
    value
        .as_array()
        .and_then(|pairs| pairs.iter().map(read).collect::<Option<Vec<_>>>())
        .ok_or_else(|| ToolError::InvalidArgs("pairs must be [old sheet, new sheet] pairs from 1".into()))
}

/// Both sets' sheets and how they pair.
fn listing(old: &DrawingSet, new: &DrawingSet, pairing: &Pairing) -> Value {
    let sheets = |set: &DrawingSet| -> Value {
        let line = |(i, s): (usize, &pdfcraft_engine::sheet_sets::Sheet)| {
            let (file, page) = set.place(i).unwrap_or_default();
            let number = s.number.as_ref();
            let source = number.map(|n| source_name(n.source));
            let doubt = number.and_then(|n| n.doubt.as_ref()).map(|doubt| match doubt {
                Doubt::Unfinished => "it looks like only part of a number".to_owned(),
                Doubt::Weak => "it may be a level, a revision or a project number".to_owned(),
                Doubt::Apart => "it is away from the caption, and may be another box's number".to_owned(),
                Doubt::Named(source, other) => format!("the {} says {other}", source_name(*source)),
                Doubt::Rival(other) => format!("the title block gives {other} too"),
            });
            json!({ "sheet": i + 1, "file": file, "page": page, "number": number.map(|n| &n.number), "revision": number.and_then(|n| n.revision.as_ref()), "read_from": source, "doubt": doubt })
        };
        json!({
            "sheets": set.sheets.iter().enumerate().map(line).collect::<Vec<_>>(),
            "unreadable": set.unreadable.iter().map(|(file, why)| json!({ "file": file, "why": why })).collect::<Vec<_>>(),
        })
    };
    let rows = pairing.rows().iter().enumerate().map(|(i, row)| {
        let why = pairing.flag(i).map(|f| match f {
            RowFlag::SameNumber => "more than one sheet has this number",
            RowFlag::NoNumber => "no drawing number was found",
            RowFlag::Doubtful => "a number is doubtful: name the pair in pairs to confirm it",
        });
        json!({ "old": row.old.map(|i| i + 1), "new": row.new.map(|i| i + 1), "compare": row.include, "to_check": why })
    });
    json!({ "old": sheets(old), "new": sheets(new), "pairs": rows.collect::<Vec<_>>(), "same_files": same_files(old, new) })
}

fn source_name(source: NumberSource) -> &'static str {
    match source {
        NumberSource::TitleBlock => "title block",
        NumberSource::PageLabel => "page label",
        NumberSource::Bookmark => "bookmark",
        NumberSource::FileName => "file name",
    }
}

fn sheet(s: &SheetResult) -> Value {
    let place = |p: &Option<(String, usize, Option<String>)>| {
        p.as_ref().map(|(file, page, revision)| json!({ "file": file, "page": page, "revision": revision }))
    };
    let confirmed = s.confirmed.map(|how| match how {
        Settled::One => "one by one",
        Settled::Together => "all at once",
    });
    json!({ "name": s.name, "result": s.status.label().to_lowercase(), "old": place(&s.old), "new": place(&s.new), "overlay_page": s.overlay, "notes": s.notes, "may_be_different": s.different, "confirmed": confirmed })
}
