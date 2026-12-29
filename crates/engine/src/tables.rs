//! Tables on a document's pages, for Export to Excel. The window, the command line and the
//! automation tool all find tables with [`find`] and write them with [`workbook`].

use pdfcraft_cos::{DecodeBudget, Document, Object};
use pdfcraft_export::tables::{self, Glyph, PageInput, PageTables};
pub use pdfcraft_export::tables::{Dates, Joined, Table, joined, stays_text};
pub use pdfcraft_export::xlsx::Cell;
use pdfcraft_measure::snap;
use pdfcraft_render::{PageRenderer, text::TextFilter};

use crate::export::ExportSource;

/// Part of a page the person marked as a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Area {
    /// 0-based.
    pub page: usize,
    /// `[x0, y0, x1, y1]` in points from the top left of the page as shown.
    pub rect: [f64; 4],
    /// Where the person parts its columns, as [`Table::parts`] gives the places; `None` leaves
    /// it to the text and lines.
    pub parts: Option<Vec<f64>>,
}

/// Something about a page, or an area marked on it, that the person has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Note {
    /// There is no text to read: a scan, or a drawing whose letters are lines.
    NoText,
    /// The page's content is missing or damaged in the file, so some or all of its text is.
    Damaged,
    NoTable,
    /// The page has more on it than is read, so a table or some of its text may be missing.
    PartlyRead,
    /// The file does not say which characters some of a table's letters stand for.
    UnknownLetters,
    /// Cells hold two or more figures: columns or rows that could not be told apart.
    Crowded,
    /// Lines with figures close to a table are in no table.
    LeftOut,
    /// Figures with a raised mark or a word beside them were kept as text.
    Marked,
    /// The page has one column of figures and no table: it can be a column of the table on the
    /// page before, which had no room there.
    ColumnAlone,
    /// A table may be part of the one before it, or its first row of the row before.
    InPieces,
    /// Words close to a table look like its headings or the rest of its last row, and are in no
    /// table.
    WordsLeftOut,
    /// The headings of a table stand again among its rows, or it was joined to the table of the
    /// page before after a total or under a title, so it may be two.
    HeadingsAgain,
}

impl Note {
    pub fn id(self) -> &'static str {
        match self {
            Note::NoText => "no_text",
            Note::Damaged => "damaged",
            Note::NoTable => "no_table",
            Note::PartlyRead => "partly_read",
            Note::UnknownLetters => "unknown_letters",
            Note::Crowded => "two_figures_in_a_cell",
            Note::LeftOut => "figures_left_out",
            Note::Marked => "figures_kept_as_text",
            Note::ColumnAlone => "column_alone",
            Note::InPieces => "may_be_one_table",
            Note::WordsLeftOut => "words_left_out",
            Note::HeadingsAgain => "may_be_two_tables",
        }
    }
}

/// The tables found, in page order, and what to tell the person about each page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub tables: Vec<Table>,
    /// 0-based pages.
    pub notes: Vec<(usize, Note)>,
    /// What each area held, in their order.
    pub areas: Vec<Marked>,
}

/// What is in an area marked on a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marked {
    /// Its place among the tables found; `None` when there was no text in it.
    pub table: Option<usize>,
    /// Its words, at most [`MAX_WORDS_SHOWN`], and their boxes on the page: for showing where
    /// its columns part.
    pub words: Vec<([f64; 4], String)>,
}

/// The most tables one export finds.
pub const MAX_TABLES: usize = 1_000;
/// The most words given of one area.
pub const MAX_WORDS_SHOWN: usize = 4_000;
/// The most areas that can be marked at once.
pub const MAX_AREAS: usize = 1_000;
/// Lines read from one page: far past what a page of tables has, and quick on a dense drawing.
const LINES: snap::Limits = snap::Limits { segments: 1_000_000, targets: 3_000_000, bytes: 128 << 20 };

/// The tables on `pages` (0-based), with what is in each of `areas` as a table of its own in
/// place of the tables found there that it overlaps. `progress` is told how many pages are done, and stops the search by
/// answering false. A page that cannot be read is an error, never an empty result.
pub fn find(source: &ExportSource, pages: &[usize], areas: &[Area], progress: impl FnMut(usize) -> bool) -> Result<Found, String> {
    crate::guard(|| find_inner(source, pages, areas, progress))?
}

fn find_inner(source: &ExportSource, pages: &[usize], areas: &[Area], mut progress: impl FnMut(usize) -> bool) -> Result<Found, String> {
    if areas.len() > MAX_AREAS {
        return Err(format!("at most {MAX_AREAS} areas can be taken at once"));
    }
    for a in areas {
        let [x0, y0, x1, y1] = a.rect;
        if !(a.rect.iter().all(|v| v.is_finite()) && x0 < x1 && y0 < y1) {
            return Err("an area needs a left edge before its right and a top above its bottom".into());
        }
    }
    let mut wanted: Vec<usize> = pages.iter().copied().chain(areas.iter().map(|a| a.page)).collect();
    wanted.sort_unstable();
    wanted.dedup();
    if let Some(p) = wanted.iter().find(|p| **p >= source.pages) {
        return Err(format!("page {} does not exist", p.saturating_add(1)));
    }
    let doc = Document::open_with_password(source.bytes.clone(), source.config.password.as_deref()).map_err(|e| e.to_string())?;
    let mut renderer = PageRenderer::new(source.bytes.clone(), source.config.clone());
    let search: std::collections::HashSet<usize> = pages.iter().copied().collect();
    let mut found = Found { areas: vec![Marked::default(); areas.len()], ..Found::default() };
    for (done, &page) in wanted.iter().enumerate() {
        if !progress(done) {
            return Err("stopped".into());
        }
        let failed = |e: String| format!("page {}: {e}", page + 1);
        let text = renderer.filtered_text(page, TextFilter::default()).map_err(failed)?;
        let mut input = PageInput::default();
        let mut line = None;
        let mut space = true;
        for (i, g) in text.glyphs.iter().enumerate() {
            let on = text.line_of.get(i).copied();
            space |= on != line || text.space_before.get(i).copied().unwrap_or(false) || g.text.starts_with(char::is_whitespace);
            line = on;
            if g.text.trim().is_empty() {
                space = true;
                continue;
            }
            input.glyphs.push(Glyph { text: g.text.clone(), rect: g.rect.map(f64::from), direction: g.direction.map(f64::from), starts_word: space });
            space = g.text.ends_with(char::is_whitespace);
        }
        if input.glyphs.is_empty() {
            found.notes.push((page, if is_damaged(&doc, page) { Note::Damaged } else { Note::NoText }));
            continue;
        }
        let mut partly = text.truncated;
        let lines = snap::geometry_with_limits(&doc, page, LINES).map_err(|e| failed(e.to_string()))?;
        partly |= lines.truncated || lines.unreadable > 0;
        // Where the page shows its origin and a step along each axis gives every other point.
        let shown = |at: [f64; 2]| pdfcraft_measure::user_to_view(&doc, page, at).map_err(|e| failed(e.to_string()));
        let ([ox, oy], [ux, uy], [vx, vy]) = (shown([0.0, 0.0])?, shown([1.0, 0.0])?, shown([0.0, 1.0])?);
        let place = |[x, y]: [f64; 2]| [ox + x * (ux - ox) + y * (vx - ox), oy + x * (uy - oy) + y * (vy - oy)];
        input.lines.extend(lines.segments().map(|[a, b]| {
            let ([ax, ay], [bx, by]) = (place(a), place(b));
            [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
        }));
        let before = found.tables.len();
        let overlaps = |r: &[f64; 4]| {
            areas.iter().filter(|a| a.page == page).any(|a| a.rect[0] < r[2] && r[0] < a.rect[2] && a.rect[1] < r[3] && r[1] < a.rect[3])
        };
        let mut on_page = if search.contains(&page) { tables::find(page, &input) } else { PageTables { page, ..PageTables::default() } };
        partly |= on_page.partly_read;
        let nothing = search.contains(&page) && on_page.tables.is_empty();
        let alone = on_page.lone_column && found.tables.last().is_some_and(|t| t.page + 1 == page);
        if let Some(last) = found.tables.last_mut().filter(|t| t.page + 1 == page) {
            match tables::rest_of(last, &on_page) {
                Some(rest) => on_page.tables.insert(0, rest),
                // The first page of figures after a table is not of it, and is in no other.
                None if nothing => last.left_out += on_page.top.len(),
                None => {
                    if let Some(first) = on_page.tables.first_mut() {
                        first.in_pieces |= tables::joins_unsurely(last, first);
                    }
                }
            }
        }
        on_page.tables.retain(|t| !overlaps(&t.rect));
        // Each table with the area it is of.
        let mut new: Vec<(Table, Option<usize>)> = on_page.tables.into_iter().map(|t| (t, None)).collect();
        for (i, a) in areas.iter().enumerate().filter(|(_, a)| a.page == page) {
            let taken = match &a.parts {
                Some(parts) => tables::take_at(page, &input, a.rect, parts),
                None => tables::take(page, &input, a.rect),
            };
            match taken {
                Some(t) => new.push((t, Some(i))),
                None => found.notes.push((page, Note::NoText)),
            }
            if let Some(m) = found.areas.get_mut(i) {
                m.words = tables::words_in(&input, a.rect, MAX_WORDS_SHOWN);
            }
        }
        new.sort_by(|(a, _), (b, _)| a.rect[1].total_cmp(&b.rect[1]).then(a.rect[0].total_cmp(&b.rect[0])));
        if new.is_empty() && !areas.iter().any(|a| a.page == page) {
            found.notes.push((page, if alone { Note::ColumnAlone } else { Note::NoTable }));
        }
        for (t, area) in new {
            if let Some(m) = area.and_then(|i| found.areas.get_mut(i)) {
                m.table = Some(found.tables.len());
            }
            found.tables.push(t);
        }
        if found.tables.len() > MAX_TABLES {
            return Err(format!("there are more than {MAX_TABLES} tables: choose fewer pages"));
        }
        let new = found.tables.get(before..).unwrap_or_default();
        if is_cut_short(&doc, page) {
            found.notes.push((page, Note::Damaged));
        }
        if partly {
            found.notes.push((page, Note::PartlyRead));
        }
        if new.iter().flat_map(|t| t.rows.iter().flatten()).any(|t| t.contains(unknown)) {
            found.notes.push((page, Note::UnknownLetters));
        }
    }
    for i in tables::may_be_two(&found.tables) {
        if let Some(t) = found.tables.get_mut(i) {
            t.headings_again = true;
        }
    }
    for (note, count) in [(Note::Crowded, Table::crowded as fn(&Table) -> usize), (Note::LeftOut, |t| t.left_out), (Note::Marked, Table::marked)] {
        found.notes.extend(found.tables.iter().filter(|t| count(t) > 0).map(|t| (t.page, note)));
    }
    for (note, holds) in [
        (Note::InPieces, (|t| t.in_pieces) as fn(&Table) -> bool),
        (Note::WordsLeftOut, |t| t.words_left_out > 0),
        (Note::HeadingsAgain, |t| t.headings_again),
    ] {
        found.notes.extend(found.tables.iter().filter(|t| holds(t)).map(|t| (t.page, note)));
    }
    found.notes.dedup();
    progress(wanted.len());
    Ok(found)
}

/// Whether the page has content the file does not hold, or holds in a form that can't be read.
fn is_damaged(doc: &Document, page: usize) -> bool {
    let Some(p) = pdfcraft_model::page_at(doc, page) else { return true };
    let Some(contents) = p.dict.get(b"Contents") else { return false };
    let contents = doc.resolve(contents);
    let missing = |o: &Object| !matches!(doc.resolve(o).as_ref(), Object::Stream(_));
    let gone = match contents.as_array() {
        Some(parts) => parts.iter().any(missing),
        None => missing(&contents),
    };
    gone || !reads_whole(doc, &contents) || snap::geometry_with_limits(doc, page, LINES).map_or(true, |g| g.unreadable > 0)
}

/// Whether every stream of a page's `contents` decodes with nothing wrong in it.
fn reads_whole(doc: &Document, contents: &Object) -> bool {
    let mut budget = DecodeBudget::page();
    let mut reads = |o: &Object| match doc.resolve(o).as_ref() {
        // Past the limit is not damage.
        Object::Stream(s) => budget.decode_strict(doc, s).is_ok() || budget.exhausted(),
        _ => true,
    };
    match contents.as_array() {
        Some(parts) => parts.iter().all(reads),
        None => reads(contents),
    }
}

/// Whether some of the page's content was read only up to where it is damaged.
fn is_cut_short(doc: &Document, page: usize) -> bool {
    let contents = pdfcraft_model::page_at(doc, page).and_then(|p| p.dict.get(b"Contents").cloned());
    contents.is_some_and(|c| DecodeBudget::page().decode_contents_with_damage(doc, &c).iter().any(|r| matches!(r, Ok((_, true)))))
}

/// A character that stands for one the file does not name. The bullets of symbol fonts are known.
fn unknown(c: char) -> bool {
    c == '\u{fffd}' || (('\u{e000}'..='\u{f8ff}').contains(&c) && !matches!(c, '\u{f0b7}' | '\u{f0a7}'))
}

/// `tables` as an Excel file, a worksheet each, with dates as text.
pub fn workbook(tables: &[Joined]) -> Result<Vec<u8>, String> {
    workbook_with(tables, Dates::Text)
}

/// As [`workbook`], with dates as `dates` says.
pub fn workbook_with(tables: &[Joined], dates: Dates) -> Result<Vec<u8>, String> {
    crate::guard(|| pdfcraft_export::xlsx::workbook(&tables::sheets_with(tables, dates)).map_err(|e| e.to_string()))?
}

/// `table` as a CSV file.
pub fn csv(table: &Joined) -> Result<Vec<u8>, String> {
    crate::guard(|| table.csv().into_bytes())
}

/// `table` as a copy puts it on the clipboard: as HTML, and as text with a tab between cells.
pub fn copied(table: &Joined, dates: Dates) -> Result<[String; 2], String> {
    crate::guard(|| [table.html(dates), table.tabbed()])
}
