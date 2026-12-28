//! A scale typed in the Measure panel, by the pointer and the keyboard as a person has them (egui_kittest).

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::DocId;
use pdfcraft_ui_egui::PdfCraftApp;

/// The Measure panel beside a file of three pages, none with a scale.
fn harness() -> (Harness<'static, PdfCraftApp>, DocId) {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 2400.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "set.pdf", None, crate::support::fixtures::pdf_pages(3)).unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("measure.distance"));
    h.run_steps(4);
    let id = h.state().active_ids().unwrap().1;
    (h, id)
}

/// A click whose press and release come in passes of their own.
fn click(h: &mut Harness<'static, PdfCraftApp>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(4);
}

fn press(h: &mut Harness<'static, PdfCraftApp>, role: Role, label: &str) {
    let at = h.get_by_role_and_label(role, label).rect().center();
    assert!(h.ctx.content_rect().contains(at), "{label} is out of view");
    click(h, at);
}

/// Click in the field called `label` and type `text` over what it holds.
fn type_in(h: &mut Harness<'static, PdfCraftApp>, role: Role, label: &str, text: &str) {
    press(h, role, label);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    for c in text.chars() {
        h.event(egui::Event::Text(c.to_string()));
        h.run_steps(1);
    }
}

fn pick(h: &mut Harness<'static, PdfCraftApp>, list: &str, entry: &str) {
    press(h, Role::ComboBox, list);
    let at = h.query_all_by_label(entry).last().expect("the entry").rect().center();
    click(h, at);
}

/// The N of the 1:N each page is set to, to three decimals; `None` for a page without a scale.
fn scales(h: &Harness<'static, PdfCraftApp>, id: DocId) -> Vec<Option<f64>> {
    let metres = |unit: &str| match unit {
        "m" => 1.0,
        "mm" => 0.001,
        "in" => 0.0254,
        other => panic!("{other}"),
    };
    let all = h.state().session.get(id).unwrap().measurement_page_scales();
    all.iter().map(|s| s.as_ref().map(|s| (s.x * s.distance_factor * metres(&s.unit) * 72.0 / 0.0254 * 1000.0).round() / 1000.0)).collect()
}

fn says(h: &Harness<'static, PdfCraftApp>, text: &str) -> bool {
    h.query_all_by_label_contains(text).count() > 0
}

const WAITING: &str = "is not applied yet";

#[test]
fn a_typed_scale_is_the_one_that_is_applied() {
    let (mut h, id) = harness();
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id), [Some(100.0), None, None]);
    // On a page that has a scale, with the press and the release in one pass.
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:200");
    h.get_by_role_and_label(Role::Button, "Apply scale").click();
    h.run_steps(5);
    assert_eq!(scales(&h, id)[0], Some(200.0));
    assert!(!says(&h, WAITING));
    // Each was one step.
    assert!(h.execute("edit.undo"));
    h.run_steps(3);
    assert_eq!(scales(&h, id)[0], Some(100.0));
}

#[test]
fn a_typed_scale_says_it_waits_until_it_is_applied() {
    type Leave = fn(&mut Harness<'static, PdfCraftApp>);
    let tab: Leave = |h| h.key_press(egui::Key::Tab);
    let drawing: Leave = |h| {
        let view = h.state().active_ids().unwrap().0;
        let page = h.state().views[view].page_screen_rect(0).unwrap();
        click(h, page.center());
    };
    let other_page: Leave = |h| h.state_mut().views[0].go_to_page(1);
    for (leave, page) in [(tab, 0), (drawing, 0), (other_page, 1)] {
        let (mut h, id) = harness();
        type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
        leave(&mut h);
        h.run_steps(5);
        assert_eq!(scales(&h, id), [None; 3]);
        assert!(says(&h, "1:100 is not applied yet"));
        press(&mut h, Role::Button, "Apply scale");
        let mut want = [None; 3];
        want[page] = Some(100.0);
        assert_eq!(scales(&h, id), want);
        assert!(!says(&h, WAITING));
    }
}

#[test]
fn a_scale_that_cannot_be_read_sets_nothing() {
    for (typed, enter) in [("abc", false), ("1:0", false), ("abc", true), ("", false)] {
        let (mut h, id) = harness();
        type_in(&mut h, Role::TextInput, "Drawing scale", "1:50");
        press(&mut h, Role::Button, "Apply scale");
        type_in(&mut h, Role::TextInput, "Drawing scale", typed);
        if typed.is_empty() {
            h.key_press(egui::Key::Backspace);
            h.run_steps(2);
        }
        if enter {
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
        }
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id), [Some(50.0), None, None], "{typed}");
        assert!(h.state().views[0].session.measure.error.is_some(), "{typed}");
        // Nothing was done that could be undone but the first scale.
        assert!(h.execute("edit.undo"));
        h.run_steps(3);
        assert_eq!(scales(&h, id), [None; 3], "{typed}");
    }
}

#[test]
fn what_is_chosen_after_typing_a_scale_goes_with_it() {
    let (mut h, id) = harness();
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    pick(&mut h, "Sheet printed at", "Two sizes down (A1 on A3)");
    assert_eq!(scales(&h, id), [None; 3], "not before it is applied");
    pick(&mut h, "Set scale on", "Some pages");
    type_in(&mut h, Role::TextInput, "Pages", "2-3");
    assert_eq!(scales(&h, id), [None; 3]);
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id), [None, Some(200.0), Some(200.0)]);
    assert!(h.execute("edit.undo"));
    h.run_steps(3);
    assert_eq!(scales(&h, id), [None; 3], "applied once");
}

#[test]
fn of_the_ratio_and_the_lengths_the_last_one_typed_is_applied() {
    let (mut h, id) = harness();
    press(&mut h, Role::Button, "More scale options");
    let length = |h: &mut Harness<'static, PdfCraftApp>, value: &str| type_in(h, Role::SpinButton, "Real distance", value);
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    length(&mut h, "50");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id)[0], Some(50.0), "one inch is fifty");
    length(&mut h, "30");
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:200");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id)[0], Some(200.0));
    // The length still being typed when the button is clicked, its press and release in one pass.
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    length(&mut h, "0.02");
    h.get_by_role_and_label(Role::Button, "Apply scale").click();
    h.run_steps(5);
    assert_eq!(scales(&h, id)[0], Some(20.0));
}

#[test]
fn a_layer_and_a_depth_typed_just_before_drawing_are_used() {
    let (mut h, id) = harness();
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    press(&mut h, Role::Button, "Apply scale");
    assert!(h.execute("measure.volume"));
    h.run_steps(3);
    type_in(&mut h, Role::SpinButton, "Depth (m)", "4");
    type_in(&mut h, Role::ComboBox, "Layer", "Glazing");
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    for (x, y) in [(0.3, 0.3), (0.6, 0.3), (0.6, 0.6)] {
        click(&mut h, page.min + egui::vec2(x, y) * page.size());
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    let all = h.state().session.get(id).unwrap().measurements().unwrap().measurements;
    assert_eq!((all[0].extras.depth, all[0].layer.as_deref()), (Some(4.0), Some("Glazing")));
}

#[test]
fn details_typed_just_before_a_scale_is_applied_are_kept() {
    let (mut h, id) = harness();
    assert!(h.execute("measure.rectangle"));
    h.run_steps(3);
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    for at in [0.3, 0.6] {
        click(&mut h, page.min + page.size() * at);
    }
    h.state_mut().views[0].session.comments.select_only((0, 0));
    h.run_steps(3);
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    type_in(&mut h, Role::TextInput, "Name", "Core");
    h.get_by_role_and_label(Role::Button, "Apply scale").click();
    h.run_steps(6);
    let rows = h.state().session.get(id).unwrap().area_schedule().unwrap().rows;
    assert_eq!((rows[0].name.as_str(), scales(&h, id)[0]), ("Core", Some(100.0)));
}
