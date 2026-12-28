//! Moving the corners of a saved area, on a sheet whose parts have scales of their own.
use std::sync::Arc;

use super::extras::totals;
use super::schedule::{Status, schedule};
use super::*;
use pdfcraft_testkit::Pdf;

/// Metres to the point left of 250 and right of 350; nothing is set between them.
const LEFT: f64 = 0.1;
const RIGHT: f64 = 0.5;

fn sheet() -> Document {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R >>");
    let mut d = Document::open(Arc::new(pdf.build())).unwrap();
    for (x0, x1, per_point) in [(0.0, 250.0, LEFT), (350.0, 612.0, RIGHT)] {
        set_scale(&mut d, 0, [x0, 0.0, x1, 792.0], "Part", &Scale::new(per_point, "m", 2).unwrap()).unwrap();
    }
    d
}
/// Set another scale over the left (0) or the right (2) part of the sheet, and leave the measurements as they are.
fn correct(d: &mut Document, place: usize, per_point: f64) {
    let (x0, x1) = if place == 0 { (0.0, 250.0) } else { (350.0, 612.0) };
    set_scale(d, 0, [x0, 0.0, x1, 792.0], "Part", &Scale::new(per_point, "m", 2).unwrap()).unwrap();
}
/// The part of the sheet `p` is well inside of, from the left. `None` near an edge.
fn place(p: Point) -> Option<usize> {
    let inside = |low: f64, high: f64| p[0] > low + 0.1 && p[0] < high - 0.1;
    if p[1] < 0.1 || p[1] > 791.9 {
        return None;
    }
    [(0.0, 250.0), (250.0, 350.0), (350.0, 612.0)].into_iter().position(|(a, b)| inside(a, b))
}
/// The scale [`sheet`] has there: metres to the point, or 0 where there is none.
fn part(p: Point) -> Option<f64> {
    place(p).and_then(|at| [LEFT, 0.0, RIGHT].get(at).copied())
}
fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
    vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
}
fn measured(d: &mut Document, points: Vec<Point>, cutouts: Vec<Vec<Point>>) {
    measured_as(d, Kind::Area, points, Extras { cutouts, ..Extras::default() });
}
fn measured_as(d: &mut Document, kind: Kind, points: Vec<Point>, extras: Extras) {
    let scale = scale_for(d, 0, &points).unwrap();
    let new = NewMeasurement { page: 0, kind, points, scale, style: Style::default(), label: String::new(), author: String::new(), extras };
    add(d, &new, &Meta::default()).unwrap();
}
fn corners(d: &Document) -> Vec<Point> {
    list(d).measurements[0].points.clone()
}
fn reshape(d: &mut Document, points: &[Point]) -> Result<()> {
    reshape::set_outline(d, 0, 0, points, None, &Meta::default())
}
fn shift(d: &mut Document, dx: f64, dy: f64) {
    let part = reshape::part(d, 0, 0);
    pdfcraft_annot::move_annotation(d, 0, 0, dx, dy, &Meta::default()).unwrap();
    reshape::keep_scale(d, 0, 0, part).unwrap();
}
/// The figures of the drawing and of the schedule, and whether the schedule says that they differ.
fn figures(d: &Document) -> (f64, Option<f64>, bool) {
    let all = list(d);
    let row = schedule(d, &all).rows[0].clone();
    (all.measurements[0].reading.value, row.m2, row.outdated)
}
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= b.abs().max(1e-3) * 1e-6
}
fn on_paper(points: &[Point]) -> f64 {
    let ends = points.iter().zip(points.iter().cycle().skip(1));
    (ends.map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0).abs()
}

#[test]
fn an_area_brought_back_from_another_scale_is_scheduled_by_its_own() {
    let mut d = sheet();
    measured(&mut d, square(40.0, 100.0, 200.0), Vec::new());
    assert!(same(figures(&d).0, 400.0));
    for (i, x) in [(1, 560.0), (2, 560.0), (0, 360.0), (3, 360.0)] {
        let mut points = corners(&d);
        // The same corner, wherever the outline starts now.
        let from = square(40.0, 100.0, 200.0)[i];
        let at = points.iter().position(|p| *p == from).unwrap();
        points[at][0] = x;
        // Each by itself makes a shape whose sides don't cross.
        reshape(&mut d, &points).unwrap();
    }
    // All of it is in the other part now: the schedule goes by that one, and says that the drawing doesn't.
    let (drawn, scheduled, outdated) = figures(&d);
    assert!(same(drawn, 400.0) && same(scheduled.unwrap(), 10_000.0) && outdated);
    for (from, x) in [([360.0, 300.0], 40.0), ([360.0, 100.0], 40.0)] {
        let mut points = corners(&d);
        let at = points.iter().position(|p| *p == from).unwrap();
        points[at][0] = x;
        reshape(&mut d, &points).unwrap();
    }
    let (drawn, scheduled, outdated) = figures(&d);
    assert!(same(drawn, 1040.0) && same(scheduled.unwrap(), 1040.0) && !outdated, "{drawn} {scheduled:?} {outdated}");
    assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0, "nothing to recalculate");
    assert_eq!(figures(&d).0, drawn);
}

/// A small generator, so that a failure comes again.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
    fn point(&mut self) -> Point {
        // Now and then off the page, and now and then right on an edge of it or of a part.
        let x = match self.roll(8) {
            0 => [0.0, 250.0, 350.0, 612.0, 612.015][self.roll(5) as usize],
            _ => self.roll(7000) as f64 / 10.0 - 40.0,
        };
        [x, self.roll(8600) as f64 / 10.0 - 30.0]
    }
}

#[test]
fn however_areas_and_corners_are_dragged_the_drawing_and_the_schedule_agree_or_the_schedule_says_so() {
    let mut dice = Dice(7);
    let (mut kept, mut told, mut back, mut moved, mut stale) = (0, 0, 0, 0, 0);
    for start in [40.0, 270.0, 380.0].into_iter().cycle().take(150) {
        let mut d = sheet();
        let first = square(start, 200.0, 60.0);
        let (home, own) = (place(first[0]).unwrap(), part(first[0]).unwrap());
        // What is set over the part it belongs to now.
        let mut set = own;
        // A step inches to the point: what lengths are read in where there is no scale.
        let per_point = if own == 0.0 { 1.0 / 72.0 } else { own };
        measured(&mut d, first, Vec::new());
        let mut left = false;
        for step in 0..14 {
            let mut points = corners(&d);
            let how = dice.roll(5);
            if dice.roll(6) == 0 {
                // The scale of a part is corrected, and the measurement isn't.
                let (place, per_point) = (dice.roll(2) as usize * 2, 0.6 + f64::from(step) / 100.0);
                correct(&mut d, place, per_point);
                if place == home {
                    set = per_point;
                }
                // Out of a part whose scale isn't its own any more, nothing ties it to that part.
                if !same(set, own) && !points.iter().any(|p| self::place(*p) == Some(home)) {
                    break;
                }
            }
            match how {
                0 => {
                    let by = dice.point()[0] - points[0][0];
                    points.iter_mut().for_each(|p| p[0] += by);
                }
                // Moved as a whole, as a comment is.
                1 => shift(&mut d, dice.point()[0] - points[0][0], 0.0),
                _ => {
                    let at = dice.roll(points.len() as u64) as usize;
                    points[at] = dice.point();
                }
            }
            let before = corners(&d);
            if how == 1 {
                moved += 1;
            } else if reshape(&mut d, &points).is_err() {
                assert_eq!(corners(&d), before, "a refused shape changes nothing");
                continue;
            }
            let now = corners(&d);
            let (drawn, scheduled, outdated) = figures(&d);
            let what = format!("start {start}, step {step}: {now:?} drawn {drawn}, scheduled {scheduled:?}, outdated {outdated}");
            assert!((drawn - on_paper(&now) * per_point * per_point).abs() <= drawn.abs() * 1e-6 + 0.01, "its own scale: {what}");
            let mut again = d.clone();
            let changed = rescale(&mut again, None, &Meta::default()).unwrap();
            let at_home = now.iter().any(|p| place(*p) == Some(home));
            if at_home && !same(set, own) {
                stale += 1;
                let (put_right, _, outdated) = figures(&again);
                assert!((put_right - on_paper(&now) * set * set).abs() <= put_right * 1e-6 + 0.01, "by {set} now, not {put_right}: {what}");
                assert!(!outdated && figures(&d).2, "the schedule says so until then: {what}");
            } else if at_home {
                kept += 1;
                back += usize::from(left);
                assert_eq!(changed, 0, "nothing to recalculate: {what}");
                let total = totals(&list(&again).measurements).iter().map(|t| t.value).sum::<f64>();
                assert!(same(total, drawn), "totals {total}: {what}");
                if own > 0.0 {
                    assert!(same(scheduled.unwrap(), drawn) && !outdated, "{what}");
                } else {
                    assert_eq!(schedule(&d, &list(&d)).rows[0].status, Status::NoScale, "{what}");
                }
            } else if now.iter().all(|p| place(*p).is_some_and(|at| at != home)) {
                left = true;
                told += usize::from(outdated);
                let agree = scheduled.is_none_or(|m2| own > 0.0 && same(m2, drawn));
                assert!(agree || outdated, "{what}");
            }
            // Recalculated, they are the same, or there is no scale to schedule it by.
            let (drawn, scheduled, outdated) = figures(&again);
            assert!(scheduled.is_none_or(|m2| same(m2, drawn)) && !outdated, "recalculated: {what}, then {drawn} {scheduled:?}");
            if !at_home && !same(set, own) {
                break;
            }
        }
    }
    assert!(kept > 100 && told > 20 && back > 20 && moved > 50 && stale > 20, "the drags go everywhere: {kept} {told} {back} {moved} {stale}");
}

#[test]
fn a_shape_without_an_area_or_smaller_than_its_cut_out_says_so() {
    let mut d = sheet();
    measured(&mut d, square(40.0, 100.0, 100.0), vec![square(60.0, 120.0, 20.0)]);
    let before = corners(&d);
    for (points, word) in [
        (vec![[40.0, 100.0], [140.0, 100.0], [90.0, 100.0]], "one line"),
        (vec![[40.0, 100.0], [140.0, 100.0], [90.0, 100.000_001]], "one line"),
        (square(60.0, 120.0, 0.5), "smaller than what is cut out"),
        (square(60.0, 120.0, 0.001), "smaller than what is cut out"),
        (square(65.0, 120.0, 60.0), "past the edge"),
    ] {
        let said = reshape(&mut d, &points).unwrap_err().to_string();
        assert!(said.contains(word), "{points:?}: {said}");
    }
    assert_eq!(corners(&d), before);
    // A flat one is no area without a cut-out either.
    let mut d = sheet();
    measured(&mut d, square(40.0, 100.0, 100.0), Vec::new());
    assert!(reshape(&mut d, &[[40.0, 100.0], [140.0, 200.0], [90.0, 150.0]]).unwrap_err().to_string().contains("one line"));
}

#[test]
fn as_many_cut_outs_are_given_as_there_are() {
    let mut d = sheet();
    let holes = vec![square(60.0, 120.0, 10.0), square(90.0, 120.0, 10.0)];
    let outline = square(40.0, 100.0, 100.0);
    measured(&mut d, outline.clone(), holes.clone());
    let more = [holes.clone(), vec![square(60.0, 160.0, 10.0)]].concat();
    for wrong in [&[][..], &holes[..1], &more] {
        let said = reshape::set_outline(&mut d, 0, 0, &outline, Some(wrong), &Meta::default()).unwrap_err().to_string();
        assert!(said.contains("2 cut-outs"), "{said}");
        assert_eq!(list(&d).measurements[0].extras.cutouts, holes);
    }
    reshape::set_outline(&mut d, 0, 0, &outline, Some(&[square(62.0, 120.0, 10.0), holes[1].clone()]), &Meta::default()).unwrap();
    assert_eq!(list(&d).measurements[0].extras.cutouts.len(), 2);
}

#[test]
fn an_area_moved_half_into_another_scale_keeps_its_own() {
    let mut d = sheet();
    measured(&mut d, square(360.0, 100.0, 200.0), vec![square(420.0, 120.0, 20.0)]);
    let was = figures(&d);
    assert!(same(was.0, 9900.0));
    // Its first corner is in the other part, then in no part, and its right side still in its own.
    for dx in [-120.0, 40.0] {
        shift(&mut d, dx, 0.0);
        assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0);
        let (drawn, scheduled, outdated) = figures(&d);
        assert!(same(drawn, was.0) && same(scheduled.unwrap(), was.0) && !outdated, "{drawn} {scheduled:?}");
    }
    // With none of it left in its own part the schedule says so, until it is recalculated.
    shift(&mut d, -240.0, 0.0);
    let (drawn, scheduled, outdated) = figures(&d);
    assert!(same(drawn, was.0) && same(scheduled.unwrap(), 396.0) && outdated, "{drawn} {scheduled:?}");
    assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 1);
    assert!(same(figures(&d).0, 396.0));
}

#[test]
fn volumes_and_lengths_that_are_moved_keep_their_scale_while_a_point_is_under_it() {
    let mut dice = Dice(11);
    let depth = Extras { depth: Some(3.0), ..Extras::default() };
    let (mut kept, mut second) = (0, 0);
    for (kind, shape, extras) in [
        (Kind::Volume, square(0.0, 0.0, 120.0), depth),
        (Kind::Distance, vec![[0.0, 0.0], [120.0, 30.0]], Extras::default()),
        (Kind::Perimeter, vec![[0.0, 0.0], [60.0, 30.0], [120.0, 0.0]], Extras::default()),
    ] {
        for start in [40.0, 380.0].into_iter().cycle().take(20) {
            let mut d = sheet();
            let from: Vec<Point> = shape.iter().map(|p| [p[0] + start, p[1] + 200.0]).collect();
            let own = part(from[0]);
            measured_as(&mut d, kind, from.clone(), extras.clone());
            let was = list(&d).measurements[0].reading.value;
            let mut at = start;
            for _ in 0..10 {
                let to = dice.point()[0];
                shift(&mut d, to - at, 0.0);
                at = to;
                let now = corners(&d);
                if kind != Kind::Volume {
                    let as_drawn = now.iter().zip(&from).all(|(a, b)| (a[0] - b[0] - at + start).abs() < 1e-6 && a[1] == b[1]);
                    assert!(as_drawn, "a length is never turned round: {now:?}");
                }
                if now.iter().any(|p| part(*p) == own) {
                    kept += 1;
                    second += usize::from(part(now[0]) != own);
                    let mut again = d.clone();
                    assert_eq!(rescale(&mut again, None, &Meta::default()).unwrap(), 0, "{kind:?} {now:?}");
                    assert!(same(list(&again).measurements[0].reading.value, was));
                }
            }
            // Wholly in the other part it is recalculated by that one.
            shift(&mut d, if start < 250.0 { 400.0 } else { 40.0 } - at, 0.0);
            rescale(&mut d, None, &Meta::default()).unwrap();
            assert!(!same(list(&d).measurements[0].reading.value, was), "{kind:?}");
        }
    }
    assert!(kept > 100 && second > 10, "{kept} {second}");
}

#[test]
fn a_shape_that_is_too_small_is_not_said_to_lack_corners() {
    let mut d = sheet();
    measured(&mut d, square(40.0, 100.0, 100.0), Vec::new());
    let said = reshape(&mut d, &square(40.0, 100.0, 0.5)).unwrap_err().to_string();
    assert!(said.contains("too small") && !said.contains("three"), "{said}");
}

#[test]
fn a_cut_out_can_t_be_made_flat() {
    let mut d = sheet();
    let (outline, hole) = (square(40.0, 100.0, 100.0), square(60.0, 120.0, 10.0));
    measured(&mut d, outline.clone(), vec![hole.clone()]);
    let flat = vec![[60.0, 120.0], [70.0, 120.0], [80.0, 120.0], [65.0, 120.0]];
    let given = std::slice::from_ref(&flat);
    let by_tool = reshape::set_outline(&mut d, 0, 0, &outline, Some(given), &Meta::default());
    let by_hand = reshape::set_holes(&mut d, 0, 0, given, &Meta::default());
    let added = reshape::set_holes(&mut d, 0, 0, &[hole.clone(), flat], &Meta::default());
    for said in [by_tool, by_hand, added] {
        assert!(said.unwrap_err().to_string().contains("one line"));
    }
    assert_eq!(list(&d).measurements[0].extras.cutouts, [hole]);
}

/// Each kind that has a scale, 200 points wide from `x`.
fn wide(x: f64) -> [(Kind, Vec<Point>, Extras); 4] {
    let depth = Extras { depth: Some(3.0), ..Extras::default() };
    [
        (Kind::Area, square(x, 200.0, 200.0), Extras::default()),
        (Kind::Volume, square(x, 200.0, 200.0), depth),
        (Kind::Distance, vec![[x, 200.0], [x + 200.0, 200.0]], Extras::default()),
        (Kind::Perimeter, vec![[x, 200.0], [x + 100.0, 200.0], [x + 200.0, 200.0]], Extras::default()),
    ]
}
/// What the measurement reads with `per_point` metres to the point.
fn read_at(d: &Document, per_point: f64) -> f64 {
    let m = list(d).measurements[0].clone();
    super::extras::under(&m, &Scale::new(per_point, "m", 2).unwrap()).unwrap().0.value
}
fn recalculated(d: &Document) -> f64 {
    let mut d = d.clone();
    rescale(&mut d, None, &Meta::default()).unwrap();
    list(&d).measurements[0].reading.value
}

#[test]
fn a_measurement_moved_after_its_part_was_corrected_still_belongs_to_that_part() {
    for (kind, points, extras) in wide(380.0) {
        // Half out of the part before its scale is corrected, or after.
        for before in [true, false] {
            let mut d = sheet();
            measured_as(&mut d, kind, points.clone(), extras.clone());
            if before {
                shift(&mut d, -180.0, 0.0);
            }
            correct(&mut d, 2, 1.0);
            for dx in [if before { 1.0 } else { -180.0 }, 1.0, -1.0] {
                shift(&mut d, dx, 0.0);
                let is = recalculated(&d);
                assert!(same(is, read_at(&d, 1.0)), "{kind:?}, moved {dx}, out before {before}: {is}");
            }
        }
    }
}

#[test]
fn the_scale_a_part_had_before_does_not_draw_a_measurement_to_another_part_that_has_it() {
    for (kind, points, extras) in wide(380.0) {
        let mut d = sheet();
        measured_as(&mut d, kind, points, extras);
        // The left part has what the right one was wrongly set to.
        correct(&mut d, 0, RIGHT);
        correct(&mut d, 2, 1.0);
        shift(&mut d, -180.0, 0.0);
        assert!(same(recalculated(&d), read_at(&d, 1.0)), "{kind:?}");
    }
}

#[test]
fn a_measurement_moved_out_and_back_after_its_part_was_corrected_is_scaled_by_a_part_it_lies_in() {
    for (kind, points, extras) in wide(380.0) {
        let mut d = sheet();
        measured_as(&mut d, kind, points, extras);
        // Wholly out, where it belongs to the left part, and half back: its own scale is still that of the right one.
        for dx in [-340.0, 160.0] {
            shift(&mut d, dx, 0.0);
        }
        assert!(same(recalculated(&d), read_at(&d, RIGHT)), "{kind:?}");
        // Recalculated in the left part it is of that one, also half out of it.
        shift(&mut d, -160.0, 0.0);
        rescale(&mut d, None, &Meta::default()).unwrap();
        correct(&mut d, 0, 0.3);
        shift(&mut d, 160.0, 0.0);
        assert!(same(recalculated(&d), read_at(&d, 0.3)), "{kind:?}");
    }
}

#[test]
fn moving_a_measurement_after_the_scale_of_its_part_was_removed_changes_nothing() {
    for (kind, points, extras) in wide(380.0) {
        let mut d = sheet();
        measured_as(&mut d, kind, points, extras);
        shift(&mut d, -180.0, 0.0);
        let page = page(&d, 0).unwrap();
        let left = d.resolve(page.dict.get(b"VP").unwrap()).as_array().unwrap()[..1].to_vec();
        d.update_dict(page.obj, |p| p.set(b"VP".to_vec(), Object::Array(left))).unwrap();
        let is = recalculated(&d);
        assert!(!same(is, read_at(&d, LEFT)));
        shift(&mut d, 1.0, 0.0);
        assert!(same(recalculated(&d), is), "{kind:?}: {is}, then {}", recalculated(&d));
    }
}

#[test]
fn correcting_the_measurements_with_the_scale_gives_the_right_figure_wherever_they_were_moved() {
    for (kind, points, extras) in wide(380.0) {
        let mut d = sheet();
        measured_as(&mut d, kind, points, extras);
        shift(&mut d, -180.0, 0.0);
        correct(&mut d, 2, 1.0);
        assert_eq!(rescale(&mut d, Some(0), &Meta::default()).unwrap(), 1);
        for dx in [0.0, 1.0, -30.0] {
            shift(&mut d, dx, 0.0);
            assert!(same(list(&d).measurements[0].reading.value, read_at(&d, 1.0)), "{kind:?}");
            assert_eq!(rescale(&mut d, None, &Meta::default()).unwrap(), 0, "{kind:?}");
        }
    }
}

#[test]
fn a_cut_out_can_t_be_dragged_to_a_sliver() {
    let mut d = sheet();
    let (outline, hole) = (square(40.0, 100.0, 100.0), square(60.0, 120.0, 20.0));
    measured(&mut d, outline, vec![hole.clone()]);
    let sliver = vec![[60.0, 120.0], [80.0, 120.0], [80.0, 120.25], [60.0, 120.25]];
    assert!(reshape::set_holes(&mut d, 0, 0, &[sliver], &Meta::default()).unwrap_err().to_string().contains("one line"));
    // Small, but as wide as it is high.
    reshape::set_holes(&mut d, 0, 0, &[square(60.0, 120.0, 0.6)], &Meta::default()).unwrap();
}
