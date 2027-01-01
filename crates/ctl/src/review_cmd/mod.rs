//! `lazymkvctl review` (phase 3 design, parts 6.3, 7 and 11; rulings T32-R1, T32-R3, T32-R6, T32-E15, T33-R13): the
//! owner's command for settling a held job, and for changing a filed one. It asks the engine for the job's
//! review document, prints the sheet (`review_doc::render`), asks one short question per open item (one letter, or
//! Enter), and sends one `review_action` with the answers: `approve` for a held job, `refinalise` for a filed one.
//! Which questions there are, what an answer does and what is sent is `core::review_flow`'s, which the desktop app asks
//! too; the prompts, the order in which the parts of one question are asked, and the printed lines are kept here.
//! Each request goes over a connection of its own (`peer::ask`), so an answer may take as long as the user needs. When
//! the job changed meanwhile the engine refuses the answers, and the new sheet is asked from its beginning.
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

use std::io::{BufRead, BufReader, Read, Write};

use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{
    self, Answers, DocTitle, FirstEpisode, HeldAs, Item, ItemKind, ReviewDoc, ReviewWith, FOLDER_ID,
};
use lazymkv_core::review_flow::{By, Flow, Given, Missing, Question, QuestionId};
use lazymkv_core::review_tv;
use lazymkv_dev::Args;
use lazymkv_platform::IpcConnector;
use serde_json::{json, Value};

use crate::engine_cmds::{ENGINE_COMMANDS, print_json};
use crate::peer::{ask, Failure};
use crate::{argument_error, Env};

pub(crate) use discard::discard;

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
const NO_TITLE_ANSWERED: &str = "Not answered: which title is the movie. Nothing is extracted until it is answered.";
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
/// Said when the engine refused the answers, or a discard, since the job was decided again after its sheet was made
/// (the review page's answers, task 8). `ITS_NEW_SHEET` follows in the same line, or why there is none in the next.
const CHANGED_MEANWHILE: &str = "This job changed while you were answering, so nothing was sent.";
/// Said after `CHANGED_MEANWHILE`, before the job's new sheet and its questions.
const ITS_NEW_SHEET: &str = "Here are its questions as they are now.";
/// Said after that refusal of answers given in one line, which are not sent again: the numbers of the new sheet may
/// mean something else.
const RUN_IT_AGAIN: &str = "Run the same command again to answer the sheet as it is now.";
/// Said in its place when no line gives the same answers again (`Session::as_typed`; the what-to-keep design, plan 3,
/// Task 7).
const NO_LINE_AGAIN: &str = "These answers cannot be given again in one line: it would also change tracks that you \
     left as they were.";
/// What is left unanswered when the titles stand as they are and two wanted titles share a final path (ruling
/// T34-E30).
const TITLES_UNANSWERED: &str = "which title is the movie";
/// What is left unanswered when the open identity is left as it is and a wanted title has no final path (ruling
/// T34-E30).
const IDENTITY_UNANSWERED: &str = "which movie this is";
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
    let (job, all, flow) = (options.job.clone(), options.all, Flow::new(doc));
    let session = Session { connector, job, all, flow, input: BufReader::new(stdin), out, err };
    if options.yes || !options.answers.is_empty() {
        session.on_the_command_line(&options)
    } else if interactive {
        session.guided()
    } else {
        session.sheet_only()
    }
}

/// The engine's reply read as a review document of `review_doc::DOC_FORMAT`; None for any other (T34-R16).
fn readable(document: Value) -> Option<ReviewDoc> {
    serde_json::from_value::<ReviewDoc>(document).ok().filter(|doc| doc.format == review_doc::DOC_FORMAT)
}

/// Whether the engine refused an answer since its sheet is no longer the job's (RF-R3).
fn is_out_of_date(failure: &Failure) -> bool {
    matches!(failure, Failure::Refused { code: Some(RefusalCode::OutOfDate), .. })
}

/// Why the guided questions of a sheet stopped before their end.
enum Stop {
    /// The input ended: nothing was sent.
    Ended,
    /// The engine refused something, or it is gone: the exit code, after the failure was printed.
    Failed(i32),
    /// The job is not the one of the sheet any more: nothing was sent, and its new sheet is asked.
    JobChanged,
}

/// One review: the way to the engine, the conversation, and the owner's streams.
struct Session<'a> {
    connector: Option<&'a dyn IpcConnector>,
    job: String,
    /// `--all`, which a `review` asked again keeps.
    all: bool,
    /// The sheet in hand and the answers given to it.
    flow: Flow,
    input: BufReader<&'a mut dyn Read>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

impl Session<'_> {
    /// Whether the job is filed: its answers go to `refinalise`, and it is never discarded from here.
    fn filed(&self) -> bool {
        self.flow.doc().held == HeldAs::Filed
    }

    /// Whether the job is held after its copy (T36-R19): only its identity, its season (a show's) and its titles are
    /// asked, and its answers start the extraction.
    fn after_copy(&self) -> bool {
        self.flow.doc().held == HeldAs::AfterCopy
    }

    /// The job as a printed command line names it: with `--all` where this sheet was asked for with it, since a sound
    /// track in another language may be an item of that sheet alone (the what-to-keep design, plan 3, KP3-E24).
    fn job_again(&self) -> String {
        format!("{}{}", self.job, if self.all { " --all" } else { "" })
    }

    /// The sheet, then a blank line. Standard output only: the sheet holds the owner's subtitle lines.
    fn print_sheet(&mut self) {
        let _ = writeln!(self.out, "{}", review_doc::render(self.flow.doc()));
    }

    /// No terminal and no answers: the sheet, and how to answer it. The ID of the folder is named where the sheet asks
    /// for one.
    fn sheet_only(mut self) -> i32 {
        self.print_sheet();
        let folder = self.asks_folder();
        if self.filed() {
            // A sheet that ends with why the job cannot be filed again says nothing more.
            if self.flow.doc().cannot_refile.is_none() {
                let ids = match folder {
                    true => "\"identity\" for the movie, and \"folder\" for the folder in your library.",
                    false => "and \"identity\" for the movie.",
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
             An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \"identity\" for the movie, {ids}",
            self.job_again()
        );
        0
    }

    /// The library folder that is not set, so that no answer files the job; None for a job that has it.
    fn missing_folder(&self) -> Option<&'static str> {
        let folder = if self.flow.doc().tv { "Shows" } else { "Movies" };
        self.flow.doc().no_library_folder.then_some(folder)
    }

    /// Says before the last question that filing now would hold the job again for want of a library folder.
    fn say_no_folder(&mut self) {
        if let Some(folder) = self.missing_folder() {
            let _ = writeln!(self.out, "No {folder} folder is set. Filing now would hold the job again.");
        }
    }

    /// What is left unanswered that the engine holds the job again for, or for the first time when it is filed, in the
    /// order it is said (rulings T32-E26, T34-E30): which film it is, which folder it goes in, which title is the film
    /// when two would be one file, and each file in the way. Which title is the film is said only when no title is
    /// answered (`titles_given`), since the engine refuses two that are answered alike. Nothing is said at a hold after
    /// the copy, whose job is held again for what it still needs. Of a show only its folder and the files in the way
    /// are: its season and its numbers are asked until they are answered.
    fn unanswered(&self, titles_given: bool) -> Vec<String> {
        if self.after_copy() {
            return Vec::new();
        }
        let doc = self.flow.doc();
        let is_film = doc.show.is_none();
        let has_path =
            |key: &String| doc.titles.iter().any(|title| title.key == *key && title.final_path.is_some());
        let all_missing = self.flow.missing();
        let mut unanswered: Vec<String> = Vec::new();
        if is_film && (all_missing.contains(&Missing::Identity) || self.none_kept_of_no_film(&all_missing)) {
            unanswered.push(IDENTITY_UNANSWERED.to_string());
        }
        for missing in all_missing {
            match missing {
                Missing::Folder => unanswered.push(FOLDER_UNANSWERED.to_string()),
                Missing::SameName(keys) if is_film && !titles_given && keys.iter().all(has_path) => {
                    let what = TITLES_UNANSWERED.to_string();
                    if !unanswered.contains(&what) {
                        unanswered.push(what);
                    }
                }
                Missing::FileInTheWay(key) => {
                    let title = doc.titles.iter().find(|title| title.key == key);
                    let items = title.into_iter().flat_map(|title| &title.items);
                    let files = items.filter(|item| item.kind == ItemKind::Collision);
                    let open = files.filter(|item| self.flow.given(&item.id).is_none());
                    unanswered.extend(open.map(|item| format!("the file at {}", review_doc::shown_path(item))));
                }
                _ => {}
            }
        }
        unanswered
    }

    /// Whether the film is left open and the answers keep no title of it. The conversation then names only the titles
    /// as `missing`; that the film is not known is said too (T34-E30). A title that stands as not wanted, or as an
    /// extra, needs no film.
    fn none_kept_of_no_film(&self, missing: &[Missing]) -> bool {
        let needs_a_film = |title: &DocTitle| title.final_path.is_none() && !is_no_main_title(&title.role);
        let is_open = |question: &Question| question.id == QuestionId::Identity && question.open;
        missing.contains(&Missing::Video)
            && self.flow.identity().is_none()
            && self.flow.doc().titles.iter().any(needs_a_film)
            && self.flow.questions().iter().any(is_open)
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
        what == FOLDER_UNANSWERED && self.flow.doc().folder.as_ref().is_some_and(|folder| folder.gone.is_some())
    }

    /// `id` as the document names an item: whole, or without its title key when the job has one title.
    fn full_id(&self, id: &str) -> String {
        match self.flow.doc().titles.as_slice() {
            [only] if self.item(id).is_none() && self.item(&format!("{} {id}", only.key)).is_some() => {
                format!("{} {id}", only.key)
            }
            _ => id.to_string(),
        }
    }

    /// The item `id` of the sheet; None for the identity, the season, the folder and an ID it does not have.
    fn item(&self, id: &str) -> Option<&Item> {
        self.flow.doc().titles.iter().flat_map(|title| &title.items).find(|item| item.id == id)
    }

    /// Whether the conversation asks `field` now. Not asked are the tracks of a title that is left out, and a file in
    /// the way of a title that is filed elsewhere (RF-R17).
    fn is_asked(&self, field: &str) -> bool {
        self.flow.questions().iter().flat_map(|question| &question.fields).any(|each| each.id == field)
    }

    /// The answers of this run that are listed before the last question and stand in the line that gives them again, in
    /// the document's order after the identity, the season and the folder. Left out is a word that is what the item
    /// stands as: it changes nothing, though a typed one is sent as named (KP3-R9). But said are
    ///
    /// - a show's line, always, since one that is named names them all (T43-R11);
    /// - a title with a proposal, whose word is an answer also when it equals what stands (T44-R7);
    /// - a word that was typed for a track, which holds it as it stands (RP-E82): it is in the line, but not listed;
    /// - each track of a group that was asked title by title, or the line would repeat the first one's (T43-E27).
    ///
    /// The answer of a group that was asked as one is said for its first title alone, which `review_tv::expand_groups`
    /// repeats. It is said for each title that is kept when the first one is not, and on a sheet built with a first
    /// episode (PU-15): the line sends no `first`, so its sheet has no numbers, lists the titles by scan title and can
    /// start the group with another one.
    fn said(&self) -> Vec<(String, Given)> {
        let doc = self.flow.doc();
        let sent = self.flow.sent();
        let is_sent = |id: &str| sent.iter().any(|(each, _)| each == id);
        let with_a_first = doc.show.as_ref().is_some_and(|show| show.first == Some(FirstEpisode::Given));
        let groups: Vec<(bool, String, String)> = doc
            .points
            .iter()
            .filter(|point| point.group.len() > 1)
            .flat_map(|point| point.group.iter().map(move |key| (point, key)))
            .flat_map(|(point, key)| {
                let as_one = self.flow.is_asked_as_one(point);
                review_tv::group_items(doc, point, key).into_iter().map(move |(first, own)| (as_one, first, own))
            })
            .collect();
        let is_said = |(id, given): &&(String, Given)| {
            let Some(item) = self.item(id) else { return id != FOLDER_ID || self.flow.folder().is_some() };
            let of_a_group = groups.iter().find(|(_, _, own)| own == id);
            match (item.kind, of_a_group) {
                (ItemKind::Episode, _) | (_, Some((false, _, _))) => true,
                (_, _) if stands(item, given) && !holds(item, given) => is_proposal(item),
                (_, Some((true, first, _))) => first == id || with_a_first || !is_sent(first),
                (_, None) => true,
            }
        };
        let mut said: Vec<(String, Given)> = sent.iter().filter(is_said).cloned().collect();
        let ids: Vec<&String> = doc.titles.iter().flat_map(|title| &title.items).map(|item| &item.id).collect();
        said.sort_by_key(|(id, _)| ids.iter().position(|each| *each == id).map_or(0, |at| at + 1));
        said
    }

    /// `said` for the line that gives the answers again, where every word counts as typed and so holds its track
    /// (`holds`), as Enter does not. So a track's word from Enter is left out, but where the group's first title has a
    /// typed one, which would then be repeated onto the track (`review_tv::expand_groups`). On a sheet built with a
    /// first episode any title of the group can be the first one of the line's sheet (`said`). None when such a word
    /// would be an answer on the line (`review_doc::stands_as`).
    fn as_typed(&self, said: Vec<(String, Given)>) -> Option<Vec<(String, String)>> {
        let doc = self.flow.doc();
        let groups = doc.points.iter().flat_map(|point| point.group.iter().map(move |key| (point, key)));
        let of_groups: Vec<(String, String)> =
            groups.flat_map(|(point, key)| review_tv::group_items(doc, point, key)).collect();
        let by_enter = |(id, given): &(String, Given)| {
            given.by == By::Proposal && self.item(id).is_some_and(|item| is_track(item) && stands(item, given))
        };
        let is_typed = |id: &str| said.iter().any(|each| each.0 == id && !by_enter(each));
        let with_a_first = doc.show.as_ref().is_some_and(|show| show.first == Some(FirstEpisode::Given));
        let is_needed = |id: &str| {
            let firsts: Vec<&String> = of_groups.iter().filter(|(_, own)| own == id).map(|(first, _)| first).collect();
            of_groups.iter().any(|(first, own)| {
                firsts.contains(&first) && (own == first || with_a_first) && is_typed(own)
            })
        };
        let mut words = Vec::new();
        for each in &said {
            let (id, given) = each;
            if by_enter(each) {
                if !is_needed(id) {
                    continue;
                }
                if !self.item(id).is_some_and(|item| review_doc::stands_as(item, &given.word)) {
                    return None;
                }
            }
            words.push((id.clone(), given.word.clone()));
        }
        Some(words)
    }

    /// The sheet of `fetch_sheet`. Err is the exit code, after the failure was printed.
    fn ask_for_sheet(&mut self, with: &ReviewWith) -> Result<ReviewDoc, i32> {
        self.fetch_sheet(with).map_err(|failure| failure.report(self.err))
    }

    /// Asks `review` for the sheet that `with` names, each part of it only when given, and with `--all` as given; for
    /// the job's own sheet with nothing (design part 8.2; PU-15). Err, which is not printed yet, is the engine's
    /// refusal (exit 1), or a closed connection or a document this lazymkvctl does not read (exit 4).
    fn fetch_sheet(&self, with: &ReviewWith) -> Result<ReviewDoc, Failure> {
        let mut payload = json!({"job": self.job, "all": self.all});
        if let Some(identity) = with.identity {
            payload["identity"] = json!(identity);
        }
        if let Some(season) = with.season {
            payload["season"] = json!(season);
        }
        if let Some(first) = with.first {
            payload["first"] = json!(first);
        }
        let document = ask(self.connector, "review", payload)?;
        readable(document).ok_or_else(|| Failure::Gone(UNREADABLE_DOCUMENT.to_string()))
    }

    /// Why a guided step ends whose request got `failure`: the new sheet is asked when the job changed; anything else
    /// is printed.
    fn stopped_by(&mut self, failure: Failure) -> Stop {
        match is_out_of_date(&failure) {
            true => Stop::JobChanged,
            false => Stop::Failed(failure.report(self.err)),
        }
    }

    /// One line of the owner's input, without its line end; `Stop::Ended` when the input ended or cannot be read.
    fn read_line(&mut self) -> Result<String, Stop> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => Err(Stop::Ended),
            Ok(_) => Ok(line.trim().to_string()),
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
    /// still needs. Ok is the exit code; Err is the engine's refusal or its silence, which is not printed yet.
    fn send(&mut self, answers: &Answers, unanswered: &[String]) -> Result<i32, Failure> {
        let accepted = match self.flow.doc().held {
            HeldAs::Filed => REFILED,
            HeldAs::AfterCopy => EXTRACTED,
            HeldAs::Gate => ACCEPTED,
        };
        let no_folder = self
            .missing_folder()
            .map(|folder| format!("Accepted. The job will be held again until a {folder} folder is set."));
        let held_again: Vec<String> =
            unanswered.iter().map(|what| self.accepted_without(what)).chain(no_folder).collect();
        ask(self.connector, "review_action", self.flow.payload(answers))?;
        if held_again.is_empty() {
            let _ = writeln!(self.out, "{accepted}");
        }
        for said in held_again {
            let _ = writeln!(self.out, "{said}");
        }
        Ok(0)
    }
}

/// Whether the answer `given` is what `item` stands as and so changes nothing: one from Enter when it is the standing
/// word, a typed one as `review_doc::stands_as` says it.
fn stands(item: &Item, given: &Given) -> bool {
    match given.by {
        By::Proposal => given.word == item.stands,
        By::User => review_doc::stands_as(item, &given.word),
    }
}

/// Whether `given` was typed for a track, which it then holds also where that stands so already (RP-E82).
fn holds(item: &Item, given: &Given) -> bool {
    given.by == By::User && is_track(item)
}

fn is_track(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Audio | ItemKind::Subtitle)
}

/// Whether `item` is a title item with a proposal this lazymkvctl knows (T44-R6): `feature` or `cut`. Any other
/// `proposed` word, from a newer engine, is shown and asked as no proposal.
fn is_proposal(item: &Item) -> bool {
    item.kind == ItemKind::Title && matches!(item.proposed.as_deref(), Some("feature" | "cut"))
}
