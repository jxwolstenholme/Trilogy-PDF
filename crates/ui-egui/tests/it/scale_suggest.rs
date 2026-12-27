//! Suggest scales in the real shell: what is listed and ticked, and that only confirming sets anything.

use std::time::{Duration, Instant};

use crate::support::AppHarness as _;
use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_ui_egui::PdfCraftApp;

/// A3 pages, each with one of `texts` near the bottom right corner; an empty one has no text.
fn sheets(texts: &[&str]) -> Vec<u8> {
    let kids: Vec<String> = (0..texts.len()).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    let mut pdf = pdfcraft_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!(
            "<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 1190.55 841.89] /Resources << /Font << /F1 3 0 R >> >> >>",
            kids.join(" "),
            texts.len()
        ))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    for (i, text) in texts.iter().enumerate() {
        let content = if text.is_empty() { String::new() } else { format!("BT /F1 10 Tf 850 60 Td ({text}) Tj ET") };
        pdf = pdf.obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>", 5 + i * 2)).stream("", &content);
    }
    pdf.build()
}

fn harness(bytes: Vec<u8>) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "set.pdf", None, bytes.clone()).unwrap();
        app
    });
    h.run_steps(4);
    h
}

/// Opens the dialog and waits for its list, which comes when all the pages are read.
fn open(h: &mut Harness<'static, PdfCraftApp>) {
    assert!(h.execute("measure.suggest_scales"));
    let until = Instant::now() + Duration::from_secs(60);
    while h.query_all_by_label("What the sheet says").count() == 0 {
        assert!(Instant::now() < until, "the pages were not read");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    h.run_steps(3);
}

fn tick(page: usize) -> String {
    format!("Set the scale of Page {page}")
}

fn ticked(h: &Harness<'static, PdfCraftApp>, page: usize) -> bool {
    h.get_by_role_and_label(Role::CheckBox, &tick(page)).accesskit_node().toggled() == Some(Toggled::True)
}

/// The scales on each page.
fn set(h: &Harness<'static, PdfCraftApp>) -> Vec<usize> {
    let id = h.state().active_ids().unwrap().1;
    pdfcraft_engine::scale_suggest::scales_set(h.state().session.get(id).unwrap()).iter().map(Vec::len).collect()
}

fn undo(h: &mut Harness<'static, PdfCraftApp>) {
    assert!(h.execute("edit.undo"));
    h.run_steps(3);
}

#[test]
fn ticked_scales_are_set_as_one_step_after_confirming() {
    let mut h = harness(sheets(&["SCALE 1:100 @ A1", "Scale 1:50 @ A3", "Scale NTS", ""]));
    open(&mut h);
    assert!(ticked(&h, 1) && ticked(&h, 2));
    assert_eq!(h.query_all_by_label(&tick(3)).count() + h.query_all_by_label(&tick(4)).count(), 0, "nothing to tick without a suggestion");
    for said in ["1:200", "1:100 @ A1", "NTS", "Recognize text first", "Check one printed dimension"] {
        assert!(h.query_all_by_label_contains(said).count() > 0, "{said} is shown");
    }
    assert_eq!(set(&h), [0, 0, 0, 0], "reading sets nothing");
    h.get_by_label("Set 2 scales").click();
    h.run_steps(5);
    assert_eq!(set(&h), [1, 1, 0, 0]);
    assert_eq!(h.query_all_by_label(&tick(2)).count(), 0, "the dialog closed");
    undo(&mut h);
    assert_eq!(set(&h), [0, 0, 0, 0], "one undo takes both off");
}

#[test]
fn a_page_with_a_scale_starts_unticked_and_cancel_changes_nothing() {
    let mut h = harness(sheets(&["Scale 1:100 @ A3", "Scale 1:50 @ A3"]));
    open(&mut h);
    h.get_by_role_and_label(Role::CheckBox, &tick(2)).click();
    h.run_steps(3);
    h.get_by_label("Set 1 scale").click();
    h.run_steps(5);
    assert_eq!(set(&h), [1, 0], "only the page left ticked");

    open(&mut h);
    assert!(!ticked(&h, 1) && ticked(&h, 2));
    h.key_press(egui::Key::Escape);
    h.run_steps(5);
    assert_eq!(h.query_all_by_label(&tick(2)).count(), 0, "the dialog closed");
    assert_eq!(set(&h), [1, 0]);
}

#[test]
fn measurements_change_only_when_that_is_ticked() {
    let mut h = harness(sheets(&["Scale 1:100 @ A3"]));
    let id = h.state().active_ids().unwrap().1;
    let value = |h: &Harness<'static, PdfCraftApp>| h.state().session.get(id).unwrap().measurements().unwrap().measurements[0].reading.value;
    let line = pdfcraft_engine::scale_suggest::scale_edit(h.state().session.get(id).unwrap(), &[(0, 50.0)], false).unwrap();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, line));
    let scale = h.state().session.get(id).unwrap().measurement_scale(0, [100.0, 100.0]).unwrap();
    let new = pdfcraft_engine::measure::NewMeasurement {
        page: 0,
        kind: pdfcraft_engine::measure::Kind::Distance,
        points: vec![[100.0, 100.0], [300.0, 100.0]],
        scale,
        style: Default::default(),
        label: String::new(),
        author: String::new(),
        extras: Default::default(),
    };
    assert!(h.state_mut().apply_edit(&ctx, pdfcraft_engine::Edit::AddMeasurement(new)));
    h.run_steps(3);
    let before = value(&h);

    for (correct, wanted) in [(false, before), (true, before * 2.0)] {
        open(&mut h);
        h.get_by_role_and_label(Role::CheckBox, &tick(1)).click();
        h.run_steps(2);
        if correct {
            h.query_all_by_role_and_label(Role::CheckBox, "Correct existing measurements too").last().unwrap().click();
            h.run_steps(2);
        }
        h.get_by_label("Set 1 scale").click();
        h.run_steps(5);
        assert!((value(&h) - wanted).abs() < 0.01, "{} for {wanted}", value(&h));
        if !correct {
            undo(&mut h);
        }
    }
}

#[test]
fn the_dialog_works_by_keyboard_alone() {
    let mut h = harness(sheets(&["Scale 1:100 @ A3", "Scale 1:50 @ A3", "SCALE 1:100 @ A1", "Scale 1:50 1:20 As shown", ""]));
    open(&mut h);
    // From the pages field to the list, down to the second page and untick it.
    for key in [egui::Key::Tab, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Space] {
        h.key_press(key);
        h.run_steps(2);
    }
    assert_eq!([1, 2, 3].map(|page| ticked(&h, page)).iter().filter(|on| !**on).count(), 1);
    // On to the button that sets the others.
    let on_ok = |h: &Harness<'static, PdfCraftApp>| h.query_by(|n| n.is_focused() && n.label().as_deref() == Some("Set 2 scales")).is_some();
    for _ in 0..8 {
        if !on_ok(&h) {
            h.key_press(egui::Key::Tab);
            h.run_steps(2);
        }
    }
    assert!(on_ok(&h), "Tab reaches the button");
    h.key_press(egui::Key::Enter);
    h.run_steps(5);
    assert_eq!(set(&h).iter().sum::<usize>(), 2);
}
