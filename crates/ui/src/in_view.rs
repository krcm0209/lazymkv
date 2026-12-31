//! Keeps what has the focus where it is seen. The kit scrolls to a control only after a key that moves the focus. It
//! does not when the text grows, when something above the control comes or goes, or when the page gives the focus to
//! another part by itself.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{App, FocusHandle, ParentElement, Pixels, ScrollHandle, Window, point, px};
use lazymkv_app_model::layout::into_view;

use crate::parts::RING;
use crate::skin::Skin;

/// What is less than this out of view, in pixels, comes from rounding.
const ROUNDING: f32 = 1.0;

/// Scrolls the page to what has the focus. The page calls [`begin`](InView::begin) at each drawing, and then passes
/// every part that can have the focus and that scrolls through [`watched`](InView::watched). A part that draws its own
/// rows later in the same drawing takes a clone along, made after `begin`: all clones remember in one place what had
/// the focus, but each goes on with what `begin` said before it was made.
#[derive(Clone)]
pub struct InView {
    scroll: ScrollHandle,
    last: Rc<RefCell<Option<Last>>>,
    /// Whether the page goes to what has the focus in this drawing.
    follows: bool,
    /// Whether it goes to the beginning of something new in place of that ([`begins_with`](InView::begins_with)).
    begins: Rc<Cell<bool>>,
}

/// What had the focus in the last drawing, how far the page was scrolled then, and whether all of it was seen.
struct Last {
    focus: FocusHandle,
    offset: Pixels,
    seen: bool,
}

impl InView {
    /// For the page that this handle scrolls.
    pub fn new(scroll: &ScrollHandle) -> InView {
        InView { scroll: scroll.clone(), last: Rc::default(), follows: false, begins: Rc::default() }
    }

    /// Begins a drawing. `lead` takes the page to what has the focus, wherever that is. Otherwise the page follows only
    /// what was seen in the last drawing. Whoever scrolled away from it wants to see something else, and a page that
    /// moves while the mouse presses a button on it would lose the click. `given` says that the page itself moved the
    /// focus since then, which counts as the same.
    pub fn begin(&mut self, lead: bool, given: bool, window: &Window, cx: &App) {
        let offset = self.scroll.offset().y;
        let focus = window.focused(cx);
        let mut last = self.last.borrow_mut();
        let followed = |last: &Last| {
            let same = given || focus.as_ref() == Some(&last.focus);
            last.seen && last.offset == offset && same
        };
        self.follows = lead || last.as_ref().is_some_and(followed);
        self.begins.set(false);
        // What is in the bar never scrolls, so nothing below tells that it is not seen.
        *last = focus.map(|focus| Last { focus, offset, seen: true });
    }

    /// The page moved the focus in the middle of a drawing, since what had it is no longer there. The drawing goes on
    /// as it began: it goes to what has the focus now only if it followed what had it.
    pub(crate) fn moved(&self, window: &Window, cx: &App) {
        let offset = self.scroll.offset().y;
        *self.last.borrow_mut() = window.focused(cx).map(|focus| Last { focus, offset, seen: true });
    }

    /// `part`, which has the focus ring and this handle. When it has the focus, the page goes to it or remembers
    /// whether it is seen.
    pub fn watched<T: ParentElement>(&self, part: T, focus: &FocusHandle, skin: &Skin, window: &Window) -> T {
        if !focus.is_focused(window) {
            return part;
        }
        let (scroll, last, begins, follows) =
            (self.scroll.clone(), self.last.clone(), self.begins.clone(), self.follows);
        // The bounds that come are those inside the ring.
        let ring = px(RING / 2.0 * skin.factor());
        part.on_prepaint(move |bounds, window, cx| {
            let ends = |top: Pixels, bottom: Pixels| (f32::from(top), f32::from(bottom));
            let view = scroll.bounds();
            let up = into_view(ends(bounds.top() - ring, bounds.bottom() + ring), ends(view.top(), view.bottom()));
            let seen = up.abs() < ROUNDING;
            let begins = begins.get();
            let follows = follows && !begins;
            if follows && !seen {
                go_up(&scroll, px(up), window, cx);
            }
            if let Some(last) = last.borrow_mut().as_mut() {
                // All places are still those from before the page went to something new. If it did move, the next
                // drawing finds it scrolled away from here, and only looks what is seen then.
                let offset = if begins { last.offset } else { scroll.offset().y };
                *last = Last { focus: last.focus.clone(), offset, seen: seen || follows };
            }
        })
    }

    /// The same for a part that what is new on the page begins with. It stands at the top of what is seen after this
    /// drawing, as far as the page goes, whether it has the focus or not. The page follows nothing else in it.
    pub(crate) fn begins_with<T: ParentElement>(
        &self,
        part: T,
        focus: &FocusHandle,
        skin: &Skin,
        window: &Window,
    ) -> T {
        self.begins.set(true);
        let (scroll, last, has_focus) = (self.scroll.clone(), self.last.clone(), focus.is_focused(window));
        let ring = px(RING / 2.0 * skin.factor());
        part.on_prepaint(move |bounds, window, cx| {
            go_up(&scroll, bounds.top() - ring - scroll.bounds().top(), window, cx);
            if let Some(last) = last.borrow_mut().as_mut().filter(|_| has_focus) {
                *last = Last { focus: last.focus.clone(), offset: scroll.offset().y, seen: true };
            }
        })
    }
}

/// Moves the page up by this much, below zero for down, but not beyond its ends.
fn go_up(scroll: &ScrollHandle, up: Pixels, window: &Window, cx: &mut App) {
    let offset = scroll.offset();
    let to = (offset.y - up).clamp(-scroll.max_offset().y, px(0.0));
    if to != offset.y {
        scroll.set_offset(point(offset.x, to));
        // This drawing has its places already, and asks in vain for another one before it is done.
        window.defer(cx, |window, _| window.refresh());
    }
}
