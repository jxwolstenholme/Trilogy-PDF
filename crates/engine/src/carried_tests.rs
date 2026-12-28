//! Measurements copied, pasted and sent through XFDF stay measurements: every kind keeps its scale,
//! outline, cut-outs, layer and details, and what it says is what the scale in force gives.
use crate::measure::details::{Basis, Change};
use crate::measure::{Extras, Kind, Measurement, NewMeasurement, Scale};
use crate::{DataFormat, DocId, Edit, Session};

fn open(session: &mut Session, name: &str) -> DocId {
    let bytes = session.create_blank(612.0, 792.0, 3).unwrap();
    session.open_new(name, bytes).unwrap()
}
fn set_scale(session: &mut Session, id: DocId, page: usize, per_point: f64) {
    let scale = Scale::new(per_point, "m", 2).unwrap();
    session.apply(id, Edit::SetMeasurementScale { page, bbox: [0.0, 0.0, 612.0, 792.0], name: "Plan".into(), scale }).unwrap();
}
fn all(session: &Session, id: DocId) -> Vec<Measurement> {
    let listing = session.get(id).unwrap().measurements().unwrap();
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    listing.measurements
}
const SQUARE: [[f64; 2]; 4] = [[100.0, 100.0], [200.0, 100.0], [200.0, 200.0], [100.0, 200.0]];

/// A file with one measurement of every kind on page 1, which has a scale of 0.1 m to the point.
/// The area, the first of them, has cut-outs, a layer, an accented name, a floor, a use and a basis.
fn every_kind(session: &mut Session) -> DocId {
    let id = open(session, "plan.pdf");
    set_scale(session, id, 0, 0.1);
    let hole = vec![[120.0, 120.0], [140.0, 120.0], [140.0, 140.0], [120.0, 140.0]];
    for (kind, points, extras) in [
        (Kind::Area, SQUARE.to_vec(), Extras { cutouts: vec![hole], ..Extras::default() }),
        (Kind::Area, SQUARE.to_vec(), Extras { deduct: true, ..Extras::default() }),
        (Kind::Volume, SQUARE.to_vec(), Extras { depth: Some(3.0), ..Extras::default() }),
        (Kind::Distance, vec![[100.0, 300.0], [200.0, 300.0]], Extras::default()),
        (Kind::Perimeter, vec![[100.0, 300.0], [200.0, 300.0], [200.0, 400.0]], Extras::default()),
        (Kind::Angle, vec![[200.0, 300.0], [100.0, 300.0], [100.0, 400.0]], Extras::default()),
        (Kind::Radius, vec![[100.0, 500.0], [200.0, 500.0], [150.0, 550.0]], Extras::default()),
        (Kind::Diameter, vec![[100.0, 500.0], [200.0, 500.0], [150.0, 550.0]], Extras::default()),
        (Kind::Count, vec![[300.0, 300.0], [320.0, 300.0], [340.0, 300.0]], Extras::default()),
    ] {
        let scale = Scale::new(0.1, "m", 2).unwrap();
        let label = format!("Caf\u{e9} \u{2116} {}", kind.name());
        let new = NewMeasurement { page: 0, kind, points, scale, style: crate::Style::default(), label, author: "T".into(), extras };
        session.apply(id, Edit::AddMeasurement(new)).unwrap();
    }
    let change = Change { floor: Some("\u{c9}tage 1".into()), usage: Some("Office".into()), basis: Some(Some(Basis::Nia)), ..Change::default() };
    session.apply(id, Edit::SetAreaDetails { items: vec![(0, 0)], change }).unwrap();
    session.apply(id, Edit::SetLayer { items: vec![(0, 0)], layer: Some("Lettings \u{e9}".into()) }).unwrap();
    assert_eq!(all(session, id).len(), 9);
    id
}
/// `got` is `was` moved by `by`, in everything a reader sees.
fn same(was: &Measurement, got: &Measurement, by: [f64; 2]) {
    let kind = was.reading.kind;
    assert_eq!(kind, got.reading.kind);
    assert!(
        (was.reading.value - got.reading.value).abs() <= was.reading.value.abs() * 1e-6,
        "{kind:?}: {} is not {}",
        got.reading.value,
        was.reading.value
    );
    assert_eq!((&was.reading.label, &was.label, &was.layer, &was.details), (&got.reading.label, &got.label, &got.layer, &got.details), "{kind:?}");
    if !matches!(kind, Kind::Angle | Kind::Count) {
        assert_eq!(was.scale, got.scale, "{kind:?}");
    }
    assert_eq!((was.extras.deduct, was.extras.depth), (got.extras.deduct, got.extras.depth));
    let points = |m: &Measurement| m.points.iter().chain(m.extras.cutouts.iter().flatten()).copied().collect::<Vec<_>>();
    let (a, b) = (points(was), points(got));
    assert_eq!(a.len(), b.len(), "{kind:?}");
    for (p, q) in a.iter().zip(&b) {
        assert!((p[0] + by[0] - q[0]).abs() < 0.01 && (p[1] + by[1] - q[1]).abs() < 0.01, "{kind:?}: {p:?} moved to {q:?}");
    }
}
fn copy(session: &Session, id: DocId) -> String {
    let which: Vec<(usize, usize)> = all(session, id).iter().map(|m| (m.page, m.index)).collect();
    session.export_comments(id, &which).unwrap()
}
fn exported(session: &Session, id: DocId) -> Vec<u8> {
    session.export_data(id, DataFormat::Xfdf, true, false).unwrap()
}
fn import(session: &mut Session, id: DocId, bytes: Vec<u8>) {
    session.apply(id, Edit::ImportData { name: "c.xfdf".into(), bytes: bytes.into() }).unwrap();
}
/// What the last change had to say.
fn said(session: &Session, id: DocId) -> String {
    session.get(id).unwrap().edit_notices.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_measurement_pasted_is_the_measurement_that_was_copied() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    let was = all(&session, id);
    let xfdf = copy(&session, id);
    let by = [30.0, -10.0];
    session.apply(id, Edit::PasteComments { xfdf: xfdf.clone(), page: 0, offset: Some(by) }).unwrap();
    // The page has no scale: each brings its own.
    session.apply(id, Edit::PasteComments { xfdf: xfdf.clone(), page: 1, offset: None }).unwrap();
    let other = open(&mut session, "other.pdf");
    session.apply(other, Edit::PasteComments { xfdf, page: 0, offset: None }).unwrap();
    let now = all(&session, id);
    assert_eq!(now.len(), 27);
    for (m, by, at) in now[9..].iter().zip([by; 9].into_iter().chain([[0.0; 2]; 9])).zip(0..).map(|((m, by), at)| (m, by, at % 9)) {
        same(&was[at], m, by);
    }
    for (a, b) in was.iter().zip(&all(&session, other)) {
        same(a, b, [0.0; 2]);
    }
    assert_eq!(said(&session, id), "", "no figure changed");
    let s = session.get(id).unwrap().area_schedule().unwrap();
    assert_eq!((s.rows.len(), s.outdated, s.overall.nia.unwrap().areas), (6, 0, 3));
}

#[test]
fn xfdf_takes_measurements_to_another_file_and_back_again() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    let was = all(&session, id);
    let file = exported(&session, id);
    let other = open(&mut session, "other.pdf");
    import(&mut session, other, file.clone());
    import(&mut session, id, file);
    for id in [other, id] {
        let now = all(&session, id);
        assert_eq!(now.len(), 9, "brought in once");
        for (a, b) in was.iter().zip(&now) {
            same(a, b, [0.0; 2]);
        }
    }
}

#[test]
fn fdf_takes_measurements_to_another_file_but_not_their_layer() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    let file = session.export_data(id, DataFormat::Fdf, true, false).unwrap();
    let other = open(&mut session, "other.pdf");
    import(&mut session, other, file);
    let (was, now) = (all(&session, id), all(&session, other));
    assert_eq!(now.len(), 9);
    assert!(was.iter().any(|m| m.layer.is_some()));
    for (a, mut b) in was.iter().zip(now) {
        assert_eq!(b.layer, None);
        b.layer.clone_from(&a.layer);
        same(a, &b, [0.0; 2]);
    }
}

#[test]
fn a_paste_onto_a_page_of_another_scale_reads_by_that_page_and_says_so() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    set_scale(&mut session, id, 2, 0.2);
    let xfdf = copy(&session, id);
    session.apply(id, Edit::PasteComments { xfdf, page: 2, offset: None }).unwrap();
    let now = all(&session, id);
    // 20 m x 20 m less 4 m x 4 m, where it was 10 m x 10 m less 2 m x 2 m.
    assert!((now[9].reading.value - 384.0).abs() < 1e-6, "{:?}", now[9].reading);
    // The schedule reads it the same way, and the drawing shows what the schedule says.
    let s = session.get(id).unwrap().area_schedule().unwrap();
    let row = s.rows.iter().find(|r| r.page == 2 && r.cutouts > 0).unwrap();
    assert!((row.m2.unwrap() - 384.0).abs() < 1e-6 && s.outdated == 0, "{row:?}");
    let said = said(&session, id);
    assert!(said.contains("96") && said.contains("384") && said.contains("scale"), "{said}");
}

#[test]
fn a_file_that_lost_the_scales_does_not_replace_good_measurements() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    let was = all(&session, id);
    let good = String::from_utf8(exported(&session, id)).unwrap();
    // As another program gives it back: without what it doesn't know. And as damaged in between.
    let start = |s: &str| s.find(" pdfcraft:").expect("PdfCraft's own attribute");
    let mut without = good.clone();
    while let Some(at) = without.find(" pdfcraft:") {
        let open = at + without[at..].find('"').unwrap() + 1;
        let end = open + without[open..].find('"').unwrap() + 1;
        without.replace_range(at..end, "");
    }
    let at = start(&good);
    let broken = format!("{}{}", &good[..at], good[at..].replace("/C 0.1", "/C -5"));
    assert_ne!(broken, good);
    for (file, kept) in [(without, 9), (broken, 7)] {
        import(&mut session, id, file.into_bytes());
        for (a, b) in was.iter().zip(&all(&session, id)) {
            same(a, b, [0.0; 2]);
        }
        let said = said(&session, id);
        assert!(said.contains(&format!("{kept} measurements")) && said.contains("kept"), "{said}");
    }
}

#[test]
fn a_measurement_whose_scale_is_missing_is_said_not_passed_over() {
    let mut session = Session::new();
    let id = open(&mut session, "plan.pdf");
    let xfdf = "<xfdf xmlns=\"http://ns.adobe.com/xfdf/\"><annots><polygon page=\"0\" rect=\"10,10,110,110\" name=\"a\" \
                intent=\"PolygonDimension\"><vertices>10,10;110,10;110,110;10,110</vertices></polygon></annots></xfdf>";
    import(&mut session, id, xfdf.as_bytes().to_vec());
    assert!(said(&session, id).contains("without a scale"), "{}", said(&session, id));
}

#[test]
fn a_figure_a_file_made_up_is_put_right() {
    let mut session = Session::new();
    let id = every_kind(&mut session);
    let file = String::from_utf8(exported(&session, id)).unwrap();
    // "96.00 m²" as the text of the comment and, in hexadecimal, as the caption.
    let hex = |s: &str| s.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
    let label = all(&session, id)[0].reading.label.clone();
    let lie = label.replace("96", "99");
    let forged = file.replace(&label, &lie).replace(&hex(&label), &hex(&lie));
    assert!(forged.matches(&lie).count() >= 1 && forged != file);
    let other = open(&mut session, "other.pdf");
    import(&mut session, other, forged.into_bytes());
    let back = String::from_utf8(exported(&session, other)).unwrap();
    assert!(!back.contains(&lie) && !back.contains(&hex(&lie)), "{back}");
}

/// Moved together or pasted so that they start in a part of the page with another scale, measurements that still reach into
/// their own part keep their figures, and recalculating changes none.
#[test]
fn measurements_that_straddle_two_scales_keep_their_own() {
    let mut session = Session::new();
    let id = open(&mut session, "plan.pdf");
    for (bbox, per_point) in [([0.0, 0.0, 300.0, 792.0], 0.1), ([300.0, 0.0, 612.0, 792.0], 0.02)] {
        let scale = Scale::new(per_point, "m", 2).unwrap();
        session.apply(id, Edit::SetMeasurementScale { page: 0, bbox, name: "Part".into(), scale }).unwrap();
    }
    let at = |x: f64| SQUARE.map(|p| [p[0] + x, p[1]]).to_vec();
    let depth = Extras { depth: Some(3.0), ..Extras::default() };
    for (kind, points, extras) in [
        (Kind::Area, at(250.0), Extras::default()),
        (Kind::Volume, at(250.0), depth),
        (Kind::Distance, vec![[350.0, 300.0], [450.0, 300.0]], Extras::default()),
        (Kind::Perimeter, vec![[350.0, 400.0], [400.0, 420.0], [450.0, 400.0]], Extras::default()),
    ] {
        let scale = Scale::new(0.02, "m", 2).unwrap();
        let new =
            NewMeasurement { page: 0, kind, points, scale, style: crate::Style::default(), label: String::new(), author: String::new(), extras };
        session.apply(id, Edit::AddMeasurement(new)).unwrap();
    }
    let figures = |session: &Session| all(session, id).iter().map(|m| m.reading.label.clone()).collect::<Vec<_>>();
    let drawn = figures(&session);
    // 350 to 450 becomes 250 to 350.
    let edits = (0..4).map(|index| Edit::MoveAnnotation { page: 0, index, dx: -100.0, dy: 0.0 }).collect();
    session.apply(id, Edit::Batch { label: "Move comments".into(), edits }).unwrap();
    session.apply(id, Edit::RescaleMeasurements { page: None }).unwrap();
    assert_eq!(figures(&session), drawn);
    // Pasted beside them, onto the boundary again.
    for index in 0..4 {
        let xfdf = session.export_comments(id, &[(0, index)]).unwrap();
        session.apply(id, Edit::PasteComments { xfdf, page: 0, offset: Some([-20.0, 100.0]) }).unwrap();
    }
    let twice = [drawn.clone(), drawn].concat();
    assert_eq!(figures(&session), twice);
    session.apply(id, Edit::RescaleMeasurements { page: None }).unwrap();
    assert_eq!(figures(&session), twice);
}

/// Pasted so that the first point picked on it lies in a part with another scale, a circle that still reaches into its own part
/// is measured by that one, now and when it is recalculated.
#[test]
fn a_pasted_radius_or_diameter_keeps_the_scale_of_the_part_it_reaches_into() {
    for kind in [Kind::Radius, Kind::Diameter] {
        let mut session = Session::new();
        let id = open(&mut session, "plan.pdf");
        for (bbox, per_point) in [([0.0, 0.0, 300.0, 792.0], 0.1), ([300.0, 0.0, 612.0, 792.0], 0.02)] {
            let scale = Scale::new(per_point, "m", 2).unwrap();
            session.apply(id, Edit::SetMeasurementScale { page: 0, bbox, name: "Part".into(), scale }).unwrap();
        }
        // The leftmost point first, then the top and the right.
        let points = vec![[400.0, 300.0], [450.0, 350.0], [500.0, 300.0]];
        let scale = Scale::new(0.02, "m", 2).unwrap();
        let new = NewMeasurement {
            page: 0,
            kind,
            points,
            scale,
            style: crate::Style::default(),
            label: String::new(),
            author: String::new(),
            extras: Extras::default(),
        };
        session.apply(id, Edit::AddMeasurement(new)).unwrap();
        let drawn = all(&session, id)[0].reading.label.clone();
        let xfdf = session.export_comments(id, &[(0, 0)]).unwrap();
        // The first point over the boundary, then the second too.
        for offset in [-120.0, -180.0] {
            session.apply(id, Edit::PasteComments { xfdf: xfdf.clone(), page: 0, offset: Some([offset, 0.0]) }).unwrap();
            let pasted = all(&session, id).last().unwrap().clone();
            assert_eq!((pasted.reading.kind, &pasted.reading.label), (kind, &drawn), "by {offset}");
        }
        session.apply(id, Edit::RescaleMeasurements { page: None }).unwrap();
        assert!(all(&session, id).iter().all(|m| m.reading.label == drawn), "{:?}", all(&session, id));
        // Wholly in the other part it takes that one's.
        session.apply(id, Edit::PasteComments { xfdf, page: 0, offset: Some([-300.0, 0.0]) }).unwrap();
        assert_ne!(all(&session, id).last().unwrap().reading.label, drawn);
    }
}
