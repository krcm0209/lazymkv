//! What is in the window: the bar at the top with the name and the ways to the pages, the page shown now, and the
//! carpet.

use std::collections::BTreeMap;
use std::mem;
use std::rc::Rc;

use gpui_kit::base::{Button, ScrollBounce, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Render, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription,
    Text, Window, canvas, div, point, px, relative, size,
};
use lazymkv_app_model::focus::{Place, item, place_after, places};
use lazymkv_app_model::layout;
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::{Did, ReviewPage};
use lazymkv_app_model::status::{Body, Card, Entry, PageButton, Press, Shown, Status};
use lazymkv_app_model::window_buttons::size_at;
use lazymkv_app_model::words;

#[cfg(feature = "demo")]
use crate::demo::Trial;
use crate::in_view::InView;
use crate::parts::{
    ButtonKind, GLOW_REACH, Live, Picture, RING, SCROLLBAR, Scrollbar, banner, bar, button, button_row, can_have_focus,
    card, checks, entry, on_carpet, paragraph, running, sign, steps, ticket, typing, waiting_button,
};
use crate::review::Review;
use crate::skin::{Skin, TEXT_FONT, color, rem};

/// The greatest width of all but the carpet, in pixels at 100%. In a wider window it stands in the middle, since the
/// sign and the cards would otherwise stretch across a large screen (Ruling SH-E36).
const WIDEST: f32 = 1280.0;

/// How high the bar is where it holds everything, and each of the two rows where there are two, in pixels at 100%.
const BAR: f32 = 72.0;
const ROW: f32 = 56.0;

/// The room above the first card or the sign, in pixels at 100%.
const ABOVE: f32 = 8.0;

/// The room between Help and the window's buttons, that between Help and what the bar says of the engine, and that
/// between the names of two pages, in pixels at 100%.
const BESIDE_HELP: f32 = 18.0;
const BEFORE_HELP: f32 = 33.0;
const BETWEEN_PAGES: f32 = 22.0;

/// How round the corners of the sign and of a card are, in pixels at 100%.
pub(crate) const SIGN_CORNER: f32 = 16.0;
const CARD_CORNER: f32 = 12.0;

/// The name's file at the size it has on the page, in pixels at 100% (assets/README.md): its width and height, and
/// the margin on each side that holds the glow.
const NAME_FILE: (f32, f32) = (168.72, 67.26);
const NAME_MARGIN: f32 = 15.96;

/// What the window shows.
pub struct MainPage {
    page: Page,
    /// The status page, and what a screen reader is told by itself of it.
    shown: Shown,
    /// Hears of a press on a button of the status page.
    on_press: Rc<dyn Fn(Press)>,
    /// The page about one disc.
    pub(crate) review: Review,
    /// Hears each time another page is shown.
    on_page: Rc<dyn Fn(Page)>,
    /// Of the pages' buttons, in the order of `Page::ALL`. The kit's button would make its own for the place where it
    /// is, and lose it in the other layout, where the button is in another part of the window.
    focus: [FocusHandle; Page::ALL.len()],
    /// Of all that can have the focus on the status page. They go by what a part is about, so the focus stays with it
    /// wherever it goes.
    places: BTreeMap<Place, FocusHandle>,
    scroll: ScrollHandle,
    in_view: InView,
    /// Whether the next drawing goes to what has the focus, wherever that is.
    lead: bool,
    /// The entry or the ticket that the page has led the user to, for as long as that has the focus.
    led_to: Option<Place>,
    name: Picture,
    name_off: Picture,
    carpet: Picture,
    _scroll_keys: Subscription,
    /// What the card of the trial program holds.
    #[cfg(feature = "demo")]
    pub(crate) trial: Trial,
}

impl MainPage {
    /// The page as it is when the window opens. A press on a button of the status page goes to `on_press`, and what the
    /// user does on the page about a disc goes to `on_review`. The two change only through
    /// [`show_status`](MainPage::show_status) and [`show_review`](MainPage::show_review). `on_page` hears each time
    /// another page is shown, whether the user or the app asked for it. [`crate::register`] ran before.
    pub fn new(
        status: Status,
        on_press: impl Fn(Press) + 'static,
        on_review: impl Fn(Did) + 'static,
        on_page: impl Fn(Page) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let this_window = window.window_handle();
        // A key that nothing else took, also while nothing has the focus. Much of a page is text without a control, so
        // with a large text size the keyboard could not reach it otherwise. A control that takes one of these keys, as
        // the answers of a question do, stops it itself (`cx.stop_propagation()`), or the page would scroll too. What
        // is typed into a text field cannot be told by that, since the kit's field lets some of these keys through. The
        // space bar is none of the page's keys: it presses the button that has the focus.
        let scroll_keys = cx.observe_keystrokes(move |page, event, window, cx| {
            let free = event.action.is_none() && !event.keystroke.modifiers.modified() && !typing(event);
            if free && window.window_handle() == this_window {
                page.scroll_by_key(&event.keystroke.key, window.rem_size(), cx);
            }
        });
        let scroll = ScrollHandle::new();
        MainPage {
            page: Page::Status,
            shown: Shown::new(status),
            on_press: Rc::new(on_press),
            review: Review::new(on_review, &scroll, cx),
            on_page: Rc::new(on_page),
            focus: Page::ALL.map(|_| cx.focus_handle()),
            places: BTreeMap::new(),
            in_view: InView::new(&scroll),
            scroll,
            lead: false,
            led_to: None,
            name: Picture::new(include_bytes!("../assets/name.svg")),
            name_off: Picture::new(include_bytes!("../assets/name-off.svg")),
            carpet: Picture::new(include_bytes!("../assets/carpet.svg")),
            _scroll_keys: scroll_keys,
            #[cfg(feature = "demo")]
            trial: Trial::new(cx.weak_entity()),
        }
    }

    /// The page that is shown now.
    pub fn shown_page(&self) -> Page {
        self.page
    }

    /// Shows `status` on the status page. One that is equal to what is there draws nothing.
    pub fn show_status(&mut self, status: Status, cx: &mut Context<Self>) {
        if self.shown.show(status) {
            cx.notify();
        }
    }

    /// Shows the status page at the entry or the ticket with this key, which gets the focus and the focus ring, also
    /// for whoever uses the mouse. When there is none, the page is shown from its top.
    pub fn lead_to(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = item(self.shown.status(), key) else {
            // From another page the focus goes to the sign. On the status page it stays where it is.
            self.show_page(Page::Status, window, cx);
            return self.show(Page::Status, cx);
        };
        let focus = self.places.entry(place.clone()).or_insert_with(|| cx.focus_handle()).clone();
        focus.focus(window, cx);
        self.led_to = Some(place);
        self.turn_to(Page::Status);
        self.lead = true;
        cx.notify();
    }

    /// Has this stand on the page about a disc, None if no disc is asked about any more. Which page the window shows
    /// does not change by it. One that is equal to what is there draws nothing.
    pub fn show_review(&mut self, page: Option<ReviewPage>, cx: &mut Context<Self>) {
        if self.review.show(page) {
            cx.notify();
        }
    }

    /// Shows this page from its top, for the app. What had the focus may be on the page that goes. Then the sign of the
    /// new one gets it: at once on the status page, and on the page about a disc when that has something to show.
    pub fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        let in_the_bar = self.focus.iter().any(|focus| focus.is_focused(window));
        if page == Page::Status && !in_the_bar {
            let sign = self.places.entry(Place::Sign).or_insert_with(|| cx.focus_handle()).clone();
            sign.focus(window, cx);
        }
        self.show(page, cx);
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.turn_to(page);
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// The window shows this page from now on.
    fn turn_to(&mut self, page: Page) {
        if mem::replace(&mut self.page, page) == page {
            return;
        }
        if page == Page::Review {
            self.review.opens();
        } else {
            self.review.closes();
        }
        (self.on_page)(page);
    }

    /// The page is drawn: takes the news since the last drawing, and gives every part of the status page that can have
    /// the focus its handle. When the part that had the focus is gone, another one gets it, and this is true.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let had = self.places.iter().find(|(_, focus)| focus.is_focused(window)).map(|(place, _)| place.clone());
        let mut before = mem::take(&mut self.places);
        for place in places(self.shown.status()) {
            let focus = before.remove(&place).unwrap_or_else(|| cx.focus_handle());
            self.places.insert(place, focus);
        }
        let has_focus = |place: &Place| self.places.get(place).is_some_and(|focus| focus.is_focused(window));
        self.led_to = self.led_to.take().filter(has_focus);
        let (Some(replaced), Some(had)) = (self.shown.draw(), had) else {
            return false;
        };
        let has = place_after(&had, &replaced, self.shown.status());
        if has != had {
            self.places[&has].focus(window, cx);
        }
        has != had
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
    /// buttons, and where there is room the pages' buttons and whether lazymkv runs between them. The eye, the keyboard
    /// and a screen reader meet them in this order, but the keyboard leaves the window's buttons out.
    fn bar(&self, width: f32, side: f32, skin: &Skin, window: &Window, cx: &Context<Self>) -> Div {
        let row = in_the_middle()
            .debug_selector(|| "header".into())
            .flex()
            .items_center()
            .gap_x(rem(28.0))
            .h_full()
            .pl(rem(side))
            .child(self.name(skin));
        let high = bar_height(width);
        if !layout::pages_in_bar(width) {
            return bar(high, row, skin, window).debug_selector(|| "bar".into());
        }
        // The buttons keep the mouse from the bar behind them, or Windows would move the window by them.
        let ways = self.ways(skin, cx).into_iter().map(|button| button.occlude()).collect();
        let runs = layout::running_in_bar(width).then(|| running(self.shown.status().running, skin));
        let row = row.pr(rem(beside_the_buttons(width, side, skin.factor()))).child(at_both_ends(ways, runs));
        bar(high, row, skin, window).debug_selector(|| "bar".into())
    }

    /// The row below the bar where that has no room for the pages' buttons. It scrolls with the page. Here the buttons
    /// do not keep the mouse from what is behind them, since that would keep the mouse wheel from the page.
    fn second_row(&self, side: f32, skin: &Skin, window: &Window, cx: &Context<Self>) -> Div {
        let ways = self.ways(skin, cx).into_iter().zip(&self.focus);
        let ways = ways.map(|(button, focus)| self.in_view.watched(button, focus, skin, window)).collect();
        div()
            .debug_selector(|| "second-row".into())
            .flex()
            .flex_none()
            .items_center()
            .h(rem(ROW))
            .pl(rem(side))
            .pr(rem(beside_the_scrollbar(side)))
            .child(at_both_ends(ways, None))
    }

    /// The buttons of the pages, in the order of `Page::ALL`.
    fn ways(&self, skin: &Skin, cx: &Context<Self>) -> Vec<Button> {
        // The line below the name of the page that is shown is a tube like those of the sign, and goes out with it.
        let mut tubes = *skin;
        if self.lights_out(skin) {
            tubes.look.palette.pink = skin.look.palette.tube_off;
        }
        let ways = Page::ALL.into_iter().zip(&self.focus).map(|(page, focus)| {
            let current = self.page.in_bar() == page;
            let kind = if page == Page::Help { ButtonKind::Quiet } else { ButtonKind::Nav { current } };
            let view = cx.weak_entity();
            let button = button(page.title(), kind, page.title(), &tubes, move |_, cx| {
                // An error means that the page is gone, and its button with it.
                let _ = view.update(cx, |view, cx| view.show(page, cx));
            });
            // Help looks the same on its own page, but a screen reader is told of it as of the others.
            let help = current && page == Page::Help;
            button.track_focus(focus).when(help, |help| help.aria_description(words::CURRENT_PAGE))
        });
        ways.collect()
    }

    /// Whether the name, the line below a page's name and the carpet are dark, as the sign is while lazymkv does not
    /// run. In a contrast theme they have no light that could go out.
    fn lights_out(&self, skin: &Skin) -> bool {
        skin.look.decorated && !self.shown.status().sign.lit
    }

    /// The name: its picture, with the letters on the page's left line and the glow around them, or plain letters in a
    /// contrast theme. While the lights are out the letters are grey and nothing glows.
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
        let picture = if self.lights_out(skin) { self.name_off.clone() } else { self.name.clone() };
        name.w(rem(NAME_FILE.0 - 2.0 * NAME_MARGIN)).h(rem(NAME_FILE.1 - 2.0 * NAME_MARGIN)).child(
            canvas(|_, _, _| (), move |bounds, (), window, cx| picture.paint(bounds, window, cx))
                .absolute()
                .left(rem(-NAME_MARGIN))
                .top(rem(-NAME_MARGIN))
                .w(rem(NAME_FILE.0))
                .h(rem(NAME_FILE.1)),
        )
    }

    /// What stands between the bar and the carpet. `review` is what the page about a disc shows.
    fn main(&self, review: Option<Stateful<Div>>, width: f32, side: f32, skin: &Skin, window: &Window) -> Div {
        let beside = layout::cards_beside(width);
        let sign_is_first = match self.page {
            Page::Status => true,
            Page::Review => layout::list_beside(width),
            Page::Help => false,
        };
        // The page is cut off at the bar, so the sign's glow needs all of its room below that. Where there are two rows
        // the second one belongs to the page, and is room enough.
        let above = if sign_is_first && layout::pages_in_bar(width) { GLOW_REACH } else { ABOVE };
        let main = in_the_middle()
            .debug_selector(|| "main".into())
            .flex()
            .flex_none()
            .flex_col()
            .gap(rem(24.0))
            .pt(rem(above))
            .pl(rem(side))
            .pr(rem(beside_the_scrollbar(side)))
            .pb(rem(30.0));
        match self.page {
            Page::Status => {
                let shown = self.shown.status().cards.iter().map(|card| self.card(card, skin, window));
                let shown = shown.collect::<Vec<_>>();
                let main = main.child(self.sign(skin, window)).children(self.banner(skin, window));
                let main = main.children((!shown.is_empty()).then(|| cards(beside, shown)));
                #[cfg(feature = "demo")]
                let main = main.child(self.trial.card(skin));
                main
            }
            Page::Review => {
                let main = main.children(review);
                #[cfg(feature = "demo")]
                let main = main.children(self.trial.asks.then(|| self.trial.card(skin)));
                main
            }
            Page::Help => {
                let help = card("help-text", 1, words::PAGE_HELP, false, skin);
                main.child(cards(beside, vec![help.child(paragraph("paragraph", words::HELP_TEXT))]))
            }
        }
    }

    /// The sign. It has the focus when what had it is gone with all the cards that there were.
    fn sign(&self, skin: &Skin, window: &Window) -> Stateful<Div> {
        let Status { sign: text, digits, bulbs, note, .. } = self.shown.status();
        let group = div().id("the-sign").role(Role::Group).aria_label(SharedString::from(&text.title));
        self.with_focus(&Place::Sign, group, SIGN_CORNER, skin, window).child(sign(
            text,
            digits,
            bulbs.as_ref(),
            note.as_deref(),
            skin,
        ))
    }

    /// What happened to the disc whose page was open, and the way to the next one (RP-R17). It has the focus when its
    /// button had it and is gone. That it came is said by [`Shown`], once and together with the other news.
    fn banner(&self, skin: &Skin, window: &Window) -> Option<Stateful<Div>> {
        let shown = self.shown.status().banner.as_ref()?;
        let next = shown.next.as_ref().map(|next| {
            // The same disc stands in the card of what waits, and there its button is the main one.
            let drawn = self.asks_for(next.press(), ButtonKind::Second, next.label().into(), next.waits, skin);
            self.in_its_place(&Place::Banner, next.press(), drawn, skin, window)
        });
        Some(self.with_focus(&Place::Banner, banner(&shown.text, next, skin), CARD_CORNER, skin, window))
    }

    /// A card of the status page. It has the focus when what had it in the card is gone.
    fn card(&self, shown: &Card, skin: &Skin, window: &Window) -> Stateful<Div> {
        let place = Place::Card(shown.id);
        // What is only by the way is smaller and less bright.
        let aside = |id: (&'static str, usize), text: &String| {
            div().text_size(rem(17.0)).text_color(color(skin.look.palette.dusk)).child(paragraph(id, text))
        };
        // It is as high as the highest card beside it.
        let card = card("card", 2, &shown.heading, shown.calls, skin).flex_grow_1();
        let card = match &shown.body {
            Body::Text { paragraphs, .. } => {
                card.children(paragraphs.iter().enumerate().map(|(at, text)| paragraph(("paragraph", at), text)))
            }
            Body::Steps { rows, also, .. } => {
                let also = also.iter().enumerate().map(|(at, text)| aside(("also", at), text));
                card.child(steps(rows, skin)).children(also)
            }
            Body::Checks { rows, .. } => card.child(checks(rows, skin)),
            Body::Entries { entries, below } => {
                let entries = entries.iter().map(|entry| self.entry(shown.id, entry, skin, window));
                let entries = div().flex().flex_col().gap(rem(22.0)).children(entries);
                card.child(entries).children(below.iter().map(|text| aside(("below", 0), text)))
            }
            Body::Tickets(tickets) => card.children(tickets.iter().map(|shown_ticket| {
                let place = Place::Item(shown.id, shown_ticket.key.clone());
                let (focus, led) = (&self.places[&place], self.led_to.as_ref() == Some(&place));
                self.in_view.watched(ticket(shown_ticket, focus, led, skin), focus, skin, window)
            })),
        };
        let asks = shown.body.button().map(|asks| button_row(vec![self.button(&place, None, asks, skin, window)]));
        let id = shown.id;
        let group = div().id(id).debug_selector(move || id.into()).role(Role::Group);
        let group = group.aria_label(SharedString::from(&shown.heading));
        self.with_focus(&place, group, CARD_CORNER, skin, window).flex().flex_col().child(card.children(asks))
    }

    /// An entry of the card with this id, and its buttons.
    fn entry(&self, card: &'static str, shown: &Entry, skin: &Skin, window: &Window) -> Stateful<Div> {
        let place = Place::Item(card, shown.key.clone());
        let title = Some(shown.title.as_str());
        let buttons = shown.buttons.iter().map(|asks| self.button(&place, title, asks, skin, window)).collect();
        let (focus, led) = (&self.places[&place], self.led_to.as_ref() == Some(&place));
        self.in_view.watched(entry(shown, buttons, focus, led, skin), focus, skin, window)
    }

    /// A button of the status page. `around` is the card or the entry it is in, and `title` that of the entry.
    fn button(
        &self,
        around: &Place,
        title: Option<&str>,
        asks: &PageButton,
        skin: &Skin,
        window: &Window,
    ) -> Button {
        let kind = if asks.main { ButtonKind::Main } else { ButtonKind::Second };
        let drawn = self.asks_for(asks.press.clone(), kind, asks.label.into(), asks.waits, skin);
        let drawn = drawn.when_some(title, |button, title| {
            button.accessibility_label(words::filled(words::BUTTON_NAME, &[("button", asks.label), ("title", title)]))
        });
        self.in_its_place(around, asks.press.clone(), drawn, skin, window)
    }

    /// A button that tells the app of `press`, and takes none while an earlier one `waits` for its answer.
    fn asks_for(&self, press: Press, kind: ButtonKind, label: SharedString, waits: bool, skin: &Skin) -> Button {
        if waits {
            return waiting_button(id_of(&press), kind, label, skin);
        }
        let on_press = self.on_press.clone();
        button(id_of(&press), kind, label, skin, move |_, _| on_press(press.clone()))
    }

    /// The button for `press` in the part `around`, with the focus that belongs to it.
    fn in_its_place(&self, around: &Place, press: Press, drawn: Button, skin: &Skin, window: &Window) -> Button {
        let focus = &self.places[&Place::Button(Box::new(around.clone()), press)];
        self.in_view.watched(drawn.track_focus(focus), focus, skin, window)
    }

    /// The sign or a card as a part that the page can give the focus, with the focus ring around its corners.
    fn with_focus(
        &self,
        place: &Place,
        part: Stateful<Div>,
        corner: f32,
        skin: &Skin,
        window: &Window,
    ) -> Stateful<Div> {
        let focus = &self.places[place];
        self.in_view.watched(can_have_focus(part, focus, false, corner, skin), focus, skin, window)
    }
}

impl Render for MainPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let given = self.settle(window, cx);
        let led = self.review.settle(window, cx);
        self.in_view.begin(mem::take(&mut self.lead) || led, given, window, cx);
        let skin = Skin::now(window, cx);
        // Before anything is laid out: every size on the page is in rems, so it grows with the text.
        window.set_rem_size(px(16.0 * skin.factor()));
        let window_size = window.viewport_size();
        let width = f32::from(window_size.width) / skin.factor();
        let side = (width * 0.025).clamp(14.0, 32.0);
        let palette = &skin.look.palette;
        let two_rows = !layout::pages_in_bar(width);
        let asks = self.page == Page::Review;
        let review = asks.then(|| self.review.drawn(width, &self.in_view, &skin, window, cx)).flatten();
        let content = div()
            .flex()
            .flex_col()
            .w_full()
            .children(two_rows.then(|| self.second_row(side, &skin, window, cx)))
            .child(self.main(review, width, side, &skin, window));
        // The page has all of the window but the bar.
        let view = size(window_size.width, window_size.height - skin.whole(bar_height(width)));
        let carpet = skin.look.decorated.then_some(&self.carpet);
        let content = on_carpet(content, view, carpet, !self.lights_out(&skin));
        let page = div().id("page").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content);
        // The kit's element around it scrolls to the control that gets the focus. It also takes the mouse wheel and
        // scrolls the page with it, in place of GPUI's own way. Despite its name nothing bounces on Windows.
        let page = ScrollBounce::new("scroll", &self.scroll, page);
        // Below the bar and not under it, so what the page scrolls to is always seen.
        let page = div().debug_selector(|| "page".into()).relative().flex_1().min_h_0().w_full().child(page);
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
            .child(page.child(Scrollbar::new(&self.scroll, &skin)))
            // These are in no part that scrolls, since a screen reader may skip what is scrolled out of view.
            .children(self.review.said().map(|said| Live::unseen("said-of-the-disc", said)))
            // On every page.
            .child(Live::unseen("said", self.shown.said().to_owned()))
    }
}

/// The id of the button for `press`. By what it asks and not by its place among the others: were another button to come
/// into its place while the mouse holds it down, that one would take the press for its own.
fn id_of(press: &Press) -> SharedString {
    SharedString::from(format!("{press:?}"))
}

/// How high the bar is in a window this wide, both in pixels at 100%.
fn bar_height(width: f32) -> f32 {
    if layout::pages_in_bar(width) { BAR } else { ROW }
}

/// The room to the right of Help in the bar, in pixels at 100%. The window's buttons are in the window's corner, which
/// in a very wide window is beside the row and not in it.
fn beside_the_buttons(width: f32, side: f32, factor: f32) -> f32 {
    let buttons = 3.0 * size_at(factor).0 / factor;
    let beside = (width - WIDEST).max(0.0) / 2.0;
    (buttons + BESIDE_HELP - beside).max(side)
}

/// The room to the right of what scrolls, in pixels at 100%: the scrollbar's place, also while it is not there, so that
/// nothing moves when it comes.
fn beside_the_scrollbar(side: f32) -> f32 {
    side.max(SCROLLBAR)
}

/// The pages from the left, and the last one, Help, at the right end of the room that there is. Before that stands
/// what the bar says of the engine.
fn at_both_ends(mut pages: Vec<Button>, runs: Option<Stateful<Div>>) -> Div {
    let help = pages.pop();
    let from_the_left = div().flex().items_center().gap(rem(BETWEEN_PAGES - 2.0 * RING)).children(pages);
    let at_the_right = div().flex().items_center().gap(rem(BEFORE_HELP - RING)).children(runs).children(help);
    div()
        .flex()
        .flex_auto()
        .items_center()
        .justify_between()
        // The faces of the buttons stand on the page's lines, not the boxes of their focus rings.
        .m(rem(-RING))
        .child(from_the_left)
        .child(at_the_right)
}

/// A part of the page's column that is as wide as the window, up to the greatest width.
fn in_the_middle() -> Div {
    div().w_full().max_w(rem(WIDEST)).mx_auto()
}

/// The cards beside each other and equally wide, or one below the other.
fn cards(beside: bool, cards: Vec<Stateful<Div>>) -> Div {
    let row = div().flex().gap(rem(22.0));
    if beside {
        row.children(cards.into_iter().map(|card| card.flex_1().min_w_0()))
    } else {
        row.flex_col().children(cards)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::look;
    use lazymkv_app_model::samples::samples;

    use super::*;

    /// The page in a small window with Windows' text size at 200%. Nothing in these tests draws it but GPUI itself,
    /// which draws a test's window only once it is marked as changed.
    fn open(cx: &mut TestAppContext) -> (Entity<MainPage>, VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::register).expect("GPUI takes the app's fonts");
        cx.set_global(Skin::new(look(None), 200));
        let mut page = None;
        let window = cx.open_window(size(px(640.0), px(480.0)), |window, cx| {
            let (_, status) = samples().remove(0);
            let made = cx.new(|cx| MainPage::new(status, |_| (), |_| (), |_| (), window, cx));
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
