//! Four people send marked-up copies round, mark them up further, change and delete comments, and
//! merge each other's copies in any order, some with colours. Every version of a comment is
//! labelled, so that one that is lost or doubled shows, whatever the merge knew of it.

use std::collections::{HashMap, HashSet};

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};

use super::{given_colours, merge_comments, note_colour, on_page, saved, sheet};

/// The version a comment is of, which a merge copies but never reads.
const LABEL: &[u8] = b"XVersion";
const PEOPLE: [&str; 4] = ["Ana", "Ben", "Cat", "Dan"];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len() as u64) as usize]
    }
    fn shade(&mut self) -> f64 {
        self.below(1000) as f64 / 1000.0
    }
}

fn words(text: &str) -> Object {
    Object::String(PdfString::text(text))
}

fn numbers(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|v| Object::Real(*v)).collect())
}

/// What is known of each version: the one it was made from, and the one it answers.
#[derive(Default)]
struct Versions {
    from: Vec<Option<usize>>,
    answers: Vec<Option<usize>>,
    log: Vec<String>,
    /// Whether every comment has a name and a date, as this app's own have.
    named: bool,
}

impl Versions {
    fn add(&mut self, from: Option<usize>, answers: Option<usize>) -> usize {
        self.from.push(from);
        self.answers.push(answers);
        self.from.len() - 1
    }

    fn comes_from(&self, mut version: usize, older: usize) -> bool {
        while let Some(from) = self.from[version] {
            if from == older {
                return true;
            }
            version = from;
        }
        false
    }

    fn date(rng: &mut Rng) -> Object {
        words(&format!("D:202611{:02}{:02}{:02}{:02}Z", 1 + rng.below(28), rng.below(24), rng.below(60), rng.below(60)))
    }

    fn comment(&mut self, rng: &mut Rng, doc: &mut Document, who: &str, to: Option<(ObjRef, usize)>) {
        let version = self.add(None, to.map(|(_, v)| v));
        let mut d = Dict::new();
        let kind: &[u8] = if to.is_some() { b"Text" } else { rng.pick(&[b"Square".as_slice(), b"Text", b"Circle"]) };
        let (x, y) = (rng.below(200) as f64, rng.below(300) as f64);
        d.set(b"Subtype".to_vec(), Object::Name(kind.to_vec()));
        d.set(LABEL.to_vec(), Object::Int(version as i64));
        d.set(b"T".to_vec(), words(who));
        let said = [String::from("check"), String::from("ok"), format!("note {version}")];
        d.set(b"Contents".to_vec(), words(rng.pick(&said)));
        d.set(b"Rect".to_vec(), numbers(&[x, y, x + 30.0, y + 20.0]));
        d.set(b"C".to_vec(), numbers(&[rng.shade(), rng.shade(), rng.shade()]));
        if self.named || rng.chance(60) {
            d.set(b"NM".to_vec(), words(&format!("{:010}-{:010}", rng.below(1 << 30), version)));
        }
        if self.named || rng.chance(70) {
            d.set(b"M".to_vec(), Self::date(rng));
        }
        if self.named || rng.chance(50) {
            d.set(b"CreationDate".to_vec(), Self::date(rng));
        }
        if let Some((to, _)) = to {
            d.set(b"IRT".to_vec(), Object::Ref(to));
        }
        self.log.push(format!("{who} makes {version} {} answering {:?}", String::from_utf8_lossy(kind), to.map(|t| t.1)));
        let made = Object::Ref(doc.add(Object::Dict(d)));
        change_list(doc, |list| list.push(made));
    }

    /// `who` does one thing to their copy.
    fn act(&mut self, rng: &mut Rng, doc: &mut Document, who: &str) {
        let there: Vec<(ObjRef, usize)> = labels(doc).into_iter().map(|(r, v, _)| (r, v)).collect();
        let what = rng.below(100);
        if what < 40 || there.is_empty() {
            return self.comment(rng, doc, who, None);
        }
        let (at, version) = *rng.pick(&there);
        if what < 55 {
            return self.comment(rng, doc, who, Some((at, version)));
        }
        if what < 82 {
            let next = self.add(Some(version), self.answers[version]);
            let (kind, date) = (rng.below(3), (self.named || rng.chance(60)).then(|| Self::date(rng)));
            let colour = numbers(&[rng.shade(), rng.shade(), rng.shade()]);
            let (x, y) = (rng.below(200) as f64, rng.below(300) as f64);
            doc.update_dict(at, |d| {
                d.set(LABEL.to_vec(), Object::Int(next as i64));
                match kind {
                    0 => d.set(b"Contents".to_vec(), words(&format!("changed {next}"))),
                    1 => d.set(b"C".to_vec(), colour),
                    _ => d.set(b"Rect".to_vec(), numbers(&[x, y, x + 30.0, y + 20.0])),
                }
                if let Some(date) = date {
                    d.set(b"M".to_vec(), date);
                }
            })
            .expect("sets");
            self.log.push(format!("{who} changes {version} to {next}: {}", ["text", "colour", "place"][kind as usize]));
            return;
        }
        let mut dead = vec![at];
        while let Some((r, ..)) = labels(doc).iter().find(|(r, _, to)| !dead.contains(r) && to.is_some_and(|to| dead.contains(&to))) {
            dead.push(*r);
        }
        self.log.push(format!("{who} deletes {version} with {} answers", dead.len() - 1));
        change_list(doc, |list| list.retain(|o| o.as_ref().is_none_or(|r| !dead.contains(&r))));
    }
}

fn change_list(doc: &mut Document, change: impl FnOnce(&mut Vec<Object>)) {
    let page = super::walk(doc).expect("pages")[0].0;
    let mut list = super::entries(doc, page);
    change(&mut list);
    doc.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Array(list))).expect("sets");
}

/// Every comment with its version and what it answers.
fn labels(doc: &Document) -> Vec<(ObjRef, usize, Option<ObjRef>)> {
    let version = |d: &Dict| d.get(LABEL).and_then(Object::as_f64).map(|v| v as usize);
    on_page(doc, 0).iter().filter_map(|(r, d)| Some((*r, version(d)?, d.reference(b"IRT")))).collect()
}

fn count(doc: &Document) -> HashMap<usize, usize> {
    labels(doc).into_iter().fold(HashMap::new(), |mut all, (_, v, _)| {
        *all.entry(v).or_default() += 1;
        all
    })
}

/// Whether every comment of version `v` is an answer without a name to another comment that has no
/// name and no date it was made on.
fn answers_strangers(doc: &Document, v: usize) -> bool {
    let all: HashMap<ObjRef, Dict> = on_page(doc, 0).into_iter().collect();
    let to: Vec<ObjRef> = labels(doc).iter().filter(|(r, version, _)| *version == v && !all[r].contains(b"NM")).filter_map(|(.., to)| *to).collect();
    let different: HashSet<&ObjRef> = to.iter().collect();
    to.len() == count(doc)[&v] && different.len() == to.len() && to.iter().all(|to| !all[to].contains(b"NM") && !all[to].contains(b"CreationDate"))
}

/// Merge `copies` into `onto`, with a colour for each person when `colours`.
fn merge(onto: &Document, copies: &[Document], colours: bool) -> Document {
    let mut dst = onto.clone();
    let mut added = Vec::new();
    for copy in copies {
        added.extend(merge_comments(&mut dst, copy).expect("merges").added.into_iter().filter(|a| !a.reply));
    }
    if colours {
        let mut given: HashMap<String, [f64; 3]> = given_colours(&dst).into_iter().collect();
        for a in added {
            let next = 0.1 * (given.len() + 1) as f64;
            let colour = *given.entry(a.author).or_insert([next, 1.0 - next, 0.5]);
            let was = dst.dict(&Object::Ref(a.object)).expect("a dictionary");
            dst.update_dict(a.object, |d| d.set(b"C".to_vec(), numbers(&colour))).expect("sets");
            note_colour(&mut dst, a.object, colour, &was).expect("notes");
        }
    }
    saved(&dst)
}

/// What went wrong while copies went round as `seed` has it, with everything that was done.
fn circulate(seed: u64, named: bool) -> (Vec<String>, Vec<String>) {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5bd1_e995);
    let mut versions = Versions { named, ..Versions::default() };
    let mut wrong = Vec::new();
    let mut start = sheet(&[]);
    for _ in 0..3 {
        versions.comment(&mut rng, &mut start, "Owner", None);
    }
    let mut copies = vec![saved(&start); PEOPLE.len()];
    for round in 0..6 {
        for (copy, who) in copies.iter_mut().zip(PEOPLE) {
            for _ in 0..rng.below(4) {
                versions.act(&mut rng, copy, who);
            }
            *copy = saved(copy);
        }
        let onto = rng.below(4) as usize;
        let mut from: Vec<usize> = (0..4).filter(|i| *i != onto && rng.chance(60)).collect();
        if rng.chance(50) {
            from.reverse();
        }
        let colours = rng.chance(60);
        versions.log.push(format!("round {round}: {from:?} into {onto}, colours {colours}"));
        let all: Vec<Document> = from.iter().map(|i| copies[*i].clone()).collect();
        let after = merge(&copies[onto], &all, colours);
        let (before, now) = (count(&copies[onto]), count(&after));
        let theirs: Vec<HashMap<usize, usize>> = all.iter().map(count).collect();
        for (v, n) in &before {
            if now.get(v).copied().unwrap_or(0) < *n {
                wrong.push(format!("round {round}: {v} was here and is lost"));
            }
        }
        for (v, n) in &now {
            let most = theirs.iter().chain([&before]).filter_map(|c| c.get(v)).max().copied().unwrap_or(0);
            // Of a comment without a name or a date it was made on, nothing says that two versions are
            // one comment. Each comes with its answers, and one without a name comes with each.
            if *n > most && !answers_strangers(&after, *v) {
                wrong.push(format!("round {round}: {v} is there {n} times, and {most} in one copy at most"));
            }
        }
        for v in theirs.iter().flat_map(HashMap::keys) {
            if !now.contains_key(v) && !now.keys().any(|n| versions.comes_from(*n, *v)) {
                wrong.push(format!("round {round}: {v} of a copy did not come"));
            }
        }
        let label: HashMap<ObjRef, usize> = labels(&after).into_iter().map(|(r, v, _)| (r, v)).collect();
        for (_, v, to) in labels(&after) {
            let Some(want) = versions.answers[v] else { continue };
            let got = to.and_then(|to| label.get(&to)).copied();
            if !got.is_some_and(|got| got == want || versions.comes_from(got, want) || versions.comes_from(want, got)) {
                wrong.push(format!("round {round}: {v} answers {got:?} and was made for {want}"));
            }
        }
        copies[onto] = after;
    }
    (wrong, versions.log)
}

/// `named`: every comment has a name and dates, as this app gives them; else other programs left
/// some out.
#[test]
fn copies_that_go_round_lose_no_comment_and_double_none() {
    for named in [true, false] {
        for seed in 0..60 {
            let (wrong, log) = circulate(seed, named);
            assert!(wrong.is_empty(), "seed {seed}, named {named}: {wrong:#?}\n{}", log.join("\n"));
        }
    }
}
