//! `lazymkv-dev copy-proof <rip.mkv> --to <folder> --ffmpeg <program> --ffprobe <program> [--keep] [--reads]`: tries
//! FFmpeg's copy and the quick check of a finished film on one real rip, before the engine uses them and again for each
//! later build of FFmpeg (phase 2 design, part 11.3). Both are the code that ships, `lazymkv_tools`; this module only
//! makes up a layout that changes as much as one can, and prints what they say, the times they take, and whether
//! MakeMKV's own numbers in the rip's header hold (FM-R16). It also compares the fields of `ffprobe`'s two answers that
//! say how to decode and show the pictures and the sound, which the engine does not.
//!
//! With `--reads` the very same copy goes into the null device. So FFmpeg refuses what it refuses in a real one, and
//! its numbers are compared, but no file is made whose header, set-up and pieces could be looked at.
//!
//! It makes `<folder>/copy-proof.mkv`, though not with `--reads`, and its records in the folder `<folder>/copy-proof`.
//! What it makes may not be there before, and is deleted at its end unless `--keep` is given. A stop by Ctrl+C or by
//! closing the window does the same on Windows; on other systems it ends the command at once and leaves them.
//!
//! Anyone may see what it prints: numbers, codecs, kinds, languages and words of its own. A line of FFmpeg's or an
//! error goes through `Private` first. The last line is `RESULT ok` (exit code 0) or `RESULT FAILED: <first reason>`
//! (1). Wrong arguments give exit code 2 and are not repeated, since they may hold a title. The progress goes to
//! standard error, a line for each tenth.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_core::disc::{StreamKind, DURATION_MATCH_S};
use lazymkv_core::ipc::{OutputStream, CANCELLED};
use lazymkv_core::recording::files::{FileHeader, MkvTrack};
use lazymkv_core::settings::Settings;
use lazymkv_core::tracks::layout::{Layout, OutputTrack};
use lazymkv_core::verify::VerifyReport;
use lazymkv_platform::{native_guard, Host, ProcessGuard};
use lazymkv_tools::{
    copy_counts, copy_final, count_differences, final_args, header, makemkv_count, mark_and_text, miscounted,
    picture_seconds, piece_differences, pieces, read_piece, with_suffix, CancelToken, CopyCounts, Limits,
    MakeMkvCount, Piece, PieceListing, Side, ToolCtx, TrackCount, TrackPair,
};
use serde_json::{Map, Value};

use super::menu_agent::system_host;
use crate::evidence::Ctx;
use crate::{usage_error, Args};

const NAME: &str = "copy-proof";

/// The arguments after the command's name. Def: FM-7. Use: FM-7.
pub const SYNOPSIS: &str = "<rip.mkv> --to <folder> --ffmpeg <program> --ffprobe <program> [--keep] [--reads]";

/// Where `--reads` copies to: the file of this system that keeps nothing. Def: FM-7. Use: FM-6, FM-7.
pub const NULL_DEVICE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// The most kinds of FFmpeg's lines that are shown.
const KINDS: usize = 10;

/// How long a delete that fails is tried again, and how often. With the pause after a kill it ends within the 5 seconds
/// that Windows gives a program whose window was closed.
const DELETE_FOR: Duration = Duration::from_secs(2);
const DELETE_AGAIN: Duration = Duration::from_millis(100);

/// What the command line asks for.
struct Asked {
    rip: PathBuf,
    /// The folder that everything is written into.
    to: PathBuf,
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    keep: bool,
    reads: bool,
}

/// The command, registered in COMMANDS as "copy-proof". Def: FM-7. Use: FM-7.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let asked = match asked(ctx, args) {
        Ok(asked) => asked,
        Err(message) => return usage_error(err, NAME, &format!("{NAME} {SYNOPSIS}"), &message),
    };
    let cancel = CancelToken::default();
    #[cfg(windows)]
    {
        let stop = cancel.clone();
        if lazymkv_platform::win::on_console_stop(Box::new(move || stop.cancel())).is_err() {
            let _ = writeln!(err, "a stop with Ctrl+C will leave what was made");
        }
    }
    // Not through `err`, which cannot go into the callback. Standard error may be locked, but by this thread, which is
    // the one that calls back.
    let tell = |tenth: u32| drop(writeln!(io::stderr(), "{} %", tenth * 10));
    prove(&asked, &*native_guard(), &*system_host(), cancel, &tell, out)
}

/// The arguments, checked. The `Err` never repeats one, since it may hold a title.
fn asked(ctx: &Ctx, args: &[String]) -> Result<Asked, String> {
    let mut parsed = Args::new(args, &["--to", "--ffmpeg", "--ffprobe", "--keep", "--reads"]);
    let (to, ffmpeg, ffprobe) = (parsed.flag("--to")?, parsed.flag("--ffmpeg")?, parsed.flag("--ffprobe")?);
    let (keep, reads) = (parsed.switch("--keep"), parsed.switch("--reads"));
    let words = parsed.positionals().map_err(|_| "there is an argument that copy-proof does not know")?;
    let given = [("<rip.mkv>", words.first()), ("--to", to.as_ref()), ("--ffmpeg", ffmpeg.as_ref()),
        ("--ffprobe", ffprobe.as_ref())];
    let missing: Vec<&str> = given.iter().filter(|(_, value)| value.is_none()).map(|(name, _)| *name).collect();
    if !missing.is_empty() {
        return Err(format!("the following arguments are required: {}", missing.join(", ")));
    }
    if words.len() > 1 {
        return Err("there is more than one rip".to_string());
    }
    let [rip, to, ffmpeg, ffprobe] = given.map(|(_, value)| value.map_or_else(PathBuf::new, |path| ctx.abs(path)));
    for (there, message) in [
        (rip.is_file(), "the rip is not there"),
        (to.is_dir(), "--to names no folder"),
        (ffmpeg.is_file(), "--ffmpeg names no file"),
        (ffprobe.is_file(), "--ffprobe names no file"),
    ] {
        if !there {
            return Err(message.to_string());
        }
    }
    Ok(Asked { rip, to, ffmpeg, ffprobe, keep, reads })
}

impl Asked {
    fn copy(&self) -> PathBuf {
        self.to.join("copy-proof.mkv")
    }

    fn records(&self) -> PathBuf {
        self.to.join("copy-proof")
    }

    /// Makes the copy, still empty, and the folder of the records. `Err` when either is there already, and then
    /// nothing is left of this: what `delete` removes is always the command's own.
    fn make(&self) -> Result<(), String> {
        let refused = |name: &str, error: io::Error| match error.kind() {
            ErrorKind::AlreadyExists => format!("<folder> already holds {name}"),
            _ => format!("{name} cannot be made in <folder>: {error}"),
        };
        if !self.reads {
            File::create_new(self.copy()).map_err(|error| refused("copy-proof.mkv", error))?;
        }
        fs::create_dir(self.records()).map_err(|error| {
            if !self.reads {
                let _ = fs::remove_file(self.copy());
            }
            refused("copy-proof", error)
        })
    }

    fn delete(&self) -> Result<(), String> {
        // One limit for both, and both are tried, whatever the first one gives.
        let until = Instant::now() + DELETE_FOR;
        let copy = if self.reads { Ok(()) } else { deleted(until, || fs::remove_file(self.copy())) };
        let records = deleted(until, || fs::remove_dir_all(self.records()));
        copy.and(records).map_err(|error| format!("what was made could not be deleted: {error}"))
    }
}

/// Tries `delete` again until `until`, since another program may hold a file for a moment; once at least.
fn deleted(until: Instant, delete: impl Fn() -> io::Result<()>) -> io::Result<()> {
    loop {
        match delete() {
            Err(_) if Instant::now() < until => thread::sleep(DELETE_AGAIN),
            ended => return ended,
        }
    }
}

/// The command after its arguments: the exit code. `tell` gets each new tenth of the copy.
fn prove(
    asked: &Asked,
    guard: &dyn ProcessGuard,
    host: &dyn Host,
    cancel: CancelToken,
    tell: &(dyn Fn(u32) + Sync),
    out: &mut dyn Write,
) -> i32 {
    let told = AtomicU32::new(0);
    // The engine's own limits, but for the pause after a kill: it is there for MakeMKV, and Windows gives a program
    // whose window was closed only 5 seconds, in which the copy has to be deleted.
    let limits = Limits { after_kill: Duration::from_secs(1), ..Limits::from_settings(&Settings::default()) };
    let tools = ToolCtx {
        guard,
        host,
        limits: &limits,
        cancel,
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|done: f64| {
            if let Some(tenth) = new_tenth(&told, done) {
                tell(tenth);
            }
        },
    };
    let mut proof = Proof { asked, tools: &tools, private: Private::of(asked), out, fault: None };
    match asked.make() {
        Err(why) => proof.fault(&why),
        Ok(()) => {
            if let Err(why) = proof.run() {
                proof.fault(&why);
            }
            if let Err(why) = if asked.keep { Ok(()) } else { asked.delete() } {
                proof.fault(&why);
            }
        }
    }
    let result = proof.fault.as_ref().map_or_else(|| "ok".to_string(), |why| format!("FAILED: {why}"));
    proof.say(&format!("RESULT {result}"));
    i32::from(proof.fault.is_some())
}

/// The tenth that `done` has newly reached; `told` is the last one that was given.
fn new_tenth(told: &AtomicU32, done: f64) -> Option<u32> {
    let tenth = (done * 10.0) as u32;
    (told.fetch_max(tenth, Ordering::SeqCst) < tenth).then_some(tenth)
}

/// One run of the command.
struct Proof<'a> {
    asked: &'a Asked,
    tools: &'a ToolCtx<'a>,
    private: Private,
    out: &'a mut dyn Write,
    /// The first thing that was wrong.
    fault: Option<String>,
}

impl Proof<'_> {
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.out, "{line}");
    }

    /// Prints what is wrong, and remembers it when it is the first. The sentences of the drivers hold file names.
    fn fault(&mut self, what: &str) {
        let what = self.private.without_places(what);
        self.say(&what);
        self.fault.get_or_insert(what);
    }

    /// Prints each difference that a comparison found, or that there is none.
    fn compared(&mut self, what: &str, differences: Vec<String>) {
        if differences.is_empty() {
            self.say(&format!("{what}: no difference"));
        }
        for difference in differences {
            self.fault(&format!("{what}: {difference}"));
        }
    }

    /// What a driver gave, with a cancel before everything else.
    fn ended<T>(&self, program: &str, ran: io::Result<Result<T, String>>) -> Result<T, String> {
        if self.tools.cancel.is_cancelled() {
            return Err(CANCELLED.to_string());
        }
        ran.unwrap_or_else(|error| Err(format!("{program} could not run: {error}")))
    }

    /// The header of a file, and the answer of `ffprobe` that it was read from, which stands in the record `out`.
    fn header(&self, file: &Path, out: &Path) -> Result<(FileHeader, Value), String> {
        const ODD: &str = "the header of a file does not read";
        let read = header(self.tools, &self.asked.ffprobe, file, out).map(|read| read.map_err(String::from));
        // The sentence about an answer that does not read begins with its record, and may repeat a title from it.
        let private = |why: &String| why.starts_with(&out.display().to_string());
        let header =
            self.ended("ffprobe", read).map_err(|why| if private(&why) { ODD.to_string() } else { why })?;
        let answer = fs::read(out).map_err(|error| format!("the header of a file cannot be read again: {error}"))?;
        Ok((header, serde_json::from_slice(&answer).map_err(|_| ODD)?))
    }

    /// The whole proof. `Err` holds why it could not go on; what else is wrong is in `fault`.
    fn run(&mut self) -> Result<(), String> {
        let bytes = fs::metadata(&self.asked.rip).map_err(|error| format!("<rip> cannot be read: {error}"))?.len();
        let (rip, answer) = self.header(&self.asked.rip, &self.asked.records().join("rip-header.json"))?;
        // Before anything of FFmpeg's is printed.
        self.private.learn(names_in(&answer));
        let seconds = picture_seconds(&rip);
        self.say(&format!("rip: {:.2} GiB, {} tracks, {} chapters, {seconds} s of pictures",
            bytes as f64 / f64::from(1 << 30), rip.tracks.len(), chapters(&rip)));
        // Attachments are not carried over (FM-R15). Anything else that the header leaves out would be lost unseen.
        match no_tracks(&answer, &rip) {
            (0, 0) => {}
            (attachments, 0) => self.say(&format!("streams that are no tracks: {attachments} attachments, 0 others")),
            (attachments, others) =>
                self.fault(&format!("streams that are no tracks: {attachments} attachments, {others} others")),
        }
        self.copy(&rip, &answer, bytes, seconds)
    }

    /// The copy, and all that is compared: with `--reads` its numbers alone, since it leaves no file. `answer` is what
    /// `ffprobe` said of the rip.
    fn copy(&mut self, rip: &FileHeader, answer: &Value, bytes: u64, seconds: u64) -> Result<(), String> {
        let (asked, layout) = (self.asked, layout(rip)?);
        let (copy, out) = (asked.copy(), asked.records().join("copy.txt"));
        let (to, name) = if asked.reads { (Path::new(NULL_DEVICE), "read") } else { (copy.as_path(), "copy") };
        let args = final_args(to, &layout, &staged(&layout), rip, &asked.rip)?;
        let started = Instant::now();
        let copied = copy_final(self.tools, &asked.ffmpeg, &args, bytes, &out);
        self.say(&format!("{name}: {}", since(started)));
        let errors = errors(&out);
        for line in words(errors.as_deref(), &self.private) {
            self.say(&line);
        }
        self.ended("ffmpeg", copied)?;

        let pairs: Vec<TrackPair> = (0..).zip(&layout.tracks)
            .map(|(finished, track)| TrackPair { rip: track.stream, finished, kind: track.kind }).collect();
        if !asked.reads {
            match self.header(&copy, &asked.records().join("copy-header.json")) {
                Ok((finished, answer_of_copy)) => {
                    self.compared("header", header_differences(&layout, rip, &finished));
                    self.compared("set-up", set_up_differences(&pairs, answer, &answer_of_copy));
                }
                Err(why) if why == CANCELLED => return Err(why),
                Err(why) => self.fault(&format!("header: {why}")),
            }
        }
        let counts = copy_counts(&errors.unwrap_or_default());
        self.numbers(rip, &counts);
        self.compared("counts", count_differences(&pairs, rip, &counts).all());
        if asked.reads {
            return Ok(());
        }

        let in_rip: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(Side::Rip)).collect();
        let in_copy: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(Side::Finished)).collect();
        for piece in pieces(seconds, &pairs) {
            let place = place(*piece);
            let of_rip = self.piece(&format!("{place}, rip"), &asked.rip, *piece, seconds, &in_rip)?;
            let of_copy = self.piece(&format!("{place}, copy"), &copy, *piece, seconds, &in_copy)?;
            // FM-R34, as in the engine.
            for (side, listing) in [(Side::Rip, &of_rip), (Side::Finished, &of_copy)] {
                let whole = listing.as_ref().filter(|_| *piece == Piece::Whole);
                if let Some(why) = whole.and_then(|listing| miscounted(&pairs, side, listing, &counts)) {
                    self.fault(&format!("{place}: {why}"));
                }
            }
            if let (Some(of_rip), Some(of_copy)) = (of_rip, of_copy) {
                self.compared(place, piece_differences(&pairs, *piece, seconds, &of_rip, &of_copy));
            }
        }
        Ok(())
    }

    /// Reads a piece of a file and prints the packets of `tracks`, in this order. None when it could not be read,
    /// which is a fault, but the other pieces are still worth reading; `Err` after a cancel.
    fn piece(&mut self, name: &str, file: &Path, piece: Piece, seconds: u64, tracks: &[(u32, StreamKind)])
        -> Result<Option<PieceListing>, String> {
        let out = self.asked.records().join("piece.txt");
        let started = Instant::now();
        let read = read_piece(self.tools, &self.asked.ffprobe, file, piece, seconds, tracks, &out);
        let took = since(started);
        match self.ended("ffprobe", read) {
            Ok(listing) => {
                let packets: Vec<String> =
                    tracks.iter().map(|(track, _)| listing.packets(*track).to_string()).collect();
                self.say(&format!("{name}: {took}, packets by track {}", packets.join(" ")));
                Ok(Some(listing))
            }
            Err(why) if why == CANCELLED => Err(why),
            Err(why) => {
                self.fault(&format!("{name}: {why}"));
                Ok(None)
            }
        }
    }

    /// Prints MakeMKV's numbers of every track against FFmpeg's. A missing one is no failure for the engine (FM-R16),
    /// but it is one here, since these numbers are what is to be proved. The bytes of text prove nothing.
    fn numbers(&mut self, rip: &FileHeader, counts: &CopyCounts) {
        for track in &rip.tracks {
            let read = u32::try_from(track.id).ok().and_then(|id| counts.read.get(&id));
            self.say(&numbers_line(track, read));
        }
        let missing = |count: &MakeMkvCount| count.packets.is_none() || (count.bytes.is_none() && !count.text);
        let missing = rip.tracks.iter().map(makemkv_count).filter(missing).count();
        if missing > 0 {
            self.fault(&format!("MakeMKV's numbers are missing for {missing} of {} tracks", rip.tracks.len()));
        }
    }
}

/// The time since `started`, as it is printed.
fn since(started: Instant) -> String {
    format!("{:.1} s", started.elapsed().as_secs_f64())
}

/// All that the program of the run `out` wrote to standard error; None when that cannot be read.
fn errors(out: &Path) -> Option<String> {
    let errors = fs::read(with_suffix(out, ".stderr")).ok()?;
    Some(String::from_utf8_lossy(&errors).into_owned())
}

fn place(piece: Piece) -> &'static str {
    match piece {
        Piece::Whole => "whole",
        Piece::Start => "start",
        Piece::Middle => "middle",
        Piece::End => "end",
    }
}

/// The layout that is tried: every track of the rip, the sound tracks in reversed order and the subtitle tracks too,
/// with names of their own. The first sound track is the default one, the last of two or more a commentary, and the
/// first subtitle track is forced and for the hard of hearing.
fn layout(rip: &FileHeader) -> Result<Layout, String> {
    let of = |kind: StreamKind| {
        rip.tracks.iter().filter(move |track| track.r#type == kind.as_str()).map(move |track| (kind, track))
    };
    let order = of(StreamKind::Video).chain(of(StreamKind::Audio).rev()).chain(of(StreamKind::Subtitles).rev());
    let mut tracks = Vec::new();
    for (place, (kind, track)) in order.enumerate() {
        tracks.push(OutputTrack {
            stream: u32::try_from(track.id).map_err(|_| "a track of the rip has no number")?,
            kind,
            language: track.properties.get("language").and_then(Value::as_str).map(String::from),
            name: Some(format!("Trial {place}")),
            default: false, forced: false, hearing_impaired: false, original: false, commentary: false,
            visual_impaired: false,
        });
    }
    if rip.tracks.is_empty() {
        return Err("the rip has no track".to_string());
    }
    if tracks.len() != rip.tracks.len() {
        return Err("the rip has a track that is neither video nor audio nor subtitles".to_string());
    }
    let mut sound: Vec<&mut OutputTrack> = tracks.iter_mut().filter(|track| track.kind == StreamKind::Audio).collect();
    if let [_, .., last] = &mut sound[..] {
        last.commentary = true;
    }
    if let [first, ..] = &mut sound[..] {
        first.default = true;
    }
    if let Some(first) = tracks.iter_mut().find(|track| track.kind == StreamKind::Subtitles) {
        (first.forced, first.hearing_impaired) = (true, true);
    }
    Ok(Layout { tracks, chapters_kept: chapters(rip) > 0 })
}

/// The report of a rip whose tracks all matched, each with itself: all that `final_args` reads.
fn staged(layout: &Layout) -> VerifyReport {
    let pairs = layout.tracks.iter().map(|track| (track.stream, Some(i64::from(track.stream)))).collect();
    VerifyReport {
        duration_ok: true, expected_seconds: 0.0, file_seconds: 0.0, chapters_ok: true, scan_chapters: 0,
        file_chapters: 0, tracks_ok: true, pairs, extra_tracks: Vec::new(), unknown_removed: Vec::new(),
        mismatches: Vec::new(), unchecked: Vec::new(), read_errors: Vec::new(), ok: true,
    }
}

/// The streams in the answer of `ffprobe` that are no tracks of the header made from it: how many attachments, and how
/// many others, such as data or an attached picture.
fn no_tracks(answer: &Value, header: &FileHeader) -> (usize, usize) {
    let is_track = |stream: &Value| header.tracks.iter().any(|track| stream["index"].as_i64() == Some(track.id));
    let streams = answer["streams"].as_array().into_iter().flatten().filter(|stream| !is_track(stream));
    let (attachments, others): (Vec<&Value>, Vec<&Value>) =
        streams.partition(|stream| stream["codec_type"] == "attachment");
    (attachments.len(), others.len())
}

fn chapters(header: &FileHeader) -> i64 {
    header.chapters.first().map_or(0, |edition| edition.num_entries)
}

fn language(track: &MkvTrack) -> &str {
    track.properties.get("language").and_then(Value::as_str).unwrap_or("und")
}

/// A language as it is printed: only when it has the form of a code.
fn code(language: &str) -> &str {
    let is_code = (2..=3).contains(&language.len()) && language.bytes().all(|byte| byte.is_ascii_lowercase());
    if is_code { language } else { "?" }
}

/// What the copy's header says otherwise than the layout and the rip's header. A name is not repeated.
fn header_differences(layout: &Layout, rip: &FileHeader, finished: &FileHeader) -> Vec<String> {
    let mut said = Vec::new();
    if finished.tracks.len() != layout.tracks.len() {
        said.push(format!("tracks {} in the layout, {} in the copy", layout.tracks.len(), finished.tracks.len()));
    }
    for (number, (wanted, found)) in (1..).zip(layout.tracks.iter().zip(&finished.tracks)) {
        let source = rip.tracks.iter().find(|track| track.id == i64::from(wanted.stream));
        let name = match found.properties.get("track_name").and_then(Value::as_str) {
            None => "none",
            name if name == wanted.name.as_deref() => "as given",
            Some(_) => "another",
        };
        let kind = wanted.kind.as_str();
        let mark = |set: bool| if set { "yes" } else { "no" };
        let has = |mark: &str| found.properties.get(mark).and_then(Value::as_bool).unwrap_or(false);
        for (what, wanted, found) in [
            ("kind", kind, found.r#type.as_str()),
            ("codec", source.map_or("", |track| track.codec.as_str()), found.codec.as_str()),
            ("language", wanted.language.as_deref().unwrap_or("und"), language(found)),
            ("name", "as given", name),
            ("default mark", mark(wanted.default), mark(has("default_track"))),
            ("forced mark", mark(wanted.forced), mark(has("forced_track"))),
            ("hearing-impaired mark", mark(wanted.hearing_impaired), mark(has("flag_hearing_impaired"))),
            ("original mark", mark(wanted.original), mark(has("flag_original"))),
            ("commentary mark", mark(wanted.commentary), mark(has("flag_commentary"))),
            ("visual-impaired mark", mark(wanted.visual_impaired), mark(has("flag_visual_impaired"))),
        ] {
            if wanted != found {
                let [wanted, found] = [wanted, found].map(|text| if what == "language" { code(text) } else { text });
                said.push(format!("track {number} ({kind}): {what} {wanted} in the layout, {found} in the copy"));
            }
        }
    }
    if chapters(rip) != chapters(finished) {
        said.push(format!("chapters {} in the rip, {} in the copy", chapters(rip), chapters(finished)));
    }
    let [of_rip, of_copy] = [rip, finished].map(|header| header.container.properties.duration as f64 / 1e9);
    if (of_rip - of_copy).abs() > f64::from(DURATION_MATCH_S) {
        said.push(format!("length {of_rip:.1} s in the rip, {of_copy:.1} s in the copy"));
    }
    said
}

/// The fields of a track in `ffprobe`'s answer that are no part of its set-up: those that the copy changes on purpose,
/// and those that only say where the track lies.
const NO_SET_UP: [&str; 7] = ["index", "tags", "disposition", "start_pts", "start_time", "duration", "duration_ts"];

/// The fields in which the two answers of `ffprobe` tell the set-up of the pictures and the sound differently: colour,
/// HDR, Dolby Vision, shape, channels and all else that is not in `NO_SET_UP`, side data too. The names of the fields
/// are `ffprobe`'s own; a value is never repeated. Subtitle tracks are left out, since `ffprobe` tells the size and the
/// length of theirs otherwise for a good copy too.
fn set_up_differences(pairs: &[TrackPair], rip: &Value, copy: &Value) -> Vec<String> {
    fn track(answer: &Value, number: u32) -> Option<&Map<String, Value>> {
        answer["streams"].as_array()?.iter().find(|stream| stream["index"] == number)?.as_object()
    }
    let mut said = Vec::new();
    for pair in pairs.iter().filter(|pair| pair.kind != StreamKind::Subtitles) {
        let name = format!("track {} ({})", pair.finished + 1, pair.kind.as_str());
        let (Some(rip), Some(copy)) = (track(rip, pair.rip), track(copy, pair.finished)) else {
            said.push(format!("{name}: not in both headers"));
            continue;
        };
        let more = copy.keys().filter(|field| !rip.contains_key(*field));
        for field in rip.keys().chain(more).filter(|field| !NO_SET_UP.contains(&field.as_str())) {
            let how = match (rip.get(field), copy.get(field)) {
                (Some(rip), Some(copy)) if rip == copy => continue,
                (Some(_), Some(_)) => "differs",
                (Some(_), None) => "is only in the rip",
                (None, _) => "is only in the copy",
            };
            said.push(format!("{name}: {field} {how}"));
        }
    }
    said
}

/// MakeMKV's packets and bytes of a track of the rip against those FFmpeg read, of every track, also where the quick
/// check compares less.
fn numbers_line(track: &MkvTrack, read: Option<&TrackCount>) -> String {
    let name = format!("rip track {} ({}, {}, {})", track.id + 1, track.r#type, track.codec, code(language(track)));
    let Some(read) = read else { return format!("{name}: not in ffmpeg's report") };
    let makemkv = makemkv_count(track);
    let compared = |what: &str, makemkvs: Option<u64>, read: u64| match makemkvs {
        Some(number) if number == read => format!("{what} equal ({read})"),
        Some(number) => format!("{what} {read} by ffmpeg, {number} by MakeMKV"),
        None => format!("{what} {read} by ffmpeg, none by MakeMKV"),
    };
    let (packets, bytes) = (makemkv.packets, makemkv.bytes);
    format!("{name}: {}, {}", compared("packets", packets, read.packets), compared("bytes", bytes, read.bytes))
}

/// What must not be printed.
struct Private {
    /// Paths and file names, each with the word that is printed for it. The longest comes first, since it may hold
    /// another.
    places: Vec<(String, &'static str)>,
    /// The names of the rip's tracks and chapters, and its title, with the words for the places in them.
    names: Vec<String>,
}

impl Private {
    /// The places of a run. The names are known once the rip's header was read.
    fn of(asked: &Asked) -> Private {
        let name = asked.rip.file_name().map(|name| (name.to_string_lossy().into_owned(), "<rip>"));
        let mut places: Vec<(String, &str)> = name.into_iter().collect();
        for (file, word) in [(&asked.rip, "<rip>"), (&asked.copy(), "<copy>"), (&asked.ffmpeg, "<ffmpeg>"),
            (&asked.ffprobe, "<ffprobe>")] {
            places.push((file.display().to_string(), word));
            places.extend(file.parent().map(|folder| (folder.display().to_string(), "<folder>")));
        }
        places.sort_by_key(|(place, _)| std::cmp::Reverse(place.len()));
        Private { places, names: Vec::new() }
    }

    /// Takes the names of the rip. `shown` looks for them in lines whose places are replaced, so they are replaced in
    /// the names too. A name that is nothing but a place never shows, and would leave out every line with that place.
    fn learn(&mut self, names: Vec<String>) {
        let mut names: Vec<String> = names.iter().map(|name| self.without_places(name)).collect();
        names.retain(|name| !self.places.iter().any(|(_, word)| name == word));
        self.names = names;
    }

    fn without_places(&self, text: &str) -> String {
        self.places.iter().fold(text.to_string(), |text, (place, word)| text.replace(place, word))
    }

    /// A line of FFmpeg's as it may be printed, or None when it holds a name. FFmpeg's own words are ASCII, so other
    /// letters come from a name, perhaps one that is spelt in another way there.
    fn shown(&self, line: &str) -> Option<String> {
        let line = self.without_places(line);
        let named = !line.is_ascii() || self.names.iter().any(|name| line.contains(name));
        (!named).then(|| without_numbers(&line))
    }
}

/// The names in the answer of `ffprobe` for a file's header: of its tracks and chapters, and its title. A name of
/// several lines gives each of them, as FFmpeg's lines hold them.
fn names_in(header: &Value) -> Vec<String> {
    let lists = ["streams", "chapters"].into_iter().filter_map(|part| header[part].as_array()).flatten();
    let tags = lists.chain([&header["format"]]).filter_map(|part| part["tags"].as_object()).flatten();
    let titles = tags.filter(|(tag, _)| tag.to_lowercase().starts_with("title")).filter_map(|(_, name)| name.as_str());
    let lines = titles.flat_map(str::lines).map(str::trim).filter(|line| !line.is_empty());
    lines.map(String::from).collect()
}

/// What FFmpeg said, by the record of its errors: how many lines, and those marked as a warning or higher without their
/// numbers, equal ones counted together, errors first.
fn words(errors: Option<&str>, private: &Private) -> Vec<String> {
    let Some(errors) = errors else {
        return vec!["the record of what ffmpeg said cannot be read".to_string()];
    };
    let mut kinds: Vec<(bool, String, usize)> = Vec::new();
    let (mut marked, mut left_out) = (0, 0);
    for line in errors.lines() {
        let warning = match mark_and_text(line).0 {
            Some("warning") => true,
            Some("error" | "fatal" | "panic") => false,
            _ => continue,
        };
        marked += 1;
        let Some(line) = private.shown(line) else {
            left_out += 1;
            continue;
        };
        match kinds.iter_mut().find(|(_, kind, _)| *kind == line) {
            Some((_, _, count)) => *count += 1,
            None => kinds.push((warning, line, 1)),
        }
    }
    kinds.sort_by_key(|(warning, _, _)| *warning);
    let mut said = vec![format!("ffmpeg said {} lines, {marked} of them warnings or errors", errors.lines().count())];
    said.extend(kinds.iter().take(KINDS).map(|(_, kind, count)| format!("  {count} x {kind}")));
    if kinds.len() > KINDS {
        said.push(format!("  and {} other kinds", kinds.len() - KINDS));
    }
    if left_out > 0 {
        said.push(format!("  {left_out} left out, since they may hold a name"));
    }
    said
}

/// The text with an `N` for each number and each address. On Windows FFmpeg writes an address without `0x`, but always
/// behind ` @ `.
fn without_numbers(text: &str) -> String {
    let (mut shown, mut rest) = (String::new(), text);
    while let Some(letter) = rest.chars().next() {
        let run = |from: usize, digit: fn(&u8) -> bool| from + rest.bytes().skip(from).take_while(digit).count();
        let number = if rest.starts_with("0x") {
            run(2, u8::is_ascii_hexdigit)
        } else if shown.ends_with(" @ ") {
            run(0, u8::is_ascii_hexdigit)
        } else {
            run(0, u8::is_ascii_digit)
        };
        let (shows, length) = if number > 0 { ('N', number) } else { (letter, letter.len_utf8()) };
        shown.push(shows);
        rest = &rest[length..];
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Scratch, ScratchExt};
    use lazymkv_core::recording::files::MkvChapters;
    use lazymkv_core::recording::header::file_header;
    use lazymkv_platform::fakes::{kill_handle, FakeHost};
    use lazymkv_platform::{GuardedChild, KillHandle, Spawn};
    use lazymkv_tools::header_args;
    use serde_json::json;
    use std::io::{Cursor, Read};
    use std::sync::Mutex;

    /// A rip's header with these tracks, in their order: kind, codec and language.
    fn header_of(tracks: &[(&str, &str, &str)], chapters: i64) -> FileHeader {
        let track = |(id, (kind, codec, language)): (i64, &(&str, &str, &str))| {
            let Value::Object(properties) = json!({"language": language}) else { unreachable!() };
            MkvTrack { id, r#type: kind.to_string(), codec: codec.to_string(), properties }
        };
        let chapters = if chapters > 0 { vec![MkvChapters { num_entries: chapters }] } else { Vec::new() };
        FileHeader { tracks: (0..).zip(tracks).map(track).collect(), chapters, ..FileHeader::default() }
    }

    /// Each track of a layout: the rip's track, the kind, the language, the name and the marks.
    fn facts(layout: &Layout) -> Vec<String> {
        let fact = |track: &OutputTrack| {
            let marks = [("default", track.default), ("forced", track.forced), ("sdh", track.hearing_impaired),
                ("original", track.original), ("commentary", track.commentary), ("visual", track.visual_impaired)];
            let marks: Vec<&str> = marks.iter().filter(|(_, set)| *set).map(|(mark, _)| *mark).collect();
            let (language, name) = (track.language.as_deref().unwrap(), track.name.as_deref().unwrap());
            format!("{} {} {language}, {name}: {}", track.stream, track.kind.as_str(), marks.join(" "))
        };
        layout.tracks.iter().map(fact).collect()
    }

    #[test]
    fn the_layout_turns_the_sound_and_the_subtitles_round() {
        let rip = header_of(&[
            ("video", "HEVC/H.265/MPEG-H", "und"), ("audio", "TrueHD Atmos", "eng"), ("audio", "AC-3", "fre"),
            ("audio", "DTS", "spa"), ("subtitles", "HDMV PGS", "eng"), ("subtitles", "VobSub", "ger"),
        ], 12);
        let made = layout(&rip).unwrap();
        assert_eq!(facts(&made), [
            "0 video und, Trial 0: ",
            "3 audio spa, Trial 1: default",
            "2 audio fre, Trial 2: ",
            "1 audio eng, Trial 3: commentary",
            "5 subtitles ger, Trial 4: forced sdh",
            "4 subtitles eng, Trial 5: ",
        ]);
        assert!(made.chapters_kept);
        let report = staged(&made);
        assert!(report.tracks_ok);
        assert_eq!(report.pairs, [0, 3, 2, 1, 5, 4].map(|stream| (stream, Some(i64::from(stream)))));
    }

    /// One sound track is no commentary, and nothing is asked for that the rip has not.
    #[test]
    fn the_layout_of_a_film_with_little_in_it() {
        let made = layout(&header_of(&[("video", "VC-1", "und"), ("audio", "PCM", "eng")], 0)).unwrap();
        assert_eq!(facts(&made), ["0 video und, Trial 0: ", "1 audio eng, Trial 1: default"]);
        assert!(!made.chapters_kept);
        let odd = layout(&header_of(&[("video", "VC-1", "und"), ("other", "odd", "eng")], 0));
        assert_eq!(odd.unwrap_err(), "the rip has a track that is neither video nor audio nor subtitles");
    }

    #[test]
    fn makemkvs_numbers_are_equal_or_shown_beside_ffmpegs() {
        let mut track = header_of(&[("audio", "TrueHD Atmos", "eng")], 0).tracks.remove(0);
        track.id = 2;
        let read = TrackCount { packets: 1200, bytes: 98_000 };
        let line = |track: &MkvTrack| numbers_line(track, Some(&read));
        let set = |track: &mut MkvTrack, tag: &str, text: &str| track.properties.insert(tag.to_string(), json!(text));
        let name = "rip track 3 (audio, TrueHD Atmos, eng)";
        assert_eq!(line(&track), format!("{name}: packets 1200 by ffmpeg, none by MakeMKV, \
            bytes 98000 by ffmpeg, none by MakeMKV"));
        set(&mut track, "tag_number_of_frames", "1200");
        set(&mut track, "tag_number_of_bytes", "98000");
        assert_eq!(line(&track), format!("{name}: packets equal (1200), bytes equal (98000)"));
        set(&mut track, "tag_number_of_bytes", "98050");
        assert_eq!(line(&track), format!("{name}: packets equal (1200), bytes 98000 by ffmpeg, 98050 by MakeMKV"));
        // What is no number is not printed.
        set(&mut track, "tag_number_of_frames", "Secret Film");
        assert!(line(&track).starts_with(&format!("{name}: packets 1200 by ffmpeg, none by MakeMKV, ")));
        assert_eq!(numbers_line(&track, None), format!("{name}: not in ffmpeg's report"));
        // Nor is a language that is no code.
        set(&mut track, "language", "Secret Film");
        assert!(line(&track).starts_with("rip track 3 (audio, TrueHD Atmos, ?): "), "{}", line(&track));
    }

    #[test]
    fn each_tenth_is_told_once() {
        let told = AtomicU32::new(0);
        let tenths: Vec<Option<u32>> =
            [0.0, 0.09, 0.1, 0.19, 0.35, 0.3, 0.99, 1.0, 1.0].iter().map(|done| new_tenth(&told, *done)).collect();
        assert_eq!(tenths, [None, None, Some(1), None, Some(3), None, Some(9), Some(10), None]);
    }

    fn private() -> Private {
        let place = |place: &str, word: &'static str| (place.to_string(), word);
        Private {
            places: vec![
                place("/films/Secret Film (2001)/secret_t00.mkv", "<rip>"), place("/out/copy-proof.mkv", "<copy>"),
                place("/films/Secret Film (2001)", "<folder>"), place("secret_t00.mkv", "<rip>"),
            ],
            names: vec!["Night Commentary".to_string(), "The Harbour".to_string()],
        }
    }

    #[test]
    fn what_ffmpeg_said_is_shown_without_numbers_paths_and_names() {
        let errors = "\
[info] Input #0, matroska,webm, from '/films/Secret Film (2001)/secret_t00.mkv':
[info]       title           : Night Commentary
[warning] odd in /films/Secret Film (2001)
[vost#0:0/copy @ 0x7715014000] [matroska @ 0x7715014a00] [warning] Invalid DTS: 82 PTS: 42, replacing by guess
[vost#0:0/copy @ 0000020c3f0a5b40] [matroska @ 0000020c3f0a5bff] [warning] Invalid DTS: 7 PTS: 4, replacing by guess\r
[warning] unknown words in Night Commentary
[warning] The Harbour is odd at 0xfe12
[warning] Nächtlicher Kommentar
[verbose] nothing odd
[in#0 @ 0x77] [error] Error opening input /films/Secret Film (2001)/secret_t00.mkv, not /out/copy-proof.mkv.
not marked
";
        assert_eq!(words(Some(errors), &private()), [
            "ffmpeg said 11 lines, 7 of them warnings or errors",
            "  1 x [in#N @ N] [error] Error opening input <rip>, not <copy>.",
            "  1 x [warning] odd in <folder>",
            "  2 x [vost#N:N/copy @ N] [matroska @ N] [warning] Invalid DTS: N PTS: N, replacing by guess",
            "  3 left out, since they may hold a name",
        ]);
        assert_eq!(words(Some(""), &private()), ["ffmpeg said 0 lines, 0 of them warnings or errors"]);
    }

    /// A name may hold a path or a file name, which is replaced in the line before the name is looked for.
    #[test]
    fn a_name_that_holds_a_place_is_found() {
        let mut private = private();
        let names = ["Cut of secret_t00.mkv by night", "secret_t00.mkv", "/films/Secret Film (2001)"];
        private.learn(names.map(String::from).to_vec());
        assert_eq!(private.shown("[warning] Cut of secret_t00.mkv by night is odd"), None);
        // A name that is nothing but a place is never printed as it is, so it leaves no line out.
        let shown = private.shown("[warning] /films/Secret Film (2001)/secret_t00.mkv is odd");
        assert_eq!(shown.as_deref(), Some("[warning] <rip> is odd"));
        assert_eq!(private.shown("[warning] secret_t00.mkv is odd").as_deref(), Some("[warning] <rip> is odd"));
    }

    /// At most ten kinds, and an error is always among them.
    #[test]
    fn only_ten_kinds_of_lines_are_shown() {
        let mut errors: String = ('a'..='k').map(|kind| format!("[warning] odd {kind}{kind}\n")).collect();
        errors.push_str("[fatal] the end\n");
        let said = words(Some(&errors), &private());
        assert_eq!(said.len(), 12, "{said:?}");
        assert_eq!(said[1], "  1 x [fatal] the end");
        assert_eq!((said[10].as_str(), said[11].as_str()), ("  1 x [warning] odd ii", "  and 2 other kinds"));
    }

    #[test]
    fn a_number_is_an_n() {
        for (text, shown) in [
            ("12 of 3.5", "N of N.N"),
            ("[in#0/matroska,webm @ 0x77ab] odd", "[in#N/matroska,webm @ N] odd"),
            ("[in#0/matroska,webm @ 0000020c3f0a5b40] odd", "[in#N/matroska,webm @ N] odd"),
            ("0xFE and h264 and dead", "N and hN and dead"),
            ("", ""),
        ] {
            assert_eq!(without_numbers(text), shown, "{text}");
        }
    }

    /// The names that must not be printed: of the tracks, of the chapters and of the file, each line of them alone.
    #[test]
    fn the_names_of_a_header_are_found() {
        let header = json!({
            "streams": [{"tags": {"language": "eng", "title": " Night Commentary "}}, {"index": 1}],
            "chapters": [{"tags": {"title": "The Harbour"}}, {"tags": {"TITLE-eng": "Dawn\nDusk\n\n"}}],
            "format": {"tags": {"title": "Secret Film", "encoder": "odd"}}
        });
        assert_eq!(names_in(&header), ["Night Commentary", "The Harbour", "Dawn", "Dusk", "Secret Film"]);
        assert_eq!(names_in(&json!({})), Vec::<String>::new());
    }

    /// Exit code 2, and nothing that was typed is repeated: it may hold a title.
    #[test]
    fn wrong_arguments_are_refused_without_a_word_of_them() {
        let scratch = Scratch::new("copy-proof-arguments");
        for file in ["Secret Film.mkv", "ffmpeg", "ffprobe"] {
            scratch.write(file, "");
        }
        let ctx = Ctx::for_test(&scratch.0);
        let programs = ["--ffmpeg", "ffmpeg", "--ffprobe", "ffprobe"];
        let good = [&["Secret Film.mkv", "--to", "."][..], &programs].concat();
        assert!(asked(&ctx, &good.iter().map(|arg| arg.to_string()).collect::<Vec<_>>()).is_ok());
        for (args, message) in [
            (vec![], "the following arguments are required: <rip.mkv>, --to, --ffmpeg, --ffprobe"),
            ([&["Secret Film.mkv"][..], &programs].concat(), "the following arguments are required: --to"),
            ([&good[..], &["Secret Two.mkv"]].concat(), "there is more than one rip"),
            ([&good[..], &["-Secret"]].concat(), "there is an argument that copy-proof does not know"),
            ([&good[..], &["--Secret=x"]].concat(), "there is an argument that copy-proof does not know"),
            ([&good[..], &["--keep=Secret"]].concat(), "there is an argument that copy-proof does not know"),
            ([&["Secret Film.mkv", "--to"][..], &programs].concat(), "argument --to: expected one argument"),
            ([&["Secret Gone.mkv", "--to", "."][..], &programs].concat(), "the rip is not there"),
            ([&["Secret Film.mkv", "--to", "Secret Gone"][..], &programs].concat(), "--to names no folder"),
            ([&good[..], &["--ffmpeg", "Secret"]].concat(), "--ffmpeg names no file"),
            ([&good[..], &["--ffprobe", "Secret"]].concat(), "--ffprobe names no file"),
        ] {
            let (code, out, err) = crate::testutil::call(run, &ctx, &args);
            assert_eq!((code, out.as_str()), (2, ""), "{message}");
            let usage = format!("usage: lazymkv-dev copy-proof {SYNOPSIS}\n");
            assert_eq!(err, format!("{usage}lazymkv-dev copy-proof: error: {message}\n"));
        }
    }

    /// What a program prints, and its exit code.
    struct Answer { stdout: String, stderr: String, code: i32 }

    impl Answer {
        fn good(stdout: String) -> Answer {
            Answer { stdout, stderr: String::new(), code: 0 }
        }
    }

    impl GuardedChild for Answer {
        fn take_stdout(&mut self) -> Box<dyn Read + Send> {
            Box::new(Cursor::new(std::mem::take(&mut self.stdout).into_bytes()))
        }

        fn take_stderr(&mut self) -> Box<dyn Read + Send> {
            Box::new(Cursor::new(std::mem::take(&mut self.stderr).into_bytes()))
        }

        fn killer(&self) -> KillHandle {
            kill_handle(|| Ok(()))
        }

        fn wait(&mut self) -> io::Result<Option<i32>> {
            Ok(Some(self.code))
        }
    }

    /// Both programs, played by a function of their arguments. Each start is kept.
    struct Played<'a> { answer: &'a (dyn Fn(&[String]) -> Answer + Sync), starts: Mutex<Vec<Vec<String>>> }

    impl ProcessGuard for Played<'_> {
        fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            self.starts.lock().unwrap().push(spawn.args.clone());
            Ok(Box::new((self.answer)(&spawn.args)))
        }
    }

    /// A film of these tests is a file that holds the header which `ffprobe` prints for it. Each codec stands in it
    /// once, and the codec says how many packets a track has, each of 10 bytes.
    fn packets(stream: &Value) -> u64 {
        match stream["codec_name"].as_str().unwrap() {
            "mpeg2video" => 3,
            "ac3" => 2,
            "truehd" => 4,
            _ => 1,
        }
    }

    /// The rip: MakeMKV's numbers are right, but for the bytes of the text. Of the fields that say how to decode and
    /// show a track there are a few.
    fn rip() -> Value {
        let track = |index: u64, kind: &str, codec: &str, bytes: u64, tags: Value| {
            let mut stream = json!({"index": index, "codec_type": kind, "codec_name": codec, "tags": tags});
            stream["tags"]["NUMBER_OF_FRAMES-eng"] = json!(packets(&stream).to_string());
            stream["tags"]["NUMBER_OF_BYTES-eng"] = json!(bytes.to_string());
            stream
        };
        let mut film = json!({
            "streams": [
                track(0, "video", "mpeg2video", 30, json!({"DURATION-eng": "00:01:40.000000000"})),
                track(1, "audio", "ac3", 20, json!({"language": "fra", "title": "Night Commentary"})),
                track(2, "audio", "truehd", 40, json!({"language": "eng"})),
                track(3, "subtitle", "subrip", 60, json!({"language": "eng", "title": "Lost Words"})),
                track(4, "subtitle", "hdmv_pgs_subtitle", 10, json!({"language": "ger"})),
            ],
            "chapters": [{"tags": {"title": "The Harbour"}}, {"tags": {"title": "Dawn"}}],
            "format": {"duration": "100.500000", "tags": {"title": "Made Up Film"}}
        });
        let pictures = &mut film["streams"][0];
        (pictures["width"], pictures["color_transfer"]) = (json!(3840), json!("smpte2084"));
        pictures["side_data_list"] = json!([{"side_data_type": "DOVI configuration record", "dv_profile": 8}]);
        film["streams"][1]["channels"] = json!(6);
        film["streams"][4]["width"] = json!(1920);
        film
    }

    fn film(path: &str) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    /// What good programs answer.
    fn play(args: &[String]) -> Answer {
        if args.iter().any(|arg| arg == "-i") {
            return ffmpeg(args);
        }
        let film = film(args.last().unwrap());
        if !args.iter().any(|arg| arg == "-show_data_hash") {
            return Answer::good(film.to_string());
        }
        let mut listing = String::new();
        for stream in film["streams"].as_array().unwrap() {
            let (index, codec) = (&stream["index"], &stream["codec_name"]);
            for k in 0..packets(stream) {
                listing += &format!("{index},{},N/A,1,10,K__,murmur3:{codec}{k}\n", k * 1000);
            }
        }
        Answer::good(listing)
    }

    /// The copy does what its arguments say. The null device keeps nothing of it.
    fn ffmpeg(args: &[String]) -> Answer {
        let after = |flag: &str| -> Vec<&str> {
            args.windows(2).filter(|pair| pair[0] == flag).map(|pair| pair[1].as_str()).collect()
        };
        let path = after("-i")[0];
        let rip = film(path);
        let streams = rip["streams"].as_array().unwrap();
        let line = |what: &str, at: usize, stream: &Value, done: &str| {
            let (kind, packets) = (stream["codec_type"].as_str().unwrap(), packets(stream));
            format!("[a @ 0x77] [verbose]   {what} stream #0:{at} ({kind}): {packets} packets {done} ({} bytes); \n",
                packets * 10)
        };
        let mut stderr = format!("[info] Input #0, matroska,webm, from '{path}':\n[info]     title : Made Up Film\n");
        stderr += &format!("[a @ 0x77] [warning] {path} is odd at 5\n[warning] Night Commentary is odd\n");
        stderr.extend(streams.iter().enumerate().map(|(at, stream)| line("Input", at, stream, "read")));
        let mut copied = Vec::new();
        for (place, id) in after("-map").iter().enumerate() {
            let stream = &streams[id.strip_prefix("0:").unwrap().parse::<usize>().unwrap()];
            stderr += &line("Output", place, stream, "muxed");
            let tags: Map<String, Value> = after(&format!("-metadata:s:{place}")).iter()
                .map(|tag| tag.split_once('=').unwrap()).map(|(tag, text)| (tag.to_string(), json!(text))).collect();
            let marks: Map<String, Value> = after(&format!("-disposition:{place}"))[0].split('+')
                .map(|mark| (mark.to_string(), json!(1))).collect();
            let mut stream = stream.clone();
            (stream["index"], stream["tags"], stream["disposition"]) = (json!(place), json!(tags), json!(marks));
            copied.push(stream);
        }
        let made = json!({"streams": copied, "chapters": rip["chapters"], "format": rip["format"]});
        if args.last().unwrap() != NULL_DEVICE {
            fs::write(args.last().unwrap(), made.to_string()).unwrap();
        }
        let size = fs::metadata(path).unwrap().len();
        let (some, most) = (size / 4, size * 13 / 20);
        Answer { stdout: format!("total_size=N/A\ntotal_size={some}\ntotal_size={most}\n"), stderr, code: 0 }
    }

    /// A rip in the folder that the copy goes to, with a title in both paths.
    struct Trial { scratch: Scratch, asked: Asked, cancel: CancelToken }

    /// How a trial ended: the exit code, the lines, the tenths that were told and the starts of the programs.
    struct Ended { code: i32, lines: Vec<String>, tenths: Vec<u32>, starts: Vec<Vec<String>> }

    impl Trial {
        fn new() -> Trial {
            Trial::of(&rip())
        }

        /// The trial of this rip.
        fn of(rip: &Value) -> Trial {
            let scratch = Scratch::new("copy-proof");
            let rip = scratch.write_path("Secret Film (2001)/secret_t00.mkv", rip.to_string());
            let to = rip.parent().unwrap().to_path_buf();
            let program = |name: &str| scratch.0.join(name);
            let asked =
                Asked { rip, to, ffmpeg: program("ffmpeg"), ffprobe: program("ffprobe"), keep: false, reads: false };
            Trial { asked, scratch, cancel: CancelToken::default() }
        }

        /// Runs it with these programs. Whatever happens, the rip stays as it is and no name, title or path is printed.
        fn run(&self, answer: &(dyn Fn(&[String]) -> Answer + Sync)) -> Ended {
            let before = fs::read(&self.asked.rip).unwrap();
            let guard = Played { answer, starts: Mutex::new(Vec::new()) };
            let tenths = Mutex::new(Vec::new());
            let tell = |tenth: u32| tenths.lock().unwrap().push(tenth);
            let mut out = Vec::new();
            let host = FakeHost::new("2026-12-29", 1_800_000_000);
            let code = prove(&self.asked, &guard, &host, self.cancel.clone(), &tell, &mut out);
            let out = String::from_utf8(out).unwrap();
            let scratch = self.scratch.0.display().to_string();
            for name in ["Secret", "secret", "Night", "Lost", "Harbour", "Dawn", "Made Up", "Trial", &scratch] {
                assert!(!out.contains(name), "{name} is printed: {out}");
            }
            assert_eq!(fs::read(&self.asked.rip).unwrap(), before, "the rip is as it was");
            let lines = out.lines().map(without_times).collect();
            Ended { code, lines, tenths: tenths.into_inner().unwrap(), starts: guard.starts.into_inner().unwrap() }
        }

        /// The names in the folder that the copy goes to.
        fn left(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.asked.to).unwrap();
            let mut names: Vec<String> =
                entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    /// A line with each time, `12.3 s`, as `T s`.
    fn without_times(line: &str) -> String {
        let words: Vec<&str> = line.split(' ').collect();
        let unit = |at: usize| words.get(at + 1).is_some_and(|next| ["s", "s,"].contains(next));
        let time = |at: usize| words[at].contains('.') && unit(at);
        (0..words.len()).map(|at| if time(at) { "T" } else { words[at] }).collect::<Vec<_>>().join(" ")
    }

    const RIP: &str = "secret_t00.mkv";
    /// MakeMKV's numbers for the made-up rip.
    const NUMBERS: [&str; 5] = [
        "rip track 1 (video, MPEG-1/2, und): packets equal (3), bytes equal (30)",
        "rip track 2 (audio, AC-3, fre): packets equal (2), bytes equal (20)",
        "rip track 3 (audio, TrueHD, eng): packets equal (4), bytes equal (40)",
        "rip track 4 (subtitles, SubRip/SRT, eng): packets equal (1), bytes 10 by ffmpeg, 60 by MakeMKV",
        "rip track 5 (subtitles, HDMV PGS, ger): packets equal (1), bytes equal (10)",
    ];

    #[test]
    fn a_good_copy_is_proved_and_deleted() {
        let trial = Trial::new();
        let ended = trial.run(&play);
        let mut expected = vec![
            "rip: 0.00 GiB, 5 tracks, 2 chapters, 100 s of pictures",
            "copy: T s",
            "ffmpeg said 14 lines, 2 of them warnings or errors",
            "  1 x [a @ N] [warning] <rip> is odd at N",
            "  1 left out, since they may hold a name",
            "header: no difference",
            "set-up: no difference",
        ];
        expected.extend(NUMBERS);
        expected.extend([
            "counts: no difference",
            "whole, rip: T s, packets by track 3 4 2 1 1",
            "whole, copy: T s, packets by track 3 4 2 1 1",
            "whole: no difference",
            "RESULT ok",
        ]);
        assert_eq!((ended.code, ended.lines), (0, expected.iter().map(|line| line.to_string()).collect()));
        assert_eq!(trial.left(), [RIP]);
        // The copy is the one that ships.
        let copy = ended.starts.iter().find(|args| args.contains(&"-i".to_string())).unwrap();
        let maps: Vec<&str> =
            copy.windows(2).filter(|pair| pair[0] == "-map").map(|pair| pair[1].as_str()).collect();
        assert_eq!(maps, ["0:0", "0:2", "0:1", "0:4", "0:3"]);
        assert!(copy.contains(&"-xerror".to_string()) && copy.contains(&"-copyinkf".to_string()), "{copy:?}");
        assert_eq!(copy.last().unwrap(), &trial.asked.to.join("copy-proof.mkv").display().to_string());
        assert_eq!(ended.tenths, [2, 6]);
    }

    #[test]
    fn keep_leaves_the_copy_and_its_records() {
        let mut trial = Trial::new();
        trial.asked.keep = true;
        assert_eq!(trial.run(&play).code, 0);
        assert_eq!(trial.left(), ["copy-proof", "copy-proof.mkv", RIP]);
        assert!(trial.asked.to.join("copy-proof").join("copy.txt.stderr").is_file());
        // A second run touches neither, and starts nothing.
        let again = trial.run(&play);
        let why = "<folder> already holds copy-proof.mkv";
        assert_eq!((again.code, again.lines), (1, vec![why.to_string(), format!("RESULT FAILED: {why}")]));
        assert_eq!(again.starts, Vec::<Vec<String>>::new());
        assert_eq!(trial.left(), ["copy-proof", "copy-proof.mkv", RIP]);
    }

    /// Whatever is there under the command's own names is not its own: the rip itself, or a folder.
    #[test]
    fn what_is_already_there_is_never_deleted() {
        let mut trial = Trial::new();
        let named = trial.asked.to.join("copy-proof.mkv");
        fs::rename(&trial.asked.rip, &named).unwrap();
        trial.asked.rip = named;
        assert_eq!(trial.run(&play).code, 1);
        assert_eq!(trial.left(), ["copy-proof.mkv"]);

        let mut trial = Trial::new();
        let inside = trial.asked.to.join("copy-proof").join(RIP);
        fs::create_dir(inside.parent().unwrap()).unwrap();
        fs::rename(&trial.asked.rip, &inside).unwrap();
        trial.asked.rip = inside;
        for reads in [false, true] {
            trial.asked.reads = reads;
            let ended = trial.run(&play);
            assert_eq!((ended.code, ended.lines[0].as_str()), (1, "<folder> already holds copy-proof"));
            assert_eq!(trial.left(), ["copy-proof"], "the copy it had begun is gone");
        }
    }

    /// The same with `--reads`. A sound packet that steps back in time ends the copy, so it has to end that run too.
    #[test]
    fn a_failed_copy_says_why_and_is_deleted() {
        let back = "[aost#0:1/copy @ 0x77] [error] Non-monotonic DTS; previous: 1243, current: 1242; \
            Error submitting a packet to the muxer: Invalid argument\n";
        for (code, stderr, why, line) in [
            (1, "[error] odd\n", "ffmpeg exited with code 1", "[error] odd"),
            (0, "[error] Error during demuxing: odd\n",
                "ffmpeg could not read <rip> to its end (Error during demuxing)", "[error] Error during demuxing: odd"),
            (234, back, "ffmpeg exited with code 234 (Non-monotonic DTS)",
                "[aost#N:N/copy @ N] [error] Non-monotonic DTS; previous: N, current: N; \
                    Error submitting a packet to the muxer: Invalid argument"),
        ] {
            for reads in [false, true] {
                let mut trial = Trial::new();
                trial.asked.reads = reads;
                let ended = trial.run(&|args| {
                    let mut answer = play(args);
                    if args.contains(&"-i".to_string()) {
                        (answer.stderr, answer.code) = (stderr.to_string(), code);
                    }
                    answer
                });
                assert_eq!((ended.code, &ended.lines[2..]), (1, &[
                    "ffmpeg said 1 lines, 1 of them warnings or errors".to_string(),
                    format!("  1 x {line}"),
                    why.to_string(),
                    format!("RESULT FAILED: {why}"),
                ][..]), "{reads}");
                assert_eq!(ended.starts.len(), 2, "nothing is looked at after it");
                assert_eq!(trial.left(), [RIP]);
            }
        }
    }

    /// An answer that does not read may hold a title.
    #[test]
    fn a_header_that_does_not_read_is_not_repeated() {
        let trial = Trial::new();
        let ended = trial.run(&|_| Answer::good(r#"{"chapters": [], "streams": "Secret Film"}"#.to_string()));
        assert_eq!((ended.code, ended.lines.last().unwrap().as_str()),
            (1, "RESULT FAILED: the header of a file does not read"));
        assert_eq!(trial.left(), [RIP]);
    }

    /// During the copy, the read of its header, and a piece: no program starts after it.
    #[test]
    fn a_cancel_stops_the_run_and_deletes() {
        let has = |args: &[String], arg: &str| args.iter().any(|one| one == arg);
        for (at, reads, starts) in [("copy", false, 2), ("header", false, 3), ("piece", false, 4), ("copy", true, 2)] {
            let mut trial = Trial::new();
            trial.asked.reads = reads;
            let ended = trial.run(&|args| {
                let good = play(args);
                let step = if has(args, "-i") {
                    "copy"
                } else if has(args, "-show_data_hash") {
                    "piece"
                } else if args.last().unwrap().ends_with("copy-proof.mkv") {
                    "header"
                } else {
                    "the rip's header"
                };
                if step == at {
                    trial.cancel.cancel();
                }
                good
            });
            assert_eq!((ended.code, ended.lines.last().unwrap()), (1, &format!("RESULT FAILED: {CANCELLED}")), "{at}");
            assert_eq!(ended.starts.len(), starts, "{at}: {:?}", ended.lines);
            assert_eq!(trial.left(), [RIP]);
        }
    }

    /// The engine lets a rip without MakeMKV's numbers pass (FM-R16), but such a rip proves nothing here.
    #[test]
    fn missing_numbers_of_makemkvs_fail_the_proof() {
        let without = |track: usize, tag: &str| {
            let mut rip = rip();
            rip["streams"][track]["tags"].as_object_mut().unwrap().remove(tag).unwrap();
            rip
        };
        let mut unreadable = rip();
        unreadable["streams"][0]["tags"]["NUMBER_OF_BYTES-eng"] = json!("+30");
        let mut none = rip();
        for stream in none["streams"].as_array_mut().unwrap() {
            stream["tags"].as_object_mut().unwrap().retain(|tag, _| !tag.starts_with("NUMBER_OF_"));
        }
        let missing = |tracks: u32| format!("RESULT FAILED: MakeMKV's numbers are missing for {tracks} of 5 tracks");
        for (rip, result) in [
            (without(1, "NUMBER_OF_FRAMES-eng"), missing(1)),
            (without(4, "NUMBER_OF_BYTES-eng"), missing(1)),
            (without(3, "NUMBER_OF_FRAMES-eng"), missing(1)),
            (unreadable, missing(1)),
            (none, missing(5)),
            // The bytes of a text track are never compared.
            (without(3, "NUMBER_OF_BYTES-eng"), "RESULT ok".to_string()),
        ] {
            for reads in [false, true] {
                let mut trial = Trial::of(&rip);
                trial.asked.reads = reads;
                let ended = trial.run(&play);
                let code = i32::from(result != "RESULT ok");
                assert_eq!((ended.code, ended.lines.last().unwrap()), (code, &result), "{reads}: {:?}", ended.lines);
            }
        }
    }

    /// A record that cannot be read is not the same as a program that said nothing.
    #[test]
    fn a_missing_record_of_ffmpegs_words_is_said() {
        let trial = Trial::new();
        fs::create_dir(trial.asked.records()).unwrap();
        let out = trial.asked.records().join("copy.txt");
        let said = || words(errors(&out).as_deref(), &private());
        assert_eq!(said(), ["the record of what ffmpeg said cannot be read"]);
        fs::write(with_suffix(&out, ".stderr"), b"[info] odd \xff\n").unwrap();
        assert_eq!(said(), ["ffmpeg said 1 lines, 0 of them warnings or errors"], "bytes that are no text do no harm");
        fs::write(with_suffix(&out, ".stderr"), "").unwrap();
        assert_eq!(said(), ["ffmpeg said 0 lines, 0 of them warnings or errors"]);
    }

    /// What the header leaves out is said: attachments are meant to stay behind (FM-R15), anything else is not.
    #[test]
    fn streams_that_are_no_tracks_are_counted() {
        let stream = |index: u64, kind: &str, picture: u64| json!({"index": index, "codec_type": kind,
            "codec_name": "odd", "disposition": {"attached_pic": picture}, "tags": {"filename": "secret.ttf"}});
        for (others, line, code) in [
            (vec![], None, 0),
            (vec![stream(5, "attachment", 0), stream(6, "attachment", 0)], Some("2 attachments, 0 others"), 0),
            (vec![stream(5, "attachment", 0), stream(6, "data", 0)], Some("1 attachments, 1 others"), 1),
            (vec![stream(5, "video", 1)], Some("0 attachments, 1 others"), 1),
        ] {
            let mut rip = rip();
            rip["streams"].as_array_mut().unwrap().extend(others);
            let line = line.map(|line| format!("streams that are no tracks: {line}"));
            for reads in [false, true] {
                let mut trial = Trial::of(&rip);
                trial.asked.reads = reads;
                let ended = trial.run(&play);
                let said = ended.lines.iter().find(|line| line.starts_with("streams"));
                assert_eq!((said, ended.code), (line.as_ref(), code), "{:?}", ended.lines);
                assert!(ended.lines[0].contains(", 5 tracks, "), "{}", ended.lines[0]);
            }
        }
        let trial = Trial::of(&json!({"streams": [stream(0, "attachment", 0)], "chapters": []}));
        assert_eq!(trial.run(&play).lines.last().unwrap(), "RESULT FAILED: the rip has no track");
    }

    /// Another program may hold a file for a moment.
    #[test]
    fn a_failed_delete_is_tried_again() {
        let tries = std::cell::Cell::new(0);
        let held = |times: u32| {
            tries.set(0);
            let tries = &tries;
            move || {
                tries.set(tries.get() + 1);
                if tries.get() <= times { Err(io::Error::other("held")) } else { Ok(()) }
            }
        };
        let later = Instant::now() + Duration::from_secs(60);
        assert!(deleted(later, held(2)).is_ok());
        assert_eq!(tries.get(), 3);
        // Once at least, also when the time is over.
        assert_eq!(deleted(Instant::now(), held(9)).unwrap_err().to_string(), "held");
        assert_eq!(tries.get(), 1);
    }

    /// The copy has another language, name, mark, colour and length, and a chapter and a packet too few: all is said,
    /// and the first is the reason.
    #[test]
    fn every_difference_is_said() {
        let trial = Trial::new();
        let ended = trial.run(&|args| {
            let mut good = play(args);
            let last = args.last().unwrap();
            if args.contains(&"-i".to_string()) {
                let mut copy = film(last);
                copy["streams"][1]["tags"]["language"] = json!("fre");
                copy["streams"][1]["tags"]["title"] = json!("Night Commentary");
                copy["streams"][2]["disposition"] = json!({"forced": 1});
                copy["streams"][0]["color_transfer"] = json!("Secret");
                copy["chapters"].as_array_mut().unwrap().pop();
                copy["format"]["duration"] = json!("103.000000");
                fs::write(last, copy.to_string()).unwrap();
                good.stderr = good.stderr.replace("3 packets muxed", "2 packets muxed");
            } else if args.contains(&"-show_data_hash".to_string()) && last.ends_with("copy-proof.mkv") {
                good.stdout = good.stdout.replace("0,2000,N/A", "0,2040,N/A");
            }
            good
        });
        let said = ended.lines[5..].iter().map(String::as_str);
        let said: Vec<&str> = said.filter(|line| !line.starts_with("rip")).collect();
        assert_eq!((ended.code, said), (1, vec![
            "header: track 2 (audio): language eng in the layout, fre in the copy",
            "header: track 2 (audio): name as given in the layout, another in the copy",
            "header: track 3 (audio): forced mark no in the layout, yes in the copy",
            "header: track 3 (audio): commentary mark yes in the layout, no in the copy",
            "header: chapters 2 in the rip, 1 in the copy",
            "header: length T s in the rip, T s in the copy",
            "set-up: track 1 (video): color_transfer differs",
            "counts: track 1 (video): 3 packets in the rip, 2 in the file",
            "whole, rip: T s, packets by track 3 4 2 1 1",
            "whole, copy: T s, packets by track 3 4 2 1 1",
            "whole: ffprobe listed 3 packets of track 1 (video) in the finished file, and ffmpeg wrote 2",
            "whole: track 1 (video): the times differ from 0:00:02 on",
            "RESULT FAILED: header: track 2 (audio): language eng in the layout, fre in the copy",
        ]));
        assert_eq!(trial.left(), [RIP]);
    }

    /// How the pictures and the sound are to be decoded and shown, by the two answers of `ffprobe`. Only the fields'
    /// names are said.
    #[test]
    fn another_set_up_is_a_difference() {
        let rip = rip();
        let pairs: Vec<TrackPair> = [(0, StreamKind::Video), (2, StreamKind::Audio), (1, StreamKind::Audio),
            (4, StreamKind::Subtitles), (3, StreamKind::Subtitles)]
            .into_iter().zip(0..).map(|((rip, kind), finished)| TrackPair { rip, finished, kind }).collect();
        let copy = |change: &dyn Fn(&mut Value)| {
            let mut copy = rip.clone();
            copy["streams"] = pairs.iter().map(|pair| {
                let mut stream = rip["streams"][pair.rip as usize].clone();
                stream["index"] = json!(pair.finished);
                stream
            }).collect();
            change(&mut copy["streams"]);
            set_up_differences(&pairs, &rip, &copy)
        };
        assert_eq!(copy(&|_| {}), Vec::<String>::new());
        // What the copy changes on purpose, and what only says where a track lies.
        for field in ["tags", "disposition", "start_pts", "start_time", "duration", "duration_ts"] {
            assert_eq!(copy(&|streams| streams[0][field] = json!("odd")), Vec::<String>::new(), "{field}");
        }
        let gone = |stream: &mut Value, field: &str| drop(stream.as_object_mut().unwrap().remove(field).unwrap());
        let changes: [(&dyn Fn(&mut Value), &str); 7] = [
            (&|streams| streams[0]["color_transfer"] = json!("bt709"), "track 1 (video): color_transfer differs"),
            (&|streams| gone(&mut streams[0], "width"), "track 1 (video): width is only in the rip"),
            (&|streams| streams[1]["profile"] = json!("odd"), "track 2 (audio): profile is only in the copy"),
            (&|streams| streams[2]["channels"] = json!(2), "track 3 (audio): channels differs"),
            (&|streams| streams[0]["side_data_list"][0]["dv_profile"] = json!(5),
                "track 1 (video): side_data_list differs"),
            (&|streams| gone(&mut streams[0], "side_data_list"), "track 1 (video): side_data_list is only in the rip"),
            (&|streams| streams[2]["index"] = json!(9), "track 3 (audio): not in both headers"),
        ];
        for (change, said) in changes {
            assert_eq!(copy(change), [said]);
        }
        // `ffprobe` tells the size of a subtitle track otherwise for a good copy.
        assert_eq!(copy(&|streams| streams[3]["width"] = json!(720)), Vec::<String>::new());
        assert_eq!(copy(&|streams| gone(&mut streams[3], "width")), Vec::<String>::new());
    }

    #[test]
    fn a_missing_track_and_another_codec_are_differences() {
        let mut rip = header_of(&[("video", "VC-1", "und"), ("audio", "PCM", "eng")], 0);
        let layout = layout(&rip).unwrap();
        let mut other = header_of(&[("video", "MPEG-1/2", "und")], 0);
        rip.container.properties.duration = 100_500_000_000;
        other.container.properties.duration = 103_000_000_000;
        assert_eq!(header_differences(&layout, &rip, &other), [
            "tracks 2 in the layout, 1 in the copy",
            "track 1 (video): codec VC-1 in the layout, MPEG-1/2 in the copy",
            "track 1 (video): name as given in the layout, none in the copy",
            "length 100.5 s in the rip, 103.0 s in the copy",
        ]);
        // Two seconds are allowed.
        other.container.properties.duration = 102_500_000_000;
        assert_eq!(header_differences(&layout, &rip, &other).len(), 3);
    }

    /// Two languages that are no codes are compared as they are, and neither is printed.
    #[test]
    fn languages_that_are_no_codes_are_compared_too() {
        let rip = header_of(&[("audio", "PCM", "Secret One")], 0);
        let layout = layout(&rip).unwrap();
        let copy = |language: &str| {
            let mut copy = header_of(&[("audio", "PCM", language)], 0);
            copy.tracks[0].properties.insert("track_name".to_string(), json!("Trial 0"));
            copy.tracks[0].properties.insert("default_track".to_string(), json!(true));
            copy
        };
        assert_eq!(header_differences(&layout, &rip, &copy("Secret One")), Vec::<String>::new());
        assert_eq!(header_differences(&layout, &rip, &copy("Secret Two")),
            ["track 1 (audio): language ? in the layout, ? in the copy"]);
    }

    #[test]
    fn a_piece_that_cannot_be_read_does_not_end_the_proof() {
        let trial = Trial::new();
        let ended = trial.run(&|args| {
            let good = play(args);
            let rip = args.contains(&"-show_data_hash".to_string()) && args.last().unwrap().ends_with(RIP);
            if rip { Answer::good(String::new()) } else { good }
        });
        let said: Vec<&str> = ended.lines.iter().rev().take(3).rev().map(String::as_str).collect();
        assert_eq!((ended.code, said), (1, vec![
            "whole, rip: <rip> holds no picture",
            "whole, copy: T s, packets by track 3 4 2 1 1",
            "RESULT FAILED: whole, rip: <rip> holds no picture",
        ]));
    }

    /// FM-R34, as in the engine: `ffprobe` can stop at one place in both files without a word, and the lists are equal
    /// then.
    #[test]
    fn a_whole_file_is_held_against_ffmpegs_counts() {
        let trial = Trial::new();
        let ended = trial.run(&|args| {
            let mut good = play(args);
            if args.contains(&"-show_data_hash".to_string()) {
                let kept = good.stdout.lines().filter(|line| !line.starts_with("0,2000,"));
                good.stdout = kept.map(|line| format!("{line}\n")).collect();
            }
            good
        });
        let said: Vec<&str> = ended.lines.iter().rev().take(6).rev().map(String::as_str).collect();
        assert_eq!((ended.code, said), (1, vec![
            "whole, rip: T s, packets by track 2 4 2 1 1",
            "whole, copy: T s, packets by track 2 4 2 1 1",
            "whole: ffprobe listed 2 packets of track 1 (video) in the rip, and ffmpeg read 3",
            "whole: ffprobe listed 2 packets of track 1 (video) in the finished file, and ffmpeg wrote 3",
            "whole: no difference",
            "RESULT FAILED: whole: ffprobe listed 2 packets of track 1 (video) in the rip, and ffmpeg read 3",
        ]));
    }

    /// `--reads`: the very same copy into the null device. So nothing is made but the records, and nothing is looked at
    /// after it.
    #[test]
    fn a_rip_is_only_counted() {
        let mut trial = Trial::new();
        trial.asked.reads = true;
        let ended = trial.run(&|args| {
            assert_eq!(trial.left(), ["copy-proof", RIP]);
            play(args)
        });
        let mut expected = vec![
            "rip: 0.00 GiB, 5 tracks, 2 chapters, 100 s of pictures",
            "read: T s",
            "ffmpeg said 14 lines, 2 of them warnings or errors",
            "  1 x [a @ N] [warning] <rip> is odd at N",
            "  1 left out, since they may hold a name",
        ];
        expected.extend(NUMBERS);
        expected.extend(["counts: no difference", "RESULT ok"]);
        assert_eq!((ended.code, ended.lines), (0, expected.iter().map(|line| line.to_string()).collect()));
        assert_eq!(trial.left(), [RIP]);
        assert_eq!(ended.tenths, [2, 6]);
        let header = file_header(rip().to_string().as_bytes()).unwrap();
        let layout = layout(&header).unwrap();
        let null = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
        let copy = final_args(null, &layout, &staged(&layout), &header, &trial.asked.rip).unwrap();
        assert_eq!(ended.starts, [header_args(&trial.asked.rip), copy]);
    }

    /// The rule of the quick check decides, so the text's bytes are no failure but another track's are, and what was
    /// written counts too.
    #[test]
    fn a_rip_whose_numbers_do_not_hold_fails() {
        for reads in [false, true] {
            let mut trial = Trial::new();
            trial.asked.reads = reads;
            let read = |from: &'static str, to: &'static str| {
                trial.run(&move |args: &[String]| {
                    let good = play(args);
                    let ffmpeg = args.contains(&"-i".to_string());
                    if ffmpeg { Answer { stderr: good.stderr.replace(from, to), ..good } } else { good }
                })
            };
            for (from, to, line, why) in [
                ("(40 bytes)", "(39 bytes)",
                    "rip track 3 (audio, TrueHD, eng): packets equal (4), bytes 39 by ffmpeg, 40 by MakeMKV",
                    "counts: the rip lacks a part of track 2 (audio): MakeMKV wrote 40 bytes, ffmpeg could read 39"),
                ("4 packets muxed", "3 packets muxed", NUMBERS[2],
                    "counts: track 2 (audio): 4 packets in the rip, 3 in the file"),
                ("[verbose]   Input", "[info] Input", "rip track 3 (audio, TrueHD, eng): not in ffmpeg's report",
                    "counts: ffmpeg's report does not name track 1 (video)"),
            ] {
                let ended = read(from, to);
                assert!(ended.lines.contains(&line.to_string()), "{reads}: {:?}", ended.lines);
                assert_eq!((ended.code, ended.lines.last().unwrap()), (1, &format!("RESULT FAILED: {why}")), "{reads}");
            }
            assert_eq!(trial.left(), [RIP]);
        }
    }
}
