//! Merge several people's marked-up copies of a drawing into one: their comments, measurements,
//! replies and statuses, as one undoable step.
//!
//! [`pdfcraft_organize::merge`] decides what of a copy is new, here already, or another version of
//! what is here, and adds it. This opens the copies, keeps measurement groups, gives each person a
//! colour when asked, and puts it all in the session. A preview is the same merge on a document
//! that is thrown away, so what it says is what a merge does.
//!
//! Like Enhance scanned file, the work is a job: [`Session::merge_job`] captures the document,
//! [`MergeJob::run`] merges anywhere (a worker thread), and [`Session::apply_merge`] makes the
//! result one undo step.

use std::collections::HashMap;
use std::sync::Arc;

use pdfcraft_annot::{Meta, Rgb};
use pdfcraft_cos::{Document, ObjRef, Object, SaveOptions, write_incremental};
use pdfcraft_organize::merge::{self, Added, Listed, Merged, Refusal};

use crate::edit::{EditCtx, check_permission};
use crate::merge_sheets::Sheets;
use crate::{DocId, Edit, EditError, Session, SignatureInfo, SignatureStatus, SourceProblem, TrustStore, guard, signatures_of};

pub use crate::merge_sheets::Doubts;
pub use pdfcraft_organize::merge::{Person, Survey};

/// How many copies one merge takes.
pub const MAX_COPIES: usize = 50;
/// How many bytes the files of one merge hold together, as they are all in memory at once.
pub const MAX_BYTES: usize = 1 << 30;
/// How many comments a report lists one by one; the counts cover them all.
pub const MAX_LISTED: usize = 200;

/// What is said when the copies are past [`MAX_BYTES`].
pub const TOO_LARGE: &str = "the marked-up copies are larger than 1 GB together: merge a few at a time";

/// Colours that are easy to tell apart on a white sheet, given out in this order.
const COLOURS: [Rgb; 10] = [
    [0.84, 0.10, 0.11],
    [0.12, 0.35, 0.86],
    [0.05, 0.53, 0.20],
    [0.60, 0.18, 0.76],
    [0.90, 0.45, 0.00],
    [0.00, 0.52, 0.58],
    [0.80, 0.10, 0.52],
    [0.50, 0.33, 0.12],
    [0.32, 0.44, 0.00],
    [0.27, 0.27, 0.52],
];

/// Where a marked-up copy comes from.
#[derive(Clone)]
pub enum CopySource {
    /// A PDF file's bytes, and the password that opens it if it needs one.
    File { bytes: Arc<Vec<u8>>, password: Option<String> },
    /// A file that could not be read, and why, so that a report names it with the others.
    Unread(String),
    /// A document as it is open now, with the changes not saved yet, and the password it was
    /// opened with.
    Open(Arc<Document>, Option<String>),
}

/// The same open document is the same source; its contents are not compared.
impl PartialEq for CopySource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File { bytes: a, password: p }, Self::File { bytes: b, password: q }) => p == q && (Arc::ptr_eq(a, b) || a == b),
            (Self::Unread(a), Self::Unread(b)) => a == b,
            (Self::Open(a, _), Self::Open(b, _)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A marked-up copy to merge.
#[derive(Clone, PartialEq)]
pub struct MarkupCopy {
    pub name: String,
    pub source: CopySource,
    /// Merge it even when its pages are not those of the drawing ([`Survey::differs`]).
    pub even_if_different: bool,
}

/// Says nothing of the file's contents or its password.
impl std::fmt::Debug for MarkupCopy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarkupCopy").field("name", &self.name).field("even_if_different", &self.even_if_different).finish_non_exhaustive()
    }
}

impl MarkupCopy {
    pub fn file(name: impl Into<String>, bytes: Arc<Vec<u8>>) -> Self {
        Self { name: name.into(), source: CopySource::File { bytes, password: None }, even_if_different: false }
    }

    fn password(&self) -> Option<&str> {
        match &self.source {
            CopySource::File { password, .. } | CopySource::Open(_, password) => password.as_deref(),
            CopySource::Unread(_) => None,
        }
    }

    fn open(&self) -> Result<Document, SourceProblem> {
        let (bytes, password) = match &self.source {
            CopySource::Open(doc, _) => return Ok((**doc).clone()),
            CopySource::Unread(why) => return Err(SourceProblem::Unreadable(why.clone())),
            CopySource::File { bytes, password } => (bytes, password.as_deref()),
        };
        match guard(|| Document::open_with_password(bytes.clone(), password)) {
            Ok(Ok(doc)) => Ok(doc),
            Ok(Err(pdfcraft_cos::CosError::NeedsPassword)) => Err(SourceProblem::Password),
            Ok(Err(pdfcraft_cos::CosError::WrongPassword)) => Err(SourceProblem::WrongPassword),
            Ok(Err(e)) => Err(SourceProblem::Unreadable(e.to_string())),
            Err(_) => Err(SourceProblem::Unreadable("the file could not be read".into())),
        }
    }
}

/// The copies to merge, and how.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeRequest {
    pub copies: Vec<MarkupCopy>,
    /// Give what is merged a colour for each person.
    pub colours: bool,
}

/// What became of one copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopyOutcome {
    /// Its comments were merged.
    Merged,
    /// Its pages are not those of the drawing, and nobody said to merge it all the same: nothing of
    /// it was.
    HeldBack,
    /// It can't be read, and why.
    Unusable(String),
}

/// One copy in a report. For a copy held back, `people` says whose comments it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyReport {
    pub name: String,
    pub outcome: CopyOutcome,
    pub survey: Survey,
    /// Pages with comments that show something else than the drawing's. They are merged all the
    /// same: a new issue of the drawing can look like that too.
    pub doubts: Doubts,
    pub people: Vec<Person>,
}

/// The colour a person's merged comments were given.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonColour {
    /// Empty for comments that name nobody.
    pub name: String,
    pub colour: Rgb,
    pub recoloured: usize,
    /// How many keep their own colour because they can't be drawn again, such as stamps.
    pub kept: usize,
}

/// A comment a report lists, and the copy it is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub copy: String,
    /// 0-based.
    pub page: usize,
    pub author: String,
    pub kind: String,
    pub text: String,
    /// Why it could not be brought in; empty for one that was.
    pub why: String,
}

/// What a merge did, or would do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeReport {
    pub copies: Vec<CopyReport>,
    pub added: usize,
    pub duplicates: usize,
    /// How many of `added` are another version of a comment that was here; both are kept.
    pub edited: usize,
    pub refused: usize,
    /// The first [`MAX_LISTED`] of each.
    pub edited_list: Vec<Entry>,
    pub refused_list: Vec<Entry>,
    pub colours: Vec<PersonColour>,
    /// What a person should know of the added: outside the page, on a hidden layer, left without
    /// the action they had, or out of their measurement group.
    pub off_page: usize,
    pub hidden: usize,
    pub actions_dropped: usize,
    pub ungrouped: usize,
    /// The layers the drawing gets because it has none of their name.
    pub new_layers: usize,
    /// A signature of the drawing that holds now would show as invalid, as after the same changes
    /// made by hand. Comments leave a signature valid, but a new layer or measurement group does
    /// not, and a certified drawing can forbid comments too.
    pub breaks_signature: bool,
}

/// Why a comment was not brought in, in words that follow "because".
fn reason(refusal: &Refusal) -> String {
    match refusal {
        Refusal::NoSuchPage => "this drawing has no page of that number".into(),
        Refusal::AnswersNothing => "it is the status of a comment that is not there".into(),
        Refusal::Kind => "marks of this kind are not merged".into(),
        Refusal::Unreadable(why) => format!("it can't be read: {why}"),
    }
}

impl MergeReport {
    fn take(&mut self, name: &str, survey: Survey, doubts: Doubts, merged: Merged) {
        for p in &merged.people {
            self.added = self.added.saturating_add(p.added);
            self.duplicates = self.duplicates.saturating_add(p.duplicates);
            self.edited = self.edited.saturating_add(p.edited);
            self.refused = self.refused.saturating_add(p.refused);
        }
        let entry = |l: Listed, why: String| Entry { copy: name.to_owned(), page: l.page, author: l.author, kind: l.subtype, text: l.text, why };
        let room = MAX_LISTED.saturating_sub(self.edited_list.len());
        self.edited_list.extend(merged.edited.into_iter().take(room).map(|l| entry(l, String::new())));
        let room = MAX_LISTED.saturating_sub(self.refused_list.len());
        self.refused_list.extend(merged.refused.into_iter().take(room).map(|(l, why)| entry(l, reason(&why))));
        self.off_page = self.off_page.saturating_add(merged.off_page);
        self.hidden = self.hidden.saturating_add(merged.hidden);
        self.new_layers = self.new_layers.saturating_add(merged.new_layers);
        self.actions_dropped = self.actions_dropped.saturating_add(merged.actions_dropped);
        self.copies.push(CopyReport { name: name.to_owned(), outcome: CopyOutcome::Merged, survey, doubts, people: merged.people });
    }
}

/// Merge the copies of `request` into `doc`, one after another, so what two of them share is added
/// once. `password` opens `doc`. `progress(done, total)` is called before each copy; returning
/// `false` stops.
pub(crate) fn merge_into(
    doc: &mut Document,
    password: Option<&str>,
    request: &MergeRequest,
    meta: &Meta,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<MergeReport, EditError> {
    if request.copies.is_empty() {
        return Err(EditError::Invalid("choose at least one marked-up copy to merge".into()));
    }
    if request.copies.len() > MAX_COPIES {
        return Err(EditError::Invalid(format!("at most {MAX_COPIES} marked-up copies can be merged at once")));
    }
    let size = |c: &MarkupCopy| match &c.source {
        CopySource::File { bytes, .. } => bytes.len(),
        CopySource::Open(..) | CopySource::Unread(_) => 0,
    };
    if request.copies.iter().map(size).fold(0, usize::saturating_add) > MAX_BYTES {
        return Err(EditError::Invalid(TOO_LARGE.into()));
    }
    let mut report = MergeReport::default();
    let mut added: Vec<Added> = Vec::new();
    let mut own: Option<Sheets> = None;
    for (done, copy) in request.copies.iter().enumerate() {
        if !progress(done, request.copies.len()) {
            return Err(EditError::Cancelled);
        }
        let mut unusable = |why: String| {
            report.copies.push(CopyReport {
                name: copy.name.clone(),
                outcome: CopyOutcome::Unusable(why),
                survey: Survey::default(),
                doubts: Doubts::default(),
                people: Vec::new(),
            });
        };
        let src = match copy.open() {
            Ok(src) => src,
            Err(e) => {
                unusable(e.to_string());
                continue;
            }
        };
        let survey = match guard(|| merge::survey(doc, &src)) {
            Ok(Ok(survey)) => survey,
            Ok(Err(e)) => {
                unusable(e.to_string());
                continue;
            }
            Err(why) => {
                unusable(why);
                continue;
            }
        };
        let doubts = guard(|| {
            let own = own.get_or_insert_with(|| Sheets::new(doc, password));
            own.doubts(&mut Sheets::new(&src, copy.password()), &survey.marked)
        });
        // Only a hint: what can't be told is not said.
        let doubts = doubts.unwrap_or_default();
        if survey.differs() && !copy.even_if_different {
            let people = survey.people.clone();
            report.copies.push(CopyReport { name: copy.name.clone(), outcome: CopyOutcome::HeldBack, survey, doubts, people });
            continue;
        }
        // On a copy of the document: one that fails partway must leave nothing behind.
        let mut next = doc.clone();
        let merged = guard(|| {
            merge::merge_comments(&mut next, &src).map(|merged| {
                let pairs: Vec<(ObjRef, ObjRef)> = merged.added.iter().filter_map(|a| Some((a.source?, a.object))).collect();
                let carried = crate::measure::groups::carry(&mut next, &src, &pairs, meta);
                (merged, carried.left_out)
            })
        });
        match merged {
            Ok(Ok((merged, ungrouped))) => {
                if !merged.added.is_empty() {
                    *doc = next;
                }
                report.ungrouped = report.ungrouped.saturating_add(ungrouped);
                added.extend(merged.added.iter().filter(|a| !a.reply).cloned());
                report.take(&copy.name, survey, doubts, merged);
            }
            Ok(Err(e)) => unusable(e.to_string()),
            Err(why) => unusable(why),
        }
    }
    if request.colours {
        report.colours = colour_by_person(doc, &added)?;
    }
    Ok(report)
}

/// Give `added` a colour for each person: the one an earlier merge gave them, else the next that
/// nobody has.
fn colour_by_person(doc: &mut Document, added: &[Added]) -> Result<Vec<PersonColour>, EditError> {
    let given: HashMap<String, Rgb> = merge::given_colours(doc).into_iter().collect();
    let mut taken: Vec<Rgb> = given.values().copied().collect();
    let mut people: Vec<PersonColour> = Vec::new();
    let mut known: HashMap<&str, usize> = HashMap::new();
    for Added { object, author, part, .. } in added {
        let who = *known.entry(author).or_insert_with(|| {
            let colour = given.get(author).copied().unwrap_or_else(|| next_colour(&taken));
            taken.push(colour);
            people.push(PersonColour { name: author.clone(), colour, recoloured: 0, kept: 0 });
            people.len().saturating_sub(1)
        });
        let Some(person) = people.get_mut(who) else { continue };
        let was = doc.dict(&Object::Ref(*object)).unwrap_or_default();
        if pdfcraft_annot::recolour(doc, *object, person.colour).is_ok() {
            merge::note_colour(doc, *object, person.colour, &was)?;
            person.recoloured = person.recoloured.saturating_add(usize::from(!part));
        } else {
            person.kept = person.kept.saturating_add(usize::from(!part));
        }
    }
    Ok(people)
}

/// A colour unlike those `taken`: one of [`COLOURS`], then hues between them.
fn next_colour(taken: &[Rgb]) -> Rgb {
    let free = |c: &Rgb| !taken.iter().any(|t| t.iter().zip(c).all(|(a, b)| (a - b).abs() < 0.02));
    if let Some(c) = COLOURS.iter().find(|c| free(c)) {
        return *c;
    }
    // Steps of the golden ratio never fall on one another.
    let made = |n: u32| {
        let hue = (f64::from(n) * 0.618_034).fract();
        let at = |shift: f64| 0.4_f64.mul_add((std::f64::consts::TAU * (hue + shift)).cos(), 0.42).clamp(0.0, 0.82);
        [at(0.0), at(1.0 / 3.0), at(2.0 / 3.0)]
    };
    (1..10_000).map(made).find(|c| free(c)).unwrap_or([0.3, 0.3, 0.3])
}

/// What a merge needs, independent of the session.
pub struct MergeJob {
    cos: Document,
    request: MergeRequest,
    meta: Meta,
    generation: u64,
    password: Option<String>,
    signatures: Signatures,
}

/// The signatures of the drawing as they are now, and what they are checked with.
struct Signatures {
    now: Arc<Vec<SignatureInfo>>,
    trust: Arc<TrustStore>,
    cache: Arc<pdfcraft_sign::DigestCache>,
}

impl Signatures {
    /// Whether one that is not invalid now is in `next`.
    fn break_in(&self, next: &Document) -> Result<bool, EditError> {
        let holds = |s: &&SignatureInfo| s.signed && s.status != SignatureStatus::Invalid;
        if !self.now.iter().any(|s| holds(&s)) {
            return Ok(false);
        }
        let bytes = write_incremental(next, &SaveOptions::default()).map_err(|e| EditError::Write(e.to_string()))?;
        let after = signatures_of(next, &bytes, &self.trust, &self.cache);
        Ok(self.now.iter().filter(holds).any(|s| !after.iter().any(|a| a.field == s.field && holds(&a))))
    }
}

/// A merge ready for [`Session::apply_merge`], and what it does.
pub struct MergeReady {
    next: Document,
    copies: Vec<String>,
    generation: u64,
    pub report: MergeReport,
}

impl MergeJob {
    /// The same drawing with another request, for a caller that knows the copies only later.
    #[must_use]
    pub fn with(self, request: MergeRequest) -> Self {
        Self { request, ..self }
    }

    /// Merge. `progress(done, total)` is called before each copy; returning `false` stops with
    /// [`EditError::Cancelled`].
    pub fn run(self, mut progress: impl FnMut(usize, usize) -> bool) -> Result<MergeReady, EditError> {
        let Self { mut cos, request, meta, generation, password, signatures } = self;
        let merged = guard(|| merge_into(&mut cos, password.as_deref(), &request, &meta, &mut progress));
        let mut report = merged.map_err(|m| EditError::Invalid(format!("merging the marked-up copies failed unexpectedly ({m})")))??;
        if report.added > 0 {
            let breaks = guard(|| signatures.break_in(&cos));
            report.breaks_signature =
                breaks.map_err(|m| EditError::Invalid(format!("checking the drawing's signatures failed unexpectedly ({m})")))??;
        }
        Ok(MergeReady { next: cos, copies: request.copies.into_iter().map(|c| c.name).collect(), generation, report })
    }
}

impl Session {
    /// The document `id` as a marked-up copy, with the changes in it that are not saved.
    pub fn markup_copy(&self, id: DocId) -> Result<MarkupCopy, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let source = match doc.editor.as_ref() {
            Some(editor) => CopySource::Open(Arc::new(editor.cos.clone()), doc.password.clone()),
            None => CopySource::File { bytes: doc.bytes.clone(), password: doc.password.clone() },
        };
        Ok(MarkupCopy { name: doc.name.clone(), source, even_if_different: false })
    }

    /// Capture what merging `request` into document `id` needs. Errors when the document can't be
    /// changed: read-only, or its permissions forbid comments.
    pub fn merge_job(&self, id: DocId, request: MergeRequest) -> Result<MergeJob, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if let Some(why) = &doc.read_only_reason {
            return Err(EditError::ReadOnly(why.clone()));
        }
        let editor = doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(String::new()))?;
        if let Some(p) = editor.cos.permissions() {
            check_permission(&Edit::MergeMarkups(MergeRequest::default()), &p)?;
        }
        let meta = EditCtx::new(self.now(), doc.edit_generation() ^ (id.0 << 48)).meta();
        let signatures = Signatures { now: doc.signatures.clone(), trust: doc.trust.clone(), cache: doc.sig_cache.clone() };
        Ok(MergeJob { cos: editor.cos.clone(), request, meta, generation: doc.edit_generation(), password: doc.password.clone(), signatures })
    }

    /// Put a merge in document `id` as one undo step, or none when it adds nothing. Refused when
    /// the document changed since the job was taken.
    pub fn apply_merge(&mut self, id: DocId, ready: MergeReady) -> Result<MergeReport, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        if doc.edit_generation() != ready.generation {
            return Err(EditError::Invalid("the drawing changed while the copies were being merged; nothing was changed, try again".into()));
        }
        if ready.report.added > 0 {
            // The step says what was done; the document it leads to is ready.
            let copies = ready.copies.into_iter().map(|n| MarkupCopy::file(n, Arc::default())).collect();
            if let Some(mut begun) = self.begin_edit(id, Edit::MergeMarkups(MergeRequest { copies, colours: false }))? {
                begun.next = ready.next;
                self.finish_edit(id, begun, Ok(()))?;
            }
        }
        Ok(ready.report)
    }

    /// Merge `request` into document `id` in one call: [`Self::merge_job`], run, then
    /// [`Self::apply_merge`] (the CLI and agents use this).
    pub fn merge_markups(&mut self, id: DocId, request: MergeRequest) -> Result<MergeReport, EditError> {
        let ready = self.merge_job(id, request)?.run(|_, _| true)?;
        self.apply_merge(id, ready)
    }
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
