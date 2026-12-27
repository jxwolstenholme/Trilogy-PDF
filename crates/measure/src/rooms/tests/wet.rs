//! Bathrooms, WCs and en suites, where fittings stand close together under the swing of the door, and the warning for an
//! outline that follows something other than a wall.
use super::furnished::{none, pen, plan50, rects, walls};
use super::*;

const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

/// A room of `w` by `h` whose walls, `t` thick, are open for a door from `from` to `to` in the south wall.
fn with_door([w, h]: [f64; 2], t: f64, [from, to]: [f64; 2]) -> Plan {
    let mut ring = vec![[from, 0.0]];
    if from > 0.0 {
        ring.push([0.0, 0.0]);
    }
    ring.extend([[0.0, h], [w, h], [w, 0.0], [to, 0.0], [to, -t], [w + t, -t], [w + t, h + t], [-t, h + t], [-t, -t], [from, -t]]);
    plan50().poly(&ring, "s").raw(&pen(0.13))
}
/// A leaf hung at `from`, open into the room, and its swing.
fn swing(plan: Plan, from: f64, wide: f64) -> Plan {
    plan.rect([from, 0.0, from + 0.04, wide], "s").arc([from, 0.0], [from + wide, 0.0], QUARTER)
}
/// A cistern and a pan on the west wall, `y` up from the south.
fn wc_west(plan: Plan, y: f64) -> Plan {
    let pan: Vec<[f64; 2]> = (0..24).map(|i| f64::from(i) * QUARTER / 6.0).map(|a| [0.42 + 0.25 * a.cos(), y + 0.18 * a.sin()]).collect();
    plan.rect([0.0, y - 0.19, 0.17, y + 0.19], "s").poly(&pan, "s")
}
/// A basin with its bowl.
fn basin(plan: Plan, [x0, y0, x1, y1]: [f64; 4]) -> Plan {
    plan.rect([x0, y0, x1, y1], "s").circle([(x0 + x1) * 0.5, (y0 + y1) * 0.5], 0.13)
}
/// A shower tray with a cross and a drain, as they are drawn.
fn shower(plan: Plan, r: [f64; 4]) -> Plan {
    let [x0, y0, x1, y1] = r;
    plan.rect(r, "s").line([x0, y0], [x1, y1]).line([x0, y1], [x1, y0]).circle([(x0 + x1) * 0.5, (y0 + y1) * 0.5], 0.05)
}
impl Plan {
    /// The room measures `want` as it is found, with no warning.
    fn is_plainly(&self, what: &str, at: [f64; 2], want: f64, wrong: &mut Vec<String>) {
        match self.find(at) {
            Ok(room) if (self.area(&room) - want).abs() <= 0.02 + want * 0.002 && room.doubts.is_empty() && room.check.is_empty() => {}
            Ok(room) => wrong.push(format!("{what}: {:.3}, not {want:.3}, {:?}, {:?}", self.area(&room), room.doubts, self.real(&room.outline))),
            Err(e) => wrong.push(format!("{what}: refused, {e:?}")),
        }
    }
}

#[test]
fn an_outline_that_follows_no_wall_says_where() {
    // A circle three quarters round the hinge: too far round for the swing of a door.
    let plan = with_door([1.4, 2.0], 0.2, [0.2, 1.1]).arc([1.1, -0.2], [0.2, -0.2], -3.0 * QUARTER);
    let found = plan.find([0.7, 1.4]).unwrap();
    assert!(
        (plan.area(&found) - 2.8).abs() < 0.03 || found.doubts.contains(&Doubt::CheckEdge) && !found.check.is_empty(),
        "{:.2} {:?}",
        plan.area(&found),
        found.doubts
    );
    // One heavy line for a wall is all there is on that side: only that side is marked.
    let plan = plan50().raw(&pen(0.5)).lines(&[[0.0, 0.0, 6.0, 0.0], [6.0, 0.0, 6.0, 4.0], [6.0, 4.0, 0.0, 4.0], [0.0, 4.0, 0.0, 0.0]]);
    let plan = plan.lines(&[[-0.2, -0.2, 6.2, -0.2], [6.2, -0.2, 6.2, 4.2], [6.2, 4.2, -0.2, 4.2], [-0.2, 4.2, -0.2, -0.2]]);
    let plan = plan.lines(&[[3.0, 0.0, 3.0, 1.5], [3.0, 2.3, 3.0, 4.0]]).raw(&pen(0.1)).lines(&[
        [0.5, 0.5, 2.0, 0.5],
        [4.0, 1.0, 5.5, 1.0],
        [4.0, 3.0, 5.5, 3.0],
    ]);
    let room = plan.find([1.0, 1.0]).unwrap();
    assert!(room.doubts.contains(&Doubt::CheckEdge), "{:.2} {:?}", plan.area(&room), room.doubts);
    let marked = plan.real(&room.check.concat());
    assert!(!marked.is_empty() && marked.iter().all(|p| (p[0] - 3.0).abs() < 0.02), "{marked:?}");
}

#[test]
fn fittings_drawn_into_one_another_are_never_followed_unsaid() {
    let mut wrong = Vec::new();
    for x in [0.2, 0.25, 0.3, 0.4] {
        for y in [1.8, 1.9, 2.0] {
            let plan = basin(wc_west(with_door([2.2, 2.4], 0.1, [1.3, 2.06]), y), [x, 1.98, x + 0.56, 2.4]);
            let Ok(room) = plan.find([1.4, 1.2]) else { continue };
            if room.doubts.is_empty() {
                plan.is_or_shown(&format!("{x} {y}"), [1.4, 1.2], 5.28, &mut wrong);
            }
        }
    }
    none(wrong);
}

#[test]
fn an_ordinary_room_has_nothing_marked() {
    let mut wrong = Vec::new();
    let room = || with_door([3.6, 3.0], 0.1, [0.2, 1.0]);
    room().is_plainly("bare", [2.0, 1.5], 10.8, &mut wrong);
    let door = || swing(room(), 0.2, 0.8);
    door().is_plainly("a door", [2.0, 1.5], 10.8, &mut wrong);
    rects(door(), &[[0.0, 2.4, 2.4, 3.0], [2.7, 0.3, 3.6, 2.2]]).is_plainly("units and a sofa", [2.0, 1.5], 10.8, &mut wrong);
    let window = door().lines(&[[1.0, 3.03, 2.2, 3.03], [1.0, 3.07, 2.2, 3.07], [1.0, 3.0, 1.0, 3.1], [2.2, 3.0, 2.2, 3.1]]);
    window.is_plainly("a window", [2.0, 1.5], 10.8, &mut wrong);
    // A plaster line round it all, too thin to be worth a choice.
    door().rect([-0.015, -0.015, 3.615, 3.015], "s").is_plainly("plaster", [2.0, 1.5], 10.8, &mut wrong);
    none(wrong);
}

#[test]
fn a_choice_that_leaves_the_marked_edge_out_takes_the_warning_with_it() {
    let outline = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [60.0, 80.0], [60.0, 60.0], [0.0, 60.0]];
    let part = Part { outline: vec![[60.0, 60.0], [100.0, 60.0], [100.0, 80.0], [60.0, 80.0]], holes: Vec::new(), counted: true };
    let edge = [[60.0, 80.0], [60.0, 60.0]];
    let room = Room { outline, parts: vec![part], check: vec![edge], doubts: vec![Doubt::CheckEdge, Doubt::Small], ..Room::default() };
    let without = room.choose(&[false]).unwrap();
    assert!(without.check.is_empty() && without.doubts == [Doubt::Small], "{without:?}");
    let far = Room { check: vec![[[0.0, 0.0], [100.0, 0.0]]], ..room };
    assert!(far.choose(&[false]).is_some_and(|r| r.check == far.check && r.doubts == far.doubts));
}

#[test]
fn no_opening_is_closed_from_one_fitting_to_another() {
    let mut wrong = Vec::new();
    for from_corner in [0.5, 0.65, 0.8] {
        for along in [0.3, 0.5, 0.8] {
            let room = with_door([2.2, 2.4], 0.1, [1.3, 2.06]);
            if from_corner < 0.61 && along < 0.75 {
                // They would stand in one another.
                continue;
            }
            let plan = basin(wc_west(room, 2.4 - from_corner), [along - 0.05, 1.98, along + 0.51, 2.4]);
            plan.is_plainly(&format!("a WC {from_corner} from the corner and a basin at {along}"), [1.4, 1.2], 5.28, &mut wrong);
        }
    }
    none(wrong);
}

#[test]
fn the_cross_and_the_drain_of_a_shower_are_no_walls() {
    let mut wrong = Vec::new();
    for side in [0.8, 0.9, 1.2] {
        let plan = shower(swing(with_door([1.8, 2.4], 0.1, [0.1, 0.86]), 0.1, 0.76), [1.8 - side, 2.4 - side, 1.8, 2.4]);
        let below = 2.4 - side - 0.05;
        let plan = basin(plan, [1.38, below - 0.56, 1.8, below]);
        plan.is_plainly(&format!("a shower of {side} beside a basin"), [0.6, 1.2], 4.32, &mut wrong);
    }
    none(wrong);
}

#[test]
fn a_door_that_opens_over_a_fitting_is_floor_and_no_wall() {
    let mut wrong = Vec::new();
    let room = || swing(with_door([1.97, 1.58], 0.1, [0.05, 0.81]), 0.05, 0.76);
    basin(room(), [0.0, 0.1, 0.42, 0.66]).is_plainly("over a basin", [1.4, 1.2], 3.113, &mut wrong);
    wc_west(room(), 0.5).is_plainly("over a WC", [1.4, 1.2], 3.113, &mut wrong);
    basin(wc_west(room(), 0.75), [1.0, 1.16, 1.56, 1.58]).is_plainly("over a WC with a basin near", [1.4, 0.8], 3.113, &mut wrong);
    // It is the room's it opens into, and not the one's behind the wall.
    let both = room().rect([-0.1, -2.1, 2.07, -0.1], "s").rect([-0.2, -2.2, 2.17, 1.68], "s");
    basin(both, [0.0, 0.1, 0.42, 0.66]).is_plainly("the room it doesn't open into", [1.0, -1.2], 4.34, &mut wrong);
    none(wrong);
}

#[test]
fn a_door_with_lines_across_both_faces_of_its_wall_leaves_the_wall_whole() {
    let mut wrong = Vec::new();
    for from in [0.05, 0.3] {
        let to = from + 0.76;
        let room = with_door([1.5, 1.9], 0.075, [from, to]).line([from, 0.0], [to, 0.0]).line([from, -0.075], [to, -0.075]);
        // Out of the room.
        let door = room.rect([from, -0.835, from + 0.04, -0.075], "s").arc([from, -0.075], [to, -0.075], -QUARTER);
        basin(wc_west(door, 1.6), [1.08, 0.3, 1.5, 0.86]).is_plainly(&format!("a door at {from}"), [0.9, 1.1], 2.85, &mut wrong);
    }
    none(wrong);
}

#[test]
fn a_door_in_the_corner_of_a_room_closes_at_the_face_of_its_wall() {
    let mut wrong = Vec::new();
    let room = with_door([1.7, 2.1], 0.1, [0.0, 0.76]).line([0.0, -0.1], [0.76, -0.1]);
    room.clone().is_plainly("a line at the outer face", [1.0, 1.0], 3.57, &mut wrong);
    swing(room, 0.0, 0.76).is_plainly("with its door", [1.0, 1.0], 3.57, &mut wrong);
    none(wrong);
}

#[test]
fn a_rail_beside_a_door_is_no_wall_to_close_it_from() {
    let mut wrong = Vec::new();
    for off in [0.03, 0.08] {
        let room = swing(with_door([2.4, 2.2], 0.1, [1.5, 2.26]), 1.5, 0.76);
        room.rect([0.6, off, 1.4, off + 0.06], "s").is_plainly(&format!("a rail {off} off"), [0.8, 1.2], 5.28, &mut wrong);
    }
    none(wrong);
}

#[test]
fn the_floor_between_fittings_and_beside_them_is_kept() {
    // As far apart as the sides of a doorway.
    let mut wrong = Vec::new();
    let room = swing(with_door([2.0, 2.4], 0.1, [1.1, 1.86]), 1.1, 0.76);
    let plan = rects(room, &[[0.0, 1.7, 1.7, 2.4], [0.07, 1.77, 1.63, 2.33]]);
    basin(plan, [0.0, 0.4, 0.42, 0.96]).is_plainly("a basin and a bath", [1.5, 1.2], 4.8, &mut wrong);
    // A pan hung on one wall, and a basin on the other near the same corner.
    for up in [0.65, 0.8] {
        for along in [0.3, 0.45] {
            let y = 2.4 - up;
            let front = (0..=10).map(|k| QUARTER * (f64::from(k) / 5.0 - 1.0)).map(|a| [0.32 + 0.22 * a.cos(), y + 0.18 * a.sin()]);
            let pan: Vec<[f64; 2]> = std::iter::once([0.0, y - 0.18]).chain(front).chain([[0.0, y + 0.18]]).collect();
            let plan = with_door([2.2, 2.4], 0.1, [1.3, 2.06]).poly(&pan, "s");
            let plan = basin(plan, [along - 0.28, 1.98, along + 0.28, 2.4]);
            plan.is_plainly(&format!("a pan {up} from the corner, a basin at {along}"), [1.4, 1.2], 5.28, &mut wrong);
        }
    }
    // A cistern hardly off the corner, with the pan still to be drawn or with it.
    let cistern = with_door([1.08, 2.306], 0.15, [0.075, 0.685]).lines(&[[0.416, 2.306, 0.416, 2.146], [0.416, 2.146, 0.036, 2.146]]);
    cistern.clone().is_plainly("a cistern", [0.54, 1.356], 1.08 * 2.306, &mut wrong);
    rounded(cistern, [0.056, 1.736, 0.396, 2.146], 0.17, false).is_plainly("and its pan", [0.54, 1.356], 1.08 * 2.306, &mut wrong);
    // A round basin on the wall facing a pan.
    let pan = rounded(with_door([2.31, 1.12], 0.1, [1.6, 2.29]).rect([0.0, 0.0, 0.38, 0.16], "s"), [0.02, 0.16, 0.36, 0.57], 0.17, false);
    let half: Vec<[f64; 2]> = (0..=12).map(|k| QUARTER * f64::from(k) / 6.0).map(|a| [1.35 + 0.26 * a.cos(), 1.12 - 0.26 * a.sin()]).collect();
    pan.poly(&half, "s").is_plainly("a pan facing a round basin", [0.9, 0.5], 2.31 * 1.12, &mut wrong);
    none(wrong);
}

#[test]
fn sliding_panes_are_a_window_at_the_back_of_its_recess() {
    // Two panes past each other at different depths, neither as wide as the opening.
    let panes = |plan: Plan| rects(plan, &[[1.0, 4.15, 2.25, 4.2], [2.15, 4.08, 3.4, 4.13]]);
    let ring = [
        [1.0, 4.0],
        [0.0, 4.0],
        [0.0, 0.0],
        [5.0, 0.0],
        [5.0, 4.0],
        [3.4, 4.0],
        [3.4, 4.3],
        [5.3, 4.3],
        [5.3, -0.3],
        [-0.3, -0.3],
        [-0.3, 4.3],
        [1.0, 4.3],
    ];
    let plan = panes(plan50().poly(&ring, "s").raw(&pen(0.13)));
    let room = plan.find([2.5, 2.0]).unwrap();
    assert!((plan.area(&room) - 20.0).abs() < 0.05, "{:.2} {:?}", plan.area(&room), plan.real(&room.outline));
}

#[test]
fn choosing_a_part_changes_the_room_by_that_part_and_nothing_else() {
    // A bed right under a window, with a table beside it: the opening of the window is no part of either.
    let ring = [
        [1.3, 3.2],
        [0.0, 3.2],
        [0.0, 0.0],
        [3.7, 0.0],
        [3.7, 3.2],
        [2.5, 3.2],
        [2.5, 3.55],
        [4.05, 3.55],
        [4.05, -0.35],
        [-0.35, -0.35],
        [-0.35, 3.55],
        [1.3, 3.55],
    ];
    let plan = plan50().poly(&ring, "s").raw(&pen(0.13)).lines(&[[1.3, 3.41, 2.5, 3.41], [1.3, 3.45, 2.5, 3.45], [1.3, 3.55, 2.5, 3.55]]);
    let plan = rects(
        plan,
        &[[1.1, 1.2, 2.6, 3.2], [1.2, 2.7, 1.8, 3.1], [1.9, 2.7, 2.5, 3.1], [2.63, 2.75, 3.05, 3.2], [0.0, 0.0, 0.6, 1.1], [3.4, 0.3, 3.7, 0.6]],
    );
    let room = plan.find([3.2, 1.5]).unwrap();
    assert!(
        !room.parts.is_empty() && (plan.area(&room) - 11.84).abs() < 0.12,
        "{:.2} {:?}",
        plan.area(&room),
        room.parts.iter().map(|p| (p.counted, plan.real(&p.outline))).collect::<Vec<_>>()
    );
    for (i, part) in room.parts.iter().enumerate() {
        let other: Vec<bool> = room.parts.iter().enumerate().map(|(n, p)| p.counted != (n == i)).collect();
        let changed = room.choose(&other).unwrap();
        let by = (plan.area(&changed) - plan.area(&room)) * if part.counted { -1.0 } else { 1.0 };
        let own = part.area() / plan.per / plan.per;
        assert!((by - own).abs() < 0.02, "part {i} of {own:.2} changed the room by {by:.2}");
    }
}

#[test]
fn a_table_beside_a_bed_is_floor_and_a_column_on_its_own_is_wall() {
    let bed = |plan: Plan| rects(plan, &[[1.0, 1.2, 2.5, 3.2], [1.1, 2.7, 1.7, 3.1], [1.8, 2.7, 2.4, 3.1]]);
    let mut wrong = Vec::new();
    bed(walls(3.8, 3.2, 0.1)).rect([2.53, 2.75, 2.98, 3.2], "s").is_plainly("a table", [3.3, 1.0], 12.16, &mut wrong);
    walls(3.8, 3.2, 0.1).rect([2.53, 2.75, 2.98, 3.2], "s").is_plainly("a column", [3.3, 1.0], 12.16 - 0.45 * 0.45, &mut wrong);
    none(wrong);
}

/// A closed line with its corners rounded by `r`: those at the east end only when `tapered`.
fn rounded(plan: Plan, [x0, y0, x1, y1]: [f64; 4], r: f64, tapered: bool) -> Plan {
    let corners = [[x1 - r, y0 + r], [x1 - r, y1 - r], [x0 + r, y1 - r], [x0 + r, y0 + r]];
    let ring: Vec<[f64; 2]> = corners
        .iter()
        .enumerate()
        .flat_map(|(n, c)| (0..6).map(move |k| (n, *c, QUARTER * (f64::from(k) / 5.0 + n as f64 - 1.0))))
        .map(|(n, c, a)| if tapered && n > 1 { [x0, if n == 2 { y1 } else { y0 }] } else { [c[0] + r * a.cos(), c[1] + r * a.sin()] })
        .collect();
    plan.poly(&ring, "s")
}

#[test]
fn a_radiator_beside_a_corner_takes_no_strip_off_the_room() {
    let mut wrong = Vec::new();
    for off in [0.03, 0.05] {
        for w in [1.5, 1.8] {
            let room = with_door([w, 2.0], 0.1, [0.05, 0.81]);
            let plan = basin(room.rect([w - 0.8, 1.94 - off, w, 2.0 - off], "s"), [0.0, 1.58, 0.5, 2.0]);
            plan.is_plainly(&format!("{off} off, {w} wide"), [w * 0.6, 1.0], w * 2.0, &mut wrong);
        }
    }
    none(wrong);
}

#[test]
fn a_fitting_against_a_wall_that_is_open_at_its_end_is_never_a_wall_unsaid() {
    // The faces of the wall aren't joined at the doorway, so its inside runs into the open.
    let mut wrong = Vec::new();
    for [w, h] in [[1.8, 2.0], [2.2, 1.7]] {
        let inner = [[1.0, 0.0, w, 0.0], [w, 0.0, w, h], [w, h, 0.0, h], [0.0, h, 0.0, 0.0], [0.0, 0.0, 0.2, 0.0]];
        let outer = [
            [1.0, -0.1, w + 0.1, -0.1],
            [w + 0.1, -0.1, w + 0.1, h + 0.1],
            [w + 0.1, h + 0.1, -0.1, h + 0.1],
            [-0.1, h + 0.1, -0.1, -0.1],
            [-0.1, -0.1, 0.2, -0.1],
        ];
        let plan = plan50().lines(&inner).lines(&outer).raw(&pen(0.13));
        let plan = basin(basin(wc_west(plan, 0.9), [w - 0.5, h - 0.4, w, h]), [w - 0.42, 0.3, w, 0.86]);
        plan.is_or_doubted(&format!("{w} by {h}"), [w * 0.55, 0.9], w * h, &mut wrong);
    }
    none(wrong);
}

#[test]
fn a_fitting_against_a_wall_that_opens_onto_a_floor_is_never_a_wall_unsaid() {
    // The inside of the walls goes on round another room and out at a doorway, so it is as large as a room itself.
    let ring = [
        [5.574, 0.0],
        [0.0, 0.0],
        [0.0, 0.33],
        [1.268, 0.33],
        [1.268, 2.297],
        [2.224, 2.297],
        [2.224, 2.227],
        [1.338, 2.227],
        [1.338, 0.33],
        [3.1, 0.33],
    ];
    let on = [
        [3.1, 2.227],
        [3.05, 2.227],
        [3.05, 2.297],
        [3.1, 2.297],
        [3.1, 4.2],
        [1.626, 4.2],
        [1.626, 4.27],
        [5.244, 4.27],
        [5.244, 4.3],
        [5.574, 4.3],
    ];
    let plan = plan50().poly(&[&ring[..], &on[..]].concat(), "s");
    let plan = rects(plan, &[[1.338, 1.827, 1.538, 2.227], [2.531, 0.33, 3.031, 0.73]]);
    let mut wrong = Vec::new();
    plan.is_or_doubted("a cistern and a basin", [2.219, 1.28], 3.3425, &mut wrong);
    none(wrong);
}

#[test]
fn rooms_in_the_middle_of_a_floor_are_warned_about() {
    let plan = walls(12.0, 8.0, 0.3).rect([4.0, 2.5, 8.0, 5.5], "s");
    let plan = rects(plan, &[[4.1, 2.6, 5.9, 5.4], [6.1, 2.6, 7.9, 5.4], [6.2, 2.7, 7.8, 5.3]]);
    let room = plan.find([2.0, 4.0]).unwrap();
    assert!(room.doubts.contains(&Doubt::LinesInside), "{:.2} {:?}", plan.area(&room), room.doubts);
}

/// The walls of several rooms, drawn as one closed line, in the heaviest pen of the sheet.
fn rooms_in_one_line(plan: Plan, ring: &[[f64; 2]]) -> Plan {
    Plan { page: "/MediaBox [0 0 1684 1191]".into(), origin: [400.0, 450.0], ..plan }.raw("1 w").poly(ring, "s")
}

#[test]
fn the_floor_beside_a_cistern_in_a_row_of_rooms_is_kept() {
    let ring = [
        [-1.38, -1.68],
        [-1.38, 1.798],
        [4.984, 1.798],
        [4.984, -1.68],
        [0.5, -1.68],
        [0.5, -1.4],
        [4.704, -1.4],
        [4.704, 1.518],
        [3.704, 1.518],
        [3.704, -0.1],
        [3.32, -0.1],
        [3.32, 0.0],
        [3.604, 0.0],
        [3.604, 1.518],
        [2.635, 1.518],
        [2.635, 0.0],
        [2.71, 0.0],
        [2.71, -0.1],
        [2.422, -0.1],
        [2.422, 0.0],
        [2.535, 0.0],
        [2.535, 1.518],
        [1.289, 1.518],
        [1.289, 0.0],
        [1.812, 0.0],
        [1.812, -0.1],
        [1.169, -0.1],
        [1.169, 0.0],
        [1.189, 0.0],
        [1.189, 1.518],
        [0.0, 1.518],
        [0.0, 0.0],
        [0.559, 0.0],
        [0.559, -0.1],
        [-0.1, -0.1],
        [-0.1, 1.518],
        [-1.1, 1.518],
        [-1.1, -1.4],
        [-0.4, -1.4],
        [-0.4, -1.68],
    ];
    let plan = rooms_in_one_line(Plan::new(), &ring).arc([0.246, 0.12], [0.366, 0.12], -QUARTER);
    let plan = plan.lines(&[[0.366, 0.38, 0.366, 0.12], [0.366, 0.14, 0.006, 0.14]]);
    let mut wrong = Vec::new();
    plan.is_plainly("a cistern beside a doorway", [0.5945, 0.7733], 1.805, &mut wrong);
    none(wrong);
}

#[test]
fn the_rim_of_a_bath_across_a_bathroom_is_no_face_of_a_wall() {
    let ring = [
        [-0.4, -5.62],
        [-0.4, 2.645],
        [5.499, 2.645],
        [5.499, -0.13],
        [5.099, -0.13],
        [5.099, -0.1],
        [4.208, -0.1],
        [4.208, 0.0],
        [5.099, 0.0],
        [5.099, 2.245],
        [3.382, 2.245],
        [3.382, 0.0],
        [3.482, 0.0],
        [3.482, -0.1],
        [3.232, -0.1],
        [3.232, 0.0],
        [3.282, 0.0],
        [3.282, 1.509],
        [2.982, 1.509],
        [2.982, 1.759],
        [1.244, 1.759],
        [1.244, 0.0],
        [2.406, 0.0],
        [2.406, -0.1],
        [1.094, -0.1],
        [1.094, 0.0],
        [1.144, 0.0],
        [1.144, 1.881],
        [0.0, 1.881],
        [0.0, 0.0],
        [0.368, 0.0],
        [0.368, -0.1],
        [0.0, -0.1],
        [0.0, -1.15],
        [2.3, -1.15],
        [2.3, -1.25],
        [0.0, -1.25],
        [0.0, -5.22],
        [0.3, -5.22],
        [0.3, -5.62],
    ];
    let plan = rooms_in_one_line(plan50(), &ring).rect([3.382, 1.495, 5.082, 2.245], "s");
    let plan = rounded(plan, [3.442, 1.555, 5.022, 2.185], 0.225, false).circle([4.232, 1.87], 0.025);
    let mut wrong = Vec::new();
    plan.is_plainly("a bath nearly from wall to wall", [4.0205, 0.8455], 3.855, &mut wrong);
    none(wrong);
}

#[test]
fn a_strip_behind_a_radiator_beside_a_window_is_never_left_out_unsaid() {
    let ring = [
        [5.019, 2.981],
        [5.019, -0.1],
        [4.719, -0.1],
        [4.719, -0.07],
        [4.709, -0.07],
        [4.709, 0.0],
        [4.719, 0.0],
        [4.719, 2.122],
        [3.11, 2.122],
        [3.11, 0.0],
        [4.009, 0.0],
        [4.009, -0.07],
        [2.99, -0.07],
        [2.99, 0.0],
        [3.04, 0.0],
        [3.04, 2.681],
        [2.429, 2.681],
        [2.429, 2.981],
    ];
    let on = [
        [-0.3, -5.41],
        [-0.3, 2.981],
        [1.83, 2.981],
        [1.83, 2.681],
        [1.219, 2.681],
        [1.219, 0.0],
        [2.364, 0.0],
        [2.364, -0.07],
        [0.812, -0.07],
        [0.812, 0.0],
        [1.149, 0.0],
        [1.149, 1.912],
        [0.0, 1.912],
        [0.0, 0.0],
        [0.05, 0.0],
        [0.05, -0.07],
        [0.0, -0.07],
        [0.0, -0.97],
        [0.1, -0.97],
        [0.1, -1.04],
        [0.0, -1.04],
        [0.0, -2.924],
        [1.723, -2.924],
        [1.723, -4.338],
        [1.653, -4.338],
        [1.653, -2.994],
        [0.0, -2.994],
        [0.0, -5.11],
        [1.653, -5.11],
        [1.653, -5.1],
        [1.723, -5.1],
        [1.723, -5.11],
        [2.023, -5.11],
        [2.023, -5.41],
    ];
    let plan = rooms_in_one_line(plan50(), &ring).poly(&on, "s").line([1.83, 2.981], [2.429, 2.981]);
    let mut wrong = Vec::new();
    plan.rect([2.24, 2.581, 3.04, 2.641], "s").is_or_doubted("a radiator", [2.4695, 0.935], 4.882, &mut wrong);
    none(wrong);
}

#[test]
fn an_outline_along_a_circle_with_the_open_behind_it_is_doubted() {
    let ring = [
        [11.2, 7.2],
        [9.2, 7.2],
        [9.2, 5.2],
        [9.6, 5.2],
        [9.6, 5.0],
        [9.0, 5.0],
        [9.0, 7.7],
        [9.2, 7.7],
        [9.2, 7.4],
        [11.2, 7.4],
        [11.2, 8.8],
        [9.2, 8.8],
        [9.2, 8.6],
        [9.0, 8.6],
        [9.0, 9.0],
        [15.0, 9.0],
        [15.0, 8.7],
        [14.8, 8.7],
        [14.8, 8.8],
        [11.4, 8.8],
        [11.4, 7.8],
        [14.8, 7.8],
        [14.8, 7.9],
        [15.0, 7.9],
        [15.0, 6.5],
        [14.8, 6.5],
        [14.8, 7.6],
        [11.4, 7.6],
        [11.4, 5.2],
        [14.8, 5.2],
        [14.8, 5.6],
        [15.0, 5.6],
        [15.0, 5.0],
        [10.8, 5.0],
        [10.8, 5.2],
        [11.2, 5.2],
    ];
    let ring = ring.map(|[x, y]| [x - 9.0, y - 5.0]);
    let plan = rooms_in_one_line(Plan::new(), &ring);
    let plan = (0..4).fold(plan, |plan, n| {
        let (s, c) = (QUARTER * f64::from(n)).sin_cos();
        plan.arc([0.0, 3.6], [0.9 * s, 3.6 - 0.9 * c], QUARTER)
    });
    let mut wrong = Vec::new();
    plan.is_or_doubted("a lobby", [1.2, 2.9], 2.8, &mut wrong);
    none(wrong);
}
