//! Company stamps through the tools: the company's set, stamps of words, and stamp set files.

use std::path::{Path, PathBuf};

use pdfcraft_automation::{Automation, Content, ToolError};
use serde_json::{Value, json};

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-company-stamps-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let png = super::automation::encode_png(60, 20, craft_image_codecs::ChannelLayout::Rgb, vec![90; 60 * 20 * 3]);
    std::fs::write(dir.join("logo.png"), png).unwrap();
    dir
}

fn auto(dir: &Path) -> (Automation, u64) {
    let mut a = Automation::new().with_root(dir).unwrap().with_clock(|| 1_700_000_000);
    let doc = ok(&mut a, "doc_create", json!({ "from": "blank", "pages": 1 }))["doc"].as_u64().unwrap();
    (a, doc)
}

/// `far.json`, a set whose one stamp, a picture named "logo", claims the last page a number can hold.
pub(crate) fn far_page_set(a: &mut Automation, dir: &Path) {
    let png = super::automation::encode_png(4, 4, craft_image_codecs::ChannelLayout::Rgb, vec![90; 4 * 4 * 3]);
    std::fs::write(dir.join("logo.png"), png).unwrap();
    ok(a, "stamp_set_save", json!({ "out": "far.json", "stamps": [{ "path": "logo.png" }] }));
    let mut set: Value = serde_json::from_slice(&std::fs::read(dir.join("far.json")).unwrap()).unwrap();
    set["stamps"][0]["page"] = json!(usize::MAX);
    std::fs::write(dir.join("far.json"), set.to_string()).unwrap();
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

fn text(a: &mut Automation, doc: u64) -> String {
    ok(a, "text_extract", json!({ "doc": doc })).to_string()
}

#[test]
fn the_company_stamps_are_placed_signed_and_undone_in_one_step() {
    let dir = workdir("group");
    let (mut a, doc) = auto(&dir);
    for (i, stamp) in ["approved", "approved with comments", "revise and resubmit", "for information", "superseded", "draft", "received", "paid"]
        .into_iter()
        .enumerate()
    {
        let at = [200, 60 + 60 * i];
        ok(
            &mut a,
            "comment_add",
            json!({ "doc": doc, "page": 1, "type": "stamp", "stamp": stamp, "stamp_group": "trilogy", "at": at, "author": "Zoë Müller" }),
        );
        let text = text(&mut a, doc);
        assert!(text.contains(&stamp.to_uppercase()), "{stamp}: {text}");
        assert_eq!(text.matches("By Zoë Müller at 10:13 pm, 14 Nov 2023").count(), i + 1, "{stamp} is signed: {text}");
    }
    assert_eq!(ok(&mut a, "edit_undo", json!({ "doc": doc }))["undone"], "Add stamp");
    assert_eq!(ok(&mut a, "comment_list", json!({ "doc": doc }))["count"], 7);
    for bad in [json!({ "stamp": "witness", "stamp_group": "trilogy" }), json!({ "stamp": "draft", "stamp_group": "someone" })] {
        let mut args = json!({ "doc": doc, "page": 1, "type": "stamp", "at": [10, 10] });
        args.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(matches!(a.call("comment_add", &args), Err(ToolError::InvalidArgs(_))), "{args}");
    }
}

#[test]
fn a_stamp_of_words_adds_only_the_parts_asked_for() {
    let dir = workdir("words");
    let (mut a, doc) = auto(&dir);
    ok(&mut a, "stamp_words", json!({ "doc": doc, "page": 1, "at": [200, 100], "words": "Checked on site", "color": "purple", "author": "Ada" }));
    ok(
        &mut a,
        "stamp_words",
        json!({ "doc": doc, "page": 1, "at": [200, 200], "words": "Cost agreed", "author": "Ada", "show_name": false, "show_time": false }),
    );
    let found = text(&mut a, doc);
    assert!(found.contains("Checked on site") && found.contains("By Ada at 10:13 pm, 14 Nov 2023"), "{found}");
    assert!(found.contains("Cost agreed") && found.matches("Ada").count() == 1, "{found}");
    let out = ok(&mut a, "stamp_words", json!({ "doc": doc, "page": 1, "at": [200, 300], "words": "Płatność", "author": "Łukasz Żak" }));
    assert!(!out.to_string().contains('?'), "nothing to report: {out}");
    let found = text(&mut a, doc);
    assert!(found.contains("Płatność") && found.contains("By Łukasz Żak at"), "printed, and found by search: {found}");
    let out = ok(&mut a, "stamp_words", json!({ "doc": doc, "page": 1, "at": [200, 400], "words": "Checked", "author": "张三" }));
    assert!(out.to_string().contains('张'), "says which letter the stamp can't draw: {out}");
    for bad in [json!({ "words": " " }), json!({ "words": "x".repeat(61) }), json!({ "words": "A", "color": "chartreuse" })] {
        let mut args = json!({ "doc": doc, "page": 1, "at": [10, 10] });
        args.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(matches!(a.call("stamp_words", &args), Err(ToolError::InvalidArgs(_))), "{args}");
    }
    assert_eq!(ok(&mut a, "comment_list", json!({ "doc": doc }))["count"], 4);
}

#[test]
fn a_set_is_saved_merged_listed_and_placed_from() {
    let dir = workdir("set");
    let (mut a, doc) = auto(&dir);
    let checked = json!({ "words": "Checked", "color": "#6A1B9A", "category": "Site" });
    let logo = json!({ "path": "logo.png", "name": "Logo", "line": "Received {date}", "category": "Site" });
    assert_eq!(ok(&mut a, "stamp_set_save", json!({ "out": "one.json", "stamps": [checked, logo, checked] }))["count"], 2);
    let more = json!({ "words": "Hold" });
    assert_eq!(ok(&mut a, "stamp_set_save", json!({ "out": "two.json", "paths": ["one.json", "one.json"], "stamps": [more] }))["count"], 3);
    let list = ok(&mut a, "stamp_set_list", json!({ "path": "two.json" }));
    let names: Vec<&str> = list["stamps"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Checked", "Logo", "Hold"]);
    assert_eq!((&list["stamps"][0]["color"], &list["stamps"][1]["kind"]), (&json!("#6A1B9A"), &json!("picture")));

    for name in ["Checked", "Logo"] {
        ok(&mut a, "stamp_set_place", json!({ "doc": doc, "page": 1, "at": [200, 100], "path": "two.json", "name": name, "author": "Ada" }));
    }
    let found = text(&mut a, doc);
    assert!(found.contains("Checked") && found.contains("Received 14 Nov 2023"), "{found}");
    assert!(matches!(
        a.call("stamp_set_place", &json!({ "doc": doc, "page": 1, "at": [9, 9], "path": "two.json", "name": "Nobody" })),
        Err(ToolError::Failed(_))
    ));
}

#[test]
fn a_bad_set_or_stamp_is_refused_and_writes_nothing() {
    let dir = workdir("bad");
    let (mut a, _) = auto(&dir);
    std::fs::write(dir.join("bad.json"), b"{\"trilogy_stamp_set\":1,\"stamps\":[{").unwrap();
    let Err(ToolError::Failed(why)) = a.call("stamp_set_list", &json!({ "path": "bad.json" })) else { panic!("refused") };
    assert!(why.contains("damaged"), "{why}");
    // A page number no file has: a picture has one page, so it is listed whatever the set says.
    far_page_set(&mut a, &dir);
    let list = ok(&mut a, "stamp_set_list", json!({ "path": "far.json" }));
    assert!(list["stamps"][0]["file_page"].as_u64().unwrap() > 1, "{list}");
    for args in [
        json!({ "out": "x.json" }),
        json!({ "out": "x.json", "stamps": [] }),
        json!({ "out": "x.json", "stamps": [7] }),
        json!({ "out": "x.json", "stamps": [{ "words": "A", "path": "logo.png" }] }),
        json!({ "out": "x.json", "stamps": [{ "words": "A", "colour": "red" }] }),
        json!({ "out": "x.json", "stamps": [{ "path": "bad.json" }] }),
        json!({ "out": "x.json", "stamps": [{ "path": "logo.png", "file_page": i64::MIN, "line": "x".repeat(300) }] }),
        json!({ "out": "x.json", "paths": ["bad.json"], "stamps": [{ "words": "A" }] }),
        json!({ "out": "x.json", "stamps": [{ "path": "../logo.png" }] }),
    ] {
        assert!(a.call("stamp_set_save", &args).is_err(), "{args}");
        assert!(!dir.join("x.json").exists(), "{args}");
    }
}
