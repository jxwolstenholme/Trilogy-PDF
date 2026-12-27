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
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Rotate 90 /Contents 4 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] >>".to_owned(),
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

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-measure-room-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("plan.pdf"), plan()).unwrap();
    dir
}
fn open(dir: &Path) -> (Automation, u64) {
    let mut a = Automation::new().with_root(dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({"path":"plan.pdf"}))["doc"].as_u64().unwrap();
    (a, doc)
}
fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}")).remove(0) {
        Content::Json(v) => v,
        other => panic!("{tool}: {other:?}"),
    }
}
fn refused(a: &mut Automation, args: &Value) -> String {
    a.call("measure_room", args).map(|_| ()).expect_err(&args.to_string()).to_string()
}
/// Where a point of the drawing shows on its turned page.
fn shown(x: f64, y: f64) -> Value {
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
