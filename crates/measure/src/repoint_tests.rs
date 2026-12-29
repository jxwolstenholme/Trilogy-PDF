//! Moving the points of saved lengths, angles and counts.
use std::sync::Arc;

use super::reshape::set_points;
use super::*;
use pdfcraft_testkit::Pdf;

fn sheet() -> Document {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>")
        .obj("<< /Type /Page /Parent 2 0 R >>");
    let mut d = Document::open(Arc::new(pdf.build())).unwrap();
    for (x0, x1, per_point) in [(0.0, 300.0, 0.1), (300.0, 600.0, 0.5)] {
        set_scale(&mut d, 0, [x0, 0.0, x1, 800.0], "Part", &Scale::new(per_point, "m", 2).unwrap()).unwrap();
    }
    d
}

fn measured(kind: Kind, points: &[Point]) -> Document {
    let mut d = sheet();
    let new = NewMeasurement {
        page: 0,
        kind,
        points: points.to_vec(),
        scale: scale_for(&d, 0, points).unwrap(),
        style: Style::default(),
        label: "Door".into(),
        author: String::new(),
        extras: Extras::default(),
    };
    add(&mut d, &new, &Meta::default()).unwrap();
    d
}

fn moved(d: &mut Document, points: &[Point]) -> Result<Measurement> {
    set_points(d, 0, 0, points, &Meta::default())?;
    let all = list(d);
    assert!(all.unsupported.is_empty(), "{all:?}");
    Ok(all.measurements[0].clone())
}

/// What the page and the comment list show as its value.
fn shown(d: &Document) -> [String; 2] {
    let (_, dict) = annot(d, 0, 0).unwrap();
    [text(d, &dict, b"PCMeasureValue"), text(d, &dict, b"Contents")]
}

#[test]
fn lengths_are_measured_again_from_where_their_points_go() {
    let mut d = measured(Kind::Distance, &[[50.0, 50.0], [150.0, 50.0]]);
    let m = moved(&mut d, &[[50.0, 50.0], [50.0, 250.0]]).unwrap();
    assert!((m.reading.value - 20.0).abs() < 1e-9);
    assert_eq!(m.label, "Door");
    assert_eq!(shown(&d), [m.reading.label.clone(), m.reading.label]);

    let mut d = measured(Kind::Perimeter, &[[50.0, 50.0], [150.0, 50.0], [150.0, 150.0]]);
    let m = moved(&mut d, &[[50.0, 50.0], [150.0, 50.0], [150.0, 250.0]]).unwrap();
    assert!((m.reading.value - 30.0).abs() < 1e-9);
}

#[test]
fn a_length_keeps_the_scale_of_the_part_it_was_measured_in() {
    let mut d = measured(Kind::Distance, &[[50.0, 50.0], [150.0, 50.0]]);
    // Its first end goes over to the other part, its second stays.
    let m = moved(&mut d, &[[350.0, 50.0], [150.0, 50.0]]).unwrap();
    assert!((m.reading.value - 20.0).abs() < 1e-9);
    assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0, "it still belongs to that part");
}

#[test]
fn an_angle_is_read_again_and_its_arc_follows() {
    let mut d = measured(Kind::Angle, &[[200.0, 100.0], [100.0, 100.0], [100.0, 200.0]]);
    assert_eq!(shown(&d)[0], "90.0°");
    let m = moved(&mut d, &[[200.0, 100.0], [100.0, 100.0], [200.0, 200.0]]).unwrap();
    assert!((m.reading.value - 45.0).abs() < 1e-6);
    assert_eq!(shown(&d), ["45.0°", "45.0°"]);
    let (_, dict) = annot(&d, 0, 0).unwrap();
    assert!(!dict.contains(b"Measure"), "an angle has no length to show");
    // Every point past the three is on the arc, or back at the end of an arm.
    let vertices: Vec<f64> = d.resolve(dict.get(b"Vertices").unwrap()).as_array().unwrap().iter().filter_map(Object::as_f64).collect();
    let arc = vertices.as_chunks::<2>().0.iter().skip(3).map(|p| distance(*p, [100.0, 100.0])).collect::<Vec<_>>();
    assert!(arc.len() > 3 && arc.windows(2).all(|r| (r[0] - r[1]).abs() < 1e-6), "{arc:?}");
}

#[test]
fn the_dots_of_a_count_can_be_moved_added_and_taken_away() {
    let mut d = measured(Kind::Count, &[[50.0, 50.0], [150.0, 50.0]]);
    let more = [[60.0, 60.0], [150.0, 50.0], [200.0, 300.0]];
    let m = moved(&mut d, &more).unwrap();
    assert_eq!((m.reading.value, m.points), (3.0, more.to_vec()));
    assert_eq!(shown(&d), ["Count: 3", "Count: 3"]);
    assert!(moved(&mut d, &more[..1]).is_ok_and(|m| m.reading.value == 1.0));
}

#[test]
fn what_cant_be_measured_is_refused_and_changes_nothing() {
    let refused = |kind, points: &[Point], to: &[Point], why: &str| {
        let mut d = measured(kind, points);
        let before = annot(&d, 0, 0).unwrap().1;
        let e = moved(&mut d, to).unwrap_err().to_string();
        assert!(e.contains(why), "{kind:?}: {e}");
        assert_eq!(annot(&d, 0, 0).unwrap().1, before);
    };
    let line = [[50.0, 50.0], [150.0, 50.0]];
    refused(Kind::Distance, &line, &[[50.0, 50.0], [50.0, 50.0]], "distinct");
    refused(Kind::Distance, &line, &[[50.0, 50.0]], "two points");
    refused(Kind::Distance, &line, &[[-500.0, 50.0], [-400.0, 50.0]], "off the page");
    let angle = [[200.0, 100.0], [100.0, 100.0], [100.0, 200.0]];
    refused(Kind::Angle, &angle, &[[200.0, 100.0], [100.0, 100.0], [300.0, 100.0]], "0.0°");
    refused(Kind::Count, &line, &[], "at least one point");
    refused(Kind::Radius, &angle, &angle, "can't be reshaped");

    let mut d = measured(Kind::Distance, &line);
    let (r, _) = annot(&d, 0, 0).unwrap();
    d.update_dict(r, |d| d.set(b"F".to_vec(), Object::Int(128))).unwrap();
    assert!(moved(&mut d, &[[50.0, 50.0], [90.0, 90.0]]).unwrap_err().to_string().contains("locked"));
}
