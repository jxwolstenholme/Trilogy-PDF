//! The area schedule as an Excel workbook. The figures are [`crate::measure::schedule`]'s.

use pdfcraft_export::xlsx::{self, NumberFormat, Row, Sheet};

use crate::measure::schedule::{COLUMNS, Cell, Schedule, full_table, joined};

/// Column widths in characters, as [`COLUMNS`] has them.
const WIDTHS: [f64; COLUMNS.len()] = [7.0, 32.0, 18.0, 18.0, 10.0, 13.0, 13.0, 13.0, 40.0];

/// The schedule's one worksheet: the areas, the totals below them, the notes, then the name of the
/// `file` it is of and the `date` it was made.
pub fn sheet(s: &Schedule, file: &str, date: &str) -> Sheet {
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
    out = out.with_row(Row::default());
    for (label, text) in [("File", file), ("Date", date)] {
        out = out.with_row(Row::new([xlsx::Cell::Empty, xlsx::Cell::text(label), xlsx::Cell::text(text)]));
    }
    out
}

/// The bytes of the schedule's .xlsx file.
pub fn workbook(s: &Schedule, file: &str, date: &str) -> Result<Vec<u8>, String> {
    // The headings stay in view.
    xlsx::workbook_with_frozen_rows(&[sheet(s, file, date)], 1).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::details::{Basis, Change};
    use crate::measure::schedule::Status;
    use crate::measure::{Extras, Kind, NewMeasurement, Scale};
    use crate::{DocId, Edit, EditError, Session};

    /// A plan of two pages, the first at 0.1 m to the point.
    fn plan() -> (Session, DocId) {
        let mut session = Session::new();
        let bytes = session.create_blank(612.0, 792.0, 2).unwrap();
        let id = session.open_new("plan.pdf", bytes).unwrap();
        let bbox = [0.0, 0.0, 1000.0, 1000.0];
        session.apply(id, Edit::SetMeasurementScale { page: 0, bbox, name: "Plan".into(), scale: Scale::new(0.1, "m", 2).unwrap() }).unwrap();
        (session, id)
    }

    /// An area `w` points wide and 100 high, measured with the scale its page has.
    fn area(session: &mut Session, id: DocId, page: usize, w: f64, basis: Basis) -> (usize, usize) {
        let points = vec![[0.0, 0.0], [w, 0.0], [w, 100.0], [0.0, 100.0]];
        let scale = session.get(id).unwrap().measurement_scale(page, [0.0, 0.0]).unwrap();
        let new = NewMeasurement {
            page,
            kind: Kind::Area,
            points,
            scale,
            style: crate::Style::default(),
            label: String::new(),
            author: String::new(),
            extras: Extras::default(),
        };
        session.apply(id, Edit::AddMeasurement(new)).unwrap();
        let at = session.get(id).unwrap().measurements().unwrap().measurements.iter().filter(|m| m.page == page).map(|m| m.index).max().unwrap();
        session
            .apply(id, Edit::SetAreaDetails { items: vec![(page, at)], change: Change { basis: Some(Some(basis)), ..Change::default() } })
            .unwrap();
        (page, at)
    }

    #[test]
    fn an_area_without_a_scale_still_has_none_after_its_page_is_resized() {
        for (width, height) in [(1190.0, 1684.0), (300.0, 420.0)] {
            let (mut session, id) = plan();
            area(&mut session, id, 0, 400.0, Basis::Gia);
            area(&mut session, id, 0, 320.0, Basis::Nia);
            area(&mut session, id, 1, 200.0, Basis::Gia);
            // Twice: the second resizing must not lose what the first noted.
            for (width, height) in [(width, height), (width * 1.5, height * 1.5)] {
                let (mode, orientation) = (crate::ScaleMode::Fit, crate::ScaleOrientation::Exact);
                let request = crate::ScaleRequest { width, height, mode, orientation, shared: Default::default() };
                session.apply(id, Edit::ScalePages { pages: vec![0, 1], request }).unwrap();
                let s = session.get(id).unwrap().area_schedule().unwrap();
                assert_eq!((s.rows[2].status, s.rows[2].m2, s.no_scale, s.net_to_gross), (Status::NoScale, None, 1, None), "{width} x {height}");
                assert!((s.rows[0].m2.unwrap() - 400.0).abs() < 1e-6, "a real scale stays right: {:?}", s.rows[0].m2);
            }
        }
    }

    #[test]
    fn the_worksheet_formats_its_figures_and_says_what_file_and_day_it_is_of() {
        let (mut session, id) = plan();
        area(&mut session, id, 0, 400.0, Basis::Gia);
        area(&mut session, id, 0, 320.0, Basis::Nia);
        area(&mut session, id, 1, 200.0, Basis::Gia);
        let sheet = sheet(&session.get(id).unwrap().area_schedule().unwrap(), "plan.pdf", "Oct 02, 2026");
        let formats = |at: usize| -> Vec<String> {
            sheet
                .rows
                .iter()
                .filter_map(|r| r.cells.get(at))
                .filter_map(|c| if let xlsx::Cell::Number(_, f) = c { Some(f.code()) } else { None })
                .collect()
        };
        assert!(!formats(5).is_empty() && formats(5).iter().chain(&formats(6)).all(|f| f.contains("0.00")), "{:?}", formats(5));
        let (mut session, id) = plan();
        area(&mut session, id, 0, 400.0, Basis::Gia);
        area(&mut session, id, 0, 320.0, Basis::Nia);
        let whole = super::sheet(&session.get(id).unwrap().area_schedule().unwrap(), "plan.pdf", "Oct 02, 2026");
        let ratio =
            whole.rows.iter().filter_map(|r| r.cells.get(7)).find_map(|c| if let xlsx::Cell::Number(_, f) = c { Some(f.code()) } else { None });
        assert!(ratio.is_some_and(|f| f.ends_with('%')));
        let says = |text: &str| sheet.rows.iter().flat_map(|r| &r.cells).any(|c| matches!(c, xlsx::Cell::Text(t) if t.contains(text)));
        assert!(says("1 area has no scale") && says("unrounded areas") && says("plan.pdf") && says("Oct 02, 2026"));
    }

    #[test]
    fn details_need_permission_to_comment() {
        let edit = Edit::SetAreaDetails { items: vec![(0, 0)], change: Change { floor: Some("G".into()), ..Change::default() } };
        let with = |annotate: bool| {
            crate::edit::check_permission(&edit, &pdfcraft_cos::Permissions { bits: if annotate { 32 } else { 0 }, owner: false, revision: 3 })
        };
        assert_eq!((with(false), with(true)), (Err(EditError::NotPermitted("comments")), Ok(())));
    }

    #[test]
    fn a_counted_area_on_a_layer_turned_off_is_pointed_out() {
        let (mut session, id) = plan();
        let at = area(&mut session, id, 0, 400.0, Basis::Gia);
        session.apply(id, Edit::SetLayer { items: vec![at], layer: Some("Lettings".into()) }).unwrap();
        let hidden = |session: &Session| session.get(id).unwrap().area_schedule().unwrap().hidden;
        assert_eq!(hidden(&session), 0);
        assert!(session.set_layer_visible(id, 0, false));
        assert_eq!(hidden(&session), 1);
    }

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
        let sheet = sheet(&of(&session), "plan.pdf", "");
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
        assert!(workbook(&of(&session), "plan.pdf", "").unwrap().starts_with(b"PK"));
        // Both areas were given their floor at once: one undo takes the net basis, the next the floor of both.
        session.undo(id).unwrap();
        session.undo(id).unwrap();
        assert!(of(&session).rows.iter().all(|r| r.floor.is_empty() && r.basis.is_none()));
    }

    #[test]
    fn the_date_of_a_workbook_has_its_day_first() {
        assert_eq!(Session::new().with_clock(|| 1_700_000_000).report_date(), "14 Nov 2023");
        // 2 Oct 2026: no nought before the day.
        assert_eq!(Session::new().with_clock(|| 1_790_942_400).report_date(), "2 Oct 2026");
    }
}
