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
