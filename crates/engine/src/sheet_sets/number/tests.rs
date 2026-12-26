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
