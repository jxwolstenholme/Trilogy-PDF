use std::collections::HashSet;
use std::sync::Arc;

use pdfcraft_cos::{Dict, Document, ObjRef, Object, SaveOptions, write_full};

use super::*;

/// A document of `pages` pages, 300 by 400, whose first page has the annotations `annots`. They are
/// objects 10, 11, ...; `more` are the objects after them, and `catalog` goes into the catalog.
fn sheet_of(pages: usize, annots: &[&str], more: &[&str], catalog: &str) -> Document {
    let list = |from: usize, n: usize| (from..from + n).map(|i| format!("{i} 0 R")).collect::<Vec<_>>().join(" ");
    let mut bodies = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} /MediaBox [0 0 300 400] >>", list(3, pages)),
    ];
    for page in 0..pages {
        let own = if page == 0 { list(10, annots.len()) } else { String::new() };
        bodies.push(format!("<< /Type /Page /Parent 2 0 R /Annots [{own}] >>"));
    }
    assert!(bodies.len() <= 9);
    bodies.resize(9, "null".to_owned());
    bodies.extend(annots.iter().chain(more).map(|b| (*b).to_owned()));
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, b) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{b}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", bodies.len() + 1).as_bytes());
    Document::open(Arc::new(out)).expect("opens")
}

fn sheet(annots: &[&str]) -> Document {
    sheet_of(1, annots, &[], "")
}

fn saved(doc: &Document) -> Document {
    Document::open(Arc::new(write_full(doc, &SaveOptions::default()).expect("saves"))).expect("opens again")
}

fn on_page(doc: &Document, page: usize) -> Vec<(ObjRef, Dict)> {
    let (p, _) = walk(doc).expect("pages")[page].clone();
    entries(doc, p).iter().map(|a| (a.as_ref().expect("an object"), doc.dict(a).expect("a dictionary"))).collect()
}

fn said(doc: &Document) -> Vec<String> {
    on_page(doc, 0).iter().filter_map(|(_, d)| super::text(doc, d, b"Contents")).collect()
}

fn find(doc: &Document, contents: &str) -> (ObjRef, Dict) {
    on_page(doc, 0)
        .into_iter()
        .find(|(_, d)| super::text(doc, d, b"Contents").as_deref() == Some(contents))
        .unwrap_or_else(|| panic!("no comment {contents:?}"))
}

/// Added, duplicates, edited and refused of a whole merge, after checking that each person's add up
/// and that `copy`'s comments are all in them, a group as one.
fn counts(merged: &Merged, copy: &Document) -> (usize, usize, usize, usize) {
    let all = read_all(copy, &walk(copy).expect("pages")).items.iter().filter(|i| !i.member).count();
    let sum = |f: fn(&Person) -> usize| merged.people.iter().map(f).sum::<usize>();
    for p in &merged.people {
        assert_eq!(p.markups, p.added + p.duplicates + p.refused, "{p:?}");
    }
    assert_eq!(sum(|p| p.markups), all);
    assert_eq!(sum(|p| p.added), merged.added.iter().filter(|a| !a.part).count());
    assert_eq!(sum(|p| p.edited), merged.edited.len());
    assert_eq!(sum(|p| p.refused), merged.refused.len());
    (sum(|p| p.added), sum(|p| p.duplicates), sum(|p| p.edited), sum(|p| p.refused))
}

fn merge(dst: &mut Document, copy: &Document) -> (usize, usize, usize, usize) {
    let merged = merge_comments(dst, copy).expect("merges");
    counts(&merged, copy)
}

mod circulate;

const CLOUD: &str = "<< /Type /Annot /Subtype /Polygon /NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa) /T (Ana) /Contents (move this wall) /M (D:20260301100000Z) /CreationDate (D:20260301090000Z) /Rect [10 10 90 90] /Vertices [20 20 80 20 80 80 20 80] /C [1 0 0] /BE << /S /C /I 1 >> >>";
const NOTE: &str = "<< /Type /Annot /Subtype /Text /NM (6f0c5a6e-0002-4b6e-9a51-aaaaaaaaaaaa) /T (Ben) /Contents (check level) /M (D:20260302100000Z) /Rect [100 100 120 120] /C [1 1 0] >>";
const REPLY: &str = "<< /Type /Annot /Subtype /Text /NM (6f0c5a6e-0003-4b6e-9a51-aaaaaaaaaaaa) /T (Ana) /Contents (agreed) /M (D:20260303100000Z) /Rect [10 10 90 90] /IRT 10 0 R >>";
const STATUS: &str = "<< /Type /Annot /Subtype /Text /NM (6f0c5a6e-0004-4b6e-9a51-aaaaaaaaaaaa) /T (Ben) /State (Accepted) /StateModel (Review) /Contents (Accepted set by Ben) /Rect [10 10 90 90] /IRT 10 0 R >>";

#[test]
fn a_copy_gives_what_is_new_with_its_author_date_colour_replies_and_statuses() {
    let mut dst = sheet(&[]);
    let copy = sheet(&[CLOUD, NOTE, REPLY, STATUS]);
    assert_eq!(merge(&mut dst, &copy), (4, 0, 0, 0));
    let dst = saved(&dst);
    let (cloud, d) = find(&dst, "move this wall");
    for key in [b"T".as_slice(), b"M", b"CreationDate", b"NM", b"C", b"Vertices", b"BE", b"Rect"] {
        assert_eq!(d.get(key), find(&copy, "move this wall").1.get(key), "{}", String::from_utf8_lossy(key));
    }
    for answer in ["agreed", "Accepted set by Ben"] {
        assert_eq!(find(&dst, answer).1.reference(b"IRT"), Some(cloud));
    }
}

#[test]
fn merging_the_same_copy_again_adds_nothing() {
    let copy = sheet(&[CLOUD, NOTE, REPLY, STATUS]);
    let mut dst = sheet(&[CLOUD]);
    assert_eq!(merge(&mut dst, &copy), (3, 1, 0, 0));
    let mut dst = saved(&dst);
    assert_eq!(merge(&mut dst, &copy), (0, 4, 0, 0));
    assert_eq!(on_page(&dst, 0).len(), 4);
}

#[test]
fn a_comment_edited_in_the_copy_is_added_beside_the_one_here_and_only_once() {
    let mut dst = sheet(&[CLOUD]);
    let copy = sheet(&[&CLOUD.replace("move this wall", "move this wall 300 mm"), REPLY]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (2, 0, 1, 0));
    assert_eq!(merged.edited[0].text, "move this wall 300 mm");
    assert_eq!(merged.edited[0].author, "Ana");
    let mut dst = saved(&dst);
    let (old, new) = (find(&dst, "move this wall"), find(&dst, "move this wall 300 mm"));
    assert_ne!(old.1.get(b"NM"), new.1.get(b"NM"), "two comments of one name can't be told apart");
    assert_eq!(find(&dst, "agreed").1.reference(b"IRT"), Some(new.0), "the reply was to the edited one");
    assert_eq!(merge(&mut dst, &copy), (0, 2, 0, 0));
}

#[test]
fn any_change_a_person_can_see_is_an_edit() {
    let changes = [
        ("/C [1 0 0]", "/C [0 0 1]"),
        ("[20 20 80 20 80 80 20 80]", "[20 20 80 20 80 85 20 80]"),
        ("/BE << /S /C /I 1 >>", "/CA 0.5"),
        ("/T (Ana)", "/T (Ana) /BS << /W 4 >>"),
        ("/T (Ana)", "/T (Ana) /IC [0 1 0]"),
        ("/T (Ana)", "/T (Ana) /Subj (Scope)"),
        ("/T (Ana)", "/T (Ana) /PCMeasureDepth 3"),
    ];
    for (from, to) in changes {
        let copy = sheet(&[&CLOUD.replace(from, to)]);
        assert_eq!(merge(&mut sheet(&[CLOUD]), &copy), (1, 0, 1, 0), "{from} to {to}");
    }
}

#[test]
fn what_another_program_rewrites_without_changing_the_comment_is_no_edit() {
    let rewritten = [
        CLOUD.replace("/Rect [10 10 90 90]", "/Rect [8 8 92.5 92]"),
        CLOUD.replace("[20 20 80 20 80 80 20 80]", "[20.001 20 80 20.0 80 79.999 20 80]"),
        CLOUD.replace("/C [1 0 0]", "/C [0.998 0 0] /CA 1 /F 4 /Border [0 0 1]"),
        CLOUD.replace("/M (D:20260301100000Z)", "/M (D:20260401100000Z)"),
        CLOUD.replace("(move this wall)", "<FEFF006D006F007600650020007400680069007300200077 0061006C006C>"),
        CLOUD.replace("/T (Ana)", "/T (Ana) /RC (<body>move this wall</body>)"),
        // Its name dropped, or given anew.
        CLOUD.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", ""),
        CLOUD.replace("6f0c5a6e-0001", "11111111-9999"),
    ];
    for copy in rewritten {
        assert_eq!(merge(&mut sheet(&[CLOUD]), &sheet(&[&copy])), (0, 1, 0, 0), "{copy}");
    }
}

#[test]
fn without_names_the_content_and_the_time_it_was_made_tell() {
    let nameless = |s: &str| s.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "");
    let edited = nameless(CLOUD).replace("this wall", "this door");
    let copy = sheet(&[&edited]);
    let mut dst = sheet(&[&nameless(CLOUD)]);
    assert_eq!(merge(&mut dst, &copy), (1, 0, 1, 0));
    assert_eq!(merge(&mut saved(&dst), &copy), (0, 1, 0, 0));
}

#[test]
fn as_many_equal_comments_as_the_copy_has_are_there_afterwards() {
    // Two ticks at one place, with no name: neither is lost, and none is added twice.
    let tick = "<< /Type /Annot /Subtype /Text /T (Ben) /Contents (ok) /Rect [50 50 70 70] >>";
    let copy = sheet(&[tick, tick, tick]);
    let mut dst = sheet(&[tick]);
    assert_eq!(merge(&mut dst, &copy), (2, 1, 0, 0));
    assert_eq!(merge(&mut saved(&dst), &copy), (0, 3, 0, 0));
}

#[test]
fn comments_that_share_one_name_are_all_kept() {
    let repeated: Vec<String> = (0..4)
        .map(|i| format!("<< /Type /Annot /Subtype /Square /NM (1) /T (Ana) /Contents (box {i}) /Rect [{0} 10 {1} 30] >>", i * 40, i * 40 + 20))
        .collect();
    let copy = sheet(&repeated.iter().map(String::as_str).collect::<Vec<_>>());
    // Here `1` names something else altogether.
    let other = "<< /Type /Annot /Subtype /Text /NM (1) /T (Cat) /Contents (mine) /Rect [200 200 220 220] >>";
    let mut dst = sheet(&[other]);
    assert_eq!(merge(&mut dst, &copy), (4, 0, 0, 0));
    let mut dst = saved(&dst);
    assert_eq!(said(&dst), ["mine", "box 0", "box 1", "box 2", "box 3"]);
    let names: HashSet<String> = on_page(&dst, 0).iter().filter_map(|(_, d)| super::text(&dst, d, b"NM")).collect();
    assert_eq!(names.len(), 5, "each has a name of its own: {names:?}");
    assert_eq!(merge(&mut dst, &copy), (0, 4, 0, 0));
}

#[test]
fn a_short_name_used_for_two_different_comments_is_no_edit() {
    let here = "<< /Type /Annot /Subtype /Square /NM (7) /T (Ana) /Contents (a) /Rect [0 0 10 10] >>";
    let there = "<< /Type /Annot /Subtype /Circle /NM (7) /T (Ben) /Contents (b) /Rect [50 50 90 90] >>";
    let mut dst = sheet(&[here]);
    assert_eq!(merge(&mut dst, &sheet(&[there])), (1, 0, 0, 0));
}

#[test]
fn a_reply_reaches_the_comment_that_was_here_already() {
    let mut dst = sheet(&[NOTE, CLOUD]);
    assert_eq!(merge(&mut dst, &sheet(&[CLOUD, REPLY, STATUS])), (2, 1, 0, 0));
    let cloud = find(&dst, "move this wall").0;
    assert_eq!(find(&dst, "agreed").1.reference(b"IRT"), Some(cloud));
    assert_eq!(find(&dst, "Accepted set by Ben").1.reference(b"IRT"), Some(cloud));
}

#[test]
fn the_same_words_in_reply_to_another_comment_are_another_reply() {
    let nameless = |parent: usize| format!("<< /Type /Annot /Subtype /Text /T (Ana) /Contents (agreed) /Rect [10 10 30 30] /IRT {parent} 0 R >>");
    let mut dst = sheet(&[CLOUD, NOTE, &nameless(10)]);
    let copy = sheet(&[CLOUD, NOTE, &nameless(11)]);
    assert_eq!(merge(&mut dst, &copy), (1, 2, 0, 0));
}

#[test]
fn a_reply_to_something_that_is_not_there_becomes_a_comment_and_a_status_is_refused() {
    let copy = sheet_of(1, &["null", REPLY, STATUS], &[], "");
    let mut dst = sheet(&[]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 1));
    assert_eq!(merged.refused[0].1, Refusal::AnswersNothing);
    assert!(!find(&dst, "agreed").1.contains(b"IRT"));
    assert_eq!(merge(&mut saved(&dst), &copy), (0, 1, 0, 1));
}

#[test]
fn comments_past_the_last_page_and_of_kinds_that_do_not_travel_are_refused_by_name() {
    let redact = "<< /Type /Annot /Subtype /Redact /T (Ana) /Contents (hide) /Rect [0 0 10 10] >>";
    let broken = "<< /Type /Annot /T (Ben) /Contents (what am I) /Rect [0 0 10 10] >>";
    let mut copy = sheet_of(2, &[NOTE, redact, broken], &[], "");
    // The cloud is on the copy's second page.
    let cloud = copy.add(find(&sheet(&[CLOUD]), "move this wall").1);
    let second = walk(&copy).expect("pages")[1].0;
    copy.update_dict(second, |p| p.set(b"Annots".to_vec(), Object::Array(vec![Object::Ref(cloud)]))).expect("sets");
    let merged = merge_comments(&mut sheet(&[]), &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 3));
    let why = |text: &str| merged.refused.iter().find(|(l, _)| l.text == text).map(|(l, r)| (l.page, r.clone())).expect("listed");
    assert_eq!(why("move this wall"), (1, Refusal::NoSuchPage));
    assert_eq!(why("hide"), (0, Refusal::Kind));
    assert!(matches!(why("what am I"), (0, Refusal::Unreadable(_))));
}

#[test]
fn a_comment_that_cannot_be_copied_is_refused_and_the_others_come() {
    // Nested past what a copy follows.
    let mut copy = sheet(&["<< /Type /Annot /Subtype /Square /T (Ana) /Contents (deep) /Rect [0 0 9 9] >>", NOTE]);
    let deep = (0..300).fold(Object::Null, |inner, _| Object::Array(vec![inner]));
    copy.update_dict(on_page(&copy, 0)[0].0, |d| d.set(b"Extra".to_vec(), deep)).expect("sets");
    let mut dst = sheet(&[]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 1));
    assert!(matches!(merged.refused[0].1, Refusal::Unreadable(_)));
    assert_eq!(said(&saved(&dst)), ["check level"]);
}

#[test]
fn a_comment_too_damaged_to_read_is_counted_as_refused() {
    let copy = sheet(&["<< /Type /Annot /Subtype /Square /Contents (cut", NOTE]);
    let merged = merge_comments(&mut sheet(&[]), &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 1));
    assert!(matches!(merged.refused[0].1, Refusal::Unreadable(_)));
}

const LAYERED: &str = "<< /Type /Annot /Subtype /Square /NM (layered-1111-2222) /T (Ana) /Contents (on a layer) /Rect [0 0 50 50] /OC 11 0 R >>";
const LAYERS: &str = "/OCProperties << /OCGs [11 0 R] /D << /Order [11 0 R] >> >>";

#[test]
fn layers_of_one_name_become_one_and_others_come_along() {
    let layered = |name: &str| sheet_of(1, &[LAYERED], &[&format!("<< /Type /OCG /Name ({name}) >>")], LAYERS);
    let own = "<< /Type /Annot /Subtype /Circle /NM (mine-1111-2222) /T (Ben) /Contents (mine) /Rect [0 0 50 50] /OC 11 0 R >>";
    let mut dst = sheet_of(1, &[own], &["<< /Type /OCG /Name (Structure) >>"], LAYERS);
    assert_eq!(merge(&mut dst, &layered("Structure")), (1, 0, 0, 0));
    assert_eq!(find(&dst, "on a layer").1.get(b"OC"), find(&dst, "mine").1.get(b"OC"));
    assert_eq!(layers(&saved(&dst)).len(), 1);

    let mut dst = sheet_of(1, &[own], &["<< /Type /OCG /Name (Structure) >>"], LAYERS);
    let merged = merge_comments(&mut dst, &layered("Services")).expect("merges");
    assert_eq!(merged.hidden, 0);
    let dst = saved(&dst);
    let both = layers(&dst);
    assert_eq!(both.len(), 2);
    assert_eq!(find(&dst, "on a layer").1.reference(b"OC"), both.get("Services").copied());
}

#[test]
fn what_lands_out_of_sight_is_counted() {
    let hidden = LAYERS.replace("/D <<", "/D << /OFF [11 0 R]");
    let own = LAYERED.replace("(on a layer)", "(mine)").replace("layered-1111", "mine-1111");
    let mut dst = sheet_of(1, &[&own], &["<< /Type /OCG /Name (Structure) >>"], &hidden);
    let copy = sheet_of(1, &[LAYERED], &["<< /Type /OCG /Name (Structure) >>"], LAYERS);
    assert_eq!(merge_comments(&mut dst, &copy).expect("merges").hidden, 1);
    let away = sheet(&[&NOTE.replace("[100 100 120 120]", "[900 900 920 920]")]);
    assert_eq!(merge_comments(&mut dst, &away).expect("merges").off_page, 1);
}

#[test]
fn a_group_goes_as_one_and_belongs_to_whoever_its_first_is_by() {
    let part = "<< /Type /Annot /Subtype /Square /NM (part-1111-2222-3333) /Contents (part) /Rect [20 20 40 40] /IRT 10 0 R /RT /Group >>";
    let copy = sheet(&[CLOUD, part]);
    let mut dst = sheet(&[]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 0));
    assert_eq!(merged.people.len(), 1);
    assert_eq!((merged.people[0].markups, merged.people[0].replies), (1, 0), "one comment, as in the Comments panel");
    assert_eq!(merged.added.len(), 2, "both its parts are here");
    assert_eq!(find(&dst, "part").1.name(b"RT"), Some(b"Group".as_slice()));
    let mut dst = saved(&dst);
    assert_eq!(merge(&mut dst, &copy), (0, 1, 0, 0));
    // One part moved: the group is another version, and comes whole.
    let moved = sheet(&[CLOUD, &part.replace("[20 20 40 40]", "[25 20 45 40]")]);
    assert_eq!(merge(&mut dst, &moved), (1, 0, 1, 0));
    assert_eq!(merge(&mut saved(&dst), &moved), (0, 1, 0, 0));
}

#[test]
fn links_form_fields_and_actions_are_left_alone() {
    let link = "<< /Type /Annot /Subtype /Link /Contents (link) /Rect [0 0 10 10] >>";
    let field = "<< /Type /Annot /Subtype /Widget /FT /Sig /T (Signature) /Rect [0 0 10 10] >>";
    let acting = NOTE.replace("/T (Ben)", "/T (Ben) /A << /S /JavaScript /JS (app.alert\\(1\\)) >>");
    let copy = sheet(&[link, field, &acting]);
    let mut dst = sheet(&[link, field]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 0));
    assert_eq!(merged.actions_dropped, 1);
    assert_eq!(on_page(&dst, 0).len(), 3);
    assert!(!find(&dst, "check level").1.contains(b"A"));
}

/// Give what `merged` added to `doc` the colour of its person, as a merge with colours does.
fn colour(doc: &mut Document, merged: &Merged, colours: [[f64; 3]; 2]) {
    for (n, added) in merged.added.iter().filter(|a| !a.reply).enumerate() {
        let was = doc.dict(&Object::Ref(added.object)).expect("a dictionary");
        let colour = colours[n % 2];
        doc.update_dict(added.object, |d| d.set(b"C".to_vec(), Object::Array(colour.map(Object::Real).to_vec()))).expect("sets");
        note_colour(doc, added.object, colour, &was).expect("notes");
    }
}

/// `onto` with `copy` merged into it and given `colours`, saved and opened again.
fn coloured(onto: &Document, copy: &Document, colours: [[f64; 3]; 2]) -> Document {
    let mut dst = onto.clone();
    let merged = merge_comments(&mut dst, copy).expect("merges");
    colour(&mut dst, &merged, colours);
    saved(&dst)
}

const COOL: [[f64; 3]; 2] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
const WARM: [[f64; 3]; 2] = [[1.0, 0.5, 0.0], [1.0, 0.0, 1.0]];

#[test]
fn recoloured_here_a_comment_is_still_the_same() {
    let copy = sheet(&[CLOUD, NOTE]);
    let mut dst = coloured(&sheet(&[]), &copy, COOL);
    assert_eq!(given_colours(&dst), [("Ana".to_owned(), COOL[0]), ("Ben".to_owned(), COOL[1])]);
    assert_eq!(merge(&mut dst, &copy), (0, 2, 0, 0));
}

#[test]
fn recoloured_in_the_copy_or_on_both_sides_a_comment_is_still_the_same() {
    let part = "<< /Type /Annot /Subtype /Square /Contents (part) /Rect [20 20 40 40] /C [1 0 0] /IRT 10 0 R /RT /Group >>";
    let nameless = |s: &str| s.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "").replace("/NM (6f0c5a6e-0002-4b6e-9a51-aaaaaaaaaaaa)", "");
    for copy in [sheet(&[CLOUD, NOTE, REPLY]), sheet(&[CLOUD, part, NOTE]), sheet(&[&nameless(CLOUD), &nameless(NOTE)])] {
        let mut plain = sheet(&[]);
        let all = merge(&mut plain, &copy).0;
        let (cool, warm) = (coloured(&sheet(&[]), &copy, COOL), coloured(&sheet(&[]), &copy, WARM));
        for (onto, what) in [(&saved(&plain), "a plain merge"), (&copy, "the copy itself"), (&warm, "a merge in other colours")] {
            assert_eq!(merge(&mut onto.clone(), &cool), (0, all, 0, 0), "a coloured merge into {what}");
        }
        // Through a third drawing, with and without colours there.
        let (mut third, again) = (sheet(&[]), coloured(&sheet(&[]), &cool, WARM));
        assert_eq!(merge(&mut third, &cool), (all, 0, 0, 0));
        assert_eq!(merge(&mut saved(&third), &copy), (0, all, 0, 0));
        assert_eq!(merge(&mut again.clone(), &copy), (0, all, 0, 0));
    }
}

#[test]
fn a_change_made_in_a_copy_after_a_coloured_merge_is_an_edit() {
    let text = "<< /Type /Annot /Subtype /FreeText /NM (6f0c5a6e-0005-4b6e-9a51-aaaaaaaaaaaa) /T (Ana) /Contents (see note) /M (D:20260301100000Z) /Rect [10 10 90 40] /DA (/Helv 12 Tf 1 0 0 rg) /RC (<p>see note</p>) >>";
    let changes = [
        (CLOUD, "/C [1 0 0]", "/C [0 0.6 0]"),
        (CLOUD, "/C [1 0 0]", "/C [1 0 0] /IC [1 1 0]"),
        (CLOUD, "/C [1 0 0]", "/C [1 0 0] /CA 0.4"),
        (text, "<p>see note</p>", "<p><b>see</b> note</p>"),
        (text, "/Rect [10 10 90 40]", "/Rect [10 10 90 40] /Rotate 90"),
        (text, "/Rect [10 10 90 40]", "/Rect [10 10 90 40] /RD [8 0 0 0]"),
    ];
    for (comment, from, to) in changes {
        let (before, after) = (sheet(&[comment]), sheet(&[&comment.replace(from, to)]));
        for mut dst in [before.clone(), coloured(&sheet(&[]), &before, COOL)] {
            assert_eq!(merge(&mut dst, &after), (1, 0, 1, 0), "{to}");
            assert_eq!(merge(&mut saved(&dst), &after), (0, 1, 0, 0), "{to}, again");
        }
        // The same change, made in the coloured drawing: it comes back as an edit.
        let mut back = coloured(&sheet(&[]), &before, COOL);
        let (at, _) = on_page(&back, 0)[0].clone();
        let changed = on_page(&after, 0)[0].1.clone();
        back.update_dict(at, |d| {
            for key in [b"C".as_slice(), b"IC", b"CA", b"RC", b"Rotate", b"RD"] {
                if let Some(v) = changed.get(key) {
                    d.set(key.to_vec(), v.clone());
                }
            }
        })
        .expect("sets");
        assert_eq!(merge(&mut before.clone(), &saved(&back)), (1, 0, 1, 0), "{to}, made after colouring");
    }
}

#[test]
fn a_turned_text_box_reads_the_same_however_its_turn_is_written() {
    let text = |turn: &str| {
        sheet(&[&format!("<< /Type /Annot /Subtype /FreeText /NM (6f0c5a6e-0005-4b6e) /T (Ana) /Contents (a) /Rect [10 10 90 40] {turn} >>")])
    };
    for (a, b) in [("", "/Rotate 0 /RD [0 0 0 0]"), ("/Rotate 270", "/Rotate -90")] {
        assert_eq!(merge(&mut text(a), &text(b)), (0, 1, 0, 0), "{a} and {b}");
    }
}

#[test]
fn a_merged_comment_changed_here_is_not_brought_in_again() {
    for copy in [sheet(&[CLOUD]), coloured(&sheet(&[]), &sheet(&[CLOUD]), COOL)] {
        for colours in [None, Some(WARM)] {
            let mut dst = sheet(&[]);
            let merged = merge_comments(&mut dst, &copy).expect("merges");
            if let Some(colours) = colours {
                colour(&mut dst, &merged, colours);
            }
            dst.update_dict(merged.added[0].object, |d| d.set(b"Contents".to_vec(), PdfString::text("done"))).expect("sets");
            assert_eq!(merge(&mut saved(&dst), &copy), (0, 1, 0, 0), "the copy says nothing new");
        }
    }
}

#[test]
fn a_reply_to_a_redaction_mark_comes_once_as_a_comment_of_its_own() {
    let redact = "<< /Type /Annot /Subtype /Redact /T (Ana) /Contents (hide) /Rect [0 0 10 10] >>";
    let reply = "<< /Type /Annot /Subtype /Text /T (Ben) /Contents (why) /Rect [900 900 920 920] /C [1 1 0] /IRT 10 0 R >>";
    let copy = sheet(&[redact, reply]);
    let mut dst = sheet(&[]);
    let merged = merge_comments(&mut dst, &copy).expect("merges");
    assert_eq!(counts(&merged, &copy), (1, 0, 0, 1));
    assert!(!merged.added[0].reply, "it answers nothing here, so it is coloured like any comment");
    assert_eq!(merged.off_page, 1);
    for _ in 0..2 {
        assert_eq!(merge(&mut dst, &copy), (0, 1, 0, 1));
        dst = saved(&dst);
    }
    // Here the mark is there too, and its reply with it.
    assert_eq!(merge(&mut copy.clone(), &copy), (0, 1, 0, 1));
    // Grouped with the mark, it is still a comment that has to be counted.
    let part = reply.replace("/IRT 10 0 R", "/IRT 10 0 R /RT /Group");
    let copy = sheet(&[redact, &part]);
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &copy), (1, 0, 0, 1));
    assert_eq!(merge(&mut dst, &copy), (0, 1, 0, 1));
}

#[test]
fn comments_that_a_damaged_copy_lost_are_counted_and_the_damage_is_told() {
    let whole = sheet(&[CLOUD, NOTE, REPLY]);
    assert!(!survey(&sheet(&[]), &whole).expect("surveys").damaged);
    let bytes = whole.bytes().to_vec();
    let find = |text: &[u8]| bytes.windows(text.len()).position(|w| w == text).expect("is there");
    // The end of the file is gone, with two of the three comments its page still lists.
    let cut = Document::open(Arc::new(bytes[..find(b"11 0 obj")].to_vec())).expect("opens");
    assert!(survey(&sheet(&[]), &cut).expect("surveys").damaged);
    let merged = merge_comments(&mut sheet(&[]), &cut).expect("merges");
    assert_eq!(counts(&merged, &cut), (1, 0, 0, 2));
    assert!(merged.refused.iter().all(|(_, why)| matches!(why, Refusal::Unreadable(_))));
    // Deleted properly, a comment that is still listed is no loss.
    let deleted = sheet(&[CLOUD, "null"]);
    assert_eq!(merge(&mut sheet(&[]), &deleted), (1, 0, 0, 0));
    // The page's whole list is gone.
    let mut listless = sheet(&[CLOUD]);
    let page = walk(&listless).expect("pages")[0].0;
    listless.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Ref(ObjRef { num: 900, generation: 0 }))).expect("sets");
    assert_eq!(merge(&mut sheet(&[]), &listless).3, 1);
}

#[test]
fn a_pop_up_comes_with_its_comment_but_not_a_second_one() {
    let note = NOTE.replace("/T (Ben)", "/T (Ben) /Popup 11 0 R");
    let popup = "<< /Type /Annot /Subtype /Popup /Parent 10 0 R /Rect [130 100 230 160] >>";
    let copy = sheet(&[&note, popup]);
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &copy), (1, 0, 0, 0));
    let (at, d) = find(&dst, "check level");
    let window = d.reference(b"Popup").expect("a pop-up");
    assert_eq!(dst.get(window).as_dict().and_then(|p| p.reference(b"Parent")), Some(at));
    assert_eq!(merge(&mut dst, &copy), (0, 1, 0, 0));
    assert_eq!(on_page(&dst, 0).len(), 2);
}

#[test]
fn stamps_differ_by_their_picture() {
    let stamp = "<< /Type /Annot /Subtype /Stamp /NM (stamp-1111-2222-3333) /T (Ana) /Rect [0 0 50 50] /AP << /N 11 0 R >> >>";
    let art = |c: &str| format!("<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Length {} >>\nstream\n{c}\nendstream", c.len());
    let a = sheet_of(1, &[stamp], &[&art("0 0 5 5 re f")], "");
    let b = sheet_of(1, &[stamp], &[&art("0 0 9 9 re f")], "");
    assert_eq!(merge(&mut a.clone(), &a), (0, 1, 0, 0));
    assert_eq!(merge(&mut a.clone(), &b), (1, 0, 1, 0));
}

#[test]
fn a_survey_tells_who_said_how_much_and_which_pages_differ() {
    let copy = sheet(&[CLOUD, NOTE, REPLY, STATUS]);
    let look = survey(&sheet(&[]), &copy).expect("surveys");
    assert!(!look.differs());
    let who: Vec<_> = look.people.iter().map(|p| (p.name.as_str(), p.markups, p.replies)).collect();
    assert_eq!(who, [("Ana", 2, 1), ("Ben", 2, 1)]);

    assert!(survey(&sheet_of(2, &[], &[], ""), &copy).expect("surveys").differs());
    let mut wide = copy.clone();
    let page = walk(&wide).expect("pages")[0].0;
    wide.update_dict(page, |p| p.set(b"MediaBox".to_vec(), Object::Array([0, 0, 900, 400].map(Object::Int).to_vec()))).expect("sets");
    assert_eq!(survey(&copy, &wide).expect("surveys").sizes_differ, [0]);
}

#[test]
fn answers_in_a_circle_are_brought_in_once() {
    let a = "<< /Type /Annot /Subtype /Text /T (Ana) /Contents (a) /Rect [0 0 9 9] /IRT 11 0 R >>";
    let b = "<< /Type /Annot /Subtype /Text /T (Ana) /Contents (b) /Rect [0 0 9 9] /IRT 10 0 R >>";
    let alone = "<< /Type /Annot /Subtype /Text /T (Ana) /Contents (c) /Rect [0 0 9 9] /IRT 12 0 R >>";
    let copy = sheet(&[a, b, alone]);
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &copy), (3, 0, 0, 0));
    assert_eq!(on_page(&dst, 0).len(), 3);
}

#[test]
fn thousands_of_equal_comments_merge_in_a_moment() {
    let dot = "<< /Type /Annot /Subtype /Text /NM (1) /T (Ben) /Contents (x) /Rect [50 50 70 70] >>";
    let copy = sheet(&vec![dot; 6000]);
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &copy).0, 6000);
    let (added, there, _, refused) = merge(&mut dst, &copy);
    assert_eq!((added + there, refused), (6000, 0));
}

#[test]
fn an_older_status_in_a_copy_does_not_undo_a_newer_one_here() {
    let status = |name: &str, state: &str, date: &str| {
        STATUS.replace("6f0c5a6e-0004", name).replace("Accepted", state).replace("/T (Ben)", &format!("/T (Ben) /M (D:{date})"))
    };
    let older = status("old-status", "Rejected", "20260301090000Z");
    let newer = status("new-status", "Completed", "20260310090000Z");
    let states = |doc: &Document| -> Vec<String> { on_page(doc, 0).iter().filter_map(|(_, d)| super::text(doc, d, b"State")).collect() };
    let mut dst = sheet(&[CLOUD, &newer]);
    assert_eq!(merge(&mut dst, &sheet(&[CLOUD, &older])), (1, 1, 0, 0));
    assert_eq!(states(&dst), ["Rejected", "Completed"], "the last listed is the one that holds");
    let mut dst = sheet(&[CLOUD, &older]);
    assert_eq!(merge(&mut dst, &sheet(&[CLOUD, &newer])), (1, 1, 0, 0));
    assert_eq!(states(&dst), ["Rejected", "Completed"]);
}

#[test]
fn a_comment_changed_here_and_its_old_version_come_back_as_what_is_here() {
    let nameless = CLOUD.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "");
    for comment in [CLOUD, &nameless] {
        for colours in [false, true] {
            let ana = sheet(&[comment, REPLY]);
            let take = |onto: &Document, copy: &Document| {
                let mut dst = onto.clone();
                let merged = merge_comments(&mut dst, copy).expect("merges");
                if colours {
                    colour(&mut dst, &merged, COOL);
                }
                (counts(&merged, copy), saved(&dst))
            };
            let (_, mut owner) = take(&sheet(&[]), &ana);
            let at = find(&owner, "move this wall").0;
            owner.update_dict(at, |d| d.set(b"Contents".to_vec(), PdfString::text("done"))).expect("sets");
            let answer = REPLY.replace("agreed", "thanks").replace("-0003-", "-0009-");
            let mut extra = find(&sheet(&[comment, &answer]), "thanks").1;
            extra.set(b"IRT".to_vec(), Object::Ref(at));
            let extra = owner.add(Object::Dict(extra));
            let page = walk(&owner).expect("pages")[0].0;
            let mut list = entries(&owner, page);
            list.push(Object::Ref(extra));
            owner.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Array(list))).expect("sets");
            let owner = saved(&owner);
            // Dan has Ana's comment as it was, and gets the owner's version beside it.
            let (_, dan) = take(&ana, &owner);
            assert_eq!(find(&dan, "thanks").1.reference(b"IRT"), Some(find(&dan, "done").0), "the answer is to the changed one");
            let (what, back) = take(&owner, &dan);
            assert_eq!(what.0, 0, "both versions are known here: {what:?}");
            assert_eq!(said(&back), said(&owner));
        }
    }
}

#[test]
fn versions_that_differ_only_in_colour_are_not_taken_for_one_another() {
    let (red, green) = (CLOUD.to_owned(), CLOUD.replace("/C [1 0 0]", "/C [0 0.6 0]").replace("20260301100000Z", "20260305100000Z"));
    // Given the same colour in two files, neither is lost for the other.
    let alone = |s: &str| coloured(&sheet(&[]), &sheet(&[s]), COOL);
    assert_eq!(merge(&mut alone(&red), &alone(&green)), (1, 0, 1, 0));
    // Both given their person's colour, they look the same.
    let both = |a: &str, b: &str| {
        let mut dst = sheet(&[]);
        for copy in [a, b] {
            let merged = merge_comments(&mut dst, &sheet(&[copy])).expect("merges");
            colour(&mut dst, &merged, COOL);
        }
        saved(&dst)
    };
    let one_plain = |a: &str, b: &str| {
        let mut dst = coloured(&sheet(&[]), &sheet(&[a]), COOL);
        assert_eq!(merge(&mut dst, &sheet(&[b])), (1, 0, 1, 0));
        saved(&dst)
    };
    let all = [both(&red, &green), both(&green, &red), one_plain(&red, &green), one_plain(&green, &red), sheet(&[&red, &green])];
    for (i, onto) in all.iter().enumerate() {
        for (j, copy) in all.iter().enumerate() {
            assert_eq!(merge(&mut onto.clone(), copy).0, 0, "{j} into {i}");
        }
        // Only the other version is here: it is another, though it looks the same.
        assert_eq!(merge(&mut coloured(&sheet(&[]), &sheet(&[&red]), COOL), onto).0, 1, "{i}");
    }
}

/// The colours a comment had are part of what it is known by, and go with it from file to file.
#[test]
fn a_comment_coloured_twice_over_is_known_by_the_colours_it_had_at_first() {
    let first = sheet(&[CLOUD]);
    let origin =
        |doc: &Document| doc.resolve(find(doc, "move this wall").1.get(MERGED_FROM).expect("a note")).as_dict().cloned().expect("a dictionary");
    let was = |doc: &Document| -> Vec<f64> {
        let shades = origin(doc).get(b"Was").and_then(Object::as_dict).and_then(|w| w.get(b"Shades").cloned()).expect("its colours");
        shades.as_array().expect("a list").iter().filter_map(Object::as_f64).collect()
    };
    let once = coloured(&sheet(&[]), &first, COOL);
    let mut plain = sheet(&[]);
    merge(&mut plain, &once);
    let further = coloured(&sheet(&[]), &saved(&plain), WARM);
    for doc in [&plain, &further] {
        assert_eq!(origin(doc).get(b"Key"), origin(&once).get(b"Key"), "the key is that of the comment as it was first");
        assert_eq!(was(doc), was(&once), "so do its first colours");
    }
    // Changed here since, only that key still tells.
    let at = find(&further, "move this wall").0;
    let mut changed = further.clone();
    changed.update_dict(at, |d| d.set(b"Contents".to_vec(), PdfString::text("done"))).expect("sets");
    for copy in [&first, &once, &plain, &further] {
        assert_eq!(merge(&mut saved(&changed), copy), (0, 1, 0, 0));
    }
}

#[test]
fn shades_that_are_nearly_the_same_are_not_swapped_and_a_person_can_see_the_rest_apart() {
    let shade = |ca: &str| CLOUD.replace("/C [1 0 0]", &format!("/C [1 0 0] /CA {ca}"));
    // As close as rounding brings two, each is still known as itself, in any order.
    let (here, both) = (sheet(&[&shade("0.6")]), sheet(&[&shade("0.604"), &shade("0.6")]));
    let mut dst = here.clone();
    let merged = merge_comments(&mut dst, &both).expect("merges");
    let shades = |doc: &Document| on_page(doc, 0).iter().filter_map(|(_, d)| d.get(b"CA").and_then(Object::as_f64)).collect::<Vec<_>>();
    assert_eq!((merged.added.len(), shades(&dst)), (1, vec![0.6, 0.604]));
    assert_eq!(merge(&mut here.clone(), &sheet(&[&shade("0.609")])).0, 1, "a person set another opacity");
}

#[test]
fn an_answer_without_a_name_comes_once_to_a_comment_with_several_versions() {
    let bare = |s: &str| s.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "").replace("/NM (6f0c5a6e-0003-4b6e-9a51-aaaaaaaaaaaa)", "");
    let (comment, answer) = (bare(CLOUD), bare(REPLY));
    assert!(!answer.contains("/NM") && comment.contains("/CreationDate"));
    let moved = comment.replace("move this wall", "move it back");
    let here = sheet(&[&comment, &answer]);
    // The copy has the comment as it is here too, and the answer is to its other version.
    let copy = sheet(&[&moved, &answer, &comment]);
    let mut dst = here.clone();
    let (added, _, _, _) = merge(&mut dst, &copy);
    assert_eq!((added, said(&dst).iter().filter(|s| s.contains("agreed")).count()), (1, 1));
}

/// `doc` with the comment `contents` changed to say "done".
fn changed_to_done(doc: &Document, contents: &str) -> Document {
    let mut doc = doc.clone();
    let at = find(&doc, contents).0;
    doc.update_dict(at, |d| d.set(b"Contents".to_vec(), PdfString::text("done"))).expect("sets");
    saved(&doc)
}

#[test]
fn a_comment_that_is_here_as_it_was_is_matched_before_one_changed_since() {
    let nameless = CLOUD.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "");
    // The copy had it twice, and one of the two was changed here.
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &sheet(&[&nameless, &nameless])).0, 2);
    let mut dst = changed_to_done(&saved(&dst), "move this wall");
    assert_eq!(merge(&mut dst, &sheet(&[&nameless, REPLY])), (1, 1, 0, 0));
    assert_eq!(find(&dst, "agreed").1.reference(b"IRT"), Some(find(&dst, "move this wall").0), "the answer is to the one it was made for");
}

#[test]
fn a_comment_changed_here_stands_for_one_of_two_alike_in_a_copy() {
    let nameless = CLOUD.replace("/NM (6f0c5a6e-0001-4b6e-9a51-aaaaaaaaaaaa)", "");
    let mut dst = sheet(&[]);
    assert_eq!(merge(&mut dst, &sheet(&[&nameless])).0, 1);
    let mut dst = changed_to_done(&saved(&dst), "move this wall");
    let (added, duplicates, ..) = merge(&mut dst, &sheet(&[&nameless, &nameless]));
    assert_eq!((added, duplicates), (1, 1), "the second is not lost");
    assert_eq!(said(&dst), ["done", "move this wall"]);
}
