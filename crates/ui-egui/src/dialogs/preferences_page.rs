//! Preferences opened on one of its pages: that page is brought to the top of the window, which shows every page in one
//! scrolling column.
//!
//! `PreferencesState::selected` does not do it here: the column scrolls through its own region, which egui's
//! `scroll_to_rect` does not reach.

use craft::behavior::{Input, Sense};
use craft::ui::contract::{Common, Component, Cx, Focus as _, MeasureCx, NoValue, Outcome, Role, Show as _};
use craft::ui::runtime::env::Env;
use craft::ui::style::{ComponentStyle, Metrics, StyleCx};
use egui::layers::ShapeIdx;
use egui::{LayerId, Rect, Response, Ui, Vec2, vec2};

/// More passes than the window takes to settle, so one too small to show the page doesn't go on for ever.
const PASSES: u8 = 60;
/// How many passes in a row the page has to be in view and still: the window lays itself out a few times as it opens.
const SETTLED: u8 = 2 * PER_ASK;
/// The passes from asking for the page to seeing it: the region takes the request in the next one and moves in the one
/// after. Asked again before then, it would move twice.
const PER_ASK: u8 = 3;

/// The passes the window isn't seen for: until the page has been asked for, passed and come back to.
const UNSEEN: u8 = PER_ASK + 2;

/// A page on its way into view, or brought there.
pub(super) struct ToPage {
    page: String,
    /// It is still on its way. After that this only keeps the page's rows where they are.
    moving: bool,
    /// The layer the window paints in.
    layer: Option<LayerId>,
    /// The passes left.
    passes: u8,
    /// How many of the last passes had the page in view at the same place, and where that is.
    settled: u8,
    at: Option<f32>,
    before: Option<f32>,
    /// The name on new comments is to have the focus; `None` when it isn't asked for.
    name_focused: Option<bool>,
}

impl ToPage {
    pub(super) fn new(page: &str) -> Self {
        Self { page: page.to_owned(), moving: true, layer: None, passes: PASSES, settled: 0, at: None, before: None, name_focused: None }
    }

    /// The name on new comments, in view and with the focus.
    pub(super) fn name() -> Self {
        Self { name_focused: Some(false), ..Self::new("comment") }
    }

    /// Starts a pass: the moving ends when the person does something.
    pub(super) fn start_pass(&mut self, ctx: &egui::Context) {
        if !self.moving {
            return;
        }
        // The first pass can still have the press that opened the window.
        let acted = self.passes < PASSES && ctx.input(|i| i.events.iter().any(person_acted));
        self.passes = self.passes.saturating_sub(1);
        self.before = self.at.take();
        self.moving = !acted && self.passes > 0;
    }

    /// Ends a pass: the moving ends when the page is there to stay. The first passes of it aren't painted, so the
    /// window is seen first with the page in place.
    pub(super) fn end_pass(&mut self, ctx: &egui::Context) {
        if !self.moving {
            return;
        }
        if self.passes >= PASSES - UNSEEN
            && let Some(layer) = self.layer
        {
            ctx.graphics_mut(|layers| {
                let painted = layers.entry(layer);
                for at in 0..painted.next_idx().0 {
                    painted.reset_shape(ShapeIdx(at));
                }
            });
        }
        self.settled = if self.at.is_some() && self.at == self.before { self.settled + 1 } else { 0 };
        self.moving = self.settled < SETTLED || self.name_focused == Some(false);
    }

    pub(super) fn is(&self, page: &str) -> bool {
        self.page == page
    }

    /// Whether the name still has to take the focus.
    pub(super) fn wants_name(&self) -> bool {
        self.moving && self.name_focused == Some(false)
    }

    pub(super) fn name_has_focus(&mut self, focused: bool) {
        if let Some(had) = &mut self.name_focused {
            *had = focused;
        }
    }

    /// Asks for the page around `ui` to be shown from its top; called just under its heading.
    pub(super) fn reveal(&mut self, ui: &mut Ui) {
        if !self.moving {
            RevealPage { common: Common::new(), wanted: None }.show(ui);
            return;
        }
        self.layer = Some(ui.layer_id());
        let view = ui.clip_rect();
        // The heading and the card's edge above this.
        let above = 2.0 * Env::of(ui).tokens.size.control.sm;
        // The region makes the least move that shows what is asked for, and how much it shows isn't known here. So the
        // page is taken past the top first, by asking for more than fits, and then back to where its heading shows. Once
        // it is there, neither moves it.
        let wanted = match self.passes % (2 * PER_ASK) {
            n if n == 2 * PER_ASK - 1 => Some((above + 2.0, ui.ctx().content_rect().height())),
            n if n == PER_ASK - 1 => Some((above, above)),
            _ => None,
        };
        let marker = RevealPage { common: Common::new(), wanted }.show(ui).response.rect;
        self.at = view.contains_rect(marker).then_some(marker.top());
        ui.ctx().request_repaint();
    }
}

/// Whether `event` is someone using the window, rather than the pointer passing over it.
fn person_acted(event: &egui::Event) -> bool {
    use egui::Event;
    matches!(
        event,
        Event::Key { pressed: true, .. }
            | Event::Text(_)
            | Event::Paste(_)
            | Event::PointerButton { pressed: true, .. }
            | Event::MouseWheel { .. }
            | Event::Touch { .. }
            | Event::AccessKitActionRequest(_)
    )
}

#[derive(Clone, Debug, PartialEq, ComponentStyle)]
#[non_exhaustive]
pub struct RevealPageStyle {
    #[style(metrics)]
    metrics: Metrics,
}

#[derive(Debug)]
pub(crate) struct RevealPageOutput {
    response: Response,
}

impl Outcome for RevealPageOutput {
    type Value = NoValue;

    fn response(&self) -> &Response {
        &self.response
    }
}

/// A leaf that shows nothing and asks the scrolling region around it, when `wanted`, to show so much from so far above
/// it.
#[derive(craft::ui::contract::Component)]
#[component(sample = RevealPage::sample)]
pub(crate) struct RevealPage {
    #[common]
    common: Common,
    wanted: Option<(f32, f32)>,
}

impl RevealPage {
    /// A leaf for the suite.
    fn sample() -> Self {
        Self { common: Common::new(), wanted: None }
    }
}

impl Component for RevealPage {
    const ROLE: Role = Role::None;
    const PARTS: bool = false;
    const STOPS: bool = false;
    const INPUT: Input = Input::Display;
    const SHOWS_LABEL: bool = false;
    const OVERLAYS: bool = false;
    type Style = RevealPageStyle;
    type Output = RevealPageOutput;

    fn style(_: &StyleCx<'_>, _: RevealPageStyleKey) -> RevealPageStyle {
        RevealPageStyle { metrics: Metrics::new() }
    }

    fn measure(&mut self, _: &MeasureCx<'_, Self>) -> Vec2 {
        // One with no size at all is inert, and asks for nothing.
        Vec2::splat(1.0)
    }

    fn sense(&self) -> Sense {
        Sense::empty()
    }

    fn update(&mut self, cx: &mut Cx<'_, Self>) {
        if let Some((above, height)) = self.wanted {
            cx.reveal(Rect::from_min_size(cx.rect.min - vec2(0.0, above), vec2(1.0, height)));
        }
    }

    fn finish(self, cx: Cx<'_, Self>) -> RevealPageOutput {
        RevealPageOutput { response: cx.response.clone() }
    }
}
