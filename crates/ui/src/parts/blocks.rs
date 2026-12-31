//! What will happen with the answers so far, at the end of the review page.

use gpui_kit::{
    App, Div, FontWeight, InteractiveElement as _, ParentElement as _, Stateful, Styled as _, Window, div, relative,
};
use lazymkv_app_model::review::{Block, Lacks, Last, Press, Row};
use lazymkv_app_model::words::review as text;

use super::around::{Around, control_row, paragraphs, warned};
use super::button::{ButtonKind, RING};
use super::card::{card_heading, frame, paragraph};
use crate::skin::{color, rem};

/// How wide the names of the rows are, the least room that their texts keep beside them, and the room between the two,
/// in pixels at 100%. Where a window has less, the name stands above the texts.
const NAME: f32 = 156.0;
const TEXTS: f32 = 260.0;
const BETWEEN: f32 = 12.0;

/// How far the box of a button with its focus ring goes up and down over the line of text beside it: it is 56 px high,
/// and the line 26 px.
const OVER: f32 = 15.0;

/// What is said first, a card for each video, what is said last, and what is missing.
pub fn blocks(
    last: &Last,
    around: &Around,
    on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let palette = &around.skin.look.palette;
    let said = |id: &'static str, texts: &[String]| {
        (!texts.is_empty()).then(|| div().text_size(rem(19.0)).children(paragraphs(id, texts)))
    };
    let cards = last.blocks.iter().enumerate().map(|(at, block)| card_of(at, block, around, &on_press));
    div()
        .flex()
        .flex_col()
        .gap(rem(20.0))
        .text_color(color(palette.text))
        .children(said("said", &last.said))
        .children(cards)
        .children(said("foot", &last.foot).map(|foot| foot.text_color(color(palette.dusk))))
        .children(last.missing.as_ref().map(|lacks| missing(lacks, around, &on_press)))
}

/// The card of a video, the one at this place.
fn card_of(
    at: usize,
    block: &Block,
    around: &Around,
    on_press: &(impl Fn(Press, &mut Window, &mut App) + Clone + 'static),
) -> Stateful<Div> {
    let under = (!block.under.is_empty()).then(|| {
        let under = div().min_w_0().text_size(rem(23.0)).line_height(relative(1.25));
        under.text_color(color(around.skin.look.palette.dusk)).child(paragraph("under", &block.under))
    });
    let title = div().flex().flex_wrap().items_start().gap_x(rem(10.0));
    let rows = block.rows.iter().enumerate().map(|(row_at, row)| {
        // Two rows can have the same name and lead to the same question.
        let part = format!("block {at}, row {row_at}");
        row_of(&part, row, around, on_press).id(("row", row_at))
    });
    frame(("block", at), false, around.skin)
        .child(title.child(card_heading(2, &block.title)).children(under))
        // The card has its own room below the last row.
        .child(div().flex().flex_col().mb(rem(-OVER)).children(rows))
}

/// A row, with a line above it: its name, its texts and "Change". In a narrow window they stand below each other.
fn row_of(
    part: &str,
    row: &Row,
    around: &Around,
    on_press: &(impl Fn(Press, &mut Window, &mut App) + Clone + 'static),
) -> Div {
    let texts = div().children(paragraphs("text", &row.text));
    let texts = if row.replaces { warned(texts, around.skin) } else { texts };
    let name = div().w(rem(NAME)).font_weight(FontWeight::BOLD).child(paragraph("name", row.name));
    let says = div()
        .flex()
        .flex_wrap()
        .flex_grow_1()
        .flex_basis(rem(NAME + BETWEEN + TEXTS))
        .min_w_0()
        .items_start()
        .gap_x(rem(BETWEEN))
        .gap_y(rem(2.0))
        .child(name)
        .child(texts.flex_grow_1().flex_basis(rem(TEXTS)).min_w_0());
    let change = row.change.as_ref().map(|step| {
        let press = Press::Open(step.clone());
        let change = around.button(part, "change", ButtonKind::Link, text::BUTTON_CHANGE, press, on_press);
        // Its letters stand on the line of the first text.
        div().flex_none().mx(rem(-RING)).my(rem(-OVER)).child(change.reads(row.change_reads()))
    });
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(rem(BETWEEN))
        .gap_y(rem(OVER))
        .py(rem(OVER))
        .border_t(rem(2.0))
        .border_color(color(around.skin.look.palette.tube_off))
        .child(says)
        .children(change)
}

/// What has to be answered first, and the button that leads there.
fn missing(
    lacks: &Lacks,
    around: &Around,
    on_press: &(impl Fn(Press, &mut Window, &mut App) + Clone + 'static),
) -> Div {
    let leads = if lacks.folders {
        Some((text::BUTTON_TO_FOLDERS, Press::ToFolders))
    } else {
        lacks.at.as_ref().map(|step| (text::BUTTON_TO_QUESTION, Press::Open(step.clone())))
    };
    let button = leads.map(|(label, press)| {
        control_row([around.button("missing", "to-what-is-missing", ButtonKind::Second, label, press, on_press)])
    });
    let said = div().text_size(rem(19.0)).child(paragraph("missing", &lacks.text));
    div().flex().flex_col().gap(rem(14.0)).child(warned(said, around.skin)).children(button)
}
