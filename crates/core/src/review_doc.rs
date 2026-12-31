//! The review document (phase 3 design, part 6.2): one value that says what is open on a held or filed job, what
//! lazymkv knows about each of its tracks, and which answers each item allows; and the way back from the owner's answer
//! words to `remembered::Overrides` and the labels they carry (part 6.4, 6.6). Pure: the engine hands in the paths,
//! subtitle lines and colliding files it read. Pull request 2 answers tracks and collisions (ruling T32-R1); pull
//! request 4 shows each title and the identity as items to answer (rulings T34-R9 to T34-R12, T34-R16).

use std::collections::{BTreeMap, BTreeSet};

use crate::decision::{
    missing_pass, only_unmeasured, path_with_copy, FileDecision, MisnumberedEpisode, UnlistedEpisode,
};
use crate::disc::{Disc, Stream, Title};
use crate::folders::{FolderAnswer, FoundFolder, WorkFolder};
use crate::ipc::{job_summary, notes_on_titles};
use crate::job::{Held, State};
use crate::keep::{self, Key, Languages, MissingPass, SubtitleLanguages};
use crate::lang::{is_english, is_no_language, language_name};
use crate::lookup::name::{evenly_equal, DiscName};
use crate::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord, TmdbSearch, TmdbSearchResult};
use crate::lookup::{only_without_marks, DescriptionKind, Kind};
use crate::menu::AudioRole;
use crate::naming::{cut_name, edition_label, is_hiding_mark, is_season_folder, work_folder, EDITION_MAX_CHARS};
use crate::plan::guards::{OffLength, ShortFilm};
use crate::plan::movie::is_theatrical;
use crate::plan::season::episode_numbers_text;
use crate::plan::tv::{LeftOut, SeasonSession, SuggestOrder};
use crate::plan::{Mode, Plan, PlannedRole, PlannedTitle};
use crate::record::{JobRecord, TitleRecord};
use crate::refusal::{Refusal, RefusalCode};
use crate::remembered::{
    AudioOverride, AudioTrackOverride, By, Collision, CollisionAnswer, Overrides, Stays, SubtitleOverride,
    SubtitleTrackOverride, TitleOverrideEntry, TitleRole,
};
use crate::review::{sorted_unique, Note, Noted, ReviewReason};
use crate::review_cuts::{self, SettledExtra, TmdbDiff};
use crate::review_facts::{self, DocTrack, Fact, NoOwnSound, NotChangeable};
use crate::review_tv;
use crate::settings::{same_path, Settings};
use crate::tracks::audio::{AudioDecision, AudioDrop, AudioTrack, MenuOutcome};
use crate::tracks::subtitle::{SubtitleDecision, SubtitleDrop, SubtitleTrack};
use crate::tracks::{subtitle_name, SoundKind, SubtitleRole};

/// The review document's format (phase 3 design, part 6.2): v2 adds the title items and the identity's list (T34-R16);
/// v3 a show, its season and one episode line per title (phase 4 design, part 8.1). Def: P3-T4. Use: P3-T5, P3-T8,
/// P3-T9, P3-T14, phase 4 pull request 3.
pub const DOC_FORMAT: &str = "lazymkv review document v3";

/// The ID that answers the season of a show's sheet (T43-R7); `0` is the specials. Def: phase 4 pull request 3, Task 4.
/// Use: Tasks 5 and 10.
pub const SEASON_ID: &str = "season";

/// The ID the identity point lists in its `items` (T34-R11): the identity is no `Item`, since an item belongs to a
/// title; what it offers is `DocIdentity`'s. Def: phase 3 pull request 4, Task 5.
pub const IDENTITY_ID: &str = "identity";

/// The ID that answers which folder of the library the film or show goes in (LF-R6): a number of `DocFolder.found`, or
/// `FOLDER_NEW`. As the identity, it is no `Item`: the folder is the job's, and what it offers is `DocFolder`'s. Def:
/// the library folders plan, Task 4. Use: Task 5.
pub const FOLDER_ID: &str = "folder";

/// The answer that takes the namer's own folder.
pub(crate) const FOLDER_NEW: &str = "new";

/// The most results of the saved search the identity's list shows when none of them is plausible (T34-R12), or when
/// only the disc's name without its marks finds one.
const CANDIDATES_MAX: usize = 5;

/// The job folder's file of the owner's answers, which `lazymkv-dev`'s `--overrides FILE` also reads (phase 3 design,
/// part 6.4; ruling T32-R9). Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub const REVIEW_FILE: &str = "review.json";

/// The format of `REVIEW_FILE`, compared whole (phase 3 design, part 6.4). Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub const REVIEW_FORMAT: &str = "lazymkv review v1";

/// How the job stands for review: held at the disposition gate, held after a disc copy, or filed (phase 3 design, part
/// 6.2). Pull request 6 builds `AfterCopy` (T36-R19). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldAs {
    /// Held at the disposition gate (6.4 step 12).
    Gate,
    /// Held after a disc copy, titles not yet extracted (6.3 step 7).
    AfterCopy,
    /// In the library; every item can still be changed.
    Filed,
}

/// The kind of a point, in spec 8.8's order of reasons (phase 3 design, part 6.2's table). Def: P3-T4. Use: P3-T5,
/// P3-T8, P3-T9, P3-T14.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointKind {
    /// Which film this is: a point of the job, answered by the ID `IDENTITY_ID`.
    Identity,
    /// Which folder of the library the film or show goes in: a point of the job (LF-R6).
    Folder,
    /// Which titles are the film: a point of the job, answered by each title's item; on a TV job it has no item.
    Titles,
    /// A title's audio tracks.
    Audio,
    /// A title's subtitle tracks.
    Subtitles,
    /// A title's final path taken by a file this job did not make.
    Collision,
    /// A title's rip: accepted as it is by filing, or discarded (ruling T32-R4); no item.
    Rip,
}

/// What an item is (phase 3 design, part 6.2). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Audio,
    Subtitle,
    Collision,
    /// A title of a film: the film, a named cut, or not wanted (T34-R8). Def: phase 3 pull request 4, Task 5.
    Title,
    /// A title of a show: its episodes, or not wanted (T43-R7). Def: phase 4 pull request 3, Task 4.
    Episode,
}

/// The identity, the season and the disc's first episode a sheet is built for when the owner gives them before the
/// sheet is asked for again (design part 8.2, Z4-31; PU-15); each None stands as the job has it. Def: phase 4 pull
/// request 3, Task 4. Use: Tasks 7, 10.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReviewWith {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<TmdbIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    /// The disc's first episode, from 1: the suggestions start there (PU-15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<u32>,
}

/// A job's review document (phase 3 design, part 6.2). Field order is the JSON's key order. Def: P3-T4. Use: P3-T5,
/// P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReviewDoc {
    /// `DOC_FORMAT`.
    pub format: String,
    /// The job's ID.
    pub job: String,
    pub held: HeldAs,
    /// When the job was held (the record's `updated_unix`) or filed (`filed_unix`), in Unix seconds.
    pub since_unix: u64,
    pub identity: DocIdentity,
    /// The job's review reasons, sorted (`ipc::job_summary`'s `review_reasons`).
    pub reasons: Vec<ReviewReason>,
    /// The job's notes. With `with_choices` those of the plan on its titles follow (`ipc::notes_on_titles`), and the
    /// sheet says them.
    pub notes: Vec<Noted>,
    /// The points, in spec 8.8's order of reasons, then by title key.
    pub points: Vec<Point>,
    /// Every ripped title, by key; at a hold after the copy, every title the plan offers. An extra of a film has its
    /// line only where `lists_extra` says so.
    pub titles: Vec<DocTitle>,
    /// Why a filed job cannot be filed again, as a sentence (T33-R13); None when it can, and always None for a held
    /// job. A document without the key reads as one that can be filed again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cannot_refile: Option<String>,
    /// Whether the sheet is a show's (T43-R6: the kind of the identity it is built for, else the plan's): its titles
    /// take episodes, and `show` holds the show block. A film's document does not hold the key, so it is saved as
    /// before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tv: bool,
    /// The show block of a show's sheet (design part 8.1); None on a film's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<DocShow>,
    /// Titles of the scan that fit the sheet's kind and were not ripped (Z4-9, Z4-35, T43-R23). A film's sheet of a
    /// film plan counts none, but for the titles long enough to be a film held as too short, when the sheet says to
    /// discard the job and remember that film (PU-1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub not_ripped: u32,
    /// Whether the job's own settings have the answers on what to keep (the what-to-keep design, plan 3, Task 7). Then
    /// `check` refuses to approve a title without sound (KC-9). Left out when false, so the document of any other job
    /// is saved as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub with_choices: bool,
    /// Whether a held job files nothing because no library folder for the sheet's kind is set
    /// (`review_tv::no_library_folder`; design 4.5, and part 8.6 of phase 4's). False at a hold after the copy, whose
    /// sheet says nothing of it. Left out of the document when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_library_folder: bool,
    /// The folders of the library that look like the film or show the sheet is built for; None when there is none to
    /// choose, and at a hold after the copy. Left out when None, so the document of any other job is saved as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<DocFolder>,
    /// Whether the user keeps the disc's extras (the what-to-keep design, 5.3). Then a title takes the word `extra`
    /// too, on a film's sheet and on a show's. Left out of the document when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extras_kept: bool,
    /// The extras that lazymkv found and that go beside the film without a line here, by title key: the sheet only
    /// counts them, and they take no answer (KP6-R12, KP6-E18). One that was not copied from the disc is not among
    /// them, nor is a long one of a disc that was copied whole, which has its line (KP6-E21). Left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<CountedExtra>,
    /// The stamp that the answers to this sheet bring back (`review_stamp::stamp`). The engine puts it in, so
    /// `document` gives None. Left out when None, and a client that finds none sends none. Def: the review page's
    /// answers, task 2. Use: `lazymkvctl review`, the desktop app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<String>,
    /// What the sheet was made for. Every document that `document` gives has it; one from before it was said reads as
    /// None. Def: the review page's answers, task 3. Use: the desktop app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_for: Option<BuiltFor>,
    /// The disc's own name, its volume label: a name from outside, raw as the scan has it, so whoever prints it cleans
    /// it (`shown_text`). Left out when the scan has none. Def: the review page's answers, task 3. Use: the desktop
    /// app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc_name: Option<String>,
    /// Why nothing of a filed job can be changed any more: `cannot_refile` as a value. Left out when None. Def: the
    /// review page's answers, task 4. Use: the desktop app.
    #[serde(default, deserialize_with = "review_facts::read_cause", skip_serializing_if = "Option::is_none")]
    pub not_changeable: Option<NotChangeable>,
    /// Until when a library file that "replace" moves aside is kept, in Unix seconds, were it moved now: the clock of
    /// the engine that made the document plus the job's own `retention_days` (RF-R13). The engine puts it in, on a
    /// sheet with a collision item only, so `document` gives None. Left out when None, as with 0 days: the page then
    /// names no day and says that the file is deleted soon after.
    /// Def: the review page's answers, task 5. Use: the desktop app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aside_until_unix: Option<u64>,
}

/// The movie or show a sheet was built for (the review page's design, part 9): the request's, else the job's own.
/// `title` is as TMDb or the plan has it, so whoever prints it cleans it. Def: the review page's answers, task 3. Use:
/// the desktop app.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BuiltFor {
    /// None when neither the request nor the plan names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<TmdbIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    /// A show's season on this sheet; None for a movie, or when it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    /// Where the sheet's suggestions start (`DocShow.start`): the number the request gave, else the next free one of
    /// the season, which may be on no line when every number stands. None for a movie, or when the sheet asks for it
    /// (PU-15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<u32>,
    /// Whether that is another movie or show than the job's own.
    pub another: bool,
    /// Whether the sheet was asked for with `all`.
    pub all: bool,
}

/// An extra that a film's sheet only counts (`ReviewDoc.extras`): what an answer for it would name it by. Def:
/// what-to-keep plan 6, T7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CountedExtra {
    pub key: String,
    pub scan_title: u32,
}

/// The library's folders for the film or show of a sheet (LF-R6, LF-R14), from what a look at the library gave
/// (`folders::WorkFolder`). The names are the folders' own; the sheet cleans what it prints (`shown_text`). Def: the
/// library folders plan, Task 4. Use: Task 5.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocFolder {
    /// The question's list, without a folder that is gone. The number that answers a folder is its place here, from 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<FoundFolder>,
    /// The folder that was picked and is gone, while the question is open. Left out when None, as in a document from
    /// before it was said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
    /// The folder of the list that is used. None is the namer's own, or an open question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub using: Option<String>,
    /// The name of the namer's own folder (`naming::work_folder`), which the answer `new` takes.
    pub new: String,
    /// Whether the sheet is built for another film or show than the job's own, which `DocIdentity` still names. No
    /// folder stands for the job then, `using` neither: any one is an answer. Left out when false, so the document of
    /// the job's own film or show is saved as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub another: bool,
}

/// Whether `n` is 0, so that a count of nothing is left out of the JSON.
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The plan's identity as the sheet shows it (phase 3 design, part 6.2). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocIdentity {
    /// `lookup::IdentityStep`'s spelling.
    pub step: String,
    pub confidence: f64,
    pub title: Option<String>,
    pub year: Option<i32>,
    /// The plan's TMDb identity; None when it has none.
    pub tmdb: Option<TmdbIdentity>,
    /// The list the identity point shows (T34-R12): the plausible results of the job's saved search in the search's
    /// order, else its first `CANDIDATES_MAX` results; empty with no saved search. After them, on the engine's sheet
    /// only, what `add_label_results` adds. An answer may name one by its number, counted from 1.
    pub candidates: Vec<IdentityCandidate>,
    /// Whether the job has a saved search (T34-E8): only then does an empty list say TMDb gave no result.
    #[serde(default)]
    pub searched: bool,
    /// The index in `candidates` of the show of the last disc filed with this name, which Enter takes (Z4-7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<usize>,
    /// Why TMDb did not answer the search for the disc's volume label, when it was asked and did not (PU14-S5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_unanswered: Option<String>,
    /// How little the disc holds of the film a held job's sheet is built for, when that film is not the job's own and
    /// is far too long for the disc (PU-1). The identity point's sentence then ends with
    /// `review_cuts::short_film_line`. None too when a film-length title was not ripped (`ReviewDoc::not_ripped`), or
    /// when any title of the scan is long enough to be that film.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<ShortFilm>,
}

/// One film or TV show of the identity's list (T34-R12). Def: phase 3 pull request 4, Task 5.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IdentityCandidate {
    pub kind: TmdbKind,
    pub id: i64,
    pub title: String,
    pub year: Option<i32>,
    /// The show of the last disc filed with this name: the one whose season session was written last (Z4-7, T43-R10).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last_filed: bool,
    /// `add_label_results` added it: the search for the disc's volume label found it, and the rows of the name's search
    /// do not hold it (PU14-S4). That search is made again for each sheet, so such a row's number can change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_label: bool,
}

impl IdentityCandidate {
    /// The candidate of one TMDb search result (A2): its identity, its title as `shown_text` shows it, and its year;
    /// None for a result that is neither a film nor a TV show. The sheet's list and the engine's `identity_search`
    /// both make their rows with it. Def: the fix wave of the whole-branch review of pull request 4.
    pub fn of(result: &TmdbSearchResult) -> Option<Self> {
        let identity = result.identity()?;
        Some(IdentityCandidate {
            kind: identity.kind,
            id: identity.id,
            title: shown_text(result.display_title()),
            year: result.year(),
            last_filed: false,
            by_label: false,
        })
    }
}

/// Adds to `doc`'s identity list what TMDb found for the disc's volume `label` (PU-14, ruling B1 of 2026-12-27;
/// PU14-S4, S5), as a suggestion the owner may pick: at most `CANDIDATES_MAX` films and shows that are not listed yet,
/// after the rows that are, so those keep their numbers and the default. Once accents and "&" are evened out (ruling
/// B2), the results that equal the label with its tags kept come first (`Piranha 3D`, ruling H1), then those that equal
/// its cleaned form, then the others, each in TMDb's order. With no answer the reason is kept for the sheet. `build`
/// does not call it, so nothing the engine decides or checks reads these rows. Def: PU-14. Use: the engine's review
/// worker.
pub fn add_label_results(doc: &mut ReviewDoc, label: &DiscName, found: Result<&TmdbSearch, String>) {
    let found = match found {
        Ok(found) => found,
        Err(reason) => {
            doc.identity.label_unanswered = Some(reason);
            return;
        }
    };
    let mut results: Vec<&TmdbSearchResult> = found.results.iter().collect();
    results.sort_by_key(|result| (!evenly_equal(result, &label.tagged), !evenly_equal(result, &label.cleaned)));
    let mut added = 0;
    for candidate in results.into_iter().filter_map(IdentityCandidate::of) {
        let same = |listed: &IdentityCandidate| (listed.kind, listed.id) == (candidate.kind, candidate.id);
        if added < CANDIDATES_MAX && !doc.identity.candidates.iter().any(same) {
            doc.identity.candidates.push(IdentityCandidate { by_label: true, ..candidate });
            added += 1;
        }
    }
}

/// Text from outside lazymkv as the terminal shows it: without control characters and `is_hiding_mark`'s format
/// characters, which can hide text or move the cursor. Use: the sheet, `lazymkvctl review`.
pub fn shown_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() && !is_hiding_mark(*c)).collect()
}

/// A row of the identity's list (sentence 3), numbered `number`: `<n>. movie   <Title> (<year>)   TMDb <id>`, or `TV
/// show` for `movie`. The sheet and the terminal's search rows print it. Def: the fix wave of the whole-branch review
/// of pull request 4.
pub fn identity_row(number: usize, found: &IdentityCandidate) -> String {
    format!("{number}. {}   {}   TMDb {}", kind_words(found.kind), titled(&found.title, found.year), found.id)
}

/// A row of the identity's list as the sheet shows it: `identity_row`'s, and for the show of the last disc filed
/// sentence 3's mark (Z4-7), or for a result of the label's search its own (PU14-S4).
pub(crate) fn listed_row(number: usize, found: &IdentityCandidate) -> String {
    match (found.last_filed, found.by_label) {
        (true, _) => format!("{}   {}", identity_row(number, found), review_tv::LAST_FILED),
        (false, true) => format!("{}   {BY_LABEL}", identity_row(number, found)),
        (false, false) => identity_row(number, found),
    }
}

/// The sheet's sentence for a search for the disc's label that TMDb did not answer (PU14-S5).
pub(crate) fn label_unanswered_line(reason: &str) -> String {
    format!("TMDb did not answer the search for the disc's label ({reason}).")
}

/// One point of the review: what is open and why, and the items that answer it (phase 3 design, part 6.2). Def: P3-T4.
/// Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub kind: PointKind,
    /// The reasons the point answers, sorted; empty for a point shown with `all` and for every point of a filed job,
    /// where no reason raises a point.
    pub reasons: Vec<ReviewReason>,
    /// The title the point is about; None for an identity or titles point.
    pub title_key: Option<String>,
    /// One plain sentence: what is open, then why lazymkv cannot settle it.
    pub sentence: String,
    /// Whether this sheet takes answers for it: false for a rip point (ruling T32-R4) and a point with no item. A
    /// show's episodes point and every identity point of a held or filed job can be answered (phase 4 design, part
    /// 8.2), at a hold after the copy too (T44-R16).
    pub answerable: bool,
    /// The ids of the items that answer it, as `DocTitle.items` lists them; the identity point's is `IDENTITY_ID`.
    pub items: Vec<String>,
    /// The keys of the titles a grouped track point covers (Z4-11, filled by Task 6); empty for every other point.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group: Vec<String>,
    /// What the sentence is about, as values, in the sentence's order; a grouped point has those of each of its titles.
    /// Left out when empty. Def: the review page's answers, task 4. Use: the desktop app.
    #[serde(default, deserialize_with = "review_facts::read_facts", skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<Fact>,
}

/// One ripped title (phase 3 design, part 6.2). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocTitle {
    /// The plan's title key.
    pub key: String,
    /// The scan's title number.
    pub scan_title: u32,
    /// The scan's length, chapters (None when it lists none) and size.
    pub seconds: Option<u32>,
    pub chapters: Option<u32>,
    pub bytes: Option<u64>,
    /// The scan's segment map of a title at a hold after the copy (T36-R19); None on every other document, and for a
    /// title whose map is empty. Not written when None, so a gate's document is saved as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segments: Option<String>,
    /// The staged file's path to watch, as the engine shows it; at a hold after the copy, the file of the copy to play.
    pub staged_path: Option<String>,
    /// At a hold after the copy, a title whose record has no `copy_index`: the copy's scan does not list it, so it
    /// cannot be given a role (T36-R12, sentence 17). Not written when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing_from_copy: bool,
    /// On a sheet after the extraction (not the hold after the copy) of a job whose plan is in copy mode, a title whose
    /// record has no `rip_index`: it was never extracted from the copy, so it has no staged file and cannot be given a
    /// role (T36-R21, T36-E21, sentences 14 and 23). Not written when false.
    /// So is an extra that was left out (`left_out`), whatever the plan's mode: it has no file either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_extracted: bool,
    /// Why this extra was not copied from the disc (`TitleRecord.left_out`): it takes no role but `extra` and not
    /// wanted, since it has no file. Left out when None. Def: what-to-keep plan 6, T7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<String>,
    /// The title has a sound track that was left out for its language, and this sheet does not list it: it would with
    /// `--all`. The refusal of a title without sound says so (`check_sound`). Only for a job with the answers on what
    /// to keep. Not written when false. The what-to-keep design, plan 3, KP3-E24.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sound_not_listed: bool,
    /// The decision's final path as it stands. None for a title held for `episode_misnumbered`, which does not take the
    /// path of its wrong number (PU-2), and for one whose path is in a library folder that is gone (LF-R6).
    pub final_path: Option<String>,
    /// The role as it stands, in the answers' own words: `not_wanted`, `extra`, `episode`, `cut <name>` for a feature
    /// with an edition name that is not the theatrical cut (the decision's name, else the plan's), else `feature`.
    /// Empty at a hold after the copy, where nothing stands until the owner answers (T36-R28).
    pub role: String,
    /// The title's items: a film's title item (a show's episode item) first, then its audio items by stream, its
    /// subtitle items by stream, then its collision item. A title that is not wanted has only its title item.
    pub items: Vec<Item>,
    /// On a show's sheet, the title's episode line; None on a film's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<EpisodeLine>,
    /// Every sound and subtitle track of the title in the scan's order, and what the decision made of it. An empty list
    /// means that nothing was judged, not that the title has no tracks: Decide makes no decision for a title that is
    /// not wanted or an extra, and none is made before the title is taken out of a whole copy. Left out when empty.
    /// Def: the review page's answers, task 4. Use: the desktop app.
    #[serde(default, deserialize_with = "review_facts::read_tracks", skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<DocTrack>,
}

/// A show's sheet's block (design part 8.1): the season, where it came from, TMDb's episodes of it, and what the
/// suggestions follow and start from (but for those that are the numbers the episodes' names fit, PU-2). Def: phase 4
/// pull request 3, Task 4. Use: Tasks 5, 7, 10.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocShow {
    pub season: Option<u32>,
    pub season_from: SeasonFrom,
    /// TMDb's episodes of `season`; empty when they are not in hand.
    pub listed: Vec<DocEpisode>,
    /// Sentence 13 when TMDb did not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmdb_missing: Option<String>,
    pub order: SuggestOrder,
    /// The first episode a suggestion in the disc's order may take: the one given with the request, else the session's
    /// next free episode, else 1. Beside `FirstEpisode::Ask` it is 1 and no suggestion uses it.
    pub start: u32,
    /// Whether the first episode is asked for or was given (PU-15); None on any other sheet, and left out of the
    /// document then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<FirstEpisode>,
    /// The highest episode another disc holds in the session, None when no other disc's episode is known.
    pub after: Option<u32>,
    /// The folder of the ripped files, to play a title from (sentence 9); None with no staged file.
    pub play_from: Option<String>,
    /// What `naming::tv_path` needs for the show (T43-R21); None with no Shows folder or no show.
    pub naming: Option<DocNaming>,
}

/// The first episode of a disc whose sheet asks for it or was told it (PU-15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstEpisode {
    /// The sheet asks for it; the number is the disc's, from its name.
    Ask(u32),
    /// The owner gave it with the request, and `DocShow.start` holds it.
    Given,
}

/// Where the season of a show's sheet came from (sentence 6). Def: phase 4 pull request 3, Task 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeasonFrom {
    /// The disc's name.
    Name,
    /// The single open session of the show.
    Session,
    /// TheDiscDB's map.
    Discdb,
    /// The owner: the season given with the request, or a remembered answer.
    Answer,
    Unknown,
}

/// One of TMDb's episodes of the sheet's season. Def: phase 4 pull request 3, Task 4.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocEpisode {
    pub number: u32,
    pub name: Option<String>,
    /// TMDb's running time in minutes.
    pub minutes: Option<u32>,
}

/// What `naming::tv_path_in` takes for the show (T43-R21): the Shows folder, the show's title, year and TMDb ID, the
/// compatibility setting, and the folder it is filed in when one is there already. Def: phase 4 pull request 3, Task 4.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocNaming {
    pub root: String,
    pub title: String,
    pub year: Option<i32>,
    pub tmdb: i64,
    /// The show's TVDB ID from TMDb's record, as filing puts it in its `Work`: with `jellyfin10_compat` and a TMDb ID
    /// that reads as a year, the show's folder carries ` [tvdbid-N]` (`naming::compat_tag`; T43-E18). None when the
    /// record does not give one, or when the naming comes from the plan's identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tvdb: Option<i64>,
    pub jellyfin10_compat: bool,
    /// The folder of the library that the show is filed in, exactly as it is called there (LF-R9); None is the namer's
    /// own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The season folders in `folder`, by season (LF-R10).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub season_folders: BTreeMap<u32, String>,
}

/// One ripped title's line on a show's sheet (sentence 11). Def: phase 4 pull request 3, Task 4.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EpisodeLine {
    pub season: Option<u32>,
    /// What stands, else the sheet's suggestion; empty when there is neither.
    pub episodes: Vec<u32>,
    /// Whether `episodes` is the sheet's suggestion, made when the sheet was built (Z4-3): in the disc's order, or the
    /// numbers the episode's name fits (PU-2). With no `episodes` and no `left_out`, a number is wanted here: the
    /// disc's first episode is not known (PU-15).
    pub suggested: bool,
    /// Whether the title's length fits TMDb's running times of `episodes` (Z4-5); None when one is not known.
    pub fits: Option<bool>,
    /// The file the title would be filed as (T43-R21); None with no naming, no season or no episode.
    pub file: Option<String>,
    /// Why the sheet suggests the title as not wanted (plan ruling LO-R7), with no numbers; None for any other line.
    /// Left out of the document when None, so a document without it reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    /// Whether the title is shown as an extra: as one that the plan found, or, with `suggested`, as the sheet's own
    /// suggestion in place of not wanted (`tv::suggested_as_extras`, KP6-R12). Left out of the document when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extra: bool,
}

/// One thing the owner can answer: a title, a track or a collision (phase 3 design, part 6.2; rulings T32-R2, T32-R3,
/// T34-R8). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    /// `<title key> title`, `<title key> audio <stream>`, `<title key> sub <stream>` or `<title key> collision`.
    pub id: String,
    pub kind: ItemKind,
    /// The scan's title number.
    pub title: u32,
    /// The scan's stream number; None for a title or a collision.
    pub stream: Option<u32>,
    /// A collision's final path; a title's staged file to watch; None for a track.
    pub path: Option<String>,
    /// The language word, two spaces, then what the track is; a collision's path; a title's length, chapters and size.
    pub describe: String,
    /// The answer word of what the decision did; a title's role (`DocTitle.role`); "" for a collision.
    pub stands: String,
    /// An audio track's place among the kept audio tracks (the count of kept tracks for a dropped one); None otherwise.
    pub order_if_kept: Option<u32>,
    /// The answer words the item offers.
    pub answers: Vec<String>,
    pub evidence: Vec<Evidence>,
    /// A held film's title proposed as `feature` or `cut` from TMDb's running time (phase 4 design, part 9; T44-R5,
    /// T44-R6): what Enter gives on its question. Left out when None; `check` never reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed: Option<String>,
    /// A held film's unsettled title's difference from TMDb's running time (T44-R4, T44-R6). After a copy of the whole
    /// disc each title of a film's sheet has it, and the printed sheet does not show it there (RF-E28). Left out when
    /// None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmdb_diff: Option<TmdbDiff>,
    /// Whether a reason of its point is about this item (the what-to-keep design, plan 3, KP3-R13): it was asked about
    /// and does not only stand near a question (`asked_items`). Never of a filed job, and never of a title when the
    /// job's own settings have no answers on what to keep. Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_doubt: bool,
    /// Whether the answer "commentary" keeps this track, as the answers on what to keep say (the what-to-keep design,
    /// plan 3, Task 7): commentaries for sound, special subtitles for a subtitle track. The word only says what the
    /// track is (KP2-R3), so it is false for one in a language that is not kept and for a second copy that is left
    /// out. False for a job without those answers. Left out when false, as the next two are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub commentary_stays: bool,
    /// Whether the item is a kept sound track that is not the movie's own sound (`AudioTrack.kind`). False for a job
    /// without the answers on what to keep.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub special: bool,
    /// Whether the track is left out, and not by the user's own "drop": the answers on what to keep leave it out, or
    /// the rules do, or the user called it a commentary. False for a job without those answers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out_by_rules: bool,
    /// A collision's second file: the final path that "keep_both" gives when the job files now, with the first copy
    /// number that is free (`path_as_copy`, RF-R12). Decide looks again when it files, so the number can still change.
    /// The engine puts it in, and the page says "a number" where it is left out: the library does not answer (in time),
    /// the path or a name before the free one cannot be read, no number is free, nothing is at the path any more (then
    /// the item goes too), or the namer no longer gives the decision's own path, as for another movie or folder. Def:
    /// the review page's answers, task 5. Use: the desktop app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_path: Option<String>,
    /// The file that is at a collision's path. The engine puts it in, and leaves it out when it could not be read or
    /// is no file: the page then gives neither size nor day. The evidence "file" says the same as text. Def: the review
    /// page's answers, task 5. Use: the desktop app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileThere>,
}

/// A file in the library, as a collision item names it. Def: the review page's answers, task 5. Use: `Item.file`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileThere {
    pub bytes: u64,
    /// When the file was last changed, in Unix seconds.
    pub modified_unix: u64,
}

/// Whether `word`, typed for `item`, is what the item stands as, so that it changes nothing. Two words change something
/// also where they are what stands: "keep" on a special sound track makes it the movie's own sound (KP1-R4), and "drop"
/// on a track that is `out_by_rules` keeps it out also when a correction would bring it back (KP2-E16). For a word that
/// Enter gave, what stands counts alone (KP3-E1); `answers_given` is told which those are. Def: the what-to-keep
/// design, plan 3, Task 7. Use: `answers_given`, lazymkvctl's questions.
pub fn stands_as(item: &Item, word: &str) -> bool {
    let changes = (item.special && word == "keep") || (item.out_by_rules && word == "drop");
    word == item.stands && !changes
}

/// One piece of evidence for an item: `lines`, `unread`, `events`, `note`, `verdict` or `file` (phase 3 design, part
/// 6.2: open-ended, so later evidence needs no format change). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Evidence {
    pub kind: String,
    pub text: String,
}

/// What `build` reads: the job's record and scan, and what the engine read for it (phase 3 design, part 6.2). Def:
/// P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
pub struct DocInputs<'a> {
    pub record: &'a JobRecord,
    /// The scan the plan was made from.
    pub disc: &'a Disc,
    /// Title key to the staged file's path as shown.
    pub staged: &'a BTreeMap<String, String>,
    /// (title key, stream) to the subtitle lines shown for it.
    pub lines: &'a BTreeMap<(String, u32), Vec<String>>,
    /// (title key, stream) to why it has no lines.
    pub unread: &'a BTreeMap<(String, u32), String>,
    /// Colliding final path to the file there, "<bytes> bytes, <date>".
    pub collisions: &'a BTreeMap<String, String>,
    /// The collision paths the engine looked at and found nothing at (a folder the share could not open has since
    /// opened): such a path has no collision item.
    pub nothing_at: &'a BTreeSet<String>,
    /// Every title gets an audio and a subtitles point, not only those a reason raised. For a job with the answers on
    /// what to keep its sound tracks in other languages are listed too (KP3-E24).
    pub all: bool,
    /// What the engine found of a filed job's rip. A held job is always `Kept`.
    pub rip: RipCheck<'a>,
    /// The job's saved search, `tmdb-search.json` as the engine's worker read it; None when it is absent or cannot be
    /// read.
    pub search: Option<&'a TmdbSearch>,
    /// The identity and season the sheet is built for (design part 8.2).
    pub with: ReviewWith,
    /// The record of the identity the sheet is built for, with its seasons, when it is in hand.
    pub tmdb: Option<&'a TmdbRecord>,
    /// Why TMDb did not answer for that record, when it did not (sentence 13).
    pub tmdb_missing: Option<&'a str>,
    /// What a look at the library gave: the job's folder.json, or for a sheet built for another film or show a look for
    /// that one (LF-R8). One that is about another than the sheet's says nothing.
    pub folder: Option<&'a WorkFolder>,
    /// The stored season sessions (design part 7.3).
    pub sessions: &'a [SeasonSession],
    /// Show IDs by their newest session file, newest first (T43-R10).
    pub session_order: &'a [i64],
    /// The job's settings: the Shows folder for the episode lines' files, and the candidate filter.
    pub settings: &'a Settings,
}

/// What the engine found of a filed job's rip (T33-R3, T33-R13). A held job is always `Kept`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RipCheck<'a> {
    Kept,
    /// The staging share did not answer: why.
    Unanswered(&'a str),
    /// A title has no ripped file. `kept_until_unix` is the end of the job's retention when that end has passed.
    Gone { kept_until_unix: Option<u64> },
    /// The rip was deleted early to make room for another job, at `on_unix` (design part 9.5; T35-R24).
    DeletedEarly { on_unix: u64 },
}

/// What a label says a track is (phase 3 design, part 6.6). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelKind {
    Audio,
    Subtitle,
}

/// One label an answer gives: the scan title and stream, and the answer word that says what the track is (phase 3
/// design, part 6.6). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReviewLabel {
    pub title: u32,
    pub stream: u32,
    pub kind: LabelKind,
    pub label: String,
}

/// The answers of one review: the overrides, the labels of the answers that say what a track is (phase 3 design,
/// parts 6.4 and 6.6), and what the user named. Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Answers {
    pub overrides: Overrides,
    pub labels: Vec<ReviewLabel>,
    /// Every ID that the user gave a word for, with the word, also when the word is what stands and so changes nothing
    /// (the what-to-keep design, plan 3, KP3-R9); a group's for each of its titles. An ID whose word came from Enter
    /// is not in it (`answers_given`). Left out when empty.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub named: BTreeMap<String, String>,
}

const AUDIO_ANSWERS: [&str; 4] = ["keep", "default", "commentary", "drop"];
const SUBTITLE_ANSWERS: [&str; 5] = ["regular", "sdh", "forced", "commentary", "drop"];
const COLLISION_ANSWERS: [&str; 2] = ["keep_both", "replace"];
/// What a title item offers (T34-R8): `cut` is given with its name.
const TITLE_ANSWERS: [&str; 3] = ["feature", "cut", "not_wanted"];
/// The same while extras are kept (KP6-R12).
const TITLE_ANSWERS_WITH_EXTRAS: [&str; 4] = ["feature", "cut", review_tv::EXTRA, "not_wanted"];
/// What the item of a title that was not copied from the disc offers, on either sheet.
const LEFT_OUT_ANSWERS: [&str; 2] = [review_tv::EXTRA, "not_wanted"];

// One sentence per review reason: what is open, then why lazymkv cannot settle it. `point_sentence` puts the point's
// label before them.
const IDENTITY_UNKNOWN: &str =
    "lazymkv could not tell which movie this disc holds. Neither the disc's name nor the movie databases named it.";
const IDENTITY_AMBIGUOUS: &str = "lazymkv is not sure which movie this disc holds. More than one movie fits what it \
     read, or the one it found was matched by its name alone.";
const FOLDER_FOUND: &str = "Your library already has a folder that looks like this one.";
/// After "The folder <name>", of a folder that was picked and is no longer there; `FOLDER_BACK` follows, then
/// `FOLDER_FOUND` when there is a list.
const FOLDER_GONE: &str = " is not in your library any more.";
const FOLDER_BACK: &str =
    "If it has its name back by now, approve the job without answering this: lazymkv looks for it again.";
/// For a folder point of a document without `ReviewDoc.folder`, which has no list and takes no answer.
const FOLDER_NOT_LISTED: &str = "lazymkv asked which folder of your library to use, but the list cannot be shown. \
     Approve the job, and it looks again.";
const TITLE_AMBIGUOUS: &str = "lazymkv cannot tell which title on the disc is the movie. Several titles look alike, or \
     the likeliest one runs far from the movie's length.";
/// For a decision without the lengths; with them the titles point says `short_film_line` or `longer_title_line`.
const FILM_TOO_SHORT: &str = "this disc holds far less than the whole movie. It may be one of two discs.";
/// After a held film's `short_film_line` or `longer_title_line` on its titles point, but not when the job holds
/// path_collision, a decision of it has no final path or its folder question is open (LF-R6): approving such a job as
/// it stands holds it again (`job::blocks_filing`). Nor when a wanted title would have no sound of its own, since that
/// approval is refused (`check_sound`, KP3-E36).
const FILES_AS_IT_STANDS: &str = "Approving files it as it stands.";
const MULTIPLE_FEATURES: &str =
    "the disc holds more than one title that looks like the movie, and their contents differ. They may be different \
     cuts.";
const UNNAMED_CUT: &str = "one title looks like another cut of the movie, but nothing on the disc names that cut.";
const TV_UNMAPPED: &str = "this looks like a TV disc, and no database says which episodes its titles are.";
/// Sentence 1 (T42-R2), its third sentence changed by phase 4 pull request 3 (Task 5), since the sheet now takes an
/// episode answer. It starts with a name, so `point_sentence` keeps its first letter.
const EPISODE_UNLISTED: &str = "TheDiscDB gives an episode number that TMDb's season does not list. Filed under that \
     number, a media server that reads TMDb may not find the episode. The number can be changed on this sheet, and \
     approving files it as it stands.";
/// `EPISODE_UNLISTED` on a sheet with a title that waits for an answer, where `approve` is refused, or with an open
/// folder question, which an approval alone does not settle (LF-R6).
const EPISODE_UNLISTED_WAITING: &str = "TheDiscDB gives an episode number that TMDb's season does not list. Filed \
     under that number, a media server that reads TMDb may not find the episode. The number can be changed on this \
     sheet.";
const EPISODE_MISNUMBERED: &str = "TheDiscDB's number for an episode does not fit its name: TMDb gives that name to \
     another episode of the season. Filed as it stands, a media server would show the wrong episode.";
const EPISODE_LENGTH_OFF: &str = "An episode's running time is far from what TMDb gives for its number. The title may \
     be an extra, or hold more than one episode.";
const ORIGINAL_LANGUAGE_MISSING: &str =
    "the movie's original language is wanted, but no audio track on the disc is in that language.";
const NO_WANTED_AUDIO: &str = "no audio track is in a language you want, and none is without a language.";
/// no_wanted_audio where a special sound track is kept (the what-to-keep design, plan 3, Task 7).
const ONLY_SPECIAL_AUDIO: &str = "the only sound in your languages is a commentary or another special track, not the \
     movie's own sound.";
/// The same where the one kept track in a chosen language is only suspected of being a commentary (KP3-E18).
const MAY_BE_COMMENTARY: &str = "the only sound in your languages may be a commentary, not the movie's own sound.";
/// The same where a track without a language is kept, beside one in another language that is left out (KP3-E18).
const ONE_WITHOUT_LANGUAGE: &str = "no audio track is in a language you want. One track has no language on the disc \
     and is kept, since it may be the right one.";
const SOME_WITHOUT_LANGUAGE: &str = "no audio track is in a language you want. Some tracks have no language on the \
     disc and are kept, since one of them may be the right one.";
/// The same where a track in a chosen language, or one without a language, was left out for more than its language.
const NONE_KEPT: &str = "no audio track in a language you want is kept.";
/// The same where the disc's menu names the only track, and lazymkv did not leave it out for that (`missing_sound`).
const MENU_SAYS_COMMENTARY: &str = "the disc's menu calls the only sound in your languages a commentary, so it may not \
     be the movie's own sound.";
const MENU_SAYS_FOR_BLIND: &str = "the disc's menu calls the only sound in your languages a track for blind viewers, \
     so it may not be the movie's own sound.";
const AUDIO_REFERENCE_UNCLEAR: &str = "the track that sounds most like the movie is not the first track of its \
     language. lazymkv cannot be sure which one is the movie's own soundtrack.";
/// The same where the disc's menu alone raised the reason: what it says of the main track (`menu_on_the_main_track`;
/// KP4-E20, KP4-E22).
const MENU_SAYS_MAIN_COMMENTARY: &str = "the disc's menu calls the main sound track a commentary, so it may not be \
     the movie's own sound.";
const MENU_SAYS_MAIN_FOR_BLIND: &str = "the disc's menu calls the main sound track a track for blind viewers, so it \
     may not be the movie's own sound.";
const MENU_LEAVES_ANOTHER_MAIN: &str = "without the tracks that the disc's menu calls a commentary or a track for \
     blind viewers, another track would be the main one.";
const COMMENTARY_DETECTED: &str = "one track sounds like people talking over the movie, as a commentary does. lazymkv \
     does not drop a track on that alone.";
const SUBTITLE_AMBIGUOUS: &str =
    "two full English tracks that do not match each other. lazymkv cannot tell which one carries the movie's dialogue.";
const REMEMBERED_STREAMS_DIFFER: &str = "this rip lists different tracks than your earlier answers for this disc were \
     given for, so those answers were not used. The choices below were made without them.";
const PATH_COLLISION: &str = "a file this job did not make is already where this title would be filed. lazymkv never \
     replaces a file it did not make without asking.";
const COPY_HASH_ERRORS: &str =
    "the copy of the disc finished, but parts of it failed their checks, so some picture or sound may be damaged.";
const VERIFY_FAILED: &str = "the ripped file failed its checks twice, so it may not be complete.";
const READ_ERRORS: &str =
    "the drive could not read parts of the disc, so the ripped file may skip or stutter in places.";
/// After a rip point's reasons (ruling T32-R4).
const RIP_CHOICE: &str = "Filing it accepts the rip as it is; the other way is to discard the job and rip the disc again.";
/// The identity's list when the job has none (sentence 3).
const NO_SEARCH_RESULT: &str = "TMDb gave no result for the disc's own name.";
/// The mark of a row that the search for the disc's volume label found (PU14-S4).
const BY_LABEL: &str = "<- found by the disc's label";
/// What a collision point says when nothing is at the path, after "Nothing is at <path> now." (phase 3 design, part
/// 6.7: the folder the share could not open clears by itself, and the only answer is to try again).
pub const NOTHING_AT_PATH: &str =
    "A folder the share could not open clears by itself within minutes, so approving tries to file again.";
/// The same while the folder question is open, since an approval alone files nothing then (LF-R6).
const FOLDER_CLEARS: &str = "A folder the share could not open clears by itself within minutes.";
/// A point that no reason raised (`all`, or a filed job).
const NOTHING_OPEN: &str = "nothing is open here, and each track can still be changed.";
/// An identity point that no reason raised.
const IDENTITY_NOT_OPEN: &str = "nothing is open here, and the movie can still be changed.";
/// A folder point that no reason raised.
const FOLDER_NOT_OPEN: &str = "nothing is open here, and the folder can still be changed.";
/// A titles point that no reason raised.
const TITLES_NOT_OPEN: &str = "nothing is open here, and each title can still be changed.";
/// The titles point of a hold after the copy (sentence 16), after the point's reasons.
const COPIED_WHOLE: &str = "The disc was copied whole. Say which title is the movie. Nothing is extracted until you \
     do. Each title names a file of the copy to play.";
/// After `COPIED_WHOLE` while extras are kept: the plan made again settles each title that is not answered (KP6-E21).
const LEFT_OPEN_IS_AN_EXTRA: &str =
    "A title you leave open is kept as an extra, unless it only repeats another title.";
/// A title of a hold after the copy that the copy's scan does not list, on the sheet (sentence 17).
pub(crate) const NOT_IN_COPY: &str = "not in the copy's scan";

/// The refusal of answers at a hold after the copy that give no title answer (sentence 11).
fn no_title_after_copy(job: &str) -> Refusal {
    let message = format!("job {job} is held after its copy: say which titles to extract (review {job})");
    Refusal::new(RefusalCode::NothingKept, message)
}

/// The refusal of answers at a hold after the copy that leave no title wanted (sentence 12).
pub(crate) fn nothing_to_extract() -> Refusal {
    let message = "the answers leave no title to extract: give at least one title a role, or discard the job";
    Refusal::new(RefusalCode::NothingKept, message)
}

/// The refusal of a role for a title, whose key is `key`, that the copy's scan does not list (sentence 13).
pub(crate) fn not_in_copy(title: u32, key: &str) -> Refusal {
    let message = format!("title {title} is not in the copy's scan, so it cannot be extracted");
    Refusal::new(RefusalCode::NotCopied, message).about(key)
}

/// The refusal of answers at a hold after the copy that name a title the sheet does not offer (sentence 21). It has no
/// place, since the sheet does not show the title.
pub(crate) fn not_offered(title: u32) -> Refusal {
    let message = format!("the answers name title {title}, which this sheet does not offer");
    Refusal::new(RefusalCode::NotCopied, message)
}

/// The refusal of a role for a title of a filed copy job that was never extracted (sentence 14, T36-R21).
fn not_extracted(title: u32) -> String {
    format!("title {title} was not extracted from the copy: this version cannot extract it after the job is filed")
}

/// The refusal of a role for a title of a copy job that was never extracted, at a hold after its extraction (sentence
/// 23, T36-E21).
fn not_extracted_at_hold(title: u32) -> String {
    format!("title {title} was not extracted from the copy: this version cannot extract it once the titles are chosen")
}

/// The refusal of a track or collision answer at a hold after the copy (sentence 15), and of a label there, which the
/// engine refuses before anything else (T36-R10). The caller adds the item it is about. Def: phase 3 pull request 6,
/// Task 4. Use: Task 9.
pub fn tracks_after_copy(job: &str) -> Refusal {
    let message = format!("job {job} is held after its copy: its tracks are answered once its titles are extracted");
    Refusal::new(RefusalCode::TracksLater, message)
}

/// The refusal of an approval that would file the title `key` without sound (KC-9). That the title is not wanted is a
/// way out only while another title of the sheet would still be filed (`others`; KP3-E19).
fn no_sound(key: &str, others: bool) -> Refusal {
    let or_else = if others { ", or say that the title is not wanted" } else { "" };
    let message = format!("title {key} would have no sound. Keep at least one of its sound tracks{or_else}.");
    Refusal::new(RefusalCode::NoSound, message).about(key)
}

/// The same where a kept special track is what the title would have (KP3-E19). The word is `AUDIO_CHOICES`'s.
fn only_special_sound(key: &str) -> Refusal {
    let message = format!(
        "title {key} would have only a commentary or another special track, not the movie's own sound. Answer \"keep\" \
         on that track to use it all the same, or keep another one."
    );
    Refusal::new(RefusalCode::NoSound, message).about(key)
}

/// How both refusals end where the title of `job` has sound tracks that the sheet does not list (KP3-E24). It names
/// the command, since it is also read after one that has no `--all`.
fn sound_in_other_languages(job: &str) -> String {
    format!(" To see its sound tracks in other languages too: lazymkvctl review {job} --all")
}

/// The refusal of the answer `id` for an extra that has no line on the sheet (what-to-keep plan 6, T7).
fn extra_takes_no_answer(title: u32, id: &str) -> Refusal {
    Refusal::new(RefusalCode::NotAChoice, format!("title {title} is an extra and takes no answer here")).about(id)
}

/// The entry of `ReviewDoc.extras` for `title`.
fn counted_extra(title: &TitleRecord) -> CountedExtra {
    CountedExtra { key: title.key.clone(), scan_title: title.scan_title }
}

/// The extra that `doc` only counts and that the item ID `id` names by its title key, if any. Use: `no_item`,
/// `lazymkvctl review`.
pub fn counted_extra_of<'a>(doc: &'a ReviewDoc, id: &str) -> Option<&'a CountedExtra> {
    let key = id.split(' ').next();
    doc.extras.iter().find(|extra| Some(extra.key.as_str()) == key)
}

/// The refusal of an answer for the item `id`, which `doc` does not have. Use: `review_flow`, `lazymkvctl review`.
pub fn no_item(doc: &ReviewDoc, id: &str) -> Refusal {
    match counted_extra_of(doc, id) {
        Some(extra) => extra_takes_no_answer(extra.scan_title, id),
        None => Refusal::new(RefusalCode::NotOnSheet, format!("no item \"{id}\" on this sheet")).about(id),
    }
}

/// The refusal of a role for an extra, whose key is `key`, that was left out for `why`: it has no file to be the film
/// or an episode. Use: `not_copied_for`, `check_titles`, `review_tv::check_episodes`, the engine's Decide.
pub fn not_copied(title: u32, key: &str, why: &str) -> Refusal {
    let why = shown_text(why);
    let message = format!("title {title} was not copied from the disc: {why}. Rip the disc again to have it.");
    Refusal::new(RefusalCode::NotCopied, message).about(key)
}

/// The refusal of `role` for `title` when the title has no file: a title of a copy job that was never extracted takes
/// no role (T36-R21, T36-E21: sentence 14 on a filed job, sentence 23 at a hold after the extraction), and an extra
/// that was left out can still be one. None when nothing is refused. Use: `check_titles`, `review_tv::check_episodes`.
pub(crate) fn has_no_file(doc: &ReviewDoc, title: &DocTitle, role: &TitleRole) -> Option<Refusal> {
    let is_out = match role {
        TitleRole::Ignored => true,
        TitleRole::Extra => title.left_out.is_some(),
        TitleRole::Feature | TitleRole::Cut { .. } | TitleRole::Episodes { .. } => false,
    };
    (title.not_extracted && !is_out).then(|| match (&title.left_out, doc.held) {
        (Some(why), _) => not_copied(title.scan_title, &title.key, why),
        (None, HeldAs::Filed) => not_extracted(title.scan_title).into(),
        (None, _) => not_extracted_at_hold(title.scan_title).into(),
    })
}

/// `not_copied` when `title` was left out and `word` calls it anything but an extra or not wanted.
pub(crate) fn not_copied_for(title: &DocTitle, word: &str) -> Option<Refusal> {
    let why = title.left_out.as_ref()?;
    let said = review_tv::episode_answer(&title.key, word, None, true);
    let is_out = matches!(said, Ok(TitleRole::Ignored | TitleRole::Extra));
    (!is_out).then(|| not_copied(title.scan_title, &title.key, why))
}

/// How many extras are filed that have no row of their own on the sheet, and whether another extra has one. Those are
/// the ones that the document only counts and each title that stands as an extra while no point shows it, but for one
/// that was left out. Use: `extras_line`, `review_words::says`, the desktop app.
pub fn extras_without_a_row(doc: &ReviewDoc) -> (usize, bool) {
    let rows: BTreeSet<&String> = doc.points.iter().flat_map(|point| &point.items).collect();
    let filed = doc.titles.iter().filter(|title| title.left_out.is_none()).flat_map(|title| &title.items);
    let (shown, not_shown): (Vec<&Item>, Vec<&Item>) =
        filed.filter(|item| item.stands == review_tv::EXTRA).partition(|item| rows.contains(&item.id));
    (doc.extras.len() + not_shown.len(), !shown.is_empty())
}

/// The line about the extras without a row (`extras_without_a_row`); None for none. With a row for another extra it
/// says "more".
fn extras_line(doc: &ReviewDoc) -> Option<String> {
    let (count, beside_others) = extras_without_a_row(doc);
    let more = if beside_others { "more " } else { "" };
    match (count, doc.show.is_some()) {
        (0, _) => None,
        (1, false) => Some(format!("1 {more}extra goes beside the movie. It needs no answer.")),
        (n, false) => Some(format!("{n} {more}extras go beside the movie. They need no answer.")),
        (1, true) => Some(format!("1 {more}extra is filed too. It needs no answer.")),
        (n, true) => Some(format!("{n} {more}extras are filed too. They need no answer.")),
    }
}

/// The sentence of `reason`.
fn sentence(reason: ReviewReason) -> &'static str {
    match reason {
        ReviewReason::IdentityUnknown => IDENTITY_UNKNOWN,
        ReviewReason::IdentityAmbiguous => IDENTITY_AMBIGUOUS,
        ReviewReason::FolderFound => FOLDER_FOUND,
        ReviewReason::TitleAmbiguous => TITLE_AMBIGUOUS,
        ReviewReason::FilmTooShort => FILM_TOO_SHORT,
        ReviewReason::MultipleFeatures => MULTIPLE_FEATURES,
        ReviewReason::UnnamedCut => UNNAMED_CUT,
        ReviewReason::TvUnmapped => TV_UNMAPPED,
        ReviewReason::EpisodeUnlisted => EPISODE_UNLISTED,
        ReviewReason::EpisodeMisnumbered => EPISODE_MISNUMBERED,
        ReviewReason::EpisodeLengthOff => EPISODE_LENGTH_OFF,
        ReviewReason::OriginalLanguageMissing => ORIGINAL_LANGUAGE_MISSING,
        ReviewReason::NoWantedAudio => NO_WANTED_AUDIO,
        ReviewReason::AudioReferenceUnclear => AUDIO_REFERENCE_UNCLEAR,
        ReviewReason::CommentaryDetected => COMMENTARY_DETECTED,
        ReviewReason::SubtitleAmbiguous => SUBTITLE_AMBIGUOUS,
        ReviewReason::RememberedStreamsDiffer => REMEMBERED_STREAMS_DIFFER,
        ReviewReason::PathCollision => PATH_COLLISION,
        ReviewReason::CopyHashErrors => COPY_HASH_ERRORS,
        ReviewReason::VerifyFailed => VERIFY_FAILED,
        ReviewReason::ReadErrors => READ_ERRORS,
    }
}

/// The point kind a reason raises (phase 3 design, part 6.2's table). `remembered_streams_differ` raises the audio
/// point here and the subtitles point too in `raises`: a title's remembered audio and subtitle answers are set aside
/// together (the remembered-stream-list design).
fn kind_of(reason: ReviewReason) -> PointKind {
    match reason {
        ReviewReason::IdentityUnknown | ReviewReason::IdentityAmbiguous => PointKind::Identity,
        ReviewReason::FolderFound => PointKind::Folder,
        ReviewReason::TitleAmbiguous
        | ReviewReason::FilmTooShort
        | ReviewReason::MultipleFeatures
        | ReviewReason::UnnamedCut
        | ReviewReason::TvUnmapped
        | ReviewReason::EpisodeUnlisted
        | ReviewReason::EpisodeMisnumbered
        | ReviewReason::EpisodeLengthOff => PointKind::Titles,
        ReviewReason::OriginalLanguageMissing
        | ReviewReason::NoWantedAudio
        | ReviewReason::AudioReferenceUnclear
        | ReviewReason::CommentaryDetected
        | ReviewReason::RememberedStreamsDiffer => PointKind::Audio,
        ReviewReason::SubtitleAmbiguous => PointKind::Subtitles,
        ReviewReason::PathCollision => PointKind::Collision,
        ReviewReason::CopyHashErrors | ReviewReason::VerifyFailed | ReviewReason::ReadErrors => PointKind::Rip,
    }
}

/// Whether `reason` raises a title's point of `kind`: `kind_of`'s kind, and for `remembered_streams_differ` the
/// subtitles point too when it has a track to answer (`has_items`), so no point is opened with nothing to answer (the
/// remembered-stream-list design, call S6).
fn raises(reason: ReviewReason, kind: PointKind, has_items: bool) -> bool {
    kind_of(reason) == kind
        || (reason == ReviewReason::RememberedStreamsDiffer && kind == PointKind::Subtitles && has_items)
}

/// The point's label, its reasons' sentences, then `more`, the first in lower case (unless it starts with a name,
/// `lower_first`) and each reason's after it capitalised, and its closing sentence; a line of `more` after the first
/// is kept as given, so a title key stays in lower case (T42-R2's sentence 2). A titles point's path_collision is said
/// by `more` (sentence 2 of T34-R9), not by its own sentence.
fn point_sentence(kind: PointKind, reasons: &[ReviewReason], more: &[String]) -> String {
    point_sentence_with(kind, reasons, more, |reason| sentence(reason).to_string())
}

/// `point_sentence` with `say` in place of `sentence` for each reason.
fn point_sentence_with(
    kind: PointKind,
    reasons: &[ReviewReason],
    more: &[String],
    mut say: impl FnMut(ReviewReason) -> String,
) -> String {
    let label = match kind {
        PointKind::Identity => "Which movie",
        PointKind::Folder => "Folder",
        PointKind::Titles => "Titles",
        PointKind::Audio => "Audio",
        PointKind::Subtitles => "Subtitles",
        PointKind::Collision => "Already in the library",
        PointKind::Rip => "The rip",
    };
    let said = reasons
        .iter()
        .filter(|reason| !(kind == PointKind::Titles && **reason == ReviewReason::PathCollision))
        .map(|reason| (say(*reason), true));
    let mut parts: Vec<String> = Vec::new();
    for (at, (text, reason)) in said.chain(more.iter().map(|text| (text.clone(), false))).enumerate() {
        parts.push(match (at, reason) {
            (0, _) => lower_first(&text),
            (_, true) => capitalised(&text),
            (_, false) => text,
        });
    }
    if parts.is_empty() {
        let not_open = match kind {
            PointKind::Identity => IDENTITY_NOT_OPEN,
            PointKind::Folder => FOLDER_NOT_OPEN,
            PointKind::Titles => TITLES_NOT_OPEN,
            _ => NOTHING_OPEN,
        };
        parts.push(not_open.to_string());
    }
    if kind == PointKind::Rip {
        parts.push(RIP_CHOICE.to_string());
    }
    format!("{label}: {}", parts.join(" "))
}

/// Sentence 2 (T34-R9): the titles whose decisions hold one path, by key, as `a and b` or `a, b and c`.
fn one_file(keys: &[String]) -> String {
    let named = match keys {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => keys.join(""),
    };
    format!(
        "Titles {named} would be filed as one file. Say which is the movie, name the other as a cut, or mark it not \
         wanted."
    )
}

/// The names a sentence may start with, which keep their case after a point's label.
const NAMES: [&str; 2] = ["TheDiscDB", "TMDb"];

/// Sentence 2 (T42-R2): one line for the title `key` held for `episode_unlisted`, with its season, its numbers (one,
/// or sentence 3's words for several) and what TMDb lists for the season.
fn unlisted_line(key: &str, unlisted: &UnlistedEpisode) -> String {
    let season = unlisted.season;
    let numbers = match unlisted.episodes.as_slice() {
        [] => "no episode".to_string(),
        some => episode_numbers_text(some),
    };
    let listed = match unlisted.listed {
        None => format!("TMDb lists no season {season}."),
        Some(1) => format!("TMDb lists 1 episode in season {season}."),
        Some(count) => format!("TMDb lists {count} episodes in season {season}."),
    };
    format!("{key}: season {season}, {numbers}; {listed}")
}

/// PU-2: one line for the title `key` held for `episode_misnumbered`: its season, which the disc's name or the owner
/// gave where TheDiscDB gives none, TheDiscDB's numbers and name, and the numbers TMDb gives that name. `taken` are
/// the numbers proposed for it that another disc of the season holds, and `discs` how many discs hold them: they
/// follow on the same line, since Enter would file a second episode under such a number.
fn misnumbered_line(key: &str, held: &MisnumberedEpisode, (taken, discs): (Vec<u32>, usize)) -> String {
    let earlier = match discs {
        0 => String::new(),
        1 => format!("; another disc of this season has already taken {}", episode_numbers_text(&taken)),
        _ => format!("; other discs of this season have already taken {}", episode_numbers_text(&taken)),
    };
    format!(
        "{key} (season {}): TheDiscDB says {}, but names it \"{}\", and TMDb gives that name to {}{earlier}.",
        held.season,
        episode_numbers_text(&held.episodes),
        shown_text(&held.name),
        episode_numbers_text(&held.fitting)
    )
}

/// PU-2: one line for the title `key` held for `episode_length_off`: how long it runs, to the nearest minute, and how
/// long TMDb says the episodes of its season and numbers run.
fn off_length_line(key: &str, off: &OffLength) -> String {
    format!(
        "{key}: this title runs {}, and TMDb gives {} for season {}, {}.",
        review_cuts::hours_and_minutes(off.seconds.saturating_add(30) / 60),
        review_cuts::hours_and_minutes(off.listed_min),
        off.season,
        episode_numbers_text(&off.episodes)
    )
}

/// `text` with its first letter in lower case, for a sentence that follows a point's label; a text that starts with
/// one of `NAMES` is kept as it is.
fn lower_first(text: &str) -> String {
    if NAMES.iter().any(|name| text.starts_with(name)) {
        return text.to_string();
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub(crate) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `n` with a comma between each group of three digits ("1,224"). Use: the sheet, `review_words`.
pub(crate) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `English` for an English tag, `no language` for none, else the tag as the scan wrote it.
fn language_word(code: Option<&str>) -> String {
    match code {
        Some(code) if is_english(code) => "English".to_string(),
        Some(code) => code.to_string(),
        None => "no language".to_string(),
    }
}

/// The language word, then two spaces and `what` when there is something to say.
fn describe(language: Option<&str>, what: Option<String>) -> String {
    match what {
        Some(what) if !what.is_empty() => format!("{}  {what}", language_word(language)),
        _ => language_word(language),
    }
}

fn evidence(kind: &str, text: impl Into<String>) -> Evidence {
    Evidence { kind: kind.to_string(), text: text.into() }
}

/// What TheDiscDB's description kind means, in words.
fn described(kind: DescriptionKind) -> &'static str {
    match kind {
        DescriptionKind::Commentary => "a commentary",
        DescriptionKind::AudioDescription => "a description for people who cannot see the picture",
        DescriptionKind::Sdh => "subtitles for the deaf and hard of hearing",
        DescriptionKind::IsolatedScore => "the music alone",
        DescriptionKind::MusicAndEffects => "music and effects without dialogue",
        DescriptionKind::Dialogue => "dialogue",
    }
}

/// The verdict on a track that the rules left out at an earlier rip of this disc, which no answer named.
const DROPPED_AT_THE_LAST_RIP: &str = "dropped: decided so at the last rip of this disc";

/// Why an audio track was dropped, in words; None for a drop the owner cannot overrule, which is never an item
/// (ruling T32-R2). A drop for its language is one the owner can overrule with `other_languages` alone
/// (`audio_items`). A remembered drop is the user's answer unless the rules made it (`by_rules`, `Item.out_by_rules`).
fn audio_drop(why: &AudioDrop, other_languages: bool, by_rules: bool) -> Option<String> {
    let text = match why {
        AudioDrop::UnwantedLanguage if other_languages => "dropped: its language is not one you want".to_string(),
        AudioDrop::NotFirst => {
            "dropped: another track of its language plays first, and you keep one for each language".to_string()
        }
        AudioDrop::SaidCommentary => "dropped: you said it is a commentary, and commentaries are left out".to_string(),
        AudioDrop::Derived | AudioDrop::UnwantedLanguage => return None,
        AudioDrop::Flagged { .. } => {
            "dropped: the disc marks it as a director's commentary or a description for people who cannot see the picture"
                .to_string()
        }
        AudioDrop::Secondary => "dropped: the disc marks it as picture-in-picture sound".to_string(),
        AudioDrop::Duplicate { of } => format!("dropped: it is an exact copy of track {of}"),
        AudioDrop::Described { kind } => format!("dropped: TheDiscDB describes it as {}", described(*kind)),
        AudioDrop::Remembered if by_rules => DROPPED_AT_THE_LAST_RIP.to_string(),
        AudioDrop::Remembered => "dropped: an earlier answer for this disc said so".to_string(),
        AudioDrop::Reviewed => "dropped: an earlier answer to this review said so".to_string(),
        // Menu maps design 5.4a (MA-1): the menu's word alone dropped it, which the owner's answer outranks.
        AudioDrop::Menu { role } => match role {
            AudioRole::Commentary => "dropped: the disc's menu calls it a commentary".to_string(),
            AudioRole::AudioDescription => {
                "dropped: the disc's menu calls it a description for people who cannot see the picture".to_string()
            }
            AudioRole::Programme => "dropped: the disc's menu said so".to_string(),
        },
    };
    Some(text)
}

/// Whether an answer can keep a sound track that is left out for `why`: some sheet of its title has an item for it.
pub(crate) fn can_be_kept(why: &AudioDrop) -> bool {
    audio_drop(why, true, false).is_some()
}

/// Why a subtitle track was dropped, in words; None for a drop the owner cannot overrule (ruling T32-R2). `by_rules` is
/// `audio_drop`'s.
fn subtitle_drop(why: &SubtitleDrop, by_rules: bool) -> Option<&'static str> {
    let text = match why {
        SubtitleDrop::OtherLanguage
        | SubtitleDrop::DerivedForcedOnlyEmpty
        | SubtitleDrop::DerivedForcedOnlyUnused
        | SubtitleDrop::NoEvents => return None,
        SubtitleDrop::DirectorsComments => "dropped: the disc marks it as a director's commentary",
        SubtitleDrop::OutsideDialogueGroup => {
            "dropped: its timing does not follow the movie's dialogue, so it is likely a commentary or trivia track"
        }
        SubtitleDrop::Partial => "dropped: it covers only part of the movie",
        SubtitleDrop::ExtraDialogueTrack => "dropped: another kept track carries the same dialogue",
        SubtitleDrop::ExtraForced => "dropped: another forced track is kept",
        SubtitleDrop::ClosedCaptionsUnused => "dropped: these are the disc's closed captions, and an SDH track is kept",
        SubtitleDrop::Remembered if by_rules => DROPPED_AT_THE_LAST_RIP,
        SubtitleDrop::Remembered => "dropped: an earlier answer for this disc said so",
        SubtitleDrop::Reviewed => "dropped: an earlier answer to this review said so",
        SubtitleDrop::NotThatKind => "dropped: you keep one kind of subtitles for each language, and this is the other",
        SubtitleDrop::PartsOnly => "dropped: it covers only the parts in another language, and you leave those out",
        SubtitleDrop::SaidCommentary => "dropped: you said it is a commentary, and special subtitles are left out",
    };
    Some(text)
}

/// The verdict on a subtitle track that the user called a commentary and that is left out for its language (KP2-R3).
const SAID_IN_ANOTHER_LANGUAGE: &str = "dropped: you said it is a commentary, and its language is not one you want";

/// Whether a kept subtitle track counts as English: 8.7 judges it, also one without a language, and its name says so.
pub(crate) fn counts_as_english(track: &SubtitleTrack) -> bool {
    track.name == subtitle_name(Some("eng"), track.role, track.commentary)
}

/// The language of a kept subtitle track in words: English for one that counts as that; any other is called by its own
/// language, or by the disc's code for it when that has no name.
fn subtitle_language<'a>(track: &SubtitleTrack, scan: &'a Stream) -> &'a str {
    if counts_as_english(track) {
        return "English";
    }
    match scan.language.as_deref().filter(|code| !is_no_language(Some(code))) {
        Some(code) => language_name(code).unwrap_or(code),
        None => "unknown-language",
    }
}

/// What the decision did with a kept subtitle track in `language` and how it decided, in words. `by_rules` is whether a
/// remembered role is the rules' and no answer.
fn subtitle_kept(track: &SubtitleTrack, language: &str, by_rules: bool) -> String {
    let what = match track.role {
        SubtitleRole::Forced => format!("forced {language}"),
        SubtitleRole::Regular => format!("regular {language}"),
        SubtitleRole::Sdh => format!("{language} SDH (for the deaf and hard of hearing)"),
        SubtitleRole::Special if track.commentary => format!("{language} commentary"),
        SubtitleRole::Special | SubtitleRole::Further => format!("further {language} subtitles"),
    };
    let how = match track.decided_by.as_str() {
        "flag" => ", from the disc's own marking",
        "description" => ", from TheDiscDB's description",
        "count" => ", from how many lines it has",
        "alignment" => ", from the timing of its lines",
        "closed_captions" => ", as the disc's closed captions",
        "single" => ", as the only full English track",
        "no_mark" => ", since nothing on the disc says what it is",
        "remembered" if by_rules => ", as decided at the last rip of this disc",
        "remembered" => ", from an earlier answer for this disc",
        "reviewed" => ", from an earlier answer to this review",
        _ => "",
    };
    format!("kept as {what}{how}")
}

/// The scan stream `number` of `title`.
fn scan_stream(title: &Title, number: u32) -> Result<&Stream, String> {
    title
        .streams
        .iter()
        .find(|stream| stream.number == number)
        .ok_or_else(|| format!("the scan lists no stream {number} in title {}", title.number))
}

/// The notes of `decision` that name `stream`, as evidence.
fn notes_on(decision: &FileDecision, stream: u32) -> impl Iterator<Item = Evidence> + '_ {
    decision.notes.iter().filter(move |noted| noted.stream == Some(stream)).map(|noted| evidence("note", noted.detail.clone()))
}

fn track_item(key: &str, kind: ItemKind, title: u32, stream: u32) -> Item {
    let (word, answers): (&str, &[&str]) = match kind {
        ItemKind::Audio => ("audio", &AUDIO_ANSWERS),
        _ => ("sub", &SUBTITLE_ANSWERS),
    };
    Item {
        id: format!("{key} {word} {stream}"),
        kind,
        title,
        stream: Some(stream),
        path: None,
        describe: String::new(),
        stands: String::new(),
        order_if_kept: None,
        answers: answers.iter().map(|answer| answer.to_string()).collect(),
        evidence: Vec::new(),
        proposed: None,
        tmdb_diff: None,
        in_doubt: false,
        commentary_stays: false,
        special: false,
        out_by_rules: false,
        second_path: None,
        file: None,
    }
}

/// What a job's answers on what to keep say of the tracks on its sheet (the what-to-keep design, plan 3, Task 7).
/// Everything here is as before for a job without them.
pub(crate) struct WhatToKeep {
    answers: keep::Answers,
    sound: Languages,
    subtitles: Languages,
}

impl WhatToKeep {
    /// Those of a job with `answers` and `plan`.
    fn of(answers: keep::Answers, plan: &Plan) -> WhatToKeep {
        let sound = Languages::of_sound(&answers, &plan.wanted);
        let subtitles = Languages::of_subtitles(&answers, &plan.wanted);
        WhatToKeep { answers, sound, subtitles }
    }

    fn given(&self) -> bool {
        !self.answers.before_choices
    }

    fn keeps(&self, key: Key) -> bool {
        self.given() && self.answers.keeps(key) == Some(true)
    }

    /// What the item of a film's title offers, and the item of a show's: `extra` only while extras are kept, and
    /// neither the film nor an episode for a title that was left out.
    fn title_answers(&self, title: &TitleRecord, kind: ItemKind) -> Vec<String> {
        let offered: &[&str] = match (title.left_out.is_some(), self.keeps(Key::Extras), kind) {
            (true, _, _) => &LEFT_OUT_ANSWERS,
            (false, true, ItemKind::Episode) => &EPISODE_ANSWERS_WITH_EXTRAS,
            (false, false, ItemKind::Episode) => &EPISODE_ANSWERS,
            (false, true, _) => &TITLE_ANSWERS_WITH_EXTRAS,
            (false, false, _) => &TITLE_ANSWERS,
        };
        offered.iter().map(|answer| answer.to_string()).collect()
    }

    /// What a kept sound track is, when it is not the movie's own sound.
    fn special(&self, kind: Option<SoundKind>) -> Option<SoundKind> {
        kind.filter(|_| self.given())
    }

    /// Whether the word "commentary" keeps a sound track in this language, which is now left out for `why`. As the
    /// decision has it, the language still counts, and so does that the track is there twice; no other reason does.
    fn commentary_keeps_sound(&self, language: Option<&str>, why: Option<&AudioDrop>) -> bool {
        let twice = matches!(why, Some(AudioDrop::Duplicate { .. }));
        let wanted = language.is_none_or(|code| is_no_language(Some(code)) || self.sound.contains(code));
        self.keeps(Key::Commentaries) && wanted && !twice
    }

    /// The same for a subtitle track.
    fn commentary_keeps_subtitles(&self, language: Option<&str>) -> bool {
        let wanted = match language.filter(|code| !is_no_language(Some(code))) {
            Some(code) => self.subtitles.contains(code),
            None => self.answers.subtitle_languages != SubtitleLanguages::None,
        };
        self.keeps(Key::SpecialSubtitles) && wanted
    }

    /// `Item.out_by_rules` of a sound track that is left out for `why`. The decision names who made the entry of the
    /// remembered file, not its word: that was "commentary" where the reason says so.
    pub(crate) fn sound_out_by_rules(&self, stream: u32, why: &AudioDrop, sound: &AudioDecision) -> bool {
        let by_the_user = match why {
            AudioDrop::Reviewed => true,
            AudioDrop::SaidCommentary => false,
            _ => sound.remembered_by.contains(&(stream, By::User)),
        };
        self.given() && !by_the_user
    }

    /// The same for a subtitle track, whose reason is `Remembered` or `Reviewed` for the word "drop" alone.
    pub(crate) fn subtitles_out_by_rules(
        &self,
        stream: u32,
        why: &SubtitleDrop,
        subtitles: &SubtitleDecision,
    ) -> bool {
        match why {
            SubtitleDrop::Reviewed => false,
            SubtitleDrop::Remembered => self.remembered_by_rules(stream, subtitles),
            _ => self.given(),
        }
    }

    /// What a subtitle track is that is left out for its kind alone: of the two, the one that the answers do not keep.
    /// Def: the review page's answers, task 9. Use: `review_facts::subtitle_track`.
    pub(crate) fn kind_left_out(&self, why: &SubtitleDrop) -> Option<SubtitleRole> {
        match (why, self.answers.subtitles_for_deaf) {
            (SubtitleDrop::NotThatKind, keep::DeafSubtitles::Ordinary) => Some(SubtitleRole::Sdh),
            (SubtitleDrop::NotThatKind, keep::DeafSubtitles::ForDeaf) => Some(SubtitleRole::Regular),
            _ => None,
        }
    }

    /// Whether the rules gave a kept subtitle track its role, now or at an earlier rip, and no answer of the user's.
    pub(crate) fn subtitles_kept_by_rules(&self, track: &SubtitleTrack, subtitles: &SubtitleDecision) -> bool {
        match track.decided_by.as_str() {
            "reviewed" => false,
            "remembered" => self.remembered_by_rules(track.stream, subtitles),
            _ => self.given(),
        }
    }

    /// Whether what an earlier rip's file says of a subtitle track is the rules' and no answer of the user's.
    fn remembered_by_rules(&self, stream: u32, subtitles: &SubtitleDecision) -> bool {
        self.given() && !subtitles.remembered_by.contains(&(stream, By::User))
    }

    /// The sound tracks that a wanted title with this decision has in languages not chosen, and that its sheet lists
    /// with `--all` alone (KP3-E24): one held for no_wanted_audio lists them always (ruling T32-E25).
    fn sound_listed_with_all(&self, decision: &FileDecision) -> Vec<u32> {
        if !self.given() || decision.reviews.contains(&ReviewReason::NoWantedAudio) {
            return Vec::new();
        }
        let other_language = |(_, why): &&(u32, AudioDrop)| *why == AudioDrop::UnwantedLanguage;
        decision.audio.dropped.iter().filter(other_language).map(|(stream, _)| *stream).collect()
    }

    /// What no_wanted_audio says of the title `scanned` with this sound, which is what is there (KP3-E18): what the
    /// menu says of the one track it could not leave out, else what the kept tracks are, else what was left out.
    fn missing_sound(&self, sound: &AudioDecision, scanned: &Title) -> NoOwnSound {
        if !self.given() {
            return NoOwnSound::NoneWanted;
        }
        let named = sound.menu.iter().find(|applied| applied.outcome == MenuOutcome::WouldLeaveNone);
        if let Some(applied) = named {
            return match applied.role {
                AudioRole::AudioDescription => NoOwnSound::MenuSaysForBlind,
                _ => NoOwnSound::MenuSaysCommentary,
            };
        }
        // A simpler copy is no special track, and no other sound than the track it was made from.
        let (own, others): (Vec<&AudioTrack>, Vec<&AudioTrack>) =
            sound.kept.iter().partition(|track| track.kind.is_none());
        if others.iter().any(|track| track.kind != Some(SoundKind::SimplerCopy)) {
            return NoOwnSound::OnlySpecial;
        }
        // Without a suspicion a kept track in a chosen language would be the movie's own sound, and nothing be missed.
        if own.iter().any(|track| !is_no_language(track.language.as_deref())) {
            return NoOwnSound::MayBeCommentary;
        }
        // The tracks that were left out though they are in a chosen language, or may be, having none.
        let language = |stream: u32| {
            let found = scanned.streams.iter().find(|each| each.number == stream);
            found.and_then(|each| each.language.as_deref()).filter(|code| !is_no_language(Some(code)))
        };
        let missed: Vec<(Option<&str>, &AudioDrop)> = sound
            .dropped
            .iter()
            .filter(|(_, why)| !matches!(why, AudioDrop::Derived | AudioDrop::UnwantedLanguage))
            .map(|(stream, why)| (language(*stream), why))
            .filter(|(code, _)| code.is_none_or(|code| self.sound.contains(code)))
            .collect();
        let special = |(code, why): &(Option<&str>, &AudioDrop)| {
            let what_it_is = matches!(
                why,
                AudioDrop::Flagged { .. }
                    | AudioDrop::Secondary
                    | AudioDrop::Described { .. }
                    | AudioDrop::SaidCommentary
                    | AudioDrop::Menu { .. }
            );
            code.is_some() && what_it_is
        };
        match (missed.is_empty(), own.len()) {
            (true, 0) => NoOwnSound::NoneWanted,
            (true, 1) => NoOwnSound::OneWithoutLanguage,
            (true, _) => NoOwnSound::SomeWithoutLanguage,
            (false, 0) if missed.iter().all(special) => NoOwnSound::OnlySpecial,
            (false, _) => NoOwnSound::NoneKept,
        }
    }
}

/// The sentence of no_wanted_audio for what `WhatToKeep::missing_sound` found.
fn missing_sound_sentence(why: NoOwnSound) -> &'static str {
    match why {
        NoOwnSound::NoneWanted => NO_WANTED_AUDIO,
        NoOwnSound::NoneKept => NONE_KEPT,
        NoOwnSound::OnlySpecial => ONLY_SPECIAL_AUDIO,
        NoOwnSound::MayBeCommentary => MAY_BE_COMMENTARY,
        NoOwnSound::OneWithoutLanguage => ONE_WITHOUT_LANGUAGE,
        NoOwnSound::SomeWithoutLanguage => SOME_WITHOUT_LANGUAGE,
        NoOwnSound::MenuSaysCommentary => MENU_SAYS_COMMENTARY,
        NoOwnSound::MenuSaysForBlind => MENU_SAYS_FOR_BLIND,
    }
}

/// The sound track that the file plays by default (8.10 and `tracks::layout`): the kept track flagged default, else
/// the first kept track.
pub(crate) fn first_sound(sound: &AudioDecision) -> Option<u32> {
    sound.kept.iter().find(|track| track.default).or(sound.kept.first()).map(|track| track.stream)
}

/// The audio items of a decided title, by stream: every kept track and every dropped one the owner can overrule
/// (`audio_drop`). The tracks dropped for their language are among them with `other_languages`, and always on a title
/// held for no_wanted_audio, since every track of such a title is dropped so (ruling T32-E25). Under the answers on
/// what to keep a kept commentary stands as that word, so that giving it again is no answer, and any other special
/// track as "keep", also where it plays by default.
fn audio_items(
    key: &str,
    scanned: &Title,
    decision: &FileDecision,
    to_keep: &WhatToKeep,
    other_languages: bool,
) -> Result<Vec<Item>, String> {
    let other_languages = other_languages || decision.reviews.contains(&ReviewReason::NoWantedAudio);
    let kept = &decision.audio.kept;
    let default = first_sound(&decision.audio);
    let mut items = Vec::new();
    for (place, track) in kept.iter().enumerate() {
        let mut item = track_item(key, ItemKind::Audio, scanned.number, track.stream);
        let is_default = default == Some(track.stream);
        item.describe = describe(track.language.as_deref(), Some(track.name.clone()));
        let special = to_keep.special(track.kind);
        let stands = match special {
            Some(SoundKind::Commentary) => "commentary",
            None if is_default => "default",
            _ => "keep",
        };
        item.stands = stands.to_string();
        item.special = special.is_some();
        item.commentary_stays = to_keep.commentary_keeps_sound(track.language.as_deref(), None);
        item.order_if_kept = Some(place as u32);
        item.evidence.push(evidence("verdict", if is_default { "kept, and played by default" } else { "kept" }));
        item.evidence.extend(notes_on(decision, track.stream));
        items.push(item);
    }
    for (stream, why) in &decision.audio.dropped {
        let by_rules = to_keep.sound_out_by_rules(*stream, why, &decision.audio);
        let Some(verdict) = audio_drop(why, other_languages, by_rules) else { continue };
        let scan = scan_stream(scanned, *stream)?;
        let what = match scan.channels {
            Some(channels) => format!("{}, {channels} channels", scan.codec.display),
            None => scan.codec.display.clone(),
        };
        let mut item = track_item(key, ItemKind::Audio, scanned.number, *stream);
        item.describe = describe(scan.language.as_deref(), Some(what));
        item.stands = "drop".to_string();
        item.commentary_stays = to_keep.commentary_keeps_sound(scan.language.as_deref(), Some(why));
        item.out_by_rules = by_rules;
        item.order_if_kept = Some(kept.len() as u32);
        item.evidence.push(evidence("verdict", verdict));
        item.evidence.extend(notes_on(decision, *stream));
        items.push(item);
    }
    items.sort_by_key(|item| item.stream);
    Ok(items)
}

/// The subtitle items of a decided title, by stream: every kept track and every dropped one the owner can overrule,
/// each with its lines, or why it has none. A kept commentary stands as that word, so that giving it again is no
/// answer. A track that stands as special or further offers its own word too, which no other track does. A track that
/// the user called a commentary is listed also where its language leaves it out (`SAID_IN_ANOTHER_LANGUAGE`), so that
/// the word can be taken back.
fn subtitle_items(
    inputs: &DocInputs<'_>,
    key: &str,
    scanned: &Title,
    decision: &FileDecision,
    to_keep: &WhatToKeep,
) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    let tracks = decision.subtitles.kept.iter().map(|track| (track.stream, Some(track), None));
    let called = |stream: &u32| decision.subtitles.called_commentary.contains(stream);
    let dropped = decision.subtitles.dropped.iter().filter_map(|(stream, why)| {
        let by_rules = to_keep.subtitles_out_by_rules(*stream, why, &decision.subtitles);
        let text = subtitle_drop(why, by_rules).or_else(|| called(stream).then_some(SAID_IN_ANOTHER_LANGUAGE))?;
        Some((*stream, None, Some((by_rules, text))))
    });
    for (stream, kept, why) in tracks.chain(dropped) {
        let scan = scan_stream(scanned, stream)?;
        let mut item = track_item(key, ItemKind::Subtitle, scanned.number, stream);
        let events = kept.and_then(|track| track.events);
        item.describe = describe(scan.language.as_deref(), events.map(|count| format!("{} lines", thousands(count))));
        item.commentary_stays = to_keep.commentary_keeps_subtitles(scan.language.as_deref());
        match kept {
            Some(track) => {
                let word = if track.commentary { "commentary" } else { track.role.as_str() };
                item.stands = word.to_string();
                if !item.answers.iter().any(|answer| answer == word) {
                    item.answers.push(word.to_string());
                }
                let by_rules = to_keep.subtitles_kept_by_rules(track, &decision.subtitles);
                let verdict = subtitle_kept(track, subtitle_language(track, scan), by_rules);
                item.evidence.push(evidence("verdict", verdict));
            }
            None => {
                item.stands = "drop".to_string();
                if let Some((by_rules, text)) = why {
                    item.evidence.push(evidence("verdict", text));
                    item.out_by_rules = by_rules;
                }
            }
        }
        if let Some(count) = events {
            item.evidence.push(evidence("events", format!("{} lines in the title", thousands(count))));
        }
        let at = (key.to_string(), stream);
        for line in inputs.lines.get(&at).into_iter().flatten() {
            item.evidence.push(evidence("lines", line.clone()));
        }
        if let Some(why) = inputs.unread.get(&at) {
            item.evidence.push(evidence("unread", why.clone()));
        }
        item.evidence.extend(notes_on(decision, stream));
        items.push(item);
    }
    items.sort_by_key(|item| item.stream);
    Ok(items)
}

/// A title's collision item: its final path, with the file there when the engine found it. A decision whose path
/// carries a keep-both copy label (`copy`) has already kept both, so the item offers only `keep_both` (T33-R8):
/// `replace` would act on the owner's file at the plain path, which the copy label kept.
fn collision_item(inputs: &DocInputs<'_>, key: &str, title: u32, path: &str, copy: Option<u32>) -> Item {
    let file = inputs.collisions.iter().find(|(colliding, _)| same_path(colliding, path)).map(|(_, file)| file);
    Item {
        id: format!("{key} collision"),
        kind: ItemKind::Collision,
        title,
        stream: None,
        path: Some(path.to_string()),
        describe: path.to_string(),
        stands: String::new(),
        order_if_kept: None,
        answers: COLLISION_ANSWERS
            .iter()
            .filter(|answer| copy.is_none() || **answer == "keep_both")
            .map(|answer| answer.to_string())
            .collect(),
        evidence: file.map(|file| evidence("file", file.clone())).into_iter().collect(),
        proposed: None,
        tmdb_diff: None,
        in_doubt: false,
        commentary_stays: false,
        special: false,
        out_by_rules: false,
        second_path: None,
        file: None,
    }
}

/// Of a title's tracks, the ones that `raised`, the reasons of its audio or its subtitles point, are about (KP3-R13):
/// what the decision has in doubt for commentary_detected or subtitle_ambiguous, and what a measuring pass without a
/// result leaves to the user (KP4-E18). Else these reasons are about the title as a whole.
fn tracks_asked_about(raised: &[ReviewReason], decision: Option<&FileDecision>) -> Vec<u32> {
    let Some(decision) = decision else {
        return Vec::new();
    };
    let mut streams = Vec::new();
    for reason in raised {
        match reason {
            ReviewReason::CommentaryDetected => streams.extend(&decision.audio.in_doubt),
            ReviewReason::SubtitleAmbiguous => streams.extend(&decision.subtitles.in_doubt),
            _ => {}
        }
        streams.extend(missing_for(*reason, decision).into_iter().flat_map(|(missing, _)| &missing.streams));
    }
    streams
}

/// The measuring passes without a result that raised `reason`, each with what nobody knows (`decision::missing_pass`).
fn missing_for(reason: ReviewReason, decision: &FileDecision) -> Vec<(&MissingPass, &'static str)> {
    let all = decision.missing.iter().filter_map(|missing| Some((missing, missing_pass(missing)?)));
    all.filter(|(_, (raised, _))| *raised == reason).map(|(missing, (_, unknown))| (missing, unknown)).collect()
}

/// The sentences of `reason` on a point of the title `key`, and their facts (KP4-E18): its own, which says what lazymkv
/// found, and then one for each pass without a result that raised it, which says what nobody measured. Its own is left
/// out where only such passes raised it (`only_unmeasured`), and the reason is then no fact either. Only what was
/// measured says which track sounds most like the film, so a doubt that the disc's menu alone has is said in the menu's
/// words (KP4-E22). For no_wanted_audio the own sentence says what is there (`WhatToKeep::missing_sound`).
fn said_of_a_title(
    reason: ReviewReason,
    key: &str,
    decision: Option<&FileDecision>,
    scanned: &Title,
    to_keep: &WhatToKeep,
) -> (String, Vec<Fact>) {
    let title = || key.to_string();
    let mut facts = Fact::of(&[reason], Some(key));
    let Some(decision) = decision else { return (sentence(reason).to_string(), facts) };
    if reason == ReviewReason::NoWantedAudio {
        let why = to_keep.missing_sound(&decision.audio, scanned);
        facts.push(Fact::NoOwnSound { title: title(), why });
        return (missing_sound_sentence(why).to_string(), facts);
    }
    let mut said = Vec::new();
    if only_unmeasured(reason, decision) {
        facts.clear();
    } else if decision.audio.doubted_by_menu && reason == ReviewReason::AudioReferenceUnclear {
        let role = menu_role_of_the_main_track(&decision.audio);
        said.push(menu_on_the_main_track(role).to_string());
        facts.push(Fact::MenuOnMain { title: title(), role });
    } else {
        said.push(sentence(reason).to_string());
    }
    for (pass, unknown) in missing_for(reason, decision) {
        said.push(format!("{}.", capitalised(unknown)));
        facts.push(Fact::NotMeasured { title: title(), pass: pass.clone() });
    }
    (said.join(" "), facts)
}

/// What the disc's menu calls the main track where it raised audio_reference_unclear; None when it names others.
fn menu_role_of_the_main_track(audio: &AudioDecision) -> Option<AudioRole> {
    audio.menu.iter().find(|applied| applied.outcome == MenuOutcome::Reference).map(|applied| applied.role)
}

/// What the sheet says of the main track then: what the menu calls it, or else that another one would be the main track
/// without those that it names.
fn menu_on_the_main_track(role: Option<AudioRole>) -> &'static str {
    match role {
        Some(AudioRole::AudioDescription) => MENU_SAYS_MAIN_FOR_BLIND,
        Some(_) => MENU_SAYS_MAIN_COMMENTARY,
        None => MENU_LEAVES_ANOTHER_MAIN,
    }
}

/// Marks every title and episode item of a titles point as asked about, when one of `raised` is a reason of the point
/// and `settings`, the job's own, have the answers on what to keep (KP3-R13). A job from before the questions keeps
/// its document as it was. A title that stands as an extra is not among them: nothing is asked about it.
fn ask_about_titles(titles: &mut [DocTitle], raised: &[ReviewReason], settings: &Settings) {
    if raised.is_empty() || settings.keep.is_none() {
        return;
    }
    for item in titles.iter_mut().flat_map(|title| &mut title.items) {
        item.in_doubt |=
            matches!(item.kind, ItemKind::Title | ItemKind::Episode) && item.stands != review_tv::EXTRA;
    }
}

/// The IDs of the items that a reason is about (`Item.in_doubt`), of every title of `doc`: what the user was asked
/// (the what-to-keep design, plan 3, KP3-R9 and R13).
pub fn asked_items(doc: &ReviewDoc) -> BTreeSet<String> {
    items_of(doc).filter(|item| item.in_doubt).map(|item| item.id.clone()).collect()
}

/// Whether the engine looked at `path` and found nothing there: it is in `nothing_at`, and no file is found at it
/// (a path in both sets cannot happen; the file wins).
fn is_empty_spot(inputs: &DocInputs<'_>, path: &str) -> bool {
    inputs.nothing_at.iter().any(|other| same_path(other, path))
        && !inputs.collisions.keys().any(|other| same_path(other, path))
}

/// The item kind that answers a point kind; None for the points that have no item.
fn item_kind(kind: PointKind) -> Option<ItemKind> {
    match kind {
        PointKind::Audio => Some(ItemKind::Audio),
        PointKind::Subtitles => Some(ItemKind::Subtitle),
        PointKind::Collision => Some(ItemKind::Collision),
        PointKind::Titles => Some(ItemKind::Title),
        PointKind::Identity | PointKind::Folder | PointKind::Rip => None,
    }
}

/// `DocTitle.role` of a title: `planned`'s role in the answers' own words, with a feature's edition name taken from
/// its `decision` when it has one, else from the plan through `naming::edition_label`, as the decision's was made.
fn role_of(planned: Option<&PlannedTitle>, decision: Option<&FileDecision>) -> String {
    match planned.map(|planned| &planned.role) {
        Some(PlannedRole::NotWanted) => "not_wanted".to_string(),
        Some(PlannedRole::Extra { .. }) => review_tv::EXTRA.to_string(),
        Some(PlannedRole::Episode(_)) => "episode".to_string(),
        Some(PlannedRole::Feature { edition, theatrical }) => {
            let planned_name = || edition.as_deref().map(edition_label);
            let name = decision.and_then(|decision| decision.edition.clone()).or_else(planned_name);
            match name.filter(|name| !name.is_empty()) {
                Some(name) if !theatrical => format!("cut {name}"),
                _ => "feature".to_string(),
            }
        }
        None => "feature".to_string(),
    }
}

/// A title's length as `h:mm:ss`, its chapters and its size in decimal gigabytes, three spaces apart; a length or a
/// size the scan does not give is left out.
fn title_facts(scanned: &Title) -> String {
    let mut facts = Vec::new();
    if let Some(seconds) = scanned.seconds {
        facts.push(format!("{}:{:02}:{:02}", seconds / 3600, seconds % 3600 / 60, seconds % 60));
    }
    facts.push(match scanned.chapters {
        0 => "no chapters".to_string(),
        1 => "1 chapter".to_string(),
        n => format!("{n} chapters"),
    });
    if let Some(bytes) = scanned.size {
        facts.push(format!("{:.1} GB", bytes as f64 / 1e9));
    }
    facts.join("   ")
}

/// A film's title item (T34-R8): its role as it stands, its facts, its staged file to watch, and the `answers` it
/// offers (`WhatToKeep::title_answers`).
fn title_item(key: &str, scanned: &Title, staged: Option<&String>, role: &str, answers: Vec<String>) -> Item {
    Item {
        id: format!("{key} title"),
        kind: ItemKind::Title,
        title: scanned.number,
        stream: None,
        path: staged.cloned(),
        describe: title_facts(scanned),
        stands: role.to_string(),
        order_if_kept: None,
        answers,
        evidence: Vec::new(),
        proposed: None,
        tmdb_diff: None,
        in_doubt: false,
        commentary_stays: false,
        special: false,
        out_by_rules: false,
        second_path: None,
        file: None,
    }
}

/// Whether `title` is wanted as the film or the show: its planned role is neither `NotWanted` (T34-R5) nor `Extra`.
fn wanted(plan: &Plan, title: &TitleRecord) -> bool {
    let is_out = |role: &PlannedRole| matches!(role, PlannedRole::NotWanted | PlannedRole::Extra { .. });
    !plan.titles.iter().any(|planned| planned.key == title.key && is_out(&planned.role))
}

/// The final paths that the decisions of two or more wanted titles hold (T34-R9), each with its titles' keys in plan
/// order, but for the titles that do not take their decision's path (`moved`, PU-2).
fn shared_paths(record: &JobRecord, plan: &Plan, moved: impl Fn(&str) -> bool) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for planned in plan.main_titles() {
        let Some(title) = record.titles.iter().find(|title| title.key == planned.key) else { continue };
        let path = title.decision.as_ref().and_then(|decision| decision.path.as_ref());
        let Some(path) = path.filter(|_| !moved(&title.key)) else { continue };
        match groups.iter_mut().find(|(shared, _)| same_path(shared, &path.path)) {
            Some((_, keys)) => keys.push(title.key.clone()),
            None => groups.push((path.path.clone(), vec![title.key.clone()])),
        }
    }
    groups.retain(|(_, keys)| keys.len() > 1);
    groups
}

/// The identity's list (T34-R12): the results of `search` whose identity `plan` holds as plausible, in the search's
/// order; when none is, its first `CANDIDATES_MAX` results; empty with no search. When only the disc's name without its
/// edition and part marks found the plausible ones (`only_without_marks`), the search's other results follow them, up
/// to `CANDIDATES_MAX` in all, since the shorter name may be another film's. A show of the list, but not of those that
/// follow, whose ID is in `session_order` (of several, the earliest there) moves to the front and is the show of the
/// last disc filed (Z4-7): its index, 0, is returned as the default.
fn candidates(
    plan: &Plan,
    search: Option<&TmdbSearch>,
    session_order: &[i64],
) -> (Vec<IdentityCandidate>, Option<usize>) {
    let found: Vec<IdentityCandidate> = search
        .into_iter()
        .flat_map(|search| &search.results)
        .filter_map(IdentityCandidate::of)
        .collect();
    let plausible = |each: &&IdentityCandidate| {
        plan.identity.plausible.contains(&TmdbIdentity { kind: each.kind, id: each.id })
    };
    let chosen: Vec<IdentityCandidate> = found.iter().filter(plausible).cloned().collect();
    let shorter = search.zip(plan.evidence.name.as_ref()).map(|(search, name)| only_without_marks(search, name));
    let by_shorter = !chosen.is_empty() && shorter.as_ref() == Some(&plan.identity.plausible);
    let others: Vec<IdentityCandidate> = found
        .iter()
        .filter(|each| by_shorter && !plausible(each))
        .take(CANDIDATES_MAX.saturating_sub(chosen.len()))
        .cloned()
        .collect();
    let mut chosen = if chosen.is_empty() { found.into_iter().take(CANDIDATES_MAX).collect() } else { chosen };
    let filed = session_order
        .iter()
        .find_map(|id| chosen.iter().position(|each| each.kind == TmdbKind::Tv && each.id == *id));
    if let Some(at) = filed {
        let mut first = chosen.remove(at);
        first.last_filed = true;
        chosen.insert(0, first);
    }
    chosen.extend(others);
    (chosen, filed.map(|_| 0))
}

/// Whether an extra of a film has its line on the sheet of `plan`, which is a show's with `tv` (KP6-R12). A film's
/// sheet only counts the extras, so that nothing is asked about them, but for two: one that the user named themselves,
/// so that they can take the word back (KP6-E18), and one among `long`, the titles that the sheet calls long enough to
/// be the film. A disc that was planned as a show may have the film among its extras, so its film's sheet lists them,
/// as a show's sheet always does. One that was `left_out` can be neither. `left_open_after_a_copy` has the third kind.
fn lists_extra(plan: &Plan, title: &TitleRecord, tv: bool, long: &[u32]) -> bool {
    let may_be_the_film = || named_an_extra(plan, title.scan_title) || long.contains(&title.scan_title);
    tv || plan.kind == Kind::Tv || (title.left_out.is_none() && may_be_the_film())
}

/// Whether `title`, an extra of a film that `lists_extra` only counts, is long enough to be a film on a disc that was
/// copied whole (KP6-E21). Only there was the user asked what the titles are, and one that they left open became an
/// extra, also when it is a version of the film. So its sheet lists it as the extra it is, to be dropped or named a
/// version. Nothing is suggested for it.
fn left_open_after_a_copy(plan: &Plan, title: &TitleRecord, disc: &Disc, settings: &Settings) -> bool {
    let seconds = disc.titles.get(&title.scan_title).and_then(|scanned| scanned.seconds);
    let is_long = seconds.is_some_and(|seconds| u64::from(seconds) >= u64::from(settings.feature_min_minutes) * 60);
    plan.mode == Mode::Copy && title.left_out.is_none() && is_long
}

/// Whether the user's own answers made the scan title `number` the extra that `plan` has (`PlannedTitle.remembered`).
fn named_an_extra(plan: &Plan, number: u32) -> bool {
    plan.extras().any(|extra| extra.title == number && extra.remembered)
}

/// A title's sorted reasons: its rip's and its decision's.
fn title_reasons(title: &TitleRecord) -> Vec<ReviewReason> {
    let mut reasons = title.rip_reviews.clone();
    reasons.extend(title.decision.iter().flat_map(|decision| decision.reviews.iter().copied()));
    sorted_unique(reasons)
}

/// The refusal `build` gives for `record` when it has nothing to review (phase 3 design, part 6.2): `job <id> is
/// <state>: there is nothing to review` for a state other than held (at the disposition gate or after the copy) or
/// Filed, else `job <id>
/// has no plan: there is nothing to review` for a job with no plan; None when there is something to review. A reader
/// whose scan cannot be read gives this refusal before the scan's error (such a job may have no scan). Def: the final
/// review (E-I4). Use: P3-T9, P3-T13.
pub fn nothing_to_review(record: &JobRecord) -> Option<Refusal> {
    let not_waiting = |why: &str| {
        Refusal::new(RefusalCode::NotWaiting, format!("job {} {why}: there is nothing to review", record.id))
    };
    match &record.state {
        State::NeedsReview { held: Held::DispositionGate | Held::AfterCopy } | State::Filed => {}
        other => return Some(not_waiting(&format!("is {}", other.as_str()))),
    }
    record.plan.is_none().then(|| not_waiting("has no plan"))
}

/// The review document of a job held at the disposition gate or filed (phase 3 design, part 6.2; rulings T32-R1 to
/// T32-R4): its points in spec 8.8's order of reasons (a held job's only for the reasons it carries; with `all`, or for
/// a filed job, the identity and titles points, and every title's audio and subtitles points listing all its items),
/// and every ripped title with its items. No reason raises a point on a filed job: the owner approved its reasons when
/// it was filed, so its own sheet has no open point (phase 3 design, part 7; ruling T33-E27), only the points that say
/// each item can still be changed, and no collision item (ruling T33-R1). Its sheet for another film or show can have
/// one, the folder point (LF-R8). `ReviewDoc.reasons` still lists what the record
/// carries. The identity point lists `IDENTITY_ID`, can be answered on every plan (phase 4 design, part 8.2), and its
/// list comes from `inputs.search` (T34-R12), led by the show of the last disc filed (Z4-7). The sheet's kind is
/// `review_tv::sheet_kind`'s (T43-R6). A film's sheet's titles point holds each title's item in plan order; a show's
/// holds each title's episode item in the order of its line, with `review_tv::show_block`'s show block and lines (phase
/// 4 design, parts 8.1 and 8.3). The titles point is shown when a reason raises it, with `all`, or on a held job when a
/// title waits for an answer that nothing stands for (`review_tv::waits_for_an_answer`) or when no library folder for
/// the sheet's kind is set (`review_tv::no_library_folder`; sentence 28 and design part 8.6 for a show, spec 11 for
/// both); shown for that alone, it takes no answer. A title that is not wanted has only its title item. When the
/// decisions of two titles hold one path, the path is the titles point's (T34-R9): path_collision is one of its
/// reasons, its sentence ends with sentence 2, and the path gives no collision item or point. A held title whose
/// decision holds episode_unlisted adds sentence 2 of T42-R2 to the titles point's sentence, one held for
/// episode_misnumbered its own line (PU-2, `review_tv::misnumbered`) and one held for episode_length_off its own
/// (PU-2). A misnumbered title does not take its decision's path, so it has no collision item or point, no `final_path`
/// and no part in a shared path. Neither does a title whose path is in a library folder that is gone
/// (`in_a_folder_that_is_gone`), but a path that two titles share there is still said, since they would be one file in
/// any folder. A film's sheet of a TV plan whose scan lists a film-length title that was not ripped adds sentence 16; a
/// show's sheet adds sentences 15 and 28 (`review_tv::episodes_not_ripped`, `no_library_folder`). On a sheet built for
/// another movie or show than the job's own, and for a title that takes the season the request names
/// (`in_another_season`), no title takes its decision's path: no `final_path`, no collision item or point and no shared
/// path (the review page's design, part 9).
/// Such a sheet for another movie or show leaves path_collision out of the job's reasons on its points;
/// `ReviewDoc.reasons` stays. Err is `nothing_to_review`'s refusal first, and Err for a title or stream the scan lacks.
/// A title whose final path is in `nothing_at` (and holds no file) has its collision point without an item and says
/// nothing is there (phase 3 design, part 6.7). A job held after its copy gets `after_copy`'s document. The identity's
/// list on a filed job's sheet has no session default (Z4-7). On a held film's
/// sheet whose titles point takes answers, `inputs.tmdb`'s running time, when it is the sheet's film's, gives each
/// unsettled title its difference and maybe a proposal, and the point its sentence (`review_cuts::propose`; phase 4
/// design, part 9). The titles point of a film held for film_too_short says how short it is (PU-1), or that another
/// title of the scan is long enough to be the film, and, unless the job holds path_collision, a decision of it has no
/// final path or `check_sound` refuses it as it stands, that approving files it; sentence 16 follows when no such title
/// was ripped and remembering the film gets at one (`review_cuts::remembering_helps`), and `ReviewDoc.not_ripped` then
/// counts them. A sheet built for another film or show than the job's own leaves that reason, episode_misnumbered and
/// episode_length_off out. When that sheet's film is too long for the ripped titles of a held job, no film-length title
/// was left unripped and no title of the scan is long enough for it, `DocIdentity.short` is set and the identity point,
/// then always shown, says so. In doubt (`Item.in_doubt`) are the items that a reason of their point is about: a track
/// the decision has in doubt or a pass without a result was due for (`tracks_asked_about`), and the titles of a titles
/// point that a reason raised (`ask_about_titles`). For a job with the answers on what to keep `all` also lists the
/// sound tracks left out for their language (KP3-E24). The folder point (LF-R6) is the job's, from `inputs.folder`'s
/// look at the library for the sheet's film or show (`folder_point`): open while that look has no answer or a title is
/// held for folder_found, on a sheet built for another film or show for the look alone; else shown closed, with `all`
/// or for a filed job, when it has a folder to choose. An extra has no reasons, whatever the drive said of it, and it
/// asks nothing: a show's sheet has its line, a film's counts it (`lists_extra`, `ReviewDoc.extras`). Beside each
/// sentence stand its facts (`Point.facts`), made from the same values, and each title with a decision lists what
/// became of its tracks (`review_facts::tracks_of`). Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14. Changed: phase 4
/// pull request 3, Tasks 4, 7 and 11; pull request 4, Task 1; phase 4b, PU-1 and PU-2; the library folders plan, Task
/// 4; the review page's answers, task 4.
pub fn build(inputs: &DocInputs<'_>) -> Result<ReviewDoc, Refusal> {
    document(inputs, inputs.all)
}

/// The document that a request's answers are checked against (`check`): `build`'s, with an item also for each sound
/// track that only `--all` lists, since the user may have answered that sheet (the what-to-keep design, plan 3,
/// KP3-E24). No point names such an item and `DocTitle.sound_not_listed` stays, so what the sheet asks about, its
/// groups and its refusals are those of the sheet that `inputs` gives. For a job from before the questions on what to
/// keep it is `build`'s.
pub fn build_to_check(inputs: &DocInputs<'_>) -> Result<ReviewDoc, Refusal> {
    document(inputs, true)
}

/// `build`, with an item for each sound track in another language where `other_languages`.
fn document(inputs: &DocInputs<'_>, other_languages: bool) -> Result<ReviewDoc, Refusal> {
    let record = inputs.record;
    if let Some(refusal) = nothing_to_review(record) {
        return Err(refusal);
    }
    let Some(plan) = record.plan.as_ref() else { unreachable!("nothing_to_review refuses a job with no plan") };
    let to_keep = WhatToKeep::of(inputs.settings.answers()?, plan);
    let held = match &record.state {
        State::Filed => HeldAs::Filed,
        State::NeedsReview { held: Held::AfterCopy } => return after_copy(inputs, plan, &to_keep),
        _ => HeldAs::Gate,
    };
    let since_unix = match held {
        HeldAs::Filed => record.filed_unix.unwrap_or(record.updated_unix),
        _ => record.updated_unix,
    };
    let filed = held == HeldAs::Filed;
    let every = inputs.all || filed;
    let tv = review_tv::sheet_kind(plan, &inputs.with) == Kind::Tv;
    let (show, mut lines) = match tv {
        true => {
            let (show, lines) = review_tv::show_block(inputs, plan);
            (Some(show), lines)
        }
        false => (None, BTreeMap::new()),
    };
    // PU-2: a misnumbered title does not take its decision's path, which holds the wrong number, so nothing on the
    // sheet speaks of that path. Decide looks at the path of the number the title is given.
    let misnumbered = review_tv::misnumbered(inputs, plan);
    let moved = |key: &str| misnumbered.iter().any(|(title, _)| title.key == key);
    // PU-1, PU-2, LF-R8: a sheet built for another film or show than the job's own says nothing of what is open about
    // the job's own.
    let other = inputs.with.identity.filter(|named| Some(*named) != plan.identity.tmdb);
    let library = library_folder(inputs, plan);
    // LF-R6: whether the folder is still to be answered: an approval alone then holds the job again. On a sheet for
    // another film or show the look for that one says it, whatever the job's own state.
    let folder_open = match other {
        Some(_) => library.is_some_and(|folder| folder.open),
        None => !filed && (library.is_some_and(|folder| folder.open) || asks_for_the_folder(record)),
    };
    // A decision's path is of the job's own movie or show, in the season the title has there.
    let elsewhere = |key: &str| other.is_some() || in_another_season(plan, &inputs.with, key);
    // No reason raises a point on a filed job, so a shared path is the titles point's only on a held one.
    let shared = match filed {
        true => Vec::new(),
        false => shared_paths(record, plan, |key| moved(key) || elsewhere(key)),
    };

    let mut ordered: Vec<&TitleRecord> = record.titles.iter().collect();
    ordered.sort_by(|a, b| a.key.cmp(&b.key));
    let mut job_reasons = if filed { Vec::new() } else { plan.reviews.clone() };
    let mut points = Vec::new();
    let mut titles = Vec::new();
    let extras_kept = to_keep.keeps(Key::Extras);
    // PU-1: the titles that the sheet of a film that is too short calls long enough to be it.
    let short = record.titles.iter().filter(|_| !filed && other.is_none()).find_map(|title| {
        let decision = title.decision.as_ref()?;
        decision.short.filter(|_| decision.reviews.contains(&ReviewReason::FilmTooShort))
    });
    let long = short.map(|short| review_cuts::long_enough(inputs.disc, inputs.settings, short.runtime_min));
    let mut extras = Vec::new();
    // The extras with a row of which nothing is suggested, whatever their length.
    let mut settled = Vec::new();
    for title in ordered {
        let is_extra = plan.is_extra(&title.key);
        if extras_kept && is_extra {
            let by_the_user = named_an_extra(plan, title.scan_title);
            let is_listed = lists_extra(plan, title, tv, long.as_deref().unwrap_or_default());
            if !is_listed && !left_open_after_a_copy(plan, title, inputs.disc, inputs.settings) {
                extras.extend(title.left_out.is_none().then(|| counted_extra(title)));
                continue;
            }
            if title.left_out.is_none() && (by_the_user || !is_listed) {
                let seconds = inputs.disc.title(title.scan_title)?.seconds;
                settled.push(SettledExtra { key: title.key.clone(), seconds, by_the_user });
            }
        }
        // An extra holds no job, whatever the drive said of it.
        let reasons = if is_extra { Vec::new() } else { title_reasons(title) };
        if !filed {
            job_reasons.extend(reasons.iter().copied());
        }
        let scanned = inputs.disc.title(title.scan_title)?;
        let planned = plan.titles.iter().find(|planned| planned.key == title.key);
        let role = role_of(planned, title.decision.as_ref());
        let line = lines.remove(&title.key);
        let staged = inputs.staged.get(&title.key).filter(|_| title.left_out.is_none());
        let mut items = Vec::new();
        match (&show, &line) {
            (Some(show), Some(line)) => {
                let answers = to_keep.title_answers(title, ItemKind::Episode);
                items.push(episode_item(&title.key, scanned, staged, line, show, &role, answers));
            }
            _ if !tv => {
                let answers = to_keep.title_answers(title, ItemKind::Title);
                items.push(title_item(&title.key, scanned, staged, &role, answers));
            }
            _ => {}
        }
        // The final path of a title whose collision point has nothing at it: no collision item, only the sentence.
        let mut nothing_at: Option<String> = None;
        // LF-R6: a title of a job held at filing does not take the path it had in a folder that is gone either.
        // Nor does one a path that the sheet's movie, show or season would not give it.
        let not_taken = moved(&title.key) || elsewhere(&title.key) || in_a_folder_that_is_gone(inputs, plan, title);
        // Whether the title's path_collision is no point of its own: its path is one another title's decision holds too
        // (T34-R9), or one it does not take.
        let mut no_collision = not_taken;
        // The sound tracks that this sheet does not list and `--all` would (KP3-E24): on no point, also as items.
        let mut not_listed: Vec<u32> = Vec::new();
        if let Some(decision) = title.decision.as_ref().filter(|_| wanted(plan, title)) {
            items.extend(audio_items(&title.key, scanned, decision, &to_keep, to_keep.given() && other_languages)?);
            if !inputs.all {
                not_listed = to_keep.sound_listed_with_all(decision);
            }
            items.extend(subtitle_items(inputs, &title.key, scanned, decision, &to_keep)?);
            no_collision |= decision.path.as_ref().is_some_and(|path| {
                shared.iter().any(|(shared, _)| same_path(shared, &path.path))
            });
            // A filed job has no collision item (ruling T33-R1), whatever its record still carries.
            if let Some(path) = decision
                .path
                .as_ref()
                .filter(|_| !filed && !no_collision && reasons.contains(&ReviewReason::PathCollision))
            {
                if is_empty_spot(inputs, &path.path) {
                    nothing_at = Some(path.path.clone());
                } else {
                    items.push(collision_item(inputs, &title.key, scanned.number, &path.path, decision.copy));
                }
            }
        }
        for kind in [PointKind::Audio, PointKind::Subtitles, PointKind::Collision, PointKind::Rip] {
            let hidden = |item: &Item| {
                item.kind == ItemKind::Audio && item.stream.is_some_and(|stream| not_listed.contains(&stream))
            };
            let ids: Vec<String> = items
                .iter()
                .filter(|item| Some(item.kind) == item_kind(kind) && !hidden(item))
                .map(|item| item.id.clone())
                .collect();
            // A filed job's reasons were approved with it, so none of them raises a point; a shared path's
            // path_collision is the titles point's, and that of a path the title does not take is nobody's.
            let not_here = |reason: ReviewReason| no_collision && reason == ReviewReason::PathCollision;
            let raised: Vec<ReviewReason> = reasons
                .iter()
                .copied()
                .filter(|reason| !filed && raises(*reason, kind, !ids.is_empty()) && !not_here(*reason))
                .collect();
            let doubted = tracks_asked_about(&raised, title.decision.as_ref());
            for item in items.iter_mut().filter(|item| ids.contains(&item.id)) {
                item.in_doubt = item.stream.is_some_and(|stream| doubted.contains(&stream));
            }
            let shown_anyway = every && matches!(kind, PointKind::Audio | PointKind::Subtitles) && !ids.is_empty();
            if raised.is_empty() && !shown_anyway {
                continue;
            }
            let mut facts = Vec::new();
            let sentence = match (&nothing_at, kind) {
                (Some(path), PointKind::Collision) => {
                    facts = Fact::of(&raised, Some(&title.key));
                    facts.push(Fact::NothingThere { title: title.key.clone() });
                    let what_clears = if folder_open { FOLDER_CLEARS } else { NOTHING_AT_PATH };
                    format!("Nothing is at {} now. {what_clears}", shown_text(path))
                }
                _ => point_sentence_with(kind, &raised, &[], |reason| {
                    let decision = title.decision.as_ref();
                    let (said, its_facts) = said_of_a_title(reason, &title.key, decision, scanned, &to_keep);
                    facts.extend(its_facts);
                    said
                }),
            };
            points.push(Point {
                kind,
                sentence,
                reasons: raised,
                title_key: Some(title.key.clone()),
                answerable: !ids.is_empty(),
                items: ids,
                group: Vec::new(),
                facts,
            });
        }
        titles.push(DocTitle {
            key: title.key.clone(),
            scan_title: title.scan_title,
            seconds: scanned.seconds,
            chapters: (scanned.chapters > 0).then_some(scanned.chapters),
            bytes: scanned.size,
            segments: None,
            staged_path: staged.cloned(),
            missing_from_copy: false,
            not_extracted: (plan.mode == Mode::Copy && title.rip_index.is_none()) || title.left_out.is_some(),
            left_out: title.left_out.clone(),
            sound_not_listed: !not_listed.is_empty(),
            final_path: title
                .decision
                .as_ref()
                .and_then(|decision| decision.path.as_ref())
                .filter(|_| !not_taken)
                .map(|path| path.path.clone()),
            role,
            items,
            episode: line,
            tracks: title
                .decision
                .as_ref()
                .map(|decision| review_facts::tracks_of(scanned, decision, &to_keep))
                .unwrap_or_default(),
        });
    }
    // T43-R19: on a show's sheet the track points of titles with the same tracks and verdicts are one point each.
    if tv && !inputs.all {
        points = review_tv::group_tracks(points, &titles, inputs.disc);
    }
    let mut not_ripped = review_tv::not_ripped(inputs, plan, tv);
    // Z4-7: the show of the last disc filed is a default on a held sheet only; a filed job's own identity stands.
    let session_order = if filed { &[][..] } else { inputs.session_order };
    let mut identity_shown = doc_identity(plan, inputs.search, session_order);
    // PU-1: a sheet built for another film or show than the job's own measures the disc against that one, but not on a
    // filed job, whose length was approved, nor when a film-length title was not ripped or a title of the scan is long
    // enough for that film, since that title may be the whole film. The job's film_too_short is about its own film and
    // its episode_misnumbered and episode_length_off about its own show's names and lengths (PU-2), so none of them
    // raises anything there.
    let measured = other.filter(|_| !filed && not_ripped == 0);
    let runtime = review_cuts::film_runtime(inputs.tmdb, measured)
        .filter(|minutes| review_cuts::long_enough(inputs.disc, inputs.settings, *minutes).is_empty());
    identity_shown.short = review_cuts::short_for_film(&titles, &plan.versions_left_out, runtime);
    if other.is_some() {
        let its_own = [
            ReviewReason::FilmTooShort,
            ReviewReason::EpisodeMisnumbered,
            ReviewReason::EpisodeLengthOff,
            ReviewReason::PathCollision,
        ];
        job_reasons.retain(|reason| !its_own.contains(reason));
    }
    let job_reasons = sorted_unique(job_reasons);
    let raised = |kind: PointKind| -> Vec<ReviewReason> {
        job_reasons.iter().copied().filter(|reason| kind_of(*reason) == kind).collect()
    };
    let identity = raised(PointKind::Identity);
    if !identity.is_empty() || every || identity_shown.short.is_some() {
        let mut facts = Fact::of(&identity, None);
        let sentence = match tv {
            true => {
                let standing = inputs.with.identity.or(plan.identity.tmdb);
                review_tv::identity_sentence(&identity_shown, standing, &identity)
            }
            false => {
                let line = identity_shown.short.as_ref().map(review_cuts::short_film_line);
                facts.extend(identity_shown.short.map(|held| Fact::ShortMovie { held, long_enough: Vec::new() }));
                point_sentence(PointKind::Identity, &identity, line.as_slice())
            }
        };
        points.push(Point {
            kind: PointKind::Identity,
            sentence,
            reasons: identity,
            title_key: None,
            // A film or a show can be given on every plan (phase 4 design, part 8.2).
            answerable: true,
            items: vec![IDENTITY_ID.to_string()],
            group: Vec::new(),
            facts,
        });
    }
    let folder = library.and_then(|folder| doc_folder(inputs, plan, folder, folder_open));
    if folder_open || (every && folder.is_some()) {
        points.push(folder_point(folder.as_ref(), folder_open));
    }
    let mut titles_raised = raised(PointKind::Titles);
    if !shared.is_empty() {
        titles_raised.push(ReviewReason::PathCollision);
    }
    let titles_raised = sorted_unique(titles_raised);
    ask_about_titles(&mut titles, &titles_raised, inputs.settings);
    let waiting = !filed && titles.iter().flat_map(|title| &title.items).any(review_tv::waits_for_an_answer);
    // A held job with no library folder says why nothing was filed, even when no reason is raised (design part 8.6).
    let kind = if tv { Kind::Tv } else { Kind::Movie };
    let no_folder = review_tv::no_library_folder(kind, inputs.settings).filter(|_| !filed);
    let nowhere = no_folder.is_some();
    // Open only for that, the point takes no answer, with `all` too: setting the folder is not done on the sheet.
    let only_nowhere = nowhere && titles_raised.is_empty() && !waiting;
    if !titles_raised.is_empty() || every || waiting || nowhere {
        // A film's title items in plan order; a show's episode items in the order of their lines.
        let ids: Vec<String> = match tv {
            true => {
                let ordered = review_tv::item_order(&titles, show.as_ref(), inputs.disc);
                ordered.iter().map(|title| format!("{} episode", title.key)).collect()
            }
            false => plan
                .titles
                .iter()
                .filter(|planned| titles.iter().any(|shown| shown.key == planned.key))
                .map(|planned| format!("{} title", planned.key))
                .collect(),
        };
        // Sentence 2 of T42-R2 for each held title, in plan order, then each misnumbered title's line, then each line
        // of a title whose length is off, in plan order, then sentence 2 of T34-R9 for each shared path.
        let unlisted = plan.titles.iter().filter(|_| !filed).filter_map(|planned| {
            let title = record.titles.iter().find(|title| title.key == planned.key)?;
            let decision = title.decision.as_ref()?;
            let raised = decision.reviews.contains(&ReviewReason::EpisodeUnlisted);
            let held = decision.unlisted.as_ref().filter(|_| raised)?;
            // RF-E12: on a sheet for another film or show the line still stands, but it is about the job's own show.
            let fact = other.is_none().then(|| Fact::Unlisted { title: title.key.clone(), held: held.clone() });
            Some((unlisted_line(&title.key, held), fact))
        });
        let misnumbered = misnumbered.iter().map(|(title, held)| {
            // The numbers proposed on this sheet: a line left empty proposes none.
            let shown = titles.iter().find(|shown| shown.key == title.key);
            let line = shown.and_then(|shown| shown.episode.as_ref()).filter(|line| line.suggested);
            let proposed = line.map_or(&[][..], |line| &line.episodes);
            let taken = review_tv::taken_by_others(inputs, plan, held.season, proposed);
            let numbers = taken.0.clone();
            let fact = Fact::Misnumbered { title: title.key.clone(), held: (*held).clone(), taken: numbers };
            (misnumbered_line(&title.key, held, taken), Some(fact))
        });
        // The reason is not raised on a filed job's sheet or one built for another show, which say nothing of it.
        let length_said = titles_raised.contains(&ReviewReason::EpisodeLengthOff);
        let off_length = plan.titles.iter().filter(|_| length_said).filter_map(|planned| {
            let title = record.titles.iter().find(|title| title.key == planned.key)?;
            let held = title.decision.as_ref()?.off_length.as_ref()?;
            let fact = Fact::LengthOff { title: title.key.clone(), held: held.clone() };
            Some((off_length_line(&title.key, held), Some(fact)))
        });
        let one_file = shared.iter().map(|(_, keys)| (one_file(keys), Some(Fact::OneName { titles: keys.clone() })));
        let (mut more, exact): (Vec<String>, Vec<Option<Fact>>) =
            unlisted.chain(misnumbered).chain(off_length).chain(one_file).unzip();
        let mut exact: Vec<Fact> = exact.into_iter().flatten().collect();
        // The facts follow the sentences: the reasons, what is said of a short film, `exact`, and the rest.
        let its_own = |reason: &ReviewReason| other.is_none() || *reason != ReviewReason::EpisodeUnlisted;
        let mut facts = Fact::of(&titles_raised.iter().copied().filter(its_own).collect::<Vec<_>>(), None);
        let sentence = match tv {
            true => {
                // The reasons' sentences but tv_unmapped's, which the head line says, and a shared path's, which
                // sentence 2 of T34-R9 says.
                let said = titles_raised
                    .iter()
                    .filter(|reason| !matches!(reason, ReviewReason::TvUnmapped | ReviewReason::PathCollision))
                    .map(|reason| match reason {
                        ReviewReason::EpisodeUnlisted if waiting || folder_open => EPISODE_UNLISTED_WAITING.to_string(),
                        _ => capitalised(sentence(*reason)),
                    });
                let mut all: Vec<String> = said.chain(more).collect();
                facts.append(&mut exact);
                if let Some((sentence, fact)) = review_tv::episodes_not_ripped(plan, not_ripped) {
                    all.push(sentence);
                    facts.push(fact);
                }
                all.extend(no_folder.map(str::to_string));
                review_tv::episodes_sentence(&titles, &all)
            }
            false => {
                // The advice is to have the disc planned as a film, so it was planned as TV; `plan.kind` is the film's
                // once the plan was made again after such an answer.
                let left_behind = |count: u32| Fact::NotCopied { count, kind: Kind::Tv };
                if plan.kind == Kind::Tv && not_ripped > 0 && !filed {
                    more.push(review_tv::REMEMBER_THE_FILM.to_string());
                    exact.push(left_behind(not_ripped));
                }
                // Phase 4 design, part 9 (T44-R1, T44-R3): a held film's unsettled titles against TMDb's running time.
                let film = inputs.with.identity.or(plan.identity.tmdb);
                // Nothing is suggested on a point that takes no answer.
                let asked = !filed && !ids.is_empty() && !only_nowhere;
                let runtime = review_cuts::film_runtime(inputs.tmdb, film).filter(|_| asked);
                let is_settled = |title: &DocTitle| settled.iter().any(|extra| extra.key == title.key);
                let open = titles.iter_mut().filter(|title| !is_settled(title));
                more.extend(runtime.and_then(|minutes| review_cuts::propose(open, minutes, &settled)));
                // PU-1: how short the film is, from its decisions, which all hold the same lengths, in place of the
                // reason's own sentence. Every title filed as the film is under the mark, so a title of the scan that
                // is long enough is not filed as the film.
                let mut said = titles_raised.clone();
                let short = record.titles.iter().find_map(|title| title.decision.as_ref()?.short);
                if let Some(short) = short.filter(|_| said.contains(&ReviewReason::FilmTooShort)) {
                    said.retain(|reason| *reason != ReviewReason::FilmTooShort);
                    let long = review_cuts::long_enough(inputs.disc, inputs.settings, short.runtime_min);
                    let mut line = review_cuts::held_short_line(plan, inputs.disc, inputs.settings, short);
                    facts.push(Fact::ShortMovie {
                        held: review_cuts::held_short(plan, short, &long),
                        long_enough: long.iter().map(|number| key_or_number(record, *number)).collect(),
                    });
                    let mut decisions = record.titles.iter().filter_map(|title| title.decision.as_ref());
                    let every_path = decisions.all(|decision| decision.path.is_some());
                    let silent = |title: &DocTitle| is_wanted(title, &[]) && without_own_sound(title, &[]);
                    let refused = to_keep.given() && titles.iter().any(silent);
                    let collides = job_reasons.contains(&ReviewReason::PathCollision);
                    if every_path && !refused && !collides && !folder_open {
                        line = format!("{line} {FILES_AS_IT_STANDS}");
                        facts.push(Fact::FilesAsItStands);
                    }
                    let advised = more.iter().any(|said| said == review_tv::REMEMBER_THE_FILM);
                    if !advised && review_cuts::remembering_helps(plan, &titles, &long, short.runtime_min) {
                        more.insert(0, review_tv::REMEMBER_THE_FILM.to_string());
                        // The count offers the owner `r`, which does what the advice says.
                        not_ripped = u32::try_from(long.len()).unwrap_or(u32::MAX);
                        facts.push(left_behind(not_ripped));
                    }
                    more.insert(0, line);
                }
                facts.append(&mut exact);
                more.extend(no_folder.map(str::to_string));
                point_sentence(PointKind::Titles, &said, &more)
            }
        };
        facts.extend(no_folder.map(|_| Fact::NoLibraryFolder { kind }));
        facts.extend(review_tv::left_out(&titles));
        points.push(Point {
            kind: PointKind::Titles,
            sentence,
            reasons: titles_raised,
            title_key: None,
            answerable: !ids.is_empty() && !only_nowhere,
            items: ids,
            group: Vec::new(),
            facts,
        });
    }
    // Spec 8.8's order: the kinds follow the table's order of reasons; within a kind, the job's point, then by title.
    points.sort_by(|a, b| (a.kind, &a.title_key).cmp(&(b.kind, &b.title_key)));

    let made_for = made_for(inputs, plan, show.as_ref());
    Ok(ReviewDoc {
        format: DOC_FORMAT.to_string(),
        job: record.id.clone(),
        held,
        since_unix,
        identity: identity_shown,
        reasons: job_summary(record).review_reasons,
        notes: doc_notes(record, plan, &to_keep),
        points,
        titles,
        cannot_refile: (held == HeldAs::Filed).then(|| cannot_refile(inputs.rip)).flatten(),
        tv,
        show,
        not_ripped,
        with_choices: to_keep.given(),
        no_library_folder: nowhere,
        folder,
        extras_kept,
        extras,
        stamp: None,
        built_for: Some(made_for),
        disc_name: inputs.disc.volume_label.clone(),
        not_changeable: filed.then(|| review_facts::not_changeable(inputs.rip)).flatten(),
        aside_until_unix: None,
    })
}

/// The key of the scan title `number`, or `title<NN>` for one that the job did not copy: such a title has no key and is
/// on no sheet. A key of `plan::title_key` ends the same for a title without a source file.
fn key_or_number(record: &JobRecord, number: u32) -> String {
    let copied = record.titles.iter().find(|title| title.scan_title == number);
    copied.map_or_else(|| format!("title{number:02}"), |title| title.key.clone())
}

/// Whether the request names another season than the plan's for the title `key`, and the title takes the one named:
/// its number is only suggested (`review_tv::show_block`). A number that stands keeps its season, so its path is still
/// its own (RF-E11).
fn in_another_season(plan: &Plan, with: &ReviewWith, key: &str) -> bool {
    let planned = plan.titles.iter().find(|planned| planned.key == key);
    let own = planned.and_then(|planned| match &planned.role {
        PlannedRole::Episode(episode) if planned.suggested || episode.episodes.is_empty() => episode.season,
        _ => None,
    });
    with.season.zip(own).is_some_and(|(asked, own)| asked != own)
}

/// `ReviewDoc.built_for`. `show` is the sheet's show block, which says the season and the first episode it assumes,
/// those of the request among them; a movie's sheet has neither.
fn made_for(inputs: &DocInputs<'_>, plan: &Plan, show: Option<&DocShow>) -> BuiltFor {
    let identity = inputs.with.identity.or(plan.identity.tmdb);
    let work = identity.and_then(|identity| review_tv::work_of(inputs, plan, identity));
    BuiltFor {
        identity,
        year: work.as_ref().and_then(|work| work.year),
        title: work.map(|work| work.title),
        season: show.and_then(|show| show.season),
        // A sheet that asks for the first episode assumes none.
        first: show.filter(|show| !matches!(show.first, Some(FirstEpisode::Ask(_)))).map(|show| show.start),
        another: !review_tv::own_identity(plan, &inputs.with),
        all: inputs.all,
    }
}

/// The final path of the title `key` with the copy number `n`, by the namer that files it (RF-R12): what `decide` gives
/// for "keep_both" when `n` is the first number that is free. None without a path, and where the namer no longer gives
/// the path that the decision has (another record, folder or role than the decision was made with), so that no name is
/// said that the job would not take. Def: the review page's answers, task 5. Use: the engine's review worker.
pub fn path_as_copy(inputs: &DocInputs<'_>, key: &str, n: u32) -> Option<String> {
    let plan = inputs.record.plan.as_ref()?;
    let planned = plan.titles.iter().find(|planned| planned.key == key)?;
    let title = inputs.record.titles.iter().find(|title| title.key == key)?;
    let decision = title.decision.as_ref()?;
    let folder = library_folder(inputs, plan);
    let named = |copy| path_with_copy(decision, &planned.role, inputs.tmdb, folder, copy, inputs.settings);
    if decision.path.is_none() || named(decision.copy) != decision.path {
        return None;
    }
    named(Some(n)).map(|named| named.path)
}

/// What a look at the library gave for the film or show the sheet is built for; None when there was no look, or one for
/// another film or show (LF-R8).
pub(crate) fn library_folder<'a>(inputs: &DocInputs<'a>, plan: &Plan) -> Option<&'a WorkFolder> {
    let identity = inputs.with.identity.or(plan.identity.tmdb)?;
    inputs.folder.filter(|folder| folder.identity == identity)
}

/// Whether the decision of `title` has its path in the library folder that is gone, while the question about the job's
/// own folder is open (LF-R6, LF-R11). A job held at filing keeps the path it had there, and nothing is filed at it:
/// Decide names another once the folder is answered. A path in the namer's own folders is right already. Never on a
/// filed job's sheet, nor on one built for another film or show. Def: the library folders plan, Task 4.
pub(crate) fn in_a_folder_that_is_gone(inputs: &DocInputs<'_>, plan: &Plan, title: &TitleRecord) -> bool {
    if inputs.record.state == State::Filed || !review_tv::own_identity(plan, &inputs.with) {
        return false;
    }
    let asked = library_folder(inputs, plan).filter(|look| look.open);
    let Some((look, gone)) = asked.and_then(|look| Some((look, look.gone.as_deref()?))) else { return false };
    let path = title.decision.as_ref().and_then(|decision| decision.path.as_ref());
    let Some([folder, inside @ .., _]) = path.map(|path| path.components.as_slice()) else { return false };
    // In the Plex style a cut's folder is the film's with the cut's tag behind it.
    let is_in = |name: &str| {
        folder.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(" {edition-"))
    };
    let namers = review_tv::work_of(inputs, plan, look.identity).map(|work| work_folder(&work, inputs.settings));
    let right_already = namers.is_some_and(|name| is_in(&name)) && inside.iter().all(|name| is_season_folder(name));
    is_in(gone) && !right_already
}

/// Whether a title of the job is held for the folder (LF-R6).
fn asks_for_the_folder(record: &JobRecord) -> bool {
    record.titles.iter().any(|title| title_reasons(title).contains(&ReviewReason::FolderFound))
}

/// The document's folders from the look `folder`: a folder that is gone is not one to choose. None when there is
/// nothing to choose, which is so once the question is closed and has no list, and when the name of the namer's own
/// folder is not known.
fn doc_folder(inputs: &DocInputs<'_>, plan: &Plan, folder: &WorkFolder, open: bool) -> Option<DocFolder> {
    let there = |found: &&FoundFolder| Some(&found.name) != folder.gone.as_ref();
    let found: Vec<FoundFolder> = folder.found.iter().filter(there).cloned().collect();
    if found.is_empty() && !open {
        return None;
    }
    let work = review_tv::work_of(inputs, plan, folder.identity)?;
    let another = !review_tv::own_identity(plan, &inputs.with);
    let new = work_folder(&work, inputs.settings);
    let gone = folder.gone.clone().filter(|_| open);
    Some(DocFolder { found, gone, using: folder.using.clone(), new, another })
}

/// The job's folder point (LF-R6), with sentence 1 of the library folders plan while the question is open: the folder
/// that is gone and that an approval looks for it again, then how many look like the film or show. `folder` is what the
/// sheet can offer; without it, as when a job's folder.json cannot be read, the point takes no answer and says that an
/// approval makes the look again.
fn folder_point(folder: Option<&DocFolder>, open: bool) -> Point {
    let reasons = if open { vec![ReviewReason::FolderFound] } else { Vec::new() };
    let mut said: Vec<String> = Vec::new();
    let mut facts = Fact::of(&reasons, None);
    match folder.filter(|_| open) {
        Some(folder) => {
            if let Some(gone) = &folder.gone {
                said.push(format!("The folder {}{FOLDER_GONE}", shown_text(gone)));
                said.push(FOLDER_BACK.to_string());
                facts.push(Fact::FolderGone { name: gone.clone() });
            }
            match folder.found.len() {
                0 if folder.gone.is_some() => {}
                0 | 1 => {
                    said.push(FOLDER_FOUND.to_string());
                    facts.push(Fact::FoldersFound { count: 1 });
                }
                several => {
                    said.push(format!("Your library already has {several} folders that look like this one."));
                    facts.push(Fact::FoldersFound { count: u32::try_from(several).unwrap_or(u32::MAX) });
                }
            }
        }
        None if open => {
            said.push(FOLDER_NOT_LISTED.to_string());
            facts.push(Fact::FoldersNotListed);
        }
        None => {}
    }
    Point {
        kind: PointKind::Folder,
        sentence: point_sentence(PointKind::Folder, &[], &said),
        reasons,
        title_key: None,
        answerable: folder.is_some(),
        items: folder.iter().map(|_| FOLDER_ID.to_string()).collect(),
        group: Vec::new(),
        facts,
    }
}

/// The notes of a job's document: the record's, then, for a job with answers on what to keep, the plan's on its titles.
fn doc_notes(record: &JobRecord, plan: &Plan, to_keep: &WhatToKeep) -> Vec<Noted> {
    let of_the_plan = if to_keep.given() { notes_on_titles(plan) } else { Vec::new() };
    record.notes.iter().cloned().chain(of_the_plan).collect()
}

/// What a show's episode item offers (T43-R7): `episode` is given with its numbers.
const EPISODE_ANSWERS: [&str; 2] = ["episode", "not_wanted"];
/// The same while extras are kept (KP6-R12).
const EPISODE_ANSWERS_WITH_EXTRAS: [&str; 3] = ["episode", review_tv::EXTRA, "not_wanted"];

/// A show's title's episode item (T43-R7): `<key> episode`, its facts, its staged file to watch, and what its line
/// stands as (`review_tv::line_word`), with the `answers` it offers (`WhatToKeep::title_answers`).
/// A title whose role stands as not wanted stands as `not_wanted`, the answer's own word, so nothing waits for it, and
/// one that stands as an extra as `extra`.
fn episode_item(
    key: &str,
    scanned: &Title,
    staged: Option<&String>,
    line: &EpisodeLine,
    show: &DocShow,
    role: &str,
    answers: Vec<String>,
) -> Item {
    let stands = match role {
        review_tv::NOT_WANTED if line.episodes.is_empty() => role.to_string(),
        // A film's extra that is suggested an episode does not stand.
        review_tv::EXTRA if line.extra && !line.suggested => role.to_string(),
        _ => review_tv::line_word(line, show.season),
    };
    Item {
        id: format!("{key} episode"),
        kind: ItemKind::Episode,
        title: scanned.number,
        stream: None,
        path: staged.cloned(),
        describe: title_facts(scanned),
        stands,
        order_if_kept: None,
        answers,
        evidence: Vec::new(),
        proposed: None,
        tmdb_diff: None,
        in_doubt: false,
        commentary_stays: false,
        special: false,
        out_by_rules: false,
        second_path: None,
        file: None,
    }
}

/// The identity as the sheet shows it, with the list of `search` (T34-R12) led by the show of the last disc filed
/// (Z4-7).
fn doc_identity(plan: &Plan, search: Option<&TmdbSearch>, session_order: &[i64]) -> DocIdentity {
    let (candidates, default) = candidates(plan, search, session_order);
    DocIdentity {
        step: plan.identity.step.as_str().to_string(),
        confidence: plan.identity.confidence,
        title: plan.identity.title.clone(),
        year: plan.identity.year,
        tmdb: plan.identity.tmdb,
        candidates,
        searched: search.is_some(),
        default,
        label_unanswered: None,
        short: None,
    }
}

/// The document of a job held after its copy (T36-R19): every title of the record (the titles the plan offers,
/// T36-R8) with its scan's length, chapters, size and segment map, `inputs.staged`'s file of the copy to play, and an
/// item that stands as nothing, since the plan's roles are not answers (T36-R28, T44-R17). A title whose record has no
/// `copy_index` is `missing_from_copy`, and its item carries sentence 17 as a note. The sheet's kind is
/// `review_tv::sheet_kind`'s (T44-R16): a film's sheet gives each title a title item; a show's gives each an episode
/// item and its line, with `review_tv::show_block_after_copy`'s block. The points: the identity point when the plan
/// has an identity reason (or with `all`), answerable on either sheet (phase 4 design, part 8.2), and always the
/// titles point, whose reasons are the job's titles reasons and copy_hash_errors when a title carries it (T36-R13),
/// and whose sentence ends with sentence 16 (on a show's sheet, its show form after sentence 5, `COPIED_WHOLE_SHOW`),
/// on a film's sheet with what becomes of a title left open while extras are kept (`LEFT_OPEN_IS_AN_EXTRA`).
/// No track, collision or rip point: nothing is extracted yet. The titles are asked about as at the gate
/// (`ask_about_titles`). A film's extras that the copy holds are counted as at the gate, those it lacks are not. A
/// film's title says how far it is from TMDb's running time, for the program that asks (`Item.tmdb_diff`, RF-E28).
/// Changed: phase 4 pull request 4, Task 7; what-to-keep plan 6, T7; the review page's answers, task 7.
fn after_copy(inputs: &DocInputs<'_>, plan: &Plan, to_keep: &WhatToKeep) -> Result<ReviewDoc, Refusal> {
    let record = inputs.record;
    let tv = review_tv::sheet_kind(plan, &inputs.with) == Kind::Tv;
    let (show, mut lines) = match tv {
        true => {
            let (show, lines) = review_tv::show_block_after_copy(inputs, plan);
            (Some(show), lines)
        }
        false => (None, BTreeMap::new()),
    };
    let mut ordered: Vec<&TitleRecord> = record.titles.iter().collect();
    ordered.sort_by(|a, b| a.key.cmp(&b.key));
    let mut job_reasons = plan.reviews.clone();
    let mut titles = Vec::new();
    let extras_kept = to_keep.keeps(Key::Extras);
    let mut extras = Vec::new();
    let film = inputs.with.identity.or(plan.identity.tmdb).filter(|_| !tv);
    let runtime = review_cuts::film_runtime(inputs.tmdb, film);
    for title in ordered {
        let missing = title.copy_index.is_none();
        let is_extra = plan.is_extra(&title.key);
        if extras_kept && is_extra && !lists_extra(plan, title, tv, &[]) {
            extras.extend((!missing).then(|| counted_extra(title)));
            continue;
        }
        if !is_extra {
            job_reasons.extend(title_reasons(title));
        }
        let scanned = inputs.disc.title(title.scan_title)?;
        let staged = inputs.staged.get(&title.key);
        let line = lines.remove(&title.key);
        let mut item = match (&show, &line) {
            (Some(show), Some(line)) => {
                let answers = to_keep.title_answers(title, ItemKind::Episode);
                episode_item(&title.key, scanned, staged, line, show, "", answers)
            }
            _ => title_item(&title.key, scanned, staged, "", to_keep.title_answers(title, ItemKind::Title)),
        };
        item.tmdb_diff = scanned.seconds.zip(runtime).map(|(seconds, minutes)| review_cuts::diff_of(seconds, minutes));
        if missing {
            item.evidence.push(evidence("note", NOT_IN_COPY));
        }
        titles.push(DocTitle {
            key: title.key.clone(),
            scan_title: title.scan_title,
            seconds: scanned.seconds,
            chapters: (scanned.chapters > 0).then_some(scanned.chapters),
            bytes: scanned.size,
            segments: Some(scanned.segment_map.clone()).filter(|map| !map.is_empty()),
            staged_path: staged.cloned(),
            missing_from_copy: missing,
            not_extracted: false,
            left_out: title.left_out.clone(),
            sound_not_listed: false,
            final_path: None,
            role: String::new(),
            items: vec![item],
            episode: line,
            tracks: Vec::new(),
        });
    }
    let job_reasons = sorted_unique(job_reasons);
    let identity_shown = doc_identity(plan, inputs.search, inputs.session_order);
    let mut points = Vec::new();
    let identity: Vec<ReviewReason> =
        job_reasons.iter().copied().filter(|reason| kind_of(*reason) == PointKind::Identity).collect();
    if !identity.is_empty() || inputs.all {
        let sentence = match tv {
            true => {
                let standing = inputs.with.identity.or(plan.identity.tmdb);
                review_tv::identity_sentence(&identity_shown, standing, &identity)
            }
            false => point_sentence(PointKind::Identity, &identity, &[]),
        };
        points.push(Point {
            kind: PointKind::Identity,
            sentence,
            facts: Fact::of(&identity, None),
            reasons: identity,
            title_key: None,
            answerable: true,
            items: vec![IDENTITY_ID.to_string()],
            group: Vec::new(),
        });
    }
    let titles_raised: Vec<ReviewReason> = job_reasons
        .iter()
        .copied()
        .filter(|reason| kind_of(*reason) == PointKind::Titles || *reason == ReviewReason::CopyHashErrors)
        .collect();
    ask_about_titles(&mut titles, &titles_raised, inputs.settings);
    let mut facts = Fact::of(&titles_raised, None);
    facts.push(Fact::CopiedWhole);
    let (ids, sentence): (Vec<String>, String) = match tv {
        // A show's episode items in the order of their lines; the reasons' sentences but tv_unmapped's, which the
        // head line says, after sentence 5.
        true => {
            let ordered = review_tv::item_order(&titles, show.as_ref(), inputs.disc);
            let ids = ordered.iter().map(|title| format!("{} episode", title.key)).collect();
            let said = titles_raised
                .iter()
                .filter(|reason| **reason != ReviewReason::TvUnmapped)
                .map(|reason| capitalised(sentence(*reason)));
            let more: Vec<String> = said.chain([review_tv::COPIED_WHOLE_SHOW.to_string()]).collect();
            (ids, review_tv::episodes_sentence(&titles, &more))
        }
        false => {
            let ids = plan
                .titles
                .iter()
                .filter(|planned| titles.iter().any(|shown| shown.key == planned.key))
                .map(|planned| format!("{} title", planned.key))
                .collect();
            let mut more = vec![COPIED_WHOLE.to_string()];
            more.extend(extras_kept.then(|| LEFT_OPEN_IS_AN_EXTRA.to_string()));
            facts.extend(extras_kept.then_some(Fact::LeftOpenIsExtra));
            (ids, point_sentence(PointKind::Titles, &titles_raised, &more))
        }
    };
    facts.extend(review_tv::left_out(&titles));
    points.push(Point {
        kind: PointKind::Titles,
        sentence,
        reasons: titles_raised,
        title_key: None,
        answerable: !ids.is_empty(),
        items: ids,
        group: Vec::new(),
        facts,
    });
    let made_for = made_for(inputs, plan, show.as_ref());
    Ok(ReviewDoc {
        format: DOC_FORMAT.to_string(),
        job: record.id.clone(),
        held: HeldAs::AfterCopy,
        since_unix: record.updated_unix,
        identity: identity_shown,
        reasons: job_summary(record).review_reasons,
        notes: doc_notes(record, plan, to_keep),
        points,
        titles,
        cannot_refile: None,
        tv,
        show,
        not_ripped: 0,
        with_choices: to_keep.given(),
        no_library_folder: false,
        folder: None,
        extras_kept,
        extras,
        stamp: None,
        built_for: Some(made_for),
        disc_name: inputs.disc.volume_label.clone(),
        not_changeable: None,
        aside_until_unix: None,
    })
}

/// The sentence of a filed job that cannot be filed again, for what the engine found of its rip.
fn cannot_refile(rip: RipCheck<'_>) -> Option<String> {
    match rip {
        RipCheck::Kept => None,
        RipCheck::Gone { kept_until_unix: Some(until) } => Some(format!(
            "This job's rip was kept until {} and is deleted, so the job cannot be filed again. To change it, rip the \
             disc again (rip-again).",
            day_month(until)
        )),
        RipCheck::Gone { kept_until_unix: None } => Some(
            "This job's rip is no longer on the staging share, so the job cannot be filed again. To change it, rip the \
             disc again (rip-again)."
                .to_string(),
        ),
        RipCheck::Unanswered(why) => {
            Some(format!("The staging share does not answer ({why}), so the job cannot be filed again now."))
        }
        RipCheck::DeletedEarly { on_unix } => Some(format!(
            "This job's rip was deleted on {} to make room for another disc, so the job cannot be filed again. To \
             change it, rip the disc again (rip-again).",
            day_month(on_unix)
        )),
    }
}

fn items_of(doc: &ReviewDoc) -> impl Iterator<Item = &Item> {
    doc.titles.iter().flat_map(|title| &title.items)
}

/// The name a title item's `cut <name>` word gives: what follows `cut `, or nothing for the bare word `cut`; None for
/// any other word.
pub(crate) fn cut_word(word: &str) -> Option<&str> {
    if word == "cut" {
        Some("")
    } else {
        word.strip_prefix("cut ")
    }
}

/// The item `id` of `doc` offering `word`, or the refusal. A title item that offers `cut` offers `cut <name>` with it.
pub(crate) fn offered<'a>(doc: &'a ReviewDoc, id: &str, word: &str) -> Result<&'a Item, Refusal> {
    let item = items_of(doc).find(|item| item.id == id).ok_or_else(|| no_item(doc, id))?;
    let given = if item.kind == ItemKind::Title && cut_word(word).is_some() { "cut" } else { word };
    if item.answers.iter().any(|answer| answer == given) {
        Ok(item)
    } else {
        let message = format!("\"{word}\" is not an answer for {id} ({})", item.answers.join(", "));
        Err(Refusal::new(RefusalCode::NotAChoice, message).about(id))
    }
}

/// A track item's stream, or why the item names none.
fn stream_of(item: &Item) -> Result<u32, Refusal> {
    item.stream.ok_or_else(|| Refusal::from(format!("item {} names no stream", item.id)))
}

/// The refusal of a cut with no usable name (sentence 16, first half), naming the scan title `title`, whose item is
/// `id`.
pub(crate) fn cut_needs_name(title: u32, id: &str) -> Refusal {
    let message = format!("title {title}'s cut needs a name of 1 to {EDITION_MAX_CHARS} characters");
    Refusal::new(RefusalCode::VersionNeedsName, message).about(id)
}

/// The refusal of answers that name a title the job did not rip (sentence 13 of T34-R8). It has no place, since the
/// sheet does not show the title. Def: phase 3 pull request 4, Task 6 (inline). Use: `check_titles`,
/// `review_tv::check_episodes`.
pub(crate) fn did_not_rip(title: u32) -> Refusal {
    let message = format!(
        "the answers name title {title}, which this job did not rip: to file it, rip the disc again (rip-again)"
    );
    Refusal::new(RefusalCode::NotCopied, message)
}

/// The refusal of answers that leave the title `number` (key `key`) of a film's sheet with no role (sentence 14 of
/// T34-R8).
fn unsaid(number: u32, key: &str) -> Refusal {
    let message = format!(
        "the answers do not say what title {number} ({key}) is: once one title has a role, every title needs one"
    );
    Refusal::new(RefusalCode::NeedsAnAnswer, message).about(key)
}

/// The identity a word for the ID `IDENTITY_ID` gives (T34-R11, question 1; T43-R7): `movie <id>`, `tv <id>`, or a
/// number of the sheet's list counted from 1, a film or a show. Whether its kind is the sheet's is `check`'s. Err is
/// the refusal.
pub(crate) fn identity_of(doc: &ReviewDoc, word: &str) -> Result<TmdbIdentity, Refusal> {
    let refused = |message: String| Refusal::new(RefusalCode::NotAnIdentity, message).about(IDENTITY_ID);
    let not_an_answer = || {
        refused(format!(
            "\"{word}\" is not an answer for {IDENTITY_ID} (a number of the list, or \"movie\" or \"tv\" and a TMDb ID)"
        ))
    };
    let given = |kind: TmdbKind, id: &str| match id.parse::<i64>() {
        Ok(id) if id > 0 => Ok(TmdbIdentity { kind, id }),
        _ => Err(not_an_answer()),
    };
    match word.split_whitespace().collect::<Vec<&str>>().as_slice() {
        ["movie", id] => given(TmdbKind::Movie, id),
        ["tv", id] => given(TmdbKind::Tv, id),
        [number] if number.bytes().all(|byte| byte.is_ascii_digit()) => {
            let listed = &doc.identity.candidates;
            let chosen = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|at| listed.get(at));
            match chosen {
                Some(candidate) => Ok(TmdbIdentity { kind: candidate.kind, id: candidate.id }),
                None if listed.is_empty() => {
                    Err(refused(format!("{number} is not a number of the list (it is empty)")))
                }
                None => Err(refused(format!("{number} is not a number of the list (it has {})", listed.len()))),
            }
        }
        _ => Err(not_an_answer()),
    }
}

/// The role a title item stands as, for a title the owner did not name: its `stands` word turned back into a role. A
/// title of a film's sheet that stands as an episode has no film role to keep, so it must be named.
pub(crate) fn standing_role(item: &Item) -> Result<TitleRole, Refusal> {
    match item.stands.as_str() {
        "feature" => Ok(TitleRole::Feature),
        "not_wanted" => Ok(TitleRole::Ignored),
        review_tv::EXTRA => Ok(TitleRole::Extra),
        "episode" => Err(unsaid(item.title, title_key_of(item))),
        other => Ok(match other.strip_prefix("cut ") {
            Some(name) => TitleRole::Cut { edition: name.to_string() },
            None => TitleRole::Feature,
        }),
    }
}

/// The answers that `words` give: one (item id, answer word) pair per item changed (phase 3 design, part 6.4; ruling
/// T32-R3). `default` and `keep` keep an audio track at its `order_if_kept`, `commentary` marks it as commentary with a
/// label; a subtitle role keeps the track in that role with a label, a subtitle `commentary` marks it as commentary
/// with a label, `drop` drops it with none; `keep_both` and `replace` answer the collision of the item's path. A title
/// item takes `feature`, `not_wanted` (the role `ignored`), while extras are kept `extra`, or `cut <name>` (the name
/// sanitised by `naming::cut_name`; a name that has none is refused with `title <n>'s cut needs a name of 1 to 32
/// characters`), and one that was not copied from the disc only `extra` and `not_wanted`; once one title is given a
/// word that differs from its role, every other title of the sheet is added with its role as it stands (T34-R8), but
/// not at a hold after the copy, where nothing stands (`naming_every_title` names them there). The ID
/// `IDENTITY_ID` takes `movie <id>`, `tv <id>` or a number of `DocIdentity.candidates` counted from 1 (T34-R11,
/// T43-R7). On a show's sheet `SEASON_ID` takes `review_tv::season_answer`'s season into `Overrides.season`, and a
/// title's episode item `review_tv::episode_answer`'s role, read with the answered season, else the sheet's; the
/// other titles are named by `naming_every_title`. A word equal to the item's `stands` changes nothing: a
/// track is held by it as it stands (`Overrides.stays`, RP-E82; left out for a filed job without another answer), and
/// for any other item it gives nothing. Nor does an episode answer whose role is the one its line stands as, but
/// beside a season answer of another season, where it is kept so that `review_tv::check_episodes` does not take the
/// title as left out (T43-E62); a later pair for the same item replaces an earlier one. On a sheet with folders
/// `FOLDER_ID` takes a number of `DocFolder.found`, counted from 1, or `new` into `Overrides.folder`
/// (`folder_answer`).
/// Err `no item "<id>" on this sheet` (for an extra that the sheet only counts `title <n> is an extra and takes no
/// answer here`), `"<word>" is not an answer for <id> (<the item's words>)`, or the episode or season answer's refusal.
/// An answer to an item of a grouped track point's first title is first repeated for the group's other titles
/// (`review_tv::expand_groups`, T43-R19), and everything above runs over the repeated answers. `Answers.named` holds
/// every ID of the repeated answers with its word, also one equal to the item's `stands`: the user gave each of these
/// words. For words of which Enter gave some there is `answers_given`.
/// Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14, phase 3 pull request 4 Tasks 7, 12, 13. Changed: phase 4 pull
/// request 3, Tasks 5 and 6, and its final review's correction round.
pub fn answers_of(doc: &ReviewDoc, words: &[(String, String)]) -> Result<Answers, Refusal> {
    answers_given(doc, words, &BTreeSet::new())
}

/// `answers_of` for `words` of which Enter gave the ones for the IDs in `by_enter`: they are answers as the others are,
/// but the user named nothing by them (KP3-E1). `Answers.named` leaves out these IDs and the ones that a group's answer
/// from Enter is repeated for, and no track is held by them (`Overrides.stays`). The other overrides, the labels and
/// the refusals are the same. Use: `answers_of`, `review_flow`.
pub(crate) fn answers_given(
    doc: &ReviewDoc,
    words: &[(String, String)],
    by_enter: &BTreeSet<String>,
) -> Result<Answers, Refusal> {
    let typed: Vec<(String, String)> = words.iter().filter(|(id, _)| !by_enter.contains(id)).cloned().collect();
    let of_the_user: BTreeMap<String, String> =
        review_tv::expand_groups(doc, &typed).into_iter().filter(|(id, _)| !by_enter.contains(id)).collect();
    let expanded = review_tv::expand_groups(doc, words);
    let words = expanded.as_slice();
    let mut chosen: BTreeMap<&str, &str> = BTreeMap::new();
    let mut identity: Option<TmdbIdentity> = None;
    let mut season: Option<u32> = None;
    let mut library_folder: Option<FolderAnswer> = None;
    for (id, word) in words {
        if id == IDENTITY_ID {
            identity = Some(identity_of(doc, word)?);
            continue;
        }
        if id == SEASON_ID && doc.show.is_some() {
            season = Some(review_tv::season_answer(word)?);
            continue;
        }
        if let Some(folder) = doc.folder.as_ref().filter(|_| id == FOLDER_ID) {
            library_folder = folder_answer(doc, folder, word)?;
            continue;
        }
        let found =
            doc.titles.iter().find_map(|title| Some((title, title.items.iter().find(|item| item.id == *id)?)));
        let (title, item) = found.ok_or_else(|| no_item(doc, id))?;
        if let Some(refused) = not_copied_for(title, word) {
            return Err(refused);
        }
        if item.kind != ItemKind::Episode {
            offered(doc, id, word)?;
        }
        chosen.insert(id, word);
    }
    // An episode answer with no season of its own is of the answered season, else of the sheet's.
    let read_in = season.or(doc.show.as_ref().and_then(|show| show.season));
    let mut overrides = Overrides { identity, season, folder: library_folder, ..Overrides::default() };
    let mut stays = Stays::default();
    let mut labels = Vec::new();
    let mut named: BTreeSet<u32> = BTreeSet::new();
    for (title, item) in doc.titles.iter().flat_map(|title| title.items.iter().map(move |item| (title, item))) {
        let Some(&word) = chosen.get(item.id.as_str()) else { continue };
        // Enter's word is what stands and nothing more (KP3-E1); a typed one can say more by it (`stands_as`).
        let stands = if of_the_user.contains_key(&item.id) { stands_as(item, word) } else { word == item.stands };
        if item.kind != ItemKind::Episode && stands {
            // The user's own word for a track holds it as it stands. It corrects no verdict, so it is no label.
            match item.kind {
                _ if !of_the_user.contains_key(&item.id) => {}
                ItemKind::Audio => stays.audio.push(sound_answer(item, word)?),
                ItemKind::Subtitle => stays.subtitles.push(subtitle_answer(item, word)?),
                _ => {}
            }
            continue;
        }
        let label = |kind| ReviewLabel { title: item.title, stream: item.stream.unwrap_or_default(), kind, label: word.to_string() };
        match item.kind {
            ItemKind::Audio => {
                let answer = sound_answer(item, word)?;
                if answer.action == AudioOverride::Commentary {
                    labels.push(label(LabelKind::Audio));
                }
                overrides.audio.push(answer);
            }
            ItemKind::Subtitle => {
                let answer = subtitle_answer(item, word)?;
                if answer.action != SubtitleOverride::Drop {
                    labels.push(label(LabelKind::Subtitle));
                }
                overrides.subtitles.push(answer);
            }
            ItemKind::Title => {
                let role = match word {
                    "feature" => TitleRole::Feature,
                    "not_wanted" => TitleRole::Ignored,
                    review_tv::EXTRA => TitleRole::Extra,
                    _ => {
                        let typed = cut_word(word).unwrap_or_default();
                        TitleRole::Cut { edition: cut_name(typed).map_err(|_| cut_needs_name(item.title, &item.id))? }
                    }
                };
                named.insert(item.title);
                overrides.titles.push(TitleOverrideEntry { title: item.title, role });
            }
            ItemKind::Episode => {
                let role = review_tv::episode_answer(&item.id, word, read_in, doc.extras_kept)?;
                // Beside a season answer, a line kept in another season is sent, so it is not left out (T43-E62).
                let elsewhere = matches!(&role, TitleRole::Episodes { season: own, .. }
                    if season.is_some_and(|answered| answered != *own));
                if elsewhere || review_tv::standing_episodes(title, item).as_ref() != Some(&role) {
                    overrides.titles.push(TitleOverrideEntry { title: item.title, role });
                }
            }
            ItemKind::Collision => {
                let action = word.parse::<Collision>()?;
                let path = item.path.clone().ok_or_else(|| format!("item {} names no path", item.id))?;
                let file = item.file.filter(|_| action == Collision::Replace);
                overrides.collision.push(CollisionAnswer { path, action, file });
            }
        }
    }
    // Once one title has a role every title needs one: the others keep how they stand. Nothing stands at a hold after
    // the copy, where `naming_every_title` names the others not wanted (T36-R9).
    if !named.is_empty() && doc.held != HeldAs::AfterCopy {
        for item in items_of(doc).filter(|item| item.kind == ItemKind::Title && !named.contains(&item.title)) {
            overrides.titles.push(TitleOverrideEntry { title: item.title, role: standing_role(item)? });
        }
    }
    if doc.held != HeldAs::Filed || !overrides.ask_nothing_new() {
        overrides.stays = stays;
    }
    overrides.titles.sort_by_key(|entry| entry.title);
    for sound in [&mut overrides.audio, &mut overrides.stays.audio] {
        sound.sort_by_key(|entry| (entry.title, entry.stream));
    }
    for subtitles in [&mut overrides.subtitles, &mut overrides.stays.subtitles] {
        subtitles.sort_by_key(|entry| (entry.title, entry.stream));
    }
    overrides.collision.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Answers { overrides, labels, named: of_the_user })
}

/// What `word` answers for a sound track. A "keep" and a "default" keep it at its `order_if_kept`.
fn sound_answer(item: &Item, word: &str) -> Result<AudioTrackOverride, Refusal> {
    let order = item.order_if_kept.ok_or_else(|| format!("item {} has no place among the kept tracks", item.id))?;
    let action = match word {
        "default" => AudioOverride::Keep { order: Some(order), default: true },
        "keep" => AudioOverride::Keep { order: Some(order), default: false },
        "commentary" => AudioOverride::Commentary,
        _ => AudioOverride::Drop,
    };
    Ok(AudioTrackOverride { title: item.title, stream: stream_of(item)?, action })
}

/// The same for a subtitle track.
fn subtitle_answer(item: &Item, word: &str) -> Result<SubtitleTrackOverride, Refusal> {
    let action = match SubtitleRole::ALL.into_iter().find(|role| role.as_str() == word) {
        Some(role) => SubtitleOverride::Keep { role },
        None if word == "commentary" => SubtitleOverride::Commentary,
        None => SubtitleOverride::Drop,
    };
    Ok(SubtitleTrackOverride { title: item.title, stream: stream_of(item)?, action })
}

/// What `word` answers for the folder: `new`, or the place of a folder in the list, from 1. None when it is what stands
/// already on a filed job, whose question is closed: the folder that is used, or the namer's own. On a held job that is
/// an answer too: it may have been approved with another folder and still wait to be filed. So it is on a sheet built
/// for another film or show, as which the job is not filed.
pub(crate) fn folder_answer(doc: &ReviewDoc, folder: &DocFolder, word: &str) -> Result<Option<FolderAnswer>, Refusal> {
    let answer = if word == FOLDER_NEW {
        FolderAnswer::New
    } else if is_number(word) {
        let place = word.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
        let found = place.and_then(|place| folder.found.get(place));
        FolderAnswer::Use(found.ok_or_else(|| no_such_folder(word, folder.found.len()))?.name.clone())
    } else {
        return Err(no_folder_answer(word));
    };
    let stands = match &answer {
        FolderAnswer::Use(name) => folder.using.as_ref() == Some(name),
        FolderAnswer::New => folder.using.is_none(),
    };
    let nothing_new = stands && !folder.another && doc.held == HeldAs::Filed && !folder_is_open(doc);
    Ok(Some(answer).filter(|_| !nothing_new))
}

/// Err unless `word` can be an answer for the folder: a number from 1, or `new`. For a reader without the list the word
/// was picked from, as the engine's when it has built no sheet for the film or show that a request names: whether the
/// list has that number cannot be told there. Def: the library folders plan, Task 4. Use: the engine's owner.
pub fn check_folder_word(word: &str) -> Result<(), Refusal> {
    let from_one = is_number(word) && word.bytes().any(|digit| digit != b'0');
    if word == FOLDER_NEW || from_one { Ok(()) } else { Err(no_folder_answer(word)) }
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit())
}

/// The refusals of a word for the folder (sentence 5 of the library folders plan).
fn no_folder_answer(word: &str) -> Refusal {
    let message = format!("\"{word}\" is not an answer for {FOLDER_ID} (a number from the list, or {FOLDER_NEW})");
    Refusal::new(RefusalCode::FolderNotInList, message).about(FOLDER_ID)
}

/// `listed` is how many folders the sheet lists.
fn no_such_folder(number: &str, listed: usize) -> Refusal {
    let answers = match listed {
        0 => FOLDER_NEW.to_string(),
        1 => format!("1 or {FOLDER_NEW}"),
        last => format!("a number from 1 to {last}, or {FOLDER_NEW}"),
    };
    let message = format!("there is no folder {number} on this sheet: answer with {answers}");
    Refusal::new(RefusalCode::FolderNotInList, message).about(FOLDER_ID)
}

/// Whether `doc` is the sheet of another film or show than the job's own, with folders of that one, and the job can
/// still be filed as it.
fn files_as_another(doc: &ReviewDoc) -> bool {
    doc.cannot_refile.is_none() && doc.folder.as_ref().is_some_and(|folder| folder.another)
}

/// Whether the folder is still to be answered on `doc`.
fn folder_is_open(doc: &ReviewDoc) -> bool {
    doc.points.iter().any(|point| point.kind == PointKind::Folder && !point.reasons.is_empty())
}

/// The id a track override names: its title's key when the sheet shows the title, else the scan number.
fn track_id(doc: &ReviewDoc, title: u32, word: &str, stream: u32) -> String {
    match doc.titles.iter().find(|shown| shown.scan_title == title) {
        Some(shown) => format!("{} {word} {stream}", shown.key),
        None => format!("title {title} {word} {stream}"),
    }
}

/// Ok unless `entries` call a title an extra whose item does not offer the word, as on the sheet of a job that keeps
/// none; a title that stands as one may be named so. The refusal is that of the word (`offered`).
fn extras_are_kept(doc: &ReviewDoc, entries: &[TitleOverrideEntry]) -> Result<(), Refusal> {
    for entry in entries.iter().filter(|entry| entry.role == TitleRole::Extra) {
        let its_own = |item: &&Item| {
            item.title == entry.title && matches!(item.kind, ItemKind::Title | ItemKind::Episode)
        };
        if let Some(item) = items_of(doc).find(its_own).filter(|item| item.stands != review_tv::EXTRA) {
            offered(doc, &item.id, review_tv::EXTRA)?;
        }
    }
    Ok(())
}

/// One title's role for the refusal of two titles that would be one file.
enum Filed {
    Film,
    /// A cut's sanitised name in lower case.
    Cut(String),
    NotWanted,
}

/// Ok when the title answers `entries` are ones the engine can take (T34-R8, T34-R10): refused in this order, each with
/// its sentence, an `episodes` role (phase 4's sentence 22 beside a film role, else its 23's other form), a title the
/// sheet lacks (13), a title named twice, a title of the sheet with no role once one has (14), no title left to file
/// (15), a cut without a usable name (16), and two titles that would be one file (16): two given `feature`, two cuts of
/// one sanitised name without regard to case, or a cut named as the theatrical cut beside a title given `feature`. At a
/// hold after the copy a title needs no role (T36-R9); in place of 14 and 15 come a role for a title the copy does not
/// hold (pull request 6's sentence 13) and answers that want no title (its sentence 12), and a title the sheet lacks is
/// one it does not offer. On a copy job's sheet after the extraction a role other than not wanted for a title never
/// extracted is refused, with sentence 14 when filed and sentence 23 at a hold (T36-R21, T36-E21), after the title is
/// known to the sheet and named once; so is one but `extra` for an extra that was left out (`has_no_file`). An extra
/// that the sheet only counts takes no answer at all (`ReviewDoc.extras`), and extras alone leave no title to file. A
/// title that stands as an extra needs no role (14): one that is not named stays one (`plan::made_again`, KP6-E21).
fn check_titles(doc: &ReviewDoc, entries: &[TitleOverrideEntry]) -> Result<(), Refusal> {
    if entries.is_empty() {
        return Ok(());
    }
    let episodic = entries.iter().any(|entry| matches!(entry.role, TitleRole::Episodes { .. }));
    if episodic && !doc.tv {
        let film = entries.iter().any(|entry| matches!(entry.role, TitleRole::Feature | TitleRole::Cut { .. }));
        return Err(if film { review_tv::mixed(&doc.job) } else { review_tv::films_take_roles(&doc.job) });
    }
    let title_items = items_of(doc).filter(|item| item.kind == ItemKind::Title);
    let shown: Vec<(u32, &str)> = title_items.map(|item| (item.title, title_key_of(item))).collect();
    let key_of = |title: u32| shown.iter().find(|(number, _)| *number == title).map_or("", |(_, key)| *key);
    let after_copy = doc.held == HeldAs::AfterCopy;
    let stays = |number: u32| {
        let mut items = items_of(doc).filter(|item| item.kind == ItemKind::Title && item.title == number);
        items.any(|item| item.stands == review_tv::EXTRA)
    };
    for entry in entries {
        if let Some(extra) = doc.extras.iter().find(|extra| extra.scan_title == entry.title) {
            return Err(extra_takes_no_answer(entry.title, &format!("{} title", extra.key)));
        }
        if !shown.iter().any(|(number, _)| *number == entry.title) {
            if after_copy {
                return Err(not_offered(entry.title));
            }
            return Err(did_not_rip(entry.title));
        }
    }
    let mut named: BTreeSet<u32> = BTreeSet::new();
    for entry in entries {
        if !named.insert(entry.title) {
            return Err(named_twice(&format!("{} title", key_of(entry.title))));
        }
    }
    let titled = |entry: &TitleOverrideEntry| doc.titles.iter().find(|shown| shown.scan_title == entry.title);
    if let Some(refused) = entries.iter().find_map(|entry| has_no_file(doc, titled(entry)?, &entry.role)) {
        return Err(refused);
    }
    // An extra is not the film, so it is no title to file by itself.
    let is_left = |entry: &TitleOverrideEntry| matches!(entry.role, TitleRole::Ignored | TitleRole::Extra);
    if after_copy {
        // A title the answers do not name is not wanted (T36-R9), and a title the copy does not hold takes no role: an
        // extra that is not there is left out.
        let missing = |title: u32| doc.titles.iter().any(|shown| shown.scan_title == title && shown.missing_from_copy);
        if let Some(entry) = entries.iter().find(|entry| !is_left(entry) && missing(entry.title)) {
            return Err(not_in_copy(entry.title, key_of(entry.title)));
        }
        if entries.iter().all(is_left) {
            return Err(nothing_to_extract());
        }
    } else if let Some((number, key)) = shown.iter().find(|(number, _)| !named.contains(number) && !stays(*number)) {
        return Err(unsaid(*number, key));
    }
    if entries.iter().all(is_left) {
        let message = "the answers leave no title to file: at least one title must be the movie or a named cut";
        return Err(Refusal::new(RefusalCode::NothingKept, message));
    }
    let mut roles: Vec<(u32, Filed)> = Vec::new();
    for entry in entries {
        let filed = match &entry.role {
            TitleRole::Feature => Filed::Film,
            TitleRole::Ignored | TitleRole::Extra => Filed::NotWanted,
            TitleRole::Cut { edition } => {
                let nameless = |_| cut_needs_name(entry.title, &format!("{} title", key_of(entry.title)));
                Filed::Cut(cut_name(edition).map_err(nameless)?.to_lowercase())
            }
            TitleRole::Episodes { .. } => unreachable!("an episodes role is refused above, or its title is not shown"),
        };
        roles.push((entry.title, filed));
    }
    roles.sort_by_key(|(title, _)| *title);
    for (at, (first, a)) in roles.iter().enumerate() {
        for (second, b) in &roles[at + 1..] {
            let one_file = match (a, b) {
                (Filed::Film, Filed::Film) => true,
                (Filed::Cut(one), Filed::Cut(other)) => one == other,
                (Filed::Film, Filed::Cut(name)) | (Filed::Cut(name), Filed::Film) => is_theatrical(Some(name)),
                _ => false,
            };
            if one_file {
                let message =
                    format!("titles {first} and {second} are given the same role and name, so both would be one file");
                return Err(Refusal::new(RefusalCode::SameName, message).about(key_of(*second)));
            }
        }
    }
    Ok(())
}

/// Ok when every entry of `overrides` names an item of `doc` and an answer that item offers (phase 3 design, part 6.4):
/// each audio and subtitle entry a track item and its word (`keep` or `default` for a kept audio action, `commentary`
/// for a commentary, a role's word for a subtitle keep, `drop` for a drop), each collision a collision item whose
/// path is the entry's (`settings::same_path`) and `keep_both` or `replace`. An identity whose kind is not the
/// sheet's is refused with phase 4's sentence 23 (a show on a film's sheet, a film on a show's), and a season on a
/// sheet that is not a show's with `no item "season" on this sheet`; the title answers are refused as
/// `review_tv::check_episodes` says on a show's sheet (design part 8.6, with sentence 24 for no title answer while a
/// line has no number that stands, T43-R12), else, with no title answer while a title stands as an episode (a TV
/// plan answered as a film, T43-E61), with `job <job> has no title that is the film yet. Answer the titles with:
/// lazymkvctl review <job>`, else as `check_titles` says. Then `extra` for a title whose item does not offer the word
/// is refused as such a word is (`extras_are_kept`). Two entries for one item (the same track, or two paths of the same
/// collision) are refused with `the answers name <item id> twice`, since the first would otherwise win silently
/// (P3-T8), and two `default` answers for one title's audio with `the answers make both <first id> and <second id> the
/// default; a title has one default track` (final review, K-I1). At a hold after the copy (T36-R10) a track or
/// collision answer is refused (pull request 6's sentence 15), then answers with no title answer (its sentence 11),
/// before `check_titles`; on a show's sheet there they are refused before anything else, and then as
/// `review_tv::check_episodes` says for a hold after the copy (T44-R20). Last, answers that leave a wanted title
/// without sound are refused (`check_sound`). Labels are not `check`'s. Def: P3-T4. Use: P3-T5, P3-T8, P3-T9, P3-T14,
/// phase 3 pull request 4 Tasks 7 and 11, phase 3 pull request 6 Task 9. Changed: phase 4 pull request 3, Task 5; pull
/// request 4, Task 7; the what-to-keep design's plan 3, Task 7.
pub fn check(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), Refusal> {
    check_after(doc, &Overrides::default(), overrides)
}

/// `check` for answers that come after those of `earlier`, which `review.json` holds already. A job can be approved
/// again while it waits for its place, and its sheet is then still the one from before the first approval. So
/// `check_sound` judges both together, as they are written (`Overrides::merged`); all else is judged of `overrides`
/// alone. The what-to-keep design, plan 3, KC-9.
pub fn check_after(doc: &ReviewDoc, earlier: &Overrides, overrides: &Overrides) -> Result<(), Refusal> {
    // A show's sheet after the copy refuses a track answer and no title answer first (T44-R20).
    let copied_show = doc.held == HeldAs::AfterCopy && doc.show.is_some();
    if copied_show {
        copy_refusals(doc, overrides)?;
    }
    match overrides.identity.map(|identity| identity.kind) {
        Some(TmdbKind::Tv) if !doc.tv => return Err(review_tv::shows_take_episodes(&doc.job)),
        Some(TmdbKind::Movie) if doc.tv => return Err(review_tv::films_take_roles(&doc.job)),
        _ => {}
    }
    if overrides.season.is_some() && doc.show.is_none() {
        return Err(no_item(doc, SEASON_ID));
    }
    if doc.held == HeldAs::AfterCopy && !copied_show {
        copy_refusals(doc, overrides)?;
    }
    match doc.show.is_some() {
        true => review_tv::check_episodes(doc, overrides)?,
        // A film's sheet of a TV plan whose titles still stand as episodes (T43-E61): approving them as they stand
        // would file nothing.
        false if overrides.titles.is_empty() && items_of(doc).any(review_tv::waits_for_an_answer) => {
            return Err(no_film_yet(&doc.job));
        }
        false => check_titles(doc, &overrides.titles)?,
    }
    extras_are_kept(doc, &overrides.titles)?;
    let mut named: BTreeSet<String> = BTreeSet::new();
    let mut once = |id: &str| if named.insert(id.to_string()) { Ok(()) } else { Err(named_twice(id)) };
    // The `default` answer of each title so far: a second one for the same title is refused (final review, K-I1).
    let mut defaults: BTreeMap<u32, String> = BTreeMap::new();
    let said = overrides.audio.iter().map(|entry| (entry, true));
    for (entry, is_new) in said.chain(overrides.stays.audio.iter().map(|entry| (entry, false))) {
        let word = match entry.action {
            AudioOverride::Keep { default: true, .. } => "default",
            AudioOverride::Keep { default: false, .. } => "keep",
            AudioOverride::Commentary => "commentary",
            AudioOverride::Drop => "drop",
        };
        let id = track_id(doc, entry.title, "audio", entry.stream);
        offered(doc, &id, word)?;
        once(&id)?;
        if word == "default" && is_new {
            if let Some(first) = defaults.insert(entry.title, id.clone()) {
                let message =
                    format!("the answers make both {first} and {id} the default; a title has one default track");
                return Err(Refusal::new(RefusalCode::TwoFirst, message).about(id));
            }
        }
    }
    for entry in overrides.subtitles.iter().chain(&overrides.stays.subtitles) {
        let word = match entry.action {
            SubtitleOverride::Keep { role } => role.as_str(),
            SubtitleOverride::Commentary => "commentary",
            SubtitleOverride::Drop => "drop",
        };
        let id = track_id(doc, entry.title, "sub", entry.stream);
        offered(doc, &id, word)?;
        once(&id)?;
    }
    for entry in &overrides.collision {
        let item = items_of(doc)
            .find(|item| item.kind == ItemKind::Collision && item.path.as_deref().is_some_and(|path| same_path(path, &entry.path)))
            .ok_or_else(|| {
                // The answer names a path alone, so there is no item to point at.
                let message = format!("no collision with \"{}\" on this sheet", shown_text(&entry.path));
                Refusal::new(RefusalCode::NotOnSheet, message)
            })?;
        offered(doc, &item.id, entry.action.as_str())?;
        once(&item.id)?;
    }
    check_sound(doc, earlier, overrides)
}

/// Ok when `overrides`, merged with those of `earlier`, leave every wanted title of `doc` with sound (KC-9, KP3-R10);
/// the first in the sheet's order without any is refused, with `only_special_sound` where it would keep a special
/// track, else with `no_sound`. Which title has none is `without_own_sound`'s. Whether a title is wanted is read as the
/// title answers are: its own answer, on a show's sheet with every other title named as it stands, else what its item
/// stands as. Not judged are a job without the answers on what to keep, a hold after the copy, where no track is known
/// yet, a title whose sheet lists no sound track, and a title of a filed job whose sound tracks no answer names, which
/// is filed already.
///
/// There is no other exception (KP3-E24): what the decision made again would hold is not known here, and a track
/// without an answer can become the movie's own sound there, though it is a commentary too. Where the title has a sound
/// track that the sheet does not list (`DocTitle.sound_not_listed`), the refusal says how to see it.
fn check_sound(doc: &ReviewDoc, earlier: &Overrides, overrides: &Overrides) -> Result<(), Refusal> {
    if !doc.with_choices || doc.held == HeldAs::AfterCopy {
        return Ok(());
    }
    let named = match doc.show.is_some() {
        true => review_tv::named_as_shown(doc, overrides.clone()),
        false => overrides.clone(),
    };
    let named = earlier.merged(&named);
    // What the user leaves as it stood is the later word for its track (`Overrides::merged`), so it is found first.
    let sound: Vec<AudioTrackOverride> = named.stays.audio.iter().chain(&named.audio).cloned().collect();
    for title in &doc.titles {
        let as_it_is_filed =
            doc.held == HeldAs::Filed && sound_with(title, &named.audio).all(|(_, answer)| answer.is_none());
        if as_it_is_filed || !is_wanted(title, &named.titles) || !without_own_sound(title, &sound) {
            continue;
        }
        let special = |(item, answer): (&Item, Option<&AudioOverride>)| match answer {
            Some(action) => *action == AudioOverride::Commentary && item.commentary_stays,
            None => item.stands != "drop" && item.special,
        };
        let others = doc.titles.iter().any(|other| other.key != title.key && is_wanted(other, &named.titles));
        let mut refusal = match sound_with(title, &sound).any(special) {
            true => only_special_sound(&title.key),
            false => no_sound(&title.key, others),
        };
        if title.sound_not_listed {
            refusal.message.push_str(&sound_in_other_languages(&doc.job));
        }
        return Err(refusal);
    }
    Ok(())
}

/// The sound tracks that the sheet lists for `title`, each with its answer among `entries`.
fn sound_with<'a>(
    title: &'a DocTitle,
    entries: &'a [AudioTrackOverride],
) -> impl Iterator<Item = (&'a Item, Option<&'a AudioOverride>)> {
    let sound = title.items.iter().filter(|item| item.kind == ItemKind::Audio);
    sound.map(|item| (item, entries.iter().find(|entry| names(entry, item)).map(|entry| &entry.action)))
}

/// Whether `title` lists sound tracks and none of them is the movie's own sound under the answers `entries` (KC-9).
/// What becomes of a sound track is its answer, else what it stands as. It counts when it is kept and not special, or
/// when the answer is "keep" or "default": then the user says that it is the movie's own sound. Use: `check_sound`,
/// and what the sheet says of approving a short film (KP3-E36).
pub(crate) fn without_own_sound(title: &DocTitle, entries: &[AudioTrackOverride]) -> bool {
    let own = |(item, answer): (&Item, Option<&AudioOverride>)| match answer {
        Some(action) => matches!(action, AudioOverride::Keep { .. }),
        None => item.stands != "drop" && !item.special,
    };
    sound_with(title, entries).next().is_some() && !sound_with(title, entries).any(own)
}

/// Whether `entry` answers the track of `item`.
fn names(entry: &AudioTrackOverride, item: &Item) -> bool {
    entry.title == item.title && Some(entry.stream) == item.stream
}

/// Whether `title` is wanted as the film or the show under the title answers `entries`: its own, else as its item
/// stands. An extra is not.
fn is_wanted(title: &DocTitle, entries: &[TitleOverrideEntry]) -> bool {
    let answer = entries.iter().find(|entry| entry.title == title.scan_title);
    let stands_so = |item: &Item| {
        let is_out = [review_tv::NOT_WANTED, review_tv::EXTRA].contains(&item.stands.as_str());
        matches!(item.kind, ItemKind::Title | ItemKind::Episode) && is_out
    };
    let answered = |entry: &TitleOverrideEntry| !matches!(entry.role, TitleRole::Ignored | TitleRole::Extra);
    answer.map_or_else(|| !title.items.iter().any(stands_so), answered)
}

/// The refusals of answers at a hold after the copy before their titles are read (T36-R10, T44-R20): a track or
/// collision answer (sentence 15), then no title answer (sentence 11). The first is about the first track answered; a
/// collision answer names a path, which has no item here.
fn copy_refusals(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), Refusal> {
    let stays = &overrides.stays;
    let sound = overrides.audio.iter().chain(&stays.audio).next();
    let subtitle = overrides.subtitles.iter().chain(&stays.subtitles).next();
    if sound.is_some() || subtitle.is_some() || !overrides.collision.is_empty() {
        let sound = sound.map(|entry| track_id(doc, entry.title, "audio", entry.stream));
        let subtitle = || subtitle.map(|entry| track_id(doc, entry.title, "sub", entry.stream));
        return Err(Refusal { about: sound.or_else(subtitle), ..tracks_after_copy(&doc.job) });
    }
    if overrides.titles.is_empty() {
        return Err(no_title_after_copy(&doc.job));
    }
    Ok(())
}

/// The refusal of a film's sheet answered with no title while a title still stands as an episode (T43-E61).
fn no_film_yet(job: &str) -> Refusal {
    let message =
        format!("job {job} has no title that is the movie yet. Answer the titles with: lazymkvctl review {job}");
    Refusal::new(RefusalCode::NoMovieYet, message)
}

/// The answers that are saved at a hold after the copy (T36-R9), on a film's sheet and a show's alike (T44-R19):
/// `overrides` with a not-wanted entry added for every title of `doc` they do not name, sorted by title number. While
/// extras are kept none is added: the plan made again settles the titles that are not named, each as an extra or as
/// not wanted (KP6-E3, `plan::made_again`). On a show's sheet elsewhere with one title named, every other ripped title
/// is named as it stands (`review_tv::named_as_shown`: not wanted, an extra, or numbers that stand), and a title whose
/// line is a suggestion or shows nothing is left for `check` to refuse (sentence 20, T43-E55). On any other document,
/// `overrides` unchanged. Def: phase 3 pull request 6, Task 4. Use: Task 9, phase 4 pull request 3 Task 7. Changed:
/// phase 4 pull request 3, Task 5; pull request 4, Task 7.
pub fn naming_every_title(doc: &ReviewDoc, mut overrides: Overrides) -> Overrides {
    if doc.held != HeldAs::AfterCopy {
        return match doc.show.is_some() {
            true => review_tv::named_as_shown(doc, overrides),
            false => overrides,
        };
    }
    if doc.extras_kept {
        return overrides;
    }
    for title in &doc.titles {
        if !overrides.titles.iter().any(|entry| entry.title == title.scan_title) {
            overrides.titles.push(TitleOverrideEntry { title: title.scan_title, role: TitleRole::Ignored });
        }
    }
    overrides.titles.sort_by_key(|entry| entry.title);
    overrides
}

/// The three moments of a title, as fractions of its length, at which a subtitle track's lines are taken (ruling
/// T32-R5; phase 3 design, part 6.3). Def: P3-T5. Use: P3-T9, P3-T13, P3-T14.
pub const LINE_MOMENTS: [f64; 3] = [0.25, 0.50, 0.75];

/// The most characters of a subtitle line the sheet shows (ruling T32-R5; phase 3 design, part 6.3). Def: P3-T5. Use:
/// P3-T9, P3-T13, P3-T14.
pub const LINE_WIDTH: usize = 60;

/// One event's text for the sheet: its lines joined by a space, control characters and `is_hiding_mark`'s format
/// characters removed, cut to `LINE_WIDTH` characters; None when nothing but blanks is left.
fn clean_line(parts: &[String]) -> Option<String> {
    let joined = parts.join(" ");
    let kept: String = joined.chars().filter(|c| !c.is_control() && !is_hiding_mark(*c)).collect();
    let cut: String = kept.trim().chars().take(LINE_WIDTH).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

/// The lines shown for a subtitle track (phase 3 design, part 6.3; rulings T32-R5, T32-E7): first, at each of
/// `LINE_MOMENTS` of `seconds` in order, the first event with text at or after that moment that an earlier moment has
/// not used; then, while fewer than three events are chosen and unused events with text remain, the earliest unused
/// event with text (T32-E7, so a track whose few events all fall early still shows them). Each is one line, cut to
/// `LINE_WIDTH` characters with control characters and the format characters of `is_hiding_mark` removed. `events`
/// are (start in seconds, the event's text lines) in time order. Zero to three lines, in the time order of their
/// events. Def: P3-T5, P3-T9 (T32-E7). Use: P3-T9, P3-T13, P3-T14.
pub fn sample_lines(events: &[(f64, Vec<String>)], seconds: f64) -> Vec<String> {
    let texts: Vec<Option<String>> = events.iter().map(|(_, text)| clean_line(text)).collect();
    let mut chosen: Vec<usize> = Vec::new();
    for moment in LINE_MOMENTS {
        let at = seconds * moment;
        let found = (0..events.len()).find(|&index| !chosen.contains(&index) && events[index].0 >= at && texts[index].is_some());
        if let Some(index) = found {
            chosen.push(index);
        }
    }
    // Ruling T32-E7: fill from the earliest unused events with text.
    for index in 0..events.len() {
        if chosen.len() >= LINE_MOMENTS.len() {
            break;
        }
        if !chosen.contains(&index) && texts[index].is_some() {
            chosen.push(index);
        }
    }
    // In the time order of their events; equal starts keep their order in `events`.
    chosen.sort_by(|&a, &b| events[a].0.total_cmp(&events[b].0).then(a.cmp(&b)));
    chosen.into_iter().filter_map(|index| texts[index].clone()).collect()
}

/// One answer an item offers: its letter, its word and how a question line names it.
type Choice = (&'static str, &'static str, &'static str);

const AUDIO_CHOICES: [Choice; 4] =
    [("k", "keep", "keep"), ("p", "default", "keep, play by default"), ("c", "commentary", "commentary (dropped)"), ("d", "drop", "drop")];
/// `o` is the letter of the one word that a special or a further track stands as; no item offers both.
const SUBTITLE_CHOICES: [Choice; 7] = [
    ("r", "regular", "regular"),
    ("s", "sdh", "SDH"),
    ("f", "forced", "forced"),
    ("c", "commentary", "commentary (dropped)"),
    ("d", "drop", "drop"),
    ("o", "special", "other"),
    ("o", "further", "further"),
];
const COLLISION_CHOICES: [Choice; 2] = [("k", "keep_both", "keep both"), ("r", "replace", "replace the existing file")];
/// A title's choices (sentence 5). `c` has no word of its own: the name of the cut follows it, and the answer is `cut
/// <name>`.
const TITLE_CHOICES: [Choice; 4] = [
    ("f", "feature", "the movie"),
    ("c", "cut", "a named cut"),
    ("x", review_tv::EXTRA, "an extra"),
    ("n", "not_wanted", "not wanted"),
];

/// The choices an item of this kind can offer, in the order of ruling T32-R3.
fn choices(kind: ItemKind) -> &'static [Choice] {
    match kind {
        ItemKind::Audio => &AUDIO_CHOICES,
        ItemKind::Subtitle => &SUBTITLE_CHOICES,
        ItemKind::Collision => &COLLISION_CHOICES,
        ItemKind::Title => &TITLE_CHOICES,
        // An episode is answered with its numbers, not a letter (T43-R7).
        ItemKind::Episode => &[],
    }
}

/// The answer word that `letter` stands for on `item`'s question line, or None when the item does not offer it (phase
/// 3 design, part 6.3; ruling T32-R3). A title's `c` is no word: the name follows it, so the caller asks for the name
/// (sentence 6) and answers `cut <name>`. Def: P3-T5. Use: P3-T9, P3-T13, P3-T14, phase 3 pull request 4 Task 12.
pub fn letter_word(item: &Item, letter: &str) -> Option<&'static str> {
    choices(item.kind)
        .iter()
        .filter(|(_, word, _)| !(item.kind == ItemKind::Title && *word == "cut"))
        .find(|(each, word, _)| *each == letter && item.answers.iter().any(|answer| answer == word))
        .map(|(_, word, _)| *word)
}

/// The path a collision item is about, as the terminal shows it (`shown_text`): the names of the library's folders are
/// in it. Def: the library folders plan, Task 4. Use: the sheet, `lazymkvctl review`.
pub fn shown_path(item: &Item) -> String {
    shown_text(item.path.as_deref().unwrap_or(&item.describe))
}

/// What an item's row and its question call it: `title <key>` for a title, `track <stream>`, or `the file at <path>`
/// for a collision (or an item with no stream).
fn item_name(item: &Item) -> String {
    match (item.kind, item.stream) {
        (ItemKind::Title | ItemKind::Episode, _) => format!("title {}", title_key_of(item)),
        (ItemKind::Collision, _) | (_, None) => format!("the file at {}", shown_path(item)),
        (_, Some(stream)) => format!("track {stream}"),
    }
}

/// How `item`'s question and its answer's line name `choice`. "Commentary" says what a track is, so its label says what
/// becomes of the track (`Item.commentary_stays`).
fn label_of(item: &Item, choice: &Choice) -> &'static str {
    match choice.1 {
        "commentary" if item.commentary_stays => "commentary (kept)",
        _ => choice.2,
    }
}

/// One answer as the list before `File it now?` shows it (ruling T32-E27): the item named as its question names it,
/// and `word` in the question's own words, as `track 9: SDH` or `track 10: commentary (dropped)`; a word the item's
/// kind does not offer is shown as it is. Def: T32-E27. Use: T32-E27.
pub fn answer_line(item: &Item, word: &str) -> String {
    let label = choices(item.kind).iter().find(|(_, each, _)| *each == word).map_or(word, |each| label_of(item, each));
    format!("{}: {label}", item_name(item))
}

/// The refusal of answers that name the item `id` twice (P3-T8), which `check` and lazymkvctl's `--answer` give.
/// Def: P3-T8. Use: P3-T8, the final review (C-M1).
pub fn named_twice(id: &str) -> Refusal {
    Refusal::new(RefusalCode::Twice, format!("the answers name {id} twice")).about(id)
}

/// The answer word Enter gives on an item's question: a title's proposal when it has one (T44-R7), else its `stands`,
/// but `cut` for a title that stands as a named cut.
fn standing_word(item: &Item) -> &str {
    if let Some(proposed) = item.proposed.as_deref().filter(|_| item.kind == ItemKind::Title) {
        proposed
    } else if item.kind == ItemKind::Title && item.stands.starts_with("cut ") {
        "cut"
    } else {
        &item.stands
    }
}

/// One item's question line (phase 3 design, part 6.3): what it is, the letters and words it offers, and the letter
/// that Enter stands for; `leave unanswered` for an item with no standing answer. A title's is sentence 5. Def: P3-T5.
/// Use: P3-T9, P3-T13, P3-T14, phase 3 pull request 4 Task 12.
pub fn question(item: &Item) -> String {
    asked(item, None)
}

/// The question of an item of a grouped track point (sentence 19): `question`'s line with `e each title by itself`
/// as its last choice, before Enter's. Def: phase 4 pull request 3, Task 6. Use: Task 10.
pub fn group_question(item: &Item) -> String {
    asked(item, Some(&format!("{} each title by itself", review_tv::EACH_LETTER)))
}

/// An item's question line, with `more` after its choices when given.
fn asked(item: &Item, more: Option<&str>) -> String {
    let subject = match (item.kind, item.stream) {
        (ItemKind::Collision, _) | (_, None) if !matches!(item.kind, ItemKind::Title | ItemKind::Episode) => {
            format!("{}:", item_name(item))
        }
        _ => format!("{} is:", item_name(item)),
    };
    let offered: Vec<&Choice> =
        choices(item.kind).iter().filter(|(_, word, _)| item.answers.iter().any(|answer| answer == word)).collect();
    let mut options: Vec<String> =
        offered.iter().map(|choice| format!("{} {}", choice.0, label_of(item, choice))).collect();
    options.extend(more.map(str::to_string));
    let standing = offered.iter().find(|(_, word, _)| *word == standing_word(item)).map(|(letter, _, _)| *letter);
    let enter = standing.unwrap_or("leave unanswered");
    format!("{subject}  {}     [Enter = {enter}]", options.join("   "))
}

/// The identity question (phase 4's sentence 4): the number of a listed film or show, a name to search for, or
/// `movie` or `tv` and a TMDb ID. Enter takes the list's `default` (an index of `DocIdentity.candidates`, shown counted
/// from 1, Z4-7); with none, Enter leaves the identity as it is. Def: phase 3 pull request 4, Task 6. Use: Task 13.
/// Changed: phase 4 pull request 3, Task 10.
pub fn identity_question(default: Option<usize>) -> String {
    let enter = default.map_or("leave it as it is".to_string(), |at| (at + 1).to_string());
    format!(
        "Which movie or show is this? Type a number from the list, a name to search TMDb for, or \"movie\" or \"tv\" \
         and a TMDb ID.     [Enter = {enter}]"
    )
}

/// The folder that Enter takes for an open question: the place in `DocFolder.found` of the only one, when it is not
/// remembered for another film or show (LF-R4) and no folder that was picked is gone; else Enter leaves the question
/// open. The one that is gone can have its name back, and an approval without an answer looks for it again. Def: the
/// library folders plan, Task 4. Use: Task 5.
pub fn folder_by_enter(doc: &ReviewDoc) -> Option<usize> {
    let folder = doc.folder.as_ref()?;
    let only = matches!(folder.found.as_slice(), [only] if only.used_for.is_none());
    (only && folder.gone.is_none() && folder_is_open(doc)).then_some(0)
}

/// The folder question (sentence 3 of the library folders plan): a number of the list or `new`, and what Enter does.
/// With no folder in the list, so that a folder that was picked is gone, it asks for `new` alone. While one is gone
/// Enter takes no folder (`folder_by_enter`). A folder that was found for another film or show than the job's own is
/// not the job's yet, so Enter takes it. Only for a folder point that is `answerable`: one without `ReviewDoc.folder`
/// takes no answer. Def: the library folders plan, Task 4. Use: Task 5.
pub fn folder_question(doc: &ReviewDoc) -> String {
    let asked = match doc.folder.as_ref().is_some_and(|folder| !folder.found.is_empty()) {
        true => "Which folder should it go in? Type a number from the list, or \"new\".",
        false => "Type \"new\" for a new folder. If the old one has its name back, just press Enter.",
    };
    let enter = match folder_by_enter(doc) {
        Some(at) => (at + 1).to_string(),
        None if folder_is_open(doc) => "leave it open".to_string(),
        None if files_as_another(doc) => "take it".to_string(),
        None => "leave it as it is".to_string(),
    };
    format!("{asked}     [Enter = {enter}]")
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `23 Nov`, in UTC. Use: the review sheet, `lazymkvctl score`.
pub fn day_month(unix_secs: u64) -> String {
    let (_, month, day) = crate::lookup::stale::civil_date(unix_secs);
    format!("{day} {}", MONTHS[(month.clamp(1, 12) - 1) as usize])
}

/// The identity step in words, for "Identified by ...".
fn step_words(step: &str) -> String {
    match step {
        "reviewed" => "your own answer".to_string(),
        "remembered" => "an earlier answer for this disc".to_string(),
        "discdb_both" | "discdb_one" => "TheDiscDB".to_string(),
        "tmdb_one" | "tmdb_several" => "TMDb".to_string(),
        "nothing" => "no database".to_string(),
        other => other.replace('_', " "),
    }
}

/// A title or episode item's key: its ID without ` title` or ` episode`.
fn title_key_of(item: &Item) -> &str {
    item.id.strip_suffix(" title").or_else(|| item.id.strip_suffix(" episode")).unwrap_or(&item.id)
}

/// A title's role as its row and `As it stands:` say it (sentence 1).
fn role_words(role: &str) -> String {
    match role {
        "feature" => "the movie".to_string(),
        "not_wanted" => "not wanted".to_string(),
        "episode" => "an episode".to_string(),
        review_tv::EXTRA => "an extra".to_string(),
        other => match other.strip_prefix("cut ") {
            Some(name) => format!("the cut \"{name}\""),
            None => other.to_string(),
        },
    }
}

/// `movie` or `TV show` (sentence 3).
fn kind_words(kind: TmdbKind) -> &'static str {
    match kind {
        TmdbKind::Movie => "movie",
        TmdbKind::Tv => "TV show",
    }
}

/// A title and its year in brackets when it has one.
fn titled(title: &str, year: Option<i32>) -> String {
    match year {
        Some(year) => format!("{title} ({year})"),
        None => title.to_string(),
    }
}

/// The identity as it stands: its kind, title (as `shown_text` shows it) and year, and its TMDb ID; `not known` with
/// no TMDb identity.
pub(crate) fn identity_standing(identity: &DocIdentity) -> String {
    let Some(tmdb) = identity.tmdb else { return "not known".to_string() };
    match &identity.title {
        Some(title) => {
            format!("{} {}, TMDb {}", kind_words(tmdb.kind), titled(&shown_text(title), identity.year), tmdb.id)
        }
        None => format!("{}, TMDb {}", kind_words(tmdb.kind), tmdb.id),
    }
}

/// The head line's last sentence: how many open points this sheet can answer and how many it cannot yet. A filed job's
/// own sheet has no open point (`build` raises none for it), so its head line says `Nothing is open.`
fn open_words(answerable: usize, unanswerable: usize) -> String {
    let count = |n: usize| if n == 1 { "One".to_string() } else { n.to_string() };
    match (answerable, unanswerable) {
        (0, 0) => "Nothing is open.".to_string(),
        (0, 1) => "One point is open and cannot be answered yet.".to_string(),
        (0, b) => format!("{b} points are open and cannot be answered yet."),
        (a, 0) if a == 1 => "One point needs your answer.".to_string(),
        (a, 0) => format!("{a} points need your answer."),
        (a, b) => format!("{} {} more cannot be answered yet.", open_words(a, 0), count(b)),
    }
}

/// The text shown on a track's row after its description: its lines in double quotes joined by ` / `, or why it has
/// none.
fn evidence_text(item: &Item) -> Option<String> {
    let lines: Vec<String> =
        item.evidence.iter().filter(|each| each.kind == "lines").map(|each| format!("\"{}\"", each.text)).collect();
    if !lines.is_empty() {
        return Some(lines.join(" / "));
    }
    if let Some(unread) = item.evidence.iter().find(|each| each.kind == "unread") {
        return Some(format!("(not read: {})", unread.text));
    }
    item.evidence.iter().find(|each| each.kind == "file").map(|each| each.text.clone())
}

/// What an item stands as, for the point's `As it stands:` line.
fn standing(item: &Item) -> String {
    match (item.kind, item.stream) {
        (ItemKind::Title, _) => format!("title {} {}", title_key_of(item), role_words(&item.stands)),
        (ItemKind::Episode, _) if item.stands.is_empty() => format!("title {} not answered", title_key_of(item)),
        (ItemKind::Episode, _) => format!("title {} {}", title_key_of(item), item.stands),
        (ItemKind::Collision, _) | (_, None) => format!("{}: not answered", shown_path(item)),
        (_, Some(stream)) => format!("track {stream} {}", item.stands),
    }
}

/// `text` cut after each ". " outside double quotes: a name in quotes may hold one ("Our Mrs. Reynolds").
fn sentences(text: &str) -> Vec<&str> {
    let (mut found, mut from, mut quoted) = (Vec::new(), 0, false);
    for (at, letter) in text.char_indices() {
        quoted ^= letter == '"';
        if letter == ' ' && !quoted && text[..at].ends_with('.') {
            found.push(&text[from..=at]);
            from = at + 1;
        }
    }
    found.push(&text[from..]);
    found.retain(|sentence| !sentence.is_empty());
    found
}

/// A point's sentence cut after its first one when that names a path or a folder, which may hold ". " ("Dr. X"): the
/// sentence that is kept whole, and the rest. Any later sentence that holds such a name must be added here, or it is
/// split at a ". " in the name.
fn named_first(body: &str) -> (&str, &str) {
    let cut = |start: &str, end: &str| {
        let at = body.rfind(end).filter(|_| body.starts_with(start))? + end.len();
        Some((&body[..at], body[at..].trim_start()))
    };
    cut("Nothing is at ", " now.").or_else(|| cut("Folder: the folder ", FOLDER_GONE)).unwrap_or(("", body))
}

/// Whether the job waits for the point `point` of `doc`: a reason raises it. The titles point of a hold after the copy
/// is open whatever its reasons, since nothing is extracted until it is answered. So is a held titles point with a
/// title that waits for an answer nothing stands for, or when nothing can be filed for want of a library folder (phase
/// 4 design, part 8.6), and the identity point of a sheet whose film is too long for the disc (PU-1). Def: the review
/// page's answers, task 7. Use: `render`, `review_flow`, `lazymkvctl review`.
pub fn is_open(doc: &ReviewDoc, point: &Point) -> bool {
    let waits_for = |id: &String| items_of(doc).any(|item| &item.id == id && review_tv::waits_for_an_answer(item));
    let waiting = || doc.held != HeldAs::Filed && point.items.iter().any(waits_for);
    !point.reasons.is_empty()
        || (doc.held == HeldAs::AfterCopy && point.kind == PointKind::Titles)
        || (point.kind == PointKind::Titles && (waiting() || doc.no_library_folder))
        || (point.kind == PointKind::Identity && doc.identity.short.is_some())
}

/// The sheet of a review document (phase 3 design, part 6.3), without the questions: the head line, each point with
/// its sentence, its rows and what stands, and the path each title files as. Every point is shown in the document's
/// order, numbered from 1. An identity point's rows are the identity's list (sentence 3), a titles point's are its
/// titles, each with its path to watch (sentence 1), and every other point's are its tracks or its collision. At a
/// hold after the copy a title's row has its segment map and its file of the copy to play, and the titles point is
/// open whatever its reasons. A show's sheet (phase 4 design, part 8.1) has sentence 1's head line, the identity's
/// list with its marks and no line of what stands, the show block and one line per title on its episodes point
/// (`review_tv::show_rows`), and sentence 18's `Files as:` line. A film's sheet for another film than the job's own
/// shows no path, since the document holds none (`files_as_another` leaves the lines out too); a show's files are named
/// for the sheet's show.
/// Before the paths stand the notes on titles that were left out (`is_on_the_sheet`), each as a sentence, and how many
/// extras are filed that have no row (`extras_line`). A folder point's rows are the library's folders (`folder_rows`).
/// Def: P3-T5. Use: P3-T9, P3-T13, P3-T14. Changed: phase 4 pull request 3, Task 4.
pub fn render(doc: &ReviewDoc) -> String {
    let when = day_month(doc.since_unix);
    let since = if doc.held == HeldAs::Filed { format!("Filed on {when}.") } else { format!("Held since {when}.") };
    // A titles or identity point that cannot be answered waits for a later version; every other open point is settled
    // on this sheet (T35-R2).
    let open = |later: bool| {
        let waits = |point: &Point| matches!(point.kind, PointKind::Titles | PointKind::Identity) && !point.answerable;
        doc.points.iter().filter(|point| is_open(doc, point) && waits(point) == later).count()
    };
    let mut out = match &doc.show {
        Some(_) => format!("{since} {}\n", review_tv::head(doc, open(false), open(true))),
        None => format!(
            "{since} Identified by {} ({:.2}). {}\n",
            step_words(&doc.identity.step),
            doc.identity.confidence,
            open_words(open(false), open(true))
        ),
    };
    for (number, point) in doc.points.iter().enumerate() {
        out.push('\n');
        let label = format!("{}. ", number + 1);
        let indent = " ".repeat(label.len());
        let body = point.sentence.as_str();
        // One sentence per line; `sentences` keeps each sentence's own full stop.
        let (whole, rest) = named_first(body);
        let lines = Some(whole).filter(|text| !text.is_empty()).into_iter().chain(sentences(rest));
        for (at, text) in lines.enumerate() {
            out.push_str(if at == 0 { &label } else { &indent });
            out.push_str(text.trim_end());
            out.push('\n');
        }
        let items: Vec<&Item> = point.items.iter().filter_map(|id| items_of(doc).find(|item| &item.id == id)).collect();
        match (point.kind, &doc.show) {
            (PointKind::Identity, Some(_)) => review_tv::identity_rows(&mut out, &indent, &doc.identity),
            (PointKind::Identity, None) => identity_rows(&mut out, &indent, &doc.identity),
            (PointKind::Folder, _) => folder_rows(&mut out, &indent, doc),
            (PointKind::Titles, Some(show)) => review_tv::show_rows(&mut out, &indent, doc, show, point),
            (PointKind::Titles, None) => title_rows(&mut out, &indent, &items, doc),
            _ => track_rows(&mut out, &indent, &items, doc, point),
        }
    }
    let left_out: Vec<&Noted> = doc.notes.iter().filter(|noted| is_on_the_sheet(noted)).collect();
    if !left_out.is_empty() {
        out.push('\n');
        for noted in left_out {
            let detail = shown_text(&noted.detail);
            let said = if starts_with_a_key(&detail) { detail } else { capitalised(&detail) };
            out.push_str(&format!("{said}.\n"));
        }
    }
    let files: Vec<String> = match &doc.show {
        Some(_) => review_tv::files_line(doc).into_iter().collect(),
        None if files_as_another(doc) => Vec::new(),
        None => {
            let finals = doc.titles.iter().filter_map(|title| title.final_path.as_ref());
            finals.map(|path| format!("Files as: {}", shown_text(path))).collect()
        }
    };
    let last: Vec<String> = extras_line(doc).into_iter().chain(files).collect();
    if !last.is_empty() {
        out.push('\n');
        for line in last {
            out.push_str(&line);
            out.push('\n');
        }
    }
    if let Some(sentence) = &doc.cannot_refile {
        out.push('\n');
        out.push_str(sentence);
        out.push('\n');
    }
    out
}

/// Whether the sheet says a note of the document: what the plan left out, an extra that was not copied, and a label
/// that names an unlisted cut (`ipc::notes_on_titles`). The document holds them only for a job with answers on what to
/// keep.
fn is_on_the_sheet(noted: &Noted) -> bool {
    matches!(noted.note, Note::TitleLeftOut | Note::UnlistedLabelCut | Note::ExtraLeftOut)
}

/// Whether a note's text starts with a title's key (`t03-00804`), which keeps its small letter.
fn starts_with_a_key(text: &str) -> bool {
    text.strip_prefix('t').is_some_and(|rest| rest.starts_with(|next: char| next.is_ascii_digit()))
}

/// A track or collision point's rows: each item's name and description with its evidence, the file to watch first,
/// and what stands. A point with no item has none.
fn track_rows(out: &mut String, indent: &str, items: &[&Item], doc: &ReviewDoc, point: &Point) {
    if items.is_empty() {
        return;
    }
    out.push('\n');
    let names: Vec<String> = items.iter().map(|item| item_name(item)).collect();
    let width = names.iter().map(|name| name.chars().count()).max().unwrap_or(0);
    for (item, name) in items.iter().zip(&names) {
        let describe = if item.kind == ItemKind::Collision { String::new() } else { item.describe.clone() };
        let mut row = format!("{indent}{name:<width$}  {describe}", width = width);
        if let Some(text) = evidence_text(item) {
            row.push_str(if describe.is_empty() { " " } else { "   " });
            row.push_str(&text);
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    let staged = point
        .title_key
        .as_ref()
        .and_then(|key| doc.titles.iter().find(|title| &title.key == key))
        .and_then(|title| title.staged_path.as_ref());
    if let (Some(path), PointKind::Audio | PointKind::Subtitles) = (staged, point.kind) {
        out.push_str(&format!("{indent}To watch first: {path}\n"));
    }
    out.push('\n');
    let stands: Vec<String> = items.iter().map(|item| standing(item)).collect();
    out.push_str(&format!("{indent}As it stands: {}.\n", stands.join(", ")));
}

/// The identity point's rows (sentence 3): its list numbered from 1, or that TMDb gave none when the job has a saved
/// search with no result (T34-E8); that TMDb did not answer for the label, when it did not (PU14-S5); then the identity
/// as it stands.
fn identity_rows(out: &mut String, indent: &str, identity: &DocIdentity) {
    out.push('\n');
    for (at, found) in identity.candidates.iter().enumerate() {
        out.push_str(&format!("{indent}{}\n", listed_row(at + 1, found)));
    }
    if identity.candidates.is_empty() && identity.searched {
        out.push_str(&format!("{indent}{NO_SEARCH_RESULT}\n"));
    }
    if let Some(reason) = &identity.label_unanswered {
        out.push_str(&format!("{indent}{}\n", label_unanswered_line(reason)));
    }
    if !identity.candidates.is_empty() || identity.searched || identity.label_unanswered.is_some() {
        out.push('\n');
    }
    out.push_str(&format!("{indent}As it stands: {}.\n", identity_standing(identity)));
}

/// The folder point's rows (sentence 2 of the library folders plan): the list numbered from 1, each folder with the
/// other film or show it is used for, then the namer's own as `new`; then the folder as it stands, or the one that was
/// found for another film or show than the job's own. The namer's own folder that a filed job is in was made, so it is
/// no new one. A sheet that has no folders to offer has none.
fn folder_rows(out: &mut String, indent: &str, doc: &ReviewDoc) {
    let Some(folder) = &doc.folder else { return };
    out.push('\n');
    for (at, found) in folder.found.iter().enumerate() {
        out.push_str(&format!("{indent}{}  {}", at + 1, shown_text(&found.name)));
        if let Some(title) = &found.used_for {
            out.push_str(&format!("  (used for {})", shown_text(title)));
        }
        out.push('\n');
    }
    let its_own = format!("a new folder, {}", shown_text(&folder.new));
    out.push_str(&format!("{indent}{FOLDER_NEW}  {its_own}\n\n"));
    let named = |name: &str| format!("the folder {}", shown_text(name));
    let (said, stands) = match &folder.using {
        _ if folder_is_open(doc) => ("As it stands", "not answered".to_string()),
        Some(name) if files_as_another(doc) => match doc.show {
            Some(_) => ("Found for this show", named(name)),
            None => ("Found for this movie", named(name)),
        },
        Some(name) => ("As it stands", named(name)),
        None if doc.held == HeldAs::Filed && !folder.another => ("As it stands", named(&folder.new)),
        None => ("As it stands", its_own),
    };
    out.push_str(&format!("{indent}{said}: {stands}.\n"));
}

/// A titles point's rows (sentence 1): each title's key, facts and role (`the movie?` or `a named cut?` for a
/// proposal), TMDb's difference when it has one, and its path to watch; then the roles as they stand. An extra that was
/// not copied from the disc says why. A point with no title item has none. At a hold after the copy, where nothing
/// stands, a title's row gives its segment map and sentence 17 where it applies in place of its role, then its file of
/// the copy to play.
fn title_rows(out: &mut String, indent: &str, items: &[&Item], doc: &ReviewDoc) {
    if items.is_empty() {
        return;
    }
    out.push('\n');
    if doc.held == HeldAs::AfterCopy {
        for item in items {
            let key = title_key_of(item);
            let mut row = format!("{indent}title {key}   {}", item.describe);
            let shown = doc.titles.iter().find(|title| title.key == key);
            if let Some(map) = shown.and_then(|title| title.segments.as_ref()) {
                row.push_str(&format!("   segments {map}"));
            }
            if shown.is_some_and(|title| title.missing_from_copy) {
                row.push_str(&format!("   {NOT_IN_COPY}"));
            }
            out.push_str(&row);
            out.push('\n');
            if let Some(path) = &item.path {
                out.push_str(&format!("{indent}To play: {path}\n"));
            }
        }
        return;
    }
    // A proposal's words in place of the role, and TMDb's difference after the roles, in one column (T44-R6).
    let why = |item: &Item| {
        let title = doc.titles.iter().find(|title| title.scan_title == item.title)?;
        title.left_out.as_ref().filter(|_| item.stands == review_tv::EXTRA)
    };
    let shown = |item: &Item| match (review_cuts::proposal_words(item), why(item)) {
        (Some(words), _) => words.to_string(),
        (None, Some(why)) => format!("{}   {}", review_tv::EXTRA_NOT_COPIED, shown_text(why)),
        (None, None) => role_words(&item.stands),
    };
    let width = items.iter().filter(|item| item.tmdb_diff.is_some()).map(|item| shown(item).chars().count()).max();
    for item in items {
        let (key, role) = (title_key_of(item), shown(item));
        let row = match (&item.tmdb_diff, width) {
            (Some(diff), Some(width)) => format!("{role:<width$}    {}", review_cuts::diff_words(diff)),
            _ => role,
        };
        out.push_str(&format!("{indent}title {key}   {}   {row}\n", item.describe));
        if let Some(path) = &item.path {
            out.push_str(&format!("{indent}To watch: {path}\n"));
        }
    }
    out.push('\n');
    let stands: Vec<String> = items.iter().map(|item| standing(item)).collect();
    out.push_str(&format!("{indent}As it stands: {}.\n", stands.join(", ")));
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) mod choices;
    pub(crate) mod extras;
    mod facts;
    pub(crate) mod folders;

    use super::*;

    use std::collections::BTreeMap;

    use self::folders::inputs_of;
    use crate::decision::{
        decide, Confidences, DecisionInputs, Disposition, FileDecision, COPY_LABEL_MAX, KEEP_BOTH_COPY,
    };
    use crate::disc::{disc, Disc};
    use crate::job::{Held, State};
    use crate::lang::wanted_languages;
    use crate::lookup::name::disc_name;
    use crate::lookup::tmdb::{TmdbIdentity, TmdbKind};
    use crate::lookup::{Identity, IdentityStep, Kind, RuntimeFacts};
    use crate::naming::NamedPath;
    use crate::plan::extras::ExtraKind;
    use crate::plan::movie::{LibraryFacts, TitleRule};
    use crate::plan::{KindSource, Mode, Plan, PlanEvidence, PlannedRole, PlannedTitle};
    use crate::record::{JobRecord, TitleRecord, JOB_FORMAT};
    use crate::refusal::assert_refusals;
    use crate::remembered::{
        AudioOverride, AudioTrackOverride, Collision, CollisionAnswer, Overrides, SubtitleOverride, SubtitleTrackOverride,
        TitleOverrideEntry, TitleRole,
    };
    use crate::review::{Note, Noted, ReviewReason};
    use crate::robot::parse;
    use crate::settings::EditionStyle;
    use crate::testsupport::scan_text;
    use crate::tracks::audio::{AudioDecision, AudioFacts, AudioTrack, LangGroup};
    use crate::tracks::layout::layout;
    use crate::tracks::subtitle::{SubtitleCase, SubtitleDecision, SubtitleDrop, SubtitleFacts, SubtitleTrack};
    use crate::tracks::{subtitle_name, SubtitleRole};

    pub(crate) const KEY: &str = "t00-00801";
    /// The scan title the fixture's planned title is (not 0, so a test cannot mistake the plan position for it).
    pub(crate) const SCAN_TITLE: u32 = 2;
    pub(crate) const FINAL: &str = "M:/Movies/F (2000)/F (2000) - 2160p.mkv";

    const UHD_VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEGH/ISO/HEVC"), (6, "MpegH"), (7, "MpegH HEVC Main10@L5.1"), (19, "3840x2160")];
    pub(crate) const ENG_TRUEHD_ATMOS: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_TRUEHD"), (6, "TrueHD"), (7, "TrueHD Atmos"), (14, "8")];
    pub(crate) const ENG_AC3_2CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];
    pub(crate) const ENG_PGS: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];
    pub(crate) const FRA_PGS: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "fra"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];

    /// A synthetic UHD Blu-ray whose scan title 2 (playlist 00801) has video 0, English TrueHD Atmos 7.1 at 1, English
    /// stereo Dolby Digital at 8, English PGS at 9, 10 and 33, and French PGS at 11.
    pub(crate) fn film_disc() -> Disc {
        disc_of_length("1:58:42")
    }

    /// `film_disc` with its title running `length`.
    pub(crate) fn disc_of_length(length: &str) -> Disc {
        let streams: &[(u32, &[(u32, &str)])] = &[
            (0, UHD_VIDEO),
            (1, ENG_TRUEHD_ATMOS),
            (8, ENG_AC3_2CH),
            (9, ENG_PGS),
            (10, ENG_PGS),
            (11, FRA_PGS),
            (33, ENG_PGS),
        ];
        let attrs: &[(u32, &str)] = &[(8, "24"), (9, length), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &[(SCAN_TITLE, attrs, streams)]))).unwrap()
    }

    /// The kept audio track of scan stream `stream` as 8.6 leaves it.
    fn kept_audio(disc: &Disc, stream: u32, name: &str, default: bool, first: bool) -> AudioTrack {
        let scanned = disc.title(SCAN_TITLE).unwrap().streams.iter().find(|s| s.number == stream).unwrap();
        AudioTrack {
            stream,
            language: scanned.language.clone(),
            group: LangGroup::English,
            codec: scanned.codec.clone(),
            file_codec: scanned.file_codec.clone(),
            channels: scanned.channels.unwrap_or(0),
            tier: None,
            object: scanned.codec.object,
            sample_size: None,
            sample_rate: None,
            bitrate_kbps: None,
            first_of_language: first,
            name: name.to_string(),
            default,
            original: true,
            kind: None,
        }
    }

    fn kept_subtitle(stream: u32, events: usize) -> SubtitleTrack {
        SubtitleTrack {
            stream,
            role: SubtitleRole::Regular,
            name: "English".to_string(),
            forced: false,
            hearing_impaired: false,
            commentary: false,
            default: false,
            events: Some(events),
            closed_captions: false,
            parent: None,
            decided_by: "alignment".to_string(),
        }
    }

    /// The title's decision: audio 1 (default) and 8 kept, 8 noted possible_commentary; subtitles 9 and 33 kept as
    /// regular with subtitle_ambiguous; 10 dropped as an empty derived forced-only stream, 11 for its language.
    fn decision(disc: &Disc) -> FileDecision {
        let commentary =
            Noted { note: Note::PossibleCommentary, stream: Some(8), detail: "track 8 may be a commentary".to_string() };
        let audio = AudioDecision {
            kept: vec![
                kept_audio(disc, 1, "TrueHD Atmos 7.1", true, true),
                kept_audio(disc, 8, "Dolby Digital 2.0", false, false),
            ],
            dropped: vec![],
            reference: Some(1),
            verdict_reference: None,
            notes: vec![commentary.clone()],
            reviews: vec![],
            confidence: 0.95,
            description_alignment: None,
            menu: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            doubted_by_menu: false,
        };
        let subtitles = SubtitleDecision {
            kept: vec![kept_subtitle(9, 1224), kept_subtitle(33, 1410)],
            dropped: vec![(10, SubtitleDrop::DerivedForcedOnlyEmpty), (11, SubtitleDrop::OtherLanguage)],
            set_aside: vec![],
            full: vec![9, 33],
            groups: vec![vec![9], vec![33]],
            dialogue_group: Some(0),
            dialogue_pick: None,
            pairs: vec![],
            case: SubtitleCase::Ambiguous,
            confidence: 0.60,
            notes: vec![],
            reviews: vec![ReviewReason::SubtitleAmbiguous],
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            called_commentary: Vec::new(),
        };
        let answers = crate::keep::Answers::before_choices(&Settings::default());
        let scanned = disc.title(SCAN_TITLE).unwrap();
        let layout = layout(scanned, &wanted_languages(Some("en")), &audio, &subtitles, &answers);
        FileDecision {
            title_key: KEY.to_string(),
            audio,
            subtitles,
            layout,
            resolution: Some("2160p".to_string()),
            edition: None,
            path: Some(NamedPath {
                root: "M:/Movies".to_string(),
                components: vec!["F (2000)".to_string(), "F (2000) - 2160p.mkv".to_string()],
                path: FINAL.to_string(),
            }),
            copy: None,
            unlisted: None,
            misnumbered: None,
            off_length: None,
            short: None,
            missing: Vec::new(),
            confidences: Confidences { identity: 0.90, title: 0.98, track: 0.60 },
            reviews: vec![ReviewReason::SubtitleAmbiguous],
            notes: vec![commentary],
            read_errors: vec![],
            disposition: Disposition::NeedsReview,
        }
    }

    fn plan(disc: &Disc) -> Plan {
        let title = disc.title(SCAN_TITLE).unwrap();
        Plan {
            identity: Identity {
                step: IdentityStep::TmdbOne,
                confidence: 0.90,
                tmdb: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }),
                title: Some("F".to_string()),
                year: Some(2000),
                original_language: Some("en".to_string()),
                review: None,
                plausible: vec![],
                runtime_check: Some(true),
                lookup_pending: false,
                evidence: vec![],
            },
            kind: Kind::Movie,
            kind_source: KindSource::Discdb,
            titles: vec![PlannedTitle {
                key: KEY.to_string(),
                title: SCAN_TITLE,
                role: PlannedRole::Feature { edition: None, theatrical: true },
                seconds: title.seconds,
                size: title.size,
                source_file: title.source_file.clone(),
                suggested: false,
                remembered: false,
            }],
            mode: Mode::Direct,
            identity_confidence: 0.90,
            title_confidence: 0.98,
            reviews: vec![],
            notes: vec![],
            versions_left_out: vec![],
            disc_number: None,
            wanted: wanted_languages(Some("en")),
            session: None,
            evidence: PlanEvidence {
                name: None,
                candidates: vec![SCAN_TITLE],
                groups: vec![],
                rivals: vec![],
                title_rule: Some(TitleRule::Database),
                labels: vec![],
                discdb_matches: vec![],
                runtime: RuntimeFacts::default(),
                sentences: vec![],
                kind_lookup_pending: false,
                kind_match_fit: false,
            },
        }
    }

    /// A job held at the disposition gate with the fixture's one title decided.
    pub(crate) fn record(disc: &Disc) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "job-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "drive-0".to_string(),
            created_unix: 1_800_000_000,
            updated_unix: 1_800_000_900,
            state: State::NeedsReview { held: Held::DispositionGate },
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: Some(plan(disc)),
            titles: vec![TitleRecord {
                key: KEY.to_string(),
                scan_title: SCAN_TITLE,
                rip_index: Some(0),
                attempts: 1,
                verified: true,
                verify_failures: 0,
                read_errors: vec![],
                rip_reviews: vec![],
                decision: Some(decision(disc)),
                filed: None,
                in_library: None,
                rip_started_ms: None,
                copy_index: None,
                read_failures: 0,
                left_out: None,
            }],
            filed_unix: None,
            collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    /// The fixture's title decision, to change a test's reasons.
    pub(crate) fn decided(record: &mut JobRecord) -> &mut FileDecision {
        record.titles[0].decision.as_mut().unwrap()
    }

    /// Settings with both library folders, so that no sheet says one is missing and a show's names its files.
    fn library_folders() -> Settings {
        let folder = |path: &str| Some(path.to_string());
        Settings { movies_root: folder("M:/Movies"), tv_root: folder("T:/Shows"), ..Settings::default() }
    }

    /// `doc_or_refusal`'s document, or the refusal's sentence alone.
    fn doc_with(record: &JobRecord, disc: &Disc, all: bool, collisions: &BTreeMap<String, String>) -> Result<ReviewDoc, String> {
        doc_or_refusal(record, disc, all, collisions).map_err(|refusal| refusal.message)
    }

    /// The document of `record` with no staged file, no subtitle lines and the given collisions.
    fn doc_or_refusal(
        record: &JobRecord,
        disc: &Disc,
        all: bool,
        collisions: &BTreeMap<String, String>,
    ) -> Result<ReviewDoc, Refusal> {
        let staged = BTreeMap::from([(KEY.to_string(), "S:/staging/job-1/title_t00.mkv".to_string())]);
        let lines = BTreeMap::from([((KEY.to_string(), 9), vec!["Where are you going?".to_string(), "Wait.".to_string()])]);
        let unread = BTreeMap::from([((KEY.to_string(), 33), "the time cap was reached".to_string())]);
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines: &lines,
            unread: &unread,
            collisions,
            nothing_at: &BTreeSet::new(),
            all,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
    }

    /// The document of `record` as `doc_with` builds it, with what the engine found of its rip.
    pub(crate) fn doc_with_rip(record: &JobRecord, disc: &Disc, rip: RipCheck<'_>) -> ReviewDoc {
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &none,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all: false,
            rip,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap()
    }

    pub(crate) fn sheet(record: &JobRecord, disc: &Disc, all: bool) -> ReviewDoc {
        doc_with(record, disc, all, &BTreeMap::new()).unwrap()
    }

    /// `doc` without the facts and the tracks, as every document was before them (the review page's answers, task 4).
    fn without_facts(mut doc: ReviewDoc) -> ReviewDoc {
        doc.points.iter_mut().for_each(|point| point.facts.clear());
        doc.titles.iter_mut().for_each(|title| title.tracks.clear());
        ReviewDoc { not_changeable: None, ..doc }
    }

    /// `doc` as the recorded documents have it, which are also from before a sheet said what it was made for.
    fn as_recorded(doc: ReviewDoc) -> ReviewDoc {
        ReviewDoc { built_for: None, ..without_facts(doc) }
    }

    fn item<'a>(doc: &'a ReviewDoc, id: &str) -> &'a Item {
        doc.titles.iter().flat_map(|title| &title.items).find(|item| item.id == id).unwrap()
    }

    fn audio_point(doc: &ReviewDoc) -> &Point {
        doc.points.iter().find(|point| point.kind == PointKind::Audio).unwrap()
    }

    fn words(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect()
    }

    // Most tests here pin a refusal's sentence, so the next five give it alone. Its code and its place are
    // `each_refusal_has_its_code_and_place`'s.

    fn answers_of(doc: &ReviewDoc, words: &[(String, String)]) -> Result<Answers, String> {
        super::answers_of(doc, words).map_err(|refusal| refusal.message)
    }

    fn answers_given(
        doc: &ReviewDoc,
        words: &[(String, String)],
        by_enter: &BTreeSet<String>,
    ) -> Result<Answers, String> {
        super::answers_given(doc, words, by_enter).map_err(|refusal| refusal.message)
    }

    fn check(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), String> {
        super::check(doc, overrides).map_err(|refusal| refusal.message)
    }

    fn check_after(doc: &ReviewDoc, earlier: &Overrides, overrides: &Overrides) -> Result<(), String> {
        super::check_after(doc, earlier, overrides).map_err(|refusal| refusal.message)
    }

    fn check_folder_word(word: &str) -> Result<(), String> {
        super::check_folder_word(word).map_err(|refusal| refusal.message)
    }

    /// RF-R6: what is wrong and where, beside today's sentence, for each refusal of a movie's sheet, of the sheet of a
    /// movie held after its copy and of a job with no sheet. A show's sheet has its own in `review_tv`.
    #[test]
    fn each_refusal_has_its_code_and_place() {
        let said = |doc: &ReviewDoc, id: &str, word: &str| super::answers_of(doc, &words(&[(id, word)])).unwrap_err();
        let given = |doc: &ReviewDoc, overrides: Overrides| super::check(doc, &overrides).unwrap_err();
        let titles = |doc: &ReviewDoc, entries: &[(u32, TitleRole)]| {
            let entries = entries.iter().map(|(title, role)| entry(*title, role.clone())).collect();
            super::check(doc, &roles(entries)).unwrap_err()
        };
        let sound = |stream: u32, action: AudioOverride| AudioTrackOverride { title: SCAN_TITLE, stream, action };
        let drops = |streams: &[u32]| Overrides {
            audio: streams.iter().map(|stream| sound(*stream, AudioOverride::Drop)).collect(),
            ..Overrides::default()
        };
        let default = |stream: u32| sound(stream, AudioOverride::Keep { order: Some(0), default: true });
        let subtitle = |title: u32| SubtitleTrackOverride { title, stream: 9, action: SubtitleOverride::Drop };
        let subtitles = |entries: &[u32]| Overrides {
            subtitles: entries.iter().map(|title| subtitle(*title)).collect(),
            ..Overrides::default()
        };
        let at_path = |times: usize| Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }; times],
            ..Overrides::default()
        };
        let named = |kind: TmdbKind| {
            Overrides { identity: Some(TmdbIdentity { kind, id: 900002 }), ..Overrides::default() }
        };
        let (film, ignored) = (TitleRole::Feature, TitleRole::Ignored);
        let episode = TitleRole::Episodes { season: 1, episodes: vec![2] };

        // A job that rips, and one without a plan.
        let disc = film_disc();
        let mut ripping = record(&disc);
        ripping.state = State::Ripping;
        let unplanned = JobRecord { plan: None, ..record(&disc) };
        let no_sheet = |job: &JobRecord| doc_or_refusal(job, &disc, false, &BTreeMap::new()).unwrap_err();
        // One movie: with a file at its path; with an extra that the sheet only counts; with one folder in the library;
        // of a job with the answers on what to keep, where a sound track can be a special one; and one whose title
        // stands as an episode.
        let one = sheet(&record(&disc), &disc, true);
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        let colliding = sheet(&colliding, &disc, false);
        let extras = vec![CountedExtra { key: "t02-00804".to_string(), scan_title: 4 }];
        let with_extra = ReviewDoc { extras, ..one.clone() };
        let new = "F (2000)".to_string();
        let none_found = DocFolder { found: vec![], gone: None, using: None, new, another: false };
        let with_folder = ReviewDoc { folder: Some(none_found), ..one.clone() };
        let chosen = ReviewDoc { with_choices: true, ..one.clone() };
        let mut special = chosen.clone();
        special.titles[0].sound_not_listed = true;
        for item in special.titles[0].items.iter_mut().filter(|item| item.stream == Some(8)) {
            item.special = true;
        }
        let standing_as_episode = |doc: &ReviewDoc, title: usize| {
            let mut doc = doc.clone();
            doc.titles[title].items[0].stands = "episode".to_string();
            doc
        };
        let listed = identity_sheet(&disc);
        // Two movies, and three titles held after their copy, which lacks the third.
        let two = rival_sheet(&rival_disc());
        let copied = copy_disc();
        let mut held = copy_hold(&copied);
        held.titles[2].copy_index = None;
        let copy = copy_doc(&held, &copied);
        // Two titles, the second an extra that was left out.
        let rivals_disc = rival_disc();
        let mut left_out = rivals(&rivals_disc);
        left_out.titles[1].left_out = Some("it could not be read".to_string());
        let left_out = sheet(&left_out, &rivals_disc, false);
        let copy_tracks = "job job-1 is held after its copy: its tracks are answered once its titles are extracted";
        let one_file = "titles 2 and 5 are given the same role and name, so both would be one file";
        let an_extra = "title 4 is an extra and takes no answer here";
        let no_season = "no item \"season\" on this sheet";
        let nameless = "title 5's cut needs a name of 1 to 32 characters";
        let not_ripped =
            "the answers name title 7, which this job did not rip: to file it, rip the disc again (rip-again)";

        assert_refusals(vec![
            (no_sheet(&ripping), "job job-1 is Ripping: there is nothing to review", RefusalCode::NotWaiting, None),
            (no_sheet(&unplanned), "job job-1 has no plan: there is nothing to review", RefusalCode::NotWaiting, None),
            (
                said(&listed, IDENTITY_ID, "film 9"),
                "\"film 9\" is not an answer for identity (a number of the list, or \"movie\" or \"tv\" and a TMDb ID)",
                RefusalCode::NotAnIdentity,
                Some("identity"),
            ),
            (
                said(&listed, IDENTITY_ID, "6"),
                "6 is not a number of the list (it has 5)",
                RefusalCode::NotAnIdentity,
                Some("identity"),
            ),
            (
                said(&one, IDENTITY_ID, "1"),
                "1 is not a number of the list (it is empty)",
                RefusalCode::NotAnIdentity,
                Some("identity"),
            ),
            (
                said(&one, "t00-00801 sub 11", "drop"),
                "no item \"t00-00801 sub 11\" on this sheet",
                RefusalCode::NotOnSheet,
                Some("t00-00801 sub 11"),
            ),
            (said(&one, SEASON_ID, "1"), no_season, RefusalCode::NotOnSheet, Some("season")),
            (
                given(&one, Overrides { season: Some(1), ..Overrides::default() }),
                no_season,
                RefusalCode::NotOnSheet,
                Some("season"),
            ),
            // The answer names a path, and the sheet has no item for it: there is no ID to give.
            (
                given(&one, at_path(1)),
                "no collision with \"M:/Movies/F (2000)/F (2000) - 2160p.mkv\" on this sheet",
                RefusalCode::NotOnSheet,
                None,
            ),
            (
                said(&one, "t00-00801 sub 9", "louder"),
                "\"louder\" is not an answer for t00-00801 sub 9 (regular, sdh, forced, commentary, drop)",
                RefusalCode::NotAChoice,
                Some("t00-00801 sub 9"),
            ),
            (said(&with_extra, "t02-00804 sub 3", "drop"), an_extra, RefusalCode::NotAChoice, Some("t02-00804 sub 3")),
            (
                titles(&with_extra, &[(SCAN_TITLE, film.clone()), (4, ignored.clone())]),
                an_extra,
                RefusalCode::NotAChoice,
                Some("t02-00804 title"),
            ),
            (
                given(&one, drops(&[1, 1])),
                "the answers name t00-00801 audio 1 twice",
                RefusalCode::Twice,
                Some("t00-00801 audio 1"),
            ),
            (
                given(&one, subtitles(&[SCAN_TITLE, SCAN_TITLE])),
                "the answers name t00-00801 sub 9 twice",
                RefusalCode::Twice,
                Some("t00-00801 sub 9"),
            ),
            (
                given(&colliding, at_path(2)),
                "the answers name t00-00801 collision twice",
                RefusalCode::Twice,
                Some("t00-00801 collision"),
            ),
            (
                titles(&one, &[(SCAN_TITLE, film.clone()), (SCAN_TITLE, ignored.clone())]),
                "the answers name t00-00801 title twice",
                RefusalCode::Twice,
                Some(FIRST_ID),
            ),
            (
                said(&with_folder, FOLDER_ID, "third"),
                "\"third\" is not an answer for folder (a number from the list, or new)",
                RefusalCode::FolderNotInList,
                Some("folder"),
            ),
            (
                super::check_folder_word("0").unwrap_err(),
                "\"0\" is not an answer for folder (a number from the list, or new)",
                RefusalCode::FolderNotInList,
                Some("folder"),
            ),
            (
                said(&with_folder, FOLDER_ID, "9"),
                "there is no folder 9 on this sheet: answer with new",
                RefusalCode::FolderNotInList,
                Some("folder"),
            ),
            (said(&two, SECOND_ID, "cut"), nameless, RefusalCode::VersionNeedsName, Some(SECOND_ID)),
            (
                titles(&two, &[(SCAN_TITLE, film.clone()), (SECOND, cut("///"))]),
                nameless,
                RefusalCode::VersionNeedsName,
                Some(SECOND_ID),
            ),
            (
                titles(&two, &[(SECOND, film.clone()), (SCAN_TITLE, film.clone())]),
                one_file,
                RefusalCode::SameName,
                Some(RIVAL),
            ),
            (
                titles(&two, &[(SCAN_TITLE, ignored.clone()), (SECOND, ignored.clone())]),
                "the answers leave no title to file: at least one title must be the movie or a named cut",
                RefusalCode::NothingKept,
                None,
            ),
            (
                titles(&copy, &[(SECOND, ignored.clone())]),
                "the answers leave no title to extract: give at least one title a role, or discard the job",
                RefusalCode::NothingKept,
                None,
            ),
            (
                given(&copy, Overrides::default()),
                "job job-1 is held after its copy: say which titles to extract (review job-1)",
                RefusalCode::NothingKept,
                None,
            ),
            (
                titles(&two, &[(SECOND, film.clone())]),
                "the answers do not say what title 2 (t00-00801) is: once one title has a role, every title needs one",
                RefusalCode::NeedsAnAnswer,
                Some(KEY),
            ),
            (
                said(&standing_as_episode(&two, 1), FIRST_ID, "not_wanted"),
                "the answers do not say what title 5 (t01-00805) is: once one title has a role, every title needs one",
                RefusalCode::NeedsAnAnswer,
                Some(RIVAL),
            ),
            // The sheet does not show the title, so its key is not known here.
            (titles(&one, &[(7, film.clone())]), not_ripped, RefusalCode::NotCopied, None),
            (
                titles(&copy, &[(4, film.clone())]),
                "the answers name title 4, which this sheet does not offer",
                RefusalCode::NotCopied,
                None,
            ),
            (
                titles(&copy, &[(THIRD, film.clone())]),
                "title 7 is not in the copy's scan, so it cannot be extracted",
                RefusalCode::NotCopied,
                Some("t02-00807"),
            ),
            (
                said(&left_out, SECOND_ID, "feature"),
                "title 5 was not copied from the disc: it could not be read. Rip the disc again to have it.",
                RefusalCode::NotCopied,
                Some(RIVAL),
            ),
            (
                given(&chosen, drops(&[1, 8])),
                "title t00-00801 would have no sound. Keep at least one of its sound tracks.",
                RefusalCode::NoSound,
                Some(KEY),
            ),
            (
                given(&special, drops(&[1])),
                "title t00-00801 would have only a commentary or another special track, not the movie's own sound. \
                 Answer \"keep\" on that track to use it all the same, or keep another one. To see its sound tracks in \
                 other languages too: lazymkvctl review job-1 --all",
                RefusalCode::NoSound,
                Some(KEY),
            ),
            (
                given(&one, Overrides { audio: vec![default(1), default(8)], ..Overrides::default() }),
                "the answers make both t00-00801 audio 1 and t00-00801 audio 8 the default; a title has one default \
                 track",
                RefusalCode::TwoFirst,
                Some("t00-00801 audio 8"),
            ),
            (
                given(&standing_as_episode(&one, 0), Overrides::default()),
                "job job-1 has no title that is the movie yet. Answer the titles with: lazymkvctl review job-1",
                RefusalCode::NoMovieYet,
                None,
            ),
            (given(&copy, drops(&[1])), copy_tracks, RefusalCode::TracksLater, Some("t00-00801 audio 1")),
            (given(&copy, subtitles(&[SECOND])), copy_tracks, RefusalCode::TracksLater, Some("t01-00805 sub 9")),
            (given(&copy, at_path(1)), copy_tracks, RefusalCode::TracksLater, None),
            (
                titles(&two, &[(SCAN_TITLE, film.clone()), (SECOND, episode.clone())]),
                "job job-1: the answers mix movie roles and episodes. A disc is filed as a movie or as a show.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
            (
                titles(&two, &[(SCAN_TITLE, ignored), (SECOND, episode)]),
                "job job-1: a movie's titles take movie roles, not episode numbers.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
            (
                given(&two, named(TmdbKind::Tv)),
                "job job-1: a show's titles take episode numbers, not movie roles.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
            (
                given(&tv_sheet(&disc), named(TmdbKind::Movie)),
                "job job-1: a movie's titles take movie roles, not episode numbers.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
        ]);
    }

    #[test]
    fn the_format_is_v3() {
        assert_eq!(DOC_FORMAT, "lazymkv review document v3");
    }

    /// A film's document is as v2 made it but for its `format`: the film goldens of this module pin its text, and its
    /// JSON gains no key but `built_for`, `facts` and `tracks`, which the review page needs of every document (every
    /// other new field is left out when empty).
    #[test]
    fn a_film_document_is_as_before_but_for_its_format() {
        let disc = film_disc();
        let mut filed = record(&disc);
        (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
        let rival = rival_disc();
        let found = search_of(&[(TmdbKind::Movie, 1, "F", "2000-01-01"), (TmdbKind::Tv, 900002, "F", "2001-01-01")]);
        let docs = [
            sheet(&record(&disc), &disc, false),
            sheet(&record(&disc), &disc, true),
            sheet(&filed, &disc, false),
            built(&unknown(&disc), &disc, false, &BTreeMap::new(), Some(&found)),
            built(&rivals(&rival), &rival, false, &BTreeMap::new(), None),
        ];
        let doc_keys = [
            "format", "job", "held", "since_unix", "identity", "reasons", "notes", "points", "titles", "cannot_refile",
            "built_for",
        ];
        let identity_keys = ["step", "confidence", "title", "year", "tmdb", "candidates", "searched"];
        let point_keys = ["kind", "reasons", "title_key", "sentence", "answerable", "items", "facts"];
        let title_keys = [
            "key", "scan_title", "seconds", "chapters", "bytes", "staged_path", "final_path", "role", "items", "tracks",
        ];
        let keys = |value: &serde_json::Value| -> Vec<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        let within = |value: &serde_json::Value, allowed: &[&str]| {
            keys(value).iter().all(|key| allowed.contains(&key.as_str()))
        };
        for doc in docs {
            let saved = serde_json::to_value(&doc).unwrap();
            assert_eq!(saved["format"], "lazymkv review document v3");
            assert!(within(&saved, &doc_keys), "{:?}", keys(&saved));
            assert!(within(&saved["identity"], &identity_keys), "{:?}", keys(&saved["identity"]));
            for candidate in saved["identity"]["candidates"].as_array().unwrap() {
                assert!(within(candidate, &["kind", "id", "title", "year"]), "{candidate}");
            }
            for point in saved["points"].as_array().unwrap() {
                assert!(within(point, &point_keys), "{point}");
            }
            for title in saved["titles"].as_array().unwrap() {
                assert!(within(title, &title_keys), "{title}");
            }
        }
    }

    #[test]
    fn a_held_job_has_one_point_per_reason_in_the_table_order() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, false);
        assert_eq!(doc.format, DOC_FORMAT);
        assert_eq!((doc.job.as_str(), doc.held, doc.since_unix), ("job-1", HeldAs::Gate, 1_800_000_900));
        assert_eq!(doc.reasons, vec![ReviewReason::SubtitleAmbiguous]);
        assert_eq!(
            doc.identity,
            DocIdentity {
                step: "tmdb_one".to_string(),
                confidence: 0.90,
                title: Some("F".to_string()),
                year: Some(2000),
                tmdb: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }),
                candidates: vec![],
                searched: false,
                default: None,
                label_unanswered: None,
                short: None,
            }
        );
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!(point.kind, PointKind::Subtitles);
        assert_eq!(point.reasons, vec![ReviewReason::SubtitleAmbiguous]);
        assert_eq!(point.title_key.as_deref(), Some(KEY));
        assert_eq!(point.items, vec!["t00-00801 sub 9", "t00-00801 sub 33"]);
        assert!(point.answerable);
        assert_eq!(
            point.sentence,
            "Subtitles: two full English tracks that do not match each other. lazymkv cannot tell which one carries the \
             movie's dialogue."
        );
        let title = &doc.titles[0];
        assert_eq!((title.key.as_str(), title.scan_title), (KEY, SCAN_TITLE));
        assert_eq!((title.seconds, title.chapters, title.bytes), (Some(7122), Some(24), Some(40_000_000_000)));
        assert_eq!(title.staged_path.as_deref(), Some("S:/staging/job-1/title_t00.mkv"));
        assert_eq!(title.final_path.as_deref(), Some(FINAL));
        let nine = item(&doc, "t00-00801 sub 9");
        assert_eq!((nine.kind, nine.title, nine.stream), (ItemKind::Subtitle, SCAN_TITLE, Some(9)));
        assert_eq!(nine.describe, "English  1,224 lines");
        assert_eq!(nine.stands, "regular");
        assert_eq!(nine.answers, vec!["regular", "sdh", "forced", "commentary", "drop"]);
        let kinds = |item: &Item| item.evidence.iter().map(|e| e.kind.clone()).collect::<Vec<String>>();
        assert_eq!(kinds(nine), vec!["verdict", "events", "lines", "lines"]);
        assert_eq!(nine.evidence[2].text, "Where are you going?");
        assert_eq!(kinds(item(&doc, "t00-00801 sub 33")), vec!["verdict", "events", "unread"]);
    }

    #[test]
    fn tracks_dropped_for_their_language_or_as_derived_are_never_items() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, true);
        let ids: Vec<&str> = doc.titles.iter().flat_map(|title| &title.items).map(|item| item.id.as_str()).collect();
        assert!(!ids.iter().any(|id| id.ends_with("sub 10") || id.ends_with("sub 11")), "{ids:?}");
        assert!(doc.points.iter().flat_map(|point| &point.items).all(|id| !id.ends_with("sub 10") && !id.ends_with("sub 11")));
        // A track dropped for a reason the owner can overrule is an item, standing as dropped.
        let mut overrulable = record(&disc);
        decided(&mut overrulable).subtitles.dropped[0].1 = SubtitleDrop::OutsideDialogueGroup;
        let doc = sheet(&overrulable, &disc, false);
        let ten = item(&doc, "t00-00801 sub 10");
        assert_eq!((ten.stands.as_str(), ten.describe.as_str()), ("drop", "English"));
        assert_eq!(doc.points[0].items, vec!["t00-00801 sub 9", "t00-00801 sub 10", "t00-00801 sub 33"]);
    }

    /// Ruling T32-E25 (amending T32-R2): on a title held for no_wanted_audio every track dropped as unwanted_language
    /// is an item, standing as dropped and offering keep and default, so the point can be answered; without that
    /// reason such a track is still no item.
    #[test]
    fn a_title_with_no_wanted_audio_offers_every_track() {
        let disc = film_disc();
        let mut none_wanted = record(&disc);
        let decision = decided(&mut none_wanted);
        decision.audio.kept.clear();
        decision.audio.dropped = vec![(1, AudioDrop::UnwantedLanguage), (8, AudioDrop::UnwantedLanguage)];
        decision.audio.reviews = vec![ReviewReason::NoWantedAudio];
        decision.reviews = vec![ReviewReason::NoWantedAudio];
        let doc = sheet(&none_wanted, &disc, false);
        let audio: Vec<&Point> = doc.points.iter().filter(|point| point.kind == PointKind::Audio).collect();
        assert_eq!(audio.len(), 1, "{:?}", doc.points);
        assert_eq!(audio[0].reasons, vec![ReviewReason::NoWantedAudio]);
        assert_eq!(audio[0].items, vec!["t00-00801 audio 1", "t00-00801 audio 8"]);
        assert!(audio[0].answerable);
        for id in ["t00-00801 audio 1", "t00-00801 audio 8"] {
            let track = item(&doc, id);
            assert_eq!(track.stands, "drop", "{id}");
            assert!(track.answers.iter().any(|answer| answer == "keep"), "{:?}", track.answers);
            assert!(track.answers.iter().any(|answer| answer == "default"), "{:?}", track.answers);
        }
        // Without no_wanted_audio, T32-R2 stands: a track dropped for its language is no item.
        let mut one_unwanted = record(&disc);
        decided(&mut one_unwanted).audio.kept.truncate(1);
        decided(&mut one_unwanted).audio.dropped = vec![(8, AudioDrop::UnwantedLanguage)];
        let doc = sheet(&one_unwanted, &disc, true);
        assert!(doc.titles[0].items.iter().all(|track| track.id != "t00-00801 audio 8"), "{:?}", doc.titles[0].items);
    }

    #[test]
    fn all_adds_an_audio_point_with_every_item() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, true);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Identity, PointKind::Titles, PointKind::Audio, PointKind::Subtitles]);
        let audio = &doc.points[2];
        assert_eq!(audio.items, vec!["t00-00801 audio 1", "t00-00801 audio 8"]);
        assert!(audio.reasons.is_empty() && audio.answerable);
        let one = item(&doc, "t00-00801 audio 1");
        assert_eq!(one.stands, "default");
        assert_eq!(one.describe, "English  TrueHD Atmos 7.1");
        assert_eq!(one.order_if_kept, Some(0));
        assert_eq!(one.answers, vec!["keep", "default", "commentary", "drop"]);
        let eight = item(&doc, "t00-00801 audio 8");
        assert_eq!(eight.stands, "keep");
        assert_eq!(eight.order_if_kept, Some(1));
        assert!(eight.evidence.iter().any(|e| e.kind == "note" && e.text == "track 8 may be a commentary"), "{:?}", eight.evidence);
        assert!(!one.evidence.iter().any(|e| e.kind == "note"));
    }

    #[test]
    fn a_filed_job_shows_every_title_with_both_points() {
        let disc = film_disc();
        let mut filed = record(&disc);
        filed.state = State::Filed;
        filed.filed_unix = Some(1_800_001_000);
        let doc = sheet(&filed, &disc, false);
        assert_eq!((doc.held, doc.since_unix), (HeldAs::Filed, 1_800_001_000));
        let kinds = vec![PointKind::Identity, PointKind::Titles, PointKind::Audio, PointKind::Subtitles];
        assert_eq!(doc.points.iter().map(|point| point.kind).collect::<Vec<_>>(), kinds);
    }

    #[test]
    fn a_filed_job_that_was_approved_with_a_reason_has_no_open_point() {
        let disc = film_disc();
        let mut filed = filed_record(&disc);
        filed.titles[0].rip_reviews = vec![ReviewReason::ReadErrors];
        decided(&mut filed).reviews = vec![ReviewReason::SubtitleAmbiguous];
        let doc = sheet(&filed, &disc, false);
        // The record's reasons stay on the document: the engine's approval and re-filing read them.
        assert_eq!(doc.reasons, vec![ReviewReason::SubtitleAmbiguous, ReviewReason::ReadErrors]);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Identity, PointKind::Titles, PointKind::Audio, PointKind::Subtitles]);
        for point in &doc.points {
            assert!(point.reasons.is_empty(), "{point:?}");
            let not_open = match point.kind {
                PointKind::Identity => IDENTITY_NOT_OPEN,
                PointKind::Titles => TITLES_NOT_OPEN,
                _ => NOTHING_OPEN,
            };
            assert!(point.sentence.ends_with(not_open), "{point:?}");
        }
        let text = render(&doc);
        assert!(text.starts_with("Filed on 15 Jan. Identified by TMDb (0.90). Nothing is open.\n"), "{text}");
    }

    /// A filed job's identity point is always shown (phase 3 pull request 4, Task 5), and its reason opens nothing.
    #[test]
    fn a_filed_job_with_a_job_reason_shows_its_identity_point_not_open() {
        let disc = film_disc();
        let mut filed = filed_record(&disc);
        filed.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityUnknown];
        decided(&mut filed).reviews = vec![ReviewReason::IdentityUnknown];
        let doc = sheet(&filed, &disc, false);
        let identity = doc.points.iter().find(|point| point.kind == PointKind::Identity).unwrap();
        assert_eq!(identity.sentence, format!("Which movie: {IDENTITY_NOT_OPEN}"));
        assert!(doc.points.iter().all(|point| point.reasons.is_empty()), "{:?}", doc.points);
        assert_eq!(doc.reasons, vec![ReviewReason::IdentityUnknown]);
        assert!(render(&doc).contains(" Nothing is open.\n"));
    }

    #[test]
    fn a_filed_job_whose_record_carries_a_collision_has_no_collision_item() {
        let disc = film_disc();
        let mut filed = filed_record(&disc);
        decided(&mut filed).reviews = vec![ReviewReason::PathCollision];
        assert!(decided(&mut filed).path.is_some());
        let collisions = BTreeMap::from([(FINAL.to_string(), "40000000000 bytes, 2026-11-01".to_string())]);
        let doc = doc_with(&filed, &disc, false, &collisions).unwrap();
        assert_eq!(doc.reasons, vec![ReviewReason::PathCollision]);
        assert!(doc.titles.iter().flat_map(|title| &title.items).all(|item| item.kind != ItemKind::Collision));
        assert!(doc.points.iter().all(|point| point.kind != PointKind::Collision), "{:?}", doc.points);
        assert!(doc.points.iter().all(|point| point.reasons.is_empty()), "{:?}", doc.points);
        // The same record held still has its collision item.
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let doc = doc_with(&held, &disc, false, &collisions).unwrap();
        assert!(doc.titles.iter().flat_map(|title| &title.items).any(|item| item.kind == ItemKind::Collision));
    }

    /// What a sheet of `record` is built from, with the TMDb record `film` and the look `folder`.
    fn filed_as<'a>(
        record: &'a JobRecord,
        disc: &'a Disc,
        film: Option<&'a TmdbRecord>,
        folder: Option<&'a WorkFolder>,
        settings: &'a Settings,
    ) -> DocInputs<'a> {
        DocInputs { tmdb: film, folder, settings, ..inputs_of(record, disc) }
    }

    /// What Decide decides for the one title of the job of `inputs` with a file at its plain path, `taken` copy numbers
    /// in use after it, and the answers `overrides`.
    fn decided_beside_a_file(inputs: &DocInputs<'_>, taken: u32, overrides: Option<&Overrides>) -> FileDecision {
        let plan = inputs.record.plan.as_ref().unwrap();
        let library = LibraryFacts { path_collision: true, copy_labels_taken: taken, ..LibraryFacts::default() };
        decide(&DecisionInputs {
            plan,
            disc: inputs.disc,
            planned: &plan.titles[0],
            title: inputs.disc.title(SCAN_TITLE).unwrap(),
            audio: AudioFacts::default(),
            subtitles: SubtitleFacts::default(),
            record: inputs.tmdb,
            library: &library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides,
            remembered_differs: false,
            missing: Vec::new(),
            folder: inputs.folder,
            settings: inputs.settings,
        })
        .unwrap()
    }

    /// RF-R12: the name that the sheet gives the second file is the one that Decide gives it, in each style, for a
    /// movie, a version of it and an episode, in the namer's own folder and in one of the library.
    #[test]
    fn a_second_file_is_named_as_decide_names_it() {
        let disc = film_disc();
        let feature = |edition: Option<&str>| {
            PlannedRole::Feature { edition: edition.map(str::to_string), theatrical: edition.is_none() }
        };
        let name = Some("The Late Tram".to_string());
        let episode = PlannedRole::Episode(crate::plan::tv::Episode { season: Some(1), episodes: vec![2], name });
        let of_a_movie = (TmdbKind::Movie, "Seven Quiet Kettles");
        for (role, (kind, title)) in [
            (feature(None), of_a_movie),
            (feature(Some("Director's Cut")), of_a_movie),
            (episode, (TmdbKind::Tv, "Marmalade Station")),
        ] {
            let identity = TmdbIdentity { kind, id: 900001 };
            let film = TmdbRecord {
                identity,
                title: title.to_string(),
                original_title: title.to_string(),
                year: Some(2004),
                original_language: Some("en".to_string()),
                runtime: None,
                imdb_id: None,
                tvdb_id: None,
                seasons: Vec::new(),
            };
            let by_hand = WorkFolder {
                format: crate::folders::WORK_FOLDER_FORMAT.to_string(),
                identity,
                using: Some("Put here by hand".to_string()),
                how: None,
                found: Vec::new(),
                gone: None,
                open: false,
                seasons: BTreeMap::new(),
            };
            let mut held = record(&disc);
            let plan = held.plan.as_mut().unwrap();
            plan.identity.tmdb = Some(identity);
            plan.titles[0].role = role;
            let folders = [None, Some(&by_hand)];
            let cases = EditionStyle::ALL.into_iter().flat_map(|style| folders.map(|folder| (style, folder)));
            for (style, folder) in cases {
                let settings = Settings { edition_style: style, ..library_folders() };
                let decide_it = |taken: u32, overrides: Option<&Overrides>| {
                    decided_beside_a_file(&filed_as(&held, &disc, Some(&film), folder, &settings), taken, overrides)
                };
                let second = |job: &JobRecord, film: Option<&TmdbRecord>, folder: Option<&WorkFolder>, n: u32| {
                    path_as_copy(&filed_as(job, &disc, film, folder, &settings), KEY, n)
                };
                let decision = decide_it(0, None);
                let plain = decision.path.clone().unwrap().path;
                let overrides = Overrides {
                    collision: vec![CollisionAnswer { path: plain.clone(), action: Collision::KeepBoth, file: None }],
                    ..Overrides::default()
                };
                let with = |decision: FileDecision| {
                    let mut job = held.clone();
                    job.titles[0].decision = Some(decision);
                    job
                };
                let once = with(decision);
                let again = with(decide_it(5, Some(&overrides)));
                for n in [KEEP_BOTH_COPY, 3, COPY_LABEL_MAX] {
                    let both = decide_it(n - KEEP_BOTH_COPY, Some(&overrides));
                    assert_eq!(both.copy, Some(n));
                    let named = both.path.map(|named| named.path);
                    assert_ne!(named.as_ref(), Some(&plain));
                    assert_eq!(second(&once, Some(&film), folder, n), named, "{style:?} {folder:?}");
                    // A job that keeps both already, and finds a file at that name too.
                    assert_eq!(second(&again, Some(&film), folder, n), named, "{style:?} {folder:?}");
                }
                // No path, no name; nor is one said that the job would not take.
                let mut pathless = once.clone();
                decided(&mut pathless).path = None;
                let renamed = TmdbRecord { title: "Eight Quiet Kettles".to_string(), ..film.clone() };
                let another = if folder.is_some() { None } else { Some(&by_hand) };
                for name in [
                    second(&pathless, Some(&film), folder, 2),
                    second(&once, None, folder, 2),
                    second(&once, Some(&renamed), None, 2),
                    second(&once, Some(&film), another, 2),
                    path_as_copy(&filed_as(&once, &disc, Some(&film), folder, &settings), "t09-00809", 2),
                ] {
                    assert_eq!(name, None, "{style:?} {folder:?}");
                }
            }
        }
    }

    /// The four keys that only the engine fills are left out of what `document` gives, also on a collision item, and a
    /// document from before them is read.
    #[test]
    fn what_only_the_engine_knows_is_left_out_of_a_built_document() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let doc = sheet(&held, &disc, false);
        let text = serde_json::to_string(&doc).unwrap();
        for key in ["second_path", "file", "aside_until_unix", "place"] {
            assert!(!text.contains(&format!("\"{key}\":")), "{key}");
        }
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
        let id = format!("{KEY} collision");
        let mut filled = ReviewDoc { aside_until_unix: Some(7), ..doc };
        let item = filled.titles.iter_mut().flat_map(|title| &mut title.items).find(|item| item.id == id).unwrap();
        item.second_path = Some("M:/Movies/F (2000)/F (2000) - 2160p 2.mkv".to_string());
        item.file = Some(FileThere { bytes: 5, modified_unix: 6 });
        let text = serde_json::to_string(&filled).unwrap();
        assert!(text.contains(r#""file":{"bytes":5,"modified_unix":6}"#), "{text}");
        assert!(text.contains(r#""aside_until_unix":7"#), "{text}");
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), filled);
    }

    #[test]
    fn a_held_job_with_the_same_reasons_is_unchanged() {
        let disc = film_disc();
        let mut held = record(&disc);
        held.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityUnknown];
        held.titles[0].rip_reviews = vec![ReviewReason::ReadErrors];
        decided(&mut held).reviews = vec![ReviewReason::IdentityUnknown, ReviewReason::SubtitleAmbiguous];
        let doc = sheet(&held, &disc, false);
        let subtitles = doc.points.iter().find(|point| point.kind == PointKind::Subtitles).unwrap();
        assert_eq!(subtitles.reasons, vec![ReviewReason::SubtitleAmbiguous]);
        assert!(doc.points.iter().any(|point| point.kind == PointKind::Identity));
        assert!(doc.points.iter().any(|point| point.kind == PointKind::Rip));
        let text = render(&doc);
        let head = text.lines().next().unwrap();
        assert!(head.ends_with(" 3 points need your answer."), "{text}");
    }

    /// The sentences of a filed job that cannot be filed again (T33-R13), as the plan lists them.
    const RIP_GONE_SINCE: &str = "This job's rip was kept until 22 Jan and is deleted, so the job cannot be filed \
                                  again. To change it, rip the disc again (rip-again).";
    const RIP_GONE: &str = "This job's rip is no longer on the staging share, so the job cannot be filed again. To \
                            change it, rip the disc again (rip-again).";
    const SHARE_SILENT: &str = "The staging share does not answer (timed out), so the job cannot be filed again now.";

    pub(crate) fn filed_record(disc: &Disc) -> JobRecord {
        let mut filed = record(disc);
        filed.state = State::Filed;
        filed.filed_unix = Some(1_800_001_000);
        filed
    }

    #[test]
    fn a_filed_job_whose_rip_is_gone_says_so_and_when() {
        let disc = film_disc();
        let filed = filed_record(&disc);
        let gone = doc_with_rip(&filed, &disc, RipCheck::Gone { kept_until_unix: Some(1_800_604_800) });
        assert_eq!(gone.cannot_refile.as_deref(), Some(RIP_GONE_SINCE));
        let gone = doc_with_rip(&filed, &disc, RipCheck::Gone { kept_until_unix: None });
        assert_eq!(gone.cannot_refile.as_deref(), Some(RIP_GONE));
        let silent = doc_with_rip(&filed, &disc, RipCheck::Unanswered("timed out"));
        assert_eq!(silent.cannot_refile.as_deref(), Some(SHARE_SILENT));
        assert_eq!(doc_with_rip(&filed, &disc, RipCheck::Kept).cannot_refile, None);
    }

    /// Sentence 1 of the failures plan (design part 9.5): a rip deleted early to make room says the day it went.
    const RIP_WENT_EARLY: &str = "This job's rip was deleted on 22 Jan to make room for another disc, so the job \
                                  cannot be filed again. To change it, rip the disc again (rip-again).";

    #[test]
    fn a_filed_job_whose_rip_went_early_says_the_day() {
        let disc = film_disc();
        let filed = filed_record(&disc);
        let early = doc_with_rip(&filed, &disc, RipCheck::DeletedEarly { on_unix: 1_800_604_800 });
        assert_eq!(early.cannot_refile.as_deref(), Some(RIP_WENT_EARLY));
        let kept = render(&doc_with_rip(&filed, &disc, RipCheck::Kept));
        let text = render(&early);
        assert_eq!(text, format!("{kept}\n{RIP_WENT_EARLY}\n"), "{text}");
        let held = record(&disc);
        assert_eq!(doc_with_rip(&held, &disc, RipCheck::DeletedEarly { on_unix: 1_800_604_800 }).cannot_refile, None);
    }

    #[test]
    fn a_held_job_never_says_it_cannot_be_filed_again() {
        let disc = film_disc();
        let held = record(&disc);
        let gone = RipCheck::Gone { kept_until_unix: Some(1_800_604_800) };
        for rip in [gone, RipCheck::Gone { kept_until_unix: None }, RipCheck::Unanswered("x")] {
            assert_eq!(doc_with_rip(&held, &disc, rip).cannot_refile, None, "{rip:?}");
        }
    }

    #[test]
    fn the_sheet_of_a_filed_job_ends_with_why_it_cannot_be_filed_again() {
        let disc = film_disc();
        let filed = filed_record(&disc);
        let kept = render(&doc_with_rip(&filed, &disc, RipCheck::Kept));
        assert!(kept.ends_with(&format!("Files as: {FINAL}\n")), "{kept}");
        for (rip, sentence) in [
            (RipCheck::Gone { kept_until_unix: Some(1_800_604_800) }, RIP_GONE_SINCE),
            (RipCheck::Gone { kept_until_unix: None }, RIP_GONE),
            (RipCheck::Unanswered("timed out"), SHARE_SILENT),
        ] {
            let text = render(&doc_with_rip(&filed, &disc, rip));
            assert_eq!(text, format!("{kept}\n{sentence}\n"), "{text}");
        }
        // A sheet with no title to file still ends with the sentence, after a blank line.
        let mut bare = doc_with_rip(&filed, &disc, RipCheck::Kept);
        bare.titles[0].final_path = None;
        bare.cannot_refile = Some(RIP_GONE.to_string());
        assert!(render(&bare).ends_with(&format!("\n\n{RIP_GONE}\n")));
    }

    #[test]
    fn a_document_without_the_key_reads_as_one_that_can_be_filed_again() {
        let disc = film_disc();
        let doc = doc_with_rip(&filed_record(&disc), &disc, RipCheck::Kept);
        let text = serde_json::to_string(&doc).unwrap();
        assert!(!text.contains("cannot_refile"), "{text}");
        let read: ReviewDoc = serde_json::from_str(&text).unwrap();
        assert_eq!(read.cannot_refile, None);
        assert_eq!(read, doc);
        // The key, when set, is written last of those of its time and read back.
        let mut refused = ReviewDoc { built_for: None, ..doc };
        refused.cannot_refile = Some(RIP_GONE.to_string());
        let text = serde_json::to_string(&refused).unwrap();
        assert!(text.ends_with(&format!(",\"cannot_refile\":\"{RIP_GONE}\"}}")), "{text}");
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), refused);
    }

    #[test]
    fn a_dropped_audio_track_is_described_from_the_scan_and_ordered_after_the_kept_ones() {
        let disc = film_disc();
        let mut held = record(&disc);
        let audio = &mut decided(&mut held).audio;
        audio.kept.truncate(1);
        audio.dropped = vec![(8, crate::tracks::audio::AudioDrop::Secondary)];
        let doc = sheet(&held, &disc, true);
        let eight = item(&doc, "t00-00801 audio 8");
        assert_eq!((eight.stands.as_str(), eight.order_if_kept), ("drop", Some(1)));
        assert_eq!(eight.describe, "English  Dolby Digital, 2 channels");
        // Derived and unwanted-language audio is never an item.
        let mut derived = held.clone();
        decided(&mut derived).audio.dropped = vec![(8, crate::tracks::audio::AudioDrop::Derived)];
        let derived_doc = doc_with(&derived, &disc, true, &BTreeMap::new()).unwrap();
        assert_eq!(audio_point(&derived_doc).items, vec!["t00-00801 audio 1"]);
    }

    #[test]
    fn a_track_left_out_by_one_for_each_language_or_as_a_commentary_says_so() {
        let words = |why| audio_drop(&why, false, false).unwrap();
        assert_eq!(
            words(AudioDrop::NotFirst),
            "dropped: another track of its language plays first, and you keep one for each language"
        );
        assert_eq!(
            words(AudioDrop::SaidCommentary),
            "dropped: you said it is a commentary, and commentaries are left out"
        );
    }

    #[test]
    fn a_subtitle_track_left_out_for_its_kind_or_as_a_commentary_says_so() {
        for (why, text) in [
            (
                SubtitleDrop::NotThatKind,
                "dropped: you keep one kind of subtitles for each language, and this is the other",
            ),
            (SubtitleDrop::PartsOnly, "dropped: it covers only the parts in another language, and you leave those out"),
            (SubtitleDrop::SaidCommentary, "dropped: you said it is a commentary, and special subtitles are left out"),
        ] {
            assert_eq!(subtitle_drop(&why, false), Some(text));
        }
    }

    #[test]
    fn a_track_the_menu_dropped_is_an_item() {
        // Ruling T32-R2: a track dropped on the menu's word is one the owner can overrule, so it is an item.
        let disc = film_disc();
        let mut held = record(&disc);
        let audio = &mut decided(&mut held).audio;
        audio.kept.truncate(1);
        audio.dropped = vec![(8, crate::tracks::audio::AudioDrop::Menu { role: crate::menu::AudioRole::Commentary })];
        let doc = sheet(&held, &disc, true);
        assert_eq!(audio_point(&doc).items, vec!["t00-00801 audio 1", "t00-00801 audio 8"]);
        let eight = item(&doc, "t00-00801 audio 8");
        assert_eq!(eight.kind, ItemKind::Audio);
        assert_eq!(eight.answers, AUDIO_ANSWERS.iter().map(|answer| answer.to_string()).collect::<Vec<String>>());
        assert_eq!((eight.stands.as_str(), eight.order_if_kept), ("drop", Some(1)));
        assert_eq!(eight.describe, "English  Dolby Digital, 2 channels");
        assert!(
            eight.evidence.iter().any(|e| e.kind == "verdict" && e.text == "dropped: the disc's menu calls it a commentary"),
            "{:?}",
            eight.evidence
        );
    }

    #[test]
    fn a_collision_is_one_item_with_no_standing_answer() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let collisions = BTreeMap::from([(FINAL.to_string(), "40000000000 bytes, 2026-11-01".to_string())]);
        let doc = doc_with(&held, &disc, false, &collisions).unwrap();
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!((point.kind, point.answerable), (PointKind::Collision, true));
        assert_eq!(point.items, vec!["t00-00801 collision"]);
        let collision = item(&doc, "t00-00801 collision");
        assert_eq!(collision.kind, ItemKind::Collision);
        assert_eq!(collision.answers, vec!["keep_both", "replace"]);
        assert_eq!(collision.stands, "");
        assert_eq!((collision.path.as_deref(), collision.describe.as_str(), collision.stream), (Some(FINAL), FINAL, None));
        assert_eq!(collision.evidence, vec![Evidence { kind: "file".to_string(), text: "40000000000 bytes, 2026-11-01".to_string() }]);
    }

    #[test]
    fn a_collision_on_a_copy_labelled_path_offers_only_keep_both() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        decided(&mut held).copy = Some(2);
        let doc = doc_with(&held, &disc, false, &BTreeMap::new()).unwrap();
        let collision = item(&doc, "t00-00801 collision");
        assert_eq!(collision.answers, vec!["keep_both"]);
        assert!(question(collision).ends_with("k keep both     [Enter = leave unanswered]"), "{}", question(collision));
        assert!(!question(collision).contains(" r "), "{}", question(collision));
        assert_eq!(letter_word(collision, "r"), None);
        let replace = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::Replace, file: None }],
            ..Overrides::default()
        };
        assert_eq!(
            check(&doc, &replace),
            Err("\"replace\" is not an answer for t00-00801 collision (keep_both)".to_string())
        );
        let keep_both = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &keep_both), Ok(()));
    }

    /// The fixture's held job with a path collision, and the document of it when the engine looked at its final path
    /// and found nothing there (or, with `collisions`, a file).
    pub(crate) fn nothing_at_the_path(
        disc: &Disc,
        collisions: &BTreeMap<String, String>,
        nothing_at: &BTreeSet<String>,
    ) -> ReviewDoc {
        let mut held = record(disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let staged = BTreeMap::new();
        let (lines, unread) = (BTreeMap::new(), BTreeMap::new());
        build(&DocInputs {
            record: &held,
            disc,
            staged: &staged,
            lines: &lines,
            unread: &unread,
            collisions,
            nothing_at,
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap()
    }

    fn only_the_final_path() -> BTreeSet<String> {
        BTreeSet::from([FINAL.to_string()])
    }

    #[test]
    fn a_collision_with_nothing_at_the_path_is_a_point_without_an_item() {
        let disc = film_disc();
        let doc = nothing_at_the_path(&disc, &BTreeMap::new(), &only_the_final_path());
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!((point.kind, point.title_key.as_deref()), (PointKind::Collision, Some(KEY)));
        assert_eq!(point.reasons, vec![ReviewReason::PathCollision]);
        assert!(!point.answerable && point.items.is_empty());
        assert_eq!(
            point.sentence,
            format!(
                "Nothing is at {FINAL} now. A folder the share could not open clears by itself within minutes, so \
                 approving tries to file again."
            )
        );
        assert_eq!(point.sentence, format!("Nothing is at {FINAL} now. {NOTHING_AT_PATH}"));
        assert!(doc.titles[0].items.iter().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles[0].items);
        // The reason still stands on the job, and the path is still the one the title files as.
        assert_eq!(doc.reasons, vec![ReviewReason::PathCollision]);
        assert_eq!(doc.titles[0].final_path.as_deref(), Some(FINAL));
    }

    #[test]
    fn the_sheet_says_nothing_is_at_the_path_and_asks_nothing() {
        let disc = film_disc();
        let text = render(&nothing_at_the_path(&disc, &BTreeMap::new(), &only_the_final_path()));
        // One sentence per line, as every point's sentences are shown.
        let sentence = format!(
            "1. Nothing is at {FINAL} now.\n   A folder the share could not open clears by itself within minutes, so approving \
             tries to file again.\n"
        );
        assert_eq!(text.matches(&sentence).count(), 1, "{text}");
        assert_eq!(text.matches("Nothing is at").count(), 1, "{text}");
        assert!(text.contains("One point needs your answer.\n"), "{text}");
        assert!(!text.contains("not answered"), "{text}");
        assert!(!text.contains("later version of lazymkv"), "{text}");
        assert!(!text.contains("As it stands"), "{text}");
    }

    /// A path with a full stop and a space in it ("Dr. Nobody") is not a sentence end: the sheet prints it whole.
    #[test]
    fn the_sheet_keeps_a_path_with_a_full_stop_in_one_piece() {
        let disc = film_disc();
        let dotted = "M:/Movies/Dr. Nobody (1964)/Dr. Nobody (1964) - 2160p.mkv";
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        decided(&mut held).path.as_mut().unwrap().path = dotted.to_string();
        let (staged, lines, unread) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        let nothing_at = BTreeSet::from([dotted.to_string()]);
        let doc = build(&DocInputs {
            record: &held,
            disc: &disc,
            staged: &staged,
            lines: &lines,
            unread: &unread,
            collisions: &BTreeMap::new(),
            nothing_at: &nothing_at,
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap();
        assert_eq!(doc.points[0].sentence, format!("Nothing is at {dotted} now. {NOTHING_AT_PATH}"));
        let text = render(&doc);
        assert!(text.contains(&format!("1. Nothing is at {dotted} now.\n")), "{text}");
        assert_eq!(text.matches(NOTHING_AT_PATH).count(), 1, "{text}");
        assert!(text.contains(&format!("\n   {NOTHING_AT_PATH}\n")), "{text}");
    }

    #[test]
    fn a_collision_answer_for_a_path_with_nothing_at_it_is_refused() {
        let disc = film_disc();
        let doc = nothing_at_the_path(&disc, &BTreeMap::new(), &only_the_final_path());
        let keep_both = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &keep_both), Err(format!("no collision with \"{FINAL}\" on this sheet")));
        assert_eq!(
            answers_of(&doc, &words(&[("t00-00801 collision", "keep_both")])),
            Err("no item \"t00-00801 collision\" on this sheet".to_string())
        );
        // No answers at all is fine: approving is the answer.
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
    }

    #[test]
    fn a_file_at_the_path_still_gives_the_ordinary_item() {
        let disc = film_disc();
        let collisions = BTreeMap::from([(FINAL.to_string(), "40000000000 bytes, 2026-11-01".to_string())]);
        let doc = nothing_at_the_path(&disc, &collisions, &BTreeSet::new());
        let point = &doc.points[0];
        assert_eq!((point.kind, point.answerable), (PointKind::Collision, true));
        assert_eq!(point.items, vec!["t00-00801 collision"]);
        assert!(!point.sentence.contains("Nothing is at"), "{}", point.sentence);
        assert_eq!(item(&doc, "t00-00801 collision").answers, vec!["keep_both", "replace"]);
        // A path in both sets cannot happen; the file wins.
        let both = nothing_at_the_path(&disc, &collisions, &only_the_final_path());
        assert_eq!(both, doc);
    }

    /// An identity reason on a TV plan gives the identity point of a show's sheet, which can be answered (phase 4
    /// design, part 8.2), with the episodes point after it.
    #[test]
    fn an_identity_reason_on_a_tv_plan_gives_a_point_that_can_be_answered() {
        let disc = film_disc();
        let mut held = tv_record(&disc);
        held.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityUnknown];
        decided(&mut held).reviews = vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped];
        let doc = sheet(&held, &disc, false);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Identity, PointKind::Titles]);
        let identity = &doc.points[0];
        assert_eq!(identity.reasons, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(identity.title_key, None);
        assert!(identity.answerable);
        assert_eq!(identity.items, vec![IDENTITY_ID]);
        assert_eq!(identity.sentence, "Which show: lazymkv could not tell which show this disc holds.");
        let titles = &doc.points[1];
        assert_eq!((titles.kind, titles.title_key.as_deref(), titles.answerable), (PointKind::Titles, None, true));
        assert_eq!(titles.reasons, vec![ReviewReason::TvUnmapped]);
        assert_eq!(titles.items, vec!["t00-00801 episode".to_string()]);
    }

    /// The document of `record` with no Movies folder in the job's settings.
    pub(crate) fn doc_without_a_folder(record: &JobRecord, disc: &Disc, all: bool) -> ReviewDoc {
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &none,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &Settings { movies_root: None, ..library_folders() },
        })
        .unwrap()
    }

    /// The film of `record` held for `reviews` with no path, as it is with no Movies folder.
    pub(crate) fn unfiled(disc: &Disc, reviews: &[ReviewReason]) -> JobRecord {
        let mut held = record(disc);
        let decision = decided(&mut held);
        (decision.reviews, decision.path) = (reviews.to_vec(), None);
        held
    }

    /// A film held only for want of a Movies folder says so on its titles point, as a show does on its episodes point.
    /// Setting the folder is no answer on the sheet, so the point takes none, with `all` too, and the head line counts
    /// it as open.
    #[test]
    fn a_held_film_with_no_movies_folder_says_so_on_its_titles_point() {
        let disc = film_disc();
        let held = unfiled(&disc, &[]);
        for all in [false, true] {
            let doc = doc_without_a_folder(&held, &disc, all);
            assert!(doc.no_library_folder);
            let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the titles point");
            assert_eq!(
                point.sentence,
                "Titles: nothing was filed: no Movies folder is set. Set movies_root, then answer this review."
            );
            assert!(point.reasons.is_empty() && !point.answerable, "{point:?}");
            let text = render(&doc);
            assert!(text.lines().next().unwrap().ends_with("One point is open and cannot be answered yet."), "{text}");
        }
        // With the folder set nothing is said and nothing is open.
        let doc = sheet(&held, &disc, false);
        assert!(!doc.no_library_folder && doc.points.is_empty(), "{:?}", doc.points);
        assert!(render(&doc).lines().next().unwrap().ends_with("Nothing is open."));
        // The key is left out of a document that does not say it.
        assert!(serde_json::to_value(&doc).unwrap().get("no_library_folder").is_none());
    }

    /// The missing folder stands beside what the owner can answer: a track's point is answered as ever, and a titles
    /// point with a reason of its own takes its answers and says the folder after the reason.
    #[test]
    fn a_missing_movies_folder_stands_beside_the_open_questions() {
        let disc = film_disc();
        let doc = doc_without_a_folder(&unfiled(&disc, &[ReviewReason::CommentaryDetected]), &disc, false);
        let points: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(points, [(PointKind::Titles, false), (PointKind::Audio, true)]);
        let head = render(&doc).lines().next().unwrap().to_string();
        assert!(head.ends_with("One point needs your answer. One more cannot be answered yet."), "{head}");
        let mut held = unfiled(&disc, &[ReviewReason::TitleAmbiguous]);
        held.plan.as_mut().unwrap().reviews = vec![ReviewReason::TitleAmbiguous];
        let doc = doc_without_a_folder(&held, &disc, false);
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the titles point");
        assert!(point.answerable, "{point:?}");
        let said = "Nothing was filed: no Movies folder is set. Set movies_root, then answer this review.";
        assert!(point.sentence.ends_with(said) && !point.sentence.contains("Titles: nothing"), "{}", point.sentence);
        let head = render(&doc).lines().next().unwrap().to_string();
        assert!(head.ends_with("One point needs your answer."), "{head}");
    }

    /// A filed film's sheet says nothing of a folder.
    #[test]
    fn a_filed_film_says_nothing_of_a_missing_folder() {
        let disc = film_disc();
        let mut filed = record(&disc);
        (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
        for all in [false, true] {
            let doc = doc_without_a_folder(&filed, &disc, all);
            assert!(!doc.no_library_folder);
            assert!(!render(&doc).contains("Movies folder"));
        }
    }

    #[test]
    fn a_rip_reason_gives_a_point_with_no_item() {
        let disc = film_disc();
        let mut held = record(&disc);
        held.titles[0].rip_reviews = vec![ReviewReason::ReadErrors];
        decided(&mut held).reviews = vec![ReviewReason::ReadErrors];
        let doc = sheet(&held, &disc, false);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let rip = &doc.points[0];
        assert_eq!((rip.kind, rip.title_key.as_deref()), (PointKind::Rip, Some(KEY)));
        assert!(!rip.answerable && rip.items.is_empty());
        assert!(rip.sentence.contains("accepts the rip as it is"), "{}", rip.sentence);
        assert!(rip.sentence.contains("discard the job and rip the disc again"), "{}", rip.sentence);
    }

    #[test]
    fn a_missing_original_language_heads_the_audio_point() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::OriginalLanguageMissing, ReviewReason::CommentaryDetected];
        let doc = sheet(&held, &disc, false);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let audio = &doc.points[0];
        assert_eq!(audio.kind, PointKind::Audio);
        assert_eq!(audio.reasons, vec![ReviewReason::OriginalLanguageMissing, ReviewReason::CommentaryDetected]);
        assert_eq!(audio.items, vec!["t00-00801 audio 1", "t00-00801 audio 8"]);
        assert!(audio.sentence.starts_with("Audio: the movie's original language"), "{}", audio.sentence);
        assert_eq!(audio.sentence.matches("Audio:").count(), 1, "{}", audio.sentence);
    }

    #[test]
    fn a_job_that_is_ripping_has_nothing_to_review() {
        let disc = film_disc();
        let mut ripping = record(&disc);
        ripping.state = State::Ripping;
        assert_eq!(doc_with(&ripping, &disc, false, &BTreeMap::new()), Err("job job-1 is Ripping: there is nothing to review".to_string()));
    }

    #[test]
    fn answers_become_overrides_and_labels() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, false);
        let answers = answers_of(&doc, &words(&[("t00-00801 sub 9", "sdh"), ("t00-00801 sub 33", "commentary")])).unwrap();
        assert_eq!(
            answers.overrides.subtitles,
            vec![
                SubtitleTrackOverride { title: SCAN_TITLE, stream: 9, action: SubtitleOverride::Keep { role: SubtitleRole::Sdh } },
                SubtitleTrackOverride { title: SCAN_TITLE, stream: 33, action: SubtitleOverride::Commentary },
            ]
        );
        assert_eq!(
            answers.labels,
            vec![
                ReviewLabel { title: SCAN_TITLE, stream: 9, kind: LabelKind::Subtitle, label: "sdh".to_string() },
                ReviewLabel { title: SCAN_TITLE, stream: 33, kind: LabelKind::Subtitle, label: "commentary".to_string() },
            ]
        );
        // The word that stands asks for nothing new and corrects no verdict. It says that the track stays so.
        let stands = words(&[("t00-00801 sub 9", "regular")]);
        let action = SubtitleOverride::Keep { role: SubtitleRole::Regular };
        let subtitles = vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 9, action }];
        let overrides = Overrides { stays: Stays { audio: vec![], subtitles }, ..Overrides::default() };
        let as_it_stands = Answers { overrides, labels: vec![], named: stands.iter().cloned().collect() };
        assert_eq!(answers_of(&doc, &stands).unwrap(), as_it_stands);
        assert_eq!(check(&doc, &as_it_stands.overrides), Ok(()));
        // Enter only passes it.
        let by_enter = BTreeSet::from(["t00-00801 sub 9".to_string()]);
        assert_eq!(answers_given(&doc, &stands, &by_enter).unwrap().overrides, Overrides::default());
        // A drop says what the owner wants, not what the track is: no label.
        let dropped = answers_of(&doc, &words(&[("t00-00801 sub 9", "drop")])).unwrap();
        assert!(dropped.labels.is_empty());
        assert_eq!(dropped.overrides.subtitles[0].action, SubtitleOverride::Drop);
        // Audio, with every item answerable.
        let all = doc_of_all(&disc);
        let audio = answers_of(&all, &words(&[("t00-00801 audio 8", "default"), ("t00-00801 audio 1", "commentary")])).unwrap();
        assert_eq!(
            audio.overrides.audio,
            vec![
                AudioTrackOverride { title: SCAN_TITLE, stream: 1, action: AudioOverride::Commentary },
                AudioTrackOverride {
                    title: SCAN_TITLE,
                    stream: 8,
                    action: AudioOverride::Keep { order: Some(1), default: true },
                },
            ]
        );
        assert_eq!(audio.labels, vec![ReviewLabel { title: SCAN_TITLE, stream: 1, kind: LabelKind::Audio, label: "commentary".to_string() }]);
        let keep = answers_of(&all, &words(&[("t00-00801 audio 1", "keep")])).unwrap();
        assert_eq!(keep.overrides.audio[0].action, AudioOverride::Keep { order: Some(0), default: false });
        assert!(keep.labels.is_empty());
        // A collision answer names the path the sheet showed.
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        let collided = sheet(&colliding, &disc, false);
        let both = answers_of(&collided, &words(&[("t00-00801 collision", "keep_both")])).unwrap();
        let action = Collision::KeepBoth;
        assert_eq!(both.overrides.collision, vec![CollisionAnswer { path: FINAL.to_string(), action, file: None }]);
        assert!(both.labels.is_empty());
        assert_eq!(check(&collided, &both.overrides), Ok(()));
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        assert_eq!(check(&all, &audio.overrides), Ok(()));
    }

    /// A filed job is filed again only for something new. What stays is said beside it, and gives nothing alone.
    #[test]
    fn what_stays_is_no_reason_to_file_again() {
        let disc = film_disc();
        let mut filed = record(&disc);
        (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
        decided(&mut filed).reviews = vec![];
        let doc = sheet(&filed, &disc, true);
        let stays = [("t00-00801 audio 1", "default"), ("t00-00801 sub 9", "regular")];
        let alone = answers_of(&doc, &words(&stays)).unwrap();
        assert_eq!((alone.overrides, alone.named.len()), (Overrides::default(), 2));
        let given = [&stays[..], &[("t00-00801 audio 8", "drop")]].concat();
        let beside = answers_of(&doc, &words(&given)).unwrap().overrides;
        let action = AudioOverride::Keep { order: Some(0), default: true };
        assert_eq!(beside.stays.audio, [AudioTrackOverride { title: SCAN_TITLE, stream: 1, action }]);
        assert_eq!((beside.audio.len(), beside.stays.subtitles.len()), (1, 1));
        assert_eq!(check(&doc, &beside), Ok(()));
    }

    /// The entries of what stays are checked as the answers are, but that two of a title may have the first place: the
    /// one that is new has it.
    #[test]
    fn what_stays_is_checked_as_an_answer_is() {
        let disc = film_disc();
        let doc = doc_of_all(&disc);
        let first = |stream| AudioTrackOverride {
            title: SCAN_TITLE,
            stream,
            action: AudioOverride::Keep { order: Some(0), default: true },
        };
        let sound = |audio| Overrides { stays: Stays { audio, subtitles: vec![] }, ..Overrides::default() };
        let subtitles = |entries: Vec<(u32, SubtitleOverride)>| {
            let entry = |(stream, action)| SubtitleTrackOverride { title: SCAN_TITLE, stream, action };
            let subtitles = entries.into_iter().map(entry).collect();
            Overrides { stays: Stays { audio: vec![], subtitles }, ..Overrides::default() }
        };
        assert_eq!(check(&doc, &Overrides { audio: vec![first(8)], ..sound(vec![first(1)]) }), Ok(()));
        let twice = Err("the answers name t00-00801 audio 1 twice".to_string());
        assert_eq!(check(&doc, &sound(vec![first(1), first(1)])), twice);
        assert_eq!(check(&doc, &Overrides { audio: vec![first(1)], ..sound(vec![first(1)]) }), twice);
        let elsewhere = AudioTrackOverride { title: 7, ..first(1) };
        assert_eq!(check(&doc, &sound(vec![elsewhere])), Err("no item \"title 7 audio 1\" on this sheet".to_string()));
        let further = SubtitleOverride::Keep { role: SubtitleRole::Further };
        assert!(check(&doc, &subtitles(vec![(9, further)])).unwrap_err().contains("is not an answer for"));
        // After a copy of the whole disc no track is known yet.
        let mut copied = doc;
        copied.held = HeldAs::AfterCopy;
        let refused = super::check(&copied, &sound(vec![first(1)])).unwrap_err();
        let about = refused.about.as_deref();
        assert_eq!((refused.code, about), (Some(RefusalCode::TracksLater), Some("t00-00801 audio 1")));
    }

    /// "Replace" is for the file that was shown (RP-E83). The other answer moves none, so it names none.
    #[test]
    fn replace_names_the_file_that_was_shown() {
        let disc = film_disc();
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        let mut doc = sheet(&colliding, &disc, false);
        let id = "t00-00801 collision";
        let given = |doc: &ReviewDoc, word| answers_of(doc, &words(&[(id, word)])).unwrap().overrides.collision;
        assert_eq!(given(&doc, "replace")[0].file, None);
        let file = Some(FileThere { bytes: 5, modified_unix: 6 });
        doc.titles.iter_mut().flat_map(|title| &mut title.items).find(|item| item.id == id).unwrap().file = file;
        assert_eq!(given(&doc, "replace")[0].file, file);
        assert_eq!(given(&doc, "keep_both")[0].file, None);
    }

    const ELEVEN: &str = "t00-00801 sub 11";

    /// The sheet of a job like the fixture's whose subtitle stream 11 is in the language `code` and kept in `role`, by
    /// the disc's own marking. `counts_as` is the language the decision names it by: English for a track that 8.7
    /// judges.
    fn with_eleven(code: Option<&str>, counts_as: Option<&str>, role: SubtitleRole, commentary: bool) -> ReviewDoc {
        let mut disc = film_disc();
        let streams = &mut disc.titles.get_mut(&SCAN_TITLE).unwrap().streams;
        streams.iter_mut().find(|stream| stream.number == 11).unwrap().language = code.map(str::to_string);
        let mut held = record(&disc);
        let subtitles = &mut decided(&mut held).subtitles;
        subtitles.dropped.retain(|(stream, _)| *stream != 11);
        subtitles.kept.push(SubtitleTrack {
            role,
            name: subtitle_name(counts_as, role, commentary),
            commentary,
            decided_by: if role == SubtitleRole::Regular { "no_mark" } else { "flag" }.to_string(),
            ..kept_subtitle(11, 900)
        });
        sheet(&held, &disc, false)
    }

    #[test]
    fn a_german_track_can_be_dropped_in_review() {
        let doc = with_eleven(Some("deu"), Some("deu"), SubtitleRole::Regular, false);
        let eleven = item(&doc, ELEVEN);
        assert_eq!((eleven.describe.as_str(), eleven.stands.as_str()), ("deu  900 lines", "regular"));
        assert_eq!(eleven.evidence[0].text, "kept as regular German, since nothing on the disc says what it is");
        assert!(doc.points[0].items.contains(&ELEVEN.to_string()), "{:?}", doc.points[0].items);
        let dropped = answers_of(&doc, &words(&[(ELEVEN, "drop")])).unwrap();
        assert_eq!(
            dropped.overrides.subtitles,
            vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 11, action: SubtitleOverride::Drop }]
        );
        assert_eq!(check(&doc, &dropped.overrides), Ok(()));
    }

    #[test]
    fn a_kept_subtitle_track_is_called_by_its_language_and_its_role() {
        use SubtitleRole::*;
        let (eng, deu) = (Some("eng"), Some("deu"));
        for (code, counts_as, role, commentary, called) in [
            (eng, eng, Forced, false, "forced English"),
            (eng, eng, Sdh, false, "English SDH (for the deaf and hard of hearing)"),
            (eng, eng, Special, true, "English commentary"),
            (eng, eng, Special, false, "further English subtitles"),
            (eng, eng, Further, false, "further English subtitles"),
            (deu, deu, Forced, false, "forced German"),
            (deu, deu, Sdh, false, "German SDH (for the deaf and hard of hearing)"),
            (deu, deu, Special, true, "German commentary"),
            (deu, deu, Special, false, "further German subtitles"),
            (deu, deu, Further, false, "further German subtitles"),
            // A track without a language is an English one where 8.7 judges it.
            (None, eng, Forced, false, "forced English"),
            (None, eng, Special, true, "English commentary"),
            (None, None, Forced, false, "forced unknown-language"),
            (None, None, Further, false, "further unknown-language subtitles"),
            (Some("und"), None, Special, true, "unknown-language commentary"),
            // A code without a name stands as the disc has it.
            (Some("qaa"), Some("qaa"), Forced, false, "forced qaa"),
        ] {
            let doc = with_eleven(code, counts_as, role, commentary);
            let expected = format!("kept as {called}, from the disc's own marking");
            assert_eq!(item(&doc, ELEVEN).evidence[0].text, expected, "{code:?} {role:?}");
        }
    }

    #[test]
    fn the_word_commentary_is_an_answer_for_a_special_track_not_called_so() {
        const LETTERS: &str = "track 11 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop";
        let eng = Some("eng");
        let as_it_stands = |word: &str| {
            let action = match SubtitleRole::ALL.into_iter().find(|role| role.as_str() == word) {
                Some(role) => SubtitleOverride::Keep { role },
                None => SubtitleOverride::Commentary,
            };
            let subtitles = vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 11, action }];
            Answers {
                overrides: Overrides { stays: Stays { audio: vec![], subtitles }, ..Overrides::default() },
                labels: vec![],
                named: words(&[(ELEVEN, word)]).into_iter().collect(),
            }
        };
        for (role, commentary, stands, own_letter) in [
            (SubtitleRole::Special, true, "commentary", None),
            (SubtitleRole::Special, false, "special", Some("o other")),
            (SubtitleRole::Further, false, "further", Some("o further")),
        ] {
            let doc = with_eleven(eng, eng, role, commentary);
            let eleven = item(&doc, ELEVEN);
            assert_eq!(eleven.stands, stands);
            let own_word = own_letter.map(|_| stands);
            assert_eq!(eleven.answers, SUBTITLE_ANSWERS.into_iter().chain(own_word).collect::<Vec<&str>>());
            assert_eq!(letter_word(eleven, "o"), own_word);
            let asked = match own_letter {
                Some(letter) => format!("{LETTERS}   {letter}     [Enter = o]"),
                None => format!("{LETTERS}     [Enter = c]"),
            };
            assert_eq!(question(eleven), asked);
            // The word that stands asks for nothing new.
            assert_eq!(answers_of(&doc, &words(&[(ELEVEN, stands)])).unwrap(), as_it_stands(stands));
            let said = answers_of(&doc, &words(&[(ELEVEN, "commentary")])).unwrap();
            if commentary {
                assert_eq!(said, as_it_stands("commentary"));
                continue;
            }
            assert_eq!(
                said.overrides.subtitles,
                vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 11, action: SubtitleOverride::Commentary }]
            );
            assert_eq!(said.labels.iter().map(|label| label.label.as_str()).collect::<Vec<_>>(), ["commentary"]);
            assert_eq!(check(&doc, &said.overrides), Ok(()));
        }
        // No other track offers the two words.
        let doc = with_eleven(eng, eng, SubtitleRole::Regular, false);
        assert_eq!(letter_word(item(&doc, ELEVEN), "o"), None);
        for word in ["special", "further"] {
            assert_eq!(
                answers_of(&doc, &words(&[(ELEVEN, word)])),
                Err(format!("\"{word}\" is not an answer for {ELEVEN} (regular, sdh, forced, commentary, drop)"))
            );
        }
    }

    fn doc_of_all(disc: &Disc) -> ReviewDoc {
        sheet(&record(disc), disc, true)
    }

    #[test]
    fn an_answer_for_a_track_the_sheet_lacks_is_refused() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, false);
        assert_eq!(
            answers_of(&doc, &words(&[("t00-00801 sub 11", "drop")])),
            Err("no item \"t00-00801 sub 11\" on this sheet".to_string())
        );
        assert_eq!(
            answers_of(&doc, &words(&[("t00-00801 sub 9", "louder")])),
            Err("\"louder\" is not an answer for t00-00801 sub 9 (regular, sdh, forced, commentary, drop)".to_string())
        );
        // Every track item is on the sheet's titles, whether or not a point is open for it.
        assert!(answers_of(&doc, &words(&[("t00-00801 audio 1", "keep")])).is_ok());
        let eleven = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 11, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &eleven), Err("no item \"t00-00801 sub 11\" on this sheet".to_string()));
        let elsewhere = Overrides {
            collision: vec![CollisionAnswer {
                path: "M:/Movies/G (2001)/G (2001).mkv".to_string(),
                action: Collision::Replace,
                file: None,
            }],
            ..Overrides::default()
        };
        assert!(check(&doc, &elsewhere).is_err());
        let other_title =
            Overrides { audio: vec![AudioTrackOverride { title: 7, stream: 1, action: AudioOverride::Drop }], ..Overrides::default() };
        assert_eq!(check(&doc, &other_title), Err("no item \"title 7 audio 1\" on this sheet".to_string()));
        let discard = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::Discard, file: None }],
            ..Overrides::default()
        };
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        assert_eq!(
            check(&doc_with(&colliding, &disc, false, &BTreeMap::new()).unwrap(), &discard),
            Err("\"discard\" is not an answer for t00-00801 collision (keep_both, replace)".to_string())
        );
        // A film identity is taken now (Task 6); a season is a show's sheet's (phase 4 pull request 3, Task 5).
        let identity = Overrides { identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 2 }), ..Overrides::default() };
        assert_eq!(check(&doc, &identity), Ok(()));
        let season = Overrides { season: Some(1), ..Overrides::default() };
        assert_eq!(check(&doc, &season), Err("no item \"season\" on this sheet".to_string()));
        assert_eq!(
            answers_of(&doc, &words(&[(SEASON_ID, "1")])).map(|_| ()),
            Err("no item \"season\" on this sheet".to_string())
        );
    }

    // ---- What was asked and what was named (the what-to-keep design, plan 3, Task 5; rulings KP3-R9, KP3-R13) ----

    /// The document of `record` for a job whose own settings have the answers on what to keep.
    fn doc_of_a_group(record: &JobRecord, disc: &Disc, all: bool) -> ReviewDoc {
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &none,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &Settings { keep: Some(crate::keep::todays_answers()), ..library_folders() },
        })
        .unwrap()
    }

    /// A point lists every track of its title, but only what a reason is about was asked (KP3-R13).
    #[test]
    fn only_what_a_reason_is_about_was_asked() {
        use ReviewReason::*;
        let asked = |doc: &ReviewDoc| asked_items(doc).into_iter().collect::<Vec<String>>();
        let disc = film_disc();
        // Three kept sound tracks, of which the second is in doubt.
        let mut held = record(&disc);
        let sound = &mut decided(&mut held).audio;
        let mut third = sound.kept[1].clone();
        third.stream = 12;
        sound.kept.push(third);
        sound.in_doubt = vec![8];
        let commentary = ["t00-00801 audio 8"];
        for (reasons, expected) in [
            (vec![CommentaryDetected], &commentary[..]),
            (vec![OriginalLanguageMissing], &[]),
            (vec![NoWantedAudio], &[]),
            (vec![AudioReferenceUnclear], &[]),
            (vec![OriginalLanguageMissing, NoWantedAudio, CommentaryDetected], &commentary),
            (vec![], &[]),
        ] {
            decided(&mut held).reviews = reasons.clone();
            for all in [false, true] {
                let doc = doc_of_a_group(&held, &disc, all);
                let point = doc.points.iter().find(|point| point.kind == PointKind::Audio);
                assert_eq!(point.map_or(0, |point| point.items.len()), if all || !reasons.is_empty() { 3 } else { 0 });
                assert_eq!(asked(&doc), expected, "{reasons:?}");
                // The key is written of the item in doubt alone.
                let written = serde_json::to_string(&doc).unwrap().matches("\"in_doubt\":true").count();
                assert_eq!(written, expected.len());
                assert!(!serde_json::to_string(&doc).unwrap().contains("\"in_doubt\":false"));
            }
        }
        // A subtitle track, and beside it a sound track whose reason the title does not carry.
        decided(&mut held).subtitles.in_doubt = vec![33];
        decided(&mut held).reviews = vec![SubtitleAmbiguous];
        assert_eq!(asked(&doc_of_a_group(&held, &disc, true)), ["t00-00801 sub 33"]);
        // A filed job was asked nothing more.
        decided(&mut held).reviews = vec![CommentaryDetected, SubtitleAmbiguous];
        assert_eq!(asked(&doc_of_a_group(&held, &disc, false)), ["t00-00801 audio 8", "t00-00801 sub 33"]);
        (held.state, held.filed_unix) = (State::Filed, Some(1_800_001_000));
        assert_eq!(asked(&doc_of_a_group(&held, &disc, false)), [""; 0]);

        // A show's group of two titles: the track in doubt of each.
        let two = rival_disc();
        let mut show = rivals(&two);
        let plan = show.plan.as_mut().unwrap();
        (plan.kind, plan.reviews) = (Kind::Tv, vec![]);
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 1 });
        for (episode, planned) in (1..).zip(&mut plan.titles) {
            let name = None;
            planned.role =
                PlannedRole::Episode(crate::plan::tv::Episode { season: Some(1), episodes: vec![episode], name });
        }
        for title in &mut show.titles {
            let decision = title.decision.as_mut().unwrap();
            (decision.path, decision.reviews, decision.audio.in_doubt) = (None, vec![CommentaryDetected], vec![8]);
        }
        let doc = doc_of_a_group(&show, &two, false);
        assert_eq!(audio_point(&doc).group, [KEY, RIVAL]);
        assert_eq!(asked(&doc), ["t00-00801 audio 8", "t01-00805 audio 8"]);
    }

    /// A titles point asks about its titles, when a reason raised it (KP3-R13); a job without the answers on what to
    /// keep has no such item, so its document stays as it was.
    #[test]
    fn a_title_was_asked_about_when_a_reason_raised_its_point() {
        let asked = |doc: &ReviewDoc| asked_items(doc).into_iter().collect::<Vec<String>>();
        let disc = rival_disc();
        let mut held = rivals(&disc);
        assert_eq!(asked(&doc_of_a_group(&held, &disc, false)), [FIRST_ID, SECOND_ID]);
        // The two titles' one path is a reason of the point too.
        held.plan.as_mut().unwrap().reviews = vec![];
        assert_eq!(asked(&doc_of_a_group(&held, &disc, false)), [FIRST_ID, SECOND_ID]);
        assert_eq!(asked(&rival_sheet(&disc)), [""; 0]);
        // Without a reason the point is there with `all`, or for a title that waits for its number.
        let film = film_disc();
        let mut single = record(&film);
        decided(&mut single).reviews = vec![];
        let mut show = tv_record(&film);
        for (record, all) in [(&single, true), (&show, false)] {
            let doc = doc_of_a_group(record, &film, all);
            assert!(doc.points.iter().any(|point| point.kind == PointKind::Titles && point.reasons.is_empty()));
            assert_eq!(asked(&doc), [""; 0]);
        }
        show.plan.as_mut().unwrap().reviews = vec![ReviewReason::TvUnmapped];
        assert_eq!(asked(&doc_of_a_group(&show, &film, false)), ["t00-00801 episode"]);
        // A job held after its copy asks which title is the film.
        let copy = copy_disc();
        let held = copy_hold(&copy);
        let ids: Vec<String> = COPY_KEYS.iter().map(|key| format!("{key} title")).collect();
        assert_eq!(asked(&doc_of_a_group(&held, &copy, false)), ids);
        assert_eq!(asked(&copy_doc(&held, &copy)), [""; 0]);
    }

    /// What the user named is every ID with its word, also when the word is what stands (KP3-R9).
    #[test]
    fn answers_of_names_every_id() {
        let named = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> { words(pairs).into_iter().collect() };
        let disc = film_disc();
        let all = doc_of_all(&disc);
        let given = [("t00-00801 audio 8", "keep")];
        assert_eq!(item(&all, given[0].0).stands, "keep");
        let answers = answers_of(&all, &words(&given)).unwrap();
        assert!(answers.overrides.ask_nothing_new() && answers.labels.is_empty());
        assert_eq!(answers.named, named(&given));
        // A word that changes something, the identity, and the later of two words for one item.
        let given = [(IDENTITY_ID, "movie 2"), ("t00-00801 sub 9", "sdh"), ("t00-00801 sub 9", "drop")];
        let answers = answers_of(&all, &words(&given)).unwrap();
        assert_eq!(answers.named, named(&[given[0], given[2]]));
        assert_eq!(answers.overrides.subtitles.len(), 1);
        // No word, no name and no key, and answers without the key are read as before.
        let nothing = answers_of(&all, &[]).unwrap();
        let written = serde_json::to_value(&nothing).unwrap();
        assert_eq!(written.get("named"), None);
        assert_eq!(serde_json::from_value::<Answers>(written).unwrap(), nothing);

        // A word that came from Enter is an answer all the same, and names nothing (KP3-E1).
        let given = words(&[("t00-00801 audio 8", "default"), ("t00-00801 sub 9", "sdh")]);
        let typed = answers_of(&all, &given).unwrap();
        let entered = answers_given(&all, &given, &BTreeSet::from(["t00-00801 sub 9".to_string()])).unwrap();
        assert_eq!((&entered.overrides, &entered.labels), (&typed.overrides, &typed.labels));
        assert_eq!(entered.named, named(&[("t00-00801 audio 8", "default")]));
        // A word the item does not offer is refused, whoever gave it.
        let wrong = words(&[("t00-00801 sub 9", "louder")]);
        let by_enter = BTreeSet::from(["t00-00801 sub 9".to_string()]);
        assert_eq!(answers_given(&all, &wrong, &by_enter), answers_of(&all, &wrong));
    }

    /// An answers object naming one track or one path twice is refused: the first entry would otherwise win silently
    /// (phase 3 design, part 6.4; carried from P3-T7's review).
    #[test]
    fn answers_naming_an_item_twice_are_refused() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, false);
        let sub = |action| SubtitleTrackOverride { title: SCAN_TITLE, stream: 9, action };
        let subtitles = Overrides {
            subtitles: vec![sub(SubtitleOverride::Drop), sub(SubtitleOverride::Keep { role: SubtitleRole::Sdh })],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &subtitles), Err("the answers name t00-00801 sub 9 twice".to_string()));
        let audio = Overrides {
            audio: vec![
                AudioTrackOverride { title: SCAN_TITLE, stream: 1, action: AudioOverride::Drop },
                AudioTrackOverride { title: SCAN_TITLE, stream: 1, action: AudioOverride::Drop },
            ],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &audio), Err("the answers name t00-00801 audio 1 twice".to_string()));
        // The same stream as an audio and as a subtitle answer is two items, not one named twice.
        let both = Overrides {
            audio: vec![AudioTrackOverride { title: SCAN_TITLE, stream: 1, action: AudioOverride::Drop }],
            subtitles: vec![sub(SubtitleOverride::Drop)],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &both), Ok(()));
        // A collision path named twice, spelt the same or not, names the collision item twice.
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        let collided = sheet(&colliding, &disc, false);
        let twice = Overrides {
            collision: vec![
                CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None },
                CollisionAnswer { path: FINAL.to_string(), action: Collision::Replace, file: None },
            ],
            ..Overrides::default()
        };
        assert_eq!(check(&collided, &twice), Err("the answers name t00-00801 collision twice".to_string()));
    }

    /// Final review (K-I3): a job of two titles, the fixture's (scan title 2, key t00-00801) and a second one (scan
    /// title 5, key t00-00805) with the same streams but subtitle 33: each title's items carry its own key, answers for
    /// stream 9 of each title go to that title through `answers_of` and pass `check`, and an id naming the second
    /// title's stream 33, which only the first title has, is refused.
    #[test]
    fn two_titles_keep_their_own_items() {
        let other: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS), (8, ENG_AC3_2CH), (9, ENG_PGS)];
        let first: &[(u32, &[(u32, &str)])] = &[
            (0, UHD_VIDEO),
            (1, ENG_TRUEHD_ATMOS),
            (8, ENG_AC3_2CH),
            (9, ENG_PGS),
            (10, ENG_PGS),
            (11, FRA_PGS),
            (33, ENG_PGS),
        ];
        let attrs: &[(u32, &str)] = &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
        let attrs_5: &[(u32, &str)] = &[(8, "20"), (9, "1:40:00"), (11, "30000000000"), (16, "00805.mpls"), (26, "4")];
        let text = scan_text(&[(1, "Blu-ray disc")], &[(SCAN_TITLE, attrs, first), (5, attrs_5, other)]);
        let disc = disc(&parse(&text)).unwrap();
        let mut two = record(&disc);
        let mut second = two.titles[0].clone();
        (second.key, second.scan_title) = ("t00-00805".to_string(), 5);
        let decision = second.decision.as_mut().unwrap();
        decision.title_key = "t00-00805".to_string();
        decision.subtitles.kept = vec![kept_subtitle(9, 900)];
        decision.subtitles.dropped = vec![];
        (decision.subtitles.full, decision.subtitles.groups) = (vec![9], vec![vec![9]]);
        two.titles.push(second);
        let mut planned = two.plan.as_ref().unwrap().titles[0].clone();
        (planned.key, planned.title) = ("t00-00805".to_string(), 5);
        two.plan.as_mut().unwrap().titles.push(planned);
        let doc = sheet(&two, &disc, true);
        let ids = |at: usize| doc.titles[at].items.iter().map(|item| item.id.clone()).collect::<Vec<String>>();
        let first =
            ["t00-00801 title", "t00-00801 audio 1", "t00-00801 audio 8", "t00-00801 sub 9", "t00-00801 sub 33"];
        assert_eq!(ids(0), first);
        assert_eq!(ids(1), vec!["t00-00805 title", "t00-00805 audio 1", "t00-00805 audio 8", "t00-00805 sub 9"]);
        let answered = answers_of(&doc, &words(&[("t00-00801 sub 9", "sdh"), ("t00-00805 sub 9", "forced")])).unwrap();
        let subtitles: Vec<(u32, u32, SubtitleOverride)> =
            answered.overrides.subtitles.iter().map(|entry| (entry.title, entry.stream, entry.action.clone())).collect();
        let expected = vec![
            (SCAN_TITLE, 9, SubtitleOverride::Keep { role: SubtitleRole::Sdh }),
            (5, 9, SubtitleOverride::Keep { role: SubtitleRole::Forced }),
        ];
        assert_eq!(subtitles, expected);
        assert_eq!(check(&doc, &answered.overrides), Ok(()));
        let missing = Err("no item \"t00-00805 sub 33\" on this sheet".to_string());
        assert_eq!(answers_of(&doc, &words(&[("t00-00805 sub 33", "drop")])).map(|_| ()), missing);
        let lacking = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: 5, stream: 33, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        assert_eq!(check(&doc, &lacking), missing);
    }

    /// Final review (K-I1): one answers object that makes two audio tracks of one title the default is refused naming
    /// the title and both streams; one default answer is accepted.
    #[test]
    fn two_default_answers_for_one_title_are_refused() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, true);
        let default = |stream, order| AudioTrackOverride {
            title: SCAN_TITLE,
            stream,
            action: AudioOverride::Keep { order: Some(order), default: true },
        };
        let two = Overrides { audio: vec![default(1, 0), default(8, 1)], ..Overrides::default() };
        assert_eq!(
            check(&doc, &two),
            Err("the answers make both t00-00801 audio 1 and t00-00801 audio 8 the default; a title has one default track"
                .to_string())
        );
        let one = Overrides { audio: vec![default(8, 0)], ..Overrides::default() };
        assert_eq!(check(&doc, &one), Ok(()));
    }

    #[test]
    fn the_document_round_trips_through_json() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::SubtitleAmbiguous, ReviewReason::PathCollision];
        let collisions = BTreeMap::from([(FINAL.to_string(), "1 bytes, 2026-11-01".to_string())]);
        let doc = doc_with(&held, &disc, true, &collisions).unwrap();
        let text = serde_json::to_string(&doc).unwrap();
        assert!(text.starts_with(r#"{"format":"lazymkv review document v3","job":"job-1","held":"gate","#), "{text}");
        assert!(text.contains(r#""kind":"subtitles""#) && text.contains(r#""kind":"subtitle""#), "{text}");
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
    }

    /// The remembered-stream-list design: the reason's sentence, exact.
    const REMEMBERED_DIFFER: &str = "this rip lists different tracks than your earlier answers for this disc were given \
         for, so those answers were not used. The choices below were made without them.";

    #[test]
    fn the_remembered_reason_opens_the_audio_and_the_subtitles_point() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::RememberedStreamsDiffer];
        let doc = sheet(&held, &disc, false);
        assert_eq!(doc.reasons, vec![ReviewReason::RememberedStreamsDiffer]);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Audio, PointKind::Subtitles]);
        for (point, label) in doc.points.iter().zip(["Audio", "Subtitles"]) {
            assert_eq!(point.reasons, vec![ReviewReason::RememberedStreamsDiffer], "{label}");
            assert_eq!(point.sentence, format!("{label}: {REMEMBERED_DIFFER}"));
            assert_eq!(point.title_key.as_deref(), Some(KEY));
            assert!(point.answerable && !point.items.is_empty(), "{label}");
        }
        let text = render(&doc);
        assert!(text.contains(" 2 points need your answer.\n"), "{text}");
        assert!(
            text.contains(
                "1. Audio: this rip lists different tracks than your earlier answers for this disc were given for, so \
                 those answers were not used.\n   The choices below were made without them.\n"
            ),
            "{text}"
        );
        assert!(text.contains("2. Subtitles: this rip lists different tracks"), "{text}");
    }

    #[test]
    fn the_remembered_reason_opens_no_subtitles_point_without_a_subtitle_item() {
        let disc = film_disc();
        let mut held = record(&disc);
        let decision = decided(&mut held);
        decision.reviews = vec![ReviewReason::RememberedStreamsDiffer];
        // Only tracks that are never items are left: dropped for their language or as derived.
        decision.subtitles.kept.clear();
        let doc = sheet(&held, &disc, false);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Audio]);
        assert_eq!(doc.points[0].sentence, format!("Audio: {REMEMBERED_DIFFER}"));
    }

    #[test]
    fn the_remembered_reason_follows_another_reason_of_its_point() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::SubtitleAmbiguous, ReviewReason::RememberedStreamsDiffer];
        let doc = sheet(&held, &disc, false);
        let reasons: Vec<(PointKind, Vec<ReviewReason>)> = doc.points.iter().map(|point| (point.kind, point.reasons.clone())).collect();
        assert_eq!(
            reasons,
            vec![
                (PointKind::Audio, vec![ReviewReason::RememberedStreamsDiffer]),
                (PointKind::Subtitles, vec![ReviewReason::SubtitleAmbiguous, ReviewReason::RememberedStreamsDiffer]),
            ]
        );
        assert_eq!(
            doc.points[1].sentence,
            "Subtitles: two full English tracks that do not match each other. lazymkv cannot tell which one carries the \
             movie's dialogue. This rip lists different tracks than your earlier answers for this disc were given \
             for, so those answers were not used. The choices below were made without them."
        );
    }

    #[test]
    fn every_reason_has_a_plain_sentence() {
        for reason in ReviewReason::ALL {
            let text = sentence(reason);
            assert!(!text.is_empty() && !text.contains('_'), "{reason:?}: {text}");
        }
    }

    /// The library folders plan's sentence 1, for one folder, and the label of its point.
    #[test]
    fn the_folder_question_has_its_sentence_and_its_label() {
        let said = "Your library already has a folder that looks like this one.";
        assert_eq!(sentence(ReviewReason::FolderFound), said);
        let kind = kind_of(ReviewReason::FolderFound);
        assert_eq!(kind, PointKind::Folder);
        let point = point_sentence(kind, &[ReviewReason::FolderFound], &[]);
        assert_eq!(point, "Folder: your library already has a folder that looks like this one.");
    }

    fn event(start: f64, text: &[&str]) -> (f64, Vec<String>) {
        (start, text.iter().map(|line| line.to_string()).collect())
    }

    #[test]
    fn lines_are_taken_at_the_three_moments() {
        let events = vec![event(100.0, &["one"]), event(1500.0, &["two"]), event(3100.0, &["three"]), event(4600.0, &["four"])];
        assert_eq!(sample_lines(&events, 6000.0), vec!["two", "three", "four"]);
    }

    /// Ruling T32-E7: a track whose events all come before the first moment still shows its lines, in time order.
    #[test]
    fn events_before_the_first_moment_still_give_lines() {
        let events = vec![event(1.0, &["one"]), event(3.0, &["two"]), event(6.0, &["three"])];
        assert_eq!(sample_lines(&events, 7150.0), vec!["one", "two", "three"]);
    }

    /// Ruling T32-E7: the moments' choices are filled from the earliest unused events, and shown in time order.
    #[test]
    fn a_sparse_track_fills_from_its_earliest_events() {
        let events = vec![event(10.0, &["early"]), event(5000.0, &["late"])];
        assert_eq!(sample_lines(&events, 6000.0), vec!["early", "late"]);
    }

    #[test]
    fn a_track_with_one_event_gives_one_line() {
        assert_eq!(sample_lines(&[event(5000.0, &["only"])], 6000.0), vec!["only"]);
    }

    #[test]
    fn no_event_with_text_gives_none() {
        assert!(sample_lines(&[], 6000.0).is_empty());
        let blank = vec![event(2000.0, &[]), event(3000.0, &["  ", "\t"]), event(4000.0, &[""])];
        assert!(sample_lines(&blank, 6000.0).is_empty());
        // An event before the first moment is found by the second pass (ruling T32-E7).
        assert_eq!(sample_lines(&[event(10.0, &["early"])], 6000.0), vec!["early"]);
    }

    #[test]
    fn a_line_is_cut_and_cleaned() {
        let long = format!("{}\t\u{1b}{}", "a".repeat(30), "b".repeat(470));
        let lines = sample_lines(&[event(2000.0, &[&long])], 6000.0);
        assert_eq!(lines, vec![format!("{}{}", "a".repeat(30), "b".repeat(30))]);
        assert_eq!(lines[0].chars().count(), LINE_WIDTH);
        let two = sample_lines(&[event(2000.0, &["First part", "second part"])], 6000.0);
        assert_eq!(two, vec!["First part second part"]);
        // The 60 counts characters, not bytes.
        let wide = sample_lines(&[event(2000.0, &[&"é".repeat(100)])], 6000.0);
        assert_eq!(wide[0].chars().count(), 60);
    }

    /// Final review (K-M3): the format characters that turn text around or hide in it (U+200B to U+200F, U+202A to
    /// U+202E, U+2060 to U+2064, U+2066 to U+2069, U+FEFF) are removed, each range at both ends.
    #[test]
    fn a_line_loses_its_direction_and_zero_width_marks() {
        let marks = [
            '\u{200B}', '\u{200F}', '\u{202A}', '\u{202E}', '\u{2060}', '\u{2064}', '\u{2066}', '\u{2069}', '\u{FEFF}',
        ];
        let marked: String = marks.iter().map(|mark| format!("{mark}ab")).collect::<Vec<String>>().join(" ");
        let lines = sample_lines(&[event(2000.0, &[&marked])], 6000.0);
        assert_eq!(lines, vec![vec!["ab"; marks.len()].join(" ")]);
        // A mark alone is nothing to show; letters outside the ranges stay.
        assert_eq!(sample_lines(&[event(2000.0, &["\u{202E}\u{200B}"])], 6000.0), Vec::<String>::new());
        assert_eq!(sample_lines(&[event(2000.0, &["\u{2010}\u{2070}"])], 6000.0), vec!["\u{2010}\u{2070}"]);
    }

    /// The fixture's held job with two lines on each subtitle track and a staged path.
    fn lined_doc(disc: &Disc, held: &JobRecord) -> ReviewDoc {
        let staged = BTreeMap::from([(KEY.to_string(), r"S:\staging\job\rip\t00-00801\title.mkv".to_string())]);
        let lines = BTreeMap::from([
            ((KEY.to_string(), 9), vec!["Where are you going?".to_string(), "[door slams]".to_string()]),
            ((KEY.to_string(), 33), vec!["Hi, I'm the director.".to_string(), "We shot this scene in March.".to_string()]),
        ]);
        let unread = BTreeMap::new();
        let none = BTreeMap::new();
        let nowhere = BTreeSet::new();
        build(&DocInputs {
            record: held,
            disc,
            staged: &staged,
            lines: &lines,
            unread: &unread,
            collisions: &none,
            nothing_at: &nowhere,
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap()
    }

    #[test]
    fn the_sheet_for_two_subtitle_tracks_reads_as_the_design_shows_it() {
        let disc = film_disc();
        let text = render(&lined_doc(&disc, &record(&disc)));
        let expected = "\
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Subtitles: two full English tracks that do not match each other.
   lazymkv cannot tell which one carries the movie's dialogue.

   track 9   English  1,224 lines   \"Where are you going?\" / \"[door slams]\"
   track 33  English  1,410 lines   \"Hi, I'm the director.\" / \"We shot this scene in March.\"
   To watch first: S:\\staging\\job\\rip\\t00-00801\\title.mkv

   As it stands: track 9 regular, track 33 regular.

Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
";
        assert_eq!(text, expected, "\n{text}");
    }

    #[test]
    fn an_unread_track_says_why_in_place_of_lines() {
        let disc = film_disc();
        let text = render(&sheet(&record(&disc), &disc, false));
        assert!(text.contains("track 33  English  1,410 lines   (not read: the time cap was reached)\n"), "{text}");
        assert!(text.contains("track 9   English  1,224 lines   \"Where are you going?\" / \"Wait.\"\n"), "{text}");
    }

    /// A TV disc held for tv_unmapped is a show's sheet (phase 4 design, part 8.1): its episodes point can be
    /// answered, the reason's sentence is the head line's, and no line says the job can only be kept or discarded.
    #[test]
    fn a_tv_unmapped_job_is_a_shows_sheet_with_a_line_per_title() {
        let disc = film_disc();
        let mut held = tv_record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::TvUnmapped];
        let text = render(&sheet(&held, &disc, false));
        let expected = "\
Held since 15 Jan. A TV disc that TheDiscDB does not know. One point needs your answer.

1. Episodes: 1 title is long enough to be an episode.
   The season is not known.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   To check one, play it from: S:/staging/job-1

   Season?  Type a number, or 0 for the specials.
   title 2   1:58:42   episode 1
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
";
        assert_eq!(text, expected, "\n{text}");
        assert!(!text.contains("cannot file episodes"), "{text}");
        assert!(!text.contains("kept as it is or discarded"), "{text}");
    }

    #[test]
    fn a_collision_point_and_a_filed_job_read_sensibly() {
        let disc = film_disc();
        let mut held = record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let collisions = BTreeMap::from([(FINAL.to_string(), "40000000000 bytes, 2026-11-01".to_string())]);
        let doc = doc_with(&held, &disc, false, &collisions).unwrap();
        let text = render(&doc);
        assert!(text.contains(&format!("   the file at {FINAL}   40000000000 bytes, 2026-11-01\n")), "{text}");
        assert!(text.contains(&format!("   As it stands: {FINAL}: not answered.\n")), "{text}");
        assert!(!text.contains("To watch first"), "{text}");
        assert_eq!(
            question(item(&doc, "t00-00801 collision")),
            format!("the file at {FINAL}:  k keep both   r replace the existing file     [Enter = leave unanswered]")
        );
        let mut filed = record(&disc);
        filed.state = State::Filed;
        filed.filed_unix = Some(1_800_001_000);
        decided(&mut filed).reviews = vec![];
        let text = render(&sheet(&filed, &disc, false));
        assert!(text.starts_with("Filed on 15 Jan. Identified by TMDb (0.90). Nothing is open.\n"), "{text}");
        assert!(text.contains("3. Audio: nothing is open here, and each track can still be changed.\n"), "{text}");
        assert!(text.contains("4. Subtitles: "), "{text}");
    }

    #[test]
    fn the_question_line_marks_what_enter_keeps() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, true);
        assert_eq!(
            question(item(&doc, "t00-00801 sub 9")),
            "track 9 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]"
        );
        assert_eq!(
            question(item(&doc, "t00-00801 audio 1")),
            "track 1 is:  k keep   p keep, play by default   c commentary (dropped)   d drop     [Enter = p]"
        );
        assert!(question(item(&doc, "t00-00801 audio 8")).ends_with("[Enter = k]"));
    }

    #[test]
    fn a_letter_the_item_does_not_offer_is_none() {
        let disc = film_disc();
        let doc = sheet(&record(&disc), &disc, true);
        let sub = item(&doc, "t00-00801 sub 9");
        assert_eq!(letter_word(sub, "s"), Some("sdh"));
        assert_eq!(letter_word(sub, "c"), Some("commentary"));
        assert_eq!(letter_word(sub, "k"), None);
        assert_eq!(letter_word(sub, "x"), None);
        assert_eq!(letter_word(item(&doc, "t00-00801 audio 1"), "p"), Some("default"));
        assert_eq!(letter_word(item(&doc, "t00-00801 audio 1"), "r"), None);
        let mut narrowed = sub.clone();
        narrowed.answers = vec!["regular".to_string()];
        assert_eq!(letter_word(&narrowed, "s"), None);
        let mut colliding = record(&disc);
        decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
        let doc = sheet(&colliding, &disc, false);
        let collision = item(&doc, "t00-00801 collision");
        assert_eq!((letter_word(collision, "k"), letter_word(collision, "r")), (Some("keep_both"), Some("replace")));
        assert_eq!(letter_word(collision, "d"), None);
    }

    /// A show's head line (sentence 1) counts its open points in words, and every one can be answered.
    #[test]
    fn the_head_line_of_a_shows_sheet_counts_its_points_in_words() {
        let disc = film_disc();
        let mut held = tv_record(&disc);
        decided(&mut held).reviews = vec![ReviewReason::TvUnmapped, ReviewReason::SubtitleAmbiguous];
        let text = render(&sheet(&held, &disc, false));
        let head = text.lines().next().unwrap();
        assert_eq!(head, "Held since 15 Jan. A TV disc that TheDiscDB does not know. Two points need your answer.");
        decided(&mut held).reviews = vec![ReviewReason::TvUnmapped];
        let text = render(&sheet(&held, &disc, false));
        let head = text.lines().next().unwrap();
        assert_eq!(head, "Held since 15 Jan. A TV disc that TheDiscDB does not know. One point needs your answer.");
    }

    #[test]
    fn a_rip_point_needs_an_answer_and_is_not_for_a_later_version() {
        let disc = film_disc();
        let mut held = record(&disc);
        held.titles[0].rip_reviews = vec![ReviewReason::ReadErrors];
        decided(&mut held).reviews = vec![ReviewReason::ReadErrors];
        let text = render(&sheet(&held, &disc, false));
        let head = text.lines().next().unwrap();
        assert!(head.ends_with("One point needs your answer."), "{head}");
        assert!(!text.contains("later version"), "{text}");
    }

    #[test]
    fn every_printed_sentence_of_an_identity_or_titles_point_ends_with_a_full_stop() {
        let disc = film_disc();
        for reason in [
            ReviewReason::IdentityUnknown,
            ReviewReason::IdentityAmbiguous,
            ReviewReason::TitleAmbiguous,
            ReviewReason::FilmTooShort,
            ReviewReason::UnnamedCut,
            ReviewReason::EpisodeMisnumbered,
            ReviewReason::EpisodeLengthOff,
        ] {
            let mut held = record(&disc);
            held.plan.as_mut().unwrap().reviews = vec![reason];
            decided(&mut held).reviews = vec![reason];
            let text = render(&sheet(&held, &disc, false));
            let block: Vec<&str> = text.lines().skip(2).take_while(|line| !line.is_empty()).collect();
            assert!(!block.is_empty(), "{text}");
            let stands = text.lines().find(|line| line.trim_start().starts_with("As it stands: ")).unwrap();
            assert!(stands.ends_with('.'), "{reason:?}: {stands:?}\n{text}");
            for line in block {
                assert!(line.ends_with('.'), "{reason:?}: {line:?}\n{text}");
            }
        }
    }

    // ---- Titles and the identity (phase 3 pull request 4, Task 5; rulings T34-R9, T34-R10, T34-R12) ----

    /// The fixture's job as a TV disc: its one title an episode with no season, and no path.
    fn tv_record(disc: &Disc) -> JobRecord {
        let mut held = record(disc);
        let plan = held.plan.as_mut().unwrap();
        plan.kind = Kind::Tv;
        // A TV plan's identity is a show (T43-R6): its sheet is a show's.
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 1 });
        let unmapped = crate::plan::tv::Episode { season: None, episodes: vec![], name: None };
        plan.titles[0].role = PlannedRole::Episode(unmapped);
        decided(&mut held).path = None;
        decided(&mut held).reviews = vec![];
        held
    }

    pub(crate) const RIVAL: &str = "t01-00805";

    /// The fixture's disc with a second scan title, 5 (playlist 00805): video, English TrueHD Atmos 7.1 at 1, English
    /// stereo Dolby Digital at 8 and English PGS at 9; 1:40:00, 20 chapters, 30 GB.
    pub(crate) fn rival_disc() -> Disc {
        let other: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS), (8, ENG_AC3_2CH), (9, ENG_PGS)];
        let first: &[(u32, &[(u32, &str)])] = &[
            (0, UHD_VIDEO),
            (1, ENG_TRUEHD_ATMOS),
            (8, ENG_AC3_2CH),
            (9, ENG_PGS),
            (10, ENG_PGS),
            (11, FRA_PGS),
            (33, ENG_PGS),
        ];
        let attrs: &[(u32, &str)] =
            &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
        let attrs_5: &[(u32, &str)] = &[(8, "20"), (9, "1:40:00"), (11, "30000000000"), (16, "00805.mpls"), (26, "4")];
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &[(SCAN_TITLE, attrs, first), (5, attrs_5, other)]))).unwrap()
    }

    /// Two rival titles of one film (T34-R2): the fixture's and scan title 5 as `RIVAL`, both planned as the film with
    /// no edition, both decided onto the fixture's final path, so each decision holds path_collision (T34-R9); the plan
    /// holds title_ambiguous.
    pub(crate) fn rivals(disc: &Disc) -> JobRecord {
        let mut two = record(disc);
        let plan = two.plan.as_mut().unwrap();
        plan.reviews = vec![ReviewReason::TitleAmbiguous];
        plan.titles[0].role = PlannedRole::Feature { edition: None, theatrical: false };
        let mut planned = plan.titles[0].clone();
        (planned.key, planned.title) = (RIVAL.to_string(), 5);
        plan.titles.push(planned);
        decided(&mut two).reviews = vec![ReviewReason::PathCollision];
        let mut second = two.titles[0].clone();
        (second.key, second.scan_title) = (RIVAL.to_string(), 5);
        let decision = second.decision.as_mut().unwrap();
        decision.title_key = RIVAL.to_string();
        decision.subtitles.kept = vec![kept_subtitle(9, 900)];
        decision.subtitles.dropped = vec![];
        (decision.subtitles.full, decision.subtitles.groups) = (vec![9], vec![vec![9]]);
        two.titles.push(second);
        two
    }

    /// The document of `record` with each title's staged file at `S:/staging/job-1/rip/<key>/title.mkv`, the given
    /// colliding files and the job's saved search.
    pub(crate) fn built(
        record: &JobRecord,
        disc: &Disc,
        all: bool,
        collisions: &BTreeMap<String, String>,
        search: Option<&TmdbSearch>,
    ) -> ReviewDoc {
        let staged: BTreeMap<String, String> = record
            .titles
            .iter()
            .map(|title| (title.key.clone(), format!("S:/staging/job-1/rip/{}/title.mkv", title.key)))
            .collect();
        let (lines, unread) = (BTreeMap::new(), BTreeMap::new());
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines: &lines,
            unread: &unread,
            collisions,
            nothing_at: &BTreeSet::new(),
            all,
            rip: RipCheck::Kept,
            search,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap()
    }

    /// A saved search of made-up results: (kind, ID, title, first day).
    fn search_of(results: &[(TmdbKind, i64, &str, &str)]) -> TmdbSearch {
        let result = |(kind, id, title, day): &(TmdbKind, i64, &str, &str)| {
            let (name, date) = (Some(title.to_string()), Some(day.to_string()));
            let movie = *kind == TmdbKind::Movie;
            crate::lookup::tmdb::TmdbSearchResult {
                media_type: kind.as_str().to_string(),
                id: *id,
                title: if movie { name.clone() } else { None },
                name: if movie { None } else { name.clone() },
                original_title: if movie { name.clone() } else { None },
                original_name: if movie { None } else { name },
                release_date: if movie { date.clone() } else { None },
                first_air_date: if movie { None } else { date },
            }
        };
        TmdbSearch { results: results.iter().map(result).collect() }
    }

    /// Six made-up results, the second a TV show.
    pub(crate) fn six_results() -> TmdbSearch {
        search_of(&[
            (TmdbKind::Movie, 900001, "Made Up One", "2001-01-01"),
            (TmdbKind::Tv, 900002, "Made Up Two", "2002-02-02"),
            (TmdbKind::Movie, 900003, "Made Up Three", "2003-03-03"),
            (TmdbKind::Movie, 900004, "Made Up Four", "2004-04-04"),
            (TmdbKind::Movie, 900005, "Made Up Five", "2005-05-05"),
            (TmdbKind::Movie, 900006, "Made Up Six", "2006-06-06"),
        ])
    }

    /// The fixture's job held with identity_unknown: no identity, so no path.
    pub(crate) fn unknown(disc: &Disc) -> JobRecord {
        let mut held = record(disc);
        let plan = held.plan.as_mut().unwrap();
        plan.identity = Identity {
            step: IdentityStep::Nothing,
            confidence: 0.0,
            tmdb: None,
            title: None,
            year: None,
            original_language: None,
            review: Some(ReviewReason::IdentityUnknown),
            plausible: vec![],
            runtime_check: None,
            lookup_pending: false,
            evidence: vec![],
        };
        plan.identity_confidence = 0.0;
        plan.reviews = vec![ReviewReason::IdentityUnknown];
        decided(&mut held).path = None;
        decided(&mut held).reviews = vec![ReviewReason::IdentityUnknown];
        held
    }

    #[test]
    fn the_sheet_of_two_rivals_lists_both_titles_and_their_paths_to_play() {
        let disc = rival_disc();
        let text = render(&built(&rivals(&disc), &disc, false, &BTreeMap::new(), None));
        let expected = "\
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the movie.
   Several titles look alike, or the likeliest one runs far from the movie's length.
   Titles t00-00801 and t01-00805 would be filed as one file.
   Say which is the movie, name the other as a cut, or mark it not wanted.

   title t00-00801   1:58:42   24 chapters   40.0 GB   the movie
   To watch: S:/staging/job-1/rip/t00-00801/title.mkv
   title t01-00805   1:40:00   20 chapters   30.0 GB   the movie
   To watch: S:/staging/job-1/rip/t01-00805/title.mkv

   As it stands: title t00-00801 the movie, title t01-00805 the movie.

Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
";
        assert_eq!(text, expected, "\n{text}");
    }

    #[test]
    fn two_titles_on_one_path_are_part_of_the_titles_point_and_no_collision() {
        let disc = rival_disc();
        // Even with a file of someone else's at the path, the shared path is the titles point's (T34-R9).
        let collisions = BTreeMap::from([(FINAL.to_string(), "1 bytes, 2026-11-01".to_string())]);
        let doc = built(&rivals(&disc), &disc, false, &collisions, None);
        let items = doc.titles.iter().flat_map(|title| &title.items);
        assert!(items.clone().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!((point.kind, point.title_key.as_deref(), point.answerable), (PointKind::Titles, None, true));
        assert_eq!(point.reasons, vec![ReviewReason::TitleAmbiguous, ReviewReason::PathCollision]);
        assert_eq!(point.items, vec!["t00-00801 title", "t01-00805 title"]);
        let shared = "Titles t00-00801 and t01-00805 would be filed as one file. Say which is the movie, name the \
                      other as a cut, or mark it not wanted.";
        assert!(point.sentence.ends_with(shared), "{}", point.sentence);
        // Each title's item is the first of its items, standing as the film, with its path to play.
        for (title, key, scan) in [(&doc.titles[0], KEY, SCAN_TITLE), (&doc.titles[1], RIVAL, 5)] {
            let first = &title.items[0];
            assert_eq!((first.id.clone(), first.kind, first.title), (format!("{key} title"), ItemKind::Title, scan));
            assert_eq!((first.stands.as_str(), title.role.as_str()), ("feature", "feature"));
            assert_eq!(first.path.as_deref(), Some(format!("S:/staging/job-1/rip/{key}/title.mkv").as_str()));
            assert_eq!(first.stream, None);
        }
        // The same path alone on a title with a file there is the ordinary collision.
        let mut one = record(&disc);
        decided(&mut one).reviews = vec![ReviewReason::PathCollision];
        let doc = built(&one, &disc, false, &collisions, None);
        assert_eq!(doc.points.iter().map(|point| point.kind).collect::<Vec<_>>(), vec![PointKind::Collision]);
        // Without the shared path the titles point has no second sentence.
        let mut apart = rivals(&disc);
        let other = apart.titles[1].decision.as_mut().unwrap();
        other.path.as_mut().unwrap().path = "M:/Movies/F (2000)/other.mkv".to_string();
        other.reviews = vec![];
        decided(&mut apart).reviews = vec![];
        let doc = built(&apart, &disc, false, &BTreeMap::new(), None);
        assert_eq!(doc.points[0].reasons, vec![ReviewReason::TitleAmbiguous]);
        assert!(!doc.points[0].sentence.contains("one file"), "{}", doc.points[0].sentence);
    }

    /// What the label's search found: a film the name's list holds, one it does not, a person, one that is the label
    /// with an accent, and four more.
    fn label_results() -> TmdbSearch {
        let mut found = search_of(&[
            (TmdbKind::Movie, 900003, "Made Up Three", "2003-03-03"),
            (TmdbKind::Movie, 900011, "Made Up Cafes", "2011-01-01"),
            (TmdbKind::Movie, 900012, "Somebody", "2012-01-01"),
            (TmdbKind::Tv, 900013, "Made Up Café", "2013-01-01"),
            (TmdbKind::Movie, 900014, "Another One", "2014-01-01"),
            (TmdbKind::Movie, 900015, "Another Two", "2015-01-01"),
            (TmdbKind::Movie, 900016, "Another Three", "2016-01-01"),
            (TmdbKind::Movie, 900017, "Another Four", "2017-01-01"),
        ]);
        found.results[2].media_type = "person".to_string();
        found
    }

    /// The name a volume label gives.
    fn label(text: &str) -> DiscName {
        crate::lookup::name::disc_name(None, Some(text)).unwrap()
    }

    /// A label whose title ends in a tag word (`Piranha 3D`) is searched without it, so the title with the tag comes
    /// first, then the title without it, however far down TMDb lists them.
    #[test]
    fn a_labels_title_with_its_tag_comes_first() {
        let disc = film_disc();
        let mut doc = built(&unknown(&disc), &disc, false, &BTreeMap::new(), Some(&TmdbSearch::default()));
        let mut found = six_results();
        found.results.extend(
            search_of(&[
                (TmdbKind::Movie, 900021, "Made Up", "1978-01-01"),
                (TmdbKind::Movie, 900022, "Made Up 3D", "2010-01-01"),
            ])
            .results,
        );
        add_label_results(&mut doc, &label("MADE_UP_3D"), Ok(&found));
        let ids: Vec<i64> = doc.identity.candidates.iter().map(|each| each.id).collect();
        assert_eq!(ids, [900022, 900021, 900001, 900002, 900003]);
    }

    #[test]
    fn the_labels_results_come_after_the_names_and_say_so() {
        let disc = film_disc();
        let held = unknown(&disc);
        let mut doc = built(&held, &disc, false, &BTreeMap::new(), Some(&six_results()));
        let before = doc.identity.candidates.clone();
        add_label_results(&mut doc, &label("MADE_UP_CAFE"), Ok(&label_results()));
        let listed = &doc.identity.candidates;
        assert_eq!(listed[..5], before[..], "the name's rows keep their numbers");
        let added: Vec<(i64, bool)> = listed[5..].iter().map(|each| (each.id, each.by_label)).collect();
        assert_eq!(added, [(900013, true), (900011, true), (900014, true), (900015, true), (900016, true)]);
        assert!(before.iter().all(|each| !each.by_label));
        let text = render(&doc);
        assert!(text.contains("   5. movie   Made Up Five (2005)   TMDb 900005\n"), "{text}");
        assert!(
            text.contains("   6. TV show   Made Up Café (2013)   TMDb 900013   <- found by the disc's label\n"),
            "{text}"
        );
        // A number of such a row answers with that film, as the terminal reads it on its own copy of the sheet.
        let answers = answers_of(&doc, &[(IDENTITY_ID.to_string(), "7".to_string())]).unwrap();
        assert_eq!(answers.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900011 }));
        // Where the name was not searched, or found nothing, they are the whole list.
        let mut alone = built(&held, &disc, false, &BTreeMap::new(), Some(&TmdbSearch::default()));
        add_label_results(&mut alone, &label("MADE_UP_CAFE"), Ok(&label_results()));
        assert_eq!((alone.identity.candidates.len(), alone.identity.candidates[0].id), (5, 900013));
        assert!(!render(&alone).contains(NO_SEARCH_RESULT), "{}", render(&alone));
    }

    #[test]
    fn a_label_that_finds_nothing_changes_nothing_and_no_answer_is_said() {
        let disc = film_disc();
        let held = unknown(&disc);
        let sheet = built(&held, &disc, false, &BTreeMap::new(), Some(&TmdbSearch::default()));
        let mut doc = sheet.clone();
        add_label_results(&mut doc, &label("MADE_UP_CAFE"), Ok(&TmdbSearch::default()));
        assert_eq!(doc, sheet);
        add_label_results(&mut doc, &label("MADE_UP_CAFE"), Err("no answer within 10 s".to_string()));
        let text = render(&doc);
        assert!(
            text.contains(
                "   TMDb gave no result for the disc's own name.\n   TMDb did not answer the search for the disc's \
                 label (no answer within 10 s).\n\n   As it stands:"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_sheet_of_a_job_with_no_identity_lists_what_tmdb_found() {
        let disc = film_disc();
        let held = unknown(&disc);
        let found = six_results();
        let text = render(&built(&held, &disc, false, &BTreeMap::new(), Some(&found)));
        let expected = "\
Held since 15 Jan. Identified by no database (0.00). One point needs your answer.

1. Which movie: lazymkv could not tell which movie this disc holds.
   Neither the disc's name nor the movie databases named it.

   1. movie   Made Up One (2001)   TMDb 900001
   2. TV show   Made Up Two (2002)   TMDb 900002
   3. movie   Made Up Three (2003)   TMDb 900003
   4. movie   Made Up Four (2004)   TMDb 900004
   5. movie   Made Up Five (2005)   TMDb 900005

   As it stands: not known.
";
        assert_eq!(text, expected, "\n{text}");
        // A saved search with no result says so (T34-E8).
        let empty = TmdbSearch::default();
        let text = render(&built(&held, &disc, false, &BTreeMap::new(), Some(&empty)));
        let expected = "\
Held since 15 Jan. Identified by no database (0.00). One point needs your answer.

1. Which movie: lazymkv could not tell which movie this disc holds.
   Neither the disc's name nor the movie databases named it.

   TMDb gave no result for the disc's own name.

   As it stands: not known.
";
        assert_eq!(text, expected, "\n{text}");
        // With no saved search there is no list and no line about TMDb (T34-E8).
        let text = render(&built(&held, &disc, false, &BTreeMap::new(), None));
        let expected = "\
Held since 15 Jan. Identified by no database (0.00). One point needs your answer.

1. Which movie: lazymkv could not tell which movie this disc holds.
   Neither the disc's name nor the movie databases named it.

   As it stands: not known.
";
        assert_eq!(text, expected, "\n{text}");
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        assert_eq!((doc.points[0].items.clone(), doc.points[0].answerable), (vec![IDENTITY_ID.to_string()], true));
    }

    #[test]
    fn the_identity_list_is_the_plausible_results_or_the_first_five() {
        let disc = film_disc();
        let found = six_results();
        let candidate =
            |kind, id, title: &str, year| {
                let title = title.to_string();
                IdentityCandidate { kind, id, title, year: Some(year), last_filed: false, by_label: false }
            };
        let mut held = unknown(&disc);
        // The plausible results in the search's order, whatever order the plan lists them in.
        let film = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
        let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900002 };
        held.plan.as_mut().unwrap().identity.plausible = vec![film(900004), show];
        let doc = built(&held, &disc, false, &BTreeMap::new(), Some(&found));
        let expected = vec![
            candidate(TmdbKind::Tv, 900002, "Made Up Two", 2002),
            candidate(TmdbKind::Movie, 900004, "Made Up Four", 2004),
        ];
        assert_eq!(doc.identity.candidates, expected);
        // A plausible identity the search lacks is left out; when none is in the search, the first five.
        held.plan.as_mut().unwrap().identity.plausible = vec![film(900099)];
        let doc = built(&held, &disc, false, &BTreeMap::new(), Some(&found));
        let ids: Vec<i64> = doc.identity.candidates.iter().map(|each| each.id).collect();
        assert_eq!(ids, vec![900001, 900002, 900003, 900004, 900005]);
        assert_eq!(doc.identity.candidates[0], candidate(TmdbKind::Movie, 900001, "Made Up One", 2001));
        // No saved search, or one with no result: no list.
        assert_eq!(built(&held, &disc, false, &BTreeMap::new(), None).identity.candidates, vec![]);
        let empty = TmdbSearch::default();
        assert_eq!(built(&held, &disc, false, &BTreeMap::new(), Some(&empty)).identity.candidates, vec![]);
        // The plan's identity is on the document too.
        let known = built(&record(&disc), &disc, false, &BTreeMap::new(), Some(&found));
        assert_eq!(known.identity.tmdb, Some(film(1)));
        assert_eq!(built(&held, &disc, false, &BTreeMap::new(), None).identity.tmdb, None);
    }

    #[test]
    fn a_film_found_without_the_marks_of_the_name_is_listed_first_and_the_other_results_after_it() {
        // Finding H1 of phase 4b: the shorter name may find the wrong film, so the sheet hides no other result.
        let disc = film_disc();
        let found = six_results();
        let mut held = unknown(&disc);
        let mut ids = |raw: &str, plausible: &[i64]| -> Vec<i64> {
            let plan = held.plan.as_mut().unwrap();
            plan.evidence.name = disc_name(Some(raw), None);
            plan.identity.plausible =
                plausible.iter().map(|id| TmdbIdentity { kind: TmdbKind::Movie, id: *id }).collect();
            let doc = built(&held, &disc, false, &BTreeMap::new(), Some(&found));
            doc.identity.candidates.iter().map(|each| each.id).collect()
        };
        assert_eq!(ids("Made Up Four (Extended)", &[900004]), [900004, 900001, 900002, 900003, 900005]);
        // The whole name finds it: as before, only the plausible ones.
        assert_eq!(ids("Made Up Four", &[900004]), [900004]);
        // The plan's plausible result came from another search than the name's.
        assert_eq!(ids("Made Up Four (Extended)", &[900003]), [900003]);
    }

    /// A TV job is no longer only kept or discarded: each ripped title has an episode item in place of its title
    /// item, and every point can be answered.
    #[test]
    fn a_tv_jobs_titles_are_episode_lines_that_can_be_answered() {
        let disc = film_disc();
        let mut unmapped = tv_record(&disc);
        decided(&mut unmapped).reviews = vec![ReviewReason::TvUnmapped];
        let mapped = tv_record(&disc);
        for (held, all) in [(&unmapped, false), (&unmapped, true), (&mapped, false), (&mapped, true)] {
            let doc = built(held, &disc, all, &BTreeMap::new(), None);
            assert!(doc.tv && doc.show.is_some(), "all {all}");
            assert!(doc.points.iter().all(|point| point.answerable), "all {all}: {:?}", doc.points);
            let kinds: Vec<ItemKind> = doc.titles[0].items.iter().map(|item| item.kind).collect();
            assert!(kinds.contains(&ItemKind::Episode) && !kinds.contains(&ItemKind::Title), "{kinds:?}");
            assert_eq!(doc.titles[0].role, "episode");
            let line = doc.titles[0].episode.as_ref().unwrap();
            assert_eq!((line.episodes.clone(), line.suggested), (vec![1], true), "all {all}");
        }
        let doc = built(&unmapped, &disc, false, &BTreeMap::new(), None);
        let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert_eq!(titles.reasons, vec![ReviewReason::TvUnmapped]);
        assert_eq!(titles.items, vec!["t00-00801 episode".to_string()]);
        // A TV disc held with no reason still shows its episodes point: its line is a suggestion that nothing
        // stands for.
        let doc = built(&mapped, &disc, false, &BTreeMap::new(), None);
        let kinds: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(kinds, vec![(PointKind::Titles, true)]);
        assert!(render(&doc).starts_with("Held since 15 Jan. A TV disc that TheDiscDB does not know. One point needs \
             your answer.\n"));
        // A film never has an episode line.
        let film = built(&record(&disc), &disc, false, &BTreeMap::new(), None);
        assert!(!film.tv && film.show.is_none() && film.titles[0].episode.is_none());
    }

    #[test]
    fn a_filed_job_lists_its_identity_and_titles_and_none_is_open() {
        let disc = film_disc();
        let found = search_of(&[(TmdbKind::Movie, 1, "F", "2000-01-01")]);
        let mut filed = filed_record(&disc);
        filed.plan.as_mut().unwrap().identity.plausible = vec![TmdbIdentity { kind: TmdbKind::Movie, id: 1 }];
        let doc = built(&filed, &disc, false, &BTreeMap::new(), Some(&found));
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Identity, PointKind::Titles, PointKind::Audio, PointKind::Subtitles]);
        assert!(doc.points.iter().all(|point| point.reasons.is_empty() && point.answerable), "{:?}", doc.points);
        assert_eq!(doc.points[0].items, vec![IDENTITY_ID]);
        assert_eq!(doc.points[1].items, vec!["t00-00801 title"]);
        let text = render(&doc);
        assert!(text.starts_with("Filed on 15 Jan. Identified by TMDb (0.90). Nothing is open.\n"), "{text}");
        let identity = "\
1. Which movie: nothing is open here, and the movie can still be changed.

   1. movie   F (2000)   TMDb 1

   As it stands: movie F (2000), TMDb 1.

2. Titles: nothing is open here, and each title can still be changed.

   title t00-00801   1:58:42   24 chapters   40.0 GB   the movie
   To watch: S:/staging/job-1/rip/t00-00801/title.mkv

   As it stands: title t00-00801 the movie.

3. Audio: ";
        assert!(text.contains(identity), "{text}");
        // A held job shows both with all, and neither is open there either.
        let doc = built(&record(&disc), &disc, true, &BTreeMap::new(), None);
        let kinds: Vec<(PointKind, bool)> =
            doc.points.iter().map(|point| (point.kind, point.reasons.is_empty())).collect();
        assert_eq!(kinds[..2], [(PointKind::Identity, true), (PointKind::Titles, true)]);
    }

    #[test]
    fn a_title_that_is_not_wanted_shows_so_and_has_no_track_item() {
        let disc = rival_disc();
        let mut two = rivals(&disc);
        decided(&mut two).reviews = vec![];
        two.plan.as_mut().unwrap().reviews = vec![];
        // The first is a named cut, by the decision's name over the plan's; the second is not wanted (T34-R5).
        let named = PlannedRole::Feature { edition: Some("Made Up".to_string()), theatrical: false };
        two.plan.as_mut().unwrap().titles[0].role = named;
        decided(&mut two).edition = Some("Made Up Cut".to_string());
        two.plan.as_mut().unwrap().titles[1].role = PlannedRole::NotWanted;
        two.titles[1].decision = None;
        let doc = built(&two, &disc, true, &BTreeMap::new(), None);
        assert_eq!((doc.titles[0].role.as_str(), doc.titles[1].role.as_str()), ("cut Made Up Cut", "not_wanted"));
        let ids: Vec<&str> = doc.titles[1].items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, vec!["t01-00805 title"]);
        assert_eq!(doc.titles[1].items[0].stands, "not_wanted");
        assert!(doc.points.iter().all(|point| point.title_key.as_deref() != Some(RIVAL)), "{:?}", doc.points);
        let text = render(&doc);
        let cut = "   title t00-00801   1:58:42   24 chapters   40.0 GB   the cut \"Made Up Cut\"\n";
        assert!(text.contains(cut), "{text}");
        assert!(text.contains("   title t01-00805   1:40:00   20 chapters   30.0 GB   not wanted\n"), "{text}");
        let stands = "As it stands: title t00-00801 the cut \"Made Up Cut\", title t01-00805 not wanted.\n";
        assert!(text.contains(stands), "{text}");
        // A cut that is the theatrical one, or a feature with no name, is the film.
        two.plan.as_mut().unwrap().titles[0].role = PlannedRole::Feature { edition: None, theatrical: true };
        assert_eq!(built(&two, &disc, true, &BTreeMap::new(), None).titles[0].role, "feature");
        decided(&mut two).edition = None;
        two.plan.as_mut().unwrap().titles[0].role = PlannedRole::Feature { edition: None, theatrical: false };
        assert_eq!(built(&two, &disc, true, &BTreeMap::new(), None).titles[0].role, "feature");
    }

    /// An extra is never taken for the film, also on the sheet of a job without the answers, which has a line for it.
    #[test]
    fn an_extra_is_never_sent_as_the_film() {
        let disc = rival_disc();
        let mut two = rivals(&disc);
        decided(&mut two).reviews = vec![];
        let plan = two.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.titles[1].role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        two.titles[1].decision = None;
        let doc = built(&two, &disc, true, &BTreeMap::new(), None);
        assert_eq!((doc.titles[1].role.as_str(), doc.titles[1].items[0].stands.as_str()), ("extra", "extra"));
        assert!(doc.points.iter().all(|point| point.title_key.as_deref() != Some(RIVAL)), "{:?}", doc.points);
        assert!(render(&doc).contains("title t01-00805 an extra.\n"));
        // Naming the film names the extra as it stands.
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "cut Extended Cut")])).unwrap().overrides;
        assert_eq!(answers.titles, vec![entry(SCAN_TITLE, cut("Extended Cut")), entry(SECOND, TitleRole::Extra)]);
        assert_eq!(check(&doc, &answers), Ok(()));
        // An extra alone is nothing to file.
        let alone = roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, TitleRole::Extra)]);
        let refused = "the answers leave no title to file: at least one title must be the movie or a named cut";
        assert_eq!(check(&doc, &alone), Err(refused.to_string()));
    }

    // ---- Answers for titles and the identity (phase 3 pull request 4, Task 6; T34-R8, T34-R11, question 1) ----

    pub(crate) const FIRST_ID: &str = "t00-00801 title";
    pub(crate) const SECOND_ID: &str = "t01-00805 title";
    /// The scan title of `RIVAL`.
    const SECOND: u32 = 5;

    /// The sheet of `rivals`: two titles, both standing as the film.
    pub(crate) fn rival_sheet(disc: &Disc) -> ReviewDoc {
        built(&rivals(disc), disc, false, &BTreeMap::new(), None)
    }

    /// The sheet of two titles that stand as the cut "Made Up Cut" (the first) and not wanted (the second).
    pub(crate) fn cut_and_not_wanted(disc: &Disc) -> ReviewDoc {
        let mut two = rivals(disc);
        decided(&mut two).reviews = vec![];
        let plan = two.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.titles[0].role = PlannedRole::Feature { edition: Some("Made Up".to_string()), theatrical: false };
        plan.titles[1].role = PlannedRole::NotWanted;
        decided(&mut two).edition = Some("Made Up Cut".to_string());
        two.titles[1].decision = None;
        built(&two, disc, false, &BTreeMap::new(), None)
    }

    fn entry(title: u32, role: TitleRole) -> TitleOverrideEntry {
        TitleOverrideEntry { title, role }
    }

    fn cut(name: &str) -> TitleRole {
        TitleRole::Cut { edition: name.to_string() }
    }

    fn roles(entries: Vec<TitleOverrideEntry>) -> Overrides {
        Overrides { titles: entries, ..Overrides::default() }
    }

    pub(crate) fn tv_sheet(disc: &Disc) -> ReviewDoc {
        let mut unmapped = tv_record(disc);
        decided(&mut unmapped).reviews = vec![ReviewReason::TvUnmapped];
        built(&unmapped, disc, false, &BTreeMap::new(), None)
    }

    /// The sheet of a job with no identity and the six made-up results: the first five are listed, the second a TV
    /// show.
    pub(crate) fn identity_sheet(disc: &Disc) -> ReviewDoc {
        built(&unknown(disc), disc, false, &BTreeMap::new(), Some(&six_results()))
    }

    #[test]
    fn title_words_become_title_roles() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "feature"), (SECOND_ID, "cut Extended Cut")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut("Extended Cut"))];
        assert_eq!(answers.overrides.titles, expected);
        assert_eq!(answers.overrides.identity, None);
        assert!(answers.labels.is_empty());
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // The name is sanitised as a cut's name is, and not cut.
        let answers = answers_of(&doc, &words(&[(SECOND_ID, "cut  Extended: Cut ")])).unwrap();
        assert_eq!(answers.overrides.titles[1], entry(SECOND, cut("Extended - Cut")));
        // not_wanted is the role `ignored`; feature is the film, whatever the title stood as.
        let doc = cut_and_not_wanted(&disc);
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "not_wanted"), (SECOND_ID, "feature")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, TitleRole::Feature)];
        assert_eq!(answers.overrides.titles, expected);
        // A word the item does not offer is refused, as for a track.
        assert_eq!(
            answers_of(&doc, &words(&[(FIRST_ID, "episodes")])).map(|_| ()),
            Err("\"episodes\" is not an answer for t00-00801 title (feature, cut, not_wanted)".to_string())
        );
        // A cut with no name, with path characters only, or with 33 characters is refused naming the title.
        let refused = Err("title 5's cut needs a name of 1 to 32 characters".to_string());
        for word in ["cut", "cut ", "cut ///", &format!("cut {}", "a".repeat(33))] {
            assert_eq!(answers_of(&doc, &words(&[(SECOND_ID, word)])).map(|_| ()), refused, "{word:?}");
        }
        assert!(answers_of(&doc, &words(&[(SECOND_ID, &format!("cut {}", "a".repeat(32)))])).is_ok());
        // A word that names the same role as the title stands as gives nothing.
        let stands = words(&[(FIRST_ID, "cut Made Up Cut"), (SECOND_ID, "not_wanted")]);
        let named = stands.iter().cloned().collect();
        let same = answers_of(&doc, &stands).unwrap();
        assert_eq!(same, Answers { overrides: Overrides::default(), labels: vec![], named });
    }

    #[test]
    fn naming_one_title_fills_the_others_with_how_they_stand() {
        let disc = rival_disc();
        // Two titles standing as the film: naming the second a cut gives the first as it stands.
        let doc = rival_sheet(&disc);
        let answers = answers_of(&doc, &words(&[(SECOND_ID, "cut Extended Cut")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut("Extended Cut"))];
        assert_eq!(answers.overrides.titles, expected);
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "not_wanted")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, TitleRole::Feature)];
        assert_eq!(answers.overrides.titles, expected);
        // A cut and a title not wanted keep their roles and their name.
        let doc = cut_and_not_wanted(&disc);
        let answers = answers_of(&doc, &words(&[(SECOND_ID, "feature")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, cut("Made Up Cut")), entry(SECOND, TitleRole::Feature)];
        assert_eq!(answers.overrides.titles, expected);
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "feature")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, TitleRole::Ignored)];
        assert_eq!(answers.overrides.titles, expected);
        // Naming no title, or naming one as it stands, leaves the titles out.
        for given in [vec![], vec![(SECOND_ID, "not_wanted")]] {
            let answers = answers_of(&doc, &words(&given)).unwrap();
            assert!(answers.overrides.titles.is_empty(), "{given:?}");
        }
        // A track answer alone does not name a title.
        let answers = answers_of(&doc_of_all(&film_disc()), &words(&[("t00-00801 audio 8", "default")])).unwrap();
        assert!(answers.overrides.titles.is_empty());
        // The identity word is no title word, and the two together give both.
        let both = answers_of(&doc, &words(&[(SECOND_ID, "feature"), (IDENTITY_ID, "movie 900001")])).unwrap();
        assert_eq!(both.overrides.titles.len(), 2);
        assert_eq!(both.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }));
    }

    #[test]
    fn an_identity_word_or_a_list_number_becomes_the_identity() {
        let disc = film_disc();
        let doc = identity_sheet(&disc);
        assert_eq!(doc.identity.candidates[0].id, 900001);
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
        for word in ["movie 900001", "1", " 1 ", "movie  900001"] {
            let answers = answers_of(&doc, &words(&[(IDENTITY_ID, word)])).unwrap();
            assert_eq!(answers.overrides.identity, Some(film), "{word:?}");
            assert_eq!(check(&doc, &answers.overrides), Ok(()));
        }
        // A film that is not on the list, and the fifth entry of the list.
        let answers = answers_of(&doc, &words(&[(IDENTITY_ID, "movie 42")])).unwrap();
        assert_eq!(answers.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 42 }));
        let answers = answers_of(&doc, &words(&[(IDENTITY_ID, "5")])).unwrap();
        assert_eq!(answers.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900005 }));
        // The answer to an identity that stands as that film is still an answer: the owner confirms it.
        let known = built(&record(&disc), &disc, true, &BTreeMap::new(), None);
        let answers = answers_of(&known, &words(&[(IDENTITY_ID, "movie 1")])).unwrap();
        assert_eq!(answers.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }));
        // Refused: 0, a number past the list, a word that is neither "movie" nor "tv", and a bad ID.
        let not_an_answer = |word: &str| {
            format!(
                "\"{word}\" is not an answer for identity (a number of the list, or \"movie\" or \"tv\" and a TMDb ID)"
            )
        };
        let refused = ["film 9", "tv", "tv 0", "movie", "movie x", "movie 0", "movie -3", "movie 1 2", "", "one", "-1"];
        for word in refused.into_iter().chain(["1.5"]) {
            let refused = answers_of(&doc, &words(&[(IDENTITY_ID, word)])).map(|_| ());
            assert_eq!(refused, Err(not_an_answer(word)), "{word:?}");
        }
        assert_eq!(
            answers_of(&doc, &words(&[(IDENTITY_ID, "0")])).map(|_| ()),
            Err("0 is not a number of the list (it has 5)".to_string())
        );
        assert_eq!(
            answers_of(&doc, &words(&[(IDENTITY_ID, "6")])).map(|_| ()),
            Err("6 is not a number of the list (it has 5)".to_string())
        );
        assert_eq!(
            answers_of(&known, &words(&[(IDENTITY_ID, "1")])).map(|_| ()),
            Err("1 is not a number of the list (it is empty)".to_string())
        );
        // A TV show of the list, and one given by its ID, are taken (phase 4 pull request 3, T43-R7); `check` says
        // whether the sheet is a show's.
        let show = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 900002 });
        assert_eq!(answers_of(&doc, &words(&[(IDENTITY_ID, "2")])).unwrap().overrides.identity, show);
        assert_eq!(answers_of(&doc, &words(&[(IDENTITY_ID, "tv 900002")])).unwrap().overrides.identity, show);
        // A later word for the identity replaces an earlier one.
        let later = answers_of(&doc, &words(&[(IDENTITY_ID, "1"), (IDENTITY_ID, "3")])).unwrap();
        assert_eq!(later.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900003 }));
    }

    /// Phase 4's sentences 22 and 23: a film's sheet takes no episode, beside a film role or alone.
    #[test]
    fn episodes_are_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let episodes = TitleRole::Episodes { season: 1, episodes: vec![2] };
        let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, episodes.clone())]);
        let mixed = "job job-1: the answers mix movie roles and episodes. A disc is filed as a movie or as a show.";
        assert_eq!(check(&doc, &given), Err(mixed.to_string()));
        let alone = roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, episodes)]);
        let films = "job job-1: a movie's titles take movie roles, not episode numbers.";
        assert_eq!(check(&doc, &alone), Err(films.to_string()));
    }

    #[test]
    fn a_title_the_sheet_lacks_is_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let ignored = |title| entry(title, TitleRole::Ignored);
        let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), ignored(SECOND), ignored(7)]);
        let refused = "the answers name title 7, which this job did not rip: to file it, rip the disc again \
                       (rip-again)";
        assert_eq!(check(&doc, &given), Err(refused.to_string()));
        // A title of another scan is lacking on a sheet of one title too.
        let one = film_disc();
        let doc = built(&record(&one), &one, false, &BTreeMap::new(), None);
        let elsewhere = roles(vec![entry(4, TitleRole::Feature)]);
        assert_eq!(check(&doc, &elsewhere), Err(refused.replace("title 7", "title 4")));
        // Two entries for one title name its item twice.
        let twice = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SCAN_TITLE, TitleRole::Ignored)]);
        assert_eq!(check(&doc, &twice), Err("the answers name t00-00801 title twice".to_string()));
    }

    #[test]
    fn a_title_without_a_role_is_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let refused = |number: u32, key: &str| {
            Err(format!(
                "the answers do not say what title {number} ({key}) is: once one title has a role, \
                 every title needs one"
            ))
        };
        assert_eq!(check(&doc, &roles(vec![entry(SCAN_TITLE, TitleRole::Feature)])), refused(5, "t01-00805"));
        assert_eq!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Feature)])), refused(2, "t00-00801"));
        // No title answered is not an answer to this.
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
    }

    #[test]
    fn answers_that_leave_nothing_are_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let nothing = roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, TitleRole::Ignored)]);
        let refused = "the answers leave no title to file: at least one title must be the movie or a named cut";
        assert_eq!(check(&doc, &nothing), Err(refused.to_string()));
        for wanted in [TitleRole::Feature, cut("Extended Cut")] {
            let one = roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, wanted)]);
            assert_eq!(check(&doc, &one), Ok(()));
        }
    }

    #[test]
    fn a_cut_without_a_name_and_a_name_of_33_characters_are_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        for name in ["", "   ", "///", &"a".repeat(33)] {
            let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut(name))]);
            let refused = "title 5's cut needs a name of 1 to 32 characters";
            assert_eq!(check(&doc, &given), Err(refused.to_string()), "{name:?}");
        }
        let first = roles(vec![entry(SCAN_TITLE, cut("")), entry(SECOND, TitleRole::Feature)]);
        assert_eq!(check(&doc, &first), Err("title 2's cut needs a name of 1 to 32 characters".to_string()));
        // 32 characters pass, and so does a name that the sanitising shortens to 32.
        for name in ["a".repeat(32), format!("{}/////", "a".repeat(32))] {
            let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut(&name))]);
            assert_eq!(check(&doc, &given), Ok(()), "{name:?}");
        }
    }

    #[test]
    fn two_films_and_two_cuts_of_one_name_are_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let refused = Err("titles 2 and 5 are given the same role and name, so both would be one file".to_string());
        let films = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, TitleRole::Feature)]);
        assert_eq!(check(&doc, &films), refused);
        // Two cuts of one name, without regard to case or to what the sanitising removes.
        let same =
            [("Extended Cut", "Extended Cut"), ("Extended Cut", "EXTENDED  cut"), ("Extended: Cut", "extended - cut")];
        for (a, b) in same {
            let cuts = roles(vec![entry(SCAN_TITLE, cut(a)), entry(SECOND, cut(b))]);
            assert_eq!(check(&doc, &cuts), refused, "{a:?} {b:?}");
        }
        // Whatever the order of the entries, the lower title number is named first.
        let reversed = roles(vec![entry(SECOND, TitleRole::Feature), entry(SCAN_TITLE, TitleRole::Feature)]);
        assert_eq!(check(&doc, &reversed), refused);
        // Different names, a film and a cut of another name, and a title not wanted beside either are fine.
        let apart = roles(vec![entry(SCAN_TITLE, cut("Extended Cut")), entry(SECOND, cut("Director's Cut"))]);
        assert_eq!(check(&doc, &apart), Ok(()));
        let film_and_cut = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut("Extended Cut"))]);
        assert_eq!(check(&doc, &film_and_cut), Ok(()));
        let ignored = roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, TitleRole::Feature)]);
        assert_eq!(check(&doc, &ignored), Ok(()));
    }

    #[test]
    fn a_cut_named_as_the_theatrical_cut_beside_the_film_is_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let refused = Err("titles 2 and 5 are given the same role and name, so both would be one file".to_string());
        for name in ["Theatrical Cut", "theatrical version", "The Theatrical Release"] {
            let film_first = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut(name))]);
            assert_eq!(check(&doc, &film_first), refused, "{name:?}");
            let film_last = roles(vec![entry(SCAN_TITLE, cut(name)), entry(SECOND, TitleRole::Feature)]);
            assert_eq!(check(&doc, &film_last), refused, "{name:?}");
        }
        // Without a film beside it, or beside a cut of another name, the theatrical cut is a name like any other.
        let alone = roles(vec![entry(SCAN_TITLE, cut("Theatrical Cut")), entry(SECOND, TitleRole::Ignored)]);
        assert_eq!(check(&doc, &alone), Ok(()));
        let beside = roles(vec![entry(SCAN_TITLE, cut("Theatrical Cut")), entry(SECOND, cut("Extended Cut"))]);
        assert_eq!(check(&doc, &beside), Ok(()));
    }

    /// A show given on a film's sheet is refused with sentence 23 of phase 4: the sheet it is checked against offers
    /// film roles (the engine builds the sheet for the show given, Task 7).
    #[test]
    fn a_tv_identity_is_refused() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let identity = |kind| Overrides { identity: Some(TmdbIdentity { kind, id: 900002 }), ..Overrides::default() };
        let show = identity(TmdbKind::Tv);
        let refused = Err("job job-1: a show's titles take episode numbers, not movie roles.".to_string());
        assert_eq!(check(&doc, &show), refused);
        assert_eq!(check(&doc, &identity(TmdbKind::Movie)), Ok(()));
        // It is refused before any title answer is read.
        let episodes = TitleRole::Episodes { season: 1, episodes: vec![1] };
        let both = Overrides { titles: vec![entry(SECOND, episodes)], ..show };
        assert_eq!(check(&doc, &both), refused);
    }

    /// A TV job's answers are checked as its sheet says (phase 4 pull request 3, Task 5): its tracks are answered as a
    /// film's once its title has an episode, a show is taken and a film refused (sentence 23's other form), an episode
    /// is taken, a film's role refused (sentence 23), and nothing at all while its line is a suggestion (24).
    #[test]
    fn a_tv_jobs_answers_are_checked_as_the_sheet_says() {
        let disc = film_disc();
        let doc = tv_sheet(&disc);
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
        let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900002 };
        let tracks = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 9, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        let no_number = Err("job job-1 has titles with no episode number yet. Answer them with: lazymkvctl review job-1"
            .to_string());
        assert_eq!(check(&doc, &Overrides::default()), no_number);
        assert_eq!(check(&doc, &tracks), no_number);
        let given = Overrides { identity: Some(film), ..Overrides::default() };
        let refused = "job job-1: a movie's titles take movie roles, not episode numbers.";
        assert_eq!(check(&doc, &given), Err(refused.into()));
        let given = Overrides { identity: Some(show), ..Overrides::default() };
        assert_eq!(check(&doc, &given), no_number);
        let episodes = roles(vec![entry(SCAN_TITLE, TitleRole::Episodes { season: 1, episodes: vec![1] })]);
        assert_eq!(check(&doc, &episodes), Ok(()));
        assert_eq!(check(&doc, &Overrides { identity: Some(show), ..tracks.clone() }), no_number);
        assert_eq!(check(&doc, &Overrides { titles: episodes.titles.clone(), ..tracks.clone() }), Ok(()));
        // The sheet offers no title item for a film's role: sentence 23.
        assert_eq!(
            check(&doc, &roles(vec![entry(SCAN_TITLE, TitleRole::Feature)])),
            Err("job job-1: a show's titles take episode numbers, not movie roles.".to_string())
        );
        // A film's job takes the same answers.
        let held = built(&record(&disc), &disc, false, &BTreeMap::new(), None);
        assert_eq!(check(&held, &Overrides::default()), Ok(()));
        assert_eq!(check(&held, &tracks), Ok(()));
    }

    #[test]
    fn the_title_question_offers_three_letters_and_enter_keeps_the_role() {
        let disc = rival_disc();
        let doc = rival_sheet(&disc);
        let film = item(&doc, FIRST_ID);
        assert_eq!(
            question(film),
            "title t00-00801 is:  f the movie   c a named cut   n not wanted     [Enter = f]"
        );
        let doc = cut_and_not_wanted(&disc);
        let (cut_item, not_wanted) = (item(&doc, FIRST_ID), item(&doc, SECOND_ID));
        assert!(question(cut_item).starts_with("title t00-00801 is:  f the movie   c a named cut   n not wanted"));
        assert!(question(cut_item).ends_with("     [Enter = c]"), "{}", question(cut_item));
        assert_eq!(
            question(not_wanted),
            "title t01-00805 is:  f the movie   c a named cut   n not wanted     [Enter = n]"
        );
        // f and n are words; c is not, since the name follows.
        assert_eq!(letter_word(film, "f"), Some("feature"));
        assert_eq!(letter_word(film, "n"), Some("not_wanted"));
        assert_eq!(letter_word(film, "c"), None);
        assert_eq!(letter_word(film, "x"), None);
        assert_eq!(letter_word(film, "k"), None);
        // A title item that offers no word offers no letter.
        let mut narrowed = film.clone();
        narrowed.answers = vec!["feature".to_string()];
        assert_eq!(letter_word(&narrowed, "n"), None);
        assert_eq!(letter_word(&narrowed, "f"), Some("feature"));
        // The answer as the list before "File it now?" shows it.
        assert_eq!(answer_line(film, "feature"), "title t00-00801: the movie");
        assert_eq!(answer_line(film, "not_wanted"), "title t00-00801: not wanted");
    }

    /// Phase 4's sentence 4: the question names a film or a show, and Enter takes the list's default when it has one.
    #[test]
    fn the_identity_question_is_sentence_4() {
        let asked = "Which movie or show is this? Type a number from the list, a name to search TMDb for, or \"movie\" \
                     or \"tv\" and a TMDb ID.";
        assert_eq!(identity_question(None), format!("{asked}     [Enter = leave it as it is]"));
        assert_eq!(identity_question(Some(0)), format!("{asked}     [Enter = 1]"));
        assert_eq!(identity_question(Some(2)), format!("{asked}     [Enter = 3]"));
    }

    // ---- The fix wave of the whole-branch review (A1 to A3, A7) ----

    /// The fixture's job as a mapped TV disc whose title has its path: it is not only kept or discarded.
    fn mapped_tv_with_a_path(disc: &Disc) -> JobRecord {
        let mut mapped = tv_record(disc);
        decided(&mut mapped).path = record(disc).titles[0].decision.as_ref().unwrap().path.clone();
        mapped
    }

    /// Phase 4 design, part 8.2: the identity point of a TV plan can be answered, so the head line counts it with the
    /// episodes point.
    #[test]
    fn a_mapped_tv_plans_head_line_counts_its_identity_point() {
        let disc = film_disc();
        let mut held = mapped_tv_with_a_path(&disc);
        held.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityUnknown];
        decided(&mut held).reviews = vec![ReviewReason::IdentityUnknown];
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        let kinds: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(kinds, vec![(PointKind::Identity, true), (PointKind::Titles, true)]);
        let text = render(&doc);
        let head = text.lines().next().unwrap();
        assert_eq!(head, "Held since 15 Jan. A TV disc that TheDiscDB does not know. Two points need your answer.");
    }

    /// The fixture's job as a mapped TV disc whose title, key `t02-00803`, is season 1's episode 4 with its path, held
    /// for `episode_unlisted` with `unlisted`.
    pub(crate) fn unlisted_tv(disc: &Disc, unlisted: UnlistedEpisode) -> JobRecord {
        const UNLISTED_KEY: &str = "t02-00803";
        let mut held = mapped_tv_with_a_path(disc);
        let planned = &mut held.plan.as_mut().unwrap().titles[0];
        planned.key = UNLISTED_KEY.to_string();
        let mapped = crate::plan::tv::Episode { season: Some(1), episodes: vec![4], name: None };
        planned.role = PlannedRole::Episode(mapped);
        held.titles[0].key = UNLISTED_KEY.to_string();
        let decision = decided(&mut held);
        decision.title_key = UNLISTED_KEY.to_string();
        decision.path = Some(NamedPath {
            root: "T:/Shows".to_string(),
            components: vec![
                "Show (2001)".to_string(),
                "Season 01".to_string(),
                "Show (2001) - S01E04.mkv".to_string(),
            ],
            path: "T:/Shows/Show (2001)/Season 01/Show (2001) - S01E04.mkv".to_string(),
        });
        decision.reviews = vec![ReviewReason::EpisodeUnlisted];
        decision.unlisted = Some(unlisted);
        held
    }

    /// T42-R2, sentences 1 and 2: the episodes point of a mapped TV job held for an unlisted episode; its file is the
    /// decision's path, the one approving files (T43-E17), whatever naming would give for the fixture's literals.
    #[test]
    fn a_mapped_tv_job_held_for_an_unlisted_episode() {
        let disc = film_disc();
        let held = unlisted_tv(&disc, UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) });
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!(point.kind, PointKind::Titles);
        assert_eq!(point.reasons, vec![ReviewReason::EpisodeUnlisted]);
        assert!(point.answerable && point.items == vec!["t02-00803 episode".to_string()], "{point:?}");
        assert_eq!(
            point.sentence,
            "Episodes: 1 title is long enough to be an episode. TheDiscDB gives an episode number that TMDb's season \
             does not list. Filed under that number, a \
             media server that reads TMDb may not find the episode. The number can be changed on this sheet, and \
             approving files it as it stands. t02-00803: season 1, episode 4; TMDb lists 3 episodes in season 1."
        );
        let text = render(&doc);
        let expected = "\
Held since 15 Jan. A TV disc. One point needs your answer.

1. Episodes: 1 title is long enough to be an episode.
   TheDiscDB gives an episode number that TMDb's season does not list.
   Filed under that number, a media server that reads TMDb may not find the episode.
   The number can be changed on this sheet, and approving files it as it stands.
   t02-00803: season 1, episode 4; TMDb lists 3 episodes in season 1.
   TheDiscDB says season 1.
   To check one, play it from: S:/staging/job-1/rip

   Season?     [Enter = 1]
   title 2   1:58:42   episode 4
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: T:/Shows/Show (2001)/Season 01/Show (2001) - S01E04.mkv
";
        assert_eq!(text, expected, "\n{text}");
    }

    /// T43-R12: a job held for `episode_unlisted` alone has numbers a database gave, so `approve` as it stands files
    /// it; an answer that changes the number is taken too.
    #[test]
    fn approve_as_it_stands_passes_when_every_number_stands() {
        let disc = film_disc();
        let held = unlisted_tv(&disc, UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) });
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
        let answers = answers_of(&doc, &words(&[("t02-00803 episode", "3")])).unwrap();
        let expected = vec![entry(SCAN_TITLE, TitleRole::Episodes { season: 1, episodes: vec![3] })];
        assert_eq!(answers.overrides.titles, expected);
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // The same number as it stands gives nothing.
        assert!(answers_of(&doc, &words(&[("t02-00803 episode", "4")])).unwrap().overrides.is_empty());
    }

    /// Sentence 2's other forms: several numbers, and a season the record does not list.
    #[test]
    fn an_unlisted_line_names_a_range_or_a_season_the_record_lacks() {
        let disc = film_disc();
        let line = |unlisted: UnlistedEpisode| {
            let doc = built(&unlisted_tv(&disc, unlisted), &disc, false, &BTreeMap::new(), None);
            doc.points[0].sentence.rsplit_once("as it stands. ").unwrap().1.to_string()
        };
        assert_eq!(
            line(UnlistedEpisode { season: 1, episodes: vec![3, 4], listed: Some(3) }),
            "t02-00803: season 1, episodes 3 to 4; TMDb lists 3 episodes in season 1."
        );
        assert_eq!(
            line(UnlistedEpisode { season: 1, episodes: vec![1, 3], listed: Some(3) }),
            "t02-00803: season 1, episodes 1 and 3; TMDb lists 3 episodes in season 1."
        );
        assert_eq!(
            line(UnlistedEpisode { season: 2, episodes: vec![1], listed: None }),
            "t02-00803: season 2, episode 1; TMDb lists no season 2."
        );
        assert_eq!(
            line(UnlistedEpisode { season: 0, episodes: vec![5], listed: Some(1) }),
            "t02-00803: season 0, episode 5; TMDb lists 1 episode in season 0."
        );
    }

    /// The fixture's job as a mapped TV disc whose title is season 1's episode 1 with its path, held for
    /// `episode_length_off`: it runs 12 min, and TMDb gives the episode 47.
    pub(crate) fn length_off_tv(disc: &Disc) -> JobRecord {
        let mut held = mapped_tv_with_a_path(disc);
        let mapped = crate::plan::tv::Episode { season: Some(1), episodes: vec![1], name: None };
        held.plan.as_mut().unwrap().titles[0].role = PlannedRole::Episode(mapped);
        let decision = decided(&mut held);
        decision.reviews = vec![ReviewReason::EpisodeLengthOff];
        decision.off_length = Some(OffLength { season: 1, episodes: vec![1], seconds: 720, listed_min: 47 });
        held
    }

    /// PU-2: the number stands, so `approve` as it stands files the disc, and `n` still says not wanted.
    #[test]
    fn a_mapped_tv_job_held_for_an_episodes_length() {
        let disc = disc_of_length("0:12:00");
        let held = length_off_tv(&disc);
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!((point.kind, point.answerable), (PointKind::Titles, true));
        assert_eq!(point.reasons, vec![ReviewReason::EpisodeLengthOff]);
        assert_eq!(
            point.sentence,
            "Episodes: no title is long enough to be an episode. An episode's running time is far from what TMDb gives \
             for its number. The title may be an extra, or hold more than one episode. t00-00801: this title runs 12 \
             min, and TMDb gives 47 min for season 1, episode 1."
        );
        let line = doc.titles[0].episode.as_ref().unwrap();
        assert_eq!((line.episodes.as_slice(), line.suggested), (&[1][..], false));
        assert_eq!(doc.titles[0].items[0].stands, "1");
        let text = render(&doc);
        assert!(text.starts_with("Held since 15 Jan. A TV disc. One point needs your answer.\n"), "{text}");
        let whole = "\n   t00-00801: this title runs 12 min, and TMDb gives 47 min for season 1, episode 1.\n";
        assert!(text.contains(whole), "{text}");
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
        let answers = answers_of(&doc, &words(&[("t00-00801 episode", "n")])).unwrap();
        assert_eq!(answers.overrides.titles, vec![entry(SCAN_TITLE, TitleRole::Ignored)]);
    }

    /// Lengths of an hour or more, and a title of two episodes.
    #[test]
    fn a_length_line_names_two_episodes_and_hours() {
        let disc = film_disc();
        let mut held = length_off_tv(&disc);
        let off = OffLength { season: 0, episodes: vec![1, 2], seconds: 7122, listed_min: 44 };
        decided(&mut held).off_length = Some(off);
        let doc = built(&held, &disc, false, &BTreeMap::new(), None);
        let line = "t00-00801: this title runs 1 h 59 min, and TMDb gives 44 min for season 0, episodes 1 to 2.";
        assert!(doc.points[0].sentence.ends_with(line), "{}", doc.points[0].sentence);
    }

    /// The length was measured against the plan's show's list, so a sheet built for another show says nothing of it,
    /// nor does a filed job's, which has no open point.
    #[test]
    fn an_episodes_length_is_not_said_for_another_show_or_a_filed_job() {
        let disc = disc_of_length("0:12:00");
        let held = length_off_tv(&disc);
        let other = ReviewWith { identity: Some(TmdbIdentity { kind: TmdbKind::Tv, id: 2 }), ..ReviewWith::default() };
        let mut filed = held.clone();
        (filed.state, filed.filed_unix) = (State::Filed, Some(filed.updated_unix));
        let sheets = [built_for(&held, &disc, other, None), built_for(&filed, &disc, ReviewWith::default(), None)];
        for doc in sheets {
            assert!(
                doc.points.iter().all(|point| !point.reasons.contains(&ReviewReason::EpisodeLengthOff)),
                "{:?}",
                doc.points
            );
            let text = render(&doc);
            assert!(!text.contains("running time") && !text.contains("this title runs"), "{text}");
        }
    }

    /// Phase 4 design, part 8.2: a film or a show can be given on every plan, so a TV plan's identity point can be
    /// answered too.
    #[test]
    fn the_identity_point_of_a_tv_plan_can_be_answered() {
        let disc = film_disc();
        let doc = built(&mapped_tv_with_a_path(&disc), &disc, true, &BTreeMap::new(), None);
        let identity = doc.points.iter().find(|point| point.kind == PointKind::Identity).unwrap();
        assert!(identity.answerable, "{identity:?}");
        assert_eq!(identity.sentence, "Which show: nothing is open here, and the show can still be changed.");
        // A film's stays answerable.
        let film = built(&record(&disc), &disc, true, &BTreeMap::new(), None);
        let identity = film.points.iter().find(|point| point.kind == PointKind::Identity).unwrap();
        assert!(identity.answerable, "{identity:?}");
        // The document of a film is saved as before: it holds no key about the plan's kind.
        let saved = serde_json::to_value(&film).unwrap();
        assert!(saved.get("tv").is_none(), "{saved}");
    }

    /// Phase 4 pull request 3, Task 5: an identity answer on a TV plan's sheet is checked against the sheet's kind. A
    /// film is refused (sentence 23's other form); a show is taken, and with its title's line a suggestion the
    /// approval still needs the title's episode (sentence 24).
    #[test]
    fn an_identity_answer_on_a_tv_plan_is_checked_against_the_sheets_kind() {
        let disc = film_disc();
        let films = Err("job job-1: a movie's titles take movie roles, not episode numbers.".to_string());
        let no_number = "job job-1 has titles with no episode number yet. Answer them with: lazymkvctl review job-1";
        let no_number = Err(no_number.to_string());
        for all in [false, true] {
            let doc = built(&mapped_tv_with_a_path(&disc), &disc, all, &BTreeMap::new(), None);
            let given = |kind| Overrides { identity: Some(TmdbIdentity { kind, id: 900001 }), ..Overrides::default() };
            assert_eq!(check(&doc, &given(TmdbKind::Movie)), films, "all {all}");
            assert_eq!(check(&doc, &given(TmdbKind::Tv)), no_number, "all {all}");
            assert_eq!(check(&doc, &Overrides::default()), no_number, "all {all}");
            let episode = Overrides {
                titles: vec![entry(SCAN_TITLE, TitleRole::Episodes { season: 1, episodes: vec![1] })],
                ..given(TmdbKind::Tv)
            };
            assert_eq!(check(&doc, &episode), Ok(()), "all {all}");
        }
        // On a film the same answers are taken, or refused as a TV identity.
        let film = built(&record(&disc), &disc, false, &BTreeMap::new(), None);
        let movie = Overrides { identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }), ..Overrides::default() };
        assert_eq!(check(&film, &movie), Ok(()));
    }

    fn result_titled(kind: TmdbKind, title: &str) -> crate::lookup::tmdb::TmdbSearchResult {
        search_of(&[(kind, 900007, title, "2007-07-07")]).results.remove(0)
    }

    #[test]
    fn a_candidate_is_made_from_a_tmdb_result_with_a_clean_title() {
        let made = IdentityCandidate::of(&result_titled(TmdbKind::Movie, "Made\u{1b}[2J Up\u{200b} Film\u{202e}\u{7}"));
        let title = "Made[2J Up Film".to_string();
        let (kind, year) = (TmdbKind::Movie, Some(2007));
        let clean = IdentityCandidate { kind, id: 900007, title, year, last_filed: false, by_label: false };
        assert_eq!(made, Some(clean));
        let show = IdentityCandidate::of(&result_titled(TmdbKind::Tv, "Made Up Show")).unwrap();
        assert_eq!((show.kind, show.title.as_str()), (TmdbKind::Tv, "Made Up Show"));
        // A result that is neither a film nor a TV show is no candidate.
        let mut person = result_titled(TmdbKind::Movie, "Somebody");
        person.media_type = "person".to_string();
        assert_eq!(IdentityCandidate::of(&person), None);
    }

    #[test]
    fn the_sheet_shows_tmdb_titles_without_control_characters_or_hiding_marks() {
        let disc = film_disc();
        let mut held = unknown(&disc);
        let found = search_of(&[(TmdbKind::Movie, 900001, "Made\u{1b}]0;x\u{7} Up\u{2066} One", "2001-01-01")]);
        let doc = built(&held, &disc, false, &BTreeMap::new(), Some(&found));
        assert_eq!(doc.identity.candidates[0].title, "Made]0;x Up One");
        assert!(render(&doc).contains("   1. movie   Made]0;x Up One (2001)   TMDb 900001\n"), "{}", render(&doc));
        // The identity as it stands is filtered the same way.
        let plan = held.plan.as_mut().unwrap();
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
        plan.identity.title = Some("Made\u{1b}[31m Up\u{200b} One".to_string());
        plan.identity.year = Some(2001);
        let text = render(&built(&held, &disc, false, &BTreeMap::new(), None));
        assert!(text.contains("   As it stands: movie Made[31m Up One (2001), TMDb 900001.\n"), "{text}");
    }

    #[test]
    fn an_identity_row_is_sentence_3s() {
        let made_up = || "Made Up".to_string();
        let candidate = |kind, id, year| {
            IdentityCandidate { kind, id, title: made_up(), year, last_filed: false, by_label: false }
        };
        let film = candidate(TmdbKind::Movie, 900001, Some(2001));
        assert_eq!(identity_row(1, &film), "1. movie   Made Up (2001)   TMDb 900001");
        let show = candidate(TmdbKind::Tv, 900002, None);
        assert_eq!(identity_row(10, &show), "10. TV show   Made Up   TMDb 900002");
    }

    #[test]
    fn a_plan_edition_name_stands_as_its_label() {
        let disc = rival_disc();
        let mut two = rivals(&disc);
        // A plan's name of 40 characters, with no decision to give its own.
        let long = "A".repeat(40);
        two.plan.as_mut().unwrap().titles[1].role = PlannedRole::Feature { edition: Some(long), theatrical: false };
        two.titles[1].decision = None;
        let doc = built(&two, &disc, false, &BTreeMap::new(), None);
        let label = "A".repeat(32);
        assert_eq!(doc.titles[1].role, format!("cut {label}"));
        // The owner names only the first title; the second stands as its label, and check takes it.
        let answers = answers_of(&doc, &words(&[(FIRST_ID, "not_wanted")])).unwrap();
        assert_eq!(answers.overrides.titles, vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(SECOND, cut(&label))]);
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // A name that sanitising empties stands as the film.
        two.plan.as_mut().unwrap().titles[1].role =
            PlannedRole::Feature { edition: Some("\u{7}///".to_string()), theatrical: false };
        assert_eq!(built(&two, &disc, false, &BTreeMap::new(), None).titles[1].role, "feature");
    }

    #[test]
    fn three_titles_on_one_path_are_named_in_one_sentence() {
        let keys = ["t00-00801", "t01-00805", "t02-00806"].map(str::to_string);
        assert_eq!(
            one_file(&keys),
            "Titles t00-00801, t01-00805 and t02-00806 would be filed as one file. Say which is the movie, name the \
             other as a cut, or mark it not wanted."
        );
    }

    // ---- The proposal of a held film's rival titles (phase 4 pull request 4, Task 1; T44-R1 to T44-R8) ----

    /// The pretty JSON of the document of `rivals` with TMDb's 119 minutes, which proposes the film and a cut.
    const PROPOSAL_GOLDEN: &str = include_str!("../tests/fixtures/review-doc-proposal.json");

    /// A made-up TMDb record of `kind` and `id` with `runtime` minutes.
    pub(crate) fn tmdb_of(kind: TmdbKind, id: i64, runtime: Option<u32>) -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind, id },
            title: "F".to_string(),
            original_title: "F".to_string(),
            year: Some(2000),
            original_language: Some("en".to_string()),
            runtime,
            imdb_id: None,
            tvdb_id: None,
            seasons: vec![],
        }
    }

    /// The fixture's film's record (TMDb movie 1) with `minutes`.
    fn film_of(minutes: u32) -> TmdbRecord {
        tmdb_of(TmdbKind::Movie, 1, Some(minutes))
    }

    /// `built`'s document of `record` with no collision and no search, for `with` and with `tmdb` in hand.
    pub(crate) fn built_for(record: &JobRecord, disc: &Disc, with: ReviewWith, tmdb: Option<&TmdbRecord>) -> ReviewDoc {
        let staged: BTreeMap<String, String> = record
            .titles
            .iter()
            .map(|title| (title.key.clone(), format!("S:/staging/job-1/rip/{}/title.mkv", title.key)))
            .collect();
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with,
            tmdb,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &library_folders(),
        })
        .unwrap()
    }

    /// The document of `rivals` over `rival_disc` with TMDb's `minutes` for the film.
    pub(crate) fn rivals_with(minutes: u32) -> ReviewDoc {
        let disc = rival_disc();
        built_for(&rivals(&disc), &disc, ReviewWith::default(), Some(&film_of(minutes)))
    }

    /// Each title item's proposal and difference, in title order.
    fn proposals(doc: &ReviewDoc) -> Vec<(Option<&str>, Option<TmdbDiff>)> {
        let items = doc.titles.iter().flat_map(|title| &title.items).filter(|item| item.kind == ItemKind::Title);
        items.map(|item| (item.proposed.as_deref(), item.tmdb_diff.clone())).collect()
    }

    fn tmdb_diff(minutes: i64, tmdb_minutes: u32) -> Option<TmdbDiff> {
        Some(TmdbDiff { minutes, tmdb_minutes })
    }

    fn titles_point(doc: &ReviewDoc) -> &Point {
        doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap()
    }

    /// `copy_disc`'s three titles (1:58:42, 1:40:00 and 0:45:00) held at the gate, ripped, with no decision, planned
    /// with `roles`.
    fn three_at_gate(disc: &Disc, roles: [PlannedRole; 3]) -> JobRecord {
        let mut held = copy_hold(disc);
        held.state = State::NeedsReview { held: Held::DispositionGate };
        let plan = held.plan.as_mut().unwrap();
        plan.mode = Mode::Direct;
        for (planned, role) in plan.titles.iter_mut().zip(roles) {
            planned.role = role;
        }
        for (at, title) in held.titles.iter_mut().enumerate() {
            (title.rip_index, title.copy_index) = (Some(at as u32), None);
        }
        held
    }

    const ONE_FITS: &str = "TMDb gives this movie 119 min. Title t00-00801 fits it and is suggested as the movie; each \
                            other title is suggested as a named cut, and you type its name.";

    #[test]
    fn one_rival_that_fits_tmdb_is_proposed_as_the_film_and_the_other_as_a_cut() {
        let doc = rivals_with(119);
        let wanted = vec![(Some("feature"), tmdb_diff(0, 119)), (Some("cut"), tmdb_diff(-19, 119))];
        assert_eq!(proposals(&doc), wanted);
        let point = titles_point(&doc);
        assert!(point.sentence.ends_with(&format!("mark it not wanted. {ONE_FITS}")), "{}", point.sentence);
        // What stands is unchanged: both titles still stand as the film.
        assert!(doc.titles.iter().all(|title| title.items[0].stands == "feature" && title.role == "feature"));
        let text = serde_json::to_string_pretty(&as_recorded(doc)).unwrap();
        assert_eq!(text, PROPOSAL_GOLDEN.replace("\r\n", "\n").trim_end(), "\n{text}");
    }

    #[test]
    fn no_rival_that_fits_tmdb_proposes_nothing_but_shows_the_differences() {
        let doc = rivals_with(109);
        assert_eq!(proposals(&doc), vec![(None, tmdb_diff(10, 109)), (None, tmdb_diff(-9, 109))]);
        let said = "TMDb gives this movie 109 min. No title fits it, so nothing is suggested.";
        assert!(titles_point(&doc).sentence.ends_with(said), "{}", titles_point(&doc).sentence);
        let text = render(&doc);
        assert!(text.contains("40.0 GB   the movie    10 min longer than TMDb's 109 min\n"), "{text}");
        assert!(text.contains("30.0 GB   the movie    9 min shorter than TMDb's 109 min\n"), "{text}");
    }

    /// `rival_disc` with scan title 5 of `length`, or of no length.
    pub(crate) fn rival_disc_of(length: Option<&str>) -> Disc {
        let other: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS), (8, ENG_AC3_2CH), (9, ENG_PGS)];
        let first: &[(u32, &[(u32, &str)])] = &[
            (0, UHD_VIDEO),
            (1, ENG_TRUEHD_ATMOS),
            (8, ENG_AC3_2CH),
            (9, ENG_PGS),
            (10, ENG_PGS),
            (11, FRA_PGS),
            (33, ENG_PGS),
        ];
        let attrs: &[(u32, &str)] =
            &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
        let mut attrs_5: Vec<(u32, &str)> = vec![(8, "20"), (11, "30000000000"), (16, "00805.mpls"), (26, "4")];
        attrs_5.extend(length.map(|length| (9, length)));
        let titles = [(SCAN_TITLE, attrs, first), (5, &attrs_5[..], other)];
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
    }

    #[test]
    fn two_rivals_that_fit_tmdb_propose_nothing() {
        let disc = rival_disc_of(Some("1:59:30"));
        let doc = built_for(&rivals(&disc), &disc, ReviewWith::default(), Some(&film_of(119)));
        assert_eq!(proposals(&doc), vec![(None, tmdb_diff(0, 119)), (None, tmdb_diff(1, 119))]);
        let said = "TMDb gives this movie 119 min. 2 titles fit it, so nothing is suggested.";
        assert!(titles_point(&doc).sentence.ends_with(said), "{}", titles_point(&doc).sentence);
    }

    /// Review Focus 2.
    #[test]
    fn a_rival_with_no_length_proposes_nothing() {
        let disc = rival_disc_of(None);
        let doc = built_for(&rivals(&disc), &disc, ReviewWith::default(), Some(&film_of(119)));
        assert_eq!(proposals(&doc), vec![(None, tmdb_diff(0, 119)), (None, None)]);
        let said = "TMDb gives this movie 119 min. A title has no length, so nothing is suggested.";
        assert!(titles_point(&doc).sentence.ends_with(said), "{}", titles_point(&doc).sentence);
        let text = render(&doc);
        assert!(text.contains("40.0 GB   the movie    the length TMDb gives\n"), "{text}");
        assert!(text.contains("20 chapters   30.0 GB   the movie\n"), "{text}");
    }

    /// Review Focus 1: a record that is not the sheet's film, or has no running time, changes nothing.
    #[test]
    fn a_record_that_is_not_the_sheets_film_changes_nothing() {
        let disc = rival_disc();
        let held = rivals(&disc);
        let today = built_for(&held, &disc, ReviewWith::default(), None);
        let records = [
            tmdb_of(TmdbKind::Tv, 1, Some(119)),
            tmdb_of(TmdbKind::Movie, 2, Some(119)),
            tmdb_of(TmdbKind::Movie, 1, None),
        ];
        for record in &records {
            let doc = built_for(&held, &disc, ReviewWith::default(), Some(record));
            assert_eq!(serde_json::to_string(&doc).unwrap(), serde_json::to_string(&today).unwrap(), "{record:?}");
            assert_eq!(render(&doc), render(&today), "{record:?}");
        }
        // The sheet built for another film does not take the plan's film's record.
        let other = TmdbIdentity { kind: TmdbKind::Movie, id: 2 };
        let other = ReviewWith { identity: Some(other), ..ReviewWith::default() };
        let doc = built_for(&held, &disc, other.clone(), Some(&film_of(119)));
        assert_eq!(proposals(&doc), vec![(None, None); 2]);
        // But it takes its own.
        let doc = built_for(&held, &disc, other, Some(&tmdb_of(TmdbKind::Movie, 2, Some(119))));
        assert_eq!(proposals(&doc)[0], (Some("feature"), tmdb_diff(0, 119)));
    }

    #[test]
    fn one_film_beside_a_named_cut_and_a_title_not_wanted_proposes_nothing() {
        let disc = copy_disc();
        let roles = [
            PlannedRole::Feature { edition: None, theatrical: true },
            PlannedRole::Feature { edition: Some("Extended".to_string()), theatrical: false },
            PlannedRole::NotWanted,
        ];
        let held = three_at_gate(&disc, roles);
        let doc = built_for(&held, &disc, ReviewWith::default(), Some(&film_of(119)));
        let stands: Vec<&str> = doc.titles.iter().map(|title| title.items[0].stands.as_str()).collect();
        assert_eq!(stands, vec!["feature", "cut Extended", "not_wanted"]);
        assert_eq!(proposals(&doc), vec![(None, None); 3]);
        assert!(!titles_point(&doc).sentence.contains("TMDb"), "{}", titles_point(&doc).sentence);
    }

    /// A TV plan answered as a film (design part 8.4): its titles stand as episodes, and are unsettled.
    #[test]
    fn a_tv_plans_sheet_built_for_a_film_proposes_from_the_films_record() {
        let disc = copy_disc();
        let episode = || PlannedRole::Episode(crate::plan::tv::Episode { season: None, episodes: vec![], name: None });
        let mut held = three_at_gate(&disc, [episode(), episode(), episode()]);
        let plan = held.plan.as_mut().unwrap();
        plan.kind = Kind::Tv;
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 900002 });
        plan.reviews = vec![ReviewReason::TvUnmapped];
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 1 };
        let film = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let doc = built_for(&held, &disc, film, Some(&film_of(119)));
        assert!(!doc.tv);
        let wanted = vec![
            (Some("feature"), tmdb_diff(0, 119)),
            (Some("cut"), tmdb_diff(-19, 119)),
            (Some("cut"), tmdb_diff(-74, 119)),
        ];
        assert_eq!(proposals(&doc), wanted);
        assert!(titles_point(&doc).sentence.ends_with(ONE_FITS), "{}", titles_point(&doc).sentence);
    }

    /// T44-R1: nothing is proposed at a hold after the copy, where nothing is ripped, nor on a filed job. The titles of
    /// the first have their difference from TMDb all the same (RF-E28), which
    /// `a_whole_copy_s_titles_have_their_difference_from_tmdb_and_print_none` checks.
    #[test]
    fn a_hold_after_the_copy_and_a_filed_job_propose_nothing() {
        let disc = copy_disc();
        let doc = built_for(&copy_hold(&disc), &disc, ReviewWith::default(), Some(&film_of(119)));
        assert!(proposals(&doc).iter().all(|(proposed, _)| proposed.is_none()), "{:?}", proposals(&doc));
        assert!(doc.points.iter().all(|point| !point.sentence.contains("TMDb")));
        let disc = rival_disc();
        let mut filed = rivals(&disc);
        (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
        let doc = built_for(&filed, &disc, ReviewWith::default(), Some(&film_of(119)));
        assert_eq!(proposals(&doc), vec![(None, None); 2]);
        assert!(doc.points.iter().all(|point| !point.sentence.contains("TMDb")));
    }

    #[test]
    fn enter_on_a_proposed_title_gives_the_proposal() {
        let doc = rivals_with(119);
        assert_eq!(
            question(item(&doc, "t01-00805 title")),
            "title t01-00805 is:  f the movie   c a named cut   n not wanted     [Enter = c]"
        );
        assert_eq!(
            question(item(&doc, "t00-00801 title")),
            "title t00-00801 is:  f the movie   c a named cut   n not wanted     [Enter = f]"
        );
        // With no proposal, Enter stays what stands.
        let doc = rivals_with(109);
        assert!(question(item(&doc, "t01-00805 title")).ends_with("[Enter = f]"));
    }

    #[test]
    fn the_sheet_of_a_proposal_says_it_on_each_row() {
        let text = render(&rivals_with(119));
        let expected = "\
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the movie.
   Several titles look alike, or the likeliest one runs far from the movie's length.
   Titles t00-00801 and t01-00805 would be filed as one file.
   Say which is the movie, name the other as a cut, or mark it not wanted.
   TMDb gives this movie 119 min.
   Title t00-00801 fits it and is suggested as the movie; each other title is suggested as a named \
cut, and you type its name.

   title t00-00801   1:58:42   24 chapters   40.0 GB   the movie?      the length TMDb gives
   To watch: S:/staging/job-1/rip/t00-00801/title.mkv
   title t01-00805   1:40:00   20 chapters   30.0 GB   a named cut?    19 min shorter than TMDb's 119 min
   To watch: S:/staging/job-1/rip/t01-00805/title.mkv

   As it stands: title t00-00801 the movie, title t01-00805 the movie.

Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
";
        assert_eq!(text, expected, "\n{text}");
    }

    /// T44-R6: a document saved before the two keys reads, with no proposal and no difference.
    #[test]
    fn a_document_without_the_proposal_keys_reads() {
        let doc = rivals_with(119);
        let mut saved = serde_json::to_value(&doc).unwrap();
        for title in saved["titles"].as_array_mut().unwrap() {
            for item in title["items"].as_array_mut().unwrap() {
                let item = item.as_object_mut().unwrap();
                assert!(item.contains_key("proposed") == item.contains_key("tmdb_diff"));
                item.remove("proposed");
                item.remove("tmdb_diff");
            }
        }
        let read: ReviewDoc = serde_json::from_value(saved).unwrap();
        assert_eq!(proposals(&read), vec![(None, None); 2]);
    }

    /// PU-15: a show block and a request without `first` read as ones with None and are written as before, and each
    /// value of `first` is written by its word and reads back.
    #[test]
    fn a_document_without_first_reads_as_none_and_is_written_as_before() {
        let saved = concat!(
            r#"{"season":3,"season_from":"name","listed":[],"order":"source","start":1,"after":null,"#,
            r#""play_from":null,"naming":null}"#
        );
        let block: DocShow = serde_json::from_str(saved).unwrap();
        assert_eq!(block.first, None);
        assert_eq!(serde_json::to_string(&block).unwrap(), saved);
        let words = [(FirstEpisode::Ask(3), r#""first":{"ask":3}"#), (FirstEpisode::Given, r#""first":"given""#)];
        for (first, written) in words {
            let block = DocShow { first: Some(first), ..block.clone() };
            let text = serde_json::to_string(&block).unwrap();
            assert!(text.contains(written), "{text}");
            assert_eq!(serde_json::from_str::<DocShow>(&text).unwrap(), block);
        }
        let with: ReviewWith = serde_json::from_str(r#"{"season":3}"#).unwrap();
        assert_eq!(with, ReviewWith { season: Some(3), ..ReviewWith::default() });
        assert_eq!(serde_json::to_string(&with).unwrap(), r#"{"season":3}"#);
        let with = ReviewWith { first: Some(9), ..ReviewWith::default() };
        assert_eq!(serde_json::to_string(&with).unwrap(), r#"{"first":9}"#);
    }

    // ---- How short a film is (phase 4b, PU-1) ----

    /// 1 h 46 min of a film TMDb says runs 2 h 59 min.
    const HALF: ShortFilm = ShortFilm { seconds: 6360, runtime_min: 179 };
    /// What the sheet says of `HALF`.
    const HALF_LINE: &str = "This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs.";
    /// The same for `film_disc`'s and `rival_disc`'s longest title, 1:58:42.
    const DISC_LINE: &str = "This disc holds 1 h 59 min of a movie that runs 2 h 59 min. It may be one of two discs.";

    /// `record` with every decided title holding film_too_short for `HALF`.
    fn held_as_short(mut record: JobRecord) -> JobRecord {
        for decision in record.titles.iter_mut().filter_map(|title| title.decision.as_mut()) {
            decision.reviews.push(ReviewReason::FilmTooShort);
            decision.short = Some(HALF);
        }
        record
    }

    /// The fixture's job held only as too short.
    pub(crate) fn only_short(disc: &Disc) -> JobRecord {
        let mut held = record(disc);
        decided(&mut held).reviews = vec![];
        held_as_short(held)
    }

    pub(crate) fn named(id: i64) -> ReviewWith {
        ReviewWith { identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id }), ..ReviewWith::default() }
    }

    // ---- What the sheet was made for (the review page's answers, task 3) ----

    /// What `made_for` says of a sheet built for `identity` with `title` and `year`, with no season or first episode.
    fn made(identity: Option<TmdbIdentity>, title: Option<&str>, year: Option<i32>, another: bool) -> BuiltFor {
        let title = title.map(str::to_string);
        BuiltFor { identity, title, year, season: None, first: None, another, all: false }
    }

    #[test]
    fn the_sheet_says_what_it_was_made_for() {
        let disc = film_disc();
        let held = record(&disc);
        let movie = |id| Some(TmdbIdentity { kind: TmdbKind::Movie, id });
        // The job's own movie, from the plan; the same when the request names it.
        for with in [ReviewWith::default(), named(1)] {
            let doc = built_for(&held, &disc, with, None);
            assert_eq!(doc.built_for, Some(made(movie(1), Some("F"), Some(2000), false)));
        }
        // Another movie, from its record; the plan's title is not said of it. A season means nothing for a movie.
        let record_of_it = TmdbRecord {
            title: "Marmalade Station".to_string(),
            year: Some(1999),
            ..tmdb_of(TmdbKind::Movie, 2, Some(119))
        };
        let with = ReviewWith { season: Some(2), first: Some(3), ..named(2) };
        let doc = built_for(&held, &disc, with, Some(&record_of_it));
        assert_eq!(doc.built_for, Some(made(movie(2), Some("Marmalade Station"), Some(1999), true)));
        let doc = built_for(&held, &disc, named(2), None);
        assert_eq!(doc.built_for, Some(made(movie(2), None, None, true)));
        // No identity at all.
        let mut unknown = held.clone();
        unknown.plan.as_mut().unwrap().identity.tmdb = None;
        let doc = built_for(&unknown, &disc, ReviewWith::default(), None);
        assert_eq!(doc.built_for, Some(made(None, None, None, false)));
        // Whether `all` was asked for, and the JSON of what is None.
        let doc = sheet(&held, &disc, true);
        assert_eq!(doc.built_for.map(|made| made.all), Some(true));
        let json = serde_json::to_value(made(None, None, None, false)).unwrap();
        assert_eq!(json, serde_json::json!({"another": false, "all": false}));
    }

    #[test]
    fn the_disc_s_own_name_is_the_scan_s_label() {
        let mut disc = film_disc();
        let held = record(&disc);
        assert_eq!(sheet(&held, &disc, false).disc_name, None);
        disc.volume_label = Some("SEVEN_QUIET_KETTLES".to_string());
        assert_eq!(sheet(&held, &disc, false).disc_name.as_deref(), Some("SEVEN_QUIET_KETTLES"));
    }

    /// No final path, no file in the way, no two titles said to be one file and no point for a path; nor does a show's
    /// line name the path the job had (`FINAL`).
    fn assert_no_old_path(doc: &ReviewDoc) {
        assert!(doc.titles.iter().all(|title| title.final_path.is_none()), "{:?}", doc.titles);
        let mut files = doc.titles.iter().filter_map(|title| title.episode.as_ref()?.file.as_deref());
        assert!(files.all(|file| file != FINAL), "{:?}", doc.titles);
        let items = doc.titles.iter().flat_map(|title| &title.items);
        assert!(items.into_iter().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles);
        for point in &doc.points {
            assert_ne!(point.kind, PointKind::Collision, "{point:?}");
            assert!(!point.reasons.contains(&ReviewReason::PathCollision), "{point:?}");
            assert!(!point.sentence.contains("filed as one file"), "{point:?}");
        }
    }

    #[test]
    fn a_sheet_for_another_movie_has_nothing_of_the_old_one() {
        // One title whose path is taken: its collision item and point.
        let disc = film_disc();
        let mut one = record(&disc);
        decided(&mut one).reviews = vec![ReviewReason::PathCollision];
        // Two titles with one path: the titles point's sentence and reason.
        let rival = rival_disc();
        for (job, scan) in [(one, &disc), (rivals(&rival), &rival)] {
            let own = built_for(&job, scan, ReviewWith::default(), None);
            assert!(own.points.iter().any(|point| point.reasons.contains(&ReviewReason::PathCollision)));
            assert!(own.titles.iter().all(|title| title.final_path.is_some()));
            let doc = built_for(&job, scan, named(2), None);
            assert_no_old_path(&doc);
            assert_eq!(doc.reasons, own.reasons);
        }
    }

    #[test]
    fn a_sheet_for_another_season_keeps_no_old_path() {
        let disc = film_disc();
        let mut held = mapped_tv_with_a_path(&disc);
        let episode = crate::plan::tv::Episode { season: Some(2), episodes: vec![4], name: None };
        let planned = &mut held.plan.as_mut().unwrap().titles[0];
        (planned.role, planned.suggested) = (PlannedRole::Episode(episode), true);
        decided(&mut held).reviews = vec![ReviewReason::PathCollision];
        let season = |season| ReviewWith { season: Some(season), ..ReviewWith::default() };
        // A title whose number is only suggested takes the season that is named; its own, named or not, is the job's.
        for with in [ReviewWith::default(), season(2)] {
            let doc = built_for(&held, &disc, with, None);
            assert!(doc.titles[0].final_path.is_some());
            assert!(doc.points.iter().any(|point| point.kind == PointKind::Collision));
        }
        let doc = built_for(&held, &disc, season(3), None);
        assert_no_old_path(&doc);
        assert_eq!(doc.reasons, vec![ReviewReason::PathCollision]);
    }

    fn identity_point(doc: &ReviewDoc) -> &Point {
        doc.points.iter().find(|point| point.kind == PointKind::Identity).unwrap()
    }

    #[test]
    fn a_film_held_as_too_short_says_so_on_the_titles_point() {
        let disc = film_disc();
        let doc = sheet(&only_short(&disc), &disc, false);
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = titles_point(&doc);
        assert_eq!(point.reasons, vec![ReviewReason::FilmTooShort]);
        assert_eq!(
            point.sentence,
            "Titles: this disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs. Approving \
             files it as it stands."
        );
        assert!(point.answerable);
        // The point says it, so the identity does not.
        assert_eq!(doc.identity.short, None);
        // With `all`, which `lazymkvctl review` names to the owner, the sheet asks which film it is.
        let all = sheet(&only_short(&disc), &disc, true);
        assert!(identity_point(&all).answerable);
        assert_eq!(identity_point(&all).items, vec![IDENTITY_ID.to_string()]);
        // Without the numbers, the reason's own sentence stands.
        let mut held = only_short(&disc);
        decided(&mut held).short = None;
        let said = "Titles: this disc holds far less than the whole movie. It may be one of two discs.";
        assert_eq!(titles_point(&sheet(&held, &disc, false)).sentence, said);
    }

    /// What the sheet says of `HALF` when a title of the scan that is not filed as the film is long enough to be it.
    const OTHER_LINE: &str = "The title filed as the movie runs 1 h 46 min, and the movie runs 2 h 59 min. Another \
                              title on this disc is long enough to be the movie.";
    /// Sentence 16 (Z4-35).
    const REMEMBER: &str = "If the movie is a title that was not ripped, discard the job and remember the movie: the \
                            disc is then planned as a movie when you put it in again.";

    /// `rivals` of `disc` held only as too short: the owner made the first title the film and marked the second one
    /// not wanted.
    pub(crate) fn short_beside_a_title_not_wanted(disc: &Disc) -> JobRecord {
        let mut held = rivals(disc);
        let plan = held.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.titles[1].role = PlannedRole::NotWanted;
        held.titles[1].decision = None;
        decided(&mut held).reviews = vec![];
        held_as_short(held)
    }

    /// PU-1: the film can be on the disc and not be filed as it. The sheet then does not say that the disc holds only a
    /// part of the film.
    #[test]
    fn a_short_film_beside_a_longer_title_not_wanted_says_that_title_is_long_enough() {
        let disc = rival_disc_of(Some("2:59:00"));
        let held = short_beside_a_title_not_wanted(&disc);
        let doc = built_for(&held, &disc, ReviewWith::default(), None);
        // The longer title was ripped, so nothing is said of a title that was not.
        let said = format!("Titles: {} Approving files it as it stands.", lower_first(OTHER_LINE));
        assert_eq!(titles_point(&doc).sentence, said);
        assert_eq!(titles_point(&doc).reasons, vec![ReviewReason::FilmTooShort]);
        // With no final path, approving does not file it, as for the usual line.
        let mut nowhere = held.clone();
        decided(&mut nowhere).path = None;
        let doc = built_for(&nowhere, &disc, ReviewWith::default(), None);
        assert_eq!(titles_point(&doc).sentence, format!("Titles: {}", lower_first(OTHER_LINE)));
    }

    /// The other title is measured by the rule's own mark: 75% of 179 min is 2:14:15. A title with no length is not
    /// said to be long enough.
    #[test]
    fn another_title_is_long_enough_from_the_rules_own_mark_on() {
        for (length, line) in [(Some("2:14:15"), OTHER_LINE), (Some("2:14:14"), HALF_LINE), (None, HALF_LINE)] {
            let disc = rival_disc_of(length);
            let doc = built_for(&short_beside_a_title_not_wanted(&disc), &disc, ReviewWith::default(), None);
            let said = format!("Titles: {} Approving files it as it stands.", lower_first(line));
            assert_eq!(titles_point(&doc).sentence, said, "{length:?}");
        }
    }

    /// Remembering the film gets at a longer title that was not ripped only when the film rules choose a title of that
    /// length (`RuntimeFacts.feature_seconds`): a film plan that left it out leaves it out again. The document counts
    /// that title as not ripped exactly when the sheet gives the advice, since the count is what offers `r`.
    #[test]
    fn remembering_the_film_is_advised_only_when_the_film_rules_choose_the_longer_title() {
        let disc = rival_disc_of(Some("2:59:00"));
        let mut held = only_short(&disc);
        for (chosen, more, count) in [(vec![7122], String::new(), 0), (vec![7122, 10_740], format!(" {REMEMBER}"), 1)] {
            held.plan.as_mut().unwrap().evidence.runtime.feature_seconds = chosen;
            let doc = built_for(&held, &disc, ReviewWith::default(), None);
            let said = format!("Titles: {} Approving files it as it stands.{more}", lower_first(OTHER_LINE));
            assert_eq!((titles_point(&doc).sentence.as_str(), doc.not_ripped), (said.as_str(), count));
        }
        // Not when the sheet is built for another film, which the longer title may not be, and not when it was ripped.
        let named_film = tmdb_of(TmdbKind::Movie, 2, Some(119));
        assert_eq!(built_for(&held, &disc, named(2), Some(&named_film)).not_ripped, 0);
        let mut ripped = short_beside_a_title_not_wanted(&disc);
        ripped.plan.as_mut().unwrap().evidence.runtime.feature_seconds = vec![10_740];
        let doc = built_for(&ripped, &disc, ReviewWith::default(), None);
        assert!(!titles_point(&doc).sentence.contains(REMEMBER), "{}", titles_point(&doc).sentence);
        assert_eq!(doc.not_ripped, 0);
    }

    #[test]
    fn the_short_films_line_is_said_once_after_the_other_reasons() {
        let disc = rival_disc();
        let doc = built_for(&held_as_short(rivals(&disc)), &disc, ReviewWith::default(), None);
        let sentence = &titles_point(&doc).sentence;
        assert_eq!(sentence.matches(HALF_LINE).count(), 1, "{sentence}");
        let starts = "Titles: lazymkv cannot tell which title on the disc is the movie.";
        assert!(sentence.starts_with(starts), "{sentence}");
        // The two titles share one path, so approving them as they stand holds the job again (`job::blocks_filing`).
        assert!(sentence.contains(&format!(" {HALF_LINE} Titles t00-")), "{sentence}");
        assert!(!sentence.contains("far less than the whole movie"), "{sentence}");
    }

    /// The second disc of a split film finds the first one's file in the library: approving it as it stands holds the
    /// job again for path_collision (`job::blocks_filing`), so the titles point does not say that it files it.
    #[test]
    fn a_short_film_whose_file_is_in_the_library_is_not_said_to_be_filed_by_approving() {
        let disc = film_disc();
        let mut held = only_short(&disc);
        decided(&mut held).reviews.push(ReviewReason::PathCollision);
        let there = BTreeMap::from([(FINAL.to_string(), "1 bytes, 2026-11-01".to_string())]);
        let doc = built(&held, &disc, false, &there, None);
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, vec![PointKind::Titles, PointKind::Collision]);
        assert_eq!(titles_point(&doc).sentence, format!("Titles: {}", lower_first(HALF_LINE)));
    }

    /// A decision with no final path, as with no Movies folder set, holds the job again too (`job::blocks_filing`): the
    /// film's own, or that of any other title of the job.
    #[test]
    fn a_short_film_in_a_job_with_no_final_path_is_not_said_to_be_filed_by_approving() {
        let disc = film_disc();
        let mut alone = only_short(&disc);
        decided(&mut alone).path = None;
        let two_disc = rival_disc();
        let mut two = held_as_short(rivals(&two_disc));
        two.plan.as_mut().unwrap().reviews = vec![];
        for decision in two.titles.iter_mut().filter_map(|title| title.decision.as_mut()) {
            decision.reviews = vec![ReviewReason::FilmTooShort];
        }
        two.titles[1].decision.as_mut().unwrap().path = None;
        let said = [
            titles_point(&sheet(&alone, &disc, false)).sentence.clone(),
            titles_point(&built_for(&two, &two_disc, ReviewWith::default(), None)).sentence.clone(),
        ];
        let line = format!("Titles: {}", lower_first(HALF_LINE));
        assert_eq!(said, [line.clone(), line]);
    }

    #[test]
    fn the_sheet_of_a_film_the_owner_names_says_when_the_disc_is_too_short_for_it() {
        let disc = film_disc();
        let long = tmdb_of(TmdbKind::Movie, 2, Some(179));
        let doc = built_for(&unknown(&disc), &disc, named(2), Some(&long));
        let point = identity_point(&doc);
        assert!(point.sentence.starts_with("Which movie: "), "{}", point.sentence);
        assert!(point.sentence.ends_with(&format!(". {DISC_LINE}")), "{}", point.sentence);
        assert_eq!(doc.identity.short, Some(ShortFilm { seconds: 7122, runtime_min: 179 }));
        assert!(doc.points.iter().all(|point| point.kind != PointKind::Titles), "{:?}", doc.points);
    }

    #[test]
    fn the_sheet_of_a_film_the_owner_names_says_nothing_when_it_fits() {
        let disc = film_disc();
        let held = unknown(&disc);
        let before = identity_point(&built_for(&held, &disc, ReviewWith::default(), None)).sentence.clone();
        let fits = tmdb_of(TmdbKind::Movie, 2, Some(119));
        let no_runtime = tmdb_of(TmdbKind::Movie, 2, None);
        for tmdb in [Some(&fits), Some(&no_runtime), None] {
            let doc = built_for(&held, &disc, named(2), tmdb);
            assert_eq!(identity_point(&doc).sentence, before, "{tmdb:?}");
            assert_eq!(doc.identity.short, None, "{tmdb:?}");
            assert!(serde_json::to_value(&doc).unwrap()["identity"].get("short").is_none(), "{tmdb:?}");
        }
    }

    /// A title of the scan long enough for the named film may be that film, so nothing is said of the film's length:
    /// whether a film plan left that title out or the owner marked it not wanted.
    #[test]
    fn the_sheet_of_a_film_the_owner_names_says_nothing_beside_a_title_long_enough_for_it() {
        let long = tmdb_of(TmdbKind::Movie, 2, Some(179));
        let disc = rival_disc_of(Some("2:59:00"));
        let held = unknown(&disc);
        let before = identity_point(&built_for(&held, &disc, ReviewWith::default(), None)).sentence.clone();
        let left_out = built_for(&held, &disc, named(2), Some(&long));
        assert_eq!((left_out.not_ripped, left_out.identity.short), (0, None));
        assert_eq!(identity_point(&left_out).sentence, before);
        let not_wanted = built_for(&short_beside_a_title_not_wanted(&disc), &disc, named(2), Some(&long));
        assert_eq!(not_wanted.identity.short, None);
        assert!(not_wanted.points.is_empty(), "{:?}", not_wanted.points);
        // One second under the mark, and the disc is measured.
        let disc = rival_disc_of(Some("2:14:14"));
        let doc = built_for(&unknown(&disc), &disc, named(2), Some(&long));
        assert_eq!(doc.identity.short, Some(ShortFilm { seconds: 7122, runtime_min: 179 }));
    }

    /// The first film's numbers are not the named film's, so they raise nothing on its sheet.
    #[test]
    fn the_sheet_of_another_film_leaves_out_how_short_the_first_one_is() {
        let disc = film_disc();
        let held = only_short(&disc);
        let doc = built_for(&held, &disc, named(2), Some(&tmdb_of(TmdbKind::Movie, 2, Some(119))));
        assert!(doc.points.is_empty(), "{:?}", doc.points);
        // Too short for the named film too: the identity point says it, also when no reason raised that point.
        let doc = built_for(&held, &disc, named(2), Some(&tmdb_of(TmdbKind::Movie, 2, Some(179))));
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        assert_eq!(identity_point(&doc).sentence, format!("Which movie: {}", lower_first(DISC_LINE)));
        // The head line counts that point as open, though it has no reason.
        assert!(identity_point(&doc).reasons.is_empty());
        let text = render(&doc);
        assert!(text.lines().next().unwrap().ends_with(" One point needs your answer."), "{text}");
        // The job's own film named again is no other film.
        let own = built_for(&held, &disc, named(1), Some(&film_of(179)));
        assert_eq!(own, built_for(&held, &disc, ReviewWith::default(), Some(&film_of(179))));
        assert!(titles_point(&own).sentence.starts_with("Titles: this disc holds 1 h 46 min of "));
    }

    /// Nothing is ripped yet at a hold after the copy, and a filed job's reasons were approved with it.
    #[test]
    fn a_hold_after_the_copy_and_a_filed_job_do_not_say_the_film_is_short() {
        let disc = copy_disc();
        let mut copied = copy_hold(&disc);
        copied.plan.as_mut().unwrap().reviews.push(ReviewReason::IdentityAmbiguous);
        let doc = built_for(&copied, &disc, named(2), Some(&tmdb_of(TmdbKind::Movie, 2, Some(300))));
        assert_eq!(doc.identity.short, None);
        assert!(doc.points.iter().all(|point| !point.sentence.contains("one of two discs")), "{:?}", doc.points);
        let disc = film_disc();
        let mut filed = only_short(&disc);
        (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
        let doc = sheet(&filed, &disc, false);
        assert!(doc.points.iter().all(|point| !point.sentence.contains("one of two discs")), "{:?}", doc.points);
        // Nor for another film: a filed job has no open point.
        let doc = built_for(&filed, &disc, named(2), Some(&tmdb_of(TmdbKind::Movie, 2, Some(179))));
        assert_eq!(doc.identity.short, None);
        assert!(doc.points.iter().all(|point| !point.sentence.contains("one of two discs")), "{:?}", doc.points);
    }

    // ---- The hold after the copy (phase 3 pull request 6, Task 4; rulings T36-R8 to T36-R10, T36-R13, T36-R19) ----

    /// The pretty JSON of a gate's document as pull request 5 wrote it (`a_gate_document_has_no_key_of_a_copy`).
    const GATE_GOLDEN: &str = include_str!("../tests/fixtures/review-doc-gate.json");

    /// What a hold after the copy adds to a document is not in a gate's. `as_recorded` takes out what the review page's
    /// answers have added to both since.
    #[test]
    fn a_gate_document_has_no_key_of_a_copy() {
        let disc = film_disc();
        let text = serde_json::to_string_pretty(&as_recorded(sheet(&record(&disc), &disc, false))).unwrap();
        assert_eq!(text, GATE_GOLDEN.replace("\r\n", "\n").trim_end(), "\n{text}");
        assert!(!text.contains("segments") && !text.contains("missing_from_copy"), "{text}");
    }

    /// Sentence 16, exact.
    const SENTENCE_16: &str = "The disc was copied whole. Say which title is the movie. Nothing is extracted until you \
         do. Each title names a file of the copy to play.";
    /// The keys of a copy hold's three titles, scan titles 2, 5 and 7.
    const COPY_KEYS: [&str; 3] = ["t00-00801", "t01-00805", "t02-00807"];
    const THIRD: u32 = 7;
    const THIRD_ID: &str = "t02-00807 title";

    /// `rival_disc` with a third scan title, 7 (playlist 00807): video and English TrueHD Atmos 7.1 at 1; 0:45:00, 12
    /// chapters, 9 GB, segments 5,6.
    pub(crate) fn copy_disc() -> Disc {
        let other: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS), (8, ENG_AC3_2CH), (9, ENG_PGS)];
        let short: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS)];
        let attrs: &[(u32, &str)] =
            &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
        let attrs_5: &[(u32, &str)] = &[(8, "20"), (9, "1:40:00"), (11, "30000000000"), (16, "00805.mpls"), (26, "4")];
        let attrs_7: &[(u32, &str)] = &[(8, "12"), (9, "0:45:00"), (11, "9000000000"), (16, "00807.mpls"), (26, "5,6")];
        let titles = [(SCAN_TITLE, attrs, other), (5, attrs_5, other), (THIRD, attrs_7, short)];
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
    }

    /// A job held after its copy (T36-R7, T36-R28): a copy plan whose three candidates all carry the film's role, with
    /// title_ambiguous; three title records with no rip and no decision, each with its index in the copy's scan.
    pub(crate) fn copy_hold(disc: &Disc) -> JobRecord {
        let mut held = record(disc);
        held.state = State::NeedsReview { held: Held::AfterCopy };
        let plan = held.plan.as_mut().unwrap();
        plan.mode = Mode::Copy;
        plan.reviews = vec![ReviewReason::TitleAmbiguous];
        plan.evidence.candidates = vec![SCAN_TITLE, SECOND, THIRD];
        let first = plan.titles[0].clone();
        plan.titles = [SCAN_TITLE, SECOND, THIRD]
            .into_iter()
            .zip(COPY_KEYS)
            .map(|(number, key)| {
                let scanned = disc.title(number).unwrap();
                PlannedTitle {
                    key: key.to_string(),
                    title: number,
                    seconds: scanned.seconds,
                    size: scanned.size,
                    source_file: scanned.source_file.clone(),
                    ..first.clone()
                }
            })
            .collect();
        let first = held.titles[0].clone();
        held.titles = [SCAN_TITLE, SECOND, THIRD]
            .into_iter()
            .zip(COPY_KEYS)
            .enumerate()
            .map(|(at, (number, key))| TitleRecord {
                key: key.to_string(),
                scan_title: number,
                rip_index: None,
                attempts: 0,
                verified: false,
                decision: None,
                copy_index: Some(at as u32),
                read_failures: 0,
                left_out: None,
                ..first.clone()
            })
            .collect();
        held
    }

    /// The document of `record` with a path to play in the copy for each title but the last.
    pub(crate) fn copy_doc(record: &JobRecord, disc: &Disc) -> ReviewDoc {
        let staged: BTreeMap<String, String> = [("t00-00801", "00003"), ("t01-00805", "00004")]
            .into_iter()
            .map(|(key, clip)| (key.to_string(), format!("S:/staging/job-1/backup/BDMV/STREAM/{clip}.m2ts")))
            .collect();
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with: ReviewWith::default(),
            tmdb: None,
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &Settings::default(),
        })
        .unwrap()
    }

    /// Sentence 14, exact, for scan title `title`.
    fn sentence_14(title: u32) -> String {
        format!("title {title} was not extracted from the copy: this version cannot extract it after the job is filed")
    }

    /// Sentence 23, exact, for scan title `title`.
    fn sentence_23(title: u32) -> String {
        format!(
            "title {title} was not extracted from the copy: this version cannot extract it once the titles are chosen"
        )
    }

    /// A job of `mode` in `state` after the copy was extracted (T36-R21, T36-E21): the first title is the film, the
    /// other two are not wanted. The titles at the positions of `extracted` have a `rip_index`, as extraction posts.
    fn after_extraction(disc: &Disc, mode: Mode, state: State, extracted: &[usize]) -> JobRecord {
        let mut job = copy_hold(disc);
        job.state = state;
        job.filed_unix = Some(1_000);
        for at in extracted {
            job.titles[*at].rip_index = Some(*at as u32);
        }
        let plan = job.plan.as_mut().unwrap();
        plan.mode = mode;
        plan.titles[1].role = PlannedRole::NotWanted;
        plan.titles[2].role = PlannedRole::NotWanted;
        job
    }

    /// A job filed from a copy that extracted only the first title.
    pub(crate) fn filed_copy(disc: &Disc, mode: Mode) -> JobRecord {
        after_extraction(disc, mode, State::Filed, &[0])
    }

    /// A copy job held again at the disposition gate after its extraction of the first title.
    pub(crate) fn gate_copy(disc: &Disc) -> JobRecord {
        after_extraction(disc, Mode::Copy, State::NeedsReview { held: Held::DispositionGate }, &[0])
    }

    #[test]
    fn a_filed_copy_jobs_sheet_lists_a_title_never_extracted_as_not_wanted_with_no_path() {
        let disc = copy_disc();
        let doc = sheet(&filed_copy(&disc, Mode::Copy), &disc, false);
        assert_eq!(doc.held, HeldAs::Filed);
        let never: Vec<bool> = doc.titles.iter().map(|title| title.not_extracted).collect();
        assert_eq!(never, vec![false, true, true]);
        for key in &COPY_KEYS[1..] {
            let title = doc.titles.iter().find(|title| title.key == *key).unwrap();
            assert_eq!((title.role.as_str(), title.staged_path.as_deref()), ("not_wanted", None));
            let item = &title.items[0];
            assert_eq!((item.stands.as_str(), item.path.as_deref()), ("not_wanted", None));
        }
        assert!(serde_json::to_string(&doc).unwrap().contains(r#""not_extracted":true"#));
    }

    #[test]
    fn a_direct_jobs_sheet_never_carries_the_not_extracted_marker() {
        let disc = copy_disc();
        let doc = sheet(&filed_copy(&disc, Mode::Direct), &disc, false);
        assert!(doc.titles.iter().all(|title| !title.not_extracted), "{:?}", doc.titles);
        assert!(!serde_json::to_string(&doc).unwrap().contains("not_extracted"));
    }

    #[test]
    fn a_document_saved_without_the_marker_still_reads() {
        let disc = copy_disc();
        let doc = sheet(&filed_copy(&disc, Mode::Copy), &disc, false);
        let mut text: serde_json::Value = serde_json::to_value(&doc).unwrap();
        for title in text["titles"].as_array_mut().unwrap() {
            title.as_object_mut().unwrap().remove("not_extracted");
        }
        let read: ReviewDoc = serde_json::from_value(text).unwrap();
        assert!(read.titles.iter().all(|title| !title.not_extracted));
    }

    #[test]
    fn a_title_that_was_never_extracted_cannot_be_given_a_role_after_filing() {
        let disc = copy_disc();
        let doc = sheet(&filed_copy(&disc, Mode::Copy), &disc, false);
        // The whole refusal: this one has no code and no place.
        let given = |entries: Vec<TitleOverrideEntry>| super::check(&doc, &roles(entries));
        let feature = || entry(SCAN_TITLE, TitleRole::Feature);
        let no_role = |title| entry(title, TitleRole::Ignored);
        // A feature, or a cut, for a title that was never extracted: sentence 14, for the title named.
        let refused = given(vec![feature(), entry(SECOND, TitleRole::Feature)]);
        assert_eq!(refused, Err(sentence_14(SECOND).into()));
        let refused = given(vec![feature(), no_role(SECOND), entry(THIRD, cut("Extended Cut"))]);
        assert_eq!(refused, Err(sentence_14(THIRD).into()));
        // Not wanted is what it stands as, so it is taken; so is a role for the title that was extracted.
        assert_eq!(given(vec![feature(), no_role(SECOND), no_role(THIRD)]), Ok(()));
        let cut_it = given(vec![entry(SCAN_TITLE, cut("Extended Cut")), no_role(SECOND), no_role(THIRD)]);
        assert_eq!(cut_it, Ok(()));
    }

    /// T36-E21: at a hold after the extraction the refusal is sentence 23, whose words do not say the job is filed.
    #[test]
    fn a_title_that_was_never_extracted_cannot_be_given_a_role_at_a_hold_after_the_extraction() {
        let disc = copy_disc();
        let doc = sheet(&gate_copy(&disc), &disc, false);
        assert_eq!(doc.held, HeldAs::Gate);
        let never: Vec<bool> = doc.titles.iter().map(|title| title.not_extracted).collect();
        assert_eq!(never, vec![false, true, true]);
        // The whole refusal: this one has no code and no place.
        let given = |entries: Vec<TitleOverrideEntry>| super::check(&doc, &roles(entries));
        let film = entry(SCAN_TITLE, TitleRole::Feature);
        let none = |title| entry(title, TitleRole::Ignored);
        let refused = given(vec![film.clone(), entry(SECOND, cut("Extended Cut")), none(THIRD)]);
        assert_eq!(refused, Err(sentence_23(SECOND).into()));
        let refused = given(vec![film.clone(), none(SECOND), entry(THIRD, TitleRole::Feature)]);
        assert_eq!(refused, Err(sentence_23(THIRD).into()));
        assert_eq!(given(vec![film, none(SECOND), none(THIRD)]), Ok(()));
    }

    /// T36-E21: the marker is a fact of the record. A title that was extracted and then answered as not wanted has a
    /// `rip_index` and its file, so it is not marked and can be given a role again, on a filed job and at a hold.
    #[test]
    fn a_title_that_was_extracted_and_then_not_wanted_can_be_given_a_role_again() {
        let disc = copy_disc();
        let both = |state| after_extraction(&disc, Mode::Copy, state, &[0, 1]);
        for state in [State::Filed, State::NeedsReview { held: Held::DispositionGate }] {
            let doc = sheet(&both(state), &disc, false);
            let never: Vec<bool> = doc.titles.iter().map(|title| title.not_extracted).collect();
            assert_eq!(never, vec![false, false, true]);
            let wanted = [entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, cut("Extended Cut"))];
            let mut answers = wanted.to_vec();
            answers.push(entry(THIRD, TitleRole::Ignored));
            assert_eq!(check(&doc, &roles(answers)), Ok(()));
            let mut third = wanted.to_vec();
            third.push(entry(THIRD, TitleRole::Feature));
            assert!(check(&doc, &roles(third)).is_err());
        }
    }

    #[test]
    fn a_direct_job_can_give_a_title_it_did_not_want_a_role_after_filing() {
        let disc = copy_disc();
        let doc = sheet(&filed_copy(&disc, Mode::Direct), &disc, false);
        let given = vec![
            entry(SCAN_TITLE, TitleRole::Feature),
            entry(SECOND, cut("Extended Cut")),
            entry(THIRD, TitleRole::Ignored),
        ];
        assert_eq!(check(&doc, &roles(given)), Ok(()));
    }

    #[test]
    fn a_copy_hold_offers_every_candidate_with_scan_data_only() {
        let disc = copy_disc();
        let held = copy_hold(&disc);
        assert_eq!(nothing_to_review(&held), None);
        let doc = copy_doc(&held, &disc);
        assert_eq!((doc.format.as_str(), doc.held), (DOC_FORMAT, HeldAs::AfterCopy));
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!((point.kind, point.title_key.as_deref(), point.answerable), (PointKind::Titles, None, true));
        assert_eq!(point.reasons, vec![ReviewReason::TitleAmbiguous]);
        assert!(point.sentence.ends_with(SENTENCE_16), "{}", point.sentence);
        assert_eq!(point.items, vec![FIRST_ID, SECOND_ID, THIRD_ID]);
        let facts: Vec<(&str, u32, Option<u32>, Option<u32>, Option<u64>, Option<&str>)> = doc
            .titles
            .iter()
            .map(|title| {
                let segments = title.segments.as_deref();
                (title.key.as_str(), title.scan_title, title.seconds, title.chapters, title.bytes, segments)
            })
            .collect();
        assert_eq!(
            facts,
            vec![
                ("t00-00801", 2, Some(7122), Some(24), Some(40_000_000_000), Some("1,2,3")),
                ("t01-00805", 5, Some(6000), Some(20), Some(30_000_000_000), Some("4")),
                ("t02-00807", 7, Some(2700), Some(12), Some(9_000_000_000), Some("5,6")),
            ]
        );
        let paths: Vec<Option<&str>> = doc.titles.iter().map(|title| title.staged_path.as_deref()).collect();
        let clip = |n: &str| format!("S:/staging/job-1/backup/BDMV/STREAM/{n}.m2ts");
        assert_eq!(paths, vec![Some(clip("00003").as_str()), Some(clip("00004").as_str()), None]);
        for title in &doc.titles {
            // One title item each, standing as nothing yet: the plan's roles are not answers (T36-R28).
            assert_eq!(title.items.len(), 1, "{:?}", title.items);
            let only = &title.items[0];
            assert_eq!((only.kind, only.stands.as_str(), title.role.as_str()), (ItemKind::Title, "", ""));
            assert_eq!(only.path, title.staged_path);
            assert!(!title.missing_from_copy && title.final_path.is_none());
        }
        assert_eq!(
            question(item(&doc, FIRST_ID)),
            "title t00-00801 is:  f the movie   c a named cut   n not wanted     [Enter = leave unanswered]"
        );
        assert_eq!(answer_line(item(&doc, FIRST_ID), "feature"), "title t00-00801: the movie");
        let text = serde_json::to_string(&doc).unwrap();
        assert!(text.contains(r#""held":"after_copy""#) && text.contains(r#""segments":"1,2,3""#), "{text}");
        assert!(!text.contains("missing_from_copy"), "{text}");
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
        // Every other hold of a copy job still has nothing to review.
        let mut copying = held.clone();
        copying.state = State::Ejected { after_copy: true };
        assert!(nothing_to_review(&copying).is_some());
    }

    #[test]
    fn a_copy_hold_with_no_identity_asks_for_the_film_too() {
        let disc = copy_disc();
        let mut held = copy_hold(&disc);
        let found = unknown(&disc).plan.unwrap().identity;
        let plan = held.plan.as_mut().unwrap();
        (plan.identity, plan.identity_confidence) = (found, 0.0);
        plan.reviews = vec![ReviewReason::IdentityUnknown];
        let doc = copy_doc(&held, &disc);
        let kinds: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(kinds, vec![(PointKind::Identity, true), (PointKind::Titles, true)]);
        assert_eq!(doc.points[0].items, vec![IDENTITY_ID]);
        // With no reason of its own the titles point is still there, with sentence 16 alone.
        assert_eq!(doc.points[1].reasons, vec![]);
        assert_eq!(doc.points[1].sentence, format!("Titles: t{}", &SENTENCE_16[1..]));
        let answers = answers_of(&doc, &words(&[(IDENTITY_ID, "movie 900001"), (SECOND_ID, "feature")])).unwrap();
        assert_eq!(answers.overrides.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }));
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        let text = render(&doc);
        let head = "Held since 15 Jan. Identified by no database (0.00). 2 points need your answer.\n";
        assert!(text.starts_with(head), "{text}");
        // Without a plan's identity reason there is no identity point.
        assert!(copy_doc(&copy_hold(&disc), &disc).points.iter().all(|point| point.kind != PointKind::Identity));
    }

    #[test]
    fn a_title_the_copy_does_not_hold_is_marked_and_takes_no_role() {
        let disc = copy_disc();
        let mut held = copy_hold(&disc);
        held.titles[2].copy_index = None;
        let doc = copy_doc(&held, &disc);
        let marked: Vec<bool> = doc.titles.iter().map(|title| title.missing_from_copy).collect();
        assert_eq!(marked, vec![false, false, true]);
        let third = item(&doc, THIRD_ID);
        let note = Evidence { kind: "note".to_string(), text: "not in the copy's scan".to_string() };
        assert_eq!(third.evidence, vec![note]);
        assert!(serde_json::to_string(&doc).unwrap().contains(r#""missing_from_copy":true"#));
        let text = render(&doc);
        let row = "   title t02-00807   0:45:00   12 chapters   9.0 GB   segments 5,6   not in the copy's scan\n";
        assert!(text.contains(row), "{text}");
        let refused = Err("title 7 is not in the copy's scan, so it cannot be extracted".to_string());
        for role in [TitleRole::Feature, cut("Made Up Cut")] {
            assert_eq!(check(&doc, &roles(vec![entry(SCAN_TITLE, TitleRole::Ignored), entry(THIRD, role)])), refused);
        }
        // Not wanted is an answer it takes.
        let one = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(THIRD, TitleRole::Ignored)]);
        assert_eq!(check(&doc, &one), Ok(()));
    }

    /// Nothing stands after a copy of the whole disc and nothing is proposed, but each title's length can be compared
    /// with TMDb's (RF-E28). The printed sheet says nothing of it.
    #[test]
    fn a_whole_copy_s_titles_have_their_difference_from_tmdb_and_print_none() {
        let disc = copy_disc();
        let held = copy_hold(&disc);
        let sheet = |tmdb: Option<TmdbRecord>, with: ReviewWith| {
            build(&DocInputs { tmdb: tmdb.as_ref(), with, ..folders::inputs_of(&held, &disc) }).unwrap()
        };
        let own = |minutes: Option<u32>| sheet(minutes.map(film_of), ReviewWith::default());
        let doc = own(Some(119));
        let wanted = [(None, tmdb_diff(0, 119)), (None, tmdb_diff(-19, 119)), (None, tmdb_diff(-74, 119))];
        assert_eq!(proposals(&doc), wanted);
        assert_eq!(render(&doc), render(&own(None)));
        assert_eq!(proposals(&own(None)), vec![(None, None); 3]);
        // The length is that of the movie the sheet is for.
        let other = tmdb_of(TmdbKind::Movie, 2, Some(100));
        assert_eq!(proposals(&sheet(Some(other.clone()), named(2)))[1], (None, tmdb_diff(0, 100)));
        assert_eq!(proposals(&sheet(Some(other), ReviewWith::default())), vec![(None, None); 3]);
    }

    #[test]
    fn an_approval_after_the_copy_without_a_wanted_title_is_refused() {
        let disc = copy_disc();
        let doc = copy_doc(&copy_hold(&disc), &disc);
        let no_title = "job job-1 is held after its copy: say which titles to extract (review job-1)";
        assert_eq!(check(&doc, &Overrides::default()), Err(no_title.to_string()));
        let nothing = "the answers leave no title to extract: give at least one title a role, or discard the job";
        let all_not = roles(vec![
            entry(SCAN_TITLE, TitleRole::Ignored),
            entry(SECOND, TitleRole::Ignored),
            entry(THIRD, TitleRole::Ignored),
        ]);
        assert_eq!(check(&doc, &all_not), Err(nothing.to_string()));
        // Titles left unnamed are not wanted (T36-R9), so one not wanted leaves nothing either.
        assert_eq!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Ignored)])), Err(nothing.to_string()));
        let tracks = "job job-1 is held after its copy: its tracks are answered once its titles are extracted";
        let audio = vec![AudioTrackOverride { title: SCAN_TITLE, stream: 1, action: AudioOverride::Drop }];
        let with_audio = Overrides { audio, ..roles(vec![entry(SCAN_TITLE, TitleRole::Feature)]) };
        assert_eq!(check(&doc, &with_audio), Err(tracks.to_string()));
        // A track answer is refused before a missing title answer.
        let audio_only = Overrides { titles: vec![], ..with_audio.clone() };
        assert_eq!(check(&doc, &audio_only), Err(tracks.to_string()));
        let subtitles = vec![SubtitleTrackOverride { title: SECOND, stream: 9, action: SubtitleOverride::Drop }];
        assert_eq!(check(&doc, &Overrides { subtitles, ..Overrides::default() }), Err(tracks.to_string()));
        let collision = vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }];
        assert_eq!(check(&doc, &Overrides { collision, ..Overrides::default() }), Err(tracks.to_string()));
        // One title named is enough: the others need no role on this sheet.
        assert_eq!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Feature)])), Ok(()));
        // The checks of T34-R8 stay.
        let films = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, TitleRole::Feature)]);
        let one_file = "titles 2 and 5 are given the same role and name, so both would be one file";
        assert_eq!(check(&doc, &films), Err(one_file.to_string()));
        let nameless = roles(vec![entry(SECOND, cut("///"))]);
        assert_eq!(check(&doc, &nameless), Err("title 5's cut needs a name of 1 to 32 characters".to_string()));
        let episodes = roles(vec![entry(SECOND, TitleRole::Episodes { season: 1, episodes: vec![1] })]);
        let given = "job job-1: a movie's titles take movie roles, not episode numbers.";
        assert_eq!(check(&doc, &episodes), Err(given.to_string()));
        // A title the copy hold does not offer.
        let elsewhere = roles(vec![entry(4, TitleRole::Feature)]);
        let lacking = "the answers name title 4, which this sheet does not offer";
        assert_eq!(check(&doc, &elsewhere), Err(lacking.to_string()));
    }

    #[test]
    fn titles_the_answers_do_not_name_are_not_wanted() {
        let disc = copy_disc();
        let doc = copy_doc(&copy_hold(&disc), &disc);
        // Naming one title gives that title alone; nothing stands for the others.
        let answers = answers_of(&doc, &words(&[(SECOND_ID, "feature")])).unwrap();
        assert_eq!(answers.overrides.titles, vec![entry(SECOND, TitleRole::Feature)]);
        let named = naming_every_title(&doc, answers.overrides.clone());
        assert_eq!(
            named.titles,
            vec![
                entry(SCAN_TITLE, TitleRole::Ignored),
                entry(SECOND, TitleRole::Feature),
                entry(THIRD, TitleRole::Ignored)
            ]
        );
        assert_eq!(Overrides { titles: vec![], ..named.clone() }, Overrides { titles: vec![], ..answers.overrides });
        assert_eq!(check(&doc, &named), Ok(()));
        // A cut keeps its name, and a title named not wanted stays so.
        let given = roles(vec![entry(THIRD, cut("Made Up Cut")), entry(SCAN_TITLE, TitleRole::Ignored)]);
        let named = naming_every_title(&doc, given);
        assert_eq!(
            named.titles,
            vec![
                entry(SCAN_TITLE, TitleRole::Ignored),
                entry(SECOND, TitleRole::Ignored),
                entry(THIRD, cut("Made Up Cut"))
            ]
        );
        // On a gate's document the answers are unchanged.
        let gate = rival_sheet(&rival_disc());
        let one = roles(vec![entry(SECOND, TitleRole::Feature)]);
        assert_eq!(naming_every_title(&gate, one.clone()), one);
        assert_eq!(naming_every_title(&gate, Overrides::default()), Overrides::default());
    }

    #[test]
    fn a_copy_hold_shows_hash_errors() {
        let disc = copy_disc();
        let mut held = copy_hold(&disc);
        for title in &mut held.titles {
            title.rip_reviews = vec![ReviewReason::CopyHashErrors];
        }
        let doc = copy_doc(&held, &disc);
        // No rip point: the hash errors are said on the titles point.
        assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
        let point = &doc.points[0];
        assert_eq!(point.kind, PointKind::Titles);
        assert_eq!(point.reasons, vec![ReviewReason::TitleAmbiguous, ReviewReason::CopyHashErrors]);
        assert!(point.sentence.contains(&capitalised(COPY_HASH_ERRORS)), "{}", point.sentence);
        assert!(point.sentence.ends_with(SENTENCE_16), "{}", point.sentence);
        assert!(doc.reasons.contains(&ReviewReason::CopyHashErrors));
        let text = render(&doc);
        let said = "   The copy of the disc finished, but parts of it failed their checks, so some";
        assert!(text.contains(said), "{text}");
    }

    #[test]
    fn the_sheet_of_a_copy_hold_lists_each_title_with_its_segments_and_file_to_play() {
        let disc = copy_disc();
        let mut held = copy_hold(&disc);
        held.titles[2].copy_index = None;
        let text = render(&copy_doc(&held, &disc));
        let expected = "\
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the movie.
   Several titles look alike, or the likeliest one runs far from the movie's length.
   The disc was copied whole.
   Say which title is the movie.
   Nothing is extracted until you do.
   Each title names a file of the copy to play.

   title t00-00801   1:58:42   24 chapters   40.0 GB   segments 1,2,3
   To play: S:/staging/job-1/backup/BDMV/STREAM/00003.m2ts
   title t01-00805   1:40:00   20 chapters   30.0 GB   segments 4
   To play: S:/staging/job-1/backup/BDMV/STREAM/00004.m2ts
   title t02-00807   0:45:00   12 chapters   9.0 GB   segments 5,6   not in the copy's scan
";
        assert_eq!(text, expected, "\n{text}");
    }

    /// T44-R16: a TV plan held after its copy has the sheet of its identity's kind, and either can be answered.
    #[test]
    fn a_tv_plan_held_after_its_copy_can_be_answered() {
        let disc = copy_disc();
        let mut held = copy_hold(&disc);
        held.plan.as_mut().unwrap().kind = Kind::Tv;
        // Its identity is a film: the film's copy sheet.
        let doc = copy_doc(&held, &disc);
        assert!(!doc.tv && doc.show.is_none());
        assert!(doc.points.iter().all(|point| point.answerable), "{:?}", doc.points);
        assert_eq!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Feature)])), Ok(()));
        // With no identity: a show's sheet, one episode item per offered title.
        let plan = held.plan.as_mut().unwrap();
        plan.identity.tmdb = None;
        plan.reviews.push(ReviewReason::IdentityUnknown);
        let doc = copy_doc(&held, &disc);
        assert!(doc.tv && doc.show.is_some());
        let points: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(points, vec![(PointKind::Identity, true), (PointKind::Titles, true)]);
        assert!(doc.titles.iter().all(|title| title.items.len() == 1 && title.items[0].kind == ItemKind::Episode));
        let episode = |title: u32| TitleRole::Episodes { season: 1, episodes: vec![title] };
        assert_eq!(check(&doc, &roles(vec![entry(SECOND, episode(1))])), Ok(()));
        assert!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Feature)])).is_err());
    }
}
