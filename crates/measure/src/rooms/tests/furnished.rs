//! Rooms with things in them, thick and uneven walls, and small rooms: where a wrong area is easily taken for a right one.
//! What can't be told from the lines has to come with a doubt.
use super::*;

/// Line widths in millimetres on paper.
pub(super) fn pen(mm: f64) -> String {
    format!("{:.3} w", mm * 72.0 / 25.4)
}
/// At 1:50 on a large sheet.
pub(super) fn plan50() -> Plan {
    Plan { page: "/MediaBox [0 0 1684 1191]".into(), per: 56.692_913, ..Plan::new() }.raw(&pen(0.35))
}
/// A room of `w` by `h` with walls `t` thick, and a finer pen for what is put in it.
pub(super) fn walls(w: f64, h: f64, t: f64) -> Plan {
    plan50().rect([-t, -t, w + t, h + t], "s").rect([0.0, 0.0, w, h], "s").raw(&pen(0.13))
}
pub(super) fn rects(plan: Plan, all: &[[f64; 4]]) -> Plan {
    all.iter().fold(plan, |plan, r| plan.rect(*r, "s"))
}
/// Whether the outline comes with a warning.
fn doubted(room: &Room) -> bool {
    !room.doubts.is_empty()
}
impl Plan {
    /// The room at `at` measures `want`, near enough.
    fn is(&self, what: &str, at: [f64; 2], want: f64, wrong: &mut Vec<String>) {
        match self.find(at) {
            Ok(room) if (self.area(&room) - want).abs() <= 0.02 + want * 0.002 => {}
            Ok(room) => wrong.push(format!("{what} at {at:?}: {:.2}, not {want:.2} (doubts: {:?})", self.area(&room), room.doubts)),
            Err(e) => wrong.push(format!("{what} at {at:?}: refused, {e:?}, not {want:.2}")),
        }
    }
    /// The room at `at` measures `want`, or it comes with a doubt or with the parts to choose from, or it is refused.
    pub(super) fn is_or_doubted(&self, what: &str, at: [f64; 2], want: f64, wrong: &mut Vec<String>) {
        if let Ok(room) = self.find(at)
            && (self.area(&room) - want).abs() > 0.02 + want * 0.002
            && !doubted(&room)
            && !(0..room.parts.len()).any(|i| {
                let other: Vec<bool> = room.parts.iter().enumerate().map(|(n, p)| p.counted != (n == i)).collect();
                room.choose(&other).is_some_and(|room| (self.area(&room) - want).abs() <= 0.02 + want * 0.002)
            })
        {
            wrong.push(format!("{what} at {at:?}: {:.2} without a doubt, not {want:.2}", self.area(&room)));
        }
    }
}
pub(super) fn none(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// A flat of 11.4 by 7.4 m outside: a living room, a hall, two bedrooms and a bathroom, with doors and windows.
fn flat() -> Plan {
    let plan = plan50().raw(&pen(0.5)).lines(&[
        [0.0, 0.0, 1.5, 0.0],
        [3.9, 0.0, 11.4, 0.0],
        [11.4, 0.0, 11.4, 1.0],
        [11.4, 2.6, 11.4, 7.4],
        [11.4, 7.4, 6.45, 7.4],
        [5.55, 7.4, 0.0, 7.4],
        [0.0, 7.4, 0.0, 0.0],
        [0.3, 0.3, 1.5, 0.3],
        [3.9, 0.3, 5.3, 0.3],
        [5.3, 0.3, 5.3, 5.0],
        [5.3, 5.8, 5.3, 7.1],
        [5.3, 7.1, 0.3, 7.1],
        [0.3, 7.1, 0.3, 0.3],
        [1.5, 0.0, 1.5, 0.3],
        [3.9, 0.0, 3.9, 0.3],
        [11.1, 1.0, 11.4, 1.0],
        [11.1, 2.6, 11.4, 2.6],
        [5.3, 5.0, 5.4, 5.0],
        [5.3, 5.8, 5.4, 5.8],
        [5.4, 0.3, 5.4, 5.0],
        [5.4, 5.8, 5.4, 7.1],
        [5.4, 7.1, 5.55, 7.1],
        [5.55, 7.1, 5.55, 7.4],
        [6.45, 7.4, 6.45, 7.1],
        [6.45, 7.1, 6.6, 7.1],
        [6.6, 7.1, 6.6, 5.2],
        [6.6, 4.5, 6.6, 2.9],
        [6.6, 2.1, 6.6, 0.3],
        [6.6, 0.3, 5.4, 0.3],
        [6.6, 5.2, 6.7, 5.2],
        [6.6, 4.5, 6.7, 4.5],
        [6.6, 2.9, 6.7, 2.9],
        [6.6, 2.1, 6.7, 2.1],
        [6.7, 0.3, 11.1, 0.3],
        [11.1, 0.3, 11.1, 1.0],
        [11.1, 2.6, 11.1, 3.6],
        [11.1, 3.6, 6.7, 3.6],
        [6.7, 3.6, 6.7, 2.9],
        [6.7, 2.1, 6.7, 0.3],
        [6.7, 3.7, 8.6, 3.7],
        [8.6, 3.7, 8.6, 7.1],
        [8.6, 7.1, 6.7, 7.1],
        [6.7, 7.1, 6.7, 5.2],
        [6.7, 4.5, 6.7, 3.7],
        [8.7, 3.7, 11.1, 3.7],
        [11.1, 3.7, 11.1, 7.1],
        [11.1, 7.1, 8.7, 7.1],
        [8.7, 7.1, 8.7, 3.7],
    ]);
    let plan =
        [0.0, 0.1, 0.2, 0.3].iter().fold(plan.raw(&pen(0.18)), |plan, d| plan.line([1.5, *d], [3.9, *d]).line([11.1 + d, 1.0], [11.1 + d, 2.6]));
    plan.rect([5.4, 4.96, 6.2, 5.0], "s")
        .arc([5.4, 5.0], [6.2, 5.0], QUARTER)
        .line([6.7, 5.2], [7.4, 5.2])
        .arc([6.7, 5.2], [7.4, 5.2], -QUARTER)
        .rect([6.7, 2.06, 7.5, 2.1], "s")
        .arc([6.7, 2.1], [7.5, 2.1], QUARTER)
        .rect([5.55, 6.2, 5.59, 7.1], "s")
        .arc([5.55, 7.1], [5.55, 6.2], QUARTER)
}
const LIVING: f64 = 5.0 * 6.8;
const BEDROOM: f64 = 4.4 * 3.3;

/// Sofa, sideboard, worktop with a sink and a hob, table and chairs, bed, wardrobe, radiator, bath, basin and WC.
fn furnished() -> Plan {
    let plan = rects(
        flat().raw(&pen(0.13)),
        &[
            [0.35, 1.2, 1.25, 3.4],
            [2.2, 2.0, 3.0, 2.6],
            [4.9, 1.3, 5.25, 2.9],
            [1.0, 6.6, 1.6, 7.0],
            [2.2, 6.55, 2.8, 7.05],
            [2.0, 4.3, 3.6, 5.1],
            [2.1, 3.9, 2.5, 4.25],
            [2.7, 3.9, 3.1, 4.25],
            [2.1, 5.15, 2.5, 5.5],
            [2.7, 5.15, 3.1, 5.5],
            [8.6, 0.35, 10.1, 2.35],
            [8.65, 0.4, 9.3, 0.8],
            [9.4, 0.4, 10.05, 0.8],
            [6.75, 6.35, 8.55, 7.05],
            [6.85, 6.45, 8.4, 6.95],
            [8.0, 3.75, 8.4, 4.4],
            [7.0, 3.75, 7.6, 4.15],
            [1.7, 0.33, 3.7, 0.43],
        ],
    );
    plan.lines(&[
        [0.6, 1.2, 0.6, 3.4],
        [0.3, 6.5, 3.9, 6.5],
        [3.9, 6.5, 3.9, 7.1],
        [8.6, 1.7, 10.1, 1.7],
        [7.0, 3.0, 10.5, 3.0],
        [10.5, 3.0, 10.5, 3.6],
        [7.0, 3.0, 7.0, 3.6],
    ])
}

#[test]
fn a_furnished_flat_measures_the_same_as_an_empty_one() {
    let mut wrong = Vec::new();
    for (name, plan) in [("empty", flat()), ("furnished", furnished())] {
        plan.is(&format!("{name} living room"), [2.5, 3.5], LIVING, &mut wrong);
        plan.is(&format!("{name} hall"), [6.0, 3.5], 1.2 * 6.8, &mut wrong);
        plan.is(&format!("{name} bedroom"), [9.0, 2.8], BEDROOM, &mut wrong);
        plan.is(&format!("{name} bathroom"), [7.8, 6.0], 1.9 * 3.4, &mut wrong);
        plan.is(&format!("{name} second bedroom"), [10.0, 6.0], 2.4 * 3.4, &mut wrong);
    }
    none(wrong);
}

#[test]
fn free_standing_furniture_is_not_a_wall() {
    let mut wrong = Vec::new();
    // Rows of desks that end about a door's width from the walls and from each other.
    let mut desks = walls(12.0, 8.0, 0.3);
    let mut benches = walls(12.0, 8.0, 0.3);
    for y in [2.0, 5.0] {
        for i in 0..6 {
            let x = 1.0 + 1.7 * f64::from(i);
            desks = desks.rect([x, y, x + 1.4, y + 0.7], "s");
        }
        for i in 0..7 {
            let x = 0.8 + 1.4 * f64::from(i);
            benches = benches.rect([x, y, x + 1.4, y + 0.8], "s");
        }
    }
    for at in [[6.0, 1.0], [6.0, 4.0], [6.0, 7.0]] {
        desks.is("rows of desks", at, 96.0, &mut wrong);
        benches.is("benches", at, 96.0, &mut wrong);
    }
    let desk = walls(3.2, 5.0, 0.3).rect([0.9, 2.2, 2.3, 2.8], "s");
    desk.is("one desk", [1.6, 1.0], 16.0, &mut wrong);
    desk.is("one desk", [1.6, 4.0], 16.0, &mut wrong);
    walls(4.0, 6.0, 0.3).rect([1.0, 2.5, 3.0, 3.1], "s").is("kitchen island", [2.0, 1.0], 24.0, &mut wrong);
    let racks = rects(walls(10.0, 8.0, 0.3), &[1.5, 3.0, 4.5, 6.0].map(|y| [1.0, y, 9.0, y + 0.4]));
    racks.is("racking", [0.5, 0.5], 80.0, &mut wrong);
    racks.is("racking, in an aisle", [5.0, 2.4], 80.0, &mut wrong);
    walls(6.0, 4.0, 0.3).rect([0.5, 0.5, 5.5, 3.5], "s").is("a rug", [3.0, 2.0], 24.0, &mut wrong);
    // Thin enough for a wall, and its end within a door's width of one: nothing is lost between them.
    walls(4.0, 6.0, 0.3).rect([1.0, 3.0, 2.0, 3.15], "s").is("a screen", [2.0, 1.0], 24.0, &mut wrong);
    let near = walls(3.0, 6.0, 0.3).rect([0.02, 3.0, 1.9, 3.6], "s");
    near.is("a desk all but touching the wall", [1.5, 1.0], 18.0, &mut wrong);
    none(wrong);
}

#[test]
fn furniture_against_a_wall_is_counted_in_and_shown() {
    let mut wrong = Vec::new();
    let mut check = |what: &str, plan: Plan, at: [f64; 2], want: f64| {
        plan.is(what, at, want, &mut wrong);
        if !plan.find(at).is_ok_and(|room| room.parts.iter().any(|p| p.counted)) {
            wrong.push(format!("{what}: not shown"));
        }
    };
    check("a desk end on to a wall", walls(5.0, 6.0, 0.3).rect([1.5, 0.0, 2.1, 1.5], "s"), [4.0, 4.0], 30.0);
    let across = walls(3.0, 6.0, 0.3).rect([0.0, 3.0, 1.9, 3.6], "s");
    check("a desk across the room", across.clone(), [1.5, 1.0], 18.0);
    check("a desk across the room, from behind", across, [1.5, 5.0], 18.0);
    check("a worktop with its edge", walls(4.0, 3.0, 0.1).lines(&[[0.6, 0.0, 0.6, 3.0], [0.58, 0.0, 0.58, 3.0]]), [2.5, 1.5], 12.0);
    check("a wardrobe with its doors", walls(4.0, 3.0, 0.1).rect([0.0, 0.0, 0.6, 3.0], "s").line([0.55, 0.0], [0.55, 3.0]), [2.5, 1.5], 12.0);
    check("sliding doors", walls(4.0, 3.0, 0.3).lines(&[[0.0, 2.4, 4.0, 2.4], [0.0, 2.38, 4.0, 2.38]]), [2.0, 1.0], 12.0);
    let sink = flat().raw(&pen(0.13)).lines(&[[0.3, 6.5, 3.9, 6.5], [3.9, 6.5, 3.9, 7.1]]);
    check("a worktop with a sink and a hob", rects(sink, &[[1.0, 6.6, 1.6, 7.0], [2.2, 6.55, 2.8, 7.05]]), [2.5, 3.5], LIVING);
    none(wrong);
}

#[test]
fn double_lines_that_may_or_may_not_be_walls_are_doubted() {
    let mut wrong = Vec::new();
    walls(4.0, 3.0, 0.3).lines(&[[0.0, 1.0, 4.0, 1.0], [0.0, 1.05, 4.0, 1.05]]).is_or_doubted("pipes", [2.0, 2.0], 12.0, &mut wrong);
    walls(6.0, 4.0, 0.3).rect([0.1, 0.1, 5.9, 3.9], "s").is_or_doubted("a skirting", [3.0, 2.0], 24.0, &mut wrong);
    walls(6.0, 4.0, 0.3).rect([0.02, 0.02, 5.98, 3.98], "s").is_or_doubted("a thin skirting", [3.0, 2.0], 24.0, &mut wrong);
    walls(8.0, 4.0, 0.3).line([4.0, 0.0], [4.0, 4.0]).is_or_doubted("a partition of one line", [1.0, 1.0], 16.0, &mut wrong);
    // A double door is not closed, so the thickness of the wall is counted in.
    let ring = [
        [0.0, 2.9],
        [0.0, 4.0],
        [6.0, 4.0],
        [6.0, 0.0],
        [0.0, 0.0],
        [0.0, 1.1],
        [-0.3, 1.1],
        [-0.3, -0.3],
        [6.3, -0.3],
        [6.3, 4.3],
        [-0.3, 4.3],
        [-0.3, 2.9],
    ];
    plan50().poly(&ring, "s").line([-0.3, 1.1], [-0.3, 2.9]).is_or_doubted("a double door", [3.0, 2.0], 24.0, &mut wrong);
    // An opening a little wider than is closed joins two rooms.
    let ring = [
        [4.0, 2.7],
        [4.0, 4.0],
        [0.0, 4.0],
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.3],
        [4.1, 1.3],
        [4.1, 0.0],
        [8.1, 0.0],
        [8.1, 4.0],
        [4.1, 4.0],
        [4.1, 2.7],
    ];
    plan50().rect([-0.3, -0.3, 8.4, 4.3], "s").poly(&ring, "s").is_or_doubted("a wide opening", [2.0, 2.0], 16.0, &mut wrong);
    none(wrong);
}

#[test]
fn a_chimney_breast_is_followed_round() {
    let mut wrong = Vec::new();
    for (deep, thick) in [(0.35, 0.3), (0.4, 0.3), (0.45, 0.3), (0.6, 0.1), (0.7, 0.225), (0.3, 0.45)] {
        let ring = [[0.0, 0.0], [5.0, 0.0], [5.0, 4.0], [3.2, 4.0], [3.2, 4.0 - deep], [1.8, 4.0 - deep], [1.8, 4.0], [0.0, 4.0]];
        let plan = plan50().rect([-thick, -thick, 5.0 + thick, 4.0 + thick], "s").poly(&ring, "s");
        plan.is(&format!("{deep} deep in a wall of {thick}"), [2.0, 2.0], 20.0 - 1.4 * deep, &mut wrong);
    }
    none(wrong);
}

#[test]
fn a_wall_too_thick_to_pair_is_not_passed_through() {
    let mut wrong = Vec::new();
    let thick = plan50().rect([-0.3, -0.3, 10.4, 4.3], "s").rect([0.0, 0.0, 5.0, 4.0], "s").rect([5.8, 0.0, 10.1, 4.0], "s");
    thick.is("left of a wall of 0.8", [2.0, 2.0], 20.0, &mut wrong);
    thick.is("right of it", [8.0, 2.0], 17.2, &mut wrong);
    let riser = plan50().rect([-0.3, -0.3, 10.4, 4.3], "s").rect([0.0, 0.0, 4.0, 4.0], "s").rect([5.5, 0.0, 10.1, 4.0], "s");
    riser.is("beside a riser of 1.5", [2.0, 2.0], 16.0, &mut wrong);
    riser.is("the other side", [8.0, 2.0], 18.4, &mut wrong);
    let one = plan50().rect([-0.8, -0.1, 5.1, 4.1], "s");
    one.clone().rect([0.0, 0.0, 5.0, 4.0], "s").is("one wall of 0.8", [2.0, 2.0], 20.0, &mut wrong);
    let door = one
        .poly(&[[0.0, 1.0], [0.0, 0.0], [5.0, 0.0], [5.0, 4.0], [0.0, 4.0], [0.0, 1.9]], "S")
        .lines(&[[0.0, 1.0, -0.8, 1.0], [0.0, 1.9, -0.8, 1.9]]);
    door.is_or_doubted("a door in a wall of 0.8", [2.0, 2.0], 20.0, &mut wrong);
    none(wrong);
}

#[test]
fn a_click_in_a_small_room_gives_its_inside() {
    let mut wrong = Vec::new();
    for (w, h) in [(1.6, 1.5), (2.2, 2.0), (2.4, 2.2), (2.5, 2.5)] {
        let pod = rects(walls(12.0, 8.0, 0.3), &[[5.0, 3.0, 5.0 + w, 3.0 + h], [5.1, 3.1, 4.9 + w, 2.9 + h]]);
        pod.is("a closed pod", [5.0 + w / 2.0, 3.0 + h / 2.0], (w - 0.2) * (h - 0.2), &mut wrong);
    }
    let pod = walls(12.0, 8.0, 0.3)
        .poly(
            &[
                [5.6, 3.0],
                [5.0, 3.0],
                [5.0, 5.0],
                [7.2, 5.0],
                [7.2, 3.0],
                [6.4, 3.0],
                [6.4, 3.1],
                [7.1, 3.1],
                [7.1, 4.9],
                [5.1, 4.9],
                [5.1, 3.1],
                [5.6, 3.1],
            ],
            "s",
        )
        .rect([5.56, 3.1, 5.6, 3.9], "s")
        .arc([5.6, 3.1], [5.6, 3.9], -QUARTER);
    pod.is("a WC with a door", [5.3, 4.6], 2.0 * 1.8, &mut wrong);
    pod.is("the office round it", [1.0, 1.0], 96.0, &mut wrong);
    walls(1.0, 0.9, 0.3).is("a cupboard", [0.5, 0.45], 0.9, &mut wrong);
    walls(0.6, 0.6, 0.3).is("a riser", [0.3, 0.3], 0.36, &mut wrong);
    none(wrong);
}

#[test]
fn a_click_on_a_column_never_measures_the_column() {
    let mut wrong = Vec::new();
    for (x, y) in [(2.8, 2.4), (3.7, 3.7), (5.0, 3.0)] {
        for paint in ["s", "B"] {
            for off in [[0.2, 0.2], [0.1, 0.25], [0.3, 0.07]] {
                let plan = walls(12.0, 8.0, 0.3).rect([x, y, x + 0.4, y + 0.4], paint);
                match plan.find([x + off[0], y + off[1]]) {
                    Ok(room) if (plan.area(&room) - 96.0).abs() > 0.05 => wrong.push(format!("{x},{y} {paint}: {:.2}", plan.area(&room))),
                    _ => {}
                }
            }
        }
    }
    none(wrong);
}

#[test]
fn a_plain_room_is_found_at_every_angle() {
    let mut wrong = Vec::new();
    for i in 0..60 {
        let (s, c) = (f64::from(i) * 0.0263).sin_cos();
        let turned = |p: [f64; 2]| [4.0 + p[0] * c - p[1] * s, p[0] * s + p[1] * c];
        let ring = |t: f64| [[-t, -t], [6.2 + t, -t], [6.2 + t, 4.1 + t], [-t, 4.1 + t]].map(turned);
        let plan = Plan::new().poly(&ring(0.0), "s").poly(&ring(0.3), "s");
        plan.is(&format!("{i}"), turned([3.0, 2.0]), 6.2 * 4.1, &mut wrong);
    }
    none(wrong);
}

#[test]
fn lines_clipped_away_are_not_walls() {
    let [x, y] = plan50().at([0.0, 0.0]);
    let clip = format!("q {} {} 500 10 re W n", x - 50.0, y - 50.0);
    let hidden = |plan: Plan| plan.lines(&[[3.0, 0.0, 3.0, 4.0], [3.1, 0.0, 3.1, 4.0]]);
    let mut wrong = Vec::new();
    hidden(walls(6.0, 4.0, 0.3).raw(&clip)).raw("Q").is("a wall outside the clip", [1.0, 2.0], 24.0, &mut wrong);
    // The clip ends with the state it was set in.
    hidden(walls(6.0, 4.0, 0.3).raw(&clip).raw("Q")).is_or_doubted("a wall after it", [1.0, 2.0], 12.0, &mut wrong);
    let seen = hidden(walls(6.0, 4.0, 0.3).raw(&clip).raw("Q")).find([1.0, 2.0]).unwrap();
    assert!((hidden(walls(6.0, 4.0, 0.3)).area(&seen) - 12.0).abs() < 0.02);
    none(wrong);
}

#[test]
fn dashed_lines_are_never_walls() {
    let two = [[3.0, 0.0, 3.0, 4.0], [3.1, 0.0, 3.1, 4.0]];
    let plan = walls(6.0, 4.0, 0.3).raw("[6 3] 0 d").lines(&two).raw("[] 0 d");
    assert!((plan.area(&plan.find([1.0, 2.0]).unwrap()) - 24.0).abs() < 0.02);
    assert!(!doubted(&plan.find([1.0, 2.0]).unwrap()), "dashes say what they are");
    // The dash pattern a form is drawn with holds in the form too, and one set in it ends with it.
    for (before, inside, want) in [("[6 3] 0 d", "", 24.0), ("", "", 12.0), ("", "[6 3] 0 d", 24.0)] {
        let form = Plan { content: format!("{inside}\n"), ..plan50() }.lines(&two).content;
        let content = format!("{}\n{before}\n/F Do\n", walls(6.0, 4.0, 0.3).content);
        let doc = with_form(&content, &form);
        let geometry = snap::geometry(&doc, 0).unwrap();
        let plan = plan50();
        let (room, _) = find_on_page(&doc, 0, &geometry, plan.at([1.0, 2.0]), Options::default()).unwrap();
        assert!((plan.area(&room) - want).abs() < 0.02, "{before:?} {inside:?}: {}", plan.area(&room));
    }
}
/// A page at 1:50 that draws `form` as a form of its own.
fn with_form(content: &str, form: &str) -> Document {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1684 1191] /Contents 4 0 R /Resources << /XObject << /F 5 0 R >> >> >>")
        .stream("", content)
        .stream("/Type /XObject /Subtype /Form /BBox [0 0 1684 1191]", form);
    let mut doc = Document::open(Arc::new(pdf.build())).unwrap();
    crate::set_scale(&mut doc, 0, [0.0, 0.0, 1684.0, 1191.0], "Plan", &Scale::new(1.0 / 56.692_913, "m", 2).unwrap()).unwrap();
    doc
}

#[test]
fn a_page_with_another_scale_up_than_across_measures_true() {
    // Drawn half as high as it is: a door of 0.9 m in the end wall, and one of 1.5 m that is only 0.75 m on paper.
    let content = |door: f64| {
        let ring = [
            [4.0, 1.0 + door],
            [4.0, 4.0],
            [0.0, 4.0],
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [4.1, 1.0],
            [4.1, 0.0],
            [8.0, 0.0],
            [8.0, 4.0],
            [4.1, 4.0],
            [4.1, 1.0 + door],
        ];
        let half = |p: [f64; 2]| [p[0], p[1] * 0.5];
        plan50().poly(&[[-0.3, -0.3], [8.3, -0.3], [8.3, 4.3], [-0.3, 4.3]].map(half), "s").poly(&ring.map(half), "s")
    };
    let room = |door: f64| {
        let plan = content(door);
        let mut doc = plan.doc();
        let scale = Scale { y: 2.0 / plan.per, ..Scale::new(1.0 / plan.per, "m", 2).unwrap() };
        crate::set_scale(&mut doc, 0, [0.0, 0.0, 1684.0, 1191.0], "Plan", &scale).unwrap();
        let geometry = snap::geometry(&doc, 0).unwrap();
        let (room, scale) = find_on_page(&doc, 0, &geometry, plan.at([2.0, 1.0]), Options::default()).unwrap();
        crate::reading(crate::Kind::Area, &room.outline, &scale).unwrap().value
    };
    assert!((room(0.9) - 16.0).abs() < 0.02, "{}", room(0.9));
    assert!(room(1.5) > 30.0, "1.5 m is more than is closed: {}", room(1.5));
}
