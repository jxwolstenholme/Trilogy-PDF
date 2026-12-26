//! Stamps made of words: the company's own set and the ones people write themselves.

use crate::support::fixture::{ALL_SAVES, FLAG_PRINT, annot_entries, blank, dict_of, name_of, num, nums, save_and_reopen, str_of};

use pdfcraft_annot::{
    Meta, NewAnnotation, Rgb, Shape, StampGroup, StampKind, Style, StyleChange, add_annotation, readable_ink, set_style, stamp_contrast,
    words_stamp_size,
};
use pdfcraft_cos::{Dict, Document, Object};

const BY: &str = "By Ada at 2:14 pm, Oct 02, 2026";

fn words(words: &str, by: Option<&str>) -> Shape {
    let (w, h) = words_stamp_size(words, by);
    Shape::WordStamp { rect: [100.0, 100.0, 100.0 + w, 100.0 + h], words: words.into(), by: by.map(str::to_owned) }
}

fn place(doc: &mut Document, shape: Shape, color: Rgb) -> usize {
    let style = Style { color, ..Style::default_for(&shape) };
    add_annotation(doc, &NewAnnotation { page: 0, shape, style, contents: String::new(), author: "Ada".into() }, &Meta::default()).unwrap()
}

fn annot(doc: &Document) -> Dict {
    dict_of(doc, &annot_entries(doc, 0)[0]).unwrap()
}

/// The drawing of the first comment's normal appearance.
fn drawn(doc: &Document) -> String {
    let d = annot(doc);
    let ap = doc.resolve(d.get(b"AP").expect("an appearance of its own"));
    let normal = doc.resolve(ap.as_dict().unwrap().get(b"N").unwrap());
    let Object::Stream(s) = normal.as_ref() else { panic!("/N is a stream") };
    String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
}

#[test]
fn the_company_set_has_its_eight_stamps_each_signed_and_readable() {
    let labels: Vec<&str> = StampKind::ALL.into_iter().filter(|k| k.group() == StampGroup::Trilogy).map(StampKind::label).collect();
    assert_eq!(labels, ["APPROVED", "APPROVED WITH COMMENTS", "REVISE AND RESUBMIT", "FOR INFORMATION", "SUPERSEDED", "DRAFT", "RECEIVED", "PAID"]);
    for kind in StampKind::ALL.into_iter().filter(|k| k.group() == StampGroup::Trilogy) {
        assert!(kind.signed(), "{kind:?} takes the name, date and time");
        assert_eq!(StampKind::from_name(kind.name().as_bytes()), Some(kind), "a name of its own in the file");
        assert!(stamp_contrast(kind.color()) >= 4.5, "{kind:?} reads against its own tint");
    }
    let color = |k: StampKind| k.color();
    assert_ne!(color(StampKind::TrilogyApproved), color(StampKind::TrilogyRevise), "going ahead and stopping look different");
    assert_ne!(color(StampKind::TrilogyApproved), color(StampKind::TrilogyComments));
}

#[test]
fn a_words_stamp_keeps_its_words_line_and_look_through_every_save() {
    for path in ALL_SAVES {
        let mut doc = blank(1);
        place(&mut doc, words("Checked on site", Some(BY)), [0.5, 0.1, 0.5]);
        let (_, doc) = save_and_reopen(&doc, path);
        let d = annot(&doc);
        assert_eq!(name_of(&doc, &d, b"Subtype").as_deref(), Some("Stamp"));
        assert_eq!(str_of(&doc, &d, b"T").as_deref(), Some("Ada"));
        assert_eq!(num(&doc, &d, b"F").unwrap() as i64 & FLAG_PRINT, FLAG_PRINT, "it prints");
        assert_eq!(nums(&doc, &d, b"C").unwrap(), [0.5, 0.1, 0.5]);
        let ap = drawn(&doc);
        assert!(ap.contains("(Checked on site) Tj") && ap.contains(&format!("({BY}) Tj")), "{path:?}: {ap}");
    }
}

#[test]
fn restyling_a_words_stamp_redraws_its_words() {
    let mut doc = blank(1);
    let i = place(&mut doc, words("Checked on site", Some(BY)), [0.5, 0.1, 0.5]);
    set_style(&mut doc, 0, i, StyleChange::new(Some([0.0, 0.0, 1.0]), None, None, None), &Meta::default()).unwrap();
    let ap = drawn(&doc);
    assert!(ap.contains("(Checked on site) Tj") && ap.contains("0 0 1 rg"), "{ap}");
}

#[test]
fn a_stamp_widens_for_its_line_up_to_a_limit() {
    let (short, tall) = words_stamp_size("OK", None);
    let (signed, taller) = words_stamp_size("OK", Some(BY));
    assert!(signed > short && taller > tall, "the line needs room");
    let long = "W".repeat(60);
    let (w, _) = words_stamp_size(&long, Some(&"M".repeat(200)));
    assert!(w > signed && w < 500.0, "still fits across an A4 page: {w}");
    let mut doc = blank(1);
    place(&mut doc, words(&long, Some(&"M".repeat(200))), [0.0; 3]);
    // Both lines start inside the frame, so they were shrunk to it.
    let ap = drawn(&doc);
    let starts: Vec<f64> = ap.split("1 0 0 1 ").skip(1).map(|s| s.split(' ').next().unwrap().parse().unwrap()).collect();
    assert_eq!(starts.len(), 2, "the words and the line");
    for x in starts {
        assert!(x >= 100.0 && x < 100.0 + w / 2.0, "a line starts inside the stamp: {x}");
    }
}

#[test]
fn pale_ink_is_darkened_until_it_reads_and_dark_ink_is_kept() {
    for pale in [[1.0, 1.0, 0.0], [1.0; 3], [0.6, 0.9, 1.0]] {
        assert!(stamp_contrast(pale) < 4.5);
        assert!(stamp_contrast(readable_ink(pale)) >= 4.5, "{pale:?}");
    }
    assert_eq!(readable_ink([0.1, 0.2, 0.6]), [0.1, 0.2, 0.6]);
    assert!(readable_ink([f64::NAN, f64::INFINITY, -4.0]).iter().all(|v| (0.0..=1.0).contains(v)));
}
