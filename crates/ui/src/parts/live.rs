//! Text that a screen reader says by itself when it changes.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement as _, LayoutId,
    ParentElement as _, Pixels, Role, SharedString, Text, Window, accesskit, div,
};

/// Text that is shown, and that a screen reader says when it changes, after what it is saying. GPUI's own elements
/// cannot be marked so. The id must stay the same from one drawing to the next. Empty text is not said.
pub struct Live {
    id: &'static str,
    text: SharedString,
}

impl Live {
    /// This text, as the live part of the page with this id.
    pub fn new(id: &'static str, text: impl Into<SharedString>) -> Live {
        Live { id, text: text.into() }
    }
}

impl Element for Live {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.into())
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
        // Only this element is in the tree a screen reader is given, not the text inside it as well.
        let shown = Text::new_inaccessible(self.text.clone()).test_text(self.text.clone());
        let mut content = div().child(shown).into_any_element();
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
    use super::*;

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
}
