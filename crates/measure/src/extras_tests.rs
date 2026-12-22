//! Counts, volumes, deductions, layers, totals and rescaling.
use super::*;
use pdfcraft_cos::{SaveOptions, write_full};
use pdfcraft_testkit::Pdf;
use std::sync::Arc;

const SQUARE: [Point; 4] = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];

fn doc() -> Document {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R >>");
    Document::open(Arc::new(pdf.build())).unwrap()
}
fn reopened(d: &Document) -> Document {
    Document::open(Arc::new(write_full(d, &SaveOptions::default()).unwrap())).unwrap()
}
/// A tenth of a metre to the point: [`SQUARE`] is 10 m by 10 m.
fn new(kind: Kind, points: &[Point], extras: Extras) -> NewMeasurement {
    NewMeasurement {
        page: 0,
        kind,
        points: points.to_vec(),
        scale: Scale::new(0.1, "m", 2).unwrap(),
        style: Style::default(),
        label: String::new(),
        author: "T".into(),
        extras,
    }
}
fn saved(d: &Document) -> Vec<Measurement> {
    let l = list(&reopened(d));
    assert!(l.unsupported.is_empty(), "{:?}", l.unsupported);
    l.measurements
}

#[test]
fn a_count_is_saved_as_its_points_and_reads_back_as_how_many() {
    let mut d = doc();
    let at = [[10.0, 10.0], [50.0, 90.0], [70.0, 20.0]];
    add(&mut d, &new(Kind::Count, &at, Extras::default()), &Meta::default()).unwrap();
    let all = saved(&d);
    assert_eq!(all[0].points, at);
    assert_eq!((all[0].reading.kind, all[0].reading.value), (Kind::Count, 3.0));
    assert!(add(&mut d, &new(Kind::Count, &[], Extras::default()), &Meta::default()).is_err());
}

#[test]
fn a_volume_is_its_area_through_its_depth() {
    let mut d = doc();
    assert!(add(&mut d, &new(Kind::Volume, &SQUARE, Extras::default()), &Meta::default()).is_err(), "no depth");
    let deep = Extras { depth: Some(0.25), deduct: false };
    add(&mut d, &new(Kind::Volume, &SQUARE, deep), &Meta::default()).unwrap();
    let all = saved(&d);
    assert!((all[0].reading.value - 25.0).abs() < 1e-6, "{:?}", all[0].reading);
    assert_eq!(all[0].reading.unit, "m^3");
    assert_eq!(all[0].extras, deep);
    // A length has no depth to be given.
    assert!(add(&mut d, &new(Kind::Distance, &SQUARE[..2], deep), &Meta::default()).is_err());
}

#[test]
fn totals_take_deductions_away_and_keep_layers_apart() {
    let mut d = doc();
    let opening = [[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]];
    add(&mut d, &new(Kind::Area, &SQUARE, Extras::default()), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Area, &opening, Extras { deduct: true, depth: None }), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Area, &SQUARE, Extras::default()), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Distance, &SQUARE[..2], Extras::default()), &Meta::default()).unwrap();
    for i in [0, 1] {
        pdfcraft_annot::set_layer(&mut d, 0, i, Some("GIA")).unwrap();
    }
    let all = saved(&d);
    assert!(all[1].reading.value < 0.0);
    let t = totals(&all);
    let of = |layer: Option<&str>, kind: Kind| t.iter().find(|t| t.layer.as_deref() == layer && t.kind == kind).unwrap();
    assert!((of(Some("GIA"), Kind::Area).value - 96.0).abs() < 1e-6);
    assert!((of(None, Kind::Area).value - 100.0).abs() < 1e-6);
    assert!((of(None, Kind::Distance).value - 10.0).abs() < 1e-6);
    // 100 m² is 1076.39 ft².
    assert!((of(None, Kind::Area).converted.unwrap() - 1076.39).abs() < 0.01);
    assert_eq!(totals_csv(&all).lines().count(), t.len() + 1);
}

#[test]
fn rescaling_follows_the_new_scale_and_keeps_a_note_someone_wrote() {
    let mut d = doc();
    add(&mut d, &new(Kind::Distance, &SQUARE[..2], Extras::default()), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Volume, &SQUARE, Extras { depth: Some(0.5), deduct: false }), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Count, &SQUARE, Extras::default()), &Meta::default()).unwrap();
    pdfcraft_annot::set_contents(&mut d, 0, 1, "Slab pour 2", &Meta::default()).unwrap();
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "Plan", &Scale::new(200.0, "mm", 0).unwrap()).unwrap();
    assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 2);
    let all = saved(&d);
    assert!((all[0].reading.value - 20_000.0).abs() < 1e-6, "{:?}", all[0].reading);
    // The depth is the same half metre, now in millimetres.
    assert!((all[1].extras.depth.unwrap() - 500.0).abs() < 1e-9);
    assert_eq!(all[2].reading.value, 4.0);
    let text_of = |i: usize| text(&d, &annot(&d, 0, i).unwrap().1, b"Contents");
    assert_eq!(text_of(0), all[0].reading.label);
    assert_eq!(text_of(1), "Slab pour 2");
    // Nothing is left to change.
    assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0);
}
