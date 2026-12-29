//! The questions on what to keep (the what-to-keep design, part 7), in its words, with the changes of plan 3's ruling
//! KP3-R5. No other place holds a question's text. Which of them are shown and open is `Keep`'s to say. The answers
//! stand in one order with no mark on any (KC-6).

use super::Key;

/// The lines above the first question.
pub const INTRO: [&str; 3] = [
    "lazymkv copies a movie from the disc into your library.",
    "These questions are about what goes into the file.",
    "lazymkv starts no new disc until every question is answered.",
];

/// The key whose question has no text yet, since lazymkv cannot keep the 3D picture (KO-7).
pub const NOT_YET: [Key; 1] = [Key::Picture3d];

/// The version of this set of questions. `Keep::asked` holds it once every question was answered.
pub const SET: u32 = 2;

/// The pages, in the order they are asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    First,
    Sound,
    RarerSound,
    Subtitles,
    /// Asked after the tracks, because its answers are the languages chosen before.
    PlaysFirst,
    RestOfDisc,
}

impl Page {
    /// The name that stands above the page's questions.
    pub fn title(self) -> &'static str {
        match self {
            Page::First => "First",
            Page::Sound => "Sound",
            Page::RarerSound => "Rarer sound tracks",
            Page::Subtitles => "Subtitles",
            Page::PlaysFirst => "What plays first",
            Page::RestOfDisc => "The rest of the disc",
        }
    }

    /// What the page says above its questions. `retention_days` is the setting of that name.
    pub fn lines(self, retention_days: u32) -> Vec<String> {
        let own_copy = || had_again("What is left out", retention_days);
        match self {
            Page::First | Page::PlaysFirst => Vec::new(),
            Page::Sound | Page::RarerSound => vec![own_copy()],
            Page::Subtitles => vec![
                own_copy(),
                "lazymkv can read English subtitles and tell what they are. In other languages it goes by what the \
                 disc or an online list of discs says, and keeps a track when it is not sure."
                    .to_string(),
            ],
            Page::RestOfDisc => {
                vec!["What is left out here is not copied at all. It can be had again only from the disc.".to_string()]
            }
        }
    }
}

/// How something that is left out of the file can be had again; `what` begins the sentence. lazymkv's own copy goes
/// when `retention_days` are over, or earlier when room is needed (T35-R22); with 0 days it goes soon.
pub(super) fn had_again(what: &str, retention_days: u32) -> String {
    let deleted = match retention_days {
        0 => "soon after the movie is filed".to_string(),
        1 => "1 day after the movie is filed, or earlier when room is needed".to_string(),
        days => format!("{days} days after the movie is filed, or earlier when room is needed"),
    };
    format!("{what} can be had again only from the disc, or from lazymkv's own copy, which is deleted {deleted}.")
}

/// One answer that a question offers, or the languages it offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Answer {
        /// The word that `Keep::set` takes.
        value: &'static str,
        label: &'static str,
        /// What the answer gives and leaves out; empty where the design has no sentence.
        gives: &'static str,
    },
    /// Any language of `lang::LANGUAGE_NAMES`.
    AnyLanguage,
    /// Each language that is kept, and any language where every one is: `Keep::kept_languages`. The movie's own
    /// language is an answer of its own beside it, "own", which is offered only where it can be kept (KP3-E3).
    KeptLanguages,
}

/// One question. Its stable ID is `key.as_str()`, an answer's that and its `value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    pub key: Key,
    pub page: Page,
    pub text: &'static str,
    /// A line under the question.
    pub detail: Option<&'static str>,
    /// Whether several answers can be given.
    pub several: bool,
    pub offers: &'static [Offer],
    /// The version of the set of questions that this one came with.
    pub since: u32,
    /// For a question of a later version: the answer that says what lazymkv did before the question was there. It
    /// counts for a user who had answered every earlier question, until this one is answered (KO-4, KP3-R4).
    pub before: Option<&'static str>,
}

/// Every question that has a text, page by page and each page in the design's order.
pub fn questions() -> &'static [Question] {
    &QUESTIONS
}

const fn answer(value: &'static str, label: &'static str, gives: &'static str) -> Offer {
    Offer::Answer { value, label, gives }
}

static QUESTIONS: [Question; 19] = [
    Question {
        key: Key::Scope,
        page: Page::First,
        text: "Should lazymkv keep everything that is on a disc, or do you want to choose?",
        detail: Some(
            "Everything makes larger files and takes longer. With Everything up to 3 more questions follow, with I \
             choose up to 18, a few at a time.",
        ),
        several: false,
        offers: &[
            answer(
                "everything",
                "Everything.",
                "You get every version of the movie that lazymkv finds, every sound track, all subtitles and all \
                 extras. Only clips under two minutes are left out. The 3D picture is not kept yet.",
            ),
            answer("choose", "I choose.", "You get what you pick in the next questions, and the rest is left out."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SoundLanguages,
        page: Page::Sound,
        text: "In which languages do you want the sound?",
        detail: Some(
            "You get the tracks in the languages you pick. Tracks in other languages are left out. A movie that has \
             none of your languages waits and asks you.",
        ),
        several: true,
        offers: &[
            answer("own", "The movie's own language.", "The one it was made in."),
            Offer::AnyLanguage,
            answer("every", "Every language on the disc.", ""),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SoundTracks,
        page: Page::Sound,
        text: "A disc often has several sound tracks in one language, such as one for many speakers and one for two. \
               Which do you want?",
        detail: None,
        several: false,
        offers: &[
            answer("every", "Every one of them.", "You get them all and can switch between them in your player."),
            answer(
                "first",
                "One for each language.",
                "You get the one that would play first. The others are left out.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::Commentaries,
        page: Page::Sound,
        text: "Some discs have a track on which the makers talk over the movie. What should happen to it?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep it.", "You get it as a further sound track, if it is in one of your languages."),
            answer(
                "leave_out",
                "Leave it out.",
                "The file is without it. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks \
                 you.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SoundForBlind,
        page: Page::Sound,
        text: "Some discs have a track on which a voice describes the picture for blind viewers. What should happen to \
               it?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep it.", "You get it as a further sound track, if it is in one of your languages."),
            answer(
                "leave_out",
                "Leave it out.",
                "The file is without it. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks \
                 you.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::MusicOnly,
        page: Page::RarerSound,
        text: "A few discs have a track with only the music, or only the music and the effects. What should happen to \
               it?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep it.", "You get it as a further sound track, if it is in one of your languages."),
            answer(
                "leave_out",
                "Leave it out.",
                "The file is without it. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks \
                 you.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::PictureInPicture,
        page: Page::RarerSound,
        text: "Some discs can show a small second picture over the movie, with its own sound. What should happen to \
               that sound?",
        detail: None,
        several: false,
        offers: &[
            answer(
                "keep",
                "Keep it.",
                "You get the sound as a further track, without its small picture, if it is in one of your languages.",
            ),
            answer("leave_out", "Leave it out.", "The file is without it."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SimplerCopy,
        page: Page::RarerSound,
        text: "Some tracks carry a simpler copy of themselves for older equipment. What should happen to the copy?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep it.", "You get it as a further sound track, which older equipment can play."),
            answer(
                "leave_out",
                "Leave it out.",
                "You get only the full track. On older equipment the player has to convert it.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SameTrackTwice,
        page: Page::RarerSound,
        text: "Now and then a disc holds exactly the same track twice. What should happen to the second one?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep it.", "You get both."),
            answer("leave_out", "Leave it out.", "You get one of them."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SubtitleLanguages,
        page: Page::Subtitles,
        text: "In which languages do you want subtitles?",
        detail: Some("You get the subtitles in the languages you pick. Subtitles in other languages are left out."),
        several: true,
        offers: &[
            answer("own", "The movie's own language.", ""),
            Offer::AnyLanguage,
            answer("every", "Every language on the disc.", ""),
            answer("none", "No subtitles.", ""),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SubtitlesForDeaf,
        page: Page::Subtitles,
        text: "Some subtitles are made for the deaf and hard of hearing. They also say who speaks and which sounds are \
               heard. If a movie has these and ordinary ones, which do you want?",
        detail: Some("If a language has only one of the two, that one is kept."),
        several: false,
        offers: &[
            answer("both", "Both.", "You get both and can switch between them."),
            answer(
                "ordinary",
                "The ordinary ones.",
                "You get these, and the ones for the deaf and hard of hearing are left out.",
            ),
            answer(
                "for_deaf",
                "The ones for the deaf and hard of hearing.",
                "You get these, and the ordinary ones are left out.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::ForeignParts,
        page: Page::Subtitles,
        text: "Some subtitles appear only when somebody in the movie speaks another language. What should happen to \
               them?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep them.", "You get one such track for each of your languages."),
            answer("leave_out", "Leave them out.", "The file is without them."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::SpecialSubtitles,
        page: Page::Subtitles,
        text: "Some subtitles are no dialogue: a written commentary, facts about the movie, or song texts to sing \
               along. What should happen to them?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep them.", "You get them as further subtitles."),
            answer(
                "leave_out",
                "Leave them out.",
                "The file is without them. Where lazymkv is not sure what a track is, the track stays in or lazymkv \
                 asks you.",
            ),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::FurtherSubtitles,
        page: Page::Subtitles,
        text: "Some discs have the same subtitles more than once, or short ones that fit no kind above. What should \
               happen to them?",
        detail: None,
        several: false,
        offers: &[
            answer("keep", "Keep them.", "You get them as further subtitles."),
            answer("leave_out", "Leave them out.", "The file is without them."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::FirstLanguage,
        page: Page::PlaysFirst,
        text: "When a movie has more than one of your languages, which one should play first?",
        detail: Some(
            "It plays when you start the movie. The others are in the file too, and you can switch to them in your \
             player.",
        ),
        several: false,
        offers: &[
            answer("own", "The movie's own language.", ""),
            Offer::KeptLanguages,
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::FirstTrack,
        page: Page::PlaysFirst,
        text: "One language can have two tracks: one for more speakers, and one that is less compressed. Which one \
               should play first?",
        detail: Some(
            "For example, an old movie can have its original stereo sound in full quality, and a newer surround \
             version that is compressed. The one you choose plays when you start the movie. The other one is in the \
             file too, or left out if you chose one track for each language.",
        ),
        several: false,
        offers: &[
            answer("speakers", "The one for more speakers.", "Unless it is very heavily compressed."),
            answer("quality", "The less compressed one.", "Also when it is for fewer speakers."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::FirstSubtitles,
        page: Page::PlaysFirst,
        text: "When a movie plays in another language, which subtitles should show by themselves?",
        detail: Some(
            "This also goes for subtitles for the parts in another language, if you keep them. You can switch \
             subtitles on and off in your player.",
        ),
        several: false,
        offers: &[
            answer("own", "The movie's own language.", ""),
            Offer::KeptLanguages,
            answer("none", "None.", ""),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::Cuts,
        page: Page::RestOfDisc,
        text: "Some discs hold a movie in more than one version, such as the cinema version and a longer one. Which do \
               you want?",
        detail: Some("If lazymkv cannot tell which is which, the disc waits and asks you."),
        several: false,
        offers: &[
            answer("every", "Every version.", "You get each as a file of its own."),
            answer("longest", "The longest.", "You get this one, and the others are left out."),
            answer("cinema", "The cinema version.", "You get this one, and the others are left out."),
        ],
        since: 1,
        before: None,
    },
    Question {
        key: Key::Extras,
        page: Page::RestOfDisc,
        text: "Many discs have extras: making-of movies, trailers, deleted scenes. What should happen to them?",
        detail: None,
        several: false,
        offers: &[
            answer(
                "keep",
                "Keep them.",
                "You get each as a file of its own beside the movie. Copying the disc takes longer. Clips under two \
                 minutes are left out.",
            ),
            answer("leave_out", "Leave them out.", "You get the movie without them. Copying the disc is quicker."),
        ],
        since: 2,
        before: Some("leave_out"),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep::Keep;

    /// The value, the label and what it gives, of each answer that is no language of a list.
    fn answers(question: &Question) -> Vec<(&'static str, &'static str, &'static str)> {
        let answer = |offer: &Offer| match *offer {
            Offer::Answer { value, label, gives } => Some((value, label, gives)),
            Offer::AnyLanguage | Offer::KeptLanguages => None,
        };
        question.offers.iter().filter_map(answer).collect()
    }

    #[test]
    fn every_key_has_a_question_or_is_not_kept_yet() {
        let asked: Vec<Key> = questions().iter().map(|question| question.key).collect();
        assert_eq!(
            asked,
            [
                Key::Scope, Key::SoundLanguages, Key::SoundTracks, Key::Commentaries, Key::SoundForBlind,
                Key::MusicOnly, Key::PictureInPicture, Key::SimplerCopy, Key::SameTrackTwice, Key::SubtitleLanguages,
                Key::SubtitlesForDeaf, Key::ForeignParts, Key::SpecialSubtitles, Key::FurtherSubtitles,
                Key::FirstLanguage, Key::FirstTrack, Key::FirstSubtitles, Key::Cuts, Key::Extras,
            ]
        );
        for key in Key::ALL {
            assert_eq!(asked.iter().chain(&NOT_YET).filter(|one| **one == key).count(), 1, "{}", key.as_str());
        }
        assert_eq!(asked.len() + NOT_YET.len(), Key::ALL.len());
        let mut pages: Vec<Page> = questions().iter().map(|question| question.page).collect();
        pages.dedup();
        assert_eq!(
            pages,
            [Page::First, Page::Sound, Page::RarerSound, Page::Subtitles, Page::PlaysFirst, Page::RestOfDisc]
        );
        assert_eq!(questions().iter().map(|question| question.since).max(), Some(SET));
    }

    #[test]
    fn every_question_says_what_is_kept_and_what_is_left_out() {
        for question in questions() {
            let name = question.key.as_str();
            let answers = answers(question);
            let saying = answers.iter().filter(|(_, _, gives)| !gives.is_empty()).count();
            assert!(saying == question.offers.len() || question.detail.is_some(), "{name}");
            if question.page != Page::PlaysFirst {
                let mut texts: Vec<&str> = answers.iter().flat_map(|(_, label, gives)| [*label, *gives]).collect();
                texts.extend(question.detail);
                let left_out = |text: &&str| ["left out", "Leave", "without"].iter().any(|word| text.contains(word));
                assert!(texts.iter().any(left_out), "{name}");
            }
        }
    }

    /// KC-6.
    #[test]
    fn keep_stands_before_leave_out_everywhere() {
        let mut seen = 0;
        for question in questions() {
            let answers = answers(question);
            if answers.iter().any(|(value, _, _)| ["keep", "leave_out"].contains(value)) {
                let [("keep", keep, _), ("leave_out", leave, _)] = answers[..] else {
                    panic!("{}: {answers:?}", question.key.as_str());
                };
                assert!(keep.starts_with("Keep ") && leave.starts_with("Leave "), "{keep} {leave}");
                seen += 1;
            }
        }
        assert_eq!(seen, 10);
    }

    /// KP3-E30.
    #[test]
    fn the_first_question_counts_the_others() {
        // The most that can come: nothing but the first question is answered yet, so no other answer hides one.
        let others = |scope| {
            let mut keep = Keep::default();
            keep.set(Key::Scope, Some(scope)).unwrap();
            keep.shown().len() - 1
        };
        let detail = questions()[0].detail.unwrap();
        let counts = format!(
            "With Everything up to {} more questions follow, with I choose up to {}, a few at a time.",
            others("everything"),
            others("choose")
        );
        assert_eq!(detail, format!("Everything makes larger files and takes longer. {counts}"));
    }

    /// KP3-E30.
    #[test]
    fn the_first_lines_say_that_no_new_disc_starts() {
        assert_eq!(INTRO.last(), Some(&"lazymkv starts no new disc until every question is answered."));
        assert_eq!(INTRO.len(), 3);
    }

    #[test]
    fn a_page_says_how_to_have_again_what_is_left_out() {
        let own_copy = "What is left out can be had again only from the disc, or from lazymkv's own copy, which is \
                        deleted 7 days after the movie is filed, or earlier when room is needed.";
        let reading = "lazymkv can read English subtitles and tell what they are. In other languages it goes by what \
                       the disc or an online list of discs says, and keeps a track when it is not sure.";
        let rest = "What is left out here is not copied at all. It can be had again only from the disc.";
        let none: [&str; 0] = [];
        assert_eq!(Page::First.lines(7), none);
        assert_eq!(Page::Sound.lines(7), [own_copy]);
        assert_eq!(Page::RarerSound.lines(7), [own_copy]);
        assert_eq!(Page::Subtitles.lines(7), [own_copy, reading]);
        assert_eq!(Page::PlaysFirst.lines(7), none);
        assert_eq!(Page::RestOfDisc.lines(7), [rest]);
        assert_eq!(Page::Sound.lines(1), [own_copy.replace("7 days", "1 day")]);
        let soon = "What is left out can be had again only from the disc, or from lazymkv's own copy, which is \
                    deleted soon after the movie is filed.";
        assert_eq!((Page::Sound.lines(0), &Page::Subtitles.lines(0)[0]), (vec![soon.to_string()], &soon.to_string()));
    }

    /// KP3-E32: what holds for some discs only is said so. A very heavily compressed track is not played first for its
    /// many speakers, and a track that nobody is sure about stays, or the job waits for an answer.
    #[test]
    fn an_answer_says_where_the_rules_do_otherwise() {
        let question = |key| questions().iter().find(|question| question.key == key).unwrap();
        assert_eq!(
            answers(question(Key::FirstTrack)),
            [
                ("speakers", "The one for more speakers.", "Unless it is very heavily compressed."),
                ("quality", "The less compressed one.", "Also when it is for fewer speakers."),
            ]
        );
        let first_track = question(Key::FirstTrack);
        assert_eq!(
            first_track.text,
            "One language can have two tracks: one for more speakers, and one that is less compressed. Which one \
             should play first?"
        );
        assert_eq!(
            first_track.detail,
            Some(
                "For example, an old movie can have its original stereo sound in full quality, and a newer surround \
                 version that is compressed. The one you choose plays when you start the movie. The other one is in \
                 the file too, or left out if you chose one track for each language."
            )
        );
        // Only the words changed, so an answer that is stored stays.
        assert_eq!(first_track.since, 1);
        for key in [Key::Commentaries, Key::SoundForBlind, Key::MusicOnly] {
            let left_out = "The file is without it. Where lazymkv is not sure what a track is, the track stays in or \
                            lazymkv asks you.";
            assert_eq!(answers(question(key))[1], ("leave_out", "Leave it out.", left_out));
        }
    }

    /// The what-to-keep design, parts 7 and 9.5.
    #[test]
    fn the_question_on_extras_is_asked() {
        let mut keep = Keep::default();
        keep.set(Key::Scope, Some("choose")).unwrap();
        assert!(keep.shown().contains(&Key::Extras) && keep.open().contains(&Key::Extras));
        let rest: Vec<&Question> = questions().iter().filter(|one| one.page == Page::RestOfDisc).collect();
        let keys: Vec<Key> = rest.iter().map(|question| question.key).collect();
        assert_eq!(keys, [Key::Cuts, Key::Extras]);
        let extras = *questions().last().unwrap();
        assert_eq!((extras.key, extras.since, extras.before), (Key::Extras, 2, Some("leave_out")));
        assert_eq!((extras.several, extras.detail), (false, None));
        assert_eq!(
            extras.text,
            "Many discs have extras: making-of movies, trailers, deleted scenes. What should happen to them?"
        );
        assert_eq!(
            answers(&extras),
            [
                (
                    "keep",
                    "Keep them.",
                    "You get each as a file of its own beside the movie. Copying the disc takes longer. Clips under \
                     two minutes are left out."
                ),
                ("leave_out", "Leave them out.", "You get the movie without them. Copying the disc is quicker."),
            ]
        );
        keep.set(Key::Scope, Some("everything")).unwrap();
        assert!(!keep.shown().contains(&Key::Extras) && !keep.open().contains(&Key::Extras));
    }

    #[test]
    fn everything_promises_extras_and_not_3d() {
        assert_eq!(
            answers(&questions()[0])[0],
            (
                "everything",
                "Everything.",
                "You get every version of the movie that lazymkv finds, every sound track, all subtitles and all \
                 extras. Only clips under two minutes are left out. The 3D picture is not kept yet."
            )
        );
    }

    #[test]
    fn two_texts_say_what_the_rules_do() {
        let question = |key| questions().iter().find(|question| question.key == key).unwrap();
        assert_eq!(
            answers(question(Key::PictureInPicture))[0].2,
            "You get the sound as a further track, without its small picture, if it is in one of your languages."
        );
        let first_subtitles = question(Key::FirstSubtitles);
        assert_eq!(answers(first_subtitles)[0], ("own", "The movie's own language.", ""));
        assert_eq!(
            first_subtitles.detail,
            Some(
                "This also goes for subtitles for the parts in another language, if you keep them. You can switch \
                 subtitles on and off in your player."
            )
        );
    }
}
