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
        let Some(first) = chars.next() else { return None };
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

/// A date in figures (`01/02/2024`, `1.2.24`, `2024-02-01`), for telling a row of data from a
/// heading. It stays text.
fn is_date(text: &str) -> bool {
    let t = text.trim();
    ['/', '.', '-'].into_iter().any(|sep| {
        let parts: Vec<&str> = t.split(sep).collect();
        parts.len() == 3 && parts.iter().all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Whether `text` is one whole figure, as opposed to words: a number, a date, or the dash that
/// stands for nothing.
pub(crate) fn is_figure(text: &str) -> bool {
    number(text).is_some() || is_date(text) || matches!(text.trim(), "-" | "–" | "—" | "£ -" | "£-")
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

/// One column's cells, from its texts below the heading: numbers where they are clearly numbers.
/// The column settles what a cell alone does not: whole numbers beside codes such as `007` are
/// codes too, and `(2)` is minus two only among other numbers.
pub(crate) fn column(texts: &[&str]) -> Vec<Cell> {
    let read: Vec<Option<Number>> = texts.iter().map(|t| number(t)).collect();
    let codes = texts.iter().any(|t| is_padded_code(t));
    let sure = read.iter().flatten().filter(|n| !n.unsure).count();
    let words = texts.iter().zip(&read).filter(|(t, n)| n.is_none() && !t.trim().is_empty() && !is_figure(t)).count();
    texts
        .iter()
        .zip(read)
        .map(|(t, n)| match n {
            _ if t.is_empty() => Cell::Empty,
            Some(n) if n.unsure && !(sure > 0 && sure >= words) => Cell::text(*t),
            Some(n) if codes && n.format == NumberFormat::plain() => Cell::text(*t),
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
    fn the_column_settles_what_a_cell_alone_does_not() {
        let numbers = |texts: &[&str]| column(texts).iter().map(|c| matches!(c, Cell::Number(..))).collect::<Vec<_>>();
        assert_eq!(numbers(&["007", "012", "100"]), [false; 3], "100 is a code beside 007");
        assert_eq!(numbers(&["0", "12", "100"]), [true; 3]);
        assert_eq!(numbers(&["1,200", "(20)", "-"]), [true, true, false]);
        assert_eq!(numbers(&["(1)", "(2)", "See note"]), [false; 3], "note numbers");
        assert_eq!(numbers(&["", "Vacant", "£5"]), [false, false, true]);
        assert_eq!(column(&["", "x"]), [Cell::Empty, Cell::text("x")]);
    }
}
