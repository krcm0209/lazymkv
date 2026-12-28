//! The sign over the entrance: two lines of letters in two tubes, lit or not.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, BoxShadow, Div, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Text, Window, div, px, relative,
};

use crate::skin::{SIGN_FONT, Skin, color, rem};

/// The blur of the sign's glow, in pixels at 100%. GPUI's radius is the blur's deviation, which is half of what CSS
/// calls the radius: here 26 px.
const GLOW: f32 = 13.0;

/// How far beyond the sign GPUI draws the glow, in pixels at 100%: three times the deviation. Where the sign is nearer
/// than this to a place where the page is cut off, the glow ends there in a straight line.
pub const GLOW_REACH: f32 = 3.0 * GLOW;

/// The sign; [`sign`] makes it.
#[derive(IntoElement)]
pub struct Sign {
    small: SharedString,
    title: SharedString,
    lit: bool,
    skin: Skin,
}

/// A sign with a small line over its title. The title is the page's first heading.
pub fn sign(small: &str, title: &str, lit: bool, skin: &Skin) -> Sign {
    Sign { small: small.into(), title: title.into(), lit, skin: *skin }
}

impl RenderOnce for Sign {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) / self.skin.factor();
        self.drawn(width)
    }
}

impl Sign {
    /// The sign in a window this wide, in pixels at 100%.
    fn drawn(self, width: f32) -> Div {
        let Sign { small, title, lit, skin } = self;
        let palette = &skin.look.palette;
        let decorated = skin.look.decorated;
        let (outer, inner) = if lit { (palette.pink, palette.teal) } else { (palette.tube_off, palette.tube_off) };
        // Red is too faint on the unlit sign.
        let (ground, small_ink) = if lit { (palette.cream, palette.red) } else { (palette.unlit, palette.ink) };
        // The rule between the lines is decoration; in a contrast theme nothing is faint.
        let rule = color(palette.ink).opacity(if decorated { 0.2 } else { 1.0 });
        // GPUI has neither capitals nor spaced letters as a style. Readers get the words as they are written, since
        // some spell out what is all capitals.
        let shown = |text: &SharedString| {
            let capitals = SharedString::from(text.to_uppercase());
            Text::new_inaccessible(capitals.clone()).test_text(capitals)
        };

        let small_line = div()
            .id("sign-small")
            .role(Role::Label)
            .aria_value(small.clone())
            .pt(rem(4.0))
            .pb(rem(8.0))
            .border_b(rem(2.0))
            .border_color(rule)
            .text_size(rem(27.0))
            .line_height(relative(1.2))
            .text_color(color(small_ink))
            .child(shown(&small));
        let title_line = div()
            .id("sign-title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title.clone())
            .py(rem(14.0))
            .text_size(rem((width * 0.056).clamp(38.0, 72.0)))
            .line_height(relative(1.08))
            .text_color(color(palette.ink))
            .child(shown(&title));
        let panel = div()
            .rounded(rem(4.0))
            .bg(color(ground))
            .px(rem(if width < 480.0 { 16.0 } else { 28.0 }))
            .pt(rem(12.0))
            .pb(rem(14.0))
            .font_family(SIGN_FONT)
            .child(small_line)
            .child(title_line);
        let inner_tube = div()
            .rounded(rem(9.0))
            .border(rem(2.0))
            .border_color(color(inner))
            .bg(color(palette.card))
            .p(rem(16.0))
            .child(panel);
        div()
            .debug_selector(|| "sign".into())
            .rounded(rem(16.0))
            .border(rem(4.0))
            .border_color(color(outer))
            // GPUI draws a shadow under the whole box, so the box needs a ground of its own.
            .bg(color(palette.black))
            .p(rem(8.0))
            .when(lit && decorated, |tube| {
                let glow = color(palette.pink).opacity(0.5);
                tube.shadow(vec![BoxShadow::new(px(0.0), px(0.0), glow).blur_radius(px(GLOW * skin.factor()))])
            })
            .child(inner_tube)
    }
}

#[cfg(test)]
mod tests {
    use lazymkv_app_model::colors::look;
    use lazymkv_platform::look::SystemColors;

    use super::*;

    const DARK_THEME: SystemColors = SystemColors {
        window: (0, 0, 0),
        window_text: (255, 255, 255),
        hot_light: (255, 255, 0),
        highlight: (26, 235, 255),
        highlight_text: (0, 0, 0),
        gray_text: (63, 242, 63),
        button_face: (0, 0, 0),
        button_text: (255, 255, 255),
    };

    fn glows(lit: bool, theme: Option<&SystemColors>) -> bool {
        let mut drawn = sign("small", "title", lit, &Skin::new(look(theme), 100)).drawn(1280.0);
        drawn.style().box_shadow.as_ref().is_some_and(|shadows| !shadows.is_empty())
    }

    #[test]
    fn only_a_lit_sign_glows_and_none_in_a_contrast_theme() {
        assert!(glows(true, None));
        assert!(!glows(false, None));
        assert!(!glows(true, Some(&DARK_THEME)));
        assert!(!glows(false, Some(&DARK_THEME)));
    }
}
