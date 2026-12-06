use std::io::{BufRead, BufReader, Write};

use lazymkv_dev::Args;
use serde_json::{json, Value};

use crate::engine_cmds::ENGINE_COMMANDS;
use crate::{argument_error, Env};

use super::peer::Peer;
use super::{discarded, Session, NOTHING_CHANGED};

impl Session<'_> {
    /// `x`: asks the engine what a discard deletes, asks the owner to type `discard`, and only then sends it.
    pub(super) fn discard(&mut self) -> i32 {
        discard_job(&mut self.peer, &self.job, Some(&mut self.input), &mut *self.out, &mut *self.err)
    }
}

/// `lazymkvctl discard JOB [--yes]` (`argv[0]` is `discard`): frees a job's data. At a terminal it asks the engine
/// what a discard deletes, asks the owner to type `discard`, and only then sends it; with `--yes` it sends only
/// `discard`. Without a terminal and without `--yes` nothing is sent. Exits 0 when the engine accepted or the owner
/// did not type the word; 1 when the engine refused; 2 for an argument error; 4 when no engine answered.
pub(crate) fn discard(argv: &[String], env: Env) -> i32 {
    let Env { connector, stdin, out, err, interactive, .. } = env;
    let mut args = Args::new(&argv[1..], &["--yes"]);
    let yes = args.switch("--yes");
    let parsed = args.positionals().and_then(|mut left| match left.len() {
        0 => Err("the following arguments are required: JOB".to_string()),
        1 => Ok(left.remove(0)),
        _ => Err(format!("unrecognized arguments: {}", left[1..].join(" "))),
    });
    let job = match parsed {
        Ok(job) if yes || interactive => job,
        Ok(_) => {
            let message = "discard asks you to type the word discard, which needs a terminal; to discard without \
                           asking, add --yes";
            return argument_error(err, "discard", message);
        }
        Err(message) => {
            let synopsis = ENGINE_COMMANDS.iter().find(|(command, _)| *command == "discard").map_or("discard", |(_, text)| text);
            let _ = writeln!(err, "usage: lazymkvctl {synopsis}");
            return argument_error(err, "discard", &message);
        }
    };
    let mut peer = match Peer::connect(connector) {
        Ok(peer) => peer,
        Err(message) => {
            let _ = writeln!(err, "{message}");
            return 4;
        }
    };
    let mut input = BufReader::new(stdin);
    discard_job(&mut peer, &job, if yes { None } else { Some(&mut input) }, out, err)
}

/// The discard of `job` on `peer`: with `input`, the preview and the question first, and nothing is sent unless the
/// owner types the word; without it (`--yes`), `discard` alone.
fn discard_job(peer: &mut Peer, job: &str, input: Option<&mut dyn BufRead>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Some(input) = input {
        let preview = match peer.ask("discard_preview", json!({"job": job})) {
            Ok(preview) => preview,
            Err(failure) => return failure.report(err),
        };
        if !confirm_discard(job, &preview, input, &mut *out) {
            let _ = writeln!(out, "{NOTHING_CHANGED}");
            return 0;
        }
    }
    match peer.ask("discard", json!({"job": job})) {
        Ok(_) => {
            let _ = writeln!(out, "{}", discarded(job));
            0
        }
        Err(failure) => failure.report(err),
    }
}

/// A size in decimal gigabytes with one decimal, as `41.3 GB`.
fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The question before a discard, asked on `out` and answered on `input` (ruling T32-E15; shared with `lazymkvctl
/// discard`). `preview` is the engine's reply to `discard_preview`: `{"bytes", "files"}` for the job's staging folder,
/// with `{"kept_files", "kept_bytes"}` when it keeps a `replaced` folder (ruling T33-R10), which the question says,
/// or `{"unknown": <reason>}` when its size is not known. The question names `job` (ruling T32-E28). True only when
/// the next line read is the word `discard`, white space around it ignored; any other line, or the end of the input,
/// is false.
pub(crate) fn confirm_discard(job: &str, preview: &Value, input: &mut dyn BufRead, out: &mut dyn Write) -> bool {
    let counted = (preview.get("bytes").and_then(Value::as_u64), preview.get("files").and_then(Value::as_u64));
    let size = match counted {
        (Some(bytes), Some(1)) => format!("1 file, {}", gigabytes(bytes)),
        (Some(bytes), Some(files)) => format!("{files} files, {}", gigabytes(bytes)),
        _ => {
            let reason = match preview.get("unknown") {
                Some(Value::String(reason)) => reason.clone(),
                Some(other) => other.to_string(),
                None => "the engine gave no size".to_string(),
            };
            format!("its size is unknown ({reason})")
        }
    };
    let kept_of = |key: &str| preview.get(key).and_then(Value::as_u64);
    let kept = match (kept_of("kept_files"), kept_of("kept_bytes")) {
        (Some(files @ 1..), Some(bytes)) => {
            let noun = if files == 1 { "library file" } else { "library files" };
            format!(
                " It keeps {files} {noun} that replace moved aside ({}) in this job's replaced folder until its \
                 retention ends.",
                gigabytes(bytes)
            )
        }
        _ => String::new(),
    };
    let _ = writeln!(
        out,
        "Discard deletes job {job}'s rip: {size}.{kept} The disc would have to be ripped again. Type discard to go on:"
    );
    let _ = out.flush();
    let mut typed = String::new();
    matches!(input.read_line(&mut typed), Ok(read) if read > 0) && typed.trim() == "discard"
}
