//! All of a text a table's cell cuts, on a card that keeps to the part of the table it is given.

use craft::behavior::{Input, Metrics};
use craft::ui::contract::tooltip::TipStyle;
use craft::ui::contract::{Common, Component, Cx, MeasureCx, PaintUi, Role};
use craft::ui::primitives::TextRun;
use craft::ui::style::{ComponentStyle, StyleCx, TypeRole};
use egui::{Pos2, Rect, Response, Vec2};

#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub(super) struct WholeTextStyle {
    #[style(metrics)]
    metrics: Metrics,
    /// The room a cell leaves on each side of its text.
    inset: f32,
}

/// Shows only when the cell cuts the text. A table's own tip shows for
/// every cell that has one and lies over the row below, figures included.
#[derive(Component, craft::ui::contract::Props)]
#[component(canvas_control)]
pub(super) struct WholeText<'a> {
    #[common]
    common: Common,
    text: &'a str,
    /// The cell the text is in.
    #[prop]
    cell: Rect,
    /// What the card may cover.
    #[prop]
    over: Rect,
    /// The pointer.
    #[prop]
    at: Pos2,
    /// The cell is in a heading's row.
    #[prop]
    strong: bool,
}

impl<'a> WholeText<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        WholeText { common: Common::new(), text, cell: Rect::NOTHING, over: Rect::NOTHING, at: Pos2::ZERO, strong: false }
    }
}

impl Component for WholeText<'_> {
    const ROLE: Role = Role::TOOLTIP;
    const INPUT: Input = Input::Display;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const OVERLAYS: bool = false;
    type Style = WholeTextStyle;
    type Output = Response;

    fn style(cx: &StyleCx<'_>, _: WholeTextStyleKey) -> WholeTextStyle {
        WholeTextStyle { metrics: Metrics::new(), inset: cx.control().pad_x }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        Vec2::ZERO
    }

    fn paint(&mut self, ui: &mut PaintUi<'_>, cx: &Cx<'_, Self>) {
        let role = if self.strong { TypeRole::BodyStrong } else { TypeRole::Body };
        let needs = ui.draw().layout(&TextRun::new(self.text).role(role), f32::INFINITY).size().x;
        if needs <= self.cell.width() - 2.0 * cx.style.inset {
            return;
        }
        let (text, at) = (self.text, self.at);
        ui.clipped(self.over, |ui| TipStyle::of(ui).paint(ui, text, at));
    }

    fn finish(self, cx: Cx<'_, Self>) -> Response {
        cx.response.clone()
    }
}
