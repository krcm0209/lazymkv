//! `lazymkvctl report JOB` (PU-11): writes one readable text file about one job, and sends nothing. It talks to no
//! engine and opens no connection: it reads the job's folder and has `lazymkv_core::report` make the text. That module
//! can cut only the names that it is told, and it finds more of them in any file, so it gets every file that can be
//! read, those that never go into a report too, and what this PC and its user are called.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_core::naming::is_hiding_mark;
use lazymkv_core::record::job_id_shaped;
use lazymkv_core::report::{full_report, small_report, write, JobFiles, Made, ThisPc};
use lazymkv_dev::evidence::Ctx;
use lazymkv_dev::Args;
use lazymkv_platform::{account_names, read_plain};

use crate::{argument_error, Env};

/// The command's name as typed.
const NAME: &str = "report";

/// The largest file of a job that is read, 32 MB; a larger one is named as left out.
const FILE_MAX: u64 = 32 * 1024 * 1024;

/// How long before the files that could not be read are tried once more: the engine can hold one while it writes it.
const PAUSE: Duration = Duration::from_millis(200);

/// How many names of the disc the screen shows, and how many characters of each.
const NAMES_SHOWN: usize = 5;
const NAME_CHARS: usize = 60;

/// How many numbers a default file name is tried with before the command gives up.
const NUMBERS: u32 = 1000;

/// The two characters that part a path.
const SLASHES: [char; 2] = ['/', '\\'];

/// Where a job's ID is found: `status` has the unfinished jobs and the newest finished ones, `history` the finished.
const WHERE_JOBS_ARE: &str = "lazymkvctl status lists the jobs, and lazymkvctl history the older ones";
const NOTHING_SENT: &str = "Nothing was sent. Open the file and read it before you give it to anyone.";
const WENT_WRONG: &str = "The first part of the file names what was left out because something was wrong.";

/// The words after the command's name.
struct Request {
    job: String,
    small: bool,
    to: Option<String>,
    data: Option<String>,
}

/// `lazymkvctl report JOB [--small] [--to FILE] [--data DIR]` (`argv[0]` is `report`): exit 0 when the file is
/// written, 1 when the job or the file could not be read or written, 2 for a wrong argument.
pub(crate) fn run(argv: &[String], env: Env) -> i32 {
    let request = match parse(&argv[1..]) {
        Ok(request) => request,
        Err(message) => return argument_error(env.err, NAME, &message),
    };
    let Some(data) = request.data.as_deref().map(|data| env.ctx.abs(data)).or_else(default_data) else {
        let message = "argument --data is needed: there is no default data folder here";
        return argument_error(env.err, NAME, message);
    };
    match made(env.ctx, &request, &data) {
        Ok(said) => {
            let _ = env.out.write_all(said.as_bytes());
            0
        }
        Err(line) => {
            let _ = writeln!(env.err, "{line}");
            1
        }
    }
}

fn parse(words: &[String]) -> Result<Request, String> {
    let mut args = Args::new(words, &["--small", "--to", "--data"]);
    let small = args.switch("--small");
    let to = args.flag("--to")?;
    let data = args.flag("--data")?;
    let mut words = args.positionals()?.into_iter();
    let job = words.next().ok_or("the following arguments are required: JOB")?;
    let more: Vec<String> = words.collect();
    if !more.is_empty() {
        return Err(format!("unrecognized arguments: {}", more.join(" ")));
    }
    // A job ID's shape holds no part of a path, so JOB cannot name another folder.
    if !job_id_shaped(&job) {
        return Err(format!("argument JOB: {} is not a job ID; {WHERE_JOBS_ARE}", harmless(&job)));
    }
    Ok(Request { job, small, to, data })
}

/// The engine's own data folder, which only Windows has.
fn default_data() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        lazymkv_platform::win::program_data()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The line on standard error for something that could not be done.
fn fault(what: impl std::fmt::Display) -> String {
    format!("lazymkvctl {NAME}: error: {what}")
}

/// Makes the report and writes its file: what to print, or the line for standard error.
fn made(ctx: &Ctx, request: &Request, data: &Path) -> Result<String, String> {
    let folder = job_folder(data, &request.job)?;
    let files = job_files(&folder, &|path| read_plain(path, FILE_MAX), &|| std::thread::sleep(PAUSE))
        .map_err(|error| fault(format_args!("could not read {}: {error}", folder.display())))?;
    let pc = this_pc(&ctx.env, data, &account_names());
    let version = lazymkv_core::VERSION;
    let made = if request.small {
        small_report(&files, &pc, version)
    } else {
        full_report(&files, &pc, version)
    };
    let made = made.map_err(fault)?;
    let text = write(&made.report);
    let path = save(ctx, request, text.as_bytes()).map_err(fault)?;
    let wrote = format!("Wrote {} ({} KB).", path.display(), text.len().div_ceil(1024));
    let mut lines = if request.small {
        vec![wrote, "It does not say which disc it is.".to_string()]
    } else {
        // Each part of a report comes from one file, so the rest of the job's files stayed out.
        let out = (files.files.len() + files.unreadable.len()).saturating_sub(made.report.sections.len());
        said(wrote, &made, out)
    };
    if !made.left_out.is_empty() {
        lines.push(WENT_WRONG.to_string());
    }
    lines.push(NOTHING_SENT.to_string());
    Ok(lines.join("\n") + "\n")
}

/// The job's folder below the data folder. A folder that cannot be read is not the same as a job that is not there.
fn job_folder(data: &Path, job: &str) -> Result<PathBuf, String> {
    fs::metadata(data)
        .map_err(|error| fault(format_args!("could not read the data folder {}: {error}", data.display())))?;
    let folder = data.join("jobs").join(job);
    match fs::symlink_metadata(&folder) {
        Ok(found) if found.is_dir() => Ok(folder),
        Ok(_) => Err(fault(format_args!("{} is not a plain folder, so lazymkv does not read it", folder.display()))),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(format!(
            "There is no job {job} here. {WHERE_JOBS_ARE}. A disc that lazymkv could not read at all gets no job, and \
             so no report."
        )),
        Err(error) => Err(fault(format_args!("could not read {}: {error}", folder.display()))),
    }
}

/// Every file of a job's folder, by its name below it with `/` between the parts, in the order of the names. A link is
/// not followed. It and whatever else cannot be read go to `unreadable` by their names. A file that cannot be read for
/// a moment, as while the engine writes it, is tried once more: all such files after one `pause`.
pub(crate) fn job_files(
    folder: &Path,
    read: &dyn Fn(&Path) -> io::Result<Vec<u8>>,
    pause: &dyn Fn(),
) -> io::Result<JobFiles> {
    let mut files = JobFiles::default();
    let mut held = Vec::new();
    walk(folder, "", read, &mut files, &mut held)?;
    if !held.is_empty() {
        pause();
        for (name, path) in held {
            match read(&path) {
                Ok(bytes) => files.files.push((name, bytes)),
                Err(_) => files.unreadable.push(name),
            }
        }
    }
    files.files.sort();
    files.unreadable.sort();
    Ok(files)
}

/// Adds the files of one folder, whose names start with `prefix`; those to try again go to `held`.
fn walk(
    folder: &Path,
    prefix: &str,
    read: &dyn Fn(&Path) -> io::Result<Vec<u8>>,
    files: &mut JobFiles,
    held: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let path = entry.path();
        // The entry's own type: that of a link says neither folder nor file.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                if walk(&path, &format!("{name}/"), read, files, held).is_err() {
                    files.unreadable.push(name);
                }
            }
            Ok(kind) if kind.is_file() => match read(&path) {
                Ok(bytes) => files.files.push((name, bytes)),
                // What `read_plain` refuses for what the file is stays refused.
                Err(error) if error.kind() == ErrorKind::InvalidInput => files.unreadable.push(name),
                Err(_) => held.push((name, path)),
            },
            _ => files.unreadable.push(name),
        }
    }
    Ok(())
}

/// What is private about this PC: the names that the environment gives, those of `accounts`, and the folders of the
/// user and of the engine. The names of the variables are read without regard to case, since Windows does not mind it.
/// `accounts` is there for Windows' Administrator protection, where a raised program's environment names a hidden
/// account and not the user.
pub(crate) fn this_pc(env: &BTreeMap<String, String>, data: &Path, accounts: &[String]) -> ThisPc {
    let values = |wanted: &'static str| {
        let found = env.iter().filter(move |(name, value)| name.eq_ignore_ascii_case(wanted) && !value.is_empty());
        found.map(|(_, value)| value.clone())
    };
    let mut pc = ThisPc {
        user_names: ["USERNAME", "USER"].into_iter().flat_map(values).collect(),
        computer_names: ["COMPUTERNAME", "USERDOMAIN"].into_iter().flat_map(values).collect(),
        folders: Vec::new(),
    };
    for home in ["USERPROFILE", "HOME"].into_iter().flat_map(values) {
        let last = home.trim_end_matches(SLASHES).rsplit(SLASHES).next().unwrap_or_default();
        // A drive alone, such as `C:`, is nobody's name.
        if !last.is_empty() && !last.ends_with(':') {
            pc.user_names.push(last.to_string());
        }
        pc.folders.push(home);
    }
    for account in accounts {
        if !pc.user_names.iter().any(|name| name.eq_ignore_ascii_case(account)) {
            pc.user_names.push(account.clone());
        }
    }
    pc.folders.push(data.display().to_string());
    pc
}

/// Writes the report to a new file and gives its path. The file of `--to` must not be there yet; a default name that is
/// taken gets ` (2)` and so on. Each is made with `create_new`, so no file is ever written over, also when two commands
/// run at once.
fn save(ctx: &Ctx, request: &Request, bytes: &[u8]) -> Result<PathBuf, String> {
    let cannot = |path: &Path, error: io::Error| format!("could not write {}: {error}", path.display());
    if let Some(to) = &request.to {
        let path = ctx.abs(to);
        let file = File::create_new(&path).map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => format!("{to} is there already, and lazymkv writes over no file"),
            _ => cannot(&path, error),
        })?;
        return fill(&path, file, bytes).map(|()| path);
    }
    // A job ID is 32 characters of its disc, a dash and its number.
    let stem = match request.job.split_once('-') {
        Some((disc, number)) if !request.small => format!("lazymkv-report-{}-{number}", &disc[..8]),
        _ => "lazymkv-report-small".to_string(),
    };
    let mut names = (1..=NUMBERS).map(|number| match number {
        1 => format!("{stem}.txt"),
        _ => format!("{stem} ({number}).txt"),
    });
    let taken = || format!("{stem}.txt and every number after it are taken; name the file with --to");
    let free = names.find_map(|name| {
        let path = ctx.cwd.join(name);
        match File::create_new(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => None,
            file => Some((path, file)),
        }
    });
    let (path, file) = free.ok_or_else(taken)?;
    // The current folder can be one that this person cannot write to, such as that of an installed program.
    let file = file.map_err(|error| format!("{}. Name another place with --to FILE.", cannot(&path, error)))?;
    fill(&path, file, bytes).map(|()| path)
}

/// Writes the whole report into its new file.
fn fill(path: &Path, mut file: File, bytes: &[u8]) -> Result<(), String> {
    // A share can tell only at the end that it did not take the bytes.
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    finish(path, written)
}

/// What the writing of a new file came to. A piece that was written half is removed, and the sentence says so.
pub(crate) fn finish(path: &Path, written: io::Result<()>) -> Result<(), String> {
    written.map_err(|error| {
        let piece = match fs::remove_file(path) {
            Ok(()) => "What was written of it is removed.",
            Err(_) => "A piece of it is left there.",
        };
        format!("could not write {}: {error}. {piece}", path.display())
    })
}

/// The first lines about a full report: where it is, which disc it shows, what was taken out and what stayed out.
fn said(wrote: String, made: &Made, out: usize) -> Vec<String> {
    let mut lines = vec![wrote, about(&made.disc_names)];
    // The look for this goes by hints: it can be wrong, and it can miss a name, so nothing is said when it finds none.
    if made.names_this_pc {
        lines.push(
            "One of the disc's names in the file may hold a name of this PC or its user. A report made with --small \
             holds none of them."
                .to_string(),
        );
    }
    let cuts = made.cuts;
    // In the words of the file itself: a count holds more than its first word says.
    let taken = [
        (cuts.paths, "path or address", "paths and addresses"),
        (cuts.names, "name of this PC or title from TMDb", "names of this PC and titles from TMDb"),
        (cuts.unknown, "value that lazymkv does not know", "values that lazymkv does not know"),
    ];
    let taken: Vec<String> = taken
        .into_iter()
        .filter(|(number, _, _)| *number > 0)
        .map(|(number, one, more)| format!("{number} {}", if number == 1 { one } else { more }))
        .collect();
    let taken = if taken.is_empty() { "nothing".to_string() } else { taken.join(", ") };
    let out = match out {
        0 => "no files".to_string(),
        1 => "1 file".to_string(),
        _ => format!("{out} files"),
    };
    lines.push(format!("Taken out: {taken}. Left out: {out}."));
    lines
}

/// The line that says which disc the file shows, by the first of its names (PR-R3).
fn about(names: &[String]) -> String {
    if names.is_empty() {
        return "The file shows which disc it is. If you do not want to share that, use --small.".to_string();
    }
    let shown: Vec<String> = names
        .iter()
        .take(NAMES_SHOWN)
        .map(|name| {
            let name = harmless(name);
            let mut chars = name.chars();
            let start: String = chars.by_ref().take(NAME_CHARS).collect();
            let rest = if chars.next().is_some() { "..." } else { "" };
            format!("\"{start}{rest}\"")
        })
        .collect();
    let more = match names.len().saturating_sub(NAMES_SHOWN) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let says = if names.len() == 1 { "that name says" } else { "one of those names says" };
    format!(
        "It is about the disc {}{more}. If {says} something you do not want to share, use --small.",
        shown.join(", ")
    )
}

/// A text of a disc or of an argument as the terminal can show it: a control character becomes a space, and a mark
/// that turns a line around or shows nothing is left out. So neither can move the cursor or hide what stands there.
fn harmless(text: &str) -> String {
    let is_mark = |c: char| {
        is_hiding_mark(c)
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{2028}'..='\u{2029}' | '\u{206a}'..='\u{206f}')
            || matches!(c, '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
    };
    text.chars().filter(|&c| !is_mark(c)).map(|c| if c.is_control() { ' ' } else { c }).collect()
}
