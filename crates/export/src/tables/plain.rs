//! A table as text for other programs: a CSV file, and what a copy puts on the clipboard.

use super::sheets::{Dates, Joined};
use crate::xlsx::{Cell, NumberFormat, Unit};

/// What Excel and other programs start a formula with.
const FORMULA: [char; 4] = ['=', '+', '-', '@'];

/// `text` so that no spreadsheet takes it for a formula. A dash alone is a nil, not a formula.
fn inert(text: &str) -> String {
    let t = text.trim_start();
    let dashes = t.chars().all(|c| c == '-' || c.is_whitespace());
    if t.starts_with(FORMULA) && !dashes { format!("'{text}") } else { text.to_owned() }
}

/// A number as it is typed: with its currency or percent sign, and a minus in front in place of
/// brackets, which not every program reads.
fn typed(written: &str, value: f64) -> String {
    let digits: String = written.chars().filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')' | '-' | '\u{2212}')).collect();
    if value < 0.0 { format!("-{digits}") } else { digits }
}

fn csv_field(text: &str) -> String {
    let quoted = text.contains(['"', ',', '\n', '\r', ';', '\t']) || text.trim() != text;
    if quoted { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_owned() }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Joined {
    /// `line` of each row's fields put together by `between`, with what the page has in each cell
    /// beside what the cell becomes in a worksheet.
    fn lines(&self, dates: Dates, between: &str, field: impl Fn(&str, &Cell, bool) -> String) -> Vec<String> {
        let sheet = self.sheet(String::new(), dates);
        let row = |(at, (written, row)): (usize, (&Vec<String>, &crate::xlsx::Row))| {
            let cells = row.cells.iter().enumerate();
            let fields = cells.map(|(c, cell)| field(written.get(c).map_or("", String::as_str), cell, at < self.headings));
            fields.collect::<Vec<_>>().join(between)
        };
        self.rows.iter().zip(&sheet.rows).enumerate().map(row).collect()
    }

    /// The table as a CSV file that Excel opens with its £ signs and accents whole. Amounts are
    /// digits alone, so that they are numbers whatever the country the computer is set to;
    /// percentages keep their sign, and dates and codes are as the page has them.
    pub fn csv(&self) -> String {
        let field = |written: &str, cell: &Cell, _| match cell {
            Cell::Number(v, NumberFormat { unit: Unit::Percent, .. }) => csv_field(&typed(written, *v)),
            Cell::Number(v, _) => v.to_string(),
            Cell::Text(t) => csv_field(&inert(t)),
            Cell::Empty => String::new(),
        };
        // The mark at the start says the file is UTF-8, which Excel does not guess.
        format!("\u{feff}{}\r\n", self.lines(Dates::Text, ",", field).join("\r\n"))
    }

    /// The table as text with a tab between cells, for programs that take no formatting.
    pub fn tabbed(&self) -> String {
        let field = |written: &str, cell: &Cell, _| match cell {
            Cell::Number(v, _) => typed(written, *v),
            Cell::Text(t) => inert(&t.split_whitespace().collect::<Vec<_>>().join(" ")),
            Cell::Empty => String::new(),
        };
        self.lines(Dates::Text, "\t", field).join("\r\n")
    }

    /// The table as HTML: a table in Word or an email, and cells in Excel, where what is text on
    /// the page (`007`, `1/2`) is told to stay text. Dates are left for Excel to read when `dates`
    /// says they are dates.
    pub fn html(&self, dates: Dates) -> String {
        let field = |written: &str, cell: &Cell, heading| {
            let (style, text) = match cell {
                Cell::Number(_, NumberFormat { unit: Unit::Date, .. }) => ("", written.to_owned()),
                Cell::Number(v, _) => (" style=\"text-align:right\"", typed(written, *v)),
                Cell::Text(t) => (" style=\"mso-number-format:'\\@'\"", t.clone()),
                Cell::Empty => ("", String::new()),
            };
            let text = escaped(&text);
            if heading { format!("<td{style}><b>{text}</b></td>") } else { format!("<td{style}>{text}</td>") }
        };
        let rows: String = self.lines(dates, "", field).into_iter().map(|r| format!("<tr>{r}</tr>")).collect();
        format!("<table>{rows}</table>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Joined {
        let rows = rows.iter().map(|r| r.iter().map(|t| (*t).to_owned()).collect()).collect();
        Joined { pages: [0, 0], parts: vec![0], rows, headings: 1, repeated: 0 }
    }

    #[test]
    fn a_csv_file_has_plain_numbers_and_keeps_every_other_cell() {
        let t = table(&[
            &["Unit", "Rent", "Change", "Note"],
            &["007", "£1,250,000", "12.5%", "Smith, Jones & \"Co\""],
            &["012", "£(3,400)", "(2.5%)", "=HYPERLINK(1)"],
            &["013", "", "4.0%", "-"],
        ]);
        let csv = t.csv();
        let lines: Vec<&str> = csv.strip_prefix('\u{feff}').expect("the UTF-8 mark").lines().collect();
        assert_eq!(
            lines,
            ["Unit,Rent,Change,Note", "007,1250000,12.5%,\"Smith, Jones & \"\"Co\"\"\"", "012,-3400,-2.5%,'=HYPERLINK(1)", "013,,4.0%,-"]
        );
    }

    #[test]
    fn a_copied_table_has_the_same_cells_with_tabs_between_them() {
        let t = table(&[&["Unit", "Rent"], &["A\tB", "£1,250"], &["C", "(3,400)"]]);
        assert_eq!(t.tabbed(), "Unit\tRent\r\nA B\t£1,250\r\nC\t-3,400");
    }

    #[test]
    fn copied_codes_stay_text_and_markup_on_the_page_is_not_markup() {
        let t = table(&[&["Ref", "Expiry", "Rent"], &["007", "25/12/2026", "£9,500"], &["<b>", "1/3/27", "£1"]]);
        let cell = |html: &str, text: &str| {
            let at = html.find(text).expect("the cell");
            html.get(..at).and_then(|h| h.rfind("<td")).and_then(|from| html.get(from..at)).unwrap_or_default().contains("\\@")
        };
        let html = t.html(Dates::Text);
        assert!(html.contains("&lt;b&gt;") && !html.contains("<b><b>"));
        assert!(cell(&html, "007") && cell(&html, "25/12/2026") && !cell(&html, "£9,500"));
        let html = t.html(Dates::DayFirst);
        assert!(!cell(&html, "25/12/2026") && cell(&html, "1/3/27"), "a date that isn't clear stays text");
    }
}
