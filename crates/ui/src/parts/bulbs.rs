//! The row of bulbs under the sign's letters, which is the progress bar.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Div, InteractiveElement as _, ParentElement as _, Role, Stateful, StatefulInteractiveElement as _, Styled as _,
    div,
};
use lazymkv_app_model::status::Bulbs;
use lazymkv_app_model::{layout, words};

use super::small_glow;
use crate::skin::{Skin, color, rem};

/// The bulbs in a window this wide, in pixels at 100%. A screen reader is told of all of them as one progress bar. A
/// lit bulb is filled and one that is not is a ring, so they are not told apart by their colors alone.
pub(super) fn bulbs(bulbs: &Bulbs, width: f32, skin: &Skin) -> Stateful<Div> {
    let look = &skin.look;
    let palette = &look.palette;
    // In a contrast theme they have the color of the text.
    let light = if look.decorated { palette.gold } else { palette.text };
    let count = layout::bulbs(width);
    let lit = bulbs.lit(count);
    let row = (0..count).map(|place| {
        let bulb = div().flex_none().w(rem(20.0)).h(rem(20.0)).rounded_full().border(rem(2.0));
        if place < lit {
            bulb.border_color(color(light))
                .bg(color(light))
                .when(look.decorated, |bulb| bulb.shadow(small_glow(light, 0.7, skin)))
        } else {
            bulb.border_color(color(palette.tube_off))
        }
    });
    div()
        .id("bulbs")
        .debug_selector(|| "bulbs".into())
        .role(Role::ProgressIndicator)
        .aria_label(words::BULBS)
        .aria_value(words::filled(words::DIGITS_PERCENT, &[("percent", &bulbs.percent.to_string())]))
        .aria_numeric_value(f64::from(bulbs.percent))
        .aria_min_numeric_value(0.0)
        .aria_max_numeric_value(100.0)
        .flex()
        .justify_between()
        .children(row)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{IntoElement as _, TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::{Rgb, look};

    use super::*;
    use crate::parts::testing::{heard, open, start};

    /// The left and the right edge of each bulb that has an edge in this color, in pixels at 100%, from the left.
    fn with_edge(cx: &mut VisualTestContext, edge: Rgb, factor: f32) -> Vec<(f32, f32)> {
        let edge = color(edge);
        cx.update(|window, _| {
            let scale = window.scale_factor() * factor;
            let quads = window.painted_quads().into_iter().filter(|quad| quad.border_color == edge);
            let edges = quads.map(|quad| (quad.bounds.left().0 / scale, quad.bounds.right().0 / scale));
            let mut places: Vec<(f32, f32)> = edges.collect();
            // GPUI paints an edge in up to four parts, and each of them says where the whole is.
            places.sort_by(|one, other| one.0.total_cmp(&other.0));
            places.dedup();
            places
        })
    }

    #[gpui_kit::test]
    fn forty_twenty_or_ten_bulbs(cx: &mut TestAppContext) {
        start(cx);
        // Made-up colors, which nothing else in the window has.
        let (lit, unlit) = (Rgb(1, 2, 3), Rgb(4, 5, 6));
        let mut look = look(None);
        (look.palette.gold, look.palette.tube_off) = (lit, unlit);
        // The window's width, the text size, and how many bulbs are lit and are not.
        for (width, text_percent, expected) in [
            (1280.0, 100, (25, 15)),
            (980.0, 100, (25, 15)),
            (979.0, 100, (12, 8)),
            (640.0, 100, (12, 8)),
            (639.0, 100, (6, 4)),
            (320.0, 100, (6, 4)),
            // The room of 320 px.
            (640.0, 200, (6, 4)),
        ] {
            let at = format!("{width} px, text at {text_percent}%");
            let factor = text_percent as f32 / 100.0;
            let mut cx = open(cx, (width, 200.0), Skin::new(look, text_percent), move |skin| {
                bulbs(&Bulbs { percent: 62 }, width / factor, skin).into_any_element()
            });
            let mut places = with_edge(&mut cx, lit, factor);
            let dark = with_edge(&mut cx, unlit, factor);
            assert_eq!((places.len(), dark.len()), expected, "{at}");
            // The lit ones are at the left, none is over another one, and the row is as wide as its room.
            places.extend(dark);
            assert!(places.iter().all(|(left, right)| (right - left - 20.0).abs() <= 1.0), "{at}: {places:?}");
            assert!(places.windows(2).all(|two| two[1].0 >= two[0].1), "{at}: {places:?}");
            assert!(places[0].0 <= 1.0 && places[places.len() - 1].1 >= width / factor - 1.0, "{at}: {places:?}");
        }
    }

    #[gpui_kit::test]
    fn a_screen_reader_is_told_of_one_progress_bar(cx: &mut TestAppContext) {
        start(cx);
        let mut cx = open(cx, (1280.0, 200.0), Skin::new(look(None), 100), |skin| {
            bulbs(&Bulbs { percent: 62 }, 1280.0, skin).into_any_element()
        });
        let heard = heard(&mut cx);
        let bars: Vec<_> = heard.iter().filter(|part| part["role"] == "ProgressIndicator").collect();
        assert_eq!(bars.len(), 1, "{heard:?}");
        assert_eq!((bars[0]["label"].as_str(), bars[0]["value"].as_str()), (Some("Copied"), Some("62%")));
        assert_eq!(bars[0]["numeric_value"], 62.0);
    }
}
