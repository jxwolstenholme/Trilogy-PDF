//! From a page's phrases to the one scale it states, or why there is none to go by.

use super::phrases::{Phrase, Rect, grow, says};
use super::tokens::{Tok, Token, usual};
use super::{FEW_WORDS, MAX_QUOTE, Reason, Suggestion, ratio_text};

/// Most "Scale" and "size" labels whose values are looked for on a page: a sheet has a handful, and each looks at every
/// phrase.
const MAX_LABELS: usize = 200;
/// Most phrases read as one value: "1:50" "@ A1" "1:100" "@ A3" set apart.
const MAX_PARTS: usize = 8;
/// Most ratios named as passed over.
const MAX_PASSED_OVER: usize = 8;
/// How far beside its label a value can be, in text heights, and beside the part of the value before it.
const BESIDE: f64 = 15.0;
const NEXT: f64 = 4.0;
/// How far under it.
const UNDER: f64 = 2.5;
/// How near a ratio has to be to headings of a title block to be in it, as a part of the page's shorter side.
const BLOCK_REACH: f64 = 0.2;
/// How many different headings make a title block.
const BLOCK_HEADINGS: usize = 3;
/// How much two sizes of one sheet may differ by when their scales are worked out for a third: rounding ("1:70").
const ROUNDING: f64 = 0.015;

const HEADINGS: [&str; 18] = [
    "project",
    "client",
    "drawing",
    "drg",
    "dwg",
    "title",
    "drawn",
    "checked",
    "date",
    "rev",
    "revision",
    "job",
    "sheet",
    "status",
    "approved",
    "number",
    "issue",
    "suitability",
];

/// A scale as the sheet states it.
struct Statement {
    words: String,
    toks: Vec<Tok>,
    /// Sizes in the label itself: "Scale @ A1".
    label_sizes: Vec<u8>,
    on_page: Rect,
}

/// A scale and the paper it is for.
type Pair = (f64, Option<u8>);

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.max(b)
}

fn push_new(list: &mut Vec<f64>, n: f64) {
    if !list.iter().any(|m| same(*m, n)) {
        list.push(n);
    }
}

/// `text` short enough to quote.
fn quote(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MAX_QUOTE { text.to_owned() } else { text.chars().take(MAX_QUOTE).chain(['…']).collect() }
}

/// The A size of a page of `size` points, either way up.
fn paper_of(size: [f64; 2]) -> Option<u8> {
    let mm = size.map(|v| v * 25.4 / 72.0);
    let (long, short) = (mm[0].max(mm[1]), mm[0].min(mm[1]));
    const SIZES: [(f64, f64); 7] = [(1189.0, 841.0), (841.0, 594.0), (594.0, 420.0), (420.0, 297.0), (297.0, 210.0), (210.0, 148.0), (148.0, 105.0)];
    let near = |a: f64, b: f64| (a - b).abs() <= 0.02 * b;
    let at = SIZES.iter().position(|(l, s)| near(long, *l) && near(short, *s))?;
    u8::try_from(at).ok()
}

/// The N on paper of size `to` of a 1:`n` drawn on size `from`: each size down is smaller by the square root of two.
fn moved(n: f64, from: u8, to: u8) -> f64 {
    n * 2f64.powf((f64::from(to) - f64::from(from)) / 2.0)
}

/// The scale the phrases of a page of `size` points state.
pub(super) fn resolve(phrases: &[Phrase], size: [f64; 2]) -> Result<Suggestion, Reason> {
    let few_words = phrases.iter().map(|p| p.text().split_whitespace().count()).sum::<usize>() < FEW_WORDS;
    if let Some((phrase, token)) = phrases.iter().find_map(|p| p.tokens.iter().find(|t| t.tok == Tok::NotToScale).map(|t| (p, t))) {
        return Err(Reason::NotToScale { words: quote(&phrase.words_of(&[*token])) });
    }
    let mut stated = labelled(phrases)?;
    stated.extend(phrases.iter().filter_map(with_size));
    if stated.is_empty() {
        stated = in_title_block(phrases, size);
    }
    let pairs = pairs_of(&stated)?;
    let mut found =
        if pairs.iter().any(|(_, s)| s.is_some()) { for_size(&pairs, &stated, size) } else { unsized_scale(&pairs, &stated, phrases, size) }
            .ok_or(Reason::NotFound { few_words })??;
    if !usual(found.stated) {
        return Err(Reason::Unclear { words: found.words });
    }
    let known: Vec<f64> = pairs.iter().map(|(n, _)| *n).chain([found.ratio]).collect();
    let mut others = Vec::new();
    for tok in phrases.iter().flat_map(|p| &p.tokens) {
        if let Tok::Ratio { n, slash: false } = tok.tok
            && others.len() < MAX_PASSED_OVER
            && !known.iter().any(|k| same(*k, n))
        {
            push_new(&mut others, n);
        }
    }
    found.passed_over = others.into_iter().map(ratio_text).collect();
    Ok(found)
}

/// The tokens from the start that a stated scale can be made of.
fn lead(tokens: &[Token]) -> &[Token] {
    let end = tokens.iter().position(|t| matches!(t.tok, Tok::Word | Tok::Scale)).unwrap_or(tokens.len());
    tokens.get(..end).unwrap_or_default()
}

fn states_scale(tokens: &[Token]) -> bool {
    tokens.iter().any(|t| says(t.tok) && !matches!(t.tok, Tok::Size(_)))
}

fn sizes_in(toks: impl IntoIterator<Item = Tok>) -> Vec<u8> {
    toks.into_iter().filter_map(|t| if let Tok::Size(s) = t { Some(s) } else { None }).collect()
}

/// The scales stated by the word "Scale".
fn labelled(phrases: &[Phrase]) -> Result<Vec<Statement>, Reason> {
    let mut out = Vec::new();
    let mut labels = 0usize;
    for (i, phrase) in phrases.iter().enumerate() {
        for (k, token) in phrase.tokens.iter().enumerate().filter(|(_, t)| t.tok == Tok::Scale) {
            labels = labels.saturating_add(1);
            if labels > MAX_LABELS {
                return Err(Reason::Unclear { words: quote(&phrase.words_of(&[*token])) });
            }
            out.extend(at_label(phrases, i, k));
        }
    }
    Ok(out)
}

/// The scale stated at label `k` of phrase `i`: after it, before it, or in the phrases beside and under it.
fn at_label(phrases: &[Phrase], i: usize, k: usize) -> Option<Statement> {
    let phrase = phrases.get(i)?;
    let (before, after) = (phrase.tokens.get(..k)?, phrase.tokens.get(k.saturating_add(1)..)?);
    let rest = lead(after);
    let to_end = rest.len() == after.len();
    let mut parts = Vec::new();
    if states_scale(rest) {
        let own = phrase.tokens.get(k..=k.saturating_add(rest.len()))?;
        let mut out =
            Statement { words: phrase.words_of(own), toks: rest.iter().map(|t| t.tok).collect(), label_sizes: vec![], on_page: phrase.on_page };
        if to_end {
            follow(phrases, i, &mut parts);
        }
        add_parts(phrases, &parts, &mut out);
        return Some(out);
    }
    // "1:100 scale"
    let from = before.iter().rposition(|t| matches!(t.tok, Tok::Word | Tok::Scale)).map_or(0, |at| at.saturating_add(1));
    let ahead = before.get(from..).unwrap_or_default();
    if to_end && states_scale(ahead) {
        let toks = ahead.iter().chain(rest).map(|t| t.tok).collect();
        return Some(Statement { words: phrase.words_of(phrase.tokens.get(from..)?), toks, label_sizes: vec![], on_page: phrase.on_page });
    }
    let sentence = before.iter().filter(|t| t.tok == Tok::Word).count() > 3;
    // Two headings close together: the value can only be under this one.
    let next_heading = after.get(rest.len()).is_some_and(|t| is_heading(&phrase.words_of(&[*t])));
    if sentence || (!to_end && !next_heading) {
        return None;
    }
    let token = phrase.tokens.get(k)?;
    let left = *phrase.starts.get(token.from)?;
    let right = if to_end { phrase.rect[2] } else { *phrase.starts.get(token.to)? };
    let label = [left, phrase.rect[1], right, phrase.rect[3]];
    let beside = to_end.then(|| nearest_beside(phrases, i, label, BESIDE)).flatten();
    for value in [beside, nearest_under(phrases, i, label)].into_iter().flatten() {
        if phrases.get(value).is_some_and(|p| says_first(&p.tokens)) && !parts.contains(&value) {
            parts.push(value);
            if phrases.get(value).is_some_and(Phrase::states) {
                follow(phrases, value, &mut parts);
            }
        }
    }
    let mut out = Statement { words: String::new(), toks: Vec::new(), label_sizes: sizes_in(rest.iter().map(|t| t.tok)), on_page: phrase.on_page };
    add_parts(phrases, &parts, &mut out);
    (!out.toks.is_empty()).then_some(out)
}

/// Whether a phrase beside a label starts by saying something about a scale.
fn says_first(tokens: &[Token]) -> bool {
    lead(tokens).iter().any(|t| says(t.tok))
}

fn add_parts(phrases: &[Phrase], parts: &[usize], out: &mut Statement) {
    for phrase in parts.iter().filter_map(|i| phrases.get(*i)) {
        let own = lead(&phrase.tokens);
        // Other words after a ratio ("1:80 fall") make it one that is not certainly the scale.
        let mixed = own.len() < phrase.tokens.len() && own.iter().any(|t| matches!(t.tok, Tok::Ratio { .. }));
        if !out.words.is_empty() {
            out.words.push(' ');
        }
        out.words.push_str(&phrase.words_of(if mixed { &phrase.tokens } else { own }));
        out.toks.extend(own.iter().map(|t| t.tok));
        out.toks.extend(mixed.then_some(Tok::Bad));
        grow(&mut out.on_page, &phrase.on_page);
    }
}

/// Adds to `parts` the phrases that go on with the scale stated in phrase `from`: along its line, then under it.
fn follow(phrases: &[Phrase], from: usize, parts: &mut Vec<usize>) {
    let mut row = Some(from);
    while let Some(start) = row {
        let mut at = start;
        while parts.len() < MAX_PARTS
            && let Some(rect) = phrases.get(at).map(|p| p.rect)
            && let Some(next) = nearest_beside(phrases, at, rect, NEXT).filter(|n| goes_on(phrases, *n, parts))
        {
            parts.push(next);
            at = next;
        }
        row =
            phrases.get(start).and_then(|p| nearest_under(phrases, start, p.rect)).filter(|n| parts.len() < MAX_PARTS && goes_on(phrases, *n, parts));
        parts.extend(row);
    }
}

fn goes_on(phrases: &[Phrase], next: usize, parts: &[usize]) -> bool {
    !parts.contains(&next) && phrases.get(next).is_some_and(Phrase::states)
}

/// The phrase nearest to the right of `rect`, on its line and within `reach` text heights.
fn nearest_beside(phrases: &[Phrase], own: usize, rect: Rect, reach: f64) -> Option<usize> {
    let from = phrases.get(own)?;
    let gap = |p: &Phrase| p.rect[0] - rect[2];
    phrases
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let height = p.height.max(from.height);
            let level = (p.rect[1].midpoint(p.rect[3]) - rect[1].midpoint(rect[3])).abs() <= 0.6 * height;
            *i != own && p.turn == from.turn && level && (-0.2 * height..=reach * height).contains(&gap(p))
        })
        .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
        .map(|(i, _)| i)
}

/// The phrase nearest under `rect` and in line with it.
fn nearest_under(phrases: &[Phrase], own: usize, rect: Rect) -> Option<usize> {
    let from = phrases.get(own)?;
    // A little further down is further away than a little to the side.
    let away = |p: &Phrase| (p.rect[1] - rect[3]).max(0.0) * 4.0 + (p.rect[0] - rect[0]).abs();
    phrases
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let height = p.height.max(from.height);
            let below = p.rect[1].midpoint(p.rect[3]) - rect[1].midpoint(rect[3]) > 0.6 * height && p.rect[1] - rect[3] <= UNDER * height;
            let in_line = (p.rect[0] <= rect[2] && p.rect[2] >= rect[0]) || (p.rect[0] - rect[0]).abs() <= 2.0 * height;
            *i != own && p.turn == from.turn && below && in_line
        })
        .min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
        .map(|(i, _)| i)
}

/// A scale given with its paper size, which no gradient or mix is: "Ground floor 1:50 @ A1".
fn with_size(phrase: &Phrase) -> Option<Statement> {
    let whole = phrase.states();
    let run = phrase.tokens.split(|t| matches!(t.tok, Tok::Word | Tok::Scale)).find(|run| {
        let has = |f: fn(Tok) -> bool| run.iter().any(|t| f(t.tok));
        has(|t| matches!(t, Tok::Ratio { .. })) && has(|t| matches!(t, Tok::Size(_))) && (whole || has(|t| t == Tok::At))
    })?;
    Some(Statement { words: phrase.words_of(run), toks: run.iter().map(|t| t.tok).collect(), label_sizes: vec![], on_page: phrase.on_page })
}

fn is_heading(word: &str) -> bool {
    let word = word.to_lowercase();
    HEADINGS.contains(&word.as_str())
}

/// Ratios, or words for no one scale, alone in a cell of the title block.
fn in_title_block(phrases: &[Phrase], size: [f64; 2]) -> Vec<Statement> {
    let mut headings: Vec<(String, Rect)> = Vec::new();
    for phrase in phrases {
        let text = phrase.text().to_lowercase();
        let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(5).collect();
        if words.len() < 5 {
            headings.extend(words.iter().filter(|w| is_heading(w)).map(|w| ((*w).to_owned(), phrase.on_page)));
        }
    }
    let reach = BLOCK_REACH * size[0].min(size[1]);
    let alone = |p: &&Phrase| p.states() && p.tokens.iter().any(|t| matches!(t.tok, Tok::Ratio { slash: false, .. } | Tok::Varies));
    let in_block = |p: &&Phrase| {
        let (x, y) = (p.on_page[0].midpoint(p.on_page[2]), p.on_page[1].midpoint(p.on_page[3]));
        let mut near: Vec<&str> = headings.iter().filter(|(_, r)| apart(r, &p.on_page) <= reach).map(|(w, _)| w.as_str()).collect();
        near.sort_unstable();
        near.dedup();
        (x > 0.6 * size[0] || y > 0.75 * size[1]) && near.len() >= BLOCK_HEADINGS
    };
    phrases
        .iter()
        .filter(alone)
        .take(MAX_LABELS)
        .filter(in_block)
        .map(|p| Statement {
            words: p.text().trim().to_owned(),
            toks: p.tokens.iter().map(|t| t.tok).collect(),
            label_sizes: vec![],
            on_page: p.on_page,
        })
        .collect()
}

/// How far two boxes are apart, along the page or across it, whichever is more.
fn apart(a: &Rect, b: &Rect) -> f64 {
    let along = (a[0] - b[2]).max(b[0] - a[2]);
    let across = (a[1] - b[3]).max(b[1] - a[3]);
    along.max(across).max(0.0)
}

/// Every scale stated and its size, or why they can't be told.
fn pairs_of(stated: &[Statement]) -> Result<Vec<Pair>, Reason> {
    let mut out: Vec<Pair> = Vec::new();
    for s in stated {
        let words = || quote(&s.words);
        if s.toks.contains(&Tok::Varies) {
            return Err(Reason::Varies { words: words() });
        }
        if s.toks.contains(&Tok::Bad) {
            return Err(Reason::Unclear { words: words() });
        }
        let mut pairs = pair_up(&s.toks).ok_or_else(|| Reason::Unclear { words: words() })?;
        if let Some(first) = s.label_sizes.first() {
            let one = s.label_sizes.iter().all(|l| l == first);
            let fits = if pairs.iter().any(|(_, s)| s.is_some()) { pairs.iter().any(|(_, s)| *s == Some(*first)) } else { one };
            if !fits {
                return Err(Reason::Unclear { words: words() });
            }
            pairs.iter_mut().filter(|(_, s)| s.is_none()).for_each(|(_, s)| *s = Some(*first));
        }
        for pair in pairs {
            if !out.iter().any(|p| p.1 == pair.1 && same(p.0, pair.0)) {
                out.push(pair);
            }
        }
    }
    Ok(out)
}

/// Which scale goes with which size: "1:50 @ A1 / 1:100 @ A3", "A1 1:50 A3 1:100", "1:50/1:100 @ A1/A3". `None` when it
/// can't be told.
fn pair_up(toks: &[Tok]) -> Option<Vec<Pair>> {
    let parts: Vec<Tok> = toks.iter().copied().filter(|t| matches!(t, Tok::Ratio { .. } | Tok::Size(_))).collect();
    let ratios: Vec<f64> = parts.iter().filter_map(|t| if let Tok::Ratio { n, .. } = t { Some(*n) } else { None }).collect();
    let sizes = sizes_in(parts.iter().copied());
    let Some(first) = sizes.first() else { return Some(ratios.into_iter().map(|n| (n, None)).collect()) };
    if sizes.iter().all(|s| s == first) {
        return Some(ratios.into_iter().map(|n| (n, Some(*first))).collect());
    }
    let is_size: Vec<bool> = parts.iter().map(|t| matches!(t, Tok::Size(_))).collect();
    let by_turns = is_size.windows(2).all(|w| w.first() != w.last());
    let in_blocks = is_size.windows(2).filter(|w| w.first() != w.last()).count() == 1;
    (ratios.len() == sizes.len() && (by_turns || in_blocks)).then(|| ratios.into_iter().zip(sizes.into_iter().map(Some)).collect())
}

type Found = Option<Result<Suggestion, Reason>>;

fn competing(scales: &[f64]) -> Reason {
    Reason::Competing { scales: scales.iter().map(|n| ratio_text(*n)).collect() }
}

/// The statement with this scale in it, to quote.
fn words_for(stated: &[Statement], n: f64) -> String {
    let has = |s: &&Statement| s.toks.iter().any(|t| matches!(t, Tok::Ratio { n: m, .. } if same(*m, n)));
    stated.iter().find(has).map(|s| quote(&s.words)).unwrap_or_default()
}

fn page_size_reason(words: String, size: [f64; 2]) -> Reason {
    Reason::PageSize { words, width: size[0] * 25.4 / 72.0, height: size[1] * 25.4 / 72.0 }
}

/// The scale for this page out of those given with a paper size.
fn for_size(pairs: &[Pair], stated: &[Statement], size: [f64; 2]) -> Found {
    let sized: Vec<(f64, u8)> = pairs.iter().filter_map(|(n, s)| s.map(|s| (*n, s))).collect();
    let &(first, first_size) = sized.first()?;
    let Some(page) = paper_of(size) else { return Some(Err(page_size_reason(words_for(stated, first), size))) };
    let mut all: Vec<f64> = Vec::new();
    pairs.iter().for_each(|(n, _)| push_new(&mut all, *n));
    // Two scales for one size are two scales on the sheet.
    if sized.iter().any(|(n, s)| sized.iter().any(|(m, t)| s == t && !same(*n, *m))) {
        return Some(Err(competing(&all)));
    }
    let (n, on) = match sized.iter().find(|(_, s)| *s == page) {
        Some(own) => *own,
        None => {
            let here = moved(first, first_size, page);
            if sized.iter().any(|(n, s)| (moved(*n, *s, page) - here).abs() > ROUNDING * here) {
                return Some(Err(competing(&all)));
            }
            (first, first_size)
        }
    };
    // A scale without a size, such as a view's own title, has to be the same drawing scale.
    if pairs.iter().any(|(m, s)| s.is_none() && !same(*m, n) && !same(*m, first)) {
        return Some(Err(competing(&all)));
    }
    Some(Ok(Suggestion {
        ratio: moved(n, on, page),
        stated: n,
        words: words_for(stated, n),
        drawn_on: Some(on),
        page_size: Some(page),
        passed_over: vec![],
    }))
}

/// The one scale stated without a paper size, for the sheet size given elsewhere on the page if there is one.
fn unsized_scale(pairs: &[Pair], stated: &[Statement], phrases: &[Phrase], size: [f64; 2]) -> Found {
    let mut all: Vec<f64> = Vec::new();
    pairs.iter().for_each(|(n, _)| push_new(&mut all, *n));
    let n = *all.first()?;
    if all.len() > 1 {
        return Some(Err(competing(&all)));
    }
    let words = words_for(stated, n);
    let page_size = paper_of(size);
    let (mut named, loose) = sheet_sizes(phrases, stated, 0.25 * size[0].min(size[1]));
    named.sort_unstable();
    named.dedup();
    let drawn_on = match named.as_slice() {
        [] => match loose.iter().find(|s| Some(**s) != page_size) {
            // Somewhere near it says A1, and this is A3: whether that is the scale's size matters twice over.
            Some(other) => return Some(Err(Reason::Unclear { words: format!("{words}, A{other}") })),
            None => loose.first().copied(),
        },
        [one] => Some(*one),
        several => {
            let sizes: Vec<String> = several.iter().map(|s| format!("A{s}")).collect();
            return Some(Err(Reason::Unclear { words: format!("{words}, {}", sizes.join(", ")) }));
        }
    };
    let ratio = match (drawn_on, page_size) {
        (Some(on), Some(page)) => moved(n, on, page),
        (Some(on), None) => return Some(Err(page_size_reason(format!("{words}, A{on}"), size))),
        (None, _) => n,
    };
    Some(Ok(Suggestion { ratio, stated: n, words, drawn_on, page_size, passed_over: vec![] }))
}

/// The sheet sizes the page names as such ("Sheet size A1", "Original A1"), and those that only stand within `reach` of
/// the scale.
fn sheet_sizes(phrases: &[Phrase], stated: &[Statement], reach: f64) -> (Vec<u8>, Vec<u8>) {
    let (mut named, mut loose) = (Vec::new(), Vec::new());
    let mut labels = 0usize;
    for (i, phrase) in phrases.iter().enumerate() {
        if phrase.tokens.iter().any(|t| !matches!(t.tok, Tok::Size(_) | Tok::SizeWord | Tok::Filler | Tok::At)) {
            continue;
        }
        let sizes = sizes_in(phrase.tokens.iter().map(|t| t.tok));
        let size_word = phrase.tokens.iter().any(|t| t.tok == Tok::SizeWord);
        if sizes.is_empty() {
            labels = labels.saturating_add(usize::from(size_word));
            if size_word && labels <= MAX_LABELS {
                let values = [nearest_beside(phrases, i, phrase.rect, BESIDE), nearest_under(phrases, i, phrase.rect)];
                let only_size = |p: &&Phrase| p.tokens.iter().all(|t| matches!(t.tok, Tok::Size(_) | Tok::Filler | Tok::At));
                let value = values.into_iter().flatten().filter_map(|v| phrases.get(v)).find(only_size);
                named.extend(value.into_iter().flat_map(|p| sizes_in(p.tokens.iter().map(|t| t.tok))));
            }
            continue;
        }
        let text = phrase.text().to_lowercase();
        if size_word || text.contains("original") || text.contains("paper") {
            named.extend(sizes);
        } else if stated.iter().any(|s| apart(&s.on_page, &phrase.on_page) <= reach) {
            loose.extend(sizes);
        }
    }
    (named, loose)
}
