//! The measuring passes of one title as a decision meets them (the what-to-keep design, part 10; KP4-R6 to KP4-R8).
//! `passes.json` says which passes the title needed when it was measured. `title_passes` makes the same table again for
//! the plan that the title is decided with, since a name found late or an answer in review can change it. The decision
//! reads the results of the passes that are due now and of no other, so neither the tuning evidence nor an older
//! measure changes what is kept. A due pass without a result is asked about (`missing`). The rules from before the
//! choices know none of this: they read all that is there.

use std::collections::BTreeMap;
use std::path::Path;

use lazymkv_core::audio::rule::Only;
use lazymkv_core::keep::{
    asked_about, ChecksumsEntry, Entry, LevelsEntry, MissingPass, Pass, PassesFile, PASSES_FILE, PASSES_FORM,
};
use lazymkv_core::recording::{decode_text, Encoding, Errors, PathKey, Tree};
use lazymkv_core::settings::Settings;
use lazymkv_core::tracks::subtitle::unsettled;

use crate::cmd::decide::{
    audio_section, gathered, level_folders, no_text_entry, subtitle_section, undecided, AudioEntry, DecideInputs,
    FileFacts, Gathered, PlanEntry, SubtitleEntry, NO_PLAN,
};
use crate::evidence::Recording;

/// Why a file whose tracks are not those of the listing needs no measure (KP4-R8): no result would be of a known track.
/// Its job is held for that already.
const OTHER_TRACKS: &str = "the file's tracks do not match the disc's listing";

/// Why a level folder is not read beside one that answers all that was asked: its verdicts could be other ones.
const NOT_ALL_ASKED: &str = "not every track that was asked for was measured here";

/// The passes that measure a title's file. The menu map is made for the disc.
const MEASURED: [Pass; 3] = [Pass::Levels, Pass::Checksums, Pass::Subtitles];

/// What the decision document says of the passes, its last key, so that a missing measure is never read as an empty
/// track. The what-to-keep design, part 10.3.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PassWords {
    pub levels: String,
    pub checksums: String,
    pub subtitles: String,
}

impl PassWords {
    /// None in the rules from before the choices, and for a title that has no table (`title_passes`).
    pub(crate) fn of(inputs: &DecideInputs) -> Option<PassWords> {
        let now = inputs.now.as_ref()?;
        let words = |pass| words_on(pass, inputs, now).to_string();
        Some(PassWords {
            levels: words(Pass::Levels),
            checksums: words(Pass::Checksums),
            subtitles: words(Pass::Subtitles),
        })
    }
}

/// What became of a pass, for the table of the plan that the title is decided with.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    /// It is due, and its results are read.
    Ran,
    /// It is not due, and it left nothing.
    Skipped,
    /// It is due, and no result answers all that is asked.
    Missing,
    /// It is not due, and its results are there.
    ForEvidence,
}

impl Outcome {
    fn words(self) -> &'static str {
        match self {
            Outcome::Ran => "ran",
            Outcome::Skipped => "skipped: nothing it finds can change what is kept",
            Outcome::Missing => "due, but not measured: asked about instead",
            Outcome::ForEvidence => "ran for the tuning evidence only, not read",
        }
    }
}

/// The words on a pass. A missing one that leaves nothing to ask is not asked about: the user's words on the tracks
/// settle it, or it was due for the menu, which tells no two of the tracks apart (KP4-E21, KP4-E24).
fn words_on(pass: Pass, inputs: &DecideInputs, now: &PassesFile) -> &'static str {
    let outcome = outcome(pass, inputs, now);
    if outcome != Outcome::Missing {
        return outcome.words();
    }
    match without_a_question(pass, inputs) {
        Some(NoQuestion::Settled) => "due, but not measured: your answers settle it",
        Some(NoQuestion::NotNamed) => Outcome::Skipped.words(),
        None => outcome.words(),
    }
}

/// `inputs.audio` has to be there for the levels. A checksum or an index that does not read counts as a result, so that
/// the decision stops with its error, as it did before.
fn outcome(pass: Pass, inputs: &DecideInputs, now: &PassesFile) -> Outcome {
    let is_there = match pass {
        Pass::Levels => !inputs.audio.is_empty(),
        Pass::Checksums => inputs.file.level_md5.as_ref().map_or(true, |read| read.iter().any(is_checksum)),
        Pass::Subtitles => !matches!(inputs.file.subs_index, Ok(None)),
        Pass::MenuMap => false,
    };
    let is_whole = match pass {
        Pass::Levels => inputs.audio.iter().any(|entry| answers_all(entry, &now.levels)),
        Pass::Checksums => every_sound_track_has_a_checksum(inputs),
        Pass::Subtitles | Pass::MenuMap => is_there,
    };
    match (now.due(pass), is_whole && is_covered(pass, inputs, now)) {
        (true, true) => Outcome::Ran,
        (true, false) => Outcome::Missing,
        (false, _) if is_there => Outcome::ForEvidence,
        (false, _) => Outcome::Skipped,
    }
}

/// Whether the pass was run for all that `now` asks of it. A recording has no `passes.json`, and what is there counts.
fn is_covered(pass: Pass, inputs: &DecideInputs, now: &PassesFile) -> bool {
    match &inputs.measured {
        Ok(Some(measured)) => measured.covers_pass(pass, now),
        Ok(None) => true,
        Err(_) => false,
    }
}

/// Whether a level folder's results are those of the asked main track and of every asked candidate.
fn answers_all(entry: &AudioEntry, asked: &LevelsEntry) -> bool {
    let AudioEntry::Results(folder) = entry else {
        return false;
    };
    let measured: Vec<i64> = folder.candidates.iter().filter_map(|candidate| track_of(&candidate.stream)).collect();
    asked.main.is_some()
        && folder.main.get("main").and_then(|text| track_of(text)) == asked.main
        && asked.candidates.iter().all(|candidate| measured.contains(candidate))
}

/// The file's track number that a level folder gives as `text`.
fn track_of(text: &str) -> Option<i64> {
    text.trim().parse().ok()
}

fn every_sound_track_has_a_checksum(inputs: &DecideInputs) -> bool {
    let Ok(read) = &inputs.file.level_md5 else {
        return true;
    };
    let mut sound = inputs.ident.tracks.iter().filter(|track| track.r#type == "audio");
    sound.all(|track| read.iter().any(|pair| pair.0 == Some(track.id) && is_checksum(pair)))
}

/// `-` or an empty text is no checksum, as in `md5_by_stream`.
fn is_checksum((_, digest): &(Option<i64>, Option<String>)) -> bool {
    digest.as_deref().is_some_and(|digest| !digest.is_empty() && digest != "-")
}

/// `<label>/passes.json`: None where there is none, as in a recording or a job from before the update. Err with
/// `<path>: <problem>` when it does not read; then nothing is known of what was measured.
pub fn read_passes(tree: &dyn Tree, label_dir: &PathKey) -> Result<Option<PassesFile>, String> {
    let path = label_dir.join(PASSES_FILE);
    if !tree.is_file(&path) {
        return Ok(None);
    }
    let read = tree.read(&path).map_err(|error| error.to_string()).and_then(|bytes| passes_of(&bytes));
    read.map(Some).map_err(|problem| format!("{}: {problem}", tree.display(&path)))
}

/// The table that the bytes of a passes.json hold. Err says why they do not read.
pub fn passes_of(bytes: &[u8]) -> Result<PassesFile, String> {
    let text = decode_text(bytes, Encoding::Utf8Sig, Errors::Strict)?;
    let passes: PassesFile = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if passes.form != PASSES_FORM {
        return Err(format!("its form is \"{}\", not \"{PASSES_FORM}\"", passes.form));
    }
    Ok(passes)
}

/// The table for the title and the plan of `inputs`, in the file's own track numbers. Nothing that was measured is
/// looked at. None in the rules from before the choices. Err where there is no plan, where a question on what to keep
/// is open, or with what stops the decision too. A track that the file lacks has the number -1, which no result has.
/// With agent mode off no menu map is made (`makes_no_map`), so neither that one nor anything for the menu alone is
/// due.
pub fn title_passes(inputs: &DecideInputs) -> Result<Option<PassesFile>, String> {
    let plan = match &inputs.plan {
        PlanEntry::Results(plan) => plan,
        PlanEntry::Skipped { skipped } => return Err(format!("{NO_PLAN}{skipped}")),
    };
    if plan.settings.answers()?.before_choices {
        return Ok(None);
    }
    let unmeasured = as_unmeasured(inputs);
    let found = gathered(&unmeasured, plan, &undecided(&unmeasured))?;
    Ok(Some(table_of(&found, makes_no_map(inputs, &plan.settings))))
}

/// `title_passes` of what is known of a title.
fn table_of(found: &Gathered<'_>, makes_no_map: bool) -> PassesFile {
    let passes = PassesFile::of(&found.answers, &found.table(), &|stream| file_track(found, stream));
    let passes = if makes_no_map { passes.without_menu() } else { passes };
    if found.report.tracks_ok {
        passes
    } else {
        PassesFile { menu_map: passes.menu_map, ..nothing_due(OTHER_TRACKS) }
    }
}

/// The file's number of a track, -1 where the file lacks it.
fn file_track(found: &Gathered<'_>, stream: u32) -> i64 {
    let pair = found.report.pairs.iter().find(|(each, _)| *each == stream);
    pair.and_then(|(_, track)| *track).unwrap_or(-1)
}

/// Whether agent mode is off for the title's job, which keeps the settings that it began with. A problem report leaves
/// the setting out. There a `passes.json` with something due for the menu says that it was on.
fn makes_no_map(inputs: &DecideInputs, settings: &Settings) -> bool {
    let waited = matches!(&inputs.measured, Ok(Some(measured)) if measured.waits_for_menu());
    settings.menu_agent_command.is_off() && !waited
}

/// `inputs` without anything that was measured. No pass is due in them, so no result is read.
fn as_unmeasured(inputs: &DecideInputs) -> DecideInputs {
    DecideInputs {
        audio: Vec::new(),
        subtitles: no_text_entry(),
        now: Some(nothing_due("")),
        ..inputs.clone()
    }
}

/// Why a due pass without a result asks nothing.
enum NoQuestion {
    /// The user has said what becomes of its tracks.
    Settled,
    /// Only the menu's word could raise a question, and it tells no two tracks that look the same apart.
    NotNamed,
}

/// Why a due pass without a result has no track left that the user is asked about. What was measured says nothing of
/// that, so it is not looked at. None where there is one, and where the title's facts do not read: the decision then
/// stops.
fn without_a_question(pass: Pass, inputs: &DecideInputs) -> Option<NoQuestion> {
    let PlanEntry::Results(plan) = &inputs.plan else {
        return None;
    };
    let unmeasured = as_unmeasured(inputs);
    let found = gathered(&unmeasured, plan, &undecided(&unmeasured)).ok()?;
    if !asked(pass, &found).streams.is_empty() {
        return None;
    }
    let is_settled = asked_about(pass, &found.answers, &found.table(), None).streams.is_empty();
    Some(if is_settled { NoQuestion::Settled } else { NoQuestion::NotNamed })
}

/// A table in which nothing is due.
pub fn nothing_due(why: &str) -> PassesFile {
    let entry = || Entry { due: false, why: why.to_string() };
    PassesFile {
        form: PASSES_FORM.to_string(),
        evidence: false,
        levels: LevelsEntry { due: false, why: why.to_string(), main: None, candidates: Vec::new() },
        checksums: ChecksumsEntry { due: false, why: why.to_string(), only_for_menu: false },
        subtitles: entry(),
        menu_map: entry(),
    }
}

/// The facts without those of a pass that is not due in `now`; without `now`, all of them. The levels are not among
/// them: they are the `audio` section's.
pub fn due_facts(facts: FileFacts, now: Option<&PassesFile>) -> FileFacts {
    let is_read = |pass| now.is_none_or(|now| now.due(pass));
    let mut facts = facts;
    if !is_read(Pass::Checksums) {
        facts.level_md5 = Ok(Vec::new());
    }
    if !is_read(Pass::Subtitles) {
        facts.subs_index = Ok(None);
        facts.packets = BTreeMap::new();
        facts.unread = Ok(Vec::new());
    }
    facts
}

/// The facts that the decision reads: those of the passes that are due now and have a result for it.
pub(crate) fn read_facts(inputs: &DecideInputs) -> FileFacts {
    let read = inputs.now.as_ref().map(|now| {
        let mut read = now.clone();
        read.checksums.due = outcome(Pass::Checksums, inputs, now) == Outcome::Ran;
        read.subtitles.due = outcome(Pass::Subtitles, inputs, now) == Outcome::Ran;
        read
    });
    due_facts(inputs.file.clone(), read.as_ref())
}

/// The due passes that have no result, as far as that leaves the user something to say (KP4-R7).
pub(crate) fn missing(inputs: &DecideInputs, found: &Gathered<'_>) -> Vec<MissingPass> {
    let Some(now) = &inputs.now else {
        return Vec::new();
    };
    let is_missing = |pass: &Pass| outcome(*pass, inputs, now) == Outcome::Missing;
    let missing = MEASURED.into_iter().filter(is_missing).map(|pass| asked(pass, found));
    missing.filter(|missing| !missing.streams.is_empty()).collect()
}

/// What a due pass without a result leaves to the user.
fn asked(pass: Pass, found: &Gathered<'_>) -> MissingPass {
    match pass {
        Pass::Subtitles => {
            let streams = unsettled(&found.title, &found.subtitles(), &found.answers);
            MissingPass { pass, streams, for_menu: false, both_named: false }
        }
        _ => asked_about(pass, &found.answers, &found.table(), Some(&found.named_by_the_menu())),
    }
}

/// Fills what follows from the plan of `inputs`: the table `now`, then the `audio` and `subtitles` sections, which read
/// what is due in it and say of the rest why not. Every builder of the inputs ends with it, once the plan is the one
/// that the title is decided with. `text` and `clear_max` are `subtitle_section`'s.
pub fn read_sections(inputs: &mut DecideInputs, rec: &Recording, text: Option<&Path>, clear_max: i64) {
    // An Err stops the decision too, which then gives it as its reason.
    inputs.now = title_passes(inputs).unwrap_or_default();
    let label = inputs.label.clone();
    let Some(now) = inputs.now.clone() else {
        inputs.audio = audio_section(rec, &label, None);
        inputs.subtitles = subtitle_section(rec, &label, text, clear_max);
        return;
    };
    let skipped =
        |folder: &str, why: &str| AudioEntry::Skipped { folder: folder.to_string(), skipped: why.to_string() };
    let asked = now.levels.main.filter(|_| is_covered(Pass::Levels, inputs, &now)).map(|main| Only {
        main,
        cands: now.levels.candidates.clone(),
        md5: outcome(Pass::Checksums, inputs, &now) == Outcome::Ran,
    });
    inputs.audio = match &asked {
        Some(asked) => audio_section(rec, &label, Some(asked)),
        None => level_folders(rec, &label).iter().map(|folder| skipped(folder.name(), "")).collect(),
    };
    if outcome(Pass::Levels, inputs, &now) != Outcome::Ran {
        let words = words_on(Pass::Levels, inputs, &now);
        for entry in &mut inputs.audio {
            // A folder that does not read keeps its own error.
            if let AudioEntry::Skipped { skipped, .. } = entry {
                *skipped = if skipped.is_empty() { words.to_string() } else { format!("{words} ({skipped})") };
            }
        }
    }
    inputs.subtitles = match outcome(Pass::Subtitles, inputs, &now) {
        Outcome::Ran => subtitle_section(rec, &label, text, clear_max),
        _ => SubtitleEntry::Skipped { skipped: words_on(Pass::Subtitles, inputs, &now).to_string() },
    };
    leave_out_unread(inputs, &now);
}

/// Leaves the results that the decision does not read out of the `audio` and `subtitles` sections, and says there why.
/// What a section says of a folder that gave no result stays.
pub(crate) fn leave_out_unread(inputs: &mut DecideInputs, now: &PassesFile) {
    let unread = |pass| (outcome(pass, inputs, now) != Outcome::Ran).then(|| words_on(pass, inputs, now));
    let [levels, subtitles] = [Pass::Levels, Pass::Subtitles].map(unread);
    for entry in &mut inputs.audio {
        let why = levels.or_else(|| (!answers_all(entry, &now.levels)).then_some(NOT_ALL_ASKED));
        let AudioEntry::Results(folder) = entry else {
            continue;
        };
        match why {
            Some(why) => {
                *entry = AudioEntry::Skipped { folder: folder.folder.clone(), skipped: why.to_string() };
            }
            // A verdict on a track that is not in question any more could raise a question.
            None => folder.candidates.retain(|candidate| {
                track_of(&candidate.stream).is_some_and(|track| now.levels.candidates.contains(&track))
            }),
        }
    }
    if let (Some(why), SubtitleEntry::Results(_)) = (subtitles, &inputs.subtitles) {
        inputs.subtitles = SubtitleEntry::Skipped { skipped: why.to_string() };
    }
}

#[cfg(test)]
mod recorded;
#[cfg(test)]
mod tests;
