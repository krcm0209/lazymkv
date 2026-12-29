//! What is in the window: the bar at the top with the name and the ways to the pages, the page shown now, and the
//! carpet.

use gpui_kit::base::{Button, ScrollBounce, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, Role, ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Text, Window,
    canvas, div, point, px, relative,
};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::status::{Digits, SignText};
use lazymkv_app_model::window_buttons::size_at;
use lazymkv_app_model::words;

#[cfg(feature = "demo")]
use crate::demo::Trial;
use crate::parts::{ButtonKind, GLOW_REACH, Picture, RING, bar, button, card, carpet, paragraph, sign};
use crate::skin::{Skin, TEXT_FONT, color, rem};

/// Below this width, in pixels at 100%, the cards stand in one column.
const ONE_COLUMN: f32 = 980.0;

/// Below this width, in pixels at 100%, Status and Help are no longer in the bar but in a row of their own below it.
/// When later pages make the bar's row longer, this may grow, but not above 960: a window on one half of a screen that
/// is 1920 wide keeps all of it in the bar (Ruling SH-E44).
const TWO_ROWS: f32 = 640.0;

/// The greatest width of all but the carpet, in pixels at 100%. In a wider window it stands in the middle, since the
/// sign and the cards would otherwise stretch across a large screen (Ruling SH-E36).
const WIDEST: f32 = 1280.0;

/// How high the bar is where it holds everything, and each of the two rows where there are two, in pixels at 100%.
const BAR: f32 = 72.0;
const ROW: f32 = 56.0;

/// The room above the first card or the sign, in pixels at 100%.
const ABOVE: f32 = 8.0;

/// The room between Help and the window's buttons, in pixels at 100%.
const BESIDE_HELP: f32 = 18.0;

/// The name's file at the size it has on the page, in pixels at 100% (assets/README.md): its width and height, and
/// the margin on each side that holds the glow.
const NAME_FILE: (f32, f32) = (168.72, 67.26);
const NAME_MARGIN: f32 = 15.96;

/// What the window shows.
pub struct MainPage {
    page: Page,
    /// Of Status and of Help. The kit's button would make its own for the place where it is, and lose it in the other
    /// layout, where the button is in another part of the window.
    focus: [FocusHandle; 2],
    scroll: ScrollHandle,
    name: Picture,
    carpet: Picture,
    _scroll_keys: Subscription,
    /// What the card of the trial program holds.
    #[cfg(feature = "demo")]
    pub(crate) trial: Trial,
}

impl MainPage {
    /// The page as it is when the window opens. [`crate::register`] ran before.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this_window = window.window_handle();
        // A key that nothing else took, also while nothing has the focus. Below Status and Help there is only text, so
        // with a large text size the keyboard could not reach it otherwise. A later control that takes one of these
        // keys, such as a list, must stop it itself (`cx.stop_propagation()`), or the page scrolls too.
        let scroll_keys = cx.observe_keystrokes(move |page, event, window, cx| {
            let free = event.action.is_none() && !event.keystroke.modifiers.modified();
            if free && window.window_handle() == this_window {
                page.scroll_by_key(&event.keystroke.key, window.rem_size(), cx);
            }
        });
        MainPage {
            page: Page::Status,
            focus: [cx.focus_handle(), cx.focus_handle()],
            scroll: ScrollHandle::new(),
            name: Picture::new(include_bytes!("../assets/name.svg")),
            carpet: Picture::new(include_bytes!("../assets/carpet.svg")),
            _scroll_keys: scroll_keys,
            #[cfg(feature = "demo")]
            trial: Trial::new(cx.weak_entity()),
        }
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// Scrolls as a browser does with these keys.
    fn scroll_by_key(&mut self, key: &str, rem_size: Pixels, cx: &mut Context<Self>) {
        let line = rem_size * 3.0;
        let screen = self.scroll.bounds().size.height - line;
        let (top, last) = (-self.scroll.offset().y, self.scroll.max_offset().y);
        let top = match key {
            "up" => top - line,
            "down" => top + line,
            "pageup" => top - screen,
            "pagedown" => top + screen,
            "home" => px(0.0),
            "end" => last,
            _ => return,
        };
        self.scroll.set_offset(point(px(0.0), -top.clamp(px(0.0), last)));
        cx.notify();
    }

    /// The bar at the top of the window, which stays where it is while the page scrolls: the name and the window's
    /// buttons, and where there is room Status and Help between them. The eye, the keyboard and a screen reader meet
    /// them in this order, but the keyboard leaves the window's buttons out.
    fn bar(&self, width: f32, side: f32, skin: &Skin, window: &Window, cx: &Context<Self>) -> Div {
        let row = in_the_middle()
            .debug_selector(|| "header".into())
            .flex()
            .items_center()
            .gap_x(rem(28.0))
            .h_full()
            .pl(rem(side))
            .child(self.name(skin));
        if width < TWO_ROWS {
            return bar(ROW, row, skin, window).debug_selector(|| "bar".into());
        }
        // The buttons keep the mouse from the bar behind them, or Windows would move the window by them.
        let [status, help] = self.ways(skin, cx).map(|button| button.occlude());
        let row = row.pr(rem(beside_the_buttons(width, side, skin.factor()))).child(at_both_ends(status, help));
        bar(BAR, row, skin, window).debug_selector(|| "bar".into())
    }

    /// The row below the bar where that has no room for Status and Help. It scrolls with the page. Here the two do not
    /// keep the mouse from what is behind them, since that would keep the mouse wheel from the page.
    fn second_row(&self, side: f32, skin: &Skin, cx: &Context<Self>) -> Div {
        let [status, help] = self.ways(skin, cx);
        div()
            .debug_selector(|| "second-row".into())
            .flex()
            .flex_none()
            .items_center()
            .h(rem(ROW))
            .px(rem(side))
            .child(at_both_ends(status, help))
    }

    /// The buttons of the pages: Status, then Help.
    fn ways(&self, skin: &Skin, cx: &Context<Self>) -> [Button; 2] {
        let to_page = |id: &'static str, kind: ButtonKind, page: Page, focus: &FocusHandle| {
            let view = cx.weak_entity();
            let button = button(id, kind, page.title(), skin, move |_, cx| {
                // An error means that the page is gone, and its button with it.
                let _ = view.update(cx, |view, cx| view.show(page, cx));
            });
            button.track_focus(focus)
        };
        let [status, help] = &self.focus;
        let status = to_page("status", ButtonKind::Nav { current: self.page == Page::Status }, Page::Status, status);
        // Help looks the same on its own page, but a screen reader is told of it as of the others.
        let help = to_page("help", ButtonKind::Quiet, Page::Help, help)
            .when(self.page == Page::Help, |help| help.aria_description(words::CURRENT_PAGE));
        [status, help]
    }

    /// The name: its picture, with the letters on the page's left line and the glow around them, or plain letters in a
    /// contrast theme.
    fn name(&self, skin: &Skin) -> Stateful<Div> {
        let name = div().id("name").debug_selector(|| "name".into());
        let name = name.role(Role::Image).aria_label(words::NAME).relative().flex_none();
        if !skin.look.decorated {
            return name
                .text_size(rem(38.0))
                .line_height(relative(1.1))
                .font_weight(FontWeight::BOLD)
                .text_color(color(skin.look.palette.text))
                .child(Text::new_inaccessible(words::NAME.into()).test_text(words::NAME));
        }
        let picture = self.name.clone();
        name.w(rem(NAME_FILE.0 - 2.0 * NAME_MARGIN)).h(rem(NAME_FILE.1 - 2.0 * NAME_MARGIN)).child(
            canvas(|_, _, _| (), move |bounds, (), window, cx| picture.paint(bounds, window, cx))
                .absolute()
                .left(rem(-NAME_MARGIN))
                .top(rem(-NAME_MARGIN))
                .w(rem(NAME_FILE.0))
                .h(rem(NAME_FILE.1)),
        )
    }

    fn main(&self, width: f32, side: f32, skin: &Skin) -> Div {
        let one_column = width < ONE_COLUMN;
        // The page is cut off at the bar, so the sign's glow needs all of its room below that. Where there are two rows
        // the second one belongs to the page, and is room enough.
        let above = if self.page == Page::Status && width >= TWO_ROWS { GLOW_REACH } else { ABOVE };
        let main = in_the_middle()
            .debug_selector(|| "main".into())
            .flex()
            .flex_none()
            .flex_col()
            .gap(rem(24.0))
            .pt(rem(above))
            .px(rem(side))
            .pb(rem(30.0));
        match self.page {
            Page::Status => {
                let today = card("today", 2, words::CARD_HEADING, false, skin);
                let today = today.child(paragraph("paragraph", words::CARD_TEXT));
                #[cfg(not(feature = "demo"))]
                let shown = [today];
                #[cfg(feature = "demo")]
                let shown = [today, self.trial.card(skin)];
                let (small, title) = (words::SIGN_SMALL.into(), words::SIGN_TITLE.into());
                let text = SignText { small, title, line: String::new(), lit: true };
                let digits = Digits { large: String::new(), rows: Vec::new(), lit: true };
                main.child(sign(&text, &digits, None, None, skin)).child(cards(one_column, shown))
            }
            Page::Help => {
                let help = card("help-text", 1, words::PAGE_HELP, false, skin);
                main.child(cards(one_column, [help.child(paragraph("paragraph", words::HELP_TEXT))]))
            }
        }
    }
}

impl Render for MainPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = Skin::now(window, cx);
        // Before anything is laid out: every size on the page is in rems, so it grows with the text.
        window.set_rem_size(px(16.0 * skin.factor()));
        let width = f32::from(window.viewport_size().width) / skin.factor();
        let side = (width * 0.025).clamp(14.0, 32.0);
        let palette = &skin.look.palette;
        let content = div()
            .flex()
            .flex_col()
            .w_full()
            .min_h_full()
            .children((width < TWO_ROWS).then(|| self.second_row(side, &skin, cx)))
            .child(self.main(width, side, &skin))
            .when(skin.look.decorated, |page| page.child(carpet(&self.carpet)));
        let page = div().id("page").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content);
        // The kit's element around it scrolls to the control that gets the focus. It also takes the mouse wheel and
        // scrolls the page with it, in place of GPUI's own way. Despite its name nothing bounces on Windows.
        let page = ScrollBounce::new("scroll", &self.scroll, page);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(palette.black))
            .text_color(color(palette.text))
            .font_family(TEXT_FONT)
            .text_size(rem(18.0))
            .line_height(relative(1.45))
            .child(self.bar(width, side, &skin, window, cx))
            // Below the bar and not under it, so what the page scrolls to is always seen.
            .child(div().debug_selector(|| "page".into()).flex_1().min_h_0().w_full().child(page))
    }
}

/// The room to the right of Help in the bar, in pixels at 100%. The window's buttons are in the window's corner, which
/// in a very wide window is beside the row and not in it.
fn beside_the_buttons(width: f32, side: f32, factor: f32) -> f32 {
    let buttons = 3.0 * size_at(factor).0 / factor;
    let beside = (width - WIDEST).max(0.0) / 2.0;
    (buttons + BESIDE_HELP - beside).max(side)
}

/// The pages from the left, and Help at the right end of the room that there is.
fn at_both_ends(pages: Button, help: Button) -> Div {
    div()
        .flex()
        .flex_auto()
        .items_center()
        .justify_between()
        // The faces of the buttons stand on the page's lines, not the boxes of their focus rings.
        .m(rem(-RING))
        .child(pages)
        .child(help)
}

/// A part of the page's column that is as wide as the window, up to the greatest width.
fn in_the_middle() -> Div {
    div().w_full().max_w(rem(WIDEST)).mx_auto()
}

/// The cards beside each other, or one below the other.
fn cards<const COUNT: usize>(one_column: bool, cards: [Stateful<Div>; COUNT]) -> Div {
    let row = div().flex().gap(rem(22.0));
    if one_column { row.flex_col().children(cards) } else { row.children(cards.map(|card| card.flex_1().min_w_0())) }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, size};
    use lazymkv_app_model::colors::look;

    use super::*;

    /// The page in a small window with Windows' text size at 200%. Nothing in these tests draws it but GPUI itself,
    /// which draws a test's window only once it is marked as changed.
    fn open(cx: &mut TestAppContext) -> (Entity<MainPage>, VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::register).expect("GPUI takes the app's fonts");
        cx.set_global(Skin::new(look(None), 200));
        let mut page = None;
        let window = cx.open_window(size(px(640.0), px(480.0)), |window, cx| {
            let made = cx.new(|cx| MainPage::new(window, cx));
            page = Some(made.clone());
            Root::new(made, window, cx)
        });
        (page.expect("the window has the page"), VisualTestContext::from_window(window.into(), cx))
    }

    #[gpui_kit::test]
    fn another_page_is_drawn_at_once(cx: &mut TestAppContext) {
        let (page, mut cx) = open(cx);
        assert!(cx.debug_bounds("sign").is_some());
        page.update(&mut cx, |page, cx| page.show(Page::Help, cx));
        assert!(cx.debug_bounds("sign").is_none());
    }

    #[gpui_kit::test]
    fn a_scrolled_page_is_drawn_at_once(cx: &mut TestAppContext) {
        let (page, mut cx) = open(cx);
        let before = cx.debug_bounds("sign").expect("the sign");
        page.update(&mut cx, |page, cx| page.scroll_by_key("end", px(32.0), cx));
        let after = cx.debug_bounds("sign").expect("the sign");
        assert!(after.top() < before.top(), "{before:?}, then {after:?}");
    }
}
