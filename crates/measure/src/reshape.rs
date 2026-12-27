//! Moving the corners of an area or a volume that is already saved.
use pdfcraft_annot::Meta;
use pdfcraft_cos::{Dict, Document};

use crate::{Extras, Point, Result, Scale, cutouts, distance, invalid, open_polygon};

/// Points this close to where they were haven't been moved: a view keeps them less exactly than the file does.
const STILL: f64 = 0.002;

/// The kind of the measurement `d`, if its corners can be moved.
fn shaped(doc: &Document, d: &Dict) -> Option<crate::Kind> {
    crate::claimed_kind(doc, d).filter(|k| k.is_polygon()).filter(|_| d.contains(b"Measure"))
}

/// Whether the annotation at `page` and `index` is an area or a volume, whose corners [`set_outline`] moves.
pub fn is_shaped(doc: &Document, page: usize, index: usize) -> bool {
    crate::annot(doc, page, index).is_ok_and(|(_, d)| shaped(doc, &d).is_some())
}

/// Give the area or volume at `page` and `index` the corners `points` (user space), and work its value out again. What is
/// cut out of it stays where it is, and so do its scale, depth, description, layer and look.
pub fn set_outline(doc: &mut Document, page: usize, index: usize, points: &[Point], meta: &Meta) -> Result<()> {
    let (_, d) = crate::annot(doc, page, index)?;
    let kind = shaped(doc, &d).ok_or_else(|| invalid("only an area or a volume has corners to move"))?;
    if crate::extras::locked(doc, &d) {
        return Err(invalid("the measurement is locked"));
    }
    let scale = Scale::read(doc, d.get(b"Measure").ok_or_else(|| invalid("measurement has no scale"))?)?;
    let was = crate::vertices(doc, &d, kind)?;
    let mut points = still(points, &was);
    // One saved with its first corner again at the end has that corner twice: both go where either went.
    if open_polygon(&was).len() < was.len()
        && points.len() == was.len()
        && let Some(end) = points.pop()
        && let (Some(first), Some(old)) = (points.first_mut(), was.first())
        && *first == *old
    {
        *first = end;
    }
    let points = open_polygon(&points).to_vec();
    let extras = Extras::read(doc, &d, kind)?;
    let info = crate::reading_with(kind, &points, &scale, &extras)?;
    if !extras.cutouts.is_empty() && info.area <= info.gross.unwrap_or(info.area) * 1e-9 {
        return Err(invalid("the cut-outs leave nothing of the area"));
    }
    pdfcraft_annot::set_measured_points(doc, page, index, &points, meta).map_err(|e| invalid(&e.to_string()))?;
    let (r, mut d) = crate::annot(doc, page, index)?;
    // The new box has no room for the caption yet.
    if let Some(rect) = crate::extras::widened(doc, &d, &info.label, 16.0) {
        d.set(b"Rect".to_vec(), rect);
    }
    crate::extras::restate(doc, (r, d), &info, &scale, &extras, meta)
}

/// [`cutouts::set_cutouts`] with the corners that weren't moved exactly where they were.
pub fn set_holes(doc: &mut Document, page: usize, index: usize, holes: &[Vec<Point>], meta: &Meta) -> Result<()> {
    let (_, d) = crate::annot(doc, page, index)?;
    let had = cutouts::read(doc, &d)?;
    let holes: Vec<Vec<Point>> = holes.iter().enumerate().map(|(i, h)| still(h, had.get(i).map_or(&[], Vec::as_slice))).collect();
    cutouts::set_cutouts(doc, page, index, &holes, meta)
}

fn still(points: &[Point], was: &[Point]) -> Vec<Point> {
    if points.len() != was.len() {
        return points.to_vec();
    }
    points.iter().zip(was).map(|(new, old)| if distance(*new, *old) <= STILL { *old } else { *new }).collect()
}
