//! Merge the comments of another copy of the same document into this one: what is new in the copy
//! is added, what is here already is not added twice, and a comment that says something else in the
//! copy is added beside the one here. Every comment of the copy ends up in one of those, or is
//! listed with why it could not be brought in.
//!
//! [`crate::import_comments`] and this share how a comment is copied; they differ in that an import
//! replaces the comment of the same name.

use std::collections::{HashMap, HashSet};

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString, XrefEntry};

use crate::comments::{COMMENTS, PageAnnots, irt_parent, place};
use crate::import::Copier;
use crate::{OrganizeError, walk};

mod identity;
use identity::{Art, Look, Origin, text};

/// The private entry a merge puts on what it adds: `/Key`, what the comment was in the copy it came
/// from, so that it is known again after it was given another colour here; `/NM`, its name there
/// when that was taken; `/Colour`, the colour of its person that it was given here; and `/Was` and
/// `/Given`, its colours before and after that.
pub const MERGED_FROM: &[u8] = b"PCMergedFrom";

/// How many comments of the same page, kind and words one is compared with. Past this it is taken
/// to be new, so nothing is lost.
const MAX_COMPARED: usize = 4096;
/// An `/NM` at least this long is taken to be unique, as a UUID is; a shorter one may be a number
/// that another program counted up.
const UNIQUE_NAME: usize = 16;
/// How much of a comment's text a listing shows.
const LISTED_CHARS: usize = 120;

/// Why a comment of a copy was not brought in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// This document has no page of that number.
    NoSuchPage,
    /// It is a status set on a comment that is not there, or on one that could not be brought in.
    AnswersNothing,
    /// A kind of comment that is not copied between documents, such as a redaction mark.
    Kind,
    /// It can't be read, and why.
    Unreadable(String),
}

/// A comment as a report names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// 0-based.
    pub page: usize,
    pub author: String,
    pub subtype: String,
    /// The start of its text.
    pub text: String,
}

/// One person's comments in a copy, and what became of them: `markups` is `added` and `duplicates`
/// and `refused` together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// `/T`; empty when the comments name nobody.
    pub name: String,
    /// Every comment, replies and statuses included.
    pub markups: usize,
    /// How many of them are replies or statuses.
    pub replies: usize,
    pub added: usize,
    /// How many of `added` are another version of a comment that was here, which is kept too.
    pub edited: usize,
    pub duplicates: usize,
    pub refused: usize,
}

/// A copy before it is merged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Survey {
    /// The copy's pages.
    pub pages: usize,
    /// The pages of the document it is merged into.
    pub own_pages: usize,
    /// The pages (0-based) whose size, or place on the sheet, is another in the copy.
    pub sizes_differ: Vec<usize>,
    /// The copy's file is damaged and was repaired to be read, or parts of it can't be: comments
    /// may be missing from it without a trace.
    pub damaged: bool,
    /// The pages (0-based) that have comments, in order.
    pub marked: Vec<usize>,
    pub people: Vec<Person>,
}

impl Survey {
    /// The copy may be of another drawing, or of another version of it.
    pub fn differs(&self) -> bool {
        self.pages != self.own_pages || !self.sizes_differ.is_empty()
    }
}

/// A comment that a merge added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// Its object in the copy; `None` when it is written inside the page's list.
    pub source: Option<ObjRef>,
    pub object: ObjRef,
    /// Whose it is: for a part of a group, whose the group is.
    pub author: String,
    /// It answers another comment, so it draws nothing of its own on the page.
    pub reply: bool,
    /// A part of a group that is counted with the group's first.
    pub part: bool,
}

/// What a merge did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub people: Vec<Person>,
    pub added: Vec<Added>,
    /// Those of the added that are another version of a comment that was here.
    pub edited: Vec<Listed>,
    pub refused: Vec<(Listed, Refusal)>,
    /// How many of the added lie outside the page, where nobody sees them.
    pub off_page: usize,
    /// How many of the added are on a layer that is hidden here.
    pub hidden: usize,
    /// How many of the added had an action, which can run code or open a file and was left out.
    pub actions_dropped: usize,
    /// The layers that came along, as this document had none of their name.
    pub new_layers: usize,
}

/// A comment as it is read, on either side.
struct Item {
    page: usize,
    entry: Object,
    dict: Dict,
    subtype: Vec<u8>,
    author: String,
    look: Look,
    origin: Origin,
    name: Option<String>,
    /// Another comment on the page has the name too, so it names nothing.
    repeated: bool,
    created: Option<String>,
    /// The comment it answers or, for a part of a group, the group's first.
    parent: Option<usize>,
    /// A part of a group (`/RT /Group`), which goes where the group goes.
    member: bool,
    /// The other parts of the group it is the first of.
    members: Vec<usize>,
    /// It answers something that is not among the comments.
    orphan: bool,
}

impl Item {
    /// It is of a kind that is merged.
    fn mergeable(&self) -> bool {
        COMMENTS.contains(&self.subtype.as_slice())
    }

    /// Whether both say and show the same, as far as `by` asks.
    fn same(&self, other: &Item, by: By) -> bool {
        let (a, b) = ((&self.look, &self.origin), (&other.look, &other.origin));
        self.subtype == other.subtype && if by == By::Shown { identity::same_as_shown(a, b) } else { identity::same_at_first(a, b) }
    }

    fn key(&self) -> u128 {
        identity::key(&self.look, &self.origin)
    }

    fn is_status(&self) -> bool {
        self.dict.contains(b"State") || self.dict.contains(b"StateModel")
    }

    fn listed(&self, doc: &Document) -> Listed {
        let said = text(doc, &self.dict, b"Contents").unwrap_or_default();
        Listed {
            page: self.page,
            author: self.author.clone(),
            subtype: String::from_utf8_lossy(&self.subtype).into_owned(),
            text: said.chars().take(LISTED_CHARS).map(|c| if c.is_control() { ' ' } else { c }).collect(),
        }
    }

    /// Its own name and the one it had in the copy it came from.
    fn names(&self) -> impl Iterator<Item = &String> {
        self.name.iter().chain(self.origin.name.iter())
    }

    fn shares_name(&self, other: &Item) -> bool {
        self.names().any(|n| other.names().any(|o| o == n))
    }

    /// Made at the same moment by the same person: the same comment, for a program that drops
    /// names.
    fn born_with(&self, other: &Item) -> bool {
        self.created.is_some() && self.created == other.created && self.subtype == other.subtype && self.author == other.author
    }
}

/// The comments of a document, page by page, linked to those they answer.
struct Book {
    items: Vec<Item>,
}

impl Book {
    fn read(doc: &Document, pages: impl Iterator<Item = (usize, Vec<Object>)>) -> Self {
        let mut items: Vec<Item> = Vec::new();
        let mut seen = HashSet::new();
        let mut at: HashMap<ObjRef, usize> = HashMap::new();
        let mut art = Art::default();
        for (page, entries) in pages {
            for entry in entries {
                // One listed twice is one comment.
                if entry.as_ref().is_some_and(|r| !seen.insert(r)) {
                    continue;
                }
                let held = doc.resolve(&entry);
                let unreadable = Dict::new();
                let dict = match held.as_dict() {
                    Some(dict) => dict,
                    // Listed but lost, or it can't be parsed: a comment for all anyone can tell.
                    None if entry.as_ref().is_some_and(|r| lost(doc, r)) => &unreadable,
                    None => continue,
                };
                let subtype = dict.get(b"Subtype").map(|s| doc.resolve(s)).and_then(|s| s.as_name().map(<[u8]>::to_vec)).unwrap_or_default();
                // What is damaged past knowing its kind counts when it says something.
                let damaged = dict.is_empty() || (subtype.is_empty() && dict.contains(b"Contents") && !dict.contains(b"FT"));
                if !damaged && !is_comment(&subtype) {
                    continue;
                }
                if let Some(r) = entry.as_ref() {
                    at.insert(r, items.len());
                }
                let look = Look::read(doc, dict, &subtype, &mut art);
                items.push(Item {
                    page,
                    origin: Origin::read(doc, dict, &look),
                    look,
                    author: text(doc, dict, b"T").unwrap_or_default(),
                    name: text(doc, dict, b"NM"),
                    created: text(doc, dict, b"CreationDate"),
                    dict: dict.clone(),
                    entry,
                    subtype,
                    repeated: false,
                    parent: None,
                    member: false,
                    members: Vec::new(),
                    orphan: false,
                });
            }
        }
        let mut names: HashMap<(usize, String), usize> = HashMap::new();
        for item in &items {
            if let Some(name) = &item.name {
                let count = names.entry((item.page, name.clone())).or_default();
                *count = count.saturating_add(1);
            }
        }
        let mut groups: Vec<(usize, usize)> = Vec::new();
        // The page of each that can be the first of a group. What a mark that isn't merged groups
        // are comments of their own.
        let places: Vec<Option<usize>> = items.iter().map(|i| (i.mergeable() && !i.is_status()).then_some(i.page)).collect();
        for (i, item) in items.iter_mut().enumerate() {
            item.repeated = item.name.as_ref().is_some_and(|n| names.get(&(item.page, n.clone())).is_some_and(|c| *c > 1));
            match irt_parent(doc, &item.dict) {
                // One that answers what the file no longer has names it all the same.
                None => item.orphan = item.dict.contains(b"IRT"),
                Some(to) => match to.and_then(|to| at.get(&to)).copied().filter(|p| *p != i) {
                    Some(p) => {
                        item.parent = Some(p);
                        let group = item.dict.get(b"RT").is_some_and(|v| doc.resolve(v).as_name() == Some(b"Group".as_slice()));
                        // A group is one page's; a part on another page is a comment of its own.
                        item.member = group && places.get(p) == Some(&Some(item.page));
                        if item.member {
                            groups.push((p, i));
                        }
                    }
                    None => item.orphan = true,
                },
            }
        }
        let mut book = Self { items };
        for (first, part) in groups {
            // A part of a part, or a loop, is read as an answer.
            if book.items.get(first).is_some_and(|f| f.member) {
                if let Some(item) = book.items.get_mut(part) {
                    item.member = false;
                }
                continue;
            }
            if let Some(f) = book.items.get_mut(first) {
                f.members.push(part);
            }
            let author = book.items.get(first).map(|f| f.author.clone()).unwrap_or_default();
            if let Some(item) = book.items.get_mut(part) {
                item.author = author;
            }
        }
        book
    }

    fn members(&self, item: &Item) -> impl Iterator<Item = &Item> {
        item.members.iter().filter_map(|m| self.items.get(*m))
    }

    /// The content of a comment and the parts of its group, as one number.
    fn key(&self, item: &Item) -> u128 {
        self.members(item).fold(item.key(), |key, m| key.rotate_left(1) ^ m.key())
    }

    /// Whether `item` answers a comment of a kind that is merged.
    fn answers(&self, item: &Item) -> bool {
        item.parent.and_then(|p| self.items.get(p)).is_some_and(Item::mergeable)
    }
}

/// Whether `r` leads to nothing in the file, or to what can't be parsed. An object the file says
/// was deleted, or is null, is not lost.
fn lost(doc: &Document, r: ObjRef) -> bool {
    match doc.xref_entry(r.num) {
        None => matches!(&*doc.get(r), Object::Null),
        Some(XrefEntry::Free { .. }) => false,
        Some(_) => doc.try_get(r.num).is_err(),
    }
}

/// Whether `subtype` is that of a comment, one that can be merged or not. Links, form fields,
/// pop-ups and the kinds that play or show something are not comments.
fn is_comment(subtype: &[u8]) -> bool {
    COMMENTS.contains(&subtype) || matches!(subtype, b"Redact" | b"Projection")
}

/// A page's `/Annots` entries.
fn entries(doc: &Document, page: ObjRef) -> Vec<Object> {
    let page = doc.get(page);
    let list = page.as_dict().and_then(|p| p.get(b"Annots")).map(|a| doc.resolve(a));
    list.and_then(|a| a.as_array().cloned()).unwrap_or_default()
}

fn read_all(doc: &Document, pages: &[(ObjRef, Dict)]) -> Book {
    let listed = |page: ObjRef| {
        let held = doc.get(page);
        let list = held.as_dict().and_then(|p| p.reference(b"Annots"));
        // A list that is lost reads as one comment that is: how many there were nobody can tell.
        list.filter(|r| lost(doc, *r)).map_or_else(|| entries(doc, page), |r| vec![Object::Ref(r)])
    };
    Book::read(doc, pages.iter().enumerate().map(|(i, (r, _))| (i, listed(*r))))
}

/// The people of `book` in the order they are met, and which of them each item is by.
fn people_of(book: &Book) -> (Vec<Person>, Vec<usize>) {
    let mut people: Vec<Person> = Vec::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    let mut by = Vec::with_capacity(book.items.len());
    for item in &book.items {
        let who = *known.entry(&item.author).or_insert_with(|| {
            people.push(Person { name: item.author.clone(), ..Person::default() });
            people.len().saturating_sub(1)
        });
        by.push(who);
        // A group is one comment, as in the Comments panel.
        if let Some(p) = people.get_mut(who).filter(|_| !item.member) {
            p.markups = p.markups.saturating_add(1);
            if book.answers(item) || (item.orphan && item.is_status()) {
                p.replies = p.replies.saturating_add(1);
            }
        }
    }
    (people, by)
}

/// The visible part of a page and the size of its unit.
fn sheet(doc: &Document, (obj, attrs): &(ObjRef, Dict)) -> ([f64; 4], f64) {
    let own = doc.get(*obj);
    let unit = own.as_dict().and_then(|d| d.get(b"UserUnit")).and_then(|u| doc.resolve(u).as_f64()).filter(|u| u.is_finite() && *u > 0.0);
    (pdfcraft_model::Page { obj: *obj, dict: attrs.clone() }.crop(doc), unit.unwrap_or(1.0))
}

/// Look at `src` before merging it into `dst`: whose comments it has, and whether its pages are the
/// same.
pub fn survey(dst: &Document, src: &Document) -> Result<Survey, OrganizeError> {
    let (own, theirs) = (walk(dst)?, walk(src)?);
    let differs = |(a, b): (&(ObjRef, Dict), &(ObjRef, Dict))| {
        let ((a, a_unit), (b, b_unit)) = (sheet(dst, a), sheet(src, b));
        a.iter().zip(&b).any(|(a, b)| (a - b).abs() > 1.0) || (a_unit - b_unit).abs() > 1e-6
    };
    let sizes_differ = own.iter().zip(&theirs).enumerate().filter(|(_, pair)| differs(*pair)).map(|(i, _)| i).collect();
    let book = read_all(src, &theirs);
    let people = people_of(&book).0;
    let mut marked: Vec<usize> = book.items.iter().map(|i| i.page).collect();
    marked.dedup();
    // Asked once all is read: what can't be is only known then.
    let damaged = src.structure_repaired() || !src.unreadable_objects().is_empty();
    Ok(Survey { pages: theirs.len(), own_pages: own.len(), sizes_differ, damaged, marked, people })
}

/// What the pages of a document draw, each as one number: the same for two pages that draw exactly
/// the same with the same pictures, their comments left aside.
pub struct Prints {
    pages: Vec<(ObjRef, Dict)>,
    known: HashMap<usize, Option<u128>>,
}

impl Prints {
    pub fn new(doc: &Document) -> Self {
        Self { pages: walk(doc).unwrap_or_default(), known: HashMap::new() }
    }

    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// `None` for a page that is empty or can't be read. `doc` is the document this was made of.
    pub fn of(&mut self, doc: &Document, page: usize) -> Option<u128> {
        if let Some(known) = self.known.get(&page) {
            return *known;
        }
        let (obj, attrs) = self.pages.get(page)?;
        let print = identity::page_print(doc, *obj, attrs);
        self.known.insert(page, print);
        print
    }
}

/// What becomes of a comment of the copy. The number is the comment here.
#[derive(Clone, Debug)]
enum Fate {
    Duplicate(usize),
    Edited(usize),
    New,
    Refused(Refusal),
}

/// The comments here, by what a comment of the copy can be known by.
struct Index {
    /// What each says and shows, by its number.
    content: Vec<u128>,
    names: HashMap<(usize, String), Vec<usize>>,
    keys: HashMap<(usize, u128), Vec<usize>>,
    words: HashMap<(usize, u128, (i64, i64)), Vec<usize>>,
    born: HashMap<(usize, String), Vec<usize>>,
}

impl Index {
    fn new(book: &Book) -> Self {
        let content = book.items.iter().map(|item| book.key(item)).collect();
        let mut index = Self { content, names: HashMap::new(), keys: HashMap::new(), words: HashMap::new(), born: HashMap::new() };
        for (i, item) in book.items.iter().enumerate().filter(|(_, i)| !i.member) {
            for name in item.names() {
                index.names.entry((item.page, name.clone())).or_default().push(i);
            }
            if let Some(key) = item.origin.key {
                index.keys.entry((item.page, key)).or_default().push(i);
            }
            index.words.entry((item.page, item.look.words_key(), item.look.cell())).or_default().push(i);
            if let Some(created) = &item.created {
                index.born.entry((item.page, created.clone())).or_default().push(i);
            }
        }
        index
    }

    fn named(&self, item: &Item) -> impl Iterator<Item = usize> {
        item.names().filter_map(|n| self.names.get(&(item.page, n.clone()))).flatten().copied()
    }

    /// Comments that may have the content of `item`, whose content is `key`.
    fn alike(&self, item: &Item, key: u128) -> impl Iterator<Item = usize> {
        let (x, y) = item.look.cell();
        let words = item.look.words_key();
        let near = (-1..=1).flat_map(move |dx| (-1..=1).map(move |dy| (x.saturating_add(dx), y.saturating_add(dy))));
        let by_words = near.filter_map(move |cell| self.words.get(&(item.page, words, cell))).flatten();
        self.keys.get(&(item.page, key)).into_iter().flatten().chain(by_words).copied()
    }
}

/// How sure the names make it that two comments are one.
#[derive(PartialEq)]
enum Names {
    Same,
    Different,
    Unknown,
}

/// What tells that a comment of the copy is one here, the strongest first.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// Their content, in the colours they had before any merge, is the same to the digit.
    Exact,
    /// The same, but for what another program rounds when it saves.
    First,
    /// They say the same, in the colours that either shows.
    Shown,
    /// The one here was merged from it and has been changed since.
    Since,
}

/// Decides the fate of every comment of a copy.
struct Match<'a> {
    here: &'a Book,
    copy: &'a Book,
    index: Index,
    /// The comments here that one of the copy is already known to be.
    claimed: HashSet<usize>,
    /// Those that one of the copy is known to be an earlier version of. The copy may have both.
    outdated: HashSet<usize>,
    fates: Vec<Option<Fate>>,
}

impl<'a> Match<'a> {
    fn names(&self, a: &Item, b: &Item) -> Names {
        if a.repeated || b.repeated || a.names().next().is_none() || b.names().next().is_none() {
            Names::Unknown
        } else if a.shares_name(b) {
            Names::Same
        } else {
            Names::Different
        }
    }

    /// Whether the comment `b` here says and shows what `a` of the copy does.
    fn same_content(&self, a: &Item, b: &Item, by: By) -> bool {
        a.same(b, by) && a.members.len() == b.members.len() && self.copy.members(a).zip(self.here.members(b)).all(|(a, b)| a.same(b, by))
    }

    /// Whether the comment `b` here, number `i`, is free to be `a`, whose content is `key`, `by`
    /// what tells it.
    fn is(&self, a: &Item, key: u128, (i, b): (usize, &Item), by: By) -> bool {
        match by {
            By::Exact => !self.claimed.contains(&i) && a.subtype == b.subtype && self.index.content.get(i) == Some(&key),
            By::First | By::Shown => !self.claimed.contains(&i) && self.same_content(a, b, by),
            // One that still says the same is not an earlier version, but another just like it.
            By::Since => !self.outdated.contains(&i) && b.origin.key == Some(key) && a.subtype == b.subtype && !self.same_content(a, b, By::Shown),
        }
    }

    /// Whether both answer the same comment, or none.
    fn same_parent(&self, a: &Item, b: &Item) -> bool {
        match (a.parent, b.parent) {
            // A comment of its own here may have been an answer to one that is gone.
            (None, None) => true,
            // What it answers doesn't come along, so it is a comment of its own here, unless the
            // same mark is here with its answers.
            (Some(a), b) if matches!(self.fates.get(a), Some(Some(Fate::Refused(_)))) => {
                let Some(b) = b.and_then(|b| self.here.items.get(b)) else { return b.is_none() };
                !b.mergeable() && self.copy.items.get(a).is_some_and(|a| a.same(b, By::Shown))
            }
            (Some(a), Some(b)) => {
                let Some(b_item) = self.here.items.get(b) else { return false };
                let it_is = |to: usize| to == b || self.here.items.get(to).is_some_and(|to| to.shares_name(b_item) || to.born_with(b_item));
                // One more version of it that comes along, as an answer to any of them is one to it.
                let version = || self.copy.items.get(a).is_some_and(|a| a.born_with(b_item));
                matches!(self.fates.get(a), Some(Some(Fate::Duplicate(to) | Fate::Edited(to))) if it_is(*to)) || version()
            }
            _ => false,
        }
    }

    /// The comment here that `a` is, or was. `sure`: only one of the same name.
    fn known(&self, a: &Item, key: u128, by: By, sure: bool) -> Option<usize> {
        let fits = |i: &usize| {
            let Some(b) = self.here.items.get(*i) else { return false };
            let told = match self.names(a, b) {
                Names::Same => true,
                _ if sure => false,
                Names::Unknown => self.same_parent(a, b),
                Names::Different => a.look.same_date(&b.look) && self.same_parent(a, b),
            };
            told && self.is(a, key, (*i, b), by)
        };
        if sure { self.index.named(a).take(MAX_COMPARED).find(fits) } else { self.index.alike(a, key).take(MAX_COMPARED).find(fits) }
    }

    /// The comment here that `a` is another version of.
    fn changed(&self, a: &Item) -> Option<usize> {
        let named = |i: &usize| {
            self.here.items.get(*i).is_some_and(|b| {
                self.names(a, b) == Names::Same
                    && (a.names().any(|n| n.len() >= UNIQUE_NAME && b.names().any(|o| o == n))
                        || (a.subtype == b.subtype && (a.author == b.author || a.born_with(b))))
            })
        };
        if let Some(i) = self.index.named(a).take(MAX_COMPARED).find(named) {
            return Some(i);
        }
        let created = a.created.clone()?;
        let mut born = self.index.born.get(&(a.page, created))?.iter().take(MAX_COMPARED).copied().filter(|i| {
            self.here.items.get(*i).is_some_and(|b| {
                !self.claimed.contains(i)
                    && !self.outdated.contains(i)
                    && self.names(a, b) == Names::Unknown
                    && a.born_with(b)
                    && self.copy.answers(a) == self.here.answers(b)
            })
        });
        // Two made in the same second can't be told apart.
        let only = born.next()?;
        born.next().is_none().then_some(only)
    }

    fn settle(&mut self, i: usize, fate: Fate) {
        let members: Vec<usize> = self.copy.items.get(i).map(|item| item.members.clone()).unwrap_or_default();
        for (n, m) in members.into_iter().enumerate() {
            let fate = match &fate {
                Fate::Duplicate(at) => Fate::Duplicate(self.here.items.get(*at).and_then(|h| h.members.get(n)).copied().unwrap_or(*at)),
                other => other.clone(),
            };
            if let Some(slot) = self.fates.get_mut(m)
                && slot.is_none()
            {
                *slot = Some(fate);
            }
        }
        if let Some(slot) = self.fates.get_mut(i) {
            *slot = Some(fate);
        }
    }

    /// Settle `level`, comments whose parents are settled. All are looked for by what tells the most
    /// before any is by less, and by name first, so one that is only like another, or an earlier
    /// version of it, can't take its place.
    fn level(&mut self, level: &[usize]) {
        let copy = self.copy;
        let mut open: Vec<(usize, &Item, u128)> = Vec::new();
        for &i in level {
            if self.fates.get(i).is_none_or(Option::is_some) {
                continue;
            }
            if let Some(item) = copy.items.get(i) {
                open.push((i, item, copy.key(item)));
            }
        }
        for by in [By::Exact, By::First, By::Shown, By::Since] {
            for sure in [true, false] {
                open.retain(|(i, item, key)| {
                    let Some(at) = self.known(item, *key, by, sure) else { return true };
                    if by == By::Since { &mut self.outdated } else { &mut self.claimed }.insert(at);
                    self.settle(*i, Fate::Duplicate(at));
                    false
                });
            }
        }
        for (i, item, _) in open {
            let fate = self.changed(item).map_or(Fate::New, Fate::Edited);
            self.settle(i, fate);
        }
    }

    fn run(mut self, pages: usize) -> Vec<Option<Fate>> {
        let mut answers: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut level = Vec::new();
        for (i, item) in self.copy.items.iter().enumerate() {
            let refusal = if item.page >= pages {
                Some(Refusal::NoSuchPage)
            } else if item.dict.is_empty() {
                Some(Refusal::Unreadable("it is damaged".into()))
            } else if item.subtype.is_empty() {
                Some(Refusal::Unreadable("it doesn't say what kind of comment it is".into()))
            } else if !item.mergeable() {
                Some(Refusal::Kind)
            } else if item.orphan && item.is_status() {
                Some(Refusal::AnswersNothing)
            } else {
                None
            };
            if let (Some(why), Some(slot)) = (refusal, self.fates.get_mut(i)) {
                *slot = Some(Fate::Refused(why));
            }
            match item.parent {
                Some(p) => answers.entry(p).or_default().push(i),
                None => level.push(i),
            }
        }
        while !level.is_empty() {
            self.level(&level);
            let next: Vec<usize> = level.iter().filter_map(|i| answers.remove(i)).flatten().collect();
            // A status goes only with its comment.
            for &i in &next {
                let gone = self.copy.items.get(i).is_some_and(|item| {
                    item.is_status() && item.parent.and_then(|p| self.fates.get(p)).is_some_and(|f| matches!(f, Some(Fate::Refused(_))))
                });
                if let Some(slot) = self.fates.get_mut(i).filter(|slot| gone && slot.is_none()) {
                    *slot = Some(Fate::Refused(Refusal::AnswersNothing));
                }
            }
            level = next;
        }
        // Answers that answer each other in a circle.
        let rest: Vec<usize> = self.fates.iter().enumerate().filter(|(_, f)| f.is_none()).map(|(i, _)| i).collect();
        self.level(&rest);
        self.fates
    }
}

/// The layers of `doc` by name; the first of several with one name.
fn layers(doc: &Document) -> HashMap<String, ObjRef> {
    let mut out = HashMap::new();
    let catalog = doc.root().map(|r| doc.get(r));
    let props = catalog.as_deref().and_then(Object::as_dict).and_then(|c| c.get(b"OCProperties")).map(|p| doc.resolve(p));
    let list = props.as_deref().and_then(Object::as_dict).and_then(|p| p.get(b"OCGs")).map(|l| doc.resolve(l));
    for r in list.as_deref().and_then(Object::as_array).into_iter().flatten().filter_map(Object::as_ref) {
        if let Some(name) = doc.get(r).as_dict().and_then(|g| crate::layer_name(doc, g)) {
            out.entry(name).or_insert(r);
        }
    }
    out
}

/// The layers of `doc` that are hidden when it is opened.
fn hidden_layers(doc: &Document) -> HashSet<ObjRef> {
    let catalog = doc.root().map(|r| doc.get(r));
    let props = catalog.as_deref().and_then(Object::as_dict).and_then(|c| c.get(b"OCProperties")).map(|p| doc.resolve(p));
    let Some(props) = props.as_deref().and_then(Object::as_dict) else { return HashSet::new() };
    let refs = |d: &Dict, key: &[u8]| -> HashSet<ObjRef> {
        let list = d.get(key).map(|l| doc.resolve(l));
        list.as_deref().and_then(Object::as_array).into_iter().flatten().filter_map(Object::as_ref).collect()
    };
    let config = props.get(b"D").map(|d| doc.resolve(d));
    let Some(config) = config.as_deref().and_then(Object::as_dict) else { return HashSet::new() };
    let mut hidden = refs(config, b"OFF");
    if config.get(b"BaseState").is_some_and(|b| doc.resolve(b).as_name() == Some(b"OFF".as_slice())) {
        let on = refs(config, b"ON");
        hidden.extend(refs(props, b"OCGs").difference(&on));
    }
    hidden
}

/// Whether the rectangle of `d` lies wholly outside `page`.
fn outside(doc: &Document, d: &Dict, page: [f64; 4]) -> bool {
    let rect = d.get(b"Rect").map(|r| doc.resolve(r));
    let rect: Vec<f64> = rect.as_deref().and_then(Object::as_array).into_iter().flatten().filter_map(|v| doc.resolve(v).as_f64()).collect();
    let [a, b, c, e] = rect[..] else { return false };
    a.max(c) < page[0] || a.min(c) > page[2] || b.max(e) < page[1] || b.min(e) > page[3]
}

/// Merge the comments of `src`, another copy of `dst`, into `dst`: each onto the page with the same
/// number, at the same place, with its author, dates, look, layer, pop-up and answers.
///
/// - One that is here already, unchanged, is not added again. It is known by its name (`/NM`) or,
///   where a program dropped or repeated names, by what it says and shows.
/// - One that is here but says or shows something else is added beside it, under a new name.
/// - A layer named like one here is that layer.
/// - An answer to a comment that is not in the copy becomes a comment of its own.
///
/// Links, form fields and signatures are not touched. When nothing was added `dst` may still differ
/// (comments written inside a page's list are made objects): discard it then.
pub fn merge_comments(dst: &mut Document, src: &Document) -> Result<Merged, OrganizeError> {
    let (to, from) = (walk(dst)?, walk(src)?);
    let copy = read_all(src, &from);
    let (mut people, by) = people_of(&copy);
    let used: HashSet<usize> = copy.items.iter().map(|i| i.page).collect();
    let mut lists: Vec<Option<PageAnnots>> = Vec::with_capacity(to.len());
    for (i, (page, _)) in to.iter().enumerate() {
        lists.push(used.contains(&i).then(|| PageAnnots::read(dst, *page)));
    }
    let here = Book::read(dst, lists.iter().enumerate().filter_map(|(i, l)| Some((i, l.as_ref()?.list.clone()))));
    let fates = vec![None; copy.items.len()];
    let fates = Match { here: &here, copy: &copy, index: Index::new(&here), claimed: HashSet::new(), outdated: HashSet::new(), fates }.run(to.len());

    let pages: Vec<(ObjRef, ObjRef)> = from.iter().zip(&to).map(|((s, _), (d, _))| (*s, *d)).collect();
    let mut copier = Copier::new(src, pages.iter().copied().collect(), pages.iter().copied().collect());
    copier.layers = Some(layers(dst));
    let mut names: HashSet<(usize, String)> = here.items.iter().filter_map(|i| Some((i.page, i.name.clone()?))).collect();
    // The names the copy's comments keep are not free for others.
    let kept = copy.items.iter().zip(&fates).filter(|(i, f)| !i.repeated && matches!(f, Some(Fate::New)));
    let wanted: HashSet<(usize, String)> = kept.filter_map(|(i, _)| Some((i.page, i.name.clone()?))).collect();
    let mut there = HashSet::new();
    let mut planned: Vec<(usize, ObjRef, Dict)> = Vec::new();
    // Which item each of `planned` is.
    let mut plan: Vec<usize> = Vec::new();
    let mut out = Merged::default();
    for (i, (item, fate)) in copy.items.iter().zip(&fates).enumerate() {
        match fate {
            Some(Fate::Duplicate(at)) => {
                if let (Some(r), Some(h)) = (item.entry.as_ref(), here.items.get(*at).and_then(|h| h.entry.as_ref())) {
                    copier.map.insert(r, h);
                    there.insert(r);
                }
            }
            Some(Fate::New | Fate::Edited(_)) => {
                let target = dst.add(Object::Null);
                if let Some(annots) = lists.get_mut(item.page).and_then(Option::as_mut) {
                    annots.push(target);
                }
                if let Some(r) = item.entry.as_ref() {
                    copier.map.insert(r, target);
                }
                planned.push((item.page, target, item.dict.clone()));
                plan.push(i);
            }
            _ => {}
        }
    }
    // One whose parent stays behind is a comment of its own.
    let answers = |item: &Item| item.parent.is_some_and(|p| !matches!(fates.get(p), Some(Some(Fate::Refused(_)))));
    for (&i, (page, _, dict)) in plan.iter().zip(planned.iter_mut()) {
        let Some(item) = copy.items.get(i) else { continue };
        let actions = [b"A".as_slice(), b"AA"].iter().filter(|k| dict.remove(k).is_some()).count();
        out.actions_dropped = out.actions_dropped.saturating_add(usize::from(actions > 0));
        if answers(item) {
            // Named directly, as an answer through a reference to a reference isn't followed.
            if let Some(p) = item.parent.and_then(|p| copy.items.get(p)).and_then(|p| p.entry.as_ref()) {
                dict.set(b"IRT".to_vec(), Object::Ref(p));
            }
        } else {
            dict.remove(b"IRT");
            dict.remove(b"RT");
        }
        let mut origin = Dict::new();
        let key = if item.member { item.key() } else { copy.key(item) };
        origin.set(b"Key".to_vec(), PdfString::literal(format!("{key:032x}").into_bytes()));
        if let Some(name) = &item.name {
            let known_as = item.origin.name.as_ref().unwrap_or(name);
            let free = !names.contains(&(*page, name.clone())) && (!item.repeated || !wanted.contains(&(*page, name.clone())));
            let named = if free { name.clone() } else { new_name(&names, &wanted, *page, name, key) };
            if !free || item.origin.name.is_some() {
                origin.set(b"NM".to_vec(), PdfString::text(known_as));
            }
            if !free {
                dict.set(b"NM".to_vec(), PdfString::text(&named));
            }
            names.insert((*page, named));
        }
        item.origin.carry(&mut origin);
        dict.set(MERGED_FROM.to_vec(), Object::Dict(origin));
    }
    let placed: Vec<(usize, ObjRef)> = planned.iter().map(|(page, target, _)| (*page, *target)).collect();
    let mut failed = Vec::new();
    place(dst, &mut copier, &pages, lists, planned, &there, Some(&mut failed))?;
    out.new_layers = copier.ocgs.len();
    let added: Vec<(ObjRef, &Item)> = plan.iter().zip(&placed).filter_map(|(i, (_, r))| Some((*r, copy.items.get(*i)?))).collect();
    order_statuses(dst, &to, &here, &added)?;
    let failed: HashMap<usize, String> = failed.into_iter().map(|(n, e)| (n, e.to_string())).collect();

    let count = |n: &mut usize| *n = n.saturating_add(1);
    let hidden = hidden_layers(dst);
    let mut came: HashMap<usize, (ObjRef, Option<&String>)> = HashMap::new();
    for (n, (&i, (_, target))) in plan.iter().zip(&placed).enumerate() {
        came.insert(i, (*target, failed.get(&n)));
    }
    // What became of one, to tell whether a part of a group shared the fate of its first.
    let outcome = |i: usize| (fates.get(i).and_then(Option::as_ref).map(std::mem::discriminant), came.get(&i).is_some_and(|(_, why)| why.is_some()));
    // By the comment they are, or are a part of.
    let (mut off_page, mut on_hidden) = (HashSet::new(), HashSet::new());
    for (i, (item, fate)) in copy.items.iter().zip(&fates).enumerate() {
        let Some(person) = by.get(i).and_then(|p| people.get_mut(*p)) else { continue };
        let first = item.parent.filter(|_| item.member);
        let part = first.is_some_and(|p| outcome(p) == outcome(i));
        if part && !matches!(fate, Some(Fate::New | Fate::Edited(_))) {
            continue;
        }
        if item.member && !part {
            count(&mut person.markups);
        }
        let refusal = match (fate, came.get(&i)) {
            (Some(Fate::Duplicate(_)), _) => {
                count(&mut person.duplicates);
                continue;
            }
            (Some(Fate::Refused(why)), _) => why.clone(),
            (_, Some((_, Some(why)))) => Refusal::Unreadable((*why).clone()),
            (_, None) => Refusal::Unreadable("it could not be placed".into()),
            (fate, Some((target, None))) => {
                if !part {
                    count(&mut person.added);
                    if matches!(fate, Some(Fate::Edited(_))) {
                        count(&mut person.edited);
                        out.edited.push(item.listed(src));
                    }
                }
                let reply = answers(item) && !item.member;
                out.added.push(Added { source: item.entry.as_ref(), object: *target, author: item.author.clone(), reply, part });
                let placed = dst.get(*target);
                if let Some(d) = placed.as_dict().filter(|_| !reply) {
                    let whole = first.unwrap_or(i);
                    if to.get(item.page).is_some_and(|page| outside(dst, d, sheet(dst, page).0)) {
                        off_page.insert(whole);
                    }
                    if d.reference(b"OC").is_some_and(|l| hidden.contains(&l)) {
                        on_hidden.insert(whole);
                    }
                }
                continue;
            }
        };
        if part {
            continue;
        }
        count(&mut person.refused);
        out.refused.push((item.listed(src), refusal));
    }
    (out.off_page, out.hidden) = (off_page.len(), on_hidden.len());
    out.people = people;
    Ok(out)
}

/// When a status was set, to the second: `D:20260301120000...`, without its time zone, which people
/// working on one drawing mostly share.
fn moment(doc: &Document, item: &Item) -> Option<String> {
    let date = text(doc, &item.dict, b"M").or_else(|| item.created.clone())?;
    let digits: String = date.trim_start_matches("D:").chars().take_while(char::is_ascii_digit).take(14).collect();
    (digits.len() >= 8).then_some(digits)
}

/// List each status in `added` before the first here that the same person set later: of several,
/// the last in the list is the one that holds, and a status from an old copy must not undo it.
fn order_statuses(dst: &mut Document, pages: &[(ObjRef, Dict)], here: &Book, added: &[(ObjRef, &Item)]) -> Result<(), OrganizeError> {
    let whose = |i: &Item| {
        (
            i.page,
            i.author.clone(),
            i.dict.name(b"StateModel").map(<[u8]>::to_vec).or_else(|| i.dict.get(b"StateModel").and_then(Object::as_string).map(|s| s.bytes.clone())),
        )
    };
    let mut set: HashMap<_, Vec<(String, ObjRef)>> = HashMap::new();
    for item in here.items.iter().filter(|i| i.is_status()) {
        if let (Some(at), Some(r)) = (moment(dst, item), item.entry.as_ref()) {
            set.entry(whose(item)).or_default().push((at, r));
        }
    }
    let mut before: HashMap<usize, HashMap<ObjRef, Vec<Object>>> = HashMap::new();
    let mut moved: HashSet<ObjRef> = HashSet::new();
    for (r, item) in added.iter().filter(|(r, i)| i.is_status() && !matches!(&*dst.get(*r), Object::Null)) {
        let Some(at) = moment(dst, item) else { continue };
        let Some((_, later)) = set.get(&whose(item)).and_then(|all| all.iter().find(|(other, _)| *other > at)) else { continue };
        before.entry(item.page).or_default().entry(*later).or_default().push(Object::Ref(*r));
        moved.insert(*r);
    }
    for (page, mut earlier) in before {
        let Some((page, _)) = pages.get(page) else { continue };
        let mut list = Vec::new();
        for entry in entries(dst, *page) {
            let Some(r) = entry.as_ref() else {
                list.push(entry);
                continue;
            };
            list.extend(earlier.remove(&r).unwrap_or_default());
            if !moved.contains(&r) {
                list.push(entry);
            }
        }
        dst.update_dict(*page, |p| p.set(b"Annots".to_vec(), Object::Array(list)))?;
    }
    Ok(())
}

/// A name for a comment whose own is taken: the same whenever the same comment is merged.
fn new_name(names: &HashSet<(usize, String)>, wanted: &HashSet<(usize, String)>, page: usize, name: &str, key: u128) -> String {
    let free = |n: &String| !names.contains(&(page, n.clone())) && !wanted.contains(&(page, n.clone()));
    let short: String = name.chars().take(200).collect();
    let first = format!("{short}-{:08x}", key & 0xffff_ffff);
    if free(&first) {
        return first;
    }
    (2_u64..).map(|n| format!("{first}-{n}")).find(free).unwrap_or(first)
}

/// The colour each person's comments were given in `doc` by earlier merges.
pub fn given_colours(doc: &Document) -> Vec<(String, [f64; 3])> {
    let mut out: Vec<(String, [f64; 3])> = Vec::new();
    let mut known = HashSet::new();
    for (page, _) in walk(doc).unwrap_or_default() {
        for entry in entries(doc, page) {
            let held = doc.resolve(&entry);
            let Some(d) = held.as_dict() else { continue };
            // A part of a group is given the colour of whoever the group is by.
            if d.contains(MERGED_FROM)
                && !d.contains(b"IRT")
                && let Some(colour) = d.get(MERGED_FROM).and_then(|o| doc.resolve(o).as_dict().and_then(|o| identity::given(doc, o)))
                && let author = text(doc, d, b"T").unwrap_or_default()
                && known.insert(author.clone())
            {
                out.push((author, colour));
            }
        }
    }
    out
}

/// Note on the merged comment `object` that it was given `colour`, its person's, once it has it.
/// `was` is the comment before: a copy that still has it in those colours is known by them, while
/// one where a person chose other colours is an edit.
pub fn note_colour(doc: &mut Document, object: ObjRef, colour: [f64; 3], was: &Dict) -> Result<(), OrganizeError> {
    let noted = doc.dict(&Object::Ref(object)).and_then(|d| identity::note_colour(doc, &d, was, colour));
    if let Some(origin) = noted {
        doc.update_dict(object, |d| d.set(MERGED_FROM.to_vec(), Object::Dict(origin)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
