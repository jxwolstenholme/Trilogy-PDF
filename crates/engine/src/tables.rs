//! Tables on a document's pages, for Export to Excel. The window, the command line and the
//! automation tool all find tables with [`find`] and write them with [`workbook`].

use pdfcraft_export::tables::{self, Glyph, PageInput};
pub use pdfcraft_export::tables::{Joined, Table, joined};
use pdfcraft_measure::snap;
use pdfcraft_render::{PageRenderer, text::TextFilter};

use crate::export::ExportSource;

/// Part of a page the person marked as a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// 0-based.
    pub page: usize,
    /// `[x0, y0, x1, y1]` in points from the top left of the page as shown.
    pub rect: [f64; 4],
}

/// Something about a page, or an area marked on it, that the person has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Note {
    /// There is no text to read: a scan, or a drawing whose letters are lines.
    NoText,
    NoTable,
    /// The page has more on it than is read, so a table or some of its text may be missing.
    PartlyRead,
    /// The file does not say which characters some of a table's letters stand for.
    UnknownLetters,
}

impl Note {
    pub fn id(self) -> &'static str {
        match self {
            Note::NoText => "no_text",
            Note::NoTable => "no_table",
            Note::PartlyRead => "partly_read",
            Note::UnknownLetters => "unknown_letters",
        }
    }
}

/// The tables found, in page order, and what to tell the person about each page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub tables: Vec<Table>,
    /// 0-based pages.
    pub notes: Vec<(usize, Note)>,
}

/// The most tables one export finds.
pub const MAX_TABLES: usize = 1_000;
/// The most areas that can be marked at once.
pub const MAX_AREAS: usize = 1_000;
/// Lines read from one page: far past what a page of tables has, and quick on a dense drawing.
const LINES: snap::Limits = snap::Limits { segments: 1_000_000, targets: 3_000_000, bytes: 128 << 20 };

/// The tables on `pages` (0-based), or, when `areas` are given, what is in each of those as a
/// table of its own. `progress` is told how many pages are done, and stops the search by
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
    let mut wanted: Vec<usize> = if areas.is_empty() { pages.to_vec() } else { areas.iter().map(|a| a.page).collect() };
    wanted.sort_unstable();
    wanted.dedup();
    if let Some(p) = wanted.iter().find(|p| **p >= source.pages) {
        return Err(format!("page {} does not exist", p.saturating_add(1)));
    }
    let doc = pdfcraft_cos::Document::open_with_password(source.bytes.clone(), source.config.password.as_deref()).map_err(|e| e.to_string())?;
    let mut renderer = PageRenderer::new(source.bytes.clone(), source.config.clone());
    let mut found = Found::default();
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
            found.notes.push((page, Note::NoText));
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
        if areas.is_empty() {
            let on_page = tables::find(page, &input);
            partly |= on_page.partly_read;
            found.tables.extend(on_page.tables);
        } else {
            for a in areas.iter().filter(|a| a.page == page) {
                match tables::take(page, &input, a.rect) {
                    Some(t) => found.tables.push(t),
                    None => found.notes.push((page, Note::NoText)),
                }
            }
        }
        if found.tables.len() > MAX_TABLES {
            return Err(format!("there are more than {MAX_TABLES} tables: choose fewer pages"));
        }
        let new = found.tables.get(before..).unwrap_or_default();
        if new.is_empty() && areas.is_empty() {
            found.notes.push((page, Note::NoTable));
        }
        if partly {
            found.notes.push((page, Note::PartlyRead));
        }
        if new.iter().flat_map(|t| t.rows.iter().flatten()).any(|t| t.contains(unknown)) {
            found.notes.push((page, Note::UnknownLetters));
        }
    }
    found.notes.dedup();
    progress(wanted.len());
    Ok(found)
}

/// A character that stands for one the file does not name. The bullets of symbol fonts are known.
fn unknown(c: char) -> bool {
    c == '\u{fffd}' || (('\u{e000}'..='\u{f8ff}').contains(&c) && !matches!(c, '\u{f0b7}' | '\u{f0a7}'))
}

/// `tables` as an Excel file, a worksheet each.
pub fn workbook(tables: &[Joined]) -> Result<Vec<u8>, String> {
    crate::guard(|| pdfcraft_export::xlsx::workbook(&tables::sheets(tables)).map_err(|e| e.to_string()))?
}
