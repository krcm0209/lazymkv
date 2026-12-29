//! The check a `refinalise` runs before anything is saved (phase 3 design, part 7; rulings T33-R3, T33-R15): whether
//! a filed job's rip is still there to be filed again. The retention test is the cleanup's own (`retention_ended`), and
//! the staging share is read on a worker thread only (`spawn_check`), never on the owner thread. Def: T33-12.

use std::fs;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use lazymkv_core::job::State;
use lazymkv_core::record::{JobRecord, TitleRecord, TuningCopy};
use lazymkv_core::remembered::{Overrides, TitleRole};
use lazymkv_core::review_doc::RipCheck;
use lazymkv_core::settings::configured_root;
use lazymkv_platform::{Reach, ShareConnector};

use crate::cleanup::DAY_SECONDS;
use crate::owner::{panic_text, JobContext};
use crate::steps::{has_staged_file, mkv_files, staged_dir_of};

/// What the worker found of a filed job's rip (ruling T33-R3). Def: T33-12.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RipState {
    /// Each title's folder holds one ripped file.
    Kept,
    /// The staging share did not answer, no staging root is set, or a title folder could not be read: why.
    Unanswered(String),
    /// `folder` is the first title folder that is not there or holds no ripped file, as shown.
    Gone { folder: String, kept_until_unix: Option<u64> },
    /// The record says the rip was deleted early to make room for another job, at `on_unix` (T35-R24).
    DeletedEarly { on_unix: u64 },
}

impl RipState {
    /// The sheet's view of this state (`review_doc::RipCheck`).
    pub(crate) fn check(&self) -> RipCheck<'_> {
        match self {
            RipState::Kept => RipCheck::Kept,
            RipState::Unanswered(why) => RipCheck::Unanswered(why),
            RipState::Gone { kept_until_unix, .. } => RipCheck::Gone { kept_until_unix: *kept_until_unix },
            RipState::DeletedEarly { on_unix } => RipCheck::DeletedEarly { on_unix: *on_unix },
        }
    }
}

/// `filed_unix` plus `retention_days` days, when the cleanup would delete the job's rip at `now_unix`: the job is
/// Filed with a `filed_unix`, `now_unix` is later than that end, and its dataset copy is not pending (design part 5.9,
/// S40; C2). `cleanup::retention_due` is this being Some, so the two cannot differ. Def: T33-12.
pub(crate) fn retention_ended(record: &JobRecord, retention_days: u32, now_unix: u64) -> Option<u64> {
    let ended = record.filed_unix?.saturating_add(u64::from(retention_days) * DAY_SECONDS);
    let due = record.state == State::Filed && now_unix > ended && record.tuning_copy != Some(TuningCopy::Pending);
    due.then_some(ended)
}

/// Runs on a worker thread. A record whose `rip_deleted_unix` is set is `DeletedEarly` with that second, before any
/// share is asked (T35-R24). Otherwise: `reach` of the staging root, then one `.mkv` in the title's staging folder,
/// `staged_dir` (`<staging>/<id>/extract/<key>/` for a title extracted from the copy, `<staging>/<id>/rip/<key>/`
/// otherwise, T36-R18), per title that has one (`has_staged_file`: in copy mode a title not wanted and never
/// extracted has none, T36-R29, T36-E21). An unset staging root is `Unanswered("staging_root is unset")`, a root
/// that does not answer is `Unanswered` with its reason, and the first title folder that is not there (read without
/// following a link) or that does not hold exactly one ripped file (`mkv_files`) is `Gone`, with `retention_ended`'s
/// value. A title folder that cannot be read or listed for any other reason is `Unanswered` with the error's text,
/// `<folder>: <error>`. A folder that reads as not found is `Gone` only when `reach` of the staging root still
/// answers, because Windows reports a dropped share as "not found" (T35-R15); otherwise it is `Unanswered` with the
/// share's reason. An extra's rip is not asked for: the movie is filed again without it (the what-to-keep design, part
/// 9.5). It is for a title among `named`, the ones that the answers make a main title (`named_main`).
/// Def: T33-12. Changed: T35-4, T35-10, T36-10.
pub(crate) fn rip_state(job: &JobContext, named: &[u32], shares: &dyn ShareConnector, now_unix: u64) -> RipState {
    if let Some(on_unix) = job.record.rip_deleted_unix {
        return RipState::DeletedEarly { on_unix };
    }
    let Some(root) = configured_root(job.settings.staging_root.as_deref()) else {
        return RipState::Unanswered("staging_root is unset".to_string());
    };
    if let Reach::Unreachable(why) = shares.reach(root) {
        return RipState::Unanswered(why);
    }
    let plan = job.record.plan.as_ref();
    let is_main = |title: &&TitleRecord| {
        named.contains(&title.scan_title) || !plan.is_some_and(|plan| plan.is_extra(&title.key))
    };
    for title in job.record.titles.iter().filter(is_main).filter(|title| has_staged_file(plan, title)) {
        let dir = staged_dir_of(root, &job.record.id, plan, title);
        let listed = match fs::symlink_metadata(&dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Reach::Unreachable(why) = shares.reach(root) {
                    return RipState::Unanswered(why);
                }
                None
            }
            Err(error) => return RipState::Unanswered(format!("{}: {error}", dir.display())),
            Ok(_) => Some(mkv_files(&dir)),
        };
        match listed {
            Some(Ok(files)) if files.len() == 1 => {}
            Some(Err(why)) => return RipState::Unanswered(why),
            None | Some(Ok(_)) => {
                let kept_until_unix = retention_ended(&job.record, job.settings.retention_days, now_unix);
                return RipState::Gone { folder: dir.display().to_string(), kept_until_unix };
            }
        }
    }
    RipState::Kept
}

/// The scan titles that `answers` make a main title: the film, a version of it or an episode. Each is read and remuxed
/// again when the job is filed again, also one that was an extra until now, so each needs its rip.
pub(crate) fn named_main(answers: &Overrides) -> Vec<u32> {
    let is_main = |role: &TitleRole| {
        matches!(role, TitleRole::Feature | TitleRole::Cut { .. } | TitleRole::Episodes { .. })
    };
    answers.titles.iter().filter(|entry| is_main(&entry.role)).map(|entry| entry.title).collect()
}

/// `rip_state` on a thread of its own, its answer handed to `reply`. A panic is answered as `Unanswered` with its
/// text, so the owner always hears of the check's end. The owner keeps the handle and does not wait for it at a stop:
/// it only reads, and a share can stall a read (design part 4.4). Def: T33-12.
pub(crate) fn spawn_check(
    job: JobContext,
    named: Vec<u32>,
    shares: Arc<dyn ShareConnector>,
    now_unix: u64,
    reply: impl FnOnce(RipState) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || reply(checked_rip(&job, &named, shares.as_ref(), now_unix)))
}

/// `rip_state` with a panic answered as `Unanswered` with its text: `spawn_check`'s work, and the second half of a
/// fix-after's worker that fetched an identity's record first (ruling T34-R11). Def: T33-12 (from `spawn_check`).
/// Use: phase 3 pull request 4, Task 11.
pub(crate) fn checked_rip(job: &JobContext, named: &[u32], shares: &dyn ShareConnector, now_unix: u64) -> RipState {
    let checked = panic::catch_unwind(AssertUnwindSafe(|| rip_state(job, named, shares, now_unix)));
    checked.unwrap_or_else(|payload| RipState::Unanswered(format!("the check panicked: {}", panic_text(&*payload))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::{retention_due, CleanupJob};
    use lazymkv_clients::LookupBook;
    use lazymkv_core::job::{FailureClass, Held};
    use lazymkv_core::profile::JOB_PROFILE_FILE;
    use lazymkv_core::record::JOB_FORMAT;
    use lazymkv_core::remembered::TitleOverrideEntry;
    use lazymkv_core::review::{Note, Noted};
    use lazymkv_core::settings::Settings;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeShares;
    use std::sync::Mutex;

    const NOW: u64 = 1_792_800_000;
    const DAY: u64 = 86_400;
    const ID: &str = "0000000000000000000000000000000a-1";

    fn title(key: &str) -> TitleRecord {
        TitleRecord {
            key: key.to_string(), scan_title: 0, rip_index: Some(0), attempts: 1, verified: true, verify_failures: 0,
            read_errors: vec![], rip_reviews: vec![], decision: None, filed: None, in_library: None,
            rip_started_ms: None,
            copy_index: None,
            read_failures: 0,
            left_out: None,
        }
    }

    fn record(state: State, filed_unix: Option<u64>, keys: &[&str]) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(), id: ID.to_string(), fingerprint: "0".repeat(31) + "A", disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1, state, message: None, rip_again: false,
            profile: JOB_PROFILE_FILE.to_string(), plan: None, titles: keys.iter().map(|key| title(key)).collect(),
            filed_unix, collisions: vec![], notes: vec![], tuning_copy: None, rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    /// `retention_ended`, asserting that the cleanup's `retention_due` says the same.
    fn ended(record: &JobRecord, now: u64) -> Option<u64> {
        let job = CleanupJob {
            id: record.id.clone(), record: record.clone(), staging_root: None, library_roots: vec![], tuning_root: None,
            retention_days: 7, lookups: Arc::new(Mutex::new(LookupBook::default())),
        };
        let ended = retention_ended(record, 7, now);
        assert_eq!(retention_due(&job, now), ended.is_some(), "the cleanup and the check differ: {record:?}");
        ended
    }

    fn context(record: JobRecord, staging_root: Option<String>) -> JobContext {
        let settings = Settings { staging_root, ..Settings::default() };
        JobContext {
            record, job_dir: "/nowhere".into(), settings, drive_root: None,
            lookups: Arc::new(Mutex::new(LookupBook::default())), generation: 0,
        }
    }

    /// The cases of the cleanup's `retention_is_due_only_for_a_filed_job_older_than_its_days_without_a_pending_copy`:
    /// the retention ends, on `filed_unix` plus its days, exactly when the cleanup would delete the rip.
    #[test]
    fn the_retention_ends_when_the_cleanup_would_delete_the_rip() {
        let filed_at = NOW - 7 * DAY - 1;
        let mut filed = record(State::Filed, Some(filed_at), &["t00"]);
        assert_eq!(ended(&filed, NOW), Some(filed_at + 7 * DAY));
        filed.filed_unix = Some(NOW - 7 * DAY);
        assert_eq!(ended(&filed, NOW), None, "exactly its retention is not older");
        filed.filed_unix = Some(filed_at);
        filed.tuning_copy = Some(TuningCopy::Pending);
        assert_eq!(ended(&filed, NOW), None, "a pending copy holds the staging data");
        filed.tuning_copy = Some(TuningCopy::Done);
        filed.notes.push(Noted { note: Note::TuningEvidencePending, stream: None, detail: String::new() });
        assert_eq!(ended(&filed, NOW), Some(filed_at + 7 * DAY), "the note holds nothing once the copy landed");
        let held = State::NeedsReview { held: Held::DispositionGate };
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) };
        for state in [held, failed, State::Ripping] {
            assert_eq!(ended(&record(state, Some(NOW - 30 * DAY), &["t00"]), NOW), None);
        }
        assert_eq!(ended(&record(State::Filed, None, &["t00"]), NOW), None);
    }

    #[test]
    fn a_title_folder_without_a_ripped_file_is_gone_naming_it() {
        let s = Scratch::new("refile-gone");
        s.write(&format!("staging/{ID}/rip/t00/a.mkv"), "a");
        s.write(&format!("staging/{ID}/rip/t01/b.txt"), "b");
        let root = s.0.join("staging").display().to_string();
        let shares = FakeShares::new();
        let job = context(record(State::Filed, Some(NOW - DAY), &["t00", "t01"]), Some(root.clone()));
        let second = s.0.join("staging").join(ID).join("rip").join("t01").display().to_string();
        let gone = rip_state(&job, &[], &shares, NOW);
        assert_eq!(gone, RipState::Gone { folder: second.clone(), kept_until_unix: None });
        // Past its retention, the day it ended is given with the folder.
        let gone = rip_state(&job, &[], &shares, NOW + 7 * DAY);
        assert_eq!(gone, RipState::Gone { folder: second, kept_until_unix: Some(NOW + 6 * DAY) });
        // A folder that is not there at all is gone too, and the first such folder is named.
        let missing = context(record(State::Filed, Some(NOW), &["t02", "t00"]), Some(root.clone()));
        let third = s.0.join("staging").join(ID).join("rip").join("t02").display().to_string();
        assert_eq!(rip_state(&missing, &[], &shares, NOW), RipState::Gone { folder: third, kept_until_unix: None });
        // Two ripped files in one folder are not the one the title's file phase reads.
        s.write(&format!("staging/{ID}/rip/t01/b.mkv"), "b");
        assert_eq!(rip_state(&job, &[], &shares, NOW), RipState::Kept);
        s.write(&format!("staging/{ID}/rip/t01/c.mkv"), "c");
        assert!(matches!(rip_state(&job, &[], &shares, NOW), RipState::Gone { .. }));
    }

    /// The what-to-keep design, part 9.5: the movie is filed again without its extras, so an extra whose rip is gone
    /// does not make the movie's rip gone.
    #[test]
    fn an_extra_whose_rip_is_gone_does_not_stop_the_movie() {
        let s = Scratch::new("refile-extra");
        s.write(&format!("staging/{ID}/rip/t00-00800/a.mkv"), "a");
        let root = s.0.join("staging").display().to_string();
        let mut filed = record(State::Filed, Some(NOW), &["t00-00800", "t01-00901"]);
        filed.plan = Some(crate::space::tests::plan_with_an_extra());
        filed.titles[1].scan_title = 1;
        let kept = context(filed.clone(), Some(root.clone()));
        assert_eq!(rip_state(&kept, &[], &FakeShares::new(), NOW), RipState::Kept);
        // An answer that makes the extra a main title needs its rip.
        let extra = s.0.join("staging").join(ID).join("rip").join("t01-00901").display().to_string();
        assert_eq!(rip_state(&kept, &[0], &FakeShares::new(), NOW), RipState::Kept);
        let missing = rip_state(&kept, &[0, 1], &FakeShares::new(), NOW);
        assert_eq!(missing, RipState::Gone { folder: extra, kept_until_unix: None });
        // The movie's own rip is asked for as before.
        fs::remove_dir_all(s.0.join("staging").join(ID).join("rip").join("t00-00800")).unwrap();
        s.write(&format!("staging/{ID}/rip/t01-00901/a.mkv"), "a");
        let gone = rip_state(&context(filed, Some(root)), &[], &FakeShares::new(), NOW);
        assert!(matches!(gone, RipState::Gone { .. }), "{gone:?}");
    }

    /// The film, its versions and the episodes are main titles, and an extra and a title that is not wanted are none.
    #[test]
    fn the_answers_name_the_film_its_versions_and_the_episodes_as_main_titles() {
        let roles = [
            TitleRole::Extra,
            TitleRole::Feature,
            TitleRole::Ignored,
            TitleRole::Cut { edition: "Extended Cut".to_string() },
            TitleRole::Episodes { season: 1, episodes: vec![1] },
        ];
        let titles = (0u32..).zip(roles).map(|(title, role)| TitleOverrideEntry { title, role }).collect();
        assert_eq!(named_main(&Overrides { titles, ..Overrides::default() }), [1, 3, 4]);
        assert_eq!(named_main(&Overrides::default()), Vec::<u32>::new());
    }

    /// A title folder that is there but cannot be listed is not gone: the share did not answer the check, and the
    /// error's text says why (sentence 13), so the owner is not told to rip the disc again.
    #[cfg(unix)]
    #[test]
    fn a_title_folder_that_cannot_be_read_is_unanswered() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("refile-unreadable");
        s.write(&format!("staging/{ID}/rip/t00/a.mkv"), "a");
        let root = s.0.join("staging").display().to_string();
        let folder = s.0.join("staging").join(ID).join("rip").join("t00");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        let job = context(record(State::Filed, Some(NOW), &["t00"]), Some(root));
        let state = rip_state(&job, &[], &FakeShares::new(), NOW);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let RipState::Unanswered(why) = state else { panic!("{state:?}") };
        assert!(why.starts_with(&format!("{}: ", folder.display())), "{why}");
    }

    /// T35-R15: Windows reports a dropped share as "not found", so a title folder that reads as missing after the
    /// share stopped answering is `Unanswered` with the share's reason, never `Gone`.
    #[test]
    fn a_rip_folder_that_reads_as_missing_on_a_lost_share_is_unanswered() {
        let s = Scratch::new("refile-lost-share");
        fs::create_dir_all(s.0.join("staging")).unwrap();
        let root = s.0.join("staging").display().to_string();
        let shares = FakeShares::new();
        shares.set_reach_after(&root, 1, Reach::Unreachable("cable out".to_string()));
        let job = context(record(State::Filed, Some(NOW), &["t00"]), Some(root.clone()));
        assert_eq!(rip_state(&job, &[], &shares, NOW), RipState::Unanswered("cable out".to_string()));
        assert_eq!(shares.reaches(&root), 2);
    }

    /// T35-R24: a record that says its rip was deleted early is answered from the record alone. No share is asked, and
    /// the check deletes nothing: the title folders a failed deletion left are still there.
    #[test]
    fn a_record_marked_as_deleted_early_is_deleted_early_and_no_share_is_asked() {
        let s = Scratch::new("refile-deleted-early");
        s.write(&format!("staging/{ID}/rip/t00/a.mkv"), "a");
        let root = s.0.join("staging").display().to_string();
        let shares = FakeShares::new();
        let mut early = record(State::Filed, Some(NOW - DAY), &["t00"]);
        early.rip_deleted_unix = Some(NOW - 60);
        let job = context(early, Some(root.clone()));
        let state = rip_state(&job, &[], &shares, NOW);
        assert_eq!(state, RipState::DeletedEarly { on_unix: NOW - 60 });
        assert_eq!(state.check(), RipCheck::DeletedEarly { on_unix: NOW - 60 });
        // Past its retention too, the record's day is the one given.
        assert_eq!(rip_state(&job, &[], &shares, NOW + 30 * DAY), RipState::DeletedEarly { on_unix: NOW - 60 });
        assert_eq!(shares.reaches(&root), 0);
        assert!(s.0.join("staging").join(ID).join("rip").join("t00").join("a.mkv").is_file());
    }

    #[test]
    fn a_staging_share_that_does_not_answer_is_unanswered() {
        let s = Scratch::new("refile-unanswered");
        s.write(&format!("staging/{ID}/rip/t00/a.mkv"), "a");
        let root = s.0.join("staging").display().to_string();
        let shares = FakeShares::new();
        shares.set_reach(&root, Reach::Unreachable("cable out".to_string()));
        let job = context(record(State::Filed, Some(NOW), &["t00"]), Some(root));
        assert_eq!(rip_state(&job, &[], &shares, NOW), RipState::Unanswered("cable out".to_string()));
        assert_eq!(rip_state(&job, &[], &shares, NOW).check(), RipCheck::Unanswered("cable out"));
        let unset = context(record(State::Filed, Some(NOW), &["t00"]), None);
        assert_eq!(rip_state(&unset, &[], &shares, NOW), RipState::Unanswered("staging_root is unset".to_string()));
        let (sender, answer) = std::sync::mpsc::channel();
        let shares: Arc<dyn ShareConnector> = Arc::new(shares);
        spawn_check(unset, Vec::new(), shares, NOW, move |state| sender.send(state).unwrap()).join().unwrap();
        assert_eq!(answer.recv().unwrap(), RipState::Unanswered("staging_root is unset".to_string()));
    }
}
