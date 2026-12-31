//! What the parts of the review page have in common: what they are given by the page, their buttons, and a warning.

use gpui_kit::base::Button;
use gpui_kit::{
    App, Div, ElementId, FocusHandle, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div,
};
use lazymkv_app_model::review::Press;

use super::button::{ButtonKind, button, button_row};
use super::card::paragraph;
use super::mark::{Mark, mark};
use crate::in_view::InView;
use crate::skin::{Skin, color, rem};

/// What every part of the review page needs from the page.
pub struct Around<'a> {
    /// That of the page, after it began this drawing: what has the focus stays in view when the text grows.
    pub in_view: &'a InView,
    pub skin: &'a Skin,
    /// The focus handle of a control: by the part that it stands in (a group's `field`, or a name of the part's own)
    /// and what it does. The page keeps them from one drawing to the next.
    pub focus: &'a dyn Fn(&str, &Press) -> FocusHandle,
}

impl Around<'_> {
    /// `button` as the control that does `press` in the part `part`.
    pub(crate) fn control(&self, part: &str, press: &Press, button: Button) -> Control {
        let focus = (self.focus)(part, press);
        Control { button: button.min_w_0(), focus, in_view: self.in_view.clone(), skin: *self.skin }
    }

    /// A button with this label that gives `press` to `on_press`, in the part `part`.
    pub(crate) fn button(
        &self,
        part: &str,
        id: impl Into<ElementId>,
        kind: ButtonKind,
        label: impl Into<SharedString>,
        press: Press,
        on_press: &(impl Fn(Press, &mut Window, &mut App) + Clone + 'static),
    ) -> Control {
        let (gives, on_press) = (press.clone(), on_press.clone());
        let gives = move |window: &mut Window, cx: &mut App| on_press(gives.clone(), window, cx);
        self.control(part, &press, button(id, kind, label, self.skin, gives))
    }
}

/// A button with what has the focus when it has it. Only when it is drawn there is a window to ask for that.
#[derive(IntoElement)]
pub(crate) struct Control {
    button: Button,
    focus: FocusHandle,
    in_view: InView,
    skin: Skin,
}

impl Control {
    /// The same with another name for a screen reader than its label.
    pub(super) fn reads(self, name: impl Into<SharedString>) -> Control {
        Control { button: self.button.accessibility_label(name), ..self }
    }
}

impl RenderOnce for Control {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let Control { button, focus, in_view, skin } = self;
        in_view.watched(button.track_focus(&focus), &focus, &skin, window)
    }
}

/// These buttons as [`button_row`] has them.
pub(crate) fn control_row(controls: impl IntoIterator<Item = Control>) -> Div {
    button_row(Vec::new()).children(controls)
}

/// Texts that each stand on a line of their own.
pub(crate) fn paragraphs(id: &'static str, texts: &[String]) -> impl Iterator<Item = impl IntoElement> {
    texts.iter().enumerate().map(move |(at, text)| paragraph((id, at), text))
}

/// What is wrong with an answer or a field.
pub(crate) fn problem(id: &'static str, text: &str, skin: &Skin) -> Div {
    let said = div().font_weight(FontWeight::SEMIBOLD).text_color(color(skin.look.palette.coral));
    warned(said.child(paragraph(id, text)), skin)
}

/// `said` with the sign of a warning before its first line, so that it is not told by a color alone.
pub(crate) fn warned(said: impl IntoElement, skin: &Skin) -> Div {
    div()
        .flex()
        .items_start()
        .gap(rem(10.0))
        .child(mark(Mark::Warning, 22.0, 2.6, skin.look.palette.coral).mt(rem(2.0)))
        .child(div().flex_1().min_w_0().child(said))
}
