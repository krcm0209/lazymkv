//! The explorer merge (agent mode step 4, rules E0 to E7): an explorer's answer and the logs of the sessions it names
//! become the map's start, Play and choices, with a script and a label picture per choice. The decisions are
//! `lazymkv_core::menu::merge`'s; this file reads the sessions and writes the folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lazymkv_core::menu::answer::ExplorerAnswer;
use lazymkv_core::menu::merge::{self, Known, Seen};
use lazymkv_core::menu::text::choice_key;
use serde_json::{json, Value};

use super::picture::{label_place, LabelPlace};
use super::{
    effect_with_reason, fail, inside, load_map, read_script, save_with_staged, session_log, BuildError, Staging,
};

/// What an explorer merge did. Def: E0 to E7, PF-5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExploreReport {
    /// The choices in the saved map.
    pub choices_found: usize,
    /// The claims E0 dropped: choices, plus one for Play and one for the start.
    pub claims_dropped: usize,
    /// An empty Play label was stored as `[no text]`.
    pub play_label_filled: bool,
    /// For each choice key (`choice_key(section, label)`), the `label_shot` of the first claim E0 kept with that key.
    pub label_shots: BTreeMap<(String, String), String>,
}

/// What the files of one claimed session say. Only what the later steps need is kept: never the parsed log, nor the
/// script's bytes (FR-4).
struct Claim {
    /// The session folder's real path, when it is inside the sessions folder.
    real: Option<PathBuf>,
    /// The session's name as the trial writes it in notes: the last part of its real path.
    name: String,
    /// Where the label picture is taken from; `None` when the session's log could not be read.
    place: Option<LabelPlace>,
    effect: Option<Value>,
    /// Why there is no effect; empty when there is one.
    reason: String,
    /// The script could be read when the claim was looked at.
    script_ok: bool,
    /// The session's `script.txt`, as the answer names it.
    script_path: PathBuf,
    /// The session's name as the answer gives it (`e` and three digits), for errors.
    given: String,
}

impl Claim {
    /// The claims of `named` (a session and the claim's label shot each), in that order. A session's log is read and
    /// parsed once per real session folder however many claims name it, and dropped before the next one is read, so
    /// at no time is more than one parsed log held (FR-4). A script is read here only to learn that it reads, and read
    /// again when it is copied.
    fn look_all(sessions: &Path, folder: &str, named: &[(&str, Option<&str>)]) -> Vec<Claim> {
        let mut claims: Vec<Claim> = named
            .iter()
            .map(|&(session, _)| {
                let dir = sessions.join(folder).join(session);
                let script_path = dir.join("script.txt");
                let script_ok = read_script(sessions, &script_path).is_some();
                let given = session.to_string();
                let real = inside(sessions, &dir);
                let name = match &real {
                    Some(real) => real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                    None => given.clone(),
                };
                Claim { real, name, place: None, effect: None, reason: String::new(), script_ok, script_path, given }
            })
            .collect();
        for first in 0..claims.len() {
            let Some(real) = claims[first].real.clone() else { continue };
            if claims[..first].iter().any(|c| c.real.as_ref() == Some(&real)) {
                continue;
            }
            let log = session_log(&real);
            let (effect, reason) = effect_with_reason(&log);
            for (claim, &(_, shot)) in claims.iter_mut().zip(named).skip(first) {
                if claim.real.as_ref() == Some(&real) {
                    claim.place = log.as_ref().ok().map(|log| label_place(log, shot, false));
                    claim.effect = effect.clone();
                    claim.reason = reason.clone();
                }
            }
        }
        claims
    }

    fn seen(&self) -> Seen {
        Seen { inside: self.real.is_some(), has_effect: self.effect.is_some(), script_ok: self.script_ok }
    }

    fn folder(&self) -> Result<&Path, BuildError> {
        self.real.as_deref().ok_or_else(|| fail(format!("session {} is outside the sessions folder", self.given)))
    }

    /// The script's bytes, read again (MB-10).
    fn script(&self, sessions: &Path) -> Result<Vec<u8>, BuildError> {
        read_script(sessions, &self.script_path)
            .ok_or_else(|| fail(format!("the script of session {} cannot be read", self.given)))
    }
}

/// The id of the map's choice at `at`.
fn id_at(map: &Value, at: usize) -> Result<String, BuildError> {
    map["choices"][at]["id"].as_str().map(str::to_string).ok_or_else(|| fail("a choice of the map has no id"))
}

/// Merges an explorer's answer into the map of `map_dir` and saves it with its scripts and pictures, all or nothing
/// (MB-14). `sessions` holds one folder for each start of a role; this explorer's sessions are
/// `sessions/<folder>/eNNN`, each with `log.txt` and `script.txt`. Claims the trial's runner would drop are dropped
/// and counted (E0); the start fills a start without a script (E1); Play fills a Play without an effect, or adds a
/// quirk when its effect differs (E2); a new key becomes a choice at `read` with the next free id (E3); a known key
/// fills a missing effect or picture, or adds a quirk (E4); then E5 and E6. Every effect comes from the named
/// session's log, never from the answer's words. Def: E0 to E7.
pub fn merge_explorer(
    map_dir: &Path,
    answer: &ExplorerAnswer,
    sessions: &Path,
    folder: &str,
) -> Result<ExploreReport, BuildError> {
    let mut map = load_map(map_dir)?;
    let start_script = read_script(sessions, &sessions.join(folder).join(&answer.start.session).join("script.txt"));
    // Play's claim first, then the choices' claims, so that one session named by several is read once.
    let named: Vec<(&str, Option<&str>)> = (answer.play.iter().map(|p| (p.session.as_str(), None)))
        .chain(answer.choices.iter().map(|c| (c.session.as_str(), Some(c.label_shot.as_str()))))
        .collect();
    let mut claims = Claim::look_all(sessions, folder, &named);
    let play = answer.play.as_ref().map(|_| claims.remove(0));
    let seen: Vec<Seen> = claims.iter().map(Claim::seen).collect();
    let kept = merge::drop_refused(answer, start_script.is_some(), play.as_ref().map(Claim::seen).as_ref(), &seen);

    let mut staging = Staging::new(map_dir)?;
    if let (true, Some(bytes)) = (kept.start, &start_script) {
        if merge::start_open(&map) {
            let rel = staging.script(bytes, "start")?;
            merge::fill_start(&mut map, &answer.start, &rel);
        }
    }
    if let (Some(label), Some(claim)) = (&kept.play, &play) {
        if merge::play_effect(&map).is_some() {
            if let Some(quirk) = merge::play_quirk(&map, claim.effect.as_ref(), &claim.name) {
                merge::add_quirk(&mut map, &quirk);
            }
        } else {
            let rel = staging.script(&claim.script(sessions)?, "play")?;
            merge::fill_play(&mut map, label, &rel, claim.effect.clone(), &claim.reason);
        }
    }
    let mut keys = merge::choice_keys(&map);
    for &index in &kept.choices {
        let (choice, claim) = (&answer.choices[index], &claims[index]);
        let session = claim.folder()?;
        let place = claim.place.as_ref();
        let key = choice_key(&choice.section, &choice.label);
        if let Some(&at) = keys.get(&key) {
            let id = id_at(&map, at)?;
            match merge::known_claim(&map["choices"][at], claim.effect.as_ref(), &claim.reason, &claim.name) {
                Known::FillEffect => {
                    let rel = staging.script(&claim.script(sessions)?, &id)?;
                    let effect = claim.effect.clone().unwrap_or(Value::Null);
                    merge::fill_effect(&mut map["choices"][at], effect, &rel, &claim.name);
                    staging.forget(&format!("img/{id}.png"));
                    let image = staging.image(session, place, &id, false)?;
                    map["choices"][at]["label_image"] = json!(image);
                }
                Known::Quirk(text) => merge::add_quirk(&mut map, &text),
                Known::FillPicture => {
                    if let Some(image) = staging.image(session, place, &id, false)? {
                        map["choices"][at]["label_image"] = json!(image);
                    }
                }
                Known::Nothing => {}
            }
            continue;
        }
        let id = merge::next_id(&map);
        let image = staging.image(session, place, &id, false)?;
        let rel = staging.script(&claim.script(sessions)?, &id)?;
        let entry = merge::new_choice(&id, choice, image.as_deref(), &rel, claim.effect.clone(), &claim.reason);
        let choices = map["choices"].as_array_mut().ok_or_else(|| fail("the map's choices are not a list"))?;
        choices.push(entry);
        keys.insert(key, choices.len() - 1);
    }
    merge::finish(&mut map, answer);
    save_with_staged(map_dir, &map, &mut staging)?;

    let mut label_shots = BTreeMap::new();
    for &index in &kept.choices {
        let choice = &answer.choices[index];
        label_shots.entry(choice_key(&choice.section, &choice.label)).or_insert_with(|| choice.label_shot.clone());
    }
    Ok(ExploreReport {
        choices_found: map["choices"].as_array().map_or(0, Vec::len),
        claims_dropped: kept.dropped,
        play_label_filled: kept.play_label_filled,
        label_shots,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};

    use lazymkv_core::menu::answer::{ChoiceClaim, ExplorerAnswer, PlayClaim, StartClaim};
    use lazymkv_core::menu::log::parse;
    use lazymkv_core::menu::text::choice_key;
    use lazymkv_core::menu::write::to_text;
    use lazymkv_core::menu::{validate, Applies, Kind, Surface, FILE_NAME};
    use lazymkv_core::testsupport::{menu_log_text, Scratch};
    use serde_json::{json, Value};

    use super::*;
    use crate::menu_build::picture::{label_image, write_png_new, Picture};
    use crate::menu_build::{create_map, load_map};

    /// A start session's log: it reaches the menu and plays nothing.
    const START: &str = "";
    const FOLDER: &str = "explorer-1";

    fn play_log(playlist: &str, audio: i64) -> String {
        menu_log_text(playlist, audio, 4095, false, 4.25)
    }

    fn script_text(folder: &str, name: &str) -> String {
        format!("# made-up script of {folder}/{name}\nDOWN\nENTER\nwait 4000\nstate\nquit\n")
    }

    fn claim(section: &str, label: &str, session: &str) -> ChoiceClaim {
        ChoiceClaim {
            section: section.into(),
            label: label.into(),
            kind: Kind::Audio,
            surface: Surface::Main,
            applies: Applies::AtPlay,
            session: session.into(),
            label_shot: "a1".into(),
        }
    }

    fn shot(mut c: ChoiceClaim, name: &str) -> ChoiceClaim {
        c.label_shot = name.into();
        c
    }

    /// A lit half-size frame of 40 x 20 pixels, its colour set by `seed`.
    fn frame(seed: u8) -> Picture {
        let rgb = (0..40 * 20).flat_map(|i| [seed, (i % 200) as u8 + 40, 90]).collect();
        Picture { width: 40, height: 20, rgb }
    }

    struct Kit {
        scratch: Scratch,
        map_dir: PathBuf,
        sessions: PathBuf,
    }

    impl Kit {
        fn new() -> Kit {
            let scratch = Scratch::new("menu-explore");
            let sessions = scratch.0.join("sessions");
            fs::create_dir_all(&sessions).unwrap();
            let map_dir = scratch.0.join("map");
            create_map(&map_dir, "made-up-1", None, None, json!({"by": "agent-explorer", "date": "2026-12-10"}))
                .unwrap();
            Kit { scratch, map_dir, sessions }
        }

        fn dir(&self, folder: &str, name: &str) -> PathBuf {
            self.sessions.join(folder).join(name)
        }

        fn session(self, name: &str, log: impl AsRef<str>) -> Kit {
            self.session_in(FOLDER, name, log)
        }

        fn session_in(self, folder: &str, name: &str, log: impl AsRef<str>) -> Kit {
            let dir = self.dir(folder, name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("log.txt"), log.as_ref()).unwrap();
            fs::write(dir.join("script.txt"), script_text(folder, name)).unwrap();
            self
        }

        /// The half-size picture `<shot>_half.png` in a session of `FOLDER`.
        fn picture(self, name: &str, shot: &str, seed: u8) -> Kit {
            write_png_new(&self.dir(FOLDER, name).join(format!("{shot}_half.png")), &frame(seed)).unwrap();
            self
        }

        fn script(&self, name: &str) -> Vec<u8> {
            script_text(FOLDER, name).into_bytes()
        }

        fn explorer(&self, choices: &[ChoiceClaim]) -> ExplorerAnswer {
            ExplorerAnswer {
                start: StartClaim { session: "e001".into(), passed: vec![], seconds_to_menu: None },
                play: None,
                choices: choices.to_vec(),
                not_mapped: vec![],
                quirks: vec![],
                blocker: String::new(),
            }
        }

        fn merge(&self, answer: &ExplorerAnswer) -> ExploreReport {
            merge_explorer(&self.map_dir, answer, &self.sessions, FOLDER).unwrap()
        }

        fn map(&self) -> Value {
            load_map(&self.map_dir).unwrap()
        }

        /// Writes `map` over the map file (a test's own edit).
        fn put(&self, map: &Value) {
            fs::write(self.map_dir.join(FILE_NAME), to_text(map)).unwrap();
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

    #[test]
    fn two_claims_become_two_choices_at_read() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", play_log("00800", 1))
            .session("e003", play_log("00800", 2));
        let answer =
            kit.explorer(&[claim("Audio", "Made-up track one", "e002"), claim("Audio", "Made-up track two", "e003")]);
        let report = merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-1").unwrap();
        let map = load_map(&kit.map_dir).unwrap();
        assert_eq!(report.choices_found, 2);
        assert_eq!(map["choices"][1]["id"], "c002");
        assert_eq!(map["choices"][1]["script"], "scripts/c002.txt");
        assert_eq!(map["choices"][1]["check"]["level"], "read");
        assert_eq!(map["choices"][1]["effect"]["audio"], 2);
        assert_eq!(std::fs::read(kit.map_dir.join("scripts/c002.txt")).unwrap(), kit.script("e003"));
        assert_eq!(validate(&map), Vec::<String>::new());
        assert_eq!(map["start"]["script"], "scripts/start.txt");
        assert_eq!(fs::read(kit.map_dir.join("scripts/start.txt")).unwrap(), kit.script("e001"));
        assert_eq!((report.claims_dropped, report.play_label_filled), (0, false));
    }

    /// The map after one merge: c001 with an effect, a script and a picture.
    fn merged_once() -> Kit {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 2)).picture("e002", "a1", 200);
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up track one", "e002")]));
        assert!(kit.map_dir.join("img/c001.png").is_file());
        kit
    }

    #[test]
    fn a_refused_merge_leaves_the_folder_as_it_was() {
        let kit = merged_once();
        // c999 is the highest id there can be: one more choice would be c1000, which the format refuses.
        let mut map = kit.map();
        map["choices"][0]["id"] = json!("c999");
        kit.put(&map);
        let kit = kit.session_in("explorer-2", "e003", play_log("00800", 3));
        write_png_new(&kit.dir("explorer-2", "e003").join("a1_half.png"), &frame(9)).unwrap();
        let before = kit.snapshot();
        let answer = kit.explorer(&[claim("Audio", "Made-up track two", "e003")]);
        let error = merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-2").unwrap_err();
        assert_eq!(error.0, "the merged map does not validate (1 problem)");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_claim_without_an_effect_is_a_choice_with_a_note_and_no_effect() {
        let kit = Kit::new().session("e001", START).session("e002", START);
        let report = kit.merge(&kit.explorer(&[claim("Audio", "Made-up", "e002")]));
        let map = kit.map();
        assert_eq!(report.choices_found, 1);
        let c = &map["choices"][0];
        assert_eq!(c["effect"], Value::Null);
        assert_eq!(c["differs_from_play"], true);
        assert_eq!(c["check"]["level"], "read");
        assert_eq!(c["check"]["note"], "no final state");
        assert_eq!(c["label_image"], Value::Null);
    }

    #[test]
    fn a_session_whose_log_is_a_link_gives_no_effect() {
        let kit = Kit::new().session("e001", START).session("e002", START);
        let real = kit.scratch.0.join("real-log.txt");
        fs::write(&real, play_log("00800", 2)).unwrap();
        let log = kit.dir(FOLDER, "e002").join("log.txt");
        fs::remove_file(&log).unwrap();
        if !crate::testutil::link_file(&real, &log) {
            return;
        }
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up", "e002")]));
        let c = &kit.map()["choices"][0];
        assert_eq!(c["effect"], Value::Null);
        assert_eq!(c["check"]["note"], "session log not trusted: not a plain file");
    }

    #[test]
    fn a_session_outside_the_folder_drops_the_claim() {
        let kit = Kit::new().session("e001", START).session("e003", play_log("00800", 3));
        let away = kit.scratch.0.join("away");
        fs::create_dir_all(&away).unwrap();
        fs::write(away.join("log.txt"), play_log("00800", 2)).unwrap();
        fs::write(away.join("script.txt"), "made-up\n").unwrap();
        if !crate::testutil::link_dir(&away, &kit.dir(FOLDER, "e002")) {
            return;
        }
        let report = kit.merge(&kit.explorer(&[claim("Audio", "Away", "e002"), claim("Audio", "Here", "e003")]));
        let map = kit.map();
        assert_eq!((report.claims_dropped, report.choices_found), (1, 1));
        assert_eq!(map["choices"][0]["label"], "Here");
        assert_eq!(map["choices"][0]["id"], "c001");
    }

    /// How many session logs the explorer merge of `answer` reads.
    fn log_reads(kit: &Kit, answer: &ExplorerAnswer) -> usize {
        let before = crate::menu_build::LOG_READS.with(|n| n.get());
        kit.merge(answer);
        crate::menu_build::LOG_READS.with(|n| n.get()) - before
    }

    #[test]
    fn a_session_named_by_several_claims_is_read_once() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", play_log("00800", 2))
            .picture("e002", "a1", 60)
            .picture("e002", "b2", 120)
            .session("e003", play_log("00800", 3));
        let mut answer = kit.explorer(&[
            claim("Audio", "Made-up one", "e002"),
            shot(claim("Audio", "Made-up two", "e002"), "b2"),
            claim("Audio", "Made-up three", "e003"),
            claim("Audio", "Made-up four", "e002"),
        ]);
        answer.play = Some(PlayClaim { label: "Play".into(), session: "e002".into() });
        assert_eq!(log_reads(&kit, &answer), 2);
        let map = kit.map();
        let choices = map["choices"].as_array().unwrap();
        let audio: Vec<Value> = choices.iter().map(|c| c["effect"]["audio"].clone()).collect();
        assert_eq!(audio, [json!(2), json!(2), json!(3), json!(2)]);
        assert_eq!(map["play"]["effect"]["audio"], 2);
        // Each claim keeps its own shot: the second picture is the b2 frame, not the first claim's a1.
        let dir = kit.dir(FOLDER, "e002");
        let log = parse(&fs::read(dir.join("log.txt")).unwrap());
        let want = kit.scratch.0.join("want-b2.png");
        assert!(label_image(&dir, &log, &want, Some("b2"), false).unwrap());
        assert_eq!(fs::read(kit.map_dir.join("img/c002.png")).unwrap(), fs::read(&want).unwrap());
        assert_ne!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), fs::read(&want).unwrap());
    }

    #[test]
    fn two_spellings_of_one_session_share_one_read() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 2));
        if !crate::testutil::link_dir(&kit.dir(FOLDER, "e002"), &kit.dir(FOLDER, "e003")) {
            return;
        }
        let answer = kit.explorer(&[claim("Audio", "Made-up one", "e002"), claim("Audio", "Made-up two", "e003")]);
        assert_eq!(log_reads(&kit, &answer), 1);
        let map = kit.map();
        assert_eq!(map["choices"][1]["effect"]["audio"], 2);
        assert_eq!(fs::read(kit.map_dir.join("scripts/c002.txt")).unwrap(), kit.script("e002"));
    }

    #[test]
    fn an_unreadable_script_drops_a_new_claim_and_counts_it() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 2)).session("e003", START);
        fs::remove_file(kit.dir(FOLDER, "e002").join("script.txt")).unwrap();
        let report = kit.merge(&kit.explorer(&[
            claim("Audio", "No script", "e002"),
            claim("Audio", "No session", "e009"),
            claim("Audio", "Kept", "e003"),
        ]));
        assert_eq!((report.claims_dropped, report.choices_found), (2, 1));
        assert_eq!(kit.map()["choices"][0]["label"], "Kept");
    }

    #[test]
    fn a_start_whose_script_cannot_be_read_is_dropped_and_counted() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 2));
        fs::remove_file(kit.dir(FOLDER, "e001").join("script.txt")).unwrap();
        let report = kit.merge(&kit.explorer(&[claim("Audio", "Made-up", "e002")]));
        let map = kit.map();
        assert_eq!((report.claims_dropped, report.choices_found), (1, 1));
        assert_eq!(map["start"]["script"], Value::Null);
        assert!(!kit.map_dir.join("scripts/start.txt").exists());
    }

    #[test]
    fn the_start_keeps_its_passed_items_and_its_number_as_written() {
        let kit = Kit::new().session("e001", START);
        let mut answer = kit.explorer(&[]);
        answer.start.passed = vec!["made-up chooser".into()];
        answer.start.seconds_to_menu = Some(serde_json::from_str("12").unwrap());
        kit.merge(&answer);
        let text = fs::read_to_string(kit.map_dir.join(FILE_NAME)).unwrap();
        assert!(text.contains("\"seconds_to_menu\": 12\n"), "{text}");
        assert_eq!(kit.map()["start"]["passed"], json!(["made-up chooser"]));
    }

    #[test]
    fn an_empty_play_label_is_stored_as_no_text() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 1));
        let mut answer = kit.explorer(&[]);
        answer.play = Some(PlayClaim { label: String::new(), session: "e002".into() });
        let report = kit.merge(&answer);
        let map = kit.map();
        assert!(report.play_label_filled);
        assert_eq!(map["play"]["label"], "[no text]");
        assert_eq!(map["play"]["script"], "scripts/play.txt");
        assert_eq!(map["play"]["effect"]["audio"], 1);
        assert_eq!(map["play"]["check"]["note"], "");
        assert_eq!(fs::read(kit.map_dir.join("scripts/play.txt")).unwrap(), kit.script("e002"));
    }

    #[test]
    fn a_second_claim_of_a_key_fills_the_missing_effect() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", START)
            .picture("e002", "a1", 100)
            .session("e003", play_log("00800", 2))
            .picture("e003", "b2", 200);
        let report = kit.merge(&kit.explorer(&[
            claim("Audio", "Made-up track", "e002"),
            shot(claim(" AUDIO ", "made-up   TRACK", "e003"), "b2"),
        ]));
        let map = kit.map();
        assert_eq!(report.choices_found, 1);
        let c = &map["choices"][0];
        assert_eq!(c["label"], "Made-up track");
        assert_eq!(c["effect"]["audio"], 2);
        assert_eq!(c["check"]["note"], "effect from session e003");
        assert_eq!(fs::read(kit.map_dir.join("scripts/c001.txt")).unwrap(), kit.script("e003"));
        // The picture is the second session's, at its own shot.
        assert_eq!(c["label_image"], "img/c001.png");
        let want = kit.scratch.0.join("want.png");
        let dir = kit.dir(FOLDER, "e003");
        let log = parse(&fs::read(dir.join("log.txt")).unwrap());
        assert!(label_image(&dir, &log, &want, Some("b2"), false).unwrap());
        assert_eq!(fs::read(kit.map_dir.join("img/c001.png")).unwrap(), fs::read(&want).unwrap());
    }

    #[test]
    fn a_second_claim_with_another_effect_is_a_quirk() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", play_log("00800", 2))
            .session("e003", play_log("00800", 3));
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up track", "e002"), claim("audio", "made-up track", "e003")]));
        let map = kit.map();
        assert_eq!(map["choices"].as_array().unwrap().len(), 1);
        assert_eq!(map["choices"][0]["effect"]["audio"], 2);
        assert_eq!(
            map["quirks"],
            json!(["c001 (Audio / Made-up track): another claim for this label gives 00800/3/none/off (session \
                    e003); the map keeps 00800/2/none/off"])
        );
    }

    #[test]
    fn a_second_claim_without_an_effect_is_a_quirk_with_its_reason() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 2));
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up track", "e002"), claim("Audio", "Made-up track", "e009")]));
        assert_eq!(
            kit.map()["quirks"],
            json!(["c001 (Audio / Made-up track): another claim for this label gave no effect (session e009): no \
                    session folder"])
        );
    }

    #[test]
    fn a_second_claim_with_the_same_effect_fills_a_missing_picture() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", play_log("00800", 2))
            .session("e003", play_log("00800", 2))
            .picture("e003", "a1", 50);
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up track", "e002"), claim("Audio", "Made-up track", "e003")]));
        let map = kit.map();
        assert_eq!(map["choices"][0]["label_image"], "img/c001.png");
        assert_eq!(fs::read(kit.map_dir.join("scripts/c001.txt")).unwrap(), kit.script("e002"));
        assert_eq!(map["quirks"], json!([]));
    }

    #[test]
    fn play_with_an_effect_is_not_overwritten() {
        let kit = Kit::new().session("e001", START).session("e002", play_log("00800", 1));
        let mut answer = kit.explorer(&[]);
        answer.play = Some(PlayClaim { label: "Play".into(), session: "e002".into() });
        kit.merge(&answer);
        let first = kit.map()["play"].clone();
        let kit = kit.session_in("explorer-2", "e005", play_log("00800", 5));
        answer.play = Some(PlayClaim { label: "Another play".into(), session: "e005".into() });
        merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-2").unwrap();
        let map = kit.map();
        assert_eq!(map["play"], first);
        assert_eq!(
            map["quirks"],
            json!(["play (Play): another claim for play gives 00800/5/none/off (session e005); the map keeps \
                    00800/1/none/off"])
        );
        assert_eq!(fs::read(kit.map_dir.join("scripts/play.txt")).unwrap(), kit.script("e002"));
    }

    #[test]
    fn the_next_id_follows_the_highest() {
        let kit = merged_once();
        let mut map = kit.map();
        map["choices"][0]["id"] = json!("c007");
        kit.put(&map);
        let kit = kit.session_in("explorer-2", "e003", play_log("00800", 3));
        let answer = kit.explorer(&[claim("Audio", "Made-up track two", "e003")]);
        merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-2").unwrap();
        let ids: Vec<Value> = kit.map()["choices"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect();
        assert_eq!(ids, [json!("c007"), json!("c008")]);
        assert!(kit.map_dir.join("scripts/c008.txt").is_file());
    }

    #[test]
    fn a_blocker_becomes_a_quirk() {
        let kit = Kit::new().session("e001", START);
        let mut answer = kit.explorer(&[]);
        answer.not_mapped = vec!["made-up page".into()];
        answer.quirks = vec!["made-up slowness".into()];
        answer.blocker = "  stuck at a made-up page \u{3000}".into();
        kit.merge(&answer);
        let map = kit.map();
        assert_eq!(map["not_mapped"], json!(["made-up page"]));
        assert_eq!(map["quirks"], json!(["made-up slowness", "explorer blocker: stuck at a made-up page"]));
    }

    #[test]
    fn differs_from_play_follows_the_two_effects() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", play_log("00800", 1))
            .session("e003", play_log("00800", 1))
            .session("e004", play_log("00800", 2))
            .session("e005", START);
        let mut answer = kit.explorer(&[
            claim("Audio", "Same as play", "e003"),
            claim("Audio", "Other", "e004"),
            claim("Audio", "None", "e005"),
        ]);
        answer.play = Some(PlayClaim { label: "Play".into(), session: "e002".into() });
        kit.merge(&answer);
        let map = kit.map();
        let differs: Vec<Value> =
            map["choices"].as_array().unwrap().iter().map(|c| c["differs_from_play"].clone()).collect();
        assert_eq!(differs, [json!(false), json!(true), json!(true)]);
    }

    #[test]
    fn the_label_shot_of_a_key_is_the_first_kept_claims() {
        let kit = Kit::new()
            .session("e001", START)
            .session("e002", START)
            .session("e003", START)
            .session("e004", play_log("00800", 2));
        fs::remove_file(kit.dir(FOLDER, "e002").join("script.txt")).unwrap();
        let report = kit.merge(&kit.explorer(&[
            shot(claim("Audio", "Made-up", "e002"), "b1"),
            shot(claim("audio", "MADE-UP", "e003"), "b2"),
            shot(claim("Audio", "Made-up", "e004"), "b3"),
        ]));
        assert_eq!(report.claims_dropped, 1);
        assert_eq!(report.label_shots, BTreeMap::from([(choice_key("Audio", "Made-up"), "b2".to_string())]));
    }

    #[test]
    fn a_map_folder_that_exists_is_not_made_again() {
        let kit = Kit::new();
        let before = kit.snapshot();
        let error = create_map(&kit.map_dir, "made-up-2", None, None, json!({})).unwrap_err();
        assert_eq!(error.0, "the map folder already exists");
        assert_eq!(kit.snapshot(), before);
    }

    #[test]
    fn a_failed_save_puts_the_old_files_back() {
        // c001 without an effect; a second claim fills it, so scripts/c001.txt is replaced and img/c001.png is new.
        let kit = Kit::new().session("e001", START).session("e002", START);
        kit.merge(&kit.explorer(&[claim("Audio", "Made-up", "e002")]));
        let kit = kit.session_in("explorer-2", "e003", play_log("00800", 2));
        write_png_new(&kit.dir("explorer-2", "e003").join("a1_half.png"), &frame(7)).unwrap();
        // A file where the picture folder must go makes the save fail after the old script was moved aside.
        fs::write(kit.map_dir.join("img"), "made-up\n").unwrap();
        let before = kit.snapshot();
        let answer = kit.explorer(&[claim("Audio", "Made-up", "e003")]);
        let error = merge_explorer(&kit.map_dir, &answer, &kit.sessions, "explorer-2").unwrap_err();
        assert!(error.0.starts_with("the map could not be saved"), "{}", error.0);
        assert_eq!(kit.snapshot(), before);
    }
}
