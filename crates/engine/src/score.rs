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

/// Counts `jobs`, from the histories `store` reads, and the jobs `refused` at the engine's start on a thread of its
/// own, and hands the `Score` as JSON to `reply`. A refused job has no story, so its disc is a gap (LF-R16). A panic is
/// answered as `SCORE_PANICKED` and its text. Def: LF-T8. Use: owner.rs.
pub(crate) fn spawn_score(
    jobs: Vec<HeldJob>,
    refused: Vec<String>,
    store: Arc<Store>,
    reply: impl FnOnce(Result<Value, String>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let counted = panic::catch_unwind(AssertUnwindSafe(|| {
            let held = jobs.into_iter().map(|job| score_job(&store, job));
            let jobs: Vec<ScoreJob> = held.chain(refused.iter().map(|id| refused_job(id))).collect();
            serde_json::to_value(score(&jobs)).map_err(|error| error.to_string())
        }));
        reply(counted.unwrap_or_else(|payload| Err(format!("{SCORE_PANICKED}{}", panic_text(&*payload)))));
    })
}

/// `job` as the score takes it: its state and story from the history read now, so they agree; with no history, a gap
/// and the state the owner held.
fn score_job(store: &Store, job: HeldJob) -> ScoreJob {
    let (disc, number) = disc_and_number(&job.id);
    let (state, story) = match store.history(&job.id) {
        Some((state, lines)) => {
            let story = story(&lines, &state);
            (state, story)
        }
        None => (job.state, None),
    };
    ScoreJob { fingerprint: disc.to_string(), number, state, here: job.here, story }
}

/// A job the store refused, as the score takes it: a gap. Nothing says which library folders it was for, so it is
/// `here`, and no state of it is counted.
fn refused_job(id: &str) -> ScoreJob {
    let (disc, number) = disc_and_number(id);
    ScoreJob { fingerprint: disc.to_string(), number, state: State::Detected, here: true, story: None }
}

/// The disc and the number of the job ID or job folder `id`: the ID up to its last '-' (it holds the fingerprint, in
/// lower case) and the number after it. A name with no such number is a disc of its own.
fn disc_and_number(id: &str) -> (&str, u32) {
    let parts = id.rsplit_once('-').and_then(|(disc, digits)| Some((disc, job_number(digits)?)));
    parts.unwrap_or((id, 0))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::channel;

    use lazymkv_core::disc::disc;
    use lazymkv_core::lookup::LookupInputs;
    use lazymkv_core::plan::movie::LibraryFacts;
    use lazymkv_core::plan::{plan as make_plan, Kind, PlanInputs};
    use lazymkv_core::robot::parse;
    use lazymkv_core::score::Score;

    use super::*;

    fn roots(movies: Option<&str>, tv: Option<&str>) -> Settings {
        Settings { movies_root: movies.map(String::from), tv_root: tv.map(String::from), ..Settings::default() }
    }

    /// LF-R16: refused jobs are counted as gaps, one for each disc their names give.
    #[test]
    fn refused_jobs_are_one_gap_for_each_disc() {
        let refused = ["abc-1", "abc-2", "stray folder", "def-x"].map(String::from).to_vec();
        let store = Arc::new(Store::new(PathBuf::from("unused"), Arc::new(|| 0), None));
        let (send, answers) = channel();
        spawn_score(Vec::new(), refused, store, move |answer| send.send(answer).unwrap()).join().unwrap();
        let counted: Score = serde_json::from_value(answers.recv().unwrap().unwrap()).unwrap();
        assert_eq!(counted, Score { gaps: 3, ..Score::default() });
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

    /// movie-direct's plan, as a film's.
    fn film() -> Plan {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let scan = repository.join("corpus").join("scenarios").join("movie-direct").join("scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings = roots(Some("/m"), None);
        make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap()
    }

    #[test]
    fn a_job_with_a_plan_is_here_when_the_root_of_its_kind_is_the_one_set_now() {
        let film = film();
        assert_eq!(film.kind, Kind::Movie);
        let show = Plan { kind: Kind::Tv, ..film.clone() };
        let own = roots(Some("/srv/media/Movies"), Some("/srv/media/Shows"));
        let other_shows = roots(Some("/srv/media/Movies"), Some("/srv/other/Shows"));
        assert!(here(Some(&film), &own, &other_shows));
        assert!(!here(Some(&show), &own, &other_shows));
        let other_movies = roots(Some("/srv/other/Movies"), Some("/srv/media/Shows"));
        assert!(!here(Some(&film), &own, &other_movies));
        assert!(here(Some(&show), &own, &other_movies));
    }
}
