//! The steps of something that is done one after the other, such as the questions of a movie.

use std::rc::Rc;

use gpui_kit::base::TestTextExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Text, Window, div, relative,
    transparent_black,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::words;

use super::answers::row_button;
use super::button::RING;
use super::mark::{Mark, mark};
use crate::in_view::InView;
use crate::skin::{SIGN_FONT, Skin, color, rem};

/// A step as the list shows it. It has no `Debug`, since a movie's title can be in it.
#[derive(Clone)]
pub struct ListedStep {
    /// What the step is about.
    pub name: SharedString,
    /// How it is with the step, in a few words.
    pub under: SharedString,
    /// Whether this is the step that is shown now. It is never a button, whatever `can_go` says, since the user is
    /// there already. So a screen reader is told "selected" of the element that has the name.
    pub now: bool,
    /// Whether it is done.
    pub done: bool,
    /// Whether the user can go to it. Of the step that is shown now this says nothing.
    pub can_go: bool,
    /// What has the focus when this step has it, as [`Shown::focus`](super::Shown::focus) is for an answer. Only a
    /// button can have it.
    pub focus: FocusHandle,
}

/// The steps, one below the other, in a list with this name for a screen reader. One that the user can go to is a
/// button, and tells `on_go` its place in the list, from 0. Another one, and always the one that is shown now, is only
/// text and never has the focus. A step that is done has a check mark in place of its number, and the one that is
/// shown now has a filled box.
///
/// `in_view` is that of the page, after it began this drawing: the step that has the focus stays in view when the text
/// grows.
pub fn step_list(
    name: &str,
    steps: &[ListedStep],
    in_view: &InView,
    skin: &Skin,
    on_go: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let rows = Rows { steps: steps.into(), in_view: in_view.clone(), skin: *skin, on_go: Rc::new(on_go) };
    let name = SharedString::from(name);
    div().id(name.clone()).role(Role::List).aria_label(name).flex().flex_col().child(rows)
}

/// The steps of a list.
#[derive(IntoElement)]
struct Rows {
    steps: Rc<[ListedStep]>,
    in_view: InView,
    skin: Skin,
    on_go: Rc<dyn Fn(usize, &mut Window, &mut App)>,
}

impl RenderOnce for Rows {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let Rows { steps, in_view, skin, on_go } = self;
        let rows = steps.iter().enumerate().map(|(at, step)| {
            // What stands under the name says how it is with the step, and so says in words what the box shows.
            let said = words::filled(words::STEP_NAME, &[("step", &step.name), ("state", &step.under)]);
            let item = div().id(("step", at)).role(Role::ListItem).flex().flex_col();
            let rest = drawn(at, step, at_rest(step, &skin.look));
            if step.can_go && !step.now {
                let on_go = on_go.clone();
                let go = move |window: &mut Window, cx: &mut App| on_go(at, window, cx);
                let layers = [rest, drawn(at, step, on_hover(step, &skin.look))];
                let row = row_button(("go", at).into(), said.into(), layers, &skin, go).track_focus(&step.focus);
                item.child(in_view.watched(row, &step.focus, &skin, window))
            } else {
                // Windows tells a screen reader "selected" of what is in a list.
                let item = item.when(step.now, |item| item.aria_selected(true));
                // It stands as if it had the room for a focus ring too.
                item.aria_label(said).p(rem(RING)).child(rest)
            }
        });
        div().flex().flex_col().m(rem(-RING)).children(rows)
    }
}

/// The colors of a step: of its name, of what stands under it, and of the edge, the ground and the sign of its box.
#[derive(Clone, Copy)]
struct Inks {
    name: Rgb,
    under: Rgb,
    edge: Rgb,
    ground: Option<Rgb>,
    sign: Rgb,
}

/// The colors of a step that the mouse is not on.
fn at_rest(step: &ListedStep, look: &Look) -> Inks {
    let palette = &look.palette;
    let name = if step.now || step.done || step.can_go { palette.text } else { palette.dusk };
    let rest = Inks { name, under: palette.dusk, edge: palette.tube_off, ground: None, sign: palette.dusk };
    if step.now {
        // In a contrast theme the box has the colors of what is around it the other way round.
        let (ground, sign) = if look.decorated { (palette.gold, palette.ink) } else { (palette.text, palette.black) };
        Inks { edge: ground, ground: Some(ground), sign, ..rest }
    } else if step.done {
        Inks { edge: palette.teal, sign: palette.teal, ..rest }
    } else {
        rest
    }
}

/// The colors under the mouse, for a step that is a button.
fn on_hover(step: &ListedStep, look: &Look) -> Inks {
    let palette = &look.palette;
    let bright = look.on_hover(palette.text);
    let teal = look.on_hover(palette.teal);
    let (edge, sign) = if step.done { (teal, teal) } else { (look.on_hover(palette.tube_off), bright) };
    Inks { name: bright, under: bright, edge, ground: None, sign }
}

fn drawn(at: usize, step: &ListedStep, inks: Inks) -> Div {
    // A screen reader is given all of this with the step.
    let shown = |text: SharedString| Text::new_inaccessible(text.clone()).test_text(text);
    let sign = div().text_color(color(inks.sign));
    let sign = if step.done {
        sign.child(mark(Mark::Check, 24.0, 2.6, inks.sign))
    } else {
        sign.font_family(SIGN_FONT).text_size(rem(22.0)).child(shown((at + 1).to_string().into()))
    };
    let side = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(rem(40.0))
        .rounded(rem(6.0))
        .border(rem(2.0))
        .border_color(color(inks.edge))
        .bg(inks.ground.map_or(transparent_black(), color))
        .child(sign);
    let weight = if step.now { FontWeight::BOLD } else { FontWeight::MEDIUM };
    let name = div().text_size(rem(18.0)).font_weight(weight).text_color(color(inks.name));
    let under = div().text_size(rem(15.0)).text_color(color(inks.under));
    let names = div().flex_1().min_w_0().child(name.child(shown(step.name.clone())));
    div()
        .flex()
        .items_start()
        .gap(rem(14.0))
        .px(rem(6.0))
        .py(rem(4.0))
        .line_height(relative(1.25))
        .child(side)
        .child(names.child(under.child(shown(step.under.clone()))))
}
