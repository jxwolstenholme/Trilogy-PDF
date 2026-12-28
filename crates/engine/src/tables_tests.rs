//! Finding tables in whole documents, and the Excel files made of them.

use std::fmt::Write as _;
use std::sync::Arc;

use craft_xlsx as x;
use pdfcraft_testkit::Pdf;

use crate::Session;
use crate::export::ExportSource;
use crate::tables::{Area, Dates, Found, Note, find, joined, workbook, workbook_with};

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
            let again = find(&source, &[], &[Area { page: t.page, rect: t.rect, parts: None }], |_| true).unwrap();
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
    let empty = find(&source, &[], &[Area { page: 2, rect: [10.0, 600.0, 90.0, 700.0], parts: None }], |_| true).unwrap();
    assert_eq!((empty.tables.len(), empty.notes), (0, vec![(2, Note::NoText)]));
}

#[test]
fn bad_requests_and_stopping_are_errors() {
    let source = pdf(&[(A4, rents(700.0, true))]);
    assert!(find(&source, &[1], &[], |_| true).is_err());
    for rect in [[f64::NAN, 0.0, 1.0, 1.0], [0.0, 0.0, f64::INFINITY, 1.0], [5.0, 0.0, 1.0, 1.0], [0.0; 4]] {
        assert!(find(&source, &[], &[Area { page: 0, rect, parts: None }], |_| true).is_err(), "{rect:?}");
    }
    assert!(find(&source, &[0], &[], |_| false).is_err());
}

/// Lines of `[left x, text]` pieces, the first at `top`.
fn lines(top: f64, rows: &[&[(f64, &str)]]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        for (x, t) in *row {
            say(&mut out, *x, top - 16.0 * i as f64, t);
        }
    }
    out
}

fn area(page: usize, rect: [f64; 4]) -> Area {
    Area { page, rect, parts: None }
}

#[test]
fn a_box_takes_the_place_of_the_tables_it_overlaps_and_no_others() {
    let source = pdf(&[(A4, rents(700.0, true) + &rents(400.0, true)), (A4, rents(700.0, true))]);
    let before = all(&source);
    assert_eq!(before.tables.len(), 3);
    // The first two columns of the lower table on the first page.
    let r = before.tables[1].rect;
    let boxed = area(0, [r[0] - 5.0, r[1] - 5.0, r[0] + 170.0, r[3] + 5.0]);
    let found = find(&source, &[0, 1], std::slice::from_ref(&boxed), |_| true).unwrap();
    assert_eq!(found.tables.len(), 3);
    assert_eq!((&found.tables[0], &found.tables[2]), (&before.tables[0], &before.tables[2]));
    assert_eq!((found.tables[1].rows[0].len(), found.areas[0].table), (2, Some(1)));
    assert!(found.areas[0].words.iter().any(|(_, w)| w == "Shop"));
    // On a page that is not looked on, the box alone.
    assert_eq!(find(&source, &[1], &[boxed], |_| true).unwrap().tables.len(), 2);
}

#[test]
fn a_box_has_its_columns_where_the_person_parts_them() {
    for turned in ["", "/Rotate 90", "/Rotate 180", "/Rotate 270"] {
        let source = pdf(&[(&format!("{A4} {turned}"), rents(700.0, false))]);
        let first = all(&source).tables.remove(0);
        assert_eq!(first.parts.len(), 3, "{turned}");
        let parted = |parts: &[f64]| {
            let a = Area { page: 0, rect: first.rect, parts: Some(parts.to_vec()) };
            find(&source, &[], &[a], |_| true).unwrap()
        };
        assert!(is_rents(&parted(&first.parts).tables[0].rows), "{turned}");
        let two = parted(&first.parts[..1]);
        assert_eq!(two.tables[0].rows[0], ["Unit", "Code Rent Share"], "{turned}");
    }
}

#[test]
fn what_could_not_be_told_apart_or_was_left_out_is_said() {
    // Pairs of figures one space apart, a figure with a raised mark, and a line near the table.
    let mut content = lines(700.0, &[&[(50.0, "Item"), (200.0, "Low"), (300.0, "High")], &[(50.0, "Fees"), (200.0, "1,250"), (300.0, "3,400")]]);
    content += &lines(668.0, &[&[(50.0, "Works"), (200.0, "2,250"), (300.0, "5,400")], &[(50.0, "Total"), (200.0, "3,500"), (300.0, "8,800")]]);
    content += "BT /F 5 Tf 325.3 673 Td (1) Tj ET\n";
    content += &lines(605.0, &[&[(75.0, "Allow"), (260.0, "9,999"), (420.0, "for fees")]]);
    let source = pdf(&[(A4, content)]);
    let found = all(&source);
    assert_eq!(found.tables.len(), 1, "{:#?}", found.tables);
    assert_eq!(found.notes, [(0, Note::LeftOut), (0, Note::Marked)], "{:#?}", found.tables);
    let whole = Area { page: 0, rect: [0.0, 0.0, 595.0, 842.0], parts: Some(vec![150.0]) };
    assert!(find(&source, &[], &[whole], |_| true).unwrap().notes.contains(&(0, Note::Crowded)));
}

#[test]
fn a_total_alone_on_the_next_page_is_part_of_the_table() {
    let rows: [&[(f64, &str)]; 3] =
        [&[(50.0, "Unit"), (200.0, "Rent")], &[(50.0, "Shop"), (200.0, "\u{a3}5,000")], &[(50.0, "Store"), (200.0, "\u{a3}2,000")]];
    let total = |x: f64| lines(700.0, &[&[(x, "Total"), (x + 150.0, "\u{a3}7,000")]]);
    let found = all(&pdf(&[(A4, lines(700.0, &rows)), (A4, total(50.0))]));
    let j = joined(&found.tables, true);
    assert_eq!((j.len(), j[0].rows.len(), found.notes.len()), (1, 4, 0), "{found:#?}");
    // One that does not line up is said to be left out.
    let found = all(&pdf(&[(A4, lines(700.0, &rows)), (A4, total(270.0))]));
    assert!(found.notes.contains(&(0, Note::LeftOut)), "{found:#?}");
}

#[test]
fn a_column_that_ran_on_to_the_next_page_is_said() {
    let table = lines(700.0, &[&[(50.0, "Unit"), (200.0, "Rent")], &[(50.0, "Shop"), (200.0, "5,000")], &[(50.0, "Store"), (200.0, "2,000")]]);
    let column = lines(700.0, &[&[(50.0, "WAULT")], &[(50.0, "4")], &[(50.0, "2")], &[(50.0, "5")]]);
    assert_eq!(all(&pdf(&[(A4, table), (A4, column.clone())])).notes, [(1, Note::ColumnAlone)]);
    assert_eq!(all(&pdf(&[(A4, column)])).notes, [(0, Note::NoTable)], "with no table before it");
}

#[test]
fn words_joined_to_a_row_over_the_page_are_said_when_unsure() {
    let page = |rows: &[&[(f64, &str)]]| (A4, lines(700.0, rows));
    let notes = |rest: &str| {
        let one = page(&[
            &[(50.0, "Unit"), (120.0, "Tenant"), (300.0, "Rent")],
            &[(50.0, "Shop"), (120.0, "Costa"), (300.0, "5,000")],
            &[(50.0, "Store"), (120.0, "Orion"), (300.0, "2,000")],
        ]);
        let two =
            page(&[&[(120.0, rest)], &[(50.0, "Flat"), (120.0, "Boots"), (300.0, "3,000")], &[(50.0, "Yard"), (120.0, "Greggs"), (300.0, "4,000")]]);
        all(&pdf(&[one, two])).notes
    };
    assert_eq!(notes("Vacant"), [(1, Note::InPieces)]);
    assert_eq!(notes("and Partners"), []);
}

#[test]
fn headings_again_and_words_left_out_are_said() {
    let row = |a: &'static str, b: &'static str, c: &'static str| [(50.0, a), (150.0, b), (300.0, c)];
    let notes = |rows: &[[(f64, &'static str); 3]]| {
        let rows: Vec<Vec<(f64, &str)>> = rows.iter().map(|r| r.iter().filter(|(_, t)| !t.is_empty()).copied().collect()).collect();
        all(&pdf(&[(A4, lines(700.0, &rows.iter().map(Vec::as_slice).collect::<Vec<_>>()))])).notes
    };
    let (shop, store) = (row("Shop", "Costa", "5,000"), row("Store", "Orion", "2,000"));
    let (yard, flat) = (row("Yard", "Greggs", "4,000"), row("Flat", "Boots", "3,000"));
    let headings = row("Unit", "Tenant", "Rent");
    assert_eq!(notes(&[headings, shop, store, row("Unit", "Tenant", "Rents"), yard, flat]), [(0, Note::HeadingsAgain)]);
    assert_eq!(notes(&[headings, shop, store, headings, yard, flat]), [], "each is a table");
    // The rest of a name from the page before, between the headings and the rows.
    let rest = ["Partnership", "incorporating", "Kitchens and", "Bathrooms of", "Northern"].map(|t| row(t, "", ""));
    let mut cut = vec![headings];
    cut.extend(rest);
    cut.extend([shop, store, yard, flat]);
    assert_eq!(notes(&cut), [(0, Note::WordsLeftOut)]);
}

#[test]
fn a_joined_table_that_may_be_two_is_said() {
    let page = |rows: &[[&'static str; 2]], under: &str| {
        let rows: Vec<[(f64, &str); 2]> = rows.iter().map(|[a, b]| [(50.0, *a), (200.0, *b)]).collect();
        let mut content = lines(700.0, &rows.iter().map(<[_; 2]>::as_slice).collect::<Vec<_>>());
        content += &lines(700.0 - 16.0 * (rows.len() + 1) as f64, &[&[(50.0, under)]]);
        (A4, content)
    };
    let (headings, shop, store) = (["Unit", "Rent"], ["Shop", "5,000"], ["Store", "2,000"]);
    let notes = |end: &[[&'static str; 2]], under: &str| {
        let found = all(&pdf(&[page(&[&[headings, shop, store], end].concat(), under), page(&[headings, store, shop], "")]));
        assert_eq!(joined(&found.tables, true).len(), 1, "{found:#?}");
        found.notes
    };
    assert_eq!(notes(&[], ""), []);
    assert_eq!(notes(&[["Total", "7,000"]], ""), [(1, Note::HeadingsAgain)]);
    assert_eq!(notes(&[["Carried forward", "7,000"]], ""), []);
    assert_eq!(notes(&[], "Building B"), [(1, Note::HeadingsAgain)]);
}

#[test]
fn a_damaged_page_is_not_called_a_scan() {
    let whole = pdf(&[(A4, rents(700.0, true)), (A4, "0 0 200 200 re f".into())]);
    // The first page's content is not in the file any more.
    let mut bytes = whole.bytes.to_vec();
    let at = bytes.windows(7).position(|w| w == b"5 0 obj").unwrap();
    bytes[at..at + 7].copy_from_slice(b"9 9 obx");
    let mut s = Session::new();
    let id = s.open_new("Schedule.pdf", Arc::new(bytes)).unwrap();
    assert_eq!(all(&s.get(id).unwrap().export_source()).notes, [(0, Note::Damaged), (1, Note::NoText)]);
}

#[test]
fn a_page_whose_content_is_garbled_is_said_to_be_damaged() {
    let content = pdfcraft_cos::Stream::flate(pdfcraft_cos::Dict::new(), rents(700.0, true).as_bytes()).raw.to_vec();
    let notes = |bad: &[u8]| {
        let pdf = Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [4 0 R] /Count 1 >>")
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
            .obj(format!("<< /Type /Page /Parent 2 0 R {A4} /Contents 5 0 R /Resources << /Font << /F 3 0 R >> >> >>"))
            .stream("/Filter /FlateDecode", bad);
        let mut s = Session::new();
        let id = s.open_new("Schedule.pdf", Arc::new(pdf.build())).unwrap();
        all(&s.get(id).unwrap().export_source()).notes
    };
    let garbled: Vec<u8> = content.iter().map(|b| !*b).collect();
    assert_eq!(notes(&content), [], "whole");
    assert_eq!(notes(&garbled), [(0, Note::Damaged)], "none of it can be read");
    let half = content.get(..content.len() * 2 / 3).unwrap_or_default();
    assert!(notes(half).contains(&(0, Note::Damaged)), "its end is missing: rows may be");
}

#[test]
fn dates_reach_the_workbook_as_dates_when_asked() {
    let rows: [&[(f64, &str)]; 3] =
        [&[(50.0, "Expiry"), (200.0, "Rent")], &[(50.0, "25/12/2026"), (200.0, "5,000")], &[(50.0, "24/06/2031"), (200.0, "2,000")]];
    let j = joined(&all(&pdf(&[(A4, lines(700.0, &rows))])).tables, true);
    let first = |bytes: &[u8]| {
        let doc = x::Document::read(bytes, &x::Limits::default()).unwrap();
        doc.worksheets[0].as_ref().unwrap().rows[1].cells[0].value.resolve(&doc.shared_strings, false)
    };
    assert_eq!(first(&workbook(&j).unwrap()), x::Value::text("25/12/2026"));
    assert_eq!(first(&workbook_with(&j, Dates::DayFirst).unwrap()), x::Value::Number(46_381.0));
}
