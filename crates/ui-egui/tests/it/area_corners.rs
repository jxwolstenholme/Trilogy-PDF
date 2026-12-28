//! The corners of an area drawn by hand, dragged with the Select tool: nothing here needs the Room area tool.
use crate::room_area::{drag, opened, saved, sheet, shows};
use crate::support::AppHarness as _;
use pdfcraft_engine::Edit;
use pdfcraft_engine::measure::{Kind, NewMeasurement, Scale};
use pdfcraft_ui_egui::QuickTool;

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
