//! What stands against the walls and could be furniture or wall: counted as floor to begin with, shown, and for the person
//! to choose.
use super::furnished::{none, pen, plan50, rects, walls};
use super::*;

impl Plan {
    /// The room is `want` as it is found, or with one or two of its parts switched.
    pub(super) fn is_or_shown(&self, what: &str, at: [f64; 2], want: f64, wrong: &mut Vec<String>) {
        let Ok(room) = self.find(at) else { return wrong.push(format!("{what}: refused")) };
        let near = |room: &Room| (self.area(room) - want).abs() <= 0.02 + want * 0.002;
        if !near(&room) && !self.choices(&room).iter().any(near) {
            wrong.push(format!("{what}: {:.2}, not {want:.2}, with parts {:?}", self.area(&room), self.sizes(&room)));
        }
    }
    /// The room with one or two of its parts counted the other way.
    fn choices(&self, room: &Room) -> Vec<Room> {
        let n = room.parts.len();
        let other = |a: usize, b: usize| room.parts.iter().enumerate().map(|(i, p)| p.counted != (i == a || i == b)).collect::<Vec<_>>();
        (0..n).flat_map(|a| (a..n).map(move |b| (a, b))).filter_map(|(a, b)| room.choose(&other(a, b))).collect()
    }
    fn sizes(&self, room: &Room) -> Vec<(f64, bool)> {
        room.parts.iter().map(|p| ((p.area() / self.per / self.per * 100.0).round() / 100.0, p.counted)).collect()
    }
}
fn sofa(plan: Plan, x: f64, y: f64, w: f64, d: f64) -> Plan {
    plan.rect([x, y - d, x + w, y], "s").lines(&[
        [x, y - 0.2, x + w, y - 0.2],
        [x + 0.2, y - d, x + 0.2, y - 0.2],
        [x + w - 0.2, y - d, x + w - 0.2, y - 0.2],
    ])
}
fn units(plan: Plan, n: u32, d: f64, top: f64) -> Plan {
    let long = f64::from(n) * 0.6;
    let plan = plan.lines(&[[0.0, top - d, long, top - d], [long, top - d, long, top]]);
    (1..n).fold(plan, |plan, i| plan.line([f64::from(i) * 0.6, top - d], [f64::from(i) * 0.6, top]))
}

#[test]
fn what_stands_against_a_wall_is_floor_unless_someone_says_otherwise() {
    let mut wrong = Vec::new();
    let mut check = |what: &str, plan: Plan, at: [f64; 2], want: f64, part: f64| {
        let Ok(room) = plan.find(at) else { return wrong.push(format!("{what}: refused")) };
        if (plan.area(&room) - want).abs() > 0.02 + want * 0.002 {
            wrong.push(format!("{what}: {:.2}, not {want:.2}, with parts {:?}", plan.area(&room), plan.sizes(&room)));
        }
        if !plan.sizes(&room).iter().any(|(size, counted)| *counted && (size - part).abs() < 0.03) {
            wrong.push(format!("{what}: no part of {part:.2} in {:?}", plan.sizes(&room)));
        }
        if !room.doubts.is_empty() {
            wrong.push(format!("{what}: a warning, {:?}", room.doubts));
        }
        // Left out again, the area is less by just that much.
        let without = room.choose(&vec![false; room.parts.len()]);
        let all: f64 = plan.sizes(&room).iter().filter(|(_, counted)| *counted).map(|(size, _)| size).sum();
        if !without.as_ref().is_some_and(|w| (plan.area(w) - want + all).abs() < 0.03) {
            wrong.push(format!("{what}: {:?} without them", without.map(|w| plan.area(&w))));
        }
    };
    let room = |w: f64, h: f64| walls(w, h, 0.1);
    check("a sofa", sofa(room(3.6, 3.0), 0.3, 3.0, 2.0, 0.9), [3.2, 1.0], 10.8, 1.8);
    check("an armchair", sofa(room(4.4, 3.6), 0.3, 3.6, 0.9, 0.9), [4.0, 1.0], 15.84, 0.81);
    check("kitchen units", units(room(3.6, 3.0), 3, 0.6, 3.0), [3.2, 1.0], 10.8, 1.08);
    let robe =
        |w: f64, h: f64| room(w, h).rect([0.0, h - 0.6, w, h], "s").line([w / 3.0, h - 0.6], [w / 3.0, h]).line([w / 1.5, h - 0.6], [w / 1.5, h]);
    check("a wardrobe from wall to wall", robe(3.6, 3.0), [3.2, 1.0], 10.8, 2.16);
    check("a wardrobe and its rail", robe(3.8, 3.4).line([0.05, 3.1], [3.75, 3.1]), [3.2, 1.0], 12.92, 2.28);
    check("a radiator", room(4.0, 3.5).rect([0.8, 3.4, 2.72, 3.5], "s"), [3.0, 2.0], 14.0, 0.19);
    none(wrong);
}

#[test]
fn sofas_kitchens_and_wardrobes_of_every_size_come_right_or_are_shown() {
    let mut wrong = Vec::new();
    let room = || walls(4.4, 3.6, 0.1);
    for w in [0.9, 1.6, 2.0, 2.4] {
        for d in [0.8, 0.9, 1.0] {
            sofa(room(), 0.3, 3.6, w, d).is_or_shown(&format!("a sofa of {w} by {d}"), [4.0, 1.0], 15.84, &mut wrong);
        }
    }
    for n in 1..7 {
        let plan = units(room(), n, 0.6, 3.6);
        plan.is_or_shown(&format!("{n} units"), [4.0, 1.0], 15.84, &mut wrong);
        rects(plan, &[[0.7, 3.1, 1.1, 3.5]]).is_or_shown(&format!("{n} units and a hob"), [4.0, 1.0], 15.84, &mut wrong);
    }
    for d in [0.55, 0.6, 0.65] {
        for bays in [1, 2, 3, 4] {
            let plan = room().rect([0.0, 3.6 - d, 4.4, 3.6], "s").line([0.05, 3.6 - d / 2.0], [4.35, 3.6 - d / 2.0]);
            let plan = (1..bays).map(|i| 4.4 * f64::from(i) / f64::from(bays)).fold(plan, |plan, x| plan.line([x, 3.6 - d], [x, 3.6]));
            plan.is_or_shown(&format!("{bays} bays of {d}"), [4.0, 1.0], 15.84, &mut wrong);
        }
    }
    none(wrong);
}

#[test]
fn walls_of_the_drawing_arent_offered_as_furniture() {
    // The partition between two rooms, and one that ends in the room.
    let two = plan50().rect([-0.3, -0.3, 8.4, 4.3], "s").rect([0.0, 0.0, 4.0, 4.0], "s").rect([4.1, 0.0, 8.1, 4.0], "s");
    let room = two.find([2.0, 2.0]).unwrap();
    assert!(room.parts.is_empty() && room.doubts.is_empty(), "{room:?}");
    two.measures([2.0, 2.0], 16.0, 0.02);
    let nib = walls(5.0, 4.0, 0.1).raw(&pen(0.35)).rect([2.4, 2.2, 2.5, 4.0], "s");
    let room = nib.find([1.0, 1.0]).unwrap();
    assert_eq!(nib.sizes(&room), [(0.18, false)], "a wall by default, and shown");
    assert!((nib.area(&room) - (20.0 - 0.18)).abs() < 0.03);
    // Whoever knows better can say so.
    assert!((nib.area(&room.choose(&[true]).unwrap()) - 20.0).abs() < 0.03);
}

#[test]
fn each_part_is_chosen_on_its_own_and_the_choice_can_be_taken_back() {
    let plan = units(sofa(walls(5.0, 4.0, 0.1), 2.6, 4.0, 2.0, 0.9), 2, 0.6, 4.0);
    let room = plan.find([4.0, 1.0]).unwrap();
    assert_eq!(plan.sizes(&room), [(1.8, true), (0.72, true)]);
    let area = |counted: &[bool]| plan.area(&room.choose(counted).unwrap());
    assert!((area(&[false, true]) - 18.2).abs() < 0.03 && (area(&[true, false]) - 19.28).abs() < 0.03);
    assert!((area(&[false, false]) - 17.48).abs() < 0.03);
    assert_eq!(room.choose(&[true, true]).unwrap(), room);
    // Fewer or more than there are.
    assert_eq!(room.choose(&[]).unwrap(), room);
    assert_eq!(room.choose(&[true, true, false, false]).unwrap(), room);
}

#[test]
fn a_doorway_with_lines_drawn_through_it_is_shown_as_a_part() {
    // The cavity of the wall runs on behind the door, so the doorway looks like a niche.
    let ring = [[0.0, 1.0], [-0.1, 1.0], [-0.1, 1.9], [0.0, 1.9], [0.0, 4.0], [5.0, 4.0], [5.0, 0.0], [0.0, 0.0]];
    let plan = plan50().rect([-0.3, -0.3, 5.3, 4.3], "s").rect([-0.2, -0.2, 5.2, 4.2], "s").poly(&ring, "s");
    let room = plan.find([2.0, 2.0]).unwrap();
    // The inside leaf of the wall is shown too, and left out.
    assert_eq!(plan.sizes(&room), [(3.67, false), (0.09, true)]);
    let without = room.choose(&[false, false]).unwrap();
    assert!((plan.area(&without) - 20.0).abs() < 0.02, "{}: {:?}", plan.area(&without), plan.real(&without.outline));
}

#[test]
fn a_cistern_and_a_basin_dont_wall_off_what_is_between_them() {
    let plan = rects(walls(3.1, 1.5, 0.1), &[[0.2, 0.0, 0.6, 0.18], [0.05, 1.05, 0.55, 1.45]]);
    let mut wrong = Vec::new();
    plan.is_or_shown("a cloakroom", [1.5, 0.6], 4.65, &mut wrong);
    none(wrong);
}

#[test]
fn what_would_cut_a_room_in_two_comes_with_a_warning() {
    let warns = |what: &str, plan: Plan, at: [f64; 2], doubt: Doubt| {
        let room = plan.find(at).unwrap();
        assert!(room.doubts.contains(&doubt), "{what}: {:.2}, {room:?}", plan.area(&room));
    };
    // Pipes from wall to wall, whose lines stop at walls that run on.
    warns("pipes", walls(6.0, 5.0, 0.2).lines(&[[1.5, 0.0, 1.5, 5.0], [1.6, 0.0, 1.6, 5.0]]), [3.5, 2.0], Doubt::CloseLines);
    // Cubicles of thin board.
    warns("cubicles", walls(6.0, 4.0, 0.2).lines(&[[0.0, 1.6, 6.0, 1.6], [0.0, 1.625, 6.0, 1.625]]), [3.0, 3.0], Doubt::CloseLines);
    // An oval core with a door in it: too odd a shape to offer for cutting out.
    let oval = |by: f64| {
        (1..24).map(move |i| f64::from(i) * std::f64::consts::PI / 12.0).map(move |a| [6.0 - (2.5 - by) * a.cos(), 4.5 - (1.8 - by) * a.sin()])
    };
    let core: Vec<[f64; 2]> = oval(0.0).chain(oval(0.2).rev()).collect();
    warns("a core", walls(12.0, 9.0, 0.3).poly(&core, "s"), [1.0, 1.0], Doubt::LinesInside);
    // Nothing of the sort: tables, chairs and a bed.
    let plain = rects(walls(6.0, 5.0, 0.2), &[[2.0, 2.0, 3.6, 2.8], [2.2, 1.5, 2.6, 1.9], [4.4, 0.0, 5.9, 2.0], [0.0, 3.0, 0.6, 4.8]]);
    let room = plain.find([1.0, 1.0]).unwrap();
    assert!(room.doubts.is_empty() && (plain.area(&room) - 30.0).abs() < 0.05, "{room:?}");
}
