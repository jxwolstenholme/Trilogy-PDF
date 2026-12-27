//! Area details in the Measure panel and the area schedule window, in the real shell (egui_kittest).

use std::sync::Arc;

use crate::support::AppHarness as _;
use craft::host::{Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::measure::schedule::Schedule;
use pdfcraft_engine::measure::{Extras, Kind, NewMeasurement, Scale};
use pdfcraft_engine::{DocId, Edit, Session, Style};
use pdfcraft_ui_egui::PdfCraftApp;

/// The Measure panel over a page at 0.1 m to the point with areas 10 m deep, as wide in points as `widths` says.
fn harness(files: Arc<ScriptedFiles>, widths: &[f64]) -> (Harness<'static, PdfCraftApp>, DocId) {
    let bytes = Session::new().create_from_text("t", "plan").expect("a page").to_vec();
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::test_app(crate::support::host_with_files(files));
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "plan.pdf", None, bytes).unwrap();
        app
    });
    h.run_steps(4);
    let id = h.state().active_ids().unwrap().1;
    let scale = Scale::new(0.1, "m", 2).unwrap();
    let bbox = [0.0, 0.0, 1000.0, 1000.0];
    let mut edits = vec![Edit::SetMeasurementScale { page: 0, bbox, name: "Plan".into(), scale: scale.clone() }];
    edits.extend(widths.iter().map(|w| {
        Edit::AddMeasurement(NewMeasurement {
            page: 0,
            kind: Kind::Area,
            points: vec![[100.0, 300.0], [100.0 + w, 300.0], [100.0 + w, 400.0], [100.0, 400.0]],
            scale: scale.clone(),
            style: Style::default(),
            label: String::new(),
            author: String::new(),
            extras: Extras::default(),
        })
    }));
    for edit in edits {
        h.state_mut().session.apply(id, edit).unwrap();
    }
    assert!(h.execute("measure.info"));
    h.run_steps(4);
    (h, id)
}

fn schedule(h: &Harness<'static, PdfCraftApp>, id: DocId) -> Schedule {
    h.state().session.get(id).unwrap().area_schedule().unwrap()
}

/// Type `text` in the field called `label`.
fn fill(h: &mut Harness<'static, PdfCraftApp>, role: egui::accesskit::Role, label: &str, text: &str) {
    h.get_by_role_and_label(role, label).focus();
    h.run_steps(2);
    h.get_by_role_and_label(role, label).type_text(text);
    h.run_steps(2);
}

fn click(h: &mut Harness<'static, PdfCraftApp>, at: egui::Pos2, modifiers: egui::Modifiers) {
    h.event_modifiers(egui::Event::PointerMoved(at), modifiers);
    for pressed in [true, false] {
        h.event_modifiers(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers }, modifiers);
        h.run_steps(2);
    }
}

#[test]
fn areas_are_described_in_the_panel_and_exported_from_the_schedule() {
    let xlsx = std::path::PathBuf::from("/out/areas.xlsx");
    let csv = std::path::PathBuf::from("/out/areas.csv");
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![xlsx.clone()]), Picked::Paths(vec![csv.clone()])]));
    let (mut h, id) = harness(files.clone(), &[100.0, 80.0]);
    // Both at once, the first field finished with Enter and the next by leaving it.
    h.state_mut().views[0].session.comments.select_keys(&[(0, 0), (0, 1)]);
    h.run_steps(3);
    fill(&mut h, Role::ComboBox, "Floor", "Ground");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(schedule(&h, id).rows.iter().all(|r| r.floor == "Ground"), "{:?}", schedule(&h, id).rows);
    fill(&mut h, Role::ComboBox, "Use", "Office");
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert!(schedule(&h, id).rows.iter().all(|r| r.usage == "Office"));
    assert!(h.execute("edit.undo"));
    h.run_steps(3);
    assert!(schedule(&h, id).rows.iter().all(|r| r.usage.is_empty() && r.floor == "Ground"), "one step for both areas");
    // What was typed for one area is not lost, or given to the next one, when another is selected.
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(3);
    fill(&mut h, Role::TextInput, "Name", "Whole floor");
    h.state_mut().views[0].session.comments.select_only((0, 1));
    h.run_steps(3);
    let names: Vec<String> = schedule(&h, id).rows.into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["Whole floor", ""]);
    fill(&mut h, Role::ComboBox, "Use", "Plant room");
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(3);
    let uses: Vec<String> = schedule(&h, id).rows.into_iter().map(|r| r.usage).collect();
    assert_eq!(uses, ["", "Plant room"]);

    h.get_by_label("Area schedule…").click_accesskit();
    h.run_steps(4);
    assert!(crate::support::dialog_open(&h));
    h.get_by_label("Export to Excel…").click_accesskit();
    h.run_steps(3);
    assert!(files.file(&xlsx).expect("the workbook was written").starts_with(b"PK"));
    h.get_by_label("Export to CSV…").click_accesskit();
    h.run_steps(3);
    let text = String::from_utf8(files.file(&csv).expect("the CSV was written")).unwrap();
    assert!(text.contains("1,\"Whole floor\",\"Ground\",,,100,1076.391042"), "{text}");
}

#[test]
fn the_basis_is_picked_from_a_list_and_the_schedule_follows_the_file() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    for (area, basis) in [(0, "GIA (gross internal)"), (1, "NIA (net internal)")] {
        h.state_mut().views[0].session.comments.select_only((0, area));
        h.run_steps(3);
        h.get_by_role_and_label(Role::ComboBox, "Basis").click_accesskit();
        h.run_steps(3);
        h.get_by_label(basis).click_accesskit();
        h.run_steps(3);
    }
    assert!((schedule(&h, id).net_to_gross.unwrap() - 0.8).abs() < 1e-9);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("80.0%").count() > 0);
    // An area measured or changed while it is open shows.
    assert!(h.state_mut().session.undo(id).is_ok());
    h.run_steps(4);
    assert_eq!(h.query_all_by_label_contains("80.0%").count(), 0);
    assert!(h.query_all_by_label_contains("No NIA").count() > 0);
}

#[test]
fn rows_picked_in_the_schedule_are_selected_to_edit() {
    let (mut h, _) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0, 60.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    // Clicked on the first area, then with Shift on the heading below the last.
    let first = h.query_all_by_label_contains("1,076.39").next().unwrap().rect().center();
    let below = h.get_by_label_contains("Totals by basis").rect().center();
    click(&mut h, first, egui::Modifiers::NONE);
    click(&mut h, below, egui::Modifiers::SHIFT);
    // The totals are picked too; only the areas are selected.
    h.get_by_label("Edit details of selected").click_accesskit();
    h.run_steps(4);
    assert!(!crate::support::dialog_open(&h));
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 0), (0, 1), (0, 2)]);
    assert!(h.query_all_by_label_contains("3 areas selected").count() > 0);
}

#[test]
fn a_name_being_typed_is_kept_when_another_button_is_clicked() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(3);
    fill(&mut h, Role::TextInput, "Name", "Suite 1");
    let depth = h.state().session.get(id).unwrap().undo_depth();
    // Pressed and let go within one frame, so both changes are asked for at once.
    let at = h.get_by_label("Move selection to this layer").rect().center();
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(5);
    let doc = h.state().session.get(id).unwrap();
    assert_eq!(schedule(&h, id).rows[0].name, "Suite 1");
    assert!(doc.undo_depth() >= depth + 2, "the layer was set too");
}

#[test]
fn a_file_without_areas_says_so_and_offers_no_export() {
    let files = Arc::new(ScriptedFiles::new());
    let (mut h, _) = harness(files.clone(), &[]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("No areas have been measured").count() > 0);
    h.get_by_label("Export to Excel…").click_accesskit();
    h.run_steps(3);
    assert!(files.requests().is_empty());
}
