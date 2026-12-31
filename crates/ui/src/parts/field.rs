//! A text field with its name above it.

use gpui_kit::base::input::{Input, InputAccessibility, InputBase, InputEditorStyle, InputState};
use gpui_kit::base::{RoleOverride, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Div, Entity, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    KeystrokeEvent, MouseButton, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, Window, div, relative, text, transparent_black,
};
use lazymkv_app_model::colors::Look;

use super::button::RING;
use crate::skin::{Skin, color, rem};

/// The least and the greatest width of a field's box with its focus ring, in pixels at 100%. What stands beside it goes
/// below it where the window has less room than the least one.
const LEAST: f32 = 260.0;
const WIDEST: f32 = 530.0;

/// The text of a field, which the page keeps for as long as it shows the field. `label` is the field's name for a
/// screen reader, and [`field`] shows it. A `hidden` one shows dots, and a screen reader is told that it is a password
/// field and not what is in it.
pub fn new_field(label: &str, hidden: bool, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let role = if hidden { Role::PasswordInput } else { Role::TextInput };
    let accessibility = InputAccessibility::new(Some(role))
        .with_label(Some(SharedString::from(label)))
        .with_value_exposed(!hidden);
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).masked(hidden);
        state.set_accessibility(accessibility);
        state
    })
}

/// A text field: its name, what it is `about`, the box, and below that `lines`, such as a problem with what is in it.
/// What is `beside` the box, such as a button, goes below it where the window is too narrow.
///
/// The kit's field can have a name and no description. So for a screen reader the field is in a group with the same
/// name, whose description is `about`: it can say that when the focus comes in. `lines` are text of their own, below
/// the field. For a problem to be said with the field as well, the page calls `aria_description` with it on what it
/// gets here. That takes the place of `about`.
pub fn field(
    state: &Entity<InputState>,
    label: &str,
    about: Option<&str>,
    lines: Vec<AnyElement>,
    beside: Vec<AnyElement>,
    skin: &Skin,
) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let label = SharedString::from(label);
    let about = about.map(SharedString::from);
    let name = Text::new_inaccessible(label.clone()).test_text(label.clone());
    let shown_about = about.clone().map(|about| {
        let shown = text!(id = "about", about.clone()).test_text(about);
        div().text_size(rem(17.0)).text_color(color(palette.dusk)).child(shown)
    });
    // In a column of its own each of them can become as narrow as the window, whatever it is.
    let beside = beside.into_iter().map(|part| div().flex().flex_col().min_w_0().child(part));
    // The faces stand on the lines of what is around them, not the boxes of their focus rings.
    let row = div().flex().flex_wrap().items_start().gap(rem(4.0)).m(rem(-RING));
    div()
        .id(("field", state.entity_id()))
        .role(Role::Group)
        .aria_label(label)
        .when_some(about, |field, about| field.aria_description(about))
        .flex()
        .flex_col()
        .gap(rem(8.0))
        .text_color(color(palette.text))
        .child(
            div()
                .child(div().text_size(rem(19.0)).font_weight(FontWeight::BOLD).child(name))
                .children(shown_about),
        )
        .child(row.child(TextBox { state: state.clone(), skin: *skin }).children(beside))
        .children(lines)
}

/// Whether a key went to a text field, where it writes or moves the place for the next letter. The kit takes only some
/// of these keys for itself, and lets the page hear of the others. "Input" is its name for a field in the context of a
/// key.
pub(crate) fn typing(event: &KeystrokeEvent) -> bool {
    event.context_stack.iter().any(|context| context.contains("Input"))
}

/// The box that the text stands in.
#[derive(IntoElement)]
struct TextBox {
    state: Entity<InputState>,
    skin: Skin,
}

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let TextBox { state, skin } = self;
        let palette = &skin.look.palette;
        state.update(cx, |state, _| state.set_editor_style(style(&skin.look)));
        // The ring is there after a click too, as in a browser: what is typed goes here.
        let has_focus = state.focus_handle(cx).is_focused(window);
        let ring = if has_focus { color(palette.ring) } else { transparent_black() };
        let edge = color(palette.teal);
        let face = div()
            .id("face")
            .flex()
            .flex_1()
            .items_center()
            .min_w_0()
            .min_h(rem(48.0))
            .px(rem(15.0))
            .rounded(rem(8.0))
            .border(rem(2.0))
            .border_color(color(palette.dusk))
            .bg(color(palette.black))
            .text_size(rem(18.0))
            .line_height(relative(1.45))
            .text_color(color(palette.text))
            .when(skin.mouse_here, |face| face.group_hover("field-box", |style| style.border_color(edge)))
            .child(Input::new(&state));
        // The kit scrolls to the innermost of its own controls around what gets the focus. The line of text is none of
        // them. `InputBase` is one, by its `a11y_disabled`, so the box and its ring come into view. To a screen reader
        // the box is nothing, since that is given the text.
        InputBase::new("box")
            .role(RoleOverride::Presentational)
            .debug_selector(|| "field-box".into())
            .group("field-box")
            .flex()
            .flex_grow_1()
            .flex_basis(rem(LEAST))
            .min_w_0()
            .max_w(rem(WIDEST))
            .p(rem(RING / 2.0))
            .border(rem(RING / 2.0))
            .border_color(ring)
            .rounded(rem(8.0 + RING))
            .cursor_text()
            // The kit's field hears only of a press on its line of text.
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !state.focus_handle(cx).is_focused(window) {
                    state.update(cx, |state, cx| state.focus(window, cx));
                }
                // Or what is around the field would take the focus from it.
                window.prevent_default();
            })
            .child(face)
    }
}

/// The colors of the text's caret and of the rest that the kit draws. The kit takes its own light ones for what is not
/// set here.
fn style(look: &Look) -> InputEditorStyle {
    let palette = &look.palette;
    // The letters that are selected keep their color. In the app's own colors they can be read on this ground. In a
    // contrast theme they could not on its highlight, so there it is only a tint over the window's ground.
    let selection = color(palette.hover).opacity(if look.decorated { 1.0 } else { 0.4 });
    InputEditorStyle {
        foreground: color(palette.text),
        muted_foreground: color(palette.dusk),
        background: color(palette.black),
        border: color(palette.dusk),
        selection,
        caret: color(palette.text),
        ..Default::default()
    }
}
