//! The languages one work keeps for one kind of track, and their order (the what-to-keep design, parts 6 and 9.2).
//! Two codes are one language when they share a code after `norm_lang`, when both are codes of the film's own
//! language, or when both are English.

use super::{Answers, FirstSubtitles, Language, SoundLanguages, SubtitleLanguages};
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
    /// Every language. `leading` take the first places: for sound the first language and then the film's own, one
    /// entry when they are the same; for subtitles the first language alone. One that nobody knows is left out. `own`
    /// is the film's own language, whose several codes are one language whether or not it leads.
    Every { leading: Vec<Group>, own: Option<Group> },
}

impl Languages {
    /// The sound languages of one work. A first language that a list does not hold changes nothing. With every
    /// language kept the film's own comes second, so that no dub plays before the film's own sound only because of its
    /// place on the disc (KP1-E21).
    pub fn of_sound(answers: &Answers, work: &Wanted) -> Languages {
        let own = own_group(work);
        let first = group_of_language(&answers.first_language, own.as_ref());
        let kept = match &answers.sound_languages {
            SoundLanguages::Every => {
                let second = own.clone().filter(|own| Some(own) != first.as_ref());
                Kept::Every { leading: first.into_iter().chain(second).collect(), own }
            }
            SoundLanguages::List(list) => listed(list, own.as_ref(), first.as_ref()),
        };
        Languages { kept }
    }

    /// The subtitle languages of one work, the one of the first subtitles first. With every language kept only that
    /// one leads and the others follow the disc, also the film's own (the design's part 9.2, KP2-E2).
    pub fn of_subtitles(answers: &Answers, work: &Wanted) -> Languages {
        let own = own_group(work);
        let first = match &answers.first_subtitles {
            FirstSubtitles::None => None,
            FirstSubtitles::Language(language) => group_of_language(language, own.as_ref()),
        };
        let kept = match &answers.subtitle_languages {
            SubtitleLanguages::Every => Kept::Every { leading: first.into_iter().collect(), own },
            SubtitleLanguages::None => Kept::Listed(Vec::new()),
            SubtitleLanguages::List(list) => listed(list, own.as_ref(), first.as_ref()),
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
    /// languages itself. When every language is kept, the leading ones have the first places, also where the disc has
    /// none of them; the others follow in the order of `disc`, the codes of the disc's tracks in disc order, and one
    /// that `disc` does not list stands after those it does.
    pub fn place(&self, code: &str, disc: &[&str]) -> Option<usize> {
        if !self.contains(code) {
            return None;
        }
        let wanted = canonical(code);
        match &self.kept {
            Kept::Listed(groups) => groups.iter().position(|group| group.contains(&wanted)),
            Kept::Every { leading, own } => {
                let led = |group: &Group| leading.iter().position(|leader| leader == group);
                let wanted = group_of(wanted, own.as_ref());
                if let Some(place) = led(&wanted) {
                    return Some(place);
                }
                let mut others: Vec<Group> = Vec::new();
                for listed in disc.iter().filter(|code| !is_no_language(Some(code))) {
                    let listed = group_of(canonical(listed), own.as_ref());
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

impl Language {
    /// Whether a track with this code is in this language of an answer; the film's own stands for `own_language`.
    pub fn covers(&self, code: &str, work: &Wanted) -> bool {
        group_of_language(self, own_group(work).as_ref()).is_some_and(|group| group.contains(&canonical(code)))
    }
}

impl SoundLanguages {
    /// Whether the film's own language is among these whichever it is: every language, or a list that names it as such.
    pub(crate) fn hold_the_own(&self) -> bool {
        match self {
            SoundLanguages::Every => true,
            SoundLanguages::List(list) => list.contains(&Language::Own),
        }
    }
}

impl Answers {
    /// The answers with each list of languages in the order in which `listed` reads it: the language that plays first
    /// before the others for the sound, and for the subtitles the one of those that show by themselves. Two sets that
    /// are equal here give the same order of tracks (KP3-E31). The answers as they are said back keep the user's order.
    pub(crate) fn in_the_rules_order(mut self) -> Answers {
        if let SoundLanguages::List(list) = &mut self.sound_languages {
            to_the_front(list, Some(&self.first_language));
        }
        if let (SubtitleLanguages::List(list), FirstSubtitles::Language(first)) =
            (&mut self.subtitle_languages, &self.first_subtitles)
        {
            to_the_front(list, Some(first));
        }
        self
    }
}

/// Moves `first` to the front of a list that holds it. The others keep their order, since the sort is stable.
fn to_the_front<T: PartialEq>(list: &mut [T], first: Option<&T>) {
    list.sort_by_key(|each| Some(each) != first);
}

/// The languages of a list in its order, each once, with `first` moved to the front when the list holds it.
fn listed(list: &[Language], own: Option<&Group>, first: Option<&Group>) -> Kept {
    let mut groups: Vec<Group> = Vec::new();
    for group in list.iter().filter_map(|language| group_of_language(language, own)) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    to_the_front(&mut groups, first);
    Kept::Listed(groups)
}

/// The film's own language as a group.
fn own_group(work: &Wanted) -> Option<Group> {
    own_language(work).map(|codes| codes.iter().map(|code| canonical(code)).collect())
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
    use crate::keep::{Answers, FirstSubtitles, Language, SoundLanguages, SubtitleLanguages};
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

    fn subtitles(list: SubtitleLanguages, first: FirstSubtitles, original: Option<&str>) -> Languages {
        let answers = Answers {
            subtitle_languages: list,
            first_subtitles: first,
            ..Answers::before_choices(&Settings::default())
        };
        Languages::of_subtitles(&answers, &wanted_languages(original))
    }

    #[test]
    fn the_default_subtitle_s_language_stands_first() {
        let list = SubtitleLanguages::List(vec![code("eng"), code("deu")]);
        let kept = subtitles(list, FirstSubtitles::Language(code("deu")), Some("es"));
        assert_eq!(["deu", "eng", "fra"].map(|three| kept.place(three, &[])), [Some(0), Some(1), None]);
    }

    #[test]
    fn a_first_subtitle_language_that_is_not_kept_shifts_no_place() {
        let list = SubtitleLanguages::List(vec![code("eng"), code("fra")]);
        let kept = subtitles(list, FirstSubtitles::Language(code("deu")), Some("es"));
        assert_eq!(["deu", "eng", "fra"].map(|three| kept.place(three, &[])), [None, Some(0), Some(1)]);
    }

    #[test]
    fn the_film_s_own_language_can_be_that_of_the_first_subtitles() {
        let list = SubtitleLanguages::List(vec![code("eng"), Language::Own]);
        let kept = subtitles(list, FirstSubtitles::Language(Language::Own), Some("es"));
        assert_eq!(["spa", "eng"].map(|three| kept.place(three, &[])), [Some(0), Some(1)]);
    }

    #[test]
    fn today_s_subtitles_are_english() {
        let today = Answers::before_choices(&Settings::default());
        let kept = Languages::of_subtitles(&today, &wanted_languages(Some("es")));
        assert_eq!(kept.place("EN", &[]), Some(0));
        assert_eq!(kept.place("spa", &[]), None);
        let none = subtitles(SubtitleLanguages::None, today.first_subtitles.clone(), Some("es"));
        assert!(!none.contains("eng"));
        assert_eq!(none.place("eng", &["eng"]), None);
    }

    #[test]
    fn every_subtitle_language_follows_the_first_one_in_the_disc_s_order() {
        let disc = ["fra", "eng", "spa", "deu"];
        let places = |first| {
            let kept = subtitles(SubtitleLanguages::Every, first, Some("es"));
            disc.map(|three| kept.place(three, &disc).unwrap())
        };
        // The film's own language does not lead (ruling KP2-E2).
        assert_eq!(places(FirstSubtitles::Language(code("deu"))), [1, 2, 3, 0]);
        assert_eq!(places(FirstSubtitles::None), [0, 1, 2, 3]);
        // Every code of the film's own language is still one language.
        let chinese = subtitles(SubtitleLanguages::Every, FirstSubtitles::Language(code("eng")), Some("cn"));
        let disc = ["yue", "fra", "chi", "eng"];
        assert_eq!(disc.map(|three| chinese.place(three, &disc)), [1, 2, 1, 0].map(Some));
    }

    #[test]
    fn own_covers_the_film_s_language() {
        let covers = |three, original| Language::Own.covers(three, &wanted_languages(original));
        assert!(covers("spa", Some("es")));
        assert!(!covers("eng", Some("es")));
        assert!(covers("eng", Some("en")));
        for three in ["eng", "spa", "und"] {
            assert!(!covers(three, None), "{three}");
        }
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
                let settings =
                    Settings { original_language_first: Some(original_language_first), ..Settings::default() };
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
