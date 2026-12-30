//! Text that a screen reader says by itself when it changes.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement as _, LayoutId,
    ParentElement as _, Pixels, Role, SharedString, Styled as _, Text, Window, accesskit, div, px,
};

/// Text that is shown, and that a screen reader says when it changes, after what it is saying. GPUI's own elements
/// cannot be marked so. The id must stay the same from one drawing to the next. Empty text is not said.
pub struct Live {
    id: ElementId,
    text: SharedString,
    unseen: bool,
}

impl Live {
    /// This text, as the live part of the page with this id.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Live {
        Live { id: id.into(), text: text.into(), unseen: false }
    }

    /// This text for a screen reader alone, where the window shows the same in several other places. Nobody sees it,
    /// and nothing else on the page moves for it.
    pub fn unseen(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Live {
        Live { unseen: true, ..Live::new(id, text) }
    }
}

impl Element for Live {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let content = if self.unseen {
            // One pixel and not none: what has no size at all may count as not there.
            div().absolute().w(px(1.0)).h(px(1.0))
        } else {
            // Only this element is in the tree a screen reader is given, not the text inside it as well.
            div().child(Text::new_inaccessible(self.text.clone()).test_text(self.text.clone()))
        };
        let mut content = content.into_any_element();
        (content.request_layout(window, cx), content)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        content: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        content.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        content: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        content.paint(window, cx);
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Status)
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        node.set_live(accesskit::Live::Polite);
        if !self.text.is_empty() {
            // Windows' screen readers read the name when it changes, others the value.
            node.set_label(self.text.to_string());
            node.set_value(self.text.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::test_support::texts;
    use gpui_kit::{InteractiveElement as _, TestAppContext};
    use lazymkv_app_model::colors::look;

    use super::*;
    use crate::parts::testing::{heard, open, start};
    use crate::skin::Skin;

    fn node(live: &Live) -> accesskit::Node {
        let mut node = accesskit::Node::new(live.a11y_role().expect("a role"));
        live.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn a_screen_reader_is_told_of_the_text() {
        let node = node(&Live::new("state", "Copying"));
        assert_eq!((node.role(), node.live()), (Role::Status, Some(accesskit::Live::Polite)));
        assert_eq!((node.label(), node.value()), (Some("Copying"), Some("Copying")));
    }

    #[test]
    fn empty_text_is_not_said() {
        let node = node(&Live::new("state", ""));
        assert_eq!((node.role(), node.live()), (Role::Status, Some(accesskit::Live::Polite)));
        assert_eq!((node.label(), node.value()), (None, None));
    }

    #[gpui_kit::test]
    fn an_unseen_line_takes_no_room(cx: &mut TestAppContext) {
        start(cx);
        let mut cx = open(cx, (400.0, 300.0), Skin::new(look(None), 100), |_| {
            let below = div().debug_selector(|| "below".into()).h(px(20.0));
            let page = div().flex().flex_col().gap(px(10.0));
            page.child(Live::unseen("state", "The Paper Lighthouse, copying")).child(below).into_any_element()
        });
        assert_eq!(cx.debug_bounds("below").expect("what comes after the line").top(), px(0.0));
        assert_eq!(cx.update(|window, _| texts(window)).len(), 0);
        let heard = heard(&mut cx);
        let said: Vec<_> = heard.iter().filter(|part| part["role"] == "Status").collect();
        assert_eq!(said.len(), 1, "{heard:?}");
        assert_eq!(said[0]["label"], "The Paper Lighthouse, copying");
    }
}
