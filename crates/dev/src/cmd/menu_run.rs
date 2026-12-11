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
//! are given to `apply_replays` (never when a session did not run) and `replay replayed=N failed=N` comes before the
//! last line, which is `REPLAY ok` with exit 0 when `apply_replays` succeeded, whatever it promoted (T6-1). A failure
//! before any entry ran, a session refused before it started (FW-5), a replaced session folder, a session that left a
//! process running (FW-6, FR-14: `a session left a process running`), each with or without `--apply`, and a refused
//! apply print one last line `REPLAY failed: REASON` and exit 1; the first four print no entry line before it. An
//! argument fault is a usage error (exit 2). No line holds a path, a label or a log line.
//!
//! `lazymkv-dev menu bind explorer|checker DIR --runtime FILE --disc NAME --job NAME --work DIR [--program FILE]
//! [--folder NAME] [--cap N] [--maxsec N] [--map DIR --ids ID,ID,...]` (Task 8, T8-1) binds a role of the agent's
//! command: it refuses first, before anything is made or written, every bad argument (a usage error, exit 2) and
//! every refusal it can know in advance (`BIND failed: REASON`, a fixed sentence without a path, exit 1): the program
//! (one inside the work folder too, FW-8), the map, the places of T8-3 and FW-4, a role's folder that exists already
//! and a disc that is not a folder of the runtime (FW-7), a command folder that holds the program or the state, a work
//! folder that holds `BRIEF.md`, `scripts` or `ids.txt`. Then it makes the command folder DIR (its parent must exist),
//! prepares the work folder with `prepare_work`, copies the program into DIR as a new file always named `lazymkv-menu`
//! (FW-8), and writes the state file last through
//! `bind_explorer` or `bind_checker`, so that a half-made binding is not bound. A failure after the first thing was
//! made removes what this call made, last made first (T8-2); a leftover that cannot be removed adds `; a leftover
//! could not be removed` to the reason. The program is `--program FILE`, else the file named
//! `lazymkv-menu` beside the running `lazymkv-dev`. It prints `BIND ok` and exits 0.

use super::menu::{NAME, USAGE};
use crate::evidence::Ctx;
use crate::{usage_error, Args};
use lazymkv_core::menu::REPLAYS_NEEDED;
use lazymkv_core::recording::py_repr_str;
use lazymkv_platform::native_guard;
use lazymkv_tools::menu_build::{apply_replays, check_entries, load_map};
use lazymkv_tools::menu_run::command::{
    bind_checker, bind_explorer, check_bind, check_program, check_scripts, prepare_work, work_taken, Binding, Role,
    CHECK_RUNS_DEFAULT, COMMAND, EXPLORER_CAP_DEFAULT, LEFTOVER, STATE_FILE,
};
use lazymkv_tools::menu_run::replay::{replay_map, replay_runs, verdict, ReplayPlan, Verdict};
use lazymkv_tools::menu_run::runtime::read_runtime;
use lazymkv_tools::menu_run::tree::make_tree;
use lazymkv_tools::menu_run::{plain_name, Profile, SESSIONS_DIR, SESSION_SECONDS};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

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
equal=K` or `REPLAY failed entries=N equal=K`. With or without --apply, the one line `REPLAY failed: REASON`, with no
entry line before it, ends the replay at once when it cannot start, when a session is refused before it starts
(REASON is the refusal's own fixed words, such as `the disc is not a folder of the runtime`), when a session folder is
replaced, and when a session leaves a process running (`REPLAY failed: a session left a process running`). A session
that started and did not run is a `not-run` entry. No path, label or log line is printed. The map is only written
with --apply.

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
                  (refused when a session did not run); prints `replay replayed=N failed=N`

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
        // A run that left a process has ended the replay already (FW-6), so only a run that did not run is left to
        // refuse here.
        if entries.iter().flat_map(|entry| &entry.runs).any(|run| !run.ran) {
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

/// argparse's usage line of the verb `bind`, under the command's name.
pub(super) const BIND_USAGE: &str = "menu bind [-h] {explorer,checker} DIR --runtime FILE --disc NAME --job NAME \
     --work DIR [--program FILE] [--folder NAME] [--cap N] [--maxsec N] [--map DIR] [--ids ID,ID,...]";

/// What `bind -h` prints after the usage line.
pub(super) const BIND_HELP: &str = "
Binds a role of the agent's command `lazymkv-menu` (T8-1): makes the command folder DIR, prepares the work folder
(BRIEF.md and, for the explorer, an empty folder scripts, for the checker ids.txt), copies the program into DIR as a new
file named lazymkv-menu and writes the role's state file lazymkv-menu.state.json beside it, last. DIR must lie outside
the work folder and must not hold the program or the state file already. Prints `BIND ok`, or `BIND failed: REASON` (a
fixed sentence, no path).

positional arguments:
  {explorer,checker}  the role
  DIR                 the command folder: it is made when missing (its parent must exist)

optional arguments:
  -h, --help       show this help message and exit
  --runtime FILE   the runtime file; its SHA-256 is pinned in the state
  --disc NAME      the disc tree below ROOT/disc
  --job NAME       the job below ROOT/run
  --work DIR       the agent's work folder; made when missing; it gets BRIEF.md and, for the explorer, scripts or,
                   for the checker, ids.txt, none of which may exist in it already
  --program FILE   the program to copy (default: lazymkv-menu beside lazymkv-dev); the copy is always named
                   lazymkv-menu (lazymkv-menu.exe on Windows), and a program inside the work folder is refused
  --folder NAME    the role's folder below the job (default explorer-1 or checker-1); it must not exist yet
  --cap N          the sessions of an explorer (default 150), or the runs of each id of a checker (default 2);
                   session numbers end at 999 (an explorer's e999, a checker's v-ID-999), so a larger cap is never
                   reached
  --maxsec N       the driver's seconds of each session, 1 to 3600 (default 300)
  --map DIR        the checker's map folder (required for the checker; its scripts are the ids' scripts)
  --ids ID,ID,...  the checker's ids (required for the checker); ids the map has no script for are left out

exit status: 0 when the role is bound; 1 when it is refused (`BIND failed: REASON`); 2 for an argument error.
";

/// The profile of every bound role (T8-1): region A, country us, every language eng.
fn bind_profile() -> Profile {
    let language = || "eng".to_string();
    Profile {
        region: "A".to_string(),
        country: "us".to_string(),
        menu_lang: language(),
        audio_lang: language(),
        pg_lang: language(),
    }
}

/// The program to copy (T8-1): `--program FILE`, else the file named `lazymkv-menu` (with the system's executable
/// suffix) in the folder of the running `lazymkv-dev`. Err is a fixed sentence.
fn bind_program(ctx: &Ctx, given: Option<&str>) -> Result<PathBuf, String> {
    let program = match given {
        Some(given) => ctx.abs(given),
        None => {
            let name = format!("{COMMAND}{}", std::env::consts::EXE_SUFFIX);
            let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|folder| folder.join(name)));
            match beside.filter(|path| path.is_file()) {
                Some(path) => path,
                None => return Err(format!("the program {COMMAND} was not found beside lazymkv-dev")),
            }
        }
    };
    let plain_file = std::fs::metadata(&program).is_ok_and(|meta| meta.is_file());
    if program.file_name().is_none() || !plain_file {
        return Err("the program file cannot be read".to_string());
    }
    Ok(program)
}

/// Copies `program` to the new file `to` (never over a file) and makes the copy executable. A partial copy is
/// removed (T8-2); when that fails too the error's text is `LEFTOVER`.
fn copy_program_new(program: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(program)?;
    let mut target = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let copied = std::io::copy(&mut source, &mut target).and_then(|_| target.flush());
    drop(target);
    match copied.and_then(|()| make_executable(to)) {
        Err(error) if std::fs::remove_file(to).is_ok() => Err(error),
        Err(_) => Err(std::io::Error::other(LEFTOVER)),
        Ok(()) => Ok(()),
    }
}

/// Sets the mode of the copy to `rwxr-xr-x` where the system has modes, whatever the umask or the original had.
#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// Windows has no such bit: a program's name ends in `.exe`.
#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// `menu bind ROLE DIR ...`: see the module's comment. `rest` is what follows the word `bind`.
pub(super) fn run_bind(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    const VERB: &str = "menu bind";
    const FLAGS: [&str; 10] = [
        "--runtime", "--disc", "--job", "--work", "--program", "--folder", "--cap", "--maxsec", "--map", "--ids",
    ];
    let mut parsed = Args::new(rest, &FLAGS);
    let mut flags = Vec::new();
    for name in FLAGS {
        match parsed.flag(name) {
            Ok(value) => flags.push(value),
            Err(message) => return usage_error(err, VERB, BIND_USAGE, &message),
        }
    }
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let role = match words.first().map(String::as_str) {
        None => None,
        Some("explorer") => Some(Role::Explorer),
        Some("checker") => Some(Role::Checker),
        Some(other) => {
            let choice = "(choose from 'explorer', 'checker')";
            let message = format!("argument ROLE: invalid choice: {} {choice}", py_repr_str(other));
            return usage_error(err, VERB, BIND_USAGE, &message);
        }
    };
    let flag = |name: &str| FLAGS.iter().position(|flag| *flag == name).and_then(|at| flags[at].clone());
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("ROLE");
    }
    if words.len() < 2 {
        missing.push("DIR");
    }
    for name in ["--runtime", "--disc", "--job", "--work"] {
        if flag(name).is_none() {
            missing.push(name);
        }
    }
    if role == Some(Role::Checker) {
        for name in ["--map", "--ids"] {
            if flag(name).is_none() {
                missing.push(name);
            }
        }
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, VERB, BIND_USAGE, &message);
    }
    if words.len() > 2 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[2..].join(" ")));
    }
    let role = role.unwrap_or(Role::Explorer);
    if role == Role::Explorer && (flag("--map").is_some() || flag("--ids").is_some()) {
        return usage_error(err, VERB, BIND_USAGE, "--map and --ids are for the checker only");
    }
    let default_cap = if role == Role::Explorer { EXPLORER_CAP_DEFAULT } else { CHECK_RUNS_DEFAULT };
    let cap = match flag("--cap").as_deref().map(str::parse::<u32>) {
        None => default_cap,
        Some(Ok(cap)) if cap >= 1 => cap,
        Some(_) => return usage_error(err, VERB, BIND_USAGE, "argument --cap: expected a number of 1 or more"),
    };
    let maxsec = match flag("--maxsec").as_deref().map(str::parse::<u32>) {
        None => SESSION_SECONDS,
        Some(Ok(seconds)) if (1..=3600).contains(&seconds) => seconds,
        Some(_) => return usage_error(err, VERB, BIND_USAGE, "argument --maxsec: expected a number from 1 to 3600"),
    };
    let ids: Vec<String> = flag("--ids").map(|ids| ids.split(',').map(String::from).collect()).unwrap_or_default();
    // An entry that is not a plain word of letters and digits (empty, or with a space) is a fault, not dropped.
    if ids.iter().any(|id| id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_alphanumeric())) {
        return usage_error(err, VERB, BIND_USAGE, "argument --ids: expected ids separated by commas");
    }
    let failed = |out: &mut dyn Write, reason: &str| {
        let _ = writeln!(out, "BIND failed: {reason}");
        1
    };
    let text = |name: &str| flag(name).unwrap_or_default();
    let folder = flag("--folder").unwrap_or_else(|| {
        let word = if role == Role::Explorer { "explorer" } else { "checker" };
        format!("{word}-1")
    });
    let binding = Binding {
        runtime: ctx.abs(&text("--runtime")),
        disc: text("--disc"),
        job: text("--job"),
        folder,
        work: ctx.abs(&text("--work")),
        profile: bind_profile(),
        maxsec,
    };
    let dir = ctx.abs(&words[1]);
    // Everything that can be refused before anything is made or written is refused here (T8-2, T8-3).
    let program = match bind_program(ctx, flag("--program").as_deref()) {
        Ok(program) => program,
        Err(reason) => return failed(out, &reason),
    };
    let map = (role == Role::Checker).then(|| ctx.abs(&text("--map")));
    let entries = match &map {
        None => Vec::new(),
        Some(map) => match check_entries(map, &BTreeMap::new(), &ids) {
            Ok(entries) if !entries.is_empty() => entries,
            Ok(_) => return failed(out, "no id has a script in the map"),
            Err(_) => return failed(out, "the map cannot be read"),
        },
    };
    if let Err(reason) = check_bind(&dir, &binding, cap, map.as_deref()) {
        return failed(out, &reason);
    }
    let scripts: Vec<&Path> = entries.iter().map(|entry| entry.script.as_path()).collect();
    if let Err(reason) = check_scripts(&binding, &scripts) {
        return failed(out, &reason);
    }
    if let Err(reason) = check_program(&binding, &program) {
        return failed(out, &reason);
    }
    // FW-8: the copy has the command's own name, whatever the given program's file is called.
    let copy = dir.join(format!("{COMMAND}{}", std::env::consts::EXE_SUFFIX));
    let state = dir.join(STATE_FILE);
    let dir_before = std::fs::symlink_metadata(&dir).ok();
    if dir_before.as_ref().is_some_and(|meta| !meta.is_dir()) {
        return failed(out, "the command folder cannot be made");
    }
    if [&copy, &state].iter().any(|path| std::fs::symlink_metadata(path).is_ok()) {
        return failed(out, "the command folder holds the program or the state file already");
    }
    if work_taken(role, &binding.work) {
        return failed(out, "the work folder already holds a file this bind would write");
    }
    // From here on, what this call makes is listed, and a failure removes it again, last made first (T8-2).
    let mut made: Vec<Made> = Vec::new();
    let result = (|| {
        if dir_before.is_none() {
            std::fs::create_dir(&dir).map_err(|_| "the command folder cannot be made".to_string())?;
            made.push(Made::Folder(dir.clone()));
        }
        let entry_ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
        match prepare_work(role, &binding.work, &entry_ids) {
            Ok(()) => {
                made.push(Made::File(binding.work.join("BRIEF.md")));
                match role {
                    Role::Explorer => made.push(Made::Folder(binding.work.join("scripts"))),
                    Role::Checker => made.push(Made::File(binding.work.join("ids.txt"))),
                }
            }
            Err(error) => return Err(failure(&error, "the work folder cannot be prepared")),
        }
        match copy_program_new(&program, &copy) {
            Ok(()) => made.push(Made::File(copy.clone())),
            Err(error) => return Err(failure(&error, "the program cannot be copied")),
        }
        match role {
            Role::Explorer => bind_explorer(&state, &binding, cap),
            Role::Checker => bind_checker(&state, &binding, cap, &entries),
        }
    })();
    match result {
        Ok(()) => {
            let _ = writeln!(out, "BIND ok");
            0
        }
        Err(reason) => {
            let leftover = if remove_made(&made) { "" } else { LEFTOVER };
            // A reason that already ends in the leftover words (a step could not clean up after itself) is not doubled.
            let said = if reason.ends_with(LEFTOVER) { String::new() } else { leftover.to_string() };
            failed(out, &format!("{reason}{said}"))
        }
    }
}

/// What one call of `run_bind` made, to be removed again when the bind fails (T8-2).
#[derive(Debug, PartialEq)]
enum Made {
    /// A folder this call made; removed only when empty.
    Folder(PathBuf),
    /// A file this call made with `create_new`.
    File(PathBuf),
}

/// The reason a step's error gives: `LEFTOVER` words alone when the step could not clean up after itself, else `fixed`.
fn failure(error: &std::io::Error, fixed: &str) -> String {
    if error.to_string() == LEFTOVER {
        format!("{fixed}{LEFTOVER}")
    } else {
        fixed.to_string()
    }
}

/// Removes what a failed bind made, last made first: a file by `remove_file`, a folder by `remove_dir` (so only an
/// empty one). Gives false when something could not be removed; the rest is still tried. Never touches anything not
/// listed.
fn remove_made(made: &[Made]) -> bool {
    let mut all = true;
    for item in made.iter().rev() {
        let removed = match item {
            Made::Folder(path) => std::fs::remove_dir(path),
            Made::File(path) => std::fs::remove_file(path),
        };
        all &= removed.is_ok();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    #[test]
    fn remove_made_removes_last_made_first_only_what_is_listed_and_a_folder_only_when_empty() {
        let tmp = Scratch::new("menu-bind-remove-made");
        tmp.write("cmd/program", "p");
        tmp.write("work/BRIEF.md", "b");
        tmp.write("work/mine.txt", "mine");
        std::fs::create_dir(tmp.0.join("work/scripts")).unwrap();
        let made = [
            Made::Folder(tmp.0.join("cmd")),
            Made::File(tmp.0.join("work/BRIEF.md")),
            Made::Folder(tmp.0.join("work/scripts")),
            Made::File(tmp.0.join("cmd/program")),
        ];
        assert!(remove_made(&made));
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work/BRIEF.md").exists());
        assert!(!tmp.0.join("work/scripts").exists());
        assert_eq!(std::fs::read_to_string(tmp.0.join("work/mine.txt")).unwrap(), "mine");
        // A folder that is not empty is not removed (never `remove_dir_all`), and the rest is still tried.
        tmp.write("cmd/other.txt", "o");
        tmp.write("work/BRIEF.md", "b");
        assert!(!remove_made(&made[..2]));
        assert!(tmp.0.join("cmd/other.txt").exists() && !tmp.0.join("work/BRIEF.md").exists());
    }

    #[test]
    fn a_step_that_could_not_clean_up_gives_the_leftover_words_and_no_path() {
        let leftover = std::io::Error::other(LEFTOVER);
        let said = failure(&leftover, "the program cannot be copied");
        assert_eq!(said, "the program cannot be copied; a leftover could not be removed");
        let plain = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(failure(&plain, "the program cannot be copied"), "the program cannot be copied");
    }
}
