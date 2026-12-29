//! The `command` relay on a stand-in lazymkvctl (S35, S76; design parts 9.1, 9.3, 9.5; Rulings W10, W24, W25,
//! T3-22-a to T3-22-d). `Harness::new` copies `fake-tool` as `<tools>/lazymkvctl` when a scenario holds
//! `lazymkvctl.json`; the tests choose its responses with marker words the relay passes through (`--relay-...`).

mod common;

use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Client, WAIT};
use lazymkv_core::ipc::Reply;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::testsupport::Scratch;
use lazymkv_ctl::{run, Env};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_platform::Spawn;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";
/// movie-direct's disc and the stand-in lazymkvctl.
const RELAY: &[&str] = &["movie-direct", "command-relay"];
const REPLAY: [&str; 4] = ["settings.json", "tmdb-search.json", "tmdb-record.json", "remembered.json"];
// The relay's texts (Rulings W24, W25, T3-22-d), as the engine's crate-private constants hold them.
const BUSY: &str = "a command is already running; one runs at a time (design part 9.5)";
const NO_CTL: &str = "command needs lazymkvctl beside the engine, and this engine has none";
const NO_TUNING_ROOT: &str = "retune --jobs needs tuning_root in the engine's settings (design part 9.5)";
const FORMS: &str = "command needs plan --job, decide --job --title or retune --jobs (design part 9.5)";
const WRITABLE: &str =
    "lazymkvctl or its folder can be written by a non-elevated process, so the engine will not run it (design part 3.6)";
const STOPPING: &str = "the engine is stopping (design part 3.8)";

fn settings() -> Value { json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1}) }

fn stand_in(scenarios: &[&str]) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings())
}

/// A harness on RELAY whose movie-direct job is Filed and whose engine was restarted, so no step runs, with the job's
/// id (as ctl_engine.rs's `engine(true)`).
fn filed() -> (Harness, String) {
    let h = stand_in(RELAY);
    h.insert("tok0", "movie-direct");
    h.run_until("Filed");
    h.restart();
    let id = h.job_ids().pop().expect("the filed job");
    (h, id)
}

fn text(path: PathBuf) -> String { path.to_string_lossy().into_owned() }

/// Leaves exactly the replay files `given` of REPLAY in the job folder `job`; one it adds holds `{}`.
fn replay_files(job: &Path, given: &[&str]) {
    for name in REPLAY {
        let path = job.join(name);
        if !given.contains(&name) {
            let _ = fs::remove_file(&path);
        } else if !path.is_file() {
            fs::write(&path, "{}").unwrap();
        }
    }
}

/// `head`, then the flag and path of each replay file of `given`, in design part 9.5's order, then the job's state.json
/// as `--planned` (T44-R15): the jobs of this file are Filed, so their state holds a plan.
fn built(head: &[String], job: &Path, given: &[&str]) -> Vec<String> {
    let mut words = head.to_vec();
    for (flag, name) in ["--settings", "--tmdb-search", "--tmdb-record", "--remembered"].into_iter().zip(REPLAY) {
        if given.contains(&name) { words.extend([flag.to_string(), text(job.join(name))]); }
    }
    words.extend(["--planned".to_string(), text(job.join("state.json"))]);
    words
}

/// Every spawn of the stand-in lazymkvctl, in order.
fn ctl_spawns(h: &Harness) -> Vec<Spawn> {
    h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl")).collect()
}

/// The lines of `stream` among a command's outputs, in order.
fn of(outputs: &[(String, String)], stream: &str) -> Vec<String> {
    outputs.iter().filter(|(of, _)| of == stream).map(|(_, line)| line.clone()).collect()
}

fn exit(code: i32, id: u64) -> Reply { Reply::Ok { id: Some(id), result: json!({"exit_code": code}) } }

fn pair(stream: &str, line: &str) -> (String, String) { (stream.to_string(), line.to_string()) }

/// A client that has read its snapshot.
fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The stand-in lazymkvctl's path in the harness's tools folder.
fn ctl_path(h: &Harness) -> PathBuf { h.tools().join(format!("lazymkvctl{EXE_SUFFIX}")) }

fn json_of(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

/// Rewrites `<job>/<file>` with its `fetched_at` set to 2026-01-01, past the six-month limit on the harness's date
/// (2026-10-23).
fn stale(h: &Harness, id: &str, file: &str) {
    let path = h.job_dir(id).join(file);
    let mut copy = json_of(&path);
    copy["fetched_at"] = json!("2026-01-01");
    fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
}

/// Removes the harness's `tmdb_token`, so the engine has none.
fn no_token(h: &Harness) {
    h.secrets().forget("tmdb_token");
}

#[test]
fn plan_job_runs_the_child_with_the_job_folder_and_its_existing_replay_flags() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &REPLAY);
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 1));
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, built(&["plan".to_string(), text(job.clone())], &job, &REPLAY));
    assert_eq!(of(&outputs, "stdout"), ["relay plan line 1", "relay plan line 2"]);
    assert_eq!(of(&outputs, "stderr"), ["relay plan warning"]);
}

#[test]
fn decide_job_title_runs_decide_on_the_title_folder() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &REPLAY);
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["decide", "--job", &id, "--title", KEY]);
    assert_eq!(reply, exit(0, 1));
    let head = ["decide".to_string(), "--rec".to_string(), text(job.join(KEY))];
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, built(&head, &job, &REPLAY));
    assert_eq!(outputs, [pair("stdout", "relay decide line 1")]);
}

#[test]
fn a_missing_tmdb_copy_is_fetched_again_before_the_words() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &["settings.json", "tmdb-search.json"]); // tmdb-record.json deleted; its status line says 200
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
    let record_asks = |h: &Harness| h.http().requests().iter().filter(|(u, _)| *u == url).count();
    let before = record_asks(&h);
    let mut c = client(&h);
    let (_, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 1));
    assert!(job.join("tmdb-record.json").is_file(), "the record file is back");
    assert_eq!(record_asks(&h), before + 1);
    let given = ["settings.json", "tmdb-search.json", "tmdb-record.json"];
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, built(&["plan".to_string(), text(job.clone())], &job, &given));
}

#[test]
fn a_missing_replay_file_outside_the_lookups_adds_no_flag() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    let given = ["settings.json", "tmdb-search.json", "tmdb-record.json"]; // remembered.json deleted: no refetch restores it
    replay_files(&job, &given);
    let mut c = client(&h);
    let (_, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 1));
    assert!(!job.join("remembered.json").exists());
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, built(&["plan".to_string(), text(job.clone())], &job, &given));
}

/// KP3-E8: the child of a job whose settings.json is gone is given the file all the same. The real commands, run with
/// the child's words, refuse it by name, as the engine's own Decide does: `plan` exits 2, and `decide` prints its
/// document with that sentence in place of a decision. Neither follows the default settings.
#[test]
fn a_relayed_decide_without_the_jobs_settings_json_is_refused_naming_the_file() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &["tmdb-search.json", "tmdb-record.json"]);
    let mut c = client(&h);
    let mut relayed = |nth: u64, words: &[&str], head: &[String]| {
        assert_eq!(c.command(words).1, exit(0, nth));
        let args = ctl_spawns(&h).pop().unwrap().args;
        assert_eq!(args, built(head, &job, &["settings.json", "tmdb-search.json", "tmdb-record.json"]));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = lazymkv_dev::dispatch(&Ctx::for_test(&job), &args, &mut out, &mut err);
        (code, out, String::from_utf8(err).unwrap())
    };
    let (code, out, err) = relayed(1, &["plan", "--job", &id], &["plan".to_string(), text(job.clone())]);
    assert_eq!((code, out.len()), (2, 0), "{err}");
    assert!(err.contains("No such file or directory") && err.contains("settings.json"), "{err}");
    let head = ["decide".to_string(), "--rec".to_string(), text(job.join(KEY))];
    let (_, out, err) = relayed(2, &["decide", "--job", &id, "--title", KEY], &head);
    assert_eq!(err, "");
    let doc: Value = serde_json::from_slice(&out).unwrap();
    let refused = doc["decision"]["skipped"].as_str().unwrap_or_else(|| panic!("{}", doc["decision"]));
    assert!(refused.starts_with("no plan: ") && refused.contains("settings.json"), "{refused}");
}

#[test]
fn a_relayed_plan_with_a_stale_copy_it_cannot_fetch_exits_3_and_leaves_the_job_alone() {
    let (h, id) = filed();
    stale(&h, &id, "tmdb-record.json");
    no_token(&h);
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(3, 1));
    assert_eq!(outputs, [pair("stderr", "lazymkvctl: tmdb-record.json: the TMDb copy is more than six months old \
        (fetched_at 2026-01-01) and could not be fetched again: no tmdb_token is set")]);
    assert!(outputs.iter().all(|(_, line)| !line.contains("test-token")));
    assert!(ctl_spawns(&h).is_empty());
    assert_eq!(h.state_of(&id), "Filed");
}

#[test]
fn a_relayed_decide_with_a_stale_copy_it_cannot_fetch_exits_3_and_leaves_the_job_alone() {
    let (h, id) = filed();
    stale(&h, &id, "tmdb-record.json");
    no_token(&h);
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["decide", "--job", &id, "--title", KEY]);
    assert_eq!(reply, exit(3, 1));
    assert_eq!(outputs, [pair("stderr", "lazymkvctl: tmdb-record.json: the TMDb copy is more than six months old \
        (fetched_at 2026-01-01) and could not be fetched again: no tmdb_token is set")]);
    assert!(outputs.iter().all(|(_, line)| !line.contains("test-token")));
    assert!(ctl_spawns(&h).is_empty());
    assert_eq!(h.state_of(&id), "Filed");
}

/// Design part 7.5: a relayed command's refetch changes the job folder, so the recordings are refreshed after it. The
/// job ran with the setting off and has it turned on in its own settings.json, so no copy or earlier refresh exists.
#[test]
fn a_relayed_decide_refetch_is_mirrored_into_the_recordings_tree() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    let mut own = json_of(&job.join("settings.json"));
    own["keep_tuning_evidence"] = json!(true);
    fs::write(job.join("settings.json"), serde_json::to_vec_pretty(&own).unwrap()).unwrap();
    h.restart(); // the owner reads the job's own settings when it loads the job
    let mirror = h.tuning().join("recordings").join(&id);
    assert!(!mirror.exists());
    stale(&h, &id, "tmdb-record.json");
    let mut c = client(&h);
    let (_, reply) = c.command(&["decide", "--job", &id, "--title", KEY]);
    assert_eq!(reply, exit(0, 1));
    assert_ne!(json_of(&job.join("tmdb-record.json"))["fetched_at"], json!("2026-01-01"), "the refetch replaced it");
    h.wait("the refresh after the refetch", |h| h.refreshes(&id) >= 1);
    assert_eq!(fs::read(mirror.join("tmdb-record.json")).unwrap(), fs::read(job.join("tmdb-record.json")).unwrap());
    assert!(mirror.join("state.json").is_file());
}

/// PR #15 review round 1, R2 follow-up (Ruling RR1-R2a): a relayed plan of a job whose fresh TV record owes a season
/// the refetch cannot fetch exits 3 naming the season, and no child runs with the season missing.
#[test]
fn a_relayed_plan_with_an_owed_season_it_cannot_fetch_exits_3_naming_the_season() {
    let h = stand_in(&["movie-direct", "tv-direct-series", "command-relay"]);
    h.insert("tok0", "movie-direct");
    h.run_until("NeedsReview");
    let id = h.job_ids().pop().expect("the held job");
    let path = h.job_dir(&id).join("lookup-status.txt");
    let status = fs::read_to_string(&path).unwrap();
    assert!(status.contains("season-1 200\n"), "{status}");
    fs::write(&path, status.replace("season-1 200\n", "season-1 000\n")).unwrap();
    h.http().fail(&lazymkv_clients::season_url(900101, 1), lazymkv_clients::TransportError::Timeout);
    h.restart();
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(3, 1));
    assert_eq!(outputs, [pair("stderr", "lazymkvctl: tmdb-record.json: season 1 could not be fetched again: no answer within 10 s")]);
    assert!(ctl_spawns(&h).is_empty());
    assert_eq!(h.state_of(&id), "NeedsReview");
}

#[test]
fn the_relays_refetch_runs_off_the_owner_thread() {
    let (h, id) = filed();
    stale(&h, &id, "tmdb-record.json");
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
    let record_asks = |h: &Harness| h.http().requests().iter().filter(|(u, _)| *u == url).count();
    let before = record_asks(&h);
    let gate = h.http().gate(&url);
    let mut a = client(&h);
    let asked = a.send("command", json!({ "words": ["plan", "--job", &id] }));
    h.wait("the refetch's request", |h| record_asks(h) == before + 1);
    let mut b = client(&h); // its snapshot arrives while the refetch waits
    b.ok("history", json!({}));
    assert!(ctl_spawns(&h).is_empty(), "the child waits for the refetch");
    gate.open();
    assert_eq!(a.reply_to(asked).1, exit(0, asked));
    assert_eq!(json_of(&h.job_dir(&id).join("tmdb-record.json"))["fetched_at"], json!("2026-10-23"));
}

/// Review round 1 of pull request 15, R1: the relay's refetch thread is not joined at shutdown, as a lookup round is
/// not, so a stop never waits on a TMDb request that has no stop flag. The gate stays closed while the engine exits.
#[test]
fn a_shutdown_while_a_relayed_command_refetches_answers_without_waiting_for_the_refetch() {
    let (h, id) = filed();
    stale(&h, &id, "tmdb-record.json");
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
    let record_asks = |h: &Harness| h.http().requests().iter().filter(|(u, _)| *u == url).count();
    let before = record_asks(&h);
    let gate = h.http().gate(&url);
    let mut a = client(&h);
    let asked = a.send("command", json!({ "words": ["plan", "--job", &id] }));
    h.wait("the refetch's request", |h| record_asks(h) == before + 1);
    let mut b = client(&h);
    assert_eq!(b.ok("shutdown", json!({"force": false})), Value::Null);
    let exited = h.wait_for_exit(WAIT * ci_factor());
    gate.open(); // the detached refetch ends, whatever the result
    assert!(exited, "the engine's exit waited for the refetch's request");
    match a.reply_to(asked).1 {
        Reply::Error { message, .. } => assert_eq!(message, STOPPING),
        other => panic!("the command was answered {other:?}"),
    }
}

#[test]
fn the_clients_own_words_come_after_the_built_ones() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &REPLAY);
    let mut c = client(&h);
    let (_, reply) = c.command(&["plan", "--job", &id, "--settings", "mine.json", "--evidence", "e"]);
    assert_eq!(reply, exit(0, 1));
    let mut expected = built(&["plan".to_string(), text(job.clone())], &job, &REPLAY);
    expected.extend(["--settings", "mine.json", "--evidence", "e"].map(str::to_string));
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, expected);
}

/// Ruling W10: `command_output` goes only to the client that asked, with its command's id. B's queue is in order, so
/// a line sent to B would come before the reply to B's later `history`, whose read fails on a `command_output` of
/// another id.
#[test]
fn each_child_line_is_a_command_output_with_the_commands_id_to_that_client_only() {
    let (h, id) = filed();
    let (mut a, mut b) = (client(&h), client(&h));
    a.next = 7;
    let (outputs, reply) = a.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 7));
    assert_eq!(outputs.len(), 3, "{outputs:?}");
    b.ok("history", json!({}));
    assert!(b.pushes.iter().all(|envelope| envelope.kind != "command_output"), "{:?}", b.pushes);
}

#[test]
fn a_watch_client_sees_no_command_output() {
    let (h, id) = filed();
    let mut watcher = client(&h);
    let mut a = client(&h);
    let (_, reply) = a.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 1));
    a.ok("run_selftest", Value::Null);
    loop {
        let envelope = watcher.push();
        assert_ne!(envelope.kind, "command_output", "{envelope:?}");
        if envelope.kind == "selftest_result" {
            break;
        }
    }
}

/// Ruling T3-22-a: a burst of 1000 lines, four times `CLIENT_QUEUE`, crosses the whole stack (stand-in, relay, owner,
/// memory pipe) in order, with the exit code. The memory pipe's writer never blocks, so the relay's waiting for room
/// in the client's queue is pinned by relay.rs's `forward_waits_for_room_in_a_held_clients_queue_and_keeps_every_line`
/// (PR #14 review round 1, R19).
#[test]
fn a_burst_of_child_lines_larger_than_the_client_queue_all_reach_the_client() {
    let (h, id) = filed();
    let mut c = client(&h);
    let (outputs, reply) = c.command(&["plan", "--job", &id, "--relay-burst"]);
    assert_eq!(reply, exit(0, 1));
    let expected: Vec<String> = (1..=1000).map(|n| format!("relay burst line {n:04}")).collect();
    assert_eq!(of(&outputs, "stdout"), expected);
}

#[test]
fn the_reply_carries_the_childs_exit_code() {
    let (h, id) = filed();
    let mut c = client(&h);
    let (_, reply) = c.command(&["plan", "--job", &id, "--relay-exit-3"]);
    assert_eq!(reply, exit(3, 1));
}

#[test]
fn a_second_command_while_one_runs_is_refused() {
    let (h, id) = filed();
    let mut a = client(&h);
    a.send("command", json!({"words": ["plan", "--job", id, "--relay-hang"]}));
    assert_eq!(a.output(), pair("stdout", "relay hang line"));
    let mut b = client(&h);
    assert_eq!(b.err("command", json!({"words": ["plan", "--job", id]})), BUSY);
    assert_eq!(ctl_spawns(&h).len(), 1);
}

#[test]
fn an_unknown_job_is_refused_with_no_job() {
    let h = stand_in(RELAY);
    let mut c = client(&h);
    assert_eq!(c.err("command", json!({"words": ["plan", "--job", "nosuch-1"]})), "no job nosuch-1");
    assert_eq!(c.err("command", json!({"words": ["decide", "--job", "nosuch-1", "--title", KEY]})), "no job nosuch-1");
    assert!(ctl_spawns(&h).is_empty());
}

#[test]
fn an_unknown_title_is_refused() {
    let (h, id) = filed();
    let mut c = client(&h);
    for key in ["t99-00000", ".."] {
        assert_eq!(c.err("command", json!({"words": ["decide", "--job", id, "--title", key]})),
                   format!("job {id} has no title {key}"));
    }
    assert!(ctl_spawns(&h).is_empty());
}

#[test]
fn words_without_job_or_jobs_are_refused() {
    let h = stand_in(RELAY);
    let mut c = client(&h);
    let forms: [&[&str]; 4] = [&[], &["plan", "some-slug"], &["status"], &["retune", "--set", "x=1"]];
    for words in forms {
        assert_eq!(c.err("command", json!({ "words": words })), FORMS, "{words:?}");
    }
    assert_eq!(c.err("command", json!({"words": ["plan", "--jobs"]})), "argument --jobs: only with retune");
    assert!(ctl_spawns(&h).is_empty());
}

/// `retune --jobs` through the relay (design part 9.5; G2, G3; calls 13, 25; T5-R32, T5-R53, T5-R60).
mod retune_jobs {
    use super::*;

    /// The spec retune reads, an absolute path, so lazymkvctl sends it again unchanged.
    const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/superpowers/specs/2026-10-04-lazymkv-design.md");
    /// A refresh manifest of made-up bytes, which only the refresh of a held job writes (T5-R16).
    const MANIFEST: &[u8] = b"made-up manifest bytes the relay never rewrites\n";

    fn recordings(h: &Harness) -> PathBuf { h.tuning().join("recordings") }

    /// The engine's `--evidence` value, `<tuning>/recordings=<tuning>/dataset`.
    fn trees(h: &Harness) -> String {
        format!("{}={}", text(recordings(h)), text(h.tuning().join("dataset")))
    }

    /// `<tuning>/recordings/<id>/` as the refresh leaves it: the job folder's `state.json` and each of `files`.
    fn mirror(h: &Harness, id: &str, files: &[&str]) -> PathBuf {
        let folder = recordings(h).join(id);
        fs::create_dir_all(&folder).unwrap();
        for file in ["state.json"].iter().chain(files) {
            fs::copy(h.job_dir(id).join(file), folder.join(file)).unwrap();
        }
        folder
    }

    /// An orphan `<tuning>/recordings/gone-1/`, no job of the engine's: the filed job's `state.json`,
    /// `lookup-status.txt` and three TMDb copies, its `tmdb.json` made stale, and `MANIFEST`.
    fn orphan(h: &Harness, id: &str) -> PathBuf {
        let folder = recordings(h).join("gone-1");
        fs::create_dir_all(&folder).unwrap();
        for file in ["state.json", "lookup-status.txt", "tmdb.json", "tmdb-record.json", "tmdb-search.json"] {
            fs::copy(h.job_dir(id).join(file), folder.join(file)).unwrap();
        }
        let mut copy = json_of(&folder.join("tmdb.json"));
        copy["fetched_at"] = json!("2026-01-01");
        fs::write(folder.join("tmdb.json"), serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
        fs::write(folder.join(".lazymkv-refresh.json"), MANIFEST).unwrap();
        folder
    }

    fn record_asks(h: &Harness) -> usize {
        let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
        h.http().requests().iter().filter(|(u, _)| *u == url).count()
    }

    /// G2 end to end: lazymkvctl sends the clone made absolute, the engine puts its trees first, and one child
    /// carries both folders, with and without `--subtitles` (retune ignores the TEXTDIR half without it, T5-R53).
    #[test]
    fn retune_jobs_reads_the_engines_recordings_and_a_client_evidence_folder_in_one_run() {
        let (h, _) = filed();
        let scratch = Scratch::new("relay-retune-clone");
        let ctx = Ctx::for_test(&scratch.0);
        for extra in [&[][..], &["--subtitles"][..]] {
            let connector = h.client();
            let mut argv: Vec<String> = ["retune", "--jobs", "--evidence", "clone"].map(str::to_string).into();
            argv.extend(extra.iter().map(|word| word.to_string()));
            argv.extend(["--spec".to_string(), SPEC.to_string()]);
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = run(&argv, Env { ctx: &ctx, connector: Some(&connector), stdin: &mut &b""[..], out: &mut out,
                                        err: &mut err, interactive: false });
            let printed = (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
            assert_eq!(printed, (0, "relay retune line 1\n".to_string(), String::new()), "{extra:?}");
            let mut expected =
                vec!["retune".to_string(), "--evidence".to_string(), trees(&h), "--evidence".to_string(),
                     text(scratch.0.join("clone"))];
            expected.extend(extra.iter().map(|word| word.to_string()));
            expected.extend(["--spec", SPEC, "--spec", SPEC].map(str::to_string));
            assert_eq!(ctl_spawns(&h).pop().unwrap().args, expected, "{extra:?}");
        }
    }

    /// T5-R53: the engine's `--evidence DIR=TEXTDIR` names the text, so retune refuses a relayed `--text` with exit 2.
    #[test]
    fn retune_jobs_with_text_exits_2_naming_evidence_dir_equals_textdir() {
        let (h, _) = filed();
        let mut c = client(&h);
        let (_, reply) = c.command(&["retune", "--jobs", "--subtitles", "--text", "ocr", "--spec", SPEC]);
        assert_eq!(reply, exit(0, 1));
        let args = ctl_spawns(&h).pop().unwrap().args;
        let scratch = Scratch::new("relay-retune-text");
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = lazymkv_dev::dispatch(&Ctx::for_test(&scratch.0), &args, &mut out, &mut err);
        let err = String::from_utf8(err).unwrap();
        assert_eq!((code, out.is_empty()), (2, true), "{err}");
        assert!(err.ends_with("lazymkv-dev retune: error: argument --text: not with --evidence DIR=TEXTDIR, which \
                               names the text already\n"), "{err}");
    }

    /// G3: a held job's stale copy is fetched into its job folder and refreshed into the recordings tree before the
    /// child starts (the spawn's action reads the tree's copy at the spawn).
    #[test]
    fn a_stale_copy_of_an_engine_job_is_fetched_into_its_job_folder_and_copied_across_before_the_child() {
        let (h, id) = filed();
        stale(&h, &id, "tmdb-record.json");
        let folder = mirror(&h, &id, &["tmdb-record.json"]);
        let seen = Arc::new(Mutex::new(None));
        {
            let (seen, copy) = (Arc::clone(&seen), folder.join("tmdb-record.json"));
            h.on_spawn(&["retune"], move || *seen.lock().unwrap() = Some(fs::read(&copy).unwrap()));
        }
        let mut c = client(&h);
        let (outputs, reply) = c.command(&["retune", "--jobs", "--spec", SPEC]);
        assert_eq!(reply, exit(0, 1));
        assert_eq!(outputs, [pair("stdout", "relay retune line 1")]);
        let job_copy = h.job_dir(&id).join("tmdb-record.json");
        assert_eq!(json_of(&job_copy)["fetched_at"], json!("2026-10-23"));
        assert_eq!(seen.lock().unwrap().take(), Some(fs::read(&job_copy).unwrap()),
                   "the recordings copy was refreshed before the child started");
        let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
        assert!(log.contains("the TMDb copy tmdb-record.json was fetched again"), "{log}");
    }

    /// G3 and R4-commands-44: without a token a held job's stale copy refuses the run with exit 3 naming the job and
    /// the copy; no child runs and the job stays Filed.
    #[test]
    fn without_a_token_a_stale_engine_copy_exits_3_naming_it() {
        let (h, id) = filed();
        stale(&h, &id, "tmdb-record.json");
        mirror(&h, &id, &["tmdb-record.json"]);
        no_token(&h);
        let mut c = client(&h);
        let (outputs, reply) = c.command(&["retune", "--jobs", "--spec", SPEC]);
        assert_eq!(reply, exit(3, 1));
        let line = format!("lazymkvctl: job {id}: tmdb-record.json: the TMDb copy is more than six months old \
                            (fetched_at 2026-01-01) and could not be fetched again: no tmdb_token is set");
        assert_eq!(outputs, [pair("stderr", &line)]);
        assert!(ctl_spawns(&h).is_empty());
        assert_eq!(h.state_of(&id), "Filed");
    }

    /// Call 25 and T5-R60: an orphan's stale copy is fetched into the recordings folder itself as the answer's pretty
    /// JSON and a final newline, through `<name>.partial`, and the refresh manifest is left as it was.
    #[test]
    fn an_orphans_stale_copy_is_fetched_into_its_recordings_folder() {
        let (h, id) = filed();
        let folder = orphan(&h, &id);
        let before = record_asks(&h);
        let mut c = client(&h);
        let (outputs, reply) = c.command(&["retune", "--jobs", "--spec", SPEC]);
        assert_eq!(reply, exit(0, 1));
        let fetched = format!("lazymkvctl: {}: the TMDb copy tmdb.json was fetched again", folder.display());
        assert_eq!(outputs, [pair("stderr", &fetched), pair("stdout", "relay retune line 1")]);
        let bytes = fs::read(folder.join("tmdb.json")).unwrap();
        let mut pretty = serde_json::to_vec_pretty(&json_of(&folder.join("tmdb.json"))).unwrap();
        pretty.push(b'\n');
        assert_eq!(bytes, pretty);
        assert_eq!(json_of(&folder.join("tmdb.json"))["fetched_at"], json!("2026-10-23"));
        assert_eq!(bytes, fs::read(h.job_dir(&id).join("tmdb.json")).unwrap(), "the answer the job folder holds");
        assert_eq!(record_asks(&h), before + 1);
        for entry in fs::read_dir(&folder).unwrap() {
            let name = entry.unwrap().file_name();
            assert!(!name.to_string_lossy().ends_with(".partial"), "{name:?}");
        }
        assert_eq!(fs::read(folder.join(".lazymkv-refresh.json")).unwrap(), MANIFEST);
        assert!(!h.job_dir("gone-1").exists());
    }

    /// Call 25: an orphan whose fetch fails is a standard-error line and the child still runs; the run is not exit 3.
    #[test]
    fn an_orphan_whose_fetch_fails_is_unmeasured_and_the_run_does_not_exit_3() {
        let (h, id) = filed();
        let folder = orphan(&h, &id);
        let stale_bytes = fs::read(folder.join("tmdb.json")).unwrap();
        no_token(&h);
        let mut c = client(&h);
        let (outputs, reply) = c.command(&["retune", "--jobs", "--spec", SPEC]);
        assert_eq!(reply, exit(0, 1));
        let line = format!("lazymkvctl: {}: tmdb.json: the TMDb copy is more than six months old (fetched_at \
                            2026-01-01) and could not be fetched again: no tmdb_token is set; retune reports the \
                            folder as unmeasured", folder.display());
        assert_eq!(outputs, [pair("stderr", &line), pair("stdout", "relay retune line 1")]);
        assert_eq!(ctl_spawns(&h).len(), 1);
        assert_eq!(fs::read(folder.join("tmdb.json")).unwrap(), stale_bytes);
    }
}

/// T5-R32 through the engine: the harness's settings with `tuning_root` null refuse `retune --jobs`.
#[test]
fn retune_jobs_without_tuning_root_is_refused_naming_it() {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), RELAY,
                         json!({"keep_tuning_evidence": false, "tuning_root": null, "drive_settle_s": 0,
                                "drive_ready_timeout_s": 1}));
    let mut c = client(&h);
    assert_eq!(c.err("command", json!({"words": ["retune", "--jobs", "--spec", "spec.md"]})), NO_TUNING_ROOT);
    assert!(ctl_spawns(&h).is_empty());
}

#[test]
fn an_engine_without_ctl_refuses_command() {
    let h = stand_in(&["movie-direct"]);
    assert!(!ctl_path(&h).exists(), "movie-direct holds no lazymkvctl.json, so no lazymkvctl is copied");
    let mut c = client(&h);
    assert_eq!(c.err("command", json!({"words": ["plan", "--job", "abc-1"]})), NO_CTL);
}

#[test]
fn a_ctl_in_a_writable_folder_is_refused() {
    let h = stand_in(RELAY);
    h.host().set_writable(h.tools());
    let mut c = client(&h);
    assert_eq!(c.err("command", json!({"words": ["plan", "--job", "abc-1"]})), WRITABLE);
    assert!(ctl_spawns(&h).is_empty());
}

/// lazymkvctl itself is judged as find_tool judges a program file (review round 1 of pull request 3, R15).
#[test]
fn a_writable_lazymkvctl_in_a_protected_folder_is_refused() {
    let h = stand_in(RELAY);
    h.host().set_writable(&ctl_path(&h));
    let mut c = client(&h);
    assert_eq!(c.err("command", json!({"words": ["plan", "--job", "abc-1"]})), WRITABLE);
    assert!(ctl_spawns(&h).is_empty());
}

/// Ruling T3-22-b's last refusal: the spawn's error. lazymkvctl is judged only when it is a file, so a missing one
/// stays the spawn's refusal even when the host calls its path writable (review round 1 of pull request 3, R15).
#[test]
fn a_missing_lazymkvctl_is_refused_as_not_started() {
    let (h, id) = filed();
    // Stands in for WinHost's answer on a path it cannot read: writable (W17).
    h.host().set_writable(&ctl_path(&h));
    fs::remove_file(ctl_path(&h)).unwrap();
    let mut c = client(&h);
    let refusal = c.err("command", json!({"words": ["plan", "--job", id]}));
    assert!(refusal.starts_with("lazymkvctl could not be started: "), "{refusal}");
}

/// S43: the engine adds no environment variable to a child.
#[test]
fn the_child_runs_below_normal() {
    let (h, id) = filed();
    let mut c = client(&h);
    let (_, reply) = c.command(&["plan", "--job", &id]);
    assert_eq!(reply, exit(0, 1));
    let spawns = ctl_spawns(&h);
    assert_eq!(spawns.len(), 1);
    assert_eq!(spawns[0].program, ctl_path(&h));
    assert!(spawns[0].below_normal);
    assert!(spawns[0].env.is_empty(), "{:?}", spawns[0].env);
}

/// Ruling T3-22-c: the stand-in sleeps until killed after its line, so the relay ends, and B's command runs, only once
/// A's leaving killed it.
#[test]
fn a_client_that_disconnects_kills_its_child() {
    let (h, id) = filed();
    let mut a = client(&h);
    a.send("command", json!({"words": ["plan", "--job", id, "--relay-hang"]}));
    assert_eq!(a.output(), pair("stdout", "relay hang line"));
    drop(a);
    let mut b = client(&h);
    let wait = WAIT * ci_factor();
    let deadline = Instant::now() + wait;
    loop {
        match b.command(&["plan", "--job", &id]).1 {
            Reply::Error { message, .. } if message == BUSY => {
                assert!(Instant::now() < deadline, "the command of the client that left still ran after {wait:?}");
                std::thread::sleep(Duration::from_millis(50));
            }
            Reply::Ok { result, .. } => {
                assert_eq!(result, json!({"exit_code": 0}));
                break;
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// Ruling T3-22-d: a `shutdown` that is not refused kills the running command and answers it `STOPPING`, after the
/// `shutdown`'s own `ok` (Ruling PF3-S21-22-4).
#[test]
fn a_shutdown_kills_the_running_command_and_answers_it_stopping() {
    let (h, id) = filed();
    let mut a = client(&h);
    let command = a.send("command", json!({"words": ["plan", "--job", id, "--relay-hang"]}));
    assert_eq!(a.output(), pair("stdout", "relay hang line"));
    let mut b = client(&h);
    assert_eq!(b.ok("shutdown", json!({"force": false})), Value::Null);
    match a.reply_to(command).1 {
        Reply::Error { message, .. } => assert_eq!(message, STOPPING),
        other => panic!("the command was answered {other:?}"),
    }
    assert_eq!(a.next_stopping(), json!({"reason": "stop"}), "a client closed before the others hears it too");
    let (last, news) = a.to_the_end();
    assert!(last.is_none() && news.iter().all(|envelope| envelope.kind != "stopping"), "once: {news:?}");
}

/// The second change is still due when the engine stops, and the command's client is closed before the others: it gets
/// the last state first all the same, then `stopping`.
#[test]
fn a_running_commands_client_gets_the_last_state_before_the_last_word() {
    let (h, id) = filed();
    let mut a = client(&h);
    let command = a.send("command", json!({"words": ["plan", "--job", id, "--relay-hang"]}));
    assert_eq!(a.output(), pair("stdout", "relay hang line"));
    let mut b = client(&h);
    b.ok("settings_set", json!({"minlength_s": 200}));
    b.ok("settings_set", json!({"minlength_s": 201}));
    assert_eq!(b.ok("shutdown", json!({"force": false})), Value::Null);
    a.reply_to(command);
    let (last, news) = a.to_the_end();
    assert_eq!(last.map(|envelope| envelope.kind).as_deref(), Some("stopping"), "{news:?}");
    let before = &news[news.len() - 2];
    let seen = (before.kind.as_str(), &before.payload["settings"]["minlength_s"]);
    assert_eq!(seen, ("overview", &json!(201)), "{news:?}");
}

/// The same for a forced shutdown, which waits for the rip it cancels: the command's client is closed at once, and
/// gets the last state first.
#[test]
fn a_running_commands_client_gets_the_last_state_before_a_forced_shutdowns_last_word() {
    let h = stand_in(&["movie-direct", "command-relay", "movie-direct-hang"]);
    h.insert("tok0", "movie-direct");
    h.wait("the rip to start", |h| {
        h.job_ids().first().is_some_and(|id| h.job_dir(id).join("t00-00800").join("rip.txt").is_file())
    });
    let id = h.job_ids().pop().expect("the ripping job");
    let mut a = client(&h);
    let command = a.send("command", json!({"words": ["plan", "--job", id, "--relay-hang"]}));
    assert_eq!(a.output(), pair("stdout", "relay hang line"));
    let mut b = client(&h);
    b.ok("settings_set", json!({"minlength_s": 200}));
    b.ok("settings_set", json!({"minlength_s": 201}));
    assert_eq!(b.ok("shutdown", json!({"force": true})), Value::Null);
    a.reply_to(command);
    let (last, news) = a.to_the_end();
    assert_eq!(last.map(|envelope| envelope.kind).as_deref(), Some("stopping"), "{news:?}");
    let before = &news[news.len() - 2];
    let seen = (before.kind.as_str(), &before.payload["settings"]["minlength_s"]);
    assert_eq!(seen, ("overview", &json!(201)), "{news:?}");
}

#[test]
fn ctl_plan_job_prints_the_childs_lines_and_exits_with_its_code() {
    let (h, id) = filed();
    let scratch = Scratch::new("ctl-relay");
    let ctx = Ctx::for_test(&scratch.0);
    let connector = h.client();
    let argv: Vec<String> = ["plan", "--job", id.as_str(), "--relay-exit-3"].map(str::to_string).into();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code =
        run(&argv, Env { ctx: &ctx, connector: Some(&connector), stdin: &mut &b""[..], out: &mut out, err: &mut err, interactive: false });
    let printed = (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    assert_eq!(printed, (3, "relay plan line 1\nrelay plan line 2\n".to_string(), "relay plan warning\n".to_string()));
}

/// V10's ruling, end to end: lazymkvctl sends a relative `--settings` again, made absolute against its own working
/// folder, and the engine passes both words through unchanged and in order, so the child's last-wins reads the
/// absolute path (PR #14 review round 1, V10).
#[test]
fn ctl_plan_job_sends_a_relative_settings_path_made_absolute_against_its_own_folder() {
    let (h, id) = filed();
    let job = h.job_dir(&id);
    replay_files(&job, &REPLAY);
    let scratch = Scratch::new("ctl-relay-relative");
    let ctx = Ctx::for_test(&scratch.0);
    let connector = h.client();
    let argv: Vec<String> = ["plan", "--job", id.as_str(), "--settings", "alt.json"].map(str::to_string).into();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code =
        run(&argv, Env { ctx: &ctx, connector: Some(&connector), stdin: &mut &b""[..], out: &mut out, err: &mut err, interactive: false });
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    let mut expected = built(&["plan".to_string(), text(job.clone())], &job, &REPLAY);
    expected.extend(["--settings", "alt.json", "--settings"].map(str::to_string));
    expected.push(text(scratch.0.join("alt.json")));
    assert_eq!(ctl_spawns(&h).pop().unwrap().args, expected);
}
