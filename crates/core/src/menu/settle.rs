//! The blind check's rules on values (agent mode map builder, task 6): which choices a map's blind check is about
//! (`relevant`, the trial's AT-9), the role words text recognition found (`guard_roles`, AT-10), and what a check
//! settles for a choice at level `read`: conditions 4 to 7 of the trial's blind check, the split, the clash, and the
//! notes a passed or failed check writes, in the trial's own words. Conditions 1 to 3 need the session folder and are
//! `lazymkv_tools::menu_build`'s; the words of their failures are here. The role words are the trial's own (the
//! commentary and audio description words of `docs/menu-maps/format.md`, without the programme role), matched as
//! Python's `re` matches them; `role::audio_roles_in` is not used, as its word edges differ (see `roles_in`). The map
//! is a `serde_json::Value` (MB-6). No I/O.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Value};

use super::answer::{CheckRow, Highlights, Printed, ReadingRow};
use super::merge::shown;
use super::role::{role_text, AudioRole};
use super::text::{agree, collapsed, label_problem, normalise, py_repr};
use super::write::{add_note, drop_notes};

/// The kind of a failed condition 1 (the trial's own word).
pub const OTHER_SCRIPT: &str = "another script";
/// The kind of a check session without an effect.
pub const NO_EFFECT: &str = "no effect";
/// The kind of a check session whose effect is not the map's.
pub const OTHER_EFFECT: &str = "another effect";
/// The kind of a check without a label picture.
pub const NO_PICTURE: &str = "no label picture";
/// The kind of a check that saw no highlight or several.
pub const HIGHLIGHTS: &str = "not one highlight";
/// The kind of a check that saw no printed text.
pub const PRINTED: &str = "no printed text";
/// The kind of a label read differently, with no third reading.
pub const LABEL_DIFFERS: &str = "label read differently";
/// The kind of a third reading that settles nothing.
pub const THIRD_DIFFERS: &str = "third reading differs";
/// The kind of a new label another choice of the section has or would get.
pub const CLASH: &str = "label clash";
/// The kind of a heading read differently when the role comes from the heading.
pub const HEADING_DIFFERS: &str = "heading read differently";
/// The kind of a role word text recognition did not find.
pub const NOT_FOUND: &str = "role word not found";
/// The kind of an entry above level `read`, left as it is.
pub const ALREADY_CHECKED: &str = "already checked";
/// The kind of an entry at level `replayed`, left as it is.
pub const ALREADY_REPLAYED: &str = "already replayed";

/// The most characters (code points) a settled label may have.
pub const LABEL_LIMIT: usize = 200;
/// The note of a check session that ran another script than the map's.
pub const OTHER_SCRIPT_NOTE: &str = "the check's session ran another script";
/// The note of a check without a label picture.
pub const NO_PICTURE_NOTE: &str = "no label picture from the check";
/// The note of a role word text recognition did not find.
pub const GUARD_NOTE: &str = "text recognition did not find the role word";
/// The note of a label settled by the split (the trial's rulings R2-1, R2-5, R2-6).
pub const SPLIT_NOTE: &str = "label settled by the heading read over the highlight";
/// The note of a passed blind check.
pub const CHECKED_NOTE: &str = "checked blind";
/// The readings (after `normalise`) that make a split (the trial's ruling R2-5).
pub const SPLIT_WORDS: [&str; 1] = ["on"];

/// The note parts of a failed check, exactly.
const FAILED: [&str; 4] = [OTHER_SCRIPT_NOTE, NO_PICTURE_NOTE, CLASH, GUARD_NOTE];
/// The note parts of a failed check, by their start.
const FAILED_START: [&str; 7] = [
    "check: ",
    "check gives ",
    "highlights: ",
    "printed: ",
    "label read as ",
    "third reading differs: ",
    "heading read as ",
];

/// The id the trial gives Play among the checks.
pub const PLAY: &str = "play";

/// Python's `str.isspace()`: Unicode white space plus the four separators U+001C to U+001F.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's `\w` on a `str`: a letter or a number (Python's `isalnum`, general categories L and N) or `_`.
static PY_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}_]$").expect("a fixed pattern"));

fn py_word(c: char) -> bool {
    PY_WORD.is_match(c.encode_utf8(&mut [0; 4]))
}

/// True when the lower-cased `hay` holds `word`; with `edges` only where neither neighbour is a word character.
fn holds(hay: &str, word: &str, edges: bool) -> bool {
    hay.match_indices(word).any(|(at, found)| {
        !edges
            || (!hay[..at].chars().next_back().is_some_and(py_word)
                && !hay[at + found.len()..].chars().next().is_some_and(py_word))
    })
}

/// The roles (commentary, audio description) whose words the lower-cased `text` holds: the trial's `roles_in`. The
/// words that count only at word edges (`described`, `dvs`, `ad`) use Python's word characters (letters, numbers,
/// `_`), where `role::audio_roles_in` uses Rust's alphanumerics, which also take for example a circled letter or a
/// vowel sign; and the programme role is not one of them.
pub fn roles_in(text: &str) -> BTreeSet<AudioRole> {
    let hay = text.to_lowercase();
    let mut roles = BTreeSet::new();
    if holds(&hay, "commentar", false) {
        roles.insert(AudioRole::Commentary);
    }
    let anywhere = ["audio descri", "audio-descri", "descriptive", "visually impaired", "visually-impaired"];
    if anywhere.iter().any(|w| holds(&hay, w, false)) || ["described", "dvs", "ad"].iter().any(|w| holds(&hay, w, true))
    {
        roles.insert(AudioRole::AudioDescription);
    }
    roles
}

/// The innermost heading of a section: the text after its last " > ", trimmed.
pub fn innermost(section: &str) -> &str {
    section.rsplit(" > ").next().unwrap_or("").trim_matches(is_space)
}

/// The roles the innermost heading brings that the label alone does not.
pub fn from_heading(section: &str, label: &str) -> BTreeSet<AudioRole> {
    let alone = roles_in(label);
    roles_in(&role_text(section, label)).into_iter().filter(|r| !alone.contains(r)).collect()
}

/// Whether `s` may be a settled label: 1 to `LABEL_LIMIT` characters, none a control character or a line or paragraph
/// separator.
pub fn good_label(s: &str) -> bool {
    label_problem(s).is_none() && s.chars().count() <= LABEL_LIMIT
}

/// A reading as a note shows it: white space collapsed, and when that could not be a label (and is not empty), as
/// Python's `repr` writes it without its quotes.
pub fn plain(s: &str) -> String {
    let s = collapsed(s);
    if s.is_empty() || good_label(&s) {
        return s;
    }
    let quoted = py_repr(&s);
    quoted[1..quoted.len() - 1].to_string()
}

/// What a blind check is about (AT-9): Play first, when it has a script and an effect; then, in map order, every
/// audio choice whose audio number is one of `numbers`. Def: AT-9, MB-12.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// "play" (when Play has a script and an effect) and the ids of the audio choices of `numbers`, in map order.
    pub ids: Vec<String>,
    /// The audio numbers, ascending, of audio choices whose role text holds a role word.
    pub numbers: Vec<i64>,
    /// Audio choices whose role text holds a role word and that have no audio number, in map order.
    pub unplaced: Vec<String>,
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

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The choices a blind check confirms (the trial's `relevant`): see `Selection`. The role text of a choice is
/// `role_text(section, label)` and its roles are `roles_in`'s. Def: AT-9.
pub fn relevant(map: &Value) -> Selection {
    let audio: Vec<&Value> = map
        .get("choices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c.get("kind").and_then(Value::as_str) == Some("audio"))
        .collect();
    let number = |c: &Value| c.get("effect").and_then(|e| e.get("audio")).and_then(Value::as_i64);
    let has_role = |c: &Value| !roles_in(&role_text(text_of(c, "section"), text_of(c, "label"))).is_empty();
    let id = |c: &Value| text_of(c, "id").to_string();
    let numbers: Vec<i64> =
        audio.iter().filter(|c| has_role(c)).filter_map(|c| number(c)).collect::<BTreeSet<_>>().into_iter().collect();
    let mut ids = Vec::new();
    if let Some(play) = map.get("play").filter(|p| p.is_object()) {
        if play.get("script").is_some_and(truthy) && play.get("effect").is_some_and(truthy) {
            ids.push(PLAY.to_string());
        }
    }
    ids.extend(audio.iter().filter(|c| number(c).is_some_and(|n| numbers.contains(&n))).map(|c| id(c)));
    let unplaced = audio.iter().filter(|c| number(c).is_none() && has_role(c)).map(|c| id(c)).collect();
    Selection { ids, numbers, unplaced }
}

/// The lines text recognition read from one label frame: in plain grey, and in inverted grey when that was read.
/// Def: AT-10.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardLines {
    /// The lines of the plain grey reading.
    pub luma: Vec<String>,
    /// The lines of the inverted reading, when it was made.
    pub inverted: Option<Vec<String>>,
}

/// The roles text recognition found on a frame (the trial's `guard.read_roles`): the union of `roles_in` of each line
/// of the plain reading when that union holds any role; otherwise that of the inverted reading, when there is one;
/// otherwise none. In the enum's order. Def: AT-10.
pub fn guard_roles(lines: &GuardLines) -> Vec<AudioRole> {
    let union = |lines: &[String]| lines.iter().flat_map(|l| roles_in(l)).collect::<BTreeSet<_>>();
    let plain = union(&lines.luma);
    let found = if plain.is_empty() { lines.inverted.as_deref().map(union).unwrap_or_default() } else { plain };
    found.into_iter().collect()
}

/// The map's entry a check can name: Play (when it is an object) for `play`, otherwise the choice with that id.
pub fn entry_by_id<'a>(map: &'a Value, id: &str) -> Option<&'a Value> {
    if id == PLAY {
        return map.get(PLAY).filter(|p| p.is_object());
    }
    choices(map).filter(|c| c.get("id").and_then(Value::as_str) == Some(id)).last()
}

/// The map's entry `id`, to change (see `entry`).
pub fn entry_by_id_mut<'a>(map: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    if id == PLAY {
        return map.get_mut(PLAY).filter(|p| p.is_object());
    }
    map.get_mut("choices")?
        .as_array_mut()?
        .iter_mut()
        .filter(|c| c.get("id").and_then(Value::as_str) == Some(id))
        .last()
}

fn choices(map: &Value) -> impl Iterator<Item = &Value> {
    map.get("choices").and_then(Value::as_array).into_iter().flatten().filter(|c| c.is_object())
}

/// The ids for which `wanted` holds, in the trial's order: Play first, then the choices in map order.
pub fn ordered(map: &Value, wanted: impl Fn(&str) -> bool) -> Vec<String> {
    let ids = std::iter::once(PLAY).chain(choices(map).filter_map(|c| c.get("id").and_then(Value::as_str)));
    ids.filter(|id| wanted(id)).map(str::to_string).collect()
}

/// Whether the entry's check is at level `read`.
pub fn is_read(entry: &Value) -> bool {
    entry.get("check").and_then(|c| c.get("level")).and_then(Value::as_str) == Some("read")
}

/// The kind word of an entry above `read` that a check leaves as it is: `already checked` or `already replayed`
/// (the only other levels a map that validates has); `None` for any other.
pub fn already(entry: &Value) -> Option<&'static str> {
    match entry.get("check").and_then(|c| c.get("level")).and_then(Value::as_str) {
        Some("checked") => Some(ALREADY_CHECKED),
        Some("replayed") => Some(ALREADY_REPLAYED),
        _ => None,
    }
}

/// Why a check keeps its entry at `read`: the kind word and the note parts to add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The trial's kind word (one of the constants above).
    pub kind: &'static str,
    /// The note parts, in the order they are added.
    pub notes: Vec<String>,
}

fn failure(kind: &'static str, notes: Vec<String>) -> Failure {
    Failure { kind, notes }
}

/// Condition 1 failed: the session's `script.txt` is missing, unreadable or not the map's script byte for byte.
pub fn other_script() -> Failure {
    failure(OTHER_SCRIPT, vec![OTHER_SCRIPT_NOTE.to_string()])
}

/// Condition 2 failed: the session gives no effect, for `reason`.
pub fn no_effect(reason: &str) -> Failure {
    failure(NO_EFFECT, vec![format!("check: {reason}")])
}

/// Condition 2 failed: the session gives `effect` (as the map stores one), not the map's.
pub fn other_effect(effect: &Value) -> Failure {
    failure(OTHER_EFFECT, vec![format!("check gives {}", shown(effect))])
}

/// Condition 3 failed: no label picture could be made from the session.
pub fn no_picture() -> Failure {
    failure(NO_PICTURE, vec![NO_PICTURE_NOTE.to_string()])
}

/// What a check settles for a choice that passes conditions 4 to 6.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    /// The settled label: the map's, or the checker's reading (white space collapsed) when `new`.
    pub label: String,
    /// The label is the checker's reading and replaces the map's.
    pub new: bool,
    /// The roles of the settled role text (condition 7 needs each among the guard's).
    pub roles: BTreeSet<AudioRole>,
    /// For a split, the checker's reading with white space collapsed (the new `label_reread`).
    pub split_reading: Option<String>,
}

fn highlights_word(h: Highlights) -> &'static str {
    match h {
        Highlights::One => "one",
        Highlights::None => "none",
        Highlights::Several => "several",
    }
}

fn printed_word(p: Printed) -> &'static str {
    match p {
        Printed::Text => "text",
        Printed::Icon => "icon",
        Printed::None => "none",
    }
}

fn is_split_word(reading: &str) -> bool {
    SPLIT_WORDS.contains(&normalise(reading).as_str())
}

/// A split candidate (the trial's rulings R2-1, R2-5): the checker's reading does not agree with the label, is a
/// split word that could be a label, and the checker's heading agrees with the label.
fn split_candidate(label: &str, row: &CheckRow) -> bool {
    !agree(&row.reading, label)
        && is_split_word(&row.reading)
        && good_label(&collapsed(&row.reading))
        && agree(&row.heading, label)
}

/// The split (ruling R2-6): a candidate whose third reading saw printed text, read a split word that agrees with the
/// checker's reading, under a heading that agrees with the label.
fn is_split(label: &str, row: &CheckRow, third: Option<&ReadingRow>) -> bool {
    split_candidate(label, row)
        && third.is_some_and(|t| {
            t.printed == Printed::Text
                && is_split_word(&t.reading)
                && agree(&t.reading, &row.reading)
                && agree(&t.heading, label)
        })
}

/// Condition 5 without the clash: the settled label and whether it is new, or the failure.
fn label_settles(label: &str, row: &CheckRow, third: Option<&ReadingRow>) -> Result<(String, bool), Failure> {
    if agree(&row.reading, label) || is_split(label, row, third) {
        return Ok((label.to_string(), false));
    }
    let read_as = format!("label read as {}", py_repr(&collapsed(&row.reading)));
    let Some(third) = third else {
        return Err(failure(LABEL_DIFFERS, vec![read_as]));
    };
    let text = third.printed == Printed::Text;
    if text && agree(&third.reading, label) {
        return Ok((label.to_string(), false));
    }
    let new = collapsed(&row.reading);
    if text && agree(&third.reading, &row.reading) && good_label(&new) {
        return Ok((new, true));
    }
    Err(failure(THIRD_DIFFERS, vec![read_as, format!("third reading differs: {}", plain(&third.reading))]))
}

/// A choice's identity for the clash: section and label, each `normalise`d.
fn clash_key(section: &str, label: &str) -> (String, String) {
    (normalise(section), normalise(label))
}

/// Conditions 4 to 6 and the settled role text's roles, for each id of `rows` (the checker's rows of choices, never
/// Play) whose entry is at `read`, in map order. A new label clashes when another choice of the map has its key now
/// or would get it from another new label of these rows (both count, so the outcome does not depend on what else
/// passes). Needs no session and changes nothing. Def: the trial's `_settle`.
pub fn settle(
    map: &Value,
    rows: &BTreeMap<String, CheckRow>,
    thirds: &BTreeMap<String, ReadingRow>,
) -> Vec<(String, Result<Settled, Failure>)> {
    let mut plans: Vec<(String, Result<(String, bool), Failure>)> = Vec::new();
    for id in ordered(map, |id| id != PLAY && rows.contains_key(id)) {
        let Some(entry) = entry_by_id(map, &id).filter(|e| is_read(e)) else { continue };
        let row = &rows[&id];
        let plan = if row.highlights != Highlights::One {
            Err(failure(HIGHLIGHTS, vec![format!("highlights: {}", plain(highlights_word(row.highlights)))]))
        } else if row.printed != Printed::Text {
            Err(failure(PRINTED, vec![format!("printed: {}", plain(printed_word(row.printed)))]))
        } else {
            label_settles(text_of(entry, "label"), row, thirds.get(&id))
        };
        plans.push((id, plan));
    }
    let mut taken: Vec<(Option<&str>, Vec<(String, String)>)> = Vec::new();
    for c in choices(map) {
        let id = c.get("id").and_then(Value::as_str);
        let section = text_of(c, "section");
        let mut keys = vec![clash_key(section, text_of(c, "label"))];
        if let Some((_, Ok((label, true)))) = plans.iter().find(|(p, _)| Some(p.as_str()) == id) {
            keys.push(clash_key(section, label));
        }
        taken.push((id, keys));
    }
    let mut out = Vec::new();
    for (id, plan) in plans {
        let (label, new) = match plan {
            Err(f) => {
                out.push((id, Err(f)));
                continue;
            }
            Ok(settled) => settled,
        };
        let entry = entry_by_id(map, &id).expect("a planned id is the map's");
        let section = text_of(entry, "section");
        let mine = clash_key(section, &label);
        if new && taken.iter().any(|(other, keys)| *other != Some(id.as_str()) && keys.contains(&mine)) {
            out.push((id, Err(failure(CLASH, vec![CLASH.to_string()]))));
            continue;
        }
        let row = &rows[&id];
        let split = is_split(text_of(entry, "label"), row, thirds.get(&id));
        let third = if split { None } else { thirds.get(&id) };
        let heading = innermost(section);
        if !from_heading(section, &label).is_empty()
            && !(agree(&row.heading, heading) || third.is_some_and(|t| agree(&t.heading, heading)))
        {
            let note = format!("heading read as {}", py_repr(&collapsed(&row.heading)));
            out.push((id, Err(failure(HEADING_DIFFERS, vec![note]))));
            continue;
        }
        let roles = roles_in(&role_text(section, &label));
        let split_reading = split.then(|| collapsed(&row.reading));
        out.push((id, Ok(Settled { label, new, roles, split_reading })));
    }
    out
}

/// The ids of `rows` (never Play), in map order, that a third reading can settle: a choice at `read` with one
/// highlight and printed text whose reading does not agree with its label, or whose role comes from its heading and
/// whose heading reading does not agree with the section's innermost heading (a split candidate among them).
/// Def: the trial's `disputed`.
pub fn disputed_ids(map: &Value, rows: &BTreeMap<String, CheckRow>) -> Vec<String> {
    let mut out = Vec::new();
    for id in ordered(map, |id| id != PLAY && rows.contains_key(id)) {
        let Some(entry) = entry_by_id(map, &id).filter(|e| is_read(e)) else { continue };
        let row = &rows[&id];
        if row.highlights != Highlights::One || row.printed != Printed::Text {
            continue;
        }
        let (section, label) = (text_of(entry, "section"), text_of(entry, "label"));
        if !agree(&row.reading, label)
            || (!from_heading(section, label).is_empty() && !agree(&row.heading, innermost(section)))
        {
            out.push(id);
        }
    }
    out
}

/// Condition 7: a failure unless every role of the settled role text is among `found` (the guard's roles for the id;
/// none when there is no guard entry).
pub fn guard_failure(settled: &Settled, found: Option<&[AudioRole]>) -> Option<Failure> {
    let found = found.unwrap_or(&[]);
    (!settled.roles.iter().all(|r| found.contains(r))).then(|| failure(NOT_FOUND, vec![GUARD_NOTE.to_string()]))
}

/// Takes the parts a failed check writes out of the check's note (and any empty part), so the note holds only the
/// last check's reason.
fn drop_failed(check: &mut Value) {
    let note = text_of(check, "note").to_string();
    let kept: Vec<&str> = note
        .split("; ")
        .filter(|p| !p.is_empty() && !FAILED.contains(p) && !FAILED_START.iter().any(|s| p.starts_with(s)))
        .collect();
    if let Some(obj) = check.as_object_mut() {
        obj.insert("note".into(), Value::String(kept.join("; ")));
    }
}

/// A failed check of `entry`: the earlier failure notes are taken out and `failure`'s notes added; nothing else
/// changes.
pub fn keep(entry: &mut Value, failure: &Failure) {
    if let Some(check) = entry.get_mut("check") {
        drop_failed(check);
        for note in &failure.notes {
            add_note(check, note);
        }
    }
}

/// A passed check of `entry`: the earlier failure notes are taken out; the label picture becomes `image` (a choice's;
/// Play has none) and the notes that it is missing or unverified go; a new label replaces the old with the note
/// `label was <old as JSON>`; the level becomes `checked` and `label_reread` `same`, or for a split the checker's
/// reading with the split's note; then `checked blind` is added. `settled` is `None` for Play.
pub fn pass(entry: &mut Value, image: Option<&str>, settled: Option<&Settled>) {
    if let Some(check) = entry.get_mut("check") {
        drop_failed(check);
    }
    if let Some(image) = image {
        entry["label_image"] = json!(image);
        if let Some(check) = entry.get_mut("check") {
            drop_notes(check, &["label image unverified", "no label image"]);
        }
    }
    if let Some(settled) = settled.filter(|s| s.new) {
        let old = entry.get("label").cloned().unwrap_or(Value::Null);
        entry["label"] = json!(settled.label);
        let was = serde_json::to_string(&old).expect("a JSON value is always JSON");
        if let Some(check) = entry.get_mut("check") {
            add_note(check, &format!("label was {was}"));
        }
    }
    let Some(check) = entry.get_mut("check") else { return };
    check["level"] = json!("checked");
    check["label_reread"] = json!("same");
    if let Some(reading) = settled.and_then(|s| s.split_reading.as_ref()) {
        check["label_reread"] = json!(reading);
        add_note(check, SPLIT_NOTE);
    }
    add_note(check, CHECKED_NOTE);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{json, Value};

    use super::*;
    use crate::menu::answer::{CheckRow, Highlights, Printed, ReadingRow};
    use crate::menu::AudioRole::{AudioDescription, Commentary};

    fn choice(id: &str, section: &str, label: &str, audio: Option<i64>) -> Value {
        let effect = match audio {
            Some(n) => json!({"playlist": "00800", "audio": n, "subtitle": null, "subtitle_shown": false}),
            None => Value::Null,
        };
        json!({"id": id, "section": section, "label": label, "kind": "audio", "effect": effect,
               "check": {"level": "read", "note": ""}})
    }

    fn map_of(choices: Vec<Value>) -> Value {
        json!({
            "play": {"label": "PLAY", "script": "scripts/play.txt",
                     "effect": {"playlist": "00800", "audio": 1, "subtitle": null, "subtitle_shown": false},
                     "check": {"level": "read", "note": ""}},
            "choices": choices,
        })
    }

    #[test]
    fn the_selection_is_play_and_every_choice_of_a_role_streams_number() {
        let mut subtitle = choice("c005", "Subtitles", "Made-up commentary subtitles", Some(2));
        subtitle["kind"] = json!("subtitle");
        let map = map_of(vec![
            choice("c001", "Audio", "Made-up language", Some(2)),
            choice("c002", "Audio", "Made-up commentary", Some(2)),
            choice("c003", "Setup > Commentaries", "Made-up person", Some(4)),
            choice("c004", "Audio", "Made-up language two", Some(3)),
            subtitle,
        ]);
        let got = relevant(&map);
        assert_eq!(got.numbers, [2, 4]);
        assert_eq!(got.ids, ["play", "c001", "c002", "c003"]);
        assert!(got.unplaced.is_empty());

        let mut no_play = map.clone();
        no_play["play"]["effect"] = Value::Null;
        assert_eq!(relevant(&no_play).ids, ["c001", "c002", "c003"]);
        no_play["play"]["effect"] = json!({});
        assert_eq!(relevant(&no_play).ids[0], "c001", "an empty effect is no effect");
    }

    #[test]
    fn a_role_choice_without_an_audio_number_is_unplaced() {
        let map = map_of(vec![
            choice("c001", "Audio", "Made-up audio description", None),
            choice("c002", "Audio", "Made-up language", None),
            choice("c003", "Audio", "Made-up commentary", Some(5)),
        ]);
        let got = relevant(&map);
        assert_eq!(got.unplaced, ["c001"]);
        assert_eq!(got.numbers, [5]);
        assert_eq!(got.ids, ["play", "c003"]);
    }

    #[test]
    fn the_guard_takes_the_inverted_lines_only_when_the_plain_ones_hold_no_role() {
        let lines = |luma: &[&str], inverted: Option<&[&str]>| GuardLines {
            luma: luma.iter().map(|s| s.to_string()).collect(),
            inverted: inverted.map(|ls| ls.iter().map(|s| s.to_string()).collect()),
        };
        // The union over the lines, each line read alone.
        assert_eq!(guard_roles(&lines(&["Made-up COMMENTARY", "made-up AD"], None)), [Commentary, AudioDescription]);
        assert_eq!(guard_roles(&lines(&["audio", "description"], None)), Vec::<AudioRole>::new());
        assert_eq!(guard_roles(&lines(&["Commentary"], Some(&["AD"]))), [Commentary]);
        assert_eq!(guard_roles(&lines(&["Made-up"], Some(&["Described"]))), [AudioDescription]);
        assert_eq!(guard_roles(&lines(&["Made-up"], None)), Vec::<AudioRole>::new());
        assert_eq!(guard_roles(&lines(&["Main programme"], Some(&["Main"]))), Vec::<AudioRole>::new());
    }

    #[test]
    fn the_role_words_are_the_references_and_its_word_edges() {
        assert_eq!(roles_in("Made-up Commentary"), [Commentary].into());
        assert_eq!(roles_in("made-up ad"), [AudioDescription].into());
        assert!(roles_in("made-up bad").is_empty());
        assert!(roles_in("Main programme").is_empty(), "the programme role is not the trial's");
        // A circled letter is no word character for Python, though Rust calls it alphabetic.
        assert_eq!(roles_in("\u{24e7}ad"), [AudioDescription].into());
        assert!(audio_roles_in_differs_here());
        // A digit and `_` are word characters.
        assert!(roles_in("1ad").is_empty());
        assert!(roles_in("ad_").is_empty());
        assert_eq!(roles_in("AD-1"), [AudioDescription].into());
    }

    fn audio_roles_in_differs_here() -> bool {
        crate::menu::audio_roles_in("\u{24e7}ad").is_empty()
    }

    #[test]
    fn the_innermost_heading_and_the_roles_it_brings() {
        assert_eq!(innermost("Setup >  Audio > Commentaries \u{3000}"), "Commentaries");
        assert_eq!(innermost(""), "");
        assert_eq!(from_heading("Setup > Commentaries", "Made-up person"), [Commentary].into());
        assert!(from_heading("Audio", "Made-up commentary").is_empty());
    }

    #[test]
    fn a_note_part_is_plain_unless_it_could_not_be_a_label() {
        assert_eq!(plain("  made-up \t word "), "made-up word");
        assert_eq!(plain(""), "");
        assert_eq!(plain("On\u{7}"), "On\\x07");
        assert_eq!(plain("it's \"x\"\u{7}"), "it\\'s \"x\"\\x07");
        let long = "x".repeat(201);
        assert_eq!(plain(&long), long, "too long is escaped, which leaves plain letters as they are");
        assert!(!good_label(&long));
        assert!(good_label(&"\u{e9}".repeat(200)));
    }

    fn row(highlights: Highlights, printed: Printed, heading: &str, reading: &str) -> CheckRow {
        CheckRow { id: "c001".into(), highlights, printed, heading: heading.into(), reading: reading.into() }
    }

    fn third(heading: &str, reading: &str) -> ReadingRow {
        ReadingRow { id: "c001".into(), printed: Printed::Text, heading: heading.into(), reading: reading.into() }
    }

    #[test]
    fn a_failed_check_note_is_dropped_before_the_next_reason() {
        let mut entry = json!({"label": "x", "check": {"level": "read", "note":
            "effect from session e002; label read as 'x'; check gives 00800/9/none/off; ; label clash; kept"}});
        keep(&mut entry, &Failure { kind: CLASH, notes: vec!["label clash".into()] });
        assert_eq!(entry["check"]["note"], "effect from session e002; kept; label clash");
    }

    #[test]
    fn settle_gives_each_choice_at_read_its_label_or_its_failure() {
        let map = map_of(vec![
            choice("c001", "Audio", "Made-up one", Some(2)),
            choice("c002", "Audio", "Made-up two", Some(3)),
        ]);
        let rows = BTreeMap::from([
            ("c002".to_string(), row(Highlights::One, Printed::Text, "Audio", "Made-up COMMENTARY")),
            ("c001".to_string(), row(Highlights::None, Printed::Text, "Audio", "Made-up one")),
        ]);
        let thirds = BTreeMap::from([("c002".to_string(), third("", "made-up commentary"))]);
        let plans = settle(&map, &rows, &thirds);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].0, "c001");
        assert_eq!(plans[0].1.as_ref().unwrap_err().notes, ["highlights: none"]);
        let settled = plans[1].1.as_ref().unwrap();
        assert_eq!((settled.label.as_str(), settled.new), ("Made-up COMMENTARY", true));
        assert_eq!(settled.roles, [Commentary].into());
        assert_eq!(settled.split_reading, None);
    }
}
