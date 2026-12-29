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
        json!({ "doc": 1, "path": "none.ods" }),
        json!({ "doc": 1, "path": "none.csv", "join": false }),
        json!({ "doc": 1, "path": "none.csv", "tables": [1], "dates": "uk" }),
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

#[test]
fn a_box_can_leave_the_other_tables_and_have_its_columns_parted() {
    let (mut a, _) = opened("parted");
    let found = call(&mut a, "doc_tables", json!({ "doc": 1, "join": false }));
    let used = &found["tables"][0]["boxes"][0];
    let columns = used["columns"].as_array().unwrap();
    assert_eq!(columns.len(), 2);
    // The first line taken away: the item and its reference share a cell.
    let boxed = json!([{ "page": 1, "rect": used["rect"], "columns": [columns[1]] }]);
    let listed = call(&mut a, "doc_tables", json!({ "doc": 1, "join": false, "boxes": boxed, "others": true }));
    assert_eq!((&listed["count"], &listed["tables"][1]), (&json!(2), &found["tables"][1]), "{listed}");
    assert_eq!(listed["tables"][0]["cells"][1], json!(["Demolition 001", "£120,000"]));
    let alone = call(&mut a, "doc_tables", json!({ "doc": 1, "boxes": [{ "page": 1, "rect": used["rect"], "columns": [] }] }));
    assert_eq!((&alone["count"], &alone["tables"][0]["columns"]), (&json!(1), &json!(1)));
    for columns in [json!("left"), json!([1, "2"]), json!(vec![1; 201])] {
        let args = json!({ "doc": 1, "boxes": [{ "page": 1, "rect": [0, 0, 9, 9], "columns": columns }] });
        assert!(matches!(a.call("doc_tables", &args), Err(ToolError::InvalidArgs(_))), "{args}");
    }
}

/// A one-page document of `[x, y from the foot, text]`, opened.
fn opened_page(test: &str, texts: &[(i32, i32, &str)]) -> (Automation, PathBuf) {
    let (mut a, dir) = opened(test);
    let content = texts.iter().fold(String::new(), |mut s, (x, y, t)| {
        let _ = writeln!(s, "BT /F 10 Tf {x} {y} Td ({t}) Tj ET");
        s
    });
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 595 842] >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F 3 0 R >> >> >>")
        .stream("", &content)
        .build();
    std::fs::write(dir.join("page.pdf"), pdf).unwrap();
    call(&mut a, "doc_open", json!({ "path": "page.pdf" }));
    (a, dir)
}

#[test]
fn dates_are_written_as_dates_only_when_asked_and_doubtful_ones_counted() {
    let texts = [(50, 700, "Expiry"), (200, 700, "Rent"), (50, 680, "25/12/2026"), (200, 680, "5,000"), (50, 660, "1.3.27"), (200, 660, "2,000")];
    let (mut a, dir) = opened_page("dates", &texts);
    let plain = call(&mut a, "doc_export_tables", json!({ "doc": 2, "path": "text.xlsx" }));
    assert!(plain["warnings"][0].as_str().unwrap().contains("2 dates were left as text"), "{plain}");
    assert_eq!(sheets(dir.join("text.xlsx"))[0].1[1][0], x::Value::text("25/12/2026"));
    let asked = call(&mut a, "doc_export_tables", json!({ "doc": 2, "path": "dates.xlsx", "dates": "uk" }));
    assert_eq!((&asked["dates_written"], &asked["dates_left_as_text"]), (&json!(1), &json!(1)), "{asked}");
    let rows = &sheets(dir.join("dates.xlsx"))[0].1;
    assert_eq!((&rows[1][0], &rows[2][0]), (&x::Value::Number(46_381.0), &x::Value::text("1.3.27")));
    assert!(matches!(a.call("doc_export_tables", &json!({ "doc": 2, "path": "x.xlsx", "dates": "us" })), Err(ToolError::InvalidArgs(_))));
}

#[test]
fn figures_left_out_are_counted_and_warned_of() {
    let texts = [
        (50, 700, "Item"),
        (200, 700, "Cost"),
        (50, 684, "Fees"),
        (200, 684, "5,000"),
        (50, 668, "Works"),
        (200, 668, "2,000"),
        (75, 630, "Allow"),
        (160, 630, "9,999"),
        (300, 630, "for fees"),
    ];
    let (mut a, _) = opened_page("left", &texts);
    let listed = call(&mut a, "doc_tables", json!({ "doc": 2 }));
    assert_eq!(listed["tables"][0]["figure_lines_left_out"], 1, "{listed}");
    assert!(listed["warnings"][0].as_str().unwrap().contains("in no table"), "{listed}");
}

#[test]
fn figures_kept_as_text_are_counted_and_warned_of() {
    let rows = [(700, "Unit", "Rent"), (684, "Shop", "5,000 7,500"), (668, "Store", "2,000 pa"), (652, "Yard", "1,000"), (636, "Kiosk", "900")];
    let texts: Vec<(i32, i32, &str)> = rows.iter().flat_map(|(y, a, b)| [(50, *y, *a), (200, *y, *b)]).collect();
    // Read as one column, the figures of two are in one cell.
    let (mut a, _) = opened_page("kept", &texts);
    let boxed = json!([{ "page": 1, "rect": [40, 130, 300, 215], "columns": [150] }]);
    let listed = call(&mut a, "doc_tables", json!({ "doc": 2, "boxes": boxed }));
    let table = &listed["tables"][0];
    assert_eq!(table["cells"][1], json!(["Shop", "5,000 7,500"]), "{listed}");
    assert_eq!((&table["cells_with_two_figures"], &table["figures_kept_as_text"]), (&json!(1), &json!(1)), "{listed}");
    let warned = |what: &str| listed["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains(what));
    assert!(warned("two or more figures") && warned("does not add them up"), "{listed}");
}

#[test]
fn a_table_that_may_be_in_pieces_is_warned_of() {
    // Two sets of rows to the same columns, the second far below and with no headings.
    let mut texts = vec![(50, 760, "Unit"), (200, 760, "Rent")];
    texts.extend(
        [("Shop", "5,000"), ("Store", "2,000"), ("Yard", "1,000")].iter().zip([744, 728, 712]).flat_map(|((a, b), y)| [(50, y, *a), (200, y, *b)]),
    );
    texts.extend(
        [
            (0, "The units below are let on the terms of the whole,"),
            (1, "and are held over from year to year until all of the"),
            (2, "works to the roof and the yard are done and paid for."),
        ]
        .map(|(i, t)| (50, 600 - 12 * i, t)),
    );
    texts.extend(
        [("Kiosk", "900"), ("Flat", "8,500"), ("Depot", "7,250")].iter().zip([450, 434, 418]).flat_map(|((a, b), y)| [(50, y, *a), (200, y, *b)]),
    );
    let (mut a, _) = opened_page("pieces", &texts);
    let listed = call(&mut a, "doc_tables", json!({ "doc": 2 }));
    assert_eq!(listed["tables"].as_array().unwrap().len(), 2, "{listed}");
    assert!(listed["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("may be the rest of the one before it")), "{listed}");
}

#[test]
fn words_left_out_and_headings_said_again_are_warned_of() {
    let sheet = |rows: &[(&'static str, &'static str)]| -> Vec<(i32, i32, &'static str)> {
        let at = (0..).map(|i| 760 - 16 * i);
        at.zip(rows).flat_map(|(y, (a, b))| [(50, y, *a), (200, y, *b)]).filter(|(_, _, t)| !t.is_empty()).collect()
    };
    let warned = |name: &str, texts: &[(i32, i32, &str)], what: &str| {
        let (mut a, _) = opened_page(name, texts);
        let listed = call(&mut a, "doc_tables", json!({ "doc": 2 }));
        assert!(listed["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains(what)), "{listed}");
        listed
    };
    let again = [("Unit name", "Rent pa"), ("Shop", "5,000"), ("Store", "2,000"), ("Unit name", "Rent pa"), ("Yard", "1,000"), ("Kiosk", "900")];
    // Two tables in one box.
    let (mut a, _) = opened_page("again", &sheet(&again));
    let boxed = json!([{ "page": 1, "rect": [40, 0, 400, 400] }]);
    let listed = call(&mut a, "doc_tables", json!({ "doc": 2, "boxes": boxed }));
    assert!(listed["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("has a table that may be two")), "{listed}");
    let cut = [
        ("Unit name", "Rent pa"),
        ("Partnership", ""),
        ("incorporating", ""),
        ("Kitchens and", ""),
        ("Bathrooms of", ""),
        ("Northern", ""),
        ("Shop", "5,000"),
        ("Store", "2,000"),
        ("Yard", "1,000"),
    ];
    let listed = warned("cut", &sheet(&cut), "left out of it");
    assert_eq!(listed["tables"][0]["word_lines_left_out"], 1, "{listed}");
}

#[test]
fn one_table_is_written_as_csv() {
    let (mut a, dir) = opened("csv");
    call(&mut a, "doc_export_tables", json!({ "doc": 1, "path": "plan.csv" }));
    let text = std::fs::read_to_string(dir.join("plan.csv")).unwrap();
    let rows: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!((rows.len(), rows[2], rows[3]), (6, "Piling,002,340500.5", "Credit,003,-3400"));
}
