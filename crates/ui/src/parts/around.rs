//! What the parts of the review page are given by the page.

use gpui_kit::FocusHandle;
use lazymkv_app_model::review::Press;

use crate::in_view::InView;
use crate::skin::Skin;

/// What every part of the review page needs from the page.
pub struct Around<'a> {
    /// That of the page, after it began this drawing: what has the focus stays in view when the text grows.
    pub in_view: &'a InView,
    pub skin: &'a Skin,
    /// The focus handle of a control: by the part that it stands in (a group's `field`, or a name of the part's own)
    /// and what it does. The page keeps them from one drawing to the next.
    pub focus: &'a dyn Fn(&str, &Press) -> FocusHandle,
}
