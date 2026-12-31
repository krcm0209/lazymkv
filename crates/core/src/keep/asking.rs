//! The rules of asking the questions on what to keep, which both programs that ask them share: the lines under a
//! question, an answer in the question's words, which values cannot be given, and what is saved.

use super::{FirstSubtitles, Keep, Key, Language, Offer, Question};
use crate::lang::language_name;
use serde_json::{json, Map, Value};

/// One line under a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// An answer: the word `Keep::set` takes, its label, and what it gives.
    Answer { value: String, label: String, gives: &'static str },
    /// The name or the code of any language is an answer too.
    AnyLanguage,
}

/// The lines under `question` in the design's order, with the languages that the answers of `keep` leave. "own" is
/// offered only where it can be kept (KP3-E3).
pub fn choices(question: &Question, keep: &Keep) -> Vec<Choice> {
    let kept = keep.kept_languages(question.key);
    let mut choices = Vec::new();
    for offer in question.offers {
        match (*offer, kept) {
            (Offer::Answer { value: "own", .. }, Some(kept)) if !kept.contains(&Language::Own) => {}
            (Offer::Answer { value, label, gives }, _) => {
                choices.push(Choice::Answer { value: value.to_string(), label: label.to_string(), gives });
            }
            (Offer::AnyLanguage, _) | (Offer::KeptLanguages, None) => choices.push(Choice::AnyLanguage),
            (Offer::KeptLanguages, Some(kept)) => choices.extend(kept.iter().filter_map(|language| match language {
                Language::Own => None,
                Language::Code(code) => {
                    let label = format!("{}.", language_name(code).unwrap_or(code));
                    Some(Choice::Answer { value: code.clone(), label, gives: "" })
                }
            })),
        }
    }
    choices
}

/// One value of `question` in the question's own words, or the name of the language, without a full stop.
pub fn label<'a>(question: &Question, value: &'a str) -> &'a str {
    let own = question.offers.iter().find_map(|offer| match offer {
        Offer::Answer { value: offered, label, .. } if *offered == value => Some(label.trim_end_matches('.')),
        _ => None,
    });
    own.or_else(|| language_name(value)).unwrap_or(value)
}

/// The answer to `question` that `keep` holds, in the question's own words without a full stop; None while it is open.
pub fn answer_so_far(question: &Question, keep: &Keep) -> Option<String> {
    let value = keep.value(question.key)?;
    Some(value.split(',').map(|value| label(question, value)).collect::<Vec<_>>().join(", "))
}

/// Whether the answers on the languages still allow what `keep` holds for `key`, a question that is shown.
pub fn still_possible(keep: &Keep, key: Key) -> bool {
    let first = match (key, &keep.first_language, &keep.first_subtitles) {
        (Key::FirstLanguage, Some(first), _) => first,
        (Key::FirstSubtitles, _, Some(FirstSubtitles::Language(first))) => first,
        _ => return true,
    };
    keep.kept_languages(key).is_none_or(|kept| kept.contains(first))
}

/// Why `value` cannot be the answer to `key`, whatever the other answers are: a word that is none of the key's, no
/// language, or a language that nobody knows. What only the other answers do not allow is not said here.
pub fn faults(key: Key, value: &str) -> Vec<String> {
    let mut alone = Keep::default();
    match alone.set(key, Some(value)) {
        Ok(()) => alone.problems(),
        Err(message) => vec![message],
    }
}

/// These keys with their values as the settings store them, null for one that is open.
pub fn stored(keep: &Keep, keys: &[Key]) -> Map<String, Value> {
    let group = json!(keep);
    keys.iter().map(|key| (key.as_str().to_string(), group[key.as_str()].clone())).collect()
}

/// Whether `value` is an answer that no other goes with, "every" or "none".
pub fn stands_alone(value: &str) -> bool {
    ["every", "none"].contains(&value)
}

/// `value`, the answer to `question` as `Keep::value` gives it, with `one` put in (`on`) or taken out; None when
/// nothing is left. A question with one answer takes `one` in the place of the earlier answer. An answer that stands
/// alone drops the others, and another one drops it.
pub fn with_choice(question: &Question, value: Option<&str>, one: &str, on: bool) -> Option<String> {
    let mut values: Vec<&str> = value.map(|value| value.split(',').collect()).unwrap_or_default();
    if !on {
        values.retain(|value| *value != one);
    } else if !question.several || stands_alone(one) {
        values = vec![one];
    } else {
        values.retain(|value| !stands_alone(value));
        if !values.contains(&one) {
            values.push(one);
        }
    }
    Some(values.join(",")).filter(|values| !values.is_empty())
}

/// Whether other answers stand in `now` than in `before`. `asked`, which the engine sets itself, is none.
pub fn changed_elsewhere(before: &Keep, now: &Keep) -> bool {
    Key::ALL.iter().any(|key| now.value(*key) != before.value(*key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep::questions;

    fn question(key: Key) -> &'static Question {
        questions().iter().find(|question| question.key == key).unwrap()
    }

    #[test]
    fn one_choice_more_or_less() {
        let sound = question(Key::SoundLanguages);
        let put = |value: Option<&str>, one, on| with_choice(sound, value, one, on);
        assert_eq!(put(None, "eng", true).as_deref(), Some("eng"));
        assert_eq!(put(Some("eng"), "deu", true).as_deref(), Some("eng,deu"));
        assert_eq!(put(Some("eng,deu"), "every", true).as_deref(), Some("every"));
        assert_eq!(put(Some("every"), "deu", true).as_deref(), Some("deu"));
        assert_eq!(put(Some("deu"), "deu", false), None);
        assert_eq!(put(Some("eng,deu"), "deu", false).as_deref(), Some("eng"));
        assert_eq!(put(Some("eng,deu"), "eng", true).as_deref(), Some("eng,deu"));
        let commentaries = question(Key::Commentaries);
        assert_eq!(with_choice(commentaries, Some("keep"), "leave_out", true).as_deref(), Some("leave_out"));
        assert_eq!(with_choice(commentaries, Some("keep"), "leave_out", false).as_deref(), Some("keep"));
        let subtitles = question(Key::SubtitleLanguages);
        assert_eq!(with_choice(subtitles, Some("eng,deu"), "none", true).as_deref(), Some("none"));
        assert_eq!(with_choice(subtitles, Some("none"), "eng", true).as_deref(), Some("eng"));
    }
}
