use std::sync::Arc;

use pdfcraft_testkit::Pdf;

use super::*;
use crate::measure::groups::{At, GroupEdit};
use crate::measure::{Kind, NewMeasurement, Scale};
use crate::{NewAnnotation, Shape, SignOptions, SignatureStatus, Style};

/// A drawing of `pages` pages, 400 by 300.
fn drawing(pages: usize) -> Arc<Vec<u8>> {
    let kids: String = (3..3 + pages).map(|i| format!("{i} 0 R ")).collect();
    let page = "<< /Type /Page /Parent 2 0 R >>";
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {pages} /MediaBox [0 0 400 300] >>"))
        .objs(vec![page; pages]);
    Arc::new(pdf.build())
}

fn session() -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_800_000_000);
    let id = s.open("A101.pdf", None, drawing(1), None).unwrap();
    (s, id)
}

fn add(s: &mut Session, id: DocId, author: &str, contents: &str, shape: Shape) {
    let note = NewAnnotation { page: 0, shape, style: Style::default(), contents: contents.into(), author: author.into() };
    s.apply(id, Edit::AddAnnotation(note)).unwrap();
}

fn square(at: f64) -> Shape {
    Shape::Rectangle { rect: [at, at, at + 40.0, at + 30.0] }
}

/// The drawing with markups made in this app: a square by Ana on the layer Fire, a note by Ben
/// with a reply by Ana and a status, and a measured length in the group Site.
fn marked_up() -> Arc<Vec<u8>> {
    let (mut s, id) = session();
    let ana = NewAnnotation { page: 0, shape: square(20.0), style: Style::default(), contents: "move".into(), author: "Ana".into() };
    s.apply(id, Edit::OnLayer { layer: "Fire".into(), edit: Box::new(Edit::AddAnnotation(ana)) }).unwrap();
    add(&mut s, id, "Ben", "check", square(100.0));
    s.apply(id, Edit::ReplyToAnnotation { page: 0, index: 1, text: "agreed".into(), author: "Ana".into() }).unwrap();
    s.apply(id, Edit::SetAnnotationStatus { page: 0, index: 1, state: crate::ReviewState::Accepted, author: "Ana".into() }).unwrap();
    let length = NewMeasurement {
        page: 0,
        kind: Kind::Distance,
        points: vec![[10.0, 200.0], [210.0, 200.0]],
        scale: Scale::new(0.05, "m", 2).unwrap(),
        style: Style::default(),
        label: String::new(),
        author: "Ben".into(),
        extras: Default::default(),
    };
    s.apply(id, Edit::AddMeasurement(length)).unwrap();
    let index = s.get(id).unwrap().info.annotations.iter().filter(|a| a.subtype != "Popup").map(|a| a.index).max().unwrap();
    s.apply(id, Edit::MeasurementGroup(GroupEdit::Add { name: "Site".into() })).unwrap();
    s.apply(id, Edit::MeasurementGroup(GroupEdit::Assign { group: 1, members: vec![At { page: 0, index }] })).unwrap();
    s.save_bytes(id).unwrap()
}

fn copies(files: &[(&str, &Arc<Vec<u8>>)]) -> MergeRequest {
    MergeRequest { copies: files.iter().map(|(n, b)| MarkupCopy::file(*n, (*b).clone())).collect(), colours: false }
}

/// (author, contents, colour) of the comments of a document, replies left out.
fn shown(s: &Session, id: DocId) -> Vec<(String, String, Option<[f32; 3]>)> {
    let info = &s.get(id).unwrap().info;
    let tops = info.annotations.iter().filter(|a| a.subtype != "Popup" && !a.is_reply());
    tops.map(|a| (a.author.clone().unwrap_or_default(), a.contents.clone().unwrap_or_default(), a.color)).collect()
}

#[test]
fn a_copy_is_merged_as_one_step_with_its_layer_measurement_group_reply_and_status() {
    let (mut s, id) = session();
    let copy = marked_up();
    let report = s.merge_markups(id, copies(&[("review.pdf", &copy)])).unwrap();
    assert_eq!((report.added, report.duplicates, report.edited, report.refused), (5, 0, 0, 0));
    assert_eq!(report.copies[0].outcome, CopyOutcome::Merged);
    assert_eq!(report.ungrouped, 0);
    let saved = s.save_bytes(id).unwrap();
    let mut after = Session::new();
    let there = after.open("saved.pdf", None, saved.clone(), None).unwrap();
    let doc = after.get(there).unwrap();
    assert!(doc.info.layers.iter().any(|l| l.name == "Fire"));
    let cos = Document::open(saved).unwrap();
    let groups = crate::measure::groups::groups(&cos);
    let site = groups.groups.iter().find(|g| g.name == "Site").unwrap();
    assert_eq!(site.members.len(), 1);
    let measured = crate::measure::list(&cos).measurements;
    assert_eq!(measured.len(), 1);
    assert_eq!(measured[0].reading, crate::measure::list(&Document::open(copy.clone()).unwrap()).measurements[0].reading);
    let states = pdfcraft_render::ReviewStates::new(&doc.info.annotations);
    let note = doc.info.annotations.iter().find(|a| a.contents.as_deref() == Some("check")).unwrap();
    assert_eq!(states.statuses(note), [("Ana", "Accepted")]);

    assert_eq!(s.get(id).unwrap().undo_depth(), 1);
    s.undo(id).unwrap();
    assert!(shown(&s, id).is_empty());
}

#[test]
fn merging_again_adds_nothing_and_leaves_no_undo_step() {
    let (mut s, id) = session();
    let copy = marked_up();
    let mut request = copies(&[("a.pdf", &copy), ("b.pdf", &copy)]);
    request.colours = true;
    let first = s.merge_markups(id, request.clone()).unwrap();
    assert_eq!((first.added, first.duplicates), (5, 5), "the second is a copy of the first");
    let steps = s.get(id).unwrap().undo_depth();
    let again = s.merge_markups(id, request).unwrap();
    assert_eq!((again.added, again.duplicates), (0, 10));
    assert!(again.colours.is_empty(), "nothing was merged, so nobody was given a colour");
    assert_eq!(s.get(id).unwrap().undo_depth(), steps);
}

#[test]
fn a_preview_changes_nothing_and_tells_what_a_merge_does() {
    let (mut s, id) = session();
    let copy = marked_up();
    let request = copies(&[("a.pdf", &copy)]);
    let before = s.save_bytes(id).unwrap();
    let ready = s.merge_job(id, request.clone()).unwrap().run(|_, _| true).unwrap();
    assert_eq!(s.save_bytes(id).unwrap(), before);
    assert_eq!(s.get(id).unwrap().undo_depth(), 0);
    let said = ready.report.clone();
    assert_eq!(s.merge_markups(id, request).unwrap(), said);
    // The drawing has changed since: what was prepared no longer fits it.
    assert!(s.apply_merge(id, ready).is_err());
}

#[test]
fn a_colour_for_each_person_is_theirs_alone_and_only_on_what_is_merged() {
    let (mut s, id) = session();
    add(&mut s, id, "Ana", "mine", square(200.0));
    let own = shown(&s, id)[0].2;
    let highlight = Shape::TextMarkup { kind: crate::Markup::Highlight, quads: vec![[10.0, 60.0, 90.0, 60.0, 10.0, 48.0, 90.0, 48.0]] };
    let copy = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Ana", "a", square(20.0));
        add(&mut c, cid, "Ben", "b", square(100.0));
        add(&mut c, cid, "Ben", "lit", highlight);
        c.save_bytes(cid).unwrap()
    };
    let mut request = copies(&[("copy.pdf", &copy)]);
    request.colours = true;
    let report = s.merge_markups(id, request).unwrap();
    let names: Vec<_> = report.colours.iter().map(|c| (c.name.as_str(), c.recoloured, c.kept)).collect();
    assert_eq!(names, [("Ana", 1, 0), ("Ben", 2, 0)]);
    assert_ne!(report.colours[0].colour, report.colours[1].colour);
    let after = shown(&s, id);
    let of = |text: &str| after.iter().find(|(_, c, _)| c == text).unwrap().2.unwrap().map(f64::from);
    assert_eq!(after[0].2, own, "what was here keeps its colour");
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(near(of("a"), report.colours[0].colour) && near(of("b"), report.colours[1].colour));
    assert!(of("lit").iter().all(|v| *v > 0.5), "a highlight stays light enough to read through: {:?}", of("lit"));

    // Another copy later: Ben keeps his colour and a new person gets one of their own.
    let later = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Cat", "c", square(20.0));
        add(&mut c, cid, "Ben", "b2", square(60.0));
        c.save_bytes(cid).unwrap()
    };
    let mut request = copies(&[("later.pdf", &later)]);
    request.colours = true;
    let next = s.merge_markups(id, request).unwrap();
    let colour = |r: &MergeReport, who: &str| r.colours.iter().find(|c| c.name == who).unwrap().colour;
    assert!(near(colour(&next, "Ben"), colour(&report, "Ben")));
    assert!(!near(colour(&next, "Cat"), colour(&report, "Ana")) && !near(colour(&next, "Cat"), colour(&report, "Ben")));
}

#[test]
fn many_people_all_get_colours_of_their_own() {
    let mut taken = Vec::new();
    for _ in 0..60 {
        let next = next_colour(&taken);
        assert!(!taken.contains(&next));
        assert!(next.iter().all(|v| (0.0..=0.9).contains(v)) && next.iter().sum::<f64>() < 2.1, "dark enough to see on white: {next:?}");
        taken.push(next);
    }
}

#[test]
fn a_copy_of_another_shape_is_held_back_until_somebody_decides() {
    let (mut s, id) = session();
    let copy = {
        let mut c = Session::new();
        let cid = c.open("two.pdf", None, drawing(2), None).unwrap();
        add(&mut c, cid, "Ana", "a", square(20.0));
        let on_second = NewAnnotation { page: 1, shape: square(20.0), style: Style::default(), contents: "b".into(), author: "Ana".into() };
        c.apply(cid, Edit::AddAnnotation(on_second)).unwrap();
        c.save_bytes(cid).unwrap()
    };
    let mut request = copies(&[("two.pdf", &copy)]);
    let held = s.merge_markups(id, request.clone()).unwrap();
    assert_eq!((held.added, held.copies[0].outcome.clone()), (0, CopyOutcome::HeldBack));
    assert_eq!((held.copies[0].survey.pages, held.copies[0].survey.own_pages), (2, 1));
    assert_eq!(held.copies[0].people[0].markups, 2);
    assert_eq!(s.get(id).unwrap().undo_depth(), 0);
    request.copies[0].even_if_different = true;
    let merged = s.merge_markups(id, request).unwrap();
    assert_eq!((merged.added, merged.refused), (1, 1));
    assert_eq!((merged.refused_list[0].page, merged.refused_list[0].copy.as_str()), (1, "two.pdf"));
    assert!(!merged.refused_list[0].why.is_empty());
}

#[test]
fn a_copy_that_cannot_be_read_is_named_and_the_others_are_merged() {
    let (mut s, id) = session();
    let copy = marked_up();
    let locked = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Cat", "behind a password", square(20.0));
        let protection = crate::Protection { open_password: Some("secret".into()), ..Default::default() };
        c.apply(cid, Edit::Protect(protection)).unwrap();
        c.save_bytes(cid).unwrap()
    };
    let torn = Arc::new(copy[..copy.len() / 3].to_vec());
    let mut request = copies(&[("junk.pdf", &Arc::new(b"not a pdf".to_vec())), ("locked.pdf", &locked), ("torn.pdf", &torn), ("good.pdf", &copy)]);
    let report = s.merge_markups(id, request.clone()).unwrap();
    assert!(matches!(report.copies[0].outcome, CopyOutcome::Unusable(_)));
    assert!(matches!(&report.copies[1].outcome, CopyOutcome::Unusable(why) if why.contains("password")));
    assert_eq!(report.copies[3].outcome, CopyOutcome::Merged);
    assert!(report.added >= 5);
    if let CopySource::File { password, .. } = &mut request.copies[1].source {
        *password = Some("secret".into());
    }
    assert!(!format!("{:?}", Edit::MergeMarkups(request.clone())).contains("secret"));
    assert_eq!(s.merge_markups(id, request).unwrap().added, 1);
}

#[test]
fn an_open_copy_is_merged_with_the_changes_not_saved_yet() {
    let (mut s, id) = session();
    let other = s.open("copy.pdf", None, drawing(1), None).unwrap();
    add(&mut s, other, "Ana", "not saved", square(20.0));
    let copy = s.markup_copy(other).unwrap();
    assert_eq!(s.merge_markups(id, MergeRequest { copies: vec![copy], colours: false }).unwrap().added, 1);
    assert_eq!(shown(&s, id)[0].1, "not saved");
}

#[test]
fn a_restricted_drawing_refuses_and_a_signed_one_keeps_its_signature() {
    let copy = marked_up();
    let mut p = crate::Protection { permissions_password: Some("owner".into()), ..Default::default() };
    p.changes = crate::Changes::None;
    let (mut s, id) = session();
    s.apply(id, Edit::Protect(p)).unwrap();
    let locked = s.save_bytes(id).unwrap();
    let mut r = Session::new();
    let rid = r.open("locked.pdf", None, locked, None).unwrap();
    assert_eq!(r.merge_markups(rid, copies(&[("a.pdf", &copy)])).unwrap_err(), EditError::NotPermitted("comments"));

    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    let digital_id = crate::sign::pkcs12::open(&p12, "test").unwrap();
    let (mut s, id) = session();
    s.set_trusted_certificates(vec![digital_id.certificate.clone()]);
    let options = SignOptions { page: 0, rect: Some([20.0, 20.0, 180.0, 60.0]), ..SignOptions::default() };
    let signed = s.sign(id, &digital_id, options).unwrap();
    s.mark_signed(id, signed.clone(), None).unwrap();
    let layered = s.merge_job(id, copies(&[("a.pdf", &copy)])).unwrap().run(|_, _| true).unwrap().report;
    assert!(layered.breaks_signature, "a new layer changes the document, and that is said before");
    let plain = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Ana", "check", square(20.0));
        c.save_bytes(cid).unwrap()
    };
    let merged = s.merge_markups(id, copies(&[("a.pdf", &plain)])).unwrap();
    assert!(merged.added == 1 && !merged.breaks_signature);
    let saved = s.save_bytes(id).unwrap();
    assert!(saved.starts_with(&signed), "added to the signed file, not rewritten");
    assert_eq!(s.get(id).unwrap().signatures[0].status, SignatureStatus::Valid);
}

#[test]
fn nothing_to_merge_and_too_much_are_refused() {
    let (mut s, id) = session();
    assert!(s.merge_markups(id, MergeRequest::default()).is_err());
    let copy = drawing(1);
    let many = MergeRequest { copies: vec![MarkupCopy::file("c.pdf", copy.clone()); MAX_COPIES + 1], colours: false };
    assert!(s.merge_markups(id, many).is_err());
    let stopped = s.merge_job(id, copies(&[("c.pdf", &copy)])).unwrap().run(|_, _| false);
    assert!(matches!(stopped, Err(EditError::Cancelled)));
}

/// The drawing signed, or certified to allow `certify`, by somebody trusted, and open.
fn signed(certify: Option<u8>) -> (Session, DocId, Arc<Vec<u8>>) {
    let p12 = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../sign/tests/data/ec-p256.p12")).unwrap();
    let digital_id = crate::sign::pkcs12::open(&p12, "test").unwrap();
    let (mut s, id) = session();
    s.set_trusted_certificates(vec![digital_id.certificate.clone()]);
    let options = SignOptions { page: 0, rect: Some([20.0, 20.0, 180.0, 60.0]), certify, ..SignOptions::default() };
    let signed = s.sign(id, &digital_id, options).unwrap();
    s.mark_signed(id, signed.clone(), None).unwrap();
    assert_eq!(s.get(id).unwrap().signatures[0].status, SignatureStatus::Valid);
    (s, id, signed)
}

#[test]
fn a_merge_warns_whenever_it_makes_a_signature_invalid_and_only_then() {
    let note = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Ana", "check", square(20.0));
        c.save_bytes(cid).unwrap()
    };
    let measured = |group: Option<&str>| {
        let (mut c, cid) = session();
        let length = NewMeasurement {
            page: 0,
            kind: Kind::Distance,
            points: vec![[10.0, 200.0], [210.0, 200.0]],
            scale: Scale::new(0.05, "m", 2).unwrap(),
            style: Style::default(),
            label: String::new(),
            author: "Ben".into(),
            extras: Default::default(),
        };
        c.apply(cid, Edit::AddMeasurement(length)).unwrap();
        if let Some(name) = group {
            c.apply(cid, Edit::MeasurementGroup(GroupEdit::Add { name: name.into() })).unwrap();
            c.apply(cid, Edit::MeasurementGroup(GroupEdit::Assign { group: 1, members: vec![At { page: 0, index: 0 }] })).unwrap();
        }
        c.save_bytes(cid).unwrap()
    };
    let layered = {
        let (mut c, cid) = session();
        let ana = NewAnnotation { page: 0, shape: square(20.0), style: Style::default(), contents: "move".into(), author: "Ana".into() };
        c.apply(cid, Edit::OnLayer { layer: "Fire".into(), edit: Box::new(Edit::AddAnnotation(ana)) }).unwrap();
        c.save_bytes(cid).unwrap()
    };
    let (length, grouped) = (measured(None), measured(Some("Site")));
    // Signed, and certified to allow comments, form filling only, and nothing.
    for (certify, allows) in [(None, true), (Some(3), true), (Some(2), false), (Some(1), false)] {
        for (copy, what, plain) in
            [(&note, "a note", true), (&length, "a length", true), (&grouped, "a grouped length", false), (&layered, "a layer", false)]
        {
            let (mut s, id, _) = signed(certify);
            let request = copies(&[("a.pdf", copy)]);
            let before = s.merge_job(id, request.clone()).unwrap().run(|_, _| true).unwrap().report;
            let done = s.merge_markups(id, request).unwrap();
            assert_eq!(done.added, 1);
            assert_eq!(before.breaks_signature, done.breaks_signature);
            let holds = s.get(id).unwrap().signatures[0].status != SignatureStatus::Invalid;
            assert_eq!((holds, done.breaks_signature), (allows && plain, !(allows && plain)), "{what}, certified {certify:?}");
            s.undo(id).unwrap();
            assert_eq!(s.get(id).unwrap().signatures[0].status, SignatureStatus::Valid, "undone, the signature holds again");
        }
    }
    // Nothing is added, so nothing breaks; and what is invalid already isn't warned of again.
    let (mut s, id, _) = signed(Some(1));
    assert!(!s.merge_markups(id, copies(&[("a.pdf", &drawing(1))])).unwrap().breaks_signature);
    assert!(s.merge_markups(id, copies(&[("a.pdf", &note)])).unwrap().breaks_signature);
    assert!(!s.merge_markups(id, copies(&[("a.pdf", &length)])).unwrap().breaks_signature);
}

/// Sheets that draw `texts`, each with a note on it when `marked`.
fn sheets(texts: &[&str], marked: bool) -> Arc<Vec<u8>> {
    let n = texts.len();
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 4 + 3 * i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{kids}] /Count {n} /MediaBox [0 0 400 300] >>"))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    for (i, text) in texts.iter().enumerate() {
        let content = format!("0 0 m 400 300 l S BT /F1 12 Tf 20 100 Td ({text}) Tj ET");
        let annots = if marked { format!("/Annots [{} 0 R]", 6 + 3 * i) } else { String::new() };
        pdf = pdf
            .obj(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> {annots} >>", 5 + 3 * i))
            .obj(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()))
            .obj(format!("<< /Type /Annot /Subtype /Text /NM (note-{i}-1111-2222-3333) /T (Ana) /Contents (note {i}) /Rect [20 20 40 40] >>"));
    }
    Arc::new(pdf.build())
}

#[test]
fn a_copy_that_shows_other_sheets_is_doubted_and_a_good_one_never_is() {
    let own = ["A-101 ground floor plan scale 1:100", "A-102 first floor plan scale 1:100", "A-301 section through stairs"];
    let mut s = Session::new();
    let id = s.open("set.pdf", None, sheets(&own, false), None).unwrap();
    let doubts = |texts: &[&str]| {
        let report = s.merge_job(id, copies(&[("copy.pdf", &sheets(texts, true))])).unwrap().run(|_, _| true).unwrap().report;
        assert_eq!((report.copies[0].outcome.clone(), report.added), (CopyOutcome::Merged, texts.len()), "a doubt holds nothing back");
        report.copies[0].doubts.clone()
    };
    assert_eq!(doubts(&own), Doubts::default());
    assert_eq!(doubts(&[own[1], own[0], own[2]]), Doubts { moved: vec![0, 1], other: vec![] });
    assert_eq!(doubts(&[own[0], "E-201 lighting layout level two", own[2]]), Doubts { moved: vec![], other: vec![1] });
    // Words added to the page, parted another way, and moved sheets with something added.
    let stamped = format!("{} APPROVED by Ben", own[0]);
    assert!(doubts(&[&stamped, "A-1 02 first fl oor plan scale 1:100", own[2]]).is_empty());
    assert_eq!(doubts(&[own[0], own[1], &stamped]), Doubts { moved: vec![2], other: vec![] });
    // Too little text to tell: a scan, or lines alone.
    assert!(doubts(&["", "1", own[2]]).is_empty());
}

#[test]
fn an_open_or_protected_copy_is_compared_with_the_drawing_too() {
    let (own, other) =
        (["A-101 ground floor plan", "A-301 section through stairs"], ["E-201 lighting layout level two", "E-202 power layout level two"]);
    let mut s = Session::new();
    let id = s.open("set.pdf", None, sheets(&own, false), None).unwrap();
    let copy = s.open("other.pdf", None, sheets(&other, true), None).unwrap();
    let protection = crate::Protection { open_password: Some("secret".into()), ..Default::default() };
    s.apply(copy, Edit::Protect(protection)).unwrap();
    add(&mut s, copy, "Ben", "not saved", square(20.0));
    let file = MarkupCopy {
        source: CopySource::File { bytes: s.save_bytes(copy).unwrap(), password: Some("secret".into()) },
        ..MarkupCopy::file("other.pdf", Arc::default())
    };
    for copy in [s.markup_copy(copy).unwrap(), file] {
        let request = MergeRequest { copies: vec![copy], colours: false };
        assert_eq!(s.merge_job(id, request).unwrap().run(|_, _| true).unwrap().report.copies[0].doubts.other, [0, 1]);
    }
}

#[test]
fn colours_change_only_when_they_are_asked_for_and_a_group_counts_once() {
    let copy = marked_up();
    let before = {
        let mut c = Session::new();
        let cid = c.open("copy.pdf", None, copy.clone(), None).unwrap();
        shown(&c, cid)
    };
    let (mut s, id) = session();
    let report = s.merge_markups(id, copies(&[("a.pdf", &copy)])).unwrap();
    assert!(report.colours.is_empty());
    assert_eq!(shown(&s, id), before);

    let grouped = drawing(1);
    let mut cos = Document::open(grouped).unwrap();
    let page = pdfcraft_organize::pages(&cos).unwrap()[0].obj;
    let square = |at: i64, more: Vec<(&[u8], Object)>| {
        let mut d = pdfcraft_cos::Dict::new();
        d.set(b"Subtype".to_vec(), Object::Name(b"Square".to_vec()));
        d.set(b"Rect".to_vec(), Object::Array([at, at, at + 20, at + 20].map(Object::Int).to_vec()));
        more.into_iter().for_each(|(k, v)| d.set(k.to_vec(), v));
        Object::Dict(d)
    };
    let first = cos.add(square(20, vec![(b"T", Object::String(pdfcraft_cos::PdfString::text("Ana")))]));
    let part = cos.add(square(60, vec![(b"IRT", Object::Ref(first)), (b"RT", Object::Name(b"Group".to_vec()))]));
    cos.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Array(vec![Object::Ref(first), Object::Ref(part)]))).unwrap();
    let copy = Arc::new(write_incremental(&cos, &SaveOptions::default()).unwrap());
    let (mut s, id) = session();
    let mut request = copies(&[("a.pdf", &copy)]);
    request.colours = true;
    let report = s.merge_markups(id, request).unwrap();
    assert_eq!((report.added, report.colours[0].recoloured), (1, 1));
    let annotations = &s.get(id).unwrap().info.annotations;
    assert!(annotations.len() == 2 && annotations[0].color == annotations[1].color, "both parts have the colour");
}

#[test]
fn coloured_results_merged_into_one_another_add_nothing() {
    // What the app draws and writes, text boxes and highlights included, in place of what a test makes.
    let copy = {
        let (mut c, cid) = session();
        c.apply(cid, Edit::ImportData { name: "copy.pdf".into(), bytes: marked_up() }).unwrap();
        let highlight = Shape::TextMarkup { kind: crate::Markup::Highlight, quads: vec![[10.0, 60.0, 90.0, 60.0, 10.0, 48.0, 90.0, 48.0]] };
        add(&mut c, cid, "Ben", "lit", highlight);
        add(&mut c, cid, "Cat", "ink", Shape::Ink { strokes: vec![vec![[10.0, 10.0], [40.0, 40.0], [80.0, 20.0]]] });
        add(&mut c, cid, "Cat", "words", Shape::TextBox { rect: [200.0, 100.0, 300.0, 140.0], font_size: 12.0 });
        c.save_bytes(cid).unwrap()
    };
    let merged = |first: Option<&Arc<Vec<u8>>>, colours: bool| {
        let (mut s, id) = session();
        for copy in first.into_iter().chain([&copy]) {
            let mut request = copies(&[("a.pdf", copy)]);
            request.colours = colours;
            s.merge_markups(id, request).unwrap();
        }
        s.save_bytes(id).unwrap()
    };
    let dan = {
        let (mut c, cid) = session();
        add(&mut c, cid, "Dan", "first", square(150.0));
        c.save_bytes(cid).unwrap()
    };
    // With Dan first, everyone has another colour.
    let (plain, coloured, others) = (merged(None, false), merged(None, true), merged(Some(&dan), true));
    for (onto, what) in [(&plain, "plain"), (&copy, "their own copy"), (&others, "other colours"), (&coloured, "itself")] {
        let mut s = Session::new();
        let id = s.open("onto.pdf", None, onto.clone(), None).unwrap();
        let report = s.merge_markups(id, copies(&[("coloured.pdf", &coloured)])).unwrap();
        assert_eq!((report.added, report.duplicates), (0, 8), "{what}");
    }
}
