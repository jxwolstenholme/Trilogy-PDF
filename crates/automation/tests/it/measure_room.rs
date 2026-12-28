//! `measure_room`: the room round a point, looked at first and added when asked to.
use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A page of 400 by 300 points, turned a quarter, with two rooms of 100 by 100 points inside walls 6 thick, a door of 20 between
/// them and a column of 10 in the first. At a tenth of a metre to the point the rooms are 100 square metres.
fn plan() -> Vec<u8> {
    let content = "0.5 w 50 50 218 112 re S \
        56 56 m 156 56 l 156 90 l 162 90 l 162 56 l 262 56 l 262 156 l 162 156 l 162 110 l 156 110 l 156 156 l 56 156 l h S \
        80 80 10 10 re S";
    sheets(content, "", "")
}
/// Two pages of 400 by 300 points turned a quarter, the first with `content`; `catalog` and `page` go into their dictionaries.
pub(crate) fn sheets(content: &str, catalog: &str, page: &str) -> Vec<u8> {
    let objects = [
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Rotate 90 /Contents 4 0 R {page} >>"),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] >>".to_owned(),
        "<< /Type /OCG /Name (Existing) >>".to_owned(),
        format!("<< /Type /XObject /Subtype /Form /BBox [0 0 400 300] /OC 6 0 R /Length {} >>\nstream\n{OLD_WALL}\nendstream", OLD_WALL.len()),
        "<< /Type /OCMD /OCGs [6 0 R] /P /AllOn >>".to_owned(),
    ];
    let mut pdf = "%PDF-1.7\n".to_owned();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
    }
    let xref = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    offsets.iter().for_each(|o| pdf.push_str(&format!("{o:010} 00000 n \n")));
    pdf.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1));
    pdf.into_bytes()
}

pub(crate) fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-measure-room-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plan.pdf"), plan()).unwrap();
    dir
}
fn open(dir: &Path) -> (Automation, u64) {
    let mut a = Automation::new().with_unreleased_tools().with_root(dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].as_u64().unwrap();
    (a, doc)
}
pub(crate) fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}")).remove(0) {
        Content::Json(v) => v,
        other => panic!("{tool}: {other:?}"),
    }
}
fn refused(a: &mut Automation, args: &Value) -> String {
    a.call("measure_room", args).map(|_| ()).expect_err(&args.to_string()).to_string()
}
/// Where a point of the drawing shows on its turned page.
pub(crate) fn shown(x: f64, y: f64) -> Value {
    json!([y, x])
}
fn value(room: &Value) -> f64 {
    room["reading"]["value"].as_f64().unwrap()
}

#[test]
fn a_room_is_reported_first_and_added_as_one_step_when_asked() {
    let dir = workdir("add");
    let (mut a, doc) = open(&dir);
    let at = shown(120.0, 120.0);
    let mut args = json!({"doc":doc,"page":1,"at":at,"gap":2.5});
    assert!(refused(&mut a, &args).contains("scale"), "no scale yet");
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));

    let seen = ok(&mut a, "measure_room", args.clone());
    assert_eq!(seen["added"], false);
    assert!((value(&seen["room"]) - 100.0).abs() < 0.01, "{seen}");
    assert_eq!((seen["room"]["shapes"].as_array().unwrap().len(), seen["room"]["openings"].as_array().unwrap().len()), (1, 1));
    // In the coordinates the point was given in.
    let near = |p: &Value, x: f64, y: f64| (p[0].as_f64().unwrap() - y).abs() < 0.05 && (p[1].as_f64().unwrap() - x).abs() < 0.05;
    assert!(seen["room"]["points"].as_array().unwrap().iter().any(|p| near(p, 56.0, 56.0)), "{seen}");
    assert_eq!(ok(&mut a, "measure_list", json!({"doc":doc}))["count"], 0, "only looked at");

    args["add"] = json!(true);
    args["cut_out"] = json!(true);
    args["layer"] = json!("NIA");
    let added = ok(&mut a, "measure_room", args.clone());
    assert_eq!(added["added"], true);
    let saved = ok(&mut a, "measure_list", json!({"doc":doc}))["measurements"][0].clone();
    assert!((value(&saved) - 99.0).abs() < 0.01, "{saved}");
    assert_eq!((saved["layer"].as_str(), saved["reading"]["kind"].as_str()), (Some("NIA"), Some("area")));
    // It is saved, and one undo takes it away with its layer.
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"out.pdf"}));
    let again = ok(&mut a, "doc_open", json!({"path":"out.pdf"}))["doc"].as_u64().unwrap();
    assert!((value(&ok(&mut a, "measure_list", json!({"doc":again}))["measurements"][0]) - 99.0).abs() < 0.01);
    ok(&mut a, "edit_undo", json!({"doc":doc}));
    assert_eq!(ok(&mut a, "measure_list", json!({"doc":doc}))["count"], 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_room_that_cant_be_told_is_refused_and_adds_nothing() {
    let dir = workdir("refused");
    let (mut a, doc) = open(&dir);
    for page in [1, 2] {
        ok(&mut a, "measure_scale", json!({"doc":doc,"page":page,"units_per_point":0.1,"unit":"m"}));
    }
    let ask = |page: u32, at: Value| json!({"doc":doc,"page":page,"at":at,"add":true});
    // The door between the rooms is 2 m, more than is closed unless asked: the two are one.
    let both = ok(&mut a, "measure_room", json!({"doc":doc,"page":1,"at":shown(120.0, 120.0)}));
    assert!(value(&both["room"]) > 200.0 && both["room"]["openings"] == json!([]), "{both}");
    assert!(refused(&mut a, &ask(1, shown(300.0, 100.0))).contains("isn't closed"));
    assert!(refused(&mut a, &ask(1, shown(56.0, 100.0))).contains("on a line"));
    assert!(refused(&mut a, &ask(2, json!([100, 100]))).contains("no lines"));
    for bad in [
        json!({"gap":-1}),
        json!({"gap":1e300}),
        json!({"gap":"wide"}),
        json!({"at":[1e300, 0]}),
        json!({"at":[1]}),
        json!({"at":null}),
        json!({"page":9}),
        json!({"cut_out":"yes"}),
        json!({"width":-4}),
        json!({"color":"no such colour"}),
        json!({"label":"x".repeat(5000)}),
    ] {
        let mut args = ask(1, shown(120.0, 120.0));
        bad.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        refused(&mut a, &args);
    }
    assert_eq!(ok(&mut a, "measure_list", json!({"doc":doc}))["count"], 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_measured_area_is_put_right_by_its_corners() {
    let dir = workdir("reshape");
    let (mut a, doc) = open(&dir);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let args =
        json!({"doc":doc,"page":1,"at":shown(120.0, 120.0),"gap":2.5,"add":true,"cut_out":true,"label":"Unit 1","layer":"GIA","color":"#336699"});
    ok(&mut a, "measure_room", args);
    let listed = |a: &mut Automation| ok(a, "measure_list", json!({"doc":doc}))["measurements"][0].clone();
    let before = listed(&mut a);
    assert!((value(&before) - 99.0).abs() < 0.01, "{before}");

    // Half as deep, which leaves the column in it.
    let half = json!([shown(56.0, 56.0), shown(156.0, 56.0), shown(156.0, 106.0), shown(56.0, 106.0)]);
    let out = ok(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":half}));
    assert!((value(&out) - 49.0).abs() < 0.01, "{out}");
    let after = listed(&mut a);
    for kept in ["label", "layer", "author", "scale", "id", "extras"] {
        assert_eq!(after[kept], before[kept], "{kept}");
    }
    assert_ne!(after["points"], before["points"]);
    // The cut-outs as well, in the same step.
    let hole = json!([[shown(60.0, 60.0), shown(80.0, 60.0), shown(80.0, 80.0), shown(60.0, 80.0)]]);
    let out = ok(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":half,"cutouts":hole}));
    assert!((value(&out) - 46.0).abs() < 0.01, "{out}");
    for _ in 0..2 {
        ok(&mut a, "edit_undo", json!({"doc":doc}));
    }
    assert_eq!(listed(&mut a), before);
    // The way every other shape's points are set does the same.
    ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":1,"points":half}));
    assert!((value(&listed(&mut a)) - 49.0).abs() < 0.01);

    // Its two halves are of different sizes, so there is an area left, and it is nonsense.
    let bow_tie = json!([shown(56.0, 56.0), shown(156.0, 56.0), shown(80.0, 156.0), shown(156.0, 156.0), shown(56.0, 80.0)]);
    let inside_the_column = json!([shown(82.0, 82.0), shown(88.0, 82.0), shown(88.0, 88.0), shown(82.0, 88.0)]);
    for bad in [json!([]), json!([[1, 1], [2, 2]]), json!([[1, 1], [2, 2], "x"]), json!(7), bow_tie, inside_the_column] {
        assert!(a.call("measure_reshape", &json!({"doc":doc,"page":1,"index":1,"points":bad})).is_err(), "{bad}");
    }
    for index in [0, 2, -1] {
        assert!(a.call("measure_reshape", &json!({"doc":doc,"page":1,"index":index,"points":half})).is_err());
    }
    assert!((value(&listed(&mut a)) - 49.0).abs() < 0.01, "refused changes change nothing");
}

/// The words of a call that has to fail.
fn why(a: &mut Automation, tool: &str, args: Value) -> String {
    a.call(tool, &args).expect_err("has to be refused").to_string()
}

#[test]
fn a_shape_that_crosses_itself_or_leaves_the_page_is_refused_and_nothing_changes() {
    let dir = workdir("crossed");
    let (mut a, doc) = open(&dir);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let square = |x: f64, y: f64, s: f64| json!([shown(x, y), shown(x + s, y), shown(x + s, y + s), shown(x, y + s)]);
    let crossed = json!([shown(56.0, 56.0), shown(156.0, 56.0), shown(80.0, 156.0), shown(156.0, 156.0), shown(56.0, 80.0)]);
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":square(56.0, 56.0, 100.0)}));
    ok(&mut a, "measure_volume", json!({"doc":doc,"page":1,"depth":2,"points":square(162.0, 56.0, 100.0)}));
    let holes = json!([square(70.0, 70.0, 10.0), square(90.0, 70.0, 10.0)]);
    ok(&mut a, "measure_cutout", json!({"doc":doc,"page":1,"index":1,"cutouts":holes}));
    let all = |a: &mut Automation| ok(a, "measure_list", json!({"doc":doc}));
    let before = all(&mut a);
    assert_eq!(before["count"], 2);

    for index in [1, 2] {
        assert!(why(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":index,"points":crossed})).contains("cross"));
        assert!(why(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":index,"points":crossed})).contains("cross"));
        let off = json!([[-500, -500], [-400, -500], [-400, -400]]);
        assert!(why(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":index,"points":off})).contains("off the page"));
        for few in [json!([]), json!([shown(60.0, 60.0), shown(90.0, 60.0)])] {
            assert!(why(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":index,"points":few})).contains("too few points"));
        }
    }
    let same = square(56.0, 56.0, 100.0);
    for (cutouts, word) in [
        // Over the edge of the area, over one another, one over itself.
        (json!([square(50.0, 70.0, 10.0), square(90.0, 70.0, 10.0)]), "edge"),
        (json!([square(70.0, 70.0, 10.0), square(75.0, 75.0, 10.0)]), "each other"),
        (json!([crossed, square(90.0, 70.0, 10.0)]), "cross"),
    ] {
        let said = why(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":same,"cutouts":cutouts}));
        assert!(said.contains(word), "{said}");
    }
    // The outline moved over what is cut out of it.
    let narrow = json!([shown(56.0, 56.0), shown(75.0, 56.0), shown(75.0, 156.0), shown(56.0, 156.0)]);
    assert!(why(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":narrow})).contains("edge"));
    assert_eq!(all(&mut a), before);
    // Both moved together are judged together, whichever way either would have been wrong alone.
    let away =
        json!({"doc":doc,"page":1,"index":1,"points":square(170.0, 170.0, 60.0),"cutouts":[square(180.0, 180.0, 10.0), square(200.0, 180.0, 10.0)]});
    assert!((value(&ok(&mut a, "measure_reshape", away)) - 34.0).abs() < 0.01);
}

#[test]
fn what_may_be_wrong_comes_with_the_room() {
    let dir = workdir("doubts");
    let (mut a, doc) = open(&dir);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    // The door is wider than is closed, so the outline runs on into the other room.
    let seen = ok(&mut a, "measure_room", json!({"doc":doc,"page":1,"at":shown(120.0, 120.0)}));
    let doubts = seen["room"]["doubts"].as_array().unwrap();
    let wide = doubts.iter().find(|d| d["kind"] == "wide_opening").unwrap_or_else(|| panic!("{seen}"));
    assert!(wide["text"].as_str().unwrap().contains("wider"), "{wide}");
    let seen = ok(&mut a, "measure_room", json!({"doc":doc,"page":1,"at":shown(120.0, 120.0),"gap":2.5}));
    assert!(seen["room"]["doubts"].as_array().unwrap().iter().all(|d| d["kind"] != "wide_opening"), "{seen}");
}

/// A wall across the middle of the room below.
const OLD_WALL: &str = "104 56 m 104 156 l S 110 56 m 110 156 l S";

#[test]
fn lines_on_a_layer_that_is_off_are_no_walls() {
    let room = "0.5 w 50 50 118 112 re S 56 56 106 100 re S";
    let layers = "/OCProperties << /OCGs [6 0 R] /D << /Order [6 0 R] /OFF [6 0 R] >> >>";
    let resources = "/Resources << /Properties << /Old 6 0 R /Any 8 0 R >> /XObject << /Fm 7 0 R >> >>";
    for (what, old) in [
        ("a block", format!("/OC /Old BDC /Span BMC EMC {OLD_WALL} EMC")),
        ("a group of layers", format!("/OC /Any BDC {OLD_WALL} EMC")),
        ("a form", "/Fm Do".to_owned()),
    ] {
        let dir = workdir("layers");
        std::fs::write(dir.join("plan.pdf"), sheets(&format!("{old} {room}"), layers, resources)).unwrap();
        let (mut a, doc) = open(&dir);
        ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
        let mut at = |on: bool| {
            ok(&mut a, "layer_set", json!({"doc":doc,"layer":"Existing","visible":on}));
            value(&ok(&mut a, "measure_room", json!({"doc":doc,"page":1,"at":shown(80.0, 100.0)}))["room"])
        };
        assert!((at(false) - 106.0).abs() < 0.01, "{what} that is off");
        assert!((at(true) - 48.0).abs() < 0.01, "{what} that is on");
        assert!((at(false) - 106.0).abs() < 0.01, "{what} that is off again");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn the_doubtful_parts_of_a_room_are_listed_and_can_be_left_out() {
    let dir = workdir("parts");
    // A worktop along one wall and a cabinet against another.
    let content = "0.5 w 50 50 118 112 re S 56 56 106 100 re S 56 150 40 6 re S 157 70 5 30 re S";
    std::fs::write(dir.join("plan.pdf"), sheets(content, "", "")).unwrap();
    let (mut a, doc) = open(&dir);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let ask = |more: Value| {
        let mut args = json!({"doc":doc,"page":1,"at":shown(110.0, 100.0)});
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        args
    };
    let room = ok(&mut a, "measure_room", ask(json!({})))["room"].clone();
    let parts = room["parts"].as_array().unwrap();
    assert_eq!(parts.iter().map(|p| (value(p) * 100.0).round() / 100.0).collect::<Vec<_>>(), [1.5, 2.4], "{room}");
    assert!(parts.iter().all(|p| p["counted"] == true && p["points"].as_array().unwrap().len() == 4));
    assert!((value(&room) - 106.0).abs() < 0.01);
    let out = ok(&mut a, "measure_room", ask(json!({"leave_out":[1]})))["room"].clone();
    assert!((value(&out) - 104.5).abs() < 0.01 && out["parts"][0]["counted"] == false && out["parts"][1]["counted"] == true, "{out}");
    let added = ok(&mut a, "measure_room", ask(json!({"leave_out":[1, 2],"add":true})));
    assert!((value(&added["room"]) - 102.1).abs() < 0.01);
    assert!((value(&ok(&mut a, "measure_list", json!({"doc":doc}))["measurements"][0]) - 102.1).abs() < 0.01);
    assert!((value(&ok(&mut a, "measure_room", ask(json!({"count_in":[1, 2]})))["room"]) - 106.0).abs() < 0.01);
    for bad in [
        json!({"leave_out":[3]}),
        json!({"leave_out":[0]}),
        json!({"leave_out":[-1]}),
        json!({"leave_out":[1.5]}),
        json!({"leave_out":1}),
        json!({"count_in":["1"]}),
        json!({"leave_out":[1],"count_in":[1]}),
    ] {
        refused(&mut a, &ask(bad));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_edge_of_the_outline_with_nothing_to_go_by_is_pointed_out() {
    let dir = workdir("check");
    // A room of 60 by 40 points cut in two by one heavy line with a doorway in it, and lines in both halves.
    let content = "0.5 w 100 100 60 40 re S 98 98 64 44 re S 130 100 m 130 115 l S 130 123 m 130 140 l S \
        0.1 w 105 105 m 120 105 l S 140 110 m 155 110 l S 140 130 m 155 130 l S";
    std::fs::write(dir.join("plan.pdf"), sheets(content, "", "")).unwrap();
    let (mut a, doc) = open(&dir);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let room = ok(&mut a, "measure_room", json!({"doc":doc,"page":1,"at":shown(110.0, 112.0)}))["room"].clone();
    assert!(room["doubts"].as_array().unwrap().iter().any(|d| d["text"].as_str().unwrap().contains("Check this edge")), "{room}");
    let check = room["check"].as_array().unwrap();
    // On the line, in the coordinates the point was given in.
    assert!(!check.is_empty() && check.iter().all(|e| e.as_array().unwrap().iter().all(|p| (p[1].as_f64().unwrap() - 130.0).abs() < 0.3)), "{room}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_tool_is_not_offered_yet() {
    let args = json!({"doc":1,"page":1,"at":[1, 1]});
    let refused = Automation::new().call("measure_room", &args).expect_err("not offered");
    assert!(matches!(refused, pdfcraft_automation::ToolError::UnknownTool(_)), "{refused}");
    assert!(pdfcraft_automation::tools().iter().all(|t| t.name != "measure_room" && !t.description.contains("measure_room")));
    assert!(pdfcraft_engine::commands::command("measure.room").is_none());
}
