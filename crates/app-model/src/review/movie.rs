//! Which movie or show the disc is (the review page's design, part 6.1): the list, the search, and an address in place
//! of a name (RP-R18).

use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::review_doc::{IdentityCandidate, IDENTITY_ID};
use lazymkv_core::review_flow::{Choice, Does, Field, Missing, Question, COPIED_ID, WHOLE_ID};
use lazymkv_core::review_words::{self, ChoiceText};

use super::{
    chosen, does, given, group, named, problem, proposed, under_the_sign, your_answer, AnswerLine, Asked, Group, Search,
    View,
};
use crate::words::{filled, review as text};

/// The search's place in `View.typed` and `View.problems`. No field of a `Flow` has this name.
pub const SEARCH: &str = "search";

/// The site whose addresses are answers, and what its address can begin with.
const SITE: &str = "themoviedb.org";
const WWW: &str = "www.";

pub(super) fn asked(view: &View, question: &Question) -> Asked {
    let mut open = Vec::new();
    let mut answer = Vec::new();
    let has_a_list = has_a_list(view, question);
    // Without a movie to pick from there is nothing to stand in its group.
    for field in question.fields.iter().filter(|field| has_a_list || field.id != IDENTITY_ID) {
        let mut group = group(view, question, field);
        match field.id.as_str() {
            IDENTITY_ID => {
                group = Group { answers: movies(view, field), ..group };
                answer.extend(says(view, field));
            }
            COPIED_ID => {
                group.name = text::WHAT_WAS_COPIED.to_string();
                answer.extend(says_of_the_copy(view, field));
            }
            _ => {}
        }
        open.push(group);
    }
    let typed = view.typed.get(SEARCH).cloned().unwrap_or_default();
    // The search is what answers the question then, so what lacks stands there.
    let of_the_movie = problem(view, IDENTITY_ID).filter(|_| !has_a_list).map(|sentence| alone(view, sentence));
    let said = problem(view, SEARCH).or(of_the_movie);
    let heading = if has_a_list { text::SEARCH_HEADING } else { text::SEARCH_ALONE };
    let why = is_another_movie(view).then(|| text::WHY_ANOTHER_MOVIE.to_string());
    Asked {
        said: why.into_iter().chain(under_the_sign(&review_words::says(view.flow, question), &[])).collect(),
        open,
        folded: None,
        search: Some(Search { heading, text: typed, said, waits: view.waits }),
        foot: vec![text::NAMES_FROM_TMDB.to_string()],
        your_answer: your_answer(answer),
    }
}

/// Whether the user said that a movie which is too short for the disc is another one. lazymkv has no reason of its own
/// for this question then.
fn is_another_movie(view: &View) -> bool {
    let questions = view.flow.questions();
    let mut fields = questions.iter().flat_map(|question| &question.fields).filter(|field| field.id == WHOLE_ID);
    fields.any(|field| does(view, field) == Some(Does::AnotherMovie))
}

/// Whether there is a movie or show to pick from.
fn has_a_list(view: &View, question: &Question) -> bool {
    let mut fields = question.fields.iter().filter(|field| field.id == IDENTITY_ID);
    fields.any(|field| !movies(view, field).is_empty())
}

/// `sentence` where there is no list: `core`'s about a movie that has to be picked speaks of one.
fn alone(view: &View, sentence: String) -> String {
    match sentence == review_words::missing(view.flow, &Missing::Identity) {
        true => text::SEARCH_FOR_IT.to_string(),
        false => sentence,
    }
}

/// What is said where nobody picked a movie yet, for the last page. `question` is the one about it.
pub(super) fn missing(view: &View, question: Option<&Question>) -> String {
    let sentence = review_words::missing(view.flow, &Missing::Identity);
    match question.is_some_and(|question| !has_a_list(view, question)) {
        true => alone(view, sentence),
        false => sentence,
    }
}

/// The movies and shows to pick from: what the last search found, else the document's list. The guess and the answer
/// stand above them where they are not among them, since Next takes them.
fn movies(view: &View, field: &Field) -> Vec<AnswerLine> {
    let listed = view.found.filter(|found| !found.is_empty()).unwrap_or(&view.flow.doc().identity.candidates);
    let listed: Vec<(String, ChoiceText)> =
        listed.iter().map(|movie| (word_of(movie.kind, movie.id), review_words::found(movie))).collect();
    let mut above: Vec<&str> = Vec::new();
    for word in [proposed(field), given(field)].into_iter().flatten() {
        if !above.contains(&word) && !listed.iter().any(|(each, _)| each == word) {
            above.push(word);
        }
    }
    let above: Vec<(String, ChoiceText)> =
        above.into_iter().map(|word| (word.to_string(), words_of(view, field, word))).collect();
    let chosen = chosen(view, field).map(|chosen| chosen.word);
    let line = |(word, words): (String, ChoiceText)| AnswerLine {
        guess: proposed(field) == Some(word.as_str()),
        chosen: chosen.as_ref() == Some(&word),
        look_up: identity_of(&word).map(page_of),
        look_up_reads: Some(look_up_reads(view, &word)),
        word,
        head: words.head,
        more: words.more,
    };
    above.into_iter().chain(listed).map(line).collect()
}

/// What stands for the movie or show `word`, which the list on the page does not have.
fn words_of(view: &View, field: &Field, word: &str) -> ChoiceText {
    let mut listed = view.flow.doc().identity.candidates.iter().chain(view.picked);
    if let Some(movie) = listed.find(|movie| word_of(movie.kind, movie.id) == word) {
        return review_words::found(movie);
    }
    let known = identity_of(word).and_then(|identity| Some((identity, named(view, identity)?)));
    match known {
        Some((TmdbIdentity { kind, id }, name)) => review_words::found(&IdentityCandidate {
            kind,
            id,
            title: name.title,
            year: name.year,
            last_filed: false,
            by_label: false,
        }),
        // `core` has the words for one that nobody knows by name.
        None => {
            let choice = Choice { word: word.to_string(), does: Does::ThisOne, confirm: false, sends: true };
            review_words::choice(view.flow, field, &choice)
        }
    }
}

/// The answer that a movie or show is for the `Flow`.
pub(crate) fn word_of(kind: TmdbKind, id: i64) -> String {
    format!("{} {id}", kind.as_str())
}

/// The movie or show of such an answer.
fn identity_of(word: &str) -> Option<TmdbIdentity> {
    let (kind, id) = word.split_once(' ')?;
    Some(TmdbIdentity { kind: kind.parse().ok()?, id: id.parse().ok()? })
}

/// The address of its page (RP-R19).
fn page_of(TmdbIdentity { kind, id }: TmdbIdentity) -> String {
    format!("https://{WWW}{SITE}/{}/{id}", kind.as_str())
}

fn look_up_reads(view: &View, word: &str) -> String {
    match identity_of(word).and_then(|identity| named(view, identity)) {
        Some(movie) => match movie.year {
            Some(year) => filled(text::LOOK_UP_READS, &[("title", &movie.title), ("year", &year.to_string())]),
            None => filled(text::LOOK_UP_READS_BARE, &[("title", &movie.title)]),
        },
        None => text::LOOK_IT_UP.to_string(),
    }
}

/// The movie or show that is chosen, in a sentence.
fn says(view: &View, field: &Field) -> Option<String> {
    let identity = identity_of(&chosen(view, field)?.word)?;
    let [from, bare, with_address] = match identity.kind {
        TmdbKind::Movie => [text::IS_MOVIE_FROM, text::IS_MOVIE, text::IS_MOVIE_WITH_ADDRESS],
        TmdbKind::Tv => [text::IS_SHOW_FROM, text::IS_SHOW, text::IS_SHOW_WITH_ADDRESS],
    };
    let Some(movie) = named(view, identity) else { return Some(with_address.to_string()) };
    Some(match movie.year {
        Some(year) => filled(from, &[("title", &movie.title), ("year", &year.to_string())]),
        None => filled(bare, &[("title", &movie.title)]),
    })
}

/// What becomes of a disc that was copied as the other kind, in a sentence.
fn says_of_the_copy(view: &View, field: &Field) -> Option<String> {
    match chosen(view, field)?.choice?.does {
        Does::GoOn => Some(text::GOES_ON_WITH_COPY.to_string()),
        Does::DeleteAndRemember => Some(text::COPY_IS_DELETED.to_string()),
        _ => None,
    }
}

/// What the page says of a search for `typed` that found nothing.
pub(crate) fn found_nothing(typed: &str) -> String {
    filled(text::FOUND_NOTHING, &[("text", typed.trim())])
}

/// What was typed into the search, read as the address of a movie or show: its answer for the `Flow`, or the sentence
/// that says why it is none. None for a name, which the engine searches for: whatever neither begins as an address in a
/// browser does nor has the site in it.
pub(crate) fn address(typed: &str) -> Option<Result<String, &'static str>> {
    // All that counts of an address is the same in small letters.
    let lower = typed.trim().to_ascii_lowercase();
    let bare = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    if bare.is_none() && !lower.starts_with(WWW) && !lower.contains(SITE) {
        return None;
    }
    Some(movie_at(bare.unwrap_or(&lower)).ok_or(text::NOT_AN_ADDRESS))
}

/// The answer that the address `bare` is, in small letters and without its `https://`. The site has to be all of the
/// name before the first slash, so that no other site passes for it.
fn movie_at(bare: &str) -> Option<String> {
    let (site, path) = bare.split_once('/')?;
    if site.strip_prefix(WWW).unwrap_or(site) != SITE {
        return None;
    }
    let path = path.split(['?', '#']).next()?;
    let mut parts = path.split('/');
    let kind: TmdbKind = parts.next()?.parse().ok()?;
    // Its name can follow the number: `900001-seven-quiet-kettles`.
    let id = parts.next()?.split('-').next()?;
    let id: i64 = id.parse().ok().filter(|_| id.bytes().all(|byte| byte.is_ascii_digit()))?;
    (id > 0).then(|| word_of(kind, id))
}
