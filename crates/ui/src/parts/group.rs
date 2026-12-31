//! What the review page asks about one thing, such as a track: what is known about it, its answers, and what belongs to
//! them. And a list of such groups that can be folded away.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Div, Entity, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Text,
    Window, div, relative,
};
use lazymkv_app_model::colors::Rgb;
use lazymkv_app_model::direction::pieces_from_the_right;
use lazymkv_app_model::review::{AnswerLine, Folded, Group, Press, TextLine};
use lazymkv_app_model::words::review as text;

use super::answers::{Shown, answers_beside, row_button};
use super::around::{Around, paragraphs, problem};
use super::button::{ButtonKind, RING, button};
use super::card::{card_heading, frame, paragraph};
use super::field::field;
use super::mark::{Mark, mark};
use super::play_line::play_line;
use crate::in_view::InView;
use crate::skin::{Skin, color, rem};

/// A group as a card. `typed` is the text of its field, which the page keeps as [`new_field`](super::new_field) made
/// it; without it the group shows no field, also where it has one.
///
/// What this gives has the group's name for a screen reader, and its problem as the description. It has no looks of its
/// own, so the page can give it the focus as it does with a card of the status page.
pub fn group(
    group: &Group,
    typed: Option<&Entity<InputState>>,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let shown = group_while_said(group, typed, around, on_press);
    shown.when_some(group.problem.as_ref(), |group, problem| group.aria_description(SharedString::from(problem)))
}

/// The same while a screen reader says the group's problem by itself. The group does not have it as its description
/// then, or it would be said twice.
pub(crate) fn group_while_said(
    group: &Group,
    typed: Option<&Entity<InputState>>,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let skin = around.skin;
    let palette = &skin.look.palette;
    let head = group.head.as_ref().map(|head| card_heading(2, head));
    let has_head = head.is_some();
    let about = (!group.about.is_empty()).then(|| {
        // It is laid out where the sentence stood that went away, and nobody sees or hears it.
        let room = group.room.as_ref().map(|text| div().invisible().child(Text::new_inaccessible(text.into())));
        let mut known = paragraphs("about", &group.about);
        let about = div().min_w_0().text_size(rem(17.0)).text_color(color(palette.dusk));
        // Beside the head the letters of both stand on one line.
        let about = about.when(has_head, |about| about.pt(rem(4.0)));
        about.children(known.next()).children(room).children(known)
    });
    let top = (has_head || about.is_some())
        .then(|| div().flex().flex_wrap().items_start().gap_x(rem(10.0)).children(head).children(about));
    let lines = (!group.lines.is_empty()).then(|| said_by_the_track(&group.lines, skin));
    let play = group.play.as_ref().map(|play| play_line(&group.field, play, around, on_press.clone()));
    let answers = (!group.answers.is_empty()).then(|| choices(group, around, &on_press));
    let typed = group.text.as_ref().zip(typed).map(|(line, state)| typed_text(&group.field, line, state, around));
    let problem = group.problem.as_ref().map(|text| problem("problem", text, skin));
    let card = frame("card", false, skin)
        .children(top)
        .children(lines)
        .children(play)
        .children(answers)
        .children(typed)
        .children(problem);
    div()
        .id(SharedString::from(&group.field))
        .role(Role::Group)
        .aria_label(SharedString::from(&group.name))
        .flex()
        .flex_col()
        // It is as high as the highest one beside it.
        .child(card.flex_grow_1())
}

/// Lines of a track's subtitles, in a box of their own. Each is a text of its own: one that is read from the right to
/// the left changes nothing in the one below it.
fn said_by_the_track(lines: &[String], skin: &Skin) -> Div {
    let palette = &skin.look.palette;
    let lines = lines.iter().enumerate().map(|(at, line)| match pieces_from_the_right(line) {
        Some(pieces) => line_from_the_right(at, line, pieces).into_any_element(),
        None => paragraph(("line", at), line).into_any_element(),
    });
    div()
        .flex()
        .flex_col()
        .gap(rem(4.0))
        .px(rem(18.0))
        .py(rem(14.0))
        .rounded(rem(8.0))
        .bg(color(palette.sign_black))
        // In a contrast theme all grounds are the same.
        .when(!skin.look.decorated, |lines| lines.border(rem(2.0)).border_color(color(palette.tube_off)))
        .text_size(rem(17.0))
        .children(lines)
}

/// A line in its pieces, which begins at the right and goes on below in the order that it is read. A screen reader is
/// given the line as it is.
fn line_from_the_right(at: usize, line: &str, pieces: Vec<String>) -> impl IntoElement {
    let line = SharedString::from(line);
    let pieces = pieces.into_iter().enumerate().map(|(piece_at, piece)| {
        let place = move || format!("line {at}, piece {piece_at}");
        div().debug_selector(place).min_w_0().child(Text::new_inaccessible(piece.into()))
    });
    div()
        .id(("line", at))
        .role(Role::Label)
        .aria_value(line.clone())
        .flex()
        .flex_row_reverse()
        .flex_wrap()
        // About as wide as the space between two words.
        .gap_x(rem(4.5))
        .children(pieces)
        .test_text(line)
}

/// The answers of `group`, with "Look it up" beside those that have an address.
fn choices(
    group: &Group,
    around: &Around,
    on_press: &(impl Fn(Press, &mut Window, &mut App) + Clone + 'static),
) -> Stateful<Div> {
    let field = &group.field;
    let shown = |(at, answer): (usize, &AnswerLine)| {
        let choose = Press::Choose { field: field.clone(), word: answer.word.clone() };
        let shown = Shown {
            value: SharedString::from(&answer.word),
            head: SharedString::from(&answer.head),
            below: answer.more.as_ref().map(SharedString::from),
            mark: answer.guess.then(|| SharedString::from(text::GUESS)),
            chosen: answer.chosen,
            focus: (around.focus)(field, &choose),
        };
        let look_up = answer.look_up.as_ref().map(|address| {
            let press = Press::LookUp(address.clone());
            let button = around.button(field, ("look-up", at), ButtonKind::Link, text::LOOK_IT_UP, press, on_press);
            let button = match &answer.look_up_reads {
                Some(name) => button.reads(name),
                None => button,
            };
            button.into_any_element()
        });
        (shown, look_up)
    };
    let shown: Vec<(Shown, Option<AnyElement>)> = group.answers.iter().enumerate().map(shown).collect();
    let (field, on_press) = (field.clone(), on_press.clone());
    answers_beside("answers", &group.name, shown, around.in_view, around.skin, move |word, _, window, cx| {
        on_press(Press::Choose { field: field.clone(), word: word.to_owned() }, window, cx);
    })
}

/// The text field of the group `part`, and beside it the names that can be picked in place of typing.
fn typed_text(part: &str, line: &TextLine, state: &Entity<InputState>, around: &Around) -> Typed {
    // They stand in a part of their own. An answer of the group could have the same word.
    let names = format!("{part}, names");
    let usual = line.usual.iter().enumerate().map(|(at, &name)| {
        let state = state.clone();
        let pick = move |window: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| {
                state.set_value(name, window, cx);
                // The kit tells the page only of what is typed, and this is the same to it.
                cx.emit(InputEvent::Change);
            });
        };
        let press = Press::Choose { field: part.to_owned(), word: name.to_owned() };
        let button = button(("usual", at), ButtonKind::Quiet, name, around.skin, pick);
        around.control(&names, &press, button).into_any_element()
    });
    let field = field(state, line.label, None, Vec::new(), usual.collect(), around.skin);
    Typed { field, state: state.clone(), in_view: around.in_view.clone(), skin: *around.skin }
}

/// A text field that stays in view while it has the focus.
#[derive(IntoElement)]
struct Typed {
    field: Stateful<Div>,
    state: Entity<InputState>,
    in_view: InView,
    skin: Skin,
}

impl RenderOnce for Typed {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Typed { field, state, in_view, skin } = self;
        in_view.watched(field, &state.focus_handle(cx), &skin, window)
    }
}

/// A list that can be folded away: a button with its name, and below it the groups while it is open. None of them has a
/// text field, since only a version has one and versions are never folded away.
pub fn folded(
    folded: &Folded,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    folded_while_said(folded, None, around, on_press)
}

/// The same while a screen reader says the problem of the group `said` by itself.
pub(crate) fn folded_while_said(
    folded: &Folded,
    said: Option<&str>,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let (skin, is_open) = (around.skin, folded.is_open);
    let palette = &skin.look.palette;
    let name = SharedString::from(&folded.name);
    let bright = skin.look.on_hover(palette.text);
    let layers = [(palette.text, palette.teal), (bright, bright)];
    let layers = layers.map(|(letters, sign)| fold_row(name.clone(), is_open, letters, sign));
    let (clicked, asked) = (on_press.clone(), on_press.clone());
    let row = row_button("fold".into(), name, layers, skin, move |window, cx| clicked(Press::Fold, window, cx))
        .aria_expanded(is_open)
        // A screen reader can also ask for the other state by its name.
        .on_a11y_action(
            if is_open { AccessibleAction::Collapse } else { AccessibleAction::Expand },
            move |_, window, cx| asked(Press::Fold, window, cx),
        );
    let row = around.control("folded", &Press::Fold, row);
    let groups = is_open.then(|| {
        let groups = folded.groups.iter().map(|each| match said == Some(each.field.as_str()) {
            true => group_while_said(each, None, around, on_press.clone()),
            false => group(each, None, around, on_press.clone()),
        });
        div().flex().flex_col().gap(rem(16.0)).children(groups)
    });
    div()
        .id("folded")
        .flex()
        .flex_col()
        .gap(rem(10.0))
        .child(div().flex().flex_col().m(rem(-RING)).child(row))
        .children(groups)
}

/// What stands in the row of a list that can be folded away: whether it is open, as a sign, and its name.
fn fold_row(name: SharedString, is_open: bool, letters: Rgb, sign: Rgb) -> Div {
    let picture = if is_open { Mark::Open } else { Mark::Closed };
    // A screen reader is given both with the button.
    let name = Text::new_inaccessible(name.clone()).test_text(name);
    div()
        .flex()
        .items_start()
        .gap(rem(12.0))
        .px(rem(8.0))
        .py(rem(8.0))
        .text_size(rem(19.0))
        .line_height(relative(1.45))
        .font_weight(FontWeight::BOLD)
        .text_color(color(letters))
        // The sign stands in the middle of the first line.
        .child(mark(picture, 22.0, 3.0, sign).mt(rem(3.0)))
        .child(div().flex_1().min_w_0().child(name))
}
