//! Layouts that once moved, changed or lost a figure.

use super::tests::{Dice, Draw, rows, width};
use super::*;
use crate::xlsx::{self, Cell};

/// Rows of text at `pitch`, each column at its x: `l`eft, `r`ight or `c`entred there.
fn set(d: &mut Draw, top: f64, pitch: f64, columns: &[(f64, char)], text: &[&[&str]]) {
    for (i, r) in text.iter().enumerate() {
        let y = top + pitch * i as f64;
        for (t, (x, how)) in r.iter().zip(columns) {
            match how {
                'l' => d.text(*x, y, 10.0, t),
                'r' => d.right(*x, y, 10.0, t),
                _ => d.centred(*x, y, 10.0, t),
            };
        }
    }
}

/// Small text after what was drawn last, touching it: `lift` is how far its foot is raised.
fn mark(d: &mut Draw, x: f64, y: f64, lift: f64, s: &str) {
    let from = d.page.glyphs.len();
    d.text(x, y + 11.0 - 6.6 - lift, 6.0, s);
    if let Some(g) = d.page.glyphs.get_mut(from) {
        g.starts_word = false;
    }
}

const ITEMS: &[&[&str]] =
    &[&["Item", "Budget", "Forecast"], &["Fees", "120,000", "118,500"], &["Works", "2,400,000", "2,415,250"], &["Total", "2,520,000", "2,533,750"]];
const ITEM_COLUMNS: &[(f64, char)] = &[(60.0, 'l'), (250.0, 'r'), (350.0, 'r')];

#[test]
fn a_raised_mark_does_not_change_the_figure_it_is_on() {
    for touching in [true, false] {
        let mut d = Draw::default();
        for (i, (unit, area, rent)) in [("Unit 1", "125", "£12"), ("Unit 2", "340", "£14"), ("Unit 3", "95", "£15")].iter().enumerate() {
            let y = 50.0 + 16.0 * i as f64;
            d.text(50.0, y, 10.0, unit).right(200.0, y, 10.0, area);
            if i == 0 {
                mark(&mut d, 200.2, y, 5.0, "1");
            }
            d.right(300.0, y, 10.0, rent);
            if i == 1 {
                mark(&mut d, 300.2, y, 5.0, "23");
            }
            if !touching && let Some(g) = d.page.glyphs.last_mut() {
                g.starts_word = true;
            }
        }
        let t = find(0, &d.page).tables;
        let cells = &sheets(&joined(&t, true))[0].rows;
        for (r, c, whole, wrong) in [(0, 1, "125", "1251"), (1, 2, "£14", "£1423")] {
            let Cell::Text(got) = &cells[r].cells[c] else { panic!("{:?} is a number", cells[r].cells[c]) };
            assert!(got.starts_with(whole) && got != wrong, "{got}");
        }
        assert!(matches!(cells[2].cells[1], Cell::Number(..)));
        assert_eq!(t[0].marked(), 2);
    }
}

#[test]
fn small_text_that_is_not_a_mark_on_a_figure_stays_in_its_word() {
    let mut d = Draw::default();
    // The 2 of m2, and pence set smaller on the same foot.
    d.text(60.0, 50.0, 10.0, "Level").right(250.0, 50.0, 10.0, "NIA m");
    mark(&mut d, 250.0, 50.0, 5.0, "2");
    d.text(60.0, 66.0, 10.0, "Ground").right(250.0, 66.0, 10.0, "1,250");
    mark(&mut d, 250.0, 66.0, 1.2, ".50");
    let t = take(0, &d.page, [0.0, 0.0, 500.0, 500.0]).unwrap();
    let all: String = t.rows.concat().concat();
    assert!(all.contains("m2") || all.contains("m²"), "{all}");
    assert!(all.contains("1,250.50"), "{all}");
}

#[test]
fn headings_set_left_over_figures_set_right_keep_their_columns() {
    let text: &[&[&str]] = &[
        &["Scheme", "Units", "GDV", "Cost", "Profit"],
        &["Riverside", "120", "48,500,000", "39,250,000", "9,250,000"],
        &["Station Yard", "64", "21,000,000", "22,500,000", "(1,500,000)"],
        &["Mill Lane", "", "0", "350,000", "(350,000)"],
        &["Total", "184", "69,500,000", "62,100,000", "7,400,000"],
    ];
    let mut d = Draw::default();
    let right = [230.0, 300.0, 370.0, 440.0];
    let figures: Vec<(f64, char)> = [(60.0, 'l')].into_iter().chain(right.map(|x| (x, 'r'))).collect();
    // Each heading starts 2 points after the column before ends.
    let heads: Vec<(f64, char)> = [(60.0, 'l')].into_iter().chain(right.map(|x| (x - 70.0 + 2.0, 'l'))).collect();
    set(&mut d, 50.0, 14.0, &heads, &text[..1]);
    set(&mut d, 64.0, 14.0, &figures, &text[1..]);
    assert_eq!(d.only(), rows(text));
}

#[test]
fn left_headings_over_right_figures_are_never_wrong_without_a_warning() {
    let mut dice = Dice(11);
    let grouped = |n: u64| {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
        }
        out
    };
    let mut perfect = 0;
    for n in 0..200 {
        let k = 2 + dice.roll(5) as usize;
        let sizes: Vec<u64> = (0..k).map(|_| [99, 9_999, 999_999, 99_999_999][dice.roll(4) as usize]).collect();
        let mut cells = vec![["Tenant", "Units", "GDV", "Cost", "Rent pa", "Area", "Profit"][..=k].iter().map(|s| s.to_string()).collect::<Vec<_>>()];
        for _ in 0..3 + dice.roll(11) {
            let mut row = vec![dice.pick(&["Boots UK Ltd", "Costa", "Greggs plc", "Vacant", "WH Smith Retail", "Plot 9"]).to_string()];
            row.extend(sizes.iter().map(|s| if dice.roll(8) == 0 { String::new() } else { grouped(1 + dice.roll(*s)) }));
            if row[1..].iter().all(String::is_empty) {
                row[1] = "1".into();
            }
            cells.push(row);
        }
        let pad = dice.between(5.0, 30.0);
        let mut d = Draw::default();
        let mut x = 135.0;
        let mut right = Vec::new();
        for c in 1..=k {
            let w = cells.iter().map(|r| width(&r[c], 10.0)).fold(0.0, f64::max) + pad;
            d.text(x + 2.0, 50.0, 10.0, &cells[0][c]);
            x += w;
            right.push(x);
        }
        d.text(50.0, 50.0, 10.0, "Tenant");
        for (i, r) in cells.iter().enumerate().skip(1) {
            let y = 50.0 + 14.0 * i as f64;
            d.text(50.0, y, 10.0, &r[0]);
            for (t, x) in r[1..].iter().zip(&right) {
                d.right(*x, y, 10.0, t);
            }
        }
        let t = find(0, &d.page).tables;
        let warned = t.iter().any(|t| t.crowded() > 0);
        if t.len() == 1 && t[0].rows == cells {
            perfect += 1;
        } else {
            assert!(warned, "table {n}, pad {pad:.1}\n{cells:?}\n{:?}", t.iter().map(|t| &t.rows).collect::<Vec<_>>());
        }
    }
    assert!(perfect >= 190, "{perfect} of 200");
}

#[test]
fn a_heading_centred_over_two_columns_is_in_the_first_of_them() {
    let heads = [("Passing", "ERV"), ("Passing", "Estimated rental value"), ("Passing rent", "Estimated rental value")];
    for ((one, two), aside) in heads.iter().flat_map(|h| [-10.0, -4.0, 0.0, 4.0].map(|a| (*h, a))) {
        let mut d = Draw::default();
        d.centred(205.0, 50.0, 10.0, one).centred(355.0 + aside, 50.0, 10.0, two);
        let columns = [(60.0, 'l'), (190.0, 'r'), (250.0, 'r'), (340.0, 'r'), (400.0, 'r'), (470.0, 'r')];
        let text: &[&[&str]] = &[
            &["Unit", "£ pa", "£ psf", "£ pa", "£ psf", "WAULT"],
            &["Unit A", "£120,000", "£30.00", "£140,000", "£35.00", "4.2"],
            &["Unit B", "£65,000", "£26.00", "£75,000", "£30.00", "1.8"],
            &["Unit C", "-", "-", "£50,000", "£27.50", "0.0"],
            &["Total", "£185,000", "", "£265,000", "", "3.3"],
        ];
        set(&mut d, 64.0, 14.0, &columns, text);
        let head: &[&[&str]] = &[&["", one, "", two, "", ""]];
        assert_eq!(d.only(), rows(&[head, text].concat()), "{one}, {two} {aside} aside");
    }
}

#[test]
fn figures_nearly_touching_are_still_two_cells() {
    let mut d = Draw::default();
    // The widest figures are 2 points apart.
    let step = width("(1,500,000)", 10.0) + 2.0;
    let right = [200.0, 200.0 + step, 200.0 + 2.0 * step];
    let columns: Vec<(f64, char)> = [(60.0, 'l')].into_iter().chain(right.map(|x| (x, 'r'))).collect();
    let text: &[&[&str]] = &[
        &["Scheme", "GDV", "Cost", "Profit"],
        &["Riverside", "48,500,000", "39,250,000", "9,250,000"],
        &["Station Yard", "21,000,000", "22,500,000", "(1,500,000)"],
        &["Total", "69,500,000", "61,750,000", "7,750,000"],
    ];
    set(&mut d, 50.0, 14.0, &columns, text);
    assert_eq!(d.only(), rows(text));
}

#[test]
fn a_cell_with_two_figures_is_counted() {
    let table = |cell: &str| Table { rows: rows(&[&["Rent"], &[cell]]), ..Table::default() };
    for (cell, n) in [
        ("£100,000 £120,000", 1),
        ("25/12/2026 25/12/2028", 1),
        ("£ 1,250", 0),
        ("1,250", 0),
        ("Levels 1 to 4", 0),
        ("1 March 2017", 0),
        ("0161 496 0000", 0),
        ("- -", 1),
    ] {
        assert_eq!(table(cell).crowded(), n, "{cell}");
    }
}

#[test]
fn a_total_set_apart_is_in_the_table() {
    for apart in [6.0, 14.0, 24.0] {
        let mut d = Draw::default();
        set(&mut d, 50.0, 14.0, ITEM_COLUMNS, &ITEMS[..3]);
        set(&mut d, 92.0 + apart, 14.0, ITEM_COLUMNS, &ITEMS[3..]);
        assert_eq!(d.only(), rows(ITEMS), "{apart} apart");
        // Under a ruled table.
        let mut d = Draw::default();
        d.grid(&[55.0, 160.0, 260.0, 360.0], &[47.0, 63.0, 79.0, 95.0]);
        set(&mut d, 50.0, 16.0, ITEM_COLUMNS, &ITEMS[..3]);
        d.line(180.0, 95.0 + apart - 1.0, 355.0, 95.0 + apart - 1.0);
        set(&mut d, 95.0 + apart, 14.0, ITEM_COLUMNS, &ITEMS[3..]);
        assert_eq!(d.only(), rows(ITEMS), "{apart} under the lines");
    }
}

#[test]
fn sections_parted_by_a_blank_line_are_one_table() {
    let text: &[&[&str]] = &[
        &["Item", "2026", "2027"],
        &["INCOME", "", ""],
        &["Rent", "1,200,000", "1,250,000"],
        &["Service charge", "340,000", "350,000"],
        &["Total income", "1,540,000", "1,600,000"],
        &[],
        &["COSTS", "", ""],
        &["Insurance", "(45,000)", "(47,000)"],
        &["Repairs", "(80,000)", "(20,000)"],
        &["Total costs", "(125,000)", "(67,000)"],
        &[],
        &["Net income", "1,415,000", "1,533,000"],
    ];
    for pitch in [12.0, 14.0, 18.0] {
        let mut d = Draw::default();
        set(&mut d, 50.0, pitch, &[(60.0, 'l'), (300.0, 'r'), (400.0, 'r')], text);
        let want: Vec<&[&str]> = text.iter().copied().filter(|r| !r.is_empty()).collect();
        assert_eq!(d.only(), rows(&want), "pitch {pitch}");
    }
}

#[test]
fn a_section_heading_over_the_first_figures_is_a_row() {
    let mut d = Draw::default();
    let text: &[&[&str]] = &[
        &["REVENUE", "", ""],
        &["Sales valuation", "24,500,000", ""],
        &["Commercial", "3,250,000", "27,750,000"],
        &["OUTLAY", "", ""],
        &["Price", "4,812,500", ""],
    ];
    set(&mut d, 50.0, 13.0, ITEM_COLUMNS, text);
    assert_eq!(d.only(), rows(text));
}

#[test]
fn figures_beside_a_table_that_are_not_in_it_are_counted() {
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, ITEM_COLUMNS, ITEMS);
    d.text(75.0, 125.0, 10.0, "Contingency at").text(170.0, 125.0, 10.0, "5%").text(190.0, 125.0, 10.0, "is").text(290.0, 125.0, 10.0, "£126,000");
    let t = find(0, &d.page).tables;
    assert_eq!(t.len(), 1);
    let inside = t[0].rows.concat().concat().contains("126,000");
    assert!(inside || t[0].left_out > 0, "{t:#?}");
    // Prose and a page number are not figures left out.
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, ITEM_COLUMNS, ITEMS);
    d.text(60.0, 125.0, 10.0, "All figures exclude VAT and fees of 5% unless stated.").centred(300.0, 145.0, 10.0, "4");
    let t = find(0, &d.page).tables;
    assert_eq!((t.len(), t[0].left_out), (1, 0));
}

fn body(texts: &[&str]) -> Vec<Cell> {
    let mut rows = vec![vec!["Ref".to_string()]];
    rows.extend(texts.iter().map(|t| vec![t.to_string()]));
    let t = Table { rows, headings: 1, ..Table::default() };
    sheets(&joined(&[t], true))[0].rows[1..].iter().map(|r| r.cells[0].clone()).collect()
}

#[test]
fn item_numbers_past_nine_keep_their_nought() {
    for refs in [
        &["1", "1.1", "1.2", "1.10", "2", "2.1"][..],
        &["1.8", "1.9", "1.10", "1.11"],
        &["1.1", "1.1.1", "1.1.2", "1.2"],
        &["3.7", "3.8", "3.9", "3.10", "", "4.1"],
    ] {
        assert!(body(refs).iter().all(|c| !matches!(c, Cell::Number(..))), "{refs:?}: {:?}", body(refs));
    }
}

#[test]
fn money_and_areas_with_mixed_decimals_stay_numbers() {
    for figures in [
        &["1.1", "2.10", "3.5", "0.75"][..],
        &["12.5", "12.50", "11.10"],
        &["1.5", "2.75", "3.10", "4.2"],
        &["£1.1", "£1.2", "£1.10"],
        &["1.2", "1.15", "1.30"],
        &["10.10", "10.9", "10.2"],
    ] {
        assert!(body(figures).iter().all(|c| matches!(c, Cell::Number(..))), "{figures:?}: {:?}", body(figures));
    }
}

#[test]
fn a_row_with_no_figure_is_not_dropped_as_a_heading() {
    let columns = [(60.0, 'l'), (160.0, 'l'), (300.0, 'r')];
    let one: &[&[&str]] = &[&["Block", "Status", "Rent"], &["Vacant", "Void", "TBC"], &["Shop", "Let", "£5,000"], &["Store", "Let", "£2,000"]];
    let two: &[&[&str]] = &[&["Vacant", "Void", "TBC"], &["Yard", "Let", "£3,000"], &["Kiosk", "Let", "£1,000"]];
    let headed = [&one[..1], two].concat();
    for (next, repeated) in [(two, 0), (&headed[..], 1)] {
        let mut tables = Vec::new();
        for (page, text) in [one, next].iter().enumerate() {
            let mut d = Draw::default();
            set(&mut d, 50.0, 14.0, &columns, text);
            tables.extend(find(page, &d.page).tables);
        }
        let j = joined(&tables, true);
        assert_eq!((j.len(), j[0].repeated), (1, repeated));
        assert_eq!(j[0].rows, rows(&[one, two].concat()));
    }
}

#[test]
fn a_wrapped_line_that_starts_with_a_date_stays_in_its_cell() {
    let mut d = Draw::default();
    let xs = [50.0, 90.0, 240.0, 350.0];
    let mut y = 50.0;
    let table: &[(&[&[&str]], &str)] = &[
        (&[&["Unit"], &["Tenant"], &["Term"], &["Rent review"]], "Rent pa"),
        (
            &[
                &["1"],
                &["Boots UK Limited (guaranteed", "by Walgreens Boots Alliance)"],
                &["10 years from", "25/12/2016"],
                &["Upwards only, open", "market"],
            ],
            "£435,750",
        ),
        (&[&["2"], &["Costa Limited"], &["15 years from 1 March", "2017"], &["RPI, cap 4% collar 1%"]], "£84,375"),
        (&[&["3"], &["Vacant"], &[], &[]], "-"),
        (&[&["4"], &["Greggs plc"], &["10 years from", "01/02/2017"], &["None"]], "£40,800"),
    ];
    let mut want = Vec::new();
    for (cells, rent) in table {
        for (x, lines) in xs.iter().zip(*cells) {
            for (i, l) in lines.iter().enumerate() {
                d.text(*x, y + 11.5 * i as f64, 10.0, l);
            }
        }
        d.right(540.0, y, 10.0, rent);
        y += 11.5 * cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 + 7.0;
        want.push(cells.iter().map(|c| c.join(" ")).chain([rent.to_string()]).collect::<Vec<_>>());
    }
    assert_eq!(d.only(), want);
}

#[test]
fn a_figure_with_no_name_under_a_text_is_its_own_row() {
    let mut d = Draw::default();
    let text: &[&[&str]] = &[&["Item", "Cost"], &["Piling", "£10,000"], &["Frame", "£40,000"], &["Roof", "To be confirmed"], &["", "£50,000"]];
    set(&mut d, 50.0, 14.0, &[(50.0, 'l'), (300.0, 'r')], text);
    assert_eq!(d.only(), rows(text));
}

#[test]
fn tables_under_different_titles_are_not_joined() {
    let page = |n: usize, titles: &[&str]| {
        let mut d = Draw::default();
        for (i, t) in titles.iter().enumerate() {
            d.text(60.0, 20.0 + 18.0 * i as f64, 12.0, t);
        }
        set(&mut d, 90.0, 14.0, &[(60.0, 'l'), (200.0, 'r')], &[&["Unit", "Rent"], &["1", "£10,000"], &["2", "£12,000"], &["Total", "£22,000"]]);
        find(n, &d.page).tables
    };
    let parts = |a: &[&str], b: &[&str]| joined(&[page(0, a), page(1, b)].concat(), true).len();
    assert_eq!(parts(&["Building A rents"], &["Building B rents"]), 2);
    assert_eq!(parts(&["Valuation report", "Phase 1"], &["Valuation report", "Phase 2"]), 2);
    for (a, b) in [
        (&["Rent schedule"][..], &["Rent schedule"][..]),
        (&["Rent schedule"], &["Rent schedule (continued)"]),
        (&["Rent schedule", "Page 1 of 2"], &["Rent schedule", "Page 2 of 2"]),
        (&["Riverside", "Rent schedule"], &["Riverside"]),
        (&["Rent schedule"], &[]),
    ] {
        assert_eq!(parts(a, b), 1, "{a:?} {b:?}");
    }
}

#[test]
fn a_total_alone_on_the_last_page_is_joined() {
    let columns = [(60.0, 'l'), (160.0, 'l'), (300.0, 'r')];
    let mut d = Draw::default();
    set(&mut d, 50.0, 16.0, &columns, &[&["Block", "Status", "Rent"], &["Shop", "Let", "£5,000"], &["Store", "Let", "£2,000"]]);
    let one = find(0, &d.page);
    for ruled in [true, false] {
        let mut d = Draw::default();
        set(&mut d, 50.0, 16.0, &columns, &[&["Total", "", "£7,000"]]);
        if ruled {
            d.grid(&[55.0, 155.0, 255.0, 305.0], &[47.0, 63.0]);
        }
        let two = find(1, &d.page);
        assert!(two.tables.is_empty());
        let last = one.tables.last().unwrap();
        let rest = rest_of(last, &two).expect("the total");
        let j = joined(&[last.clone(), rest], true);
        assert_eq!((j.len(), j[0].rows.len(), j[0].pages), (1, 4, [0, 1]));
        assert_eq!(j[0].rows[3], ["Total", "", "£7,000"]);
    }
    // Something else at the top of the page is not taken for it.
    let mut d = Draw::default();
    set(&mut d, 50.0, 16.0, &[(60.0, 'l'), (420.0, 'r')], &[&["Net internal area", "12,500"]]);
    assert_eq!(rest_of(one.tables.last().unwrap(), &find(1, &d.page)), None);
}

#[test]
fn two_tables_side_by_side_are_two() {
    let left: &[&[&str]] = &[&["Unit", "Rent"], &["1", "£12,000"], &["2", "£15,500"], &["3", "£9,750"], &["4", "£21,000"]];
    let right: &[&[&str]] = &[&["Year", "CPI", "RPI"], &["2024", "2.5%", "3.5%"], &["2025", "3.4%", "4.2%"], &["2026", "2.9%", "3.8%"]];
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, &[(50.0, 'l'), (150.0, 'r')], left);
    set(&mut d, 50.0, 14.0, &[(330.0, 'l'), (420.0, 'r'), (490.0, 'r')], right);
    assert_eq!(d.found(), [rows(left), rows(right)]);
    // Names a long way from their figures are still one table's.
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, &[(50.0, 'l'), (420.0, 'r'), (490.0, 'r')], right);
    assert_eq!(d.only(), rows(right));
}

#[test]
fn the_person_says_where_the_columns_part() {
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, &[(60.0, 'l'), (250.0, 'r'), (350.0, 'r')], ITEMS);
    let area = [40.0, 40.0, 400.0, 120.0];
    let split = |at: &[f64]| take_at(0, &d.page, area, at).unwrap();
    // One line gone: the two figures share a cell, and it is said.
    let t = split(&[150.0]);
    assert_eq!((t.rows[1].as_slice(), t.crowded()), (&["Fees".to_string(), "120,000 118,500".to_string()][..], 3));
    assert_eq!(split(&[150.0, 275.0]).rows, rows(ITEMS));
    // Lines out of order, twice, outside the area or no number at all.
    assert_eq!(split(&[275.0, 150.0, 150.0, 9_999.0, f64::NAN]).rows, rows(ITEMS));
    assert_eq!(split(&[]).rows[1], ["Fees 120,000 118,500"]);
    // A line through two figures that touch parts them; one through a word does not.
    let mut d = Draw::default();
    d.right(200.0, 50.0, 10.0, "1,250").text(200.0, 50.0, 10.0, "3,400").centred(200.0, 64.0, 10.0, "Forecast");
    for g in d.page.glyphs.iter_mut().skip(5).take(5) {
        g.starts_word = false;
    }
    let t = take_at(0, &d.page, [100.0, 40.0, 300.0, 90.0], &[200.0]).unwrap();
    assert_eq!(t.rows[0], ["1,250", "3,400"]);
    assert_eq!(t.rows[1].concat(), "Forecast");
}

#[test]
fn a_ruled_row_whose_text_wraps_is_one_row() {
    let mut d = Draw::default();
    d.grid(&[50.0, 150.0, 260.0], &[50.0, 66.0, 94.0, 110.0]);
    d.text(55.0, 53.0, 10.0, "Tenant").text(155.0, 53.0, 10.0, "Rent");
    d.text(55.0, 69.0, 10.0, "Boots").text(155.0, 69.0, 10.0, "£100,000").text(155.0, 81.0, 10.0, "£120,000");
    d.text(55.0, 97.0, 10.0, "Greggs").text(155.0, 97.0, 10.0, "£40,000");
    let t = find(0, &d.page).tables;
    assert_eq!(t[0].rows, rows(&[&["Tenant", "Rent"], &["Boots", "£100,000 £120,000"], &["Greggs", "£40,000"]]));
    assert_eq!(t[0].crowded(), 1);
}

#[test]
fn a_date_broken_by_a_narrow_cell_is_put_together() {
    let mut d = Draw::default();
    d.grid(&[50.0, 150.0, 200.0], &[50.0, 66.0, 94.0, 110.0]);
    d.text(55.0, 53.0, 10.0, "Tenant").text(153.0, 53.0, 10.0, "Expiry");
    d.text(55.0, 69.0, 10.0, "Boots UK").text(55.0, 81.0, 10.0, "Ltd").text(153.0, 69.0, 10.0, "24/12/202").text(153.0, 81.0, 10.0, "6");
    d.text(55.0, 97.0, 10.0, "Greggs").text(153.0, 97.0, 10.0, "31/01/27");
    assert_eq!(d.only(), rows(&[&["Tenant", "Expiry"], &["Boots UK Ltd", "24/12/2026"], &["Greggs", "31/01/27"]]));
}

#[test]
fn figures_in_a_cell_with_no_lines_go_beside_their_rows() {
    // The rows of the first column are ruled; the second is one open cell.
    let mut d = Draw::default();
    d.grid(&[50.0, 150.0, 260.0], &[50.0, 98.0]);
    for y in [66.0, 82.0] {
        d.line(50.0, y, 150.0, y);
    }
    for (i, (n, v)) in [("Frame", "£5,000"), ("Roof", "£7,000"), ("Lifts", "£9,000")].iter().enumerate() {
        let y = 53.0 + 16.0 * i as f64;
        d.text(55.0, y, 10.0, n).right(255.0, y, 10.0, v);
    }
    assert_eq!(d.only(), rows(&[&["Frame", "£5,000"], &["Roof", "£7,000"], &["Lifts", "£9,000"]]));
}

#[test]
fn a_sentence_across_the_columns_does_not_hide_them() {
    let mut d = Draw::default();
    let text: &[&[&str]] = &[&["Fees", "Smith", "Agreed"], &["Works", "Jones", "Pending"], &["Lifts", "Brown", "Agreed"]];
    set(&mut d, 50.0, 14.0, &[(60.0, 'l'), (160.0, 'l'), (260.0, 'l')], text);
    // In two pieces, so its line counts among the rows, each over a gap between columns.
    d.text(60.0, 92.0, 10.0, "Subject to contract and").text(200.0, 92.0, 10.0, "board approval");
    let t = take(0, &d.page, [0.0, 0.0, 500.0, 500.0]).unwrap();
    assert_eq!(t.rows[..3], rows(text));
}

#[test]
fn dates_are_text_unless_the_person_asks() {
    let rows = rows(&[&["Expiry", "Rent"], &["25/12/2026", "£5"], &["1.3.27", "£6"]]);
    let j = joined(&[Table { rows, headings: 1, ..Table::default() }], true);
    let cell = |s: &[xlsx::Sheet], r: usize| s[0].rows[r].cells[0].clone();
    assert_eq!(cell(&sheets(&j), 1), Cell::text("25/12/2026"));
    let asked = sheets_with(&j, Dates::DayFirst);
    assert!(matches!(cell(&asked, 1), Cell::Number(_, f) if f == xlsx::NumberFormat::date()));
    assert_eq!(cell(&asked, 2), Cell::text("1.3.27"));
    assert_eq!(j[0].dates(), [1, 1]);
}

#[test]
fn headings_of_several_lines_are_one_row() {
    let mut d = Draw::default();
    for (x, lines) in [(200.0, ["Passing", "rent", "(£ pa)"]), (290.0, ["", "Area", "(sq ft)"]), (390.0, ["Unexpired", "term", "(years)"])] {
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            d.right(x, 50.0 + 12.0 * i as f64, 10.0, l);
        }
    }
    d.text(60.0, 74.0, 10.0, "Tenant");
    let text: &[&[&str]] = &[&["Boots", "435,750", "12,450", "4.2"], &["Costa", "84,375", "1,875", "2.1"], &["Greggs", "40,800", "1,020", "5.0"]];
    set(&mut d, 92.0, 16.0, &[(60.0, 'l'), (200.0, 'r'), (290.0, 'r'), (390.0, 'r')], text);
    let head: &[&[&str]] = &[&["Tenant", "Passing rent (£ pa)", "Area (sq ft)", "Unexpired term (years)"]];
    assert_eq!(d.only(), rows(&[head, text].concat()));
}

#[test]
fn a_total_set_apart_keeps_the_rest_of_its_name() {
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, ITEM_COLUMNS, &ITEMS[..3]);
    d.text(60.0, 108.0, 10.0, "Total construction cost for the").right(250.0, 108.0, 10.0, "2,520,000").right(350.0, 108.0, 10.0, "2,533,750");
    d.text(60.0, 119.5, 10.0, "whole of the works");
    let got = d.only();
    assert_eq!(got[3], ["Total construction cost for the whole of the works", "2,520,000", "2,533,750"], "{got:#?}");
}

#[test]
fn a_total_far_below_is_in_the_table_or_said_to_be_left_out() {
    // From the last row's foot, in letter heights.
    for gap in [2.0, 4.0, 6.0, 7.5, 9.0, 12.0] {
        let mut d = Draw::default();
        set(&mut d, 50.0, 14.0, ITEM_COLUMNS, &ITEMS[..3]);
        d.text(60.0, 88.0 + 10.0 * gap, 10.0, "Total").right(250.0, 88.0 + 10.0 * gap, 10.0, "2,520,000").right(
            350.0,
            88.0 + 10.0 * gap,
            10.0,
            "2,533,750",
        );
        let found = find(0, &d.page);
        let t = &found.tables[0];
        assert!(t.rows.last().is_some_and(|r| r[0] == "Total") || t.left_out == 1, "{gap}: {found:#?}");
    }
}

#[test]
fn a_figure_with_no_name_below_a_table_is_counted_and_a_page_number_is_not() {
    let below = |x: f64, text: &str| {
        let mut d = Draw::default();
        set(&mut d, 50.0, 14.0, ITEM_COLUMNS, &ITEMS[..3]);
        d.right(x, 190.0, 10.0, text);
        find(0, &d.page).tables[0].left_out
    };
    assert_eq!((below(350.0, "2,533,750"), below(300.0, "14")), (1, 0));
}

#[test]
fn headings_set_apart_from_the_figures_are_in_their_table() {
    let mut d = Draw::default();
    set(&mut d, 50.0, 14.0, ITEM_COLUMNS, &ITEMS[..1]);
    d.text(60.0, 88.0, 10.0, "Costs");
    set(&mut d, 102.0, 14.0, ITEM_COLUMNS, &ITEMS[1..]);
    let section: &[&[&str]] = &[&["Costs", "", ""]];
    assert_eq!(d.only(), rows(&[&ITEMS[..1], section, &ITEMS[1..]].concat()));
}

#[test]
fn figures_that_words_keep_as_text_are_counted() {
    let mut d = Draw::default();
    let text: &[&[&str]] =
        &[&["Unit", "Rent", "Terms"], &["1", "£5,000", "None"], &["2", "£50 pa", "Lease of 5 years from 25/12/2026"], &["3", "£7,000", "£60 psf"]];
    set(&mut d, 50.0, 16.0, &[(60.0, 'l'), (200.0, 'r'), (260.0, 'l')], text);
    assert_eq!(find(0, &d.page).tables[0].marked(), 2);
}
