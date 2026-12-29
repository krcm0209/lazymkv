//! The four steps of a disc.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div,
};
use lazymkv_app_model::status::{StepRow, StepState};
use lazymkv_app_model::words;

use super::mark::{Mark, mark};
use crate::skin::{Skin, color, rem};

/// The steps, one below the other.
pub fn steps(rows: &[StepRow; 4], skin: &Skin) -> Div {
    div().flex().flex_col().gap(rem(14.0)).children(rows.iter().map(|row| step(row, skin)))
}

/// A step: its mark, its name and how far it is, which a screen reader says as one. In a narrow card the words at the
/// right go below the name.
fn step(row: &StepRow, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let (picture, ink) = match row.state {
        StepState::Done => (Mark::Check, palette.teal),
        StepState::Now => (Mark::Play, palette.gold),
        StepState::Next | StepState::Later => (Mark::Circle, palette.dusk),
    };
    let now = row.state == StepState::Now;
    let (name_weight, state_weight) =
        if now { (FontWeight::BOLD, FontWeight::BOLD) } else { (FontWeight::MEDIUM, FontWeight::NORMAL) };
    let state_ink = if now { palette.text } else { palette.dusk };
    let shown = |text: SharedString| Text::new_inaccessible(text.clone()).test_text(text);
    let name = div().min_w_0().font_weight(name_weight).child(shown(row.label.into()));
    let state = div().min_w_0().font_weight(state_weight).text_color(color(state_ink));
    let state = state.child(shown(SharedString::from(&row.right)));
    let texts = div().flex().flex_1().min_w_0().flex_wrap().justify_between().gap_x(rem(12.0)).child(name).child(state);
    div()
        .id(row.label)
        .role(Role::Label)
        .aria_value(words::filled(words::STEP_NAME, &[("step", row.label), ("state", &row.right)]))
        .flex()
        .items_start()
        .gap(rem(12.0))
        .text_size(rem(18.0))
        // The mark stands in the middle of the first line, which is 26 px high.
        .child(mark(picture, 22.0, 2.6, ink).mt(rem(2.0)))
        .child(texts)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{IntoElement as _, TestAppContext};
    use lazymkv_app_model::colors::look;

    use super::*;
    use crate::parts::testing::{heard, open, start};

    #[gpui_kit::test]
    fn a_step_says_its_state_in_words(cx: &mut TestAppContext) {
        start(cx);
        let row = |label: &'static str, state: StepState, right: &str| StepRow { label, state, right: right.into() };
        let rows = [
            row(words::STEP_READ, StepState::Done, words::STEP_DONE),
            row(words::STEP_COPY, StepState::Now, words::STEP_NOW),
            row(words::STEP_CHECK, StepState::Next, words::STEP_NEXT),
            row(words::STEP_LIBRARY, StepState::Later, "About 9:05 PM"),
        ];
        let skin = Skin::new(look(None), 100);
        let mut cx = open(cx, (400.0, 300.0), skin, move |skin| steps(&rows, skin).into_any_element());
        let heard = heard(&mut cx);
        // Each step is one part, so its name is not said once more by itself.
        let mut said: Vec<_> =
            heard.iter().filter(|part| part["role"] == "Label").filter_map(|part| part["value"].as_str()).collect();
        said.sort_unstable();
        assert_eq!(said, [
            "Check the copy, Next",
            "Copy the movie, Now",
            "Put it in your library, About 9:05 PM",
            "Read the disc, Done",
        ]);
        // The marks are not told of.
        assert!(heard.iter().all(|part| part["role"] != "Image"), "{heard:?}");
    }
}
