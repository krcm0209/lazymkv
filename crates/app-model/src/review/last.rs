//! The end of the page, where the user looks everything over before it is sent, and the second question before a copy
//! is deleted or a file replaced (the review page's design, parts 6.7, 6.9, 7 and 8.1).
//!
//! What is said here is what will happen with the answers so far. Which tracks a video gets is `core`'s to say
//! (`review_words::filed`), and so is what is missing (`Flow::missing`). A path that an answer made a guess of is not
//! shown (RC-9).

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::remembered::TitleRole;
use lazymkv_core::review_doc::{shown_text, DocTitle, HeldAs, Item, ItemKind, PointKind};
use lazymkv_core::review_flow::{By, Does, Field, Flow, Missing, Question, QuestionId};
use lazymkv_core::review_words::{self, FiledTrack, Said};
use serde_json::Value;

use super::{at_the_start, does, known, known_as, named, question_of, Step, View};
use crate::asks::deleting;
use crate::status::with_a_large_letter;
use crate::words::{self, filled, review as text};

/// The last page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Last {
    /// Under the sign.
    pub said: Vec<String>,
    /// One for each video that goes to the library, the movie first.
    pub blocks: Vec<Block>,
    /// Under them.
    pub foot: Vec<String>,
    /// What has to be answered before anything can be sent. The button that sends is off until then.
    pub missing: Option<Lacks>,
}

/// What will happen with one video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub title: String,
    /// The year and the length, as far as they are known.
    pub under: String,
    pub rows: Vec<Row>,
}

/// A line of a block, such as its sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    /// Each stands on a line of its own.
    pub text: Vec<String>,
    /// Where "Change" leads. None without that button, where nothing was asked.
    pub change: Option<Step>,
    /// A file in the library gives way. It has a mark.
    pub replaces: bool,
}

impl Row {
    /// What a screen reader says for "Change".
    pub fn change_reads(&self) -> String {
        filled(text::CHANGE_READS, &[("row", &self.name.to_lowercase())])
    }
}

/// What is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lacks {
    pub text: String,
    /// Where "Go to the question" leads.
    pub at: Option<Step>,
    /// In its place a button leads to the folder step of the set-up, since no question helps (RP-R23).
    pub folders: bool,
}

/// The second question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sure {
    pub question: String,
    /// What it costs and what stays.
    pub said: Vec<String>,
    /// The button that does it.
    pub yes: &'static str,
    /// The one that does not. It has the focus (RP-R14).
    pub no: &'static str,
    /// The size is on its way.
    pub waits: bool,
}

// ---- Look it over ----

/// What will happen with the answers so far.
pub(crate) fn last(view: &View) -> Last {
    let flow = view.flow;
    if flow.deletes() {
        let said = vec![with_a_large_letter(text::COPY_IS_DELETED), text::NOTHING_IS_SENT.to_string()];
        return Last { said, blocks: Vec::new(), foot: Vec::new(), missing: None };
    }
    let end = End { view, questions: flow.questions(), missing: flow.missing() };
    let roles = flow.roles_so_far();
    let (mut videos, versions): (Vec<&Video>, Vec<&Video>) =
        roles.iter().filter(|(_, _, role)| is_kept(role.as_ref())).partition(|(_, _, role)| is_the_movie(role));
    videos.extend(versions);

    let lacks = end.missing.first().map(|missing| review_words::missing(flow, missing));
    let mut notes = review_words::notes(flow);
    // It stands beside the button already.
    notes.retain(|note| Some(&note.text) != lacks.as_ref());

    let has_a_block = |note: &Said| videos.iter().any(|(title, _, _)| note.title.as_ref() == Some(&title.key));
    let mut said: Vec<String> = notes.iter().filter(|note| !has_a_block(note)).map(|note| above(view, note)).collect();
    said.push(if videos.is_empty() { text::NOTHING_IS_SENT } else { text::GOES_TO_LIBRARY }.to_string());

    let others = end.others(&roles);
    let blocks: Vec<Block> = videos
        .iter()
        .enumerate()
        .map(|(at, video)| {
            let of_this_one = notes.iter().filter(|note| note.title.as_ref() == Some(&video.0.key));
            let mut more: Vec<String> = of_this_one.map(|note| note.text.clone()).collect();
            // What becomes of the other videos is told of once, at the first one.
            more.extend(others.iter().filter(|_| at == 0).cloned());
            end.block(video, more)
        })
        .collect();
    let foot = if blocks.is_empty() { Vec::new() } else { end.foot(blocks.len() > 1 || end.keeps_extras(&roles)) };
    let missing = end.missing.first().zip(lacks).map(|(missing, sentence)| Lacks {
        text: filled(text::BEFORE_THAT, &[("missing", &sentence)]),
        at: step_of(flow, missing),
        folders: matches!(missing, Missing::NoLibraryFolder(_)),
    });
    Last { said, blocks, foot, missing }
}

/// The label of the button that sends the answers.
pub(crate) fn sends(flow: &Flow) -> &'static str {
    match flow.doc().held {
        _ if flow.deletes() => words::BUTTON_DELETE_COPY,
        HeldAs::AfterCopy => text::BUTTON_GO_ON,
        _ => text::BUTTON_PUT_IN_LIBRARY,
    }
}

/// The question that something missing belongs to; None where none helps, as with a library folder that is not set.
pub(crate) fn step_of(flow: &Flow, missing: &Missing) -> Option<Step> {
    Some(Step::Question(question_of(&flow.questions(), missing)?.id.clone()))
}

/// A video, its row, and what it is with the answers so far.
type Video<'a> = (&'a DocTitle, &'a Item, Option<TitleRole>);

fn is_kept(role: Option<&TitleRole>) -> bool {
    matches!(role, Some(TitleRole::Feature | TitleRole::Cut { .. } | TitleRole::Episodes { .. }))
}

fn is_the_movie(role: &Option<TitleRole>) -> bool {
    *role == Some(TitleRole::Feature)
}

/// A sentence about a video that has no block says which one it is about.
fn above(view: &View, note: &Said) -> String {
    match &note.title {
        Some(key) => {
            let video = review_words::video(view.flow.doc(), key);
            filled(text::ABOUT_A_VIDEO, &[("video", &video), ("sentence", &note.text)])
        }
        None => note.text.clone(),
    }
}

/// Where the movie goes, as far as the page knows it.
enum Place {
    /// The user has to choose first.
    NotChosen,
    /// lazymkv looks for the folder once more.
    LookedFor,
    /// Where the document's paths are.
    AsItStands,
    /// In this folder. Nobody asked the engine yet what the file is called there.
    In(String),
    /// Nobody told the page.
    NotKnown,
}

/// What the parts of the page are made from.
struct End<'a> {
    view: &'a View<'a>,
    questions: Vec<Question>,
    missing: Vec<Missing>,
}

impl End<'_> {
    fn block(&self, video: &Video, more: Vec<String>) -> Block {
        let (title, row, role) = video;
        let movie = self.view.flow.identity().filter(|_| !self.missing.contains(&Missing::Identity));
        let movie = movie.and_then(|movie| named(self.view, movie));
        let year = movie.as_ref().and_then(|movie| movie.year).map(|year| year.to_string());
        let mut rows = Vec::new();
        rows.extend(self.movie());
        rows.extend(self.folder());
        rows.extend(self.version(role.as_ref(), more));
        rows.extend(self.tracks(title));
        rows.extend(self.file(title, row));
        Block {
            title: movie.map_or_else(|| at_the_start(&self.view.disc.title), |movie| movie.title),
            under: joined([year, title.seconds.map(review_words::length)]),
            rows,
        }
    }

    /// The question of the kind `is_it` that is about `title`.
    fn question(&self, title: &DocTitle, is_it: fn(&QuestionId) -> bool) -> Option<&Question> {
        self.questions.iter().find(|question| is_it(&question.id) && question.titles.contains(&title.key))
    }

    /// Where "Change" leads for a line about all of the disc.
    fn change(&self, id: &QuestionId) -> Option<Step> {
        self.questions.iter().find(|question| question.id == *id).map(step)
    }

    /// The movie, where the user can change it. In every other case the block's title says it.
    fn movie(&self) -> Option<Row> {
        let change = self.change(&QuestionId::Identity)?;
        let movie = self.view.flow.identity().filter(|_| !self.missing.contains(&Missing::Identity));
        let said = match movie.map(|movie| named(self.view, movie)) {
            None => text::NOT_CHOSEN_YET.to_string(),
            Some(None) => text::MOVIE_YOU_CHOSE.to_string(),
            Some(Some(movie)) => joined([Some(movie.title), movie.year.map(|year| year.to_string())]),
        };
        Some(line(text::ROW_MOVIE, vec![said], Some(change)))
    }

    /// The folder of the movie, which is the same for each of its versions.
    fn folder(&self) -> Option<Row> {
        let doc = self.view.flow.doc();
        let is_show = doc.tv || self.view.flow.identity().is_some_and(|work| work.kind == TmdbKind::Tv);
        // There is no folder for movies yet, which stands beside the button that waits for it.
        if is_show || doc.no_library_folder {
            return None;
        }
        let said = match self.place() {
            Place::NotChosen => text::NOT_CHOSEN_YET.to_string(),
            Place::LookedFor => text::LOOKS_AGAIN.to_string(),
            Place::In(name) => shown_text(&name),
            Place::AsItStands => {
                let mut paths = doc.titles.iter().filter_map(|title| title.final_path.as_deref());
                paths.find_map(library_and_folder).unwrap_or_else(|| text::IN_FOLDER_FOR_MOVIES.to_string())
            }
            Place::NotKnown => text::IN_FOLDER_FOR_MOVIES.to_string(),
        };
        Some(line(text::ROW_FOLDER, vec![said], self.change(&QuestionId::Folder)))
    }

    fn place(&self) -> Place {
        let flow = self.view.flow;
        let doc = flow.doc();
        if self.missing.contains(&Missing::Folder) {
            return Place::NotChosen;
        }
        let built = doc.built_for.as_ref().map_or(doc.identity.tmdb, |built| built.identity);
        // The folders in the document are another movie's.
        if self.missing.contains(&Missing::Identity) || flow.identity() != built {
            return Place::NotKnown;
        }
        let field = self.questions.iter().find(|question| question.id == QuestionId::Folder);
        let field = field.and_then(|question| question.fields.first());
        if field.and_then(|field| does(self.view, field)) == Some(Does::LookAgain) {
            return Place::LookedFor;
        }
        // The engine could not list the folders, and looks for the right one when it goes on.
        if doc.points.iter().any(|point| point.kind == PointKind::Folder && !point.answerable) {
            return Place::NotKnown;
        }
        if !flow.leaves_its_paths() {
            return Place::AsItStands;
        }
        match (flow.folder(), &doc.folder) {
            (Some(FolderAnswer::Use(name)), _) => Place::In(name),
            (Some(FolderAnswer::New), Some(folder)) => Place::In(folder.new.clone()),
            _ => Place::NotKnown,
        }
    }

    /// Which version the video is, and `more` that is to say about it or about the videos that go elsewhere.
    fn version(&self, role: Option<&TitleRole>, more: Vec<String>) -> Option<Row> {
        let is = match role? {
            TitleRole::Feature => text::IS_THE_MOVIE.to_string(),
            TitleRole::Cut { edition } => {
                let name = shown_text(edition);
                // As in "The Final Cut".
                let bare = ["The ", "the "].iter().find_map(|the| name.strip_prefix(the)).unwrap_or(&name);
                filled(text::IS_THE_VERSION, &[("name", bare)])
            }
            _ => return None,
        };
        let said = [is].into_iter().chain(more).collect();
        Some(line(text::ROW_VERSION, said, self.change(&QuestionId::Titles)))
    }

    /// What becomes of the videos that have no block. One that the copy does not hold, or that was never taken from
    /// it, was left out by nobody and is not told of.
    fn others(&self, roles: &[Video]) -> Vec<String> {
        let doc = self.view.flow.doc();
        let is_open = |role: &Option<TitleRole>| role.is_none() && doc.held == HeldAs::AfterCopy;
        let of = |is_it: &dyn Fn(&Video) -> bool| -> Vec<&DocTitle> {
            let there = roles.iter().filter(|(title, _, _)| !title.missing_from_copy && !title.not_extracted);
            there.filter(|video| is_it(video)).map(|(title, _, _)| *title).collect()
        };
        let left = of(&|(_, _, role)| {
            *role == Some(TitleRole::Ignored) || (is_open(role) && !doc.extras_kept)
        });
        let extras = of(&|video| self.is_an_answered_extra(video));
        let open = of(&|(_, _, role)| is_open(role) && doc.extras_kept);
        let left = one_or_all(&left, [text::ONE_IS_OUT_OF, text::ONE_IS_OUT, text::VIDEOS_ARE_LEFT_OUT]);
        let extras = one_or_all(&extras, [text::ONE_IS_EXTRA_OF, text::ONE_IS_EXTRA, text::VIDEOS_ARE_EXTRAS]);
        let open = (!open.is_empty()).then(|| text::OPEN_IS_EXTRA.to_string());
        left.into_iter().chain(extras).chain(open).collect()
    }

    /// An extra that the user was asked about. Whether one that nobody asked about is kept is not known here: it can
    /// repeat another video.
    fn is_an_answered_extra(&self, (_, row, role): &Video) -> bool {
        let mut questions = self.questions.iter().filter(|question| question.id == QuestionId::Titles);
        let is_asked = questions.any(|question| question.fields.iter().any(|field| field.id == row.id));
        *role == Some(TitleRole::Extra) && is_asked
    }

    /// Whether more videos are kept than those with a block.
    fn keeps_extras(&self, roles: &[Video]) -> bool {
        let doc = self.view.flow.doc();
        let is_extra = |role: &Option<TitleRole>| match role {
            Some(role) => *role == TitleRole::Extra,
            None => doc.extras_kept,
        };
        roles.iter().any(|(title, _, role)| !title.missing_from_copy && !title.not_extracted && is_extra(role))
    }

    /// The sound, the subtitles, and how much of both is left out.
    fn tracks(&self, title: &DocTitle) -> Vec<Row> {
        let sound = self.question(title, |id| matches!(id, QuestionId::Sound(_))).map(step);
        let subtitles = self.question(title, |id| matches!(id, QuestionId::Subtitles(_))).map(step);
        let Some(filed) = review_words::filed(self.view.flow, &title.key) else {
            let said = vec![self.of_unjudged_tracks(title).to_string()];
            let rows = [(text::ROW_SOUND, sound), (text::ROW_SUBTITLES, subtitles)];
            let mut rows: Vec<Row> = rows
                .into_iter()
                .filter(|(_, change)| change.is_some())
                .map(|(name, change)| line(name, said.clone(), change))
                .collect();
            if rows.is_empty() {
                rows.push(line(text::ROW_SOUND, said, None));
            }
            return rows;
        };
        let mut heard = tracks(&filed.sound, text::TRACK_PLAYS_FIRST);
        // With one track there is nothing to choose.
        if filed.sound.len() > 1 && !filed.sound.iter().any(|track| track.plays_first) {
            heard.push(text::CHOOSES_THE_FIRST.to_string());
        }
        let shown = tracks(&filed.subtitles, text::TRACK_IS_TURNED_ON);
        // Where the video has no track of a kind there is no line about it.
        let or_none = |tracks: Vec<String>, left_out: usize, none: &str| match (tracks.is_empty(), left_out) {
            (true, 0) => None,
            (true, _) => Some(vec![none.to_string()]),
            (false, _) => Some(tracks),
        };
        let sound = or_none(heard, filed.left_out_sound, text::NO_SOUND).map(|said| line(text::ROW_SOUND, said, sound));
        let subtitles = or_none(shown, filed.left_out_subtitles, text::NO_SUBTITLES)
            .map(|said| line(text::ROW_SUBTITLES, said, subtitles));
        let left = left_out(filed.left_out_sound, filed.left_out_subtitles)
            .map(|said| line(text::ROW_LEFT_OUT, vec![said], None));
        [sound, subtitles, left].into_iter().flatten().collect()
    }

    /// Where `core` cannot say which tracks are kept, what the user answered about one of them still counts.
    fn of_unjudged_tracks(&self, title: &DocTitle) -> &'static str {
        let mut tracks = title.items.iter().filter(|item| matches!(item.kind, ItemKind::Audio | ItemKind::Subtitle));
        let is_answered = |item: &Item| self.view.flow.given(&item.id).is_some_and(|given| given.by == By::User);
        match tracks.any(is_answered) {
            true => text::CHOOSES_OTHER_TRACKS,
            false => text::CHOOSES_TRACKS,
        }
    }

    fn file(&self, title: &DocTitle, row: &Item) -> Option<Row> {
        let Some(question) = self.question(title, |id| matches!(id, QuestionId::Collision(_))) else {
            let name = title.final_path.as_deref().filter(|_| self.has_the_name(title, row)).and_then(name_of)?;
            return Some(line(text::ROW_FILE, vec![name], None));
        };
        let field = question.fields.first()?;
        let item = title.items.iter().find(|item| item.id == field.id);
        let name = |path: fn(&Item) -> Option<&String>| item.and_then(path).and_then(|path| name_of(path));
        let does = does(self.view, field);
        let said = match does {
            Some(Does::TheNewOne) => {
                name(|item| item.path.as_ref()).into_iter().chain([text::IS_REPLACED.to_string()]).collect()
            }
            Some(Does::Both) => vec![match name(|item| item.second_path.as_ref()) {
                Some(name) => filled(text::BOTH_KEPT_AS, &[("name", &name)]),
                None => with_a_large_letter(text::BOTH_ARE_KEPT),
            }],
            _ => vec![text::NOT_CHOSEN_YET.to_string()],
        };
        let replaces = does == Some(Does::TheNewOne);
        Some(Row { replaces, ..line(text::ROW_FILE, said, Some(step(question))) })
    }

    /// Whether the file of `title` gets the name that the document has: in that folder, for that movie, as the version
    /// that it stands as, and as the only one with it.
    fn has_the_name(&self, title: &DocTitle, row: &Item) -> bool {
        let is_shared =
            self.missing.iter().any(|missing| matches!(missing, Missing::SameName(keys) if keys.contains(&title.key)));
        let stands = self.view.flow.given(&row.id).is_none_or(|given| given.word == row.stands);
        matches!(self.place(), Place::AsItStands) && stands && !is_shared
    }

    /// What stands under the blocks. `several`: more than one video is taken from a copy of the whole disc.
    fn foot(&self, several: bool) -> Vec<String> {
        let takes = if several { text::TAKES_THESE_VIDEOS } else { text::TAKES_THIS_VIDEO };
        let takes = (self.view.flow.doc().held == HeldAs::AfterCopy).then_some(takes);
        // What becomes of a file in the way or of a damaged copy is no answer about the disc, and the folder is
        // remembered for the movie.
        let is_of_the_disc = |question: &Question| match question.id {
            QuestionId::Identity | QuestionId::Episodes | QuestionId::Titles => true,
            QuestionId::Sound(_) | QuestionId::Subtitles(_) => true,
            QuestionId::Folder | QuestionId::Collision(_) | QuestionId::Damage => false,
        };
        let remembers = self.questions.iter().any(is_of_the_disc).then_some(text::ANSWERS_REMEMBERED);
        takes.into_iter().chain(remembers).map(str::to_string).collect()
    }
}

fn line(name: &'static str, text: Vec<String>, change: Option<Step>) -> Row {
    Row { name, text, change, replaces: false }
}

fn step(question: &Question) -> Step {
    Step::Question(question.id.clone())
}

/// What is known of `parts`, with commas between them.
fn joined(parts: [Option<String>; 2]) -> String {
    parts.into_iter().flatten().collect::<Vec<String>>().join(", ")
}

/// The sentence for `titles`: the first of `sentences` for a single one, the second where nobody knows how long that
/// is, and the last for several.
fn one_or_all(titles: &[&DocTitle], sentences: [&str; 3]) -> Option<String> {
    let [with_length, without, several] = sentences;
    match titles {
        [] => None,
        [title] => Some(match title.seconds {
            Some(seconds) => filled(with_length, &[("length", &review_words::length(seconds))]),
            None => without.to_string(),
        }),
        _ => Some(filled(several, &[("number", &titles.len().to_string())]) + "."),
    }
}

/// A line for each track. `first` is said of the one that a player starts with.
fn tracks(tracks: &[FiledTrack], first: &str) -> Vec<String> {
    let line = |track: &FiledTrack| {
        let name = format!("{}.", track.name);
        let more = track.what.as_deref().into_iter().chain(track.plays_first.then_some(first));
        [name.as_str()].into_iter().chain(more).collect::<Vec<&str>>().join(" ")
    };
    tracks.iter().map(line).collect()
}

/// How many tracks are left out; None for none.
fn left_out(sound: usize, subtitles: usize) -> Option<String> {
    let count = |number: usize, one: &str, several: &str| match number {
        0 => None,
        1 => Some(one.to_string()),
        _ => Some(filled(several, &[("number", &number.to_string())])),
    };
    let sound = count(sound, text::ONE_SOUND_TRACK, text::SOUND_TRACKS);
    let subtitles = count(subtitles, text::ONE_SUBTITLE_TRACK, text::SUBTITLE_TRACKS);
    let both = match (sound, subtitles) {
        (Some(sound), Some(subtitles)) => {
            filled(text::SOUND_AND_SUBTITLES, &[("sound", &sound), ("subtitles", &subtitles)])
        }
        (sound, subtitles) => sound.or(subtitles)?,
    };
    Some(both + ".")
}

/// The name of the file at `path`, as a player shows it.
fn name_of(path: &str) -> Option<String> {
    Some(shown_text(review_words::file_name(path))).filter(|name| !name.is_empty())
}

/// The library's own folder and the movie's folder in it, by the path of the movie's file: "Movies, Seven Quiet
/// Kettles (1994)". A library can be a whole drive or share, which has no name to show.
fn library_and_folder(path: &str) -> Option<String> {
    let mut parts = path.rsplit(['/', '\\']).skip(1);
    let folder = parts.next().map(shown_text).filter(|folder| !folder.is_empty())?;
    let library = parts.next().map(shown_text).filter(|library| !library.is_empty() && !library.contains(':'));
    Some(joined([library, Some(folder)]))
}

// ---- Are you sure? ----

/// The question before the copy is deleted (RC-10). `found` is the engine's answer to `discard_preview`, None while
/// that is on its way. `now_unix` is the time at which it came, since the days in it count from then.
///
/// The library keeps what it has, whatever is answered here: `discard` never touches a file of it. The files that this
/// disc's movie took the place of lie beside the copy, and the engine deletes them on the day that it names.
pub(crate) fn before_deleting(view: &View, found: Option<&Value>, now_unix: u64) -> Sure {
    let flow = view.flow;
    let work = flow.remembers().or_else(|| known(view));
    let show = match work {
        Some(work) => Some(work.kind == TmdbKind::Tv),
        None => flow.doc().tv.then_some(true),
    };
    let (is_there, lacks_some) = in_library(view, work);
    let costs = deleting(found.unwrap_or(&Value::Null), is_there, show.unwrap_or(view.disc.show));
    let called = known_as(view).unwrap_or_else(|| view.disc.title.clone());

    let mut said: Vec<String> = costs.frees.into_iter().collect();
    said.push(if is_there || show.is_some() { costs.outcome } else { text::DELETE_COSTS_UNKNOWN }.to_string());
    said.extend((is_there && lacks_some).then(|| text::DELETE_COSTS_THE_REST.to_string()));
    said.extend(costs.aside.map(|(count, sentence)| {
        let until = found.and_then(|found| found.get("aside_until_unix")).and_then(Value::as_u64);
        until.map_or(sentence, |until| moved_aside(count, until, now_unix))
    }));
    said.extend(flow.remembers().map(|work| remembered(view, work)));
    Sure {
        question: filled(words::ASK_DELETE, &[("title", &called)]),
        said,
        yes: text::BUTTON_DELETE,
        no: text::BUTTON_KEEP,
        waits: found.is_none(),
    }
}

/// Whether `work`, the movie or show that the disc is, is in the library already, and whether a video that the user
/// keeps is not. A file in the way is one of it. What an earlier copy of the disc brought there is the job's own movie
/// or show, so it says nothing about another one that the user picked.
fn in_library(view: &View, work: Option<TmdbIdentity>) -> (bool, bool) {
    let doc = view.flow.doc();
    if work.is_some_and(|work| Some(work) != doc.identity.tmdb) {
        return (false, false);
    }
    if view.disc.in_library {
        return (true, false);
    }
    let has_a_file = |title: &DocTitle| title.items.iter().any(|item| item.kind == ItemKind::Collision);
    let is_there = doc.titles.iter().any(has_a_file);
    let roles = view.flow.roles_so_far();
    (is_there, roles.iter().any(|(title, _, role)| is_kept(role.as_ref()) && !has_a_file(title)))
}

/// What becomes of `count` files that lazymkv moved aside. Where they are kept for 0 days the engine names the moment
/// in which it was asked, and then the pass that deletes the copy deletes them too, or the next one.
fn moved_aside(count: u64, until: u64, now_unix: u64) -> String {
    /// What is so much later is a day that the user set, and not the moment of the question.
    const SOON: u64 = 3600;
    let sentence = match (until > now_unix.saturating_add(SOON), count) {
        (true, 1) => text::ONE_STAYS_UNTIL,
        (true, _) => text::SOME_STAY_UNTIL,
        (false, 1) => text::ONE_IS_DELETED,
        (false, _) => text::SOME_ARE_DELETED,
    };
    filled(sentence, &[("count", &count.to_string()), ("day", &review_words::day(until))])
}

/// What lazymkv keeps in mind for the disc, without its name where only its address is known.
fn remembered(view: &View, work: TmdbIdentity) -> String {
    let is_movie = work.kind == TmdbKind::Movie;
    match named(view, work) {
        Some(named) => {
            let sentence = if is_movie { text::REMEMBERS_MOVIE } else { text::REMEMBERS_SHOW };
            filled(sentence, &[("title", &named.title)])
        }
        None => if is_movie { text::REMEMBERS_WHICH_MOVIE } else { text::REMEMBERS_WHICH_SHOW }.to_string(),
    }
}

/// The question before the new file takes the place of the one that is there. `field` is that file's. Which file it is
/// stands on the question that this one follows, and here too where the disc has several.
pub(crate) fn before_replacing(view: &View, field: &Field) -> Sure {
    let flow = view.flow;
    let files = flow.questions().iter().filter(|question| matches!(question.id, QuestionId::Collision(_))).count();
    let mut items = flow.doc().titles.iter().flat_map(|title| &title.items).filter(|item| item.id == field.id);
    let name = items.next().and_then(|item| name_of(item.path.as_deref()?)).filter(|_| files > 1);
    let name = name.map(|name| filled(text::THE_FILE_IS, &[("name", &name)]));
    let new_one = field.choices.iter().find(|choice| choice.does == Does::TheNewOne);
    let becomes = new_one.and_then(|choice| review_words::choice(flow, field, choice).more);
    Sure {
        question: text::ASK_REPLACE.to_string(),
        said: name.into_iter().chain(becomes).collect(),
        yes: text::BUTTON_REPLACE,
        no: text::BUTTON_GO_BACK,
        waits: false,
    }
}
