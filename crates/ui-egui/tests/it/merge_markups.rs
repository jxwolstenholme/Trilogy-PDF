//! Merge marked-up copies: the window over the open drawing, with copies from files and from other tabs.

use craft::host::{Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use pdfcraft_testkit::Pdf;
use pdfcraft_ui_egui::PdfCraftApp;

use crate::pickers::{Rig, press, rig};
use crate::support::AppHarness as _;

/// A copy of `pages` pages (of the size [`rig`]'s drawings have) with a note on the first by each of `people`.
fn copy(pages: usize, people: &[&str]) -> Vec<u8> {
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + i)).collect();
    let notes: String = (0..people.len()).map(|i| format!("{} 0 R ", 3 + pages + i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {pages} /MediaBox [0 0 200 300] >>"))
        .obj(format!("<< /Type /Page /Parent 2 0 R /Annots [{notes}] >>"))
        .objs(vec!["<< /Type /Page /Parent 2 0 R >>"; pages - 1]);
    for (i, who) in people.iter().enumerate() {
        let x = 10 + 40 * i;
        pdf = pdf.obj(format!(
            "<< /Type /Annot /Subtype /Text /Rect [{x} 10 {} 30] /T ({who}) /NM ({who}-{i}) /Contents (by {who}) /C [1 1 0] /P 3 0 R >>",
            x + 20
        ));
    }
    pdf.build()
}

/// The window open over a one-page drawing, with `files` added to it.
fn window(files: &[(&str, Vec<u8>)]) -> Rig {
    let scripted = files.iter().fold(ScriptedFiles::held(), |s, (name, bytes)| s.with_file(*name, bytes.clone()));
    add_to(rig(&[1], scripted), files)
}

/// The window open over the drawing `h` shows, with `files` added to it.
fn add_to(mut h: Rig, files: &[(&str, Vec<u8>)]) -> Rig {
    assert!(h.execute("comment.merge"));
    h.steps(3);
    h.get_by_role_and_label(Role::Dialog, "Merge Marked-up Copies");
    press(&mut h, "Add files…");
    h.answer(Picked::Paths(files.iter().map(|(name, _)| (*name).into()).collect()));
    h.steps(4);
    h
}

fn authors(app: &PdfCraftApp) -> Vec<String> {
    let doc = app.session.get(app.views[0].id).unwrap();
    let mut names: Vec<String> = doc.info.annotations.iter().filter_map(|a| a.author.clone()).collect();
    names.sort();
    names
}

fn says(h: &Rig, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Saves the window in `PDFCRAFT_SHOTS`, to look at, when that is set.
fn shot(h: &mut Rig, name: &str) {
    if let Ok(dir) = std::env::var("PDFCRAFT_SHOTS") {
        h.h.render().unwrap().save(std::path::Path::new(&dir).join(name)).unwrap();
    }
}

fn can_merge(h: &Rig) -> bool {
    !h.get_all_by_role_and_label(Role::Button, "Merge").last().unwrap().accesskit_node().is_disabled()
}

#[test]
fn copies_are_counted_then_merged_in_one_undo_step() {
    let mut h = window(&[("/copies/ana.pdf", copy(1, &["Ana", "Ana"])), ("/copies/ben.pdf", copy(1, &["Ben"]))]);
    assert!(says(&h, "Ana: 2 comments") && says(&h, "Ben: 1 comment"), "whose comments each copy has");
    assert!(says(&h, "3 comments will be added"));
    assert!(authors(h.state()).is_empty(), "nothing is added before Merge");
    press(&mut h, "Merge");
    h.steps(2);
    assert_eq!(authors(h.state()), ["Ana", "Ana", "Ben"]);
    assert!(says(&h, "3 comments were added"));
    press(&mut h, "Close");
    assert!(h.execute("edit.undo"));
    h.steps(2);
    assert!(authors(h.state()).is_empty(), "one undo takes all of it out");
    assert!(h.execute("edit.redo"));
    h.steps(2);
    // The same copy again has nothing to add.
    assert!(h.execute("comment.merge"));
    h.steps(2);
    press(&mut h, "Add files…");
    h.answer(Picked::Paths(vec!["/copies/ana.pdf".into()]));
    h.steps(4);
    assert!(says(&h, "2 are already there") && !can_merge(&h));
}

#[test]
fn a_copy_with_other_pages_waits_for_the_persons_word() {
    let mut h = window(&[("/copies/long.pdf", copy(2, &["Ana"]))]);
    assert!(says(&h, "Number of pages") && !can_merge(&h), "flagged, and held back");
    assert!(says(&h, "It will be left out unless you tick this"));
    shot(&mut h, "merge-held.png");
    h.get_by_role_and_label(Role::CheckBox, "It will be left out unless you tick this: merge long.pdf all the same").click();
    h.steps(4);
    assert!(can_merge(&h) && !says(&h, "It will be left out"));
    h.get_by_role_and_label(Role::CheckBox, "Merge long.pdf all the same");
    press(&mut h, "Merge");
    h.steps(2);
    assert_eq!(authors(h.state()), ["Ana"]);
}

/// Of several copies in a list that scrolls, each says beside its own tick that it is left out.
#[test]
fn each_copy_that_is_left_out_says_so_in_its_own_tick_and_keeps_the_keyboard() {
    let names: Vec<String> = (0..6).map(|i| format!("/copies/level-{i}.pdf")).collect();
    let files: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (n.as_str(), copy(2, &["Ana"]))).collect();
    let mut h = window(&files);
    shot(&mut h, "merge-held-many.png");
    for i in 0..files.len() {
        h.get_by_role_and_label(Role::CheckBox, &format!("It will be left out unless you tick this: merge level-{i}.pdf all the same"));
    }
    h.get_by_role_and_label(Role::CheckBox, "It will be left out unless you tick this: merge level-0.pdf all the same").focus();
    h.steps(2);
    h.key_press(egui::Key::Space);
    h.steps(4);
    let ticked = h.get_by_role_and_label(Role::CheckBox, "Merge level-0.pdf all the same");
    assert!(ticked.is_focused(), "its new words don't lose it the keyboard");
    assert!(can_merge(&h) && says(&h, "merge level-1.pdf all the same"));
}

#[test]
fn a_long_file_name_wraps_and_does_not_widen_the_window() {
    let wide = |name: &str| {
        let path = format!("/copies/{name}.pdf");
        let mut h = window(&[(path.as_str(), copy(2, &["Ana"]))]);
        shot(&mut h, &format!("merge-name-{}.png", name.len()));
        let window = h.get_by_role_and_label(Role::Dialog, "Merge Marked-up Copies").rect();
        let label = format!("It will be left out unless you tick this: merge {name}.pdf all the same");
        let tick = h.get_by_role_and_label(Role::CheckBox, &label);
        assert!(window.contains_rect(tick.rect()), "{:?} in {window:?}", tick.rect());
        tick.focus();
        h.steps(2);
        h.key_press(egui::Key::Space);
        h.steps(4);
        let label = format!("Merge {name}.pdf all the same");
        let ticked = h.get_by_role_and_label(Role::CheckBox, &label);
        assert!(ticked.is_focused() && can_merge(&h), "{name}");
        window.width()
    };
    let short = wide("a");
    for name in ["Riverside Quarter Block B ground floor general arrangement marked up by Ana for coordination".to_owned(), "x".repeat(90)] {
        let width = wide(&name);
        assert!(width <= short + 1.0, "{width} for {name}, {short} for a short one");
    }
}

/// A drawing of one page for each of `sheets`, which are its words, with a note by `who` on the first.
fn set(who: &str, sheets: &[&str]) -> Vec<u8> {
    let n = sheets.len();
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 5 + 2 * i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {n} /MediaBox [0 0 200 300] /Resources << /Font << /F1 3 0 R >> >> >>"))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .obj(format!("<< /Type /Annot /Subtype /Text /Rect [10 10 30 30] /T ({who}) /Contents (by {who}) >>"));
    for (i, words) in sheets.iter().enumerate() {
        let notes = if i == 0 { "/Annots [4 0 R]" } else { "" };
        let content = format!("BT /F1 12 Tf 20 100 Td ({words}) Tj ET");
        pdf = pdf
            .obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R {notes} >>", 6 + 2 * i))
            .obj(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    pdf.build()
}

#[test]
fn a_copy_of_other_sheets_and_one_with_reordered_sheets_are_told_apart() {
    const PLAN: &str = "A-101 ground floor plan";
    const ROOF: &str = "A-109 roof drainage layout";
    let files = [
        ("/copies/turned.pdf", set("Ana", &[ROOF, PLAN])),
        ("/copies/other.pdf", set("Ben", &["E-201 lighting level two", ROOF])),
        ("/copies/good.pdf", set("Cat", &[PLAN, ROOF])),
    ];
    let scripted = files.iter().fold(ScriptedFiles::held(), |s, (name, bytes)| s.with_file(*name, bytes.clone()));
    let mut h = rig(&[1], scripted);
    h.h.state_mut().open_bytes(&egui::Context::default(), "plan.pdf", None, set("Owner", &[PLAN, ROOF])).unwrap();
    let last = h.state().views.len() - 1;
    h.h.state_mut().active = Some(last);
    h.steps(2);
    let mut h = add_to(h, &files);
    shot(&mut h, "merge-doubts.png");
    for told in ["The pages of this copy look reordered", "This may be a copy of another drawing"] {
        let lines: Vec<String> = h.query_all_by_label_contains(told).filter_map(|n| n.accesskit_node().label()).collect();
        assert_eq!(lines.len(), 1, "{told}: of one copy alone: {lines:?}");
        assert!(lines[0].contains(": 1."), "it names the page: {lines:?}");
    }
    assert!(can_merge(&h), "it warns and doesn't stop anybody");
    press(&mut h, "Merge");
    h.steps(2);
    assert!(says(&h, "turned.pdf: The pages of this copy look reordered") && says(&h, "other.pdf: This may be a copy of another drawing"));
}

#[test]
fn a_damaged_copy_says_that_comments_may_be_missing() {
    let whole = copy(1, &["Ana", "Ben"]);
    // Cut after Ana's note: Ben's is still in the page's list.
    let cut = whole.windows(3).enumerate().filter(|(_, w)| w == b"obj").map(|(i, _)| i).nth(7).unwrap() + 3;
    let mut h = window(&[("/copies/cut.pdf", whole[..cut].to_vec()), ("/copies/whole.pdf", copy(1, &["Cat"]))]);
    assert_eq!(h.query_all_by_label_contains("This copy is damaged").count(), 1, "of the damaged one alone");
    assert!(says(&h, "1 can't be brought in"));
    shot(&mut h, "merge-damaged.png");
    press(&mut h, "Merge");
    h.steps(2);
    assert_eq!(authors(h.state()), ["Ana", "Cat"]);
    assert!(says(&h, "cut.pdf: This copy is damaged"));
}

#[test]
fn a_signature_that_a_merge_breaks_is_told_beside_the_button_and_only_then() {
    let copies = [("/copies/ana.pdf", copy(1, &["Ana"]))];
    let scripted = || copies.iter().fold(ScriptedFiles::held(), |s, (name, bytes)| s.with_file(*name, bytes.clone()));
    for (certify, breaks) in [(None, false), (Some(1), true)] {
        let mut h = rig(&[1], scripted());
        let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
        let id = pdfcraft_engine::sign::pkcs12::open(&p12, "test").unwrap();
        let options = pdfcraft_engine::SignOptions { page: 0, rect: Some([20.0, 20.0, 160.0, 50.0]), certify, ..Default::default() };
        let app = h.h.state_mut();
        let signed = app.session.sign(app.views[0].id, &id, options).unwrap();
        app.open_bytes(&egui::Context::default(), "signed.pdf", None, signed.to_vec()).unwrap();
        app.active = Some(app.views.len() - 1);
        h.steps(2);
        let h = &mut add_to(h, &copies);
        assert!(can_merge(h), "it warns and doesn't stop anybody");
        let warned = h.query_all_by_label_contains("Merging makes the signature invalid").next().map(|n| n.rect());
        assert_eq!(warned.is_some(), breaks, "certified {certify:?}");
        if let Some(at) = warned {
            let button = h.get_all_by_role_and_label(Role::Button, "Merge").last().unwrap().rect();
            assert!((at.center().y - button.center().y).abs() < 60.0, "{at:?} and {button:?}");
            shot(h, "merge-signed.png");
        }
    }
}

#[test]
fn a_colour_for_each_person_is_off_at_first_and_lists_who_has_which() {
    let mut h = window(&[("/copies/both.pdf", copy(1, &["Ana", "Ben"]))]);
    assert!(!says(&h, "Colour of Ana"), "off at first");
    h.get_by_role_and_label(Role::CheckBox, "A colour for each person").click();
    h.steps(4);
    assert!(says(&h, "Colour of Ana") && says(&h, "Colour of Ben"));
    shot(&mut h, "merge-before.png");
    press(&mut h, "Merge");
    h.steps(2);
    shot(&mut h, "merge-after.png");
    let app = h.state();
    let colours: Vec<_> = app.session.get(app.views[0].id).unwrap().info.annotations.iter().map(|a| a.color).collect();
    assert!(colours.len() == 2 && colours[0] != colours[1], "{colours:?}");
}

#[test]
fn an_unreadable_copy_says_why_and_the_rest_still_merge() {
    let mut h = window(&[("/copies/broken.pdf", b"not a PDF".to_vec()), ("/copies/ana.pdf", copy(1, &["Ana"]))]);
    assert!(says(&h, "This copy can't be merged"));
    press(&mut h, "Merge");
    h.steps(2);
    assert_eq!(authors(h.state()), ["Ana"]);
    assert!(says(&h, "broken.pdf was not merged"));
}

#[test]
fn copies_open_in_other_tabs_are_offered_unticked() {
    let mut h = rig(&[1], ScriptedFiles::held());
    h.h.state_mut().open_bytes(&egui::Context::default(), "ana.pdf", None, copy(1, &["Ana"])).unwrap();
    h.h.state_mut().active = Some(0);
    h.steps(2);
    assert!(h.execute("comment.merge"));
    h.steps(3);
    assert!(!can_merge(&h), "nothing is chosen yet");
    h.get_by_role_and_label(Role::CheckBox, "ana.pdf").click();
    h.steps(4);
    press(&mut h, "Merge");
    h.steps(2);
    assert_eq!(authors(h.state()), ["Ana"]);
}

#[test]
fn merge_stays_on_screen_with_many_copies_and_many_people() {
    let people: Vec<String> = (0..40).map(|i| format!("Person {i}")).collect();
    let people: Vec<&str> = people.iter().map(String::as_str).collect();
    let names: Vec<String> = (0..20).map(|i| format!("/copies/{i}.pdf")).collect();
    let files: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (n.as_str(), copy(1, &people))).collect();
    let mut h = window(&files);
    h.get_by_role_and_label(Role::CheckBox, "A colour for each person").click();
    h.steps(4);
    shot(&mut h, "merge-many.png");
    let button = h.get_all_by_role_and_label(Role::Button, "Merge").last().unwrap().rect();
    assert!(h.ctx.content_rect().contains_rect(button), "{button:?}");
}
