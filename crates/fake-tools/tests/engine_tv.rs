//! Whole TV jobs on stand-in tools (phase 4 design, parts 6, 7.1 and 14 item 2): a disc TheDiscDB maps files its
//! episodes under the Shows folder (`tv_root`) with no command from the owner.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use lazymkv_core::job::NotifyEvent;
use lazymkv_core::plan::{Kind, KindSource, Plan, PlannedRole};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The disc every scenario here is laid over: `movie-direct`'s name, whose volume the harness builds from the merged
/// `disc.json` (here `tv-mapped-season`'s own).
const DISC: &str = "movie-direct";
/// The show folder, the season folder and the stem of every file of `tv-mapped-season` (all made up).
const SHOW: &str = "Stand-in Show (2011) {tmdb-900201}";
const SEASON: &str = "Season 01";
const STEM: &str = "Stand-in Show (2011)";
/// The plan's wanted titles: the three episode titles, not the play-all (`00800`) or the extra (`00810`).
const EPISODE_KEYS: [&str; 3] = ["t00-00801", "t01-00802", "t02-00803"];

/// A harness with a Shows folder set as `tv_root`, over `movie-direct` and then `scenarios`.
fn with_shows(scenarios: &[&str], settings: Value) -> Harness {
    let mut all = vec!["movie-direct"];
    all.extend_from_slice(scenarios);
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, settings)
}

/// The job of `disc` in tok0.
fn job_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Inserts `disc` in tok0, waits until its job ends (Filed, NeedsReview or Failed) and settles: the job's ID.
fn run_job(h: &Harness, disc: &str) -> String {
    h.insert("tok0", disc);
    let id = job_of(h, disc);
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

fn plan_of(h: &Harness, id: &str) -> Plan {
    h.record(id).plan.unwrap_or_else(|| panic!("job {id} has no plan"))
}

/// The keys of the plan's wanted titles, in plan order.
fn wanted(plan: &Plan) -> Vec<&str> {
    plan.titles.iter().filter(|title| title.role != PlannedRole::NotWanted).map(|title| title.key.as_str()).collect()
}

/// The title folder of every rip the stand-in `makemkvcon` was asked for, in order: the name of its last argument,
/// `<staging>/<job>/rip/<key>`, which is the planned title's key.
fn ripped_keys(h: &Harness) -> Vec<String> {
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    let folder = |args: &[String]| Path::new(args.last()?).file_name()?.to_str().map(str::to_string);
    rips.map(|spawn| folder(&spawn.args).unwrap_or_else(|| spawn.args.join(" "))).collect()
}

/// Every file under `dir`, relative to it with '/' separators; empty when `dir` does not exist.
fn files_under(dir: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                found.insert(path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}

/// `<show>/Season 01/<stem> - <code> - <name>.mkv` of `tv-mapped-season`.
fn episode_file(code: &str, name: &str) -> String {
    format!("{SHOW}/{SEASON}/{STEM} - {code} - {name}.mkv")
}

/// Design part 14 item 2: a disc TheDiscDB maps is planned as TV with its three episode titles only, ripped, and
/// filed under the Shows folder with no request from the owner; nothing is written under the Movies folder.
#[test]
fn a_mapped_tv_disc_files_its_episodes_with_no_command() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
    assert_eq!(wanted(&plan), EPISODE_KEYS);
    assert_eq!(ripped_keys(&h), EPISODE_KEYS);
    let filed: BTreeSet<String> = [
        episode_file("S01E01", "First"),
        episode_file("S01E02-E03", "Second and Third"),
        episode_file("S01E04", "Fourth"),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert!(files_under(&h.shows().join(".lazymkv-partial")).is_empty());
    let movies: Vec<_> = fs::read_dir(h.library()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert!(movies.is_empty(), "the Movies folder holds {movies:?}");
    let sent: Vec<NotifyEvent> =
        h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id.as_str())).map(|n| n.event).collect();
    assert_eq!(sent, [NotifyEvent::DiscDone, NotifyEvent::Filed]);
}

/// Every URL the whole TV job asks has a recorded answer: the scenario is complete.
#[test]
fn the_whole_tv_job_runs_with_no_unrecorded_url() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

/// T42-R19: `answer_disc` gives a synthetic disc its own TheDiscDB answer, so the season's second disc is mapped and
/// files its own episodes (here with no first disc and no session).
#[test]
fn a_disc_answered_through_answer_disc_files_its_own_episodes() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc("standin-second", &body);
    let id = run_job(&h, "standin-second");
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> = [
        episode_file("S01E05", "Fifth"),
        episode_file("S01E06-E07", "Sixth and Seventh"),
        episode_file("S01E08", "Eighth"),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}
