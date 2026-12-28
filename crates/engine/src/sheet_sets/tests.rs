//! Two whole sets compared, on A1 sheets as an architect issues them, checked by what the result says and shows.

use std::sync::Arc;

use pdfcraft_testkit::Pdf;

use super::run::*;
use super::{NumberSource, Pairing, Settled};
use crate::{EditError, Session};

const A1: (u32, u32) = (2384, 1684);

/// A one-page drawing.
#[derive(Clone)]
struct Plan {
    size: (u32, u32),
    /// Entries of the page's dictionary.
    page: String,
    /// Entries of its `/Resources`.
    resources: String,
    content: String,
    /// Objects from number 6.
    objects: Vec<Vec<u8>>,
}

/// Walls, a door at `door`, a dimension that reads `dimension`, and a title block, on A1.
fn plan(number: &str, door: f64, dimension: &str) -> Plan {
    let mut content = String::from("0 0 0 RG 1.4 w 100 300 1700 1200 re S 0.35 w ");
    for i in 0..40 {
        content += &format!("{} 300 m {} 1500 l S ", 120 + i * 40, 120 + i * 40);
    }
    content += &format!("0.5 w {door} 700 m {door} 740 l S {door} 740 m {} 740 {} 722 {} 700 c S ", door + 22.0, door + 40.0, door + 40.0);
    content +=
        &format!("0 g BT /F1 7 Tf 900 800 Td ({dimension}) Tj ET BT /F1 7 Tf 2100 160 Td (DRAWING NUMBER) Tj 0 -24 Td /F1 18 Tf ({number}) Tj ET ");
    Plan { size: A1, page: String::new(), resources: String::new(), content, objects: Vec::new() }
}

fn a_plan() -> Plan {
    plan("A-201", 500.0, "3450")
}

impl Plan {
    fn and(mut self, content: &str) -> Self {
        self.content += content;
        self
    }

    fn build(&self) -> Vec<u8> {
        let mut pdf = Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> {} >> {} >>",
                self.size.0, self.size.1, self.resources, self.page
            ))
            .stream("", &self.content)
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
        for object in &self.objects {
            pdf = pdf.obj(object);
        }
        pdf.build()
    }

    fn file(&self, name: &str) -> SetFile {
        file(name, self.build())
    }
}

fn file(name: &str, bytes: Vec<u8>) -> SetFile {
    SetFile { name: name.into(), bytes: Arc::new(bytes), password: None }
}

fn read(files: Vec<SetFile>) -> Arc<DrawingSet> {
    Arc::new(read_set(files, |_, _| true).unwrap())
}

fn job(old: Vec<SetFile>, new: Vec<SetFile>) -> SetsJob {
    let (old, new) = (read(old), read(new));
    let pairing = Pairing::of(&old.numbers(), &new.numbers());
    SetsJob { old, new, pairing, options: SetsOptions::default() }
}

fn compared(old: Vec<SetFile>, new: Vec<SetFile>) -> SetsOutcome {
    job(old, new).run(|_, _| true).unwrap()
}

/// The one line of a comparison of two sheets.
fn verdict(old: &Plan, new: &Plan) -> SheetResult {
    let out = compared(vec![old.file("old.pdf")], vec![new.file("new.pdf")]);
    assert_eq!(out.sheets.len(), 1, "{:?}", out.sheets);
    out.sheets.into_iter().next().unwrap()
}

fn page_words(bytes: &Arc<Vec<u8>>, page: usize) -> String {
    let mut renderer = pdfcraft_render::PageRenderer::new(bytes.clone(), Default::default());
    let request = pdfcraft_render::RenderRequest { page, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() };
    let text = renderer.render(request).text.unwrap();
    crate::js::words_with(&text, |x, y| [x, y]).into_iter().map(|(w, _)| w).collect::<Vec<_>>().join(" ")
}

#[test]
fn the_smallest_visible_change_on_a_large_sheet_is_a_change() {
    let same = verdict(&a_plan(), &a_plan());
    assert_eq!((same.status, same.notes.len()), (SheetStatus::Unchanged, 0), "{same:?}");
    let changes = [
        ("a door moved by a door's thickness", plan("A-201", 503.0, "3450")),
        ("one digit of one dimension", plan("A-201", 500.0, "3460")),
        ("a pale grey hairline", a_plan().and("0.93 G 0.1 w 1000 500 m 1080 500 l S ")),
        ("a full stop", a_plan().and("BT /F1 4 Tf 950 900 Td (.) Tj ET ")),
        ("a room shaded in the palest blue", a_plan().and("0.97 0.97 1 rg 1700 400 90 90 re f ")),
        ("a line in another colour", a_plan().and("1 0 0 RG 0.35 w 1000 900 m 1100 900 l S ").clone()),
    ];
    for (what, new) in changes {
        let result = verdict(&a_plan(), &new);
        assert_eq!(result.status, SheetStatus::Changed, "{what}: {result:?}");
        assert!(result.overlay.is_some());
    }
}

#[test]
fn a_sheet_exported_again_in_other_words_is_unchanged() {
    // The same marks, in another order of objects, and with a second font object and other operators.
    let mut again = a_plan();
    again.content = again.content.replacen("100 300 1700 1200 re S", "100 300 m 1800 300 l 1800 1500 l 100 1500 l h S", 1) + "q Q ";
    assert_ne!(again.content, a_plan().content);
    let result = verdict(&a_plan(), &again);
    assert_eq!((result.status, result.notes.len()), (SheetStatus::Unchanged, 0), "{result:?}");
}

/// The content of an A1 sheet on a smaller or turned one.
fn placed(plan: &Plan, size: (u32, u32), matrix: &str, page: &str) -> Plan {
    Plan { size, page: page.into(), content: format!("q {matrix} cm {} Q ", plan.content), ..plan.clone() }
}

#[test]
fn sheets_of_another_size_or_turn_line_up_and_the_summary_says_so() {
    let half = |p: &Plan| placed(p, (1192, 842), "0.5 0 0 0.5 0 0", "");
    let result = verdict(&a_plan(), &half(&a_plan()));
    assert_eq!(result.status, SheetStatus::Unchanged, "{result:?}");
    let note = result.notes.join(" ");
    assert!(note.contains("A1") && note.contains("A3") && note.contains("scaled"), "{note}");
    let result = verdict(&a_plan(), &half(&plan("A-201", 500.0, "3451")));
    assert_eq!(result.status, SheetStatus::Changed, "a digit on the smaller sheet: {result:?}");
    // Drawn sideways and turned back for display.
    let turned = |p: &Plan| placed(p, (A1.1, A1.0), "0 1 -1 0 1684 0", "/Rotate 90");
    let result = verdict(&a_plan(), &turned(&a_plan()));
    assert_eq!(result.status, SheetStatus::Unchanged, "{result:?}");
    assert!(result.notes.join(" ").contains("rotation"), "{result:?}");
    assert_eq!(verdict(&a_plan(), &turned(&plan("A-201", 503.0, "3450"))).status, SheetStatus::Changed);
}

#[test]
fn a_sheet_of_another_shape_is_compared_over_all_of_both() {
    for (what, size) in [("taller", (A1.0, A1.1 + 60)), ("shorter", (A1.0, A1.1 - 60)), ("a hair wider", (A1.0 + 1, A1.1))] {
        // Drawn from the top left, where sheets are lined up.
        let drop = i64::from(size.1) - i64::from(A1.1);
        let new = |p: &Plan| placed(p, size, &format!("1 0 0 1 0 {drop}"), "");
        let result = verdict(&a_plan(), &new(&a_plan()));
        assert!(matches!(result.status, SheetStatus::Unchanged | SheetStatus::Changed) && result.overlay.is_some(), "{what}: {result:?}");
        assert_eq!(result.notes.iter().any(|n| n.contains("size differs")), size.1 != A1.1, "{what}: {result:?}");
        assert_eq!(verdict(&a_plan(), &new(&plan("A-201", 500.0, "3460"))).status, SheetStatus::Changed, "{what}");
    }
    // What the taller sheet adds is past the edge of the overlay, and is found all the same.
    let taller = placed(&a_plan(), (A1.0, A1.1 + 60), "1 0 0 1 0 60", "").and("0 g 300 10 40 20 re f ");
    let result = verdict(&a_plan(), &taller);
    assert!(result.status == SheetStatus::Changed && result.notes.join(" ").contains("cut off"), "{result:?}");
}

#[test]
fn a_part_of_a_sheet_that_moved_is_never_said_to_be_a_tiny_difference() {
    let moved = a_plan().content.replacen("100 300 1700", "100.03 300 1700", 1);
    for new in [Plan { content: moved, ..a_plan() }, plan("A-201", 503.0, "3450")] {
        let result = verdict(&a_plan(), &new);
        assert_eq!(result.status, SheetStatus::Changed, "{result:?}");
        assert!(!result.notes.join(" ").contains("tiny"), "{result:?}");
    }
}

/// `plan` with a picture of 8 by 8 grey points; `broken` says it is packed in a way it isn't.
fn with_picture(broken: bool, x: u32) -> Plan {
    let mut plan = a_plan().and(&format!("q 200 0 0 200 {x} 40 cm /Im Do Q "));
    plan.resources = "/XObject << /Im 6 0 R >>".into();
    let filter = if broken { "/Filter /JPXDecode" } else { "" };
    let dict = format!("/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 {filter}");
    plan.objects.push(pdfcraft_testkit::stream_obj(&dict, [90u8; 64]));
    plan
}

#[test]
fn a_sheet_with_something_that_cannot_be_shown_is_never_called_unchanged() {
    // The broken picture leaves no mark, so the two look the same.
    let result = verdict(&a_plan(), &with_picture(true, 100));
    assert_eq!(result.status, SheetStatus::NotCompared, "{result:?}");
    assert!(result.notes.join(" ").contains("picture"), "{result:?}");
    assert_eq!(verdict(&with_picture(false, 100), &with_picture(false, 100)).status, SheetStatus::Unchanged);
    assert_eq!(verdict(&with_picture(false, 100), &with_picture(false, 101)).status, SheetStatus::Changed);
}

#[test]
fn text_that_differs_without_showing_is_left_for_a_person_to_check() {
    let hidden = a_plan().and("BT 3 Tr /F1 9 Tf 300 200 Td (superseded) Tj ET ");
    let result = verdict(&a_plan(), &hidden);
    assert_eq!(result.status, SheetStatus::NotCompared, "{result:?}");
    assert!(result.notes.join(" ").contains("text"), "{result:?}");
}

#[test]
fn a_comment_added_since_is_a_change_the_overlay_cannot_show() {
    let mut marked = a_plan();
    marked.page = "/Annots [6 0 R]".into();
    marked.objects = vec![
        b"<< /Type /Annot /Subtype /Square /Rect [600 600 700 700] /C [1 0 0] /AP << /N 7 0 R >> >>".to_vec(),
        pdfcraft_testkit::stream_obj("/Type /XObject /Subtype /Form /BBox [0 0 100 100]", "1 0 0 RG 4 w 5 5 90 90 re S"),
    ];
    let result = verdict(&a_plan(), &marked);
    assert_eq!(result.status, SheetStatus::Changed, "{result:?}");
    assert!(result.notes.join(" ").contains("comments"), "{result:?}");
    // The same comment on both hides nothing else.
    assert_eq!(verdict(&marked, &marked).status, SheetStatus::Unchanged);
    let both = verdict(&marked, &Plan { content: plan("A-201", 503.0, "3450").content, ..marked.clone() });
    assert!(both.status == SheetStatus::Changed && !both.notes.join(" ").contains("Only comments"), "{both:?}");
}

#[test]
fn a_set_becomes_one_document_with_its_summary_first() {
    let small = |number: &str, extra: &str| {
        let content = format!("20 20 200 300 re S {extra} BT /F1 7 Tf 400 60 Td (DRAWING NUMBER) Tj 0 -20 Td ({number}) Tj ET");
        Plan { size: (595, 842), content, ..a_plan() }
    };
    let old = vec![
        small("A-101", "").file("ground.pdf"),
        small("A-102", "").file("first.pdf"),
        small("A-103", "").file("loft.pdf"),
        file("notes.pdf", b"not a PDF at all".to_vec()),
    ];
    let new = vec![small("A-104", "").file("roof.pdf"), small("A-102", "50 50 9 9 re f").file("1st.pdf"), small("A-101", "").file("grd.pdf")];
    let before: Vec<Vec<u8>> = old.iter().chain(&new).map(|f| f.bytes.to_vec()).collect();
    let mut seen = Vec::new();
    let job = job(old.clone(), new.clone());
    let out = job
        .run(|done, total| {
            seen.push((done, total));
            true
        })
        .unwrap();
    let status = |name: &str| out.sheets.iter().find(|s| s.name == name).map(|s| s.status);
    let expected = [
        ("A-101", SheetStatus::Unchanged),
        ("A-102", SheetStatus::Changed),
        ("A-103", SheetStatus::Removed),
        ("A-104", SheetStatus::Added),
        ("notes.pdf", SheetStatus::NotCompared),
    ];
    for (name, wanted) in expected {
        assert_eq!(status(name), Some(wanted), "{name}: {:?}", out.sheets);
    }
    // A sheet that seems added may be in the file nobody could read.
    assert!(out.sheets.iter().find(|s| s.name == "A-104").unwrap().notes.join(" ").contains("could not be read"));
    assert_eq!(before, old.iter().chain(&new).map(|f| f.bytes.to_vec()).collect::<Vec<_>>(), "the originals");
    assert!(seen.windows(2).all(|p| p[0].0 <= p[1].0) && seen.last() == Some(&(4, 4)), "{seen:?}");

    // Saved and opened again: the summary, then an overlay for each pair, found by bookmark and by layer.
    let mut session = Session::new();
    let id = session.open_new("Sets.pdf", out.bytes.clone()).unwrap();
    let saved = session.save_bytes(id).unwrap();
    let id = session.open_new("Again.pdf", saved).unwrap();
    let doc = session.get(id).unwrap();
    assert_eq!(doc.info.pages.len(), 3);
    let words = page_words(&doc.bytes, 0);
    for word in ["A-101", "Unchanged", "Changed", "Removed", "Added", "ground.pdf,", "1st.pdf,", "notes.pdf"] {
        assert!(words.contains(word), "{word} in {words}");
    }
    let marks: Vec<(String, Option<usize>)> = doc.info.outline.iter().map(|o| (o.title.clone(), o.page)).collect();
    assert_eq!(marks, [("Summary".into(), Some(0)), ("A-101".into(), Some(1)), ("A-102".into(), Some(2))]);
    assert_eq!(out.sheets.iter().find(|s| s.name == "A-102").unwrap().overlay, Some(3));
    let layers: Vec<&str> = doc.info.layers.iter().map(|l| l.name.as_str()).collect();
    assert!(layers.len() == 2 && layers[0].starts_with("Old") && layers[1].starts_with("New"), "{layers:?}");
    // What only the new sheet draws is blue, as in a single overlay, and hiding the layer takes it away.
    let shown = |visible: bool| {
        let layers = doc.info.layers.iter().map(|l| (l.id.0 as i32, i32::from(l.id.1), visible || !l.name.starts_with("New"))).collect();
        let config = pdfcraft_render::RenderConfig { layers: Arc::new(layers), ..Default::default() };
        let page = pdfcraft_render::PageRenderer::new(doc.bytes.clone(), config).render(pdfcraft_render::RenderRequest {
            page: 2,
            scale: 1.0,
            ..Default::default()
        });
        let at = ((842 - 54) * page.width as usize + 54) * 4;
        [page.rgba[at], page.rgba[at + 1], page.rgba[at + 2]]
    };
    let blue = shown(true);
    assert!(blue[2] > 150 && blue[0] < 130, "{blue:?}");
    assert_eq!(shown(false), [255; 3]);
}

#[test]
fn what_a_person_settled_is_what_is_compared() {
    let (a, b, c) = (plan("A-1", 500.0, "1"), plan("A-2", 500.0, "2"), plan("A-3", 500.0, "3"));
    let mut job = job(vec![a.file("a.pdf"), b.file("b.pdf")], vec![c.file("c.pdf"), b.file("b2.pdf")]);
    let row = job.pairing.rows().iter().position(|r| r.old == Some(1) && r.new == Some(1)).unwrap();
    job.pairing.set_included(row, false);
    assert!(job.pairing.pair(0, 0));
    let out = job.run(|_, _| true).unwrap();
    let line = |name: &str| out.sheets.iter().find(|s| s.name == name).unwrap();
    assert_eq!((line("A-3").status, line("A-2").status), (SheetStatus::Changed, SheetStatus::LeftOut));
    assert!(line("A-3").notes.join(" ").contains("A-1") && line("A-2").overlay.is_none(), "{:?}", out.sheets);
}

#[test]
fn sheets_with_one_number_or_none_are_neither_paired_nor_called_added_or_removed() {
    let blank = Plan { content: "10 10 90 90 re S".into(), ..a_plan() };
    let two = a_plan();
    let out = compared(vec![two.file("one.pdf"), two.file("other.pdf"), blank.file("scan.pdf")], vec![two.file("new.pdf")]);
    assert!(out.sheets.len() == 4 && out.sheets.iter().all(|s| s.status == SheetStatus::NotCompared && !s.notes.is_empty()), "{:?}", out.sheets);
}

#[test]
fn a_file_that_forbids_copying_says_so_and_the_rest_is_compared() {
    let locked = |plan: &Plan| {
        let mut doc = pdfcraft_cos::Document::open(Arc::new(plan.build())).unwrap();
        let protection =
            crate::Protection { permissions_password: Some("boss".into()), changes: crate::Changes::AnyExceptExtract, ..Default::default() };
        doc.set_encryption_legacy(&pdfcraft_cos::NewEncryption {
            algorithm: pdfcraft_cos::Algorithm::Aes256,
            user_password: "",
            owner_password: "boss",
            permissions: protection.permission_bits(),
            encrypt_metadata: true,
            seed: [8; 32],
        })
        .unwrap();
        pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
    };
    let other = plan("A-202", 500.0, "1");
    let old = vec![file("locked.pdf", locked(&a_plan())), other.file("b.pdf")];
    let out = compared(old.clone(), vec![a_plan().file("a.pdf"), other.file("b.pdf")]);
    assert_eq!(out.sheets.iter().map(|s| s.status).collect::<Vec<_>>(), [SheetStatus::NotCompared, SheetStatus::Unchanged], "{:?}", out.sheets);
    assert!(out.sheets[0].notes.join(" ").contains("copying"), "{:?}", out.sheets[0]);
    let mut opened = old;
    opened[0].password = Some("boss".into());
    assert_eq!(compared(opened, vec![a_plan().file("a.pdf")]).sheets[0].status, SheetStatus::Unchanged);
}

#[test]
fn numbers_come_from_sideways_title_blocks_labels_bookmarks_and_file_names() {
    let sideways = Plan { content: "BT /F1 7 Tf 0 1 -1 0 2300 1200 Tm (DRAWING NUMBER) Tj 0 -24 Td /F1 18 Tf (S-301) Tj ET".into(), ..a_plan() };
    let blank = Plan { content: "10 10 90 90 re S".into(), ..a_plan() };
    let set = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /Outlines 5 0 R /PageLabels << /Nums [0 << /P (M-401) >> 1 << /S /D >>] >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 500 400] >>")
        .obj("<< /Type /Page /Parent 2 0 R >>")
        .obj("<< /Type /Page /Parent 2 0 R >>")
        .obj("<< /Type /Outlines /First 6 0 R /Last 6 0 R /Count 1 >>")
        .obj("<< /Title (M-402 Risers) /Parent 5 0 R /Dest [4 0 R /Fit] >>");
    let set = read(vec![sideways.file("a.pdf"), blank.file("E-501 Lighting rev C.pdf"), file("services.pdf", set.build())]);
    let found: Vec<_> = set.sheets.iter().map(|s| s.number.as_ref().map(|n| (n.number.as_str(), n.source))).collect();
    let expected = [
        ("S-301", NumberSource::TitleBlock),
        ("E-501", NumberSource::FileName),
        ("M-401", NumberSource::PageLabel),
        ("M-402", NumberSource::Bookmark),
    ];
    assert_eq!(found, expected.map(Some));
    assert_eq!(set.place(3), Some(("services.pdf", 2)));
}

#[test]
fn stopping_keeps_nothing() {
    let files = || vec![a_plan().file("a.pdf")];
    assert_eq!(read_set(files(), |_, _| false).unwrap_err(), EditError::Cancelled);
    let job = job(files(), files());
    for after in [0, 1, 2] {
        let mut asked = 0;
        let stopped = job.run(|_, _| {
            asked += 1;
            asked <= after
        });
        assert_eq!(stopped.unwrap_err(), EditError::Cancelled, "after {after}");
    }
}

#[test]
fn a_long_set_is_one_document_that_shares_what_its_sheets_share() {
    // One file with forty sheets that share a picture, against itself.
    let sheets = 40;
    let kids: Vec<String> = (0..sheets).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
    let noise: Vec<u8> = (0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{}] /Count {sheets} /MediaBox [0 0 400 300] >>", kids.join(" ")))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
        .stream("/Type /XObject /Subtype /Image /Width 300 /Height 200 /ColorSpace /DeviceGray /BitsPerComponent 8", &noise);
    for i in 0..sheets {
        let resources = "/Resources << /Font << /F1 3 0 R >> /XObject << /Im 4 0 R >> >>";
        pdf = pdf
            .obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R {resources} >>", 6 + i * 2))
            .stream("", format!("q 90 0 0 60 10 200 cm /Im Do Q BT /F1 7 Tf 200 60 Td (DRAWING NUMBER) Tj 0 -20 Td (A-{}) Tj ET", 100 + i));
    }
    let set = || vec![file("set.pdf", pdf.build())];
    let out = compared(set(), set());
    assert_eq!(out.count(SheetStatus::Unchanged), sheets);
    // Two copies of the picture (one of each set) and not eighty.
    assert!(out.bytes.len() < noise.len() * 6, "{}", out.bytes.len());
    let mut session = Session::new();
    let id = session.open_new("Sets.pdf", out.bytes).unwrap();
    let doc = session.get(id).unwrap();
    assert_eq!(doc.info.outline.len(), sheets + 1);
    // Every line of the summary leads to its overlay.
    let first = doc.info.outline[1].page.unwrap();
    assert_eq!(doc.info.pages.len(), first + sheets);
}

#[test]
fn damaged_and_empty_sets_are_answered_not_crashed_on() {
    let out = compared(Vec::new(), Vec::new());
    assert!(out.sheets.is_empty());
    let cut = a_plan().build();
    let junk: Vec<SetFile> =
        [cut[..cut.len() / 2].to_vec(), Vec::new(), b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 1 0 R >>".to_vec(), vec![0xff; 4096]]
            .into_iter()
            .enumerate()
            .map(|(i, bytes)| file(&format!("{i}\u{0}\u{202e}.pdf"), bytes))
            .collect();
    let out = compared(junk, vec![a_plan().file("a.pdf")]);
    assert!(out.count(SheetStatus::Unchanged) == 0 && out.count(SheetStatus::Added) <= 1, "{:?}", out.sheets);
    let mut bad = job(Vec::new(), Vec::new());
    bad.options.old_colour = [f64::NAN, 0.0, 0.0];
    assert!(bad.run(|_, _| true).is_err());
}

/// A sheet of thin lines and small text, as most of a drawing is, with `extra` on it and all of it moved by `by` points.
fn fine(by: f64, dimension: &str, extra: &str) -> Plan {
    let mut content = format!("q 1 0 0 1 {by} {by} cm 0 G 0 g ");
    for i in 0..30 {
        let at = f64::from(i) * 13.37;
        content += &format!(
            "{} w {:.2} 150 m {:.2} 480 l S 60 {:.2} m 520 {:.2} l S ",
            [0.18, 0.25, 0.5][i as usize % 3],
            60.0 + at,
            60.0 + at,
            150.0 + at,
            150.7 + at
        );
        content += &format!("BT /F1 5.1 Tf {:.2} {:.2} Td ({}) Tj ET ", 560.0 + at / 9.0, 140.0 + at, 2000 + i * 37);
    }
    content += &format!("BT /F1 5.1 Tf 640 300 Td ({dimension}) Tj ET {extra} BT /F1 7 Tf 700 60 Td (DRAWING NUMBER) Tj 0 -14 Td (A-201) Tj ET Q ");
    Plan { size: (842, 595), content, ..a_plan() }
}

#[test]
fn thin_lines_and_text_moved_by_less_than_a_pixel_are_a_change_said_to_be_tiny() {
    for by in [0.005, 0.02, 0.05, 0.24] {
        let result = verdict(&fine(0.0, "3450.", ""), &fine(by, "3450.", ""));
        assert_eq!(result.status, SheetStatus::Changed, "{by}: {result:?}");
        assert!(result.notes.join(" ").contains("tiny"), "{by}: {result:?}");
    }
}

const NINE: &str = "0 3.4 m 1.9 3.4 l 1.9 0 l 0 0 l 0 3.4 m 0 1.7 l 1.9 1.7 l S";
const EIGHT: &str = "0 0 1.9 3.4 re S 0 1.7 m 1.9 1.7 l S";

/// A digit of a dimension drawn as lines, 1.2 mm high, at a dimension's place.
fn strokes(digit: &str) -> String {
    format!("q 1 0 0 1 650 350 cm 0.18 w {digit} Q ")
}

fn hatch(step: f64, lines: u32) -> String {
    (0..lines).map(|i| 640.0 + f64::from(i) * step).fold("0.18 w ".to_owned(), |all, x| all + &format!("{x:.2} 380 m {:.2} 415 l S ", x + 35.0))
}

#[test]
fn a_real_small_edit_is_never_said_to_be_tiny() {
    let zero = "0.4 w 650 350 m 652.6 350 l 652.6 353.7 l 650 353.7 l h S ";
    let old = |extra: &str| fine(0.0, "3450.", extra);
    for (what, old, new) in [
        ("a digit", old(""), fine(0.0, "3458.", "")),
        ("a full stop made an exclamation mark", old(""), fine(0.0, "3450!", "")),
        ("a thin pale line", old(""), old("0.05 w 0.8 G 640 400 m 700 412 l S ")),
        ("a small patch erased", old(""), old("1 g 300 300 3 3 re f ")),
        ("a digit drawn as lines", old(zero), old(&format!("{zero} 650 351.9 m 652.6 351.9 l S "))),
        ("a line drawn twice as thick", old("0.5 w 640 420 m 700 420 l S "), old("1.6 w 640 420 m 700 420 l S ")),
        ("a digit on a sheet moved a little", old(""), fine(0.05, "3458.", "")),
        ("a digit drawn as small lines", old(&strokes(NINE)), old(&strokes(EIGHT))),
        ("that on a sheet moved a little", old(&strokes(NINE)), fine(0.07, "3450.", &strokes(EIGHT))),
        ("a solid line finely dashed", old("0.35 w 640 420 m 700 420 l S "), old("0.35 w [1 0.5] 0 d 640 420 m 700 420 l S [] 0 d ")),
        ("a hatch spaced wider", old(&hatch(1.4, 40)), old(&hatch(1.6, 35))),
        ("a line a little heavier", old("0.5 w 640 420 m 700 420 l S "), old("0.7 w 640 420 m 700 420 l S ")),
        ("a fill a little darker", old("0.8 g 300 300 40 30 re f 0 g "), old("0.7 g 300 300 40 30 re f 0 g ")),
        ("a line moved on its own", old("0.25 w 640 420 m 700 420 l S "), old("0.25 w 640 420.3 m 700 420.3 l S ")),
    ] {
        let result = verdict(&old, &new);
        assert_eq!(result.status, SheetStatus::Changed, "{what}: {result:?}");
        assert!(!result.notes.join(" ").contains("tiny"), "{what}: {result:?}");
    }
}

#[test]
fn a_mark_too_small_for_the_first_look_is_found_by_the_second() {
    let result = verdict(&fine(0.0, "1", ""), &fine(0.0, "1", "0 g 700 300 0.04 0.04 re f "));
    assert_eq!(result.status, SheetStatus::Changed, "{result:?}");
}

#[test]
fn a_change_of_colour_alone_is_said_to_be_one() {
    let line = |colour: &str| fine(0.0, "1", &format!("{colour} 640 400 m 700 412 l S "));
    let result = verdict(&line("0 0 0 RG"), &line("1 0 0 RG"));
    assert_eq!(result.status, SheetStatus::Changed);
    assert!(result.notes.join(" ").contains("Only colours differ"), "{result:?}");
    let moved = fine(0.0, "1", "1 0 0 RG 640 401 m 700 412 l S ");
    assert!(!verdict(&line("0 0 0 RG"), &moved).notes.join(" ").contains("Only colours"));
}

/// A sheet with a sticky note that says `text`, and draws the same whatever it says.
fn noted(text: &str, dimension: &str) -> Plan {
    let note = format!("<< /Type /Annot /Subtype /Text /Rect [300 500 320 520] /C [1 1 0] /Contents ({text}) >>");
    Plan { page: "/Annots [6 0 R]".into(), objects: vec![note.into_bytes()], ..fine(0.0, dimension, "") }
}

#[test]
fn a_comment_that_says_something_else_is_a_change() {
    let old = noted("Fire door FD30", "1");
    let result = verdict(&old, &noted("Fire door FD60", "1"));
    assert_eq!(result.status, SheetStatus::Changed, "{result:?}");
    let said = result.notes.join(" ");
    assert!(said.contains("text of comments") && said.contains("Only comments"), "{result:?}");
    let both = verdict(&old, &noted("Fire door FD60", "2")).notes.join(" ");
    assert!(both.contains("text of comments") && !both.contains("Only comments"), "{both}");
    // Written by another program, in another order of words, it says the same.
    let mut again = noted("Fire door FD30", "1");
    again.content += "q Q ";
    assert_eq!(verdict(&old, &again).status, SheetStatus::Unchanged);
}

#[test]
fn a_doubtful_number_is_not_compared_until_a_person_confirms_it() {
    let old = vec![a_plan().file("A-201 P01.pdf")];
    let new = vec![a_plan().file("A-305 P02.pdf")];
    let mut job = job(old, new);
    let out = job.run(|_, _| true).unwrap();
    assert_eq!((out.sheets.len(), out.sheets[0].status, out.sheets[0].overlay), (1, SheetStatus::NotCompared, None), "{:?}", out.sheets);
    let said = out.sheets[0].notes.join(" ");
    assert!(said.contains("A-305") && said.contains("file name"), "{said}");
    job.pairing.confirm(0, true);
    assert_eq!(job.run(|_, _| true).unwrap().sheets[0].status, SheetStatus::Unchanged);
}

#[test]
fn numbers_on_two_lines_or_with_underscores_do_not_pair_different_drawings() {
    let block = |lines: &str| Plan {
        size: (842, 595),
        content: format!("20 20 300 300 re S BT /F1 5 Tf 600 90 Td (DRAWING NUMBER) Tj /F1 10 Tf {lines} ET"),
        ..a_plan()
    };
    let two = |a: &str, b: &str| block(&format!("0 -12 Td ({a}) Tj 0 -12 Td ({b}) Tj"));
    let one = |a: &str| block(&format!("0 -12 Td ({a}) Tj"));
    for (old, new) in [
        (two("1234-ABC-XX-01-", "DR-A-1001"), two("1234-ABC-XX-01-", "DR-A-3001")),
        (one("1234_ABC_XX_01_DR_A_1001"), one("1234_ABC_XX_01_DR_A_3001")),
    ] {
        let out = compared(vec![old.file("o.pdf")], vec![new.file("n.pdf")]);
        assert_eq!((out.count(SheetStatus::Removed), out.count(SheetStatus::Added)), (1, 1), "{:?}", out.sheets);
    }
    let mixed = compared(vec![one("1234_ABC_XX_01_DR_A_1001").file("o.pdf")], vec![two("1234-ABC-XX-01-", "DR-A-1001").file("n.pdf")]);
    assert!(mixed.sheets.len() == 1 && mixed.sheets[0].overlay.is_some(), "{:?}", mixed.sheets);
}

#[test]
fn a_sheet_that_may_be_there_under_another_revision_says_so() {
    let out = compared(vec![plan("1234-A-101-C", 500.0, "1").file("o.pdf")], vec![plan("1234-A-101-D", 500.0, "1").file("n.pdf")]);
    assert_eq!((out.count(SheetStatus::Removed), out.count(SheetStatus::Added)), (1, 1));
    let said: Vec<String> = out.sheets.iter().map(|s| s.notes.join(" ")).collect();
    assert!(said.iter().any(|n| n.contains("1234-A-101-D")) && said.iter().any(|n| n.contains("1234-A-101-C")), "{said:?}");
}

#[test]
fn stopping_partway_through_a_sheet_stops() {
    // A strip long enough for several tiles.
    let files = |extra: &str| vec![Plan { size: (4500, 60), ..a_plan() }.and(extra).file("A-201.pdf")];
    let job = job(files(""), files("q Q "));
    let mut asked = 0;
    job.run(|_, _| {
        asked += 1;
        true
    })
    .unwrap();
    assert!(asked > 3, "asked within the sheet");
    // One "no" anywhere is enough, also where nothing asks again before the sheet is done.
    for at in 1..=asked {
        let mut now = 0;
        let stopped = job.run(|_, _| {
            now += 1;
            now != at
        });
        assert_eq!(stopped.err(), Some(EditError::Cancelled), "at {at} of {asked}");
    }
}

#[test]
fn one_file_chosen_for_both_sets_is_pointed_out() {
    let out = compared(vec![a_plan().file("a.pdf")], vec![a_plan().file("b.pdf")]);
    assert!(out.warnings.join(" ").contains("a.pdf"), "{:?}", out.warnings);
    assert!(page_words(&out.bytes, 0).contains("same file"));
    let other = compared(vec![a_plan().file("a.pdf")], vec![a_plan().and("q Q ").file("a.pdf")]);
    assert!(other.warnings.is_empty());
}

#[test]
fn the_summary_keeps_a_full_reference_on_one_line() {
    let name = "1234-ABCDE-XX-01-DR-A-10001";
    let out = compared(vec![plan(name, 500.0, "1").file("o.pdf")], vec![plan(name, 500.0, "2").file("n.pdf")]);
    assert!(page_words(&out.bytes, 0).split(' ').any(|w| w == name), "{}", page_words(&out.bytes, 0));
}

#[test]
fn a_tiny_move_is_seen_as_one_where_two_tiles_of_a_large_sheet_meet() {
    // At 150 dots an inch the line fills the last column of 4096 pixels, and moves half into the next.
    let sheet = |by: f64| Plan { content: format!("q 1 0 0 1 {by} 0 cm {} 0.48 w 1965.84 300 m 1965.84 900 l S Q ", a_plan().content), ..a_plan() };
    let result = verdict(&sheet(0.0), &sheet(0.24));
    assert!(result.status == SheetStatus::Changed && result.notes.join(" ").contains("tiny"), "{result:?}");
}

/// A plan of its own, drawn from `seed`: lines and dimensions, and a title block that says `number` and `title`.
fn drawing(seed: u64, number: &str, title: &str, dimensions: usize) -> Plan {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut any = |most: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % most
    };
    let mut content = String::from("20 20 802 555 re S 0.25 w ");
    for _ in 0..60 {
        let (x, y) = (60 + any(460), 60 + any(440));
        content += &format!("{x} {y} m {} {} l S ", x + any(60), y + any(60));
    }
    for _ in 0..dimensions {
        let (x, y, value) = (60 + any(480), 60 + any(460), 200 + any(9000));
        content += &format!("BT /F1 5 Tf {x} {y} Td ({value}) Tj ET ");
    }
    content += "BT /F1 5 Tf 640 500 Td (All dimensions to be checked on site before work starts) Tj ET ";
    content += &format!("BT /F1 4 Tf 640 110 Td (DRAWING TITLE) Tj 0 -10 Td /F1 8 Tf ({title}) Tj ET ");
    content += &format!("BT /F1 4 Tf 640 70 Td (DRAWING NUMBER) Tj 0 -10 Td /F1 8 Tf ({number}) Tj ET ");
    Plan { size: (842, 595), content, ..a_plan() }
}

#[test]
fn sheets_with_one_number_that_are_different_drawings_are_pointed_out() {
    let plan = |seed, title| drawing(seed, "A-101", title, 40);
    let was = plan(1, "Level 01 Plan");
    for (what, new) in [("other lines and dimensions", plan(2, "Level 01 Plan")), ("another title", plan(1, "Level 02 Plan"))] {
        let out = compared(vec![was.file("o.pdf")], vec![new.file("n.pdf")]);
        assert_eq!((out.sheets.len(), out.sheets[0].status, out.sheets[0].different), (1, SheetStatus::Changed, true), "{what}: {:?}", out.sheets);
        assert!(out.sheets[0].notes.join(" ").contains("may be different drawings"), "{what}");
        let summary = page_words(&out.bytes, 0);
        assert!(summary.contains("1 may be different drawings"), "{what}: {summary}");
    }
    // Scans, or text drawn as lines: only the lines are left to tell.
    let bare = |seed| {
        let mut plan = drawing(seed, "A-101", "", 0);
        plan.content = plan.content.split("BT").next().unwrap().replace("20 20 802 555 re S", "");
        plan
    };
    let far = |plan: Plan, x: i32| Plan { content: format!("0.5 0 0 0.5 {x} 10 cm {}", plan.content), ..plan };
    let lines = compared(vec![far(bare(1), 10).file("A-101.pdf")], vec![far(bare(2), 430).file("A-101.pdf")]);
    assert!(lines.sheets[0].different, "{:?}", lines.sheets);
}

#[test]
fn a_revised_drawing_is_not_taken_for_another_one() {
    let was = drawing(1, "A-101", "Level 01 Plan", 40);
    // Half the dimensions and a third of the lines new, a longer title, all of it moved across the sheet, or scaled.
    let half = |plan: &Plan, other: &Plan| {
        let (a, b): (Vec<&str>, Vec<&str>) = (plan.content.split("BT").collect(), other.content.split("BT").collect());
        let mixed = a.iter().zip(&b).enumerate().map(|(i, (a, b))| if i > 0 && i % 2 == 0 && i < 40 { *b } else { *a });
        Plan { content: mixed.collect::<Vec<_>>().join("BT"), ..plan.clone() }
    };
    let moved = |plan: &Plan| Plan { content: format!("q 0.9 0 0 0.9 60 40 cm {} Q ", plan.content), ..plan.clone() };
    for (what, new) in [
        ("half its dimensions", half(&was, &drawing(2, "A-101", "Level 01 Plan", 40))),
        ("a longer title", drawing(1, "A-101", "Proposed Level 01 General Arrangement Plan", 40)),
        ("moved", moved(&was)),
        ("the same floor in other words", drawing(1, "A-101", "First Storey General Arrangement", 40)),
        ("much added", was.clone().and(&drawing(7, "", "", 90).content)),
    ] {
        let out = compared(vec![was.file("o.pdf")], vec![new.file("n.pdf")]);
        assert!(!out.sheets[0].different, "{what}: {:?}", out.sheets);
    }
    let a3 = compared(vec![a_plan().file("o.pdf")], vec![placed(&a_plan(), (1192, 842), "0.5 0 0 0.5 0 0", "").file("n.pdf")]);
    assert!(!a3.sheets[0].different);
}

#[test]
fn what_every_sheet_of_a_set_says_does_not_make_two_drawings_alike() {
    let notes: String = (0..50).map(|i| format!("BT /F1 4 Tf 700 {} Td (Note {} see clause {}) Tj ET ", 540 - i * 7, 100 + i, 2000 + i)).collect();
    let set = |shift: u64| {
        (0..6).map(|i| drawing(i + shift, &format!("A-{}", 101 + i), "Plan", 25).and(&notes).file(&format!("{i}.pdf"))).collect::<Vec<_>>()
    };
    let out = compared(set(1), set(50));
    assert_eq!(out.sheets.iter().filter(|s| s.different).count(), 6, "{:?}", out.sheets);
    let same = compared(set(1), set(1).into_iter().map(|f| SetFile { name: format!("n{}", f.name), ..f }).collect());
    assert!(same.sheets.iter().all(|s| !s.different && s.status == SheetStatus::Unchanged));
}

#[test]
fn a_doubt_a_person_confirmed_stays_on_record() {
    let set = |v: &str| [("P02", "a"), ("P03", "b"), ("A-201", "c")].map(|(n, f)| plan(n, 500.0, "3450").and(v).file(&format!("{f}.pdf"))).to_vec();
    let mut one = job(set(""), set("q Q "));
    let at = |job: &SetsJob, name: &str| {
        let is = |i: Option<usize>| i.is_some_and(|i| job.old.sheets[i].number.as_ref().unwrap().number == name);
        job.pairing.rows().iter().position(|r| is(r.old)).unwrap()
    };
    let (p02, p03) = (at(&one, "P02"), at(&one, "P03"));
    one.pairing.confirm(p02, true);
    let mut all = one.clone();
    one.pairing.confirm(p03, true);
    all.pairing.confirm_all();
    let of = |out: &SetsOutcome, name: &str| out.sheets.iter().find(|s| s.name == name).unwrap().clone();
    for (job, how) in [(&one, Settled::One), (&all, Settled::Together)] {
        let out = job.run(|_, _| true).unwrap();
        let p03 = of(&out, "P03");
        let said = p03.notes.join(" ");
        assert_eq!((p03.status, p03.confirmed), (SheetStatus::Unchanged, Some(how)), "{p03:?}");
        assert!(said.contains("may be a level") && said.contains("confirmed"), "{said}");
        assert_eq!(said.contains("all at once"), how == Settled::Together, "{said}");
        assert_eq!((of(&out, "P02").confirmed, of(&out, "A-201").confirmed), (Some(Settled::One), None));
        assert!(of(&out, "A-201").notes.is_empty());
        let summary = page_words(&out.bytes, 0);
        assert!(summary.contains("2 numbers in doubt were confirmed by a person"), "{summary}");
        assert_eq!(summary.contains("1 of them all at once"), how == Settled::Together, "{summary}");
        let mut session = Session::new();
        let id = session.open("r.pdf", None, out.bytes.clone(), None).unwrap();
        let marks: Vec<String> = session.get(id).unwrap().info.outline.iter().map(|o| o.title.clone()).collect();
        assert!(marks.iter().any(|m| m.starts_with("P03") && m.contains("confirmed")) && marks.contains(&"A-201".to_owned()), "{marks:?}");
    }
}

/// A sheet with these annotations.
fn marked(marks: &[&str]) -> Plan {
    let refs: String = (0..marks.len()).map(|i| format!("{} 0 R ", i + 6)).collect();
    let objects = marks.iter().map(|m| format!("<< /Type /Annot {m} >>").into_bytes()).collect();
    Plan { page: format!("/Annots [{refs}]"), objects, ..fine(0.0, "1", "") }
}

#[test]
fn comments_that_swap_places_are_answered_or_hold_a_list_are_compared() {
    let note = |x: u32, text: &str| format!("/Subtype /Text /Rect [{x} 500 {} 520] /C [1 1 0] /Contents ({text})", x + 20);
    let list = |v: &str| format!("/Subtype /Widget /FT /Ch /T (c) /V [(a) ({v})] /Rect [300 400 320 420]");
    let state = |v: &str| format!("/Subtype /Text /Rect [300 500 320 520] /F 2 /IRT 6 0 R /StateModel (Review) /State ({v}) /Contents ()");
    let changed = |old: &[&str], new: &[&str]| {
        let result = verdict(&marked(old), &marked(new));
        (result.status, result.notes.join(" "))
    };
    let (status, said) = changed(&[&note(300, "a"), &note(400, "b")], &[&note(300, "b"), &note(400, "a")]);
    assert!(status == SheetStatus::Changed && said.contains("text of comments"), "{said}");
    let (status, said) = changed(&[&list("x")], &[&list("y")]);
    assert!(status == SheetStatus::Changed && said.contains("text of comments"), "{said}");
    let (status, said) = changed(&[&note(300, "a"), &state("None")], &[&note(300, "a"), &state("Rejected")]);
    assert!(status == SheetStatus::Changed && said.contains("review status"), "{said}");
    // The same comments listed in another order say the same.
    assert_eq!(changed(&[&note(300, "a"), &note(400, "b")], &[&note(400, "b"), &note(300, "a")]).0, SheetStatus::Unchanged);
}

/// A title block with a centred number in a box of lines, and in the box to its right a value without a caption.
fn boxed(number: &str, beside: &str) -> Plan {
    let mut content = String::from("0 G 0.5 w ");
    for y in [40, 150, 190] {
        content += &format!("2050 {y} m 2344 {y} l S ");
    }
    for x in [2050, 2150, 2344] {
        content += &format!("{x} 40 m {x} 400 l S ");
    }
    content += &format!(
        "0 g BT /F1 5 Tf 2053 180 Td (Scale) Tj 0 -14 Td /F1 9 Tf (1 / 100) Tj ET BT /F1 5 Tf 2053 140 Td (Drawing No.) Tj ET \
         BT /F1 12 Tf 2095 120 Td ({number}) Tj ET BT /F1 12 Tf 2170 120 Td ({beside}) Tj ET "
    );
    Plan { content, ..a_plan() }
}

#[test]
fn the_lines_around_a_title_blocks_boxes_say_whose_a_value_is() {
    let upright = |p: Plan| p;
    let sideways = |p: Plan| placed(&p, (1684, 2384), "0 1 -1 0 1684 0", "");
    let turned = |p: Plan| placed(&p, (1684, 2384), "0 1 -1 0 1684 0", "/Rotate 90");
    for (way, lay) in [("upright", &upright as &dyn Fn(Plan) -> Plan), ("sideways", &sideways), ("turned", &turned)] {
        let set = read(vec![lay(boxed("A-101", "7788-20")).file("one.pdf"), lay(boxed("", "7788-20")).file("two.pdf")]);
        let numbers: Vec<_> = set.sheets.iter().map(|s| s.number.as_ref().map(|n| (n.number.as_str(), n.source, n.doubt.clone()))).collect();
        assert_eq!(numbers, [Some(("A-101", NumberSource::TitleBlock, None)), None], "{way}");
    }
}

#[test]
fn a_number_in_the_row_under_an_empty_box_is_not_compared_until_a_person_confirms_it() {
    for ruled in ["2050 112 m 2344 112 l S ", ""] {
        let sheet = |number: &str| {
            let empty = boxed("", "").content.replace(" l S ", if ruled.is_empty() { " l n " } else { " l S " });
            let number = format!("{ruled}BT /F1 12 Tf 2053 96 Td ({number}) Tj ET ");
            Plan { content: empty + &number, ..a_plan() }
        };
        let out = compared(vec![sheet("S-310").file("one.pdf")], vec![sheet("S-310").file("two.pdf")]);
        assert_eq!(out.sheets[0].status, SheetStatus::NotCompared, "{ruled}: {:?}", out.sheets);
    }
}
