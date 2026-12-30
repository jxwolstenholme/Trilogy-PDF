//! Measurement tools share the engine's PDF user-space geometry and scale semantics.
use crate::{Args, Automation, Result, ToolError, failed};
use pdfcraft_engine::{
    Edit, Style,
    measure::{self, Extras, Kind, NewMeasurement, PageUnit, Scale, length::parse_length},
};
use serde_json::{Value, json};

/// The real-world `distance` and the scale's unit. A number is in `unit` (inches by default);
/// text is read as a drawing writes it (`55 5/8"`, `4'-7 1/2"`, `1200mm`), and a unit it names
/// becomes the scale's unit unless `unit` names a different one.
fn real_distance(a: &Args) -> Result<(Option<f64>, String)> {
    let unit = a.opt_str("unit")?;
    let Some(text) = a.get("distance").and_then(Value::as_str) else {
        return Ok((a.opt_num("distance")?, unit.unwrap_or("in").into()));
    };
    let typed = parse_length(text).map_err(failed)?;
    match (typed.unit.map(|u| u.label()), unit) {
        (Some(named), Some(given)) if !named.eq_ignore_ascii_case(given.trim()) => {
            Err(failed(format!("distance {text:?} is in {named} but unit is {given}; pass one or make them agree")))
        }
        (Some(named), _) => Ok((Some(typed.value), named.into())),
        (None, given) => Ok((Some(typed.value), given.unwrap_or("in").into())),
    }
}

/// A fitted circle in the page coordinates the caller's points are in (top-left origin, y down,
/// as displayed), like the points `measure_list` returns (#9393): the fit runs in PDF user space,
/// where y points up and the crop box, `/Rotate` and `/UserUnit` are not applied. The page's
/// transform is a turn and a uniform scale, so the radius and residual scale by its length factor.
fn circle_to_view(doc: &pdfcraft_engine::Document, page: usize, circle: &mut Option<measure::circle::Circle>) -> Result<()> {
    let Some(c) = circle.as_mut() else { return Ok(()) };
    let origin = doc.measurement_to_view(page, [0.0, 0.0]).map_err(failed)?;
    let unit = doc.measurement_to_view(page, [1.0, 0.0]).map_err(failed)?;
    let factor = measure::distance(origin, unit);
    c.center = doc.measurement_to_view(page, c.center).map_err(failed)?;
    c.radius *= factor;
    c.residual *= factor;
    Ok(())
}

/// The `depth` and `deduct` of an area or a volume.
fn extras(a: &Args) -> Result<Extras> {
    Ok(Extras { depth: a.opt_num("depth")?, deduct: a.opt_bool("deduct")?.unwrap_or(false), cutouts: Vec::new() })
}

/// How opaque an area's fill is when the call doesn't say, so that the drawing shows through it.
const FILL_OPACITY: f64 = 0.2;

/// How a measurement is drawn: the `color`, `width`, opacity and fill given, over [`Style::default`]'s blue line.
/// A count's dots are its line's width across.
fn measure_style(a: &Args, kind: Kind) -> Result<Style> {
    let mut style = Style { color: [0.0, 0.47, 0.84], ..Style::default() };
    if kind == Kind::Count {
        style.width = measure::COUNT_DOT;
    }
    if let Some(c) = a.opt_str("color")? {
        style.color = crate::comments::parse_color(c)?;
    }
    if let Some(w) = a.opt_num("width")? {
        if !(0.1..=100.0).contains(&w) {
            return Err(ToolError::InvalidArgs("width must be 0.1 to 100 points".into()));
        }
        style.width = w;
    }
    let part = |key: &str| match a.opt_num(key)? {
        Some(o) if !(0.0..=1.0).contains(&o) => Err(ToolError::InvalidArgs(format!("{key} must be 0 to 1"))),
        o => Ok(o),
    };
    style.opacity = part("opacity")?.unwrap_or(1.0);
    let (size, text) = (a.opt_num("font_size")?, a.opt_str("text_color")?);
    if (size.is_some() || text.is_some()) && kind == Kind::Count {
        return Err(ToolError::InvalidArgs("a count has no text: font_size and text_color don't apply to it".into()));
    }
    if let Some(size) = size {
        if !(1.0..=400.0).contains(&size) {
            return Err(ToolError::InvalidArgs("font_size must be 1\u{2013}400 pt".into()));
        }
        style.figure.size = size;
    }
    if let Some(c) = text {
        style.figure.color = Some(crate::comments::parse_color(c)?);
    }
    let (fill, tint) = (a.opt_str("fill")?, part("fill_opacity")?);
    if (fill.is_some() || tint.is_some()) && !kind.is_polygon() {
        return Err(ToolError::InvalidArgs("fill and fill_opacity apply to an area or a volume".into()));
    }
    if tint.is_some() && fill.is_none() {
        return Err(ToolError::InvalidArgs("fill_opacity needs a fill".into()));
    }
    if let Some(fill) = fill {
        style.fill = Some(crate::comments::parse_color(fill)?);
        style.fill_opacity = Some(tint.unwrap_or(FILL_OPACITY));
    }
    Ok(style)
}

/// `edit` on the layer the call names in `layer`, or as it is.
pub(crate) fn on_layer(a: &Args, edit: Edit) -> Result<Edit> {
    Ok(match a.opt_str("layer")? {
        Some(layer) => Edit::OnLayer { layer: layer.into(), edit: Box::new(edit) },
        None => edit,
    })
}

/// Leave out, or count in, the parts of `found` that the call names by number.
fn choose_parts(a: &Args, found: &mut pdfcraft_engine::FoundRoom) -> Result<()> {
    let named = |key: &str| -> Result<Vec<usize>> {
        let wrong = || ToolError::InvalidArgs(format!("{key} must list parts by number, from 1 to {}", found.room.parts.len()));
        let Some(given) = a.get(key).filter(|v| !v.is_null()) else { return Ok(Vec::new()) };
        let all = given.as_array().ok_or_else(wrong)?;
        let number =
            |v: &Value| v.as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1)).filter(|n| *n < found.room.parts.len());
        all.iter().map(|v| number(v).ok_or_else(wrong)).collect()
    };
    let (out, floor) = (named("leave_out")?, named("count_in")?);
    if out.iter().any(|n| floor.contains(n)) {
        return Err(ToolError::InvalidArgs("a part can't be both left out and counted in".into()));
    }
    for (n, counted) in out.into_iter().map(|n| (n, false)).chain(floor.into_iter().map(|n| (n, true))) {
        if !found.count_part(n, counted) {
            return Err(failed("no plain outline is left with that choice of parts"));
        }
    }
    Ok(())
}

/// The page and index of a saved measurement, and its cut-outs.
type Found = (usize, usize, Vec<Vec<measure::Point>>);

impl Automation {
    /// What the measurements on each layer add up to.
    pub(crate) fn measurement_totals(&self, a: &Args) -> Result<Value> {
        let all = self.doc(a)?.measurements().map_err(failed)?;
        Ok(json!({"totals":measure::totals(&all.measurements),"unsupported":all.unsupported.len(),"truncated":all.truncated}))
    }
    pub(crate) fn measurement_rescale(&mut self, a: &Args) -> Result<Value> {
        let page = if a.get("page").is_some() { Some(self.page(a)?) } else { None };
        self.apply(a, Edit::RescaleMeasurements { page })
    }
    /// Move comments and measurements to a layer, or off theirs.
    pub(crate) fn layer_assign(&mut self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let list = a.get("items").and_then(Value::as_array).ok_or_else(|| ToolError::InvalidArgs("items must be a list of {page, index}".into()))?;
        let items = list
            .iter()
            .map(|item| {
                let at = |key: &str| item.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
                match (at("page"), at("index")) {
                    (Some(page), Some(index)) if page < doc.info.pages.len() => Ok((page, index)),
                    _ => Err(ToolError::InvalidArgs("each item needs a page of the document and an index, both from 1".into())),
                }
            })
            .collect::<Result<Vec<_>>>()?;
        self.apply(a, Edit::SetLayer { items, layer: a.opt_str("layer")?.map(Into::into) })
    }
    fn measurement_points(&self, a: &Args) -> Result<(usize, Vec<measure::Point>)> {
        let page = self.page(a)?;
        let points = self.points_on(a, page, a.get("points"))?;
        Ok((page, points))
    }
    /// A list of [x, y] on `page` in display points, in user space.
    fn points_on(&self, a: &Args, page: usize, list: Option<&Value>) -> Result<Vec<measure::Point>> {
        let arr = list.and_then(Value::as_array).ok_or_else(|| ToolError::InvalidArgs("points must be arrays of [x,y]".into()))?;
        if arr.len() > measure::MAX_POINTS {
            return Err(ToolError::InvalidArgs("at most 2048 measurement vertices are allowed".into()));
        }
        let mut points = Vec::new();
        for p in arr {
            let pair = p.as_array().filter(|p| p.len() == 2).ok_or_else(|| failed("each measurement point needs two coordinates"))?;
            let x = pair.first().and_then(Value::as_f64).ok_or_else(|| failed("invalid x coordinate"))?;
            let y = pair.get(1).and_then(Value::as_f64).ok_or_else(|| failed("invalid y coordinate"))?;
            if !x.is_finite() || !y.is_finite() || x.abs() > 1e9 || y.abs() > 1e9 {
                return Err(failed("measurement coordinates must be finite and within 1e9 points"));
            }
            points.push(self.doc(a)?.measurement_to_user(page, [x, y]).map_err(failed)?);
        }
        Ok(points)
    }
    /// The page, index and cut-outs of the saved area or volume the call names.
    fn measured_area(&self, a: &Args) -> Result<Found> {
        self.measured(a, |kind| kind.is_polygon())?.ok_or_else(|| failed("there is no saved area or volume at that page and index"))
    }
    /// The page, index and cut-outs of the saved measurement the call names, when it is of a kind `which` takes.
    fn measured(&self, a: &Args, which: fn(Kind) -> bool) -> Result<Option<Found>> {
        let page = self.page(a)?;
        let index = a
            .opt_int("index")?
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1))
            .ok_or_else(|| ToolError::InvalidArgs("index must be 1 or more, as measure_list numbers it".into()))?;
        let all = self.doc(a)?.measurements().map_err(failed)?;
        let found = all.measurements.into_iter().find(|m| m.page == page && m.index == index && which(m.reading.kind));
        Ok(found.map(|m| (page, index, m.extras.cutouts)))
    }
    /// Move the points of a saved measurement, and with `cutouts` those of what is cut out of an area.
    pub(crate) fn measurement_reshape(&mut self, a: &Args) -> Result<Value> {
        let (page, index, had) = match a.get("cutouts") {
            Some(_) => self.measured_area(a)?,
            None => self.measured(a, |_| true)?.ok_or_else(|| failed("there is no saved measurement at that page and index"))?,
        };
        let points = self.points_on(a, page, a.get("points"))?;
        let edit = if let Some(outlines) = a.get("cutouts") {
            let outlines = outlines.as_array().filter(|l| l.len() <= measure::MAX_POINTS);
            let outlines = outlines.ok_or_else(|| ToolError::InvalidArgs("cutouts must be a list of outlines, each a list of [x,y]".into()))?;
            let cutouts = outlines.iter().map(|o| self.points_on(a, page, Some(o))).collect::<Result<Vec<_>>>()?;
            if cutouts.len() != had.len() {
                let had = if had.len() == 1 { "1 cut-out".to_owned() } else { format!("{} cut-outs", had.len()) };
                return Err(ToolError::InvalidArgs(format!(
                    "the area has {had} and cutouts lists {}: list every one, in order, or leave cutouts out to keep them as they are; \
                     measure_cutout_remove takes one away and measure_cutout adds one",
                    cutouts.len()
                )));
            }
            Edit::ReshapeArea { page, index, points, cutouts }
        } else {
            Edit::ReshapeAnnotation { page, index, points }
        };
        self.apply_area(a, page, index, edit)
    }
    pub(crate) fn measurement_cutout(&mut self, a: &Args) -> Result<Value> {
        let (page, index, mut cutouts) = self.measured_area(a)?;
        let new = a.get("cutouts").and_then(Value::as_array).filter(|l| !l.is_empty() && l.len() <= measure::MAX_POINTS);
        for outline in new.ok_or_else(|| ToolError::InvalidArgs("cutouts must be a list of outlines, each a list of [x,y]".into()))? {
            cutouts.push(self.points_on(a, page, Some(outline))?);
        }
        self.apply_cutouts(a, page, index, cutouts)
    }
    pub(crate) fn measurement_cutout_remove(&mut self, a: &Args) -> Result<Value> {
        let (page, index, mut cutouts) = self.measured_area(a)?;
        if cutouts.is_empty() {
            return Err(failed("nothing is cut out of this measurement"));
        }
        match a.opt_int("cutout")? {
            Some(n) => match usize::try_from(n).ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < cutouts.len()) {
                Some(at) => drop(cutouts.remove(at)),
                None => return Err(ToolError::InvalidArgs(format!("cutout must be 1 to {}", cutouts.len()))),
            },
            None => cutouts.clear(),
        }
        self.apply_cutouts(a, page, index, cutouts)
    }
    fn apply_cutouts(&mut self, a: &Args, page: usize, index: usize, cutouts: Vec<Vec<measure::Point>>) -> Result<Value> {
        self.apply_area(a, page, index, Edit::SetCutouts { page, index, cutouts })
    }
    /// Apply `edit` to an area, and say what it then measures.
    fn apply_area(&mut self, a: &Args, page: usize, index: usize, edit: Edit) -> Result<Value> {
        let mut out = self.apply(a, edit)?;
        let all = self.doc(a)?.measurements().map_err(failed)?;
        if let Some(m) = all.measurements.iter().find(|m| m.page == page && m.index == index) {
            out["reading"] = json!(m.reading);
            out["cutouts"] = json!(m.extras.cutouts.len());
        }
        Ok(out)
    }
    pub(crate) fn measurement_add(&mut self, a: &Args, kind: Kind) -> Result<Value> {
        let (page, points) = self.measurement_points(a)?;
        let scale = self.doc(a)?.measurement_scale_for(page, &points).map_err(failed)?;
        let edit = Edit::AddMeasurement(NewMeasurement {
            page,
            kind,
            points,
            scale,
            style: measure_style(a, kind)?,
            label: a.opt_str("label")?.unwrap_or("").into(),
            author: a.opt_str("author")?.unwrap_or(super::comments::DEFAULT_AUTHOR).into(),
            extras: extras(a)?,
        });
        self.apply(a, on_layer(a, edit)?)
    }
    /// The room round a point: what it measures, or with `add` the area itself.
    pub(crate) fn measurement_room(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let [x, y] = a.nums::<2>("at")?.ok_or_else(|| ToolError::InvalidArgs("at must be [x, y], a point inside the room".into()))?;
        let doc = self.doc(a)?;
        let at = doc.measurement_to_user(page, [x, y]).map_err(failed)?;
        let defaults = measure::rooms::Options::default();
        let given = a.opt_num("gap")?;
        let gap = match given {
            // In the scale's own unit, as every length is.
            Some(gap) => gap * doc.measurement_scale(page, at).map(|s| measure::rooms::metres(&s)).map_err(failed)?,
            None => defaults.gap,
        };
        let single_lines = a.opt_bool("single_lines")?.unwrap_or(defaults.single_lines);
        let cut_out = a.opt_bool("cut_out")?.unwrap_or(false);
        let deduct = a.opt_bool("deduct")?.unwrap_or(false);
        let style = measure_style(a, Kind::Area)?;
        let mut found = doc.room_job(page, at, measure::rooms::Options { gap, single_lines }, None)().found.map_err(failed)?;
        choose_parts(a, &mut found)?;
        let reading = found.reading(cut_out, deduct).map_err(failed)?;
        let shown = |ring: &[measure::Point]| ring.iter().map(|p| doc.measurement_to_view(page, *p).map_err(failed)).collect::<Result<Vec<_>>>();
        let room = &found.room;
        let part = |(i, p): (usize, &measure::rooms::Part)| -> Result<Value> {
            let holes = p.holes.iter().map(|h| shown(h)).collect::<Result<Vec<_>>>()?;
            Ok(json!({"part":i.saturating_add(1),"points":shown(&p.outline)?,"holes":holes,"counted":p.counted,"reading":found.part_reading(i)}))
        };
        let about = json!({
            "points": shown(&room.outline)?,
            "shapes": room.shapes.iter().map(|s| shown(s)).collect::<Result<Vec<_>>>()?,
            "openings": room.openings.iter().map(|o| shown(o)).collect::<Result<Vec<_>>>()?,
            // What may be wrong with it: worth passing on to whoever will use the area.
            "doubts": room.doubts.iter().map(|d| json!({"kind":d,"text":d.to_string()})).collect::<Vec<_>>(),
            // The stretches of the outline with no wall and no doorway to go by, which the check_edge doubt is about.
            "check": room.check.iter().map(|e| shown(e)).collect::<Result<Vec<_>>>()?,
            // What along the walls could be floor or wall, and how it is counted.
            "parts": room.parts.iter().enumerate().map(part).collect::<Result<Vec<_>>>()?,
            "reading": reading,
        });
        if !a.opt_bool("add")?.unwrap_or(false) {
            return Ok(json!({"added":false,"room":about}));
        }
        let edit =
            found.edit(cut_out, deduct, style, a.opt_str("label")?.unwrap_or(""), a.opt_str("author")?.unwrap_or(super::comments::DEFAULT_AUTHOR));
        let mut out = self.apply(a, on_layer(a, edit)?)?;
        out["added"] = json!(true);
        out["room"] = about;
        Ok(out)
    }
    pub(crate) fn measurement_info(&self, a: &Args) -> Result<Value> {
        let (page, points) = self.measurement_points(a)?;
        let kind = Kind::from_name(a.opt_str("type")?.unwrap_or("distance"))
            .ok_or_else(|| failed("type must be distance, perimeter, area, volume, count, angle, radius or diameter"))?;
        let scale = self.doc(a)?.measurement_scale_for(page, &points).map_err(failed)?;
        let mut reading = measure::reading_with(kind, &points, &scale, &extras(a)?).map_err(failed)?;
        circle_to_view(self.doc(a)?, page, &mut reading.circle)?;
        Ok(json!({"reading":reading,"scale":scale}))
    }
    pub(crate) fn measurement_list(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let all = doc.measurements().map_err(failed)?;
        let only = match a.opt_int("page")? {
            Some(n) => {
                let n = u64::try_from(n).ok().filter(|n| *n >= 1).ok_or_else(|| ToolError::InvalidArgs("page must be 1 or more".into()))?;
                let pages = doc.info.pages.len() as u64;
                if n > pages {
                    return Err(ToolError::InvalidArgs(format!("page {n} is out of range: the document has {pages} pages")));
                }
                Some((n - 1) as usize)
            }
            None => None,
        };
        let measurements: Vec<Value> = all
            .measurements
            .iter()
            .filter(|m| only.is_none_or(|p| m.page == p))
            .map(|m| -> Result<Value> {
                let mut reading = m.reading.clone();
                circle_to_view(doc, m.page, &mut reading.circle)?;
                let mut v = json!(m);
                v["reading"] = json!(reading);
                v["page"] = json!(m.page + 1);
                v["index"] = json!(m.index + 1);
                let points = m.points.iter().map(|p| doc.measurement_to_view(m.page, *p).map_err(failed)).collect::<Result<Vec<_>>>()?;
                v["points"] = json!(points);
                if !m.extras.cutouts.is_empty() {
                    let to_view = |ring: &Vec<measure::Point>| ring.iter().map(|p| doc.measurement_to_view(m.page, *p).map_err(failed)).collect();
                    let cutouts = m.extras.cutouts.iter().map(to_view).collect::<Result<Vec<Vec<measure::Point>>>>()?;
                    v["extras"]["cutouts"] = json!(cutouts);
                }
                Ok(v)
            })
            .collect::<Result<_>>()?;
        let unsupported: Vec<Value> = all
            .unsupported
            .iter()
            .filter(|u| only.is_none_or(|p| u.page == p))
            .map(|u| json!({"page":u.page.saturating_add(1),"index":u.index.saturating_add(1),"reason":u.reason}))
            .collect();
        Ok(json!({"count":measurements.len(),"measurements":measurements,"unsupported":unsupported,"truncated":all.truncated}))
    }
    pub(crate) fn measurement_scale(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let info = self.doc(a)?.info.pages.get(page).ok_or_else(|| failed("no such page"))?.clone();
        let precision = u8::try_from(a.opt_int("precision")?.unwrap_or(2)).map_err(|_| failed("precision must be between 0 and 6"))?;
        let (real, unit) = real_distance(a)?;
        let unit = unit.as_str();
        if ["points", "units_per_point", "page_distance"].iter().filter(|k| a.get(k).is_some()).count() > 1 {
            return Err(failed("pass one of calibration points, units_per_point or page_distance"));
        }
        if a.get("page_unit").is_some() && a.get("page_distance").is_none() {
            return Err(failed("page_unit is the unit of page_distance; pass page_distance too"));
        }
        let scale = if a.get("points").is_some() {
            let (_, points) = self.measurement_points(a)?;
            let [from, to] = points.as_slice() else {
                return Err(failed("scale calibration needs exactly two points"));
            };
            let length = real.ok_or_else(|| failed("calibration needs a real-world distance"))?;
            // The factor is per user-space unit; the ratio is worded per display point, which
            // spans `1 / UserUnit` of them.
            let scale = Scale::calibrate(*from, *to, length, unit, precision).map_err(failed)?;
            let per_point = scale.x / self.doc(a)?.page_user_unit(page);
            scale.worded_per_point(per_point).map_err(failed)?
        } else if let Some(page_distance) = a.opt_num("page_distance")? {
            // A ratio, "page_distance page_unit on the page = distance unit"; the page unit
            // defaults to the real-world one, as "1:50" means 1 mm = 50 mm.
            let page_unit = match a.opt_str("page_unit")? {
                Some(u) => PageUnit::from_label(u).ok_or_else(|| failed("page_unit must be pt, in, mm or cm"))?,
                None => PageUnit::from_label(unit).ok_or_else(|| failed("pass page_unit (pt, in, mm or cm) when unit is not one of them"))?,
            };
            let length = real.ok_or_else(|| failed("a scale ratio needs the real-world distance"))?;
            let from = self.doc(a)?.measurement_to_user(page, [0.0, 0.0]).map_err(failed)?;
            let to = self.doc(a)?.measurement_to_user(page, [1.0, 0.0]).map_err(failed)?;
            Scale::ratio(from, to, page_distance, page_unit, length, unit, precision).map_err(failed)?
        } else if let Some(factor) = a.opt_num("units_per_point")? {
            {
                let from = self.doc(a)?.measurement_to_user(page, [0.0, 0.0]).map_err(failed)?;
                let to = self.doc(a)?.measurement_to_user(page, [1.0, 0.0]).map_err(failed)?;
                Scale::calibrate(from, to, factor, unit, precision).and_then(|scale| scale.worded_per_point(factor)).map_err(failed)?
            }
        } else {
            let at = a.nums::<2>("at")?.unwrap_or([0.0, 0.0]);
            let [x, y] = self.doc(a)?.measurement_to_user(page, at).map_err(failed)?;
            return Ok(json!({"scale":self.doc(a)?.measurement_scale(page,[x,y]).map_err(failed)?}));
        };
        let rect = a.nums::<4>("rect")?.unwrap_or([0.0, 0.0, f64::from(info.width), f64::from(info.height)]);
        if rect.iter().any(|v| v.abs() > 1e9) {
            return Err(failed("viewport coordinates must be within 1e9 points"));
        }
        let from = self.doc(a)?.measurement_to_user(page, [rect[0], rect[1]]).map_err(failed)?;
        let to = self.doc(a)?.measurement_to_user(page, [rect[2], rect[3]]).map_err(failed)?;
        let bbox = [from[0].min(to[0]), from[1].min(to[1]), from[0].max(to[0]), from[1].max(to[1])];
        let mut out = self
            .apply(a, Edit::SetMeasurementScale { page, bbox, name: a.opt_str("name")?.unwrap_or("Drawing scale").into(), scale: scale.clone() })?;
        out["scale"] = json!(scale);
        Ok(out)
    }
    pub(crate) fn measurement_snap(&self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let at = a.nums::<2>("at")?.ok_or_else(|| failed("snapping needs at"))?;
        // Reject a bad tolerance before the page's geometry is extracted: it is the argument
        // that decides how much of it is read.
        let tolerance = a.opt_num("tolerance")?.unwrap_or(6.0);
        if !tolerance.is_finite() || !(0.0..=10_000.0).contains(&tolerance) {
            return Err(ToolError::InvalidArgs("tolerance must be finite, 0 or more, and no more than 10000 points".into()));
        }
        let [x, y] = self.doc(a)?.measurement_to_user(page, at).map_err(failed)?;
        let geometry = self.doc(a)?.measurement_paths(page).map_err(failed)?;
        let options = measure::snap::SnapOptions {
            endpoints: a.opt_bool("endpoints")?.unwrap_or(true),
            midpoints: a.opt_bool("midpoints")?.unwrap_or(true),
            intersections: a.opt_bool("intersections")?.unwrap_or(true),
            paths: a.opt_bool("paths")?.unwrap_or(true),
        };
        let adjacent = self.doc(a)?.measurement_to_user(page, [at[0] + tolerance, at[1]]).map_err(failed)?;
        let tolerance = measure::distance([x, y], adjacent);
        let intersection_limited = options.intersections && geometry.intersection_limited([x, y], tolerance);
        let hit = geometry.snap([x, y], tolerance, options).map_err(failed)?;
        let snap = hit
            .map(|s| -> Result<Value> {
                let point = self.doc(a)?.measurement_to_view(page, s.point).map_err(failed)?;
                Ok(json!({"point":point,"kind":s.kind,"distance":measure::distance(at,point)}))
            })
            .transpose()?;
        Ok(json!({"snap":snap,"truncated":geometry.truncated,"intersection_limited":intersection_limited,"segments":geometry.segment_count()}))
    }
    pub(crate) fn measurement_export(&self, a: &Args) -> Result<Value> {
        let all = self.doc(a)?.measurements().map_err(failed)?;
        let csv = if a.opt_bool("totals")?.unwrap_or(false) { measure::totals_csv(&all.measurements) } else { measure::csv(&all.measurements) };
        let target = self.resolve(a.str("out")?, true)?;
        crate::write_atomic(&target, csv.as_bytes())?;
        Ok(json!({"path":target,"count":all.measurements.len(),"unsupported":all.unsupported.len(),"truncated":all.truncated}))
    }
}
