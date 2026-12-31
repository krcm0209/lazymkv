//! A question's answers, of which one can be chosen, or several.

use std::rc::Rc;

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Div, ElementId, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Text,
    Toggled, Window, div, relative, transparent_black,
};
use lazymkv_app_model::colors::Rgb;

use super::button::RING;
use super::mark::{Mark, mark};
use crate::in_view::InView;
use crate::skin::{Skin, color, rem};

/// The side of the picture before an answer, how wide its line is, and the room between it and the words, in pixels at
/// 100%. The picture is as high as a line of the words.
const PICTURE: f32 = 26.0;
const LINE: f32 = 3.0;
const BESIDE: f32 = 14.0;

/// The words of an answer keep this much room, in pixels at 100%, before its mark goes below them.
const WORDS: f32 = 200.0;

/// An answer keeps this much room, in pixels at 100%, before the button beside it goes below it.
const ANSWER: f32 = 300.0;

/// An answer as the list shows it. It has no `Debug`, since a movie's title can be in it.
#[derive(Clone)]
pub struct Shown {
    /// What the page knows the answer by. No two in a list have the same.
    pub value: SharedString,
    /// What happens with this answer, beginning with a verb.
    pub head: SharedString,
    /// Why, or what it means.
    pub below: Option<SharedString>,
    /// What stands in a frame at the right, such as that lazymkv would guess this one.
    pub mark: Option<SharedString>,
    /// Whether it is chosen now.
    pub chosen: bool,
    /// What has the focus when this answer has it. The page keeps one for each of its answers, by what the answer
    /// stands for and not by its place, so the focus stays with it when others come or go. With it the page can also
    /// give the answer the focus.
    pub focus: FocusHandle,
}

/// The answers to `question`, one below the other. Of `several` more than one can be chosen: they are check boxes, and
/// each is a stop of the Tab key. Otherwise they are radio buttons, which are one stop together, and the arrows go from
/// one to the next and choose it.
///
/// Nothing is chosen until somebody chooses. The Tab key only comes to the list, and while no answer is chosen the
/// first press of an arrow chooses the first one. The kit's own radio buttons are not used, since a chosen one takes no
/// press: `on_choose` is told of that press too. It gets the answer's value and whether it is chosen from now on. The
/// list itself keeps nothing, so the page draws it again with what is chosen then.
///
/// `question` is the list's name for a screen reader, and is not shown. `in_view` is that of the page, after it began
/// this drawing: the answer that has the focus stays in view when the text grows.
pub fn answers(
    id: impl Into<ElementId>,
    question: &str,
    several: bool,
    answers: &[Shown],
    in_view: &InView,
    skin: &Skin,
    on_choose: impl Fn(&str, bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    list(id, question, Rows {
        several,
        answers: answers.into(),
        beside: Vec::new(),
        in_view: in_view.clone(),
        skin: *skin,
        on_choose: Rc::new(on_choose),
    })
}

/// The same for answers of which one can be chosen, with something beside each that has it, such as a button that looks
/// it up. That is no part of its answer: a press on it chooses nothing, and it is a stop of the Tab key of its own. If
/// there is any, a thin line stands between two answers, so that it is seen to which one it belongs.
pub(super) fn answers_beside(
    id: impl Into<ElementId>,
    question: &str,
    answers: Vec<(Shown, Option<AnyElement>)>,
    in_view: &InView,
    skin: &Skin,
    on_choose: impl Fn(&str, bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (answers, beside): (Vec<_>, Vec<_>) = answers.into_iter().unzip();
    list(id, question, Rows {
        several: false,
        answers: answers.into(),
        beside,
        in_view: in_view.clone(),
        skin: *skin,
        on_choose: Rc::new(on_choose),
    })
}

fn list(id: impl Into<ElementId>, question: &str, rows: Rows) -> Stateful<Div> {
    let (several, number) = (rows.several, rows.answers.len());
    let list = div().id(id).aria_label(SharedString::from(question)).flex().flex_col().child(rows);
    if several {
        list.role(Role::Group)
    } else {
        // Each answer has its place, and Windows takes their number from the list.
        list.role(Role::RadioGroup).aria_size_of_set(number)
    }
}

/// The answers of a list.
#[derive(IntoElement)]
struct Rows {
    several: bool,
    answers: Rc<[Shown]>,
    /// What stands beside each of them. Empty where none has anything.
    beside: Vec<Option<AnyElement>>,
    in_view: InView,
    skin: Skin,
    on_choose: Rc<dyn Fn(&str, bool, &mut Window, &mut App)>,
}

impl RenderOnce for Rows {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let Rows { several, answers, beside, in_view, skin, on_choose } = self;
        // Where the Tab key stops in a list of radio buttons: at the one that has the focus, so that the next press
        // leaves the list, or else at the chosen one, or else at the first.
        let focused = answers.iter().position(|answer| answer.focus.is_focused(window));
        let stop = focused.or_else(|| answers.iter().position(|answer| answer.chosen)).unwrap_or(0);
        let has_lines = beside.iter().any(Option::is_some);
        let mut beside = beside.into_iter();
        let rows = answers.iter().enumerate().flat_map(|(at, answer)| {
            let (value, chosen, on_choose) = (answer.value.clone(), answer.chosen, on_choose.clone());
            let press = move |window: &mut Window, cx: &mut App| on_choose(&value, !several || !chosen, window, cx);
            let role = if several { Role::CheckBox } else { Role::RadioButton };
            // The mark first, since it is short and helps to choose.
            let about = [&answer.mark, &answer.below].into_iter().flatten();
            let about: Vec<&str> = about.map(|text| text.as_ref()).collect();
            let row = row(several, answer, &skin);
            let row = row_button(answer.value.clone().into(), answer.head.clone(), row, &skin, press)
                .role(role)
                .track_focus(&answer.focus)
                .tab_stop(several || at == stop)
                .aria_toggled(Toggled::from(chosen))
                .when(!several, |row| row.aria_position_in_set(at))
                .when(!about.is_empty(), |row| row.aria_description(about.join(". ")));
            let row = in_view.watched(row, &answer.focus, &skin, window);
            let row = match beside.next().flatten() {
                None => row.into_any_element(),
                Some(part) => {
                    // The answer has all the room that the other one leaves.
                    let row = row.flex_grow_1().flex_basis(rem(ANSWER));
                    div().flex().flex_wrap().items_start().child(row).child(part).into_any_element()
                }
            };
            let line = (has_lines && at > 0).then(|| {
                // It goes from one side of the faces to the other, not of the boxes of their focus rings.
                let line = div().flex_none().h(rem(2.0)).mx(rem(RING));
                line.bg(color(skin.look.palette.tube_off)).into_any_element()
            });
            line.into_iter().chain([row])
        });
        // The faces stand on the lines of what is around them, not the boxes of their focus rings.
        let rows = div().flex().flex_col().m(rem(-RING)).children(rows);
        rows.on_key_down(move |event, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            // How far it is to the next answer, round the end.
            let step = match event.keystroke.key.as_str() {
                // It presses the answer, which GPUI does when the key goes up. It is not the page's as well.
                "space" => return cx.stop_propagation(),
                "down" | "right" if !several => 1,
                "up" | "left" if !several => answers.len() - 1,
                _ => return,
            };
            let Some(at) = answers.iter().position(|answer| answer.focus.is_focused(window)) else { return };
            cx.stop_propagation();
            let one_is_chosen = answers.iter().any(|answer| answer.chosen);
            let to = if one_is_chosen { (at + step) % answers.len() } else { 0 };
            answers[to].focus.focus(window, cx);
            if !answers[to].chosen {
                on_choose(&answers[to].value, true, window, cx);
            }
        })
    }
}

/// What stands in the row of an answer, at rest and under the mouse.
fn row(several: bool, answer: &Shown, skin: &Skin) -> [Div; 2] {
    let palette = &skin.look.palette;
    // Under the mouse the words are as bright as they can be, and in a contrast theme they have the color that the
    // theme has for its highlight.
    let bright = skin.look.on_hover(palette.text);
    let picture = if answer.chosen { palette.gold } else { palette.dusk };
    let rest = Inks { head: palette.text, below: palette.dusk, picture, letters: palette.teal, frame: palette.teal };
    let frame = skin.look.on_hover(palette.teal);
    let on_hover = Inks { head: bright, below: bright, picture: bright, letters: bright, frame };
    [rest, on_hover].map(|inks| drawn(several, answer, inks))
}

/// The colors of what stands in a row: of the head and the line below it, of the picture before them, and of the
/// letters and the frame of the mark.
#[derive(Clone, Copy)]
struct Inks {
    head: Rgb,
    below: Rgb,
    picture: Rgb,
    letters: Rgb,
    frame: Rgb,
}

fn drawn(several: bool, answer: &Shown, inks: Inks) -> Div {
    // Whether it is chosen is told by what is in the picture, not only by its color.
    let inside = if several {
        mark(Mark::Check, PICTURE - 2.0 * LINE, 3.4, inks.picture).into_any_element()
    } else {
        div().size(rem(12.0)).rounded(rem(6.0)).bg(color(inks.picture)).into_any_element()
    };
    let picture = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(rem(PICTURE))
        .rounded(rem(if several { 6.0 } else { PICTURE / 2.0 }))
        .border(rem(LINE))
        .border_color(color(inks.picture))
        .children(answer.chosen.then_some(inside));
    // A screen reader is given all of this with the button.
    let shown = |text: &SharedString| Text::new_inaccessible(text.clone()).test_text(text.clone());
    let head = div().font_weight(FontWeight::BOLD).text_color(color(inks.head)).child(shown(&answer.head));
    let below = answer.below.as_ref().map(|below| div().text_color(color(inks.below)).child(shown(below)));
    let words = div().flex_grow_1().flex_basis(rem(WORDS)).min_w_0().child(head).children(below);
    let badge = answer.mark.as_ref().map(|mark| {
        div()
            .min_w_0()
            .px(rem(10.0))
            .rounded(rem(5.0))
            .border(rem(2.0))
            .border_color(color(inks.frame))
            .text_size(rem(15.0))
            .font_weight(FontWeight::BOLD)
            .text_color(color(inks.letters))
            .child(shown(mark))
    });
    let words = div()
        .flex()
        .flex_1()
        .min_w_0()
        .flex_wrap()
        .items_start()
        .gap_x(rem(12.0))
        .gap_y(rem(4.0))
        .child(words)
        .children(badge);
    div()
        .flex()
        .items_start()
        .gap(rem(BESIDE))
        .px(rem(8.0))
        .py(rem(8.0))
        .text_size(rem(18.0))
        .line_height(relative(1.45))
        .child(picture)
        .child(words)
}

/// A row that is a button on all of its width, with this name for a screen reader. `at_rest` is what stands in it, and
/// `on_hover` the same in the colors for a row that the mouse is on or presses. The focus ring, the face and the two
/// layers in it are made as in `button.rs`, where the reasons stand.
///
/// It takes the first click of a series and not the others, or a double click would press twice. A key that is held
/// down is one press too, which GPUI sees to.
pub(super) fn row_button(
    id: ElementId,
    name: SharedString,
    [at_rest, on_hover]: [Div; 2],
    skin: &Skin,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    let on_press = Rc::new(on_press);
    let on_action = on_press.clone();
    let palette = &skin.look.palette;
    let (hover, pressed, ring) = (color(palette.hover), color(palette.pressed), color(palette.ring));
    let group = SharedString::from(id.to_string());
    let changing = |content: Stateful<Div>, opacity: f32| {
        content.when(skin.mouse_here, |content| {
            content
                .group_hover(group.clone(), |style| style.opacity(opacity))
                .group_active(group.clone(), |style| style.opacity(opacity))
        })
    };
    let at_rest = changing(at_rest.id("at-rest"), 0.0);
    let on_hover = changing(on_hover.id("on-hover").absolute().inset_0().opacity(0.0), 1.0);
    let face = div()
        .id("face")
        .flex()
        .flex_1()
        .flex_col()
        .justify_center()
        .min_w_0()
        .min_h(rem(44.0))
        .rounded(rem(8.0))
        .when(skin.mouse_here, |face| {
            face.group_hover(group.clone(), |style| style.bg(hover))
                .group_active(group.clone(), |style| style.bg(pressed))
        })
        .child(div().relative().child(at_rest).child(on_hover));
    Button::new(id)
        .group(group)
        .accessibility_label(name)
        .min_w_0()
        .p(rem(RING / 2.0))
        .border(rem(RING / 2.0))
        .border_color(transparent_black())
        .rounded(rem(8.0 + RING))
        .focus_visible(move |style| style.border_color(ring))
        .child(face)
        .on_click(move |event, window, cx| {
            if event.click_count() <= 1 {
                on_press(window, cx);
            }
        })
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| on_action(window, cx))
}
