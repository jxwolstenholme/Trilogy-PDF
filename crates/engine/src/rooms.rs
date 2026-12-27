//! Measuring a room from one point in it, for the window and the automation tools alike.
use std::sync::Arc;

use crate::measure::rooms::{self, NoRoom, Options, Room};
use crate::measure::{Extras, Kind, NewMeasurement, Point, Scale, snap::Geometry};
use crate::{Document, Edit, Style};

/// What a search for a room gave.
pub struct RoomSearch {
    /// The page's lines, for the next search on it; `None` when the page couldn't be read.
    pub lines: Option<Arc<Geometry>>,
    pub found: Result<FoundRoom, NoRoom>,
}

/// A room that was found, not yet measured in the document.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundRoom {
    pub page: usize,
    pub room: Room,
    pub scale: Scale,
}

impl FoundRoom {
    /// The parts taken off its area: the columns and other closed shapes inside, or none.
    fn extras(&self, cut_out: bool, deduct: bool) -> Extras {
        Extras { deduct, cutouts: if cut_out { self.room.shapes.clone() } else { Vec::new() }, ..Extras::default() }
    }
    pub fn reading(&self, cut_out: bool, deduct: bool) -> Result<crate::measure::Reading, String> {
        crate::measure::reading_with(Kind::Area, &self.room.outline, &self.scale, &self.extras(cut_out, deduct)).map_err(|e| e.to_string())
    }
    /// The edit that adds it as an area.
    pub fn edit(&self, cut_out: bool, deduct: bool, style: Style, label: &str, author: &str) -> Edit {
        Edit::AddMeasurement(NewMeasurement {
            page: self.page,
            kind: Kind::Area,
            points: self.room.outline.clone(),
            scale: self.scale.clone(),
            style,
            label: label.into(),
            author: author.into(),
            extras: self.extras(cut_out, deduct),
        })
    }
}

impl Document {
    /// Find the room round `click` (user space) on `page`, as work to run away from the window. It works on the document as
    /// it is now; `lines` are the page's, from an earlier search of the same content.
    pub fn room_job(
        &self,
        page: usize,
        click: Point,
        options: Options,
        lines: Option<Arc<Geometry>>,
    ) -> impl FnOnce() -> RoomSearch + Send + 'static {
        let cos = self.editor.as_ref().map(|e| e.cos.clone());
        move || {
            let Some(cos) = cos else { return RoomSearch { lines: None, found: Err(NoRoom::NoPage) } };
            // Without a scale there is nothing to look for.
            if let Ok(None) = crate::measure::scale_set_at(&cos, page, click) {
                return RoomSearch { lines, found: Err(NoRoom::NoScale) };
            }
            let read = lines.or_else(|| crate::measure::snap::geometry(&cos, page).ok().map(Arc::new));
            let Some(lines) = read else { return RoomSearch { lines: None, found: Err(NoRoom::NoPage) } };
            let found = rooms::find_on_page(&cos, page, &lines, click, options).map(|(room, scale)| FoundRoom { page, room, scale });
            RoomSearch { lines: Some(lines), found }
        }
    }
}
