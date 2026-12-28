//! Where columns, rows and tables part when the text beside a figure is on other lines.

use super::layout_tests::set;
use super::tests::{Draw, rows};
use super::*;

const LEADING: f64 = 11.5;

/// Where the cells of a row stand beside its longest one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Top,
    Middle,
    Foot,
}

/// Rows whose cells are lines of text, each column at its x: `l`eft or `r`ight there. With
/// `lines`, one is drawn under each row. Gives where the last ends.
fn cells(d: &mut Draw, mut y: f64, columns: &[(f64, char)], at: At, lines: bool, text: &[Vec<Vec<&str>>]) -> f64 {
    for row in text {
        let most = row.iter().map(Vec::len).max().unwrap_or(1) as f64;
        for (cell, (x, how)) in row.iter().zip(columns) {
            let free = LEADING * (most - cell.len() as f64);
            let off = match at {
                At::Top => 0.0,
                At::Middle => free / 2.0,
                At::Foot => free,
            };
            for (i, l) in cell.iter().enumerate() {
                let y = y + off + LEADING * i as f64;
                if *how == 'r' {
                    d.right(*x, y, 10.0, l)
                } else {
                    d.text(*x, y, 10.0, l)
                };
            }
        }
        y += LEADING * most + 4.0;
        if lines {
            d.line(48.0, y, 500.0, y);
        }
        y += 5.0;
    }
    y
}

fn one(texts: [&'static str; 4]) -> Vec<Vec<&'static str>> {
    texts.iter().map(|t| vec![*t]).collect()
}

/// A tenancy schedule every comment of which takes two lines, and how it should read.
fn schedule() -> (Vec<Vec<Vec<&'static str>>>, Vec<Vec<String>>) {
    let row = |name, rent, area, comment: [&'static str; 2]| vec![vec![name], vec![rent], vec![area], comment.to_vec()];
    let text = vec![
        one(["Tenant", "Rent", "Area", "Comments"]),
        row("Jarvis Ltd", "501,850", "60,628", ["Rent free period of six", "months agreed"]),
        row("Whitby Ltd", "432,125", "6,840", ["Subject to contract and", "board approval"]),
        row("Kirkby Ltd", "147,204", "11,505", ["Works in progress on the", "upper floors"]),
        row("Oakley Ltd", "344,435", "7,721", ["Tenant is holding over", "under the Act"]),
    ];
    let whole = text.iter().map(|r| r.iter().map(|c| c.join(" ")).collect()).collect();
    (text, whole)
}

#[test]
fn figures_that_line_up_are_a_column_when_the_words_beside_are_on_other_lines() {
    let (text, whole) = schedule();
    for lines in [true, false] {
        for gap in [6.0, 12.0, 20.0] {
            let mut d = Draw::default();
            cells(&mut d, 50.0, &[(50.0, 'l'), (170.0, 'r'), (230.0, 'r'), (230.0 + gap, 'l')], At::Middle, lines, &text);
            assert_eq!(d.only(), whole, "{gap} {lines}");
        }
    }
    // The comments first of the two.
    let swapped = |r: &[String]| [0, 1, 3, 2].map(|i| r[i].clone()).to_vec();
    let turned: Vec<Vec<Vec<&str>>> = text.iter().map(|r| [0, 1, 3, 2].map(|i| r[i].clone()).to_vec()).collect();
    let mut d = Draw::default();
    cells(&mut d, 50.0, &[(50.0, 'l'), (170.0, 'r'), (182.0, 'l'), (360.0, 'r')], At::Middle, true, &turned);
    assert_eq!(d.only(), whole.iter().map(|r| swapped(r)).collect::<Vec<_>>());
}

#[test]
fn an_amount_read_into_the_words_beside_it_is_said() {
    let (text, _) = schedule();
    let mut d = Draw::default();
    let end = cells(&mut d, 50.0, &[(50.0, 'l'), (170.0, 'r'), (230.0, 'r'), (242.0, 'l')], At::Middle, true, &text);
    // The last two columns taken as one: however it came about, each such cell counts.
    let t = take_at(0, &d.page, [40.0, 40.0, 510.0, end], &[125.0, 180.0]).unwrap();
    assert_eq!(t.columns.len(), 3);
    let mixed = |c: &String| c.contains(',') && c.contains(char::is_alphabetic);
    let read_in = t.rows.iter().flatten().filter(|c| mixed(c)).count();
    assert!(read_in > 0 && t.marked() + t.crowded() == read_in, "{:#?}", t.rows);

    // On one line too, when the amounts begin at one place after different words.
    let mut d = Draw::default();
    let one_line: &[&[&str]] = &[&["Tenant", "Comments"], &["Costa", "Let to"], &["Boots", "Held by"], &["Orion", "Sold in"], &["Greggs", "Kept as"]];
    set(&mut d, 50.0, 16.0, &[(50.0, 'l'), (150.0, 'l')], one_line);
    for (i, t) in ["61,250 the Act", "12,500 trust", "75,000 part", "23,400 stock"].iter().enumerate() {
        d.text(200.0, 66.0 + 16.0 * i as f64, 10.0, t);
    }
    assert!(take_at(0, &d.page, [40.0, 40.0, 400.0, 140.0], &[140.0]).unwrap().marked() >= 4);
}

#[test]
fn a_sentence_with_an_amount_in_it_is_not_warned_of() {
    let mut text = schedule().0;
    for (row, comment) in text.iter_mut().skip(1).zip([
        vec!["Rent free of 6 months from 25,000"],
        vec!["Capped at 12,500 a year and", "reviewed in June"],
        vec!["Deposit of 40,000 held by the", "agent"],
        vec!["Let to a charity"],
    ]) {
        row[3] = comment;
    }
    for at in [At::Top, At::Middle, At::Foot] {
        let mut d = Draw::default();
        cells(&mut d, 50.0, &[(50.0, 'l'), (170.0, 'r'), (230.0, 'r'), (242.0, 'l')], at, true, &text);
        let t = find(0, &d.page).tables;
        assert_eq!((t.len(), t[0].columns.len(), t[0].marked() + t[0].crowded()), (1, 4, 0), "{at:?} {:#?}", t[0].rows);
    }
}

#[test]
fn rows_with_no_lines_between_are_told_by_the_white_between_them() {
    let row = |name: &[&'static str], rent, comment: &[&'static str]| vec![name.to_vec(), vec![rent], comment.to_vec()];
    let text = vec![
        row(&["Tenant"], "Rent", &["Comments"]),
        row(&["Denver Pharmacy", "and Company"], "61,183", &["In solicitors hands"]),
        row(&["Meridian Fitness", "Limited"], "37,081", &["Rent free of 6 months", "from completion"]),
        row(&["Larch Bakery Ltd"], "46,537", &["Schedule of condition", "attached"]),
        row(&["Brook Books plc"], "28,900", &["None"]),
        row(&["Aldgate Interiors", "Limited"], "57,536", &["Guarantor in place"]),
    ];
    let whole: Vec<Vec<String>> = text.iter().map(|r| r.iter().map(|c| c.join(" ")).collect()).collect();
    for at in [At::Top, At::Middle, At::Foot] {
        let mut d = Draw::default();
        cells(&mut d, 50.0, &[(50.0, 'l'), (200.0, 'r'), (215.0, 'l')], at, false, &text);
        assert_eq!(d.only(), whole, "{at:?}");
    }
}

#[test]
fn long_comments_in_two_rows_running_do_not_part_the_table() {
    let long = ["Holding over since", "last June while", "terms are agreed"];
    let row = |name: [&'static str; 2], rent, comment: &[&'static str]| vec![name.to_vec(), vec![rent], comment.to_vec()];
    let text = vec![
        vec![vec!["Tenant"], vec!["Rent"], vec!["Comments"]],
        row(["Ivory Dental", "Care Ltd"], "743,777", &["None"]),
        row(["Quarry Fitness", "Limited"], "589,353", &long),
        row(["Kestrel Coffee", "Limited"], "188,224", &long),
        row(["Norton Legal", "Limited"], "431,774", &long),
        row(["Pilgrim Fitness", "Limited"], "124,378", &["None"]),
    ];
    let whole: Vec<Vec<String>> = text.iter().map(|r| r.iter().map(|c| c.join(" ")).collect()).collect();
    let mut d = Draw::default();
    cells(&mut d, 50.0, &[(50.0, 'l'), (200.0, 'r'), (215.0, 'l')], At::Middle, false, &text);
    assert_eq!(d.only(), whole);
}

const HEADINGS: &[&str] = &["Tenant", "Rent", "Area"];
const FIRST: &[&[&str]] = &[&["Upton plc", "288,859", "8,224"], &["Corbett Ltd", "512,650", "7,137"], &["Cairns Frost", "265,496", "5,878"]];
const LATER: &[&[&str]] = &[&["Ramsey Holt", "398,419", "4,969"], &["Verity Ltd", "504,634", "6,842"], &["Eastgate", "65,722", "1,310"]];
const PLACES: &[(f64, char)] = &[(50.0, 'l'), (220.0, 'r'), (300.0, 'r')];

/// `FIRST` and, under `between` and `headings`, `LATER`, on one page with a line under each row.
fn two_on_a_page(between: &[&str], headings: &[&str]) -> Draw {
    let mut d = Draw::default();
    let mut y = 50.0;
    let mut put = |d: &mut Draw, r: &[&str], line: bool| {
        set(d, y, 14.0, PLACES, &[r]);
        if line {
            d.line(48.0, y + 14.0, 305.0, y + 14.0);
        }
        y += 18.0;
    };
    put(&mut d, HEADINGS, true);
    FIRST.iter().for_each(|r| put(&mut d, r, true));
    between.iter().for_each(|t| put(&mut d, &[t], false));
    put(&mut d, headings, true);
    LATER.iter().for_each(|r| put(&mut d, r, true));
    d
}

#[test]
fn two_tables_under_the_same_headings_are_never_one_sheet() {
    for between in [&["Building B"][..], &[]] {
        let d = two_on_a_page(between, HEADINGS);
        let t = find(0, &d.page).tables;
        assert_eq!(t.len(), 2, "{between:?} {t:#?}");
        assert_eq!(t[0].rows, rows(&[&[HEADINGS], FIRST].concat()));
        let under = t[1].rows.len() - 4;
        assert_eq!(t[1].rows[under..], rows(&[&[HEADINGS], LATER].concat()));
        assert!(t.iter().all(|t| !t.headings_again && t.headings > 0));
        assert!(t[0].rect[3] <= t[1].rect[1]);
        let all = t.iter().flat_map(|t| t.rows.iter().flatten()).filter(|c| c.contains("Building")).count();
        assert!(between.is_empty() || all == 1 || t[1].above.first().is_some_and(|l| l == "Building B"));
    }
}

#[test]
fn headings_that_stand_again_in_a_table_are_said() {
    // Not all the same, so the two are not parted for sure.
    let mut d = Draw::default();
    set(&mut d, 50.0, 16.0, PLACES, &[&[HEADINGS], FIRST, &[&["Tenant", "Rent", "Areas"]], LATER].concat());
    let t = find(0, &d.page).tables;
    assert!(t.len() == 1 && t[0].headings_again, "{t:#?}");
    // Two taken as one by hand.
    let d = two_on_a_page(&["Building B"], HEADINGS);
    assert!(take(0, &d.page, [40.0, 40.0, 400.0, 400.0]).unwrap().headings_again);
    // A row said twice is no heading.
    let vacant: &[&str] = &["Vacant", "-", "-"];
    for first in [&[][..], &[HEADINGS]] {
        let mut d = Draw::default();
        set(&mut d, 50.0, 16.0, PLACES, &[first, &[vacant], FIRST, &[vacant], LATER].concat());
        let t = find(0, &d.page).tables;
        assert!(t.len() == 1 && !t[0].headings_again, "{t:#?}");
    }
}

#[test]
fn a_row_with_nothing_in_the_place_of_its_figures_is_no_heading() {
    let coming: &[&str] = &["Unit 4", "TBC", "TBC"];
    let text = [&[coming], FIRST, &[coming], LATER].concat();
    let mut d = Draw::default();
    d.grid(&[48.0, 140.0, 230.0, 305.0], &(0..=text.len()).map(|i| 48.0 + 18.0 * i as f64).collect::<Vec<_>>());
    set(&mut d, 50.0, 18.0, PLACES, &text);
    assert_eq!(d.only(), rows(&text));
}

/// A page that begins with the last lines of a name from the page before, under the headings
/// again.
fn cut_page(page: usize, headings: &[&str], rest: &[&str], body: &[&[&str]]) -> Vec<Table> {
    let mut d = Draw::default();
    set(&mut d, 40.0, 14.0, PLACES, &[headings]);
    for (i, l) in rest.iter().enumerate() {
        d.text(50.0, 56.0 + 12.0 * i as f64, 10.0, l);
    }
    let y = 60.0 + 12.0 * rest.len() as f64;
    for (i, r) in body.iter().enumerate() {
        let y = y + 18.0 * i as f64;
        d.line(48.0, y - 2.0, 305.0, y - 2.0).line(48.0, y + 16.0, 305.0, y + 16.0);
        set(&mut d, y, 14.0, PLACES, &[r]);
    }
    find(page, &d.page).tables
}

#[test]
fn a_table_goes_on_under_its_headings_past_the_rest_of_a_cut_row() {
    let rest = ["Partnership", "incorporating", "Kitchens and", "Bathrooms"];
    let first = cut_page(0, HEADINGS, &[], FIRST);
    let next = cut_page(1, HEADINGS, &rest, LATER);
    let j = joined(&[first.clone(), next.clone()].concat(), true);
    assert_eq!(j.len(), 1, "{j:#?}");
    assert!(rows(&[FIRST, LATER].concat()).iter().all(|r| j[0].rows.contains(r)));
    let whole = j[0].rows.iter().flatten().any(|t| t.contains("Bathrooms"));
    assert!(whole || next[0].words_left_out > 0, "words are never lost unsaid");
    // Headings that were left over the table of the next page are no title of another.
    let mut titled = first.clone();
    titled[0].above = vec!["Tenancy schedule".into()];
    let mut under = cut_page(1, HEADINGS, &[], LATER);
    under[0].rows.remove(0);
    under[0].headings = 0;
    under[0].above = vec![HEADINGS.join(" "), "Partnership".into()];
    assert_eq!(joined(&[titled.clone(), under.clone()].concat(), true).len(), 1);
    under[0].above = vec!["Building B".into()];
    assert_eq!(joined(&[titled, under].concat(), true).len(), 2);
    // A page with no headings and another title may be the rest, and is said to be.
    let mut d = Draw::default();
    d.text(50.0, 30.0, 10.0, "North side");
    set(&mut d, 60.0, 16.0, PLACES, LATER);
    let mut one = first;
    one[0].above = vec!["South side".into()];
    let other = find(1, &d.page).tables;
    assert_eq!(joined(&[one.clone(), other.clone()].concat(), true).len(), 2);
    assert!(joins_unsurely(&one[0], &other[0]));
    // Under headings of its own it is another table.
    let own = cut_page(1, &["Item", "Cost", "Spent"], &[], LATER);
    assert!(!joins_unsurely(&one[0], &own[0]));
}

#[test]
fn a_row_whose_figures_are_on_the_next_page_is_said() {
    let page = |n: usize, text: &[&[&str]]| {
        let mut d = Draw::default();
        set(&mut d, 50.0, 16.0, &[(50.0, 'l'), (150.0, 'l'), (330.0, 'r')], text);
        find(n, &d.page).tables
    };
    let one = |last: [&str; 3]| page(0, &[&["Tenant", "Status", "Rent"], &["Costa", "Let", "5,000"], &["Boots", "Let", "7,500"], &last]);
    let two = page(1, &[&["Services", "under the Act", "6,250"], &["Orion", "Let", "3,000"], &["Greggs", "Let", "4,000"]]);
    assert!(joins_unsurely(&one(["Garland Frost", "Holding over", ""])[0], &two[0]));
    assert!(!joins_unsurely(&one(["Garland Frost", "Let", "8,100"])[0], &two[0]));
    for none in ["-", "TBC"] {
        assert!(!joins_unsurely(&one(["Suite 4", "Vacant", none])[0], &two[0]), "{none}");
    }
}

#[test]
fn headings_and_the_rest_of_a_name_left_out_are_said() {
    let rest = ["Partnership", "incorporating", "Kitchens and", "Bathrooms"];
    let t = cut_page(0, HEADINGS, &rest, LATER);
    assert!(t[0].headings > 0 || t[0].words_left_out > 0, "{t:#?}");
    // The rest of the last name under the last line drawn, and a note well below it.
    let last = |text: &str, down: f64| {
        let mut d = Draw::default();
        let xs = [48.0, 140.0, 230.0, 305.0];
        d.grid(&xs, &[48.0, 66.0, 84.0, 102.0, 120.0]);
        set(&mut d, 50.0, 18.0, PLACES, &[&[HEADINGS], FIRST].concat());
        let foot = 50.0 + 18.0 * 3.0 + 11.0;
        d.text(50.0, foot + down, 10.0, text);
        let t = find(0, &d.page).tables.remove(0);
        t.rows.iter().flatten().any(|c| c.contains(text)) || t.words_left_out > 0
    };
    assert!(last("Holdings", 6.5));
    assert!(!last("Rents are net of VAT.", 30.0));
}

/// Whether the lines of `text`, each at its height with its pieces at `at`, are one row.
fn is_row(heading: &str, at: &[f64], text: &[(f64, &[&str])]) -> bool {
    let mut d = Draw::default();
    for (y, pieces) in text {
        for (x, t) in at.iter().zip(*pieces).filter(|(_, t)| !t.is_empty()) {
            d.text(*x, *y, 10.0, t);
        }
    }
    let turn = Turn::of(&d.page.glyphs);
    let words = words(&d.page, turn, &[], &[]);
    let lines = text_lines(&words, &(0..words.len()).collect::<Vec<_>>());
    bands::is_one_row(&words, &lines, heading)
}

#[test]
fn text_between_two_lines_is_no_row_when_it_ends_one_table_and_starts_the_next() {
    let at = [50.0, 200.0];
    // The headings said again.
    let heads: &[(f64, &[&str])] = &[(50.0, &["Carter and", "-"]), (62.0, &["Tenant", "Rent"])];
    assert!(!is_row("Tenant Rent", &at, heads));
    assert!(is_row("Name Area", &at, heads));
    // Words under an amount, or over one.
    assert!(is_row("Tenant Rent", &at, &[(50.0, &["Carter", "12,000"]), (62.0, &["Holdings", ""])]));
    assert!(!is_row("Tenant Rent", &at, &[(50.0, &["Carter", "12,000"]), (62.0, &["Holdings", "Rent"])]));
    assert!(!is_row("Tenant Rent", &at, &[(50.0, &["Carter", "Rent"]), (62.0, &["Holdings", "12,000"])]));
    // Lines of one text are as far apart as one another.
    let third = |y: f64| is_row("Tenant Rent", &at, &[(50.0, &["Carter", "12,000"]), (62.0, &["Holdings", ""]), (y, &["Rents are net", ""])]);
    assert!(third(74.0));
    assert!(!third(81.0));
}

#[test]
fn a_row_of_words_over_the_figures_is_not_taken_for_headings() {
    let note = [
        "The units below are let on the terms of the whole,",
        "and are held over from year to year until all of the",
        "works to the roof and the yard are done and paid for.",
    ];
    let pieces = |first: &[&[&str]], rest: &[&[&str]]| {
        let mut d = Draw::default();
        set(&mut d, 50.0, 16.0, PLACES, first);
        for (i, l) in note.iter().enumerate() {
            d.text(50.0, 170.0 + 12.0 * i as f64, 10.0, l);
        }
        set(&mut d, 266.0, 16.0, PLACES, rest);
        let t = find(0, &d.page).tables;
        assert_eq!(t.len(), 2, "{t:#?}");
        t[1].in_pieces
    };
    let headed = [&[HEADINGS], FIRST].concat();
    // Nothing in the place of figures yet, under a table that has no headings either.
    let coming: &[&str] = &["Unit 4", "TBC", "TBC"];
    assert!(pieces(FIRST, &[&[coming], LATER].concat()));
    // Words unlike the headings over the same columns.
    let offered: &[&str] = &["Suite 4", "On offer", "See note"];
    assert!(pieces(&headed, &[&[offered], LATER].concat()));
    assert!(!pieces(&headed, &[&[&["Shops", "Rent", "Area"][..]], LATER].concat()));
}

#[test]
fn a_title_between_two_tables_goes_with_the_second() {
    // No line parts the title from the row above it: only the white does.
    for title in ["Building B", "Riverside House"] {
        let d = two_on_a_page(&[title], HEADINGS);
        let t = find(0, &d.page).tables;
        assert!(t[0].rows.iter().flatten().all(|c| !c.contains(title)), "{title} {t:#?}");
        assert!(t[1].rows[0].iter().any(|c| c == title), "{title} {t:#?}");
    }
    // Set close over the headings, it is no part of one of them.
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, PLACES, &[&[HEADINGS], FIRST].concat());
    d.text(50.0, 112.0, 10.0, "Riverside House");
    set(&mut d, 124.0, 14.0, PLACES, &[&[HEADINGS], LATER].concat());
    let t = find(0, &d.page).tables;
    assert_eq!(t.len(), 2, "{t:#?}");
    assert_eq!(t[0].rows, rows(&[&[HEADINGS], FIRST].concat()));
    assert!(t[1].rows.contains(&rows(&[HEADINGS])[0]), "{t:#?}");
}

#[test]
fn the_end_of_the_first_table_stays_with_it_when_a_title_follows() {
    // Under the last row a note of its own, then the title after more white: with no lines, and
    // in boxes.
    for boxed in [false, true] {
        let mut d = Draw::default();
        let first = [&[HEADINGS], FIRST].concat();
        let second = [&[HEADINGS], LATER].concat();
        set(&mut d, 50.0, 14.0, PLACES, &first);
        d.text(50.0, 106.0, 10.0, "Net of VAT");
        d.text(50.0, 126.0, 10.0, "Building B");
        set(&mut d, 140.0, 14.0, PLACES, &second);
        if boxed {
            let ys = (0..=4).map(|i| 47.0 + 14.0 * f64::from(i)).chain([118.0]).chain((0..=4).map(|i| 137.0 + 14.0 * f64::from(i)));
            d.grid(&[48.0, 140.0, 230.0, 305.0], &ys.collect::<Vec<_>>());
        }
        let t = find(0, &d.page).tables;
        let holds = |t: &Table, what: &str| t.rows.iter().flatten().any(|c| c.contains(what));
        assert_eq!(t.len(), 2, "{boxed} {t:#?}");
        assert!(!holds(&t[0], "Building B") && !holds(&t[1], "Net of VAT"), "{boxed} {t:#?}");
        assert!(holds(&t[1], "Building B") || t[1].above.first().is_some_and(|l| l == "Building B"), "{boxed} {t:#?}");
    }
}

/// The lines over a table on its page, its rows and the lines under it.
type Page<'a> = (&'a [&'a str], &'a [&'a [&'a str]], &'a [&'a str]);

/// Two pages, each with rows under `HEADINGS`, between the lines `over` and `under`.
fn two_pages(pages: [Page; 2]) -> Vec<Table> {
    let page = |(n, (over, body, under)): (usize, Page)| {
        let mut d = Draw::default();
        let mut y = 40.0;
        for l in over {
            d.text(50.0, y, 10.0, l);
            y += 24.0;
        }
        set(&mut d, y, 16.0, PLACES, &[&[HEADINGS], body].concat());
        y += 16.0 * (body.len() + 1) as f64 + 14.0;
        for l in under {
            d.text(50.0, y, 10.0, l);
            y += 24.0;
        }
        find(n, &d.page).tables
    };
    pages.into_iter().enumerate().flat_map(page).collect()
}

/// Whether two pages are one sheet, and whether that is said to be maybe two tables.
fn one_and_doubted(pages: [Page; 2]) -> (bool, bool) {
    let t = two_pages(pages);
    assert_eq!(t.len(), 2, "{t:#?}");
    (joined(&t, true).len() == 1, may_be_two(&t) == [1])
}

#[test]
fn a_table_joined_after_a_total_may_be_two() {
    let after = |name: &str, end: &str| {
        let total: &[&str] = &[name, "1,066,805", "21,239"];
        let last: &[&str] = &[end, "968,775", "13,121"];
        one_and_doubted([(&[], &[FIRST, &[total]].concat(), &[]), (&[], &[LATER, &[last]].concat(), &[])])
    };
    for name in ["Total", "TOTAL:", "Total rent", "Building A total", "Grand Total"] {
        assert_eq!(after(name, "Total"), (true, true), "{name}");
    }
    for name in [
        "Total carried forward",
        "Total c/f",
        "Sub-total",
        "Sub total",
        "Subtotal",
        "Page total",
        "Total this page",
        "Totton Ltd",
        "Total Fitness Ltd",
    ] {
        assert_eq!(after(name, "Total"), (true, false), "{name}");
    }
    // A tenant's figures are not over all the others'.
    let tenant: &[&str] = &["Total Fitness Bakery", "88,775", "9,121"];
    assert_eq!(one_and_doubted([(&[], &[FIRST, &[tenant]].concat(), &[]), (&[], LATER, &[])]), (true, false));
    let total: &[&str] = &["Total", "1,155,580", "30,360"];
    assert_eq!(one_and_doubted([(&[], &[FIRST, &[tenant, total]].concat(), &[]), (&[], LATER, &[])]), (true, true));
    assert_eq!(one_and_doubted([(&[], &[&[tenant], FIRST, &[total]].concat(), &[]), (&[], LATER, &[])]), (true, true));
    // The first is a part of the last.
    assert_eq!(after("Total", "Grand total"), (true, false));
    assert_eq!(after("Total", "Overall total"), (true, false));
    // Each block has a total: one more is no end.
    let total = |a| -> &[&str] { a };
    let blocks = [&FIRST[..2], &[total(&["Total", "801,509", "15,361"])], &FIRST[2..], &[total(&["Total", "265,496", "5,878"])]].concat();
    assert_eq!(one_and_doubted([(&[], &blocks, &[]), (&[], LATER, &[])]), (true, false));
    assert_eq!(one_and_doubted([(&[], &blocks[..3], &[]), (&[], &[&blocks[3..], &blocks[..3]].concat(), &[])]), (true, false));
}

#[test]
fn a_title_that_is_the_second_tables_alone_may_make_it_two() {
    let titled = |a: &[&str], under: &[&str], b: &[&str], foot: &[&str]| one_and_doubted([(a, FIRST, under), (b, LATER, foot)]);
    assert_eq!(titled(&[], &[], &["Building B"], &[]), (true, true));
    assert_eq!(titled(&[], &["Building B"], &[], &[]), (true, true));
    assert_eq!(titled(&["Building A"], &["Building B"], &[], &[]), (true, true));
    // What every page says, or says of itself, is no title.
    assert_eq!(titled(&[], &[], &[], &[]), (true, false));
    assert_eq!(titled(&[], &[], &["Page 2 of 2"], &[]), (true, false));
    assert_eq!(titled(&["Schedule"], &["Harbour Way"], &["Schedule (continued)"], &["Harbour Way"]), (true, false));
    assert_eq!(titled(&["Schedule"], &["Page 1 of 2"], &["Schedule"], &["Page 2 of 2"]), (true, false));
    assert_eq!(titled(&["Schedule"], &["Continued Overleaf"], &["Schedule"], &[]), (true, false));
    assert_eq!(titled(&["Schedule"], &["Rents are net of VAT."], &["Schedule"], &[]), (true, false));
    assert_eq!(titled(&["Schedule"], &["Voids 12,500"], &["Schedule"], &[]), (true, false));
    for note in ["Rents exclude VAT", "Subject to contract", "Figures supplied by the managing agent"] {
        assert_eq!(titled(&["Schedule"], &[note], &["Schedule"], &[]), (true, false), "{note}");
    }
    assert_eq!(titled(&["Schedule"], &["The Mill at Kirkby Lane"], &["Schedule"], &[]), (true, true));
    // The rest of a name cut by the end of the page is close under its first line.
    let cut = |down: f64| {
        let mut d = Draw::default();
        let y = 40.0 + 16.0 * 4.0;
        set(&mut d, 40.0, 16.0, PLACES, &[&[HEADINGS], FIRST].concat());
        d.line(48.0, y - 2.0, 305.0, y - 2.0).text(50.0, y + down, 10.0, "Kitchens and Bathrooms");
        let mut t = find(0, &d.page).tables;
        t.extend(two_pages([(&[], FIRST, &[]), (&[], LATER, &[])]).pop());
        may_be_two(&t) == [1]
    };
    assert!(!cut(0.0));
    assert!(cut(14.0));
    // On the pages after, the title of the second is known.
    let mut t = two_pages([(&[], FIRST, &[]), (&["Building B"], LATER, &[])]);
    let mut third = t[1].clone();
    third.page = 2;
    t.push(third);
    assert_eq!(may_be_two(&t), [1]);
    // Nor is one that the first page has too, though the page between has none.
    let mut t = two_pages([(&["Schedule"], FIRST, &[]), (&[], LATER, &[])]);
    let mut third = two_pages([(&[], FIRST, &[]), (&["Schedule"], LATER, &[])]).remove(1);
    third.page = 2;
    t.push(third);
    assert_eq!((joined(&t, true).len(), may_be_two(&t)), (1, vec![]));
}
