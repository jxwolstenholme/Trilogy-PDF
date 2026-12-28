//! Measuring a room from one point in it, for the window and the automation tools alike.
use std::sync::Arc;

use crate::measure::rooms::{self, NoRoom, Options, Room};
use crate::measure::{
    Extras, Kind, NewMeasurement, Point, Scale,
    snap::{Geometry, Limits},
};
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
    /// The room as it is counted now.
    pub room: Room,
    pub scale: Scale,
    /// As it was found, which every choice starts from.
    base: Arc<Room>,
}

impl FoundRoom {
    fn new(page: usize, room: Room, scale: Scale) -> Self {
        Self { page, base: Arc::new(room.clone()), room, scale }
    }
    /// Count the part numbered `part` (from 0) as floor, or leave it out. False, changing nothing, when there is no such part
    /// or no plain outline would be left.
    pub fn count_part(&mut self, part: usize, floor: bool) -> bool {
        let mut counted: Vec<bool> = self.room.parts.iter().map(|p| p.counted).collect();
        let Some(slot) = counted.get_mut(part) else { return false };
        *slot = floor;
        let chosen = self.base.choose(&counted);
        chosen.map(|room| self.room = room).is_some()
    }
    /// What the part numbered `part` (from 0) measures.
    pub fn part_reading(&self, part: usize) -> Option<crate::measure::Reading> {
        let part = self.room.parts.get(part)?;
        let extras = Extras { cutouts: part.holes.clone(), ..Extras::default() };
        crate::measure::reading_with(Kind::Area, &part.outline, &self.scale, &extras).ok()
    }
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
    /// The layers switched off in the view: nothing snaps to their lines, and a room has no walls in them.
    pub(crate) fn hidden_layers(&self) -> std::collections::HashSet<pdfcraft_cos::ObjRef> {
        self.info.layers.iter().filter(|l| !l.visible).map(|l| pdfcraft_cos::ObjRef::new(l.id.0, l.id.1)).collect()
    }
    /// Which layers are switched off, as a number that changes with them: lines read from a page hold for one.
    pub fn layers_shown(&self) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        self.info.layers.iter().for_each(|l| (l.id, l.visible).hash(&mut hash));
        hash.finish()
    }

    /// Find the room round `click` (user space) on `page`, as work to run away from the window. It works on the document as
    /// it is now; `lines` are the page's, from an earlier search of the same content with
    /// the same layers on ([`Self::layers_shown`]).
    pub fn room_job(
        &self,
        page: usize,
        click: Point,
        options: Options,
        lines: Option<Arc<Geometry>>,
    ) -> impl FnOnce() -> RoomSearch + Send + 'static {
        let cos = self.editor.as_ref().map(|e| e.cos.clone());
        let off = self.hidden_layers();
        move || {
            let Some(cos) = cos else { return RoomSearch { lines: None, found: Err(NoRoom::NoPage) } };
            // Without a scale there is nothing to look for.
            if let Ok(None) = crate::measure::scale_set_at(&cos, page, click) {
                return RoomSearch { lines, found: Err(NoRoom::NoScale) };
            }
            let read = lines.or_else(|| crate::measure::snap::geometry_shown(&cos, page, Limits::DEFAULT, off).ok().map(Arc::new));
            let Some(lines) = read else { return RoomSearch { lines: None, found: Err(NoRoom::NoPage) } };
            let found = rooms::find_on_page(&cos, page, &lines, click, options).map(|(room, scale)| FoundRoom::new(page, room, scale));
            RoomSearch { lines: Some(lines), found }
        }
    }
}
