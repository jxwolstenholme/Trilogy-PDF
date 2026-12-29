//! Working on drawings in the real shell (egui_kittest): take-offs on layers, the markup tool set, and overlays.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::Session;
use pdfcraft_engine::measure::Kind;
use pdfcraft_ui_egui::{PdfCraftApp, RightPanel};

fn harness(files: &[&'static str]) -> Harness<'static, PdfCraftApp> {
    harness_with(files.iter().map(|name| (*name, Session::new().create_from_text("t", name).expect("a page").to_vec())).collect())
}

fn harness_with(files: Vec<(&'static str, Vec<u8>)>) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1300.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        for (name, bytes) in &files {
            app.open_bytes(&ctx, name, None, bytes.clone()).unwrap();
        }
        app
    });
    h.run_steps(4);
    h
}

/// Click a point of the shown page, given as parts of its width and height.
fn click(h: &mut Harness<'static, PdfCraftApp>, x: f32, y: f32) {
    let view = h.state().active_ids().expect("a file").0;
    let r = h.state().views[view].page_screen_rect(0).expect("page on screen");
    let p = egui::pos2(r.left() + x * r.width(), r.top() + y * r.height());
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p); // press
    h.drop_at(p); // release
    h.run_steps(2);
}

#[test]
fn take_offs_land_on_their_layer_and_total_up() {
    let mut h = harness(&["plan.pdf"]);
    h.set_option("zoom", "80").unwrap();
    assert!(h.execute("measure.rectangle"));
    h.run_steps(3);
    let id = h.state().active_ids().unwrap().1;
    h.state_mut().views[0].session.measure.layer = "Floor areas".into();
    click(&mut h, 0.2, 0.3);
    click(&mut h, 0.5, 0.5);
    assert!(h.execute("measure.count"));
    h.run_steps(3);
    h.state_mut().views[0].session.measure.layer = "Doors".into();
    for x in [0.3, 0.5, 0.7] {
        click(&mut h, x, 0.7);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let doc = h.state().session.get(id).unwrap();
    let found: Vec<_> = doc.measurements().unwrap().measurements.into_iter().map(|m| (m.reading.kind, m.layer, m.reading.value)).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!((found[0].0, found[0].1.as_deref()), (Kind::Area, Some("Floor areas")));
    assert_eq!((found[1].0, found[1].1.as_deref(), found[1].2), (Kind::Count, Some("Doors"), 3.0));
    let layers: Vec<&str> = doc.info.layers.iter().map(|l| l.name.as_str()).collect();
    assert!(layers.contains(&"Floor areas") && layers.contains(&"Doors"), "{layers:?}");
    assert!(h.query_all_by_label("Totals by layer").count() > 0);
    assert!(h.query_all_by_label_contains("Doors").count() > 0);
}

fn values(h: &Harness<'static, PdfCraftApp>) -> Vec<f64> {
    let id = h.state().active_ids().unwrap().1;
    h.state().session.get(id).unwrap().measurements().unwrap().measurements.iter().map(|m| m.reading.value).collect()
}

#[test]
fn columns_drawn_inside_an_area_come_out_of_it() {
    let mut h = harness(&["plan.pdf"]);
    h.set_option("zoom", "80").unwrap();
    assert!(h.execute("measure.rectangle"));
    h.run_steps(3);
    click(&mut h, 0.2, 0.3);
    click(&mut h, 0.6, 0.7);
    let whole = values(&h)[0];
    // Two columns, one after the other with the same tool: a sixteenth of the area each.
    assert!(h.execute("measure.cutout"));
    h.run_steps(3);
    for x in [0.25, 0.45] {
        click(&mut h, x, 0.4);
        click(&mut h, x + 0.1, 0.5);
    }
    let left = values(&h);
    assert_eq!(left.len(), 1, "they are part of the area, not measurements of their own");
    assert!((left[0] / whole - 14.0 / 16.0).abs() < 0.01, "{left:?} of {whole}");
    // A core of any shape: half of a sixteenth.
    assert!(h.execute("measure.cutout_shape"));
    h.run_steps(3);
    for (x, y) in [(0.3, 0.55), (0.4, 0.55), (0.4, 0.65)] {
        click(&mut h, x, y);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!((values(&h)[0] / whole - 13.5 / 16.0).abs() < 0.01);
    // Outside every area it is refused, and says why.
    click(&mut h, 0.7, 0.8);
    click(&mut h, 0.8, 0.8);
    click(&mut h, 0.8, 0.9);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("inside an area you have measured").count() > 0);
    assert!((values(&h)[0] / whole - 13.5 / 16.0).abs() < 0.01);
    h.get_by_label("Remove all cut-outs").click();
    h.run_steps(4);
    assert!((values(&h)[0] / whole - 1.0).abs() < 1e-6);
}

#[test]
fn where_areas_overlap_the_selected_one_is_cut() {
    let mut h = harness(&["plan.pdf"]);
    h.set_option("zoom", "80").unwrap();
    assert!(h.execute("measure.rectangle"));
    h.run_steps(3);
    for (from, to) in [(0.2, 0.7), (0.3, 0.6)] {
        click(&mut h, from, from);
        click(&mut h, to, to);
    }
    let before = values(&h);
    h.state_mut().views[0].session.comments.select_only((0, 0));
    assert!(h.execute("measure.cutout"));
    h.run_steps(3);
    click(&mut h, 0.4, 0.4);
    click(&mut h, 0.5, 0.5);
    let after = values(&h);
    assert!(after[0] < before[0] && after[1] == before[1], "{before:?} {after:?}");
}

#[test]
fn pages_of_one_file_keep_their_own_scales() {
    let mut h = harness_with(vec![("set.pdf", crate::support::fixtures::pdf_pages(5))]);
    assert!(h.execute("measure.distance"));
    h.run_steps(3);
    let type_scale = |h: &mut Harness<'static, PdfCraftApp>, ratio: &str| {
        let state = &mut h.state_mut().views[0].session.measure;
        state.ratio_text = String::new();
        h.run_steps(1);
        h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Drawing scale").focus();
        h.run_steps(1);
        h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Drawing scale").type_text(ratio);
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(5);
    };
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Set scale on").click();
    h.run_steps(3);
    h.get_by_label("Some pages").click();
    h.run_steps(3);
    let pages = |h: &Harness<'static, PdfCraftApp>| h.query_all_by_role_and_label(egui::accesskit::Role::TextInput, "Pages").count();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Pages").focus();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Pages").type_text("1-3, 5");
    h.run_steps(1);
    type_scale(&mut h, "1:100");
    // The next scale is for the page shown alone.
    assert_eq!(pages(&h), 0);
    h.state_mut().views[0].go_to_page(1);
    h.run_steps(5);
    type_scale(&mut h, "1:20");
    let id = h.state().active_ids().unwrap().1;
    let scales = h.state().session.get(id).unwrap().measurement_page_scales();
    let x = |page: usize| scales[page].as_ref().map(|s| s.x * s.distance_factor);
    assert!(x(0).is_some() && x(0) == x(2) && x(0) == x(4), "{scales:?}");
    assert!((x(0).unwrap() / x(1).unwrap() - 5.0).abs() < 1e-6, "{scales:?}");
    assert!(x(3).is_none());
    // The panel says which is which, and takes you there.
    for label in ["Pages 1, 3, 5", "Page 2", "Page 4"] {
        assert!(h.query_all_by_label_contains(label).count() > 0, "{label}");
    }
    h.query_all_by_label_contains("Page 4").next().unwrap().click();
    h.run_steps(5);
    assert_eq!(h.state().views[0].current(), 3);
}

#[test]
fn a_calibration_line_and_its_real_length_set_the_scale() {
    let mut h = harness(&["plan.pdf"]);
    h.set_option("zoom", "80").unwrap();
    assert!(h.execute("measure.calibrate"));
    h.run_steps(3);
    let id = h.state().active_ids().unwrap().1;
    click(&mut h, 0.25, 0.4);
    click(&mut h, 0.75, 0.4);
    h.run_steps(3);
    let field = |h: &Harness<'static, PdfCraftApp>| h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Real length").rect().is_positive();
    assert!(field(&h));
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Real length").click();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Real length").type_text("5400 mm");
    h.run_steps(2);
    h.get_by_label("Set scale from this line").click();
    h.run_steps(4);
    // The same line, measured, is now what it was said to be.
    click(&mut h, 0.25, 0.4);
    click(&mut h, 0.75, 0.4);
    let measured = h.state().session.get(id).unwrap().measurements().unwrap().measurements;
    assert_eq!(measured.len(), 1);
    assert!((measured[0].reading.value - 5400.0).abs() < 20.0 && measured[0].reading.unit == "mm", "{:?}", measured[0].reading);
}

#[test]
fn a_markup_tool_is_one_command_away_and_draws_on_the_chosen_layer() {
    let mut h = harness(&["plan.pdf"]);
    h.set_option("zoom", "80").unwrap();
    assert!(h.set_option("tool", "markup").is_ok());
    h.run_steps(3);
    h.get_by_label("Markup tools");
    // The tenth starter, a red box, has no key; the first nine do. Take the arrow.
    assert!(h.execute("markup.tool.4"));
    h.run_steps(3);
    let layer = h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Layer");
    layer.focus();
    h.run_steps(1);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Layer").type_text("Markups");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let (a, b) = (r.lerp_inside(egui::vec2(0.2, 0.3)), r.lerp_inside(egui::vec2(0.6, 0.6)));
    h.hover_at(a);
    h.run_steps(1);
    h.drag_at(a);
    h.run_steps(1);
    h.hover_at(b);
    h.run_steps(1);
    h.drop_at(b);
    h.run_steps(3);
    let id = h.state().active_ids().unwrap().1;
    let doc = h.state().session.get(id).unwrap();
    assert_eq!(doc.info.annotations.len(), 1);
    assert_eq!(doc.info.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Markups"]);
}

#[test]
fn two_revisions_overlay_from_the_dialog() {
    let mut h = harness(&["rev-a.pdf", "rev-b.pdf"]);
    assert!(h.execute("doc.overlay"));
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Overlay Pages");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Overlay").click();
    h.run_steps(4);
    assert_eq!(h.state().views.len(), 3);
    let id = h.state().active_ids().unwrap().1;
    let layers: Vec<String> = h.state().session.get(id).unwrap().info.layers.iter().map(|l| l.name.clone()).collect();
    assert!(layers.iter().any(|l| l.contains("rev-a")) && layers.iter().any(|l| l.contains("rev-b")), "{layers:?}");
    assert_eq!(crate::support::right(h.state()), Some(RightPanel::Layers));
}

/// One file of three pages with the second and third selected, and the dialog open over it.
fn two_pages_of_one_file() -> Harness<'static, PdfCraftApp> {
    let mut h = harness_with(vec![("set.pdf", Session::new().create_blank(600.0, 800.0, 3).expect("pages").to_vec())]);
    h.state_mut().views[0].select_pages(&[1, 2]);
    assert!(h.execute("doc.overlay"));
    h.run_steps(2);
    h
}

#[test]
fn two_selected_pages_of_one_file_overlay() {
    let mut h = two_pages_of_one_file();
    assert!(h.query_by_label("Only these two pages").is_none(), "one file has no pairs of pages to go through");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Overlay").click();
    h.run_steps(4);
    let id = h.state().active_ids().unwrap().1;
    let info = &h.state().session.get(id).unwrap().info;
    assert_eq!(info.pages.len(), 1, "only the pages chosen");
    let layers: Vec<&str> = info.layers.iter().map(|l| l.name.as_str()).collect();
    assert!(layers.iter().any(|l| l.contains("Old: page 2")) && layers.iter().any(|l| l.contains("New: page 3")), "{layers:?}");
}

#[test]
fn a_page_is_not_overlaid_on_itself() {
    let mut h = harness_with(vec![("one.pdf", Session::new().create_blank(600.0, 800.0, 1).expect("a page").to_vec())]);
    assert!(h.execute("doc.overlay"));
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Overlay").click();
    h.run_steps(4);
    assert_eq!(h.state().views.len(), 1);
}

#[test]
fn two_pages_of_one_file_line_up_by_points() {
    let mut h = two_pages_of_one_file();
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Line up by:").click();
    h.run_steps(2);
    h.get_by_label("Two points I click on each drawing").click_accesskit();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Overlay").click();
    h.run_steps(6);
    for page in [2, 1] {
        assert_eq!(h.state().views[0].current(), page, "the new page is asked for first, then the old one");
        let r = h.state().views[0].page_screen_rect(page).expect("page on screen");
        for at in [egui::vec2(0.3, 0.2), egui::vec2(0.6, 0.4)] {
            let p = r.lerp_inside(at);
            h.hover_at(p);
            h.run_steps(1);
            h.drag_at(p);
            h.drop_at(p);
            h.run_steps(2);
        }
        h.run_steps(6);
    }
    assert_eq!(h.state().views.len(), 2, "and the overlay opens");
}

#[test]
fn drawings_line_up_by_two_points_clicked_on_each() {
    let mut h = harness(&["rev-a.pdf", "rev-b.pdf"]);
    assert!(h.execute("doc.overlay"));
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Line up by:").click();
    h.run_steps(2);
    h.get_by_label("Two points I click on each drawing").click_accesskit();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Overlay").click();
    h.run_steps(4);
    assert_eq!(h.state().active_ids().unwrap().0, 1, "the new drawing is asked for first");
    click(&mut h, 0.3, 0.4);
    click(&mut h, 0.6, 0.6);
    h.run_steps(3);
    assert_eq!(h.state().active_ids().unwrap().0, 0, "then the old one");
    click(&mut h, 0.35, 0.45);
    click(&mut h, 0.65, 0.65);
    h.run_steps(4);
    assert_eq!(h.state().views.len(), 3, "and the overlay opens");
}

/// A plan with one line, from just over the left edge of the page to the middle of it.
const LINE_OVER_THE_EDGE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << >> >> endobj
4 0 obj << /Length 24 >> stream
-2.0 400.0 m 300 400 l S
endstream endobj
trailer << /Root 1 0 R >>
%%EOF
";

#[test]
fn an_area_started_off_the_page_is_drawn_at_the_page_scale() {
    let mut h = harness_with(vec![("plan.pdf", LINE_OVER_THE_EDGE.to_vec())]);
    h.set_option("zoom", "100").unwrap();
    let id = h.state().active_ids().unwrap().1;
    let scale = pdfcraft_engine::measure::Scale::new(0.1, "m", 2).unwrap();
    // The strip along that edge is at another scale: the first corner on the page is what counts, not the edge.
    let strip = pdfcraft_engine::measure::Scale::new(0.5, "m", 2).unwrap();
    for (width, scale) in [(600.0, scale), (100.0, strip)] {
        let edit = pdfcraft_engine::Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, width, 800.0], name: "Plan".into(), scale };
        h.state_mut().session.apply(id, edit).unwrap();
    }
    h.run_steps(3);
    for (tool, ends) in
        [("measure.rectangle", vec![(0.002, 0.5), (0.3, 0.6)]), ("measure.area", vec![(0.002, 0.5), (0.3, 0.5), (0.3, 0.6), (0.002, 0.6)])]
    {
        assert!(h.execute(tool));
        h.run_steps(3);
        for (x, y) in ends {
            click(&mut h, x, y);
        }
        if tool == "measure.area" {
            assert_eq!(h.state().views[0].session.measure.scale.as_ref().map(|s| s.x), Some(0.1), "while it is drawn");
        }
        h.key_press(egui::Key::Enter);
        h.run_steps(4);
    }
    let drawn = h.state().session.get(id).unwrap().measurements().unwrap().measurements;
    assert_eq!(drawn.len(), 2);
    for m in drawn {
        assert!(m.points[0][0] < 0.0, "it took the end of the line: {:?}", m.points);
        assert_eq!((m.reading.unit.as_str(), m.scale.x), ("m^2", 0.1), "{:?}", m.reading);
    }
}
