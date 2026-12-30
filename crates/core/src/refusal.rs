//! A refusal of an answer or a request: the sentence of today and, beside it, what is wrong in one word and where, so
//! that a client which shows the review puts the sentence at the place it speaks of and chooses what to do without
//! reading the text (RF-R6).

use std::fmt;

/// What is wrong with an answer or a request, in one word (RF-R6). The list is closed: a word of a newer engine reads
/// as `Other`. An error of a program, such as a key or a label that does not exist, and a file that cannot be read or
/// written have none. Def: the review page's answers, task 1. Use: the review page's answers, tasks 2 and 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCode {
    /// The job was approved already, or is being filed again.
    AnsweredAlready,
    /// The answers were given to a sheet that is no longer the job's.
    OutOfDate,
    /// The engine makes too many sheets at once.
    Busy,
    /// There is no job with that ID.
    NoJob,
    /// The job is in a state in which it is not reviewed, answered or discarded.
    NotWaiting,
    /// A step or a discard of the job runs.
    StepRunning,
    /// The answer could not be saved.
    NotSaved,
    /// The answers change nothing of a filed job.
    NothingChanged,
    /// The job's copy of the disc is deleted or not there.
    CopyGone,
    /// The folder with the job's copy of the disc does not answer.
    FolderSilent,
    /// The library folder could not be looked at or taken.
    LibraryFolder,
    /// TMDb did not answer.
    TmdbSilent,
    /// TMDb has no such movie or show.
    TmdbUnknown,
    /// A search without a name to search for.
    NeedsAName,
    /// The job has no identity to remember.
    NothingToRemember,
    /// The word names no movie and no show.
    NotAnIdentity,
    /// The sheet has nothing with that ID.
    NotOnSheet,
    /// The item does not offer that word, or takes none.
    NotAChoice,
    /// The answers name one item twice.
    Twice,
    /// The word names no folder of the list.
    FolderNotInList,
    /// A version of the movie without a name that can be used.
    VersionNeedsName,
    /// Two titles with one role and name would be one file.
    SameName,
    /// The answers leave nothing to file or to extract.
    NothingKept,
    /// A title that the answers must name and do not.
    NeedsAnAnswer,
    /// A title that was not copied from the disc or that the sheet does not offer.
    NotCopied,
    /// A title would have no sound, or not its own.
    NoSound,
    /// Two sound tracks of one title are to play first.
    TwoFirst,
    /// No title is the movie yet.
    NoMovieYet,
    /// The tracks are answered once the titles are extracted.
    TracksLater,
    /// Answers for a show on a movie's sheet, or for a movie on a show's.
    OtherKind,
    /// The word is no episode, or a number that needs a season.
    NotAnEpisode,
    /// The word is no season.
    NotASeason,
    /// The word is no first episode of the disc.
    NotAFirst,
    /// A title without an episode.
    NeedsAnEpisode,
    /// A title with episodes and no season.
    NeedsASeason,
    /// Two titles name one episode.
    SameEpisode,
    /// A title stands in another season than the answered one.
    OtherSeason,
    /// A word this client does not know. No refusal is given it.
    #[serde(other)]
    Other,
}

impl RefusalCode {
    /// Every code but `Other`.
    pub const ALL: &'static [RefusalCode] = &[
        RefusalCode::AnsweredAlready,
        RefusalCode::OutOfDate,
        RefusalCode::Busy,
        RefusalCode::NoJob,
        RefusalCode::NotWaiting,
        RefusalCode::StepRunning,
        RefusalCode::NotSaved,
        RefusalCode::NothingChanged,
        RefusalCode::CopyGone,
        RefusalCode::FolderSilent,
        RefusalCode::LibraryFolder,
        RefusalCode::TmdbSilent,
        RefusalCode::TmdbUnknown,
        RefusalCode::NeedsAName,
        RefusalCode::NothingToRemember,
        RefusalCode::NotAnIdentity,
        RefusalCode::NotOnSheet,
        RefusalCode::NotAChoice,
        RefusalCode::Twice,
        RefusalCode::FolderNotInList,
        RefusalCode::VersionNeedsName,
        RefusalCode::SameName,
        RefusalCode::NothingKept,
        RefusalCode::NeedsAnAnswer,
        RefusalCode::NotCopied,
        RefusalCode::NoSound,
        RefusalCode::TwoFirst,
        RefusalCode::NoMovieYet,
        RefusalCode::TracksLater,
        RefusalCode::OtherKind,
        RefusalCode::NotAnEpisode,
        RefusalCode::NotASeason,
        RefusalCode::NotAFirst,
        RefusalCode::NeedsAnEpisode,
        RefusalCode::NeedsASeason,
        RefusalCode::SameEpisode,
        RefusalCode::OtherSeason,
    ];
}

/// Why an answer or a request is refused (RF-R6). Def: the review page's answers, task 1. Use: `ipc::reply_error`, the
/// engine, `lazymkvctl`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The sentence, as `lazymkvctl` prints it.
    pub message: String,
    /// What is wrong. None for an error of a program and for a file that cannot be read or written.
    pub code: Option<RefusalCode>,
    /// The place the sentence speaks of: an answer's ID (`identity`, `season`, `folder`, `first`, an item) or a title's
    /// key. It can name something that the sheet does not show, such as `title 7 sub 3`: a reader that does not find it
    /// shows the sentence without a place. None when the sentence speaks of the job, or of a title by its number alone.
    pub about: Option<String>,
}

impl Refusal {
    /// The refusal `message` with its code and no place.
    pub fn new(code: RefusalCode, message: impl Into<String>) -> Refusal {
        Refusal { message: message.into(), code: Some(code), about: None }
    }

    /// The same refusal at `place`.
    pub fn about(self, place: impl Into<String>) -> Refusal {
        Refusal { about: Some(place.into()), ..self }
    }
}

/// A sentence without a code and a place, so that `?` passes on an error that needs none.
impl From<String> for Refusal {
    fn from(message: String) -> Refusal {
        Refusal { message, code: None, about: None }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// Whether each refusal of `rows` has the sentence, the code and the place that stand beside it. Use: the tables of
/// `review_doc` and `review_tv`.
#[cfg(test)]
pub(crate) fn assert_refusals(rows: Vec<(Refusal, &str, RefusalCode, Option<&str>)>) {
    for (refusal, message, code, about) in rows {
        let expected = Refusal { message: message.to_string(), code: Some(code), about: about.map(str::to_string) };
        assert_eq!(refusal, expected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The place of a code in `RefusalCode::ALL`; None for `Other`, which no refusal is given. No arm for all the
    /// others: a new code does not compile until it has a line here, and then it belongs in `ALL` too.
    fn place(code: RefusalCode) -> Option<usize> {
        let at = match code {
            RefusalCode::AnsweredAlready => 0,
            RefusalCode::OutOfDate => 1,
            RefusalCode::Busy => 2,
            RefusalCode::NoJob => 3,
            RefusalCode::NotWaiting => 4,
            RefusalCode::StepRunning => 5,
            RefusalCode::NotSaved => 6,
            RefusalCode::NothingChanged => 7,
            RefusalCode::CopyGone => 8,
            RefusalCode::FolderSilent => 9,
            RefusalCode::LibraryFolder => 10,
            RefusalCode::TmdbSilent => 11,
            RefusalCode::TmdbUnknown => 12,
            RefusalCode::NeedsAName => 13,
            RefusalCode::NothingToRemember => 14,
            RefusalCode::NotAnIdentity => 15,
            RefusalCode::NotOnSheet => 16,
            RefusalCode::NotAChoice => 17,
            RefusalCode::Twice => 18,
            RefusalCode::FolderNotInList => 19,
            RefusalCode::VersionNeedsName => 20,
            RefusalCode::SameName => 21,
            RefusalCode::NothingKept => 22,
            RefusalCode::NeedsAnAnswer => 23,
            RefusalCode::NotCopied => 24,
            RefusalCode::NoSound => 25,
            RefusalCode::TwoFirst => 26,
            RefusalCode::NoMovieYet => 27,
            RefusalCode::TracksLater => 28,
            RefusalCode::OtherKind => 29,
            RefusalCode::NotAnEpisode => 30,
            RefusalCode::NotASeason => 31,
            RefusalCode::NotAFirst => 32,
            RefusalCode::NeedsAnEpisode => 33,
            RefusalCode::NeedsASeason => 34,
            RefusalCode::SameEpisode => 35,
            RefusalCode::OtherSeason => 36,
            RefusalCode::Other => return None,
        };
        Some(at)
    }

    /// The word of each code on the line, in the order of `RefusalCode::ALL`. A client keeps them, so none changes.
    const WORDS: [&str; 37] = [
        "answered_already", "out_of_date", "busy", "no_job", "not_waiting", "step_running", "not_saved",
        "nothing_changed", "copy_gone", "folder_silent", "library_folder", "tmdb_silent", "tmdb_unknown",
        "needs_a_name", "nothing_to_remember", "not_an_identity", "not_on_sheet", "not_a_choice", "twice",
        "folder_not_in_list", "version_needs_name", "same_name", "nothing_kept", "needs_an_answer", "not_copied",
        "no_sound", "two_first", "no_movie_yet", "tracks_later", "other_kind", "not_an_episode", "not_a_season",
        "not_a_first", "needs_an_episode", "needs_a_season", "same_episode", "other_season",
    ];

    #[test]
    fn each_code_has_its_own_word_and_reads_back() {
        let places: Vec<Option<usize>> = RefusalCode::ALL.iter().map(|code| place(*code)).collect();
        assert_eq!(places, (0..WORDS.len()).map(Some).collect::<Vec<_>>());
        for (code, word) in RefusalCode::ALL.iter().zip(WORDS) {
            assert_eq!(serde_json::to_value(code).unwrap(), word);
            assert_eq!(serde_json::from_value::<RefusalCode>(word.into()).unwrap(), *code, "{word}");
        }
    }

    #[test]
    fn an_unknown_code_reads_as_other() {
        for word in ["other", "a_word_of_a_newer_engine"] {
            assert_eq!(serde_json::from_value::<RefusalCode>(word.into()).unwrap(), RefusalCode::Other, "{word}");
        }
    }

    #[test]
    fn a_refusal_shows_its_message_alone() {
        let plain = Refusal::from("nothing fits".to_string());
        assert_eq!(plain, Refusal { message: "nothing fits".to_string(), code: None, about: None });
        assert_eq!(plain.to_string(), "nothing fits");
        let placed = Refusal::new(RefusalCode::Twice, "named twice").about("identity");
        assert_eq!((placed.code, placed.about.as_deref()), (Some(RefusalCode::Twice), Some("identity")));
        assert_eq!(placed.to_string(), "named twice");
    }
}
