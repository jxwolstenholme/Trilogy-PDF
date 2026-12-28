//! A scale typed in the Measure panel, by the pointer and the keyboard as a person has them (egui_kittest).

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::DocId;
use pdfcraft_ui_egui::{PdfCraftApp, units::Unit};

/// The Measure panel beside a file of three pages, none with a scale.
fn harness() -> (Harness<'static, PdfCraftApp>, DocId) {
    harness_in(Unit::Inches)
}

/// The same for a person whose lengths are in `units`.
fn harness_in(units: Unit) -> (Harness<'static, PdfCraftApp>, DocId) {
    let mut h = Harness::builder().with_size(egui::vec2(1500.0, 2400.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        let ctx = egui::Context::default();
        app.set_option(&ctx, "language", "en").unwrap();
        app.units = units;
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
    h.run_steps(3);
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
    // A number field applies what is typed so far, so its characters come one by one.
    let parts: Vec<String> = if role == Role::SpinButton { text.chars().map(String::from).collect() } else { vec![text.to_owned()] };
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        h.event(egui::Event::Text(part));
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
        assert!(says(&h, "1:100 is not applied yet") && says(&h, &format!("on page {}.", page + 1)));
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

/// Calibrate from a line across the middle of `page`: 63.5 mm of paper.
fn draw_line(h: &mut Harness<'static, PdfCraftApp>, page: usize) {
    h.state_mut().views[0].session.measure.snap_enabled = false;
    press(h, Role::Button, "Calibrate from two points");
    let page = h.state().views[0].page_screen_rect(page).unwrap();
    for x in [0.2, 0.8] {
        click(h, page.min + egui::vec2(x, 0.5) * page.size());
    }
}

fn scale_field(h: &Harness<'static, PdfCraftApp>) -> String {
    use egui_kittest::kittest::NodeT as _;
    h.get_by_role_and_label(Role::TextInput, "Drawing scale").accesskit_node().value().unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Enter {
    Nothing,
    Ratio,
    Nonsense,
    Common,
    SheetSize,
    Line,
    LineAlone,
    Distance,
    NoNumber,
    NoDistance,
}

#[test]
fn whatever_follows_a_ratio_the_last_thing_entered_is_applied_or_nothing_is() {
    enter_two(&[Enter::Ratio, Enter::Nonsense, Enter::Common], true);
}

#[test]
fn whatever_follows_a_sheet_size_or_a_line_the_last_thing_entered_is_applied_or_nothing_is() {
    enter_two(&[Enter::Nothing, Enter::SheetSize, Enter::Line, Enter::LineAlone], true);
}

#[test]
fn whatever_follows_a_length_the_last_thing_entered_is_applied_or_nothing_is() {
    enter_two(&[Enter::Distance, Enter::NoNumber, Enter::NoDistance], true);
}

#[test]
fn on_a_page_with_no_scale_the_last_thing_entered_is_applied_or_nothing_is() {
    enter_two(&[Enter::Nothing, Enter::SheetSize, Enter::LineAlone, Enter::NoNumber], false);
}

/// Enter each of `first`, then each thing there is to enter, and choose Apply scale: on a page at 1:100, or on one with
/// no scale.
fn enter_two(first: &[Enter], scaled: bool) {
    use Enter::*;
    /// What Apply scale is to set.
    #[derive(Clone, Copy)]
    enum Waits {
        /// 1:N as drawn, times what the sheet size makes of it.
        Drawn(f64),
        /// 1:N on this paper.
        Paper(f64),
        /// Nothing: a number was refused, and its field shows the one before.
        Refused,
        Unreadable,
    }
    let all = [Nothing, Ratio, Nonsense, Common, SheetSize, Line, LineAlone, Distance, NoNumber, NoDistance];
    let (mut h, id) = harness_in(Unit::Millimetres);
    press(&mut h, Role::Button, "More scale options");
    let mut wrong = Vec::new();
    for pair in first.iter().flat_map(|a| all.map(|b| [*a, b])) {
        while h.state().session.get(id).unwrap().can_undo().is_some() {
            assert!(h.execute("edit.undo"));
            h.run_steps(2);
        }
        h.state_mut().views[0].session.measure = Default::default();
        h.run_steps(2);
        let (mut set, mut waits, mut size) = (None, Waits::Unreadable, 1.0);
        if scaled {
            type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
            press(&mut h, Role::Button, "Apply scale");
            (set, waits) = (Some(100.0), Waits::Paper(100.0));
        }
        for one in pair {
            match one {
                Nothing => {}
                Ratio => {
                    type_in(&mut h, Role::TextInput, "Drawing scale", "1:1,250");
                    waits = Waits::Drawn(1250.0);
                }
                Nonsense => {
                    type_in(&mut h, Role::TextInput, "Drawing scale", "1:1,25,0");
                    waits = Waits::Unreadable;
                }
                Common => {
                    pick(&mut h, "Common scales", "1:50");
                    set = Some(50.0 * size);
                    waits = Waits::Paper(50.0 * size);
                }
                SheetSize => {
                    pick(&mut h, "Sheet printed at", "Two sizes down (A1 on A3)");
                    // The scale in the fields is set for the paper at once; what waits for more goes on waiting.
                    let n = match waits {
                        Waits::Paper(n) if h.query_by_label("Set scale from this line").is_none() => Some(n),
                        Waits::Refused => set,
                        _ => None,
                    };
                    if let Some(n) = n {
                        set = Some(n / size * 2.0);
                        waits = Waits::Paper(n / size * 2.0);
                    }
                    size = 2.0;
                }
                Line | LineAlone => {
                    draw_line(&mut h, 0);
                    waits = Waits::Unreadable;
                    if one == Line {
                        type_in(&mut h, Role::TextInput, "Real length", "19,050 mm");
                        waits = Waits::Paper(300.0);
                    }
                }
                Distance => {
                    type_in(&mut h, Role::SpinButton, "Real distance", "0.4");
                    // Metres once a scale is set, and before that what the person's lengths are in.
                    waits = Waits::Paper(if set.is_some() { 400.0 } else { 0.4 });
                }
                NoNumber => {
                    type_in(&mut h, Role::SpinButton, "Real distance", "2..5");
                    waits = Waits::Refused;
                }
                NoDistance => {
                    type_in(&mut h, Role::SpinButton, "Real distance", "");
                    h.key_press(egui::Key::Backspace);
                    h.run_steps(2);
                    waits = Waits::Refused;
                }
            }
            if scales(&h, id)[0] != set {
                wrong.push(format!("{pair:?}: {:?} before Apply, not {set:?}", scales(&h, id)[0]));
            }
        }
        h.state_mut().views[0].session.measure.error = None;
        h.run_steps(2);
        press(&mut h, Role::Button, "Apply scale");
        let told = h.state().views[0].session.measure.error.is_some();
        let (want, refused) = match waits {
            Waits::Drawn(n) => (Some(n * size), false),
            Waits::Paper(n) => (Some(n), false),
            Waits::Refused | Waits::Unreadable => (set, true),
        };
        let got = scales(&h, id);
        if got != [want, None, None] || told != refused {
            wrong.push(format!("{pair:?}: {got:?}, error {told}; not {want:?}, error {refused}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_line_given_up_leaves_the_scale_as_it_was() {
    type GiveUp = fn(&mut Harness<'static, PdfCraftApp>);
    let ways: [(&str, GiveUp); 6] = [
        ("another tool", |h| assert!(h.execute("measure.area"))),
        ("the arrow", |h| h.set_option("quick", "select").unwrap()),
        ("Escape", |h| {
            h.key_press(egui::Key::Escape);
        }),
        ("another page and back", |h| {
            for page in [1, 0] {
                h.state_mut().views[0].go_to_page(page);
                h.run_steps(3);
            }
        }),
        ("closing the panel", |h| {
            for open in [false, true] {
                h.state_mut().set_left_open(open);
                h.run_steps(3);
            }
        }),
        ("another document and back", |h| {
            let ctx = h.ctx.clone();
            h.state_mut().open_bytes(&ctx, "other.pdf", None, crate::support::fixtures::pdf_pages(1)).unwrap();
            h.run_steps(4);
            h.state_mut().active = Some(0);
            h.run_steps(4);
        }),
    ];
    for (way, give_up) in ways {
        let (mut h, id) = harness();
        type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
        press(&mut h, Role::Button, "Apply scale");
        draw_line(&mut h, 0);
        assert!(h.query_by_label("Set scale from this line").is_some(), "{way}");
        give_up(&mut h);
        h.run_steps(4);
        assert!(h.query_by_label("Set scale from this line").is_none(), "{way}");
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id), [Some(100.0), None, None], "{way}");
    }
}

#[test]
fn a_line_sets_the_scale_of_the_page_it_is_on_and_waits_when_it_cannot() {
    let (mut h, id) = harness();
    draw_line(&mut h, 0);
    type_in(&mut h, Role::TextInput, "Real length", "6.35 m");
    pick(&mut h, "Set scale on", "Some pages");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id), [None; 3], "no pages given");
    assert!(h.state().views[0].session.measure.error.is_some());
    type_in(&mut h, Role::TextInput, "Pages", "1, 3");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id), [Some(100.0), None, Some(100.0)]);
    // On the next page, with the first still the one in view.
    draw_line(&mut h, 1);
    type_in(&mut h, Role::TextInput, "Real length", "3.175 m");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id), [Some(100.0), Some(50.0), Some(100.0)]);
}

#[test]
fn the_common_scale_that_was_typed_can_be_picked() {
    let (mut h, id) = harness();
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:200");
    pick(&mut h, "Common scales", "1:200");
    assert_eq!(scales(&h, id)[0], Some(200.0));
    assert!(!says(&h, WAITING));
}

#[test]
fn a_scale_goes_on_waiting_until_its_pages_are_given() {
    for typed in [true, false] {
        let (mut h, id) = harness();
        pick(&mut h, "Set scale on", "Some pages");
        if typed {
            type_in(&mut h, Role::TextInput, "Drawing scale", "1:200");
            press(&mut h, Role::Button, "Apply scale");
        } else {
            pick(&mut h, "Common scales", "1:200");
        }
        assert_eq!(scales(&h, id), [None; 3]);
        assert!(h.state().views[0].session.measure.error.is_some());
        assert!(says(&h, "1:200 is not applied yet"));
        type_in(&mut h, Role::TextInput, "Pages", "2-3");
        h.run_steps(2);
        assert!(says(&h, "on these pages: 2-3."));
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id), [None, Some(200.0), Some(200.0)]);
        // All of them, from any page.
        type_in(&mut h, Role::TextInput, "Drawing scale", "1:20");
        pick(&mut h, "Set scale on", "All pages");
        assert!(says(&h, "on all pages."));
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id), [Some(20.0); 3]);
    }
}

#[test]
fn after_undo_and_redo_the_field_shows_the_scale_the_page_has() {
    let (mut h, id) = harness();
    for scale in ["1:100", "1:200"] {
        type_in(&mut h, Role::TextInput, "Drawing scale", scale);
        press(&mut h, Role::Button, "Apply scale");
    }
    for (step, scale, n) in [("edit.undo", "1:100", 100.0), ("edit.redo", "1:200", 200.0), ("edit.undo", "1:100", 100.0)] {
        assert!(h.execute(step));
        h.run_steps(4);
        assert_eq!((scale_field(&h).as_str(), scales(&h, id)[0]), (scale, Some(n)), "{step}");
    }
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id)[0], Some(100.0));
}

#[test]
fn a_number_of_the_scale_is_read_as_it_is_written_or_refused() {
    let (mut h, id) = harness();
    press(&mut h, Role::Button, "More scale options");
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    press(&mut h, Role::Button, "Apply scale");
    for typed in ["1,250", "1 250"] {
        type_in(&mut h, Role::SpinButton, "Real distance", typed);
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id)[0], Some(1_250_000.0), "{typed}");
    }
    for field in ["Real distance", "Page length"] {
        type_in(&mut h, Role::SpinButton, field, "2,5");
        press(&mut h, Role::Button, "Apply scale");
        let told = |h: &Harness<'static, PdfCraftApp>| h.state().views[0].session.measure.error.is_some();
        assert!(scales(&h, id)[0] == Some(1_250_000.0) && told(&h), "{field}: {:?}", scales(&h, id));
        // Said once: the field shows the number before, which can then be applied.
        press(&mut h, Role::Button, "Apply scale");
        assert!(!told(&h), "{field}");
        // Said without the button too.
        type_in(&mut h, Role::SpinButton, field, "2,5");
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert!(told(&h), "{field}");
        press(&mut h, Role::Button, "Apply scale");
        press(&mut h, Role::Button, "Apply scale");
    }
}

/// Apply `scale` to `pages`.
fn set_on(h: &mut Harness<'static, PdfCraftApp>, pages: &str, scale: &str) {
    pick(h, "Set scale on", "Some pages");
    type_in(h, Role::TextInput, "Pages", pages);
    type_in(h, Role::TextInput, "Drawing scale", scale);
    press(h, Role::Button, "Apply scale");
}

#[test]
fn with_nothing_entered_only_a_scale_that_is_shown_is_applied() {
    for units in [Unit::Millimetres, Unit::Inches] {
        let (mut h, id) = harness_in(units);
        set_on(&mut h, "2-3", "1:100");
        assert_eq!(scale_field(&h), "", "{units:?}");
        for scope in ["This page", "All pages"] {
            pick(&mut h, "Set scale on", scope);
            press(&mut h, Role::Button, "Apply scale");
            assert_eq!(scales(&h, id), [None, Some(100.0), Some(100.0)], "{units:?}, {scope}");
            assert_eq!(h.state().views[0].session.measure.error.as_deref(), Some("Enter a scale such as 1:50."));
        }
        // True size is a scale like any other, and Undo takes it away.
        pick(&mut h, "Set scale on", "This page");
        type_in(&mut h, Role::TextInput, "Drawing scale", "1:1");
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!((scales(&h, id)[0], scale_field(&h).as_str()), (Some(1.0), "1:1"), "{units:?}");
        for (step, shown) in [("edit.undo", ""), ("edit.redo", "1:1"), ("edit.undo", "")] {
            assert!(h.execute(step));
            h.run_steps(4);
            assert_eq!(scale_field(&h), shown, "{units:?}, {step}");
        }
        // The scale of a page that has one is there to be put on others.
        h.state_mut().views[0].go_to_page(1);
        h.run_steps(4);
        assert_eq!(scale_field(&h), "1:100");
        pick(&mut h, "Set scale on", "All pages");
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id), [Some(100.0); 3], "{units:?}");
    }
}

#[test]
fn a_scale_that_is_no_ratio_is_shown_and_can_be_put_on_other_pages() {
    let (mut h, id) = harness();
    press(&mut h, Role::Button, "More scale options");
    type_in(&mut h, Role::TextInput, "Unit", "ft");
    press(&mut h, Role::Button, "Apply scale");
    h.run_steps(2);
    let shown = |h: &Harness<'static, PdfCraftApp>| h.query_all_by(|n| n.placeholder() == Some("1 in = 1 ft")).count();
    assert_eq!((scale_field(&h).as_str(), shown(&h)), ("", 1));
    pick(&mut h, "Set scale on", "All pages");
    press(&mut h, Role::Button, "Apply scale");
    let all = h.state().session.get(id).unwrap().measurement_page_scales();
    assert!(all.iter().all(|s| s.is_some() && *s == all[0]), "{all:?}");
}

#[test]
fn a_length_with_no_unit_is_in_the_unit_that_is_said_beside_it() {
    for scaled in [false, true] {
        let (mut h, id) = harness_in(Unit::Millimetres);
        if scaled {
            type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
            press(&mut h, Role::Button, "Apply scale");
        }
        draw_line(&mut h, 0);
        assert!(says(&h, "A number without a unit is in mm."), "{scaled}");
        // 63.5 mm of paper.
        type_in(&mut h, Role::TextInput, "Real length", "12700");
        press(&mut h, Role::Button, "Apply scale");
        assert_eq!(scales(&h, id)[0], Some(200.0), "{scaled}");
    }
    // A unit chosen while the line waits is the line's.
    let (mut h, id) = harness_in(Unit::Millimetres);
    press(&mut h, Role::Button, "More scale options");
    draw_line(&mut h, 0);
    type_in(&mut h, Role::TextInput, "Unit", "m");
    h.run_steps(2);
    assert!(says(&h, "A number without a unit is in m."));
    type_in(&mut h, Role::TextInput, "Real length", "12.7");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!(scales(&h, id)[0], Some(200.0));
}

#[test]
fn the_sheet_size_goes_back_when_its_change_is_undone() {
    use egui_kittest::kittest::NodeT as _;
    const SMALL: &str = "Two sizes down (A1 on A3)";
    let size = |h: &Harness<'static, PdfCraftApp>| h.get_by_role_and_label(Role::ComboBox, "Sheet printed at").accesskit_node().value().unwrap();
    let (mut h, id) = harness();
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:100");
    press(&mut h, Role::Button, "Apply scale");
    pick(&mut h, "Sheet printed at", SMALL);
    for (step, shown, n) in [("edit.undo", "Full size", 100.0), ("edit.redo", SMALL, 200.0)] {
        assert!(h.execute(step));
        h.run_steps(4);
        assert_eq!((size(&h).as_str(), scale_field(&h).as_str(), scales(&h, id)[0]), (shown, "1:100", Some(n)), "{step}");
    }
    // The same scale come to another way is no undoing.
    type_in(&mut h, Role::TextInput, "Drawing scale", "1:50");
    press(&mut h, Role::Button, "Apply scale");
    assert_eq!((size(&h).as_str(), scales(&h, id)[0]), (SMALL, Some(100.0)));
}
