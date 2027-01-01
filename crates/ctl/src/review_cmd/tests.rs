use super::discard::confirm_discard;
use crate::{run, Env};
use lazymkv_core::folders::{FolderAnswer, FoundFolder};
use lazymkv_core::ipc::{error_line, reply_error, reply_ok};
use lazymkv_core::refusal::{Refusal, RefusalCode};
use lazymkv_core::remembered::{
    overrides_from_value, AudioOverride, AudioTrackOverride, Collision, CollisionAnswer, Overrides, Stays,
    SubtitleOverride, SubtitleTrackOverride,
};
use lazymkv_core::review_doc::{
    self, BuiltFor, DocFolder, DocIdentity, DocTitle, Evidence, FirstEpisode, HeldAs, IdentityCandidate, Item,
    ItemKind, LabelKind, Point, PointKind, ReviewDoc, ReviewLabel, DOC_FORMAT,
};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::guards::ShortFilm;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_cuts::short_film_line;
use lazymkv_core::review_tv;
use lazymkv_core::testsupport::Scratch;
use lazymkv_core::tracks::SubtitleRole;
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::fakes::{MemoryConnector, MemoryIpc};
use lazymkv_platform::{ConnectError, IpcConnector, IpcStream, IpcTransport};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::BTreeMap;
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
        group: Vec::new(),
        facts: Vec::new(),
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
            default: None,
            label_unanswered: None,
            short: None,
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
            segments: None,
            staged_path: Some("S:/made-up/title.mkv".to_string()),
            missing_from_copy: false,
            not_extracted: false,
            left_out: None,
            sound_not_listed: false,
            final_path: Some(FINAL.to_string()),
            role: "feature".to_string(),
            items,
            episode: None,
            tracks: Vec::new(),
        }],
        cannot_refile: None,
        tv: false,
        show: None,
        not_ripped: 0,
        with_choices: false,
        no_library_folder: false,
        folder: None,
        extras_kept: false,
        extras: Vec::new(),
        stamp: None,
        built_for: None,
        disc_name: None,
        not_changeable: None,
        aside_until_unix: None,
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
                    carries the movie's dialogue.";
    let point = point(PointKind::Subtitles, ReviewReason::SubtitleAmbiguous, sentence, true, &[&first, &second]);
    doc_of(vec![point], vec![first, second])
}

/// Two kept audio tracks, neither played by default, and one that sounds like a commentary.
fn audio_doc() -> ReviewDoc {
    let first = item(ItemKind::Audio, format!("{KEY} audio 1"), Some(1), "keep", Some(0), &AUDIO_WORDS);
    let second = item(ItemKind::Audio, format!("{KEY} audio 8"), Some(8), "keep", Some(1), &AUDIO_WORDS);
    let sentence = "Audio: one track sounds like people talking over the movie, as a commentary does. lazymkv does \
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
    /// An `error` reply with this message and no code.
    Error(&'static str),
    /// An `error` reply with this message and the code that TMDb did not answer.
    TmdbSilent(&'static str),
    /// An `error` reply with this code and this message.
    Refused(RefusalCode, &'static str),
    /// Reads the request, then closes the connection without a reply.
    Hangup,
}

/// Accepts every connection, writes a snapshot, answers one request on it with the next `Say` (a push of another job
/// first, which the client must skip), and then closes it: the engine drops a client that does not read its pushes for
/// some minutes, as each question may take. A request past the script gets an error, so a client that sends too much
/// fails instead of waiting. Returns every request it read; None when nothing connected.
fn peer(ipc: MemoryIpc, says: Vec<Say>) -> JoinHandle<Option<Vec<Value>>> {
    thread::spawn(move || {
        let mut says = says.into_iter();
        let mut requests: Option<Vec<Value>> = None;
        while let Ok(IpcStream { mut reader, mut writer }) = ipc.accept() {
            let requests = requests.get_or_insert_default();
            // A client that has read all it wants may be gone, so a write that fails is no fault here.
            let _ = writeln!(writer, "{SNAPSHOT}").and_then(|()| writer.flush());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                continue;
            }
            let request: Value = serde_json::from_str(line.trim_end()).unwrap();
            let id = request["id"].as_u64();
            requests.push(request.clone());
            let reply = match says.next() {
                Some(Say::Ok(result)) => reply_ok(id, made_for(&request, result)),
                Some(Say::Error(message)) => error_line(id, message),
                Some(Say::TmdbSilent(message)) => {
                    reply_error(id, &Refusal::new(RefusalCode::TmdbSilent, message).about("identity"), &[])
                }
                Some(Say::Refused(code, message)) => reply_error(id, &Refusal::new(code, message), &[]),
                Some(Say::Hangup) => continue,
                None => error_line(id, "unexpected request"),
            };
            let _ = writeln!(writer, "{PUSH}\n{reply}").and_then(|()| writer.flush());
        }
        requests
    })
}

/// `result`, and when it is the sheet that `request` asks for with a film or show, a season or a first episode, with
/// what the engine says of it: what it was made for (`review_doc::made_for`). A sheet that says so itself stays as it
/// is, and so does the job's own, whose bytes some tests compare.
fn made_for(request: &Value, result: Value) -> Value {
    let given = &request["payload"];
    let is_named = ["identity", "season", "first"].iter().any(|key| given.get(key).is_some());
    let Ok(mut doc) = serde_json::from_value::<ReviewDoc>(result.clone()) else { return result };
    if request["type"] != "review" || !is_named || doc.built_for.is_some() {
        return result;
    }
    let identity = given.get("identity").map(|identity| serde_json::from_value(identity.clone()).unwrap());
    let show = doc.show.as_ref();
    doc.built_for = Some(BuiltFor {
        identity: identity.or(doc.identity.tmdb),
        title: None,
        year: None,
        season: show.and_then(|show| show.season),
        first: show.filter(|show| !matches!(show.first, Some(FirstEpisode::Ask(_)))).map(|show| show.start),
        another: identity.is_some_and(|identity| Some(identity) != doc.identity.tmdb),
        all: given["all"] == true,
    });
    value_of(&doc)
}

/// Drops the test's only connector, then returns what the peer read; fails here when lazymkvctl never connected.
fn finish(server: JoinHandle<Option<Vec<Value>>>, connector: MemoryConnector) -> Vec<Value> {
    drop(connector);
    let requests = server.join().expect("the scripted peer's thread panicked; its message is printed above");
    requests.expect("lazymkvctl never connected to the scripted peer")
}

/// `argv` run with `stdin` at a terminal or not: (exit code, standard output, standard error).
fn call(argv: &[&str], connector: &dyn IpcConnector, stdin: &str, interactive: bool) -> (i32, String, String) {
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

/// What a `review_action` says the user named, as (ID, word) by ID; empty when it carries no `named`. The key is never
/// sent with nothing in it.
fn named_in(request: &Value) -> Vec<(String, String)> {
    let Some(named) = request["payload"].get("named") else { return Vec::new() };
    let named: BTreeMap<String, String> = serde_json::from_value(named.clone()).unwrap();
    assert!(!named.is_empty(), "{request}");
    named.into_iter().collect()
}

/// `request` without what the user named and what they leave as it stands: the guided questions and the printed line
/// give the same answers, but Enter names and holds nothing, and every word of the line is typed (KP3-E1, RP-E82).
fn but_for_named(request: &Value) -> Value {
    let mut request = request.clone();
    let payload = request["payload"].as_object_mut().unwrap();
    payload.remove("named");
    if let Some(Value::Object(mut overrides)) = payload.remove("overrides") {
        overrides.remove("stays");
        if Value::Object(overrides.clone()) != serde_json::to_value(Overrides::default()).unwrap() {
            payload.insert("overrides".to_string(), Value::Object(overrides));
        }
    }
    request
}

fn sdh_and_commentary() -> (Overrides, Vec<ReviewLabel>) {
    let overrides = Overrides {
        subtitles: vec![
            SubtitleTrackOverride { title: 2, stream: 9, action: SubtitleOverride::Keep { role: SubtitleRole::Sdh } },
            SubtitleTrackOverride { title: 2, stream: 10, action: SubtitleOverride::Commentary },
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
    assert_eq!(requests[1]["id"], 1);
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
            AudioTrackOverride { title: 2, stream: 1, action: AudioOverride::Keep { order: Some(0), default: true } },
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
    assert_eq!(requests[1], json!({"v": 1, "type": "review_action", "id": 1,
                                    "payload": {"job": JOB, "action": "approve"}}));
    assert!(out.ends_with(&format!("lazymkvctl review {JOB} --yes\n{ACCEPTED}\n")), "{out}");
}

/// KP3-R9: a typed word is the user's answer also when it is what stands, and is sent as `named`; Enter names nothing.
/// One for a track is sent as an answer too, which holds it as it stands (RP-E82), so it is in the line that gives the
/// answers again. It changes nothing, so it is not listed.
#[test]
fn a_typed_word_that_stands_is_sent_as_named() {
    let named = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect()
    };
    let sent = |doc: &ReviewDoc, argv: &[&str], stdin: &str| {
        let (code, out, err, requests) = review(argv, doc, vec![Say::Ok(Value::Null)], stdin, argv.len() == 2);
        assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}: {out}");
        assert_eq!(kinds(&requests), ["review", "review_action"], "{stdin:?}");
        (requests[1].clone(), out)
    };
    let guided = ["review", JOB];
    let doc = audio_doc();
    let (entered, printed) = sent(&doc, &guided, "\n\ny\n");
    assert_eq!(entered["payload"], json!({"job": JOB, "action": "approve"}));
    let (typed, out) = sent(&doc, &guided, "k\n\ny\n");
    let keeps = json!({"t00-00801 audio 1": "keep"});
    let action = AudioOverride::Keep { order: Some(0), default: false };
    let audio = vec![AudioTrackOverride { title: 2, stream: 1, action }];
    let holds = Overrides { stays: Stays { audio, subtitles: vec![] }, ..Overrides::default() };
    let approval = json!({"job": JOB, "action": "approve", "overrides": holds, "named": keeps});
    assert_eq!(typed["payload"], approval);
    let again = format!("lazymkvctl review {JOB} --answer \"{KEY} audio 1=keep\" --yes\n");
    assert_eq!(out, printed.replace(&format!("lazymkvctl review {JOB} --yes\n"), &again));
    assert!(out.contains(&again), "{out}");
    // The same with `--answer`, and beside an answer that changes a track.
    let (typed, _) = sent(&doc, &["review", JOB, "--answer", "audio 1=keep", "--yes"], "");
    assert_eq!(typed["payload"], approval);
    let (typed, _) = sent(&doc, &guided, "k\nd\ny\n");
    assert_eq!(answers_in(&typed).0.audio.len(), 1);
    assert_eq!(named_in(&typed), named(&[("t00-00801 audio 1", "keep"), ("t00-00801 audio 8", "drop")]));

    // A show: Enter at the show, the season, the lines and the group names nothing, and neither does Enter after `e`.
    let doc = grouped_doc();
    for stdin in ["\n\n\n\n\n\n\ny\n", "\n\n\n\n\ne\n\n\n\n\n\n\ny\n"] {
        assert_eq!(named_in(&sent(&doc, &guided, stdin).0), vec![], "{stdin:?}");
    }
    // The show, the season and a line as typed; a group's standing word for each title.
    let (typed, _) = sent(&doc, &guided, "1\n3\n12-13\n\n\nr\n\ny\n");
    let group = [("t00-00801 sub 4", "regular"), ("t01-00802 sub 4", "regular"), ("t02-00803 sub 4", "regular")];
    let line = ("t00-00801 episode", "12-13");
    let first = [("identity", "tv 900401"), ("season", "3"), line, group[0], group[1], group[2]];
    assert_eq!(named_in(&typed), named(&first));
    // But not for a title that is not wanted, whichever it is: it gets no track answer.
    let (typed, _) = sent(&doc, &guided, "\n\n\nn\n\nr\n\ny\n");
    assert_eq!(named_in(&typed), named(&[group[0], ("t01-00802 episode", "not_wanted"), group[2]]));
    let (typed, _) = sent(&doc, &guided, "\n\nn\n\n\nr\n\ny\n");
    assert_eq!(named_in(&typed), named(&[("t00-00801 episode", "not_wanted"), group[1], group[2]]));
    // After `e` the one title whose word was typed.
    let (typed, _) = sent(&doc, &guided, "\n\n\n\n\ne\n\n\nr\n\n\n\ny\n");
    assert_eq!(named_in(&typed), named(&[group[1]]));

    // Enter on a proposal sends its word, and names it only when the user typed the cut's name.
    let (entered, _) = sent(&proposed_doc(["feature", "feature"]), &guided, "\n\nExtended Cut\ny\n");
    assert_eq!(roles_in(&entered).len(), 2);
    assert_eq!(named_in(&entered), named(&[("t01-00802 title", "cut Extended Cut")]));
    // The show a copy hold sends unasked was not named.
    let mut doc = copied(show_doc());
    doc.points.retain(|point| point.kind != PointKind::Identity);
    let (typed, _) = sent(&doc, &guided, "\n16\n\n\n");
    assert_eq!(episodes_in(&typed).0, Some(SHOW));
    assert_eq!(named_in(&typed), named(&[("t00-00801 episode", "16")]));

    // A filed job stays as it is filed: nothing is sent.
    let mut doc = audio_doc();
    doc.held = HeldAs::Filed;
    for (argv, stdin) in [(&guided[..], "k\nk\n"), (&["review", JOB, "--answer", "audio 1=keep", "--yes"], "")] {
        let (code, out, err, requests) = review(argv, &doc, vec![], stdin, argv.len() == 2);
        assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]));
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    }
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

/// RF-R3: what is sent from a sheet brings back the sheet's stamp: an approval, a change of a filed job, and a discard,
/// with an identity to remember or without. Of two sheets it is the later one's. A sheet of an older engine has none,
/// and then nothing is sent for it. (`lazymkvctl discard` shows no sheet and sends none:
/// `discard_asks_with_the_size_and_sends_on_the_word`.)
#[test]
fn what_is_sent_brings_back_the_sheets_stamp() {
    let stamped = |mut doc: ReviewDoc, stamp: &str| {
        doc.stamp = Some(stamp.to_string());
        doc
    };
    let preview = || Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let done = || Say::Ok(Value::Null);
    let mut to_remember = held_for(vec![ReviewReason::FilmTooShort]);
    to_remember.not_ripped = 1;
    let another = Say::Ok(value_of(&stamped(other_show_doc(), "0c-0d")));
    let rows = [
        (rip_doc(), vec!["review", JOB, "--yes"], vec![done()], "", "review_action", "0a-0b"),
        (filed_doc(), vec!["review", JOB], vec![done()], "s\nc\ny\n", "review_action", "0a-0b"),
        (rip_doc(), vec!["review", JOB], vec![preview(), done()], "x\ndiscard\n", "discard", "0a-0b"),
        (to_remember, vec!["review", JOB], vec![preview(), done()], "\n\nr\ny\ndiscard\n", "discard", "0a-0b"),
        (show_doc(), vec!["review", JOB], vec![another, done()], "2\n\n\n\n\ny\n", "review_action", "0c-0d"),
    ];
    for (doc, argv, then, stdin, kind, stamp) in rows {
        let (code, out, err, requests) = review(&argv, &stamped(doc, "0a-0b"), then, stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{argv:?}: {out}");
        let last = requests.last().unwrap();
        assert_eq!((&last["type"], &last["payload"]["stamp"]), (&json!(kind), &json!(stamp)), "{argv:?}");
    }
    let (_, _, _, requests) = review(&["review", JOB, "--yes"], &rip_doc(), vec![done()], "", true);
    assert_eq!(requests[1]["payload"].get("stamp"), None, "{requests:?}");
}

#[test]
fn replace_asks_for_the_word_replace() {
    let doc = collision_doc();
    let asked = format!(
        "Replace moves the file now at {FINAL} into this job's replaced folder (kept until its retention ends) \
         and files this movie there. Type replace to go on, or anything else to choose again:"
    );
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "r\nreplace\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    let replaced = Overrides {
        collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::Replace, file: None }],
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
        collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }],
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
        collision: vec![CollisionAnswer { path: FINAL.to_string(), action: Collision::KeepBoth, file: None }],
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

/// The questions may take longer than the engine keeps a client that reads nothing. What is asked of it after them
/// still reaches it: the answers, and a discard.
#[test]
fn a_connection_dropped_during_the_questions_loses_nothing() {
    let doc = subtitles_doc();
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(answers_in(&requests[1]), sdh_and_commentary());
    assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");

    let preview = json!({"bytes": 41_300_000_000u64, "files": 3});
    let then = vec![Say::Ok(preview), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "s\nc\nx\ndiscard\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
    assert!(out.ends_with(&format!("{DISCARDED_LINE}\n")), "{out}");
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

/// The engine may have stopped by the time the questions are answered. The answers still stand in one line.
#[test]
fn an_engine_gone_after_the_questions_leaves_the_answers_in_one_line() {
    let (ipc, connector) = MemoryIpc::new();
    let server = peer(ipc, vec![Say::Ok(value_of(&subtitles_doc()))]);
    let once = Once(connector, Cell::new(false));
    let (code, out, err) = call(&["review", JOB], &once, "s\nc\ny\n", true);
    drop(once);
    assert_eq!((code, err.as_str()), (4, "lazymkvctl: no engine is running\n"));
    let line = format!("lazymkvctl review {JOB} --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes");
    assert!(out.ends_with(&format!("To give these answers again without the questions:\n{line}\n")), "{out}");
    assert_eq!(kinds(&server.join().unwrap().unwrap()), ["review"]);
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
    assert_eq!(requests[1]["id"], 1);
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
        assert!(err.starts_with("usage: lazymkvctl discard JOB [--yes] [--remember \"KIND ID\"]\n"), "{argv:?}: {err}");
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
                         \"identity\" for the movie, and \"collision\" for a file already in the library.\n";

#[test]
fn without_a_terminal_the_hint_names_the_new_ids() {
    let doc = titles_doc(["feature", "not_wanted"]);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(requests, vec![review_request()]);
    assert!(out.ends_with(HELD_HINT), "{out}");
    assert!(out.contains("\"title\" for a title") && out.contains("\"identity\" for the movie"), "{out}");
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
    assert_eq!(requests[1]["id"], 1);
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
                movie.\n";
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


const CUT_NAME_LINE: &str =
    "Name of this cut, 1 to 32 characters, for example Extended Cut or Director's Cut. Enter goes back:";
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
        group: Vec::new(),
        facts: Vec::new(),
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
        format!("title {key} is:  f the movie   c a named cut   n not wanted     [Enter = {enter}]\n")
    };
    assert!(out.contains(&asked(KEY, "f")), "{out}");
    assert!(out.contains(&asked(SECOND, "n")), "{out}");
    // The list says a cut as the sheet does, and the line that gives the answers again names only what differs.
    assert!(out.contains("Your answers:\n  title t01-00802: the cut \"Extended Cut\"\n"), "{out}");
    assert!(!out.contains("title t00-00801: the movie"), "{out}");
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
    assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]));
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
fn a_cut_name_that_is_too_long_is_asked_again() {
    let doc = titles_doc(["feature", "not_wanted"]);
    let too_long = "a".repeat(33);
    let stdin = format!("\nc\n{too_long}\nExtended Cut\ny\n");
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.matches(CUT_NAME_LINE).count(), 2, "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    let wanted = vec![(2, lazymkv_core::remembered::TitleRole::Feature), (3, the_cut())];
    assert_eq!(roles_in(&requests[1]), wanted);
    // The input ending at the name asks nothing of the engine.
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\nc\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(out.ends_with(&format!("{CUT_NAME_LINE}\nNothing was changed.\n")), "{out}");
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
    assert_eq!(requests[1], json!({"v": 1, "type": "review_action", "id": 1,
                                   "payload": {"job": JOB, "action": "approve"}}));
    assert!(out.contains("Your answers change nothing: the job would file as it stands.\n"), "{out}");
    // An answer equal to how the title stands is no change either, but it is one the user named (KP3-R9).
    let (_, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\nn\ny\n", true);
    let named = json!({"t00-00801 title": "feature", "t01-00802 title": "not_wanted"});
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve", "named": named}));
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

/// A TV job whose titles point has no item and cannot be answered yet, as a TV plan held after its copy is.
fn tv_doc() -> ReviewDoc {
    let mut doc = doc_of(Vec::new(), Vec::new());
    doc.tv = true;
    let mut point = titles_point(&[]);
    point.answerable = false;
    doc.points = vec![point];
    doc
}

/// The only-discard question is gone (phase 4 pull request 3, Task 4): a TV job is asked as any job is, and a point
/// that cannot be answered yet is shown and not asked, so the last question is the first one.
#[test]
fn a_tv_job_is_asked_as_any_job_is() {
    let doc = tv_doc();
    for stdin in ["n\n", "\n", ""] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}");
        assert_eq!(requests, vec![review_request()], "{stdin:?}");
        assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
        assert!(out.ends_with("Nothing was changed.\n"), "{stdin:?}: {out}");
        assert!(!out.contains(DISCARD_LINE), "{out}");
    }
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "n\n", true);
    assert_eq!(out.matches("File it now?").count(), 1, "{out}");
    // `x` at the last question goes on to the discard question, which wants the word `discard`.
    let preview = Say::Ok(json!({"bytes": 2_000_000_000u64, "files": 3}));
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![preview, Say::Ok(Value::Null)], "x\ndiscard\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
    assert!(out.contains("Type discard to go on:"), "{out}");
    assert!(out.ends_with(&format!("{DISCARDED_LINE}\n")), "{out}");
}

/// Without a terminal a TV job's sheet ends with how to answer it, as any held job's does.
#[test]
fn a_tv_job_without_a_terminal_says_how_to_answer_it() {
    let doc = tv_doc();
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "x\n", false);
    assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]));
    assert!(out.starts_with(&format!("{}\n", review_doc::render(&doc))), "{out}");
    assert!(out.contains("To answer it, run lazymkvctl review made-up-1 at a terminal"), "{out}");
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

/// Phase 4's sentence 4, on a list with no default.
const QUESTION_4_AS_IT_IS: &str = "Which movie or show is this? Type a number from the list, a name to search TMDb \
                                   for, or \"movie\" or \"tv\" and a TMDb ID.     [Enter = leave it as it is]";

fn candidate(kind: TmdbKind, id: i64, title: &str, year: Option<i32>) -> IdentityCandidate {
    IdentityCandidate { kind, id, title: title.to_string(), year, last_filed: false, by_label: false }
}

/// The identity point of the sheet: it is answered by the ID `identity`.
fn identity_point() -> Point {
    Point {
        kind: PointKind::Identity,
        reasons: vec![ReviewReason::IdentityAmbiguous],
        title_key: None,
        sentence: "Which movie: made-up sentence.".to_string(),
        answerable: true,
        items: vec!["identity".to_string()],
        group: Vec::new(),
        facts: Vec::new(),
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
    // The sheet asked again for the picked film (PU-1), then the approval.
    let then = || vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then(), "3\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(identity_in(&requests[2]), the_film(33));
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 1, "{out}");
    assert!(out.contains("3. movie   Made Up Three   TMDb 33\n"), "the sheet shows the list: {out}");
    // The list before the question names the film that was picked, and the line that gives it again has the film
    // form, not the number.
    assert!(out.contains("Your answers:\n  the movie: Made Up Three, TMDb 33\n"), "{out}");
    let one_line = format!("lazymkvctl review {JOB} --answer \"identity=movie 33\" --yes");
    assert!(out.contains(&format!("To give these answers again without the questions:\n{one_line}\n")), "{out}");
    assert!(out.ends_with(&format!("{one_line}\n{ACCEPTED}\n")), "{out}");
    // A number outside the list is no choice.
    let (code, out, _, requests) = review(&["review", JOB], &doc, then(), "0\n4\n1\ny\n", true);
    assert_eq!(code, 0);
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 3, "{out}");
    assert_eq!(out.matches("That is not one of the choices.\n").count(), 2, "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(identity_in(&requests[2]), the_film(11));
}

#[test]
fn a_typed_name_searches_tmdb_and_a_number_picks_from_its_results() {
    let doc = identity_doc(vec![candidate(TmdbKind::Movie, 11, "Made Up One", Some(2001))]);
    let results = found(&[("movie", 500, "Made Up", Some(2000)), ("tv", 501, "Made Up Show", Some(1999)),
                          ("movie", 502, "Made Up Again", None)]);
    let then = vec![results, Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "made up\n3\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "identity_search", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "query": "made up"}));
    // The rows are sentence 3's, numbered from 1, and the question is asked again after them.
    let rows = "1. movie   Made Up (2000)   TMDb 500\n2. TV show   Made Up Show (1999)   TMDb 501\n\
                3. movie   Made Up Again   TMDb 502\n";
    assert!(out.contains(&format!("{rows}{QUESTION_4_AS_IT_IS}\n")), "{out}");
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 2, "{out}");
    // The number picks from the search, not from the sheet's list (whose number 1 is film 11).
    assert_eq!(identity_in(&requests[3]), the_film(502));
    // Nothing but the picked film is sent: the search saved nothing.
    let (overrides, labels) = answers_in(&requests[3]);
    assert!(labels.is_empty() && overrides.titles.is_empty() && overrides.audio.is_empty());
    // A second search replaces the list; its number 1 is its own first row.
    let first = found(&[("movie", 1, "First", None)]);
    let second = found(&[("movie", 2, "Second", None)]);
    let then = vec![first, second, Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (_, _, _, requests) = review(&["review", JOB], &doc, then, "one\ntwo\n1\ny\n", true);
    assert_eq!(kinds(&requests), ["review", "identity_search", "identity_search", "review", "review_action"]);
    assert_eq!(identity_in(&requests[4]), the_film(2));
}

#[test]
fn only_the_first_ten_results_of_a_search_are_listed_and_picked() {
    let doc = identity_doc(Vec::new());
    let rows: Vec<(&str, i64, &str, Option<i32>)> = (1..=12).map(|id| ("movie", 600 + id, "Row", None)).collect();
    let then = vec![found(&rows), Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "row\n11\n10\ny\n", true);
    assert_eq!(code, 0);
    assert!(out.contains("10. movie   Row   TMDb 610\n"), "{out}");
    assert!(!out.contains("11. movie"), "{out}");
    assert_eq!(out.matches("That is not one of the choices.\n").count(), 1, "{out}");
    assert_eq!(identity_in(&requests[3]), the_film(610));
}

#[test]
fn movie_and_an_id_is_taken_as_typed() {
    let doc = identity_doc(three_listed());
    for (typed, id) in [("movie 777", 777), ("MOVIE   778", 778), ("  movie 779  ", 779)] {
        let stdin = format!("{typed}\ny\n");
        let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
        let (code, out, _, requests) = review(&["review", JOB], &doc, then, &stdin, true);
        assert_eq!(code, 0, "{typed:?}");
        // No search: TMDb is asked about the ID by the engine, for the sheet and when it takes the answer.
        assert_eq!(kinds(&requests), ["review", "review", "review_action"], "{typed:?}");
        assert_eq!(identity_in(&requests[2]), the_film(id), "{typed:?}");
        let one_line = format!("--answer \"identity=movie {id}\" --yes\n");
        assert!(out.contains(&one_line), "{typed:?}: {out}");
        assert!(out.contains(&format!("Your answers:\n  the movie: TMDb {id}\n")), "{typed:?}: {out}");
    }
    // "movie" with anything but an ID is a name to search for.
    let then = vec![found(&[]), Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (_, _, _, requests) = review(&["review", JOB], &doc, then, "movie night\nmovie 5\ny\n", true);
    assert_eq!(kinds(&requests), ["review", "identity_search", "review", "review_action"]);
    assert_eq!(requests[1]["payload"]["query"], "movie night");
}

/// Phase 4 lifts sentence 9: a TV row of the list is a choice. On a film's sheet it asks the season and the sheet for
/// that show (design part 8.2).
#[test]
fn a_tv_row_is_a_choice() {
    // The sheet's list: its number 2 is a TV show.
    let doc = identity_doc(three_listed());
    let mut sheet = show_doc();
    sheet.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 22 });
    let then = vec![Say::Ok(value_of(&sheet))];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "2\n3\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 1, "{out}");
    assert!(!out.contains("That is a TV show"), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 22}, "season": 3});
    assert_eq!(requests[1]["payload"], asked);
}

#[test]
fn a_search_with_no_result_and_a_search_tmdb_does_not_answer_ask_again() {
    let doc = identity_doc(Vec::new());
    let silent = Say::TmdbSilent("TMDb did not answer (made-up reason)");
    let then = vec![found(&[]), silent, Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let stdin = "no such film\nsecond try\nmovie 5\ny\n";
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, stdin, true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "identity_search", "identity_search", "review", "review_action"]);
    let nothing = format!("TMDb found nothing for \"no such film\".\n{QUESTION_4_AS_IT_IS}\n");
    assert!(out.contains(&nothing), "{out}");
    let silent = format!("TMDb did not answer (made-up reason).\n{QUESTION_4_AS_IT_IS}\n");
    assert!(out.contains(&silent), "{out}");
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 3, "{out}");
    assert_eq!(identity_in(&requests[4]), the_film(5));
    // A list that was shown before stays the one a number picks from.
    let doc = identity_doc(three_listed());
    let then = vec![found(&[]), Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (_, _, _, requests) = review(&["review", JOB], &doc, then, "zzz\n3\ny\n", true);
    assert_eq!(identity_in(&requests[3]), the_film(33));
    // Any other refusal of the search ends the review with the engine's words. The code says which it is, not the text.
    for refused in ["no job made-up-1", "TMDb did not answer (made-up reason)"] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Error(refused)], "zzz\ny\n", true);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert_eq!(kinds(&requests), ["review", "identity_search"]);
        assert!(!out.contains(ACCEPTED), "{out}");
    }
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
    assert!(out.ends_with(&format!("{QUESTION_4_AS_IT_IS}\nNothing was changed.\n")), "{out}");
    // Nor after a search: the search is asked, and no answer is sent.
    let then = vec![found(&[("movie", 1, "A", None)])];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "a\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "identity_search"]));
    assert!(out.ends_with(&format!("{QUESTION_4_AS_IT_IS}\nNothing was changed.\n")), "{out}");
}

#[test]
fn the_identity_is_asked_before_the_titles_and_the_tracks() {
    let mut doc = subtitles_doc();
    let title = title_item(KEY, 2, "feature");
    let titles = titles_point(&[&title]);
    doc.points.splice(0..0, [identity_point(), titles]);
    doc.titles[0].items.insert(0, title);
    doc.identity.candidates = three_listed();
    // Another film picked where the titles are asked: the sheet is asked again for it (T44-E7).
    let mut again = doc.clone();
    again.identity.tmdb = the_film(33);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\n\ns\nc\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.starts_with(&review_doc::render(&doc)), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let (overrides, _) = answers_in(&requests[2]);
    assert_eq!(overrides.identity, the_film(33));
    assert_eq!(overrides.subtitles.len(), 2);
    let title_at = out.find(&review_doc::question(&doc.titles[0].items[0])).unwrap();
    let track_at = out.find(&review_doc::question(&doc.titles[0].items[1])).unwrap();
    let identity_at = out.find(QUESTION_4_AS_IT_IS).unwrap();
    assert!(identity_at < title_at && title_at < track_at, "{out}");
    assert_eq!(out.matches(QUESTION_4_AS_IT_IS).count(), 1, "{out}");
    // The line that gives the answers again names the identity first.
    let again = format!(
        "--answer \"identity=movie 33\" --answer \"{KEY} sub 9=sdh\" --answer \"{KEY} sub 10=commentary\" --yes"
    );
    assert!(out.contains(&again), "{out}");
    // A filed job is asked the identity too, and refinalises with it.
    let mut filed = doc.clone();
    filed.held = HeldAs::Filed;
    let then = vec![Say::Ok(value_of(&filed)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &filed, then, "movie 44\n\n\n\ny\n", true);
    assert_eq!(code, 0);
    let title_question = review_doc::question(&filed.titles[0].items[0]);
    assert!(out.find(QUESTION_4_AS_IT_IS).unwrap() < out.find(&title_question).unwrap(), "{out}");
    assert_eq!(answers_in_action(&requests[2], "refinalise").0.identity, the_film(44));
    // A job whose sheet has no identity point asks no identity.
    let (_, out, _, _) = review(&["review", JOB], &subtitles_doc(), vec![Say::Ok(Value::Null)], "s\nc\ny\n", true);
    assert!(!out.contains("Which movie is this?"), "{out}");
}

#[test]
fn the_one_line_form_takes_an_identity() {
    let doc = identity_doc(three_listed());
    // The guided form alone asks the sheet again for the picked film (PU-1).
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (_, _, _, guided) = review(&["review", JOB], &doc, then, "3\ny\n", true);
    for word in ["movie 33", "3"] {
        let given = format!("identity={word}");
        let argv = ["review", JOB, "--answer", &given, "--yes"];
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{ACCEPTED}\n").as_str()), "{word}");
        assert_eq!(kinds(&requests), ["review", "review_action"], "{word}");
        assert_eq!(requests[1]["payload"], guided[2]["payload"], "{word}");
    }
    // Without --yes the answer is shown and nothing is sent.
    let argv = ["review", JOB, "--answer", "identity=movie 33"];
    let (code, out, _, requests) = review(&argv, &doc, vec![], "", false);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(out.contains("--answer \"identity=movie 33\" --yes"), "{out}");
    // A number off the list is refused before anything is sent, on a job with several titles too.
    let mut two = titles_doc(["feature", "feature"]);
    two.identity.candidates = three_listed();
    let refusals = [("9", "9 is not a number of the list (it has 3)")];
    for (word, refusal) in refusals {
        let given = format!("identity={word}");
        let argv = ["review", JOB, "--answer", &given, "--yes"];
        let (code, out, err, requests) = review(&argv, &two, vec![], "", false);
        assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]), "{word}");
        assert!(err.contains(refusal) && !err.contains("several titles"), "{word}: {err}");
    }
    // A TV row of the list is an answer since phase 4 pull request 3 (Task 5, T43-R7). On a film's sheet the sheet for
    // the show is asked first (Task 10, design part 8.2), and the answer is sent as that show's ID.
    let argv = ["review", JOB, "--answer", "identity=2", "--yes"];
    let then = vec![Say::Ok(value_of(&show_doc())), Say::Ok(Value::Null)];
    let (code, _, err, requests) = review(&argv, &two, then, "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 22}}));
    assert_eq!(identity_in(&requests[2]), Some(TmdbIdentity { kind: TmdbKind::Tv, id: 22 }));
}

/// PU14-S6: the label is searched again for each sheet, so with `--yes` a number of one of its rows is refused, with
/// the film the number means now and how to give it. Without `--yes` the printed line names the film's ID, so it
/// stands.
#[test]
fn a_number_of_a_labels_row_is_not_sent_unseen() {
    let mut listed = three_listed();
    listed.push(IdentityCandidate { by_label: true, ..candidate(TmdbKind::Movie, 44, "Made Up Four", Some(2004)) });
    let doc = identity_doc(listed);
    let argv = ["review", JOB, "--answer", "identity=4", "--yes"];
    let (code, out, err, requests) = review(&argv, &doc, vec![], "", false);
    assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]));
    let says = "4 is a row found by the disc's label, and that search is made again for each sheet, so its number can \
                mean another movie. It is now: 4. movie   Made Up Four (2004)   TMDb 44. To take that one, give \
                --answer \"identity=movie 44\"";
    assert!(err.contains(says), "{err}");
    let (code, out, err, requests) = review(&argv[..4], &doc, vec![], "", false);
    assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]));
    assert!(out.contains("--answer \"identity=movie 44\" --yes"), "{out}");
    // Its own ID, and a number of the name's rows, are sent as before.
    for (given, id) in [("identity=movie 44", 44), ("identity=1", 11)] {
        let argv = ["review", JOB, "--answer", given, "--yes"];
        let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str()), (0, ""), "{given}");
        assert_eq!(identity_in(&requests[1]), Some(TmdbIdentity { kind: TmdbKind::Movie, id }), "{given}");
    }
}

#[test]
fn a_refusal_of_the_engine_is_printed_and_exits_1() {
    let doc = identity_doc(three_listed());
    for refused in [
        "TMDb did not answer (made-up reason), so movie 33 could not be checked; nothing was changed",
        "TMDb has no movie 33; nothing was changed",
    ] {
        let then = vec![Say::Ok(value_of(&doc)), Say::Error(refused)];
        let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\ny\n", true);
        assert_eq!((code, err), (1, format!("lazymkvctl: {refused}\n")));
        assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
        assert_eq!(identity_in(&requests[2]), the_film(33));
        assert!(out.contains(QUESTION_4_AS_IT_IS) && !out.contains(ACCEPTED), "{out}");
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
    assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]));
}

/// Two titles that both stand as the film, so both are filed at one path.
fn rivals_doc() -> ReviewDoc {
    titles_doc(["feature", "feature"])
}

#[test]
fn titles_left_as_they_stand_at_one_path_are_said_before_and_after_filing() {
    let before = format!(
        "Not answered: which title is the movie. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n"
    );
    let held = "Accepted. The job will be held again until which title is the movie is answered.\n";
    let (code, out, err, requests) =
        review(&["review", JOB], &rivals_doc(), vec![Say::Ok(Value::Null)], "\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert!(out.contains(&before), "{out}");
    assert!(out.ends_with(held) && !out.contains(ACCEPTED), "{out}");
    // An extra is not the film, so only one title is.
    let mut with_an_extra = rivals_doc();
    with_an_extra.titles[1].role = "extra".to_string();
    with_an_extra.titles[1].items[0].stands = "extra".to_string();
    let (_, out, _, _) = review(&["review", JOB], &with_an_extra, vec![Say::Ok(Value::Null)], "\n\ny\n", true);
    assert!(!out.contains("Not answered") && out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    // The film and a named cut: nothing is left unanswered.
    let (_, out, _, _) =
        review(&["review", JOB], &rivals_doc(), vec![Say::Ok(Value::Null)], "f\nc\nExtended Cut\ny\n", true);
    assert!(!out.contains("Not answered") && !out.contains("held again"), "{out}");
    assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
}

/// T35-R3: `--answer ... --yes` says the job will be held again for the open titles point, as the guided form does.
#[test]
fn the_one_line_form_says_an_approval_will_be_held_again_for_open_titles() {
    let mut doc = rivals_doc();
    let track = item(ItemKind::Subtitle, format!("{KEY} sub 9"), Some(9), "regular", None, &SUBTITLE_WORDS);
    doc.titles[0].items.push(track);
    let answer = format!("{KEY} sub 9=sdh");
    let held = "Accepted. The job will be held again until which title is the movie is answered.\n";
    let argv = ["review", JOB, "--answer", &answer, "--yes"];
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out.as_str()), (0, "", held));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
}

#[test]
fn the_one_line_form_with_nothing_left_open_says_queued_to_file() {
    let doc = subtitles_doc();
    let answer = format!("{KEY} sub 9=sdh");
    let argv = ["review", JOB, "--answer", &answer, "--yes"];
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out), (0, "", format!("{ACCEPTED}\n")));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
}

#[test]
fn an_open_identity_left_as_it_is_without_a_final_path_is_said_before_and_after_filing() {
    let mut doc = identity_doc(three_listed());
    doc.identity.tmdb = None;
    doc.titles[0].final_path = None;
    let before =
        format!("Not answered: which movie this is. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n");
    let held = "Accepted. The job will be held again until which movie this is is answered.\n";
    let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains(&before), "{out}");
    assert!(out.ends_with(held), "{out}");
    // A film picked: nothing is left unanswered.
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (_, out, _, _) = review(&["review", JOB], &doc, then, "1\ny\n", true);
    assert!(!out.contains("Not answered") && out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
}

/// That the film is not known is said also when every title is answered as not wanted, but not when each of them
/// already stands so.
#[test]
fn an_open_identity_is_said_also_when_no_title_is_kept() {
    let of_no_film = |stands: &str| {
        let mut doc = titles_doc([stands, stands]);
        doc.points.insert(0, identity_point());
        (doc.identity.candidates, doc.identity.tmdb) = (three_listed(), None);
        for title in &mut doc.titles {
            (title.role, title.final_path) = (stands.to_string(), None);
        }
        doc
    };
    let said = "Not answered: which movie this is. Filing now would hold the job again.\n";
    let (_, out, _, _) = review(&["review", JOB], &of_no_film("feature"), vec![], "\nn\nn\n", true);
    assert!(out.contains(&format!("{said}{FILE_IT_NOW_LINE}\n")), "{out}");
    let (_, out, _, _) = review(&["review", JOB], &of_no_film("not_wanted"), vec![], "\n\n\n", true);
    assert!(!out.contains("which movie this is"), "{out}");
}

/// LF-R6: the sheet of a film whose library folder is gone does not show the path in it. The film is known, so it is
/// not what holds the job.
#[test]
fn a_known_film_without_a_path_for_its_folder_is_not_said_to_be_unanswered() {
    let mut doc = identity_doc(three_listed());
    doc.titles[0].final_path = None;
    let new = "Made Up (2000) {tmdb-11}".to_string();
    doc.folder = Some(DocFolder { found: vec![], gone: None, using: None, new, another: false });
    let (code, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
    assert_eq!(code, 0);
    assert!(!out.contains("which movie this is"), "{out}");
}

/// A final path can hold a name that somebody gave a folder of the library. The terminal is shown it without the
/// characters that move its cursor or hide text; the answer names the path as it is.
#[test]
fn hiding_characters_of_a_path_are_not_printed() {
    let path = "M:/Movies/Made\u{202e} Up (2000)/Made\u{202e} Up (2000) - 2160p.mkv";
    let mut doc = collision_doc();
    doc.titles[0].final_path = Some(path.to_string());
    let colliding = &mut doc.titles[0].items[0];
    (colliding.path, colliding.describe) = (Some(path.to_string()), path.to_string());
    let mut other = doc.titles[0].clone();
    (other.key, other.items) = ("t01-00802".to_string(), Vec::new());
    doc.titles.push(other);
    // Left unanswered, then answered with `replace`, which says once more what is replaced.
    let left = format!("Not answered: the file at {FINAL}. Filing now would hold the job again.\n");
    let replaced = format!("Replace moves the file now at {FINAL} into this job's replaced folder");
    for (typed, said, sent) in [("\ny\n", left, Value::Null), ("r\nreplace\ny\n", replaced, json!(path))] {
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], typed, true);
        assert_eq!(code, 0);
        assert!(!out.contains('\u{202e}'), "{out:?}");
        assert!(out.contains("Title t00-00801 (files as Made Up (2000) - 2160p.mkv):\n"), "{out}");
        assert!(out.contains(&said), "{out}");
        assert_eq!(requests[1]["payload"]["overrides"]["collision"][0]["path"], sent);
    }
}

/// `doc` as it is while no library folder for its kind is set: its titles have no file to go to.
fn without_a_folder(mut doc: ReviewDoc) -> ReviewDoc {
    doc.no_library_folder = true;
    for title in &mut doc.titles {
        title.final_path = None;
    }
    doc
}

/// With no Movies folder set, an approval is taken and the job is held again: the guided form says so before the last
/// question, in place of the line that the job would file, and after the approval.
#[test]
fn a_film_with_no_movies_folder_is_said_to_be_held_again() {
    let doc = without_a_folder(doc_of(Vec::new(), Vec::new()));
    let before = format!("No Movies folder is set. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}\n");
    let held = "Accepted. The job will be held again until a Movies folder is set.\n";
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "y\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert!(out.contains(&before) && !out.contains(super::NO_CHANGE), "{out}");
    assert!(out.ends_with(held) && !out.contains(ACCEPTED), "{out}");
    // The one-line form says it after the approval, beside what is left unanswered.
    let doc = without_a_folder(collision_doc());
    let (code, out, _, _) = review(&["review", JOB, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
    let unanswered = format!("Accepted. The job will be held again until the file at {FINAL} is answered.\n");
    assert_eq!((code, out), (0, format!("{unanswered}{held}")));
}

/// A show's sheet names the Shows folder, in the guided form too.
#[test]
fn a_show_with_no_shows_folder_is_said_to_be_held_again() {
    let mut doc = without_a_folder(show_doc());
    doc.points.clear();
    doc.show.as_mut().unwrap().naming = None;
    let held = "Accepted. The job will be held again until a Shows folder is set.\n";
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "y\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review_action"]));
    let before = format!("No Shows folder is set. Filing now would hold the job again.\n{FILE_IT_NOW_LINE}");
    assert!(out.contains(&before), "{out}");
    assert!(out.ends_with(held) && !out.contains(ACCEPTED), "{out}");
}

/// A title with no path is no question about the film when the job knows its film: only the folder is missing, or it
/// was when the job was decided.
#[test]
fn a_known_film_with_no_final_path_is_not_asked_for_again() {
    let mut set_since = identity_doc(three_listed());
    set_since.titles[0].final_path = None;
    for doc in [without_a_folder(set_since.clone()), set_since] {
        let (code, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
        assert_eq!(code, 0);
        assert!(!out.contains("which movie this is"), "{out}");
        assert_eq!(out.contains("until a Movies folder is set."), doc.no_library_folder, "{out}");
    }
}

#[test]
fn a_number_off_the_list_says_how_to_search_for_a_name_that_is_a_number() {
    let doc = identity_doc(three_listed());
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "1917\n1\ny\n", true);
    assert_eq!(code, 0);
    let said = "That is not one of the choices.\nTo search TMDb for a name that is a number, add a word to it, or \
                type \"movie\" and its TMDb ID.\n";
    assert!(out.contains(&format!("{said}{QUESTION_4_AS_IT_IS}\n")), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(identity_in(&requests[2]), the_film(11));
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
    let printed = format!("{}\n{}\n{QUESTION_4_AS_IT_IS}\n", row(1, rows[0]), row(2, rows[1]));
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

/// `titles_doc` with the proposals of a held film's rivals: the first title the film, the second a cut.
fn proposed_doc(stands: [&str; 2]) -> ReviewDoc {
    let mut doc = titles_doc(stands);
    doc.titles[0].items[0].proposed = Some("feature".to_string());
    doc.titles[1].items[0].proposed = Some("cut".to_string());
    doc
}

/// T44-R7: Enter takes the proposal; a proposed cut asks its name; the line that gives the answers again names both
/// titles, since a proposed film is sent as a word even where it already stands.
#[test]
fn enter_takes_a_proposed_film_and_asks_a_proposed_cuts_name() {
    use lazymkv_core::remembered::TitleRole;
    let doc = proposed_doc(["feature", "feature"]);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\nExtended Cut\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, the_cut())]);
    assert_eq!(out.matches(CUT_NAME_LINE).count(), 1, "{out}");
    let one_line = format!(
        "lazymkvctl review {JOB} --answer \"{KEY} title=feature\" --answer \"{SECOND} title=cut Extended Cut\" --yes"
    );
    assert!(out.contains(&format!("To give these answers again without the questions:\n{one_line}\n")), "{out}");
    // The line, given back word for word, sends the same request.
    let words = shell_words(&one_line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, _, err, again) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(but_for_named(&again[1]), but_for_named(&requests[1]));
}

/// `proposed_doc` with the identity question open over `three_listed`, built for the plan's film 900001.
fn proposed_with_identity() -> ReviewDoc {
    let mut doc = proposed_doc(["feature", "feature"]);
    doc.points.insert(0, identity_point());
    doc.identity.candidates = three_listed();
    doc
}

/// T44-E7: at a held film's sheet, a film picked that is not the one the sheet was built for asks the sheet again
/// for that film, prints it, and asks the titles from it: Enter sends what the second sheet proposes. Enter at the
/// identity question, or the sheet's own film, asks nothing again.
#[test]
fn another_film_picked_at_a_held_films_sheet_asks_the_sheet_again_for_it() {
    use lazymkv_core::remembered::TitleRole;
    let doc = proposed_with_identity();
    // The sheet for film 11: the proposals the other way round.
    let mut again = proposed_doc(["feature", "feature"]);
    again.identity.tmdb = the_film(11);
    again.titles[0].items[0].proposed = Some("cut".to_string());
    again.titles[1].items[0].proposed = Some("feature".to_string());
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "1\n\nExtended Cut\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 11}}));
    assert!(out.contains(&format!("\n\n{}\n", review_doc::render(&again))), "the second sheet is printed: {out}");
    assert_eq!(identity_in(&requests[2]), the_film(11));
    assert_eq!(roles_in(&requests[2]), vec![(2, the_cut()), (3, TitleRole::Feature)]);
    // The questions are the second sheet's: its proposed cut is asked first.
    let first_question = review_doc::question(&again.titles[0].items[0]);
    assert!(first_question.ends_with("[Enter = c]"), "{first_question}");
    assert!(out.contains(&format!("{first_question}\n{CUT_NAME_LINE}\n")), "{out}");
    // Enter at the identity question asks nothing again: the first sheet's proposals are sent.
    let then = vec![Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "\n\n\nExtended Cut\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, the_cut())]);
    // The sheet's own film typed again asks nothing again either.
    let then = vec![Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "movie 900001\n\n\nExtended Cut\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, the_cut())]);
}

/// T44-E7: the engine's refusal of the second `review` is printed and exits 1, as on a show's sheet; nothing is sent.
#[test]
fn a_refused_sheet_for_another_film_exits_1_and_sends_nothing() {
    let doc = proposed_with_identity();
    let then = vec![Say::Error("job made-up-1 is not held")];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "1\n\n\ny\n", true);
    assert_eq!((code, err), (1, "lazymkvctl: job made-up-1 is not held\n".to_string()), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    assert!(!out.contains(ACCEPTED), "{out}");
}

/// What the guided review says of a job held for its film's length whose sheet does not ask which film it is.
const ANOTHER_FILM: &str =
    "If this disc holds another movie, press Ctrl+C and run: lazymkvctl review made-up-1 --all";

/// `titles_doc` of a job held for `reasons`, which its titles point carries.
fn held_for(reasons: Vec<ReviewReason>) -> ReviewDoc {
    let mut doc = titles_doc(["feature", "not_wanted"]);
    doc.points[0].reasons = reasons.clone();
    doc.reasons = reasons;
    doc
}

/// PU-1: a wrong film found for the disc is a likely cause of the hold, and the sheet asks only about the titles. The
/// guided review says once, before its first question, how to name another film; only the sheet was asked for by then.
#[test]
fn a_job_held_for_its_films_length_is_told_how_to_name_another_film() {
    let doc = held_for(vec![ReviewReason::FilmTooShort]);
    let first = review_doc::question(&doc.titles[0].items[0]);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.starts_with(&format!("{}\n{ANOTHER_FILM}\n{first}\n", review_doc::render(&doc))), "{out}");
    assert_eq!(out.matches(ANOTHER_FILM).count(), 1, "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    // The input ends at the first question, as with Ctrl+C there: nothing was sent.
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(ANOTHER_FILM), "{out}");
    assert_eq!(requests, vec![review_request()]);
}

/// PU-1: a sheet that says to discard the job and remember the film counts the title that was not ripped, so `r` does
/// just that on a plain `review JOB`, where no film was asked or named: it remembers the film the sheet is about.
/// Without that count the last question is the usual one.
#[test]
fn r_remembers_the_film_of_a_job_held_for_its_length() {
    let mut doc = held_for(vec![ReviewReason::FilmTooShort]);
    doc.not_ripped = 1;
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let then = vec![preview, Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n\nr\ny\ndiscard\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains("Which movie"), "{out}");
    let last = "File it now?  y yes   n not yet   x discard the job   r discard it and remember the movie     \
                [Enter = n]\n";
    let asked = "Discard the job and remember movie 900001?  y yes   n no     [Enter = n]\n";
    assert!(out.contains(&format!("{last}{asked}{ASKED_KNOWN}")), "{out}");
    assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
    assert_eq!(requests[2]["payload"], json!({"job": JOB, "remember": {"kind": "movie", "id": 900001}}));

    doc.not_ripped = 0;
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\nr\nn\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(out.contains(&format!("{FILE_IT_NOW_LINE}\nThat is not one of the choices.\n")), "{out}");
}

/// The line is for the guided questions only, and only where they do not ask which film it is.
#[test]
fn how_to_name_another_film_is_not_said_elsewhere() {
    let short = held_for(vec![ReviewReason::FilmTooShort]);
    let mut asks_the_film = short.clone();
    asks_the_film.points.insert(0, identity_point());
    let other_reason = held_for(vec![ReviewReason::TitleAmbiguous]);
    let title = format!("{KEY} title=feature");
    let cases: [(&str, &ReviewDoc, Vec<&str>, bool); 6] = [
        ("the identity question", &asks_the_film, vec!["review", JOB], true),
        ("another reason", &other_reason, vec!["review", JOB], true),
        ("--json", &short, vec!["review", JOB, "--json"], true),
        ("--answer", &short, vec!["review", JOB, "--answer", &title], true),
        ("--yes", &short, vec!["review", JOB, "--yes"], true),
        ("no terminal", &short, vec!["review", JOB], false),
    ];
    for (case, doc, argv, interactive) in cases {
        let (code, out, err, _) = review(&argv, doc, vec![Say::Ok(Value::Null)], "\n\n\nn\n", interactive);
        assert_eq!((code, err.as_str()), (0, ""), "{case}: {out}");
        assert!(!out.contains("If this disc holds another movie"), "{case}: {out}");
    }
}

/// The sheet of `doc` asked again for a film that runs far longer than the disc: its identity point says so (PU-1).
fn too_long_for(doc: &ReviewDoc) -> (ReviewDoc, String) {
    let mut again = doc.clone();
    let short = ShortFilm { seconds: 6360, runtime_min: 179 };
    again.identity.short = Some(short);
    let point = again.points.iter_mut().find(|point| point.kind == PointKind::Identity).unwrap();
    point.sentence = format!("Which movie: made-up sentence. {}", short_film_line(&short));
    let said = point.sentence.clone();
    (again, said)
}

/// PU-1: on a sheet that asks no titles the sheet is asked again for another film too, quietly: only its identity
/// sentence is printed, before the next question, and only when the disc is too short for that film.
#[test]
fn a_picked_film_that_is_too_long_for_the_disc_is_said_before_the_next_question() {
    let mut doc = the_identity_doc_with_tracks();
    doc.identity.candidates = three_listed();
    let (again, said) = too_long_for(&doc);
    let next = review_doc::question(&doc.titles[0].items[0]);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\ns\nc\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 33}}));
    let asked = format!("{}\n{QUESTION_4_AS_IT_IS}\n{said}\n{next}\n", review_doc::render(&doc));
    assert!(out.starts_with(&asked), "{out}");
    let answers = answers_in(&requests[2]).0;
    assert_eq!((answers.identity, answers.subtitles.len()), (the_film(33), 2));
    // A film that fits: the sheet is asked for all the same, and nothing is said.
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "3\ns\nc\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let asked = format!("{}\n{QUESTION_4_AS_IT_IS}\n{next}\n", review_doc::render(&doc));
    assert!(out.starts_with(&asked), "{out}");
}

/// The quiet request refused: as for a sheet that is printed again, the refusal is printed, it exits 1, no question
/// follows and nothing is sent.
#[test]
fn a_refused_quiet_request_for_another_film_exits_1_and_sends_nothing() {
    let mut doc = the_identity_doc_with_tracks();
    doc.identity.candidates = three_listed();
    let then = vec![Say::Error("job made-up-1 is not held")];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\ns\nc\ny\n", true);
    assert_eq!((code, err), (1, "lazymkvctl: job made-up-1 is not held\n".to_string()), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    assert_eq!(out, format!("{}\n{QUESTION_4_AS_IT_IS}\n", review_doc::render(&doc)));
}

/// A sheet asked again that holds no length, as when TMDb does not answer for the film, prints nothing, whatever its
/// identity point says, and the questions go on.
#[test]
fn a_sheet_asked_again_without_the_length_says_nothing_and_goes_on() {
    let mut doc = the_identity_doc_with_tracks();
    doc.identity.candidates = three_listed();
    let (mut again, said) = too_long_for(&doc);
    again.identity.short = None;
    let next = review_doc::question(&doc.titles[0].items[0]);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\ns\nc\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert!(!out.contains(&said), "{out}");
    let asked = format!("{}\n{QUESTION_4_AS_IT_IS}\n{next}\n", review_doc::render(&doc));
    assert!(out.starts_with(&asked), "{out}");
    assert_eq!(identity_in(&requests[2]), the_film(33));
}

/// A sheet that asks its titles is printed again whole (T44-E7), so its identity sentence is not said a second time.
#[test]
fn a_sheet_printed_again_whole_says_the_picked_film_is_too_long_once() {
    let doc = proposed_with_identity();
    let (again, _) = too_long_for(&doc);
    let line = "of a movie that runs 2 h 59 min.";
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(value_of(&again))], "1\n\nExtended Cut\n\nn\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    assert!(out.contains(&format!("\n\n{}\n", review_doc::render(&again))), "{out}");
    assert_eq!(out.matches(line).count(), 1, "{out}");
}

/// T44-R7: Enter on an empty name goes back to the title's question, which is printed again.
#[test]
fn enter_on_a_proposed_cuts_empty_name_goes_back_to_the_question() {
    use lazymkv_core::remembered::TitleRole;
    let doc = proposed_doc(["feature", "feature"]);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, TitleRole::Ignored)]);
    assert_eq!(out.matches(CUT_NAME_LINE).count(), 1, "{out}");
    assert_eq!(out.matches(&review_doc::question(&doc.titles[1].items[0])).count(), 2, "{out}");
}

/// T44-R7: a typed `c` with an empty name goes back to the question too, whether or not the item has a proposal.
#[test]
fn a_typed_c_with_an_empty_name_asks_the_question_again() {
    for doc in [titles_doc(["feature", "not_wanted"]), proposed_doc(["feature", "not_wanted"])] {
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "f\nc\n\n", true);
        assert_eq!((code, requests), (0, vec![review_request()]));
        assert_eq!(out.matches(CUT_NAME_LINE).count(), 1, "{out}");
        assert_eq!(out.matches(&review_doc::question(&doc.titles[1].items[0])).count(), 2, "{out}");
        assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    }
}

/// An item with no proposal: Enter keeps what stands and sends no word for it, as before.
#[test]
fn enter_on_an_item_with_no_proposal_sends_no_word() {
    let doc = titles_doc(["feature", "not_wanted"]);
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\nn\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(!out.contains("--answer"), "{out}");
}

/// A `proposed` word this lazymkvctl does not know (from a newer engine) is no proposal: the row and the question are
/// as for an item with none, and Enter sends no word for the title.
#[test]
fn an_unknown_proposed_word_is_no_proposal() {
    let mut doc = titles_doc(["feature", "feature"]);
    for title in &mut doc.titles {
        title.items[0].proposed = Some("made_up_word".to_string());
    }
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains(CUT_NAME_LINE), "{out}");
    assert_eq!(requests[1], json!({"v": 1, "type": "review_action", "id": 1,
                                    "payload": {"job": JOB, "action": "approve"}}));
    assert_eq!(out.matches("[Enter = leave unanswered]\n").count(), 2, "{out}");
    let again = format!("To give these answers again without the questions:\nlazymkvctl review {JOB} --yes\n");
    assert!(out.contains(&again), "{out}");
}

/// T44-R7: `--answer` takes no proposal by itself: the named title's cut, the other title's role as it stands.
#[test]
fn answer_takes_nothing_from_a_proposal() {
    use lazymkv_core::remembered::TitleRole;
    let doc = proposed_doc(["feature", "feature"]);
    let argv = ["review", JOB, "--answer", "t01-00802 title=cut Extended Cut", "--yes"];
    let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature), (3, the_cut())]);
    let argv = ["review", JOB, "--answer", "t00-00801 title=not_wanted", "--yes"];
    let (_, _, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Ignored), (3, TitleRole::Feature)]);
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
    assert!(!out.contains("Which movie is this?"), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
}

/// Sentence 19: the line after the engine's `ok` to an approval after the copy.
const EXTRACTED: &str = "Accepted. The titles are extracted from the copy now.";
/// Sentence 20: said at a copy hold when no title is given a role; nothing is sent.
const NO_TITLE_ANSWERED: &str = "Not answered: which title is the movie. Nothing is extracted until it is answered.";

/// A job held after its copy (T36-R19): two titles, neither standing as anything, each naming a clip of the copy to
/// play, and only the titles point to answer.
fn copy_hold_doc() -> ReviewDoc {
    let mut doc = titles_doc(["", ""]);
    doc.held = HeldAs::AfterCopy;
    doc.points[0].sentence = "Titles: the disc was copied whole. Say which title is the movie. Nothing is extracted \
                              until you do. Each title names a file of the copy to play."
        .to_string();
    for (title, clip) in doc.titles.iter_mut().zip(["00005", "00007"]) {
        title.role = String::new();
        title.final_path = None;
        title.segments = Some(clip.trim_start_matches('0').to_string());
        title.staged_path = Some(format!("S:/made-up/backup/BDMV/STREAM/{clip}.m2ts"));
    }
    doc
}

/// T36-R10, sentence 19: the guided run of a copy hold asks each title and nothing else, does not ask "File it now?",
/// sends the one title answered, and says the titles are extracted now. The one-line form says the same.
#[test]
fn a_copy_hold_asks_its_titles_and_says_they_are_extracted() {
    use lazymkv_core::remembered::TitleRole;
    let doc = copy_hold_doc();
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "f\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature)]);
    for each in doc.titles.iter().flat_map(|title| &title.items) {
        assert_eq!(out.matches(&review_doc::question(each)).count(), 1, "{out}");
    }
    assert!(!out.contains(FILE_IT_NOW_LINE) && !out.contains(ACCEPTED), "{out}");
    assert!(out.ends_with(&format!("{EXTRACTED}\n")), "{out}");
    let one = format!("{KEY} title=feature");
    let (code, out, err, requests) =
        review(&["review", JOB, "--answer", &one, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{EXTRACTED}\n").as_str()));
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Feature)]);
}

/// Sentence 20: a copy hold whose titles are all left unanswered says what is not answered, in place of a gate's
/// "Filing now would hold the job again", and sends nothing.
#[test]
fn a_copy_hold_with_its_titles_unanswered_sends_nothing() {
    let doc = copy_hold_doc();
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(requests, vec![review_request()]);
    assert!(out.contains(&format!("{NO_TITLE_ANSWERED}\n")), "{out}");
    assert!(!out.contains("Filing now would hold the job again") && !out.contains(FILE_IT_NOW_LINE), "{out}");
}

// ---- A show's sheet (phase 4 pull request 3, Task 10; design parts 8.1 to 8.5) ----

/// The show the sheet is built for, and a second show of the same name.
const SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900401 };
const OTHER_SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900402 };
/// The three titles of `show_doc`, by key, with their scan numbers, lengths and suggested episodes of season 3.
const SHOWN: [(&str, u32, u32, &[u32]); 3] =
    [("t00-00801", 3, 2650, &[12, 13]), ("t01-00802", 2, 1325, &[14]), ("t02-00803", 1, 1300, &[15])];
/// Sentence 12.
const EACH_TITLE_LINE: &str =
    "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted";
/// Sentence 4 with the list's default.
const QUESTION_4: &str = "Which movie or show is this? Type a number from the list, a name to search TMDb for, or \
                          \"movie\" or \"tv\" and a TMDb ID.     [Enter = 1]";
/// Sentence 17, on a show's sheet.
const FILE_IT_OR_REMEMBER: &str =
    "File it now?  y yes   n not yet   x discard the job   r discard it and remember the show     [Enter = n]";
/// Sentence 29's first half for `SHOW`.
const REMEMBERED_SHOW: &str =
    "Discarded. The disc is remembered as tv 900401: put it in again and it is planned as a show.";

/// The show block of `show_doc`: season 3 from the disc's name, TMDb's episodes 12 to 15 of 22 minutes, the
/// suggestions in the order of the playlists from episode 12, and the Shows folder's naming.
fn show_block() -> lazymkv_core::review_doc::DocShow {
    use lazymkv_core::review_doc::{DocEpisode, DocNaming, DocShow, SeasonFrom};
    let names = ["Twelve", "Thirteen", "Fourteen", "Fifteen"];
    let listed = (12..=15)
        .zip(names)
        .map(|(number, name)| DocEpisode { number, name: Some(format!("Made Up {name}")), minutes: Some(22) })
        .collect();
    let naming = DocNaming {
        root: "M:/Shows".to_string(),
        title: "Made Up".to_string(),
        year: Some(2005),
        tmdb: SHOW.id,
        tvdb: None,
        jellyfin10_compat: false,
        folder: None,
        season_folders: Default::default(),
    };
    DocShow {
        season: Some(3),
        season_from: SeasonFrom::Name,
        listed,
        tmdb_missing: None,
        order: lazymkv_core::plan::tv::SuggestOrder::Source,
        start: 12,
        first: None,
        after: Some(11),
        play_from: Some("S:/staging/made-up-1/rip".to_string()),
        naming: Some(naming),
    }
}

/// One title of `show_doc`: its episode item and its line, suggested.
fn show_title(show: &lazymkv_core::review_doc::DocShow, (key, scan, seconds, episodes): (&str, u32, u32, &[u32]))
    -> DocTitle
{
    let mut episode = item(ItemKind::Episode, format!("{key} episode"), None, "", None, &["episode", "not_wanted"]);
    episode.title = scan;
    episode.describe = format!("{}:{:02}   1 chapter   0.0 GB", seconds / 60, seconds % 60);
    let file = lazymkv_core::review_tv::episode_path(show, Some(3), episodes);
    let line = lazymkv_core::review_doc::EpisodeLine {
        season: Some(3),
        episodes: episodes.to_vec(),
        suggested: true,
        fits: Some(true),
        file,
        left_out: None,
        extra: false,
    };
    DocTitle {
        key: key.to_string(),
        scan_title: scan,
        seconds: Some(seconds),
        chapters: Some(1),
        bytes: Some(1_000),
        segments: None,
        staged_path: Some(format!("S:/staging/made-up-1/rip/{key}/title.mkv")),
        missing_from_copy: false,
        not_extracted: false,
        left_out: None,
        sound_not_listed: false,
        final_path: None,
        role: "episode".to_string(),
        items: vec![episode],
        episode: Some(line),
        tracks: Vec::new(),
    }
}

/// The design's example with three titles: a TV disc TheDiscDB does not know, held with its show open (two shows and
/// a film of one name, the first the default) and its three titles suggested as episodes 12-13, 14 and 15 of season 3.
fn show_doc() -> ReviewDoc {
    let show = show_block();
    let mut doc = doc_of(Vec::new(), Vec::new());
    doc.tv = true;
    doc.identity = DocIdentity {
        step: "tmdb_several".to_string(),
        confidence: 0.6,
        title: Some("Made Up".to_string()),
        year: Some(2005),
        tmdb: Some(SHOW),
        candidates: vec![
            IdentityCandidate { last_filed: true, ..candidate(TmdbKind::Tv, SHOW.id, "Made Up", Some(2005)) },
            candidate(TmdbKind::Tv, OTHER_SHOW.id, "Made Up", Some(2001)),
            candidate(TmdbKind::Movie, 900403, "Made Up", Some(1999)),
        ],
        searched: true,
        default: Some(0),
        label_unanswered: None,
        short: None,
    };
    doc.titles = SHOWN.iter().map(|each| show_title(&show, *each)).collect();
    let mut identity = identity_point();
    identity.sentence = "Which show: TMDb has two shows and one movie called \"Made Up\".".to_string();
    let episodes = Point {
        kind: PointKind::Titles,
        reasons: vec![ReviewReason::TvUnmapped],
        title_key: None,
        sentence: "Episodes: 3 titles are long enough to be episodes.".to_string(),
        answerable: true,
        items: SHOWN.iter().map(|(key, ..)| format!("{key} episode")).collect(),
        group: Vec::new(),
        facts: Vec::new(),
    };
    doc.points = vec![identity, episodes];
    doc.show = Some(show);
    doc
}

/// `show_doc` as the engine builds it for `OTHER_SHOW` and season 3, the plan's identity still `SHOW`.
fn other_show_doc() -> ReviewDoc {
    let mut doc = show_doc();
    let show = doc.show.as_mut().unwrap();
    show.season_from = lazymkv_core::review_doc::SeasonFrom::Answer;
    if let Some(naming) = show.naming.as_mut() {
        (naming.tmdb, naming.year) = (OTHER_SHOW.id, Some(2001));
    }
    let show = show.clone();
    doc.titles = SHOWN.iter().map(|each| show_title(&show, *each)).collect();
    doc
}

/// The roles an approval names, as (scan title, role), with its identity and season.
type Approved = (Option<TmdbIdentity>, Option<u32>, Vec<(u32, lazymkv_core::remembered::TitleRole)>);

fn episodes_in(request: &Value) -> Approved {
    let (overrides, _) = answers_in(request);
    let roles = overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect();
    (overrides.identity, overrides.season, roles)
}

fn episodes_of(season: u32, numbers: &[u32]) -> lazymkv_core::remembered::TitleRole {
    lazymkv_core::remembered::TitleRole::Episodes { season, episodes: numbers.to_vec() }
}

/// Each title's suggestion, as `show_doc` shows it.
fn as_suggested() -> Vec<(u32, lazymkv_core::remembered::TitleRole)> {
    vec![(1, episodes_of(3, &[15])), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[12, 13]))]
}

/// Design part 8.2 (Z4-31): the show and the season are asked before the lines; another show or season asks the
/// sheet again with them, its new sheet is printed, and its lines are answered.
#[test]
fn the_show_and_the_season_are_asked_first_and_the_sheet_is_asked_again() {
    let mut doc = show_doc();
    doc.show.as_mut().unwrap().season = Some(1);
    let again = other_show_doc();
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "2\n3\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 900402}, "season": 3});
    assert_eq!(requests[1]["payload"], asked);
    assert_eq!(out.matches(QUESTION_4).count(), 1, "{out}");
    assert!(out.contains("Season?     [Enter = 1]\n"), "{out}");
    // The new sheet is printed after the two answers, and the lines asked are its own.
    let printed = format!("Season?     [Enter = 1]\n\n{}\n", review_doc::render(&again));
    assert!(out.contains(&printed), "{out}");
    assert_eq!(episodes_in(&requests[2]), (Some(OTHER_SHOW), Some(3), as_suggested()));
    // A refusal of the sheet asked again is printed and ends with exit 1.
    let refused = Say::Error("TMDb did not answer (made-up reason), so tv 900402 could not be checked");
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![refused], "2\n3\n", true);
    assert_eq!((code, kinds(&requests)), (1, vec!["review", "review"]));
    assert_eq!(err, "lazymkvctl: TMDb did not answer (made-up reason), so tv 900402 could not be checked\n");
    assert_eq!(out.matches(EACH_TITLE_LINE).count(), 1, "the sheet's line, and no line asked: {out}");
}

/// Enter at the show and the season takes what the sheet was built for: the sheet is not asked again.
#[test]
fn enter_at_the_show_and_the_season_asks_the_sheet_once() {
    let doc = show_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(out.matches(QUESTION_4).count(), 1, "{out}");
    assert_eq!(out.matches("Season?     [Enter = 3]\n").count(), 2, "the sheet's line and the question: {out}");
    // The same show typed as a number or as its ID, and the same season typed, ask nothing more either.
    for stdin in ["1\n3\n\n\n\ny\n", "tv 900401\n\n\n\n\ny\n"] {
        let (code, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((code, kinds(&requests)), (0, vec!["review", "review_action"]), "{stdin:?}");
    }
}

/// T43-R11: Enter on every line sends each line as shown, as an explicit episode answer, with the show and the
/// season the sheet is built for.
#[test]
fn enter_on_every_line_sends_each_suggestion_as_an_episode_answer() {
    let doc = show_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_suggested()));
    // Each line is asked in the sheet's order, after sentence 12.
    let show = doc.show.as_ref().unwrap();
    let rows: Vec<String> = doc.titles.iter().map(|title| lazymkv_core::review_tv::episode_row(title, show)).collect();
    let asked = format!("{EACH_TITLE_LINE}\n{}\n", rows.join("\n"));
    assert!(out.contains(&asked), "{out}");
    let line = format!(
        "lazymkvctl review {JOB} --answer \"identity=tv 900401\" --answer \"season=3\" --answer \"t00-00801 \
         episode=12-13\" --answer \"t01-00802 episode=14\" --answer \"t02-00803 episode=15\" --yes"
    );
    assert!(out.ends_with(&format!("{line}\n{ACCEPTED}\n")), "{out}");
}

/// A typed number, a range, another season and `n` are sent as typed.
#[test]
fn a_typed_number_a_range_another_season_and_n_are_sent_as_typed() {
    use lazymkv_core::remembered::TitleRole;
    let doc = show_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n16\n12-13\ns2e5\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let typed = vec![(1, episodes_of(2, &[5])), (2, episodes_of(3, &[12, 13])), (3, episodes_of(3, &[16]))];
    assert_eq!(episodes_in(&requests[1]).2, typed);
    let (_, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\nN\n\ny\n", true);
    let one_given_up = vec![(1, episodes_of(3, &[15])), (2, TitleRole::Ignored), (3, episodes_of(3, &[12, 13]))];
    assert_eq!(episodes_in(&requests[1]).2, one_given_up);
}

/// Sentence 26: an answer that is no episode answer is said so, and the line is asked again.
#[test]
fn a_wrong_episode_answer_is_asked_again() {
    let doc = show_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n1x4\n14\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let said = "\"1x4\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.\n";
    assert_eq!(out.matches(said).count(), 1, "{out}");
    let row = lazymkv_core::review_tv::episode_row(&doc.titles[0], doc.show.as_ref().unwrap());
    assert!(out.contains(&format!("{row}\n{said}{row}\n")), "{out}");
    assert_eq!(episodes_in(&requests[1]).2[2], (3, episodes_of(3, &[14])));
}

/// Sentence 11's last form: a line with nothing shown has no Enter.
#[test]
fn a_title_with_no_suggestion_has_no_enter() {
    use lazymkv_core::remembered::TitleRole;
    let mut doc = show_doc();
    let line = doc.titles[2].episode.as_mut().unwrap();
    (line.episodes, line.suggested, line.fits, line.file) = (Vec::new(), false, None, None);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("title 1   21:40   no suggestion\nThis title has no suggestion. Type a number, or n.\n\
                          title 1   21:40   no suggestion\n"), "{out}");
    assert_eq!(episodes_in(&requests[1]).2[0], (1, TitleRole::Ignored));
}

/// Sentence 18 for every title and sentence 14 (Z4-27) before the last question, from the answers.
#[test]
fn the_files_and_an_unlisted_episode_are_shown_before_the_last_question() {
    let doc = show_doc();
    let (code, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n16\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let show = doc.show.as_ref().unwrap();
    let file = |numbers: &[u32]| lazymkv_core::review_tv::episode_path(show, Some(3), numbers).unwrap();
    assert_eq!(file(&[16]), "M:/Shows/Made Up (2005) {tmdb-900401}/Season 03/Made Up (2005) - S03E16.mkv");
    let shown = format!(
        "Files as: {}\nFiles as: {}\nFiles as: {}\nEpisode 16 is not in TMDb's list for season 3 (4 episodes), so \
         its file will carry no episode name.\n{FILE_IT_NOW_LINE}\n",
        file(&[16]),
        file(&[14]),
        file(&[15])
    );
    assert!(out.contains(&shown), "{out}");
}

/// `show_doc` with two sound tracks per title that are alike on every title, as one grouped point: one for blind
/// viewers that is kept, and one that the user's answers leave out (the what-to-keep design, plan 3, Task 7).
fn special_sound_doc() -> ReviewDoc {
    let mut doc = show_doc();
    doc.with_choices = true;
    for title in &mut doc.titles {
        for (stream, stands) in [(1, "default"), (4, "keep"), (5, "drop")] {
            let id = format!("{} audio {stream}", title.key);
            let mut track = item(ItemKind::Audio, id, Some(stream), stands, Some(1), &AUDIO_WORDS);
            track.title = title.scan_title;
            (track.special, track.out_by_rules) = (stream == 4, stream == 5);
            title.items.push(track);
        }
    }
    let (key, tracks) = (doc.titles[0].key.clone(), doc.titles[0].items[2..].to_vec());
    doc.points.push(Point {
        kind: PointKind::Audio,
        reasons: vec![ReviewReason::CommentaryDetected],
        title_key: Some(key),
        sentence: "Audio, episodes 12 to 15 (3 titles with the same tracks): made up.".to_string(),
        answerable: true,
        items: tracks.iter().map(|track| track.id.clone()).collect(),
        group: doc.titles.iter().map(|title| title.key.clone()).collect(),
        facts: Vec::new(),
    });
    doc
}

/// The sound answers an approval carries, as (title, stream, action); none for an approval without answers.
fn sound_in(request: &Value) -> Vec<(u32, u32, AudioOverride)> {
    if request["payload"].get("overrides").is_none() {
        return Vec::new();
    }
    let (overrides, _) = answers_in_action(request, request["payload"]["action"].as_str().unwrap());
    overrides.audio.into_iter().map(|entry| (entry.title, entry.stream, entry.action)).collect()
}

/// KP1-R4 and KP2-E16: "keep" typed for a special sound track and "drop" typed for a track that is out already are
/// answers, and are shown and sent as such. Enter on the same tracks gives none (KP3-E1).
#[test]
fn a_typed_word_that_stands_and_says_more_is_an_answer() {
    let keep = || AudioOverride::Keep { order: Some(1), default: false };
    let mut doc = audio_doc();
    doc.with_choices = true;
    let [special, out] = [0, 1].map(|at| doc.titles[0].items[at].id.clone());
    doc.titles[0].items[0].special = true;
    doc.titles[0].items[0].order_if_kept = Some(1);
    (doc.titles[0].items[1].stands, doc.titles[0].items[1].out_by_rules) = ("drop".to_string(), true);
    let run = |doc: &ReviewDoc, argv: &[&str], stdin: &str| {
        let (code, out, err, requests) = review(argv, doc, vec![Say::Ok(Value::Null)], stdin, argv.len() == 2);
        assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}: {out}");
        assert_eq!(kinds(&requests), ["review", "review_action"], "{stdin:?}");
        (requests[1].clone(), out)
    };
    let guided = ["review", JOB];
    let (entered, _) = run(&doc, &guided, "\n\ny\n");
    assert_eq!(entered["payload"], json!({"job": JOB, "action": "approve"}));
    let (typed, said) = run(&doc, &guided, "k\nd\ny\n");
    assert_eq!(sound_in(&typed), [(2, 1, keep()), (2, 8, AudioOverride::Drop)]);
    assert_eq!(named_in(&typed).len(), 2);
    assert!(said.contains("Your answers:\n  track 1: keep\n  track 8: drop\n"), "{said}");
    let line = format!("lazymkvctl review {JOB} --answer \"{special}=keep\" --answer \"{out}=drop\" --yes\n");
    assert!(said.contains(&line), "{said}");
    let argv = ["review", JOB, "--answer", "audio 1=keep", "--answer", "audio 8=drop", "--yes"];
    assert_eq!(run(&doc, &argv, "").0, typed);
    // They change a filed job too, where Enter changes nothing.
    doc.held = HeldAs::Filed;
    for (stdin, change) in [("k\n\ny\n", (2, 1, keep())), ("\nd\ny\n", (2, 8, AudioOverride::Drop))] {
        let (code, _, err, requests) = review(&guided, &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((code, err.as_str(), kinds(&requests)), (0, "", vec!["review", "review_action"]));
        assert_eq!(requests[1]["payload"]["action"], "refinalise");
        assert_eq!(sound_in(&requests[1]), [change]);
    }
    let (_, said, _, requests) = review(&guided, &doc, vec![], "\n\n", true);
    assert_eq!(requests, [review_request()]);
    assert!(said.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{said}");

    // A group's answer is every title's, and Enter there gives none.
    let doc = special_sound_doc();
    let (typed, said) = run(&doc, &guided, "\n\n\n\n\nk\nd\ny\n");
    let every = [1, 2, 3].into_iter().flat_map(|title| [(title, 4, keep()), (title, 5, AudioOverride::Drop)]);
    assert_eq!(sound_in(&typed), every.collect::<Vec<_>>());
    assert!(said.contains("Your answers:\nTitle t00-00801:\n  track 4: keep\n  track 5: drop\n"), "{said}");
    assert_eq!(sound_in(&run(&doc, &guided, "\n\n\n\n\n\n\ny\n").0), []);
}

/// KP3-E24: a sound track in another language is on the sheet that `--all` asks for alone, so a line that repeats such
/// a sheet's answers, or says how to answer it, asks for that sheet too.
#[test]
fn a_line_that_answers_a_sheet_of_all_items_asks_for_all() {
    let mut doc = audio_doc();
    doc.with_choices = true;
    let line = |all: &str| format!("lazymkvctl review {JOB}{all} --answer \"{KEY} audio 8=drop\" --yes\n");
    let hint = |all: &str| format!("To answer it, run lazymkvctl review {JOB}{all} at a terminal, or give --answer");
    for all in ["", " --all"] {
        let run = |more: &[&str], stdin: &str, interactive: bool| {
            let argv = [&["review", JOB][..], if all.is_empty() { &[] } else { &["--all"] }, more].concat();
            let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], stdin, interactive);
            assert_eq!((code, err.as_str()), (0, ""), "{out}");
            assert_eq!(requests[0]["payload"]["all"], json!(!all.is_empty()));
            out
        };
        let guided = run(&[], "\nd\ny\n", true);
        assert!(guided.contains(&format!("without the questions:\n{}", line(all))), "{guided}");
        let not_sent = run(&["--answer", "audio 8=drop"], "", false);
        assert!(not_sent.ends_with(&format!("add --yes:\n{}", line(all))), "{not_sent}");
        assert!(run(&[], "", false).contains(&hint(all)));
    }
}

/// After `e` Enter sends what stands and gives no answer. The line that gives the answers again counts every word on it
/// as typed, so it leaves such a word out; where a group's answer would then reach the track, no line is printed.
#[test]
fn enter_after_e_on_a_special_track_gives_no_answer() {
    const HEADING: &str = "To give these answers again without the questions:\n";
    let doc = special_sound_doc();
    let guided = |stdin: &str| {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        (requests[1].clone(), out)
    };
    let (sent, out) = guided("\n\n\n\n\ne\n\n\n\n\n\n\ny\n");
    assert_eq!((sound_in(&sent), named_in(&sent)), (vec![], vec![]));
    assert!(!out.contains("Your answers:"), "{out}");
    let line = out.split(HEADING).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
    assert!(!line.contains("audio"), "{line}");
    // One title's track is dropped: the line holds that alone, and sends the same request.
    let (sent, out) = guided("\n\n\n\n\ne\n\n\nd\n\n\n\ny\n");
    let changed = sound_in(&sent);
    assert_eq!(changed.iter().map(|(_, stream, action)| (*stream, action.clone())).collect::<Vec<_>>(),
               [(4, AudioOverride::Drop)]);
    let line = out.split(HEADING).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
    assert_eq!(line.matches("audio").count(), 1, "{line}");
    let words = shell_words(line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{line}");
    assert_eq!(but_for_named(&requests[1]), but_for_named(&sent));
    // The group's first title's is dropped: on a line that answer would be the group's.
    let (sent, out) = guided("\n\n\n\n\ne\nd\n\n\n\n\n\ny\n");
    assert_eq!(sound_in(&sent).len(), 1);
    assert!(!out.contains(HEADING), "{out}");
    let instead = "These answers cannot be given again in one line: it would also change tracks that you left as they \
                   were.\n";
    assert!(out.contains(instead), "{out}");
}

/// The question and the list of answers say what the word "commentary" does to the track.
#[test]
fn a_question_says_whether_a_commentary_stays() {
    let mut doc = audio_doc();
    doc.with_choices = true;
    doc.titles[0].items[0].commentary_stays = true;
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "c\nc\nn\n", true);
    assert!(out.contains("track 1 is:  k keep   p keep, play by default   c commentary (kept)   d drop"), "{out}");
    assert!(out.contains("track 8 is:  k keep   p keep, play by default   c commentary (dropped)   d drop"), "{out}");
    assert!(out.contains("  track 1: commentary (kept)\n  track 8: commentary (dropped)\n"), "{out}");
}

/// "Not yet" sends nothing, after a sheet asked again too.
#[test]
fn not_yet_on_a_shows_sheet_sends_nothing() {
    let doc = show_doc();
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\nn\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    let then = vec![Say::Ok(value_of(&other_show_doc()))];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "2\n\n\n\n\n\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review"]));
    assert!(out.ends_with(&format!("{FILE_IT_NOW_LINE}\nNothing was changed.\n")), "{out}");
}

/// `show_doc` with two subtitle tracks per title that read alike on every title, as one grouped point (T43-R19).
fn grouped_doc() -> ReviewDoc {
    grouped(show_doc(), [0, 1, 2])
}

/// `doc` with those tracks as one grouped point, its titles in `order` (places in `doc.titles`), the first of them
/// the group's first.
fn grouped(mut doc: ReviewDoc, order: [usize; 3]) -> ReviewDoc {
    for (title, line) in doc.titles.iter_mut().zip(["one", "two", "three"]) {
        for stream in [4, 5] {
            let id = format!("{} sub {stream}", title.key);
            let mut track = item(ItemKind::Subtitle, id, Some(stream), "regular", None, &SUBTITLE_WORDS);
            track.title = title.scan_title;
            title.items.push(lines(track, &[format!("Made-up line {line} {stream}").as_str()]));
        }
    }
    let first = &doc.titles[order[0]];
    let (key, tracks) = (first.key.clone(), first.items[1..].to_vec());
    doc.points.push(Point {
        kind: PointKind::Subtitles,
        reasons: vec![ReviewReason::SubtitleAmbiguous],
        title_key: Some(key),
        sentence: "Subtitles, episodes 12 to 15 (3 titles with the same tracks): two full English tracks that do not \
                   match each other."
            .to_string(),
        answerable: true,
        items: tracks.iter().map(|track| track.id.clone()).collect(),
        group: order.iter().map(|at| doc.titles[*at].key.clone()).collect(),
        facts: Vec::new(),
    });
    doc
}

/// The subtitle answers an approval carries, as (title, stream, action).
fn subtitles_in(request: &Value) -> Vec<(u32, u32, SubtitleOverride)> {
    answers_in(request).0.subtitles.iter().map(|entry| (entry.title, entry.stream, entry.action.clone())).collect()
}

/// Design part 8.5: a group's question is asked once, and its answer reaches every title of the group.
#[test]
fn a_groups_answer_is_sent_for_every_title() {
    let doc = grouped_doc();
    let stdin = "\n\n\n\n\ns\n\ny\n";
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let first = &doc.titles[0].items[1];
    let asked = review_doc::group_question(first);
    assert!(asked.ends_with("d drop   e each title by itself     [Enter = r]"), "{asked}");
    assert_eq!(out.matches(&asked).count(), 1, "{out}");
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    assert_eq!(subtitles_in(&requests[1]), vec![(1, 4, sdh.clone()), (2, 4, sdh.clone()), (3, 4, sdh)]);
    // The one answer is given once, for the group's first title.
    assert!(out.contains("--answer \"t00-00801 sub 4=sdh\""), "{out}");
    assert!(!out.contains("t01-00802 sub 4"), "{out}");
}

/// T43-R19, T43-E27: `e` asks each title of the group by itself, each with its own lines; a title kept with Enter
/// keeps its track, and the line printed gives every title its answer, so that run again it sends the same request.
#[test]
fn the_letter_e_asks_each_title() {
    let doc = grouped_doc();
    let stdin = "\n\n\n\n\ne\ns\n\n\n\n\n\ny\n";
    let (code, out, err, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    assert_eq!(subtitles_in(&guided[1]), vec![(3, 4, sdh)], "only the first title changed");
    for key in ["t00-00801", "t01-00802", "t02-00803"] {
        assert!(out.contains(&format!("Title {key}:\n")), "{out}");
    }
    for line in ["two 4", "two 5", "three 4", "three 5"] {
        let row = format!("track {}  English  made-up track   \"Made-up line {line}\"\n", &line[line.len() - 1..]);
        assert!(out.contains(&row), "{line}: {out}");
    }
    let heading = "To give these answers again without the questions:\n";
    let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("--answer \"t01-00802 sub 4=regular\""), "{line}");
    // On the line a word holds its track, which Enter does not. So Enter's word is on it only where the first title's
    // answer would else be repeated (RP-E82).
    assert!(!line.contains("sub 5"), "{line}");
    let words = shell_words(line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, _, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{line}");
    assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]));
    assert!(out.contains("Your answers:\nTitle t00-00801:\n  track 4: SDH\nFiles as: "), "{out}");
    // A change to a title other than the group's first is listed under that title too (ctl Important 1).
    let stdin = "\n\n\n\n\ne\ns\n\n\ns\n\n\ny\n";
    let (code, out, err, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    assert_eq!(subtitles_in(&guided[1]), vec![(2, 5, sdh.clone()), (3, 4, sdh)]);
    let listed = "Your answers:\nTitle t00-00801:\n  track 4: SDH\nTitle t01-00802:\n  track 5: SDH\nFiles as: ";
    assert!(out.contains(listed), "{out}");
    assert!(!out.contains(super::NO_CHANGE), "{out}");
}

/// T43-E55: the one-line form that names some titles of a sheet whose other lines are suggestions is refused with
/// sentence 20 before anything is sent; the engine files only numbers it was sent.
#[test]
fn the_one_line_form_naming_some_titles_beside_suggestions_is_refused() {
    let doc = show_doc();
    for yes in [true, false] {
        let mut argv = vec!["review", JOB, "--answer", "t00-00801 episode=12-13"];
        if yes {
            argv.push("--yes");
        }
        let (code, out, err, requests) = review(&argv, &doc, vec![], "", false);
        assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]), "{yes}");
        let refused = format!(
            "lazymkvctl review: error: job {JOB}: title 1 has no episode. Give every title an episode number, or mark \
             it not wanted.\n"
        );
        assert_eq!(err, refused, "{yes}");
    }
}

/// T33-R13 in the guided film flow, as in the one-line form: a filed film whose own film is typed at the identity
/// question changes nothing, so nothing is sent (ctl Minor 2).
#[test]
fn a_filed_films_own_film_typed_again_sends_nothing() {
    let mut doc = identity_doc(three_listed());
    (doc.held, doc.identity.tmdb) = (HeldAs::Filed, the_film(33));
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "3\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review"]);
    assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
}

/// Design part 15.1: the line the guided run prints, run with `--yes` against the same sheet, sends the same request.
#[test]
fn the_one_line_form_sends_what_the_guided_answers_send() {
    let doc = show_doc();
    for stdin in ["\n\n\n\n\ny\n", "\n\n16\nn\ns2e5\ny\n"] {
        let (_, out, _, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        let heading = "To give these answers again without the questions:\n";
        let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
        let words = shell_words(line);
        let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str(), out), (0, "", format!("{ACCEPTED}\n")), "{line}");
        assert_eq!(kinds(&requests), ["review", "review_action"]);
        assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]), "{line}");
    }
}

/// Design part 8.2: `--answer` with another show and no `--yes` asks the sheet for that show and prints it; nothing
/// is sent. With `--yes` the sheet for the show is asked too, and the answers are read on it.
#[test]
fn an_identity_answer_without_yes_prints_the_sheet_for_that_show() {
    let doc = show_doc();
    let again = other_show_doc();
    let argv = ["review", JOB, "--answer", "identity=tv 900402", "--answer", "season=3"];
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(value_of(&again))], "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 900402},
                                              "season": 3}));
    assert!(out.starts_with(&format!("{}\n", review_doc::render(&again))), "{out}");
    assert!(out.contains("Nothing was sent. To send these answers, add --yes:\n"), "{out}");
    // With --yes and every title's line: the sheet for the show, then the answers read on it.
    let mut argv = argv.to_vec();
    let lines = ["t00-00801 episode=12-13", "t01-00802 episode=14", "t02-00803 episode=n"];
    for line in lines {
        argv.extend(["--answer", line]);
    }
    argv.push("--yes");
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&argv, &doc, then, "", false);
    assert_eq!((code, out), (0, format!("{ACCEPTED}\n")));
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let (identity, season, roles) = episodes_in(&requests[2]);
    assert_eq!((identity, season), (Some(OTHER_SHOW), Some(3)));
    assert_eq!(roles[0], (1, lazymkv_core::remembered::TitleRole::Ignored));
    // T43-R22: without a terminal and without answers, the sheet is asked with neither.
    let (code, _, _, requests) = review(&["review", JOB], &doc, vec![], "", false);
    assert_eq!((code, requests), (0, vec![review_request()]));
}

/// T43-R23, sentence 17: where the scan lists a fitting title that was not ripped, `r` discards the job and
/// remembers the show, after its own question; `n` there asks the last question again.
#[test]
fn r_discards_the_job_and_remembers_the_show() {
    let mut doc = show_doc();
    doc.not_ripped = 5;
    let preview = || Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let stdin = "\n\n\n\n\nr\ny\ndiscard\n";
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![preview(), Say::Ok(Value::Null)], stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    // T43-E46: the preview and the typed word, as at `x`, before the discard.
    assert_eq!(kinds(&requests), ["review", "discard_preview", "discard"]);
    assert_eq!(requests[2]["payload"], json!({"job": JOB, "remember": {"kind": "tv", "id": 900401}}));
    let asked = "Discard the job and remember tv 900401?  y yes   n no     [Enter = n]\n";
    assert!(out.contains(&format!("{FILE_IT_OR_REMEMBER}\n{asked}{ASKED_KNOWN}")), "{out}");
    assert!(out.ends_with(&format!("{REMEMBERED_SHOW}\n")), "{out}");
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\nr\nn\nn\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert_eq!(out.matches(FILE_IT_OR_REMEMBER).count(), 2, "{out}");
    // The engine's refusal is printed as any refusal is.
    let refused = Say::Error("job made-up-1 is Filed: only a held job can be discarded with an identity to remember");
    let (code, _, err, _) = review(&["review", JOB], &doc, vec![preview(), refused], stdin, true);
    assert_eq!(code, 1);
    assert!(err.contains("only a held job can be discarded with an identity to remember"), "{err}");
}

#[test]
fn r_is_not_offered_when_every_fitting_title_was_ripped() {
    let doc = show_doc();
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\nr\nn\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(!out.contains("remember the show"), "{out}");
    assert!(out.contains(&format!("{FILE_IT_NOW_LINE}\nThat is not one of the choices.\n")), "{out}");
}

/// Phase 4 design, part 12: `discard JOB --remember "tv <id>"` sends the identity with the discard, after the preview
/// and the word at a terminal, and says sentence 29's first half.
#[test]
fn discard_with_remember_sends_the_identity() {
    let argv = ["discard", JOB, "--remember", "tv 900401", "--yes"];
    let (code, out, err, requests) = discarding(&argv, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    let sent = json!({"type": "discard", "payload": {"job": JOB, "remember": {"kind": "tv", "id": 900401}}});
    assert_eq!(discard_requests(&requests), vec![sent.clone()]);
    assert_eq!(out, format!("{REMEMBERED_SHOW}\n"));
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let argv = ["discard", JOB, "--remember", "movie 900403"];
    let (code, out, _, requests) = discarding(&argv, vec![preview, Say::Ok(Value::Null)], "discard\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["discard_preview", "discard"]));
    assert_eq!(requests[1]["payload"]["remember"], json!({"kind": "movie", "id": 900403}));
    let said = "Discarded. The disc is remembered as movie 900403: put it in again and it is planned as a movie.\n";
    assert_eq!(out, format!("{ASKED_KNOWN}{said}"));
}

#[test]
fn discard_with_a_remember_that_is_not_an_identity_is_a_usage_error() {
    let refusing = MemoryConnector::failing(ConnectError::NotRunning);
    for given in ["show 900401", "tv", "tv 0", "tv x1"] {
        let (code, out, err) = call(&["discard", JOB, "--remember", given, "--yes"], &refusing, "", false);
        assert_eq!((code, out.as_str()), (2, ""), "{given}");
        let said = format!("--remember takes \"movie\" or \"tv\" and a TMDb ID, as in \"tv 900401\", not \"{given}\"");
        assert!(err.contains(&said) && !err.contains("no engine"), "{given}: {err}");
    }
}

/// Sentence 33: a document of the older format is not read.
#[test]
fn a_v2_document_is_not_read() {
    let mut doc = show_doc();
    doc.format = "lazymkv review document v2".to_string();
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n", true);
    assert_eq!((code, out.as_str(), requests), (4, "", vec![review_request()]));
    assert_eq!(err, "lazymkvctl: the engine's review document is not one this version of lazymkvctl reads\n");
    // A v2 document in reply to the sheet asked again is not read either.
    let mut again = other_show_doc();
    again.format = doc.format.clone();
    let (code, _, err, _) = review(&["review", JOB], &show_doc(), vec![Say::Ok(value_of(&again))], "2\n\n", true);
    assert_eq!((code, err), (4, format!("{}\n", super::UNREADABLE_DOCUMENT)));
}

/// A film's sheet is asked and answered as before: no season and no episode line.
#[test]
fn a_films_sheet_is_asked_and_answered_as_before() {
    let mut doc = the_identity_doc_with_tracks();
    doc.identity.candidates = three_listed();
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\ns\nc\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert!(!out.contains("Season?") && !out.contains(EACH_TITLE_LINE), "{out}");
    assert_eq!(identity_in(&requests[2]), the_film(33));
}

/// The subtitles sheet with its identity point open.
fn the_identity_doc_with_tracks() -> ReviewDoc {
    let mut doc = subtitles_doc();
    doc.points.insert(0, identity_point());
    doc
}

/// T43-E46: after `r` and `y`, a word that is not `discard` sends no discard, as at `x`.
#[test]
fn r_then_a_wrong_word_sends_no_discard() {
    let mut doc = show_doc();
    doc.not_ripped = 5;
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![preview], "\n\n\n\n\nr\ny\nno\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "discard_preview"]);
    assert!(out.ends_with(&format!("{ASKED_KNOWN}Nothing was changed.\n")), "{out}");
}

/// Design part 8.4: a film picked on a show's sheet is asked no season, and the sheet asked again carries none.
#[test]
fn a_film_picked_on_a_shows_sheet_asks_no_season() {
    let doc = show_doc();
    let mut film = identity_doc(Vec::new());
    film.identity.tmdb = the_film(900403);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(value_of(&film))], "3\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.lines().any(|line| line.starts_with("Season?")), "{out}");
    assert_eq!(kinds(&requests), ["review", "review"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 900403}}));
}

/// T43-R23: `r` remembers the film the owner picked, not the one the sheet was built for, and names it.
#[test]
fn r_remembers_the_film_picked() {
    let mut doc = identity_doc(three_listed());
    doc.identity.tmdb = the_film(11);
    doc.not_ripped = 2;
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let then = vec![Say::Ok(value_of(&doc)), preview, Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\nr\ny\ndiscard\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "discard_preview", "discard"]);
    assert_eq!(requests[3]["payload"], json!({"job": JOB, "remember": {"kind": "movie", "id": 33}}));
    assert!(out.contains("Discard the job and remember movie 33?  y yes   n no     [Enter = n]\n"), "{out}");
    assert!(out.contains("r discard it and remember the movie"), "{out}");
}

/// After a search, Enter leaves the job's own film, whatever the sheet's list proposed before it: `r` then names that
/// one, and remembers the one it named.
#[test]
fn r_remembers_the_film_it_names_after_a_search() {
    let mut doc = identity_doc(three_listed());
    (doc.identity.default, doc.identity.tmdb, doc.not_ripped) = (Some(0), the_film(44), 2);
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let then = vec![found(&[("movie", 500, "Made Up", None)]), preview, Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "made up\n\nr\ny\ndiscard\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "identity_search", "discard_preview", "discard"]);
    assert!(out.contains("Discard the job and remember movie 44?  y yes   n no     [Enter = n]\n"), "{out}");
    assert_eq!(requests[3]["payload"], json!({"job": JOB, "remember": {"kind": "movie", "id": 44}}));
}

/// T33-R13 on a show's sheet: a filed show answered with Enter everywhere changes nothing and sends nothing.
#[test]
fn enter_everywhere_on_a_filed_shows_sheet_sends_nothing() {
    let mut doc = show_doc();
    doc.held = HeldAs::Filed;
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(requests, vec![review_request()]);
    assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    // A line answered otherwise is a change: "File it again?" is asked.
    let (_, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n16\nn\n", true);
    assert_eq!(requests, vec![review_request()]);
    assert!(!out.contains(NO_CHANGE_FILED), "{out}");
}

/// `grouped_doc` filed, built for season `sheet`: each line stands as filed in season 3, but title 1's (`t02-00803`),
/// which stands as season `other`'s episode 5 when given. Each episode item stands as the engine writes it.
fn filed_show_doc(sheet: u32, other: Option<u32>) -> ReviewDoc {
    let mut doc = grouped_doc();
    doc.held = HeldAs::Filed;
    let show = doc.show.as_mut().unwrap();
    show.season = Some(sheet);
    let show = show.clone();
    for title in &mut doc.titles {
        let line = title.episode.as_mut().unwrap();
        line.suggested = false;
        if let Some(season) = other.filter(|_| title.key == "t02-00803") {
            (line.season, line.episodes) = (Some(season), vec![5]);
            line.file = lazymkv_core::review_tv::episode_path(&show, Some(season), &[5]);
        }
        let numbers = match line.episodes.as_slice() {
            [first, .., last] => format!("{first}-{last}"),
            numbers => numbers.iter().map(u32::to_string).collect(),
        };
        title.items[0].stands = match line.season {
            Some(own) if own != sheet => format!("s{own}e{numbers}"),
            _ => numbers,
        };
    }
    doc
}

/// The copied line of a guided run's `out`, run again on `doc` with the engine's replies `then`: its last request.
fn copied_line_request(out: &str, doc: &ReviewDoc, then: Vec<Say>) -> Value {
    let heading = "To give these answers again without the questions:\n";
    let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
    let words = shell_words(line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, _, err, requests) = review(&argv, doc, then, "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{line}");
    requests.last().cloned().unwrap()
}

/// T43-E62 (a): a filed show whose lines stand in one season, or in two, answered with Enter everywhere (the season
/// too) changes nothing and sends nothing.
#[test]
fn enter_everywhere_on_a_filed_shows_standing_lines_sends_nothing() {
    for other in [None, Some(2)] {
        let doc = filed_show_doc(3, other);
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\n\n\n", true);
        assert_eq!((code, err.as_str()), (0, ""), "{other:?}: {out}");
        assert_eq!(requests, vec![review_request()], "{other:?}");
        assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{other:?}: {out}");
    }
}

/// T43-E62: on a filed show with title 1 standing in season 2 and the others in season 3, Enter on every line and a
/// track answer send the season, every title as it stands (title 1 in season 2) and the track: the engine's check
/// takes it, as no title is left out. The copied line sends the same request.
#[test]
fn a_track_answer_on_a_filed_show_with_a_title_in_another_season_is_sent_and_not_refused() {
    let doc = filed_show_doc(3, Some(2));
    let (code, out, err, guided) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&guided), ["review", "review_action"]);
    let (overrides, _) = answers_in_action(&guided[1], "refinalise");
    let titles: Vec<_> = overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect();
    assert_eq!(overrides.season, Some(3));
    assert_eq!(titles, [(1, episodes_of(2, &[5])), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[12, 13]))]);
    assert_eq!(overrides.subtitles.len(), 3, "{overrides:?}");
    assert_eq!(review_doc::check(&doc, &overrides), Ok(()));
    // (d): the copied line holds each line's own word in the sheet's order, title 1's `s2e5` with them.
    assert!(out.contains("--answer \"season=3\" --answer \"t00-00801 episode=12-13\""), "{out}");
    assert!(out.contains("--answer \"t02-00803 episode=s2e5\""), "{out}");
    let copied = copied_line_request(&out, &doc, vec![Say::Ok(Value::Null)]);
    assert_eq!(but_for_named(&copied), but_for_named(&guided[1]));
}

/// T43-E62 (b): a filed show's season changed at the season question asks the sheet again for it; Enter on every line
/// then sends each line explicitly in its own season, so nothing moves and nothing is refused. The sheet was asked
/// again, so "File it again?" is asked, and the request names the new season beside lines that keep season 3.
#[test]
fn another_season_with_enter_on_every_line_sends_every_line_in_its_own_season() {
    let doc = filed_show_doc(3, None);
    let again = filed_show_doc(2, None);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, guided) = review(&["review", JOB], &doc, then, "\n2\n\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&guided), ["review", "review", "review_action"]);
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": SHOW.id}, "season": 2});
    assert_eq!(guided[1]["payload"], asked);
    let (overrides, _) = answers_in_action(&guided[2], "refinalise");
    let titles: Vec<_> = overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect();
    assert_eq!(overrides.season, Some(2));
    assert_eq!(titles, [(1, episodes_of(3, &[15])), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[12, 13]))]);
    assert!(overrides.subtitles.is_empty() && overrides.audio.is_empty(), "{overrides:?}");
    assert_eq!(review_doc::check(&again, &overrides), Ok(()));
    // Each title is said to file where it is filed now, and the owner is asked to file it again.
    for title in &again.titles {
        let file = title.episode.as_ref().and_then(|line| line.file.clone()).unwrap();
        assert!(out.contains(&format!("Files as: {file}\n")), "{out}");
    }
    assert!(out.contains(FILE_AGAIN_LINE) && !out.contains(NO_CHANGE_FILED), "{out}");
    assert!(out.contains("--answer \"t00-00801 episode=s3e12-13\""), "{out}");
    // (d): run again, the line asks the sheet for season 2 as the guided run did, and sends the same request.
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    assert_eq!(but_for_named(&copied_line_request(&out, &doc, then)), but_for_named(&guided[2]));
}

/// T43-E47: a show's sheet held for a track point alone sends that track's answer, and no identity, no season and no
/// title role; its copied line sends the same request.
#[test]
fn a_shows_sheet_held_for_a_track_alone_sends_the_track_only() {
    let mut doc = grouped_doc();
    doc.points.retain(|point| point.kind == PointKind::Subtitles);
    doc.points[0].group = Vec::new();
    let (code, out, err, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.lines().any(|line| line.starts_with("Season?") || line == EACH_TITLE_LINE), "{out}");
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    assert_eq!(subtitles_in(&guided[1]), vec![(3, 4, sdh)]);
    assert_eq!(episodes_in(&guided[1]), (None, None, Vec::new()));
    let heading = "To give these answers again without the questions:\n";
    let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
    assert_eq!(line, format!("lazymkvctl review {JOB} --answer \"t00-00801 sub 4=sdh\" --yes"));
    let words = shell_words(line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (_, _, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!(requests[1], guided[1]);
}

/// Sentence 20's show form: said at a show's copy hold when every line is answered not wanted; nothing is sent.
const NO_EPISODE_ANSWERED: &str =
    "Not answered: which titles are episodes. Nothing is extracted until one is answered.";
/// What each line takes at a show's copy hold, as the sheet and the questions say it (T44-R19).
const EACH_TITLE_AFTER_COPY: &str = "Each title:  Enter = as shown, or not wanted where nothing is shown   a number, \
                                     or 12-13 for two   s2e5 for another season   n not wanted";

/// `doc` (a show's sheet at the gate) as the engine builds it held after the copy (T44-R16 to R22): nothing stands, no
/// title has a final path, each names a file of the copy to play, the sentence is the copy's, and the third title is a
/// clip the suggestions leave out.
fn copied(mut doc: ReviewDoc) -> ReviewDoc {
    doc.held = HeldAs::AfterCopy;
    for (at, title) in doc.titles.iter_mut().enumerate() {
        title.role = String::new();
        title.final_path = None;
        title.staged_path = Some(format!("S:/made-up/backup/BDMV/STREAM/{:05}.m2ts", at + 5));
    }
    let clip = doc.titles[2].episode.as_mut().unwrap();
    (clip.episodes, clip.suggested, clip.fits, clip.file) = (Vec::new(), false, None, None);
    let episodes = doc.points.iter_mut().find(|point| point.kind == PointKind::Titles).unwrap();
    episodes.sentence = format!("Episodes: 3 titles are long enough to be episodes. {}", review_tv::COPIED_WHOLE_SHOW);
    doc
}

/// The roles `copied(show_doc())`'s lines give when each is taken as shown: the clip is not wanted.
fn as_shown_after_the_copy() -> Vec<(u32, lazymkv_core::remembered::TitleRole)> {
    vec![(1, lazymkv_core::remembered::TitleRole::Ignored), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[12, 13]))]
}

/// T44-R21, T44-R19: at a show's copy hold the show, the season and each title's line are asked, with the file of the
/// copy to play under each row; no track and no last question is asked. Enter on a suggested line sends its
/// episodes, Enter on a line that shows nothing sends not wanted, and the answers are one `approve` after the last
/// line, with the show sent though it is the one the sheet shows. The last line is sentence 19.
#[test]
fn a_copied_shows_questions_are_the_show_the_season_and_each_line() {
    let doc = copied(show_doc());
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_shown_after_the_copy()));
    let payload = requests[1]["payload"].as_object().unwrap();
    let mut keys: Vec<&str> = payload.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["action", "job", "overrides"]);
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
    // The show, the season and the lines, in that order, each row with its file to play.
    let show = doc.show.as_ref().unwrap();
    let rows: Vec<String> = doc.titles.iter().map(|title| review_tv::episode_row(title, show)).collect();
    assert!(rows[0].ends_with("\nTo play: S:/made-up/backup/BDMV/STREAM/00005.m2ts"), "{rows:?}");
    let asked = format!("{EACH_TITLE_AFTER_COPY}\n{}\n", rows.join("\n"));
    let at = |text: &str| out.find(text).unwrap_or_else(|| panic!("{text:?} is not in {out}"));
    let (identity, season) = (out.rfind(QUESTION_4).unwrap(), out.rfind("Season?     [Enter = 3]\n").unwrap());
    assert!(identity < season && season < at(&asked), "{out}");
    // The sheet says what each line takes, and the questions say the same words.
    assert_eq!(out.matches(EACH_TITLE_AFTER_COPY).count(), 2, "{out}");
    assert!(!out.contains("This title has no suggestion"), "{out}");
    for last in [FILE_IT_NOW_LINE, FILE_IT_OR_REMEMBER, ACCEPTED, "Which track", "Title t00-00801 ("] {
        assert!(!out.contains(last), "{last}: {out}");
    }
}

/// The line printed to give a copied show's answers again, run again, sends the same request.
#[test]
fn a_copied_shows_printed_line_sends_the_same_request() {
    let doc = copied(show_doc());
    let (_, out, _, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n", true);
    let line = printed_line(&out);
    assert_eq!(
        line,
        format!(
            "lazymkvctl review {JOB} --answer \"identity=tv 900401\" --answer \"season=3\" --answer \"t00-00801 \
             episode=12-13\" --answer \"t01-00802 episode=14\" --answer \"t02-00803 episode=not_wanted\" --yes"
        )
    );
    let words = shell_words(&line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{EXTRACTED}\n").as_str()));
    assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]));
}

/// T44-E8: the one-line form at a show's copy hold sends only what was typed: with no `identity=` the request carries
/// no identity, though the guided questions would send the sheet's show.
#[test]
fn a_copied_shows_one_line_form_without_an_identity_sends_none() {
    let doc = copied(show_doc());
    let argv = ["review", JOB, "--answer", "season=3", "--answer", "t00-00801 episode=12-13", "--answer",
                "t01-00802 episode=14", "--answer", "t02-00803 episode=not_wanted", "--yes"];
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out.as_str()), (0, "", format!("{EXTRACTED}\n").as_str()));
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(episodes_in(&requests[1]), (None, Some(3), as_shown_after_the_copy()));
    assert!(requests[1]["payload"]["overrides"]["identity"].is_null(), "{}", requests[1]);
}

/// A typed number, another season and `n` are sent as typed, also on the clip's line.
#[test]
fn a_copied_shows_typed_answers_are_sent_as_typed() {
    use lazymkv_core::remembered::TitleRole;
    let doc = copied(show_doc());
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n16\nn\ns2e5\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let typed = vec![(1, episodes_of(2, &[5])), (2, TitleRole::Ignored), (3, episodes_of(3, &[16]))];
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), typed));
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
}

/// Design part 8.2 at a copy hold: another show and season ask the sheet again with them, the new sheet is printed,
/// and its lines are answered; the show sent is the one picked.
#[test]
fn a_copied_shows_sheet_is_asked_again_for_another_show_and_season() {
    let mut doc = copied(show_doc());
    doc.show.as_mut().unwrap().season = Some(1);
    let again = copied(other_show_doc());
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "2\n3\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 900402}, "season": 3});
    assert_eq!(requests[1]["payload"], asked);
    let printed = format!("Season?     [Enter = 1]\n\n{}\n", review_doc::render(&again));
    assert!(out.contains(&printed), "{out}");
    assert_eq!(episodes_in(&requests[2]), (Some(OTHER_SHOW), Some(3), as_shown_after_the_copy()));
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
}

/// The sheet's own show is sent when no identity question was asked, and when Enter at the question has no default.
#[test]
fn a_copied_shows_own_show_is_sent_when_no_identity_was_answered() {
    let mut doc = copied(show_doc());
    doc.points.retain(|point| point.kind != PointKind::Identity);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains(QUESTION_4), "{out}");
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_shown_after_the_copy()));
    let mut doc = copied(show_doc());
    doc.identity.default = None;
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_shown_after_the_copy()));
}

/// T44-R21: no track is asked at a show's copy hold, whatever the document holds, and none is sent.
#[test]
fn a_copied_show_is_asked_no_track() {
    let doc = copied(grouped_doc());
    assert!(doc.points.iter().any(|point| point.kind == PointKind::Subtitles && point.answerable));
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    assert_eq!(answers_in(&requests[1]).0.subtitles, Vec::new());
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_shown_after_the_copy()));
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
    assert!(!out.contains(&review_doc::group_question(&doc.titles[0].items[1])), "{out}");
}

/// Sentence 20's show form: every line answered not wanted, by `n` or by Enter on a line that shows nothing, says so
/// and sends nothing. The input ending in the middle of the lines sends nothing either.
#[test]
fn every_line_of_a_copied_show_answered_n_sends_nothing() {
    let mut doc = copied(show_doc());
    for stdin in ["\n\nn\nn\n\n", "\n\nn\nN\nn\n"] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}: {out}");
        assert_eq!(requests, vec![review_request()], "{stdin:?}");
        assert!(out.ends_with(&format!("{NO_EPISODE_ANSWERED}\n")), "{stdin:?}: {out}");
        assert!(!out.contains(NO_TITLE_ANSWERED) && !out.contains(EXTRACTED), "{stdin:?}: {out}");
    }
    // A line with a suggestion left to Enter is an episode answer: that is sent.
    let (_, _, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\nn\n\n\n", true);
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    // Every line empty, Enter on each: nothing shown anywhere, so every line is not wanted.
    for title in doc.titles.iter_mut() {
        let line = title.episode.as_mut().unwrap();
        (line.episodes, line.suggested, line.fits, line.file) = (Vec::new(), false, None, None);
    }
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]), "{out}");
    assert!(out.ends_with(&format!("{NO_EPISODE_ANSWERED}\n")), "{out}");
    // The input ending in the middle of the lines sends nothing.
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n", true);
    assert_eq!((code, requests), (0, vec![review_request()]));
    assert!(out.ends_with("Nothing was changed.\n"), "{out}");
}

/// A film picked at the identity question of a show's copy hold leads to the film's copy questions as they are: the
/// sheet is asked again with the film, no season is asked, and the film's titles are answered and sent with it.
#[test]
fn a_film_picked_at_a_copied_shows_identity_question_leads_to_the_films_copy_questions() {
    use lazymkv_core::remembered::TitleRole;
    let doc = copied(show_doc());
    let films = copy_hold_doc();
    let then = vec![Say::Ok(value_of(&films)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\nf\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 900403}});
    assert_eq!(requests[1]["payload"], asked);
    assert_eq!(roles_in(&requests[2]), vec![(2, TitleRole::Feature)]);
    assert_eq!(identity_in(&requests[2]), the_film(900403));
    assert_eq!(out.matches("Season?").count(), review_doc::render(&doc).matches("Season?").count(), "{out}");
    for each in films.titles.iter().flat_map(|title| &title.items) {
        assert_eq!(out.matches(&review_doc::question(each)).count(), 1, "{out}");
    }
    // Only the first sheet says what a show's lines take: no line of it is asked, and nothing asks "File it now?".
    let on_the_sheet = review_doc::render(&doc).matches(EACH_TITLE_AFTER_COPY).count();
    assert_eq!(out.matches(EACH_TITLE_AFTER_COPY).count(), on_the_sheet);
    assert!(!out.contains(FILE_IT_NOW_LINE), "{out}");
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
    // Nothing answered of the film's titles says sentence 20 as it is, and sends nothing.
    let then = vec![Say::Ok(value_of(&films))];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "3\n\n\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review"]));
    assert!(out.ends_with(&format!("{NO_TITLE_ANSWERED}\n")), "{out}");
}

/// A TV row picked on a copy hold whose sheet has no show asks its season and the sheet again, as at the gate
/// (T44-R16: the document has a show once the identity is a show), then the lines of the new sheet.
#[test]
fn a_tv_row_after_the_copy_asks_its_season_and_the_sheet_again() {
    let mut doc = identity_doc(three_listed());
    (doc.held, doc.tv) = (HeldAs::AfterCopy, true);
    let again = copied(show_doc());
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "2\n3\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert!(out.contains("Season?  Type a number, or 0 for the specials.\n"), "{out}");
    let asked = json!({"job": JOB, "all": false, "identity": {"kind": "tv", "id": 22}, "season": 3});
    assert_eq!(requests[1]["payload"], asked);
    let tv = TmdbIdentity { kind: TmdbKind::Tv, id: 22 };
    assert_eq!(episodes_in(&requests[2]), (Some(tv), Some(3), as_shown_after_the_copy()));
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
}

/// A group whose first title is answered not wanted is asked with the first wanted title's track, and its answer is
/// sent for each wanted title and not for the not-wanted one; the same when a later title is not wanted.
#[test]
fn a_groups_answer_skips_a_title_answered_not_wanted() {
    use lazymkv_core::remembered::TitleRole;
    let doc = grouped_doc();
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    for (stdin, sent, ignored) in [("\n\nn\n\n\ns\n\ny\n", [2, 1], 3), ("\n\n\nn\n\ns\n\ny\n", [1, 3], 2)] {
        let (code, out, err, guided) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let mut wanted: Vec<_> = sent.iter().map(|title| (*title, 4, sdh.clone())).collect();
        wanted.sort_by_key(|(title, ..)| *title);
        assert_eq!(subtitles_in(&guided[1]), wanted, "{stdin:?}");
        assert!(episodes_in(&guided[1]).2.contains(&(ignored, TitleRole::Ignored)), "{stdin:?}");
        // The list before the last question names the answer under each title it reaches (ctl Important 1).
        let listed = match ignored {
            3 => "Title t01-00802:\n  track 4: SDH\nTitle t02-00803:\n  track 4: SDH\n",
            _ => "Title t00-00801:\n  track 4: SDH\n",
        };
        assert!(out.contains(&format!("Your answers:\n{listed}Files as: ")), "{stdin:?}: {out}");
        assert!(!out.contains(super::NO_CHANGE), "{stdin:?}: {out}");
        let heading = "To give these answers again without the questions:\n";
        let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next()).unwrap_or_else(|| panic!("{out}"));
        let words = shell_words(line);
        let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
        let (_, _, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!(but_for_named(&requests[1]), but_for_named(&guided[1]), "{line}");
    }
}

/// `grouped_doc` with its first line (title 3, the group's first title) suggested as not wanted: no numbers and
/// `left_out` picture, as the engine builds it for a feature with a smaller picture (LO-R7).
fn left_out_doc() -> ReviewDoc {
    let mut doc = grouped_doc();
    let line = doc.titles[0].episode.as_mut().unwrap();
    (line.episodes, line.fits, line.file) = (Vec::new(), None, None);
    line.left_out = Some(lazymkv_core::plan::tv::LeftOut::Picture);
    doc
}

/// The line `review` printed to give the answers again, after its heading.
fn printed_line(out: &str) -> String {
    let heading = "To give these answers again without the questions:\n";
    let line = out.split(heading).nth(1).and_then(|rest| rest.lines().next());
    line.unwrap_or_else(|| panic!("{out}")).to_string()
}

/// LO-R8: Enter on a line suggested as not wanted sends what a typed `n` sends, in the request and in the line printed
/// to give the answers again; the line is asked with its row, and Enter is not refused with sentence 11's last form.
#[test]
fn enter_on_a_line_suggested_as_not_wanted_sends_what_n_sends() {
    use lazymkv_core::remembered::TitleRole;
    let doc = left_out_doc();
    let row = lazymkv_core::review_tv::episode_row(&doc.titles[0], doc.show.as_ref().unwrap());
    assert!(row.contains("not wanted?"), "{row}");
    let (code, out, err, entered) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains("This title has no suggestion."), "{out}");
    assert!(out.contains(&format!("{EACH_TITLE_LINE}\n{row}\n")), "{out}");
    let (code, typed_out, err, typed) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\nn\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{typed_out}");
    assert_eq!(but_for_named(&entered[1]), but_for_named(&typed[1]));
    assert_eq!(printed_line(&out), printed_line(&typed_out));
    assert!(printed_line(&out).contains("--answer \"t00-00801 episode=not_wanted\""), "{out}");
    let roles = vec![(1, episodes_of(3, &[15])), (2, episodes_of(3, &[14])), (3, TitleRole::Ignored)];
    assert_eq!(episodes_in(&entered[1]), (Some(SHOW), Some(3), roles));
    // No file is shown for it before the last question (the sheet's own line ends `and 1 more`).
    let files = out.lines().filter(|line| line.starts_with("Files as: ") && !line.ends_with(" more"));
    assert_eq!(files.count(), 2, "{out}");
}

/// LO-R8: a number typed on a line suggested as not wanted is sent as that episode, as on any line.
#[test]
fn a_number_typed_on_a_line_suggested_as_not_wanted_is_sent() {
    let doc = left_out_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n1\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let roles = vec![(1, episodes_of(3, &[15])), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[1]))];
    assert_eq!(episodes_in(&requests[1]).2, roles);
    assert!(printed_line(&out).contains("--answer \"t00-00801 episode=1\""), "{out}");
}

/// Sentence 12 while extras are kept, at the gate and at a copy hold (KP6-R12).
const EACH_TITLE_WITH_EXTRAS: &str = "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another \
                                      season   x an extra   n not wanted";
const EACH_TITLE_AFTER_COPY_WITH_EXTRAS: &str =
    "Each title:  Enter = as shown, or lazymkv decides where nothing is shown   a number, or 12-13 for two   s2e5 for \
     another season   x an extra   n not wanted";

/// `doc`, a show's sheet, for a job that keeps extras: each line takes `extra` too.
fn keeping_extras(mut doc: ReviewDoc) -> ReviewDoc {
    doc.extras_kept = true;
    for title in &mut doc.titles {
        title.items[0].answers = ["episode", "extra", "not_wanted"].map(str::to_string).to_vec();
    }
    doc
}

/// `grouped_doc` for a job that keeps extras, with one extra that the plan found (title 1), and one that the sheet
/// suggests (title 2, a special feature by its length). Title 3 is suggested as an episode.
fn extras_doc() -> ReviewDoc {
    let mut doc = keeping_extras(grouped_doc());
    for title in &mut doc.titles[1..] {
        let line = title.episode.as_mut().unwrap();
        (line.episodes, line.fits, line.file, line.extra) = (Vec::new(), None, None, true);
    }
    doc.titles[1].episode.as_mut().unwrap().left_out = Some(lazymkv_core::plan::tv::LeftOut::Lengths);
    let planned = &mut doc.titles[2];
    planned.episode.as_mut().unwrap().suggested = false;
    planned.role = "extra".to_string();
    planned.items[0].stands = "extra".to_string();
    doc
}

/// Enter on a line that stands or is suggested as an extra sends `extra`, and so does a typed `x`; none of its tracks
/// is asked. The printed line gives the same answers again.
#[test]
fn enter_and_x_give_extra() {
    use lazymkv_core::remembered::TitleRole;
    let doc = extras_doc();
    let (code, out, err, entered) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    // The sheet says what each line takes, and the questions say the same words.
    assert_eq!(out.matches(EACH_TITLE_WITH_EXTRAS).count(), 2, "{out}");
    let roles = vec![(1, TitleRole::Extra), (2, TitleRole::Extra), (3, episodes_of(3, &[12, 13]))];
    assert_eq!(episodes_in(&entered[1]), (Some(SHOW), Some(3), roles.clone()));
    // Only the episode's track gets the group's answer.
    assert_eq!(subtitles_in(&entered[1]), vec![(3, 4, SubtitleOverride::Keep { role: SubtitleRole::Sdh })]);
    let line = printed_line(&out);
    for given in ["t01-00802 episode=extra", "t02-00803 episode=extra"] {
        assert!(line.contains(&format!("--answer \"{given}\"")), "{line}");
    }
    let words = shell_words(&line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (_, _, _, again) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!(but_for_named(&again[1]), but_for_named(&entered[1]), "{line}");

    let (code, out, err, typed) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\nx\nX\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(but_for_named(&typed[1]), but_for_named(&entered[1]));
    // On a line that shows an episode too.
    let (code, out, err, typed) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\nx\n14\n\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let roles = vec![(1, TitleRole::Extra), (2, episodes_of(3, &[14])), (3, TitleRole::Extra)];
    assert_eq!(episodes_in(&typed[1]).2, roles);

    // For a job that keeps no extras `x` is no answer, as before.
    let (_, out, _, _) = review(&["review", JOB], &show_doc(), vec![], "\n\nx\n", true);
    let refused = "\"x\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.\n";
    assert!(out.contains(refused), "{out}");
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "\n\ny\n", true);
    let refused = "\"y\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, x for an \
                   extra, or n.\n";
    assert!(out.contains(refused), "{out}");
}

/// While extras are kept a line without a suggestion names `x` too (KP6-E17), and so does one that wants a number
/// (PU-15), at the gate and at a copy hold.
#[test]
fn a_line_with_no_suggestion_names_x_while_extras_are_kept() {
    use lazymkv_core::remembered::TitleRole;
    const NO_SUGGESTION: &str = "This title has no suggestion. Type a number, x for an extra, or n.";
    let mut unknown = show_doc();
    let line = unknown.titles[2].episode.as_mut().unwrap();
    (line.episodes, line.suggested, line.fits, line.file) = (Vec::new(), false, None, None);
    let of_season_3 = vec![(1, TitleRole::Extra), (2, episodes_of(3, &[14])), (3, episodes_of(3, &[12, 13]))];
    let of_season_1 = vec![(1, episodes_of(1, &[6])), (2, episodes_of(1, &[5])), (3, TitleRole::Extra)];
    let cases = [
        (unknown, 2, "\n\n\n\n\nx\ny\n", of_season_3),
        (later_disc_doc(), 0, "\n\n\n\nx\n5\n6\ny\n", of_season_1.clone()),
        (copied(later_disc_doc()), 0, "\n\n\n\nx\n5\n6\n", of_season_1),
    ];
    for (doc, at, stdin, roles) in cases {
        let doc = keeping_extras(doc);
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let row = review_tv::episode_row(&doc.titles[at], doc.show.as_ref().unwrap());
        assert!(out.contains(&format!("{row}\n{NO_SUGGESTION}\n{row}\n")), "{out}");
        assert_eq!(out.matches("This title has no suggestion.").count(), 1, "{out}");
        assert_eq!(episodes_in(&requests[1]).2, roles);
    }
}

/// An answer for an extra that the sheet only counts is refused in the words of the JSON form, on a job with one title
/// on its sheet and with several. A title key is not what it lacks.
#[test]
fn an_answer_for_a_counted_extra_says_that_it_takes_none() {
    let mut one = subtitles_doc();
    let mut several = titles_doc(["feature", "cut Extended Cut"]);
    for doc in [&mut one, &mut several] {
        doc.extras_kept = true;
        doc.extras = vec![review_doc::CountedExtra { key: "t02-00804".to_string(), scan_title: 4 }];
        for answer in ["t02-00804 title=feature", "t02-00804 title=not_wanted", "t02-00804 audio 1=drop"] {
            let (code, out, err, requests) =
                review(&["review", JOB, "--answer", answer, "--yes"], doc, vec![], "", false);
            assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]), "{answer}: {err}");
            assert!(err.contains("title 4 is an extra and takes no answer here\n"), "{answer}: {err}");
        }
    }
}

/// `n` on an extra's line, planned or suggested, is not wanted as on any line.
#[test]
fn n_still_gives_not_wanted() {
    use lazymkv_core::remembered::TitleRole;
    let doc = extras_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\nn\nn\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let roles = vec![(1, TitleRole::Ignored), (2, TitleRole::Ignored), (3, episodes_of(3, &[12, 13]))];
    assert_eq!(episodes_in(&requests[1]).2, roles);
    assert!(printed_line(&out).contains("--answer \"t02-00803 episode=not_wanted\""), "{out}");
}

/// At a copy hold Enter on a line that shows nothing sends nothing for it while extras are kept: lazymkv decides
/// (KP6-E3). A line that shows an extra sends it. With no episode among the answers nothing is sent at all.
#[test]
fn a_copied_shows_empty_line_is_left_to_lazymkv_while_extras_are_kept() {
    use lazymkv_core::remembered::TitleRole;
    let mut doc = keeping_extras(copied(show_doc()));
    let shown = doc.titles[1].episode.as_mut().unwrap();
    (shown.episodes, shown.suggested, shown.fits, shown.file, shown.extra) = (Vec::new(), false, None, None, true);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let roles = vec![(2, TitleRole::Extra), (3, episodes_of(3, &[12, 13]))];
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), roles));
    assert_eq!(out.matches(EACH_TITLE_AFTER_COPY_WITH_EXTRAS).count(), 2, "{out}");
    assert!(!out.contains(EACH_TITLE_AFTER_COPY) && !printed_line(&out).contains("t02-00803"), "{out}");
    assert_eq!(out.lines().last(), Some(EXTRACTED), "{out}");
    for stdin in ["\n\nn\n\n\n", "\n\nx\nx\nn\n"] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
        assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]), "{stdin:?}: {out}");
        assert!(out.ends_with(&format!("{NO_EPISODE_ANSWERED}\n")), "{stdin:?}: {out}");
    }
}

/// On a film's sheet a title's question offers an extra while extras are kept, and its tracks are then not asked.
#[test]
fn a_title_called_an_extra_is_not_asked_its_tracks() {
    use lazymkv_core::remembered::TitleRole;
    let mut doc = two_titles_with_tracks();
    doc.extras_kept = true;
    for title in &mut doc.titles {
        title.items[0].answers = ["feature", "cut", "extra", "not_wanted"].map(str::to_string).to_vec();
    }
    let track = review_doc::question(&doc.titles[0].items[1]);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "x\n\nd\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.matches(&track).count(), 1, "{out}");
    let roles: Vec<(u32, TitleRole)> =
        answers_in(&requests[1]).0.titles.iter().map(|each| (each.title, each.role.clone())).collect();
    assert_eq!(roles, vec![(2, TitleRole::Extra), (3, TitleRole::Feature)]);
    assert!(out.contains("title t00-00801: an extra"), "{out}");
    assert!(printed_line(&out).contains(&format!("--answer \"{KEY} title=extra\"")), "{out}");
}

/// A line with neither numbers nor `left_out` still has no Enter (sentence 11's last form), beside a line suggested
/// as not wanted.
#[test]
fn a_line_with_no_suggestion_beside_one_suggested_as_not_wanted_has_no_enter() {
    use lazymkv_core::remembered::TitleRole;
    let mut doc = left_out_doc();
    let line = doc.titles[2].episode.as_mut().unwrap();
    (line.episodes, line.suggested, line.fits, line.file) = (Vec::new(), false, None, None);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\nn\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.matches("This title has no suggestion. Type a number, or n.\n").count(), 1, "{out}");
    let roles = vec![(1, TitleRole::Ignored), (2, episodes_of(3, &[14])), (3, TitleRole::Ignored)];
    assert_eq!(episodes_in(&requests[1]).2, roles);
}

/// The tracks of a title answered not wanted with Enter on its suggestion are not asked: the group is asked with the
/// next wanted title's track, and its answer is sent for the wanted titles only.
#[test]
fn the_tracks_of_a_title_left_out_with_enter_are_not_asked() {
    let doc = left_out_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    assert_eq!(subtitles_in(&requests[1]), vec![(1, 4, sdh.clone()), (2, 4, sdh)]);
    assert_eq!(out.matches(&review_doc::group_question(&doc.titles[1].items[1])).count(), 1, "{out}");
    assert!(!out.contains("Title t00-00801:"), "{out}");
    assert!(out.contains("Your answers:\nTitle t01-00802:\n  track 4: SDH\nTitle t02-00803:\n  track 4: SDH\n"),
            "{out}");
}

/// The question of a later disc with no earlier one known (PU-15).
const FIRST_QUESTION: &str =
    "First episode on this disc?  Type its number, or Enter to type each title's number yourself.";
/// What a wrong answer to it says.
const NOT_A_FIRST: &str = "Not an episode number. Type a number from 1.\n";

/// `show_doc` for disc 2 of season 1 with no earlier disc known (PU-15): the season lists 12 episodes, every line
/// wants a number, and the sheet asks which episode comes first.
fn later_disc_doc() -> ReviewDoc {
    use lazymkv_core::review_doc::{DocEpisode, FirstEpisode};
    let mut doc = show_doc();
    let show = doc.show.as_mut().unwrap();
    (show.season, show.start, show.after) = (Some(1), 1, None);
    show.first = Some(FirstEpisode::Ask(2));
    show.listed = (1..=12).map(|number| DocEpisode { number, name: None, minutes: Some(22) }).collect();
    for title in &mut doc.titles {
        let line = title.episode.as_mut().unwrap();
        (line.season, line.episodes, line.fits, line.file) = (Some(1), Vec::new(), None, None);
    }
    doc
}

/// `later_disc_doc` as the engine builds it with `first`: each title in the lines' order takes the next number.
fn given_first_doc(first: u32) -> ReviewDoc {
    let mut doc = later_disc_doc();
    let show = doc.show.as_mut().unwrap();
    (show.first, show.start) = (Some(lazymkv_core::review_doc::FirstEpisode::Given), first);
    let show = show.clone();
    for (title, number) in doc.titles.iter_mut().zip(first..) {
        let line = title.episode.as_mut().unwrap();
        line.episodes = vec![number];
        line.fits = Some(true);
        line.file = review_tv::episode_path(&show, Some(1), &[number]);
    }
    doc
}

/// The roles of the three lines of `given_first_doc(first)`, by scan title.
fn from_first(first: u32) -> Vec<(u32, lazymkv_core::remembered::TitleRole)> {
    vec![(1, episodes_of(1, &[first + 2])), (2, episodes_of(1, &[first + 1])), (3, episodes_of(1, &[first]))]
}

/// PU-15: the first episode is asked after the season; a number asks the sheet again with it, the new sheet is
/// printed, and Enter takes its numbers. After another season it is asked of the sheet that season gave.
#[test]
fn the_first_episode_is_asked_after_the_season_and_the_sheet_comes_again() {
    let doc = later_disc_doc();
    let given = given_first_doc(9);
    let then = vec![Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n1\n9\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let identity = json!({"kind": "tv", "id": 900401});
    let asked = json!({"job": JOB, "all": false, "identity": identity, "season": 1, "first": 9});
    assert_eq!(requests[1]["payload"], asked);
    let printed = format!("{FIRST_QUESTION}\n\n{}\n", review_doc::render(&given));
    assert!(out.contains("Season?     [Enter = 1]\n") && out.contains(&printed), "{out}");
    assert_eq!(out.matches(FIRST_QUESTION).count(), 1, "{out}");
    assert_eq!(episodes_in(&requests[2]), (Some(SHOW), Some(1), from_first(9)));

    // Built for season 3: the sheet is asked again for season 1 before the first episode is asked.
    let mut built = show_doc();
    built.show.as_mut().unwrap().season = Some(3);
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &built, then, "\n1\n9\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": identity, "season": 1}));
    assert_eq!(requests[2]["payload"], asked);
    assert_eq!(episodes_in(&requests[3]), (Some(SHOW), Some(1), from_first(9)));
}

/// An answer that is no number from 1 is said so and the question asked again. When the input ends there, nothing
/// is sent.
#[test]
fn a_wrong_first_episode_is_asked_again() {
    let doc = later_disc_doc();
    let then = vec![Say::Ok(value_of(&given_first_doc(9))), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n\n0\nx\n9\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let refused = format!("{FIRST_QUESTION}\n{NOT_A_FIRST}");
    assert!(out.contains(&format!("{refused}{refused}{FIRST_QUESTION}\n")), "{out}");
    assert_eq!(out.matches(NOT_A_FIRST).count(), 2, "{out}");
    assert_eq!(requests[1]["payload"]["first"], json!(9));

    let (code, out, _, requests) = review(&["review", JOB], &doc, Vec::new(), "\n\n", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.ends_with(&format!("{FIRST_QUESTION}\nNothing was changed.\n")), "{out}");
    assert_eq!(kinds(&requests), ["review"], "{out}");
}

/// Enter asks no other sheet, and a line that wants a number has no Enter: each title is typed.
#[test]
fn enter_at_the_first_episode_asks_every_title() {
    let doc = later_disc_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n4\n5\n6\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
    let row = review_tv::episode_row(&doc.titles[0], doc.show.as_ref().unwrap());
    let refused = format!("{row}\nThis title has no suggestion. Type a number, or n.\n{row}\n");
    assert!(out.contains(&format!("{FIRST_QUESTION}\n")) && out.contains(&refused), "{out}");
    assert_eq!(episodes_in(&requests[1]).2, from_first(4));
}

/// At a hold after the copy, Enter does not drop a title that wants a number; a line with nothing suggested still
/// takes Enter as not wanted (T44-R19).
#[test]
fn at_a_copy_hold_enter_does_not_drop_a_title_that_wants_a_number() {
    use lazymkv_core::remembered::TitleRole;
    let doc = copied(later_disc_doc());
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n4\n\nn\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(FIRST_QUESTION), "{out}");
    assert_eq!(out.matches("This title has no suggestion. Type a number, or n.\n").count(), 2, "{out}");
    let roles = vec![(1, TitleRole::Ignored), (2, TitleRole::Ignored), (3, episodes_of(1, &[4]))];
    assert_eq!(episodes_in(&requests[1]).2, roles);
}

/// A first episode past the season's list is taken, and each file with no episode name is said before the last
/// question.
#[test]
fn a_first_episode_past_the_season_is_shown_as_unlisted() {
    let doc = later_disc_doc();
    let then = vec![Say::Ok(value_of(&given_first_doc(90))), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n\n90\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let notes: String = (90..=92)
        .map(|number| {
            format!(
                "Episode {number} is not in TMDb's list for season 1 (12 episodes), so its file will carry no \
                 episode name.\n"
            )
        })
        .collect();
    assert!(out.contains(&format!("{notes}{FILE_IT_NOW_LINE}\n")), "{out}");
    assert_eq!(episodes_in(&requests[2]).2, from_first(90));
}

/// The sheet of a disc whose earlier one is known asks no first episode.
#[test]
fn a_sheet_with_an_earlier_disc_known_asks_no_first_episode() {
    let doc = show_doc();
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(!out.contains("First episode on this disc?"), "{out}");
    assert_eq!(kinds(&requests), ["review", "review_action"]);
}

/// A group's answer after a first episode is given: the line printed gives it for every title, since that line's sheet
/// lists the group by scan title and so starts it with another one. Run there, it sends the same request.
#[test]
fn a_groups_answer_after_a_first_episode_is_printed_for_every_title() {
    let asks = grouped(later_disc_doc(), [2, 1, 0]);
    let given = grouped(given_first_doc(9), [0, 1, 2]);
    let sdh = SubtitleOverride::Keep { role: SubtitleRole::Sdh };
    let then = vec![Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let stdin = "\n\n9\n\n\n\ns\n\ny\n";
    let (code, out, err, guided) = review(&["review", JOB], &asks, then, stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(subtitles_in(&guided[2]), vec![(1, 4, sdh.clone()), (2, 4, sdh.clone()), (3, 4, sdh)]);
    let line = printed_line(&out);
    let words = shell_words(&line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, again, err, requests) = review(&argv, &asks, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{again}");
    // The guided run asked one sheet more, so the two requests differ in their IDs alone.
    assert_eq!(but_for_named(&requests[1])["payload"], but_for_named(&guided[2])["payload"], "{line}");
}

/// The same after `e`: the line's sheet starts the group with a title that is the last one here. So its answer would be
/// repeated onto the titles that were passed with Enter, and the line gives those their word too (RP-E82).
#[test]
fn one_titles_answer_after_a_first_episode_does_not_reach_the_others_on_the_line() {
    let asks = grouped(later_disc_doc(), [2, 1, 0]);
    let given = grouped(given_first_doc(9), [0, 1, 2]);
    let then = vec![Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let stdin = "\n\n9\n\n\n\ne\n\n\n\n\nd\n\ny\n";
    let (code, out, err, guided) = review(&["review", JOB], &asks, then, stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(subtitles_in(&guided[2]), vec![(1, 4, SubtitleOverride::Drop)]);
    let line = printed_line(&out);
    let words = shell_words(&line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, again, err, requests) = review(&argv, &asks, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""), "{again}");
    assert_eq!(but_for_named(&requests[1])["payload"], but_for_named(&guided[2])["payload"], "{line}");
    assert!(!line.contains("sub 5"), "{line}");
}

/// An episodes point that takes no answers is asked no first episode.
#[test]
fn a_first_episode_is_not_asked_of_a_point_that_takes_no_answers() {
    let mut doc = later_disc_doc();
    doc.points[1].answerable = false;
    let (code, out, err, requests) = review(&["review", JOB], &doc, Vec::new(), "\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(FILE_IT_NOW_LINE) && !out.contains(FIRST_QUESTION), "{out}");
    assert_eq!(kinds(&requests), ["review"]);
}

/// At a hold after the copy a number asks the sheet again with it, and then the lines.
#[test]
fn a_first_episode_at_a_copy_hold_asks_the_sheet_again() {
    use lazymkv_core::remembered::TitleRole;
    let doc = copied(later_disc_doc());
    let then = vec![Say::Ok(value_of(&copied(given_first_doc(9)))), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n\n9\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"]["first"], json!(9));
    let roles = vec![(1, TitleRole::Ignored), (2, episodes_of(1, &[10])), (3, episodes_of(1, &[9]))];
    assert_eq!(episodes_in(&requests[2]).2, roles);
}

/// A refusal of the sheet asked with a first episode is printed, ends with exit 1, and approves nothing.
#[test]
fn a_refused_first_episode_exits_1_and_approves_nothing() {
    let then = vec![Say::Error("made-up refusal")];
    let (code, out, err, requests) = review(&["review", JOB], &later_disc_doc(), then, "\n\n9\n", true);
    assert_eq!((code, kinds(&requests)), (1, vec!["review", "review"]), "{out}");
    assert_eq!(err, "lazymkvctl: made-up refusal\n");
}

/// Another show picked, then a first episode: the request with the first episode names the picked show.
#[test]
fn a_first_episode_after_another_show_is_asked_for_that_show() {
    let doc = later_disc_doc();
    let given = given_first_doc(9);
    let then = vec![Say::Ok(value_of(&doc)), Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "2\n\n9\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let identity = json!({"kind": "tv", "id": 900402});
    let asked = json!({"job": JOB, "all": false, "identity": identity, "season": 1, "first": 9});
    assert_eq!(requests[2]["payload"], asked);
    assert_eq!(episodes_in(&requests[3]), (Some(OTHER_SHOW), Some(1), from_first(9)));
}

// ---- Which folder of the library (the library folders plan, Task 5; LF-R4, LF-R6 to LF-R8 and LF-R14) ----

/// The film's folder as a person makes it, one a year off, and the namer's own.
const BY_HAND: &str = "Made-Up (2000)";
const A_YEAR_OFF: &str = "Made Up (2001)";
const NAMERS: &str = "Made Up (2000) {tmdb-900001}";
/// The start of sentence 3 of that plan, and its three ends.
const WHICH_FOLDER: &str = "Which folder should it go in? Type a number from the list, or \"new\".     [Enter = ";
const TAKES_1: &str = "1]\n";
const LEAVES_IT_OPEN: &str = "leave it open]\n";
const LEAVES_IT: &str = "leave it as it is]\n";
const TAKES_IT: &str = "take it]\n";
/// What is said before and after an approval that leaves the folder open.
const FOLDER_LEFT: &str = "Not answered: which folder it goes in. Filing now would hold the job again.\n";
const HELD_FOR_THE_FOLDER: &str = "Accepted. The job will be held again until which folder it goes in is answered.\n";
/// The same two while a folder that was picked is gone.
const GONE_LEFT: &str = "Not answered: which folder it goes in. Filing now looks for the old folder again, and holds \
                         the job again if it is still gone.\n";
const HELD_IF_STILL_GONE: &str =
    "Accepted. lazymkv looks for the old folder again, and holds the job again if it is still gone.\n";

/// `doc` with these folders of the library, and the folder point after its identity point: open, or closed with the
/// folder `using` (None: the namer's own).
fn with_folders(mut doc: ReviewDoc, found: &[&str], open: bool, using: Option<&str>) -> ReviewDoc {
    let point = Point {
        kind: PointKind::Folder,
        reasons: if open { vec![ReviewReason::FolderFound] } else { Vec::new() },
        title_key: None,
        sentence: "Folder: made-up sentence.".to_string(),
        answerable: true,
        items: vec!["folder".to_string()],
        group: Vec::new(),
        facts: Vec::new(),
    };
    let at = doc.points.iter().filter(|point| point.kind == PointKind::Identity).count();
    doc.points.insert(at, point);
    let found = found.iter().map(|name| FoundFolder { name: name.to_string(), used_for: None }).collect();
    let (using, new) = (using.map(str::to_string), NAMERS.to_string());
    doc.folder = Some(DocFolder { found, gone: None, using, new, another: false });
    doc
}

/// `doc` with the folder question open over `found`.
fn asking(doc: ReviewDoc, found: &[&str]) -> ReviewDoc {
    with_folders(doc, found, true, None)
}

/// A job held for the folder alone, with `found` in the library.
fn folder_doc(found: &[&str]) -> ReviewDoc {
    asking(doc_of(Vec::new(), Vec::new()), found)
}

/// `folder_doc` of a job whose folder `BY_HAND` was picked and is gone.
fn gone_doc(found: &[&str]) -> ReviewDoc {
    let mut doc = folder_doc(found);
    doc.folder.as_mut().unwrap().gone = Some(BY_HAND.to_string());
    doc
}

/// `folder_doc` of a job that is filed in `using`.
fn filed_in(using: Option<&str>, found: &[&str]) -> ReviewDoc {
    let mut doc = with_folders(doc_of(Vec::new(), Vec::new()), found, false, using);
    doc.held = HeldAs::Filed;
    doc
}

/// The folder that a `review_action`'s answers name.
fn folder_in(request: &Value) -> Option<FolderAnswer> {
    overrides_from_value(&request["payload"]["overrides"]).unwrap().folder
}

fn using(name: &str) -> Option<FolderAnswer> {
    Some(FolderAnswer::Use(name.to_string()))
}

/// The answers that name the folder `name` and nothing else.
fn only_the_folder(name: &str) -> Overrides {
    Overrides { folder: using(name), ..Overrides::default() }
}

/// The one folder is Enter's answer. It is sent and listed, the user named nothing by it (KP3-E1), and the line that
/// gives the answers again holds it.
#[test]
fn enter_takes_the_only_folder() {
    let doc = folder_doc(&[BY_HAND]);
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let line = format!("lazymkvctl review {JOB} --answer \"folder=1\" --yes");
    let expected = format!(
        "{}\n{WHICH_FOLDER}{TAKES_1}Your answers:\n  the folder: {BY_HAND}\n{FILE_IT_NOW_LINE}\n\
         To give these answers again without the questions:\n{line}\n{ACCEPTED}\n",
        review_doc::render(&doc)
    );
    assert_eq!(out, expected, "\n{out}");
    assert_eq!(answers_in(&requests[1]), (only_the_folder(BY_HAND), vec![]));
    assert_eq!(requests[1]["payload"].get("named"), None);
    let copied = copied_line_request(&out, &doc, vec![Say::Ok(Value::Null)]);
    assert_eq!(but_for_named(&copied), but_for_named(&requests[1]));
    assert_eq!(named_in(&copied), [("folder".to_string(), "1".to_string())]);
}

/// LF-R4, LF-R6: Enter takes none of two folders, nor one that is used for another film. The question is then said to
/// be open before and after filing, and never that the job would file as it stands.
#[test]
fn enter_leaves_two_folders_or_a_marked_one_open() {
    let mut marked = folder_doc(&[BY_HAND]);
    marked.folder.as_mut().unwrap().found[0].used_for = Some("Another Made Up".to_string());
    for doc in [folder_doc(&[BY_HAND, A_YEAR_OFF]), marked] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\ny\n", true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert!(out.contains(&format!("\n{WHICH_FOLDER}{LEAVES_IT_OPEN}{FOLDER_LEFT}{FILE_IT_NOW_LINE}\n")), "{out}");
        assert!(out.ends_with(&format!("lazymkvctl review {JOB} --yes\n{HELD_FOR_THE_FOLDER}")), "{out}");
        assert!(!out.contains("change nothing") && !out.contains(ACCEPTED), "{out}");
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
        // The one-line form says it too.
        let (code, out, _, _) = review(&["review", JOB, "--yes"], &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, out.as_str()), (0, HELD_FOR_THE_FOLDER));
    }
}

#[test]
fn a_number_and_new_are_sent() {
    let doc = folder_doc(&[BY_HAND, A_YEAR_OFF]);
    let cases = [
        ("2", "2", using(A_YEAR_OFF), format!("  the folder: {A_YEAR_OFF}\n")),
        ("new", "new", Some(FolderAnswer::New), "  the folder: a new one\n".to_string()),
        ("New", "new", Some(FolderAnswer::New), "  the folder: a new one\n".to_string()),
    ];
    for (typed, word, sent, listed) in cases {
        let stdin = format!("{typed}\ny\n");
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{typed}: {out}");
        assert_eq!(folder_in(&requests[1]), sent, "{typed}");
        assert_eq!(named_in(&requests[1]), [("folder".to_string(), word.to_string())], "{typed}");
        assert!(out.contains(&format!("Your answers:\n{listed}{FILE_IT_NOW_LINE}\n")), "{typed}: {out}");
        assert!(out.contains(&format!("--answer \"folder={word}\" --yes\n{ACCEPTED}\n")), "{typed}: {out}");
        assert!(!out.contains("Not answered"), "{typed}: {out}");
    }
}

/// Sentence 5: what is no answer, and a number that is not on the list, are refused in core's words and asked again.
#[test]
fn a_wrong_word_for_the_folder_is_asked_again() {
    let doc = folder_doc(&[BY_HAND, A_YEAR_OFF]);
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "3\nx\n1\ny\n", true);
    assert_eq!(code, 0, "{out}");
    let question = format!("{WHICH_FOLDER}{LEAVES_IT_OPEN}");
    let asked = format!(
        "{question}there is no folder 3 on this sheet: answer with a number from 1 to 2, or new\n\
         {question}\"x\" is not an answer for folder (a number from the list, or new)\n{question}Your answers:\n"
    );
    assert!(out.contains(&asked), "{out}");
    assert_eq!(folder_in(&requests[1]), using(BY_HAND));
    // The input ends at the question: nothing is sent.
    for stdin in ["", "3\n"] {
        let (code, out, _, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
        assert_eq!((code, requests), (0, vec![review_request()]), "{stdin:?}");
        assert!(out.ends_with("Nothing was changed.\n"), "{stdin:?}: {out}");
    }
}

/// The folder that was picked is gone and no other looks like the film: only `new` is an answer. Enter leaves the
/// question open, and the approval then looks for that folder again.
#[test]
fn an_empty_list_asks_for_new_alone() {
    let doc = gone_doc(&[]);
    let question = "Type \"new\" for a new folder. If the old one has its name back, just press Enter.     \
                    [Enter = leave it open]\n";
    let then = || vec![Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then(), "1\nnew\ny\n", true);
    assert_eq!(code, 0, "{out}");
    let refused = "there is no folder 1 on this sheet: answer with new\n";
    assert!(out.contains(&format!("\n{question}{refused}{question}Your answers:\n  the folder: a new one\n")), "{out}");
    assert_eq!(folder_in(&requests[1]), Some(FolderAnswer::New));
    let (_, out, _, _) = review(&["review", JOB], &doc, then(), "\ny\n", true);
    assert!(out.contains(&format!("\n{question}{GONE_LEFT}{FILE_IT_NOW_LINE}\n")), "{out}");
    assert!(out.ends_with(&format!("lazymkvctl review {JOB} --yes\n{HELD_IF_STILL_GONE}")), "{out}");
}

/// While a picked folder is gone an approval without an answer looks for it again, with others in the list too and in
/// one line: it is not said that the job is held whatever happens. What else is left open is said as always.
#[test]
fn a_folder_that_is_gone_is_said_to_be_looked_for_again() {
    let then = || vec![Say::Ok(Value::Null)];
    for doc in [gone_doc(&[]), gone_doc(&[A_YEAR_OFF]), gone_doc(&[A_YEAR_OFF, "Made Up"])] {
        let (code, out, err, requests) = review(&["review", JOB, "--yes"], &doc, then(), "", false);
        assert_eq!((code, out.as_str(), err.as_str()), (0, HELD_IF_STILL_GONE, ""));
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
        // Once a folder is answered nothing is left open.
        let (_, out, _, _) = review(&["review", JOB], &doc, then(), "new\ny\n", true);
        assert!(!out.contains("Not answered") && out.ends_with(&format!("\n{ACCEPTED}\n")), "{out}");
    }
    // Enter leaves it open also with one folder in the list, which is taken when it is typed.
    for doc in [gone_doc(&[A_YEAR_OFF]), gone_doc(&[A_YEAR_OFF, "Made Up"])] {
        let (_, out, _, requests) = review(&["review", JOB], &doc, then(), "\ny\n", true);
        assert!(out.contains(&format!("{WHICH_FOLDER}{LEAVES_IT_OPEN}{GONE_LEFT}{FILE_IT_NOW_LINE}\n")), "{out}");
        assert!(out.ends_with(HELD_IF_STILL_GONE), "{out}");
        assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
        let (_, out, _, requests) = review(&["review", JOB], &doc, then(), "1\ny\n", true);
        assert_eq!(folder_in(&requests[1]), using(A_YEAR_OFF), "{out}");
        assert!(!out.contains("Not answered") && out.ends_with(&format!("\n{ACCEPTED}\n")), "{out}");
    }
    let mut both = asking(collision_doc(), &[]);
    both.folder.as_mut().unwrap().gone = Some(BY_HAND.to_string());
    let (_, out, _, _) = review(&["review", JOB], &both, then(), "\n\ny\n", true);
    let file = format!("Not answered: the file at {FINAL}. Filing now would hold the job again.\n");
    assert!(out.contains(&format!("{GONE_LEFT}{file}")), "{out}");
    let file = format!("Accepted. The job will be held again until the file at {FINAL} is answered.\n");
    assert!(out.ends_with(&format!("{HELD_IF_STILL_GONE}{file}")), "{out}");
}

/// A filed job is in no hold, so nothing holds it "again": what is left open would hold it for the first time. Its own
/// folder is never open; the one of another film that is picked can be.
#[test]
fn what_is_left_open_on_a_filed_job_would_hold_it() {
    let filed = |mut doc: ReviewDoc| {
        doc.held = HeldAs::Filed;
        doc
    };
    let first = filed(identity_doc(three_listed()));
    let folder = "Not answered: which folder it goes in.";
    let file = format!("the file at {FINAL}");
    let cases = [
        (folder_doc(&[BY_HAND, A_YEAR_OFF]), format!("{folder} Filing now would hold the job."),
         "The job will be held until which folder it goes in is answered.".to_string()),
        (gone_doc(&[]), format!("{folder} Filing now looks for the old folder again, and holds the job if it is still \
                                 gone."),
         "lazymkv looks for the old folder again, and holds the job if it is still gone.".to_string()),
    ];
    for (again, before, after) in cases {
        let then = vec![Say::Ok(value_of(&filed(again))), Say::Ok(Value::Null)];
        let (code, out, err, requests) = review(&["review", JOB], &first, then, "3\n\ny\n", true);
        assert_eq!((code, err.as_str(), kinds(&requests).len()), (0, "", 3), "{out}");
        assert!(out.contains(&format!("\n{before}\n{FILE_AGAIN_LINE}\n")), "{out}");
        assert!(out.ends_with(&format!("\nAccepted. {after}\n")), "{out}");
    }
    // A file in the way of the job's own film, beside an answer about a track. In one line too.
    let doc = with_a_file_at(filed(subtitles_doc()), 0, FINAL);
    let (code, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "s\n\n\ny\n", true);
    let before = format!("Not answered: {file}. Filing now would hold the job.");
    let after = format!("Accepted. The job will be held until {file} is answered.\n");
    assert!(out.contains(&format!("\n{before}\n{FILE_AGAIN_LINE}\n")) && out.ends_with(&after), "{out}");
    let answer = format!("{KEY} sub 9=sdh");
    let argv = ["review", JOB, "--answer", &answer, "--yes"];
    let one_line = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, one_line.0, one_line.1), (0, 0, after));
    // It is in no other film's way (RF-R17).
    let doc = with_a_file_at(first, 0, FINAL);
    let argv = ["review", JOB, "--answer", "identity=3", "--yes"];
    let (code, out, _, _) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, out), (0, format!("{REFILED}\n")));
}

/// LF-R14: a filed job is asked too. Enter, and the folder it is filed in, change nothing; another one files it again.
#[test]
fn a_filed_job_is_asked_and_stays_as_it_is_with_enter() {
    let doc = filed_in(Some(BY_HAND), &[BY_HAND, A_YEAR_OFF]);
    for stdin in ["\n", "1\n"] {
        let (code, out, err, requests) = review(&["review", JOB], &doc, vec![], stdin, true);
        assert_eq!((code, err.as_str(), requests), (0, "", vec![review_request()]), "{stdin:?}: {out}");
        assert!(out.ends_with(&format!("\n{WHICH_FOLDER}{LEAVES_IT}{NO_CHANGE_FILED}\n")), "{stdin:?}: {out}");
    }
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "2\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("Your answers:\n  the folder: {A_YEAR_OFF}\n{FILE_AGAIN_LINE}\n")), "{out}");
    assert_eq!(answers_in_action(&requests[1], "refinalise"), (only_the_folder(A_YEAR_OFF), vec![]));
    assert_eq!(named_in(&requests[1]), [("folder".to_string(), "2".to_string())]);
    let sent = requests[1]["payload"].clone();
    // One line does the same.
    let refiled = format!("  the folder: {A_YEAR_OFF}\n{REFILED}");
    for (word, printed) in [("1", NO_CHANGE_FILED), ("2", refiled.as_str())] {
        let given = format!("folder={word}");
        let argv = ["review", JOB, "--answer", &given, "--yes"];
        let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, err.as_str(), out), (0, "", format!("{printed}\n")), "{word}");
        assert_eq!(requests.get(1).map(|request| request["payload"].clone()), (word == "2").then(|| sent.clone()));
    }
}

/// KP3-R9 for the folder a job is filed in, typed beside an answer that changes a track: it is sent as named, and
/// neither listed nor repeated in the line.
#[test]
fn the_folder_a_job_is_filed_in_is_sent_as_named_only() {
    let mut doc = with_folders(subtitles_doc(), &[BY_HAND], false, Some(BY_HAND));
    doc.held = HeldAs::Filed;
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "1\ns\n\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("Your answers:\n  track 9: SDH\n{FILE_AGAIN_LINE}\n")), "{out}");
    assert!(!printed_line(&out).contains("folder"), "{out}");
    assert_eq!(folder_in(&requests[1]), None);
    let named = [("folder".to_string(), "1".to_string()), (format!("{KEY} sub 9"), "sdh".to_string())];
    assert_eq!(named_in(&requests[1]), named);
}

/// On a held job the folder that stands is an answer: an earlier approval may have named another. So it is listed and
/// sent, in one line too, and Enter sends nothing.
#[test]
fn a_held_job_is_sent_the_folder_that_stands() {
    let doc = with_folders(subtitles_doc(), &[BY_HAND], false, Some(BY_HAND));
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "1\n\n\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("\n{WHICH_FOLDER}{LEAVES_IT}")), "{out}");
    assert!(out.contains(&format!("Your answers:\n  the folder: {BY_HAND}\n{FILE_IT_NOW_LINE}\n")), "{out}");
    assert_eq!(folder_in(&requests[1]), using(BY_HAND));
    let argv = ["review", JOB, "--answer", "folder=1", "--yes"];
    let (code, out, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, out), (0, format!("  the folder: {BY_HAND}\n{ACCEPTED}\n")));
    assert_eq!(folder_in(&requests[1]), using(BY_HAND));
    let (_, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\ny\n", true);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "action": "approve"}));
    assert!(out.contains(&format!("{}\n{FILE_IT_NOW_LINE}\n", super::NO_CHANGE)), "{out}");
    assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
}

/// The folder is asked after the film and before the titles and their tracks.
#[test]
fn the_folder_is_asked_between_the_film_and_the_titles() {
    let mut doc = asking(proposed_with_identity(), &[BY_HAND]);
    doc.titles[0].items[0].proposed = None;
    let (code, out, _, _) = review(&["review", JOB], &doc, vec![], "", true);
    assert_eq!(code, 0);
    assert!(out.ends_with(&format!("{QUESTION_4_AS_IT_IS}\nNothing was changed.\n")), "{out}");
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "\n\n", true);
    let title = review_doc::question(&doc.titles[0].items[0]);
    let asked = format!("{QUESTION_4_AS_IT_IS}\n{WHICH_FOLDER}{TAKES_1}{title}\nNothing was changed.\n");
    assert!(out.ends_with(&asked), "{out}");
}

/// A sheet without folders is asked, answered and explained as before, byte for byte.
#[test]
fn a_sheet_without_folders_asks_nothing_new() {
    let doc = subtitles_doc();
    let questions = doc.titles[0].items.iter().map(|item| format!("{}\n", review_doc::question(item)));
    let asked = format!("{}\n{}", review_doc::render(&doc), questions.collect::<String>());
    let line = |answers: &str| {
        let line = format!("lazymkvctl review {JOB} {answers}--yes");
        format!("{FILE_IT_NOW_LINE}\nTo give these answers again without the questions:\n{line}\n{ACCEPTED}\n")
    };
    let nothing = format!("{asked}{}\n{}", super::NO_CHANGE, line(""));
    let sdh = format!("{asked}Your answers:\n  track 9: SDH\n{}", line(&format!("--answer \"{KEY} sub 9=sdh\" ")));
    for (stdin, expected) in [("\n\ny\n", nothing), ("s\n\ny\n", sdh)] {
        let (_, out, err, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!((out, err.as_str()), (expected, ""), "{stdin:?}");
    }
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "", false);
    assert_eq!(out, format!("{}\n{HELD_HINT}", review_doc::render(&doc)));
}

/// A folder point without folders, as when the job's folder.json does not read, takes no answer: nothing is asked. An
/// approval looks again, so neither of the two sentences about filing now is said.
#[test]
fn a_folder_point_that_takes_no_answer_is_not_asked() {
    let mut doc = folder_doc(&[]);
    doc.folder = None;
    (doc.points[0].answerable, doc.points[0].items) = (false, Vec::new());
    let (code, out, _, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "y\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review_action"]));
    assert!(out.starts_with(&format!("{}\n{FILE_IT_NOW_LINE}\n", review_doc::render(&doc))), "{out}");
    assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "", false);
    assert!(out.ends_with(HELD_HINT), "{out}");
}

/// Nothing is asked of the folder at a hold after the copy, whatever the sheet holds.
#[test]
fn a_job_held_after_its_copy_is_not_asked_for_the_folder() {
    let doc = asking(copy_hold_doc(), &[BY_HAND]);
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "", true);
    assert!(!out.contains("Which folder"), "{out}");
}

/// The help under a sheet that is only shown names the ID `folder` where the sheet takes it.
#[test]
fn the_hint_names_the_folder_where_it_is_asked() {
    let (_, out, _, _) = review(&["review", JOB], &folder_doc(&[BY_HAND]), vec![], "", false);
    let held = "To answer it, run lazymkvctl review made-up-1 at a terminal, or give --answer ID=WORD and --yes. An \
                ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \"identity\" for the movie, \
                \"collision\" for a file already in the library, and \"folder\" for the folder in your library.\n";
    assert!(out.ends_with(held), "{out}");
    let (_, out, _, _) = review(&["review", JOB], &filed_in(None, &[BY_HAND]), vec![], "", false);
    let filed = "To change it, run lazymkvctl review made-up-1 at a terminal, or give --answer ID=WORD and --yes. An \
                 ID is \"sub 9\" or \"audio 2\" for a track, \"title\" for a title, \"identity\" for the movie, and \
                 \"folder\" for the folder in your library.\n";
    assert!(out.ends_with(filed), "{out}");
}

/// The list and the answer are of the sheet built for the picked film: that sheet is printed whole although it asks
/// no titles, since its folders must be seen.
#[test]
fn another_film_and_its_folder_are_answered_in_one_go() {
    let mut doc = asking(the_identity_doc_with_tracks(), &[BY_HAND]);
    doc.identity.candidates = three_listed();
    let mut again = the_identity_doc_with_tracks();
    again = asking(again, &["Made Up Three", "Made-Up Three (1999)"]);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "3\n2\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let shown = format!("{QUESTION_4_AS_IT_IS}\n\n{}\n{WHICH_FOLDER}{LEAVES_IT_OPEN}", review_doc::render(&again));
    assert!(out.contains(&shown), "{out}");
    let listed = "Your answers:\n  the movie: Made Up Three, TMDb 33\n  the folder: Made-Up Three (1999)\n";
    assert!(out.contains(listed), "{out}");
    assert_eq!((identity_in(&requests[2]), folder_in(&requests[2])), (the_film(33), using("Made-Up Three (1999)")));
    // The line asks the sheet for the film again, so its number means the same folder.
    assert!(printed_line(&out).contains("--answer \"identity=movie 33\" --answer \"folder=2\" --yes"), "{out}");
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    assert_eq!(but_for_named(&copied_line_request(&out, &doc, then)), but_for_named(&requests[2]));
}

/// A filed film is given another one: the sheet is asked for again, and the film alone is a change although it is the
/// one the new sheet is built for.
#[test]
fn another_film_picked_at_a_filed_job_asks_the_sheet_again_for_it() {
    let filed = |mut doc: ReviewDoc| {
        doc.held = HeldAs::Filed;
        doc
    };
    let title = title_item(KEY, 2, "feature");
    let mut doc = doc_of(vec![identity_point(), titles_point(&[&title])], vec![title]);
    doc.identity.candidates = three_listed();
    let first = with_folders(filed(doc.clone()), &[BY_HAND], false, Some(BY_HAND));
    let again = asking(filed(doc.clone()), &["Made Up Three"]);
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &first, then, "3\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    assert_eq!(requests[1]["payload"], json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 33}}));
    assert!(out.contains(&format!("\n\n{}\n{WHICH_FOLDER}{TAKES_1}", review_doc::render(&again))), "{out}");
    assert_eq!(requests[2]["payload"]["action"], "refinalise");
    assert_eq!((identity_in_action(&requests[2]), folder_in(&requests[2])), (the_film(33), using("Made Up Three")));

    // The new film has no folder in the library: Enter at the rest still files the job again.
    let then = vec![Say::Ok(value_of(&filed(doc.clone()))), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &first, then, "3\n\ny\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review", "review_action"]), "{out}");
    assert!(!out.contains(NO_CHANGE_FILED) && out.contains(FILE_AGAIN_LINE), "{out}");
    assert_eq!(identity_in_action(&requests[2]), the_film(33));

    // Its rip is gone by now: the new sheet says so and nothing is asked, as with the first sheet. It is printed also
    // where the first sheet asks no titles.
    let mut no_titles = first.clone();
    no_titles.points.retain(|point| point.kind != PointKind::Titles);
    let mut too_late = filed(doc);
    too_late.cannot_refile = Some(CANNOT_REFILE.to_string());
    for first in [first, no_titles] {
        let then = vec![Say::Ok(value_of(&too_late))];
        let (code, out, _, requests) = review(&["review", JOB], &first, then, "3\n", true);
        assert_eq!((code, kinds(&requests)), (0, vec!["review", "review"]), "{out}");
        assert!(out.ends_with(&format!("{QUESTION_4_AS_IT_IS}\n\n{}\n", review_doc::render(&too_late))), "{out}");
    }
}

/// `folder_doc`'s sheet of a filed job for a film that is not the job's own, whose look settled the folder `using`.
fn filed_as_another(using: &str, found: &[&str]) -> ReviewDoc {
    let mut doc = with_folders(identity_doc(three_listed()), found, false, Some(using));
    doc.held = HeldAs::Filed;
    doc.folder.as_mut().unwrap().another = true;
    doc
}

/// The folder that the look for the other film settled is no answer of the job's, which is not filed as that film. So
/// it is one when it is typed: listed, sent, in the line that gives the answers again, and in the one-line form.
#[test]
fn the_settled_folder_of_another_film_is_an_answer_when_it_is_typed() {
    let mut first = with_folders(identity_doc(three_listed()), &[BY_HAND], false, Some(BY_HAND));
    first.held = HeldAs::Filed;
    let again = filed_as_another("Made Up Three", &["Made Up Three", "Made-Up Three (1999)"]);
    let then = || vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &first, then(), "3\n1\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let listed = "Your answers:\n  the movie: Made Up Three, TMDb 33\n  the folder: Made Up Three\n";
    assert!(out.contains(listed), "{out}");
    let both = |request: &Value| (identity_in_action(request), folder_in(request));
    assert_eq!(both(&requests[2]), (the_film(33), using("Made Up Three")));
    let line = "--answer \"identity=movie 33\" --answer \"folder=1\" --yes";
    assert!(printed_line(&out).contains(line), "{out}");
    assert_eq!(but_for_named(&copied_line_request(&out, &first, then())), but_for_named(&requests[2]));

    // Enter names no folder: the film alone is sent, whose look gives it again.
    let (code, out, _, requests) = review(&["review", JOB], &first, then(), "3\n\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("{WHICH_FOLDER}{TAKES_IT}")) && !out.contains("  the folder: "), "{out}");
    assert_eq!(both(&requests[2]), (the_film(33), None));
}

/// Enter takes the one folder of another film's sheet, as on the job's own. The titles' lines leave out the names of
/// the files, which are the job's own film's, and the user named the film and not the folder (KP3-E1).
#[test]
fn enter_takes_the_only_folder_of_another_films_sheet() {
    let mut first = asking(two_titles_doc(), &[BY_HAND]);
    first.points.insert(0, identity_point());
    first.identity.candidates = three_listed();
    let mut again = asking(two_titles_doc(), &["Made Up Three"]);
    again.folder.as_mut().unwrap().another = true;
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &first, then, "3\n\ns\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let heads: Vec<&str> = out.lines().filter(|line| line.starts_with("Title ")).collect();
    assert_eq!(heads, ["Title t00-00801:", "Title t01-00802:", "Title t00-00801:"]);
    assert!(out.contains(&format!("{WHICH_FOLDER}{TAKES_1}")), "{out}");
    let listed = "Your answers:\n  the movie: Made Up Three, TMDb 33\n  the folder: Made Up Three\nTitle t00-00801:\n";
    assert!(out.contains(listed), "{out}");
    let answers = answers_in(&requests[2]).0;
    assert_eq!((answers.identity, answers.folder), (the_film(33), using("Made Up Three")));
    let named: Vec<String> = named_in(&requests[2]).into_iter().map(|(id, _)| id).collect();
    assert_eq!(named, ["identity", "t00-00801 sub 9"]);
}

/// A filed job whose rip is gone when the sheet is asked again: the one-line form says why in the sheet's words, sends
/// nothing, and ends with the code of a re-filing that the engine refuses.
#[test]
fn a_line_that_comes_too_late_for_another_film_says_why() {
    let mut first = with_folders(identity_doc(three_listed()), &[BY_HAND], false, Some(BY_HAND));
    first.held = HeldAs::Filed;
    let mut too_late = identity_doc(three_listed());
    (too_late.held, too_late.cannot_refile) = (HeldAs::Filed, Some(CANNOT_REFILE.to_string()));
    let shown = format!("{}\n", review_doc::render(&too_late));
    assert!(shown.trim_end().ends_with(CANNOT_REFILE), "{shown}");
    for answers in [vec!["identity=3", "folder=1"], vec!["identity=3", "folder=new"], vec!["identity=2"]] {
        let mut argv = vec!["review", JOB];
        argv.extend(answers.iter().flat_map(|answer| ["--answer", *answer]));
        for yes in [true, false] {
            argv.extend(yes.then_some("--yes"));
            let (code, out, err, requests) = review(&argv, &first, vec![Say::Ok(value_of(&too_late))], "", false);
            let refusal = format!("lazymkvctl: {CANNOT_REFILE}\n");
            let expected = if yes { (1, "", refusal.as_str()) } else { (1, shown.as_str(), "") };
            assert_eq!((code, out.as_str(), err.as_str()), expected, "{argv:?}");
            assert_eq!(kinds(&requests), ["review", "review"], "{argv:?}");
            argv.truncate(2 + 2 * answers.len());
        }
    }
}

/// A collision is at a path in the folder the sheet was made with. Once another folder is picked nothing is filed
/// there, so it is not asked, nor said to be unanswered, before or after the approval.
#[test]
fn a_collision_in_a_folder_that_is_left_is_not_said_to_be_open() {
    let settled = with_folders(collision_doc(), &["Made Up (2000)", A_YEAR_OFF], false, Some("Made Up (2000)"));
    let open = asking(collision_doc(), &[BY_HAND, A_YEAR_OFF]);
    let before = format!("Not answered: the file at {FINAL}. Filing now would hold the job again.\n");
    let after = format!("Accepted. The job will be held again until the file at {FINAL} is answered.\n");
    let accepted = format!("{ACCEPTED}\n");
    let asked = format!("{}\n", review_doc::question(&open.titles[0].items[0]));
    // While the question is open the paths are in the namer's own folder.
    let cases = [(&settled, "1", true), (&settled, "2", false), (&settled, "new", false), (&open, "1", false),
                 (&open, "2", false), (&open, "new", true)];
    for (doc, folder, said) in cases {
        let last = if said { &after } else { &accepted };
        let stdin = format!("{folder}\n{}y\n", if said { "\n" } else { "" });
        let (code, out, err, _) = review(&["review", JOB], doc, vec![Say::Ok(Value::Null)], &stdin, true);
        assert_eq!((code, err.as_str(), out.contains(&before)), (0, "", said), "{folder:?}: {out}");
        assert!(out.ends_with(last), "{folder:?}: {out}");
        assert_eq!(out.contains(&asked), said, "{folder:?}: {out}");
        let answer = format!("folder={folder}");
        let argv = ["review", JOB, "--answer", &answer, "--yes"];
        let (code, out, _, _) = review(&argv, doc, vec![Say::Ok(Value::Null)], "", false);
        let named = doc.folder.as_ref().unwrap();
        let listed = match folder.parse::<usize>() {
            Ok(number) => named.found[number - 1].name.as_str(),
            Err(_) => "a new one",
        };
        assert_eq!((code, out), (0, format!("  the folder: {listed}\n{last}")), "{folder:?}");
    }
    // The paths of a sheet for another film are the job's own film's, whichever folder is answered.
    let mut first = open.clone();
    first.points.insert(0, identity_point());
    first.identity.candidates = three_listed();
    for (folder, listed) in [("1", BY_HAND), ("new", "a new one")] {
        let then = || vec![Say::Ok(value_of(&open)), Say::Ok(Value::Null)];
        let (code, out, _, _) = review(&["review", JOB], &first, then(), &format!("3\n{folder}\ny\n"), true);
        assert_eq!((code, out.contains(&before), out.ends_with(&accepted)), (0, false, true), "{folder:?}: {out}");
        let answer = format!("folder={folder}");
        let argv = ["review", JOB, "--answer", "identity=3", "--answer", &answer, "--yes"];
        let (code, out, _, _) = review(&argv, &first, then(), "", false);
        assert_eq!((code, out), (0, format!("  the folder: {listed}\n{accepted}")), "{folder:?}");
    }
}

/// The identity a `refinalise` carries.
fn identity_in_action(request: &Value) -> Option<TmdbIdentity> {
    answers_in_action(request, "refinalise").0.identity
}

/// LF-R8 in one line: a number of a folder is one of the sheet for the film given beside it, so that sheet is asked
/// for first, and shown without `--yes`. The sheet's own film, or a film alone, asks for none.
#[test]
fn a_folder_beside_another_film_in_one_line_is_read_on_that_films_sheet() {
    let mut doc = asking(identity_doc(three_listed()), &[BY_HAND]);
    let again = asking(identity_doc(three_listed()), &["Made Up Three"]);
    for held in [HeldAs::Gate, HeldAs::Filed] {
        doc.held = held;
        let mut again = again.clone();
        again.held = held;
        let argv = ["review", JOB, "--answer", "identity=3", "--answer", "folder=1", "--yes"];
        let (code, out, err, requests) = review(&argv[..6], &doc, vec![Say::Ok(value_of(&again))], "", false);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let film = json!({"job": JOB, "all": false, "identity": {"kind": "movie", "id": 33}});
        assert_eq!((kinds(&requests), &requests[1]["payload"]), (vec!["review", "review"], &film));
        let line = format!("lazymkvctl review {JOB} --answer \"identity=movie 33\" --answer \"folder=1\" --yes");
        let listed = "  the folder: Made Up Three\n";
        let shown = format!("{}\n{listed}Nothing was sent. To send these answers, add --yes:\n{line}\n",
                            review_doc::render(&again));
        assert_eq!(out, shown);

        let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
        let (code, out, err, requests) = review(&argv, &doc, then, "", false);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert_eq!((kinds(&requests), &requests[1]["payload"]), (vec!["review", "review", "review_action"], &film));
        let (action, accepted) = if held == HeldAs::Filed { ("refinalise", REFILED) } else { ("approve", ACCEPTED) };
        assert_eq!(out, format!("{listed}{accepted}\n"));
        let answers = answers_in_action(&requests[2], action).0;
        assert_eq!((answers.identity, answers.folder), (the_film(33), using("Made Up Three")));
    }
    doc.held = HeldAs::Gate;
    // The film alone, as before; the open folder of the sheet in hand is not that film's, so nothing is said of it.
    let by_hand = format!("  the folder: {BY_HAND}\n");
    let cases = [(vec!["identity=movie 900001", "folder=1"], using(BY_HAND), by_hand.as_str()),
                 (vec!["identity=3"], None, "")];
    for (answers, folder, listed) in cases {
        let mut argv = vec!["review", JOB, "--yes"];
        argv.extend(answers.iter().flat_map(|answer| ["--answer", *answer]));
        let (code, out, _, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, out), (0, format!("{listed}{ACCEPTED}\n")), "{answers:?}");
        assert_eq!(kinds(&requests), ["review", "review_action"], "{answers:?}");
        assert_eq!(folder_in(&requests[1]), folder, "{answers:?}");
    }
}

/// A number says nothing by itself, so the one-line form names the folder answered: before the line that would send it,
/// and with `--yes` before the accepted line. Without a folder answered it says nothing new.
#[test]
fn the_folder_in_one_line_is_named() {
    let doc = folder_doc(&[BY_HAND, A_YEAR_OFF]);
    for (word, listed) in [("2", A_YEAR_OFF), ("new", "a new one")] {
        let listed = format!("  the folder: {listed}\n");
        let given = format!("folder={word}");
        let argv = ["review", JOB, "--answer", &given, "--yes"];
        let (code, out, _, requests) = review(&argv[..4], &doc, vec![], "", false);
        let line = format!("lazymkvctl review {JOB} --answer \"{given}\" --yes");
        let shown = format!("{listed}Nothing was sent. To send these answers, add --yes:\n{line}\n");
        assert_eq!((code, out, kinds(&requests)), (0, shown, vec!["review"]));
        let (code, out, _, _) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
        assert_eq!((code, out), (0, format!("{listed}{ACCEPTED}\n")));
    }
    let argv = ["review", JOB, "--answer", "sub 9=sdh"];
    let (_, out, _, _) = review(&argv, &subtitles_doc(), vec![], "", false);
    assert!(out.starts_with("Nothing was sent."), "{out}");
}

/// `folder` belongs to no title, so it is let through on a job with several, and a refusal says nothing of title keys.
#[test]
fn the_folder_in_one_line_needs_no_title_key() {
    let doc = asking(two_titles_doc(), &[BY_HAND, A_YEAR_OFF]);
    let argv = ["review", JOB, "--answer", "folder=2", "--yes"];
    let (code, out, err, requests) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str(), out), (0, "", format!("  the folder: {A_YEAR_OFF}\n{ACCEPTED}\n")));
    assert_eq!(folder_in(&requests[1]), using(A_YEAR_OFF));
    let cases = [
        (&doc, vec!["folder=3"], "there is no folder 3 on this sheet: answer with a number from 1 to 2, or new"),
        (&doc, vec!["folder=x"], "\"x\" is not an answer for folder (a number from the list, or new)"),
        (&doc, vec!["folder=1", "folder=1"], "the answers name folder twice"),
        (&two_titles_doc(), vec!["folder=1"], "no item \"folder\" on this sheet"),
    ];
    for (doc, answers, refusal) in cases {
        let mut argv = vec!["review", JOB, "--yes"];
        argv.extend(answers.iter().flat_map(|answer| ["--answer", *answer]));
        let (code, out, err, requests) = review(&argv, doc, vec![], "", false);
        assert_eq!((code, out.as_str(), requests), (2, "", vec![review_request()]), "{answers:?}");
        assert!(err.ends_with(&format!("lazymkvctl review: error: {refusal}\n")), "{answers:?}: {err}");
    }
}

/// The sheet's paths are the ones before the answer, so a title's line leaves the file's name out once another folder
/// is picked: a film's file is named after its folder (LF-R9).
#[test]
fn a_films_title_line_names_no_file_of_a_folder_it_does_not_go_in() {
    let heads = |doc: &ReviewDoc, then: Vec<Say>, stdin: &str| -> Vec<String> {
        let (code, out, err, _) = review(&["review", JOB], doc, then, stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{stdin:?}: {out}");
        out.lines().filter(|line| line.starts_with("Title ")).map(str::to_string).collect()
    };
    let named = ["Title t00-00801 (files as Made Up (2000) - 2160p.mkv):",
                 "Title t01-00802 (files as Made Up (2000) - Extra.mkv):"];
    let bare = ["Title t00-00801:", "Title t01-00802:"];
    let open = asking(two_titles_doc(), &[BY_HAND, A_YEAR_OFF]);
    let settled = with_folders(two_titles_doc(), &[BY_HAND, A_YEAR_OFF], false, Some(BY_HAND));
    // While the question is open the paths are in the namer's own folder.
    let cases = [(&open, "1", &bare), (&open, "new", &named), (&open, "", &named),
                 (&settled, "1", &named), (&settled, "2", &bare), (&settled, "new", &bare), (&settled, "", &named)];
    for (doc, folder, expected) in cases {
        assert_eq!(heads(doc, vec![], &format!("{folder}\n\n\nn\n")), *expected, "{folder:?}");
        // The answers are listed under the same lines.
        assert_eq!(heads(doc, vec![], &format!("{folder}\ns\n\nn\n"))[2], expected[0], "{folder:?}");
    }
    // The paths of a sheet for another film are the job's own film's, whichever folder is answered.
    let mut own = open.clone();
    own.points.insert(0, identity_point());
    own.identity.candidates = three_listed();
    for folder in ["1", "new"] {
        let then = vec![Say::Ok(value_of(&open))];
        assert_eq!(heads(&own, then, &format!("3\n{folder}\n\n\nn\n")), bare, "{folder:?}");
    }
}

/// A folder's name can hold characters that move the cursor or hide text: the terminal is not shown them, and the
/// answer names the folder as it is.
#[test]
fn hiding_characters_of_a_folder_are_not_printed() {
    let name = "Made-Up\u{202e} (2000)";
    let sent = |doc: &ReviewDoc, stdin: &str| {
        let (code, out, _, requests) = review(&["review", JOB], doc, vec![Say::Ok(Value::Null)], stdin, true);
        assert_eq!(code, 0);
        assert!(!out.contains('\u{202e}'), "{out:?}");
        assert!(out.contains("  the folder: Made-Up (2000)\n"), "{out}");
        assert_eq!(folder_in(&requests[1]), using(name));
        out
    };
    sent(&folder_doc(&[name]), "\ny\n");
    let out = sent(&asking(show_doc(), &[name]), "\n\n\n\n\n\ny\n");
    assert!(out.contains("S03E14 - Made Up Fourteen.mkv, in the folder Made-Up (2000)\n"), "{out}");
    // The files of a show in such a folder.
    let mut doc = settled_show(name);
    let show = doc.show.clone().unwrap();
    for title in &mut doc.titles {
        title.episode.as_mut().unwrap().file = review_tv::episode_path(&show, Some(3), &[14]);
    }
    let out = sent(&doc, "\n\n1\n\n\n\ny\n");
    assert_eq!(out.matches("Files as: M:/Shows/Made-Up (2000)/Season 3/").count(), 4, "{out}");
    // A track's row under `e`, for an item that is a file.
    let mut doc = grouped_doc();
    for title in &mut doc.titles {
        let path = format!("M:/Shows/{name}/file.mkv");
        (title.items[1].stream, title.items[1].path, title.items[1].describe) = (None, Some(path.clone()), path);
    }
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\ne\n", true);
    let shown = "M:/Shows/Made-Up (2000)/file.mkv";
    assert!(out.contains(&format!("Title t00-00801:\n{shown}  {shown}   ")), "{out}");
}

/// `show_doc` with its show settled in the folder `name`, whose season 3 is in `Season 3`.
fn settled_show(name: &str) -> ReviewDoc {
    let mut doc = with_folders(show_doc(), &[name, "Made Up"], false, Some(name));
    let show = doc.show.as_mut().unwrap();
    let naming = show.naming.as_mut().unwrap();
    naming.folder = Some(name.to_string());
    naming.season_folders.insert(3, "Season 3".to_string());
    let show = show.clone();
    doc.titles = SHOWN.iter().map(|each| show_title(&show, *each)).collect();
    // The name the plan gave this episode, which only its line's file has.
    let file = &mut doc.titles[1].episode.as_mut().unwrap().file;
    *file = file.as_ref().map(|file| file.replace("Made Up Fourteen", "Its Own Name"));
    doc
}

/// A show's folder is asked after the season and before the lines. It is listed before the last question, also when no
/// track changed, and the files are named with it: its season folder is not known here.
#[test]
fn a_shows_folder_is_asked_before_its_lines() {
    let doc = asking(show_doc(), &["Made Up (2005)"]);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&format!("Season?     [Enter = 3]\n{WHICH_FOLDER}{TAKES_1}{EACH_TITLE_LINE}\n")), "{out}");
    let before = format!(
        "Your answers:\n  the folder: Made Up (2005)\n\
         Files as: Made Up (2005) - S03E12-E13.mkv, in the folder Made Up (2005)\n\
         Files as: Made Up (2005) - S03E14 - Made Up Fourteen.mkv, in the folder Made Up (2005)\n\
         Files as: Made Up (2005) - S03E15 - Made Up Fifteen.mkv, in the folder Made Up (2005)\n{FILE_IT_NOW_LINE}\n"
    );
    assert!(out.contains(&before), "{out}");
    assert_eq!(folder_in(&requests[1]), using("Made Up (2005)"));
    assert_eq!(episodes_in(&requests[1]), (Some(SHOW), Some(3), as_suggested()));
    let start = "--answer \"identity=tv 900401\" --answer \"season=3\" --answer \"folder=1\" --answer \"t00-00801 ";
    assert!(printed_line(&out).contains(start), "{out}");
    let copied = copied_line_request(&out, &doc, vec![Say::Ok(Value::Null)]);
    assert_eq!(but_for_named(&copied), but_for_named(&requests[1]));
    // The input ends at the question.
    let (_, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n", true);
    assert_eq!(requests, vec![review_request()]);
    assert!(out.ends_with(&format!("{WHICH_FOLDER}{TAKES_1}Nothing was changed.\n")), "{out}");
}

/// A later disc's first episode (PU-15) is asked after the season, and the folder after it, on the sheet that the
/// first episode gave.
#[test]
fn a_later_discs_folder_is_asked_after_its_first_episode() {
    let doc = asking(later_disc_doc(), &["Made Up (2005)"]);
    let given = asking(given_first_doc(9), &["Made Up (2005)"]);
    let then = vec![Say::Ok(value_of(&given)), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "\n\n9\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(kinds(&requests), ["review", "review", "review_action"]);
    let sheet = review_doc::render(&given);
    let asked = format!(
        "Season?     [Enter = 1]\n{FIRST_QUESTION}\n\n{sheet}\n{WHICH_FOLDER}{TAKES_1}{EACH_TITLE_LINE}\n"
    );
    assert!(out.contains(&asked), "{out}");
    assert_eq!(folder_in(&requests[2]), using("Made Up (2005)"));
    assert_eq!(episodes_in(&requests[2]), (Some(SHOW), Some(1), from_first(9)));
    // The line it prints sends the same answers; it needs one sheet less, so the requests' IDs differ.
    let copied = copied_line_request(&out, &doc, vec![Say::Ok(Value::Null)]);
    assert_eq!(but_for_named(&copied)["payload"], but_for_named(&requests[2])["payload"]);
}

/// The folder is listed before a show's changed tracks.
#[test]
fn a_shows_folder_is_listed_with_its_tracks() {
    let doc = asking(grouped_doc(), &["Made Up (2005)"]);
    let stdin = "\n\nnew\n\n\n\ns\n\nn\n";
    let (code, out, _, _) = review(&["review", JOB], &doc, vec![], stdin, true);
    assert_eq!(code, 0);
    let listed = "Your answers:\n  the folder: a new one\nTitle t00-00801:\n  track 4: SDH\nFiles as: M:/Shows/";
    assert!(out.contains(listed), "{out}");
}

/// A show's folder left open is said before and after filing, as a film's is, in one line too.
#[test]
fn a_shows_folder_left_open_is_said_before_and_after_filing() {
    let doc = asking(show_doc(), &["Made Up", "Made Up (2005)"]);
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&format!("S03E15 - Made Up Fifteen.mkv\n{FOLDER_LEFT}{FILE_IT_NOW_LINE}\n")), "{out}");
    assert!(out.contains("Files as: M:/Shows/Made Up (2005) {tmdb-900401}/Season 03/"), "{out}");
    assert!(out.ends_with(HELD_FOR_THE_FOLDER) && !out.contains("Your answers:"), "{out}");
    assert_eq!(folder_in(&requests[1]), None);
    let line = printed_line(&out);
    let words = shell_words(&line);
    let argv: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    let (code, out, _, _) = review(&argv, &doc, vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, out.as_str()), (0, HELD_FOR_THE_FOLDER));
    // While its folder is gone the approval looks for it again.
    let mut doc = doc;
    doc.folder.as_mut().unwrap().gone = Some("Made-Up".to_string());
    let (_, out, _, _) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n\n\ny\n", true);
    assert!(out.contains(&format!("S03E15 - Made Up Fifteen.mkv\n{GONE_LEFT}{FILE_IT_NOW_LINE}\n")), "{out}");
    assert!(out.ends_with(HELD_IF_STILL_GONE), "{out}");
}

/// A show that has a folder, answered otherwise: `new` names the files in the namer's own folders, without the season
/// folder of the library and with each line's own file name; the same folder, or Enter, names them as they stand.
#[test]
fn a_shows_files_are_named_in_the_folder_that_is_answered() {
    let doc = settled_show("Made-Up");
    let files = |folder: &str| -> Vec<String> {
        // A number typed for title 1, whose file is then named here.
        let stdin = format!("\n\n{folder}\n\n\n2\nn\n");
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![], &stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let lines = out.lines().filter(|line| line.starts_with("Files as: ") && !line.ends_with(" more"));
        lines.map(str::to_string).collect()
    };
    let ends = ["S03E12-E13.mkv", "S03E14 - Its Own Name.mkv", "S03E02.mkv"];
    let names = ends.map(|end| format!("Made Up (2005) - {end}"));
    let in_folder = |folder: &str| names.clone().map(|name| format!("Files as: M:/Shows/{folder}/{name}"));
    for folder in ["", "1"] {
        assert_eq!(files(folder), in_folder("Made-Up/Season 3"), "{folder:?}");
    }
    assert_eq!(files("new"), in_folder("Made Up (2005) {tmdb-900401}/Season 03"));
    assert_eq!(files("2"), names.clone().map(|name| format!("Files as: {name}, in the folder Made Up")));
}

/// A file in the way of a show's episode is asked about while the show stays in its folder, and not once another one is
/// answered: nothing is filed at that path then.
#[test]
fn a_shows_collision_in_a_folder_that_is_left_is_not_asked() {
    let doc = settled_show("Made-Up");
    let path = doc.titles[1].episode.as_ref().unwrap().file.clone().unwrap();
    let doc = with_a_file_at(doc, 1, &path);
    let question = format!("{}\n", review_doc::question(doc.titles[1].items.last().unwrap()));
    let left = format!("Not answered: the file at {path}. Filing now would hold the job again.\n");
    for (folder, asked) in [("", true), ("1", true), ("2", false), ("new", false)] {
        let stdin = format!("\n\n{folder}\n\n\n\n{}n\n", if asked { "\n" } else { "" });
        let (code, out, err, _) = review(&["review", JOB], &doc, vec![], &stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{folder:?}: {out}");
        assert_eq!((out.contains(&question), out.contains(&left)), (asked, asked), "{folder:?}: {out}");
        assert!(out.ends_with(&format!("{FILE_IT_NOW_LINE}\nNothing was changed.\n")), "{folder:?}: {out}");
    }
}

/// A filed show is filed again in another folder although nothing else changes, and stays with Enter everywhere.
#[test]
fn a_filed_shows_folder_alone_is_a_change() {
    let mut doc = with_folders(show_doc(), &["Made Up"], false, None);
    doc.held = HeldAs::Filed;
    let (_, out, _, requests) = review(&["review", JOB], &doc, vec![], "\n\n\n\n\n\n", true);
    assert_eq!(requests, vec![review_request()]);
    assert!(out.contains(&format!("{WHICH_FOLDER}{LEAVES_IT}")), "{out}");
    assert!(out.ends_with(&format!("{NO_CHANGE_FILED}\n")), "{out}");
    let (code, out, _, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n1\n\n\n\ny\n", true);
    assert_eq!(code, 0, "{out}");
    assert_eq!(requests[1]["payload"]["action"], "refinalise");
    assert_eq!(folder_in(&requests[1]), using("Made Up"));
}

/// A filed show whose rip is gone once the sheet is asked for again for another show: nothing more is asked, not even
/// the first episode of a later disc (PU-15).
#[test]
fn another_show_picked_too_late_is_asked_nothing_more() {
    let mut doc = show_doc();
    doc.held = HeldAs::Filed;
    for mut too_late in [other_show_doc(), later_disc_doc()] {
        (too_late.held, too_late.cannot_refile) = (HeldAs::Filed, Some(CANNOT_REFILE.to_string()));
        let (code, out, _, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(value_of(&too_late))], "2\n\n", true);
        assert_eq!((code, kinds(&requests)), (0, vec!["review", "review"]), "{out}");
        assert!(out.ends_with(&format!("\n{}\n", review_doc::render(&too_late))), "{out}");
    }
}

/// A filed show is given a film: the film alone is a change, although the new sheet is built for it.
#[test]
fn a_film_picked_at_a_filed_show_files_it_again() {
    let mut doc = show_doc();
    doc.held = HeldAs::Filed;
    let mut film = identity_doc(three_listed());
    film.held = HeldAs::Filed;
    let then = vec![Say::Ok(value_of(&film)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "movie 33\ny\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review", "review_action"]), "{out}");
    assert_eq!(identity_in_action(&requests[2]), the_film(33));
}

// ---- The questions both programs share (the review page's answers, task 8) ----

/// `doc` with a file in the way of the title at `at`, whose point is the last one of the sheet.
fn with_a_file_at(mut doc: ReviewDoc, at: usize, path: &str) -> ReviewDoc {
    let title = &mut doc.titles[at];
    let mut colliding = item(ItemKind::Collision, format!("{} collision", title.key), None, "", None, &COLLISION_WORDS);
    colliding.title = title.scan_title;
    (colliding.path, colliding.describe) = (Some(path.to_string()), path.to_string());
    title.items.push(colliding.clone());
    let sentence = "Already in the library: made-up sentence.";
    let mut asks = point(PointKind::Collision, ReviewReason::PathCollision, sentence, true, &[&colliding]);
    asks.title_key = Some(title.key.clone());
    doc.points.push(asks);
    doc
}

/// `show_doc` with a file at the path of its second title, episode 14 of season 3.
fn show_with_a_file_in_the_way() -> ReviewDoc {
    let doc = show_doc();
    let path = doc.titles[1].episode.as_ref().unwrap().file.clone().unwrap();
    with_a_file_at(doc, 1, &path)
}

/// Whether the file in the way of the title `key` was asked about and said to be unanswered: both or neither.
fn asks_about_the_file(out: &str, doc: &ReviewDoc, key: &str) -> bool {
    let items = doc.titles.iter().filter(|title| title.key == key).flat_map(|title| &title.items);
    let file = items.clone().find(|item| item.kind == ItemKind::Collision).unwrap();
    let asked = out.contains(&format!("{}\n", review_doc::question(file)));
    let left = format!("Not answered: the file at {}. Filing now would hold the job", review_doc::shown_path(file));
    assert_eq!(asked, out.contains(&left), "{out}");
    asked
}

/// RF-R17: a title that gets another number is not filed at the path of the file that is there, so it is not asked
/// about, nor said to be unanswered.
#[test]
fn a_file_is_not_asked_about_once_its_episode_has_another_number() {
    let doc = show_with_a_file_in_the_way();
    // The show, the season, each line and, where it is asked, the file.
    for (typed, asked) in [("", true), ("14", true), ("16", false), ("n", false)] {
        let stdin = format!("\n\n\n{typed}\n\n{}y\n", if asked { "\n" } else { "" });
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
        assert_eq!((code, err.as_str(), kinds(&requests).len()), (0, "", 2), "{typed:?}: {out}");
        assert_eq!(asks_about_the_file(&out, &doc, SECOND), asked, "{typed:?}: {out}");
        assert_eq!(out.ends_with(&format!("\n{ACCEPTED}\n")), !asked, "{typed:?}: {out}");
    }
}

/// RF-R17 for a season: one that a title is given by itself, and one that is answered for the disc, whose sheet can
/// still hold the file at the old path.
#[test]
fn a_file_is_not_asked_about_once_its_episode_is_in_another_season() {
    let doc = show_with_a_file_in_the_way();
    let (code, out, _, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\ns2e14\n\ny\n", true);
    assert_eq!((code, kinds(&requests).len()), (0, 2), "{out}");
    assert!(!asks_about_the_file(&out, &doc, SECOND), "{out}");

    let mut again = doc.clone();
    let show = again.show.as_mut().unwrap();
    show.season = Some(2);
    for title in &mut again.titles {
        title.episode.as_mut().unwrap().season = Some(2);
    }
    let then = vec![Say::Ok(value_of(&again)), Say::Ok(Value::Null)];
    let (code, out, _, requests) = review(&["review", JOB], &doc, then, "\n2\n\n\n\ny\n", true);
    assert_eq!((code, kinds(&requests)), (0, vec!["review", "review", "review_action"]), "{out}");
    assert!(!asks_about_the_file(&out, &again, SECOND), "{out}");
    assert_eq!(episodes_in(&requests[2]).1, Some(2));
}

/// RF-R17 for a version: a title that gets a name is filed beside the file that is there.
#[test]
fn a_file_is_not_asked_about_once_its_version_has_another_name() {
    let doc = with_a_file_at(titles_doc(["feature", "not_wanted"]), 0, FINAL);
    for (typed, asked) in [("", true), ("f", true), ("c\nExtended Cut", false), ("n", false)] {
        let stdin = format!("{typed}\nf\n{}y\n", if asked { "\n" } else { "" });
        let (code, out, err, requests) =
            review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], &stdin, true);
        assert_eq!((code, err.as_str(), kinds(&requests).len()), (0, "", 2), "{typed:?}: {out}");
        assert_eq!(asks_about_the_file(&out, &doc, KEY), asked, "{typed:?}: {out}");
    }
}

/// RF-R16: at a hold after the copy the movie that Enter leaves is sent, or the job would be held for it again once its
/// titles are extracted. The user named nothing by it. In one line only what was given is sent.
#[test]
fn after_a_whole_copy_enter_at_the_movie_sends_it() {
    let mut doc = copy_hold_doc();
    doc.points.insert(0, identity_point());
    doc.identity.candidates = three_listed();
    let then = || vec![Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then(), "\nf\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let (sent, _) = answers_in(&requests[1]);
    assert_eq!((sent.identity, sent.titles.len()), (the_film(900001), 1), "{out}");
    assert_eq!(named_in(&requests[1]), [(format!("{KEY} title"), "feature".to_string())]);
    let copied = copied_line_request(&out, &doc, then());
    assert_eq!(but_for_named(&copied), but_for_named(&requests[1]));

    let one = format!("{KEY} title=feature");
    let (code, _, _, requests) = review(&["review", JOB, "--answer", &one, "--yes"], &doc, then(), "", false);
    assert_eq!((code, identity_in(&requests[1])), (0, None));
    // At the gate the job is not held again for it.
    doc.held = HeldAs::Gate;
    let (_, _, _, requests) = review(&["review", JOB], &doc, then(), "\nf\nn\ny\n", true);
    assert_eq!(identity_in(&requests[1]), None);
}

/// The engine's refusal of an answer to a sheet that is no longer the job's.
const OLD_SHEET: &str = "Made-up sentence: this job changed since its sheet was made.";
/// What is said before the new sheet.
const CHANGED_MEANWHILE: &str =
    "This job changed while you were answering, so nothing was sent. Here are its questions as they are now.";

fn stamped(mut doc: ReviewDoc, stamp: &str) -> ReviewDoc {
    doc.stamp = Some(stamp.to_string());
    doc
}

/// A job that is decided again while the user answers: nothing was sent, so its new sheet is asked from the beginning,
/// as often as it is needed. The answers to the old sheet are not carried over.
#[test]
fn a_job_that_changed_meanwhile_starts_again_with_its_new_sheet() {
    let old = || Say::Refused(RefusalCode::OutOfDate, OLD_SHEET);
    let (first, second, third) =
        (stamped(subtitles_doc(), "0a-0b"), stamped(collision_doc(), "0a-0c"), stamped(subtitles_doc(), "0a-0d"));
    let sheet = |doc: &ReviewDoc| Say::Ok(value_of(doc));
    let then = vec![old(), sheet(&second), old(), sheet(&third), Say::Ok(Value::Null)];
    let stdin = "s\n\ny\nk\ny\n\nc\ny\n";
    let (code, out, err, requests) = review(&["review", JOB, "--all"], &first, then, stdin, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let expected = ["review", "review_action", "review", "review_action", "review", "review_action"];
    assert_eq!(kinds(&requests), expected);
    for at in [2, 4] {
        assert_eq!(requests[at]["payload"], json!({"job": JOB, "all": true}));
    }
    for (at, stamp) in [(1, "0a-0b"), (3, "0a-0c"), (5, "0a-0d")] {
        assert_eq!(requests[at]["payload"]["stamp"], stamp);
    }
    assert_eq!(out.matches(CHANGED_MEANWHILE).count(), 2, "{out}");
    for doc in [&second, &third] {
        let shown = format!("\n{CHANGED_MEANWHILE}\n\n{}\n", review_doc::render(doc));
        assert!(out.contains(&shown), "{out}");
    }
    let (sent, _) = answers_in(&requests[5]);
    let commentary = SubtitleTrackOverride { title: 2, stream: 10, action: SubtitleOverride::Commentary };
    assert_eq!(sent, Overrides { subtitles: vec![commentary], ..Overrides::default() });
    assert!(out.ends_with(&format!("{ACCEPTED}\n")), "{out}");
    // The input that ends at the new sheet ends the program as at any question.
    let then = vec![old(), sheet(&second)];
    let (code, out, err, requests) = review(&["review", JOB], &first, then, "s\n\ny\n", true);
    assert_eq!((code, err.as_str(), kinds(&requests).len()), (0, "", 3), "{out}");
    assert!(out.ends_with("\nNothing was changed.\n"), "{out}");
}

/// The new sheet cannot be had: the user typed the last word, so that nothing was sent is said before the reason.
#[test]
fn a_new_sheet_that_cannot_be_had_ends_the_review_after_saying_that_nothing_was_sent() {
    let doc = stamped(subtitles_doc(), "0a-0b");
    let mut of_a_newer_engine = value_of(&doc);
    of_a_newer_engine["format"] = json!("made-up-format");
    let preview = || Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let discarded = vec!["review", "discard_preview", "discard", "review"];
    let failures = || {
        [
            (Say::Error("job made-up-1 is not held"), 1, "lazymkvctl: job made-up-1 is not held\n".to_string()),
            (Say::Hangup, 4, "lazymkvctl: the engine closed the connection before replying\n".to_string()),
            (Say::Ok(of_a_newer_engine.clone()), 4, format!("{}\n", super::UNREADABLE_DOCUMENT)),
        ]
    };
    for (stdin, before, asked) in [
        ("s\n\ny\n", vec![], vec!["review", "review_action", "review"]),
        ("s\n\nx\ndiscard\n", vec![preview], discarded),
    ] {
        for (failure, code, error) in failures() {
            let mut then: Vec<Say> = before.iter().map(|say| say()).collect();
            then.extend([Say::Refused(RefusalCode::OutOfDate, OLD_SHEET), failure]);
            let (exit, out, err, requests) = review(&["review", JOB], &doc, then, stdin, true);
            assert_eq!((exit, err, kinds(&requests)), (code, error, asked.clone()), "{out}");
            let said = "\nThis job changed while you were answering, so nothing was sent.\n";
            assert!(out.ends_with(said), "{out}");
        }
    }
}

/// A proposal that the sheet shows and the answers do not allow is refused, and the title is asked again: Enter is not
/// taken as no answer without a word.
#[test]
fn a_proposed_film_that_is_refused_is_asked_again() {
    let mut doc = proposed_doc(["feature", "feature"]);
    doc.titles[0].missing_from_copy = true;
    let question = format!("{}\n", review_doc::question(&doc.titles[0].items[0]));
    let refusal = "title 2 is not in the copy's scan, so it cannot be extracted\n";
    let (code, out, err, requests) =
        review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\nn\nf\ny\n", true);
    assert!(out.contains(&format!("{question}{refusal}{question}")), "{out}");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    use lazymkv_core::remembered::TitleRole;
    assert_eq!(roles_in(&requests[1]), vec![(2, TitleRole::Ignored), (3, TitleRole::Feature)]);
}

/// The same for a discard: the user sees the new sheet before the copy is deleted.
#[test]
fn a_discard_of_a_job_that_changed_meanwhile_starts_again_with_its_new_sheet() {
    let (mut first, second) = (stamped(rip_doc(), "0a-0b"), stamped(subtitles_doc(), "0a-0c"));
    first.not_ripped = 1;
    let preview = || Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    for typed in ["x\n", "r\ny\n"] {
        let old = Say::Refused(RefusalCode::OutOfDate, OLD_SHEET);
        let then = vec![preview(), old, Say::Ok(value_of(&second)), preview(), Say::Ok(Value::Null)];
        let stdin = format!("{typed}discard\n\n\nx\ndiscard\n");
        let (code, out, err, requests) = review(&["review", JOB], &first, then, &stdin, true);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let expected = ["review", "discard_preview", "discard", "review", "discard_preview", "discard"];
        assert_eq!(kinds(&requests), expected);
        assert!(out.contains(&format!("\n{CHANGED_MEANWHILE}\n\n{}\n", review_doc::render(&second))), "{out}");
        assert_eq!(requests[5]["payload"], json!({"job": JOB, "stamp": "0a-0c"}));
        assert!(out.ends_with(&format!("{DISCARDED_LINE}\n")), "{out}");
    }
}

/// Every other refusal ends the review with the engine's text.
#[test]
fn a_job_that_was_answered_elsewhere_ends_the_review() {
    const ANSWERED: &str = "Made-up sentence: this job was answered already.";
    let doc = stamped(subtitles_doc(), "0a-0b");
    let said = format!("lazymkvctl: {ANSWERED}\n");
    let refused = || Say::Refused(RefusalCode::AnsweredAlready, ANSWERED);
    let preview = Say::Ok(json!({"bytes": 41_300_000_000u64, "files": 3}));
    let rows = [
        ("s\n\ny\n", vec![refused()], vec!["review", "review_action"]),
        ("\n\nx\ndiscard\n", vec![preview, refused()], vec!["review", "discard_preview", "discard"]),
    ];
    for (stdin, then, asked) in rows {
        let (code, out, err, requests) = review(&["review", JOB], &doc, then, stdin, true);
        assert_eq!((code, err.as_str(), kinds(&requests)), (1, said.as_str(), asked), "{out}");
        assert!(!out.contains(CHANGED_MEANWHILE), "{out}");
    }
}

/// One command answers one sheet: it is not sent again for the new one, whose numbers may mean something else.
#[test]
fn the_one_line_form_reports_an_old_sheet() {
    let doc = stamped(subtitles_doc(), "0a-0b");
    let answer = format!("{KEY} sub 9=sdh");
    let argv = ["review", JOB, "--answer", &answer, "--yes"];
    let again = "Run the same command again to answer the sheet as it is now.\n";
    let rows = [
        (RefusalCode::OutOfDate, format!("lazymkvctl: {OLD_SHEET}\n{again}")),
        (RefusalCode::AnsweredAlready, format!("lazymkvctl: {OLD_SHEET}\n")),
    ];
    for (code, said) in rows {
        let (exit, out, err, requests) = review(&argv, &doc, vec![Say::Refused(code, OLD_SHEET)], "", false);
        assert_eq!((exit, out.as_str(), err), (1, "", said));
        assert_eq!(kinds(&requests), ["review", "review_action"]);
    }
}

/// RF-E26: two tracks that are both to play first are sent as they were given, and the engine refuses them.
#[test]
fn two_tracks_that_are_to_play_first_are_both_sent() {
    let doc = audio_doc();
    let refused = || vec![Say::Refused(RefusalCode::TwoFirst, "Made-up sentence: two default tracks.")];
    let (one, two) = (format!("{KEY} audio 1=default"), format!("{KEY} audio 8=default"));
    let argv = ["review", JOB, "--answer", &one, "--answer", &two, "--yes"];
    let rows = [(vec!["review", JOB], "p\np\ny\n", true), (argv.to_vec(), "", false)];
    for (argv, stdin, interactive) in rows {
        let (code, _, err, requests) = review(&argv, &doc, refused(), stdin, interactive);
        assert_eq!((code, err.as_str()), (1, "lazymkvctl: Made-up sentence: two default tracks.\n"));
        let first = |stream: u32, order: u32| AudioTrackOverride {
            title: 2,
            stream,
            action: AudioOverride::Keep { order: Some(order), default: true },
        };
        assert_eq!(answers_in(&requests[1]).0.audio, [first(1, 0), first(8, 1)]);
    }
}

/// After a search Enter leaves the show as it is, also where the list proposed another one before it.
#[test]
fn after_a_whole_copy_a_search_and_enter_send_the_jobs_own_show() {
    let mut doc = copied(show_doc());
    doc.identity.tmdb = Some(OTHER_SHOW);
    let then = vec![found(&[("tv", 900499, "Made Up Else", None)]), Say::Ok(Value::Null)];
    let (code, out, err, requests) = review(&["review", JOB], &doc, then, "made up\n\n\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let sent = requests.last().unwrap();
    assert_eq!(identity_in(sent), Some(OTHER_SHOW));
    assert!(!named_in(sent).iter().any(|(id, _)| id == "identity"), "{sent}");
    // So it is where the sheet does not ask which show it is, though its list starts with another one.
    doc.points.retain(|point| point.kind != PointKind::Identity);
    let first = &doc.identity.candidates[doc.identity.default.unwrap()];
    assert_ne!((first.kind, first.id), (OTHER_SHOW.kind, OTHER_SHOW.id));
    let (code, out, err, requests) = review(&["review", JOB], &doc, vec![Say::Ok(Value::Null)], "\n\n\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let sent = requests.last().unwrap();
    assert_eq!(identity_in(sent), Some(OTHER_SHOW));
    assert!(!named_in(sent).iter().any(|(id, _)| id == "identity"), "{sent}");
}

/// A track that the user names in one command is sent also where the sheet only suggests to leave its title out.
#[test]
fn a_track_of_a_title_suggested_as_not_wanted_is_sent_in_one_line() {
    let argv = ["review", JOB, "--answer", "t00-00801 sub 4=sdh", "--yes"];
    let (code, _, err, requests) = review(&argv, &left_out_doc(), vec![Say::Ok(Value::Null)], "", false);
    assert_eq!((code, err.as_str()), (0, ""));
    let sdh = |title| (title, 4, SubtitleOverride::Keep { role: SubtitleRole::Sdh });
    assert_eq!(subtitles_in(&requests[1]), [sdh(1), sdh(2), sdh(3)]);
}
