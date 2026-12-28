//! The area schedule: every measured area in m² and sq ft with what it is for, and what the areas
//! add up to by basis, floor and use.
//!
//! An area is worked out with the scale its page has where it starts, or with the scale it was
//! saved with when the page has none there. One measured before any scale was set reads as its size
//! on paper; it is listed without a figure and kept out of the totals.
use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use serde::Serialize;

use crate::details::{Basis, shown};
use crate::length::LengthUnit;
use crate::{Kind, Listing, Measurement, Point, Scale};

/// 10.7639104167…: a foot is 0.3048 m exactly.
const SQ_FT_PER_M2: f64 = 1.0 / (0.3048 * 0.3048);
const POINT_IN_METRES: f64 = 0.0254 / 72.0;

/// Whether an area counts in the totals, or why it doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Counted,
    /// Its page has no scale and it brought none of its own.
    NoScale,
    /// Its scale is in a unit that can't be converted.
    UnknownUnit,
}

/// One measured area.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Row {
    pub page: usize,
    pub index: usize,
    pub name: String,
    pub floor: String,
    #[serde(rename = "use")]
    pub usage: String,
    pub basis: Option<Basis>,
    /// After cut-outs; below zero for one deducted from the total. `None` when it isn't counted.
    pub m2: Option<f64>,
    #[serde(rename = "sq_ft")]
    pub ft2: Option<f64>,
    pub status: Status,
    pub deduct: bool,
    pub cutouts: usize,
    /// The page's scale has changed since the figure on the drawing was written.
    pub outdated: bool,
    /// Its layer isn't shown.
    pub hidden: bool,
}

/// What some areas add up to, unrounded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Sum {
    pub areas: usize,
    pub m2: f64,
    #[serde(rename = "sq_ft")]
    pub ft2: f64,
}

/// The totals of the areas with one floor or use, each basis by itself; a basis no counted area has is `None`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Group {
    /// As first written; empty for the areas that give none.
    pub name: String,
    pub gia: Option<Sum>,
    pub nia: Option<Sum>,
    pub gea: Option<Sum>,
    pub no_basis: Option<Sum>,
    /// Areas listed but not counted.
    pub left_out: usize,
    /// A gross or net area is among those left out.
    #[serde(skip)]
    ratio_incomplete: bool,
}
impl Group {
    /// The totals there are, by basis; those of no basis last.
    pub fn sums(&self) -> impl Iterator<Item = (Option<Basis>, Sum)> {
        [(Some(Basis::Gia), self.gia), (Some(Basis::Nia), self.nia), (Some(Basis::Gea), self.gea), (None, self.no_basis)]
            .into_iter()
            .filter_map(|(basis, sum)| Some((basis, sum?)))
    }

    fn take(&mut self, row: &Row) {
        let Some(m2) = row.m2 else {
            self.left_out = self.left_out.saturating_add(1);
            self.ratio_incomplete |= matches!(row.basis, Some(Basis::Gia | Basis::Nia));
            return;
        };
        let slot = match row.basis {
            Some(Basis::Gia) => &mut self.gia,
            Some(Basis::Nia) => &mut self.nia,
            Some(Basis::Gea) => &mut self.gea,
            None => &mut self.no_basis,
        };
        let sum = slot.get_or_insert_default();
        sum.areas = sum.areas.saturating_add(1);
        sum.m2 += m2;
        sum.ft2 = sum.m2 * SQ_FT_PER_M2;
    }

    /// Net over gross area. `None` without both, or while one of them has areas left out: the
    /// figure would be wrong.
    fn net_to_gross(&self) -> Option<f64> {
        let (nia, gia) = (self.nia?.m2, self.gia?.m2);
        (!self.ratio_incomplete && nia > 0.0 && gia > 0.0).then_some(nia / gia).filter(|r| r.is_finite())
    }
}

/// A floor's totals.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Floor {
    #[serde(flatten)]
    pub group: Group,
    pub net_to_gross: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Schedule {
    pub rows: Vec<Row>,
    /// Every area, by basis.
    pub overall: Group,
    pub net_to_gross: Option<f64>,
    /// In the order they first come up, areas without one last.
    pub floors: Vec<Floor>,
    pub uses: Vec<Group>,
    /// Areas listed without a scale.
    pub no_scale: usize,
    /// Areas listed whose scale's unit can't be converted.
    pub unknown_unit: usize,
    /// Areas whose figure on the drawing is of an older scale.
    pub outdated: usize,
    /// Areas in the file that can't be read, so are missing here, and the pages they are on.
    pub unreadable: usize,
    #[serde(skip)]
    pub unreadable_pages: Vec<usize>,
    /// Circles and rectangles another program measured, which are not listed, and their pages.
    pub shapes: usize,
    #[serde(skip)]
    pub shape_pages: Vec<usize>,
    /// Counted areas whose layer isn't shown.
    pub hidden: usize,
    /// The file has more measurements than are read.
    pub truncated: bool,
}

/// The schedule of the areas in `listing`, which is of `doc`.
pub fn schedule(doc: &Document, listing: &Listing) -> Schedule {
    schedule_hiding(doc, listing, &[])
}

/// [`schedule`], while the layers `hidden` (their optional content groups) aren't shown.
pub fn schedule_hiding(doc: &Document, listing: &Listing, hidden: &[ObjRef]) -> Schedule {
    let mut pages = Pages { pages: pdfcraft_model::pages(doc), scales: HashMap::new() };
    let mut rows: Vec<Row> = listing.measurements.iter().filter(|m| m.reading.kind == Kind::Area).map(|m| row(doc, m, &mut pages)).collect();
    if !hidden.is_empty() {
        for r in rows.iter_mut().filter(|r| r.m2.is_some()) {
            let layer = pages.annotation(doc, r.page, r.index, |d| d.get(b"OC").and_then(Object::as_ref));
            r.hidden = layer.is_some_and(|layer| hidden.contains(&layer));
        }
    }
    let mut out = Schedule { rows, truncated: listing.truncated, ..Schedule::default() };
    for u in &listing.unsupported {
        if pages.annotation(doc, u.page, u.index, |d| crate::claimed_kind(doc, d)) == Some(Kind::Area) {
            out.unreadable = out.unreadable.saturating_add(1);
            out.unreadable_pages.push(u.page);
        }
    }
    out.unreadable_pages.dedup();
    pages.shapes(doc, &mut out);
    let (mut floors, mut uses) = (Groups::default(), Groups::default());
    for row in &out.rows {
        out.overall.take(row);
        floors.of(&row.floor).take(row);
        uses.of(&row.usage).take(row);
        match row.status {
            Status::NoScale => out.no_scale += 1,
            Status::UnknownUnit => out.unknown_unit += 1,
            Status::Counted => {}
        }
        out.outdated += usize::from(row.outdated);
        out.hidden += usize::from(row.hidden);
    }
    // An area that is missing may be of any floor and either basis.
    let whole = !out.truncated && out.unreadable == 0;
    let ratio = |g: &Group| g.net_to_gross().filter(|_| whole);
    out.net_to_gross = ratio(&out.overall);
    out.floors = floors.finish().into_iter().map(|group| Floor { net_to_gross: ratio(&group), group }).collect();
    out.uses = uses.finish();
    out
}

/// Totals by a text, whatever its capitals and spacing.
#[derive(Default)]
struct Groups {
    all: Vec<Group>,
    at: HashMap<String, usize>,
    unnamed: Group,
    any_unnamed: bool,
}
impl Groups {
    fn of(&mut self, name: &str) -> &mut Group {
        let key = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        if key.is_empty() {
            self.any_unnamed = true;
            return &mut self.unnamed;
        }
        let next = self.all.len();
        let at = *self.at.entry(key).or_insert(next);
        if at == next {
            self.all.push(Group { name: name.to_owned(), ..Group::default() });
        }
        self.all.get_mut(at).unwrap_or(&mut self.unnamed)
    }
    fn finish(mut self) -> Vec<Group> {
        self.all.extend(self.any_unnamed.then_some(self.unnamed));
        self.all
    }
}

/// The viewports of the pages asked about, each scale read once.
struct Pages {
    pages: Vec<pdfcraft_model::Page>,
    scales: HashMap<usize, Vec<crate::Viewport>>,
}
impl Pages {
    /// The scale `page` has for `points`, by the rule of [`crate::scale_for`]; `None` where none is set or it can't
    /// be read.
    fn scale(&mut self, doc: &Document, page: usize, points: &[Point]) -> Option<&Scale> {
        let found = self.pages.get(page)?;
        let at = crate::scale_point(doc, found, points)?;
        let set = self.scales.entry(page).or_insert_with(|| crate::viewports(doc, found));
        set.iter().find(|(b, _)| crate::within(b, at)).and_then(|(_, scale)| scale.as_ref())
    }
    /// What `of` makes of the annotation at (`page`, `index`).
    fn annotation<T>(&self, doc: &Document, page: usize, index: usize, of: impl FnOnce(&Dict) -> Option<T>) -> Option<T> {
        let all = doc.resolve(self.pages.get(page)?.dict.get(b"Annots")?);
        let one = doc.resolve(all.as_array()?.get(index)?);
        of(one.as_dict()?)
    }
    /// Counts the circles and rectangles with a scale: other programs measure areas with them.
    fn shapes(&self, doc: &Document, out: &mut Schedule) {
        let mut left = crate::MAX_ANNOTATIONS;
        for (at, page) in self.pages.iter().enumerate() {
            let Some(all) = page.dict.get(b"Annots").map(|a| doc.resolve(a)) else { continue };
            let before = out.shapes;
            for one in all.as_array().into_iter().flatten().take(left) {
                let one = doc.resolve(one);
                let Some(d) = one.as_dict().filter(|d| d.contains(b"Measure")) else { continue };
                let subtype = d.get(b"Subtype").map(|s| doc.resolve(s));
                if matches!(subtype.as_deref().and_then(Object::as_name), Some(b"Circle" | b"Square")) && crate::claimed_kind(doc, d).is_none() {
                    out.shapes = out.shapes.saturating_add(1);
                }
            }
            left = left.saturating_sub(all.as_array().map_or(0, |a| a.len()));
            if out.shapes > before {
                out.shape_pages.push(at);
            }
        }
    }
    fn user_unit(&self, doc: &Document, page: usize) -> f64 {
        self.pages.get(page).map_or(1.0, |p| p.user_unit(doc))
    }
}

fn row(doc: &Document, m: &Measurement, pages: &mut Pages) -> Row {
    let saved = square_metres(m, &m.scale);
    let page_scale = pages.scale(doc, m.page, &m.points).cloned();
    let (status, area) = match &page_scale {
        Some(scale) => counted(square_metres(m, scale)),
        None if on_paper(&m.scale, pages.user_unit(doc, m.page)) => (Status::NoScale, None),
        None => counted(saved),
    };
    let sign = if m.extras.deduct { -1.0 } else { 1.0 };
    Row {
        page: m.page,
        index: m.index,
        name: shown(&m.label),
        floor: m.details.floor.clone(),
        usage: m.details.usage.clone(),
        basis: m.details.basis,
        m2: area.map(|a| a * sign),
        ft2: area.map(|a| a * SQ_FT_PER_M2 * sign),
        status,
        deduct: m.extras.deduct,
        cutouts: m.extras.cutouts.len(),
        outdated: saved.zip(area).is_some_and(|(was, is)| (was - is).abs() > is.abs() * 1e-6),
        hidden: false,
    }
}

fn counted(area: Option<f64>) -> (Status, Option<f64>) {
    (if area.is_some() { Status::Counted } else { Status::UnknownUnit }, area)
}

/// What is left of the area after its cut-outs, in m² by `scale`. `None` when a unit of the scale
/// isn't known, or its area unit doesn't agree with its length unit.
fn square_metres(m: &Measurement, scale: &Scale) -> Option<f64> {
    let on_page = m.reading.area / (m.scale.x * m.scale.y * m.scale.area_factor);
    let lengths = on_page * scale.x * scale.y;
    let by_length = metres(&scale.unit).map(|u| lengths * (scale.distance_factor * u).powi(2));
    let by_area = area_unit(&scale.area_unit).map(|u| lengths * scale.area_factor * u);
    match (by_length, by_area) {
        (Some(a), Some(b)) if (a - b).abs() > a.abs() * 0.01 => None,
        // The area unit is what the drawing says.
        (_, Some(a)) | (Some(a), None) => Some(a).filter(|a| a.is_finite()),
        (None, None) => None,
    }
}

/// Whether `scale` only gives sizes on paper, as measurements do until a scale is set: the paper
/// it was measured on, however its page has been resized since.
pub(crate) fn on_paper(scale: &Scale, user_unit: f64) -> bool {
    let paper = user_unit * POINT_IN_METRES;
    let full_size = |v: f64| metres(&scale.unit).is_some_and(|u| (v * scale.resized * scale.distance_factor * u - paper).abs() <= paper * 1e-6);
    full_size(scale.x) && full_size(scale.y)
}

/// Metres in one of the length unit `label` names, as scales and people write them.
fn metres(label: &str) -> Option<f64> {
    let label = label.trim().trim_end_matches('.').to_lowercase();
    let unit = match label.as_str() {
        "pt" => return Some(POINT_IN_METRES),
        "millimetre" | "millimetres" | "millimeter" | "millimeters" => LengthUnit::Millimeter,
        "centimetre" | "centimetres" | "centimeter" | "centimeters" => LengthUnit::Centimeter,
        "metre" | "metres" | "meter" | "meters" => LengthUnit::Meter,
        "kilometre" | "kilometres" | "kilometer" | "kilometers" => LengthUnit::Kilometer,
        "inch" | "inches" | "\"" => LengthUnit::Inch,
        "foot" | "feet" | "'" => LengthUnit::Foot,
        "yard" | "yards" => LengthUnit::Yard,
        "mile" | "miles" => LengthUnit::Mile,
        short => LengthUnit::from_label(short)?,
    };
    Some(unit.metres())
}

/// Square metres in one of the area unit `label` names: "m^2", "m²", "sq m", "sqm", "SF", "acres".
fn area_unit(label: &str) -> Option<f64> {
    let label = label.trim().to_lowercase();
    match label.as_str() {
        "ha" | "hectare" | "hectares" => return Some(10_000.0),
        "ac" | "acre" | "acres" => return Some(43_560.0 / SQ_FT_PER_M2),
        "sf" => return Some(1.0 / SQ_FT_PER_M2),
        "sm" => return Some(1.0),
        _ => {}
    }
    let length = ["^2", "²", "2"]
        .iter()
        .find_map(|end| label.strip_suffix(end))
        .or_else(|| ["square ", "sq.", "sq"].iter().find_map(|start| label.strip_prefix(start)))?;
    metres(length).map(|m| m * m)
}

/// Pages a note names before it leaves the rest out.
const PAGES_NAMED: usize = 5;

/// Something to know, as English to be translated: `{n}` stands for the count and `{pages}` for
/// [`Note::pages`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub count: usize,
    pub one: &'static str,
    pub many: &'static str,
    /// The numbers of the pages it is about, the first being 1.
    pub pages: String,
    /// Nothing is wrong or missing: it says how to read the figures.
    pub aside: bool,
}
impl Note {
    fn plain(text: &'static str) -> Self {
        Self::of(1, text, text)
    }
    fn of(count: usize, one: &'static str, many: &'static str) -> Self {
        Note { count, one, many, ..Note::default() }
    }
    fn on(self, pages: &[usize]) -> Self {
        let named: Vec<String> = pages.iter().take(PAGES_NAMED).map(|p| p.saturating_add(1).to_string()).collect();
        let rest = if pages.len() > PAGES_NAMED { ", …" } else { "" };
        Note { pages: format!("{}{rest}", named.join(", ")), ..self }
    }
}
impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = if self.count == 1 { self.one } else { self.many };
        f.write_str(&text.replace("{n}", &self.count.to_string()).replace("{pages}", &self.pages))
    }
}

/// Notes as one text.
pub fn joined(notes: &[Note]) -> String {
    notes.iter().map(Note::to_string).collect::<Vec<_>>().join("; ")
}

/// One cell of the schedule as a table.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Blank,
    /// What somebody typed.
    Text(String),
    /// The schedule's own wording.
    Fixed(&'static str),
    Notes(Vec<Note>),
    /// A page number.
    Whole(usize),
    /// Square metres or square feet.
    Area(f64),
    /// A fraction, shown as a percentage.
    Ratio(f64),
}

/// The schedule's columns; the headings are plain ASCII so a spreadsheet can't garble them.
pub const COLUMNS: [&str; 9] = ["Page", "Name", "Floor", "Use", "Basis", "m2", "sq ft", "Net to gross", "Notes"];

/// A row under [`COLUMNS`].
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub heading: bool,
    pub cells: Vec<Cell>,
}

/// The schedule as one table under [`COLUMNS`]: the areas, then the totals.
pub fn table(s: &Schedule) -> Vec<Line> {
    let text = |t: &str| if t.is_empty() { Cell::Blank } else { Cell::Text(t.to_owned()) };
    let line = |heading: bool, cells: Vec<Cell>| Line { heading, cells };
    let title = |t: &'static str| line(true, vec![Cell::Blank, Cell::Fixed(t)]);
    let gap = || line(false, Vec::new());
    let mut out: Vec<Line> = s
        .rows
        .iter()
        .map(|r| {
            let figure = |v: Option<f64>| v.map_or(Cell::Blank, Cell::Area);
            line(
                false,
                vec![
                    Cell::Whole(r.page.saturating_add(1)),
                    text(&r.name),
                    text(&r.floor),
                    text(&r.usage),
                    r.basis.map_or(Cell::Blank, |b| Cell::Fixed(b.name())),
                    figure(r.m2),
                    figure(r.ft2),
                    Cell::Blank,
                    Cell::Notes(row_notes(r)),
                ],
            )
        })
        .collect();
    let totals = |out: &mut Vec<Line>, g: &Group, floor: Cell, usage: Cell| {
        for (basis, sum) in g.sums() {
            let basis = Cell::Fixed(basis.map_or("No basis", Basis::name));
            out.push(line(
                false,
                vec![Cell::Blank, Cell::Fixed("Total"), floor.clone(), usage.clone(), basis, Cell::Area(sum.m2), Cell::Area(sum.ft2)],
            ));
        }
    };
    let named = |name: &str, none: &'static str| if name.is_empty() { Cell::Fixed(none) } else { Cell::Text(name.to_owned()) };
    out.extend([gap(), title("Totals by basis")]);
    totals(&mut out, &s.overall, Cell::Blank, Cell::Blank);
    out.extend([gap(), title("Totals by floor")]);
    for f in &s.floors {
        totals(&mut out, &f.group, named(&f.group.name, "No floor"), Cell::Blank);
    }
    out.extend([gap(), title("Totals by use")]);
    for g in &s.uses {
        totals(&mut out, g, Cell::Blank, named(&g.name, "No use"));
    }
    out.extend([gap(), title("Net to gross (NIA divided by GIA)")]);
    let mut ratio = |floor: Cell, g: &Group, ratio: Option<f64>, why: &'static str| {
        let blank = || Cell::Blank;
        out.push(line(
            false,
            vec![
                blank(),
                blank(),
                floor,
                blank(),
                blank(),
                blank(),
                blank(),
                ratio.map_or(Cell::Blank, Cell::Ratio),
                Cell::Fixed(if ratio.is_none() { no_ratio(s, g) } else { why }),
            ],
        ));
    };
    // Areas of floors with one of the two weigh on one side only.
    let uneven = s.floors.iter().any(|f| f.group.gia.is_some() != f.group.nia.is_some());
    let mixed = if uneven { "Some floors have only GIA or only NIA" } else { "" };
    ratio(Cell::Fixed("All floors"), &s.overall, s.net_to_gross, mixed);
    for f in &s.floors {
        ratio(named(&f.group.name, "No floor"), &f.group, f.net_to_gross, "");
    }
    out
}

/// The [`table`] with the [`notes`] below it, as a file needs it.
pub fn full_table(s: &Schedule) -> Vec<Line> {
    let mut out = table(s);
    let notes = notes(s);
    if !notes.is_empty() {
        out.push(Line { heading: false, cells: Vec::new() });
        out.push(Line { heading: true, cells: vec![Cell::Blank, Cell::Fixed("Notes")] });
        out.extend(notes.into_iter().map(|n| Line { heading: false, cells: vec![Cell::Blank, Cell::Notes(vec![n])] }));
    }
    out
}

/// What to know about one area.
fn row_notes(r: &Row) -> Vec<Note> {
    let mut out = Vec::new();
    match r.status {
        Status::NoScale => out.push(Note::plain("No scale")),
        Status::UnknownUnit => out.push(Note::plain("Unit not recognised")),
        Status::Counted => {}
    }
    if r.deduct {
        out.push(Note::plain("Deducted"));
    }
    if r.cutouts > 0 {
        out.push(Note::of(r.cutouts, "{n} cut-out taken off", "{n} cut-outs taken off"));
    }
    if r.outdated {
        out.push(Note::plain("Drawing shows a different figure"));
    }
    if r.hidden {
        out.push(Note::plain("On a hidden layer"));
    }
    out
}

/// Why the net to gross of `g` is blank.
fn no_ratio(s: &Schedule, g: &Group) -> &'static str {
    match (g.gia, g.nia) {
        _ if g.ratio_incomplete || s.truncated => "Some GIA or NIA areas are left out",
        _ if s.unreadable > 0 => "Some areas could not be read",
        (None, None) => "No GIA or NIA",
        (None, _) => "No GIA",
        (_, None) => "No NIA",
        _ => "GIA and NIA must be above zero",
    }
}

/// What the schedule leaves out and how to read it; empty when it lists nothing and nothing is missing.
pub fn notes(s: &Schedule) -> Vec<Note> {
    let counts = [
        Note::of(s.no_scale, "{n} area has no scale and is left out of the totals.", "{n} areas have no scale and are left out of the totals."),
        Note::of(
            s.unknown_unit,
            "{n} area is in a unit that is not recognised and is left out of the totals.",
            "{n} areas are in a unit that is not recognised and are left out of the totals.",
        ),
        Note::of(
            s.outdated,
            "{n} area has a different figure on the drawing. The schedule uses the scale its page has now; check which is right.",
            "{n} areas have a different figure on the drawing. The schedule uses the scale their page has now; check which is right.",
        ),
        Note::of(
            s.unreadable,
            "{n} area could not be read and is missing here: see page {pages}.",
            "{n} areas could not be read and are missing here: see page {pages}.",
        )
        .on(&s.unreadable_pages),
        Note::of(
            s.shapes,
            "{n} circle or rectangle area measured in another program is not listed: see page {pages}.",
            "{n} circle or rectangle areas measured in another program are not listed: see page {pages}.",
        )
        .on(&s.shape_pages),
        Note::of(s.hidden, "{n} area in the totals is on a hidden layer.", "{n} areas in the totals are on a hidden layer."),
    ];
    let mut out: Vec<Note> = counts.into_iter().filter(|n| n.count > 0).collect();
    if s.truncated {
        out.push(Note::plain("The file has too many measurements to read; some are missing here."));
    }
    if !s.rows.is_empty() {
        let rounding = Note::plain("The figures in the rows are rounded. Totals are worked out from the unrounded areas.");
        out.push(Note { aside: true, ..rounding });
    }
    out
}

/// The schedule as spreadsheet-safe CSV. It starts with a byte order mark, without which Excel
/// reads "é" and "£" as other letters.
pub fn csv(s: &Schedule) -> String {
    // Six decimals of a square metre: nothing anybody measures is lost, and sums don't end in float noise.
    let number = |v: f64| {
        let short = (v * 1e6).round() / 1e6;
        if short.is_finite() { (short + 0.0).to_string() } else { v.to_string() }
    };
    let mut out = format!("\u{feff}{}\r\n", COLUMNS.join(","));
    for l in full_table(s) {
        let mut cells: Vec<String> = l
            .cells
            .iter()
            .map(|c| match c {
                Cell::Blank => String::new(),
                Cell::Text(t) => crate::csv_field(t),
                Cell::Fixed(t) => (*t).to_owned(),
                Cell::Notes(n) if n.is_empty() => String::new(),
                Cell::Notes(n) => crate::csv_field(&joined(n)),
                Cell::Whole(n) => n.to_string(),
                Cell::Area(v) | Cell::Ratio(v) => number(*v),
            })
            .collect();
        cells.resize(COLUMNS.len(), String::new());
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}
