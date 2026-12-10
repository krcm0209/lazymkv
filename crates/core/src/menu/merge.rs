//! The decisions of the explorer merge on values (agent mode map builder, task 5): which claims of an explorer's
//! answer are dropped before the merge (E0), and what each kept claim does to the map (E1 to E6), with every note and
//! quirk in the trial's own words. The map is a `serde_json::Value` (MB-6); the files (sessions, scripts, pictures,
//! the save) are `lazymkv_tools::menu_build`'s. No I/O. The blind check's rules (task 6) are `settle.rs`'s; its
//! selection and guard are reachable here too.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::answer::{ChoiceClaim, ExplorerAnswer, StartClaim};
use super::log::NO_WAITED_PLAYLIST;
use super::text::{choice_key, label_problem};
use super::validate::py_effects_equal;
use super::write::{add_note, drop_notes};
use super::Effect;

pub use super::settle::{guard_roles, relevant, GuardLines, Selection};

/// The label a Play claim gets when its label is exactly empty (the trial's ruling R2-2; MB-4).
pub const NO_TEXT: &str = "[no text]";

/// The reasons a session gives no effect (the trial's own list). When an effect is filled in they no longer hold and
/// leave the note, together with any part starting `session log not trusted: `.
pub const NO_EFFECT: [&str; 12] = [
    "no final state",
    "playlist not started",
    "clips not virtual",
    "media clock not running",
    "audio state unknown",
    "subtitle state unknown",
    "registers disagree",
    "no session folder",
    "session log unreadable",
    "session path not allowed",
    "not explored",
    NO_WAITED_PLAYLIST,
];

/// The start of the note part of a session log that was not trusted (the trial's words).
pub const NOT_TRUSTED: &str = "session log not trusted: ";

const NULL: Value = Value::Null;

/// A value as Python's `'%s' %` writes it, for the parts of a quirk taken from the map (a string as it is; null as
/// `None`).
fn py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        other => other.to_string(),
    }
}

/// Python's truth of a JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// `value[key]`, or null when it is missing or `value` is not an object.
fn get<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}

/// `value[key]` unless it is null or missing.
fn present<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|v| !v.is_null())
}

/// Whether a section may be stored: no control character (Cc), line or paragraph separator (E0; a Rust string holds
/// no lone surrogate).
pub fn section_ok(section: &str) -> bool {
    !section.chars().any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
}

/// An effect as the map stores it; a missing audio or subtitle is null.
pub fn effect_value(effect: &Effect) -> Value {
    json!({
        "playlist": effect.playlist,
        "audio": effect.audio,
        "subtitle": effect.subtitle,
        "subtitle_shown": effect.subtitle_shown,
    })
}

/// The writer's comparison of two stored effects (`effects_equal` with Python's `==`); false unless both are objects.
pub fn effects_equal_values(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => py_effects_equal(a, b),
        _ => false,
    }
}

/// An effect as a quirk shows it: `playlist/audio/subtitle/on` or `off`, a null stream written `none`.
pub fn shown(effect: &Value) -> String {
    let stream = |key: &str| match get(effect, key) {
        Value::Null => "none".to_string(),
        other => py_str(other),
    };
    let on = if truthy(get(effect, "subtitle_shown")) { "on" } else { "off" };
    format!("{}/{}/{}/{on}", py_str(get(effect, "playlist")), stream("audio"), stream("subtitle"))
}

/// The id of a new choice: `c` and one more than the highest `c` and three digits among the map's choices, written
/// with at least three digits (so `c1000` after `c999`, which the format then refuses).
pub fn next_id(map: &Value) -> String {
    let highest = get(map, "choices")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("id").and_then(Value::as_str))
        .filter(|id| id.len() == 4 && id.starts_with('c') && id[1..].bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|id| id[1..].parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("c{:03}", highest + 1)
}

/// Appends `text` to the map's quirks unless it is already there.
pub fn add_quirk(map: &mut Value, text: &str) {
    if let Some(quirks) = map.get_mut("quirks").and_then(Value::as_array_mut) {
        if !quirks.iter().any(|q| q.as_str() == Some(text)) {
            quirks.push(Value::String(text.to_string()));
        }
    }
}

/// Takes the no-effect reasons (`NO_EFFECT`, and every part starting `session log not trusted: `) out of a check's
/// note: an effect was filled in.
pub fn drop_no_effect_reasons(check: &mut Value) {
    drop_notes(check, &NO_EFFECT);
    let note = get(check, "note").as_str().unwrap_or("").to_string();
    let kept: Vec<&str> = note.split("; ").filter(|p| !p.is_empty() && !p.starts_with(NOT_TRUSTED)).collect();
    if let Some(obj) = check.as_object_mut() {
        obj.insert("note".into(), Value::String(kept.join("; ")));
    }
}

/// What the files say of one claim, looked at before the merge (E0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// The claim's session folder is inside the sessions folder (by its real path) and is not that folder itself.
    pub inside: bool,
    /// The session's log gives an effect.
    pub has_effect: bool,
    /// The session's `script.txt` is inside the sessions folder and reads as a plain file within its limit.
    pub script_ok: bool,
}

/// The claims E0 keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The start claim is kept.
    pub start: bool,
    /// The kept Play claim's label (`NO_TEXT` for an empty one); `None` when Play is dropped or not claimed.
    pub play: Option<String>,
    /// An empty Play label was replaced by `NO_TEXT`.
    pub play_label_filled: bool,
    /// The indexes of the kept choice claims, in the answer's order.
    pub choices: Vec<usize>,
    /// How many claims were dropped: choices, plus one for Play and one for the start.
    pub dropped: usize,
}

/// E0, the trial's rules for the claims its merge would refuse, as it meets them on an empty map: the start is dropped
/// when its script cannot be read; Play when its session is not inside, its script cannot be read, or its label has a
/// problem (an empty label instead becomes `NO_TEXT`); a choice when its section holds a control or separator character
/// or its session is not inside, and, when its key is new among the choices kept so far, when its label has a problem
/// or its script cannot be read; a repeated key's claim only when it would fill a missing effect and its script cannot
/// be read. `play` and `choices` are what the files say of the answer's Play and choices, in order.
pub fn drop_refused(answer: &ExplorerAnswer, start_script_ok: bool, play: Option<&Seen>, choices: &[Seen]) -> Kept {
    let mut dropped = 0;
    if !start_script_ok {
        dropped += 1;
    }
    let (mut play_label, mut play_label_filled) = (None, false);
    if let Some(claim) = &answer.play {
        let empty = claim.label.is_empty();
        let ok = play.is_some_and(|s| s.inside && s.script_ok) && (empty || label_problem(&claim.label).is_none());
        if !ok {
            dropped += 1;
        } else if empty {
            play_label = Some(NO_TEXT.to_string());
            play_label_filled = true;
        } else {
            play_label = Some(claim.label.clone());
        }
    }
    let mut kept = Vec::new();
    let mut effects: HashMap<(String, String), bool> = HashMap::new();
    for (index, claim) in answer.choices.iter().enumerate() {
        let seen = choices.get(index).copied().unwrap_or(Seen { inside: false, has_effect: false, script_ok: false });
        let key = choice_key(&claim.section, &claim.label);
        let mut ok = section_ok(&claim.section) && seen.inside;
        if ok {
            match effects.get(&key) {
                None => {
                    ok = label_problem(&claim.label).is_none() && seen.script_ok;
                    if ok {
                        effects.insert(key, seen.has_effect);
                    }
                }
                Some(false) if seen.has_effect => {
                    ok = seen.script_ok;
                    if ok {
                        effects.insert(key, true);
                    }
                }
                Some(_) => {}
            }
        }
        if ok {
            kept.push(index);
        } else {
            dropped += 1;
        }
    }
    Kept { start: start_script_ok, play: play_label, play_label_filled, choices: kept, dropped }
}

/// The map's start has no script yet (E1).
pub fn start_open(map: &Value) -> bool {
    present(get(map, "start"), "script").is_none()
}

/// E1: the start, with its script stored at `script`, its passed items and its seconds as the answer spells them.
pub fn fill_start(map: &mut Value, start: &StartClaim, script: &str) {
    map["start"] = json!({
        "script": script,
        "passed": start.passed,
        "seconds_to_menu": start.seconds_to_menu.clone().map_or(Value::Null, Value::Number),
    });
}

/// The effect of the map's Play, unless it has none yet (E2).
pub fn play_effect(map: &Value) -> Option<&Value> {
    present(get(map, "play"), "effect")
}

/// E2 on a Play that has an effect: the quirk of a claim whose session (named `session`) gives another effect;
/// `None` when it gives none or the same.
pub fn play_quirk(map: &Value, effect: Option<&Value>, session: &str) -> Option<String> {
    let kept = play_effect(map)?;
    let effect = effect?;
    if effects_equal_values(effect, kept) {
        return None;
    }
    Some(format!(
        "play ({}): another claim for play gives {} (session {session}); the map keeps {}",
        py_str(get(get(map, "play"), "label")),
        shown(effect),
        shown(kept)
    ))
}

/// The check of a claim just merged at level `read`, its note the reason there is no effect (empty when there is one).
fn read_check(check: Map<String, Value>, reason: &str) -> Value {
    let mut check = check;
    for (key, value) in [
        ("label_reread", json!("not read")),
        ("level", json!("read")),
        ("replays", json!(0)),
        ("replays_equal", Value::Null),
        ("player", json!(false)),
        ("note", json!(reason)),
    ] {
        check.insert(key.to_string(), value);
    }
    Value::Object(check)
}

/// E2 on a Play without an effect: the label, the script stored at `script`, the effect or null, and a check at
/// `read` (the old check's other keys kept) whose note is the reason there is no effect.
pub fn fill_play(map: &mut Value, label: &str, script: &str, effect: Option<Value>, reason: &str) {
    let old = get(get(map, "play"), "check").as_object().cloned().unwrap_or_default();
    map["play"] = json!({
        "label": label,
        "script": script,
        "effect": effect,
        "check": read_check(old, reason),
    });
}

/// The key of each of the map's choices, to its index; a later choice of the same key wins.
pub fn choice_keys(map: &Value) -> HashMap<(String, String), usize> {
    let mut keys = HashMap::new();
    for (index, choice) in get(map, "choices").as_array().into_iter().flatten().enumerate() {
        if choice.is_object() {
            let text = |key: &str| get(choice, key).as_str().unwrap_or("").to_string();
            keys.insert(choice_key(&text("section"), &text("label")), index);
        }
    }
    keys
}

/// What a claim of a key the map already has does (E4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Known {
    /// The choice has no effect and the claim gives one: it fills it (`fill_effect`, then the claim's picture).
    FillEffect,
    /// The claim gives no effect or another one: this quirk, and nothing else changes.
    Quirk(String),
    /// The claim gives the same effect and the choice has no picture: the claim's picture fills it, if there is one.
    FillPicture,
    /// Nothing changes.
    Nothing,
}

/// E4 for the stored choice `old` and a claim whose session (named `session`) gives `effect`, or none for `reason`.
pub fn known_claim(old: &Value, effect: Option<&Value>, reason: &str, session: &str) -> Known {
    let head = || {
        format!("{} ({} / {})", py_str(get(old, "id")), py_str(get(old, "section")), py_str(get(old, "label")))
    };
    match (present(old, "effect"), effect) {
        (None, Some(_)) => Known::FillEffect,
        (Some(_), None) => Known::Quirk(format!(
            "{}: another claim for this label gave no effect (session {session}): {reason}",
            head()
        )),
        (Some(kept), Some(effect)) if !effects_equal_values(effect, kept) => Known::Quirk(format!(
            "{}: another claim for this label gives {} (session {session}); the map keeps {}",
            head(),
            shown(effect),
            shown(kept)
        )),
        (Some(_), Some(_)) if present(old, "label_image").is_none() => Known::FillPicture,
        _ => Known::Nothing,
    }
}

/// E4's fill of a missing effect: the effect, the script stored at `script`, the no-effect reasons taken out of the
/// note and `effect from session <session>` added. The caller sets the picture from the same session.
pub fn fill_effect(old: &mut Value, effect: Value, script: &str, session: &str) {
    old["effect"] = effect;
    old["script"] = json!(script);
    if let Some(check) = old.get_mut("check") {
        drop_no_effect_reasons(check);
        add_note(check, &format!("effect from session {session}"));
    }
}

/// E3: a new choice at `read`, with `differs_from_play` true (E5 recomputes it when both effects are objects) and the
/// reason there is no effect as its note.
pub fn new_choice(
    id: &str,
    claim: &ChoiceClaim,
    label_image: Option<&str>,
    script: &str,
    effect: Option<Value>,
    reason: &str,
) -> Value {
    json!({
        "id": id,
        "section": claim.section,
        "label": claim.label,
        "label_image": label_image,
        "kind": claim.kind.word(),
        "surface": claim.surface.word(),
        "script": script,
        "applies": claim.applies.word(),
        "effect": effect,
        "differs_from_play": true,
        "check": read_check(Map::new(), reason),
    })
}

/// Python's `str.strip()`: white space and the separators U+001C to U+001F off both ends.
fn py_strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

/// Appends each of `items` to the list at `map[key]` unless it is already there.
fn append_new(map: &mut Value, key: &str, items: &[String]) {
    if let Some(list) = map.get_mut(key).and_then(Value::as_array_mut) {
        for item in items {
            if !list.iter().any(|v| v.as_str() == Some(item.as_str())) {
                list.push(Value::String(item.clone()));
            }
        }
    }
}

/// E5 and E6: `differs_from_play` recomputed for every choice whose effect is an object when Play's is one too; the
/// answer's `not_mapped` and `quirks` appended (each once); a blocker that is not blank added as the quirk
/// `explorer blocker: <blocker, trimmed>`.
pub fn finish(map: &mut Value, answer: &ExplorerAnswer) {
    let play = play_effect(map).filter(|e| e.is_object()).cloned();
    if let (Some(play), Some(choices)) = (play, map.get_mut("choices").and_then(Value::as_array_mut)) {
        for choice in choices.iter_mut().filter(|c| c.is_object()) {
            if get(choice, "effect").is_object() {
                let differs = !effects_equal_values(&choice["effect"], &play);
                choice["differs_from_play"] = Value::Bool(differs);
            }
        }
    }
    append_new(map, "not_mapped", &answer.not_mapped);
    append_new(map, "quirks", &answer.quirks);
    let blocker = py_strip(&answer.blocker);
    if !blocker.is_empty() {
        add_quirk(map, &format!("explorer blocker: {blocker}"));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::menu::answer::{ChoiceClaim, ExplorerAnswer, PlayClaim, StartClaim};
    use crate::menu::write::new_map;
    use crate::menu::{Applies, Kind, Surface};

    fn effect(audio: Option<i64>, subtitle: Option<i64>, shown: bool) -> Value {
        json!({"playlist": "00800", "audio": audio, "subtitle": subtitle, "subtitle_shown": shown})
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

    fn answer(play: Option<&str>, choices: Vec<ChoiceClaim>) -> ExplorerAnswer {
        ExplorerAnswer {
            start: StartClaim { session: "e001".into(), passed: vec![], seconds_to_menu: None },
            play: play.map(|label| PlayClaim { label: label.into(), session: "e002".into() }),
            choices,
            not_mapped: vec![],
            quirks: vec![],
            blocker: String::new(),
        }
    }

    const GOOD: Seen = Seen { inside: true, has_effect: true, script_ok: true };

    fn empty() -> Value {
        new_map("made-up-1", None, None, None, json!({}))
    }

    #[test]
    fn an_effect_is_shown_as_its_four_parts() {
        assert_eq!(shown(&effect(Some(2), None, false)), "00800/2/none/off");
        assert_eq!(shown(&effect(None, Some(3), true)), "00800/none/3/on");
    }

    #[test]
    fn the_next_id_is_one_above_the_highest_c_and_three_digits() {
        let mut map = empty();
        assert_eq!(next_id(&map), "c001");
        map["choices"] = json!([{"id": "c007"}, {"id": "c002"}, {"id": "x999"}, {"id": "c12"}, {"id": 5}]);
        assert_eq!(next_id(&map), "c008");
        map["choices"] = json!([{"id": "c999"}]);
        assert_eq!(next_id(&map), "c1000");
    }

    #[test]
    fn a_section_with_a_control_or_a_separator_is_refused() {
        assert!(section_ok("Setup > Audio"));
        assert!(section_ok(""));
        for bad in ["a\tb", "a\u{2028}b", "a\u{2029}b", "a\u{85}b"] {
            assert!(!section_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_no_effect_reasons_leave_the_note_and_the_rest_stays() {
        let mut check = json!({"note": "no final state; made-up note; session log not trusted: too large; \
                                        the awaited playlist did not start and no other did; not explored"});
        drop_no_effect_reasons(&mut check);
        assert_eq!(check["note"], "made-up note");
    }

    #[test]
    fn a_quirk_is_added_once() {
        let mut map = empty();
        add_quirk(&mut map, "made-up quirk");
        add_quirk(&mut map, "made-up quirk");
        assert_eq!(map["quirks"], json!(["made-up quirk"]));
    }

    #[test]
    fn an_empty_play_label_becomes_no_text_and_a_bad_one_drops_play() {
        let kept = drop_refused(&answer(Some(""), vec![]), true, Some(&GOOD), &[]);
        assert_eq!((kept.play.as_deref(), kept.play_label_filled, kept.dropped), (Some(NO_TEXT), true, 0));
        let kept = drop_refused(&answer(Some("a\u{2028}b"), vec![]), true, Some(&GOOD), &[]);
        assert_eq!((kept.play, kept.play_label_filled, kept.dropped), (None, false, 1));
        let outside = Seen { inside: false, ..GOOD };
        assert_eq!(drop_refused(&answer(Some("Play"), vec![]), true, Some(&outside), &[]).dropped, 1);
        let no_script = Seen { script_ok: false, ..GOOD };
        assert_eq!(drop_refused(&answer(Some("Play"), vec![]), true, Some(&no_script), &[]).dropped, 1);
    }

    #[test]
    fn a_start_whose_script_cannot_be_read_is_dropped() {
        let kept = drop_refused(&answer(None, vec![]), false, None, &[]);
        assert_eq!((kept.start, kept.dropped), (false, 1));
        assert!(drop_refused(&answer(None, vec![]), true, None, &[]).start);
    }

    #[test]
    fn choices_are_dropped_by_the_references_rules() {
        let none = Seen { has_effect: false, ..GOOD };
        let none_no_script = Seen { has_effect: false, script_ok: false, ..GOOD };
        let no_script = Seen { script_ok: false, ..GOOD };
        let outside = Seen { inside: false, ..GOOD };
        let choices = vec![
            claim("Audio", "One", "e003"),       // 0 new, no effect: kept
            claim("audio", " ONE ", "e004"),     // 1 repeat, fills the effect, no script: dropped
            claim("Audio", "One", "e005"),       // 2 repeat, still no effect, no script: kept
            claim("Audio", "One", "e006"),       // 3 repeat, fills the effect: kept
            claim("Audio", "One", "e007"),       // 4 repeat after an effect, no script: kept
            claim("Audio", "Two", "e008"),       // 5 new, no script: dropped
            claim("Audio", "Two", "e009"),       // 6 new again (5 was dropped): kept
            claim("Audio", "", "e010"),          // 7 new, empty label: dropped
            claim("A\tB", "Three", "e011"),      // 8 control in the section: dropped
            claim("Audio", "Four", "e012"),      // 9 outside: dropped
        ];
        let seen = [GOOD, GOOD, GOOD, GOOD, GOOD, GOOD, GOOD, GOOD, GOOD, GOOD];
        let mut seen = seen.to_vec();
        seen[0] = none;
        seen[1] = no_script;
        seen[2] = none_no_script;
        seen[4] = no_script;
        seen[5] = no_script;
        seen[9] = outside;
        let kept = drop_refused(&answer(None, choices), true, None, &seen);
        assert_eq!(kept.choices, [0, 2, 3, 4, 6]);
        assert_eq!(kept.dropped, 5);
    }

    #[test]
    fn a_new_choice_is_at_read_with_its_reason_as_note() {
        let made_up = claim("Audio", "Made-up", "e003");
        let entry = new_choice("c004", &made_up, None, "scripts/c004.txt", None, "no final state");
        assert_eq!(
            entry,
            json!({"id": "c004", "section": "Audio", "label": "Made-up", "label_image": null, "kind": "audio",
                   "surface": "main", "script": "scripts/c004.txt", "applies": "at-play", "effect": null,
                   "differs_from_play": true,
                   "check": {"label_reread": "not read", "level": "read", "replays": 0, "replays_equal": null,
                             "player": false, "note": "no final state"}})
        );
    }

    #[test]
    fn each_known_claim_sentence_is_the_references() {
        let old = json!({"id": "c002", "section": "Audio", "label": "Made-up", "effect": effect(Some(2), None, false),
                         "label_image": null});
        let other = effect(Some(3), Some(4), true);
        assert_eq!(
            known_claim(&old, Some(&other), "", "e009"),
            Known::Quirk(
                "c002 (Audio / Made-up): another claim for this label gives 00800/3/4/on (session e009); the map \
                 keeps 00800/2/none/off"
                    .into()
            )
        );
        assert_eq!(
            known_claim(&old, None, "no session folder", "e009"),
            Known::Quirk(
                "c002 (Audio / Made-up): another claim for this label gave no effect (session e009): no session folder"
                    .into()
            )
        );
        assert_eq!(known_claim(&old, Some(&effect(Some(2), Some(9), false)), "", "e009"), Known::FillPicture);
        let pictured = json!({"id": "c002", "effect": effect(Some(2), None, false), "label_image": "img/c002.png"});
        assert_eq!(known_claim(&pictured, Some(&effect(Some(2), None, false)), "", "e009"), Known::Nothing);
        let open = json!({"id": "c002", "effect": null});
        assert_eq!(known_claim(&open, Some(&other), "", "e009"), Known::FillEffect);
        assert_eq!(known_claim(&open, None, "no final state", "e009"), Known::Nothing);
    }

    #[test]
    fn filling_an_effect_replaces_the_no_effect_note() {
        let mut old = json!({"id": "c002", "script": "scripts/c002.txt", "effect": null,
                             "check": {"note": "made-up; session log not trusted: not a plain file; no final state"}});
        fill_effect(&mut old, effect(Some(2), None, false), "scripts/c002.txt", "e009");
        assert_eq!(old["check"]["note"], "made-up; effect from session e009");
        assert_eq!(old["effect"]["audio"], 2);
    }

    #[test]
    fn the_play_sentence_is_the_references() {
        let mut map = empty();
        map["play"]["label"] = json!("Play");
        map["play"]["effect"] = effect(Some(1), None, false);
        assert_eq!(play_quirk(&map, Some(&effect(Some(1), Some(5), false)), "e002"), None);
        assert_eq!(play_quirk(&map, None, "e002"), None);
        assert_eq!(
            play_quirk(&map, Some(&effect(Some(5), None, false)), "e002").as_deref(),
            Some("play (Play): another claim for play gives 00800/5/none/off (session e002); the map keeps \
                  00800/1/none/off")
        );
    }

    #[test]
    fn filling_play_sets_a_read_check_with_the_reason() {
        let mut map = empty();
        assert!(play_effect(&map).is_none());
        fill_play(&mut map, "Play", "scripts/play.txt", None, "no final state");
        assert_eq!(map["play"]["check"]["note"], "no final state");
        assert_eq!(map["play"]["script"], "scripts/play.txt");
        assert_eq!(map["play"]["check"]["level"], "read");
    }

    #[test]
    fn the_lists_take_new_items_once_and_differs_from_play_is_recomputed() {
        let mut map = empty();
        map["play"]["effect"] = effect(Some(1), None, false);
        map["not_mapped"] = json!(["made-up item"]);
        map["choices"] = json!([{"effect": effect(Some(1), Some(3), false), "differs_from_play": true},
                                {"effect": effect(Some(2), None, false), "differs_from_play": false},
                                {"effect": null, "differs_from_play": true}]);
        let mut a = answer(None, vec![]);
        a.not_mapped = vec!["made-up item".into(), "another".into()];
        a.quirks = vec!["slow".into(), "slow".into()];
        a.blocker = " \u{3000}stuck at a made-up page  ".into();
        finish(&mut map, &a);
        assert_eq!(map["not_mapped"], json!(["made-up item", "another"]));
        assert_eq!(map["quirks"], json!(["slow", "explorer blocker: stuck at a made-up page"]));
        let differs: Vec<&Value> = map["choices"].as_array().unwrap().iter().map(|c| &c["differs_from_play"]).collect();
        assert_eq!(differs, [&json!(false), &json!(true), &json!(true)]);
    }
}
