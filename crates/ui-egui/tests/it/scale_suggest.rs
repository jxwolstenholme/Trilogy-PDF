//! Suggest scales in the real shell: what is listed and ticked, and that only confirming sets anything.

use std::time::{Duration, Instant};

use crate::support::AppHarness as _;
use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_ui_egui::PdfCraftApp;

/// The headings of a title block round the texts of [`sheets`].
const BLOCK: &str = "BT /F1 6 Tf 850 110 Td (Project) Tj 0 -15 Td (Drawing title) Tj 0 -65 Td (Drawn) Tj 60 0 Td (Date) Tj ET";

/// A3 pages, each with one of `texts` in a title block near the bottom right corner; an empty one has no text.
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
        let content = if text.is_empty() { String::new() } else { format!("{BLOCK} BT /F1 10 Tf 850 60 Td ({text}) Tj ET") };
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
fn a_suggested_scale_takes_the_place_of_one_typed_before() {
    let mut h = harness(sheets(&["Scale 1:50 @ A3"]));
    assert!(h.execute("measure.distance"));
    h.run_steps(3);
    let field = |h: &Harness<'static, PdfCraftApp>| h.get_by_role_and_label(Role::TextInput, "Drawing scale").accesskit_node().value();
    h.get_by_role_and_label(Role::TextInput, "Drawing scale").click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "Drawing scale").type_text("1:200");
    h.run_steps(3);
    assert!(h.query_all_by_label_contains("1:200 is not applied yet").count() > 0);
    open(&mut h);
    h.get_by_label("Set 1 scale").click();
    h.run_steps(5);
    assert_eq!(h.query_all_by_label_contains("is not applied yet").count(), 0);
    assert_eq!(field(&h).as_deref(), Some("1:50"));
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
        let warned = h.query_all_by_label_contains("1 of the ticked pages has measurements. They keep their values").count() > 0;
        assert_eq!(warned, !correct);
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

/// What the last notification says.
fn notice(h: &Harness<'static, PdfCraftApp>) -> String {
    crate::support::shown_notice(h).unwrap_or_default()
}

fn set_ticked(h: &mut Harness<'static, PdfCraftApp>, button: &str) {
    h.get_by_label(button).click();
    h.run_steps(5);
}

#[test]
fn a_scale_without_a_paper_size_starts_unticked_and_says_why() {
    let mut h = harness(sheets(&["Scale 1:100", "Scale 1:50 @ A3", "Scale 1:20"]));
    open(&mut h);
    assert!(!ticked(&h, 1) && ticked(&h, 2) && !ticked(&h, 3));
    assert_eq!(h.query_all_by_label_contains("does not say what paper size").count(), 2);
    // It can still be chosen.
    h.get_by_role_and_label(Role::CheckBox, &tick(1)).click();
    h.run_steps(3);
    set_ticked(&mut h, "Set 2 scales");
    assert_eq!(set(&h), [1, 1, 0]);
    assert!(notice(&h).contains("pages 1 and 2"), "{}", notice(&h));
}

#[test]
fn a_scale_over_part_of_a_page_is_listed_as_that() {
    let mut h = harness(sheets(&["Scale 1:100 @ A3"]));
    let id = h.state().active_ids().unwrap().1;
    let part = pdfcraft_engine::scale_suggest::PageRatio {
        page: 0,
        name: "Detail",
        paper: (1.0, pdfcraft_engine::measure::PageUnit::Mm),
        real: (0.02, "m"),
        precision: 2,
        part: Some([50.0, 50.0, 200.0, 200.0]),
    };
    let edit = part.edit(h.state().session.get(id).unwrap()).unwrap();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, edit));
    open(&mut h);
    assert!(!ticked(&h, 1));
    for said in ["1:20 on part of the page", "over the whole page"] {
        assert!(h.query_all_by_label_contains(said).count() > 0, "{said} is shown");
    }
    h.get_by_role_and_label(Role::CheckBox, &tick(1)).click();
    h.run_steps(3);
    set_ticked(&mut h, "Set 1 scale");
    assert!(notice(&h).contains("on page 1."), "{}", notice(&h));
}

#[test]
fn a_document_changed_while_the_list_is_open_is_read_again_before_anything_is_set() {
    let mut h = harness(sheets(&["Scale 1:100 @ A3", "Scale 1:50 @ A3"]));
    open(&mut h);
    let id = h.state().active_ids().unwrap().1;
    // Confirmed in the moment the second page goes.
    h.get_by_label("Set 2 scales").click();
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, pdfcraft_engine::Edit::DeletePages { pages: vec![0] }));
    h.run_steps(2);
    assert_eq!(set(&h), [0], "what was read before the change is not set");
    let until = Instant::now() + Duration::from_secs(60);
    while h.query_all_by_label_contains("1:50 @ A3").count() == 0 {
        assert!(Instant::now() < until, "the pages were not read again");
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    assert_eq!(h.query_all_by_label(&tick(2)).count(), 0, "the page that went is not listed");
    set_ticked(&mut h, "Set 1 scale");
    let doc = h.state().session.get(id).unwrap();
    let scale = doc.measurement_scale(0, [100.0, 100.0]).unwrap();
    assert!((scale.x - 50.0 * 0.0254 / 72.0).abs() < 1e-9, "the second page's own scale: {scale:?}");
}

#[test]
fn a_file_that_does_not_allow_copying_says_what_to_do_instead() {
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(sheets(&["Scale 1:100 @ A3"]))).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        permissions: 0b100100,
        encrypt_metadata: true,
        seed: [5; 32],
    })
    .unwrap();
    let mut h = harness(pdfcraft_cos::write_full(&doc, &Default::default()).unwrap());
    h.execute("measure.suggest_scales");
    h.run_steps(5);
    let said = notice(&h);
    assert!(said.contains("copied") && said.contains("by hand"), "{said}");
}
