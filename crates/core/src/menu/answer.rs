//! The three answer forms of agent mode (agent mode map builder, task 2): the explorer's, the checker's and the
//! reader's. An agent writes an answer as one small JSON file, so an answer is hostile input: each `parse_*` reads the
//! bytes as a JSON value first and then walks it with its own checks, and every refusal is one `<where>: <why>`
//! sentence in the words of the trial's own forms. A refusal never quotes the answer's text (the one exception is the
//! `keys differ` sentence, which names key names, cut short). No I/O: the caller reads the file and passes its bytes.
//! The forms, limits and patterns are in `docs/menu-agent/answer-format.md`.

use std::collections::HashSet;

use serde_json::{Map, Number, Value};

use super::{Applies, Kind, Surface};

/// The value of every answer's `form` key.
pub const ANSWER_FORM: &str = "lazymkv menu agent answer v1";

/// The most bytes an answer file may hold (PF-4: longer is refused before it is parsed).
pub const ANSWER_MAX_BYTES: usize = 1_048_576;

/// The most characters a string of an answer may hold (a note is cut to this many).
pub const ANSWER_MAX_CHARS: usize = 200;

/// The most items a list of an answer may hold.
pub const ANSWER_MAX_ITEMS: usize = 400;

/// The longest `keys differ` sentence, in characters; the list of unknown key names is cut to keep it under this.
const KEYS_SENTENCE_MAX: usize = 300;

/// An answer that is not of its form: `<where>: <why>`, in the reference's words. It never holds a value taken from
/// the answer, except the key names of the `keys differ` sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadAnswer(pub String);

impl std::fmt::Display for BadAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BadAnswer {}

/// The explorer's start: the session that reached the menu, notes on what it passed, the seconds it took.
#[derive(Clone, Debug, PartialEq)]
pub struct StartClaim {
    pub session: String,
    pub passed: Vec<String>,
    pub seconds_to_menu: Option<Number>,
}

/// The explorer's Play choice: its label and the session that chose it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayClaim {
    pub label: String,
    pub session: String,
}

/// One choice the explorer found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceClaim {
    pub section: String,
    pub label: String,
    pub kind: Kind,
    pub surface: Surface,
    pub applies: Applies,
    pub session: String,
    pub label_shot: String,
}

/// What a whole explorer answer says. The notes (`start.passed`, `not_mapped`, `quirks`, `blocker`) are tidied: each
/// control character is a space and each is cut to `ANSWER_MAX_CHARS` characters.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplorerAnswer {
    pub start: StartClaim,
    pub play: Option<PlayClaim>,
    pub choices: Vec<ChoiceClaim>,
    pub not_mapped: Vec<String>,
    pub quirks: Vec<String>,
    pub blocker: String,
}

/// How many entries a checker saw highlighted on a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Highlights {
    One,
    None,
    Several,
}

/// How a label is printed on a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Printed {
    Text,
    Icon,
    None,
}

/// One row of a checker's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRow {
    pub id: String,
    pub highlights: Highlights,
    pub printed: Printed,
    pub heading: String,
    pub reading: String,
}

/// One row of a reader's answer (a checker's row without `highlights`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingRow {
    pub id: String,
    pub printed: Printed,
    pub heading: String,
    pub reading: String,
}

type Res<T> = Result<T, BadAnswer>;

fn fail<T>(place: &str, why: &str) -> Res<T> {
    Err(BadAnswer(format!("{place}: {why}")))
}

/// A key name made safe to print (FR-7): as it is when every character in it is printable as Python's
/// `str.isprintable` judges it (the plain space included); otherwise written escaped and quoted by
/// `recording::py_repr_str`, so no control, direction or line separator character is printed.
fn printable(name: &str) -> String {
    // `py_repr_str` writes a character with a backslash only when it is not printable, or when it is the backslash
    // itself; a quote is printable, though it may be escaped in a text that holds both quotes.
    let escaped = |c: char| c != '\\' && crate::recording::py_repr_str(c.encode_utf8(&mut [0; 4])).starts_with("'\\");
    if name.chars().any(escaped) {
        crate::recording::py_repr_str(name)
    } else {
        name.to_string()
    }
}

/// The object at `v` when its keys are exactly `keys`; the sentence lists unknown and missing keys, each sorted.
fn object<'a>(v: &'a Value, keys: &[&str], place: &str) -> Res<&'a Map<String, Value>> {
    let Some(map) = v.as_object() else {
        return fail(place, "not an object");
    };
    let same = map.len() == keys.len() && keys.iter().all(|k| map.contains_key(*k));
    if same {
        return Ok(map);
    }
    let mut unknown: Vec<&str> = map.keys().map(String::as_str).filter(|k| !keys.contains(k)).collect();
    unknown.sort_unstable();
    let mut missing: Vec<&str> = keys.iter().copied().filter(|k| !map.contains_key(*k)).collect();
    missing.sort_unstable();
    let unknown = if unknown.is_empty() {
        "none".to_string()
    } else {
        unknown.iter().map(|k| printable(k)).collect::<Vec<_>>().join(", ")
    };
    let missing = if missing.is_empty() { "none".to_string() } else { missing.join(", ") };
    let head = format!("{place}: keys differ (unknown: ");
    let tail = format!("; missing: {missing})");
    let room = KEYS_SENTENCE_MAX.saturating_sub(head.chars().count() + tail.chars().count() + 1);
    let unknown = if unknown.chars().count() > room {
        let cut: String = unknown.chars().take(room.saturating_sub(3)).collect();
        format!("{cut}...")
    } else {
        unknown
    };
    Err(BadAnswer(format!("{head}{unknown}{tail}")))
}

fn string<'a>(v: &'a Value, place: &str) -> Res<&'a str> {
    let Some(s) = v.as_str() else {
        return fail(place, "not a string");
    };
    if s.chars().count() > ANSWER_MAX_CHARS {
        return fail(place, &format!("over {ANSWER_MAX_CHARS} characters"));
    }
    if s.chars().any(char::is_control) {
        return fail(place, "holds a control character");
    }
    Ok(s)
}

/// `e` and three digits: an explorer's session name. Public so the briefs' tests hold their words to it (D-I4).
pub fn is_session(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 4 && b[0] == b'e' && b[1..].iter().all(u8::is_ascii_digit)
}

/// `play`, or `c` and three digits.
fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    s == "play" || (b.len() == 4 && b[0] == b'c' && b[1..].iter().all(u8::is_ascii_digit))
}

/// One or two lower-case letters, then one to three digits: a shot name. Public so the briefs' tests hold their
/// words to it (D-I4).
pub fn is_shot(s: &str) -> bool {
    let b = s.as_bytes();
    let letters = b.iter().take_while(|c| c.is_ascii_lowercase()).count();
    let digits = b.len() - letters;
    (1..=2).contains(&letters) && (1..=3).contains(&digits) && b[letters..].iter().all(u8::is_ascii_digit)
}

fn pattern(v: &Value, ok: fn(&str) -> bool, place: &str, what: &str) -> Res<String> {
    let s = string(v, place)?;
    if ok(s) {
        Ok(s.to_string())
    } else {
        fail(place, &format!("not {what}"))
    }
}

fn session(v: &Value, place: &str) -> Res<String> {
    pattern(v, is_session, place, "a session name")
}

fn id(v: &Value, place: &str) -> Res<String> {
    pattern(v, is_id, place, "play or c and three digits")
}

/// The word of `v` among `words`, as its index.
fn word(v: &Value, words: &[&str], place: &str) -> Res<usize> {
    match v.as_str().and_then(|s| words.iter().position(|w| *w == s)) {
        Some(i) => Ok(i),
        None => fail(place, &format!("not one of {}", words.join(", "))),
    }
}

fn list<'a>(v: &'a Value, place: &str) -> Res<&'a [Value]> {
    let Some(items) = v.as_array() else {
        return fail(place, "not a list");
    };
    if items.len() > ANSWER_MAX_ITEMS {
        return fail(place, &format!("over {ANSWER_MAX_ITEMS} items"));
    }
    Ok(items)
}

/// One note: not a string is refused; else each control character becomes a space and it is cut.
fn note(v: &Value, place: &str) -> Res<String> {
    let Some(s) = v.as_str() else {
        return fail(place, "not a string");
    };
    Ok(s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(ANSWER_MAX_CHARS).collect())
}

fn notes(v: &Value, place: &str) -> Res<Vec<String>> {
    let items = list(v, place)?;
    items.iter().enumerate().map(|(i, s)| note(s, &format!("{place}[{i}]"))).collect()
}

fn number_or_null(v: &Value, place: &str) -> Res<Option<Number>> {
    match v {
        Value::Null => Ok(None),
        Value::Number(n) => Ok(Some(n.clone())),
        _ => fail(place, "not a number or null"),
    }
}

const PRINTED: [&str; 3] = ["text", "icon", "none"];

fn printed(v: &Value, place: &str) -> Res<Printed> {
    Ok([Printed::Text, Printed::Icon, Printed::None][word(v, &PRINTED, place)?])
}

/// Reads `bytes` as the JSON object of `role`'s answer with the right `form` and `role`; the form's own checks follow.
fn load(bytes: &[u8], role: &str) -> Res<Value> {
    if bytes.len() > ANSWER_MAX_BYTES {
        return Err(BadAnswer(format!("the file is over the limit of {ANSWER_MAX_BYTES} bytes")));
    }
    let not_json = || BadAnswer("the file is not JSON".to_string());
    let text = std::str::from_utf8(bytes).map_err(|_| not_json())?;
    let value: Value = serde_json::from_str(text).map_err(|_| not_json())?;
    let Some(map) = value.as_object() else {
        return fail("answer", "not an object");
    };
    if map.get("form").and_then(Value::as_str) != Some(ANSWER_FORM) {
        return fail("answer.form", &format!("not '{ANSWER_FORM}'"));
    }
    if map.get("role").and_then(Value::as_str) != Some(role) {
        return fail("answer.role", &format!("not '{role}'"));
    }
    Ok(value)
}

/// Reads an explorer's answer (`role` `explorer`). A length over `ANSWER_MAX_BYTES` is refused before parsing; bytes
/// that are not UTF-8 or not JSON (`NaN` and `Infinity` included, and nesting deeper than the JSON reader allows) are
/// `the file is not JSON`.
pub fn parse_explorer(bytes: &[u8]) -> Result<ExplorerAnswer, BadAnswer> {
    let value = load(bytes, "explorer")?;
    let keys = ["form", "role", "start", "play", "choices", "not_mapped", "quirks", "blocker"];
    let a = object(&value, &keys, "answer")?;
    let s = object(&a["start"], &["session", "passed", "seconds_to_menu"], "start")?;
    let start = StartClaim {
        session: session(&s["session"], "start.session")?,
        passed: notes(&s["passed"], "start.passed")?,
        seconds_to_menu: number_or_null(&s["seconds_to_menu"], "start.seconds_to_menu")?,
    };
    let play = match &a["play"] {
        Value::Null => None,
        v => {
            let p = object(v, &["label", "session"], "play")?;
            Some(PlayClaim {
                label: string(&p["label"], "play.label")?.to_string(),
                session: session(&p["session"], "play.session")?,
            })
        }
    };
    let mut choices = Vec::new();
    for (i, c) in list(&a["choices"], "choices")?.iter().enumerate() {
        let at = format!("choices[{i}]");
        let keys = ["section", "label", "kind", "surface", "applies", "session", "label_shot"];
        let c = object(c, &keys, &at)?;
        let section = string(&c["section"], &format!("{at}.section"))?.to_string();
        let label = string(&c["label"], &format!("{at}.label"))?.to_string();
        let kind_words = Kind::ALL.map(Kind::word);
        let kind = Kind::ALL[word(&c["kind"], &kind_words, &format!("{at}.kind"))?];
        let surface_words = Surface::ALL.map(Surface::word);
        let surface = Surface::ALL[word(&c["surface"], &surface_words, &format!("{at}.surface"))?];
        let applies_words = Applies::ALL.map(Applies::word);
        let applies = Applies::ALL[word(&c["applies"], &applies_words, &format!("{at}.applies"))?];
        choices.push(ChoiceClaim {
            section,
            label,
            kind,
            surface,
            applies,
            session: session(&c["session"], &format!("{at}.session"))?,
            label_shot: pattern(&c["label_shot"], is_shot, &format!("{at}.label_shot"), "a shot name")?,
        });
    }
    let not_mapped = notes(&a["not_mapped"], "not_mapped")?;
    let quirks = notes(&a["quirks"], "quirks")?;
    let blocker = note(&a["blocker"], "blocker")?;
    Ok(ExplorerAnswer { start, play, choices, not_mapped, quirks, blocker })
}

/// The first id that comes twice among `ids`, as the refusal of `<list>`.
fn no_repeats<'a>(ids: impl Iterator<Item = &'a str>, list: &str) -> Res<()> {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return fail(list, "an id comes twice");
        }
    }
    Ok(())
}

/// Reads a checker's answer (`role` `checker`); refuses as `parse_explorer` does, and also an id that comes twice.
pub fn parse_checker(bytes: &[u8]) -> Result<Vec<CheckRow>, BadAnswer> {
    let value = load(bytes, "checker")?;
    let a = object(&value, &["form", "role", "checks"], "answer")?;
    let mut rows = Vec::new();
    for (i, c) in list(&a["checks"], "checks")?.iter().enumerate() {
        let at = format!("checks[{i}]");
        let c = object(c, &["id", "highlights", "printed", "heading", "reading"], &at)?;
        let row_id = id(&c["id"], &format!("{at}.id"))?;
        let highlights = word(&c["highlights"], &["one", "none", "several"], &format!("{at}.highlights"))?;
        rows.push(CheckRow {
            id: row_id,
            highlights: [Highlights::One, Highlights::None, Highlights::Several][highlights],
            printed: printed(&c["printed"], &format!("{at}.printed"))?,
            heading: string(&c["heading"], &format!("{at}.heading"))?.to_string(),
            reading: string(&c["reading"], &format!("{at}.reading"))?.to_string(),
        });
    }
    no_repeats(rows.iter().map(|r| r.id.as_str()), "checks")?;
    Ok(rows)
}

/// Reads a reader's answer (`role` `reader`); refuses as `parse_explorer` does, and also an id that comes twice.
pub fn parse_reader(bytes: &[u8]) -> Result<Vec<ReadingRow>, BadAnswer> {
    let value = load(bytes, "reader")?;
    let a = object(&value, &["form", "role", "readings"], "answer")?;
    let mut rows = Vec::new();
    for (i, c) in list(&a["readings"], "readings")?.iter().enumerate() {
        let at = format!("readings[{i}]");
        let c = object(c, &["id", "printed", "heading", "reading"], &at)?;
        rows.push(ReadingRow {
            id: id(&c["id"], &format!("{at}.id"))?,
            printed: printed(&c["printed"], &format!("{at}.printed"))?,
            heading: string(&c["heading"], &format!("{at}.heading"))?.to_string(),
            reading: string(&c["reading"], &format!("{at}.reading"))?.to_string(),
        });
    }
    no_repeats(rows.iter().map(|r| r.id.as_str()), "readings")?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn explorer() -> Value {
        json!({
            "form": ANSWER_FORM, "role": "explorer",
            "start": {"session": "e001", "passed": ["made-up chooser: ENGLISH"], "seconds_to_menu": 12},
            "play": {"label": "PLAY", "session": "e002"},
            "choices": [
                {"section": "SETUP > AUDIO", "label": "Language A 5.1", "kind": "audio", "surface": "main",
                 "applies": "at-play", "session": "e003", "label_shot": "a1"},
                {"section": "SETUP > SUBTITLES", "label": "Off", "kind": "subtitle", "surface": "popup",
                 "applies": "immediately", "session": "e004", "label_shot": "b2"}
            ],
            "not_mapped": ["a made-up item"], "quirks": ["slow"], "blocker": ""
        })
    }

    fn checker() -> Value {
        json!({
            "form": ANSWER_FORM, "role": "checker",
            "checks": [
                {"id": "play", "highlights": "one", "printed": "text", "heading": "AUDIO", "reading": "Language A"},
                {"id": "c001", "highlights": "several", "printed": "icon", "heading": "", "reading": ""}
            ]
        })
    }

    fn reader() -> Value {
        json!({
            "form": ANSWER_FORM, "role": "reader",
            "readings": [{"id": "c002", "printed": "none", "heading": "AUDIO", "reading": "Language B"}]
        })
    }

    fn bytes(v: &Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    /// Sets the value at a dotted path such as `choices[0].label` (an index in brackets).
    fn set(v: &mut Value, path: &str, to: Value) {
        let mut cur = v;
        for part in path.split('.') {
            let (name, index) = match part.split_once('[') {
                Some((n, i)) => (n, Some(i.trim_end_matches(']').parse::<usize>().unwrap())),
                None => (part, None),
            };
            cur = &mut cur[name];
            if let Some(i) = index {
                cur = &mut cur[i];
            }
        }
        *cur = to;
    }

    fn explorer_with(path: &str, to: Value) -> Vec<u8> {
        let mut v = explorer();
        set(&mut v, path, to);
        bytes(&v)
    }

    fn refusal(r: Result<impl std::fmt::Debug, BadAnswer>) -> String {
        r.unwrap_err().0
    }

    #[test]
    fn a_whole_explorer_answer_is_read() {
        let a = parse_explorer(&bytes(&explorer())).unwrap();
        assert_eq!(a.start.session, "e001");
        assert_eq!(a.start.passed, vec!["made-up chooser: ENGLISH"]);
        assert_eq!(a.play, Some(PlayClaim { label: "PLAY".into(), session: "e002".into() }));
        assert_eq!(a.choices.len(), 2);
        assert_eq!(a.choices[0].kind, Kind::Audio);
        assert_eq!(a.choices[1].surface, Surface::Popup);
        assert_eq!(a.choices[1].applies, Applies::Immediately);
        assert_eq!(a.choices[1].label_shot, "b2");
        assert_eq!(a.start.seconds_to_menu.as_ref().map(|n| n.to_string()), Some("12".into()));
        assert_eq!(a.not_mapped, vec!["a made-up item"]);
        assert_eq!((a.quirks, a.blocker), (vec!["slow".to_string()], String::new()));
    }

    #[test]
    fn a_play_and_a_time_of_null_are_read_and_a_fraction_keeps_its_digits() {
        let mut v = explorer();
        set(&mut v, "play", Value::Null);
        set(&mut v, "start.seconds_to_menu", Value::Null);
        let a = parse_explorer(&bytes(&v)).unwrap();
        assert_eq!((a.play, a.start.seconds_to_menu), (None, None));
        let a = parse_explorer(&explorer_with("start.seconds_to_menu", json!(14.299))).unwrap();
        assert_eq!(a.start.seconds_to_menu.unwrap().to_string(), "14.299");
    }

    #[test]
    fn each_refusal_has_the_forms_sentence() {
        let mut extra = explorer();
        extra["extra"] = json!(1);
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (bytes(&extra), "answer: keys differ (unknown: extra; missing: none)"),
            (explorer_with("choices[0].label", json!("x".repeat(201))), "choices[0].label: over 200 characters"),
            (explorer_with("choices[0].label", json!("a\u{7}b")), "choices[0].label: holds a control character"),
            (explorer_with("choices[0].label", json!(5)), "choices[0].label: not a string"),
            (explorer_with("choices[0].session", json!("e01")), "choices[0].session: not a session name"),
            (explorer_with("choices[0].session", json!("e001\n")), "choices[0].session: holds a control character"),
            (explorer_with("choices[1].label_shot", json!("abc1")), "choices[1].label_shot: not a shot name"),
            (
                explorer_with("choices[0].kind", json!("video")),
                "choices[0].kind: not one of audio, subtitle, version, bonus, other",
            ),
            (
                explorer_with("choices[0].surface", json!("side")),
                "choices[0].surface: not one of main, popup, other",
            ),
            (
                explorer_with("choices[0].applies", json!("later")),
                "choices[0].applies: not one of at-play, immediately",
            ),
            (explorer_with("choices[0]", json!(3)), "choices[0]: not an object"),
            (explorer_with("choices", json!({})), "choices: not a list"),
            (explorer_with("start.seconds_to_menu", json!(true)), "start.seconds_to_menu: not a number or null"),
            (explorer_with("start.seconds_to_menu", json!("9")), "start.seconds_to_menu: not a number or null"),
            (explorer_with("start", json!([])), "start: not an object"),
            (explorer_with("play", json!({"label": "P"})), "play: keys differ (unknown: none; missing: session)"),
            (explorer_with("play.session", json!("x")), "play.session: not a session name"),
            (explorer_with("form", json!("v0")), "answer.form: not 'lazymkv menu agent answer v1'"),
        ];
        for (input, sentence) in cases {
            assert_eq!(refusal(parse_explorer(&input)), sentence);
        }
    }

    #[test]
    fn the_first_wrong_thing_in_the_forms_order_names_the_sentence() {
        let mut v = explorer();
        set(&mut v, "start.session", json!("bad"));
        set(&mut v, "choices[0].label", json!(1));
        set(&mut v, "blocker", json!(1));
        assert_eq!(refusal(parse_explorer(&bytes(&v))), "start.session: not a session name");
        set(&mut v, "start.session", json!("e001"));
        assert_eq!(refusal(parse_explorer(&bytes(&v))), "choices[0].label: not a string");
        set(&mut v, "choices[0].label", json!("ok"));
        assert_eq!(refusal(parse_explorer(&bytes(&v))), "blocker: not a string");
    }

    #[test]
    fn keys_that_differ_are_listed_sorted_and_the_sentence_stays_short() {
        let mut v = explorer();
        v["zz"] = json!(1);
        v["aa"] = json!(1);
        v.as_object_mut().unwrap().remove("quirks");
        v.as_object_mut().unwrap().remove("blocker");
        assert_eq!(
            refusal(parse_explorer(&bytes(&v))),
            "answer: keys differ (unknown: aa, zz; missing: blocker, quirks)"
        );
        for n in 0..50 {
            v[format!("a-long-made-up-key-name-{n:03}")] = json!(1);
        }
        let sentence = refusal(parse_explorer(&bytes(&v)));
        assert!(sentence.chars().count() < 300, "{}", sentence.chars().count());
        assert!(sentence.starts_with("answer: keys differ (unknown: a-long-made-up-key-name-000, "));
        assert!(sentence.ends_with("...; missing: blocker, quirks)"));
    }

    #[test]
    fn a_key_name_that_is_not_printable_is_written_escaped() {
        let mut v = explorer();
        v["a\u{202e}b"] = json!(1);
        v["c\u{2028}d"] = json!(1);
        v["e\tf"] = json!(1);
        v["plain é"] = json!(1);
        assert_eq!(
            refusal(parse_explorer(&bytes(&v))),
            "answer: keys differ (unknown: 'a\\u202eb', 'c\\u2028d', 'e\\tf', plain é; missing: none)"
        );
    }

    #[test]
    fn a_file_over_the_limit_is_refused_before_it_is_parsed() {
        let sentence = "the file is over the limit of 1048576 bytes";
        assert_eq!(refusal(parse_explorer(&vec![b' '; ANSWER_MAX_BYTES + 1])), sentence);
        assert_eq!(refusal(parse_checker(&vec![b'x'; ANSWER_MAX_BYTES + 1])), sentence);
        assert_eq!(refusal(parse_reader(&vec![b'{'; ANSWER_MAX_BYTES + 1])), sentence);
        let at_limit = vec![b' '; ANSWER_MAX_BYTES];
        assert_eq!(refusal(parse_explorer(&at_limit)), "the file is not JSON");
    }

    #[test]
    fn nan_and_infinity_are_not_json() {
        let not_finite = ["NaN", "{\"form\": NaN}", "{\"a\": Infinity}", "{\"a\": -Infinity}"];
        let out_of_range = ["{\"a\": 1e400}", r#"{"a": "\ud800"}"#, r#"{"a": "\udc00"}"#];
        for text in not_finite.into_iter().chain(out_of_range) {
            assert_eq!(refusal(parse_explorer(text.as_bytes())), "the file is not JSON", "{text}");
        }
        let bad_utf8: &[u8] = b"{\"form\": \"\xff\"}";
        assert_eq!(refusal(parse_explorer(bad_utf8)), "the file is not JSON");
        assert_eq!(refusal(parse_explorer(b"")), "the file is not JSON");
    }

    #[test]
    fn deep_nesting_is_refused_without_a_stack_overflow() {
        let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(refusal(parse_explorer(deep.as_bytes())), "the file is not JSON");
    }

    #[test]
    fn a_role_that_is_not_the_forms_is_refused() {
        assert_eq!(refusal(parse_explorer(b"[]")), "answer: not an object");
        assert_eq!(refusal(parse_explorer(b"{}")), "answer.form: not 'lazymkv menu agent answer v1'");
        let checks = bytes(&checker());
        assert_eq!(refusal(parse_explorer(&checks)), "answer.role: not 'explorer'");
        assert_eq!(refusal(parse_reader(&checks)), "answer.role: not 'reader'");
        assert_eq!(refusal(parse_checker(&bytes(&reader()))), "answer.role: not 'checker'");
        let mut v = explorer();
        set(&mut v, "role", json!(7));
        assert_eq!(refusal(parse_explorer(&bytes(&v))), "answer.role: not 'explorer'");
    }

    #[test]
    fn a_list_of_401_items_is_refused() {
        let item = json!({"section": "s", "label": "l", "kind": "audio", "surface": "main", "applies": "at-play",
                          "session": "e001", "label_shot": "a1"});
        let too_many = explorer_with("choices", Value::Array(vec![item.clone(); 401]));
        assert_eq!(refusal(parse_explorer(&too_many)), "choices: over 400 items");
        let enough = explorer_with("choices", Value::Array(vec![item; 400]));
        assert_eq!(parse_explorer(&enough).unwrap().choices.len(), 400);
        let quirks = explorer_with("quirks", json!(vec!["q"; 401]));
        assert_eq!(refusal(parse_explorer(&quirks)), "quirks: over 400 items");
        let row = json!({"id": "play", "highlights": "one", "printed": "text", "heading": "", "reading": ""});
        let mut v = checker();
        set(&mut v, "checks", Value::Array(vec![row; 401]));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks: over 400 items");
    }

    #[test]
    fn a_note_keeps_200_characters_and_loses_its_control_characters() {
        let long = format!("a\u{7}b\u{85}c\n{}", "é".repeat(300));
        let mut v = explorer();
        set(&mut v, "start.passed", json!([long.clone()]));
        set(&mut v, "not_mapped", json!([long.clone()]));
        set(&mut v, "quirks", json!([long.clone()]));
        set(&mut v, "blocker", json!(long));
        let a = parse_explorer(&bytes(&v)).unwrap();
        let want = format!("a b c {}", "é".repeat(300)).chars().take(200).collect::<String>();
        assert_eq!(a.start.passed, vec![want.clone()]);
        assert_eq!(a.not_mapped, vec![want.clone()]);
        assert_eq!(a.quirks, vec![want.clone()]);
        assert_eq!(a.blocker, want);
        assert_eq!(a.blocker.chars().count(), 200);
    }

    #[test]
    fn a_note_that_is_not_a_string_is_refused() {
        assert_eq!(refusal(parse_explorer(&explorer_with("blocker", json!(null)))), "blocker: not a string");
        assert_eq!(refusal(parse_explorer(&explorer_with("quirks", json!(["a", 2])))), "quirks[1]: not a string");
        assert_eq!(refusal(parse_explorer(&explorer_with("start.passed", json!("x")))), "start.passed: not a list");
        assert_eq!(refusal(parse_explorer(&explorer_with("not_mapped", json!([[]])))), "not_mapped[0]: not a string");
    }

    #[test]
    fn the_checker_form_reads_its_five_fields() {
        let rows = parse_checker(&bytes(&checker())).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "play");
        assert_eq!((rows[0].highlights, rows[0].printed), (Highlights::One, Printed::Text));
        assert_eq!((rows[0].heading.as_str(), rows[0].reading.as_str()), ("AUDIO", "Language A"));
        assert_eq!((rows[1].highlights, rows[1].printed), (Highlights::Several, Printed::Icon));
        let mut v = checker();
        set(&mut v, "checks[1].highlights", json!("many"));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks[1].highlights: not one of one, none, several");
        set(&mut v, "checks[1].highlights", json!("none"));
        set(&mut v, "checks[1].id", json!("c12"));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks[1].id: not play or c and three digits");
        set(&mut v, "checks[1].id", json!("c001"));
        set(&mut v, "checks[0].printed", json!("photo"));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks[0].printed: not one of text, icon, none");
        set(&mut v, "checks[0].printed", json!("none"));
        set(&mut v, "checks[0].reading", json!("x".repeat(201)));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks[0].reading: over 200 characters");
        let empty = json!({"form": ANSWER_FORM, "role": "checker", "checks": []});
        assert_eq!(parse_checker(&bytes(&empty)).unwrap(), vec![]);
    }

    #[test]
    fn a_checker_id_that_comes_twice_is_a_bad_answer() {
        let mut v = checker();
        set(&mut v, "checks[1].id", json!("play"));
        assert_eq!(refusal(parse_checker(&bytes(&v))), "checks: an id comes twice");
        let mut r = reader();
        r["readings"] = json!([
            {"id": "c002", "printed": "text", "heading": "", "reading": ""},
            {"id": "c002", "printed": "none", "heading": "", "reading": ""}
        ]);
        assert_eq!(refusal(parse_reader(&bytes(&r))), "readings: an id comes twice");
    }

    #[test]
    fn the_reader_form_has_no_highlights() {
        let rows = parse_reader(&bytes(&reader())).unwrap();
        let want = ReadingRow {
            id: "c002".into(),
            printed: Printed::None,
            heading: "AUDIO".into(),
            reading: "Language B".into(),
        };
        assert_eq!(rows, vec![want]);
        let mut v = reader();
        set(&mut v, "readings[0].highlights", json!("one"));
        assert_eq!(
            refusal(parse_reader(&bytes(&v))),
            "readings[0]: keys differ (unknown: highlights; missing: none)"
        );
    }

    #[test]
    fn no_refusal_quotes_the_answers_text() {
        let secret = "made-up-secret-words";
        let mut cases: Vec<Vec<u8>> = vec![
            explorer_with("choices[0].label", json!(format!("{secret}\u{7}"))),
            explorer_with("choices[0].session", json!(secret)),
            explorer_with("choices[0].kind", json!(secret)),
            explorer_with("choices[0].label_shot", json!(secret)),
            explorer_with("start.seconds_to_menu", json!(secret)),
            explorer_with("form", json!(secret)),
            explorer_with("role", json!(secret)),
            explorer_with("blocker", json!([secret])),
            explorer_with("choices[0].section", json!(secret.repeat(20))),
        ];
        cases.push(format!("{secret} {{").into_bytes());
        for case in cases {
            let sentence = refusal(parse_explorer(&case));
            assert!(!sentence.contains(secret), "{sentence}");
        }
        let mut c = checker();
        set(&mut c, "checks[0].id", json!(secret));
        assert!(!refusal(parse_checker(&bytes(&c))).contains(secret));
    }
}
