//! What areas are for, and the schedule of them: every figure expected here is worked out by hand.
use std::sync::Arc;

use super::details::{Basis, Change, MAX_TEXT, set};
use super::schedule::{Cell, Schedule, Status, Sum, csv, joined, notes, schedule, schedule_hiding, table};
use super::*;
use pdfcraft_cos::{SaveOptions, write_full};
use pdfcraft_testkit::Pdf;

/// As many blank pages; `extra` is put in the page dictionaries.
fn doc(pages: usize, extra: &str) -> Document {
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", i + 3)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{}] /Count {pages} /MediaBox [0 0 612 792] >>", kids.join(" ")));
    for _ in 0..pages {
        pdf = pdf.obj(format!("<< /Type /Page /Parent 2 0 R {extra} >>"));
    }
    Document::open(Arc::new(pdf.build())).unwrap()
}
fn reopened(d: &Document) -> Document {
    Document::open(Arc::new(write_full(d, &SaveOptions::default()).unwrap())).unwrap()
}
fn block(x: f64, y: f64, w: f64, h: f64) -> Vec<Point> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
/// Set `page` to `per_point` of `unit` to the point.
fn scaled(d: &mut Document, page: usize, per_point: f64, unit: &str) {
    set_scale(d, page, [0.0, 0.0, 612.0, 792.0], "Plan", &Scale::new(per_point, unit, 2).unwrap()).unwrap();
}
/// Measure an area as the app does, with the scale in force where it starts.
fn measure(d: &mut Document, page: usize, points: Vec<Point>, extras: Extras) -> (usize, usize) {
    let scale = scale_at(d, page, points[0]).unwrap();
    let new = NewMeasurement { page, kind: Kind::Area, points, scale, style: Style::default(), label: String::new(), author: "T".into(), extras };
    (page, add(d, &new, &Meta::default()).unwrap())
}
fn area(d: &mut Document, page: usize, points: Vec<Point>, floor: &str, usage: &str, basis: Option<Basis>) -> (usize, usize) {
    let at = measure(d, page, points, Extras::default());
    describe(d, at, floor, usage, basis);
    at
}
fn describe(d: &mut Document, at: (usize, usize), floor: &str, usage: &str, basis: Option<Basis>) {
    let change = Change { floor: Some(floor.into()), usage: Some(usage.into()), basis: Some(basis), ..Change::default() };
    set(d, &[at], &change, &Meta::default()).unwrap();
}
fn of(d: &Document) -> Schedule {
    schedule(d, &list(d))
}
fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= want.abs().max(1.0) * 1e-9, "{got} is not {want}");
}
fn sum(got: Option<Sum>, areas: usize, m2: f64) {
    let got = got.expect("a total");
    assert_eq!(got.areas, areas);
    near(got.m2, m2);
    assert!((got.ft2 - m2 * 10.7639104167).abs() <= m2.abs() * 1e-9, "{got:?}");
}

#[test]
fn details_are_set_on_several_areas_and_survive_a_save() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let a = measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    let b = measure(&mut d, 0, block(200.0, 0.0, 100.0, 100.0), Extras::default());
    let named = Change { name: Some(" Unit 1 ".into()), ..Change::default() };
    set(&mut d, &[a], &named, &Meta::default()).unwrap();
    let both = Change { floor: Some("Ground".into()), usage: Some("Office".into()), basis: Some(Some(Basis::Nia)), name: None };
    set(&mut d, &[a, b, a], &both, &Meta::default()).unwrap();
    // One of them later, leaving the rest of what it has.
    set(&mut d, &[b], &Change { usage: Some("Café £5".into()), basis: Some(None), ..Change::default() }, &Meta::default()).unwrap();
    let rows = of(&reopened(&d)).rows;
    assert_eq!(
        (rows[0].name.as_str(), rows[0].floor.as_str(), rows[0].usage.as_str(), rows[0].basis),
        ("Unit 1", "Ground", "Office", Some(Basis::Nia))
    );
    assert_eq!((rows[1].name.as_str(), rows[1].floor.as_str(), rows[1].usage.as_str(), rows[1].basis), ("", "Ground", "Café £5", None));
    // Nothing is left behind once everything is taken away.
    let none = Change { name: Some(String::new()), floor: Some("  ".into()), usage: Some(String::new()), basis: Some(None) };
    set(&mut d, &[a], &none, &Meta::default()).unwrap();
    assert!(!annot(&d, 0, a.1).unwrap().1.contains(b"PCMeasureDetails"));
}

#[test]
fn a_change_that_cannot_be_made_to_every_area_changes_none() {
    let mut d = doc(1, "");
    let a = measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    let locked = measure(&mut d, 0, block(200.0, 0.0, 100.0, 100.0), Extras::default());
    pdfcraft_annot::set_locked(&mut d, 0, locked.1, true).unwrap();
    let floor = |s: &str| Change { floor: Some(s.into()), ..Change::default() };
    for (items, change) in [
        (vec![a, locked], floor("1")),
        (vec![a, (0, 9)], floor("1")),
        (vec![a, (7, 0)], floor("1")),
        (vec![a, (usize::MAX, usize::MAX)], floor("1")),
        (vec![], floor("1")),
        (vec![a], Change::default()),
        (vec![a], floor(&"x".repeat(MAX_TEXT + 1))),
        (vec![a], floor("two\nlines")),
    ] {
        assert!(set(&mut d, &items, &change, &Meta::default()).is_err(), "{items:?} {change:?}");
    }
    assert!(of(&d).rows.iter().all(|r| r.floor.is_empty()));
}

#[test]
fn details_stay_with_an_area_that_is_moved_resized_or_cut() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let at = area(&mut d, 0, block(100.0, 100.0, 100.0, 100.0), "First", "Retail", Some(Basis::Gia));
    let first = of(&d).rows[0].clone();
    near(first.m2.unwrap(), 100.0);
    pdfcraft_annot::move_annotation(&mut d, 0, at.1, 30.0, 40.0, &Meta::default()).unwrap();
    cutouts::set_cutouts(&mut d, 0, at.1, &[block(140.0, 150.0, 20.0, 20.0)], &Meta::default()).unwrap();
    let cut = of(&reopened(&d)).rows[0].clone();
    near(cut.m2.unwrap(), 96.0);
    assert_eq!((cut.floor.as_str(), cut.usage.as_str(), cut.basis, cut.cutouts), ("First", "Retail", Some(Basis::Gia), 1));
    // Another program drags a side of the outline out to twice the width: only its points change.
    let r = annot(&d, 0, at.1).unwrap().0;
    let wider = nums(block(130.0, 140.0, 200.0, 100.0).into_iter().flatten());
    d.update_dict(r, |a| a.set(b"Vertices".to_vec(), wider)).unwrap();
    let wide = of(&reopened(&d)).rows[0].clone();
    near(wide.m2.unwrap(), 196.0);
    assert_eq!((wide.floor.as_str(), wide.usage.as_str(), wide.basis), ("First", "Retail", Some(Basis::Gia)));
}

#[test]
fn a_dragged_corner_changes_the_schedule_and_keeps_what_the_area_is_for() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let at = area(&mut d, 0, block(100.0, 100.0, 100.0, 100.0), "First", "Retail", Some(Basis::Nia));
    cutouts::set_cutouts(&mut d, 0, at.1, &[block(120.0, 120.0, 20.0, 20.0)], &Meta::default()).unwrap();
    // One corner 100 points further out: half of 10 m x 10 m more, less the 2 m x 2 m riser.
    let wider = [[100.0, 100.0], [300.0, 100.0], [200.0, 200.0], [100.0, 200.0]];
    reshape::set_outline(&mut d, 0, at.1, &wider, None, &Meta::default()).unwrap();
    let s = of(&reopened(&d));
    let row = &s.rows[0];
    near(row.m2.unwrap(), 146.0);
    assert_eq!((row.floor.as_str(), row.usage.as_str(), row.basis, row.cutouts), ("First", "Retail", Some(Basis::Nia), 1));
    sum(s.overall.nia, 1, 146.0);
    assert!(!row.outdated);
}

#[test]
fn a_corner_dragged_into_another_scale_or_off_the_page_leaves_the_area_its_own() {
    // Left of 306 a point is 0.1 m, right of it 0.5 m; each area starts on the left.
    let corners = [[280.0, 100.0], [180.0, 100.0], [180.0, 200.0], [280.0, 200.0]];
    let over = [[280.0, 100.0], [400.0, 100.0], [400.0, 200.0], [280.0, 200.0]];
    for (what, was, to, want) in [
        // 220 along the bottom and 100 along the top, 100 high.
        ("into the other scale", corners, [400.0, 100.0], 160.0),
        // 250 high at one side and 100 at the other, 120 wide: the corner that comes next is in the other scale.
        ("off the page", over, [280.0, -50.0], 210.0),
    ] {
        let mut d = doc(1, "");
        for (x0, x1, per_point) in [(0.0, 306.0, 0.1), (306.0, 612.0, 0.5)] {
            set_scale(&mut d, 0, [x0, 0.0, x1, 792.0], "Part", &Scale::new(per_point, "m", 2).unwrap()).unwrap();
        }
        let at = area(&mut d, 0, was.to_vec(), "First", "", Some(Basis::Gia));
        let mut points = was.to_vec();
        points[0] = to;
        reshape::set_outline(&mut d, 0, at.1, &points, None, &Meta::default()).unwrap();
        let mut d = reopened(&d);
        let drawn = list(&d).measurements[0].clone();
        near(drawn.reading.value, want);
        let row = of(&d).rows[0].clone();
        assert!((row.m2.unwrap() - want).abs() < 1e-6 && !row.outdated, "{what}: drawn {want}, scheduled {:?}", row.m2);
        assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0, "{what}: nothing to recalculate");
        // The next corner dragged is still the one that is pointed at.
        let mut points = drawn.points.clone();
        points[1][1] += 10.0;
        reshape::set_outline(&mut d, 0, at.1, &points, None, &Meta::default()).unwrap();
        assert_eq!(list(&d).measurements[0].points, points);
    }
}

#[test]
fn an_area_added_with_the_scale_of_another_corner_is_scheduled_by_it() {
    // As a room is, whose scale is the one where it was clicked: here on the left, while its outline starts on the right.
    let mut d = doc(1, "");
    for (x0, x1, per_point) in [(0.0, 306.0, 0.1), (306.0, 612.0, 0.5)] {
        set_scale(&mut d, 0, [x0, 0.0, x1, 792.0], "Part", &Scale::new(per_point, "m", 2).unwrap()).unwrap();
    }
    let scale = scale_at(&d, 0, [250.0, 150.0]).unwrap();
    let points = vec![[320.0, 100.0], [320.0, 200.0], [220.0, 200.0], [220.0, 100.0]];
    let new = NewMeasurement {
        page: 0,
        kind: Kind::Area,
        points,
        scale,
        style: Style::default(),
        label: String::new(),
        author: "T".into(),
        extras: Extras::default(),
    };
    add(&mut d, &new, &Meta::default()).unwrap();
    let row = of(&d).rows[0].clone();
    near(row.m2.unwrap(), 100.0);
    assert!(!row.outdated);
}

#[test]
fn pages_in_different_scales_and_units_add_up_by_hand() {
    let mut d = doc(4, "");
    scaled(&mut d, 0, 0.1, "m");
    scaled(&mut d, 1, 100.0, "mm");
    scaled(&mut d, 2, 0.5, "ft");
    scaled(&mut d, 3, 0.1, "yd");
    // Ground: 10 m x 10 m less a 2 m x 2 m core is 96 m2 gross; 8 m x 9 m less a 1 m x 2 m riser is 70 m2 net.
    let gross = area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "Ground", "Office", Some(Basis::Gia));
    cutouts::set_cutouts(&mut d, 0, gross.1, &[block(40.0, 40.0, 20.0, 20.0)], &Meta::default()).unwrap();
    area(&mut d, 0, block(0.0, 0.0, 80.0, 90.0), "Ground", "Office", Some(Basis::Nia));
    let riser = measure(&mut d, 0, block(0.0, 0.0, 10.0, 20.0), Extras { deduct: true, ..Extras::default() });
    describe(&mut d, riser, "ground ", "Office", Some(Basis::Nia));
    // First: 10 m x 5 m is 50 m2 gross, 9 m x 4 m is 36 m2 net.
    area(&mut d, 1, block(0.0, 0.0, 100.0, 50.0), "First", "Office", Some(Basis::Gia));
    area(&mut d, 1, block(0.0, 0.0, 90.0, 40.0), "First", "Retail", Some(Basis::Nia));
    // 50 ft x 50 ft is 2500 sq ft: 2500 x 0.3048 x 0.3048 = 232.2576 m2, to no basis.
    area(&mut d, 2, block(0.0, 0.0, 100.0, 100.0), "", "Yard", None);
    // 10 yd x 10 yd is 100 sq yd: 100 x 0.9144 x 0.9144 = 83.612736 m2 gross external.
    area(&mut d, 3, block(0.0, 0.0, 100.0, 100.0), "First", "", Some(Basis::Gea));
    let s = of(&reopened(&d));
    assert_eq!(s.rows.len(), 7);
    assert_eq!(s.rows.iter().map(|r| r.page).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 2, 3]);
    let m2: Vec<f64> = s.rows.iter().map(|r| r.m2.unwrap()).collect();
    for (got, want) in m2.iter().zip([96.0, 72.0, -2.0, 50.0, 36.0, 232.2576, 83.612736]) {
        near(*got, want);
    }
    near(s.rows[5].ft2.unwrap(), 2500.0);
    near(s.rows[6].ft2.unwrap(), 900.0);

    // Each basis by itself: gross and net are never one figure.
    sum(s.overall.gia, 2, 146.0);
    sum(s.overall.nia, 3, 106.0);
    sum(s.overall.gea, 1, 83.612736);
    sum(s.overall.no_basis, 1, 232.2576);
    near(s.net_to_gross.unwrap(), 106.0 / 146.0);

    let floors: Vec<&str> = s.floors.iter().map(|f| f.group.name.as_str()).collect();
    assert_eq!(floors, ["Ground", "First", ""], "in the order they come, those without one last");
    sum(s.floors[0].group.gia, 1, 96.0);
    sum(s.floors[0].group.nia, 2, 70.0);
    near(s.floors[0].net_to_gross.unwrap(), 70.0 / 96.0);
    sum(s.floors[1].group.gia, 1, 50.0);
    sum(s.floors[1].group.gea, 1, 83.612736);
    near(s.floors[1].net_to_gross.unwrap(), 0.72);
    assert_eq!((s.floors[2].group.gia, s.floors[2].net_to_gross), (None, None));

    let uses: Vec<&str> = s.uses.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(uses, ["Office", "Retail", "Yard", ""]);
    sum(s.uses[0].gia, 2, 146.0);
    sum(s.uses[0].nia, 2, 70.0);
    sum(s.uses[1].nia, 1, 36.0);
    assert_eq!(s.uses[1].gia, None);
}

#[test]
fn every_length_unit_converts() {
    // One unit to the point: 100 x 100 is 10,000 square units.
    for (unit, m2) in [
        ("mm", 0.01),
        ("cm", 1.0),
        ("m", 10_000.0),
        ("km", 1e10),
        ("in", 6.4516),
        ("ft", 929.0304),
        ("yd", 8361.2736),
        ("mi", 25_899_881_103.36),
        // As people type them.
        ("Metres", 10_000.0),
        ("feet", 929.0304),
    ] {
        let mut d = doc(1, "");
        scaled(&mut d, 0, 1.0, unit);
        measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
        let got = of(&d).rows[0].m2.unwrap_or_else(|| panic!("{unit} is not converted"));
        assert!((got - m2).abs() <= m2 * 1e-9, "{unit}: {got} is not {m2}");
    }
}

#[test]
fn a_page_measured_in_a_unit_nobody_knows_is_left_out_and_counted() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 1.0, "furlong");
    area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "G", "", Some(Basis::Gia));
    let s = of(&d);
    assert_eq!((s.rows[0].status, s.rows[0].m2, s.unknown_unit, s.no_scale), (Status::UnknownUnit, None, 1, 0));
    assert_eq!(s.overall.gia, None);
}

#[test]
fn the_same_paper_reads_differently_across_and_down() {
    let mut d = doc(1, "");
    let scale = Scale { y: 0.2, ..Scale::new(0.1, "m", 2).unwrap() };
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "Plan", &scale).unwrap();
    measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    near(of(&d).rows[0].m2.unwrap(), 200.0);
}

#[test]
fn an_imported_area_in_its_own_unit_converts() {
    // 0.5 ft to the point, areas given in acres and in square feet: 50 ft x 50 ft is 2500 sq ft.
    for (unit, factor) in [("acres", 1.0 / 43_560.0), ("sq ft", 1.0), ("SF", 1.0), ("m\u{b2}", 0.09290304), ("things", 7.0)] {
        let scale = Scale { area_unit: unit.into(), area_factor: factor, ..Scale::new(0.5, "ft", 2).unwrap() };
        let mut d = doc(1, "");
        let new = NewMeasurement {
            page: 0,
            kind: Kind::Area,
            points: block(0.0, 0.0, 100.0, 100.0),
            scale,
            style: Style::default(),
            label: String::new(),
            author: String::new(),
            extras: Extras::default(),
        };
        add(&mut d, &new, &Meta::default()).unwrap();
        // The page itself has no scale; the area brought its own.
        let row = of(&d).rows[0].clone();
        assert_eq!(row.status, Status::Counted, "{unit}");
        near(row.m2.unwrap(), 232.2576);
    }
}

#[test]
fn areas_without_a_scale_are_listed_counted_and_kept_out() {
    for user_unit in ["", "/UserUnit 2"] {
        for (per_point, unit) in [(1.0 / 72.0, "in"), (25.4 / 72.0, "mm"), (2.54 / 72.0, "cm"), (1.0, "pt")] {
            let mut d = doc(2, user_unit);
            scaled(&mut d, 0, 0.1, "m");
            area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "Ground", "Office", Some(Basis::Gia));
            area(&mut d, 0, block(0.0, 0.0, 80.0, 100.0), "Ground", "Office", Some(Basis::Nia));
            area(&mut d, 0, block(0.0, 0.0, 50.0, 100.0), "First", "Office", Some(Basis::Gia));
            let at = [0.0, 0.0];
            let new = NewMeasurement {
                page: 1,
                kind: Kind::Area,
                points: block(0.0, 0.0, 100.0, 100.0),
                scale: scale_at_or(&d, 1, at, per_point, unit).unwrap(),
                style: Style::default(),
                label: String::new(),
                author: String::new(),
                extras: Extras::default(),
            };
            let index = add(&mut d, &new, &Meta::default()).unwrap();
            describe(&mut d, (1, index), "First", "Office", Some(Basis::Nia));
            let s = of(&reopened(&d));
            let last = s.rows.last().unwrap();
            assert_eq!((last.status, last.m2, last.ft2, s.no_scale), (Status::NoScale, None, None, 1), "{user_unit} {unit}");
            sum(s.overall.nia, 1, 80.0);
            // A ratio with part of the net area missing would be wrong, so there is none.
            near(s.floors[0].net_to_gross.unwrap(), 0.8);
            assert_eq!((s.floors[1].net_to_gross, s.floors[1].group.left_out), (None, 1));
            assert_eq!(s.net_to_gross, None);
            // A scale set afterwards is used, without the measurement being drawn again.
            scaled(&mut d, 1, 0.1, "m");
            let s = of(&d);
            assert_eq!((s.no_scale, s.outdated), (0, 1));
            sum(s.overall.nia, 2, 180.0);
        }
    }
}

#[test]
fn a_page_drawn_at_full_size_on_purpose_has_a_scale() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 25.4 / 72.0, "mm");
    measure(&mut d, 0, block(0.0, 0.0, 72.0, 72.0), Extras::default());
    let s = of(&d);
    // An inch by an inch.
    near(s.rows[0].m2.unwrap(), 0.00064516);
    assert_eq!((s.no_scale, s.outdated), (0, 0));
}

#[test]
fn a_corrected_page_scale_counts_and_the_old_figure_is_pointed_out() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let at = area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "G", "", Some(Basis::Gia));
    cutouts::set_cutouts(&mut d, 0, at.1, &[block(10.0, 10.0, 50.0, 50.0)], &Meta::default()).unwrap();
    scaled(&mut d, 0, 200.0, "mm");
    let s = of(&d);
    // 20 m x 20 m less 10 m x 10 m.
    sum(s.overall.gia, 1, 300.0);
    assert_eq!((s.rows[0].outdated, s.outdated), (true, 1));
    rescale(&mut d, None, &Meta::default()).unwrap();
    let s = of(&d);
    sum(s.overall.gia, 1, 300.0);
    assert_eq!(s.outdated, 0);
}

#[test]
fn net_to_gross_needs_both_and_a_gross_area_above_nothing() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "A", "", Some(Basis::Gia));
    area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "B", "", Some(Basis::Nia));
    let hole = measure(&mut d, 0, block(0.0, 0.0, 50.0, 100.0), Extras { deduct: true, ..Extras::default() });
    describe(&mut d, hole, "B", "", Some(Basis::Gia));
    let s = of(&d);
    assert_eq!((s.floors[0].net_to_gross, s.floors[1].net_to_gross), (None, None));
    // 100 net over 100 - 50 gross.
    near(s.net_to_gross.unwrap(), 2.0);
}

#[test]
fn only_areas_are_scheduled_and_unreadable_ones_are_mentioned() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let mut volume = NewMeasurement {
        page: 0,
        kind: Kind::Volume,
        points: block(0.0, 0.0, 100.0, 100.0),
        scale: Scale::new(0.1, "m", 2).unwrap(),
        style: Style::default(),
        label: String::new(),
        author: String::new(),
        extras: Extras { depth: Some(1.0), ..Extras::default() },
    };
    let index = add(&mut d, &volume, &Meta::default()).unwrap();
    let floor = Change { floor: Some("G".into()), ..Change::default() };
    assert!(set(&mut d, &[(0, index)], &floor, &Meta::default()).is_err(), "a volume is not an area");
    (volume.kind, volume.extras) = (Kind::Area, Extras::default());
    let index = add(&mut d, &volume, &Meta::default()).unwrap();
    assert_eq!(of(&d).rows.len(), 1);
    let r = annot(&d, 0, index).unwrap().0;
    d.update_dict(r, |a| {
        a.remove(b"Measure");
    })
    .unwrap();
    let s = of(&d);
    assert_eq!((s.rows.len(), s.unreadable), (0, 1));
    assert!(csv(&s).contains("could not be read"));
}

#[test]
fn a_damaged_or_hostile_record_reads_as_no_details() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    let at = measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    let r = annot(&d, 0, at.1).unwrap().0;
    let long = PdfString::text(&format!("line one\n{}", "x".repeat(100_000)));
    let mut wrong = Dict::new();
    wrong.set(b"Floor".to_vec(), long.clone());
    wrong.set(b"Use".to_vec(), Object::Int(4));
    wrong.set(b"Basis".to_vec(), Object::name("Something newer"));
    for bad in [Object::Int(3), Object::Null, Object::Array(vec![Object::Ref(r)]), Object::Ref(r), Object::Dict(wrong)] {
        d.update_dict(r, |a| a.set(b"PCMeasureDetails".to_vec(), bad.clone())).unwrap();
        let s = of(&d);
        assert_eq!((s.rows.len(), s.rows[0].basis), (1, None));
        assert!(s.rows[0].floor.chars().count() <= MAX_TEXT && !s.rows[0].floor.contains('\n'));
        near(s.rows[0].m2.unwrap(), 100.0);
    }
    set(&mut d, &[at], &Change { basis: Some(Some(Basis::Gia)), ..Change::default() }, &Meta::default()).unwrap();
    assert_eq!(of(&d).rows[0].basis, Some(Basis::Gia));
}

#[test]
fn the_csv_keeps_formula_like_text_as_text_and_says_what_is_missing() {
    let mut d = doc(2, "");
    scaled(&mut d, 0, 0.1, "m");
    let at = area(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), "=1+1", "Shop, \"A\"", Some(Basis::Gia));
    set(&mut d, &[at], &Change { name: Some("@cmd".into()), ..Change::default() }, &Meta::default()).unwrap();
    area(&mut d, 1, block(0.0, 0.0, 100.0, 100.0), "", "", None);
    let text = csv(&of(&d));
    assert!(text.contains("1,\"'@cmd\",\"'=1+1\",\"Shop, \"\"A\"\"\",GIA,100,1076.391042,"), "{text}");
    assert!(text.contains("No scale"), "{text}");
    assert!(text.contains("1 area has no scale and is left out of the totals"), "{text}");
}

/// Two areas with a ratio of 80%: 10 m x 10 m gross and 8 m x 10 m net, both on the ground floor.
fn gross_and_net(d: &mut Document) {
    scaled(d, 0, 0.1, "m");
    area(d, 0, block(0.0, 0.0, 100.0, 100.0), "Ground", "Office", Some(Basis::Gia));
    area(d, 0, block(0.0, 0.0, 80.0, 100.0), "Ground", "Office", Some(Basis::Nia));
}
/// What the schedule says beside the net to gross of all floors, and its notes.
fn said(s: &Schedule) -> (String, String) {
    let line = table(s).into_iter().find(|l| l.cells.contains(&Cell::Fixed("All floors"))).unwrap();
    let Some(Cell::Fixed(beside)) = line.cells.last() else { panic!("{line:?}") };
    ((*beside).to_owned(), joined(&notes(s)))
}

#[test]
fn a_deducted_area_is_below_zero_in_both_units() {
    let mut d = doc(1, "");
    scaled(&mut d, 0, 0.1, "m");
    measure(&mut d, 0, block(0.0, 0.0, 10.0, 20.0), Extras { deduct: true, ..Extras::default() });
    let row = &of(&d).rows[0];
    near(row.m2.unwrap(), -2.0);
    near(row.ft2.unwrap(), -2.0 / 0.09290304);
}

#[test]
fn a_ratio_is_blank_while_measurements_are_missing_and_the_page_is_named() {
    let mut d = doc(3, "");
    gross_and_net(&mut d);
    near(of(&d).net_to_gross.unwrap(), 0.8);
    let cut_short = Listing { truncated: true, ..list(&d) };
    let s = schedule(&d, &cut_short);
    assert_eq!((s.net_to_gross, s.floors[0].net_to_gross), (None, None));
    assert!(said(&s).1.contains("too many measurements"));

    let (page, index) = measure(&mut d, 2, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    let r = annot(&d, page, index).unwrap().0;
    d.update_dict(r, |a| {
        a.remove(b"Measure");
    })
    .unwrap();
    let s = of(&d);
    assert_eq!((s.net_to_gross, s.floors[0].net_to_gross, s.unreadable), (None, None, 1));
    let (beside, notes) = said(&s);
    assert!(beside.contains("could not be read"), "{beside}");
    assert!(notes.contains("could not be read") && notes.contains("page 3"), "{notes}");
}

#[test]
fn an_unreadable_length_does_not_touch_the_areas() {
    let mut d = doc(1, "");
    gross_and_net(&mut d);
    let line = NewMeasurement {
        page: 0,
        kind: Kind::Distance,
        points: vec![[0.0, 0.0], [50.0, 0.0]],
        scale: Scale::default(),
        style: Style::default(),
        label: String::new(),
        author: String::new(),
        extras: Extras::default(),
    };
    let index = add(&mut d, &line, &Meta::default()).unwrap();
    let r = annot(&d, 0, index).unwrap().0;
    d.update_dict(r, |a| {
        a.remove(b"Measure");
    })
    .unwrap();
    assert_eq!(list(&d).unsupported.len(), 1);
    let s = of(&d);
    assert_eq!(s.unreadable, 0);
    near(s.net_to_gross.unwrap(), 0.8);
}

#[test]
fn an_overall_ratio_of_floors_with_only_one_basis_says_so() {
    let mut d = doc(1, "");
    gross_and_net(&mut d);
    assert_eq!(said(&of(&d)).0, "");
    area(&mut d, 0, block(0.0, 0.0, 200.0, 100.0), "First", "", Some(Basis::Gia));
    let s = of(&d);
    // 80 over 100 + 200.
    near(s.net_to_gross.unwrap(), 80.0 / 300.0);
    assert!(said(&s).0.contains("only GIA or only NIA"), "{:?}", said(&s));
}

#[test]
fn imported_circles_and_rectangles_are_mentioned_but_not_listed() {
    let mut d = doc(2, "");
    gross_and_net(&mut d);
    let scale = Object::Dict(Scale::new(0.1, "m", 2).unwrap().dictionary().unwrap());
    for (subtype, measured) in [("Circle", true), ("Square", true), ("Square", false)] {
        let mut shape = Dict::new();
        shape.set(b"Type".to_vec(), Object::name("Annot"));
        shape.set(b"Subtype".to_vec(), Object::name(subtype));
        shape.set(b"Rect".to_vec(), nums([10.0, 10.0, 110.0, 110.0]));
        if measured {
            shape.set(b"Measure".to_vec(), scale.clone());
        }
        let shape = d.add(Object::Dict(shape));
        let page = pdfcraft_model::pages(&d)[1].obj;
        d.update_dict(page, |p| {
            let mut all = p.get(b"Annots").and_then(Object::as_array).cloned().unwrap_or_default();
            all.push(Object::Ref(shape));
            p.set(b"Annots".to_vec(), Object::Array(all));
        })
        .unwrap();
    }
    let s = of(&d);
    assert_eq!((s.rows.len(), s.shapes), (2, 2));
    // Nobody can have given them a basis, so the ratio stands.
    near(s.net_to_gross.unwrap(), 0.8);
    let notes = said(&s).1;
    assert!(notes.contains("2 circle or rectangle areas") && notes.contains("page 2"), "{notes}");
}

#[test]
fn a_counted_area_on_a_hidden_layer_is_pointed_out() {
    let mut d = doc(1, "");
    gross_and_net(&mut d);
    pdfcraft_annot::set_layer(&mut d, 0, 1, Some("Lettings")).unwrap();
    let layer = pdfcraft_annot::layers(&d)[0].0;
    assert_eq!(of(&d).hidden, 0);
    let s = schedule_hiding(&d, &list(&d), &[layer]);
    assert_eq!((s.rows[0].hidden, s.rows[1].hidden, s.hidden), (false, true, 1));
    // It still counts: hiding a layer is not deleting it.
    near(s.net_to_gross.unwrap(), 0.8);
    assert!(said(&s).1.contains("hidden layer"));
}

#[test]
fn the_area_unit_wins_over_a_length_unit_that_is_almost_the_same() {
    // 100 x 100 points at 0.1 m are 100 m2 by length; the area format says a little more, or far more.
    for (factor, want) in [(1.005, Some(100.5)), (1.5, None)] {
        let mut d = doc(1, "");
        let scale = Scale { area_factor: factor, ..Scale::new(0.1, "m", 2).unwrap() };
        set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "Plan", &scale).unwrap();
        measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
        let row = of(&d).rows[0].clone();
        match want {
            Some(m2) => near(row.m2.unwrap(), m2),
            None => assert_eq!((row.m2, row.status), (None, Status::UnknownUnit)),
        }
    }
}

#[test]
fn describing_an_area_dates_the_change() {
    let mut d = doc(1, "");
    let at = measure(&mut d, 0, block(0.0, 0.0, 100.0, 100.0), Extras::default());
    let meta = Meta { date: Some("D:20260102030405Z".into()), ..Meta::default() };
    set(&mut d, &[at], &Change { floor: Some("G".into()), ..Change::default() }, &meta).unwrap();
    assert_eq!(text(&d, &annot(&d, 0, at.1).unwrap().1, b"M"), "D:20260102030405Z");
}

#[test]
fn the_files_say_how_figures_are_rounded_and_the_csv_opens_with_its_accents() {
    let mut d = doc(1, "");
    assert!(notes(&of(&d)).is_empty(), "nothing to say about no areas");
    gross_and_net(&mut d);
    let text = csv(&of(&d));
    assert!(text.starts_with('\u{feff}'), "Excel needs the mark");
    assert!(text.contains("unrounded areas"), "{text}");
}

#[test]
fn a_scale_remembers_how_much_its_page_was_resized() {
    let scale = Scale { resized: 2.5, ..Scale::new(0.1, "m", 2).unwrap() };
    let d = doc(1, "");
    assert_eq!(Scale::read(&d, &Object::Dict(scale.dictionary().unwrap())).unwrap(), scale);
    for bad in [Object::Real(f64::NAN), Object::Real(-1.0), Object::Real(0.0), Object::name("x")] {
        let mut dict = scale.dictionary().unwrap();
        dict.set(b"PCPageScale".to_vec(), bad);
        assert_eq!(Scale::read(&d, &Object::Dict(dict)).unwrap().resized, 1.0);
    }
}
