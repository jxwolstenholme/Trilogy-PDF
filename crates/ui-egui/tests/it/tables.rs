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
        Shell::open_with(bytes, "/out/rents.xlsx", crate::support::RecordingClipboard::default())
    }

    fn open_with(bytes: Vec<u8>, save_to: &str, clipboard: crate::support::RecordingClipboard) -> Shell {
        let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![save_to.into()])]));
        let jobs = Arc::new(ManualJobs::new());
        let host = crate::support::host_with(jobs.clone(), files.clone());
        let given = bytes.clone();
        let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            let mut app = PdfCraftApp::with_host(host, crate::support::services(clipboard));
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

    /// Drags from one point of page 1 to another, in points from its top left.
    fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        let r = self.h.state().views[0].page_screen_rect(0).expect("page on screen");
        let [from, to] = [from, to].map(|[x, y]| egui::pos2(r.left() + x / 600.0 * r.width(), r.top() + y / 800.0 * r.height()));
        self.h.hover_at(from);
        self.h.run_steps(1);
        self.h.drag_at(from);
        self.h.run_steps(1);
        self.h.hover_at(to);
        self.h.run_steps(1);
        self.h.drop_at(to);
        self.settle();
    }

    /// Clicks the first or last button called `label`: the panel's or the one on the page.
    fn click_one(&mut self, label: &str, last: bool) {
        let mut all: Vec<_> = self.h.get_all_by_role_and_label(Role::Button, label).collect();
        all.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        assert_eq!(all.len(), 2, "{label} is in the panel and under the box");
        if last { all.last() } else { all.first() }.expect("a button").click();
        self.settle();
    }

    /// The workbook the engine makes of the tables on `pages`, those at `keep` alone.
    fn expected(&self, pages: &[usize], areas: &[tables::Area], keep: &[usize]) -> Vec<u8> {
        self.expected_with(pages, areas, keep, tables::Dates::Text)
    }

    fn expected_with(&self, pages: &[usize], areas: &[tables::Area], keep: &[usize], dates: tables::Dates) -> Vec<u8> {
        let mut s = Session::new();
        let id = s.open_new("rents.pdf", Arc::new(self.bytes.clone())).unwrap();
        let found = tables::find(&s.get(id).unwrap().export_source(), pages, areas, |_| true).unwrap();
        let kept: Vec<_> = tables::joined(&found.tables, true).into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, t)| t).collect();
        assert_eq!(kept.len(), keep.len());
        tables::workbook_with(&kept, dates).unwrap()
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
    // The first two columns of the first three rows.
    s.drag([40.0, 92.0], [300.0, 155.0]);
    s.h.get_by_role_and_label(Role::Dialog, "Export to Excel");
    assert!(s.has("Box 1 on page 1") && s.has("Page 1 · 3 rows, 2 columns"));
    s.click("Export…");
    let written = s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook");
    let area = tables::Area { page: 0, rect: [40.0, 92.0, 300.0, 155.0], parts: None };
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

#[test]
fn a_box_leaves_the_other_tables_and_their_ticks() {
    let mut s = Shell::open(schedule(&[RENTS, COSTS, RENTS]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    s.h.get_all_by_role(Role::CheckBox).find(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Page 2 "))).expect("a tick box").click();
    s.settle();
    s.click("Take this whole page as one table");
    assert!(s.has("Page 2 · 3 rows, 3 columns") && s.has("Page 3 · 4 rows, 3 columns"), "the others are still listed");
    s.click("Export…");
    let written = s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook");
    let area = tables::Area { page: 0, rect: [0.0, 0.0, 600.0, 800.0], parts: None };
    assert_eq!(written, s.expected(&[0, 1, 2], &[area], &[0, 2]), "page 2 is still unticked");
}

#[test]
fn the_lines_between_columns_are_moved_added_and_removed() {
    let mut s = Shell::open(schedule(&[RENTS]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    s.click("Correct the columns of this table");
    assert!(s.has("Box 1 on page 1") && s.has("Page 1 · 4 rows, 3 columns"));
    if let Ok(dir) = std::env::var("PDFCRAFT_SHOTS") {
        s.h.render().unwrap().save(Path::new(&dir).join("tables-columns.png")).unwrap();
    }
    let place = |s: &Shell, label: &str| s.h.get_by_role_and_label(Role::Slider, label).accesskit_node().numeric_value().expect("a place");
    let before = place(&s, "Column line 1 of box 1");
    let focused = |s: &Shell| s.h.get_by_label("Column line 1 of box 1").is_focused();
    for _ in 0..40 {
        if !focused(&s) {
            s.h.key_press(egui::Key::Tab);
            s.h.run_steps(2);
        }
    }
    assert!(focused(&s), "Tab reaches the line");
    // One press after another, each waiting for its search: the line keeps the focus by itself.
    let mut after = before;
    for _ in 0..4 {
        s.h.key_press(egui::Key::ArrowRight);
        s.settle();
        let now = place(&s, "Column line 1 of box 1");
        assert!(now > after && focused(&s), "{after} to {now}, focus {}", focused(&s));
        after = now;
    }
    // By the pointer.
    let line = s.h.get_by_label("Column line 1 of box 1").rect().center();
    s.h.drag_at(line);
    s.h.run_steps(1);
    s.h.hover_at(line - egui::vec2(30.0, 0.0));
    s.h.run_steps(1);
    s.h.drop_at(line - egui::vec2(30.0, 0.0));
    s.settle();
    let dropped = place(&s, "Column line 1 of box 1");
    assert!(dropped < before && focused(&s), "a line dropped has the focus");
    for _ in 0..2 {
        s.h.key_press(egui::Key::ArrowLeft);
        s.settle();
    }
    assert!(place(&s, "Column line 1 of box 1") < dropped - 1.5, "each press moves it");
    s.h.key_press(egui::Key::Delete);
    s.settle();
    assert!(s.has("Page 1 · 4 rows, 2 columns") && s.has("Shop 007"), "the first two columns share a cell");
    assert!(s.h.query_by_label("Column line 2 of box 1").is_none());
    s.click("Add a column line to box 1");
    assert!(s.has("Page 1 · 4 rows, 3 columns"));
    s.click("Find the columns of box 1 again");
    assert!((place(&s, "Column line 1 of box 1") - before).abs() < 0.01);
}

#[test]
fn the_preview_reaches_the_total() {
    let names: Vec<String> = (1..=30).map(|n| format!("Suite {n:02}")).collect();
    let mut rows: Vec<[&str; 3]> = vec![["Unit", "Ref", "Rent"]];
    rows.extend(names.iter().map(|n| [n.as_str(), "A", "£1,250"]));
    rows.push(["Total", "", "£37,500"]);
    let mut s = Shell::open(schedule(&[&rows]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(!s.has("£37,500"), "the total is below the rows in view");
    let over = s.h.get_all_by_label_contains("Suite 05").last().expect("a row").rect().center();
    s.h.hover_at(over);
    s.h.run_steps(1);
    for _ in 0..20 {
        let (unit, delta) = (egui::MouseWheelUnit::Point, egui::vec2(0.0, -200.0));
        s.h.event(egui::Event::MouseWheel {
            unit,
            delta,
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        s.h.run_steps(1);
    }
    s.settle();
    assert!(s.has("£37,500"));
}

#[test]
fn dates_are_written_as_dates_when_asked() {
    let rows: &[[&str; 3]] = &[["Unit", "Expiry", "Rent"], ["Shop", "25/12/2026", "£31,250"], ["Store", "1/3/27", "£9,500"]];
    let mut s = Shell::open(schedule(&[rows]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("2 dates stay as text"));
    s.click("UK dates (day/month/year)");
    assert!(s.has("1 date can't be read for sure"));
    s.click("Export…");
    let written = s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook");
    assert_eq!(written, s.expected_with(&[0], &[], &[0], tables::Dates::DayFirst));
}

#[test]
fn figures_left_out_of_a_table_are_said() {
    let rows: &[[&str; 3]] =
        &[["Unit", "Ref", "Rent"], ["Shop", "A", "£31,250"], ["Store", "B", "£9,500"], ["", "", ""], ["   Allow", "          £9,999", "for repairs"]];
    let mut s = Shell::open(schedule(&[rows]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("Lines with figures close to a table were left out on these pages: 1"));
}

#[test]
fn words_left_out_and_headings_said_again_are_said() {
    let said = |rows: &'static [[&'static str; 3]], what: &str| {
        let mut s = Shell::open(schedule(&[rows]));
        assert!(s.h.execute("export.xlsx"));
        s.settle();
        assert!(s.has(what), "{what}");
    };
    said(
        &[
            ["Unit", "Tenant", "Rent"],
            ["Partnership", "", ""],
            ["incorporating", "", ""],
            ["Kitchens and", "", ""],
            ["Bathrooms of", "", ""],
            ["Northern", "", ""],
            ["Shop", "Costa", "£31,250"],
            ["Store", "Orion", "£9,500"],
            ["Yard", "Greggs", "£1,200"],
        ],
        "Words close to a table were left out on these pages: 1",
    );
    said(
        &[
            ["Unit", "Tenant", "Rent"],
            ["Shop", "Costa", "£31,250"],
            ["Store", "Orion", "£9,500"],
            ["Unit", "Tenant", "Rents"],
            ["Yard", "Greggs", "£1,200"],
            ["Kiosk", "Boots", "£900"],
        ],
        "a table may be two: 1",
    );
}

#[test]
fn a_table_joined_after_a_total_is_said_to_be_maybe_two() {
    let one: &[[&str; 3]] = &[["Unit", "Tenant", "Rent"], ["Shop", "Costa", "£31,250"], ["Store", "Orion", "£9,500"], ["Total", "", "£40,750"]];
    let two: &[[&str; 3]] = &[["Unit", "Tenant", "Rent"], ["Yard", "Greggs", "£1,200"], ["Kiosk", "Boots", "£900"], ["Total", "", "£2,100"]];
    let mut s = Shell::open(schedule(&[one, two]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("a table may be two: 2"));
}

#[test]
fn a_row_joined_over_the_page_without_being_sure_is_said() {
    let one: &[[&str; 3]] = &[["Unit", "Tenant", "Rent"], ["Shop", "Costa", "£31,250"], ["Store", "Orion", "£9,500"]];
    let two: &[[&str; 3]] = &[["", "Vacant", ""], ["Yard", "Greggs", "£1,200"], ["Kiosk", "Boots", "£900"]];
    let mut s = Shell::open(schedule(&[one, two]));
    assert!(s.h.execute("export.xlsx"));
    s.settle();
    assert!(s.has("On these pages a table may be the rest of the one before it"));
}

#[test]
fn a_table_dragged_over_with_the_tool_is_copied_and_saved() {
    let clipboard = crate::support::RecordingClipboard::default();
    let mut s = Shell::open_with(schedule(&[RENTS]), "/out/rents.csv", clipboard.clone());
    s.click("Extract tables");
    assert!(s.has("Drag a box over a table on the page"));
    s.drag([40.0, 92.0], [450.0, 180.0]);
    assert!(s.has("Page 1 · 4 rows, 3 columns") && s.has("£31,250"), "the table shows at once");
    assert!(!crate::support::dialog_open(&s.h), "with no window in the way");
    if let Ok(dir) = std::env::var("PDFCRAFT_SHOTS") {
        s.h.render().unwrap().save(Path::new(&dir).join("tables-tool.png")).unwrap();
    }
    s.click_one("Copy table", true);
    assert_eq!(clipboard.copied().as_deref(), Some("Unit\tRef\tRent\r\nShop\t007\t£31,250\r\nStore\t012\t£9,500\r\nYard\t013\t£1,200"));
    s.click_one("Save as CSV…", false);
    let written = String::from_utf8(s.files.file(Path::new("/out/rents.csv")).expect("a file")).unwrap();
    assert_eq!(written.trim_start_matches('\u{feff}').lines().nth(1), Some("Shop,007,31250"));
    // The tool stays up: the next box takes the place of the first, and Ctrl+C copies it.
    s.drag([40.0, 92.0], [300.0, 155.0]);
    assert!(s.has("Page 1 · 3 rows, 2 columns") && !s.has("4 rows"));
    s.h.event(egui::Event::Copy);
    s.settle();
    assert_eq!(clipboard.copied().as_deref(), Some("Unit\tRef\r\nShop\t007\r\nStore\t012"));
}

#[test]
fn the_tool_saves_the_box_as_a_workbook_and_goes_with_its_panel() {
    let mut s = Shell::open(schedule(&[RENTS]));
    assert!(s.h.execute("tables.copy"), "with no box yet it says what to do");
    s.settle();
    assert!(s.has("Drag a box over a table first"));
    s.drag([40.0, 92.0], [450.0, 180.0]);
    s.click_one("Save as Excel…", true);
    let area = tables::Area { page: 0, rect: [40.0, 92.0, 450.0, 180.0], parts: None };
    assert_eq!(s.files.file(Path::new("/out/rents.xlsx")).expect("a workbook"), s.expected(&[], &[area], &[0]));
    s.h.state_mut().left = pdfcraft_ui_egui::LeftPanel::AllTools;
    s.settle();
    assert!(s.h.state().quick_tool == pdfcraft_ui_egui::QuickTool::Select && !s.has("Copy table"), "a drag selects text again");
}
