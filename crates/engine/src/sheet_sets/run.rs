//! Reading two drawing sets, and comparing the pairs a person has settled on.

use std::sync::Arc;

use pdfcraft_annot::links::{Highlight, LinkAction, LinkStyle, LinkZoom};
use pdfcraft_render::{OutlineItem, PageRenderer, PageText, RenderRequest, RequestKind};

use super::check::{self, Side, Verdict};
use super::likeness::{self, Signature};
use super::number::{rejoin, trust_style, wants_rules};
use super::{Clues, Doubt, Frame, NumberSource, Pairing, PairingRow, RowFlag, Settled, SheetNumber, Word, read_number};
use crate::measure::snap::{Limits, geometry_with_limits};
use crate::overlay::{OverlayOptions, Placement, Revisions, Sheet as Drawn};
use crate::{DocId, Document, EditError, Rgb, Session, guard};

/// The most sheets one set may have.
pub const MAX_SHEETS: usize = 3000;
/// Overlaid pairs between two rounds of merging the fonts and pictures their sheets share.
const MERGE_EVERY: usize = 16;

/// A PDF of a set.
#[derive(Clone, Debug)]
pub struct SetFile {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub password: Option<String>,
}

/// One page of a set.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Its file's place in [`DrawingSet::files`].
    pub file: usize,
    /// 0-based.
    pub page: usize,
    pub number: Option<SheetNumber>,
    /// As displayed, in points.
    pub size: (f64, f64),
    /// How far the page is turned to display it, in degrees.
    pub rotation: u16,
    /// What tells it from other drawings.
    signature: Signature,
}

/// The files of a set, with the drawing number of every sheet in them.
#[derive(Clone, Debug, Default)]
pub struct DrawingSet {
    pub files: Vec<SetFile>,
    pub sheets: Vec<Sheet>,
    /// The files that could not be opened, and why.
    pub unreadable: Vec<(String, String)>,
}

impl DrawingSet {
    pub fn numbers(&self) -> Vec<Option<SheetNumber>> {
        self.sheets.iter().map(|s| s.number.clone()).collect()
    }

    /// The name of sheet `i`'s file, and its page from 1.
    pub fn place(&self, i: usize) -> Option<(&str, usize)> {
        let sheet = self.sheets.get(i)?;
        Some((&self.files.get(sheet.file)?.name, sheet.page.saturating_add(1)))
    }
}

/// A session of its own that holds one file of a set at a time, so that a set of a hundred files never is in memory
/// parsed.
struct Shelf<'a> {
    session: Session,
    files: &'a [SetFile],
    open: Option<(usize, DocId, PageRenderer)>,
}

impl<'a> Shelf<'a> {
    fn new(files: &'a [SetFile]) -> Self {
        let mut session = Session::new();
        // Nobody is looking at these documents: their scripts have no business running.
        session.set_javascript(false);
        Self { session, files, open: None }
    }

    fn get(&mut self, file: usize) -> Result<(&Session, DocId, &mut PageRenderer), String> {
        if self.open.as_ref().is_none_or(|(at, ..)| *at != file) {
            if let Some((_, id, _)) = self.open.take() {
                self.session.close(id);
            }
            let source = self.files.get(file).ok_or("there is no such file")?;
            let id = self.session.open(source.name.clone(), None, source.bytes.clone(), source.password.as_deref()).map_err(|e| e.to_string())?;
            let renderer = self.session.get(id).map(check::renderer).ok_or("the file could not be opened")?;
            self.open = Some((file, id, renderer));
        }
        let (_, id, renderer) = self.open.as_mut().ok_or("the file could not be opened")?;
        Ok((&self.session, *id, renderer))
    }
}

/// Reads the drawing number of every sheet in `files`. `going` is told how many pages of how many are read, and stops
/// the work with [`EditError::Cancelled`] by returning `false`. A file that doesn't open is listed, not an error.
pub fn read_set(files: Vec<SetFile>, mut going: impl FnMut(usize, usize) -> bool) -> Result<DrawingSet, EditError> {
    let counts: Vec<Result<usize, String>> = files
        .iter()
        .map(|f| if going(0, 0) { Ok(pdfcraft_render::page_count(f.bytes.clone(), f.password.as_deref()).unwrap_or(1)) } else { Err(String::new()) })
        .collect::<Vec<_>>();
    if counts.iter().any(Result::is_err) {
        return Err(EditError::Cancelled);
    }
    let total: usize = counts.iter().flatten().sum();
    if total > MAX_SHEETS {
        return Err(EditError::Invalid(format!("a set can have at most {MAX_SHEETS} sheets, and this one has {total}")));
    }
    let mut out = DrawingSet::default();
    let mut done = 0usize;
    let mut shelf = Shelf::new(&files);
    for (at, file) in files.iter().enumerate() {
        let (session, id, renderer) = match shelf.get(at) {
            Ok(open) => open,
            Err(why) => {
                out.unreadable.push((file.name.clone(), why));
                done += 1;
                continue;
            }
        };
        let Some(doc) = session.get(id) else { continue };
        let pages = &doc.info.pages;
        if pages.is_empty() {
            out.unreadable.push((file.name.clone(), "it has no pages".into()));
        }
        if out.sheets.len().saturating_add(pages.len()) > MAX_SHEETS {
            return Err(EditError::Invalid(format!("a set can have at most {MAX_SHEETS} sheets")));
        }
        let mut bookmarks = vec![None; pages.len()];
        first_bookmarks(&doc.info.outline, &mut bookmarks, 0);
        for (page, info) in pages.iter().enumerate() {
            if !going(done, total.max(done)) {
                return Err(EditError::Cancelled);
            }
            let size = (f64::from(info.width), f64::from(info.height));
            let text = renderer.render(RenderRequest { page, kind: RequestKind::Text, scale: 1.0, ..Default::default() }).text;
            let words = text.as_ref().map(|t| crate::js::words_with(t, |x, y| [x, y])).unwrap_or_default();
            let mut frames = text.map(|t| frames(&t, size)).unwrap_or_default();
            let wanted = guard(|| wants_rules(&Clues { frames: &frames, ..Clues::default() })).unwrap_or_default();
            if wanted && let Ok(rules) = guard(|| rules(doc, page)) {
                for frame in &mut frames {
                    frame.rules = rules.iter().map(|r| upright(*r, frame.quarter, size)).collect();
                }
            }
            let clues = Clues {
                frames: &frames,
                label: &info.label,
                bookmark: bookmarks.get(page).copied().flatten(),
                file_name: (pages.len() == 1).then_some(file.name.as_str()),
            };
            let number = guard(|| read_number(&clues)).ok().flatten();
            let signature = guard(|| Signature::of(&words, size, &clues)).unwrap_or_default();
            out.sheets.push(Sheet { file: at, page, number, size, rotation: info.rotation, signature });
            done += 1;
        }
    }
    going(total, total);
    drop(shelf);
    trust_style(&mut out.sheets.iter_mut().filter_map(|s| s.number.as_mut()).collect::<Vec<_>>());
    out.files = files;
    Ok(out)
}

/// The first bookmark that goes to each page.
fn first_bookmarks<'a>(items: &'a [OutlineItem], out: &mut [Option<&'a str>], depth: usize) {
    if depth > 32 {
        return;
    }
    for item in items {
        if let Some(slot) = item.page.and_then(|p| out.get_mut(p))
            && slot.is_none()
        {
            *slot = Some(&item.title);
        }
        first_bookmarks(&item.children, out, depth + 1);
    }
}

/// A box on a sheet as it is once the sheet is turned so that what reads `quarter` turns clockwise is upright.
fn upright([x0, y0, x1, y1]: [f64; 4], quarter: usize, (w, h): (f64, f64)) -> [f64; 4] {
    match quarter {
        1 => [y0, w - x1, y1, w - x0],
        2 => [w - x1, h - y1, w - x0, h - y0],
        3 => [h - y1, x0, h - y0, x1],
        _ => [x0, y0, x1, y1],
    }
}

/// The straight lines across and down a page as it is displayed, y down: those long enough to be a side of a title block's
/// box. None when the page has too many lines to read them all, as the title block's may be the last.
fn rules(doc: &Document, page: usize) -> Vec<[f64; 4]> {
    let limits = Limits { segments: 1_000_000, targets: 3_000_000, bytes: 64 << 20 };
    let place = |x: f64, y: f64| doc.measurement_to_view(page, [x, y]);
    let (Ok(o), Ok(x), Ok(y)) = (place(0.0, 0.0), place(1000.0, 0.0), place(0.0, 1000.0)) else { return Vec::new() };
    // Of every layer, as the text that is read with them is.
    let read = doc.editor.as_ref().and_then(|e| geometry_with_limits(&e.cos, page, limits).ok());
    let Some(drawn) = read.filter(|g| !g.truncated) else { return Vec::new() };
    let view = |[a, b]: [f64; 2]| {
        [0, 1].map(|i: usize| {
            let of = |p: &[f64; 2]| p.get(i).copied().unwrap_or_default();
            of(&o) + (a * (of(&x) - of(&o)) + b * (of(&y) - of(&o))) / 1000.0
        })
    };
    let lines = drawn.segments().map(|[a, b]| {
        let ([ax, ay], [bx, by]) = (view(a), view(b));
        [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
    });
    lines.filter(|[x0, y0, x1, y1]| (x1 - x0 < 0.5) != (y1 - y0 < 0.5) && (x1 - x0).max(y1 - y0) >= 6.0).collect()
}

/// A page's words by the way they read, each turned upright.
fn frames(text: &PageText, (w, h): (f64, f64)) -> Vec<Frame> {
    // Quarter turns clockwise of the writing direction, y down.
    let turn = |[x, y]: [f32; 2]| match (x.abs() >= y.abs(), x >= 0.0, y >= 0.0) {
        (true, true, _) => 0usize,
        (true, false, _) => 2,
        (false, _, true) => 1,
        (false, _, false) => 3,
    };
    let mut kept: [PageText; 4] = Default::default();
    for (i, glyph) in text.glyphs.iter().enumerate() {
        let quarter = turn(glyph.direction);
        let rect = upright(glyph.rect.map(f64::from), quarter, (w, h)).map(|v| v as f32);
        if let Some(part) = kept.get_mut(quarter) {
            part.glyphs.push(pdfcraft_render::TextGlyph { rect, ..glyph.clone() });
            part.line_of.push(text.line_of.get(i).copied().unwrap_or(0));
            part.space_before.push(text.space_before.get(i).copied().unwrap_or(false));
        }
    }
    kept.iter()
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(quarter, part)| Frame {
            words: rejoin(
                crate::js::words_with(part, |x, y| [x, y]).into_iter().map(|(text, rect)| Word { text, rect: rect.map(f64::from) }).collect(),
            ),
            size: if quarter % 2 == 1 { (h, w) } else { (w, h) },
            rules: Vec::new(),
            quarter,
        })
        .collect()
}

/// How the overlays are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetsOptions {
    pub old_colour: Rgb,
    pub new_colour: Rgb,
    /// Scale each newer sheet to the older one's width (the same drawing on A1 and A3).
    pub fit: bool,
}

impl Default for SetsOptions {
    fn default() -> Self {
        let one = OverlayOptions::default();
        Self { old_colour: one.old_colour, new_colour: one.new_colour, fit: one.fit }
    }
}

/// What became of a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetStatus {
    Changed,
    /// Nothing visible differs.
    Unchanged,
    Added,
    Removed,
    /// It could not be compared, or not completely; the notes say why.
    NotCompared,
    /// A person left it out.
    LeftOut,
}

impl SheetStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Changed => "Changed",
            Self::Unchanged => "Unchanged",
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::NotCompared => "Not compared",
            Self::LeftOut => "Left out",
        }
    }
}

/// A sheet's line in the summary.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetResult {
    /// The drawing number, or the file and page when none was read.
    pub name: String,
    pub status: SheetStatus,
    /// The file, the page from 1 and the revision of the sheet in the older set.
    pub old: Option<(String, usize, Option<String>)>,
    pub new: Option<(String, usize, Option<String>)>,
    /// The page of the result that overlays the two, from 1.
    pub overlay: Option<usize>,
    pub notes: Vec<String>,
    /// Matched by number, but they look like two different drawings.
    pub different: bool,
    /// How a person settled a number that was in doubt.
    pub confirmed: Option<Settled>,
}

/// The new document, not opened, and what its summary says.
#[derive(Clone, Debug)]
pub struct SetsOutcome {
    pub bytes: Arc<Vec<u8>>,
    pub sheets: Vec<SheetResult>,
    /// What a person should know about the sets as a whole.
    pub warnings: Vec<String>,
}

impl SetsOutcome {
    pub fn count(&self, status: SheetStatus) -> usize {
        self.sheets.iter().filter(|s| s.status == status).count()
    }
}

/// Two sets and the pairs to compare. It needs no session, so it runs on a worker thread.
#[derive(Clone, Debug)]
pub struct SetsJob {
    pub old: Arc<DrawingSet>,
    pub new: Arc<DrawingSet>,
    pub pairing: Pairing,
    pub options: SetsOptions,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A sheet size by name, or in millimetres.
fn size_name((w, h): (f64, f64)) -> String {
    let mm = |v: f64| v * 25.4 / 72.0;
    let (short, long) = (mm(w.min(h)), mm(w.max(h)));
    let named = [("A0", 841.0, 1189.0), ("A1", 594.0, 841.0), ("A2", 420.0, 594.0), ("A3", 297.0, 420.0), ("A4", 210.0, 297.0)];
    let way = if w >= h { "landscape" } else { "portrait" };
    match named.iter().find(|(_, s, l)| (s - short).abs() < 3.0 && (l - long).abs() < 3.0) {
        Some((name, ..)) => format!("{name} {way}"),
        None => format!("{:.0} x {:.0} mm", mm(w), mm(h)),
    }
}

impl SetsJob {
    /// Compares and overlays every pair. `going` is told how many rows of how many are done, and stops the work with
    /// [`EditError::Cancelled`] by returning `false`; nothing is kept then.
    pub fn run(&self, mut going: impl FnMut(usize, usize) -> bool) -> Result<SetsOutcome, EditError> {
        let colours = self.options.old_colour.iter().chain(&self.options.new_colour);
        if colours.into_iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(EditError::Invalid("overlay colours must be between 0 and 1".into()));
        }
        let rows = self.pairing.rows();
        let mut out = pdfcraft_cos::Document::new_empty();
        let revisions = Revisions::add(&mut out, &set_name(&self.old), &set_name(&self.new))?;
        let (mut old, mut new) = (Shelf::new(&self.old.files), Shelf::new(&self.new.files));
        let mut sheets = Vec::with_capacity(rows.len());
        let mut overlays = 0usize;
        let common = likeness::common_words(self.old.sheets.iter().chain(&self.new.sheets).map(|s| &s.signature));
        for (at, row) in rows.iter().enumerate() {
            let mut keep_going = || going(at, rows.len());
            if !keep_going() {
                return Err(EditError::Cancelled);
            }
            let mut result = self.describe(at);
            if let (true, Some(a), Some(b)) = (row.include && self.pairing.flag(at).is_none(), row.old, row.new) {
                let (status, notes) = match self.pair(&mut out, &revisions, (&mut old, a), (&mut new, b), &mut keep_going) {
                    Ok(Pair { status, notes, lines }) => {
                        overlays += 1;
                        result.overlay = Some(overlays);
                        let signature = |set: &'_ DrawingSet, i: usize| set.sheets.get(i).map(|s| s.signature.clone());
                        if status == SheetStatus::Changed
                            && let Some((x, y)) = signature(&self.old, a).zip(signature(&self.new, b))
                            && let Some(why) = lines.and_then(|share| likeness::different(&x, &y, &common, share))
                        {
                            result.different = true;
                            result.notes.push(format!("These may be different drawings: {why}"));
                        }
                        (status, notes)
                    }
                    Err(EditError::Cancelled) => return Err(EditError::Cancelled),
                    Err(e) => (SheetStatus::NotCompared, vec![format!("Could not be compared: {e}")]),
                };
                result.status = status;
                result.notes.extend(notes);
                if result.overlay.is_some() && overlays.is_multiple_of(MERGE_EVERY) {
                    merge_shared(&mut out);
                }
            }
            sheets.push(result);
        }
        for (which, set) in [("old", &self.old), ("new", &self.new)] {
            sheets.extend(set.unreadable.iter().map(|(name, why)| SheetResult {
                name: name.clone(),
                status: SheetStatus::NotCompared,
                old: None,
                new: None,
                overlay: None,
                notes: vec![format!("This file of the {which} set could not be opened: {why}")],
                different: false,
                confirmed: None,
            }));
        }
        if !going(rows.len(), rows.len()) {
            return Err(EditError::Cancelled);
        }
        merge_shared(&mut out);
        let same = same_files(&self.old, &self.new);
        let warnings: Vec<String> = (!same.is_empty())
            .then(|| format!("The same file is in both sets: {}. Was the right one chosen?", same.join(", ")))
            .into_iter()
            .collect();
        self.summarise(&mut out, &mut sheets, &warnings)?;
        let bytes = Session::new().write_new(&out)?;
        Ok(SetsOutcome { bytes, sheets, warnings })
    }

    /// Row `at` before anything is compared: a sheet on its own has its result already.
    fn describe(&self, at: usize) -> SheetResult {
        let row = self.pairing.rows().get(at).copied();
        let (old, new) = (row.and_then(|r| r.old), row.and_then(|r| r.new));
        let place = |set: &DrawingSet, i: Option<usize>| {
            let i = i?;
            let (file, page) = set.place(i)?;
            let revision = set.sheets.get(i)?.number.as_ref().and_then(|n| n.revision.clone());
            Some((file.to_owned(), page, revision))
        };
        let number = |set: &DrawingSet, i: Option<usize>| set.sheets.get(i?)?.number.as_ref().map(|n| n.number.clone());
        let (old_place, new_place) = (place(&self.old, old), place(&self.new, new));
        let (a, b) = (number(&self.old, old), number(&self.new, new));
        let mut notes = Vec::new();
        if let (Some(row), Some(a), Some(b)) = (row, &a, &b)
            && self.pairing.differs(&row)
        {
            notes.push(format!("Paired by hand: {a} with {b}"));
        }
        let settled = row.filter(|r| self.pairing.flagged(r).is_some()).and_then(|r| r.settled);
        if let (Some(row), Some(how)) = (row, settled) {
            notes.extend(self.on_record(&row, how));
        }
        let name =
            b.or(a).or_else(|| new_place.as_ref().or(old_place.as_ref()).map(|(file, page, _)| format!("{file}, page {page}"))).unwrap_or_default();
        let flag = self.pairing.flag(at);
        let status = match (row.is_some_and(|r| r.include), flag, old, new) {
            (false, ..) => SheetStatus::LeftOut,
            (_, Some(RowFlag::SameNumber), ..) => {
                notes.push("More than one sheet has this number, so it was not matched".into());
                SheetStatus::NotCompared
            }
            (_, Some(RowFlag::NoNumber), ..) => {
                notes.push("No drawing number was found, so it was not matched".into());
                SheetStatus::NotCompared
            }
            (_, Some(RowFlag::Doubtful), ..) => {
                let doubts = self.doubts(old, new).into_iter();
                notes.extend(doubts.map(|(which, number, why)| format!("Check the number {number} of the {which} sheet: {why}")));
                notes.push("Nothing was compared: confirm this line first".into());
                SheetStatus::NotCompared
            }
            (_, None, Some(_), None) => {
                notes.extend(self.kin(at, 1));
                notes.extend(self.doubt(1));
                SheetStatus::Removed
            }
            (_, None, None, Some(_)) => {
                notes.extend(self.kin(at, 0));
                notes.extend(self.doubt(0));
                SheetStatus::Added
            }
            _ => SheetStatus::NotCompared,
        };
        SheetResult { name, status, old: old_place, new: new_place, overlay: None, notes, different: false, confirmed: settled }
    }

    /// What was in doubt about a row that a person settled, and that one did.
    fn on_record(&self, row: &PairingRow, how: Settled) -> Vec<String> {
        let who = match (how, row.old.is_some() && row.new.is_some()) {
            (Settled::Together, _) => "a person confirmed the doubtful matches all at once",
            (_, true) => "a person confirmed this match",
            (_, false) => "a person confirmed that it has no match",
        };
        let doubts = self.doubts(row.old, row.new);
        if doubts.is_empty() {
            let what = match self.pairing.flagged(row) {
                Some(RowFlag::SameNumber) => "More than one sheet has this number",
                _ => "No drawing number was found on a sheet",
            };
            return vec![format!("{what}; {who}")];
        }
        doubts.into_iter().map(|(which, number, why)| format!("The number {number} of the {which} sheet was in doubt ({why}); {who}")).collect()
    }

    /// The numbers in doubt of a row: whose, the number and why.
    fn doubts(&self, old: Option<usize>, new: Option<usize>) -> Vec<(&'static str, String, String)> {
        let of = |which, set: &DrawingSet, i: Option<usize>| {
            let number = set.sheets.get(i?)?.number.as_ref()?;
            Some((which, number.number.clone(), why(number.doubt.as_ref()?)))
        };
        [of("old", &self.old, old), of("new", &self.new, new)].into_iter().flatten().collect()
    }

    /// The sheet of the other set (0: the older) that may be the one in row `at` under another revision.
    fn kin(&self, at: usize, other: usize) -> Option<String> {
        let (set, name) = if other == 0 { (&self.old, "old") } else { (&self.new, "new") };
        let number = &set.sheets.get(self.pairing.kin(at)?)?.number.as_ref()?.number;
        Some(format!("{number} in the {name} set may be this sheet: match them if the end of the number is the revision"))
    }

    /// What in the other set (0: the older) could be the partner of a sheet that seems to have none.
    fn doubt(&self, other: usize) -> Option<String> {
        let rows = self.pairing.rows().iter().enumerate();
        let unnumbered =
            rows.filter(|(i, r)| self.pairing.flag(*i) == Some(RowFlag::NoNumber) && if other == 0 { r.old } else { r.new }.is_some()).count();
        let (set, name) = if other == 0 { (&self.old, "old") } else { (&self.new, "new") };
        match (unnumbered, set.unreadable.len()) {
            (0, 0) => None,
            (n, 0) => Some(format!("Check {} without a number in the {name} set: one may be this sheet", plural(n, "sheet", "sheets"))),
            (_, n) => Some(format!("Check {} of the {name} set that could not be read: this sheet may be there", plural(n, "file", "files"))),
        }
    }

    /// Compares one pair and adds its overlay to `out`.
    fn pair(
        &self,
        out: &mut pdfcraft_cos::Document,
        revisions: &Revisions,
        (old_files, a): (&mut Shelf, usize),
        (new_files, b): (&mut Shelf, usize),
        going: &mut dyn FnMut() -> bool,
    ) -> Result<Pair, EditError> {
        let (a, b) = (self.old.sheets.get(a).ok_or(EditError::NoDocument)?, self.new.sheets.get(b).ok_or(EditError::NoDocument)?);
        let opened = |e: String| EditError::Invalid(e);
        let (old_session, old_id, old_renderer) = old_files.get(a.file).map_err(opened)?;
        let (new_session, new_id, new_renderer) = new_files.get(b.file).map_err(opened)?;
        let scale = if self.options.fit && b.size.0 > 0.0 { a.size.0 / b.size.0 } else { 1.0 };
        let (old_doc, new_doc) = (old_session.get(old_id).ok_or(EditError::NoDocument)?, new_session.get(new_id).ok_or(EditError::NoDocument)?);
        // The overlay first: without one there is nothing to check a verdict against.
        let sheet = |session: &'_ Session, id: DocId| {
            let cos = session.cos(id)?;
            match cos.permissions() {
                Some(p) if !p.extract_pages() => Err(EditError::NotPermitted("copying pages into an overlay")),
                _ => Ok(()),
            }
        };
        sheet(old_session, old_id)?;
        sheet(new_session, new_id)?;
        let options = OverlayOptions {
            old_colour: self.options.old_colour,
            new_colour: self.options.new_colour,
            placement: Placement::default(),
            fit: self.options.fit,
            pages: Vec::new(),
        };
        let one = Drawn { doc: old_session.cos(old_id)?, page: a.page, size: a.size };
        let two = Drawn { doc: new_session.cos(new_id)?, page: b.page, size: b.size };
        let drawn = guard(|| revisions.draw(out, Some(&one), Some(&two), &options)).map_err(EditError::Invalid)??;
        let verdict = guard(|| {
            let mut one = Side { doc: old_doc, page: a.page, renderer: old_renderer };
            let mut two = Side { doc: new_doc, page: b.page, renderer: new_renderer };
            check::compare(&mut one, &mut two, scale, going)
        })
        .map_err(EditError::Invalid)??;
        let end = pdfcraft_organize::page_count(out)?;
        let page = pdfcraft_organize::insert_blank_page(out, end, a.size.0, a.size.1)?;
        drawn.put_on(out, page)?;
        let mut notes = lined_up(a, b, scale, self.options.fit);
        let marks = [old_doc, new_doc].iter().zip([a.page, b.page]).any(|(d, page)| has_marks(d, page));
        let mut lines = None;
        let status = match verdict {
            Verdict::Same => SheetStatus::Unchanged,
            Verdict::Different { marks_only, marks_text, marks_status, tiny, colours_only, lines: share } => {
                if !(marks_only || tiny || colours_only) {
                    lines = Some(share);
                }
                if marks_status {
                    notes.push("The review status of a comment has changed".into());
                }
                if marks_text {
                    notes.push("The text of comments or form fields has changed".into());
                }
                if colours_only {
                    notes.push("Only colours differ".into());
                }
                if marks_only {
                    notes.push("Only comments, stamps or form fields differ; the overlay does not show them".into());
                } else if marks {
                    notes.push("Comments, stamps and form fields were checked, but the overlay does not show them".into());
                }
                if tiny {
                    notes.push("The difference is tiny: the whole sheet moved by less than 0.2 mm, and nothing else changed".into());
                }
                SheetStatus::Changed
            }
            Verdict::Unsure(why) => {
                notes.push(format!("Look at the overlay to check this sheet: {why}"));
                SheetStatus::NotCompared
            }
        };
        Ok(Pair { status, notes, lines })
    }

    /// Puts the summary in front of the overlays, with a bookmark and a link for each, and says in `sheets` which page
    /// each overlay is on.
    fn summarise(&self, out: &mut pdfcraft_cos::Document, sheets: &mut [SheetResult], warnings: &[String]) -> Result<(), EditError> {
        let count = |status: SheetStatus| sheets.iter().filter(|s| s.status == status).count();
        let counts =
            [SheetStatus::Changed, SheetStatus::Unchanged, SheetStatus::Added, SheetStatus::Removed, SheetStatus::NotCompared, SheetStatus::LeftOut]
                .map(|s| format!("{} {}", count(s), s.label().to_lowercase()))
                .join(", ");
        let set = |name: &str, set: &DrawingSet| format!("{name} set: {} ({})", set_name(set), plural(set.sheets.len(), "sheet", "sheets"));
        let mut lines = vec![
            set("Old", &self.old),
            set("New", &self.new),
            format!("Result: {counts}"),
            "Unchanged means that nothing visible differs. On the overlays, lines on both sheets are dark and what stays coloured has changed."
                .into(),
        ];
        lines.extend_from_slice(warnings);
        let different = sheets.iter().filter(|s| s.different).count();
        if different > 0 {
            lines.push(format!("Check first: {different} may be different drawings under one number. The notes say which."));
        }
        let confirmed = sheets.iter().filter(|s| s.confirmed.is_some()).count();
        if confirmed > 0 {
            let together = sheets.iter().filter(|s| s.confirmed == Some(Settled::Together)).count();
            let how = if together > 0 { format!(", {together} of them all at once") } else { String::new() };
            let were = if confirmed == 1 { "1 number in doubt was".to_owned() } else { format!("{confirmed} numbers in doubt were") };
            lines.push(format!("{were} confirmed by a person{how}. The notes say which."));
        }
        // The summary's length doesn't depend on the page numbers in it, so it is set once to count its pages.
        let shift = pdfcraft_model::pages(&set_summary(&lines, sheets, false)?.0).len();
        for sheet in sheets.iter_mut() {
            sheet.overlay = sheet.overlay.map(|n| n.saturating_add(shift));
        }
        let (summary, places) = set_summary(&lines, sheets, true)?;
        pdfcraft_organize::import_pages(out, &summary, &(0..shift).collect::<Vec<_>>(), 0)?;
        pdfcraft_organize::set_info(out, "Title", "Drawing set comparison")?;
        pdfcraft_organize::add_bookmark(out, &[], 0, "Summary", 0)?;
        let style = LinkStyle { visible: false, color: [0.0; 3], width: 1.0, dashed: false, underline: false, highlight: Highlight::Invert };
        for (sheet, (page, rect)) in sheets.iter().zip(places) {
            let Some(target) = sheet.overlay.and_then(|n| n.checked_sub(1)) else { continue };
            let mark = match (sheet.different, sheet.confirmed.is_some()) {
                (true, _) => format!("{} (may be different drawings)", sheet.name),
                (_, true) => format!("{} (doubtful number, confirmed)", sheet.name),
                _ => sheet.name.clone(),
            };
            pdfcraft_organize::add_bookmark(out, &[], usize::MAX, &mark, target)?;
            pdfcraft_annot::links::add(out, page, rect, &LinkAction::Page { page: target, zoom: LinkZoom::FitPage }, &style)?;
        }
        Ok(())
    }
}

/// What comparing a pair came to.
struct Pair {
    status: SheetStatus,
    notes: Vec<String>,
    /// When something on the drawings themselves differs: how much of their linework is in the same parts of the sheet,
    /// if there is enough of it to tell.
    lines: Option<Option<f64>>,
}

/// A document, and where each sheet's line is in it.
type Summary = (pdfcraft_cos::Document, Vec<pdfcraft_create::RowPlace>);

/// The summary, the overlays' page numbers left empty while they aren't `known` yet.
fn set_summary(lines: &[String], sheets: &[SheetResult], known: bool) -> Result<Summary, EditError> {
    let place = |p: &Option<(String, usize, Option<String>)>| match p {
        Some((file, page, Some(revision))) => format!("{file}, page {page} ({revision})"),
        Some((file, page, None)) => format!("{file}, page {page}"),
        None => "-".to_owned(),
    };
    let rows: Vec<Vec<String>> = sheets
        .iter()
        .map(|s| {
            let overlay = match s.overlay {
                Some(n) if known => n.to_string(),
                Some(_) => String::new(),
                None => "-".into(),
            };
            vec![s.name.clone(), s.status.label().to_owned(), place(&s.old), place(&s.new), overlay, s.notes.join(". ")]
        })
        .collect();
    let columns = [("Drawing", 3.0), ("Result", 1.2), ("Old page", 2.3), ("New page", 2.3), ("Overlay", 0.8), ("Notes", 3.4)];
    let table = pdfcraft_create::Table { title: "Drawing set comparison", lines, columns: &columns, rows: &rows, page: (841.89, 595.28) };
    Ok(pdfcraft_create::from_table(&table)?)
}

/// The files that are in both sets, byte for byte: most likely one was chosen by mistake.
pub fn same_files(old: &DrawingSet, new: &DrawingSet) -> Vec<String> {
    let in_new = |file: &&SetFile| new.files.iter().any(|f| Arc::ptr_eq(&f.bytes, &file.bytes) || f.bytes == file.bytes);
    old.files.iter().filter(in_new).map(|f| f.name.clone()).collect()
}

/// Why a number is in doubt.
fn why(doubt: &Doubt) -> String {
    match doubt {
        Doubt::Unfinished => "it looks like only part of a number".into(),
        Doubt::Weak => "it may be a level, a revision or a project number".into(),
        Doubt::Apart => "it is away from the caption, and may be another box's number".into(),
        Doubt::Named(NumberSource::FileName, other) => format!("the file name says {other}"),
        Doubt::Named(NumberSource::Bookmark, other) => format!("the bookmark says {other}"),
        Doubt::Named(_, other) => format!("the page label says {other}"),
        Doubt::Rival(other) => format!("the title block gives {other} too"),
    }
}

/// What a set is called: its file, or how many there are.
fn set_name(set: &DrawingSet) -> String {
    match set.files.as_slice() {
        [one] => one.name.clone(),
        many => plural(many.len(), "file", "files"),
    }
}

/// How two sheets that aren't the same shape were laid on each other.
fn lined_up(old: &Sheet, new: &Sheet, scale: f64, fit: bool) -> Vec<String> {
    let mut notes = Vec::new();
    let close = |a: f64, b: f64| (a - b).abs() <= 1.0;
    if !(close(old.size.0, new.size.0) && close(old.size.1, new.size.1)) {
        let how = if fit { "the new sheet is scaled to the old one's width" } else { "both are at the size drawn" };
        notes.push(format!("Sheet size differs: {} to {}; {how} and lined up at the top left", size_name(old.size), size_name(new.size)));
        if new.size.1 * scale > old.size.1 + 1.0 || new.size.0 * scale > old.size.0 + 1.0 {
            notes.push("The overlay has the old sheet's size, so the edge of the new one is cut off there".into());
        }
    }
    if old.rotation != new.rotation {
        notes.push(format!("Page rotation differs: {} to {} degrees; both are overlaid upright", old.rotation, new.rotation));
    }
    notes
}

/// Whether a page has comments, stamps or form fields: anything on it but links.
fn has_marks(doc: &Document, page: usize) -> bool {
    doc.editor.as_ref().and_then(|e| {
        let page = pdfcraft_model::page_at(&e.cos, page)?;
        let annots = e.cos.resolve(page.dict.get(b"Annots")?);
        Some(annots.as_array()?.iter().any(|a| e.cos.resolve(a).as_dict().is_some_and(|d| d.name(b"Subtype") != Some(b"Link"))))
    }) == Some(true)
}

/// Keeps one copy of what the sheets of a file share: each page is copied with all its fonts and pictures.
fn merge_shared(out: &mut pdfcraft_cos::Document) {
    let all: Vec<pdfcraft_cos::ObjRef> = out.object_numbers().into_iter().map(|n| pdfcraft_cos::ObjRef::new(n, out.generation(n))).collect();
    pdfcraft_organize::dedupe_resources(out, &all, false);
}
