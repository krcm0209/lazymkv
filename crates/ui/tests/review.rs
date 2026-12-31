//! The page about one disc, in GPUI's test window: that nothing is cut off, what a screen reader is given, where the
//! focus goes, the keyboard and the text fields. Some tests show made-up states of the page. In the others the page
//! has the app's own conversation behind it and an engine that is made up, and each test does what the app does
//! between the two. The test window sets text in a font of its own, 0.6 of its size wide for each letter, which is
//! wider than the app's fonts are.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::Value;
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Bounds, ElementId, Entity, Hsla, MouseButton, Pixels, Role, TestAppContext, VisualTestContext, px,
    rgb, size,
};
use lazymkv_app_model::colors::{Rgb, look};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::rehearsal::Rehearsal;
use lazymkv_app_model::review::samples::states;
use lazymkv_app_model::review::{
    Asked, Body, Did, Group, Last, ListLine, Notice, PlayLine, Press, ReviewButton, ReviewPage, SEARCH, Search, Wants,
};
use lazymkv_app_model::samples::samples;
use lazymkv_app_model::status::Status;
use lazymkv_app_model::words::{self, filled, review as text};
use lazymkv_ui::parts::SCROLLBAR;
use lazymkv_ui::{MainPage, Skin, open_window};

#[path = "support/app.rs"]
mod app;
#[path = "support/theme.rs"]
mod theme;

use app::{Part, draw, has_focus, is_in_page, part, part_of, press, read, start, told_of_bar, tree};

/// The made-up state of the page with this name.
fn state(name: &str) -> ReviewPage {
    let found = states().into_iter().find(|(other, _)| *other == name);
    found.unwrap_or_else(|| panic!("no state {name}")).1
}

/// What stands on the status page in these tests.
fn status() -> Status {
    samples().into_iter().find(|(name, _)| *name == "waiting").expect("the made-up state").1
}

/// What the window told the app, in its order.
#[derive(Default)]
struct Told {
    did: RefCell<Vec<Did>>,
    pages: RefCell<Vec<Page>>,
}

/// The app's window, and what it told.
struct Opened {
    main: Entity<MainPage>,
    told: Rc<Told>,
    cx: VisualTestContext,
}

impl Opened {
    /// On the status page, without a disc.
    fn new(cx: &mut TestAppContext, (width, height): (f32, f32), skin: Skin) -> Opened {
        cx.set_global(skin);
        let told = Rc::new(Told::default());
        let (did, pages) = (told.clone(), told.clone());
        let mut made = None;
        let window = cx.open_window(size(px(width), px(height)), |window, cx| {
            let did = move |it| did.did.borrow_mut().push(it);
            let turned = move |page| pages.pages.borrow_mut().push(page);
            let main = cx.new(|cx| MainPage::new(status(), |_| (), did, turned, window, cx));
            made = Some(main.clone());
            Root::new(main, window, cx)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        draw(&mut cx);
        Opened { main: made.expect("the window has the page"), told, cx }
    }

    /// With this on the page about a disc, and turned to it.
    fn at(cx: &mut TestAppContext, size: (f32, f32), text_percent: u32, page: ReviewPage) -> Opened {
        let mut opened = Opened::new(cx, size, Skin::new(look(None), text_percent));
        opened.shows(Some(page));
        opened.turns_to(Page::Review);
        opened.told.pages.take();
        opened
    }

    fn shows(&mut self, page: Option<ReviewPage>) {
        self.main.update(&mut self.cx, |main, cx| main.show_review(page, cx));
        draw(&mut self.cx);
    }

    fn turns_to(&mut self, page: Page) {
        let main = self.main.clone();
        self.cx.update(|window, cx| main.update(cx, |main, cx| main.show_page(page, window, cx)));
        draw(&mut self.cx);
    }

    /// The buttons of the page and then its answers, both from the top to the bottom.
    fn controls(&mut self) -> Vec<ElementSnapshot> {
        let on_page = ElementId::from("review");
        let of_role = |role| self.cx.update(|window, _| window.find_all_by_role(role));
        let all = [Role::Button, Role::RadioButton].map(of_role).into_iter().flatten();
        all.filter(|control| control.path().contains(&on_page)).collect()
    }

    /// Presses the mouse on the control with this name, which is seen in the window.
    fn click(&mut self, name: &str) {
        let found = self.controls().into_iter().find(|control| control.label() == Some(name));
        self.click_at(found.unwrap_or_else(|| panic!("no control {name}")).bounds());
    }

    fn click_at(&mut self, place: Bounds<Pixels>) {
        let place = place.center();
        self.cx.update(|window, cx| {
            window.pointer_move(place, None, cx);
            window.pointer_down(place, MouseButton::Left, cx);
            window.pointer_up(place, MouseButton::Left, cx);
        });
        draw(&mut self.cx);
    }

    /// Turns to a page with the bar's button.
    fn click_in_the_bar(&mut self, name: &'static str) {
        self.cx.update(|window, cx| window.click(name, cx));
        draw(&mut self.cx);
    }

    /// The boxes of the text fields, each with the place of its focus ring, from the top to the bottom. The kit's own
    /// field is only the line of text in it.
    fn fields(&mut self) -> Vec<Edges> {
        let (on_page, field_box) = (ElementId::from("review"), ElementId::from("box"));
        let mut all = self.cx.update(|window, _| window.elements());
        all.retain(|one| one.path().contains(&on_page) && one.path().last() == Some(&field_box));
        all.iter().map(|one| edges(one.bounds())).collect()
    }

    /// The box of the text field that has the focus, which is the one with the ring.
    fn field_at_focus(&mut self) -> Edges {
        let ring = hsla(look(None).palette.ring);
        let rings: Vec<Edges> = self.cx.update(|window, _| {
            let scale = window.scale_factor();
            let rings = window.painted_quads().into_iter().filter(|quad| quad.border_color == ring);
            let place = rings.map(|quad| {
                let bounds = quad.bounds;
                [bounds.left().0, bounds.top().0, bounds.right().0, bounds.bottom().0].map(|edge| edge / scale)
            });
            place.collect()
        });
        let fields = self.fields();
        let is_at = |ring: &Edges, field: &Edges| ring.iter().zip(field).all(|(one, other)| (one - other).abs() <= 1.0);
        let mut found = fields.iter().filter(|field| rings.iter().any(|ring| is_at(ring, field)));
        match (found.next(), found.next()) {
            (Some(field), None) => *field,
            _ => panic!("not one field with a ring that is seen: the fields {fields:?}, the rings {rings:?}"),
        }
    }

    fn focus(&mut self) -> Part {
        has_focus(&mut self.cx)
    }

    /// The role and the name of what has the focus.
    fn at_focus(&mut self) -> (String, String) {
        let [role, name, _] = self.focus();
        (role, name)
    }

    /// The texts of the page as they are at rest. What stands in a row that can be pressed is there twice, one exactly
    /// over the other. The place where "Copied" comes is there before, without a text.
    fn seen(&mut self) -> Vec<TextSnapshot> {
        let (on_page, for_the_mouse) = (ElementId::from("review"), ElementId::from("on-hover"));
        let mut seen = self.cx.update(|window, _| texts(window));
        seen.retain(|shown| {
            let path = shown.path();
            path.contains(&on_page) && !path.contains(&for_the_mouse) && !shown.text().is_empty()
        });
        seen
    }

    /// What a screen reader is told by itself of the page about a disc. The status page has its own line, the last one.
    fn said(&mut self) -> String {
        let parts = read(&mut self.cx);
        let [role, said, _] = &parts[parts.len() - 2];
        assert_eq!(role, "Status", "{parts:?}");
        said.clone()
    }

    /// The description that a screen reader is given of the group with this name.
    fn about(&mut self, group: &str) -> String {
        let mut parts = read(&mut self.cx);
        parts.retain(|[role, name, _]| role == "Group" && name == group);
        assert_eq!(parts.len(), 1, "{group}");
        parts.remove(0)[2].clone()
    }

    /// Whether the page is shown from its top.
    fn is_at_the_top(&mut self) -> bool {
        let below_the_bar = part(&mut self.cx, "main").top() - part(&mut self.cx, "page").top();
        f32::from(below_the_bar).abs() <= 0.5
    }
}

/// The window with the conversation about a disc behind it.
struct Played {
    window: Opened,
    disc: Rehearsal,
}

impl Played {
    /// "Answer" was just pressed.
    fn new(cx: &mut TestAppContext, size: (f32, f32), disc: Rehearsal) -> Played {
        let page = disc.page().expect("the page about the disc");
        Played { window: Opened::at(cx, size, 100, page), disc }
    }

    fn page(&self) -> ReviewPage {
        self.disc.page().expect("the page about the disc")
    }

    /// Does what the app does with all that the window told: the conversation hears of it, and then the window shows
    /// what stands on the page. Gives what is left for the app to do.
    fn goes_on(&mut self) -> Vec<Wants> {
        let mut wants = Vec::new();
        for did in self.window.told.did.take() {
            wants.extend(self.disc.does(did));
            self.follows();
        }
        wants
    }

    /// The window shows what stands on the page now, or the status page when the conversation is over.
    fn follows(&mut self) {
        let page = self.disc.page();
        let is_over = page.is_none();
        self.window.shows(page);
        if is_over {
            self.window.turns_to(Page::Status);
        }
    }

    fn press(&mut self, key: &str) -> Vec<Wants> {
        press(&mut self.window.cx, key);
        self.goes_on()
    }

    fn click(&mut self, name: &str) -> Vec<Wants> {
        self.window.click(name);
        self.goes_on()
    }

    fn types(&mut self, letters: &str) {
        self.window.cx.update(|window, cx| window.input(letters, cx));
        draw(&mut self.window.cx);
        self.goes_on();
    }

    /// Goes with this key from control to control, until the one with this role and this name has the focus. On the way
    /// nothing is pressed or chosen.
    fn go(&mut self, key: &str, role: &str, name: &str) {
        for _ in 0..80 {
            if self.window.at_focus() == (role.to_owned(), name.to_owned()) {
                return;
            }
            press(&mut self.window.cx, key);
            assert!(self.window.told.did.borrow().is_empty(), "{key} on the way to {name}");
        }
        panic!("the keyboard does not come to {name}");
    }

    /// Presses Next with the keyboard, and is at the sign of the next question.
    fn next(&mut self) {
        let before = self.page().reads;
        self.go("tab", "Button", text::BUTTON_NEXT);
        self.press("enter");
        assert_ne!(self.page().reads, before);
        self.is_at_the_sign();
    }

    fn is_at_the_sign(&mut self) {
        assert_eq!(self.window.focus(), part_of("Group", &self.page().reads, ""));
    }
}

/// All groups of a question that are on the page.
fn groups(asked: &Asked) -> impl Iterator<Item = &Group> {
    let folded = asked.folded.iter().filter(|folded| folded.is_open).flat_map(|folded| &folded.groups);
    asked.open.iter().chain(folded)
}

fn label(text: &str) -> Part {
    part_of("Label", text, "")
}

fn button(name: &str) -> Part {
    part_of("Button", name, "")
}

/// What a screen reader is to be given of the page about a disc, in its order.
fn told_of(page: &ReviewPage) -> Vec<Part> {
    let mut parts = vec![button(text::BACK_TO_STATUS)];
    parts.extend((!page.list.is_empty()).then(|| part_of("List", text::LIST_NAME, "")));
    for ListLine { name, under, now, can_go, .. } in &page.list {
        let said = filled(words::STEP_NAME, &[("step", name), ("state", under)]);
        if *can_go && !now {
            parts.extend([part_of("ListItem", "", ""), button(&said)]);
        } else {
            parts.push(part_of("ListItem", &said, ""));
        }
    }
    let sign = &page.sign;
    parts.push(part_of("Group", &page.reads, ""));
    parts.extend((!sign.small.is_empty()).then(|| label(&sign.small)));
    parts.push(part_of("Heading", &sign.title, ""));
    parts.extend((!sign.line.is_empty()).then(|| label(&sign.line)));
    if let Some(notice) = &page.notice {
        parts.push(label(&notice.text));
        parts.extend(notice.again.then(|| button(words::BUTTON_TRY_AGAIN)));
    }
    match &page.body {
        Body::Wait => {}
        Body::Question(asked) => {
            parts.extend(asked.said.iter().map(|text| label(text)));
            parts.extend(asked.open.iter().flat_map(told_of_group));
            if let Some(folded) = &asked.folded {
                parts.push(button(&folded.name));
                parts.extend(folded.groups.iter().filter(|_| folded.is_open).flat_map(told_of_group));
            }
            parts.extend(asked.search.iter().flat_map(told_of_search));
            parts.extend(asked.foot.iter().map(|text| label(text)));
            parts.push(label(&asked.your_answer));
        }
        Body::Last(last) => parts.extend(told_of_the_end(last)),
        Body::Sure(sure) => {
            parts.push(part_of("Group", &sure.question, &sure.said.join(" ")));
            parts.extend(sure.said.iter().map(|text| label(text)));
        }
    }
    parts.extend(page.buttons.iter().map(|asks| button(asks.label)));
    parts
}

fn told_of_group(group: &Group) -> Vec<Part> {
    let mut parts = vec![part_of("Group", &group.name, group.problem.as_deref().unwrap_or_default())];
    parts.extend(group.head.iter().map(|head| part_of("Heading", head, "")));
    parts.extend(group.about.iter().chain(&group.lines).map(|text| label(text)));
    if let Some(PlayLine { label: name, place, path, failed, copied, .. }) = &group.play {
        parts.push(button(name));
        parts.extend(place.iter().map(|place| label(place)));
        if let Some(path) = path {
            // Where the last try failed nothing says that the file is there.
            parts.extend(match failed {
                true => vec![label(path)],
                false => vec![label(text::WHICH_APP), label(&filled(text::DID_NOT_OPEN, &[("path", path)]))],
            });
            parts.extend([text::BUTTON_COPY, text::BUTTON_SHOW_IN_FOLDER].map(button));
            parts.push(part_of("Status", if *copied { text::COPIED } else { "" }, ""));
        }
    }
    parts.extend((!group.answers.is_empty()).then(|| part_of("RadioGroup", &group.name, "")));
    for answer in &group.answers {
        let about = answer.guess.then_some(text::GUESS).into_iter().chain(answer.more.as_deref());
        parts.push(part_of("RadioButton", &answer.head, &about.collect::<Vec<_>>().join(". ")));
        let name = answer.look_up_reads.as_deref().unwrap_or(text::LOOK_IT_UP);
        parts.extend(answer.look_up.iter().map(|_| button(name)));
    }
    if let Some(line) = &group.text {
        parts.extend(["Group", "TextInput"].map(|role| part_of(role, line.label, "")));
        parts.extend(line.usual.iter().map(|name| button(name)));
    }
    parts.extend(group.problem.iter().map(|text| label(text)));
    parts
}

fn told_of_search(search: &Search) -> Vec<Part> {
    let said = search.said.as_deref();
    let mut parts = vec![
        part_of("Heading", search.heading, ""),
        part_of("Group", text::SEARCH_FIELD, said.unwrap_or_default()),
        part_of("TextInput", text::SEARCH_FIELD, ""),
        button(text::BUTTON_SEARCH),
    ];
    parts.extend(said.map(label));
    parts
}

fn told_of_the_end(last: &Last) -> Vec<Part> {
    let mut parts: Vec<Part> = last.said.iter().map(|text| label(text)).collect();
    for block in &last.blocks {
        parts.push(part_of("Heading", &block.title, ""));
        parts.extend((!block.under.is_empty()).then(|| label(&block.under)));
        for row in &block.rows {
            parts.push(label(row.name));
            parts.extend(row.text.iter().map(|text| label(text)));
            parts.extend(row.change.iter().map(|_| button(&row.change_reads())));
        }
    }
    parts.extend(last.foot.iter().map(|text| label(text)));
    if let Some(lacks) = &last.missing {
        parts.push(label(&lacks.text));
        // Nothing leads to the folders yet (RP-R23).
        parts.extend(lacks.at.as_ref().map(|_| button(text::BUTTON_TO_QUESTION)));
    }
    parts
}

/// What a screen reader says by itself of a page that opens.
fn said_at_first(page: &ReviewPage) -> &str {
    page.notice.as_ref().map_or("", |notice| notice.text.as_str())
}

/// The left, the upper, the right and the lower edge of a box.
type Edges = [f32; 4];

fn edges(bounds: Bounds<Pixels>) -> Edges {
    [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()].map(f32::from)
}

/// Whether two boxes have more than what comes from rounding in common.
fn overlap(one: Edges, other: Edges) -> bool {
    let common = |from: usize, to: usize| one[to].min(other[to]) - one[from].max(other[from]);
    common(0, 2) > 1.0 && common(1, 3) > 1.0
}

/// Whether a box is in another one, but for what comes from rounding.
fn is_in(one: Edges, around: Edges) -> bool {
    let [left, top, right, bottom] = one;
    left >= around[0] - 1.0 && top >= around[1] - 1.0 && right <= around[2] + 1.0 && bottom <= around[3] + 1.0
}

/// 640 px at 200% have the room of 320.
#[gpui_kit::test]
fn every_state_fits_every_width(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(1280.0, 100), (960.0, 100), (640.0, 100), (320.0, 100), (1280.0, 200), (640.0, 200)]
    {
        let factor = text_percent as f32 / 100.0;
        let room = width / factor;
        let side = (room * 0.025).clamp(14.0, 32.0);
        let mut opened = Opened::at(cx, (width, 700.0), text_percent, state("which_movie"));
        for (name, page) in states() {
            let at = format!("{name}, {width} px, text at {text_percent}%");
            opened.shows(Some(page.clone()));
            let expected = told_of(&page);

            // The texts are in the page's room, and none is over another one.
            let seen = opened.seen();
            let places: Vec<Edges> = seen.iter().map(|text| edges(text.bounds())).collect();
            let (from, to) = (side * factor, width - side.max(SCROLLBAR) * factor);
            for (index, (text, &place)) in seen.iter().zip(&places).enumerate() {
                assert!(place[0] >= from - 1.0 && place[2] <= to + 1.0, "{at}: {text:?}");
                let other = places[index + 1..].iter().position(|&other| overlap(place, other));
                assert!(other.is_none(), "{at}: {text:?} and {:?}", other.map(|other| &seen[index + 1 + other]));
            }
            // Whatever a screen reader reads as a text can be seen, too. The sign has large letters only.
            let letters: Vec<String> = seen.iter().map(|text| text.text().to_lowercase()).collect();
            for [role, text, _] in &expected {
                let is_text = role == "Label" || role == "Heading";
                assert!(!is_text || letters.contains(&text.to_lowercase()), "{at}: {text} is not seen");
            }

            // Every control has the room that a finger needs, and holds its own texts.
            let controls = opened.controls();
            let is_control = |part: &&Part| part[0] == "Button" || part[0] == "RadioButton";
            assert_eq!(controls.len(), expected.iter().filter(is_control).count(), "{at}: {controls:?}");
            let mut boxes: Vec<Edges> = controls.iter().map(|control| edges(control.bounds())).collect();
            for (control, &place) in controls.iter().zip(&boxes) {
                let [left, top, right, bottom] = place;
                // The face, with the ring and the room around it, less what the rounding can take.
                let least = 56.0 * factor - 1.0;
                assert!(right - left >= least && bottom - top >= least, "{at}: {control:?}");
                for (text, &letters) in seen.iter().zip(&places).filter(|(_, letters)| overlap(place, **letters)) {
                    assert!(is_in(letters, place), "{at}: {text:?} in {control:?}");
                }
            }
            let fields = opened.fields();
            let expected = expected.iter().filter(|part| part[0] == "TextInput").count();
            assert_eq!(fields.len(), expected, "{at}: {fields:?}");
            boxes.extend(fields);
            for (index, &place) in boxes.iter().enumerate() {
                assert!(place[0] >= 0.0 && place[2] <= width, "{at}: {place:?}");
                let other = boxes[index + 1..].iter().find(|other| overlap(place, **other));
                assert!(other.is_none(), "{at}: {place:?} and {other:?}");
            }

            // Nothing makes the page wider than the window, so it never scrolls sideways.
            let main = edges(part(&mut opened.cx, "main"));
            assert!(main[0] >= 0.0 && main[2] <= width, "{at}: {main:?}");
            for name in ["questions", "question", "buttons"] {
                let [left, _, right, _] = edges(part(&mut opened.cx, name));
                // The face of a button stands on the page's line, and the box of its focus ring goes over it.
                let ring = 6.0 * factor + 1.0;
                assert!(left >= from - ring && right <= to + ring, "{at}: {name} from {left} to {right}");
            }
        }
    }
}

/// The bar, the way back, the questions, the sign, and then the open question down to the page's buttons.
#[gpui_kit::test]
fn every_state_is_read_in_order(cx: &mut TestAppContext) {
    start(cx);
    let running = status().running.words();
    for (width, runs) in [(1280.0, Some(running)), (700.0, None)] {
        let [first, pages, of_window] = told_of_bar(words::PAGE_STATUS, runs);
        let mut opened = Opened::at(cx, (width, 700.0), 100, state("which_movie"));
        for (name, page) in states() {
            let live = [part_of("Status", said_at_first(&page), ""), part_of("Status", "", "")];
            let expected = [&first[..], &pages, &of_window, &told_of(&page), &live].concat();
            opened.shows(Some(page));
            assert_eq!(read(&mut opened.cx), expected, "{name}, {width} px");
        }
    }
}

/// The text that stands in the field with this name.
fn text_in(asked: &ReviewPage, field: &str) -> String {
    let Body::Question(asked) = &asked.body else { panic!("no question") };
    let typed = groups(asked).find_map(|group| group.text.as_ref().filter(|line| line.label == field));
    let searched = asked.search.as_ref().filter(|_| field == text::SEARCH_FIELD);
    typed.map(|line| line.text.clone()).or(searched.map(|search| search.text.clone())).expect("the field")
}

/// From the sign of the first question until the movie is on its way to the library, without a mouse.
#[gpui_kit::test]
fn a_whole_movie_by_keyboard_alone(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, (1280.0, 700.0), Rehearsal::of_a_whole_movie());
    played.is_at_the_sign();
    // Which movie? By name, though the right one is chosen already. Enter searches, and the focus stays in the field.
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    played.types("kettle");
    played.press("enter");
    assert_eq!(played.window.at_focus().0, "TextInput");
    played.go("shift-tab", "RadioButton", "Seven Quiet Kettles");
    for (key, movie) in [("down", "The Kettles"), ("up", "Seven Quiet Kettles")] {
        played.press(key);
        assert_eq!(played.window.at_focus(), ("RadioButton".to_owned(), movie.to_owned()));
    }
    played.next();
    // Which folder? Nothing is chosen until a key does it.
    played.go("tab", "RadioButton", "Use \"Seven Quiet Kettles (1995)\".");
    played.press("space");
    played.press("up");
    assert!(played.window.at_focus().1.starts_with("Make a new folder"));
    played.next();
    // Which version? One of the usual names, and some letters more. Enter in this field leads nowhere.
    played.go("tab", "Button", text::VERSION_DIRECTOR);
    played.press("space");
    played.go("shift-tab", "TextInput", text::VERSION_NAME);
    played.press("end");
    played.types(", long");
    let before = played.page();
    assert_eq!(text_in(&before, text::VERSION_NAME), "Director's Cut, long");
    assert!(played.press("enter").is_empty() && played.page() == before);
    assert_eq!(played.window.at_focus().0, "TextInput");
    played.next();
    // The sound of video 1. The tracks that lazymkv is sure about can be looked at.
    played.go("tab", "Button", "The other sound track");
    played.press("enter");
    assert_eq!(played.window.at_focus().1, "The other sound track");
    played.go("tab", "RadioButton", "Keep it and play it first.");
    played.next();
    // The sound of video 2, and the subtitles of both.
    for _ in 0..3 {
        played.next();
    }
    // A file is in the way. The new one takes its place, which is asked once more.
    played.go("tab", "RadioButton", "Both.");
    played.press("space");
    played.press("down");
    played.go("tab", "Button", text::BUTTON_NEXT);
    played.press("enter");
    assert_eq!(played.window.at_focus(), ("Button".to_owned(), text::BUTTON_GO_BACK.to_owned()));
    played.press("shift-tab");
    assert_eq!(played.window.at_focus(), ("Button".to_owned(), text::BUTTON_REPLACE.to_owned()));
    played.press("enter");
    played.is_at_the_sign();
    // The damaged copy.
    played.go("tab", "RadioButton", "Use it anyway.");
    played.press("space");
    played.next();
    // The end.
    assert!(matches!(&played.page().body, Body::Last(last) if last.missing.is_none()));
    played.go("tab", "Button", text::BUTTON_PUT_IN_LIBRARY);
    let wants = played.press("enter");
    assert!(matches!(&wants[..], [Wants::Leave(Some(_))]));
    assert_eq!(*played.window.told.pages.borrow(), [Page::Status]);
    assert_eq!(played.window.focus(), part_of("Group", &status().sign.title, ""));
}

/// A window that shows all of a question without scrolling, for the mouse.
const HIGH: (f32, f32) = (1280.0, 3000.0);

/// What has the focus: a control by its role and its name, or the sign of the page that is shown then.
enum At {
    Sign,
    One(&'static str, &'static str),
}

/// RP-R14. Each case begins with "Answer" for a disc.
#[gpui_kit::test]
fn the_focus_goes_where_it_should(cx: &mut TestAppContext) {
    use At::{One, Sign};
    start(cx);
    type Does = fn(&mut Played);
    let whole = Rehearsal::of_a_whole_movie;
    let subtitles: fn() -> Rehearsal = || Rehearsal::of("kettles");
    let next = |played: &mut Played| {
        played.click(text::BUTTON_NEXT);
    };
    let cases: [(&str, fn() -> Rehearsal, Does, At); 19] = [
        ("a disc that opens", whole, |_| (), Sign),
        ("the next question", whole, next, Sign),
        (
            "the question before",
            whole,
            |played| {
                played.click(text::BUTTON_NEXT);
                played.click(text::BUTTON_BACK);
            },
            Sign,
        ),
        (
            // It was a button, and is none now.
            "a question of the list",
            whole,
            |played| {
                played.click(text::BUTTON_NEXT);
                played.click("Which movie?, Answered");
            },
            Sign,
        ),
        ("the end", subtitles, next, Sign),
        (
            "a question that was changed from the end",
            subtitles,
            |played| {
                played.click(text::BUTTON_NEXT);
                let Body::Last(last) = played.page().body else { panic!("not the end") };
                let mut rows = last.blocks.iter().flat_map(|block| &block.rows);
                let change = rows.find(|row| row.change.is_some()).expect("a row that can be changed");
                played.click(&change.change_reads());
            },
            Sign,
        ),
        (
            "whether to delete the copy",
            whole,
            |played| {
                played.click(words::BUTTON_DELETE_COPY);
            },
            One("Button", text::BUTTON_KEEP),
        ),
        (
            "the question after that",
            whole,
            |played| {
                played.click(words::BUTTON_DELETE_COPY);
                played.click(text::BUTTON_KEEP);
            },
            Sign,
        ),
        (
            "an answer that is missing",
            whole,
            |played| {
                played.click(text::BUTTON_NEXT);
                played.click(text::BUTTON_NEXT);
            },
            One("RadioButton", "Use \"Seven Quiet Kettles (1995)\"."),
        ),
        (
            "the same once more",
            whole,
            |played| {
                for _ in 0..3 {
                    played.click(text::BUTTON_NEXT);
                }
            },
            One("RadioButton", "Use \"Seven Quiet Kettles (1995)\"."),
        ),
        (
            "which movie it is, where there is none to pick from",
            || Rehearsal::of("no-name"),
            next,
            One("TextInput", text::SEARCH_FIELD),
        ),
        (
            "a name that is missing",
            whole,
            |played| {
                played.click(text::BUTTON_NEXT);
                played.click("Use \"Seven Quiet Kettles\".");
                played.click(text::BUTTON_NEXT);
                played.disc.types("t02-00802 title", "");
                played.follows();
                played.click(text::BUTTON_NEXT);
            },
            One("TextInput", text::VERSION_NAME),
        ),
        (
            "an answer that was chosen",
            whole,
            |played| {
                played.click("The Kettles");
            },
            One("RadioButton", "The Kettles"),
        ),
        (
            "a list that was folded out",
            || Rehearsal::of("tracks"),
            |played| {
                let Body::Question(asked) = played.page().body else { panic!("no question") };
                played.click(&asked.folded.expect("a folded list").name);
            },
            One("Button", "The other 4 sound tracks"),
        ),
        (
            "a search",
            whole,
            |played| {
                played.go("tab", "TextInput", text::SEARCH_FIELD);
                played.types("kettle");
                played.press("enter");
            },
            One("TextInput", text::SEARCH_FIELD),
        ),
        (
            "a search that found nothing",
            whole,
            |played| {
                played.go("tab", "TextInput", text::SEARCH_FIELD);
                played.types("lighthouse");
                played.go("tab", "Button", text::BUTTON_SEARCH);
                played.press("enter");
            },
            One("Button", text::BUTTON_SEARCH),
        ),
        (
            "while the engine takes its time",
            whole,
            |played| {
                played.disc.engine_is_slow();
                played.click("The Kettles");
                played.click(text::BUTTON_NEXT);
            },
            // It is the same button, and says that now.
            One("Button", words::SMALL_MOMENT),
        ),
        (
            "when the engine has answered",
            whole,
            |played| {
                played.disc.engine_is_slow();
                played.click("The Kettles");
                played.click(text::BUTTON_NEXT);
                played.disc.engine_answers();
                played.follows();
            },
            Sign,
        ),
        (
            "an engine that goes away",
            whole,
            |played| {
                played.click("The Kettles");
                played.disc.is_cut_off();
                played.follows();
            },
            One("RadioButton", "The Kettles"),
        ),
    ];
    for (name, disc, does, expected) in cases {
        let mut played = Played::new(cx, HIGH, disc());
        does(&mut played);
        let reads = played.page().reads;
        let (role, at) = match expected {
            Sign => ("Group", reads.as_str()),
            One(role, at) => (role, at),
        };
        assert_eq!(played.window.at_focus(), (role.to_owned(), at.to_owned()), "{name}");
        assert_eq!(played.window.told.pages.borrow().len(), 0, "{name}");
    }
}

/// What had the focus can go while the user is still at the same question: the engine has other answers by then. The
/// page does not scroll for that.
#[gpui_kit::test]
fn a_control_that_goes_leaves_the_focus_at_the_sign(cx: &mut TestAppContext) {
    start(cx);
    let all = state("which_movie");
    let mut opened = Opened::at(cx, HIGH, 100, all.clone());
    opened.click("The Kettles");
    let mut fewer = all.clone();
    let Body::Question(asked) = &mut fewer.body else { panic!("no question") };
    asked.open[0].answers.retain(|answer| answer.head != "The Kettles");
    opened.shows(Some(fewer));
    assert_eq!(opened.focus(), part_of("Group", &all.reads, ""));
    // What is still there keeps it, wherever it goes.
    opened.click("Kettles");
    opened.shows(Some(all));
    assert_eq!(opened.at_focus(), ("RadioButton".to_owned(), "Kettles".to_owned()));
}

#[gpui_kit::test]
fn choosing_changes_only_your_answer(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, HIGH, Rehearsal::of("kettles"));
    let all = |played: &mut Played| {
        let Body::Question(Asked { your_answer: answer, .. }) = played.page().body else { panic!("no question") };
        let shown = |text: &TextSnapshot| (text.text().to_owned(), edges(text.bounds()));
        let texts = played.window.seen();
        let (answers, others): (Vec<_>, Vec<_>) = texts.iter().map(shown).partition(|(text, _)| *text == answer);
        assert_eq!(answers.len(), 1, "{answer}");
        let controls: Vec<Edges> = played.window.controls().iter().map(|one| edges(one.bounds())).collect();
        (answer, others, controls)
    };
    let lines = |played: &mut Played| -> Vec<Part> {
        read(&mut played.window.cx).into_iter().filter(|part| part[0] == "Status").collect()
    };
    let (said, before) = (lines(&mut played), all(&mut played));
    // What lazymkv decided for the first track is all that goes. Its room stays, so nothing else moves.
    let Body::Question(Asked { open, .. }) = played.page().body else { panic!("no question") };
    let decided = open[0].about[1].clone();
    let mut without = before.1.clone();
    without.remove(without.iter().position(|(text, _)| *text == decided).expect("what lazymkv decided"));
    let heard = |played: &mut Played| {
        read(&mut played.window.cx).into_iter().flatten().filter(|text| text.contains(&decided)).count()
    };
    let heard_before = heard(&mut played);
    played.go("tab", "RadioButton", "Keep it as the usual subtitles.");
    // The last answer of the list leaves the track out, and the one after that is the first again.
    for (key, is_as_before) in [("up", false), ("down", true)] {
        played.press(key);
        let now = all(&mut played);
        assert_eq!(now.0 == before.0, is_as_before, "{key}: {}", now.0);
        let (texts, count) = if is_as_before { (&before.1, heard_before) } else { (&without, heard_before - 1) };
        assert_eq!((&now.1, &now.2), (texts, &before.2), "{key}");
        assert_eq!((heard(&mut played), lines(&mut played)), (count, said.clone()), "{key}");
    }
}

/// All that a screen reader is given of the part with this role and this name.
fn aria(cx: &mut VisualTestContext, role: &str, name: &str) -> Value {
    let tree = tree(cx);
    let mut parts = tree["nodes"].as_object().expect("the tree's parts").values().map(|node| &node["aria"]);
    let part = parts.find(|aria| aria["role"] == role && aria["label"] == name);
    part.unwrap_or_else(|| panic!("no {role} {name}")).clone()
}

/// What stands in the text field with this name. A screen reader is given it as the field's value.
fn typed(cx: &mut VisualTestContext, name: &str) -> String {
    aria(cx, "TextInput", name)["value"].as_str().unwrap_or_default().to_owned()
}

#[gpui_kit::test]
fn the_text_of_a_field_outlives_the_page(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, HIGH, Rehearsal::of_a_whole_movie());
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    played.types("Quiet harbour");
    // "Answer later" leads to the status page, and "Answer" there to the same question again.
    played.click(text::BUTTON_LATER);
    assert_eq!(played.window.told.pages.take(), [Page::Status]);
    // Another disc has its own field.
    played.window.shows(Some(state("which_movie_alone")));
    played.window.turns_to(Page::Review);
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "");
    played.window.turns_to(Page::Status);
    played.disc.opens();
    played.follows();
    played.window.turns_to(Page::Review);
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "Quiet harbour");
    played.is_at_the_sign();
    // By the bar it is the same.
    for page in [words::PAGE_HELP, words::PAGE_STATUS] {
        played.window.click_in_the_bar(page);
    }
    played.window.turns_to(Page::Review);
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "Quiet harbour");
}

/// The page comes back after each letter with the text that it heard of. That is never put into the field, or the
/// place for the next letter would jump to its end.
#[gpui_kit::test]
fn what_is_typed_in_the_middle_stays_there(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, HIGH, Rehearsal::of_a_whole_movie());
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    played.types("kle");
    played.press("home");
    played.press("right");
    for letter in ["e", "t", "t"] {
        played.types(letter);
    }
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "kettle");
    assert_eq!(text_in(&played.page(), text::SEARCH_FIELD), "kettle");
    // A text that comes from the app does go into it.
    played.disc.types(SEARCH, "The Kettles");
    played.follows();
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "The Kettles");
}

/// An address is pasted, and Enter makes it the answer, so the app takes it out of the field. The pages with it and
/// without it both come before the window is drawn again.
#[gpui_kit::test]
fn a_text_that_the_app_takes_goes_out_of_the_field(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, HIGH, Rehearsal::of_a_whole_movie());
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    let address = "https://www.themoviedb.org/movie/900011";
    played.window.cx.update(|window, cx| {
        window.input(address, cx);
        window.key_down("enter", false, cx);
    });
    let mut pages = Vec::new();
    for did in played.window.told.did.take() {
        assert!(played.disc.does(did).is_empty());
        pages.push(played.page());
    }
    let texts: Vec<String> = pages.iter().map(|page| text_in(page, text::SEARCH_FIELD)).collect();
    assert!(texts.iter().any(|text| text == address), "{texts:?}");
    assert_eq!(texts.last().map(String::as_str), Some(""));
    let main = played.window.main.clone();
    played.window.cx.update(|_, cx| {
        main.update(cx, |main, cx| pages.into_iter().for_each(|page| main.show_review(Some(page), cx)));
    });
    draw(&mut played.window.cx);
    assert_eq!(typed(&mut played.window.cx, text::SEARCH_FIELD), "");
}

/// Windows repeats a key for as long as it is held down.
#[gpui_kit::test]
fn enter_that_is_held_searches_once(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, HIGH, Rehearsal::of_a_whole_movie());
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    played.types("kettle");
    let search = Did::Pressed { page: played.page().number, press: Press::Search };
    // The first repeat is that of a key that was pressed down somewhere else.
    for time in ["first", "second"] {
        // How many searches each of them led to. In the app each key is an update of its own as well, at whose end the
        // page hears of what the field told.
        let searches = [true, false, true, true].map(|is_held| {
            played.window.cx.update(|window, cx| window.key_down("enter", is_held, cx));
            let told = played.window.told.did.take();
            assert!(told.iter().all(|did| *did == search), "the {time} time: something else than a search");
            told.len()
        });
        played.window.cx.update(|window, cx| window.key_up("enter", cx));
        assert_eq!(searches, [0, 1, 0, 0], "the {time} time");
        assert!(played.window.told.did.borrow().is_empty(), "the {time} time: the key goes up");
    }
}

#[gpui_kit::test]
fn the_button_that_goes_on_is_at_the_right(cx: &mut TestAppContext) {
    start(cx);
    // "Back", "Delete this copy", "Answer later", and the one that goes on. The first ones are not always there.
    let all = state("look_it_over");
    assert_eq!((all.buttons.len(), &all.buttons[2].press), (4, &Press::Later));
    let mut opened = Opened::at(cx, HIGH, 100, all.clone());
    // The face of a button stands on the page's line, and the box of its focus ring goes over it.
    let on_line = |ring: f32, line: f32| (ring - line).abs() <= 1.0;
    let places = |opened: &mut Opened, buttons: &[ReviewButton]| -> Vec<Edges> {
        let controls = opened.controls();
        let place = |asks: &ReviewButton| {
            let found = controls.iter().find(|control| control.label() == Some(asks.label));
            edges(found.unwrap_or_else(|| panic!("no {}", asks.label)).bounds())
        };
        buttons.iter().map(place).collect()
    };
    for from in 0..3 {
        let buttons = all.buttons[from..].to_vec();
        opened.shows(Some(ReviewPage { buttons: buttons.clone(), ..all.clone() }));
        let [left, _, right, _] = edges(part(&mut opened.cx, "question"));
        let places = places(&mut opened, &buttons);
        let [later, goes_on] = places[places.len() - 2..] else { unreachable!() };
        assert!(on_line(goes_on[2] - 6.0, right), "{from}: {places:?} up to {right}");
        // "Answer later" is always beside it, and the others are at the other end.
        assert!((0.0..=20.0).contains(&(goes_on[0] - later[2])), "{from}: {places:?}");
        assert!(from == 2 || on_line(places[0][0] + 6.0, left), "{from}: {places:?} from {left}");
    }
}

#[gpui_kit::test]
fn the_list_stands_above_in_a_narrow_window(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent, beside) in
        [(1280.0, 100, true), (980.0, 100, true), (979.0, 100, false), (1960.0, 200, true), (1958.0, 200, false)]
    {
        let mut opened = Opened::at(cx, (width, 900.0), text_percent, state("which_subtitles"));
        let at = format!("{width} px, text at {text_percent}%");
        let list = edges(part(&mut opened.cx, "questions"));
        let question = edges(part(&mut opened.cx, "question"));
        if beside {
            assert!(list[2] <= question[0] && (list[1] - question[1]).abs() <= 1.0, "{at}: {list:?}, {question:?}");
        } else {
            assert!(list[3] <= question[1] && (list[0] - question[0]).abs() <= 1.0, "{at}: {list:?}, {question:?}");
        }
        // The question came with the page, so it is seen, whatever stands above it.
        let sign = part(&mut opened.cx, "sign");
        assert!(is_in_page(&mut opened.cx, sign), "{at}: {sign:?}");
    }
}

/// RP-R15 where the list of the questions stands above the open one. The user has seen the list, and what is new
/// begins with the sign.
#[gpui_kit::test]
fn in_a_narrow_window_a_new_question_begins_at_its_sign(cx: &mut TestAppContext) {
    start(cx);
    for (size, text_percent) in [((640.0, 480.0), 100), ((1280.0, 700.0), 200)] {
        let ring = 6.0 * text_percent as f32 / 100.0;
        let begins_at_the_sign = |opened: &mut Opened, what: &str| {
            let above = part(&mut opened.cx, "sign").top() - part(&mut opened.cx, "page").top();
            assert!((f32::from(above) - ring).abs() <= 1.0, "{what}, text at {text_percent}%: {above:?}");
        };
        let mut opened = Opened::at(cx, size, text_percent, state("which_movie"));
        begins_at_the_sign(&mut opened, "the page opens");
        press(&mut opened.cx, "end");
        let next = state("which_subtitles");
        opened.shows(Some(next.clone()));
        begins_at_the_sign(&mut opened, "the next question");
        // It stays there, and the list is seen by whoever scrolls up to it.
        press(&mut opened.cx, "home");
        opened.shows(Some(ReviewPage { number: next.number + 1, ..next.clone() }));
        assert!(opened.is_at_the_top(), "text at {text_percent}%");
        // What a press on Next led to stands right below the sign. The focus stays at the button, far below.
        while opened.at_focus().1 != text::BUTTON_NEXT {
            press(&mut opened.cx, "tab");
        }
        press(&mut opened.cx, "enter");
        let notice = state("movie_did_not_come").notice;
        assert!(matches!(&notice, Some(Notice { again: true, .. })));
        opened.shows(Some(ReviewPage { notice, ..next }));
        begins_at_the_sign(&mut opened, "a notice");
        assert_eq!(opened.at_focus().1, text::BUTTON_NEXT);
    }
    // Where all of the page is seen, it stays as it is.
    let mut opened = Opened::at(cx, (640.0, 3000.0), 100, state("which_movie"));
    assert!(opened.is_at_the_top());
    opened.shows(Some(state("which_folder")));
    assert!(opened.is_at_the_top());
    // Where the page is only a little longer than the window, it goes to its end. That is the carpet's, and the sign
    // is still not at the top.
    let content = f32::from(part(&mut opened.cx, "main").bottom());
    let mut opened = Opened::at(cx, (640.0, content - 20.0), 100, state("which_folder"));
    let [page, sign, carpet] = ["page", "sign", "carpet"].map(|name| part(&mut opened.cx, name));
    assert!(f32::from(carpet.bottom() - page.bottom()).abs() <= 1.0, "{carpet:?} in {page:?}");
    assert!(sign.top() - page.top() > px(7.0), "{sign:?} in {page:?}");
}

/// The page is hardly longer than the window, so the button that was pressed is seen from the page's top. The notice
/// moves it out of view, and the page goes to the sign all the same.
#[gpui_kit::test]
fn a_notice_begins_at_the_sign_where_the_page_nearly_fits(cx: &mut TestAppContext) {
    start(cx);
    let page = state("which_folder");
    let next = |opened: &mut Opened| {
        let found = opened.controls().into_iter().find(|control| control.label() == Some(text::BUTTON_NEXT));
        found.expect("the button that goes on").bounds()
    };
    // From the window's top to the lower edge of that button, while all of the page is seen.
    let height = f32::from(next(&mut Opened::at(cx, (640.0, 3000.0), 100, page.clone())).bottom());
    let mut opened = Opened::at(cx, (640.0, height + 10.0), 100, page.clone());
    while opened.at_focus().1 != text::BUTTON_NEXT {
        press(&mut opened.cx, "tab");
    }
    press(&mut opened.cx, "home");
    assert!(opened.is_at_the_top());
    let button = next(&mut opened);
    assert!(is_in_page(&mut opened.cx, button), "{button:?}");
    press(&mut opened.cx, "enter");
    // Many lines, so that the page is long enough to have the sign at its top.
    let notice = Some(Notice { text: "The kettle is still on. ".repeat(30), again: true });
    opened.shows(Some(ReviewPage { notice, ..page }));
    let above = part(&mut opened.cx, "sign").top() - part(&mut opened.cx, "page").top();
    assert!((f32::from(above) - 6.0).abs() <= 1.0, "{above:?}");
    assert_eq!(opened.at_focus().1, text::BUTTON_NEXT);
}

/// The page about a disc is a part of what waits for the user, and has no button of its own in the bar (RP-R2).
#[gpui_kit::test]
fn the_bar_keeps_status_lit(cx: &mut TestAppContext) {
    start(cx);
    for width in [1280.0, 700.0] {
        let mut opened = Opened::at(cx, (width, 700.0), 100, state("which_movie"));
        let in_bar = |opened: &mut Opened| -> Vec<Part> {
            let parts = read(&mut opened.cx).into_iter().filter(|[role, name, _]| {
                role == "Button" && [words::PAGE_STATUS, words::PAGE_HELP].contains(&name.as_str())
            });
            parts.collect()
        };
        let lit = |status: &str, help: &str| {
            [part_of("Button", words::PAGE_STATUS, status), part_of("Button", words::PAGE_HELP, help)]
        };
        assert!(!opened.controls().is_empty(), "the page about the disc is not there");
        assert_eq!(in_bar(&mut opened), lit(words::CURRENT_PAGE, ""), "{width} px");
        opened.click_in_the_bar(words::PAGE_HELP);
        assert_eq!(in_bar(&mut opened), lit("", words::CURRENT_PAGE), "{width} px");
    }
}

/// The app hears of it once each time, also when it asked for the page itself, and not when the page stays the same.
#[gpui_kit::test]
fn the_bar_tells_which_page_is_shown(cx: &mut TestAppContext) {
    start(cx);
    let mut opened = Opened::new(cx, (1280.0, 700.0), Skin::new(look(None), 100));
    opened.shows(Some(state("which_movie")));
    let told = opened.told.clone();
    assert_eq!(told.pages.take(), []);
    opened.click_in_the_bar(words::PAGE_STATUS);
    opened.turns_to(Page::Status);
    assert_eq!(told.pages.take(), []);
    opened.turns_to(Page::Review);
    assert_eq!(told.pages.take(), [Page::Review]);
    opened.turns_to(Page::Review);
    opened.shows(Some(state("which_folder")));
    assert_eq!(told.pages.take(), []);
    opened.click_in_the_bar(words::PAGE_HELP);
    opened.click_in_the_bar(words::PAGE_HELP);
    assert_eq!(told.pages.take(), [Page::Help]);
    opened.click_in_the_bar(words::PAGE_STATUS);
    assert_eq!(told.pages.take(), [Page::Status]);
    // As the click on a message does.
    opened.turns_to(Page::Review);
    let main = opened.main.clone();
    opened.cx.update(|window, cx| main.update(cx, |main, cx| main.lead_to("no such job", window, cx)));
    assert_eq!(told.pages.take(), [Page::Review, Page::Status]);
    assert!(told.did.borrow().is_empty());
}

/// A click on a message opens the page wherever the window is. The focus goes to its sign (RP-R14).
#[gpui_kit::test]
fn a_message_opens_the_page_from_every_other(cx: &mut TestAppContext) {
    start(cx);
    let asks = state("which_movie");
    type Before = fn(&mut Opened);
    let befores: [(&str, Before); 3] = [
        ("the status page", |_| ()),
        ("Help", |opened| opened.click_in_the_bar(words::PAGE_HELP)),
        ("another disc's page", |opened| {
            opened.shows(Some(state("which_movie_alone")));
            opened.turns_to(Page::Review);
        }),
    ];
    for (name, before) in befores {
        let mut opened = Opened::new(cx, HIGH, Skin::new(look(None), 100));
        before(&mut opened);
        press(&mut opened.cx, "tab");
        // The app turns the page and gives it what stands on it in one go.
        let clicks = |opened: &mut Opened| {
            let (main, asks) = (opened.main.clone(), asks.clone());
            opened.cx.update(|window, cx| {
                main.update(cx, |main, cx| {
                    main.show_page(Page::Review, window, cx);
                    main.show_review(Some(asks), cx);
                });
            });
            draw(&mut opened.cx);
        };
        clicks(&mut opened);
        assert_eq!(opened.focus(), part_of("Group", &asks.reads, ""), "{name}");
        assert!(opened.is_at_the_top(), "{name}");
        // Another click on it changes nothing for somebody who is at an answer.
        opened.click("The Kettles");
        opened.told.pages.take();
        clicks(&mut opened);
        assert_eq!(opened.at_focus(), ("RadioButton".to_owned(), "The Kettles".to_owned()), "{name}");
        assert_eq!(opened.told.pages.take(), [], "{name}");
    }
}

/// There was no window when the message was clicked.
#[gpui_kit::test]
async fn a_window_that_was_just_made_opens_at_the_page_about_a_disc(cx: &mut TestAppContext) {
    start(cx);
    cx.set_global(Skin::new(look(None), 100));
    let opened = cx.update(|cx| open_window(status(), |_| (), |_| (), |_| (), cx)).await;
    let (window, main) = opened.expect("the window opens");
    let mut cx = VisualTestContext::from_window(window, cx);
    let asks = state("which_movie");
    let page = asks.clone();
    cx.update(|window, cx| {
        main.update(cx, |main, cx| {
            main.show_page(Page::Review, window, cx);
            main.show_review(Some(page), cx);
        });
    });
    draw(&mut cx);
    assert_eq!(has_focus(&mut cx), part_of("Group", &asks.reads, ""));
}

/// The click on a message can come when its job is gone. What had the focus is gone with the page about the disc then.
#[gpui_kit::test]
fn a_message_without_its_job_leads_to_the_sign(cx: &mut TestAppContext) {
    start(cx);
    let mut opened = Opened::at(cx, HIGH, 100, state("which_movie"));
    let clicks = |opened: &mut Opened| {
        let main = opened.main.clone();
        opened.cx.update(|window, cx| main.update(cx, |main, cx| main.lead_to("no such job", window, cx)));
        draw(&mut opened.cx);
    };
    press(&mut opened.cx, "tab");
    assert_ne!(opened.at_focus().0, "Group");
    clicks(&mut opened);
    assert_eq!(opened.focus(), part_of("Group", &status().sign.title, ""));
    // On the status page itself it stays where it is.
    press(&mut opened.cx, "tab");
    let before = opened.focus();
    assert_ne!(before[0], "Group");
    clicks(&mut opened);
    assert_eq!(opened.focus(), before);
}

/// Where the Tab key stops on this page: every button that can be pressed, every text field, and of a list of answers
/// the one that is chosen or else the first.
fn stops(page: &ReviewPage) -> Vec<String> {
    let off = page.buttons.iter().filter(|asks| asks.waits || asks.is_off);
    let mut off: Vec<&str> = off.map(|asks| asks.label).collect();
    // How many answers of each list stand before that one.
    let mut lists = Vec::new();
    if let Body::Question(asked) = &page.body {
        let lists_of_answers = groups(asked).map(|group| &group.answers).filter(|answers| !answers.is_empty());
        lists.extend(lists_of_answers.map(|answers| answers.iter().position(|answer| answer.chosen).unwrap_or(0)));
        let waits = asked.search.as_ref().is_some_and(|search| search.waits || !page.sign.lit);
        off.extend(waits.then_some(text::BUTTON_SEARCH));
    }
    let mut lists = lists.into_iter();
    let mut before = None;
    let stops = told_of(page).into_iter().filter(|[role, name, _]| match role.as_str() {
        "Button" | "TextInput" => !off.contains(&name.as_str()),
        "RadioGroup" => {
            before = lists.next();
            false
        }
        "RadioButton" => {
            let is_stop = before == Some(0);
            before = before.and_then(|before: usize| before.checked_sub(1));
            is_stop
        }
        _ => false,
    });
    stops.map(|[_, name, _]| name).collect()
}

/// The page with this many tracks. The made-up disc has fewer, so its last one is there several times, each with a
/// field of its own.
fn with_tracks(mut page: ReviewPage, count: usize) -> ReviewPage {
    let Body::Question(asked) = &mut page.body else { panic!("no question") };
    let open = asked.open.len();
    let folded = &mut asked.folded.as_mut().expect("the other tracks").groups;
    let last = folded.last().expect("another track").clone();
    let more = (open + folded.len()..count).map(|at| Group { field: format!("{} {at}", last.field), ..last.clone() });
    folded.extend(more.collect::<Vec<_>>());
    page
}

/// In the smallest window at 200%, where every control is out of view at some time.
#[gpui_kit::test]
fn a_disc_with_thirty_tracks_can_be_walked_through(cx: &mut TestAppContext) {
    start(cx);
    let others = ["which_movie", "searching", "which_version", "path_copied", "look_it_over", "replace"];
    for name in ["many_tracks_unfolded", "no_connection"].into_iter().chain(others) {
        let mut page = state(name);
        if name == "many_tracks_unfolded" {
            page = with_tracks(page, 30);
        }
        let stops = stops(&page);
        if let Body::Question(asked) = &page.body {
            // Of every track that is shown, "Play" and one of its answers are among the stops, in this order.
            let mut left = stops.iter();
            for group in groups(asked) {
                let play = group.play.iter().map(|play| &play.label);
                let answer = group.answers.iter().find(|answer| answer.chosen).or(group.answers.first());
                for part in play.chain(answer.map(|answer| &answer.head)) {
                    assert!(left.any(|stop| stop == part), "{name}: {}, {part}", group.name);
                }
            }
            let plays = groups(asked).filter(|group| group.play.is_some()).count();
            assert!(name != "many_tracks_unfolded" || plays == 30, "{plays}");
        }
        let mut opened = Opened::at(cx, (640.0, 480.0), 200, page);
        opened.cx.update(|window, cx| window.blur(cx));
        let pages = [words::PAGE_STATUS, words::PAGE_HELP];
        for expected in pages.into_iter().chain(stops.iter().map(String::as_str)).chain(pages) {
            press(&mut opened.cx, "tab");
            let (role, at) = opened.at_focus();
            assert_eq!(at, expected, "{name}");
            let place = if role == "TextInput" {
                opened.field_at_focus()
            } else {
                let of_role = |role| opened.cx.update(|window, _| window.find_all_by_role(role));
                let mut all = [Role::Button, Role::RadioButton].map(of_role).into_iter().flatten();
                let focused = all.find(|control| control.focused() == Some(true));
                edges(focused.unwrap_or_else(|| panic!("{name}: {expected} is no control")).bounds())
            };
            // An answer with much to say can be higher than this window. Its beginning is seen then.
            let [_, top, _, bottom] = edges(part(&mut opened.cx, "page"));
            let end = if place[3] - place[1] <= bottom - top { place[3] } else { place[1] };
            assert!(place[1] >= top - 1.0 && end <= bottom + 1.0, "{name}: {expected} at {place:?}");
        }
        assert!(opened.told.did.borrow().is_empty(), "{name}");
    }
}

/// GPUI draws the window again when the page says that it has changed.
#[gpui_kit::test]
fn nothing_is_drawn_for_an_equal_page(cx: &mut TestAppContext) {
    start(cx);
    let mut opened = Opened::at(cx, (1280.0, 700.0), 100, state("which_sound"));
    let changes = Rc::new(Cell::new(0));
    let counts = changes.clone();
    let main = opened.main.clone();
    opened.cx.update(|_, cx| cx.observe(&main, move |_, _| counts.set(counts.get() + 1)).detach());
    let shows = |opened: &mut Opened, name: &str| {
        main.update(&mut opened.cx, |main, cx| main.show_review(Some(state(name)), cx));
        opened.cx.run_until_parked();
        changes.take()
    };
    for (name, expected) in [("which_sound", 0), ("which_subtitles", 1), ("which_subtitles", 0), ("which_sound", 1)] {
        assert_eq!(shows(&mut opened, name), expected, "{name}");
    }
    // Nobody sees it while the window shows another page.
    opened.turns_to(Page::Status);
    opened.cx.run_until_parked();
    changes.take();
    assert_eq!(shows(&mut opened, "which_subtitles"), 0);
}

/// The picture of a path that was copied counts on these stops.
#[gpui_kit::test]
fn after_the_sign_the_keyboard_comes_to_the_first_track(cx: &mut TestAppContext) {
    start(cx);
    for size in [HIGH, (320.0, 910.0)] {
        let mut opened = Opened::at(cx, size, 100, state("path_copied"));
        assert_eq!(opened.at_focus().0, "Group");
        for (role, name) in [
            ("Button", text::PLAY_MOVIE),
            ("Button", text::BUTTON_COPY),
            ("Button", text::BUTTON_SHOW_IN_FOLDER),
            ("RadioButton", "Keep it as the usual subtitles."),
        ] {
            press(&mut opened.cx, "tab");
            assert_eq!(opened.at_focus(), (role.to_owned(), name.to_owned()), "{size:?}");
        }
        // All that belongs to "Play" is seen with that answer.
        let play = ElementId::from("play t01-00801 sub 9");
        let of_play = opened.seen().into_iter().filter(|shown| shown.path().contains(&play));
        let said: Vec<_> = of_play.map(|shown| (shown.text().to_owned(), shown.bounds())).collect();
        assert!(said.iter().any(|(text, _)| text == text::COPIED), "{said:?}");
        for (text, bounds) in said {
            assert!(is_in_page(&mut opened.cx, bounds), "{size:?}: {text}");
        }
    }
}

#[gpui_kit::test]
fn the_second_question_starts_at_the_safe_button(cx: &mut TestAppContext) {
    start(cx);
    for (name, safe) in [
        ("replace", text::BUTTON_GO_BACK),
        ("delete", text::BUTTON_KEEP),
        ("delete_not_known_yet", text::BUTTON_KEEP),
    ] {
        let page = state(name);
        let Body::Sure(sure) = &page.body else { panic!("{name} is no second question") };
        let mut opened = Opened::at(cx, (1280.0, 700.0), 100, page.clone());
        assert_eq!(opened.focus(), button(safe), "{name}");
        // Whoever hears of the button hears the question, too: it is the name of the group around the two.
        let around = part_of("Group", &sure.question, &sure.said.join(" "));
        assert!(read(&mut opened.cx).contains(&around), "{name}");
        press(&mut opened.cx, "enter");
        let presses = [Did::Pressed { page: page.number, press: Press::Sure(false) }];
        assert!(*opened.told.did.borrow() == presses, "{name}");
        // The other one stands before it, and can be pressed. How much room a deletion frees may not be known yet. The
        // sentence says nothing of it then, and nobody has to wait for it.
        press(&mut opened.cx, "shift-tab");
        assert_eq!(opened.focus(), button(sure.yes), "{name}");
        press(&mut opened.cx, "enter");
        let last = opened.told.did.borrow().last().cloned();
        assert!(last == Some(Did::Pressed { page: page.number, press: Press::Sure(true) }), "{name}");
    }
}

/// Each of these is said once: by the line that a screen reader is told of by itself. What the page has at that place
/// is not said as well.
#[gpui_kit::test]
fn what_happened_is_said_by_itself_and_once(cx: &mut TestAppContext) {
    start(cx);
    // A search that found nothing. The sentence is the field's description too, for whoever comes there later.
    let mut played = Played::new(cx, HIGH, Rehearsal::of_a_whole_movie());
    assert_eq!(played.window.said(), "");
    played.go("tab", "TextInput", text::SEARCH_FIELD);
    played.types("lighthouse");
    played.press("enter");
    let nothing = filled(text::FOUND_NOTHING, &[("text", "lighthouse")]);
    assert_eq!((played.window.said(), played.window.about(text::SEARCH_FIELD)), (nothing.clone(), nothing));
    played.types("s");
    assert_eq!(played.window.said(), "");

    // An answer that is missing. As long as that is said, the group does not have it as its description.
    played.click(text::BUTTON_NEXT);
    let question = "Which folder should it go in?";
    for time in ["first", "second"] {
        played.click(text::BUTTON_NEXT);
        let Body::Question(asked) = played.page().body else { panic!("no question") };
        let problem = asked.open[0].problem.clone().expect("what is missing");
        assert_eq!((played.window.said(), played.window.about(question)), (problem.clone(), String::new()), "{time}");
        // It has none then, and not an empty one.
        assert!(aria(&mut played.window.cx, "Group", question)["description"].is_null(), "{time}");
        press(&mut played.window.cx, "shift-tab");
        assert_eq!((played.window.said(), played.window.about(question)), (String::new(), problem), "{time}");
    }
    played.click("Use \"Seven Quiet Kettles\".");
    assert_eq!((played.window.said(), played.window.about(question)), (String::new(), String::new()));

    // Which movie it is, where there is none to pick from. The sentence stands at the search, and it is the same there.
    let mut played = Played::new(cx, HIGH, Rehearsal::of("no-name"));
    let lacks = text::SEARCH_FOR_IT.to_owned();
    for time in ["first", "second"] {
        played.click(text::BUTTON_NEXT);
        let said = (played.window.said(), played.window.about(text::SEARCH_FIELD));
        assert_eq!(said, (lacks.clone(), String::new()), "{time}");
        press(&mut played.window.cx, "shift-tab");
        let said = (played.window.said(), played.window.about(text::SEARCH_FIELD));
        assert_eq!(said, (String::new(), lacks.clone()), "{time}");
    }

    // The engine goes away and comes back. The sentence stands on the page as long as that lasts.
    let mut opened = Opened::at(cx, HIGH, 100, state("which_subtitles"));
    let cut_off = ReviewPage { job: "which_subtitles".to_owned(), ..state("no_connection") };
    let notice = cut_off.notice.clone().expect("what happened").text;
    opened.shows(Some(cut_off.clone()));
    assert_eq!(opened.said(), notice);
    opened.shows(Some(ReviewPage { notice: None, ..cut_off }));
    assert_eq!(opened.said(), "");
}

/// RP-R14. Without a movie to pick from the search is what answers the question. The page goes to it from the button
/// that was pressed, with the sentence that stands there.
#[gpui_kit::test]
fn without_a_list_next_leads_to_the_search(cx: &mut TestAppContext) {
    start(cx);
    let search = || ("TextInput".to_owned(), text::SEARCH_FIELD.to_owned());
    for size in [(1280.0, 480.0), (320.0, 480.0)] {
        let mut played = Played::new(cx, size, Rehearsal::of("no-name"));
        // No empty list stands before it. The picture of it counts on this stop.
        press(&mut played.window.cx, "tab");
        assert_eq!(played.window.at_focus(), search(), "{size:?}");
        played.go("tab", "Button", text::BUTTON_NEXT);
        played.press("enter");
        assert_eq!(played.window.at_focus(), search(), "{size:?}");
        draw(&mut played.window.cx);
        let mut seen = played.window.seen();
        seen.retain(|shown| shown.text() == text::SEARCH_FOR_IT);
        assert_eq!(seen.len(), 1, "{size:?}: {seen:?}");
        let sentence = seen[0].bounds();
        assert!(is_in_page(&mut played.window.cx, sentence), "{size:?}: {sentence:?}");
    }
}

/// RP-R15. What was typed or chosen does not move the page.
#[gpui_kit::test]
fn a_new_question_begins_at_its_top(cx: &mut TestAppContext) {
    start(cx);
    let mut played = Played::new(cx, (1280.0, 480.0), Rehearsal::of_a_whole_movie());
    assert!(played.window.is_at_the_top());
    played.go("tab", "Button", text::BUTTON_NEXT);
    assert!(!played.window.is_at_the_top());
    let place = part(&mut played.window.cx, "main");
    played.follows();
    assert_eq!(part(&mut played.window.cx, "main"), place);
    played.press("enter");
    played.is_at_the_sign();
    assert!(played.window.is_at_the_top());
}

fn hsla(Rgb(red, green, blue): Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, red, green, blue])).into()
}

#[gpui_kit::test]
fn two_tracks_stand_beside_each_other_where_there_is_room(cx: &mut TestAppContext) {
    start(cx);
    // The sign has this ground, too, and below it only the cards do.
    let card = hsla(look(None).palette.card);
    for (width, beside) in [(1280.0, true), (1150.0, true), (1149.0, false), (640.0, false)] {
        let mut opened = Opened::at(cx, (width, 3000.0), 100, state("which_subtitles"));
        let sign = edges(part(&mut opened.cx, "sign"));
        // GPUI paints what has round corners in several pieces, and each piece has the bounds of the whole.
        let mut cards: Vec<Edges> = Vec::new();
        opened.cx.update(|window, _| {
            let scale = window.scale_factor();
            for quad in window.painted_quads().into_iter().filter(|quad| quad.background.as_solid() == Some(card)) {
                let bounds = quad.bounds;
                let place = [bounds.left().0, bounds.top().0, bounds.right().0, bounds.bottom().0];
                let place = place.map(|edge| edge / scale);
                if place[1] >= sign[3] && !cards.contains(&place) {
                    cards.push(place);
                }
            }
        });
        assert_eq!(cards.len(), 2, "{width} px: {cards:?}");
        let [one, other] = [cards[0], cards[1]];
        if beside {
            // They are equally wide and equally high.
            let same = |one: f32, other: f32| (one - other).abs() <= 1.0;
            assert!(one[2] < other[0] && same(one[1], other[1]) && same(one[3], other[3]), "{width} px: {cards:?}");
            assert!(same(one[2] - one[0], other[2] - other[0]), "{width} px: {cards:?}");
        } else {
            assert!(one[3] < other[1] && one[0] == other[0] && one[2] == other[2], "{width} px: {cards:?}");
        }
    }
}

/// The window can turn to the page before the disc's questions are there, and the page can lose its disc.
#[gpui_kit::test]
fn without_a_disc_the_page_is_empty(cx: &mut TestAppContext) {
    start(cx);
    let mut opened = Opened::new(cx, (1280.0, 700.0), Skin::new(look(None), 100));
    opened.turns_to(Page::Review);
    assert!(opened.controls().is_empty() && opened.seen().is_empty());
    let page = state("which_movie");
    opened.shows(Some(page.clone()));
    assert_eq!(opened.focus(), part_of("Group", &page.reads, ""));
    opened.shows(None);
    assert!(opened.controls().is_empty() && opened.seen().is_empty());
}

/// At rest, so without what the mouse and the focus change. The parts are looked at one by one in `tests/parts.rs`.
#[gpui_kit::test]
fn a_contrast_theme_has_only_its_own_colors(cx: &mut TestAppContext) {
    start(cx);
    let look = theme::contrast_look();
    let palette = look.palette;
    let its_own = [palette.black, palette.text, palette.teal, palette.hover, palette.ink, palette.disabled].map(hsla);
    let mut opened = Opened::new(cx, (1280.0, 2000.0), Skin::new(look, 100));
    opened.turns_to(Page::Review);
    for name in ["which_movie", "which_subtitles", "path_copied", "something_missing", "delete", "no_connection"] {
        opened.shows(Some(state(name)));
        opened.cx.update(|window, cx| window.blur(cx));
        draw(&mut opened.cx);
        let found: Vec<Hsla> = opened.cx.update(|window, _| {
            let colors = window.painted_quads().into_iter().flat_map(|quad| {
                let edge = (quad.border_widths.top.0 > 0.0).then_some(quad.border_color);
                [quad.background.as_solid(), edge].into_iter().flatten()
            });
            colors.filter(|color| color.a > 0.0).collect()
        });
        assert!(!found.is_empty() && found.iter().all(|color| its_own.contains(color)), "{name}: {found:?}");
        assert!(!opened.seen().is_empty(), "{name}");
    }
}
