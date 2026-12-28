//! `lazymkvctl keep` (the what-to-keep design, parts 7 and 8): says back what is kept, asks the questions about it at a
//! terminal, and sets single answers. The texts of the questions and of what is said back are `core::keep`'s. The
//! answers are read from the snapshot every connection starts with, and changed by one `settings_set` that names the
//! changed keys alone. The engine sets `asked` itself.

use std::io::{BufRead, BufReader, Read, Write};

use lazymkv_core::keep::{questions, say_back, FirstSubtitles, Keep, Key, Language, Offer, Page, Question, INTRO};
use lazymkv_core::lang::{language_name, LANGUAGE_NAMES};
use lazymkv_core::settings::Settings;
use lazymkv_dev::Args;
use lazymkv_platform::IpcConnector;
use serde_json::{json, Map, Value};

use crate::engine_cmds::{print_json, print_problem, unrecognized, ENGINE_COMMANDS};
use crate::peer::{Failure, Peer};
use crate::review_cmd::{NOTHING_CHANGED, UNREADABLE_REPLY};
use crate::{argument_error, Env};

#[cfg(test)]
mod tests;

/// The longest line that is printed, in columns.
const WIDTH: usize = 100;

/// The argument error of `keep ask` without a terminal.
const NO_TERMINAL: &str = "keep ask asks its questions at a terminal; use keep set KEY=VALUE";
/// The argument error of `--all` anywhere else.
const ALL_WITHOUT_ASK: &str = "argument --all: only with ask";
/// The message of exit 1 for an engine whose settings have no group of answers: a build from before the questions.
const OLDER_ENGINE: &str =
    "lazymkvctl: the engine is older than this lazymkvctl and has no questions on what to keep";
/// The key of the problem that the engine names when its settings file does not read. It then sends defaults in place
/// of the user's answers and refuses every `settings_set` (KP3-E27).
const SETTINGS_FILE: &str = "settings.json";

const NOT_ANSWERED: &str = "Not answered yet:";
const NO_NEW_DISC: &str = "No new disc is started until they are answered: lazymkvctl keep ask";
const EVERY_ANSWERED: &str = "Every question is answered. To go through them again: lazymkvctl keep ask --all";
const ANY_LANGUAGE: &str = "Any language: type its name or its code. ? lists them.";
const NOT_AN_ANSWER: &str = "That is none of the answers.";
const SAVE: &str = "Save these answers? y saves them, anything else changes nothing:";
const SAVED: &str = "Saved. They count from the next disc.";

/// What the words after `keep` ask for.
enum Form {
    /// `keep`, and `keep --json`.
    Say { json: bool },
    /// `keep ask`, and with `all` every question again.
    Ask { all: bool },
    /// `keep set`: the named keys, each with its value as the settings store it.
    Set(Map<String, Value>),
}

/// The words after `keep` read as a `Form`; Err is the argument error's text.
fn form(words: &[String]) -> Result<Form, String> {
    let mut args = Args::new(words, &["--json", "--all"]);
    let (json, all) = (args.switch("--json"), args.switch("--all"));
    let left = args.positionals()?;
    match left.split_first() {
        None if all => Err(ALL_WITHOUT_ASK.to_string()),
        None => Ok(Form::Say { json }),
        Some((action, _)) if action != "ask" && action != "set" => {
            Err(format!("invalid choice: '{action}' (choose from 'ask', 'set')"))
        }
        Some((action, _)) if json => Err(format!("argument --json: not allowed with {action}")),
        Some((action, rest)) if action == "ask" => unrecognized(rest).map(|()| Form::Ask { all }),
        Some(_) if all => Err(ALL_WITHOUT_ASK.to_string()),
        Some((_, rest)) => named_answers(rest).map(Form::Set),
    }
}

/// The answers of `keep set`'s words. Err for a word that is no KEY=VALUE, a key that is none, and a value that the key
/// cannot have, whatever the other answers are.
fn named_answers(words: &[String]) -> Result<Map<String, Value>, String> {
    if words.is_empty() {
        return Err("the following arguments are required: KEY=VALUE".to_string());
    }
    let mut keep = Keep::default();
    let mut keys = Vec::new();
    for word in words {
        let (name, value) = word.split_once('=').ok_or_else(|| format!("keep set takes KEY=VALUE, not \"{word}\""))?;
        let key = Key::ALL.into_iter().find(|key| key.as_str() == name).ok_or_else(|| {
            let names = Key::ALL.map(|key| format!("'{}'", key.as_str()));
            format!("invalid choice: '{name}' (choose from {})", names.join(", "))
        })?;
        let faults = faults(key, value);
        if !faults.is_empty() {
            return Err(faults.join(" "));
        }
        keep.set(key, Some(value))?;
        keys.push(key);
    }
    Ok(stored(&keep, &keys))
}

/// Why `value` cannot be the answer to `key`, whatever the other answers are: a word that is none of the key's, no
/// language, or a language that nobody knows. What only the other answers do not allow is not said here.
fn faults(key: Key, value: &str) -> Vec<String> {
    let mut alone = Keep::default();
    match alone.set(key, Some(value)) {
        Ok(()) => alone.problems(),
        Err(message) => vec![message],
    }
}

/// These keys with their values as the settings store them, null for one that is open.
fn stored(keep: &Keep, keys: &[Key]) -> Map<String, Value> {
    let group = json!(keep);
    keys.iter().map(|key| (key.as_str().to_string(), group[key.as_str()].clone())).collect()
}

/// `lazymkvctl keep [--json] | keep ask [--all] | keep set KEY=VALUE ...` (`argv[0]` is `keep`). Exits 0; 1 when the
/// engine refused, cannot read its settings file or is older than the questions; 2 for an argument error, `keep ask`
/// without a terminal included; 4 when no engine answered or it closed the connection.
pub(crate) fn run(argv: &[String], env: Env) -> i32 {
    let Env { connector, stdin, out, err, interactive, .. } = env;
    let form = match form(&argv[1..]) {
        Ok(Form::Ask { .. }) if !interactive => return argument_error(err, "keep", NO_TERMINAL),
        Ok(form) => form,
        Err(message) => {
            let named = ENGINE_COMMANDS.iter().find(|(command, _)| *command == "keep");
            let synopsis = named.map_or("keep", |(_, text)| text);
            let _ = writeln!(err, "usage: lazymkvctl {synopsis}");
            return argument_error(err, "keep", &message);
        }
    };
    let mut peer = match Peer::connect(connector) {
        Ok(peer) => peer,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 4;
        }
    };
    let snapshot = match peer.snapshot() {
        Ok(snapshot) => snapshot,
        Err(failure) => return failure.report(err),
    };
    if let Some(unreadable) = snapshot.problems.iter().find(|problem| problem.key == SETTINGS_FILE) {
        print_problem(err, unreadable);
        return 1;
    }
    let days = snapshot.settings.retention_days;
    let Some(keep) = snapshot.settings.keep else {
        let _ = writeln!(err, "{OLDER_ENGINE}");
        return 1;
    };
    match form {
        Form::Say { json: true } => {
            let says = keep.answers().map(|answers| say_back(&answers, days)).unwrap_or_default();
            print_json(out, &json!({"keep": keep, "open": keep.open(), "says": says}));
            0
        }
        Form::Say { json: false } => {
            say(out, &keep, days);
            0
        }
        Form::Set(changes) => match save(&mut peer, changes) {
            Ok((keep, days)) => {
                say(out, &keep, days);
                0
            }
            Err(failure) => failure.report(err),
        },
        Form::Ask { all } => {
            // The engine drops a client that does not read its pushes for some minutes, as the questions may take, so
            // the answers are saved over a connection of their own.
            drop(peer);
            Asking { input: BufReader::new(stdin), out, days }.run(keep, all, connector, err)
        }
    }
}

/// Sends `changes` to the answers as one `settings_set`; gives the answers and `retention_days` that then stand.
fn save(peer: &mut Peer, changes: Map<String, Value>) -> Result<(Keep, u32), Failure> {
    let settings = peer.ask("settings_set", json!({"keep": changes}))?;
    let settings = serde_json::from_value::<Settings>(settings).ok();
    let saved = settings.and_then(|settings| Some((settings.keep?, settings.retention_days)));
    saved.ok_or_else(|| Failure::Gone(format!("lazymkvctl: {UNREADABLE_REPLY}")))
}

/// What `keep` prints: the answers said back, a blank line between the paragraphs, or in their place the questions that
/// are still open.
fn say(out: &mut dyn Write, keep: &Keep, days: u32) {
    match keep.answers() {
        Ok(answers) => {
            for (at, paragraph) in say_back(&answers, days).iter().enumerate() {
                if at > 0 {
                    let _ = writeln!(out);
                }
                print_wrapped(out, paragraph);
            }
        }
        Err(open) => {
            let _ = writeln!(out, "{NOT_ANSWERED}");
            for question in questions().iter().filter(|question| open.contains(&question.key)) {
                print_columns(out, "  ", 4, question.text);
            }
            let _ = writeln!(out, "\n{NO_NEW_DISC}");
        }
    }
}

/// One line under a question.
enum Choice {
    /// An answer, which gets a letter: the word `Keep::set` takes, its label, and what it gives.
    Answer { value: String, label: String, gives: &'static str },
    /// `ANY_LANGUAGE`: the name or the code of a language is an answer too.
    AnyLanguage,
}

/// The lines under `question` in the design's order, with the languages that the answers of `keep` leave. "own" is
/// offered only where it can be kept (KP3-E3).
fn choices(question: &Question, keep: &Keep) -> Vec<Choice> {
    let kept = keep.kept_languages(question.key);
    let mut choices = Vec::new();
    for offer in question.offers {
        match (*offer, kept) {
            (Offer::Answer { value: "own", .. }, Some(kept)) if !kept.contains(&Language::Own) => {}
            (Offer::Answer { value, label, gives }, _) => {
                choices.push(Choice::Answer { value: value.to_string(), label: label.to_string(), gives });
            }
            (Offer::AnyLanguage, _) | (Offer::KeptLanguages, None) => choices.push(Choice::AnyLanguage),
            (Offer::KeptLanguages, Some(kept)) => choices.extend(kept.iter().filter_map(|language| match language {
                Language::Own => None,
                Language::Code(code) => {
                    let label = format!("{}.", language_name(code).unwrap_or(code));
                    Some(Choice::Answer { value: code.clone(), label, gives: "" })
                }
            })),
        }
    }
    choices
}

/// The values of the answers among `choices`, each with its letter.
fn lettered(choices: &[Choice]) -> Vec<(String, &str)> {
    let values = choices.iter().filter_map(|choice| match choice {
        Choice::Answer { value, .. } => Some(value.as_str()),
        Choice::AnyLanguage => None,
    });
    values.enumerate().map(|(at, value)| (letter(at), value)).collect()
}

/// "a" to "z", then "aa", "ab" and on.
fn letter(at: usize) -> String {
    let last = char::from(b'a' + (at % 26) as u8);
    match at / 26 {
        0 => last.to_string(),
        before => format!("{}{last}", letter(before - 1)),
    }
}

/// Whether the name or the code of any language is an answer.
fn any_language(choices: &[Choice]) -> bool {
    choices.iter().any(|choice| matches!(choice, Choice::AnyLanguage))
}

/// The line that asks for an answer. `answered` is whether an earlier one stands.
fn prompt(question: &Question, choices: &[Choice], answered: bool) -> String {
    let leave = if answered { "leave it as it is" } else { "leave this open" };
    if question.several {
        return format!("One or more, with commas between them, or Enter to {leave}:");
    }
    let mut offered: Vec<String> = lettered(choices).into_iter().map(|(letter, _)| letter).collect();
    if any_language(choices) {
        offered.push("any language".to_string());
    }
    let last = offered.pop().unwrap_or_default();
    let offered = if offered.is_empty() { last } else { format!("{} or {last}", offered.join(", ")) };
    format!("{offered}, or Enter to {leave}:")
}

/// The answer that `typed` gives, as the text that `Keep::set` takes; Err is what to say before asking again. A letter
/// is taken in any case. "every" and "none" stand alone.
fn typed_answer(question: &Question, choices: &[Choice], typed: &str) -> Result<String, Vec<String>> {
    let none = || vec![NOT_AN_ANSWER.to_string()];
    let words: Vec<&str> = match question.several {
        true => typed.split(',').map(str::trim).filter(|word| !word.is_empty()).collect(),
        false => vec![typed],
    };
    let lettered = lettered(choices);
    let mut values = Vec::new();
    for word in words {
        match lettered.iter().find(|(letter, _)| letter.eq_ignore_ascii_case(word)) {
            Some((_, value)) => values.push(*value),
            // One letter alone is no code of a language, so it is a wrong letter.
            None if any_language(choices) && word.chars().count() > 1 => values.push(word),
            None => return Err(none()),
        }
    }
    if values.is_empty() || (values.len() > 1 && values.iter().any(|value| ["every", "none"].contains(value))) {
        return Err(none());
    }
    let answer = values.join(",");
    let faults = faults(question.key, &answer);
    if faults.is_empty() {
        Ok(answer)
    } else {
        Err(faults)
    }
}

/// The answer to `question` that `keep` holds, in the question's own words; None while it is open.
fn answer_so_far(question: &Question, keep: &Keep) -> Option<String> {
    let label = |value: &str| {
        let own = question.offers.iter().find_map(|offer| match offer {
            Offer::Answer { value: offered, label, .. } if *offered == value => Some(label.trim_end_matches('.')),
            _ => None,
        });
        own.or_else(|| language_name(value)).unwrap_or(value).to_string()
    };
    let labels: Vec<String> = keep.value(question.key)?.split(',').map(label).collect();
    Some(format!("{}.", labels.join(", ")))
}

/// Whether the answers on the languages still allow what `keep` holds for `key`, a question that is shown.
fn still_possible(keep: &Keep, key: Key) -> bool {
    let first = match (key, &keep.first_language, &keep.first_subtitles) {
        (Key::FirstLanguage, Some(first), _) => first,
        (Key::FirstSubtitles, _, Some(FirstSubtitles::Language(first))) => first,
        _ => return true,
    };
    keep.kept_languages(key).is_none_or(|kept| kept.contains(first))
}

/// The input ended before the last question was answered.
struct Ended;

/// `keep ask`: the user's terminal, and `retention_days`, which the pages name.
struct Asking<'a> {
    input: BufReader<&'a mut dyn Read>,
    out: &'a mut dyn Write,
    days: u32,
}

impl Asking<'_> {
    /// Asks, says the answers back, and saves what changed when the user says so; returns the exit code.
    fn run(mut self, before: Keep, all: bool, connector: Option<&dyn IpcConnector>, err: &mut dyn Write) -> i32 {
        let mut keep = before.clone();
        match self.ask_each(&mut keep, all) {
            Ok(true) => {}
            Ok(false) => {
                let _ = writeln!(self.out, "{EVERY_ANSWERED}");
                return 0;
            }
            Err(Ended) => return self.nothing_changed(),
        }
        let _ = writeln!(self.out);
        say(self.out, &keep, self.days);
        let _ = writeln!(self.out);
        let changed: Vec<Key> = Key::ALL.into_iter().filter(|key| keep.value(*key) != before.value(*key)).collect();
        if changed.is_empty() {
            return self.nothing_changed();
        }
        let _ = writeln!(self.out, "{SAVE}");
        match self.read_line() {
            Ok(typed) if ["y", "yes"].contains(&typed.to_lowercase().as_str()) => {}
            _ => return self.nothing_changed(),
        }
        let mut peer = match Peer::connect(connector) {
            Ok(peer) => peer,
            Err(message) => {
                let _ = writeln!(err, "{message}");
                return 4;
            }
        };
        match save(&mut peer, stored(&keep, &changed)) {
            Ok(_) => {
                let _ = writeln!(self.out, "{SAVED}");
                0
            }
            Err(failure) => failure.report(err),
        }
    }

    /// Asks each open question, with `all` each one that is shown, and puts the answers into `keep`. Which those are is
    /// worked out again before each question; an answer hides, shows or takes back only questions that come after it.
    /// False when there was nothing to ask.
    fn ask_each(&mut self, keep: &mut Keep, all: bool) -> Result<bool, Ended> {
        let mut page: Option<Page> = None;
        for question in questions() {
            let shown = keep.shown();
            if shown.contains(&question.key) && !still_possible(keep, question.key) {
                // Taking an answer back is never refused.
                let _ = keep.set(question.key, None);
            }
            let asked = if all { shown.clone() } else { keep.open() };
            if !asked.contains(&question.key) {
                continue;
            }
            if page.is_none() {
                let _ = writeln!(self.out, "{}", INTRO.join("\n"));
            }
            self.print_heading(question, &shown, page != Some(question.page));
            page = Some(question.page);
            if let Some(answer) = self.ask(question, keep)? {
                // `typed_answer` took it, so it is one the key can have.
                let _ = keep.set(question.key, Some(&answer));
            }
        }
        Ok(page.is_some())
    }

    /// The page's name with the question's place among those `shown` on it, and for the first one asked there what the
    /// page says above its questions.
    fn print_heading(&mut self, question: &Question, shown: &[Key], first: bool) {
        let on_page = questions().iter().filter(|one| one.page == question.page && shown.contains(&one.key));
        let on_page: Vec<Key> = on_page.map(|one| one.key).collect();
        let place = on_page.iter().position(|key| *key == question.key).map_or(0, |at| at + 1);
        let _ = writeln!(self.out, "\n{}, {place} of {}\n", question.page.title(), on_page.len());
        let lines = if first { question.page.lines(self.days) } else { Vec::new() };
        for line in &lines {
            print_wrapped(self.out, line);
        }
        if !lines.is_empty() {
            let _ = writeln!(self.out);
        }
    }

    /// Draws `question` as the design's part 8 does, with no mark on any answer, and reads until an answer is typed, or
    /// Enter, which gives None.
    fn ask(&mut self, question: &Question, keep: &Keep) -> Result<Option<String>, Ended> {
        let choices = choices(question, keep);
        print_wrapped(self.out, question.text);
        if let Some(detail) = question.detail {
            print_wrapped(self.out, detail);
        }
        let _ = writeln!(self.out);
        self.print_choices(&choices);
        let _ = writeln!(self.out);
        let so_far = answer_so_far(question, keep);
        if let Some(answer) = &so_far {
            print_wrapped(self.out, &format!("Your answer so far: {answer}"));
        }
        loop {
            print_wrapped(self.out, &prompt(question, &choices, so_far.is_some()));
            let typed = self.read_line()?;
            if typed.is_empty() {
                return Ok(None);
            }
            if typed == "?" && any_language(&choices) {
                self.print_languages();
                continue;
            }
            match typed_answer(question, &choices, &typed) {
                Ok(answer) => return Ok(Some(answer)),
                Err(sentences) => sentences.iter().for_each(|sentence| print_wrapped(self.out, sentence)),
            }
        }
    }

    /// Each answer with its letter and its label, and what it gives in a column of its own.
    fn print_choices(&mut self, choices: &[Choice]) {
        let labels = choices.iter().map(|choice| match choice {
            Choice::Answer { label, .. } => label.chars().count(),
            Choice::AnyLanguage => 0,
        });
        let widest = labels.max().unwrap_or_default();
        let mut letters = lettered(choices).into_iter().map(|(letter, _)| letter);
        for choice in choices {
            match choice {
                Choice::Answer { label, gives, .. } => {
                    let letter = letters.next().unwrap_or_default();
                    print_columns(self.out, &format!("  {letter}  {label:widest$}  "), widest + 7, gives);
                }
                Choice::AnyLanguage => print_columns(self.out, "     ", 5, ANY_LANGUAGE),
            }
        }
    }

    /// Every language that can be typed, by name, each with its code.
    fn print_languages(&mut self) {
        let named = LANGUAGE_NAMES.iter().map(|(code, name)| format!("{name} ({code})"));
        let mut languages: Vec<String> = named.collect();
        languages.sort();
        print_wrapped(self.out, &languages.join(", "));
    }

    /// One line of the user's input without the space around it, after what was printed is on the screen; Err when the
    /// input ended or cannot be read.
    fn read_line(&mut self) -> Result<String, Ended> {
        let _ = self.out.flush();
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => Err(Ended),
            Ok(_) => Ok(line.trim().to_string()),
        }
    }

    fn nothing_changed(&mut self) -> i32 {
        let _ = writeln!(self.out, "{NOTHING_CHANGED}");
        0
    }
}

/// `text` in lines of at most `WIDTH` columns.
fn print_wrapped(out: &mut dyn Write, text: &str) {
    print_columns(out, "", 0, text);
}

/// `start`, then `text` in lines of at most `WIDTH` columns, each further line `indent` columns in. A line never ends
/// in a space, and a word that is longer than a line stands alone on one.
fn print_columns(out: &mut dyn Write, start: &str, indent: usize, text: &str) {
    let mut line = start.to_string();
    let mut empty = true;
    for word in text.split_whitespace() {
        if !empty && line.chars().count() + 1 + word.chars().count() > WIDTH {
            let _ = writeln!(out, "{line}");
            line = " ".repeat(indent);
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(word);
        empty = false;
    }
    let _ = writeln!(out, "{}", line.trim_end());
}
