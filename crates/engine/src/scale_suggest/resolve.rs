//! From a page's phrases to the one scale it states, or why there is none to go by.

use super::lines::no_title;
use super::phrases::{Phrase, Rect, grow, says};
use super::tokens::{Tok, Token, usual};
use super::{Doubt, FEW_WORDS, MAX_QUOTE, Reason, Suggestion, ratio_text};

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
/// How far outside the headings round it a cell of the title block can reach, in text heights.
const CELL_EDGE: f64 = 3.0;
/// How high letters are that can still be read, in points; the box of a letter is a little higher than its size.
const SMALLEST: f64 = 1.3;
/// Most lines of a drawing's title that are followed up to its heading.
const TITLE_LINES: usize = 5;
/// How far a view's scale can stand to the right of its title, in text heights: at the other end of the line under it.
const TITLE_REACH: f64 = 60.0;
/// Most words in the title of a view.
const TITLE_WORDS: usize = 6;
/// How much two sizes of one sheet may differ by when their scales are worked out for a third: rounding ("1:70").
const ROUNDING: f64 = 0.015;

const HEADINGS: [&str; 19] = [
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
    "purpose",
];

/// The leading figures of the scales that views are drawn at. Falls and ramps are often at others, such as 1:40 and 1:12.
const VIEW_SCALES: [f64; 7] = [1.0, 1.25, 2.0, 2.5, 3.0, 5.0, 7.5];

/// Words that make a ratio beside them a slope or a mix.
const SLOPES: [&str; 23] = [
    "fall",
    "falls",
    "ramp",
    "ramps",
    "gradient",
    "gradients",
    "slope",
    "slopes",
    "sloped",
    "grade",
    "crossfall",
    "crossfalls",
    "camber",
    "pitch",
    "laid",
    "mix",
    "mortar",
    "screed",
    "concrete",
    "drain",
    "pipe",
    "sewer",
    "dia",
];

/// Words of a small plan drawn at a scale of its own.
const INSETS: [&str; 3] = ["key", "location", "inset"];

/// Words that make a title a view's, whatever the view is of: "Ramp section".
const VIEWS: [&str; 14] = [
    "section",
    "sections",
    "detail",
    "details",
    "plan",
    "plans",
    "elevation",
    "elevations",
    "view",
    "views",
    "layout",
    "profile",
    "isometric",
    "study",
];

/// Headings of a title block and not of a schedule or a table of revisions.
const OWN_HEADINGS: [&str; 10] = ["project", "client", "drawing", "drg", "dwg", "title", "drawn", "checked", "job", "approved"];

/// How a scale is tied to the sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tie {
    /// By the word "Scale".
    Label,
    /// It stands alone in a cell.
    Cell,
    /// Its paper size is given, but it stands after other words: a view's title.
    View,
}

/// A scale as the sheet states it.
struct Statement {
    tie: Tie,
    /// The words it stands with that may make it one view's.
    beside: Option<String>,
    words: String,
    toks: Vec<Tok>,
    /// Sizes in the label itself: "Scale @ A1".
    label_sizes: Vec<u8>,
    on_page: Rect,
    /// The phrase it starts in: the label's, if it has one.
    first: Rect,
    /// The height of the letters there.
    height: f64,
}

impl Statement {
    fn new(tie: Tie, words: String, tokens: &[Token], phrase: &Phrase) -> Self {
        let toks: Vec<Tok> = tokens.iter().map(|t| t.tok).filter(|t| *t != Tok::Apart).collect();
        Statement { tie, beside: None, words, toks, label_sizes: vec![], on_page: phrase.on_page, first: phrase.on_page, height: phrase.height }
    }
}

/// What a "Scale" label says.
enum Label {
    States(Statement),
    /// Nothing that can be read; the words there.
    Unread(String, Rect),
    /// It is no label: a word of a note.
    Word,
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
    let block = Block::of(phrases, size);
    let (mut stated, unread) = labelled(phrases)?;
    // The lines under a label are its own.
    let sized: Vec<Statement> =
        phrases.iter().filter_map(with_size).filter(|s| !stated.iter().any(|l| inside(&l.on_page, &s.on_page, 0.01))).collect();
    stated.extend(sized);
    if unread.is_empty() && !stated.iter().any(|s| s.tie != Tie::View) {
        stated.extend(in_title_block(phrases, &block));
    }
    // A label with nothing to read is no place for a scale from elsewhere.
    let own = |s: &Statement| s.tie == Tie::Label && block.near(&s.on_page, true) && title_over(phrases, s).is_none();
    let groups = pairs_of(&stated)?;
    let mut pairs: Vec<Pair> = groups.concat();
    if let Some((words, _)) = unread.first().filter(|_| !stated.iter().any(own)) {
        return Err(Reason::Unread { words: words.clone() });
    }
    if let Some(view) = stated.first().filter(|_| stated.iter().all(|s| s.tie == Tie::View)) {
        return Err(Reason::OneView { words: quote(&view.words) });
    }
    let mut found =
        if pairs.iter().any(|(_, s)| s.is_some()) { for_size(&groups, &stated, size) } else { unsized_scale(&pairs, &stated, phrases, size) }
            .ok_or(Reason::NotFound { few_words })??;
    if !usual(found.stated) {
        return Err(Reason::Unclear { words: found.words });
    }
    pairs.push((found.ratio, None));
    let new = |n: f64| !pairs.iter().any(|(k, _)| same(*k, n));
    let views: Vec<f64> = at_other_scales(phrases).into_iter().filter(|n| new(*n)).collect();
    let mut others = Vec::new();
    for tok in phrases.iter().flat_map(|p| &p.tokens) {
        if let Tok::Ratio { n, slash: false } = tok.tok
            && others.len() < MAX_PASSED_OVER
            && new(n)
            && !views.iter().any(|v| same(*v, n))
        {
            push_new(&mut others, n);
        }
    }
    found.passed_over = others.into_iter().map(ratio_text).collect();
    let unread_there = unread.iter().any(|(_, at)| block.near(at, true));
    found.doubts = doubts(&found, &stated, &block, phrases, &views, unread_there);
    Ok(found)
}

/// What speaks against taking `found` for the scale of the whole sheet.
fn doubts(found: &Suggestion, stated: &[Statement], block: &Block, phrases: &[Phrase], views: &[f64], unread: bool) -> Vec<Doubt> {
    let mut out = Vec::new();
    if found.drawn_on.is_none() {
        out.push(Doubt::NoPaperSize);
    }
    let same_scale = |s: &&Statement| s.toks.iter().any(|t| matches!(t, Tok::Ratio { n, .. } if same(*n, found.stated)));
    let its: Vec<&Statement> = stated.iter().filter(same_scale).collect();
    // "Scale @ A1" and "Scale @ A3", each with its own, are for the prints of a sheet and not for a view.
    let for_prints = |s: &Statement| s.label_sizes.first().is_some_and(|a| stated.iter().any(|o| o.label_sizes.first().is_some_and(|b| a != b)));
    let heading = |s: &Statement| phrases.iter().any(|p| p.on_page == s.first && !p.tokens.iter().any(|t| matches!(t.tok, Tok::Ratio { .. })));
    let there = |s: &Statement| match s.tie {
        Tie::Label => {
            block.holds(&s.first, s.height, true) || block.near(&s.first, true) && (for_prints(s) || heading(s) && block.in_row(&s.first, s.height))
        }
        Tie::Cell => block.holds(&s.first, s.height, false),
        Tie::View => false,
    };
    let in_block: Vec<&&Statement> = its.iter().filter(|s| there(s)).collect();
    if in_block.is_empty() {
        out.push(Doubt::NoTitleBlock);
    } else if !in_block.iter().any(|s| s.beside.is_none() && title_over(phrases, s).is_none())
        && let Some(words) = in_block.iter().find_map(|s| s.beside.clone().or_else(|| title_over(phrases, s)))
    {
        out.push(Doubt::OneView { words });
    }
    if !its.iter().any(|s| s.height >= SMALLEST) {
        out.push(Doubt::TooSmall);
    }
    if its.iter().any(|s| s.toks.contains(&Tok::Unless)) {
        out.push(Doubt::Unless);
    }
    if unread {
        out.push(Doubt::OtherLabel);
    }
    if !views.is_empty() {
        out.push(Doubt::OtherViews { scales: views.iter().take(MAX_PASSED_OVER).map(|n| ratio_text(*n)).collect() });
    }
    out
}

fn lower_words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn has_word(phrase: &Phrase, list: &[&str]) -> bool {
    lower_words(&phrase.text()).iter().any(|w| list.contains(&w.as_str()))
}

/// The title right over `statement` that is neither a heading nor the drawing's own, which has a heading: a view's.
fn title_over(phrases: &[Phrase], statement: &Statement) -> Option<String> {
    let own = phrases.iter().position(|p| p.on_page == statement.first)?;
    let view = |p: &Phrase| has_word(p, &VIEWS) || has_word(p, &INSETS);
    let says_nothing = |p: &Phrase| !view(p) && no_title(p.text().trim());
    let mut at = nearest_above(phrases, own)?;
    if says_nothing(phrases.get(at)?) {
        // Past such lines only what is surely a view's title counts: over a telephone number stands a firm's name.
        for _ in 0..TITLE_LINES {
            at = nearest_above(phrases, at)?;
            if !says_nothing(phrases.get(at)?) {
                break;
            }
        }
        if !view(phrases.get(at)?) {
            return None;
        }
    }
    let over = phrases.get(at)?;
    if has_word(over, &INSETS) {
        return Some(quote(&over.text()));
    }
    if names_a_cell(over) || !over.tokens.iter().any(|t| t.tok == Tok::Word) {
        return None;
    }
    // Up the lines of a title, which are as high as each other and close together, to what it is the title of.
    for _ in 0..TITLE_LINES {
        let line = phrases.get(at)?;
        let headed = |i: Option<usize>| i.and_then(|i| phrases.get(i)).is_some_and(names_a_cell);
        let above = nearest_above(phrases, at);
        if headed(above) || headed(nearest_left(phrases, at)) {
            return None;
        }
        let next = above.filter(|i| {
            phrases.get(*i).is_some_and(|p| (p.height - line.height).abs() <= 0.1 * line.height && line.rect[1] - p.rect[3] <= 0.6 * line.height)
        });
        let Some(next) = next else { break };
        at = next;
    }
    Some(quote(&over.text()))
}

/// The scales that views give in their titles without the word "Scale": "Section A-A 1:20", or 1:20 under "Section A-A".
fn at_other_scales(phrases: &[Phrase]) -> Vec<f64> {
    let mut out = Vec::new();
    let title = |p: &Phrase| p.tokens.iter().filter(|t| t.tok == Tok::Word).count() > 0 && lower_words(&p.text()).len() <= 2 * TITLE_WORDS;
    let slope = |p: &Phrase| has_word(p, &SLOPES) && !has_word(p, &VIEWS);
    let mut looked = 0usize;
    for (i, phrase) in phrases.iter().enumerate() {
        let Some(last) = phrase.tokens.iter().rposition(|t| matches!(t.tok, Tok::Ratio { slash: false, .. })) else { continue };
        let Some(Tok::Ratio { n, .. }) = phrase.tokens.get(last).map(|t| t.tok) else { continue };
        let at_end = phrase.tokens.iter().skip(last).all(|t| !matches!(t.tok, Tok::Word | Tok::Scale | Tok::Bad));
        if !VIEW_SCALES.iter().any(|m| same(*m, leading(n))) || slope(phrase) || out.iter().any(|m| same(*m, n)) {
            continue;
        }
        let words = phrase.tokens.iter().filter(|t| matches!(t.tok, Tok::Word | Tok::Scale)).count();
        // "Section A-A 1:20", "1:20 Section A-A" and "Section 1:20 A-A", but not "Door D12 moved 1:50 details added".
        let titled = if words > 0 {
            let view = has_word(phrase, &VIEWS);
            let before = phrase.words_of(phrase.tokens.get(..last).unwrap_or_default());
            let named = lower_words(&before).iter().any(|w| VIEWS.contains(&w.as_str()));
            let at_start = !phrase.tokens.iter().take(last).any(|t| matches!(t.tok, Tok::Word | Tok::Scale));
            if at_end { words <= if view { 2 * TITLE_WORDS } else { TITLE_WORDS } } else { words <= TITLE_WORDS && (at_start || named) }
        } else {
            looked = looked.saturating_add(1);
            looked <= MAX_LABELS
                && [nearest_above(phrases, i), nearest_left(phrases, i)]
                    .into_iter()
                    .flatten()
                    .filter_map(|t| phrases.get(t))
                    .any(|t| title(t) && !slope(t))
                || (words == 0
                    && looked <= MAX_LABELS
                    && nearest_left_within(phrases, i, TITLE_REACH).and_then(|t| phrases.get(t)).is_some_and(|t| title(t) && has_word(t, &VIEWS)))
        };
        if titled {
            out.push(n);
        }
    }
    out
}

/// `n` as a figure from 1 to 10 times a power of ten: that figure.
fn leading(n: f64) -> f64 {
    let mut lead = n;
    while lead >= 9.999 {
        lead /= 10.0;
    }
    lead
}

/// The tokens from the start that a stated scale can be made of.
fn lead(tokens: &[Token]) -> &[Token] {
    let end = tokens.iter().position(|t| matches!(t.tok, Tok::Word | Tok::Scale | Tok::Apart)).unwrap_or(tokens.len());
    tokens.get(..end).unwrap_or_default()
}

fn states_scale(tokens: &[Token]) -> bool {
    tokens.iter().any(|t| says(t.tok) && !matches!(t.tok, Tok::Size(_)))
}

fn sizes_in(toks: impl IntoIterator<Item = Tok>) -> Vec<u8> {
    toks.into_iter().filter_map(|t| if let Tok::Size(s) = t { Some(s) } else { None }).collect()
}

type Unread = Vec<(String, Rect)>;

/// The scales stated by the word "Scale", and the labels of that name without one.
fn labelled(phrases: &[Phrase]) -> Result<(Vec<Statement>, Unread), Reason> {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    let mut labels = 0usize;
    for (i, phrase) in phrases.iter().enumerate() {
        for (k, token) in phrase.tokens.iter().enumerate().filter(|(_, t)| t.tok == Tok::Scale) {
            labels = labels.saturating_add(1);
            if labels > MAX_LABELS {
                return Err(Reason::Unclear { words: quote(&phrase.words_of(&[*token])) });
            }
            match at_label(phrases, i, k) {
                Some(Label::States(s)) => out.push(s),
                Some(Label::Unread(words, at)) => unread.push((words, at)),
                Some(Label::Word) | None => {}
            }
        }
    }
    Ok((out, unread))
}

/// What label `k` of phrase `i` says: after it, before it, or in the phrases beside and under it.
fn at_label(phrases: &[Phrase], i: usize, k: usize) -> Option<Label> {
    let phrase = phrases.get(i)?;
    let (before, after) = (phrase.tokens.get(..k)?, phrase.tokens.get(k.saturating_add(1)..)?);
    let rest = lead(after);
    let to_end = rest.len() == after.len();
    let is_word = |t: &Token| t.tok == Tok::Word && !is_heading(&phrase.words_of(&[*t]));
    let title = before.iter().any(is_word).then(|| quote(&phrase.words_of(before)));
    if states_scale(rest) {
        let own = phrase.tokens.get(k..=k.saturating_add(rest.len()))?;
        let mut out = Statement::new(Tie::Label, phrase.words_of(own), rest, phrase);
        // The rest of this cell, up to the next label.
        let more = after.get(rest.len()..).unwrap_or_default();
        let more = more.split(|t| t.tok == Tok::Scale).next().unwrap_or_default();
        if more.iter().any(|t| matches!(t.tok, Tok::Ratio { slash: false, .. } | Tok::Varies)) {
            out.words = phrase.words_of(phrase.tokens.get(k..)?);
            out.toks.push(Tok::Bad);
        }
        let next = more.first().filter(|t| is_word(t)).map(|_| quote(&phrase.words_of(more)));
        out.beside = title.or(next);
        let mut parts = Vec::new();
        if to_end {
            follow(phrases, i, &mut parts);
        }
        add_parts(phrases, &parts, &mut out);
        return Some(Label::States(out));
    }
    // "1:100 scale"
    let from = before.iter().rposition(|t| matches!(t.tok, Tok::Word | Tok::Scale)).map_or(0, |at| at.saturating_add(1));
    let ahead = before.get(from..).unwrap_or_default();
    if to_end && states_scale(ahead) {
        let own: Vec<Token> = ahead.iter().chain(rest).copied().collect();
        let mut out = Statement::new(Tie::Label, phrase.words_of(phrase.tokens.get(from..)?), &own, phrase);
        out.beside = title;
        return Some(Label::States(out));
    }
    let token = phrase.tokens.get(k)?;
    let sentence = before.iter().filter(|t| t.tok == Tok::Word).count() > 3;
    // Two headings close together: the value can only be under this one.
    let next_heading = after.get(rest.len()).is_some_and(|t| t.tok == Tok::Apart || is_heading(&phrase.words_of(&[*t])));
    if sentence || (!to_end && !next_heading) {
        // "Scale: see drawing" is a label too, "Scale amended" is a note.
        let says_more = title.is_none() && phrase.chars.get(token.to) == Some(&':');
        return Some(if says_more { Label::Unread(quote(&phrase.text()), phrase.on_page) } else { Label::Word });
    }
    let left = *phrase.starts.get(token.from)?;
    let right = if to_end { phrase.rect[2] } else { *phrase.starts.get(token.to)? };
    let label = [left, phrase.rect[1], right, phrase.rect[3]];
    let beside = to_end.then(|| nearest_beside(phrases, i, label, BESIDE)).flatten();
    let under = nearest_under(phrases, i, label);
    let mut parts = Vec::new();
    for value in [beside, under].into_iter().flatten() {
        if phrases.get(value).is_some_and(|p| says_first(&p.tokens))
            && !parts.contains(&value)
            && !(stands_apart(phrases, value, i) && another_labels(phrases, value, i))
        {
            parts.push(value);
            if phrases.get(value).is_some_and(Phrase::states) {
                follow(phrases, value, &mut parts);
            }
        }
    }
    let mut out = Statement::new(Tie::Label, String::new(), &[], phrase);
    out.label_sizes = sizes_in(rest.iter().map(|t| t.tok));
    out.beside = title.clone();
    add_parts(phrases, &parts, &mut out);
    if out.toks.iter().any(|t| matches!(t, Tok::Ratio { .. } | Tok::Varies | Tok::Bad)) {
        return Some(Label::States(out));
    }
    if title.is_some() || phrase.text().to_lowercase().contains("bar") {
        return Some(Label::Word);
    }
    // What stands there instead, unless it is the next cell's heading.
    let there = [under, beside].into_iter().flatten().filter_map(|v| phrases.get(v)).find(|p| !names_a_cell(p) && !p.states());
    let words = there.map(|p| quote(&p.text())).unwrap_or_default();
    Some(Label::Unread(words, phrase.on_page))
}

/// Whether a phrase says what the one after it is: a heading of a title block, or "Fall".
fn names_a_cell(phrase: &Phrase) -> bool {
    let words = lower_words(&phrase.text());
    phrase.tokens.iter().any(|t| t.tok == Tok::Scale)
        || (words.len() <= 3 && words.first().is_some_and(|w| is_heading(w) || SLOPES.contains(&w.as_str())))
}

/// Whether phrase `value` is the value of another heading than `label`: one before it on its line, or right over it.
fn another_labels(phrases: &[Phrase], value: usize, label: usize) -> bool {
    let tied = phrases.get(value).and_then(|p| p.tokens.first()).is_some_and(|t| t.tok == Tok::At);
    let named = |at: Option<usize>| at.filter(|at| *at != label).and_then(|at| phrases.get(at)).is_some_and(names_a_cell);
    !tied && (named(nearest_left(phrases, value)) || named(nearest_above(phrases, value)))
}

/// Whether something stands nearer to `value` than `label`, both on its line and over it.
fn stands_apart(phrases: &[Phrase], value: usize, label: usize) -> bool {
    nearest_left(phrases, value) != Some(label) && nearest_above(phrases, value) != Some(label)
}

/// Whether a phrase beside a label starts by saying something about a scale.
fn says_first(tokens: &[Token]) -> bool {
    lead(tokens).iter().any(|t| says(t.tok))
}

fn add_parts(phrases: &[Phrase], parts: &[usize], out: &mut Statement) {
    for phrase in parts.iter().filter_map(|i| phrases.get(*i)) {
        let own = lead(&phrase.tokens);
        // Other words after a ratio ("1:80 fall") make it one that is not certainly the scale.
        let rest = phrase.tokens.get(own.len()..).unwrap_or_default();
        let next_cell = rest.first().is_none_or(|t| t.tok == Tok::Apart) && !rest.iter().any(|t| matches!(t.tok, Tok::Ratio { slash: false, .. }));
        let mixed = !next_cell && own.iter().any(|t| matches!(t.tok, Tok::Ratio { .. }));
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
            && let Some(next) = nearest_beside(phrases, at, rect, NEXT).filter(|n| goes_on(phrases, at, *n, parts))
        {
            parts.push(next);
            at = next;
        }
        row = phrases
            .get(start)
            .and_then(|p| nearest_under(phrases, start, p.rect))
            .filter(|n| parts.len() < MAX_PARTS && goes_on(phrases, start, *n, parts));
        parts.extend(row);
    }
}

/// Whether phrase `next` goes on with the scale that phrase `from` states, and is not another cell.
fn goes_on(phrases: &[Phrase], from: usize, next: usize, parts: &[usize]) -> bool {
    let (Some(before), Some(phrase)) = (phrases.get(from), phrases.get(next)) else { return false };
    let has = |f: fn(Tok) -> bool| phrase.tokens.iter().any(|t| f(t.tok));
    let bracket = phrase.chars.first().is_some_and(|c| matches!(c, '(' | '['));
    let tied = bracket || has(|t| matches!(t, Tok::At | Tok::SizeWord)) || before.tokens.last().is_some_and(|t| t.tok == Tok::At);
    // "A3" alone is a status or a revision as often as a paper size, and "1/20" a sheet's number.
    let whole = has(|t| matches!(t, Tok::Ratio { slash: false, .. } | Tok::Varies | Tok::Bad | Tok::NotToScale));
    !parts.contains(&next) && phrase.states() && (tied || (whole && !another_labels(phrases, next, from)))
}

/// The phrase nearest to the left of phrase `own`, on its line.
fn nearest_left(phrases: &[Phrase], own: usize) -> Option<usize> {
    nearest_left_within(phrases, own, BESIDE)
}

fn nearest_left_within(phrases: &[Phrase], own: usize, reach: f64) -> Option<usize> {
    let to = phrases.get(own)?;
    let gap = |p: &Phrase| to.rect[0] - p.rect[2];
    let near = |(i, p): &(usize, &Phrase)| {
        let height = p.height.max(to.height);
        let level = (p.rect[1].midpoint(p.rect[3]) - to.rect[1].midpoint(to.rect[3])).abs() <= 0.6 * height;
        *i != own && p.turn == to.turn && level && (-0.2 * height..=reach * height).contains(&gap(p))
    };
    phrases.iter().enumerate().filter(near).min_by(|a, b| gap(a.1).total_cmp(&gap(b.1))).map(|(i, _)| i)
}

/// The phrase right over phrase `own`.
fn nearest_above(phrases: &[Phrase], own: usize) -> Option<usize> {
    let to = phrases.get(own)?;
    let away = |p: &Phrase| (to.rect[1] - p.rect[3]).max(0.0) * 4.0 + (p.rect[0] - to.rect[0]).abs();
    let near = |(i, p): &(usize, &Phrase)| {
        let height = p.height.max(to.height);
        let above = to.rect[1].midpoint(to.rect[3]) - p.rect[1].midpoint(p.rect[3]) > 0.6 * height && to.rect[1] - p.rect[3] <= UNDER * height;
        let in_line = p.rect[0] <= to.rect[2] && p.rect[2] >= to.rect[0] || (p.rect[0] - to.rect[0]).abs() <= 2.0 * height;
        *i != own && p.turn == to.turn && above && in_line
    };
    phrases.iter().enumerate().filter(near).min_by(|a, b| away(a.1).total_cmp(&away(b.1))).map(|(i, _)| i)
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

/// A scale given with its paper size, which no gradient or mix is: "1:50 @ A1", or in a view's title "Ground floor 1:50 @ A1".
fn with_size(phrase: &Phrase) -> Option<Statement> {
    if phrase.tokens.iter().any(|t| t.tok == Tok::Scale) {
        return None;
    }
    let whole = phrase.states();
    let run = phrase.tokens.split(|t| matches!(t.tok, Tok::Word | Tok::Apart)).find(|run| {
        let has = |f: fn(Tok) -> bool| run.iter().any(|t| f(t.tok));
        has(|t| matches!(t, Tok::Ratio { .. })) && has(|t| matches!(t, Tok::Size(_))) && (whole || has(|t| t == Tok::At))
    })?;
    Some(Statement::new(if whole { Tie::Cell } else { Tie::View }, phrase.words_of(run), run, phrase))
}

fn is_heading(word: &str) -> bool {
    let word = word.to_lowercase();
    HEADINGS.contains(&word.as_str())
}

/// The headings of a sheet, and so where its title block is.
struct Block {
    size: [f64; 2],
    headings: Vec<(String, Rect)>,
}

impl Block {
    fn of(phrases: &[Phrase], size: [f64; 2]) -> Self {
        let mut headings: Vec<(String, Rect)> = Vec::new();
        for phrase in phrases {
            let words = lower_words(&phrase.text());
            if words.len() < 5 {
                headings.extend(words.into_iter().filter(|w| is_heading(w)).map(|w| (w, phrase.on_page)));
            }
        }
        Block { size, headings }
    }

    /// Whether `at` is in the title block: down the right or along the bottom, with headings round it; `labelled` with
    /// "Scale", which is one of them.
    fn near(&self, at: &Rect, labelled: bool) -> bool {
        let (x, y) = (at[0].midpoint(at[2]), at[1].midpoint(at[3]));
        let mut near: Vec<&str> = self.round(at).map(|(w, _)| w.as_str()).collect();
        near.sort_unstable();
        near.dedup();
        near.iter().any(|w| OWN_HEADINGS.contains(w))
            && (x > 0.6 * self.size[0] || y > 0.75 * self.size[1])
            && near.len().saturating_add(usize::from(labelled)) >= BLOCK_HEADINGS
    }

    fn round<'a>(&'a self, at: &'a Rect) -> impl Iterator<Item = &'a (String, Rect)> {
        let reach = BLOCK_REACH * self.size[0].min(self.size[1]);
        // A strip along the bottom of a small sheet is one row of wide cells.
        let level = move |r: &Rect| (at[1] - r[3]).max(r[1] - at[3]) <= 0.1 * reach && at[1].min(r[1]) > 0.75 * self.size[1];
        self.headings.iter().filter(move |(_, r)| apart(r, at) <= if level(r) { 2.5 * reach } else { reach })
    }

    /// Whether `at`, with letters `height` high, is among the headings and not beside the block.
    fn holds(&self, at: &Rect, height: f64, labelled: bool) -> bool {
        let mut all = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        self.round(at).for_each(|(_, r)| grow(&mut all, r));
        self.near(at, labelled) && inside(&all, at, CELL_EDGE * height)
    }

    /// Whether `at`, with letters `height` high, is the next heading in a row of them.
    fn in_row(&self, at: &Rect, height: f64) -> bool {
        let level = |r: &Rect| (at[1].midpoint(at[3]) - r[1].midpoint(r[3])).abs() <= 0.3 * height;
        let mut all = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        self.round(at).for_each(|(_, r)| grow(&mut all, r));
        self.round(at).any(|(_, r)| level(r)) && inside(&all, at, BESIDE * height)
    }
}

/// Whether `b` is in `a` made larger by `edge`.
fn inside(a: &Rect, b: &Rect, edge: f64) -> bool {
    b[0] >= a[0] - edge && b[1] >= a[1] - edge && b[2] <= a[2] + edge && b[3] <= a[3] + edge
}

/// Ratios, or words for no one scale, alone in a cell of the title block.
fn in_title_block(phrases: &[Phrase], block: &Block) -> Vec<Statement> {
    let alone = |p: &&Phrase| p.states() && p.tokens.iter().any(|t| matches!(t.tok, Tok::Ratio { slash: false, .. } | Tok::Varies));
    phrases
        .iter()
        .filter(alone)
        .take(MAX_LABELS)
        .filter(|p| block.holds(&p.on_page, p.height, false))
        .map(|p| Statement::new(Tie::Cell, p.text().trim().to_owned(), &p.tokens, p))
        .collect()
}

/// How far two boxes are apart, along the page or across it, whichever is more.
fn apart(a: &Rect, b: &Rect) -> f64 {
    let along = (a[0] - b[2]).max(b[0] - a[2]);
    let across = (a[1] - b[3]).max(b[1] - a[3]);
    along.max(across).max(0.0)
}

/// The scales of each statement and their sizes, or why they can't be told.
fn pairs_of(stated: &[Statement]) -> Result<Vec<Vec<Pair>>, Reason> {
    let mut out = Vec::new();
    for s in stated {
        let words = || quote(&s.words);
        if s.toks.contains(&Tok::Varies) {
            return Err(Reason::Varies { words: words() });
        }
        if s.toks.contains(&Tok::Bad) {
            return Err(Reason::Unclear { words: words() });
        }
        // "1:100 unless noted otherwise" leaves out too much; with its paper size it is the title block's.
        if s.toks.contains(&Tok::Unless) && s.label_sizes.is_empty() && !s.toks.iter().any(|t| matches!(t, Tok::Size(_))) {
            return Err(Reason::Varies { words: words() });
        }
        // Written with a stroke it needs its size, or the word "Scale" before it, to be a scale and not sheet 1 of 20.
        let stroke = s.toks.iter().any(|t| matches!(t, Tok::Ratio { slash: true, .. }));
        let sized = !s.label_sizes.is_empty() || s.toks.iter().any(|t| matches!(t, Tok::Size(_)));
        if stroke && !sized && !lower_words(&s.words).first().is_some_and(|w| w.starts_with("scale")) {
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
        out.push(pairs);
    }
    Ok(out)
}

/// Which scale goes with which size: "1:50 @ A1 / 1:100 @ A3", "A1 1:50 A3 1:100", "1:50/1:100 @ A1/A3". `None` when it
/// can't be told.
fn pair_up(toks: &[Tok]) -> Option<Vec<Pair>> {
    let parts: Vec<Tok> = toks.iter().copied().filter(|t| matches!(t, Tok::Ratio { .. } | Tok::Size(_))).collect();
    let ratios: Vec<f64> = parts.iter().filter_map(|t| if let Tok::Ratio { n, .. } = t { Some(*n) } else { None }).collect();
    let sizes = sizes_in(parts.iter().copied());
    // "1:100 @ A1 (half size @ A3)": two sizes down.
    if toks.contains(&Tok::Half) {
        return match (ratios.as_slice(), sizes.as_slice()) {
            ([n], [on, half]) if *half == on.saturating_add(2) => Some(vec![(*n, Some(*on))]),
            _ => None,
        };
    }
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
fn for_size(groups: &[Vec<Pair>], stated: &[Statement], size: [f64; 2]) -> Found {
    let pairs = groups.concat();
    let sized: Vec<(f64, u8)> = pairs.iter().filter_map(|(n, s)| s.map(|s| (*n, s))).collect();
    let &(first, _) = sized.first()?;
    let Some(page) = paper_of(size) else { return Some(Err(page_size_reason(words_for(stated, first), size))) };
    let mut all: Vec<f64> = Vec::new();
    pairs.iter().for_each(|(n, _)| push_new(&mut all, *n));
    // Two scales for one size are two scales on the sheet.
    if sized.iter().any(|(n, s)| sized.iter().any(|(m, t)| s == t && !same(*n, *m))) {
        return Some(Err(competing(&all)));
    }
    // What each statement comes to on this page. One statement may give two prints two scales, but two statements in
    // different places have to say the same.
    let mut here: Option<(f64, u8)> = None;
    for group in groups {
        let sized = || group.iter().filter_map(|(n, s)| s.map(|s| (*n, s)));
        let Some(first) = sized().next() else { continue };
        let on_page = |(n, s): (f64, u8)| moved(n, s, page);
        let agree = |a: (f64, u8), b: (f64, u8)| (on_page(a) - on_page(b)).abs() <= ROUNDING * on_page(b);
        let own = sized().find(|(_, s)| *s == page);
        if own.is_none() && sized().any(|one| !agree(one, first)) || here.is_some_and(|other| !agree(own.unwrap_or(first), other)) {
            return Some(Err(competing(&all)));
        }
        // The one for this page's own size needs no working out.
        if here.is_none_or(|(_, s)| s != page && own.is_some()) {
            here = own.or(Some(first));
        }
    }
    let (n, on) = here?;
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
        doubts: vec![],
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
            None => None,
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
        // Nothing shows whether this is the sheet as it was drawn.
        (None, None) => return Some(Err(Reason::OddPage { words, width: size[0] * 25.4 / 72.0, height: size[1] * 25.4 / 72.0 })),
        (None, _) => n,
    };
    Some(Ok(Suggestion { ratio, stated: n, words, drawn_on, page_size, passed_over: vec![], doubts: vec![] }))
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
        } else if stated.iter().any(|s| apart(&s.on_page, &phrase.on_page) <= reach) && !is_code(phrases, i) {
            loose.extend(sizes);
        }
    }
    (named, loose)
}

/// Whether phrase `at` is what a heading that names no paper says, such as the status or the revision: "A1" to "A4" too.
fn is_code(phrases: &[Phrase], at: usize) -> bool {
    [nearest_above(phrases, at), nearest_left(phrases, at)]
        .into_iter()
        .flatten()
        .filter_map(|p| phrases.get(p))
        .any(|p| names_a_cell(p) && !has_word(p, &["scale", "sheet", "drawing", "paper", "size"]))
}
