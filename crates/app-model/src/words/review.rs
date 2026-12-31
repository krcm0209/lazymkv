//! The words of the review page, on which the user answers the questions about a disc. What a question asks and why,
//! what each answer does and what is still missing comes from `core` (`review_words`). The buttons "Delete this copy"
//! and "Try again" and the line "One moment" are the status page's ([`super::BUTTON_DELETE_COPY`],
//! [`super::BUTTON_TRY_AGAIN`], [`super::SMALL_MOMENT`]).
//!
//! All of them are on the owner's page, `docs/phase5/app-review-words.md`; a test holds the two together. In a
//! sentence `{video}` is `core`'s name for a video, "Video 2", with a small letter where it is not at the start.

// ---- Around the question ----

/// Above the list of the questions: leads back to the status page.
pub const BACK_TO_STATUS: &str = "Back to the status";
/// The name of the list, for a screen reader.
pub const LIST_NAME: &str = "The questions";
/// The questions in the list.
pub const LIST_MOVIE: &str = "Which movie?";
pub const LIST_FOLDER: &str = "Which folder?";
pub const LIST_VERSION: &str = "Which version?";
/// In its place where the movie is too short for the disc and no other video is long enough.
pub const LIST_WHOLE: &str = "The whole movie?";
pub const LIST_SOUND: &str = "Sound";
pub const LIST_SUBTITLES: &str = "Subtitles";
pub const LIST_FILE: &str = "A file in the way";
pub const LIST_DAMAGE: &str = "A damaged copy";
/// The same for one of several videos.
pub const LIST_SOUND_OF: &str = "Sound, {video}";
pub const LIST_SUBTITLES_OF: &str = "Subtitles, {video}";
pub const LIST_FILE_OF: &str = "A file in the way, {video}";
/// The end of the list, and the title of the last page.
pub const LOOK_IT_OVER: &str = "Look it over";
/// Under a question in the list.
pub const UNDER_ANSWERED: &str = "Answered";
pub const UNDER_NOW: &str = "Now";
pub const UNDER_NEXT: &str = "Next";
/// Under [`LOOK_IT_OVER`].
pub const UNDER_LAST: &str = "Then lazymkv goes on";

/// The small line of the sign: the movie, else what the status page calls the disc.
pub const SIGN_SMALL: &str = "{title} · question {number} of {all}";
/// What a screen reader reads of the sign.
pub const SIGN_READS: &str = "Question {number} of {all}. {question}";
/// Beside the answer that lazymkv proposes.
pub const GUESS: &str = "lazymkv's guess";
/// Above the buttons.
pub const YOUR_ANSWER: &str = "Your answer: {answer}";
pub const NOTHING_CHOSEN: &str = "Your answer: nothing is chosen yet.";

/// The buttons.
pub const BUTTON_NEXT: &str = "Next";
pub const BUTTON_BACK: &str = "Back";
pub const BUTTON_LATER: &str = "Answer later";

/// The disc's questions are not the same as before.
pub const CHANGED_ONE: &str = "Something changed on this disc. 1 question is new.";
pub const CHANGED_SOME: &str = "Something changed on this disc. {number} questions are new.";
pub const CHANGED_NOTHING: &str = "Something changed on this disc. Your answers still fit.";
/// The engine has too much to do, with [`super::BUTTON_TRY_AGAIN`].
pub const BUSY: &str = "lazymkv is busy at the moment.";
/// After the status page's words for a lost connection.
pub const ANSWERS_KEPT: &str = "Your answers are kept.";
/// The engine is newer than the app, and what it sends cannot be read.
pub const UNKNOWN_QUESTION: &str = "This disc has a question that this app does not know. Restart lazymkv.";

// ---- Which movie or show ----

/// Beside a movie or show: opens its page in the browser.
pub const LOOK_IT_UP: &str = "Look it up";
/// The same for a screen reader.
pub const LOOK_UP_READS: &str = "Look up {title}, {year}, in your browser";
/// The same where TMDb has no year.
pub const LOOK_UP_READS_BARE: &str = "Look up {title} in your browser";
/// The search under the list.
pub const SEARCH_HEADING: &str = "Not in the list? Search by name";
pub const SEARCH_FIELD: &str = "A name, or an address on themoviedb.org";
pub const BUTTON_SEARCH: &str = "Search";
pub const FOUND_NOTHING: &str = "TMDb found nothing for \"{text}\".";
pub const NOT_AN_ADDRESS: &str = "This is not the address of a movie or a show on themoviedb.org.";
/// Under the search.
pub const NAMES_FROM_TMDB: &str =
    "lazymkv takes names from TMDb. If it is not there, answer later. Anyone can add it on themoviedb.org.";
/// The name of the second group of answers, for a screen reader: what becomes of a disc that was copied as a show and
/// is a movie, or the other way round.
pub const WHAT_WAS_COPIED: &str = "What was copied";
/// After [`YOUR_ANSWER`].
pub const IS_MOVIE_FROM: &str = "this is the movie {title} from {year}.";
pub const IS_MOVIE: &str = "this is the movie {title}.";
pub const IS_MOVIE_WITH_ADDRESS: &str = "this is the movie with this address.";
pub const IS_SHOW_FROM: &str = "this is the show {title} from {year}.";
pub const IS_SHOW: &str = "this is the show {title}.";
pub const IS_SHOW_WITH_ADDRESS: &str = "this is the show with this address.";
pub const GOES_ON_WITH_COPY: &str = "go on with what was copied.";
pub const COPY_IS_DELETED: &str = "this copy is deleted.";

// ---- Which folder ----

/// Under the folders.
pub const FOLDER_REMEMBERED: &str = "lazymkv remembers this for the movie.";
/// After [`YOUR_ANSWER`].
pub const GOES_IN_FOLDER: &str = "it goes in \"{folder}\".";
pub const GOES_IN_NEW_FOLDER: &str = "it goes in a new folder.";
pub const LOOKS_AGAIN: &str = "lazymkv looks for the folder again.";

// ---- Which version ----

/// The head of a video.
pub const VIDEO: &str = "{video}, {length}";
/// Under it.
pub const CHAPTERS: &str = "{number} chapters.";
pub const ONE_CHAPTER: &str = "1 chapter.";
pub const FITS: &str = "It fits the movie's length.";
pub const LONGER: &str = "It is {length} longer than the movie.";
pub const SHORTER: &str = "It is {length} shorter than the movie.";
/// Under a video that has no answers, after a copy of the whole disc.
pub const NOT_IN_COPY: &str = "This video is not in the copy.";
pub const NOT_TAKEN: &str = "lazymkv did not take this video from the copy.";
/// The field after "This is another version of it, called", and the names that can be picked for it.
pub const VERSION_NAME: &str = "Name of this version";
pub const VERSION_EXTENDED: &str = "Extended Cut";
pub const VERSION_DIRECTOR: &str = "Director's Cut";
pub const VERSION_THEATRICAL: &str = "Theatrical Cut";
/// After [`YOUR_ANSWER`], one after the other with commas between them.
pub const VIDEO_IS_MOVIE: &str = "{video} is the movie";
pub const VIDEO_IS_VERSION: &str = "{video} is the {name}";
/// While the version has no name yet.
pub const VIDEO_IS_UNNAMED: &str = "{video} is another version";
pub const VIDEO_IS_EXTRA: &str = "{video} is an extra";
pub const VIDEO_IS_LEFT_OUT: &str = "{video} is left out";
/// In the place of the last two for more than three videos.
pub const VIDEOS_ARE_EXTRAS: &str = "{number} videos are extras";
pub const VIDEOS_ARE_LEFT_OUT: &str = "{number} videos are left out";
/// After [`YOUR_ANSWER`] where the movie is too short for the disc.
pub const IS_WHOLE_MOVIE: &str = "this is the whole movie.";
pub const IS_ANOTHER_MOVIE: &str = "it is another movie.";

// ---- Play ----

/// Opens a video in the user's own player.
pub const PLAY_VIDEO: &str = "Play {video}";
/// The same where the disc has one video.
pub const PLAY_MOVIE: &str = "Play the movie";
/// Under the button once it was pressed. The app cannot see whether a player opened.
pub const DID_NOT_OPEN: &str = "Did the video not open? The file is here: {path}";
pub const BUTTON_COPY: &str = "Copy";
pub const COPIED: &str = "Copied";
pub const BUTTON_SHOW_IN_FOLDER: &str = "Show it in its folder";
/// Windows does not start the player.
pub const VIDEO_NOT_OPENED: &str = "lazymkv could not open the file.";
/// The whole disc was copied, and the copy has no file that a player opens. That of a DVD never has: it is one image.
pub const PLAYED_ONCE_TAKEN: &str = "These videos can be played once lazymkv has taken them from the copy.";
