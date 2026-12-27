//! Rooms of plans drawn as drawing programs export them, against the areas they are known to have.
use super::*;
use crate::snap;
use pdfcraft_testkit::Pdf;
use std::fmt::Write as _;
use std::sync::Arc;

mod furnished;
mod parts;
mod wet;

/// A page's content in metres from a corner of the building, at 1:100.
#[derive(Clone)]
struct Plan {
    content: String,
    page: String,
    origin: [f64; 2],
    per: f64,
}
impl Plan {
    fn new() -> Self {
        Self { content: "0.5 w\n".into(), page: "/MediaBox [0 0 842 595]".into(), origin: [150.0, 150.0], per: 28.346_456_7 }
    }
    fn at(&self, p: [f64; 2]) -> [f64; 2] {
        [self.origin[0] + p[0] * self.per, self.origin[1] + p[1] * self.per]
    }
    fn raw(mut self, s: &str) -> Self {
        self.content.push_str(s);
        self.content.push('\n');
        self
    }
    fn poly(mut self, points: &[[f64; 2]], end: &str) -> Self {
        for (i, p) in points.iter().enumerate() {
            let [x, y] = self.at(*p);
            writeln!(self.content, "{x:.3} {y:.3} {}", if i == 0 { "m" } else { "l" }).unwrap();
        }
        self.content.push_str(end);
        self.content.push('\n');
        self
    }
    fn line(self, a: [f64; 2], b: [f64; 2]) -> Self {
        self.poly(&[a, b], "S")
    }
    fn lines(self, all: &[[f64; 4]]) -> Self {
        all.iter().fold(self, |plan, l| plan.line([l[0], l[1]], [l[2], l[3]]))
    }
    fn rect(self, [x0, y0, x1, y1]: [f64; 4], end: &str) -> Self {
        self.poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], end)
    }
    /// A quarter turn or less from `from` round `centre`.
    fn arc(mut self, centre: [f64; 2], from: [f64; 2], by: f64) -> Self {
        let (vx, vy) = (from[0] - centre[0], from[1] - centre[1]);
        let k = 4.0 / 3.0 * (by / 4.0).tan();
        let (s, c) = by.sin_cos();
        let to = [vx * c - vy * s, vx * s + vy * c];
        let points = [
            [centre[0] + vx - k * vy, centre[1] + vy + k * vx],
            [centre[0] + to[0] + k * to[1], centre[1] + to[1] - k * to[0]],
            [centre[0] + to[0], centre[1] + to[1]],
        ];
        let [x, y] = self.at(from);
        write!(self.content, "{x:.3} {y:.3} m").unwrap();
        for p in points {
            let [x, y] = self.at(p);
            write!(self.content, " {x:.3} {y:.3}").unwrap();
        }
        self.content.push_str(" c S\n");
        self
    }
    fn circle(self, centre: [f64; 2], r: f64) -> Self {
        let quarter = std::f64::consts::FRAC_PI_2;
        (0..4).fold(self, |plan, i| {
            let (s, c) = (quarter * f64::from(i)).sin_cos();
            plan.arc(centre, [centre[0] + r * c, centre[1] + r * s], quarter)
        })
    }
    fn doc(&self) -> Document {
        let pdf = Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj(format!("<< /Type /Page /Parent 2 0 R {} /Contents 4 0 R /Resources << >> >>", self.page))
            .stream("", &self.content);
        let mut doc = Document::open(Arc::new(pdf.build())).unwrap();
        crate::set_scale(&mut doc, 0, [-5000.0, -5000.0, 5000.0, 5000.0], "Plan", &Scale::new(1.0 / self.per, "m", 2).unwrap()).unwrap();
        doc
    }
    fn find_with(&self, at: [f64; 2], options: Options) -> Result<Room, NoRoom> {
        let doc = self.doc();
        let geometry = snap::geometry(&doc, 0).unwrap();
        let (room, scale) = find_on_page(&doc, 0, &geometry, self.at(at), options)?;
        assert!((metres(&scale) - 1.0).abs() < 1e-12);
        Ok(room)
    }
    fn find(&self, at: [f64; 2]) -> Result<Room, NoRoom> {
        self.find_with(at, Options::default())
    }
    fn area(&self, room: &Room) -> f64 {
        outline::area(&room.outline).abs() / self.per / self.per
    }
    /// The room at `at` measures `want` square metres, within `off` of them.
    fn measures(&self, at: [f64; 2], want: f64, off: f64) -> Room {
        let room = self.find(at).unwrap_or_else(|e| panic!("{at:?}: {e}"));
        on_lines(&snap::geometry(&self.doc(), 0).unwrap(), &room);
        let got = self.area(&room);
        assert!((got - want).abs() <= off, "{at:?} measured {got}, not {want}: {:?}", self.real(&room.outline));
        room
    }
    fn real(&self, ring: &[Point]) -> Vec<Point> {
        ring.iter().map(|p| [(p[0] - self.origin[0]) / self.per, (p[1] - self.origin[1]) / self.per]).collect()
    }
}

/// Every corner is on a drawn line, or was at most the smallest joint away from one.
fn on_lines(geometry: &snap::Geometry, room: &Room) {
    for p in &room.outline {
        let near = geometry.segments().map(|s| distance(*p, foot(*p, s).1)).fold(f64::MAX, f64::min);
        assert!(near < 0.05, "{p:?} is {near} off the drawing's lines");
    }
}

/// The outside of the walls of [`house`], and its two rooms with a door between and one to the outside.
const WALLS: [[f64; 2]; 20] = [
    [0.0, 4.0],
    [0.0, 0.0],
    [10.0, 0.0],
    [10.0, 6.0],
    [0.0, 6.0],
    [0.0, 4.9],
    [0.3, 4.9],
    [0.3, 5.7],
    [5.0, 5.7],
    [5.0, 2.9],
    [5.1, 2.9],
    [5.1, 5.7],
    [9.7, 5.7],
    [9.7, 0.3],
    [5.1, 0.3],
    [5.1, 2.0],
    [5.0, 2.0],
    [5.0, 0.3],
    [0.3, 0.3],
    [0.3, 4.0],
];
const LEFT: f64 = 4.7 * 5.4;
const RIGHT: f64 = 4.6 * 5.4;
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

fn doors(plan: Plan) -> Plan {
    // One leaf drawn as a line, one as a thin rectangle.
    plan.line([5.1, 2.0], [6.0, 2.0]).arc([5.1, 2.0], [6.0, 2.0], QUARTER).rect([0.3, 3.96, 1.2, 4.0], "s").arc([0.3, 4.0], [1.2, 4.0], QUARTER)
}
fn house() -> Plan {
    doors(Plan::new().poly(&WALLS, "s"))
}

#[test]
fn a_room_follows_the_inside_of_its_walls_and_closes_its_doors() {
    let plan = house();
    let left = plan.measures([2.5, 2.0], LEFT, 0.01);
    assert_eq!(left.outline.len(), 4, "{:?}", plan.real(&left.outline));
    assert_eq!(left.openings.len(), 2);
    let right = plan.measures([8.0, 3.0], RIGHT, 0.01);
    assert_eq!((right.outline.len(), right.openings.len()), (4, 1));
    assert!(right.doubts.is_empty(), "{:?}", right.doubts);
    // Inside the swing of a door is still the room.
    plan.measures([5.5, 2.3], RIGHT, 0.01);
}

#[test]
fn an_opening_wider_than_asked_is_not_closed() {
    let plan = house();
    let narrow = Options { gap: 0.8, ..Options::default() };
    assert_eq!(plan.find_with([8.0, 3.0], narrow), Err(NoRoom::Open));
    let wide = Options { gap: 0.95, ..Options::default() };
    assert!((plan.area(&plan.find_with([8.0, 3.0], wide).unwrap()) - RIGHT).abs() < 0.01);
}

/// The sides of a polygon one by one, `a` to `b`.
fn sides(points: &[[f64; 2]]) -> Vec<[f64; 4]> {
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| [a[0], a[1], b[0], b[1]]).collect()
}

#[test]
fn lines_in_pieces_and_corners_that_miss_by_a_little_make_the_same_room() {
    let mut plan = Plan::new();
    for (i, [x0, y0, x1, y1]) in sides(&WALLS).into_iter().enumerate() {
        let long = (x1 - x0).hypot(y1 - y0);
        let (dx, dy) = ((x1 - x0) / long, (y1 - y0) / long);
        // Short of one corner, or past it.
        let miss = [0.02, -0.02, 0.0][i % 3];
        let n = (long / 0.17).ceil();
        let on = |t: f64| [x0 + dx * (miss + (long - miss) * t), y0 + dy * (miss + (long - miss) * t)];
        for k in 0..n as i32 {
            let (a, b) = (on(f64::from(k) / n), on(f64::from(k + 1) / n));
            plan = if k % 2 == 0 { plan.line(a, b) } else { plan.line(b, a) };
        }
    }
    let plan = doors(plan);
    let left = plan.measures([2.5, 2.0], LEFT, 0.05);
    assert_eq!(left.outline.len(), 4, "{:?}", plan.real(&left.outline));
    plan.measures([8.0, 3.0], RIGHT, 0.05);
}

#[test]
fn walls_left_open_at_a_door_still_end_there() {
    // The jambs aren't drawn: each face just stops.
    let jambs = [5, 9, 15, 19];
    let open: Vec<[f64; 4]> = sides(&WALLS).into_iter().enumerate().filter(|(i, _)| !jambs.contains(i)).map(|(_, s)| s).collect();
    let plan = doors(Plan::new().lines(&open));
    plan.measures([2.5, 2.0], LEFT, 0.01);
    plan.measures([8.0, 3.0], RIGHT, 0.01);
}

#[test]
fn a_door_beside_a_cross_wall_closes_onto_it() {
    // A corridor 1.5 m wide with a room above it, whose door is hard against the end wall.
    let plan = Plan::new()
        .rect([0.0, 0.0, 6.0, 5.0], "s")
        .poly(&[[5.8, 1.7], [5.8, 0.2], [0.2, 0.2], [0.2, 1.7]], "S")
        .poly(&[[0.2, 1.7], [4.9, 1.7], [4.9, 1.8], [0.2, 1.8], [0.2, 4.8], [5.8, 4.8], [5.8, 1.7]], "S");
    plan.measures([3.0, 1.0], 5.6 * 1.5, 0.01);
    plan.measures([3.0, 3.0], 5.6 * 3.0, 0.01);
}

#[test]
fn grid_and_dimension_lines_across_a_room_are_not_walls() {
    // A dashed grid line, a solid one, and a dimension from wall to wall with ticks and figures.
    let plan = house()
        .raw("[12 3 2 3] 0 d")
        .line([2.0, -1.0], [2.0, 7.0])
        .raw("[] 0 d")
        .line([-1.0, 3.3], [11.0, 3.3])
        .line([0.3, 1.5], [5.0, 1.5])
        .lines(&[[0.25, 1.45, 0.35, 1.55], [4.95, 1.45, 5.05, 1.55]]);
    let plan = (0..4).fold(plan, |plan, i| {
        let x = 2.4 + 0.16 * f64::from(i);
        plan.rect([x, 1.55, x + 0.1, 1.75], "s")
    });
    let room = plan.measures([1.0, 1.0], LEFT, 0.02);
    assert!(room.doubts.contains(&Doubt::LinesInside), "it says that lines were ignored");
    assert!(room.shapes.is_empty(), "figures aren't columns: {:?}", room.shapes);
    plan.measures([3.0, 2.2], LEFT, 0.02);
    plan.measures([8.0, 4.0], RIGHT, 0.02);
    // Told that single lines are walls, it stops at them.
    let single = plan.find_with([1.0, 1.0], Options { single_lines: true, ..Options::default() }).unwrap();
    assert!(plan.area(&single) < LEFT * 0.5 && single.doubts.contains(&Doubt::SingleLines));
}

#[test]
fn columns_are_offered_as_cut_outs_or_followed_where_they_touch_a_wall() {
    let plan = Plan::new()
        .rect([0.0, 0.0, 12.0, 8.0], "s")
        .rect([0.3, 0.3, 11.7, 7.7], "s")
        .rect([4.0, 4.0, 4.4, 4.4], "s")
        .rect([4.0, 0.3, 4.4, 0.6], "s")
        .circle([8.0, 4.0], 0.25)
        .poly(&[[8.0, 1.0], [8.3, 1.0], [8.3, 1.3], [8.0, 1.3]], "f");
    let room = plan.measures([2.0, 2.0], 11.4 * 7.4 - 0.12, 0.01);
    assert_eq!(room.outline.len(), 8);
    let mut sizes: Vec<f64> = room.shapes.iter().map(|s| outline::area(s).abs() / plan.per / plan.per).collect();
    sizes.sort_by(f64::total_cmp);
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    for (got, want) in sizes.iter().zip([0.09, 0.16, 0.25 * 0.25 * std::f64::consts::PI]) {
        assert!((got - want).abs() < 0.2 * want, "{sizes:?}");
    }
    // Clicked on a column, the room is still what is round it.
    plan.measures([4.2, 4.2], 11.4 * 7.4 - 0.12, 0.01);
}

#[test]
fn a_column_close_to_a_wall_leaves_the_room_whole() {
    let plan = Plan::new().rect([0.0, 0.0, 9.0, 3.0], "s").rect([0.3, 0.3, 8.7, 2.7], "s").rect([4.0, 1.0, 4.4, 1.4], "s");
    let room = plan.measures([1.0, 1.0], 8.4 * 2.4, 0.01);
    assert_eq!(room.shapes.len(), 1);
    assert!(room.openings.is_empty());
}

#[test]
fn l_shaped_rooms_and_corridors_keep_their_corners() {
    // A corridor 1.1 m wide round a corner, narrower than the widest opening.
    let outer = [[0.0, 0.0], [8.0, 0.0], [8.0, 6.0], [6.5, 6.0], [6.5, 1.5], [0.0, 1.5]];
    let inner = [[0.2, 0.2], [7.8, 0.2], [7.8, 5.8], [6.7, 5.8], [6.7, 1.3], [0.2, 1.3]];
    let plan = Plan::new().poly(&outer, "s").poly(&inner, "s");
    let room = plan.measures([1.0, 0.7], 7.6 * 1.1 + 1.1 * 4.5, 0.01);
    assert_eq!(room.outline.len(), 6);
    assert!(room.openings.is_empty());
}

#[test]
fn a_curved_wall_is_followed() {
    // A half round end, both faces.
    let half = std::f64::consts::PI / 2.0;
    let plan = Plan::new()
        .poly(&[[5.0, 6.0], [0.0, 6.0], [0.0, 0.0], [5.0, 0.0]], "S")
        .poly(&[[5.0, 5.7], [0.3, 5.7], [0.3, 0.3], [5.0, 0.3]], "S")
        .arc([5.0, 3.0], [5.0, 0.0], half)
        .arc([5.0, 3.0], [8.0, 3.0], half)
        .arc([5.0, 3.0], [5.0, 0.3], half)
        .arc([5.0, 3.0], [7.7, 3.0], half);
    let want = 4.7 * 5.4 + std::f64::consts::PI * 2.7 * 2.7 / 2.0;
    let room = plan.measures([3.0, 3.0], want, want * 0.003);
    assert!(room.outline.len() > 8 && !room.doubts.contains(&Doubt::SingleLines));
}

#[test]
fn windows_leave_the_room_at_the_face_of_the_wall() {
    let wall = |plan: Plan, inner: &[[f64; 4]]| {
        // A wall along the bottom with an opening from 2 to 3.8 m.
        plan.poly(
            &[
                [2.0, 0.0],
                [0.0, 0.0],
                [0.0, 4.0],
                [6.0, 4.0],
                [6.0, 0.0],
                [3.8, 0.0],
                [3.8, 0.3],
                [5.7, 0.3],
                [5.7, 3.7],
                [0.3, 3.7],
                [0.3, 0.3],
                [2.0, 0.3],
            ],
            "s",
        )
        .lines(inner)
    };
    let flush = [[2.0, 0.0, 3.8, 0.0], [2.0, 0.12, 3.8, 0.12], [2.0, 0.18, 3.8, 0.18], [2.0, 0.3, 3.8, 0.3]];
    wall(Plan::new(), &flush).measures([3.0, 2.0], 5.4 * 3.4, 0.01);
    // Set back in the wall, with nothing drawn along the inside face.
    let room = wall(Plan::new(), &flush[..3]).measures([3.0, 2.0], 5.4 * 3.4, 0.01);
    assert_eq!(room.outline.len(), 4);
    // An alcove is part of the room.
    let alcove = Plan::new()
        .rect([0.0, 0.0, 6.0, 4.0], "s")
        .poly(&[[0.3, 0.3], [2.0, 0.3], [2.0, 0.15], [3.8, 0.15], [3.8, 0.3], [5.7, 0.3], [5.7, 3.7], [0.3, 3.7]], "s");
    alcove.measures([3.0, 2.0], 5.4 * 3.4 + 1.8 * 0.15, 0.01);
}

#[test]
fn hatching_tiles_and_treads_are_not_walls() {
    let mut plan = house();
    // Tiles over the whole of the left room, and hatching in its bottom wall.
    for i in 1..16 {
        let x = 0.3 + 0.3 * f64::from(i);
        plan = plan.line([x, 0.3], [x, 5.7]);
    }
    for i in 1..18 {
        let y = 0.3 + 0.3 * f64::from(i);
        plan = plan.line([0.3, y], [5.0, y]);
    }
    for i in 0..60 {
        let x = 0.3 + 0.15 * f64::from(i);
        plan = plan.line([x, 0.0], [x + 0.3, 0.3]);
    }
    // A flight of stairs in the right one.
    for i in 0..12 {
        let x = 6.0 + 0.25 * f64::from(i);
        plan = plan.line([x, 4.7], [x, 5.7]);
    }
    let room = plan.measures([2.45, 2.0], LEFT, 0.02);
    assert_eq!(room.outline.len(), 4, "{:?}", plan.real(&room.outline));
    plan.measures([7.1, 5.0], RIGHT, 0.02);
    plan.measures([8.0, 2.0], RIGHT, 0.02);
}

#[test]
fn a_plan_of_single_lines_has_rooms_too() {
    let plan = Plan::new().lines(&[
        [0.0, 0.0, 9.0, 0.0],
        [9.0, 0.0, 9.0, 5.0],
        [9.0, 5.0, 0.0, 5.0],
        [0.0, 5.0, 0.0, 0.0],
        [4.0, 0.0, 4.0, 2.0],
        [4.0, 2.9, 4.0, 5.0],
    ]);
    let room = plan.measures([1.0, 1.0], 20.0, 0.01);
    assert!(room.doubts.contains(&Doubt::SingleLines), "it says what it took for walls");
    assert_eq!(room.openings.len(), 1);
    plan.measures([6.0, 1.0], 25.0, 0.01);
}

#[test]
fn a_heavy_single_line_is_a_wall_and_a_light_one_is_not() {
    let base = Plan::new().raw("1.4 w").rect([0.0, 0.0, 9.0, 5.0], "s").rect([0.3, 0.3, 8.7, 4.7], "s").line([4.0, 0.3], [4.0, 4.7]);
    let plan = base.raw("0.3 w").line([2.0, 0.3], [2.0, 4.7]).line([-1.0, 2.0], [10.0, 2.0]);
    plan.measures([1.0, 1.0], 3.7 * 4.4, 0.01);
    plan.measures([6.0, 1.0], 4.7 * 4.4, 0.01);
}

#[test]
fn furniture_does_not_change_the_room() {
    let plan = house()
        // A table, chairs, and a worktop along a wall.
        .rect([7.0, 2.5, 8.6, 3.4], "s")
        .rect([7.2, 2.0, 7.6, 2.4], "s")
        .rect([7.2, 3.5, 7.6, 3.9], "s")
        .lines(&[[9.1, 0.3, 9.1, 5.7]]);
    plan.measures([6.5, 1.0], RIGHT, 0.02);
    // Clicked on the table it is still the room.
    plan.measures([8.0, 3.0], RIGHT, 0.02);
}

#[test]
fn outside_and_open_rooms_say_so() {
    let plan = house();
    assert_eq!(plan.find([12.0, 3.0]), Err(NoRoom::Open));
    // With the frame of the sheet round it, outside is still outside.
    let framed = plan.clone().raw("20 20 802 555 re S 24 24 794 547 re S");
    assert_eq!(framed.find([12.0, 3.0]), Err(NoRoom::SheetEdge));
    framed.measures([2.5, 2.0], LEFT, 0.01);
    assert_eq!(plan.find([100.0, 3.0]), Err(NoRoom::SheetEdge));
    // One wall missing.
    let open = Plan::new().poly(&[[6.0, 0.0], [0.0, 0.0], [0.0, 4.0], [6.0, 4.0]], "S").poly(&[[6.0, 0.3], [0.3, 0.3], [0.3, 3.7], [6.0, 3.7]], "S");
    let open = (0..8).fold(open, |plan, i| plan.line([8.0 + f64::from(i), 0.0], [8.0 + 1.3 * f64::from(i), 1.0]));
    assert_eq!(open.find([2.0, 2.0]), Err(NoRoom::Open));
}

#[test]
fn a_click_on_a_wall_is_told_from_one_in_a_room() {
    let plan = house();
    assert_eq!(plan.find([5.0, 1.0]), Err(NoRoom::OnWall), "on its face");
    let closed = Plan::new().rect([0.0, 0.0, 6.0, 4.0], "s").rect([0.3, 0.3, 5.7, 3.7], "s").rect([0.3, 2.0, 5.7, 2.1], "s");
    assert_eq!(closed.find([3.0, 2.05]), Err(NoRoom::OnWall), "between its faces");
}

#[test]
fn a_scan_has_no_lines_to_follow() {
    assert_eq!(Plan::new().find([1.0, 1.0]), Err(NoRoom::NoLines));
    // Nor has one with a frame drawn round it, or with only invisible lines.
    assert_eq!(Plan::new().raw("20 20 802 555 re S").find([1.0, 1.0]).map(|_| ()), Err(NoRoom::SheetEdge));
    assert_eq!(Plan::new().raw("1 g 0 0 842 595 re f").find([1.0, 1.0]), Err(NoRoom::NoLines));
}

#[test]
fn a_mask_behind_a_text_is_not_a_column() {
    let plan = house().raw("1 g").rect([2.0, 2.0, 3.0, 2.5], "f").raw("0 g");
    let room = plan.measures([1.0, 1.0], LEFT, 0.01);
    assert!(room.shapes.is_empty());
}

#[test]
fn a_page_without_a_scale_is_refused() {
    let plan = house();
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 595] /Contents 4 0 R >>")
        .stream("", &plan.content);
    let doc = Document::open(Arc::new(pdf.build())).unwrap();
    let geometry = snap::geometry(&doc, 0).unwrap();
    assert_eq!(find_on_page(&doc, 0, &geometry, plan.at([2.0, 2.0]), Options::default()).unwrap_err(), NoRoom::NoScale);
    assert_eq!(find_on_page(&doc, 7, &geometry, plan.at([2.0, 2.0]), Options::default()).unwrap_err(), NoRoom::NoPage);
}

#[test]
fn turned_offset_and_scaled_pages_measure_the_same() {
    for (page, origin, per) in [
        ("/MediaBox [0 0 842 595] /Rotate 90", [150.0, 150.0], 28.346_456_7),
        ("/MediaBox [-1000 -2000 -158 -1405] /Rotate 270", [-850.0, -1850.0], 28.346_456_7),
        ("/MediaBox [0 0 2000 2000] /CropBox [900 900 1742 1495]", [1050.0, 1050.0], 28.346_456_7),
        ("/MediaBox [0 0 421 298] /UserUnit 2", [75.0, 75.0], 14.173_228_3),
        ("/MediaBox [0 0 842 595] /Rotate 180", [300.0, 200.0], 14.173_228_3),
        ("/MediaBox [0 0 2384 1684]", [300.0, 200.0], 56.692_913),
    ] {
        let plan = doors(Plan { page: page.into(), origin, per, ..Plan::new() }.poly(&WALLS, "s"));
        plan.measures([2.5, 2.0], LEFT, 0.01);
        plan.measures([8.0, 3.0], RIGHT, 0.01);
    }
}

#[test]
fn a_plan_drawn_at_an_angle_measures_the_same() {
    let (s, c) = 0.41f64.sin_cos();
    let turned = |p: [f64; 2]| [5.0 + p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    let walls: Vec<[f64; 2]> = WALLS.iter().map(|p| turned(*p)).collect();
    let plan = Plan::new().poly(&walls, "s").line(turned([5.1, 2.0]), turned([6.0, 2.0])).arc(turned([5.1, 2.0]), turned([6.0, 2.0]), QUARTER);
    let room = plan.measures(turned([2.5, 2.0]), LEFT, 0.01);
    assert_eq!(room.outline.len(), 4);
    plan.measures(turned([8.0, 3.0]), RIGHT, 0.01);
}

#[test]
fn a_dense_sheet_is_answered_or_refused_at_the_limit() {
    let dense = |rows: usize| {
        let mut plan = Plan { page: "/MediaBox [0 0 2384 1684]".into(), ..house() };
        // Short strokes all over the sheet, the rooms left clear.
        for i in 0..rows {
            for j in 0..500usize {
                let (x, y) = (10.0 + j as f64 * 4.7, 10.0 + i as f64 * 1660.0 / rows as f64);
                if !(120.0..460.0).contains(&x) || !(120.0..350.0).contains(&y) {
                    writeln!(plan.content, "{x:.2} {y:.2} m {:.2} {:.2} l S", x + 3.0 * ((i * 7 + j) % 5) as f64 / 4.0, y + 2.0).unwrap();
                }
            }
        }
        plan
    };
    dense(400).measures([2.5, 2.0], LEFT, 0.01);
    // Open to all of them, it has to look at the whole sheet.
    let narrow = Options { gap: 0.5, ..Options::default() };
    let open = dense(400).find_with([2.5, 2.0], narrow);
    assert!(open.is_ok_and(|room| room.outline.len() > 8), "the strokes are all there is round it");
    assert_eq!(dense(1000).find_with([2.5, 2.0], narrow), Err(NoRoom::TooMany));
}

#[test]
fn a_search_cut_short_says_so_and_gives_no_outline() {
    let plan = house();
    let doc = plan.doc();
    let geometry = snap::geometry(&doc, 0).unwrap();
    let click = plan.at([2.5, 2.0]);
    let scale = crate::scale_set_at(&doc, 0, click).unwrap().unwrap();
    let within = |most: u64| {
        let steps = Steps::new(most);
        (find_within(&geometry, click, [[0.0, 0.0], [842.0, 595.0]], &scale, Options::default(), &steps), steps.spent())
    };
    let (whole, spent) = within(MOST_STEPS);
    assert!(!spent && whole.is_ok());
    let mut most = 1;
    let mut short = 0;
    while within(most).1 {
        assert_eq!(within(most).0, Err(NoRoom::TooBusy), "after {most} steps");
        short += 1;
        most += most / 8 + 1;
    }
    assert!(short > 20, "the steps are counted all the way");
    assert_eq!(within(most).0, whole);
}

#[test]
fn a_sheet_too_crowded_to_be_sure_is_refused() {
    // Short lines all over a large sheet, and a click between them where nothing closes a room.
    let mut plan = Plan { page: "/MediaBox [0 0 3370 2384]".into(), ..Plan::new() };
    let mut seed = 1u64;
    let mut any = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    for _ in 0..150_000 {
        let (x, y) = (any() * 3370.0, any() * 2384.0);
        writeln!(plan.content, "{x:.2} {y:.2} m {:.2} {:.2} l S", x + any() * 12.0 - 6.0, y + any() * 12.0 - 6.0).unwrap();
    }
    assert_eq!(plan.find_with([38.0, 17.0], Options::default()), Err(NoRoom::TooBusy));
}

#[test]
fn odd_input_is_refused_and_nothing_breaks() {
    let plan = house();
    let doc = plan.doc();
    let geometry = snap::geometry(&doc, 0).unwrap();
    for at in [[f64::NAN, 0.0], [f64::INFINITY, 1.0], [1e300, -1e300], [-1e9, 1e9]] {
        assert!(find_on_page(&doc, 0, &geometry, at, Options::default()).is_err());
    }
    for gap in [f64::NAN, -1.0, 1e12] {
        assert_eq!(plan.find_with([2.5, 2.0], Options { gap, ..Options::default() }), Err(NoRoom::BadGap));
    }
    // Lines on top of each other, of no length, far away, and all through one point.
    let mut odd = Plan::new();
    for i in 0..300 {
        let t = f64::from(i) * 0.021;
        odd = odd.line([3.0 - 3.0 * t.cos(), 3.0 - 3.0 * t.sin()], [3.0 + 3.0 * t.cos(), 3.0 + 3.0 * t.sin()]).line([1.0, 1.0], [5.0, 1.0]);
    }
    let odd = odd.raw("1 1 m 1 1 l S 0 0 m 1e30 1e30 l S -99999999 5 m 99999999 6 l S");
    for at in [[3.0, 3.0], [3.01, 2.9], [1.0, 1.0], [4.0, 1.2]] {
        let _ = odd.find(at);
    }
    // At a scale that makes no sense for a building.
    for per in [1e-9, 1e-4, 1e6] {
        let _ = Plan { per, ..Plan::new() }.poly(&WALLS, "s").find([2.5, 2.0]);
    }
}
