//! Whole jobs on the stand-in discs of unsure titles, unsure identities and unmapped episodes (phase 3 design, parts
//! 8.1 and 8.8): each is planned for a direct rip below the confidence threshold, ripped and held for review.

mod common;

use std::path::Path;

use common::{held, title, Client};
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::NotifyEvent;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::{IdentityStep, Kind};
use lazymkv_core::plan::{Mode, Plan};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{IdentityCandidate, ItemKind, PointKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use serde_json::json;

fn harness(scenarios: &[&str]) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, json!({}))
}

fn plan_of(h: &Harness, id: &str) -> Plan {
    h.record(id).plan.unwrap_or_else(|| panic!("job {id} has no plan"))
}

fn keys(plan: &Plan) -> Vec<&str> {
    plan.titles.iter().map(|title| title.key.as_str()).collect()
}

/// The job's notifications, once the engine has settled.
fn notifications(h: &Harness, id: &str) -> Vec<Notification> {
    h.settle();
    h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id)).collect()
}

/// The reasons of the job's `needs_review` notifications, one list per notification.
fn review_reasons(h: &Harness, id: &str) -> Vec<Vec<ReviewReason>> {
    let sent = notifications(h, id);
    let reasons = sent.into_iter().filter_map(|n| match n.event {
        NotifyEvent::NeedsReview { reasons } => Some(reasons),
        _ => None,
    });
    reasons.collect()
}

/// The job's only `needs_review` notification's reasons; a panic when it has none or several.
fn held_once_for(h: &Harness, id: &str) -> Vec<ReviewReason> {
    let mut sent = review_reasons(h, id);
    assert_eq!(sent.len(), 1, "one needs_review notification: {sent:?}");
    sent.remove(0)
}

/// Whether the ripped file `<staging>/<id>/rip/<key>/<file>` is on staging.
fn ripped(h: &Harness, id: &str, key: &str, file: &str) -> bool {
    h.staging().join(id).join("rip").join(key).join(file).is_file()
}

#[test]
fn two_rivals_are_both_ripped_and_the_job_is_held_once() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!(plan.mode, Mode::Direct);
    assert_eq!(keys(&plan), ["t00-00800", "t01-00801"]);
    let record = h.record(&id);
    for key in ["t00-00800", "t01-00801"] {
        assert!(title(&record, key).verified, "{key} is verified");
        assert!(title(&record, key).decision.is_some(), "{key} has a decision");
    }
    assert!(ripped(&h, &id, "t00-00800", "title_t00.mkv"));
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let done = notifications(&h, &id).into_iter().filter(|n| n.event == NotifyEvent::DiscDone).count();
    assert_eq!(done, 1);
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TitleAmbiguous), "{reasons:?}");
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

#[test]
fn a_film_with_no_identity_is_ripped_and_held_with_identity_unknown() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let id = held(&h, "movie-direct");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::IdentityUnknown), "{reasons:?}");
    assert_eq!(plan_of(&h, &id).identity.step, IdentityStep::Nothing);
    let record = h.record(&id);
    let decision = title(&record, "t00-00800").decision.as_ref().expect("the title has a decision");
    assert_eq!(decision.path, None);
    assert!(ripped(&h, &id, "t00-00800", "title_t00.mkv"));
}

#[test]
fn a_film_with_two_plausible_results_is_held_with_identity_ambiguous() {
    let h = harness(&["movie-direct", "movie-direct-two-films"]);
    let id = held(&h, "movie-direct");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::IdentityAmbiguous), "{reasons:?}");
    let film = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
    assert_eq!(plan_of(&h, &id).identity.plausible, [film(900001), film(900002)]);
    let record = h.record(&id);
    let decision = title(&record, "t00-00800").decision.as_ref().expect("the title has a decision");
    assert_eq!(decision.path, None);
}

#[test]
fn an_unmapped_tv_disc_is_ripped_title_by_title_and_held() {
    let h = harness(&["movie-direct", "movie-direct-no-identity", "tv-direct-unmapped"]);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.mode), (Kind::Tv, Mode::Direct));
    let planned = ["t00-00800", "t01-00801", "t02-00802"];
    assert_eq!(keys(&plan), planned);
    let record = h.record(&id);
    for (key, file) in planned.into_iter().zip(["title_t00.mkv", "title_t01.mkv", "title_t02.mkv"]) {
        assert!(title(&record, key).verified, "{key} is verified");
        assert!(ripped(&h, &id, key, file), "{key} is on staging");
        let path = title(&record, key).decision.as_ref().and_then(|decision| decision.path.as_ref());
        assert_eq!(path, None, "{key} has no path");
    }
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TvUnmapped), "{reasons:?}");
}

/// The engine's review document of the held rivals (T34-R9): the titles point holds the two title items, each with
/// its staged path to watch, and the shared path gives no collision item, though both decisions hold path_collision.
/// The identity's list is the saved search's one plausible film, read by the engine's worker from the job folder.
#[test]
fn the_review_of_two_rivals_holds_a_title_item_for_each() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let titles: Vec<_> = doc.points.iter().filter(|point| point.kind == PointKind::Titles).collect();
    assert_eq!(titles.len(), 1, "{:?}", doc.points);
    assert_eq!(titles[0].items, ["t00-00800 title", "t01-00801 title"]);
    assert!(titles[0].answerable && titles[0].reasons.contains(&ReviewReason::PathCollision), "{:?}", titles[0]);
    for (key, file) in [("t00-00800", "title_t00.mkv"), ("t01-00801", "title_t01.mkv")] {
        let shown = doc.titles.iter().find(|shown| shown.key == key).unwrap_or_else(|| panic!("{key}: {doc:?}"));
        let item = &shown.items[0];
        assert_eq!((item.id.clone(), item.kind), (format!("{key} title"), ItemKind::Title));
        let staged = h.staging().join(&id).join("rip").join(key).join(file);
        assert_eq!(item.path.as_deref(), Some(staged.display().to_string().as_str()));
        assert_eq!(shown.staged_path, item.path);
    }
    let items = doc.titles.iter().flat_map(|shown| &shown.items);
    assert!(items.clone().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles);
    assert!(doc.points.iter().all(|point| point.kind != PointKind::Collision), "{:?}", doc.points);
    let title = "Synthetic Movie".to_string();
    let film = IdentityCandidate { kind: TmdbKind::Movie, id: 900001, title, year: Some(2001) };
    assert_eq!(doc.identity.candidates, [film]);
    assert_eq!(doc.only_discard, None);
}
