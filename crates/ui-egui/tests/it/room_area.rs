//! The Room area tool in the real shell (egui_kittest): the outline is shown first, then added or dropped.
use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::Edit;
use pdfcraft_engine::measure::{Kind, Measurement, Scale};
use pdfcraft_testkit::Pdf;
use pdfcraft_ui_egui::{PdfCraftApp, QuickTool};

const PAGE: [f32; 2] = [400.0, 300.0];

/// Two rooms of 100 by 100 points inside walls 6 thick, with a door of 10 between them and a column of 10 in the first.
fn plan(lines: bool) -> Vec<u8> {
    let content = "0.5 w 50 50 218 112 re S \
        56 56 m 156 56 l 156 90 l 162 90 l 162 56 l 262 56 l 262 156 l 162 156 l 162 100 l 156 100 l 156 156 l 56 156 l h S \
        80 80 10 10 re S";
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R >>", PAGE[0], PAGE[1]))
        .stream("", if lines { content } else { "" })
        .build()
}

fn harness(pdf: Vec<u8>, scaled: bool) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "plan.pdf", None, pdf.clone()).unwrap();
        app
    });
    h.run_steps(4);
    if scaled {
        let id = h.state().active_ids().unwrap().1;
        let set = Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, 400.0, 300.0], name: "Plan".into(), scale: Scale::new(0.1, "m", 2).unwrap() };
        h.state_mut().session.apply(id, set).unwrap();
    }
    assert!(h.execute("measure.room"));
    h.run_steps(4);
    h
}

/// Click a point of the drawing, and wait for what is found there.
fn click(h: &mut Harness<'static, PdfCraftApp>, x: f32, y: f32) {
    let r = h.state().views[0].page_screen_rect(0).expect("page on screen");
    let p = egui::pos2(r.left() + x / PAGE[0] * r.width(), r.bottom() - y / PAGE[1] * r.height());
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.drop_at(p);
    settle(h);
}
/// The search runs away from the window: give it time to answer.
fn settle(h: &mut Harness<'static, PdfCraftApp>) {
    for _ in 0..200 {
        h.run_steps(2);
        if h.query_all_by_label_contains("Following the walls").count() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // Clicks closer together would be a double click.
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.run_steps(3);
}
fn saved(h: &Harness<'static, PdfCraftApp>) -> Vec<Measurement> {
    let id = h.state().active_ids().unwrap().1;
    h.state().session.get(id).unwrap().measurements().unwrap().measurements
}
fn shows(h: &Harness<'static, PdfCraftApp>, text: &str) -> bool {
    h.query_all_by_label_contains(text).count() > 0
}

#[test]
fn a_room_is_shown_then_added_on_the_layer_by_a_second_click() {
    let mut h = harness(plan(true), true);
    h.state_mut().views[0].session.measure.layer = "GIA".into();
    click(&mut h, 120.0, 120.0);
    assert!(saved(&h).is_empty(), "only shown");
    assert!(shows(&h, "100.00 m²") && shows(&h, "Openings closed: 1") && shows(&h, "not taken off: 1"));
    click(&mut h, 120.0, 130.0);
    let all = saved(&h);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].reading.kind, all[0].layer.as_deref(), all[0].points.len()), (Kind::Area, Some("GIA"), 4));
    assert!((all[0].reading.value - 100.0).abs() < 0.01);
    // One step back, and it is gone.
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert!(saved(&h).is_empty());
}

#[test]
fn the_outline_is_dropped_or_added_from_the_keyboard_and_the_panel() {
    let mut h = harness(plan(true), true);
    click(&mut h, 120.0, 120.0);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(saved(&h).is_empty(), "Escape dropped it");

    // Another room instead of the first, and dropped from the panel.
    click(&mut h, 120.0, 120.0);
    click(&mut h, 200.0, 120.0);
    assert!(saved(&h).is_empty());
    h.get_by_label("Discard outline").click();
    h.run_steps(4);
    assert!(h.query_by_label("Add room area").is_none());

    click(&mut h, 120.0, 120.0);
    h.get_by_label("Take off columns and closed shapes").click();
    h.run_steps(4);
    assert!(shows(&h, "99.00 m²"));
    h.get_by_label("Add room area").click();
    h.run_steps(4);
    let all = saved(&h);
    assert_eq!((all.len(), all[0].extras.cutouts.len()), (1, 1));
    assert!((all[0].reading.value - 99.0).abs() < 0.01);

    click(&mut h, 200.0, 120.0);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(saved(&h).len(), 2);
}

#[test]
fn what_cant_be_measured_is_said_and_nothing_is_shown() {
    let mut h = harness(plan(true), false);
    click(&mut h, 120.0, 120.0);
    assert!(shows(&h, "Set the scale of this page first"));
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(saved(&h).is_empty());

    let mut h = harness(plan(true), true);
    click(&mut h, 350.0, 120.0);
    assert!(shows(&h, "The room isn't closed"));
    assert!(h.query_by_label("Add room area").is_none());

    let mut h = harness(plan(false), true);
    click(&mut h, 120.0, 120.0);
    assert!(shows(&h, "no lines to follow"));
}

#[test]
fn an_edit_to_the_page_drops_the_outline_found_before_it() {
    let mut h = harness(plan(true), true);
    click(&mut h, 120.0, 120.0);
    assert!(h.query_by_label("Add room area").is_some());
    let id = h.state().active_ids().unwrap().1;
    h.state_mut().session.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Add room area").is_none());
}

/// Drag from one point of the drawing to another with the Select tool.
fn drag(h: &mut Harness<'static, PdfCraftApp>, from: [f32; 2], to: [f32; 2]) {
    let r = h.state().views[0].page_screen_rect(0).expect("page on screen");
    let on = |[x, y]: [f32; 2]| egui::pos2(r.left() + x / PAGE[0] * r.width(), r.bottom() - y / PAGE[1] * r.height());
    h.hover_at(on(from));
    h.run_steps(2);
    h.drag_at(on(from));
    h.run_steps(1);
    for t in [0.3, 0.7, 1.0] {
        h.hover_at(on([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t]));
        h.run_steps(1);
    }
    h.drop_at(on(to));
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.run_steps(6);
}

#[test]
fn an_area_is_put_right_by_dragging_its_corners() {
    let mut h = harness(plan(true), true);
    h.state_mut().views[0].session.measure.layer = "GIA".into();
    h.state_mut().views[0].session.measure.label = "Unit 1".into();
    click(&mut h, 120.0, 120.0);
    h.get_by_label("Take off columns and closed shapes").click();
    h.run_steps(4);
    click(&mut h, 120.0, 130.0);
    let before = saved(&h);
    assert!((before[0].reading.value - 99.0).abs() < 0.01);
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, before[0].index));
    h.run_steps(4);

    drag(&mut h, [156.0, 156.0], [136.0, 156.0]);
    let after = saved(&h);
    assert!((after[0].reading.value - 89.0).abs() < 0.3, "{:?}", after[0].reading);
    assert_eq!(
        (&after[0].label, &after[0].layer, &after[0].scale, &after[0].extras),
        (&before[0].label, &before[0].layer, &before[0].scale, &before[0].extras)
    );
    // The corners that weren't touched stay exactly where they were.
    assert_eq!(after[0].points.iter().filter(|p| before[0].points.contains(p)).count(), before[0].points.len() - 1);

    // A corner of the column that is taken off.
    drag(&mut h, [90.0, 90.0], [110.0, 110.0]);
    let cut = saved(&h);
    assert_eq!(cut[0].points, after[0].points);
    assert!(cut[0].reading.value < after[0].reading.value - 1.0, "{:?}", cut[0].reading);

    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!(saved(&h), before, "a step each");
}
