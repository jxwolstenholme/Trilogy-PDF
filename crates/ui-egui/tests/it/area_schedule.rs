//! Area details in the Measure panel and the area schedule panel, in the real shell (egui_kittest).

use std::sync::Arc;

use crate::support::AppHarness as _;
use craft::host::{Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_engine::measure::details::{Basis, Change};
use pdfcraft_engine::measure::schedule::Schedule;
use pdfcraft_engine::measure::{Extras, Kind, NewMeasurement, Scale};
use pdfcraft_engine::{DocId, Edit, Session, Style};
use pdfcraft_ui_egui::PdfCraftApp;

/// The Measure panel over a page at 0.1 m to the point with areas 10 m deep, as wide in points as `widths` says.
fn harness(files: Arc<ScriptedFiles>, widths: &[f64]) -> (Harness<'static, PdfCraftApp>, DocId) {
    sized(egui::vec2(1500.0, 1300.0), files, widths)
}

fn sized(size: egui::Vec2, files: Arc<ScriptedFiles>, widths: &[f64]) -> (Harness<'static, PdfCraftApp>, DocId) {
    let bytes = Session::new().create_from_text("t", "plan").expect("a page").to_vec();
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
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

/// Whether the schedule is on screen, docked or floating.
fn showing(h: &Harness<'static, PdfCraftApp>) -> bool {
    h.query_by_label("Export to Excel…").is_some()
}

/// The panel's node, docked or floating.
fn panel<'h>(h: &'h Harness<'static, PdfCraftApp>) -> egui_kittest::Node<'h> {
    h.get_by_role_and_label(Role::TabPanel, "Area schedule")
}

/// The middle of the lowest text `name` on screen: its row in the schedule.
fn name_at(h: &Harness<'static, PdfCraftApp>, name: &str) -> egui::Pos2 {
    painted(h).into_iter().filter(|(t, _)| t == name).map(|(_, r)| r).max_by(|a, b| a.top().total_cmp(&b.top())).expect("its row").center()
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
    assert!(showing(&h));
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
    // Docked it is as high as the window, so the totals are all in view.
    h.get_by_label("Dock in the sidebar").click();
    h.run_steps(6);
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
    let below = h.get_by_role_and_label(Role::ListItem, "Totals by basis").rect().center();
    click(&mut h, first, egui::Modifiers::NONE);
    click(&mut h, below, egui::Modifiers::SHIFT);
    // The totals are picked too; only the areas are selected.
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

/// Give area `index` of page 1 these details, as an edit from elsewhere.
fn describe(h: &mut Harness<'static, PdfCraftApp>, id: DocId, index: usize, change: Change) {
    h.state_mut().session.apply(id, Edit::SetAreaDetails { items: vec![(0, index)], change }).unwrap();
    h.run_steps(3);
}

fn select(h: &mut Harness<'static, PdfCraftApp>, areas: &[(usize, usize)]) {
    h.state_mut().views[0].session.comments.select_keys(areas);
    h.run_steps(3);
}

/// Whether `text` is painted with no part of it cut off.
fn whole(h: &Harness<'static, PdfCraftApp>, text: &str) -> bool {
    fn at(shape: &egui::Shape, text: &str, clip: egui::Rect) -> bool {
        match shape {
            egui::Shape::Vec(all) => all.iter().any(|s| at(s, text, clip)),
            egui::Shape::Text(t) => t.galley.text() == text && clip.expand(1.0).contains_rect(t.visual_bounding_rect()),
            _ => false,
        }
    }
    let screen = h.ctx.content_rect();
    h.output().shapes.iter().any(|s| at(&s.shape, text, s.clip_rect.intersect(screen)))
}

#[test]
fn figures_stay_in_view_beside_long_names_and_in_a_narrow_window() {
    let long = "Second floor east wing open plan office with breakout space, meeting rooms and a tea point beside the northern escape stair";
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(700.0, 800.0)] {
        let (mut h, id) = sized(size, Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
        describe(&mut h, id, 0, Change { name: Some(long.into()), floor: Some("Second".into()), usage: Some("Office".into()), ..Change::default() });
        assert!(h.execute("measure.schedule"));
        h.run_steps(6);
        for shown in ["100.00", "1,076.39", "sq ft", "Net to gross"] {
            assert!(whole(&h, shown), "{shown} at {size:?}");
        }
        // The name is cut to its column, and there in full under the pointer.
        assert!(!whole(&h, long), "at {size:?}");
        let row = h.query_all_by_label_contains("1,076.39").next().unwrap().rect().center().y;
        let name = h.query_all_by_label_contains("Second floor east").map(|n| n.rect()).find(|r| (r.center().y - row).abs() < 4.0).unwrap();
        h.hover_at(egui::pos2(name.left() + 20.0, row));
        h.run_steps(60);
        assert!(whole(&h, long), "at {size:?}");
    }
}

#[test]
fn a_narrow_schedule_shows_the_figures_and_scrolls_sideways_to_the_rest() {
    let (mut h, _) = sized(egui::vec2(480.0, 900.0), Arc::new(ScriptedFiles::new()), &[100.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(6);
    assert!(whole(&h, "1,076.39"));
    assert!(!whole(&h, "Notes"));
    let row = h.get_by_role_and_label(Role::ListItem, "Totals by basis").rect();
    h.hover_at(egui::pos2(row.left() + 20.0, row.center().y));
    h.run_steps(2);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(-900.0, 0.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(20);
    assert!(whole(&h, "Notes"));
}

#[test]
fn a_refused_change_goes_back_to_what_the_area_has() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    describe(&mut h, id, 0, Change { name: Some("Core".into()), ..Change::default() });
    h.state_mut().session.apply(id, Edit::LockAnnotation { page: 0, index: 0, locked: true }).unwrap();
    select(&mut h, &[(0, 0)]);
    h.get_by_role_and_label(Role::TextInput, "Name").focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Name").type_text("Office");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(5);
    assert_eq!(schedule(&h, id).rows[0].name, "Core");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("Core"));
    // A basis picked from the list too.
    h.get_by_role_and_label(Role::ComboBox, "Basis").click_accesskit();
    h.run_steps(3);
    h.get_by_label("GIA (gross internal)").click_accesskit();
    h.run_steps(5);
    assert_eq!(schedule(&h, id).rows[0].basis, None);
    assert_eq!(h.get_by_role_and_label(Role::ComboBox, "Basis").value().as_deref(), Some("None"));
}

#[test]
fn areas_that_differ_say_so_and_only_what_is_typed_changes() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    describe(&mut h, id, 0, Change { name: Some("North".into()), floor: Some("Ground".into()), ..Change::default() });
    select(&mut h, &[(0, 0), (0, 1)]);
    let name = h.get_by_role_and_label(Role::TextInput, "Name");
    assert!(name.value().is_none_or(|v| v.is_empty()), "not the first area's name");
    assert!(whole(&h, "Several values"));
    fill(&mut h, Role::ComboBox, "Use", "Office");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let s = schedule(&h, id);
    assert_eq!((s.rows[0].name.as_str(), s.rows[1].name.as_str()), ("North", ""));
    assert!(s.rows.iter().all(|r| r.usage == "Office"));
}

#[test]
fn text_typed_before_the_file_changed_is_not_given_to_another_area() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    select(&mut h, &[(0, 0)]);
    fill(&mut h, Role::TextInput, "Name", "Whole floor");
    // The area goes, and the other takes its place in the page's list.
    h.state_mut().session.apply(id, Edit::DeleteAnnotation { page: 0, index: 0 }).unwrap();
    h.state_mut().views[0].session.comments.select_keys(&[]);
    h.run_steps(5);
    assert_eq!(schedule(&h, id).rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), [""]);
}

/// The file `bytes` hold, with comments forbidden.
fn locked(bytes: Arc<Vec<u8>>) -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(bytes).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        permissions: 0b0100,
        encrypt_metadata: true,
        seed: [4; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

#[test]
fn a_file_that_forbids_comments_shows_its_details_without_letting_them_change() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    describe(&mut h, id, 0, Change { name: Some("Core".into()), ..Change::default() });
    let bytes = locked(h.state().session.save_full_bytes(id).unwrap());
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "locked.pdf", None, bytes).unwrap();
    h.run_steps(4);
    let view = h.state().active_ids().unwrap().0;
    h.state_mut().views[view].session.comments.select_keys(&[(0, 0)]);
    h.run_steps(4);
    for (role, label) in [(Role::TextInput, "Name"), (Role::ComboBox, "Floor"), (Role::ComboBox, "Use"), (Role::ComboBox, "Basis")] {
        assert!(h.get_by_role_and_label(role, label).accesskit_node().is_disabled(), "{label}");
    }
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("Core"));
}

#[test]
fn a_save_that_fails_is_not_reported_as_saved() {
    let path = std::path::PathBuf::from("/out/areas.csv");
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![path.clone()])]).failing_writes(&path));
    let (mut h, _) = harness(files.clone(), &[100.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    h.get_by_label("Export to CSV…").click_accesskit();
    h.run_steps(4);
    assert!(files.file(&path).is_none());
    let said = crate::support::shown_notice(&h).expect("it says so");
    assert!(!said.contains("Saved"), "{said}");
}

#[test]
fn the_window_warns_and_follows_the_file_in_front() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    // Another file, whose page has no scale.
    let other = Session::new();
    let bytes = other.create_blank(612.0, 792.0, 1).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "other.pdf", None, bytes.to_vec()).unwrap();
    h.run_steps(4);
    let second = h.state().active_ids().unwrap().1;
    let points = vec![[100.0, 300.0], [200.0, 300.0], [200.0, 400.0], [100.0, 400.0]];
    let new = NewMeasurement {
        page: 0,
        kind: Kind::Area,
        points,
        scale: Scale::default(),
        style: Style::default(),
        label: "Unscaled".into(),
        author: String::new(),
        extras: Extras::default(),
    };
    h.state_mut().session.apply(second, Edit::AddMeasurement(new)).unwrap();
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("1 area has no scale").count() > 0);
    assert_eq!(h.query_all_by_label_contains("1,076.39").count(), 0);
    // The first file comes to the front: its areas show, and none of them is picked.
    let row = h.query_all_by_label_contains("Unscaled").last().unwrap().rect().center();
    click(&mut h, row, egui::Modifiers::NONE);
    assert_eq!(h.state().views[1].session.comments.selection(), [(0, 0)]);
    h.state_mut().active = Some(0);
    h.run_steps(5);
    assert_eq!(h.state().active_ids().unwrap().1, id);
    assert!(h.query_all_by_label_contains("1,076.39").count() > 0);
    assert_eq!(h.query_all_by_label_contains("1 area has no scale").count(), 0);
    assert!(panel(&h).query_by_role_and_label(Role::TextInput, "Name").is_none(), "no row is open for editing");
    // With no file left there is nothing to show.
    h.state_mut().close_tab(1);
    h.state_mut().close_tab(0);
    h.run_steps(5);
    assert!(!h.query_all_by_label("Export to Excel…").any(|_| true));
}

#[test]
fn ctrl_a_picks_every_area() {
    let (mut h, _) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0, 60.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    let first = h.query_all_by_label_contains("1,076.39").next().unwrap().rect().center();
    click(&mut h, first, egui::Modifiers::NONE);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(3);
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 0), (0, 1), (0, 2)]);
}

/// The texts painted, each with the place it takes.
fn painted(h: &Harness<'static, PdfCraftApp>) -> Vec<(String, egui::Rect)> {
    fn of(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| of(s, clip, out)),
            egui::Shape::Text(t) if clip.intersects(t.visual_bounding_rect()) => out.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| of(&s.shape, s.clip_rect, &mut out));
    out
}

#[test]
fn resting_on_a_text_that_fits_shows_nothing_over_the_table() {
    let (mut h, id) = sized(egui::vec2(1440.0, 900.0), Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    describe(&mut h, id, 0, Change { name: Some("Suite A".into()), floor: Some("Ground".into()), ..Change::default() });
    assert!(h.execute("measure.schedule"));
    h.run_steps(6);
    for text in ["1,076.39", "100.00", "Suite A", "Ground"] {
        let times = |h: &Harness<'static, PdfCraftApp>| painted(h).iter().filter(|(t, _)| t == text).count();
        let before = times(&h);
        let row = painted(&h).into_iter().filter(|(t, _)| t == "Suite A").map(|(_, r)| r.center().y).fold(f32::INFINITY, f32::min);
        let at = painted(&h).into_iter().find(|(t, r)| t == text && (r.center().y - row).abs() < 6.0).unwrap().1.center();
        h.hover_at(at);
        h.run_steps(60);
        assert_eq!(times(&h), before, "{text}");
    }
}

#[test]
fn the_whole_of_a_cut_text_shows_beside_the_figures_not_over_them() {
    let long = "Second floor east wing open plan office with breakout space, meeting rooms and a tea point beside the northern escape stair";
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(1000.0, 900.0)] {
        let (mut h, id) = sized(size, Arc::new(ScriptedFiles::new()), &[100.0, 80.0, 60.0, 40.0, 20.0]);
        let named = Change { name: Some(long.into()), floor: Some(long.into()), usage: Some(long.into()), ..Change::default() };
        describe(&mut h, id, 0, named);
        // A scale set since gives every area a note.
        let edit =
            Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, 1000.0, 1000.0], name: "Plan".into(), scale: Scale::new(0.2, "m", 2).unwrap() };
        h.state_mut().session.apply(id, edit).unwrap();
        assert!(h.execute("measure.schedule"));
        h.run_steps(6);
        let first = painted(&h).into_iter().find(|(t, _)| t == "4,305.56").expect("the first area's figure").1;
        let cut: Vec<_> = painted(&h).into_iter().filter(|(t, r)| t.ends_with('…') && (r.center().y - first.center().y).abs() < 6.0).collect();
        assert!(cut.iter().filter(|(t, _)| t.starts_with("Se")).count() == 3, "its name, floor and use are cut at {size:?}: {cut:?}");
        let texts = painted(&h).len();
        for (text, at) in cut {
            h.hover_at(egui::pos2(at.right() - 4.0, at.center().y));
            h.run_steps(60);
            let now = painted(&h);
            assert_eq!(now.len(), texts + 1, "one card and no other at {size:?}");
            let stem = text.trim_end_matches('…').trim_end();
            let full = now.iter().find(|(t, _)| t.starts_with(stem) && !t.ends_with('…')).unwrap_or_else(|| panic!("{text} at {size:?}"));
            assert!(whole(&h, &full.0), "all of it is in view at {size:?}: {full:?}");
            let figure = |t: &str| t.contains('.') && t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ','));
            let covered: Vec<_> = now.iter().filter(|(t, r)| figure(t) && r.intersects(full.1.expand(4.0))).collect();
            assert!(covered.is_empty(), "{covered:?} under {full:?} at {size:?}");
        }
        // Going through the rows with the keyboard puts nothing over them.
        let page = painted(&h).into_iter().find(|(t, r)| t == "1" && (r.center().y - first.center().y).abs() < 6.0).expect("its page").1;
        click(&mut h, page.center(), egui::Modifiers::NONE);
        h.hover_at(egui::pos2(size.x / 2.0, 2.0));
        h.run_steps(60);
        let texts = painted(&h).len();
        h.key_press(egui::Key::ArrowDown);
        h.key_press(egui::Key::ArrowUp);
        h.run_steps(60);
        assert_eq!(painted(&h).len(), texts, "at {size:?}: {:?}", painted(&h));
    }
}

/// Clicks the text in the column of `header` on the row of the figure `figure`.
fn click_cell(h: &mut Harness<'static, PdfCraftApp>, figure: &str, header: &str) {
    let all = painted(h);
    // The Measure panel has labels of the same names, to the left of the table.
    let row = all.iter().filter(|(t, _)| t == figure).map(|(_, r)| r.center().y).next().expect("the row");
    let column = all.iter().filter(|(t, r)| t == header && panel(h).rect().contains(r.center())).map(|(_, r)| r.left()).next().expect("the column");
    click(h, egui::pos2(column + 12.0, row), egui::Modifiers::NONE);
    h.run_steps(2);
}

#[test]
fn an_area_is_named_in_its_row_and_picked_on_the_drawing() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    let names = |h: &Harness<'static, PdfCraftApp>| schedule(h, id).rows.into_iter().map(|r| r.name).collect::<Vec<_>>();
    let typed = |h: &mut Harness<'static, PdfCraftApp>, text: &str, end: egui::Key| {
        h.event(egui::Event::Text(text.into()));
        h.run_steps(2);
        h.key_press(end);
        h.run_steps(4);
    };
    // One click and the name is typed.
    click_cell(&mut h, "861.11", "Name");
    typed(&mut h, "Suite 2", egui::Key::Enter);
    assert_eq!(names(&h), ["", "Suite 2"]);
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 1)]);
    // Enter gave the keyboard back to the rows: F2 goes to the name, and Escape keeps it.
    h.key_press(egui::Key::F2);
    h.run_steps(3);
    typed(&mut h, "Other", egui::Key::Escape);
    assert_eq!(names(&h), ["", "Suite 2"]);
    // A click on another row's name saves what was typed for this one.
    click_cell(&mut h, "861.11", "Name");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("Suite 3".into()));
    h.run_steps(2);
    click_cell(&mut h, "1,076.39", "Name");
    typed(&mut h, "Suite 1", egui::Key::Enter);
    assert_eq!(names(&h), ["Suite 1", "Suite 3"]);
    assert!(h.execute("edit.undo"));
    assert_eq!(names(&h), ["", "Suite 3"]);
}

#[test]
fn floor_use_and_basis_are_edited_in_the_row() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0]);
    assert!(h.execute("measure.schedule"));
    h.state_mut().set_left_open(false);
    h.run_steps(4);
    // A click on the floor goes to the floor, and Tab on to the use.
    click_cell(&mut h, "861.11", "Floor");
    h.event(egui::Event::Text("Ground".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    h.event(egui::Event::Text("Office".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let row = |h: &Harness<'static, PdfCraftApp>, at: usize| {
        let row = schedule(h, id).rows.into_iter().nth(at).unwrap();
        (row.floor, row.usage, row.basis)
    };
    assert_eq!(row(&h, 1), ("Ground".into(), "Office".into(), None));
    h.get_by_role_and_label(Role::ComboBox, "Basis").click();
    h.run_steps(4);
    h.get_by_label("NIA (net internal)").click();
    h.run_steps(4);
    assert_eq!(row(&h, 1), ("Ground".into(), "Office".into(), Some(Basis::Nia)));
    assert_eq!(row(&h, 0), (String::new(), String::new(), None), "the other area is as it was");
}

#[test]
fn details_are_edited_in_the_schedule_for_the_areas_picked_on_the_drawing() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0, 80.0, 60.0]);
    assert!(h.execute("measure.schedule"));
    h.state_mut().set_left_open(false);
    h.run_steps(4);
    select(&mut h, &[(0, 0), (0, 2)]);
    let details = h.query_all_by_label("Details of the 2 areas picked").next().unwrap().rect().center();
    click(&mut h, details, egui::Modifiers::NONE);
    h.run_steps(4);
    fill(&mut h, Role::ComboBox, "Floor", "Ground");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let floors: Vec<String> = schedule(&h, id).rows.into_iter().map(|r| r.floor).collect();
    assert_eq!(floors, ["Ground", "", "Ground"]);
    // What is being typed when another row is clicked goes to the areas it was typed for.
    fill(&mut h, Role::ComboBox, "Use", "Office");
    let other = h.query_all_by_label_contains("861.11").next().unwrap().rect().center();
    click(&mut h, other, egui::Modifiers::NONE);
    h.run_steps(3);
    let uses: Vec<String> = schedule(&h, id).rows.into_iter().map(|r| r.usage).collect();
    assert_eq!(uses, ["Office", "", "Office"]);
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 1)]);
}

#[test]
fn a_file_that_forbids_comments_does_not_let_the_schedule_rename() {
    let (mut h, id) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    describe(&mut h, id, 0, Change { name: Some("Core".into()), ..Change::default() });
    let bytes = locked(h.state().session.save_full_bytes(id).unwrap());
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "locked.pdf", None, bytes).unwrap();
    assert!(h.execute("measure.schedule"));
    h.run_steps(6);
    let at = name_at(&h, "Core");
    crate::support::input::double_click(&mut h, at);
    h.event(egui::Event::Text("Lobby".into()));
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let second = h.state().active_ids().unwrap().1;
    assert_eq!(schedule(&h, second).rows[0].name, "Core");
}

/// Whether the schedule is the panel open in the sidebar.
fn docked(h: &Harness<'static, PdfCraftApp>) -> bool {
    crate::support::right(h.state()) == Some(pdfcraft_ui_egui::RightPanel::AreaSchedule)
}

#[test]
fn the_schedule_docks_in_the_sidebar_and_floats_again() {
    let (mut h, _) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    assert!(showing(&h) && !docked(&h), "it floats at first");
    let floating = panel(&h).rect();
    h.get_by_label("Dock in the sidebar").click();
    h.run_steps(6);
    assert!(docked(&h));
    let side = panel(&h).rect();
    assert!(side.left() > floating.left() && side.height() > floating.height() && side.width() < floating.width(), "{side:?} {floating:?}");
    assert!(whole(&h, "1,076.39") && whole(&h, "100.00"), "the figures are in view in the sidebar");
    // The next start has it where it was left.
    let saved = h.state().settings_snapshot();
    let (mut next, _) = harness(Arc::new(ScriptedFiles::new()), &[100.0]);
    next.state_mut().apply_settings(&saved);
    next.run_steps(4);
    assert!(docked(&next) && showing(&next));
    // Closed from the sidebar, it opens there again.
    h.state_mut().choose_right_panel(None);
    h.run_steps(4);
    assert!(!showing(&h));
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    assert!(docked(&h) && showing(&h));
    h.get_by_label("Undock from the sidebar").click();
    h.run_steps(6);
    assert!(showing(&h) && !docked(&h));
    assert_eq!(crate::support::right(h.state()), None, "no other panel takes its place");
}

/// Drags the floating schedule by its grip to `to`.
fn drag_schedule(h: &mut Harness<'static, PdfCraftApp>, to: egui::Pos2) {
    let body = panel(h).rect();
    let grip = egui::pos2(body.center().x, body.top() - 9.0);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    h.hover_at(grip);
    h.step();
    h.event(button(grip, true));
    h.step();
    for i in 1..=10 {
        h.event(egui::Event::PointerMoved(grip.lerp(to, i as f32 / 10.0)));
        h.step();
    }
    h.event(button(to, false));
    h.run_steps(6);
}

#[test]
fn the_schedule_dragged_to_a_side_docks_there_and_leaves_the_page_room() {
    let size = egui::vec2(1440.0, 900.0);
    let (mut h, _) = sized(size, Arc::new(ScriptedFiles::new()), &[100.0]);
    assert!(h.execute("measure.schedule"));
    h.run_steps(4);
    let floating = panel(&h).rect();
    let icons = h.get_by_label("Bookmarks").rect().center();
    for (to, right) in [(icons, true), (egui::pos2(4.0, size.y / 2.0), false)] {
        drag_schedule(&mut h, to);
        assert!(docked(&h) && showing(&h), "dropped at {to:?}");
        let side = panel(&h).rect();
        assert_eq!(side.center().x > size.x / 2.0, right, "{side:?}");
        assert!(side.width() < floating.width() && whole(&h, "1,076.39"), "{side:?}");
        h.get_by_label("Undock from the sidebar").click();
        h.run_steps(6);
        assert!(!docked(&h));
    }
}
