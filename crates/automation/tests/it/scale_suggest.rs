//! `measure_scale_suggest` reads each sheet's own scale and changes nothing; `measure_scale_apply` sets the chosen ones
//! in one step.

use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

/// The headings of a title block round the texts of [`sheets`].
const BLOCK: &str = "BT /F1 6 Tf 850 110 Td (Project) Tj 0 -15 Td (Drawing title) Tj 0 -65 Td (Drawn) Tj 60 0 Td (Date) Tj ET";

/// An A3 page with each text on it in a title block, near the bottom right corner; an empty one has no text at all.
fn sheets(texts: &[&str]) -> Vec<u8> {
    let kids: Vec<String> = (0..texts.len()).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    let mut pdf = pdfcraft_testkit::Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!(
            "<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 1190.55 841.89] /Resources << /Font << /F1 3 0 R >> >> >>",
            kids.join(" "),
            texts.len()
        ))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    for (i, text) in texts.iter().enumerate() {
        let content = if text.is_empty() { String::new() } else { format!("{BLOCK} BT /F1 10 Tf 850 60 Td ({text}) Tj ET") };
        pdf = pdf.obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>", 5 + i * 2)).stream("", &content);
    }
    pdf.build()
}

struct Dir(std::path::PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pdfcraft-scale-suggest-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(dir: &Dir, texts: &[&str]) -> (Automation, Value) {
    let path = dir.path("set.pdf");
    std::fs::write(&path, sheets(texts)).unwrap();
    let mut a = Automation::new();
    let doc = ok(&mut a, "doc_open", json!({ "path": path }))["doc"].clone();
    (a, doc)
}

#[test]
fn each_page_gets_a_suggestion_or_the_reason_and_nothing_changes() {
    let dir = Dir::new("read");
    let (mut a, doc) = open(&dir, &["SCALE 1:100 @ A1", "Scale NTS", "", "Scale 1:50 @ A3"]);
    let found = ok(&mut a, "measure_scale_suggest", json!({ "doc": doc }));
    let page = |n: usize| found["pages"][n].clone();
    assert_eq!(page(0)["page"], 1);
    assert_eq!((page(0)["suggestion"]["ratio"].as_f64(), page(0)["suggestion"]["stated"].as_f64()), (Some(200.0), Some(100.0)));
    assert_eq!(page(0)["suggestion"]["adjusted"], true);
    assert!(page(0)["suggestion"]["words"].as_str().unwrap().contains("1:100 @ A1"));
    assert!(page(0)["suggestion"]["notes"][0].as_str().unwrap().contains("A3"), "says that it was adjusted: {}", page(0));
    assert!(page(1)["suggestion"].is_null() && page(1)["reason"].as_str().unwrap().contains("NTS"));
    assert_eq!((page(1)["needs_recognition"].as_bool(), page(2)["needs_recognition"].as_bool()), (Some(false), Some(true)));
    assert_eq!(page(3)["suggestion"]["adjusted"], false);
    assert!(found["check"].as_str().unwrap().contains("printed dimension"));
    assert_eq!(ok(&mut a, "doc_info", json!({ "doc": doc }))["document"]["dirty"], false);

    let some = ok(&mut a, "measure_scale_suggest", json!({ "doc": doc, "pages": [4] }));
    assert_eq!((some["pages"].as_array().unwrap().len(), some["pages"][0]["page"].as_u64()), (1, Some(4)));
}

#[test]
fn chosen_scales_are_set_in_one_step_and_last() {
    let dir = Dir::new("apply");
    let (mut a, doc) = open(&dir, &["SCALE 1:100 @ A1", "Scale 1:50 @ A3"]);
    ok(&mut a, "measure_scale_apply", json!({ "doc": doc, "scales": [{ "page": 1, "ratio": 200 }, { "page": 2, "ratio": 50 }] }));
    let out = dir.path("saved.pdf");
    ok(&mut a, "doc_save", json!({ "doc": doc, "path": out }));
    let again = ok(&mut a, "doc_open", json!({ "path": out }))["doc"].clone();
    // A metre on a 1:200 sheet is 5 mm.
    let metres = |a: &mut Automation, page: u32| {
        let args = json!({ "doc": again, "page": page, "points": [[100, 100], [100.0 + 5.0 * 72.0 / 25.4, 100]] });
        ok(a, "measure_info", args)["reading"]["value"].as_f64().unwrap()
    };
    assert!((metres(&mut a, 1) - 1.0).abs() < 1e-6 && (metres(&mut a, 2) - 0.25).abs() < 1e-6);
    let set = ok(&mut a, "measure_scale_suggest", json!({ "doc": again }));
    assert_eq!(set["pages"][0]["already_set"].as_array().unwrap().len(), 1);

    ok(&mut a, "edit_undo", json!({ "doc": doc }));
    let undone = ok(&mut a, "measure_scale_suggest", json!({ "doc": doc }));
    assert!(undone["pages"].as_array().unwrap().iter().all(|p| p["already_set"] == json!([])), "one undo takes them all off");
}

#[test]
fn a_page_that_has_a_scale_is_replaced_only_when_asked() {
    let dir = Dir::new("replace");
    let (mut a, doc) = open(&dir, &["SCALE 1:100 @ A3", "SCALE 1:100 @ A3"]);
    let set = |scales: Value| json!({ "doc": doc, "scales": scales });
    ok(&mut a, "measure_scale_apply", set(json!([{ "page": 1, "ratio": 100 }])));
    let both = json!([{ "page": 1, "ratio": 50 }, { "page": 2, "ratio": 50 }]);
    let refused = a.call("measure_scale_apply", &set(both.clone())).unwrap_err().to_string();
    assert!(refused.contains("page 1") && refused.contains("replace"), "{refused}");
    let after = ok(&mut a, "measure_scale_suggest", json!({ "doc": doc }));
    assert_eq!(after["pages"][1]["already_set"], json!([]), "nothing is set when one is refused");
    ok(&mut a, "measure_scale_apply", json!({ "doc": doc, "scales": both, "replace": true }));

    for bad in [
        json!([]),
        json!([{ "page": 3, "ratio": 50 }]),
        json!([{ "page": 1 }]),
        json!([{ "page": 1, "ratio": -5 }]),
        json!([{ "page": 1, "ratio": 5, "unit": "ft" }]),
    ] {
        assert!(a.call("measure_scale_apply", &json!({ "doc": doc, "scales": bad, "replace": true })).is_err(), "{bad}");
    }
}

#[test]
fn measurements_keep_their_values_unless_rescale_is_asked_for() {
    let dir = Dir::new("rescale");
    let (mut a, doc) = open(&dir, &["SCALE 1:100 @ A3"]);
    ok(&mut a, "measure_scale_apply", json!({ "doc": doc, "scales": [{ "page": 1, "ratio": 100 }] }));
    ok(&mut a, "measure_distance", json!({ "doc": doc, "page": 1, "points": [[100, 100], [300, 100]] }));
    let value = |a: &mut Automation| ok(a, "measure_list", json!({ "doc": doc }))["measurements"][0]["reading"]["value"].as_f64().unwrap();
    let before = value(&mut a);
    let change = |ratio: u32, rescale: bool| json!({ "doc": doc, "scales": [{ "page": 1, "ratio": ratio }], "replace": true, "rescale": rescale });
    ok(&mut a, "measure_scale_apply", change(50, false));
    assert!((value(&mut a) - before).abs() < 1e-6);
    ok(&mut a, "measure_scale_apply", change(50, true));
    assert!((value(&mut a) - before / 2.0).abs() < 1e-3);
}

#[test]
fn a_doubtful_scale_and_one_over_part_of_a_page_are_marked() {
    let dir = Dir::new("doubt");
    let (mut a, doc) = open(&dir, &["SCALE 1:100 @ A1", "Scale 1:50"]);
    let part = json!({ "doc": doc, "page": 1, "rect": [50, 50, 200, 200], "page_distance": 1, "page_unit": "mm", "distance": 0.02, "unit": "m" });
    ok(&mut a, "measure_scale", part);
    let found = ok(&mut a, "measure_scale_suggest", json!({ "doc": doc }));
    assert_eq!(
        (found["pages"][0]["suggestion"]["confident"].as_bool(), found["pages"][1]["suggestion"]["confident"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(found["pages"][1]["suggestion"]["notes"][0].as_str().unwrap().contains("paper size"));
    assert_eq!(found["pages"][0]["already_set"][0]["part_of_page"], true);
}

#[test]
fn a_file_that_does_not_allow_copying_says_what_to_do_instead() {
    let dir = Dir::new("nocopy");
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(sheets(&["SCALE 1:100 @ A3"]))).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        permissions: 0b100100,
        encrypt_metadata: true,
        seed: [5; 32],
    })
    .unwrap();
    let path = dir.path("locked.pdf");
    std::fs::write(&path, pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()).unwrap();
    let mut a = Automation::new();
    let doc = ok(&mut a, "doc_open", json!({ "path": path }))["doc"].clone();
    let refused = a.call("measure_scale_suggest", &json!({ "doc": doc })).unwrap_err().to_string();
    assert!(refused.contains("by hand"), "{refused}");
}
