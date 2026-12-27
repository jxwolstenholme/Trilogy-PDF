//! Tables through the tools: found, listed and written to Excel files.

use std::fmt::Write as _;
use std::path::PathBuf;

use craft_xlsx as x;
use pdfcraft_automation::{Automation, Content, ToolError};
use pdfcraft_testkit::Pdf;
use serde_json::{Value, json};

fn call(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

/// Three pages: a cost plan that carries on to the second, and a page with only a picture of one.
fn plan() -> Vec<u8> {
    let page = |rows: &[[&str; 3]]| {
        let mut out = String::new();
        for (i, row) in std::iter::once(&["Item", "Ref", "Cost"]).chain(rows).enumerate() {
            for (x, t) in [50, 250, 350].iter().zip(row) {
                let t = t.replace('(', "\\(").replace(')', "\\)").replace('£', "\\243");
                let _ = writeln!(out, "BT /F 10 Tf {x} {} Td ({t}) Tj ET", 700 - 16 * i);
            }
        }
        out
    };
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 /MediaBox [0 0 595 842] >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    let contents = [
        page(&[["Demolition", "001", "£120,000"], ["Piling", "002", "£340,500.50"], ["Credit", "003", "(3,400)"]]),
        page(&[["Frame", "004", "£1,250,000"], ["Roof", "005", "£90,000"]]),
        "0.5 g 50 600 300 100 re f".to_owned(),
    ];
    for (i, content) in contents.iter().enumerate() {
        pdf =
            pdf.obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F 3 0 R >> >> >>", 5 + 2 * i)).stream("", content);
    }
    pdf.build()
}

fn opened(test: &str) -> (Automation, PathBuf) {
    let dir = std::env::temp_dir().join(format!("pdfcraft-tables-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plan.pdf"), plan()).unwrap();
    let mut a = Automation::new().with_root(&dir).unwrap();
    call(&mut a, "doc_open", json!({ "path": "plan.pdf" }));
    (a, dir)
}

fn sheets(path: PathBuf) -> Vec<(String, Vec<Vec<x::Value>>)> {
    let doc = x::Document::read(&std::fs::read(path).unwrap(), &x::Limits::default()).unwrap();
    let names = doc.workbook.sheets.iter().map(|s| s.name.clone());
    let rows = doc.worksheets.iter().map(|w| {
        let rows = &w.as_ref().unwrap().rows;
        rows.iter().map(|r| r.cells.iter().map(|c| c.value.resolve(&doc.shared_strings, false)).collect()).collect()
    });
    names.zip(rows).collect()
}

#[test]
fn a_table_over_two_pages_is_listed_and_written_as_one_sheet() {
    let (mut a, dir) = opened("joined");
    let listed = call(&mut a, "doc_tables", json!({ "doc": 1 }));
    assert_eq!((&listed["count"], &listed["tables"][0]["last_page"]), (&json!(1), &json!(2)), "{listed}");
    assert_eq!(listed["tables"][0]["cells"][3], json!(["Credit", "003", "(3,400)"]));
    assert_eq!(listed["pages"], json!([{ "page": 3, "note": "no_text" }]));
    assert!(listed["warnings"][0].as_str().unwrap().contains("recognize"), "{listed}");

    let written = call(&mut a, "doc_export_tables", json!({ "doc": 1, "path": "plan.xlsx" }));
    assert_eq!(written["tables"][0]["repeated_heading_rows_dropped"], 1);
    let sheets = sheets(dir.join("plan.xlsx"));
    assert_eq!(sheets.len(), 1);
    let (name, rows) = &sheets[0];
    assert_eq!((name.as_str(), rows.len()), ("Pages 1-2", 6));
    assert_eq!(rows[2], [x::Value::text("Piling"), x::Value::text("002"), x::Value::Number(340_500.5)]);
    assert_eq!(rows[3][2], x::Value::Number(-3400.0));
}

#[test]
fn pages_tables_and_boxes_choose_what_is_written() {
    let (mut a, dir) = opened("chosen");
    call(&mut a, "doc_export_tables", json!({ "doc": 1, "path": "second.xlsx", "join": false, "tables": [2] }));
    assert_eq!(sheets(dir.join("second.xlsx")).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Page 2"]);
    // The first two columns of the first page, down to its second row.
    let boxed = json!([{ "page": 1, "rect": [40, 130, 300, 165] }]);
    call(&mut a, "doc_export_tables", json!({ "doc": 1, "path": "part.xlsx", "boxes": boxed }));
    let part = sheets(dir.join("part.xlsx"));
    assert_eq!(part[0].1.len(), 2, "{part:?}");
    assert_eq!(part[0].1[1], [x::Value::text("Demolition"), x::Value::text("001")]);
}

#[test]
fn nothing_is_written_when_there_is_nothing_to_write() {
    let (mut a, dir) = opened("refused");
    match a.call("doc_export_tables", &json!({ "doc": 1, "path": "none.xlsx", "pages": [3] })) {
        Err(ToolError::Failed(m)) => assert!(m.contains("recognize"), "{m}"),
        other => panic!("a page without text: {other:?}"),
    }
    for args in [
        json!({ "doc": 1, "path": "none.csv" }),
        json!({ "doc": 1, "path": "none.xlsx", "tables": [9] }),
        json!({ "doc": 1, "path": "none.xlsx", "tables": [] }),
        json!({ "doc": 1, "path": "none.xlsx", "pages": [1], "boxes": [{ "page": 1, "rect": [0, 0, 9, 9] }] }),
        json!({ "doc": 1, "path": "none.xlsx", "boxes": [{ "page": 9, "rect": [0, 0, 9, 9] }] }),
        json!({ "doc": 1, "path": "none.xlsx", "boxes": [{ "page": 1, "rect": [9, 0, 0, 9] }] }),
        json!({ "doc": 1, "path": "none.xlsx", "boxes": [{ "page": 1, "rect": [0, 0, 9] }] }),
    ] {
        assert!(matches!(a.call("doc_export_tables", &args), Err(ToolError::InvalidArgs(_))), "{args}");
    }
    assert!(!dir.join("none.xlsx").exists() && !dir.join("none.csv").exists());
}
