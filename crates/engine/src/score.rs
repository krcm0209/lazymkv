//! The `score` request's worker (PU-7, design 16.1; rulings LF-R16, LF-R20, LF-R21): every job's history is read and
//! counted on a thread of its own, since the data folder holds one folder per job ever made. It only reads: nothing is
//! written and nothing is logged. Def: LF-T8. Use: owner.rs.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use lazymkv_core::job::{job_number, State};
use lazymkv_core::plan::Plan;
use lazymkv_core::record::JobRecord;
use lazymkv_core::score::{score, story, ScoreJob};
use lazymkv_core::settings::{configured_root, same_path, Settings};
use serde_json::Value;

use crate::owner::panic_text;
use crate::space::library_root;
use crate::store::Store;

/// The start of the answer of a score whose worker panicked. Def: LF-T8. Use: owner.rs.
const SCORE_PANICKED: &str = "the score could not be counted: ";

/// What the owner thread holds of one job for the score. Def: LF-T8. Use: owner.rs.
pub(crate) struct HeldJob {
    id: String,
    fingerprint: String,
    /// The state the owner holds, taken when the history cannot be read.
    state: State,
    /// The job is for the library folders set now (LF-R20).
    here: bool,
}

impl HeldJob {
    /// The job of `record`, which keeps the settings `own`, under the settings `now`. Def: LF-T8. Use: owner.rs.
    pub(crate) fn of(record: &JobRecord, own: &Settings, now: &Settings) -> HeldJob {
        HeldJob {
            id: record.id.clone(),
            fingerprint: record.fingerprint.clone(),
            state: record.state.clone(),
            here: here(record.plan.as_ref(), own, now),
        }
    }
}

/// Whether a job with `plan` and its own settings `own` is for the library folders of `now` (LF-R20): with a plan, the
/// root of the plan's kind is the same in both; without one, both roots are.
fn here(plan: Option<&Plan>, own: &Settings, now: &Settings) -> bool {
    match plan {
        Some(plan) => same_root(library_root(plan, own), library_root(plan, now)),
        None => {
            same_root(own.movies_root.as_deref(), now.movies_root.as_deref())
                && same_root(own.tv_root.as_deref(), now.tv_root.as_deref())
        }
    }
}

/// Both roots unset (`configured_root`), or both set to the same path (`same_path`).
fn same_root(own: Option<&str>, now: Option<&str>) -> bool {
    match (configured_root(own), configured_root(now)) {
        (Some(own), Some(now)) => same_path(own, now),
        (own, now) => own == now,
    }
}

/// Counts `jobs` on a thread of its own from the histories `store` reads, and hands the `Score` as JSON to `reply`.
/// A panic is answered as `SCORE_PANICKED` and its text. Def: LF-T8. Use: owner.rs.
pub(crate) fn spawn_score(
    jobs: Vec<HeldJob>,
    store: Arc<Store>,
    reply: impl FnOnce(Result<Value, String>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let counted = panic::catch_unwind(AssertUnwindSafe(|| {
            let jobs: Vec<ScoreJob> = jobs.into_iter().map(|job| score_job(&store, job)).collect();
            serde_json::to_value(score(&jobs)).map_err(|error| error.to_string())
        }));
        reply(counted.unwrap_or_else(|payload| Err(format!("{SCORE_PANICKED}{}", panic_text(&*payload)))));
    })
}

/// `job` as the score takes it: its state and story from the history read now, so they agree; with no history, a gap
/// and the state the owner held.
fn score_job(store: &Store, job: HeldJob) -> ScoreJob {
    let number = job.id.rsplit_once('-').and_then(|(_, digits)| job_number(digits)).unwrap_or_default();
    let (state, story) = match store.history(&job.id) {
        Some((state, lines)) => {
            let story = story(&lines, &state);
            (state, story)
        }
        None => (job.state, None),
    };
    ScoreJob { fingerprint: job.fingerprint, number, state, here: job.here, story }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(movies: Option<&str>, tv: Option<&str>) -> Settings {
        Settings { movies_root: movies.map(String::from), tv_root: tv.map(String::from), ..Settings::default() }
    }

    #[test]
    fn a_job_with_no_plan_is_here_when_both_roots_are_the_ones_set_now() {
        let now = roots(Some("/srv/media/Movies"), None);
        assert!(here(None, &roots(Some("/srv/media/movies/"), None), &now));
        assert!(here(None, &roots(Some("/srv/media/Movies"), Some(" ")), &now), "a blank root is unset");
        assert!(!here(None, &roots(Some("/srv/other/Movies"), None), &now));
        assert!(!here(None, &roots(Some("/srv/media/Movies"), Some("/srv/media/Shows")), &now));
        assert!(!here(None, &roots(None, None), &now));
    }
}
