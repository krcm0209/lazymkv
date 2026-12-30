//! The small form of the problem report (PU-11, PR-R12): what one job did, without its disc or a person. It is built
//! from nothing and not cut down from the full form: a file is read into lazymkv's own types, and each value is one of
//! lazymkv's own words, a yes or no, a version, a message number of MakeMKV, a tool's exit code or a count in four
//! steps. So it has no field that could hold a title.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{json, Map, Value};

use super::full::{left_out_line, listed, no_report, ruling, unread_unknown, Cleaner, Ruling};
use super::full::{NOT_JSON, NOT_READ, NOT_UTF8, NO_VERSION, ODD};
use super::look::{look, look_plain, private_values};
use super::text::write;
use super::{lines, Cuts, Form, JobFiles, Made, Report, Section, ThisPc};
use crate::disc::{disc, Disc, DiscKind};
use crate::job::{Event, State};
use crate::plan::tv::{disc_format, DiscFormat};
use crate::record::{check_format, JobRecord, TitleRecord, Transition, JOB_FORMAT};
use crate::recording::files::Meta;
use crate::review::{sorted_unique, Note, ReviewReason};
use crate::robot::parse;
use crate::settings::{version_triple, Settings};

/// The files without which a report says less than a reader expects. One that is not here is named.
const NEEDED: [&str; 4] = ["state.json", "transitions.jsonl", "settings.json", "scan.txt"];

/// The files of a job by their names. A file that could not be read has no bytes.
type Job<'a> = BTreeMap<&'a str, Option<&'a [u8]>>;

/// The small form of the report of one job (PU-11, PR-R12): one part, `small.json`. It names no disc, so
/// `disc_names` is empty. A file that is missing or broken gives `null` or an empty list for what it would have told,
/// and the introduction names it. `identity_sure` and `title_sure` are about the plan's confidences, also after a
/// review. `version` is lazymkv's own. The error is a sentence for a person: the finished text
/// still held something private (PR-R2), so there is no report.
pub fn small_report(files: &JobFiles, pc: &ThisPc, version: &str) -> Result<Made, String> {
    let private = private_values(files, pc);
    let mut job = Job::new();
    for (name, bytes) in &files.files {
        job.entry(name).or_insert(Some(bytes));
    }
    for name in &files.unreadable {
        job.entry(name).or_insert(None);
    }
    let mut left_out = Vec::new();
    let form = small_form(&job, version, &mut left_out);
    // Without their number, since this form counts nothing exactly (PR-R12).
    if unread_unknown(&job) > 0 {
        left_out.push("A file or folder with a name that lazymkv does not know could not be read.".to_string());
    }

    let silent = form["titles_in_scan"].is_null() && job.get("scan.txt").is_some_and(Option::is_some);
    let intro = introduction(version, &job, silent, &left_out);
    let section = Section { name: "small.json".to_string(), text: format!("{form:#}\n") };
    let report = Report { form: Form::Small, intro, sections: vec![section] };
    match look_plain(&report.intro, &private).or_else(|| look(&write(&report), &private)) {
        Some(found) => Err(no_report(found)),
        None => {
            Ok(Made { report, disc_names: Vec::new(), names_this_pc: false, cuts: Cuts::default(), left_out })
        }
    }
}

/// The words before the part, for the person who reads the report before they give it to anyone. Each of them is one of
/// lazymkv's own words, as in the full form.
fn introduction(version: &str, job: &Job, silent_scan: bool, left_out: &[String]) -> String {
    let mut lines = vec![
        format!("This is a problem report of lazymkv {version}, in the small form: what one job did, as text."),
        "It names no disc and nobody.".to_string(),
        "lazymkv sent it to nobody. Read it before you give it to anyone: an issue on GitHub is public.".to_string(),
        "A replay is not possible from it: it has no scan and no measurements. The full form has them.".to_string(),
        "A count is 0, 1, 2 to 9 or 10 or more.".to_string(),
    ];
    let missing = NEEDED.into_iter().filter(|name| !job.contains_key(name));
    let missing: Vec<String> = missing.map(|name| format!("{name} is not here")).collect();
    if !missing.is_empty() {
        lines.extend([String::new(), format!("What is missing: {}.", listed(&missing))]);
    }
    if silent_scan {
        lines.extend([String::new(), "scan.txt is here, but lazymkv reads nothing of the disc in it.".to_string()]);
    }
    if !left_out.is_empty() {
        lines.extend([String::new(), "Left out because something was wrong:".to_string()]);
        lines.extend(left_out.iter().map(|line| format!("- {line}")));
    }
    lines.push(String::new());
    lines.join("\n") + "\n"
}

/// The values of `small.json`, in the order of PR-R12. A sentence goes to `left_out` for each thing that is wrong.
fn small_form(job: &Job, version: &str, left_out: &mut Vec<String>) -> Value {
    let record = whole(job, "state.json", record, left_out);
    let settings = whole(job, "settings.json", settings, left_out);
    let steps = steps(job, left_out);
    let meta = whole(job, "meta.json", |text| typed::<Meta>(text), left_out);
    let [mkvmerge, ffprobe, ffmpeg] = ["mkvmerge", "ffprobe", "ffmpeg"].map(|tool| {
        let name = format!("{tool}-version.txt");
        whole(job, &name, |text| tool_version(tool, text), left_out)
    });
    let outputs = outputs(job, left_out);
    let scanned = outputs.iter().find(|(name, _)| *name == "scan.txt").map(|(_, text)| parse(text));
    // A scan with no line of the disc and none of a title says nothing of the disc, not that it is empty.
    let scanned = scanned.filter(|scan| !scan.disc.is_empty() || !scan.titles.is_empty());
    let scan = scanned.and_then(|scan| disc(&scan).ok());
    let failed_calls = failed_calls(job, left_out);

    let plan = record.as_ref().and_then(|record| record.plan.as_ref());
    let state = record.as_ref().map(|record| &record.state);
    let (failure, failed_from) = match state {
        Some(State::Failed { class, from }) => (Some(class.as_str()), Some(from.as_str())),
        _ => (None, None),
    };
    let threshold = settings.as_ref().map(|settings| settings.auto_threshold);
    let sure = |confidence: Option<f64>| {
        confidence.zip(threshold).map(|(confidence, threshold)| if confidence >= threshold { "yes" } else { "no" })
    };
    // Without `state.json` nothing is known of the titles, which is not the same as none.
    let titles = record.as_ref().map(|record| &record.titles);
    // "Titles" are those of the film or the show: the plan's extras are no part of the three counts.
    let main = |of: fn(&TitleRecord) -> bool| {
        let titles = record.as_ref().map(|record| record.titles.iter().filter(|title| !is_extra(record, title)));
        titles.map(|titles| count(titles.filter(|title| of(title)).count()))
    };

    json!({
        "lazymkv": version,
        "makemkv": makemkv_version(&outputs),
        "mkvmerge": mkvmerge,
        "ffprobe": ffprobe,
        "ffmpeg": ffmpeg,
        "disc": the_disc(scan.as_ref(), meta.as_ref()),
        "state": state.map(State::as_str),
        "failure": failure,
        "failed_from": failed_from,
        "path": path(&steps),
        "kind": plan.map(|plan| plan.kind.as_str()),
        "kind_source": plan.map(|plan| word(plan.kind_source)),
        "mode": plan.map(|plan| plan.mode.as_str()),
        "identity_step": plan.map(|plan| plan.identity.step.as_str()),
        "identity_sure": sure(plan.map(|plan| plan.identity_confidence)),
        "title_sure": sure(plan.map(|plan| plan.title_confidence)),
        "reviews": reviews(record.as_ref(), &steps),
        "notes": notes(record.as_ref()),
        "titles_in_scan": scan.as_ref().map(|scan| count(scan.titles.len())),
        "titles_planned": record.as_ref().map(|_| count(plan.map_or(0, |plan| plan.main_titles().count()))),
        "titles_ripped": main(|title| title.rip_index.is_some()),
        "titles_filed": main(|title| title.filed.is_some()),
        "read_errors": titles.map(|titles| count(read_errors(titles))),
        "makemkv_messages": messages(&outputs),
        "failed_calls": failed_calls,
        "settings_changed": settings.as_ref().map(changed),
        "agent_mode": settings.as_ref().map(|settings| if settings.menu_agent_command.is_off() { "off" } else { "on" }),
    })
}

// ---------------------------------------------------------------------- the files

/// A file's text, or what is wrong with the file.
fn text(bytes: Option<&[u8]>) -> Result<&str, &'static str> {
    let text = std::str::from_utf8(bytes.ok_or(NOT_READ)?).map_err(|_| NOT_UTF8)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// A file read whole by `read`; None for one that is not here, and for a broken one, which is named.
fn whole<T>(
    job: &Job,
    name: &str,
    read: impl FnOnce(&str) -> Result<T, &'static str>,
    left_out: &mut Vec<String>,
) -> Option<T> {
    match text(*job.get(name)?).and_then(read) {
        Ok(value) => Some(value),
        Err(fault) => {
            left_out.push(left_out_line(name, fault));
            None
        }
    }
}

/// A JSON file as one of lazymkv's types.
fn typed<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, &'static str> {
    let value: Value = serde_json::from_str(text).map_err(|_| NOT_JSON)?;
    serde_json::from_value(value).map_err(|_| ODD)
}

/// `state.json` of a format that this lazymkv reads.
fn record(text: &str) -> Result<JobRecord, &'static str> {
    let value: Value = serde_json::from_str(text).map_err(|_| NOT_JSON)?;
    check_format(&value, JOB_FORMAT).map_err(|_| ODD)?;
    // From the text again: a plan is read the way the engine reads it.
    serde_json::from_str(text).map_err(|_| ODD)
}

/// `settings.json`. A key that `Settings` does not have is passed over, so that it says nothing and costs nothing.
fn settings(text: &str) -> Result<Settings, &'static str> {
    let mut value: Map<String, Value> = typed(text)?;
    let known = defaults();
    value.retain(|key, _| known.contains_key(key));
    serde_json::from_value(Value::Object(value)).map_err(|_| ODD)
}

/// The lines of `transitions.jsonl` that lazymkv can read. A line that it cannot, such as a cut last one, is named
/// once.
fn steps(job: &Job, left_out: &mut Vec<String>) -> Vec<Transition> {
    const NAME: &str = "transitions.jsonl";
    let Some(bytes) = job.get(NAME) else { return Vec::new() };
    let Some(bytes) = bytes else {
        left_out.push(left_out_line(NAME, NOT_READ));
        return Vec::new();
    };
    let lines = bytes.split(|byte| *byte == b'\n').filter(|line| !line.is_empty() && *line != b"\r");
    let read: Vec<Option<Transition>> = lines.map(|line| serde_json::from_slice(line).ok()).collect();
    if read.iter().any(Option::is_none) {
        left_out.push(left_out_line("A line of transitions.jsonl", ODD));
    }
    read.into_iter().flatten().collect()
}

/// MakeMKV's outputs by name, `scan.txt` first: each file that the full form cleans as one (`ruling`). One that is not
/// UTF-8 is read as the engine reads it.
fn outputs<'a>(job: &Job<'a>, left_out: &mut Vec<String>) -> Vec<(&'a str, String)> {
    let mut outputs = Vec::new();
    for (&name, &bytes) in job {
        if ruling(name) != Some(&Ruling::In(Cleaner::MakeMkv)) {
            continue;
        }
        match bytes {
            Some(bytes) => outputs.push((name, String::from_utf8_lossy(bytes).replace('\r', "\n"))),
            // A title's folder says which playlist it was, so no name is given.
            None => once(left_out, left_out_line("An output of MakeMKV", NOT_READ)),
        }
    }
    outputs.sort_by_key(|(name, _)| *name != "scan.txt");
    outputs
}

/// Adds a sentence that is not there yet, so that the sentences do not count the titles.
fn once(sentences: &mut Vec<String>, sentence: String) {
    if !sentences.contains(&sentence) {
        sentences.push(sentence);
    }
}

// ---------------------------------------------------------------------- the values

/// One of lazymkv's words as serde writes it.
fn word(value: impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or_default()
}

/// A count in four steps (PR-R12).
fn count(number: usize) -> &'static str {
    match number {
        0 => "0",
        1 => "1",
        2..=9 => "2 to 9",
        _ => "10 or more",
    }
}

/// How many read errors the rips met: each place counts as often as it failed.
fn read_errors(titles: &[TitleRecord]) -> usize {
    let errors = titles.iter().flat_map(|title| &title.read_errors);
    errors.fold(0, |sum, error| sum.saturating_add(error.count as usize))
}

/// A tool's version, from the first line of its version file: digits and dots.
fn tool_version(tool: &str, text: &str) -> Result<String, &'static str> {
    let version = lines::version(text).ok_or(NO_VERSION)?;
    let release = version.strip_prefix(tool).map(|rest| rest.trim_start().trim_start_matches('v'));
    let digits = |release: &&str| release.bytes().all(|c| c.is_ascii_digit() || c == b'.');
    release.filter(digits).map(str::to_string).ok_or(NO_VERSION)
}

/// MakeMKV's version from the banner of its first output that has one, written anew from its three numbers.
fn makemkv_version(outputs: &[(&str, String)]) -> Option<String> {
    let version = outputs.iter().find_map(|(_, text)| disc(&parse(text)).ok()?.makemkv_version);
    let (major, minor, patch) = version_triple(&version?)?;
    Some(format!("{major}.{minor}.{patch}"))
}

/// The disc's kind and whether it is UHD, by the scan. Without a kind there, `meta.json` can say the kind.
fn the_disc(scan: Option<&Disc>, meta: Option<&Meta>) -> Value {
    let scanned = scan.filter(|scan| scan.is_dvd || scan.kind != DiscKind::Unknown);
    let (kind, uhd) = match scanned.map(|scan| disc_format(scan)) {
        Some(DiscFormat::Dvd) => ("dvd", Some(false)),
        // The height of the main title says it, so a scan without titles does not.
        Some(format) => ("bluray", scanned.filter(|scan| !scan.titles.is_empty()).map(|_| format == DiscFormat::Uhd)),
        None => match meta.and_then(|meta| meta.format.as_deref()) {
            Some("bluray") => ("bluray", None),
            Some("dvd") => ("dvd", None),
            _ => ("unknown", None),
        },
    };
    json!({ "kind": kind, "uhd": uhd })
}

/// The job's course: a step is the new state's name, with the event's before it as `Event > State`. A step that comes
/// again is not written again, so the course does not count the titles. No times.
fn path(steps: &[Transition]) -> Vec<String> {
    let mut path = Vec::new();
    for step in steps {
        let state = step.new.as_str();
        let event = step.event.as_ref().map(word);
        let step = match event.as_ref().and_then(|event| event["event"].as_str()) {
            Some(event) => format!("{event} > {state}"),
            None => state.to_string(),
        };
        once(&mut path, step);
    }
    path
}

/// Whether the record's plan calls `title` an extra.
fn is_extra(record: &JobRecord, title: &TitleRecord) -> bool {
    record.plan.as_ref().is_some_and(|plan| plan.is_extra(&title.key))
}

/// Every review reason that the job's record or its course holds, in the order of the enum. An extra gives none, as in
/// `ipc::job_summary`.
fn reviews(record: Option<&JobRecord>, steps: &[Transition]) -> Vec<&'static str> {
    let mut reviews: Vec<ReviewReason> = Vec::new();
    if let Some(record) = record {
        reviews.extend(record.plan.iter().flat_map(|plan| &plan.reviews));
        for title in record.titles.iter().filter(|title| !is_extra(record, title)) {
            reviews.extend(&title.rip_reviews);
            reviews.extend(title.decision.iter().flat_map(|decision| &decision.reviews));
        }
    }
    for step in steps {
        match &step.event {
            Some(
                Event::HoldForReview { reasons }
                | Event::DecisionDone { reasons, .. }
                | Event::FileCollided { reasons }
                | Event::ReviewApproved { approved_reasons: reasons, .. },
            ) => reviews.extend(reasons),
            _ => {}
        }
    }
    sorted_unique(reviews).into_iter().map(ReviewReason::as_str).collect()
}

/// Every note of the job, its plan and its decisions, each once, without its stream and its sentence.
fn notes(record: Option<&JobRecord>) -> Vec<&'static str> {
    let Some(record) = record else { return Vec::new() };
    let planned = record.plan.iter().flat_map(|plan| &plan.notes);
    let decided = record.titles.iter().flat_map(|title| &title.decision).flat_map(|decision| &decision.notes);
    let notes: BTreeSet<Note> = record.notes.iter().chain(planned).chain(decided).map(|noted| noted.note).collect();
    notes.into_iter().map(Note::as_str).collect()
}

/// How often each message of MakeMKV stands in its outputs, by its number in ascending order. A number of more than
/// five digits is none of MakeMKV's.
fn messages(outputs: &[(&str, String)]) -> Value {
    let number = |field: &str| !field.is_empty() && field.bytes().all(|c| c.is_ascii_digit());
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for line in outputs.iter().flat_map(|(_, text)| text.lines()) {
        let line = line.trim_start_matches('\u{feff}');
        let Some(rest) = line.strip_prefix("MSG:") else { continue };
        let mut fields = rest.split(',');
        let [Some(code), Some(flags), Some(params)] = [fields.next(), fields.next(), fields.next()] else { continue };
        if code.len() <= 5 && [code, flags, params].into_iter().all(number) {
            if let Ok(code) = code.parse() {
                *counts.entry(code).or_default() += 1;
            }
        }
    }
    Value::Object(counts.into_iter().map(|(code, times)| (code.to_string(), count(times).into())).collect())
}

/// Which tool a call was, by the name of the file that its output went to.
fn tool(output: &str) -> &'static str {
    let file = output.rsplit('/').next().unwrap_or_default();
    match file {
        "scan.txt" | "copy-scan.txt" => "makemkv scan",
        "rip.txt" | "extract.txt" => "makemkv rip",
        "backup.txt" => "makemkv copy",
        "header.json" | "partial-header.json" | "found-header.json" => "ffprobe header",
        "mkvmerge.json" | "partial-mkvmerge.json" | "found-mkvmerge.json" => "mkvmerge identify",
        "remux-ffmpeg.txt" => "ffmpeg remux",
        "remux-mkvmerge.txt" => "mkvmerge remux",
        "ffprobe-streams.json" => "ffprobe",
        "streamhash-ffmpeg.txt" | "extra-streamhash.txt" => "ffmpeg",
        "evidence-ffmpeg.txt" => "ffmpeg evidence",
        "evidence-mkvmerge.txt" => "mkvmerge evidence",
        "mkvmerge-version.txt" => "mkvmerge version",
        "ffprobe-version.txt" => "ffprobe version",
        "ffmpeg-version.txt" => "ffmpeg version",
        _ if file.ends_with(".packets.json") => "ffprobe",
        _ if file == "drive-list.txt" || file.starts_with("drive-list-") => "makemkv drive list",
        _ if file.starts_with("piece-") => "ffprobe piece",
        _ if file.starts_with("rescan-") || file.starts_with("copy-rescan-") => "makemkv scan",
        // The output of a run that the engine stopped, kept beside the last one.
        _ if file.starts_with("rip-stopped-") || file.starts_with("extract-stopped-") => "makemkv rip",
        _ => "other",
    }
}

/// The calls that did not end with 0, by the exit files that have a ruling: the tool and its exit code, each pair once
/// and in the order of the pairs, since a pair for each title would count the titles and the order of the files would
/// follow theirs.
fn failed_calls(job: &Job, left_out: &mut Vec<String>) -> Vec<Value> {
    let mut calls = BTreeSet::new();
    for (&name, &bytes) in job {
        let Some(output) = name.strip_suffix(".exit.json") else { continue };
        if !matches!(ruling(name), Some(Ruling::In(_))) {
            continue;
        }
        let code = text(bytes).and_then(typed::<Value>).and_then(|exit| exit["exit_code"].as_i64().ok_or(ODD));
        match code {
            Ok(0) => {}
            Ok(code) => drop(calls.insert((tool(output), code))),
            Err(fault) => once(left_out, left_out_line("A file with an exit code", fault)),
        }
    }
    calls.into_iter().map(|(tool, code)| json!({ "tool": tool, "exit_code": code })).collect()
}

/// A value of lazymkv's own types as its JSON object.
fn object(value: &impl Serialize) -> Map<String, Value> {
    match word(value) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// Every key that `Settings` has, with its default. Four stand in a file only once they are set: the answers on what to
/// keep and whether the set-up is finished, which nobody has at first, and the two old settings whose place those
/// answers took, which are on without a value.
fn defaults() -> Map<String, Value> {
    let mut defaults = object(&Settings::default());
    for (key, default) in [
        ("prefer_most_channels", Value::Bool(true)),
        ("original_language_first", Value::Bool(true)),
        ("keep", Value::Null),
        ("setup_done", Value::Null),
    ] {
        defaults.insert(key.to_string(), default);
    }
    defaults
}

/// The names of the settings that are not at their default, without their values: `a`, or `a.b` for one inside another.
/// Every name is a key that `Settings` has.
fn changed(settings: &Settings) -> Vec<String> {
    let set = object(settings);
    let mut changed = Vec::new();
    for (key, default) in defaults() {
        let value = set.get(&key).unwrap_or(&default);
        match (default.as_object(), value.as_object()) {
            (Some(default), Some(value)) => {
                let inner = default.iter().filter(|(inner, default)| value.get(*inner) != Some(*default));
                changed.extend(inner.map(|(inner, _)| format!("{key}.{inner}")));
            }
            _ if *value != default => changed.push(key),
            _ => {}
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{json, Value};

    use super::*;
    use crate::job::{Event, FailureClass, State};
    use crate::lookup::name::disc_name;
    use crate::lookup::LookupInputs;
    use crate::plan::extras::ExtraKind;
    use crate::plan::fixtures::{api_record, pinned, JOHN_WICK_UHD, JOHN_WICK_UHD_API};
    use crate::plan::movie::LibraryFacts;
    use crate::plan::{plan, Mode, Plan, PlanInputs, PlannedRole, PlannedTitle};
    use crate::record::{FiledFile, JobRecord, TitleRecord, Transition, JOB_FORMAT};
    use crate::report::look::OWN_WORDS;
    use crate::report::values::tests::words_of;
    use crate::report::{read, write, Form, RULINGS};
    use crate::review::{Note, Noted, ReviewReason};
    use crate::settings::Settings;
    use crate::verify::ReadError;

    const SETTINGS: &str = r#"{ "staging_root": "D:\\Zqstage", "movies_root": "\\\\zqnas\\zqshare\\films",
        "minlength_s": 120, "auto_threshold": 0.9, "tool_paths": { "mkvmerge": "C:\\Zqtools\\mkvmerge.exe" },
        "menu_agent_command": ["Zqagent", "--zqflag"], "menu_agent_env": [], "zqkey": "Zqvalue" }"#;

    /// A scan of an invented UHD disc with one title.
    fn scan(label: &str, length: &str, size: u64) -> String {
        format!(
            concat!(
                "MSG:1005,0,1,\"MakeMKV v2.0.0 win(x64-release) started\",\"%1 started\",\"MakeMKV v2.0.0 win(x64)\"\n",
                "MSG:5011,0,0,\"Operation successfully completed\",\"Operation successfully completed\"\n",
                "MSG:3025,0,0,\"Zqskipped\",\"Zqskipped\"\n",
                "MSG:3025,0,0,\"Zqskipped\",\"Zqskipped\"\n",
                "MSG:123456,0,0,\"Zqodd\",\"Zqodd\"\n",
                "CINFO:1,6209,\"Blu-ray disc\"\n",
                "CINFO:2,0,\"{label}\"\n",
                "CINFO:32,0,\"{label}\"\n",
                "TINFO:0,9,0,\"{length}\"\n",
                "TINFO:0,11,0,\"{size}\"\n",
                "SINFO:0,0,1,6201,\"Video\"\n",
                "SINFO:0,0,19,0,\"3840x2160\"\n",
            ),
            label = label,
            length = length,
            size = size
        )
    }

    fn film_plan() -> Plan {
        let disc = pinned(JOHN_WICK_UHD);
        let record = api_record(JOHN_WICK_UHD_API);
        let name = disc_name(None, disc.volume_label.as_deref());
        let settings = Settings::default();
        let library = LibraryFacts::default();
        let lookups =
            LookupInputs { name: name.as_ref(), discdb_by_fingerprint: Some(&record), ..LookupInputs::default() };
        plan(&PlanInputs {
            disc: &disc,
            fingerprint: Some(JOHN_WICK_UHD_API),
            disc_id: None,
            lookups,
            remembered: None,
            overrides: None,
            earlier: None,
            sessions: &[],
            library: &library,
            settings: &settings,
        })
        .unwrap()
    }

    fn record(state: State, plan: Option<Plan>) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "01234567-1".to_string(),
            fingerprint: "0123456789abcdef".to_string(),
            disc_id: None,
            drive: "Zqdrive".to_string(),
            created_unix: 1_800_000_000,
            updated_unix: 1_800_000_060,
            state,
            message: Some("Zqmessage".to_string()),
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan,
            titles: vec![],
            filed_unix: None,
            collisions: vec!["Zqcollision".to_string()],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    fn filed_title(key: &str, number: u32) -> TitleRecord {
        let file = FiledFile { path: "Zqpath".to_string(), size: u64::from(number) + 1, mtime_unix: 1 };
        TitleRecord {
            key: key.to_string(),
            scan_title: number,
            rip_index: Some(number),
            attempts: 1,
            verified: true,
            verify_failures: 0,
            read_errors: vec![ReadError { offset: "1".to_string(), count: number + 1, message: "Zqerr".to_string() }],
            rip_reviews: vec![ReviewReason::ReadErrors],
            decision: None,
            filed: Some(file),
            in_library: None,
            rip_started_ms: None,
            copy_index: None,
            read_failures: 0,
            left_out: None,
        }
    }

    fn line(event: Option<Event>, new: State) -> String {
        let step = Transition { time_unix: 1_800_000_001, event, old: None, new, actions: vec![] };
        serde_json::to_string(&step).unwrap() + "\n"
    }

    /// Up to the rip of a job, and then through two titles to its filing.
    fn filed_steps() -> String {
        let ripped = |last| Some(Event::TitleVerified { last });
        [
            line(None, State::Detected),
            line(Some(Event::FingerprintDone), State::Fingerprinted),
            line(Some(Event::ScanDone), State::Scanned),
            line(Some(Event::PlanDone { mode: Mode::Direct }), State::Planned { mode: Mode::Direct }),
            line(Some(Event::SpaceOk), State::Ripping),
            line(Some(Event::TitleRipped), State::Ripping),
            line(ripped(false), State::Ripping),
            line(Some(Event::TitleRipped), State::Ripping),
            line(ripped(true), State::RipVerified { after_copy: false }),
            line(Some(Event::FileDone), State::Filed),
        ]
        .concat()
    }

    fn files(files: &[(&str, &str)]) -> JobFiles {
        let files = files.iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec())).collect();
        JobFiles { files, unreadable: Vec::new() }
    }

    /// A filed job whose disc has these invented facts. The course is the same for any of them.
    fn filed_job(label: &str, length: &str, size: u64, number: u32) -> JobFiles {
        let mut plan = film_plan();
        for title in &mut plan.titles {
            title.title += number;
            title.size = Some(size);
            title.source_file = Some(format!("{number:05}.mpls"));
        }
        let mut job = record(State::Filed, Some(plan));
        job.fingerprint = format!("{size:016x}");
        job.titles = vec![filed_title(&format!("t00-{number:05}"), number)];
        job.notes = vec![Noted { note: Note::PossibleCommentary, stream: Some(number), detail: label.to_string() }];
        let exit = |code: i32| format!(r#"{{ "exit_code": {code}, "elapsed_ms": {size}, "lines": {number} }}"#);
        let folder = format!("t00-{number:05}");
        let mut all = files(&[
            ("state.json", &serde_json::to_string(&job).unwrap()),
            ("settings.json", SETTINGS),
            ("transitions.jsonl", &filed_steps()),
            ("scan.txt", &scan(label, length, size)),
            ("mkvmerge-version.txt", "mkvmerge v96.0 ('Zqsong') 64-bit\n"),
            ("ffprobe-version.txt", "ffprobe version 9.0.2-Zqbuild Copyright\n"),
            ("ffmpeg-version.txt", "ffmpeg version n7.1.5-Zqbuild Copyright\n"),
            ("scan.txt.exit.json", &exit(0)),
        ]);
        all.files.extend(
            files(&[
                (&format!("{folder}/rip.txt.exit.json"), &exit(0)),
                (&format!("{folder}/header.json.exit.json"), &exit(1)),
                (&format!("{folder}/mkvmerge.json.exit.json"), &exit(1)),
                (&format!("{folder}/partial-mkvmerge.json.exit.json"), &exit(1)),
                (&format!("{folder}/remux-mkvmerge.txt.exit.json"), &exit(2)),
                (&format!("{folder}/ffprobe-streams.json.exit.json"), &exit(1)),
                (&format!("{folder}/attempt-1/rip.txt.exit.json"), &exit(7)),
                ("Zqother.exit.json", &exit(7)),
            ])
            .files,
        );
        all
    }

    fn early_job() -> JobFiles {
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) };
        let steps = [
            line(None, State::Detected),
            line(Some(Event::FingerprintDone), State::Fingerprinted),
            line(None, failed.clone()),
        ];
        files(&[
            ("state.json", &serde_json::to_string(&record(failed, None)).unwrap()),
            ("settings.json", "{}"),
            ("transitions.jsonl", &steps.concat()),
        ])
    }

    fn pc() -> ThisPc {
        ThisPc { user_names: vec!["Zqperson".to_string()], ..ThisPc::default() }
    }

    fn made(files: &JobFiles) -> Made {
        small_report(files, &pc(), "0.1.0").unwrap()
    }

    fn form(made: &Made) -> Value {
        assert_eq!(made.report.sections.len(), 1);
        assert_eq!(made.report.sections[0].name, "small.json");
        serde_json::from_str(&made.report.sections[0].text).unwrap()
    }

    #[test]
    fn the_small_form_of_a_filed_job_and_of_an_early_failure() {
        let filed = made(&filed_job("ZQ_FILM", "1:40:00", 4096, 800));
        assert_eq!(
            form(&filed),
            json!({
                "lazymkv": "0.1.0", "makemkv": "2.0.0", "mkvmerge": "96.0", "ffprobe": "9.0.2", "ffmpeg": "7.1.5",
                "disc": { "kind": "bluray", "uhd": true },
                "state": "Filed", "failure": null, "failed_from": null,
                "path": [
                    "Detected", "FingerprintDone > Fingerprinted", "ScanDone > Scanned", "PlanDone > Planned",
                    "SpaceOk > Ripping", "TitleRipped > Ripping", "TitleVerified > Ripping",
                    "TitleVerified > RipVerified", "FileDone > Filed"
                ],
                "kind": "movie", "kind_source": "discdb", "mode": "direct", "identity_step": "discdb_one",
                "identity_sure": "yes", "title_sure": "yes",
                "reviews": ["read_errors"], "notes": ["possible_commentary"],
                "titles_in_scan": "1", "titles_planned": "1", "titles_ripped": "1", "titles_filed": "1",
                "read_errors": "10 or more",
                "makemkv_messages": { "1005": "1", "3025": "2 to 9", "5011": "1" },
                "failed_calls": [
                    { "tool": "ffprobe", "exit_code": 1 }, { "tool": "ffprobe header", "exit_code": 1 },
                    { "tool": "mkvmerge identify", "exit_code": 1 }, { "tool": "mkvmerge remux", "exit_code": 2 }
                ],
                "settings_changed": [
                    "staging_root", "movies_root", "auto_threshold", "menu_agent_command", "tool_paths.mkvmerge"
                ],
                "agent_mode": "on"
            })
        );
        assert_eq!(filed.left_out, Vec::<String>::new());
        assert_eq!(filed.disc_names, Vec::<String>::new());
        assert_eq!(filed.report.form, Form::Small);
        assert_eq!(read(&write(&filed.report)), Ok(filed.report.clone()));
        assert!(!write(&filed.report).contains("Zq"), "{}", write(&filed.report));

        let early = made(&early_job());
        assert_eq!(
            form(&early),
            json!({
                "lazymkv": "0.1.0", "makemkv": null, "mkvmerge": null, "ffprobe": null, "ffmpeg": null,
                "disc": { "kind": "unknown", "uhd": null },
                "state": "Failed", "failure": "Unknown", "failed_from": "Fingerprinted",
                "path": ["Detected", "FingerprintDone > Fingerprinted", "Failed"],
                "kind": null, "kind_source": null, "mode": null, "identity_step": null,
                "identity_sure": null, "title_sure": null,
                "reviews": [], "notes": [],
                "titles_in_scan": null, "titles_planned": "0", "titles_ripped": "0", "titles_filed": "0",
                "read_errors": "0",
                "makemkv_messages": {}, "failed_calls": [], "settings_changed": [], "agent_mode": "off"
            })
        );
        assert!(early.report.intro.contains("scan.txt is not here"), "{}", early.report.intro);
    }

    /// The two old settings are on when they are not there, so a file from before the answers that has them on says
    /// nothing by them.
    #[test]
    fn the_answers_on_what_to_keep_are_named_without_what_they_say() {
        let refusal = serde_json::from_value::<Settings>(json!({ "Zq": 1 })).err().unwrap().to_string();
        let (_, keys) = refusal.split_once("expected one of ").unwrap();
        let keys: BTreeSet<String> = keys.split('`').skip(1).step_by(2).map(str::to_string).collect();
        assert_eq!(defaults().keys().cloned().collect::<BTreeSet<String>>(), keys);

        let named = |settings: Value| changed(&super::settings(&settings.to_string()).unwrap());
        assert_eq!(named(json!({})), Vec::<String>::new());
        let answered = json!({ "keep": { "commentaries": "leave_out" }, "setup_done": true });
        assert_eq!(named(answered), ["keep", "setup_done"]);
        let old = |on: bool| json!({ "prefer_most_channels": on, "original_language_first": on });
        assert_eq!(named(old(true)), Vec::<String>::new());
        assert_eq!(named(old(false)), ["prefer_most_channels", "original_language_first"]);
    }

    #[test]
    fn a_job_without_a_state_says_so() {
        let mut job = early_job();
        job.files.retain(|(name, _)| name != "state.json");
        let made = made(&job);
        assert_eq!(form(&made)["state"], Value::Null);
        assert_eq!(form(&made)["titles_ripped"], Value::Null);
        assert!(made.report.intro.contains("state.json is not here"), "{}", made.report.intro);
    }

    #[test]
    fn no_file_at_all_gives_a_report_that_says_so() {
        let made = made(&JobFiles::default());
        assert_eq!(form(&made)["settings_changed"], Value::Null);
        assert_eq!(form(&made)["agent_mode"], Value::Null);
        assert_eq!(form(&made)["path"], json!([]));
        for name in ["state.json", "transitions.jsonl", "settings.json", "scan.txt"] {
            assert!(made.report.intro.contains(&format!("{name} is not here")), "{}", made.report.intro);
        }
    }

    /// A newer engine's word, a file that is cut short, and one that could not be read.
    fn broken_job() -> JobFiles {
        let mut job = filed_job("ZQ_FILM", "1:40:00", 4096, 800);
        job.files.retain(|(name, _)| !["settings.json", "scan.txt"].contains(&name.as_str()));
        for (name, bytes) in &mut job.files {
            let text = String::from_utf8(bytes.clone()).unwrap();
            *bytes = match name.as_str() {
                "state.json" => text.replace("\"Filed\"", "\"Zqstate\"").into_bytes(),
                "transitions.jsonl" => {
                    (text + "{\"time_unix\":1,\"new\":{\"state\":\"Zqstate\"}}\n{\"Zq").into_bytes()
                }
                "ffmpeg-version.txt" => b"ffmpeg version N-1-gZq".to_vec(),
                _ => continue,
            };
        }
        job.files.push(("t00-00800/evidence-mkvmerge.txt.exit.json".to_string(), b"{\"Zq".to_vec()));
        job.files.push(("meta.json".to_string(), b"{\"format\": \"Zqformat\", \"Zq".to_vec()));
        job.unreadable = vec!["settings.json".to_string(), "t00-00800/rip.txt".to_string()];
        job
    }

    #[test]
    fn a_broken_file_gives_nothing_and_is_named() {
        let made = made(&broken_job());
        assert_eq!(form(&made)["state"], Value::Null);
        assert_eq!(form(&made)["kind"], Value::Null);
        assert_eq!(form(&made)["ffmpeg"], Value::Null);
        assert_eq!(form(&made)["settings_changed"], Value::Null);
        assert_eq!(form(&made)["path"][0], "Detected");
        assert_eq!(
            made.left_out,
            [
                "state.json was left out: it does not hold what lazymkv writes there.",
                "settings.json was left out: it could not be read.",
                "A line of transitions.jsonl was left out: it does not hold what lazymkv writes there.",
                "meta.json was left out: it is not whole JSON.",
                "ffmpeg-version.txt was left out: it gives no version that lazymkv can read.",
                "An output of MakeMKV was left out: it could not be read.",
                "A file with an exit code was left out: it is not whole JSON.",
            ]
        );
        for line in &made.left_out {
            assert!(made.report.intro.contains(line), "{line}");
        }
        assert!(!write(&made.report).contains("Zq"), "{}", write(&made.report));
    }

    #[test]
    fn a_disc_that_no_scan_describes_takes_its_kind_from_meta() {
        for (format, kind) in [("bluray", "bluray"), ("dvd", "dvd"), ("Zqformat", "unknown")] {
            let meta = format!(
                r#"{{ "volume_label": "ZQ", "format": "{format}", "fingerprint": null, "disc_id": null,
                    "file_count": 1, "total_bytes": 2, "captured_unix": 3 }}"#
            );
            let made = made(&files(&[("meta.json", &meta)]));
            assert_eq!(form(&made)["disc"], json!({ "kind": kind, "uhd": null }));
        }
    }

    #[test]
    fn a_scan_without_titles_does_not_say_whether_the_disc_is_uhd() {
        let made = made(&files(&[("scan.txt", "CINFO:1,6209,\"Blu-ray disc\"\n")]));
        assert_eq!(form(&made)["disc"], json!({ "kind": "bluray", "uhd": null }));
    }

    /// Every review reason, note, failure class and state word of the enums, in one job.
    fn full_job() -> JobFiles {
        let mut job = filed_job("ZQ_FILM", "1:40:00", 4096, 800);
        let mut steps = filed_steps();
        steps += &line(Some(Event::HoldForReview { reasons: ReviewReason::ALL.to_vec() }), State::Inspecting);
        for class in FailureClass::ALL {
            steps += &line(None, State::Failed { class, from: Box::new(State::Copying) });
        }
        let mut record = record(State::Filed, Some(film_plan()));
        record.notes = Note::ALL.map(|note| Noted { note, stream: None, detail: "Zqdetail".to_string() }).to_vec();
        for (name, bytes) in &mut job.files {
            if name == "state.json" {
                *bytes = serde_json::to_vec(&record).unwrap();
            } else if name == "transitions.jsonl" {
                *bytes = steps.clone().into_bytes();
            }
        }
        job
    }

    /// Every text of a JSON value, the keys too.
    fn texts(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::String(text) => drop(out.insert(text.clone())),
            Value::Array(items) => items.iter().for_each(|item| texts(item, out)),
            Value::Object(fields) => fields.iter().for_each(|(key, item)| {
                out.insert(key.clone());
                texts(item, out);
            }),
            _ => {}
        }
    }

    /// The states' words and the events' tags, as `transitions.jsonl` spells them: what a step of `path` is made of.
    const STATES: [&str; 23] = [
        "Detected", "Fingerprinted", "Scanned", "Planned", "Ripping", "Copying", "RipVerified", "Ejected",
        "Inspecting", "Decided", "Remuxing", "Verified", "Filed", "NeedsReview", "Extracting", "AwaitingShare",
        "AwaitingSpace", "AwaitingMakeMkv", "AwaitingNetwork", "AwaitingLookup", "AwaitingTool", "Failed",
        "Discarded",
    ];
    const EVENTS: [&str; 53] = [
        "MediaArrived", "MediaRemoved", "FingerprintDone", "FingerprintFailed", "ScanDone", "ScanFailed", "PlanDone",
        "PlanFailed", "SpaceOk", "SpaceShort", "SpaceFreed", "TitleRipped", "TitleRipFailed", "TitleVerified",
        "TitleVerifyFailed", "CopyDone", "CopyFailed", "TitleExtracted", "ExtractFailed", "Ejected", "EjectFailed",
        "HoldForReview", "FilePhaseSlot", "ProbeDone", "ProbeFailed", "DecisionDone", "DecisionFailed", "RemuxDone",
        "RemuxFailed", "FileVerified", "FileVerifyFailed", "FileDone", "FileFailed", "FileCollided", "ShareLost",
        "ShareBack", "LicenceMessage", "VersionMessage", "MakeMkvChanged", "NetworkNeeded", "NetworkRetry",
        "LookupPending", "LookupAnswered", "ToolMissing", "ToolFound", "ReviewApproved", "ReviewDiscarded", "Retry",
        "RipAgain", "ReFinalise", "EngineRestart", "TitleUnreadable", "DiscUnfinished",
    ];

    #[test]
    fn the_guards_lists_are_the_enums_own() {
        assert_eq!(words_of::<State>("state"), STATES.map(str::to_string).into());
        assert_eq!(words_of::<Event>("event"), EVENTS.map(str::to_string).into());
    }

    /// The texts of a small form that no fixed list has, each with the key that it stands under.
    fn outside(form: &Value) -> BTreeSet<String> {
        let word = |value: Value| value.as_str().unwrap().to_string();
        let mut fixed: BTreeSet<String> = [
            "lazymkv", "makemkv", "mkvmerge", "ffprobe", "ffmpeg", "disc", "kind", "uhd", "state", "failure",
            "failed_from", "path", "kind_source", "mode", "identity_step", "identity_sure", "title_sure", "reviews",
            "notes", "titles_in_scan", "titles_planned", "titles_ripped", "titles_filed", "read_errors",
            "makemkv_messages", "failed_calls", "settings_changed", "agent_mode", "tool", "exit_code",
            "0", "1", "2 to 9", "10 or more", "yes", "no", "on", "off", "bluray", "dvd", "unknown",
            "makemkv scan", "makemkv rip", "makemkv copy", "makemkv drive list", "mkvmerge identify",
            "mkvmerge remux", "mkvmerge evidence", "mkvmerge version", "ffprobe header", "ffprobe version",
            "ffmpeg version", "other",
        ]
        .map(str::to_string)
        .into();
        fixed.extend(STATES.map(str::to_string));
        fixed.extend(ReviewReason::ALL.map(|reason| reason.as_str().to_string()));
        fixed.extend(Note::ALL.map(|note| note.as_str().to_string()));
        fixed.extend(FailureClass::ALL.map(|class| class.as_str().to_string()));
        let plan = film_plan();
        fixed.insert(plan.kind.as_str().to_string());
        fixed.insert(plan.identity.step.as_str().to_string());
        fixed.insert(plan.mode.as_str().to_string());
        fixed.insert(word(serde_json::to_value(plan.kind_source).unwrap()));
        for (key, value) in &defaults() {
            fixed.insert(key.clone());
            let inner = value.as_object().into_iter().flatten();
            fixed.extend(inner.map(|(inner, _)| format!("{key}.{inner}")));
        }

        let mut outside = BTreeSet::new();
        for (key, value) in form.as_object().unwrap() {
            let mut found = BTreeSet::new();
            texts(value, &mut found);
            found.retain(|text| match key.as_str() {
                "lazymkv" | "makemkv" | "mkvmerge" | "ffprobe" | "ffmpeg" => {
                    !text.split('.').all(|part| part.parse::<u32>().is_ok())
                }
                "path" => !is_step(text),
                "makemkv_messages" => !fixed.contains(text) && !(text.len() <= 5 && text.parse::<u32>().is_ok()),
                _ => !fixed.contains(text),
            });
            if !fixed.contains(key) {
                found.insert(key.clone());
            }
            outside.extend(found.into_iter().map(|text| format!("{key}: {text}")));
        }
        outside
    }

    /// Whether a step of `path` is a state's word, with or without an event's tag before it.
    fn is_step(step: &str) -> bool {
        let (event, state) = match step.split_once(" > ") {
            Some((event, state)) => (Some(event), state),
            None => (None, step),
        };
        STATES.contains(&state) && event.is_none_or(|event| EVENTS.contains(&event))
    }

    /// The counts of titles and the reasons are the film's: an extra is in none of them.
    #[test]
    fn an_extra_is_no_title_of_the_small_form() {
        let mut plan = film_plan();
        let first = plan.titles[0].clone();
        let mut second = PlannedTitle { key: "t01-00801".to_string(), title: first.title + 1, ..first };
        let titles = vec![
            TitleRecord { rip_reviews: vec![], ..filed_title(&plan.titles[0].key, 0) },
            TitleRecord { rip_reviews: vec![ReviewReason::VerifyFailed], ..filed_title(&second.key, 1) },
        ];
        let form_of = |plan: &Plan| {
            let job = JobRecord { titles: titles.clone(), ..record(State::Filed, Some(plan.clone())) };
            let text = serde_json::to_vec(&job).unwrap();
            let form = small_form(&[("state.json", Some(text.as_slice()))].into(), "0.0.0", &mut Vec::new());
            let counts = ["titles_planned", "titles_ripped", "titles_filed"].map(|key| form[key].clone());
            (counts, form["reviews"].to_string().contains("verify_failed"))
        };
        plan.titles.truncate(1);
        plan.titles.push(second.clone());
        assert_eq!(form_of(&plan), (["2 to 9", "2 to 9", "2 to 9"].map(Value::from), true));
        second.role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        plan.titles[1] = second;
        assert_eq!(form_of(&plan), (["1", "1", "1"].map(Value::from), false));
    }

    /// A job in which every text of a person or of a disc is a `Zq` word.
    fn planted_job() -> JobFiles {
        let mut job = filed_job("ZQ_FILM", "1:40:00", 4096, 800);
        let mut plan = film_plan();
        plan.identity.title = Some("Zqtitle".to_string());
        plan.identity.original_language = Some("Zqlanguage".to_string());
        plan.identity.evidence = vec!["Zqevidence".to_string()];
        plan.evidence.name = disc_name(Some("Zqname"), None);
        plan.evidence.sentences = vec!["Zqsentence".to_string()];
        plan.evidence.labels = vec![(0, "Zqcomment".to_string())];
        for title in &mut plan.titles {
            title.key = "Zqkey".to_string();
            title.source_file = Some("Zqsource".to_string());
        }
        let mut record = record(State::Filed, Some(plan));
        record.id = "Zqid".to_string();
        record.fingerprint = "Zqprint".to_string();
        record.disc_id = Some("Zqdisc".to_string());
        record.profile = "Zqprofile".to_string();
        record.titles = vec![filed_title("Zqkey", 0)];
        record.notes = vec![Noted { note: Note::PossibleCommentary, stream: None, detail: "Zqdetail".to_string() }];
        for (name, bytes) in &mut job.files {
            if name == "state.json" {
                *bytes = serde_json::to_vec(&record).unwrap();
            }
        }
        job.files.extend(
            files(&[
                ("meta.json", r#"{ "volume_label": "ZQ_FILM", "format": "Zqformat" }"#),
                ("lookup-status.txt", "Zqstatus"),
                ("review.json", r#"{ "Zqanswer": "Zqtext" }"#),
                ("tmdb.json", r#"{ "title": "Zqtmdb" }"#),
                ("t00-00800/drive-list.txt", "Zqdrive"),
            ])
            .files,
        );
        job.unreadable.push("Zqnotes.txt".to_string());
        job
    }

    #[test]
    fn a_word_of_a_disc_in_the_small_form_is_found() {
        let mut form = form(&made(&early_job()));
        form["path"] = json!(["Inception", "Inception > Filed", "Scanned > Inception"]);
        form["state"] = json!("Inception");
        form["kind"] = json!("1917");
        form["makemkv_messages"] = json!({ "Inception": "1" });
        assert_eq!(
            outside(&form),
            [
                "kind: 1917", "makemkv_messages: Inception", "path: Inception", "path: Inception > Filed",
                "path: Scanned > Inception", "state: Inception",
            ]
            .map(str::to_string)
            .into()
        );
    }

    #[test]
    fn every_text_in_the_small_form_is_from_a_fixed_list() {
        for job in [filed_job("ZQ_FILM", "1:40:00", 4096, 800), early_job(), full_job(), broken_job(), planted_job()] {
            let made = made(&job);
            assert_eq!(outside(&form(&made)), BTreeSet::new());
            assert!(!write(&made.report).to_lowercase().contains("zq"), "{}", write(&made.report));
        }
    }

    #[test]
    fn every_word_of_the_small_form_and_its_introduction_is_an_own_word() {
        let mut lacking = BTreeSet::new();
        for job in [filed_job("ZQ_FILM", "1:40:00", 4096, 800), full_job(), broken_job(), JobFiles::default()] {
            let text = write(&made(&job).report).to_lowercase();
            for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
                let letters = word.chars().filter(|c| c.is_alphabetic()).count();
                // A name with `_` in it is no name of a person or a film; the introduction has no such word.
                if !word.is_ascii() || (!word.contains('_') && letters > 2 && OWN_WORDS.binary_search(&word).is_err()) {
                    lacking.insert(word.to_string());
                }
            }
        }
        assert_eq!(lacking, BTreeSet::new());
    }

    #[test]
    fn the_small_form_of_two_discs_with_the_same_course_is_the_same() {
        let first = made(&filed_job("ZQ_FILM", "1:40:00", 4096, 800));
        let second = made(&filed_job("ZQ_OTHER_FILM", "2:51:07", 81_000_000_000, 17));
        assert_eq!(write(&first.report), write(&second.report));
        assert_eq!(first, second);
    }

    /// The rows of `RULINGS` whose file is no output of a call: no exit file stands beside it.
    const NO_CALLS: [&str; 35] = [
        "settings.json",
        "state.json",
        "transitions.jsonl",
        "meta.json",
        "nav/BDMV/META/DL/bdmt_<l>.xml",
        "thediscdb-hash.json",
        "thediscdb-discid.json",
        "lookup-status.txt",
        "tmdb-search.json",
        "remembered.json",
        "sessions.json",
        "review.json",
        "<t>/rip-summary.json",
        "<t>/copy-check.json",
        "<t>/passes.json",
        "<t>/decide.json",
        "<t>/subs/index.json",
        "<t>/subs-ocr/summary.json",
        "<t>/streamhash.txt",
        "tmdb.json",
        "tmdb-record.json",
        "files.json",
        "job.log",
        "job.mmcp.xml",
        "fallback.mmcp.xml",
        "<t>/probe-summary.json",
        "review-labels.json",
        "menu-agent.json",
        "menu-agent-plan.json",
        "menu-agent.stop",
        "menu-map.json",
        "menu-off.tsv",
        "folder.json",
        "filing.json",
        "copy-scan.txt.new",
    ];

    /// Every row of `RULINGS` whose file can have an exit file beside it names a tool, or stands in `NO_CALLS`.
    #[test]
    fn every_output_with_an_exit_file_names_its_tool() {
        let rows: Vec<&str> = RULINGS.iter().map(|(pattern, _)| *pattern).collect();
        for pattern in NO_CALLS {
            assert!(rows.contains(&pattern), "{pattern} has no row any more");
        }
        let mut lacking = Vec::new();
        for pattern in rows {
            let places = [("<t>", "t00-00800"), ("<n>", "1"), ("<l>", "eng"), ("**", "x"), ("*", "1")];
            let name = places.iter().fold(pattern.to_string(), |name, (place, text)| name.replace(place, text));
            let exit = format!("{name}.exit.json");
            if !matches!(ruling(&exit), Some(Ruling::In(_))) || NO_CALLS.contains(&pattern) {
                continue;
            }
            let word = tool(&name);
            if word == "other" || word.split(' ').any(|part| OWN_WORDS.binary_search(&part).is_err()) {
                lacking.push(format!("{name}: {word}"));
            }
        }
        assert_eq!(lacking, Vec::<String>::new());
    }

    /// One spelling of each output of a call that the engine records an exit file for.
    #[test]
    fn each_call_has_its_own_word() {
        for (output, word) in [
            ("scan.txt", "makemkv scan"),
            ("rescan-2.txt", "makemkv scan"),
            ("copy-scan.txt", "makemkv scan"),
            ("copy-rescan-3.txt", "makemkv scan"),
            ("t00-00800/rip.txt", "makemkv rip"),
            ("t00-00800/extract.txt", "makemkv rip"),
            ("backup.txt", "makemkv copy"),
            ("drive-list.txt", "makemkv drive list"),
            ("drive-list-12.txt", "makemkv drive list"),
            ("t00-00800/header.json", "ffprobe header"),
            ("t00-00800/mkvmerge.json", "mkvmerge identify"),
            ("t00-00800/partial-header.json", "ffprobe header"),
            ("t00-00800/piece-1-rip", "ffprobe piece"),
            ("t00-00800/piece-3-file", "ffprobe piece"),
            ("t00-00800/partial-mkvmerge.json", "mkvmerge identify"),
            ("t01-00901/found-header.json", "ffprobe header"),
            ("t01-00901/found-mkvmerge.json", "mkvmerge identify"),
            ("t00-00800/remux-ffmpeg.txt", "ffmpeg remux"),
            ("t00-00800/remux-mkvmerge.txt", "mkvmerge remux"),
            ("t00-00800/evidence-ffmpeg.txt", "ffmpeg evidence"),
            ("t00-00800/evidence-mkvmerge.txt", "mkvmerge evidence"),
            ("t00-00800/ffprobe-streams.json", "ffprobe"),
            ("t00-00800/subs/sub-3.packets.json", "ffprobe"),
            ("t00-00800/streamhash-ffmpeg.txt", "ffmpeg"),
            ("t01-00901/extra-streamhash.txt", "ffmpeg"),
            ("mkvmerge-version.txt", "mkvmerge version"),
            ("ffprobe-version.txt", "ffprobe version"),
            ("ffmpeg-version.txt", "ffmpeg version"),
        ] {
            assert_eq!(tool(output), word, "{output}");
        }
    }

    #[test]
    fn the_failed_calls_are_in_the_order_of_their_tools_and_codes() {
        let exit = |code: i32| format!(r#"{{ "exit_code": {code} }}"#);
        let made = made(&files(&[
            ("t00-00800/remux-mkvmerge.txt.exit.json", &exit(2)),
            ("t01-00801/remux-mkvmerge.txt.exit.json", &exit(1)),
            ("t02-00802/ffprobe-streams.json.exit.json", &exit(1)),
            ("t03-00803/remux-mkvmerge.txt.exit.json", &exit(2)),
        ]));
        assert_eq!(
            form(&made)["failed_calls"],
            json!([
                { "tool": "ffprobe", "exit_code": 1 }, { "tool": "mkvmerge remux", "exit_code": 1 },
                { "tool": "mkvmerge remux", "exit_code": 2 }
            ])
        );
    }

    #[test]
    fn read_errors_are_counted_by_how_often_each_place_failed() {
        for (counts, step) in [(&[1][..], "1"), (&[3, 4], "2 to 9"), (&[12], "10 or more"), (&[5, 5], "10 or more")] {
            let mut title = filed_title("t00-1", 0);
            title.read_errors = counts
                .iter()
                .map(|&count| ReadError { offset: "1".to_string(), count, message: "Zqerr".to_string() })
                .collect();
            let mut job = record(State::Filed, None);
            job.titles = vec![title];
            let made = made(&files(&[("state.json", &serde_json::to_string(&job).unwrap())]));
            assert_eq!(form(&made)["read_errors"], step, "{counts:?}");
        }
    }

    #[test]
    fn a_scan_that_says_nothing_of_the_disc_gives_no_count_of_titles() {
        let failed = ("MSG:5010,0,0,\"Failed\",\"Failed\"\n", Value::Null);
        let empty = ("CINFO:1,6209,\"Blu-ray disc\"\n", json!("0"));
        for (scan, titles) in [failed, empty] {
            let made = made(&files(&[("scan.txt", scan)]));
            assert_eq!(form(&made)["titles_in_scan"], titles, "{scan}");
        }
    }

    #[test]
    fn a_scan_that_says_nothing_of_the_disc_is_named_in_the_introduction() {
        let line = "scan.txt is here, but lazymkv reads nothing of the disc in it.\n";
        let failed = made(&files(&[("scan.txt", "MSG:5010,0,0,\"Failed\",\"Failed\"\n")]));
        assert!(failed.report.intro.contains(line), "{}", failed.report.intro);
        assert_eq!(failed.left_out, Vec::<String>::new());
        for job in [files(&[("scan.txt", "CINFO:1,6209,\"Blu-ray disc\"\n")]), early_job()] {
            let intro = made(&job).report.intro;
            assert!(!intro.contains("reads nothing"), "{intro}");
        }
    }

    #[test]
    fn the_output_of_a_stopped_run_was_a_rip() {
        for output in ["t00-00800/rip-stopped-1.txt", "t00-00800/extract-stopped-12.txt"] {
            assert_eq!(tool(output), "makemkv rip", "{output}");
        }
    }

    #[test]
    fn a_count_has_four_steps() {
        for (titles, step) in [(0, "0"), (1, "1"), (2, "2 to 9"), (9, "2 to 9"), (10, "10 or more")] {
            let mut job = record(State::Filed, None);
            job.titles = (0..titles).map(|number| filed_title(&format!("t{number:02}-1"), number)).collect();
            let made = made(&files(&[("state.json", &serde_json::to_string(&job).unwrap())]));
            assert_eq!(form(&made)["titles_ripped"], step, "{titles}");
        }
    }

    #[test]
    fn a_private_value_in_the_finished_text_gives_no_report() {
        let pc = ThisPc { computer_names: vec!["Zqversion".to_string()], ..ThisPc::default() };
        let error = small_report(&early_job(), &pc, "Zqversion").unwrap_err();
        assert!(error.starts_with("No report was made"), "{error}");
        assert!(!error.contains("Zq"), "{error}");
    }
}
