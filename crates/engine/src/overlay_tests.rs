//! Overlaying drawings, and comments and measurements on layers, as they render.

use std::sync::Arc;

use crate::measure::{Extras, Kind, NewMeasurement, Scale};
use crate::overlay::{OverlayOptions, Placement};
use crate::{DocId, Edit, Session, Style};
use pdfcraft_testkit::Pdf;

/// A one-page drawing.
fn drawing(size: (u32, u32), content: &str) -> Arc<Vec<u8>> {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 {} {}] >>", size.0, size.1))
        .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << >> >>")
        .stream("", content);
    Arc::new(pdf.build())
}

/// The colour drawn at a display point (origin top left).
fn at(s: &Session, id: DocId, point: [usize; 2]) -> [u8; 3] {
    drawn(s, id)(point)
}

/// The page as drawn: the colour at each display point.
fn drawn(s: &Session, id: DocId) -> impl Fn([usize; 2]) -> [u8; 3] {
    let doc = s.get(id).unwrap();
    let layers = Arc::new(doc.info.layers.iter().map(|l| (l.id.0 as i32, i32::from(l.id.1), l.visible)).collect());
    let config = pdfcraft_render::RenderConfig { layers, ..Default::default() };
    let mut r = pdfcraft_render::PageRenderer::new(doc.bytes.clone(), config);
    let out = r.render(pdfcraft_render::RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    assert!(out.error.is_none(), "{:?}", out.error);
    move |[x, y]| {
        let i = (y * out.width as usize + x) * 4;
        [out.rgba[i], out.rgba[i + 1], out.rgba[i + 2]]
    }
}

fn overlaid(old: &str, new: ((u32, u32), &str), options: &OverlayOptions) -> (Session, DocId) {
    let mut s = Session::new();
    let a = s.open_new("A101 P1.pdf", drawing((200, 200), old)).unwrap();
    let b = s.open_new("A101 P2.pdf", drawing(new.0, new.1)).unwrap();
    let bytes = s.overlay(a, b, options).unwrap();
    let id = s.open_new("Overlay.pdf", bytes).unwrap();
    (s, id)
}

fn is_dark(c: [u8; 3]) -> bool {
    c.iter().all(|v| *v < 70)
}

#[test]
fn an_overlay_colours_what_changed_and_darkens_what_did_not() {
    // Both have the bar at the left; only the old one the middle bar, only the new the right one.
    // The new one draws its own in green: every colour of a revision becomes a shade of its own.
    let (mut s, id) = overlaid(
        "0 g 10 10 20 180 re f 80 10 20 180 re f",
        ((200, 200), "0 g 10 10 20 180 re f 0 0.3 0 rg 150 10 20 180 re f"),
        &OverlayOptions::default(),
    );
    let [shared, removed, added, paper] = [[20, 100], [90, 100], [160, 100], [120, 100]].map(|p| at(&s, id, p));
    assert!(is_dark(shared), "{shared:?}");
    assert!(removed[0] > 150 && removed[2] < 100, "red: {removed:?}");
    assert!(added[2] > 150 && added[0] < 130, "blue: {added:?}");
    assert_eq!(paper, [255; 3]);
    // Hiding the old revision leaves the new one alone.
    let old = s.get(id).unwrap().info.layers.iter().position(|l| l.name.starts_with("Old")).unwrap();
    s.set_layer_visible(id, old, false);
    assert_eq!(at(&s, id, [90, 100]), [255; 3]);
    assert!(!is_dark(at(&s, id, [20, 100])) && at(&s, id, [20, 100]) != [255; 3]);
}

#[test]
fn a_drawing_that_names_no_colour_is_drawn_from_black() {
    let (s, id) = overlaid("10 10 20 180 re f 80 10 20 180 re f", ((200, 200), "10 10 20 180 re f"), &OverlayOptions::default());
    assert!(is_dark(at(&s, id, [20, 100])));
    let removed = at(&s, id, [90, 100]);
    assert!(removed[0] > 150 && removed[2] < 100, "red: {removed:?}");
}

#[test]
fn the_same_drawing_on_a_smaller_sheet_or_moved_can_be_lined_up() {
    let bars = "0 g 10 10 20 180 re f";
    let (s, id) = overlaid(bars, ((100, 100), "0 g 5 5 10 90 re f"), &OverlayOptions::default());
    assert!(is_dark(at(&s, id, [20, 100])), "half size, scaled to fit");
    // Moved 40 right and 20 down, then lined up by a point.
    let placement = Placement::from_points(&[([50.0, 20.0], [10.0, 0.0])]).unwrap();
    let options = OverlayOptions { placement, ..Default::default() };
    let (s, id) = overlaid("0 g 10 100 20 90 re f", ((200, 200), "0 g 50 80 20 90 re f"), &options);
    assert!(is_dark(at(&s, id, [20, 50])));
    assert_eq!(at(&s, id, [60, 80]), [255; 3]);
}

#[test]
fn two_point_pairs_scale_turn_and_move_a_drawing_onto_the_old_one() {
    let pairs = [([10.0, 10.0], [100.0, 50.0]), ([20.0, 10.0], [100.0, 70.0])];
    let p = Placement::from_points(&pairs).unwrap();
    assert!((p.scale - 2.0).abs() < 1e-9 && (p.degrees - 90.0).abs() < 1e-9);
    for (new, old) in pairs {
        let landed = p.apply(new);
        assert!((landed[0] - old[0]).hypot(landed[1] - old[1]) < 1e-9, "{landed:?} {old:?}");
    }
    assert!(Placement::from_points(&[pairs[0], pairs[0]]).is_err());
}

fn area(points: &[[f64; 2]]) -> Edit {
    Edit::AddMeasurement(new_area(points))
}

fn new_area(points: &[[f64; 2]]) -> NewMeasurement {
    NewMeasurement {
        page: 0,
        kind: Kind::Area,
        points: points.to_vec(),
        scale: Scale::new(0.1, "m", 2).unwrap(),
        style: Style { fill: Some([0.0, 0.0, 1.0]), ..Style::default() },
        label: String::new(),
        author: "T".into(),
        extras: Extras::default(),
    }
}

#[test]
fn a_faintly_tinted_area_still_has_a_readable_value() {
    let mut s = Session::new();
    let id = s.open_new("Plan.pdf", drawing((200, 200), "")).unwrap();
    let mut new = new_area(&[[20.0, 40.0], [180.0, 40.0], [180.0, 160.0], [20.0, 160.0]]);
    new.style = Style { color: [0.0, 0.0, 0.0], fill_opacity: Some(0.1), ..new.style };
    s.apply(id, Edit::AddMeasurement(new)).unwrap();
    // The value stands above the area, clear of its outline.
    let colour = drawn(&s, id);
    let darkest = (60..140).flat_map(|x| (20..37).map(move |y| [x, y])).map(|p| colour(p)[0]).min().unwrap();
    assert!(darkest < 110, "{darkest}");
}

#[test]
fn a_measurement_added_on_a_layer_hides_with_it_and_undoes_with_it() {
    let mut s = Session::new();
    let id = s.open_new("Plan.pdf", drawing((200, 200), "")).unwrap();
    let edit = area(&[[20.0, 20.0], [120.0, 20.0], [120.0, 120.0], [20.0, 120.0]]);
    s.apply(id, Edit::OnLayer { layer: "GIA".into(), edit: Box::new(edit.clone()) }).unwrap();
    s.apply(id, Edit::OnLayer { layer: "GIA".into(), edit: Box::new(edit) }).unwrap();
    let doc = s.get(id).unwrap();
    assert_eq!(doc.info.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["GIA"], "one layer for both");
    assert!(doc.measurements().unwrap().measurements.iter().all(|m| m.layer.as_deref() == Some("GIA")));
    assert_ne!(at(&s, id, [70, 130]), [255; 3]);
    s.set_layer_visible(id, 0, false);
    assert_eq!(at(&s, id, [70, 130]), [255; 3]);
    s.set_layer_visible(id, 0, true);
    s.apply(id, Edit::SetLayer { items: vec![(0, 1)], layer: Some("NIA".into()) }).unwrap();
    assert_eq!(s.get(id).unwrap().info.layers.len(), 2);
    for _ in 0..3 {
        s.undo(id).unwrap();
    }
    let doc = s.get(id).unwrap();
    assert!(doc.info.layers.is_empty() && doc.measurements().unwrap().measurements.is_empty());
}
