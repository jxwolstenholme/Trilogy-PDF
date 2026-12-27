//! The words of a sheet as the parts of a stated scale: ratios, paper sizes, the word "Scale", and words that say
//! there is no one scale. What only looks like a ratio (a mix 1:2:4, a date, a time, feet and inches) is [`Tok::Bad`],
//! never a shorter ratio inside it.

/// Most words looked past for the paper size that "@" announces.
const SIZE_REACH: usize = 6;
/// The largest N read.
const MAX_RATIO: f64 = 100_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tok {
    /// 1:N; `slash` when written 1/N, which is also how fractions, dates and "sheet 1 of 20" are.
    Ratio {
        n: f64,
        slash: bool,
    },
    /// A paper size, 1 for A1.
    Size(u8),
    /// The word "Scale".
    Scale,
    /// What may stand between a scale and its size: "@", brackets, "sheet".
    Filler,
    /// A filler that a paper size has to follow: "@", "at".
    At,
    /// A filler that names a paper size: "size".
    SizeWord,
    /// "NTS", "Not to scale".
    NotToScale,
    /// "As shown", "varies".
    Varies,
    /// "Unless noted otherwise": the scale before it, but not everywhere.
    Unless,
    /// "Half size", said of the paper size after it.
    Half,
    /// What belongs to the next cell, close to this one: a date, a sheet's number, a status code.
    Apart,
    /// A ratio or a size that can't be read for certain.
    Bad,
    Word,
}

/// A token and the characters it takes, from and to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Token {
    pub tok: Tok,
    pub from: usize,
    pub to: usize,
}

/// Whether a usual drawing scale has this N: 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, 7.5 or 8 times a power of ten. Any
/// other is more likely misread or something else.
pub(super) fn usual(n: f64) -> bool {
    let mut lead = n;
    while lead >= 9.999 {
        lead /= 10.0;
    }
    [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 7.5, 8.0].iter().any(|m| (lead - m).abs() < 1e-6)
}

fn is_colon(c: char) -> bool {
    matches!(c, ':' | '\u{ff1a}' | '\u{2236}' | '\u{fe55}' | '\u{a789}')
}

fn is_slash(c: char) -> bool {
    matches!(c, '/' | '\u{2044}' | '\u{2215}' | '\u{ff0f}')
}

/// The first position from `at` on that is not white space.
fn skip(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(|c| c.is_whitespace()) {
        at = at.saturating_add(1);
    }
    at
}

/// The end of the digits from `at` on.
fn digits(chars: &[char], mut at: usize) -> usize {
    while chars.get(at).is_some_and(char::is_ascii_digit) {
        at = at.saturating_add(1);
    }
    at
}

/// Whether three digits and no more stand at `at`: a group of thousands.
fn group(chars: &[char], at: usize) -> bool {
    digits(chars, at) == at.saturating_add(3)
}

/// The denominator at `at`: its value, or `None` when it is not a plain number, and where it ends.
fn denominator(chars: &[char], at: usize) -> (Option<f64>, usize) {
    let mut end = digits(chars, at);
    let mut text: String = chars.get(at..end).unwrap_or_default().iter().collect();
    let mut sound = !text.is_empty() && text.len() <= 6 && !text.starts_with('0');
    // Thousands: "1,250" or "1 250".
    while sound && text.len() <= 3 && chars.get(end).is_some_and(|c| matches!(c, ',' | ' ' | '\u{a0}')) && group(chars, end.saturating_add(1)) {
        let next = end.saturating_add(4);
        text.extend(chars.get(end.saturating_add(1)..next).unwrap_or_default());
        end = next;
    }
    if let Some('.' | ',') = chars.get(end)
        && digits(chars, end.saturating_add(1)) > end.saturating_add(1)
    {
        let next = digits(chars, end.saturating_add(1));
        // "2,5" and "1.250" mean one thing in one country and another in the next.
        sound &= chars.get(end) == Some(&'.') && next.saturating_sub(end) <= 3;
        text.push('.');
        text.extend(chars.get(end.saturating_add(1)..next).unwrap_or_default());
        end = next;
    }
    let n = text.parse::<f64>().ok().filter(|n| sound && (1.0..=MAX_RATIO).contains(n));
    (n, end)
}

/// The end of the date at `at`: "14/03/2024", "14.03.24", "2024-03-14", "03/24".
fn date(chars: &[char], at: usize) -> Option<usize> {
    let mut parts: Vec<usize> = Vec::new();
    let mut mark = None;
    let mut end = at;
    loop {
        let next = digits(chars, end);
        parts.push(next.saturating_sub(end));
        end = next;
        let Some(&c) = chars.get(end).filter(|c| parts.len() < 3 && mark.is_none_or(|m| m == **c) && (is_slash(**c) || matches!(c, '-' | '.')))
        else {
            break;
        };
        if !chars.get(end.saturating_add(1)).is_some_and(char::is_ascii_digit) {
            break;
        }
        mark = Some(c);
        end = end.saturating_add(1);
    }
    let whole = chars.get(end).is_none_or(|c| !c.is_alphanumeric() && !is_colon(*c) && !matches!(c, '"' | '%'));
    let month_and_year = mark.is_some_and(is_slash) && matches!(parts.as_slice(), [2, 2] | [1 | 2, 4]);
    (whole && (month_and_year || matches!(parts.as_slice(), [1 | 2, 1 | 2, 2 | 4] | [4, 2, 2]))).then_some(end)
}

/// The end of a number out of another at `at`, such as a sheet's: "1/20".
fn one_of(chars: &[char], at: usize) -> Option<usize> {
    let mark = digits(chars, at);
    let from = mark.saturating_add(1);
    let end = digits(chars, from);
    let ends = chars.get(end).is_none_or(|c| c.is_whitespace());
    (mark > at && chars.get(mark).is_some_and(|c| is_slash(*c)) && end > from && ends).then_some(end)
}

/// Whether what follows a ratio at `end` shows it to be part of something longer.
fn runs_on(chars: &[char], end: usize) -> bool {
    let at = skip(chars, end);
    let Some(&c) = chars.get(at) else { return false };
    // The next cell's.
    if at > end && (date(chars, at).is_some() || one_of(chars, at).is_some()) {
        return false;
    }
    if is_colon(c) || matches!(c, '%' | '=' | '"' | '\'' | '\u{2032}' | '\u{2033}' | '\u{2019}' | '\u{201d}') || c.is_ascii_digit() {
        return true;
    }
    if is_slash(c) {
        // "1:50/1:100" is two scales; "1/12/2024" and "1:2/3" are neither.
        let one = skip(chars, at.saturating_add(1));
        let sep = skip(chars, one.saturating_add(1));
        return chars.get(one).is_some_and(char::is_ascii_digit) && !(chars.get(one) == Some(&'1') && chars.get(sep).is_some_and(|c| is_colon(*c)));
    }
    if c.is_alphabetic() {
        let word: String = chars.iter().skip(at).take_while(|c| c.is_alphabetic() || **c == '.').collect::<String>().to_lowercase();
        // "1:100m", "1:1O0", but "1:100A1".
        return (at == end && paper(chars, at).is_none()) || matches!(word.replace('.', "").as_str(), "am" | "pm" | "hrs" | "hours");
    }
    false
}

/// A ratio at `at`, a digit: the token and its end. `None` when no ratio is written there.
fn ratio(chars: &[char], at: usize, after_digit: bool) -> Option<(Tok, usize)> {
    let one = digits(chars, at);
    let sep = skip(chars, one);
    let mark = *chars.get(sep)?;
    if !is_colon(mark) && !is_slash(mark) {
        return None;
    }
    let from = skip(chars, sep.saturating_add(1));
    if !chars.get(from).is_some_and(char::is_ascii_digit) {
        return is_colon(mark).then_some((Tok::Bad, sep.saturating_add(1)));
    }
    let (n, mut end) = denominator(chars, from);
    let plain = one == at.saturating_add(1) && chars.get(at) == Some(&'1') && !after_digit && !runs_on(chars, end);
    if let Some(n) = n.filter(|_| plain) {
        return Some((Tok::Ratio { n, slash: is_slash(mark) }, end));
    }
    // All of it is taken, so that no part of "1:2:4" reads as a ratio of its own.
    while chars.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || is_colon(*c) || is_slash(*c) || matches!(c, '.' | ',' | '"' | '\'' | '%')) {
        end = end.saturating_add(1);
    }
    Some((Tok::Bad, end))
}

/// "A1", "A3L" (landscape): the size and its end.
fn paper(chars: &[char], at: usize) -> Option<(u8, usize)> {
    let digit = chars.get(at.saturating_add(1)).and_then(|c| c.to_digit(10)).filter(|d| *d <= 6)?;
    if !matches!(chars.get(at), Some('A' | 'a')) {
        return None;
    }
    let mut end = at.saturating_add(2);
    if matches!(chars.get(end), Some('L' | 'l' | 'P' | 'p')) {
        end = end.saturating_add(1);
    }
    sheet_ends(chars, end).then_some((u8::try_from(digit).ok()?, end))
}

/// Whether nothing at `end` makes more of the paper size before it: "A1+" is a longer sheet, "A1-102" a drawing's number.
fn sheet_ends(chars: &[char], end: usize) -> bool {
    let within = |c: char| c.is_alphanumeric() || matches!(c, '+' | '\u{d7}');
    let follows = |c: char| matches!(c, '-' | '.' | '_') && chars.get(end.saturating_add(1)).is_some_and(|c| c.is_alphanumeric());
    chars.get(end).is_none_or(|c| !within(*c) && !follows(*c))
}

/// "A1+", "A1×2": a sheet longer than its size. Its end.
fn long_paper(chars: &[char], at: usize) -> Option<usize> {
    let plus = at.saturating_add(2);
    let long = matches!(chars.get(at), Some('A' | 'a'))
        && chars.get(at.saturating_add(1)).is_some_and(char::is_ascii_digit)
        && matches!(chars.get(plus), Some('+' | '\u{d7}'));
    long.then(|| plus.saturating_add(1))
}

/// What a word means here, less the phrases of [`phrase`].
fn word(text: &str) -> Tok {
    match text {
        "scale" | "scales" => Tok::Scale,
        "nts" => Tok::NotToScale,
        "varies" | "various" | "variable" | "varying" | "multiple" | "mixed" | "unless" => Tok::Varies,
        "uno" => Tok::Unless,
        "at" => Tok::At,
        "size" => Tok::SizeWord,
        "sheet" | "paper" | "original" | "on" | "iso" | "and" | "or" | "bar" | "drawing" | "drg" | "dwg" | "plot" | "print" | "printed"
        | "plotted" | "drawn" | "when" | "metric" | "is" => Tok::Filler,
        _ => Tok::Word,
    }
}

/// The words at the start of `words` that together say something about the scale: what, and how many they are.
fn phrase(words: &[&str]) -> Option<(Tok, usize)> {
    const LIST: [(&[&str], Tok); 20] = [
        (&["do", "not", "scale"], Tok::Word),
        (&["don't", "scale"], Tok::Word),
        (&["not", "to", "scale"], Tok::NotToScale),
        (&["not", "drawn", "to", "scale"], Tok::NotToScale),
        (&["no", "scale"], Tok::NotToScale),
        (&["n", "t", "s"], Tok::NotToScale),
        (&["to", "scale"], Tok::Word),
        (&["u", "n", "o"], Tok::Unless),
        (&["unless", "noted", "otherwise"], Tok::Unless),
        (&["unless", "otherwise", "noted"], Tok::Unless),
        (&["unless", "stated", "otherwise"], Tok::Unless),
        (&["unless", "otherwise", "stated"], Tok::Unless),
        (&["half", "size"], Tok::Half),
        (&["as", "shown"], Tok::Varies),
        (&["as", "indicated"], Tok::Varies),
        (&["as", "noted"], Tok::Varies),
        (&["as", "stated"], Tok::Varies),
        (&["as", "drawn"], Tok::Varies),
        (&["as", "detailed"], Tok::Varies),
        (&["as", "marked"], Tok::Varies),
    ];
    LIST.iter().find(|(list, _)| words.starts_with(list)).map(|(list, tok)| (*tok, list.len()))
}

/// The tokens of `chars`.
pub(super) fn read(chars: &[char]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut words: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        let from = at;
        let last = out.last().map(|t| t.tok);
        let joined = at.checked_sub(1).and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphanumeric());
        if c.is_whitespace() {
            at = at.saturating_add(1);
            continue;
        }
        let tok = if c.is_ascii_digit() {
            // A digit before the ratio, with a point or a stroke between, makes it part of a longer number.
            let glued = (joined && !matches!(last, Some(Tok::Scale | Tok::Size(_)))) || after_number(chars, at);
            let next = date(chars, at).filter(|_| !glued).map(|end| (Tok::Apart, end));
            match next.or_else(|| ratio(chars, at, glued)) {
                Some((tok, end)) => {
                    at = end;
                    tok
                }
                None => {
                    at = digits(chars, at);
                    Tok::Word
                }
            }
        } else if let Some((size, end)) = paper(chars, at).filter(|_| !joined || matches!(last, Some(Tok::Ratio { .. }))) {
            at = end;
            Tok::Size(size)
        } else if let Some(end) = long_paper(chars, at).filter(|_| !joined) {
            at = end;
            Tok::Bad
        } else if c.is_alphabetic() {
            while chars.get(at).is_some_and(|c| c.is_alphabetic() || matches!(c, '\'' | '\u{2019}')) {
                at = at.saturating_add(1);
            }
            let text_end = at;
            // "Scale(s)"
            let plural = skip(chars, at);
            if matches!(chars.get(plural..plural.saturating_add(3)), Some(['(', 's' | 'S', ')'])) {
                at = plural.saturating_add(3);
            }
            let text = chars.get(from..text_end).unwrap_or_default().iter().collect::<String>().to_lowercase().replace('\u{2019}', "'");
            let tok = word(&text);
            words.push((out.len(), text));
            tok
        } else {
            at = at.saturating_add(1);
            if c == '@' { Tok::At } else { Tok::Filler }
        };
        // Full stops inside an abbreviation (N.T.S.) say nothing.
        if tok == Tok::Filler && c == '.' {
            continue;
        }
        out.push(Token { tok, from, to: at });
    }
    join_phrases(&mut out, &words);
    check_sizes(&mut out, chars);
    // "1:100 1/20": nobody writes two scales two ways.
    let first = out.iter().position(|t| matches!(t.tok, Tok::Ratio { slash: false, .. })).unwrap_or(out.len());
    for token in out.iter_mut().skip(first) {
        let spaced = token.from.checked_sub(1).and_then(|i| chars.get(i)).is_some_and(|c| c.is_whitespace());
        if spaced && matches!(token.tok, Tok::Ratio { slash: true, .. }) {
            token.tok = Tok::Apart;
        }
    }
    out
}

/// Whether the character before `at`, spaces aside, is a stroke, colon or point after a digit that is no paper size:
/// `at` is then in the middle of a date, a mix or a decimal.
fn after_number(chars: &[char], at: usize) -> bool {
    let back = |mut i: usize| {
        while i > 0 && chars.get(i.saturating_sub(1)).is_some_and(|c| c.is_whitespace()) {
            i = i.saturating_sub(1);
        }
        i.checked_sub(1)
    };
    let Some(mark) = back(at) else { return false };
    let Some(&c) = chars.get(mark) else { return false };
    if !is_colon(c) && !is_slash(c) && !matches!(c, '.' | ',') {
        return false;
    }
    let Some(digit) = back(mark).filter(|i| chars.get(*i).is_some_and(char::is_ascii_digit)) else { return false };
    if matches!(c, '.' | ',') {
        // "1:50, 1:100" is a list.
        return at == mark.saturating_add(1) && digit == mark.saturating_sub(1);
    }
    if is_slash(c) {
        // "A1/1:100" and "1:50/1:100" go on with a scale of their own; [`runs_on`] has judged the one before.
        let sep = skip(chars, digits(chars, at));
        return !chars.get(sep).is_some_and(|c| is_colon(*c));
    }
    // "A1: 1:100", "A1 - 1:100".
    digit.checked_sub(1).and_then(|i| paper(chars, i)).is_none_or(|(_, end)| end != digit.saturating_add(1))
}

/// Makes one token of the words of each [`phrase`]; `words` are the word tokens' places in `out` and their text.
fn join_phrases(out: &mut Vec<Token>, words: &[(usize, String)]) {
    let mut gone = vec![false; out.len()];
    let mut at = 0;
    while at < words.len() {
        // Words with nothing between them.
        let run: Vec<&str> = words
            .iter()
            .enumerate()
            .skip(at)
            .take(4)
            .take_while(|(i, (place, _))| words.get(at).is_some_and(|(first, _)| *place == first.saturating_add(i.saturating_sub(at))))
            .map(|(_, (_, text))| text.as_str())
            .collect();
        let Some((tok, count)) = phrase(&run) else {
            at = at.saturating_add(1);
            continue;
        };
        let last = at.saturating_add(count).saturating_sub(1);
        if let (Some((first, _)), Some((last, _))) = (words.get(at), words.get(last))
            && let Some(to) = out.get(*last).map(|t| t.to)
            && let Some(token) = out.get_mut(*first)
        {
            (token.tok, token.to) = (tok, to);
            gone.iter_mut().take(last.saturating_add(1)).skip(first.saturating_add(1)).for_each(|g| *g = true);
        }
        at = at.saturating_add(count);
    }
    let mut keep = gone.iter().map(|g| !g);
    out.retain(|_| keep.next().unwrap_or(true));
}

/// Where a paper size has to follow ("1:100 @ …") and something else does, the size is one this can't read.
fn check_sizes(out: &mut [Token], chars: &[char]) {
    for i in 0..out.len() {
        if out.get(i).is_none_or(|t| t.tok != Tok::At) {
            continue;
        }
        let next =
            out.iter().enumerate().skip(i.saturating_add(1)).take(SIZE_REACH).find(|(_, t)| !matches!(t.tok, Tok::Filler | Tok::SizeWord | Tok::At));
        let Some((at, token)) = next.filter(|(_, t)| t.tok == Tok::Word) else { continue };
        let (from, to) = (token.from, token.to);
        // "@ A 1", which is a size only here, where one is expected.
        let spaced = chars.get(from..to).is_some_and(|w| w.len() == 1 && matches!(w.first(), Some('A' | 'a')));
        let digit = skip(chars, to);
        let size = chars.get(digit).and_then(|c| c.to_digit(10)).and_then(|d| u8::try_from(d).ok()).filter(|d| spaced && *d <= 6);
        let ends = sheet_ends(chars, digit.saturating_add(1));
        if let Some(size) = size.filter(|_| ends) {
            if let Some(number) = out.get_mut(at.saturating_add(1)) {
                number.tok = Tok::Filler;
            }
            if let Some(t) = out.get_mut(at) {
                t.tok = Tok::Size(size);
            }
        } else if let Some(t) = out.get_mut(at) {
            t.tok = Tok::Bad;
        }
    }
}
