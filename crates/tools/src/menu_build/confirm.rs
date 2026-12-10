//! The blind check (agent mode step 4, task 6; the trial's AT-3, AT-6 to AT-8): a choice at level `read` rises to
//! `checked` only when its check session, the checker's row, a third reading and the guard meet the trial's seven
//! conditions; Play needs the first two. The rules on values are `lazymkv_core::menu::settle`'s; this file reads the
//! check sessions and the map's scripts, makes the label pictures and saves the map, all or nothing (MB-14).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lazymkv_core::menu::answer::{CheckRow, ReadingRow};
use lazymkv_core::menu::merge::effects_equal_values;
use lazymkv_core::menu::settle::{self, Failure, Settled, PLAY};
use lazymkv_core::menu::text::choice_key;
use lazymkv_core::menu::AudioRole;
use lazymkv_platform::read_plain;
use serde_json::Value;

use super::picture::label_place;
use super::{
    effect_with_reason, fail, inside, load_map, save_with_staged, session_log, BuildError, Staging, SCRIPT_MAX_BYTES,
};

/// One choice the checker is to run: its id, the map's script of it, and the explorer's shot of its label (`None`:
/// the session's default shot). Def: PF-5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckEntry {
    /// The choice's id.
    pub id: String,
    /// The map's script of the choice, in the map folder.
    pub script: PathBuf,
    /// The explorer's `label_shot` for the choice's key, if any.
    pub label_shot: Option<String>,
}

/// What the checker is to run (the trial runner's `_entries`): the ids of `ids` but `play`, each once, in the order
/// given, that are a choice of the map in `map_dir` with a script; the shot is `label_shots[choice_key(section,
/// label)]` (`ExploreReport::label_shots`). Def: PF-5.
pub fn check_entries(
    map_dir: &Path,
    label_shots: &BTreeMap<(String, String), String>,
    ids: &[String],
) -> Result<Vec<CheckEntry>, BuildError> {
    let map = load_map(map_dir)?;
    let mut out: Vec<CheckEntry> = Vec::new();
    for id in ids {
        if id == PLAY || out.iter().any(|e| &e.id == id) {
            continue;
        }
        let Some(entry) = settle::entry_by_id(&map, id) else { continue };
        // A map that validates holds only scripts that are relative paths without a ".." part.
        let Some(script) = entry.get("script").and_then(Value::as_str) else { continue };
        let text = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or("");
        let label_shot = label_shots.get(&choice_key(text("section"), text("label"))).cloned();
        out.push(CheckEntry { id: id.clone(), script: map_dir.join(script), label_shot });
    }
    Ok(out)
}

/// One id's check: the session that ran it (relative to the sessions folder), the checker's row (`None` for Play,
/// which has none) and the shot of the label picture (`None`: the session's default shot). Def: AT-3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// The check session's folder, relative to the sessions folder.
    pub session: String,
    /// The checker's row; required for a choice, not read for Play.
    pub row: Option<CheckRow>,
    /// The explorer's shot of the label, as the checker was given it.
    pub label_shot: Option<String>,
}

/// The checks by id; an id that is missing was not checked.
pub type Checks = BTreeMap<String, Checked>;

/// What a confirm did. Def: AT-3.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmReport {
    /// The ids now at `checked`, Play first, then in map order.
    pub checked: Vec<String>,
    /// For each id left as it was, the trial's kind word (no label text).
    pub kept: BTreeMap<String, &'static str>,
    /// The checked ids whose label became the checker's reading, in that order.
    pub relabelled: Vec<String>,
    /// The checked ids whose label settled by the split, in that order.
    pub split: Vec<String>,
}

/// The checker's rows of `checks` by id (never Play's), after the trial's refusals: an id that is not the map's, an
/// id of `thirds` or `guard` that `checks` does not hold, or a choice's check without the checker's row.
fn shape<'a>(
    map: &Value,
    checks: &Checks,
    thirds: impl Iterator<Item = &'a String>,
    guard: impl Iterator<Item = &'a String>,
) -> Result<BTreeMap<String, CheckRow>, BuildError> {
    let unknown: Vec<&str> =
        checks.keys().filter(|id| settle::entry_by_id(map, id).is_none()).map(String::as_str).collect();
    if !unknown.is_empty() {
        return Err(fail(format!("no choice with id {}", unknown.join(", "))));
    }
    for (name, ids) in [("thirds", thirds.collect::<Vec<_>>()), ("guard", guard.collect())] {
        let extra: Vec<&str> = ids.into_iter().filter(|id| !checks.contains_key(*id)).map(String::as_str).collect();
        if !extra.is_empty() {
            return Err(fail(format!("{name} names {}, which checks does not hold", extra.join(", "))));
        }
    }
    let mut rows = BTreeMap::new();
    for (id, checked) in checks.iter().filter(|(id, _)| id.as_str() != PLAY) {
        let row = checked.row.clone().ok_or_else(|| fail(format!("the check of {id} has no checker's row")))?;
        rows.insert(id.clone(), row);
    }
    Ok(rows)
}

/// The ids of `checks`, in map order, that need a third reading (never Play): see `settle::disputed_ids`. An id the
/// map does not have, or a choice's check without a row, is refused. Def: AT-6.
pub fn disputed(map_dir: &Path, checks: &Checks) -> Result<Vec<String>, BuildError> {
    let map = load_map(map_dir)?;
    let rows = shape(&map, checks, std::iter::empty(), std::iter::empty())?;
    Ok(settle::disputed_ids(&map, &rows))
}

/// The ids of `checks`, in map order, that condition 7 applies to: they pass conditions 4 to 6 with `thirds` and
/// their settled role text holds a role (a role word only in a losing reading gives none). Changes nothing.
/// Def: AT-10.
pub fn needs_guard(
    map_dir: &Path,
    checks: &Checks,
    thirds: &BTreeMap<String, ReadingRow>,
) -> Result<Vec<String>, BuildError> {
    let map = load_map(map_dir)?;
    let rows = shape(&map, checks, thirds.keys(), std::iter::empty())?;
    let plans = settle::settle(&map, &rows, thirds);
    Ok(plans.into_iter().filter(|(_, p)| p.as_ref().is_ok_and(|s| !s.roles.is_empty())).map(|(id, _)| id).collect())
}

/// Conditions 1 to 3 (3 not for Play) for the check of `id` whose session's real path is `folder`: the staged
/// picture (`None` for Play), or the failure. The session's `script.txt` is read as the trial reads it, a plain file
/// in that folder through `read_plain`; the map's script from the map folder the same way.
fn session_checks(
    id: &str,
    entry: &Value,
    checked: &Checked,
    folder: &Path,
    map_dir: &Path,
    staging: &mut Staging,
) -> Result<Result<Option<String>, Failure>, BuildError> {
    let ran = read_plain(&folder.join("script.txt"), SCRIPT_MAX_BYTES).ok();
    let script = entry.get("script").and_then(Value::as_str);
    let script = script.and_then(|s| read_plain(&map_dir.join(s), SCRIPT_MAX_BYTES).ok());
    if ran.is_none() || script.is_none() || ran != script {
        return Ok(Err(settle::other_script()));
    }
    let log = session_log(folder);
    let (effect, reason) = effect_with_reason(&log);
    let Some(effect) = effect else {
        return Ok(Err(settle::no_effect(&reason)));
    };
    if !effects_equal_values(&effect, entry.get("effect").unwrap_or(&Value::Null)) {
        return Ok(Err(settle::other_effect(&effect)));
    }
    if id == PLAY {
        return Ok(Ok(None));
    }
    let place = log.as_ref().ok().map(|log| label_place(log, checked.label_shot.as_deref(), true));
    drop(log);
    let rel = format!("img/{id}.png");
    staging.forget(&rel);
    match staging.image(folder, place.as_ref(), id, true)? {
        Some(image) => Ok(Ok(Some(image))),
        None => Ok(Err(settle::no_picture())),
    }
}

/// Applies the blind checks to the map in `map_dir` and saves it with the new label pictures, all or nothing
/// (MB-14). `sessions` holds the check sessions; `thirds` are the third readings of disputed ids; `guard` the roles
/// text recognition found per id (`settle::guard_roles`; a missing id found none). An entry not at `read` is left as
/// it is (`already <level>`). For one at `read`, in order: the session ran the map's script byte for byte; it gives
/// an effect equal to the map's; (not Play) a label picture is cut from it at the check's shot as the whole frame;
/// then `settle::settle`'s conditions 4 to 6 and condition 7 (`settle::guard_failure`). The first failure keeps the
/// entry at `read` with its note (`settle::keep`); otherwise it is checked (`settle::pass`). Refused before anything
/// is written: an id the map does not have, an id of `thirds` or `guard` that `checks` does not hold, a choice's
/// check without a row, a check session outside `sessions`, and two ids naming one check session (by its real path;
/// FR-2). Def: AT-3, AT-6 to AT-8, MB-9, MB-10, MB-14.
pub fn confirm(
    map_dir: &Path,
    sessions: &Path,
    checks: &Checks,
    thirds: &BTreeMap<String, ReadingRow>,
    guard: &BTreeMap<String, Vec<AudioRole>>,
) -> Result<ConfirmReport, BuildError> {
    let mut map = load_map(map_dir)?;
    let rows = shape(&map, checks, thirds.keys(), guard.keys())?;
    let mut folders: BTreeMap<&str, PathBuf> = BTreeMap::new();
    for (id, checked) in checks {
        let real = inside(sessions, &sessions.join(&checked.session))
            .ok_or_else(|| fail(format!("the check session of {id} is outside the sessions folder")))?;
        // A level may only be earned by separate sessions (FR-2).
        if let Some((first, _)) = folders.iter().find(|(_, folder)| **folder == real) {
            return Err(fail(format!("{first} and {id} name one check session")));
        }
        folders.insert(id.as_str(), real);
    }
    let plans: BTreeMap<String, Result<Settled, Failure>> = settle::settle(&map, &rows, thirds).into_iter().collect();
    let mut report = ConfirmReport::default();
    let mut staging = Staging::new(map_dir)?;
    for id in settle::ordered(&map, |id| checks.contains_key(id)) {
        let entry = settle::entry_by_id(&map, &id).ok_or_else(|| fail(format!("no choice with id {id}")))?;
        if !settle::is_read(entry) {
            let kind = settle::already(entry).ok_or_else(|| fail(format!("the check of {id} has no known level")))?;
            report.kept.insert(id, kind);
            continue;
        }
        let mut outcome = session_checks(&id, entry, &checks[&id], &folders[id.as_str()], map_dir, &mut staging)?;
        let mut settled = None;
        if id != PLAY {
            if let Ok(image) = outcome {
                outcome = match &plans[&id] {
                    Err(failure) => Err(failure.clone()),
                    Ok(s) => match settle::guard_failure(s, guard.get(&id).map(Vec::as_slice)) {
                        Some(failure) => Err(failure),
                        None => {
                            settled = Some(s);
                            Ok(image)
                        }
                    },
                };
            }
        }
        let entry = settle::entry_by_id_mut(&mut map, &id).ok_or_else(|| fail(format!("no choice with id {id}")))?;
        match outcome {
            Err(failure) => {
                // All or nothing for a choice: its picture is not kept.
                staging.forget(&format!("img/{id}.png"));
                settle::keep(entry, &failure);
                report.kept.insert(id, failure.kind);
            }
            Ok(image) => {
                settle::pass(entry, image.as_deref(), settled);
                if settled.is_some_and(|s| s.new) {
                    report.relabelled.push(id.clone());
                }
                if settled.is_some_and(|s| s.split_reading.is_some()) {
                    report.split.push(id.clone());
                }
                report.checked.push(id);
            }
        }
    }
    save_with_staged(map_dir, &map, &mut staging)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use lazymkv_core::menu::answer::{CheckRow, Highlights, Printed, ReadingRow};
    use lazymkv_core::menu::log::parse;
    use lazymkv_core::menu::text::choice_key;
    use lazymkv_core::menu::write::to_text;
    use lazymkv_core::menu::{validate, AudioRole, FILE_NAME};
    use lazymkv_core::testsupport::{menu_log_text, Scratch};
    use serde_json::{json, Value};
    use Highlights::{One, Several};
    use Printed::{Icon, Text};

    use super::*;
    use crate::menu_build::picture::{label_image, write_png_new, Picture};
    use crate::menu_build::{create_map, load_map};

    const FOLDER: &str = "checker-1";
    /// The check session ran the map's own script.
    const SAME_SCRIPT: Option<&str> = None;
    const FIRST_NOTE: &str = "effect from session e002";

    fn play_log(playlist: &str, audio: i64) -> String {
        menu_log_text(playlist, audio, 4095, false, 4.25)
    }

    /// The map's script of `id`: each one different.
    fn map_script(id: &str) -> String {
        let downs = id.strip_prefix('c').and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
        format!("# made-up script of {id}\n{}ENTER\nwait 4000\nstate\nquit\n", "DOWN\n".repeat(downs))
    }

    fn effect(audio: i64) -> Value {
        json!({"playlist": "00800", "audio": audio, "subtitle": null, "subtitle_shown": false})
    }

    fn read_check(note: &str) -> Value {
        json!({"label_reread": "not read", "level": "read", "replays": 0, "replays_equal": null, "player": false,
               "note": note})
    }

    /// A lit half-size frame of 40 x 20 pixels, its colour set by `seed`.
    fn frame(seed: u8) -> Picture {
        let rgb = (0..40 * 20).flat_map(|i| [seed, (i % 200) as u8 + 40, 90]).collect();
        Picture { width: 40, height: 20, rgb }
    }

    fn blank() -> Picture {
        Picture { width: 2, height: 2, rgb: vec![0; 12] }
    }

    fn row(highlights: Highlights, printed: Printed, heading: &str, reading: &str) -> CheckRow {
        CheckRow { id: String::new(), highlights, printed, heading: heading.into(), reading: reading.into() }
    }

    fn third(printed: Printed, heading: &str, reading: &str) -> ReadingRow {
        ReadingRow { id: String::new(), printed, heading: heading.into(), reading: reading.into() }
    }

    fn thirds(items: &[(&str, ReadingRow)]) -> BTreeMap<String, ReadingRow> {
        items.iter().map(|(id, t)| (id.to_string(), ReadingRow { id: id.to_string(), ..t.clone() })).collect()
    }

    fn guard(items: &[(&str, &[AudioRole])]) -> BTreeMap<String, Vec<AudioRole>> {
        items.iter().map(|(id, roles)| (id.to_string(), roles.to_vec())).collect()
    }

    const COMMENTARY: &[AudioRole] = &[AudioRole::Commentary];

    struct Kit {
        scratch: Scratch,
        map_dir: PathBuf,
        sessions: PathBuf,
        /// The last check session made for each id, relative to the sessions folder.
        made: BTreeMap<String, String>,
        count: u8,
    }

    /// A map whose Play (audio 1) and choices `c001`, `c002`, ... (section, label, audio) are explored, at `read`,
    /// each with its script and a blank label picture in the map folder.
    fn explored_with(choices: &[(&str, &str, i64)]) -> Kit {
        let scratch = Scratch::new("menu-confirm");
        let sessions = scratch.0.join("sessions");
        fs::create_dir_all(sessions.join(FOLDER)).unwrap();
        let map_dir = scratch.0.join("map");
        create_map(&map_dir, "made-up-1", None, None, json!({"by": "agent-explorer", "date": "2026-12-10"})).unwrap();
        fs::create_dir_all(map_dir.join("scripts")).unwrap();
        fs::create_dir_all(map_dir.join("img")).unwrap();
        let mut map = load_map(&map_dir).unwrap();
        map["play"] = json!({"label": "PLAY", "script": "scripts/play.txt", "effect": effect(1),
                             "check": read_check(FIRST_NOTE)});
        fs::write(map_dir.join("scripts/play.txt"), map_script("play")).unwrap();
        for (index, (section, label, audio)) in choices.iter().enumerate() {
            let id = format!("c{:03}", index + 1);
            map["choices"].as_array_mut().unwrap().push(json!({
                "id": id, "section": section, "label": label, "label_image": format!("img/{id}.png"), "kind": "audio",
                "surface": "main", "script": format!("scripts/{id}.txt"), "applies": "at-play",
                "effect": effect(*audio), "differs_from_play": true, "check": read_check(FIRST_NOTE),
            }));
            fs::write(map_dir.join(format!("scripts/{id}.txt")), map_script(&id)).unwrap();
            write_png_new(&map_dir.join(format!("img/{id}.png")), &blank()).unwrap();
        }
        assert_eq!(validate(&map), Vec::<String>::new());
        fs::write(map_dir.join(FILE_NAME), to_text(&map)).unwrap();
        Kit { scratch, map_dir, sessions, made: BTreeMap::new(), count: 0 }
    }

    impl Kit {
        /// A check session of `id` that ran `script` (the map's own with `SAME_SCRIPT`) and wrote `log`, with a lit
        /// half-size picture at shot `a1`.
        fn check_session(mut self, id: &str, script: Option<&str>, log: impl AsRef<str>) -> Kit {
            self.count += 1;
            let rel = format!("{FOLDER}/v-{id}-{}", self.count);
            let dir = self.sessions.join(&rel);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("log.txt"), log.as_ref()).unwrap();
            fs::write(dir.join("script.txt"), script.map_or_else(|| map_script(id), str::to_string)).unwrap();
            write_png_new(&dir.join("a1_half.png"), &frame(self.count * 20)).unwrap();
            self.made.insert(id.to_string(), rel);
            self
        }

        /// `id`'s last check session, with an unlit picture at its shot.
        fn unlit(self, id: &str) -> Kit {
            let path = self.session_dir(id).join("a1_half.png");
            fs::remove_file(&path).unwrap();
            write_png_new(&path, &Picture { width: 40, height: 20, rgb: vec![0; 40 * 20 * 3] }).unwrap();
            self
        }

        fn session_dir(&self, id: &str) -> PathBuf {
            self.sessions.join(&self.made[id])
        }

        fn checks(&self, rows: &[(&str, CheckRow)]) -> Checks {
            rows.iter()
                .map(|(id, r)| {
                    let row = CheckRow { id: id.to_string(), ..r.clone() };
                    let session = self.made.get(*id).cloned().unwrap_or_else(|| format!("{FOLDER}/v-{id}-0"));
                    (id.to_string(), Checked { session, row: Some(row), label_shot: Some("a1".into()) })
                })
                .collect()
        }

        fn play_check(&self) -> Checked {
            Checked { session: self.made["play"].clone(), row: None, label_shot: None }
        }

        fn confirm(
            &self,
            checks: &Checks,
            thirds: &BTreeMap<String, ReadingRow>,
            guard: &BTreeMap<String, Vec<AudioRole>>,
        ) -> ConfirmReport {
            confirm(&self.map_dir, &self.sessions, checks, thirds, guard).unwrap()
        }

        fn map(&self) -> Value {
            load_map(&self.map_dir).unwrap()
        }

        fn note(&self, index: usize) -> String {
            self.map()["choices"][index]["check"]["note"].as_str().unwrap().to_string()
        }

        /// The picture the check of `id` makes: the whole half-size frame of its session at `a1`.
        fn frame_of(&self, id: &str) -> Vec<u8> {
            let dir = self.session_dir(id);
            let want = self.scratch.0.join(format!("want-{id}-{}.png", self.count));
            let log = parse(&fs::read(dir.join("log.txt")).unwrap());
            assert!(label_image(&dir, &log, &want, Some("a1"), true).unwrap());
            fs::read(want).unwrap()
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

    fn blank_bytes(kit: &Kit) -> Vec<u8> {
        let path = kit.scratch.0.join("blank.png");
        if !path.exists() {
            write_png_new(&path, &blank()).unwrap();
        }
        fs::read(path).unwrap()
    }

    #[test]
    fn a_blind_check_that_holds_makes_the_choice_checked() {
        let kit = explored_with(&[("Audio", "Made-up commentary", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "made-up  COMMENTARY"))]);
        let guard = BTreeMap::from([("c001".to_string(), vec![AudioRole::Commentary])]);
        let report = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &guard).unwrap();
        let map = load_map(&kit.map_dir).unwrap();
        assert_eq!(report.checked, ["c001"]);
        assert_eq!(map["choices"][0]["check"]["level"], "checked");
        assert_eq!(map["choices"][0]["check"]["label_reread"], "same");
        assert_eq!(map["choices"][0]["check"]["note"], "effect from session e002; checked blind");
        assert_eq!(map["choices"][0]["label_image"], "img/c001.png");
        assert_eq!(map["choices"][0]["label"], "Made-up commentary");
        assert_eq!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), kit.frame_of("c001"));
        assert!(report.kept.is_empty() && report.relabelled.is_empty() && report.split.is_empty());
        let names: Vec<_> = fs::read_dir(&kit.map_dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 3, "no staging folder is left: {names:?}");
    }

    #[derive(Clone, Copy, Debug)]
    enum Case {
        AnotherScript,
        NoEffect,
        AnotherEffect,
        UnlitFrame,
        TwoHighlights,
        Icon,
        ReadDifferentlyNoThird,
        ThirdDiffersFromBoth,
        ThirdMakesAnotherChoicesLabel,
        HeadingReadDifferently,
        RoleWordNotRecognised,
    }

    /// One failing condition for `c001`, everything else as in a check that holds.
    fn run_case(case: Case) -> (Kit, ConfirmReport) {
        let first = match case {
            Case::HeadingReadDifferently => ("Setup > Commentaries", "Made-up person", 2),
            _ => ("Audio", "Made-up commentary", 2),
        };
        let kit = explored_with(&[first, ("Audio", "Made-up language", 3)]);
        let (script, log) = match case {
            Case::AnotherScript => (Some("UP\n"), play_log("00800", 2)),
            Case::NoEffect => (SAME_SCRIPT, String::new()),
            Case::AnotherEffect => (SAME_SCRIPT, play_log("00800", 3)),
            _ => (SAME_SCRIPT, play_log("00800", 2)),
        };
        let mut kit = kit.check_session("c001", script, log);
        if let Case::UnlitFrame = case {
            kit = kit.unlit("c001");
        }
        let (heading, reading) = match case {
            Case::HeadingReadDifferently => ("Subtitles", "Made-up person"),
            Case::ReadDifferentlyNoThird | Case::ThirdDiffersFromBoth => ("Audio", "Made-up other"),
            Case::ThirdMakesAnotherChoicesLabel => ("Audio", "MADE-UP  language"),
            _ => ("Audio", "Made-up commentary"),
        };
        let highlights = if let Case::TwoHighlights = case { Several } else { One };
        let printed = if let Case::Icon = case { Icon } else { Text };
        let checks = kit.checks(&[("c001", row(highlights, printed, heading, reading))]);
        let read = match case {
            Case::ThirdDiffersFromBoth => thirds(&[("c001", third(Text, "", "Made-up third"))]),
            Case::ThirdMakesAnotherChoicesLabel => thirds(&[("c001", third(Text, "", "made-up language"))]),
            _ => BTreeMap::new(),
        };
        let found = if let Case::RoleWordNotRecognised = case { guard(&[]) } else { guard(&[("c001", COMMENTARY)]) };
        let report = kit.confirm(&checks, &read, &found);
        (kit, report)
    }

    #[test]
    fn each_failing_condition_keeps_the_choice_at_read() {
        for (case, kind) in [
            (Case::AnotherScript, "another script"),
            (Case::NoEffect, "no effect"),
            (Case::AnotherEffect, "another effect"),
            (Case::UnlitFrame, "no label picture"),
            (Case::TwoHighlights, "not one highlight"),
            (Case::Icon, "no printed text"),
            (Case::ReadDifferentlyNoThird, "label read differently"),
            (Case::ThirdDiffersFromBoth, "third reading differs"),
            (Case::ThirdMakesAnotherChoicesLabel, "label clash"),
            (Case::HeadingReadDifferently, "heading read differently"),
            (Case::RoleWordNotRecognised, "role word not found"),
        ] {
            let (kit, report) = run_case(case);
            assert_eq!(report.kept.get("c001"), Some(&kind), "{kind}");
            assert_eq!(load_map(&kit.map_dir).unwrap()["choices"][0]["check"]["level"], "read", "{kind}");
            assert!(report.checked.is_empty() && report.relabelled.is_empty(), "{kind}");
            let map = kit.map();
            let label = if let Case::HeadingReadDifferently = case { "Made-up person" } else { "Made-up commentary" };
            assert_eq!(map["choices"][0]["label"], label, "{kind}");
            assert_eq!(map["choices"][0]["check"]["label_reread"], "not read", "{kind}");
            assert_eq!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), blank_bytes(&kit), "{kind}");
        }
    }

    #[test]
    fn each_failing_condition_writes_the_references_note() {
        for (case, note) in [
            (Case::AnotherScript, "the check's session ran another script"),
            (Case::NoEffect, "check: no final state"),
            (Case::AnotherEffect, "check gives 00800/3/none/off"),
            (Case::UnlitFrame, "no label picture from the check"),
            (Case::TwoHighlights, "highlights: several"),
            (Case::Icon, "printed: icon"),
            (Case::ReadDifferentlyNoThird, "label read as 'Made-up other'"),
            (Case::ThirdDiffersFromBoth, "label read as 'Made-up other'; third reading differs: Made-up third"),
            (Case::ThirdMakesAnotherChoicesLabel, "label clash"),
            (Case::HeadingReadDifferently, "heading read as 'Subtitles'"),
            (Case::RoleWordNotRecognised, "text recognition did not find the role word"),
        ] {
            let (kit, _) = run_case(case);
            assert_eq!(kit.note(0), format!("{FIRST_NOTE}; {note}"), "{case:?}");
        }
    }

    #[test]
    fn a_failed_check_after_a_failed_check_keeps_only_the_last_reason() {
        let (kit, _) = run_case(Case::ThirdDiffersFromBoth);
        let checks = kit.checks(&[("c001", row(Several, Text, "Audio", "Made-up commentary"))]);
        kit.confirm(&checks, &BTreeMap::new(), &guard(&[("c001", COMMENTARY)]));
        assert_eq!(kit.note(0), format!("{FIRST_NOTE}; highlights: several"));
    }

    #[test]
    fn a_later_success_takes_the_earlier_failure_note_out() {
        let (kit, _) = run_case(Case::ReadDifferentlyNoThird);
        assert_eq!(kit.note(0), format!("{FIRST_NOTE}; label read as 'Made-up other'"));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up commentary"))]);
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.checked, ["c001"]);
        assert_eq!(kit.note(0), format!("{FIRST_NOTE}; checked blind"));
    }

    #[test]
    fn a_note_part_with_a_control_character_is_escaped_as_python_writes_it() {
        let kit = explored_with(&[("Audio", "Made-up commentary", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "On\u{7}"))]);
        kit.confirm(&checks, &thirds(&[("c001", third(Text, "x", "it's \"x\"\u{7}  y"))]), &guard(&[]));
        assert_eq!(
            kit.note(0),
            format!("{FIRST_NOTE}; label read as 'On\\x07'; third reading differs: it\\'s \"x\"\\x07 y")
        );
    }

    #[test]
    fn play_needs_only_its_script_and_its_effect() {
        let kit = explored_with(&[("Audio", "Made-up commentary", 2)])
            .check_session("play", SAME_SCRIPT, play_log("00800", 1));
        let checks = Checks::from([("play".to_string(), kit.play_check())]);
        let report = kit.confirm(&checks, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(report.checked, ["play"]);
        assert!(report.kept.is_empty());
        let map = kit.map();
        assert_eq!(map["play"]["check"]["level"], "checked");
        assert_eq!(map["play"]["check"]["label_reread"], "same");
        assert_eq!(map["play"]["check"]["note"], "effect from session e002; checked blind");
        assert_eq!(map["play"]["label"], "PLAY");
        assert!(!kit.map_dir.join("img/play.png").exists());
        assert_eq!(map["choices"][0]["check"]["level"], "read", "a choice not in the checks is not touched");

        let kit = explored_with(&[("Audio", "Made-up commentary", 2)])
            .check_session("play", SAME_SCRIPT, play_log("00800", 7));
        let checks = Checks::from([("play".to_string(), kit.play_check())]);
        let report = kit.confirm(&checks, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(report.kept, BTreeMap::from([("play".to_string(), "another effect")]));
        assert_eq!(kit.map()["play"]["check"]["note"], "effect from session e002; check gives 00800/7/none/off");
    }

    #[test]
    fn a_third_reading_that_agrees_with_the_checker_renames_the_choice() {
        let kit = explored_with(&[("Audio", "Made-up \"track\" \u{e9}", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", " Made-up   commentary\ttwo "))]);
        let read = thirds(&[("c001", third(Text, "", "MADE-UP COMMENTARY TWO"))]);
        let report = kit.confirm(&checks, &read, &guard(&[("c001", COMMENTARY)]));
        assert_eq!((report.checked, report.relabelled), (vec!["c001".to_string()], vec!["c001".to_string()]));
        let map = kit.map();
        assert_eq!(map["choices"][0]["label"], "Made-up commentary two");
        assert_eq!(map["choices"][0]["check"]["label_reread"], "same");
        assert_eq!(
            kit.note(0),
            "effect from session e002; label was \"Made-up \\\"track\\\" \u{e9}\"; checked blind"
        );
    }

    #[test]
    fn a_third_reading_that_agrees_with_the_map_keeps_the_label() {
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up longuage"))]);
        let report = kit.confirm(&checks, &thirds(&[("c001", third(Text, "", "made-up LANGUAGE"))]), &guard(&[]));
        assert_eq!((report.checked, report.relabelled), (vec!["c001".to_string()], vec![]));
        assert_eq!(kit.map()["choices"][0]["label"], "Made-up language");
    }

    /// A split check of `c001` (label "Made-up commentary"): the checker read `word` under the label as heading.
    fn split_kit() -> Kit {
        explored_with(&[("Audio", "Made-up commentary", 2), ("Audio", "Made-up language", 3)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2))
    }

    #[test]
    fn the_word_on_under_the_labels_heading_settles_as_the_label() {
        let kit = split_kit();
        let checks = kit.checks(&[("c001", row(One, Text, "made-up  COMMENTARY", " On "))]);
        let read = thirds(&[("c001", third(Text, "Made-up commentary", "on"))]);
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap(), ["c001"]);
        assert_eq!(needs_guard(&kit.map_dir, &checks, &read).unwrap(), ["c001"]);
        let report = kit.confirm(&checks, &read, &guard(&[("c001", COMMENTARY)]));
        assert_eq!((report.checked, report.split), (vec!["c001".to_string()], vec!["c001".to_string()]));
        assert!(report.relabelled.is_empty());
        let map = kit.map();
        assert_eq!(map["choices"][0]["label"], "Made-up commentary");
        assert_eq!(map["choices"][0]["check"]["label_reread"], "On");
        assert_eq!(
            kit.note(0),
            "effect from session e002; label settled by the heading read over the highlight; checked blind"
        );
    }

    #[test]
    fn the_split_needs_the_third_reading() {
        let kit = split_kit();
        let checks = kit.checks(&[("c001", row(One, Text, "Made-up commentary", "On"))]);
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap(), ["c001"]);
        assert!(needs_guard(&kit.map_dir, &checks, &BTreeMap::new()).unwrap().is_empty());
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "label read differently")]));
        assert_eq!(kit.note(0), "effect from session e002; label read as 'On'");
        // A third reading without printed text takes the old path.
        let read = thirds(&[("c001", third(Icon, "Made-up commentary", "On"))]);
        let report = kit.confirm(&checks, &read, &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "third reading differs")]));
        // Another word than `on` is no split: the old path relabels.
        let checks = kit.checks(&[("c001", row(One, Text, "Made-up commentary", "Off"))]);
        let read = thirds(&[("c001", third(Text, "Made-up commentary", "off"))]);
        let report = kit.confirm(&checks, &read, &guard(&[]));
        assert_eq!((report.relabelled, report.split), (vec!["c001".to_string()], vec![]));
        assert_eq!(kit.map()["choices"][0]["label"], "Off");
    }

    #[test]
    fn the_heading_rule_takes_the_third_readings_heading_unless_split() {
        let kit = explored_with(&[("Setup > Commentaries", "Made-up person", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "", "Made-up person"))]);
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap(), ["c001"]);
        assert!(needs_guard(&kit.map_dir, &checks, &BTreeMap::new()).unwrap().is_empty());
        let read = thirds(&[("c001", third(Text, "COMMENTARIES", "Made-up person"))]);
        assert_eq!(needs_guard(&kit.map_dir, &checks, &read).unwrap(), ["c001"]);
        let report = kit.confirm(&checks, &read, &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.checked, ["c001"]);

        // Split: the third reading's heading is the label, so only the checker's heading counts, and it is the label.
        let kit = explored_with(&[("Setup > Commentaries", "Made-up person", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Made-up person", "On"))]);
        let read = thirds(&[("c001", third(Text, "Made-up person", "On"))]);
        let report = kit.confirm(&checks, &read, &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "heading read differently")]));
        assert_eq!(kit.note(0), "effect from session e002; heading read as 'Made-up person'");
    }

    #[test]
    fn a_new_label_that_another_relabel_would_give_is_a_clash() {
        let kit = explored_with(&[("Audio", "Made-up one", 2), ("Audio", "Made-up two", 3)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2))
            .check_session("c002", SAME_SCRIPT, play_log("00800", 3));
        let checks = kit.checks(&[
            ("c001", row(One, Text, "Audio", "Made-up new")),
            ("c002", row(One, Text, "Audio", "made-up  NEW")),
        ]);
        let read = thirds(&[("c001", third(Text, "", "made-up new")), ("c002", third(Text, "", "Made-up new"))]);
        let report = kit.confirm(&checks, &read, &guard(&[]));
        let clash = BTreeMap::from([("c001".to_string(), "label clash"), ("c002".to_string(), "label clash")]);
        assert_eq!(report.kept, clash);
        assert_eq!(kit.map()["choices"][1]["label"], "Made-up two");
    }

    #[test]
    fn a_guard_of_fewer_roles_than_the_role_text_holds_keeps_the_choice() {
        let label = "Made-up commentary and audio description";
        let kit = explored_with(&[("Audio", label, 2)]).check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", label))]);
        assert_eq!(needs_guard(&kit.map_dir, &checks, &BTreeMap::new()).unwrap(), ["c001"]);
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[("c001", COMMENTARY)]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "role word not found")]));
        let both = [AudioRole::AudioDescription, AudioRole::Commentary];
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[("c001", &both)]));
        assert_eq!(report.checked, ["c001"]);
    }

    #[test]
    fn needs_guard_gives_no_entry_for_a_role_word_only_in_a_losing_reading() {
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up commentary"))]);
        let losing = thirds(&[("c001", third(Text, "", "made-up language"))]);
        assert!(needs_guard(&kit.map_dir, &checks, &losing).unwrap().is_empty());
        let winning = thirds(&[("c001", third(Text, "", "made-up commentary"))]);
        assert_eq!(needs_guard(&kit.map_dir, &checks, &winning).unwrap(), ["c001"]);
        let report = kit.confirm(&checks, &losing, &guard(&[]));
        assert_eq!(report.checked, ["c001"]);
        assert_eq!(kit.map()["choices"][0]["label"], "Made-up language");
    }

    #[test]
    fn needs_guard_and_disputed_give_ids_in_map_order() {
        let kit = explored_with(&[("Audio", "Made-up commentary one", 2), ("Audio", "Made-up commentary two", 3)]);
        let checks = kit.checks(&[
            ("c002", row(One, Text, "Audio", "Made-up other two")),
            ("c001", row(One, Text, "Audio", "Made-up other one")),
        ]);
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap(), ["c001", "c002"]);
        let checks = kit.checks(&[
            ("c002", row(One, Text, "Audio", "Made-up commentary two")),
            ("c001", row(One, Text, "Audio", "Made-up commentary one")),
        ]);
        assert_eq!(needs_guard(&kit.map_dir, &checks, &BTreeMap::new()).unwrap(), ["c001", "c002"]);
    }

    #[test]
    fn a_choice_already_checked_is_left_alone() {
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up language"))]);
        assert_eq!(kit.confirm(&checks, &BTreeMap::new(), &guard(&[])).checked, ["c001"]);
        let before = kit.snapshot();
        let checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up other"))]);
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "already checked")]));
        assert!(report.checked.is_empty());
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn an_id_the_map_does_not_have_writes_nothing() {
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let good = || row(One, Text, "Audio", "Made-up language");
        let before = kit.snapshot();
        let checks = kit.checks(&[("c001", good()), ("c900", good())]);
        let error = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &guard(&[])).unwrap_err();
        assert_eq!(error.0, "no choice with id c900");
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap_err().0, "no choice with id c900");
        let checks = kit.checks(&[("c001", good())]);
        let extra = thirds(&[("c002", third(Text, "", "x"))]);
        let error = confirm(&kit.map_dir, &kit.sessions, &checks, &extra, &guard(&[])).unwrap_err();
        assert_eq!(error.0, "thirds names c002, which checks does not hold");
        assert_eq!(needs_guard(&kit.map_dir, &checks, &extra).unwrap_err().0, error.0);
        let extra = guard(&[("c002", &[])]);
        let error = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &extra).unwrap_err();
        assert_eq!(error.0, "guard names c002, which checks does not hold");
        // A choice's check without the checker's row is refused too.
        let mut no_row = checks.clone();
        no_row.get_mut("c001").unwrap().row = None;
        let error = confirm(&kit.map_dir, &kit.sessions, &no_row, &BTreeMap::new(), &guard(&[])).unwrap_err();
        assert_eq!(error.0, "the check of c001 has no checker's row");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_check_session_outside_the_sessions_folder_writes_nothing() {
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let away = kit.scratch.0.join("away");
        fs::create_dir_all(&away).unwrap();
        fs::write(away.join("log.txt"), play_log("00800", 2)).unwrap();
        fs::write(away.join("script.txt"), map_script("c001")).unwrap();
        write_png_new(&away.join("a1_half.png"), &frame(3)).unwrap();
        let before = kit.snapshot();
        for session in ["../away", away.to_str().unwrap(), ""] {
            let mut checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up language"))]);
            checks.get_mut("c001").unwrap().session = session.to_string();
            let error = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &guard(&[])).unwrap_err();
            assert_eq!(error.0, "the check session of c001 is outside the sessions folder");
            assert!(!error.0.contains("away"));
        }
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn two_ids_sharing_a_check_session_write_nothing() {
        let kit = explored_with(&[("Audio", "Made-up language", 2), ("Audio", "Made-up language two", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let mut checks = kit.checks(&[
            ("c001", row(One, Text, "Audio", "Made-up language")),
            ("c002", row(One, Text, "Audio", "Made-up language two")),
        ]);
        let shared = format!("{FOLDER}/./{}", kit.made["c001"].trim_start_matches(&format!("{FOLDER}/")));
        checks.get_mut("c002").unwrap().session = shared;
        let before = kit.snapshot();
        let error = confirm(&kit.map_dir, &kit.sessions, &checks, &BTreeMap::new(), &guard(&[])).unwrap_err();
        assert_eq!(error.0, "c001 and c002 name one check session");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_failed_confirm_leaves_the_folder_as_it_was() {
        let kit = explored_with(&[("Audio", "Made-up language", 2), ("Audio", "Made-up commentary", 3)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2))
            .check_session("c002", SAME_SCRIPT, play_log("00800", 3));
        let checks = kit.checks(&[
            ("c001", row(One, Text, "Audio", "Made-up longuage")),
            ("c002", row(One, Text, "Audio", "Made-up commentary")),
        ]);
        let read = thirds(&[("c001", third(Text, "", "Made-up longuage"))]);
        let before = kit.snapshot();
        // Both choices pass, so both old pictures are moved aside as backups; the save then fails after the first new
        // picture is in place, and the undo must put both old pictures back and take the new one away (FR-11).
        crate::menu_build::FAIL_SAVE_AFTER.with(|at| at.set(Some(1)));
        let error = confirm(&kit.map_dir, &kit.sessions, &checks, &read, &guard(&[("c002", COMMENTARY)])).unwrap_err();
        assert!(error.0.starts_with("the map could not be saved"), "{}", error.0);
        assert_eq!(kit.snapshot(), before);
        assert_eq!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), blank_bytes(&kit));
        // The same confirm without the failure replaces the picture, so the failure above came after a backup.
        let report = confirm(&kit.map_dir, &kit.sessions, &checks, &read, &guard(&[("c002", COMMENTARY)])).unwrap();
        assert_eq!(report.checked, ["c001", "c002"]);
        assert_ne!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), blank_bytes(&kit));
    }

    #[test]
    fn only_a_differing_reading_with_one_highlight_and_text_is_disputed() {
        let kit = explored_with(&[
            ("Audio", "Made-up language", 2),
            ("Audio", "Made-up commentary", 3),
            ("Setup > Commentaries", "Made-up person", 4),
            ("Audio", "Made-up language two", 5),
        ]);
        let mut checks = kit.checks(&[
            ("c001", row(One, Text, "Audio", "Made-up other")),
            ("c002", row(Several, Text, "Audio", "Made-up other")),
            ("c003", row(One, Text, "Subtitles", "Made-up person")),
            ("c004", row(One, Icon, "Audio", "Made-up other")),
        ]);
        checks.insert("play".into(), Checked { session: "x".into(), row: None, label_shot: None });
        assert_eq!(disputed(&kit.map_dir, &checks).unwrap(), ["c001", "c003"]);
        let checks = kit.checks(&[
            ("c001", row(One, Text, "Audio", "  MADE-UP   LANGU\u{c1}GE ")),
            ("c002", row(Highlights::None, Text, "Audio", "Made-up other")),
            ("c004", row(One, Printed::None, "Audio", "Made-up other")),
        ]);
        assert!(disputed(&kit.map_dir, &checks).unwrap().is_empty());
    }

    #[test]
    fn the_check_entries_are_the_given_choices_with_their_scripts_and_explorer_shots() {
        // A map that validates gives every choice a script, so only Play and unknown ids are left out.
        let kit = explored_with(&[("Audio", "Made-up commentary", 2), ("Audio", "Made-up language", 3)]);
        let shots = BTreeMap::from([(choice_key(" AUDIO ", "made-up   COMMENTARY"), "b2".to_string())]);
        let ids: Vec<String> = ["play", "c002", "c900", "c001", "c002"].map(String::from).to_vec();
        let entries = check_entries(&kit.map_dir, &shots, &ids).unwrap();
        let got: Vec<(&str, PathBuf, Option<&str>)> =
            entries.iter().map(|e| (e.id.as_str(), e.script.clone(), e.label_shot.as_deref())).collect();
        assert_eq!(
            got,
            [
                ("c002", kit.map_dir.join("scripts/c002.txt"), None),
                ("c001", kit.map_dir.join("scripts/c001.txt"), Some("b2")),
            ]
        );
    }

    #[test]
    fn a_check_without_a_shot_takes_the_sessions_default_shot() {
        let shot =
            "[    0.500] SHOT a1.ppm 80x40 nonblack=3200 bbox=0,0-79,39 (argb draws pg=0 ig=0 bg=0, yuv events=0)\n";
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, format!("{shot}{}", play_log("00800", 2)));
        let mut checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up language"))]);
        checks.get_mut("c001").unwrap().label_shot = None;
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[]));
        assert_eq!(report.checked, ["c001"]);
        assert_eq!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), kit.frame_of("c001"));

        // A log that names no shot has no default picture.
        let kit = explored_with(&[("Audio", "Made-up language", 2)])
            .check_session("c001", SAME_SCRIPT, play_log("00800", 2));
        let mut checks = kit.checks(&[("c001", row(One, Text, "Audio", "Made-up language"))]);
        checks.get_mut("c001").unwrap().label_shot = None;
        let report = kit.confirm(&checks, &BTreeMap::new(), &guard(&[]));
        assert_eq!(report.kept, BTreeMap::from([("c001".to_string(), "no label picture")]));
    }
}
