//! The parts that more than one page is put together from, in GPUI's test window: a text field, a list of answers and
//! a list of steps. The parts hold nothing themselves, so a test holds what a page would, in `Held`. The test window
//! sets text in a font of its own, 0.6 of its size wide for each letter, which is wider than the app's fonts are.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::Value;
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Div, ElementId, FocusHandle, Focusable as _, Hsla, IntoElement as _,
    MouseButton, ParentElement as _, Pixels, Point, Role, Stateful, StatefulInteractiveElement as _, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px, rems,
};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::samples::samples;
use lazymkv_ui::parts::{ButtonKind, ListedStep, Shown, answers, button, field, new_field, paragraph, step_list};
use lazymkv_ui::{MainPage, Skin};

#[path = "support/theme.rs"]
mod theme;
#[path = "support/window.rs"]
mod window;

use window::{Drawing, draw, heard, hsla, open, part, press, start};

/// What a page holds for a list: which answers are chosen, what the list has told of so far, to which steps the user
/// went, and what has the focus when an answer or a step has it.
#[derive(Default)]
struct Held {
    chosen: RefCell<Vec<String>>,
    told: RefCell<Vec<(String, bool)>>,
    gone: RefCell<Vec<usize>>,
    focus: RefCell<BTreeMap<&'static str, FocusHandle>>,
}

impl Held {
    /// The focus of the answer or the step that this stands for, the same one in each drawing.
    fn focus_of(&self, which: &'static str, cx: &mut App) -> FocusHandle {
        self.focus.borrow_mut().entry(which).or_insert_with(|| cx.focus_handle()).clone()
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
        let page = cx.new(|cx| MainPage::new(status, |_| (), window, cx));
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
        edges.collect()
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
        edges.collect()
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
}

const PARTS: [Part; 4] = [Part::Field, Part::One, Part::Several, Part::Steps];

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
            };
            div().p(rems(SIDE / 16.0)).child(part).into_any_element()
        }
    });
    (held, cx)
}

/// The role of the part's controls, and how many of them there are.
fn role_of(which: Part) -> (Role, usize) {
    match which {
        Part::Field => (Role::TextInput, 1),
        Part::One => (Role::RadioButton, 3),
        Part::Several => (Role::CheckBox, 3),
        // The step that is shown now is no button.
        Part::Steps => (Role::Button, 2),
    }
}

/// The boxes of the part's controls, each with the place of its focus ring.
fn boxes(cx: &mut VisualTestContext, which: Part) -> Vec<Edges> {
    if which == Part::Field {
        // The kit's field is only the line of text inside its box.
        return vec![edges(part(cx, "field-box"))];
    }
    controls(cx, role_of(which).0).iter().map(|control| edges(control.bounds())).collect()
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
            let all = controls(&mut cx, role_of(which).0);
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
    let (_, mut cx) = open_part(cx, which, (width, 2000.0), Skin::new(look, text_percent).with_mouse());
    let controls = boxes(&mut cx, which);
    assert_eq!(controls.len(), role_of(which).1, "{at}");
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
    let (_, mut cx) = open_part(cx, which, (600.0, 900.0), Skin::new(look, 100).with_mouse());
    let controls = boxes(&mut cx, which);
    // All of the part, so with the step that is no control. Its box has a ground of its own.
    let ([left, top, ..], [.., right, bottom]) = (controls[0], controls[controls.len() - 1]);
    let [letters, others] = colors(&mut cx, [left, top, right, bottom]);
    assert!(letters.iter().chain(&others).all(|color| its_own.contains(color)), "{letters:?}, {others:?}");
    assert_eq!(letters.contains(&hsla(palette.black)), which == Part::Steps, "{letters:?}");
    for control in controls {
        let [letters, others] = colors(&mut cx, control);
        assert_eq!(letters.is_empty(), which == Part::Field, "{which:?}");
        assert!(!others.is_empty(), "{which:?}");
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
