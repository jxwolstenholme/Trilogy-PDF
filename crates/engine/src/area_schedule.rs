//! The area schedule as an Excel workbook. The figures are [`crate::measure::schedule`]'s.

use pdfcraft_export::xlsx::{self, NumberFormat, Row, Sheet};

use crate::measure::schedule::{COLUMNS, Cell, Schedule, full_table, joined};

/// Column widths in characters, as [`COLUMNS`] has them.
const WIDTHS: [f64; COLUMNS.len()] = [7.0, 32.0, 18.0, 18.0, 10.0, 13.0, 13.0, 13.0, 40.0];

/// The schedule's one worksheet: the areas, the totals below them, then the notes.
pub fn sheet(s: &Schedule) -> Sheet {
    let mut out = Sheet::new("Area schedule").with_widths(WIDTHS).with_row(Row::heading(COLUMNS.map(|c| if c == "m2" { "m²" } else { c })));
    for line in full_table(s) {
        let cells = line.cells.into_iter().map(|c| match c {
            Cell::Blank => xlsx::Cell::Empty,
            Cell::Text(t) => xlsx::Cell::Text(t),
            Cell::Fixed("") => xlsx::Cell::Empty,
            Cell::Fixed(t) => xlsx::Cell::Text(t.to_owned()),
            Cell::Notes(n) if n.is_empty() => xlsx::Cell::Empty,
            Cell::Notes(n) => xlsx::Cell::Text(joined(&n)),
            Cell::Whole(n) => xlsx::Cell::number(n as f64, NumberFormat::plain()),
            Cell::Area(v) => xlsx::Cell::number(v, NumberFormat::decimals(2)),
            Cell::Ratio(v) => xlsx::Cell::number(v, NumberFormat::percent(1)),
        });
        out = out.with_row(Row { bold: line.heading, ..Row::new(cells) });
    }
    out
}

/// The bytes of the schedule's .xlsx file.
pub fn workbook(s: &Schedule) -> Result<Vec<u8>, String> {
    xlsx::workbook(&[sheet(s)]).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::details::{Basis, Change};
    use crate::measure::{Extras, Kind, NewMeasurement, Scale};
    use crate::{Edit, Session};

    #[test]
    fn the_worksheet_holds_numbers_as_numbers_and_the_edit_is_one_undo_step() {
        let mut session = Session::new();
        let bytes = session.create_from_text("t", "plan").unwrap();
        let id = session.open_new("plan.pdf", bytes).unwrap();
        let bbox = [0.0, 0.0, 1000.0, 1000.0];
        session.apply(id, Edit::SetMeasurementScale { page: 0, bbox, name: "Plan".into(), scale: Scale::new(0.1, "m", 2).unwrap() }).unwrap();
        for x in [100.0, 80.0] {
            let measured = NewMeasurement {
                page: 0,
                kind: Kind::Area,
                points: vec![[0.0, 0.0], [x, 0.0], [x, 100.0], [0.0, 100.0]],
                scale: Scale::new(0.1, "m", 2).unwrap(),
                style: crate::Style::default(),
                label: "=SUM(A1)".into(),
                author: String::new(),
                extras: Extras::default(),
            };
            session.apply(id, Edit::AddMeasurement(measured)).unwrap();
        }
        let floor = Change { floor: Some("Ground".into()), basis: Some(Some(Basis::Gia)), ..Change::default() };
        session.apply(id, Edit::SetAreaDetails { items: vec![(0, 0), (0, 1)], change: floor }).unwrap();
        let net = Change { basis: Some(Some(Basis::Nia)), ..Change::default() };
        session.apply(id, Edit::SetAreaDetails { items: vec![(0, 1)], change: net }).unwrap();
        let of = |session: &Session| session.get(id).unwrap().area_schedule().unwrap();
        let sheet = sheet(&of(&session));
        assert!(sheet.rows[0].bold && sheet.rows[0].cells.len() == COLUMNS.len());
        let first = &sheet.rows[1].cells;
        assert_eq!(first[1], xlsx::Cell::text("=SUM(A1)"), "text stays text");
        let number = |c: &xlsx::Cell| match c {
            xlsx::Cell::Number(v, _) => *v,
            other => panic!("{other:?} is not a number"),
        };
        assert!((number(&first[5]) - 100.0).abs() < 1e-9 && (number(&first[6]) - 1076.39104167).abs() < 1e-6);
        // 80 net over 100 gross, for all floors.
        let all = sheet.rows.iter().find(|r| r.cells.contains(&xlsx::Cell::text("All floors"))).unwrap();
        assert!((number(&all.cells[7]) - 0.8).abs() < 1e-9);
        assert!(workbook(&of(&session)).unwrap().starts_with(b"PK"));
        // Both areas were given their floor at once: one undo takes the net basis, the next the floor of both.
        session.undo(id).unwrap();
        session.undo(id).unwrap();
        assert!(of(&session).rows.iter().all(|r| r.floor.is_empty() && r.basis.is_none()));
    }
}
