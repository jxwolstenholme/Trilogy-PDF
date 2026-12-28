//! Writes Excel workbooks (.xlsx) of plain worksheets: text and numbers, bold heading rows and
//! column widths. Text is always text: a cell never holds a formula.
//!
//! ```
//! use pdfcraft_export::xlsx::{Cell, NumberFormat, Row, Sheet, workbook};
//! let sheet = Sheet::new("Areas")
//!     .with_widths([24.0, 12.0])
//!     .with_row(Row::heading(["Room", "Area"]))
//!     .with_row(Row::new([Cell::text("Lobby"), Cell::number(1250.5, NumberFormat::decimals(1))]));
//! let bytes = workbook(&[sheet])?;
//! # assert!(bytes.starts_with(b"PK"));
//! # Ok::<(), pdfcraft_export::xlsx::Error>(())
//! ```

use std::collections::{HashMap, HashSet};
use std::fmt;

use craft_xlsx as x;

/// The most rows and columns a worksheet holds: Excel's own limits.
pub const MAX_ROWS: usize = x::MAX_ROWS as usize;
pub const MAX_COLS: usize = x::MAX_COLS as usize;
/// The most cells in one workbook. This is ours: it bounds the memory writing takes.
pub const MAX_CELLS: usize = 2_000_000;
/// The most worksheets in one workbook. Also ours.
pub const MAX_SHEETS: usize = 2_000;
/// The most characters (UTF-16 units) Excel keeps in one cell.
pub const MAX_CELL_CHARS: usize = 32_767;
/// The longest worksheet name Excel opens, in UTF-16 units.
pub const MAX_NAME_CHARS: usize = 31;

/// Decimal places a [`NumberFormat`] shows at most: Excel's limit.
const MAX_DECIMALS: u8 = 30;
/// The widest a column can be, in characters.
const MAX_WIDTH: f64 = 255.0;

/// Why a workbook was not written. Nothing is cut short to make it fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No worksheets: Excel does not open such a file.
    NoSheets,
    TooManySheets(usize),
    TooManyRows {
        sheet: String,
        rows: usize,
    },
    TooManyColumns {
        sheet: String,
        columns: usize,
    },
    /// The workbook has more than [`MAX_CELLS`] cells.
    TooManyCells,
    /// A cell's text is longer than [`MAX_CELL_CHARS`].
    TextTooLong {
        sheet: String,
        cell: String,
    },
    /// A number cell holds NaN or an infinity.
    NotANumber {
        sheet: String,
        cell: String,
    },
    Write(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoSheets => write!(f, "there is nothing to put in the workbook"),
            Error::TooManySheets(n) => write!(f, "{n} worksheets is more than the limit of {MAX_SHEETS}"),
            Error::TooManyRows { sheet, rows } => write!(f, "worksheet \"{sheet}\" has {rows} rows; the limit is {MAX_ROWS}"),
            Error::TooManyColumns { sheet, columns } => write!(f, "worksheet \"{sheet}\" has {columns} columns; the limit is {MAX_COLS}"),
            Error::TooManyCells => write!(f, "the workbook has more than {MAX_CELLS} cells"),
            Error::TextTooLong { sheet, cell } => {
                write!(f, "the text in cell {cell} of worksheet \"{sheet}\" is longer than the {MAX_CELL_CHARS} characters a cell holds")
            }
            Error::NotANumber { sheet, cell } => write!(f, "cell {cell} of worksheet \"{sheet}\" is not a finite number"),
            Error::Write(e) => write!(f, "the workbook could not be written: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// What a number counts, which decides the sign shown with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Unit {
    #[default]
    Plain,
    /// The cell holds the fraction: `0.125` shows as `12.5%`.
    Percent,
    Pounds,
    Euros,
    Dollars,
    /// The cell holds days as Excel counts them, shown day first: `25/12/2026`. See [`day`].
    Date,
}

/// `date` as the number Excel keeps for it; `None` before March 1900, where Excel's count of
/// days goes wrong.
pub fn day(date: chrono::NaiveDate) -> Option<f64> {
    let start = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let first = chrono::NaiveDate::from_ymd_opt(1900, 3, 1)?;
    (date >= first).then(|| date.signed_duration_since(start).num_days() as f64)
}

/// How a number is shown. The cell keeps the full value whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NumberFormat {
    pub unit: Unit,
    /// Commas between thousands.
    pub thousands: bool,
    pub decimals: u8,
    /// Negative numbers in brackets, as accounts have them, instead of with a minus sign.
    pub brackets: bool,
}

impl NumberFormat {
    /// Digits only: `1250`.
    pub fn plain() -> Self {
        Self::default()
    }

    /// `1,250`.
    pub fn thousands() -> Self {
        NumberFormat { thousands: true, ..Self::default() }
    }

    /// `1,250.50` for 2 places.
    pub fn decimals(places: u8) -> Self {
        NumberFormat { thousands: true, decimals: places, ..Self::default() }
    }

    /// `12.5%` for 1 place, from the fraction `0.125`.
    pub fn percent(places: u8) -> Self {
        NumberFormat { unit: Unit::Percent, decimals: places, ..Self::default() }
    }

    /// `£1,250` for 0 places.
    pub fn pounds(places: u8) -> Self {
        NumberFormat { unit: Unit::Pounds, thousands: true, decimals: places, ..Self::default() }
    }

    /// `25/12/2026`, of the number [`day`] gives.
    pub fn date() -> Self {
        NumberFormat { unit: Unit::Date, ..Self::default() }
    }

    /// The format code Excel stores.
    pub fn code(self) -> String {
        if self.unit == Unit::Date {
            return "dd/mm/yyyy".into();
        }
        let mut digits = String::from(if self.thousands { "#,##0" } else { "0" });
        if self.decimals > 0 {
            digits.push('.');
            digits.extend(std::iter::repeat_n('0', usize::from(self.decimals.min(MAX_DECIMALS))));
        }
        let shown = match self.unit {
            Unit::Plain | Unit::Date => digits,
            Unit::Percent => digits + "%",
            Unit::Pounds => format!("\"£\"{digits}"),
            Unit::Euros => format!("\"€\"{digits}"),
            Unit::Dollars => format!("\"$\"{digits}"),
        };
        match (self.brackets, self.unit) {
            // `_)` leaves the width of the bracket, so the digits stay in line.
            (true, _) => format!("{shown}_);({shown})"),
            // Without this Excel would show the minus sign after the currency sign.
            (false, Unit::Plain | Unit::Percent | Unit::Date) => shown,
            (false, _) => format!("{shown};-{shown}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Cell {
    #[default]
    Empty,
    /// Shown as written, whatever it looks like (`=A1`, `007`).
    Text(String),
    Number(f64, NumberFormat),
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Self {
        Cell::Text(s.into())
    }

    pub fn number(v: f64, format: NumberFormat) -> Self {
        Cell::Number(v, format)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub bold: bool,
}

impl Row {
    pub fn new(cells: impl IntoIterator<Item = Cell>) -> Self {
        Row { cells: cells.into_iter().collect(), bold: false }
    }

    /// A bold row of text.
    pub fn heading<S: Into<String>>(cells: impl IntoIterator<Item = S>) -> Self {
        Row { cells: cells.into_iter().map(|s| Cell::Text(s.into())).collect(), bold: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    /// The wanted name. [`sheet_names`] makes it one Excel accepts.
    pub name: String,
    pub rows: Vec<Row>,
    /// Column widths in characters, from the first column. A column without one, or with one
    /// that is not a positive number, keeps the default width.
    pub widths: Vec<f64>,
}

impl Sheet {
    pub fn new(name: impl Into<String>) -> Self {
        Sheet { name: name.into(), ..Self::default() }
    }

    pub fn with_widths(mut self, widths: impl IntoIterator<Item = f64>) -> Self {
        self.widths = widths.into_iter().collect();
        self
    }

    pub fn with_row(mut self, row: Row) -> Self {
        self.rows.push(row);
        self
    }
}

/// `wanted` as names Excel accepts, in the same order: without the characters it forbids, at
/// most [`MAX_NAME_CHARS`] long, never blank and all different (Excel ignores case).
pub fn sheet_names<S: AsRef<str>>(wanted: &[S]) -> Vec<String> {
    let mut taken: HashSet<String> = HashSet::new();
    // The number to try next for each base, so many sheets of one name stay quick.
    let mut next: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::with_capacity(wanted.len());
    for (i, w) in wanted.iter().enumerate() {
        let clean: String = w
            .as_ref()
            .chars()
            .map(|c| if c.is_control() || matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']') { ' ' } else { c })
            .take(MAX_NAME_CHARS * 4)
            .collect();
        let mut base = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        // Excel refuses an apostrophe at either end.
        base = cut(base.trim_matches(['\'', ' ']), MAX_NAME_CHARS);
        if base.is_empty() {
            base = format!("Sheet{}", i + 1);
        }
        // Excel keeps this name for itself.
        if base.eq_ignore_ascii_case("history") {
            base.push('_');
        }
        let mut name = base.clone();
        let n = next.entry(base.to_lowercase()).or_insert(2);
        while taken.contains(&name.to_lowercase()) {
            let suffix = format!(" ({n})");
            name = cut(&base, MAX_NAME_CHARS - suffix.len()) + &suffix;
            *n += 1;
        }
        taken.insert(name.to_lowercase());
        out.push(name);
    }
    out
}

/// The start of `s` that fits in `max` UTF-16 units, without a trailing space or apostrophe.
fn cut(s: &str, max: usize) -> String {
    let mut units = 0;
    let kept: String = s
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= max
        })
        .collect();
    kept.trim_end_matches([' ', '\'']).to_string()
}

/// Text Excel would read as a formula or a number if the person edited the cell and pressed
/// Enter. Such cells are marked as text, so it stays what it is then too.
fn needs_quote(s: &str) -> bool {
    s.starts_with(['=', '+', '-', '@']) || (s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '(' | '£' | '$' | '€' | '.')))
}

/// One way a cell looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Look {
    bold: bool,
    format: Option<NumberFormat>,
    quote: bool,
    wrap: bool,
}

/// The distinct looks used, numbered as the styles part lists them.
struct Looks {
    list: Vec<Look>,
    index: HashMap<Look, u32>,
}

impl Looks {
    fn id(&mut self, look: Look) -> u32 {
        let next = self.list.len() as u32;
        *self.index.entry(look).or_insert_with(|| {
            self.list.push(look);
            next
        })
    }

    fn styles(&self) -> x::Styles {
        let font = |bold: bool| x::Font {
            name: Some("Calibri".into()),
            size: Some(11.0),
            bold: bold.then_some(true),
            family: Some(2),
            ..x::Font::default()
        };
        let fill = |pattern| x::Fill::Pattern(x::PatternFill { pattern, ..x::PatternFill::default() });
        let mut styles = x::Styles {
            fonts: vec![font(false), font(true)],
            // Excel takes the first two fills to be these, whatever the file says.
            fills: vec![fill(Some(x::Pattern::None)), fill(Some(x::Pattern::Gray125))],
            borders: vec![x::Border::default()],
            cell_style_xfs: vec![x::Xf::default()],
            cell_styles: vec![x::CellStyle { name: "Normal".into(), builtin_id: Some(0), ..x::CellStyle::default() }],
            ..x::Styles::default()
        };
        let mut custom: HashMap<String, u32> = HashMap::new();
        for look in &self.list {
            let mut xf = x::Xf { xf_id: Some(0), font_id: u32::from(look.bold), quote_prefix: look.quote, ..x::Xf::default() };
            if look.bold {
                xf.el.set_attr("applyFont", "1");
            }
            if let Some(format) = look.format {
                let code = format.code();
                xf.num_fmt_id = x::builtin_format_id(&code).unwrap_or_else(|| {
                    // Ids below 164 are Excel's own.
                    let next = 164 + custom.len() as u32;
                    *custom.entry(code.clone()).or_insert_with(|| {
                        styles.num_fmts.push((next, code));
                        next
                    })
                });
                xf.el.set_attr("applyNumberFormat", "1");
            }
            if look.wrap {
                xf.alignment = Some(x::Alignment { wrap_text: true, vertical: Some(x::VAlign::Top), ..x::Alignment::default() });
                xf.el.set_attr("applyAlignment", "1");
            }
            styles.cell_xfs.push(xf);
        }
        styles
    }
}

/// [`workbook`], with the first `rows` rows of every sheet kept in view while the rest scrolls.
pub fn workbook_with_frozen_rows(sheets: &[Sheet], rows: u32) -> Result<Vec<u8>, Error> {
    write(sheets, rows)
}

/// The bytes of an .xlsx file holding `sheets`, in order.
pub fn workbook(sheets: &[Sheet]) -> Result<Vec<u8>, Error> {
    write(sheets, 0)
}

fn write(sheets: &[Sheet], frozen: u32) -> Result<Vec<u8>, Error> {
    if sheets.is_empty() {
        return Err(Error::NoSheets);
    }
    if sheets.len() > MAX_SHEETS {
        return Err(Error::TooManySheets(sheets.len()));
    }
    let wanted: Vec<&str> = sheets.iter().map(|s| s.name.as_str()).collect();
    let names = sheet_names(&wanted);
    let mut cells = 0usize;
    for (sheet, name) in sheets.iter().zip(&names) {
        if sheet.rows.len() > MAX_ROWS {
            return Err(Error::TooManyRows { sheet: name.clone(), rows: sheet.rows.len() });
        }
        let columns = sheet.rows.iter().map(|r| r.cells.len()).chain([sheet.widths.len()]).max().unwrap_or(0);
        if columns > MAX_COLS {
            return Err(Error::TooManyColumns { sheet: name.clone(), columns });
        }
        cells = sheet.rows.iter().fold(cells, |n, r| n.saturating_add(r.cells.len()));
    }
    if cells > MAX_CELLS {
        return Err(Error::TooManyCells);
    }

    let mut looks = Looks { list: Vec::new(), index: HashMap::new() };
    // The first format is what every empty cell uses.
    looks.id(Look::default());
    let mut strings: Vec<x::StringItem> = Vec::new();
    let mut string_index: HashMap<&str, u32> = HashMap::new();
    let mut doc = x::Document::default();
    for (i, (sheet, name)) in sheets.iter().zip(&names).enumerate() {
        let mut ws = x::Worksheet::default();
        for (r, row) in sheet.rows.iter().enumerate() {
            let mut out = x::Row { index: r as u32, ..x::Row::default() };
            for (c, cell) in row.cells.iter().enumerate() {
                let at = x::CellRef::new(r as u32, c as u32);
                let (value, look) = match cell {
                    Cell::Empty => continue,
                    Cell::Text(s) if s.is_empty() => continue,
                    Cell::Text(s) => {
                        if s.encode_utf16().count() > MAX_CELL_CHARS {
                            return Err(Error::TextTooLong { sheet: name.clone(), cell: at.a1() });
                        }
                        let next = strings.len() as u32;
                        let id = *string_index.entry(s).or_insert_with(|| {
                            strings.push(x::StringItem::plain(s));
                            next
                        });
                        (x::CellValue::Shared(id), Look { bold: row.bold, format: None, quote: needs_quote(s), wrap: s.contains('\n') })
                    }
                    Cell::Number(v, _) if !v.is_finite() => return Err(Error::NotANumber { sheet: name.clone(), cell: at.a1() }),
                    Cell::Number(v, format) => (x::CellValue::Number(*v), Look { bold: row.bold, format: Some(*format), quote: false, wrap: false }),
                };
                out.cells.push(x::Cell { at, style: looks.id(look), value, ..x::Cell::default() });
            }
            if !out.cells.is_empty() {
                ws.rows.push(out);
            }
        }
        for (c, w) in sheet.widths.iter().enumerate().filter(|(_, w)| w.is_finite() && **w > 0.0) {
            let (first, last) = (c as u32, c as u32);
            ws.part.columns.push(x::Column { first, last, width: Some(w.min(MAX_WIDTH)), custom_width: true, ..x::Column::default() });
        }
        if frozen > 0 && (frozen as usize) < sheet.rows.len() {
            let pane = x::Pane {
                y_split: Some(f64::from(frozen)),
                top_left_cell: Some(x::CellRef::new(frozen, 0).a1()),
                active_pane: Some("bottomLeft".into()),
                state: Some("frozen".into()),
                ..x::Pane::default()
            };
            ws.part.features.views.push(x::SheetView { workbook_view_id: Some(0), pane: Some(pane), ..x::SheetView::default() });
        }
        doc.workbook.sheets.push(x::SheetEntry {
            name: name.clone(),
            sheet_id: i as u32 + 1,
            visibility: x::Visibility::Visible,
            rel_id: String::new(),
            kind: x::SheetKind::Worksheet,
            part: None,
        });
        doc.worksheets.push(Some(ws));
    }
    doc.styles = Some(looks.styles());
    doc.shared_strings = strings;
    doc.write().map_err(|e| Error::Write(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> x::Document {
        let doc = x::Document::read(bytes, &x::Limits::default()).unwrap();
        assert!(doc.warnings.is_empty(), "{:?}", doc.warnings);
        doc
    }

    fn cell<'a>(doc: &'a x::Document, sheet: usize, a1: &str) -> Option<&'a x::Cell> {
        let at = x::CellRef::parse(a1).unwrap();
        doc.worksheets[sheet].as_ref().unwrap().rows.iter().flat_map(|r| &r.cells).find(|c| c.at == at)
    }

    fn value(doc: &x::Document, sheet: usize, a1: &str) -> x::Value {
        cell(doc, sheet, a1).map(|c| c.value.resolve(&doc.shared_strings, false)).unwrap_or_default()
    }

    fn format<'a>(doc: &'a x::Document, a1: &str) -> &'a str {
        doc.styles.as_ref().unwrap().cell_number_format(cell(doc, 0, a1).unwrap().style).unwrap()
    }

    #[test]
    fn text_and_numbers_come_back_where_they_were_put() {
        let sheet = Sheet::new("Rents")
            .with_widths([20.0, f64::NAN, 12.0])
            .with_row(Row::heading(["Unit", "", "Rent"]))
            .with_row(Row::new([Cell::text("Flat 1"), Cell::Empty, Cell::number(-1250.55, NumberFormat::pounds(2))]))
            .with_row(Row::default())
            .with_row(Row::new([Cell::number(0.125, NumberFormat::percent(1)), Cell::number(1234567.0, NumberFormat::thousands())]));
        let doc = read(&workbook(&[sheet, Sheet::new("Empty")]).unwrap());
        assert_eq!(doc.workbook.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Rents", "Empty"]);
        assert_eq!(value(&doc, 0, "A1"), x::Value::text("Unit"));
        assert_eq!(value(&doc, 0, "B1"), x::Value::Empty);
        assert_eq!(value(&doc, 0, "A2"), x::Value::text("Flat 1"));
        assert_eq!(value(&doc, 0, "C2"), x::Value::Number(-1250.55));
        assert_eq!(value(&doc, 0, "A4"), x::Value::Number(0.125));
        assert_eq!(value(&doc, 0, "B4"), x::Value::Number(1234567.0));
        assert!(format(&doc, "C2").contains('£') && format(&doc, "C2").contains("#,##0.00"));
        assert_eq!(format(&doc, "A4"), "0.0%");
        assert_eq!(format(&doc, "B4"), "#,##0");
        let styles = doc.styles.as_ref().unwrap();
        let bold = |a1: &str| styles.fonts[styles.cell_xfs[cell(&doc, 0, a1).unwrap().style as usize].font_id as usize].bold == Some(true);
        assert!(bold("A1") && bold("C1") && !bold("A2") && !bold("C2"));
        let columns = &doc.worksheets[0].as_ref().unwrap().part.columns;
        assert_eq!(columns.iter().map(|c| (c.first, c.width)).collect::<Vec<_>>(), [(0, Some(20.0)), (2, Some(12.0))]);
    }

    #[test]
    fn frozen_rows_stay_in_view_and_none_are_frozen_unasked() {
        let sheet = Sheet::new("T").with_row(Row::heading(["Unit"])).with_row(Row::new([Cell::text("Flat 1")]));
        let pane = |bytes: Vec<u8>| read(&bytes).worksheets[0].as_ref().unwrap().part.features.views.first().and_then(|v| v.pane.clone());
        assert_eq!(pane(workbook(std::slice::from_ref(&sheet)).unwrap()), None);
        let frozen = pane(workbook_with_frozen_rows(&[sheet], 1).unwrap()).expect("a pane");
        assert_eq!((frozen.y_split, frozen.top_left_cell.as_deref(), frozen.state.as_deref()), (Some(1.0), Some("A2"), Some("frozen")));
    }

    #[test]
    fn text_is_never_a_formula_and_survives_awkward_characters() {
        let texts =
            ["=1+1", "+44 20 7946 0000", "-20", "@SUM(A1)", "007", "a & <b> \"c\"", " spaced ", "two\nlines", "\u{1}_x0041_", "£5", "東京 🏠"];
        let sheet = Sheet::new("T").with_row(Row::new(texts.map(Cell::text)));
        let doc = read(&workbook(&[sheet]).unwrap());
        let row = &doc.worksheets[0].as_ref().unwrap().rows[0];
        for (cell, text) in row.cells.iter().zip(texts) {
            assert!(cell.formula.is_none());
            assert_eq!(cell.value.resolve(&doc.shared_strings, false), x::Value::text(text));
        }
        assert_eq!(row.cells.len(), texts.len());
        // Marked as text, so editing the cell in Excel does not turn it into a formula either.
        let quoted = |a1: &str| doc.styles.as_ref().unwrap().cell_xfs[cell(&doc, 0, a1).unwrap().style as usize].quote_prefix;
        assert!(["A1", "B1", "C1", "D1", "E1"].into_iter().all(quoted) && !quoted("F1"));
    }

    #[test]
    fn sheet_names_are_ones_excel_accepts() {
        let long = "x".repeat(60);
        let wanted =
            ["Page 1", "page 1", "a/b:c*?[d]\\", "", "'quoted'", &long, &long, "History", "🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠🏠", "Page 1 (2)", "''"];
        let names = sheet_names(&wanted);
        assert_eq!(names.len(), wanted.len());
        for n in &names {
            assert!((1..=MAX_NAME_CHARS).contains(&n.encode_utf16().count()), "{n:?}");
            assert!(!n.contains([':', '\\', '/', '?', '*', '[', ']']) && !n.starts_with('\'') && !n.ends_with('\''), "{n:?}");
            assert!(!n.eq_ignore_ascii_case("history"));
        }
        let distinct: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
        assert_eq!(distinct.len(), names.len(), "{names:?}");
        assert_eq!(names[0], "Page 1");
        assert_eq!(names[2], "a b c d");
    }

    #[test]
    fn what_excel_cannot_hold_is_refused_not_cut() {
        let one = |c: Cell| workbook(&[Sheet::new("S").with_row(Row::new([Cell::Empty, c]))]);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(one(Cell::number(v, NumberFormat::plain())), Err(Error::NotANumber { sheet: "S".into(), cell: "B1".into() }));
        }
        assert!(one(Cell::text("a".repeat(MAX_CELL_CHARS))).is_ok());
        assert_eq!(one(Cell::text("a".repeat(MAX_CELL_CHARS + 1))), Err(Error::TextTooLong { sheet: "S".into(), cell: "B1".into() }));
        assert_eq!(workbook(&[]), Err(Error::NoSheets));
        let wide = Sheet::new("W").with_row(Row { cells: vec![Cell::Empty; MAX_COLS + 1], bold: false });
        assert!(matches!(workbook(&[wide]), Err(Error::TooManyColumns { .. })));
        let tall = Sheet { rows: vec![Row::default(); MAX_ROWS + 1], ..Sheet::new("T") };
        assert!(matches!(workbook(&[tall]), Err(Error::TooManyRows { .. })));
        let big = Sheet { rows: vec![Row { cells: vec![Cell::Empty; 10_000], bold: false }; MAX_CELLS / 10_000 + 1], ..Sheet::new("B") };
        assert_eq!(workbook(&[big]), Err(Error::TooManyCells));
        assert!(matches!(workbook(&vec![Sheet::new("S"); MAX_SHEETS + 1]), Err(Error::TooManySheets(_))));
    }

    #[test]
    fn negative_money_can_be_in_brackets() {
        let brackets = NumberFormat { brackets: true, ..NumberFormat::pounds(0) };
        let sheet = Sheet::new("N").with_row(Row::new([Cell::number(-3400.0, brackets), Cell::number(-3400.0, NumberFormat::pounds(0))]));
        let doc = read(&workbook(&[sheet]).unwrap());
        assert_eq!(value(&doc, 0, "A1"), x::Value::Number(-3400.0));
        assert!(format(&doc, "A1").contains('(') && !format(&doc, "B1").contains('('));
    }
}
