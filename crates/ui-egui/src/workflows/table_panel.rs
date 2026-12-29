//! The Extract tables tool: a box dragged on the page is read as a table at once, shown in the tool's panel, and copied
//! or saved as Excel or CSV from there or from the bar under the box.

use craft::platform::clipboard::{Flavor, HTML};
use craft::theme::Variant;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, ToggleButton};
use craft::ui::contract::{Bind, LeastWidth, Props as _, Scroll, Show as _, ShowContainer as _, Sizing, clicked};
use craft::ui::display::{Spinner, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::sections::Section;
use egui::Ui;
use pdfcraft_engine::DocId;
use pdfcraft_engine::tables::{self, Area, Dates, Joined};

use super::table_columns::{self, Change};
use super::tables_ui::{self, Finder, Key};
use crate::{LeftPanel, Mode, PdfCraftApp, QuickTool};

/// The tool's panel in the sidebar.
const PANEL: LeftPanel = LeftPanel::Tool("tables");
/// What can be done with the table in the box, as (command, label), the first the one wanted most.
const ACTIONS: [(&str, &str); 3] = [("tables.copy", "Copy table"), ("tables.xlsx", "Save as Excel…"), ("tables.csv", "Save as CSV…")];

/// The tool's state besides the box, which each document view keeps for itself.
#[derive(Default)]
pub(crate) struct TablePanel {
    /// The next box is for the Export to Excel window, which asked for it.
    pub for_dialog: bool,
    /// What reads the box, and the document it reads.
    finder: Option<(DocId, Finder)>,
    /// Dates are dates, read day/month/year.
    uk_dates: bool,
    /// The panel was the sidebar's on the last pass.
    here: bool,
}

/// Takes up the tool, unless the document may not be copied from.
pub(crate) fn arm(app: &mut PdfCraftApp) {
    app.table_panel.for_dialog = false;
    let may = app.active_ids().and_then(|(_, id)| app.session.get(id)).is_some_and(pdfcraft_engine::Document::allows_copying);
    if may && app.mode != Mode::Read {
        app.quick_tool = QuickTool::TableBox;
    }
}

/// A box was drawn on `page` of `doc`, in place of the one before.
pub(super) fn box_drawn(app: &mut PdfCraftApp, doc: DocId, page: usize, rect: [f32; 4]) {
    // The tool outlives the tab it was chosen on.
    if !app.may_copy(doc) {
        return;
    }
    app.left = PANEL;
    if let Some(view) = app.views.iter_mut().find(|v| v.id == doc) {
        view.session.table_box = Some(Area { page, rect: rect.map(f64::from), parts: None });
    }
}

/// Once per pass: keeps what was read in step with the box and the document, and puts the tool down with its panel.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let here = app.left == PANEL;
    let left = std::mem::replace(&mut app.table_panel.here, here) && !here;
    if left && app.quick_tool == QuickTool::TableBox && !app.table_panel.for_dialog {
        app.quick_tool = QuickTool::Select;
    }
    if !here {
        return;
    }
    let area = app.active_ids().and_then(|(view, id)| Some((id, app.views.get(view)?.session.table_box.clone()?)));
    let Some((id, area)) = area else {
        app.table_panel.finder = None;
        return;
    };
    if app.table_panel.finder.as_ref().is_none_or(|(of, _)| *of != id) {
        app.table_panel.finder = Some((id, Finder::new(app)));
    }
    let Some(doc) = app.session.get(id) else { return };
    let key = Key { generation: doc.edit_generation(), pages: Vec::new(), boxes: vec![area] };
    if let Some((_, finder)) = &mut app.table_panel.finder
        && finder.update(key, false, || doc.export_source())
        && let Some(table) = finder.tables().first()
    {
        announce(ctx, tables_ui::title(table), Politeness::Polite);
    }
}

/// The table in the box of the document in front, once it is read.
fn table(app: &PdfCraftApp) -> Option<&Joined> {
    let (view, id) = app.active_ids()?;
    app.views.get(view)?.session.table_box.as_ref()?;
    let (of, finder) = app.table_panel.finder.as_ref()?;
    (*of == id && app.left == PANEL).then(|| finder.tables().first()).flatten()
}

/// Whether there is a table to copy or save.
pub(crate) fn ready(app: &PdfCraftApp) -> bool {
    table(app).is_some()
}

/// Runs one of the tool's commands.
pub(crate) fn command(app: &mut PdfCraftApp, ctx: &egui::Context, id: &str) {
    if id == "tables.select" {
        app.select_tool(ctx, "tables");
        return;
    }
    if let Some((_, doc)) = app.active_ids()
        && !app.may_copy(doc)
    {
        return;
    }
    let Some(table) = table(app).cloned() else {
        app.select_tool(ctx, "tables");
        app.notify_tr("Drag a box over a table first");
        return;
    };
    let dates = if app.table_panel.uk_dates { Dates::DayFirst } else { Dates::Text };
    match id {
        "tables.xlsx" => tables_ui::export(app, vec![table], dates),
        "tables.csv" => tables_ui::export_csv(app, table),
        _ => match tables::copied(&table, dates) {
            Ok([html, text]) => {
                // A whole-document text copy still running would put its older text over the table.
                app.cancel_text_copies();
                if app.put_flavors(&[Flavor::new(HTML, html.into_bytes()), Flavor::text(&text)]) {
                    app.notify_tr("Table copied. Paste it into Excel, Word or an email.");
                }
            }
            Err(e) => app.notify_fmt("Couldn't copy the table: {e}", &[("e", &e)]),
        },
    }
}

/// About the width the columns of `table` take side by side in the preview, in points.
fn width(table: &Joined) -> u16 {
    const LETTER: usize = 7;
    const LONGEST: usize = 28;
    let columns = table.rows.first().map_or(0, Vec::len).min(tables_ui::PREVIEW.1);
    let letters = |c: usize| table.rows.iter().filter_map(|r| r.get(c)).map(|t| t.chars().count()).max().unwrap_or(0);
    let all: usize = (0..columns).map(|c| letters(c).clamp(3, LONGEST) * LETTER + 24).sum();
    u16::try_from(all).unwrap_or(u16::MAX)
}

/// The tool's panel.
pub(crate) fn panel(app: &mut PdfCraftApp, ui: &mut Ui) {
    let Some((index, id)) = app.active_ids() else {
        Notice::new(Tone::Info, tl!("Open a PDF to take tables from it.")).show(ui);
        return;
    };
    if app.session.get(id).is_some_and(|d| !d.allows_copying()) {
        Notice::new(Tone::Warn, crate::copy_refused().to_owned()).show(ui);
        return;
    }
    let mut run = None;
    let up = app.quick_tool == QuickTool::TableBox;
    let mut on = up;
    ToggleButton::new(tl!("Select a table").to_owned(), Bind::bound(&mut on)).show(ui);
    if on && !up {
        arm(app);
    } else if up && !on {
        app.quick_tool = QuickTool::Select;
    }
    let mut area = app.views.get(index).and_then(|v| v.session.table_box.clone());
    let finder = app.table_panel.finder.as_ref().filter(|(of, _)| *of == id).map(|(_, f)| f);
    match (&mut area, finder.map(|f| (f, f.found.as_ref()))) {
        (Some(area), Some((finder, Some(Ok(found))))) => {
            let shown = finder.tables().first().zip(finder.looks.first());
            if let Some((table, _)) = shown {
                tables_ui::heading(ui, &tables_ui::title(table));
                for (i, (id, label)) in ACTIONS.into_iter().enumerate() {
                    let button = Button::new(tl!(label).to_owned()).variant(if i == 0 { Variant::PRIMARY } else { Variant::SECONDARY });
                    if clicked(&button.show(ui)) {
                        run = Some(id);
                    }
                }
            }
            for (tone, text) in tables_ui::notes(found, std::slice::from_ref(area)) {
                Notice::new(tone, text).layout(NoticeLayout::Inline).show(ui);
            }
            if let Some((table, look)) = shown {
                tables_ui::dates(ui, &mut app.table_panel.uk_dates, look.dates);
                let [text, dated] = &look.numeric;
                Section::new(tl!("Preview")).show(ui, |ui, _| {
                    let numeric = if app.table_panel.uk_dates { dated } else { text };
                    let wide = width(table);
                    if ui.available_width() < f32::from(wide) {
                        // Every column has to be in reach, to be checked against the page.
                        Stack::new().fill_width().scroll(Scroll::horizontal()).show(ui, |ui, _| {
                            Stack::new().sizing(Sizing::RoleWidth(LeastWidth::Points(wide))).show(ui, |ui, _| tables_ui::preview(ui, table, numeric));
                        });
                    } else {
                        tables_ui::preview(ui, table, numeric);
                    }
                });
            }
        }
        (Some(_), Some((_, Some(Err(e))))) => {
            Notice::new(Tone::Bad, crate::i18n::fmt(tl!("Couldn't look for tables: {e}"), &[("e", e)])).layout(NoticeLayout::Inline).show(ui);
        }
        (Some(_), _) => {
            Row::new().show(ui, |ui, _| {
                Spinner::new().show(ui);
                Text::new(tl!("Reading the table…").to_owned()).show(ui);
            });
        }
        (None, _) => {
            Notice::new(Tone::Neutral, tl!("Drag a box over a table on the page. You can then copy it, or save it as Excel or CSV.")).show(ui);
        }
    }
    // Kept while a change to it is read, so that a line moved by the keys keeps the focus.
    if let Some(area) = &mut area
        && let Some((_, read)) = finder.and_then(|f| f.pictures.iter().find(|(place, _)| *place == (area.page, area.rect)))
    {
        Section::new(tl!("Correct the columns")).initially_open(false).show(ui, |ui, _| {
            let parts = area.parts.clone().unwrap_or_else(|| read.parts.clone());
            match table_columns::show(ui, 1, area.rect, read, &parts, area.parts.is_some()) {
                Some(Change::Set(parts)) => area.parts = Some(parts),
                Some(Change::Found) => area.parts = None,
                None => {}
            }
        });
    }
    if let Some(view) = app.views.get_mut(index)
        && view.session.table_box != area
    {
        view.session.table_box = area;
    }
    Stack::new().fill_width().show(ui, |ui, _| {
        if clicked(&Button::new(tl!("Find all tables in the document…").to_owned()).show(ui)) {
            run = Some("export.xlsx");
        }
    });
    if let Some(id) = run {
        app.run_command(ui.ctx(), id);
    }
}

/// The bar under the box on the page: the command chosen this pass. The box's outline is the page body's.
pub(crate) fn bar(
    ui: &mut Ui,
    body: &craft::pages::ui::PageBody<'_>,
    area: &Area,
    rotation: u16,
    page_size_of: impl Fn(usize) -> (f32, f32),
    ready: bool,
) -> Option<&'static str> {
    let placed = body.pages.iter().find(|p| p.page == area.page)?;
    let screen = crate::canvas::PageXform::of(placed, rotation, page_size_of(area.page)).view_rect(area.rect.map(|v| v as f32));
    let anchor = [screen.left_top(), screen.right_top(), screen.right_bottom(), screen.left_bottom()].map(|p| body.view.to_doc(p));
    let mut choice = None;
    craft::ui::canvas_controls::TaskBar::fixed(tl!("Table"), &anchor).show(ui, body.rect, |ui, _| {
        for (id, label) in ACTIONS {
            if Button::new(tl!(label).to_owned()).enabled(ready).show(ui).clicked() {
                choice = Some(id);
            }
        }
    });
    choice
}
