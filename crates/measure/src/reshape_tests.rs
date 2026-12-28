//! Moving the corners of a saved area, on a sheet whose parts have scales of their own.
use std::sync::Arc;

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
/// The scale of the part of the sheet `p` is well inside of: metres to the point, or 0 where there is none. `None` near an edge.
fn part(p: Point) -> Option<f64> {
    let inside = |low: f64, high: f64| p[0] > low + 0.1 && p[0] < high - 0.1;
    if p[1] < 0.1 || p[1] > 791.9 {
        return None;
    }
    [(0.0, 250.0, LEFT), (250.0, 350.0, 0.0), (350.0, 612.0, RIGHT)].into_iter().find(|(a, b, _)| inside(*a, *b)).map(|(.., s)| s)
}
fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
    vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
}
fn measured(d: &mut Document, points: Vec<Point>, cutouts: Vec<Vec<Point>>) {
    let scale = scale_for(d, 0, &points).unwrap();
    let extras = Extras { cutouts, ..Extras::default() };
    let new =
        NewMeasurement { page: 0, kind: Kind::Area, points, scale, style: Style::default(), label: String::new(), author: String::new(), extras };
    add(d, &new, &Meta::default()).unwrap();
}
fn corners(d: &Document) -> Vec<Point> {
    list(d).measurements[0].points.clone()
}
fn reshape(d: &mut Document, points: &[Point]) -> Result<()> {
    reshape::set_outline(d, 0, 0, points, None, &Meta::default())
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
fn however_corners_are_dragged_the_drawing_and_the_schedule_agree_or_the_schedule_says_so() {
    let mut dice = Dice(7);
    let (mut kept, mut told, mut back) = (0, 0, 0);
    for start in [40.0, 270.0, 380.0].into_iter().cycle().take(90) {
        let mut d = sheet();
        let first = square(start, 200.0, 60.0);
        let own = part(first[0]).unwrap();
        // A step inches to the point: what lengths are read in where there is no scale.
        let per_point = if own == 0.0 { 1.0 / 72.0 } else { own };
        measured(&mut d, first, Vec::new());
        let mut left = false;
        for step in 0..14 {
            let mut points = corners(&d);
            match dice.roll(5) {
                0 => {
                    let by = dice.point()[0] - points[0][0];
                    points.iter_mut().for_each(|p| p[0] += by);
                }
                // Moved as a whole, as a comment is: the next corner that is dragged puts right what that leaves.
                1 => {
                    pdfcraft_annot::move_annotation(&mut d, 0, 0, dice.point()[0] - points[0][0], 0.0, &Meta::default()).unwrap();
                    continue;
                }
                _ => {
                    let at = dice.roll(points.len() as u64) as usize;
                    points[at] = dice.point();
                }
            }
            let before = corners(&d);
            if reshape(&mut d, &points).is_err() {
                assert_eq!(corners(&d), before, "a refused shape changes nothing");
                continue;
            }
            let now = corners(&d);
            let (drawn, scheduled, outdated) = figures(&d);
            let what = format!("start {start}, step {step}: {now:?} drawn {drawn}, scheduled {scheduled:?}, outdated {outdated}");
            assert!((drawn - on_paper(&now) * per_point * per_point).abs() <= drawn.abs() * 1e-6 + 0.01, "its own scale: {what}");
            let mut again = d.clone();
            let changed = rescale(&mut again, None, &Meta::default()).unwrap();
            if now.iter().any(|p| part(*p) == Some(own)) {
                kept += 1;
                back += usize::from(left);
                assert_eq!(changed, 0, "nothing to recalculate: {what}");
                if own > 0.0 {
                    assert!(same(scheduled.unwrap(), drawn) && !outdated, "{what}");
                } else {
                    assert_eq!(schedule(&d, &list(&d)).rows[0].status, Status::NoScale, "{what}");
                }
            } else if now.iter().all(|p| part(*p).is_some_and(|s| s != own)) {
                left = true;
                told += usize::from(outdated);
                let agree = scheduled.is_none_or(|m2| own > 0.0 && same(m2, drawn));
                assert!(agree || outdated, "{what}");
            }
            // Recalculated, they are the same, or there is no scale to schedule it by.
            let (drawn, scheduled, outdated) = figures(&again);
            assert!(scheduled.is_none_or(|m2| same(m2, drawn)) && !outdated, "recalculated: {what}, then {drawn} {scheduled:?}");
        }
    }
    assert!(kept > 100 && told > 20 && back > 20, "the drags go everywhere: {kept} {told} {back}");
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
