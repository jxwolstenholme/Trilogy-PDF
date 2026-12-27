//! Compare drawing sets in the real shell (egui_kittest): two sets chosen, their matches corrected, the comparison run
//! in the background, stopped, and opened.

use std::sync::Arc;

use craft::host::{ManualJobs, Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_testkit::Pdf;
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support::{self, AppHarness as _};

fn sheet(number: &str, extra: &str) -> Vec<u8> {
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 400] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
        .stream("", format!("20 20 200 300 re S {extra} BT /F1 7 Tf 400 60 Td (DRAWING NUMBER) Tj 0 -20 Td ({number}) Tj ET"))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .build()
}

struct Shell {
    h: Harness<'static, PdfCraftApp>,
    jobs: Arc<ManualJobs>,
    files: Arc<ScriptedFiles>,
    dir: std::path::PathBuf,
}

impl Shell {
    /// The app with no document open, and a folder of its own to pick files from.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pdfcraft-sets-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (jobs, files) = (Arc::new(ManualJobs::default()), Arc::new(ScriptedFiles::default()));
        let app = support::test_app(support::host_with(jobs.clone(), files.clone()));
        let mut h = Harness::builder().with_size(egui::vec2(1500.0, 1100.0)).build_eframe(move |cc| {
            support::install_runtime(&cc.egui_ctx);
            let mut app = app;
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        });
        h.run_steps(4);
        Self { h, jobs, files, dir }
    }

    fn press(&mut self, label: &str) {
        self.h.get_by_role_and_label(Role::Button, label).click_accesskit();
        self.h.run_steps(3);
    }

    /// Answers the picker `button` opens with `sheets`, written to disk.
    fn choose(&mut self, button: &str, sheets: &[(&str, Vec<u8>)]) {
        let paths = sheets.iter().map(|(name, bytes)| {
            let path = self.dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        });
        self.files.queue(Picked::Paths(paths.collect()));
        self.press(button);
        self.h.run_steps(2);
    }

    fn run_jobs(&mut self) {
        self.jobs.run_all();
        self.h.run_steps(4);
    }

    /// Both sets chosen and read, with the matches shown.
    fn read(name: &str) -> Self {
        let mut s = Self::new(name);
        assert!(s.h.execute("doc.overlay_sets"), "it needs no open document");
        s.h.run_steps(2);
        assert!(s.h.get_by_role_and_label(Role::Button, "Read Sheets").accesskit_node().is_disabled(), "nothing to read yet");
        s.choose("Choose old set…", &[("o1.pdf", sheet("A-101", "")), ("o2.pdf", sheet("A-102", ""))]);
        s.choose("Choose new set…", &[("n1.pdf", sheet("A-102", "50 50 3 3 re f")), ("n2.pdf", sheet("A-201", ""))]);
        s.press("Read Sheets");
        assert!(s.h.state().active_ids().is_none());
        s.run_jobs();
        s.h.get_by_role_and_label(Role::Dialog, "Check the Matches");
        s
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Saves a picture of the window in the folder `SETS_SHOT` names, to look at.
fn shot(s: &mut Shell, name: &str) {
    if let Some(folder) = std::env::var_os("SETS_SHOT") {
        s.h.render().unwrap().save(std::path::Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }
}

fn pages(s: &Shell) -> usize {
    let (_, id) = s.h.state().active_ids().expect("the comparison opened");
    s.h.state().session.get(id).unwrap().info.pages.len()
}

#[test]
fn sets_are_chosen_matched_compared_and_opened() {
    let mut s = Shell::read("compare");
    s.h.get_by_label_contains("Only in the old set: 1");
    s.press("Compare");
    s.run_jobs();
    assert_eq!(pages(&s), 2, "the summary and the one pair");
    let (_, id) = s.h.state().active_ids().unwrap();
    let marks: Vec<String> = s.h.state().session.get(id).unwrap().info.outline.iter().map(|o| o.title.clone()).collect();
    assert_eq!(marks, ["Summary", "A-102"]);
    assert_eq!(support::right(s.h.state()), Some(pdfcraft_ui_egui::RightPanel::Bookmarks));
    let said = support::shown_notice(&s.h).expect("a notice");
    shot(&mut s, "result");
    assert!(said.contains("Changed: 1") && said.contains("Added: 1") && said.contains("Removed: 1"), "{said}");
}

#[test]
fn a_renumbered_sheet_is_matched_by_hand_and_another_left_out() {
    let mut s = Shell::read("match");
    s.h.get_by_role_and_label(Role::ListItem, "A-101 - o1.pdf, page 1").click_accesskit();
    s.h.run_steps(2);
    assert!(s.h.get_by_role_and_label(Role::ComboBox, "Old sheet:").accesskit_node().is_disabled(), "it can only be given a partner");
    s.h.get_by_role_and_label(Role::ComboBox, "New sheet:").click_accesskit();
    s.h.run_steps(3);
    s.h.get_by_role_and_label(Role::ListBoxOption, "A-201 - n2.pdf, page 1").click_accesskit();
    s.h.run_steps(3);
    s.h.get_by_label_contains("Matched: 2");
    s.h.get_by_role_and_label(Role::ListItem, "A-102 - o2.pdf, page 1").click_accesskit();
    s.h.run_steps(2);
    s.h.get_by_role_and_label(Role::CheckBox, "Include in the comparison").click_accesskit();
    s.h.run_steps(2);
    s.press("Compare");
    s.run_jobs();
    assert_eq!(pages(&s), 2, "the summary and the pair made by hand");
    let said = support::shown_notice(&s.h).expect("a notice");
    assert!(said.contains("Left out: 1"), "{said}");
}

#[test]
fn a_number_on_two_sheets_is_pointed_out_and_not_matched() {
    let mut s = Shell::new("twice");
    assert!(s.h.execute("doc.overlay_sets"));
    s.h.run_steps(2);
    s.choose("Choose old set…", &[("o1.pdf", sheet("A-101", ""))]);
    s.choose("Choose new set…", &[("n1.pdf", sheet("A-101", "")), ("n2.pdf", sheet("A-101", ""))]);
    shot(&mut s, "choose");
    s.press("Read Sheets");
    s.run_jobs();
    s.h.get_by_label_contains("Matched: 0");
    s.h.get_by_label_contains("To check: 3");
    assert!(s.h.query_all_by_label_contains("More than one sheet has this number").next().is_some());
    // The names and the notes can be read: the list takes the dialog's width.
    let dialog = s.h.get_by_role_and_label(Role::Dialog, "Check the Matches").rect();
    let row = s.h.get_by_role_and_label(Role::ListItem, "A-101 - o1.pdf, page 1").rect();
    assert!(row.width() > dialog.width() * 0.85, "{row:?} in {dialog:?}");
    shot(&mut s, "pairs");
}

#[test]
fn reading_or_comparing_can_be_cancelled_and_leaves_nothing() {
    let mut s = Shell::read("cancel");
    s.press("Compare");
    s.press("Cancel");
    s.run_jobs();
    assert!(s.h.state().active_ids().is_none() && !support::dialog_open(&s.h));
    assert!(support::shown_notice(&s.h).is_some_and(|n| n.contains("cancelled")));
    assert!(s.h.execute("doc.overlay_sets"), "and it can start again");
}

#[test]
fn files_that_cannot_be_read_are_named_before_anything_is_compared() {
    let mut s = Shell::new("unread");
    assert!(s.h.execute("doc.overlay_sets"));
    s.h.run_steps(2);
    s.choose("Choose old set…", &[("o1.pdf", sheet("A-101", "")), ("broken.pdf", b"no PDF".to_vec())]);
    s.choose("Choose new set…", &[("n1.pdf", sheet("A-101", ""))]);
    s.press("Read Sheets");
    s.run_jobs();
    s.h.get_by_label_contains("broken.pdf");
    s.press("Compare");
    s.run_jobs();
    assert!(support::shown_notice(&s.h).is_some_and(|n| n.contains("Unchanged: 1") && n.contains("Not compared: 1")));
}

/// A set whose second sheet is numbered as a level or a revision may be, beside one that is not in doubt.
fn doubtful(name: &str) -> Shell {
    let mut s = Shell::new(name);
    assert!(s.h.execute("doc.overlay_sets"));
    s.h.run_steps(2);
    s.choose("Choose old set…", &[("o1.pdf", sheet("A-101", "")), ("o2.pdf", sheet("P02", "")), ("o3.pdf", sheet("P03", ""))]);
    s.choose("Choose new set…", &[("n1.pdf", sheet("A-101", "0 g")), ("n2.pdf", sheet("P02", "0 g")), ("n3.pdf", sheet("P03", "0 g"))]);
    s.press("Read Sheets");
    s
}

#[test]
fn a_doubtful_match_comes_first_and_waits_to_be_confirmed() {
    let mut s = doubtful("doubt");
    s.run_jobs();
    s.h.get_by_label_contains("To check: 2");
    let top = |s: &Shell, label: &str| s.h.get_by_role_and_label(Role::ListItem, label).rect().top();
    assert!(top(&s, "P03 - o3.pdf, page 1") < top(&s, "A-101 - o1.pdf, page 1"), "what needs a person comes first");
    assert!(s.h.query_all_by_label_contains("may be a level").next().is_some(), "and says why");
    assert!(s.h.query_all_by_label_contains("Title block").next().is_some(), "and where the number was read");
    shot(&mut s, "doubt");
    // The first of them is selected already.
    s.h.get_by_role_and_label(Role::CheckBox, "These are the same sheet").click_accesskit();
    s.h.run_steps(3);
    s.h.get_by_label_contains("To check: 1");
    assert!(top(&s, "P02 - o2.pdf, page 1") < top(&s, "A-101 - o1.pdf, page 1"), "it stays where it was");
    s.press("Compare");
    s.run_jobs();
    let said = support::shown_notice(&s.h).expect("a notice");
    assert!(said.contains("Unchanged: 2") && said.contains("Not compared: 1"), "{said}");
}

#[test]
fn doubtful_matches_are_confirmed_together() {
    let mut s = doubtful("doubts");
    s.run_jobs();
    s.press("Confirm all doubtful matches");
    s.h.get_by_label_contains("To check: 0");
    assert!(s.h.query_by_label("Confirm all doubtful matches").is_none());
    s.press("Compare");
    s.run_jobs();
    let (_, id) = s.h.state().active_ids().unwrap();
    let marks: Vec<String> = s.h.state().session.get(id).unwrap().info.outline.iter().map(|o| o.title.clone()).collect();
    assert_eq!(marks.iter().filter(|m| m.contains("doubtful number, confirmed")).count(), 2, "{marks:?}");
    let mut renderer = pdfcraft_render::PageRenderer::new(s.h.state().session.get(id).unwrap().display.clone(), Default::default());
    let request = pdfcraft_render::RenderRequest { page: 0, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() };
    let summary: String = renderer.render(request).text.unwrap().glyphs.iter().map(|g| g.text.as_str()).filter(|t| !t.trim().is_empty()).collect();
    assert!(summary.contains("allatonce"), "{summary}");
}

#[test]
fn drawings_that_look_like_different_ones_are_counted_when_the_comparison_opens() {
    let mut s = Shell::new("different");
    assert!(s.h.execute("doc.overlay_sets"));
    s.h.run_steps(2);
    let titled = |title: &str| sheet("A-101", &format!("BT /F1 5 Tf 400 100 Td (DRAWING TITLE) Tj 0 -9 Td ({title}) Tj ET"));
    s.choose("Choose old set…", &[("o1.pdf", titled("Level 01 Plan"))]);
    s.choose("Choose new set…", &[("n1.pdf", titled("Level 02 Plan"))]);
    s.press("Read Sheets");
    s.run_jobs();
    s.press("Compare");
    s.run_jobs();
    let said = support::shown_notice(&s.h).expect("a notice");
    assert!(said.contains("may be different drawings"), "{said}");
}

#[test]
fn one_file_in_both_sets_is_warned_of() {
    let mut s = Shell::new("same");
    assert!(s.h.execute("doc.overlay_sets"));
    s.h.run_steps(2);
    s.choose("Choose old set…", &[("o1.pdf", sheet("A-101", ""))]);
    s.choose("Choose new set…", &[("o1.pdf", sheet("A-101", ""))]);
    s.press("Read Sheets");
    s.run_jobs();
    s.h.get_by_label_contains("o1.pdf is the same file in both sets");
}
