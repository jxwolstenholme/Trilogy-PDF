use super::*;

/// Words set at (`x`, `y`) (top left) and `h` tall, `text` split at its spaces, each character half as wide as tall.
fn line(x: f64, y: f64, h: f64, text: &str) -> Vec<Word> {
    let mut at = x;
    text.split(' ')
        .map(|word| {
            let width = word.chars().count() as f64 * h * 0.5;
            let rect = [at, y, at + width, y + h];
            at += width + h * 0.3;
            Word { text: word.to_owned(), rect }
        })
        .collect()
}

/// An A1 sheet with `lines` as (x, y, height, text).
fn sheet(lines: &[(f64, f64, f64, &str)]) -> [Frame; 1] {
    [Frame { words: lines.iter().flat_map(|(x, y, h, t)| line(*x, *y, *h, t)).collect(), size: (2384.0, 1684.0) }]
}

fn title_block(lines: &[(f64, f64, f64, &str)]) -> Option<(String, Option<String>)> {
    read_number(&Clues { frames: &sheet(lines), label: "1", ..Clues::default() }).map(|n| {
        assert_eq!(n.source, NumberSource::TitleBlock);
        (n.number, n.revision)
    })
}

fn named(file_name: &str) -> Option<(String, Option<String>)> {
    read_number(&Clues { label: "1", file_name: Some(file_name), ..Clues::default() }).map(|n| (n.number, n.revision))
}

fn some(number: &str, revision: Option<&str>) -> Option<(String, Option<String>)> {
    Some((number.to_owned(), revision.map(str::to_owned)))
}

#[test]
fn the_number_is_read_beside_or_below_its_caption() {
    assert_eq!(title_block(&[(2000.0, 1600.0, 10.0, "Drawing No: A-201")]), some("A-201", None));
    // Captions in a row of cells, the values larger and below, as most title blocks are.
    let cells = [
        (1900.0, 1580.0, 6.0, "Project No"),
        (2050.0, 1580.0, 6.0, "Drawing Number"),
        (2300.0, 1580.0, 6.0, "Rev"),
        (1900.0, 1592.0, 14.0, "18234"),
        (2050.0, 1592.0, 14.0, "A-201"),
        (2300.0, 1592.0, 14.0, "P02"),
    ];
    assert_eq!(title_block(&cells), some("A-201", Some("P02")));
    for caption in ["DRG NO.", "Dwg. No", "SHEET NUMBER", "Document No.", "DRAWING NO"] {
        assert_eq!(title_block(&[(2050.0, 1580.0, 6.0, caption), (2050.0, 1592.0, 14.0, "S-1001 C01")]), some("S-1001", Some("C01")), "{caption}");
    }
}

#[test]
fn a_number_set_with_spaces_or_in_cells_is_one_number() {
    assert_eq!(
        title_block(&[(1800.0, 1580.0, 6.0, "Drawing No"), (1800.0, 1592.0, 12.0, "TRL - ABC - XX - 00 - DR - A - 2001")]),
        some("TRL-ABC-XX-00-DR-A-2001", None)
    );
    let mut cells = vec![(1700.0, 1580.0, 6.0, "Drawing Number")];
    for (i, part) in ["1234", "ABC", "ZZ", "01", "DR", "A", "2001"].into_iter().enumerate() {
        cells.push((1700.0 + 60.0 * i as f64, 1592.0, 12.0, part));
    }
    assert_eq!(title_block(&cells), some("1234-ABC-ZZ-01-DR-A-2001", None));
    assert_eq!(title_block(&[(2000.0, 1580.0, 6.0, "Drawing No"), (2000.0, 1592.0, 12.0, "A 201")]), some("A-201", None));
}

#[test]
fn a_reference_in_the_notes_or_a_smaller_list_is_not_the_sheets_number() {
    let block = [(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, "A-201")];
    let mut lines =
        vec![(1900.0, 200.0, 8.0, "For setting out see drawing no. S-900"), (100.0, 100.0, 20.0, "Refer to drawing number E-700 for lighting")];
    lines.extend(block);
    // Reference drawings are listed in small text above the title block.
    lines.extend([(1950.0, 900.0, 6.0, "Drawing No"), (1950.0, 908.0, 6.0, "S-101"), (1950.0, 916.0, 6.0, "S-102")]);
    assert_eq!(title_block(&lines), some("A-201", None));
}

#[test]
fn a_value_that_belongs_to_another_caption_is_not_taken() {
    // The drawing number's cell is empty: nothing below it may stand in.
    let empty = [
        (2050.0, 1580.0, 6.0, "Drawing No"),
        (2050.0, 1610.0, 6.0, "Project No"),
        (2050.0, 1620.0, 10.0, "18234"),
        (2150.0, 1580.0, 6.0, "Scale"),
        (2150.0, 1590.0, 8.0, "1:100"),
    ];
    assert_eq!(title_block(&empty), None);
    for not_a_number in ["12/05/2024", "2024-05-12", "1:100", "A1", "3 of 12", "TBC", "-"] {
        assert_eq!(title_block(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 10.0, not_a_number)]), None, "{not_a_number}");
    }
}

#[test]
fn two_equal_claims_are_no_answer_unless_another_clue_settles_it() {
    let two =
        [(1700.0, 1580.0, 6.0, "Drawing No"), (1700.0, 1592.0, 14.0, "A-201"), (2100.0, 1580.0, 6.0, "Drawing No"), (2100.0, 1592.0, 14.0, "A-305")];
    assert_eq!(title_block(&two), None);
    let settled = read_number(&Clues { frames: &sheet(&two), label: "A-201", ..Clues::default() }).unwrap();
    assert_eq!((settled.number.as_str(), settled.source), ("A-201", NumberSource::TitleBlock));
}

#[test]
fn a_full_reference_is_read_without_a_caption() {
    let lines = [(2000.0, 1600.0, 10.0, "TRL-ABC-XX-00-DR-A-2001-P03"), (100.0, 100.0, 10.0, "Ground floor plan")];
    assert_eq!(title_block(&lines), some("TRL-ABC-XX-00-DR-A-2001", Some("P03")));
}

#[test]
fn the_label_then_the_bookmark_then_the_file_name_stand_in_for_the_title_block() {
    let clues = Clues { label: "A-201", bookmark: Some("A-202 First floor"), file_name: Some("A-203.pdf"), ..Clues::default() };
    let read = |clues: Clues| read_number(&clues).map(|n| (n.number, n.source));
    assert_eq!(read(clues), Some(("A-201".into(), NumberSource::PageLabel)));
    // A label that only counts pages is no drawing number.
    for label in ["12", "iv", ""] {
        assert_eq!(read(Clues { label, ..clues }), Some(("A-202".into(), NumberSource::Bookmark)), "{label}");
    }
    assert_eq!(read(Clues { label: "1", bookmark: Some("Ground floor"), ..clues }), Some(("A-203".into(), NumberSource::FileName)));
    assert_eq!(read(Clues { label: "1", bookmark: None, file_name: Some("Drawings combined 2024.pdf"), ..clues }), None);
}

#[test]
fn file_names_give_the_number_without_its_revision_or_title() {
    for (name, number, revision) in [
        ("A-201 P01.pdf", "A-201", Some("P01")),
        ("A-201_P02_Ground Floor Plan.pdf", "A-201", Some("P02")),
        ("A-201-P01.pdf", "A-201", Some("P01")),
        ("A-201-P01.1.PDF", "A-201", Some("P01.1")),
        ("A-201[C02].pdf", "A-201", Some("C02")),
        ("A-201 (Rev B) Sections.pdf", "A-201", Some("B")),
        ("A201_RevC.pdf", "A201", Some("C")),
        ("1234-ABC-XX-00-DR-A-2001-S2-P02.pdf", "1234-ABC-XX-00-DR-A-2001", Some("P02")),
        ("18234_A-201_T1.pdf", "A-201", Some("T1")),
        ("Ground floor plan A-201.pdf", "A-201", None),
        ("A-201-Ground-Floor-Plan.pdf", "A-201", None),
        ("A 201 P02.pdf", "A-201", Some("P02")),
        ("P-201 P01.pdf", "P-201", Some("P01")),
    ] {
        assert_eq!(named(name), some(number, revision), "{name}");
    }
    assert_eq!(named("Block B2 zone C4.pdf"), None, "two candidates and nothing to choose by");
}

#[test]
fn revisions_and_punctuation_do_not_stop_a_match_and_different_sheets_do_not_match() {
    let key = |name: &str| read_number(&Clues { label: "1", file_name: Some(name), ..Clues::default() }).unwrap().key();
    for (a, b) in [("A-201 P01.pdf", "A-201 P02.pdf"), ("A201.pdf", "A-201_C01.pdf"), ("a-201.pdf", "A 201.pdf"), ("A-201-P01.pdf", "A-201-P02.pdf")]
    {
        assert_eq!(key(a), key(b), "{a} {b}");
    }
    for (a, b) in [("A-201.pdf", "A-202.pdf"), ("A-1-01.pdf", "A-10-1.pdf"), ("A-201-A.pdf", "A-201-B.pdf"), ("A-201.pdf", "S-201.pdf")] {
        assert_ne!(key(a), key(b), "{a} {b}");
    }
}

#[test]
fn hostile_text_is_read_without_a_crash_or_a_long_wait() {
    let odd = [Word { text: "Drawing".into(), rect: [f64::NAN, 0.0, f64::INFINITY, -1.0] }, Word { text: "No".into(), rect: [0.0; 4] }];
    assert_eq!(read_number(&Clues { frames: &[Frame { words: odd.to_vec(), size: (0.0, f64::NAN) }], ..Clues::default() }), None);
    let words: Vec<Word> = (0..30_000).flat_map(|i| line(f64::from(i % 200) * 11.0, f64::from(i / 200) * 11.0, 10.0, "Drawing No")).collect();
    let start = std::time::Instant::now();
    let _ = read_number(&Clues { frames: &[Frame { words, size: (2384.0, 1684.0) }], ..Clues::default() });
    assert!(start.elapsed().as_secs() < 20);
    for name in ["", ".pdf", "-----.pdf", "[[[.pdf", "é-201\u{202e}.pdf", &"A1-".repeat(20_000)] {
        let _ = named(name);
    }
}

fn full(clues: Clues) -> SheetNumber {
    read_number(&clues).expect("a number")
}

/// A title block whose number is on `lines`, one under the other.
fn on_lines(lines: &[&str]) -> [Frame; 1] {
    let mut all = vec![(2050.0, 1560.0, 6.0, "Drawing Number"), (2300.0, 1560.0, 6.0, "Rev"), (2300.0, 1570.0, 14.0, "P01")];
    all.extend(lines.iter().enumerate().map(|(i, text)| (2050.0, 1570.0 + 17.0 * i as f64, 14.0, *text)));
    sheet(&all)
}

#[test]
fn a_number_on_more_than_one_line_is_read_whole() {
    for lines in [
        &["1234-ABC-XX-01-", "DR-A-1001"][..],
        &["1234-ABC-XX-01", "-DR-A-1001"],
        &["1234-ABC-XX-01", "DR-A-1001"],
        &["1234-ABC-", "XX-01-DR-", "A-1001"],
        &["1234-ABC-XX-01-", "DR-A-1001-P01"],
        &["1234_ABC_XX_01_", "DR_A_1001"],
    ] {
        let read = full(Clues { frames: &on_lines(lines), ..Clues::default() });
        let expected = SheetNumber { number: "1234-ABC-XX-01-DR-A-1001".into(), ..read.clone() };
        assert_eq!((read.key(), read.revision.as_deref(), &read.doubt), (expected.key(), Some("P01"), &None), "{lines:?} {read:?}");
    }
    // The title under the number is not part of it.
    let read = full(Clues { frames: &on_lines(&["A-201", "Ground Floor"]), ..Clues::default() });
    assert_eq!((read.number.as_str(), read.doubt), ("A-201", None));
}

#[test]
fn a_number_that_seems_cut_short_is_doubtful() {
    for lines in [&["1234-ABC-XX-01-"][..], &["1234-ABC-XX-01-", "Ground Floor"], &["A-201", "A-202"]] {
        assert_eq!(full(Clues { frames: &on_lines(lines), ..Clues::default() }).doubt, Some(Doubt::Unfinished), "{lines:?}");
    }
}

#[test]
fn underscores_separate_as_hyphens_do() {
    let words = |text: &str| {
        let mut at = 0.0;
        let mut out = Vec::new();
        for part in text.split_inclusive('_').flat_map(|p| p.strip_suffix('_').map_or(vec![p], |head| vec![head, "_"])).filter(|p| !p.is_empty()) {
            let width = part.len() as f64 * 5.0;
            out.push(Word { text: part.into(), rect: [at, 0.0, at + width, 10.0] });
            at += width;
        }
        out
    };
    let texts = |words: Vec<Word>| rejoin(words).into_iter().map(|w| (w.text, w.rect[2])).collect::<Vec<_>>();
    assert_eq!(texts(words("1234_ABC_XX")), [("1234_ABC_XX".to_owned(), 55.0)]);
    // A blank to fill in and words apart stay apart.
    let mut apart = words("A_");
    apart.push(Word { text: "B".into(), rect: [40.0, 0.0, 45.0, 10.0] });
    apart.push(Word { text: "____".into(), rect: [45.0, 0.0, 65.0, 10.0] });
    assert_eq!(texts(apart).len(), 3);

    let hyphens = "1234-ABC-XX-01-DR-A-1001";
    let key = full(Clues { file_name: Some("1234-ABC-XX-01-DR-A-1001.pdf"), ..Clues::default() }).key();
    for name in [
        "1234_ABC_XX_01_DR_A_1001.pdf",
        "1234_ABC_XX_01_DR_A_1001_P02.pdf",
        "1234_ABC_XX_01_DR_A_1001_S2_P02.pdf",
        "1234_ABC_XX_01_DR_A_1001_Ground_Floor.pdf",
    ] {
        let read = full(Clues { file_name: Some(name), ..Clues::default() });
        assert_eq!((read.key(), read.doubt), (key.clone(), None), "{name}");
    }
    let block = sheet(&[(2000.0, 1600.0, 10.0, "Drawing No. 1234_ABC_XX_01_DR_A_1001 Rev P02")]);
    let read = full(Clues { frames: &block, file_name: Some(hyphens), ..Clues::default() });
    assert_eq!((read.key(), read.revision.as_deref(), read.doubt), (key, Some("P02"), None));
}

#[test]
fn a_project_number_is_not_what_a_revision_leaves() {
    // `P01` after a project number says which drawing it is: proposed, plan or plumbing.
    for (text, number, revision) in [
        ("2205-P01 Rev A", "2205-P01", Some("A")),
        ("2205-P01", "2205-P01", None),
        ("2205_P02", "2205_P02", None),
        ("2205/P02", "2205/P02", None),
        ("2205-S2-P02", "2205-S2", Some("P02")),
        ("2205-RevB", "2205", Some("B")),
        ("A-201-P02", "A-201", Some("P02")),
        ("1234-A-101-P02", "1234-A-101", Some("P02")),
    ] {
        assert_eq!(title_block(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, text)]), some(number, revision), "{text}");
    }
    assert_eq!(named("2205-P01.pdf"), some("2205-P01", None));
    // Set apart it is one or the other.
    let apart = sheet(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, "2205 P01")]);
    assert_eq!(full(Clues { frames: &apart, ..Clues::default() }).doubt, Some(Doubt::Weak));
}

#[test]
fn a_revision_or_a_job_number_is_never_a_drawing_number() {
    for beside in ["Rev P02", "Rev: P02", "Rev-P02", "Revision C", "Job 1234", "Job No. 1234", "Project 1234", "Scale 1", "Status S2", "Date 2024"] {
        let text = format!("Drawing No. {beside}");
        assert_eq!(title_block(&[(2000.0, 1600.0, 10.0, &text)]), None, "{text}");
        assert_eq!(title_block(&[(2000.0, 1600.0, 6.0, "Drawing No."), (2000.0, 1610.0, 10.0, beside)]), None, "under it: {beside}");
        assert_eq!(named(&format!("{beside}.pdf")), None, "{beside}.pdf");
    }
    // A revision's shape where the number should be may be a plumbing sheet.
    let p02 = sheet(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, "P02")]);
    assert_eq!(full(Clues { frames: &p02, ..Clues::default() }).doubt, Some(Doubt::Weak));
}

#[test]
fn a_level_in_a_title_is_no_drawing_number() {
    for title in ["Proposed Plan L01", "Reflected Ceiling L01", "Section S2 Core", "Level B1", "Unit 12A type C2"] {
        assert_eq!(read_number(&Clues { label: "1", bookmark: Some(title), ..Clues::default() }), None, "{title}");
    }
    for title in ["L01 Proposed Plan", "P01"] {
        assert_eq!(full(Clues { label: "1", bookmark: Some(title), ..Clues::default() }).doubt, Some(Doubt::Weak), "{title}");
    }
    for title in ["A-01 Proposed Plan", "Proposed Plan A-201", "Proposed Plan A201"] {
        assert_eq!(full(Clues { label: "1", bookmark: Some(title), ..Clues::default() }).doubt, None, "{title}");
    }
}

#[test]
fn a_title_block_that_another_name_contradicts_is_doubtful() {
    let block = sheet(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, "A-201")]);
    let with = |file_name| full(Clues { frames: &block, label: "1", file_name: Some(file_name), ..Clues::default() });
    let read = with("A-305 P01.pdf");
    assert_eq!((read.number.as_str(), read.doubt), ("A-201", Some(Doubt::Named(NumberSource::FileName, "A-305".into()))));
    // The same number with the project's in front, a level, or no number at all: nothing to doubt.
    for name in [
        "A-201.pdf",
        "a201_P03.pdf",
        "1234-A-201-P01.pdf",
        "Plan L01.pdf",
        "L01 plan.pdf",
        "Ground floor.pdf",
        "scan_p005.pdf",
        "Tender pack 12B.pdf",
        "2205 Tender.pdf",
    ] {
        assert_eq!(with(name).doubt, None, "{name}");
    }
    let cut = sheet(&[(2050.0, 1580.0, 6.0, "Drawing No"), (2050.0, 1592.0, 14.0, "1234-ABC-XX-01")]);
    let read = full(Clues { frames: &cut, file_name: Some("1234-ABC-XX-01-DR-A-1001.pdf"), ..Clues::default() });
    assert!(matches!(read.doubt, Some(Doubt::Named(..))), "{read:?}");
    for name in ["A305 Roof.pdf", "Roof A-305.pdf"] {
        assert!(matches!(with(name).doubt, Some(Doubt::Named(..))), "{name}");
    }
    let bookmarked = full(Clues { frames: &block, label: "1", bookmark: Some("A-305 Roof"), ..Clues::default() });
    assert_eq!(bookmarked.doubt, Some(Doubt::Named(NumberSource::Bookmark, "A-305".into())));
}

#[test]
fn a_title_block_with_a_drawing_and_a_sheet_number_that_differ_is_doubtful() {
    let both =
        [(2000.0, 1560.0, 5.0, "SHEET NO."), (2000.0, 1566.0, 12.0, "A-101"), (2000.0, 1600.0, 5.0, "DRAWING NO."), (2000.0, 1606.0, 12.0, "1234")];
    assert!(matches!(full(Clues { frames: &sheet(&both), ..Clues::default() }).doubt, Some(Doubt::Rival(_))));
    let counted = [both[2], (2000.0, 1606.0, 12.0, "A-101"), both[0], (2000.0, 1566.0, 12.0, "3 of 12")];
    assert_eq!(full(Clues { frames: &sheet(&counted), ..Clues::default() }).doubt, None);
}

/// How wide `text` is in a [`line`] of height `h`.
fn wide(h: f64, text: &str) -> f64 {
    line(0.0, 0.0, h, text).last().map_or(0.0, |w| w.rect[2])
}

/// `lines` one under the other in one cell, `lead` text heights apart, set at its left (0), middle (0.5) or right (1).
fn in_cell(lines: &[&str], lead: f64, align: f64) -> [Frame; 1] {
    let at = |h: f64, text: &str| 2050.0 + (260.0 - wide(h, text)) * align;
    let mut all = vec![(at(5.0, "DRAWING NUMBER"), 1550.0, 5.0, "DRAWING NUMBER")];
    all.extend(lines.iter().enumerate().map(|(i, text)| (at(12.0, text), 1558.0 + 12.0 * lead * i as f64, 12.0, *text)));
    sheet(&all)
}

#[test]
fn a_long_number_goes_on_in_a_centred_right_aligned_or_lower_line() {
    for lines in [
        &["1234-ABC-XX-01", "DR-A-1001"][..],
        &["1234-ABC-XX-01-", "DR-A-1001"],
        &["1234-ABC-XX-01-DR-A", "1001"],
        &["1234-ABC-XX-01-DR-A-", "1001"],
        &["1234-ABC", "XX-01-DR-A-1001"],
        &["1234-ABC-", "XX-01-", "DR-A-1001"],
        &["1234-ABC", "XX-01", "DR-A-1001"],
    ] {
        for (lead, align) in [(1.2, 0.0), (1.2, 0.5), (1.2, 1.0), (2.2, 0.0), (2.2, 0.5), (2.2, 1.0)] {
            let read = full(Clues { frames: &in_cell(lines, lead, align), ..Clues::default() });
            assert_eq!((read.number.as_str(), read.doubt), ("1234-ABC-XX-01-DR-A-1001", None), "{lines:?} {lead} {align}");
        }
    }
}

#[test]
fn the_start_of_a_reference_is_doubtful_wherever_its_end_is() {
    for text in [
        "1234-ABC",
        "1234-ABC-XX",
        "1234-ABC-XX-01",
        "1234-ABC-Z2-03",
        "1234_ABC_XX_01",
        "1234-ABC-XX-01-DR",
        "1234-ABC-XX-01-DR-A",
        "1234-ABC-XX-01-A",
    ] {
        let alone = full(Clues { frames: &in_cell(&[text], 1.2, 0.0), ..Clues::default() });
        assert_eq!((alone.number.as_str(), alone.doubt), (text, Some(Doubt::Unfinished)));
    }
    assert_eq!(full(Clues { frames: &in_cell(&["1234-A"], 1.2, 0.0), ..Clues::default() }).doubt, Some(Doubt::Weak));
    for text in
        ["A-101", "1234-A-101", "1234-A-101-C", "1234-ARC-101.1", "1234-GA-01", "1234/A/110", "1234-ABC-XX-01-DR-A-1001", "1234-ABC-A-101", "A101"]
    {
        assert_eq!(full(Clues { frames: &in_cell(&[text], 1.2, 0.0), ..Clues::default() }).doubt, None, "{text}");
    }
}

#[test]
fn a_count_of_sheets_a_title_or_the_next_row_says_nothing_against_the_number() {
    let with = |more: &[(f64, f64, f64, &str)]| {
        let mut all = vec![(2050.0, 1550.0, 5.0, "DRAWING NUMBER"), (2050.0, 1558.0, 12.0, "A-101")];
        all.extend_from_slice(more);
        full(Clues { frames: &sheet(&all), ..Clues::default() })
    };
    for more in [
        &[(2250.0, 1550.0, 5.0, "SHEET NO."), (2250.0, 1558.0, 12.0, "3/20")][..],
        &[(2250.0, 1550.0, 5.0, "SHEET NO."), (2250.0, 1558.0, 12.0, "3 / 20")],
        &[(2050.0, 1573.0, 12.0, "L01 Plan")],
        &[(2050.0, 1573.0, 12.0, "Block-2 Plan")],
    ] {
        let read = with(more);
        assert_eq!((read.number.as_str(), read.doubt), ("A-101", None), "{more:?}");
    }
    // Rows of a caption and its value, close together.
    for under in ["Job No.", "Project No:", "Contract"] {
        let rows =
            [(2000.0, 1550.0, 9.0, "Drawing No."), (2080.0, 1550.0, 9.0, "A-101"), (2000.0, 1562.0, 9.0, under), (2080.0, 1562.0, 9.0, "1234")];
        let read = full(Clues { frames: &sheet(&rows), ..Clues::default() });
        assert_eq!((read.number.as_str(), read.doubt), ("A-101", None), "{under}");
    }
    // A count alone is no number.
    assert_eq!(title_block(&[(2050.0, 1550.0, 5.0, "SHEET NO."), (2050.0, 1558.0, 12.0, "3/20")]), None);
}

#[test]
fn a_file_name_with_the_sheets_revision_or_only_a_general_word_does_not_contradict() {
    let block = sheet(&[(2000.0, 1600.0, 10.0, "Drawing No. A-101 Rev B")]);
    let doubt = |name| full(Clues { frames: &block, label: "1", file_name: Some(name), ..Clues::default() }).doubt;
    for name in
        ["A-101-B.pdf", "A101B Ground Floor Plan.pdf", "A-101 B.pdf", "Drawing-01.pdf", "Tender-Issue-2-1.pdf", "Sheet-14.pdf", "Final-Pack-3.pdf"]
    {
        assert_eq!(doubt(name), None, "{name}");
    }
    for name in ["A-102-B.pdf", "A102B Ground Floor Plan.pdf"] {
        assert!(matches!(doubt(name), Some(Doubt::Named(..))), "{name}");
    }
}

#[test]
fn a_short_style_is_trusted_when_the_set_counts_in_it() {
    let read = |numbers: &[&str], source| {
        let mut all: Vec<SheetNumber> =
            numbers.iter().map(|n| SheetNumber { number: (*n).into(), revision: None, source, doubt: weak(n).then_some(Doubt::Weak) }).collect();
        trust_style(&mut all.iter_mut().collect::<Vec<_>>());
        all.iter().filter(|n| n.doubt.is_some()).count()
    };
    let block = NumberSource::TitleBlock;
    assert_eq!(read(&["A-101", "C01", "C02", "S-201", "C03", "C04"], block), 0);
    // Revisions repeat, a few may be anything, and the levels in bookmarks count up too.
    assert_eq!(read(&["P01", "P02", "P03", "P04", "P02"], block), 5);
    assert_eq!(read(&["A-101", "C01", "C02"], block), 2);
    assert_eq!(read(&["L01", "L02", "L03", "L04"], NumberSource::Bookmark), 4);
}
