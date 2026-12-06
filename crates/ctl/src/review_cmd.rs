//! `lazymkvctl review` (phase 3 design, parts 6.3, 7 and 11; rulings T32-R1, T32-R3, T32-R6, T32-E15, T33-R13): the
//! owner's command for settling a held job, and for changing a filed one. It opens one connection, asks the engine for
//! the job's review document, prints the sheet (`review_doc::render`), asks one short question per open item (one
//! letter, or Enter), and sends one `review_action` with the answers: `approve` for a held job, `refinalise` for a
//! filed one. Standard error never holds a subtitle line: the owner's dialogue text goes to standard output
//! only, as part of the sheet.

use std::io::{BufRead, BufReader, Read, Write};

use lazymkv_core::ipc::{read_reply, Envelope, Reply, PROTOCOL_VERSION};
use lazymkv_core::naming::cut_name;
use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::review_doc::{
    self, Answers, DocTitle, HeldAs, IdentityCandidate, Item, ItemKind, PointKind, ReviewDoc, IDENTITY_ID,
};
use lazymkv_core::settings::SettingsProblem;
use lazymkv_dev::Args;
use lazymkv_platform::IpcStream;
use serde_json::{json, Value};

use crate::engine_cmds::{open, print_json, print_refusal, CLOSED, ENGINE_COMMANDS};
use crate::{argument_error, Env};

/// The line that ends a review nothing came of: the owner said "not yet", or the input ended.
const NOTHING_CHANGED: &str = "Nothing was changed.";
/// The line after the engine's `ok` to the answers (ruling T32-R6): it says how to watch the job, and does not wait for
/// the remux.
const ACCEPTED: &str = "Accepted. The job is queued to file; watch it with: lazymkvctl watch";
/// The line after the engine's `ok` to a discard: it names the job as the command was given it, and says the rip may be
/// deleted later when the staging share is down.
fn discarded(job: &str) -> String {
    format!("Discarded. Job {job}'s rip will be deleted (now, or when the staging share answers).")
}
/// The line after the engine's `ok` to the answers of a filed job (ruling T33-R13): the job is queued to file again.
const REFILED: &str = "Accepted. The job is queued to file again; watch it with: lazymkvctl watch";
/// The question after the last item's of a filed job; Enter is "not yet", and there is no discard (ruling T33-R13).
const FILE_IT_AGAIN: &str = "File it again with these changes?  y yes   n not yet     [Enter = n]";
/// What is said of a filed job when no answer changes an item: nothing is asked and nothing is sent (ruling T33-R13).
const NO_CHANGE_FILED: &str = "Your answers change nothing, so the job stays as it is filed.";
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
/// What is left unanswered when the titles stand as they are and two wanted titles share a final path (ruling
/// T34-E30).
const TITLES_UNANSWERED: &str = "which title is the film";
/// What is left unanswered when the open identity is left as it is and a wanted title has no final path (ruling
/// T34-E30).
const IDENTITY_UNANSWERED: &str = "which film this is";
/// Sentence 6: asked after `c` at a title's question, until the typed name is one a cut can have (T34-R8).
const CUT_NAME: &str = "Name of this cut, 1 to 32 characters:";
/// Sentence 10: the only question of a TV job, which cannot be filed yet (T34-R10). Enter is `n`.
const DISCARD_THE_JOB: &str = "Discard the job?  x discard the job   n keep it as it is     [Enter = n]";
/// The message of exit 4 when the engine's review document is not one this lazymkvctl reads: one of another format
/// than `review_doc::DOC_FORMAT` (T34-R16), or one that does not read as a document.
const UNREADABLE_DOCUMENT: &str = "lazymkvctl: the engine's review document is not one this version of lazymkvctl reads";
/// The message of exit 4 for a line of the engine that is not a message; serde's text is left out, since it can quote
/// the line, which can hold the owner's subtitle lines.
const UNREADABLE_REPLY: &str = "the engine's reply could not be read";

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

/// `lazymkvctl review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]` (`argv[0]` is `review`): one connection,
/// where request 1 is `review`, then `review_action` (or `discard_preview` and `discard`). Exits 0 when the engine
/// accepted, a filed job's `refinalise` included (`REFILED`), when the owner said "not yet" or the input ended, when
/// only the sheet was printed, and when the answers to a filed job change nothing, so nothing is sent
/// (`NO_CHANGE_FILED`); 1 when the engine refused; 2 for an argument error; 4 when no engine answered or it closed the
/// connection.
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
    let mut peer = match Peer::connect(connector) {
        Ok(peer) => peer,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 4;
        }
    };
    let document = match peer.ask("review", json!({"job": options.job, "all": options.all})) {
        Ok(document) => document,
        Err(failure) => return failure.report(err),
    };
    if options.json {
        print_json(out, &document);
        return 0;
    }
    let doc = match serde_json::from_value::<ReviewDoc>(document) {
        Ok(doc) if doc.format == review_doc::DOC_FORMAT => doc,
        _ => {
            let _ = writeln!(err, "{UNREADABLE_DOCUMENT}");
            return 4;
        }
    };
    let session = Session { peer, doc, job: options.job.clone(), input: BufReader::new(stdin), out, err };
    if options.yes || !options.answers.is_empty() {
        session.on_the_command_line(&options)
    } else if interactive {
        session.guided()
    } else {
        session.sheet_only()
    }
}

/// The connection to the engine, and the id of the next request.
struct Peer {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    next_id: u64,
}

/// Why a request got no `ok`.
enum Failure {
    /// The connection closed, or a line could not be read: exit 4, with this text on standard error.
    Gone(String),
    /// The engine answered `error`: exit 1.
    Refused { message: String, problems: Vec<SettingsProblem> },
}

impl Failure {
    /// Prints the failure on `err` as `engine_cmds` does and returns its exit code.
    fn report(self, err: &mut dyn Write) -> i32 {
        match self {
            Failure::Gone(message) => {
                let _ = writeln!(err, "{message}");
                4
            }
            Failure::Refused { message, problems } => {
                print_refusal(err, &message, &problems);
                1
            }
        }
    }
}

impl Peer {
    /// Connects; Err is the message of exit 4 when there is no engine to reach.
    fn connect(connector: Option<&dyn lazymkv_platform::IpcConnector>) -> Result<Peer, &'static str> {
        let IpcStream { reader, writer } = open(connector)?;
        Ok(Peer { reader, writer, next_id: 1 })
    }

    /// Sends one request and returns the `result` of the engine's `ok` to it. Every other line is skipped: a push, and
    /// the reply to any other id.
    fn ask(&mut self, kind: &str, payload: Value) -> Result<Value, Failure> {
        let id = self.next_id;
        self.next_id += 1;
        let envelope = Envelope { v: PROTOCOL_VERSION, kind: kind.to_string(), id: Some(id), payload };
        let line = serde_json::to_string(&envelope).expect("an envelope of JSON values serialises");
        let sent = self
            .writer
            .write_all(line.as_bytes())
            .and_then(|()| self.writer.write_all(b"\n"))
            .and_then(|()| self.writer.flush());
        if sent.is_err() {
            return Err(Failure::Gone(CLOSED.to_string()));
        }
        loop {
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => return Err(Failure::Gone(CLOSED.to_string())),
                Ok(_) => {}
                Err(error) => return Err(Failure::Gone(format!("lazymkvctl: {error}"))),
            }
            match read_reply(line.trim_end()) {
                Err(message) => return Err(Failure::Gone(format!("lazymkvctl: {}", unreadable(&message)))),
                Ok(Reply::Ok { id: Some(answered), result }) if answered == id => return Ok(result),
                Ok(Reply::Error { id: Some(answered), message, problems }) if answered == id => {
                    return Err(Failure::Refused { message, problems });
                }
                Ok(_) => {}
            }
        }
    }
}

/// `read_reply`'s refusal, as it may be printed: its protocol-version sentence stands, and any other is replaced, since
/// serde's text can quote the line.
fn unreadable(message: &str) -> &str {
    if message.starts_with("the engine speaks protocol version") {
        message
    } else {
        UNREADABLE_REPLY
    }
}

/// The most rows of a search that are printed, and that a number can pick (T34-R13).
const SEARCH_ROWS: usize = 10;
/// A TV row was picked (sentence 9).
const TV_ROW: &str = "That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.";
/// How the engine's refusal of a search that TMDb did not answer starts (sentence 8 gives it back with a full stop).
const TMDB_SILENT: &str = "TMDb did not answer (";

/// What the owner typed at the identity question.
enum Identified {
    /// The answer word for the ID `identity` (`movie <id>`), and how the list of answers names the film.
    Word(String, String),
    /// Enter, or a line of spaces: the identity stays as it is.
    Enter,
    /// The input ended.
    Ended,
    /// A search was refused by the engine, or the connection failed: the exit code, after the failure was printed.
    Failed(i32),
}

/// What the owner typed at an item's question.
enum Asked {
    /// A letter of the item's: the answer word it stands for; for a title's `c`, `cut <name>`.
    Word(String),
    /// Enter: the item keeps what it stands as.
    Enter,
    /// The input ended.
    Ended,
}

/// What the owner typed at the last question.
enum Verdict {
    File,
    NotYet,
    Discard,
    Ended,
}

/// One review: the connection, the document, and the owner's streams.
struct Session<'a> {
    peer: Peer,
    doc: ReviewDoc,
    job: String,
    input: BufReader<&'a mut dyn Read>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

impl Session<'_> {
    /// Whether the job is filed: its answers go to `refinalise`, and it is never discarded from here.
    fn filed(&self) -> bool {
        self.doc.held == HeldAs::Filed
    }

    /// The sheet, then a blank line. Standard output only: the sheet holds the owner's subtitle lines.
    fn print_sheet(&mut self) {
        let _ = writeln!(self.out, "{}", review_doc::render(&self.doc));
    }

    /// No terminal and no answers: the sheet, and how to answer it.
    fn sheet_only(mut self) -> i32 {
        self.print_sheet();
        // A sheet of a TV job ends with what can be done (sentence 4), and it cannot be answered.
        if self.doc.only_discard.is_some() {
            return 0;
        }
        if self.filed() {
            // A sheet that ends with why the job cannot be filed again says nothing more.
            if self.doc.cannot_refile.is_none() {
                let _ = writeln!(
                    self.out,
                    "To change it, run lazymkvctl review {} at a terminal, or give --answer ID=WORD and --yes. \
                     An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, and \"identity\" for the \
                     film.",
                    self.job
                );
            }
            return 0;
        }
        let _ = writeln!(
            self.out,
            "To answer it, run lazymkvctl review {} at a terminal, or give --answer ID=WORD and --yes. \
             An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \"identity\" for the film, and \
             \"collision\" for a file already in the library.",
            self.job
        );
        0
    }

    /// `--answer` words, or `--yes`: no questions. Without `--yes` the answers are shown, with the one line that sends
    /// them, and nothing is sent.
    fn on_the_command_line(mut self, options: &Options) -> i32 {
        let words: Vec<(String, String)> =
            options.answers.iter().map(|(id, word)| (self.full_id(id), word.clone())).collect();
        if let Err(message) = self.refuse_given(&words) {
            return argument_error(self.err, "review", &message);
        }
        let answers = match review_doc::answers_of(&self.doc, &words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        if !options.yes {
            match one_line(&self.job, &words) {
                Some(line) => {
                    let _ = writeln!(self.out, "Nothing was sent. To send these answers, add --yes:");
                    let _ = writeln!(self.out, "{line}");
                }
                None => {
                    let _ = writeln!(self.out, "Nothing was sent. To send these answers, add --yes.");
                    let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
                }
            }
            return 0;
        }
        if self.filed() && answers.overrides.is_empty() && answers.labels.is_empty() {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return 0;
        }
        let unanswered: Vec<String> =
            self.unanswered_collisions(&words).iter().map(|path| format!("the file at {path}")).collect();
        self.send(&answers, &unanswered)
    }

    /// The `--answer` words refused before anything is sent: a second answer for one item (its full and its short id
    /// count as one), in core's words for an item named twice; and, on a job with several titles, an id without its
    /// title key, with core's refusal and how to give the key.
    fn refuse_given(&self, words: &[(String, String)]) -> Result<(), String> {
        let ids: Vec<&String> = self.doc.titles.iter().flat_map(|title| &title.items).map(|item| &item.id).collect();
        let mut seen: Vec<&str> = Vec::new();
        for (id, word) in words {
            if seen.contains(&id.as_str()) {
                return Err(review_doc::named_twice(id));
            }
            seen.push(id);
            // The film belongs to no title: core refuses a word that is no answer, and a title key would not help.
            if id == IDENTITY_ID {
                continue;
            }
            let keyed = self.doc.titles.iter().any(|title| id.starts_with(&format!("{} ", title.key)));
            if self.doc.titles.len() > 1 && !keyed && !ids.contains(&id) {
                let refusal = match review_doc::answers_of(&self.doc, &[(id.clone(), word.clone())]) {
                    Err(refusal) => refusal,
                    Ok(_) => continue,
                };
                let example = ids.iter().find(|each| each.ends_with(&format!(" {id}"))).or(ids.first());
                if let Some(example) = example {
                    return Err(format!("{refusal} (this job has several titles: give the title key, as in {example})"));
                }
                return Err(refusal);
            }
        }
        Ok(())
    }

    /// Ruling T34-E30, read from the document and `words` only: `IDENTITY_UNANSWERED` when the identity point is open
    /// (answerable, with a reason), `words` give no identity and a wanted title has no final path; then
    /// `TITLES_UNANSWERED` when `words` give no title answer and two or more wanted titles share a final path. The
    /// engine holds such a job again.
    fn unanswered_points(&self, words: &[(String, String)]) -> Vec<String> {
        let wanted: Vec<&DocTitle> = self.doc.titles.iter().filter(|title| title.role != "not_wanted").collect();
        let mut unanswered = Vec::new();
        let identity_open = self.doc.points.iter().any(|point| {
            point.kind == PointKind::Identity
                && point.answerable
                && !point.reasons.is_empty()
                && point.items.iter().any(|id| id == IDENTITY_ID)
        });
        let identity_given = words.iter().any(|(id, _)| id == IDENTITY_ID);
        if identity_open && !identity_given && wanted.iter().any(|title| title.final_path.is_none()) {
            unanswered.push(IDENTITY_UNANSWERED.to_string());
        }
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

    /// The path of each collision item the sheet asks about that `words` leave unanswered: approving without an
    /// answer for it holds the job again (ruling T32-E26).
    fn unanswered_collisions(&self, words: &[(String, String)]) -> Vec<String> {
        let answered = |item: &Item| words.iter().any(|(id, _)| *id == item.id);
        let dropped = self.not_wanted_keys(words);
        self.questions()
            .into_iter()
            .filter(|(key, item)| item.kind == ItemKind::Collision && !answered(item) && !dropped.contains(key))
            .map(|(_, item)| item.path.clone().unwrap_or(item.describe))
            .collect()
    }

    /// The answers that change an item, before `FILE_IT_NOW` (ruling T32-E27; design part 6.3): `Your answers:` and
    /// one line per answer (`review_doc::answer_line`), under each title's line when the job has several titles; or
    /// `NO_CHANGE` when none changes an item. A film picked at the identity question comes first, as `the film:
    /// <film>`.
    fn print_answers(&mut self, words: &[(String, String)], identity: Option<&str>) {
        let questions = self.questions();
        let changed: Vec<(&String, &Item, &str)> = questions
            .iter()
            .filter_map(|(key, item)| {
                words.iter().find(|(id, _)| *id == item.id).map(|(_, word)| (key, item, word.as_str()))
            })
            .collect();
        if changed.is_empty() && identity.is_none() {
            let _ = writeln!(self.out, "{NO_CHANGE}");
            return;
        }
        let _ = writeln!(self.out, "Your answers:");
        if let Some(film) = identity {
            let _ = writeln!(self.out, "  the film: {film}");
        }
        let mut named: Option<&str> = None;
        for (key, item, word) in changed {
            // A title's own line names it, so it needs no heading.
            if item.kind != ItemKind::Title && self.doc.titles.len() > 1 && named != Some(key.as_str()) {
                let _ = writeln!(self.out, "{}", self.title_line(key));
                named = Some(key);
            }
            let _ = writeln!(self.out, "  {}", answer_text(item, word));
        }
    }

    /// `id` as the document names an item: whole, or without its title key when the job has one title.
    fn full_id(&self, id: &str) -> String {
        let named = |each: &str| self.doc.titles.iter().flat_map(|title| &title.items).any(|item| item.id == each);
        match self.doc.titles.as_slice() {
            [only] if !named(id) && named(&format!("{} {id}", only.key)) => format!("{} {id}", only.key),
            _ => id.to_string(),
        }
    }

    /// The sheet, a question per open item in the sheet's order, then `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job,
    /// which is asked only when an answer changes an item, and offers no discard; ruling T33-R13). A filed job that
    /// cannot be filed again is shown and not asked.
    fn guided(mut self) -> i32 {
        self.print_sheet();
        if self.filed() && self.doc.cannot_refile.is_some() {
            return 0;
        }
        if self.doc.only_discard.is_some() {
            return self.only_discard();
        }
        let mut words: Vec<(String, String)> = Vec::new();
        let mut identity: Option<String> = None;
        // The identity is asked before the titles and the tracks (T34-R17).
        if self.asks_identity() {
            match self.ask_identity() {
                Identified::Word(word, film) => {
                    words.push((IDENTITY_ID.to_string(), word));
                    identity = Some(film);
                }
                Identified::Enter => {}
                Identified::Ended => return self.nothing_changed(),
                Identified::Failed(code) => return code,
            }
        }
        let mut named: Option<String> = None;
        // The titles the owner has said are not wanted: their tracks are not asked (T34-R17).
        let mut not_wanted: Vec<String> = Vec::new();
        for (key, item) in self.questions() {
            let is_title = item.kind == ItemKind::Title;
            if !is_title && not_wanted.contains(&key) {
                continue;
            }
            // The sheet names no title, so a job with several says which one the questions that follow are about. A
            // title's own question names it.
            if !is_title && self.doc.titles.len() > 1 && named.as_deref() != Some(key.as_str()) {
                let _ = writeln!(self.out, "{}", self.title_line(&key));
                named = Some(key.clone());
            }
            let word = match self.ask_item(&item) {
                Asked::Word(word) => word,
                Asked::Enter => item.stands.clone(),
                Asked::Ended => return self.nothing_changed(),
            };
            if word != item.stands {
                words.push((item.id.clone(), word.clone()));
            }
            if is_title && word == "not_wanted" {
                not_wanted.push(key);
            }
        }
        if self.filed() && words.is_empty() {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return 0;
        }
        self.print_answers(&words, identity.as_deref());
        let mut unanswered = self.unanswered_points(&words);
        unanswered.extend(self.unanswered_collisions(&words).iter().map(|path| format!("the file at {path}")));
        for what in &unanswered {
            let _ = writeln!(self.out, "Not answered: {what}. Filing now would hold the job again.");
        }
        match self.ask_file_it() {
            Verdict::File => {}
            Verdict::NotYet | Verdict::Ended => return self.nothing_changed(),
            Verdict::Discard => return self.discard(),
        }
        let answers = match review_doc::answers_of(&self.doc, &words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        match one_line(&self.job, &self.in_document_order(words)) {
            Some(line) => {
                let _ = writeln!(self.out, "To give these answers again without the questions:");
                let _ = writeln!(self.out, "{line}");
            }
            None => {
                let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
            }
        }
        self.send(&answers, &unanswered)
    }

    /// A TV job cannot be filed yet, so its only question is whether to discard it (sentence 10, T34-R10). A filed job
    /// is never discarded from here, so it is only shown.
    fn only_discard(&mut self) -> i32 {
        if self.filed() {
            return 0;
        }
        loop {
            let _ = writeln!(self.out, "{DISCARD_THE_JOB}");
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return self.nothing_changed() };
            match typed.to_lowercase().as_str() {
                "x" => return self.discard(),
                "n" | "no" | "" => return self.nothing_changed(),
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// `words` in the order of the document's items, so the line that gives them again reads as the sheet does; an id
    /// that is no item's (the identity's) comes first.
    fn in_document_order(&self, mut words: Vec<(String, String)>) -> Vec<(String, String)> {
        let ids: Vec<&String> = self.doc.titles.iter().flat_map(|title| &title.items).map(|item| &item.id).collect();
        words.sort_by_key(|(id, _)| ids.iter().position(|each| *each == id).map_or(0, |at| at + 1));
        words
    }

    /// The keys of the titles that `words` answer `not_wanted`.
    fn not_wanted_keys(&self, words: &[(String, String)]) -> Vec<String> {
        let given_up = |item: &Item| {
            item.kind == ItemKind::Title && words.iter().any(|(id, word)| *id == item.id && word == "not_wanted")
        };
        self.doc.titles.iter().filter(|title| title.items.iter().any(given_up)).map(|title| title.key.clone()).collect()
    }

    /// The items to ask about, each with its title's key, in the sheet's order: those of the points this sheet
    /// answers. A point it does not answer, or that has no item (the rip point; a collision point whose path holds
    /// nothing now), is shown and not asked. The identity has no item: `ask_identity` asks it before these.
    fn questions(&self) -> Vec<(String, Item)> {
        let items = self.doc.titles.iter().flat_map(|title| title.items.iter().map(move |item| (&title.key, item)));
        let asked = self.doc.points.iter().filter(|point| point.answerable).flat_map(|point| &point.items);
        asked
            .filter_map(|id| items.clone().find(|(_, item)| &item.id == id))
            .map(|(key, item)| (key.clone(), item.clone()))
            .collect()
    }

    /// The line that names title `key` before its questions: the key the sheet's points are made from, and the file
    /// name of the `Files as:` line the sheet shows for it.
    fn title_line(&self, key: &str) -> String {
        let file = self
            .doc
            .titles
            .iter()
            .find(|title| title.key == key)
            .and_then(|title| title.final_path.as_deref())
            .and_then(|path| path.rsplit(['/', '\\']).next());
        match file {
            Some(file) => format!("Title {key} (files as {file}):"),
            None => format!("Title {key}:"),
        }
    }

    /// Whether the sheet asks which film this is: it has an identity point that takes answers (a held job's open
    /// point, or any filed job's or `--all`'s). A TV job's has none that does.
    fn asks_identity(&self) -> bool {
        self.doc.points.iter().any(|point| {
            point.kind == PointKind::Identity && point.answerable && point.items.iter().any(|id| id == IDENTITY_ID)
        })
    }

    /// The identity question (sentence 7), asked until the owner types Enter, a film, or the input ends. A number picks
    /// from the list last shown: the sheet's, then the latest search's first ten rows; a TV row is refused (sentence 9)
    /// and a number off the list is no choice. `movie <id>` is taken as typed, and the engine asks TMDb about it when
    /// it takes the answer. Any other text is searched, and the question is asked again.
    fn ask_identity(&mut self) -> Identified {
        let mut listed: Vec<IdentityCandidate> = self.doc.identity.candidates.clone();
        loop {
            let _ = writeln!(self.out, "{}", review_doc::identity_question());
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Identified::Ended };
            if typed.is_empty() {
                return Identified::Enter;
            }
            if let Some(id) = movie_id(&typed) {
                return Identified::Word(format!("movie {id}"), format!("TMDb {id}"));
            }
            if typed.bytes().all(|byte| byte.is_ascii_digit()) {
                let picked = typed.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|at| listed.get(at));
                match picked {
                    Some(found) if found.kind == TmdbKind::Movie => {
                        let film = format!("{}, TMDb {}", titled(found), found.id);
                        return Identified::Word(format!("movie {}", found.id), film);
                    }
                    Some(_) => {
                        let _ = writeln!(self.out, "{TV_ROW}");
                    }
                    None => {
                        let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                        let _ = writeln!(self.out, "{NUMBER_NAME}");
                    }
                }
                continue;
            }
            match self.search(&typed) {
                Ok(Some(rows)) => listed = rows,
                Ok(None) => {}
                Err(code) => return Identified::Failed(code),
            }
        }
    }

    /// Searches TMDb for `text` through the engine and prints the first ten rows (sentence 3's form, `identity_row`).
    /// Ok(None) when there is no row to pick from: TMDb found nothing, or did not answer (sentence 8), which are said
    /// here. Err is the exit code of any other failure, which is reported on standard error.
    fn search(&mut self, text: &str) -> Result<Option<Vec<IdentityCandidate>>, i32> {
        let reply = self.peer.ask("identity_search", json!({"job": self.job, "query": text}));
        let result = match reply {
            Ok(result) => result,
            Err(Failure::Refused { message, .. }) if message.starts_with(TMDB_SILENT) => {
                let _ = writeln!(self.out, "{message}.");
                return Ok(None);
            }
            Err(failure) => return Err(failure.report(self.err)),
        };
        let rows = result.get("results").cloned();
        let rows = rows.and_then(|rows| serde_json::from_value::<Vec<IdentityCandidate>>(rows).ok());
        let Some(mut rows) = rows else {
            return Err(Failure::Gone(format!("lazymkvctl: {UNREADABLE_REPLY}")).report(self.err));
        };
        rows.truncate(SEARCH_ROWS);
        if rows.is_empty() {
            let _ = writeln!(self.out, "TMDb found nothing for \"{text}\".");
            return Ok(None);
        }
        for (at, row) in rows.iter().enumerate() {
            let _ = writeln!(self.out, "{}", review_doc::identity_row(at + 1, row));
        }
        Ok(Some(rows))
    }

    /// One line of the owner's input, without its line end; None when the input ended or cannot be read.
    fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim().to_string()),
        }
    }

    /// Asks `item`'s question until the owner types a letter it offers, or Enter.
    fn ask_item(&mut self, item: &Item) -> Asked {
        loop {
            let _ = writeln!(self.out, "{}", review_doc::question(item));
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Asked::Ended };
            if typed.is_empty() {
                return Asked::Enter;
            }
            // A title's `c` is no word of its own: the cut's name follows it (sentence 6).
            let offers_cut = item.answers.iter().any(|answer| answer == "cut");
            if item.kind == ItemKind::Title && typed.eq_ignore_ascii_case("c") && offers_cut {
                return match self.ask_cut_name() {
                    Some(name) => Asked::Word(format!("cut {name}")),
                    None => Asked::Ended,
                };
            }
            match review_doc::letter_word(item, &typed.to_lowercase()) {
                Some("replace") => match self.confirm_replace(item) {
                    Some(true) => return Asked::Word("replace".to_string()),
                    Some(false) => {}
                    None => return Asked::Ended,
                },
                Some(word) => return Asked::Word(word.to_string()),
                None => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// The name of a cut, asked (sentence 6) until the owner types one that `naming::cut_name` takes: 1 to 32
    /// characters. The name is returned as `cut_name` gives it. None when the input ended.
    fn ask_cut_name(&mut self) -> Option<String> {
        loop {
            let _ = writeln!(self.out, "{CUT_NAME}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if let Ok(name) = cut_name(&typed) {
                return Some(name);
            }
        }
    }

    /// Whether the owner typed the word `replace` for `item`; None when the input ended.
    fn confirm_replace(&mut self, item: &Item) -> Option<bool> {
        let path = item.path.as_deref().unwrap_or(&item.describe);
        let _ = writeln!(
            self.out,
            "Replace moves the file now at {path} into this job's replaced folder (kept until its retention ends) \
             and files this film there. Type replace to go on, or anything else to choose again:"
        );
        let _ = self.out.flush();
        let typed = self.read_line()?;
        if typed != "replace" {
            let _ = writeln!(self.out, "Not replaced.");
        }
        Some(typed == "replace")
    }

    /// Asks `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job, where `x` is not a choice) until the owner types one of its
    /// letters, or Enter, which is "not yet" (ruling T32-E29).
    fn ask_file_it(&mut self) -> Verdict {
        let filed = self.filed();
        loop {
            let _ = writeln!(self.out, "{}", if filed { FILE_IT_AGAIN } else { FILE_IT_NOW });
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Verdict::Ended };
            match typed.to_lowercase().as_str() {
                "y" | "yes" => return Verdict::File,
                "n" | "no" | "" => return Verdict::NotYet,
                "x" if !filed => return Verdict::Discard,
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    fn nothing_changed(&mut self) -> i32 {
        let _ = writeln!(self.out, "{NOTHING_CHANGED}");
        0
    }

    /// Sends the owner's answers as `review_action`'s `approve` (`refinalise` for a filed job), and says how to watch
    /// the job when the engine accepts (ruling T32-R6); it does not wait for the remux. The accepted line is `ACCEPTED`
    /// for a held job and `REFILED` for a filed job. With something left `unanswered` the engine holds the job again,
    /// so each gets `Accepted. The job will be held again until <what> is answered.` in place of the accepted line:
    /// `the file at <path>` for a collision (ruling T32-E26), `TITLES_UNANSWERED` or `IDENTITY_UNANSWERED` (ruling
    /// T34-E30).
    fn send(&mut self, answers: &Answers, unanswered: &[String]) -> i32 {
        let (action, accepted) = if self.filed() { ("refinalise", REFILED) } else { ("approve", ACCEPTED) };
        match self.peer.ask("review_action", approval(&self.job, answers, action)) {
            Ok(_) if unanswered.is_empty() => {
                let _ = writeln!(self.out, "{accepted}");
                0
            }
            Ok(_) => {
                for what in unanswered {
                    let said = format!("Accepted. The job will be held again until {what} is answered.");
                    let _ = writeln!(self.out, "{said}");
                }
                0
            }
            Err(failure) => failure.report(self.err),
        }
    }

    /// `x`: asks the engine what a discard deletes, asks the owner to type `discard`, and only then sends it.
    fn discard(&mut self) -> i32 {
        discard_job(&mut self.peer, &self.job, Some(&mut self.input), &mut *self.out, &mut *self.err)
    }
}

/// `lazymkvctl discard JOB [--yes]` (`argv[0]` is `discard`): frees a job's data. At a terminal it asks the engine
/// what a discard deletes, asks the owner to type `discard`, and only then sends it; with `--yes` it sends only
/// `discard`. Without a terminal and without `--yes` nothing is sent. Exits 0 when the engine accepted or the owner
/// did not type the word; 1 when the engine refused; 2 for an argument error; 4 when no engine answered.
pub(crate) fn discard(argv: &[String], env: Env) -> i32 {
    let Env { connector, stdin, out, err, interactive, .. } = env;
    let mut args = Args::new(&argv[1..], &["--yes"]);
    let yes = args.switch("--yes");
    let parsed = args.positionals().and_then(|mut left| match left.len() {
        0 => Err("the following arguments are required: JOB".to_string()),
        1 => Ok(left.remove(0)),
        _ => Err(format!("unrecognized arguments: {}", left[1..].join(" "))),
    });
    let job = match parsed {
        Ok(job) if yes || interactive => job,
        Ok(_) => {
            let message = "discard asks you to type the word discard, which needs a terminal; to discard without \
                           asking, add --yes";
            return argument_error(err, "discard", message);
        }
        Err(message) => {
            let synopsis = ENGINE_COMMANDS.iter().find(|(command, _)| *command == "discard").map_or("discard", |(_, text)| text);
            let _ = writeln!(err, "usage: lazymkvctl {synopsis}");
            return argument_error(err, "discard", &message);
        }
    };
    let mut peer = match Peer::connect(connector) {
        Ok(peer) => peer,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 4;
        }
    };
    let mut input = BufReader::new(stdin);
    discard_job(&mut peer, &job, if yes { None } else { Some(&mut input) }, out, err)
}

/// The discard of `job` on `peer`: with `input`, the preview and the question first, and nothing is sent unless the
/// owner types the word; without it (`--yes`), `discard` alone.
fn discard_job(peer: &mut Peer, job: &str, input: Option<&mut dyn BufRead>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Some(input) = input {
        let preview = match peer.ask("discard_preview", json!({"job": job})) {
            Ok(preview) => preview,
            Err(failure) => return failure.report(err),
        };
        if !confirm_discard(job, &preview, input, &mut *out) {
            let _ = writeln!(out, "{NOTHING_CHANGED}");
            return 0;
        }
    }
    match peer.ask("discard", json!({"job": job})) {
        Ok(_) => {
            let _ = writeln!(out, "{}", discarded(job));
            0
        }
        Err(failure) => failure.report(err),
    }
}

/// One answer as the list before `File it now?` shows it: `answer_line`'s, but a cut reads as the sheet reads it,
/// `the cut "<name>"`, and not as the raw word `cut <name>`.
fn answer_text(item: &Item, word: &str) -> String {
    match (item.kind, word.strip_prefix("cut ")) {
        (ItemKind::Title, Some(name)) => {
            format!("title {}: the cut \"{name}\"", item.id.strip_suffix(" title").unwrap_or(&item.id))
        }
        _ => review_doc::answer_line(item, word),
    }
}

/// `movie <id>` as typed: the word `movie` in any case and a whole TMDb ID above 0, with white space between. Any other
/// text, `movie night` too, is a name to search for.
fn movie_id(typed: &str) -> Option<i64> {
    match typed.split_whitespace().collect::<Vec<&str>>().as_slice() {
        [word, id] if word.eq_ignore_ascii_case("movie") && id.bytes().all(|byte| byte.is_ascii_digit()) => {
            id.parse::<i64>().ok().filter(|id| *id > 0)
        }
        _ => None,
    }
}

/// A listed film's title with its year in brackets when it has one.
fn titled(found: &IdentityCandidate) -> String {
    match found.year {
        Some(year) => format!("{} ({year})", found.title),
        None => found.title.clone(),
    }
}

/// The command line that gives `words` in one go: `lazymkvctl review JOB --answer "ID=WORD" ... --yes`. None when an
/// answer holds a character that is not plain, which a shell may change inside double quotes (ruling T34-E28).
fn one_line(job: &str, words: &[(String, String)]) -> Option<String> {
    let plain = |text: &str| text.chars().all(|c| c.is_alphanumeric() || " .,-_()+=".contains(c));
    if !words.iter().all(|(id, word)| plain(id) && plain(word)) {
        return None;
    }
    let answers: String = words.iter().map(|(id, word)| format!("--answer \"{id}={word}\" ")).collect();
    Some(format!("lazymkvctl review {job} {answers}--yes"))
}

/// The payload of the `review_action` of `action` (`approve`, or `refinalise` for a filed job) with `answers`: with no
/// answers and no labels it carries neither key.
fn approval(job: &str, answers: &Answers, action: &str) -> Value {
    let mut payload = json!({"job": job, "action": action});
    if !answers.overrides.is_empty() {
        payload["overrides"] = serde_json::to_value(&answers.overrides).expect("overrides serialise");
    }
    if !answers.labels.is_empty() {
        payload["labels"] = serde_json::to_value(&answers.labels).expect("labels serialise");
    }
    payload
}

/// A size in decimal gigabytes with one decimal, as `41.3 GB`.
fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The question before a discard, asked on `out` and answered on `input` (ruling T32-E15; shared with `lazymkvctl
/// discard`). `preview` is the engine's reply to `discard_preview`: `{"bytes", "files"}` for the job's staging folder,
/// with `{"kept_files", "kept_bytes"}` when it keeps a `replaced` folder (ruling T33-R10), which the question says,
/// or `{"unknown": <reason>}` when its size is not known. The question names `job` (ruling T32-E28). True only when
/// the next line read is the word `discard`, white space around it ignored; any other line, or the end of the input,
/// is false.
pub(crate) fn confirm_discard(job: &str, preview: &Value, input: &mut dyn BufRead, out: &mut dyn Write) -> bool {
    let counted = (preview.get("bytes").and_then(Value::as_u64), preview.get("files").and_then(Value::as_u64));
    let size = match counted {
        (Some(bytes), Some(1)) => format!("1 file, {}", gigabytes(bytes)),
        (Some(bytes), Some(files)) => format!("{files} files, {}", gigabytes(bytes)),
        _ => {
            let reason = match preview.get("unknown") {
                Some(Value::String(reason)) => reason.clone(),
                Some(other) => other.to_string(),
                None => "the engine gave no size".to_string(),
            };
            format!("its size is unknown ({reason})")
        }
    };
    let kept_of = |key: &str| preview.get(key).and_then(Value::as_u64);
    let kept = match (kept_of("kept_files"), kept_of("kept_bytes")) {
        (Some(files @ 1..), Some(bytes)) => {
            let noun = if files == 1 { "library file" } else { "library files" };
            format!(
                " It keeps {files} {noun} that replace moved aside ({}) in this job's replaced folder until its \
                 retention ends.",
                gigabytes(bytes)
            )
        }
        _ => String::new(),
    };
    let _ = writeln!(
        out,
        "Discard deletes job {job}'s rip: {size}.{kept} The disc would have to be ripped again. Type discard to go on:"
    );
    let _ = out.flush();
    let mut typed = String::new();
    matches!(input.read_line(&mut typed), Ok(read) if read > 0) && typed.trim() == "discard"
}

#[cfg(test)]
mod tests {
    use super::confirm_discard;
    use crate::{run, Env};
    use lazymkv_core::ipc::{reply_error, reply_ok};
    use lazymkv_core::remembered::{
        overrides_from_value, AudioOverride, AudioTrackOverride, Collision, CollisionAnswer, Overrides, SubtitleOverride,
        SubtitleTrackOverride,
    };
    use lazymkv_core::review_doc::{
        self, DocIdentity, DocTitle, Evidence, HeldAs, IdentityCandidate, Item, ItemKind, LabelKind, Point, PointKind,
        ReviewDoc, ReviewLabel, DOC_FORMAT,
    };
    use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
    use lazymkv_core::review::ReviewReason;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_core::tracks::SubtitleRole;
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::{MemoryConnector, MemoryIpc};
    use lazymkv_platform::{ConnectError, IpcStream, IpcTransport};
    use serde_json::{json, Value};
    use std::io::{BufRead, Write};
    use std::thread::{self, JoinHandle};

    const JOB: &str = "made-up-1";
    const KEY: &str = "t00-00801";
    const FINAL: &str = "M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv";
    const LINE_ALPHA: &str = "Made-up line alpha";
    const LINE_BETA: &str = "Made-up line beta";
    const SNAPSHOT: &str = r#"{"v":1,"type":"snapshot","id":null,"payload":{"jobs":[]}}"#;
    const PUSH: &str = r#"{"v":1,"type":"job_update","id":null,"payload":{"id":"made-up-1"}}"#;
    const DISCARDED_LINE: &str = "Discarded. Job made-up-1's rip will be deleted (now, or when the staging share answers).";
    const ACCEPTED: &str = "Accepted. The job is queued to file; watch it with: lazymkvctl watch";
    const FILE_IT_NOW_LINE: &str = "File it now?  y yes   n not yet   x discard the job     [Enter = n]";

    fn item(kind: ItemKind, id: String, stream: Option<u32>, stands: &str, order: Option<u32>, answers: &[&str]) -> Item {
        Item {
            id,
            kind,
            title: 2,
            stream,
            path: (kind == ItemKind::Collision).then(|| FINAL.to_string()),
            describe: if kind == ItemKind::Collision { FINAL.to_string() } else { "English  made-up track".to_string() },
            stands: stands.to_string(),
            order_if_kept: order,
            answers: answers.iter().map(|word| word.to_string()).collect(),
            evidence: Vec::new(),
        }
    }

    fn lines(mut item: Item, texts: &[&str]) -> Item {
        item.evidence.extend(texts.iter().map(|text| Evidence { kind: "lines".to_string(), text: text.to_string() }));
        item
    }

    fn point(kind: PointKind, reason: ReviewReason, sentence: &str, answerable: bool, items: &[&Item]) -> Point {
        Point {
            kind,
            reasons: vec![reason],
            title_key: Some(KEY.to_string()),
            sentence: sentence.to_string(),
            answerable,
            items: items.iter().map(|each| each.id.clone()).collect(),
        }
    }

    fn doc_of(points: Vec<Point>, items: Vec<Item>) -> ReviewDoc {
        ReviewDoc {
            format: DOC_FORMAT.to_string(),
            job: JOB.to_string(),
            held: HeldAs::Gate,
            since_unix: 1_700_000_000,
            identity: DocIdentity {
                step: "tmdb_one".to_string(),
                confidence: 0.9,
                title: Some("Made Up".to_string()),
                year: Some(2000),
                tmdb: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }),
                candidates: Vec::new(),
                searched: false,
            },
            reasons: Vec::new(),
            notes: Vec::new(),
            points,
            titles: vec![DocTitle {
                key: KEY.to_string(),
                scan_title: 2,
                seconds: Some(6000),
                chapters: Some(12),
                bytes: Some(1_000),
                staged_path: Some("S:/made-up/title.mkv".to_string()),
                final_path: Some(FINAL.to_string()),
                role: "feature".to_string(),
                items,
            }],
            cannot_refile: None,
            only_discard: None,
            tv: false,
        }
    }

    const SUBTITLE_WORDS: [&str; 5] = ["regular", "sdh", "forced", "commentary", "drop"];
    const AUDIO_WORDS: [&str; 4] = ["keep", "default", "commentary", "drop"];
    const COLLISION_WORDS: [&str; 2] = ["keep_both", "replace"];

    /// Two English subtitle tracks the decision keeps as regular, which it cannot tell apart.
    fn subtitles_doc() -> ReviewDoc {
        let first = lines(item(ItemKind::Subtitle, format!("{KEY} sub 9"), Some(9), "regular", None, &SUBTITLE_WORDS),
                           &[LINE_ALPHA]);
        let second = lines(item(ItemKind::Subtitle, format!("{KEY} sub 10"), Some(10), "regular", None, &SUBTITLE_WORDS),
                            &[LINE_BETA]);
        let sentence = "Subtitles: two full English tracks that do not match each other. lazymkv cannot tell which one \
                        carries the film's dialogue.";
        let point = point(PointKind::Subtitles, ReviewReason::SubtitleAmbiguous, sentence, true, &[&first, &second]);
        doc_of(vec![point], vec![first, second])
    }

    /// Two kept audio tracks, neither played by default, and one that sounds like a commentary.
    fn audio_doc() -> ReviewDoc {
        let first = item(ItemKind::Audio, format!("{KEY} audio 1"), Some(1), "keep", Some(0), &AUDIO_WORDS);
        let second = item(ItemKind::Audio, format!("{KEY} audio 8"), Some(8), "keep", Some(1), &AUDIO_WORDS);
        let sentence = "Audio: one track sounds like people talking over the film, as a commentary does. lazymkv does \
                        not drop a track on that alone.";
        let point = point(PointKind::Audio, ReviewReason::CommentaryDetected, sentence, true, &[&first, &second]);
        doc_of(vec![point], vec![first, second])
    }

    fn collision_doc() -> ReviewDoc {
        let colliding = item(ItemKind::Collision, format!("{KEY} collision"), None, "", None, &COLLISION_WORDS);
        let sentence = "Already in the library: a file this job did not make is already where this title would be filed. \
                        lazymkv never replaces a file it did not make without asking.";
        let point = point(PointKind::Collision, ReviewReason::PathCollision, sentence, true, &[&colliding]);
        doc_of(vec![point], vec![colliding])
    }

    /// Only a rip point: it has no item, and discarding is its other way.
    fn rip_doc() -> ReviewDoc {
        let sentence = "The rip: the drive could not read parts of the disc, so the ripped file may skip or stutter in \
                        places. Filing it accepts the rip as it is; the other way is to discard the job and rip the disc \
                        again.";
        doc_of(vec![point(PointKind::Rip, ReviewReason::ReadErrors, sentence, false, &[])], Vec::new())
    }

    fn value_of(doc: &ReviewDoc) -> Value {
        serde_json::to_value(doc).unwrap()
    }

    /// What the scripted engine does with the next request it reads.
    enum Say {
        /// An `ok` reply carrying this result.
        Ok(Value),
        /// An `error` reply with this message.
        Error(&'static str),
        /// Reads the request, then closes the connection without a reply.
        Hangup,
    }

    /// Accepts one connection, writes a snapshot, then answers each request it reads with the next `Say` (a push of
    /// another job first, which the client must skip), and a request past the script with an error, so a client that
    /// sends too much fails instead of waiting. Returns every request it read; None when nothing connected.
    fn peer(ipc: MemoryIpc, says: Vec<Say>) -> JoinHandle<Option<Vec<Value>>> {
        thread::spawn(move || {
            let Ok(mut stream) = ipc.accept() else {
                return None;
            };
            let send = |lines: &[String], stream: &mut IpcStream| {
                for line in lines {
                    writeln!(stream.writer, "{line}").unwrap();
                }
                stream.writer.flush().unwrap();
            };
            send(&[SNAPSHOT.to_string()], &mut stream);
            let mut says = says.into_iter();
            let mut requests = Vec::new();
            loop {
                let mut line = String::new();
                if stream.reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                let request: Value = serde_json::from_str(line.trim_end()).unwrap();
                let id = request["id"].as_u64();
                requests.push(request);
                let reply = match says.next() {
                    Some(Say::Ok(result)) => reply_ok(id, result),
                    Some(Say::Error(message)) => reply_error(id, message, &[]),
                    Some(Say::Hangup) => break,
                    None => reply_error(id, "unexpected request", &[]),
                };
                send(&[PUSH.to_string(), reply], &mut stream);
            }
            Some(requests)
        })
    }

    /// Drops the test's only connector, then returns what the peer read; fails here when lazymkvctl never connected.
    fn finish(server: JoinHandle<Option<Vec<Value>>>, connector: MemoryConnector) -> Vec<Value> {
        drop(connector);
        let requests = server.join().expect("the scripted peer's thread panicked; its message is printed above");
        requests.expect("lazymkvctl never connected to the scripted peer")
    }

    /// `argv` run with `stdin` at a terminal or not: (exit code, standard output, standard error).
    fn call(argv: &[&str], connector: &MemoryConnector, stdin: &str, interactive: bool) -> (i32, String, String) {
        let scratch = Scratch::new("ctl-review");
        let ctx = Ctx::for_test(&scratch.0);
        let mut input = stdin.as_bytes();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let env = Env { ctx: &ctx, connector: Some(connector), stdin: &mut input, out: &mut out, err: &mut err, interactive };
        let code = run(&argv, env);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    /// A whole review of `doc`: the engine answers the document, then each of `then`.
    fn review(argv: &[&str], doc: &ReviewDoc, then: Vec<Say>, stdin: &str, interactive: bool)
        -> (i32, String, String, Vec<Value>)
    {
        let (ipc, connector) = MemoryIpc::new();
        let mut says = vec![Say::Ok(value_of(doc))];
        says.extend(then);
        let server = peer(ipc, says);
        let (code, out, err) = call(argv, &connector, stdin, interactive);
        (code, out, err, finish(server, connector))
    }

    fn review_request() -> Value {
        json!({"v": 1, "type": "review", "id": 1, "payload": {"job": JOB, "all": false}})
    }

    fn kinds(requests: &[Value]) -> Vec<&str> {
        requests.iter().map(|request| request["type"].as_str().unwrap()).collect()
    }

    /// The answers a `review_action` request carries, read as the engine reads them.
    fn answers_in(request: &Value) -> (Overrides, Vec<ReviewLabel>) {
        answers_in_action(request, "approve")
    }

    /// The same, for a `review_action` of the action `action`.
    fn answers_in_action(request: &Value, action: &str) -> (Overrides, Vec<ReviewLabel>) {
        let payload = &request["payload"];
        assert_eq!((request["type"].as_str(), payload["job"].as_str(), payload["action"].as_str()),
                   (Some("review_action"), Some(JOB), Some(action)));
        let overrides = overrides_from_value(&payload["overrides"]).unwrap();
        // A key the request leaves out is the empty list.
        let labels = payload.get("labels").cloned().unwrap_or_else(|| json!([]));
        (overrides, serde_json::from_value(labels).unwrap())
    }

    fn sdh_and_commentary() -> (Overrides, Vec<ReviewLabel>) {
        let overrides = Overrides {
            subtitles: vec![
                SubtitleTrackOverride { title: 2, stream: 9, action: SubtitleOverride::Keep { role: SubtitleRole::Sdh } },
                SubtitleTrackOverride { title: 2, stream: 10, action: SubtitleOverride::Drop },
            ],
            ..Overrides::default()
        };
        let label = |stream, word: &str| ReviewLabel { title: 2, stream, kind: LabelKind::Subtitle, label: word.to_string() };
        (overrides, vec![label(9, "sdh"), label(10, "commentary")])
    }

    #[test]
    fn the_sheet_is_printed_and_nothing_is_sent_without_a_terminal_or_answers() {
        let doc = subtitles_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "s\nc\ny\n", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
        assert!(out.contains(LINE_ALPHA) && out.contains(LINE_BETA), "{out}");
        assert_eq!(requests, vec![review_request()]);
    }

    #[test]
    fn guided_answers_send_one_review_action() {
        let doc = subtitles_doc();
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(requests[1]["id"], 2);
        assert_eq!(answers_in(&requests[1]), sdh_and_commentary());
        for item in &doc.titles[0].items {
            assert_eq!(out.matches(&review_doc::question(item)).count(), 1, "{out}");
        }
        assert!(out.contains(&format!("{FILE_IT_NOW_LINE}\n")), "{out}");
        assert!(!out.contains("(files as"), "a job with one title names no title: {out}");
        let one_line = format!("lazymkvctl review {JOB} --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes");
        assert!(out.ends_with(&format!("{one_line}\n{ACCEPTED}\n")), "{out}");
        assert!(out.contains(&format!("To give these answers again without the questions:\n{one_line}\n")), "{out}");
    }

    #[test]
    fn an_audio_point_takes_keep_default_commentary_and_drop() {
        let doc = audio_doc();
        let (code, _, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "p\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        let overrides = Overrides {
            audio: vec![
                AudioTrackOverride { title: 2, stream: 1, action: AudioOverride::Keep { order: 0, default: true } },
                AudioTrackOverride { title: 2, stream: 8, action: AudioOverride::Commentary },
            ],
            ..Overrides::default()
        };
        let label = ReviewLabel { title: 2, stream: 8, kind: LabelKind::Audio, label: "commentary".to_string() };
        assert_eq!(answers_in(&requests[1]), (overrides, vec![label]));
        // `d` drops and `k` keeps, in the same way.
        let (code, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "d\nk\ny\n", true);
        assert_eq!(code, 0);
        let (overrides, labels) = answers_in(&requests[1]);
        assert_eq!(overrides.audio, vec![AudioTrackOverride { title: 2, stream: 1, action: AudioOverride::Drop }]);
        assert!(labels.is_empty());
    }

    #[test]
    fn enter_keeps_every_item_and_yes_approves_unchanged() {
        let doc = subtitles_doc();
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests[1], json!({"v": 1, "type": "review_action", "id": 2,
                                        "payload": {"job": JOB, "action": "approve"}}));
        assert!(out.ends_with(&format!("lazymkvctl review {JOB} --yes\n{ACCEPTED}\n")), "{out}");
    }

    #[test]
    fn not_yet_sends_nothing() {
        let doc = subtitles_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "s\nc\nn\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    #[test]
    fn a_letter_the_item_does_not_offer_is_asked_again() {
        let doc = subtitles_doc();
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "q\ns\nc\ny\n", true);
        assert_eq!(code, 0);
        let first = review_doc::question(&doc.titles[0].items[0]);
        assert_eq!(out.matches(&first).count(), 2, "{out}");
        assert_eq!(answers_in(&requests[1]), sdh_and_commentary());
        // A letter of another kind of item is not offered either: `k` is not a subtitle answer.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "k\n", true);
        assert_eq!(out.matches(&first).count(), 2, "{out}");
    }

    #[test]
    fn input_that_ends_in_the_middle_sends_nothing() {
        let doc = subtitles_doc();
        for stdin in ["s\n", "", "s\nc\n"] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
            assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
            assert_eq!(requests, vec![review_request()], "{stdin:?}");
            assert!(out.ends_with("Nothing was changed.\n"), "{stdin:?}: {out}");
        }
    }

    #[test]
    fn answers_on_the_command_line_need_yes() {
        let doc = subtitles_doc();
        let (first, second) = (format!("{KEY} sub 9=sdh"), "sub 10=commentary");
        let (code, out, err, requests) = review(&["review", JOB, "--answer", &first, "--answer", second], &doc, vec![], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()], "nothing is sent without --yes");
        let one_line = format!("lazymkvctl review {JOB} --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes");
        assert!(out.contains("Nothing was sent."), "{out}");
        assert!(out.ends_with(&format!("{one_line}\n")), "{out}");
        // With --yes the same request goes as the guided answers (the title key may be left out of an id).
        let argv = ["review", JOB, "--answer", &first, "--answer", second, "--yes"];
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(answers_in(&requests[1]), sdh_and_commentary());
        assert_eq!(out, format!("{ACCEPTED}\n"));
        // --yes alone approves as it stands.
        let (code, _, _, requests) = review(&["review", JOB, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!(code, 0);
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
    }

    #[test]
    fn an_answer_word_the_item_lacks_exits_2_before_anything_is_sent() {
        let doc = subtitles_doc();
        let cases = [
            (format!("{KEY} sub 9=replace"), "\"replace\" is not an answer for t00-00801 sub 9"),
            (format!("{KEY} sub 99=drop"), "no item \"t00-00801 sub 99\" on this sheet"),
            ("sub 99=drop".to_string(), "no item \"sub 99\" on this sheet"),
        ];
        for (answer, said) in cases {
            let (code, out, err, requests) = review(&["review", JOB, "--answer", &answer, "--yes"], &doc, vec![], "", false);
            assert_eq!((code, out.as_str()), (2, ""), "{answer}");
            assert!(err.contains(&format!("lazymkvctl review: error: {said}")), "{answer}: {err}");
            assert_eq!(requests, vec![review_request()], "{answer}: only the document was asked for");
        }
        // A word with no `=`, an unknown flag and a missing job are refused before any connection.
        let refusing = MemoryConnector::failing(ConnectError::NotRunning);
        for argv in [&["review", JOB, "--answer", "sub 9"][..], &["review", JOB, "--now"], &["review"], &["review", "a", "b"]] {
            let (code, out, err) = call(argv, &refusing, "", false);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert!(err.starts_with("usage: lazymkvctl review JOB "), "{argv:?}: {err}");
            assert!(err.contains("lazymkvctl review: error: "), "{argv:?}: {err}");
            assert!(!err.contains("no engine"), "{argv:?} connected: {err}");
        }
        let (code, _, err) = call(&["review", JOB, "--json", "--yes"], &refusing, "", false);
        assert_eq!(code, 2, "{err}");
    }

    #[test]
    fn x_asks_for_the_word_discard() {
        let doc = rip_doc();
        let preview = json!({"bytes": 41_300_000_000u64, "files": 3});
        let asked = "Discard deletes job made-up-1's rip: 3 files, 41.3 GB. The disc would have to be ripped again. Type discard to go on:";
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(preview.clone()), Say::Ok(Value::Null)], "x\ndiscard\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
        assert_eq!(requests[1]["payload"], json!({"job": JOB}));
        assert_eq!(requests[2]["payload"], json!({"job": JOB}));
        assert!(out.contains(&format!("{asked}\n")), "{out}");
        assert!(out.ends_with(&format!("{DISCARDED_LINE}\n")), "{out}");
        // Any other word asks the engine for nothing more.
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(preview)], "x\nno\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "discard_preview"], "the preview is read-only; discard is not sent");
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    #[test]
    fn replace_asks_for_the_word_replace() {
        let doc = collision_doc();
        let asked = format!(
            "Replace moves the file now at {FINAL} into this job's replaced folder (kept until its retention ends) \
             and files this film there. Type replace to go on, or anything else to choose again:"
        );
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "r\nreplace\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        let replaced = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::Replace }],
            ..Overrides::default()
        };
        assert_eq!(answers_in(&requests[1]), (replaced, vec![]));
        assert!(out.contains(&format!("{asked}\n")), "{out}");
        // Any other word takes the answer back and asks the question again; `k` then keeps both.
        let (code, out, _, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "r\nno\nk\ny\n", true);
        assert_eq!(code, 0);
        let question = review_doc::question(&doc.titles[0].items[0]);
        assert_eq!(out.matches(&question).count(), 2, "{out}");
        let kept = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth }],
            ..Overrides::default()
        };
        assert_eq!(answers_in(&requests[1]), (kept, vec![]));
        // Input that ends at the question sends nothing.
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "r\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    #[test]
    fn a_collision_that_offers_only_keep_both_refuses_the_letter_r() {
        let mut doc = collision_doc();
        doc.titles[0].items[0].answers = vec!["keep_both".to_string()];
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "r\nk\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out.matches("That is not one of the choices.").count(), 1, "{out}");
        assert!(!out.contains("Type replace to go on"), "{out}");
        let kept = Overrides {
            collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth }],
            ..Overrides::default()
        };
        assert_eq!(answers_in(&requests[1]), (kept, vec![]));
    }

    /// Two titles of one job, each holding a subtitle track 9 (the same stream number) kept as regular.
    fn two_titles_doc() -> ReviewDoc {
        let mut doc = subtitles_doc();
        doc.titles[0].items.truncate(1);
        doc.points[0].items.truncate(1);
        let mut second = doc.titles[0].clone();
        second.key = "t01-00802".to_string();
        second.scan_title = 3;
        second.final_path = Some("M:/Movies/Made Up (2000)/Made Up (2000) - Extra.mkv".to_string());
        second.items[0].id = "t01-00802 sub 9".to_string();
        second.items[0].title = 3;
        let mut second_point = doc.points[0].clone();
        second_point.title_key = Some(second.key.clone());
        second_point.items = vec![second.items[0].id.clone()];
        doc.points.push(second_point);
        doc.titles.push(second);
        doc
    }

    #[test]
    fn a_job_with_two_titles_names_the_title_before_its_questions() {
        let doc = two_titles_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\nd\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        let first = "Title t00-00801 (files as Made Up (2000) - 2160p.mkv):";
        let second = "Title t01-00802 (files as Made Up (2000) - Extra.mkv):";
        let question = review_doc::question(&doc.titles[0].items[0]);
        // Each title line heads its questions, and again its answers before `File it now?` (ruling T32-E27).
        assert_eq!(out.matches(first).count() + out.matches(second).count(), 4, "{out}");
        let listed = format!("Your answers:\n{first}\n  track 9: SDH\n{second}\n  track 9: drop\n{FILE_IT_NOW_LINE}\n");
        assert!(out.contains(&listed), "{out}");
        assert_eq!(out.matches(&question).count(), 2, "the same question is asked for both titles: {out}");
        let at = |text: &str, from: usize| from + out[from..].find(text).unwrap_or_else(|| panic!("{text}: {out}"));
        let named_first = at(&format!("{first}\n"), 0);
        let asked_first = at(&question, named_first);
        let named_second = at(&format!("{second}\n"), asked_first);
        let asked_second = at(&question, named_second);
        assert!(named_first < asked_first && asked_first < named_second && named_second < asked_second);
        let overrides = Overrides {
            subtitles: vec![
                SubtitleTrackOverride { title: 2, stream: 9, action: SubtitleOverride::Keep { role: SubtitleRole::Sdh } },
                SubtitleTrackOverride { title: 3, stream: 9, action: SubtitleOverride::Drop },
            ],
            ..Overrides::default()
        };
        let label = |title, word: &str| ReviewLabel { title, stream: 9, kind: LabelKind::Subtitle, label: word.to_string() };
        assert_eq!(answers_in(&requests[1]), (overrides, vec![label(2, "sdh")]));
        assert!(out.contains("--answer \"t00-00801 sub 9=sdh\" --answer \"t01-00802 sub 9=drop\" --yes"), "{out}");
    }

    #[test]
    fn json_prints_the_document_itself() {
        let doc = subtitles_doc();
        let (code, out, err, requests) = review(&["review", JOB, "--json", "--all"], &doc, vec![], "s\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), value_of(&doc));
        assert_eq!(requests, vec![json!({"v": 1, "type": "review", "id": 1, "payload": {"job": JOB, "all": true}})]);
    }

    #[test]
    fn subtitle_lines_go_to_standard_output_only() {
        let doc = subtitles_doc();
        let refused = "job made-up-1 is filed, not held at the disposition gate";
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Error(refused)], "s\nc\ny\n", true);
        assert_eq!(code, 1);
        assert_eq!(err, format!("lazymkvctl: {refused}\n"));
        assert!(out.contains(LINE_ALPHA) && out.contains(LINE_BETA), "{out}");
        assert!(!err.contains(LINE_ALPHA) && !err.contains(LINE_BETA), "{err}");
        // Not when the engine's document cannot be read either.
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![Say::Ok(json!({"format": LINE_ALPHA}))]);
        let (code, out, err) = call(&["review", JOB], &connector, "", false);
        finish(server, connector);
        assert_eq!((code, out.as_str()), (4, ""));
        assert!(!err.contains(LINE_ALPHA), "{err}");
    }

    #[test]
    fn a_refused_answer_exits_1_with_the_engines_words() {
        let doc = subtitles_doc();
        let refused = "the answers name t00-00801 sub 9 twice";
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Error(refused)], "s\nc\ny\n", true);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert!(!out.contains(ACCEPTED), "{out}");
        // A refusal of the document itself, too.
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![Say::Error("no job made-up-1")]);
        let (code, out, err) = call(&["review", JOB], &connector, "", false);
        finish(server, connector);
        assert_eq!((code, out.as_str(), err.as_str()), (1, "", "lazymkvctl: no job made-up-1\n"));
    }

    #[test]
    fn a_connection_closed_after_the_sheet_exits_4() {
        let doc = subtitles_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Hangup], "s\nc\ny\n", true);
        assert_eq!(code, 4);
        assert_eq!(err, "lazymkvctl: the engine closed the connection before replying\n");
        assert!(out.contains(LINE_ALPHA), "the sheet was printed first: {out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        // No engine at all.
        let refusing = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["review", JOB], &refusing, "", false);
        assert_eq!((code, out.as_str(), err.as_str()), (4, "", "lazymkvctl: no engine is running\n"));
    }

    fn confirmed(preview: Value, typed: &str) -> (bool, String) {
        let mut out = Vec::new();
        let mut input = typed.as_bytes();
        (confirm_discard(JOB, &preview, &mut input, &mut out), String::from_utf8(out).unwrap())
    }

    #[test]
    fn confirm_discard_asks_with_the_size_and_takes_only_the_word() {
        let known = json!({"bytes": 41_300_000_000u64, "files": 12});
        let asked = "Discard deletes job made-up-1's rip: 12 files, 41.3 GB. The disc would have to be ripped again. Type discard to go on:\n";
        assert_eq!(confirmed(known.clone(), "discard\n"), (true, asked.to_string()));
        assert_eq!(confirmed(known.clone(), "  discard \r\n").0, true);
        for typed in ["", "no\n", "Discard now\n", "\n", "y\n"] {
            assert_eq!(confirmed(known.clone(), typed), (false, asked.to_string()), "{typed:?}");
        }
        let zero = json!({"bytes": 0, "files": 0});
        assert!(confirmed(zero, "").1.starts_with("Discard deletes job made-up-1's rip: 0 files, 0.0 GB. "));
        let one = json!({"bytes": 2_000_000_000u64, "files": 1});
        assert!(confirmed(one, "").1.starts_with("Discard deletes job made-up-1's rip: 1 file, 2.0 GB. "));
    }

    #[test]
    fn confirm_discard_says_when_the_size_is_unknown() {
        let unknown = json!({"unknown": "the staging share did not answer: cable out"});
        let asked = "Discard deletes job made-up-1's rip: its size is unknown (the staging share did not answer: cable out). \
                     The disc would have to be ripped again. Type discard to go on:\n";
        assert_eq!(confirmed(unknown.clone(), "discard\n"), (true, asked.to_string()));
        assert_eq!(confirmed(unknown, "stop\n"), (false, asked.to_string()));
    }

    /// Sentence 5 of the plan's new sentences (ruling T33-R10): the question says which library file is kept.
    #[test]
    fn the_discard_question_says_what_is_kept() {
        let kept = json!({"bytes": 41_300_000_000u64, "files": 3, "kept_bytes": 38_000_000_000u64, "kept_files": 1});
        let asked = "Discard deletes job made-up-1's rip: 3 files, 41.3 GB. It keeps 1 library file that replace moved \
                     aside (38.0 GB) in this job's replaced folder until its retention ends. The disc would have to be \
                     ripped again. Type discard to go on:\n";
        assert_eq!(confirmed(kept, "discard\n"), (true, asked.to_string()));
        let two = json!({"bytes": 41_300_000_000u64, "files": 3, "kept_bytes": 76_000_000_000u64, "kept_files": 2});
        let said = confirmed(two, "").1;
        assert!(said.contains("It keeps 2 library files that replace moved aside (76.0 GB) in this job's"), "{said}");
    }

    #[test]
    fn a_preview_without_kept_files_asks_as_before() {
        let none = json!({"bytes": 41_300_000_000u64, "files": 12});
        assert!(!confirmed(none, "").1.contains("keeps"));
        let zero = json!({"bytes": 41_300_000_000u64, "files": 12, "kept_files": 0, "kept_bytes": 0});
        assert!(!confirmed(zero, "").1.contains("keeps"));
        let unknown = json!({"unknown": "the staging share did not answer: cable out"});
        assert!(!confirmed(unknown, "").1.contains("keeps"));
    }

    /// `argv` run against a scripted engine that answers each of `then` (no review document first).
    fn discarding(argv: &[&str], then: Vec<Say>, stdin: &str, interactive: bool) -> (i32, String, String, Vec<Value>) {
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, then);
        let (code, out, err) = call(argv, &connector, stdin, interactive);
        (code, out, err, finish(server, connector))
    }

    fn discard_requests(requests: &[Value]) -> Vec<Value> {
        requests.iter().map(|request| json!({"type": request["type"], "payload": request["payload"]})).collect()
    }

    const ASKED_KNOWN: &str =
        "Discard deletes job made-up-1's rip: 3 files, 41.3 GB. The disc would have to be ripped again. Type discard to go on:\n";

    #[test]
    fn discard_asks_with_the_size_and_sends_on_the_word() {
        let preview = json!({"bytes": 41_300_000_000u64, "files": 3});
        let (code, out, err, requests) =
            discarding(&["discard", JOB], vec![Say::Ok(preview), Say::Ok(Value::Null)], "discard\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["discard_preview", "discard"]);
        assert_eq!(requests[0]["id"], 1);
        assert_eq!(requests[1]["id"], 2);
        assert_eq!(requests[1]["payload"], json!({"job": JOB}));
        assert_eq!(out, format!("{ASKED_KNOWN}{DISCARDED_LINE}\n"));
    }

    #[test]
    fn any_other_word_sends_nothing_and_exits_0() {
        let preview = json!({"bytes": 41_300_000_000u64, "files": 3});
        for typed in ["no\n", "\n", "", "Discard\n", "y\n"] {
            let (code, out, err, requests) = discarding(&["discard", JOB], vec![Say::Ok(preview.clone())], typed, true);
            assert_eq!((code, err.as_str()), (0, ""), "{typed:?}");
            assert_eq!(discard_requests(&requests), vec![json!({"type": "discard_preview", "payload": {"job": JOB}})],
                       "{typed:?}: only the read-only preview goes out");
            assert_eq!(out, format!("{ASKED_KNOWN}Nothing was changed.\n"), "{typed:?}");
        }
    }

    #[test]
    fn yes_skips_the_question() {
        let (code, out, err, requests) =
            discarding(&["discard", JOB, "--yes"], vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(discard_requests(&requests), vec![json!({"type": "discard", "payload": {"job": JOB}})]);
        assert_eq!(out, format!("{DISCARDED_LINE}\n"));
        // The same at a terminal: no question either.
        let (code, out, _, requests) = discarding(&["discard", "--yes", JOB], vec![Say::Ok(Value::Null)], "", true);
        assert_eq!((code, kinds(&requests)), (0, vec!["discard"]));
        assert!(!out.contains("Type discard"), "{out}");
    }

    #[test]
    fn an_unknown_size_says_so() {
        let preview = json!({"unknown": "the staging share did not answer: cable out"});
        let (code, out, err, requests) =
            discarding(&["discard", JOB], vec![Say::Ok(preview), Say::Ok(Value::Null)], "discard\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["discard_preview", "discard"]);
        assert!(out.starts_with("Discard deletes job made-up-1's rip: its size is unknown (the staging share did not answer: cable out). \
                                 The disc would have to be ripped again. Type discard to go on:\n"), "{out}");
    }

    #[test]
    fn without_a_terminal_and_without_yes_it_exits_2_saying_so() {
        let refusing = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["discard", JOB], &refusing, "discard\n", false);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("lazymkvctl discard: error: ") && err.contains("--yes"), "{err}");
        assert!(!err.contains("no engine"), "nothing was connected to: {err}");
        // Through a scripted engine: not even the preview is asked for.
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![]);
        let (code, out, _) = call(&["discard", JOB], &connector, "discard\n", false);
        drop(connector);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(server.join().unwrap().is_none_or(|requests| requests.is_empty()));
    }

    #[test]
    fn discard_exit_codes_follow_review() {
        // A refused preview (an unknown job) exits 1 with the engine's words and asks nothing.
        let (code, out, err, requests) = discarding(&["discard", JOB], vec![Say::Error("no job made-up-1")], "discard\n", true);
        assert_eq!((code, out.as_str(), err.as_str()), (1, "", "lazymkvctl: no job made-up-1\n"));
        assert_eq!(kinds(&requests), ["discard_preview"]);
        // A refused discard exits 1 and does not say it discarded.
        let (code, out, err, _) = discarding(&["discard", JOB, "--yes"], vec![Say::Error("job made-up-1 is running")], "", false);
        assert_eq!((code, err.as_str()), (1, "lazymkvctl: job made-up-1 is running\n"));
        assert!(!out.contains("Discarded"), "{out}");
        // A closed connection exits 4.
        let (code, _, err, _) = discarding(&["discard", JOB, "--yes"], vec![Say::Hangup], "", false);
        assert_eq!((code, err.as_str()), (4, "lazymkvctl: the engine closed the connection before replying\n"));
        // Argument errors exit 2 before any connection.
        let refusing = MemoryConnector::failing(ConnectError::NotRunning);
        for argv in [&["discard"][..], &["discard", "a", "b"], &["discard", JOB, "--now"]] {
            let (code, out, err) = call(argv, &refusing, "", true);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert!(err.starts_with("usage: lazymkvctl discard JOB [--yes]\n"), "{argv:?}: {err}");
            assert!(!err.contains("no engine"), "{argv:?}: {err}");
        }
        let (code, _, err) = call(&["discard", JOB], &refusing, "discard\n", true);
        assert_eq!((code, err.as_str()), (4, "lazymkvctl: no engine is running\n"));
    }

    /// Ruling T32-E29: Enter at `File it now?` is "not yet": nothing is sent, `Nothing was changed.`, exit 0. Any
    /// other text that is not a choice is said so and the question is asked again.
    #[test]
    fn an_empty_line_at_file_it_now_does_not_approve() {
        let doc = subtitles_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out.matches(FILE_IT_NOW_LINE).count(), 1, "{out}");
        assert_eq!(requests, vec![review_request()]);
        assert!(out.ends_with(&format!("{FILE_IT_NOW_LINE}\nNothing was changed.\n")), "{out}");
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\nq\ny\n", true);
        assert_eq!(code, 0);
        assert_eq!(out.matches(FILE_IT_NOW_LINE).count(), 2, "{out}");
        assert_eq!(out.matches("That is not one of the choices.").count(), 1, "{out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
    }

    /// Ruling T32-E27 (design 6.3): before `File it now?` the answers that change an item are listed, each named as
    /// its question names it, with the choice in the question's own words.
    #[test]
    fn the_answers_are_listed_before_the_question() {
        let doc = subtitles_doc();
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        let listed = format!("Your answers:\n  track 9: SDH\n  track 10: commentary (dropped)\n{FILE_IT_NOW_LINE}\n");
        assert!(out.contains(&listed), "{out}");
        assert!(!out.contains("Your answers change nothing"), "{out}");
        // An answer equal to how the item stands is not listed.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "r\nd\ny\n", true);
        assert!(out.contains(&format!("Your answers:\n  track 10: drop\n{FILE_IT_NOW_LINE}\n")), "{out}");
    }

    /// Ruling T32-E27: when no answer changes an item, the one sentence says so before the question.
    #[test]
    fn answers_that_change_nothing_say_so() {
        let doc = subtitles_doc();
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\nr\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        let said = format!("Your answers change nothing: the job would file as it stands.\n{FILE_IT_NOW_LINE}\n");
        assert!(out.contains(&said), "{out}");
        assert!(!out.contains("Your answers:"), "{out}");
    }

    /// Ruling T32-E26: a collision left unanswered is said before `File it now?`, and after the engine accepts the
    /// approval the line says the job will be held again, in place of the accepted sentence; the one-line form says
    /// the same. An answered collision changes nothing of this.
    #[test]
    fn an_unanswered_collision_is_said_before_and_after_filing() {
        let doc = collision_doc();
        let before = format!("Not answered: the file at {FINAL}. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n");
        let after = format!("Accepted. The job will be held again until the file at {FINAL} is answered.\n");
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert!(out.contains(&before), "{out}");
        assert!(out.ends_with(&after), "{out}");
        assert!(!out.contains(ACCEPTED), "{out}");
        // The one-line form with --yes.
        let (code, out, _, _) = review(&["review", JOB, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, out), (0, after.clone()));
        // Answered, the ordinary sentence.
        let (code, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "k\ny\n", true);
        assert_eq!(code, 0);
        assert!(!out.contains("Not answered") && out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    }

    /// A second `--answer` for one item (its full id and its short id count as one) is refused before anything is
    /// sent, in core's words for an item named twice.
    #[test]
    fn the_same_item_answered_twice_is_refused() {
        let doc = subtitles_doc();
        let (first, second) = (format!("{KEY} sub 9=sdh"), "sub 9=drop");
        let argv = ["review", JOB, "--answer", &first, "--answer", second, "--yes"];
        let (code, out, err, requests) = review(&argv, &doc, vec![], "", false);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("lazymkvctl review: error: the answers name t00-00801 sub 9 twice"), "{err}");
        assert_eq!(requests, vec![review_request()], "only the document was asked for");
    }

    /// On a job with several titles a short id is refused with a hint to give the title key.
    #[test]
    fn a_short_id_on_a_job_with_several_titles_asks_for_the_title_key() {
        let doc = two_titles_doc();
        let (code, out, err, requests) = review(&["review", JOB, "--answer", "sub 9=sdh", "--yes"], &doc, vec![], "", false);
        assert_eq!((code, out.as_str()), (2, ""));
        let said = "lazymkvctl review: error: no item \"sub 9\" on this sheet (this job has several titles: give the title \
                    key, as in t00-00801 sub 9)";
        assert!(err.contains(said), "{err}");
        assert_eq!(requests, vec![review_request()]);
    }

    #[test]
    fn a_held_job_without_a_terminal_gets_the_hint_to_answer_it() {
        let (code, out, err, requests) = review(&["review", JOB], &subtitles_doc(), vec![], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert!(out.ends_with(HELD_HINT), "{out}");
    }

    /// Sentence 11, as written.
    const HELD_HINT: &str = "To answer it, run lazymkvctl review made-up-1 at a terminal, or give --answer ID=WORD and \
                             --yes. An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \
                             \"identity\" for the film, and \"collision\" for a file already in the library.\n";

    #[test]
    fn without_a_terminal_the_hint_names_the_new_ids() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert!(out.ends_with(HELD_HINT), "{out}");
        assert!(out.contains("\"title\" for a title") && out.contains("\"identity\" for the film"), "{out}");
    }

    const FILE_AGAIN_LINE: &str = "File it again with these changes?  y yes   n not yet     [Enter = n]";
    const REFILED: &str = "Accepted. The job is queued to file again; watch it with: lazymkvctl watch";
    /// A document of another format, as an engine of an earlier version sends it, is not read (T34-R16).
    #[test]
    fn a_document_of_another_format_is_not_read() {
        let mut doc = subtitles_doc();
        doc.format = "lazymkv review document v1".to_string();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "s\nc\ny\n", true);
        assert_eq!((code, out.as_str()), (4, ""));
        assert_eq!(err, format!("{}\n", super::UNREADABLE_DOCUMENT));
        assert_eq!(requests, vec![review_request()]);
        // `--json` prints any document as it came.
        let (code, out, _, _) = review(&["review", JOB, "--json"], &doc, vec![], "", true);
        assert_eq!((code, serde_json::from_str::<Value>(&out).unwrap()), (0, value_of(&doc)));
    }

    const NO_CHANGE_FILED: &str = "Your answers change nothing, so the job stays as it is filed.";
    const CANNOT_REFILE: &str = "This job's rip is no longer on the staging share, so the job cannot be filed again. \
                                 To change it, rip the disc again (rip-again).";

    /// The two subtitle tracks of `subtitles_doc`, on a job that is filed.
    fn filed_doc() -> ReviewDoc {
        let mut doc = subtitles_doc();
        doc.held = HeldAs::Filed;
        doc
    }

    /// A filed job whose rip is gone, so it cannot be filed again.
    fn filed_doc_without_its_rip() -> ReviewDoc {
        let mut doc = filed_doc();
        doc.cannot_refile = Some(CANNOT_REFILE.to_string());
        doc
    }

    #[test]
    fn guided_answers_on_a_filed_job_send_refinalise() {
        let doc = filed_doc();
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(requests[1]["id"], 2);
        assert_eq!(answers_in_action(&requests[1], "refinalise"), sdh_and_commentary());
        for item in &doc.titles[0].items {
            assert_eq!(out.matches(&review_doc::question(item)).count(), 1, "{out}");
        }
        let one_line =
            format!("lazymkvctl review {JOB} --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes");
        let listed = format!("Your answers:\n  track 9: SDH\n  track 10: commentary (dropped)\n{FILE_AGAIN_LINE}\n");
        assert!(out.contains(&listed), "{out}");
        let again = format!("To give these answers again without the questions:\n{one_line}\n{REFILED}\n");
        assert!(out.ends_with(&again), "{out}");
        assert!(!out.contains("File it now?") && !out.contains(ACCEPTED) && !out.contains("discard"), "{out}");
    }

    /// Review Focus 5: Enter at every question is no change, so nothing is asked after the questions and nothing sent.
    #[test]
    fn enter_at_every_question_of_a_filed_job_sends_nothing() {
        let doc = filed_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
        assert!(!out.contains(FILE_AGAIN_LINE) && !out.contains("Your answers:"), "{out}");
        // An answer equal to how the item stands is no change either.
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "r\nr\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    }

    /// Review Focus 5: input that ends among the questions is not "no change": it says `Nothing was changed.`.
    #[test]
    fn input_that_ends_in_a_filed_jobs_questions_sends_nothing() {
        let doc = filed_doc();
        for stdin in ["s\n", "", "s\nc\n"] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
            assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
            assert_eq!(requests, vec![review_request()], "{stdin:?}");
            if stdin == "s\nc\n" {
                assert!(out.ends_with(&format!("{FILE_AGAIN_LINE}\nNothing was changed.\n")), "{out}");
            } else {
                assert!(out.ends_with("Nothing was changed.\n"), "{stdin:?}: {out}");
                assert!(!out.contains(NO_CHANGE_FILED), "{stdin:?}: {out}");
            }
        }
    }

    #[test]
    fn not_yet_on_a_filed_job_sends_nothing() {
        let doc = filed_doc();
        for typed in ["n", "no", ""] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], &format!("s\nc\n{typed}\n"), true);
            assert_eq!((code, err.as_str()), (0, ""), "{typed:?}");
            assert_eq!(requests, vec![review_request()], "{typed:?}");
            assert!(out.ends_with("Nothing was changed.\n"), "{typed:?}: {out}");
        }
    }

    #[test]
    fn x_is_not_a_choice_on_a_filed_job() {
        let doc = filed_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "s\n\nx\nn\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert_eq!(out.matches("That is not one of the choices.").count(), 1, "{out}");
        assert_eq!(out.matches(FILE_AGAIN_LINE).count(), 2, "{out}");
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    #[test]
    fn answers_on_the_command_line_file_a_filed_job_again() {
        let doc = filed_doc();
        let (first, second) = (format!("{KEY} sub 9=sdh"), "sub 10=commentary");
        let argv = ["review", JOB, "--answer", &first, "--answer", second, "--yes"];
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(answers_in_action(&requests[1], "refinalise"), sdh_and_commentary());
        assert_eq!(out, format!("{REFILED}\n"));
        // Without --yes nothing is sent, as for a held job.
        let (code, out, _, requests) = review(&["review", JOB, "--answer", &first], &doc, vec![], "", false);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.contains("Nothing was sent.") && out.contains("--yes"), "{out}");
    }

    #[test]
    fn yes_alone_on_a_filed_job_sends_nothing() {
        let doc = filed_doc();
        let (code, out, err, requests) = review(&["review", JOB, "--yes"], &doc, vec![], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        assert_eq!(out, format!("{NO_CHANGE_FILED}\n"));
        // So do answers that change nothing.
        let argv = ["review", JOB, "--answer", "sub 9=regular", "--yes"];
        let (code, out, _, requests) = review(&argv, &doc, vec![], "", false);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert_eq!(out, format!("{NO_CHANGE_FILED}\n"));
    }

    #[test]
    fn a_filed_job_that_cannot_be_filed_again_is_shown_and_not_asked() {
        let doc = filed_doc_without_its_rip();
        for interactive in [true, false] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "s\nc\ny\n", interactive);
            assert_eq!((code, err.as_str()), (0, ""));
            assert_eq!(requests, vec![review_request()]);
            assert_eq!(out, format!("{}\n", review_doc::render(&doc)), "{out}");
            assert!(out.trim_end().ends_with(CANNOT_REFILE), "{out}");
            let asked = review_doc::question(&doc.titles[0].items[0]);
            assert!(!out.contains(FILE_AGAIN_LINE) && !out.contains(&asked), "{out}");
            assert!(!out.contains("To change it, run"), "{out}");
        }
        // The one-line form is still sent: the engine's refusal is its answer.
        let refused = "job made-up-1's rip is not on the staging share (made-up/folder holds no ripped file): to \
                       change the job, rip the disc again (rip-again)";
        let argv = ["review", JOB, "--answer", "sub 9=sdh", "--yes"];
        let (code, _, err, requests) = review(&argv, &doc, vec![Say::Error(refused)], "", true);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(requests[1]["payload"]["action"], "refinalise");
    }

    #[test]
    fn a_filed_job_without_a_terminal_says_how_to_change_it() {
        let doc = filed_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests, vec![review_request()]);
        let said = "To change it, run lazymkvctl review made-up-1 at a terminal, or give --answer ID=WORD and --yes. \
                    An ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, and \"identity\" for the \
                    film.\n";
        assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
        assert!(out.ends_with(said), "{out}");
        assert!(!out.contains("To answer it") && !out.contains("not held"), "{out}");
    }

    #[test]
    fn a_refused_refinalise_exits_1_with_the_engines_words() {
        let doc = filed_doc();
        let refused = "job made-up-1 is already queued to file again";
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Error(refused)], "s\nc\ny\n", true);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(requests[1]["payload"]["action"], "refinalise");
        assert!(!out.contains(REFILED), "{out}");
        let argv = ["review", JOB, "--answer", "sub 9=sdh", "--yes"];
        let (code, out, err, _) = review(&argv, &doc, vec![Say::Error(refused)], "", false);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert!(!out.contains(REFILED), "{out}");
    }


    const CUT_NAME_LINE: &str = "Name of this cut, 1 to 32 characters:";
    const DISCARD_LINE: &str = "Discard the job?  x discard the job   n keep it as it is     [Enter = n]";
    const SECOND: &str = "t01-00802";

    /// A title's item as the engine builds it: ID `<key> title`, the three words, the scan number `scan`.
    fn title_item(key: &str, scan: u32, stands: &str) -> Item {
        let words = ["feature", "cut", "not_wanted"];
        let mut each = item(ItemKind::Title, format!("{key} title"), None, stands, None, &words);
        each.title = scan;
        each.describe = "1:40:00   12 chapters   0.0 GB".to_string();
        each
    }

    /// The titles point of a job whose answers are the titles' roles.
    fn titles_point(items: &[&Item]) -> Point {
        Point {
            kind: PointKind::Titles,
            reasons: vec![ReviewReason::TitleAmbiguous],
            title_key: None,
            sentence: "Titles: made-up sentence.".to_string(),
            answerable: true,
            items: items.iter().map(|each| each.id.clone()).collect(),
        }
    }

    /// Two titles, each standing as `stands` says, and nothing else to ask.
    fn titles_doc(stands: [&str; 2]) -> ReviewDoc {
        let mut doc = doc_of(Vec::new(), Vec::new());
        let (first, second) = (title_item(KEY, 2, stands[0]), title_item(SECOND, 3, stands[1]));
        doc.points = vec![titles_point(&[&first, &second])];
        let mut other = doc.titles[0].clone();
        other.key = SECOND.to_string();
        other.scan_title = 3;
        doc.titles[0].items = vec![first];
        other.items = vec![second];
        doc.titles.push(other);
        doc
    }

    /// The titles an approval's overrides name, as (scan title, role).
    fn roles_in(request: &Value) -> Vec<(u32, lazymkv_core::remembered::TitleRole)> {
        let (overrides, labels) = answers_in(request);
        assert!(labels.is_empty() && overrides.audio.is_empty() && overrides.subtitles.is_empty());
        overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect()
    }

    fn the_cut() -> lazymkv_core::remembered::TitleRole {
        lazymkv_core::remembered::TitleRole::Cut { edition: "Extended Cut".to_string() }
    }

    #[test]
    fn guided_title_answers_send_every_titles_role() {
        use lazymkv_core::remembered::TitleRole;
        let doc = titles_doc(["feature", "not_wanted"]);
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\nc\nExtended Cut\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, the_cut())]);
        for each in doc.titles.iter().flat_map(|title| &title.items) {
            assert_eq!(out.matches(&review_doc::question(each)).count(), 1, "{out}");
        }
        assert_eq!(out.matches(CUT_NAME_LINE).count(), 1, "{out}");
        let asked = |key: &str, enter: &str| {
            format!("title {key} is:  f the film   c a named cut   n not wanted     [Enter = {enter}]\n")
        };
        assert!(out.contains(&asked(KEY, "f")), "{out}");
        assert!(out.contains(&asked(SECOND, "n")), "{out}");
        // The list says a cut as the sheet does, and the line that gives the answers again names only what differs.
        assert!(out.contains("Your answers:\n  title t01-00802: the cut \"Extended Cut\"\n"), "{out}");
        assert!(!out.contains("title t00-00801: the film"), "{out}");
        let one_line = format!("lazymkvctl review {JOB} --answer \"{SECOND} title=cut Extended Cut\" --yes");
        assert!(out.ends_with(&format!("{one_line}\n{ACCEPTED}\n")), "{out}");
        assert!(out.contains(&format!("To give these answers again without the questions:\n{one_line}\n")), "{out}");
    }

    #[test]
    fn the_one_line_form_sends_the_same_request_as_the_guided_answers() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let (_, _, _, guided) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\nc\nExtended Cut\ny\n", true);
        let one = format!("{SECOND} title=cut Extended Cut");
        let (code, out, err, requests) =
            review(&["review", JOB, "--answer", &one, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{ACCEPTED}\n").as_str()));
        assert_eq!(requests[1], guided[1]);
        // Without --yes the answers are shown and nothing is sent.
        let (code, out, _, requests) = review(&["review", JOB, "--answer", &one], &doc, vec![], "", false);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.contains(&format!("--answer \"{one}\" --yes")), "{out}");
    }

    #[test]
    fn one_title_named_on_the_command_line_keeps_the_others_as_they_stand() {
        use lazymkv_core::remembered::TitleRole;
        let doc = titles_doc(["feature", "cut Extended Cut"]);
        let argv = ["review", JOB, "--answer", "t01-00802 title=not_wanted", "--yes"];
        let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, TitleRole::Ignored)]);
        // The other way round: the cut stands, and the film is given up.
        let argv = ["review", JOB, "--answer", "t00-00801 title=not_wanted", "--yes"];
        let (_, _, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Ignored), (3, the_cut())]);
        // On a job with several titles a title needs its key; on a job with one the word `title` is enough.
        let (code, out, err, requests) =
            review(&["review", JOB, "--answer", "title=not_wanted", "--yes"], &doc, vec![], "", false);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("(this job has several titles: give the title key, as in t00-00801 title)"), "{err}");
        assert_eq!(requests, vec![review_request()]);
        let mut single = subtitles_doc();
        single.titles[0].items.insert(0, title_item(KEY, 2, "feature"));
        single.points.insert(0, titles_point(&[&single.titles[0].items[0]]));
        let argv = ["review", JOB, "--answer", "title=cut Extended Cut", "--yes"];
        let (code, _, err, requests) = review(&argv, &single, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(roles_in(&requests[1]), vec![(2, the_cut())]);
    }

    #[test]
    fn a_cut_name_that_is_empty_or_too_long_is_asked_again() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let too_long = "a".repeat(33);
        let stdin = format!("\nc\n\n{too_long}\nExtended Cut\ny\n");
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out.matches(CUT_NAME_LINE).count(), 3, "{out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        let wanted = vec![(2, lazymkv_core::remembered::TitleRole::Feature), (3, the_cut())];
        assert_eq!(roles_in(&requests[1]), wanted);
        // The input ending at the name asks nothing of the engine.
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\nc\n\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    /// Two titles that each hold a subtitle track 9, as `two_titles_doc` has them, with each title's own question.
    fn two_titles_with_tracks() -> ReviewDoc {
        let mut doc = two_titles_doc();
        let (first, second) = (title_item(KEY, 2, "feature"), title_item(SECOND, 3, "feature"));
        doc.points.insert(0, titles_point(&[&first, &second]));
        doc.titles[0].items.insert(0, first);
        doc.titles[1].items.insert(0, second);
        doc
    }

    #[test]
    fn a_title_marked_not_wanted_is_not_asked_its_tracks() {
        use lazymkv_core::remembered::TitleRole;
        let doc = two_titles_with_tracks();
        let track = review_doc::question(&doc.titles[0].items[1]);
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "n\n\nd\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        // Only the second title's track is asked, under its own heading.
        assert_eq!(out.matches(&track).count(), 1, "{out}");
        assert!(out.contains("Title t01-00802 (files as Made Up (2000) - Extra.mkv):\n"), "{out}");
        assert!(!out.contains("Title t00-00801 (files as"), "{out}");
        let (overrides, labels) = answers_in(&requests[1]);
        assert!(labels.is_empty());
        let roles: Vec<(u32, TitleRole)> =
            overrides.titles.iter().map(|each| (each.title, each.role.clone())).collect();
        assert_eq!(roles, vec![(2, TitleRole::Ignored), (3, TitleRole::Feature)]);
        assert_eq!(overrides.subtitles.len(), 1);
        assert_eq!((overrides.subtitles[0].title, overrides.subtitles[0].stream), (3, 9));
        // The line that gives the answers again follows the document's order: each title, then its track.
        let again = format!("--answer \"{KEY} title=not_wanted\" --answer \"{SECOND} sub 9=drop\" --yes");
        assert!(out.contains(&again), "{out}");
        // Both titles wanted: both tracks are asked, and the titles come first.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\ns\nd\ny\n", true);
        assert_eq!(out.matches(&track).count(), 2, "{out}");
        assert!(out.find("title t01-00802 is:").unwrap() < out.find(&track).unwrap(), "{out}");
    }

    #[test]
    fn enter_at_every_title_question_changes_nothing() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(requests[1], json!({"v": 1, "type": "review_action", "id": 2,
                                       "payload": {"job": JOB, "action": "approve"}}));
        assert!(out.contains("Your answers change nothing: the job would file as it stands.\n"), "{out}");
        // An answer equal to how the title stands is no change either.
        let (_, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\nn\ny\n", true);
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
        // On a filed job nothing is sent.
        let mut filed = doc.clone();
        filed.held = HeldAs::Filed;
        let (code, out, _, requests) = review(&["review", JOB], &filed, vec![], "\n\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    }

    #[test]
    fn input_that_ends_in_a_title_question_sends_nothing() {
        let doc = titles_doc(["feature", "not_wanted"]);
        for stdin in ["", "c\n", "f\n", "n\n", "\n"] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
            assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
            assert_eq!(requests, vec![review_request()], "{stdin:?}");
            assert!(out.ends_with("Nothing was changed.\n"), "{stdin:?}: {out}");
        }
        // A letter the title does not offer is asked again.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "s\n", true);
        assert_eq!(out.matches(&review_doc::question(&doc.titles[0].items[0])).count(), 2, "{out}");
        assert!(out.contains("That is not one of the choices.\n"), "{out}");
    }

    /// A TV job: its titles have no item, and the sheet ends with sentence 4.
    fn tv_doc() -> ReviewDoc {
        let mut doc = doc_of(Vec::new(), Vec::new());
        doc.only_discard = Some(review_doc::ONLY_DISCARD.to_string());
        let mut point = titles_point(&[]);
        point.answerable = false;
        doc.points = vec![point];
        doc
    }

    #[test]
    fn a_tv_job_is_only_asked_whether_to_discard_it() {
        let doc = tv_doc();
        for stdin in ["n\n", "\n", ""] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
            assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
            assert_eq!(requests, vec![review_request()], "{stdin:?}");
            assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
            assert!(out.ends_with(&format!("{DISCARD_LINE}\nNothing was changed.\n")), "{stdin:?}: {out}");
            assert_eq!(out.matches("File it now?").count(), 0, "{out}");
        }
        // A letter that is none of the choices is asked again.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "q\nn\n", true);
        assert_eq!(out.matches(DISCARD_LINE).count(), 2, "{out}");
        assert!(out.contains("That is not one of the choices.\n"), "{out}");
        // `x` goes on to the discard question, which wants the word `discard`.
        let preview = Say::Ok(json!({"bytes": 2_000_000_000u64, "files": 3}));
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![preview, Say::Ok(Value::Null)], "x\ndiscard\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
        assert!(out.contains("Type discard to go on:"), "{out}");
        assert!(out.ends_with(&format!("{DISCARDED_LINE}\n")), "{out}");
        // Anything else at that question sends nothing.
        let preview = Say::Ok(json!({"bytes": 2_000_000_000u64, "files": 3}));
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![preview], "x\nno\n", true);
        assert_eq!((code, kinds(&requests)), (0, vec!["review", "discard_preview"]));
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }

    #[test]
    fn a_tv_job_is_shown_and_not_asked_without_a_terminal_or_on_a_filed_job() {
        let doc = tv_doc();
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "x\n", false);
        assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]));
        assert_eq!(out, format!("{}\n", review_doc::render(&doc)));
        let mut filed = doc.clone();
        filed.held = HeldAs::Filed;
        for interactive in [true, false] {
            let (code, out, _, requests) = review(&["review", JOB], &filed, vec![], "x\n", interactive);
            assert_eq!((code, requests), (0, vec![review_request()]));
            assert_eq!(out, format!("{}\n", review_doc::render(&filed)));
        }
    }

    #[test]
    fn subtitle_lines_stay_off_standard_error_with_a_titles_point_on_the_sheet() {
        let mut doc = two_titles_with_tracks();
        doc.titles[0].items[1].evidence.push(Evidence { kind: "lines".to_string(), text: LINE_ALPHA.to_string() });
        let refused = "the answers do not say what title 3 (t01-00802) is";
        for stdin in ["f\nf\ns\nd\ny\n", "f\nf\ns\nd\n"] {
            let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Error(refused)], stdin, true);
            assert!(out.contains(LINE_ALPHA), "{out}");
            assert!(!err.contains(LINE_ALPHA), "{err}");
            assert_eq!(code, if stdin.ends_with("y\n") { 1 } else { 0 });
        }
    }

    const QUESTION_7: &str = "Which film is this? Type a number from the list, a name to search TMDb for, or \"movie\" \
                              and a TMDb ID.     [Enter = leave it as it is]";
    const TV_ROW: &str = "That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.";

    fn candidate(kind: TmdbKind, id: i64, title: &str, year: Option<i32>) -> IdentityCandidate {
        IdentityCandidate { kind, id, title: title.to_string(), year }
    }

    /// The identity point of the sheet: it is answered by the ID `identity`.
    fn identity_point() -> Point {
        Point {
            kind: PointKind::Identity,
            reasons: vec![ReviewReason::IdentityAmbiguous],
            title_key: None,
            sentence: "Which film: made-up sentence.".to_string(),
            answerable: true,
            items: vec!["identity".to_string()],
        }
    }

    /// A job whose only open point is the identity, with `list` as the sheet's list.
    fn identity_doc(list: Vec<IdentityCandidate>) -> ReviewDoc {
        let mut doc = doc_of(vec![identity_point()], Vec::new());
        doc.identity.searched = !list.is_empty();
        doc.identity.candidates = list;
        doc
    }

    /// The sheet's list of three: a film, a TV show, a film.
    fn three_listed() -> Vec<IdentityCandidate> {
        vec![
            candidate(TmdbKind::Movie, 11, "Made Up One", Some(2001)),
            candidate(TmdbKind::Tv, 22, "Made Up Show", Some(2002)),
            candidate(TmdbKind::Movie, 33, "Made Up Three", None),
        ]
    }

    /// The reply of `identity_search` for `rows`, as (kind, id, title, year).
    fn found(rows: &[(&str, i64, &str, Option<i32>)]) -> Say {
        let results: Vec<Value> =
            rows.iter().map(|(kind, id, title, year)| json!({"kind": kind, "id": id, "title": title, "year": year}))
                .collect();
        Say::Ok(json!({ "results": results }))
    }

    /// The identity an approval's overrides carry.
    fn identity_in(request: &Value) -> Option<TmdbIdentity> {
        answers_in(request).0.identity
    }

    fn the_film(id: i64) -> Option<TmdbIdentity> {
        Some(TmdbIdentity { kind: TmdbKind::Movie, id })
    }

    #[test]
    fn a_number_picks_a_film_of_the_sheets_list() {
        let doc = identity_doc(three_listed());
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "3\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(identity_in(&requests[1]), the_film(33));
        assert_eq!(out.matches(QUESTION_7).count(), 1, "{out}");
        assert!(out.contains("3. film   Made Up Three   TMDb 33\n"), "the sheet shows the list: {out}");
        // The list before the question names the film that was picked, and the line that gives it again has the film
        // form, not the number.
        assert!(out.contains("Your answers:\n  the film: Made Up Three, TMDb 33\n"), "{out}");
        let one_line = format!("lazymkvctl review {JOB} --answer \"identity=movie 33\" --yes");
        assert!(out.contains(&format!("To give these answers again without the questions:\n{one_line}\n")), "{out}");
        assert!(out.ends_with(&format!("{one_line}\n{ACCEPTED}\n")), "{out}");
        // A number outside the list is no choice.
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "0\n4\n1\ny\n", true);
        assert_eq!(code, 0);
        assert_eq!(out.matches(QUESTION_7).count(), 3, "{out}");
        assert_eq!(out.matches("That is not one of the choices.\n").count(), 2, "{out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(identity_in(&requests[1]), the_film(11));
    }

    #[test]
    fn a_typed_name_searches_tmdb_and_a_number_picks_from_its_results() {
        let doc = identity_doc(vec![candidate(TmdbKind::Movie, 11, "Made Up One", Some(2001))]);
        let results = found(&[("movie", 500, "Made Up", Some(2000)), ("tv", 501, "Made Up Show", Some(1999)),
                              ("movie", 502, "Made Up Again", None)]);
        let then = vec![results, Say::Ok(Value::Null)];
        let (code, out, err, requests) = review(&["review", JOB], &doc, then, "made up\n3\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "identity_search", "review_action"]);
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "query": "made up"}));
        // The rows are sentence 3's, numbered from 1, and the question is asked again after them.
        let rows = "1. film   Made Up (2000)   TMDb 500\n2. TV show   Made Up Show (1999)   TMDb 501\n\
                    3. film   Made Up Again   TMDb 502\n";
        assert!(out.contains(&format!("{rows}{QUESTION_7}\n")), "{out}");
        assert_eq!(out.matches(QUESTION_7).count(), 2, "{out}");
        // The number picks from the search, not from the sheet's list (whose number 1 is film 11).
        assert_eq!(identity_in(&requests[1 + 1]), the_film(502));
        // Nothing but the picked film is sent: the search saved nothing.
        let (overrides, labels) = answers_in(&requests[2]);
        assert!(labels.is_empty() && overrides.titles.is_empty() && overrides.audio.is_empty());
        // A second search replaces the list; its number 1 is its own first row.
        let first = found(&[("movie", 1, "First", None)]);
        let then = vec![first, found(&[("movie", 2, "Second", None)]), Say::Ok(Value::Null)];
        let (_, _, _, requests) = review(&["review", JOB], &doc, then, "one\ntwo\n1\ny\n", true);
        assert_eq!(kinds(&requests), ["review", "identity_search", "identity_search", "review_action"]);
        assert_eq!(identity_in(&requests[3]), the_film(2));
    }

    #[test]
    fn only_the_first_ten_results_of_a_search_are_listed_and_picked() {
        let doc = identity_doc(Vec::new());
        let rows: Vec<(&str, i64, &str, Option<i32>)> = (1..=12).map(|id| ("movie", 600 + id, "Row", None)).collect();
        let then = vec![found(&rows), Say::Ok(Value::Null)];
        let (code, out, _, requests) = review(&["review", JOB], &doc, then, "row\n11\n10\ny\n", true);
        assert_eq!(code, 0);
        assert!(out.contains("10. film   Row   TMDb 610\n"), "{out}");
        assert!(!out.contains("11. film"), "{out}");
        assert_eq!(out.matches("That is not one of the choices.\n").count(), 1, "{out}");
        assert_eq!(identity_in(&requests[2]), the_film(610));
    }

    #[test]
    fn movie_and_an_id_is_taken_as_typed() {
        let doc = identity_doc(three_listed());
        for (typed, id) in [("movie 777", 777), ("MOVIE   778", 778), ("  movie 779  ", 779)] {
            let stdin = format!("{typed}\ny\n");
            let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
            assert_eq!(code, 0, "{typed:?}");
            // No search: TMDb is asked about the ID by the engine, when it takes the answer.
            assert_eq!(kinds(&requests), ["review", "review_action"], "{typed:?}");
            assert_eq!(identity_in(&requests[1]), the_film(id), "{typed:?}");
            let one_line = format!("--answer \"identity=movie {id}\" --yes\n");
            assert!(out.contains(&one_line), "{typed:?}: {out}");
            assert!(out.contains(&format!("Your answers:\n  the film: TMDb {id}\n")), "{typed:?}: {out}");
        }
        // "movie" with anything but an ID is a name to search for.
        let then = vec![found(&[]), Say::Ok(Value::Null)];
        let (_, _, _, requests) = review(&["review", JOB], &doc, then, "movie night\nmovie 5\ny\n", true);
        assert_eq!(kinds(&requests), ["review", "identity_search", "review_action"]);
        assert_eq!(requests[1]["payload"]["query"], "movie night");
    }

    #[test]
    fn a_tv_row_cannot_be_chosen() {
        // The sheet's list: its number 2 is a TV show.
        let doc = identity_doc(three_listed());
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "2\n3\ny\n", true);
        assert_eq!(code, 0);
        assert_eq!(out.matches(TV_ROW).count(), 1, "{out}");
        assert_eq!(out.matches(QUESTION_7).count(), 2, "{out}");
        assert!(out.find(TV_ROW).unwrap() < out.rfind(QUESTION_7).unwrap(), "{out}");
        assert_eq!(identity_in(&requests[1]), the_film(33));
        // A search's TV row, too.
        let doc = identity_doc(Vec::new());
        let rows = found(&[("tv", 9, "Made Up Show", Some(2003)), ("movie", 8, "Made Up", None)]);
        let then = vec![rows, Say::Ok(Value::Null)];
        let (_, out, _, requests) = review(&["review", JOB], &doc, then, "made up\n1\n2\ny\n", true);
        assert_eq!(out.matches(TV_ROW).count(), 1, "{out}");
        assert_eq!(identity_in(&requests[2]), the_film(8));
        // The only thing sent for the TV row was the search.
        assert_eq!(kinds(&requests), ["review", "identity_search", "review_action"]);
    }

    #[test]
    fn a_search_with_no_result_and_a_search_tmdb_does_not_answer_ask_again() {
        let doc = identity_doc(Vec::new());
        let then = vec![found(&[]), Say::Error("TMDb did not answer (made-up reason)"), Say::Ok(Value::Null)];
        let stdin = "no such film\nsecond try\nmovie 5\ny\n";
        let (code, out, err, requests) = review(&["review", JOB], &doc, then, stdin, true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "identity_search", "identity_search", "review_action"]);
        let nothing = format!("TMDb found nothing for \"no such film\".\n{QUESTION_7}\n");
        assert!(out.contains(&nothing), "{out}");
        let silent = format!("TMDb did not answer (made-up reason).\n{QUESTION_7}\n");
        assert!(out.contains(&silent), "{out}");
        assert_eq!(out.matches(QUESTION_7).count(), 3, "{out}");
        assert_eq!(identity_in(&requests[3]), the_film(5));
        // A list that was shown before stays the one a number picks from.
        let doc = identity_doc(three_listed());
        let then = vec![found(&[]), Say::Ok(Value::Null)];
        let (_, _, _, requests) = review(&["review", JOB], &doc, then, "zzz\n3\ny\n", true);
        assert_eq!(identity_in(&requests[2]), the_film(33));
        // Any other refusal of the search ends the review with the engine's words.
        let refused = Say::Error("no job made-up-1");
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![refused], "zzz\ny\n", true);
        assert_eq!((code, err.as_str()), (1, "lazymkvctl: no job made-up-1\n"));
        assert_eq!(kinds(&requests), ["review", "identity_search"]);
        assert!(!out.contains(ACCEPTED), "{out}");
    }

    #[test]
    fn enter_leaves_the_identity_as_it_is() {
        let doc = identity_doc(three_listed());
        for stdin in ["\ny\n", "   \ny\n"] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
            assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
            // A line of spaces is no name to search for: nothing is asked of TMDb.
            assert_eq!(kinds(&requests), ["review", "review_action"], "{stdin:?}");
            assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}), "{stdin:?}");
            assert!(out.contains("Your answers change nothing: the job would file as it stands.\n"), "{out}");
        }
        // On a filed job nothing is sent.
        let mut filed = doc.clone();
        filed.held = HeldAs::Filed;
        let (code, out, _, requests) = review(&["review", JOB], &filed, vec![], "\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    }

    #[test]
    fn input_that_ends_in_the_identity_question_sends_nothing() {
        let doc = identity_doc(three_listed());
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "", true);
        assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]));
        assert!(out.ends_with(&format!("{QUESTION_7}\nNothing was changed.\n")), "{out}");
        // Nor after a search: the search is asked, and no answer is sent.
        let then = vec![found(&[("movie", 1, "A", None)])];
        let (code, out, _, requests) = review(&["review", JOB], &doc, then, "a\n", true);
        assert_eq!((code, kinds(&requests)), (0, vec!["review", "identity_search"]));
        assert!(out.ends_with(&format!("{QUESTION_7}\nNothing was changed.\n")), "{out}");
    }

    #[test]
    fn the_identity_is_asked_before_the_titles_and_the_tracks() {
        let mut doc = subtitles_doc();
        let title = title_item(KEY, 2, "feature");
        let titles = titles_point(&[&title]);
        doc.points.splice(0..0, [identity_point(), titles]);
        doc.titles[0].items.insert(0, title);
        doc.identity.candidates = three_listed();
        let then = vec![Say::Ok(Value::Null)];
        let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\n\ns\nc\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
        let (overrides, _) = answers_in(&requests[1]);
        assert_eq!(overrides.identity, the_film(33));
        assert_eq!(overrides.subtitles.len(), 2);
        let title_at = out.find(&review_doc::question(&doc.titles[0].items[0])).unwrap();
        let track_at = out.find(&review_doc::question(&doc.titles[0].items[1])).unwrap();
        let identity_at = out.find(QUESTION_7).unwrap();
        assert!(identity_at < title_at && title_at < track_at, "{out}");
        assert_eq!(out.matches(QUESTION_7).count(), 1, "{out}");
        // The line that gives the answers again names the identity first.
        let again = format!(
            "--answer \"identity=movie 33\" --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes"
        );
        assert!(out.contains(&again), "{out}");
        // A filed job is asked the identity too, and refinalises with it.
        let mut filed = doc.clone();
        filed.held = HeldAs::Filed;
        let then = vec![Say::Ok(Value::Null)];
        let (code, out, _, requests) = review(&["review", JOB], &filed, then, "movie 44\n\n\n\ny\n", true);
        assert_eq!(code, 0);
        let title_question = review_doc::question(&filed.titles[0].items[0]);
        assert!(out.find(QUESTION_7).unwrap() < out.find(&title_question).unwrap(), "{out}");
        assert_eq!(answers_in_action(&requests[1], "refinalise").0.identity, the_film(44));
        // A job whose sheet has no identity point asks no identity.
        let (_, out, _, _) = review(&["review", JOB], &subtitles_doc(), vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
        assert!(!out.contains("Which film is this?"), "{out}");
    }

    #[test]
    fn the_one_line_form_takes_an_identity() {
        let doc = identity_doc(three_listed());
        let (_, _, _, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "3\ny\n", true);
        for word in ["movie 33", "3"] {
            let given = format!("identity={word}");
            let argv = ["review", JOB, "--answer", &given, "--yes"];
            let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
            assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{ACCEPTED}\n").as_str()), "{word}");
            assert_eq!(requests[1], guided[1], "{word}");
        }
        // Without --yes the answer is shown and nothing is sent.
        let argv = ["review", JOB, "--answer", "identity=movie 33"];
        let (code, out, _, requests) = review(&argv, &doc, vec![], "", false);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.contains("--answer \"identity=movie 33\" --yes"), "{out}");
        // A TV row and a number off the list are refused before anything is sent, on a job with several titles too.
        let mut two = titles_doc(["feature", "feature"]);
        two.identity.candidates = three_listed();
        let refusals = [("2", "lazymkv cannot file a TV show yet"), ("9", "9 is not a number of the list (it has 3)")];
        for (word, refusal) in refusals {
            let given = format!("identity={word}");
            let argv = ["review", JOB, "--answer", &given, "--yes"];
            let (code, out, err, requests) = review(&argv, &two, vec![], "", false);
            assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]), "{word}");
            assert!(err.contains(refusal) && !err.contains("several titles"), "{word}: {err}");
        }
    }

    #[test]
    fn a_refusal_of_the_engine_is_printed_and_exits_1() {
        let doc = identity_doc(three_listed());
        for refused in [
            "TMDb did not answer (made-up reason), so movie 33 could not be checked; nothing was changed",
            "TMDb has no movie 33; nothing was changed",
        ] {
            let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Error(refused)], "3\ny\n", true);
            assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
            assert_eq!(kinds(&requests), ["review", "review_action"]);
            assert_eq!(identity_in(&requests[1]), the_film(33));
            assert!(out.contains(QUESTION_7) && !out.contains(ACCEPTED), "{out}");
        }
    }

    #[test]
    fn help_and_the_command_table_name_review() {
        let (_, connector) = MemoryIpc::new();
        let (code, out, _) = call(&["--help"], &connector, "", false);
        assert_eq!(code, 0);
        assert!(out.contains("\n  review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]\n"), "{out}");
    }

    const NO_PLAIN_LINE: &str =
        "These answers hold characters a shell may change, so no line to repeat them is printed.";

    /// The words of a printed command line, split as a shell splits plain words and double-quoted ones.
    fn shell_words(line: &str) -> Vec<String> {
        let (mut words, mut word, mut quoted, mut started) = (Vec::new(), String::new(), false, false);
        for c in line.chars() {
            match c {
                '"' => (quoted, started) = (!quoted, true),
                ' ' if !quoted => {
                    if started {
                        words.push(std::mem::take(&mut word));
                    }
                    started = false;
                }
                _ => (word, started) = (word + &c.to_string(), true),
            }
        }
        if started {
            words.push(word);
        }
        words
    }

    #[test]
    fn an_answer_is_split_at_its_first_equals_sign() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let argv = ["review", JOB, "--answer", "t01-00802 title=cut Cut=2", "--yes"];
        let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""));
        let cut = lazymkv_core::remembered::TitleRole::Cut { edition: "Cut=2".to_string() };
        assert_eq!(roles_in(&requests[1]), vec![(2, lazymkv_core::remembered::TitleRole::Feature), (3, cut)]);
    }

    #[test]
    fn answers_a_shell_may_change_get_no_line_to_repeat_them() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\nc\n$5 Cut\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains(&format!("{NO_PLAIN_LINE}\n{ACCEPTED}\n")), "{out}");
        assert!(!out.contains("--answer") && !out.contains("To give these answers again"), "{out}");
        let cut = lazymkv_core::remembered::TitleRole::Cut { edition: "$5 Cut".to_string() };
        assert_eq!(roles_in(&requests[1]), vec![(2, lazymkv_core::remembered::TitleRole::Feature), (3, cut)]);
        // The preview of --answer without --yes prints no line either.
        let argv = ["review", JOB, "--answer", "t01-00802 title=cut $5 Cut"];
        let (code, out, _, requests) = review(&argv, &doc, vec![], "", false);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert_eq!(out, format!("Nothing was sent. To send these answers, add --yes.\n{NO_PLAIN_LINE}\n"));
    }

    #[test]
    fn a_printed_plain_line_split_by_a_shell_sends_the_guided_request() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let stdin = "f\nc\nCut (2), Part-1 + 2 = 3.5_b\ny\n";
        let (_, out, _, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        let heading = "To give these answers again without the questions:\n";
        let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
        let words = shell_words(line);
        assert_eq!(words[..2], ["lazymkvctl", "review"], "{line}");
        let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""), "{line}");
        assert_eq!(requests[1], guided[1]);
    }

    /// Two titles that both stand as the film, so both are filed at one path.
    fn rivals_doc() -> ReviewDoc {
        titles_doc(["feature", "feature"])
    }

    #[test]
    fn titles_left_as_they_stand_at_one_path_are_said_before_and_after_filing() {
        let before = format!(
            "Not answered: which title is the film. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n"
        );
        let held = "Accepted. The job will be held again until which title is the film is answered.\n";
        let (code, out, err, requests) =
            review(&["review", JOB], &rivals_doc(), vec![Say::Ok(Value::Null)], "\n\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert!(out.contains(&before), "{out}");
        assert!(out.ends_with(held) && !out.contains(ACCEPTED), "{out}");
        // The film and a named cut: nothing is left unanswered.
        let (_, out, _, _) =
            review(&["review", JOB], &rivals_doc(), vec![Say::Ok(Value::Null)], "f\nc\nExtended Cut\ny\n", true);
        assert!(!out.contains("Not answered") && !out.contains("held again"), "{out}");
        assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    }

    #[test]
    fn an_open_identity_left_as_it_is_without_a_final_path_is_said_before_and_after_filing() {
        let mut doc = identity_doc(three_listed());
        doc.titles[0].final_path = None;
        let before =
            format!("Not answered: which film this is. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n");
        let held = "Accepted. The job will be held again until which film this is is answered.\n";
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains(&before), "{out}");
        assert!(out.ends_with(held), "{out}");
        // A film picked: nothing is left unanswered.
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "1\ny\n", true);
        assert!(!out.contains("Not answered") && out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    }

    #[test]
    fn a_number_off_the_list_says_how_to_search_for_a_name_that_is_a_number() {
        let doc = identity_doc(three_listed());
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "1917\n1\ny\n", true);
        assert_eq!(code, 0);
        let said = "That is not one of the choices.\nTo search TMDb for a name that is a number, add a word to it, or \
                    type \"movie\" and its TMDb ID.\n";
        assert!(out.contains(&format!("{said}{QUESTION_7}\n")), "{out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(identity_in(&requests[1]), the_film(11));
    }

    #[test]
    fn the_rows_of_a_search_are_cores_identity_rows() {
        let doc = identity_doc(Vec::new());
        let rows = [("movie", 500, "Made Up", Some(2000)), ("tv", 501, "Made Up Show", None)];
        let (_, out, _, _) = review(&["review", JOB], &doc, vec![found(&rows)], "made up\n", true);
        let row = |at: usize, (kind, id, title, year): (&str, i64, &str, Option<i32>)| {
            let kind = if kind == "movie" { TmdbKind::Movie } else { TmdbKind::Tv };
            review_doc::identity_row(at, &candidate(kind, id, title, year))
        };
        let printed = format!("{}\n{}\n{QUESTION_7}\n", row(1, rows[0]), row(2, rows[1]));
        assert!(out.contains(&printed), "{out}");
    }

    #[test]
    fn a_cut_name_of_path_characters_only_is_asked_again() {
        let doc = titles_doc(["feature", "not_wanted"]);
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\nc\n///\nExtended Cut\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out.matches(CUT_NAME_LINE).count(), 2, "{out}");
        assert_eq!(roles_in(&requests[1]), vec![(2, lazymkv_core::remembered::TitleRole::Feature), (3, the_cut())]);
        // Nothing is sent while the name is only path characters.
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\nc\n///\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert!(out.ends_with(&format!("{CUT_NAME_LINE}\n{CUT_NAME_LINE}\nNothing was changed.\n")), "{out}");
    }

    #[test]
    fn a_tv_plans_identity_is_not_asked_with_all() {
        let mut doc = identity_doc(three_listed());
        doc.tv = true;
        doc.points[0].answerable = false;
        doc.points[0].reasons.clear();
        let argv = ["review", JOB, "--all"];
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "y\n", true);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(!out.contains("Which film is this?"), "{out}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
    }
}
