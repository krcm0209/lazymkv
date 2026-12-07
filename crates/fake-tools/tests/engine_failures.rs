//! Failures on stand-ins: a share that does not answer (design part 9.3; T35-R16, T35-R17).

use std::path::Path;
use std::time::Duration;

use lazymkv_core::job::State;
use lazymkv_core::plan::Mode;
use lazymkv_engine::testkit::{ci_factor, Harness};
use serde_json::json;

/// The share limit these tests give the engine: short, so no test meets the real 30 s.
const SHARE_LIMIT: Duration = Duration::from_millis(300);

fn harness() -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}))
}

fn run_to(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait(state, |h| h.transitions(&id).iter().any(|line| line.new.as_str() == state));
    id
}

fn root(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// T35-R16: a staging share whose `reach` never returns counts as unreachable after the limit, so the job waits in
/// AwaitingShare with sentence 17 as the reason.
#[test]
fn a_reach_that_never_returns_waits_in_awaiting_share_after_the_limit() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let staging = root(h.staging());
    let _gate = h.shares().stall(&staging);
    let id = run_to(&h, "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let why = format!("{staging} is unreachable: {staging} did not answer within 0.3 s");
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
}

/// Review Focus 2: the engine stops while a share call has not returned; the call's thread does not hold it.
#[test]
fn the_engine_stops_while_a_share_call_never_returns() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let staging = root(h.staging());
    let gate = h.shares().stall(&staging);
    run_to(&h, "AwaitingShare");
    assert!(gate.wait_for_caller(Duration::from_secs(5) * ci_factor()), "no share call is waiting");
    drop(h);
    // The gate is still closed: the call never returned while the engine stopped.
    assert!(gate.wait_for_caller(Duration::ZERO));
    drop(gate);
}
