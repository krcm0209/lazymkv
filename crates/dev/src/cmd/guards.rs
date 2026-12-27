//! `lazymkv-dev guards films|episodes|fetch`: what phase 4b's two guards against a wrong filing (design 16.1, PU-1 and
//! PU-2) would hold over TheDiscDB's data, counted before either rule is built. The rules counted here are candidates
//! and live in this command only. `films` and `episodes` ask nothing over the network; `fetch` keeps TMDb's episode
//! lists of the shows the discs name, for `episodes` to read. Every count is a report: no title, path or disc name is
//! printed without `--list`, and then only TheDiscDB's own folder names and episode numbers. Exit 0; 2 for a usage
//! error or a folder that cannot be read; 3 when `fetch` stopped.

use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::Disc;
use lazymkv_core::lookup::discdb::DiscDbMedia;
use lazymkv_core::lookup::name::fold_name;
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::{plan, Plan, PlanInputs};
use lazymkv_core::settings::Settings;
use serde_json::Value;

use crate::cmd::episode_order::{read_disc, records_below, Skipped};
use crate::evidence::Ctx;
use crate::{usage_error, Args};

pub mod episodes;
pub mod fetch;
pub mod films;

/// The words after the command's name.
pub const SYNOPSIS: &str = "films <dir> [--list] | episodes <dir> --answers DIR [--list] | fetch <dir> --answers DIR";
/// The synopsis after "usage: lazymkv-dev ".
const USAGE: &str = "guards films <dir> [--list] | episodes <dir> --answers DIR [--list] | fetch <dir> --answers DIR";

/// TheDiscDB's `metadata.json` of a film or a show, read into the `media` an API answer carries: `Title`, `FullTitle`,
/// `Year`, `Type` and `ExternalIds`. Its disc files have no `media`, and lazymkv's lookup always does.
pub fn metadata(text: &str, shown: &str) -> Result<DiscDbMedia, String> {
    let refused = |error: serde_json::Error| format!("{shown}: {error}");
    let raw: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(refused)?;
    let ids = &raw["ExternalIds"];
    serde_json::from_value(serde_json::json!({
        "title": raw["Title"],
        "full_title": raw["FullTitle"],
        "year": raw["Year"],
        "type": raw["Type"],
        "external_ids": {"tmdb": ids["Tmdb"], "imdb": ids["Imdb"]},
    }))
    .map_err(refused)
}

/// One disc of the data: its files, the release folder it is in, and the folder of its film or show.
struct Entry {
    record: PathBuf,
    release: PathBuf,
    work: PathBuf,
}

impl Entry {
    /// The disc's place below `dir` with `/` between the folders, without the file ending.
    fn shown(&self, dir: &Path) -> String {
        let path = self.record.with_extension("");
        let below = path.strip_prefix(dir).unwrap_or(&path);
        below.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
    }

    /// The film's or show's `metadata.json`; None when it is not there or cannot be read.
    fn media(&self) -> Option<DiscDbMedia> {
        metadata(&std::fs::read_to_string(self.work.join("metadata.json")).ok()?, "metadata.json").ok()
    }
}

/// Every disc record below `dir`, sorted, and how many folders could not be listed; Err when `dir` cannot be.
fn entries(dir: &Path) -> std::io::Result<(Vec<Entry>, usize)> {
    let (found, unreadable) = records_below(dir)?;
    let entries = found.into_iter().filter_map(|record| {
        let release = record.parent()?.to_path_buf();
        let work = release.parent()?.to_path_buf();
        Some(Entry { record, release, work })
    });
    Ok((entries.collect(), unreadable))
}

/// What is left out of the counts, by reason.
#[derive(Default)]
struct LeftOut {
    no_log: usize,
    unreadable: usize,
    no_match: usize,
    no_metadata: usize,
}

impl LeftOut {
    fn add(&mut self, why: Skipped) {
        match why {
            Skipped::NoLog => self.no_log += 1,
            Skipped::Unreadable => self.unreadable += 1,
            Skipped::NoMatch => self.no_match += 1,
        }
    }

    fn line(&self) -> String {
        format!(
            "skipped: {} no scan log, {} unreadable, {} no title matched, {} no metadata",
            self.no_log, self.unreadable, self.no_match, self.no_metadata
        )
    }
}

/// Every disc below `dir` as `read` reads it, with the counts of those it does not. `read` gets the disc's log, its
/// record's text, its film's or show's media and its entry.
fn read_all<T>(
    dir: &Path,
    read: impl Fn(&str, &str, &DiscDbMedia, &Entry) -> Result<T, Skipped>,
) -> std::io::Result<(Vec<(Entry, T)>, LeftOut)> {
    let (entries, unreadable) = entries(dir)?;
    let mut left_out = LeftOut { unreadable, ..LeftOut::default() };
    let mut discs = Vec::new();
    for entry in entries {
        let Some(media) = entry.media() else {
            left_out.no_metadata += 1;
            continue;
        };
        match read_disc(&entry.record).and_then(|(log, json)| read(&log, &json, &media, &entry)) {
            Ok(disc) => discs.push((entry, disc)),
            Err(why) => left_out.add(why),
        }
    }
    Ok((discs, left_out))
}

/// A name's letters and digits only, lower-case: spec 8.1's folding with the spaces out too, so that `Spider-Man` and
/// `Spider Man` are one name.
fn letters(name: &str) -> String {
    fold_name(name).replace(' ', "")
}

/// The plan lazymkv makes of a disc today: default settings, no library, nothing remembered or answered.
fn plan_today(disc: &Disc, lookups: LookupInputs<'_>) -> Option<Plan> {
    plan(&PlanInputs {
        disc,
        fingerprint: None,
        disc_id: None,
        lookups,
        remembered: None,
        overrides: None,
        earlier: None,
        sessions: &[],
        library: &Default::default(),
        settings: &Settings::default(),
    })
    .ok()
}

/// True when nothing in the plan asks the owner anything: no review reason, and both confidences at the threshold.
fn asks_nothing(plan: &Plan) -> bool {
    let threshold = Settings::default().auto_threshold;
    plan.reviews.is_empty() && plan.identity_confidence >= threshold && plan.title_confidence >= threshold
}

/// `lazymkv-dev guards <verb> <dir> ...`.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let refused = |err: &mut dyn Write, message: &str| usage_error(err, "guards", USAGE, message);
    let mut args = Args::new(args, &["--list", "--answers"]);
    let list = args.switch("--list");
    let answers = match args.flag("--answers") {
        Ok(answers) => answers,
        Err(message) => return refused(err, &message),
    };
    let words = match args.positionals() {
        Ok(words) => words,
        Err(message) => return refused(err, &message),
    };
    let [verb, dir] = words.as_slice() else {
        return refused(err, "expected films, episodes or fetch and one folder");
    };
    let dir = Path::new(dir);
    let unreadable = |err: &mut dyn Write, folder: &Path| {
        let _ = writeln!(err, "guards: cannot read the folder {}", folder.display());
        2
    };
    let done = match (verb.as_str(), answers.as_deref().map(Path::new)) {
        ("films", None) => films::report(dir, list, out),
        ("films", Some(_)) => return refused(err, "films takes no --answers"),
        ("episodes", Some(answers)) if !answers.is_dir() => return unreadable(err, answers),
        ("episodes", Some(answers)) => episodes::report(dir, answers, list, out),
        ("fetch", Some(answers)) => fetch::fetch(ctx, dir, answers, out, err),
        ("episodes" | "fetch", None) => return refused(err, "--answers is needed"),
        _ => return refused(err, "expected films, episodes or fetch"),
    };
    done.unwrap_or_else(|_| unreadable(err, dir))
}
