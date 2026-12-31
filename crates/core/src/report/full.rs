//! The full form of the problem report (PU-11): which files of a job go in, how each is cleaned, and the words for the
//! person who opens the report. `RULINGS` is the first net, together with the tables of `values`; `look` is the second
//! (PR-R2), and what it finds costs the part it stands in.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::look::{look, look_plain, names_this_pc, private_values, Found, Private, OWN_WORDS};
use super::text::{plain_name, write};
use super::values::{clean, clean_lines, table, Pass, Shared};
use super::{lines, Cuts, Form, Report, Section};
use crate::robot::split_fields;

/// The files of one job's folder, as the caller read them (PU-11).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobFiles {
    /// Each file's name, relative to the job's folder and with `/` between its parts, and its bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// The names of the files that could not be read.
    pub unreadable: Vec<String>,
}

/// What is private about the PC that the report is made on, as the caller found it (PR-R2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThisPc {
    /// The names of its users.
    pub user_names: Vec<String>,
    /// The names of the PC.
    pub computer_names: Vec<String>,
    /// Folders that are its own, such as the user's and the engine's.
    pub folders: Vec<String>,
}

/// How a file that goes in is cleaned (PU-11). Each names a function of `lines` or `values`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleaner {
    /// A JSON file, value by value, by the table with this name (`values::clean`).
    Values(&'static str),
    /// A file of JSON lines, by the table with this name (`values::clean_lines`).
    ValueLines(&'static str),
    /// MakeMKV's output (`lines::makemkv`). One that is not UTF-8 is read as the engine reads it, with U+FFFD for the
    /// bytes that are none; any other file that is not UTF-8 is left out, but for `FailedCopy`.
    MakeMkv,
    /// The disc's name in its own `bdmt` file (`lines::bdmt`).
    Bdmt,
    /// The name and version of a tool (`lines::version`).
    Version,
    /// How the lookups ended (`lines::lookup_status`).
    LookupStatus,
    /// The packets of a subtitle stream, as numbers (`lines::packets`). The part is called `….packets.txt`.
    Packets,
    /// The hashes of the audio streams (`lines::streamhash`).
    StreamHash,
    /// The same from the folder of an audio level pass. It goes in as the title's own `streamhash.txt` when that is
    /// missing or cannot be read.
    LevelStreamHash,
    /// The last lines of a remux of mkvmerge's, only when it failed (`lines::last_lines`).
    FailedRemux,
    /// What FFmpeg said of a copy, only when it failed (`lines::copy_lines`). Of one that is not UTF-8 only the lines
    /// that are not are left out.
    FailedCopy,
}

/// What the full form does with a file (PR-R1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    /// It goes in, cleaned.
    In(Cleaner),
    /// It stays out. The text says in words what the file is, for the list in the introduction.
    Out(&'static str),
}

use Cleaner::{
    Bdmt, FailedCopy, FailedRemux, LevelStreamHash, LookupStatus, MakeMkv, Packets, StreamHash, ValueLines, Values,
    Version,
};
use Ruling::{In, Out};

const TMDB: &str = "what TMDb answered";
const DISC_LISTS: &str = "lists of the disc's files, which a replay does not need";
const DISC_FILES: &str = "the disc's own files";
const DRIVES: &str = "the drives of this PC, with their serial numbers";
const PROFILES: &str = "the profiles that lazymkv gives to MakeMKV";
const BESIDE: &str = "what the tools printed beside their output";
const SUBTITLES: &str = "the subtitles, and what was read from them";
const MEASURED: &str = "measurements of the sound, and earlier attempts";
const PROGRESS: &str = "how far a copy got";
const PIECES: &str = "pieces of the film, listed to compare the file with the rip";
const MENU: &str = "the map of the disc's menu, and what an agent program wrote";
const FOLDERS: &str = "the names of folders in the library";
const FOUND: &str = "the header of a file that was in the library";
const HALF_WRITTEN: &str = "half-written files";
const GOOD_REMUX: &str = "the output of a remux that did not fail";
const ENDED_WITH_0: &str = "the output of a copy that ended with code 0";

pub(super) const NOT_READ: &str = "it could not be read";
pub(super) const NOT_UTF8: &str = "it is not UTF-8 text";
pub(super) const NOT_JSON: &str = "it is not whole JSON";
pub(super) const ODD: &str = "it does not hold what lazymkv writes there";
const NO_NAME: &str = "it gives no name of the disc that may go in";
pub(super) const NO_VERSION: &str = "it gives no version that lazymkv can read";
const COPY_IS_HERE: &str = " A copy of what it held is in its place.";

/// The row of the exit files. Such a file goes in only beside the output of a call that another row names whole.
const EXIT: &str = "*.exit.json";

/// What happens to each file of a job, by its name (PR-R1); a report has its parts in this order. The first row that
/// fits a name counts, and a name that no row fits stays out. `<t>` is a title's folder, such as `t00-00800`; `<n>` is
/// a number and `<l>` a language of three letters; `*` at the start is any name, and inside a part any text; `**` is
/// all that lies in a folder.
pub const RULINGS: &[(&str, Ruling)] = &[
    ("settings.json", In(Values("settings.json"))),
    ("state.json", In(Values("state.json"))),
    ("transitions.jsonl", In(ValueLines("transitions.jsonl"))),
    ("meta.json", In(Values("meta.json"))),
    ("nav/BDMV/META/DL/bdmt_<l>.xml", In(Bdmt)),
    ("scan.txt", In(MakeMkv)),
    ("rescan-<n>.txt", In(MakeMkv)),
    ("copy-scan.txt", In(MakeMkv)),
    ("copy-rescan-<n>.txt", In(MakeMkv)),
    ("<t>/rip.txt", In(MakeMkv)),
    ("<t>/extract.txt", In(MakeMkv)),
    // The output of a run that the engine stopped (`steps::keep_stopped`). Its other files stay out.
    ("<t>/rip-stopped-<n>.txt", In(MakeMkv)),
    ("<t>/extract-stopped-<n>.txt", In(MakeMkv)),
    ("backup.txt", In(MakeMkv)),
    ("mkvmerge-version.txt", In(Version)),
    ("ffprobe-version.txt", In(Version)),
    ("ffmpeg-version.txt", In(Version)),
    (EXIT, In(Values(EXIT))),
    ("thediscdb-hash.json", In(Values("thediscdb-hash.json"))),
    ("thediscdb-discid.json", In(Values("thediscdb-discid.json"))),
    ("lookup-status.txt", In(LookupStatus)),
    ("tmdb-search.json", In(Values("tmdb-search.json"))),
    ("remembered.json", In(Values("remembered.json"))),
    ("sessions.json", In(Values("sessions.json"))),
    ("review.json", In(Values("review.json"))),
    ("<t>/rip-summary.json", In(Values("rip-summary.json"))),
    ("<t>/header.json", In(Values("header.json"))),
    // The rip's header in a job from before `ffprobe` read it.
    ("<t>/mkvmerge.json", In(Values("mkvmerge.json"))),
    // The finished file's, and in a job from before `ffprobe` read that too.
    ("<t>/partial-header.json", In(Values("header.json"))),
    ("<t>/partial-mkvmerge.json", In(Values("mkvmerge.json"))),
    ("<t>/copy-check.json", In(Values("copy-check.json"))),
    ("<t>/ffprobe-streams.json", In(Values("ffprobe-streams.json"))),
    ("<t>/passes.json", In(Values("passes.json"))),
    ("<t>/decide.json", In(Values("decide.json"))),
    ("<t>/subs/index.json", In(Values("subs/index.json"))),
    ("<t>/subs/sub-<n>.packets.json", In(Packets)),
    ("<t>/subs-ocr/summary.json", In(Values("subs-ocr/summary.json"))),
    ("<t>/streamhash.txt", In(StreamHash)),
    ("<t>/audio-levels-20ms-*/streamhash.txt", In(LevelStreamHash)),
    ("<t>/remux-mkvmerge.txt", In(FailedRemux)),
    // Before the row of all that the tools printed beside their output, since the first row that fits counts.
    ("<t>/remux-ffmpeg.txt.stderr", In(FailedCopy)),
    ("tmdb.json", Out(TMDB)),
    ("tmdb-record.json", Out(TMDB)),
    ("files.json", Out(DISC_LISTS)),
    ("fingerprint.lazymkv-new/**", Out(DISC_LISTS)),
    ("fingerprint.lazymkv-old/**", Out(DISC_LISTS)),
    ("nav/**", Out(DISC_FILES)),
    ("menu-files/**", Out(DISC_FILES)),
    ("menu-files.lazymkv-new/**", Out(DISC_FILES)),
    ("job.log", Out("the log of the calls, with whole command lines")),
    ("drive-list.txt", Out(DRIVES)),
    ("drive-list-<n>.txt", Out(DRIVES)),
    ("job.mmcp.xml", Out(PROFILES)),
    ("fallback.mmcp.xml", Out(PROFILES)),
    ("*.stderr", Out(BESIDE)),
    ("*.timing.jsonl", Out(BESIDE)),
    ("*.makemkv-debug.txt", Out(BESIDE)),
    ("<t>/evidence-ffmpeg.txt", Out(SUBTITLES)),
    // In a job from before FFmpeg copied the subtitles out.
    ("<t>/evidence-mkvmerge.txt", Out(SUBTITLES)),
    ("<t>/remux-ffmpeg.txt", Out(PROGRESS)),
    // They are never kept. The rows let their exit files in.
    ("<t>/piece-<n>-rip", Out(PIECES)),
    ("<t>/piece-<n>-file", Out(PIECES)),
    ("<t>/subs/**", Out(SUBTITLES)),
    ("<t>/subs-ocr/**", Out(SUBTITLES)),
    ("<t>/audio-levels-20ms-*/**", Out(MEASURED)),
    ("<t>/streamhash-ffmpeg.txt", Out(MEASURED)),
    ("<t>/extra-streamhash.txt", Out(MEASURED)),
    ("<t>/probe-summary.json", Out(MEASURED)),
    ("<t>/attempt-<n>/**", Out(MEASURED)),
    ("review-labels.json", Out(MENU)),
    ("menu-agent.json", Out(MENU)),
    ("menu-agent-plan.json", Out(MENU)),
    ("menu-agent.stop", Out(MENU)),
    ("menu-map.json", Out(MENU)),
    ("menu-off.tsv", Out(MENU)),
    ("folder.json", Out(FOLDERS)),
    ("filing.json", Out(FOLDERS)),
    ("<t>/found-header.json", Out(FOUND)),
    ("<t>/found-mkvmerge.json", Out(FOUND)),
    ("*.lazymkv-tmp", Out(HALF_WRITTEN)),
    ("*.partial", Out(HALF_WRITTEN)),
    ("copy-scan.txt.new", Out(HALF_WRITTEN)),
];

/// The files that only the engine writes. In a report they lie in `engine/`, since `lazymkv-dev` takes a folder with a
/// `state.json` at its top for the engine's own (PR-R13).
const ENGINES: [&str; 6] =
    ["settings.json", "state.json", "transitions.jsonl", "review.json", "remembered.json", "sessions.json"];

/// What the full form does with the file of this name; None for a name that lazymkv does not know, which stays out
/// (PR-R1).
pub fn ruling(name: &str) -> Option<&'static Ruling> {
    row(name).map(|row| &RULINGS[row].1)
}

/// The first row of `RULINGS` that fits a file's name.
fn row(name: &str) -> Option<usize> {
    RULINGS.iter().position(|&(pattern, _)| match name.strip_suffix(&EXIT[1..]) {
        // A `.stderr` is what a call printed, and no call's output of its own.
        Some(call) if pattern == EXIT => {
            let whole = |output: &str| !output.contains('*') && !output.ends_with(".stderr");
            RULINGS.iter().any(|&(output, _)| whole(output) && fits(output, call))
        }
        _ => pattern != EXIT && fits(pattern, name),
    })
}

/// Whether a row's pattern fits a file's name.
fn fits(pattern: &str, name: &str) -> bool {
    if let Some(end) = pattern.strip_prefix('*') {
        return name.strip_suffix(end).is_some_and(|start| !start.is_empty());
    }
    let mut parts = name.split('/');
    for pattern in pattern.split('/') {
        match parts.next() {
            Some(part) if pattern == "**" => return !part.is_empty(),
            Some(part) if part_fits(pattern, part) => {}
            _ => return false,
        }
    }
    parts.next().is_none()
}

/// Whether one part of a pattern fits one part of a name.
fn part_fits(pattern: &str, part: &str) -> bool {
    if pattern == "<t>" {
        return part.strip_prefix('t').and_then(|rest| rest.split_once('-')).is_some_and(|(number, source)| {
            // A part holds no `/`, so a plain name is one part here.
            number.len() >= 2 && number.bytes().all(|c| c.is_ascii_digit()) && plain_name(source)
        });
    }
    let found = ["<n>", "<l>", "*"].into_iter().find_map(|place| Some((place, pattern.split_once(place)?)));
    let Some((place, (before, after))) = found else {
        return pattern == part;
    };
    part.strip_prefix(before).and_then(|rest| rest.strip_suffix(after)).is_some_and(|text| match place {
        "<n>" => !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()),
        "<l>" => text.len() == 3 && text.bytes().all(|c| c.is_ascii_alphabetic()),
        _ => !text.is_empty(),
    })
}

/// A finished report and the facts that the command prints about it (PU-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// The report.
    pub report: Report,
    /// Each name of the disc that stands in the report (PR-R3), once and as the report has it, so a tab can stand in
    /// one. The disc's own names come first: its label, MakeMKV's names for it, its public name, what lazymkv made of
    /// these, and TheDiscDB's names for it. Then come the names of its titles and tracks, and every other text that
    /// passes as a name. A label, the disc's own names, TheDiscDB's title of the film or show and the searched names
    /// are here when they hold a letter or a digit; TheDiscDB's other names and a title's name or comment when they
    /// hold a letter. Another text, such as a track's `Surround 5.1`, names nothing when it has only numbers and words
    /// of lazymkv or MakeMKV, and is not here. The list can be long: the command shows as much of it as a person can
    /// read.
    pub disc_names: Vec<String>,
    /// Whether one of `disc_names` may hold the name of a user or of this PC: a hint of one is enough, so it can be
    /// wrong. The name stays in the report, since it is the disc's own (PR-R4), and the command advises the small form.
    pub names_this_pc: bool,
    /// What cleaning took out of the parts that went in.
    pub cuts: Cuts,
    /// A sentence for each part that was left out because something was wrong with it. None of them holds the value
    /// that was wrong. A file that stays out by `RULINGS` is not among them.
    pub left_out: Vec<String>,
}

/// The full form of the report of one job (PU-11): every file that `RULINGS` lets in, cleaned. A part that cannot be
/// cleaned is left out and named, and so is one in which the last look still finds something (PR-R2). `version` is
/// lazymkv's own. The error is a sentence for a person: the finished text still held something private, so there is no
/// report.
pub fn full_report(files: &JobFiles, pc: &ThisPc, version: &str) -> Result<Made, String> {
    let private = private_values(files, pc);
    let mut job: BTreeMap<&str, Option<&[u8]>> = BTreeMap::new();
    for (name, bytes) in &files.files {
        job.entry(name).or_insert(Some(bytes));
    }
    for name in &files.unreadable {
        job.entry(name).or_insert(None);
    }
    let mut known: Vec<(usize, &str)> = job.keys().filter_map(|name| Some((row(name)?, *name))).collect();
    known.sort();
    let unread = unread_unknown(&job);
    let mut stay_out = StayOut { unknown: job.len() - known.len() - unread, kinds: Vec::new() };

    let mut shared = shared(&job, &private);
    let mut sections: Vec<Section> = Vec::new();
    let mut cuts = Cuts::default();
    let mut left_out: Vec<String> = Vec::new();
    let mut not_utf8: Vec<String> = Vec::new();
    for (row, name) in known {
        let cleaner = match RULINGS[row].1 {
            In(cleaner) => cleaner,
            Out(kind) => {
                stay_out.count(kind);
                continue;
            }
        };
        let part = match part_name(cleaner, name, &job, &sections) {
            Ok(part) => part,
            Err(kind) => {
                stay_out.count(kind);
                continue;
            }
        };
        if let Some(found) = look_plain(&part, &private) {
            left_out.push(held_in_name(found));
            continue;
        }
        let mut taken = Cuts::default();
        let text = match job[name] {
            Some(bytes) => cleaned(cleaner, bytes, &mut shared, &mut taken),
            None => Err(NOT_READ),
        };
        // JSON and MakeMKV's output write a `\` as two.
        let look = if matches!(cleaner, Values(_) | ValueLines(_) | MakeMkv) { look } else { look_plain };
        let text = text.map_err(str::to_string).and_then(|text| match look(&text, &private) {
            Some(found) => Err(still_held(found)),
            None => Ok(text),
        });
        match text {
            Ok(text) => {
                cuts.paths += taken.paths;
                cuts.names += taken.names;
                cuts.unknown += taken.unknown;
                if cleaner == MakeMkv && job[name].is_some_and(|bytes| std::str::from_utf8(bytes).is_err()) {
                    not_utf8.push(part.clone());
                }
                if cleaner == LevelStreamHash {
                    // The title's own file was there, and something was wrong with it.
                    let own = |line: &&mut String| line.starts_with(&format!("{part} was left out: "));
                    if let Some(line) = left_out.iter_mut().find(own) {
                        line.push_str(COPY_IS_HERE);
                    }
                }
                sections.push(Section { name: part, text });
            }
            Err(fault) => left_out.push(left_out_line(&part, &fault)),
        }
    }

    left_out.extend(unread_line(unread));
    let intro = introduction(version, cuts, &not_utf8, &left_out, &stay_out, &missing(&job, &sections));
    let disc_names = disc_names(&sections);
    let names_this_pc = disc_names.iter().any(|name| names_this_pc(name, &private));
    let in_intro = look_plain(&intro, &private);
    let report = Report { form: Form::Full, intro, sections };
    match in_intro.or_else(|| look(&write(&report), &private)) {
        Some(found) => Err(no_report(found)),
        None => Ok(Made { report, disc_names, names_this_pc, cuts, left_out }),
    }
}

/// How many files and folders could not be read and have a name that no row fits. What was in one is missing from the
/// report without a word, so it is told apart from the files that lazymkv does not know.
pub(super) fn unread_unknown(job: &BTreeMap<&str, Option<&[u8]>>) -> usize {
    job.iter().filter(|(name, bytes)| bytes.is_none() && row(name).is_none()).count()
}

/// The sentence for them; None when there is none. It gives no name, since such a name can be anything.
pub(super) fn unread_line(number: usize) -> Option<String> {
    let what = match number {
        0 => return None,
        1 => "1 file or folder with a name".to_string(),
        _ => format!("{number} files or folders with names"),
    };
    Some(format!("{what} that lazymkv does not know could not be read."))
}

/// The sentence for a person when the finished text of a report still held something private (PR-R2): no report is
/// made.
pub(super) fn no_report(found: Found) -> String {
    format!("No report was made: after cleaning, its text still held {found}. This is a fault in lazymkv.")
}

/// What is wrong with a part in which the last look found something.
pub(super) fn still_held(found: Found) -> String {
    format!("after cleaning it still held {found}")
}

/// The sentence for a part that was left out.
pub(super) fn left_out_line(part: &str, fault: &str) -> String {
    format!("{part} was left out: {fault}.")
}

/// The sentence for a part whose name cannot be given.
fn held_in_name(found: Found) -> String {
    format!("A part was left out: its name held {found}.")
}

/// The name of a file's part in the report, or what the file is when it stays out: a remux that did not fail, a copy
/// that FFmpeg ended with 0, or the hashes of a level folder when the title's own are in the report already.
fn part_name(
    cleaner: Cleaner,
    name: &str,
    job: &BTreeMap<&str, Option<&[u8]>>,
    sections: &[Section],
) -> Result<String, &'static str> {
    match cleaner {
        _ if ENGINES.contains(&name) => Ok(format!("engine/{name}")),
        Packets => Ok(format!("{}.txt", name.trim_end_matches(".json"))),
        LevelStreamHash => {
            let title = name.split('/').next().unwrap_or_default();
            let part = format!("{title}/streamhash.txt");
            // The row of the title's own file comes first, so that file is here unless something was wrong with it.
            if sections.iter().any(|section| section.name == part) { Err(MEASURED) } else { Ok(part) }
        }
        FailedRemux => {
            let exit = exit_of(job, name);
            // mkvmerge ends with 1 after a warning, and lazymkv goes on then.
            let failed = exit.and_then(|exit| exit["exit_code"].as_i64()).is_some_and(|code| code != 0 && code != 1);
            if failed { Ok(name.to_string()) } else { Err(GOOD_REMUX) }
        }
        FailedCopy => {
            let call = name.strip_suffix(".stderr").unwrap_or(name);
            // FFmpeg ends with 0 alone when all went well. An exit file without a code is of a run that did not.
            match exit_of(job, call) {
                Some(exit) if exit["exit_code"] != 0 => Ok(name.to_string()),
                // lazymkv may still have refused what this copy made. The job's message says why, or the extra's note.
                Some(_) => Err(ENDED_WITH_0),
                None => Err(GOOD_REMUX),
            }
        }
        _ => Ok(name.to_string()),
    }
}

/// The exit file of the call whose output is `call`, when the job has it whole.
fn exit_of(job: &BTreeMap<&str, Option<&[u8]>>, call: &str) -> Option<Value> {
    job.get(format!("{call}{}", &EXIT[1..]).as_str()).copied().flatten().and_then(json)
}

/// The file of a job that a part of a full report stands for, by the part's name; None when no full report has a part
/// of that name. So whoever writes a report's parts to a disk writes only names that lazymkv gave, and a report made by
/// a hand cannot bring a `.git/config` or another file that a program obeys.
pub fn file_of_part(part: &str) -> Option<String> {
    let file = match (part.strip_prefix("engine/"), part.strip_suffix(".packets.txt")) {
        (Some(name), _) if ENGINES.contains(&name) => return Some(name.to_string()),
        (_, Some(stream)) => format!("{stream}.packets.json"),
        _ => part.to_string(),
    };
    match ruling(&file)? {
        // An engine's file outside `engine/`, packets that are still JSON, and the hashes of a level folder have
        // another name in a report.
        In(_) if ENGINES.contains(&file.as_str()) => None,
        In(Packets) if file == part => None,
        In(LevelStreamHash) | Out(_) => None,
        In(_) => Some(file),
    }
}

/// A file's text as it goes into the report, or what is wrong with the file.
fn cleaned(cleaner: Cleaner, bytes: &[u8], shared: &mut Shared, cuts: &mut Cuts) -> Result<String, &'static str> {
    let text = String::from_utf8_lossy(bytes);
    // `from_utf8_lossy` gives an owned text only when it had to replace something.
    if matches!(text, Cow::Owned(_)) && !matches!(cleaner, MakeMkv | FailedCopy) {
        return Err(NOT_UTF8);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).replace("\r\n", "\n").replace('\r', "\n");
    match cleaner {
        // TheDiscDB does not know the disc: lazymkv saves its empty answer.
        Values(file) if file.starts_with("thediscdb-") && text.trim().is_empty() => Ok(String::new()),
        Values(file) => {
            let value: Value = serde_json::from_str(&text).map_err(|_| NOT_JSON)?;
            let clean = clean(table(file).ok_or(ODD)?, &value, shared, cuts);
            if clean.is_null() && !value.is_null() { Err(ODD) } else { Ok(format!("{clean:#}\n")) }
        }
        ValueLines(file) => {
            let lines = clean_lines(table(file).ok_or(ODD)?, &text, shared, cuts);
            if lines.is_empty() && !text.trim().is_empty() { Err(NOT_JSON) } else { Ok(lines) }
        }
        MakeMkv => Ok(lines::makemkv(&text, cuts)),
        Bdmt => lines::bdmt(&text).ok_or(NO_NAME),
        Version => match lines::version(&text) {
            Some(version) => Ok(version + "\n"),
            None => Err(NO_VERSION),
        },
        LookupStatus => Ok(lines::lookup_status(&text)),
        Packets => lines::packets(&text).ok_or(ODD),
        StreamHash | LevelStreamHash => Ok(lines::streamhash(&text)),
        FailedRemux => Ok(lines::last_lines(&text, &shared.private, cuts)),
        FailedCopy => Ok(lines::copy_lines(&text, &shared.private, cuts)),
    }
}

/// What the cleaners share: when the job began, its disc, the private names, and TheDiscDB's names of cuts. When
/// `state.json` does not say when the job began, the first step does. When nothing does, every time becomes 0, since a
/// time counted from no beginning would be a date (PR-R7).
fn shared(job: &BTreeMap<&str, Option<&[u8]>>, private: &Private) -> Shared {
    let file = |name: &str| job.get(name).copied().flatten().and_then(json).unwrap_or_default();
    let state = file("state.json");
    let began = state["created_unix"].as_u64().filter(|began| *began > 0);
    let first_step = || steps(job).iter().filter_map(|step| step["time_unix"].as_u64()).filter(|time| *time > 0).min();
    let meta = file("meta.json");
    // The cleaners write the job's own disc as it is, so it has to look like the hash that it is.
    let is_hash = |text: &&str| (8..=64).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_hexdigit());
    let own_disc = [&state, &meta].into_iter().find_map(|file| file["fingerprint"].as_str().filter(is_hash));
    let began = began.or_else(first_step).unwrap_or(u64::MAX);
    let mut shared = Shared::new(began, own_disc.unwrap_or_default(), private.for_sentences().to_vec());
    for name in ["thediscdb-hash.json", "thediscdb-discid.json"] {
        shared.take_discdb_cuts(&file(name));
    }
    shared
}

/// The lines of `transitions.jsonl` that are whole.
fn steps(job: &BTreeMap<&str, Option<&[u8]>>) -> Vec<Value> {
    let bytes = job.get("transitions.jsonl").copied().flatten().unwrap_or_default();
    bytes.split(|byte| *byte == b'\n').filter_map(json).collect()
}

/// A JSON text, or None when it is none.
fn json(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()
}

/// What MakeMKV writes beside the names in a title's file name and in its tree of titles, in small letters:
/// `Zq_t00.mkv` and `Zq - 3 chapter(s) , 1.2 GB`.
const BESIDE_NAMES: [&str; 6] = ["chapter", "s", "kb", "mb", "gb", "mkv"];

/// The ends of the paths of the other rows that give a name: TheDiscDB's name of the release, and its titles' names and
/// comments.
const ALSO_NAMES: [&str; 3] = ["/release/title", "/titles/*/comment", "/titles/*/item/title"];

/// The names of the disc that the parts of a report show as its own (PR-R3), in the order of `Made::disc_names`, each
/// once. What cleaning cut is no name.
fn disc_names(sections: &[Section]) -> Vec<String> {
    let outputs = sections.iter().filter(|section| ruling(&section.name) == Some(&In(MakeMkv)));
    let attributes: Vec<(&str, u32, String)> =
        outputs.flat_map(|section| section.text.lines()).filter_map(attribute).collect();
    let texts = |kind: &str, code: u32| -> Vec<String> {
        let found = attributes.iter().filter(|(of, at, _)| (*of, *at) == (kind, code));
        found.map(|(_, _, text)| text.clone()).collect()
    };
    let values: Vec<(&str, Value)> = sections.iter().filter_map(value_of).collect();
    let passed = |file: &str, path: &str| -> Vec<String> {
        values.iter().filter(|(of, _)| *of == file).flat_map(|(_, value)| texts_at(value, path)).collect()
    };

    let mut names = Names::default();
    names.add_disc(passed("meta.json", "/volume_label"));
    // The disc's label (32), its name (2), its line in the tree of titles (30) and its comment (49).
    [32, 2, 30, 49].into_iter().for_each(|code| names.add_disc(texts("CINFO", code)));
    let nav = sections.iter().filter(|section| section.name.starts_with("nav/"));
    names.add_disc(nav.filter_map(|section| crate::disc::bdmt_name(&section.text)).collect());
    for path in ["raw", "cleaned", "tagged"] {
        names.add_disc(passed("state.json", &format!("/plan/evidence/name/{path}")));
    }
    for (file, record) in [("thediscdb-hash.json", ""), ("thediscdb-discid.json", "/*")] {
        for path in ["/media/title", "/media/full_title"] {
            names.add_disc(passed(file, &format!("{record}{path}")));
        }
        names.add_named(passed(file, &format!("{record}/disc/name")));
    }
    // The names of the titles (2) and their comments (49).
    [2, 49].into_iter().for_each(|code| names.add_named(texts("TINFO", code)));
    names.add_named(passed("state.json", "/plan/evidence/labels/*/1"));

    // From here on what MakeMKV calls a language (4), a codec (6 and 7) and a conversion (42) names nothing.
    let own = [4, 6, 7, 42].into_iter().flat_map(|code| texts("SINFO", code));
    names.own = own.flat_map(|text| words(&text)).collect();
    names.add(texts("SINFO", 2));
    for (kind, code) in [("TINFO", 27), ("TINFO", 30), ("SINFO", 30)] {
        names.add_put_together(texts(kind, code));
    }
    // Every other text that passes as a name of the disc.
    for (file, value) in &values {
        let rows = table(file).map_or(&[][..], |table| table.rows);
        for (path, _) in rows.iter().filter(|(_, pass)| *pass == Pass::Disc) {
            let found = texts_at(value, path);
            if path.ends_with("/queries/*") {
                // The disc's name as it was searched at TMDb.
                names.add_disc(found);
            } else if ALSO_NAMES.iter().any(|end| path.ends_with(end)) {
                names.add_named(found);
            } else {
                names.add(found);
            }
        }
    }
    names.list
}

/// The names of the disc on their way into `Made::disc_names`.
#[derive(Default)]
struct Names {
    /// The names so far, in their order.
    list: Vec<String>,
    /// The same names, to find one again.
    seen: BTreeSet<String>,
    /// The words of these names, in small letters.
    words: BTreeSet<String>,
    /// More words that name nothing, in small letters.
    own: BTreeSet<String>,
}

impl Names {
    /// Adds each text that names something and is not here yet: it has a word that is not a number or one of lazymkv's
    /// or MakeMKV's.
    fn add(&mut self, texts: Vec<String>) {
        for text in texts {
            if words(&text).iter().any(|word| !self.is_own(word)) {
                self.list(text);
            }
        }
    }

    /// `add` for a text that names the disc by where it stands, such as its label: any one that holds a letter or a
    /// digit. A disc can be called `1917`.
    fn add_disc(&mut self, texts: Vec<String>) {
        texts.into_iter().filter(|text| text.chars().any(char::is_alphanumeric)).for_each(|text| self.list(text));
    }

    /// `add` for a text that is a name by where it stands, such as a title's: any one that holds a letter. A disc can
    /// be called `Will and May`.
    fn add_named(&mut self, texts: Vec<String>) {
        texts.into_iter().filter(|text| text.chars().any(char::is_alphabetic)).for_each(|text| self.list(text));
    }

    /// Adds a text that is not here yet and is not the mark of a cut.
    fn list(&mut self, text: String) {
        if text != lines::CUT && self.seen.insert(text.clone()) {
            self.words.extend(words(&text));
            self.list.push(text);
        }
    }

    /// `add` for texts that MakeMKV put together from names and numbers: only one with a word that is new here.
    fn add_put_together(&mut self, texts: Vec<String>) {
        for text in texts {
            let is_known = |word: &String| self.words.contains(word) || BESIDE_NAMES.contains(&word.as_str());
            if words(&text).iter().any(|word| !is_known(word) && !self.is_own(word)) {
                self.add(vec![text]);
            }
        }
    }

    /// Whether a word names nothing: a number, also with one letter, such as MakeMKV's `A1` and `t00`, or a word of
    /// lazymkv or MakeMKV.
    fn is_own(&self, word: &str) -> bool {
        let letters = word.trim_matches(|c: char| c.is_ascii_digit());
        letters.is_empty()
            || (letters.len() == 1 && letters.len() < word.len())
            || OWN_WORDS.binary_search(&word).is_ok()
            || self.own.contains(word)
    }
}

/// The words of a text, in small letters.
fn words(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

/// The kind, the code and the text of a cleaned line of MakeMKV about the disc, a title or a stream.
fn attribute(line: &str) -> Option<(&str, u32, String)> {
    let (kind, rest) = line.split_once(':')?;
    let place = ["CINFO", "TINFO", "SINFO"].iter().position(|known| *known == kind)?;
    let mut fields = split_fields(rest);
    let text = fields.pop()?;
    Some((kind, fields.get(place)?.parse().ok()?, text))
}

/// The table's file and the value of a part that is one JSON value.
fn value_of(section: &Section) -> Option<(&'static str, Value)> {
    let Some(In(Values(file))) = ruling(&file_of_part(&section.name)?) else { return None };
    Some((file, json(section.text.as_bytes())?))
}

/// The texts that stand in a JSON value at the path of a table's row; `*` is any step.
fn texts_at(value: &Value, path: &str) -> Vec<String> {
    let Some(steps) = path.strip_prefix('/') else {
        return value.as_str().map(str::to_string).into_iter().collect();
    };
    let (step, rest) = steps.split_at(steps.find('/').unwrap_or(steps.len()));
    let below: Vec<&Value> = match value {
        Value::Array(list) if step == "*" => list.iter().collect(),
        Value::Object(fields) if step == "*" => fields.values().collect(),
        _ => value.pointer(&format!("/{step}")).into_iter().collect(),
    };
    below.into_iter().flat_map(|value| texts_at(value, rest)).collect()
}

// ---------------------------------------------------------------------- the introduction

/// The files that stay out by `RULINGS`, counted.
struct StayOut {
    /// How many files have a name that no row fits.
    unknown: usize,
    /// How many files there are of each kind, in the order of `RULINGS`.
    kinds: Vec<(&'static str, usize)>,
}

impl StayOut {
    /// Counts one file of a kind.
    fn count(&mut self, kind: &'static str) {
        match self.kinds.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => self.kinds.push((kind, 1)),
        }
    }
}

/// How far a job got, by the names of its states: 1 with a scan, 2 with a plan, 3 with a rip or a copy, 4 with a
/// decision. A state that is not here says nothing of it.
const REACHED: [(&str, u8); 13] = [
    ("Scanned", 1),
    ("Planned", 2),
    ("Ripping", 2),
    ("Copying", 2),
    ("RipVerified", 3),
    ("Ejected", 3),
    ("Extracting", 3),
    ("Inspecting", 3),
    ("NeedsReview", 3),
    ("Decided", 4),
    ("Remuxing", 4),
    ("Verified", 4),
    ("Filed", 4),
];

/// The sentences that say which parts a reader could expect and does not find.
fn missing(job: &BTreeMap<&str, Option<&[u8]>>, sections: &[Section]) -> Vec<String> {
    let state = job.get("state.json").copied().flatten().and_then(json).unwrap_or_default();
    let mut names = Vec::new();
    states(&state["state"], &mut names);
    for step in steps(job) {
        states(&step["old"], &mut names);
        states(&step["new"], &mut names);
    }
    let reached = REACHED.iter().filter(|(name, _)| names.iter().any(|known| known == name));
    let reached = reached.map(|(_, step)| *step).max().unwrap_or(0);

    let has = |name: &str| sections.iter().any(|section| section.name == name);
    let has_end = |end: &str| sections.iter().any(|section| section.name.ends_with(end));
    let has_plan = has("engine/state.json") && state["plan"].is_object();
    let has_rip = has("backup.txt") || has_end("/rip.txt") || has_end("/extract.txt");
    let parts = [
        ("scan", 1, has("scan.txt")),
        ("plan", 2, has_plan),
        ("rip", 3, has_rip),
        // Without a rip there is nothing to decide, so its lack says nothing more.
        ("decision", 4, has_end("/decide.json") || (!has_rip && reached < 4)),
    ];
    let lacks = |expected: bool, word: &str| {
        let lacks = parts.iter().filter(|(_, step, is_here)| !is_here && (*step <= reached) == expected);
        listed(&lacks.map(|(name, _, _)| format!("{word} {name}")).collect::<Vec<_>>())
    };

    let mut out = Vec::new();
    let engines = ["engine/settings.json", "engine/state.json", "engine/transitions.jsonl"];
    let engines: Vec<String> = engines.into_iter().filter(|name| !has(name)).map(str::to_string).collect();
    if !engines.is_empty() {
        out.push(format!("Every job has these parts, but they are not here: {}.", listed(&engines)));
    }
    let (expected, other) = (lacks(true, "a"), lacks(false, "no"));
    if !expected.is_empty() {
        out.push(format!("By its state the job should have {expected}, but this report does not."));
    }
    if !other.is_empty() {
        out.push(if names.is_empty() {
            format!("There is {other} here, and nothing says how far the job got.")
        } else {
            format!("There is {other}: the job did not get that far.")
        });
    }
    out
}

/// The names of the states in one state, with those that it came from or goes back to.
fn states(state: &Value, out: &mut Vec<String>) {
    let Some(fields) = state.as_object() else { return };
    out.extend(fields.get("state").and_then(Value::as_str).map(str::to_string));
    for key in ["from", "return_to"] {
        fields.get(key).into_iter().for_each(|state| states(state, out));
    }
}

/// `a`, `a and b`, or `a, b and c`.
pub(super) fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [names @ .., last] => format!("{} and {last}", names.join(", ")),
    }
}

/// A number with its word: `1 file` or `3 files`.
fn counted(number: usize, one: &str, more: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { more })
}

/// The words before the first part, for the person who reads the report before they give it to anyone (PU-11). Each of
/// them stands in `look::OWN_WORDS`: a user's name can be one of them.
fn introduction(
    version: &str,
    cuts: Cuts,
    not_utf8: &[String],
    left_out: &[String],
    stay_out: &StayOut,
    missing: &[String],
) -> String {
    let mut lines = vec![
        format!("This is a problem report of lazymkv {version}, in the full form: one job's files, cleaned, as text."),
        "lazymkv sent it to nobody. Read it before you give it to anyone: an issue on GitHub is public.".to_string(),
        "It shows which disc it is about: the names on the disc and its numbers stay in. The small form has neither."
            .to_string(),
        String::new(),
        "What cleaning did:".to_string(),
        format!(
            "- It took out {}, {} and {}.",
            counted(cuts.paths as usize, "path or address", "paths and addresses"),
            counted(cuts.names as usize, "name of this PC or title from TMDb", "names of this PC and titles from TMDb"),
            counted(cuts.unknown as usize, "value that lazymkv does not know", "values that lazymkv does not know"),
        ),
        "- [cut] stands where something was taken out of a text.".to_string(),
        "- A time is the number of seconds since the job began. No date and no time of day of the job is left. A name \
         on the disc can hold a date."
            .to_string(),
        "- The folders of the settings are called /report/staging, /report/movies, /report/shows and /report/tuning."
            .to_string(),
        "- A name that you typed for a cut is called Typed name 1 and so on, and another disc is called disc-1."
            .to_string(),
    ];
    let replaced = |part: &String| format!("- {part} was not UTF-8 text: some of its letters were replaced.");
    lines.extend(not_utf8.iter().map(replaced));
    if !missing.is_empty() {
        lines.extend([String::new(), "What is missing:".to_string()]);
        lines.extend(missing.iter().map(|line| format!("- {line}")));
    }
    if !left_out.is_empty() {
        lines.extend([String::new(), "Left out because something was wrong:".to_string()]);
        lines.extend(left_out.iter().map(|line| format!("- {line}")));
    }
    if !stay_out.kinds.is_empty() || stay_out.unknown > 0 {
        lines.extend([String::new(), "These files of the job stay out:".to_string()]);
        for (kind, count) in &stay_out.kinds {
            lines.push(format!("- {}: {kind}", counted(*count, "file", "files")));
        }
        if stay_out.unknown > 0 {
            let files = counted(stay_out.unknown, "file", "files");
            lines.push(format!("- {files} with a name that lazymkv does not know"));
        }
    }
    lines.extend([
        String::new(),
        "To take out more, delete a whole part: its line with ===== and all lines down to the next line with =====."
            .to_string(),
        "Keep the first line and the last line of the file, or lazymkv cannot read it.".to_string(),
        String::new(),
    ]);
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::disc::disc;
    use crate::report::look::{Found, OWN_WORDS};
    use crate::report::{read, values};
    use crate::robot::parse;

    fn file(name: &str, text: &str) -> (String, Vec<u8>) {
        (name.to_string(), text.as_bytes().to_vec())
    }

    fn job(files: &[(&str, &str)]) -> JobFiles {
        JobFiles { files: files.iter().map(|(name, text)| file(name, text)).collect(), unreadable: Vec::new() }
    }

    fn pc(user: &str) -> ThisPc {
        ThisPc { user_names: vec![user.to_string()], ..ThisPc::default() }
    }

    fn made(files: &JobFiles, pc: &ThisPc) -> Made {
        full_report(files, pc, "0.1.0").unwrap()
    }

    fn names(made: &Made) -> Vec<&str> {
        made.report.sections.iter().map(|section| section.name.as_str()).collect()
    }

    fn section<'a>(made: &'a Made, name: &str) -> &'a str {
        let found = made.report.sections.iter().find(|section| section.name == name);
        &found.unwrap_or_else(|| panic!("no section {name} in {:?}, {:?}", names(made), made.left_out)).text
    }

    fn corpus() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
    }

    fn scenario(file: &str) -> String {
        std::fs::read_to_string(corpus().join("scenarios/movie-direct").join(file)).unwrap()
    }

    /// Every file called `discNN.txt` under `dir`: MakeMKV's scans of TheDiscDB.
    fn scans(dir: &Path) -> Vec<(PathBuf, String)> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                found.extend(scans(&path));
            } else if name.starts_with("disc") && name.ends_with(".txt") {
                found.push((path.clone(), String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()));
            }
        }
        found
    }

    const STATE: &str = r#"{ "format": "lazymkv job v1", "id": "01234567-1", "fingerprint": "0123456789abcdef",
        "created_unix": 1800000000, "updated_unix": 1800000060,
        "state": { "state": "Failed", "class": "Unknown", "from": { "state": "Fingerprinted" } },
        "message": "the drive stopped", "titles": [] }"#;

    const TRANSITIONS: &str = concat!(
        r#"{"time_unix":1800000001,"event":null,"old":{"state":"Detected"},"new":{"state":"Fingerprinted"},"#,
        r#""actions":[]}"#,
        "\n",
        r#"{"time_unix":1800000060,"event":null,"old":{"state":"Fingerprinted"},"new":{"state":"Failed","#,
        r#""class":"Unknown","from":{"state":"Fingerprinted"}},"actions":[]}"#,
        "\n"
    );

    const SETTINGS: &str = r#"{ "staging_root": "D:\\Zqstage", "movies_root": "\\\\zqnas\\video\\films" }"#;

    /// A job that got as far as its rip, with these files besides.
    fn ripped(more: &[(&str, &str)]) -> JobFiles {
        let state = STATE.replace(
            r#""state": { "state": "Failed", "class": "Unknown", "from": { "state": "Fingerprinted" } }"#,
            r#""state": { "state": "Inspecting" }"#,
        );
        let (scan, rip) = (scenario("scan.txt"), scenario("rip.txt"));
        let mut files = job(&[
            ("state.json", &state),
            ("settings.json", SETTINGS),
            ("transitions.jsonl", TRANSITIONS),
            ("scan.txt", &scan),
            ("t00-00800/rip.txt", &rip),
        ]);
        files.files.extend(job(more).files);
        files
    }

    // ------------------------------------------------------------------ the table

    #[test]
    fn every_name_of_the_plans_table_has_its_ruling() {
        let values = |file: &'static str| Cleaner::Values(file);
        for (name, cleaner) in [
            ("settings.json", values("settings.json")),
            ("state.json", values("state.json")),
            ("transitions.jsonl", Cleaner::ValueLines("transitions.jsonl")),
            ("meta.json", values("meta.json")),
            ("nav/BDMV/META/DL/bdmt_eng.xml", Cleaner::Bdmt),
            ("scan.txt", Cleaner::MakeMkv),
            ("rescan-2.txt", Cleaner::MakeMkv),
            ("copy-scan.txt", Cleaner::MakeMkv),
            ("copy-rescan-12.txt", Cleaner::MakeMkv),
            ("t00-00800/rip.txt", Cleaner::MakeMkv),
            ("t112-title01/extract.txt", Cleaner::MakeMkv),
            ("t00-00800/rip-stopped-1.txt", Cleaner::MakeMkv),
            ("t00-00800/extract-stopped-12.txt", Cleaner::MakeMkv),
            ("backup.txt", Cleaner::MakeMkv),
            ("mkvmerge-version.txt", Cleaner::Version),
            ("ffprobe-version.txt", Cleaner::Version),
            ("ffmpeg-version.txt", Cleaner::Version),
            ("scan.txt.exit.json", values("*.exit.json")),
            ("rescan-2.txt.exit.json", values("*.exit.json")),
            ("t00-00800/rip.txt.exit.json", values("*.exit.json")),
            ("t00-00800/rip-stopped-1.txt.exit.json", values("*.exit.json")),
            ("t00-00800/evidence-ffmpeg.txt.exit.json", values("*.exit.json")),
            ("t00-00800/evidence-mkvmerge.txt.exit.json", values("*.exit.json")),
            ("t00-00800/remux-ffmpeg.txt.exit.json", values("*.exit.json")),
            ("t01-00901/found-header.json.exit.json", values("*.exit.json")),
            ("t01-00901/found-mkvmerge.json.exit.json", values("*.exit.json")),
            ("t00-00800/subs/sub-3.packets.json.exit.json", values("*.exit.json")),
            ("thediscdb-hash.json", values("thediscdb-hash.json")),
            ("thediscdb-discid.json", values("thediscdb-discid.json")),
            ("lookup-status.txt", Cleaner::LookupStatus),
            ("tmdb-search.json", values("tmdb-search.json")),
            ("remembered.json", values("remembered.json")),
            ("sessions.json", values("sessions.json")),
            ("review.json", values("review.json")),
            ("t00-00800/rip-summary.json", values("rip-summary.json")),
            ("t00-00800/header.json", values("header.json")),
            ("t00-00800/header.json.exit.json", values("*.exit.json")),
            ("t00-00800/mkvmerge.json", values("mkvmerge.json")),
            ("t00-00800/partial-header.json", values("header.json")),
            ("t00-00800/partial-header.json.exit.json", values("*.exit.json")),
            ("t00-00800/copy-check.json", values("copy-check.json")),
            ("t00-00800/piece-1-rip.exit.json", values("*.exit.json")),
            ("t00-00800/piece-3-file.exit.json", values("*.exit.json")),
            ("t00-00800/partial-mkvmerge.json", values("mkvmerge.json")),
            ("t00-00800/ffprobe-streams.json", values("ffprobe-streams.json")),
            ("t00-00800/passes.json", values("passes.json")),
            ("t00-00800/decide.json", values("decide.json")),
            ("t00-00800/subs/index.json", values("subs/index.json")),
            ("t00-00800/subs/sub-3.packets.json", Cleaner::Packets),
            ("t00-00800/subs-ocr/summary.json", values("subs-ocr/summary.json")),
            ("t00-00800/streamhash.txt", Cleaner::StreamHash),
            ("t00-00800/audio-levels-20ms-1-2/streamhash.txt", Cleaner::LevelStreamHash),
            ("t00-00800/remux-mkvmerge.txt", Cleaner::FailedRemux),
            ("t00-00800/remux-ffmpeg.txt.stderr", Cleaner::FailedCopy),
        ] {
            assert_eq!(ruling(name), Some(&Ruling::In(cleaner)), "{name}");
        }
        for name in [
            "tmdb.json",
            "tmdb-record.json",
            "files.json",
            "fingerprint.lazymkv-new/BDMV/index.bdmv",
            "fingerprint.lazymkv-old/VIDEO_TS/VIDEO_TS.IFO",
            "nav/BDMV/index.bdmv",
            "nav/BDMV/META/DL/bdmt_Zqname.xml",
            "nav/BDMV/META/DL/zq.xml",
            "menu-files/BDMV/JAR/00000.jar",
            "menu-files.lazymkv-new/x",
            "job.log",
            "drive-list.txt",
            "drive-list-3.txt",
            "job.mmcp.xml",
            "fallback.mmcp.xml",
            "scan.txt.stderr",
            "scan.txt.timing.jsonl",
            "scan.txt.makemkv-debug.txt",
            "t00-00800/rip.txt.stderr",
            "t00-00800/rip-stopped-1.txt.stderr",
            "t00-00800/extract-stopped-1.txt.timing.jsonl",
            "t00-00800/evidence-ffmpeg.txt",
            "t00-00800/evidence-ffmpeg.txt.stderr",
            "t00-00800/evidence-mkvmerge.txt",
            "t00-00800/remux-ffmpeg.txt",
            "t00-00800/piece-1-rip",
            "t00-00800/piece-1-file.stderr",
            "t00-00800/subs/sub-3.sup",
            "t00-00800/subs/sub-3.packets.json.stderr",
            "t00-00800/subs-ocr/sub-3.ocr.jsonl",
            "t00-00800/subs-ocr/sub-3.run.json",
            "t00-00800/audio-levels-20ms-1-2/manifest.txt",
            "t00-00800/audio-levels-20ms-1-2/ffmpeg.txt.exit.json",
            "t00-00800/streamhash-ffmpeg.txt",
            "t01-00901/extra-streamhash.txt",
            "t00-00800/probe-summary.json",
            "t00-00800/attempt-1/rip.txt",
            "t00-00800/attempt-1/rip.txt.exit.json",
            "review-labels.json",
            "menu-agent.json",
            "menu-agent-plan.json",
            "menu-agent.stop",
            "menu-map.json",
            "menu-off.tsv",
            "folder.json",
            "filing.json",
            "t01-00901/found-header.json",
            "t01-00901/found-mkvmerge.json",
            "state.json.lazymkv-tmp",
            "t00-00800/title.mkv.partial",
            "copy-scan.txt.new",
        ] {
            assert!(matches!(ruling(name), Some(Ruling::Out(_))), "{name}: {:?}", ruling(name));
        }
    }

    #[test]
    fn a_name_that_is_only_like_one_of_the_table_has_no_ruling() {
        for name in [
            "",
            "Zqnotes.txt",
            "extract-summary.json",
            "audio-labels.json",
            "subtitle-labels.json",
            "notes.md",
            "Zqperson.exit.json",
            "zq/scan.txt.exit.json",
            "rescan-Zq.txt",
            "rescan-.txt",
            "scan.txt/x",
            "engine/state.json",
            "zq/state.json",
            "rip.txt",
            "t0-00800/rip.txt",
            "t00-/rip.txt",
            "t00-Zq name/rip.txt",
            "t00-00800/zq/rip.txt",
            "t00-00800/Zq.json",
            "nav",
        ] {
            assert_eq!(ruling(name), None, "{name}");
        }
    }

    #[test]
    fn every_ruling_leads_to_a_table_and_every_table_has_one() {
        let mut led: Vec<&str> = Vec::new();
        for (name, ruling) in RULINGS {
            match ruling {
                Ruling::In(Cleaner::Values(file) | Cleaner::ValueLines(file)) => {
                    assert!(values::table(file).is_some(), "{name}");
                    led.push(file);
                }
                Ruling::In(_) => {}
                Ruling::Out(reason) => assert!(!reason.is_empty() && !reason.ends_with('.'), "{name}"),
            }
            assert_eq!(RULINGS.iter().filter(|(other, _)| other == name).count(), 1, "{name} stands twice");
        }
        for table in values::TABLES {
            assert!(led.contains(&table.file), "{}", table.file);
        }
    }

    // ------------------------------------------------------------------ which files

    #[test]
    fn an_unknown_name_stays_out_and_is_not_printed() {
        let mut files = ripped(&[("Zqnotes of Zqperson.txt", "Zqtext"), ("t00-00800/Zqother", "Zqtext")]);
        files.unreadable.push("Zqthird".to_string());
        let made = made(&files, &pc("Zqperson"));
        let text = write(&made.report);
        assert!(!text.contains("Zq"), "{text}");
        assert!(made.report.intro.contains("2 files with a name that lazymkv does not know"), "{}", made.report.intro);
        // The one that could not be read is told apart, since what was in it is missing.
        assert_eq!(made.left_out, ["1 file or folder with a name that lazymkv does not know could not be read."]);
    }

    #[test]
    fn a_job_that_failed_at_the_first_step_gives_a_report() {
        let files = job(&[("state.json", STATE), ("settings.json", SETTINGS), ("transitions.jsonl", TRANSITIONS)]);
        let made = made(&files, &pc("Zqperson"));
        assert_eq!(names(&made), ["engine/settings.json", "engine/state.json", "engine/transitions.jsonl"]);
        assert_eq!(made.left_out, Vec::<String>::new());
        assert_eq!(made.disc_names, Vec::<String>::new());
        assert!(made.report.intro.contains("no scan, no plan and no rip"), "{}", made.report.intro);
        assert!(section(&made, "engine/state.json").contains("\"updated_unix\": 60"));
        assert!(section(&made, "engine/transitions.jsonl").starts_with(r#"{"time_unix":1,"#));
        assert_eq!(read(&write(&made.report)), Ok(made.report.clone()));
        assert_eq!(made.report.form, Form::Full);
    }

    #[test]
    fn no_file_at_all_gives_a_report_that_says_so() {
        let made = made(&JobFiles::default(), &ThisPc::default());
        assert!(made.report.sections.is_empty());
        assert!(made.report.intro.contains("no scan, no plan and no rip"), "{}", made.report.intro);
        assert!(made.report.intro.contains("engine/state.json"), "{}", made.report.intro);
    }

    #[test]
    fn a_part_that_the_job_should_have_is_named_as_missing() {
        let mut files = ripped(&[]);
        files.files.retain(|(name, _)| name != "scan.txt");
        let intro = made(&files, &pc("Zqperson")).report.intro;
        assert!(intro.contains("should have a scan"), "{intro}");
        assert!(!intro.contains("no rip"), "{intro}");
        let whole = made(&ripped(&[]), &pc("Zqperson")).report.intro;
        assert!(!whole.contains("should have a scan"), "{whole}");
        assert!(whole.contains("should have a plan"), "{whole}");
    }

    #[test]
    fn a_file_that_is_not_utf8_or_not_json_is_left_out_and_named() {
        let mut files = ripped(&[
            ("meta.json", "{ \"volume_label\": \"Zq"),
            ("t00-00800/mkvmerge.json", ""),
            ("sessions.json", "\"Zqtext\""),
            ("ffmpeg-version.txt", "ffmpeg version N-12345-gZq"),
            ("nav/BDMV/META/DL/bdmt_eng.xml", "<zq/>"),
            ("t00-00800/subs/sub-1.packets.json", "Zq"),
        ]);
        files.files.push(("lookup-status.txt".to_string(), b"search 200\nZq\xe9\n".to_vec()));
        files.unreadable.extend(["backup.txt".to_string(), "job.log".to_string()]);
        let made = made(&files, &pc("Zqperson"));
        assert_eq!(
            made.left_out,
            [
                "meta.json was left out: it is not whole JSON.",
                "nav/BDMV/META/DL/bdmt_eng.xml was left out: it gives no name of the disc that may go in.",
                "backup.txt was left out: it could not be read.",
                "ffmpeg-version.txt was left out: it gives no version that lazymkv can read.",
                "lookup-status.txt was left out: it is not UTF-8 text.",
                "engine/sessions.json was left out: it does not hold what lazymkv writes there.",
                "t00-00800/mkvmerge.json was left out: it is not whole JSON.",
                "t00-00800/subs/sub-1.packets.txt was left out: it does not hold what lazymkv writes there.",
            ]
        );
        for line in &made.left_out {
            assert!(made.report.intro.contains(line), "{line}");
        }
        assert!(section(&made, "scan.txt").contains("CINFO:"));
        assert!(!write(&made.report).contains("Zq"));
    }

    #[test]
    fn makemkvs_output_that_is_not_utf8_goes_in_as_the_engine_reads_it() {
        let bytes = std::fs::read(corpus().join("scenarios/movie-direct-cp1252/scan.txt")).unwrap();
        assert!(std::str::from_utf8(&bytes).is_err());
        let mut files = ripped(&[]);
        let outputs = [
            "scan.txt", "rescan-2.txt", "copy-scan.txt", "copy-rescan-3.txt", "t00-00800/rip.txt",
            "t01-00801/extract.txt", "backup.txt",
        ];
        files.files.retain(|(name, _)| !outputs.contains(&name.as_str()));
        files.files.extend(outputs.map(|name| (name.to_string(), bytes.clone())));
        let made = made(&files, &pc("Zqjosé"));
        assert_eq!(made.left_out, Vec::<String>::new());
        let read = disc(&parse(&String::from_utf8_lossy(&bytes)));
        assert_eq!(read.as_ref().unwrap().name.as_deref(), Some("Synthetic Movie Caf\u{fffd}"));
        assert_eq!(made.disc_names, ["SYNTHETIC_MOVIE", "Synthetic Movie Caf\u{fffd}", "Synthetic Movie"]);
        for name in outputs {
            assert_eq!(disc(&parse(section(&made, name))), read, "{name}");
            let line = format!("- {name} was not UTF-8 text: some of its letters were replaced.\n");
            assert_eq!(made.report.intro.matches(&line).count(), 1, "{}", made.report.intro);
        }
        assert!(!made.report.intro.contains("left out"), "{}", made.report.intro);
        assert_eq!(read_back(&made), made.report);
    }

    fn read_back(made: &Made) -> Report {
        read(&write(&made.report)).unwrap()
    }

    #[test]
    fn a_state_that_is_not_utf8_is_still_left_out() {
        let mut files = ripped(&[]);
        let state = files.files.iter_mut().find(|(name, _)| name == "state.json").unwrap();
        state.1 = STATE.as_bytes().iter().map(|&c| if c == b'v' { 0xe9 } else { c }).collect();
        let made = made(&files, &ThisPc::default());
        assert_eq!(made.left_out, ["engine/state.json was left out: it is not UTF-8 text."]);
        assert!(!made.report.intro.contains("replaced"), "{}", made.report.intro);
    }

    /// The name stands in the fixed text of a message, which the cleaner takes over, and in a sentence that the engine
    /// made of such an output.
    #[test]
    fn a_private_name_with_a_replaced_letter_does_not_come_through() {
        let mut files = ripped(&[("meta.json", r#"{ "volume_label": "ZQ_FILM" }"#)]);
        let message = b"MSG:1,0,0,\"by Zqjos\xe9 now\",\"by Zqjos\xe9 now\"\n".to_vec();
        files.files.push(("rescan-2.txt".to_string(), message));
        let state = files.files.iter_mut().find(|(name, _)| name == "state.json").unwrap();
        state.1 = String::from_utf8(state.1.clone()).unwrap().replace("the drive", "Zqjos\u{fffd}").into_bytes();
        let made = made(&files, &pc("Zqjosé"));
        let fault = "rescan-2.txt was left out: after cleaning it still held the name of a Windows user.";
        assert_eq!(made.left_out, [fault]);
        assert!(section(&made, "engine/state.json").contains("\"[cut] stopped\""), "{}", write(&made.report));
        assert!(!write(&made.report).contains("Zqjos"));
        assert!(!made.report.intro.contains("replaced"), "{}", made.report.intro);
    }

    #[test]
    fn an_empty_answer_of_thediscdb_is_no_fault() {
        let files = [("thediscdb-hash.json", ""), ("thediscdb-discid.json", "[]")];
        let made = made(&ripped(&files), &ThisPc::default());
        assert_eq!(made.left_out, Vec::<String>::new());
        assert_eq!(section(&made, "thediscdb-hash.json"), "");
        assert_eq!(section(&made, "thediscdb-discid.json"), "[]\n");
    }

    #[test]
    fn a_broken_state_leaves_no_date_in_the_other_parts() {
        let files = [
            ("state.json", "{ \"created_unix\": 1800"),
            ("transitions.jsonl", TRANSITIONS),
            ("meta.json", r#"{ "captured_unix": 1800000005 }"#),
        ];
        let first = made(&job(&files), &ThisPc::default());
        assert!(section(&first, "meta.json").contains("\"captured_unix\": 4"), "{}", section(&first, "meta.json"));
        assert!(first.report.intro.contains("engine/state.json"), "{}", first.report.intro);
        let second = made(&job(&files[2..]), &ThisPc::default());
        assert!(section(&second, "meta.json").contains("\"captured_unix\": 0"), "{}", section(&second, "meta.json"));
    }

    #[test]
    fn the_output_of_a_remux_goes_in_only_when_it_failed() {
        let remux = ("t00-00800/remux-mkvmerge.txt", "Error: the file 'Zq.mkv' could not be opened\n");
        let exit = |code: i32| format!(r#"{{ "exit_code": {code}, "elapsed_ms": 5, "lines": 1 }}"#);
        let name = "t00-00800/remux-mkvmerge.txt.exit.json";
        for code in [0, 1] {
            let made = made(&ripped(&[remux, (name, &exit(code))]), &ThisPc::default());
            assert!(!names(&made).contains(&remux.0), "{code}");
            assert_eq!(made.left_out, Vec::<String>::new());
        }
        assert!(!names(&made(&ripped(&[remux]), &ThisPc::default())).contains(&remux.0));
        for code in [2, -1] {
            let made = made(&ripped(&[remux, (name, &exit(code))]), &ThisPc::default());
            assert_eq!(section(&made, remux.0), "Error: the file [cut] could not be opened\n", "{code}");
        }
    }

    /// FM-15: FFmpeg's lines of a copy are a part when the copy ended with another code than 0. mkvmerge's 1 was a
    /// warning; FFmpeg has no such code.
    #[test]
    fn ffmpegs_lines_go_in_only_when_its_copy_failed() {
        let said = ("t00-00800/remux-ffmpeg.txt.stderr", "[error] Error opening output 'Zq.mkv'\n");
        let exit = |text: &str| format!(r#"{{ "exit_code": {text}, "elapsed_ms": 5, "lines": 1 }}"#);
        let name = "t00-00800/remux-ffmpeg.txt.exit.json";
        let good = made(&ripped(&[said, (name, &exit("0"))]), &ThisPc::default());
        assert!(!names(&good).contains(&said.0), "{:?}", names(&good));
        assert_eq!(good.left_out, Vec::<String>::new());
        // lazymkv may have refused what the copy made, so the report says how FFmpeg ended, and not that all went well.
        let intro = |made: &Made| made.report.intro.clone();
        assert!(intro(&good).contains("- 1 file: the output of a copy that ended with code 0\n"), "{}", intro(&good));
        assert!(!intro(&good).contains("did not fail"), "{}", intro(&good));
        // Without its exit file the copy may still run, and nothing says that it failed.
        let running = made(&ripped(&[said]), &ThisPc::default());
        assert!(!names(&running).contains(&said.0));
        assert!(intro(&running).contains("- 1 file: the output of a remux that did not fail\n"), "{}", intro(&running));
        assert!(!names(&made(&ripped(&[said, (name, "{")]), &ThisPc::default())).contains(&said.0));
        for code in ["1", "2", "-1", "-22", "null"] {
            let made = made(&ripped(&[said, (name, &exit(code))]), &ThisPc::default());
            assert_eq!(section(&made, said.0), "[error] Error opening output [cut]\n", "{code}");
        }
    }

    /// One byte that is no letter, in a line that would not go in, does not take the errors with it.
    #[test]
    fn ffmpegs_lines_go_in_without_the_one_that_is_not_utf8() {
        let name = "t00-00800/remux-ffmpeg.txt.stderr";
        let mut files = ripped(&[("t00-00800/remux-ffmpeg.txt.exit.json", r#"{ "exit_code": 1 }"#)]);
        let said = b"[info]       title           : Zq\xe9\n[error] Error muxing a packet\n";
        files.files.push((name.to_string(), said.to_vec()));
        let made = made(&files, &ThisPc::default());
        assert_eq!(made.left_out, Vec::<String>::new());
        assert_eq!(section(&made, name), "[error] Error muxing a packet\n");
        // The rest of the job has the other one.
        assert!(made.report.intro.contains("and 2 values that lazymkv does not know."), "{}", made.report.intro);
        assert!(!made.report.intro.contains("were replaced"), "{}", made.report.intro);
    }

    #[test]
    fn a_level_folders_hashes_stand_in_for_missing_ones() {
        let hash = |digit: &str| format!("1,a,MD5={}\n", digit.repeat(32));
        let (bare, level, other) = (hash("a"), hash("b"), hash("c"));
        let levels = [
            ("t00-00800/audio-levels-20ms-1-2/streamhash.txt", level.as_str()),
            ("t00-00800/audio-levels-20ms-1-3/streamhash.txt", other.as_str()),
        ];
        let first = made(&ripped(&levels), &ThisPc::default());
        assert_eq!(section(&first, "t00-00800/streamhash.txt"), level);
        let second = made(&ripped(&[levels[0], ("t00-00800/streamhash.txt", &bare)]), &ThisPc::default());
        assert_eq!(section(&second, "t00-00800/streamhash.txt"), bare);
        for made in [first, second] {
            assert_eq!(names(&made).iter().filter(|name| name.contains("streamhash")).count(), 1);
        }
    }

    #[test]
    fn a_level_folders_hashes_stand_in_for_a_file_that_cannot_be_read() {
        let level = format!("1,a,MD5={}\n", "b".repeat(32));
        let own = "t00-00800/streamhash.txt";
        let mut unreadable = ripped(&[("t00-00800/audio-levels-20ms-1-2/streamhash.txt", &level)]);
        let mut not_utf8 = unreadable.clone();
        unreadable.unreadable.push(own.to_string());
        not_utf8.files.push((own.to_string(), vec![0xff]));
        for (files, fault) in [(unreadable, "it could not be read"), (not_utf8, "it is not UTF-8 text")] {
            let made = made(&files, &ThisPc::default());
            assert_eq!(section(&made, own), level);
            let line = format!("{own} was left out: {fault}. A copy of what it held is in its place.");
            assert_eq!(made.left_out, [line]);
        }
    }

    #[test]
    fn packets_are_a_text_of_numbers() {
        let json = r#"{ "packets": [{ "pts_time": "1.5", "duration_time": "2.0", "size": "300", "zq": "Zq" }] }"#;
        let made = made(&ripped(&[("t00-00800/subs/sub-1.packets.json", json)]), &ThisPc::default());
        assert_eq!(section(&made, "t00-00800/subs/sub-1.packets.txt"), "1.5 2.0 300\n");
    }

    #[test]
    fn a_name_given_twice_has_one_section() {
        let made = made(&ripped(&[("scan.txt", "CINFO:2,0,\"Zqsecond\"\n")]), &ThisPc::default());
        assert_eq!(names(&made).iter().filter(|name| **name == "scan.txt").count(), 1);
        assert_eq!(read(&write(&made.report)), Ok(made.report));
    }

    // ------------------------------------------------------------------ the last look

    #[test]
    fn a_section_with_a_hit_is_left_out_and_named() {
        let meta = r#"{ "volume_label": "ZQ_FILM", "format": "Zqperson" }"#;
        let made = made(&ripped(&[("meta.json", meta)]), &pc("Zqperson"));
        let line = "meta.json was left out: after cleaning it still held the name of a Windows user.";
        assert_eq!(made.left_out, [line]);
        assert!(made.report.intro.contains(line), "{}", made.report.intro);
        assert!(!names(&made).contains(&"meta.json"));
        let text = write(&made.report);
        assert!(!text.contains("Zqperson") && !text.contains("ZQ_FILM"), "{text}");
        assert_eq!(names(&made), names(&full_report(&ripped(&[]), &pc("Zqperson"), "0.1.0").unwrap()));
    }

    #[test]
    fn a_section_whose_name_has_the_hit_is_not_named() {
        let rip = scenario("rip.txt");
        let made = made(&ripped(&[("t01-Zqperson/rip.txt", &rip)]), &pc("Zqperson"));
        assert_eq!(made.left_out, ["A part was left out: its name held the name of a Windows user."]);
        assert!(!write(&made.report).contains("Zqperson"));
    }

    #[test]
    fn a_hit_in_the_introduction_is_an_error() {
        for version in ["0.1.0 of Zqperson", "C:\\Zqfolder\\x", "0.1.0 Zqshare\\films"] {
            let error = full_report(&ripped(&[]), &pc("Zqperson"), version).unwrap_err();
            assert!(!error.contains("Zq"), "{error}");
            assert!(error.contains("the name of a Windows user") || error.contains("a path"), "{error}");
        }
    }

    #[test]
    fn a_user_called_john_keeps_the_scan_of_john_wick() {
        let disc = "thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc01.txt";
        let scan = std::fs::read_to_string(corpus().join(disc)).unwrap();
        let mut files = ripped(&[("meta.json", r#"{ "volume_label": "JOHN_WICK_UHD" }"#)]);
        files.files.iter_mut().find(|(name, _)| name == "scan.txt").unwrap().1 = scan.into_bytes();
        files.files.push(file("job.log", "C:\\Users\\John\\x"));
        let made = made(&files, &pc("John"));
        assert_eq!(made.left_out, Vec::<String>::new());
        assert!(section(&made, "scan.txt").contains("JOHN_WICK_UHD"));
        assert_eq!(made.disc_names[0], "JOHN_WICK_UHD");
    }

    /// Every kind of file, with a disc, a track and a title of TMDb that hold the name of the user.
    #[test]
    fn a_user_called_john_loses_no_part_of_a_whole_job() {
        let mut files = planted();
        for (_, bytes) in &mut files.files {
            if let Ok(text) = std::str::from_utf8(bytes) {
                let text = text.replace("ZQ_FILM", "JOHN_WICK").replace("ZQ FILM", "JOHN WICK");
                let text = text.replace("Zq Film", "John Wick").replace("Zqtmdb Title", "John Wick");
                *bytes = text.replace("Zq's Surround", "John's Surround").into_bytes();
            }
        }
        let dir = corpus().join("thediscdb-api");
        let paths = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path());
        let answers = paths.map(|path| std::fs::read_to_string(path).unwrap());
        let of_john: Vec<String> = answers.filter(|text| text.contains("John Wick")).collect();
        assert!(of_john.len() > 1);
        for answer in of_john {
            let is_list = answer.trim_start().starts_with('[');
            let name = if is_list { "thediscdb-discid.json" } else { "thediscdb-hash.json" };
            files.files.retain(|(file, _)| file != name);
            files.files.push(file(name, &answer));
        }
        let queries = r#"{ "queries": ["JOHN WICK", "John Wick", "john wick 4k"], "results": [] }"#;
        files.files.retain(|(file, _)| file != "tmdb-search.json");
        files.files.push(file("tmdb-search.json", queries));
        let mut pc = planted_pc();
        pc.user_names.push("John".to_string());
        let made = made(&files, &pc);
        assert_eq!(made.left_out, Vec::<String>::new());
        let text = write(&made.report);
        for name in ["\"JOHN WICK\"", "\"John Wick\"", "\"john wick 4k\"", "John's Surround", "<di:name>John Wick</"] {
            assert!(text.contains(name), "{name}");
        }
    }

    #[test]
    fn a_disc_called_hack_sign_keeps_its_parts() {
        let state = r#"{ "created_unix": 1800000000, "plan": { "evidence": { "name": { "raw": ".hack//SIGN" } } } }"#;
        let files = [
            ("scan.txt", "CINFO:2,0,\".hack//SIGN\"\n"),
            ("nav/BDMV/META/DL/bdmt_eng.xml", "<di:name>.hack//SIGN</di:name>"),
            ("state.json", state),
        ];
        let made = made(&job(&files), &pc("Zqperson"));
        assert_eq!(made.left_out, Vec::<String>::new());
        for name in ["scan.txt", "nav/BDMV/META/DL/bdmt_eng.xml", "engine/state.json"] {
            assert!(section(&made, name).contains(".hack//SIGN"), "{name}");
        }
        assert_eq!(made.disc_names, [".hack//SIGN"]);
    }

    #[test]
    fn an_episode_of_ordinary_words_costs_nothing() {
        let plain = made(&planted(), &planted_pc());
        let episodes = ["The Number", "The File", "The Reference", "Time of Day", "What Is Missing"];
        let episodes = [&episodes[..], &["Zqtitle of the File"]].concat();
        let episodes: Vec<Value> = episodes.iter().map(|name| serde_json::json!({ "name": name })).collect();
        let record = serde_json::json!({ "seasons": [{ "episodes": episodes }] }).to_string();
        let mut files = planted();
        files.files.push(file("tmdb-record.json", &record));
        let private = private_values(&files, &planted_pc());
        let made = made(&files, &planted_pc());
        assert_eq!(made.left_out, Vec::<String>::new());
        assert_eq!(names(&made), names(&plain));
        assert_eq!(section(&made, "t00-00800/decide.json"), section(&plain, "t00-00800/decide.json"));
        assert_eq!(look("in Zqtitle of the File", &private), Some(Found::TmdbText));
    }

    #[test]
    fn a_user_called_owner_and_a_share_called_video_cost_no_section() {
        let plain = names(&made(&ripped(&[]), &pc("Zqperson"))).len();
        for name in ["Owner", "Video", "English", "Movies", "Report", "lazymkv"] {
            let files = ripped(&[("job.log", &format!("C:\\Users\\{name}\\x"))]);
            let made = made(&files, &ThisPc { computer_names: vec![name.to_string()], ..pc(name) });
            assert_eq!(made.left_out, Vec::<String>::new(), "{name}");
            assert_eq!(names(&made).len(), plain, "{name}");
        }
    }

    // ------------------------------------------------------------------ what the report says

    #[test]
    fn the_names_of_the_disc_are_all_that_the_report_shows() {
        let names = |files: &[(&str, &str)]| made(&job(files), &pc("Zqperson")).disc_names;
        let bdmt = |name: &str| format!("<di:name>{name}</di:name>");
        let (label, public) = (r#"{ "volume_label": "LOGICAL_VOLUME_ID" }"#, bdmt("Zq's Wedding"));
        let two = [("meta.json", label), ("nav/BDMV/META/DL/bdmt_eng.xml", public.as_str())];
        assert_eq!(names(&two), ["LOGICAL_VOLUME_ID", "Zq's Wedding"]);

        let (scan, copy) = ("CINFO:2,0,\"Zq \\\"Film\\\"\"\nCINFO:32,0,\"ZQ_FILM\"\n", "CINFO:2,0,\"Zq on 2\"\n");
        let state = r#"{ "plan": { "evidence": { "name": { "raw": "ZQ_FILM", "cleaned": "ZQ FILM" } } } }"#;
        let record = r#"{ "media": { "title": "Zq Film", "full_title": "Zq One" }, "disc": { "name": "Zq 4K" } }"#;
        let (german, list) = (bdmt("Zq &amp; Film"), format!("[{record}]"));
        let all = [
            ("meta.json", r#"{ "volume_label": "ZQ_FILM" }"#),
            ("nav/BDMV/META/DL/bdmt_deu.xml", german.as_str()),
            ("scan.txt", scan),
            ("t00-00800/rip.txt", copy),
            ("state.json", state),
            ("thediscdb-hash.json", record),
            ("thediscdb-discid.json", list.as_str()),
        ];
        let rest = ["Zq \"Film\"", "Zq on 2", "Zq & Film", "ZQ FILM", "Zq Film", "Zq One", "Zq 4K"];
        assert_eq!(names(&all), [&["ZQ_FILM"], &rest[..]].concat());
        // Without the label's own file, MakeMKV's line for it comes first.
        assert_eq!(names(&[("scan.txt", scan)]), ["ZQ_FILM", "Zq \"Film\""]);

        // What is cut, empty, or in a part that is left out is not in the report.
        assert_eq!(names(&[("scan.txt", "CINFO:2,0,\"C:\\\\Zq\"\nCINFO:32,0,\"\"\n")]), Vec::<String>::new());
        let hit = r#"{ "volume_label": "ZQ_FILM", "format": "Zqperson" }"#;
        assert_eq!(names(&[("meta.json", hit)]), Vec::<String>::new());
    }

    /// A person chooses the form of the report by these names (PR-R3), so none may be missing that the report shows.
    #[test]
    fn every_name_that_passes_is_among_the_names_of_the_disc() {
        let scan = "CINFO:2,0,\"Zq\tDisc\"\nCINFO:30,0,\"BDROM\"\nCINFO:32,0,\"BDROM\"\nCINFO:49,0,\"Zq comment\"\n\
                    TINFO:0,2,0,\"Zqperson and Zqmia, birthday\"\n\
                    TINFO:0,27,0,\"Zqperson and Zqmia, birthday_t00.mkv\"\n\
                    TINFO:0,30,0,\"Zqperson and Zqmia, birthday - 3 chapter(s) , 1.2 GB (Zqpart)\"\n\
                    TINFO:1,2,0,\"Zqperson and Zqmia, birthday\"\nTINFO:1,49,0,\"A1\"\n\
                    TINFO:1,30,0,\"Zqperson and Zqmia, birthday - 12 chapter(s) , 26.6 GB (A1)\"\n\
                    SINFO:0,1,2,0,\"Surround 5.1\"\nSINFO:0,1,4,0,\"Dutch\"\nSINFO:0,1,6,0,\"DTS-HD MA\"\n\
                    SINFO:0,1,30,0,\"DTS-HD MA Surround 5.1 Dutch\"\nSINFO:0,2,30,0,\"PGS Dutch  (forced only)\"\n\
                    SINFO:0,3,2,0,\"Zq talks\"\nSINFO:0,3,30,0,\"DTS-HD MA Zq sings Dutch\"\n";
        let state =
            r#"{ "plan": { "evidence": { "name": { "raw": "BDROM" }, "labels": [[0, "Zq menu"], [1, "3"]] } } }"#;
        let record = r#"[{ "disc": { "name": "Zq 4K" }, "titles": [{ "item": { "title": "Zq extra" } }] }]"#;
        let mkvmerge = r#"{ "tracks": [{ "id": 0, "properties": { "track_name": "Surround 5.1" } },
            { "id": 1, "properties": { "track_name": "Zqperson's commentary" } }] }"#;
        let header = r#"{ "streams": [{ "index": 0, "tags": { "title": "Zq track" } }], "chapters": [] }"#;
        let ffprobe = r#"{ "streams": [{ "index": 0, "tags": { "title": "Zq stream" } }] }"#;
        let index = r#"[{ "n": 0, "track_id": 2, "track_name": "zqmia" }]"#;
        let files = job(&[
            ("scan.txt", scan),
            ("state.json", state),
            ("thediscdb-discid.json", record),
            ("t00-00800/mkvmerge.json", mkvmerge),
            ("t01-00801/header.json", header),
            ("t00-00800/ffprobe-streams.json", ffprobe),
            ("t00-00800/subs/index.json", index),
        ]);
        let made = made(&files, &pc("Zqperson"));
        assert_eq!(made.left_out, Vec::<String>::new());
        let names = [
            "BDROM",
            "Zq\tDisc",
            "Zq comment",
            "Zqperson and Zqmia, birthday",
            "A1",
            "Zq menu",
            "Zq talks",
            "Zqperson and Zqmia, birthday - 3 chapter(s) , 1.2 GB (Zqpart)",
            "DTS-HD MA Zq sings Dutch",
            "Zq extra",
            "Zq track",
            "Zqperson's commentary",
            "Zq stream",
            "zqmia",
        ];
        let mut got = made.disc_names.clone();
        // TheDiscDB's name of the disc stands with the disc's own.
        assert_eq!(got.remove(3), "Zq 4K");
        assert_eq!(got, names);
        assert!(made.names_this_pc);
    }

    #[test]
    fn a_name_of_this_pc_among_the_names_of_the_disc_is_told() {
        let title = |name: &str| format!("CINFO:2,0,\"BDROM\"\nTINFO:0,2,0,\"{name}\"\n");
        for (name, told) in [
            ("Zqperson and Zqmia, birthday", true),
            ("ZQPERSON_BIRTHDAY", true),
            ("On zqpc-7", true),
            // The name is read without word borders, so this is a yes too.
            ("Zqpersonal birthday", true),
            ("Zqmia, birthday", false),
        ] {
            let pc = ThisPc { computer_names: vec!["ZQPC-7".to_string()], ..pc("Zqperson") };
            let made = made(&job(&[("scan.txt", &title(name))]), &pc);
            assert_eq!(made.left_out, Vec::<String>::new(), "{name}");
            assert_eq!(made.disc_names, ["BDROM", name]);
            assert_eq!(made.names_this_pc, told, "{name}");
        }
        let plain = made(&job(&[("scan.txt", &title("The Main Movie"))]), &pc("Movie"));
        let names = ["BDROM", "The Main Movie"].map(str::to_string).to_vec();
        assert_eq!((plain.disc_names, plain.names_this_pc), (names, false));
    }

    /// A person chooses the form by these names, so a label or a title made of lazymkv's own words is one of them too.
    #[test]
    fn a_label_or_a_title_of_lazymkv_s_own_words_is_a_name_of_the_disc() {
        let scan = "CINFO:2,0,\"Will and May\"\nCINFO:32,0,\"WILL_AND_MAY\"\nCINFO:49,0,\"The disc\"\n\
                    TINFO:0,2,0,\"Main movie\"\nTINFO:0,49,0,\"Part two\"\nTINFO:1,2,0,\"2019\"\n\
                    SINFO:0,1,2,0,\"Surround 5.1\"\n";
        let meta = r#"{ "volume_label": "MAY" }"#;
        let record = r#"[{ "release": { "title": "The Edition" }, "disc": { "name": "Disc 1" },
            "titles": [{ "comment": "All episodes", "item": { "title": "Home" },
                "chapters": [{ "title": "Chapter 1" }], "tracks": [{ "name": "Video" }] }] }]"#;
        let search = r#"{ "queries": ["WILL AND"] }"#;
        let files = job(&[
            ("meta.json", meta),
            ("scan.txt", scan),
            ("thediscdb-discid.json", record),
            ("tmdb-search.json", search),
        ]);
        let made = made(&files, &pc("Zqperson"));
        assert_eq!(made.left_out, Vec::<String>::new());
        let names = [
            "MAY", "WILL_AND_MAY", "Will and May", "The disc", "Disc 1", "Main movie", "Part two", "The Edition",
            "All episodes", "Chapter 1", "Home", "WILL AND",
        ];
        assert_eq!(made.disc_names, names);
    }

    /// A disc can be called `1917` or `300`; the screen must not name a track in its place.
    #[test]
    fn a_disc_whose_name_is_only_digits_is_listed_first() {
        let scan = "CINFO:2,0,\"300\"\nCINFO:49,0,\"2001\"\nTINFO:0,2,0,\"2019\"\n\
                    SINFO:0,1,2,0,\"Director's Commentary\"\n";
        let state = r#"{ "plan": { "evidence": { "name": { "raw": "1918" } } } }"#;
        let record = r#"[{ "media": { "title": "1922" }, "disc": { "name": "7" } }]"#;
        let files = job(&[
            ("meta.json", r#"{ "volume_label": "1917" }"#),
            ("scan.txt", scan),
            ("nav/BDMV/META/DL/bdmt_eng.xml", "<di:name>19871224</di:name>"),
            ("state.json", state),
            ("thediscdb-discid.json", record),
            ("tmdb-search.json", r#"{ "queries": ["1923"] }"#),
        ]);
        let made = made(&files, &pc("Zqperson"));
        assert_eq!(made.left_out, Vec::<String>::new());
        let names = ["1917", "300", "2001", "19871224", "1918", "1922", "Director's Commentary", "1923"];
        assert_eq!(made.disc_names, names);
    }

    /// A linked title folder fits no row by its own name, and what was in it is missing from the report.
    #[test]
    fn what_cannot_be_read_and_has_no_row_is_said_without_its_name() {
        let small = |files: &JobFiles| crate::report::small_report(files, &pc("Zqperson"), "0.1.0").unwrap();
        let mut files = job(&[("meta.json", r#"{ "volume_label": "ZQ_FILM" }"#), ("zq-notes", "x")]);
        // One that a row knows is told by that row.
        files.unreadable = vec!["job.log".to_string()];
        assert_eq!(made(&files, &pc("Zqperson")).left_out, Vec::<String>::new());
        assert_eq!(small(&files).left_out, Vec::<String>::new());

        files.unreadable.push("t00-00800".to_string());
        let one = "1 file or folder with a name that lazymkv does not know could not be read.";
        // The small form says no number (PR-R12).
        let some = "A file or folder with a name that lazymkv does not know could not be read.";
        for (made, said) in [(made(&files, &pc("Zqperson")), one), (small(&files), some)] {
            assert_eq!(made.left_out, [said]);
            let text = write(&made.report);
            assert!(text.contains(&format!("\n- {said}\n")) && !text.contains("t00-00800"), "{text}");
        }
        // The readable one alone is a file with a name that lazymkv does not know.
        let text = write(&made(&files, &pc("Zqperson")).report);
        assert!(text.contains("\n- 1 file with a name that lazymkv does not know\n"), "{text}");

        files.unreadable.push("zq-other".to_string());
        let two = "2 files or folders with names that lazymkv does not know could not be read.";
        assert_eq!(made(&files, &pc("Zqperson")).left_out, [two]);
        // So 17 title folders that cannot be read give the small report of one.
        let mut with = |folders: usize| {
            files.unreadable = (0..folders).map(|number| format!("t{number:02}-00800")).collect();
            small(&files).report
        };
        assert_eq!(with(1), with(17));
    }

    /// `[cut]` alone is no name; a name that holds it beside other words is one.
    #[test]
    fn a_name_with_the_mark_of_a_cut_inside_it_is_a_name_of_the_disc() {
        let scan = "CINFO:2,0,\"Zq [cut] Film\"\nCINFO:32,0,\"[cut]\"\nTINFO:0,2,0,\"Zq [cut]\"\n";
        assert_eq!(made(&job(&[("scan.txt", scan)]), &pc("Zqperson")).disc_names, ["Zq [cut] Film", "Zq [cut]"]);
    }

    #[test]
    fn the_cuts_are_those_of_the_parts_that_went_in() {
        let bad = r#"{ "volume_label": "C:\\Zq\\x", "zq": "Zq", "format": "Zqperson" }"#;
        let good = made(&ripped(&[]), &pc("Zqperson"));
        let made = made(&ripped(&[("meta.json", bad)]), &pc("Zqperson"));
        assert_eq!(made.left_out.len(), 1);
        assert_eq!(made.cuts, good.cuts);
    }

    /// Windows line ends and those of an old Mac change nothing in what MakeMKV's output says.
    #[test]
    fn makemkvs_output_reads_the_same_with_other_line_ends() {
        for (path, text) in scans(&corpus().join("thediscdb")) {
            let text = text.replace("\r\n", "\n");
            let report = |text: &str| {
                let made = made(&job(&[("scan.txt", text)]), &ThisPc::default());
                section(&made, "scan.txt").to_string()
            };
            let clean = report(&text);
            assert_eq!(report(&text.replace('\n', "\r\n")), clean, "{path:?}");
            assert_eq!(report(&text.replace('\n', "\r")), clean, "{path:?}");
            assert_eq!(disc(&parse(&clean)), disc(&parse(&text)), "{path:?}");
        }
    }

    /// A whole job with a value of each private kind in each place where one can stand: the JSON files that the tests
    /// of `values` make up, and the texts and the files that stay out here.
    fn planted() -> JobFiles {
        let mut files = JobFiles::default();
        let mut transitions = String::new();
        for (table, value) in values::tests::files() {
            match table {
                "transitions.jsonl" => transitions += &format!("{value}\n"),
                "*.exit.json" => {
                    let calls = ["scan.txt", "t00-00800/rip.txt", "t00-00800/remux-mkvmerge.txt",
                        "t00-00800/remux-ffmpeg.txt"];
                    for call in calls {
                        files.files.push(file(&format!("{call}.exit.json"), &value.to_string().replace('1', "2")));
                    }
                }
                _ => {
                    let of_the_job = !table.starts_with("subs") && RULINGS.iter().any(|(name, _)| *name == table);
                    let title = if of_the_job { "" } else { "t00-00800/" };
                    files.files.push(file(&format!("{title}{table}"), &format!("{value:#}")));
                }
            }
        }
        let robot = concat!(
            "MSG:1005,0,1,\"MakeMKV v2.0.0 win(x64-release) started\",\"%1 started\",",
            "\"MakeMKV v2.0.0 win(x64-release)\"\r\n",
            "MSG:1004,0,1,\"Log saved as file://C:\\\\Users\\\\Zqpers/log.txt\",\"Log saved as %1\",",
            "\"file://C:\\\\Users\\\\Zqpers/log.txt\"\r\n",
            "MSG:5014,0,2,\"Saving 1 titles into directory D:\\\\Zqstage\",",
            "\"Saving %1 titles into directory %2\",\"1\",\"D:\\\\Zqstage\"\r\n",
            "MSG:5021,0,1,\"Key T-Zq0123456789012345678901234567890123456789 of Zqpers\",\"Key %1\",\"Zqpers\"\r\n",
            "DRV:0,2,999,12,\"BD-RE ZQDRIVE Zqserial\",\"ZQ_FILM\",\"/dev/zqdisk\"\r\n",
            "CINFO:2,0,\"ZQ_FILM\"\r\nTINFO:0,27,0,\"title_t00.mkv\"\r\n",
            "TINFO:0,2,0,\"C:\\\\Users\\\\Zqpers\"\r\nzqperson@zqmail.example\r\n",
        );
        let hashes = "0,a,MD5=0123456789abcdef0123456789abcdef\nZqpers\n";
        for (name, text) in [
            ("transitions.jsonl", transitions.as_str()),
            ("scan.txt", robot),
            ("rescan-2.txt", robot),
            ("copy-scan.txt", robot),
            ("copy-rescan-2.txt", robot),
            ("backup.txt", robot),
            ("t00-00800/rip.txt", robot),
            ("t00-00800/extract.txt", robot),
            ("t00-00800/rip-stopped-1.txt", robot),
            ("t00-00800/extract-stopped-1.txt", robot),
            ("mkvmerge-version.txt", "mkvmerge v96.0 ('Zqname') 64-bit\nC:\\Zq\\mkvmerge.exe\n"),
            ("ffmpeg-version.txt", "ffmpeg version 9.0.2-zqbuild Copyright\n--prefix=/home/zqbuilder/x\n"),
            ("ffprobe-version.txt", "ffprobe version 9.0.2 Copyright\nbuilt by Zqpers on ZQBOX\n"),
            ("nav/BDMV/META/DL/bdmt_eng.xml", "<!-- Zqpers --><di:name>Zq Film</di:name><x>\\\\zqnas\\Zq</x>"),
            ("lookup-status.txt", "dischash 404\nsearch 200\nhttps://zq.example/?key=Zq 200\ntmdb tv/900201 200\n"),
            ("t00-00800/partial-mkvmerge.json", r#"{ "file_name": "/Volumes/Zq/x.mkv", "tracks": [] }"#),
            (
                "t00-00800/subs/sub-1.packets.json",
                r#"{ "packets": [{ "pts_time": "1.5", "size": "3", "data": "Zqline" }, { "pts_time": "Zqline" }] }"#,
            ),
            ("t00-00800/streamhash.txt", hashes),
            (
                "t00-00800/remux-mkvmerge.txt",
                "Error: C:\\Users\\Zqpers\\x.mkv\nZqline I never said\n\
                 Warning: by Zqpers on ZQBOX at 192.168.4.20 for Zqtmdb Title, 2026-12-27\n",
            ),
            (
                "t00-00800/remux-ffmpeg.txt.stderr",
                "[in#0/matroska,webm @ 0x1] [error] C:\\Users\\Zqpers\\x.mkv: Input/output error\n\
                 [info]     title           : Zqline I never said\nZqline I never said\n\
                 [warning] by Zqpers on ZQBOX at 192.168.4.20 for Zqtmdb Title, 2026-12-27\n",
            ),
            ("tmdb.json", r#"{ "title": "Zqtmdb Title", "original_title": "Zqpremier", "release_date": "1913-1-1" }"#),
            ("job.log", "ran C:\\Users\\Zqlogged On\\x.exe\n"),
            ("drive-list.txt", "ZQDRIVE Zqserial"),
            ("scan.txt.stderr", "Zqpers"),
            ("t00-00800/evidence-mkvmerge.txt", "Zqline I never said"),
            ("t00-00800/subs/sub-1.sup", "Zqline I never said"),
            ("t00-00800/subs-ocr/sub-1.ocr.jsonl", "Zqline I never said"),
            ("menu-agent.json", "Zqpers"),
            ("Zqpers.txt", "Zqpers"),
        ] {
            files.files.push(file(name, text));
        }
        let robot = robot.replace("Zqpers", "Zqjosé").chars().map(|c| c as u8).collect();
        files.files.push(("copy-rescan-3.txt".to_string(), robot));
        files
    }

    fn planted_pc() -> ThisPc {
        ThisPc {
            user_names: vec!["Zqpers".to_string(), "Zqjosé".to_string()],
            computer_names: vec!["ZQBOX".to_string()],
            folders: vec!["C:\\Users\\Zqpers\\AppData".to_string()],
        }
    }

    /// The first net alone: the cleaners leave nothing for the last look, and no planted value is in the report.
    #[test]
    fn a_whole_job_with_planted_values_gives_a_report_without_them() {
        let files = planted();
        let made = made(&files, &planted_pc());
        assert_eq!(made.left_out, Vec::<String>::new());
        let text = write(&made.report);
        let lower = text.to_lowercase();
        for value in [
            "zqpers", "zqjos", "zqlogged", "zqbox", "zqnas", "zqstage", "zqserial", "zqdrive", "zqdisk", "zqbuild",
            "zqname", "zqmail", "zqtmdb", "zqpremier", "zqline", "zq's own cut", "zqprogram", "zq.example", "1913",
            "2026-", "1792", "qz", "192.168", ":\\", "\\\\", "/volumes", "/home", "t-zq", "ab12",
        ] {
            assert!(!lower.contains(value), "{value} is in the report:\n{text}");
        }
        for value in ["ZQ_FILM", "Zq Film", "Zq's Surround 7.1", "Typed name 1", "disc-1", "[cut]", "mkvmerge v96.0"] {
            assert!(text.contains(value), "{value} is not in the report:\n{text}");
        }
        let kinds = RULINGS.iter().filter(|(_, ruling)| matches!(ruling, Ruling::In(_))).count();
        assert!(made.report.sections.len() >= kinds - 3, "{:?}", names(&made));
        assert!(made.cuts.paths > 0 && made.cuts.names > 0 && made.cuts.unknown > 0, "{:?}", made.cuts);
        assert_eq!(read(&text), Ok(made.report));
    }

    /// The own words at once as the names of users, of the PC and of a share: none of them costs a part.
    #[test]
    fn no_own_word_as_a_name_costs_a_part() {
        let words: Vec<String> = OWN_WORDS.iter().map(|word| word.to_string()).collect();
        let shares = words.iter().map(|word| format!("\\\\{word}\\{word}")).collect();
        let pc = ThisPc { user_names: words.clone(), computer_names: words, folders: shares };
        assert_eq!(made(&planted(), &pc).left_out, Vec::<String>::new());
    }

    /// The second net alone: put into the report as it is, each file that holds a private value would be left out.
    #[test]
    fn the_last_look_finds_what_the_cleaners_would_miss() {
        let files = planted();
        let private = private_values(&files, &planted_pc());
        let mut passed = Vec::new();
        for (name, bytes) in &files.files {
            if look(&String::from_utf8_lossy(bytes), &private).is_none() {
                passed.push(name.as_str());
            }
        }
        // What these hold is not of a kind that the look can know: a typed name, numbers, a serial number, a line of
        // the subtitles, and the disc's own names. In passes.json and copy-check.json there is nothing to find.
        assert_eq!(
            passed,
            [
                "remembered.json",
                "sessions.json",
                "meta.json",
                "scan.txt.exit.json",
                "t00-00800/rip.txt.exit.json",
                "t00-00800/remux-mkvmerge.txt.exit.json",
                "t00-00800/remux-ffmpeg.txt.exit.json",
                "t00-00800/copy-check.json",
                "t00-00800/passes.json",
                "t00-00800/subs/index.json",
                "t00-00800/subs/sub-1.packets.json",
                "drive-list.txt",
                "t00-00800/evidence-mkvmerge.txt",
                "t00-00800/subs/sub-1.sup",
                "t00-00800/subs-ocr/sub-1.ocr.jsonl",
            ]
        );
    }

    /// Puts `text` in the place of every text of a value, but for the names that the disc has (PR-R3), and adds a key
    /// that holds it, and one that is it, to every object.
    fn fill(value: &mut Value, text: &str) {
        match value {
            Value::String(old) => *old = text.to_string(),
            Value::Array(values) => values.iter_mut().for_each(|value| fill(value, text)),
            Value::Object(fields) => {
                for (key, value) in fields.iter_mut() {
                    let of_the_disc = ["volume_label", "queries", "track_name", "tags", "labels"];
                    if !of_the_disc.contains(&key.as_str()) && !(key == "name" && value.is_object()) {
                        fill(value, text);
                    }
                }
                fields.insert("zq_new".to_string(), Value::from(text));
                fields.insert(text.to_string(), Value::from(1));
            }
            _ => {}
        }
    }

    #[test]
    fn a_private_value_at_every_place_of_the_json_files_never_comes_through() {
        let key = format!("T-{}", "Zq0_@".repeat(12));
        // To the tables a name and a title are words like any other, and four numbers a list: there the look is alone.
        for (text, tables_cut_it) in [
            ("Zqpers", false),
            ("made by ZQPERS on Zqbox", false),
            ("Zqtmdb Title", false),
            ("10.20.30.40", false),
            ("C:\\Users\\Zqpers\\x", true),
            ("//zqnas/Zqshare/x", true),
            ("https://zq.example/x", true),
            ("zqperson@zqmail.example", true),
            (key.as_str(), true),
            ("made by Zqjos\u{fffd}", true),
        ] {
            let mut files = planted();
            for (name, bytes) in &mut files.files {
                // The two that give the names to search stay as they are.
                let lines = String::from_utf8_lossy(bytes).into_owned();
                let lines = if name.ends_with(".jsonl") { lines.lines().collect() } else { vec![lines.as_str()] };
                let values: Option<Vec<Value>> = lines.iter().map(|line| json(line.as_bytes())).collect();
                if let Some(mut values) = values.filter(|_| !["tmdb.json", "settings.json"].contains(&name.as_str())) {
                    values.iter_mut().for_each(|value| fill(value, text));
                    *bytes = values.iter().map(|value| format!("{value}\n")).collect::<String>().into_bytes();
                }
            }
            files.files.push(file("tmdb-record.json", r#"{ "title": "Zqtmdb Title" }"#));
            let made = made(&files, &planted_pc());
            let report = write(&made.report).to_lowercase();
            let words = ["zqpers", "zqjos", "zqbox", "zqnas", "zqshare", "zq.example", "zqmail", "10.20.", "zqtmdb"];
            for word in words.into_iter().chain(["t-zq"]) {
                assert!(!report.contains(word), "{word}, from {text}: {report}");
            }
            if tables_cut_it {
                assert_eq!(made.left_out, Vec::<String>::new(), "{text}");
            } else {
                assert!((1..=15).contains(&made.left_out.len()), "{text}: {:?}", made.left_out);
            }
        }
    }

    /// Every scan of TheDiscDB in the corpus goes in whole, also for users whose names stand in the names of discs, in
    /// lazymkv's words or in the codes of languages.
    #[test]
    fn no_scan_of_the_corpus_is_lost_to_a_users_name() {
        let names = [
            "John", "Wick", "Dan", "Ron", "Max", "Will", "May", "Harry", "Jack", "Mary", "Rose", "English", "Extended",
            "Commentary", "Atmos", "Surround", "Main", "Title", "Zq", "eng", "b", "2",
        ];
        let pc = ThisPc {
            user_names: names.map(str::to_string).to_vec(),
            computer_names: vec!["disc".to_string(), "Blu-ray".to_string()],
            folders: vec!["\\\\stream\\audio".to_string(), "/movies".to_string()],
        };
        let mut count = 0;
        for (path, text) in scans(&corpus().join("thediscdb")) {
            let made = made(&job(&[("scan.txt", &text)]), &pc);
            assert_eq!(made.left_out, Vec::<String>::new(), "{path:?}");
            count += 1;
        }
        for entry in std::fs::read_dir(corpus().join("thediscdb-api")).unwrap() {
            let path = entry.unwrap().path();
            let is_hash = path.to_string_lossy().contains("dischash-");
            let name = if is_hash { "thediscdb-hash.json" } else { "thediscdb-discid.json" };
            if path.extension().is_some_and(|extension| extension == "json") {
                let made = made(&job(&[(name, &std::fs::read_to_string(&path).unwrap())]), &pc);
                assert_eq!(made.left_out, Vec::<String>::new(), "{path:?}");
                count += 1;
            }
        }
        assert!(count > 25, "{count}");
    }

    /// No title of TMDb can hit a sentence of the introduction, since the look searches no title that has only such
    /// words. The names of the parts are the files' own, so one stands for all here.
    #[test]
    fn every_word_of_the_introduction_is_an_own_word() {
        let mut texts = Vec::new();
        let mut left_out: Vec<String> = [NOT_READ, NOT_UTF8, NOT_JSON, ODD, NO_NAME, NO_VERSION]
            .map(|fault| left_out_line("scan.txt", fault))
            .to_vec();
        for found in [
            Found::UserName, Found::ComputerName, Found::Folder, Found::Path, Found::Key, Found::Address,
            Found::TmdbText,
        ] {
            left_out.push(left_out_line("scan.txt", &still_held(found)));
            left_out.push(held_in_name(found));
        }
        left_out.push(format!("{}{COPY_IS_HERE}", left_out[0]));
        let kinds: Vec<&'static str> = RULINGS
            .iter()
            .filter_map(|(_, ruling)| if let Ruling::Out(kind) = ruling { Some(*kind) } else { None })
            .chain([GOOD_REMUX, ENDED_WITH_0])
            .collect();
        for count in [0, 1, 2] {
            let cuts = Cuts { paths: count, names: count, unknown: count };
            let kinds = kinds.iter().map(|kind| (*kind, count as usize)).collect();
            let stay_out = StayOut { unknown: count as usize, kinds };
            texts.push(introduction("0.1.0", cuts, &["scan.txt".to_string()], &left_out, &stay_out, &[]));
        }
        let state = |name: &str| format!(r#"{{ "state": {{ "state": "{name}" }} }}"#);
        for name in REACHED.map(|(name, _)| name).into_iter().chain(["Detected"]) {
            let state = state(name);
            let files = [("state.json", state.as_bytes())];
            texts.push(missing(&files.into_iter().map(|(name, bytes)| (name, Some(bytes))).collect(), &[]).join("\n"));
        }
        texts.push(missing(&BTreeMap::new(), &[]).join("\n"));
        let text = texts.join("\n");
        for part in ["not be read", "nothing says how far", "did not get that far", "By its state", "in its place"] {
            assert!(text.contains(part), "{part}");
        }
        for word in text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_') {
            let letters = word.chars().filter(|c| c.is_alphabetic()).count();
            assert!(word.is_ascii() && (letters <= 2 || OWN_WORDS.binary_search(&word).is_ok()), "{word}");
        }
    }

    /// `file_of_part` turns `part_name` around for every file that goes in, and knows no other name.
    #[test]
    fn every_part_of_a_report_leads_back_to_its_file() {
        let job = ripped(&[("t00-00800/subs/sub-3.packets.json", r#"{"packets": []}"#)]);
        let own: BTreeSet<&str> = job.files.iter().map(|(name, _)| name.as_str()).collect();
        let report = made(&job, &ThisPc::default()).report;
        assert_eq!(report.sections.len(), 6);
        for section in &report.sections {
            let file = file_of_part(&section.name);
            assert!(file.as_deref().is_some_and(|file| own.contains(file)), "{} {file:?}", section.name);
        }
        assert_eq!(file_of_part("engine/state.json").as_deref(), Some("state.json"));
        assert_eq!(file_of_part("t00-a/subs/sub-3.packets.txt").as_deref(), Some("t00-a/subs/sub-3.packets.json"));
        assert_eq!(file_of_part("scan.txt.exit.json").as_deref(), Some("scan.txt.exit.json"));
        // Of all that the tools printed beside their output, a failed copy's alone is a part.
        let said = "t00-a/remux-ffmpeg.txt.stderr";
        assert_eq!(file_of_part(said).as_deref(), Some(said));
        for name in ["scan.txt.stderr", "t00-a/rip.txt.stderr", "t00-a/evidence-ffmpeg.txt.stderr",
            "t00-a/piece-1-rip.stderr", "remux-ffmpeg.txt.stderr", "t00-a/remux-mkvmerge.txt.stderr",
            "t00-a/remux-ffmpeg.txt.stderr.exit.json"] {
            assert_eq!(file_of_part(name), None, "{name}");
        }
        for name in [
            "", ".git/config", "HEAD", "config", "engine", "engine/", "engine/scan.txt", "engine/engine/state.json",
            "state.json", "settings.json", "tmdb.json", "job.log", "nav/x", "t00-a", "t00-a/x", "t0-a/rip.txt",
            "t00-a/b/rip.txt", "t00-a/subs/sub-3.packets.json", "t00-a/subs/x.packets.txt", "scan.packets.txt",
            "t00-a/audio-levels-20ms-1/streamhash.txt", "x.exit.json", ".git/config.exit.json",
        ] {
            assert_eq!(file_of_part(name), None, "{name}");
        }
    }

    /// The words of a report that no disc and no person gave: of the introduction, of the names of the parts, of the
    /// keys of the tables, and of what lazymkv and the tools wrote for the stand-in jobs of the corpus.
    #[test]
    fn every_word_that_lazymkv_writes_is_an_own_word() {
        let mut text = String::new();
        for (name, ruling) in RULINGS {
            text += &format!("{name}\n{}\n", if let Ruling::Out(kind) = ruling { kind } else { "" });
        }
        for table in values::TABLES {
            table.rows.iter().for_each(|(path, _)| text += &format!("{path}\n"));
        }
        let faulty = [("meta.json", "{"), ("ffmpeg-version.txt", ""), ("sessions.json", "3"), ("state.json", STATE)];
        let mut jobs = vec![JobFiles::default(), ripped(&[]), ripped(&faulty[..3]), job(&faulty)];
        jobs[2].files.push(("rescan-1.txt".to_string(), vec![0xff]));
        jobs[2].files.push(("lookup-status.txt".to_string(), vec![0xff]));
        jobs[2].files.push(file("nav/BDMV/META/DL/bdmt_eng.xml", ""));
        jobs[2].unreadable.push("backup.txt".to_string());
        // A failed copy's part: the stand-in's lines, and the names that FFmpeg gives the parts of a copy.
        let parts = ["vist#0:0/hevc", "aist#0:1/truehd", "sist#0:2/hdmv_pgs_subtitle", "vost#0:0/copy",
            "aost#0:1/copy", "sost#0:2/copy"];
        let said: String = parts.iter().map(|part| format!("[{part} @ 0x1] [warning] \n")).collect();
        let said = scenario("copy-error.txt") + &scenario("copy-report.txt") + &said
            + "[in#0/matroska,webm @ 0x1] [verbose]   Input stream #0:6 (attachment): 1 packets read (1 bytes); \n";
        jobs.push(job(&[
            ("t00-00800/remux-ffmpeg.txt.stderr", &said),
            ("t00-00800/remux-ffmpeg.txt.exit.json", r#"{ "exit_code": 1 }"#),
        ]));
        for entry in std::fs::read_dir(corpus().join("scenarios")).unwrap() {
            let mut files = JobFiles::default();
            for entry in std::fs::read_dir(entry.unwrap().path()).unwrap().map(Result::unwrap) {
                if entry.file_type().unwrap().is_file() {
                    let name = entry.file_name().into_string().unwrap();
                    let bytes = std::fs::read(entry.path()).unwrap();
                    files.files.push((format!("t00-00800/{name}"), bytes.clone()));
                    files.files.push((name, bytes));
                }
            }
            jobs.push(files);
        }
        for files in &jobs {
            let made = made(files, &ThisPc::default());
            text += &made.report.intro;
            for section in &made.report.sections {
                text += &format!("{}\n", section.name);
                let from_disc = |line: &&str| ["CINFO:", "TINFO:", "SINFO:"].iter().any(|kind| line.starts_with(kind));
                section.text.lines().filter(|line| !from_disc(line)).for_each(|line| text += &format!("{line}\n"));
            }
        }
        for (_, check) in values::tests::files().into_iter().filter(|(name, _)| *name == "copy-check.json") {
            text += &check["differences"].to_string();
        }
        let text = text.to_lowercase();
        let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
        let words = words.filter(|word| word.len() > 2 && word.bytes().all(|c| c.is_ascii_lowercase()));
        let mut lacking: Vec<&str> = words.filter(|word| OWN_WORDS.binary_search(word).is_err()).collect();
        lacking.sort();
        lacking.dedup();
        assert_eq!(lacking, Vec::<&str>::new());
    }
}
