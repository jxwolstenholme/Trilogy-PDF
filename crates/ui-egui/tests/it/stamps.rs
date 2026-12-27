//! Add a stamp: the palette and placing stamps on the page.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_ui_egui::QuickTool;

#[test]
fn choosing_and_placing_stamps() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    h.get_by_label("Stamps");
    h.get_all_by_label("APPROVED").next().expect("dynamic approved").click();
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::Stamp(pdfcraft_engine::StampKind::DynApproved));
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let stamps: Vec<_> = doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").collect();
    assert_eq!(stamps.len(), 1);
    assert_eq!(s.quick_tool, QuickTool::Select, "back to selecting after one stamp");
}

#[test]
fn natural_image_stamps_keep_displayed_bounds_on_rotated_pages() {
    for degrees in [0, 90, 180, 270] {
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            {
                let mut app = crate::control::new_app();
                app.set_option(&egui::Context::default(), "language", "en").unwrap();
                app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
                let id = app.views[0].id;
                app.session.apply(id, pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees }).unwrap();
                app.set_option(&egui::Context::default(), "zoom", "100").unwrap();
                app
            }
        });
        h.run_steps(6);
        assert!(h.execute("comment.stamp"));
        let mut png = Vec::new();
        image::RgbImage::from_pixel(80, 40, image::Rgb([20, 120, 220]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "rectangle.png".into(), png);
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(2);
        let page = h.state().views[0].page_screen_rect(0).unwrap();
        let at = page.min + egui::vec2(page.width() * 0.5, page.height() * 0.6);
        h.hover_at(at);
        h.run_steps(1);
        h.drag_at(at);
        h.run_steps(1);
        h.drop_at(at);
        h.run_steps(4);
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        assert_eq!(app.quick_tool, QuickTool::Select);
        let stamp = doc.info.annotations.iter().find(|a| a.subtype == "Stamp").unwrap();
        let info = &doc.info.pages[0];
        let a = info.user_to_view(stamp.rect[0], stamp.rect[1]);
        let b = info.user_to_view(stamp.rect[2], stamp.rect[3]);
        assert!(((a[0] - b[0]).abs() - 80.0).abs() < 0.001, "rotation {degrees}: {a:?}, {b:?}");
        assert!(((a[1] - b[1]).abs() - 40.0).abs() < 0.001, "rotation {degrees}: {a:?}, {b:?}");
        assert_eq!(doc.can_undo(), Some("Add stamp"));
    }
}

#[test]
fn creating_placing_and_keeping_custom_stamps() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    // An image becomes a stamp: Create ▸ category and name.
    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "logo.png".into(), png);
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Create Custom Stamp");
    h.get_by_label("Category").click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_label("Category").type_text("Company");
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    h.get_by_label("Company").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Company");
    h.get_by_label("logo");
    // Place it.
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let stamps: Vec<_> = doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").collect();
    assert_eq!(stamps.len(), 1);
    let r = stamps[0].rect;
    assert!(((r[2] - r[0]) / (r[3] - r[1]) - 3.0).abs() < 0.05, "keeps the picture's shape: {r:?}");
    assert_eq!(doc.can_undo(), Some("Add stamp"));
    // The library is kept with the app's settings.
    let saved = s.settings_snapshot();
    let mut again = crate::control::new_app();
    again.set_option(&egui::Context::default(), "language", "en").unwrap();
    again.apply_settings(&saved);
    assert_eq!(again.custom_stamps.len(), 1);
    assert_eq!((again.custom_stamps[0].category.as_str(), again.custom_stamps[0].name.as_str()), ("Company", "logo"));
    assert_eq!(again.custom_stamps[0].data, s.custom_stamps[0].data);
}

#[test]
fn first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category() {
    if crate::support::skip_without_catalogs("first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category") {
        return;
    }
    use pdfcraft_ui_egui::i18n::{Lang, tr};
    let Some(romanian) = Lang::from_code("ro") else {
        eprintln!(
            "skipping first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category: Romanian interface language is not available"
        );
        return;
    };
    let expected = tr(romanian, "My stamps").to_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "ro").unwrap();
        app
    });
    h.run_steps(4);
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 8, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let create = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, category: Option<&str>| {
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "sample.png".into(), png.clone());
        h.run_steps(2);
        let id = h.state().dialogs.open_dialogs().last().expect("stamp dialog").id;
        if let Some(category) = category {
            h.state_mut().dialogs.set_json_field(&ctx, id, "category", serde_json::json!(category)).unwrap();
        }
        h.state_mut().dialogs.confirm_by_id(&ctx, id);
        h.run_steps(3);
    };
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[0].category, expected);
    h.set_option("language", "en").unwrap();
    h.run_steps(4);
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[1].category, expected, "the stored category is not translated again");
    create(&mut h, Some("Company"));
    h.set_option("language", "ro").unwrap();
    h.run_steps(4);
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[2].category, "Company");
    assert_eq!(h.state().custom_stamps[3].category, "Company", "the most recent explicit category wins");
}

/// A custom stamp with a line filled in when it is placed (#1741): chosen in the Create dialog,
/// kept in the library, and placed with the band under the picture.
#[test]
fn a_dynamic_custom_stamp_keeps_its_line_and_fills_it_in_when_placed() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app.set_option(&egui::Context::default(), "author", "Ada").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "logo.png".into(), png);
    h.run_steps(2);
    // The dialog's body scrolls; the check box may sit below the room it shows.
    h.get_by_label("Add a line filled in when the stamp is placed").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Add a line filled in when the stamp is placed").click();
    h.run_steps(2);

    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(h.state().custom_stamps[0].line.as_deref(), Some("By {name} at {time}, {date}"));
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let saved = s.session.save_bytes(s.views[0].id).unwrap();
    let pdf = pdfcraft_cos::Document::open(saved).unwrap();
    let line = pdf
        .scan_objects()
        .find_map(|(_, object)| match object.as_ref() {
            pdfcraft_cos::Object::Dict(dict) => dict.get(b"PCByLine").and_then(pdfcraft_cos::Object::as_string).map(pdfcraft_cos::PdfString::to_text),
            _ => None,
        })
        .expect("placed custom stamp stores PCByLine in the PDF");
    assert!(line.starts_with("By Ada at "), "expanded stamp line: {line:?}");
    assert!(
        !line.contains("{name}") && !line.contains("{date}") && !line.contains("{time}"),
        "the saved stamp line must not contain unexpanded placeholders: {line:?}"
    );

    let doc = s.session.get(s.views[0].id).unwrap();
    let r = doc.info.annotations.iter().find(|a| a.subtype == "Stamp").expect("placed").rect;
    let aspect = (r[2] - r[0]) / (r[3] - r[1]);
    // A band under the 3:1 picture (so less wide than 3:1), at least as wide as the picture.
    assert!(aspect > 3.0 * (1.0 - 0.22) - 0.05 && aspect < 3.0 - 0.05, "a band under the 3:1 picture: {r:?}");
    let mut again = crate::control::new_app();
    again.apply_settings(&s.settings_snapshot());
    assert_eq!(again.custom_stamps[0].line, s.custom_stamps[0].line, "kept with the library");
}

#[test]
fn enter_chooses_and_places_a_focused_custom_stamp() {
    enter_places_focused_stamp(true);
}

#[test]
fn enter_chooses_and_places_a_focused_builtin_stamp() {
    enter_places_focused_stamp(false);
}

fn enter_places_focused_stamp(custom: bool) {
    use crate::support::input::one_frame;

    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1600.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&cc.egui_ctx, "zoom", "100").unwrap();
        app
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);

    let (label, tool) = if custom {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "keyboard-stamp.png".into(), png);
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(2);
        ("keyboard-stamp", QuickTool::CustomStamp(0))
    } else {
        h.get_all_by_label("APPROVED").next().expect("built-in dynamic stamp").click();
        h.run_steps(2);
        ("APPROVED", QuickTool::Stamp(pdfcraft_engine::StampKind::DynApproved))
    };
    assert_eq!(h.state().quick_tool, tool);

    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let first = page.min + egui::vec2(page.width() * 0.35, page.height() * 0.85);
    let second = page.min + egui::vec2(page.width() * 0.68, page.height() * 0.85);
    let click = |h: &mut Harness<'_, pdfcraft_ui_egui::PdfCraftApp>, pos| {
        one_frame(h, [egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            one_frame(h, [egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
        }
        h.run_steps(4);
    };
    let stamp_count = |h: &Harness<'_, pdfcraft_ui_egui::PdfCraftApp>| {
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").count()
    };
    click(&mut h, first);
    assert_eq!(stamp_count(&h), 1, "the first stamp was placed");
    assert_eq!(h.state().quick_tool, QuickTool::Select, "placing once clears the stamp selection");

    let key = |h: &mut Harness<'_, pdfcraft_ui_egui::PdfCraftApp>, key| {
        for pressed in [true, false] {
            one_frame(h, [egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE }]);
        }
    };
    key(&mut h, egui::Key::F6);
    // Move the focus lead to the row without making the selection that pointer choice or arrows can make.
    h.get_all_by_label(label).next().unwrap().focus();
    h.run_steps(2);
    let parent = if custom { "Custom stamps" } else { "Stamps" };
    assert!(
        h.get_by_label(parent).is_focused() || h.get_all_by_label(label).next().unwrap().is_focused(),
        "the keyboard focus is in the stamp collection"
    );
    assert_eq!(h.state().quick_tool, QuickTool::Select, "focusing a row does not choose it");
    key(&mut h, egui::Key::Enter);
    let chosen = h.state().quick_tool;
    click(&mut h, second);

    assert_eq!((chosen, stamp_count(&h)), (tool, 2), "Enter chooses the focused stamp and the next page click places it");
    assert_eq!(h.state().quick_tool, QuickTool::Select);
}

#[test]
fn custom_stamp_creation_refuses_restricted_pdfs_but_keeps_unrestricted_pdfs_and_images() {
    use crate::support::{dialog_open, shown_notice};
    use egui_kittest::kittest::Queryable;

    let source = crate::editing::encrypted(crate::support::fixtures::pdf_pages(1), pdfcraft_cos::Algorithm::Aes256, "", "owner", -1 ^ 0b1_0000);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "destination.pdf", None, crate::support::fixtures::pdf_pages(1)).unwrap();
        app
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "restricted.pdf".into(), source);
    h.run_steps(2);
    assert!(h.state().custom_stamps.is_empty(), "a restricted PDF cannot enter the stamp library");
    assert!(!dialog_open(&h), "refusal happens before the Create Custom Stamp dialog opens");
    let notice = shown_notice(&h).expect("the user is told why this file cannot be a custom stamp");
    assert!(notice.contains("restricted.pdf"), "the notice names the source: {notice}");
    assert!(notice.to_lowercase().contains("security settings don't allow copying pages"), "the notice gives the placement restriction: {notice}");

    let add = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, name: &str, bytes: Vec<u8>| {
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, name.into(), bytes);
        h.run_steps(2);
        h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Create Custom Stamp");
        h.get_by_label("OK").click();
        h.run_steps(2);
    };

    add(&mut h, "allowed.pdf", crate::support::fixtures::pdf_pages(1));
    assert_eq!(h.state().custom_stamps.len(), 1, "an unrestricted PDF still reaches the library");

    let mut png = Vec::new();
    image::RgbImage::from_pixel(24, 12, image::Rgb([40, 100, 180])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    add(&mut h, "image.png", png);
    assert_eq!(h.state().custom_stamps.len(), 2, "an image still reaches the library");
}

/// The stamps palette open over a document, with `author` in Preferences and pickers answering `picks`.
fn palette(author: &'static str, picks: Vec<craft::host::Picked>) -> Harness<'static, pdfcraft_ui_egui::PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1440.0, 920.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::app_with_files(std::sync::Arc::new(craft::host::ScriptedFiles::answering(picks)));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "author", author).unwrap();
        app
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(3);
    h
}

/// Optional visual evidence, kept outside the repository by whoever runs the test.
fn shot(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, name: &str) {
    if let Ok(dir) = std::env::var("PDFCRAFT_STAMP_SHOTS") {
        h.render().unwrap().save(std::path::Path::new(&dir).join(name)).unwrap();
    }
}

/// Click the middle of the page, and return the text and line the placed stamp was saved with.
fn place(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>) -> (Option<String>, Option<String>) {
    let at = h.state().views[0].page_screen_rect(0).unwrap().center();
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(4);
    let app = h.state();
    let pdf = pdfcraft_cos::Document::open(app.session.save_bytes(app.views[0].id).unwrap()).unwrap();
    let stamp = pdf.scan_objects().find_map(|(_, o)| o.as_dict().filter(|d| d.name(b"Subtype") == Some(b"Stamp")).cloned()).expect("placed");
    let text = |key: &[u8]| stamp.get(key).and_then(pdfcraft_cos::Object::as_string).map(pdfcraft_cos::PdfString::to_text);
    (text(b"PCStampWords"), text(b"PCByLine"))
}

/// Run frames until a background job's answer shows as `seen`.
fn wait(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, seen: impl Fn(&pdfcraft_ui_egui::PdfCraftApp) -> bool) {
    for _ in 0..200 {
        h.run_steps(1);
        if seen(h.state()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the job never finished");
}

#[test]
fn a_company_stamp_is_chosen_from_its_group_and_signed() {
    let mut h = palette("Zoë Müller", vec![]);
    for label in ["APPROVED", "APPROVED WITH COMMENTS", "REVISE AND RESUBMIT", "FOR INFORMATION", "SUPERSEDED", "DRAFT", "RECEIVED", "PAID"] {
        h.get_by_label(&format!("{label}, Trilogy"));
    }
    h.get_by_label("Stamps are signed as Zoë Müller.");
    shot(&mut h, "palette.png");
    h.get_by_label("REVISE AND RESUBMIT, Trilogy").click();
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::Stamp(pdfcraft_engine::StampKind::TrilogyRevise));
    let (_, line) = place(&mut h);
    assert!(line.unwrap().starts_with("By Zoë Müller at "));
    shot(&mut h, "placed.png");
}

#[test]
fn without_a_name_the_palette_says_so_and_opens_where_to_set_it() {
    for author in [" ", "Guest"] {
        no_name_is_said_and_can_be_set(author);
    }
}

/// `author` is what the app has when no one gave a name.
fn no_name_is_said_and_can_be_set(author: &'static str) {
    let mut h = palette(author, vec![]);
    h.get_by_label("No name is set, so stamps show only the date and time.");
    shot(&mut h, "no-name.png");
    h.get_by_label("PAID, Trilogy").click();
    h.run_steps(2);
    let (_, line) = place(&mut h);
    let line = line.unwrap();
    assert!(!line.starts_with("By") && line.contains(':'), "the date and time alone: {line:?}");
    h.get_by_label("Set your name…").click();
    h.run_steps(8);
    name_field_is_in_view_with_the_focus(&mut h, "name-field.png");
    // The field takes what is typed at once.
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Name on new comments").type_text("Ada");
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    h.get_by_label_contains("Ada.");
}

/// The field is inside the part of Preferences that scrolls, whole, and has the keyboard focus.
fn name_field_is_in_view_with_the_focus(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, name: &str) {
    shot(h, name);
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Name on new comments");
    assert!(field.is_focused(), "the name field has the focus");
    let (at, top, bottom) = (field.rect(), h.get_by_label("Search settings").rect().bottom(), h.get_by_label("OK").rect().top());
    assert!(at.top() >= top && at.bottom() <= bottom, "the field at {at:?} is shown between {top} and {bottom}");
    // Its page is brought to the top, rather than the field to the nearest edge as the focus alone would.
    assert!(at.top() - top < bottom - at.bottom(), "the field at {at:?} is in the upper half of {top} to {bottom}");
}

#[test]
fn change_name_goes_to_the_field_even_with_preferences_searched_or_opened_before() {
    let mut h = palette("Ada", vec![]);
    h.get_by_label("Change name…").click();
    h.run_steps(8);
    name_field_is_in_view_with_the_focus(&mut h, "change-name.png");
    // Focus stays where the person puts it afterwards.
    h.get_by_label("Search settings").click();
    h.run_steps(3);
    h.get_by_label("Search settings").type_text("language");
    h.run_steps(4);
    assert!(h.query_by_label("Name on new comments").is_none(), "searching still filters the rows");
    h.get_by_label("OK").click();
    h.run_steps(3);
    h.get_by_label("Change name…").click();
    h.run_steps(8);
    name_field_is_in_view_with_the_focus(&mut h, "change-name-again.png");
}

#[test]
fn a_name_the_stamps_cannot_print_is_warned_about_before_placing() {
    let h = palette("Łukasz Żółć", vec![]);
    assert!(h.query_by_label_contains("can't print").is_none(), "these letters print");
    let mut h = palette("ნინო Ada", vec![]);
    let warned = h.get_by_label_contains("can't print");
    let said = warned.accesskit_node().label().unwrap_or_default();
    assert!(said.contains("ნიო") && !said.contains("Ada"), "names the letters: {said}");
    shot(&mut h, "letters.png");
}

#[test]
fn a_picture_with_too_many_pixels_is_refused_with_the_reason() {
    let mut png = Vec::new();
    image::RgbImage::new(1, 1).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    // The header claims a size the file doesn't have, as a hostile one would.
    png[16..24].copy_from_slice(&[0, 0, 0x4e, 0x20, 0, 0, 0x4e, 0x20]);
    let mut h = palette("Ada", vec![]);
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "plan.png".into(), png);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(egui::accesskit::Role::Dialog, "Create Custom Stamp").is_none());
    assert!(h.query_all_by_label_contains("20000 × 20000 pixels").next().is_some());
}

#[test]
fn a_library_with_a_stamp_that_cannot_be_shared_saves_the_rest_and_names_it() {
    use craft::host::Picked;
    use pdfcraft_engine::company_stamps::{CustomStamp, StampWords, read_set_file};
    let dir = std::env::temp_dir().join(format!("pdfcraft-ui-stamp-set-part-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let set = dir.join("set.json");
    let mut h = palette("Ada", vec![Picked::Saved { path: set.clone(), file_type: None }]);
    let words = StampWords { words: "Checked".into(), color: [0.0; 3], name: true, date: true, time: true };
    let good = CustomStamp::from_words("Site", words).unwrap();
    let broken = CustomStamp { name: "Old logo".into(), words: None, file: "logo.png".into(), data: std::sync::Arc::new(vec![7; 9]), ..good.clone() };
    h.state_mut().custom_stamps = vec![broken.clone(), good.clone()];
    assert!(h.execute("comment.stamp.save_set"));
    for _ in 0..200 {
        h.run_steps(1);
        if h.query_all_by_label_contains("Old logo").any(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Saved 1 stamp"))) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(read_set_file(&set).unwrap().unwrap(), std::slice::from_ref(&good));
    assert!(h.query_all_by_label_contains("Saved 1 stamp").next().is_some());
    assert_eq!(h.state().custom_stamps, [broken, good], "the person's own stamps stay as they were");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_stamp_is_made_from_words_kept_and_placed() {
    let mut h = palette("Ada", vec![]);
    for _ in 0..2 {
        h.get_by_label("Create stamp from words…").scroll_to_me();
        h.run_steps(3);
        h.get_by_label("Create stamp from words…").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Create Stamp from Words");
        h.get_by_label("Words").click();
        h.run_steps(1);
        h.get_by_label("Words").type_text("Vérifié sur site");
        h.run_steps(2);
        h.get_by_label("Add the time").scroll_to_me();
        h.run_steps(3);
        h.get_by_label("Add the time").click();
        h.run_steps(2);
        shot(&mut h, "words.png");
        h.get_by_label("OK").click();
        h.run_steps(3);
        // The same stamp made again is the one already there.
        assert_eq!(h.state().custom_stamps.len(), 1);
        assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    }
    let (words, line) = place(&mut h);
    assert_eq!(words.as_deref(), Some("Vérifié sur site"));
    let line = line.unwrap();
    assert!(line.starts_with("By Ada, ") && !line.contains(':'), "no time: {line:?}");
    let saved = h.state().settings_snapshot();
    let mut again = crate::control::new_app();
    again.apply_settings(&saved);
    assert_eq!(again.custom_stamps, h.state().custom_stamps, "kept with the settings");
}

#[test]
fn a_stamp_set_goes_to_a_colleague_and_a_bad_file_changes_nothing() {
    use craft::host::Picked;
    let dir = std::env::temp_dir().join(format!("pdfcraft-ui-stamp-set-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (set, bad) = (dir.join("set.json"), dir.join("bad.json"));
    std::fs::write(&bad, b"{\"trilogy_stamp_set\":1,\"stamps\":[").unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();

    let mut mine = palette("Ada", vec![Picked::Saved { path: set.clone(), file_type: None }]);
    let ctx = mine.ctx.clone();
    mine.state_mut().start_custom_stamp(&ctx, "logo.png".into(), png);
    mine.run_steps(3);
    mine.get_by_label("OK").click();
    mine.run_steps(3);
    mine.get_by_label("Save stamp set…").scroll_to_me();
    mine.run_steps(3);
    shot(&mut mine, "sets.png");
    mine.get_by_label("Save stamp set…").click();
    wait(&mut mine, |_| set.exists());

    let picks = [&set, &set, &bad].map(|p| Picked::Paths(vec![p.clone()])).to_vec();
    let mut theirs = palette("Grace", picks);
    assert!(theirs.execute("comment.stamp.load_set"));
    wait(&mut theirs, |app| !app.custom_stamps.is_empty());
    assert_eq!(theirs.state().custom_stamps, mine.state().custom_stamps);
    for notice in ["You already have every stamp in that set", "No stamps were loaded. That stamp set is damaged."] {
        assert!(theirs.execute("comment.stamp.load_set"));
        for _ in 0..200 {
            theirs.run_steps(1);
            if theirs.query_all_by_label_contains(notice).next().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(theirs.query_all_by_label_contains(notice).next().is_some(), "says {notice:?}");
        assert_eq!(theirs.state().custom_stamps, mine.state().custom_stamps);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
