//! `lazymkv-dev menu tree JOB --out DIR` (agent mode step 4, pull request 2, Task 1): makes the playable disc tree of
//! a job's kept files with `lazymkv_tools::menu_run::tree::make_tree`. It prints `tree copied=N stand_ins=K` and
//! `TREE ok` (exit 0), or `TREE failed: REASON` (exit 1); an argument fault is a usage error (exit 2). The reason is
//! one fixed sentence; nothing from the job's files is printed.
//!
//! `lazymkv-dev menu replay MAP --runtime FILE --disc NAME --job NAME [--runs N] [--only ID]... [--apply]` (Task 6)
//! plays a map's scripted entries again, `--runs` times each (1 to 9, 3 when not given), as the sessions
//! `JOB/replay-N/ID-K` of the runtime (N is the folder's number, the first free one, and K the run), and prints one
//! line for each entry, `ID VERDICT runs=N seconds=S`, then `REPLAY ok|failed entries=N equal=K`. Without `--apply`
//! the map is never written and the exit is 0 (`REPLAY ok`) only when every entry is `equal`. With `--apply` the runs
//! are given to `apply_replays` (never when a session left a process running, FR-14, or did not run) and `replay
//! replayed=N failed=N` comes before the last line, which is `REPLAY ok` with exit 0 when `apply_replays` succeeded,
//! whatever it promoted (T6-1). A failure before any entry ran, or a refused apply, prints one last line `REPLAY
//! failed: REASON` and exits 1; an argument fault is a usage error (exit 2). No line holds a path, a label or a log
//! line.

use super::menu::{NAME, USAGE};
use crate::evidence::Ctx;
use crate::{usage_error, Args};
use lazymkv_core::menu::REPLAYS_NEEDED;
use lazymkv_platform::native_guard;
use lazymkv_tools::menu_build::{apply_replays, load_map};
use lazymkv_tools::menu_run::replay::{replay_map, replay_runs, verdict, ReplayPlan, Verdict};
use lazymkv_tools::menu_run::runtime::read_runtime;
use lazymkv_tools::menu_run::tree::make_tree;
use lazymkv_tools::menu_run::{plain_name, SESSIONS_DIR, SESSION_SECONDS};
use std::io::Write;
use std::path::Path;

/// argparse's usage line of the verb, under the command's name.
pub(super) const TREE_USAGE: &str = "menu tree [-h] JOB --out DIR";

/// What `tree -h` prints after the usage line.
pub(super) const TREE_HELP: &str = "
Makes the playable disc tree DIR from a rip job's folder JOB: the files under JOB/nav and JOB/menu-files are copied to
the same paths in DIR, and every clip that JOB/files.json lists under BDMV/STREAM gets an empty sparse file of its
listed size, so the tree takes no space for the streams. DIR is made whole or not at all. Prints
`tree copied=N stand_ins=K` and `TREE ok`, or `TREE failed: REASON`; no file name of the job is printed.

positional arguments:
  JOB         the job folder (files.json, nav and menu-files)

optional arguments:
  -h, --help  show this help message and exit
  --out DIR   the tree to make, which must not exist, in a folder that does; DIR with `.lazymkv-new` appended must
              not exist either

exit status: 0 when the tree is made; 1 when it is refused (`TREE failed: REASON`); 2 for an argument error.
";

/// `menu tree JOB --out DIR`: see the module's comment. `rest` is what follows the word `tree`.
pub(super) fn run_tree(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--out"]);
    let dir = match parsed.flag("--out") {
        Ok(dir) => dir,
        Err(message) => return usage_error(err, "menu tree", TREE_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("JOB");
    }
    if dir.is_none() {
        missing.push("--out");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu tree", TREE_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let job = ctx.abs(&words[0]);
    let tree = ctx.abs(&dir.unwrap_or_default());
    match make_tree(&job, &tree) {
        Ok(report) => {
            let _ = writeln!(out, "tree copied={} stand_ins={}", report.copied, report.stand_ins);
            let _ = writeln!(out, "TREE ok");
            0
        }
        Err(reason) => {
            let _ = writeln!(out, "TREE failed: {reason}");
            1
        }
    }
}

/// argparse's usage line of the verb `replay`, under the command's name.
pub(super) const REPLAY_USAGE: &str =
    "menu replay [-h] MAP --runtime FILE --disc NAME --job NAME [--runs N] [--only ID] [--apply]";

/// What `replay -h` prints after the usage line.
pub(super) const REPLAY_HELP: &str = "
Plays every scripted entry of the menu map MAP again, K times each, as the sessions JOB/replay-N/ID-K of the runtime
in FILE on the disc tree NAME, and prints `ID VERDICT runs=N seconds=S` for each entry: VERDICT is `equal` (every run
gives the map's effect), `differs`, `no-effect`, `not-run` or `no-stored-effect`. The last line is `REPLAY ok entries=N
equal=K` or `REPLAY failed entries=N equal=K`, or `REPLAY failed: REASON` when nothing could be played. No path,
label or log line is printed. The map is only written with --apply.

positional arguments:
  MAP         the map folder (its menu-map.json is read)

optional arguments:
  -h, --help  show this help message and exit
  --runtime FILE  the runtime file
  --disc NAME     the disc tree below ROOT/disc
  --job NAME      the job below ROOT/run; the sessions go to a new folder replay-N below it
  --runs N        the runs K of each entry, 1 to 9 (default 3)
  --only ID       replay this entry only; may be given more than once
  --apply         give the runs to the map builder, which promotes the entries whose runs all agree with the map
                  (refused when a session left a process running or did not run); prints `replay replayed=N failed=N`

exit status: without --apply 0 when every entry is equal, else 1; with --apply 0 when the runs were applied (last line REPLAY ok), else 1;
2 for an argument error.
";

/// The first folder name `replay-N` (N from 1) that does not exist below `base`.
fn free_replay_folder(base: &Path) -> String {
    let free = |name: &String| std::fs::symlink_metadata(base.join(name)).is_err();
    (1..).map(|n| format!("replay-{n}")).find(free).expect("the numbers do not run out")
}

/// The word a verdict is printed as.
fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Equal => "equal",
        Verdict::Differs => "differs",
        Verdict::NoEffect => "no-effect",
        Verdict::NotRun => "not-run",
        Verdict::NoStoredEffect => "no-stored-effect",
    }
}

/// `menu replay MAP ...`: see the module's comment. `rest` is what follows the word `replay`.
pub(super) fn run_replay(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    const VERB: &str = "menu replay";
    let mut parsed = Args::new(rest, &["--runtime", "--disc", "--job", "--runs", "--only", "--apply"]);
    let mut flags = Vec::new();
    for name in ["--runtime", "--disc", "--job", "--runs"] {
        match parsed.flag(name) {
            Ok(value) => flags.push(value),
            Err(message) => return usage_error(err, VERB, REPLAY_USAGE, &message),
        }
    }
    let only = match parsed.flags("--only") {
        Ok(only) => only,
        Err(message) => return usage_error(err, VERB, REPLAY_USAGE, &message),
    };
    let apply = parsed.switch("--apply");
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("MAP");
    }
    for (value, name) in flags.iter().zip(["--runtime", "--disc", "--job"]) {
        if value.is_none() {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, VERB, REPLAY_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let runs = match flags[3].as_deref().map(str::parse::<u32>) {
        None => REPLAYS_NEEDED as u32,
        Some(Ok(count)) if (1..=9).contains(&count) => count,
        Some(_) => return usage_error(err, VERB, REPLAY_USAGE, "argument --runs: expected a number from 1 to 9"),
    };
    let [runtime, disc, job] = [0, 1, 2].map(|at| flags[at].clone().unwrap_or_default());
    let failed = |out: &mut dyn Write, reason: &str| {
        let _ = writeln!(out, "REPLAY failed: {reason}");
        1
    };
    let rt = match read_runtime(&ctx.abs(&runtime)) {
        Ok(rt) => rt,
        Err(reason) => return failed(out, &reason),
    };
    let map_dir = ctx.abs(&words[0]);
    let sessions = rt.root.join(SESSIONS_DIR).join(&job);
    // A job that is not a plain name is refused by `replay_map`; no folder outside the runtime is looked at for it.
    let folder = if plain_name(&job) { free_replay_folder(&sessions) } else { "replay-1".to_string() };
    let plan = ReplayPlan {
        map_dir: &map_dir,
        disc: &disc,
        job: &job,
        folder: &folder,
        only: (!only.is_empty()).then_some(only.as_slice()),
        runs,
        maxsec: SESSION_SECONDS,
    };
    let entries = match replay_map(&rt, &*native_guard(), &|| false, &plan) {
        Ok(entries) => entries,
        Err(reason) => return failed(out, &reason),
    };
    let map = match load_map(&map_dir) {
        Ok(map) => map,
        Err(error) => return failed(out, &error.0),
    };
    let mut equal = 0;
    for entry in &entries {
        let judged = verdict(&map, entry);
        equal += usize::from(judged == Verdict::Equal);
        let seconds: f64 = entry.runs.iter().map(|run| run.seconds).sum();
        let _ = writeln!(out, "{} {} runs={} seconds={seconds:.1}", entry.id, verdict_word(judged), entry.runs.len());
    }
    let mut code = i32::from(equal != entries.len());
    if apply {
        let runs = || entries.iter().flat_map(|entry| &entry.runs);
        if runs().any(|run| run.left >= 1) {
            return failed(out, "a session left a process running");
        }
        if runs().any(|run| !run.ran) {
            return failed(out, "a session did not run");
        }
        match apply_replays(&map_dir, &sessions, &replay_runs(&entries)) {
            Ok(report) => {
                let _ = writeln!(out, "replay replayed={} failed={}", report.replayed.len(), report.failed.len());
                code = 0;
            }
            Err(error) => return failed(out, &error.0),
        }
    }
    // T6-1: the word follows the exit code.
    let word = if code == 0 { "ok" } else { "failed" };
    let _ = writeln!(out, "REPLAY {word} entries={} equal={equal}", entries.len());
    code
}
