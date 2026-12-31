//! The button that plays a video in the user's own player, and what stands under it.

use gpui_kit::{App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful, Styled as _, Window, div};
use lazymkv_app_model::review::{PlayLine, Press};
use lazymkv_app_model::words::filled;
use lazymkv_app_model::words::review as text;

use super::around::{Around, control_row};
use super::button::ButtonKind;
use super::card::paragraph;
use super::live::Live;
use crate::skin::{color, rem};

/// The button that plays the video of the group `field`, and where the player has what the group is about. After the
/// first press also what to do if Windows asks for an app, and where the file is, in case that no player opened: the
/// app cannot see whether one did.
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
        let which_app = aside().child(paragraph("which-app", text::WHICH_APP));
        // One word that is longer than a line, as a path can be, goes on in the next line at any letter.
        let where_it_is = paragraph("path", filled(text::DID_NOT_OPEN, &[("path", path)]));
        let where_it_is = aside().debug_selector(|| "path".into()).child(where_it_is);
        let button = |id: &'static str, label: &'static str, press: Press| {
            around.button(field, id, ButtonKind::Quiet, label, press, &on_press)
        };
        let (field_of, path_of) = (|| field.to_owned(), || path.clone());
        let buttons = control_row([
            button("copy", text::BUTTON_COPY, Press::CopyPath { field: field_of(), path: path_of() }),
            button("show", text::BUTTON_SHOW_IN_FOLDER, Press::ShowFolder { field: field_of(), path: path_of() }),
        ]);
        // It is there as long as the buttons are, or a screen reader would not say it when it comes. It comes after
        // them, so neither moves.
        let copied = Live::new("copied", if play.copied { text::COPIED } else { "" });
        let buttons = buttons.items_center().child(copied);
        div().flex().flex_col().gap(rem(10.0)).child(which_app).child(where_it_is).child(buttons)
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
