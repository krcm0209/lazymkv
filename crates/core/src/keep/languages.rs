//! The languages one work keeps for one kind of track, and their order (the what-to-keep design, parts 6 and 9.2).
//! Two codes are one language when they share a code after `norm_lang`, when both are codes of the film's own
//! language, or when both are English.

use super::{Answers, Language, SoundLanguages};
use crate::lang::{is_english, is_no_language, norm_lang, Wanted};

/// The codes of one language, each as `canonical` gives it.
type Group = Vec<String>;

/// The languages one work keeps for one kind of track. `place` orders them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages {
    kept: Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kept {
    /// The languages of a list, the first one first.
    Listed(Vec<Group>),
    /// Every language. `leading` are the first language and then the film's own, one entry when they are the same,
    /// without one that nobody knows.
    Every { leading: Vec<Group> },
}

impl Languages {
    /// The sound languages of one work. A first language that a list does not hold changes nothing. With every
    /// language kept the film's own comes second, so that no dub plays before the film's own sound only because of its
    /// place on the disc (KP1-E21).
    pub fn of_sound(answers: &Answers, work: &Wanted) -> Languages {
        let own: Option<Group> = own_language(work).map(|codes| codes.iter().map(|code| canonical(code)).collect());
        let first = group_of_language(&answers.first_language, own.as_ref());
        let kept = match &answers.sound_languages {
            SoundLanguages::Every => {
                let own = own.filter(|own| Some(own) != first.as_ref());
                Kept::Every { leading: first.into_iter().chain(own).collect() }
            }
            SoundLanguages::List(list) => {
                let mut groups: Vec<Group> = Vec::new();
                for group in list.iter().filter_map(|language| group_of_language(language, own.as_ref())) {
                    if !groups.contains(&group) {
                        groups.push(group);
                    }
                }
                // A stable sort: the first language moves to the front and the list keeps its order.
                groups.sort_by_key(|group| Some(group) != first.as_ref());
                Kept::Listed(groups)
            }
        };
        Languages { kept }
    }

    /// Whether a track with this code is in a kept language. A code that names no language never is.
    pub fn contains(&self, code: &str) -> bool {
        if is_no_language(Some(code)) {
            return false;
        }
        match &self.kept {
            Kept::Listed(groups) => groups.iter().any(|group| group.contains(&canonical(code))),
            Kept::Every { .. } => true,
        }
    }

    /// `code`'s place among the languages, 0 for the first; None for a language that is not kept. A list orders its
    /// languages itself. When every language is kept, the first language and the film's own have the first places, also
    /// where the disc has neither; the others follow in the order of `disc`, the codes of the disc's tracks in disc
    /// order, and one that `disc` does not list stands after those it does.
    pub fn place(&self, code: &str, disc: &[&str]) -> Option<usize> {
        if !self.contains(code) {
            return None;
        }
        let wanted = canonical(code);
        match &self.kept {
            Kept::Listed(groups) => groups.iter().position(|group| group.contains(&wanted)),
            Kept::Every { leading } => {
                let led = |code: &String| leading.iter().position(|group| group.contains(code));
                if let Some(place) = led(&wanted) {
                    return Some(place);
                }
                // The film's own language, the only one of several codes, leads whenever it is known.
                let mut others: Vec<String> = Vec::new();
                for listed in disc.iter().filter(|code| !is_no_language(Some(code))) {
                    let listed = canonical(listed);
                    if led(&listed).is_none() && !others.contains(&listed) {
                        others.push(listed);
                    }
                }
                let among = others.iter().position(|other| *other == wanted).unwrap_or(others.len());
                Some(leading.len() + among)
            }
        }
    }
}

/// The codes of the film's own language, spelled as `Wanted.original` has them and not as `canonical` gives them;
/// `["eng"]` for an English work; None while unknown.
pub fn own_language(work: &Wanted) -> Option<Vec<String>> {
    if !work.original.is_empty() {
        return Some(work.original.clone());
    }
    let english = work.original_two_letter.as_deref().is_some_and(is_english);
    english.then(|| vec!["eng".to_string()])
}

/// One spelling for each code: "eng" for English, else what `norm_lang` gives.
fn canonical(code: &str) -> String {
    if is_english(code) {
        "eng".to_string()
    } else {
        norm_lang(Some(code))
    }
}

/// The language a canonical code belongs to.
fn group_of(code: String, own: Option<&Group>) -> Group {
    match own {
        Some(own) if own.contains(&code) => own.clone(),
        _ => vec![code],
    }
}

/// The language of one answer; None for the film's own while nobody knows it, and for a code that names none.
fn group_of_language(language: &Language, own: Option<&Group>) -> Option<Group> {
    match language {
        Language::Own => own.cloned(),
        Language::Code(code) if is_no_language(Some(code)) => None,
        Language::Code(code) => Some(group_of(canonical(code), own)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keep::{Answers, Language, SoundLanguages};
    use crate::lang::{wanted_languages, B_TO_T, ISO639};
    use crate::settings::Settings;

    fn sound(list: SoundLanguages, first: Language, original: Option<&str>) -> Languages {
        let answers = Answers {
            sound_languages: list,
            first_language: first,
            ..Answers::before_choices(&Settings::default())
        };
        Languages::of_sound(&answers, &wanted_languages(original))
    }

    fn code(code: &str) -> Language {
        Language::Code(code.to_string())
    }

    #[test]
    fn the_first_language_stands_first_then_the_list() {
        let list = SoundLanguages::List(vec![Language::Own, code("eng"), code("deu")]);
        let kept = sound(list, code("deu"), Some("es"));
        assert_eq!(kept.place("deu", &[]), Some(0));
        assert_eq!(kept.place("spa", &[]), Some(1));
        assert_eq!(kept.place("eng", &[]), Some(2));
        assert_eq!(kept.place("fra", &[]), None);
        assert!(!kept.contains("fra"));
    }

    #[test]
    fn own_and_its_code_are_one_language() {
        let kept = sound(SoundLanguages::List(vec![Language::Own, code("spa")]), Language::Own, Some("es"));
        assert_eq!(kept.place("spa", &[]), Some(0));
        assert_eq!(kept.place("eng", &[]), None);
    }

    #[test]
    fn both_three_letter_forms_are_one_language() {
        let german = sound(SoundLanguages::List(vec![code("deu")]), code("deu"), None);
        assert!(german.contains("ger") && german.contains("GER"));
        assert_eq!(german.place("ger", &[]), Some(0));
        let list = SoundLanguages::List(vec![Language::Own, code("yue"), code("jpn")]);
        let chinese = sound(list, Language::Own, Some("cn"));
        for three in ["zho", "chi", "yue"] {
            assert_eq!(chinese.place(three, &[]), Some(0), "{three}");
        }
        assert_eq!(chinese.place("jpn", &[]), Some(1));
        let every = sound(SoundLanguages::Every, code("eng"), Some("cn"));
        let disc = ["yue", "fra", "chi", "eng"];
        assert_eq!(every.place("yue", &disc), Some(1));
        assert_eq!(every.place("chi", &disc), Some(1));
        assert_eq!(every.place("fra", &disc), Some(2));
    }

    #[test]
    fn an_unknown_own_language_adds_nothing() {
        for original in [None, Some("xx"), Some("qq")] {
            assert_eq!(own_language(&wanted_languages(original)), None, "{original:?}");
            let kept = sound(SoundLanguages::List(vec![Language::Own]), Language::Own, original);
            for three in ["eng", "spa", "und", "qqq"] {
                assert!(!kept.contains(three), "{original:?} {three}");
                assert_eq!(kept.place(three, &[three]), None, "{original:?} {three}");
            }
            let every = sound(SoundLanguages::Every, Language::Own, original);
            assert_eq!(every.place("spa", &["spa", "eng"]), Some(0), "{original:?}");
            assert_eq!(every.place("eng", &["spa", "eng"]), Some(1), "{original:?}");
        }
    }

    #[test]
    fn every_language_stands_in_the_disc_s_order_after_the_first_one() {
        let kept = sound(SoundLanguages::Every, Language::Own, Some("es"));
        let disc = ["fra", "eng", "spa", "fra"];
        assert_eq!(kept.place("spa", &disc), Some(0));
        assert_eq!(kept.place("fra", &disc), Some(1));
        assert_eq!(kept.place("eng", &disc), Some(2));
        assert_eq!(kept.place("fre", &disc), Some(1));
        assert_eq!(kept.place("fra", &["und", "fra"]), Some(1));
        assert_eq!(kept.place("und", &["und", "fra"]), None);
        assert!(!kept.contains("und") && !kept.contains("zxx") && !kept.contains(""));
    }

    #[test]
    fn an_english_film_s_own_language_is_english() {
        let own = sound(SoundLanguages::List(vec![Language::Own]), Language::Own, Some("en"));
        let films = [Some("en"), Some("es"), None];
        let english = films.map(|film| sound(SoundLanguages::List(vec![code("eng")]), Language::Own, film));
        for kept in english.iter().chain([&own]) {
            for spelling in ["eng", "en", "EN"] {
                assert!(kept.contains(spelling), "{spelling}");
                assert_eq!(kept.place(spelling, &[]), Some(0), "{spelling}");
            }
        }
        assert_eq!(own_language(&wanted_languages(Some("en"))), Some(vec!["eng".to_string()]));
    }

    #[test]
    fn a_first_language_that_is_not_kept_shifts_no_place() {
        let kept = sound(SoundLanguages::List(vec![Language::Own, code("eng")]), code("deu"), Some("es"));
        assert!(!kept.contains("deu"));
        assert_eq!(["deu", "spa", "eng"].map(|three| kept.place(three, &[])), [None, Some(0), Some(1)]);
    }

    #[test]
    fn a_language_the_disc_does_not_list_stands_after_those_it_does() {
        let every = sound(SoundLanguages::Every, code("deu"), Some("es"));
        let disc = ["eng", "spa"];
        let places = ["deu", "eng", "spa", "fra"].map(|three| every.place(three, &disc));
        assert_eq!(places, [Some(0), Some(2), Some(1), Some(3)]);
    }

    #[test]
    fn the_film_s_own_language_comes_before_the_disc_s_order() {
        let codes = ["deu", "eng", "jpn", "fra"];
        let disc = ["eng", "jpn", "fra"];
        let places = |kept: Languages| codes.map(|three| kept.place(three, &disc).unwrap());
        let every = |first, film| places(sound(SoundLanguages::Every, first, film));
        assert_eq!(every(code("deu"), Some("ja")), [0, 2, 1, 3]);
        assert_eq!(every(code("eng"), Some("ja")), [3, 0, 1, 2]);
        // As the disc lists them where the first language is the film's own, or nobody knows the film's own.
        for first in [Language::Own, code("jpn")] {
            assert_eq!(every(first, Some("ja")), [3, 1, 0, 2]);
        }
        assert_eq!(every(code("deu"), None), [0, 1, 2, 3]);
        // A list keeps its own order.
        let listed = SoundLanguages::List(vec![code("eng"), code("deu"), code("fra"), Language::Own]);
        assert_eq!(places(sound(listed, code("deu"), Some("ja"))), [0, 1, 3, 2]);
        // Every code of the film's own language is that language.
        let chinese = sound(SoundLanguages::Every, code("eng"), Some("cn"));
        let disc = ["fra", "eng", "yue", "chi"];
        assert_eq!(["eng", "yue", "chi", "fra"].map(|three| chinese.place(three, &disc)), [0, 1, 1, 2].map(Some));
    }

    #[test]
    fn before_choices_holds_exactly_the_wanted_languages() {
        let codes: Vec<&str> = ISO639
            .iter()
            .flat_map(|(_, three)| three.iter().copied())
            .chain(B_TO_T.iter().flat_map(|(bibliographic, terminology)| [*bibliographic, *terminology]))
            .chain(["en", "EN"])
            .collect();
        for film in ISO639.iter().map(|(two, _)| Some(*two)).chain([None, Some("xx"), Some("qq")]) {
            let wanted = wanted_languages(film);
            for original_language_first in [true, false] {
                let settings = Settings { original_language_first, ..Settings::default() };
                let kept = Languages::of_sound(&Answers::before_choices(&settings), &wanted);
                for code in &codes {
                    assert_eq!(kept.contains(code), wanted.contains(code), "{film:?} {original_language_first} {code}");
                }
                let english = usize::from(original_language_first && !wanted.original.is_empty());
                assert_eq!(kept.place("eng", &[]), Some(english), "{film:?} {original_language_first}");
                for code in &wanted.original {
                    let own = usize::from(!original_language_first);
                    assert_eq!(kept.place(code, &[]), Some(own), "{film:?} {original_language_first} {code}");
                }
            }
        }
    }
}
