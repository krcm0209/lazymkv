//! The page about one disc: its questions, the end where they are looked over, and the second question before something
//! is deleted or replaced. `lazymkv-app-model` says what stands on it and where the focus goes. This puts the parts
//! together, and keeps what has to outlive a drawing: the focus of each control, and the text fields.
//!
//! What is kept here holds titles, paths and typed text. None of it goes into a log.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::rc::Rc;

use gpui_kit::base::TestTextExt as _;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Point, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Text, Window, div,
};
use lazymkv_app_model::layout;
use lazymkv_app_model::review::{
    Asked, Body, Did, FieldText, Goes, Group, Lead, Notice, Press, QuestionId, ReviewButton, ReviewPage, SEARCH,
    Search, Step, Sure,
};
use lazymkv_app_model::status::Digits;
use lazymkv_app_model::words::{self, review as text};

use crate::in_view::InView;
use crate::page::{MainPage, SIGN_CORNER};
use crate::parts::{
    Around, ButtonKind, Control, ListedStep, blocks, can_have_focus, card_heading, control_row, field,
    folded_while_said, group, group_while_said, new_field, paragraphs, problem, sign, step_list, waiting_button, warned,
};
use crate::skin::{Skin, color, rem};

/// How wide the list of the questions is where it stands at the left, and the room between it and the open question, in
/// pixels at 100%.
const LIST: f32 = 238.0;
const BESIDE_LIST: f32 = 32.0;

/// The room between two parts of the page, between two groups of a question, and between the buttons of the
/// two ends, in pixels at 100%.
const BETWEEN_PARTS: f32 = 24.0;
const BETWEEN_GROUPS: f32 = 20.0;
const BETWEEN_BUTTONS: f32 = 16.0;

/// The room that the answer keeps beside "Your answer:" before it goes below it, in pixels at 100%.
const ANSWER: f32 = 260.0;

/// The parts of the page that a control stands in, for its focus. A group's controls go by its field.
const LIST_PART: &str = "list";
const NOTICE_PART: &str = "notice";
const BUTTONS_PART: &str = "buttons";

/// The page about one disc, as the window has it.
pub(crate) struct Review {
    /// Hears of what the user does here.
    on_review: Rc<dyn Fn(Did)>,
    /// What stands on the page. None as long as no disc is asked about.
    page: Option<Rc<ReviewPage>>,
    /// Whether the window shows this page, and not another one.
    is_open: bool,
    /// The number of the page that was drawn last, which what is typed belongs to.
    number: u64,
    lead: Lead,
    /// Where the next drawing takes the focus.
    goes: Option<Goes>,
    /// Somebody pressed something, and what it led to may not be here yet.
    pressed: bool,
    /// What is new begins with the sign, and the next drawing shows it from there.
    from_the_sign: bool,
    /// Whether the key that was pressed last in the search is held down. Windows sends it again and again then, and the
    /// field tells of Enter each time.
    is_held: Rc<Cell<bool>>,
    places: Places,
    /// Of the sign, which says what is asked now.
    sign: FocusHandle,
    /// Counts the questions that were opened. The sign goes by it, so a screen reader reads it for each of them, also
    /// when the focus was there already.
    opened: usize,
    /// The text fields of each disc. They stay for as long as the window is there, whatever it shows.
    fields: BTreeMap<FieldKey, Field>,
    /// Those that were on the page in the last drawing.
    open_fields: BTreeSet<FieldKey>,
    said: Said,
    /// The page's own, which scrolls to its top with each new question.
    scroll: ScrollHandle,
}

/// A text field by its disc's job and its name in the conversation.
type FieldKey = (String, String);

/// A text field, and what of its text came from where.
struct Field {
    state: Entity<InputState>,
    text: FieldText,
    _heard: Subscription,
}

/// What a screen reader says by itself of this page.
#[derive(Default)]
struct Said {
    text: String,
    /// What it was in the last drawing. The same again would not be said.
    before: String,
    /// The field of the group whose problem it is, or the search, and what got the focus for that. For this long the
    /// group itself does not have the problem as its description, or it would be said twice.
    of: Option<(String, FocusHandle)>,
}

impl Said {
    fn is_over(&mut self) {
        self.text.clear();
        self.of = None;
    }

    fn field(&self) -> Option<&str> {
        self.of.as_ref().map(|(field, _)| field.as_str())
    }
}

/// What has the focus when a control of the page has it: by the part that the control stands in, and what it does. They
/// go on from one drawing to the next, so the focus stays with a control wherever that goes.
#[derive(Default)]
struct Places {
    now: RefCell<BTreeMap<String, FocusHandle>>,
    /// Those of the last drawing that this one did not ask for yet.
    before: RefCell<BTreeMap<String, FocusHandle>>,
}

impl Places {
    /// A drawing begins.
    fn begin(&mut self) {
        self.before = mem::take(&mut self.now);
    }

    fn of(&self, part: &str, press: &Press, cx: &App) -> FocusHandle {
        let mut now = self.now.borrow_mut();
        let before = |place: &String| self.before.borrow_mut().remove(place);
        let place = format!("{part}, {press:?}");
        let focus = now.get(&place).cloned().or_else(|| before(&place)).unwrap_or_else(|| cx.focus_handle());
        now.insert(place, focus.clone());
        focus
    }

    /// Whether the focus is at a control that this drawing did not ask for: it is gone.
    fn is_gone(&self, window: &Window) -> bool {
        self.before.borrow().values().any(|focus| focus.is_focused(window))
    }
}

impl Review {
    /// Without a disc. `scroll` is the handle of the page that this stands on.
    pub(crate) fn new(on_review: impl Fn(Did) + 'static, scroll: &ScrollHandle, cx: &App) -> Review {
        Review {
            on_review: Rc::new(on_review),
            page: None,
            is_open: false,
            number: 0,
            lead: Lead::default(),
            goes: None,
            pressed: false,
            from_the_sign: false,
            is_held: Rc::default(),
            places: Places::default(),
            sign: cx.focus_handle(),
            opened: 0,
            fields: BTreeMap::new(),
            open_fields: BTreeSet::new(),
            said: Said::default(),
            scroll: scroll.clone(),
        }
    }

    /// Has this stand on the page from now on. Whether the window has to be drawn for it.
    pub(crate) fn show(&mut self, page: Option<ReviewPage>) -> bool {
        let before = mem::replace(&mut self.page, page.map(Rc::new));
        if !self.is_open {
            return false;
        }
        if let Some(page) = &self.page {
            // Now, and not when it is drawn: another page can come before that.
            for (name, _, text) in texts_of(page) {
                let key = (page.job.clone(), name.to_owned());
                if let Some(field) = self.fields.get_mut(&key).filter(|_| self.open_fields.contains(&key)) {
                    field.text.comes(text);
                }
            }
        }
        self.comes_after(before)
    }

    /// The window shows this page from now on.
    pub(crate) fn opens(&mut self) {
        self.is_open = true;
        self.comes_after(None);
    }

    /// The window shows another page from now on.
    pub(crate) fn closes(&mut self) {
        self.is_open = false;
        self.lead = Lead::default();
        self.pressed = false;
        self.from_the_sign = false;
        self.goes = None;
        self.open_fields.clear();
        self.said = Said::default();
    }

    /// Takes in what is new since `before`, which is None where nothing was seen of this page. Whether anything is.
    fn comes_after(&mut self, before: Option<Rc<ReviewPage>>) -> bool {
        let Some(now) = self.page.clone() else {
            self.open_fields.clear();
            self.said.is_over();
            return before.is_some();
        };
        let is_new = before.as_ref().is_none_or(|before| !before.is_same_place(&now));
        let goes = self.lead.to(before.as_deref(), &now);
        if is_new {
            self.opened += 1;
            self.said.is_over();
            self.scroll.set_offset(Point::default());
        }
        // Of another disc nothing was said yet.
        let known = before.as_deref().filter(|before| before.job == now.job);
        let notice = new_text(known, &now, |page| page.notice.as_ref().map(|notice| &notice.text));
        if now.notice.is_none() && known.is_some_and(|before| before.notice.is_some()) {
            self.said.is_over();
        }
        if let Some(news) = notice.or_else(|| news_of_an_answer(known?, &now)) {
            self.said.is_over();
            self.said.text.clone_from(news);
        }
        // The notice stands below the sign, and the button that led to it at the page's end. What comes without a press
        // moves nothing.
        if notice.is_some() && self.pressed {
            self.scroll.set_offset(Point::default());
            self.from_the_sign = true;
        }
        self.pressed &= now.buttons.iter().any(|button| button.waits);
        let draws = goes.is_some() || before.as_ref() != Some(&now);
        // Two pages can come between two drawings.
        self.goes = goes.or(self.goes.take());
        draws
    }

    /// The user pressed this on the page with this number.
    fn press(&mut self, page: u64, press: Press, cx: &mut Context<MainPage>) {
        self.lead.pressed(&press);
        self.pressed = true;
        self.hush(cx);
        (self.on_review)(Did::Pressed { page, press });
    }

    /// Something happened in a text field.
    fn heard(
        &mut self,
        key: &FieldKey,
        state: &Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<MainPage>,
    ) {
        if !self.open_fields.contains(key) {
            return;
        }
        match event {
            InputEvent::Change => {
                let typed = state.read(cx).value().to_string();
                if let Some(field) = self.fields.get_mut(key) {
                    field.text.typed(&typed);
                }
                self.lead.typed();
                self.hush(cx);
                (self.on_review)(Did::Typed { page: self.number, field: key.1.clone(), text: typed });
            }
            // In the name of a version it does nothing: Next is a button.
            InputEvent::PressEnter { .. } if key.1 == SEARCH && !self.is_held.get() => {
                self.press(self.number, Press::Search, cx);
            }
            _ => {}
        }
    }

    /// The user goes on, so what a screen reader was told is over. The same can then be said again.
    fn hush(&mut self, cx: &mut Context<MainPage>) {
        if !self.said.text.is_empty() || self.said.of.is_some() {
            self.said.is_over();
            cx.notify();
        }
    }

    /// The window is drawn: takes the texts and the focus from what is new. True if a part got the focus by itself. The
    /// page then goes to it, wherever it is.
    pub(crate) fn settle(&mut self, window: &mut Window, cx: &mut Context<MainPage>) -> bool {
        let Some(page) = self.page.clone().filter(|_| self.is_open) else {
            return false;
        };
        self.number = page.number;
        self.fill_fields(&page, window, cx);
        let goes = self.goes.take();
        if let Some(goes) = &goes {
            self.from_the_sign = *goes == Goes::ToTheSign;
        }
        let focus = goes.as_ref().and_then(|goes| self.focus_of(goes, &page, cx));
        if let Some(focus) = &focus {
            focus.focus(window, cx);
        }
        match (goes, &focus) {
            (Some(Goes::ToTheField(field)), Some(focus)) => {
                if let Some(problem) = problem_of(&page, &field) {
                    // The same once more, with nothing between, would not be heard. The group says it then.
                    let is_heard = self.said.before != *problem;
                    self.said.text = if is_heard { problem.clone() } else { String::new() };
                    self.said.of = is_heard.then(|| (field, focus.clone()));
                }
            }
            _ => {
                if self.said.of.as_ref().is_some_and(|(_, focus)| !focus.is_focused(window)) {
                    self.said.is_over();
                }
            }
        }
        self.said.before.clone_from(&self.said.text);
        focus.is_some()
    }

    /// Makes the text fields that are new on `page`, and puts the app's texts into them. What somebody types is never
    /// touched.
    fn fill_fields(&mut self, page: &ReviewPage, window: &mut Window, cx: &mut Context<MainPage>) {
        let mut open = BTreeSet::new();
        for (name, label, text) in texts_of(page) {
            let key = (page.job.clone(), name.to_owned());
            let field = self.fields.entry(key.clone()).or_insert_with(|| {
                let state = new_field(label, false, window, cx);
                let key = key.clone();
                let _heard = cx.subscribe(&state, move |main, state, event: &InputEvent, cx| {
                    main.review.heard(&key, &state, event, cx);
                });
                Field { state, text: FieldText::default(), _heard }
            });
            if !self.open_fields.contains(&key) {
                field.text.opens(text);
            }
            if field.text.takes() && field.state.read(cx).value() != text {
                field.state.update(cx, |state, cx| state.set_value(text, window, cx));
            }
            open.insert(key);
        }
        self.open_fields = open;
    }

    /// The text of a group's field or of the search, if it is on the page.
    fn state(&self, page: &ReviewPage, field: &str) -> Option<&Entity<InputState>> {
        let key = (page.job.clone(), field.to_owned());
        self.fields.get(&key).filter(|_| self.open_fields.contains(&key)).map(|field| &field.state)
    }

    /// What gets the focus. None if there is nothing to have it, so that it stays.
    fn focus_of(&self, goes: &Goes, page: &ReviewPage, cx: &App) -> Option<FocusHandle> {
        match goes {
            Goes::ToTheSign => Some(self.sign.clone()),
            Goes::ToTheSafeButton => Some(self.places.of(BUTTONS_PART, &Press::Sure(false), cx)),
            Goes::ToTheField(field) => self.state(page, field).map(|state| state.focus_handle(cx)).or_else(|| {
                let answers = &groups_of(page).find(|group| group.field == *field)?.answers;
                let answer = answers.iter().find(|answer| answer.chosen).or(answers.first())?;
                let press = Press::Choose { field: field.clone(), word: answer.word.clone() };
                Some(self.places.of(field, &press, cx))
            }),
        }
    }

    /// Whether what has the focus was on the page in the last drawing and is gone.
    fn lost_the_focus(&self, window: &Window, cx: &App) -> bool {
        let gone = self.fields.iter().filter(|(key, _)| !self.open_fields.contains(*key));
        self.places.is_gone(window) || gone.into_iter().any(|(_, field)| has_focus(&field.state, window, cx))
    }

    /// What a screen reader says by itself when it changes, while this page is there.
    pub(crate) fn said(&self) -> Option<SharedString> {
        self.is_open.then(|| SharedString::from(&self.said.text))
    }

    /// All that stands on the page, in a window this wide, in pixels at 100%. None as long as no disc is asked about.
    /// [`settle`](Review::settle) ran before in this drawing.
    pub(crate) fn drawn(
        &mut self,
        width: f32,
        in_view: &InView,
        skin: &Skin,
        window: &mut Window,
        cx: &mut Context<MainPage>,
    ) -> Option<Stateful<Div>> {
        let page = self.page.clone()?;
        // Beside the list the sign is at the page's top.
        let from_the_sign = mem::take(&mut self.from_the_sign) && !layout::list_beside(width);
        self.places.begin();
        let (view, number) = (cx.weak_entity(), page.number);
        let on_press = move |press: Press, _: &mut Window, cx: &mut App| {
            // An error means that the page is gone, and what was pressed with it.
            let _ = view.update(cx, |main, cx| main.review.press(number, press, cx));
        };
        let focus = |part: &str, press: &Press| self.places.of(part, press, cx);
        let parts = Parts {
            review: self,
            page: &page,
            around: Around { in_view, skin, focus: &focus },
            width,
            on_press,
        };
        let (list, notice, body) = (parts.list(cx), parts.notice(), parts.body(window, cx));
        // All that can have the focus is there now, but for the sign.
        if self.lost_the_focus(window, cx) {
            self.sign.focus(window, cx);
            in_view.moved(window, cx);
        }
        let group = div().id(("review-sign", self.opened)).role(Role::Group);
        let group = group.aria_label(SharedString::from(&page.reads));
        let group = can_have_focus(group, &self.sign, false, SIGN_CORNER, skin);
        // It has no digits and no bulbs.
        let digits = Digits { large: String::new(), rows: Vec::new(), lit: page.sign.lit };
        let group = if from_the_sign {
            in_view.begins_with(group, &self.sign, skin, window)
        } else {
            in_view.watched(group, &self.sign, skin, window)
        };
        let sign = group.child(sign(&page.sign, &digits, None, None, skin));
        let question = div()
            .debug_selector(|| "question".into())
            .flex()
            .flex_col()
            .min_w_0()
            .gap(rem(BETWEEN_PARTS))
            // Without a notice there is no room for one either.
            .child(div().flex().flex_col().child(sign).children(notice))
            .children(body);
        let both = div().id("review").flex();
        Some(if layout::list_beside(width) {
            both.items_start()
                .gap(rem(BESIDE_LIST))
                .child(list.flex_none().w(rem(LIST)))
                .child(question.flex_1())
        } else {
            both.flex_col().gap(rem(BETWEEN_PARTS)).child(list).child(question)
        })
    }
}

/// What the parts of the page are made with.
struct Parts<'a, F> {
    review: &'a Review,
    page: &'a ReviewPage,
    around: Around<'a>,
    /// Of the window, in pixels at 100%.
    width: f32,
    /// Hears of a press in any of them.
    on_press: F,
}

impl<F: Fn(Press, &mut Window, &mut App) + Clone + 'static> Parts<'_, F> {
    /// The way back, and below it the questions.
    fn list(&self, cx: &App) -> Div {
        let Parts { page, around, on_press, .. } = self;
        let label = text::BACK_TO_STATUS;
        let back = around.button(LIST_PART, "back", ButtonKind::Link, label, Press::ToStatus, on_press);
        let steps = page.list.iter().map(|line| {
            let press = Press::Open(line.step.clone());
            ListedStep {
                name: SharedString::from(&line.name),
                under: SharedString::from(line.under),
                now: line.now,
                done: line.done,
                can_go: line.can_go,
                // Only a button can have it.
                focus: if line.can_go && !line.now {
                    (around.focus)(LIST_PART, &press)
                } else {
                    cx.focus_handle()
                },
            }
        });
        let steps: Vec<ListedStep> = steps.collect();
        let list = (!steps.is_empty()).then(|| {
            let (page, on_press) = (page.list.clone(), on_press.clone());
            step_list(text::LIST_NAME, &steps, around.in_view, around.skin, move |at, window, cx| {
                on_press(Press::Open(page[at].step.clone()), window, cx);
            })
        });
        div()
            .debug_selector(|| "questions".into())
            .flex()
            .flex_col()
            .gap(rem(14.0))
            .child(control_row([back]))
            .children(list)
    }

    /// What the page has to say before all else, and the button that tries again. A screen reader says it by itself
    /// ([`Said`]), wherever the page is scrolled.
    fn notice(&self) -> Option<Div> {
        let Notice { text, again } = self.page.notice.as_ref()?;
        let around = &self.around;
        let label = words::BUTTON_TRY_AGAIN;
        let again = again.then(|| {
            let press = Press::Again;
            control_row([around.button(NOTICE_PART, "again", ButtonKind::Second, label, press, &self.on_press)])
        });
        let said = div().text_size(rem(19.0)).children(paragraphs("notice", std::slice::from_ref(text)));
        let notice = div().pt(rem(BETWEEN_PARTS)).flex().flex_col().gap(rem(14.0));
        Some(notice.child(warned(said, around.skin)).children(again))
    }

    /// What stands below the sign.
    fn body(&self, window: &Window, cx: &App) -> Vec<AnyElement> {
        let Parts { page, around, on_press, .. } = self;
        let mut parts = match &page.body {
            Body::Wait => Vec::new(),
            Body::Question(asked) => self.question(asked, window, cx),
            Body::Last(last) => vec![blocks(last, around, on_press.clone()).into_any_element()],
            Body::Sure(sure) => return vec![self.sure(sure).into_any_element()],
        };
        parts.push(self.buttons().into_any_element());
        parts
    }

    fn question(&self, asked: &Asked, window: &Window, cx: &App) -> Vec<AnyElement> {
        let Parts { around, on_press, .. } = self;
        let skin = around.skin;
        let foot = text_of("foot", &asked.foot).map(|foot| foot.text_color(color(skin.look.palette.dusk)));
        let folded = asked.folded.as_ref().map(|list| {
            folded_while_said(list, self.review.said.field(), around, on_press.clone())
        });
        let search = asked.search.as_ref().and_then(|search| self.search(search, window, cx));
        let parts = [
            text_of("said", &asked.said).map(|said| said.into_any_element()),
            (!asked.open.is_empty()).then(|| self.groups(&asked.open).into_any_element()),
            folded.map(|folded| folded.into_any_element()),
            search.map(|search| search.into_any_element()),
            foot.map(|foot| foot.into_any_element()),
            Some(your_answer(&asked.your_answer, skin).into_any_element()),
        ];
        parts.into_iter().flatten().collect()
    }

    /// The groups below each other. Two tracks stand beside each other where there is room, to be compared.
    fn groups(&self, groups: &[Group]) -> Div {
        let now = self.page.list.iter().find(|line| line.now).map(|line| &line.step);
        let is_of_tracks = matches!(now, Some(Step::Question(QuestionId::Sound(_) | QuestionId::Subtitles(_))));
        let column = div().flex().flex_col().gap(rem(BETWEEN_GROUPS));
        if groups.len() == 1 || !is_of_tracks || !layout::tracks_beside(self.width) {
            return column.children(groups.iter().map(|group| self.group(group)));
        }
        column.children(groups.chunks(2).map(|pair| {
            let row = div().flex().gap(rem(BETWEEN_GROUPS));
            let row = row.children(pair.iter().map(|group| self.group(group).flex_1().min_w_0()));
            // The last one of an odd number is as wide as those above it.
            row.when(pair.len() == 1, |row| row.child(div().flex_1()))
        }))
    }

    fn group(&self, shown: &Group) -> Stateful<Div> {
        let state = self.review.state(self.page, &shown.field);
        match self.review.said.field() == Some(shown.field.as_str()) {
            true => group_while_said(shown, state, &self.around, self.on_press.clone()),
            false => group(shown, state, &self.around, self.on_press.clone()),
        }
    }

    /// The search for a movie that the list does not have. None before its field is there.
    fn search(&self, search: &Search, window: &Window, cx: &App) -> Option<Stateful<Div>> {
        let around = &self.around;
        let skin = around.skin;
        let state = self.review.state(self.page, SEARCH)?;
        // The engine searches, and the sign is dark while it is away.
        let off = search.waits || !self.page.sign.lit;
        let button = self.button(SEARCH, text::BUTTON_SEARCH, ButtonKind::Second, Press::Search, off);
        let said = search.said.as_ref().map(|said| problem("said", said, skin).into_any_element());
        let shown = field(
            state,
            text::SEARCH_FIELD,
            None,
            said.into_iter().collect(),
            vec![button.into_any_element()],
            skin,
        );
        let about = search.said.as_ref().filter(|_| self.review.said.field() != Some(SEARCH));
        let shown = shown.when_some(about, |field, said| field.aria_description(SharedString::from(said)));
        let shown = around.in_view.watched(shown, &state.focus_handle(cx), skin, window);
        // It hears of a key before the field tells what that did.
        let held = self.review.is_held.clone();
        let part = div().id("search").capture_key_down(move |event, _, _| held.set(event.is_held));
        let part = part.flex().flex_col().gap(rem(12.0));
        Some(part.child(card_heading(2, search.heading)).child(shown))
    }

    /// The second question, whose words are on the sign. Its buttons get the focus and not the sign, so a screen reader
    /// is given the question with them.
    fn sure(&self, sure: &Sure) -> Stateful<Div> {
        div()
            .id("sure")
            .role(Role::Group)
            .aria_label(SharedString::from(&sure.question))
            .aria_description(SharedString::from(sure.said.join(" ")))
            .flex()
            .flex_col()
            .gap(rem(BETWEEN_PARTS))
            .children(text_of("said", &sure.said))
            .child(self.buttons())
    }

    /// The buttons at the page's end: what leads back or away at the left, and what goes on at the right, with "Answer
    /// later" beside it. That stands at the left where nothing goes on.
    fn buttons(&self) -> Div {
        let buttons = &self.page.buttons;
        let later = buttons.iter().position(|button| button.press == Press::Later);
        let later = later.filter(|at| at + 1 < buttons.len());
        let (left, right) = buttons.split_at(later.unwrap_or(buttons.len()));
        let row = |buttons: &[ReviewButton]| {
            let controls = buttons.iter().map(|asks| {
                let kind = if asks.main { ButtonKind::Main } else { ButtonKind::Second };
                self.button(BUTTONS_PART, asks.label, kind, asks.press.clone(), asks.waits || asks.is_off)
            });
            (!buttons.is_empty()).then(|| control_row(controls).min_w_0())
        };
        div()
            .debug_selector(|| "buttons".into())
            .flex()
            .flex_wrap()
            .justify_between()
            .when(left.is_empty(), |both| both.justify_end())
            .gap(rem(BETWEEN_BUTTONS))
            .children([row(left), row(right)].into_iter().flatten())
    }

    /// A button that does `press`, or cannot be pressed as long as it is `off`. It goes by what it does: were another
    /// button to come into its place while the mouse holds it down, that one would take the press for its own.
    fn button(&self, part: &str, label: &'static str, kind: ButtonKind, press: Press, off: bool) -> Control {
        let id = SharedString::from(format!("{press:?}"));
        if off {
            self.around.control(part, &press, waiting_button(id, kind, label, self.around.skin))
        } else {
            self.around.button(part, id, kind, label, press, &self.on_press)
        }
    }
}

/// The text that `of` gives of `now`, if `before` had another one or none.
fn new_text<'a>(
    before: Option<&'a ReviewPage>,
    now: &'a ReviewPage,
    of: impl Fn(&'a ReviewPage) -> Option<&'a String>,
) -> Option<&'a String> {
    of(now).filter(|now| before.and_then(&of) != Some(now))
}

/// What `now` says of an answer or of the search that `before` did not say: that something is missing, that a video
/// could not be played, or that nothing was found. When the page opens it is old.
fn news_of_an_answer<'a>(before: &'a ReviewPage, now: &'a ReviewPage) -> Option<&'a String> {
    let mut fields = groups_of(now).map(|group| group.field.as_str()).chain([SEARCH]);
    fields.find_map(|field| new_text(Some(before), now, |page| problem_of(page, field)))
}

/// The groups on `page`, also those in the list that can be folded away.
fn groups_of(page: &ReviewPage) -> impl Iterator<Item = &Group> {
    let asked = if let Body::Question(asked) = &page.body { Some(asked) } else { None };
    asked.into_iter().flat_map(|asked| {
        asked.open.iter().chain(asked.folded.iter().flat_map(|folded| &folded.groups))
    })
}

/// What stands at this field: the problem of its group, or what the search has to say.
fn problem_of<'a>(page: &'a ReviewPage, field: &str) -> Option<&'a String> {
    match &page.body {
        Body::Question(asked) if field == SEARCH => asked.search.as_ref()?.said.as_ref(),
        _ => groups_of(page).find(|group| group.field == field)?.problem.as_ref(),
    }
}

/// The text fields on `page`, each with its name in the conversation, its label and the text that the app has.
fn texts_of(page: &ReviewPage) -> Vec<(&str, &str, &str)> {
    let Body::Question(asked) = &page.body else { return Vec::new() };
    let versions = asked.open.iter().filter_map(|group| {
        group.text.as_ref().map(|line| (group.field.as_str(), line.label, line.text.as_str()))
    });
    let search = asked.search.iter().map(|search| (SEARCH, text::SEARCH_FIELD, search.text.as_str()));
    versions.chain(search).collect()
}

fn has_focus(state: &Entity<InputState>, window: &Window, cx: &App) -> bool {
    state.focus_handle(cx).is_focused(window)
}

/// Sentences of the page's own, in larger letters than those of a card. None without any.
fn text_of(id: &'static str, texts: &[String]) -> Option<Div> {
    (!texts.is_empty()).then(|| div().text_size(rem(19.0)).children(paragraphs(id, texts)))
}

/// What the answers so far come to, in a box of its own. Nothing says by itself that it changed.
fn your_answer(said: &str, skin: &Skin) -> impl IntoElement {
    let palette = &skin.look.palette;
    // The words before the colon are always the same.
    let (name, answer) = said.split_once(": ").map_or((None, said), |(name, answer)| (Some(name), answer));
    let shown = |text: String| Text::new_inaccessible(SharedString::from(text));
    let name = name.map(|name| {
        let name = div().font_weight(FontWeight::BOLD).text_color(color(palette.gold)).child(shown(format!("{name}:")));
        name.flex_none()
    });
    let answer = div().flex_grow_1().flex_basis(rem(ANSWER)).min_w_0().child(shown(answer.to_owned()));
    let said = SharedString::from(said);
    div()
        .id("your-answer")
        .debug_selector(|| "your-answer".into())
        .role(Role::Label)
        .aria_value(said.clone())
        .flex()
        .flex_wrap()
        .gap_x(rem(8.0))
        .px(rem(21.0))
        .py(rem(14.0))
        .rounded(rem(8.0))
        .border(rem(2.0))
        .border_color(color(palette.tube_off))
        .bg(color(palette.sign_black))
        .text_size(rem(19.0))
        .children(name)
        .child(answer)
        .test_text(said)
}
