//! Sheets as they are drawn, page to suggestion.

use std::sync::Arc;

use super::{PageScale, Reason, Suggestion};
use crate::{DocId, Edit, Session};
use pdfcraft_testkit::Pdf;

pub(super) const A1: (f64, f64) = (841.0, 594.0);
pub(super) const A2: (f64, f64) = (594.0, 420.0);
pub(super) const A3: (f64, f64) = (420.0, 297.0);

pub(super) fn pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

/// Words on a sheet: from the left and the top as parts of the page, in points high.
pub(super) type Item<'a> = (&'a str, f64, f64, f64);

pub(super) fn content((w, h): (f64, f64), items: &[Item], turned: bool) -> String {
    let mut out = String::new();
    for (text, x, y, size) in items {
        let (px, py) = (pt(w) * x, pt(h) * (1.0 - y));
        let text = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
        let turn = if turned { "0 1 -1 0" } else { "1 0 0 1" };
        out.push_str(&format!("BT /F1 {size} Tf {turn} {px} {py} Tm ({text}) Tj ET\n"));
    }
    out
}

/// A document with a page for each (size in mm, page entries, content).
pub(super) fn pages(list: &[((f64, f64), &str, String)]) -> Arc<Vec<u8>> {
    let kids: Vec<String> = (0..list.len()).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{}] /Count {} /Resources << /Font << /F1 3 0 R >> >> >>", kids.join(" "), list.len()))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    for (i, ((w, h), entries, content)) in list.iter().enumerate() {
        let own = if entries.contains("/MediaBox") { String::new() } else { format!("/MediaBox [0 0 {} {}]", pt(*w), pt(*h)) };
        pdf = pdf.obj(format!("<< /Type /Page /Parent 2 0 R {own} {entries} /Contents {} 0 R >>", 5 + i * 2)).stream("", content);
    }
    Arc::new(pdf.build())
}

pub(super) fn open(bytes: Arc<Vec<u8>>) -> (Session, DocId) {
    let mut s = Session::new();
    let id = s.open_new("set.pdf", bytes).unwrap();
    (s, id)
}

pub(super) fn read(bytes: Arc<Vec<u8>>) -> Vec<PageScale> {
    let (s, id) = open(bytes);
    s.get(id).unwrap().suggest_scales(&[]).unwrap()
}

pub(super) fn sheet(size: (f64, f64), items: &[Item]) -> Result<Suggestion, Reason> {
    read(pages(&[(size, "", content(size, items, false))])).remove(0).finding
}

/// The 1:N suggested for a sheet, or why none is.
fn ratio(size: (f64, f64), items: &[Item]) -> f64 {
    match sheet(size, items) {
        Ok(s) => s.ratio,
        Err(why) => panic!("{items:?}: {why}"),
    }
}

pub(super) fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b
}

/// A title block's cells round the bottom right corner, less the scale.
const BLOCK: [Item; 6] = [
    ("Project", 0.8, 0.84, 8.0),
    ("Drawing title", 0.8, 0.87, 8.0),
    ("Ground floor plan", 0.8, 0.885, 12.0),
    ("Drawn", 0.8, 0.95, 8.0),
    ("Date", 0.86, 0.95, 8.0),
    ("12/01/2024", 0.86, 0.965, 10.0),
];

fn with_block<'a>(items: &[Item<'a>]) -> Vec<Item<'a>> {
    BLOCK.iter().chain(items).copied().collect()
}

#[test]
fn a_stated_scale_is_read_however_it_is_written() {
    for (text, n) in [
        ("SCALE 1:100", 100.0),
        ("Scale: 1 : 100", 100.0),
        ("Scale 1/100", 100.0),
        ("SCALE 1:100 @ A1", 100.0),
        ("Scale @ A1: 1:100", 100.0),
        ("Scale 1:50@A1", 50.0),
        ("Scale (A1) 1:200", 200.0),
        ("SCALES: 1:1250 at A1", 1250.0),
        ("Scale 1:1,250 @ A1", 1250.0),
        ("Scale 1:1 250 @ A1", 1250.0),
        ("Scale 1:2.5 @ A1", 2.5),
        ("GROUND FLOOR PLAN - SCALE 1:100", 100.0),
        ("Scale 1:100 Date 12/01/24 Drawn AB", 100.0),
        ("1:100 @ A1", 100.0),
        ("1:50 @ A1 / 1:100 @ A3", 50.0),
        ("1:50/1:100 @ A1/A3", 50.0),
        ("A1 1:50 A3 1:100", 50.0),
    ] {
        let found = sheet(A1, &[(text, 0.7, 0.9, 10.0)]);
        assert!(found.as_ref().is_ok_and(|s| close(s.ratio, n) && !s.adjusted()), "{text}: {found:?}");
        assert!(found.is_ok_and(|s| text.contains(&s.words)), "the words it came from are the sheet's own");
    }
}

#[test]
fn the_value_is_found_beside_or_under_its_label() {
    assert!(close(ratio(A1, &[("SCALE", 0.7, 0.9, 7.0), ("1:100 @ A1", 0.76, 0.9, 10.0)]), 100.0));
    // A row of headings, the values under them.
    let row = [
        ("SCALE", 0.70, 0.90, 7.0),
        ("DATE", 0.76, 0.90, 7.0),
        ("FALL", 0.82, 0.90, 7.0),
        ("1:100", 0.70, 0.912, 11.0),
        ("12/01/24", 0.76, 0.912, 11.0),
        ("1:80", 0.82, 0.912, 11.0),
    ];
    assert!(close(ratio(A1, &row), 100.0));
    // Two lines under one label, for two sizes of paper.
    let stacked = [("Scale", 0.7, 0.9, 7.0), ("1:50 @ A1", 0.7, 0.912, 10.0), ("1:100 @ A3", 0.7, 0.93, 10.0)];
    assert!(close(ratio(A1, &stacked), 50.0));
    assert!(close(ratio(A3, &stacked), 100.0));
}

#[test]
fn text_turned_up_the_side_of_the_sheet_reads_the_same() {
    let bytes = pages(&[(A1, "", content(A1, &[("SCALE", 0.95, 0.6, 7.0), ("1:200 @ A1", 0.95, 0.5, 10.0)], true))]);
    assert!(close(read(bytes)[0].finding.as_ref().unwrap().ratio, 200.0));
    // A portrait page shown turned to landscape.
    let turned = content((A1.1, A1.0), &[("SCALE 1:200 @ A1", 0.9, 0.5, 10.0)], true);
    let bytes = pages(&[((A1.1, A1.0), "/Rotate 90", turned)]);
    assert!(close(read(bytes)[0].finding.as_ref().unwrap().ratio, 200.0));
}

#[test]
fn a_sheet_printed_smaller_has_its_scale_adjusted_and_says_so() {
    let two_down = sheet(A3, &[("SCALE 1:100 @ A1", 0.7, 0.9, 10.0)]).unwrap();
    assert!(close(two_down.ratio, 200.0) && close(two_down.stated, 100.0) && two_down.adjusted());
    assert!(two_down.notes().iter().any(|n| n.to_string().contains("A1") && n.to_string().contains("A3")), "{:?}", two_down.notes());
    let one_down = sheet(A2, &[("SCALE 1:100 @ A1", 0.7, 0.9, 10.0)]).unwrap();
    assert!(close(one_down.ratio, 100.0 * std::f64::consts::SQRT_2));
    // Enlarged.
    assert!(close(ratio(A1, &[("SCALE 1:200 @ A3", 0.7, 0.9, 10.0)]), 100.0));
    // The size may stand in a cell of its own.
    assert!(close(ratio(A3, &[("SCALE 1:100", 0.7, 0.9, 10.0), ("Sheet size", 0.7, 0.94, 8.0), ("A1", 0.76, 0.94, 8.0)]), 200.0));
    assert!(close(ratio(A3, &[("SCALE 1:100", 0.7, 0.9, 10.0), ("ORIGINAL SHEET SIZE A1", 0.7, 0.94, 8.0)]), 200.0));
    // Portrait paper is the same paper.
    assert!(close(ratio((A3.1, A3.0), &[("SCALE 1:100 @ A1", 0.6, 0.9, 10.0)]), 200.0));
}

#[test]
fn of_several_sizes_the_one_for_this_page_is_used() {
    let pair = [("SCALE 1:50 @ A1 / 1:100 @ A3", 0.6, 0.9, 10.0)];
    let (large, small) = (sheet(A1, &pair).unwrap(), sheet(A3, &pair).unwrap());
    assert!(close(large.ratio, 50.0) && !large.adjusted());
    assert!(close(small.ratio, 100.0) && !small.adjusted());
    // Neither size is this page's, but both come to the same.
    assert!(close(ratio(A2, &pair), 50.0 * std::f64::consts::SQRT_2));
    // They do not come to the same, so there is nothing to go by.
    let odd = sheet(A2, &[("SCALE 1:50 @ A1 / 1:200 @ A3", 0.6, 0.9, 10.0)]);
    assert!(matches!(odd, Err(Reason::Competing { .. })), "{odd:?}");
}

#[test]
fn a_size_that_does_not_explain_the_page_gives_no_suggestion() {
    let odd = sheet((700.0, 500.0), &[("SCALE 1:100 @ A1", 0.6, 0.9, 10.0)]);
    assert!(matches!(odd, Err(Reason::PageSize { .. })), "{odd:?}");
    for words in ["Scale 1:100 @ B1", "Scale 1:100 @ 1000 x 707", "Scale 1:100 @ A1+", "Scale 1:100 @ A1/A2", "Scale 1:100 @ A9"] {
        let found = sheet(A3, &[(words, 0.6, 0.9, 10.0)]);
        assert!(matches!(found, Err(Reason::Unclear { .. })), "{words}: {found:?}");
    }
    // A sheet size nobody ties to the scale, and not this page's.
    let loose = sheet(A3, &with_block(&[("Scale", 0.8, 0.91, 7.0), ("1:100", 0.8, 0.925, 10.0), ("A1", 0.86, 0.925, 10.0)]));
    assert!(matches!(loose, Err(Reason::Unclear { .. })), "{loose:?}");
    // Without any, the scale is offered as it is stated, saying that nothing says which size it was drawn at.
    let plain = sheet(A3, &[("SCALE 1:100", 0.7, 0.9, 10.0)]).unwrap();
    assert!(close(plain.ratio, 100.0) && !plain.notes().is_empty());
}

#[test]
fn ratios_that_are_not_scales_are_passed_over() {
    let others = [
        ("Fall 1:40", 0.2, 0.2, 10.0),
        ("1:80", 0.3, 0.3, 10.0),
        ("Ramp 1:12 max", 0.3, 0.4, 10.0),
        ("Concrete mix 1:2:4", 0.3, 0.5, 10.0),
        ("Mortar 1:1:6", 0.3, 0.55, 10.0),
        ("Meeting 1:30 pm", 0.3, 0.6, 10.0),
        ("Date 1/12/2024", 0.3, 0.65, 10.0),
        ("Sheet 1/20", 0.3, 0.7, 10.0),
    ];
    let alone = sheet(A1, &others);
    assert!(matches!(alone, Err(Reason::NotFound { .. })), "{alone:?}");
    let mut all = others.to_vec();
    all.push(("SCALE 1:100 @ A1", 0.7, 0.9, 10.0));
    let found = sheet(A1, &all).unwrap();
    assert!(close(found.ratio, 100.0));
    assert!(found.notes().iter().any(|n| n.to_string().contains("1:40")), "what was passed over is named: {:?}", found.notes());
}

#[test]
fn what_looks_like_a_scale_beside_the_label_but_is_not_one_is_never_read_as_one() {
    for words in [
        "Scale 1:2:4",
        "Scale 1/12/2024",
        "Scale 1:30 pm",
        "Scale 11:30",
        "Scale 1:00",
        "Scale 1:1O0",
        "Scale 1:1 0 0",
        "Scale 1/8\" = 1'-0\"",
        "Scale 1:37",
        "Scale 1:",
        "Scale 1:99999999999999999999",
        "Scale 1:1.250",
        "Scale 2:1",
        "Scale 1:100%",
    ] {
        let found = sheet(A1, &with_block(&[(words, 0.8, 0.91, 10.0)]));
        assert!(found.is_err(), "{words}: {found:?}");
    }
}

#[test]
fn a_ratio_alone_in_the_title_block_is_its_scale_but_alone_on_the_drawing_is_not() {
    assert!(close(ratio(A1, &with_block(&[("1:100", 0.8, 0.92, 10.0), ("1:20", 0.3, 0.3, 10.0)])), 100.0));
    assert!(matches!(sheet(A1, &with_block(&[("1:100", 0.3, 0.3, 10.0)])), Err(Reason::NotFound { .. })));
    // Words beside it in the same cell say it is something else.
    assert!(matches!(sheet(A1, &with_block(&[("Falls 1:100", 0.8, 0.92, 10.0)])), Err(Reason::NotFound { .. })));
}

#[test]
fn sheets_with_no_one_scale_get_no_suggestion_and_the_reason() {
    for words in ["NTS", "N.T.S.", "Not to scale", "NOT TO SCALE @ A1"] {
        let found = sheet(A1, &with_block(&[("SCALE", 0.8, 0.91, 7.0), (words, 0.8, 0.925, 10.0)]));
        assert!(matches!(found, Err(Reason::NotToScale { .. })), "{words}: {found:?}");
    }
    for words in ["As shown", "AS INDICATED @ A1", "As noted", "Varies", "Various", "1:50 / as shown", "1:50 unless noted otherwise"] {
        for items in [vec![("SCALE", 0.8, 0.91, 7.0), (words, 0.86, 0.91, 10.0)], vec![("SCALE", 0.8, 0.91, 7.0), (words, 0.8, 0.925, 10.0)]] {
            let found = sheet(A1, &with_block(&items));
            assert!(matches!(found, Err(Reason::Varies { .. })), "{items:?}: {found:?}");
        }
    }
    let found = sheet(A1, &with_block(&[("Scale", 0.8, 0.91, 7.0), ("As shown", 0.8, 0.925, 10.0)])).unwrap_err().to_string();
    assert!(found.contains("As shown"), "the reason quotes the sheet: {found}");
}

#[test]
fn part_of_a_sheet_at_another_scale_or_none_gives_no_suggestion() {
    let title = ("SCALE 1:100 @ A1", 0.8, 0.91, 10.0);
    let detail = sheet(A1, &with_block(&[title, ("DETAIL A SCALE 1:20", 0.2, 0.5, 10.0)]));
    let Err(Reason::Competing { scales }) = &detail else { panic!("{detail:?}") };
    assert!(scales.iter().any(|s| s == "1:100") && scales.iter().any(|s| s == "1:20"), "{scales:?}");
    assert!(matches!(sheet(A1, &with_block(&[title, ("KEY PLAN NTS", 0.2, 0.5, 10.0)])), Err(Reason::NotToScale { .. })));
    assert!(matches!(sheet(A1, &[("Scale 1:50, 1:100 @ A1", 0.6, 0.9, 10.0)]), Err(Reason::Competing { .. })));
    // The same scale said twice is one scale, also on a sheet printed smaller.
    let twice = with_block(&[title, ("PLAN SCALE 1:100", 0.2, 0.5, 10.0)]);
    assert!(close(ratio(A1, &twice), 100.0) && close(ratio(A3, &twice), 200.0));
}

#[test]
fn ordinary_notes_about_scaling_do_not_stand_in_the_way() {
    let notes = [
        ("DO NOT SCALE FROM THIS DRAWING", 0.1, 0.85, 8.0),
        ("Do not scale", 0.1, 0.87, 8.0),
        ("Ceiling height varies", 0.1, 0.89, 8.0),
        ("Fix cladding as shown on detail 4", 0.1, 0.91, 8.0),
        ("See large scale details", 0.1, 0.93, 8.0),
        ("Rev A Scale amended from 1:100 to 1:50", 0.1, 0.95, 8.0),
    ];
    let mut all = with_block(&[("SCALE", 0.8, 0.91, 7.0), ("1:50 @ A1", 0.8, 0.925, 10.0)]);
    all.extend(notes);
    assert!(close(ratio(A1, &all), 50.0));
    assert!(matches!(sheet(A1, &notes), Err(Reason::NotFound { .. })));
}

#[test]
fn a_page_without_text_says_to_recognize_it_first() {
    let found = read(pages(&[(A1, "", "0 0 100 100 re S".into()), (A1, "", content(A1, &[("Received", 0.1, 0.1, 9.0)], false))]));
    assert_eq!(found[0].finding, Err(Reason::NoText));
    assert!(found[0].finding.as_ref().unwrap_err().needs_recognition());
    // A scan with a stamp typed on it is as good as none.
    assert!(found[1].finding.as_ref().unwrap_err().needs_recognition());
    let full = sheet(A1, &with_block(&[("General notes to be read with the specification", 0.1, 0.1, 9.0)]));
    assert!(!full.unwrap_err().needs_recognition());
}

#[test]
fn chosen_pages_are_read_once_each_and_in_order() {
    let page = |text: &str| (A1, "", content(A1, &[(text, 0.7, 0.9, 10.0)], false));
    let (s, id) = open(pages(&[page("Scale 1:50"), page("Scale 1:100"), page("Scale 1:200")]));
    let doc = s.get(id).unwrap();
    let found = doc.suggest_scales(&[2, 0, 2]).unwrap();
    assert_eq!(found.iter().map(|p| p.page).collect::<Vec<_>>(), [0, 2]);
    assert!(close(found[1].finding.as_ref().unwrap().ratio, 200.0));
    assert!(doc.suggest_scales(&[3]).is_err());
    let mut asked = 0;
    let stopped = super::suggest(doc.export_source(), &[], |n| {
        asked = n;
        n < 1
    });
    assert!(stopped.is_err() && asked == 1, "it can be stopped between pages");
}

#[test]
fn a_page_in_large_user_units_is_the_size_it_shows() {
    let content = "BT /F1 5 Tf 800 80 Td (SCALE 1:100 @ A1) Tj ET".to_string();
    let entries = format!("/UserUnit 2 /MediaBox [0 0 {} {}]", pt(A1.0) / 2.0, pt(A1.1) / 2.0);
    let bytes = pages(&[(A1, &entries, content)]);
    let (mut s, id) = open(bytes);
    let found = s.get(id).unwrap().suggest_scales(&[]).unwrap().remove(0).finding.unwrap();
    assert!(close(found.ratio, 100.0) && !found.adjusted());
    // And applied, a tenth of a metre of paper is ten metres.
    let edit = super::scale_edit(s.get(id).unwrap(), &[(0, found.ratio)], false).unwrap();
    s.apply(id, edit).unwrap();
    assert!((length(&s, id, 0, pt(100.0)) - 10.0).abs() < 1e-6);
}

/// What `points` of page `page` measure in metres.
fn length(s: &Session, id: DocId, page: usize, points: f64) -> f64 {
    let doc = s.get(id).unwrap();
    let (a, b) = (doc.measurement_to_user(page, [50.0, 50.0]).unwrap(), doc.measurement_to_user(page, [50.0 + points, 50.0]).unwrap());
    let scale = doc.measurement_scale(page, a).unwrap();
    assert_eq!(scale.unit, "m");
    crate::measure::reading(crate::measure::Kind::Distance, &[a, b], &scale).unwrap().value
}

#[test]
fn chosen_scales_go_on_as_one_step_and_leave_measurements_alone_unless_asked() {
    let page = |text: &str| (A1, "", content(A1, &[(text, 0.7, 0.9, 10.0)], false));
    let (mut s, id) = open(pages(&[page("Scale 1:50"), page("Scale 1:100"), page("Scale 1:200")]));
    let line = |s: &Session| {
        let doc = s.get(id).unwrap();
        crate::measure::NewMeasurement {
            page: 0,
            kind: crate::measure::Kind::Distance,
            points: vec![[100.0, 100.0], [200.0, 100.0]],
            scale: doc.measurement_scale(0, [100.0, 100.0]).unwrap(),
            style: crate::Style::default(),
            label: String::new(),
            author: "a".into(),
            extras: Default::default(),
        }
    };
    let add = Edit::AddMeasurement(line(&s));
    s.apply(id, add).unwrap();
    let value = |s: &Session| s.get(id).unwrap().measurements().unwrap().measurements[0].reading.value;
    let before = value(&s);
    assert_eq!(super::scales_set(s.get(id).unwrap()).iter().filter(|p| !p.is_empty()).count(), 0);
    let edit = super::scale_edit(s.get(id).unwrap(), &[(0, 50.0), (2, 200.0)], false).unwrap();
    s.apply(id, edit).unwrap();
    assert!(close(length(&s, id, 0, pt(100.0)), 5.0) && close(length(&s, id, 2, pt(100.0)), 20.0));
    let set = super::scales_set(s.get(id).unwrap());
    assert!(!set[0].is_empty() && set[1].is_empty() && !set[2].is_empty(), "a page not chosen is left as it was");
    assert_eq!(value(&s), before, "existing measurements stay as they are");
    s.undo(id).unwrap();
    assert!(super::scales_set(s.get(id).unwrap()).iter().all(Vec::is_empty), "one undo takes them all off");
    let edit = super::scale_edit(s.get(id).unwrap(), &[(0, 50.0)], true).unwrap();
    s.apply(id, edit).unwrap();
    assert!(value(&s) != before, "asked to, it corrects them");
    for bad in [&[][..], &[(9, 50.0)], &[(0, 0.0)], &[(0, f64::NAN)], &[(0, 50.0), (0, 100.0)]] {
        assert!(super::scale_edit(s.get(id).unwrap(), bad, false).is_err(), "{bad:?}");
    }
}

#[test]
fn a_scale_over_part_of_a_page_counts_as_set() {
    let (mut s, id) = open(pages(&[(A1, "", String::new())]));
    let scale = crate::measure::Scale::new(0.1, "m", 2).unwrap();
    s.apply(id, Edit::SetMeasurementScale { page: 0, bbox: [0.0, 0.0, 50.0, 50.0], name: "Detail".into(), scale }).unwrap();
    let set = super::scales_set(s.get(id).unwrap()).remove(0);
    assert!(set.len() == 1 && set[0].part, "{set:?}");
    let edit = super::scale_edit(s.get(id).unwrap(), &[(0, 50.0)], false).unwrap();
    s.apply(id, edit).unwrap();
    let set = super::scales_set(s.get(id).unwrap()).remove(0);
    assert!(set.len() == 2 && !set[1].part, "one over all of it is not a part: {set:?}");
}

#[test]
fn a_file_that_does_not_allow_copying_says_what_to_do_instead() {
    let bytes = pages(&[(A1, "", content(A1, &[("SCALE 1:100 @ A1", 0.7, 0.9, 10.0)], false))]);
    let mut doc = pdfcraft_cos::Document::open(bytes).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        permissions: 0b100100,
        encrypt_metadata: true,
        seed: [5; 32],
    })
    .unwrap();
    let (mut s, id) = open(Arc::new(pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()));
    let refused = s.get(id).unwrap().suggest_scales(&[]).unwrap_err().to_string();
    assert!(refused.contains("copied") && refused.contains("by hand") && refused.contains("Measure"), "{refused}");
    // Setting one by hand is a comment, which it does allow.
    let edit = super::scale_edit(s.get(id).unwrap(), &[(0, 50.0)], false).unwrap();
    s.apply(id, edit).unwrap();
}

#[test]
fn hostile_sheets_end_in_an_answer() {
    let mut words = String::from("BT /F1 1 Tf 1 1 Td ");
    for i in 0..6000 {
        words.push_str(&format!(
            "({}) Tj {} {} Td ",
            ["SCALE", "1:", "1:100", "@", "A1", "/", ":::::", "1/1/1/1"][i % 8],
            (i * 37) % 11,
            (i * 13) % 7
        ));
    }
    words.push_str("ET");
    let long = format!("BT /F1 1 Tf 1 9 Td (Scale {}) Tj ET", "1:".repeat(20_000));
    let digits = format!("BT /F1 1 Tf 1 9 Td (Scale 1:{}) Tj ET", "9".repeat(20_000));
    let huge = "BT /F1 1 Tf 1e30 0 0 1e30 0 0 Tm (Scale 1:100) Tj ET BT /F1 0 Tf 5 5 Td (Scale 1:50) Tj ET".to_string();
    let found = read(pages(&[(A1, "", words), (A1, "", long), (A1, "", digits), (A1, "", huge)]));
    assert_eq!(found.len(), 4);
    assert!(found[..3].iter().all(|p| p.finding.is_err()), "{found:?}");
}
