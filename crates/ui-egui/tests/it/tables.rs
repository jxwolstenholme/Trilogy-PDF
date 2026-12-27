//! Export to Excel in the real shell (egui_kittest): tables found, previewed, ticked, drawn round and written.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use crate::support::AppHarness as _;
use craft::host::{ManualJobs, Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_engine::Session;
use pdfcraft_engine::tables;
use pdfcraft_ui_egui::PdfCraftApp;

/// A PDF whose pages have these rows, in columns 150 points apart from [50, 100] down, 20 points a row.
fn schedule(pages: &[&[[&str; 3]]]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 4 + 2 * i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 600 800] >>", pages.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
    ];
    for (i, rows) in pages.iter().enumerate() {
        let mut content = String::new();
        for (r, row) in rows.iter().enumerate() {
            for (c, text) in row.iter().enumerate() {
                let text = text.replace('£', "\\243");
                let _ = writeln!(content, "BT /F 10 Tf {} {} Td ({text}) Tj ET", 50 + 150 * c, 690 - 20 * r);
            }
        }
        objects.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F 3 0 R >> >> >>", 5 + 2 * i));
        objects.push(format!("<< /Length {} >> stream\n{content}\nendstream", content.len()));
    }
    let mut out = "%PDF-1.7\n".to_owned();
    for (i, o) in objects.iter().enumerate() {
        let _ = writeln!(out, "{} 0 obj {o} endobj", i + 1);
    }
    out.push_str("trailer << /Root 1 0 R >>\n%%EOF");
    out.into_bytes()
}

const RENTS: &[[&str; 3]] = &[["Unit", "Ref", "Rent"], ["Shop", "007", "£31,250"], ["Store", "012", "£9,500"], ["Yard", "013", "£1,200"]];
const COSTS: &[[&str; 3]] = &[["Item", "Code", "Cost"], ["Piling", "101", "£340,500"], ["Frame", "102", "£1,250,000"]];

struct Shell {
    h: Harness<'static, PdfCraftApp>,
    jobs: Arc<ManualJobs>,
    files: Arc<ScriptedFiles>,
    bytes: Vec<u8>,
}

impl Shell {
    fn open(bytes: Vec<u8>) -> Shell {
        let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec!["/out/rents.xlsx".into()])]));
        let jobs = Arc::new(ManualJobs::new());
        let host = crate::support::host_with(jobs.clone(), files.clone());
        let given = bytes.clone();
        let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            let mut app = crate::support::test_app(host);
            let ctx = egui::Context::default();
            app.set_option(&ctx, "language", "en").unwrap();
            app.open_bytes(&ctx, "rents.pdf", None, given).unwrap();
            app
        });
        h.run_steps(4);
        Shell { h, jobs, files, bytes }
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.h.run_steps(2);
            self.jobs.run_all();
        }
        self.h.run_steps(3);
    }

    fn has(&self, text: &str) -> bool {
        self.h.query_all_by_label_contains(text).count() > 0
    }

    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.settle();
    }

    /// The workbook the engine makes of the tables on `pages`, those at `keep` alone.
    fn expected(&self, pages: &[usize], areas: &[tables::Area], keep: &[usize]) -> Vec<u8> {
        let mut s = Session::new();
        let id = s.open_new("rents.pdf", Arc::new(self.bytes.clone())).unwrap();
        let found = tables::find(&s.get(id).unwrap().export_source(), pages, areas, |_| true).unwrap();
        let kept: Vec<_> = tables::joined(&found.tables, true).into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, t)| t).collect();
        assert_eq!(kept.len(), keep.len());
        tables::workbook(&kept).unwrap()
    }
}

#[test]
fn the_dialog_shows_the_tables_and_writes_those_ticked() {
    let mut s = Shell::open(schedule(&[RENTS, COSTS]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    s.h.get_by_role_and_label(Role::Dialog, "Export to Excel");
    assert!(s.has("Page 1 · 4 rows, 3 columns") && s.has("Page 2 · 3 rows, 3 columns"));
    assert!(s.has("£31,250"), "the preview shows the first table's cells");
    if let Ok(dir) = std::env::var("PDFCRAFT_SHOTS") {
        s.h.render().unwrap().save(Path::new(&dir).join("tables-to-excel.png")).unwrap();
    }
    s.h.get_all_by_role(Role::CheckBox).find(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Page 1 "))).expect("a tick box").click();
    s.settle();
    s.click("Export…");
    let written = s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook");
    assert_eq!(written, s.expected(&[0, 1], &[], &[1]), "the second table alone");
    assert!(s.has("Exported 1 table"));
}

#[test]
fn a_box_drawn_round_part_of_a_table_takes_just_that() {
    let mut s = Shell::open(schedule(&[RENTS]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    s.click("Draw a box round a table");
    assert!(!crate::support::dialog_open(&s.h), "the page is in reach");
    let r = s.h.state().views[0].page_screen_rect(0).expect("page on screen");
    let at = |x: f32, y: f32| egui::pos2(r.left() + x / 600.0 * r.width(), r.top() + y / 800.0 * r.height());
    // The first two columns of the first three rows.
    let (from, to) = (at(40.0, 92.0), at(300.0, 155.0));
    s.h.hover_at(from);
    s.h.run_steps(1);
    s.h.drag_at(from);
    s.h.run_steps(1);
    s.h.hover_at(to);
    s.h.run_steps(1);
    s.h.drop_at(to);
    s.settle();
    s.h.get_by_role_and_label(Role::Dialog, "Export to Excel");
    assert!(s.has("Box 1 on page 1") && s.has("Page 1 · 3 rows, 2 columns"));
    s.click("Export…");
    let written = s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook");
    let area = tables::Area { page: 0, rect: [40.0, 92.0, 300.0, 155.0] };
    assert_eq!(written, s.expected(&[], &[area], &[0]));
}

#[test]
fn a_box_can_be_set_without_the_pointer_tool_and_removed() {
    let mut s = Shell::open(schedule(&[&[["A letter about rent,", "", ""]]]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("No table was found on these pages: 1"));
    let enabled = |s: &Shell| !s.h.get_by_label("Export…").accesskit_node().is_disabled();
    assert!(!enabled(&s), "there is nothing to export");
    s.click("Take this whole page as one table");
    assert!(s.has("Page 1 · 1 row, 1 column") && enabled(&s));
    s.click("Remove box 1");
    assert!(s.has("No table was found on these pages: 1"));
}

#[test]
fn a_scan_points_to_text_recognition() {
    let mut s = Shell::open(schedule(&[&[]]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("recognize their text first"));
}
