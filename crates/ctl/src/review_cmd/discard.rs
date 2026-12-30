use std::io::{BufRead, BufReader, Write};

use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_dev::Args;
use lazymkv_platform::IpcConnector;
use serde_json::{json, Value};

use crate::engine_cmds::ENGINE_COMMANDS;
use crate::peer::ask;
use crate::{argument_error, Env};

use super::identity::{kind_word, typed_identity};
use super::{discarded, Session, NOTHING_CHANGED};

impl Session<'_> {
    /// `x`: asks the engine what a discard deletes, asks the owner to type `discard`, and only then sends it.
    pub(super) fn discard(&mut self) -> i32 {
        self.discard_this_sheet(None)
    }

    /// `r`, confirmed (T43-R23, T43-E46): as `x`, the engine's preview and the typed word, and only then `discard`
    /// with the identity to remember; it says the first half of sentence 29. A word that is not `discard` sends
    /// nothing, as at `x`; the engine's refusal (sentence 29's second half) is printed as any refusal is.
    pub(super) fn discard_remembering(&mut self) -> i32 {
        let remember = self.remembers();
        self.discard_this_sheet(remember)
    }

    /// The discard with the stamp of the sheet it was chosen on, so that the engine refuses it when the job has
    /// changed since (RF-R3).
    fn discard_this_sheet(&mut self, remember: Option<TmdbIdentity>) -> i32 {
        let given = Given { job: &self.job, remember, stamp: self.doc.stamp.as_deref() };
        discard_job(self.connector, given, Some(&mut self.input), &mut *self.out, &mut *self.err)
    }

    /// The identity `r` remembers (T43-R23): the one the owner picked in this run, else the one the sheet is built
    /// for, on a held job whose scan lists a title of the sheet's kind that was not ripped (`ReviewDoc.not_ripped`);
    /// None where `r` is not offered.
    pub(super) fn remembers(&self) -> Option<TmdbIdentity> {
        let identity = self.picked.or(self.built.identity);
        identity.filter(|_| !self.filed() && !self.after_copy() && self.doc.not_ripped > 0)
    }
}

/// The argument error of a `--remember` that is not an identity.
fn not_an_identity(given: &str) -> String {
    format!("--remember takes \"movie\" or \"tv\" and a TMDb ID, as in \"tv 900401\", not \"{given}\"")
}

/// `lazymkvctl discard JOB [--yes] [--remember "KIND ID"]` (`argv[0]` is `discard`): frees a job's data, and with
/// `--remember` stores the identity for the job's disc (phase 4 design, parts 8.4 and 12). At a terminal it asks the
/// engine what a discard deletes, asks the owner to type `discard`, and only then sends it; with `--yes` it sends only
/// `discard`. Without a terminal and without `--yes` nothing is sent. Exits 0 when the engine accepted or the owner
/// did not type the word; 1 when the engine refused; 2 for an argument error, a `--remember` that is not `movie` or
/// `tv` and a TMDb ID included; 4 when no engine answered.
pub(crate) fn discard(argv: &[String], env: Env) -> i32 {
    let Env { connector, stdin, out, err, interactive, .. } = env;
    let mut args = Args::new(&argv[1..], &["--yes", "--remember"]);
    let yes = args.switch("--yes");
    let remember = args.flag("--remember").and_then(|given| match given {
        Some(given) => typed_identity(&given).map(Some).ok_or_else(|| not_an_identity(&given)),
        None => Ok(None),
    });
    let parsed = remember.and_then(|remember| {
        args.positionals().and_then(|mut left| match left.len() {
            0 => Err("the following arguments are required: JOB".to_string()),
            1 => Ok((left.remove(0), remember)),
            _ => Err(format!("unrecognized arguments: {}", left[1..].join(" "))),
        })
    });
    let (job, remember) = match parsed {
        Ok(given) if yes || interactive => given,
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
    let mut input = BufReader::new(stdin);
    // The command shows no sheet, so it has no stamp to send.
    let given = Given { job: &job, remember, stamp: None };
    discard_job(connector, given, if yes { None } else { Some(&mut input) }, out, err)
}

/// What a discard is asked for: the job, the identity to remember for its disc, and the stamp of the sheet it was
/// chosen on.
#[derive(Clone, Copy)]
struct Given<'a> {
    job: &'a str,
    remember: Option<TmdbIdentity>,
    stamp: Option<&'a str>,
}

/// The discard of `given`: with `input`, the preview and the question first, and nothing is sent unless the owner types
/// the word; without it (`--yes`), `discard` alone.
fn discard_job(
    connector: Option<&dyn IpcConnector>,
    given: Given<'_>,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let job = given.job;
    if let Some(input) = input {
        let preview = match ask(connector, "discard_preview", json!({"job": job})) {
            Ok(preview) => preview,
            Err(failure) => return failure.report(err),
        };
        if !confirm_discard(job, &preview, input, &mut *out) {
            let _ = writeln!(out, "{NOTHING_CHANGED}");
            return 0;
        }
    }
    send_discard(connector, given, out, err)
}

/// Sends `discard` for `given`, with the identity and the stamp that it has, and says what the engine's `ok` means: the
/// rip is deleted, or with an identity the first half of sentence 29.
fn send_discard(
    connector: Option<&dyn IpcConnector>,
    Given { job, remember, stamp }: Given<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let mut payload = json!({"job": job});
    if let Some(stamp) = stamp {
        payload["stamp"] = json!(stamp);
    }
    if let Some(identity) = remember {
        payload["remember"] = serde_json::to_value(identity).expect("an identity serialises");
    }
    match ask(connector, "discard", payload) {
        Ok(_) => {
            let said = remember.map_or_else(|| discarded(job), remembered);
            let _ = writeln!(out, "{said}");
            0
        }
        Err(failure) => failure.report(err),
    }
}

/// Sentence 29's first half: the disc is remembered as `identity`, and is planned as its kind when put in again.
fn remembered(identity: TmdbIdentity) -> String {
    let planned = if identity.kind == TmdbKind::Tv { "a show" } else { "a film" };
    format!(
        "Discarded. The disc is remembered as {} {}: put it in again and it is planned as {planned}.",
        kind_word(identity.kind),
        identity.id
    )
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
