use super::*;
use crate::xlsx::{self, NumberFormat};

/// A page drawn the way a PDF's text comes: letter boxes and lines.
#[derive(Default)]
pub(super) struct Draw {
    pub(super) page: PageInput,
    /// Every word drawn, for checking none is lost.
    drawn: Vec<String>,
}

/// About the widths of a sans-serif face, in parts of the size.
fn advance(c: char) -> f64 {
    match c {
        ' ' | '.' | ',' | 'i' | 'l' | 'j' | 't' | 'f' | 'I' | '/' => 0.278,
        '(' | ')' | '-' | 'r' => 0.333,
        'm' | 'M' | 'W' | '%' => 0.86,
        'A'..='Z' => 0.69,
        _ => 0.556,
    }
}

pub(super) fn width(s: &str, size: f64) -> f64 {
    s.chars().map(advance).sum::<f64>() * size
}

impl Draw {
    /// `s` with its left end at `x` and the top of its letters at `y`.
    pub(super) fn text(&mut self, x: f64, y: f64, size: f64, s: &str) -> &mut Self {
        let mut at = x;
        let mut starts_word = true;
        for c in s.chars() {
            let w = advance(c) * size;
            if c == ' ' {
                starts_word = true;
            } else {
                let rect = [at, y, at + w, y + size * 1.1];
                self.page.glyphs.push(Glyph { text: c.into(), rect, direction: [1.0, 0.0], starts_word });
                starts_word = false;
            }
            at += w;
        }
        self.drawn.extend(s.split_whitespace().map(String::from));
        self
    }

    pub(super) fn right(&mut self, x: f64, y: f64, size: f64, s: &str) -> &mut Self {
        self.text(x - width(s, size), y, size, s)
    }

    pub(super) fn centred(&mut self, x: f64, y: f64, size: f64, s: &str) -> &mut Self {
        self.text(x - width(s, size) / 2.0, y, size, s)
    }

    pub(super) fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) -> &mut Self {
        self.page.lines.push([x0, y0, x1, y1]);
        self
    }

    /// A full grid with these edges.
    pub(super) fn grid(&mut self, xs: &[f64], ys: &[f64]) -> &mut Self {
        for x in xs {
            self.line(*x, ys[0], *x, ys[ys.len() - 1]);
        }
        for y in ys {
            self.line(xs[0], *y, xs[xs.len() - 1], *y);
        }
        self
    }

    pub(super) fn found(&self) -> Vec<Vec<Vec<String>>> {
        find(0, &self.page).tables.into_iter().map(|t| t.rows).collect()
    }

    pub(super) fn only(&self) -> Vec<Vec<String>> {
        let mut t = self.found();
        assert_eq!(t.len(), 1, "{t:#?}");
        t.remove(0)
    }
}

fn sorted_words<'a>(texts: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut w: Vec<String> = texts.into_iter().flat_map(|t| t.split_whitespace()).map(String::from).collect();
    w.sort();
    w
}

pub(super) fn rows(text: &[&[&str]]) -> Vec<Vec<String>> {
    text.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
}

/// A tenancy schedule set by white space: text left, figures right.
fn spaced_schedule(d: &mut Draw, top: f64) {
    let right = [250.0, 330.0, 400.0];
    d.text(50.0, top, 10.0, "Unit")
        .right(right[0], top, 10.0, "Area sq ft")
        .right(right[1], top, 10.0, "Rent pa")
        .right(right[2], top, 10.0, "Yield");
    for (i, r) in
        [["Unit 1 Smith", "1,250", "£31,250", "5.25%"], ["Unit 2 Jones", "980", "£24,500", "5.5%"], ["Unit 3 Vacant", "2,100", "(3,400)", "-"]]
            .iter()
            .enumerate()
    {
        let y = top + 16.0 * (i + 1) as f64;
        d.text(50.0, y, 10.0, r[0]);
        for (t, x) in r[1..].iter().zip(right) {
            d.right(x, y, 10.0, t);
        }
    }
}

fn schedule_rows() -> Vec<Vec<String>> {
    rows(&[
        &["Unit", "Area sq ft", "Rent pa", "Yield"],
        &["Unit 1 Smith", "1,250", "£31,250", "5.25%"],
        &["Unit 2 Jones", "980", "£24,500", "5.5%"],
        &["Unit 3 Vacant", "2,100", "(3,400)", "-"],
    ])
}

#[test]
fn a_table_lined_up_by_white_space_is_found_between_paragraphs() {
    let mut d = Draw::default();
    d.text(50.0, 40.0, 10.0, "The tenancies at the building are set out below and are subject to contract in every case.");
    d.text(50.0, 52.0, 10.0, "Rents are quoted per annum and exclude the service charge, which is capped.");
    spaced_schedule(&mut d, 90.0);
    d.text(50.0, 180.0, 10.0, "The landlord makes no promise as to the figures given above, which were taken from others.");
    assert_eq!(d.only(), schedule_rows());
}

#[test]
fn a_ruled_table_keeps_wrapped_lines_in_their_cell() {
    let mut d = Draw::default();
    d.grid(&[50.0, 150.0, 220.0, 300.0], &[50.0, 70.0, 110.0, 130.0]);
    d.text(55.0, 54.0, 10.0, "Tenant").text(155.0, 54.0, 10.0, "Expiry").right(295.0, 54.0, 10.0, "Rent");
    d.text(55.0, 74.0, 10.0, "Smith and Sons")
        .text(55.0, 86.0, 10.0, "Holdings Limited")
        .text(155.0, 80.0, 10.0, "24/03/2031")
        .right(295.0, 80.0, 10.0, "£1,250");
    d.text(55.0, 114.0, 10.0, "Jones").right(295.0, 114.0, 10.0, "£980");
    assert_eq!(
        d.only(),
        rows(&[&["Tenant", "Expiry", "Rent"], &["Smith and Sons Holdings Limited", "24/03/2031", "£1,250"], &["Jones", "", "£980"]])
    );
}

#[test]
fn a_wrapped_cell_in_an_unruled_table_stays_one_cell() {
    for (leading, pitch) in [(11.0, 18.0), (12.0, 12.0)] {
        let mut d = Draw::default();
        let mut y = 50.0;
        d.text(50.0, y, 10.0, "Item").right(300.0, y, 10.0, "Cost");
        for (lines, cost) in [
            (vec!["Demolition"], "£10,000"),
            (vec!["Groundworks and piling", "including the temporary", "works design"], "£250,000"),
            (vec!["Frame"], "£400,000"),
            (vec!["Roof"], "£90,000"),
        ] {
            y += pitch;
            d.right(300.0, y, 10.0, cost);
            for (i, l) in lines.iter().enumerate() {
                y += if i > 0 { leading } else { 0.0 };
                d.text(50.0, y, 10.0, l);
            }
        }
        let want = rows(&[
            &["Item", "Cost"],
            &["Demolition", "£10,000"],
            &["Groundworks and piling including the temporary works design", "£250,000"],
            &["Frame", "£400,000"],
            &["Roof", "£90,000"],
        ]);
        assert_eq!(d.only(), want, "leading {leading}, rows {pitch}");
    }
}

#[test]
fn a_cell_centred_beside_a_wrapped_one_is_in_its_row() {
    let mut d = Draw::default();
    for (i, (name, area, rent)) in [("Unit 1", "500", "£10"), ("Unit 2", "600", "£20"), ("Unit 3", "700", "£30")].iter().enumerate() {
        let y = 50.0 + 30.0 * i as f64;
        if i == 1 {
            d.text(50.0, y - 6.0, 10.0, "Unit 2 and store").text(50.0, y + 6.0, 10.0, "at the rear");
        } else {
            d.text(50.0, y, 10.0, name);
        }
        d.right(250.0, y, 10.0, area).right(320.0, y, 10.0, rent);
    }
    assert_eq!(d.only(), rows(&[&["Unit 1", "500", "£10"], &["Unit 2 and store at the rear", "600", "£20"], &["Unit 3", "700", "£30"]]));
}

#[test]
fn sub_headings_and_totals_keep_rows_of_their_own() {
    let mut d = Draw::default();
    let mut y = 50.0;
    for r in [
        ["Item", "Cost"],
        ["Substructure", ""],
        ["Piling", "£10,000"],
        ["Pile caps", "£12,000"],
        ["Superstructure", ""],
        ["Frame", "£40,000"],
        ["", "£62,000"],
    ] {
        d.text(50.0, y, 10.0, r[0]).right(300.0, y, 10.0, r[1]);
        y += 12.0;
    }
    let got = d.only();
    assert_eq!(got.len(), 7, "{got:#?}");
    assert_eq!(got[4], ["Superstructure", ""]);
    assert_eq!(got[6], ["", "£62,000"]);
}

#[test]
fn a_merged_heading_is_in_the_first_column_it_covers() {
    // Ruled: the cell over the last two columns has no line in it.
    let mut d = Draw::default();
    for y in [50.0, 70.0, 90.0, 110.0] {
        d.line(50.0, y, 290.0, y);
    }
    for (x, top) in [(50.0, 50.0), (130.0, 50.0), (210.0, 70.0), (290.0, 50.0)] {
        d.line(x, top, x, 110.0);
    }
    d.text(55.0, 54.0, 10.0, "Unit").centred(210.0, 54.0, 10.0, "Passing rent");
    d.text(135.0, 74.0, 10.0, "£ pa").text(215.0, 74.0, 10.0, "£ psf");
    d.text(55.0, 94.0, 10.0, "1").right(205.0, 94.0, 10.0, "31,250").right(285.0, 94.0, 10.0, "25.00");
    assert_eq!(d.only(), rows(&[&["Unit", "Passing rent", ""], &["", "£ pa", "£ psf"], &["1", "31,250", "25.00"]]));

    // The same without lines.
    let mut d = Draw::default();
    d.text(55.0, 54.0, 10.0, "Unit").centred(210.0, 54.0, 10.0, "Passing rent");
    d.right(200.0, 70.0, 10.0, "£ pa").right(280.0, 70.0, 10.0, "£ psf");
    for (i, (u, a, b)) in [("1", "131,250", "25.00"), ("2", "231,250", "26.00"), ("3", "31,250", "27.00")].iter().enumerate() {
        let y = 86.0 + 16.0 * i as f64;
        d.text(55.0, y, 10.0, u).right(200.0, y, 10.0, a).right(280.0, y, 10.0, b);
    }
    let got = d.only();
    assert_eq!(got[0], ["Unit", "Passing rent", ""], "{got:#?}");
    assert_eq!(got[2], ["1", "131,250", "25.00"]);
}

#[test]
fn lines_only_round_the_outside_or_only_across_still_give_every_cell() {
    let want = schedule_rows();
    // A box and a line under the heading, no column lines.
    let mut d = Draw::default();
    spaced_schedule(&mut d, 54.0);
    d.grid(&[45.0, 405.0], &[50.0, 68.0, 120.0]);
    assert_eq!(d.only(), want, "boxed");
    // Lines across only, as in a set of accounts.
    let mut d = Draw::default();
    spaced_schedule(&mut d, 54.0);
    for y in [50.0, 68.0, 120.0] {
        d.line(45.0, y, 405.0, y);
    }
    assert_eq!(d.only(), want, "lines across");
    // Column lines and a heading line, no lines between the rows.
    let mut d = Draw::default();
    spaced_schedule(&mut d, 54.0);
    d.grid(&[45.0, 150.0, 260.0, 340.0, 405.0], &[50.0, 68.0, 120.0]);
    assert_eq!(d.only(), want, "column lines");
}

#[test]
fn figures_that_touch_across_a_ruled_line_are_two_cells() {
    let mut d = Draw::default();
    d.grid(&[50.0, 100.0, 150.0], &[50.0, 66.0, 82.0]);
    d.text(55.0, 52.0, 10.0, "Low").text(105.0, 52.0, 10.0, "High");
    // One run of letters with no space, the line through its middle.
    d.right(99.8, 68.0, 10.0, "1,234");
    d.text(100.2, 68.0, 10.0, "5,678");
    for g in d.page.glyphs.iter_mut().skip(7 + 5) {
        g.starts_word = false;
    }
    assert_eq!(d.only()[1], ["1,234", "5,678"]);
}

#[test]
fn a_currency_sign_set_apart_stays_with_its_figure() {
    let mut d = Draw::default();
    for (i, (n, v)) in [("Frame", "1,250"), ("Roof", "90"), ("Lifts", "12,000")].iter().enumerate() {
        let y = 50.0 + 14.0 * i as f64;
        d.text(50.0, y, 10.0, n).text(200.0, y, 10.0, "£").right(300.0, y, 10.0, v);
    }
    let t = find(0, &d.page).tables;
    assert_eq!(t[0].rows, rows(&[&["Frame", "£ 1,250"], &["Roof", "£ 90"], &["Lifts", "£ 12,000"]]));
    let sheet = &sheets(&joined(&t, true))[0];
    assert_eq!(sheet.rows[0].cells[1], xlsx::Cell::Number(1250.0, NumberFormat::pounds(0)));
}

#[test]
fn a_table_turned_on_its_side_reads_the_same() {
    let mut d = Draw::default();
    spaced_schedule(&mut d, 60.0);
    // Turned a quarter clockwise about the origin and moved back onto the page.
    let mut page = d.page.clone();
    for g in &mut page.glyphs {
        let [x0, y0, x1, y1] = g.rect;
        g.rect = [800.0 - y1, x0, 800.0 - y0, x1];
        g.direction = [0.0, 1.0];
    }
    let t = find(0, &page).tables;
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].rows, schedule_rows());
    // Its place is given on the page, not in the turned frame.
    let inside = |r: [f64; 4]| {
        page.glyphs.iter().all(|g| r[0] - 1.0 <= g.rect[0] && g.rect[2] <= r[2] + 1.0 && r[1] - 1.0 <= g.rect[1] && g.rect[3] <= r[3] + 1.0)
    };
    assert!(inside(t[0].rect), "{:?}", t[0].rect);
    assert_eq!(take(0, &page, t[0].rect).map(|t| t.rows), Some(schedule_rows()));
}

#[test]
fn prose_lists_and_letters_are_not_tables() {
    // Two columns of prose.
    let mut d = Draw::default();
    for i in 0..20 {
        let y = 50.0 + 12.0 * f64::from(i);
        d.text(50.0, y, 10.0, "the parties agree that the works shall be carried");
        d.text(320.0, y, 10.0, "out in line with the drawings and the programme as");
    }
    assert!(d.found().is_empty(), "{:#?}", d.found());
    // Numbered clauses.
    let mut d = Draw::default();
    for i in 0..12 {
        let y = 50.0 + 14.0 * f64::from(i);
        d.text(50.0, y, 10.0, &format!("{}.{}", 1 + i / 4, 1 + i % 4)).text(90.0, y, 10.0, "The tenant shall keep the premises in good repair");
    }
    assert!(d.found().is_empty(), "{:#?}", d.found());
    // A framed paragraph, and a page border.
    let mut d = Draw::default();
    d.grid(&[20.0, 575.0], &[20.0, 820.0]).grid(&[50.0, 400.0], &[90.0, 140.0]);
    d.text(55.0, 95.0, 10.0, "Please note that these particulars do not form part of").text(
        55.0,
        107.0,
        10.0,
        "any contract and must not be relied upon by anyone.",
    );
    assert!(d.found().is_empty(), "{:#?}", d.found());
}

#[test]
fn a_page_border_does_not_swallow_the_table_inside_it() {
    let mut d = Draw::default();
    d.grid(&[20.0, 575.0], &[20.0, 60.0, 820.0]).text(30.0, 30.0, 14.0, "Development appraisal");
    d.grid(&[50.0, 150.0, 220.0], &[100.0, 116.0, 132.0, 148.0]);
    for (i, r) in [["Item", "Cost"], ["Frame", "£5"], ["Roof", "£7"]].iter().enumerate() {
        let y = 102.0 + 16.0 * i as f64;
        d.text(55.0, y, 10.0, r[0]).right(215.0, y, 10.0, r[1]);
    }
    assert_eq!(d.only(), rows(&[&["Item", "Cost"], &["Frame", "£5"], &["Roof", "£7"]]));
}

#[test]
fn headings_and_totals_just_outside_the_lines_are_taken_in() {
    let mut d = Draw::default();
    d.text(50.0, 30.0, 14.0, "Cost plan");
    d.text(55.0, 86.0, 10.0, "Item").right(215.0, 86.0, 10.0, "Cost");
    d.grid(&[50.0, 150.0, 220.0], &[100.0, 116.0, 132.0]);
    for (i, r) in [["Frame", "£5"], ["Roof", "£7"], ["Total", "£12"]].iter().enumerate() {
        let y = 102.0 + 16.0 * i as f64;
        d.text(55.0, y, 10.0, r[0]).right(215.0, y, 10.0, r[1]);
    }
    assert_eq!(d.only(), rows(&[&["Item", "Cost"], &["Frame", "£5"], &["Roof", "£7"], &["Total", "£12"]]));
}

#[test]
fn a_marked_area_gives_what_is_in_it_and_nothing_else() {
    let mut d = Draw::default();
    d.text(50.0, 40.0, 10.0, "Above");
    spaced_schedule(&mut d, 90.0);
    d.text(50.0, 200.0, 10.0, "Below");
    let t = take(0, &d.page, [40.0, 80.0, 410.0, 155.0]).unwrap();
    assert_eq!(t.rows, schedule_rows());
    // The middle two columns alone.
    let t = take(0, &d.page, [180.0, 80.0, 335.0, 155.0]).unwrap();
    assert_eq!(t.rows, schedule_rows().iter().map(|r| r[1..3].to_vec()).collect::<Vec<_>>());
    // Even one line of text the finder would pass over.
    assert_eq!(take(0, &d.page, [40.0, 190.0, 410.0, 220.0]).unwrap().rows, rows(&[&["Below"]]));
    assert_eq!(take(0, &d.page, [500.0, 0.0, 600.0, 800.0]), None);
    assert_eq!(take(0, &d.page, [f64::NAN; 4]), None);
}

/// A small generator, so every run makes the same tables.
pub(super) struct Dice(pub(super) u64);

impl Dice {
    pub(super) fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }

    pub(super) fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len() as u64) as usize]
    }

    pub(super) fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll(1000) as f64 / 1000.0
    }
}

const NAMES: &[&str] = &["Smith", "Jones Ltd", "Vacant", "Retail Co", "Unit 4B", "Corner shop", "The Old Bank", "Car park", "Substation", "Flat 12"];
const LONG: &[&str] = &["Ground floor retail unit with stores", "Plant room and roof terrace access", "Lower ground office and loading bay"];

fn figure(d: &mut Dice) -> String {
    let n = d.roll(2_000_000);
    let grouped = |n: u64| {
        if n >= 1_000_000 {
            format!("{},{:03},{:03}", n / 1_000_000, n / 1000 % 1000, n % 1000)
        } else if n >= 1000 {
            format!("{},{:03}", n / 1000, n % 1000)
        } else {
            n.to_string()
        }
    };
    match d.roll(6) {
        0 => format!("£{}", grouped(n)),
        1 => format!("{}.{}%", n % 100, n % 10),
        2 => format!("({})", grouped(n)),
        3 => format!("-{}", grouped(n % 5000 + 1)),
        4 => format!("{:02}/{:02}/20{:02}", 1 + n % 28, 1 + n % 12, 10 + n % 40),
        _ => grouped(n),
    }
}

/// `s` broken into lines no wider than `room`.
fn wrap(s: &str, size: f64, room: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in s.split(' ') {
        match out.last_mut() {
            Some(l) if width(&format!("{l} {w}"), size) <= room => {
                l.push(' ');
                l.push_str(w);
            }
            _ => out.push(w.into()),
        }
    }
    out
}

/// One generated table: what was drawn and the cells it should come back as.
fn generated(d: &mut Dice) -> (Draw, Vec<Vec<String>>, [f64; 4], String) {
    let size = d.between(6.0, 12.0);
    let columns = 2 + d.roll(7) as usize;
    let body = 3 + d.roll(12) as usize;
    let style = d.pick(&["grid", "none", "across", "columns", "outer", "bars", "accounts"]);
    let wraps = d.roll(2) == 0;
    // Sub-headings in the first column, with nothing beside them.
    let headings = d.roll(3) == 0;
    let prose = d.roll(2) == 0;
    let spacing = d.between(1.3, 2.4);
    let pad = size * d.between(0.3, 1.0);
    // How each column after the first is set in its width.
    let aligned: Vec<u64> = (0..columns).map(|_| d.roll(4)).collect();
    let what = format!(
        "{style}, size {size:.1}, {columns} columns, {body} rows, wraps {wraps}, sub-headings {headings}, prose {prose}, spacing {spacing:.2}, pad {pad:.1}"
    );
    let mut cells = vec![(0..columns).map(|c| if c == 0 { "Tenant".into() } else { format!("Col {c}") }).collect::<Vec<String>>()];
    for n in 0..body {
        if headings && n % 4 == 0 {
            let mut row = vec![String::new(); columns];
            row[0] = ["Offices", "Industrial", "Residential", "Storage"][n / 4 % 4].into();
            cells.push(row);
        }
        let mut row = vec![if wraps && d.roll(4) == 0 { d.pick(LONG).to_string() } else { d.pick(NAMES).to_string() }];
        for _ in 1..columns {
            row.push(if d.roll(8) == 0 { String::new() } else { figure(d) });
        }
        // A row's figures decide where it starts, so it has at least one.
        if row[1..].iter().all(String::is_empty) {
            row[1] = figure(d);
        }
        cells.push(row);
    }
    let first_room = if wraps { width(LONG[0], size) * 0.6 } else { width(LONG[0], size) };
    let mut xs = vec![40.0, 40.0 + first_room + 2.0 * pad];
    for c in 1..columns {
        let w = cells.iter().map(|r| width(&r[c], size)).fold(0.0, f64::max);
        xs.push(xs[c] + w + 2.0 * pad);
    }
    let mut out = Draw::default();
    let mut ys = vec![100.0];
    for row in &cells {
        let lines = wrap(&row[0], size, first_room);
        let top = ys[ys.len() - 1] + (spacing - 1.1) * size / 2.0;
        for (i, l) in lines.iter().enumerate() {
            out.text(xs[0] + pad, top + 1.15 * size * i as f64, size, l);
        }
        for (c, t) in row.iter().enumerate().skip(1) {
            match aligned[c] {
                0 => out.text(xs[c] + pad, top, size, t),
                1 => out.centred((xs[c] + xs[c + 1]) / 2.0, top, size, t),
                _ => out.right(xs[c + 1] - pad, top, size, t),
            };
        }
        ys.push(ys[ys.len() - 1] + spacing * size + 1.15 * size * (lines.len() - 1) as f64);
    }
    let ends = [ys[0], ys[1], ys[ys.len() - 1]];
    let sides = [xs[0], xs[xs.len() - 1]];
    match style {
        "grid" => {
            out.grid(&xs, &ys);
        }
        "across" => {
            for y in &ys {
                out.line(sides[0], *y, sides[1], *y);
            }
        }
        "columns" => {
            out.grid(&xs, &ends);
        }
        "outer" => {
            out.grid(&sides, &ends);
        }
        "accounts" => {
            for y in ends {
                out.line(sides[0], y, sides[1], y);
            }
        }
        // Each cell a filled box, so every edge comes twice.
        "bars" => {
            for y in ys.windows(2) {
                for x in xs.windows(2) {
                    out.grid(&[x[0] + 0.4, x[1] - 0.4], &[y[0] + 0.4, y[1] - 0.4]);
                }
            }
        }
        _ => {}
    }
    if prose {
        let last = ys[ys.len() - 1];
        for (i, l) in [
            "The schedule in this section is a summary and the leases themselves",
            "should be read for the terms that apply to each of the lettings.",
        ]
        .iter()
        .enumerate()
        {
            let down = 1.2 * size * i as f64;
            out.text(40.0, 100.0 - 5.0 * size + down, size, l).text(40.0, last + 2.0 * size + down, size, l);
        }
    }
    (out, cells, [sides[0] - 2.0, ys[0] - 2.0, sides[1] + 2.0, ys[ys.len() - 1] + 2.0], what)
}

#[test]
fn a_date_close_after_the_longest_name_is_in_its_own_column() {
    let mut d = Draw::default();
    let rows = [
        ("Tenant", "Lease ends"),
        ("Smith", "24/06/2031"),
        ("Plant room and roof", "15/03/2040"),
        ("Vacant", "01/09/2029"),
        ("Car park", "20/12/2037"),
    ];
    let next = 50.0 + width("Plant room and roof", 10.0) + 6.0;
    for (i, (name, ends)) in rows.iter().enumerate() {
        let y = 50.0 + 15.0 * i as f64;
        d.text(50.0, y, 10.0, name).text(next, y, 10.0, ends);
    }
    let t = find(0, &d.page).tables;
    assert_eq!(t[0].rows, rows.map(|(a, b)| vec![a.to_string(), b.to_string()]));
}

#[test]
fn every_word_of_a_table_is_in_its_own_cell_once() {
    let mut dice = Dice(7);
    for n in 0..600 {
        let (d, cells, area, what) = generated(&mut dice);
        let all = sorted_words(cells.iter().flatten());
        // On its own, and with its area marked.
        let found = find(0, &d.page).tables;
        assert_eq!(found.len(), 1, "table {n}, {what}\n{found:#?}");
        for t in found.iter().chain(&take(0, &d.page, area)) {
            assert_eq!(sorted_words(t.rows.iter().flatten()), all, "words of table {n}, {what}");
            assert_eq!(t.rows, cells, "table {n}, {what}");
        }
    }
}

#[test]
fn whatever_is_marked_no_word_is_lost() {
    // Text and lines anywhere at all, turned text among it.
    let mut dice = Dice(99);
    for n in 0..300 {
        let mut d = Draw::default();
        for _ in 0..dice.roll(60) {
            let (x, y, size) = (dice.between(0.0, 500.0), dice.between(0.0, 700.0), dice.between(4.0, 30.0));
            let s = if dice.roll(2) == 0 { figure(&mut dice) } else { dice.pick(LONG).to_string() };
            d.text(x, y, size, &s);
            if dice.roll(6) == 0 {
                let k = d.page.glyphs.len().saturating_sub(s.len());
                for g in d.page.glyphs.iter_mut().skip(k) {
                    let [x0, y0, x1, y1] = g.rect;
                    g.rect = [y0, x0, y1, x1];
                    g.direction = [0.0, 1.0];
                }
            }
        }
        for _ in 0..dice.roll(40) {
            let (a, b, c) = (dice.between(0.0, 500.0), dice.between(0.0, 700.0), dice.between(5.0, 400.0));
            if dice.roll(2) == 0 {
                d.line(a, b, a + c, b)
            } else {
                d.line(a, b, a, b + c)
            };
        }
        let letters = |texts: &mut dyn Iterator<Item = &String>| {
            // A small digit beside a figure comes back as a raised or lowered one.
            let plain = |c: char| {
                let nth = "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉".chars().position(|m| m == c);
                nth.and_then(|n| char::from_digit(n as u32 % 10, 10)).unwrap_or(c)
            };
            let mut v: Vec<char> = texts.flat_map(|t| t.chars()).filter(|c| !c.is_whitespace()).map(plain).collect();
            v.sort_unstable();
            v
        };
        let all = letters(&mut d.drawn.iter());
        let marked = take(0, &d.page, [-9999.0, -9999.0, 9999.0, 9999.0]);
        assert_eq!(letters(&mut marked.iter().flat_map(|t| t.rows.iter().flatten())), all, "page {n}");
        for t in find(0, &d.page).tables {
            assert!(t.rows.iter().all(|r| r.len() == t.columns.len()));
        }
    }
}

#[test]
fn a_table_over_pages_is_joined_without_its_repeated_heading() {
    let page = |n: usize, heading: &str| {
        let mut d = Draw::default();
        d.text(50.0, 50.0, 10.0, heading).right(200.0, 50.0, 10.0, "Rent");
        for i in 0..4 {
            let y = 64.0 + 14.0 * f64::from(i);
            d.text(50.0, y, 10.0, &format!("Flat {}", n * 4 + i as usize)).right(200.0, y, 10.0, "£900");
        }
        let mut t = find(n, &d.page).tables;
        assert_eq!(t.len(), 1);
        t.remove(0)
    };
    let tables = [page(0, "Unit"), page(1, "Unit"), page(2, "Unit"), page(3, "Room"), page(5, "Room")];
    let j = joined(&tables, true);
    assert_eq!(j.iter().map(|j| (j.pages, j.rows.len(), j.repeated)).collect::<Vec<_>>(), [([0, 2], 13, 2), ([3, 3], 5, 0), ([5, 5], 5, 0)]);
    assert_eq!(j[0].rows.iter().filter(|r| r[0] == "Unit").count(), 1);
    assert_eq!(sheets(&j).iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Pages 1-3", "Page 4", "Page 6"]);
    assert_eq!(joined(&tables, false).len(), 5);
    // The next page has no heading at all.
    let mut bare = page(1, "Unit");
    bare.rows.remove(0);
    bare.headings = 0;
    let j = joined(&[page(0, "Unit"), bare], true);
    assert_eq!((j.len(), j[0].rows.len(), j[0].repeated), (1, 9, 0));
}

#[test]
fn a_sub_heading_under_the_headings_does_not_stop_pages_joining() {
    let page = |n: usize, sub: Option<&str>| {
        let mut d = Draw::default();
        let mut y = 50.0;
        d.text(50.0, y, 10.0, "Unit").right(200.0, y, 10.0, "Rent");
        for name in sub.into_iter().chain(["Shop", "Store", "Yard"]) {
            y += 20.0;
            d.text(50.0, y, 10.0, name);
            if Some(name) != sub {
                d.right(200.0, y, 10.0, "£900");
            }
        }
        let ys: Vec<f64> = (0..=((y - 50.0) / 20.0) as usize + 1).map(|i| 45.0 + 20.0 * i as f64).collect();
        d.grid(&[45.0, 120.0, 205.0], &ys);
        find(n, &d.page).tables
    };
    let j = joined(&[page(0, Some("Retail")), page(1, None)].concat(), true);
    assert_eq!((j.len(), j[0].headings, j[0].repeated), (1, 1, 1));
    assert_eq!(j[0].rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["Unit", "Retail", "Shop", "Store", "Yard", "Shop", "Store", "Yard"]);
}

#[test]
fn only_a_table_under_the_same_headings_is_joined() {
    let table = |page: usize, rows: &[[&str; 3]], headings: usize| Table {
        page,
        rect: [0.0, 0.0, 300.0, 100.0],
        columns: vec![[0.0, 90.0], [100.0, 190.0], [200.0, 290.0]],
        rows: rows.iter().map(|r| r.map(String::from).to_vec()).collect(),
        headings,
        ..Table::default()
    };
    let (group, rent, cost) = (["", "2024", "2025"], ["Unit", "Rent", "Area"], ["Unit", "Area", "Rent"]);
    let (title, data) = (["Schedule", "", ""], ["Shop", "1,200", "85"]);
    let first = table(0, &[group, rent, data], 2);
    let joins = |first: &Table, next: Table| {
        let j = joined(&[first.clone(), next], true);
        (j.len() == 1).then_some(j[0].repeated)
    };
    assert_eq!(joins(&first, table(1, &[group, rent, data], 2)), Some(2));
    assert_eq!(joins(&first, table(1, &[data, data], 0)), Some(0));
    // The columns mean something else under the second heading row.
    assert_eq!(joins(&first, table(1, &[group, cost, data], 2)), None);
    assert_eq!(joins(&first, table(1, &[title, cost, data], 2)), None);
    // A title the first page alone has.
    assert_eq!(joins(&table(0, &[title, rent, data], 2), table(1, &[rent, data], 1)), Some(1));
}

#[test]
fn two_tables_on_a_page_have_a_worksheet_each() {
    let mut d = Draw::default();
    spaced_schedule(&mut d, 50.0);
    spaced_schedule(&mut d, 250.0);
    let t = find(2, &d.page).tables;
    let sheets = sheets(&joined(&t, true));
    assert_eq!(sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Page 3 table 1", "Page 3 table 2"]);
    assert!(sheets[0].rows[0].bold && !sheets[0].rows[1].bold);
    assert_eq!(sheets[0].rows[1].cells[3], xlsx::Cell::Number(0.0525, NumberFormat::percent(2)));
    assert_eq!(sheets[0].rows[3].cells[3], xlsx::Cell::text("-"));
}

#[test]
fn a_page_built_to_be_slow_is_not() {
    let start = std::time::Instant::now();
    // Hatching: lines that all cross.
    let mut d = Draw::default();
    for i in 0..9_000 {
        let at = f64::from(i) * 4.0;
        d.line(0.0, at, 40_000.0, at).line(at, 0.0, at, 40_000.0);
    }
    d.text(10.0, 10.0, 10.0, "Hatch 1");
    find(0, &d.page);
    // Boxes in boxes, all round the same words.
    let mut d = Draw::default();
    for i in 0..1_500 {
        let (lo, hi) = (f64::from(i) * 4.0, 20_000.0 - f64::from(i) * 4.0);
        d.grid(&[lo, hi], &[lo, hi]);
    }
    for i in 0..15_000 {
        d.text(7_000.0 + 40.0 * f64::from(i % 100), 7_000.0 + 14.0 * f64::from(i / 100), 10.0, "42");
    }
    find(0, &d.page);
    // More lines than are looked at.
    let many = PageInput { lines: vec![[0.0, 0.0, 10.0, 0.0]; 2_500_000], ..PageInput::default() };
    assert!(find(0, &many).partly_read);
    // A staircase of words, each in a column of its own, and one line of thousands.
    let word = |x: f64, y: f64| Glyph { text: "7".into(), rect: [x, y, x + 5.0, y + 10.0], direction: [1.0, 0.0], starts_word: true };
    let stairs = (0..40_000).map(|i| word(f64::from(i % 900) * 20.0 + f64::from(i % 7), f64::from(i / 900) * 14.0));
    let row = (0..40_000).map(|i| word(f64::from(i) * 20.0, 5_000.0));
    let page = PageInput { glyphs: stairs.chain(row).collect(), lines: Vec::new() };
    find(0, &page);
    take(0, &page, [0.0, 0.0, 1e9, 1e9]);
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}
