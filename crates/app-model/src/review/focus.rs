//! Which part of the review page has the focus once the page has changed (RP-R14), and which text a field takes from
//! the page. The window draws both, and decides neither.

use std::collections::VecDeque;
use std::mem;

use super::{Body, Group, Press, ReviewPage, SEARCH};
use crate::words::review as text;

/// The part that gets the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goes {
    /// The sign, which says what is asked now.
    ToTheSign,
    /// The button of the second question that changes nothing (`Sure.no`).
    ToTheSafeButton,
    /// The group with this field, or the search ([`SEARCH`]): its answer is missing or not taken.
    ToTheField(String),
}

impl ReviewPage {
    /// Whether both pages are the same place: the same question of the same disc, its end, or the same second question.
    /// The number says it only for a second question, since it changes with a document too ([`ReviewPage::number`]).
    pub fn is_same_place(&self, other: &ReviewPage) -> bool {
        let step = |page: &ReviewPage| page.list.iter().find(|line| line.now).map(|line| line.step.clone());
        let is_same = match (&self.body, &other.body) {
            (Body::Sure(_), Body::Sure(_)) => self.number == other.number,
            (Body::Wait, Body::Wait) => true,
            (Body::Sure(_) | Body::Wait, _) | (_, Body::Sure(_) | Body::Wait) => false,
            (Body::Question(_) | Body::Last(_), Body::Question(_) | Body::Last(_)) => step(self) == step(other),
        };
        self.job == other.job && is_same
    }
}

/// What the last press means for the focus.
#[derive(Default)]
pub struct Lead {
    /// It was one that goes on. What it leads to can come later: the engine may have to be asked first. It says nothing
    /// of the page of another disc, or of one that opens.
    goes_on: bool,
}

impl Lead {
    /// The user pressed something.
    pub fn pressed(&mut self, press: &Press) {
        self.goes_on = matches!(
            press,
            Press::Next | Press::Send | Press::Open(_) | Press::Sure(true) | Press::Delete | Press::Again
        );
    }

    /// The user typed something, so the focus is in a field, and stays there.
    pub fn typed(&mut self) {
        self.goes_on = false;
    }

    /// Where the focus goes when `now` is shown after `before`, None for a page that was not shown. None if it stays
    /// where it is. The page can be the same as before: Next was pressed again, and the same is still missing.
    pub fn to(&mut self, before: Option<&ReviewPage>, now: &ReviewPage) -> Option<Goes> {
        let is_new = before.is_none_or(|before| !before.is_same_place(now));
        let led = self.goes_on && before.is_some_and(|before| before.job == now.job);
        self.goes_on &= !is_new;
        if is_new && matches!(now.body, Body::Sure(_)) {
            return Some(Goes::ToTheSafeButton);
        }
        let lacking = lacking(now).filter(|_| led);
        self.goes_on &= lacking.is_none();
        lacking.map(|field| Goes::ToTheField(field.to_string())).or(is_new.then_some(Goes::ToTheSign))
    }
}

/// The first field of `page` whose answer is missing or not taken. A video that could not be played lacks none, and a
/// search says as well that nothing was found, which holds nobody up. Next was held up by the search only if nothing
/// else says why the page is still there.
fn lacking(page: &ReviewPage) -> Option<&str> {
    let Body::Question(asked) = &page.body else { return None };
    let folded = asked.folded.iter().filter(|folded| folded.is_open).flat_map(|folded| &folded.groups);
    let lacks = |group: &&Group| group.problem.as_ref().is_some_and(|problem| problem != text::VIDEO_NOT_OPENED);
    let group = asked.open.iter().chain(folded).find(lacks);
    let is_held_up = page.notice.is_none() && !page.buttons.iter().any(|button| button.waits);
    let search = asked.search.as_ref().filter(|search| is_held_up && search.said.is_some() && !search.waits);
    group.map(|group| group.field.as_str()).or(search.map(|_| SEARCH))
}

/// The text of a field, which goes two ways: what somebody types goes to the app, and what the app has goes into the
/// field. The app's page comes a moment after the typing, with a text that is an old one by then. It must not go into
/// the field, or a letter would go and the caret would jump. So a text that was only sent back is known here.
#[derive(Default)]
pub struct FieldText {
    /// What the page had last.
    was: String,
    /// What was typed since then, one text for each change.
    typed: VecDeque<String>,
    /// The page's text is another one than the field's, and goes into it with the next drawing.
    is_due: bool,
}

impl FieldText {
    /// The field comes onto the page, with this text.
    pub fn opens(&mut self, text: &str) {
        *self = FieldText { was: text.to_string(), typed: VecDeque::new(), is_due: true };
    }

    /// This is what now stands in the field, since somebody typed. The app hears of it, so a text of the app that is
    /// not in the field yet is an old one.
    pub fn typed(&mut self, text: &str) {
        self.typed.push_back(text.to_string());
        self.is_due = false;
    }

    /// The page comes again, with this text. Whether the field has to take it: the app changed it by itself. Every page
    /// has to pass here, also one that is never drawn: with only the last of several, a text that was typed and then
    /// taken away by the app would look like one that never came.
    pub fn comes(&mut self, text: &str) -> bool {
        if self.was == text {
            return false;
        }
        self.was = text.to_string();
        let place = self.typed.iter().position(|typed| typed == text);
        match place {
            Some(place) => drop(self.typed.drain(..=place)),
            None => {
                self.typed.clear();
                self.is_due = true;
            }
        }
        place.is_none()
    }

    /// The window is drawn. Whether the text of the page goes into the field now.
    pub fn takes(&mut self) -> bool {
        mem::take(&mut self.is_due)
    }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::review_doc::{FOLDER_ID, IDENTITY_ID};
    use lazymkv_core::review_flow::DAMAGE_ID;

    use super::super::rehearsal::Rehearsal;
    use super::super::{Did, Step};
    use super::*;

    const FILE: &str = "t01-00801 collision";

    /// A conversation with the page that was shown last, as the window has it.
    struct Window {
        played: Rehearsal,
        shown: Option<ReviewPage>,
        lead: Lead,
    }

    impl Window {
        fn of(played: Rehearsal) -> Window {
            Window { played, shown: None, lead: Lead::default() }
        }

        /// Shows the page as it is now. Gives where the focus goes, as text, "stays" where it does.
        fn shows(&mut self) -> String {
            let now = self.played.page().expect("the page is open");
            let goes = match self.lead.to(self.shown.as_ref(), &now) {
                Some(Goes::ToTheSign) => "sign".to_string(),
                Some(Goes::ToTheSafeButton) => "safe".to_string(),
                Some(Goes::ToTheField(field)) => field,
                None => "stays".to_string(),
            };
            self.shown = Some(now);
            goes
        }

        fn press(&mut self, press: Press) -> String {
            self.lead.pressed(&press);
            self.played.press(press);
            self.shows()
        }

        fn choose(&mut self, field: &str, word: &str) -> String {
            self.press(Press::Choose { field: field.to_string(), word: word.to_string() })
        }

        fn types(&mut self, field: &str, text: &str) -> String {
            self.lead.typed();
            self.played.types(field, text);
            self.shows()
        }
    }

    #[test]
    fn the_focus_goes_to_what_is_new() {
        let mut window = Window::of(Rehearsal::of("everything"));
        assert_eq!(window.shows(), "sign", "the page opens");
        assert_eq!(window.shows(), "stays", "the same page");
        // Nothing is chosen, so Next leads nowhere, and does so each time.
        assert_eq!(window.press(Press::Next), FOLDER_ID);
        assert_eq!(window.shows(), "stays");
        assert_eq!(window.press(Press::Next), FOLDER_ID, "the page is the same, and still lacks it");
        assert_eq!(window.choose(FOLDER_ID, "new"), "stays");
        assert_eq!(window.press(Press::Next), "sign", "the next question");
        assert_eq!(window.press(Press::Back), "sign");
        assert_eq!(window.press(Press::Next), "sign");
        // The second question starts at the safe button, and leads back to the sign.
        assert_eq!(window.press(Press::Back), "sign");
        assert_eq!(window.press(Press::Delete), "safe");
        assert_eq!(window.press(Press::Sure(false)), "sign");
        // On to the end. A line of the list leads on as Next does.
        for (field, word) in [(FILE, "replace"), (DAMAGE_ID, "use")] {
            loop {
                let here = window.shown.as_ref().unwrap().list.iter().find(|line| line.now).unwrap().name.clone();
                window.choose(field, word);
                let goes = window.press(Press::Next);
                if here.starts_with("A file") {
                    assert_eq!(goes, "safe");
                    assert_eq!(window.press(Press::Sure(true)), "sign");
                    break;
                }
                assert_eq!(goes, "sign", "{here}");
                if here == "A damaged copy" {
                    break;
                }
            }
        }
        assert_eq!(window.shown.as_ref().unwrap().sign.title, "Look it over");
        let first = window.shown.as_ref().unwrap().list[0].step.clone();
        assert_eq!(window.press(Press::Open(first)), "sign");
        assert_eq!(window.press(Press::Open(Step::LookItOver)), "sign");
    }

    #[test]
    fn the_focus_goes_when_the_engine_has_answered() {
        // The page waits, and then it is the first question.
        let mut played = Rehearsal::of("unknown");
        played.engine_is_slow();
        let mut window = Window::of(played);
        window.shows();
        window.choose(IDENTITY_ID, "movie 900001");
        assert_eq!(window.press(Press::Next), "stays", "the button waits");
        window.played.engine_answers();
        assert_eq!(window.shows(), "sign");

        // Somebody does something else in the meantime, so what comes then does not take the focus away.
        let mut window = Window::of(Rehearsal::of("unknown"));
        window.shows();
        assert_eq!(window.press(Press::Next), IDENTITY_ID);
        window.lead.pressed(&Press::Next);
        window.lead.typed();
        assert_eq!(window.shows(), "stays");
        window.lead.pressed(&Press::Next);
        window.lead.pressed(&Press::Fold);
        assert_eq!(window.shows(), "stays");
    }

    /// The page closes, or shows another disc, before the press on it has led anywhere. What is missing on the page
    /// that comes then was not asked for there.
    #[test]
    fn a_press_counts_only_on_its_page() {
        let mut played = Rehearsal::of("unknown");
        let before = played.page().unwrap();
        played.press(Press::Next);
        let lacks = played.page().unwrap();
        let other_disc = ReviewPage { job: "job-2".to_string(), ..before.clone() };
        let mut lead = Lead::default();
        lead.pressed(&Press::Next);
        assert_eq!(lead.to(Some(&before), &lacks), Some(Goes::ToTheField(IDENTITY_ID.to_string())));
        for before in [None, Some(&other_disc)] {
            lead.pressed(&Press::Next);
            assert_eq!(lead.to(before, &lacks), Some(Goes::ToTheSign));
            assert_eq!(lead.to(Some(&lacks), &lacks), None);
        }
    }

    #[test]
    fn a_search_never_moves_the_focus() {
        let mut window = Window::of(Rehearsal::of("unknown"));
        window.shows();
        window.types(SEARCH, "The Paper Lighthouse");
        assert_eq!(window.press(Press::Search), "stays", "it found nothing");
        // What is missing is which movie it is, and not a better name for the search.
        assert_eq!(window.press(Press::Next), IDENTITY_ID);
        // But an address that is none holds the page up.
        window.types(SEARCH, "https://www.themoviedb.org/person/900001");
        assert_eq!(window.press(Press::Search), "stays");
        assert_eq!(window.press(Press::Next), SEARCH);
    }

    /// Without a list the search is all that there is to answer with.
    #[test]
    fn without_a_list_next_leads_to_the_search() {
        let mut window = Window::of(Rehearsal::of("no-name"));
        window.shows();
        for _ in 0..2 {
            assert_eq!(window.press(Press::Next), SEARCH);
            assert_eq!(window.shows(), "stays");
        }
        // Whoever types there knows it by now.
        assert_eq!(window.types(SEARCH, "kettles"), "stays");
        let Body::Question(asked) = window.shown.clone().unwrap().body else { panic!("no question") };
        assert_eq!(asked.search.unwrap().said, None);
        // What the search finds is a list, and has nothing to say of what lacked before it.
        assert_eq!(window.press(Press::Next), SEARCH);
        assert_eq!(window.press(Press::Search), "stays");
        let Body::Question(asked) = window.shown.clone().unwrap().body else { panic!("no question") };
        assert_eq!((asked.open.len(), &asked.open[0].problem, &asked.search.unwrap().said), (1, &None, &None));
        assert_eq!(window.press(Press::Next), IDENTITY_ID);
    }

    /// The track of "kettles" with "Play", and the presses at it.
    const TRACK: &str = "t01-00801 sub 9";

    /// Windows did not take the video of [`TRACK`].
    fn does_not_play(window: &mut Window) -> String {
        let job = window.played.page().unwrap().job;
        window.played.does(Did::Opened { id: 0, job, field: TRACK.to_string(), went: false });
        window.shows()
    }

    /// "lazymkv could not open the file." is no answer that lacks.
    #[test]
    fn a_video_that_did_not_play_lacks_no_answer() {
        let play = || Press::Play { field: TRACK.to_string(), video: "t01-00801".to_string() };
        // "Keep it" leads back to the question, and so to its sign.
        let mut window = Window::of(Rehearsal::of("kettles"));
        window.shows();
        window.press(play());
        assert_eq!(does_not_play(&mut window), "stays");
        assert_eq!(window.press(Press::Delete), "safe");
        assert_eq!(window.press(Press::Sure(false)), "sign");
        assert_eq!(window.shows(), "stays");
        // Next waits, and the focus with it, while an earlier press comes to nothing.
        let mut window = Window::of(Rehearsal::of("kettles"));
        window.shows();
        window.press(play());
        window.lead.pressed(&Press::Next);
        assert_eq!(does_not_play(&mut window), "stays");
        // Where the answers lack nothing, Next goes on past it.
        assert_eq!(window.press(Press::Next), "sign");
    }

    #[test]
    fn what_goes_wrong_by_itself_leaves_the_focus() {
        let mut window = Window::of(Rehearsal::of("kettles"));
        window.shows();
        let field = "t01-00801 sub 9".to_string();
        assert_eq!(window.press(Press::Play { field: field.clone(), video: "t01-00801".to_string() }), "stays");
        let job = window.played.page().unwrap().job;
        window.played.does(Did::Opened { id: 0, job, field, went: false });
        assert_eq!(window.shows(), "stays", "Windows found no player");
        window.played.is_cut_off();
        assert_eq!(window.shows(), "stays");
    }

    #[test]
    fn a_place_is_a_question_of_a_disc() {
        let page = |name: &str| Rehearsal::of(name).page().unwrap();
        let folders = page("folders");
        assert!(folders.is_same_place(&page("folders")));
        // A new document gives the page another number, and it is where it was.
        assert!(folders.is_same_place(&ReviewPage { number: 7, ..folders.clone() }));
        assert!(!folders.is_same_place(&ReviewPage { job: "job-2".to_string(), ..folders.clone() }));
        assert!(!folders.is_same_place(&page("damaged")));
        // Two files are in the way, so "Replace it" leads from one second question to the next one.
        let mut played = Rehearsal::of("file-there");
        played.choose(FILE, "replace");
        let before = played.page().unwrap();
        played.press(Press::Next);
        let sure = played.page().unwrap();
        assert!(!sure.is_same_place(&before) && !before.is_same_place(&sure));
        assert!(sure.is_same_place(&sure.clone()));
        assert!(!sure.is_same_place(&ReviewPage { number: 7, ..sure.clone() }));
    }

    #[test]
    fn a_text_that_only_comes_back_is_not_put_into_its_field() {
        let mut field = FieldText::default();
        field.opens("");
        ["K", "Ke", "Ket"].iter().for_each(|text| field.typed(text));
        // The pages come one after the other, each a little late. One can be left out.
        assert!(!field.comes("K"));
        assert!(!field.comes("K"));
        assert!(!field.comes("Ket"));
        // The app takes the text away, as it does with an address that became the answer.
        assert!(field.comes(""));
        // What was typed long ago is no reason to leave a text of the app out.
        assert!(field.comes("Ke"));
        // A page from before the typing changes nothing.
        field.typed("Kettles");
        assert!(!field.comes("Ke"));
        assert!(!field.comes("Kettles"));
        // The page is opened again, and nothing of before counts.
        field.typed("Kettles at Sea");
        field.opens("Kettles");
        assert!(field.comes("Kettles at Sea"));
    }

    /// Several pages can come before the window is drawn again, and only then a text can go into its field.
    #[test]
    fn a_field_takes_what_came_since_it_was_drawn() {
        let mut field = FieldText::default();
        field.opens("Kettles");
        assert!(field.takes(), "the text that it opens with");
        assert!(!field.takes(), "once");
        // An address is pasted, and Enter makes it the answer. The app takes it out of the field at once.
        field.typed("themoviedb.org/movie/900011");
        field.comes("themoviedb.org/movie/900011");
        field.comes("");
        field.comes("");
        assert!(field.takes());
        assert!(!field.takes());
        // What only comes back is left out here, too.
        field.typed("K");
        field.comes("K");
        assert!(!field.takes());
        // Somebody goes on typing before that text is in the field. The app hears of all that stands there now.
        field.comes("");
        field.typed("Ke");
        assert!(!field.takes());
        field.comes("Ke");
        assert!(!field.takes());
    }
}
