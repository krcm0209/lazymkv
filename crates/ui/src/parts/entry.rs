//! Something that waits for the user.

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::{
    Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div, text, transparent_black,
};
use lazymkv_app_model::status::Entry;

use super::button::{RING, button_row};
use crate::skin::{Skin, color, rem};

/// An entry of the card "Waiting for you": what it is about, what there is to say, and its buttons, which the page
/// makes. The page can give it the focus, to show the user what a message was about. Then it has the focus ring. The
/// Tab key does not stop here and goes on to the buttons.
pub fn entry(entry: &Entry, buttons: Vec<Button>, focus: &FocusHandle, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let ring = color(palette.ring);
    let title = SharedString::from(&entry.title);
    let said = SharedString::from(&entry.said);
    let heading = div()
        .id("title")
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(title.clone())
        .font_weight(FontWeight::BOLD)
        .child(Text::new_inaccessible(title.clone()).test_text(title.clone()));
    let details = entry.details.as_ref().map(|details| {
        let details = SharedString::from(details);
        let shown = text!(id = "details", details.clone()).test_text(details);
        div().text_size(rem(17.0)).text_color(color(palette.dusk)).child(shown)
    });
    div()
        .id(SharedString::from(&entry.key))
        .role(Role::Group)
        .aria_label(title)
        // A message leads the user here, and a screen reader then says why, not only which disc it is.
        .aria_description(said.clone())
        .track_focus(focus)
        // Only the page gives it the focus. GPUI would do so at a press of any mouse button on its text, too.
        .on_any_mouse_down(|_, window, _| window.prevent_default())
        // As with a button, the ring is there all the time and only turns visible, so nothing moves. It shows after a
        // click on a message too, so it cannot wait for a key as a button's does.
        .m(rem(-RING))
        .p(rem(RING / 2.0))
        .border(rem(RING / 2.0))
        .border_color(transparent_black())
        .rounded(rem(8.0))
        .focus(move |style| style.border_color(ring))
        .flex()
        .flex_col()
        .gap(rem(14.0))
        .text_size(rem(18.0))
        .child(div().child(heading).child(text!(id = "said", said.clone()).test_text(said)).children(details))
        .children((!buttons.is_empty()).then(|| button_row(buttons)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{IntoElement as _, MouseButton, TestAppContext, VisualTestContext, point, px};
    use lazymkv_app_model::colors::{Rgb, look};
    use lazymkv_app_model::words;

    use super::*;
    use crate::parts::testing::{draw, heard, open, start};
    use crate::parts::{ButtonKind, button};

    #[gpui_kit::test]
    fn an_entry_takes_the_focus_and_the_tab_key_goes_on_to_its_buttons(cx: &mut TestAppContext) {
        start(cx);
        let focus = cx.update(|cx| cx.focus_handle());
        let shown = Entry {
            key: "job 7".into(),
            title: "The Paper Lighthouse".into(),
            said: words::DISC_FIRST.into(),
            details: None,
            buttons: Vec::new(),
        };
        let tracked = focus.clone();
        let mut look = look(None);
        look.palette.ring = Rgb(1, 2, 3); // nothing else in the window has this color
        let mut cx = open(cx, (400.0, 300.0), Skin::new(look, 100), move |skin| {
            let labels = [words::BUTTON_TRY_AGAIN, words::BUTTON_DELETE_COPY];
            let buttons = labels.map(|label| button(label, ButtonKind::Second, label, skin, |_, _| ()));
            entry(&shown, buttons.into(), &tracked, skin).into_any_element()
        });
        let is_focused = |cx: &mut VisualTestContext, label: &str| {
            cx.update(|window, _| window.find_by_label(label).focused() == Some(true))
        };
        // Whether the entry has the focus, and whether there is a ring in the window.
        let entry_has = |cx: &mut VisualTestContext| {
            draw(cx);
            cx.update(|window, _| {
                let ring = color(Rgb(1, 2, 3));
                (focus.is_focused(window), window.painted_quads().iter().any(|quad| quad.border_color == ring))
            })
        };
        // A press on its title does nothing, whichever button it is.
        for pressed in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            cx.update(|window, cx| {
                let title = point(px(20.0), px(12.0));
                window.pointer_down(title, pressed, cx);
                window.pointer_up(title, pressed, cx);
            });
            assert_eq!(entry_has(&mut cx), (false, false), "{pressed:?}");
        }
        // The page's doing, and the mouse was what the user used last.
        cx.update(|window, cx| focus.focus(window, cx));
        assert_eq!(entry_has(&mut cx), (true, true));
        for label in [words::BUTTON_TRY_AGAIN, words::BUTTON_DELETE_COPY, words::BUTTON_TRY_AGAIN] {
            cx.update(|window, cx| window.press("tab", cx));
            assert!(is_focused(&mut cx, label), "{label}");
        }
        // A screen reader says what the entry is about when the focus comes to it, and why it is there.
        let heard = heard(&mut cx);
        let group = heard.iter().find(|part| part["role"] == "Group" && part["label"] == "The Paper Lighthouse");
        let group = group.unwrap_or_else(|| panic!("no group in {heard:?}"));
        assert_eq!(group["description"], words::DISC_FIRST);
    }
}
