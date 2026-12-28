//! The area schedule through the tools: details given, saved and reopened, totals, and both exports.

use std::path::{Path, PathBuf};

use pdfcraft_automation::{Automation, Content, ToolError};
use serde_json::{Value, json};

/// A folder of its own per test: the tests of this binary run at the same time.
fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-area-schedule-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    let out = a.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"));
    out.into_iter()
        .find_map(|c| match c {
            Content::Json(v) => Some(v),
            Content::Png { .. } => None,
        })
        .unwrap()
}

/// A blank document of `pages` pages, page 1 at 0.1 m to the point.
fn plan(a: &mut Automation, pages: usize) -> u64 {
    let doc = ok(a, "doc_create", json!({"from":"blank","pages":pages}))["doc"].as_u64().unwrap();
    ok(a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    doc
}

/// An area `w` by `h` points on `page`.
fn area(a: &mut Automation, doc: u64, page: usize, w: f64, h: f64) {
    ok(a, "measure_area", json!({"doc":doc,"page":page,"points":[[10,10],[10.0+w,10],[10.0+w,10.0+h],[10,10.0+h]]}));
}

fn near(got: &Value, want: f64) {
    let got = got.as_f64().unwrap_or_else(|| panic!("{got} is not a number"));
    assert!((got - want).abs() < 1e-6 * want.abs().max(1.0), "{got} is not {want}");
}

fn auto(root: &Path) -> Automation {
    Automation::new().with_root(root).unwrap()
}

#[test]
fn areas_are_described_scheduled_saved_and_exported() {
    let dir = workdir("whole");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 2);
    area(&mut a, doc, 1, 100.0, 100.0);
    area(&mut a, doc, 1, 80.0, 100.0);
    // Page 2 has no scale.
    area(&mut a, doc, 2, 100.0, 100.0);
    let both = json!([{"page":1,"index":1},{"page":1,"index":2}]);
    ok(&mut a, "measure_details", json!({"doc":doc,"items":both,"floor":"Ground","use":"Office","basis":"gia"}));
    ok(&mut a, "measure_details", json!({"doc":doc,"items":[{"page":1,"index":2}],"basis":"NIA","name":"=HYPERLINK(\"x\")"}));
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"plan.pdf"}));
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].as_u64().unwrap();
    let s = ok(&mut a, "measure_schedule", json!({"doc":doc}));
    // 10 m x 10 m gross and 8 m x 10 m net.
    let rows = s["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[0]["page"], &rows[1]["index"], &rows[2]["page"]), (3, &json!(1), &json!(2), &json!(2)));
    near(&rows[0]["m2"], 100.0);
    near(&rows[1]["sq_ft"], 80.0 * 10.7639104167);
    assert_eq!((&rows[1]["basis"], &rows[1]["floor"], &rows[1]["use"]), (&json!("NIA"), &json!("Ground"), &json!("Office")));
    assert_eq!((&rows[2]["status"], &rows[2]["m2"], &s["no_scale"]), (&json!("no_scale"), &Value::Null, &json!(1)));
    near(&s["overall"]["gia"]["m2"], 100.0);
    near(&s["overall"]["nia"]["m2"], 80.0);
    assert_eq!(s["overall"]["no_basis"], Value::Null, "an area without a scale totals nothing");
    near(&s["net_to_gross"], 0.8);
    assert_eq!(s["floors"][0]["name"], "Ground");
    near(&s["floors"][0]["net_to_gross"], 0.8);
    near(&s["uses"][0]["gia"]["m2"], 100.0);

    let out = ok(&mut a, "measure_schedule_export", json!({"doc":doc,"out":"areas.csv"}));
    assert_eq!((&out["areas"], &out["no_scale"]), (&json!(3), &json!(1)));
    let csv = std::fs::read_to_string(dir.join("areas.csv")).unwrap();
    assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{csv}");
    ok(&mut a, "measure_schedule_export", json!({"doc":doc,"out":"areas.XLSX"}));
    assert!(std::fs::read(dir.join("areas.XLSX")).unwrap().starts_with(b"PK"));

    // One undo takes the change from every area it was made to.
    ok(&mut a, "measure_details", json!({"doc":doc,"items":both,"floor":"","basis":"none"}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["overall"]["gia"], Value::Null);
    ok(&mut a, "edit_undo", json!({"doc":doc}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"], s["rows"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_bad_call_changes_nothing_and_says_why() {
    let dir = workdir("bad");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 1);
    area(&mut a, doc, 1, 100.0, 100.0);
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[[10,10],[50,10]]}));
    let one = json!([{"page":1,"index":1}]);
    for bad in [
        json!({"doc":doc,"items":one}),
        json!({"doc":doc,"items":one,"basis":"IPMS"}),
        json!({"doc":doc,"items":one,"basis":7}),
        json!({"doc":doc,"items":one,"floor":["G"]}),
        json!({"doc":doc,"items":one,"floor":"x".repeat(1000)}),
        json!({"doc":doc,"items":[],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"indx":1}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"index":0}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":1,"index":1},{"page":1,"index":2}],"floor":"G"}),
        json!({"doc":doc,"items":[{"page":u64::MAX,"index":u64::MAX}],"floor":"G"}),
    ] {
        let refused = a.call("measure_details", &bad);
        assert!(matches!(&refused, Err(ToolError::InvalidArgs(e) | ToolError::Failed(e)) if !e.is_empty()), "{bad}: {refused:?}");
    }
    for out in ["areas.pdf", "areas", "../areas.csv", ""] {
        assert!(a.call("measure_schedule_export", &json!({"doc":doc,"out":out})).is_err(), "{out}");
    }
    let row = ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"][0].clone();
    assert_eq!((&row["floor"], &row["basis"]), (&json!(""), &Value::Null));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_copied_area_stays_in_the_schedule_and_a_new_figure_is_said() {
    let dir = workdir("copied");
    let mut a = auto(&dir);
    let doc = plan(&mut a, 2);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":2,"units_per_point":0.2,"unit":"m"}));
    area(&mut a, doc, 1, 100.0, 100.0);
    ok(&mut a, "measure_details", json!({"doc":doc,"items":[{"page":1,"index":1}],"name":"Caf\u{e9}","floor":"Ground","basis":"GIA"}));
    let copied = ok(&mut a, "comments_copy", json!({"doc":doc,"comments":[[1,1]]}))["xfdf"].clone();
    let same = ok(&mut a, "comments_paste", json!({"doc":doc,"page":1,"xfdf":copied}));
    assert_eq!(same["warnings"], Value::Null);
    let other = ok(&mut a, "comments_paste", json!({"doc":doc,"page":2,"xfdf":copied}));
    let said = other["warnings"].to_string();
    assert!(said.contains("100.00") && said.contains("400.00"), "{said}");
    let s = ok(&mut a, "measure_schedule", json!({"doc":doc}));
    let rows = s["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, m2) in rows.iter().zip([100.0, 100.0, 400.0]) {
        near(&row["m2"], m2);
        assert_eq!((&row["name"], &row["floor"], &row["basis"]), (&json!("Caf\u{e9}"), &json!("Ground"), &json!("GIA")));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// `points`, starting `from` corners further round.
fn starting(points: [[f64; 2]; 4], from: usize) -> Value {
    json!((0..4).map(|i| points[(i + from) % 4]).collect::<Vec<_>>())
}
fn block(x: f64, y: f64, w: f64, h: f64) -> [[f64; 2]; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}
fn scale(a: &mut Automation, doc: u64, page: usize, per_point: f64) {
    ok(a, "measure_scale", json!({"doc":doc,"page":page,"units_per_point":per_point,"unit":"m"}));
}
/// The areas on `page`: what the schedule has and what the drawing says.
fn read(a: &mut Automation, doc: u64, page: usize) -> Vec<(Value, Value)> {
    let on = |all: &Value| all.as_array().unwrap().iter().filter(|m| m["page"] == page).cloned().collect::<Vec<_>>();
    let rows = on(&ok(a, "measure_schedule", json!({"doc":doc}))["rows"]);
    let drawn = on(&ok(a, "measure_list", json!({"doc":doc}))["measurements"]);
    rows.iter().zip(drawn).map(|(r, m)| (r["m2"].clone(), m["reading"]["value"].clone())).collect()
}

#[test]
fn an_area_that_starts_off_its_page_goes_by_the_page_scale() {
    let mut a = Automation::new();
    // A plain page, a turned one, and one whose crop box starts away from zero.
    for (setup, w, h) in [
        (None, 612.0, 792.0),
        (Some(("page_rotate", json!({"degrees":90}))), 792.0, 612.0),
        (Some(("page_set_box", json!({"margins":[50,40,30,20]}))), 532.0, 732.0),
    ] {
        // Each starts just over one edge; the last has every corner off the page.
        for (edge, points, from) in [
            ("left", block(-3.0, 50.0, 200.0, 100.0), 0),
            ("top", block(50.0, -3.0, 200.0, 100.0), 0),
            ("right", block(w - 197.0, 50.0, 200.0, 100.0), 1),
            ("bottom", block(50.0, h - 97.0, 200.0, 100.0), 2),
            ("all", block(-3.0, -3.0, w + 6.0, h + 6.0), 0),
        ] {
            let case = format!("{edge} of {w} x {h}");
            let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":2}))["doc"].as_u64().unwrap();
            if let Some((tool, args)) = &setup {
                let mut args = args.clone();
                args["doc"] = json!(doc);
                ok(&mut a, tool, args);
            }
            let size = (points[1][0] - points[0][0]) * (points[2][1] - points[1][1]);
            let expect = |got: &[(Value, Value)], at: usize, per_point: f64, what: &str| {
                let want = size * per_point * per_point;
                for v in [&got[at].0, &got[at].1] {
                    assert!(v.as_f64().is_some_and(|v| (v - want).abs() < want * 1e-4), "{what}, {case}: {v} is not {want}");
                }
            };
            // Drawn there.
            scale(&mut a, doc, 1, 0.1);
            ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":starting(points, from)}));
            expect(&read(&mut a, doc, 1), 0, 0.1, "drawn");
            // Pasted there, onto a page of another scale, which is said.
            scale(&mut a, doc, 2, 0.2);
            let copied = ok(&mut a, "comments_copy", json!({"doc":doc,"comments":[[1,1]]}))["xfdf"].clone();
            let pasted = ok(&mut a, "comments_paste", json!({"doc":doc,"page":2,"xfdf":copied}));
            expect(&read(&mut a, doc, 2), 0, 0.2, "pasted");
            assert!(pasted["warnings"].to_string().contains("scale"), "{case}: {pasted}");
            // The scale corrected.
            scale(&mut a, doc, 1, 0.3);
            ok(&mut a, "measure_rescale", json!({"doc":doc,"page":1}));
            expect(&read(&mut a, doc, 1), 0, 0.3, "corrected");
            // Moved there before its page has a scale.
            let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":1}))["doc"].as_u64().unwrap();
            if let Some((tool, args)) = &setup {
                let mut args = args.clone();
                args["doc"] = json!(doc);
                ok(&mut a, tool, args);
            }
            if edge != "all" {
                let inside = points.map(|[x, y]| [x - points[0][0] + 100.0, y - points[0][1] + 100.0]);
                ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":starting(inside, from)}));
                ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":1,"move":[points[0][0] - 100.0, points[0][1] - 100.0]}));
                scale(&mut a, doc, 1, 0.1);
                ok(&mut a, "measure_rescale", json!({"doc":doc}));
                expect(&read(&mut a, doc, 1), 0, 0.1, "moved");
            }
        }
    }
}

#[test]
fn on_a_sheet_of_two_scales_an_area_goes_by_its_first_corner_on_the_page() {
    let mut a = Automation::new();
    let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":1}))["doc"].as_u64().unwrap();
    for (rect, per_point) in [([0, 0, 306, 792], 0.1), ([306, 0, 612, 792], 0.2)] {
        ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":per_point,"unit":"m","rect":rect}));
    }
    let across = block(206.0, 50.0, 200.0, 100.0);
    for (at, (points, from, per_point)) in [
        // On the page: the region of the first corner, as ever.
        (across, 0, 0.1),
        (across, 1, 0.2),
        // Off it: the next corner that is on it.
        (block(-3.0, 50.0, 200.0, 100.0), 0, 0.1),
        (block(-3.0, 50.0, 400.0, 50.0), 0, 0.2),
        (block(415.0, 50.0, 200.0, 100.0), 1, 0.2),
        // Every corner off: the place on the page nearest to one.
        (block(-9.0, -3.0, 624.0, 798.0), 0, 0.2),
    ]
    .into_iter()
    .enumerate()
    {
        ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":starting(points, from)}));
        let (counted, drawn) = read(&mut a, doc, 1)[at].clone();
        let want = (points[1][0] - points[0][0]) * (points[2][1] - points[1][1]) * per_point * per_point;
        for v in [counted, drawn] {
            assert!((v.as_f64().unwrap() - want).abs() < want * 1e-4, "{points:?} from {from}: {v} is not {want}");
        }
    }
}

#[test]
fn a_scale_changed_later_is_looked_up_past_a_first_corner_off_the_page() {
    let mut a = Automation::new();
    let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":1}))["doc"].as_u64().unwrap();
    let set = |a: &mut Automation, rect: [i64; 4], per_point: f64| {
        ok(a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":per_point,"unit":"m","rect":rect}));
    };
    set(&mut a, [0, 0, 306, 792], 0.1);
    set(&mut a, [306, 0, 612, 792], 0.2);
    // It starts off the page beside one part, and its first corner on the page is in the other.
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":block(-3.0, 50.0, 400.0, 50.0)}));
    set(&mut a, [306, 0, 612, 792], 0.3);
    let near = |v: &Value, want: f64, what: &str| assert!((v.as_f64().unwrap() - want).abs() < want * 1e-4, "{what}: {v} is not {want}");
    let (counted, drawn) = read(&mut a, doc, 1)[0].clone();
    near(&counted, 20000.0 * 0.09, "the schedule");
    near(&drawn, 20000.0 * 0.04, "the drawing, until it is corrected");
    ok(&mut a, "measure_rescale", json!({"doc":doc}));
    near(&read(&mut a, doc, 1)[0].1, 20000.0 * 0.09, "corrected");
}

#[test]
fn an_area_that_starts_on_the_very_edge_of_its_page_has_the_page_scale() {
    let mut a = Automation::new();
    for (w, h) in [(595.276, 841.89), (841.89, 595.276), (1190.55, 841.89), (1683.78, 1190.55), (2383.94, 1683.78)] {
        let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":1}))["doc"].as_u64().unwrap();
        ok(&mut a, "page_scale", json!({"doc":doc,"width":w,"height":h}));
        scale(&mut a, doc, 1, 0.1);
        // The bottom right corner of the sheet, then a point on its right and its bottom edge.
        for (at, first) in [[w, h], [w, 100.0], [100.0, h]].into_iter().enumerate() {
            let points = json!([first, [200.0, 200.0], [300.0, 150.0]]);
            ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":points}));
            let all = ok(&mut a, "measure_schedule", json!({"doc":doc}));
            assert_eq!(all["rows"][at]["status"], "counted", "from {first:?} on {w} x {h}");
        }
    }
}

#[test]
fn outside_the_scaled_part_of_a_sheet_only_an_area_that_brings_a_scale_is_counted() {
    let mut a = Automation::new();
    let doc = ok(&mut a, "doc_create", json!({"from":"blank","pages":2}))["doc"].as_u64().unwrap();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m","rect":[0, 0, 306, 792]}));
    scale(&mut a, doc, 2, 0.2);
    // Drawn from outside it, though it reaches in.
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":starting(block(206.0, 50.0, 200.0, 100.0), 1)}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"][0]["status"], "no_scale");
    // Copied from a page at another scale to the same place.
    ok(&mut a, "measure_area", json!({"doc":doc,"page":2,"points":block(350.0, 50.0, 100.0, 100.0)}));
    let copied = ok(&mut a, "comments_copy", json!({"doc":doc,"comments":[[2,1]]}))["xfdf"].clone();
    let pasted = ok(&mut a, "comments_paste", json!({"doc":doc,"page":1,"xfdf":copied}));
    assert_eq!(pasted["warnings"], Value::Null);
    let (counted, drawn) = read(&mut a, doc, 1)[1].clone();
    near(&counted, 400.0);
    near(&drawn, 400.0);
    // Correcting the measurements on the page takes that scale away, as the page has none there.
    ok(&mut a, "measure_rescale", json!({"doc":doc,"page":1}));
    assert_eq!(ok(&mut a, "measure_schedule", json!({"doc":doc}))["rows"][1]["status"], "no_scale");
}
