//! Lines of a title block that are no title of a view: telephone numbers, revisions, dates, addresses, drawing numbers.

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const PHONES: [&str; 8] = ["t", "tel", "telephone", "phone", "p", "m", "mobile", "fax"];
const STREETS: [&str; 16] =
    ["street", "st", "road", "rd", "lane", "avenue", "ave", "close", "court", "drive", "square", "place", "way", "row", "terrace", "quay"];

/// Whether `text` is certainly none. A line that may be a title, such as "2 Access Road" or "D-01", is not.
pub(super) fn no_title(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    telephone(&words) || revision(&words) || date(&words) || address(&words) || matches!(words.as_slice(), [one] if drawing_number(one))
}

fn digits(text: &str) -> usize {
    text.chars().filter(char::is_ascii_digit).count()
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// "020 7946 0000", "Tel: +44 (0)20 7946 0000".
fn telephone(words: &[&str]) -> bool {
    let named = |w: &&str| PHONES.contains(&w.trim_end_matches([':', '.']).to_lowercase().as_str());
    let number = if words.first().is_some_and(named) { words.get(1..).unwrap_or_default() } else { words }.concat();
    number.starts_with(['0', '+', '(']) && (10..=14).contains(&digits(&number)) && number.chars().all(|c| c.is_ascii_digit() || "+()-.".contains(c))
}

/// "P01", "C02.01", and a row of a table of revisions that starts with one and its date.
fn revision(words: &[&str]) -> bool {
    let code = |w: &&str| {
        let mut parts = w.strip_prefix(['P', 'C', 'T']).unwrap_or_default().split('.');
        let two = |p: &str| p.len() == 2 && all_digits(p);
        parts.next().is_some_and(two) && parts.next().is_none_or(two) && parts.next().is_none()
    };
    match words {
        [one] => code(one),
        [one, when, ..] => code(one) && date(&[when]),
        [] => false,
    }
}

/// "14/03/2024", "14 March 2024", "Mar 24".
fn date(words: &[&str]) -> bool {
    let month = |w: &str| w.is_ascii() && w.chars().all(char::is_alphabetic) && MONTHS.contains(&w.to_lowercase().get(..3).unwrap_or_default());
    let year = |w: &str| all_digits(w) && matches!(w.len(), 2 | 4);
    let day = |w: &str| all_digits(w) && w.len() <= 2;
    match words {
        [one] => match one.split(['/', '.', '-']).collect::<Vec<_>>().as_slice() {
            [d, m, y] => day(d) && (day(m) || month(m)) && year(y) || y.len() <= 2 && d.len() == 4 && all_digits(d) && day(m) && day(y),
            _ => false,
        },
        [m, y] => month(m) && year(y),
        [d, m, y] => day(d) && month(m) && year(y),
        _ => false,
    }
}

/// A line with a postcode at its end, or a number and a street with more after a comma: "1 High Street, London".
fn address(words: &[&str]) -> bool {
    let postcode = |out: &str, back: &str| {
        let letters = out.chars().take_while(char::is_ascii_uppercase).count();
        let area = out.chars().skip(letters).collect::<String>();
        let ends = area.len() <= 2 && area.chars().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
        let inward: Vec<char> = back.chars().collect();
        matches!(letters, 1 | 2)
            && ends
            && area.starts_with(|c: char| c.is_ascii_digit())
            && matches!(inward.as_slice(), [n, a, b] if n.is_ascii_digit() && a.is_ascii_uppercase() && b.is_ascii_uppercase())
    };
    if let [_, .., out, back] = words
        && postcode(out, back)
    {
        return true;
    }
    let number = |w: &&str| w.starts_with(|c: char| c.is_ascii_digit()) && digits(w) <= 6;
    let street = |w: &&str| w.strip_suffix(',').is_some_and(|w| STREETS.contains(&w.to_lowercase().as_str()));
    let Some(end) = words.iter().position(street) else { return false };
    end.saturating_add(1) < words.len() && words.get(end.saturating_sub(4)..end).is_some_and(|before| before.iter().any(number))
}

/// "2041-AHR-ZZ-00-DR-A-1100" and "A-1102", but not "D-01", which can be a detail.
fn drawing_number(word: &str) -> bool {
    let parts: Vec<&str> = word.split(['-', '_', '/']).collect();
    let plain = parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric()));
    let sheet = matches!(parts.as_slice(), [letters, number] if letters.len() <= 3 && letters.chars().all(|c| c.is_ascii_uppercase()) && number.len() == 4 && all_digits(number));
    plain && (sheet || parts.len() >= 4 && digits(word) >= 4)
}
