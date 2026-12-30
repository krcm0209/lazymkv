//! lazymkv-ctl: lazymkvctl's commands. plan, decide and retune run locally through lazymkv_dev::dispatch; licenses and export-models run here over the texts and model bytes this program carries, and report over a job's folder; the rest go to the engine over IPC (design parts 4.1, 9.5, 9.6, 11.4).

use lazymkv_dev::cmd::{decide, plan};
use lazymkv_dev::evidence::{default_spec, Ctx};
use lazymkv_dev::forms::read_forms;
use lazymkv_dev::{Args, COMMANDS};
use lazymkv_platform::IpcConnector;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

mod engine_cmds;
mod keep_cmd;
pub mod licenses;
pub mod menu_remove;
pub mod models;
mod peer;
mod report;
mod review_cmd;
pub mod setup;
mod share_login;
mod store_secret;

pub use share_login::{TakeOver, Vault, NO_VAULT};

/// What lazymkvctl reads and writes: the dev context, the engine connector (the named pipe's client on Windows, design
/// part 3.3; None on Linux and macOS, S38), and the three streams (design parts 9.5, 9.6). Def: T27, T3-12.
/// Use: T27, T28, T3-12.
pub struct Env<'a> {
    /// The working folder, environment and runner that the local commands run over.
    pub ctx: &'a Ctx,
    /// The way to the engine; None when the build has no transport, as on Linux and macOS (S38).
    pub connector: Option<&'a dyn IpcConnector>,
    /// Standard input, which `secret set` reads its value from.
    pub stdin: &'a mut dyn Read,
    /// Standard output.
    pub out: &'a mut dyn Write,
    /// Standard error.
    pub err: &'a mut dyn Write,
    /// Whether standard input is a terminal: only then do `review` (phase 3 design, part 6.3) and `keep ask` ask their
    /// questions.
    pub interactive: bool,
}

/// The commands lazymkvctl runs itself through lazymkv-dev's dispatcher (design part 9.5, P23). Def: T27. Use: T27, T28.
pub const LOCAL_COMMANDS: [&str; 3] = ["plan", "decide", "retune"];

/// The commands lazymkvctl runs itself with what it carries, or over files (design parts 9.6, 11.4; ARCH-17; OR-3;
/// MR3-R22; PU-11), `setup`, the installer's, and `store-secret`, the app's: none of lazymkv-dev's commands.
/// Def: T5-23; OR-3. Use: T5-23, T5-26, OR-3.
pub const OWN_COMMANDS: [&str; 7] =
    ["licenses", "export-models", "share-login", "store-secret", "menu-remove", "report", "setup"];

/// The message of exit 4 when this build has no engine transport (design part 4.2, S38). Def: T27. Use: T27, T28.
pub const NO_TRANSPORT: &str = "lazymkvctl: no engine transport exists in this build";

/// The message of exit 4 when no engine is running (design part 9.6). Def: T27. Use: T28.
pub const NOT_RUNNING: &str = "lazymkvctl: no engine is running";

/// The message of exit 4 when the engine turned the connection away (design part 9.6). Def: T27. Use: T28.
pub const REFUSED: &str = "lazymkvctl: the engine refused the connection";

/// The message of exit 4 when only an elevated client may reach the engine (design part 9.6). Def: T27. Use: T28.
pub const NOT_ELEVATED: &str = "lazymkvctl: run lazymkvctl elevated to reach the engine";

/// retune's eight flags (`lazymkv_dev::cmd::retune::FLAGS`, held equal by `the_relay_reads_retunes_own_flag_list`)
/// plus "--jobs", for reading a relayed retune's words. Design part 9.6; V10. Def: T27. Use: T27, T28, T5-22.
pub(crate) const RETUNE_RELAY_FLAGS: [&str; 9] = [
    "--evidence",
    "--set",
    "--snapshot",
    "--compare",
    "--spec",
    "--allow-unmeasured",
    "--subtitles",
    "--text",
    "--jobs",
];

/// The first part of `lazymkvctl --help`, the commands run here; `write_usage` adds the engine commands (S88, PF-33,
/// design parts 9.5, 9.6).
const USAGE: &str = "\
usage: lazymkvctl <command> [arguments]

commands run here (design parts 9.5, 9.6):
  plan <slug|recording dir|scan file> [lazymkv-dev plan's flags]   or   plan --job ID
  decide (<slug> <label> | --rec DIR) [lazymkv-dev decide's flags]   or   decide --job ID --title KEY
  retune [lazymkv-dev retune's flags]   or   retune --jobs [lazymkv-dev retune's flags]
  licenses [--models]
  export-models DIR
  share-login SHARE
  store-secret NAME [PIPE]  store a key or a password that lazymkv could not (run without administrator rights)
  menu-remove [--runs]  remove agent mode's set-up, or with --runs its runs' folders (run without administrator rights)
  report JOB [--small] [--to FILE] [--data DIR]      write a file about one job, to attach to a bug report
  setup check|stop|start|undo      for the installer
";

/// Writes `lazymkvctl --help`'s words: USAGE, then one indented line per `ENGINE_COMMANDS` synopsis (PF-33).
fn write_usage(w: &mut dyn Write) {
    let _ = w.write_all(USAGE.as_bytes());
    let _ = writeln!(w, "\ncommands sent to the engine (design part 9.6):");
    for (_, synopsis) in engine_cmds::ENGINE_COMMANDS {
        let _ = writeln!(w, "  {synopsis}");
    }
}

/// What some commands need from the machine, each None where a build has none of it. `main.rs` fills it on Windows.
/// Def: the installer's tasks, task 5. Use: `run_with`.
#[derive(Default)]
pub struct Parts<'a> {
    /// Where `share-login` stores a share's login (OR-3) and `store-secret` any secret.
    pub vault: Option<Vault<'a>>,
    /// For `menu-remove` (MR3-R22).
    pub removal: Option<menu_remove::Removal<'a>>,
    /// For `setup`.
    pub setup: Option<setup::SetupNeeds<'a>>,
}

/// lazymkvctl's entry with nothing of the machine's: `run_with` with no `Parts`, so `share-login` exits 4 with
/// NO_VAULT, and `store-secret`, `menu-remove` and `setup` exit 4 as off Windows. Def: T27. Use: T27, T28.
pub fn run(argv: &[String], env: Env) -> i32 {
    run_with(argv, env, Parts::default())
}

/// lazymkvctl's entry: `argv` excludes the program name; returns the exit code of design part 9.6. `parts` is what the
/// machine has for the commands that need more than `env`. Def: T27; OR-3. Use: T27, T28, OR-3.
pub fn run_with(argv: &[String], env: Env, parts: Parts) -> i32 {
    let Some(name) = argv.first() else {
        write_usage(env.err);
        return 2;
    };
    if name == "--help" || name == "-h" {
        write_usage(env.out);
        return 0;
    }
    if name == "share-login" {
        return share_login::run(argv, env, parts.vault);
    }
    if name == "store-secret" {
        return store_secret::run(argv, env, parts.vault);
    }
    if name == "menu-remove" {
        return menu_remove::run(argv, env, parts.removal);
    }
    if name == "setup" {
        return setup::run(argv, env, parts.setup);
    }
    if name == "report" {
        return report::run(argv, env);
    }
    if OWN_COMMANDS.contains(&name.as_str()) {
        return own(argv, env);
    }
    if LOCAL_COMMANDS.contains(&name.as_str()) {
        return local(argv, env);
    }
    if name == "review" {
        return review_cmd::run(argv, env);
    }
    if name == "discard" {
        return review_cmd::discard(argv, env);
    }
    if name == "keep" {
        return keep_cmd::run(argv, env);
    }
    if engine_cmds::ENGINE_COMMANDS.iter().any(|(command, _)| command == name) {
        return engine_cmds::run(argv, env);
    }
    if COMMANDS.iter().any(|(command, _, _)| *command == name.as_str()) {
        let _ = writeln!(env.err, "lazymkvctl: {name} is a lazymkv-dev command, not a lazymkvctl command");
        return 2;
    }
    let _ = writeln!(env.err, "lazymkvctl: unknown command {name}");
    write_usage(env.err);
    2
}

/// `lazymkvctl <name>: error: <message>` on `err` and exit 2, the form of every argument error (design part 9.6).
/// Def: T27. Use: T27, T28.
pub(crate) fn argument_error(err: &mut dyn Write, name: &str, message: &str) -> i32 {
    let _ = writeln!(err, "lazymkvctl {name}: error: {message}");
    2
}

/// `licenses` or `export-models` (`argv[0]`); returns the exit code (design part 9.6; call 15, call 16).
/// `licenses` alone prints `licenses_text` for this program's own path, exit 1 with the message when a
/// bundled licence cannot be read; `licenses --models`, with nothing after it, prints `licenses::models_text` alone and
/// reads no file, so the release's `licenses\ocrs-models.txt` is written by this program (the review of pull request
/// #21 (X9)); `export-models DIR` takes one folder, through `ctx.abs`, and writes the models there; a DIR starting with
/// `-` is refused (a folder of that name is given as `./-name`).
fn own(argv: &[String], env: Env) -> i32 {
    let name = argv[0].as_str();
    let rest = &argv[1..];
    if name == "licenses" {
        if rest.len() == 1 && rest[0] == "--models" {
            let _ = env.out.write_all(licenses::models_text().as_bytes());
            return 0;
        }
        if !rest.is_empty() {
            return argument_error(env.err, name, &format!("unrecognized arguments: {}", rest.join(" ")));
        }
        return match licenses::licenses_text(std::env::current_exe().ok().as_deref()) {
            Ok(text) => {
                let _ = env.out.write_all(text.as_bytes());
                0
            }
            Err(message) => {
                let _ = writeln!(env.err, "lazymkvctl licenses: error: {message}");
                1
            }
        };
    }
    let Some(dir) = rest.first() else {
        return argument_error(env.err, name, "the following arguments are required: DIR");
    };
    if rest.len() > 1 {
        return argument_error(env.err, name, &format!("unrecognized arguments: {}", rest[1..].join(" ")));
    }
    if dir.starts_with('-') {
        return argument_error(env.err, name, &format!("unrecognized arguments: {dir}"));
    }
    let dir = env.ctx.abs(dir);
    match models::export_models(&dir) {
        Ok(()) => {
            let _ = writeln!(env.out, "wrote {}", dir.join(lazymkv_ocr_models::DETECTION_NAME).display());
            let _ = writeln!(env.out, "wrote {}", dir.join(lazymkv_ocr_models::RECOGNITION_NAME).display());
            0
        }
        Err(message) => argument_error(env.err, name, &message),
    }
}

/// A command of `LOCAL_COMMANDS` (`argv[0]`): with no `--job` and no `--jobs` it runs through lazymkv-dev's
/// dispatcher, so the documents, the exit codes and dev's stderr are identical (design part 9.5, P23, S37); otherwise
/// the engine form (`--job ID`, `--job ID --title KEY`, `--jobs`) goes to the engine through `engine_cmds::relay`.
fn local(argv: &[String], env: Env) -> i32 {
    let name = argv[0].as_str();
    let forms = match read_forms(name, &argv[1..]) {
        Ok(forms) => forms,
        Err(message) => return argument_error(env.err, name, &message),
    };
    if forms.job.is_none() && !forms.jobs {
        let mut words = vec![name.to_string()];
        words.extend(forms.words);
        return lazymkv_dev::dispatch(env.ctx, &words, env.out, env.err);
    }
    engine_cmds::relay(argv, env)
}

/// The spec path of `retune --jobs` (design part 9.6): `--spec`'s value through `ctx.abs`, else
/// `evidence::default_spec(ctx)`; Err is an `Args` error text (an ambiguous prefix such as `--s` included, T27-r1), or
/// "the following arguments are required: --spec" (retune.rs:83's sentence) when neither gives a path. Def: T27.
/// Use: T27, T28.
pub(crate) fn retune_spec(ctx: &Ctx, words: &[String]) -> Result<PathBuf, String> {
    let mut args = Args::new(words, &RETUNE_RELAY_FLAGS);
    let spec = args.flag("--spec")?;
    args.rest()?;
    match spec {
        Some(given) => Ok(ctx.abs(&given)),
        None => default_spec(ctx).ok_or_else(|| "the following arguments are required: --spec".to_string()),
    }
}

/// decide's path flags: `decide::FLAGS` without `--selection`, whose value is a choice, not a path (V10's ruling).
/// plan's path flags are all of `plan::FLAGS`. `--menu`, a map folder or file, is a path (menu maps increment 3), and so
/// is `--overrides`, a review.json (phase 3 design, part 6.4), `--again`, a job's state.json (T34-R6),
/// `--sessions`, a job's sessions.json (T42-R20), `--planned`, a job's state.json (T44-R15), and `--folder`, a job's
/// folder.json (LF-R15). Def: PR #14 review round 1 (V10), P3-T7. Use: PR #14 review round 1 (V10), P3-T8, P3-T12,
/// P3-T16.
pub(crate) const DECIDE_PATH_FLAGS: [&str; 13] = [
    "--rec", "--text", "--settings", "--tmdb-search", "--tmdb-record", "--remembered", "--overrides", "--again",
    "--evidence", "--menu", "--sessions", "--planned", "--folder",
];

/// retune's path flags that take one path, sent again made absolute (V10). Def: T5-22. Use: T5-22.
pub(crate) const RETUNE_PATH_FLAGS: [&str; 3] = ["--snapshot", "--compare", "--text"];

/// Whether `word`, before the first `--`, names `--evidence` as `Args` reads it over `RETUNE_RELAY_FLAGS`: it starts
/// with `--`, is not `--` alone, and its text before any `=` is `--evidence` or a prefix no other entry starts with.
fn names_evidence(word: &str) -> bool {
    if !word.starts_with("--") || word == "--" {
        return false;
    }
    let option = word.split_once('=').map_or(word, |(option, _)| option);
    option == "--evidence"
        || ("--evidence".starts_with(option)
            && !RETUNE_RELAY_FLAGS.iter().any(|flag| *flag != "--evidence" && flag.starts_with(option)))
}

/// An `--evidence` value with each half of `DIR=TEXTDIR`, split at the first `=`, made absolute with `ctx.abs` when it
/// is not; an empty half stays empty, as it names no folder.
fn evidence_value(ctx: &Ctx, value: &str) -> String {
    let abs = |half: &str| {
        if half.is_empty() || Path::new(half).is_absolute() {
            half.to_string()
        } else {
            ctx.abs(half).to_string_lossy().into_owned()
        }
    };
    match value.split_once('=') {
        Some((dir, text)) => format!("{}={}", abs(dir), abs(text)),
        None => abs(value),
    }
}

/// The words of a relayed retune with each relative `--evidence` value made absolute where it stands (G2;
/// R4-commands-47, 48): the value split at its first `=` into DIR and TEXTDIR, each half that is not absolute replaced
/// by `ctx.abs` of it, written back as `DIR=TEXTDIR` or `DIR`; in the `=` form the word keeps its own flag text before
/// the `=`. A word before the first `--` names `--evidence` when it starts with `--`, is not `--` alone, and its text
/// before any `=` is `--evidence` or a prefix that no other entry of `RETUNE_RELAY_FLAGS` starts with, as `Args` reads
/// it; without the `=` form its value is the next word. None when `Args::new(&argv[1..],
/// &RETUNE_RELAY_FLAGS).flags("--evidence")` is an error (a value missing), and the caller then sends the words
/// unchanged, so the child prints dev's own error. Def: T5-22. Use: T5-22.
pub(crate) fn evidence_in_place(ctx: &Ctx, argv: &[String]) -> Option<Vec<String>> {
    if argv.is_empty() || Args::new(&argv[1..], &RETUNE_RELAY_FLAGS).flags("--evidence").is_err() {
        return None;
    }
    let mut words = argv.to_vec();
    let mut at = 1;
    while at < words.len() && words[at] != "--" {
        if !names_evidence(&words[at]) {
            at += 1;
            continue;
        }
        match words[at].split_once('=') {
            Some((flag, value)) => {
                words[at] = format!("{flag}={}", evidence_value(ctx, value));
                at += 1;
            }
            // `flags` read a value for every `--evidence`, so the next word is this one's.
            None if at + 1 < words.len() => {
                words[at + 1] = evidence_value(ctx, &words[at + 1]);
                at += 2;
            }
            None => return None,
        }
    }
    Some(words)
}

/// The words of a relayed plan, decide or retune (`argv[0]`), with each path flag whose value is relative sent again,
/// made absolute with `ctx.abs` against lazymkvctl's working folder (V10's ruling), since the child runs in the
/// engine's. The words after the name are read with the child's own declared flags (`plan::FLAGS`, `decide::FLAGS`,
/// `RETUNE_RELAY_FLAGS`), so a prefix, the `=` form and a repeat resolve as they do in the child; the added words go
/// at the first `--`, else at the end, in the path list's order (`plan::FLAGS`, `DECIDE_PATH_FLAGS`,
/// `RETUNE_PATH_FLAGS`), after the values they override, which the child's last-wins reads. A retune's `--evidence`
/// accumulates, so its values are replaced in place (`evidence_in_place`) instead of sent again, which would read a
/// folder twice (G2). An absolute value, or a path flag not given, adds nothing. Any other name, or a path flag with
/// no value, gives `argv` unchanged, and the child prints dev's own error and exits 2. `--job` and `--title` cannot
/// confuse the reading: `read_forms` accepted them, their values never start with `-`, and `--t` is ambiguous in
/// decide's list, so `Args::flag` skips it. A drive-relative value such as `D:alt.json` stays drive-relative.
/// Def: PR #14 review round 1 (V10). Use: PR #14 review round 1 (V10), T5-22.
pub(crate) fn relayed_paths(ctx: &Ctx, argv: &[String]) -> Vec<String> {
    let (declared, paths): (&[&str], &[&str]) = match argv.first().map(String::as_str) {
        Some("plan") => (&plan::FLAGS[..], &plan::FLAGS[..]),
        Some("decide") => (&decide::FLAGS[..], &DECIDE_PATH_FLAGS[..]),
        Some("retune") => (&RETUNE_RELAY_FLAGS[..], &RETUNE_PATH_FLAGS[..]),
        _ => return argv.to_vec(),
    };
    let given = argv;
    let argv = if given[0] == "retune" {
        match evidence_in_place(ctx, given) {
            Some(words) => words,
            None => return given.to_vec(),
        }
    } else {
        given.to_vec()
    };
    let mut args = Args::new(&argv[1..], declared);
    let mut added = Vec::new();
    for flag in paths {
        match args.flag(flag) {
            Ok(Some(value)) if !Path::new(&value).is_absolute() => {
                added.extend([flag.to_string(), ctx.abs(&value).to_string_lossy().into_owned()]);
            }
            Ok(_) => {}
            Err(_) => return given.to_vec(),
        }
    }
    let at = argv.iter().position(|word| word == "--").unwrap_or(argv.len());
    let mut words = argv[..at].to_vec();
    words.extend(added);
    words.extend_from_slice(&argv[at..]);
    words
}

#[cfg(test)]
mod tests;
