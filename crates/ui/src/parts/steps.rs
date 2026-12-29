//! The four steps of a disc, and the lines of the last check, which look the same.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div,
};
use lazymkv_app_model::checks::Verdict;
use lazymkv_app_model::colors::Rgb;
use lazymkv_app_model::status::{StepRow, StepState};
use lazymkv_app_model::words;

use super::mark::{Mark, mark};
use crate::skin::{Skin, color, rem};

/// The steps, one below the other.
pub fn steps(rows: &[StepRow; 4], skin: &Skin) -> Div {
    let palette = &skin.look.palette;
    below_each_other(rows.iter().map(|step| {
        let (picture, ink) = match step.state {
            StepState::Done => (Mark::Check, palette.teal),
            StepState::Now => (Mark::Play, palette.gold),
            StepState::Next | StepState::Later => (Mark::Circle, palette.dusk),
        };
        let now = step.state == StepState::Now;
        row(Row {
            picture,
            ink,
            name: step.label,
            name_weight: if now { FontWeight::BOLD } else { FontWeight::MEDIUM },
            state: &step.right,
            state_weight: if now { FontWeight::BOLD } else { FontWeight::NORMAL },
            state_ink: if now { palette.text } else { palette.dusk },
        })
    }))
}

/// The lines of the last check, one below the other.
pub fn checks(rows: &[(Verdict, &'static str)], skin: &Skin) -> Div {
    let palette = &skin.look.palette;
    below_each_other(rows.iter().map(|&(verdict, name)| {
        let (picture, ink) = match verdict {
            Verdict::Ok => (Mark::Check, palette.teal),
            Verdict::NotNeeded => (Mark::Dash, palette.dusk),
            Verdict::NotChecked => (Mark::Circle, palette.dusk),
            Verdict::Problem => (Mark::Warning, palette.coral),
        };
        let problem = verdict == Verdict::Problem;
        row(Row {
            picture,
            ink,
            name,
            name_weight: FontWeight::MEDIUM,
            state: verdict.word(),
            state_weight: if problem { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
            state_ink: if problem { palette.coral } else { palette.dusk },
        })
    }))
}

fn below_each_other(rows: impl Iterator<Item = Stateful<Div>>) -> Div {
    div().flex().flex_col().gap(rem(14.0)).children(rows)
}

/// What stands in a row: a mark, a name, and at the right how it is with that.
struct Row<'a> {
    picture: Mark,
    ink: Rgb,
    name: &'static str,
    name_weight: FontWeight,
    state: &'a str,
    state_weight: FontWeight,
    state_ink: Rgb,
}

/// The row, which a screen reader says as one. In a narrow card the words at the right go below the name.
fn row(row: Row) -> Stateful<Div> {
    let heard = words::filled(words::STEP_NAME, &[("step", row.name), ("state", row.state)]);
    let shown = |text: SharedString| Text::new_inaccessible(text.clone()).test_text(text);
    let name = div().min_w_0().font_weight(row.name_weight).child(shown(row.name.into()));
    let state = div().min_w_0().font_weight(row.state_weight).text_color(color(row.state_ink));
    let state = state.child(shown(row.state.into()));
    let texts = div().flex().flex_1().min_w_0().flex_wrap().justify_between().gap_x(rem(12.0)).child(name).child(state);
    div()
        .id(row.name)
        .role(Role::Label)
        .aria_value(heard)
        .flex()
        .items_start()
        .gap(rem(12.0))
        .text_size(rem(18.0))
        // The mark stands in the middle of the first line, which is 26 px high.
        .child(mark(row.picture, 22.0, 2.6, row.ink).mt(rem(2.0)))
        .child(texts)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{IntoElement as _, TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::look;

    use super::*;
    use crate::parts::testing::{heard, open, start};

    /// What a screen reader says of the rows, sorted.
    fn said(cx: &mut VisualTestContext) -> Vec<String> {
        let heard = heard(cx);
        let labels = heard.iter().filter(|part| part["role"] == "Label");
        let mut said: Vec<String> = labels.filter_map(|part| part["value"].as_str()).map(str::to_owned).collect();
        said.sort_unstable();
        said
    }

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
        // Each step is one part, so its name is not said once more by itself.
        assert_eq!(said(&mut cx), [
            "Check the copy, Next",
            "Copy the movie, Now",
            "Put it in your library, About 9:05 PM",
            "Read the disc, Done",
        ]);
        // The marks are not told of.
        let heard = heard(&mut cx);
        assert!(heard.iter().all(|part| part["role"] != "Image"), "{heard:?}");
    }

    #[gpui_kit::test]
    fn a_line_of_the_last_check_says_its_verdict_in_words(cx: &mut TestAppContext) {
        start(cx);
        let rows = [
            (Verdict::Ok, words::GROUP_MAKEMKV),
            (Verdict::Problem, words::GROUP_FOLDERS),
            (Verdict::NotChecked, words::GROUP_MOVIE_NAMES),
            (Verdict::NotNeeded, words::GROUP_MESSAGES),
        ];
        let skin = Skin::new(look(None), 100);
        let mut cx = open(cx, (400.0, 300.0), skin, move |skin| checks(&rows, skin).into_any_element());
        assert_eq!(said(&mut cx), [
            "Folders, Problem",
            "MakeMKV, OK",
            "Messages, Not needed",
            "Movie names, Not checked yet",
        ]);
    }
}
