//! Give one annotation another colour and leave everything else as it was, its date included: for
//! colouring comments by whose they are, not for an edit somebody makes to a comment.

use super::lookup::{annot_dict, annotation_flags};
use super::modify::style_one;
use super::types::{FLAG_LOCKED, Meta, Rgb, StyleChange};
use super::{AnnotError, Document, ObjRef, Object};

/// What kind of colour an annotation is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Lines, text and icons: the colour itself.
    Full,
    /// Highlights and fills, which must stay readable: the colour mixed with white.
    Light,
}

impl Tone {
    pub fn of(self, colour: Rgb) -> Rgb {
        match self {
            Tone::Full => colour.map(|v| v.clamp(0.0, 1.0)),
            Tone::Light => colour.map(|v| 0.45_f64.mul_add(v.clamp(0.0, 1.0), 0.55)),
        }
    }
}

/// Whether a colour has no hue, as white, grey and black have not.
fn neutral(values: &[f64]) -> bool {
    match values {
        [r, g, b] => (r - g).abs() < 0.02 && (g - b).abs() < 0.02,
        [c, m, y, _] => c.abs() < 0.02 && m.abs() < 0.02 && y.abs() < 0.02,
        _ => true,
    }
}

/// Give the annotation `r` the colour `colour` and draw it again. A highlight gets a light tone of
/// it, so the text under it stays readable; so does a coloured fill, while a white, grey or black
/// one stays. Its date and its lock stay as they are, and a locked one is recoloured too. Refused,
/// with nothing changed, for one that can't be drawn again, such as another program's stamp.
pub fn recolour(doc: &mut Document, r: ObjRef, colour: Rgb) -> Result<(), AnnotError> {
    let before = annot_dict(doc, r);
    let result = recolour_unlocked(doc, r, colour);
    if result.is_err() {
        doc.set(r, Object::Dict(before));
    }
    result
}

fn recolour_unlocked(doc: &mut Document, r: ObjRef, colour: Rgb) -> Result<(), AnnotError> {
    let d = annot_dict(doc, r);
    let tone = if d.name(b"Subtype") == Some(b"Highlight") { Tone::Light } else { Tone::Full };
    let fill: Vec<f64> = d
        .get(b"IC")
        .map(|c| doc.resolve(c))
        .and_then(|c| c.as_array().map(|a| a.iter().filter_map(|v| doc.resolve(v).as_f64()).collect()))
        .unwrap_or_default();
    let flags = annotation_flags(doc, &d);
    let stored = d.get(b"F").cloned();
    doc.update_dict(r, |d| {
        if flags & FLAG_LOCKED != 0 {
            d.set(b"F".to_vec(), Object::Int(flags & !FLAG_LOCKED));
        }
        crate::figure::follow_line(d);
        if !neutral(&fill) {
            d.set(b"IC".to_vec(), Object::Array(Tone::Light.of(colour).map(Object::Real).to_vec()));
        }
    })?;
    let change = StyleChange { color: Some(tone.of(colour)), opacity: None, width: None, endings: None };
    style_one(doc, r, change, &Meta { date: None, id: String::new() })?;
    if let Some(flags) = stored {
        doc.update_dict(r, |d| d.set(b"F".to_vec(), flags))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pdfcraft_cos::Dict;
    use pdfcraft_testkit::Pdf;

    use super::*;

    const NOTE: ObjRef = ObjRef { num: 4, generation: 0 };

    fn with(annot: &str) -> Document {
        let pdf = Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] >>")
            .obj("<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>")
            .obj(format!("<< /Type /Annot /M (D:20260101) /NM (n) {annot} >>"));
        Document::open(Arc::new(pdf.build())).unwrap()
    }

    fn numbers(d: &Dict, key: &[u8]) -> Vec<f64> {
        d.get(key).and_then(Object::as_array).into_iter().flatten().filter_map(Object::as_f64).collect()
    }

    #[test]
    fn only_the_colour_changes_even_of_a_locked_comment() {
        let mut doc = with("/Subtype /Square /Rect [10 10 90 90] /C [1 0 0] /IC [1 1 1] /F 132 /Contents (x)");
        let before = annot_dict(&doc, NOTE);
        recolour(&mut doc, NOTE, [0.0, 0.0, 1.0]).unwrap();
        let after = annot_dict(&doc, NOTE);
        assert_eq!(numbers(&after, b"C"), [0.0, 0.0, 1.0]);
        for key in [b"M".as_slice(), b"NM", b"F", b"IC", b"Rect", b"Contents"] {
            assert_eq!(after.get(key), before.get(key), "{}", String::from_utf8_lossy(key));
        }
        assert!(after.contains(b"AP"), "drawn in its new colour");
    }

    #[test]
    fn a_highlight_and_a_coloured_fill_are_lighter_than_the_line() {
        let mut doc = with("/Subtype /Highlight /Rect [0 0 50 20] /QuadPoints [0 20 50 20 0 0 50 0] /C [1 1 0]");
        recolour(&mut doc, NOTE, [0.6, 0.0, 0.0]).unwrap();
        let light = numbers(&annot_dict(&doc, NOTE), b"C");
        assert!(light.iter().all(|v| *v > 0.5) && light[0] > light[1], "{light:?}");

        let mut doc = with("/Subtype /Circle /Rect [0 0 50 50] /C [1 0 0] /IC [1 0.5 0.5]");
        recolour(&mut doc, NOTE, [0.0, 0.0, 0.8]).unwrap();
        let d = annot_dict(&doc, NOTE);
        assert_eq!(numbers(&d, b"C"), [0.0, 0.0, 0.8]);
        assert!(numbers(&d, b"IC")[0] > 0.5 && numbers(&d, b"IC")[2] > numbers(&d, b"IC")[0]);
    }

    #[test]
    fn one_that_cannot_be_drawn_again_stays_as_it_is() {
        let mut doc = with("/Subtype /Stamp /Name /Theirs /Rect [0 0 50 50] /C [1 0 0] /F 128");
        let before = annot_dict(&doc, NOTE);
        assert!(recolour(&mut doc, NOTE, [0.0, 0.0, 1.0]).is_err());
        assert_eq!(annot_dict(&doc, NOTE), before);
    }
}
