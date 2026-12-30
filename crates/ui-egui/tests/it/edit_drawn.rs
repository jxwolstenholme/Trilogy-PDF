//! What has been drawn, changed afterwards: measurements and markups picked on the page, the toolbar they are measured from,
//! and clouds dragged out.
use crate::room_area::{drag, opened, saved, sheet};
use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::measure::{Kind, NewMeasurement, Scale};
use pdfcraft_engine::{Edit, NewAnnotation, Shape, Style};
use pdfcraft_render::Annotation;
use pdfcraft_ui_egui::{PdfCraftApp, QuickTool};

type App = Harness<'static, PdfCraftApp>;

fn measured(kind: Kind, points: Vec<[f64; 2]>) -> Edit {
    let scale = Scale::new(0.1, "m", 2).unwrap();
    let style = Style { width: if kind == Kind::Count { 9.0 } else { 1.0 }, ..Style::default() };
    Edit::AddMeasurement(NewMeasurement {
        page: 0,
        kind,
        points,
        scale,
        style,
        label: String::new(),
        author: String::new(),
        extras: Default::default(),
    })
}

fn with(edits: Vec<Edit>) -> App {
    let mut h = opened(sheet(""), true);
    let id = h.state().active_ids().unwrap().1;
    for edit in edits {
        h.state_mut().session.apply(id, edit).unwrap();
    }
    h.state_mut().quick_tool = QuickTool::Select;
    h.run_steps(4);
    h
}

fn comments(h: &App) -> Vec<Annotation> {
    let id = h.state().active_ids().unwrap().1;
    h.state().session.get(id).unwrap().info.annotations.clone()
}

fn on_screen(h: &App, [x, y]: [f32; 2]) -> egui::Pos2 {
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let id = h.state().active_ids().unwrap().1;
    let page = &h.state().session.get(id).unwrap().info.pages[0];
    egui::pos2(r.left() + x / page.width * r.width(), r.bottom() - y / page.height * r.height())
}

fn set_tool(h: &mut App, tool: &str) {
    let ctx = h.ctx.clone();
    h.state_mut().set_option(&ctx, "tool", tool).unwrap();
    h.run_steps(4);
}

fn click(h: &mut App, at: [f32; 2]) {
    let p = on_screen(h, at);
    // Away from the click before it, so that two are not a double click.
    h.run_steps(40);
    h.hover_at(p);
    h.run_steps(2);
    h.drag_at(p);
    h.drop_at(p);
    h.run_steps(4);
}

#[test]
fn a_length_an_angle_and_a_count_are_picked_on_the_page_and_dragged_by_their_points() {
    let mut h = with(vec![
        measured(Kind::Distance, vec![[56.0, 56.0], [156.0, 56.0]]),
        measured(Kind::Angle, vec![[156.0, 100.0], [56.0, 100.0], [56.0, 180.0]]),
        measured(Kind::Count, vec![[200.0, 60.0], [240.0, 60.0]]),
    ]);
    let value = |h: &App, kind: Kind| saved(h).iter().find(|m| m.reading.kind == kind).map(|m| m.reading.value).unwrap();
    for (n, (at, from, to)) in [
        ([80.0, 56.0], [156.0, 56.0], [176.0, 56.0]),
        ([120.0, 100.0], [156.0, 100.0], [136.0, 180.0]),
        ([200.0, 60.0], [240.0, 60.0], [240.0, 100.0]),
    ]
    .into_iter()
    .enumerate()
    {
        h.state_mut().views[0].session.comments.clear_selection();
        click(&mut h, at);
        assert_eq!(h.state().views[0].session.comments.primary(), Some((0, n)), "a click on it selects it");
        drag(&mut h, from, to);
    }
    assert!((value(&h, Kind::Distance) - 12.0).abs() < 0.1);
    assert!((value(&h, Kind::Angle) - 45.0).abs() < 1.0);
    let count = saved(&h).into_iter().find(|m| m.reading.kind == Kind::Count).unwrap();
    assert!((count.points[1][1] - 100.0).abs() < 1.0 && (count.points[0][1] - 60.0).abs() < 0.1, "one dot moved: {:?}", count.points);
}

#[test]
fn a_freehand_drawing_and_the_inside_of_an_area_are_picked_by_a_click() {
    let ink = Shape::Ink { strokes: vec![vec![[200.0, 60.0], [220.0, 80.0], [240.0, 60.0]]] };
    let mut h = with(vec![
        measured(Kind::Area, vec![[56.0, 56.0], [156.0, 56.0], [156.0, 156.0], [56.0, 156.0]]),
        Edit::AddAnnotation(NewAnnotation { page: 0, shape: ink, style: Style::default(), contents: String::new(), author: String::new() }),
    ]);
    click(&mut h, [220.0, 80.0]);
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 1)));
    click(&mut h, [100.0, 120.0]);
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)));
}

#[test]
fn a_saved_count_is_carried_on_with() {
    let mut h = with(vec![measured(Kind::Count, vec![[100.0, 60.0], [140.0, 60.0]])]);
    set_tool(&mut h, "measure");
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(4);
    h.get_by_label("Carry on counting").click();
    h.run_steps(4);
    // One dot taken away, two more placed.
    for at in [[100.0, 60.0], [180.0, 60.0], [180.0, 120.0]] {
        click(&mut h, at);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let all = saved(&h);
    assert_eq!(all.len(), 1, "the same count, not another");
    assert_eq!((all[0].reading.value, all[0].points.len()), (3.0, 3));
}

#[test]
fn the_measuring_tools_are_on_a_toolbar_and_escape_puts_one_away() {
    let mut h = opened(sheet(""), true);
    let shown = |h: &App| h.query_all_by_role_and_label(egui::accesskit::Role::Button, "Distance").count();
    assert_eq!(shown(&h), 0, "only while measuring");
    set_tool(&mut h, "measure");
    assert_eq!(shown(&h), 1);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Perimeter").click();
    h.run_steps(4);
    assert!(matches!(h.state().quick_tool, QuickTool::Measure(pdfcraft_ui_egui::MeasureTool::Perimeter)));
    click(&mut h, [100.0, 60.0]);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(matches!(h.state().quick_tool, QuickTool::Measure(_)), "the first gives up what was begun");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert_eq!(h.state().quick_tool, QuickTool::Select);
}

#[test]
fn clouds_are_dragged_out_as_rectangles_and_ovals_and_resized() {
    let mut h = opened(sheet(""), true);
    for (n, (command, subtype)) in [("comment.cloud_rectangle", "Square"), ("comment.cloud_oval", "Circle")].into_iter().enumerate() {
        assert!(h.execute(command));
        h.run_steps(3);
        let y = 60.0 + 100.0 * n as f32;
        drag(&mut h, [60.0, y], [160.0, y + 60.0]);
        assert!(comments(&h).iter().any(|a| a.cloudy && a.subtype == subtype), "{:?}", comments(&h));
    }
    // It goes on being a cloud when its corner is dragged.
    h.state_mut().quick_tool = QuickTool::Select;
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(4);
    let first = |h: &App| comments(h).into_iter().find(|a| a.index == 0).unwrap();
    let r = first(&h).rect;
    drag(&mut h, [r[2], r[3]], [r[2] + 40.0, r[3]]);
    let after = first(&h);
    assert!(after.cloudy && after.rect[2] > r[2] + 30.0, "{after:?}");
}

#[test]
fn opacity_is_set_before_drawing_and_changed_afterwards_with_the_fill_keeping_its_own() {
    let mut h = opened(sheet(""), true);
    set_tool(&mut h, "measure");
    assert!(h.execute("measure.rectangle"));
    h.get_by_label("Look of new measurements").click();
    h.run_steps(6);
    assert_eq!(h.query_all_by_role_and_label(egui::accesskit::Role::Slider, "Fill opacity").count(), 2, "on the toolbar and in the panel");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    h.state_mut().views[0].session.measure.opacity = 60.0;
    h.state_mut().views[0].session.measure.fill_opacity = 40.0;
    h.run_steps(4);
    click(&mut h, [56.0, 56.0]);
    click(&mut h, [156.0, 156.0]);
    let id = h.state().active_ids().unwrap().1;
    let look = |h: &App, index: usize| {
        let p = h.state().session.get(id).unwrap().comment_props(0, index).unwrap();
        (p.opacity, p.fill_opacity)
    };
    let near = |a: f64, b: f64| (a - b).abs() < 0.02;
    let (line, fill) = look(&h, 0);
    assert!(near(line, 0.6) && near(fill.unwrap(), 0.4), "{line} {fill:?}");

    // A cloud beside it, with no fill. Both are changed at once.
    let cloud = Shape::CloudBox { rect: [200.0, 60.0, 300.0, 140.0], round: false };
    let cloud = NewAnnotation { page: 0, shape: cloud, style: Style::default(), contents: String::new(), author: String::new() };
    h.state_mut().session.apply(id, Edit::AddAnnotation(cloud)).unwrap();
    h.state_mut().quick_tool = QuickTool::Select;
    h.run_steps(4);
    h.state_mut().views[0].session.comments.select_keys(&[(0, 0), (0, 1)]);
    h.run_steps(4);
    let slider = h.get_by_role_and_label(egui::accesskit::Role::Slider, "Line opacity");
    slider.focus();
    h.run_steps(2);
    h.key_press(egui::Key::Home);
    h.run_steps(6);
    let (line, fill) = look(&h, 0);
    assert!(line < 0.2 && near(fill.unwrap(), 0.4), "the fill keeps its own: {line} {fill:?}");
    assert!(look(&h, 1).0 < 0.2, "the cloud too");
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert!(near(look(&h, 0).0, 0.6) && near(look(&h, 1).0, 1.0), "one step");
}

/// The text of a measurement: how big it is written, and the colour it has of its own.
#[test]
fn a_figures_size_and_colour_are_set_before_drawing_and_changed_afterwards() {
    let mut h = opened(sheet(""), true);
    set_tool(&mut h, "measure");
    assert!(h.execute("measure.rectangle"));
    h.state_mut().views[0].session.measure.figure = pdfcraft_engine::FigureStyle { size: 24.0, color: Some([1.0, 0.0, 0.0]), ..Default::default() };
    h.run_steps(4);
    click(&mut h, [56.0, 56.0]);
    click(&mut h, [156.0, 156.0]);
    let id = h.state().active_ids().unwrap().1;
    let props = |h: &App, index: usize| h.state().session.get(id).unwrap().comment_props(0, index).unwrap();
    let figure = props(&h, 0).figure.unwrap();
    assert_eq!((figure.size, figure.color), (24.0, Some([1.0, 0.0, 0.0])));

    // With a text box beside it, both are written bigger at once; the box keeps its colour when the figure's changes.
    let text = Shape::TextBox { rect: [200.0, 60.0, 300.0, 140.0], font_size: 12.0 };
    let text = NewAnnotation { page: 0, shape: text, style: Style::default(), contents: "Note".into(), author: String::new() };
    h.state_mut().session.apply(id, Edit::AddAnnotation(text)).unwrap();
    h.state_mut().quick_tool = QuickTool::Select;
    h.run_steps(4);
    h.state_mut().views[0].session.comments.select_keys(&[(0, 0), (0, 1)]);
    h.run_steps(4);
    h.get_by_role_and_label(egui::accesskit::Role::Slider, "Text size").focus();
    h.run_steps(2);
    h.key_press(egui::Key::End);
    h.run_steps(6);
    let big = props(&h, 0).figure.unwrap().size;
    assert!(big > 24.0 && props(&h, 1).font_size == Some(big), "{big} {:?}", props(&h, 1).font_size);
    let words = props(&h, 1).color;
    h.get_by_label("Same as line").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(6);
    assert_eq!(props(&h, 0).figure.unwrap().color, None);
    assert_eq!(props(&h, 1).color, words);
    assert!(h.execute("edit.undo") && h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!(props(&h, 0).figure.unwrap().size, 24.0, "one step each");
    assert_eq!(props(&h, 1).font_size, Some(12.0));
}

/// The text of a measurement, dragged where it reads best and turned by its handle, stays there beside the measurement.
#[test]
fn a_figure_is_dragged_and_turned_on_the_page_and_put_back() {
    let mut h = with(vec![measured(Kind::Distance, vec![[56.0, 100.0], [156.0, 100.0]])]);
    set_tool(&mut h, "measure");
    h.state_mut().quick_tool = QuickTool::Select;
    h.run_steps(4);
    let id = h.state().active_ids().unwrap().1;
    let figure = |h: &App| h.state().session.get(id).unwrap().figure_boxes(0)[0].1;
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1.5;
    let screen = |p: [f64; 2]| p.map(|v| v as f32);
    let usual = figure(&h);
    click(&mut h, screen(usual.center));
    assert_eq!(h.state().views[0].session.comments.primary(), Some((0, 0)), "a click on it selects the measurement");
    assert_eq!(figure(&h), usual, "and moves nothing");

    drag(&mut h, screen(usual.center), [220.0, 160.0]);
    assert!(near(figure(&h).center, [220.0, 160.0]), "{:?}", figure(&h));
    assert_eq!(saved(&h)[0].points[0], [56.0, 100.0], "the line stays");

    // The handle is straight above it: brought round to its left, the text reads upwards.
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let up = 20.0 * 400.0 / r.width();
    let foot = figure(&h).at(0.0, figure(&h).half[1]);
    drag(&mut h, [foot[0] as f32, foot[1] as f32 + up], [180.0, 161.0]);
    assert_eq!(figure(&h).angle, 90.0);
    assert!(near(figure(&h).center, [220.0, 160.0]), "it turns about its middle");

    // The measurement takes it along.
    drag(&mut h, [80.0, 100.0], [100.0, 120.0]);
    assert!(near(figure(&h).center, [240.0, 180.0]), "{:?}", figure(&h));

    h.get_by_role_and_label(egui::accesskit::Role::Slider, "Text angle").focus();
    h.run_steps(2);
    h.key_press(egui::Key::End);
    h.run_steps(6);
    assert_eq!(figure(&h).angle.abs(), 180.0);
    h.get_by_label("Put the text back").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(6);
    assert!(near(figure(&h).center, [usual.center[0] + 20.0, usual.center[1] + 20.0]) && figure(&h).angle == 0.0, "{:?}", figure(&h));
    // One step each: put back, turned, moved with the line, turned, dragged.
    for _ in 0..5 {
        assert!(h.execute("edit.undo"));
        h.run_steps(4);
    }
    assert_eq!(figure(&h), usual);
}
