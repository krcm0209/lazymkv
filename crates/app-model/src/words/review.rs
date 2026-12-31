//! The words of the review page, on which the user answers the questions about a disc. What a question asks and why,
//! what each answer does and what is still missing comes from `core` (`review_words`). The buttons "Delete this copy"
//! and "Try again" and the line "One moment" are the status page's ([`super::BUTTON_DELETE_COPY`],
//! [`super::BUTTON_TRY_AGAIN`], [`super::SMALL_MOMENT`]), and so is most of the question before a copy is deleted
//! ([`super::ASK_DELETE`] and what follows it).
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
/// The same for a question about one of several videos.
pub const SIGN_SMALL_OF: &str = "{title} · {video} · question {number} of {all}";
/// What a screen reader reads of the sign.
pub const SIGN_READS: &str = "Question {number} of {all}. {question}";
pub const SIGN_READS_OF: &str = "Question {number} of {all}, {video}. {question}";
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
/// The disc was answered in this app before, and lazymkv asks about it again.
pub const ONE_MORE: &str = "One more question about {title}.";
/// The engine has too much to do: above a question with [`super::BUTTON_TRY_AGAIN`], and at the search without it.
pub const BUSY: &str = "lazymkv is busy at the moment.";
/// After the status page's words for a lost connection.
pub const ANSWERS_KEPT: &str = "Your answers are kept.";
/// The engine is newer than the app, and what it sends cannot be read.
pub const UNKNOWN_QUESTION: &str = "This disc has a question that this app does not know. Restart lazymkv.";

// ---- Which movie or show ----

/// Beside a movie or show: opens its page in the browser.
pub const LOOK_IT_UP: &str = "Look it up";
/// The same for a screen reader. The words that are seen are in it, or nobody could press the button by saying them.
pub const LOOK_UP_READS: &str = "Look it up: {title}, {year}, in your browser";
/// The same where TMDb has no year.
pub const LOOK_UP_READS_BARE: &str = "Look it up: {title}, in your browser";
/// Under the sign, after [`IS_ANOTHER_MOVIE`].
pub const WHY_ANOTHER_MOVIE: &str = "You said that it is another movie. Search for it by name.";
/// The search under the list.
pub const SEARCH_HEADING: &str = "Not in the list? Search by name";
/// The same where the list is empty, and what is missing then, in the place of `core`'s sentence.
pub const SEARCH_ALONE: &str = "Search by name";
pub const SEARCH_FOR_IT: &str = "Search for the movie or show.";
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
/// The field after "This is another version of it, called", and the names that can be picked for it. The last one is
/// the movie as it came out first, so it is there only while no other video is chosen as the movie.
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

// ---- Which sound, which subtitles ----

/// The head of a track, with a large letter. `{which}` is one of the next ten.
pub const TRACK: &str = "{which} track";
pub const FIRST: &str = "first";
pub const SECOND: &str = "second";
pub const THIRD: &str = "third";
pub const FOURTH: &str = "fourth";
pub const FIFTH: &str = "fifth";
pub const SIXTH: &str = "sixth";
pub const SEVENTH: &str = "seventh";
pub const EIGHTH: &str = "eighth";
pub const NINTH: &str = "ninth";
pub const TENTH: &str = "tenth";
/// The same from the eleventh on.
pub const TRACK_NUMBER: &str = "track {number}";
/// Its name for a screen reader: the head, and the language where that has a name.
pub const TRACK_READS: &str = "{track}, {language}";
/// The tracks that lazymkv is sure of, folded away under the others.
pub const OTHER_SOUND: &str = "The other sound track";
pub const OTHER_SOUNDS: &str = "The other {number} sound tracks";
pub const OTHER_SUBTITLE: &str = "The other subtitle track";
pub const OTHER_SUBTITLES: &str = "The other {number} subtitle tracks";
/// Under the sign, where several tracks show lines.
pub const SAME_MOMENTS: &str = "These lines are from the same moments of the movie, where a track has lines there.";
/// At a simpler copy of a sound track, which goes with the track that the user left out. The answer that it names is
/// `core`'s.
pub const GOES_WITH_ITS_TRACK: &str =
    "It is left out too, since it is a simpler copy of a track that you left out. To keep it, choose \"Keep it.\"";
/// At a track, in the place of its lines.
pub const NOT_READ: &str = "lazymkv could not read these subtitles.";
/// After [`YOUR_ANSWER`] for up to three tracks, one after the other with commas between them: the first one's, and
/// those of the others.
pub const TRACK_IS_KEPT: &str = "the {which} track is kept";
pub const TRACK_IS_LEFT_OUT: &str = "the {which} track is left out";
pub const NEXT_IS_KEPT: &str = "the {which} is kept";
pub const NEXT_IS_LEFT_OUT: &str = "the {which} is left out";
/// The same for more than three, which are counted, and where one of them has no word for its place.
pub const TRACKS_ARE_KEPT: &str = "{number} tracks are kept";
pub const ONE_TRACK_IS_KEPT: &str = "1 track is kept";
pub const OTHERS_ARE_LEFT_OUT: &str = "{number} are left out";
pub const ONE_IS_LEFT_OUT: &str = "1 is left out";
/// Where none is kept.
pub const TRACKS_ARE_LEFT_OUT: &str = "{number} tracks are left out";
pub const ONE_TRACK_IS_LEFT_OUT: &str = "1 track is left out";
/// After that, where the user chose the one that plays first.
pub const PLAYS_FIRST: &str = "the {which} plays first.";
pub const NUMBER_PLAYS_FIRST: &str = "track {number} plays first.";
/// Last, where what the user answered can change the tracks that they did not answer, so that only theirs are named.
pub const CHOOSES_THE_OTHERS: &str = "lazymkv chooses the others by itself.";

// ---- A file in the way ----

/// Under the name of the file that is there.
pub const FILE_FROM: &str = "{size}, from {date}";
/// After [`YOUR_ANSWER`].
pub const BOTH_ARE_KEPT: &str = "both files are kept.";
pub const NEW_ONE_IS_KEPT: &str = "the new file takes the place of the old one.";
pub const OLD_ONE_IS_KEPT: &str = "the old file stays.";

// ---- A damaged copy ----

/// After [`YOUR_ANSWER`]. For the other answer it is [`COPY_IS_DELETED`].
pub const COPY_IS_USED: &str = "the copy is used as it is.";

// ---- Play ----

/// Opens a video in the user's own player.
pub const PLAY_VIDEO: &str = "Play {video}";
/// The same where the disc has one video.
pub const PLAY_MOVIE: &str = "Play the movie";
/// Under the button at a track: what to pick in the player to hear or see this one.
pub const PLACE_OF_SOUND: &str = "In your player this is sound track {number}.";
pub const PLACE_OF_SUBTITLES: &str = "In your player this is subtitle track {number}.";
/// Under the button once it was pressed, at every video. Windows asks where no program is set for this kind of file.
pub const WHICH_APP: &str = "If Windows asks which app to use, choose your video player.";
/// After it. The app cannot see whether a player opened.
pub const DID_NOT_OPEN: &str = "Did the video not open? The file is here: {path}";
pub const BUTTON_COPY: &str = "Copy";
pub const COPIED: &str = "Copied";
pub const BUTTON_SHOW_IN_FOLDER: &str = "Show it in its folder";
/// The file is gone, or Windows does not start the player or show the folder.
pub const VIDEO_NOT_OPENED: &str = "lazymkv could not open the file.";
/// The whole disc was copied, and lazymkv knows no file in the copy that a player can open. For a DVD it never does:
/// that copy is one image.
pub const PLAYED_ONCE_TAKEN: &str = "These videos can be played once lazymkv has taken them from the copy.";
/// The same where the disc has one video.
pub const ONE_PLAYED_ONCE_TAKEN: &str = "This video can be played once lazymkv has taken it from the copy.";

// ---- Look it over ----

/// Under the sign of the last page. What `core` found and no question tells of stands before it.
pub const GOES_TO_LIBRARY: &str = "This goes to your library. Nothing is sent before you press the button.";
/// In its place where nothing goes to the library.
pub const NOTHING_IS_SENT: &str = "Nothing is sent before you press the button.";
/// Before that, what is said about one of several videos that has no block of its own. The sentence is `core`'s. Also
/// at [`ROW_FILE`], with [`OLD_ONE_IS_KEPT`].
pub const ABOUT_A_VIDEO: &str = "{video}: {sentence}";
/// The lines of a video.
pub const ROW_MOVIE: &str = "Movie";
pub const ROW_FOLDER: &str = "Folder";
pub const ROW_VERSION: &str = "Version";
pub const ROW_SOUND: &str = "Sound";
pub const ROW_SUBTITLES: &str = "Subtitles";
pub const ROW_LEFT_OUT: &str = "Left out";
pub const ROW_FILE: &str = "File";
pub const ROW_COPY: &str = "Copy";
/// At a line that has a question.
pub const BUTTON_CHANGE: &str = "Change";
/// The same for a screen reader, with the line's name.
pub const CHANGE_READS: &str = "Change the {row}";
/// The same where several videos have such a line.
pub const CHANGE_READS_OF: &str = "Change the {row} of {video}";
/// At a line whose question has no answer.
pub const NOT_CHOSEN_YET: &str = "Nothing is chosen yet.";
/// At [`ROW_MOVIE`], for one whose name nobody told the app yet.
pub const MOVIE_YOU_CHOSE: &str = "The movie that you chose.";
/// At [`ROW_FOLDER`], where the folder is not known.
pub const IN_FOLDER_FOR_MOVIES: &str = "In your folder for movies.";
/// At [`ROW_VERSION`].
pub const IS_THE_MOVIE: &str = "The movie.";
pub const IS_THE_VERSION: &str = "The {name}.";
/// After that at the first video: what becomes of those that are not kept as the movie or a version. For several it is
/// [`VIDEOS_ARE_LEFT_OUT`] or [`VIDEOS_ARE_EXTRAS`]. The extras stand under the sign while no video has lines.
pub const ONE_IS_OUT_OF: &str = "A video of {length} is left out.";
pub const ONE_IS_OUT: &str = "A video is left out.";
pub const ONE_IS_EXTRA_OF: &str = "A video of {length} is an extra.";
pub const ONE_IS_EXTRA: &str = "A video is an extra.";
pub const OPEN_IS_EXTRA: &str = "A video without an answer is kept as an extra, unless it only repeats another video.";
/// At a track, after its name.
pub const TRACK_PLAYS_FIRST: &str = "It plays first.";
pub const TRACK_IS_TURNED_ON: &str = "The player turns it on by itself.";
/// Under the sound tracks, where the one that played first is left out and none was chosen.
pub const CHOOSES_THE_FIRST: &str = "lazymkv chooses which sound track plays first.";
/// In the place of the tracks where all of them are left out.
pub const NO_SOUND: &str = "No sound track is kept.";
pub const NO_SUBTITLES: &str = "No subtitles are kept.";
/// In the place of the tracks where they were not judged for these answers.
pub const CHOOSES_TRACKS: &str = "lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure.";
/// The same where the user answered about one of them.
pub const CHOOSES_OTHER_TRACKS: &str =
    "lazymkv does what you answered, and chooses the other sound and subtitles by itself.";
/// At [`ROW_LEFT_OUT`]: one of the next four, or two of them.
pub const SOUND_AND_SUBTITLES: &str = "{sound} and {subtitles}";
pub const SOUND_TRACKS: &str = "{number} sound tracks";
pub const ONE_SOUND_TRACK: &str = "1 sound track";
pub const SUBTITLE_TRACKS: &str = "{number} subtitle tracks";
pub const ONE_SUBTITLE_TRACK: &str = "1 subtitle track";
/// At [`ROW_FILE`].
pub const IS_REPLACED: &str = "The file that is there is replaced.";
pub const BOTH_KEPT_AS: &str = "Both files are kept: {name}.";
/// At [`ROW_COPY`].
pub const COPY_MAY_BE_DAMAGED: &str = "It may be damaged, and is used as it is.";
/// Under the videos.
pub const ANSWERS_REMEMBERED: &str = "lazymkv remembers your answers for this disc.";
/// The same after a copy of the whole disc.
pub const TAKES_THESE_VIDEOS: &str =
    "lazymkv takes these videos from the copy now. It may ask about their sound or subtitles after that.";
pub const TAKES_THIS_VIDEO: &str =
    "lazymkv takes this video from the copy now. It may ask about its sound or subtitles after that.";
/// The button that sends the answers, and in its place after a copy of the whole disc.
pub const BUTTON_PUT_IN_LIBRARY: &str = "Put it in my library";
pub const BUTTON_GO_ON: &str = "Go on";
/// Beside that button while something is missing, which is `core`'s sentence. Where no folder is set for movies that
/// sentence stands alone.
pub const BEFORE_THAT: &str = "Before that: {missing}";
/// Leads to what is missing.
pub const BUTTON_TO_QUESTION: &str = "Go to the question";
/// In its place where no folder is set for movies: opens that step of the set-up.
pub const BUTTON_TO_FOLDERS: &str = "Choose a folder for movies";

// ---- Are you sure? ----

/// In the place of [`super::DELETE_COSTS`] while nobody knows whether the disc is a movie or a show.
pub const DELETE_COSTS_UNKNOWN: &str =
    "To have it in your library, you need to put the disc in again and copy it once more.";
/// After [`super::DELETE_LEAVES`], where the library does not have all of the disc's videos that are kept.
pub const DELETE_COSTS_THE_REST: &str =
    "To have what is not there yet, you need to put the disc in again and copy it once more.";
/// In the place of [`super::DELETE_KEEPS`] and [`super::DELETE_KEEPS_ONE`], since here the day is known.
pub const SOME_STAY_UNTIL: &str = "{count} older files that lazymkv moved aside stay until {day}.";
pub const ONE_STAYS_UNTIL: &str = "1 older file that lazymkv moved aside stays until {day}.";
/// The copy is deleted since the disc is something else than what was copied.
pub const REMEMBERS_MOVIE: &str = "lazymkv remembers that this disc is the movie {title}.";
pub const REMEMBERS_SHOW: &str = "lazymkv remembers that this disc is the show {title}.";
/// The same for one whose name nobody told the app yet.
pub const REMEMBERS_WHICH_MOVIE: &str = "lazymkv remembers which movie this disc is.";
pub const REMEMBERS_WHICH_SHOW: &str = "lazymkv remembers which show this disc is.";
/// The buttons of that question.
pub const BUTTON_DELETE: &str = "Delete";
pub const BUTTON_KEEP: &str = "Keep it";
/// Before a file in the library gives way. What becomes of it says `core`.
pub const ASK_REPLACE: &str = "Replace the file that is there?";
/// After it where several files are in the way.
pub const THE_FILE_IS: &str = "The file is \"{name}\".";
pub const BUTTON_REPLACE: &str = "Replace it";
pub const BUTTON_GO_BACK: &str = "Go back";

// ---- On the status page ----

/// Above the cards, once the page of a disc has ended by itself: its answers were taken.
pub const THANKS: &str = "Thank you. lazymkv goes on with {title}.";
/// Its copy was deleted, here or in another place.
pub const COPY_WAS_DELETED: &str = "The copy of {title} is deleted.";
/// Somebody answered it in another place, lazymkv went on without an answer, or does not list it any more.
pub const NEEDS_NO_ANSWER: &str = "{title} needs no answer any more.";
/// The button beside it, while another disc waits.
pub const BUTTON_NEXT_DISC: &str = "Answer the next one: {title}";
