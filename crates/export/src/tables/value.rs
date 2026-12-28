//! Reading a table cell's text as a number, the way UK schedules write them.
//!
//! A cell becomes a number only when showing that number gives the same text back. Anything else
//! (dates, codes, phone numbers, ranges, notes) is left as text.

use crate::xlsx::{Cell, NumberFormat, Unit};

/// Excel keeps 15 significant digits; a longer number would come back changed.
const MAX_DIGITS: usize = 15;
/// A run of digits longer than this, with nothing to say it is an amount, is a reference (a
/// property reference number, a barcode).
const MAX_BARE_DIGITS: usize = 11;

/// A number read from a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Number {
    pub value: f64,
    pub format: NumberFormat,
    /// It may be something else on its own (`(2)` is a note or minus two): the rest of the
    /// column decides.
    pub unsure: bool,
}

/// `text` as a number, or `None` when it is not clearly one.
pub(crate) fn number(text: &str) -> Option<Number> {
    let mut s: String = text.trim().chars().map(|c| if c == '\u{a0}' || c == '\u{202f}' { ' ' } else { c }).collect();
    let mut unit = Unit::Plain;
    let (mut minus, mut brackets) = (false, false);
    // Percent sign last, inside or outside brackets.
    if let Some(rest) = s.strip_suffix('%') {
        unit = Unit::Percent;
        s = rest.trim_end().to_string();
    }
    // The signs before the digits, each at most once: a currency sign, a minus, a bracket.
    loop {
        let mut chars = s.chars();
        let first = chars.next()?;
        match first {
            '£' | '€' | '$' if unit == Unit::Plain => {
                unit = match first {
                    '£' => Unit::Pounds,
                    '€' => Unit::Euros,
                    _ => Unit::Dollars,
                };
                s = chars.as_str().trim_start().to_string();
            }
            '-' | '\u{2212}' if !minus && !brackets => {
                minus = true;
                s = chars.as_str().to_string();
            }
            '(' if !minus && !brackets => {
                brackets = true;
                s = chars.as_str().trim().strip_suffix(')')?.trim_end().to_string();
                if let Some(rest) = s.strip_suffix('%') {
                    if unit != Unit::Plain {
                        return None;
                    }
                    unit = Unit::Percent;
                    s = rest.trim_end().to_string();
                }
            }
            _ => break,
        }
    }
    let (whole, fraction) = match s.split_once('.') {
        Some((w, f)) if !f.is_empty() => (w, f),
        Some(_) => return None,
        None => (s.as_str(), ""),
    };
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut groups = whole.split(',');
    let first = groups.next()?;
    let mut digits = first.to_string();
    let mut thousands = false;
    for g in groups {
        if g.len() != 3 || !(1..=3).contains(&first.len()) {
            return None;
        }
        thousands = true;
        digits.push_str(g);
    }
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // `007` and `01` are codes; `0` and `0.5` are numbers.
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let bare = !thousands && fraction.is_empty() && unit == Unit::Plain;
    if digits.len() + fraction.len() > MAX_DIGITS || (bare && digits.len() > MAX_BARE_DIGITS) {
        return None;
    }
    // The exponent moves the point in the text, so 7.1% is exactly the number 0.071 reads as.
    let shift = if unit == Unit::Percent { "e-2" } else { "" };
    let value: f64 = format!("{digits}.{fraction}0{shift}").parse().ok()?;
    let negative = minus || brackets;
    // Excel has no minus zero: `-0` and `(0)` would come back as `0`.
    if !value.is_finite() || (negative && value == 0.0) {
        return None;
    }
    let format = NumberFormat { unit, thousands, decimals: u8::try_from(fraction.len()).ok()?, brackets };
    // A large amount written without commas keeps being shown without them.
    Some(Number { value: if negative { -value } else { value }, format, unsure: brackets && bare })
}

/// The raised and lowered digits, nought to nine.
const RAISED: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
const LOWERED: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];

/// `digits` as raised (or lowered) ones; `None` when it has anything else in it.
pub(super) fn set_off(digits: &str, raised: bool) -> Option<String> {
    let list = if raised { &RAISED } else { &LOWERED };
    digits.chars().map(|c| list.get(c.to_digit(10)? as usize).copied()).collect()
}

/// `text` without the raised or lowered digits at its ends.
fn without_marks(text: &str) -> &str {
    text.trim().trim_matches(|c| RAISED.contains(&c) || LOWERED.contains(&c)).trim()
}

/// Whether `text` is a figure with a mark on it (`125¹`), which is not the number alone.
pub(crate) fn is_marked(text: &str) -> bool {
    let bare = without_marks(text);
    bare.len() < text.trim().len() && number(bare).is_some()
}

/// Whether `text` is one amount and a word or two, a column's text run into it or its unit.
pub(crate) fn is_worded(text: &str) -> bool {
    const WORDS: usize = 4;
    let words: Vec<&str> = text.split_whitespace().filter(|t| !is_sign(t)).collect();
    let figures = words.iter().filter(|t| is_figure(t)).count();
    let amounts = words.iter().filter(|t| is_amount(t) && !is_date(t)).count();
    (2..=WORDS).contains(&words.len()) && figures == 1 && amounts == 1
}

/// Whether `text` is nothing but two or more figures, has two amounts side by side among its
/// words, or has figures run together: the sign of columns or rows that were not told apart.
pub(crate) fn is_crowded(text: &str) -> bool {
    let (mut figures, mut others) = (0usize, false);
    let amounts: Vec<bool> = text.split_whitespace().filter(|t| !is_sign(t)).map(|t| is_amount(t) && !is_date(t)).collect();
    if amounts.windows(2).any(|w| w == [true, true]) {
        return true;
    }
    for t in text.split_whitespace().filter(|t| !is_sign(t)) {
        let run_together = || {
            t.contains(',') && t.bytes().filter(u8::is_ascii_digit).count() > 4 && t.chars().all(|c| c.is_ascii_digit() || ",.£€$()%-".contains(c))
        };
        if is_figure(t) {
            figures += 1;
        } else if run_together() {
            figures += 2;
        } else {
            others = true;
        }
    }
    figures > 1 && !others
}

/// A currency sign or bracket that belongs to the figure after it.
pub(super) fn is_sign(text: &str) -> bool {
    matches!(text, "£" | "€" | "$" | "£(" | "(£" | "-£" | "£-" | "(")
}

/// A figure that says by itself it is a whole amount or date, not one part of a longer text
/// (`1` in `1 March`, `250` in `1 250 000`).
pub(super) fn is_amount(text: &str) -> bool {
    is_figure(text) && text.contains(|c: char| ",.%£€$(/".contains(c)) && text.contains(|c: char| c.is_ascii_digit())
}

/// A date in figures (`01/02/2024`, `1.2.24`, `2024-02-01`), for telling a row of data from a
/// heading. It stays text.
pub(super) fn is_date(text: &str) -> bool {
    let t = text.trim();
    ['/', '.', '-'].into_iter().any(|sep| {
        let parts: Vec<&str> = t.split(sep).collect();
        parts.len() == 3 && parts.iter().all(|p| matches!(p.len(), 1 | 2 | 4) && p.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// What a cell's text says as a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dated {
    /// Not a date.
    No,
    /// It reads as one, but which day it is can't be told for sure: a year of two figures, no
    /// day or no year, a day the month doesn't have.
    Unclear,
    /// The number Excel keeps for it.
    Day(f64),
}

/// `text` as a UK date, day before month: `25/12/2026`, `25.12.2026`, `25 December 2026`,
/// `25th Dec 2026`. `2026-12-25` is read too, as it can mean nothing else.
pub(crate) fn dated(text: &str) -> Dated {
    let t = text.trim();
    let whole = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u32>().ok()).flatten();
    let day = |y: Option<u32>, m: Option<u32>, d: Option<u32>| {
        let date = y.zip(m).zip(d).and_then(|((y, m), d)| chrono::NaiveDate::from_ymd_opt(i32::try_from(y).ok()?, m, d));
        date.and_then(crate::xlsx::day).map_or(Dated::Unclear, Dated::Day)
    };
    if is_date(t) {
        let parts: Vec<&str> = t.split(['/', '.', '-']).collect();
        return match parts.as_slice() {
            [d, m, y] if y.len() == 4 && d.len() <= 2 && m.len() <= 2 => day(whole(y), whole(m), whole(d)),
            [y, m, d] if y.len() == 4 && m.len() == 2 && d.len() == 2 && t.contains('-') => day(whole(y), whole(m), whole(d)),
            _ => Dated::Unclear,
        };
    }
    let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || matches!(c, '-' | ',' | '/')).filter(|w| !w.is_empty()).collect();
    let month = |w: &str| {
        const MONTHS: [&str; 12] =
            ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
        let w = w.trim_end_matches('.').to_lowercase();
        let k = MONTHS.iter().position(|m| *m == w || (m.get(..3) == Some(w.as_str())) || w == "sept" && *m == "september")?;
        u32::try_from(k + 1).ok()
    };
    let ordinal = |w: &str| {
        let low = w.to_lowercase();
        whole(["st", "nd", "rd", "th"].iter().find_map(|e| low.strip_suffix(e)).unwrap_or(&low)).filter(|_| w.len() <= 4)
    };
    match words.as_slice() {
        [d, m, y] if month(m).is_some() && ordinal(d).is_some() && whole(y).is_some() => {
            if y.len() == 4 {
                day(whole(y), month(m), ordinal(d))
            } else {
                Dated::Unclear
            }
        }
        [a, b] if (month(a).is_some() && whole(b).is_some()) || (month(b).is_some() && ordinal(a).is_some()) => Dated::Unclear,
        // Two or more dates, one under the other.
        several if several.len() > 1 && t.split_whitespace().all(is_date) => Dated::Unclear,
        _ => Dated::No,
    }
}

/// Whether `text` is one whole figure, as opposed to words: a number, a date, or the dash that
/// stands for nothing.
pub(crate) fn is_figure(text: &str) -> bool {
    let bare = without_marks(text);
    number(bare).is_some() || is_date(bare) || matches!(bare, "-" | "–" | "—" | "£ -" | "£-")
}

/// Four digits that read as a year, which a heading can hold.
pub(crate) fn is_year(text: &str) -> bool {
    let t = text.trim();
    t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()) && (t.starts_with("19") || t.starts_with("20"))
}

/// A whole number with leading zeros, which only a code has.
fn is_padded_code(text: &str) -> bool {
    let t = text.trim();
    t.len() > 1 && t.starts_with('0') && t.bytes().all(|b| b.is_ascii_digit())
}

/// A heading of item numbers.
fn numbers_items(heading: &str) -> bool {
    let last = heading.split(|c: char| !c.is_alphanumeric()).rfind(|w| !w.is_empty()).map(str::to_lowercase);
    last.is_some_and(|w| matches!(w.as_str(), "item" | "ref" | "reference" | "no" | "nos" | "number" | "clause" | "section" | "para" | "paragraph"))
}

/// Whether `texts` under `heading` are item numbers of one list: `1.1`, `1.2` ... `1.10`, where
/// `1.10` is not `1.1`. They go up as item numbers do, all the way down, and the heading says
/// so, or they go from `.9` or another single digit to `.10` where numbers would go down, or
/// from `.01` to `.10` by ones, or some have three parts (`1.1.2`). Rents and rates that go up
/// (`1.05`, `1.10`) are numbers.
fn is_item_list(heading: &str, texts: &[&str]) -> bool {
    let mut last: Vec<&str> = Vec::new();
    let (mut tens, mut parts, mut deep, mut ones) = (false, 0usize, false, 0usize);
    let value = |p: &str| p.parse::<u32>().unwrap_or(0);
    for t in texts.iter().map(|t| t.trim()).filter(|t| t.starts_with(|c: char| c.is_ascii_digit())) {
        let item: Vec<&str> = t.split('.').collect();
        if item.iter().any(|p| p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit())) {
            return false;
        }
        if item.iter().map(|p| value(p)).le(last.iter().map(|p| value(p))) {
            return false;
        }
        let end = item.last().copied().unwrap_or_default();
        if let (Some((before, first)), Some((_, own))) = (last.split_last(), item.split_last())
            && first == own
        {
            tens |= item.len() > 1 && end == "10" && before.len() == 1;
            ones = if before.len() == 2 && end.len() == 2 && value(end) == value(before) + 1 { ones + 1 } else { 0 };
        }
        if item.len() == 2 && end == "01" {
            ones = 1;
        }
        tens |= end == "10" && ones == 10;
        parts += usize::from(item.len() > 1);
        deep |= item.len() > 2;
        last = item;
    }
    parts > 2 && (tens || deep || numbers_items(heading))
}

/// One column's cells, from its texts below `heading`: numbers where they are clearly numbers.
/// The column settles what a cell alone does not: whole numbers beside codes such as `007` are
/// codes too, and `(2)` is minus two only among other numbers.
pub(crate) fn column(heading: &str, texts: &[&str]) -> Vec<Cell> {
    let read: Vec<Option<Number>> = texts.iter().map(|t| number(t)).collect();
    let codes = texts.iter().any(|t| is_padded_code(t));
    let items = is_item_list(heading, texts);
    let sure = read.iter().flatten().filter(|n| !n.unsure).count();
    let words = texts.iter().zip(&read).filter(|(t, n)| n.is_none() && !t.trim().is_empty() && !is_figure(t)).count();
    texts
        .iter()
        .zip(read)
        .map(|(t, n)| match n {
            _ if t.is_empty() => Cell::Empty,
            Some(n) if n.unsure && !(sure > 0 && sure >= words) => Cell::text(*t),
            Some(n) if codes && n.format == NumberFormat::plain() => Cell::text(*t),
            Some(n) if items && n.format.unit == Unit::Plain => Cell::text(*t),
            Some(n) => Cell::Number(n.value, n.format),
            None => Cell::text(*t),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value of a number that is clearly one.
    fn value(t: &str) -> Option<f64> {
        number(t).filter(|n| !n.unsure).map(|n| n.value)
    }

    #[test]
    fn amounts_percentages_and_negatives_are_numbers() {
        for (t, v) in [
            ("£1,250,000", 1_250_000.0),
            ("12.5%", 0.125),
            ("7.1%", 0.071),
            ("(3,400)", -3400.0),
            ("-20", -20.0),
            ("\u{2212}20.50", -20.5),
            ("0", 0.0),
            ("0.5", 0.5),
            ("1250", 1250.0),
            ("£ 1,250.75", 1250.75),
            ("-£5", -5.0),
            ("£-5", -5.0),
            ("(£5)", -5.0),
            ("£(5.00)", -5.0),
            ("(2.5%)", -0.025),
            ("(2.5)%", -0.025),
            ("€99", 99.0),
            ("$1,000", 1000.0),
            ("999,999,999,999.99", 999_999_999_999.99),
        ] {
            assert_eq!(value(t), Some(v), "{t}");
        }
    }

    #[test]
    fn anything_unclear_stays_text() {
        for t in [
            "",
            " ",
            "007",
            "01",
            "00.5",
            "020 7946 0000",
            "02079460000",
            "+44 20 7946 0000",
            "+5",
            "01/02/2024",
            "1.2.24",
            "2024-02-01",
            "12 Mar 2024",
            "1,25",
            "12,3456",
            "1234,567",
            ",500",
            "1.250,00",
            "1,000.",
            "5.",
            ".5.",
            "1 250",
            "12-14",
            "–20",
            "20-",
            "3,400)",
            "(3,400",
            "((5))",
            "--5",
            "-(5)",
            "£",
            "%",
            "-",
            "()",
            "£5%",
            "££5",
            "£1.5m",
            "250k",
            "5 sq ft",
            "1e5",
            "0x10",
            "NaN",
            "inf",
            "-0",
            "(0)",
            "£1,250*",
            "=1+1",
            "SW1A 1AA",
            "Unit 4",
            "123456789012",
            "1234567890123456.0",
            "٣٤",
            "½",
            "1.2.3",
            "10:30",
            "TBC",
        ] {
            assert_eq!(number(t), None, "{t:?}");
        }
    }

    #[test]
    fn a_number_shows_as_it_was_written() {
        // What Excel would show, from the parts of the format it is given.
        let shown = |t: &str| {
            let n = number(t).unwrap();
            let v = if n.format.unit == Unit::Percent { n.value * 100.0 } else { n.value };
            let s = format!("{:.*}", usize::from(n.format.decimals), v.abs());
            let (whole, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
            let mut out = String::new();
            for (i, c) in whole.chars().enumerate() {
                if n.format.thousands && i > 0 && (whole.len() - i) % 3 == 0 {
                    out.push(',');
                }
                out.push(c);
            }
            out + rest
        };
        let digits = |t: &str| t.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect::<String>();
        for t in ["£1,250,000", "1250", "12.50%", "(3,400.10)", "-0.005", "29.0%", "0.1%", "100,000", "1.10", "33.333%", "£87,654,321.09"] {
            assert_eq!(shown(t), digits(t), "{t}");
        }
    }

    #[test]
    fn uk_dates_are_read_day_first_and_doubtful_ones_are_not() {
        // 1 February 2027 and 25 December 2026, as Excel counts days.
        let (february, christmas) = (46_419.0, 46_381.0);
        for t in ["01/02/2027", "1.2.2027", "1-2-2027", "2027-02-01", "1 February 2027", "1st Feb 2027", "1-Feb-2027", " 1 FEBRUARY 2027 "] {
            assert_eq!(dated(t), Dated::Day(february), "{t}");
        }
        assert_eq!(dated("25th December 2026"), Dated::Day(christmas));
        for t in ["12/31/2026", "31/02/2026", "1.3.27", "25 Dec 26", "Dec 2030", "Mar-27", "1 March", "25/12/1066", "25/12/2026 25/12/2028"] {
            assert_eq!(dated(t), Dated::Unclear, "{t}");
        }
        for t in ["", "1.1", "12/3", "10 years from 25/12/2016", "Q1 2027", "Rolling", "May", "Mayfair 12", "020 7946 0000", "1,250", "March House"] {
            assert_eq!(dated(t), Dated::No, "{t}");
        }
    }

    #[test]
    fn the_column_settles_what_a_cell_alone_does_not() {
        let numbers = |texts: &[&str]| column("", texts).iter().map(|c| matches!(c, Cell::Number(..))).collect::<Vec<_>>();
        assert_eq!(numbers(&["007", "012", "100"]), [false; 3], "100 is a code beside 007");
        assert_eq!(numbers(&["0", "12", "100"]), [true; 3]);
        assert_eq!(numbers(&["1,200", "(20)", "-"]), [true, true, false]);
        assert_eq!(numbers(&["(1)", "(2)", "See note"]), [false; 3], "note numbers");
        assert_eq!(numbers(&["", "Vacant", "£5"]), [false, false, true]);
        assert_eq!(column("", &["", "x"]), [Cell::Empty, Cell::text("x")]);
    }
}
