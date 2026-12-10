//! The written form of a menu map (agent mode map builder, task 3): the file's text, byte for byte as the trial's
//! writer writes it, an empty map, and the check's note. No I/O.

use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::{json, Map, Value};

use super::FORMAT;

const EFFECT_KEYS: [&str; 4] = ["playlist", "audio", "subtitle", "subtitle_shown"];
const CHECK_KEYS: [&str; 6] = ["label_reread", "level", "replays", "replays_equal", "player", "note"];
const CHOICE_KEYS: [&str; 11] = [
    "id", "section", "label", "label_image", "kind", "surface", "script", "applies", "effect", "differs_from_play",
    "check",
];

/// The known keys of a top-level key's object, and the keys inside it that are arranged by their own list.
type Nested = &'static [(&'static str, &'static [&'static str])];

/// The top-level keys in the format's order, each with the keys of the object under it (`None`: left as it is) and
/// the nested objects that are arranged too.
const ORDER: [(&str, Option<&[&str]>, Nested); 8] = [
    ("format", None, &[]),
    ("disc", Some(&["slug", "disc_id_sha1", "listing_sig", "format"]), &[]),
    (
        "made",
        Some(&["by", "checked_by", "date", "driver_sha256", "libbluray", "java", "profile"]),
        &[("profile", &["region", "country", "menu_lang", "audio_lang", "pg_lang"])],
    ),
    ("start", Some(&["script", "passed", "seconds_to_menu"]), &[]),
    (
        "play",
        Some(&["label", "script", "effect", "check"]),
        &[("effect", &EFFECT_KEYS), ("check", &CHECK_KEYS)],
    ),
    ("choices", None, &[]),
    ("not_mapped", None, &[]),
    ("quirks", None, &[]),
];

/// `value` as it is, except an object, whose keys of `keys` come first in that order and the rest after them in
/// their own order; `nested` names the keys whose objects are arranged by a list of their own.
fn ordered(value: &Value, keys: &[&str], nested: Nested) -> Value {
    let Some(obj) = value.as_object() else {
        return value.clone();
    };
    let mut out = Map::new();
    let known = keys.iter().filter_map(|k| obj.get_key_value(*k));
    for (k, v) in known.chain(obj.iter().filter(|(k, _)| !keys.contains(&k.as_str()))) {
        let v = match nested.iter().find(|(name, _)| name == k) {
            Some((_, inner)) => ordered(v, inner, &[]),
            None => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    Value::Object(out)
}

/// The map with every level the writer arranges put in the format's order (the trial's `_arranged`).
fn arranged(map: &Value) -> Value {
    let Some(obj) = map.as_object() else {
        return map.clone();
    };
    let mut out = Map::new();
    let top: Vec<&str> = ORDER.iter().map(|(k, _, _)| *k).collect();
    let known = top.iter().filter_map(|k| obj.get_key_value(*k));
    for (k, v) in known.chain(obj.iter().filter(|(k, _)| !top.contains(&k.as_str()))) {
        let entry = ORDER.iter().find(|(name, _, _)| name == k);
        let v = match (k.as_str(), v, entry) {
            ("choices", Value::Array(items), _) => Value::Array(
                items
                    .iter()
                    .map(|c| ordered(c, &CHOICE_KEYS, &[("effect", &EFFECT_KEYS), ("check", &CHECK_KEYS)]))
                    .collect(),
            ),
            (_, v, Some((_, Some(keys), nested))) => ordered(v, keys, nested),
            _ => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    Value::Object(out)
}

/// The file's text: known keys in the format's order, unknown keys after them in their own order, indent 1, no
/// character escaped beyond what JSON demands, one trailing newline; byte for byte what the trial's writer writes
/// (`json.dumps(..., ensure_ascii=False, indent=1)`), with one limit: a number is written as `serde_json` writes it, so
/// a decimal whose Python `repr` has an exponent (`1e+16`, `1e-05`) is spelled differently, and an integer beyond the
/// range of a 64-bit integer is held and written as a float. The map's own numbers (seconds, stream numbers, counts)
/// never reach that range.
pub fn to_text(map: &Value) -> String {
    let mut bytes = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b" "));
    arranged(map).serialize(&mut ser).expect("a JSON value is always written");
    let mut text = String::from_utf8(bytes).expect("JSON text is UTF-8");
    text.push('\n');
    text
}

/// An empty map that passes `validate`: no choices, play not explored (level `read`), start not scripted. `made` is
/// stored as given.
pub fn new_map(
    slug: &str,
    disc_id_sha1: Option<&str>,
    listing_sig: Option<&str>,
    format: Option<&str>,
    made: Value,
) -> Value {
    json!({
        "format": FORMAT,
        "disc": {"slug": slug, "disc_id_sha1": disc_id_sha1, "listing_sig": listing_sig, "format": format},
        "made": made,
        "start": {"script": null, "passed": [], "seconds_to_menu": null},
        "play": {
            "label": "PLAY", "script": null, "effect": null,
            "check": {"label_reread": "not read", "level": "read", "replays": 0, "replays_equal": null,
                      "player": false, "note": "not explored"},
        },
        "choices": [],
        "not_mapped": [],
        "quirks": [],
    })
}

/// The parts of a check's note, split at "; " (none for an empty or missing note).
fn note_parts(check: &Value) -> Vec<String> {
    match check.get("note").and_then(Value::as_str) {
        Some(note) if !note.is_empty() => note.split("; ").map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// A note's text as it is written: a "; " inside it becomes ", ", so the part is found again.
fn note_text(text: &str) -> String {
    text.replace("; ", ", ")
}

/// Appends `text` to the check's note after "; " unless it is empty or already one of the note's parts; a "; " inside
/// `text` is written ", ". A value that is not an object is left alone.
pub fn add_note(check: &mut Value, text: &str) {
    let mut parts = note_parts(check);
    let text = note_text(text);
    if !text.is_empty() && !parts.contains(&text) {
        parts.push(text);
    }
    if let Some(obj) = check.as_object_mut() {
        obj.insert("note".into(), Value::String(parts.join("; ")));
    }
}

/// Takes the parts `texts` (each as `add_note` writes it), and any empty part, out of the check's note.
pub fn drop_notes(check: &mut Value, texts: &[&str]) {
    let drop: Vec<String> = texts.iter().map(|t| note_text(t)).collect();
    let kept: Vec<String> = note_parts(check).into_iter().filter(|p| !p.is_empty() && !drop.contains(p)).collect();
    if let Some(obj) = check.as_object_mut() {
        obj.insert("note".into(), Value::String(kept.join("; ")));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{validate, FIXTURE};
    use super::*;

    #[test]
    fn the_fixture_is_written_back_byte_for_byte() {
        let map: Value = serde_json::from_str(FIXTURE).unwrap();
        assert_eq!(to_text(&map), FIXTURE);
    }

    #[test]
    fn a_whole_number_stays_whole_and_keys_take_the_formats_order() {
        let mut map = new_map("made-up-2", None, None, None, json!({"date": "2026-12-10", "by": "agent-explorer"}));
        map["start"]["seconds_to_menu"] = json!(12);
        map["zz_unknown"] = json!(1);
        let text = to_text(&map);
        assert!(text.contains("\"seconds_to_menu\": 12\n"), "{text}");
        assert!(text.find("\"by\"").unwrap() < text.find("\"date\"").unwrap());
        assert!(text.trim_end().ends_with("\"zz_unknown\": 1\n}"), "{text}");
        assert_eq!(validate(&map), Vec::<String>::new());
    }

    #[test]
    fn a_decimal_keeps_its_shortest_spelling() {
        let mut map = new_map("made-up-2", None, None, None, json!({}));
        map["start"]["seconds_to_menu"] = json!(14.299);
        assert!(to_text(&map).contains("\"seconds_to_menu\": 14.299\n"));
    }

    #[test]
    fn a_letter_outside_ascii_is_written_as_itself() {
        let mut map = new_map("made-up-2", None, None, None, json!({}));
        map["quirks"] = json!(["caf\u{e9} \u{4e2d} \"q\" back\\slash \u{7f} \u{2028} \u{1}\n"]);
        let text = to_text(&map);
        assert!(text.contains("\"caf\u{e9} \u{4e2d} \\\"q\\\" back\\\\slash \u{7f} \u{2028} \\u0001\\n\""), "{text}");
    }

    #[test]
    fn an_empty_list_and_an_empty_object_stay_on_one_line() {
        let map = new_map("made-up-2", None, None, None, json!({}));
        let text = to_text(&map);
        assert!(text.contains("\"made\": {},\n"), "{text}");
        assert!(text.contains("\"choices\": [],\n"), "{text}");
        assert!(text.contains("\"passed\": [],\n"), "{text}");
        assert!(text.ends_with("\"quirks\": []\n}\n"), "{text}");
    }

    #[test]
    fn a_new_map_is_the_trials_empty_map() {
        let map = new_map("made-up-2", Some("AB"), Some("cd"), Some("bd"), json!({"by": "x"}));
        let want: Value = serde_json::from_str(concat!(
            r#"{"format": "lazymkv menu map v1", "disc": {"slug": "made-up-2", "disc_id_sha1": "AB", "#,
            r#""listing_sig": "cd", "format": "bd"}, "made": {"by": "x"}, "#,
            r#""start": {"script": null, "passed": [], "seconds_to_menu": null}, "#,
            r#""play": {"label": "PLAY", "script": null, "effect": null, "check": {"label_reread": "not read", "#,
            r#""level": "read", "replays": 0, "replays_equal": null, "player": false, "note": "not explored"}}, "#,
            r#""choices": [], "not_mapped": [], "quirks": []}"#
        ))
        .unwrap();
        assert_eq!(map, want);
        let keys: Vec<&String> = map.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["format", "disc", "made", "start", "play", "choices", "not_mapped", "quirks"]);
        let none = new_map("made-up-2", None, None, None, json!({}));
        assert!(none["disc"]["disc_id_sha1"].is_null() && none["disc"]["format"].is_null());
    }

    #[test]
    fn nested_objects_are_arranged_by_their_own_lists() {
        let map = json!({
            "quirks": [{"b": 1, "a": 2}], "zz": 0,
            "made": {"profile": {"pg_lang": "eng", "x": 1, "region": "A"}, "date": "d", "by": "b", "other": 1},
            "play": {"check": {"note": "n", "level": "read", "extra": 1}, "effect": {"subtitle": 1, "playlist": "p"}},
            "choices": [{"check": {"note": "n", "player": false}, "effect": {"audio": 1, "playlist": "p"},
                         "label": "l", "id": "c001", "mine": 1}],
            "format": FORMAT,
        });
        let want = json!({
            "format": FORMAT,
            "made": {"by": "b", "date": "d", "profile": {"region": "A", "pg_lang": "eng", "x": 1}, "other": 1},
            "play": {"effect": {"playlist": "p", "subtitle": 1}, "check": {"level": "read", "note": "n", "extra": 1}},
            "choices": [{"id": "c001", "label": "l", "effect": {"playlist": "p", "audio": 1},
                         "check": {"player": false, "note": "n"}, "mine": 1}],
            "quirks": [{"b": 1, "a": 2}], "zz": 0,
        });
        // The shuffled map is written as the already ordered one is.
        assert_eq!(to_text(&map), to_text(&want));
        let text = to_text(&map);
        assert!(text.contains("\"b\": 1,\n   \"a\": 2"), "the items of quirks stay as they are: {text}");
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
        let order = ["\"format\"", "\"made\"", "\"play\"", "\"choices\"", "\"quirks\"", "\"zz\""];
        assert!(order.windows(2).all(|w| at(w[0]) < at(w[1])), "{text}");
        let inner = ["\"region\"", "\"pg_lang\"", "\"x\"", "\"other\""];
        assert!(inner.windows(2).all(|w| at(w[0]) < at(w[1])), "{text}");
    }

    #[test]
    fn a_note_is_added_once_and_its_semicolon_becomes_a_comma() {
        let mut check = json!({"note": ""});
        add_note(&mut check, "first");
        assert_eq!(check["note"], "first");
        add_note(&mut check, "second; third");
        assert_eq!(check["note"], "first; second, third");
        add_note(&mut check, "first");
        add_note(&mut check, "second, third");
        add_note(&mut check, "");
        assert_eq!(check["note"], "first; second, third");
        let mut bare = json!({});
        add_note(&mut bare, "x");
        assert_eq!(bare["note"], "x");
    }

    #[test]
    fn dropping_a_note_leaves_the_others() {
        let mut check = json!({"note": "a; b, c; d; ; e"});
        drop_notes(&mut check, &["a", "b; c"]);
        assert_eq!(check["note"], "d; e");
        drop_notes(&mut check, &["d", "e"]);
        assert_eq!(check["note"], "");
        let mut bare = json!({});
        drop_notes(&mut bare, &["x"]);
        assert_eq!(bare["note"], "");
    }
}
