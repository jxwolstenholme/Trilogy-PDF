//! Company stamps for agents: stamps of words, and the stamp sets a team shares as a file.

use std::sync::Arc;

use pdfcraft_engine::company_stamps::{self as stamps, CustomStamp, StampWords};
use serde_json::{Value, json};

use crate::comments::{DEFAULT_AUTHOR, hex, parse_color};
use crate::json::Args;
use crate::{Automation, Result, ToolError, failed};

/// The colour of a stamp of words when none is given: the built-in stamps' blue.
const DEFAULT_COLOR: &str = "#1A4DB3";
/// The category of a stamp that names none.
const DEFAULT_CATEGORY: &str = "My stamps";

/// The words, colour and parts that `a` asks for.
fn words_of(a: &Args) -> Result<StampWords> {
    let part = |key: &str| Ok::<_, ToolError>(a.opt_bool(key)?.unwrap_or(true));
    Ok(StampWords {
        words: a.str("words")?.to_owned(),
        color: parse_color(a.opt_str("color")?.unwrap_or(DEFAULT_COLOR))?,
        name: part("show_name")?,
        date: part("show_date")?,
        time: part("show_time")?,
    })
}

fn refused(e: stamps::StampError) -> ToolError {
    ToolError::InvalidArgs(e.to_string())
}

impl Automation {
    /// Place `stamp` at `at` as the window's Stamp tool does.
    fn place_stamp(&mut self, a: &Args, stamp: &CustomStamp) -> Result<Value> {
        let page = self.page(a)?;
        let at = a.need::<2>("at", "a stamp (its centre)")?;
        let author = a.opt_str("author")?.unwrap_or(DEFAULT_AUTHOR);
        let info = self.doc(a)?.info.pages.get(page).cloned().ok_or_else(|| failed("that page can't be read"))?;
        let edit = stamp.edit(&info, page, at, stamp.filled_line(&self.session, author), author);
        self.apply(a, edit)
    }

    pub(crate) fn stamp_words(&mut self, a: &Args) -> Result<Value> {
        let stamp = CustomStamp::from_words(DEFAULT_CATEGORY, words_of(a)?).map_err(refused)?;
        self.place_stamp(a, &stamp)
    }

    fn stamp_set(&self, path: &str) -> Result<Vec<CustomStamp>> {
        let path = self.resolve(path, false)?;
        let read = stamps::read_set_file(&path).map_err(|e| failed(format!("{}: {e}", path.display())))?;
        read.map_err(|e| failed(format!("{}: {e}", path.display())))
    }

    pub(crate) fn stamp_set_list(&self, a: &Args) -> Result<Value> {
        let list: Vec<Value> = self
            .stamp_set(a.str("path")?)?
            .iter()
            .map(|s| match &s.words {
                Some(w) => json!({
                    "category": s.category, "name": s.name, "kind": "words", "words": w.words, "color": hex(w.color.map(|v| v as f32)),
                    "show_name": w.name, "show_date": w.date, "show_time": w.time,
                }),
                None => json!({ "category": s.category, "name": s.name, "kind": "picture", "file_page": s.page.saturating_add(1), "line": s.line }),
            })
            .collect();
        Ok(json!({ "count": list.len(), "stamps": list }))
    }

    /// One entry of `stamp_set_save`'s `stamps`: a picture file, or words.
    fn set_entry(&self, entry: &Value) -> Result<CustomStamp> {
        const KEYS: [&str; 10] = ["words", "color", "show_name", "show_date", "show_time", "category", "path", "name", "file_page", "line"];
        let fields = entry.as_object().ok_or_else(|| Args::wrong("stamps", "an array of objects"))?;
        if let Some(key) = fields.keys().find(|k| !KEYS.contains(&k.as_str())) {
            return Err(ToolError::InvalidArgs(format!("a stamp has no {key:?}: give {}", KEYS.join(", "))));
        }
        let a = Args(entry);
        let category = a.opt_str("category")?.unwrap_or(DEFAULT_CATEGORY);
        let Some(path) = a.opt_str("path")? else {
            return CustomStamp::from_words(category, words_of(&a)?).map_err(refused);
        };
        if a.get("words").is_some() {
            return Err(ToolError::InvalidArgs("a stamp is made of words or of the picture at path, not both".into()));
        }
        let path = self.resolve(path, false)?;
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
        let page = a.opt_int("file_page")?.unwrap_or(1).max(1) - 1;
        Ok(CustomStamp {
            category: category.to_owned(),
            name: a.opt_str("name")?.unwrap_or(stem).to_owned(),
            page: usize::try_from(page).map_err(|_| Args::wrong("file_page", "a page of the file"))?,
            data: Arc::new(crate::read_input(&path)?),
            line: a.opt_str("line")?.filter(|l| !l.trim().is_empty()).map(str::to_owned),
            words: None,
            file,
        })
    }

    pub(crate) fn stamp_set_save(&self, a: &Args) -> Result<Value> {
        let mut set = Vec::new();
        for path in a.get("paths").map(|_| a.strs("paths")).transpose()?.unwrap_or_default() {
            stamps::add_stamps(&mut set, self.stamp_set(path)?).map_err(refused)?;
        }
        if let Some(entries) = a.get("stamps") {
            let entries = entries.as_array().ok_or_else(|| Args::wrong("stamps", "an array of objects"))?;
            for entry in entries {
                stamps::add_stamps(&mut set, vec![self.set_entry(entry)?]).map_err(refused)?;
            }
        }
        let bytes = stamps::write_set(&set).map_err(refused)?;
        let target = self.resolve(a.str("out")?, true)?;
        crate::write_atomic(&target, &bytes)?;
        Ok(json!({ "path": target, "count": set.len() }))
    }

    pub(crate) fn stamp_set_place(&mut self, a: &Args) -> Result<Value> {
        let name = a.str("name")?;
        let category = a.opt_str("category")?;
        let set = self.stamp_set(a.str("path")?)?;
        let mut found = set.iter().filter(|s| s.name == name && category.is_none_or(|c| s.category == c));
        let stamp = found.next().ok_or_else(|| failed(format!("the set has no stamp named {name:?} (see stamp_set_list)")))?;
        if found.next().is_some() {
            return Err(failed(format!("the set has more than one stamp named {name:?}: pass its category")));
        }
        self.place_stamp(a, stamp)
    }
}
