//! The JSON files of a job, cleaned value by value for the problem report (PU-11). `clean` is one walk for all files;
//! the tables (`super::tables`) say which value may pass where, and in what form. What no row names stays out (PR-R1).

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Number, Value};

use super::lines::{count_cut, holds_address, holds_path, holds_path_or_mail, sentence, CUT};
use super::Cuts;
use crate::audio::pass::LEVEL_PREFIX;
use crate::disc::disc;
use crate::keep::Answers;
use crate::lang::wanted_languages;
use crate::lookup::discdb::DiscDbRecord;
use crate::naming::edition_label;
use crate::plan::movie::{by_database, is_theatrical};
use crate::plan::REFRESHED_IDENTITY;
use crate::robot::{Attrs, Scan};
use crate::settings::Settings;

pub use super::tables::TABLES;

/// The names of a cut that say nothing of who typed them (PR-R10), compared without case. Those that lazymkv itself
/// gives (`plan::movie::edition_of`) are among them.
pub const KNOWN_CUTS: [&str; 15] = [
    "Theatrical",
    "Theatrical Cut",
    "Director's Cut",
    "Extended",
    "Extended Cut",
    "Extended Edition",
    "Unrated",
    "Unrated Cut",
    "Final Cut",
    "Special Edition",
    "Ultimate Cut",
    "Ultimate Edition",
    "Remastered",
    "IMAX",
    "Black & White",
];

/// What stands for a typed name, before its number (PR-R10).
const TYPED_NAME: &str = "Typed name ";

/// What follows the number of a typed name that names the theatrical cut, so that lazymkv's rules still take it for one
/// (`plan::movie::is_theatrical`).
const THEATRICAL_END: &str = " Theatrical";
/// What stands before the name in the answer that calls a title a cut (`review_doc::cut_word`).
const CUT_ANSWER: &str = "cut ";

/// What stands for another disc's fingerprint, before its number (PR-R11).
const OTHER_DISC: &str = "disc-";

/// The longest word.
const WORD_MAX: usize = 64;

/// The longest sentence of `Pass::Rule`.
const RULE_MAX: usize = 500;

/// The longest name of the disc.
const DISC_MAX: usize = 200;

/// What may stand at one place of a JSON file, and how it is written. A value of another type than its pass takes is
/// taken out and counted. `null`, `true`, `false`, an empty text, an empty list and an empty object hold nothing, so
/// they pass at every place that a row names or leads to, but for `Blank` and `Out`. Only a text that is no `Word`
/// leaves its key behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// A number.
    Number,
    /// A word of lazymkv or of a tool: 1 to 64 of letters, digits, space and `_.,:+()/-`, but no path and no address.
    /// Any other text becomes an empty text, and is counted: its key stays, so that one odd name of a codec, such as
    /// `Mpeg4 AVC High@L4.1`, does not make the whole file unreadable. A number is taken out with its key.
    Word,
    /// A segment map or a list of numbers, of any length: digits and `,.:-+()`, and `#` for a title that has no map
    /// (`plan::kind::Group::key`).
    Segments,
    /// A sentence that lazymkv builds only from its own words and numbers: one line of up to 500 characters, but no
    /// path and no address. The row's comment names what writes it.
    Rule,
    /// A name from the disc or from TheDiscDB (PR-R3): its control characters are taken out, one that holds a path or
    /// an e-mail address is cut, and only its first 200 characters stay.
    Disc,
    /// Free text of lazymkv, through `lines::sentence` (PR-R6), and another disc's fingerprint in it as `OtherDisc`.
    Sentence,
    /// A time as whole seconds since the job began (PR-R7), or as milliseconds under a key that ends in `_ms`; never
    /// below 0.
    Time,
    /// The name of a cut (PR-R10): one of `KNOWN_CUTS`, or one that TheDiscDB gives (`Shared::take_discdb_cuts`), as it
    /// is written; any other as `Typed name 1` and so on, or as `Typed name 1 Theatrical` when it holds that word.
    Typed,
    /// The user's answer for an item of a review: a `Word`, but of `cut <name>` the name is `Typed`.
    Answer,
    /// A disc's fingerprint (PR-R11): the job's own as it is, any other as `disc-1` and so on.
    OtherDisc,
    /// A value that may not pass under a key that lazymkv's reader must find: an empty text, list or object, or
    /// `false`. A number is taken out, since a made-up one would mean something.
    Blank,
    /// Nothing: the key is taken out, with all that it holds. This is a ruling, so it is not counted.
    Out,
    /// A folder of the settings: this made-up one, when one is set.
    Folder(&'static str),
    /// The name of an audio level folder (`audio::pass::LEVEL_PREFIX`), without the folders above it.
    LevelFolder,
    /// A sentence of the plan's evidence (PR-R6): only the mark of a plan that was made again
    /// (`plan::REFRESHED_IDENTITY`) stays, without the rest of its sentence. Every other sentence is taken out, and not
    /// counted.
    MadeAgain,
    /// A subtitle stream of the text reader's summary: only one that was not read (`read` is `false`) stays. Any other
    /// is taken out with all that it holds, and not counted (PR-R8).
    Unread,
}

/// What may pass in one file (PU-11).
#[derive(Clone, Copy, Debug)]
pub struct Table {
    /// The file as the plan's table names it, without the folder of its title; `*.exit.json` for every exit file.
    pub file: &'static str,
    /// Each row is a path, such as `/plan/titles/*/key`, and what may stand there. `*` is one step: any key, or any
    /// place in a list; a number names one place. `**` is one or more steps and stands only at the end. The most exact
    /// row wins, wherever it stands: from the start of the path, a name before `*`, and `*` before `**`.
    pub rows: &'static [(&'static str, Pass)],
}

/// What the files of one report share, so that one thing has one name in all of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    /// When the job began, in seconds since the Unix epoch (PR-R7).
    pub began_unix: u64,
    /// The fingerprint of the job's own disc (PR-R11).
    pub own_disc: String,
    /// The private names that `lines::sentence` looks for.
    pub private: Vec<String>,
    /// The cuts' names that TheDiscDB gives, as it writes them and as `naming::edition_label` files them, in small
    /// letters.
    discdb_cuts: BTreeSet<String>,
    /// The other discs.
    discs: Numbers,
    /// The typed names, each as `naming::edition_label` files it, in small letters.
    typed: Numbers,
}

impl Shared {
    /// What is known before the first file: no disc and no typed name has a number yet.
    pub fn new(began_unix: u64, own_disc: &str, private: Vec<String>) -> Shared {
        Shared { began_unix, own_disc: own_disc.to_string(), private, ..Shared::default() }
    }

    /// Takes in what TheDiscDB calls the cuts of the disc, from one of its saved answers: a record
    /// (`thediscdb-hash.json`) or a list of them (`thediscdb-discid.json`). These names are public and nobody typed
    /// them, so they pass as they are. It has to be called before the first file is cleaned, or a name has two forms.
    /// An answer that lazymkv cannot read gives no names.
    pub fn take_discdb_cuts(&mut self, answer: &Value) {
        let records = answer.as_array().map_or(std::slice::from_ref(answer), Vec::as_slice);
        for record in records.iter().filter_map(|record| DiscDbRecord::deserialize(record).ok()) {
            // The same limits as for a `Disc` value; what they would change is no name to pass.
            let names = cuts_of(&record).into_iter().filter(|name| {
                !holds_path_or_mail(name) && !name.contains(char::is_control) && name.chars().count() <= DISC_MAX
            });
            self.discdb_cuts.extend(names.flat_map(|name| [name.to_lowercase(), filed(&name)]));
        }
    }

    /// `Pass::Typed`.
    fn typed_name(&mut self, name: &str) -> String {
        let known = KNOWN_CUTS.iter().any(|cut| cut.eq_ignore_ascii_case(name));
        // Not `filed(name)`: it would cut a long name short, and a typed one could go on where TheDiscDB's ends.
        if known || self.discdb_cuts.contains(&name.to_lowercase()) {
            return name.to_string();
        }
        if let Some(number) = numbered(name.strip_suffix(THEATRICAL_END).unwrap_or(name), TYPED_NAME) {
            self.typed.reserve(number);
            return name.to_string();
        }
        let end = if is_theatrical(Some(name)) { THEATRICAL_END } else { "" };
        format!("{TYPED_NAME}{}{end}", self.typed.of(filed(name)))
    }

    /// `Pass::OtherDisc`.
    fn other_disc(&mut self, fingerprint: &str) -> String {
        if fingerprint == self.own_disc {
            return fingerprint.to_string();
        }
        if let Some(number) = numbered(fingerprint, OTHER_DISC) {
            self.discs.reserve(number);
            return fingerprint.to_string();
        }
        format!("{OTHER_DISC}{}", self.discs.of(fingerprint.to_string()))
    }
}

/// The numbers that stand for names, from 1.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Numbers(BTreeMap<u32, Option<String>>);

impl Numbers {
    /// The number of a name; a new one takes the number after the highest.
    fn of(&mut self, name: String) -> u32 {
        if let Some((&number, _)) = self.0.iter().find(|(_, known)| known.as_ref() == Some(&name)) {
            return number;
        }
        let number = self.0.last_key_value().map_or(1, |(&last, _)| last + 1);
        self.0.insert(number, Some(name));
        number
    }

    /// Keeps a number that a file already has from being given to a name that comes after it.
    fn reserve(&mut self, number: u32) {
        self.0.entry(number).or_default();
    }
}

/// The table of a file, by the name that `Table::file` has.
pub fn table(file: &str) -> Option<&'static Table> {
    TABLES.iter().find(|table| table.file == file)
}

/// A file's value with only what its table lets pass (PR-R1). A key keeps its place among the others. A value that has
/// no row, or that does not fit its row, is taken out with its key and counted: as a path when it holds a path or an
/// address, else as unknown. Only a text that is no `Word` leaves its key, with an empty text. A key that no row names
/// is data too, so it passes only when it is a `Word`. No file here has a disc's fingerprint for a key.
pub fn clean(table: &Table, value: &Value, shared: &mut Shared, cuts: &mut Cuts) -> Value {
    Walk { shared, cuts, path: Vec::new(), missing: Vec::new() }.file(table, value).unwrap_or(Value::Null)
}

/// A file of JSON lines, `transitions.jsonl`, cleaned line by line. A line that is no object is dropped and counted:
/// the last one of a job that still runs can be cut.
pub fn clean_lines(table: &Table, text: &str, shared: &mut Shared, cuts: &mut Cuts) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match serde_json::from_str::<Value>(line) {
            Ok(value) if value.is_object() => {
                out.push_str(&clean(table, &value, shared, cuts).to_string());
                out.push('\n');
            }
            _ => count_cut(line, cuts),
        }
    }
    out
}

/// The paths of a file's values that no row names, each once, with `*` for a place in a list (PR-R1). A list or an
/// object that no row leads into is one path.
pub fn without_ruling(table: &Table, value: &Value) -> Vec<String> {
    let mut walk =
        Walk { shared: &mut Shared::default(), cuts: &mut Cuts::default(), path: Vec::new(), missing: Vec::new() };
    walk.file(table, value);
    walk.missing
}

/// A row that agrees with the path down to one value.
#[derive(Clone, Copy)]
struct Place {
    /// The row's whole path.
    path: &'static str,
    /// What of it is still to come; `/**` stays.
    rest: &'static str,
    /// Whether the row names this value, and not only one below it.
    names: bool,
    /// What the row lets pass.
    pass: Pass,
}

impl Place {
    /// The next step of the row's path, and what comes after it.
    fn next(&self) -> Option<(&'static str, &'static str)> {
        let steps = self.rest.strip_prefix('/')?;
        Some(steps.split_at(steps.find('/').unwrap_or(steps.len())))
    }

    /// The row one step further down, when it agrees with `step`.
    fn down(&self, step: &str) -> Option<Place> {
        let (next, rest) = self.next()?;
        match next {
            "**" => Some(Place { names: true, ..*self }),
            _ if next == "*" || next == step => Some(Place { rest, names: rest.is_empty(), ..*self }),
            _ => None,
        }
    }
}

/// How exact a row's path is, step by step: a name, then `*`, then `**`.
fn exactness(path: &str) -> impl Iterator<Item = u8> + '_ {
    path.split('/').skip(1).map(|step| match step {
        "**" => 0,
        "*" => 1,
        _ => 2,
    })
}

/// One file on its way through its table.
struct Walk<'a> {
    shared: &'a mut Shared,
    cuts: &'a mut Cuts,
    /// The steps down to the value at hand, `*` for a place in a list.
    path: Vec<String>,
    /// The paths that no row names.
    missing: Vec<String>,
}

impl Walk<'_> {
    /// The whole file.
    fn file(&mut self, table: &Table, value: &Value) -> Option<Value> {
        let rows = table.rows.iter();
        let places: Vec<Place> =
            rows.map(|&(path, pass)| Place { path, rest: path, names: path.is_empty(), pass }).collect();
        self.value(&places, value)
    }

    /// One value, with the rows that agree with the path down to it; None when it is taken out.
    fn value(&mut self, places: &[Place], value: &Value) -> Option<Value> {
        let named = places.iter().filter(|place| place.names);
        let row = named.max_by(|a, b| exactness(a.path).cmp(exactness(b.path)));
        let pass = row.map(|row| row.pass);
        // Rows below this value are more exact than a `**` from above it.
        let goes_on = row.is_some_and(|row| row.rest == "/**") && places.iter().any(|place| !place.names);
        match pass {
            Some(Pass::Out | Pass::Blank) if goes_on && (value.is_object() || value.is_array()) => {}
            Some(Pass::Out) => return None,
            Some(Pass::Unread) if value.get("read") != Some(&Value::Bool(false)) => return None,
            Some(Pass::Blank) => return self.blank(value),
            _ => {}
        }
        let leads_on = places.iter().any(|place| !place.rest.is_empty());
        match (value, pass) {
            (Value::Null | Value::Bool(_), _) if !places.is_empty() => Some(value.clone()),
            (Value::Array(list), _) if leads_on || (list.is_empty() && pass.is_some()) => {
                let mut kept = Vec::with_capacity(list.len());
                for (at, item) in list.iter().enumerate() {
                    kept.extend(self.below(places, &at.to_string(), "*", item));
                }
                Some(Value::Array(kept))
            }
            (Value::Object(fields), _) if leads_on || (fields.is_empty() && pass.is_some()) => {
                let mut kept = Map::with_capacity(fields.len());
                for (key, field) in fields {
                    if let Some(field) = self.field(places, key, field) {
                        kept.insert(key.clone(), field);
                    }
                }
                Some(Value::Object(kept))
            }
            (Value::Number(number), Some(pass)) => self.number(pass, number),
            (Value::String(text), Some(pass)) => self.text(pass, text),
            _ => {
                let path: String = self.path.iter().flat_map(|step| ["/", step]).collect();
                if !self.missing.contains(&path) {
                    self.missing.push(path);
                }
                match value {
                    Value::String(text) => self.taken_out(text),
                    _ => self.unknown(),
                }
            }
        }
    }

    /// A value one step further down: `step` in the rows, `shown` in the paths of `without_ruling`.
    fn below(&mut self, places: &[Place], step: &str, shown: &str, value: &Value) -> Option<Value> {
        let below: Vec<Place> = places.iter().filter_map(|place| place.down(step)).collect();
        self.path.push(shown.to_string());
        let kept = self.value(&below, value);
        self.path.pop();
        kept
    }

    /// A field of an object. A key that a row spells out is lazymkv's or a tool's own; any other key is data.
    fn field(&mut self, places: &[Place], key: &str, value: &Value) -> Option<Value> {
        let spelled = places.iter().any(|place| place.next().is_some_and(|(next, _)| next == key));
        let agrees = places.iter().any(|place| place.down(key).is_some());
        if !spelled && agrees && !is_word(key) {
            return self.taken_out(key);
        }
        self.below(places, key, key, value)
    }

    /// A value that is taken out and counted.
    fn unknown(&mut self) -> Option<Value> {
        self.cuts.unknown += 1;
        None
    }

    /// A text that is taken out and counted: as a path when it holds a path or an address, else as unknown.
    fn taken_out(&mut self, text: &str) -> Option<Value> {
        if is_private_shape(text) {
            self.cuts.paths += 1;
            return None;
        }
        self.unknown()
    }

    /// The text when it fits its pass.
    fn when(&mut self, fits: bool, text: &str) -> Option<Value> {
        if fits {
            Some(Value::from(text))
        } else {
            self.taken_out(text)
        }
    }

    /// `Pass::Blank`.
    fn blank(&mut self, value: &Value) -> Option<Value> {
        match value {
            Value::Null => Some(Value::Null),
            Value::Bool(_) => Some(Value::Bool(false)),
            Value::Number(_) => self.unknown(),
            Value::String(_) => Some(Value::from("")),
            Value::Array(_) => Some(Value::Array(Vec::new())),
            Value::Object(_) => Some(Value::Object(Map::new())),
        }
    }

    /// A number under its pass.
    fn number(&mut self, pass: Pass, number: &Number) -> Option<Value> {
        match pass {
            Pass::Number => Some(Value::Number(number.clone())),
            Pass::Time => {
                let in_ms = self.path.last().is_some_and(|key| key.ends_with("_ms"));
                let began = self.shared.began_unix.saturating_mul(if in_ms { 1000 } else { 1 });
                let since = match number.as_u64() {
                    Some(time) => time.saturating_sub(began),
                    // A cast to u64 takes the whole part, and 0 for less than 0.
                    None => (number.as_f64()? - began as f64) as u64,
                };
                Some(Value::from(since))
            }
            _ => self.unknown(),
        }
    }

    /// A text under its pass.
    fn text(&mut self, pass: Pass, text: &str) -> Option<Value> {
        if text.is_empty() {
            return Some(Value::from(text));
        }
        match pass {
            Pass::Word => self.when(is_word(text), text).or_else(|| Some(Value::from(""))),
            Pass::Segments => self.when(text.bytes().all(|c| c.is_ascii_digit() || b",.:-+()#".contains(&c)), text),
            Pass::Rule => {
                let is_line = text.len() <= RULE_MAX && text.bytes().all(|c| c == b' ' || c.is_ascii_graphic());
                self.when(is_line && !is_private_shape(text), text)
            }
            Pass::Disc => Some(Value::from(self.disc_name(text))),
            Pass::Sentence => Some(Value::from(self.sentence(text))),
            Pass::Typed => Some(Value::from(self.shared.typed_name(text))),
            Pass::Answer => match text.strip_prefix(CUT_ANSWER) {
                Some(name) => Some(Value::from(format!("{CUT_ANSWER}{}", self.shared.typed_name(name.trim())))),
                None => self.text(Pass::Word, text),
            },
            Pass::OtherDisc => Some(Value::from(self.shared.other_disc(text))),
            Pass::Folder(folder) => Some(Value::from(folder)),
            Pass::LevelFolder => {
                let name = text.rsplit(['/', '\\']).next().unwrap_or_default();
                let streams = name.strip_prefix(LEVEL_PREFIX).unwrap_or_default();
                let fits = !streams.is_empty() && streams.bytes().all(|c| c.is_ascii_digit() || c == b'-');
                if fits { Some(Value::from(name)) } else { self.taken_out(text) }
            }
            Pass::MadeAgain => text.starts_with(REFRESHED_IDENTITY).then(|| Value::from(REFRESHED_IDENTITY)),
            Pass::Number | Pass::Time | Pass::Blank | Pass::Out | Pass::Unread => self.taken_out(text),
        }
    }

    /// `Pass::Sentence`. When another disc lies in the drive, the engine's message holds its fingerprint
    /// (`steps::snapshot_aside`), so each one is written as `Pass::OtherDisc` writes it (PR-R11). A fingerprint has 32
    /// digits and capitals; the sum of an audio track has small letters.
    fn sentence(&mut self, text: &str) -> String {
        let is_end = |c: char| !c.is_ascii_alphanumeric();
        let mut out = String::with_capacity(text.len());
        for piece in sentence(text, &self.shared.private, self.cuts).split_inclusive(is_end) {
            let word = piece.trim_end_matches(is_end);
            if word.len() == 32 && word.bytes().all(|c| matches!(c, b'0'..=b'9' | b'A'..=b'F')) {
                out.push_str(&self.shared.other_disc(word));
                out.push_str(&piece[word.len()..]);
            } else {
                out.push_str(piece);
            }
        }
        out
    }

    /// `Pass::Disc`. The path and the e-mail address are looked for in what would be written, since a control character
    /// can hide one. No other address is looked for: MakeMKV's `Main10@L5.1` has the shape of one.
    fn disc_name(&mut self, text: &str) -> String {
        let name: String = text.chars().filter(|c| !c.is_control()).collect();
        if holds_path_or_mail(&name) {
            self.cuts.paths += 1;
            return CUT.to_string();
        }
        match name.char_indices().nth(DISC_MAX) {
            Some((end, _)) => {
                self.cuts.unknown += 1;
                name[..end].to_string()
            }
            None => name,
        }
    }
}

/// Whether a text has the shape of `Pass::Word`.
fn is_word(text: &str) -> bool {
    (1..=WORD_MAX).contains(&text.len())
        && text.bytes().all(|c| c.is_ascii_alphanumeric() || b" _.,:+()/-".contains(&c))
        && !is_private_shape(text)
}

/// Whether a text holds a path or an address. A single slash inside a word is none, as in `AVC/H.264/MPEG-4p10`.
fn is_private_shape(text: &str) -> bool {
    text.contains("//") || holds_path(text, false) || holds_address(text)
}

/// A cut's name as it is compared: as typed and as filed it is one name, and so are two that differ only in case, since
/// lazymkv takes both for one cut (`plan::movie::edition_names`).
fn filed(name: &str) -> String {
    edition_label(name).to_lowercase()
}

/// The names that TheDiscDB's record gives the cuts of a film. The plan's own rule finds them
/// (`plan::movie::by_database`), on a scan made up of nothing but the record's main movies.
fn cuts_of(record: &DiscDbRecord) -> Vec<String> {
    let numbers: Vec<u32> = record.main_movies().iter().map(|title| title.index).collect();
    let titles = numbers.iter().map(|&number| (number, Attrs::default())).collect();
    let Ok(disc) = disc(&Scan { titles, ..Scan::default() }) else {
        return Vec::new();
    };
    let matches = numbers.iter().map(|&number| (number, number)).collect();
    // The answers change which title is ripped for a cut, not what the record calls it.
    let answers = Answers::before_choices(&Settings::default());
    let plan = by_database(record, &matches, &disc, &[], &wanted_languages(None), &BTreeSet::new(), &answers);
    plan.into_iter().flat_map(|plan| plan.features).filter_map(|feature| feature.edition).collect()
}

/// The number in a text that this module wrote in place of another: `head` and a number. Such a text passes as it is,
/// so that a replay can clean its own results and compare them with the report's.
fn numbered(text: &str, head: &str) -> Option<u32> {
    let number = text.strip_prefix(head)?;
    let fits = (1..=4).contains(&number.len()) && number.bytes().all(|c| c.is_ascii_digit());
    if fits && !number.starts_with('0') { number.parse().ok() } else { None }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use serde::de::DeserializeOwned;
    use serde::Serialize;
    use serde_json::json;

    use super::*;
    use crate::audio::report::FolderJson;
    use crate::decision::FileDecision;
    use crate::job::{new_job, reduce, Action, Event, FailureClass, OutputCause, State, Tool};
    use crate::keep::{todays_answers, PassesFile};
    use crate::lookup::discdb::{parse_discid, parse_dischash};
    use crate::plan::movie::{edition_of, is_theatrical, Suffix};
    use crate::plan::tv::{assign, SeasonSession};
    use crate::plan::Plan;
    use crate::reconcile;
    use crate::record::{JobRecord, Transition};
    use crate::recording::files::{FfprobeStreams, FileHeader, Meta, OcrSummary, SubsIndexEntry, Summary};
    use crate::recording::header::file_header;
    use crate::remembered::{Overrides, Remembered, TitleRole};
    use crate::settings::is_absolute_root;
    use crate::subtitle::text::SubsJson;
    use crate::verify::VerifyReport;

    /// When the made-up job began.
    const BEGAN: u64 = 1_792_800_000;
    /// The made-up job's own disc, and two others of its season.
    const OWN: &str = "0123456789ABCDEF0123456789ABCDEF";
    const OTHER: &str = "AAAABBBBCCCCDDDDAAAABBBBCCCCDDDD";
    const THIRD: &str = "1111222233334444111122223333FFFF";

    fn shared() -> Shared {
        Shared::new(BEGAN, OWN, vec!["Zqpers".to_string(), "Zqtmdb Title".to_string()])
    }

    /// The table of a file.
    fn rows_of(file: &str) -> &'static Table {
        table(file).unwrap_or_else(|| panic!("{file} has no table"))
    }

    /// A file cleaned with its own table, and what was counted.
    fn cleaned(file: &str, value: &Value) -> (Value, Cuts) {
        let mut cuts = Cuts::default();
        (clean(rows_of(file), value, &mut shared(), &mut cuts), cuts)
    }

    /// One value at `/value`, cleaned with a table of one row; None when it is taken out.
    fn one(pass: Pass, value: Value) -> (Option<Value>, Cuts) {
        let rows: &'static [(&'static str, Pass)] = Box::leak(Box::new([("/value", pass)]));
        let mut cuts = Cuts::default();
        let out = clean(&Table { file: "test.json", rows }, &json!({ "value": value }), &mut shared(), &mut cuts);
        (out.get("value").cloned(), cuts)
    }

    /// The value passes `pass` as it is, and nothing is counted.
    fn passes(pass: Pass, value: Value) {
        assert_eq!(one(pass, value.clone()), (Some(value), Cuts::default()), "{pass:?}");
    }

    /// The value passes `pass` as `want`, and nothing is counted.
    fn becomes(pass: Pass, value: Value, want: Value) {
        assert_eq!(one(pass, value.clone()), (Some(want), Cuts::default()), "{pass:?} {value}");
    }

    /// The value is taken out by `pass` and counted as unknown.
    fn stays_out(pass: Pass, value: Value) {
        assert_eq!(one(pass, value.clone()), (None, Cuts { unknown: 1, ..Cuts::default() }), "{pass:?} {value}");
    }

    /// The value is taken out by `pass` as a path or an address.
    fn is_a_path(pass: Pass, value: Value) {
        assert_eq!(one(pass, value.clone()), (None, Cuts { paths: 1, ..Cuts::default() }), "{pass:?} {value}");
    }

    /// The text is no word: its key stays with an empty text, and `cuts` is counted.
    fn is_no_word(text: &str, cuts: Cuts) {
        assert_eq!(one(Pass::Word, json!(text)), (Some(json!("")), cuts), "{text}");
    }

    /// A table with these rows.
    fn made(rows: &'static [(&'static str, Pass)]) -> Table {
        Table { file: "test.json", rows }
    }

    // ------------------------------------------------------------------ each pass

    #[test]
    fn a_number_passes_and_a_text_does_not() {
        for value in [json!(0), json!(-3), json!(0.85), json!(18_446_744_073_709_551_615_u64)] {
            passes(Pass::Number, value);
        }
        stays_out(Pass::Number, json!("12"));
        stays_out(Pass::Number, json!("Zq line"));
        stays_out(Pass::Number, json!([1]));
    }

    #[test]
    fn a_word_is_short_and_has_only_the_characters_of_a_word() {
        for word in ["subtitle_ambiguous", "DTS-HD MA", "HEVC/H.265/MPEG-H", "DTS:X", "5.1(side)", "00800.mpls(1)"] {
            passes(Pass::Word, json!(word));
        }
        passes(Pass::Word, json!(OWN));
        passes(Pass::Word, json!("a".repeat(64)));
        is_no_word(&"a".repeat(65), Cuts { unknown: 1, ..Cuts::default() });
        for text in ["Zq's", "Zq\"x", "Zé", "a\nb", "a\tb", "{Zq}"] {
            is_no_word(text, Cuts { unknown: 1, ..Cuts::default() });
        }
        stays_out(Pass::Word, json!(7));
    }

    /// One odd name of a codec does not cost the whole `state.json`.
    #[test]
    fn a_record_with_a_text_that_is_no_word_still_reads() {
        let mut job = state();
        let codec = &mut job["titles"][0]["decision"]["audio"]["kept"][0]["codec"];
        codec["display"] = json!("Mpeg4 AVC High@L4.1");
        let (out, cuts) = cleaned("state.json", &job);
        // It has the shape of `user@machine`, so it counts among the addresses.
        assert_eq!(cuts.paths, cleaned("state.json", &state()).1.paths + 1);
        let read: JobRecord = serde_json::from_value(out.clone()).unwrap();
        let kept = &read.titles[0].decision.as_ref().unwrap().audio.kept[0];
        assert_eq!((kept.codec.display.as_str(), kept.file_codec.display.as_str()), ("", "TrueHD"));
        assert!(!out.to_string().contains("High@L4.1"));
    }

    #[test]
    fn a_path_or_an_address_is_no_word_and_no_rule() {
        for text in [
            "C:/Zq/x",
            "//zqnas/share",
            "/Users/Zqpers/x",
            "see /mnt/Zq",
            "Zq//zqnas/x",
            "192.168.17.4",
            "C:\\Zq\\x",
            "ask zq@example.org",
        ] {
            is_no_word(text, Cuts { paths: 1, ..Cuts::default() });
            is_a_path(Pass::Rule, json!(text));
        }
    }

    #[test]
    fn segments_are_digits_of_any_length() {
        passes(Pass::Segments, json!("1,2,(3,4),5-29"));
        passes(Pass::Segments, json!("01:1-29"));
        passes(Pass::Segments, json!("#7"));
        passes(Pass::Segments, json!("123,".repeat(150)));
        stays_out(Pass::Segments, json!("1,2,Zq"));
        stays_out(Pass::Segments, json!("1 2"));
    }

    #[test]
    fn a_rule_is_one_line_of_at_most_500_characters() {
        let line = "derived forced-only stream of stream 3 (flags 4096 and 2048; 8.7 \"Set aside first\")";
        passes(Pass::Rule, json!(line));
        passes(Pass::Rule, json!("a".repeat(500)));
        stays_out(Pass::Rule, json!("a".repeat(501)));
        stays_out(Pass::Rule, json!("one\ntwo"));
        stays_out(Pass::Rule, json!("Zqé"));
    }

    #[test]
    fn a_name_of_the_disc_passes_without_control_characters_and_without_a_path() {
        for name in ["ZQ_FILM_2", "Zq's Film: “Two”", "V/H/S", "Žq"] {
            passes(Pass::Disc, json!(name));
        }
        becomes(Pass::Disc, json!("Zq\u{7}\r\nFilm"), json!("ZqFilm"));
        let (kept, cuts) = one(Pass::Disc, json!("é".repeat(201)));
        assert_eq!((kept, cuts), (Some(json!("é".repeat(200))), Cuts { unknown: 1, ..Cuts::default() }));
        let cut = (Some(json!(CUT)), Cuts { paths: 1, ..Cuts::default() });
        for path in ["C:\\Users\\Zqpers\\x", "\\\\zqnas\\x", "/Users/Zqpers", "C:\u{7}\\Users\\Zq", "https://zq.org"] {
            assert_eq!(one(Pass::Disc, json!(path)), cut, "{path}");
        }
        for name in ["Zq AC/DC", "Dolby Digital 5.1", "Zq: The Film"] {
            passes(Pass::Disc, json!(name));
        }
        stays_out(Pass::Disc, json!(4));
    }

    #[test]
    fn a_name_of_the_disc_with_an_e_mail_address_is_cut_and_a_codecs_name_is_not() {
        let cut = (Some(json!(CUT)), Cuts { paths: 1, ..Cuts::default() });
        for text in [
            "zq.person@zqmail.example",
            "ripped by zq.person@zqmail.example, 2",
            "Zq <zq+1@mail.zqmail.co.uk>",
            "zq@zqmail.xn--p1ai",
            "Main10@L5.1 zq@zqmail.example",
            "zq@\u{7}zqmail.example",
        ] {
            assert_eq!(one(Pass::Disc, json!(text)), cut, "{text}");
        }
        for name in ["Main10@L5.1", "Main@L4.1@High", "MpegH HEVC Main10@L5.1 (dvhe.07.06 BL+MEL+RPU)", "Zq @ Home"] {
            passes(Pass::Disc, json!(name));
        }
    }

    #[test]
    fn a_sentence_loses_its_paths_pieces_and_names() {
        let (kept, cuts) = one(Pass::Sentence, json!("cannot write for Zqpers: \"Zq x\" to C:\\Zq\\x (os error 5)"));
        assert_eq!(kept, Some(json!("cannot write for [cut]: [cut] to [cut] (os error 5)")));
        assert_eq!(cuts, Cuts { paths: 1, names: 1, unknown: 1 });
        passes(Pass::Sentence, json!("the drive did not answer in 120 s"));
        stays_out(Pass::Sentence, json!(5));
    }

    #[test]
    fn times_count_from_the_start_of_the_job() {
        becomes(Pass::Time, json!(BEGAN + 95), json!(95));
        becomes(Pass::Time, json!(BEGAN), json!(0));
        becomes(Pass::Time, json!(BEGAN - 40_000), json!(0));
        becomes(Pass::Time, json!(BEGAN as f64 + 7.6), json!(7));
        stays_out(Pass::Time, json!("2026-12-27"));
        let table = made(&[("/started_ms", Pass::Time), ("/started_unix", Pass::Time)]);
        let value = json!({ "started_ms": BEGAN * 1000 + 1234, "started_unix": BEGAN + 1 });
        let out = clean(&table, &value, &mut shared(), &mut Cuts::default());
        assert_eq!(out, json!({ "started_ms": 1234, "started_unix": 1 }));
    }

    /// The names that lazymkv itself gives a cut say nothing of who runs it.
    #[test]
    fn every_name_that_a_label_gives_a_cut_is_known() {
        let language = Suffix::Language("jpn".to_string());
        let other = Suffix::Other("DC".to_string());
        let all = [Suffix::None, Suffix::R, Suffix::Ur, Suffix::Ext, Suffix::Narrative, language, other];
        // A new suffix does not compile here, and then belongs in the list above.
        for suffix in &all {
            match suffix {
                Suffix::None | Suffix::R | Suffix::Ur | Suffix::Ext => {}
                Suffix::Narrative | Suffix::Language(_) | Suffix::Other(_) => {}
            }
        }
        let names: Vec<&str> = all.iter().filter_map(edition_of).collect();
        assert_eq!(names, ["Theatrical Cut", "Theatrical Cut", "Unrated Cut", "Extended Cut"]);
        for name in names {
            assert!(KNOWN_CUTS.contains(&name), "{name}");
            passes(Pass::Typed, json!(name));
        }
    }

    #[test]
    fn a_typed_name_is_a_number_and_a_known_cut_is_itself() {
        let table = made(&[("/*", Pass::Typed)]);
        let names =
            json!(["Zq's own cut", "director's cut", "Zq other", "Zq's own cut", "ZQ'S OWN CUT", "IMAX", null]);
        let mut shared = shared();
        let mut cuts = Cuts::default();
        let want =
            json!(["Typed name 1", "director's cut", "Typed name 2", "Typed name 1", "Typed name 1", "IMAX", null]);
        assert_eq!(clean(&table, &names, &mut shared, &mut cuts), want);
        assert_eq!(clean(&table, &json!(["Zq other"]), &mut shared, &mut cuts), json!(["Typed name 2"]));
        assert_eq!(cuts, Cuts::default());
        stays_out(Pass::Typed, json!(3));
    }

    /// The name can be of characters that a `Word` has, so only `Answer` keeps it out.
    #[test]
    fn a_name_typed_in_an_answer_is_the_same_number_as_the_cut_it_names() {
        let mut file = review();
        let named = &mut file["reviews"][0]["named"];
        for (at, word) in [
            "cut Zq own cut", "cut", "cut  Extended ", "feature", "movie 900202", "cut C:\\Zq\\x", "cut zq@zq.example",
        ]
        .iter()
        .enumerate()
        {
            named[format!("t0{} title", at + 1)] = json!(word);
        }
        let (mut shared, mut cuts) = (shared(), Cuts::default());
        let out = clean(rows_of("review.json"), &file, &mut shared, &mut cuts);
        assert_eq!(out["overrides"]["titles"][0]["edition"], json!("Typed name 1"));
        let want = json!({
            "t00-00800 audio 1": "commentary", "t00-00800 title": "cut Typed name 1", "t01 title": "cut Typed name 2",
            "t02 title": "cut", "t03 title": "cut Extended", "t04 title": "feature", "t05 title": "movie 900202",
            "t06 title": "cut Typed name 3", "t07 title": "cut Typed name 4",
        });
        assert_eq!((&out["reviews"][0]["named"], &cuts), (&want, &Cuts::default()));
        let again = clean(rows_of("review.json"), &out, &mut Shared::new(0, OWN, Vec::new()), &mut cuts);
        assert_eq!(again["reviews"][0]["named"], want);
    }

    /// The name as it was typed and as it was filed (`naming::edition_label`) is one name.
    #[test]
    fn a_typed_name_has_the_same_number_as_the_name_in_the_library() {
        let table = made(&[("/*", Pass::Typed)]);
        let out = clean(&table, &json!(["Zq: a [cut]", "Zq - a cut"]), &mut shared(), &mut Cuts::default());
        assert_eq!(out, json!(["Typed name 1", "Typed name 1"]));
    }

    /// `plan::assigned_feature` asks `is_theatrical` of the name, so a name that stands for another answers alike.
    #[test]
    fn a_typed_name_with_the_word_theatrical_keeps_the_word() {
        let mut answers = review();
        let names = ["Zq Theatrical Version", "Zq's own cut", "ZQ THEATRICAL VERSION", "Zq Theatrically Longer"];
        answers["overrides"]["titles"] = names
            .iter()
            .enumerate()
            .map(|(title, name)| json!({ "title": title, "role": "cut", "edition": name }))
            .collect();
        let theatrical = |file: &Value| {
            let read: Overrides = serde_json::from_value(file["overrides"].clone()).unwrap();
            let editions = read.titles.iter().map(|entry| match &entry.role {
                TitleRole::Cut { edition } => is_theatrical(Some(edition.as_str())),
                _ => panic!("every title is a cut"),
            });
            editions.collect::<Vec<bool>>()
        };
        let editions = |file: &Value| {
            let titles = file["overrides"]["titles"].as_array().unwrap();
            titles.iter().map(|title| title["edition"].clone()).collect::<Vec<Value>>()
        };
        let (mut shared, mut cuts) = (shared(), Cuts::default());
        let once = clean(rows_of("review.json"), &answers, &mut shared, &mut cuts);
        assert_eq!(
            editions(&once),
            ["Typed name 1 Theatrical", "Typed name 2", "Typed name 1 Theatrical", "Typed name 3"].map(Value::from)
        );
        assert_eq!(theatrical(&answers), [true, false, true, false]);
        assert_eq!(theatrical(&once), theatrical(&answers));
        let again = clean(rows_of("review.json"), &once, &mut Shared::new(0, OWN, Vec::new()), &mut cuts);
        assert_eq!(again, once);
        assert_eq!(cuts, Cuts::default());

        let mut job = state();
        job["titles"][0]["decision"]["edition"] = json!("Zq Theatrical Version");
        let mut known = remembered();
        known["titles"][0]["role"]["edition"] = json!("Zq Theatrical Version");
        let job = clean(rows_of("state.json"), &job, &mut shared, &mut cuts);
        let known = clean(rows_of("remembered.json"), &known, &mut shared, &mut cuts);
        assert_eq!(job["titles"][0]["decision"]["edition"], json!("Typed name 1 Theatrical"));
        assert_eq!(known["titles"][0]["role"]["edition"], json!("Typed name 1 Theatrical"));
    }

    /// A made-up answer of TheDiscDB for a film with these main movies.
    fn discdb_film(items: &[&str]) -> Value {
        let titles: Vec<Value> = items
            .iter()
            .enumerate()
            .map(|(index, item)| json!({ "index": index, "item": { "title": item, "type": "MainMovie" } }))
            .collect();
        json!({ "media": { "title": "Zq Film", "external_ids": {} }, "titles": titles })
    }

    /// What TheDiscDB calls a cut is public, and nobody typed it.
    #[test]
    fn a_cut_that_thediscdb_names_passes_as_it_is() {
        let mut job = state();
        job["plan"]["titles"][0]["role"]["edition"] = json!("The Final Cut");
        job["titles"][0]["decision"]["edition"] = json!("The Final Cut");
        let mut answers = review();
        answers["overrides"]["titles"][0]["edition"] = json!("the final cut");
        let editions = |shared: &mut Shared| {
            let mut cuts = Cuts::default();
            let job = clean(rows_of("state.json"), &job, shared, &mut cuts);
            let answers = clean(rows_of("review.json"), &answers, shared, &mut cuts);
            [
                job["plan"]["titles"][0]["role"]["edition"].clone(),
                job["titles"][0]["decision"]["edition"].clone(),
                answers["overrides"]["titles"][0]["edition"].clone(),
            ]
        };
        assert_eq!(editions(&mut shared()), [json!("Typed name 1"), json!("Typed name 1"), json!("Typed name 1")]);
        let film = discdb_film(&["Zq Film", "Zq Film (The Final Cut)"]);
        for answer in [film.clone(), json!([discdb_film(&["Zq Film"]), film])] {
            let mut shared = shared();
            shared.take_discdb_cuts(&answer);
            assert_eq!(editions(&mut shared), [json!("The Final Cut"), json!("The Final Cut"), json!("the final cut")]);
        }
    }

    #[test]
    fn only_a_cuts_name_from_thediscdb_is_taken_for_one() {
        let table = made(&[("/*", Pass::Typed)]);
        let long = "The Longest Zq Cut That Was Ever Made For Anyone";
        let mut film = discdb_film(&["Zq Film - The Final Cut", long, "C:\\Zq\\x", "zq@zqmail.example"]);
        film["titles"][1]["item"]["title"] = json!(format!("Zq Film: {long}"));
        let extra = json!({ "index": 9, "item": { "title": "Zq Extra", "type": "Extra" } });
        film["titles"].as_array_mut().unwrap().push(extra);
        let mut shared = shared();
        for answer in [film, json!(null), json!([]), json!("Zq"), json!([{ "titles": "Zq" }])] {
            shared.take_discdb_cuts(&answer);
        }
        let filed = edition_label(long);
        assert!(filed.len() < long.len());
        // The last ones start as the filed form of the long name does, or are no cut's name of TheDiscDB at all.
        let names = json!([long, filed, format!("{filed} by Zqpers"), "Zq Film", "Zq Extra", "Final", "C:\\Zq\\x"]);
        let want = json!([
            long, filed, "Typed name 1", "Typed name 2", "Typed name 3", "Typed name 4", "Typed name 5",
        ]);
        assert_eq!(clean(&table, &names, &mut shared, &mut Cuts::default()), want);
        let mail = clean(&table, &json!(["zq@zqmail.example"]), &mut shared, &mut Cuts::default());
        assert_eq!(mail, json!(["Typed name 6"]));
        for head in ["dischash-", "discid-"] {
            for (_, text) in answers(head) {
                shared.take_discdb_cuts(&serde_json::from_str(&text).unwrap());
            }
        }
    }

    #[test]
    fn a_number_that_a_file_already_has_is_not_given_again() {
        let typed = made(&[("/*", Pass::Typed)]);
        let clean_once = |table: &Table, value: Value| clean(table, &value, &mut shared(), &mut Cuts::default());
        assert_eq!(
            clean_once(&typed, json!(["Typed name 1", "Zq other cut", "Typed name 1"])),
            json!(["Typed name 1", "Typed name 2", "Typed name 1"])
        );
        assert_eq!(
            clean_once(&typed, json!(["Typed name 3 Theatrical", "Zq other cut", "..."])),
            json!(["Typed name 3 Theatrical", "Typed name 4", "Typed name 5"])
        );
        assert_eq!(
            clean_once(&typed, json!(["Typed name 0", "Typed name 01", "Typed name 1 Zq", "Typed name  Theatrical"])),
            json!(["Typed name 1", "Typed name 2", "Typed name 3", "Typed name 4 Theatrical"])
        );
        let discs = made(&[("/*", Pass::OtherDisc)]);
        assert_eq!(clean_once(&discs, json!(["disc-1", OTHER, OWN])), json!(["disc-1", "disc-2", OWN]));
    }

    #[test]
    fn another_disc_in_a_sentence_is_a_number_too() {
        let table = made(&[("/*", Pass::Sentence)]);
        let sum = "0f343b0931126a20f133d67c2b018a3b";
        let texts = json!([format!("the disc's fingerprint {OTHER} differs from the job's {OWN}"), OTHER, sum]);
        let want = json!([format!("the disc's fingerprint disc-1 differs from the job's {OWN}"), "disc-1", sum]);
        assert_eq!(clean(&table, &texts, &mut shared(), &mut Cuts::default()), want);
    }

    #[test]
    fn another_disc_is_a_number_and_the_own_disc_is_itself() {
        let table = made(&[("/*", Pass::OtherDisc)]);
        let mut shared = shared();
        let out = clean(&table, &json!([OTHER, OWN, THIRD, OTHER]), &mut shared, &mut Cuts::default());
        assert_eq!(out, json!(["disc-1", OWN, "disc-2", "disc-1"]));
        assert_eq!(clean(&table, &json!([THIRD]), &mut shared, &mut Cuts::default()), json!(["disc-2"]));
        stays_out(Pass::OtherDisc, json!(3));
    }

    #[test]
    fn a_blank_keeps_its_key_and_its_kind_and_never_writes_a_number() {
        becomes(Pass::Blank, json!("Zq"), json!(""));
        becomes(Pass::Blank, json!(["Zq", 4]), json!([]));
        becomes(Pass::Blank, json!({ "Zq": 4 }), json!({}));
        becomes(Pass::Blank, json!(true), json!(false));
        passes(Pass::Blank, Value::Null);
        stays_out(Pass::Blank, json!(1913));
    }

    #[test]
    fn what_is_out_goes_with_all_that_it_holds_and_is_not_counted() {
        let deep = json!({ "Zq": { "x": "Zq" } });
        for value in [json!("Zq"), json!(1913), json!(true), Value::Null, json!(["Zq"]), deep] {
            assert_eq!(one(Pass::Out, value), (None, Cuts::default()));
        }
    }

    #[test]
    fn a_set_folder_becomes_the_made_up_one() {
        becomes(Pass::Folder("/report/movies"), json!("\\\\zqnas\\Zq\\films"), json!("/report/movies"));
        passes(Pass::Folder("/report/movies"), Value::Null);
        stays_out(Pass::Folder("/report/movies"), json!(3));
    }

    #[test]
    fn a_level_folder_keeps_its_last_part_only_with_its_own_shape() {
        passes(Pass::LevelFolder, json!("audio-levels-20ms-2-1-3-4"));
        becomes(Pass::LevelFolder, json!("C:\\Zq\\t00\\audio-levels-20ms-2-1"), json!("audio-levels-20ms-2-1"));
        becomes(Pass::LevelFolder, json!("/Users/Zq/audio-levels-20ms-1"), json!("audio-levels-20ms-1"));
        is_a_path(Pass::LevelFolder, json!("C:\\Zq\\Zqfolder"));
        for text in ["audio-levels-20ms-", "audio-levels-20ms-1-Zq", "Zqaudio-levels-20ms-1"] {
            stays_out(Pass::LevelFolder, json!(text));
        }
    }

    #[test]
    fn only_the_mark_of_a_plan_made_again_is_left_of_the_evidence() {
        let sentences = json!(["Zq says so", format!("{REFRESHED_IDENTITY}Zqtmdb Title (1913)"), "TMDb says Zq"]);
        let out = clean(&made(&[("/*", Pass::MadeAgain)]), &sentences, &mut shared(), &mut Cuts::default());
        assert_eq!(out, json!([REFRESHED_IDENTITY]));
    }

    // ------------------------------------------------------------------ the walk

    #[test]
    fn a_value_with_no_row_is_taken_out_and_counted() {
        let table = made(&[("/a", Pass::Number), ("/list/*", Pass::Number)]);
        let value = json!({
            "a": 1, "new": "Zq", "list": [1, "Zq", 2], "deep": { "x": 1, "y": 2 }, "yes": true, "no": null,
        });
        let mut cuts = Cuts::default();
        let out = clean(&table, &value, &mut shared(), &mut cuts);
        assert_eq!(out, json!({ "a": 1, "list": [1, 2] }));
        assert_eq!(cuts, Cuts { unknown: 5, ..Cuts::default() });
        assert_eq!(without_ruling(&table, &value), ["/new", "/deep", "/yes", "/no"]);
        assert_eq!(clean(&table, &json!("Zq"), &mut shared(), &mut cuts), Value::Null);
    }

    #[test]
    fn an_object_key_with_no_row_is_not_written() {
        let table = made(&[("/map/*", Pass::Number), ("/any/**", Pass::Word)]);
        let long = "a".repeat(65);
        let value = json!({
            "C:\\Zq\\x": 1,
            "map": { "2": 1, "Zq's line": 2, "C:/Zq/x": 3, long: 4, "word_1": 5 },
            "any": { "Zq\nline": "x", "fine": { "Zq\\x": "y", "z": "w" } },
        });
        let mut cuts = Cuts::default();
        let out = clean(&table, &value, &mut shared(), &mut cuts);
        assert_eq!(out, json!({ "map": { "2": 1, "word_1": 5 }, "any": { "fine": { "z": "w" } } }));
        assert_eq!(cuts, Cuts { paths: 2, names: 0, unknown: 4 });
    }

    #[test]
    fn the_most_exact_row_wins_wherever_it_stands() {
        let table = made(&[
            ("/a/**", Pass::Out),
            ("/a/*/n", Pass::Word),
            ("/a/x/*", Pass::Out),
            ("/a/x/n", Pass::Number),
            ("/b/minutes", Pass::Number),
            ("/b/**", Pass::Word),
        ]);
        let value = json!({
            "a": { "x": { "n": 1, "m": 2 }, "y": { "n": "w", "m": 2, "deep": { "er": 3 } } },
            "b": { "minutes": 5, "c": [["d"]] },
        });
        let mut cuts = Cuts::default();
        let out = clean(&table, &value, &mut shared(), &mut cuts);
        assert_eq!(out, json!({ "a": { "x": { "n": 1 }, "y": { "n": "w" } }, "b": { "minutes": 5, "c": [["d"]] } }));
        assert_eq!(cuts, Cuts::default());
        assert!(without_ruling(&table, &value).is_empty());
    }

    /// `null`, `true` and `false`, an empty text, an empty list and an empty object hold nothing.
    #[test]
    fn what_holds_nothing_passes_where_a_row_leads() {
        let table =
            made(&[("/w", Pass::Word), ("/n", Pass::Number), ("/list/*/x", Pass::Number), ("/map/y/z", Pass::Disc)]);
        for value in [
            json!({ "w": null, "n": null, "list": null, "map": null }),
            json!({ "w": true, "n": false, "list": [], "map": {} }),
            json!({ "w": "", "n": "", "list": [{}], "map": { "y": {} } }),
        ] {
            let mut cuts = Cuts::default();
            assert_eq!((clean(&table, &value, &mut shared(), &mut cuts), cuts), (value, Cuts::default()));
        }
    }

    #[test]
    fn the_keys_keep_their_order() {
        let table = made(&[("/*", Pass::Number)]);
        let value = json!({ "zeta": 1, "alpha": 2, "mid": 3 });
        let out = clean(&table, &value, &mut shared(), &mut Cuts::default());
        assert_eq!(out.to_string(), r#"{"zeta":1,"alpha":2,"mid":3}"#);
    }

    #[test]
    fn every_table_has_one_row_for_each_path() {
        for table in TABLES {
            let mut seen: Vec<&str> = Vec::new();
            for (path, pass) in table.rows {
                assert!(path.starts_with('/') && !path.ends_with('/') && !path.contains("//"), "{} {path}", table.file);
                assert!(!path[..path.len() - 1].contains("**") || path.ends_with("/**"), "{} {path}", table.file);
                // A row for fields that nobody has named yet can only take them out (PR-R1).
                let takes_out = matches!(pass, Pass::Out | Pass::Blank);
                assert!(!path.contains("**") || takes_out, "{} {path} passes a field without a ruling", table.file);
                assert!(!seen.contains(path), "{} {path} stands twice", table.file);
                seen.push(path);
            }
            assert_eq!(TABLES.iter().filter(|other| other.file == table.file).count(), 1, "{}", table.file);
        }
        assert_eq!(TABLES.len(), 20);
    }

    // ------------------------------------------------------------------ the made-up files, each with every field

    /// A segment map of 600 characters.
    fn segments() -> String {
        "123,".repeat(150)
    }

    /// A veto line of 120 characters and more.
    fn veto() -> String {
        "the reference, stream 2 (dts DTS-HD MA 6 ch), is not the first eng stream of the file: stream 1 (dts DTS 6 \
         ch) comes first and is lossless or has more than two channels, so the reference choice may be inverted"
            .to_string()
    }

    fn noted(detail: &str) -> Value {
        json!([{ "note": "old_file_kept", "stream": 3, "detail": detail }])
    }

    fn read_errors() -> Value {
        json!([{ "offset": "123456789012", "count": 2, "message": "MEDIUM ERROR at 'C:\\Zq\\Zqpers.m2ts'" }])
    }

    fn codec() -> Value {
        json!({ "family": "true-hd", "display": "TrueHD", "object": "Atmos", "lossless": true })
    }

    fn decision() -> Value {
        json!({
            "title_key": "t00-00800",
            "audio": {
                "kept": [{
                    "stream": 1, "language": "eng", "group": "english", "codec": codec(), "file_codec": codec(),
                    "channels": 8, "tier": "lossless", "object": "Atmos", "sample_size": 24, "sample_rate": 48000,
                    "bitrate_kbps": 4000, "first_of_language": true, "name": "TrueHD Atmos 7.1", "default": true,
                    "original": true, "kind": "commentary",
                }],
                "dropped": [
                    [2, { "why": "derived" }], [3, { "why": "flagged", "flags": 256 }],
                    [4, { "why": "duplicate", "of": 1 }], [5, { "why": "described", "kind": "commentary" }],
                    [6, { "why": "menu", "role": "commentary" }],
                ],
                "reference": 1, "verdict_reference": 1, "notes": noted("stream 3 (\"Zq label\") was dropped"),
                "reviews": ["commentary_detected"], "confidence": 0.95, "description_alignment": "without_derived",
                "menu": [{ "stream": 6, "role": "commentary", "choices": ["Zqchoice"], "outcome": "dropped" }],
                "in_doubt": [1], "remembered_by": [[1, "user"], [2, "rules"]], "doubted_by_menu": true,
            },
            "subtitles": {
                "kept": [{
                    "stream": 7, "role": "forced", "name": "Forced", "forced": true, "hearing_impaired": false,
                    "commentary": true, "default": true, "events": 24, "closed_captions": false, "parent": 8,
                    "decided_by": "count",
                }],
                "dropped": [[9, { "why": "other_language" }]],
                "set_aside": [[10, "DVD closed-caption stream (codec CC; 8.7 \"Set aside first\")"]],
                "full": [8], "groups": [[8, 11]], "dialogue_group": 0, "dialogue_pick": "one_full",
                "pairs": [[8, 11, 0.98, "same"]], "case": "alignment", "confidence": 0.9,
                "notes": noted("stream 9: Zq"), "reviews": ["subtitle_ambiguous"], "in_doubt": [7],
                "remembered_by": [[7, "rules"]], "called_commentary": [9],
            },
            "layout": {
                "tracks": [{
                    "stream": 0, "kind": "video", "language": null, "name": null, "default": true, "forced": false,
                    "hearing_impaired": false, "original": false,
                }, {
                    "stream": 1, "kind": "audio", "language": "eng", "name": "TrueHD Atmos 7.1", "default": true,
                    "forced": false, "hearing_impaired": false, "original": true, "commentary": true,
                    "visual_impaired": true,
                }],
                "chapters_kept": true,
            },
            "resolution": "2160p",
            "edition": "Zq's own cut",
            "path": {
                "root": "\\\\zqnas\\Zq", "components": ["Zqtmdb Title (1913) {tmdb-900201}", "Zqtmdb Title (1913).mkv"],
                "path": "\\\\zqnas\\Zq\\Zqtmdb Title (1913) {tmdb-900201}\\Zqtmdb Title (1913).mkv",
            },
            "copy": 2,
            "unlisted": { "season": 1, "episodes": [9], "listed": 71 },
            "short": { "seconds": 7200, "runtime_min": 7913 },
            "missing": [
                { "pass": "levels", "streams": [1, 2] },
                { "pass": "checksums", "streams": [1, 2], "for_menu": true, "both_named": true },
            ],
            "misnumbered": { "season": 1, "episodes": [9], "name": "Zqtmdb Episode", "fitting": [7914] },
            "off_length": { "season": 1, "episodes": [9], "seconds": 7200, "listed_min": 7915 },
            "confidences": { "identity": 0.99, "title": 0.9, "track": 0.8 },
            "reviews": ["path_collision"], "notes": noted("kept beside 'Zqtmdb Title (1913)'"),
            "read_errors": read_errors(), "disposition": "needs_review",
        })
    }

    fn session() -> Value {
        json!({
            "show_id": 900201, "season": 1, "discs": [OTHER, OWN, THIRD],
            "assigned": [
                { "episode": 1, "fingerprint": OTHER, "title": 0 }, { "episode": 2, "fingerprint": OTHER, "title": 1 },
                { "episode": 3, "fingerprint": THIRD, "title": 0 }, { "episode": 4, "fingerprint": OWN, "title": 1 },
            ],
            "episode_count": 77, "closed": false,
        })
    }

    fn plan() -> Value {
        json!({
            "identity": {
                "step": "tmdb_several", "confidence": 0.6, "tmdb": { "kind": "tv", "id": 900201 },
                "title": "Zqtmdb Title", "year": 1913, "original_language": "qz", "review": "identity_ambiguous",
                "plausible": [{ "kind": "movie", "id": 900202 }], "runtime_check": false, "lookup_pending": true,
                "evidence": ["TMDb's Zqtmdb Title of 1913 has the name"],
            },
            "kind": "tv", "kind_source": "tmdb_match",
            "titles": [
                {
                    "key": "t00-00800", "title": 0, "seconds": 3600, "size": 40_000_000_000_u64,
                    "source_file": "00800.mpls",
                    "role": { "role": "feature", "edition": "Zq's own cut", "theatrical": false },
                    "suggested": true, "remembered": false,
                },
                {
                    "key": "t01-00801", "title": 1, "seconds": null, "size": null, "source_file": null,
                    "role": { "role": "episode", "season": 1, "episodes": [4], "name": "Zqtmdb Episode" },
                    "suggested": false, "remembered": true,
                },
                {
                    "key": "t02-00802", "title": 2, "seconds": 5, "size": 6, "source_file": "00802.mpls",
                    "role": { "role": "not_wanted" }, "suggested": false, "remembered": false,
                },
                {
                    "key": "t03-00803", "title": 3, "seconds": 90, "size": 7, "source_file": "00803.mpls",
                    "role": { "role": "extra", "kind": "deleted_scene", "name": "Zqdb Scene" },
                    "suggested": false, "remembered": false,
                },
            ],
            "mode": "direct", "identity_confidence": 0.6, "title_confidence": 0.7,
            "reviews": ["identity_ambiguous"], "notes": noted("the folder holds 'Zqtmdb Title'"),
            "versions_left_out": [[3, 7300], [4, null]], "disc_number": 2,
            "wanted": {
                "original_two_letter": "qz", "original": ["qzz"], "english": ["eng"], "original_is_english": true,
            },
            "session": session(),
            "evidence": {
                "name": {
                    "raw": "ZQ_FILM_S1_D1", "source": "volume_label", "season": 1, "disc": 1, "cleaned": "ZQ FILM",
                    "tagged": "ZQ FILM 3D", "generic": false, "season_marker": true,
                },
                "candidates": [0, 1],
                "groups": [{
                    "key": segments(), "segment_map": segments(), "segments": [123, 124], "titles": [0],
                    "seconds": 3600, "truncated": true,
                }, {
                    "key": "#7", "segment_map": "", "segments": [], "titles": [7], "seconds": 60, "truncated": false,
                }],
                "rivals": [segments(), "#7"], "title_rule": "structure", "labels": [[0, "FPL_MainFeature_R"]],
                "discdb_matches": [{ "discdb_index": 1, "title": 0 }],
                "runtime": { "feature_seconds": [7200], "longest_rival_seconds": 70, "episode_group_seconds": [2600] },
                "sentences": [format!("{REFRESHED_IDENTITY}Zqtmdb Title"), "title 0 is Zqtmdb Title"],
                "kind_lookup_pending": true, "kind_match_fit": true,
            },
        })
    }

    fn overrides() -> Value {
        json!({
            "identity": { "kind": "movie", "id": 900202 }, "season": 1,
            "titles": [
                { "title": 0, "role": "cut", "edition": "Zq's own cut" },
                { "title": 1, "role": "episodes", "season": 1, "episodes": [4, 5] },
                { "title": 2, "role": "ignored" },
            ],
            "audio": [{ "title": 0, "stream": 1, "action": "keep", "order": 0, "default": true }],
            "subtitles": [{ "title": 0, "stream": 7, "action": "keep", "role": "forced" }],
            "collision": [{
                "path": "\\\\zqnas\\Zq\\Zqtmdb Title (1913)\\x.mkv", "action": "keep_both",
                "file": { "bytes": 18, "modified_unix": BEGAN - 700 },
            }],
            "folder": { "use": "Zq Folder (2001)" },
            "stays": {
                "audio": [{ "title": 0, "stream": 2, "action": "keep", "order": 1, "default": false }],
                "subtitles": [{ "title": 0, "stream": 8, "action": "keep", "role": "sdh" }],
            },
        })
    }

    fn state() -> Value {
        json!({
            "format": "lazymkv job v1", "id": "01234567-1", "fingerprint": OWN, "disc_id": "AB".repeat(20),
            "drive": "ZQDRIVE serial Zq1234", "created_unix": BEGAN, "updated_unix": BEGAN + 900,
            "state": { "state": "AwaitingShare", "return_to": { "state": "Decided", "approved": ["read_errors"] } },
            "message": "cannot open \\\\zqnas\\Zq\\Zqtmdb Title (1913)", "rip_again": true, "profile": "job.mmcp.xml",
            "plan": plan(),
            "titles": [{
                "key": "t00-00800", "scan_title": 0, "rip_index": 1, "attempts": 2, "verified": true,
                "verify_failures": 1, "read_errors": read_errors(), "rip_reviews": ["read_errors"],
                "decision": decision(),
                "filed": { "path": "\\\\zqnas\\Zq\\x.mkv", "size": 16, "mtime_unix": BEGAN + 800 },
                "in_library": { "path": "/Volumes/Zq/x.mkv", "size": 17, "mtime_unix": BEGAN - 800 },
                "rip_started_ms": BEGAN * 1000 + 5000, "copy_index": 3, "read_failures": 1,
                "left_out": "there was no room for it",
            }],
            "filed_unix": BEGAN + 850, "collisions": ["\\\\zqnas\\Zq\\Zqtmdb Title (1913)\\x.mkv"],
            "notes": noted("the old file C:\\Zq\\x stays"), "tuning_copy": "pending", "rip_deleted_unix": BEGAN + 870,
            "copy_read_failures": 1, "titles_read": 1, "unread": true,
        })
    }

    fn transitions() -> Vec<Value> {
        let failure = json!({ "class": "Output", "output": "share_unreachable" });
        let events = [
            json!(null),
            json!({ "event": "PlanDone", "mode": "direct" }),
            json!({ "event": "TitleRipFailed", "failure": failure }),
            json!({ "event": "TitleVerifyFailed", "second": true, "last": false }),
            json!({ "event": "CopyDone", "scan_listed_titles": true, "hash_errors": false }),
            json!({ "event": "CopyFailed", "failure": failure, "second": true }),
            json!({
                "event": "DecisionDone", "disposition": "auto_file", "reasons": ["read_errors"], "has_path": true,
            }),
            json!({ "event": "ToolMissing", "tool": "mkvmerge" }),
            json!({ "event": "ReviewApproved", "overrides": overrides(), "approved_reasons": ["unnamed_cut"] }),
            json!({ "event": "EngineRestart", "disc_present": true }),
        ];
        let line = |(at, event)| {
            json!({
                "time_unix": BEGAN + at as u64, "event": event, "old": { "state": "Planned", "mode": "copy" },
                "new": {
                    "state": "Failed", "class": "Unknown", "from": { "state": "RipVerified", "after_copy": true },
                },
                "actions": [
                    { "action": "StartTimer", "minutes": 15 }, { "action": "RecordNote", "note": "old_file_kept" },
                    { "action": "Notify", "event": { "event": "needs_review", "reasons": ["read_errors"] } },
                    { "action": "Notify", "event": { "event": "waiting", "reason": "share" } },
                    { "action": "Notify", "event": { "event": "failed", "class": "Unknown" } },
                ],
            })
        };
        events.into_iter().enumerate().map(line).collect()
    }

    fn review() -> Value {
        json!({
            "format": "lazymkv review v1", "overrides": overrides(),
            "reviews": [{
                "time_unix": BEGAN + 60, "action": "approve", "reasons": ["unnamed_cut", "path_collision"],
                "asked": ["t00-00800 audio 1"],
                "named": { "t00-00800 audio 1": "commentary", "t00-00800 title": "cut Zq's own cut" },
            }],
        })
    }

    fn remembered() -> Value {
        let signature = json!({ "kind": "audio", "language": "eng", "codec": "true-hd", "channels": 8, "position": 0 });
        json!({
            "format": "lazymkv remembered v1", "fingerprint": OWN, "tmdb": { "kind": "movie", "id": 900202 },
            "by": "user", "keep": keep(),
            "titles": [{
                "source_file": "00800.mpls", "dvd_title": null, "segment_map": segments(), "seconds": 7200,
                "role": { "role": "cut", "edition": "Zq's own cut" }, "streams": [signature],
                "audio": [{ "signature": signature, "action": "keep", "order": 1, "default": false, "by": "user" }],
                "subtitles": [{ "signature": signature, "action": "keep", "role": "sdh", "by": "rules" }],
            }, {
                "source_file": null, "dvd_title": "01", "segment_map": "1-29", "seconds": 60,
                "role": { "role": "episodes", "season": 1, "episodes": [1, 2] }, "streams": null, "audio": [],
                "subtitles": [],
            }],
        })
    }

    /// Every question on what to keep answered, with a list of languages where one can stand.
    fn keep() -> Value {
        let mut keep = serde_json::to_value(todays_answers()).unwrap();
        for (key, value) in [("sound_languages", json!(["own", "eng", "deu"])), ("extras", json!("leave_out"))] {
            keep[key] = value;
        }
        keep["picture_3d"] = json!("leave_out");
        keep
    }

    fn settings() -> Value {
        let set = json!({
            "staging_root": "D:\\Zq\\staging", "movies_root": "\\\\zqnas\\Zq\\films", "tv_root": "\\\\zqnas\\Zq\\shows",
            "tuning_root": "/Volumes/Zq/tuning", "menu_agent_command": ["C:\\Users\\Zqpers\\agent.exe", "Zq"],
            "menu_agent_env": ["ZQ_TOKEN"], "tool_paths": { "ffmpeg": "C:\\Users\\Zqpers\\ffmpeg.exe" },
            "prefer_most_channels": true, "original_language_first": false, "setup_done": true, "keep": keep(),
        });
        serde_json::to_value(serde_json::from_value::<Settings>(set).unwrap()).unwrap()
    }

    fn measures() -> Value {
        json!({
            "frames": 21000, "lag_ms": 60, "r_global": 0.06, "overlap": 1.0, "main_silent": 0.0, "dc": 0.02,
            "gain_db": 2.1, "gap_s": 161.7, "ag": 0.8, "ag_s": 140.5, "adl": 0.07, "tenths": 10, "tenths_comm": 10,
            "tenths_ad": 10, "smi": 0.7, "smi_windows": 262, "ls_db": 9.0, "added_s": 173.1,
            "rev_error": "too short", "rev_overlap": null, "rev_main_silent": null, "rev_gap_s": 0.0, "rev_dc": null,
            "rev_ag": null, "rev_ag_s": null, "rev_adl": null, "rev_tenths": null, "rev_tenths_comm": null,
            "rev_tenths_ad": null, "rev_smi": null, "rev_smi_windows": null, "rev_ls_db": null, "rev_added_s": null,
            "rev_gain_db": null,
        })
    }

    fn decide() -> Value {
        let row = json!({
            "stream": 1, "type": "audio", "lang": "eng", "lang_raw": "eng", "codec": "TrueHD", "out": "", "ch": "8",
            "flags": 0,
        });
        let mut m = json!({
            "events": 1500, "text_events": 1490, "lines": 2100, "words": 9000, "note_only": 3, "letter_events": 0.99,
            "wordlike": 0.97, "readable": true, "lang": "en", "shares": { "en": 0.4, "es": 0.1, "fr": 0.1, "de": 0.1 },
            "caps_share": 0.01, "caps_style": false, "CUE": 1, "LABEL": 2, "CHEV": 3, "M": 4, "SO": 5, "CS": 6,
            "rate": 0.01, "CAPS_CUE": 7, "NOTE": 8, "NOTE_LOOSE": 9, "ODD": 10, "corrections": {}, "class": "unclear",
            "why": "some SDH markers (4 events, 5 sound-only, 6 naming a sound)",
        });
        for name in ["pipe_I", "pipe_word_I", "pipe_l", "caps_I", "caps_O", "l1_pronoun", "i_am", "pipe_left"] {
            m["corrections"][name] = json!(1);
        }
        json!({
            "slug": "01234567-1", "label": "t00-00800",
            "reconcile": {
                "title": 0, "selection": "all", "rip_log": "C:\\Zq\\rip.txt", "want": [row], "dropped": [row],
                "unknown_removed": [4],
                "got": [
                    { "id": 0, "type": "video", "lang": "und", "lang_raw": "und", "codec": "HEVC/H.265/MPEG-H",
                      "ch": "", "tags": ["tag_bps", "tag__statistics_tags"] },
                    { "id": 1, "type": "audio", "lang": "eng", "lang_raw": "eng", "codec": "TrueHD Atmos",
                      "ch": 8, "tags": [] },
                ],
                "verdicts": { "count": true, "order": true, "video": true, "chapters": true, "duration": false },
                "numbers": { "scan_chapters": 20, "file_chapters": 20, "scan_seconds": 7200, "file_seconds": 7200.5 },
                "video_tracks": 1, "statistics_tags": true, "exit_code": 0,
            },
            "audio": [
                {
                    "folder": "audio-levels-20ms-1-2",
                    "main": {
                        "main": "1", "codec": "truehd", "profile": "Dolby_TrueHD_+_Dolby_Atmos", "channels": "8",
                        "layout": "7.1", "layout_guessed": "7.1", "language": "eng", "fc": "yes", "frames": "360000",
                        "md5": "ab".repeat(16),
                    },
                    "frames": 360000, "dialogue": "fc", "veto": { "holds": true, "why": veto() },
                    "veto_line": format!("  veto: holds (row 0, D21): {}; no commentary is confirmed", veto()),
                    "candidates": [{
                        "stream": "2", "duplicate_of": "1", "verdict": "reference-unclear",
                        "not_judged": "the main track has less than 90 s of dialogue gaps",
                        "cross_language": "spa against eng", "before_veto": "commentary", "measures": measures(),
                        "reverse": { "error": "too short" }, "swapped": measures(), "swapped_verdict": "keep",
                        "peer": { "stream": "3", "measures": measures(), "verdict": "note-ad" },
                    }],
                },
                {
                    "folder": "audio-levels-20ms-3",
                    "skipped": "01234567-1/t00/audio-levels-20ms-3: C:\\Zq\\x is not here",
                },
            ],
            "subtitles": {
                "reading": "subs-ocr", "exit_code": 0, "orig_lang": "qz",
                "streams": [{
                    "n": 0, "tag": "eng", "codec": "HDMV PGS", "forced": false, "events": 1500, "status": "read",
                    "pairing": "text by pts, 1490 frames with text, 2 unmatched", "m": m,
                    "decide": { "role": "keep", "review": "subtitle_ambiguous", "note": "original language qz" },
                    "spec87": "regular (review)", "before_yes": "regular (review: subtitle_text_disagrees)",
                }],
                "pairs": [{
                    "a": 0, "b": 1, "aligned": [0.98, 0.97], "cb": [0.9, null], "uc": [1, 0], "timing": "same",
                    "content": "different", "subset": "s0 in s1",
                }],
                "text_sha1": { "sub-0.ocr.jsonl": "zqhash".repeat(6) },
            },
            "reviews": ["commentary_detected"],
            "plan": { "slug": "01234567-1", "plan": plan() },
            "decision": {
                "title_key": "t00-00800",
                "verify": {
                    "duration_ok": true, "expected_seconds": 7200.0, "file_seconds": 7200.5, "chapters_ok": true,
                    "scan_chapters": 20, "file_chapters": 20, "tracks_ok": false, "pairs": [[1, 1], [2, null]],
                    "extra_tracks": [3], "unknown_removed": [4],
                    "mismatches": ["track 1: name expected none, file \"Zq\""],
                    "unchecked": ["track 2: C:\\Zq\\x"], "read_errors": read_errors(), "ok": false,
                },
                "facts": {
                    "md5_streams": [1], "profile_streams": [1], "event_streams": [7], "verdict_streams": [2],
                    "verdict_reference": 1, "text_streams": [7], "removed": [4], "menu_streams": [6],
                },
                "decision": decision(),
            },
            "menu": { "Zq": "Zq label" }, "audio_rule_version": 7, "lazymkv_version": "0.1.0",
            "passes": {
                "levels": "due, but not measured: asked about instead",
                "checksums": "ran for the tuning evidence only, not read",
                "subtitles": "due, but not measured: your answers settle it",
            },
        })
    }

    fn mkvmerge() -> Value {
        json!({
            "file_name": "C:\\Zq\\Zqtmdb Title.mkv",
            "tracks": [
                { "id": 0, "type": "video", "codec": "HEVC/H.265/MPEG-H", "properties": {
                    "language": "und", "default_track": true, "forced_track": false, "tag_bps": "Zq",
                    "tag__statistics_writing_date_utc": "2026-12-27 10:00:00", "tag_zqperson": "Zqpers", "uid": 123,
                } },
                { "id": 1, "type": "audio", "codec": "TrueHD Atmos", "properties": {
                    "language": "eng", "audio_channels": 8, "track_name": "Zq's Surround 7.1",
                    "flag_hearing_impaired": false, "flag_original": true,
                    "flag_commentary": true, "flag_visual_impaired": false,
                    "tag_number_of_bytes": "2100000000", "tag_number_of_frames": "223437",
                } },
            ],
            "chapters": [{ "num_entries": 20 }], "container": { "properties": { "duration": 7_200_500_000_000_i64 } },
        })
    }

    /// The rip's header as `ffprobe` writes it, with the film's name wherever a file can hold one.
    fn header() -> Value {
        json!({
            "programs": [{ "program_id": 1, "tags": { "service_name": "Zqtmdb Title" } }],
            "stream_groups": [{ "index": 0, "tags": { "title": "Zqtmdb Title" } }],
            "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "hevc", "profile": "Main 10",
                  "codec_long_name": "H.265 / HEVC", "disposition": disposition(true, false), "tags": {
                    "language": "und", "BPS": "Zq", "BPS-eng": "Zq", "DURATION": "Zq", "DURATION-eng": "Zq",
                    "NUMBER_OF_BYTES": "7", "NUMBER_OF_FRAMES": "8", "SOURCE_ID": "Zq", "SOURCE_ID-eng": "Zq",
                    "_STATISTICS_TAGS": "Zq", "_STATISTICS_TAGS-eng": "Zq",
                    "_STATISTICS_WRITING_APP": "Zqprogram 1", "_STATISTICS_WRITING_APP-eng": "Zqprogram 1",
                    "_STATISTICS_WRITING_DATE_UTC": "2026-12-27 10:00:00",
                    "_STATISTICS_WRITING_DATE_UTC-eng": "2026-12-27 10:00:00", "zqperson": "Zqpers",
                } },
                { "index": 1, "codec_type": "audio", "codec_name": "truehd", "profile": "Dolby TrueHD + Dolby Atmos",
                  "channels": 8, "channel_layout": "7.1", "disposition": disposition(true, false), "tags": {
                    "language": "eng", "title": "Zq's Surround 7.1", "NUMBER_OF_BYTES-eng": "2100000000",
                    "NUMBER_OF_FRAMES-eng": "223437",
                } },
                { "index": 2, "codec_type": "video", "codec_name": "mjpeg", "disposition": disposition(false, true),
                  "tags": { "filename": "Zqtmdb Title.jpg" } },
            ],
            "chapters": [
                { "id": 1, "time_base": "1/1000000000", "start": 0, "end": 60_000_000_000_i64,
                  "tags": { "title": "Zqtmdb Title" } },
                { "id": 1_234_567_890_123_456_789_i64, "tags": { "title": "Zqtmdb Title" } },
            ],
            "format": {
                "filename": "C:\\Users\\Zqpers\\Zqtmdb Title.mkv", "duration": "7200.500000", "size": "41000000000",
                "tags": { "title": "Zqtmdb Title", "encoder": "Zqprogram 1", "creation_time": "2026-12-27T10:00:00Z" },
            },
        })
    }

    /// All marks that lazymkv reads of a stream, and one that it does not.
    fn disposition(default: bool, attached_pic: bool) -> Value {
        json!({
            "default": u8::from(default), "original": 0, "comment": 0, "forced": 0, "hearing_impaired": 0,
            "visual_impaired": 0, "attached_pic": u8::from(attached_pic), "karaoke": 0,
        })
    }

    fn ffprobe() -> Value {
        json!({
            "streams": [{
                "index": 1, "codec_type": "audio", "codec_name": "truehd", "profile": "Dolby TrueHD + Dolby Atmos",
                "channels": 8, "channel_layout": "7.1",
                "tags": {
                    "language": "eng", "title": "Zq's Surround 7.1", "creation_time": "2026-12-27T10:00:00Z",
                    "encoder": "Zqprogram 1",
                },
            }],
            "format": { "filename": "C:\\Users\\Zqpers\\x.mkv" },
        })
    }

    fn meta() -> Value {
        json!({
            "volume_label": "ZQ_FILM", "format": "bluray", "fingerprint": OWN, "disc_id": "AB".repeat(20),
            "file_count": 500, "total_bytes": 50_000_000_000_i64, "captured_unix": BEGAN + 3,
        })
    }

    fn rip_summary() -> Value {
        json!({
            "ok": true, "result": "ok", "slug": "01234567-1", "label": "t00-00800", "title": 0,
            "profile": "job.mmcp.xml",
            "bytes": 40_000_000_000_i64, "started": "2026-12-27T10:00:00+01:00", "elapsed_s": 1800.5, "exit_code": 0,
            "files": ["Zqtmdb Title.mkv"], "dest": "D:\\Zq\\staging\\x", "cache_mb": 1024, "rip_index": 1,
        })
    }

    fn passes_file() -> Value {
        let entry = |due: bool| json!({ "due": due, "why": "nothing it finds can change what is kept" });
        json!({
            "form": "lazymkv passes v1", "evidence": true,
            "levels": { "due": true, "why": "a commentary may be among them", "main": 1, "candidates": [2, 3] },
            "checksums": {
                "due": true, "why": "two tracks have the same format and size, and the menu can name one of them",
                "only_for_menu": true,
            },
            "subtitles": entry(false), "menu_map": entry(true),
        })
    }

    /// One of each sentence about a difference; a job has those of one step alone.
    fn copy_check() -> Value {
        json!({
            "tracks": [
                { "rip": 0, "file": 0, "packets": 171_600, "bytes": 38_000_000_000_i64 }, { "rip": 4, "file": 1 },
            ],
            "pieces": 2,
            "differences": [
                "ffmpeg's report does not name track 5 (subtitles)",
                "track 1 (video): 171601 packets in the rip, 171600 in the file",
                "track 1 (video): 38000000001 bytes in the rip, 38000000000 in the file",
                "the rip lacks a part of track 1 (video): MakeMKV wrote 171601 packets, ffmpeg could read 171600",
                "track 1 (video) of the rip: MakeMKV says 38000000000 bytes, ffmpeg read 38000000001",
                "track 2 (audio): the packets at 0:59:12 differ",
                "track 2 (audio): the times differ from 1:59:12 on",
                "track 5 (subtitles): the lengths differ from 0:00:00 on",
                "track 5 (subtitles): its packets were not read",
            ],
        })
    }

    fn subs_index() -> Value {
        json!([{
            "n": 0, "track_id": 2, "language": "eng", "codec": "HDMV PGS", "track_name": "Zq's SDH", "forced": false,
            "default": true,
        }])
    }

    fn ocr_summary() -> Value {
        json!({ "streams": [
            { "n": 0, "codec": "S_HDMV/PGS", "read": true, "exit": 0, "wall_ms": 9000,
              "run": { "text": "Zqline I never said" }, "decoder": { "Zq": 1 }, "with_text": 1490, "lines": 2100,
              "markers": { "Zqline": 1 } },
            { "n": 1, "codec": "S_VOBSUB", "read": false, "why": "cannot open C:\\Zq\\sub-1.idx", "exit": null,
              "wall_ms": 12 },
        ] })
    }

    /// Every file of a job as this module makes it up, by the name of its table. Transitions are one line each. The
    /// tests of the full form make a whole job of them.
    pub(in crate::report) fn files() -> Vec<(&'static str, Value)> {
        let mut files = vec![
            ("state.json", state()),
            ("review.json", review()),
            ("remembered.json", remembered()),
            ("sessions.json", json!({ "format": "lazymkv sessions v1", "sessions": [session()] })),
            ("settings.json", settings()),
            ("meta.json", meta()),
            ("*.exit.json", json!({ "exit_code": 1, "elapsed_ms": 95_000, "lines": 200 })),
            ("tmdb-search.json", json!({
                "results": [{ "title": "Zqtmdb Title", "release_date": "1913-01-01" }],
                "queries": ["ZQ FILM", "Zq Film"], "fetched_at": "2026-12-27",
            })),
            ("rip-summary.json", rip_summary()),
            ("mkvmerge.json", mkvmerge()),
            ("header.json", header()),
            ("copy-check.json", copy_check()),
            ("ffprobe-streams.json", ffprobe()),
            ("passes.json", passes_file()),
            ("decide.json", decide()),
            ("subs/index.json", subs_index()),
            ("subs-ocr/summary.json", ocr_summary()),
        ];
        files.extend(transitions().into_iter().map(|line| ("transitions.jsonl", line)));
        files
    }

    /// `original` is a `T` with every field, each of which has a ruling; its cleaned form, at `at`, still reads as one.
    fn still_reads<T: DeserializeOwned + Serialize>(file: &str, original: &Value, at: &str) -> T {
        let part = |value: &Value| value.pointer(at).cloned().unwrap_or_else(|| panic!("{file} has no {at}"));
        let read = serde_json::from_value::<T>(part(original)).unwrap_or_else(|error| panic!("{file} {at}: {error}"));
        let mut whole = original.clone();
        *whole.pointer_mut(at).unwrap() = serde_json::to_value(&read).unwrap();
        assert_eq!(without_ruling(rows_of(file), &whole), Vec::<String>::new(), "{file} {at}");
        let (out, _) = cleaned(file, &whole);
        serde_json::from_value(part(&out)).unwrap_or_else(|error| panic!("{file} {at}, cleaned: {error}\n{out:#}"))
    }

    /// The words that an enum reads under its tag, from serde's own refusal of another word.
    pub(in crate::report) fn words_of<T: DeserializeOwned>(tag: &str) -> BTreeSet<String> {
        let other = Value::Object([(tag.to_string(), json!("Zq"))].into_iter().collect());
        let refusal = serde_json::from_value::<T>(other).err().unwrap().to_string();
        let (_, words) = refusal.split_once("expected one of ").unwrap();
        words.split('`').skip(1).step_by(2).map(str::to_string).collect()
    }

    // ------------------------------------------------------------------ the files

    #[test]
    fn every_cleaned_file_still_reads_as_its_type() {
        let job: JobRecord = still_reads("state.json", &state(), "");
        let plan: Plan = still_reads("state.json", &state(), "/plan");
        assert_eq!(job.plan.as_ref(), Some(&plan));
        assert_eq!(plan.evidence.groups[0].segment_map, segments());
        assert_eq!(plan.evidence.rivals, [segments(), "#7".to_string()]);
        assert_eq!((job.created_unix, job.updated_unix, job.titles[0].rip_started_ms), (0, 900, Some(5000)));
        for line in transitions() {
            let _: Transition = still_reads("transitions.jsonl", &line, "");
        }
        let settings: Settings = still_reads("settings.json", &settings(), "");
        for root in [&settings.staging_root, &settings.movies_root, &settings.tv_root, &settings.tuning_root] {
            assert!(is_absolute_root(root.as_deref().unwrap()));
        }
        assert_eq!(settings.validate(), Vec::new());
        // The answers on what to keep pass as they are, so a replay decides by them.
        assert_eq!(serde_json::to_value(&settings.keep).unwrap(), keep());
        let _: Overrides = still_reads("review.json", &review(), "/overrides");
        let known: Remembered = still_reads("remembered.json", &remembered(), "");
        assert_eq!((known.fingerprint.as_str(), known.titles[0].segment_map.len()), (OWN, 600));
        let _: Vec<SeasonSession> = still_reads("sessions.json", &json!({ "sessions": [session()] }), "/sessions");
        let meta: Meta = serde_json::from_value(cleaned("meta.json", &meta()).0).unwrap();
        assert_eq!((meta.volume_label.as_deref(), meta.captured_unix), (Some("ZQ_FILM"), Some(3.0)));
        let summary: Summary = serde_json::from_value(cleaned("rip-summary.json", &rip_summary()).0).unwrap();
        assert_eq!((summary.ok, summary.label.as_deref()), (Some(true), Some("t00-00800")));
        // A replay reads by it what was measured, so nothing of it is changed.
        let _: PassesFile = still_reads("passes.json", &passes_file(), "");
        assert_eq!(cleaned("passes.json", &passes_file()), (passes_file(), Cuts::default()));
        assert_eq!(cleaned("copy-check.json", &copy_check()), (copy_check(), Cuts::default()));
        let _: Vec<SubsIndexEntry> = serde_json::from_value(cleaned("subs/index.json", &subs_index()).0).unwrap();
        let ident: FileHeader = serde_json::from_value(cleaned("mkvmerge.json", &mkvmerge()).0).unwrap();
        assert_eq!((ident.tracks.len(), ident.chapters[0].num_entries), (2, 20));
        // A replay reads the same header from the report as the engine read: the tags' values that go hold nothing it
        // decides by.
        let read = |header: &Value| file_header(header.to_string().as_bytes()).unwrap();
        let (own, theirs) = (read(&header()), read(&cleaned("header.json", &header()).0));
        assert_eq!((theirs.tracks.len(), theirs.chapters[0].num_entries), (2, 2));
        assert_eq!((&theirs.chapters, &theirs.container), (&own.chapters, &own.container));
        assert_eq!(theirs.container.properties.duration, 7_200_500_000_000);
        for (theirs, own) in theirs.tracks.iter().zip(&own.tracks) {
            assert_eq!((theirs.id, &theirs.r#type, &theirs.codec), (own.id, &own.r#type, &own.codec));
            assert_eq!(theirs.counts(), own.counts());
            for (name, value) in own.properties.iter().filter(|(name, _)| *name != "tag_zqperson") {
                let blank = name.starts_with("tag_") && !name.starts_with("tag_number_of_");
                let kept = if blank { json!("") } else { value.clone() };
                assert_eq!(theirs.properties.get(name), Some(&kept), "{name}");
            }
        }
        let streams: FfprobeStreams = serde_json::from_value(cleaned("ffprobe-streams.json", &ffprobe()).0).unwrap();
        assert_eq!(streams.streams[0].profile.as_deref(), Some("Dolby TrueHD + Dolby Atmos"));
    }

    #[test]
    fn the_parts_of_a_cleaned_decide_json_still_read_as_their_types() {
        let doc = decide();
        let _: reconcile::Report = still_reads("decide.json", &doc, "/reconcile");
        let folder: FolderJson = still_reads("decide.json", &doc, "/audio/0");
        assert!(folder.veto_line.len() > 120 && folder.veto.why == veto(), "{}", folder.veto_line);
        let subs: SubsJson = still_reads("decide.json", &doc, "/subtitles");
        assert_eq!((subs.orig_lang, subs.text_sha1.0.len()), (None, 0));
        let _: VerifyReport = still_reads("decide.json", &doc, "/decision/verify");
        let _: FileDecision = still_reads("decide.json", &doc, "/decision/decision");
        let (out, _) = cleaned("decide.json", &doc);
        let skipped = "01234567-1/t00/audio-levels-20ms-3: [cut]";
        assert!(out["audio"][1]["skipped"].as_str().unwrap().ends_with(CUT), "{skipped} {}", out["audio"][1]);
        assert_eq!((out.get("plan"), &out["reconcile"]["rip_log"]), (None, &json!("")));
        // The mark of a menu map, without what the map says.
        assert_eq!(out.get("menu"), Some(&json!({})));
    }

    #[test]
    fn only_the_streams_that_were_not_read_are_left_of_the_ocr_summary() {
        let (out, cuts) = cleaned("subs-ocr/summary.json", &ocr_summary());
        let want = json!({ "streams": [
            { "n": 1, "codec": "S_VOBSUB", "read": false, "why": "cannot open [cut]", "exit": null, "wall_ms": 12 },
        ] });
        assert_eq!((out.clone(), cuts), (want, Cuts { paths: 1, ..Cuts::default() }));
        let summary: OcrSummary = serde_json::from_value(out).unwrap();
        assert_eq!(summary.unread(), OcrSummary { streams: summary.streams.clone() }.unread());
        assert_eq!(summary.unread().len(), 1);
        assert!(without_ruling(rows_of("subs-ocr/summary.json"), &ocr_summary()).is_empty());
    }

    /// The planted folders, names, lines and texts of TMDb are in no cleaned file. What is left of a `Zq` is the
    /// disc's own name for something.
    #[test]
    fn nothing_private_is_left_in_any_file() {
        const PRIVATE: [&str; 11] = [
            "Zqpers", "zqnas", "Zqtmdb", "Zqchoice", "Zqline", "zqhash", "own cut", "ZQDRIVE", "ZQ_TOKEN", "Zqprogram",
            "Zq Folder",
        ];
        for (file, value) in files() {
            let text = cleaned(file, &value).0.to_string();
            for private in PRIVATE {
                assert!(!text.contains(private), "{file} holds {private}: {text}");
            }
            assert!(!text.contains(":\\") && !text.contains(OTHER) && !text.contains("2026-12"), "{file}: {text}");
        }
    }

    /// `value` with `text` in the place of every text that it holds.
    fn planted(value: &Value, text: &str) -> Value {
        match value {
            Value::String(_) => json!(text),
            Value::Array(list) => list.iter().map(|item| planted(item, text)).collect(),
            Value::Object(fields) => {
                Value::Object(fields.iter().map(|(key, field)| (key.clone(), planted(field, text))).collect())
            }
            _ => value.clone(),
        }
    }

    #[test]
    fn a_path_in_the_place_of_every_text_passes_nowhere() {
        const PATHS: [&str; 6] = [
            "C:\\Zqsecret\\x",
            "\\\\zqsecret\\x",
            "//zqsecret/x/y",
            "/Users/Zqsecret/x",
            "C:/Zqsecret",
            "file:///Zqsecret",
        ];
        for path in PATHS {
            for (file, value) in files() {
                let text = cleaned(file, &planted(&value, path)).0.to_string();
                assert!(!text.to_lowercase().contains("zqsecret"), "{file} lets {path} pass: {text}");
            }
        }
    }

    /// Whether `value` holds something at a row's path.
    fn stands_in(path: &str, value: &Value) -> bool {
        let Some(steps) = path.strip_prefix('/') else { return true };
        let (step, rest) = steps.split_at(steps.find('/').unwrap_or(steps.len()));
        match value {
            Value::Array(list) if step.starts_with('*') => list.iter().any(|item| stands_in(rest, item)),
            Value::Array(list) => {
                let item = step.parse().ok().and_then(|at: usize| list.get(at));
                item.is_some_and(|item| stands_in(rest, item))
            }
            Value::Object(fields) if step.starts_with('*') => fields.values().any(|field| stands_in(rest, field)),
            _ => value.get(step).is_some_and(|field| stands_in(rest, field)),
        }
    }

    /// No row is misspelled or left over: each one has its field in the made-up files, in an answer of TheDiscDB, or in
    /// the few parts here that stand in for another part of the same file.
    #[test]
    fn every_row_has_its_field() {
        let mut files = files();
        let error = json!({ "error": "too short", "rev_error": "too short" });
        let candidate =
            json!({ "measures": error, "reverse": error, "swapped": error, "peer": { "measures": error } });
        let skipped = json!({ "skipped": "not here" });
        let tags = json!({
            "tag_duration": "", "tag_source_id": "", "tag__statistics_tags": "", "tag__statistics_writing_app": "",
        });
        files.extend([
            (
                "decide.json",
                json!({ "audio": [{ "candidates": [candidate] }], "subtitles": skipped, "decision": skipped }),
            ),
            ("mkvmerge.json", json!({ "tracks": [{ "properties": tags }] })),
            ("thediscdb-hash.json", json!({ "titles": [{ "comment": "Zq" }] })),
            ("thediscdb-discid.json", json!([{ "titles": [{ "comment": "Zq" }] }])),
        ]);
        for (file, head) in [("thediscdb-hash.json", "dischash-"), ("thediscdb-discid.json", "discid-")] {
            files.extend(answers(head).into_iter().map(|(_, text)| (file, serde_json::from_str(&text).unwrap())));
        }
        let mut every = json!({
            "state": "Zq", "mode": "copy", "after_copy": true, "approved": ["read_errors"], "held": "after_copy",
            "class": "Unknown",
        });
        (every["from"], every["return_to"]) = (every.clone(), every.clone());
        files.push(("state.json", json!({ "state": every })));
        files.push(("transitions.jsonl", json!({ "old": every, "new": every })));
        let mut left_over = Vec::new();
        for table in TABLES {
            for (path, _) in table.rows {
                let mut own = files.iter().filter(|(file, _)| *file == table.file);
                if !own.any(|(_, value)| stands_in(path, value)) {
                    left_over.push((table.file, *path));
                }
            }
        }
        assert_eq!(left_over, []);
    }

    /// PR-R1 for the states and the actions of a job. `I never said that` has the shape of a `Word`, so only the paths
    /// of the rows can keep it out.
    #[test]
    fn a_field_of_a_state_or_an_action_that_no_row_names_stays_out() {
        let failed =
            json!({ "state": "Failed", "class": "Unknown", "from": { "state": "Ejected", "after_copy": true } });
        let waits =
            json!({ "state": "AwaitingSpace", "return_to": { "state": "Decided", "approved": ["read_errors"] } });
        let actions = json!([
            { "action": "StartTimer", "minutes": 10 },
            { "action": "Notify", "event": { "event": "waiting", "reason": "space" } },
        ]);
        let line = |old: &Value, new: &Value| json!({ "old": old, "new": new, "actions": actions });
        let files: [(&str, Value, &[&str]); 4] = [
            ("state.json", json!({ "state": failed }), &["/state", "/state/from"]),
            ("state.json", json!({ "state": waits }), &["/state", "/state/return_to"]),
            ("transitions.jsonl", line(&failed, &waits), &["/old", "/old/from", "/new", "/new/return_to"]),
            (
                "transitions.jsonl",
                line(&waits, &failed),
                &["/old", "/old/return_to", "/new", "/new/from", "/actions/0", "/actions/1", "/actions/1/event"],
            ),
        ];
        let said = "I never said that";
        assert!(is_word(said));
        let mut passed = Vec::new();
        for (file, whole, places) in files {
            assert_eq!(cleaned(file, &whole), (whole.clone(), Cuts::default()), "{file}");
            for place in places {
                for new in [json!(said), json!([said]), json!({ "er": said })] {
                    let mut more = whole.clone();
                    more.pointer_mut(place).unwrap()["said"] = new.clone();
                    let path = format!("{place}/said").replace("/0/", "/*/").replace("/1/", "/*/");
                    let out = (cleaned(file, &more), without_ruling(rows_of(file), &more));
                    if out != ((whole.clone(), Cuts { unknown: 1, ..Cuts::default() }), vec![path]) {
                        passed.push(format!("{file} {place}/said = {new}"));
                    }
                }
            }
        }
        assert_eq!(passed, Vec::<String>::new());
    }

    /// Every state and every action that `job::reduce` can give, from a new job on: each has a row for each of its
    /// fields, so a state that holds another one never holds a third.
    #[test]
    fn every_state_and_every_action_of_a_job_passes_as_it_is() {
        let outputs = OutputCause::ALL.map(|cause| (FailureClass::Output, Some(cause)));
        let failures = FailureClass::ALL.map(|class| (class, None)).into_iter().chain(outputs);
        // The fields of every event at once; each event reads its own.
        let mut fields = Vec::new();
        for ((class, output), tool) in failures.flat_map(|failure| Tool::ALL.map(|tool| (failure, tool))) {
            for (yes, mode, disposition) in [(true, "copy", "auto_file"), (false, "direct", "needs_review")] {
                fields.push(json!({
                    "failure": { "class": class, "output": output }, "tool": tool, "mode": mode, "last": yes,
                    "second": yes, "scan_listed_titles": yes, "hash_errors": yes, "disposition": disposition,
                    "has_path": yes, "reasons": ["read_errors"], "approved_reasons": ["read_errors"],
                    "disc_present": yes, "overrides": overrides(),
                }));
            }
        }
        let mut events: Vec<Event> = Vec::new();
        for name in words_of::<Event>("event") {
            for mut event in fields.iter().cloned() {
                event["event"] = json!(name);
                let event = serde_json::from_value(event).unwrap();
                if !events.contains(&event) {
                    events.push(event);
                }
            }
        }
        let (first, begun) = new_job();
        let (mut states, mut actions) = (vec![first], begun);
        let mut at = 0;
        while let Some(state) = states.get(at).cloned() {
            for (new, asked) in events.iter().filter_map(|event| reduce(&state, event).ok()) {
                if !states.contains(&new) {
                    states.push(new);
                }
                for action in asked {
                    if !actions.contains(&action) {
                        actions.push(action);
                    }
                }
            }
            at += 1;
        }
        let names: BTreeSet<String> = states.iter().map(|state| state.as_str().to_string()).collect();
        assert_eq!(names, words_of::<State>("state"));
        let actions = json!(actions);
        let names: BTreeSet<String> =
            actions.as_array().unwrap().iter().map(|action| action["action"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, words_of::<Action>("action"));
        for state in states {
            for (file, value) in [
                ("state.json", json!({ "state": state })),
                ("transitions.jsonl", json!({ "old": state, "new": state, "actions": actions })),
            ] {
                assert_eq!(cleaned(file, &value), (value, Cuts::default()), "{file}");
            }
        }
    }

    /// A replay cleans its own results with the same tables, and compares the two.
    #[test]
    fn a_cleaned_file_cleaned_again_is_the_same() {
        for (file, value) in files() {
            let (once, _) = cleaned(file, &value);
            let mut again = Shared::new(0, OWN, Vec::new());
            let mut cuts = Cuts::default();
            assert_eq!(clean(rows_of(file), &once, &mut again, &mut cuts), once, "{file}");
            assert_eq!(cuts, Cuts::default(), "{file}");
        }
    }

    /// TheDiscDB's saved answers whose names start with `head`, each with its name; an empty one is a miss.
    fn answers(head: &str) -> Vec<(String, String)> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/thediscdb-api");
        let paths = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        let named = paths.map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), path));
        let own = named.filter(|(name, _)| name.starts_with(head));
        let texts = own.map(|(name, path)| (name, std::fs::read_to_string(path).unwrap()));
        texts.filter(|(_, text)| !text.trim().is_empty()).collect()
    }

    #[test]
    fn a_cleaned_thediscdb_answer_reads_as_the_same_record() {
        for (file, head) in [("thediscdb-hash.json", "dischash-"), ("thediscdb-discid.json", "discid-")] {
            let read = |text: &str, name: &str| match head {
                "dischash-" => parse_dischash(text, name).unwrap().into_iter().collect(),
                _ => parse_discid(text, name).unwrap(),
            };
            let mut records = 0;
            for (name, text) in answers(head) {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(without_ruling(rows_of(file), &value), Vec::<String>::new(), "{name}");
                let (out, cuts) = cleaned(file, &value);
                assert_eq!(cuts, Cuts::default(), "{name}");
                let was = read(&text, &name);
                assert_eq!(read(&out.to_string(), &name), was, "{name}");
                records += was.len();
            }
            assert!(records > 2, "{file}: {records} records");
        }
    }

    /// TMDb's title, year, original language, episode name and counts, wherever a file copies them.
    #[test]
    fn no_value_of_tmdb_passes() {
        let (state, _) = cleaned("state.json", &state());
        let (decide, _) = cleaned("decide.json", &decide());
        let (_, search) = files().into_iter().find(|(name, _)| *name == "tmdb-search.json").unwrap();
        let (search, _) = cleaned("tmdb-search.json", &search);
        assert_eq!(search, json!({ "queries": ["ZQ FILM", "Zq Film"] }));
        let identity = &state["plan"]["identity"];
        for key in ["title", "year", "original_language"] {
            assert_eq!(identity.get(key), None, "{key}");
        }
        assert_eq!((&identity["tmdb"], &identity["evidence"]), (&json!({ "kind": "tv", "id": 900201 }), &json!([])));
        let wanted = json!({ "original": [], "english": ["eng"], "original_is_english": false });
        assert_eq!(state["plan"]["wanted"], wanted);
        assert_eq!(state["plan"]["titles"][1]["role"], json!({ "role": "episode", "season": 1, "episodes": [4] }));
        assert_eq!(state["plan"]["session"].get("episode_count"), None);
        assert_eq!(state["plan"]["evidence"]["sentences"], json!([REFRESHED_IDENTITY]));
        assert_eq!(state["titles"][0]["decision"]["unlisted"], json!({ "season": 1, "episodes": [9] }));
        for key in ["short", "misnumbered", "off_length"] {
            assert_eq!(state["titles"][0]["decision"].get(key), None, "{key}");
        }
        assert_eq!(decide["subtitles"].get("orig_lang"), None);
        let role = json!({ "role": "keep", "review": "subtitle_ambiguous" });
        assert_eq!(decide["subtitles"]["streams"][0]["decide"], role);
        for text in [state.to_string(), decide.to_string()] {
            for planted in ["Zqtmdb", "qz", "1913", "77", ":71", "7913", "7914", "7915"] {
                assert!(!text.contains(planted), "{planted}: {text}");
            }
        }
    }

    #[test]
    fn a_missing_episode_count_does_not_close_a_session() {
        for count in [json!(5), Value::Null] {
            let mut stored = session();
            stored["episode_count"] = count;
            let (out, _) = cleaned("sessions.json", &json!({ "format": "lazymkv sessions v1", "sessions": [stored] }));
            let kept = &out["sessions"][0];
            assert!(kept.get("episode_count").is_none_or(Value::is_null), "{kept}");
            let mut read: SeasonSession = serde_json::from_value(kept.clone()).unwrap();
            assert_eq!((read.episode_count, read.closed, read.assigned.len()), (None, false, 4));
            assign(&mut read, OWN, &[(5, 2)]);
            assert!(!read.closed);
        }
    }

    #[test]
    fn another_disc_of_the_session_has_the_same_number_in_every_file() {
        let (mut shared, mut cuts) = (shared(), Cuts::default());
        let state = clean(rows_of("state.json"), &state(), &mut shared, &mut cuts);
        let mut reordered = session();
        reordered["discs"] = json!([THIRD, OWN, OTHER]);
        let sessions = clean(rows_of("sessions.json"), &json!({ "sessions": [reordered] }), &mut shared, &mut cuts);
        assert_eq!(state["plan"]["session"]["discs"], json!(["disc-1", OWN, "disc-2"]));
        assert_eq!(sessions["sessions"][0]["discs"], json!(["disc-2", OWN, "disc-1"]));
        let assigned = |session: &Value| {
            let list = session["assigned"].as_array().unwrap();
            list.iter().map(|entry| entry["fingerprint"].clone()).collect::<Vec<Value>>()
        };
        let want = [json!("disc-1"), json!("disc-1"), json!("disc-2"), json!(OWN)];
        assert_eq!(assigned(&state["plan"]["session"]), want);
        assert_eq!(assigned(&sessions["sessions"][0]), want);
    }

    #[test]
    fn a_typed_name_has_the_same_number_in_every_file() {
        let (mut shared, mut cuts) = (shared(), Cuts::default());
        let mut other = review();
        other["overrides"]["titles"][0]["edition"] = json!("Zq second name");
        let second = clean(rows_of("review.json"), &other, &mut shared, &mut cuts);
        assert_eq!(second["overrides"]["titles"][0]["edition"], json!("Typed name 1"));
        let own = json!("Typed name 2");
        let state = clean(rows_of("state.json"), &state(), &mut shared, &mut cuts);
        assert_eq!(state["plan"]["titles"][0]["role"]["edition"], own);
        assert_eq!(state["titles"][0]["decision"]["edition"], own);
        let known = clean(rows_of("remembered.json"), &remembered(), &mut shared, &mut cuts);
        assert_eq!(known["titles"][0]["role"]["edition"], own);
        let approved = clean(rows_of("transitions.jsonl"), &transitions()[8], &mut shared, &mut cuts);
        assert_eq!(approved["event"]["overrides"]["titles"][0]["edition"], own);
        assert_eq!(approved["event"]["overrides"]["collision"][0], json!({ "path": "", "action": "keep_both" }));
    }

    /// LF-R22: the answer that names a folder of the library goes with its key, and as a ruling it is not counted. The
    /// user's word for it, a number of the sheet's list or `new`, passes as every answer's word does.
    #[test]
    fn a_folder_answer_stays_out_of_a_report() {
        let approved = transitions().into_iter().find(|line| line["event"]["event"] == "ReviewApproved").unwrap();
        for (file, value, at) in
            [("review.json", review(), "/overrides"), ("transitions.jsonl", approved, "/event/overrides")]
        {
            let with = |folder: Option<Value>| {
                let mut value = value.clone();
                let answers = value.pointer_mut(at).unwrap().as_object_mut().unwrap();
                answers.remove("folder");
                answers.extend(folder.map(|folder| ("folder".to_string(), folder)));
                value
            };
            let without = cleaned(file, &with(None));
            for folder in [json!({ "use": "Zq Folder (2001)" }), json!("new")] {
                let value = with(Some(folder));
                assert_eq!(cleaned(file, &value), without, "{file}");
                assert_eq!(without_ruling(rows_of(file), &value), Vec::<String>::new(), "{file}");
            }
            assert_eq!(without.0.pointer(at).unwrap().get("folder"), None, "{file}");
            let read: Overrides = serde_json::from_value(without.0.pointer(at).unwrap().clone()).unwrap();
            assert_eq!((read.folder, read.season), (None, Some(1)), "{file}");
        }
        for word in ["1", "new"] {
            let mut answers = review();
            answers["reviews"][0]["named"] = json!({ "folder": word });
            assert_eq!(cleaned("review.json", &answers).0["reviews"][0]["named"], json!({ "folder": word }));
        }
    }

    /// The count says what kind of thing went, for a value that has no ruling or does not fit its pass too.
    #[test]
    fn a_value_that_is_taken_out_with_a_path_in_it_counts_as_a_path() {
        let one_path = Cuts { paths: 1, ..Cuts::default() };
        assert_eq!(cleaned("state.json", &json!({ "zq_new": "C:\\Zq\\x" })).1, one_path);
        assert_eq!(one(Pass::LevelFolder, json!("/Zq/other")), (None, one_path));
        let mut cuts = Cuts::default();
        let half = "{ \"message\": \"C:\\\\Zq";
        assert_eq!(clean_lines(rows_of("transitions.jsonl"), half, &mut shared(), &mut cuts), "");
        assert_eq!(cuts, one_path);
    }

    #[test]
    fn a_cut_last_line_of_the_transitions_is_dropped() {
        let lines: Vec<String> = transitions().iter().map(Value::to_string).collect();
        let whole = lines.join("\n") + "\n";
        let table = rows_of("transitions.jsonl");
        let mut cuts = Cuts::default();
        let out = clean_lines(table, &whole, &mut shared(), &mut cuts);
        assert_eq!((out.lines().count(), out.ends_with('\n')), (lines.len(), true));
        for (at, line) in out.lines().enumerate() {
            let read: Transition = serde_json::from_str(line).unwrap();
            assert_eq!(read.time_unix, at as u64);
        }
        assert!(out.contains(r#"{"action":"StartTimer","minutes":15}"#), "{out}");
        let half = &whole[..whole.len() - 40];
        let mut more = Cuts::default();
        let kept = clean_lines(table, half, &mut shared(), &mut more);
        assert_eq!(kept.lines().collect::<Vec<&str>>(), out.lines().take(lines.len() - 1).collect::<Vec<&str>>());
        assert_eq!(more.unknown, cuts.unknown + 1);
        assert_eq!(clean_lines(table, "", &mut shared(), &mut cuts), "");
    }

    #[test]
    fn a_settings_file_keeps_no_folder_no_tool_path_and_no_agent_command() {
        let (out, cuts) = cleaned("settings.json", &settings());
        let roots = ["staging_root", "movies_root", "tv_root", "tuning_root"].map(|key| out[key].clone());
        let made_up = ["/report/staging", "/report/movies", "/report/shows", "/report/tuning"];
        assert_eq!(roots, made_up.map(|root| json!(root)));
        for key in ["tool_paths", "menu_agent_command", "menu_agent_env"] {
            assert_eq!(out.get(key), None, "{key}");
        }
        assert_eq!((&out["auto_threshold"], &out["makemkv_min_version"]), (&json!(0.85), &json!("2.0.0")));
        assert_eq!(cuts, Cuts::default());
        let unset = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(cleaned("settings.json", &unset).0["movies_root"], Value::Null);
    }

    #[test]
    fn the_decision_keeps_its_choices_and_loses_its_path_with_the_title_and_the_text_hash() {
        let (out, _) = cleaned("decide.json", &decide());
        let kept = &out["decision"]["decision"];
        assert_eq!(kept.get("path"), None);
        assert_eq!((&kept["edition"], &kept["copy"]), (&json!("Typed name 1"), &json!(2)));
        assert_eq!(kept["resolution"], json!("2160p"));
        let was = decision();
        for part in ["layout", "confidences", "reviews", "disposition"] {
            assert_eq!(kept[part], was[part], "{part}");
        }
        for part in ["kept", "dropped", "reference", "confidence", "reviews"] {
            assert_eq!(kept["audio"][part], was["audio"][part], "{part}");
            assert_eq!(kept["subtitles"][part], was["subtitles"][part], "{part}");
        }
        assert_eq!(kept["subtitles"]["set_aside"], was["subtitles"]["set_aside"]);
        assert_eq!(kept["audio"]["menu"][0]["choices"], json!([]));
        assert_eq!(out["subtitles"]["text_sha1"], json!({}));
        assert_eq!(out["decision"]["facts"], decide()["decision"]["facts"]);
        assert_eq!(kept["notes"][0]["detail"], json!("kept beside [cut]"));
    }

    /// `ffprobe` gives the name of the film in the title of a chapter, in the file's own tags and in the file's name.
    /// None of them goes in, and nobody is told that something was cut: a row says that they stay out.
    #[test]
    fn a_header_loses_the_films_name_and_keeps_what_a_replay_reads() {
        let (out, cuts) = cleaned("header.json", &header());
        assert_eq!(out["chapters"], json!([{}, {}]), "a chapter's number is a UID, and only the count is read");
        assert_eq!(out["format"], json!({ "duration": "7200.500000" }));
        assert_eq!((out.get("programs"), out.get("stream_groups"), cuts), (None, None, Cuts::default()));
        let marks = json!({
            "default": 1, "original": 0, "comment": 0, "forced": 0, "hearing_impaired": 0, "visual_impaired": 0,
            "attached_pic": 0,
        });
        let sound = json!({
            "index": 1, "codec_type": "audio", "codec_name": "truehd", "profile": "Dolby TrueHD + Dolby Atmos",
            "channels": 8, "channel_layout": "7.1", "disposition": marks, "tags": {
                "language": "eng", "title": "Zq's Surround 7.1", "NUMBER_OF_BYTES-eng": "2100000000",
                "NUMBER_OF_FRAMES-eng": "223437",
            },
        });
        assert_eq!(out["streams"][1], sound);
        assert_eq!(out["streams"][2]["tags"], json!({}));
        assert_eq!(without_ruling(rows_of("header.json"), &header()), Vec::<String>::new());
        // A name in the place of the length is no length, and a field that is not known yet stays out as well.
        let odd = json!({ "format": { "duration": "Zqtmdb" }, "zq": "Zqtmdb", "chapters": [{ "zq": "Zqtmdb" }] });
        assert_eq!(cleaned("header.json", &odd).0, json!({ "format": {}, "chapters": [{}] }));
    }

    #[test]
    fn a_tools_tags_other_than_title_and_language_stay_out() {
        let (out, cuts) = cleaned("ffprobe-streams.json", &ffprobe());
        assert_eq!(out["streams"][0]["tags"], json!({ "language": "eng", "title": "Zq's Surround 7.1" }));
        // Nothing is counted: a row says that these stay out.
        assert_eq!((out.get("format"), cuts.unknown), (None, 0));
        let (out, cuts) = cleaned("mkvmerge.json", &mkvmerge());
        let video = json!({
            "language": "und", "default_track": true, "forced_track": false, "tag_bps": "",
            "tag__statistics_writing_date_utc": "",
        });
        assert_eq!(out["tracks"][0]["properties"], video);
        // The sound track keeps its counts, which a replay reads.
        assert_eq!(out["tracks"][1]["properties"], mkvmerge()["tracks"][1]["properties"]);
        assert_eq!((out.get("file_name"), cuts.unknown), (None, 0));
    }
}
