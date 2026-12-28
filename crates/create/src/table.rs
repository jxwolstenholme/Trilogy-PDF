//! A table set on pages: a title, lines of text, a heading row repeated on every page, and wrapped cells.

use pdfcraft_cos::{Dict, Document, Object};
use pdfcraft_fonts::wrap_with;

use crate::text_font::{self, TextFont};
use crate::{CreateError, Pages, set_title};

/// What [`from_table`] sets.
#[derive(Clone, Debug)]
pub struct Table<'a> {
    pub title: &'a str,
    /// Paragraphs between the title and the table.
    pub lines: &'a [String],
    /// Each column's heading and its share of the width.
    pub columns: &'a [(&'a str, f64)],
    pub rows: &'a [Vec<String>],
    /// The page's width and height in points.
    pub page: (f64, f64),
}

/// Where a row was set: its 0-based page and its box in the page's space.
pub type RowPlace = (usize, [f64; 4]);

const MARGIN: f64 = 36.0;
const SIZE: f64 = 9.0;
const LINE: f64 = 11.5;
const PAD: f64 = 4.0;
/// The most lines one cell keeps, so that a hostile name can't fill page after page.
const MAX_CELL_LINES: usize = 12;

/// The text as the font can draw it: characters it can't are written as `[U+XXXX]`.
fn drawable(text: &str, inter: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push(' ');
        } else if inter {
            out.push(text_font::drawn_as(c));
        } else if pdfcraft_fonts::first_undrawable(c.encode_utf8(&mut [0; 4])).is_none() {
            out.push(c);
        } else {
            out.push_str(&format!("[U+{:04X}]", u32::from(c)));
        }
    }
    out
}

struct Setter {
    font: TextFont,
    inter: bool,
    page: (f64, f64),
    /// The pages set so far.
    done: Vec<Vec<u8>>,
    content: Vec<u8>,
    /// The height left to write below, from the page's bottom.
    y: f64,
}

impl Setter {
    fn wrapped(&self, text: &str, size: f64, width: f64) -> Vec<String> {
        wrap_with(&drawable(text, self.inter), size, width.max(size), |s, size| self.font.width(s, size))
    }

    fn text(&mut self, line: &str, x: f64, y: f64, size: f64) -> Result<(), CreateError> {
        self.content.extend(format!("BT /F1 {size} Tf {x:.3} {y:.3} Td ").into_bytes());
        self.content.extend(self.font.show(line)?);
        self.content.extend_from_slice(b" Tj ET\n");
        Ok(())
    }

    fn turn_page(&mut self) {
        self.done.push(std::mem::take(&mut self.content));
        self.y = self.page.1 - MARGIN;
    }
}

/// A document that holds `table`, and where each row is.
pub fn from_table(table: &Table) -> Result<(Document, Vec<RowPlace>), CreateError> {
    let (w, h) = table.page;
    let shares: f64 = table.columns.iter().map(|c| c.1).sum();
    if !(w.is_finite() && h.is_finite() && w >= 200.0 && h >= 200.0 && shares.is_finite() && shares > 0.0 && table.columns.iter().all(|c| c.1 > 0.0))
    {
        return Err(CreateError::Invalid("a table needs columns and a page to stand on".into()));
    }
    let all = std::iter::once(table.title)
        .chain(table.lines.iter().map(String::as_str))
        .chain(table.columns.iter().map(|c| c.0))
        .chain(table.rows.iter().flatten().map(String::as_str));
    let all = all.collect::<Vec<_>>().join("\n");
    let inter = pdfcraft_fonts::first_undrawable(&all.replace('\n', " ")).is_some() && text_font::first_missing(&all).is_none();
    let mut doc = Document::new_empty();
    let font = if inter { TextFont::inter(&mut doc)? } else { TextFont::helvetica(&mut doc) };
    let mut set = Setter { font, inter, page: table.page, done: Vec::new(), content: Vec::new(), y: h - MARGIN };
    let inside = w - 2.0 * MARGIN;
    for line in set.wrapped(table.title, 16.0, inside) {
        set.y -= 20.0;
        let y = set.y;
        set.text(&line, MARGIN, y + 4.0, 16.0)?;
    }
    for line in table.lines {
        for line in set.wrapped(line, SIZE, inside).into_iter().take(MAX_CELL_LINES) {
            set.y -= LINE;
            let y = set.y;
            set.text(&line, MARGIN, y, SIZE)?;
        }
    }
    set.y -= LINE;
    let mut x = MARGIN;
    let columns: Vec<(f64, f64)> = table
        .columns
        .iter()
        .map(|(_, share)| {
            let at = (x, inside * share / shares);
            x += at.1;
            at
        })
        .collect();
    let heading: Vec<String> = table.columns.iter().map(|c| c.0.to_owned()).collect();
    let row_of = |set: &Setter, cells: &[String]| {
        let cells: Vec<Vec<String>> = cells
            .iter()
            .zip(&columns)
            .map(|(cell, (_, width))| {
                let mut lines = set.wrapped(cell, SIZE, width - 2.0 * PAD);
                if lines.len() > MAX_CELL_LINES {
                    lines.truncate(MAX_CELL_LINES - 1);
                    lines.push("...".into());
                }
                lines
            })
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(1).max(1) as f64 * LINE + 2.0 * PAD;
        (cells, height)
    };
    let draw = |set: &mut Setter, (cells, height): (Vec<Vec<String>>, f64), shade: bool| -> Result<[f64; 4], CreateError> {
        let bottom = set.y - height;
        if shade {
            set.content.extend(format!("q 0.9 g {MARGIN} {bottom:.3} {inside:.3} {height:.3} re f Q\n").into_bytes());
        }
        set.content.extend(format!("q 0.6 G 0.5 w {MARGIN} {bottom:.3} m {:.3} {bottom:.3} l S Q\n", MARGIN + inside).into_bytes());
        for (lines, (x, _)) in cells.iter().zip(&columns) {
            let mut y = set.y - PAD - SIZE;
            for line in lines {
                set.text(line, x + PAD, y, SIZE)?;
                y -= LINE;
            }
        }
        set.y = bottom;
        Ok([MARGIN, bottom, MARGIN + inside, bottom + height])
    };
    let head = row_of(&set, &heading);
    if set.y - head.1 < MARGIN * 2.0 {
        set.turn_page();
    }
    draw(&mut set, head.clone(), true)?;
    let mut places = Vec::with_capacity(table.rows.len());
    for cells in table.rows {
        let row = row_of(&set, cells);
        if set.y - row.1 < MARGIN {
            set.turn_page();
            draw(&mut set, head.clone(), true)?;
        }
        let page = set.done.len();
        let place = draw(&mut set, row, false)?;
        places.push((page, place));
    }
    set.turn_page();
    let mut tree = Pages::of(&doc)?;
    for content in set.done {
        let mut fonts = Dict::new();
        fonts.set(b"F1".to_vec(), Object::Ref(set.font.font()));
        let mut resources = Dict::new();
        resources.set(b"Font".to_vec(), Object::Dict(fonts));
        tree.add(&mut doc, w, h, resources, Some(content));
    }
    tree.finish(&mut doc)?;
    set_title(&mut doc, table.title);
    Ok((doc, places))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize, cell: &str) -> Vec<Vec<String>> {
        (0..n).map(|i| vec![format!("A-{i}"), cell.to_owned()]).collect()
    }

    fn table<'a>(lines: &'a [String], rows: &'a [Vec<String>]) -> Table<'a> {
        Table { title: "Summary", lines, columns: &[("Sheet", 1.0), ("Notes", 3.0)], rows, page: (842.0, 595.0) }
    }

    #[test]
    fn rows_stay_whole_on_their_page_in_order_and_the_heading_repeats() {
        let rows = rows(
            120,
            "a note that goes on for long enough to need a second line in the column it is given, which is not wide, and then some more words",
        );
        let (doc, places) = from_table(&table(&["First line".into()], &rows)).unwrap();
        let pages = pdfcraft_model::pages(&doc);
        assert_eq!(places.len(), rows.len());
        assert!(pages.len() > 1 && places.last().unwrap().0 == pages.len() - 1);
        for pair in places.windows(2) {
            let ((p, a), (q, b)) = (pair[0], pair[1]);
            assert!(q > p || (q == p && b[3] <= a[1] + 0.01), "each below the last");
        }
        assert!(places.iter().all(|(_, r)| r[1] >= MARGIN - 0.01 && r[3] <= 595.0 && r[0] >= 0.0 && r[2] <= 842.0));
        for page in &pages {
            let content = doc.resolve(page.dict.get(b"Contents").unwrap());
            let Object::Stream(s) = &*content else { panic!("no content") };
            assert!(String::from_utf8_lossy(&s.decoded().unwrap()).contains("(Sheet)"));
        }
    }

    #[test]
    fn names_no_font_can_draw_and_endless_cells_still_make_a_table() {
        let rows = vec![vec!["図面-1\u{7}".to_owned(), "x ".repeat(20_000)], vec![String::new()]];
        let (doc, places) = from_table(&table(&[], &rows)).unwrap();
        assert_eq!((places.len(), pdfcraft_model::pages(&doc).len()), (2, 1));
        let greek = vec![vec!["Σχέδιο".to_owned(), "ok".to_owned()]];
        assert!(from_table(&table(&[], &greek)).is_ok());
        assert!(from_table(&Table { page: (f64::NAN, 10.0), ..table(&[], &greek) }).is_err());
    }
}
