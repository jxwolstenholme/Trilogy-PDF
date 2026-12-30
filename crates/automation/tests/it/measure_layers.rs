//! `measure_snap` on drawings whose lines are on layers, and what `measure_reshape` says of cut-outs.
use crate::measure_room::{ok, sheets, shown, workdir};
use pdfcraft_automation::Automation;
use serde_json::json;

#[test]
fn nothing_snaps_to_lines_on_a_layer_that_is_off() {
    // One line on no layer, and one on the layer in a block, in a block of a group of layers, and in a form in a form. The form
    // of the helper has lines of its own from (104, 56) up.
    let resources = "/Resources << /Properties << /Old 6 0 R /Any 8 0 R >> /XObject << /Fm 7 0 R >> >>";
    let hidden = "104 56 m 104 156 l S";
    for (what, old) in [
        ("a block", format!("/OC /Old BDC /Span BMC EMC {hidden} EMC")),
        ("a group of layers", format!("/OC /Any BDC {hidden} EMC")),
        ("a form", "/Fm Do".to_owned()),
        ("a form in a block", "/OC /Old BDC q /Fm Do Q EMC".to_owned()),
    ] {
        for off_at_first in [true, false] {
            let off = if off_at_first { "/OFF [6 0 R]" } else { "" };
            let catalog = format!("/OCProperties << /OCGs [6 0 R] /D << /Order [6 0 R] {off} >> >>");
            let dir = workdir("snap-layers");
            std::fs::write(dir.join("plan.pdf"), sheets(&format!("{old} 200 56 m 200 156 l S"), &catalog, resources)).unwrap();
            let mut a = Automation::new().with_root(&dir).unwrap();
            let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
            let mut snaps = |x: f64| !ok(&mut a, "measure_snap", json!({"doc":doc,"page":1,"at":shown(x + 2.0, 57.0)}))["snap"].is_null();
            assert_eq!(snaps(104.0), !off_at_first, "{what} as the file opens, off: {off_at_first}");
            assert!(snaps(200.0), "what is on no layer always counts");
            for on in [true, false, true] {
                ok(&mut a, "layer_set", json!({"doc":doc,"layer":"Existing","visible":on}));
                let mut snaps = |x: f64| !ok(&mut a, "measure_snap", json!({"doc":doc,"page":1,"at":shown(x + 2.0, 57.0)}))["snap"].is_null();
                assert_eq!(snaps(104.0), on, "{what}, switched on: {on}");
                assert!(snaps(200.0));
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[test]
fn a_reshape_never_removes_a_cut_out_by_leaving_it_out_of_the_list() {
    let dir = workdir("reshape-count");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    let square = |x: f64, side: f64| json!([shown(x, 60.0), shown(x + side, 60.0), shown(x + side, 60.0 + side), shown(x, 60.0 + side)]);
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":square(60.0, 90.0)}));
    ok(&mut a, "measure_cutout", json!({"doc":doc,"page":1,"index":1,"cutouts":[square(70.0, 10.0), square(90.0, 10.0)]}));
    let before = ok(&mut a, "measure_list", json!({"doc":doc}));
    for cutouts in [json!([]), json!([square(70.0, 10.0)]), json!([square(70.0, 10.0), square(90.0, 10.0), square(110.0, 10.0)])] {
        let args = json!({"doc":doc,"page":1,"index":1,"points":square(60.0, 80.0),"cutouts":cutouts});
        let said = a.call("measure_reshape", &args).map(|_| ()).expect_err("a count that doesn't match").to_string();
        assert!(said.contains("2 cut-outs") && said.contains("measure_cutout_remove"), "{said}");
    }
    assert_eq!(ok(&mut a, "measure_list", json!({"doc":doc})), before);
    // Without the list they stay as they are.
    let kept = ok(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":square(60.0, 80.0)}));
    assert_eq!(kept["cutouts"], 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_comment_edit_moves_half_into_another_scale_keeps_its_own() {
    let dir = workdir("move-scale");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let list = |a: &mut Automation| {
        ok(a, "measure_list", json!({"doc":doc}))["measurements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["reading"]["label"].clone())
            .collect::<Vec<_>>()
    };
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0), shown(100.0, 60.0), shown(100.0, 100.0), shown(60.0, 100.0)]}));
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0), shown(100.0, 60.0)]}));
    let before = list(&mut a);
    // Another scale left of 50, and both to where they start in it.
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.5,"unit":"m","rect":[0, 0, 200, 50]}));
    for index in [1, 2] {
        ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":index,"move":shown(-30.0, 0.0)}));
    }
    ok(&mut a, "measure_rescale", json!({"doc":doc}));
    assert_eq!(list(&mut a), before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lengths_and_counts_are_reshaped_and_a_moved_radius_stays_a_radius() {
    let dir = workdir("reshape-any");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    let at = |points: &[(f64, f64)]| points.iter().map(|(x, y)| shown(*x, *y)).collect::<Vec<_>>();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":at(&[(60.0, 60.0), (160.0, 60.0)])}));
    ok(&mut a, "measure_count", json!({"doc":doc,"page":1,"points":at(&[(60.0, 90.0), (80.0, 90.0)])}));
    ok(&mut a, "measure_radius", json!({"doc":doc,"page":1,"points":at(&[(140.0, 120.0), (120.0, 140.0), (100.0, 120.0)])}));
    ok(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":1,"points":at(&[(60.0, 60.0), (110.0, 60.0)])}));
    ok(&mut a, "measure_reshape", json!({"doc":doc,"page":1,"index":2,"points":at(&[(60.0, 90.0), (80.0, 90.0), (100.0, 90.0)])}));
    ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":3,"move":[10.0, 10.0]}));
    let list = ok(&mut a, "measure_list", json!({"doc":doc}));
    let read = |n: usize| {
        (list["measurements"][n]["reading"]["kind"].as_str().unwrap().to_owned(), list["measurements"][n]["reading"]["value"].as_f64().unwrap())
    };
    for (n, kind, value) in [(0, "distance", 5.0), (1, "count", 3.0), (2, "radius", 2.0)] {
        let (k, v) = read(n);
        assert!(k == kind && (v - value).abs() < 0.05, "{list}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clouds_are_added_in_a_rectangle() {
    let dir = workdir("cloud-boxes");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    for (kind, listed) in [("cloud_rectangle", "Square"), ("cloud_oval", "Circle")] {
        ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":kind,"rect":[60.0, 60.0, 160.0, 120.0]}));
        let last = ok(&mut a, "comment_list", json!({"doc":doc}))["comments"].as_array().unwrap().last().unwrap().clone();
        assert!(last.to_string().contains(listed), "{last}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_area_takes_an_opacity_for_its_line_and_its_fill() {
    let dir = workdir("area-opacity");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let corners = json!([shown(60.0, 60.0), shown(150.0, 60.0), shown(150.0, 150.0)]);
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":corners,"opacity":0.5,"fill":"#00ff00","fill_opacity":0.3}));
    let area = ok(&mut a, "comment_list", json!({"doc":doc}))["comments"][0].clone();
    assert!((area["fill_opacity"].as_f64().unwrap() - 0.3).abs() < 1e-6 && (area["opacity"].as_f64().unwrap() - 0.5).abs() < 1e-6, "{area}");
    let line = json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0), shown(150.0, 60.0)],"fill":"#00ff00"});
    assert!(a.call("measure_distance", &line).is_err(), "a length has no fill");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_value_takes_a_text_size_and_colour_and_keeps_them() {
    let dir = workdir("figure-text");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    let ends = json!([shown(60.0, 60.0), shown(150.0, 60.0)]);
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":ends,"font_size":20,"text_color":"#ff0000"}));
    let line = |a: &mut Automation| ok(a, "comment_list", json!({"doc":doc}))["comments"][0].clone();
    let text = |c: &serde_json::Value| (c["font_size"].as_f64().unwrap(), c["text_color"].as_str().map(str::to_owned));
    let first = line(&mut a);
    assert_eq!(text(&first), (20.0, Some("#FF0000".into())));
    ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":first["index"],"font_size":36}));
    let bigger = line(&mut a);
    assert_eq!(text(&bigger), (36.0, Some("#FF0000".into())));
    // The value is level above the line as the page is shown, though the page is turned.
    let height = |c: &serde_json::Value| {
        let top = c["points"].as_array().unwrap().iter().map(|p| p[1].as_f64().unwrap()).fold(f64::MAX, f64::min);
        top - c["rect"][1].as_f64().unwrap()
    };
    assert!(height(&bigger) > height(&first), "room for the bigger value");
    // Moving an end draws it again as it was, and going back to a size gives back its room.
    ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":first["index"],"points":[shown(60.0, 60.0), shown(180.0, 60.0)]}));
    let moved = line(&mut a);
    assert_eq!(text(&moved), text(&bigger));
    assert!(height(&moved) > height(&first), "it still has its room");
    ok(&mut a, "comment_edit", json!({"doc":doc,"page":1,"index":first["index"],"font_size":20,"text_color":"line"}));
    let back = line(&mut a);
    assert_eq!(text(&back), (20.0, None));
    assert!((height(&back) - height(&first)).abs() < 0.1, "{back} {first}");
    assert!(a.call("measure_count", &json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0)],"font_size":20})).is_err(), "a count has no text");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_value_is_level_on_a_turned_page_and_keeps_the_place_and_angle_it_is_given() {
    let dir = workdir("figure-place");
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].clone();
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"units_per_point":0.1,"unit":"m"}));
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0), shown(150.0, 60.0)]}));
    let line = |a: &mut Automation| ok(a, "comment_list", json!({"doc":doc}))["comments"][0].clone();
    let nums = |v: &serde_json::Value| v.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let first = line(&mut a);
    let (usual, top) = (nums(&first["text_position"]), nums(&first["points"][0])[1].min(nums(&first["points"][1])[1]));
    assert!(first["text_angle"] == 0.0 && usual[1] < top, "level, above the line: {first}");

    let mut edit = |change: serde_json::Value| {
        let mut args = json!({"doc":doc,"page":1,"index":first["index"]});
        args.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        ok(&mut a, "comment_edit", args);
        line(&mut a)
    };
    let near = |c: &serde_json::Value, at: [f64; 2]| nums(&c["text_position"]).iter().zip(at).all(|(a, b)| (a - b).abs() < 0.1);
    let to = [usual[0] + 60.0, usual[1] + 50.0];
    let placed = edit(json!({"text_position":to,"text_angle":30}));
    assert!(near(&placed, to) && placed["text_angle"] == 30.0, "{placed}");
    let rect = nums(&placed["rect"]);
    assert!(rect[0] < to[0] && to[0] < rect[2] && rect[1] < to[1] && to[1] < rect[3], "the text is not cut off: {placed}");
    // Turned again it stays where it is; moved and written bigger, it goes along and stays turned.
    assert!(near(&edit(json!({"text_angle":-45})), to));
    let moved = edit(json!({"move":[10, 5],"font_size":20}));
    assert!(near(&moved, [to[0] + 10.0, to[1] + 5.0]) && moved["text_angle"] == -45.0, "{moved}");
    let back = edit(json!({"text_reset":true,"font_size":10}));
    assert!(near(&back, [usual[0] + 10.0, usual[1] + 5.0]) && back["text_angle"] == 0.0, "{back}");
    let count = json!({"doc":doc,"page":1,"points":[shown(60.0, 60.0)]});
    ok(&mut a, "measure_count", count);
    assert!(a.call("comment_edit", &json!({"doc":doc,"page":1,"index":2,"text_angle":10})).is_err(), "a count has no text");
    let _ = std::fs::remove_dir_all(dir);
}
