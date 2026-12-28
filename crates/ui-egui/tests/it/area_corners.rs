//! The corners of an area drawn by hand, dragged with the Select tool: nothing here needs the Room area tool.
use crate::room_area::{drag, opened, saved, sheet, shows};
use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::Edit;
use pdfcraft_engine::measure::{Kind, NewMeasurement, Scale};
use pdfcraft_ui_egui::{PdfCraftApp, QuickTool};

/// A square of 100 by 100 points at 0.1 m to the point, its first corner at the bottom left.
fn square() -> NewMeasurement {
    NewMeasurement {
        page: 0,
        kind: Kind::Area,
        points: vec![[56.0, 56.0], [156.0, 56.0], [156.0, 156.0], [56.0, 156.0]],
        scale: Scale::new(0.1, "m", 2).unwrap(),
        style: pdfcraft_engine::Style::default(),
        label: String::new(),
        author: String::new(),
        extras: Default::default(),
    }
}

#[test]
fn an_area_drawn_by_hand_is_put_right_by_dragging_its_corners() {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    h.state_mut().session.apply(id, Edit::AddMeasurement(square())).unwrap();
    h.run_steps(4);
    let before = saved(&h);
    assert!((before[0].reading.value - 100.0).abs() < 0.01);
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, before[0].index));
    h.run_steps(4);

    drag(&mut h, [156.0, 156.0], [136.0, 156.0]);
    let after = saved(&h);
    assert!((after[0].reading.value - 90.0).abs() < 0.3, "{:?}", after[0].reading);
    drag(&mut h, [56.0, 56.0], [150.0, 150.0]);
    assert_eq!(saved(&h), after, "sides that would cross are refused");
    assert!(shows(&h, "would cross"), "it says why");
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!(saved(&h), before);
}

#[test]
fn the_schedule_follows_a_corner_dragged_into_a_part_with_another_scale() {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    let detail = Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, 50.0, 300.0], name: "Detail".into(), scale: Scale::new(0.5, "m", 2).unwrap() };
    for edit in [detail, Edit::AddMeasurement(square())] {
        h.state_mut().session.apply(id, edit).unwrap();
    }
    h.run_steps(4);
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(4);
    drag(&mut h, [56.0, 56.0], [26.0, 56.0]);
    // 130 points along the bottom, 100 along the top.
    let drawn = saved(&h)[0].reading.value;
    assert!((drawn - 115.0).abs() < 0.3, "{drawn}");
    let schedule = h.state().session.get(id).unwrap().area_schedule().unwrap();
    let row = &schedule.rows[0];
    assert!((row.m2.unwrap() - drawn).abs() < 0.01 && !row.outdated, "{row:?}");
}

/// The square on the page, on the layer GIA, selected with the Select tool.
fn selected_square() -> Harness<'static, PdfCraftApp> {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    h.state_mut().session.apply(id, Edit::OnLayer { layer: "GIA".into(), edit: Box::new(Edit::AddMeasurement(square())) }).unwrap();
    select(&mut h);
    h
}
fn select(h: &mut Harness<'static, PdfCraftApp>) {
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(4);
}
fn show_layer(h: &mut Harness<'static, PdfCraftApp>, name: &str, on: bool) {
    let ctx = h.ctx.clone();
    h.state_mut().set_option(&ctx, "layer", &format!("{name}={}", if on { "on" } else { "off" })).unwrap();
    h.run_steps(4);
}

#[test]
fn what_is_on_a_layer_that_is_off_has_no_handles_and_takes_no_press() {
    let mut h = selected_square();
    let id = h.state().active_ids().unwrap().1;
    let on_layer = pdfcraft_engine::NewAnnotation {
        page: 0,
        shape: pdfcraft_engine::Shape::Rectangle { rect: [200.0, 56.0, 260.0, 116.0] },
        style: pdfcraft_engine::Style::default(),
        contents: String::new(),
        author: String::new(),
    };
    h.state_mut().session.apply(id, Edit::OnLayer { layer: "GIA".into(), edit: Box::new(Edit::AddAnnotation(on_layer)) }).unwrap();
    h.run_steps(4);
    let boxes = |h: &Harness<'static, PdfCraftApp>| {
        h.state().session.get(id).unwrap().info.annotations.iter().map(|a| (a.rect, a.points.clone())).collect::<Vec<_>>()
    };
    let before = boxes(&h);
    show_layer(&mut h, "GIA", false);
    // A corner, a side, and a side of the box, selected or not.
    for (from, to) in [([156.0, 156.0], [136.0, 146.0]), ([106.0, 56.0], [116.0, 66.0]), ([200.0, 86.0], [210.0, 96.0])] {
        for index in [0, 1] {
            h.state_mut().views[0].session.comments.select_only((0, index));
            h.run_steps(4);
            drag(&mut h, from, to);
            assert_eq!(boxes(&h), before, "{from:?}");
            assert!(h.state().views[0].session.comments.primary().is_none(), "nothing there is picked");
        }
    }
    show_layer(&mut h, "GIA", true);
    select(&mut h);
    drag(&mut h, [156.0, 156.0], [136.0, 156.0]);
    assert_ne!(boxes(&h), before, "shown again, it can be dragged");
}

#[test]
fn a_drag_of_a_locked_area_says_why_it_stays() {
    for (from, to, says) in [
        // A click only selects it.
        ([156.0, 156.0], [156.0, 156.0], false),
        ([156.0, 156.0], [136.0, 156.0], true),
        ([106.0, 56.0], [116.0, 86.0], true),
    ] {
        let mut h = selected_square();
        let id = h.state().active_ids().unwrap().1;
        h.state_mut().session.apply(id, Edit::LockAnnotation { page: 0, index: 0, locked: true }).unwrap();
        select(&mut h);
        let before = saved(&h);
        drag(&mut h, from, to);
        assert_eq!(saved(&h), before);
        assert_eq!(h.query_all_by_label_contains("the measurement is locked").count(), usize::from(says), "{from:?} to {to:?}");
    }
}

#[test]
fn a_drag_in_a_file_that_forbids_comments_says_why_it_does_nothing() {
    let h = selected_square();
    let id = h.state().active_ids().unwrap().1;
    let mut doc = pdfcraft_cos::Document::open(h.state().session.save_full_bytes(id).unwrap()).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        permissions: 0b0100,
        encrypt_metadata: true,
        seed: [4; 32],
    })
    .unwrap();
    let mut h = opened(pdfcraft_cos::write_full(&doc, &Default::default()).unwrap(), false);
    select(&mut h);
    let before = saved(&h);
    drag(&mut h, [156.0, 156.0], [136.0, 156.0]);
    assert_eq!(saved(&h), before);
    assert_eq!(h.query_all_by_label_contains("don't allow this change").count(), 1);
}

#[test]
fn points_stop_snapping_to_a_layer_while_it_is_off() {
    let layered = pdfcraft_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] /D << /Order [5 0 R] /OFF [5 0 R] >> >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R /Resources << /Properties << /L 5 0 R >> >> >>")
        .stream("", "/OC /L BDC 100 50 m 100 250 l S EMC 300 50 m 300 250 l S")
        .obj("<< /Type /OCG /Name (Existing) >>")
        .build();
    let mut h = opened(layered, false);
    assert!(h.execute("measure.perimeter"));
    h.run_steps(4);
    let places = |h: &mut Harness<'static, PdfCraftApp>, x: f32, y: f32| {
        drag(h, [x, y], [x, y]);
        *h.state().views[0].session.measure.points.last().unwrap()
    };
    let near = |x: f64, want: f64| (x - want).abs() < 0.05;
    // Off as the file opens, on, and off again in the middle of one perimeter.
    let mut y = 80.0;
    for on in [false, true, false, true] {
        show_layer(&mut h, "Existing", on);
        let (to_layer, to_line) = (places(&mut h, 102.0, y), places(&mut h, 302.0, y + 15.0));
        assert!(near(to_layer[0], if on { 100.0 } else { 102.0 }), "on: {on}, {to_layer:?}");
        assert!(near(to_line[0], 300.0), "what is on no layer: {to_line:?}");
        y += 35.0;
    }
}

#[test]
fn delete_takes_nothing_that_went_with_its_layer() {
    let mut h = selected_square();
    let id = h.state().active_ids().unwrap().1;
    let count = |h: &Harness<'static, PdfCraftApp>| h.state().session.get(id).unwrap().info.annotations.len();
    // Another on no layer, selected with it.
    h.state_mut().session.apply(id, Edit::AddMeasurement(NewMeasurement { label: "Shown".into(), ..square() })).unwrap();
    h.run_steps(4);
    h.state_mut().views[0].session.comments.select_keys(&[(0, 0), (0, 1)]);
    h.run_steps(2);
    show_layer(&mut h, "GIA", false);
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 1)]);
    h.state_mut().views[0].session.comments.select_only((0, 0));
    show_layer(&mut h, "GIA", true);
    assert_eq!(h.state().views[0].session.comments.selection(), [(0, 0)], "one that shows stays selected");
    show_layer(&mut h, "GIA", false);
    assert!(h.state().views[0].session.comments.selection().is_empty());
    h.key_press(egui::Key::Delete);
    h.run_steps(4);
    assert_eq!(count(&h), 2);
}

#[test]
fn an_area_moved_across_a_scale_boundary_keeps_its_figure() {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    let detail =
        Edit::SetMeasurementScale { page: 0, bbox: [200.0, 0.0, 400.0, 300.0], name: "Detail".into(), scale: Scale::new(0.02, "m", 2).unwrap() };
    let mut small = square();
    small.points.iter_mut().for_each(|p| p[0] += 160.0);
    small.scale = Scale::new(0.02, "m", 2).unwrap();
    for edit in [detail, Edit::AddMeasurement(small)] {
        h.state_mut().session.apply(id, edit).unwrap();
    }
    h.run_steps(4);
    select(&mut h);
    let agree = |h: &mut Harness<'static, PdfCraftApp>, left: f64| {
        let points = &saved(h)[0].points;
        let least = points.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
        assert!((least - left).abs() < 2.0, "moved: {points:?}");
        for _ in 0..2 {
            assert!((saved(h)[0].reading.value - 4.0).abs() < 1e-6, "{:?}", saved(h)[0].reading);
            let schedule = h.state().session.get(id).unwrap().area_schedule().unwrap();
            assert!((schedule.rows[0].m2.unwrap() - 4.0).abs() < 1e-6 && schedule.outdated == 0, "{:?}", schedule.rows[0]);
            assert!(h.execute("measure.rescale"));
            h.run_steps(4);
        }
    };
    // Dragged by its edge from 216 to 156, then on by an arrow key.
    drag(&mut h, [266.0, 56.0], [206.0, 56.0]);
    agree(&mut h, 156.0);
    let before = saved(&h)[0].points.clone();
    select(&mut h);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(4);
    assert_ne!(saved(&h)[0].points, before);
    agree(&mut h, 155.0);
}
