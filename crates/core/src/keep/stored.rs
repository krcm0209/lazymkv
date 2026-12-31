//! The answers as the settings store them (the what-to-keep design, part 6), which questions are shown and which of
//! those are open (the end of part 7), and the sets that are refused ("The refusal" there). `Keep` is the group as
//! stored; `Keep::answers` makes `Answers` of it once no question is open.

use super::{
    questions, Answers, Cuts, DeafSubtitles, FirstSubtitles, FirstTrack, KeepOrLeave, Key, Language, Question,
    SoundLanguages, SoundTracks, SubtitleLanguages,
};
use crate::lang::{find, language_name};
use serde::de::Error;
use serde_json::Value;

/// `scope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Everything on the disc. Only the three questions on what plays first are asked too.
    Everything,
    /// What the other keys choose.
    Choose,
}

/// The `keep` group of the settings (the what-to-keep design, part 6): one field for each `Key`, in its order and named
/// as the key. None, `null` in the file, is "not answered" and never "today's rule".
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keep {
    pub scope: Option<Scope>,
    pub sound_languages: Option<SoundLanguages>,
    pub sound_tracks: Option<SoundTracks>,
    pub commentaries: Option<KeepOrLeave>,
    pub sound_for_blind: Option<KeepOrLeave>,
    pub music_only: Option<KeepOrLeave>,
    pub picture_in_picture: Option<KeepOrLeave>,
    pub simpler_copy: Option<KeepOrLeave>,
    pub same_track_twice: Option<KeepOrLeave>,
    pub first_language: Option<Language>,
    pub first_track: Option<FirstTrack>,
    pub first_subtitles: Option<FirstSubtitles>,
    pub subtitle_languages: Option<SubtitleLanguages>,
    pub subtitles_for_deaf: Option<DeafSubtitles>,
    pub foreign_parts: Option<KeepOrLeave>,
    pub special_subtitles: Option<KeepOrLeave>,
    pub further_subtitles: Option<KeepOrLeave>,
    pub cuts: Option<Cuts>,
    pub extras: Option<KeepOrLeave>,
    pub picture_3d: Option<KeepOrLeave>,
    /// The version of the set of questions that was complete when the last one was answered.
    pub asked: Option<u32>,
}

/// What a user is told after an update that added a question (the what-to-keep design, part 9.7; KO-4): once as a
/// notification, and by `lazymkvctl keep` and the snapshot for as long as it holds. It never makes a disc wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The question on extras is new to a user who had answered everything: they are left out as before.
    Extras,
    /// The user keeps everything, which holds the extras from now on.
    ExtrasByEverything,
}

impl News {
    /// What the user is told: `said`, and the command that asks the question where there is one.
    pub fn text(self) -> String {
        match self {
            News::Extras => format!("{} Answer with lazymkvctl keep ask.", self.said()),
            News::ExtrasByEverything => self.said().to_string(),
        }
    }

    /// The same without the command, for a program that has a button for the question. Def: the desktop app's status
    /// page, task 10.
    pub fn said(self) -> &'static str {
        match self {
            News::Extras => {
                "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say \
                 what you want, they are left out as before."
            }
            News::ExtrasByEverything => {
                "lazymkv can now keep the extras of a disc. You chose to keep everything, so it keeps them from now \
                 on, each as a file of its own. Copying a disc takes longer."
            }
        }
    }
}

impl Keep {
    /// What the question on extras changed for a user who had answered every question before it, None when there is
    /// nothing to tell.
    pub fn news(&self) -> Option<News> {
        let extras = questions().iter().find(|question| question.key == Key::Extras)?;
        if self.asked.is_none_or(|asked| asked >= extras.since) {
            return None;
        }
        if self.everything() {
            return Some(News::ExtrasByEverything);
        }
        self.unasked().contains(&Key::Extras).then_some(News::Extras)
    }

    /// The questions that are shown, answered or not, in the order of `Key` (the end of the design's part 7).
    pub fn shown(&self) -> Vec<Key> {
        Key::ALL.into_iter().filter(|key| self.is_shown(*key)).collect()
    }

    /// The questions that are shown and not answered, in the order of `Key`, without those of `unasked`.
    pub fn open(&self) -> Vec<Key> {
        self.open_in(questions())
    }

    /// The questions of a later version of lazymkv that are shown and not answered, for a user who had answered every
    /// question before them (the design's part 9.7, KP3-R4). They stop nothing: `answers` has what lazymkv did before.
    pub fn unasked(&self) -> Vec<Key> {
        self.unasked_in(questions())
    }

    /// The answers, with the design's value for each question that is not shown (part 6). Err holds the open questions.
    /// It does not look at `problems`.
    pub fn answers(&self) -> Result<Answers, Vec<Key>> {
        self.answers_in(questions())
    }

    /// What makes this set one that the settings refuse, each as a sentence for the user (the design's part 7, "The
    /// refusal"). An open question is no problem. An empty list and a code that nobody knows are refused under a hidden
    /// key too, since a user who goes back to choosing gets the earlier answers.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if matches!(&self.sound_languages, Some(SoundLanguages::List(list)) if list.is_empty()) {
            problems.push(NO_SOUND_LANGUAGE.to_string());
        }
        if matches!(&self.subtitle_languages, Some(SubtitleLanguages::List(list)) if list.is_empty()) {
            problems.push(NO_SUBTITLE_LANGUAGE.to_string());
        }
        let not_kept = |key, first| {
            self.is_shown(key) && self.kept_languages(key).is_some_and(|kept| !kept.contains(first))
        };
        if let Some(first) = self.first_language.as_ref().filter(|first| not_kept(Key::FirstLanguage, first)) {
            problems.extend(cannot_play_first(first));
        }
        if let Some(FirstSubtitles::Language(first)) = &self.first_subtitles {
            if not_kept(Key::FirstSubtitles, first) {
                problems.extend(cannot_show(first));
            }
        }
        for language in self.named() {
            if let Language::Code(code) = language {
                let unknown = format!("\"{code}\" is not a language lazymkv knows.");
                if language_name(code).is_none() && !problems.contains(&unknown) {
                    problems.push(unknown);
                }
            }
        }
        problems
    }

    /// Stores one answer from the text that `value` gives, a list with commas between ("own,deu"); None takes the
    /// answer back. A word of the design's table is taken in any case, and so is a language, by its code or its name.
    /// Err, for a word that is none of the key's and for an empty text where one language is needed, changes nothing. A
    /// language that nobody knows is no Err: `problems` names it.
    pub fn set(&mut self, key: Key, value: Option<&str>) -> Result<(), String> {
        let stored = value.map_or(Ok(Value::Null), |text| stored_value(key, text))?;
        let mut group = serde_json::to_value(&*self).map_err(|err| err.to_string())?;
        group[key.as_str()] = stored;
        *self = serde_json::from_value(group).map_err(|err| err.to_string())?;
        Ok(())
    }

    /// One answer as `set` reads it; None for a question that is not answered.
    pub fn value(&self, key: Key) -> Option<String> {
        match serde_json::to_value(self).ok()?.get(key.as_str())? {
            Value::String(value) => Some(value.clone()),
            Value::Array(list) => Some(list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")),
            _ => None,
        }
    }

    /// The languages that can be given for `first_language` or `first_subtitles`, those that are kept (KP3-E3), with
    /// `Language::Own` among them when it is chosen. None is any language: every one is kept, or the question on them
    /// is still open. No other key has such a list.
    pub fn kept_languages(&self, key: Key) -> Option<&[Language]> {
        if self.everything() {
            return None;
        }
        match key {
            Key::FirstLanguage => match &self.sound_languages {
                Some(SoundLanguages::List(list)) => Some(list),
                Some(SoundLanguages::Every) | None => None,
            },
            Key::FirstSubtitles => match &self.subtitle_languages {
                Some(SubtitleLanguages::List(list)) => Some(list),
                Some(SubtitleLanguages::None) => Some(&[]),
                Some(SubtitleLanguages::Every) | None => None,
            },
            _ => None,
        }
    }

    /// `open` for a set of questions.
    fn open_in(&self, questions: &[Question]) -> Vec<Key> {
        let group = self.with_before(questions);
        group.shown().into_iter().filter(|key| group.value(*key).is_none()).collect()
    }

    /// `unasked` for a set of questions.
    fn unasked_in(&self, questions: &[Question]) -> Vec<Key> {
        let group = self.with_before(questions);
        let unasked = |key: &Key| self.value(*key).is_none() && group.value(*key).is_some();
        group.shown().into_iter().filter(unasked).collect()
    }

    /// `answers` for a set of questions.
    fn answers_in(&self, questions: &[Question]) -> Result<Answers, Vec<Key>> {
        self.with_before(questions).resolved().ok_or_else(|| self.open_in(questions))
    }

    /// The group with `before` as the answer to each unanswered question that came after the last one was answered
    /// (KP3-R4). One without a `before` stays open.
    fn with_before(&self, questions: &[Question]) -> Keep {
        let mut group = self.clone();
        for question in questions {
            let later = self.asked.is_some_and(|asked| asked < question.since);
            if later && self.value(question.key).is_none() {
                // `before` is one of the question's own answers. One that is not would leave the question open.
                let _ = group.set(question.key, question.before);
            }
        }
        group
    }

    /// Whether a question is shown. Only an answer that is there hides one (KP3-R3).
    fn is_shown(&self, key: Key) -> bool {
        match key {
            Key::Scope | Key::FirstTrack => true,
            Key::FirstLanguage => self.only_sound_language().is_none(),
            Key::FirstSubtitles => self.everything() || !self.no_subtitles(),
            // lazymkv cannot keep it yet (KO-7).
            Key::Picture3d => false,
            _ if self.everything() => false,
            Key::SimplerCopy | Key::SameTrackTwice => self.sound_tracks != Some(SoundTracks::First),
            Key::SubtitlesForDeaf | Key::ForeignParts | Key::SpecialSubtitles | Key::FurtherSubtitles => {
                !self.no_subtitles()
            }
            Key::SoundLanguages
            | Key::SoundTracks
            | Key::Commentaries
            | Key::SoundForBlind
            | Key::MusicOnly
            | Key::PictureInPicture
            | Key::SubtitleLanguages
            | Key::Cuts
            | Key::Extras => true,
        }
    }

    fn everything(&self) -> bool {
        self.scope == Some(Scope::Everything)
    }

    fn no_subtitles(&self) -> bool {
        self.subtitle_languages == Some(SubtitleLanguages::None)
    }

    /// The sound language that plays first without a question, because no other can be kept.
    fn only_sound_language(&self) -> Option<&Language> {
        match self.kept_languages(Key::FirstLanguage) {
            Some([only]) => Some(only),
            _ => None,
        }
    }

    /// Every language of the group, also under a hidden key, in the order of `Key` and of each list.
    fn named(&self) -> Vec<&Language> {
        let mut named = Vec::new();
        if let Some(SoundLanguages::List(list)) = &self.sound_languages {
            named.extend(list);
        }
        named.extend(&self.first_language);
        if let Some(FirstSubtitles::Language(language)) = &self.first_subtitles {
            named.push(language);
        }
        if let Some(SubtitleLanguages::List(list)) = &self.subtitle_languages {
            named.extend(list);
        }
        named
    }

    /// `answers`, or None while a question is open.
    fn resolved(&self) -> Option<Answers> {
        self.scope?;
        let hidden = if self.everything() { KeepOrLeave::Keep } else { KeepOrLeave::LeaveOut };
        Some(Answers {
            sound_languages: self.given(Key::SoundLanguages, &self.sound_languages, SoundLanguages::Every)?,
            sound_tracks: self.given(Key::SoundTracks, &self.sound_tracks, SoundTracks::Every)?,
            commentaries: self.given(Key::Commentaries, &self.commentaries, hidden)?,
            sound_for_blind: self.given(Key::SoundForBlind, &self.sound_for_blind, hidden)?,
            music_only: self.given(Key::MusicOnly, &self.music_only, hidden)?,
            picture_in_picture: self.given(Key::PictureInPicture, &self.picture_in_picture, hidden)?,
            simpler_copy: self.given(Key::SimplerCopy, &self.simpler_copy, hidden)?,
            same_track_twice: self.given(Key::SameTrackTwice, &self.same_track_twice, hidden)?,
            first_language: self.only_sound_language().or(self.first_language.as_ref())?.clone(),
            first_track: self.first_track?,
            first_subtitles: self.given(Key::FirstSubtitles, &self.first_subtitles, FirstSubtitles::None)?,
            subtitle_languages: self.given(Key::SubtitleLanguages, &self.subtitle_languages, SubtitleLanguages::Every)?,
            subtitles_for_deaf: self.given(Key::SubtitlesForDeaf, &self.subtitles_for_deaf, DeafSubtitles::Both)?,
            foreign_parts: self.given(Key::ForeignParts, &self.foreign_parts, hidden)?,
            special_subtitles: self.given(Key::SpecialSubtitles, &self.special_subtitles, hidden)?,
            further_subtitles: self.given(Key::FurtherSubtitles, &self.further_subtitles, hidden)?,
            cuts: self.given(Key::Cuts, &self.cuts, Cuts::Every)?,
            extras: self.given(Key::Extras, &self.extras, hidden)?,
            picture_3d: self.given(Key::Picture3d, &self.picture_3d, KeepOrLeave::LeaveOut)?,
            before_choices: false,
        })
    }

    /// The stored answer of a question that is shown, None while it is open; `hidden` for one that is not shown.
    fn given<T: Clone>(&self, key: Key, stored: &Option<T>, hidden: T) -> Option<T> {
        if self.is_shown(key) {
            stored.clone()
        } else {
            Some(hidden)
        }
    }
}

/// `sound_languages` as an empty list.
const NO_SOUND_LANGUAGE: &str = "With no language chosen, every movie would be without sound. Choose at least one \
                                 language, or every language on the disc.";
/// `subtitle_languages` as an empty list.
const NO_SUBTITLE_LANGUAGE: &str = "With no language chosen, no movie would have subtitles. Choose at least one \
                                    language, every language on the disc, or no subtitles.";

/// The refusal of a first language that is not kept; None for a code that nobody knows, which has its own sentence.
fn cannot_play_first(language: &Language) -> Option<String> {
    match language {
        Language::Own => {
            Some("The movie's own language cannot play first, because sound in it is not kept.".to_string())
        }
        Language::Code(code) => language_name(code)
            .map(|name| format!("{name} cannot play first, because sound in {name} is not kept.")),
    }
}

/// The same for the first subtitles.
fn cannot_show(language: &Language) -> Option<String> {
    match language {
        Language::Own => Some(
            "Subtitles in the movie's own language cannot show by themselves, because they are not kept.".to_string(),
        ),
        Language::Code(code) => language_name(code).map(|name| {
            format!("Subtitles in {name} cannot show by themselves, because subtitles in {name} are not kept.")
        }),
    }
}

/// The words of a key in the design's table. The four keys of languages take codes too.
fn words(key: Key) -> &'static [&'static str] {
    match key {
        Key::Scope => &["everything", "choose"],
        Key::SoundLanguages => &["every"],
        Key::SoundTracks => &["every", "first"],
        Key::FirstLanguage => &["own"],
        Key::FirstTrack => &["speakers", "quality"],
        Key::FirstSubtitles => &["none", "own"],
        Key::SubtitleLanguages => &["every", "none"],
        Key::SubtitlesForDeaf => &["both", "ordinary", "for_deaf"],
        Key::Cuts => &["every", "longest", "cinema"],
        Key::Commentaries
        | Key::SoundForBlind
        | Key::MusicOnly
        | Key::PictureInPicture
        | Key::SimplerCopy
        | Key::SameTrackTwice
        | Key::ForeignParts
        | Key::SpecialSubtitles
        | Key::FurtherSubtitles
        | Key::Extras
        | Key::Picture3d => &["keep", "leave_out"],
    }
}

/// The JSON of one answer given as text. A comma at the end of a list of languages is no language of its own.
fn stored_value(key: Key, text: &str) -> Result<Value, String> {
    let text = match key {
        Key::SoundLanguages | Key::FirstLanguage | Key::FirstSubtitles | Key::SubtitleLanguages => {
            text.trim_start().trim_end_matches(|end: char| end == ',' || end.is_whitespace())
        }
        _ => text.trim(),
    };
    if let Some(word) = words(key).iter().find(|word| word.eq_ignore_ascii_case(text)) {
        return Ok(Value::from(*word));
    }
    match key {
        Key::SoundLanguages | Key::SubtitleLanguages => {
            Ok(text.split(',').map(str::trim).filter(|language| !language.is_empty()).collect())
        }
        Key::FirstLanguage if text.is_empty() => Err(NOT_FIRST_LANGUAGE.to_string()),
        Key::FirstSubtitles if text.is_empty() => Err(NOT_FIRST_SUBTITLES.to_string()),
        Key::FirstLanguage | Key::FirstSubtitles => Ok(Value::from(text)),
        _ => {
            let quoted: Vec<String> = words(key).iter().map(|word| format!("\"{word}\"")).collect();
            let (last, others) = quoted.split_last().ok_or("a key without words")?;
            Err(format!("{} is {} or {last}, not \"{text}\"", key.as_str(), others.join(", ")))
        }
    }
}

const NOT_SOUND_LANGUAGES: &str = "sound_languages is \"every\", or a list of \"own\" and language codes";
const NOT_SUBTITLE_LANGUAGES: &str =
    "subtitle_languages is \"every\", \"none\", or a list of \"own\" and language codes";
const NOT_FIRST_LANGUAGE: &str = "first_language is \"own\" or one language code";
const NOT_FIRST_SUBTITLES: &str = "first_subtitles is \"none\", \"own\" or one language code";

impl Language {
    /// "own", or a code or name in its three-letter form; what `lang::find` does not know stays, in lower case.
    fn read(text: &str) -> Language {
        if text.eq_ignore_ascii_case("own") {
            Language::Own
        } else {
            Language::Code(find(text).unwrap_or_else(|| text.to_lowercase()))
        }
    }

    /// The languages of a JSON list, each once; None when an item is no text.
    fn read_list(list: &[Value]) -> Option<Vec<Language>> {
        let mut languages = Vec::new();
        for item in list {
            let language = Language::read(item.as_str()?);
            if !languages.contains(&language) {
                languages.push(language);
            }
        }
        Some(languages)
    }
}

impl serde::Serialize for Language {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Language::Own => "own",
            Language::Code(code) => code,
        })
    }
}

impl<'de> serde::Deserialize<'de> for Language {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Language, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) => Ok(Language::read(&text)),
            _ => Err(D::Error::custom(NOT_FIRST_LANGUAGE)),
        }
    }
}

impl serde::Serialize for SoundLanguages {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            SoundLanguages::Every => serializer.serialize_str("every"),
            SoundLanguages::List(list) => list.serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for SoundLanguages {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<SoundLanguages, D::Error> {
        let read = match Value::deserialize(deserializer)? {
            Value::String(text) if text.eq_ignore_ascii_case("every") => Some(SoundLanguages::Every),
            Value::Array(list) => Language::read_list(&list).map(SoundLanguages::List),
            _ => None,
        };
        read.ok_or_else(|| D::Error::custom(NOT_SOUND_LANGUAGES))
    }
}

impl serde::Serialize for SubtitleLanguages {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            SubtitleLanguages::Every => serializer.serialize_str("every"),
            SubtitleLanguages::None => serializer.serialize_str("none"),
            SubtitleLanguages::List(list) => list.serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for SubtitleLanguages {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<SubtitleLanguages, D::Error> {
        let read = match Value::deserialize(deserializer)? {
            Value::String(text) if text.eq_ignore_ascii_case("every") => Some(SubtitleLanguages::Every),
            Value::String(text) if text.eq_ignore_ascii_case("none") => Some(SubtitleLanguages::None),
            Value::Array(list) => Language::read_list(&list).map(SubtitleLanguages::List),
            _ => None,
        };
        read.ok_or_else(|| D::Error::custom(NOT_SUBTITLE_LANGUAGES))
    }
}

impl serde::Serialize for FirstSubtitles {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            FirstSubtitles::None => serializer.serialize_str("none"),
            FirstSubtitles::Language(language) => language.serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for FirstSubtitles {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<FirstSubtitles, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) if text.eq_ignore_ascii_case("none") => Ok(FirstSubtitles::None),
            Value::String(text) => Ok(FirstSubtitles::Language(Language::read(&text))),
            _ => Err(D::Error::custom(NOT_FIRST_SUBTITLES)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep::{todays_answers, Offer};
    use crate::settings::Settings;

    /// The design's table of part 6: every key with its values as JSON. A key of languages has one of each form.
    const VALUES: [(Key, &[&str]); 20] = [
        (Key::Scope, &[r#""everything""#, r#""choose""#]),
        (Key::SoundLanguages, &[r#""every""#, r#"["own","deu"]"#, r#"["eng"]"#]),
        (Key::SoundTracks, &[r#""every""#, r#""first""#]),
        (Key::Commentaries, KEEP_OR_LEAVE),
        (Key::SoundForBlind, KEEP_OR_LEAVE),
        (Key::MusicOnly, KEEP_OR_LEAVE),
        (Key::PictureInPicture, KEEP_OR_LEAVE),
        (Key::SimplerCopy, KEEP_OR_LEAVE),
        (Key::SameTrackTwice, KEEP_OR_LEAVE),
        (Key::FirstLanguage, &[r#""own""#, r#""deu""#]),
        (Key::FirstTrack, &[r#""speakers""#, r#""quality""#]),
        (Key::FirstSubtitles, &[r#""none""#, r#""own""#, r#""deu""#]),
        (Key::SubtitleLanguages, &[r#""every""#, r#""none""#, r#"["own","deu"]"#, r#"["eng"]"#]),
        (Key::SubtitlesForDeaf, &[r#""both""#, r#""ordinary""#, r#""for_deaf""#]),
        (Key::ForeignParts, KEEP_OR_LEAVE),
        (Key::SpecialSubtitles, KEEP_OR_LEAVE),
        (Key::FurtherSubtitles, KEEP_OR_LEAVE),
        (Key::Cuts, &[r#""every""#, r#""longest""#, r#""cinema""#]),
        (Key::Extras, KEEP_OR_LEAVE),
        (Key::Picture3d, KEEP_OR_LEAVE),
    ];
    const KEEP_OR_LEAVE: &[&str] = &[r#""keep""#, r#""leave_out""#];

    /// A group with one key, read from JSON.
    fn read(key: Key, value: &str) -> Result<Keep, String> {
        serde_json::from_str(&format!(r#"{{"{}":{value}}}"#, key.as_str())).map_err(|err| err.to_string())
    }

    /// The owner's answers with some of them changed, None for one taken back.
    fn todays_with(changes: &[(Key, Option<&str>)]) -> Keep {
        let mut keep = todays_answers();
        for (key, value) in changes {
            keep.set(*key, *value).unwrap();
        }
        keep
    }

    fn code(code: &str) -> Language {
        Language::Code(code.to_string())
    }

    #[test]
    fn the_group_is_the_design_s_part_6() {
        let nulls: Vec<String> = Key::ALL.iter().map(|key| format!(r#""{}":null"#, key.as_str())).collect();
        let fresh = format!(r#"{{{},"asked":null}}"#, nulls.join(","));
        assert_eq!(serde_json::to_string(&Keep::default()).unwrap(), fresh);
        assert_eq!(serde_json::from_str::<Keep>("{}").unwrap(), Keep::default());
        assert_eq!(VALUES.map(|(key, _)| key), Key::ALL);
        for (key, values) in VALUES {
            for value in values {
                let written = serde_json::to_string(&read(key, value).unwrap()).unwrap();
                let one = |text: &str| format!(r#""{}":{text}"#, key.as_str());
                assert_eq!(written, fresh.replace(&one("null"), &one(value)));
            }
        }
        assert_eq!(serde_json::from_str::<Keep>(r#"{"asked":1}"#).unwrap(), Keep { asked: Some(1), ..Keep::default() });
        assert!(read(Key::Commentaries, r#""yes""#).is_err());
        assert!(serde_json::from_str::<Keep>(r#"{"commentary":"keep"}"#).is_err());
        for key in [Key::SoundLanguages, Key::SubtitleLanguages] {
            assert_eq!(read(key, r#"["de","GER","own","Own"]"#), read(key, r#"["deu","own"]"#));
        }
        assert_eq!(read(Key::FirstLanguage, r#""GER""#).unwrap().first_language, Some(code("deu")));
        for (key, word, any_case) in [
            (Key::FirstSubtitles, r#""none""#, r#""None""#),
            (Key::SubtitleLanguages, r#""none""#, r#""None""#),
            (Key::SubtitleLanguages, r#""every""#, r#""Every""#),
            (Key::SoundLanguages, r#""every""#, r#""Every""#),
        ] {
            assert_eq!(read(key, any_case), read(key, word));
        }
        for (key, wrong, sentence) in [
            (Key::SoundLanguages, r#""deu""#, r#"is "every", or a list of "own" and language codes"#),
            (Key::SoundLanguages, "[5]", r#"is "every", or a list of "own" and language codes"#),
            (Key::SubtitleLanguages, "{}", r#"is "every", "none", or a list of "own" and language codes"#),
            (Key::FirstLanguage, r#"["own"]"#, r#"is "own" or one language code"#),
            (Key::FirstSubtitles, "5", r#"is "none", "own" or one language code"#),
        ] {
            let refused = read(key, wrong).unwrap_err();
            assert!(refused.starts_with(&format!("{} {sentence}", key.as_str())), "{refused}");
        }
    }

    #[test]
    fn the_owner_s_answers_are_todays_rules() {
        let answers = todays_answers().answers().unwrap();
        assert!(!answers.before_choices);
        assert_eq!(Answers { before_choices: true, ..answers }, Answers::before_choices(&Settings::default()));
    }

    #[test]
    fn a_hidden_question_has_the_design_s_value() {
        let today = todays_answers().answers().unwrap();
        // Everything: also what is stored under a hidden key counts for nothing.
        let everything = [(Key::Scope, Some("everything")), (Key::SoundTracks, Some("first"))];
        let every_kind = Answers {
            sound_languages: SoundLanguages::Every,
            sound_tracks: SoundTracks::Every,
            commentaries: KeepOrLeave::Keep,
            sound_for_blind: KeepOrLeave::Keep,
            music_only: KeepOrLeave::Keep,
            picture_in_picture: KeepOrLeave::Keep,
            simpler_copy: KeepOrLeave::Keep,
            same_track_twice: KeepOrLeave::Keep,
            subtitle_languages: SubtitleLanguages::Every,
            subtitles_for_deaf: DeafSubtitles::Both,
            foreign_parts: KeepOrLeave::Keep,
            special_subtitles: KeepOrLeave::Keep,
            further_subtitles: KeepOrLeave::Keep,
            cuts: Cuts::Every,
            extras: KeepOrLeave::Keep,
            ..today.clone()
        };
        assert_eq!(todays_with(&everything).answers().unwrap(), every_kind);
        let mut other = todays_with(&everything);
        other.subtitle_languages = Some(SubtitleLanguages::None);
        other.sound_languages = Some(SoundLanguages::List(vec![code("deu")]));
        assert_eq!(other.answers().unwrap(), every_kind);

        let copies = [(Key::SimplerCopy, Some("keep")), (Key::SameTrackTwice, Some("keep"))];
        let kept = todays_with(&copies).answers().unwrap();
        assert_eq!((kept.simpler_copy, kept.same_track_twice), (KeepOrLeave::Keep, KeepOrLeave::Keep));
        let mut one_track = todays_with(&copies);
        one_track.sound_tracks = Some(SoundTracks::First);
        assert_eq!(one_track.answers().unwrap(), Answers { sound_tracks: SoundTracks::First, ..today.clone() });

        for one in [r#"["deu"]"#, r#"["deu","ger"]"#] {
            let sound_languages = read(Key::SoundLanguages, one).unwrap().sound_languages;
            let one_language = Keep { sound_languages, ..todays_answers() };
            let answers = one_language.answers().unwrap();
            assert_eq!(answers.sound_languages, SoundLanguages::List(vec![code("deu")]));
            assert_eq!(answers.first_language, code("deu"));
        }

        // No subtitles: under each hidden key stands something other than its hidden value.
        let none = todays_with(&[
            (Key::SubtitleLanguages, Some("none")),
            (Key::SubtitlesForDeaf, Some("ordinary")),
            (Key::SpecialSubtitles, Some("keep")),
            (Key::FurtherSubtitles, Some("keep")),
        ]);
        let expected = Answers {
            subtitle_languages: SubtitleLanguages::None,
            first_subtitles: FirstSubtitles::None,
            foreign_parts: KeepOrLeave::LeaveOut,
            ..today.clone()
        };
        assert_eq!(none.answers().unwrap(), expected);
        let hidden = [
            Key::FirstSubtitles, Key::SubtitlesForDeaf, Key::ForeignParts, Key::SpecialSubtitles, Key::FurtherSubtitles,
        ];
        let others: Vec<Key> = Key::ALL[..19].iter().copied().filter(|key| !hidden.contains(key)).collect();
        assert_eq!(none.shown(), others);
        let mut without = none.clone();
        for key in hidden {
            without.set(key, None).unwrap();
        }
        assert_eq!((without.shown(), without.open()), (others, vec![]));
        assert_eq!(without.answers().unwrap(), expected);

        // The 3D picture is not asked about yet, so an answer to it counts for nothing.
        let not_yet = todays_with(&[(Key::Extras, Some("keep")), (Key::Picture3d, Some("keep"))]);
        assert_eq!(not_yet.answers().unwrap(), Answers { extras: KeepOrLeave::Keep, ..today });
        // Everything keeps the extras, whatever is stored under the hidden key.
        let mut everything = todays_with(&everything);
        everything.set(Key::Extras, Some("leave_out")).unwrap();
        assert_eq!(everything.answers().unwrap(), every_kind);
        assert!(!everything.shown().contains(&Key::Extras));
    }

    /// The design's part 9.7 and KO-4: the table of what an installation from before the question on extras gets.
    #[test]
    fn an_update_asks_nothing_and_changes_nothing() {
        let from = |asked, scope, extras: Option<&str>| {
            let mut keep = Keep { asked, ..todays_answers() };
            keep.set(Key::Scope, Some(scope)).unwrap();
            keep.set(Key::Extras, extras).unwrap();
            keep
        };
        let kept = |keep: &Keep| keep.answers().map(|answers| answers.extras);
        let none: Vec<Key> = Vec::new();

        // Never asked and choosing: it is open, so discs wait.
        let new = from(None, "choose", None);
        assert_eq!((new.open(), new.unasked(), new.news()), (vec![Key::Extras], none.clone(), None));
        assert_eq!(new.answers(), Err(vec![Key::Extras]));

        // Asked before the question was there and choosing: nothing is open, and the extras stay out.
        let before = from(Some(1), "choose", None);
        assert_eq!((before.open(), before.unasked()), (none.clone(), vec![Key::Extras]));
        assert_eq!((kept(&before), before.news()), (Ok(KeepOrLeave::LeaveOut), Some(News::Extras)));
        let todays = todays_answers().answers().unwrap();
        assert_eq!(before.answers(), Ok(todays), "nothing else changes");

        // The same with everything: it is answered already, whatever is stored, and the user is told.
        for extras in [None, Some("keep"), Some("leave_out")] {
            let everything = from(Some(1), "everything", extras);
            assert_eq!((everything.open(), everything.unasked()), (none.clone(), none.clone()), "{extras:?}");
            assert_eq!(kept(&everything), Ok(KeepOrLeave::Keep), "{extras:?}");
            assert_eq!(everything.news(), Some(News::ExtrasByEverything), "{extras:?}");
        }

        // An answer counts, and there is nothing to tell.
        for asked in [Some(1), Some(2)] {
            for (word, answer) in [("keep", KeepOrLeave::Keep), ("leave_out", KeepOrLeave::LeaveOut)] {
                let answered = from(asked, "choose", Some(word));
                assert_eq!((answered.open(), answered.unasked(), answered.news()), (none.clone(), none.clone(), None));
                assert_eq!(kept(&answered), Ok(answer), "{asked:?} {word}");
            }
        }

        // Everything, chosen by a new installation or since the question is there, has nothing to tell either.
        for asked in [None, Some(2)] {
            for extras in [None, Some("leave_out")] {
                let everything = from(asked, "everything", extras);
                assert_eq!((everything.open(), everything.unasked()), (none.clone(), none.clone()));
                assert_eq!((kept(&everything), everything.news()), (Ok(KeepOrLeave::Keep), None), "{asked:?}");
            }
        }

        assert_eq!(
            News::Extras.text(),
            "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say what \
             you want, they are left out as before. Answer with lazymkvctl keep ask."
        );
        assert_eq!(
            News::ExtrasByEverything.text(),
            "lazymkv can now keep the extras of a disc. You chose to keep everything, so it keeps them from now on, \
             each as a file of its own. Copying a disc takes longer."
        );
    }

    /// A program with a button for the questions says the news without the command. Without a question both are one.
    #[test]
    fn the_news_can_be_said_without_the_command() {
        assert_eq!(
            News::Extras.said(),
            "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say what \
             you want, they are left out as before."
        );
        assert_eq!(News::Extras.text(), format!("{} Answer with lazymkvctl keep ask.", News::Extras.said()));
        assert_eq!(News::ExtrasByEverything.said(), News::ExtrasByEverything.text());
    }

    #[test]
    fn open_questions_are_those_shown_and_not_answered() {
        let fresh = Keep::default();
        assert_eq!(fresh.open(), Key::ALL[..19]);
        assert_eq!(fresh.shown(), fresh.open());
        assert_eq!(fresh.answers(), Err(fresh.open()));
        let everything = Keep { scope: Some(Scope::Everything), ..Keep::default() };
        assert_eq!(everything.open(), [Key::FirstLanguage, Key::FirstTrack, Key::FirstSubtitles]);
        assert_eq!(everything.shown(), [Key::Scope, Key::FirstLanguage, Key::FirstTrack, Key::FirstSubtitles]);
        assert_eq!(todays_answers().open(), []);
        assert_eq!(todays_answers().shown(), Key::ALL[..19]);
        for key in todays_answers().shown() {
            assert_eq!(todays_with(&[(key, None)]).answers(), Err(vec![key]));
        }
        // An answer hides a question, and an answer that makes it appear opens it.
        let one = todays_with(&[(Key::SoundLanguages, Some("deu")), (Key::FirstLanguage, None)]);
        assert_eq!(one.open(), []);
        assert_eq!(Keep { sound_languages: Some(SoundLanguages::Every), ..one }.open(), [Key::FirstLanguage]);
    }

    /// KP3-R4, with a made-up set in which the question on versions came second.
    #[test]
    fn a_later_question_stops_nobody_who_had_answered_everything() {
        let mut set = questions().to_vec();
        for question in set.iter_mut().filter(|question| question.key == Key::Cuts) {
            (question.since, question.before) = (2, Some("longest"));
        }
        let group = |asked, scope| Keep { asked, scope: Some(scope), cuts: None, ..todays_answers() };
        let today = todays_answers().answers().unwrap();

        let earlier = group(Some(1), Scope::Choose);
        assert_eq!((earlier.open_in(&set), earlier.unasked_in(&set)), (vec![], vec![Key::Cuts]));
        assert_eq!(earlier.answers_in(&set), Ok(Answers { cuts: Cuts::Longest, ..today.clone() }));
        for asked in [None, Some(2)] {
            let open = group(asked, Scope::Choose);
            assert_eq!((open.open_in(&set), open.unasked_in(&set)), (vec![Key::Cuts], vec![]));
            assert_eq!(open.answers_in(&set), Err(vec![Key::Cuts]));
        }
        for asked in [None, Some(1), Some(2)] {
            let everything = group(asked, Scope::Everything);
            assert_eq!((everything.open_in(&set), everything.unasked_in(&set)), (vec![], vec![]));
            assert_eq!(everything.answers_in(&set).unwrap().cuts, Cuts::Every);
        }

        // Beside it a question of the first set is open as before, and an answer that is there counts.
        let other = Keep { commentaries: None, ..earlier.clone() };
        assert_eq!((other.open_in(&set), other.unasked_in(&set)), (vec![Key::Commentaries], vec![Key::Cuts]));
        assert_eq!(other.answers_in(&set), Err(vec![Key::Commentaries]));
        assert_eq!((todays_answers().unasked_in(&set), todays_answers().answers_in(&set)), (vec![], Ok(today)));
        // In today's set the question on versions came with the first one.
        assert_eq!((earlier.open(), earlier.unasked()), (vec![Key::Cuts], vec![]));
    }

    #[test]
    fn going_back_to_choosing_finds_the_earlier_answers() {
        let mut keep = todays_answers();
        keep.set(Key::Scope, Some("everything")).unwrap();
        assert_ne!(keep, todays_answers());
        keep.set(Key::Scope, Some("choose")).unwrap();
        assert_eq!(keep.open(), []);
        assert_eq!(keep, todays_answers());
    }

    /// KP3-E3: what `first_language` and `first_subtitles` can be.
    #[test]
    fn only_a_language_that_is_kept_can_be_the_first() {
        let keys = [Key::FirstLanguage, Key::FirstSubtitles];
        let kept = |changes: &[(Key, Option<&str>)]| {
            let keep = todays_with(changes);
            keys.map(|key| keep.kept_languages(key).map(<[Language]>::to_vec))
        };
        let both = |value| [(Key::SoundLanguages, value), (Key::SubtitleLanguages, value)];
        for (list, languages) in
            [("deu,fra", vec![code("deu"), code("fra")]), ("deu,own", vec![code("deu"), Language::Own])]
        {
            assert_eq!(kept(&both(Some(list))), [Some(languages.clone()), Some(languages)]);
        }
        assert_eq!(kept(&both(Some("every"))), [None, None]);
        assert_eq!(kept(&both(None)), [None, None]);
        assert_eq!(kept(&[(Key::Scope, Some("everything"))]), [None, None]);
        // While `scope` is open the lists count, and without subtitles none can show.
        assert_eq!(kept(&[(Key::Scope, None)]), [Some(vec![Language::Own, code("eng")]), Some(vec![code("eng")])]);
        assert_eq!(kept(&[(Key::SubtitleLanguages, Some("none"))])[1], Some(vec![]));
    }

    #[test]
    fn every_refusal_is_a_plain_sentence() {
        let problems = |changes: &[(Key, Option<&str>)]| todays_with(changes).problems();
        let none: [&str; 0] = [];
        assert_eq!(todays_answers().problems(), none);
        assert_eq!(Keep::default().problems(), none);
        assert_eq!(
            problems(&[(Key::SoundLanguages, Some("")), (Key::FirstLanguage, None)]),
            ["With no language chosen, every movie would be without sound. Choose at least one language, or every \
              language on the disc."]
        );
        assert_eq!(
            problems(&[(Key::SubtitleLanguages, Some("")), (Key::FirstSubtitles, None)]),
            ["With no language chosen, no movie would have subtitles. Choose at least one language, every language on \
              the disc, or no subtitles."]
        );
        assert_eq!(
            problems(&[(Key::FirstLanguage, Some("deu"))]),
            ["German cannot play first, because sound in German is not kept."]
        );
        assert_eq!(
            problems(&[(Key::SoundLanguages, Some("deu,eng"))]),
            ["The movie's own language cannot play first, because sound in it is not kept."]
        );
        assert_eq!(
            problems(&[(Key::FirstSubtitles, Some("deu"))]),
            ["Subtitles in German cannot show by themselves, because subtitles in German are not kept."]
        );
        assert_eq!(
            problems(&[(Key::FirstSubtitles, Some("own"))]),
            ["Subtitles in the movie's own language cannot show by themselves, because they are not kept."]
        );
        // A code nobody knows, in any key and each once, after the others.
        assert_eq!(
            problems(&[
                (Key::SoundLanguages, Some("XX,deu,qqq")),
                (Key::FirstSubtitles, Some("yy")),
                (Key::SubtitleLanguages, Some("eng,xx")),
            ]),
            [
                "The movie's own language cannot play first, because sound in it is not kept.",
                "\"xx\" is not a language lazymkv knows.",
                "\"qqq\" is not a language lazymkv knows.",
                "\"yy\" is not a language lazymkv knows.",
            ]
        );
        // A first language that is hidden or empty, and a list without the movie's own language (KC-10).
        assert_eq!(problems(&[(Key::SoundLanguages, Some("deu"))]), none);
        assert_eq!(problems(&[(Key::FirstLanguage, None)]), none);
        assert_eq!(problems(&[(Key::SubtitleLanguages, Some("none"))]), none);
        assert_eq!(problems(&[(Key::Scope, Some("everything")), (Key::FirstLanguage, Some("fra"))]), none);
        assert_eq!(problems(&[(Key::SoundLanguages, Some("every")), (Key::FirstLanguage, Some("fra"))]), none);
    }

    #[test]
    fn set_reads_what_value_writes() {
        for (key, values) in VALUES {
            for value in values {
                let stored = read(key, value).unwrap();
                let mut keep = Keep::default();
                keep.set(key, stored.value(key).as_deref()).unwrap();
                assert_eq!(keep, stored, "{} {value}", key.as_str());
                keep.set(key, None).unwrap();
                assert_eq!((keep.value(key), keep), (None, Keep::default()));
            }
        }
        let mut keep = Keep::default();
        keep.set(Key::SoundLanguages, Some("own,German")).unwrap();
        assert_eq!(keep.sound_languages, Some(SoundLanguages::List(vec![Language::Own, code("deu")])));
        assert_eq!(keep.value(Key::SoundLanguages).as_deref(), Some("own,deu"));
        keep.set(Key::SoundLanguages, Some("fr, Every")).unwrap();
        assert_eq!(keep.problems(), ["\"every\" is not a language lazymkv knows."]);
        keep.set(Key::SoundLanguages, Some("Every")).unwrap();
        assert_eq!(keep.sound_languages, Some(SoundLanguages::Every));
        let before = keep.clone();
        for (key, sentence) in [
            (Key::Commentaries, "commentaries is \"keep\" or \"leave_out\", not \"maybe\""),
            (Key::Cuts, "cuts is \"every\", \"longest\" or \"cinema\", not \"maybe\""),
        ] {
            assert_eq!(keep.set(key, Some("maybe")), Err(sentence.to_string()));
        }
        for (key, sentence) in [
            (Key::FirstLanguage, "first_language is \"own\" or one language code"),
            (Key::FirstSubtitles, "first_subtitles is \"none\", \"own\" or one language code"),
        ] {
            for empty in ["", " "] {
                assert_eq!(keep.set(key, Some(empty)), Err(sentence.to_string()));
            }
        }
        assert_eq!(keep, before);
    }

    /// A comma at the end of a list is no language of its own, also where the list is one language or one word.
    #[test]
    fn a_comma_at_the_end_names_no_language() {
        let set = |key, text| {
            let mut keep = Keep::default();
            keep.set(key, Some(text)).map(|()| (keep.value(key).unwrap(), keep.problems().len()))
        };
        for (key, text, stored) in [
            (Key::SoundLanguages, "own,German,", "own,deu"),
            (Key::SoundLanguages, "every,", "every"),
            (Key::SubtitleLanguages, "None ,", "none"),
            (Key::FirstLanguage, "German,", "deu"),
            (Key::FirstLanguage, "own, ", "own"),
            (Key::FirstSubtitles, "German , ,", "deu"),
            (Key::FirstSubtitles, "none,", "none"),
        ] {
            assert_eq!(set(key, text), Ok((stored.to_string(), 0)), "{} {text}", key.as_str());
        }
        for key in [Key::FirstLanguage, Key::FirstSubtitles] {
            assert_eq!(set(key, ","), set(key, ""));
            assert!(set(key, ",").is_err());
        }
        // Two languages stay one word that nobody knows, and the other keys take no comma.
        let mut keep = Keep::default();
        keep.set(Key::FirstLanguage, Some("deu,eng,")).unwrap();
        assert_eq!(keep.problems(), ["\"deu,eng\" is not a language lazymkv knows."]);
        assert!(set(Key::Commentaries, "keep,").is_err());
    }

    /// A value that is added to an enum, to `words` or to the answers of its question, and not to the other two, fails
    /// here. What serde knows stands in its refusal: "unknown variant `maybe`, expected one of `every`, `longest`, ..".
    #[test]
    fn serde_set_and_the_questions_know_the_same_words() {
        let of_languages = [Key::SoundLanguages, Key::FirstLanguage, Key::FirstSubtitles, Key::SubtitleLanguages];
        for key in Key::ALL.into_iter().filter(|key| !of_languages.contains(key)) {
            let refused = read(key, r#""maybe""#).unwrap_err();
            let named: Vec<&str> = refused.split('`').skip(1).step_by(2).collect();
            assert_eq!(named, [&["maybe"][..], words(key)].concat(), "{refused}");
        }
        for question in questions() {
            let offered: Vec<&str> = question
                .offers
                .iter()
                .filter_map(|offer| match offer {
                    Offer::Answer { value, .. } => Some(*value),
                    Offer::AnyLanguage | Offer::KeptLanguages => None,
                })
                .collect();
            if of_languages.contains(&question.key) {
                assert!(offered.contains(&"own") && words(question.key).iter().all(|word| offered.contains(word)));
            } else {
                assert_eq!(offered, words(question.key));
            }
            // What a later question's `before` says is one of its answers (KP3-R4).
            assert!(question.before.is_none_or(|before| offered.contains(&before)));
            assert_eq!(question.before.is_some(), question.since > 1, "{}", question.key.as_str());
            for value in offered {
                let mut keep = Keep::default();
                keep.set(question.key, Some(value)).unwrap();
                assert_eq!((keep.value(question.key).as_deref(), keep.problems()), (Some(value), vec![]));
            }
        }
    }
}
