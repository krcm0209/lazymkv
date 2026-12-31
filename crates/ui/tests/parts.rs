//! The parts that the pages with questions are put together from, in GPUI's test window: a text field, a list of
//! answers and a list of steps, which more than one page has, and the review page's own parts. The parts hold nothing
//! themselves, so a test holds what a page would, in `Held`. The test window sets text in a font of its own, 0.6 of its
//! size wide for each letter, which is wider than the app's fonts are.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::Value;
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Div, ElementId, Entity, FocusHandle, Focusable as _, Hsla,
    InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, Point, Role, Stateful,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, rems,
};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::review::{
    self, AnswerLine, Block, Folded, Group, Lacks, Last, PlayLine, Press, QuestionId, Row, TextLine,
};
use lazymkv_app_model::samples::samples;
use lazymkv_app_model::words::{filled, review as words};
use lazymkv_ui::parts::{
    Around, ButtonKind, ListedStep, Shown, answers, blocks, button, field, folded, group, new_field, paragraph,
    play_line, step_list,
};
use lazymkv_ui::{MainPage, Skin};

#[path = "support/theme.rs"]
mod theme;
#[path = "support/window.rs"]
mod window;

use window::{Drawing, draw, heard, hsla, open, part, press, start};

/// What a page holds for a list: which answers are chosen, what the list has told of so far, to which steps the user
/// went, and what has the focus when an answer or a step has it. For the review page's own parts: what was pressed, and
/// what has the focus when a control has it, by its part and what it does.
#[derive(Default)]
struct Held {
    chosen: RefCell<Vec<String>>,
    told: RefCell<Vec<(String, bool)>>,
    gone: RefCell<Vec<usize>>,
    focus: RefCell<BTreeMap<&'static str, FocusHandle>>,
    pressed: RefCell<Vec<Press>>,
    places: RefCell<Vec<(String, Press, FocusHandle)>>,
}

impl Held {
    /// The focus of the answer or the step that this stands for, the same one in each drawing.
    fn focus_of(&self, which: &'static str, cx: &mut App) -> FocusHandle {
        self.focus.borrow_mut().entry(which).or_insert_with(|| cx.focus_handle()).clone()
    }

    /// The focus of the control that does `press` in this part, the same one in each drawing.
    fn place(&self, part: &str, press: &Press, cx: &App) -> FocusHandle {
        let mut places = self.places.borrow_mut();
        if let Some((.., focus)) = places.iter().find(|(other, does, _)| other == part && does == press) {
            return focus.clone();
        }
        let focus = cx.focus_handle();
        places.push((part.to_owned(), press.clone(), focus.clone()));
        focus
    }

    /// What the list told since the last time that this was asked.
    fn told(&self) -> Vec<(String, bool)> {
        self.told.take()
    }
}

/// As [`Held::told`] has it.
fn told_of(value: &str, chosen: bool) -> Vec<(String, bool)> {
    vec![(value.to_owned(), chosen)]
}

const QUESTION: &str = "First track";

/// The answers of the tests: the value, what happens, a line below it, and a mark.
type Answer = (&'static str, &'static str, Option<&'static str>, Option<&'static str>);
const ANSWERS: [Answer; 3] = [
    ("usual", "Keep it as the usual subtitles.", Some("It has what the actors say."), Some("Our guess")),
    ("hearing", "Keep it for the deaf and hard of hearing.", None, None),
    ("out", "Leave it out.", Some("It is a commentary."), None),
];

/// These answers as a list, of which `held` has what is chosen.
fn list(
    id: &'static str,
    question: &str,
    several: bool,
    answers_of: &[Answer],
    held: &Rc<Held>,
    drawing: &mut Drawing,
) -> Stateful<Div> {
    let shown: Vec<Shown> = answers_of
        .iter()
        .map(|&(value, head, below, mark)| Shown {
            value: value.into(),
            head: head.into(),
            below: below.map(Into::into),
            mark: mark.map(Into::into),
            chosen: held.chosen.borrow().iter().any(|chosen| chosen == value),
            focus: held.focus_of(value, drawing.cx),
        })
        .collect();
    let held = held.clone();
    answers(id, question, several, &shown, drawing.in_view, &drawing.skin, move |value, chosen, window, _| {
        held.told.borrow_mut().push((value.to_owned(), chosen));
        let mut now = held.chosen.borrow_mut();
        now.retain(|other| several && other != value);
        if chosen {
            now.push(value.to_owned());
        }
        window.refresh();
    })
}

/// The list of the tests alone in a window, and what the test holds for it.
fn open_list(cx: &mut TestAppContext, several: bool) -> (Rc<Held>, VisualTestContext) {
    let held = Rc::new(Held::default());
    let holds = held.clone();
    let cx = open(cx, (600.0, 600.0), Skin::new(look(None), 100), |_, _| {
        move |now: &mut Drawing| list("answers", QUESTION, several, &ANSWERS, &holds, now).into_any_element()
    });
    (held, cx)
}

/// All controls of this role, from the top to the bottom.
fn controls(cx: &mut VisualTestContext, role: Role) -> Vec<ElementSnapshot> {
    cx.update(|window, _| window.find_all_by_role(role))
}

/// Of each answer whether it has the focus, and whether it is chosen.
fn states(cx: &mut VisualTestContext, role: Role) -> Vec<(bool, bool)> {
    let state = |answer: &ElementSnapshot| {
        let chosen = answer.checked().unwrap_or_else(|| panic!("nothing says whether it is chosen: {answer:?}"));
        (answer.focused() == Some(true), chosen)
    };
    controls(cx, role).iter().map(state).collect()
}

/// The parts that a screen reader is given in this role.
fn in_role<'a>(heard: &'a Value, role: &str) -> Vec<&'a Value> {
    let parts = heard.as_object().expect("the parts by their ids");
    parts.values().filter(|part| part["aria"]["role"] == role).collect()
}

/// The part with this name that a screen reader is given in this role. There is no second one.
fn named<'a>(heard: &'a Value, role: &str, name: &str) -> &'a Value {
    let mut found = in_role(heard, role);
    found.retain(|part| part["aria"]["label"] == name);
    assert_eq!(found.len(), 1, "{role} {name} in {heard}");
    found[0]
}

/// Whether a screen reader can press this part.
fn can_be_pressed(part: &Value) -> bool {
    part["aria"]["on_action"].as_array().is_some_and(|actions| actions.iter().any(|action| action == "Click"))
}

fn click(cx: &mut VisualTestContext, place: Point<Pixels>) {
    cx.update(|window, cx| {
        window.pointer_move(place, None, cx);
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
    });
    draw(cx);
}

const LABEL: &str = "Name of the movie";
const ABOUT: &str = "You find it on the disc's box.";
const PROBLEM: &str = "No movie has this name.";

#[gpui_kit::test]
fn a_field_has_a_role_and_a_name(cx: &mut TestAppContext) {
    start(cx);
    for (hidden, role) in [(false, "TextInput"), (true, "PasswordInput")] {
        let mut made = None;
        let mut cx = open(cx, (600.0, 400.0), Skin::new(look(None), 100), |window, cx| {
            let state = new_field(LABEL, hidden, window, cx);
            made = Some(state.clone());
            move |now: &mut Drawing| {
                let problem = paragraph("problem", PROBLEM).into_any_element();
                let field = field(&state, LABEL, Some(ABOUT), vec![problem], Vec::new(), &now.skin);
                // Of the hidden one the page says the problem in place of what the field is about.
                if hidden { field.aria_description(PROBLEM).into_any_element() } else { field.into_any_element() }
            }
        });
        let state = made.expect("the field");
        press(&mut cx, "tab");
        cx.update(|window, cx| window.input("marmalade", cx));
        draw(&mut cx);
        // It is the control that has the focus, and what is typed goes into it.
        assert_eq!(cx.update(|_, cx| state.read(cx).value()), "marmalade", "{role}");
        let heard = heard(&mut cx);
        let aria = &named(&heard, role, LABEL)["aria"];
        assert_eq!(aria["value"].as_str(), (!hidden).then_some("marmalade"), "{role}: {aria}");
        assert_eq!(heard.to_string().contains("marmalade"), !hidden, "{heard}");
        // The kit gives its field no description, so the group around it has that. It is read when the focus comes in.
        let said = if hidden { PROBLEM } else { ABOUT };
        assert_eq!(named(&heard, "Group", LABEL)["aria"]["description"], said, "{role}");
        // Both are there to be read, too.
        let labels = in_role(&heard, "Label");
        for text in [ABOUT, PROBLEM] {
            let is_read = |label: &&Value| label["aria"]["value"] == text || label["aria"]["label"] == text;
            assert!(labels.iter().any(is_read), "{text} in {heard}");
        }
    }
}

/// The status page, below a part that has a place of its own above it. No page has one of the parts yet, so this is
/// how the page's own rule for the keys meets them.
fn above_the_page<S: Fn(&mut Drawing) -> AnyElement + 'static>(
    cx: &mut TestAppContext,
    make: impl FnOnce(&mut Window, &mut App) -> S,
) -> VisualTestContext {
    let mut cx = open(cx, (700.0, 700.0), Skin::new(look(None), 100), |window, cx| {
        let upper = make(window, cx);
        let (_, status) = samples().into_iter().find(|(name, _)| *name == "set_up_open").expect("the made-up state");
        let page = cx.new(|cx| MainPage::new(status, |_| (), |_| (), |_| (), window, cx));
        move |now: &mut Drawing| {
            let below = div().flex_1().min_h_0().child(page.clone());
            div().size_full().flex().flex_col().child(upper(now)).child(below).into_any_element()
        }
    });
    // A little down, so that every key has somewhere to go.
    let before = place(&mut cx);
    press(&mut cx, "down");
    press(&mut cx, "down");
    assert!(place(&mut cx) < before);
    cx
}

/// How far the page is scrolled: where its upper end is.
fn place(cx: &mut VisualTestContext) -> Pixels {
    part(cx, "main").top()
}

/// Each of these in a page that is scrolled by two lines goes to another place than the one before it.
const SCROLL_KEYS: [&str; 6] = ["up", "down", "end", "home", "pagedown", "pageup"];

#[gpui_kit::test]
fn typing_does_not_scroll_the_page(cx: &mut TestAppContext) {
    start(cx);
    let mut made = None;
    let mut cx = above_the_page(cx, |window, cx| {
        let state = new_field(LABEL, false, window, cx);
        made = Some(state.clone());
        move |now: &mut Drawing| field(&state, LABEL, None, Vec::new(), Vec::new(), &now.skin).into_any_element()
    });
    let state = made.expect("the field");
    let before = place(&mut cx);
    cx.update(|window, cx| state.focus_handle(cx).focus(window, cx));
    draw(&mut cx);
    for key in SCROLL_KEYS.into_iter().chain(["left", "right", "space"]) {
        press(&mut cx, key);
        assert_eq!(place(&mut cx), before, "{key}");
    }
    assert_eq!(cx.update(|_, cx| state.read(cx).value()), " ");
    cx.update(|window, cx| window.blur(cx));
    draw(&mut cx);
    for key in SCROLL_KEYS {
        let before = place(&mut cx);
        press(&mut cx, key);
        assert_ne!(place(&mut cx), before, "{key}");
    }
    // It presses the button that has the focus, and has never been a key that scrolls.
    let before = place(&mut cx);
    press(&mut cx, "space");
    assert_eq!(place(&mut cx), before);
}

/// What a list takes is not the page's as well. All other keys are.
#[gpui_kit::test]
fn a_key_that_the_answers_take_does_not_scroll_the_page(cx: &mut TestAppContext) {
    start(cx);
    let taken: [(bool, Role, &[&str]); 2] = [
        (false, Role::RadioButton, &["down", "up", "right", "left", "space"]),
        // Check boxes have no use for the arrows.
        (true, Role::CheckBox, &["space"]),
    ];
    for (several, role, keys) in taken {
        let held = Rc::new(Held::default());
        let holds = held.clone();
        let mut cx = above_the_page(cx, |_, _| {
            move |now: &mut Drawing| list("answers", QUESTION, several, &ANSWERS, &holds, now).into_any_element()
        });
        press(&mut cx, "tab");
        let before = place(&mut cx);
        for key in keys {
            press(&mut cx, key);
            assert_eq!(held.told().len(), 1, "{key}");
            assert_eq!(place(&mut cx), before, "{key}");
        }
        assert!(states(&mut cx, role).iter().any(|(focused, _)| *focused));
        press(&mut cx, if several { "down" } else { "end" });
        assert_ne!(place(&mut cx), before);
        assert!(held.told().is_empty());
    }
}

#[gpui_kit::test]
fn nothing_is_chosen_until_somebody_chooses(cx: &mut TestAppContext) {
    start(cx);
    let only = |at: usize| [0, 1, 2].map(|answer| (answer == at, answer == at));
    for key in ["down", "right", "up", "left", "space"] {
        let (held, mut cx) = open_list(cx, false);
        assert_eq!(states(&mut cx, Role::RadioButton), [(false, false); 3], "{key}");
        press(&mut cx, "tab");
        assert_eq!(states(&mut cx, Role::RadioButton), [(true, false), (false, false), (false, false)], "{key}");
        assert!(held.told().is_empty(), "{key}");
        press(&mut cx, key);
        assert_eq!(held.told(), told_of("usual", true), "{key}");
        assert_eq!(states(&mut cx, Role::RadioButton), only(0), "{key}");
    }
    // From there an arrow goes on and chooses, and from an end to the other one.
    let (held, mut cx) = open_list(cx, false);
    press(&mut cx, "tab");
    for (key, at) in [("down", 0), ("down", 1), ("right", 2), ("down", 0), ("up", 2), ("left", 1)] {
        press(&mut cx, key);
        assert_eq!(held.told(), told_of(ANSWERS[at].0, true), "{key}");
        assert_eq!(states(&mut cx, Role::RadioButton), only(at), "{key}");
    }
    // The list is one stop of the Tab key, at the answer that is chosen. In this window it is the only one.
    for key in ["tab", "shift-tab"] {
        press(&mut cx, key);
        assert_eq!(states(&mut cx, Role::RadioButton), only(1), "{key}");
    }
    cx.update(|window, cx| window.blur(cx));
    press(&mut cx, "tab");
    assert_eq!(states(&mut cx, Role::RadioButton), only(1));
    assert!(held.told().is_empty());
}

/// A page can then say again what an answer means, or let the user go on with it.
#[gpui_kit::test]
fn the_chosen_answer_pressed_again_is_told(cx: &mut TestAppContext) {
    start(cx);
    let (held, mut cx) = open_list(cx, false);
    let answer = controls(&mut cx, Role::RadioButton).remove(1);
    // The whole row can be pressed, also where nothing is written.
    let end = point(answer.bounds().right() - px(12.0), answer.bounds().center().y);
    for place in [answer.bounds().center(), end] {
        click(&mut cx, place);
        assert_eq!(held.told(), told_of("hearing", true));
        assert!(states(&mut cx, Role::RadioButton)[1].1);
    }
    for key in ["space", "enter"] {
        press(&mut cx, key);
        assert_eq!(held.told(), told_of("hearing", true), "{key}");
    }
    // Two clicks in quick succession are one press.
    cx.update(|window, cx| window.double_click(ANSWERS[1].0, cx));
    assert_eq!(held.told(), told_of("hearing", true));
}

#[gpui_kit::test]
fn two_lists_on_one_page_are_two_named_groups(cx: &mut TestAppContext) {
    start(cx);
    let held = [(); 2].map(|()| Rc::new(Held::default()));
    let [first, second] = held.clone();
    let mut cx = open(cx, (600.0, 900.0), Skin::new(look(None), 100), |_, _| {
        move |now: &mut Drawing| {
            let first = list("first", "First track", false, &ANSWERS, &first, now);
            let second = list("second", "Second track", false, &ANSWERS, &second, now);
            div().child(first).child(second).into_any_element()
        }
    });
    let heard = heard(&mut cx);
    assert_eq!(in_role(&heard, "RadioGroup").len(), 2, "{heard}");
    for question in ["First track", "Second track"] {
        let group = named(&heard, "RadioGroup", question);
        let children = group["children"].as_array().unwrap_or_else(|| panic!("nothing in {question}: {heard}"));
        let children = children.iter().map(|id| &heard[id.as_str().expect("an id")]["aria"]);
        let children: Vec<_> = children.map(|answer| (&answer["role"], &answer["label"])).collect();
        assert_eq!(children.len(), ANSWERS.len(), "{question}: {children:?}");
        for ((role, name), (_, head, ..)) in children.into_iter().zip(ANSWERS) {
            assert_eq!((role.as_str(), name.as_str()), (Some("RadioButton"), Some(head)), "{question}");
        }
    }
    // What stands below an answer and at its right is said after its name.
    let described = |text: &str| {
        in_role(&heard, "RadioButton").iter().filter(|answer| answer["aria"]["description"] == text).count()
    };
    assert_eq!((described("Our guess. It has what the actors say."), described("It is a commentary.")), (2, 2));

    // Each is a stop of the Tab key, and what happens in one is nothing to the other.
    let has_focus = |cx: &mut VisualTestContext| states(cx, Role::RadioButton).iter().position(|state| state.0);
    for (key, at) in [("tab", 0), ("tab", 3), ("down", 3), ("down", 4), ("shift-tab", 0), ("tab", 4)] {
        press(&mut cx, key);
        assert_eq!(has_focus(&mut cx), Some(at), "{key}");
    }
    assert_eq!(held.each_ref().map(|held| held.told().len()), [0, 2]);
    let chosen: Vec<_> = states(&mut cx, Role::RadioButton).iter().map(|state| state.1).collect();
    assert_eq!(chosen, [false, false, false, false, true, false]);
}

#[gpui_kit::test]
fn several_answers_are_check_boxes(cx: &mut TestAppContext) {
    start(cx);
    let (held, mut cx) = open_list(cx, true);
    let heard = heard(&mut cx);
    assert_eq!(named(&heard, "Group", QUESTION)["children"].as_array().map(Vec::len), Some(3), "{heard}");
    for (_, head, ..) in ANSWERS {
        assert!(can_be_pressed(named(&heard, "CheckBox", head)), "{head}");
    }
    assert_eq!(in_role(&heard, "RadioButton").len(), 0, "{heard}");
    // The Tab key goes to each of them and chooses none.
    let chosen = |cx: &mut VisualTestContext| -> Vec<bool> {
        states(cx, Role::CheckBox).iter().map(|state| state.1).collect()
    };
    for at in [0, 1, 2] {
        press(&mut cx, "tab");
        assert_eq!(states(&mut cx, Role::CheckBox).iter().position(|state| state.0), Some(at));
    }
    assert_eq!((held.told(), chosen(&mut cx)), (Vec::new(), vec![false; 3]));
    // More than one can be chosen, and a second press takes the choice back.
    press(&mut cx, "space");
    assert_eq!((held.told(), chosen(&mut cx)), (told_of("out", true), vec![false, false, true]));
    let first = controls(&mut cx, Role::CheckBox)[0].bounds().center();
    click(&mut cx, first);
    assert_eq!((held.told(), chosen(&mut cx)), (told_of("usual", true), vec![true, false, true]));
    click(&mut cx, first);
    assert_eq!((held.told(), chosen(&mut cx)), (told_of("usual", false), vec![false, false, true]));
    // Two clicks in quick succession are one press here too.
    cx.update(|window, cx| window.double_click(ANSWERS[0].0, cx));
    draw(&mut cx);
    assert_eq!((held.told(), chosen(&mut cx)), (told_of("usual", true), vec![true, false, true]));
}

const NEW: Answer = ("signs", "Keep it for the signs in the movie.", None, None);

/// The page keeps what has the focus by what an answer stands for, and not by its place in the list.
#[gpui_kit::test]
fn the_focus_stays_with_its_answer_when_others_come_or_go(cx: &mut TestAppContext) {
    start(cx);
    for (several, role) in [(false, Role::RadioButton), (true, Role::CheckBox)] {
        let held = Rc::new(Held::default());
        let there = Rc::new(RefCell::new(ANSWERS.to_vec()));
        let (holds, shows) = (held.clone(), there.clone());
        let mut cx = open(cx, (600.0, 600.0), Skin::new(look(None), 100), |_, _| {
            move |now: &mut Drawing| {
                let answers_of = shows.borrow().clone();
                list("answers", QUESTION, several, &answers_of, &holds, now).into_any_element()
            }
        });
        let has_focus = |cx: &mut VisualTestContext| states(cx, role).iter().position(|state| state.0);
        // The page gives an answer the focus, which chooses nothing.
        cx.update(|window, cx| held.focus_of("hearing", cx).focus(window, cx));
        draw(&mut cx);
        assert_eq!((has_focus(&mut cx), held.told()), (Some(1), Vec::new()), "{role:?}");
        let [usual, hearing, out] = ANSWERS;
        for (those, at) in [(vec![NEW, usual, hearing, out], 2), (vec![hearing, out], 0), (vec![NEW, hearing], 1)] {
            *there.borrow_mut() = those;
            draw(&mut cx);
            assert_eq!(has_focus(&mut cx), Some(at), "{role:?}");
        }
        assert!(held.told().is_empty(), "{role:?}");
        // The keyboard goes on from there.
        press(&mut cx, "space");
        assert_eq!(held.told(), told_of("hearing", true), "{role:?}");
        press(&mut cx, if several { "shift-tab" } else { "up" });
        assert_eq!(has_focus(&mut cx), Some(0), "{role:?}");
        assert_eq!(held.told(), if several { Vec::new() } else { told_of("signs", true) }, "{role:?}");
    }
}

/// The steps of the tests: the name, how it is with the step, and whether the user can go to it.
type Step = (&'static str, &'static str, bool);

/// These steps as a list, of which the one at this place is shown now and those before it are done. `held` has where
/// the user went.
fn steps(shown_now: usize, steps: &[Step], held: &Rc<Held>, drawing: &mut Drawing) -> Stateful<Div> {
    let listed = steps.iter().enumerate().map(|(at, &(name, under, can_go))| {
        let (now, done, focus) = (at == shown_now, at < shown_now, held.focus_of(name, drawing.cx));
        ListedStep { name: name.into(), under: under.into(), now, done, can_go, focus }
    });
    let listed: Vec<ListedStep> = listed.collect();
    let held = held.clone();
    step_list("Questions", &listed, drawing.in_view, &drawing.skin, move |at, _, _| held.gone.borrow_mut().push(at))
}

#[gpui_kit::test]
fn a_step_that_cannot_be_opened_is_no_button(cx: &mut TestAppContext) {
    start(cx);
    // The user is at the one that is shown now, so that is no button, also where the page says that they can go to it.
    const STEPS: [Step; 4] = [
        ("Which movie?", "Answered", true),
        ("Which version?", "Answered", true),
        ("Subtitles", "Now", true),
        ("Look it over", "Next", false),
    ];
    let held = Rc::new(Held::default());
    let holds = held.clone();
    let mut cx = open(cx, (400.0, 500.0), Skin::new(look(None), 100), |_, _| {
        move |now: &mut Drawing| steps(2, &STEPS, &holds, now).into_any_element()
    });
    let heard = heard(&mut cx);
    let items = named(&heard, "List", "Questions")["children"].as_array().expect("the steps").len();
    assert_eq!((items, in_role(&heard, "ListItem").len(), in_role(&heard, "Button").len()), (4, 4, 2), "{heard}");
    for name in ["Which movie?, Answered", "Which version?, Answered"] {
        assert!(can_be_pressed(named(&heard, "Button", name)), "{name}");
    }
    // The one that is shown now is told of as that, on the element that has its name, and no other.
    for (name, selected) in [("Subtitles, Now", Some(true)), ("Look it over, Next", None)] {
        let step = named(&heard, "ListItem", name);
        assert_eq!((step["aria"]["selected"].as_bool(), can_be_pressed(step)), (selected, false), "{name}");
    }
    let selected = in_role(&heard, "ListItem").iter().filter(|step| step["aria"]["selected"] == true).count();
    assert_eq!(selected, 1, "{heard}");

    // The keyboard goes from the first to the second one and from there to the first again.
    let has_focus = |cx: &mut VisualTestContext| {
        controls(cx, Role::Button).iter().position(|button| button.focused() == Some(true))
    };
    for at in [0, 1, 0, 1] {
        press(&mut cx, "tab");
        assert_eq!(has_focus(&mut cx), Some(at));
    }
    assert!(held.gone.take().is_empty());
    // A key that is held down is one press.
    cx.update(|window, cx| {
        window.key_down("enter", false, cx);
        window.key_down("enter", true, cx);
        window.key_down("enter", true, cx);
        window.key_up("enter", cx);
    });
    assert_eq!(held.gone.take(), [1]);
    for (name, expected) in [("Which movie?", Some(0)), ("Subtitles", None), ("Look it over", None)] {
        let place = shown(&mut cx, name).bounds().center();
        click(&mut cx, place);
        assert_eq!(held.gone.take(), Vec::from_iter(expected), "{name}");
    }
    // Two clicks in quick succession are one press, too.
    cx.update(|window, cx| window.double_click(("go", 0_usize), cx));
    assert_eq!(held.gone.take(), [0]);
}

/// The texts in the window as they are at rest. What stands in a button is there twice, one exactly over the other,
/// and of the two the one for the mouse is clear.
fn seen(cx: &mut VisualTestContext) -> Vec<TextSnapshot> {
    let for_the_mouse = ElementId::from("on-hover");
    let mut seen = cx.update(|window, _| texts(window));
    seen.retain(|shown| shown.visible() && !shown.path().contains(&for_the_mouse));
    seen
}

/// What is seen of this text in the window.
fn shown(cx: &mut VisualTestContext, text: &str) -> TextSnapshot {
    let mut found = seen(cx);
    found.retain(|shown| shown.text() == text);
    assert_eq!(found.len(), 1, "{text}: {found:?}");
    found.remove(0)
}

/// Texts that need more than one line in the smallest window.
const LONG_LABEL: &str = "The name of the movie as it stands on the back of the disc's box";
const LONG_ABOUT: &str = "Also try the name that the movie has in the country it comes from";
const LONG_PROBLEM: &str = "No movie has this name, so try fewer words or the year it was made";
const LONG_BUTTON: &str = "Search again with the name that stands above this button";
const LONG_ANSWER: Answer = (
    "long",
    "Keep it for the deaf and for everybody who is hard of hearing",
    Some("It says who speaks, and it names the sounds that the movie has"),
    Some("What lazymkv thinks is the right one here"),
);
const LONG_STEP: &str = "Which of the three versions of the movie do you want to keep?";
const LONG_UNDER: &str = "Answered a moment ago, and can be changed until the end";

/// The room at each side of the page in the smallest window, in pixels at 100%.
const SIDE: f32 = 14.0;

/// Whether two boxes have more than what comes from rounding in common.
fn overlap(one: Edges, other: Edges) -> bool {
    let common = |from: usize, to: usize| one[to].min(other[to]) - one[from].max(other[from]);
    common(0, 2) > 1.0 && common(1, 3) > 1.0
}

/// The room of 320 px, at 100% and at 200%.
#[gpui_kit::test]
fn long_names_wrap(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(320.0, 100), (640.0, 200)] {
        let mut cx = open(cx, (width, 3000.0), Skin::new(look(None), text_percent), |window, cx| {
            let state = new_field(LONG_LABEL, false, window, cx);
            let held = Rc::new(Held::default());
            move |now: &mut Drawing| {
                let problem = paragraph("problem", LONG_PROBLEM).into_any_element();
                let search = button("search", ButtonKind::Second, LONG_BUTTON, &now.skin, |_, _| ());
                let (lines, beside) = (vec![problem], vec![search.into_any_element()]);
                let field = field(&state, LONG_LABEL, Some(LONG_ABOUT), lines, beside, &now.skin);
                let list = list("answers", QUESTION, false, &[LONG_ANSWER, ANSWERS[2]], &held, now);
                let listed = [(LONG_STEP, LONG_UNDER, true), (LONG_LABEL, LONG_ABOUT, false)];
                let steps = steps(1, &listed, &held, now);
                let page = div().flex().flex_col().gap(rems(1.0)).p(rems(SIDE / 16.0));
                page.child(field).child(list).child(steps).into_any_element()
            }
        });
        let factor = text_percent as f32 / 100.0;
        let seen = seen(&mut cx);
        let (_, head, below, mark) = LONG_ANSWER;
        let (below, mark) = (below.expect("a line"), mark.expect("a mark"));
        let alone = [LONG_PROBLEM, LONG_BUTTON, head, below, mark, LONG_STEP, LONG_UNDER];
        for text in alone.into_iter().chain([LONG_LABEL, LONG_ABOUT]) {
            let found: Vec<_> = seen.iter().filter(|shown| shown.text() == text).collect();
            // The label and what is about the field are the names of a step as well.
            assert_eq!(found.len(), if alone.contains(&text) { 1 } else { 2 }, "{text}: {found:?}");
            for shown in found {
                // One line is never this high, and two always are.
                assert!(shown.bounds().size.height > px(30.0 * factor), "{width} px: {shown:?}");
            }
        }
        let places: Vec<_> = seen.iter().map(|shown| edges(shown.bounds())).collect();
        for (at, &place) in places.iter().enumerate() {
            let [left, _, right, _] = place;
            assert!(left >= SIDE * factor - 1.0 && right <= width - SIDE * factor + 1.0, "{width} px: {:?}", seen[at]);
            let other = places[at + 1..].iter().position(|&other| overlap(place, other));
            assert!(other.is_none(), "{width} px: {:?} and {:?}", seen[at], other.map(|other| &seen[at + 1 + other]));
        }
        // Each control is as high as what is in it.
        let mut all = controls(&mut cx, Role::RadioButton);
        all.extend(controls(&mut cx, Role::Button));
        assert_eq!(all.len(), 4, "{all:?}");
        for (at, control) in all.iter().enumerate() {
            let bounds = edges(control.bounds());
            for (text, place) in seen.iter().zip(&places).filter(|(_, place)| overlap(bounds, **place)) {
                let inside = place[1] >= bounds[1] && place[3] <= bounds[3] && place[2] <= bounds[2];
                assert!(inside, "{width} px: {text:?} in {control:?}");
            }
            let other = all[at + 1..].iter().find(|other| overlap(bounds, edges(other.bounds())));
            assert!(other.is_none(), "{width} px: {control:?} and {other:?}");
        }
    }
}

/// The button of a field and the mark of an answer.
#[gpui_kit::test]
fn what_stands_at_the_right_goes_below_where_there_is_no_room(cx: &mut TestAppContext) {
    start(cx);
    for (width, beside) in [(1280.0, true), (320.0, false)] {
        let mut cx = open(cx, (width, 900.0), Skin::new(look(None), 100), |window, cx| {
            let state = new_field(LABEL, false, window, cx);
            let held = Rc::new(Held::default());
            move |now: &mut Drawing| {
                let search = button("search", ButtonKind::Second, "Search", &now.skin, |_, _| ()).into_any_element();
                let field = field(&state, LABEL, None, Vec::new(), vec![search], &now.skin);
                let list = list("answers", QUESTION, false, &ANSWERS, &held, now);
                div().p(px(SIDE)).child(field).child(list).into_any_element()
            }
        });
        let around = edges(part(&mut cx, "field-box"));
        let search = edges(controls(&mut cx, Role::Button).remove(0).bounds());
        let (_, head, below, mark) = ANSWERS[0];
        let [head, below, mark] =
            [Some(head), below, mark].map(|text| edges(shown(&mut cx, text.expect("a text")).bounds()));
        if beside {
            assert!(search[0] >= around[2] && (search[1] - around[1]).abs() <= 1.0, "{around:?}, {search:?}");
            assert!(mark[0] > head[2] && mark[3] < below[3], "{head:?}, {below:?}, {mark:?}");
            // At the end of the row, but for the room there and the mark's own frame, which are 20 px together.
            assert!(mark[2] > width - SIDE - 24.0, "{mark:?}");
        } else {
            assert!(search[1] >= around[3], "{around:?}, {search:?}");
            assert!(mark[1] >= below[3], "{below:?}, {mark:?}");
        }
    }
}

/// The edges of a box, from the left and the top, then the right and the bottom.
type Edges = [f32; 4];

fn edges(bounds: Bounds<Pixels>) -> Edges {
    [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()].map(f32::from)
}

/// The box that is so many pixels inside this one on each side.
fn inside([left, top, right, bottom]: Edges, by: f32) -> Edges {
    [left + by, top + by, right - by, bottom - by]
}

/// Whether there is something, and all of it is in this place.
fn are_at(found: &[Edges], place: Edges) -> bool {
    let same = |edges: &Edges| edges.iter().zip(place).all(|(edge, expected)| (edge - expected).abs() <= 1.0);
    !found.is_empty() && found.iter().all(same)
}

/// Each place once. GPUI paints what has round corners in several pieces, and each piece has the bounds of the whole.
fn each_once(places: impl Iterator<Item = Edges>) -> Vec<Edges> {
    let mut found = Vec::new();
    for place in places {
        if !found.contains(&place) {
            found.push(place);
        }
    }
    found
}

/// Where this color is a ground.
fn grounds(cx: &mut VisualTestContext, ground: Rgb) -> Vec<Edges> {
    let ground = hsla(ground);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let quads = window.painted_quads().into_iter().filter(|quad| quad.background.as_solid() == Some(ground));
        let edges = quads.map(|quad| {
            let bounds = quad.bounds;
            [bounds.left().0, bounds.top().0, bounds.right().0, bounds.bottom().0].map(|edge| edge / scale)
        });
        each_once(edges)
    })
}

/// Where this color is an edge that is so many pixels wide.
fn frames(cx: &mut VisualTestContext, edge: Rgb, wide: f32) -> Vec<Edges> {
    let edge = hsla(edge);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let quads = window.painted_quads().into_iter().filter(|quad| {
            quad.border_color == edge && (quad.border_widths.top.0 / scale - wide).abs() <= 0.5
        });
        let edges = quads.map(|quad| {
            let bounds = quad.bounds;
            [bounds.left().0, bounds.top().0, bounds.right().0, bounds.bottom().0].map(|edge| edge / scale)
        });
        each_once(edges)
    })
}

/// The colors that are seen in this box: those of the letters, and those of grounds and edges.
fn colors(cx: &mut VisualTestContext, [left, top, right, bottom]: Edges) -> [Vec<Hsla>; 2] {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let is_in = |from_left: f32, from_top: f32| {
            (left..right).contains(&(from_left / scale)) && (top..bottom).contains(&(from_top / scale))
        };
        let lines = window.painted_underlines().into_iter();
        let lines = lines.filter(|line| is_in(line.bounds.left().0, line.bounds.top().0)).map(|line| line.color);
        let quads = window.painted_quads().into_iter();
        let quads = quads.filter(|quad| is_in(quad.bounds.left().0, quad.bounds.top().0)).flat_map(|quad| {
            let edge = (quad.border_widths.top.0 > 0.0).then_some(quad.border_color);
            [quad.background.as_solid(), edge].into_iter().flatten()
        });
        let is_seen = |color: &Hsla| color.a > 0.0;
        [lines.filter(is_seen).collect(), quads.filter(is_seen).collect()]
    })
}

/// The parts, as `open_part` shows them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Field,
    /// Answers of which one can be chosen.
    One,
    /// Answers of which several can be chosen.
    Several,
    Steps,
    /// A group of the review page with everything that one can have.
    Group,
    /// A list of groups that is open.
    Folded,
    /// The end of the review page.
    Blocks,
}

const PARTS: [Part; 7] =
    [Part::Field, Part::One, Part::Several, Part::Steps, Part::Group, Part::Folded, Part::Blocks];

/// Those that only the review page has. All of their controls have the focus from it.
const REVIEW_PARTS: [Part; 3] = [Part::Group, Part::Folded, Part::Blocks];

/// One part in a window, and what the test holds for it. A press changes nothing in the part.
fn open_part(cx: &mut TestAppContext, which: Part, size: (f32, f32), skin: Skin) -> (Rc<Held>, VisualTestContext) {
    let held = Rc::new(Held::default());
    let holds = held.clone();
    let cx = open(cx, size, skin, |window, cx| {
        let state = new_field(LABEL, false, window, cx);
        move |now: &mut Drawing| {
            let part = match which {
                Part::Field => field(&state, LABEL, Some(ABOUT), Vec::new(), Vec::new(), &now.skin),
                Part::One | Part::Several => {
                    // The first one is chosen, whatever was pressed, so that both pictures are there.
                    *holds.chosen.borrow_mut() = vec![ANSWERS[0].0.to_owned()];
                    list("answers", QUESTION, which == Part::Several, &ANSWERS, &holds, now)
                }
                Part::Steps => {
                    let listed = [
                        ("Which movie?", "Answered", true),
                        ("Subtitles", "Now", true),
                        ("Look it over", "Next", true),
                    ];
                    steps(1, &listed, &holds, now)
                }
                Part::Group => with_around(&holds, now, |around| {
                    group(&everything(), Some(&state), around, presses(&holds))
                }),
                Part::Folded => with_around(&holds, now, |around| {
                    let groups = vec![Group { text: None, problem: None, ..everything() }];
                    let list = Folded { name: LONG_LIST.to_owned(), is_open: true, groups };
                    folded(&list, around, presses(&holds))
                }),
                Part::Blocks => with_around(&holds, now, |around| {
                    div().id("end").child(blocks(&the_end(), around, presses(&holds)))
                }),
            };
            div().p(rems(SIDE / 16.0)).child(part).into_any_element()
        }
    });
    (held, cx)
}

/// The roles of the part's controls, and how many of them there are.
fn roles_of(which: Part) -> (&'static [Role], usize) {
    match which {
        Part::Field => (&[Role::TextInput], 1),
        Part::One => (&[Role::RadioButton], 3),
        Part::Several => (&[Role::CheckBox], 3),
        // The step that is shown now is no button.
        Part::Steps => (&[Role::Button], 2),
        // Play, "Copy" and "Show it in its folder", three answers, "Look it up" at two of them, and two usual names.
        // The text field is left out, since it is `Part::Field`.
        Part::Group => (&[Role::Button, Role::RadioButton], 10),
        // The button that folds it, and the same but for the names.
        Part::Folded => (&[Role::Button, Role::RadioButton], 9),
        // "Change" at three rows, and the button at what is missing.
        Part::Blocks => (&[Role::Button], 4),
    }
}

/// The part's controls, from the top to the bottom and from the left to the right.
fn controls_of(cx: &mut VisualTestContext, which: Part) -> Vec<ElementSnapshot> {
    let mut all: Vec<_> = roles_of(which).0.iter().flat_map(|role| controls(cx, *role)).collect();
    let place = |control: &ElementSnapshot| {
        let [left, top, ..] = edges(control.bounds());
        (top, left)
    };
    all.sort_by(|one, other| place(one).partial_cmp(&place(other)).expect("places are numbers"));
    all
}

/// The boxes of the part's controls, each with the place of its focus ring.
fn boxes(cx: &mut VisualTestContext, which: Part) -> Vec<Edges> {
    if which == Part::Field {
        // The kit's field is only the line of text inside its box.
        return vec![edges(part(cx, "field-box"))];
    }
    controls_of(cx, which).iter().map(|control| edges(control.bounds())).collect()
}

/// The page gives the last one the focus. What is above it grows with the text and moves it down, further than the
/// window shows, so the page has to follow.
#[gpui_kit::test]
fn a_focused_answer_stays_in_view_when_the_text_grows(cx: &mut TestAppContext) {
    start(cx);
    let height = 320.0;
    for (which, last) in [(Part::One, "out"), (Part::Several, "out"), (Part::Steps, "Look it over")] {
        let (held, mut cx) = open_part(cx, which, (600.0, height), Skin::new(look(None), 100));
        cx.update(|window, cx| held.focus_of(last, cx).focus(window, cx));
        for text_percent in [100, 150, 200] {
            cx.update(|_, cx| cx.set_global(Skin::new(look(None), text_percent)));
            // The page goes there in the first one, and the second one shows it there.
            draw(&mut cx);
            draw(&mut cx);
            let all = controls_of(&mut cx, which);
            let has_focus = all.last().is_some_and(|control| control.focused() == Some(true));
            assert!(has_focus, "{which:?}, {text_percent}%: {all:?}");
            let [_, top, _, bottom] = edges(all[all.len() - 1].bounds());
            let is_seen = top >= -1.0 && bottom <= height + 1.0;
            assert!(is_seen, "{which:?}, {text_percent}%: from {top} to {bottom}");
        }
        // The page went down for it, or it would not be seen.
        let first = boxes(&mut cx, which)[0];
        assert!(first[1] < 0.0, "{which:?}: {first:?}");
    }
}

/// A window that is high enough for each of the parts, at 200% too.
const HIGH: f32 = 5000.0;

/// Made-up colors that nothing else has: the focus ring, and the ground under the mouse and of what is pressed.
const RING: Rgb = Rgb(1, 2, 3);
const HOVER: Rgb = Rgb(4, 5, 6);
const PRESSED: Rgb = Rgb(7, 8, 9);

#[gpui_kit::test]
fn each_part_keeps_the_rules(cx: &mut TestAppContext) {
    start(cx);
    for look in [look(None), theme::contrast_look()] {
        // The last two have the room of 320 px.
        for (width, text_percent) in [(1280.0, 100), (320.0, 100), (640.0, 200)] {
            for which in PARTS {
                keeps_the_rules(cx, which, width, text_percent, look);
            }
        }
    }
    for which in PARTS {
        has_only_the_colors_of_a_contrast_theme(cx, which);
    }
}

fn keeps_the_rules(cx: &mut TestAppContext, which: Part, width: f32, text_percent: u32, mut look: Look) {
    let at = format!("{which:?}, {width} px, text at {text_percent}%, decorated: {}", look.decorated);
    let factor = text_percent as f32 / 100.0;
    let palette = &mut look.palette;
    (palette.ring, palette.hover, palette.pressed) = (RING, HOVER, PRESSED);
    // Only the field's box has a frame like this, and only under the mouse.
    let edge = palette.teal;
    let (_, mut cx) = open_part(cx, which, (width, HIGH), Skin::new(look, text_percent).with_mouse());
    let controls = boxes(&mut cx, which);
    assert_eq!(controls.len(), roles_of(which).1, "{at}");
    for control in &controls {
        let [left, top, right, bottom] = *control;
        // The face of 44 px, with 3 px of ring and 3 px of room on each side. GPUI rounds each of these four to whole
        // pixels of the screen, which are half a px here, so each can lose a quarter of one.
        let least = 56.0 * factor - 4.0 * 0.25;
        assert!(right - left >= least && bottom - top >= least, "{at}: {control:?}");
        // The ring's box is in the window, so nothing cuts the ring off.
        assert!(left >= 0.0 && top >= 0.0 && right <= width, "{at}: {control:?}");
    }

    // The keyboard's focus has a ring at the outer edge of its control's box, and moves nothing.
    assert!(frames(&mut cx, RING, 3.0 * factor).is_empty(), "{at}");
    press(&mut cx, "tab");
    let rings = frames(&mut cx, RING, 3.0 * factor);
    assert!(are_at(&rings, controls[0]), "{at}: {rings:?} and {controls:?}");
    assert_eq!(boxes(&mut cx, which), controls, "{at}");

    // The mouse in the outermost corner, where the ring would be, already changes the face.
    let away = point(px(1.0), px(1.0));
    for &control in &controls {
        cx.update(|window, cx| window.blur(cx));
        let corner = point(px(control[0] + 1.0), px(control[1] + 1.0));
        let face = inside(control, 6.0 * factor);
        let under_mouse = |cx: &mut VisualTestContext| match which {
            Part::Field => frames(cx, edge, 2.0 * factor),
            _ => grounds(cx, HOVER),
        };
        let pressed = |cx: &mut VisualTestContext| match which {
            Part::Field => frames(cx, RING, 3.0 * factor),
            _ => grounds(cx, PRESSED),
        };
        draw(&mut cx);
        assert!(under_mouse(&mut cx).is_empty() && pressed(&mut cx).is_empty(), "{at}");
        cx.update(|window, cx| window.pointer_move(corner, None, cx));
        let found = under_mouse(&mut cx);
        assert!(are_at(&found, face), "{at}: {found:?} and {control:?}");
        assert!(pressed(&mut cx).is_empty(), "{at}");
        cx.update(|window, cx| window.pointer_down(corner, MouseButton::Left, cx));
        draw(&mut cx);
        let found = pressed(&mut cx);
        // A press on the field's box takes the focus into the field, so it is the ring that shows it.
        assert!(are_at(&found, if which == Part::Field { control } else { face }), "{at}: {found:?} and {control:?}");
        assert!(grounds(&mut cx, HOVER).is_empty(), "{at}");
        cx.update(|window, cx| window.pointer_up(corner, MouseButton::Left, cx));
        assert_eq!(boxes(&mut cx, which), controls, "{at}");
        cx.update(|window, cx| window.pointer_move(away, None, cx));
        assert!(under_mouse(&mut cx).is_empty() && grounds(&mut cx, PRESSED).is_empty(), "{at}");
    }
}

/// At rest and under the mouse. Letters on the theme's highlight have the color that the theme has for them.
fn has_only_the_colors_of_a_contrast_theme(cx: &mut TestAppContext, which: Part) {
    let look = theme::contrast_look();
    let palette = look.palette;
    let its_own = [palette.black, palette.text, palette.teal, palette.hover, palette.ink, palette.disabled].map(hsla);
    let (_, mut cx) = open_part(cx, which, (600.0, HIGH), Skin::new(look, 100).with_mouse());
    let controls = boxes(&mut cx, which);
    // All of the part, so with the step that is no control. Its box has a ground of its own.
    let around = |one: Edges, other: Edges| {
        [one[0].min(other[0]), one[1].min(other[1]), one[2].max(other[2]), one[3].max(other[3])]
    };
    let whole = controls.iter().copied().reduce(around).expect("a part has a control");
    let [letters, others] = colors(&mut cx, whole);
    assert!(letters.iter().chain(&others).all(|color| its_own.contains(color)), "{letters:?}, {others:?}");
    assert_eq!(letters.contains(&hsla(palette.black)), which == Part::Steps, "{letters:?}");
    for control in controls {
        let [letters, others] = colors(&mut cx, control);
        assert_eq!(letters.is_empty(), which == Part::Field, "{which:?}");
        // A button that looks like a link has only letters, and so has the one that folds a list.
        assert!(!others.is_empty() || REVIEW_PARTS.contains(&which), "{which:?}");
        assert!(letters.iter().chain(&others).all(|color| its_own.contains(color)), "{letters:?}, {others:?}");
        assert!(!others.contains(&hsla(palette.hover)) && !letters.contains(&hsla(palette.hover)), "{which:?}");

        let corner = point(px(control[0] + 1.0), px(control[1] + 1.0));
        cx.update(|window, cx| window.pointer_move(corner, None, cx));
        let [letters, others] = colors(&mut cx, control);
        assert!(letters.iter().chain(&others).all(|color| its_own.contains(color)), "{letters:?}, {others:?}");
        assert!(letters.iter().all(|color| *color == hsla(palette.ink)), "{which:?}: {letters:?}");
        cx.update(|window, cx| window.pointer_move(point(px(1.0), px(1.0)), None, cx));
    }
}

// ---- The review page's own parts ----

/// Makes a part of the review page as that page does, which keeps what has the focus.
fn with_around<T>(held: &Held, now: &Drawing, part: impl FnOnce(&Around) -> T) -> T {
    let focus = |part: &str, press: &Press| held.place(part, press, &*now.cx);
    part(&Around { in_view: now.in_view, skin: &now.skin, focus: &focus })
}

/// Takes down each press for the test.
fn presses(held: &Rc<Held>) -> impl Fn(Press, &mut Window, &mut App) + Clone + use<> {
    let held = held.clone();
    move |press, _, _| held.pressed.borrow_mut().push(press)
}

/// A window with one part of the review page, made by `draws` from a value. The test can change that value, and the
/// next drawing goes by it.
fn open_shown<T: 'static>(
    cx: &mut TestAppContext,
    size: (f32, f32),
    value: T,
    draws: impl Fn(&T, &Around, &Rc<Held>) -> Stateful<Div> + 'static,
) -> (Rc<Held>, Rc<RefCell<T>>, VisualTestContext) {
    let (held, value) = (Rc::new(Held::default()), Rc::new(RefCell::new(value)));
    let (holds, shows) = (held.clone(), value.clone());
    let cx = open(cx, size, Skin::new(look(None), 100), |_, _| {
        move |now: &mut Drawing| {
            let part = with_around(&holds, now, |around| draws(&shows.borrow(), around, &holds));
            div().p(rems(SIDE / 16.0)).child(part).into_any_element()
        }
    });
    (held, value, cx)
}

/// The same with a group that has no text field.
fn open_group(
    cx: &mut TestAppContext,
    size: (f32, f32),
    asked: Group,
) -> (Rc<Held>, Rc<RefCell<Group>>, VisualTestContext) {
    open_shown(cx, size, asked, |asked, around, held| group(asked, None, around, presses(held)))
}

/// The same with the end of the page.
fn open_end(cx: &mut TestAppContext, size: (f32, f32), end: Last) -> (Rc<Held>, Rc<RefCell<Last>>, VisualTestContext) {
    open_shown(cx, size, end, |end, around, held| div().id("end").child(blocks(end, around, presses(held))))
}

const TRACK: &str = "Subtitle track 2, English";
const KEEP: &str = "Keep it as the usual subtitles.";
const LEAVE: &str = "Leave it out.";

fn answer(word: &str, head: &str) -> AnswerLine {
    AnswerLine {
        word: word.to_owned(),
        head: head.to_owned(),
        more: None,
        guess: false,
        chosen: false,
        look_up: None,
        look_up_reads: None,
    }
}

/// A track with two answers.
fn track() -> Group {
    let more = Some("It has what the actors say.".to_owned());
    let usual = AnswerLine { more, guess: true, ..answer("usual", KEEP) };
    Group {
        field: "second".to_owned(),
        head: Some("Second track".to_owned()),
        name: TRACK.to_owned(),
        about: vec!["English, 1,410 lines".to_owned()],
        room: None,
        lines: Vec::new(),
        play: None,
        answers: vec![usual, answer("out", LEAVE)],
        text: None,
        problem: None,
    }
}

const ADDRESSES: [&str; 2] = ["https://example.org/seven-quiet-kettles", "https://example.org/kettles"];
const LOOK_UPS: [&str; 2] =
    ["Look it up: Seven Quiet Kettles, 1994, in your browser", "Look it up: Kettles, in your browser"];

/// The answer with the button that looks it up, the one at this place in [`ADDRESSES`].
fn with_look_up(answer: AnswerLine, at: usize) -> AnswerLine {
    AnswerLine { look_up: Some(ADDRESSES[at].to_owned()), look_up_reads: Some(LOOK_UPS[at].to_owned()), ..answer }
}

const VIDEO: &str = "the-video";

fn play(path: Option<&str>) -> PlayLine {
    PlayLine {
        video: VIDEO.to_owned(),
        label: words::PLAY_MOVIE.to_owned(),
        place: Some(filled(words::PLACE_OF_SUBTITLES, &[("number", "2")])),
        path: path.map(str::to_owned),
        failed: false,
        copied: false,
    }
}

const NAMES: [&str; 2] = ["Extended Cut", "Director's Cut"];

fn name_of_a_version() -> TextLine {
    TextLine { label: LABEL, text: String::new(), usual: &NAMES }
}

const LONG_LIST: &str = "4 more subtitle tracks that lazymkv is sure about, and that you can look at";

/// A group that has everything that one can have, with texts that need more than one line in the smallest window. The
/// first answer is chosen.
fn everything() -> Group {
    let (_, head, below, _) = LONG_ANSWER;
    let long = AnswerLine { more: below.map(str::to_owned), guess: true, chosen: true, ..answer("long", head) };
    Group {
        head: Some("The second one of the subtitle tracks".to_owned()),
        about: vec![LONG_ABOUT.to_owned(), "English, 1,410 lines".to_owned()],
        lines: vec!["Where are you going with that kettle at this time of the night?".to_owned(), ARABIC.to_owned()],
        play: Some(PlayLine { copied: true, ..play(Some(r"C:\Videos\Seven Quiet Kettles\Seven Quiet Kettles.mkv")) }),
        answers: vec![with_look_up(long, 0), answer("usual", KEEP), with_look_up(answer("out", LEAVE), 1)],
        text: Some(name_of_a_version()),
        problem: Some(LONG_PROBLEM.to_owned()),
        ..track()
    }
}

fn row(name: &'static str, text: &str, change: Option<QuestionId>) -> Row {
    let change = change.map(review::Step::Question);
    Row { name, text: vec![text.to_owned()], change, replaces: false, of: None }
}

const LONG_TITLE: &str = "Seven Quiet Kettles and the Lighthouse at the End of the World";

/// The end of the page: a movie with five rows, of which three can be changed, and something is missing. Two rows have
/// the same name and lead to the same question.
fn the_end() -> Last {
    let file = || Some(QuestionId::Collision(VIDEO.to_owned()));
    let mut sound = row(words::ROW_SOUND, "English, for 8 speakers. It plays first.", None);
    sound.text.push("French, for 6 speakers.".to_owned());
    let rows = vec![
        row(words::ROW_FOLDER, "Movies, Seven Quiet Kettles (1994)", None),
        row(words::ROW_VERSION, "The movie. A video of 1 h 58 min is left out.", Some(QuestionId::Titles)),
        sound,
        Row { replaces: true, ..row(words::ROW_FILE, words::IS_REPLACED, file()) },
        Row { of: Some(SHORT_ONE.to_owned()), ..row(words::ROW_FILE, "Both files are kept.", file()) },
    ];
    let under = "1994, 2 h 12 min".to_owned();
    Last {
        said: vec![words::GOES_TO_LIBRARY.to_owned()],
        blocks: vec![Block { title: LONG_TITLE.to_owned(), under, rows }],
        foot: vec![words::ANSWERS_REMEMBERED.to_owned()],
        missing: Some(Lacks {
            text: "Before that: say which folder the movie goes to.".to_owned(),
            at: Some(review::Step::Question(QuestionId::Folder)),
            folders: false,
        }),
    }
}

const SHORT_ONE: &str = "the short one";

/// The names of what is in this part in this role, however deep, in a screen reader's order.
fn names_in<'a>(heard: &'a Value, part: &'a Value, role: &str) -> Vec<&'a str> {
    let children = part["children"].as_array().into_iter().flatten();
    let children = children.map(|id| &heard[id.as_str().expect("an id")]);
    let names = children.flat_map(|child| {
        let aria = &child["aria"];
        let own = (aria["role"] == role).then(|| aria["label"].as_str().unwrap_or_default());
        own.into_iter().chain(names_in(heard, child, role))
    });
    names.collect()
}

/// Whether a screen reader can read this as a text of its own.
fn is_read(heard: &Value, text: &str) -> bool {
    in_role(heard, "Label").iter().any(|label| label["aria"]["value"] == text || label["aria"]["label"] == text)
}

/// Which one of the controls of this role has the focus.
fn has_focus(cx: &mut VisualTestContext, role: Role) -> Option<usize> {
    controls(cx, role).iter().position(|control| control.focused() == Some(true))
}

/// Presses the control of this role at this place, and gives what the page was told.
fn press_one(cx: &mut VisualTestContext, held: &Held, role: Role, at: usize) -> Vec<Press> {
    let place = controls(cx, role)[at].bounds().center();
    click(cx, place);
    held.pressed.take()
}

#[gpui_kit::test]
fn a_group_is_named_and_its_answers_are_in_it(cx: &mut TestAppContext) {
    start(cx);
    let (held, asked, mut cx) = open_group(cx, (600.0, 600.0), track());
    let first = heard(&mut cx);
    let card = named(&first, "Group", TRACK);
    assert_eq!(names_in(&first, card, "Heading"), ["Second track"], "{first}");
    assert_eq!(names_in(&first, card, "RadioGroup"), [TRACK], "{first}");
    assert_eq!(names_in(&first, card, "RadioButton"), [KEEP, LEAVE], "{first}");
    assert_eq!(names_in(&first, named(&first, "RadioGroup", TRACK), "RadioButton"), [KEEP, LEAVE], "{first}");
    assert!(is_read(&first, "English, 1,410 lines"), "{first}");
    // What lazymkv would answer is told with the answer, and is not chosen for that.
    let guess = &named(&first, "RadioButton", KEEP)["aria"]["description"];
    assert_eq!(*guess, format!("{}. It has what the actors say.", words::GUESS));
    shown(&mut cx, words::GUESS);
    let chosen = |cx: &mut VisualTestContext| -> Vec<bool> {
        states(cx, Role::RadioButton).iter().map(|state| state.1).collect()
    };
    assert_eq!(chosen(&mut cx), [false, false]);

    // A press tells the page, and which one is chosen is the page's to say.
    for (at, word) in [(1, "out"), (0, "usual")] {
        let choose = Press::Choose { field: "second".to_owned(), word: word.to_owned() };
        assert_eq!(press_one(&mut cx, &held, Role::RadioButton, at), [choose], "{word}");
        assert_eq!(chosen(&mut cx), [false, false], "{word}");
    }
    asked.borrow_mut().answers[1].chosen = true;
    draw(&mut cx);
    assert_eq!(chosen(&mut cx), [false, true]);

    // A video that nothing can be answered about has a name all the same, and no list without anything in it.
    asked.borrow_mut().answers.clear();
    let then = heard(&mut cx);
    named(&then, "Group", TRACK);
    assert!(in_role(&then, "RadioGroup").is_empty() && in_role(&then, "RadioButton").is_empty(), "{then}");
}

#[gpui_kit::test]
fn a_link_beside_an_answer_is_no_answer(cx: &mut TestAppContext) {
    start(cx);
    let movies = || Group {
        head: None,
        about: Vec::new(),
        name: "Which movie is this?".to_owned(),
        answers: vec![
            with_look_up(answer("kettles", "Seven Quiet Kettles"), 0),
            with_look_up(answer("show", "Kettles"), 1),
            answer("other", "The Kettles"),
        ],
        ..track()
    };
    let (held, _, mut wide) = open_group(cx, (700.0, 500.0), movies());
    let heard = heard(&mut wide);
    let list = named(&heard, "RadioGroup", "Which movie is this?");
    let heads = ["Seven Quiet Kettles", "Kettles", "The Kettles"];
    assert_eq!(names_in(&heard, list, "RadioButton"), heads, "{heard}");
    for head in heads {
        assert!(names_in(&heard, named(&heard, "RadioButton", head), "Button").is_empty(), "{heard}");
    }
    for name in LOOK_UPS {
        assert!(can_be_pressed(named(&heard, "Button", name)), "{name}");
    }
    let labels = seen(&mut wide).iter().filter(|shown| shown.text() == words::LOOK_IT_UP).count();
    assert_eq!(labels, 2);
    let none_is_chosen = |cx: &mut VisualTestContext| states(cx, Role::RadioButton).iter().all(|state| !state.1);
    for (at, address) in ADDRESSES.into_iter().enumerate() {
        let link = edges(controls(&mut wide, Role::Button)[at].bounds());
        let beside = edges(controls(&mut wide, Role::RadioButton)[at].bounds());
        assert!(link[0] >= beside[2] - 1.0 && (link[1] - beside[1]).abs() <= 1.0, "{link:?} and {beside:?}");
        assert_eq!(press_one(&mut wide, &held, Role::Button, at), [Press::LookUp(address.to_owned())]);
        assert!(none_is_chosen(&mut wide), "{address}");
    }

    // The Tab key comes to the answers, and then to each of the two. The keys there are nothing to the answers.
    wide.update(|window, cx| window.blur(cx));
    press(&mut wide, "tab");
    assert_eq!((has_focus(&mut wide, Role::RadioButton), has_focus(&mut wide, Role::Button)), (Some(0), None));
    for (at, address) in ADDRESSES.into_iter().enumerate() {
        press(&mut wide, "tab");
        assert_eq!((has_focus(&mut wide, Role::RadioButton), has_focus(&mut wide, Role::Button)), (None, Some(at)));
        for key in ["down", "up", "left", "right"] {
            press(&mut wide, key);
        }
        assert!(held.pressed.take().is_empty());
        for key in ["enter", "space"] {
            press(&mut wide, key);
            assert_eq!(held.pressed.take(), [Press::LookUp(address.to_owned())], "{key}");
        }
        assert_eq!(has_focus(&mut wide, Role::Button), Some(at));
    }
    assert!(none_is_chosen(&mut wide));

    // In a narrow window it stands below its answer, and above the next one.
    let (_, _, mut narrow) = open_group(cx, (320.0, 900.0), movies());
    let answers: Vec<_> = controls(&mut narrow, Role::RadioButton).iter().map(|one| edges(one.bounds())).collect();
    let links: Vec<_> = controls(&mut narrow, Role::Button).iter().map(|one| edges(one.bounds())).collect();
    assert_eq!((answers.len(), links.len()), (3, 2));
    for (at, link) in links.iter().enumerate() {
        assert!(link[1] >= answers[at][3] - 1.0 && link[3] <= answers[at + 1][1] + 1.0, "{links:?} and {answers:?}");
        assert!(link[0] >= 0.0 && link[2] <= 320.0, "{link:?}");
    }
}

/// The lines have a color of the theme in a contrast theme too, the one of its words.
#[gpui_kit::test]
fn lines_stand_between_answers_with_something_beside_them(cx: &mut TestAppContext) {
    start(cx);
    let plain = [answer("kettles", "Seven Quiet Kettles"), answer("show", "Kettles"), answer("other", "The Kettles")];
    let mut with_one = plain.clone();
    with_one[1] = with_look_up(answer("show", "Kettles"), 1);
    for (look, ink) in [(look(None), look(None).palette.tube_off), (theme::contrast_look(), Rgb(255, 255, 255))] {
        for (width, answers) in [(700.0, &plain), (700.0, &with_one), (320.0, &with_one)] {
            let asked = Group { answers: answers.to_vec(), ..track() };
            let (_, _, mut cx) = open_group(cx, (width, 900.0), asked);
            cx.update(|_, cx| cx.set_global(Skin::new(look, 100)));
            draw(&mut cx);
            let lines = grounds(&mut cx, ink);
            let mut places = |role| -> Vec<Edges> {
                controls(&mut cx, role).iter().map(|control| edges(control.bounds())).collect()
            };
            let (answers, links) = (places(Role::RadioButton), places(Role::Button));
            let at = format!("{width} px, decorated: {}: {lines:?}, {answers:?}, {links:?}", look.decorated);
            // None where nothing stands beside an answer, and none above the first one or below the last one.
            assert_eq!((answers.len(), lines.len()), (3, 2 * links.len()), "{at}");
            for (above, line) in lines.iter().enumerate() {
                // As wide as the room in the card, which begins 24 px inside of it.
                assert!((line[0] - SIDE - 24.0).abs() <= 1.0 && (width - line[2] - SIDE - 24.0).abs() <= 1.0, "{at}");
                assert!((line[3] - line[1] - 2.0).abs() <= 0.5, "{at}");
                assert!(answers[above][3] <= line[1] + 1.0 && line[3] <= answers[above + 1][1] + 1.0, "{at}");
            }
            for link in links {
                assert!(lines[0][3] <= link[1] + 1.0 && link[3] <= lines[1][1] + 1.0, "{at}");
            }
        }
    }
}

/// The name of the version, which belongs to a chosen answer.
#[gpui_kit::test]
fn a_usual_name_goes_into_the_field_as_if_it_was_typed(cx: &mut TestAppContext) {
    start(cx);
    let (held, mut made) = (Rc::new(Held::default()), None);
    let holds = held.clone();
    let mut cx = open(cx, (600.0, 600.0), Skin::new(look(None), 100), |window, cx| {
        let state = new_field(LABEL, false, window, cx);
        made = Some(state.clone());
        let asked = Group { text: Some(name_of_a_version()), ..track() };
        move |now: &mut Drawing| {
            with_around(&holds, now, |around| group(&asked, Some(&state), around, presses(&holds))).into_any_element()
        }
    });
    let state: Entity<InputState> = made.expect("the field");
    let told = Rc::new(Cell::new(0));
    let counts = told.clone();
    cx.update(|_, cx| {
        let typed = move |_: Entity<InputState>, event: &InputEvent, _: &mut App| {
            if matches!(event, InputEvent::Change) {
                counts.set(counts.get() + 1);
            }
        };
        cx.subscribe(&state, typed).detach();
    });
    let first = heard(&mut cx);
    assert_eq!(names_in(&first, named(&first, "Group", TRACK), "TextInput"), [LABEL], "{first}");
    assert_eq!(names_in(&first, named(&first, "Group", LABEL), "Button"), NAMES, "{first}");
    let value = |cx: &mut VisualTestContext| cx.update(|_, cx| state.read(cx).value());
    // By the mouse and by the keyboard, and in place of what was there.
    let second = controls(&mut cx, Role::Button)[1].bounds().center();
    click(&mut cx, second);
    assert_eq!(value(&mut cx), NAMES[1]);
    assert_eq!(told.take(), 1);
    press(&mut cx, "shift-tab");
    press(&mut cx, "enter");
    assert_eq!(value(&mut cx), NAMES[0]);
    assert_eq!(told.take(), 1);
    // What is typed is told in the same way.
    cx.update(|window, cx| {
        state.focus_handle(cx).focus(window, cx);
        window.input("s", cx);
    });
    assert_ne!(told.take(), 0);
    // The page hears of it from the field alone, and no answer is chosen by it.
    assert!(held.pressed.take().is_empty());
}

#[gpui_kit::test]
fn a_folded_list_says_that_it_is_folded(cx: &mut TestAppContext) {
    start(cx);
    const MORE: &str = "4 more subtitle tracks";
    let list = Folded { name: MORE.to_owned(), is_open: false, groups: vec![track()] };
    let draws = |list: &Folded, around: &Around, held: &Rc<Held>| folded(list, around, presses(held));
    let (held, list, mut cx) = open_shown(cx, (600.0, 700.0), list, draws);
    let says = |cx: &mut VisualTestContext, is_open: bool| {
        let heard = heard(cx);
        let button = named(&heard, "Button", MORE);
        assert_eq!(button["aria"]["expanded"].as_bool(), Some(is_open), "{heard}");
        // Windows' screen readers ask for the other state by its name.
        let other = if is_open { "Collapse" } else { "Expand" };
        let actions = button["aria"]["on_action"].as_array().expect("what it can be asked for");
        assert!(actions.iter().any(|action| action == other) && can_be_pressed(button), "{heard}");
        assert_eq!(in_role(&heard, "RadioButton").len(), if is_open { 2 } else { 0 }, "{heard}");
        assert_eq!(in_role(&heard, "Group").len(), usize::from(is_open), "{heard}");
    };
    says(&mut cx, false);
    press(&mut cx, "tab");
    for (key, is_open) in [("enter", true), ("space", false), ("space", true), ("enter", false)] {
        press(&mut cx, key);
        assert_eq!(held.pressed.take(), [Press::Fold], "{key}");
        list.borrow_mut().is_open = is_open;
        says(&mut cx, is_open);
        // It is the same button, so it keeps the focus.
        assert_eq!(has_focus(&mut cx, Role::Button), Some(0), "{key}");
    }
    assert_eq!(press_one(&mut cx, &held, Role::Button, 0), [Press::Fold]);
    // Or it would be folded away again at once.
    cx.update(|window, cx| window.double_click("fold", cx));
    assert_eq!(held.pressed.take(), [Press::Fold]);
}

#[gpui_kit::test]
fn the_button_that_plays_has_a_triangle_before_its_label(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, (400.0, 300.0), Skin::new(look(None), 100), |_, _| {
        |now: &mut Drawing| {
            let button = |id, kind| button(id, kind, words::PLAY_MOVIE, &now.skin, |_, _| ());
            let both = [button("play", ButtonKind::Play), button("other", ButtonKind::Second)];
            div().flex().flex_col().items_start().children(both).into_any_element()
        }
    });
    // A screen reader is told the same of both.
    let heard = heard(&mut cx);
    let told = in_role(&heard, "Button").into_iter().map(|button| (&button["aria"]["label"], &button["children"]));
    assert!(told.clone().all(|(label, _)| label == words::PLAY_MOVIE), "{heard}");
    let children: Vec<usize> = told.map(|(_, children)| children.as_array().map_or(0, Vec::len)).collect();
    assert!(children.len() == 2 && children[0] == children[1], "{heard}");
    assert!(in_role(&heard, "Image").is_empty(), "{heard}");
    // The room for it is 20 px, and 8 px more before the label.
    let labels: Vec<Edges> = seen(&mut cx).iter().map(|label| edges(label.bounds())).collect();
    let buttons: Vec<Edges> = controls(&mut cx, Role::Button).iter().map(|one| edges(one.bounds())).collect();
    let before = |at: usize| labels[at][0] - buttons[at][0];
    let after = |at: usize| buttons[at][2] - labels[at][2];
    assert_eq!((labels.len(), buttons.len()), (2, 2));
    assert!((before(0) - before(1) - 28.0).abs() <= 1.0, "{labels:?} in {buttons:?}");
    assert!((after(0) - after(1)).abs() <= 1.0, "{labels:?} in {buttons:?}");
    assert_eq!(buttons[0][3] - buttons[0][1], buttons[1][3] - buttons[1][1]);
}

#[gpui_kit::test]
fn the_path_can_be_read_and_wraps(cx: &mut TestAppContext) {
    start(cx);
    let path = format!(r"C:\Videos\{}.mkv", "m".repeat(236));
    assert_eq!(path.len(), 250);
    let draws = |shown: &PlayLine, around: &Around, held: &Rc<Held>| play_line("second", shown, around, presses(held));
    let (held, line, mut cx) = open_shown(cx, (320.0, 900.0), play(None), draws);
    // Before the first press nobody asks where the file is.
    assert_eq!(controls(&mut cx, Role::Button).len(), 1);
    shown(&mut cx, "In your player this is subtitle track 2.");
    let plays = Press::Play { field: "second".to_owned(), video: VIDEO.to_owned() };
    assert_eq!(press_one(&mut cx, &held, Role::Button, 0), [plays]);

    line.borrow_mut().path = Some(path.clone());
    let first = heard(&mut cx);
    let said = filled(words::DID_NOT_OPEN, &[("path", &path)]);
    assert!(said.ends_with(&path) && is_read(&first, &said), "{first}");
    let [left, top, right, bottom] = edges(shown(&mut cx, &said).bounds());
    assert!(left >= SIDE - 1.0 && right <= 320.0 - SIDE + 1.0, "from {left} to {right}");
    // No line has room for more than 29 of its letters, and each is more than 24 px high.
    assert!(bottom - top > 8.0 * 24.0, "from {top} to {bottom}");
    // Above it stands what helps where Windows has a question of its own.
    let which_app = edges(shown(&mut cx, words::WHICH_APP).bounds());
    assert!(is_read(&first, words::WHICH_APP) && which_app[3] <= top + 1.0, "{which_app:?} and {top}: {first}");

    // "Copy" is pressed last, so it has the focus.
    let buttons = [words::PLAY_MOVIE, words::BUTTON_COPY, words::BUTTON_SHOW_IN_FOLDER];
    assert_eq!(controls(&mut cx, Role::Button).iter().map(|one| one.label()).collect::<Vec<_>>(), buttons.map(Some));
    let shows = Press::ShowFolder { field: "second".to_owned(), path: path.clone() };
    assert_eq!(press_one(&mut cx, &held, Role::Button, 2), [shows]);
    let copies = Press::CopyPath { field: "second".to_owned(), path };
    assert_eq!(press_one(&mut cx, &held, Role::Button, 1), [copies]);
    // It is said once: by the part that is there all the time and says nothing until then.
    let said_now = |heard: &Value| -> Vec<Option<String>> {
        in_role(heard, "Status").iter().map(|part| part["aria"]["label"].as_str().map(str::to_owned)).collect()
    };
    assert_eq!(said_now(&heard(&mut cx)), [None]);
    let places = |cx: &mut VisualTestContext| -> Vec<Edges> {
        controls(cx, Role::Button).iter().map(|one| edges(one.bounds())).collect()
    };
    let before = places(&mut cx);
    line.borrow_mut().copied = true;
    let then = heard(&mut cx);
    assert_eq!(said_now(&then), [Some(words::COPIED.to_owned())]);
    assert!(!is_read(&then, words::COPIED), "{then}");
    shown(&mut cx, words::COPIED);
    assert_eq!((places(&mut cx), has_focus(&mut cx, Role::Button)), (before, Some(1)));
}

/// A video on a share, after "Copy" was pressed there.
fn copied() -> PlayLine {
    PlayLine { copied: true, ..play(Some(r"\\homeserver\media\Seven Quiet Kettles\title_t01.mkv")) }
}

/// The name of a share begins with two backslashes, and a line can end between them. So the path does not go on in the
/// line of the words before it. A screen reader is given all of it as one sentence.
#[gpui_kit::test]
fn the_path_begins_on_a_line_of_its_own(cx: &mut TestAppContext) {
    start(cx);
    let draws = |shown: &PlayLine, around: &Around, held: &Rc<Held>| play_line("second", shown, around, presses(held));
    for width in [1280.0, 320.0] {
        let (_, _, mut cx) = open_shown(cx, (width, 900.0), copied(), draws);
        let said = filled(words::DID_NOT_OPEN, &[("path", copied().path.as_deref().expect("a path"))]);
        assert!(is_read(&heard(&mut cx), &said), "{width} px");
        let all = edges(shown(&mut cx, &said).bounds());
        let path = edges(part(&mut cx, "path"));
        assert!((path[0] - all[0]).abs() <= 1.0 && (path[3] - all[3]).abs() <= 1.0, "{width} px: {path:?} in {all:?}");
        // One line is more than 24 px high.
        assert!(path[1] >= all[1] + 24.0, "{width} px: the path begins in the first line, {path:?} in {all:?}");
    }
}

/// Nobody found the file at that place, so nothing says that it is there or that Windows asks for something.
#[gpui_kit::test]
fn after_a_failed_start_the_path_stands_alone(cx: &mut TestAppContext) {
    start(cx);
    let draws = |shown: &PlayLine, around: &Around, held: &Rc<Held>| play_line("second", shown, around, presses(held));
    for width in [1280.0, 320.0] {
        let failed = PlayLine { failed: true, copied: false, ..copied() };
        let path = failed.path.clone().expect("a path");
        let (_, line, mut cx) = open_shown(cx, (width, 900.0), failed, draws);
        let sentence = filled(words::DID_NOT_OPEN, &[("path", &path)]);
        let first = heard(&mut cx);
        assert!(is_read(&first, &path), "{width} px: {first}");
        let is_seen = |cx: &mut VisualTestContext, text: &str| seen(cx).iter().any(|shown| shown.text() == text);
        for words in [words::WHICH_APP, &sentence] {
            assert!(!is_read(&first, words) && !is_seen(&mut cx, words), "{width} px: {words}");
        }
        // No room is left for them above it.
        let (all, alone) = (edges(shown(&mut cx, &path).bounds()), edges(part(&mut cx, "path")));
        assert!((alone[1] - all[1]).abs() <= 1.0 && (alone[3] - all[3]).abs() <= 1.0, "{width} px: {alone:?}, {all:?}");
        // The file can still be copied, and looked for in its folder.
        assert_eq!(controls(&mut cx, Role::Button).len(), 3, "{width} px");
        // The next try can go well.
        line.borrow_mut().failed = false;
        let then = heard(&mut cx);
        assert!(is_read(&then, &sentence) && is_read(&then, words::WHICH_APP), "{width} px: {then}");
    }
}

/// In the narrow window there is no room for it beside the buttons.
#[gpui_kit::test]
fn copied_begins_where_the_text_begins(cx: &mut TestAppContext) {
    start(cx);
    let draws = |shown: &PlayLine, around: &Around, held: &Rc<Held>| play_line("second", shown, around, presses(held));
    let (_, _, mut cx) = open_shown(cx, (320.0, 900.0), copied(), draws);
    let text = edges(shown(&mut cx, words::WHICH_APP).bounds());
    let said = edges(shown(&mut cx, words::COPIED).bounds());
    let buttons = controls(&mut cx, Role::Button);
    let last = edges(buttons.last().expect("the buttons").bounds());
    assert!(said[1] >= last[3] - 1.0, "{said:?} is not below {last:?}");
    assert!((said[0] - text[0]).abs() <= 1.0, "{said:?} begins beside {text:?}");
}

const ARABIC: &str = "لم تعد أبدا إلى البيت القديم بعد ذلك اليوم، ولم يسألها أحد عن السبب.";

#[gpui_kit::test]
fn lines_from_right_to_left_stay_whole(cx: &mut TestAppContext) {
    start(cx);
    let lines = ["إلى أين؟", "どこへ行くの？", ARABIC, "לאן אתה הולך?", "Put the kettle on."];
    for width in [1280.0, 320.0] {
        let asked = Group { lines: lines.map(str::to_owned).to_vec(), ..track() };
        let (_, _, mut cx) = open_group(cx, (width, 900.0), asked);
        let heard = heard(&mut cx);
        // Each is a text of its own, so what is read from the right changes nothing in its neighbors.
        let mut above = edges(shown(&mut cx, "English, 1,410 lines").bounds())[3];
        for line in lines {
            assert!(is_read(&heard, line), "{line} in {heard}");
            let [left, top, right, bottom] = edges(shown(&mut cx, line).bounds());
            assert!(top >= above - 1.0, "{width} px: {line} at {top}, and {above}");
            assert!(left >= SIDE && right <= width - SIDE, "{width} px: {line} from {left} to {right}");
            // The long one needs more than one line in the narrow window, and nothing else does.
            assert_eq!(bottom - top > 30.0, line == ARABIC && width == 320.0, "{width} px: {line}, {top} to {bottom}");
            above = bottom;
        }
        assert!(edges(controls(&mut cx, Role::RadioButton)[0].bounds())[1] >= above, "{width} px");

        // The long one begins at the right in its first row, and the last one of its 14 words is in its last row.
        assert_eq!(ARABIC.split(' ').count(), 14);
        let [left, top, right, bottom] = edges(shown(&mut cx, ARABIC).bounds());
        let words = ["line 2, piece 0", "line 2, piece 1", "line 2, piece 13"];
        let [first, second, last] = words.map(|word| edges(part(&mut cx, word)));
        let at = format!("{width} px: {first:?}, {second:?}, {last:?} in {:?}", [left, top, right, bottom]);
        assert!((first[2] - right).abs() <= 1.0 && (first[1] - top).abs() <= 1.0, "{at}");
        assert!((second[1] - top).abs() <= 1.0 && second[2] < first[0] && second[2] > first[0] - 8.0, "{at}");
        assert!((last[3] - bottom).abs() <= 1.0 && last[0] >= left - 1.0, "{at}");
    }
}

#[gpui_kit::test]
fn a_problem_stands_at_its_group(cx: &mut TestAppContext) {
    start(cx);
    const OPEN: &str = "Choose what happens with this track.";
    let other = Group { field: "first".to_owned(), name: "Subtitle track 1, English".to_owned(), ..track() };
    let draws = |both: &[Group; 2], around: &Around, held: &Rc<Held>| {
        div().id("both").children(both.iter().map(|asked| group(asked, None, around, presses(held))))
    };
    let (_, both, mut cx) = open_shown(cx, (600.0, 900.0), [other, track()], draws);
    let described = |heard: &Value| {
        ["Subtitle track 1, English", TRACK]
            .map(|name| named(heard, "Group", name)["aria"]["description"].as_str().map(str::to_owned))
    };
    let coral = look(None).palette.coral;
    assert_eq!(described(&heard(&mut cx)), [None, None]);
    assert!(grounds(&mut cx, coral).is_empty());

    both.borrow_mut()[1].problem = Some(OPEN.to_owned());
    let then = heard(&mut cx);
    assert_eq!(described(&then), [None, Some(OPEN.to_owned())]);
    assert!(is_read(&then, OPEN), "{then}");
    let said = edges(shown(&mut cx, OPEN).bounds());
    let last_answer = edges(controls(&mut cx, Role::RadioButton)[3].bounds());
    assert!(said[1] >= last_answer[3], "{said:?} and {last_answer:?}");
    // The dot of the warning sign beside it, which is there in every color.
    let dots = grounds(&mut cx, coral);
    assert!(dots.len() == 1 && dots[0][2] <= said[0] && dots[0][1] >= said[1] && dots[0][3] <= said[3], "{dots:?}");
}

/// What lazymkv decided goes away once the user's answer says something else. The answers stay under the mouse, also
/// where that sentence had more than one line.
#[gpui_kit::test]
fn a_sentence_that_goes_moves_nothing(cx: &mut TestAppContext) {
    start(cx);
    const DECIDED: &str = "It is kept as the usual subtitles. The player turns it on by itself.";
    for (width, lines) in [(1200.0, 1), (320.0, 2)] {
        let known = vec![track().about.remove(0), words::NOT_READ.to_owned()];
        let mut decided = Group { about: known.clone(), ..track() };
        decided.about.insert(1, DECIDED.to_owned());
        let (_, asked, mut cx) = open_group(cx, (width, 900.0), decided);
        let sentence = edges(shown(&mut cx, DECIDED).bounds());
        let line = edges(shown(&mut cx, &known[0]).bounds());
        let is_as_high = (sentence[3] - sentence[1]) / (line[3] - line[1]);
        assert!(is_as_high >= lines as f32 - 0.1, "{width}: {sentence:?} and {line:?}");
        let all = |cx: &mut VisualTestContext| {
            let others = seen(cx).into_iter().filter(|shown| shown.text() != DECIDED);
            let texts: Vec<_> = others.map(|shown| (shown.text().to_owned(), edges(shown.bounds()))).collect();
            let answers: Vec<_> = controls(cx, Role::RadioButton).iter().map(|one| edges(one.bounds())).collect();
            (texts, answers)
        };
        let before = all(&mut cx);

        *asked.borrow_mut() = Group { about: known, room: Some(DECIDED.to_owned()), ..track() };
        draw(&mut cx);
        assert_eq!(all(&mut cx), before, "{width}");
        assert!(seen(&mut cx).iter().all(|shown| shown.text() != DECIDED), "{width}");
        let heard = heard(&mut cx);
        assert!(!heard.to_string().contains(DECIDED), "{width}: {heard}");
    }
}

#[gpui_kit::test]
fn change_leads_to_its_question(cx: &mut TestAppContext) {
    start(cx);
    let (held, last, mut cx) = open_end(cx, (900.0, 1200.0), the_end());
    let open = |id: QuestionId| Press::Open(review::Step::Question(id));
    let file = open(QuestionId::Collision(VIDEO.to_owned()));
    let leads = [
        ("Change the version", open(QuestionId::Titles)),
        ("Change the file", file.clone()),
        ("Change the file of the short one", file),
        (words::BUTTON_TO_QUESTION, open(QuestionId::Folder)),
    ];
    let first = heard(&mut cx);
    assert_eq!(in_role(&first, "Button").len(), leads.len(), "{first}");
    for (at, (name, press)) in leads.iter().enumerate() {
        assert!(can_be_pressed(named(&first, "Button", name)), "{name}");
        assert_eq!(controls(&mut cx, Role::Button)[at].label(), Some(*name));
        assert_eq!(press_one(&mut cx, &held, Role::Button, at), [press.clone()], "{name}");
    }
    assert_eq!(seen(&mut cx).iter().filter(|shown| shown.text() == words::BUTTON_CHANGE).count(), 3);
    // Each has a focus of its own, also where two lead to the same question.
    cx.update(|window, cx| window.blur(cx));
    for (at, (name, press)) in leads.iter().enumerate() {
        self::press(&mut cx, "tab");
        assert_eq!(has_focus(&mut cx, Role::Button), Some(at), "{name}");
        self::press(&mut cx, "enter");
        assert_eq!(held.pressed.take(), [press.clone()], "{name}");
    }
    // The file that gives way has the warning sign, and so has what is missing.
    let gives_way = edges(shown(&mut cx, words::IS_REPLACED).bounds());
    let dots = grounds(&mut cx, look(None).palette.coral);
    let is_at_it = |dot: &&Edges| dot[2] <= gives_way[0] && dot[1] >= gives_way[1] && dot[3] <= gives_way[3];
    assert_eq!((dots.len(), dots.iter().filter(is_at_it).count()), (2, 1), "{dots:?} and {gives_way:?}");

    // Where no question helps there is no button. That goes for the folders too, as long as nothing leads there
    // (RP-R23).
    for folders in [true, false] {
        let text = "No folder is set for movies.".to_owned();
        last.borrow_mut().missing = Some(Lacks { text, at: None, folders });
        draw(&mut cx);
        shown(&mut cx, "No folder is set for movies.");
        let names: Vec<_> = controls(&mut cx, Role::Button).iter().map(|one| one.label().map(str::to_owned)).collect();
        assert_eq!(names, leads[..3].iter().map(|(name, _)| Some(name.to_string())).collect::<Vec<_>>(), "{folders}");
    }
}

#[gpui_kit::test]
fn the_name_of_a_row_stands_above_its_text_in_a_narrow_window(cx: &mut TestAppContext) {
    start(cx);
    for (width, beside) in [(1280.0, true), (320.0, false)] {
        let rows = vec![row(words::ROW_VERSION, "The movie.", Some(QuestionId::Titles))];
        let block = Block { title: "Seven Quiet Kettles".to_owned(), under: "1994".to_owned(), rows };
        let last = Last { said: Vec::new(), blocks: vec![block], foot: Vec::new(), missing: None };
        let (_, _, mut cx) = open_end(cx, (width, 900.0), last);
        let [name, text] = [words::ROW_VERSION, "The movie."].map(|text| edges(shown(&mut cx, text).bounds()));
        let change = edges(controls(&mut cx, Role::Button)[0].bounds());
        if beside {
            assert!(text[0] >= name[2] && (text[1] - name[1]).abs() <= 1.0, "{name:?} and {text:?}");
            assert!(change[0] >= text[2] - 1.0, "{text:?} and {change:?}");
            // Its letters are on the line of the text.
            let middle = |[_, top, _, bottom]: Edges| (top + bottom) / 2.0;
            assert!((middle(change) - middle(text)).abs() <= 1.0, "{text:?} and {change:?}");
        } else {
            assert!(text[1] >= name[3] - 1.0 && change[1] >= text[3] - 1.0, "{name:?}, {text:?} and {change:?}");
        }
    }
}

/// The room of 320 px, at 100% and at 200%.
#[gpui_kit::test]
fn long_texts_of_the_review_page_wrap(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(320.0, 100), (640.0, 200)] {
        let factor = text_percent as f32 / 100.0;
        for which in REVIEW_PARTS {
            let at = format!("{which:?}, {width} px");
            let (_, mut cx) = open_part(cx, which, (width, HIGH), Skin::new(look(None), text_percent));
            let seen = seen(&mut cx);
            let controls = controls_of(&mut cx, which);
            assert!(seen.len() > controls.len() && controls.len() == roles_of(which).1, "{at}: {seen:?}");
            for (place, text) in seen.iter().enumerate() {
                let bounds = edges(text.bounds());
                let [left, top, right, bottom] = bounds;
                assert!(left >= SIDE * factor - 1.0 && right <= width - SIDE * factor + 1.0, "{at}: {text:?}");
                assert!(top >= 0.0 && bottom <= HIGH, "{at}: {text:?}");
                let other = seen[place + 1..].iter().find(|other| overlap(bounds, edges(other.bounds())));
                assert!(other.is_none(), "{at}: {text:?} and {other:?}");
                for control in &controls {
                    let around = edges(control.bounds());
                    let is_in = left >= around[0] && top >= around[1] && right <= around[2] && bottom <= around[3];
                    assert!(is_in || !overlap(bounds, around), "{at}: {text:?} and {control:?}");
                }
            }
            for (place, control) in controls.iter().enumerate() {
                let bounds = edges(control.bounds());
                let other = controls[place + 1..].iter().find(|other| overlap(bounds, edges(other.bounds())));
                assert!(other.is_none(), "{at}: {control:?} and {other:?}");
            }
        }
    }
}

/// The keyboard goes to the last button of a part. The window is just high enough for that, and then the text grows.
#[gpui_kit::test]
fn a_focused_button_of_the_review_page_stays_in_view_when_the_text_grows(cx: &mut TestAppContext) {
    start(cx);
    for which in REVIEW_PARTS {
        let usual = || Skin::new(look(None), 100);
        let (_, mut high) = open_part(cx, which, (600.0, HIGH), usual());
        let all = boxes(&mut high, which);
        let height = all[all.len() - 1][3].ceil() + SIDE;
        let (_, mut cx) = open_part(cx, which, (600.0, height), usual());
        let last_has_it = |cx: &mut VisualTestContext| {
            controls_of(cx, which).last().is_some_and(|control| control.focused() == Some(true))
        };
        // The answers of a list are one stop of the Tab key, so there are fewer stops than controls.
        for _ in 0..all.len() + 1 {
            if !last_has_it(&mut cx) {
                press(&mut cx, "tab");
            }
        }
        for text_percent in [100, 150, 200] {
            cx.update(|_, cx| cx.set_global(Skin::new(look(None), text_percent)));
            draw(&mut cx);
            draw(&mut cx);
            assert!(last_has_it(&mut cx), "{which:?}, {text_percent}%");
            let all = boxes(&mut cx, which);
            let [_, top, _, bottom] = all[all.len() - 1];
            let is_seen = top >= -1.0 && bottom <= height + 1.0;
            assert!(is_seen, "{which:?}, {text_percent}%: from {top} to {bottom} of {height}");
        }
        // The page went down for it, or it would not be seen.
        let first = boxes(&mut cx, which)[0];
        assert!(first[1] < 0.0, "{which:?}: {first:?}");
    }
}

/// Every button of the app, not only those in lists.
#[gpui_kit::test]
fn a_double_click_is_one_press(cx: &mut TestAppContext) {
    start(cx);
    let count = Rc::new(Cell::new(0));
    let counts = count.clone();
    let mut cx = open(cx, (400.0, 200.0), Skin::new(look(None), 100), |_, _| {
        move |now: &mut Drawing| {
            let counts = counts.clone();
            let press = move |_: &mut Window, _: &mut App| counts.set(counts.get() + 1);
            button("search", ButtonKind::Second, words::BUTTON_SEARCH, &now.skin, press).into_any_element()
        }
    });
    cx.update(|window, cx| window.double_click("search", cx));
    assert_eq!(count.take(), 1);
    // The next click is a press again, and so is each of the keys.
    let place = controls(&mut cx, Role::Button)[0].bounds().center();
    click(&mut cx, place);
    assert_eq!(count.take(), 1);
    for key in ["enter", "space"] {
        press(&mut cx, key);
        assert_eq!(count.take(), 1, "{key}");
    }
}
