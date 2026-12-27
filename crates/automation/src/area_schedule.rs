//! What measured areas are for, and the schedule of them.
use crate::{Args, Automation, Result, ToolError, failed};
use pdfcraft_engine::{
    Edit,
    measure::{
        details::{Basis, Change},
        schedule,
    },
};
use serde_json::{Value, json};

/// The most areas one call changes.
const MAX_ITEMS: usize = 100_000;

/// `items`: `[{"page": 1, "index": 1}, …]`, from 1 as `measure_list` numbers them.
fn items(a: &Args) -> Result<Vec<(usize, usize)>> {
    let list = a.get("items").and_then(Value::as_array).filter(|l| !l.is_empty() && l.len() <= MAX_ITEMS);
    let list = list.ok_or_else(|| ToolError::InvalidArgs("items must be a list of {page, index}".into()))?;
    list.iter()
        .map(|item| {
            // A misspelt key would otherwise be dropped in silence.
            if let Some(k) = item.as_object().and_then(|o| o.keys().find(|k| !matches!(k.as_str(), "page" | "index"))) {
                return Err(ToolError::InvalidArgs(format!("each item takes only page and index, not {k:?}")));
            }
            let at = |key: &str| item.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
            at("page").zip(at("index")).ok_or_else(|| ToolError::InvalidArgs("each item needs a page and an index, both from 1".into()))
        })
        .collect()
}

fn change(a: &Args) -> Result<Change> {
    let text = |key: &str| a.opt_str(key).map(|s| s.map(str::to_owned));
    let basis = match a.opt_str("basis")? {
        None => None,
        Some(s) if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("none") => Some(None),
        Some(s) => Some(Some(Basis::from_name(s).ok_or_else(|| ToolError::InvalidArgs("basis must be GIA, NIA, GEA or none".into()))?)),
    };
    Ok(Change { name: text("name")?, floor: text("floor")?, usage: text("use")?, basis })
}

fn notes(s: &schedule::Schedule) -> Value {
    json!(schedule::notes(s).iter().map(ToString::to_string).collect::<Vec<_>>())
}

impl Automation {
    pub(crate) fn area_details(&mut self, a: &Args) -> Result<Value> {
        let edit = Edit::SetAreaDetails { items: items(a)?, change: change(a)? };
        self.apply(a, edit)
    }

    pub(crate) fn area_schedule(&self, a: &Args) -> Result<Value> {
        let schedule = self.doc(a)?.area_schedule().map_err(failed)?;
        let mut out = json!(schedule);
        for row in out["rows"].as_array_mut().into_iter().flatten() {
            for key in ["page", "index"] {
                let from_one = row[key].as_u64().map(|n| n.saturating_add(1));
                row[key] = json!(from_one);
            }
        }
        out["notes"] = notes(&schedule);
        Ok(out)
    }

    pub(crate) fn area_schedule_export(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let s = doc.area_schedule().map_err(failed)?;
        let out = a.str("out")?;
        let target = self.resolve(out, true)?;
        let extension = target.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        let bytes = match extension.as_str() {
            "xlsx" => pdfcraft_engine::area_schedule::workbook(&s, &doc.name, &self.session.stamp_line("{date}", "")).map_err(failed)?,
            "csv" => schedule::csv(&s).into_bytes(),
            _ => return Err(ToolError::InvalidArgs("out must end in .xlsx or .csv".into())),
        };
        crate::write_atomic(&target, &bytes)?;
        Ok(json!({
            "path": target, "areas": s.rows.len(), "no_scale": s.no_scale, "unknown_unit": s.unknown_unit,
            "unreadable": s.unreadable, "truncated": s.truncated, "notes": notes(&s),
        }))
    }
}
