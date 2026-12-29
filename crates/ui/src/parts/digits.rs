//! The digits of the sign: the large ones, and the rows below them.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, relative, text,
};
use lazymkv_app_model::layout;
use lazymkv_app_model::status::Digits;

use super::fitted::Fitted;
use crate::skin::{DIGITS_FONT, Skin, color, rem};

/// The digits in their box. The large ones shrink when they are too long for it, as a clock's time in another language
/// can be. A row's two texts stand one below the other when the box is too narrow for them.
pub(super) fn digits(digits: &Digits, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let light = color(if digits.lit { palette.gold } else { palette.dusk });
    let large = SharedString::from(&digits.large);
    let large = div()
        .id("large")
        .role(Role::Label)
        .aria_value(large.clone())
        .pb(rem(4.0))
        .font_family(DIGITS_FONT)
        .line_height(relative(0.8))
        .text_color(light)
        .child(Fitted::new(large.clone(), layout::DIGITS).test_text(large));
    let rows = digits.rows.iter().map(|(name, value)| {
        let value = SharedString::from(value);
        let name_text = div().min_w_0().text_size(rem(17.0)).font_weight(FontWeight::MEDIUM);
        let value_text = div().min_w_0().font_family(DIGITS_FONT).text_size(rem(42.0)).line_height(relative(1.0));
        div()
            .id(*name)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(rem(12.0))
            .min_h(rem(46.0))
            .child(name_text.child(text!(id = "name", *name).test_text(*name)))
            .child(value_text.text_color(light).child(text!(id = "value", value.clone()).test_text(value)))
    });
    div()
        .id("digits")
        .debug_selector(|| "digits".into())
        .flex()
        .flex_col()
        .justify_center()
        .px(rem(22.0))
        .py(rem(14.0))
        .rounded(rem(4.0))
        .border(rem(2.0))
        .border_color(color(palette.tube_off))
        .bg(color(palette.sign_black))
        .text_color(color(palette.text))
        .child(large)
        .children(rows)
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::test_support::texts;
    use gpui_kit::{IntoElement as _, TestAppContext, px};
    use lazymkv_app_model::colors::look;

    use super::*;
    use crate::parts::testing::{open, start};

    #[gpui_kit::test]
    fn a_long_clock_has_smaller_digits_and_stays_in_the_box(cx: &mut TestAppContext) {
        start(cx);
        // The text's height: one line of 124 px letters, one of 60 px, and three of the smallest, which are 42 px. A
        // line is 0.8 as high as its letters.
        for (large, height) in [("62%", 99.0), ("8:40 PM", 48.0), ("8:40 in the evening", 100.5)] {
            let mut cx = open(cx, (320.0, 400.0), Skin::new(look(None), 100), move |skin| {
                let rows = vec![("Ready at", "8:40 in the evening".to_owned())];
                digits(&Digits { large: large.to_owned(), rows, lit: true }, skin).into_any_element()
            });
            let shown = cx.update(|window, _| texts(window));
            let clock = shown.iter().find(|text| text.text() == large).expect("the large digits").bounds();
            assert_eq!(clock.size.height, px(height), "{large}");
            let frame = cx.debug_bounds("digits").expect("the box");
            for text in &shown {
                let bounds = text.bounds();
                assert!(bounds.left() >= frame.left() && bounds.right() <= frame.right(), "{text:?}, {frame:?}");
            }
        }
    }
}
