//! Finding tables in whole documents, and the Excel files made of them.

use std::fmt::Write as _;
use std::sync::Arc;

use craft_xlsx as x;
use pdfcraft_testkit::Pdf;

use crate::Session;
use crate::export::ExportSource;
use crate::tables::{Area, Found, Note, find, joined, workbook};

/// A PDF with a page for each of `pages`: its dictionary entries and its content.
fn pdf(pages: &[(&str, String)]) -> ExportSource {
    let kids: String = (0..pages.len()).fold(String::new(), |mut s, i| {
        let _ = write!(s, "{} 0 R ", 4 + 2 * i);
        s
    });
    let mut out = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    for (i, (entries, content)) in pages.iter().enumerate() {
        out = out
            .obj(format!("<< /Type /Page /Parent 2 0 R {entries} /Contents {} 0 R /Resources << /Font << /F 3 0 R >> >> >>", 5 + 2 * i))
            .stream("", content);
    }
    let mut s = Session::new();
    let id = s.open_new("Schedule.pdf", Arc::new(out.build())).unwrap();
    s.get(id).unwrap().export_source()
}

const A4: &str = "/MediaBox [0 0 595 842]";

/// `text` at `[x, y]` in user space.
fn say(out: &mut String, x: f64, y: f64, text: &str) {
    let text = text.replace('(', "\\(").replace(')', "\\)").replace('£', "\\243");
    let _ = writeln!(out, "BT /F 10 Tf {x} {y} Td ({text}) Tj ET");
}

const RENTS: [[&str; 4]; 4] =
    [["Unit", "Code", "Rent", "Share"], ["Shop", "007", "£1,250,000", "12.5%"], ["Store", "012", "(3,400)", "7%"], ["=1+1", "100", "-20", "80.5%"]];

/// The rent table with its first line at `top`, ruled or not.
fn rents(top: f64, ruled: bool) -> String {
    let mut out = String::new();
    let xs = [50.0, 150.0, 220.0, 320.0, 400.0];
    for (i, row) in RENTS.iter().enumerate() {
        for (x, t) in xs.iter().zip(row) {
            say(&mut out, x + 5.0, top - 20.0 * i as f64, t);
        }
    }
    if ruled {
        for i in 0..=RENTS.len() {
            let y = top + 14.0 - 20.0 * i as f64;
            let _ = writeln!(out, "{} {y} m {} {y} l S", xs[0], xs[4]);
        }
        for x in xs {
            let _ = writeln!(out, "{x} {} m {x} {} l S", top + 14.0, top + 14.0 - 80.0);
        }
    }
    out
}

fn all(source: &ExportSource) -> Found {
    find(source, &(0..source.pages).collect::<Vec<_>>(), &[], |_| true).unwrap()
}

fn is_rents(rows: &[Vec<String>]) -> bool {
    rows.iter().map(|r| r.iter().map(String::as_str).collect::<Vec<_>>()).eq(RENTS.iter().map(|r| r.to_vec()))
}

#[test]
fn a_table_reads_the_same_however_the_page_is_set_up() {
    for ruled in [true, false] {
        let turned: Vec<(String, String)> = ["", "/Rotate 90", "/Rotate 180", "/Rotate 270", "/CropBox [30 40 500 800]", "/UserUnit 2"]
            .iter()
            .map(|e| (format!("{A4} {e}"), rents(700.0, ruled)))
            .collect();
        let source = pdf(&turned.iter().map(|(e, c)| (e.as_str(), c.clone())).collect::<Vec<_>>());
        let found = all(&source);
        assert_eq!(found.tables.len(), turned.len(), "{:#?}", found.tables);
        for (t, (entries, _)) in found.tables.iter().zip(&turned) {
            assert!(is_rents(&t.rows), "{entries}, ruled {ruled}: {:#?}", t.rows);
            // Where it says the table is, a box drawn there takes the same table.
            let again = find(&source, &[], &[Area { page: t.page, rect: t.rect }], |_| true).unwrap();
            assert!(is_rents(&again.tables[0].rows), "marked, {entries}: {:#?}", again.tables);
        }
        assert_eq!(found.notes, []);
    }
}

#[test]
fn numbers_reach_the_workbook_as_numbers_and_the_rest_as_text() {
    let found = all(&pdf(&[(A4, rents(700.0, true)), (A4, rents(700.0, true))]));
    let bytes = workbook(&joined(&found.tables, true)).unwrap();
    let doc = x::Document::read(&bytes, &x::Limits::default()).unwrap();
    assert_eq!(doc.workbook.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Pages 1-2"]);
    let rows: Vec<Vec<x::Value>> = doc.worksheets[0]
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.cells.iter().map(|c| c.value.resolve(&doc.shared_strings, false)).collect())
        .collect();
    let (t, n) = (|s: &str| x::Value::text(s), x::Value::Number);
    // The second page's heading is not repeated.
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[1], [t("Shop"), t("007"), n(1_250_000.0), n(0.125)]);
    assert_eq!(rows[2], [t("Store"), t("012"), n(-3400.0), n(0.07)]);
    // What looks like a formula is text, and a code column stays codes throughout.
    assert_eq!(rows[3], [t("=1+1"), t("100"), n(-20.0), n(0.805)]);
}

#[test]
fn a_page_without_text_and_one_without_a_table_say_so() {
    let mut letter = String::new();
    say(&mut letter, 50.0, 700.0, "Please find the schedule enclosed with this letter.");
    let source = pdf(&[(A4, "0 0 200 200 re f".into()), (A4, letter), (A4, rents(700.0, false))]);
    let found = all(&source);
    assert_eq!(found.notes, [(0, Note::NoText), (1, Note::NoTable)]);
    assert_eq!(found.tables.iter().map(|t| t.page).collect::<Vec<_>>(), [2]);
    // A box round nothing.
    let empty = find(&source, &[], &[Area { page: 2, rect: [10.0, 600.0, 90.0, 700.0] }], |_| true).unwrap();
    assert_eq!((empty.tables.len(), empty.notes), (0, vec![(2, Note::NoText)]));
}

#[test]
fn bad_requests_and_stopping_are_errors() {
    let source = pdf(&[(A4, rents(700.0, true))]);
    assert!(find(&source, &[1], &[], |_| true).is_err());
    for rect in [[f64::NAN, 0.0, 1.0, 1.0], [0.0, 0.0, f64::INFINITY, 1.0], [5.0, 0.0, 1.0, 1.0], [0.0; 4]] {
        assert!(find(&source, &[], &[Area { page: 0, rect }], |_| true).is_err(), "{rect:?}");
    }
    assert!(find(&source, &[0], &[], |_| false).is_err());
}
