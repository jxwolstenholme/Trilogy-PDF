//! What a measurement is besides its outline, through XFDF, and what is not taken from a file.
use super::*;

const NS: &str = "https://github.com/storytold/pdfcraft#xfdf";
const FORMATS: &str = "/X[<</Type/NumberFormat/U<6D>/C 0.1/D 100>>]/D[<</U<6D>/C 1>>]/A[<</U<6D32>/C 1>>]";

fn page() -> Document {
    let mut doc = Document::new_empty();
    let root = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    let mut p = Dict::new();
    p.set(b"Type".to_vec(), Object::name("Page"));
    p.set(b"Parent".to_vec(), Object::Ref(root));
    p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
    let p = doc.add(p);
    doc.update_dict(root, |d| {
        d.set(b"Count".to_vec(), Object::Int(1));
        d.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(p)]));
    })
    .unwrap();
    doc
}
/// The area an XFDF file with `attribute` as PdfCraft's own gives, in a document of its own.
fn brought_in(attribute: &str) -> (Document, Dict) {
    let mut doc = page();
    let xfdf = format!(
        "<xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xmlns:p=\"{NS}\"><annots><polygon page=\"0\" rect=\"10,10,110,110\" name=\"a\" \
         intent=\"PolygonDimension\" p:measurement=\"{}\"><vertices>10,10;110,10;110,110;10,110</vertices></polygon></annots></xfdf>",
        esc(attribute)
    );
    let report = import(&mut doc, xfdf.as_bytes()).unwrap();
    assert_eq!(report.comments, 1);
    let r = find_by_name(&doc, "a").unwrap();
    let d = doc.get(r).as_dict().unwrap().clone();
    (doc, d)
}

#[test]
fn a_scale_and_what_goes_with_it_are_taken_whatever_prefix_the_file_uses() {
    let (doc, d) = brought_in(&format!("<</Measure<</Subtype/RL/R<>{FORMATS}>>/PCMeasureDeduct true/Layer<4C6574>/A<</S/JavaScript>>/AP 5>>"));
    let m = d.get(b"Measure").and_then(Object::as_dict).unwrap();
    let x = m.get(b"X").and_then(Object::as_array).and_then(|x| x[0].as_dict()).unwrap();
    assert_eq!(x.get(b"C").and_then(Object::as_f64), Some(0.1));
    assert!(matches!(d.get(b"PCMeasureDeduct"), Some(Object::Bool(true))));
    assert_eq!(pdfcraft_annot::layer_of(&doc, &d).as_deref(), Some("Let"));
    assert!(!d.contains(b"A") && !matches!(d.get(b"AP"), Some(Object::Int(_))), "only what a measurement has");
}

#[test]
fn a_scale_that_cannot_be_trusted_leaves_a_plain_shape_with_none_of_it() {
    let deep = format!("<</Measure<</Subtype/RL{FORMATS}>>/PCMeasureCutouts {}1{}>>", "[".repeat(500), "]".repeat(500));
    for bad in [
        "".to_owned(),
        "not a dictionary".to_owned(),
        "<</Measure 3 0 R/PCMeasureDeduct true>>".to_owned(),
        format!("<</Measure<</Subtype/GEO{FORMATS}>>/PCMeasureDeduct true>>"),
        format!("<</Measure<</Subtype/RL{}>>/PCMeasureDeduct true>>", FORMATS.replace("/C 0.1", "/C 0")),
        format!("<</Measure<</Subtype/RL{}>>/PCMeasureDeduct true>>", FORMATS.replace("/C 0.1", "/C -4")),
        format!("<</Measure<</Subtype/RL{}>>/PCMeasureDeduct true>>", FORMATS.replace("/C 0.1", "/C 1 0 R")),
        format!("<</Measure<</Subtype/RL{}>>/PCMeasureDeduct true>>", FORMATS.replace("/C 0.1", &format!("/C 1{}", "0".repeat(400)))),
        format!("<</Measure<</Subtype/RL{}>>/PCMeasureDeduct true>>", FORMATS.replace("<6D32>", &format!("<{}>", "6D".repeat(5000)))),
        format!("<</Measure<</Subtype/RL{FORMATS}>>/PCMeasureCutouts 1 0 R/PCMeasureDeduct true>>"),
        "<</PCMeasureDeduct true>>".to_owned(),
        deep,
    ] {
        let (_, d) = brought_in(&bad);
        let short: String = bad.chars().take(90).collect();
        assert!(!d.contains(b"Measure") && !d.iter().any(|(k, _)| k.starts_with(b"PCMeasure")), "{short}");
    }
}

#[test]
fn layers_named_by_a_file_are_limited_and_their_names_checked() {
    let node = |n: usize, layer: &str| {
        format!("<polygon page=\"0\" rect=\"0,0,9,9\" name=\"a{n}\" p:measurement=\"&lt;&lt;/PCMeasureKind/Count/Layer&lt;{layer}&gt;&gt;&gt;\"/>")
    };
    let all: String = (0..1500).map(|n| node(n, &format!("{:08X}", 0x4141_4141 + n % 26 + (n / 26 % 26) * 256 + n / 676 * 65536))).collect();
    let xfdf = format!("<xfdf xmlns:p=\"{NS}\"><annots>{all}{}</annots></xfdf>", node(1500, "0A0A"));
    let mut doc = page();
    let report = import(&mut doc, xfdf.as_bytes()).unwrap();
    let made = pdfcraft_annot::layers(&doc).len();
    assert_eq!(report.comments, 1501);
    assert!(made > 100 && made < 1500, "{made} layers");
    assert_eq!(report.off_layer, 1501 - made);
}
