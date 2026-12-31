//! The button that plays a video in the user's own player, and what stands under it.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, Window, div,
};
use lazymkv_app_model::review::{PlayLine, Press};
use lazymkv_app_model::words::filled;
use lazymkv_app_model::words::review as text;

use super::around::{Around, control_row};
use super::button::{ButtonKind, RING};
use super::card::paragraph;
use super::live::Live;
use crate::skin::{color, rem};

/// The button that plays the video of the group `field`, and where the player has what the group is about. After the
/// first press also what to do if Windows asks for an app, and where the file is, in case that no player opened: the
/// app cannot see whether one did. If Windows did not even take the file, only the path stands there.
pub fn play_line(
    field: &str,
    play: &PlayLine,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let aside = || div().text_size(rem(17.0)).text_color(color(around.skin.look.palette.dusk));
    let press = Press::Play { field: field.to_owned(), video: play.video.clone() };
    let start = around.button(field, "play", ButtonKind::Play, &play.label, press, &on_press);
    let place = play.place.as_ref().map(|place| aside().child(paragraph("place", place)));
    let file = play.path.as_ref().map(|path| {
        let which_app = (!play.failed).then(|| aside().child(paragraph("which-app", text::WHICH_APP)));
        let where_it_is = aside().child(where_it_is(path, play.failed));
        let button = |id: &'static str, label: &'static str, press: Press| {
            around.button(field, id, ButtonKind::Quiet, label, press, &on_press)
        };
        let (field_of, path_of) = (|| field.to_owned(), || path.clone());
        let buttons = control_row([
            button("copy", text::BUTTON_COPY, Press::CopyPath { field: field_of(), path: path_of() }),
            button("show", text::BUTTON_SHOW_IN_FOLDER, Press::ShowFolder { field: field_of(), path: path_of() }),
        ]);
        // It is there as long as the buttons are, or a screen reader would not say it when it comes. It comes after
        // them, so neither moves. Below them it begins where their faces do, and those stand on the lines of the text.
        let copied = Live::new("copied", if play.copied { text::COPIED } else { "" });
        let buttons = buttons.items_center().child(div().ml(rem(RING)).child(copied));
        div().flex().flex_col().gap(rem(10.0)).children(which_app).child(where_it_is).child(buttons)
    });
    div()
        .id(SharedString::from(format!("play {field}")))
        .flex()
        .flex_col()
        .gap(rem(10.0))
        .child(control_row([start]))
        .children(place)
        .children(file)
}

/// Where the file is. The path begins on a line of its own, since a line can end between the two backslashes that the
/// name of a share begins with. A screen reader is given all of it as one sentence. After a try that `failed` the path
/// stands alone: the words before it say that the file is there.
fn where_it_is(path: &str, failed: bool) -> impl IntoElement + use<> {
    let sentence = |path| filled(text::DID_NOT_OPEN, &[("path", path)]);
    let before = (!failed).then(|| SharedString::from(sentence("").trim_end()));
    let said = SharedString::from(if failed { path.to_owned() } else { sentence(path) });
    // One word that is longer than a line, as a path can be, goes on in the next line at any letter.
    let alone = div().debug_selector(|| "path".into()).child(Text::new_inaccessible(SharedString::from(path)));
    div()
        .id("path")
        .role(Role::Label)
        .aria_value(said.clone())
        .children(before.map(|before| div().child(Text::new_inaccessible(before))))
        .child(alone)
        .test_text(said)
}
