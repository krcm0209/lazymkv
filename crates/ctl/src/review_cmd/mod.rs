//! `lazymkvctl review` (phase 3 design, parts 6.3, 7 and 11; rulings T32-R1, T32-R3, T32-R6, T32-E15, T33-R13): the
//! owner's command for settling a held job, and for changing a filed one. It asks the engine for the job's
//! review document, prints the sheet (`review_doc::render`), asks one short question per open item (one letter, or
//! Enter), and sends one `review_action` with the answers: `approve` for a held job, `refinalise` for a filed one.
//! Each request goes over a connection of its own (`peer::ask`), so an answer may take as long as the user needs.
//! Standard error never holds a subtitle line: the owner's dialogue text goes to standard output only, as part of the
//! sheet.

mod discard;
mod episodes;
mod folder;
mod guided;
mod identity;
mod one_line;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::lookup::tmdb::TmdbIdentity;
use lazymkv_core::remembered::TitleRole;
use lazymkv_core::review_doc::{self, Answers, DocTitle, HeldAs, Item, ItemKind, PointKind, ReviewDoc, IDENTITY_ID};
use lazymkv_core::review_tv;
use lazymkv_dev::Args;
use lazymkv_platform::IpcConnector;
use serde_json::json;

use crate::engine_cmds::{ENGINE_COMMANDS, print_json};
use crate::peer::ask;
use crate::{argument_error, Env};

pub(crate) use discard::discard;
use one_line::approval;

/// Whether `word`, a title's role or the answer for it, makes it neither the film nor an episode: not wanted, or an
/// extra, whose tracks are not asked about.
fn is_no_main_title(word: &str) -> bool {
    [NOT_WANTED, EXTRA].contains(&word)
}

/// The line that ends a review nothing came of: the owner said "not yet", or the input ended.
pub(crate) const NOTHING_CHANGED: &str = "Nothing was changed.";
/// The line after the engine's `ok` to the answers (ruling T32-R6): it says how to watch the job, and does not wait for
/// the remux.
const ACCEPTED: &str = "Accepted. The job is queued to file; watch it with: lazymkvctl watch";
/// The line after the engine's `ok` to a discard: it names the job as the command was given it, and says the rip may be
/// deleted later when the staging share is down.
fn discarded(job: &str) -> String {
    format!("Discarded. Job {job}'s rip will be deleted (now, or when the staging share answers).")
}
/// Sentence 19: the line after the engine's `ok` to the answers of a job held after its copy (T36-R10).
const EXTRACTED: &str = "Accepted. The titles are extracted from the copy now.";
/// Sentence 20: said at a job held after its copy when no title is given a role; nothing is sent (T36-R10).
const NO_TITLE_ANSWERED: &str = "Not answered: which title is the film. Nothing is extracted until it is answered.";
/// Sentence 20's show form: said at a show held after its copy when every line is answered not wanted; nothing is
/// sent (T44-R21).
const NO_EPISODE_ANSWERED: &str =
    "Not answered: which titles are episodes. Nothing is extracted until one is answered.";
/// The line after the engine's `ok` to the answers of a filed job (ruling T33-R13): the job is queued to file again.
const REFILED: &str = "Accepted. The job is queued to file again; watch it with: lazymkvctl watch";
/// The question after the last item's of a filed job; Enter is "not yet", and there is no discard (ruling T33-R13).
const FILE_IT_AGAIN: &str = "File it again with these changes?  y yes   n not yet     [Enter = n]";
/// What is said of a filed job when no answer changes an item: nothing is asked and nothing is sent (ruling T33-R13).
const NO_CHANGE_FILED: &str = "Your answers change nothing, so the job stays as it is filed.";
/// The word for a title that is not wanted, as an answer and as the role that stands.
const NOT_WANTED: &str = "not_wanted";
/// The word for an extra (the what-to-keep design, plan 6, T7), used in the same way.
const EXTRA: &str = "extra";
/// The question after the last item's; Enter is "not yet" (ruling T32-E29).
const FILE_IT_NOW: &str = "File it now?  y yes   n not yet   x discard the job     [Enter = n]";
/// What is said before `FILE_IT_NOW` when no answer changes an item (ruling T32-E27).
const NO_CHANGE: &str = "Your answers change nothing: the job would file as it stands.";
/// What is said when a typed line is none of the choices, before the question is asked again.
const NOT_A_CHOICE: &str = "That is not one of the choices.";
/// Said after `NOT_A_CHOICE` when a number typed at the identity question is not on the list last shown (ruling
/// T34-E31).
const NUMBER_NAME: &str =
    "To search TMDb for a name that is a number, add a word to it, or type \"movie\" and its TMDb ID.";
/// Said in place of the line that gives the answers again when an answer holds a character a shell may change (ruling
/// T34-E28).
const NO_PLAIN_LINE: &str = "These answers hold characters a shell may change, so no line to repeat them is printed.";
/// Said in its place when no line gives the same answers again (`Session::as_typed`; the what-to-keep design, plan 3,
/// Task 7).
const NO_LINE_AGAIN: &str = "These answers cannot be given again in one line: it would also change tracks that you \
     left as they were.";
/// What is left unanswered when the titles stand as they are and two wanted titles share a final path (ruling
/// T34-E30).
const TITLES_UNANSWERED: &str = "which title is the film";
/// What is left unanswered when the open identity is left as it is and a wanted title has no final path (ruling
/// T34-E30).
const IDENTITY_UNANSWERED: &str = "which film this is";
/// What is left unanswered when the folder question is open and no folder is given.
const FOLDER_UNANSWERED: &str = "which folder it goes in";
/// Sentence 6: asked after `c` at a title's question, until the typed name is one a cut can have (T34-R8).
const CUT_NAME: &str =
    "Name of this cut, 1 to 32 characters, for example Extended Cut or Director's Cut. Enter goes back:";
/// The message of exit 4 when the engine's review document is not one this lazymkvctl reads: one of another format
/// than `review_doc::DOC_FORMAT` (T34-R16), or one that does not read as a document.
const UNREADABLE_DOCUMENT: &str = "lazymkvctl: the engine's review document is not one this version of lazymkvctl reads";

/// What the words after `review` ask for.
struct Options {
    job: String,
    /// `--all`: the document lists every item, not only those awaiting an answer.
    all: bool,
    /// `--json`: print the document itself, and nothing more.
    json: bool,
    /// Each `--answer ID=WORD`, as given: the title key may be left out of the id.
    answers: Vec<(String, String)>,
    /// `--yes`: send the answers without asking.
    yes: bool,
}

/// The words after `review` read as `Options`; Err is the argument error's text.
fn options(words: &[String]) -> Result<Options, String> {
    let mut args = Args::new(words, &["--all", "--json", "--answer", "--yes"]);
    let (all, json, yes) = (args.switch("--all"), args.switch("--json"), args.switch("--yes"));
    let given = args.flags("--answer")?;
    let mut left = args.positionals()?;
    if left.is_empty() {
        return Err("the following arguments are required: JOB".to_string());
    }
    let job = left.remove(0);
    if !left.is_empty() {
        return Err(format!("unrecognized arguments: {}", left.join(" ")));
    }
    let mut answers = Vec::new();
    for answer in given {
        // No item ID holds `=`, so the word after the first one is the answer, `=` and all (ruling T34-E28).
        match answer.split_once('=') {
            Some((id, word)) if !id.trim().is_empty() && !word.trim().is_empty() => {
                answers.push((id.trim().to_string(), word.trim().to_string()));
            }
            _ => return Err(format!("--answer takes ID=WORD, as in \"t00-00801 sub 9=sdh\", not \"{answer}\"")),
        }
    }
    if json && (yes || !answers.is_empty()) {
        return Err("--json prints the document and sends nothing; it does not go with --answer or --yes".to_string());
    }
    Ok(Options { job, all, json, answers, yes })
}

/// `lazymkvctl review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]` (`argv[0]` is `review`): request 1 is
/// `review`, then comes a second `review` for a show or a season the owner gave (phase 4 design, part 8.2) or for
/// another film picked at the questions or given beside a folder, then `review_action` (or `discard_preview` and
/// `discard`, or `discard` with an identity to remember). Exits 0 when the engine accepted, a filed job's
/// `refinalise` included (`REFILED`), when the owner said "not yet" or the input ended, when only the sheet was
/// printed, and when the answers to a filed job change nothing, so nothing is sent (`NO_CHANGE_FILED`); 1 when the
/// engine refused; 2 for an argument error; 4 when no engine answered or it closed the connection, or its review
/// document is not one this version reads.
pub(crate) fn run(argv: &[String], env: Env) -> i32 {
    let Env { connector, stdin, out, err, interactive, .. } = env;
    let options = match options(&argv[1..]) {
        Ok(options) => options,
        Err(message) => {
            let synopsis = ENGINE_COMMANDS.iter().find(|(command, _)| *command == "review").map_or("review", |(_, text)| text);
            let _ = writeln!(err, "usage: lazymkvctl {synopsis}");
            return argument_error(err, "review", &message);
        }
    };
    let document = match ask(connector, "review", json!({"job": options.job, "all": options.all})) {
        Ok(document) => document,
        Err(failure) => return failure.report(err),
    };
    if options.json {
        print_json(out, &document);
        return 0;
    }
    let Some(doc) = readable(document) else {
        let _ = writeln!(err, "{UNREADABLE_DOCUMENT}");
        return 4;
    };
    // The first document is built for the identity and the season as they stand (T43-R22).
    let built = Built { identity: doc.identity.tmdb, season: doc.show.as_ref().and_then(|show| show.season) };
    let job = options.job.clone();
    let input = BufReader::new(stdin);
    let (picked, season_given, folder) = (None, None, None);
    let (by_enter, confirmed) = (BTreeSet::new(), Vec::new());
    let all = options.all;
    let session =
        Session { connector, doc, job, all, built, picked, season_given, folder, by_enter, confirmed, input, out, err };
    if options.yes || !options.answers.is_empty() {
        session.on_the_command_line(&options)
    } else if interactive {
        session.guided()
    } else {
        session.sheet_only()
    }
}

/// The engine's reply read as a review document of `review_doc::DOC_FORMAT`; None for any other (T34-R16).
fn readable(document: serde_json::Value) -> Option<ReviewDoc> {
    serde_json::from_value::<ReviewDoc>(document).ok().filter(|doc| doc.format == review_doc::DOC_FORMAT)
}

/// What the document in hand was built for (design part 8.2): the identity and the season, as the first document
/// stands or as the `review` request asked again named them.
#[derive(Clone, Copy, PartialEq)]
struct Built {
    identity: Option<TmdbIdentity>,
    season: Option<u32>,
}

/// One review: the way to the engine, the document, what it was built for, and the owner's streams.
struct Session<'a> {
    connector: Option<&'a dyn IpcConnector>,
    doc: ReviewDoc,
    job: String,
    /// `--all`, which a `review` asked again keeps.
    all: bool,
    built: Built,
    /// The film or show the owner answered in this run (the identity question, Enter on its default included, or
    /// `--answer identity=`): what a show's approval carries (T43-E47) and what `r` remembers.
    picked: Option<TmdbIdentity>,
    /// The season the owner answered in this run (the season question, Enter on its standing season included, or
    /// `--answer season=`): what a show's approval carries (T43-E47).
    season_given: Option<u32>,
    /// The folder the owner answered in this run, at the folder question (Enter on the one it takes included) or with
    /// `--answer folder=`; None also for the folder a filed job is in.
    folder: Option<FolderAnswer>,
    /// The IDs whose word Enter gave, or the sheet without a question: they are sent as answers, and the user named
    /// nothing by them (KP3-E1).
    by_enter: BTreeSet<String>,
    /// The words the owner typed that are what the item stands as: they change nothing and are not printed, but they
    /// are sent as named (KP3-R9).
    confirmed: Vec<(String, String)>,
    input: BufReader<&'a mut dyn Read>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

impl Session<'_> {
    /// Whether the job is filed: its answers go to `refinalise`, and it is never discarded from here.
    fn filed(&self) -> bool {
        self.doc.held == HeldAs::Filed
    }

    /// Whether the job is held after its copy (T36-R19): only its identity, its season (a show's) and its titles are
    /// asked, and its answers start the extraction.
    fn after_copy(&self) -> bool {
        self.doc.held == HeldAs::AfterCopy
    }

    /// The job as a printed command line names it: with `--all` where this sheet was asked for with it, since a sound
    /// track in another language may be an item of that sheet alone (the what-to-keep design, plan 3, KP3-E24).
    fn job_again(&self) -> String {
        format!("{}{}", self.job, if self.all { " --all" } else { "" })
    }

    /// The sheet, then a blank line. Standard output only: the sheet holds the owner's subtitle lines.
    fn print_sheet(&mut self) {
        let _ = writeln!(self.out, "{}", review_doc::render(&self.doc));
    }

    /// No terminal and no answers: the sheet, and how to answer it. The ID of the folder is named where the sheet asks
    /// for one.
    fn sheet_only(mut self) -> i32 {
        self.print_sheet();
        let folder = self.asks_folder();
        if self.filed() {
            // A sheet that ends with why the job cannot be filed again says nothing more.
            if self.doc.cannot_refile.is_none() {
                let ids = match folder {
                    true => "\"identity\" for the film, and \"folder\" for the folder in your library.",
                    false => "and \"identity\" for the film.",
                };
                let _ = writeln!(
                    self.out,
                    "To change it, run lazymkvctl review {} at a terminal, or give --answer ID=WORD and --yes. \
                     An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, {ids}",
                    self.job_again()
                );
            }
            return 0;
        }
        let ids = match folder {
            true => {
                "\"collision\" for a file already in the library, and \"folder\" for the folder in your library."
            }
            false => "and \"collision\" for a file already in the library.",
        };
        let _ = writeln!(
            self.out,
            "To answer it, run lazymkvctl review {} at a terminal, or give --answer ID=WORD and --yes. \
             An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \"identity\" for the film, {ids}",
            self.job_again()
        );
        0
    }

    /// The library folder that is not set, so that no answer files the job; None for a job that has it.
    fn missing_folder(&self) -> Option<&'static str> {
        let folder = if self.doc.tv { "Shows" } else { "Movies" };
        self.doc.no_library_folder.then_some(folder)
    }

    /// Says before the last question that filing now would hold the job again for want of a library folder.
    fn say_no_folder(&mut self) {
        if let Some(folder) = self.missing_folder() {
            let _ = writeln!(self.out, "No {folder} folder is set. Filing now would hold the job again.");
        }
    }

    /// Ruling T34-E30, read from the document and `words` only: `IDENTITY_UNANSWERED` when the identity point is open
    /// (answerable, with a reason), the job names no film, `words` give none and a wanted title has no final path (one
    /// of a known film may have none for want of a library folder, or while its folder is open or gone); then
    /// `FOLDER_UNANSWERED` when `words` leave the folder open (`folder_left_open`); then
    /// `TITLES_UNANSWERED` when `words` give no title answer and two or more wanted titles share a final path. The
    /// engine holds such a job again.
    fn unanswered_points(&self, words: &[(String, String)]) -> Vec<String> {
        let folder = self.folder_left_open(words).then(|| FOLDER_UNANSWERED.to_string());
        // A show's sheet names every title and its identity in the answers it sends (T43-R11): the engine says what
        // is still missing when it holds the job again (design part 8.6), but for the folder, which has a question.
        if self.doc.show.is_some() {
            return folder.into_iter().collect();
        }
        // An extra is no title of the film.
        let is_wanted = |title: &&DocTitle| !is_no_main_title(&title.role);
        let wanted: Vec<&DocTitle> = self.doc.titles.iter().filter(is_wanted).collect();
        let mut unanswered = Vec::new();
        let identity_open = self.doc.points.iter().any(|point| {
            point.kind == PointKind::Identity
                && point.answerable
                && !point.reasons.is_empty()
                && point.items.iter().any(|id| id == IDENTITY_ID)
        });
        let known = self.doc.identity.tmdb.is_some() || words.iter().any(|(id, _)| id == IDENTITY_ID);
        if identity_open && !known && wanted.iter().any(|title| title.final_path.is_none()) {
            unanswered.push(IDENTITY_UNANSWERED.to_string());
        }
        unanswered.extend(folder);
        let items = self.doc.titles.iter().flat_map(|title| &title.items);
        let title_ids: Vec<&String> = items.filter(|item| item.kind == ItemKind::Title).map(|item| &item.id).collect();
        let titles_given = words.iter().any(|(id, _)| title_ids.contains(&id));
        let paths: Vec<&String> = wanted.iter().filter_map(|title| title.final_path.as_ref()).collect();
        let shared = paths.iter().enumerate().any(|(at, path)| paths[at + 1..].contains(path));
        if !titles_given && shared {
            unanswered.push(TITLES_UNANSWERED.to_string());
        }
        unanswered
    }

    /// The path, as the terminal shows it, of each collision item the sheet asks about that `words` leave unanswered:
    /// approving without an answer for it holds the job again (ruling T32-E26). None once a folder is answered that
    /// the sheet's paths are not in (`leaves_its_paths`): nothing is filed at them then.
    fn unanswered_collisions(&self, words: &[(String, String)]) -> Vec<String> {
        if self.leaves_its_paths() {
            return Vec::new();
        }
        let answered = |item: &Item| words.iter().any(|(id, _)| *id == item.id);
        let dropped = self.left_keys(words);
        self.questions()
            .into_iter()
            .filter(|(key, item)| item.kind == ItemKind::Collision && !answered(item) && !dropped.contains(key))
            .map(|(_, item)| review_doc::shown_path(&item))
            .collect()
    }

    /// The line before the last question for `what`, which is left unanswered: filing now holds the job, "again" when
    /// it is held now. For the folder while one that was picked is gone (`DocFolder.gone`), the engine looks for that
    /// one first.
    fn not_answered(&self, what: &str) -> String {
        let again = if self.filed() { "" } else { " again" };
        let then = match self.looks_for_the_old_folder(what) {
            true => format!("looks for the old folder again, and holds the job{again} if it is still gone"),
            false => format!("would hold the job{again}"),
        };
        format!("Not answered: {what}. Filing now {then}.")
    }

    /// The line in place of the accepted line for `what`, which was left unanswered: `not_answered`'s, once the engine
    /// has accepted.
    fn accepted_without(&self, what: &str) -> String {
        let again = if self.filed() { "" } else { " again" };
        let then = match self.looks_for_the_old_folder(what) {
            true => format!("lazymkv looks for the old folder again, and holds the job{again} if it is still gone"),
            false => format!("The job will be held{again} until {what} is answered"),
        };
        format!("Accepted. {then}.")
    }

    /// Whether `what` is the folder question and a folder that was picked is gone.
    fn looks_for_the_old_folder(&self, what: &str) -> bool {
        what == FOLDER_UNANSWERED && self.doc.folder.as_ref().is_some_and(|folder| folder.gone.is_some())
    }

    /// `id` as the document names an item: whole, or without its title key when the job has one title.
    fn full_id(&self, id: &str) -> String {
        let named = |each: &str| self.doc.titles.iter().flat_map(|title| &title.items).any(|item| item.id == each);
        match self.doc.titles.as_slice() {
            [only] if !named(id) && named(&format!("{} {id}", only.key)) => format!("{} {id}", only.key),
            _ => id.to_string(),
        }
    }

    /// `words` in the order of the document's items, so the line that gives them again reads as the sheet does; an id
    /// that is no item's (the identity's, the season's and the folder's) comes first.
    fn in_document_order(&self, mut words: Vec<(String, String)>) -> Vec<(String, String)> {
        let ids: Vec<&String> = self.doc.titles.iter().flat_map(|title| &title.items).map(|item| &item.id).collect();
        words.sort_by_key(|(id, _)| ids.iter().position(|each| *each == id).map_or(0, |at| at + 1));
        words
    }

    /// Whether `word`, given for `item`, is what the item stands as and so gives no answer: one from Enter when it is
    /// the standing word, a typed one as `review_doc::stands_as` says it.
    fn stands(&self, item: &Item, word: &str) -> bool {
        match self.by_enter.contains(&item.id) {
            true => word == item.stands,
            false => review_doc::stands_as(item, word),
        }
    }

    /// `words` for the line that gives them again, where every word counts as typed. A word from Enter that would be an
    /// answer there (`review_doc::stands_as`) is left out. None when that leaves a track of a group without its word
    /// and the group's first title has one, which would then be repeated onto the track (`review_tv::expand_groups`).
    fn as_typed(&self, words: Vec<(String, String)>) -> Option<Vec<(String, String)>> {
        let items = || self.doc.titles.iter().flat_map(|title| &title.items);
        let says_more = |(id, word): &(String, String)| {
            let item = items().find(|item| item.id == *id);
            item.is_some_and(|item| self.stands(item, word) && !review_doc::stands_as(item, word))
        };
        let (left_out, kept): (Vec<_>, Vec<_>) = words.into_iter().partition(says_more);
        let groups = self.doc.points.iter().flat_map(|point| point.group.iter().map(move |key| (point, key)));
        let has = |words: &[(String, String)], id: &str| words.iter().any(|(each, _)| each == id);
        let repeated = groups
            .flat_map(|(point, key)| review_tv::group_items(&self.doc, point, key))
            .any(|(first, id)| has(&left_out, &id) && has(&kept, &first));
        (!repeated).then_some(kept)
    }

    /// The keys of the titles that `words` answer `not_wanted` or `extra`.
    fn left_keys(&self, words: &[(String, String)]) -> Vec<String> {
        let given_up = |item: &Item| {
            item.kind == ItemKind::Title && words.iter().any(|(id, word)| *id == item.id && is_no_main_title(word))
        };
        self.doc.titles.iter().filter(|title| title.items.iter().any(given_up)).map(|title| title.key.clone()).collect()
    }

    /// The answers `words` and the `confirmed` ones give on this sheet (`review_doc::answers_given`, with the words
    /// that came from Enter as such); on a show's sheet with every other title named as it stands
    /// (`review_doc::naming_every_title`, T43-R11), so the guided and the one-line forms send one role per ripped title
    /// once one is named. A title whose line is a suggestion or shows nothing and that `words` leave out is refused
    /// here, before anything is sent (`review_tv::every_title_named`: sentence 20, T43-E55).
    fn answers_for(&self, words: &[(String, String)]) -> Result<Answers, String> {
        let given: Vec<(String, String)> = words.iter().chain(&self.confirmed).cloned().collect();
        let answers = review_doc::answers_given(&self.doc, &given, &self.by_enter);
        let mut answers = answers.map_err(|refusal| refusal.message)?;
        if self.doc.show.is_some() {
            review_tv::every_title_named(&self.doc, &answers.overrides).map_err(|refusal| refusal.message)?;
            let mut overrides = review_doc::naming_every_title(&self.doc, answers.overrides);
            // A title answered not wanted or an extra gets no track answer, also one a group's answer repeated onto it.
            let ignored: Vec<u32> = overrides
                .titles
                .iter()
                .filter(|entry| matches!(entry.role, TitleRole::Ignored | TitleRole::Extra))
                .map(|entry| entry.title)
                .collect();
            overrides.audio.retain(|entry| !ignored.contains(&entry.title));
            overrides.subtitles.retain(|entry| !ignored.contains(&entry.title));
            answers.overrides = overrides;
            for title in self.doc.titles.iter().filter(|title| ignored.contains(&title.scan_title)) {
                let track = |item: &&Item| matches!(item.kind, ItemKind::Audio | ItemKind::Subtitle);
                for item in title.items.iter().filter(track) {
                    answers.named.remove(&item.id);
                }
            }
        }
        Ok(answers)
    }

    /// One line of the owner's input, without its line end; None when the input ended or cannot be read.
    fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim().to_string()),
        }
    }

    fn nothing_changed(&mut self) -> i32 {
        let _ = writeln!(self.out, "{NOTHING_CHANGED}");
        0
    }

    /// Sends the owner's answers as `review_action`'s `approve` (`refinalise` for a filed job), and says how to watch
    /// the job when the engine accepts (ruling T32-R6); it does not wait for the remux. The accepted line is `ACCEPTED`
    /// for a held job and `REFILED` for a filed job. With something left `unanswered` the engine holds the job again,
    /// so each gets a line that says so (`accepted_without`) in place of the accepted line:
    /// `the file at <path>` for a collision (ruling T32-E26), `TITLES_UNANSWERED` or `IDENTITY_UNANSWERED` (ruling
    /// T34-E30), `FOLDER_UNANSWERED`; and with no library folder set, `Accepted. The job will be held again until a
    /// <kind> folder is set.` A job held after its copy gets `EXTRACTED` (sentence 19), and nothing is said to be left
    /// unanswered: the engine refuses answers that give no title a role, and holds the extracted job again for what it
    /// still needs.
    fn send(&mut self, answers: &Answers, unanswered: &[String]) -> i32 {
        let (action, accepted) = match self.doc.held {
            HeldAs::Filed => ("refinalise", REFILED),
            HeldAs::AfterCopy => ("approve", EXTRACTED),
            HeldAs::Gate => ("approve", ACCEPTED),
        };
        let unanswered = if self.after_copy() { &[] } else { unanswered };
        let no_folder = self
            .missing_folder()
            .map(|folder| format!("Accepted. The job will be held again until a {folder} folder is set."));
        let held_again: Vec<String> =
            unanswered.iter().map(|what| self.accepted_without(what)).chain(no_folder).collect();
        let payload = approval(&self.job, self.doc.stamp.as_deref(), answers, action);
        match ask(self.connector, "review_action", payload) {
            Ok(_) if held_again.is_empty() => {
                let _ = writeln!(self.out, "{accepted}");
                0
            }
            Ok(_) => {
                for said in held_again {
                    let _ = writeln!(self.out, "{said}");
                }
                0
            }
            Err(failure) => failure.report(self.err),
        }
    }
}
