//! `lazymkvctl setup stop` as the tests of setup_stop.rs and busy_job.rs call it (the installer's design, part 5.5).

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use lazymkv_core::testsupport::Scratch;
use lazymkv_ctl::setup::SetupNeeds;
use lazymkv_ctl::{run_with, Env, Parts};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::fakes::FakePc;
use lazymkv_platform::setup::Running;

/// `lazymkvctl setup stop` with `words`, on a PC on which only this engine runs: the exit code, standard output and
/// standard error.
pub fn setup_stop(h: &Rc<Harness>, words: &[&str]) -> (i32, String, String) {
    let engine = Rc::clone(h);
    let pc = FakePc::real_time(move || Running { engine: !engine.wait_for_exit(Duration::ZERO), app: false });
    let scratch = Scratch::new("ctl-setup-stop");
    let ctx = Ctx::for_test(&scratch.0);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input: &[u8] = b"";
    let argv: Vec<String> = [&["setup", "stop"], words].concat().iter().map(|word| word.to_string()).collect();
    let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
    let setup = Some(SetupNeeds { pc: &pc, connector: Arc::new(h.client()) });
    let code = run_with(&argv, env, Parts { setup, ..Parts::default() });
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}
