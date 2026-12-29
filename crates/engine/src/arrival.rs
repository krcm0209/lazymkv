//! Arrivals (design part 5.4 steps 1 to 3): the wait for the volume, the fingerprint walk before any job exists, the
//! new job's recording, and the lookup chain's inputs read back from a job folder. No `makemkvcon` runs here, so no
//! arrival waits for another disc's phase (R-A4).

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_clients::ChainInputs;
use lazymkv_core::disc::{bdmt_candidates, bdmt_name};
use lazymkv_core::job::{Event, Failure, FailureClass};
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::lookup::tmdb::TmdbIdentity;
use lazymkv_core::plan::season::plan_seasons;
use lazymkv_core::plan::Plan;
use lazymkv_core::settings::Settings;
use lazymkv_core::snapshot::{disc_meta, unit_key_file, DiscMeta};
use lazymkv_platform::Host;
use lazymkv_tools::{list_files, snapshot, CancelToken};

use crate::menu_keep::{hand_over, keep_for_job};
use crate::owner::{panic_text, Msg, Outbox, StepResult, PANICKED};
use crate::review_store;
use crate::store::{remembered_file, Store, STATE_FILE};

/// How often the wait for a volume looks for its root (design part 5.4).
const READY_POLL: Duration = Duration::from_millis(100);

/// A fingerprinted arrival (design part 5.4 steps 1 and 2): the drive, the volume root, the drive's arrival number at
/// the time (a removal or a later arrival makes it stale), meta.json's values and the volume label. Def: T22. Use: T22,
/// T25.
#[derive(Clone, Debug)]
pub(crate) struct Arrival {
    /// The drive's ID.
    pub drive: String,
    /// The volume root the disc is read under.
    pub root: PathBuf,
    /// The drive's arrival number when the disc arrived.
    pub number: u64,
    /// meta.json's values, with a fingerprint.
    pub meta: DiscMeta,
    /// The volume label, empty when the host reads none.
    pub label: String,
}

/// An arrival that could not be fingerprinted: the drive, its arrival number as in `Arrival`, and why.
#[derive(Clone, Debug)]
pub(crate) struct FailedArrival {
    pub drive: String,
    pub number: u64,
    pub failure: ArrivalFailure,
}

/// Why an arrival could not be fingerprinted: the kind, which words the owner's message (`words::arrival_message`), and
/// the sentence for engine.log.
#[derive(Clone, Debug)]
pub(crate) struct ArrivalFailure {
    pub kind: ArrivalFailureKind,
    pub sentence: String,
}

/// What kept a disc from being fingerprinted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrivalFailureKind {
    /// The volume did not appear within `drive_ready_timeout_s`.
    NoFiles,
    /// The volume's files could not be listed.
    Unreadable,
    /// The volume holds no BDMV/STREAM or VIDEO_TS files.
    NotAFilmDisc,
}

/// Waits `settle`, waits up to `ready` for `root` to exist (polled every 100 ms), then `read_arrival`; sends the
/// outcome as `Msg::Arrival` (design part 5.4 step 1). A root still missing after `ready` fails with `the volume did
/// not appear within drive_ready_timeout_s (<n> s)`. Def: T22. Use: T22, T25.
pub(crate) fn spawn_arrival(
    drive: String,
    root: PathBuf,
    number: u64,
    settle: Duration,
    ready: Duration,
    host: Arc<dyn Host>,
    done: Sender<Msg>,
) {
    thread::spawn(move || {
        thread::sleep(settle);
        let deadline = Instant::now() + ready;
        while !root.exists() {
            if Instant::now() >= deadline {
                let sentence =
                    format!("the volume did not appear within drive_ready_timeout_s ({} s)", ready.as_secs());
                let failure = ArrivalFailure { kind: ArrivalFailureKind::NoFiles, sentence };
                let _ = done.send(Msg::Arrival(Err(FailedArrival { drive, number, failure })));
                return;
            }
            thread::sleep(READY_POLL);
        }
        let walked = read_arrival(&drive, &root, number, host.as_ref());
        let _ = done.send(Msg::Arrival(walked.map_err(|failure| FailedArrival { drive, number, failure })));
    });
}

/// Lists the volume, reads the unit key, `disc_meta` (design part 5.4 step 2). A failed walk gives `Unreadable` with
/// `the disc's fingerprint could not be computed: <io error>`; a fingerprint of None gives `NotAFilmDisc` with `the
/// disc's fingerprint could not be computed: the volume holds no BDMV/STREAM or VIDEO_TS files`. The label is the
/// host's, else empty. Def: T22. Use: T22, T25.
pub(crate) fn read_arrival(drive: &str, root: &Path, number: u64, host: &dyn Host) -> Result<Arrival, ArrivalFailure> {
    let failed = |kind, reason: String| {
        ArrivalFailure { kind, sentence: format!("the disc's fingerprint could not be computed: {reason}") }
    };
    let files = list_files(root).map_err(|error| failed(ArrivalFailureKind::Unreadable, error.to_string()))?;
    let unit_key = unit_key_file(&files).and_then(|file| fs::read(root.join(&file.path)).ok());
    let label = host.volume_label(root).unwrap_or_default();
    let meta = disc_meta(&files, &label, unit_key.as_deref(), host.now_unix());
    if meta.fingerprint.is_none() {
        let reason = "the volume holds no BDMV/STREAM or VIDEO_TS files".to_string();
        return Err(failed(ArrivalFailureKind::NotAFilmDisc, reason));
    }
    Ok(Arrival { drive: drive.to_string(), root: root.to_path_buf(), number, meta, label })
}

/// What the new job's recording needs to keep the disc's menu files (plan: agent mode step 3, KF-10, KF-14): the job's
/// own settings, the cancel token of the job's `Worker`, the store for job.log and the outbox for the note.
pub(crate) struct MenuKeeping {
    /// The settings the job started with; an off `menu_agent_command` keeps nothing.
    pub settings: Settings,
    /// The token `start_recording` put on the job's `Worker`; only the menu copy reads it (KF-14).
    pub cancel: CancelToken,
    /// For the job.log line.
    pub store: Arc<Store>,
    /// For the note's change, persisted with the transition the recording's result feeds.
    pub outbox: Outbox,
}

/// Writes the new job's recording with `tools::snapshot` (design part 5.4 steps 2 and 3: the `Fingerprint` that
/// `new_job` returns "is already done") and sends its `Msg::StepDone`: FingerprintDone, or
/// FingerprintFailed { Unknown } with the message `the disc's recording could not be written: <error>` when the
/// snapshot fails or its fingerprint differs from the arrival's. After a recording that was written, and before the
/// result is sent, the job keeps the disc's menu files as `menu_keep` says, which never changes the result (plan:
/// agent mode step 3, KF-10). Def: T22. Use: T22.
pub(crate) fn spawn_recording(
    job: String,
    generation: u64,
    arrival: Arrival,
    job_dir: PathBuf,
    captured_unix: u64,
    menu: MenuKeeping,
    done: Sender<Msg>,
) {
    thread::spawn(move || {
        let walked = panic::catch_unwind(AssertUnwindSafe(|| {
            snapshot(&arrival.root, &arrival.label, &job_dir, captured_unix)
        }));
        // R22.11: a panic is reported as the recording's failure, so the owner never waits for it.
        let written = walked
            .map_err(|payload| format!("{PANICKED}{}", panic_text(&*payload)))
            .and_then(|meta| meta.map_err(|error| error.to_string()))
            .and_then(|meta| match (&meta.fingerprint, &arrival.meta.fingerprint) {
                (now, then) if now == then => Ok(()),
                (now, then) => Err(format!(
                    "its fingerprint {} differs from the arrival's {}",
                    now.as_deref().unwrap_or("none"),
                    then.as_deref().unwrap_or("none")
                )),
            });
        if written.is_ok() {
            let report = keep_for_job(&arrival.root, &job_dir, &menu.settings, &menu.cancel);
            hand_over(report, &menu.cancel, |line| menu.store.job_log(&job, line), |edit| menu.outbox.edit(&job, edit));
        }
        let result = match written {
            Ok(()) => StepResult { event: Some(Event::FingerprintDone), message: None },
            Err(error) => StepResult {
                event: Some(Event::FingerprintFailed {
                    failure: Failure { class: FailureClass::Unknown, output: None },
                }),
                message: Some(format!("the disc's recording could not be written: {error}")),
            },
        };
        let _ = done.send(Msg::StepDone { job, generation, result });
    });
}

/// The lookup chain's inputs from a job folder: meta.json's `fingerprint`, `disc_id` and `volume_label`, and the
/// `<di:name>` of the first of `bdmt_candidates` under `nav/BDMV/META/DL/` (design part 5.4 step 1, spec 8.1). The name
/// is `disc_name(bdmt, Some(volume_label))`. The kind and the seasons are those of the plan in the job's state.json
/// (`plan.kind`, `plan_seasons`; T42-R14, T42-R3); with no plan yet, or a state.json that does not read, they are None
/// and empty. An unreadable meta.json, or one without a `fingerprint`, is an Err naming meta.json. Def: T22. Use: T23,
/// T24, T25, phase 4 pull request 2.
pub(crate) fn chain_inputs(job_dir: &Path) -> Result<ChainInputs, String> {
    let path = job_dir.join("meta.json");
    let shown = path.display();
    let bytes = fs::read(&path).map_err(|error| format!("{shown}: {error}"))?;
    let meta: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| format!("{shown}: {error}"))?;
    let fingerprint =
        meta["fingerprint"].as_str().ok_or_else(|| format!("{shown}: no fingerprint"))?.to_string();
    let disc_id = meta["disc_id"].as_str().map(str::to_string);
    let dl = job_dir.join("nav").join("BDMV").join("META").join("DL");
    let names: Vec<String> = fs::read_dir(&dl)
        .map(|entries| {
            let names = entries.filter_map(|entry| entry.ok()).map(|entry| entry.file_name());
            names.map(|name| name.to_string_lossy().into_owned()).collect()
        })
        .unwrap_or_default();
    let bdmt = bdmt_candidates(&names)
        .first()
        .and_then(|first| fs::read(dl.join(first)).ok())
        .and_then(|bytes| bdmt_name(&String::from_utf8_lossy(&bytes)));
    let name = disc_name(bdmt.as_deref(), meta["volume_label"].as_str());
    let plan = job_plan(job_dir);
    let kind = plan.as_ref().map(|plan| plan.kind);
    let plan_seasons = plan.as_ref().map(plan_seasons).unwrap_or_default();
    Ok(ChainInputs { fingerprint, disc_id, name, remembered: None, reviewed: None, kind, plan_seasons })
}

/// The plan in the job folder's state.json; None when the job has none yet or the file does not read. The engine's
/// local job folder only.
fn job_plan(job_dir: &Path) -> Option<Plan> {
    let bytes = fs::read(job_dir.join(STATE_FILE)).ok()?;
    let mut record: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value(record.get_mut("plan")?.take()).ok()
}

/// The identity the owner chose, from the answers of the job's `review.json` (T34-R14), read with the engine's own
/// reader of that file (`review_store::read`). None when the file is absent or holds no identity; Err is the reader's
/// sentence for a file that cannot be read. The engine's local job folder only: never a share. Def: T34-9. Use: T34-9.
pub(crate) fn reviewed_identity(job_dir: &Path) -> Result<Option<TmdbIdentity>, String> {
    Ok(review_store::read(job_dir)?.and_then(|file| file.overrides.identity))
}

/// `chain_inputs` with the reviewed identity (T34-R14: the identity in the job's `review.json`), and the remembered
/// identity (Ruling T4-R6): the job's own `remembered.json` when it reads Ok(Some) (the copy Plan applied, V14), else
/// the data folder's `remembered/<fingerprint>.json`; an Err from either gives None and the engine.log line `<id>: the
/// remembered decision is refused: <reason>` (Plan's line in `steps.rs`), `<id>` being the job folder's name. Both
/// files are read on the calling thread, which is a round's worker thread, from the engine's local job folder and data
/// folder. Err is chain_inputs' sentence, or the reader's sentence of a `review.json` that cannot be read (T34-E29, as
/// `refreshed_plan` gives it, T34-E20), so the round does not run and cannot write another film's record over the
/// reviewed one. Def: T4-5, T34-9. Use: T4-5, T34-9.
pub(crate) fn round_inputs(job_dir: &Path, store: &Store) -> Result<ChainInputs, String> {
    let mut inputs = chain_inputs(job_dir)?;
    let id = || job_dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    inputs.reviewed = reviewed_identity(job_dir)?;
    let read = match remembered_file(&job_dir.join("remembered.json"), &inputs.fingerprint) {
        Ok(None) => store.remembered(&inputs.fingerprint),
        read => read,
    };
    inputs.remembered = match read {
        Ok(read) => read.map(|(remembered, _)| remembered.tmdb),
        Err(error) => {
            store.log(&format!("{}: the remembered decision is refused: {error}", id()));
            None
        }
    };
    Ok(inputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::lookup::name::NameSource;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use std::fs;
    use std::sync::Arc;

    use crate::store::Store;
    use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};

    #[test]
    fn a_bdmt_name_wins_over_the_volume_label_for_the_search() {
        let job = Scratch::new("bdmt");
        job.write("meta.json", r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":"DEF","file_count":5,"total_bytes":1,"captured_unix":7}"#);
        job.write("nav/BDMV/META/DL/bdmt_fra.xml", "<di:name>Film Synthétique</di:name>");
        job.write("nav/BDMV/META/DL/bdmt_eng.xml", "<di:name>Synthetic Movie</di:name>");
        let inputs = chain_inputs(&job.0).unwrap();
        assert_eq!((inputs.fingerprint.as_str(), inputs.disc_id.as_deref()), ("ABC", Some("DEF")));
        let name = inputs.name.unwrap();
        assert_eq!((name.raw.as_str(), name.source), ("Synthetic Movie", NameSource::Bdmt));
    }

    #[test]
    fn without_a_bdmt_file_the_volume_label_names_the_disc() {
        let job = Scratch::new("label");
        job.write("meta.json", r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"file_count":5,"total_bytes":1,"captured_unix":7}"#);
        let inputs = chain_inputs(&job.0).unwrap();
        assert_eq!(inputs.disc_id, None);
        assert_eq!(inputs.name.unwrap().source, NameSource::VolumeLabel);
    }

    const META: &str = r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"file_count":5,"total_bytes":1,"captured_unix":7}"#;

    fn remembered_text(fingerprint: &str, id: i64) -> String {
        format!(r#"{{"format":"lazymkv remembered v1","fingerprint":"{fingerprint}","tmdb":{{"kind":"movie","id":{id}}},"titles":[]}}"#)
    }

    fn movie(id: i64) -> Option<TmdbIdentity> {
        Some(TmdbIdentity { kind: TmdbKind::Movie, id })
    }

    #[test]
    fn a_round_takes_the_jobs_remembered_copy_first_then_the_data_folders() {
        let data = Scratch::new("round-data");
        let store = Store::new(data.0.clone(), Arc::new(|| 7), None);
        let job = Scratch::new("round-job");
        job.write("meta.json", META);
        assert_eq!(round_inputs(&job.0, &store).unwrap().remembered, None);
        data.write("remembered/ABC.json", &remembered_text("ABC", 2));
        assert_eq!(round_inputs(&job.0, &store).unwrap().remembered, movie(2));
        job.write("remembered.json", &remembered_text("ABC", 1));
        let inputs = round_inputs(&job.0, &store).unwrap();
        assert_eq!(inputs.remembered, movie(1));
        let plain = chain_inputs(&job.0).unwrap();
        assert_eq!((inputs.fingerprint, inputs.disc_id, inputs.name), (plain.fingerprint, plain.disc_id, plain.name));
    }

    #[test]
    fn round_inputs_take_the_reviewed_identity_from_the_jobs_answers() {
        let data = Scratch::new("round-reviewed-data");
        let store = Store::new(data.0.clone(), Arc::new(|| 7), None);
        let job = Scratch::new("round-reviewed-job");
        job.write("meta.json", META);
        data.write("remembered/ABC.json", &remembered_text("ABC", 2));
        assert_eq!(round_inputs(&job.0, &store).unwrap().reviewed, None);
        job.write(
            "review.json",
            r#"{"format":"lazymkv review v1","overrides":{"identity":{"kind":"movie","id":5}},"reviews":[]}"#,
        );
        let inputs = round_inputs(&job.0, &store).unwrap();
        assert_eq!((inputs.reviewed, inputs.remembered), (movie(5), movie(2)));
        // A file that cannot be read is the reader's Err (T34-E29), so the round does not run, and engine.log has no
        // line about it.
        job.write("review.json", "not json");
        let refused = round_inputs(&job.0, &store).map(|_| ()).unwrap_err();
        let shown = job.0.join("review.json").display().to_string();
        assert!(refused.starts_with(&format!("{shown}: ")), "{refused}");
        let log = fs::read_to_string(data.0.join("engine.log")).unwrap_or_default();
        assert!(!log.contains("the answers are not read"), "{log}");
    }

    #[test]
    fn a_remembered_file_for_another_disc_is_refused_and_the_round_has_none() {
        let data = Scratch::new("round-refused-data");
        let store = Store::new(data.0.clone(), Arc::new(|| 7), None);
        let job = Scratch::new("round-refused-job");
        job.write("meta.json", META);
        data.write("remembered/ABC.json", &remembered_text("FFFF", 2));
        assert_eq!(round_inputs(&job.0, &store).unwrap().remembered, None);
        let id = job.0.file_name().unwrap().to_str().unwrap();
        let path = data.0.join("remembered").join("ABC.json");
        let line = format!("{id}: the remembered decision is refused: {}: it remembers the disc FFFF, not this disc (ABC)", path.display());
        let log = fs::read_to_string(data.0.join("engine.log")).unwrap();
        assert!(log.contains(&line), "{log}");
    }
}
