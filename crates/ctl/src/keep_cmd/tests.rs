use crate::{run, Env};
use lazymkv_core::ipc::{
    error_line, parse_request, push_line, reply_error, reply_ok, EngineInfo, Overview, Push, Request, SelfTest,
    Snapshot,
};
use lazymkv_core::keep::{questions, say_back, todays_answers, Keep, Key, Scope, INTRO};
use lazymkv_core::settings::{ChangeRefused, Settings, SettingsProblem};
use lazymkv_core::testsupport::Scratch;
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::fakes::{MemoryConnector, MemoryIpc};
use lazymkv_platform::{ConnectError, IpcConnector, IpcStream, IpcTransport};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::thread::{self, JoinHandle};

const PUSH: &str = r#"{"v":1,"type":"job_update","id":null,"payload":{"id":"made-up-1"}}"#;
const USAGE: &str = "usage: lazymkvctl keep [--json] | keep ask [--all] | keep set \"KEY=VALUE\" ... (\"KEY=\" opens \
                     the question again)\n";
const CLOSED: &str = "lazymkvctl: the engine closed the connection before replying\n";
const NOT_AN_ANSWER: &str = "That is none of the answers.\n";
const SAVE: &str = "Save these answers? y saves them, anything else changes nothing:\n";
const SAVED: &str = "Saved. They count for every disc that starts from now on.\n";
const NOTHING_CHANGED: &str = "Nothing was changed.\n";
const TO_ANSWER: &str = "No new disc is started until they are answered. To answer them: lazymkvctl keep ask";
const NOT_KNOWN: &str = "It is not known whether the answers were saved. lazymkvctl keep says what is saved.\n";
const LEAVE_OPEN: &str = "a or b, or Enter to leave this open:\n";
const SEVERAL: &str = "One or more, with commas between them, or Enter to leave this open:\n";
const COMMENTARIES: &str = "\
Sound, 3 of 4

Some discs have a track on which the makers talk over the movie. What should happen to it?

  a  Keep it.       You get it as a further sound track, if it is in one of your languages.
  b  Leave it out.  The file is without it. Where lazymkv is not sure what a track is, the track
                    stays in or lazymkv asks you.

";

/// Today's answers with some of them changed, None for one taken back.
fn todays_with(changes: &[(Key, Option<&str>)]) -> Keep {
    let mut keep = todays_answers();
    for (key, value) in changes {
        keep.set(*key, *value).unwrap();
    }
    keep
}

/// The settings of an installation that is set up, with these answers.
fn settings_with(keep: Keep) -> Settings {
    Settings { keep: Some(keep), setup_done: Some(true), ..Settings::default() }
}

/// The payload of the snapshot an engine with `settings` sends.
fn snapshot_of(settings: Settings, problems: Vec<SettingsProblem>) -> Value {
    let keep_open = settings.keep.clone().unwrap_or_default().open();
    let keep_news = settings.keep.as_ref().and_then(Keep::news).map(|news| news.text().to_string());
    let overview = Overview {
        settings,
        problems,
        secrets: BTreeMap::new(),
        selftest: SelfTest::default(),
        keep_open,
        keep_news,
        discs_waiting: Vec::new(),
        engine: EngineInfo::default(),
        drives: Vec::new(),
        new_version: None,
    };
    let snapshot = Snapshot { jobs: Vec::new(), overview };
    let line: Value = serde_json::from_str(&push_line(&Push::Snapshot(snapshot), None)).unwrap();
    line["payload"].clone()
}

/// What the scripted engine does after its snapshot.
#[derive(Clone, Copy)]
enum Then {
    /// Answers each `settings_set` as the engine does, with the push of a job before it, which the client must skip.
    Answers,
    /// Reads the first request, then closes the connection without a reply.
    HangsUp,
    /// Closes the first connection after the snapshot, as the engine does with a client that does not read its pushes,
    /// and answers on every later one.
    DropsTheFirst,
    /// Answers each request with an `ok` that holds no settings.
    AnswersNothing,
    /// Answers as `Answers` does, and changes its snapshot once, before the second connection.
    Later(fn(&mut Value)),
}

/// Accepts every connection, and starts each with the push of a job and `snapshot`. Returns every request it read.
fn peer(ipc: MemoryIpc, mut snapshot: Value, then: Then) -> JoinHandle<Vec<Value>> {
    thread::spawn(move || {
        let mut settings: Settings = serde_json::from_value(snapshot["settings"].clone()).unwrap();
        let mut requests = Vec::new();
        let mut connections = 0;
        while let Ok(IpcStream { mut reader, mut writer }) = ipc.accept() {
            connections += 1;
            if let (Then::Later(change), 2) = (then, connections) {
                change(&mut snapshot);
                settings = serde_json::from_value(snapshot["settings"].clone()).unwrap();
            }
            // A client that has read all it wants may be gone, so a write that fails is no fault here.
            let pushed = json!({"v": 1, "type": "snapshot", "id": null, "payload": snapshot});
            let _ = writeln!(writer, "{PUSH}\n{pushed}");
            if matches!(then, Then::DropsTheFirst) && connections == 1 {
                continue;
            }
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                requests.push(serde_json::from_str(&line).unwrap());
                if matches!(then, Then::HangsUp) {
                    break;
                }
                let Ok((id, Request::SettingsSet { changes })) = parse_request(line.trim_end()) else {
                    panic!("not a settings_set: {line}");
                };
                let reply = match settings.changed(changes) {
                    Ok(_) if matches!(then, Then::AnswersNothing) => reply_ok(id, json!({})),
                    Ok(changed) => {
                        settings = changed;
                        reply_ok(id, serde_json::to_value(&settings).unwrap())
                    }
                    Err(ChangeRefused::Unreadable(error)) => error_line(id, &error),
                    Err(ChangeRefused::Problems(problems)) => {
                        let message = format!("settings_set refused: {} problems", problems.len());
                        reply_error(id, &message.into(), &problems)
                    }
                };
                let _ = writeln!(writer, "{PUSH}\n{reply}");
            }
        }
        requests
    })
}

/// What one run of lazymkvctl gave, and what it sent.
struct Ran {
    code: i32,
    out: String,
    err: String,
    requests: Vec<Value>,
}

/// `argv` run over `connector` with `stdin`, at a terminal or not: (exit code, standard output, standard error).
fn call(argv: &[&str], connector: &dyn IpcConnector, stdin: &str, interactive: bool) -> (i32, String, String) {
    let scratch = Scratch::new("ctl-keep");
    let ctx = Ctx::for_test(&scratch.0);
    let mut input = stdin.as_bytes();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
    let connector = Some(connector);
    let env = Env { ctx: &ctx, connector, stdin: &mut input, out: &mut out, err: &mut err, interactive };
    let code = run(&argv, env);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// `argv` at a terminal where `stdin` is typed, with an engine that sends `snapshot`.
fn against(snapshot: Value, then: Then, argv: &[&str], stdin: &str) -> Ran {
    let (ipc, connector) = MemoryIpc::new();
    let server = peer(ipc, snapshot, then);
    let (code, out, err) = call(argv, &connector, stdin, true);
    drop(connector);
    let requests = server.join().expect("the scripted peer's thread panicked; its message is printed above");
    Ran { code, out, err, requests }
}

/// The same with an engine that has these answers and answers every request.
fn with(keep: Keep, argv: &[&str], stdin: &str) -> Ran {
    against(snapshot_of(settings_with(keep), Vec::new()), Then::Answers, argv, stdin)
}

/// A run that ended well, with nothing on standard error: its output and what it sent.
fn well(ran: Ran) -> (String, Vec<Value>) {
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}", ran.out);
    (ran.out, ran.requests)
}

/// The one request that saves `keep`.
fn saves(keep: Value) -> Vec<Value> {
    vec![json!({"v": 1, "type": "settings_set", "id": 1, "payload": {"keep": keep}})]
}

/// The lines that stand above the questions, such as "Sound, 3 of 4".
fn headings(out: &str) -> Vec<&str> {
    let counted = |line: &&str| {
        let numbers = line.rsplit_once(", ").and_then(|(_, count)| count.split_once(" of "));
        numbers.is_some_and(|(at, all)| at.parse::<u32>().is_ok() && all.parse::<u32>().is_ok())
    };
    out.lines().filter(counted).collect()
}

/// `text` without its line breaks and indents.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What `keep` prints for these answers, flat.
fn said(keep: &Keep) -> String {
    say_back(&keep.answers().unwrap(), 7).join(" ")
}

fn question(key: Key) -> &'static str {
    questions().iter().find(|question| question.key == key).unwrap().text
}

/// What stands under a failed save, up to the words of `keep set`.
const LATER: &str = "To save them later:\nlazymkvctl keep set ";

/// The words after `lazymkvctl` on the line that saves the answers later, as a shell reads them.
fn later_words(err: &str) -> Vec<String> {
    let line = err.split_once(LATER).unwrap_or_else(|| panic!("no line to save them later: {err}")).1;
    let quoted = line.strip_suffix("\"\n").and_then(|line| line.strip_prefix('"')).unwrap();
    ["keep", "set"].into_iter().chain(quoted.split("\" \"")).map(str::to_string).collect()
}

#[test]
fn keep_ask_asks_says_back_and_saves_only_on_y() {
    let (out, requests) = well(with(Keep::default(), &["keep", "ask"], "a\na\na\nb\ny\n"));
    let pages = ["First, 1 of 1", "What plays first, 1 of 3", "What plays first, 2 of 3", "What plays first, 3 of 3"];
    assert_eq!(headings(&out), pages);
    assert!(out.starts_with(&format!("{}\n\nFirst, 1 of 1\n", INTRO.join("\n"))), "{out}");
    let chosen = json!({
        "scope": "everything", "first_language": "own", "first_track": "speakers", "first_subtitles": "none",
    });
    assert_eq!(requests, saves(chosen.clone()));
    let end = format!("{} {} {}", said(&serde_json::from_value(chosen).unwrap()), SAVE.trim_end(), SAVED.trim_end());
    assert!(flat(&out).ends_with(&end), "{out}");
    assert!(out.ends_with(&format!("\n\n{SAVE}{SAVED}")), "{out}");
    for word in ["n", "", "maybe"] {
        let (out, requests) = well(with(Keep::default(), &["keep", "ask"], &format!("a\na\na\nb\n{word}\n")));
        assert_eq!(requests, Vec::<Value>::new(), "{word}");
        assert!(out.ends_with(&format!("{SAVE}{NOTHING_CHANGED}")), "{out}");
    }
}

#[test]
fn a_question_is_drawn_as_the_design_draws_it() {
    let two_open = todays_with(&[(Key::SoundTracks, None), (Key::Commentaries, None)]);
    let (out, _) = well(with(two_open, &["keep", "ask"], "a\na\nn\n"));
    assert_eq!(headings(&out), ["Sound, 2 of 4", "Sound, 3 of 4"]);
    assert!(out.contains(&format!("\n\n{COMMENTARIES}{LEAVE_OPEN}")), "{out}");
    // The page's line stands once, between the page's name and its first question here.
    let page = "Sound, 2 of 4 What is left out can be had again only from the disc, or from lazymkv's own copy, which \
                is deleted 7 days after the movie is filed, or earlier when room is needed. A disc often has";
    assert!(flat(&out).contains(page), "{out}");
    assert_eq!(flat(&out).matches("What is left out can be had again").count(), 1, "{out}");
}

#[test]
fn enter_leaves_a_question_open_and_the_rest_is_saved() {
    let two_open = todays_with(&[(Key::Commentaries, None), (Key::Cuts, None)]);
    let (out, requests) = well(with(two_open.clone(), &["keep", "ask"], "\nb\ny\n"));
    assert_eq!(headings(&out), ["Sound, 3 of 4", "The rest of the disc, 1 of 2"]);
    assert!(out.contains(LEAVE_OPEN) && out.contains("\na, b or c, or Enter to leave this open:\n"), "{out}");
    assert_eq!(requests, saves(json!({"cuts": "longest"})));
    // KP3-E29: what was answered in this run is said back too.
    let end = format!(
        "

Your answers:
  Some discs hold a movie in more than one version, such as the cinema version and a longer one.
  Which do you want?
    The longest.

Not answered yet:
  Some discs have a track on which the makers talk over the movie. What should happen to it?

{TO_ANSWER}

{SAVE}{SAVED}"
    );
    assert!(out.ends_with(&end), "{out}");
    // With nothing answered there is nothing to save.
    let (out, requests) = well(with(two_open, &["keep", "ask"], "\n\n"));
    assert_eq!(requests, Vec::<Value>::new());
    assert!(!out.contains(SAVE) && out.ends_with(NOTHING_CHANGED), "{out}");
    assert!(!out.contains("Your answers:"), "{out}");
}

#[test]
fn a_wrong_letter_asks_again() {
    let open = todays_with(&[(Key::Commentaries, None)]);
    let (out, requests) = well(with(open, &["keep", "ask"], "c\nkeep\na, b\n?\nB\ny\n"));
    assert_eq!(out.matches(&format!("{NOT_AN_ANSWER}{LEAVE_OPEN}")).count(), 4, "{out}");
    assert_eq!((out.matches(LEAVE_OPEN).count(), headings(&out).len()), (5, 1), "{out}");
    assert_eq!(requests, saves(json!({"commentaries": "leave_out"})));
}

#[test]
fn languages_are_taken_by_name_code_and_letter() {
    let open = todays_with(&[(Key::SoundLanguages, None), (Key::FirstLanguage, None)]);
    let (out, requests) = well(with(open.clone(), &["keep", "ask"], "a, German, fr\nb\ny\n"));
    assert_eq!(requests, saves(json!({"sound_languages": ["own", "deu", "fra"], "first_language": "deu"})));
    let answers = "
  a  The movie's own language.    The one it was made in.
     Any language: type its name or its code. Type ? to see them all.
  b  Every language on the disc.

";
    assert!(out.contains(&format!("{answers}{SEVERAL}")), "{out}");
    // Each language that is kept has a letter, and no other can be named.
    let kept = "
  a  The movie's own language.
  b  German.
  c  French.

a, b or c, or Enter to leave this open:
";
    assert!(out.contains(kept), "{out}");

    let (out, requests) =
        well(with(open, &["keep", "ask"], "Klingonese\n?\na, b\nx\nb\nger, fr\n?\nGER\ny\n"));
    assert!(out.contains(&format!("\"klingonese\" is not a language lazymkv knows.\n{SEVERAL}")), "{out}");
    let alone = "\"Every language on the disc\" stands alone: give it without other answers.\n";
    assert!(out.contains(&format!("{alone}{SEVERAL}{NOT_AN_ANSWER}{SEVERAL}")), "{out}");
    let list = flat(&out);
    assert_eq!(list.matches("Abkhazian (abk), Afar (aar), Afrikaans (afr),").count(), 2, "{out}");
    assert!(list.contains("Zhuang (zha), Zulu (zul) One or more"), "{out}");
    assert_eq!(out.matches("Zulu (zul)\n\n").count(), 2, "{out}");
    // Where every language is kept, any can play first, but only one.
    assert!(out.contains("\na or any language, or Enter to leave this open:\n"), "{out}");
    assert!(out.contains("Only one language can be given here.\na or any language, or Enter"), "{out}");
    assert_eq!(requests, saves(json!({"sound_languages": "every", "first_language": "deu"})));

    let open = todays_with(&[(Key::SubtitleLanguages, None)]);
    let (out, requests) = well(with(open, &["keep", "ask"], "a, c\nc\ny\n"));
    let alone = "\"No subtitles\" stands alone: give it without other answers.\n";
    assert!(out.contains(&format!("{alone}{SEVERAL}")), "{out}");
    assert_eq!(requests, saves(json!({"subtitle_languages": "none"})));
}

#[test]
fn a_language_with_a_letter_is_taken_by_its_name_and_its_code_too() {
    let open = todays_with(&[(Key::SoundLanguages, Some("own,deu,fra")), (Key::FirstLanguage, None)]);
    for typed in ["German", "deu", "GER", "de", "b"] {
        let (out, requests) = well(with(open.clone(), &["keep", "ask"], &format!("{typed}\ny\n")));
        assert_eq!(requests, saves(json!({"first_language": "deu"})), "{typed}: {out}");
    }
    // A language without a letter is none of the answers, and one alone can be given.
    let (out, requests) = well(with(open, &["keep", "ask"], "English\nGerman, French\nFrench\ny\n"));
    let ask = "a, b or c, or Enter to leave this open:\n";
    let again = format!("{ask}{NOT_AN_ANSWER}{ask}Only one language can be given here.\n{ask}");
    assert!(out.contains(&again), "{out}");
    assert_eq!(requests, saves(json!({"first_language": "fra"})));
}

/// As a list is often typed.
#[test]
fn a_comma_at_the_end_is_no_language_of_its_own() {
    let german = json!({"first_language": "deu"});
    // With letters for the languages that are kept, and where any language can be named.
    for sound in ["own,deu,fra", "every"] {
        let open = todays_with(&[(Key::SoundLanguages, Some(sound)), (Key::FirstLanguage, None)]);
        let (out, requests) = well(with(open, &["keep", "ask"], "German,\ny\n"));
        assert_eq!(requests, saves(german.clone()), "{sound}: {out}");
    }
    let open = todays_with(&[(Key::SoundLanguages, None)]);
    let (_, requests) = well(with(open, &["keep", "ask"], "a, en, German,\ny\n"));
    assert_eq!(requests, saves(json!({"sound_languages": ["own", "eng", "deu"]})));
    let words = ["keep", "set", "sound_languages=own, German,", "first_language=German,"];
    let (_, requests) = well(with(todays_answers(), &words, ""));
    assert_eq!(requests, saves(json!({"sound_languages": ["own", "deu"], "first_language": "deu"})));
}

/// KP3-E3: the page offers the movie's own language as it offers every other, only where it can be kept.
#[test]
fn the_movie_s_own_language_is_offered_only_where_it_is_kept() {
    let open = todays_with(&[(Key::SoundLanguages, Some("deu,fra")), (Key::FirstLanguage, None)]);
    let (out, requests) = well(with(open, &["keep", "ask"], "b\ny\n"));
    let answers = "\n  a  German.\n  b  French.\n\na or b, or Enter to leave this open:\n";
    assert!(out.contains(answers), "{out}");
    assert!(!out.contains("The movie's own language."), "{out}");
    assert_eq!(requests, saves(json!({"first_language": "fra"})));

    let open = todays_with(&[(Key::SubtitleLanguages, Some("deu")), (Key::FirstSubtitles, None)]);
    let (out, _) = well(with(open, &["keep", "ask"], "a\nn\n"));
    assert!(out.contains("\n  a  German.\n  b  None.\n\n"), "{out}");
}

#[test]
fn keep_ask_all_shows_the_earlier_answer_and_marks_nothing() {
    let enter = "\n".repeat(19);
    let (out, requests) = well(with(todays_answers(), &["keep", "ask", "--all"], &enter));
    assert_eq!((headings(&out).len(), requests.len()), (19, 0), "{out}");
    // The answers stand as they do for a question that is open.
    let asked = "Your answer so far: Leave it out.\na or b, or Enter to leave it as it is:\n";
    assert!(out.contains(&format!("\n\n{COMMENTARIES}{asked}")), "{out}");
    let languages = "Your answer so far: The movie's own language, English.\n\
                     One or more, with commas between them, or Enter to leave it as it is:\n";
    assert!(out.contains(languages), "{out}");
    assert!(out.contains("Your answer so far: English.\na or b, or Enter to leave it as it is:\n"), "{out}");
    assert!(!out.contains(SAVE) && out.ends_with(NOTHING_CHANGED), "{out}");
    // The answer that stands, given once more, changes nothing; only a changed one is sent.
    let typed = format!("b\n\n\na\n{}y\n", "\n".repeat(15));
    let (_, requests) = well(with(todays_answers(), &["keep", "ask", "--all"], &typed));
    assert_eq!(requests, saves(json!({"commentaries": "keep"})));
}

#[test]
fn an_answer_no_longer_possible_is_open_again() {
    let german = [(Key::SoundLanguages, Some("own,eng,deu")), (Key::FirstLanguage, Some("deu"))];
    let typed = format!("\na, en\n{}a\n\n\n\n\ny\n", "\n".repeat(12));
    let (out, requests) = well(with(todays_with(&german), &["keep", "ask", "--all"], &typed));
    let asked = "\n  a  The movie's own language.\n  b  English.\n\n\
                 Your earlier answer, German, is no longer possible, so this is asked again.\n\
                 a or b, or Enter to leave this open:\n";
    assert!(out.contains(asked), "{out}");
    assert!(!out.contains("Your answer so far: German."), "{out}");
    assert_eq!(out.matches("Your earlier answer").count(), 1, "{out}");
    assert_eq!(requests, saves(json!({"sound_languages": ["own", "eng"], "first_language": "own"})));

    // Left open, it is taken back, so that the engine takes the other answer.
    let open = todays_with(&[(Key::SoundLanguages, None), (Key::FirstLanguage, Some("deu"))]);
    let (out, requests) = well(with(open, &["keep", "ask"], "a, en\n\ny\n"));
    assert_eq!(headings(&out), ["Sound, 1 of 4", "What plays first, 1 of 3"]);
    assert!(flat(&out).contains(&format!("Not answered yet: {} No new", question(Key::FirstLanguage))), "{out}");
    assert_eq!(requests, saves(json!({"sound_languages": ["own", "eng"], "first_language": null})));
    // An answer that was taken back is no answer of this run.
    let (_, listed) = out.split_once("Your answers:\n").unwrap();
    assert!(listed.contains("    The movie's own language, English.\n\nNot answered yet:\n"), "{out}");

    let own = todays_with(&[(Key::SoundLanguages, None), (Key::FirstLanguage, Some("own"))]);
    let (out, _) = well(with(own, &["keep", "ask"], "German, fr\na\nn\n"));
    let earlier = "Your earlier answer, the movie's own language, is no longer possible, so this is asked again.\n";
    assert!(out.contains(earlier), "{out}");
}

/// Review Focus 5 of plan 3.
#[test]
fn an_input_that_ends_saves_nothing() {
    for typed in ["", "a\n", "a\na\na", "a\na\na\nb\n"] {
        let (out, requests) = well(with(Keep::default(), &["keep", "ask"], typed));
        assert!(out.ends_with(NOTHING_CHANGED), "{typed:?}: {out}");
        assert_eq!(requests, Vec::<Value>::new(), "{typed:?}");
    }
    let snapshot = snapshot_of(settings_with(Keep::default()), Vec::new());
    let ran = against(snapshot, Then::HangsUp, &["keep", "ask"], "a\na\na\nb\ny\n");
    assert_eq!((ran.code, ran.requests.len()), (4, 1));
    assert!(ran.err.starts_with(CLOSED), "{}", ran.err);
    assert!(!ran.out.contains(SAVED), "{}", ran.out);
    // An engine that closes before its snapshot. Nothing was asked, so there is nothing to save later.
    let (ipc, connector) = MemoryIpc::new();
    let server = thread::spawn(move || drop(ipc.accept()));
    assert_eq!(call(&["keep", "ask"], &connector, "a\n", true), (4, String::new(), CLOSED.to_string()));
    server.join().unwrap();
}

/// Reading the questions takes minutes, and a job that is ripped pushes a line every second meanwhile.
#[test]
fn an_engine_that_drops_a_slow_client_still_gets_the_answers() {
    let snapshot = snapshot_of(settings_with(Keep::default()), Vec::new());
    let (out, requests) = well(against(snapshot, Then::DropsTheFirst, &["keep", "ask"], "a\na\na\nb\ny\n"));
    assert!(out.ends_with(SAVED), "{out}");
    assert_eq!(requests.len(), 1);
}

#[test]
fn keep_ask_needs_a_terminal_and_an_open_question() {
    let connector = MemoryConnector::failing(ConnectError::NotRunning);
    let sentence = "lazymkvctl keep: error: keep ask asks its questions at a terminal; use keep set KEY=VALUE\n";
    for argv in [&["keep", "ask"][..], &["keep", "ask", "--all"]] {
        assert_eq!(call(argv, &connector, "a\n", false), (2, String::new(), sentence.to_string()));
    }
    let (out, requests) = well(with(todays_answers(), &["keep", "ask"], ""));
    assert_eq!(out, "Every question is answered. To go through them again: lazymkvctl keep ask --all\n");
    assert_eq!(requests, Vec::<Value>::new());
}

#[test]
fn keep_says_back_what_is_kept_or_names_the_open_questions() {
    let (out, requests) = well(with(todays_answers(), &["keep"], ""));
    assert_eq!(flat(&out), said(&todays_answers()));
    let paragraphs = say_back(&todays_answers().answers().unwrap(), 7).len();
    assert_eq!((out.matches("\n\n").count() + 1, requests.len()), (paragraphs, 0));
    let (out, _) = well(with(Keep::default(), &["keep"], ""));
    let all: Vec<&str> = questions().iter().map(|question| question.text).collect();
    assert_eq!(flat(&out), format!("Not answered yet: {} {TO_ANSWER}", all.join(" ")));
}

#[test]
fn keep_set_changes_single_answers_and_says_them_back() {
    let words = ["keep", "set", "commentaries=keep", "sound_languages=own, German"];
    let (out, requests) = well(with(todays_answers(), &words, ""));
    assert_eq!(requests, saves(json!({"commentaries": "keep", "sound_languages": ["own", "deu"]})));
    let changed = todays_with(&[(Key::Commentaries, Some("keep")), (Key::SoundLanguages, Some("own,deu"))]);
    let saved = "\
Saved:
  Some discs have a track on which the makers talk over the movie. What should happen to it?
    Keep it.
  In which languages do you want the sound?
    The movie's own language, German.

You get the sound ";
    assert!(out.starts_with(saved), "{out}");
    let (_, stands) = out.split_once("\n\n").unwrap();
    assert_eq!(flat(stands), said(&changed));

    // Of a key that is named twice the last value counts, and it is said back once.
    let words = ["keep", "set", "cuts=every", "commentaries=keep", "cuts=longest"];
    let (out, requests) = well(with(todays_answers(), &words, ""));
    assert_eq!(requests, saves(json!({"cuts": "longest", "commentaries": "keep"})));
    assert_eq!(out.matches(question(Key::Cuts).split_once(',').unwrap().0).count(), 1, "{out}");
    assert!(out.contains("\n    The longest.\n") && !out.contains("Every version."), "{out}");

    // What the earlier answers do not allow is the engine's to refuse.
    let ran = with(todays_answers(), &["keep", "set", "first_language=fr"], "");
    let refused = "lazymkvctl: settings_set refused: 1 problems\n\
                   lazymkvctl: keep: French cannot play first, because sound in French is not kept.\n";
    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", refused));

    // A wrong key or value is said before a connection is made.
    let connector = MemoryConnector::failing(ConnectError::NotRunning);
    for (argv, message) in [
        (&["set"][..], "the following arguments are required: KEY=VALUE"),
        (&["set", "commentaries"], "keep set takes KEY=VALUE, not \"commentaries\""),
        (&["set", "cuts=every", "commentaries=maybe"], "commentaries is \"keep\" or \"leave_out\", not \"maybe\""),
        (&["set", "sound_languages=eng,xx"], "\"xx\" is not a language lazymkv knows."),
        (&["show"], "invalid choice: 'show' (choose from 'ask', 'set')"),
        (&["ask", "x"], "unrecognized arguments: x"),
        (&["ask", "--json"], "argument --json: not allowed with ask"),
        (&["--all"], "argument --all: only with ask"),
        (&["set", "--all", "cuts=every"], "argument --all: only with ask"),
    ] {
        let words: Vec<&str> = ["keep"].iter().chain(argv).copied().collect();
        let error = format!("{USAGE}lazymkvctl keep: error: {message}\n");
        assert_eq!(call(&words, &connector, "", true), (2, String::new(), error), "{argv:?}");
    }
    for key in ["asked", "speakers"] {
        let (code, out, err) = call(&["keep", "set", &format!("{key}=1")], &connector, "", true);
        assert_eq!((code, out.as_str()), (2, ""));
        let choice = format!("error: invalid choice: '{key}' (choose from 'scope', 'sound_languages', ");
        assert!(err.contains(&choice), "{err}");
    }
    let running = |argv: &[&str]| call(argv, &connector, "", true);
    assert_eq!(running(&["keep"]), (4, String::new(), format!("{}\n", crate::NOT_RUNNING)));
}

/// KP3-E29.
#[test]
fn keep_set_says_what_it_saved_while_questions_are_open() {
    let (out, requests) = well(with(Keep::default(), &["keep", "set", "scope=choose", "commentaries=leave_out"], ""));
    assert_eq!(requests, saves(json!({"scope": "choose", "commentaries": "leave_out"})));
    let saved = "\
Saved:
  Should lazymkv keep everything that is on a disc, or do you want to choose?
    I choose.
  Some discs have a track on which the makers talk over the movie. What should happen to it?
    Leave it out.

Not answered yet:
  In which languages do you want the sound?
";
    assert!(out.starts_with(saved), "{out}");
    assert!(out.ends_with(&format!("\n\n{TO_ANSWER}\n")), "{out}");
}

/// KP3-E28.
#[test]
fn a_key_without_a_value_opens_its_question_again() {
    let (out, requests) = well(with(todays_answers(), &["keep", "set", "cuts=", "commentaries=keep"], ""));
    assert_eq!(requests, saves(json!({"cuts": null, "commentaries": "keep"})));
    let saved = "\
Saved:
  Some discs hold a movie in more than one version, such as the cinema version and a longer one.
  Which do you want?
    Not answered any more.
  Some discs have a track on which the makers talk over the movie. What should happen to it?
    Keep it.

Not answered yet:
  Some discs hold";
    assert!(out.starts_with(saved), "{out}");
    // Where an empty text was refused as a list, too.
    let (_, requests) = well(with(todays_answers(), &["keep", "set", "sound_languages=", "first_language= "], ""));
    assert_eq!(requests, saves(json!({"sound_languages": null, "first_language": null})));
}

#[test]
fn keep_set_names_a_key_that_does_not_count() {
    let everything = todays_with(&[(Key::Scope, Some("everything"))]);
    let (out, requests) = well(with(everything.clone(), &["keep", "set", "commentaries=keep"], ""));
    assert_eq!(requests, saves(json!({"commentaries": "keep"})));
    let saved = "\
Saved:
  Some discs have a track on which the makers talk over the movie. What should happen to it?
    Keep it.

commentaries is saved, but it does not count while the other answers stand as they do.

You get the sound in every language on the disc";
    assert!(out.starts_with(saved), "{out}");

    // The extras are asked about, so the answer counts and nothing is said against it. The output whole.
    let (out, requests) = well(with(todays_answers(), &["keep", "set", "extras=keep", "picture_3d=leave_out"], ""));
    assert_eq!(requests, saves(json!({"extras": "keep", "picture_3d": "leave_out"})));
    let whole = "\
Saved:
  Many discs have extras: making-of movies, trailers, deleted scenes. What should happen to them?
    Keep them.
  picture_3d
    leave_out

picture_3d is saved, but lazymkv does not copy the 3D picture yet.

You get the sound in the movie's own language and in English, every ordinary track of them. The
movie's own language plays first. Of two tracks in one language, the one for more speakers plays
first, unless it is very heavily compressed.

You get subtitles in English. They show by themselves when a movie plays in another language. If a
language has ordinary ones and ones for the deaf and hard of hearing, you get both. Subtitles for
the parts in another language are kept.

You get every version of a movie that lazymkv finds. You get the extras of a disc, each as a file of
its own beside the movie.

Left out of the file: sound in other languages, tracks on which the makers talk over the movie, the
voice that describes the picture for blind viewers, tracks with only music or only music and
effects, the sound of a small second picture, simpler copies, second copies of a track, subtitles in
other languages, subtitles that are no dialogue, and further subtitles. They can be had again only
from the disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or
earlier when room is needed. Where lazymkv is not sure what a track is, the track stays in or
lazymkv asks you.

Not copied at all: the 3D picture. It can be had again only from the disc.
";
    assert_eq!(out, whole);

    // Nothing is saved under a question that is open again.
    let (out, _) = well(with(everything, &["keep", "set", "commentaries=", "extras="], ""));
    let opened = "\n    Not answered any more.\n  Many discs have extras: making-of movies, trailers, deleted scenes. \
                  What should happen to them?\n    Not answered any more.\n\nYou get the sound";
    assert!(out.contains(opened), "{out}");
}

/// Connects once, and finds no engine after that.
struct Once(MemoryConnector, Cell<bool>);

impl IpcConnector for Once {
    fn connect(&self) -> Result<IpcStream, ConnectError> {
        if self.1.replace(true) {
            return Err(ConnectError::NotRunning);
        }
        self.0.connect()
    }
}

/// KP3-E28: whatever stops the save, the changed answers stand in one line that saves them later.
#[test]
fn a_save_that_fails_loses_no_answer() {
    let open = todays_with(&[(Key::SoundLanguages, None), (Key::FirstLanguage, Some("deu")), (Key::Cuts, None)]);
    let typed = "a, en\n\nb\ny\n";
    let line = format!("{LATER}\"sound_languages=own,eng\" \"first_language=\" \"cuts=longest\"\n");
    let changes = json!({"sound_languages": ["own", "eng"], "first_language": null, "cuts": "longest"});

    // Another setting that has a problem refuses every change.
    let blank = Settings { movies_root: Some(" ".into()), ..settings_with(open.clone()) };
    let ran = against(snapshot_of(blank, Vec::new()), Then::Answers, &["keep", "ask"], typed);
    let refused = "lazymkvctl: settings_set refused: 1 problems\n\
                   lazymkvctl: movies_root: movies_root is blank: a library root must be an absolute path (spec 7, \
                   14)\n";
    assert_eq!((ran.code, ran.err), (1, format!("{refused}{line}")));
    assert_eq!(ran.requests, saves(changes.clone()));

    // The request is sent, and no answer to it can be read.
    let unreadable = "lazymkvctl: the engine's reply could not be read\n";
    for (then, message) in [(Then::HangsUp, CLOSED), (Then::AnswersNothing, unreadable)] {
        let snapshot = snapshot_of(settings_with(open.clone()), Vec::new());
        let ran = against(snapshot, then, &["keep", "ask"], typed);
        assert_eq!((ran.code, ran.err), (4, format!("{message}{NOT_KNOWN}{line}")));
        assert_eq!(ran.requests, saves(changes.clone()));
        assert!(!ran.out.contains(SAVED), "{}", ran.out);
    }

    // The engine is gone before the second connection.
    let (ipc, connector) = MemoryIpc::new();
    let server = peer(ipc, snapshot_of(settings_with(open.clone()), Vec::new()), Then::Answers);
    let once = Once(connector, Cell::new(false));
    let (code, _, err) = call(&["keep", "ask"], &once, typed, true);
    drop(once);
    assert_eq!((code, &err), (4, &format!("{}\n{line}", crate::NOT_RUNNING)));
    assert_eq!(server.join().unwrap(), Vec::<Value>::new());

    // The line does what it says.
    let words = later_words(&err);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (_, requests) = well(with(open, &words, ""));
    assert_eq!(requests, saves(changes));
}

#[test]
fn answers_changed_from_somewhere_else_are_not_overwritten() {
    let snapshot = || snapshot_of(settings_with(todays_with(&[(Key::Commentaries, None)])), Vec::new());
    let line = format!("{LATER}\"commentaries=keep\"\n");
    let elsewhere = Then::Later(|snapshot| snapshot["settings"]["keep"]["cuts"] = json!("longest"));
    let ran = against(snapshot(), elsewhere, &["keep", "ask"], "a\ny\n");
    let changed = "The answers were changed from somewhere else in the meantime, so nothing was saved.\n";
    assert_eq!((ran.code, ran.err), (1, format!("{changed}{line}")));
    assert_eq!(ran.requests, Vec::<Value>::new());
    assert!(!ran.out.contains(SAVED), "{}", ran.out);

    // KP3-E27: defaults in place of the answers are no such change.
    let unreadable = Then::Later(|snapshot| {
        snapshot["settings"] = json!(Settings::default().for_installation());
        snapshot["problems"] = json!([{"key": "settings.json", "problem": "a made-up error"}]);
    });
    let ran = against(snapshot(), unreadable, &["keep", "ask"], "a\ny\n");
    assert_eq!((ran.code, ran.err), (1, format!("lazymkvctl: settings.json: a made-up error\n{line}")));
    assert_eq!(ran.requests, Vec::<Value>::new());
}

/// The engine sets `asked` itself, so it says nothing of the answers.
#[test]
fn a_new_number_of_the_questions_asked_is_no_changed_answer() {
    let open = Keep { asked: None, ..todays_with(&[(Key::Commentaries, None)]) };
    let noted = Then::Later(|snapshot| snapshot["settings"]["keep"]["asked"] = json!(1));
    let ran = against(snapshot_of(settings_with(open), Vec::new()), noted, &["keep", "ask"], "a\ny\n");
    let (out, requests) = well(ran);
    assert!(out.ends_with(SAVED), "{out}");
    assert_eq!(requests, saves(json!({"commentaries": "keep"})));
}

/// KP3-E33: no disc starts before the set-up is finished, and nothing else in these outputs would say so.
#[test]
fn an_unfinished_set_up_is_said_at_the_end() {
    let not_finished = "
No disc starts yet, because the set-up is not finished. When it is, put \"setup_done\": true into your
settings file and load it with lazymkvctl settings set.
";
    let open = todays_with(&[(Key::Commentaries, None)]);
    let runs: [(&Keep, &[&str], &str, &str); 7] = [
        (&todays_answers(), &["keep"], "", ""),
        (&open, &["keep"], "", TO_ANSWER),
        (&open, &["keep", "set", "commentaries=keep"], "", ""),
        (&open, &["keep", "set", "cuts=every"], "", TO_ANSWER),
        (&todays_answers(), &["keep", "ask"], "", "lazymkvctl keep ask --all"),
        (&open, &["keep", "ask"], "\n", NOTHING_CHANGED.trim_end()),
        (&open, &["keep", "ask"], "a\ny\n", SAVED.trim_end()),
    ];
    for (keep, argv, typed, end) in runs {
        let (finished, requests) = well(with(keep.clone(), argv, typed));
        assert!(finished.ends_with(&format!("{end}\n")) && !finished.contains("No disc starts yet"), "{finished}");
        let settings = Settings { setup_done: Some(false), ..settings_with(keep.clone()) };
        let ran = against(snapshot_of(settings, Vec::new()), Then::Answers, argv, typed);
        assert_eq!(well(ran), (format!("{finished}{not_finished}"), requests), "{argv:?}");
    }
    let settings = Settings { setup_done: Some(false), ..settings_with(open.clone()) };
    let ran = against(snapshot_of(settings, Vec::new()), Then::Answers, &["keep", "--json"], "");
    assert_eq!(well(ran), well(with(open, &["keep", "--json"], "")));
}

/// An answer that hides questions makes the count of its later pages smaller.
#[test]
fn a_hidden_question_is_not_counted() {
    let open = todays_with(&[(Key::SoundTracks, None), (Key::MusicOnly, None), (Key::SimplerCopy, None)]);
    let (out, requests) = well(with(open.clone(), &["keep", "ask"], "b\na\nn\n"));
    assert_eq!((headings(&out), requests.len()), (vec!["Sound, 2 of 4", "Rarer sound tracks, 1 of 2"], 0), "{out}");
    let (out, _) = well(with(open, &["keep", "ask"], "a\na\na\nn\n"));
    let pages = ["Sound, 2 of 4", "Rarer sound tracks, 1 of 4", "Rarer sound tracks, 3 of 4"];
    assert_eq!(headings(&out), pages);
}

#[test]
fn keep_json_holds_the_three_parts() {
    let printed = |keep: Keep| -> Value {
        let (out, requests) = well(with(keep, &["keep", "--json"], ""));
        assert_eq!(requests, Vec::<Value>::new());
        serde_json::from_str(&out).unwrap()
    };
    let todays = todays_answers();
    let says = say_back(&todays.answers().unwrap(), 7);
    assert_eq!(printed(todays.clone()), json!({"keep": todays, "open": [], "says": says}));
    let open = todays_with(&[(Key::Cuts, None), (Key::Commentaries, None)]);
    assert_eq!(printed(open.clone()), json!({"keep": open, "open": ["commentaries", "cuts"], "says": []}));

    let connector = MemoryConnector::failing(ConnectError::NotRunning);
    let (code, help, _) = call(&["--help"], &connector, "", false);
    assert_eq!(code, 0);
    let synopsis = USAGE.strip_prefix("usage: lazymkvctl ").unwrap();
    assert!(help.contains(&format!("\n  {synopsis}")), "{help}");
}

/// The what-to-keep design, part 9.7: `keep` says what an update changed for as long as it holds, and `keep ask` asks
/// the new question without saying that any disc waits.
#[test]
fn keep_says_what_an_update_added_until_it_is_answered() {
    let before = Keep { asked: Some(1), extras: None, ..todays_answers() };
    let everything = Keep { scope: Some(Scope::Everything), ..before.clone() };
    for (keep, news) in [
        (
            before.clone(),
            "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say what \
             you want, they are left out as before. Answer with lazymkvctl keep ask.",
        ),
        (
            everything,
            "lazymkv can now keep the extras of a disc. You chose to keep everything, so it keeps them from now on, \
             each as a file of its own. Copying a disc takes longer.",
        ),
    ] {
        // A paragraph of its own, after what is said back.
        let (out, requests) = well(with(keep.clone(), &["keep"], ""));
        assert_eq!((flat(&out), requests.len()), (format!("{} {news}", said(&keep)), 0), "{out}");
        assert!(out.contains("\n\nlazymkv can now keep the extras"), "{out}");
        let (out, _) = well(with(keep.clone(), &["keep", "--json"], ""));
        let says = say_back(&keep.answers().unwrap(), 7);
        let printed: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(printed, json!({"keep": keep, "open": [], "says": says, "news": news}));
    }
    let (out, requests) = well(with(before.clone(), &["keep", "set", "cuts=longest"], ""));
    assert_eq!(requests, saves(json!({"cuts": "longest"})));
    assert!(flat(&out).ends_with("Answer with lazymkvctl keep ask."), "{out}");

    let (out, requests) = well(with(before, &["keep", "ask"], "a\ny\n"));
    assert_eq!(headings(&out), ["The rest of the disc, 2 of 2"]);
    // No disc waits, so the line that says so is not there.
    assert!(out.starts_with(&format!("{}\n{}\n\nThe rest of the disc, 2 of 2\n", INTRO[0], INTRO[1])), "{out}");
    assert_eq!(requests, saves(json!({"extras": "keep"})));
    assert!(!out.contains("lazymkv can now keep"), "{out}");
    assert!(out.ends_with(SAVED), "{out}");
}

/// Every form of the command that reaches the engine.
const FORMS: [&[&str]; 5] = [
    &["keep"], &["keep", "--json"], &["keep", "ask"], &["keep", "ask", "--all"], &["keep", "set", "cuts=every"],
];

#[test]
fn an_engine_from_before_the_questions_is_said_to_be_older() {
    let (channels, original) = (Some(true), Some(true));
    let before =
        Settings { prefer_most_channels: channels, original_language_first: original, ..Settings::default() };
    let mut snapshot = snapshot_of(before, Vec::new());
    for key in ["keep_open", "discs_waiting", "engine", "drives"] {
        snapshot.as_object_mut().unwrap().remove(key);
    }
    for argv in FORMS {
        let ran = against(snapshot.clone(), Then::Answers, argv, "a\na\na\nb\ny\n");
        let older = "lazymkvctl: the engine is older than this lazymkvctl and has no questions on what to keep. Start \
                     the engine that came with this lazymkvctl.\n";
        assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", older), "{argv:?}");
        assert_eq!(ran.requests, Vec::<Value>::new(), "{argv:?}");
    }
}

/// KP3-E27: the engine then sends defaults in place of the user's answers, and refuses every change.
#[test]
fn an_unreadable_settings_file_is_said_before_any_question() {
    let problem = |key: &str, problem: &str| SettingsProblem { key: key.to_string(), problem: problem.to_string() };
    let unreadable = problem("settings.json", "/made-up/settings.json: a made-up error");
    let unset = problem("staging_root", "staging_root is not set.");
    let defaults = Settings::default().for_installation();
    for argv in FORMS {
        let snapshot = snapshot_of(defaults.clone(), vec![unset.clone(), unreadable.clone()]);
        let ran = against(snapshot, Then::Answers, argv, "a\na\na\nb\ny\n");
        let said = "lazymkvctl: settings.json: /made-up/settings.json: a made-up error\n";
        assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (1, "", said), "{argv:?}");
        assert_eq!(ran.requests, Vec::<Value>::new(), "{argv:?}");
    }
    let snapshot = snapshot_of(settings_with(todays_answers()), vec![unset]);
    let (out, _) = well(against(snapshot, Then::Answers, &["keep"], ""));
    assert_eq!(flat(&out), said(&todays_answers()));
}

/// Every question once, with the list of languages in between.
#[test]
fn no_line_is_longer_than_100_columns() {
    let typed = "b\n?\na, German\na\na\nb\nb\nb\nb\nb\na, German\na\na\nb\nb\nb\na\nb\na\na\ny\n";
    let (out, requests) = well(with(Keep::default(), &["keep", "ask"], typed));
    assert_eq!((headings(&out).len(), requests.len()), (19, 1), "{out}");
    assert_eq!(requests[0]["payload"]["keep"].as_object().unwrap().len(), 19);
    for line in out.lines() {
        assert!(line.chars().count() <= 100 && line.trim_end() == line, "{line:?}");
    }
    assert!(out.lines().any(|line| line.chars().count() > 95), "{out}");
    assert!(out.ends_with(SAVED), "{out}");
}
