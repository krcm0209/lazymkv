//! Which video of the disc is the movie, which is another version of it, and which is left out; or whether a movie that
//! is too short for the disc is the whole one (the review page's design, part 6.4).

use lazymkv_core::lookup::{movie_runtime_ok, RuntimeFacts};
use lazymkv_core::review_cuts::hours_and_minutes;
use lazymkv_core::review_doc::{shown_text, DocTitle, HeldAs, ItemKind, ReviewDoc};
use lazymkv_core::review_flow::{Choice, Does, Field, Question, WHOLE_ID};
use lazymkv_core::review_words::{self, Said};

use super::{
    chosen, does, group, play, problem, title_with, under_the_sign, video_with_length, video_within, your_answer, Asked,
    Group, TextLine, View,
};
use crate::words::{filled, review as text};

/// The names that versions usually have, and those beside a video that is the movie: that one is the movie as it came
/// out first, so no other version is.
const USUAL: &[&str] = &[text::VERSION_EXTENDED, text::VERSION_DIRECTOR, text::VERSION_THEATRICAL];
const BESIDE_THE_MOVIE: &[&str] = &[text::VERSION_EXTENDED, text::VERSION_DIRECTOR];

/// So many videos are named one by one in "Your answer", and more are counted.
const NAMED: usize = 3;

pub(super) fn asked(view: &View, question: &Question) -> Asked {
    let doc = view.flow.doc();
    let whole = question.fields.iter().find(|field| field.id == WHOLE_ID);
    let videos = question.fields.iter().filter(|field| field.id != WHOLE_ID);
    let videos: Vec<(&Field, Option<&DocTitle>)> =
        videos.map(|field| (field, title_with(doc, &field.id))).collect();
    // The question about the short movie is about its only video, which has no answers of its own as long as it is the
    // movie.
    let only = match (whole, videos.as_slice()) {
        (Some(_), [(field, Some(title))]) if does(view, field) == Some(Does::TheMovie) => Some((*field, *title)),
        _ => None,
    };
    let rows = if only.is_some() { &[] } else { videos.as_slice() };

    let said = review_words::says(view.flow, question);
    let keys: Vec<&str> = rows.iter().filter_map(|(_, title)| Some(title.as_ref()?.key.as_str())).collect();
    let mut above = under_the_sign(&said, &keys);
    if has_no_file_yet(doc, rows) {
        let sentence = if rows.len() == 1 { text::ONE_PLAYED_ONCE_TAKEN } else { text::PLAYED_ONCE_TAKEN };
        above.push(sentence.to_string());
    }
    let movies: Vec<&str> = rows
        .iter()
        .filter(|(field, _)| does(view, field) == Some(Does::TheMovie))
        .map(|(field, _)| field.id.as_str())
        .collect();
    let mut open = Vec::new();
    open.extend(whole.map(|field| {
        let group = group(view, question, field);
        let of_the_video = only.and_then(|(field, _)| problem(view, &field.id));
        let play = only.and_then(|(_, title)| play(view, title, &field.id));
        Group { play, problem: group.problem.or(of_the_video), ..group }
    }));
    open.extend(rows.iter().map(|(field, title)| match title {
        Some(title) => {
            let video = video(view, question, field, title, &said);
            let usual = if movies.iter().any(|movie| *movie != field.id) { BESIDE_THE_MOVIE } else { USUAL };
            Group { text: name_field(view, field, usual), ..video }
        }
        None => group(view, question, field),
    }));
    let of_the_whole = whole.and_then(|field| match does(view, field)? {
        Does::UseAsItIs => Some(text::IS_WHOLE_MOVIE.to_string()),
        Does::AnotherMovie => Some(text::IS_ANOTHER_MOVIE.to_string()),
        _ => None,
    });
    let answer = of_the_whole.into_iter().chain(says(view, rows)).collect();
    let (folded, search, foot) = (None, None, Vec::new());
    Asked { said: above, open, folded, search, foot, your_answer: your_answer(answer) }
}

/// A video with what is known about it and its answers.
fn video(view: &View, question: &Question, field: &Field, title: &DocTitle, said: &[Said]) -> Group {
    let head = video_with_length(view, title);
    let chapters = title.chapters.filter(|chapters| *chapters > 0).map(|chapters| match chapters {
        1 => text::ONE_CHAPTER.to_string(),
        _ => filled(text::CHAPTERS, &[("number", &chapters.to_string())]),
    });
    let mut about: Vec<String> = chapters.into_iter().chain(how_it_fits(title)).collect();
    let of_this_one = said.iter().filter(|said| said.title.as_ref() == Some(&title.key));
    about.extend(of_this_one.map(|said| said.text.clone()));
    if field.choices.is_empty() {
        about.extend(why_no_choices(title).map(str::to_string));
    }
    Group {
        name: head.clone(),
        head: Some(head),
        about,
        play: play(view, title, &field.id),
        ..group(view, question, field)
    }
}

/// How the length of `title` compares with the movie's. Whether it fits is `core`'s rule, which allows more than a
/// minute's difference. Nothing is said where TMDb's length is not known, and none of a difference that rounds to
/// nothing.
fn how_it_fits(title: &DocTitle) -> Option<String> {
    let row = title.items.iter().find(|item| item.kind == ItemKind::Title)?;
    let (seconds, diff) = (title.seconds?, row.tmdb_diff.as_ref()?);
    let facts = RuntimeFacts { feature_seconds: vec![seconds], ..RuntimeFacts::default() };
    if movie_runtime_ok(&facts, Some(diff.tmdb_minutes)) {
        return Some(text::FITS.to_string());
    }
    let sentence = match diff.minutes {
        0 => return None,
        1.. => text::LONGER,
        _ => text::SHORTER,
    };
    let length = hours_and_minutes(u32::try_from(diff.minutes.unsigned_abs()).ok()?);
    Some(filled(sentence, &[("length", &length)]))
}

fn why_no_choices(title: &DocTitle) -> Option<&'static str> {
    match (title.missing_from_copy, title.not_extracted) {
        (true, _) => Some(text::NOT_IN_COPY),
        (false, true) => Some(text::NOT_TAKEN),
        (false, false) => None,
    }
}

/// Whether the whole disc was copied and the document has no path for any video that the copy holds, so that none can
/// be played yet. The copy of a DVD is always like that, since it is one file.
fn has_no_file_yet(doc: &ReviewDoc, rows: &[(&Field, Option<&DocTitle>)]) -> bool {
    let videos = rows.iter().filter_map(|(_, title)| *title);
    let in_the_copy: Vec<&DocTitle> = videos.filter(|title| !title.missing_from_copy).collect();
    let has_no_file = !in_the_copy.is_empty() && in_the_copy.iter().all(|title| title.staged_path.is_none());
    doc.held == HeldAs::AfterCopy && has_no_file
}

// ---- The name of a version ----

/// The field for the name, where "another version" is chosen, with the names that can be picked for it.
fn name_field(view: &View, field: &Field, usual: &'static [&'static str]) -> Option<TextLine> {
    let chosen = chosen(view, field)?;
    let choice = chosen.choice.filter(|choice| choice.does == Does::Version)?;
    // As it was typed, with a space at the end too, since somebody may be typing.
    let typed = view.typed.get(&field.id).cloned();
    let text = typed.unwrap_or_else(|| shown_text(name_in(choice, &chosen.word).unwrap_or_default()));
    Some(TextLine { label: text::VERSION_NAME, text, usual })
}

/// The name of the version that `word` is, by the choice "another version": empty while it has none, None for a word of
/// another choice.
pub(super) fn name_in<'a>(choice: &Choice, word: &'a str) -> Option<&'a str> {
    let rest = word.strip_prefix(choice.word.as_str())?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| rest.trim())
}

/// The answer "another version, called `name`" of `field`; None for a field that does not offer one. Without a name it
/// is an answer that the `Flow` refuses.
pub(super) fn with_name(field: &Field, name: &str) -> Option<String> {
    let version = field.choices.iter().find(|choice| choice.does == Does::Version)?;
    Some(format!("{} {}", version.word, name.trim()).trim_end().to_string())
}

/// The same for the field `field` of `question`, for whoever takes what was typed there.
pub(crate) fn version_word(question: &Question, field: &str, name: &str) -> Option<String> {
    with_name(question.fields.iter().find(|each| each.id == field)?, name)
}

/// The name of a version as it stands after "the": one like "The Final Cut" begins with that word itself.
pub(super) fn after_the(edition: &str) -> String {
    let name = shown_text(edition);
    ["The ", "the "].iter().find_map(|the| name.strip_prefix(the)).unwrap_or(&name).to_string()
}

// ---- Your answer ----

/// What the videos are, in a sentence: the movie, its versions, and then what is not kept as either. None while nothing
/// is chosen.
fn says(view: &View, rows: &[(&Field, Option<&DocTitle>)]) -> Option<String> {
    let (mut said, mut versions, mut extras, mut left) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (field, title) in rows {
        let (Some(title), Some(chosen)) = (title, chosen(view, field)) else { continue };
        let Some(choice) = chosen.choice else { continue };
        let video = video_within(view, &title.key);
        match choice.does {
            Does::TheMovie => said.push(filled(text::VIDEO_IS_MOVIE, &[("video", &video)])),
            Does::Version => {
                let name = after_the(name_in(choice, &chosen.word).unwrap_or_default());
                let sentence = if name.is_empty() { text::VIDEO_IS_UNNAMED } else { text::VIDEO_IS_VERSION };
                versions.push(filled(sentence, &[("video", &video), ("name", &name)]));
            }
            Does::Extra => extras.push(video),
            Does::LeaveOut => left.push(video),
            _ => {}
        }
    }
    said.append(&mut versions);
    said.extend(each_or_all(&extras, text::VIDEO_IS_EXTRA, text::VIDEOS_ARE_EXTRAS));
    said.extend(each_or_all(&left, text::VIDEO_IS_LEFT_OUT, text::VIDEOS_ARE_LEFT_OUT));
    (!said.is_empty()).then(|| said.join(", ") + ".")
}

/// The sentence `each` for each of a few videos, and `all` with their number for more.
fn each_or_all(videos: &[String], each: &str, all: &str) -> Vec<String> {
    if videos.len() > NAMED {
        return vec![filled(all, &[("number", &videos.len().to_string())])];
    }
    videos.iter().map(|video| filled(each, &[("video", video)])).collect()
}
