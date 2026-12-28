//! The replayer (agent mode step 4, pull request 2, Task 6): `replay_map` plays every scripted entry of a made-up map
//! on the stand-in launcher, `verdict` and `replay_runs` read the runs, and `lazymkv-dev menu replay` prints and
//! applies them. The map is made up here at level `checked`, and its scripts and effects fit the stand-in's menu.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::menu::{runtime, runtime_v2, runtime_with, MenuRoot, DRIVER_NAME};
use lazymkv_core::menu::write::to_text;
use lazymkv_core::menu::{validate, FILE_NAME};
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::native_guard;
use lazymkv_tools::menu_build::{apply_replays, create_map, load_map};
use lazymkv_tools::menu_run::replay::{replay_map, replay_runs, verdict, EntryRuns, ReplayPlan, Verdict};
use serde_json::{json, Value};

/// The scripts of the made-up map: Play enters, a choice goes down first.
const PLAY_SCRIPT: &[u8] = b"key ENTER\nuntil PLAYLIST 800 30000\nshot a1\nstate\n";
const C001_SCRIPT: &[u8] = b"key DOWN\nkey ENTER\nuntil PLAYLIST 800 30000\nstate\n";

fn check() -> Value {
    json!({"label_reread": "same", "level": "checked", "replays": 0, "replays_equal": null, "player": false,
           "note": ""})
}

/// A made-up map `map` below the runtime's scratch folder: Play (audio 1, no subtitle) and the choice `c001` (audio
/// 2, subtitle 3 shown), both at level `checked`, with the player profile when `profile` is true.
fn made_map(m: &MenuRoot, profile: bool) -> PathBuf {
    let map_dir = m.scratch.0.join("map");
    let mut made = json!({"by": "agent-explorer", "date": "2026-12-10"});
    if profile {
        made["profile"] =
            json!({"region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "fra", "pg_lang": "deu"});
    }
    create_map(&map_dir, "made-up-1", None, None, made).unwrap();
    fs::create_dir_all(map_dir.join("scripts")).unwrap();
    let mut map = load_map(&map_dir).unwrap();
    map["play"] = json!({"label": "PLAY", "script": "scripts/play.txt", "check": check(),
        "effect": {"playlist": "00800", "audio": 1, "subtitle": null, "subtitle_shown": false}});
    map["choices"].as_array_mut().unwrap().push(json!({
        "id": "c001", "section": "Audio", "label": "Made-up c001", "label_image": "img/c001.png", "kind": "audio",
        "surface": "main", "script": "scripts/c001.txt", "applies": "at-play", "differs_from_play": true,
        "effect": {"playlist": "00800", "audio": 2, "subtitle": 3, "subtitle_shown": true}, "check": check(),
    }));
    fs::write(map_dir.join("scripts/play.txt"), PLAY_SCRIPT).unwrap();
    fs::write(map_dir.join("scripts/c001.txt"), C001_SCRIPT).unwrap();
    assert_eq!(validate(&map), Vec::<String>::new());
    fs::write(map_dir.join(FILE_NAME), to_text(&map)).unwrap();
    map_dir
}

fn plan<'a>(map_dir: &'a Path, runs: u32) -> ReplayPlan<'a> {
    ReplayPlan { map_dir, disc: "d01", job: "job", folder: "replay-1", only: None, runs, maxsec: 60 }
}

fn replay(m: &MenuRoot, map_dir: &Path, runs: u32) -> Result<Vec<EntryRuns>, String> {
    replay_map(&m.rt, &*native_guard(), &|| false, &plan(map_dir, runs))
}

fn names(entries: &[EntryRuns]) -> Vec<&str> {
    entries.iter().map(|entry| entry.id.as_str()).collect()
}

/// Runs the developer command `lazymkv-dev menu replay MAP --runtime FILE --disc d01 --job job` with `more`.
fn verb(m: &MenuRoot, map_dir: &Path, more: &[&str]) -> (i32, String, String) {
    let mut argv: Vec<String> = ["menu", "replay"].map(String::from).to_vec();
    argv.push(map_dir.to_str().unwrap().to_string());
    argv.extend(["--runtime", m.runtime_file.to_str().unwrap(), "--disc", "d01", "--job", "job"].map(String::from));
    argv.extend(more.iter().map(|word| word.to_string()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&Ctx::for_test(&m.scratch.0), &argv, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

#[test]
fn three_equal_runs_make_a_checked_entry_replayed() {
    let m = runtime("replay-equal", "last-line");
    let map_dir = made_map(&m, true);
    let map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 3).unwrap();
    assert_eq!(names(&entries), ["play", "c001"]);
    assert!(entries.iter().all(|e| verdict(&map, e) == Verdict::Equal && e.runs.len() == 3));
    assert_eq!(entries[1].runs[2].session, "replay-1/c001-3");
    assert!(entries.iter().flat_map(|e| &e.runs).all(|run| run.ran && run.left == 0 && run.exit == 0));
    let mut replayed = apply_replays(&map_dir, &m.root().join("run/job"), &replay_runs(&entries)).unwrap().replayed;
    replayed.sort();
    assert_eq!(replayed, ["c001", "play"]);
    let map = load_map(&map_dir).unwrap();
    assert_eq!(map["choices"][0]["check"]["level"], "replayed");
    assert_eq!(map["play"]["check"]["replays"], 3);
}

#[test]
fn every_replay_session_holds_the_maps_script_and_no_picture() {
    for form in ["last-line", "exit-code"] {
        let m = runtime("replay-script", form);
        let map_dir = made_map(&m, true);
        let entries = replay(&m, &map_dir, 2).unwrap();
        for (entry, script) in entries.iter().zip([PLAY_SCRIPT, C001_SCRIPT]) {
            for run in &entry.runs {
                let folder = m.session_dir(&format!("job/{}", run.session));
                assert_eq!(fs::read(folder.join("script.txt")).unwrap(), script, "{form} {}", run.session);
                let pictures: Vec<String> = fs::read_dir(&folder)
                    .unwrap()
                    .map(|file| file.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|name| name.ends_with(".ppm") || name.ends_with(".png"))
                    .collect();
                assert!(pictures.is_empty(), "{form}: {pictures:?}");
            }
        }
        assert_eq!(fs::read(map_dir.join("scripts/c001.txt")).unwrap(), C001_SCRIPT);
        // Play's script takes a picture; a replay keeps none (ST-11), neither as a .ppm nor as a .png.
        let folder = m.session_dir("job/replay-1/play-1");
        let left: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|file| file.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains("a1"))
            .collect();
        assert!(left.is_empty(), "{form}: {left:?}");
    }
}

#[test]
fn a_run_that_gives_another_effect_differs() {
    let m = runtime("replay-differs", "last-line");
    let map_dir = made_map(&m, true);
    // The disc's menu changed since the map was made: the choice's keys now give audio 3.
    let menu = fs::read_to_string(m.root().join("disc/d01/fake-menu.json")).unwrap();
    let changed = menu.replace("\"audio\":2", "\"audio\":3");
    assert_ne!(menu, changed);
    fs::write(m.root().join("disc/d01/fake-menu.json"), changed).unwrap();
    let map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 3).unwrap();
    assert_eq!(verdict(&map, &entries[0]), Verdict::Equal);
    assert_eq!(verdict(&map, &entries[1]), Verdict::Differs);
    let report = apply_replays(&map_dir, &m.root().join("run/job"), &replay_runs(&entries)).unwrap();
    assert_eq!((report.replayed, report.failed), (vec!["play".to_string()], vec!["c001".to_string()]));
}

#[test]
fn a_run_that_did_not_run_is_not_run_and_keeps_its_exit() {
    let m = runtime_with("replay-busy", "last-line", Some("busy"));
    let map_dir = made_map(&m, true);
    let map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 2).unwrap();
    for entry in &entries {
        assert_eq!(verdict(&map, entry), Verdict::NotRun);
        assert!(entry.runs.iter().all(|run| !run.ran && run.exit == 70 && run.effect.is_err()));
    }
}

#[test]
fn a_run_without_an_effect_is_no_effect() {
    let m = runtime("replay-clock", "last-line");
    let map_dir = made_map(&m, true);
    let menu = fs::read_to_string(m.root().join("disc/d01/fake-menu.json")).unwrap();
    fs::write(m.root().join("disc/d01/fake-menu.json"), menu.replace("\"clock\":4.25", "\"clock\":0.5")).unwrap();
    let map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 3).unwrap();
    for entry in &entries {
        assert!(entry.runs.iter().all(|run| run.ran && run.effect == Err("media clock not running".to_string())));
        assert_eq!(verdict(&map, entry), Verdict::NoEffect);
    }
}

#[test]
fn an_entry_without_a_stored_effect_is_no_stored_effect() {
    let m = runtime("replay-nostored", "last-line");
    let map_dir = made_map(&m, true);
    let mut map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 1).unwrap();
    map["choices"][0]["effect"] = Value::Null;
    assert_eq!(verdict(&map, &entries[0]), Verdict::Equal);
    assert_eq!(verdict(&map, &entries[1]), Verdict::NoStoredEffect);
}

#[test]
fn only_keeps_the_named_ids_and_an_unknown_id_is_an_error() {
    let m = runtime("replay-only", "last-line");
    let map_dir = made_map(&m, true);
    let only = vec!["c001".to_string()];
    let kept = replay_map(&m.rt, &*native_guard(), &|| false, &ReplayPlan { only: Some(&only), ..plan(&map_dir, 1) });
    assert_eq!(names(&kept.unwrap()), ["c001"]);
    assert!(!m.session_dir("job/replay-1/play-1").exists());
    let unknown = vec!["c001".to_string(), "c009".to_string()];
    let plan = ReplayPlan { only: Some(&unknown), folder: "replay-2", ..plan(&map_dir, 1) };
    let refused = replay_map(&m.rt, &*native_guard(), &|| false, &plan);
    assert_eq!(refused, Err("nothing to replay with id c009".to_string()));
    assert!(!m.session_dir("job/replay-2").exists());
}

#[test]
fn an_existing_replay_folder_is_refused() {
    let m = runtime("replay-exists", "last-line");
    let map_dir = made_map(&m, true);
    fs::create_dir_all(m.session_dir("job/replay-1")).unwrap();
    assert_eq!(replay(&m, &map_dir, 1), Err("the replay folder exists".to_string()));
    assert_eq!(fs::read_dir(m.session_dir("job/replay-1")).unwrap().count(), 0);
}

#[test]
fn a_map_without_a_profile_is_refused() {
    let m = runtime("replay-noprofile", "last-line");
    let map_dir = made_map(&m, false);
    assert_eq!(replay(&m, &map_dir, 1), Err("the map names no player profile".to_string()));
    assert!(!m.session_dir("job").exists());
}

#[test]
fn a_changed_runtime_ends_the_replay() {
    let m = runtime("replay-changed", "last-line");
    let map_dir = made_map(&m, true);
    fs::write(m.root().join(DRIVER_NAME), b"changed").unwrap();
    assert_eq!(replay(&m, &map_dir, 3), Err("the runtime's files changed".to_string()));
    assert!(!m.session_dir("job/replay-1").exists());
}

#[test]
fn the_verb_prints_a_line_for_each_entry_and_leaves_the_map_alone_without_apply() {
    let m = runtime("replay-verb", "last-line");
    let map_dir = made_map(&m, true);
    let before = fs::read(map_dir.join(FILE_NAME)).unwrap();
    let (code, out, err) = verb(&m, &map_dir, &[]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert!(lines[0].starts_with("play equal runs=3 seconds="), "{out}");
    assert!(lines[1].starts_with("c001 equal runs=3 seconds="), "{out}");
    assert_eq!(lines[2], "REPLAY ok entries=2 equal=2");
    assert_eq!(fs::read(map_dir.join(FILE_NAME)).unwrap(), before);
    // The next replay takes the next free folder.
    let (code, _, _) = verb(&m, &map_dir, &["--runs", "1", "--only", "c001"]);
    assert_eq!(code, 0);
    assert!(m.session_dir("job/replay-2/c001-1").is_dir() && !m.session_dir("job/replay-2/play-1").exists());
}

#[test]
fn the_verb_with_apply_promotes_the_entries_and_prints_the_counts_before_the_last_line() {
    let m = runtime("replay-verb-apply", "last-line");
    let map_dir = made_map(&m, true);
    let (code, out, err) = verb(&m, &map_dir, &["--apply"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    assert_eq!(&lines[2..], ["replay replayed=2 failed=0", "REPLAY ok entries=2 equal=2"]);
    let map = load_map(&map_dir).unwrap();
    assert_eq!(map["play"]["check"]["level"], "replayed");
    assert_eq!(map["choices"][0]["check"]["level"], "replayed");
}

#[test]
fn a_run_that_left_a_process_ends_the_replay_and_the_verb_fails_with_or_without_apply() {
    // FW-6: a session that left a process running ends the replay at once; no line of an entry is printed.
    let m = runtime_with("replay-verb-left", "last-line", Some("left"));
    let map_dir = made_map(&m, true);
    assert_eq!(replay(&m, &map_dir, 3), Err("a session left a process running".to_string()));
    assert!(m.session_dir("job/replay-1/play-1").is_dir() && !m.session_dir("job/replay-1/play-2").exists());
    let before = fs::read(map_dir.join(FILE_NAME)).unwrap();
    for more in [&[][..], &["--apply"][..]] {
        let (code, out, err) = verb(&m, &map_dir, more);
        assert_eq!((code, out.as_str(), err.as_str()), (1, "REPLAY failed: a session left a process running\n", ""));
    }
    assert_eq!(fs::read(map_dir.join(FILE_NAME)).unwrap(), before);
}

#[test]
fn a_disc_that_is_not_a_folder_of_the_runtime_ends_the_replay_with_its_words() {
    // FW-5: a refused session ends the replay with the refusal's words.
    let m = runtime("replay-wrong-disc", "last-line");
    let map_dir = made_map(&m, true);
    let wrong = ReplayPlan { disc: "d09", ..plan(&map_dir, 1) };
    let refused = replay_map(&m.rt, &*native_guard(), &|| false, &wrong);
    assert_eq!(refused, Err("the disc is not a folder of the runtime".to_string()));
    let mut argv: Vec<String> = ["menu", "replay"].map(String::from).to_vec();
    argv.push(map_dir.to_str().unwrap().to_string());
    argv.extend(["--runtime", m.runtime_file.to_str().unwrap(), "--disc", "d09", "--job", "job"].map(String::from));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&Ctx::for_test(&m.scratch.0), &argv, &mut out, &mut err);
    let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    let failed = "REPLAY failed: the disc is not a folder of the runtime\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, failed, ""));
}

#[test]
fn a_session_folder_replaced_by_a_link_ends_the_replay() {
    let m = runtime_with("replay-link-folder", "last-line", Some("link-folder"));
    let map_dir = made_map(&m, true);
    let ended = replay(&m, &map_dir, 3);
    if m.session_dir("job/replay-1/play-1-moved").is_dir() && !m.session_dir("job/replay-1/play-1").exists() {
        eprintln!("skipped: this system cannot make a link here");
        return;
    }
    assert_eq!(ended, Err("a session folder was replaced".to_string()));
    assert!(!m.session_dir("job/replay-1/play-2").exists(), "no run after it");
}

#[test]
fn a_session_folder_swapped_for_a_new_real_folder_gives_another_script_and_the_replay_goes_on() {
    // C-M8(b): a new real folder in the session's place cannot be told from the session's own; the run reads no
    // script there, so its effect is "another script" and the entry is not equal.
    let m = runtime_with("replay-swap-folder", "last-line", Some("swap-folder"));
    let map_dir = made_map(&m, true);
    let map = load_map(&map_dir).unwrap();
    let entries = replay(&m, &map_dir, 2).unwrap();
    assert_eq!(names(&entries), ["play", "c001"]);
    for entry in &entries {
        assert!(entry.runs.iter().all(|run| run.ran && run.effect == Err("another script".to_string())));
        assert_ne!(verdict(&map, entry), Verdict::Equal);
    }
}

#[test]
fn a_replay_that_cannot_start_prints_one_failed_line_and_exits_1() {
    let m = runtime("replay-verb-faults", "last-line");
    let map_dir = made_map(&m, false);
    let (code, out, err) = verb(&m, &map_dir, &[]);
    assert_eq!((code, out.as_str(), err.as_str()), (1, "REPLAY failed: the map names no player profile\n", ""));
    let (code, out, _) = verb(&m, &m.scratch.0.join("no-such-map"), &[]);
    assert_eq!(code, 1);
    assert!(out.starts_with("REPLAY failed: ") && out.lines().count() == 1, "{out}");
    let map_dir = {
        fs::remove_dir_all(&map_dir).unwrap();
        made_map(&m, true)
    };
    let (code, out, _) = verb(&m, &map_dir, &["--only", "c009"]);
    assert_eq!((code, out.as_str()), (1, "REPLAY failed: nothing to replay with id c009\n"));
    fs::write(m.root().join(DRIVER_NAME), b"changed").unwrap();
    let (code, out, _) = verb(&m, &map_dir, &[]);
    assert_eq!((code, out.as_str()), (1, "REPLAY failed: the runtime's files changed\n"));
}

#[test]
fn a_cancel_before_a_run_ends_the_replay() {
    let m = runtime("replay-cancel", "last-line");
    let map_dir = made_map(&m, true);
    let cancelled = replay_map(&m.rt, &*native_guard(), &|| true, &plan(&map_dir, 3));
    assert_eq!(cancelled, Err("cancelled".to_string()));
    assert!(!m.session_dir("job/replay-1/play-1").exists());
}

#[test]
fn only_is_applied_before_the_scripts_are_read() {
    let m = runtime("replay-only-script", "last-line");
    let map_dir = made_map(&m, true);
    fs::remove_file(map_dir.join("scripts/c001.txt")).unwrap();
    let only = vec!["play".to_string()];
    let kept = replay_map(&m.rt, &*native_guard(), &|| false, &ReplayPlan { only: Some(&only), ..plan(&map_dir, 1) });
    assert_eq!(names(&kept.unwrap()), ["play"]);
    let named = vec!["c001".to_string()];
    let plan = ReplayPlan { only: Some(&named), folder: "replay-2", ..plan(&map_dir, 1) };
    let refused = replay_map(&m.rt, &*native_guard(), &|| false, &plan);
    assert_eq!(refused, Err("an entry's script is missing or not allowed".to_string()));
    assert!(!m.session_dir("job/replay-2").exists());
}

#[test]
fn with_apply_the_last_line_follows_the_exit_code() {
    let m = runtime("replay-verb-differs", "last-line");
    let map_dir = made_map(&m, true);
    let menu = fs::read_to_string(m.root().join("disc/d01/fake-menu.json")).unwrap();
    fs::write(m.root().join("disc/d01/fake-menu.json"), menu.replace("\"audio\":2", "\"audio\":3")).unwrap();
    let before = fs::read(map_dir.join(FILE_NAME)).unwrap();
    let (code, out, _) = verb(&m, &map_dir, &[]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(out.lines().last(), Some("REPLAY failed entries=2 equal=1"), "{out}");
    assert_eq!(fs::read(map_dir.join(FILE_NAME)).unwrap(), before);
    let (code, out, _) = verb(&m, &map_dir, &["--apply"]);
    assert_eq!(code, 0, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(&lines[2..], ["replay replayed=1 failed=1", "REPLAY ok entries=2 equal=1"], "{out}");
    let map = load_map(&map_dir).unwrap();
    assert_eq!(map["play"]["check"]["level"], "replayed");
    assert_eq!(map["choices"][0]["check"]["level"], "checked");
}

#[test]
fn apply_is_refused_when_a_run_did_not_run() {
    let m = runtime_with("replay-verb-busy", "last-line", Some("busy"));
    let map_dir = made_map(&m, true);
    let before = fs::read(map_dir.join(FILE_NAME)).unwrap();
    let (code, out, err) = verb(&m, &map_dir, &["--apply"]);
    assert_eq!((code, err.as_str()), (1, ""), "{out}");
    assert_eq!(out.lines().last(), Some("REPLAY failed: a session did not run"), "{out}");
    assert!(!out.contains("replay replayed"), "{out}");
    assert_eq!(fs::read(map_dir.join(FILE_NAME)).unwrap(), before);
}

/// `verb` on a runtime of the second form, with the three options that give its places.
fn verb_v2(m: &MenuRoot, map_dir: &Path, more: &[&str]) -> (i32, String, String) {
    let places = m.places().unwrap();
    let mut argv = vec!["--launcher", places.launcher.to_str().unwrap()];
    argv.extend(["--menu-work", places.work.to_str().unwrap(), "--java-home", places.java_home.to_str().unwrap()]);
    argv.extend(more);
    verb(m, map_dir, &argv)
}

#[test]
fn a_v2_replay_prints_the_launchers_words() {
    let m = runtime_v2("replay-v2-words");
    let map_dir = made_map(&m, true);
    let (code, out, err) = verb_v2(&m, &map_dir, &[]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    for (line, start) in lines.iter().zip(["play equal runs=3 seconds=", "c001 equal runs=3 seconds="]) {
        assert!(line.starts_with(start), "{out}");
        assert!(line.ends_with(" cause=exit rc=0 peak_mb=1 station=new"), "{out}");
    }
    assert_eq!(lines[2], "REPLAY ok entries=2 equal=2");
    // A run without a last line gives no words.
    m.add_disc("d01", Some("no-line"));
    let (code, out, _) = verb_v2(&m, &map_dir, &["--runs", "1", "--only", "play"]);
    assert_eq!(code, 1, "{out}");
    let line = out.lines().next().unwrap();
    assert!(line.starts_with("play not-run runs=1 seconds=") && !line.contains("cause="), "{out}");
    // A replay of the first form says nothing of the launcher, though its launcher prints a last line too.
    let v1 = runtime("replay-v1-words", "last-line");
    let (code, out, _) = verb(&v1, &made_map(&v1, true), &["--runs", "1"]);
    assert_eq!(code, 0, "{out}");
    for line in out.lines().take(2) {
        assert_eq!(line.split(' ').count(), 4, "{out}");
    }
}

#[test]
fn a_v2_replay_hands_on_the_real_folder_of_a_runtime_file_spelled_with_dots() {
    let mut m = runtime_v2("replay-v2-dots");
    let map_dir = made_map(&m, true);
    // The stand-in refuses a programs' folder with `..` in it, as the launcher does.
    let programs = m.runtime_file.parent().unwrap().to_path_buf();
    m.runtime_file = programs.join("..").join("menu-runtime").join("runtime.json");
    let (code, out, err) = verb_v2(&m, &map_dir, &["--runs", "1"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.lines().last(), Some("REPLAY ok entries=2 equal=2"), "{out}");
}
