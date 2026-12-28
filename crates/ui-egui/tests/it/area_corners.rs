//! The corners of an area drawn by hand, dragged with the Select tool: nothing here needs the Room area tool.
use crate::room_area::{drag, opened, saved, sheet, shows};
use crate::support::AppHarness as _;
use pdfcraft_engine::Edit;
use pdfcraft_engine::measure::{Kind, NewMeasurement, Scale};
use pdfcraft_ui_egui::QuickTool;

#[test]
fn an_area_drawn_by_hand_is_put_right_by_dragging_its_corners() {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    let area = NewMeasurement {
        page: 0,
        kind: Kind::Area,
        points: vec![[56.0, 56.0], [156.0, 56.0], [156.0, 156.0], [56.0, 156.0]],
        scale: Scale::new(0.1, "m", 2).unwrap(),
        style: pdfcraft_engine::Style::default(),
        label: String::new(),
        author: String::new(),
        extras: Default::default(),
    };
    h.state_mut().session.apply(id, Edit::AddMeasurement(area)).unwrap();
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
