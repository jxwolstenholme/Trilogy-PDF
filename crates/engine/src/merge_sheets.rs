//! Whether a marked-up copy shows the sheets of the drawing it is merged into. Page count and size
//! don't tell: copies whose pages were reordered, and other drawings of the set, share both.
//!
//! Only the pages that have comments are looked at, as only there a comment could land on the wrong
//! sheet. A page that draws exactly what the drawing's page draws is that page. One that draws
//! exactly what another page of the drawing does was moved. Else their text decides: a copy that
//! lacks more than a fifth of the drawing's words shows something else. Text a copy has besides,
//! as stamps and markups made part of the page give it, says nothing. Neither does a page without
//! text, such as a scan: then nothing is said, so that a good copy isn't called a wrong one.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pdfcraft_cos::{Document, SaveOptions, write_incremental};
use pdfcraft_organize::merge::Prints;
use pdfcraft_render::{PageRenderer, RenderConfig, text::TextFilter};

/// How many pages of a copy are looked at, and how many of the drawing one is compared with.
const MAX_PAGES: usize = 100;
/// How many different words of a page are compared, and the fewest a page is judged by.
const MAX_WORDS: usize = 2000;
const MIN_WORDS: usize = 3;
/// How much text of a page is searched for them, in characters.
const MAX_CHARS: usize = 400_000;

/// The pages (0-based) of a copy that don't look like those of the drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doubts {
    /// They show another page of the drawing.
    pub moved: Vec<usize>,
    /// Their text is not that of the drawing's page.
    pub other: Vec<usize>,
}

impl Doubts {
    pub fn is_empty(&self) -> bool {
        self.moved.is_empty() && self.other.is_empty()
    }
}

/// The different words of a page, and its letters and digits on end: programs part the same text
/// into words in their own ways.
struct Words {
    words: Vec<String>,
    all: String,
}

impl Words {
    fn of(text: &str) -> Self {
        let text: String = text.chars().take(MAX_CHARS).flat_map(char::to_lowercase).collect();
        let mut seen = HashSet::new();
        let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && seen.insert(*w)).take(MAX_WORDS).map(str::to_owned);
        Self { words: words.collect(), all: text.chars().filter(|c| c.is_alphanumeric()).collect() }
    }

    /// Whether `copy` shows something else than this. `None`: one of them has too little text.
    fn differs(&self, copy: &Self) -> Option<bool> {
        if self.words.len() < MIN_WORDS || copy.words.len() < MIN_WORDS {
            return None;
        }
        let missing = self.words.iter().filter(|w| !copy.all.contains(w.as_str())).count();
        Some(missing >= 2 && missing.saturating_mul(5) > self.words.len())
    }
}

/// A document's pages as they are compared, each read once and only when it is needed.
pub(crate) struct Sheets {
    doc: Document,
    password: Option<Arc<str>>,
    prints: Prints,
    renderer: Option<PageRenderer>,
    words: HashMap<usize, Option<Arc<Words>>>,
}

impl Sheets {
    pub(crate) fn new(doc: &Document, password: Option<&str>) -> Self {
        Self { doc: doc.clone(), password: password.map(Arc::from), prints: Prints::new(doc), renderer: None, words: HashMap::new() }
    }

    fn words(&mut self, page: usize) -> Option<Arc<Words>> {
        if let Some(known) = self.words.get(&page) {
            return known.clone();
        }
        let renderer = match &mut self.renderer {
            Some(renderer) => renderer,
            none => {
                let bytes = if self.doc.is_modified() {
                    Arc::new(write_incremental(&self.doc, &SaveOptions::default()).unwrap_or_default())
                } else {
                    self.doc.bytes().clone()
                };
                // What people wrote on the page is not what tells sheets apart.
                let config = RenderConfig { password: self.password.clone(), hide_comments: true, ..RenderConfig::default() };
                none.insert(PageRenderer::new(bytes, config))
            }
        };
        let words = renderer.filtered_text(page, TextFilter::default()).ok().map(|t| Arc::new(Words::of(&t.plain_text())));
        self.words.insert(page, words.clone());
        words
    }

    /// Which of `pages` of `copy` don't look like the page of the same number here.
    pub(crate) fn doubts(&mut self, copy: &mut Sheets, pages: &[usize]) -> Doubts {
        let mut out = Doubts::default();
        let count = self.prints.len();
        for &page in pages.iter().filter(|p| **p < count).take(MAX_PAGES) {
            let Some(theirs) = copy.prints.of(&copy.doc, page) else { continue };
            if self.prints.of(&self.doc, page) == Some(theirs) {
                continue;
            }
            let others = || (0..count).filter(|p| *p != page).take(MAX_PAGES);
            if others().any(|p| self.prints.of(&self.doc, p) == Some(theirs)) {
                out.moved.push(page);
                continue;
            }
            let (Some(own), Some(theirs)) = (self.words(page), copy.words(page)) else { continue };
            if own.differs(&theirs) != Some(true) {
                continue;
            }
            if others().any(|p| self.words(p).is_some_and(|own| own.differs(&theirs) == Some(false))) {
                out.moved.push(page);
            } else {
                out.other.push(page);
            }
        }
        out
    }
}
