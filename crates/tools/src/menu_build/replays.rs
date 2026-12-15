//! The replays (agent mode step 4, task 7; the trial's `replay._apply` and `_recompute_differs`): what the stored
//! sessions of replays of a choice do to a menu map. Three equal replays of a checked choice that give the map's
//! effect make it `replayed`; anything else is noted on the choice, and a choice that was `replayed` and fails now
//! goes back to `checked` (the trial's ruling P1-6). Running a session is not done here: the sessions are already
//! stored, and this reads their logs only (MB-10), saving the map once, all or nothing (MB-14).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_core::menu::merge::{drop_no_effect_reasons, effects_equal_values, shown, NOT_TRUSTED};
use lazymkv_core::menu::settle::{self, PLAY};
use lazymkv_core::menu::write::add_note;
use lazymkv_core::menu::{text_path_problem, REPLAYS_NEEDED};
use lazymkv_platform::read_plain;
use serde_json::Value;

use super::{
    effect_with_reason, fail, inside, load_map, save_with_staged, session_log, BuildError, Staging, SCRIPT_MAX_BYTES,
};

/// One replay of an entry: its stored session folder (relative to the sessions folder) and the exit code the run
/// ended with. Def: MB-12.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayRun {
    /// The session's folder, relative to the sessions folder.
    pub session: String,
    /// The exit code of the run; it matters only when the session's log gives no effect.
    pub exit: i32,
}

/// What the replays did, each given id once, in the order the entries were processed (Play first, then the choices
/// in map order). Def: MB-12.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayReport {
    /// The ids now at level `replayed` after agreeing runs (the trial's `replayed`).
    pub replayed: Vec<String>,
    /// The ids with a failed run, runs that differ from each other, or an effect that differs from the map's.
    pub failed: Vec<String>,
    /// The ids whose runs agreed with the map but whose level did not change to `replayed` (level `read`, or fewer
    /// than `REPLAYS_NEEDED` runs).
    pub agreed: Vec<String>,
    /// The ids that had no effect and took the runs' effect.
    pub filled: Vec<String>,
}

/// How one entry's replays came out (the trial's `replay_choice` result): each run's effect or its failure reason.
struct Outcome {
    runs: Vec<Result<Value, String>>,
}

impl Outcome {
    fn failed_once(reason: &str) -> Outcome {
        Outcome { runs: vec![Err(reason.to_string())] }
    }

    /// There is a run, none failed, and all give the first run's effect.
    fn equal(&self) -> bool {
        let Some(Ok(first)) = self.runs.first() else {
            return false;
        };
        self.runs.iter().all(|run| run.as_ref().is_ok_and(|effect| effects_equal_values(first, effect)))
    }

    fn first(&self) -> Option<&Value> {
        self.runs.first().and_then(|run| run.as_ref().ok())
    }
}

/// Whether the script path of an entry is a file inside `map_dir` (by its real path), else the trial's reason.
///
/// Deliberately, as the trial does: a script that is not a string (null, or a number in a map edited by hand) gives
/// `no script`, and a script that is a dangling link gives `script path not allowed`, not `script file missing`,
/// since a link that leads nowhere may lead out of the map folder.
pub(crate) fn script_problem(map_dir: &Path, script: Option<&str>) -> Option<&'static str> {
    let Some(script) = script else {
        return Some("no script");
    };
    if text_path_problem(script).is_some() {
        return Some("script path not allowed");
    }
    let path = map_dir.join(script);
    match inside(map_dir, &path) {
        Some(real) => (!real.is_file()).then_some("script file missing"),
        None => {
            // Nothing there at all is a missing file, unless its folders lead out of the map folder.
            let base = fs::canonicalize(map_dir).ok();
            let gone = fs::symlink_metadata(&path).is_err();
            let real_folder = path.ancestors().skip(1).find_map(|a| fs::canonicalize(a).ok());
            match (base, real_folder) {
                (Some(base), Some(folder)) if gone && folder.starts_with(&base) => Some("script file missing"),
                _ => Some("script path not allowed"),
            }
        }
    }
}

/// The reason of a run whose session did not run the map's script (FR-9).
const ANOTHER_SCRIPT: &str = "another script";

/// The outcome of replaying `entry`, from the stored sessions of `runs` (`replay_choice`, without running anything).
/// A run whose log gives an effect counts only when its session's `script.txt` (read as a plain file of at most
/// `SCRIPT_MAX_BYTES`) is the map's script byte for byte, as condition 1 of the blind check has it; otherwise it fails
/// as `another script` (FR-9). A run without an effect fails with its own reason as before.
fn outcome(map_dir: &Path, sessions: &Path, entry: &Value, runs: &[ReplayRun]) -> Outcome {
    let script = entry.get("script").and_then(Value::as_str);
    if let Some(problem) = script_problem(map_dir, script) {
        return Outcome::failed_once(problem);
    }
    let map_script = script.and_then(|s| read_plain(&map_dir.join(s), SCRIPT_MAX_BYTES).ok());
    let results = runs
        .iter()
        .map(|run| {
            // Every session was checked to be inside the sessions folder before anything was read.
            let folder = inside(sessions, &sessions.join(&run.session)).ok_or_else(|| "no session folder".to_string())?;
            match effect_with_reason(&session_log(&folder)) {
                (Some(effect), _) => {
                    let ran = read_plain(&folder.join("script.txt"), SCRIPT_MAX_BYTES).ok();
                    if ran.is_none() || ran != map_script {
                        return Err(ANOTHER_SCRIPT.to_string());
                    }
                    Ok(effect)
                }
                (None, _) if run.exit != 0 => Err(format!("exit {}", run.exit)),
                (None, reason) => Err(reason.strip_prefix(NOT_TRUSTED).map(str::to_string).unwrap_or(reason)),
            }
        })
        .collect();
    Outcome { runs: results }
}

/// How an entry came out of `apply`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Replayed,
    Agreed,
    Filled,
    Failed,
}

/// Updates `entry` (Play or a choice) from its `outcome`; `play_effect` is Play's effect now. The trial's `_apply`:
/// a failure puts the reasons in the note and takes a `replayed` entry back to `checked` with `replays_equal` false.
fn apply(entry: &mut Value, play_effect: Option<&Value>, outcome: &Outcome) -> Status {
    let contradicted = |entry: &mut Value| {
        if let Some(check) = entry.get_mut("check").filter(|c| c.is_object()) {
            if check.get("level").and_then(Value::as_str) == Some("replayed") {
                check["level"] = Value::String("checked".into());
                check["replays_equal"] = Value::Bool(false);
            }
        }
        Status::Failed
    };
    let mut reasons: Vec<&str> = Vec::new();
    for reason in outcome.runs.iter().filter_map(|run| run.as_ref().err()) {
        if !reasons.contains(&reason.as_str()) {
            reasons.push(reason);
        }
    }
    if !reasons.is_empty() {
        for reason in reasons {
            add_note(&mut entry["check"], reason);
        }
        return contradicted(entry);
    }
    if !outcome.equal() {
        entry["check"]["replays_equal"] = Value::Bool(false);
        add_note(&mut entry["check"], "replays differ");
        return contradicted(entry);
    }
    let first = outcome.first().cloned().unwrap_or(Value::Null);
    if entry.get("effect").map_or(true, Value::is_null) {
        drop_no_effect_reasons(&mut entry["check"]);
        if entry.get("differs_from_play").is_some() {
            if let Some(play) = play_effect.filter(|p| p.is_object()) {
                entry["differs_from_play"] = Value::Bool(!effects_equal_values(&first, play));
            }
        }
        entry["effect"] = first;
        return Status::Filled;
    }
    if !effects_equal_values(&first, &entry["effect"]) {
        add_note(&mut entry["check"], &format!("replays give {}", shown(&first)));
        return contradicted(entry);
    }
    if (outcome.runs.len() as i64) < REPLAYS_NEEDED {
        return Status::Agreed;
    }
    let check = &mut entry["check"];
    if check.get("level").and_then(Value::as_str) == Some("checked") {
        check["level"] = Value::String("replayed".into());
        check["replays"] = Value::from(outcome.runs.len());
        check["replays_equal"] = Value::Bool(true);
    }
    if check.get("level").and_then(Value::as_str) == Some("replayed") {
        Status::Replayed
    } else {
        Status::Agreed
    }
}

/// `differs_from_play` of every choice with an effect that has the key, against Play's effect now (the trial's
/// `_recompute_differs`); nothing changes when Play has no effect.
fn recompute_differs(map: &mut Value) {
    let Some(play) = map.get(PLAY).and_then(|p| p.get("effect")).filter(|e| e.is_object()).cloned() else {
        return;
    };
    let choices = map.get_mut("choices").and_then(Value::as_array_mut).into_iter().flatten();
    for choice in choices {
        let differs = match choice.get("effect") {
            Some(effect) if effect.is_object() && choice.get("differs_from_play").is_some() => {
                !effects_equal_values(effect, &play)
            }
            _ => continue,
        };
        choice["differs_from_play"] = Value::Bool(differs);
    }
}

/// Applies the replays of `runs` (by id: `play` and the ids of the map's choices) to the map in `map_dir` and saves
/// it once, all or nothing (MB-14). `sessions` holds the stored replay sessions. Each given entry, in map order with
/// Play first, is judged as the trial's `_apply` judges it: a run fails when its log gives no effect (its reason is
/// `exit N` when the exit code is not 0, else the log's own reason, bare) or when its session did not run the map's
/// script byte for byte (`another script`, FR-9), runs that differ are noted `replays
/// differ`, equal runs that differ from the map's effect are noted `replays give <effect>`, an entry without an
/// effect takes the runs' effect, fewer than `REPLAYS_NEEDED` runs change no level, and only a `checked` entry is
/// promoted to `replayed`. An entry without a script, with a script path the map format refuses or that leads out of
/// the map folder, or whose script file is missing, is one failed run whatever runs were given. Refused before
/// anything is written: an id the map does not have to replay (Play without a script included), a run whose
/// session is outside `sessions`, and a session (by its real path) named by two runs, of one id or of two, since a
/// level may only be earned by separate sessions (FR-2); the error names ids only. Def: MB-9, MB-10, MB-12, MB-14.
pub fn apply_replays(
    map_dir: &Path,
    sessions: &Path,
    runs: &BTreeMap<String, Vec<ReplayRun>>,
) -> Result<ReplayReport, BuildError> {
    let mut map = load_map(map_dir)?;
    let play_script = settle::entry_by_id(&map, PLAY).is_some_and(|p| p.get("script").is_some_and(|s| !s.is_null()));
    let targets = settle::ordered(&map, |id| id != PLAY || play_script);
    let unknown: Vec<&str> = runs.keys().filter(|id| !targets.contains(id)).map(String::as_str).collect();
    if !unknown.is_empty() {
        return Err(fail(format!("nothing to replay with id {}", unknown.join(", "))));
    }
    // Each run must be a separate session: one session named twice, by one id or by two, is refused (FR-2).
    let mut named: BTreeMap<PathBuf, &str> = BTreeMap::new();
    for (id, given) in runs {
        for run in given {
            let Some(real) = inside(sessions, &sessions.join(&run.session)) else {
                return Err(fail(format!("a replay session of {id} is outside the sessions folder")));
            };
            if let Some(first) = named.insert(real, id) {
                let ids = if first == id { id.clone() } else { format!("{first} and {id}") };
                return Err(fail(format!("a replay session is named more than once (by {ids})")));
            }
        }
    }
    let play_effect_of = |map: &Value| settle::entry_by_id(map, PLAY).and_then(|p| p.get("effect")).cloned();
    let play_had_effect = play_effect_of(&map).is_some_and(|e| e.is_object());
    let mut report = ReplayReport::default();
    for id in targets.iter().filter(|id| runs.contains_key(*id)) {
        let entry = settle::entry_by_id(&map, id).ok_or_else(|| fail(format!("no choice with id {id}")))?;
        let result = outcome(map_dir, sessions, entry, &runs[id]);
        let play_effect = play_effect_of(&map);
        let entry =
            settle::entry_by_id_mut(&mut map, id).ok_or_else(|| fail(format!("no choice with id {id}")))?;
        let list = match apply(entry, play_effect.as_ref(), &result) {
            Status::Replayed => &mut report.replayed,
            Status::Agreed => &mut report.agreed,
            Status::Filled => &mut report.filled,
            Status::Failed => &mut report.failed,
        };
        list.push(id.clone());
    }
    if !play_had_effect {
        recompute_differs(&mut map);
    }
    let mut staging = Staging::new(map_dir)?;
    save_with_staged(map_dir, &map, &mut staging)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use lazymkv_core::menu::write::to_text;
    use lazymkv_core::menu::{validate, FILE_NAME};
    use lazymkv_core::testsupport::{menu_log_text, Scratch};
    use serde_json::{json, Value};

    use super::*;
    use crate::menu_build::create_map;

    /// The script of every entry of the kit's map.
    const MAP_SCRIPT: &str = "ENTER\n";

    fn effect(audio: i64) -> Value {
        json!({"playlist": "00800", "audio": audio, "subtitle": null, "subtitle_shown": false})
    }

    fn log(audio: i64) -> String {
        menu_log_text("00800", audio, 4095, false, 4.25)
    }

    /// A check at `level`; a replayed one has its three equal replays.
    fn check(level: &str) -> Value {
        let (replays, equal) = if level == "replayed" { (3, json!(true)) } else { (0, Value::Null) };
        json!({"label_reread": "same", "level": level, "replays": replays, "replays_equal": equal, "player": false,
               "note": ""})
    }

    fn read_without_effect(note: &str) -> Value {
        json!({"label_reread": "not read", "level": "read", "replays": 0, "replays_equal": null, "player": false,
               "note": note})
    }

    struct Kit {
        scratch: Scratch,
        map_dir: PathBuf,
        sessions: PathBuf,
    }

    /// A map whose Play (audio 1, level `play_level`) and choices `c001`, `c002`, ... (audio, level) have scripts.
    fn kit(play_level: &str, choices: &[(i64, &str)]) -> Kit {
        let scratch = Scratch::new("menu-replays");
        let sessions = scratch.0.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let map_dir = scratch.0.join("map");
        create_map(&map_dir, "made-up-1", None, None, json!({"by": "agent-explorer", "date": "2026-12-10"})).unwrap();
        fs::create_dir_all(map_dir.join("scripts")).unwrap();
        let mut map = load_map(&map_dir).unwrap();
        map["play"] = json!({"label": "PLAY", "script": "scripts/play.txt", "effect": effect(1),
                             "check": check(play_level)});
        fs::write(map_dir.join("scripts/play.txt"), MAP_SCRIPT).unwrap();
        for (index, (audio, level)) in choices.iter().enumerate() {
            let id = format!("c{:03}", index + 1);
            map["choices"].as_array_mut().unwrap().push(json!({
                "id": id, "section": "Audio", "label": format!("Made-up {id}"),
                "label_image": format!("img/{id}.png"), "kind": "audio", "surface": "main",
                "script": format!("scripts/{id}.txt"), "applies": "at-play",
                "effect": effect(*audio), "differs_from_play": *audio != 1, "check": check(level),
            }));
            fs::write(map_dir.join(format!("scripts/{id}.txt")), MAP_SCRIPT).unwrap();
        }
        let kit = Kit { scratch, map_dir, sessions };
        kit.save(&map);
        kit
    }

    impl Kit {
        fn save(&self, map: &Value) {
            assert_eq!(validate(map), Vec::<String>::new());
            fs::write(self.map_dir.join(FILE_NAME), to_text(map)).unwrap();
        }

        fn map(&self) -> Value {
            load_map(&self.map_dir).unwrap()
        }

        /// A stored session `name` with a log of text `text` that ran the map's script (every script of the kit's map
        /// is the same); returns the run that ended with `exit`.
        fn session(&self, name: &str, text: &str, exit: i32) -> ReplayRun {
            let dir = self.sessions.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("log.txt"), text).unwrap();
            fs::write(dir.join("script.txt"), MAP_SCRIPT).unwrap();
            ReplayRun { session: name.to_string(), exit }
        }

        /// One session for `id` per entry of `audio`, each with a log of that audio.
        fn runs(&self, id: &str, audio: &[i64]) -> Vec<ReplayRun> {
            audio.iter().enumerate().map(|(k, a)| self.session(&format!("{id}-{k}"), &log(*a), 0)).collect()
        }

        fn replay(&self, runs: &[(&str, Vec<ReplayRun>)]) -> ReplayReport {
            let given = runs.iter().map(|(id, r)| (id.to_string(), r.clone())).collect();
            apply_replays(&self.map_dir, &self.sessions, &given).unwrap()
        }

        fn entry(&self, id: &str) -> Value {
            let map = self.map();
            settle::entry_by_id(&map, id).unwrap().clone()
        }

        /// Every file and folder under the map folder, with a file's bytes.
        fn snapshot(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
            fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    let rel = path.strip_prefix(root).unwrap().to_path_buf();
                    if path.is_dir() {
                        out.insert(rel, None);
                        walk(root, &path, out);
                    } else {
                        out.insert(rel, Some(fs::read(&path).unwrap()));
                    }
                }
            }
            let mut out = BTreeMap::new();
            walk(&self.map_dir, &self.map_dir, &mut out);
            out
        }
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn three_equal_runs_make_a_checked_choice_replayed() {
        let kit = kit("checked", &[(2, "checked")]);
        let report = kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2]))]);
        assert_eq!(report, ReplayReport { replayed: ids(&["c001"]), ..Default::default() });
        let map = kit.map();
        let check = &map["choices"][0]["check"];
        assert_eq!(check["level"], "replayed");
        assert_eq!(check["replays"], 3);
        assert_eq!(check["replays_equal"], true);
        assert_eq!(check["note"], "");
        assert_eq!(validate(&map), Vec::<String>::new());
    }

    #[test]
    fn four_equal_runs_count_four_replays() {
        let kit = kit("checked", &[(2, "checked")]);
        kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2, 2]))]);
        assert_eq!(kit.entry("c001")["check"]["replays"], 4);
    }

    #[test]
    fn two_runs_change_no_level() {
        let kit = kit("checked", &[(2, "checked")]);
        let before = kit.entry("c001");
        let report = kit.replay(&[("c001", kit.runs("c001", &[2, 2]))]);
        assert_eq!(report, ReplayReport { agreed: ids(&["c001"]), ..Default::default() });
        assert_eq!(kit.entry("c001"), before);
    }

    #[test]
    fn a_run_that_differs_from_the_others_is_noted_and_promotes_nothing() {
        let kit = kit("checked", &[(2, "checked")]);
        let report = kit.replay(&[("c001", kit.runs("c001", &[2, 3, 2]))]);
        assert_eq!(report, ReplayReport { failed: ids(&["c001"]), ..Default::default() });
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "checked");
        assert_eq!(check["replays_equal"], false);
        assert_eq!(check["note"], "replays differ");
    }

    #[test]
    fn equal_runs_that_differ_from_the_map_are_noted() {
        let kit = kit("checked", &[(2, "checked")]);
        let report = kit.replay(&[("c001", kit.runs("c001", &[3, 3, 3]))]);
        assert_eq!(report.failed, ["c001"]);
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "checked");
        assert_eq!(check["note"], "replays give 00800/3/none/off");
        assert_eq!(check["replays"], 0);
    }

    #[test]
    fn a_run_that_ended_with_exit_1_fails_the_entry() {
        let kit = kit("checked", &[(2, "checked")]);
        let mut runs = kit.runs("c001", &[2, 2]);
        runs.push(kit.session("c001-stuck", "", 1));
        let report = kit.replay(&[("c001", runs)]);
        assert_eq!(report.failed, ["c001"]);
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["note"], "exit 1");
        assert_eq!(check["level"], "checked");
    }

    #[test]
    fn a_run_with_an_effect_counts_whatever_its_exit_code() {
        let kit = kit("checked", &[(2, "checked")]);
        let runs = vec![
            kit.session("c001-a", &log(2), 1),
            kit.session("c001-b", &log(2), 137),
            kit.session("c001-c", &log(2), 0),
        ];
        let report = kit.replay(&[("c001", runs)]);
        assert_eq!(report.replayed, ["c001"]);
        assert_eq!(kit.entry("c001")["check"]["note"], "");
    }

    #[test]
    fn a_run_without_an_effect_notes_the_logs_reason_and_each_reason_once() {
        let kit = kit("checked", &[(2, "checked")]);
        let still = menu_log_text("00800", 2, 4095, false, 0.5);
        let runs = vec![
            kit.session("c001-a", &still, 0),
            kit.session("c001-b", &still, 0),
            kit.session("c001-c", "", 0),
            kit.session("c001-d", "", 7),
            kit.session("c001-e", "", 7),
        ];
        kit.replay(&[("c001", runs)]);
        assert_eq!(kit.entry("c001")["check"]["note"], "media clock not running; no final state; exit 7");
    }

    #[test]
    fn an_untrusted_log_gives_the_bare_reason() {
        let kit = kit("checked", &[(2, "checked")]);
        let runs = vec![ReplayRun { session: "c001-folder".into(), exit: 0 }];
        fs::create_dir_all(kit.sessions.join("c001-folder/log.txt")).unwrap();
        kit.replay(&[("c001", runs)]);
        assert_eq!(kit.entry("c001")["check"]["note"], "not a plain file");
    }

    #[test]
    fn a_missing_session_folder_is_a_failed_run() {
        let kit = kit("checked", &[(2, "checked")]);
        let runs = vec![ReplayRun { session: "nowhere".into(), exit: 0 }];
        kit.replay(&[("c001", runs)]);
        assert_eq!(kit.entry("c001")["check"]["note"], "no session folder");
    }

    #[test]
    fn a_replayed_entry_that_fails_goes_back_to_checked() {
        let kit = kit("checked", &[(2, "replayed"), (3, "replayed"), (4, "replayed")]);
        let report = kit.replay(&[
            ("c001", kit.runs("c001", &[2, 3, 2])),
            ("c002", kit.runs("c002", &[2, 2, 2])),
            ("c003", vec![kit.session("c003-a", "", 1)]),
        ]);
        assert_eq!(report.failed, ["c001", "c002", "c003"]);
        for index in 0..3 {
            let check = kit.map()["choices"][index]["check"].clone();
            assert_eq!(check["level"], "checked", "{index}");
            assert_eq!(check["replays_equal"], false, "{index}");
        }
    }

    #[test]
    fn a_replayed_entry_that_agrees_again_stays_replayed() {
        let kit = kit("checked", &[(2, "replayed")]);
        let report = kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2]))]);
        assert_eq!(report.replayed, ["c001"]);
        assert_eq!(kit.entry("c001")["check"]["level"], "replayed");
    }

    #[test]
    fn an_entry_at_read_is_not_promoted() {
        let kit = kit("checked", &[(2, "read")]);
        let report = kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2]))]);
        assert_eq!(report, ReplayReport { agreed: ids(&["c001"]), ..Default::default() });
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "read");
        assert_eq!(check["replays"], 0);
    }

    #[test]
    fn play_is_replayed_like_a_choice() {
        let kit = kit("checked", &[(2, "checked")]);
        let report = kit.replay(&[("play", kit.runs("play", &[1, 1, 1])), ("c001", kit.runs("c001", &[2, 2, 2]))]);
        assert_eq!(report.replayed, ["play", "c001"]);
        let map = kit.map();
        assert_eq!(map["play"]["check"]["level"], "replayed");
        assert_eq!(map["play"]["check"]["replays"], 3);
        assert_eq!(validate(&map), Vec::<String>::new());
    }

    #[test]
    fn the_lists_follow_the_map_order_with_play_first_whatever_the_order_given() {
        let kit = kit("checked", &[(2, "checked"), (3, "checked"), (4, "checked")]);
        let report = kit.replay(&[
            ("c003", kit.runs("c003", &[4, 4, 4])),
            ("c001", kit.runs("c001", &[2, 2, 2])),
            ("play", kit.runs("play", &[1, 1, 1])),
        ]);
        assert_eq!(report.replayed, ["play", "c001", "c003"]);
    }

    #[test]
    fn an_empty_list_of_runs_is_a_replay_that_differs() {
        let kit = kit("checked", &[(2, "replayed")]);
        let report = kit.replay(&[("c001", Vec::new())]);
        assert_eq!(report.failed, ["c001"]);
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "checked");
        assert_eq!(check["replays_equal"], false);
        assert_eq!(check["note"], "replays differ");
    }

    #[test]
    fn an_unknown_id_writes_nothing() {
        let kit = kit("checked", &[(2, "checked")]);
        let before = kit.snapshot();
        let mut given = BTreeMap::new();
        given.insert("c001".to_string(), kit.runs("c001", &[2, 2, 2]));
        given.insert("c009".to_string(), Vec::new());
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "nothing to replay with id c009");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn play_without_a_script_cannot_be_replayed() {
        let kit = kit("read", &[]);
        let mut map = kit.map();
        map["play"]["script"] = Value::Null;
        map["play"]["effect"] = Value::Null;
        map["play"]["check"]["note"] = json!("no final state");
        kit.save(&map);
        let before = kit.snapshot();
        let given = BTreeMap::from([("play".to_string(), Vec::new())]);
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "nothing to replay with id play");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_session_outside_the_sessions_folder_writes_nothing() {
        let kit = kit("checked", &[(2, "checked"), (3, "checked")]);
        fs::create_dir_all(kit.scratch.0.join("away")).unwrap();
        fs::write(kit.scratch.0.join("away/log.txt"), log(2)).unwrap();
        let before = kit.snapshot();
        let mut outside = kit.runs("c002", &[3, 3]);
        outside.push(ReplayRun { session: "../away".into(), exit: 0 });
        let given =
            BTreeMap::from([("c001".to_string(), kit.runs("c001", &[2, 2, 2])), ("c002".to_string(), outside)]);
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "a replay session of c002 is outside the sessions folder");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn three_runs_naming_one_session_do_not_promote() {
        let kit = kit("checked", &[(2, "checked")]);
        let one = kit.session("c001-a", &log(2), 0);
        let before = kit.snapshot();
        let given = BTreeMap::from([("c001".to_string(), vec![one.clone(), one.clone(), one])]);
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "a replay session is named more than once (by c001)");
        assert_eq!(kit.snapshot(), before);
        assert_eq!(kit.entry("c001")["check"]["level"], "checked");
    }

    #[test]
    fn one_session_by_two_spellings_is_named_twice() {
        let kit = kit("checked", &[(2, "checked")]);
        let mut runs = kit.runs("c001", &[2, 2]);
        runs.push(ReplayRun { session: "c001-1/../c001-0".into(), exit: 0 });
        let given = BTreeMap::from([("c001".to_string(), runs)]);
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "a replay session is named more than once (by c001)");
    }

    #[test]
    fn two_ids_sharing_a_replay_session_are_refused() {
        let kit = kit("checked", &[(2, "checked"), (2, "checked")]);
        let runs = kit.runs("c001", &[2, 2, 2]);
        let mut other = kit.runs("c002", &[2, 2]);
        other.push(runs[1].clone());
        let before = kit.snapshot();
        let given = BTreeMap::from([("c001".to_string(), runs), ("c002".to_string(), other)]);
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert_eq!(error.0, "a replay session is named more than once (by c001 and c002)");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_run_with_another_script_fails_the_id() {
        let kit = kit("checked", &[(2, "checked")]);
        let runs = kit.runs("c001", &[2, 2, 2]);
        fs::write(kit.sessions.join("c001-2/script.txt"), "DOWN\nENTER\n").unwrap();
        let report = kit.replay(&[("c001", runs)]);
        assert_eq!(report, ReplayReport { failed: ids(&["c001"]), ..Default::default() });
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "checked");
        assert_eq!(check["note"], "another script");
    }

    #[test]
    fn a_run_without_its_script_fails_the_id() {
        let kit = kit("checked", &[(2, "replayed")]);
        let runs = kit.runs("c001", &[2, 2, 2]);
        fs::remove_file(kit.sessions.join("c001-0/script.txt")).unwrap();
        let report = kit.replay(&[("c001", runs)]);
        assert_eq!(report.failed, ["c001"]);
        let check = &kit.entry("c001")["check"];
        assert_eq!(check["level"], "checked");
        assert_eq!(check["note"], "another script");
    }

    #[test]
    fn a_missing_script_file_is_one_failed_run() {
        let kit = kit("checked", &[(2, "checked"), (3, "checked")]);
        fs::remove_file(kit.map_dir.join("scripts/c001.txt")).unwrap();
        kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2])), ("c002", kit.runs("c002", &[3, 3, 3]))]);
        assert_eq!(kit.entry("c001")["check"]["note"], "script file missing");
        assert_eq!(kit.entry("c002")["check"]["level"], "replayed");
    }

    #[test]
    fn a_script_in_a_folder_that_is_missing_is_a_missing_file() {
        let kit = kit("checked", &[(2, "checked")]);
        fs::remove_dir_all(kit.map_dir.join("scripts")).unwrap();
        kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2]))]);
        assert_eq!(kit.entry("c001")["check"]["note"], "script file missing");
    }

    #[test]
    fn a_script_that_leads_out_of_the_map_folder_is_not_allowed() {
        use crate::testutil::link_file;
        let kit = kit("checked", &[(2, "checked"), (3, "checked")]);
        fs::create_dir_all(kit.scratch.0.join("away")).unwrap();
        fs::write(kit.scratch.0.join("away/c001.txt"), MAP_SCRIPT).unwrap();
        let scripts = kit.map_dir.join("scripts");
        fs::remove_file(scripts.join("c001.txt")).unwrap();
        if !link_file(&kit.scratch.0.join("away").join("c001.txt"), &scripts.join("c001.txt")) {
            return;
        }
        fs::remove_file(scripts.join("c002.txt")).unwrap();
        assert!(link_file(&kit.scratch.0.join("nowhere"), &scripts.join("c002.txt")));
        kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2])), ("c002", kit.runs("c002", &[3, 3, 3]))]);
        assert_eq!(kit.entry("c001")["check"]["note"], "script path not allowed");
        assert_eq!(kit.entry("c002")["check"]["note"], "script path not allowed");
    }

    #[test]
    fn a_script_path_the_format_refuses_or_a_missing_script_is_judged_on_the_text() {
        let kit = kit("checked", &[(2, "checked")]);
        // A map that validates holds no such path (and a choice always has a script), so the checks run on the text.
        assert_eq!(text_path_problem("../away/c001.txt"), Some("has a \"..\" part"));
        assert_eq!(script_problem(&kit.map_dir, Some("../away/c001.txt")), Some("script path not allowed"));
        assert_eq!(script_problem(&kit.map_dir, Some("/etc/c001.txt")), Some("script path not allowed"));
        assert_eq!(script_problem(&kit.map_dir, None), Some("no script"));
        assert_eq!(script_problem(&kit.map_dir, Some("scripts/c001.txt")), None);
    }

    #[test]
    fn a_choice_without_an_effect_takes_the_runs_effect_and_nothing_is_promoted() {
        let kit = kit("checked", &[(2, "checked"), (3, "checked")]);
        let mut map = kit.map();
        map["choices"][0]["effect"] = Value::Null;
        map["choices"][0]["differs_from_play"] = json!(false);
        let note = "keep this; no final state; session log not trusted: too large";
        map["choices"][0]["check"] = read_without_effect(note);
        kit.save(&map);
        let report = kit.replay(&[("c001", kit.runs("c001", &[4, 4, 4]))]);
        assert_eq!(report, ReplayReport { filled: ids(&["c001"]), ..Default::default() });
        let entry = kit.entry("c001");
        assert_eq!(entry["effect"], effect(4));
        assert_eq!(entry["differs_from_play"], true);
        assert_eq!(entry["check"]["note"], "keep this");
        assert_eq!(entry["check"]["level"], "read");
        assert_eq!(entry["check"]["replays"], 0);
    }

    #[test]
    fn a_filled_effect_equal_to_plays_clears_differs_from_play() {
        let kit = kit("checked", &[(2, "checked")]);
        let mut map = kit.map();
        map["choices"][0]["effect"] = Value::Null;
        map["choices"][0]["check"] = read_without_effect("no final state");
        kit.save(&map);
        kit.replay(&[("c001", kit.runs("c001", &[1, 1]))]);
        assert_eq!(kit.entry("c001")["differs_from_play"], false);
    }

    #[test]
    fn plays_filled_effect_recomputes_every_choices_differs_from_play() {
        let kit = kit("checked", &[(2, "checked"), (1, "checked")]);
        let mut map = kit.map();
        map["play"]["effect"] = Value::Null;
        map["play"]["check"] = read_without_effect("no final state");
        map["choices"][0]["differs_from_play"] = json!(false);
        map["choices"][1]["differs_from_play"] = json!(true);
        kit.save(&map);
        let report = kit.replay(&[("play", kit.runs("play", &[2, 2, 2]))]);
        assert_eq!(report.filled, ["play"]);
        let map = kit.map();
        assert_eq!(map["play"]["effect"], effect(2));
        assert_eq!(map["play"]["check"]["level"], "read");
        assert_eq!(map["play"]["check"]["note"], "");
        // c001 (audio 2) now equals Play's effect; c002 (audio 1) now differs from it, though neither was replayed.
        assert_eq!(map["choices"][0]["differs_from_play"], false);
        assert_eq!(map["choices"][1]["differs_from_play"], true);
    }

    #[test]
    fn a_failed_save_leaves_the_folder_as_it_was() {
        let kit = kit("checked", &[(2, "checked")]);
        let given = BTreeMap::from([("c001".to_string(), kit.runs("c001", &[2, 2, 2]))]);
        let before = kit.snapshot();
        // The save fails before the map's own rename, after its text was written to the temporary file.
        crate::menu_build::FAIL_SAVE_AFTER.with(|at| at.set(Some(0)));
        let error = apply_replays(&kit.map_dir, &kit.sessions, &given).unwrap_err();
        assert!(error.0.starts_with("the map could not be saved"), "{}", error.0);
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_save_leaves_no_staging_folder_and_the_map_in_the_formats_text() {
        let kit = kit("checked", &[(2, "checked")]);
        kit.replay(&[("c001", kit.runs("c001", &[2, 2, 2]))]);
        let names: Vec<_> = fs::read_dir(&kit.map_dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "{names:?}");
        let map = kit.map();
        assert_eq!(fs::read_to_string(kit.map_dir.join(FILE_NAME)).unwrap(), to_text(&map));
    }
}
