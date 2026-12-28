//! Drawing scales as people type them: "1:200", "1:1,250", "1/2.5".

/// The N of 1:N the Measure panel accepts. The lower bound keeps the real distance (N / 1000 m) within the minimum of
/// its field.
pub(super) const RATIO_RANGE: std::ops::RangeInclusive<f64> = 1e-3..=1e9;

/// "1:200", "1/200", "1 : 200" or a bare "200", as the N of 1:N. `None` for anything else, for zero, negative or absurd
/// values.
///
/// A comma or a space before each three digits marks thousands ("1:1,250", "1:1 250"); any other comma is the decimal
/// mark ("1:2,5"), and what it could be neither of is refused ("1:1,2500"). So is a bare "1 250": it can as well be
/// 1:250 with its colon missing.
pub(crate) fn parse_ratio(text: &str) -> Option<f64> {
    let n = match text.split_once([':', '/']) {
        Some((one, n)) => number(n)? / number(one)?,
        None if text.trim().contains(char::is_whitespace) => return None,
        None => number(text)?,
    };
    RATIO_RANGE.contains(&n).then_some(n)
}

/// One side of a ratio.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Some(whole) = thousands(text) {
        return whole.parse().ok();
    }
    match text.split_once(',') {
        Some((whole, fraction)) => decimal(whole, fraction),
        None => text.parse().ok(),
    }
}

/// The number written `whole`,`fraction`: only where the comma can't have been meant for thousands, as three digits after
/// anything but a nought would be, and longer runs of digits are more likely a slip.
fn decimal(whole: &str, fraction: &str) -> Option<f64> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let fits = match fraction.len() {
        3 => whole == "0",
        n => n < 3,
    };
    if digits(whole) && digits(fraction) && fits { format!("{whole}.{fraction}").parse().ok() } else { None }
}

/// `text` without its thousands marks, when it has some: all the same, a comma or a space, before three digits each.
fn thousands(text: &str) -> Option<String> {
    let (whole, fraction) = text.split_once('.').map_or((text, None), |(whole, fraction)| (whole, Some(fraction)));
    let mark = whole.chars().find(|c| *c == ',' || c.is_whitespace())?;
    let digits = |group: &str| group.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(mark);
    let first = groups.next().filter(|g| (1..=3).contains(&g.len()) && digits(g) && !g.starts_with('0'))?;
    let mut out = first.to_owned();
    for group in groups {
        out.push_str(Some(group).filter(|g| g.len() == 3 && digits(g))?);
    }
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(Some(fraction).filter(|f| digits(f))?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::parse_ratio;

    #[test]
    fn a_mark_before_three_digits_is_for_thousands_and_any_other_comma_is_the_decimal_mark() {
        for (typed, n) in [
            ("1:1,250", 1250.0),
            ("1:2,500", 2500.0),
            ("1/12,500", 12500.0),
            ("1,250", 1250.0),
            ("1:1,250,000", 1_250_000.0),
            ("1:1,250.5", 1250.5),
            ("1:1 250", 1250.0),
            ("1 : 1\u{a0}250", 1250.0),
            ("1:1\u{2009}250", 1250.0),
            ("1:1\u{202f}250\u{202f}000", 1_250_000.0),
            ("1:2,5", 2.5),
            ("1:62,5", 62.5),
            ("1:0,125", 0.125),
            ("2,5:1", 0.4),
        ] {
            assert_eq!(parse_ratio(typed), Some(n), "{typed:?}");
        }
        for bad in [
            "1 250",
            "1 100",
            "1:1 25",
            "1:1  250",
            "1:1,250 000",
            "1:1,25,000",
            "1:1,250,00",
            "1:,250",
            "1:1250,000,5",
            "1:1 250 5",
            "1:1,2500",
            "1:0,1250",
            "1:12,50,000",
            "1:1250,000",
            "1:012,500",
            "1:1,",
            "1:-1,25",
        ] {
            assert_eq!(parse_ratio(bad), None, "{bad:?}");
        }
    }
}
