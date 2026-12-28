//! Preferences rows apply as they change and persist when the window closes.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
// PLAN: assumed public `pdfcraft_ui_egui::{Mode, units::Unit}` and `craft::theme::selection::MotionChoice` for tests
use craft::theme::selection::MotionChoice;
use pdfcraft_ui_egui::units::Unit;
use pdfcraft_ui_egui::{Mode, PdfCraftApp, side_panels};

const PDF: &[u8] = include_bytes!("../data/form.pdf");

type H = Harness<'static, PdfCraftApp>;

/// One row edit and the app state it must produce immediately.
struct Case {
    name: &'static str,
    page: &'static str,
    edit: fn(&mut H),
    applied: fn(&PdfCraftApp) -> bool,
}

fn harness() -> H {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, PDF.to_vec()).unwrap();
            app.recent.extend((0..5).map(|n| pdfcraft_ui_egui::RecentFile {
                name: format!("{n}.pdf"),
                path: format!("/nowhere/{n}.pdf"),
                pages: 1,
                size: 0,
            }));
            app
        }
    });
    h.run_steps(4);
    h
}

/// Whether the Preferences window is on screen: its search field shows while it is open.
fn preferences_shown(h: &H) -> bool {
    h.query_by_role_and_label(egui::accesskit::Role::TextInput, "Search settings").is_some()
}

#[test]
fn preferences_opens_centred_inside_the_current_window() {
    let mut h = harness();
    // Exercise the desktop path, where a dialog may request its own OS window.
    h.ctx.set_embed_viewports(false);
    for size in [egui::vec2(1400.0, 900.0), egui::vec2(900.0, 650.0)] {
        h.set_size(size);
        h.run_steps(2);
        h.state_mut().open_preferences();
        h.run_steps(5);

        let dialog = h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Preferences").rect();
        let window = h.ctx.viewport_rect();
        assert!(window.contains_rect(dialog), "Preferences must fit in the window: {dialog:?} in {window:?}");
        assert!((dialog.center() - window.center()).length() < 3.0, "Preferences must open at the window centre: {dialog:?} in {window:?}");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!preferences_shown(&h));
    }
}

fn click(h: &mut H, label: &str) {
    // Preferences is one scrolling page: bring the row into view first.
    h.get_by(|node| !node.is_hidden() && node.role() != egui::accesskit::Role::Label && node.label().as_deref() == Some(label)).scroll_to_me();
    h.run_steps(3);
    h.get_by(|node| !node.is_hidden() && node.role() != egui::accesskit::Role::Label && node.label().as_deref() == Some(label)).click();
    h.run_steps(3);
}

/// Picks `option` of the choice row `row`: a short choice is a row of segments (a radio group), a long one a
/// drop-down whose options show once it opens.
fn choose(h: &mut H, row: &str, option: &str) {
    use egui::accesskit::Role;
    if h.query_by_role_and_label(Role::RadioGroup, row).is_some() {
        h.get_by_role_and_label(Role::RadioGroup, row).scroll_to_me();
        h.run_steps(3);
        h.get_by_role_and_label(Role::RadioGroup, row).get_by_label(option).click();
        h.run_steps(3);
    } else {
        click(h, row);
        click(h, option);
    }
}

/// Replaces the text of the field named `label` through the keyboard, as a user would.
fn type_into(h: &mut H, label: &str, text: &str) {
    let role = if label == "Recent files to keep" { egui::accesskit::Role::SpinButton } else { egui::accesskit::Role::TextInput };
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(role, label).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(role, label).type_text(text);
    h.run_steps(3);
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "default mode",
            page: "Documents and view",
            edit: |h| {
                // A choice row is a drop-down: its options show once it opens.
                choose(h, "Default workspace mode", "E-Sign");
            },
            applied: |a| a.default_mode == Mode::Sign,
        },
        Case {
            name: "layout and continuous on the active view",
            page: "Documents and view",
            edit: |h| {
                // A choice row is a drop-down: its options show once it opens.
                choose(h, "Default page display", "Two-page view");
                click(h, "Continuous scrolling");
            },
            applied: |a| {
                let v = &a.views[0].view;
                v.display == craft::pages::PageDisplay::TwoUp && v.continuous != crate::control::new_app().views.first().is_none_or(|_| true)
            },
        },
        Case {
            name: "units",
            page: "Documents and view",
            edit: |h| {
                choose(h, "Units", Unit::Centimetres.label());
            },
            applied: |a| a.units == Unit::Centimetres,
        },
        Case {
            name: "tools side and rail side",
            page: "General & Interface",
            edit: |h| {
                // Each side row is a drop-down of Left and Right.
                choose(h, "Tools panel side", "Right");
                choose(h, "Navigation rail side", "Left");
            },
            applied: |a| {
                let dock = side_panels::state(a);
                dock["tools_side"] == "right" && dock["rail_side"] == "left"
            },
        },
        Case {
            name: "animation effects",
            page: "General & Interface",
            edit: |h| {
                choose(h, "Animation effects", "Off");
            },
            applied: |a| a.animation_effects == MotionChoice::Off,
        },
        Case {
            name: "recent limit truncates",
            page: "General & Interface",
            edit: |h| type_into(h, "Recent files to keep", "2"),
            applied: |a| a.recent_limit == 2 && a.recent.len() == 2,
        },
        Case {
            name: "comment author",
            page: "Comment",
            edit: |h| type_into(h, "Name on new comments", "Ada"),
            applied: |a| a.comment_prefs.author == "Ada",
        },
        Case {
            name: "date format",
            page: "Fill & Sign",
            edit: |h| type_into(h, "Pattern", "dd.mm.yyyy"),
            applied: |a| a.session.date_format() == "dd.mm.yyyy",
        },
        Case { name: "javascript", page: "JavaScript", edit: |h| click(h, "Enable Acrobat JavaScript"), applied: |a| !a.session.javascript() },
    ]
}

fn edited(case: &Case) -> H {
    let mut h = harness();
    h.state_mut().open_preferences();
    h.run_steps(4);
    (case.edit)(&mut h);
    h
}

/// Opening Preferences on a page shows that page from its top, or as near as the end of the list lets it be, wherever
/// the window was scrolled to when it closed.
#[test]
fn opening_preferences_at_a_page_brings_it_into_view() {
    use craft::keymap::CommandRef;
    use egui::accesskit::Role;
    // The first row of each page.
    let pages = [
        ("appearance", "Appearance Mode"),
        ("comment", "Name on new comments"),
        ("documents", "Default workspace mode"),
        ("javascript", "Enable Acrobat JavaScript"),
        ("general", "Interface language"),
    ];
    let mut h = harness();
    h.set_size(egui::vec2(1440.0, 920.0));
    h.run_steps(2);
    let shows = |h: &H, row: &str| {
        let (top, bottom) = (h.get_by_label("Search settings").rect().bottom(), h.get_by_label("OK").rect().top());
        let at = h.get_by(|n| !n.is_hidden() && n.role() != Role::Label && n.label().as_deref() == Some(row)).rect();
        assert!(at.top() >= top && at.bottom() <= bottom, "{row} at {at:?} is shown between {top} and {bottom}");
        let last = row == "Enable Acrobat JavaScript";
        assert!(last || at.top() - top < bottom - at.bottom(), "{row} at {at:?} is in the upper half of {top} to {bottom}");
    };
    for (page, row) in pages {
        crate::support::fire_menu(&mut h, CommandRef::with_params("app.preferences", serde_json::json!({ "tab": page })));
        h.run_steps(10);
        shows(&h, row);
        click(&mut h, "OK");
        h.run_steps(3);
        assert!(!preferences_shown(&h));
    }
    // The page stays where the person scrolls it, at once.
    crate::support::fire_menu(&mut h, CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" })));
    h.run_steps(3);
    click(&mut h, "Enable Acrobat JavaScript");
    h.run_steps(20);
    shows(&h, "Enable Acrobat JavaScript");
}

/// The tops of the pieces of text `text` that show in the last frame.
fn painted(h: &H, text: &str) -> Vec<f32> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, text: &str, out: &mut Vec<f32>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, clip, text, out)),
            egui::Shape::Text(t) if t.galley.text() == text && clip.contains(t.visual_bounding_rect().center()) => out.push(t.pos.y),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|shape| walk(&shape.shape, shape.clip_rect, text, &mut out));
    out
}

/// Preferences opened on a page is seen first with that page in place: not at its top, nor on the way.
#[test]
fn preferences_opened_at_a_page_is_not_seen_moving_there() {
    use craft::keymap::CommandRef;
    let mut h = harness();
    h.set_size(egui::vec2(1440.0, 920.0));
    h.run_steps(2);
    crate::support::fire_menu(&mut h, CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" })));
    let mut seen = Vec::new();
    for _ in 0..20 {
        assert_eq!(painted(&h, "Interface language"), [0.0; 0], "the top of the window is not seen");
        seen.extend(painted(&h, "Appearance Mode"));
        h.run_steps(1);
    }
    let place = painted(&h, "Appearance Mode");
    assert_eq!(place.len(), 1);
    assert!(seen.len() >= 10 && seen.iter().all(|top| *top == place[0]), "the page keeps its place from when it is seen: {seen:?}");
}

#[test]
fn preference_rows_apply_live_and_survive_closing() {
    for case in cases() {
        let mut h = edited(&case);
        assert!((case.applied)(h.state()), "{} ({}): a row applies immediately", case.name, case.page);
        click(&mut h, "OK");
        h.run_steps(3);
        assert!(!preferences_shown(&h), "{}: OK closes the window", case.name);
        assert!((case.applied)(h.state()), "{}: OK keeps the change", case.name);

        let mut h = edited(&case);
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!preferences_shown(&h), "{}: Escape closes the window", case.name);
        assert!((case.applied)(h.state()), "{}: Escape keeps the change", case.name);
    }
}
