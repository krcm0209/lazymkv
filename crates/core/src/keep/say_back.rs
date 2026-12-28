//! The answers said back (the what-to-keep design, the end of part 7): a few sentences, shown before the answers are
//! saved and any time later. They are plan 3's, whose texts differ from the design where that would be untrue (KP3-R5).

use super::questions::had_again;
use super::{
    Answers, Cuts, DeafSubtitles, FirstSubtitles, FirstTrack, Key, KeepOrLeave, Language, SoundLanguages, SoundTracks,
    SubtitleLanguages,
};
use crate::lang::language_name;

/// Something that is left out, and the word that stands for it when it is the only one.
type Thing = (&'static str, &'static str);

/// Each kind of sound with a question of "keep it" or "leave it out": the sentence when it is kept, and what is left
/// out when it is not.
const SOUND_KINDS: [(Key, &str, Thing); 6] = [
    (
        Key::Commentaries,
        "Tracks on which the makers talk over the movie are kept.",
        ("tracks on which the makers talk over the movie", "They"),
    ),
    (
        Key::SoundForBlind,
        "Tracks on which a voice describes the picture for blind viewers are kept.",
        ("the voice that describes the picture for blind viewers", "It"),
    ),
    (
        Key::MusicOnly,
        "Tracks with only music, or only music and effects, are kept.",
        ("tracks with only music", "They"),
    ),
    (
        Key::PictureInPicture,
        "The sound of a small second picture is kept.",
        ("the sound of a small second picture", "It"),
    ),
    (Key::SimplerCopy, "Simpler copies are kept.", ("simpler copies", "They")),
    (Key::SameTrackTwice, "Second copies of a track are kept.", ("second copies of a track", "They")),
];

/// The same for the subtitles.
const SUBTITLE_KINDS: [(Key, &str, Thing); 3] = [
    (
        Key::ForeignParts,
        "Subtitles for the parts in another language are kept.",
        ("subtitles for the parts in another language", "They"),
    ),
    (Key::SpecialSubtitles, "Subtitles that are no dialogue are kept.", ("subtitles that are no dialogue", "They")),
    (Key::FurtherSubtitles, "Further subtitles are kept.", ("further subtitles", "They")),
];

/// What these answers keep and leave out, one string for each paragraph: the sound, the subtitles, the versions, what
/// is left out of the file and what is not copied. A paragraph with nothing to say is not there. `retention_days` is
/// the setting of that name.
pub fn say_back(answers: &Answers, retention_days: u32) -> Vec<String> {
    let paragraphs = [
        sound(answers),
        subtitles(answers),
        versions(answers).to_string(),
        left_out(answers, retention_days),
        not_copied(answers),
    ];
    paragraphs.into_iter().filter(|paragraph| !paragraph.is_empty()).collect()
}

fn sound(answers: &Answers) -> String {
    let list = match &answers.sound_languages {
        SoundLanguages::Every => None,
        SoundLanguages::List(list) => Some(&list[..]),
    };
    let several = list.is_none_or(|list| list.len() > 1);
    let one_track = answers.sound_tracks == SoundTracks::First;
    let tracks = match (one_track, several) {
        (true, true) => "one track for each language",
        (true, false) => "one track",
        (false, true) if list.is_some() => "every track of them",
        (false, _) => "every track of it",
    };
    let mut said = vec![format!("You get the sound {}, {tracks}.", in_languages(list))];
    if several {
        said.push(match &answers.first_language {
            Language::Own => "The movie's own language plays first.".to_string(),
            language => format!("{} plays first.", name(language)),
        });
    }
    let better = match answers.first_track {
        FirstTrack::Speakers => "the one for more speakers",
        FirstTrack::Quality => "the one stored more exactly",
    };
    // With one track for each language the other one is not there to play second.
    let stays = if one_track { "is kept" } else { "plays first" };
    said.push(format!("Of two tracks in one language, {better} {stays}."));
    said.extend(kept(answers, &SOUND_KINDS));
    said.join(" ")
}

fn subtitles(answers: &Answers) -> String {
    let list = match &answers.subtitle_languages {
        SubtitleLanguages::None => return "You get no subtitles.".to_string(),
        SubtitleLanguages::Every => None,
        SubtitleLanguages::List(list) => Some(&list[..]),
    };
    let mut said = vec![format!("You get subtitles {}.", in_languages(list))];
    said.push(match &answers.first_subtitles {
        FirstSubtitles::None => "None show by themselves.".to_string(),
        FirstSubtitles::Language(first) => {
            let these = match list {
                Some([only]) if only == first => "They".to_string(),
                _ => format!("The ones in {}", name(first)),
            };
            format!("{these} show by themselves when a movie plays in another language.")
        }
    });
    let of_both = match answers.subtitles_for_deaf {
        DeafSubtitles::Both => "both",
        DeafSubtitles::Ordinary => "the ordinary ones",
        DeafSubtitles::ForDeaf => "the ones for the deaf and hard of hearing",
    };
    said.push(format!("If a movie has ordinary ones and ones for the deaf and hard of hearing, you get {of_both}."));
    said.extend(kept(answers, &SUBTITLE_KINDS));
    said.join(" ")
}

fn versions(answers: &Answers) -> &'static str {
    match answers.cuts {
        Cuts::Every => "You get every version of a movie that lazymkv finds.",
        Cuts::Longest => "If a movie has more than one version, you get the longest.",
        Cuts::Cinema => "If a movie has more than one version, you get the cinema version.",
    }
}

fn left_out(answers: &Answers, retention_days: u32) -> String {
    let mut things: Vec<Thing> = Vec::new();
    if answers.sound_languages != SoundLanguages::Every {
        things.push(("sound in other languages", "It"));
    }
    let one_track = answers.sound_tracks == SoundTracks::First;
    if one_track {
        things.push(("the other tracks in the same language", "They"));
    }
    for (key, _, thing) in SOUND_KINDS {
        // With one track for each language the two kinds of copies are among those other tracks.
        let said_already = one_track && matches!(key, Key::SimplerCopy | Key::SameTrackTwice);
        if answers.keeps(key) == Some(false) && !said_already {
            things.push(thing);
        }
    }
    if answers.subtitle_languages == SubtitleLanguages::None {
        things.push(("all subtitles", "They"));
    } else {
        if answers.subtitle_languages != SubtitleLanguages::Every {
            things.push(("subtitles in other languages", "They"));
        }
        match answers.subtitles_for_deaf {
            DeafSubtitles::Both => {}
            DeafSubtitles::Ordinary => {
                things.push(("the subtitles for the deaf and hard of hearing where a movie has ordinary ones", "They"));
            }
            DeafSubtitles::ForDeaf => {
                things.push(("the ordinary subtitles where a movie has ones for the deaf and hard of hearing", "They"));
            }
        }
        let not_kept = SUBTITLE_KINDS.into_iter().filter(|(key, _, _)| answers.keeps(*key) == Some(false));
        things.extend(not_kept.map(|(_, _, thing)| thing));
    }
    if things.is_empty() {
        return String::new();
    }
    // A comma also between two of them: without it "talk over the movie and further subtitles" could be read as one.
    let list = with_commas(&names(&things));
    format!("Left out of the file: {list}. {}", had_again(pronoun(&things), retention_days))
}

fn not_copied(answers: &Answers) -> String {
    let mut things: Vec<Thing> = Vec::new();
    if answers.cuts != Cuts::Every {
        things.push(("the other versions of a movie", "They"));
    }
    if answers.extras == KeepOrLeave::LeaveOut {
        things.push(("extras", "They"));
    }
    if answers.picture_3d == KeepOrLeave::LeaveOut {
        things.push(("the 3D picture", "It"));
    }
    if things.is_empty() {
        return String::new();
    }
    let list = joined(&names(&things));
    format!("Not copied at all: {list}. {} can be had again only from the disc.", pronoun(&things))
}

/// The sentences of the kinds that are kept.
fn kept(answers: &Answers, kinds: &[(Key, &str, Thing)]) -> Vec<String> {
    let kept = kinds.iter().filter(|(key, _, _)| answers.keeps(*key) == Some(true));
    kept.map(|(_, sentence, _)| sentence.to_string()).collect()
}

/// "in German and in French"; None is every language.
fn in_languages(list: Option<&[Language]>) -> String {
    let Some(list) = list else {
        return "in every language on the disc".to_string();
    };
    let each: Vec<String> = list.iter().map(|language| format!("in {}", name(language))).collect();
    joined(&each.iter().map(String::as_str).collect::<Vec<_>>())
}

/// A language inside a sentence; a code that nobody knows is named by itself.
fn name(language: &Language) -> &str {
    match language {
        Language::Own => "the movie's own language",
        Language::Code(code) => language_name(code).unwrap_or(code),
    }
}

fn names(things: &[Thing]) -> Vec<&'static str> {
    things.iter().map(|(thing, _)| *thing).collect()
}

/// "It" for one thing in the singular alone, else "They".
fn pronoun(things: &[Thing]) -> &'static str {
    match things {
        [(_, alone)] => alone,
        _ => "They",
    }
}

/// "a", "a and b", "a, b, and c".
fn joined(items: &[&str]) -> String {
    match items {
        [first, second] => format!("{first} and {second}"),
        _ => with_commas(items),
    }
}

/// "a", "a, and b", "a, b, and c".
fn with_commas(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [only] => only.to_string(),
        [others @ .., last] => format!("{}, and {last}", others.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep::{questions, todays_answers, Keep, Offer, INTRO};
    use std::collections::BTreeSet;

    /// The owner's answers with some of them changed.
    fn todays_with(changes: &[(Key, &str)]) -> Keep {
        let mut keep = todays_answers();
        for (key, value) in changes {
            keep.set(*key, Some(value)).unwrap();
        }
        keep
    }

    fn said(keep: &Keep) -> Vec<String> {
        say_back(&keep.answers().unwrap(), 7)
    }

    /// The owner's answers with one shown answer changed, once for every other one that its question offers.
    fn one_answer_changed() -> Vec<Keep> {
        let mut changed = Vec::new();
        for question in questions() {
            for offer in question.offers {
                let value = match offer {
                    Offer::Answer { value, .. } => value,
                    Offer::AnyLanguage => "deu",
                    Offer::KeptLanguages => "eng",
                };
                let keep = todays_with(&[(question.key, value)]);
                if keep != todays_answers() {
                    changed.push(keep);
                }
            }
        }
        changed
    }

    /// Whether a text holds a word or words as a whole, in any case.
    fn holds(text: &str, word: &str) -> bool {
        let (text, word) = (text.to_lowercase(), word.to_lowercase());
        text.match_indices(&word).any(|(at, _)| {
            !text[..at].ends_with(char::is_alphanumeric) && !text[at + word.len()..].starts_with(char::is_alphanumeric)
        })
    }

    #[test]
    fn no_text_holds_a_word_the_design_refuses() {
        const REFUSED: [&str; 24] = [
            "codec", "SDH", "forced", "PGS", "lossless", "bitrate", "channel", "channels", "default", "recommended",
            "usual", "usually", "most people", "Dolby", "DTS", "TrueHD", "Atmos", "AC-3", "AAC", "FLAC", "PCM", "LPCM",
            "VobSub", "film",
        ];
        let mut texts: Vec<String> = INTRO.map(str::to_string).to_vec();
        for question in questions() {
            texts.push(question.page.title().to_string());
            texts.extend(question.page.lines(7));
            texts.push(question.text.to_string());
            texts.extend(question.detail.map(str::to_string));
            for offer in question.offers {
                if let Offer::Answer { label, gives, .. } = offer {
                    texts.extend([label.to_string(), gives.to_string()]);
                }
            }
        }
        for changes in [
            [(Key::SoundLanguages, ""), (Key::SubtitleLanguages, "")],
            [(Key::FirstLanguage, "deu"), (Key::FirstSubtitles, "deu")],
            [(Key::SoundLanguages, "deu,xx"), (Key::FirstSubtitles, "own")],
        ] {
            let problems = todays_with(&changes).problems();
            assert!(problems.len() >= 2, "{problems:?}");
            texts.extend(problems);
        }
        for key in Key::ALL {
            texts.extend(["maybe", ""].into_iter().filter_map(|text| Keep::default().set(key, Some(text)).err()));
        }
        texts.extend(one_answer_changed().iter().flat_map(said));
        for text in &texts {
            for word in REFUSED {
                assert!(!holds(text, word), "{word}: {text}");
            }
        }
        assert!(holds("In AC-3, too.", "ac-3") && holds("Film", "film") && !holds("The filmed channels", "film"));
        assert!(!holds("channels", "channel"));
    }

    #[test]
    fn the_design_s_example_is_said_back() {
        let example = todays_with(&[
            (Key::SoundLanguages, "own,deu"),
            (Key::FirstLanguage, "deu"),
            (Key::Commentaries, "keep"),
            (Key::SubtitleLanguages, "deu"),
            (Key::FirstSubtitles, "deu"),
        ]);
        assert_eq!(
            said(&example),
            [
                "You get the sound in the movie's own language and in German, every track of them. German plays first. \
                 Of two tracks in one language, the one for more speakers plays first. Tracks on which the makers \
                 talk over the movie are kept.",
                "You get subtitles in German. They show by themselves when a movie plays in another language. If a \
                 movie has ordinary ones and ones for the deaf and hard of hearing, you get both. Subtitles for the \
                 parts in another language are kept.",
                "You get every version of a movie that lazymkv finds.",
                "Left out of the file: sound in other languages, the voice that describes the picture for blind \
                 viewers, tracks with only music, the sound of a small second picture, simpler copies, second copies \
                 of a track, subtitles in other languages, subtitles that are no dialogue, and further subtitles. \
                 They can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after \
                 the movie is filed, or earlier when room is needed.",
                "Not copied at all: extras and the 3D picture. They can be had again only from the disc.",
            ]
        );
    }

    #[test]
    fn everything_is_said_back() {
        assert_eq!(
            said(&todays_with(&[(Key::Scope, "everything")])),
            [
                "You get the sound in every language on the disc, every track of it. The movie's own language plays \
                 first. Of two tracks in one language, the one for more speakers plays first. Tracks on which the \
                 makers talk over the movie are kept. Tracks on which a voice describes the picture for blind viewers \
                 are kept. Tracks with only music, or only music and effects, are kept. The sound of a small second \
                 picture is kept. Simpler copies are kept. Second copies of a track are kept.",
                "You get subtitles in every language on the disc. The ones in English show by themselves when a movie \
                 plays in another language. If a movie has ordinary ones and ones for the deaf and hard of hearing, \
                 you get both. Subtitles for the parts in another language are kept. Subtitles that are no dialogue \
                 are kept. Further subtitles are kept.",
                "You get every version of a movie that lazymkv finds.",
                "Not copied at all: extras and the 3D picture. They can be had again only from the disc.",
            ]
        );
    }

    #[test]
    fn one_language_one_track_and_the_longest_version_are_said_back() {
        let one_of_each = todays_with(&[
            (Key::SoundLanguages, "deu"),
            (Key::SoundTracks, "first"),
            (Key::FirstTrack, "quality"),
            (Key::SubtitleLanguages, "deu,fra,own"),
            (Key::FirstSubtitles, "none"),
            (Key::SubtitlesForDeaf, "ordinary"),
            (Key::ForeignParts, "leave_out"),
            (Key::Cuts, "longest"),
        ]);
        assert_eq!(
            said(&one_of_each),
            [
                "You get the sound in German, one track. Of two tracks in one language, the one stored more exactly \
                 is kept.",
                "You get subtitles in German, in French, and in the movie's own language. None show by themselves. If \
                 a movie has ordinary ones and ones for the deaf and hard of hearing, you get the ordinary ones.",
                "If a movie has more than one version, you get the longest.",
                "Left out of the file: sound in other languages, the other tracks in the same language, tracks on \
                 which the makers talk over the movie, the voice that describes the picture for blind viewers, tracks \
                 with only music, the sound of a small second picture, subtitles in other languages, the subtitles \
                 for the deaf and hard of hearing where a movie has ordinary ones, subtitles for the parts in another \
                 language, subtitles that are no dialogue, and further subtitles. They can be had again only from the \
                 disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or earlier when \
                 room is needed.",
                "Not copied at all: the other versions of a movie, extras, and the 3D picture. They can be had again \
                 only from the disc.",
            ]
        );
        let several = said(&todays_with(&[(Key::SoundTracks, "first"), (Key::FirstLanguage, "eng")]));
        assert_eq!(
            several[0],
            "You get the sound in the movie's own language and in English, one track for each language. English plays \
             first. Of two tracks in one language, the one for more speakers is kept."
        );
        let one_language = said(&todays_with(&[(Key::SoundLanguages, "own"), (Key::Cuts, "cinema")]));
        assert_eq!(
            one_language[0],
            "You get the sound in the movie's own language, every track of it. Of two tracks in one language, the one \
             for more speakers plays first."
        );
        assert_eq!(one_language[2], "If a movie has more than one version, you get the cinema version.");
    }

    /// Everything but what is named, by the answers and not by `scope`.
    fn all_but(left_out: &[(Key, &str)]) -> Vec<String> {
        let mut keep = todays_with(&[(Key::SoundLanguages, "every"), (Key::SubtitleLanguages, "every")]);
        for key in Key::ALL {
            if keep.answers().unwrap().keeps(key) == Some(false) {
                keep.set(key, Some("keep")).unwrap();
            }
        }
        for (key, value) in left_out {
            keep.set(*key, Some(value)).unwrap();
        }
        said(&keep)
    }

    #[test]
    fn one_or_two_things_left_out_are_said_back() {
        let own_copy = "can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after \
                        the movie is filed, or earlier when room is needed.";
        assert_eq!(all_but(&[]), said(&todays_with(&[(Key::Scope, "everything")])));
        for (key, value, says) in [
            (Key::SoundLanguages, "own,eng", "sound in other languages. It"),
            (Key::Commentaries, "leave_out", "tracks on which the makers talk over the movie. They"),
            (Key::SoundForBlind, "leave_out", "the voice that describes the picture for blind viewers. It"),
            (Key::PictureInPicture, "leave_out", "the sound of a small second picture. It"),
            (Key::SubtitleLanguages, "none", "all subtitles. They"),
            (
                Key::SubtitlesForDeaf,
                "for_deaf",
                "the ordinary subtitles where a movie has ones for the deaf and hard of hearing. They",
            ),
        ] {
            assert_eq!(all_but(&[(key, value)])[3], format!("Left out of the file: {says} {own_copy}"));
        }
        assert_eq!(all_but(&[(Key::SubtitleLanguages, "none")])[1], "You get no subtitles.");
        let two = all_but(&[(Key::Commentaries, "leave_out"), (Key::FurtherSubtitles, "leave_out")]);
        assert_eq!(
            two[3],
            format!(
                "Left out of the file: tracks on which the makers talk over the movie, and further subtitles. They \
                 {own_copy}"
            )
        );
        let in_one_day = say_back(&todays_answers().answers().unwrap(), 1);
        assert!(in_one_day[3].contains(" is deleted 1 day after the movie is filed"), "{}", in_one_day[3]);
    }

    #[test]
    fn every_answer_is_said_back() {
        let changed = one_answer_changed();
        assert_eq!(changed.len(), 26);
        let mut different: BTreeSet<Vec<String>> = changed.iter().map(said).collect();
        different.insert(said(&todays_answers()));
        assert_eq!(different.len(), changed.len() + 1);
    }
}
