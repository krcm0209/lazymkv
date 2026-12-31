//! The sign over the entrance: letters, digits and bulbs in two tubes, lit or not.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, BoxShadow, Div, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled, Text, Window, div, px, relative, text,
};
use lazymkv_app_model::layout;
use lazymkv_app_model::status::{Bulbs, Digits, SignText};

use super::fitted::Fitted;
use crate::skin::{SIGN_FONT, Skin, color, rem};

/// The blur of the sign's glow, in pixels at 100%. GPUI's radius is the blur's deviation, which is half of what CSS
/// calls the radius: here 26 px.
const GLOW: f32 = 13.0;

/// How far beyond the sign GPUI draws the glow, in pixels at 100%: three times the deviation. Where the sign is nearer
/// than this to a place where the page is cut off, the glow ends there in a straight line.
pub const GLOW_REACH: f32 = 3.0 * GLOW;

/// The room between the sign's letters and its digits, in pixels at 100%, and how the two share the width.
const BETWEEN: f32 = 16.0;
const LETTERS: f32 = 2.5;
const NUMBERS: f32 = 1.1;

/// The sign; [`sign`] makes it.
#[derive(IntoElement)]
pub struct Sign {
    text: SignText,
    digits: Digits,
    bulbs: Option<Bulbs>,
    note: Option<SharedString>,
    skin: Skin,
}

/// The sign over the page: its letters, the digits beside or below them, and under both the bulbs and a note. The title
/// is the page's first heading. An empty line above or below the title is not there, and neither are digits that say
/// nothing.
pub fn sign(text: &SignText, digits: &Digits, bulbs: Option<&Bulbs>, note: Option<&str>, skin: &Skin) -> Sign {
    Sign {
        text: text.clone(),
        digits: digits.clone(),
        bulbs: bulbs.cloned(),
        note: note.map(SharedString::from),
        skin: *skin,
    }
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
        let Sign { text, digits, bulbs, note, skin } = self;
        let palette = &skin.look.palette;
        let lit = text.lit;
        let (outer, inner) = if lit { (palette.pink, palette.teal) } else { (palette.tube_off, palette.tube_off) };
        let letters = letters(&text, width, &skin);
        let has_digits = !digits.large.is_empty() || !digits.rows.is_empty();
        let upper = if has_digits {
            let digits = super::digits::digits(&digits, &skin);
            let both = div().flex().gap(rem(BETWEEN));
            if layout::digits_beside(width) {
                both.child(share(letters, LETTERS)).child(share(digits, NUMBERS))
            } else {
                both.flex_col().child(letters).child(digits)
            }
        } else {
            letters
        };
        let note = note.map(|note| {
            let shown = text!(id = "note", note.clone()).test_text(note);
            div().pt(rem(12.0)).text_size(rem(18.0)).text_color(color(palette.text)).child(shown)
        });
        let inner_tube = div()
            .rounded(rem(9.0))
            .border(rem(2.0))
            .border_color(color(inner))
            .bg(color(palette.card))
            .p(rem(16.0))
            .child(upper)
            .children(bulbs.map(|bulbs| div().pt(rem(16.0)).child(super::bulbs::bulbs(&bulbs, width, &skin))))
            .children(note);
        div()
            .debug_selector(|| "sign".into())
            .rounded(rem(16.0))
            .border(rem(4.0))
            .border_color(color(outer))
            // GPUI draws a shadow under the whole box, so the box needs a ground of its own.
            .bg(color(palette.black))
            .p(rem(8.0))
            .when(lit && skin.look.decorated, |tube| {
                let glow = color(palette.pink).opacity(0.5);
                tube.shadow(vec![BoxShadow::new(px(0.0), px(0.0), glow).blur_radius(px(GLOW * skin.factor()))])
            })
            .child(inner_tube)
    }
}

/// Gives a part its share of the sign's width, whatever is in it.
fn share<T: Styled>(part: T, share: f32) -> T {
    part.flex_grow(share).flex_basis(px(0.0)).min_w_0()
}

/// The panel with the letters: the small line, the title, and the line below it where there is one.
fn letters(text: &SignText, width: f32, skin: &Skin) -> Div {
    let palette = &skin.look.palette;
    // Red is too faint on the unlit sign.
    let (ground, small_ink) = if text.lit { (palette.cream, palette.red) } else { (palette.unlit, palette.ink) };
    // The rules between the lines are decoration; in a contrast theme nothing is faint.
    let rule = color(palette.ink).opacity(if skin.look.decorated { 0.2 } else { 1.0 });
    // GPUI has neither capitals nor spaced letters as a style. Readers get the words as they are written, since some
    // spell out what is all capitals.
    let capitals = |text: &str| SharedString::from(text.to_uppercase());
    // A line of small letters, whose id a screen reader's tree has.
    let line = |id: &'static str, text: &str| {
        let shown = capitals(text);
        div()
            .id(id)
            .role(Role::Label)
            .aria_value(SharedString::from(text))
            .text_size(rem(27.0))
            .line_height(relative(1.2))
            .child(Text::new_inaccessible(shown.clone()).test_text(shown))
    };
    let title = capitals(&text.title);
    let title = div()
        .id("sign-title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(SharedString::from(&text.title))
        .py(rem(14.0))
        .line_height(relative(1.08))
        .child(Fitted::new(title.clone(), layout::TITLE).test_text(title));
    let (has_small, has_line) = (!text.small.is_empty(), !text.line.is_empty());
    div()
        .debug_selector(|| "sign-panel".into())
        .rounded(rem(4.0))
        .bg(color(ground))
        .px(rem(if width < 480.0 { 16.0 } else { 28.0 }))
        .pt(rem(12.0))
        .pb(rem(14.0))
        .font_family(SIGN_FONT)
        .text_color(color(palette.ink))
        .children(has_small.then(|| {
            line("sign-small", &text.small)
                .pt(rem(4.0))
                .pb(rem(8.0))
                .border_b(rem(2.0))
                .border_color(rule)
                .text_color(color(small_ink))
        }))
        .child(title.when(has_line, |title| title.border_b(rem(2.0)).border_color(rule)))
        .children(has_line.then(|| line("sign-line", &text.line).pt(rem(10.0))))
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::test_support::{TextSnapshot, texts};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::look;
    use lazymkv_platform::look::SystemColors;

    use super::*;
    use crate::parts::testing::{open, start};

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

    /// A sign with this title that has everything a sign can have.
    fn full(title: &str, lit: bool, skin: &Skin) -> Sign {
        let (small, line) = ("Now copying".to_owned(), "Leave the disc in the drive".to_owned());
        let text = SignText { small, title: title.to_owned(), line, lit };
        let rows = vec![("Time left", "18 min".to_owned()), ("Ready at", "8:40 PM".to_owned())];
        let digits = Digits { large: "62%".to_owned(), rows, lit };
        sign(&text, &digits, Some(&Bulbs { percent: 62 }), Some("The drive is slow today."), skin)
    }

    fn glows(lit: bool, theme: Option<&SystemColors>) -> bool {
        let mut drawn = full("title", lit, &Skin::new(look(theme), 100)).drawn(1280.0);
        drawn.style().box_shadow.as_ref().is_some_and(|shadows| !shadows.is_empty())
    }

    #[test]
    fn only_a_lit_sign_glows_and_none_in_a_contrast_theme() {
        assert!(glows(true, None));
        assert!(!glows(false, None));
        assert!(!glows(true, Some(&DARK_THEME)));
        assert!(!glows(false, Some(&DARK_THEME)));
    }

    /// The size of the title's letters, in pixels at 100%, and how many lines it has. Its height tells both, but for
    /// one case: two lines of 72 px are as high as three of 48. The larger size is taken then, which is right, since
    /// only the smallest letters may have more than two lines.
    fn title_lines(cx: &mut VisualTestContext, height: f32) -> (f32, usize) {
        let found = [72.0, 60.0, 48.0, 38.0].into_iter().find_map(|size: f32| {
            let line = cx.update(|window, _| f32::from(window.pixel_snap(px(size * 1.08))));
            let lines = (height / line).round();
            ((lines * line - height).abs() < 0.1).then_some((size, lines as usize))
        });
        found.unwrap_or_else(|| panic!("no size of the title has lines that are {height} px high together"))
    }

    #[gpui_kit::test]
    fn a_long_title_gets_a_second_line_then_smaller_letters_and_is_whole(cx: &mut TestAppContext) {
        start(cx);
        let mut found = Vec::new();
        for width in [1280.0, 320.0] {
            for length in [12, 40, 90, 200] {
                let at = format!("{length} letters at {width} px");
                let title: String = "The Paper Lighthouse ".chars().cycle().take(length).collect();
                let written = title.to_uppercase();
                let skin = Skin::new(look(None), 100);
                let mut cx =
                    open(cx, (width, 2400.0), skin, move |skin| full(&title, true, skin).into_any_element());
                let texts = cx.update(|window, _| texts(window));
                let title = texts.iter().find(|text| text.text() == written).unwrap_or_else(|| panic!("{at}"));
                let title = title.bounds();
                let (size, lines) = title_lines(&mut cx, f32::from(title.size.height));
                assert!(size == 38.0 || lines <= 2, "{at}: {lines} lines of {size} px");
                let panel = cx.debug_bounds("sign-panel").expect("the panel");
                assert!(title.left() >= panel.left() && title.right() <= panel.right(), "{at}: {title:?}, {panel:?}");
                assert!(title.top() >= panel.top() && title.bottom() <= panel.bottom(), "{at}: {title:?}, {panel:?}");
                assert!(panel.right() <= px(width), "{at}: {panel:?}");
                found.push((size, lines));
            }
        }
        // The test window's letters are wider than the sign's own, so there the sizes are smaller than on a screen.
        assert_eq!(found[..3], [(72.0, 1), (60.0, 2), (38.0, 3)]);
        assert_eq!(found[4], (38.0, 2));
        assert!(found[7].1 > 2, "{found:?}");
    }

    #[gpui_kit::test]
    fn the_digits_go_below_the_letters_where_the_window_is_narrow(cx: &mut TestAppContext) {
        start(cx);
        for (width, text_percent, beside) in
            [(1280.0, 100, true), (980.0, 100, true), (979.0, 100, false), (320.0, 100, false), (1280.0, 200, false)]
        {
            let at = format!("{width} px, text at {text_percent}%");
            let skin = Skin::new(look(None), text_percent);
            let mut cx = open(cx, (width, 2400.0), skin, |skin| {
                full("The Paper Lighthouse", true, skin).into_any_element()
            });
            let [letters, digits, bulbs] =
                ["sign-panel", "digits", "bulbs"].map(|part| cx.debug_bounds(part).unwrap_or_else(|| panic!("{part}")));
            if beside {
                assert!(digits.left() > letters.right(), "{at}: {letters:?}, {digits:?}");
                assert_eq!((digits.top(), digits.bottom()), (letters.top(), letters.bottom()), "{at}");
            } else {
                assert!(digits.top() > letters.bottom(), "{at}: {letters:?}, {digits:?}");
                assert_eq!((digits.left(), digits.right()), (letters.left(), letters.right()), "{at}");
            }
            assert!(bulbs.top() > digits.bottom() && digits.right() <= bulbs.right() + px(0.5), "{at}");
            let texts = cx.update(|window, _| texts(window));
            let inside = |text: &TextSnapshot| {
                text.visible() && text.bounds().left() >= px(0.0) && text.bounds().right() <= px(width)
            };
            assert!(texts.iter().all(inside), "{at}: {texts:?}");
        }
    }

    #[gpui_kit::test]
    fn what_a_sign_does_not_have_is_not_drawn(cx: &mut TestAppContext) {
        start(cx);
        let mut cx = open(cx, (1280.0, 600.0), Skin::new(look(None), 100), |skin| {
            let (small, title) = ("Open".to_owned(), "Ready".to_owned());
            let text = SignText { small, title, line: String::new(), lit: true };
            let digits = Digits { large: String::new(), rows: Vec::new(), lit: true };
            sign(&text, &digits, None, None, skin).into_any_element()
        });
        let shown = cx.update(|window, _| texts(window));
        let shown: Vec<_> = shown.iter().map(|text| text.text()).collect();
        assert_eq!(shown, ["OPEN", "READY"]);
        assert!(cx.debug_bounds("digits").is_none());
        assert!(cx.debug_bounds("bulbs").is_none());
    }

    /// The page about a disc has nothing above the disc's name before the engine has told of it.
    #[gpui_kit::test]
    fn there_is_no_room_for_an_empty_line_above_the_title(cx: &mut TestAppContext) {
        start(cx);
        let mut heights = Vec::new();
        for small in ["Open", ""] {
            let mut cx = open(cx, (1280.0, 600.0), Skin::new(look(None), 100), move |skin| {
                let (small, title) = (small.to_owned(), "Ready".to_owned());
                let text = SignText { small, title, line: String::new(), lit: true };
                let digits = Digits { large: String::new(), rows: Vec::new(), lit: true };
                sign(&text, &digits, None, None, skin).into_any_element()
            });
            let texts = cx.update(|window, _| texts(window));
            assert_eq!(texts.len(), if small.is_empty() { 1 } else { 2 }, "{texts:?}");
            heights.push(f32::from(cx.debug_bounds("sign-panel").expect("the panel").size.height));
        }
        assert!(heights[1] < heights[0] - 20.0, "{heights:?}");
    }
}
