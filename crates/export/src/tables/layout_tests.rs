//! Layouts that once moved, changed or lost a figure.

use super::tests::{Dice, Draw, rows, width};
use super::*;
use crate::xlsx::{self, Cell};

/// Rows of text at `pitch`, each column at its x: `l`eft, `r`ight or `c`entred there.
pub(super) fn set(d: &mut Draw, top: f64, pitch: f64, columns: &[(f64, char)], text: &[&[&str]]) {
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
    under("Rate", texts)
}

fn under(heading: &str, texts: &[&str]) -> Vec<Cell> {
    let mut rows = vec![vec![heading.to_string()]];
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
        &["1.00", "1.05", "1.10", "1.15"],
        &["22.05", "22.10", "22.50", "23.00"],
        &["0.95", "1.00", "1.05", "1.10"],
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

#[test]
fn item_numbers_are_told_by_their_heading_or_their_steps() {
    let text = |heading, texts: &[&str]| under(heading, texts).iter().all(|c| !matches!(c, Cell::Number(..)));
    assert!(text("Item", &["1.1", "1.2", "1.3"]) && text("Ref.", &["2.01", "2.02", "2.05"]) && text("No.", &["1.1", "1.2", "2.1"]));
    assert!(text("Rate", &["1.01", "1.02", "1.03", "1.04", "1.05", "1.06", "1.07", "1.08", "1.09", "1.10"]));
    assert!(!text("Rate", &["1.1", "1.2", "1.3"]) && !text("Item", &["1.3", "1.1", "2.5"]));
}

/// A rent roll whose longest name ends `gap` before the rents, which end at one place.
fn rent_roll(gap: f64, text: &[&[&str]], columns: &[(f64, char)]) -> Draw {
    let near = text.iter().skip(1).map(|r| width(r[0], 10.0) + width(r[1], 10.0)).fold(0.0, f64::max);
    let end = 50.0 + near + gap;
    let at: Vec<(f64, char)> = [(50.0, 'l'), (end, 'r')].into_iter().chain(columns.iter().map(|(x, how)| (end + x, *how))).collect();
    let mut d = Draw::default();
    set(&mut d, 50.0, 15.0, &at, text);
    d
}

const LONG_NAME: &[&[&str]] = &[
    &["Tenant", "Rent", "Area", "Use"],
    &["Costa Limited", "84,375", "1,875", "Retail"],
    &["Marlow and Finch Opticians Limited", "435,750", "950", "Class E"],
    &["Greggs plc", "40,800", "1,020", "Retail"],
    &["Orion Legal LLP", "478,230", "8,390", "Office"],
    &["Total", "1,039,155", "12,235", ""],
];

#[test]
fn figures_close_to_the_longest_name_keep_their_column() {
    let small: &[&[&str]] = &[
        &["Item", "Units", "Beds", "Status"],
        &["Phase 2 ground floor", "12", "24", "Let"],
        &["Unit 4", "150", "310", "Under offer"],
        &["12 High Street", "8", "9", "Let"],
        &["Total", "170", "343", ""],
    ];
    for text in [LONG_NAME, small] {
        for gap in [3.4, 4.0, 5.0, 6.5, 8.0, 12.0, 20.0] {
            assert_eq!(rent_roll(gap, text, &[(60.0, 'r'), (90.0, 'l')]).only(), rows(text), "{gap}");
        }
    }
    // Several names as near as that, and a total wider than the space beside them.
    let near: &[&[&str]] = &[
        &["Tenant", "Rent", "Area", "Use"],
        &["Marlow and Finch Limited", "8,750", "950", "Class E"],
        &["Hartwell Dental Partners", "40,800", "1,020", "Retail"],
        &["Oakwood House Company", "478,230", "8,390", "Office"],
        &["Costa", "9,000", "390", "Office"],
        &["Total", "1,039,155,000", "12,235", ""],
    ];
    for gap in [3.4, 5.0, 8.0] {
        assert_eq!(rent_roll(gap, near, &[(60.0, 'r'), (90.0, 'l')]).only(), rows(near), "{gap}");
    }
}

#[test]
fn a_text_close_after_a_column_of_figures_is_a_column() {
    let text: &[&[&str]] = &[
        &["Unit", "Area", "Use", "Rent"],
        &["A", "950", "Office", "12,000"],
        &["B", "875", "Retail", "9,500"],
        &["C", "1,640", "Class E", "8,250"],
        &["Total", "3,465", "", "29,750"],
    ];
    for gap in [3.4, 4.0, 5.0, 8.0] {
        let mut d = Draw::default();
        set(&mut d, 50.0, 15.0, &[(50.0, 'l'), (120.0, 'r'), (120.0 + gap, 'l'), (260.0, 'r')], text);
        assert_eq!(d.only(), rows(text), "{gap}");
    }
}

#[test]
fn a_figure_that_stands_apart_in_a_text_is_counted() {
    let table = |odd: &[(&str, f64)]| {
        let mut d = Draw::default();
        let names = ["12 High Street", "Unit 4", "Phase 2", "Fees at 5%", "Plot 1.2 and yard"];
        for (i, name) in names.iter().enumerate() {
            let y = 50.0 + 15.0 * i as f64;
            d.text(50.0, y, 10.0, name).right(300.0, y, 10.0, "1,250").right(360.0, y, 10.0, "980");
        }
        let y = 50.0 + 15.0 * names.len() as f64;
        d.right(300.0, y, 10.0, "2,250").right(360.0, y, 10.0, "1,980");
        for (t, x) in odd {
            d.text(*x, y, 10.0, t);
        }
        let t = find(0, &d.page).tables.remove(0);
        t.marked() + t.crowded()
    };
    assert_eq!(table(&[("Shop", 50.0)]), 0);
    assert_eq!(table(&[("Shop 4,000", 50.0)]), 0, "a space apart is one text");
    assert_eq!(table(&[("Shop", 50.0), ("4,000", 50.0 + width("Shop", 10.0) + 4.2)]), 1);
    assert_eq!(table(&[("Shop", 50.0), ("750", 50.0 + width("Shop", 10.0) + 5.0)]), 1);
}

/// With two lines there is little to line up with, so a figure as near as a word can stay with
/// the name. It is counted, unless it is the name's own.
#[test]
fn a_figure_with_the_name_where_the_other_rows_have_a_column_is_counted() {
    for (name, own) in [("Oakwood House Management", "750"), ("Unit 9 and yard", "88")] {
        for gap in [3.0, 3.4, 4.0, 6.0] {
            let mut d = Draw::default();
            let left = 50.0 + width(name, 10.0) + gap;
            let right = left + width(own, 10.0);
            d.text(50.0, 50.0, 10.0, name).text(left, 50.0, 10.0, own).right(right + 60.0, 50.0, 10.0, "12,500");
            d.text(50.0, 65.0, 10.0, "Unit 4").right(right, 65.0, 10.0, "61").right(right + 60.0, 65.0, 10.0, "9,250");
            let t = find(0, &d.page).tables.remove(0);
            let apart = t.rows.first().and_then(|r| r.get(1)).is_some_and(|c| c == own);
            assert!(apart || t.marked() == 1, "{name} {gap}: {:?}", t.rows);
        }
    }
    let mut d = Draw::default();
    for (i, name) in ["Unit 4", "Phase 2", "12 High Street", "Shop 10"].iter().enumerate() {
        let y = 50.0 + 15.0 * i as f64;
        d.text(50.0, y, 10.0, name).right(300.0, y, 10.0, "1,250");
        if i != 1 {
            d.right(200.0, y, 10.0, "61");
        }
    }
    assert_eq!(find(0, &d.page).tables.remove(0).marked(), 0, "an empty cell beside a name with a number");
}

#[test]
fn words_with_two_amounts_side_by_side_are_counted() {
    let of = |t: &str| Table { rows: rows(&[&["Unit", "Rent"], &[t, "1"]]), headings: 1, ..Table::default() }.crowded();
    assert_eq!(of("Boots UK Ltd 84,375 1,875"), 1);
    assert_eq!(of("From £5,000 to £6,000"), 0);
    assert_eq!(of("Unit 4 and 5"), 0);
}

#[test]
fn rents_in_steps_in_one_ruled_cell_stay_in_it() {
    let mut d = Draw::default();
    d.grid(&[50.0, 150.0, 260.0, 340.0], &[50.0, 70.0, 116.0, 136.0, 156.0]);
    d.text(55.0, 54.0, 10.0, "Unit").text(155.0, 54.0, 10.0, "Terms").right(335.0, 54.0, 10.0, "Rent");
    d.text(55.0, 74.0, 10.0, "Shop");
    for (i, (year, rent)) in [("Year 1", "£5,000"), ("Year 2", "£6,000"), ("Year 3", "£7,000")].iter().enumerate() {
        let y = 74.0 + 13.0 * i as f64;
        d.text(155.0, y, 10.0, year).right(335.0, y, 10.0, rent);
    }
    d.text(55.0, 120.0, 10.0, "Store").text(155.0, 120.0, 10.0, "Fixed").right(335.0, 120.0, 10.0, "£900");
    d.text(55.0, 140.0, 10.0, "Yard").text(155.0, 140.0, 10.0, "Fixed").right(335.0, 140.0, 10.0, "£800");
    let t = find(0, &d.page).tables;
    let shop = &t[0].rows[1];
    assert_eq!(t[0].rows.len(), 4, "{t:#?}");
    assert_eq!((shop[0].as_str(), shop[2].as_str()), ("Shop", "£5,000 £6,000 £7,000"));
    assert!(t[0].crowded() > 0, "and that is said");
}

#[test]
fn a_row_cut_by_the_end_of_the_page_is_one_row() {
    let heading: &[&str] = &["Unit", "Tenant", "Rent"];
    let one: &[&[&str]] = &[heading, &["Unit 1", "Costa", "9,000"], &["Unit 2", "The Trustees of the Hallam", "86,573"]];
    let two: &[&[&str]] = &[&["Unit 3", "Greggs", "72,767"], &["Unit 4", "Boots", "18,273"]];
    let columns = [(50.0, 'l'), (130.0, 'l'), (400.0, 'r')];
    let whole = rows(&[heading, one[1], &["Unit 2", "The Trustees of the Hallam Road Pension Scheme", "86,573"], two[0], two[1]]);
    let pages = |start: f64, headed: bool, rest: &[&str]| {
        let mut a = Draw::default();
        set(&mut a, 700.0, 20.0, &columns, one);
        let mut b = Draw::default();
        if headed {
            set(&mut b, 50.0, 20.0, &columns, &[heading]);
        }
        set(&mut b, start, 20.0, &columns, &[&[rest][..], two].concat());
        let tables: Vec<Table> = [&a, &b].iter().enumerate().flat_map(|(i, d)| find(i, &d.page).tables).collect();
        joined(&tables, true)
    };
    // Under headings repeated close above it, further off, and with none.
    for (start, headed) in [(64.0, true), (70.0, true), (50.0, false)] {
        let j = pages(start, headed, &["", "Road Pension Scheme", ""]);
        assert_eq!(j.len(), 1, "{start} {headed}: {j:#?}");
        assert_eq!(j[0].rows, whole, "{start} {headed}");
    }
    // A figure with no name is a row of its own.
    let j = pages(70.0, true, &["", "", "95,573"]);
    assert_eq!(j[0].rows.len(), 6, "{j:#?}");
}

#[test]
fn a_column_alone_on_a_page_is_told_from_text() {
    let page = |texts: &[&str], how: char| {
        let mut d = Draw::default();
        let text: Vec<[&str; 1]> = texts.iter().map(|t| [*t]).collect();
        set(&mut d, 50.0, 15.0, &[(120.0, how)], &text.iter().map(|t| &t[..]).collect::<Vec<_>>());
        find(1, &d.page)
    };
    assert!(page(&["WAULT", "4", "2", "5", "4"], 'r').lone_column);
    assert!(page(&["Rent", "£1,250", "£975", "£12,000"], 'l').lone_column);
    assert!(!page(&["Contents", "The site", "Planning", "12"], 'l').lone_column);
    assert!(!page(&["4"], 'c').lone_column, "a page number");
}

/// A rent roll with a line under each row and no others, whose names take one to four lines, on
/// pages of `most` rows, each with the headings. `how` is where the figures are beside a name:
/// at the `t`op, `m`iddle or `b`ottom. Its rows as they should read come with it.
fn ruled_rows(n: usize, most: usize, how: char) -> (Vec<Draw>, Vec<Vec<String>>) {
    const NAMES: [&[&str]; 6] = [
        &["Costa Limited"],
        &["The Secretary of State", "for Work and", "Pensions"],
        &["Hartwell Dental", "Partnership LLP"],
        &["Orion Legal LLP"],
        &["Bright Horizons Family", "Solutions Limited", "trading as Little", "Acorns Nursery"],
        &["Greggs plc"],
    ];
    const LEADING: f64 = 11.5;
    let heading = ["Tenant", "Rent pa", "Area sq ft", "Next review"];
    let mut whole = vec![heading.map(String::from).to_vec()];
    let mut pages = Vec::new();
    for page in (0..n).collect::<Vec<_>>().chunks(most) {
        let mut d = Draw::default();
        let mut y = 50.0;
        let mut put = |y: f64, lines: &[&str], rest: [&str; 3]| {
            let deep = LEADING * lines.len() as f64;
            let off = match how {
                't' => 0.0,
                'm' => (deep - LEADING) / 2.0,
                _ => deep - LEADING,
            };
            for (i, l) in lines.iter().enumerate() {
                d.text(50.0, y + LEADING * i as f64, 10.0, l);
            }
            d.right(260.0, y + off, 10.0, rest[0]).right(340.0, y + off, 10.0, rest[1]).text(370.0, y + off, 10.0, rest[2]);
            d.page.lines.push([48.0, y + deep + 4.0, 450.0, y + deep + 4.0]);
            y + deep + 9.0
        };
        y = put(y, &[heading[0]], [heading[1], heading[2], heading[3]]);
        for &i in page {
            let name = NAMES.get(i % NAMES.len()).copied().unwrap_or_default();
            let (rent, area) = (format!("{},{:03}", 20 + i, 7 * i % 1000), format!("1,{:03}", 13 * i % 1000));
            let review = if i % 5 == 4 { "TBC" } else { "24/06/2029" };
            y = put(y, name, [&rent, &area, review]);
            whole.push(vec![name.join(" "), rent, area, review.into()]);
        }
        pages.push(d);
    }
    (pages, whole)
}

#[test]
fn a_row_between_two_lines_is_one_however_many_lines_its_name_takes() {
    for how in ['t', 'm', 'b'] {
        for (n, most) in [(12, 12), (60, 60), (60, 17), (13, 12)] {
            let (pages, whole) = ruled_rows(n, most, how);
            let tables: Vec<Table> = pages.iter().enumerate().flat_map(|(i, d)| find(i, &d.page).tables).collect();
            assert_eq!(tables.len(), pages.len(), "{how} {n} by {most}");
            let j = joined(&tables, true);
            assert_eq!(j.len(), 1, "{how} {n} by {most}");
            assert_eq!(j[0].rows, whole, "{how} {n} by {most}");
            assert!(tables.iter().all(|t| !t.in_pieces && t.left_out == 0 && t.marked() + t.crowded() == 0), "{how} {n} by {most}");
        }
    }
}

/// Two tables ruled to one width with `between` from the last line of one to the first of the
/// other.
fn two_ruled(between: &[&str], second: &[&[&str]]) -> Vec<Table> {
    let columns = [(50.0, 'l'), (260.0, 'r'), (340.0, 'r')];
    let mut d = Draw::default();
    let mut y = 50.0;
    let put = |d: &mut Draw, y: &mut f64, rows: &[&[&str]]| {
        for r in rows {
            set(d, *y, 14.0, &columns, &[*r]);
            d.page.lines.push([48.0, *y + 15.0, 345.0, *y + 15.0]);
            *y += 19.0;
        }
    };
    put(
        &mut d,
        &mut y,
        &[&["Building A", "Rent", "Area"], &["Shop 1", "12,000", "900"], &["Shop 2", "14,500", "1,100"], &["Total", "26,500", "2,000"]],
    );
    for l in between {
        d.text(50.0, y, 10.0, l);
        y += 12.5;
    }
    put(&mut d, &mut y, second);
    find(0, &d.page).tables
}

const SECOND: &[&[&str]] =
    &[&["Building B", "Rent", "Area"], &["Shop 3", "8,000", "700"], &["Shop 4", "9,250", "810"], &["Total", "17,250", "1,510"]];

#[test]
fn a_paragraph_between_two_tables_of_one_width_parts_them() {
    let note = [
        "The rents above are net of VAT and of any service charge.",
        "Shop 2 is let to its present tenant until June 2031 at",
        "the rent shown, reviewed every five years.",
    ];
    let titles = ["Rents are net of VAT.", "Second building", "Let to June 2031"];
    for between in [&note, &titles] {
        let t = two_ruled(between, SECOND);
        assert_eq!(t.len(), 2, "{:?}", t.iter().map(|t| &t.rows).collect::<Vec<_>>());
        assert_eq!(t[1].rows, rows(SECOND));
        assert!(t.iter().all(|t| !t.in_pieces), "each has its headings");
    }
}

#[test]
fn a_table_that_may_be_in_pieces_says_so() {
    let columns = [(50.0, 'l'), (250.0, 'r')];
    let note = [
        "The units below are let on the terms of the whole,",
        "and are held over from year to year until all of the",
        "works to the roof and the yard are done and paid for.",
    ];
    // Below the note the same columns go on, with headings of their own or with none.
    let pieces = |rest: &[&[&str]]| {
        let mut d = Draw::default();
        set(&mut d, 50.0, 16.0, &columns, &[&["Unit", "Rent"], &["Shop", "5,000"], &["Store", "2,000"], &["Yard", "1,000"]]);
        for (i, l) in note.iter().enumerate() {
            d.text(50.0, 170.0 + 12.0 * i as f64, 10.0, l);
        }
        set(&mut d, 266.0, 16.0, &columns, rest);
        find(0, &d.page).tables.iter().map(|t| t.in_pieces).collect::<Vec<_>>()
    };
    let more: &[&[&str]] = &[&["Kiosk", "900"], &["Flat", "8,500"], &["Depot", "7,250"]];
    assert_eq!(pieces(more), [false, true]);
    assert_eq!(pieces(&[&[&["Unit", "Rent"][..]], more].concat()), [false, false]);
}

#[test]
fn a_figure_with_no_name_at_the_top_of_a_page_never_joins_the_row_before() {
    let columns = [(50.0, 'l'), (130.0, 'l'), (400.0, 'r')];
    let pages = |end: &[&str], start: &[&str]| {
        let mut a = Draw::default();
        set(&mut a, 700.0, 20.0, &columns, &[&["Unit", "Tenant", "Rent"], &["Unit 1", "Costa", "9,000"], end]);
        let mut b = Draw::default();
        set(&mut b, 50.0, 20.0, &columns, &[start, &["Unit 3", "Greggs", "72,767"], &["Unit 4", "Boots", "18,273"]]);
        let t: Vec<Table> = [&a, &b].iter().enumerate().flat_map(|(i, d)| find(i, &d.page).tables).collect();
        assert_eq!(t.len(), 2);
        (joins_unsurely(&t[0], &t[1]), joined(&t, true).into_iter().flat_map(|j| j.rows).collect::<Vec<_>>())
    };
    let (_, r) = pages(&["Unit 2", "Orion", "TBC"], &["", "", "1,250"]);
    assert_eq!(r[2], ["Unit 2", "Orion", "TBC"], "{r:?}");
    assert_eq!(r[3][2], "1,250", "{r:?}");
    // Words alone join it, and are said to where nothing shows that they go on.
    let (unsure, r) = pages(&["Unit 2", "Orion", "8,000"], &["", "Vacant", ""]);
    assert!(unsure || r[2][1] == "Orion", "{r:?}");
    for (end, rest) in [("The Trustees of", "Orion"), ("Orion Legal", "and Partners"), ("Orion (formerly", "Hallam)")] {
        let (unsure, r) = pages(&["Unit 2", end, "8,000"], &["", rest, ""]);
        assert_eq!(r[2], ["Unit 2", &format!("{end} {rest}"), "8,000"]);
        assert!(!unsure, "{end} {rest}");
    }
}

#[test]
fn headings_of_three_lines_over_the_first_line_are_whole() {
    // A name's heading of one line is beside the middle of the others, as browsers set it.
    for (pitch, three) in [(13.5, true), (12.0, false)] {
        let mut d = Draw::default();
        let y = 50.0;
        let middle = if three { y + 13.5 } else { y + 6.75 };
        d.text(50.0, middle, 11.0, "Tenant").right(400.0, middle, 11.0, "Total £");
        for (i, (rent, charge)) in [("Rent", "Service"), ("pa", "charge"), ("£", "£")].iter().take(if three { 3 } else { 2 }).enumerate() {
            d.right(230.0, y + 13.5 * i as f64, 11.0, rent).right(310.0, y + 13.5 * i as f64, 11.0, charge);
        }
        let mut y = y + 13.5 * if three { 3.0 } else { 2.0 };
        let rents: &[&[&str]] = &[
            &["Costa Limited", "66,112", "8,969", "75,081"],
            &["Orion Legal LLP", "101,190", "5,378", "106,568"],
            &["Greggs plc", "40,496", "1,038", "41,534"],
        ];
        for r in rents {
            d.page.lines.push([48.0, y, 402.0, y]);
            set(&mut d, y + 1.5, pitch, &[(50.0, 'l'), (230.0, 'r'), (310.0, 'r'), (400.0, 'r')], &[r]);
            y += 16.0;
        }
        d.page.lines.push([48.0, y, 402.0, y]);
        let got = d.only();
        let heading: &[&str] =
            if three { &["Tenant", "Rent pa £", "Service charge £", "Total £"] } else { &["Tenant", "Rent pa", "Service charge", "Total £"] };
        assert_eq!(got, rows(&[&[heading][..], rents].concat()));
    }
}

#[test]
fn the_rest_of_a_text_under_ruled_headings_stays_in_its_column() {
    // The headings are boxed, and all the rows under them together.
    let mut d = Draw::default();
    let columns = [(50.0, 'l'), (110.0, 'l'), (400.0, 'r')];
    d.grid(&[45.0, 105.0, 320.0, 405.0], &[46.0, 64.0]);
    set(&mut d, 50.0, 14.0, &columns, &[&["Item", "Element", "Total"]]);
    let body: &[&[&str]] = &[
        &["1.8", "Internal walls", "5,239,198"],
        &["1.9", "External walls, brick outer leaf", "560,747"],
        &["", "102.5mm thick", ""],
        &["1.10", "Wall finishes", "2,229,962"],
        &["1.11", "Floor finishes", "3,856,669"],
    ];
    set(&mut d, 68.0, 12.0, &columns, body);
    d.line(45.0, 64.0, 45.0, 130.0).line(405.0, 64.0, 405.0, 130.0);
    d.line(45.0, 130.0, 405.0, 130.0);
    let t = find(0, &d.page).tables;
    let got = &t[0].rows;
    assert!(got.iter().any(|r| r[0] == "1.9" && r[1].ends_with("102.5mm thick")), "{got:?}");
    let ten = got.iter().position(|r| r[0] == "1.10").unwrap();
    assert!(matches!(sheets(&joined(&t, true))[0].rows[ten].cells[0], Cell::Text(_)), "1.10 is not 1.1");
}
