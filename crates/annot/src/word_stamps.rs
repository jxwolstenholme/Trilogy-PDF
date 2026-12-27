//! Stamps made of words in a coloured frame: how large they are, and ink that can be read.

use super::Rgb;
use super::appearance::stamp_text_width;
use pdfcraft_fonts::Std14;

/// The height of a stamp with a line under its words, and of one without.
pub(crate) const SIGNED_HEIGHT: f64 = 42.0;
pub(crate) const PLAIN_HEIGHT: f64 = 30.0;
/// The line's text height as a share of the stamp's.
pub(crate) const LINE_TEXT: f64 = 0.22;
/// The widest and narrowest a stamp is placed: what doesn't fit is drawn smaller.
const MAX_WIDTH: f64 = 340.0;
const MIN_WIDTH: f64 = 80.0;
/// The room beside the line, left and right together.
const LINE_ROOM: f64 = 16.0;
/// The least contrast between a stamp's ink and its background (WCAG 2.2, 1.4.3).
const READABLE: f64 = 4.5;

/// The size (points) of a stamp of `words`, with the line `by` under them if any, as placed with a click.
pub fn words_stamp_size(words: &str, by: Option<&str>) -> (f64, f64) {
    let label = stamp_text_width(Std14::HelveticaBold, words, 16.0) + 24.0;
    let line = by.map_or(0.0, |b| stamp_text_width(Std14::Helvetica, b, SIGNED_HEIGHT * LINE_TEXT) + LINE_ROOM);
    (label.max(line).clamp(MIN_WIDTH, MAX_WIDTH), if by.is_some() { SIGNED_HEIGHT } else { PLAIN_HEIGHT })
}

/// Whether the line `by` is drawn at no less than two thirds of its usual height.
pub fn stamp_line_fits(by: &str) -> bool {
    stamp_text_width(Std14::Helvetica, by, SIGNED_HEIGHT * LINE_TEXT * 2.0 / 3.0) + LINE_ROOM <= MAX_WIDTH
}

/// A stamp's background: a light tint of its ink.
pub(crate) fn stamp_tint(ink: Rgb) -> Rgb {
    ink.map(|v| 1.0 - (1.0 - v) * 0.12)
}

/// The contrast between a stamp's ink and its own background, 1 to 21.
pub fn stamp_contrast(ink: Rgb) -> f64 {
    let luminance = |c: Rgb| {
        let [r, g, b] = c.map(|v| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    (luminance(stamp_tint(ink)) + 0.05) / (luminance(ink) + 0.05)
}

/// `ink`, darkened as far as it takes to read as a stamp's words. Anything out of range is brought into it.
pub fn readable_ink(ink: Rgb) -> Rgb {
    let mut ink = ink.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
    // Black reads, so darkening ends well before this many steps.
    for _ in 0..64 {
        if stamp_contrast(ink) >= READABLE {
            break;
        }
        ink = ink.map(|v| v * 0.95);
    }
    ink
}
