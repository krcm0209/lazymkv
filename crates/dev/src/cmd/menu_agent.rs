//! `lazymkv-dev menu run RUN --runtime FILE --disc NAME --job NAME --agent FILE [--slug NAME] [--disc-id SHA1]
//! [--listing-sig SIG] [--region R] [--country C] [--menu-lang L] [--audio-lang L] [--pg-lang L] [--program FILE]
//! [--worker FILE] [--keep-sessions] [--launcher FILE --menu-work DIR --java-home DIR]` (agent mode step 5, Task 9;
//! the last three are `menu_run`'s): runs one disc with the user's own agent program
//! through `lazymkv_tools::menu_agent::run::run_disc` and prints the run's `ROLE` and `STAGE` lines as they come,
//! then one last line, `RUN ok stage=STAGE reason=WORDS` (exit 0) or `RUN failed stage=STAGE reason=WORDS` (exit 1),
//! the reason's spaces written as dashes. An argument fault is a usage error (exit 2). An agent file that cannot be
//! read or is not of its form is refused before anything is made, as a failed run at stage `prepare`. The verb prints
//! only what `run_disc` gives it and its last line: no path, no label, no log line, nothing of the agent file (SA-1,
//! SA-19).

use super::menu::{NAME, USAGE};
use super::menu_run::{place_options, places_for, PLACE_FLAGS};
use crate::evidence::Ctx;
use crate::{usage_error, Args};
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::settings::Settings;
use lazymkv_platform::{native_guard, read_plain, Host};
use lazymkv_tools::menu_agent::command::AgentCommands;
use lazymkv_tools::menu_agent::run::{run_disc, RunLimits, RunPlan};
use lazymkv_tools::menu_run::command::COMMAND;
use lazymkv_tools::menu_run::Profile;
use lazymkv_tools::{CancelToken, Limits, ToolCtx};
use serde_json::json;
use std::io::Write;
#[cfg(not(windows))]
use std::path::Path;
use std::path::PathBuf;

/// argparse's usage line of the verb `run`, under the command's name.
pub(super) const RUN_USAGE: &str = "menu run [-h] RUN --runtime FILE --disc NAME --job NAME --agent FILE \
     [--slug NAME] [--disc-id SHA1] [--listing-sig SIG] [--region R] [--country C] [--menu-lang L] [--audio-lang L] \
     [--pg-lang L] [--program FILE] [--worker FILE] [--keep-sessions] \
     [--launcher FILE --menu-work DIR --java-home DIR]";

/// What `run -h` prints after the usage line.
pub(super) const RUN_HELP: &str = "
Runs one disc with the user's own agent program (SA-1): starts the agent for the explorer, the checker and, when a
reading is in dispute, the reader, between the stages of the map builder, and makes the menu map in the new folder
RUN. Prints the lines `ROLE ...` and `STAGE ...` as they come and the last line `RUN ok stage=STAGE reason=WORDS` or
`RUN failed stage=STAGE reason=WORDS` (the reason's spaces written as dashes). No path, label, reading or log line is
printed. The folder RUN holds run.json, the map, each role's folder, the guard's folder and a copy of every session's
logs; the job's session folders are removed after their logs are copied and read back, unless --keep-sessions is given.

positional arguments:
  RUN                  the run folder: it must not exist, its parent must

optional arguments:
  -h, --help           show this help message and exit
  --runtime FILE       the runtime file
  --disc NAME          the disc tree below ROOT/disc
  --job NAME           the job below ROOT/run; it must not exist yet
  --agent FILE         a JSON file (at most 64 KiB) with the agent command: a list (the program, then its arguments)
                       or an object with `explorer` and, when wanted, `checker` and `reader`; `{brief}` and `{work}`
                       in an argument are replaced by full paths
  --slug NAME          the disc's slug for the map (default: the disc's name)
  --disc-id SHA1       the disc's ID hash for the map
  --listing-sig SIG    the disc's listing signature for the map
  --region R           the player's region A, B or C (default A)
  --country C          the player's country, two letters (default us)
  --menu-lang L        the menu language, three letters (default eng)
  --audio-lang L       the audio language, three letters (default eng)
  --pg-lang L          the subtitle language, three letters (default eng)
  --program FILE       the program bound as lazymkv-menu (default: lazymkv-menu beside lazymkv-dev)
  --worker FILE        the text recognition worker (default: lazymkv-ocr beside lazymkv-dev); it need not exist
                       when no frame is to be read
  --keep-sessions      leave the job's session folders after their logs are copied
  --launcher FILE, --menu-work DIR, --java-home DIR
                       the launcher, the folder that stands for ROOT and Java's home, which a runtime file of the
                       second form needs; all three or none, and none with a file of the first form

exit status: 0 when the run ended well (last line RUN ok); 1 when it failed (last line RUN failed); 2 for an argument
error.
";

/// The agent file's size limit: 64 KiB.
const AGENT_FILE_MAX: u64 = 64 * 1024;
/// An agent file that does not read as a plain file within its limit.
const AGENT_UNREAD: &str = "the agent file cannot be read";
/// The worker's name beside the running program.
const WORKER: &str = "lazymkv-ocr";

/// The flags of the verb, switches included.
const FLAGS: [&str; 15] = [
    "--runtime",
    "--disc",
    "--job",
    "--agent",
    "--slug",
    "--disc-id",
    "--listing-sig",
    "--region",
    "--country",
    "--menu-lang",
    "--audio-lang",
    "--pg-lang",
    "--program",
    "--worker",
    "--keep-sessions",
];

/// A host with the system clock only: the run needs the time and nothing else of a host.
#[cfg(not(windows))]
struct ClockHost;

#[cfg(not(windows))]
impl Host for ClockHost {
    fn now_unix(&self) -> u64 {
        self.now_ms() / 1000
    }

    fn now_ms(&self) -> u64 {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
    }

    fn local_date(&self) -> String {
        date_text(self.now_unix())
    }

    fn local_time(&self, unix_ms: u64) -> String {
        lazymkv_platform::localtime::format_local_time(unix_ms, 0)
    }

    fn makemkv_app_key(&self) -> Option<String> {
        None
    }

    fn makemkv_debug_log(&self) -> Option<PathBuf> {
        None
    }

    fn running_processes(&self) -> Vec<String> {
        Vec::new()
    }

    fn volume_label(&self, _root: &Path) -> Option<String> {
        None
    }

    fn default_install_path(&self, _tool: lazymkv_core::job::Tool) -> Option<PathBuf> {
        None
    }

    fn user_writable(&self, _path: &Path) -> bool {
        true
    }
}

/// The system's host: `WinHost` on Windows, `ClockHost` elsewhere.
fn system_host() -> Box<dyn Host> {
    #[cfg(windows)]
    {
        Box::new(lazymkv_platform::win::WinHost::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(ClockHost)
    }
}

/// `YYYY-MM-DD` of a count of seconds since 1970-01-01 (UTC).
fn date_text(unix_secs: u64) -> String {
    let (year, month, day) = civil_date(unix_secs);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Today's date in UTC.
fn utc_today() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    date_text(now.map(|elapsed| elapsed.as_secs()).unwrap_or(0))
}

/// The file `name` (with the system's executable suffix) in the folder of the running `lazymkv-dev`, whether it
/// exists or not.
fn beside(name: &str) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    match std::env::current_exe().ok().and_then(|exe| exe.parent().map(|folder| folder.join(&file))) {
        Some(path) => path,
        None => PathBuf::from(file),
    }
}

/// The last line of a run: the reason's spaces are dashes, nothing else is changed.
fn last_line(ok: bool, stage: &str, reason: &str) -> String {
    format!("RUN {} stage={stage} reason={}", if ok { "ok" } else { "failed" }, reason.replace(' ', "-"))
}

/// `menu run RUN ...`: see the module's comment. `rest` is what follows the word `run`.
pub(super) fn run_run(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    const VERB: &str = "menu run";
    let mut parsed = Args::new(rest, &[FLAGS.as_slice(), &PLACE_FLAGS].concat());
    let mut flags = Vec::new();
    for name in &FLAGS[..14] {
        match parsed.flag(name) {
            Ok(value) => flags.push(value),
            Err(message) => return usage_error(err, VERB, RUN_USAGE, &message),
        }
    }
    let keep_sessions = parsed.switch("--keep-sessions");
    let options = match place_options(&mut parsed) {
        Ok(options) => options,
        Err(message) => return usage_error(err, VERB, RUN_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let flag = |name: &str| FLAGS.iter().position(|flag| *flag == name).and_then(|at| flags[at].clone());
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("RUN");
    }
    for name in ["--runtime", "--disc", "--job", "--agent"] {
        if flag(name).is_none() {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, VERB, RUN_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let text = |name: &str, default: &str| flag(name).unwrap_or_else(|| default.to_string());
    let profile = Profile::from_value(&json!({
        "region": text("--region", "A"),
        "country": text("--country", "us"),
        "menu_lang": text("--menu-lang", "eng"),
        "audio_lang": text("--audio-lang", "eng"),
        "pg_lang": text("--pg-lang", "eng"),
    }));
    let profile = match profile {
        Ok(profile) => profile,
        Err(message) => return usage_error(err, VERB, RUN_USAGE, &message),
    };
    let finish = |out: &mut dyn Write, ok: bool, stage: &str, reason: &str| {
        let _ = writeln!(out, "{}", last_line(ok, stage, reason));
        let _ = out.flush();
        i32::from(!ok)
    };
    let agent = ctx.abs(&text("--agent", ""));
    let commands = match read_plain(&agent, AGENT_FILE_MAX) {
        Ok(bytes) => match AgentCommands::from_json(&bytes) {
            Ok(commands) => commands,
            Err(reason) => return finish(out, false, "prepare", &reason),
        },
        Err(_) => return finish(out, false, "prepare", AGENT_UNREAD),
    };
    let run = ctx.abs(&words[0]);
    let runtime = ctx.abs(&text("--runtime", ""));
    let places = match places_for(ctx, &runtime, options.as_ref()) {
        Ok(places) => places,
        Err(reason) => return finish(out, false, "prepare", &reason),
    };
    let disc = text("--disc", "");
    let job = text("--job", "");
    let slug = text("--slug", &disc);
    let program = flag("--program").map_or_else(|| beside(COMMAND), |given| ctx.abs(&given));
    let worker = flag("--worker").map_or_else(|| beside(WORKER), |given| ctx.abs(&given));
    let date = utc_today();
    let disc_id = flag("--disc-id");
    let listing_sig = flag("--listing-sig");
    let plan = RunPlan {
        run: &run,
        runtime: &runtime,
        places: places.as_ref(),
        java_version: None,
        disc: &disc,
        job: &job,
        slug: &slug,
        disc_id_sha1: disc_id.as_deref(),
        listing_sig: listing_sig.as_deref(),
        date: &date,
        profile,
        commands: &commands,
        program: &program,
        worker: &worker,
        limits: RunLimits::default(),
        keep_sessions,
        env: &[],
    };
    let host = system_host();
    let limits = Limits::from_settings(&Settings::default());
    let guard = native_guard();
    let tools = ToolCtx {
        guard: &*guard,
        host: &*host,
        limits: &limits,
        cancel: CancelToken::default(),
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|_: f64| {},
    };
    let end = run_disc(&tools, &plan, &mut |line| {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    });
    finish(out, end.ok, end.stage, &end.reason)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_of_seconds_is_its_utc_date() {
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(951_782_400), "2000-02-29");
        assert_eq!(date_text(1_797_292_800), "2026-12-15");
        assert_eq!(date_text(1_797_292_800 + 86_399), "2026-12-15");
    }

    #[test]
    fn the_last_line_has_dashes_for_spaces_and_nothing_else_changed() {
        assert_eq!(last_line(true, "finish", "done"), "RUN ok stage=finish reason=done");
        assert_eq!(
            last_line(false, "prepare", "the agent command never names {brief}"),
            "RUN failed stage=prepare reason=the-agent-command-never-names-{brief}"
        );
    }
}
