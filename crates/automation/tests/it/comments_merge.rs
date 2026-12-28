//! `comments_merge`: marked-up copies merged into the open drawing, from files and open documents.

use std::path::{Path, PathBuf};

use pdfcraft_automation::{Automation, Content};
use pdfcraft_testkit::Pdf;
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdfcraft-comments-merge-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("plan.pdf"), drawing(1)).unwrap();
    std::fs::write(d.join("two.pdf"), drawing(2)).unwrap();
    d
}

fn drawing(pages: usize) -> Vec<u8> {
    let kids: String = (3..3 + pages).map(|i| format!("{i} 0 R ")).collect();
    Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {pages} /MediaBox [0 0 400 300] >>"))
        .objs(vec!["<< /Type /Page /Parent 2 0 R >>"; pages])
        .build()
}

fn auto(dir: &Path) -> Automation {
    Automation::new().with_root(dir).unwrap().with_clock(|| 1_800_000_000)
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

fn open(a: &mut Automation, path: &str) -> u64 {
    ok(a, "doc_open", json!({ "path": path }))["doc"].as_u64().unwrap()
}

/// `from` with a note by each of `people`, saved as `name`.
fn reviewed(dir: &Path, from: &str, name: &str, people: &[&str]) {
    let mut a = auto(dir);
    let doc = open(&mut a, from);
    for (i, who) in people.iter().enumerate() {
        ok(
            &mut a,
            "comment_add",
            json!({ "doc": doc, "page": 1, "type": "note", "at": [20 + 40 * i, 20], "contents": format!("by {who}"), "author": who }),
        );
    }
    ok(&mut a, "doc_save", json!({ "doc": doc, "path": name }));
}

fn comments(a: &mut Automation, doc: u64) -> usize {
    ok(a, "comment_list", json!({ "doc": doc }))["comments"].as_array().unwrap().len()
}

#[test]
fn copies_are_previewed_merged_once_and_undone_together() {
    let dir = folder("flow");
    reviewed(&dir, "plan.pdf", "ana.pdf", &["Ana", "Ana"]);
    reviewed(&dir, "plan.pdf", "ben.pdf", &["Ben"]);
    let mut a = auto(&dir);
    let doc = open(&mut a, "plan.pdf");
    let request = |preview: bool| json!({ "doc": doc, "paths": ["ana.pdf", "ben.pdf"], "colors": true, "preview": preview });
    let seen = ok(&mut a, "comments_merge", request(true));
    assert_eq!((seen["added"].as_u64(), seen["preview"].as_bool()), (Some(3), Some(true)), "{seen}");
    assert_eq!(seen["copies"][0]["people"][0]["author"], "Ana");
    assert_eq!(seen["copies"][0]["people"][0]["markups"], 2);
    assert_eq!(comments(&mut a, doc), 0, "a preview changes nothing");
    let done = ok(&mut a, "comments_merge", request(false));
    assert_eq!((&done["added"], &done["copies"], &done["colors"]), (&seen["added"], &seen["copies"], &seen["colors"]));
    let colours: Vec<_> = done["colors"].as_array().unwrap().iter().map(|c| c["color"].as_str().unwrap().to_owned()).collect();
    assert!(colours.len() == 2 && colours[0] != colours[1], "{colours:?}");
    let again = ok(&mut a, "comments_merge", request(false));
    assert_eq!((again["added"].as_u64(), again["duplicates"].as_u64()), (Some(0), Some(3)));
    ok(&mut a, "doc_save", json!({ "doc": doc, "path": "merged.pdf" }));
    ok(&mut a, "edit_undo", json!({ "doc": doc }));
    assert_eq!(comments(&mut a, doc), 0);
    let saved = open(&mut a, "merged.pdf");
    assert_eq!(comments(&mut a, saved), 3);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_open_copy_with_other_pages_waits_for_a_decision() {
    let dir = folder("differs");
    let mut a = auto(&dir);
    let doc = open(&mut a, "plan.pdf");
    let other = open(&mut a, "two.pdf");
    for page in [1, 2] {
        ok(&mut a, "comment_add", json!({ "doc": other, "page": page, "type": "note", "at": [20, 20], "contents": "x", "author": "Ana" }));
    }
    let held = ok(&mut a, "comments_merge", json!({ "doc": doc, "others": [other] }));
    assert_eq!((held["added"].as_u64(), held["copies"][0]["status"].as_str()), (Some(0), Some("held_back")), "{held}");
    assert_eq!(held["copies"][0]["differs"]["pages"], 2);
    let done = ok(&mut a, "comments_merge", json!({ "doc": doc, "others": [other], "include_different": true }));
    assert_eq!((done["added"].as_u64(), done["refused"].as_u64()), (Some(1), Some(1)), "{done}");
    assert_eq!(done["refused_comments"][0]["page"], 2);
    assert!(done["refused_comments"][0]["reason"].as_str().is_some_and(|r| !r.is_empty()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_damaged_or_wrong_copy_and_a_broken_signature_are_told() {
    let dir = folder("doubts");
    let text = |words: &str| {
        let content = format!("BT /F1 12 Tf 20 100 Td ({words}) Tj ET");
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 400 300] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> /Annots [6 0 R 7 0 R] >>")
            .obj(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()))
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
            .obj("<< /Type /Annot /Subtype /Text /T (Ana) /Contents (first) /Rect [20 20 40 40] >>")
            .obj("<< /Type /Annot /Subtype /Text /T (Ben) /Contents (last) /Rect [60 20 80 40] >>")
            .build()
    };
    let plan = text("A-101 ground floor plan");
    std::fs::write(dir.join("a101.pdf"), &plan).unwrap();
    std::fs::write(dir.join("other.pdf"), text("E-201 lighting layout level two").as_slice()).unwrap();
    let last = plan.windows(7).position(|w| w == b"7 0 obj").unwrap();
    std::fs::write(dir.join("cut.pdf"), &plan[..last]).unwrap();
    let mut a = auto(&dir);
    let doc = open(&mut a, "a101.pdf");
    let seen = ok(&mut a, "comments_merge", json!({ "doc": doc, "paths": ["a101.pdf", "other.pdf", "cut.pdf"], "preview": true }));
    let copies = &seen["copies"];
    assert!(copies[0].get("damaged").is_none() && copies[0].get("other_text").is_none(), "{seen}");
    assert_eq!(copies[1]["other_text"], json!([1]));
    assert_eq!((copies[2]["damaged"].as_bool(), seen["refused"].as_u64()), (Some(true), Some(1)), "{seen}");
    assert_eq!(seen["breaks_signature"], json!(false));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pages_that_look_reordered_are_named() {
    let dir = folder("reordered");
    let set = |kids: &str| {
        let words = |w: &str| format!("<< /Length {} >>\nstream\nBT /F1 12 Tf 20 100 Td ({w}) Tj ET\nendstream", w.len() + 31);
        let page = |content: usize, note: usize| {
            format!("<< /Type /Page /Parent 2 0 R /Contents {content} 0 R /Resources << /Font << /F1 9 0 R >> >> /Annots [{note} 0 R] >>")
        };
        let note = |who: &str| format!("<< /Type /Annot /Subtype /Text /T ({who}) /Contents (by {who}) /Rect [20 20 40 40] >>");
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj(format!("<< /Type /Pages /Kids [{kids}] /Count 2 /MediaBox [0 0 400 300] >>"))
            .obj(page(5, 7))
            .obj(page(6, 8))
            .obj(words("A-101 ground floor plan"))
            .obj(words("A-109 roof drainage layout"))
            .obj(note("Ana"))
            .obj(note("Ben"))
            .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
            .build()
    };
    std::fs::write(dir.join("set.pdf"), set("3 0 R 4 0 R")).unwrap();
    std::fs::write(dir.join("turned.pdf"), set("4 0 R 3 0 R")).unwrap();
    let mut a = auto(&dir);
    let doc = open(&mut a, "set.pdf");
    let seen = ok(&mut a, "comments_merge", json!({ "doc": doc, "paths": ["set.pdf", "turned.pdf"], "preview": true }));
    assert!(seen["copies"][0].get("looks_reordered").is_none(), "{seen}");
    assert_eq!(seen["copies"][1]["looks_reordered"], json!([1, 2]), "{seen}");
    assert!(seen["copies"][1].get("other_text").is_none(), "{seen}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_cannot_be_merged_is_said() {
    let dir = folder("refuses");
    std::fs::write(dir.join("junk.pdf"), b"no pdf").unwrap();
    reviewed(&dir, "plan.pdf", "ana.pdf", &["Ana"]);
    let mut a = auto(&dir);
    let doc = open(&mut a, "plan.pdf");
    let mixed = ok(&mut a, "comments_merge", json!({ "doc": doc, "paths": ["junk.pdf", "ana.pdf"] }));
    assert_eq!((mixed["copies"][0]["status"].as_str(), mixed["added"].as_u64()), (Some("unusable"), Some(1)), "{mixed}");
    for bad in [
        json!({ "doc": doc }),
        json!({ "doc": doc, "others": [doc] }),
        json!({ "doc": doc, "others": [999] }),
        json!({ "doc": doc, "paths": ["missing.pdf"] }),
        json!({ "doc": doc, "paths": ["ana.pdf"], "passwords": [] }),
        json!({ "doc": doc, "paths": vec!["ana.pdf"; 51] }),
    ] {
        assert!(a.call("comments_merge", &bad).is_err(), "{bad}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
