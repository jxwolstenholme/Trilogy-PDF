//! Ordinary sheets whose title blocks are easily misread: what is offered, and what may start ticked.

use super::tests::{A1, A2, A3, Item, close, content, pages, pt, read, sheet};
use super::{Reason, Suggestion};

/// A title block of cells down the right edge, a heading over each value, less the scale's.
const STRIP: [Item; 10] = [
    ("Client", 0.88, 0.80, 5.5),
    ("Example Developments Ltd", 0.88, 0.813, 11.0),
    ("Project", 0.88, 0.83, 5.5),
    ("Riverside Wharf", 0.88, 0.845, 14.0),
    ("Drawing title", 0.88, 0.87, 5.5),
    ("Proposed Plan", 0.88, 0.89, 14.0),
    ("Drawn by", 0.95, 0.945, 5.5),
    ("JS", 0.95, 0.957, 9.0),
    ("Drawing number", 0.88, 0.965, 5.5),
    ("Revision", 0.96, 0.965, 5.5),
];
const LABEL: Item = ("Scale", 0.88, 0.945, 5.5);
const SIZED: Item = ("1:100 @ A1", 0.88, 0.957, 9.0);
const PLAIN: Item = ("1:100", 0.88, 0.957, 9.0);

fn strip<'a>(items: &[Item<'a>]) -> Vec<Item<'a>> {
    STRIP.iter().chain(items).copied().collect()
}

/// The words of an A1 sheet printed on paper of `size`, their letters smaller with it.
fn printed<'a>(size: (f64, f64), items: &[Item<'a>]) -> Vec<Item<'a>> {
    items.iter().map(|(text, x, y, points)| (*text, *x, *y, points * size.0 / A1.0)).collect()
}

/// Offered at 1:`n` on a sheet of `size`, and whether it may start ticked.
#[track_caller]
fn offers(size: (f64, f64), items: &[Item], n: f64, ticked: bool) -> Suggestion {
    match sheet(size, &printed(size, &strip(items))) {
        Ok(s) => {
            assert!(close(s.ratio, n), "{items:?}: {s:?}");
            assert_eq!(s.certain(), ticked, "{items:?}: {s:?}");
            assert!(ticked || !s.notes().is_empty(), "left unticked without a reason: {s:?}");
            s
        }
        Err(why) => panic!("{items:?}: {why}"),
    }
}

#[track_caller]
fn none(size: (f64, f64), items: &[Item]) -> String {
    match sheet(size, &printed(size, &strip(items))) {
        Ok(s) => panic!("{items:?} was read as {s:?}"),
        Err(why) => why.to_string(),
    }
}

fn says(s: &Suggestion, words: &str) -> bool {
    s.notes().iter().any(|n| n.to_string().contains(words))
}

#[test]
fn only_a_scale_of_the_title_block_with_its_paper_size_starts_ticked() {
    offers(A1, &[LABEL, SIZED], 100.0, true);
    offers(A3, &[LABEL, SIZED], 200.0, true);
    offers(A1, &[SIZED], 100.0, true);
    // No size: a reduced print would look the same.
    let plain = offers(A1, &[LABEL, PLAIN], 100.0, false);
    assert!(plain.notes().first().is_some_and(|n| n.to_string().contains("paper size")), "said first: {:?}", plain.notes());
    offers(A1, &[PLAIN], 100.0, false);
    // A size, but no title block round it.
    let loose = sheet(A1, &[("SCALE 1:100 @ A1", 0.7, 0.9, 10.0)]).unwrap();
    assert!(!loose.certain() && says(&loose, "title block"), "{:?}", loose.notes());
}

#[test]
fn a_code_in_the_next_cell_is_no_paper_size() {
    for (heading, x) in [("Status", 0.915), ("Rev", 0.915), ("Status", 0.93)] {
        let s = offers(A1, &[LABEL, PLAIN, (heading, x, 0.945, 5.5), ("A3", x, 0.957, 9.0)], 100.0, false);
        assert!(s.drawn_on.is_none() && says(&s, "paper size"), "{heading}: {s:?}");
    }
    // On a reduced sheet too.
    let heading = [("Purpose", 0.915, 0.945, 5.5), ("A1", 0.915, 0.957, 9.0)];
    offers(A3, &[LABEL, PLAIN, heading[0], heading[1]], 100.0, false);
    // So near that it reads as one line with the scale.
    let s = offers(A1, &[LABEL, PLAIN, ("A3", 0.8925, 0.957, 9.0)], 100.0, false);
    assert!(s.drawn_on.is_none(), "{s:?}");
    // On a page of that size it does not take the warning away either.
    let s = offers(A3, &[LABEL, PLAIN, ("Plot A3", 0.84, 0.82, 8.0)], 100.0, false);
    assert!(s.drawn_on.is_none() && says(&s, "paper size"), "{s:?}");
    // What ties a size to the scale: "@", brackets, a heading.
    for size in ["@ A1", "(A1)"] {
        assert_eq!(offers(A3, &[LABEL, PLAIN, (size, 0.90, 0.957, 9.0)], 200.0, true).drawn_on, Some(1));
    }
    assert_eq!(offers(A3, &[LABEL, PLAIN, ("Sheet size", 0.93, 0.92, 5.5), ("A1", 0.93, 0.932, 9.0)], 200.0, true).drawn_on, Some(1));
}

#[test]
fn a_scale_label_that_says_nothing_readable_is_not_filled_from_elsewhere() {
    let fall = ("1:40", 0.90, 0.85, 7.0);
    for items in [
        vec![LABEL, fall],
        vec![LABEL, ("See drawing", 0.88, 0.957, 9.0), fall],
        vec![("Scale: See drawing", 0.88, 0.957, 9.0), fall],
        vec![LABEL, ("DETAIL A SCALE 1:20", 0.3, 0.5, 9.0)],
        vec![LABEL, ("Location plan", 0.88, 0.70, 7.0), ("1:1250 @ A1", 0.88, 0.713, 7.0)],
    ] {
        let why = none(A1, &items);
        assert!(why.contains("Scale"), "{items:?}: {why}");
    }
    assert!(none(A1, &[LABEL, ("See drawing", 0.88, 0.957, 9.0), fall]).contains("See drawing"));
}

#[test]
fn a_stray_ratio_near_the_title_block_is_not_its_scale() {
    none(A1, &[("1:40", 0.80, 0.90, 7.0)]);
    // With a paper size it is somebody's scale, but perhaps only that of the detail beside the block.
    offers(A1, &[("1:20 @ A1", 0.80, 0.90, 7.0)], 20.0, false);
}

#[test]
fn an_inset_does_not_speak_for_the_sheet() {
    // Only insets state a scale.
    none(A1, &[("Location plan 1:1250 @ A1", 0.1, 0.3, 9.0), ("Block plan 1:500", 0.5, 0.5, 9.0)]);
    none(A1, &[("Location plan 1:1250 @ A1", 0.1, 0.3, 9.0)]);
    // The sheet has its own.
    for label in ["Scale(s)", "SCALES", "Scale (s):"] {
        offers(A1, &[(label, 0.88, 0.945, 5.5), SIZED], 100.0, true);
        none(A1, &[(label, 0.88, 0.945, 5.5), PLAIN, ("Location plan 1:1250 @ A1", 0.5, 0.3, 7.0)]);
        none(A1, &[(label, 0.88, 0.945, 5.5), PLAIN, ("KEY PLAN Scale 1:1250", 0.5, 0.3, 7.0)]);
    }
    // A key plan in the title block itself.
    offers(A1, &[("KEY PLAN", 0.88, 0.70, 7.0), ("Scale 1:1250 @ A1", 0.88, 0.713, 7.0)], 1250.0, false);
}

#[test]
fn two_scales_in_one_cell_are_not_read_as_the_first() {
    for words in [
        "Scale 1:200 Site 1:100 Plans @ A1",
        "Scale: 1:100 Plans, 1:20 Details",
        "Scale 1:200 @ A1 Site 1:100 @ A1 Plans",
        "Scale 1:100 @ A1 Details as shown",
    ] {
        none(A1, &[(words, 0.86, 0.957, 6.0)]);
    }
    none(A1, &[LABEL, ("1:200 Site 1:100 Plans", 0.88, 0.957, 6.0)]);
    offers(A1, &[("Scale 1:200 @ A1 Site", 0.88, 0.957, 6.0)], 200.0, false);
}

#[test]
fn views_titled_at_other_scales_are_named_and_leave_it_unticked() {
    for view in [
        vec![("Section A-A 1:20", 0.5, 0.5, 10.0)],
        vec![("Detail 2 (1:5)", 0.5, 0.5, 10.0)],
        vec![("Stair Section", 0.5, 0.5, 10.0), ("1 : 20", 0.5, 0.509, 7.0)],
        vec![("Stair Section", 0.5, 0.5, 10.0), ("1 : 20", 0.57, 0.5, 10.0)],
    ] {
        let items: Vec<Item> = [LABEL, SIZED].into_iter().chain(view).collect();
        let s = offers(A1, &items, 100.0, false);
        assert!(says(&s, "views") && (says(&s, "1:20") || says(&s, "1:5")), "{:?}", s.notes());
    }
    // Views at the sheet's own scale, falls, notes and old revisions are no other scales.
    let ordinary = [
        LABEL,
        SIZED,
        ("Ground floor plan 1:100", 0.1, 0.5, 10.0),
        ("Fall 1:50", 0.3, 0.5, 7.0),
        ("Ramp", 0.35, 0.4, 7.0),
        ("1:20", 0.35, 0.408, 7.0),
        ("1:80", 0.4, 0.3, 7.0),
        ("Door D12 moved 1:50 details added", 0.5, 0.6, 6.0),
        ("2. Falls to be 1:50 to gullies.", 0.5, 0.62, 6.0),
    ];
    let s = offers(A1, &ordinary, 100.0, true);
    assert!(says(&s, "1:50"), "still named as passed over: {:?}", s.notes());
}

#[test]
fn a_date_or_a_sheet_number_beside_or_under_the_scale_ends_it() {
    for (x, y) in [(0.922, 0.957), (0.9245, 0.957), (0.93, 0.957), (0.88, 0.969)] {
        for text in ["14/03/2024", "14.03.24", "14-03-2024", "2024-03-14", "03/24", "1/20"] {
            offers(A1, &[LABEL, SIZED, (text, x, y, 8.0)], 100.0, true);
        }
    }
    let both = ("1:100 @ A1 / 1:200 @ A3", 0.86, 0.957, 6.0);
    let label = ("Scale", 0.86, 0.945, 5.5);
    for (paper, n) in [(A1, 100.0), (A3, 200.0)] {
        offers(paper, &[label, both, ("14/03/2024", 0.917, 0.957, 8.0)], n, true);
        offers(paper, &[LABEL, ("1:100 @ A1 (1:200 @ A3)", 0.88, 0.957, 6.0), ("14/03/2024", 0.937, 0.957, 8.0)], n, true);
        offers(paper, &[LABEL, ("1:100 (A1), 1:200 (A3)", 0.88, 0.957, 6.0), ("14/03/2024", 0.935, 0.957, 8.0)], n, true);
    }
    // A blank scale next to them stays blank.
    for text in ["14/03/2024", "1/20"] {
        none(A1, &[LABEL, (text, 0.90, 0.945, 8.0)]);
    }
}

#[test]
fn common_ways_to_name_a_second_size_or_an_exception_are_read() {
    let half = [LABEL, ("1:100 @ A1 (half size @ A3)", 0.88, 0.957, 6.0)];
    offers(A3, &half, 200.0, true);
    offers(A1, &half, 100.0, true);
    none(A1, &[LABEL, ("1:100 @ A1 (half size @ A2)", 0.88, 0.957, 6.0)]);
    // A row for each size.
    let rows = [("SCALE @ A1:", 0.85, 0.80, 7.0), ("1:100", 0.88, 0.80, 8.0), ("SCALE @ A3:", 0.85, 0.809, 7.0), ("1:200", 0.88, 0.809, 8.0)];
    let block = strip(&rows)[4..].to_vec();
    for (paper, n) in [(A1, 100.0), (A3, 200.0)] {
        let s = sheet(paper, &printed(paper, &block)).unwrap();
        assert!(close(s.ratio, n), "{s:?}");
    }
    // An exception is somewhere on the sheet.
    for words in ["1:100 @ A1 U.N.O.", "1:100 @ A1 UNO", "1:100 @ A1 unless noted otherwise"] {
        let s = offers(A1, &[LABEL, (words, 0.88, 0.957, 6.0)], 100.0, false);
        assert!(says(&s, "unless"), "{:?}", s.notes());
    }
}

#[test]
fn a_stroke_is_a_scale_only_with_more_to_say_so() {
    // "Sheet 1 of 20" under a label whose value stands over it.
    none(A1, &[("1:100", 0.88, 0.935, 9.0), LABEL, ("1/20", 0.88, 0.957, 9.0), ("Sheet", 0.88, 0.967, 5.5)]);
    offers(A1, &[LABEL, ("1/100 (A1)", 0.88, 0.957, 9.0)], 100.0, true);
    offers(A1, &[("Scale 1/100", 0.88, 0.957, 9.0)], 100.0, false);
}

#[test]
fn two_scales_without_a_size_are_two_scales() {
    let found = sheet(A1, &strip(&[LABEL, PLAIN, ("PLAN SCALE 1:50", 0.3, 0.5, 9.0)]));
    let Err(Reason::Competing { scales }) = &found else { panic!("{found:?}") };
    assert_eq!(scales.len(), 2);
}

#[test]
fn other_words_in_the_scale_cell_make_it_unclear() {
    let found = sheet(A1, &strip(&[LABEL, ("1:80 fall", 0.88, 0.957, 9.0)]));
    assert!(matches!(found, Err(Reason::Unclear { .. })), "{found:?}");
}

#[test]
fn a_cell_without_a_label_needs_headings_round_it_and_the_place_of_a_title_block() {
    // The place, but no headings.
    assert!(matches!(sheet(A1, &[("1:100", 0.9, 0.95, 9.0)]), Err(Reason::NotFound { .. })));
    // The headings, but in the middle of the drawing: a door schedule.
    let schedule: Vec<Item> = strip(&[PLAIN]).into_iter().map(|(t, x, y, s)| (t, x - 0.6, y - 0.4, s)).collect();
    assert!(matches!(sheet(A1, &schedule), Err(Reason::NotFound { .. })));
}

#[test]
fn letters_drawn_twice_are_read_once() {
    for x in [0.88, 0.8801, 0.8803] {
        offers(A1, &[LABEL, SIZED, ("1:100 @ A1", x, 0.957, 9.0)], 100.0, true);
    }
}

#[test]
fn a_page_cropped_to_part_of_its_sheet_is_not_taken_for_a_reduced_print() {
    let page = |size: (f64, f64), entries: &str, items: &[Item]| read(pages(&[(size, entries, content(size, items, false))])).remove(0).finding;
    let block = strip(&[LABEL, SIZED]);
    let crop = format!("/CropBox [{} 0 {} {}]", pt(A1.0 - A2.0), pt(A1.0), pt(A2.1));
    let cropped = page(A1, &crop, &block);
    assert!(cropped.as_ref().is_err_and(|w| w.to_string().contains("cropped")), "{cropped:?}");
    // Bleed cut off or left on is no other sheet.
    let bleed = (A1.0 + 10.0, A1.1 + 10.0);
    let trimmed = format!("/CropBox [{} {} {} {}]", pt(5.0), pt(5.0), pt(A1.0 + 5.0), pt(A1.1 + 5.0));
    for entries in ["", &trimmed] {
        assert!(page(bleed, entries, &block).is_ok_and(|s| close(s.ratio, 100.0) && s.certain()));
    }
}

#[test]
fn a_page_of_no_standard_size_gets_no_scale_without_a_paper_size() {
    let why = none((700.0, 500.0), &[LABEL, PLAIN]);
    assert!(why.contains("700") && why.contains("paper size"), "{why}");
}

#[test]
fn a_strip_along_the_bottom_of_a_small_sheet_is_a_title_block() {
    let strip = [
        ("PROJECT", 0.03, 0.93, 5.5),
        ("Site location plan", 0.03, 0.95, 10.0),
        ("SCALE", 0.31, 0.93, 5.5),
        ("1:1250 @ A3", 0.31, 0.95, 10.0),
        ("DATE", 0.45, 0.93, 5.5),
        ("REV", 0.53, 0.93, 5.5),
    ];
    let found = sheet(A3, &strip).unwrap();
    assert!(found.certain(), "{:?}", found.notes());
}

#[test]
fn sizes_stated_in_different_places_have_to_agree_for_this_page() {
    // Each is for a paper size, and one of them for this page's own.
    let elsewhere = [
        (A3, vec![("SITE PLAN", 0.3, 0.5, 9.0), ("Scale 1:1250 @ A3", 0.3, 0.509, 7.0)], "1:1250"),
        (A1, vec![("KERB DETAIL", 0.3, 0.5, 9.0), ("Scale 1:5 @ A3", 0.3, 0.509, 7.0)], "1:5"),
        (A1, vec![("Window details 1:10 @ A3", 0.3, 0.5, 9.0)], "1:10"),
        (A3, vec![("1:200 @ A3", 0.3, 0.95, 9.0), ("Scale", 0.3, 0.94, 5.5)], "1:200"),
    ];
    for (paper, other, named) in elsewhere {
        // The last one would agree with 1:100 @ A1, so the block says 1:50 there.
        let own = if named == "1:200" { ("1:50 @ A1", 0.88, 0.957, 9.0) } else { SIZED };
        let items: Vec<Item> = [LABEL, own].into_iter().chain(other).collect();
        let why = none(paper, &items);
        assert!(why.contains(named) && why.contains(ratio_of(own.0)), "both are named: {why}");
    }
    // The same scale, said for another size of paper.
    offers(A1, &[LABEL, SIZED, ("PLAN SCALE 1:200 @ A3", 0.3, 0.5, 9.0)], 100.0, true);
    // One statement can give a drawing two scales for two prints, on one line or on two.
    for value in [vec![("1:50 @ A1 / 1:200 @ A3", 0.88, 0.922, 6.0)], vec![("1:50 @ A1", 0.88, 0.919, 6.0), ("1:200 @ A3", 0.88, 0.926, 6.0)]] {
        let items: Vec<Item> = [("Scale", 0.88, 0.91, 5.5)].into_iter().chain(value).collect();
        offers(A1, &items, 50.0, true);
        offers(A3, &items, 200.0, true);
    }
}

fn ratio_of(words: &str) -> &str {
    words.split(' ').next().unwrap()
}

#[test]
fn the_word_scale_near_the_title_block_is_not_yet_in_it() {
    // A detail over the block, with its title and without.
    offers(A1, &[("Scale 1:5 @ A1", 0.88, 0.75, 6.0)], 5.0, false);
    offers(A1, &[("TYPICAL KERB DETAIL", 0.88, 0.777, 7.0), ("Scale 1:5 @ A1", 0.88, 0.786, 6.0)], 5.0, false);
    // One drawn among the cells, whatever it is called.
    let s = offers(A1, &[("SITE CONTEXT", 0.88, 0.915, 7.0), ("Scale 1:1250 @ A1", 0.88, 0.924, 6.0)], 1250.0, false);
    assert!(says(&s, "SITE CONTEXT"), "{:?}", s.notes());
    none(A1, &[LABEL, ("TYPICAL KERB DETAIL", 0.88, 0.777, 7.0), ("Scale 1:5 @ A1", 0.88, 0.786, 6.0)]);
    // The headings of a schedule are no title block.
    let schedule = [("Number", 0.62, 0.79, 7.0), ("Status", 0.66, 0.79, 7.0), ("Rev", 0.70, 0.79, 7.0), ("Issue", 0.74, 0.79, 7.0)];
    let items: Vec<Item> = schedule.into_iter().chain([("Scale 1:50 @ A1", 0.62, 0.799, 7.0)]).collect();
    assert!(!sheet(A1, &items).unwrap().certain());
    // The drawing's own title right over the scale is the sheet's, on two lines too.
    offers(A1, &[("Scale", 0.88, 0.901, 5.5), ("1:100 @ A1", 0.88, 0.913, 9.0)], 100.0, true);
    let two_lines = [("and Roof", 0.88, 0.901, 14.0), ("Scale", 0.88, 0.915, 5.5), ("1:100 @ A1", 0.88, 0.927, 9.0)];
    offers(A1, &two_lines, 100.0, true);
}

#[test]
fn a_scale_for_each_size_of_print_is_the_sheets() {
    // Beside the block, a heading for each size.
    let rows = [("Scale @ A1:", 0.80, 0.90, 7.0), ("1:100", 0.835, 0.90, 8.0), ("Scale @ A3:", 0.80, 0.909, 7.0), ("1:200", 0.835, 0.909, 8.0)];
    offers(A1, &rows, 100.0, true);
    offers(A3, &rows, 200.0, true);
    offers(A1, &rows[..2], 100.0, false);
}

#[test]
fn a_view_is_a_view_whatever_it_shows_and_wherever_its_scale_stands() {
    for view in [
        vec![("RAMP SECTION 1:20", 0.3, 0.5, 9.0)],
        vec![("PIPE BEDDING DETAIL", 0.3, 0.5, 9.0), ("1:20", 0.3, 0.509, 7.0)],
        vec![("1:20 SECTION A-A", 0.3, 0.5, 9.0)],
        vec![("SECTION 1:20 A-A", 0.3, 0.5, 9.0)],
        vec![("Typical section through parapet and gutter at level five 1:20", 0.3, 0.5, 9.0)],
        vec![("Section B-B", 0.3, 0.5, 9.0), ("1:20", 0.39, 0.5, 9.0)],
        vec![("Bay study", 0.3, 0.5, 9.0), ("1:30", 0.3, 0.509, 7.0)],
    ] {
        let items: Vec<Item> = [LABEL, SIZED].into_iter().chain(view).collect();
        let s = offers(A1, &items, 100.0, false);
        assert!(says(&s, "views"), "{items:?}: {:?}", s.notes());
    }
    let slopes =
        [LABEL, SIZED, ("Pipe laid at 1:50", 0.3, 0.5, 7.0), ("1:20 ramp", 0.3, 0.6, 7.0), ("Drain", 0.3, 0.4, 7.0), ("1:100", 0.3, 0.408, 7.0)];
    offers(A1, &slopes, 100.0, true);
}

#[test]
fn a_sheet_shown_as_a_small_figure_does_not_start_ticked() {
    let figure: Vec<Item> = strip(&[LABEL, SIZED]).into_iter().map(|(t, x, y, points)| (t, 0.9 + 0.1 * x, 0.9 + 0.1 * y, points * 0.1)).collect();
    let s = sheet(A1, &figure).unwrap();
    assert!(!s.certain() && says(&s, "small"), "{:?}", s.notes());
}

/// A title block whose top row holds the scale, with `lines` right above it, the last one lowest.
fn top_row<'a>(lines: &[&'a str]) -> Vec<Item<'a>> {
    let block = [
        ("Scale", 0.88, 0.845, 5.5),
        ("1:100 @ A1", 0.88, 0.857, 9.0),
        ("Date", 0.93, 0.845, 5.5),
        ("Drawn", 0.96, 0.845, 5.5),
        ("Project", 0.88, 0.868, 5.5),
        ("Riverside Wharf", 0.88, 0.884, 12.0),
        ("Drawing title", 0.88, 0.90, 5.5),
        ("Proposed Plan", 0.88, 0.915, 12.0),
    ];
    let above = lines.iter().rev().zip([0.837, 0.829, 0.821]).map(|(text, y)| (*text, 0.88, y, 7.0));
    block.into_iter().chain(above).collect()
}

#[test]
fn a_line_over_the_scale_is_a_views_title_only_if_it_reads_like_one() {
    for lines in [
        &["020 7946 0000"][..],
        &["Example Architects", "Tel: +44 (0)20 7946 0000"],
        &["P01"],
        &["P02", "C01"],
        &["P01 02/02/2024 First issue"],
        &["14/03/2024"],
        &["14 March 2024"],
        &["Example Architects", "1 High Street, London"],
        &["Example Architects", "12 Example Road", "London SW1A 1AA"],
        &["2041-AHR-ZZ-00-DR-A-1100"],
        &["A-1102"],
    ] {
        let s = sheet(A1, &top_row(lines)).unwrap();
        assert!(s.certain() && close(s.ratio, 100.0), "{lines:?}: {:?}", s.notes());
    }
    for lines in [
        &["KERB DETAIL"][..],
        &["SITE CONTEXT"],
        &["Detail 3"],
        &["Section 2-2"],
        &["A-A"],
        &["Plot 12"],
        &["D-01"],
        &["House type P01"],
        &["2 Access Road"],
        &["Bay 12-14"],
        &["HIGH STREET"],
        &["12 Mill Lane, front elevation"],
        // The title is over a line that says nothing.
        &["KERB DETAIL", "P01"],
        &["Location plan", "020 7946 0000"],
    ] {
        let s = sheet(A1, &top_row(lines)).unwrap();
        assert!(!s.certain() && says(&s, "one view"), "{lines:?}: {:?}", s.notes());
    }
}
