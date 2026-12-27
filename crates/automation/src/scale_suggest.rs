//! Drawing scales from the title blocks: what each page says, and setting the chosen ones in one step.
use crate::{Args, Automation, Result, ToolError, failed};
use pdfcraft_engine::scale_suggest::{self, PageScale, ViewportScale};
use serde_json::{Value, json};

/// What `measure_scale_suggest` says beside every answer.
const CHECK: &str = "These are read from the sheets and can be wrong. Check one printed dimension on each page before relying on its scale.";

fn found(page: &PageScale, set: &[ViewportScale]) -> Value {
    let set: Vec<Value> = set
        .iter()
        .map(|s| {
            let mut one = json!(s.scale);
            if let Some(one) = one.as_object_mut() {
                one.insert("part_of_page".into(), json!(s.part));
            }
            one
        })
        .collect();
    let mut out = json!({ "page": page.page.saturating_add(1), "already_set": set });
    match &page.finding {
        Ok(s) => {
            let notes: Vec<String> = s.notes().iter().map(ToString::to_string).collect();
            out["suggestion"] =
                json!({ "ratio": s.ratio, "stated": s.stated, "adjusted": s.adjusted(), "confident": s.certain(), "words": s.words, "notes": notes });
        }
        Err(why) => {
            out["reason"] = json!(why.to_string());
            out["needs_recognition"] = json!(why.needs_recognition());
        }
    }
    out
}

/// `scales`: `[{"page": 1, "ratio": 100}, …]`, pages from 1.
fn chosen(a: &Args) -> Result<Vec<(usize, f64)>> {
    let list = a.get("scales").and_then(Value::as_array).ok_or_else(|| ToolError::InvalidArgs("scales must be a list of {page, ratio}".into()))?;
    list.iter()
        .map(|item| {
            if let Some(key) = item.as_object().and_then(|o| o.keys().find(|k| !matches!(k.as_str(), "page" | "ratio"))) {
                return Err(ToolError::InvalidArgs(format!("each scale takes only page and ratio, not {key:?}")));
            }
            let page = item.get("page").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
            match (page, item.get("ratio").and_then(Value::as_f64)) {
                (Some(page), Some(ratio)) => Ok((page, ratio)),
                _ => Err(ToolError::InvalidArgs("each scale needs a page from 1 and a ratio".into())),
            }
        })
        .collect()
}

impl Automation {
    pub(crate) fn scales_suggested(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let pages = if a.opt_ints("pages")?.is_some() { self.pages(a, "pages")? } else { Vec::new() };
        let set = scale_suggest::scales_set(doc);
        let pages = doc.suggest_scales(&pages).map_err(failed)?;
        let pages: Vec<Value> = pages.iter().map(|p| found(p, set.get(p.page).map(Vec::as_slice).unwrap_or_default())).collect();
        Ok(json!({ "pages": pages, "check": CHECK }))
    }

    pub(crate) fn scales_apply(&mut self, a: &Args) -> Result<Value> {
        let (doc, scales) = (self.doc(a)?, chosen(a)?);
        if !a.opt_bool("replace")?.unwrap_or(false) {
            let set = scale_suggest::scales_set(doc);
            if let Some((page, _)) = scales.iter().find(|(page, _)| set.get(*page).is_some_and(|s| !s.is_empty())) {
                return Err(failed(format!("page {} already has a scale; pass replace: true to change it", page.saturating_add(1))));
            }
        }
        let edit = scale_suggest::scale_edit(doc, &scales, a.opt_bool("rescale")?.unwrap_or(false)).map_err(failed)?;
        self.apply(a, edit)
    }
}
