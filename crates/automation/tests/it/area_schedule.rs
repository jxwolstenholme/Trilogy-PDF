//! The area schedule through the tools: details given, saved and reopened, totals, and both exports.

use std::path::{Path, PathBuf};

use pdfcraft_automation::{Automation, Content, ToolError};
use serde_json::{Value, json};

/// A folder of its own per test: the tests of this binary run at the same time.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-area-schedule-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    let out = a.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"));
    out.into_iter()
        .find_map(|c| match c {
            Content::Json(v) => Some(v),
            Content::Png { .. } => None,
        })
        .unwrap()
}

/// A blank document of `pages` pages, page 1 at 0.1 m to the point.
fn plan(a: &mut Automation, pages: usize) -> u64 {
    let doc = ok(a, "doc_create", json!({"from":"blank","pages":pages}))["doc"].as_u64().unwrap();
    ok(a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    doc
}

/// An area `w` by `h` points on `page`.
fn area(a: &mut Automation, doc: u64, page: usize, w: f64, h: f64) {
    ok(a, "measure_area", json!({"doc":doc,"page":page,"points":[[10,10],[10.0+w,10],[10.0+w,10.0+h],[10,10.0+h]]}));
}

fn near(got: &Value, want: f64) {
    let got = got.as_f64().unwrap_or_else(|| panic!("{got} is not a number"));
    assert!((got - want).abs() < 1e-6 * want.abs().max(1.0), "{got} is not {want}");
}

fn auto(root: &Path) -> Automation {
    Automation::new().with_root(root).unwrap()
}

#[test]
fn areas_are_described_scheduled_saved_and_exported() {
    let dir = workdir("whole");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 2);
    area(&mut a, doc, 1, 100.0, 100.0);
    area(&mut a, doc, 1, 80.0, 100.0);
    // Page 2 has no scale.
    area(&mut a, doc, 2, 100.0, 100.0);
    let both = json!([{"page":1,"index":1},{"page":1,"index":2}]);
    ok(&mut a, "measure_details", json!({"doc":doc,"items":both,"floor":"Ground","use":"Office","basis":"gia"}));
    ok(&mut a, "measure_details", json!({"doc":doc,"items":[{"page":1,"index":2}],"basis":"NIA","name":"=HYPERLINK(\"x\")"}));
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"plan.pdf"}));
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].as_u64().unwrap();
    let s = ok(&mut a, "measure_schedule", json!({"doc":doc}));
    // 10 m x 10 m gross and 8 m x 10 m net.
    let rows = s["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[0]["page"], &rows[1]["index"], &rows[2]["page"]), (3, &json!(1), &json!(2), &json!(2)));
    near(&rows[0]["m2"], 100.0);
    near(&rows[1]["sq_ft"], 80.0 * 10.7639104167);
    assert_eq!((&rows[1]["basis"], &rows[1]["floor"], &rows[1]["use"]), (&json!("NIA"), &json!("Ground"), &json!("Office")));
    assert_eq!((&rows[2]["status"], &rows[2]["m2"], &s["no_scale"]), (&json!("no_scale"), &Value::Null, &json!(1)));
    near(&s["overall"]["gia"]["m2"], 100.0);
    near(&s["overall"]["nia"]["m2"], 80.0);
    assert_eq!(s["overall"]["no_basis"], Value::Null, "an area without a scale totals nothing");
    near(&s["net_to_gross"], 0.8);
    assert_eq!(s["floors"][0]["name"], "Ground");
    near(&s["floors"][0]["net_to_gross"], 0.8);
    near(&s["uses"][0]["gia"]["m2"], 100.0);

    let out = ok(&mut a, "measure_schedule_export", json!({"doc":doc,"out":"areas.csv"}));
    assert_eq!((&out["areas"], &out["no_scale"]), (&json!(3), &json!(1)));
    let csv = std::fs::read_to_string(dir.join("areas.csv")).unwrap();
    assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{csv}");
    ok(&mut a, "measure_schedule_export", json!({"doc":doc,"out":"areas.XLSX"}));
    assert!(std::fs::read(dir.join("areas.XLSX")).unwrap().starts_with(b"PK"));

    // One undo takes the change from every area it was made to.
    ok(&mut a, "measure_details", json!({"doc":doc,"items":both,"floor":"","basis":"none"}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["overall"]["gia"], Value::Null);
    ok(&mut a, "edit_undo", json!({"doc":doc}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"], s["rows"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_bad_call_changes_nothing_and_says_why() {
    let dir = workdir("bad");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 1);
    area(&mut a, doc, 1, 100.0, 100.0);
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[[10,10],[50,10]]}));
    let one = json!([{"page":1,"index":1}]);
    for bad in [
        json!({"doc":doc,"items":one}),
        json!({"doc":doc,"items":one,"basis":"IPMS"}),
        json!({"doc":doc,"items":one,"basis":7}),
        json!({"doc":doc,"items":one,"floor":["G"]}),
        json!({"doc":doc,"items":one,"floor":"x".repeat(1000)}),
        json!({"doc":doc,"items":[],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"indx":1}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"index":0}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"index":1},{"page":1,"index":2}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":u64::MAX,"index":u64::MAX}],"floor":"G"}),
    ] {
        let refused = a.call("measure_details", &bad);
        assert!(matches!(&refused, Err(ToolError::InvalidArgs(e) | ToolError::Failed(e)) if !e.is_empty()), "{bad}: {refused:?}");
    }
    for out in ["areas.pdf", "areas", "../areas.csv", ""] {
        assert!(a.call("measure_schedule_export", &json!({"doc":doc,"out":out})).is_err(), "{out}");
    }
    let row = ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"][0].clone();
    assert_eq!((&row["floor"], &row["basis"]), (&json!(""), &Value::Null));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_copied_area_stays_in_the_schedule_and_a_new_figure_is_said() {
    let dir = workdir("copied");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 2);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":2,"units_per_point":0.2,"unit":"m"}));
    area(&mut a, doc, 1, 100.0, 100.0);
    ok(&mut a, "measure_details", json!({"doc":doc,"items":[{"page":1,"index":1}],"name":"Caf\u{e9}","floor":"Ground","basis":"GIA"}));
    let copied = ok(&mut a, "comments_copy", json!({"doc":doc,"comments":[[1,1]]}))["xfdf"].clone();
    let same = ok(&mut a, "comments_paste", json!({"doc":doc,"page":1,"xfdf":copied}));
    assert_eq!(same["warnings"], Value::Null);
    let other = ok(&mut a, "comments_paste", json!({"doc":doc,"page":2,"xfdf":copied}));
    let said = other["warnings"].to_string();
    assert!(said.contains("100.00") && said.contains("400.00"), "{said}");
    let s = ok(&mut a, "measure_schedule", json!({"doc":doc}));
    let rows = s["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, m2) in rows.iter().zip([100.0, 100.0, 400.0]) {
        near(&row["m2"], m2);
        assert_eq!((&row["name"], &row["floor"], &row["basis"]), (&json!("Caf\u{e9}"), &json!("Ground"), &json!("GIA")));
    }
    let _ = std::fs::remove_dir_all(dir);
}
