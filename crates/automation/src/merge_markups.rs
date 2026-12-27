//! `comments_merge`: several people's marked-up copies of a drawing merged into the open one.
use std::sync::Arc;

use pdfcraft_engine::DocId;
use pdfcraft_engine::merge::{
    CopyOutcome, CopyReport, CopySource, Entry, MAX_BYTES, MAX_COPIES, MarkupCopy, MergeReport, MergeRequest, Person, TOO_LARGE,
};
use serde_json::{Value, json};

use crate::paths::read_input;
use crate::{Args, Automation, Result, ToolError, failed};

pub(crate) const DESCRIPTION: &str = "Bring the comments, measurements, replies and statuses of marked-up copies of doc into doc, as one undo step. The copies are files (paths) or open documents (others, with their unsaved changes); each page goes to the page with the same number. What doc has already is not added twice, so merging a copy again adds nothing; a comment edited in a copy is added beside the one in doc. Layers and measurement groups with the same name become one. A copy with another number of pages or another page size is held back and reported, not merged, unless include_different is true: use preview first to see each copy's people, counts and differences without changing anything. Returns what was added, was there already (duplicates), was edited in a copy, and could not be brought in (refused, with why) for each copy and person; breaks_signature is true when doc is signed and gets a layer it did not have, which makes its signature invalid. Links, form fields and signatures are not touched.";

pub(crate) fn properties(doc: Value) -> Value {
    json!({
        "doc": doc,
        "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MAX_COPIES, "description": "The marked-up copies to merge, as PDF files." },
        "passwords": { "type": "array", "items": { "type": ["string", "null"] }, "description": "In step with paths: the password that opens each copy, null for none. Never echoed back." },
        "others": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 1, "maxItems": MAX_COPIES, "description": "Marked-up copies that are open (from doc_open)." },
        "preview": { "type": "boolean", "description": "Report what a merge would do and change nothing (default false)." },
        "colors": { "type": "boolean", "description": "Give each person's merged comments a colour of their own; comments already in doc keep theirs (default false)." },
        "include_different": { "type": "boolean", "description": "Merge copies whose page count or page size differs from doc's too (default false)." },
    })
}

fn person(p: &Person) -> Value {
    json!({ "author": p.name, "markups": p.markups, "replies": p.replies, "added": p.added, "edited": p.edited, "duplicates": p.duplicates, "refused": p.refused })
}

fn copy(c: &CopyReport) -> Value {
    let people: Vec<Value> = match c.outcome {
        CopyOutcome::Merged => c.people.iter().map(person).collect(),
        _ => c.people.iter().map(|p| json!({ "author": p.name, "markups": p.markups, "replies": p.replies })).collect(),
    };
    let mut out = json!({ "name": c.name, "people": people });
    if let CopyOutcome::Unusable(why) = &c.outcome {
        out["status"] = json!("unusable");
        out["error"] = json!(why);
        return out;
    }
    out["status"] = json!(if c.outcome == CopyOutcome::HeldBack { "held_back" } else { "merged" });
    if c.survey.differs() {
        let pages: Vec<usize> = c.survey.sizes_differ.iter().map(|p| p.saturating_add(1)).collect();
        out["differs"] = json!({ "pages": c.survey.pages, "doc_pages": c.survey.own_pages, "pages_of_another_size": pages });
    }
    out
}

fn entry(e: &Entry) -> Value {
    let mut out = json!({ "copy": e.copy, "page": e.page.saturating_add(1), "author": e.author, "type": e.kind, "text": e.text });
    if !e.why.is_empty() {
        out["reason"] = json!(e.why);
    }
    out
}

fn report(r: &MergeReport, preview: bool) -> Value {
    let hex = |c: [f64; 3]| c.iter().fold("#".to_owned(), |s, v| format!("{s}{:02X}", (v.clamp(0.0, 1.0) * 255.0).round() as u8));
    let colours: Vec<Value> =
        r.colours.iter().map(|c| json!({ "author": c.name, "color": hex(c.colour), "recolored": c.recoloured, "kept_own_color": c.kept })).collect();
    json!({
        "preview": preview,
        "added": r.added,
        "edited": r.edited,
        "duplicates": r.duplicates,
        "refused": r.refused,
        "copies": r.copies.iter().map(copy).collect::<Vec<_>>(),
        "edited_comments": r.edited_list.iter().map(entry).collect::<Vec<_>>(),
        "refused_comments": r.refused_list.iter().map(entry).collect::<Vec<_>>(),
        "colors": colours,
        "outside_the_page": r.off_page,
        "on_hidden_layers": r.hidden,
        "actions_left_out": r.actions_dropped,
        "measurements_left_ungrouped": r.ungrouped,
        "new_layers": r.new_layers,
        "breaks_signature": r.breaks_signature,
    })
}

impl Automation {
    pub(crate) fn comments_merge(&mut self, a: &Args) -> Result<Value> {
        let id = self.doc(a)?.id;
        let even_if_different = a.opt_bool("include_different")?.unwrap_or(false);
        let paths = if a.get("paths").is_some() { a.strs("paths")? } else { Vec::new() };
        let passwords: Vec<Option<String>> = match a.get("passwords") {
            None | Some(Value::Null) => vec![None; paths.len()],
            Some(Value::Array(v)) if v.len() == paths.len() && v.iter().all(|x| x.is_string() || x.is_null()) => {
                v.iter().map(|x| x.as_str().map(str::to_owned)).collect()
            }
            Some(_) => return Err(ToolError::InvalidArgs("passwords must list a password (or null) for each path".into())),
        };
        let others = if a.get("others").is_some() { a.ints("others")? } else { Vec::new() };
        let count = paths.len().saturating_add(others.len());
        if count == 0 || count > MAX_COPIES {
            return Err(ToolError::InvalidArgs(format!("pass 1 to {MAX_COPIES} marked-up copies, as paths or others")));
        }
        let mut copies: Vec<MarkupCopy> = Vec::with_capacity(count);
        let mut size = 0usize;
        for (path, password) in paths.into_iter().zip(passwords) {
            let path = self.resolve(path, false)?;
            let bytes = Arc::new(read_input(&path)?);
            size = size.saturating_add(bytes.len());
            if size > MAX_BYTES {
                return Err(failed(TOO_LARGE));
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            copies.push(MarkupCopy { name, source: CopySource::File { bytes, password }, even_if_different });
        }
        for other in others {
            let other = u64::try_from(other).map(DocId).map_err(|_| ToolError::InvalidArgs("others must be document ids".into()))?;
            if other == id {
                return Err(ToolError::InvalidArgs("others names doc itself: pass the marked-up copies".into()));
            }
            if self.session.get(other).is_none() {
                return Err(failed(format!("no open document with id {} (see doc_list)", other.0)));
            }
            copies.push(MarkupCopy { even_if_different, ..self.session.markup_copy(other).map_err(failed)? });
        }
        let request = MergeRequest { copies, colours: a.opt_bool("colors")?.unwrap_or(false) };
        let preview = a.opt_bool("preview")?.unwrap_or(false);
        let ready = self.session.merge_job(id, request).map_err(failed)?.run(|_, _| true).map_err(failed)?;
        let done = if preview { ready.report } else { self.session.apply_merge(id, ready).map_err(failed)? };
        Ok(report(&done, preview))
    }
}
