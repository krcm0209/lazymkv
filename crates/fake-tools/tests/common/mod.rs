//! What the engine's IPC tests share (Ruling PF3-S21-22-2): `Client`, one client over the harness's in-memory pipe,
//! and `WAIT`, the bound of its reads, and the helpers of the whole jobs through a review and a re-filing. Each test
//! file that declares `mod common;` uses a part of it, so the parts one test crate leaves unused are allowed.

#![allow(dead_code)]

/// The made-up menu runtime the session tool's tests start (agent mode step 4, pull request 2).
pub mod menu;
/// `lazymkvctl setup stop` over a harness (the installer, part 5).
pub mod setup;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lazymkv_clients::{record_url, HttpTransport};
use lazymkv_core::disc::disc;
use lazymkv_core::ipc::{read_reply, Envelope, Reply};
use lazymkv_core::job::{Event, Held, State};
use lazymkv_core::keep::repeats::Copies;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::pace::{Pace, PaceKind, Sample};
use lazymkv_core::plan::tv::{DiscFormat, SeasonSession};
use lazymkv_core::plan::{Kind, KindSource, Mode, PlannedRole};
use lazymkv_core::record::{JobRecord, TitleRecord};
use lazymkv_core::recording::files::Selection;
use lazymkv_core::recording::header::file_header;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{answers_of, Item, ItemKind, ReviewDoc};
use lazymkv_core::robot::parse;
use lazymkv_core::testsupport::Scratch;
use lazymkv_core::tracks::layout::keep_all;
use lazymkv_core::tracks::subtitle::SubtitleTrack;
use lazymkv_core::tracks::SubtitleRole;
use lazymkv_core::verify::{selected_streams, verify_rip};
use lazymkv_ctl::{run, Env};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{ci_factor, patient_limits, retry_busy, Harness, NewsSeen};
use lazymkv_platform::{IpcConnector, Reach, Spawn};
use lazymkv_tools::{final_args, Limits};
use serde_json::{json, Value};

/// The tests' own waits: 20 s, times `ci_factor` wherever a test waits for something to happen (Rulings R29.c2,
/// R29.c5).
pub const WAIT: Duration = Duration::from_secs(20);

/// Copies the built program `from` to `to` and starts the copy once, with no argument, through `retry_busy`. On Linux a
/// freshly copied program can be refused as busy (ETXTBSY) while another test thread's fork still holds the copy's
/// write handle (Rulings R29.c3, R29.c4). The copy's own handle is closed when the copy returns, so the handles left
/// can only become fewer: once one start has got through, none is left, and no later start is refused, also one by
/// code that has no retry of its own (the verb's guard, a role's agent). That holds for this copy: a path copied to
/// once more is settled by its own call. It is called before anything is put beside the copy: a stand-in started
/// alone, with no argument, ends at once and writes nothing. Where a scenario already stands beside a `fake-tool`
/// that is copied again, the scenario must hold no response for an empty argument list, or the start would count.
pub fn copy_settled(from: &str, to: &Path) {
    use std::process::{Command, Stdio};
    fs::copy(from, to).unwrap();
    let started = retry_busy(|| {
        let mut probe = Command::new(to);
        probe.env_remove("LAZYMKV_FAKE_DIR").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        probe.status()
    });
    started.unwrap_or_else(|error| panic!("{}: {error}", to.display()));
}

/// The pushes that tell every client of a change nobody asked for (the desktop app's engine part, tasks 1 to 3). They
/// may come between any two other lines, so `Client::line` keeps them apart.
const NEWS: [&str; 3] = ["overview", "notice", "stopping"];

/// One client over the harness's in-memory pipe: a reader thread hands each line the engine writes to `lines`; `next`
/// is the id of the next request, and `pushes` keeps the pushes a read for a reply passed over. `news` keeps the pushes
/// of `NEWS`, in their order, which every read but those of the news steps over; `passed` keeps the other lines that a
/// read of the news stepped over, for the next `line`.
pub struct Client {
    pub lines: Receiver<String>,
    pub writer: Box<dyn Write + Send>,
    pub next: u64,
    pub pushes: VecDeque<Envelope>,
    news: VecDeque<Envelope>,
    passed: VecDeque<String>,
}

/// `line` as a push of `NEWS`; None for every other line.
fn news_in(line: &str) -> Option<Envelope> {
    match read_reply(line.trim_end()) {
        Ok(Reply::Push(envelope)) if NEWS.contains(&envelope.kind.as_str()) => Some(envelope),
        _ => None,
    }
}

/// A `command_output` push's (stream, line) (design part 9.3).
fn output_of(envelope: &Envelope) -> (String, String) {
    let text = |key: &str| {
        envelope.payload[key].as_str().unwrap_or_else(|| panic!("no {key} in {envelope:?}")).to_string()
    };
    (text("stream"), text("line"))
}

impl Client {
    pub fn open(h: &Harness) -> Client {
        let stream = h.client().connect().unwrap_or_else(|_| panic!("the engine accepts the client"));
        let (send, lines) = channel();
        let mut reader = stream.reader;
        std::thread::spawn(move || loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => if send.send(line).is_err() { break },
            }
        });
        let (news, passed) = (VecDeque::new(), VecDeque::new());
        Client { lines, writer: stream.writer, next: 1, pushes: VecDeque::new(), news, passed }
    }

    /// The next line that is no push of `NEWS`, or None once the engine closed the connection. The news before it goes
    /// to `news`.
    pub fn line(&mut self) -> Option<String> {
        // 20 s, 80 s under CI (Ruling R29.c2).
        let wait = WAIT * ci_factor();
        match self.line_by(Instant::now() + wait) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("no line from the engine within {wait:?}"),
        }
    }

    /// `line` for a line that comes until `deadline`.
    fn line_by(&mut self, deadline: Instant) -> Result<String, RecvTimeoutError> {
        if let Some(line) = self.passed.pop_front() {
            return Ok(line);
        }
        loop {
            let line = self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
            match news_in(&line) {
                Some(envelope) => self.news.push_back(envelope),
                None => return Ok(line),
            }
        }
    }

    /// The payload of the next push of `kind`, one of `NEWS`, that comes until `deadline`. The lines before it stay for
    /// the reads they are for.
    fn next_news(&mut self, kind: &str, deadline: Instant) -> Result<Value, RecvTimeoutError> {
        loop {
            if let Some(at) = self.news.iter().position(|envelope| envelope.kind == kind) {
                return Ok(self.news.remove(at).expect("the position is in the queue").payload);
            }
            let line = self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
            match news_in(&line) {
                Some(envelope) => self.news.push_back(envelope),
                None => self.passed.push_back(line),
            }
        }
    }

    /// The payload of the next `overview` push; a panic names the timeout (as `line`'s) or the closed connection.
    pub fn next_overview(&mut self) -> Value {
        self.until_overview(|_| true)
    }

    /// The payload of the next `overview` push, or None when none came within `wait`, which is not scaled: a test that
    /// waits for something to happen multiplies by `ci_factor` itself. A closed connection is a panic, so that "none
    /// came" never passes for an engine that died.
    pub fn next_overview_within(&mut self, wait: Duration) -> Option<Value> {
        match self.next_news("overview", Instant::now() + wait) {
            Ok(overview) => Some(overview),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => panic!("the engine closed the connection"),
        }
    }

    /// The payload of the next `notice` push; a panic names the timeout (as `line`'s) or the closed connection.
    pub fn next_notice(&mut self) -> Value {
        self.next_of("notice")
    }

    /// The payload of the next `stopping` push, as `next_notice`.
    pub fn next_stopping(&mut self) -> Value {
        self.next_of("stopping")
    }

    fn next_of(&mut self, kind: &str) -> Value {
        let wait = WAIT * ci_factor();
        self.next_news(kind, Instant::now() + wait).unwrap_or_else(|error| panic!("no {kind} within {wait:?}: {error}"))
    }

    /// Reads until the engine closes the connection: the last line it wrote when that is a push of `NEWS` that no read
    /// had taken, else None, and every push of `NEWS` not yet read, in order.
    pub fn to_the_end(&mut self) -> (Option<Envelope>, Vec<Envelope>) {
        let wait = WAIT * ci_factor();
        let deadline = Instant::now() + wait;
        let mut last = None;
        loop {
            match self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    last = news_in(&line);
                    self.news.extend(last.clone());
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => panic!("the connection did not end within {wait:?}"),
            }
        }
        (last, self.news.drain(..).collect())
    }

    /// All that a client which has read nothing yet gets until the engine closes the connection: the type and the
    /// payload of each line.
    pub fn whole_connection(&mut self) -> Vec<(String, Value)> {
        let wait = WAIT * ci_factor();
        let deadline = Instant::now() + wait;
        let mut lines = Vec::new();
        loop {
            match self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) => {
                    let line: Value = serde_json::from_str(&line).unwrap();
                    lines.push((line["type"].as_str().unwrap().to_string(), line["payload"].clone()));
                }
                Err(RecvTimeoutError::Disconnected) => return lines,
                Err(RecvTimeoutError::Timeout) => panic!("the connection did not end within {wait:?}: {lines:?}"),
            }
        }
    }

    /// The payload of the first `overview` push that is `done`; the ones before it are dropped. A panic names the
    /// timeout, over all of them, with the last one read, or the closed connection.
    pub fn until_overview(&mut self, done: impl Fn(&Value) -> bool) -> Value {
        let wait = WAIT * ci_factor();
        let deadline = Instant::now() + wait;
        let mut last = None;
        loop {
            match self.next_news("overview", deadline) {
                Ok(overview) if done(&overview) => return overview,
                Ok(overview) => last = Some(overview),
                Err(RecvTimeoutError::Disconnected) => panic!("the engine closed the connection"),
                Err(RecvTimeoutError::Timeout) => {
                    panic!("no such overview from the engine within {wait:?}; the last one: {last:?}")
                }
            }
        }
    }

    /// The next line as a reply or a push; a panic names the timeout (`line`) or the closed connection.
    pub fn read(&mut self) -> Reply {
        let line = self.line().unwrap_or_else(|| panic!("the engine closed the connection"));
        read_reply(line.trim_end()).unwrap()
    }

    /// Writes `line` and its newline in one write: the engine answers a line over 4 MiB as soon as it has read that
    /// much and then drops the client, so a second write could meet a closed pipe.
    pub fn raw(&mut self, line: &str) {
        self.writer.write_all(format!("{line}\n").as_bytes()).unwrap();
        self.writer.flush().unwrap();
    }

    /// Sends `kind` with the next id (`next`, then incremented); returns that id.
    pub fn send(&mut self, kind: &str, payload: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.raw(&json!({"v": 1, "type": kind, "id": id, "payload": payload}).to_string());
        id
    }

    /// Sends `kind` and returns the reply to it (`reply_to`).
    pub fn request(&mut self, kind: &str, payload: Value) -> Reply {
        let id = self.send(kind, payload);
        self.reply_to(id).1
    }

    /// Each `command_output` of request `id` as (stream, line), in order, and the reply to `id`. A `command_output`
    /// carrying another id fails the test; other pushes go to `pushes`.
    pub fn reply_to(&mut self, id: u64) -> (Vec<(String, String)>, Reply) {
        let mut outputs = Vec::new();
        loop {
            match self.read() {
                Reply::Push(envelope) if envelope.kind == "command_output" => {
                    assert_eq!(envelope.id, Some(id), "a command_output of another request: {envelope:?}");
                    outputs.push(output_of(&envelope));
                }
                Reply::Push(envelope) => self.pushes.push_back(envelope),
                reply @ (Reply::Ok { id: Some(n), .. } | Reply::Error { id: Some(n), .. }) if n == id => {
                    return (outputs, reply)
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    /// `send("command", {"words": words})`, then `reply_to` its id.
    pub fn command(&mut self, words: &[&str]) -> (Vec<(String, String)>, Reply) {
        let id = self.send("command", json!({ "words": words }));
        self.reply_to(id)
    }

    pub fn ok(&mut self, kind: &str, payload: Value) -> Value {
        match self.request(kind, payload) { Reply::Ok { result, .. } => result, other => panic!("{kind}: {other:?}") }
    }

    pub fn err(&mut self, kind: &str, payload: Value) -> String {
        match self.request(kind, payload) { Reply::Error { message, .. } => message, other => panic!("{kind}: {other:?}") }
    }

    pub fn push(&mut self) -> Envelope {
        if let Some(envelope) = self.pushes.pop_front() { return envelope; }
        match self.read() {
            Reply::Push(envelope) => envelope,
            other => panic!("expected a push, got {other:?}"),
        }
    }

    /// `push` for a push that comes until `deadline`.
    fn push_by(&mut self, deadline: Instant) -> Result<Envelope, RecvTimeoutError> {
        if let Some(envelope) = self.pushes.pop_front() { return Ok(envelope); }
        match read_reply(self.line_by(deadline)?.trim_end()).unwrap() {
            Reply::Push(envelope) => Ok(envelope),
            other => panic!("expected a push, got {other:?}"),
        }
    }

    pub fn snapshot(&mut self) -> Value {
        let envelope = self.push();
        assert_eq!(envelope.kind, "snapshot");
        envelope.payload
    }

    /// job_update pushes until one whose state is `state` (for `job` when given); returns its payload.
    pub fn until_state(&mut self, job: Option<&str>, state: &str) -> Value {
        loop {
            let envelope = self.push();
            if envelope.kind == "job_update" && envelope.payload["state"]["state"] == json!(state)
                && job.map_or(true, |id| envelope.payload["id"] == json!(id)) {
                return envelope.payload;
            }
        }
    }

    /// The pushes up to the first one that is `last`, that one among them. A panic names `what` and the pushes read so
    /// far, with the timeout, over all of them, or the closed connection.
    pub fn until(&mut self, what: &str, last: impl Fn(&Envelope) -> bool) -> Vec<Envelope> {
        let wait = WAIT * ci_factor();
        let deadline = Instant::now() + wait;
        let mut pushes = Vec::new();
        loop {
            match self.push_by(deadline) {
                Ok(push) => pushes.push(push),
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("the engine closed the connection before {what}: {pushes:?}")
                }
                Err(RecvTimeoutError::Timeout) => panic!("no {what} within {wait:?}: {pushes:?}"),
            }
            if pushes.last().is_some_and(&last) {
                return pushes;
            }
            // A step that hangs on purpose can say the same again and again.
            assert!(Instant::now() < deadline, "no {what} within {wait:?}: {pushes:?}");
        }
    }

    /// The next `command_output` as (stream, line); other pushes go to `pushes`.
    pub fn output(&mut self) -> (String, String) {
        loop {
            match self.read() {
                Reply::Push(envelope) if envelope.kind == "command_output" => return output_of(&envelope),
                Reply::Push(envelope) => self.pushes.push_back(envelope),
                other => panic!("expected a command_output, got {other:?}"),
            }
        }
    }
}

/// The final path, under the library, of the stand-in film `movie-direct` is filed as.
pub const FINAL: &str = "Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv";

/// The title of `record` whose key is `key`; a panic names the keys the record has.
pub fn title<'a>(record: &'a JobRecord, key: &str) -> &'a TitleRecord {
    let found = record.titles.iter().find(|title| title.key == key);
    found.unwrap_or_else(|| {
        let keys: Vec<&str> = record.titles.iter().map(|title| title.key.as_str()).collect();
        panic!("no title {key} in the record: {keys:?}")
    })
}

/// The state the job's last line in transitions.jsonl goes into, as `State::as_str`; "" while it has none. The engine
/// replaces state.json before it appends that line (`Store::persist`), so a test that reads the transitions after a
/// wait waits on this state and not on `Harness::state_of`, which can be one line ahead (Rulings T9-R2, T-CI-5).
pub fn logged_state(h: &Harness, id: &str) -> String {
    h.transitions(id).last().map(|line| line.new.as_str().to_string()).unwrap_or_default()
}

/// Inserts `disc` in tok0 and waits until its job is held for review (`NeedsReview`) and the hold's line is in
/// transitions.jsonl (`logged_state`): the job's ID.
pub fn held(h: &Harness, disc: &str) -> String {
    h.insert("tok0", disc);
    let id = format!("{}-1", h.fingerprint(disc).to_ascii_lowercase());
    h.wait("the job is held", |h| logged_state(h, &id) == "NeedsReview");
    id
}

/// The test settings of a copy: `direct_candidates_max` 0, so no film is ripped directly and a plan with candidates is
/// in copy mode (T34-R4).
pub fn copy_only() -> Value {
    json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1, "direct_candidates_max": 0})
}

/// Inserts `disc` in tok0, waits until its job is held for review (`NeedsReview`) and asserts the hold is the one after
/// the copy (`Held::AfterCopy`): the job's ID.
pub fn held_after_copy(h: &Harness, disc: &str) -> String {
    let id = held(h, disc);
    let state = h.record(&id).state;
    assert!(matches!(state, State::NeedsReview { held: Held::AfterCopy }), "held after the copy, not {state:?}");
    id
}

/// Approves the job `id`, held after its copy, giving title `film` the role of the film and naming no other title
/// (T36-R9: a title the answers do not name is not wanted).
pub fn approve_titles(c: &mut Client, id: &str, film: u32) {
    let overrides = json!({"titles": [{"title": film, "role": "feature"}]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
}

/// Makes the title `key` in the job `id`'s folder one from before `ffprobe` read the rips: `mkvmerge.json`, the same
/// header from `mkvmerge`, in place of header.json (FM-9, FM-11).
pub fn swap_header(h: &Harness, id: &str, key: &str) {
    swap_header_in(&h.job_dir(id).join(key));
}

/// `swap_header` over the title's folder itself, for a hook that runs while the harness is busy.
pub fn swap_header_in(folder: &Path) {
    let new = fs::read(folder.join("header.json")).expect("the title's header.json");
    fs::write(folder.join("mkvmerge.json"), mkvmerges_header(&new)).expect("mkvmerge.json written");
    fs::remove_file(folder.join("header.json")).expect("header.json removed");
}

/// What `ffprobe` says in `header`, as `mkvmerge -J` says it.
pub fn mkvmerges_header(header: &[u8]) -> String {
    let header = file_header(header).expect("a header of ffprobe's");
    let tracks = header.tracks.iter().map(|track| {
        json!({"id": track.id, "type": track.r#type, "codec": track.codec, "properties": track.properties})
    });
    let chapters = header.chapters.iter().map(|chapters| json!({"num_entries": chapters.num_entries}));
    let duration = header.container.properties.duration;
    json!({
        "tracks": tracks.collect::<Vec<_>>(), "chapters": chapters.collect::<Vec<_>>(),
        "container": {"properties": {"duration": duration}},
    })
    .to_string()
}

/// Inserts `movie-direct` (with `movie-direct-two-subs` among the harness's scenarios) after putting a file at its final
/// path, and waits until the job is held at the disposition gate for that path_collision: the job's ID and the colliding
/// file's path.
pub fn hold_two_subs(h: &Harness) -> (String, PathBuf) {
    let target = h.library().join(FINAL);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"owner's").unwrap();
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("the job is held", |h| h.state_of(&id) == "NeedsReview");
    (id, target)
}

/// The names of the headers that the stand-ins give: the finished file's, and the rip's.
pub const PARTIAL_HEADER: &str = "header-partial.json";
pub const RAW_HEADER: &str = "header-raw.json";

/// The header in `file` in the form that lazymkv reads it into, which `mkvmerge -J` wrote and which names a track's
/// properties: the form in which a test changes one.
pub fn ident_of(file: &Path) -> Value {
    let header = fs::read(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    serde_json::from_str(&mkvmerges_header(&header)).unwrap()
}

/// Writes `ident`, a header in that form, under the stand-ins' name `header`, as `ffprobe` says it.
pub fn write_header(h: &Harness, header: &str, ident: &Value) {
    write_header_in(&h.tools(), header, ident);
}

/// `write_header` over the tools' folder itself, for a hook that runs while the harness is busy.
fn write_header_in(tools: &Path, header: &str, ident: &Value) {
    fs::write(tools.join(header), lazymkv_core::testsupport::header_json(&ident.to_string())).unwrap();
}

/// Adds PGS subtitle streams to the film's title in the stand-ins' scan, from stream `first` on: each its language and
/// its attribute 22, "6144" for a forced-only stream MakeMKV made from the one before it.
pub fn more_subtitles(h: &Harness, first: usize, streams: &[(&str, &str)]) {
    let path = h.tools().join("scan.txt");
    let mut scan = fs::read_to_string(&path).unwrap();
    for (number, (language, flags)) in (first..).zip(streams) {
        assert!(!scan.contains(&format!("SINFO:0,{number},")), "stream {number} is there");
        let attributes = [
            (1, 6203, "Subtitles"),
            (3, 0, *language),
            (5, 0, "S_HDMV/PGS"),
            (6, 0, "PGS"),
            (7, 0, "HDMV PGS Subtitles"),
            (22, 0, *flags),
        ];
        for (id, code, value) in attributes {
            scan.push_str(&format!("SINFO:0,{number},{id},{code},\"{value}\"\n"));
        }
    }
    fs::write(path, scan).unwrap();
}

/// Gives every track of the rip whose header is `header` MakeMKV's numbers, `packets` and `bytes`.
pub fn with_makemkvs_numbers(h: &Harness, header: &str, packets: u64, bytes: u64) {
    let mut rip = ident_of(&h.tools().join(header));
    for track in rip["tracks"].as_array_mut().unwrap() {
        track["properties"]["tag_number_of_frames"] = json!(packets.to_string());
        track["properties"]["tag_number_of_bytes"] = json!(bytes.to_string());
    }
    write_header(h, header, &rip);
}

/// The stand-ins' headers of the finished file, made to hold the video, the audio and the second kept subtitle track of
/// the held job's decision, as the file is once the first is dropped (the scenario's own list none).
pub fn file_with_one_subtitle(h: &Harness, id: &str) {
    let decision = h.record(id).titles[0].decision.clone().unwrap();
    let other = &decision.subtitles.kept[1..2];
    write_header(h, PARTIAL_HEADER, &ident_with(other));
}

/// A header, as `write_header` takes one, of a finished file holding the video and the audio of `movie-direct` and the
/// subtitle tracks `kept`, in that order (the scenario's own lists none).
fn ident_with(kept: &[SubtitleTrack]) -> Value {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/header-partial.json");
    let mut ident = ident_of(&base);
    for (n, track) in (2..).zip(kept) {
        let sdh = track.role == SubtitleRole::Sdh;
        ident["tracks"].as_array_mut().unwrap().push(json!({"id": n, "type": "subtitles", "codec": "HDMV PGS",
            "properties": {"language": "eng", "track_name": track.name, "forced_track": track.forced,
                           "flag_hearing_impaired": sdh}}));
    }
    ident
}

/// The stand-ins' headers of the finished file, made to hold the video, the audio and both kept subtitle tracks of the
/// held job's decision, as the file is when it is filed with no answer (the scenario's own list none).
pub fn file_with_both_subtitles(h: &Harness, id: &str) {
    let decision = h.record(id).titles[0].decision.clone().unwrap();
    write_header(h, PARTIAL_HEADER, &ident_with(&decision.subtitles.kept));
}

/// Makes the stand-ins' headers of the next remux's file from the job's decision as it is persisted
/// when that remux starts (`Harness::on_spawn`, once): the video, the audio and every kept subtitle track. A test whose
/// answer changes a track's role or name uses it, since the new decision is made only after the answer is sent.
pub fn ident_follows_the_next_remux(h: &Harness, id: &str) {
    let (state, tools) = (h.job_dir(id).join("state.json"), h.tools().to_path_buf());
    h.on_spawn(&REMUX, move || {
        let record: JobRecord = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        let decision = record.titles[0].decision.as_ref();
        let kept = decision.map(|decision| decision.subtitles.kept.clone()).unwrap_or_default();
        write_header_in(&tools, PARTIAL_HEADER, &ident_with(&kept));
    });
}

/// Inserts `movie-direct` (with `movie-direct-two-subs` among the harness's scenarios, and no file at its final path),
/// approves the job, held for its two English subtitle tracks, with no answer, and waits until it is Filed with both:
/// the job's ID. The client it approves with is dropped.
pub fn filed_with_both_subtitles(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("the job is held", |h| h.state_of(&id) == "NeedsReview");
    file_with_both_subtitles(h, &id);
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.record(&id).titles[0].decision.clone().unwrap().subtitles.kept.len(), 2);
    id
}

/// The `overrides` of an answer that drops the job's first kept subtitle stream, built with `answers_of` from that
/// stream's item in the engine's document `doc` with the word `drop`, the way `lazymkvctl review --answer` builds it.
pub fn dropping_the_first_kept(h: &Harness, id: &str, doc: &ReviewDoc) -> Value {
    let item = subtitle_item_id(doc, first_kept_subtitle(h, id));
    let answers = answers_of(doc, &[(item, "drop".to_string())]).unwrap_or_else(|message| panic!("{message}"));
    assert_eq!(answers.overrides.subtitles.len(), 1, "{:?}", answers.overrides);
    assert!(answers.labels.is_empty(), "a drop gives no label: {:?}", answers.labels);
    serde_json::to_value(&answers.overrides).unwrap()
}

/// Waits until the job's `rounds`-th re-filing (its `rounds`-th ReFinalise line) has ended, Filed, Failed or held,
/// with a line after that ReFinalise; returns the state as `State::as_str`.
pub fn refiling_end(h: &Harness, id: &str, rounds: usize) -> String {
    let ended = |h: &Harness| {
        let lines = h.transitions(id);
        let refinalised = |n: &usize| matches!(lines[*n].event, Some(Event::ReFinalise { .. }));
        let at: Vec<usize> = (0..lines.len()).filter(refinalised).collect();
        let stops = |state: &State| matches!(state, State::Filed | State::Failed { .. } | State::NeedsReview { .. });
        let last = lines.last().map(|line| &line.new);
        at.len() == rounds && at.last().is_some_and(|&n| lines.len() > n + 1) && last.is_some_and(stops)
    };
    h.wait("the re-filing's end", ended);
    h.state_of(id)
}

/// The id, in `doc`, of the subtitle item of scan stream `stream`.
pub fn subtitle_item_id(doc: &ReviewDoc, stream: u32) -> String {
    let items = doc.titles.iter().flat_map(|title| title.items.iter());
    let found = items.filter(|item| item.kind == ItemKind::Subtitle && item.stream == Some(stream)).next();
    found.unwrap_or_else(|| panic!("no subtitle item for stream {stream}")).id.clone()
}

/// The collision item of `doc`. Moved here from engine_refile.rs by Task 1 of phase 3's pull request 7, whose stand-in
/// comparison answers a collision.
pub fn collision_item(doc: &ReviewDoc) -> Item {
    let mut items = doc.titles.iter().flat_map(|title| &title.items);
    items.find(|item| item.kind == ItemKind::Collision).cloned().unwrap_or_else(|| panic!("{doc:?}"))
}

/// The first kept subtitle stream of the held job's decision: the one the tests' answers drop.
pub fn first_kept_subtitle(h: &Harness, id: &str) -> u32 {
    h.record(id).titles[0].decision.clone().unwrap().subtitles.kept[0].stream
}

/// What only the arguments of a remux hold, FFmpeg's copy of a finished file: it tells its progress on standard output
/// and writes a partial file. The copy of the subtitles writes an `.mks` file, and the sound's pass tells its progress
/// into a file.
pub const REMUX: [&str; 2] = ["pipe:1", ".partial"];

/// `REMUX` for the title `key` alone, as the answers of a disc with extras have it.
pub fn remux_of(key: &str) -> [&str; 3] {
    [REMUX[0], REMUX[1], key]
}

/// What only the arguments of the check of a film's copy hold: `ffprobe`'s read of the finished file's header, and its
/// listing of a piece of the rip and of the finished file (FM-R18). An extra's finished file has the needles of the
/// film's.
pub const FILE_HEADER: [&str; 2] = ["stream_disposition", ".partial"];
pub const RIP_LISTED: [&str; 2] = ["-show_data_hash", "title_t00.mkv"];
pub const FILE_LISTED: [&str; 2] = ["-show_data_hash", ".partial"];

/// Each piece that was listed, of a rip or of a finished file, in order.
pub fn pieces_listed(h: &Harness) -> Vec<Spawn> {
    h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "-show_data_hash")).collect()
}

/// Puts `answer` before all others of the scenario `file` in the tools folder, before any program has run: the
/// stand-in counts the runs by the place of an answer.
pub fn answer_first(h: &Harness, file: &str, answer: Value) {
    let path = h.tools().join(file);
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    scenario["responses"].as_array_mut().unwrap().insert(0, answer);
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// What `ffmpeg` says at the end of a copy: `tracks` are the packets and bytes of the rip's tracks, and `kept` their
/// numbers in the order of the finished file (`copy-report.txt`).
pub fn copy_report(tracks: &[(u64, u64)], kept: &[usize]) -> String {
    let line = |head: &str, place: usize, done: &str, (packets, bytes): (u64, u64)| {
        format!("{head} stream #0:{place} (audio): {packets} packets {done} ({bytes} bytes); \n")
    };
    let read = tracks.iter().enumerate().map(|(place, track)| {
        line("[in#0/matroska,webm @ 0x1] [verbose]   Input", place, "read", *track)
    });
    let written = kept.iter().enumerate().map(|(place, track)| {
        line("[out#0/matroska @ 0x2] [verbose]   Output", place, "muxed", tracks[*track])
    });
    read.chain(written).collect()
}

/// Each remux that was started, in order (`REMUX`).
pub fn remuxes_run(h: &Harness) -> Vec<Spawn> {
    let is_remux = |spawn: &Spawn| {
        let holds = |needle: &str| spawn.args.iter().any(|arg| arg.contains(needle));
        spawn.program.file_stem().is_some_and(|stem| stem == "ffmpeg") && REMUX.into_iter().all(holds)
    };
    h.spawns().into_iter().filter(is_remux).collect()
}

/// The arguments that `final_args` gives for the title `key` of the job `id`, from what is in the job's folder: a main
/// title with its decision's layout, an extra with all its tracks. The paths are those of `run`, the title's remux,
/// after a check that they are its rip and its partial file.
pub fn final_args_of(h: &Harness, id: &str, key: &str, run: &Spawn) -> Vec<String> {
    let folder = h.job_dir(id).join(key);
    let scan = parse(&fs::read_to_string(h.job_dir(id).join("scan.txt")).unwrap());
    let typed = disc(&scan).unwrap();
    let record = h.record(id);
    let of_job = title(&record, key);
    let number = of_job.scan_title;
    let header = file_header(&fs::read(folder.join("header.json")).unwrap()).unwrap();
    let selection = selected_streams(&scan, number, Selection::All).unwrap();
    let log = fs::read_to_string(folder.join("rip.txt")).unwrap();
    let planned = typed.title(number).unwrap();
    let staged = verify_rip(planned, &header, &selection, Some(&log), typed.is_dvd);
    let layout = of_job.decision.as_ref().map(|decision| decision.layout.clone());
    let layout = layout.unwrap_or_else(|| keep_all(planned, &staged, &Copies::new()));
    let raw = h.staging().join(id).join("rip").join(key).join(format!("title_t{number:02}.mkv"));
    let partial = h.library().join(".lazymkv-partial").join(format!("{id}-{key}.mkv.partial"));
    let input = &run.args[run.args.iter().position(|arg| arg == "-i").expect("an input") + 1];
    let output = run.args.last().unwrap();
    assert_eq!([Path::new(input), Path::new(output)], [raw.as_path(), partial.as_path()]);
    final_args(Path::new(output), &layout, &staged, &header, Path::new(input)).unwrap()
}

/// The rip that each remux read, in order: the argument after `-i`.
pub fn remux_inputs(h: &Harness) -> Vec<PathBuf> {
    let input = |spawn: Spawn| {
        let at = spawn.args.iter().position(|arg| arg == "-i").unwrap_or_else(|| panic!("no input: {spawn:?}"));
        PathBuf::from(&spawn.args[at + 1])
    };
    remuxes_run(h).into_iter().map(input).collect()
}

/// The rip's subtitle tracks that each remux kept, in order: their numbers joined by commas, or "" for none. The
/// stand-ins' header of the rip (`RAW_HEADER`) says which tracks are subtitles.
pub fn remux_subtitle_tracks(h: &Harness) -> Vec<String> {
    remuxes_run(h).iter().map(|remux| kept_tracks(h, remux, RAW_HEADER, "subtitles")).collect()
}

/// The tracks of `kind` (`video`, `audio`, `subtitles`) that `remux` took from its rip, in order: their numbers joined
/// by commas, or "" for none. The stand-ins' file `rip` is the rip's header and says of which kind each track is.
pub fn kept_tracks(h: &Harness, remux: &Spawn, rip: &str, kind: &str) -> String {
    let header = file_header(&fs::read(h.tools().join(rip)).unwrap()).unwrap();
    let of_the_kind = header.tracks.iter().filter(|track| track.r#type == kind);
    let of_the_kind: Vec<String> = of_the_kind.map(|track| track.id.to_string()).collect();
    let maps = remux.args.windows(2).filter(|pair| pair[0] == "-map");
    let tracks = maps.filter_map(|pair| pair[1].strip_prefix("0:").map(str::to_string));
    tracks.filter(|track| of_the_kind.contains(track)).collect::<Vec<_>>().join(",")
}

/// A hold on the next spawn whose arguments hold `-show_streams`, the stand-in ffprobe of a job's Probe, so that job
/// keeps the file-phase slot until `release` (`Harness::on_spawn`); `on` holds the next spawn of other needles. The
/// held spawn waits at most `WAIT` times `ci_factor`. Dropping the hold releases it, so a failing test never leaves the
/// engine's stop waiting for the step.
pub struct ProbeHold(Arc<(Mutex<(bool, bool)>, Condvar)>);

impl ProbeHold {
    /// Arms the hold on `h`'s next Probe: (reached, released) start false.
    pub fn new(h: &Harness) -> ProbeHold {
        ProbeHold::on(h, &["-show_streams"])
    }

    /// Arms the hold on `h`'s next spawn whose arguments hold each of `needles` (`Harness::on_spawn`), so the step that
    /// spawns it waits there before the run starts. Added by Task 11 of phase 3's pull request 6 to hold an extraction
    /// or a copy and then let it go on.
    pub fn on(h: &Harness, needles: &[&str]) -> ProbeHold {
        let shared = Arc::new((Mutex::new((false, false)), Condvar::new()));
        let hook = Arc::clone(&shared);
        h.on_spawn(needles, move || {
            let (lock, wake) = &*hook;
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 = true;
            wake.notify_all();
            let waited = wake.wait_timeout_while(state, WAIT * ci_factor(), |(_, released)| !*released);
            drop(waited);
        });
        ProbeHold(shared)
    }

    /// Whether the held Probe started within `WAIT` times `ci_factor`.
    pub fn wait_reached(&self) -> bool {
        let (lock, wake) = &*self.0;
        let state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = wake.wait_timeout_while(state, WAIT * ci_factor(), |(reached, _)| !*reached);
        let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        state.0
    }

    /// Lets the held Probe go on.
    pub fn release(&self) {
        let (lock, wake) = &*self.0;
        lock.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        wake.notify_all();
    }
}

impl Drop for ProbeHold {
    fn drop(&mut self) {
        self.release();
    }
}

/// The `review_action` of a `refinalise` of the filed job `id`: an answer that drops its first kept subtitle stream
/// (`dropping_the_first_kept`, from the engine's document) and a `commentary` label for that stream.
pub fn refinalise_with_a_label(h: &Harness, c: &mut Client, id: &str) -> Value {
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = dropping_the_first_kept(h, id, &doc);
    let answer = &overrides["subtitles"][0];
    let (title, stream) = (&answer["title"], &answer["stream"]);
    let label = json!({"title": title, "stream": stream, "kind": "subtitle", "label": "commentary"});
    json!({"job": id, "action": "refinalise", "overrides": overrides, "labels": [label]})
}

/// Makes the file-phase slot busy while the filed movie-direct job `id` waits: `rip_again` on it, and the disc in again
/// (`tok0`), so a second job of the disc rips and is held in its Probe (`ProbeHold`). Gives the hold and that job's ID.
pub fn second_rip_holds_the_slot(h: &Harness, id: &str) -> (ProbeHold, String) {
    let hold = ProbeHold::new(h);
    let mut c = Client::open(h);
    c.snapshot();
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    h.deliver();
    assert!(hold.wait_reached(), "the second rip's job never reached its Probe");
    let second = id.replace("-1", "-2");
    assert!(h.job_ids().contains(&second), "{:?}", h.job_ids());
    (hold, second)
}

/// The stand-ins of the rivals: both titles' headers and the remuxes, each title's writing `lazymkv-remux <key>`; with
/// `hang`, the remux of that title writes its partial file and then hangs until it is killed. A second call leaves a
/// title's file alone when it already holds those bytes: a hanging remux may still have it open for its copy, and
/// Windows refuses a write to a file another process has open.
pub fn rivals(h: &Harness, hang: Option<&str>) {
    // The scenario's one answer to a remux becomes the first title's, and the second title's comes last. A second call
    // finds both in their places, since the stand-in counts runs by the place of an answer in the file.
    let path = h.tools().join("ffmpeg-files.json");
    let mut files: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answers = files["responses"].as_array_mut().unwrap();
    for key in ["t00-00800", "t01-00801"] {
        let file = format!("remux-{key}.mkv");
        let (to, bytes) = (h.tools().join(&file), format!("lazymkv-remux {key}"));
        if fs::read(&to).ok().as_deref() != Some(bytes.as_bytes()) {
            fs::write(&to, &bytes).unwrap();
        }
        let mut remux = json!({"args_contain": remux_of(key), "stdout": "copy-progress.txt",
                               "stderr": "copy-report.txt"});
        let made = json!([{"arg_after": "matroska", "copy_from": file}]);
        if hang == Some(key) {
            (remux["creates_first"], remux["hang_after_line"]) = (made, json!(0));
        } else {
            remux["creates"] = made;
        }
        let place = |needles: Value| answers.iter().position(|answer| answer["args_contain"] == needles);
        match place(json!(remux_of(key))).or_else(|| place(json!(REMUX))) {
            Some(at) => answers[at] = remux,
            None => answers.push(remux),
        }
    }
    fs::write(&path, files.to_string()).unwrap();
    // The headers. Each answer stays in its place, since the stand-in counts runs by the place of an answer in the
    // file.
    let path = h.tools().join("ffprobe-files.json");
    let mut files: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answers = files["responses"].as_array_mut().unwrap();
    let [raw, partial] = [RAW_HEADER, PARTIAL_HEADER];
    let headers = [("title_t00.mkv", raw), ("title_t01.mkv", raw), (".partial", partial)];
    answers.retain(|answer| {
        answer["args_contain"][0] != "stream_disposition"
            || headers.iter().any(|(file, _)| answer["args_contain"][1] == *file)
    });
    for (file, header) in headers {
        let needles = json!(["stream_disposition", file]);
        let answer = json!({"args_contain": needles, "stdout": header});
        match answers.iter_mut().find(|answer| answer["args_contain"] == needles) {
            Some(old) => *old = answer,
            None => answers.push(answer),
        }
    }
    fs::write(&path, files.to_string()).unwrap();
}

/// How many remuxes of the title `key` were spawned.
pub fn remuxes_of(h: &Harness, key: &str) -> usize {
    remuxes_run(h).iter().filter(|spawn| spawn.args.iter().any(|arg| arg.contains(key))).count()
}

/// The stand-in makemkvcon's answers with `hang_after_line` added to the response whose needles hold `needle`, so
/// that run prints that many lines and then hangs until it is killed.
pub fn hanging(h: &Harness, needle: &str, lines: u64) -> String {
    let path = h.tools().join("makemkvcon64.json");
    let mut answers: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let responses = answers["responses"].as_array_mut().unwrap();
    let holds = |response: &&mut Value| response["args_contain"].as_array().unwrap().contains(&json!(needle));
    let found = responses.iter_mut().find(holds);
    found.unwrap_or_else(|| panic!("no response for {needle}"))["hang_after_line"] = json!(lines);
    answers.to_string()
}

/// Makes the job `id` one from before the questions on what to keep, while the engine is stopped: its own settings
/// without their answers. It is measured as it was then, so with the evidence off its one sound pass is the one that
/// makes `streamhash.txt`, for each title and into the staged folder too. Moved here from engine_file_phase.rs by the
/// plan for the expected times, whose engine_pace.rs needs such a job too.
pub fn without_the_questions(h: &Harness, id: &str) {
    let path = h.job_dir(id).join("settings.json");
    let mut own: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(own.as_object_mut().unwrap().remove("keep").is_some());
    fs::write(&path, own.to_string()).unwrap();
}

/// The harness's own limits with `change` made. Moved here from engine_failures.rs, with `floor`, by Task 5 of the
/// unreadable-title plan, whose own tests need both.
pub fn limits(change: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = patient_limits();
    change(&mut limits);
    limits
}

/// The floor of a limit a healthy run must stay under in a whole-job test (T35-E5).
pub fn floor() -> Duration {
    Duration::from_secs(2) * ci_factor()
}

/// The harness's limits, but long enough that a run a test holds on purpose is never ended by a watchdog before the
/// test stops the engine; set and started by a restart before any disc goes in. They hold across every later restart.
/// Moved here from engine_disc_phase.rs by Task 10 of phase 3's pull request 6, which holds an extraction.
pub fn hold_without_watchdogs(h: &Harness) {
    let held = Duration::from_secs(600);
    h.set_limits(Limits {
        scan: held,
        exit_wait: held,
        stall: held,
        no_line: held,
        read_errors: held,
        ..patient_limits()
    });
    h.restart();
}

/// Starts the harness again with limits of 10 s, for a test that waits until one of them ends a run that hangs on
/// purpose. The harness's own limits are longer under CI, where they must outlast a pause of the machine. The stand-in
/// makemkvcon's count of runs is put back, so the drive listing of this start does not take the hanging response.
pub fn end_hangs_after_10_s(h: &Harness) {
    let limit = Duration::from_secs(10);
    h.set_limits(Limits {
        header: limit,
        scan: limit,
        exit_wait: limit,
        stall: limit,
        no_line: limit,
        ..patient_limits()
    });
    let calls = h.tools().join("makemkvcon64.calls.json");
    let counted = fs::read(&calls).unwrap();
    h.restart();
    fs::write(&calls, counted).unwrap();
}

/// The first spawn whose arguments hold every one of its needles, held until `lose` has made a root unreachable.
/// Moved here from engine_failures.rs, with `lose_at_spawn` and `held_point`, by Task 1 of phase 3's pull request 7,
/// whose stand-in comparison loses the staging share in a rip.
pub struct LoseAtSpawn {
    spawned: Receiver<()>,
    lost: Sender<()>,
}

/// Holds the first spawn whose arguments hold every one of `needles` until `LoseAtSpawn::lose` lets it go.
pub fn lose_at_spawn(h: &Harness, needles: &[&str]) -> LoseAtSpawn {
    let (loss, hold) = held_point();
    h.on_spawn(needles, hold);
    loss
}

/// A `LoseAtSpawn` and the point it holds: the first call of the closure waits until `lose` lets it go; a later call
/// waits for nothing, since `lose` has dropped both ends by then.
pub fn held_point() -> (LoseAtSpawn, impl Fn() + Send + Sync + 'static) {
    let (started, spawned) = channel::<()>();
    let (lost, share_lost) = channel::<()>();
    let (started, share_lost) = (Mutex::new(started), Mutex::new(share_lost));
    let hold = move || {
        let _ = started.lock().unwrap().send(());
        let _ = share_lost.lock().unwrap().recv_timeout(WAIT * ci_factor());
    };
    (LoseAtSpawn { spawned, lost }, hold)
}

impl LoseAtSpawn {
    /// Waits for the held spawn, makes `root` unreachable with the reason `gone`, then lets the spawn go ahead.
    pub fn lose(self, h: &Harness, root: &str) {
        self.spawned.recv_timeout(WAIT * ci_factor()).expect("the spawn never came");
        h.shares().set_reach(root, Reach::Unreachable("gone".to_string()));
        self.lost.send(()).unwrap();
    }
}

/// Waits until the stand-in makemkvcon has taken its response `response` once (`wait_answered`).
pub fn wait_taken(h: &Harness, response: &str) {
    wait_answered(h, "makemkvcon64", response);
}

/// Waits until a stand-in has taken the response `response` of its answer file `<name>.json` once: it counts a run only
/// after it read its answers, so a run a test made hang does hang, and only then may the test put the answers back. The
/// spawn alone does not show that, since the stand-in reads them after it. The count file is read leniently, as the
/// stand-in may be writing it.
pub fn wait_answered(h: &Harness, name: &str, response: &str) {
    let path = h.tools().join(format!("{name}.calls.json"));
    let taken = |_: &Harness| {
        let counts = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        counts.is_some_and(|counts| counts[response].as_u64() == Some(1))
    };
    h.wait(&format!("{name} response {response}"), taken);
}

/// Sends `words` as a `command`, runs the words the relay gave the stand-in lazymkvctl through the real `lazymkv-dev`,
/// requires exit 0 and gives its output as JSON with those words (as compare_job.rs's `saved`). Used by
/// engine_tv.rs and engine_tv_sheet.rs.
pub fn relayed(h: &Harness, id: &str, words: &[&str]) -> (Value, Vec<String>) {
    let mut c = Client::open(h);
    c.snapshot();
    let (_, reply) = c.command(words);
    assert_eq!(reply, Reply::Ok { id: Some(1), result: json!({"exit_code": 0}) });
    let ctl = h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl"));
    let spawned = ctl.last().expect("a lazymkvctl spawn").args;
    let ctx = lazymkv_dev::evidence::Ctx::for_test(&h.job_dir(id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &spawned, &mut out, &mut err);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()), "{spawned:?}");
    (serde_json::from_slice(&out).unwrap(), spawned)
}

/// The words hold `--sessions` and the job folder's sessions.json (T42-R20).
pub fn hands_on_the_sessions(h: &Harness, id: &str, words: &[String]) -> bool {
    let at = words.iter().position(|word| word == "--sessions");
    at.is_some_and(|at| words[at + 1] == h.job_dir(id).join("sessions.json").display().to_string())
}

// The TV disc copied whole (phase 4 pull request 4, Tasks 8 and 9): its stand-ins and what a job answered with the
// three suggestions leaves behind, which `engine_copy.rs` asserts through the IPC and `ctl_engine.rs` through
// `lazymkvctl`.

/// `SKETCHES`' show folder and file stem, as the Shows folder files them.
pub const SKETCHES_FOLDER: &str = "Stand-in Sketches (2014) {tmdb-900221}";
pub const SKETCHES_STEM: &str = "Stand-in Sketches (2014)";
/// The keys of the three titles of episode length, by scan title 0, 1 and 2. Their playlists (00803, 00801, 00802)
/// put title 1 first, so the suggestions are title 1, 2 and 0 as episodes 1, 2 and 3 (Review Focus 6).
pub const EPISODE_KEYS: [&str; 3] = ["t00-00803", "t01-00801", "t02-00802"];
/// The keys of the six clips of 11 minutes, scan titles 3 to 8: offered, never suggested, never extracted.
pub const CLIP_KEYS: [&str; 6] = ["t03-00011", "t04-00012", "t05-00013", "t06-00014", "t07-00015", "t08-00016"];

/// The show the disc's name finds (`tv-copy-plan`'s), whose episodes run 22 minutes.
pub const SKETCHES: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900221 };

/// The film of `movie-direct`, whose one title runs 1 h 59 min 10 s.
pub const FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };

/// TMDb's record of the film `id`, made up: named `title`, of 1999, with a running time of `minutes`.
pub fn film_record(id: i64, title: &str, minutes: u32) -> Vec<u8> {
    let record = json!({"id": id, "title": title, "original_title": title, "release_date": "1999-05-06",
                        "original_language": "en", "runtime": minutes, "external_ids": {"imdb_id": format!("tt{id}")}});
    record.to_string().into_bytes()
}

/// The scenario's record of `FILM` with a running time of `minutes` in place of its 119.
pub fn film_of(h: &Harness, minutes: u32) -> Vec<u8> {
    let answer = fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap();
    let mut record: Value = serde_json::from_slice(&answer).unwrap();
    record["runtime"] = json!(minutes);
    record.to_string().into_bytes()
}

/// Takes the scenario's own answer for `FILM`, the first one served, so the engine gets the answers the test adds.
/// Called once a first answer of the test's own is added, and before the disc is inserted.
pub fn skip_the_scenarios_film(h: &Harness) {
    let taken = h.http().get(&record_url(FILM), &[]).expect("the scenario answers its film");
    let record: Value = serde_json::from_slice(&taken.body).unwrap();
    assert_eq!(record["runtime"], json!(119), "the answer taken is the scenario's");
}

/// The review reasons of each decision the job made, in order.
pub fn decided_reasons(h: &Harness, id: &str) -> Vec<Vec<ReviewReason>> {
    let reasons = |line: lazymkv_core::record::Transition| match line.event {
        Some(Event::DecisionDone { reasons, .. }) => Some(reasons),
        _ => None,
    };
    h.transitions(id).into_iter().filter_map(reasons).collect()
}

/// Waits until the job has decided `decisions` times and has then been held or filed, or has failed; the state it
/// stopped in, as `State::as_str`.
pub fn stopped_after(h: &Harness, id: &str, decisions: usize) -> String {
    h.wait("the job held, filed or failed", |h| {
        let state = logged_state(h, id);
        state == "Failed"
            || decided_reasons(h, id).len() == decisions && ["NeedsReview", "Filed"].contains(&state.as_str())
    });
    logged_state(h, id)
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
pub fn wait_filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// The extractions the engine asked of makemkvcon: each spawn whose arguments hold `mkv` and a `file:` source.
pub fn extractions(h: &Harness) -> Vec<Spawn> {
    let extracts = |spawn: &Spawn| {
        spawn.args.iter().any(|arg| arg == "mkv") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    h.spawns().into_iter().filter(extracts).collect()
}

/// `<staging>/<id>/extract/<key>`, a title's extraction folder (T36-R18).
pub fn extract_dir(h: &Harness, id: &str, key: &str) -> PathBuf {
    h.staging().join(id).join("extract").join(key)
}

/// The TV disc of these tests planned and copied: `movie-direct`'s tools under `tv-copy-plan` (the scan of three
/// titles of 22 minutes, each two clips, and six clips of 11 minutes; the name that finds `SKETCHES`) and `tv-copy`
/// (the copy, its scan and the extractions of the three), with a Shows folder and `copy_only`'s settings.
pub fn tv_harness() -> Harness {
    let scenarios = ["movie-direct", "tv-copy-plan", "tv-copy"];
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, copy_only())
}

/// Inserts the TV disc, waits until it is held after its copy, and asserts the plan it was copied for: TV by
/// structure, in copy mode, with no planned title, so every title the hold offers is not wanted until answered
/// (T36-R8, T36-R20). The job's ID.
pub fn tv_held(h: &Harness) -> String {
    let id = held_after_copy(h, "movie-direct");
    let record = h.record(&id);
    let plan = record.plan.as_ref().unwrap();
    // TV by structure: the disc's name, "Stand-in Sketches", has no season marker.
    assert_eq!((plan.kind, plan.kind_source, plan.mode), (Kind::Tv, KindSource::Structure, Mode::Copy));
    let copied = "title confidence 0.60, 0 candidate titles (limit 0): whole-disc copy mode (6.3)";
    assert!(plan.evidence.sentences.iter().any(|sentence| sentence == copied), "{:?}", plan.evidence.sentences);
    let offered: Vec<&str> = plan.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(offered, [&EPISODE_KEYS[..], &CLIP_KEYS[..]].concat());
    assert!(plan.titles.iter().all(|title| title.role == PlannedRole::NotWanted), "{:?}", plan.titles);
    id
}

/// The keys of the titles extracted, by each extraction's folder, sorted.
pub fn extracted_keys(h: &Harness) -> Vec<String> {
    let folder = |spawn: &Spawn| {
        let last = PathBuf::from(spawn.args.last().cloned().unwrap_or_default());
        last.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let mut keys: Vec<String> = extractions(h).iter().map(folder).collect();
    keys.sort();
    keys
}

/// `text` with the harness's own folder, which differs from one harness to the next, written as `<harness>`, so that
/// two harnesses compare.
pub fn masked(h: &Harness, text: &str) -> String {
    without_folder(text, &h.data().parent().unwrap().display().to_string())
}

/// `text` with the folder `root` written as `<harness>`, in each form decide.json writes a folder of Windows: with
/// JSON's doubled backslashes, with forward slashes, and as `Path::display` gives it.
pub fn without_folder(text: &str, root: &str) -> String {
    text.replace(&root.replace('\\', "\\\\"), "<harness>")
        .replace(&root.replace('\\', "/"), "<harness>")
        .replace(root, "<harness>")
}

/// Every file below `dir`, its parts joined with '/', sorted.
pub fn files_under(dir: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let parts = path.strip_prefix(root).unwrap().components();
                let parts: Vec<String> = parts.map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                found.insert(parts.join("/"));
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}

/// `SKETCHES`' file of season 1's `code` with TMDb's name of the episode, as the Shows folder holds it.
pub fn sketches_file(code: &str, name: &str) -> String {
    format!("{SKETCHES_FOLDER}/Season 01/{SKETCHES_STEM} - {code} - {name}.mkv")
}

/// The three files the suggestions file under the Shows folder.
pub fn three_episodes() -> BTreeSet<String> {
    let files = [("S01E01", "Sketch One"), ("S01E02", "Sketch Two"), ("S01E03", "Sketch Three")];
    files.into_iter().map(|(code, name)| sketches_file(code, name)).collect()
}

/// The stored session of `show`'s `season` as a `SeasonSession`.
pub fn stored_session(h: &Harness, show: i64, season: u32) -> SeasonSession {
    let path = h.data().join("sessions").join(format!("{show}-s{season:02}.json"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("format");
    serde_json::from_value(value).unwrap()
}

/// The (episode, title) entries `fingerprint` holds in `session`, sorted.
pub fn entries_of(session: &SeasonSession, fingerprint: &str) -> Vec<(u32, u32)> {
    let held = session.assigned.iter().filter(|entry| entry.fingerprint == fingerprint);
    let mut entries: Vec<(u32, u32)> = held.map(|entry| (entry.episode, entry.title)).collect();
    entries.sort_unstable();
    entries
}

/// Asserts that the job `id` was filed as the three suggestions: exactly the three titles of episode length were
/// extracted (no clip), the Shows folder holds exactly their three files, the Movies folder holds no file, and the
/// stored session of season 1 holds the disc's episodes 1 to 3 as titles 1, 2 and 0.
pub fn filed_as_the_three_episodes(h: &Harness, id: &str) {
    wait_filed(h, id);
    h.settle();
    assert_eq!(extracted_keys(h), EPISODE_KEYS);
    for key in CLIP_KEYS {
        assert!(!extract_dir(h, id, key).exists(), "{key} was extracted");
        assert_eq!(title(&h.record(id), key).attempts, 0, "{key}");
    }
    assert_eq!(files_under(&h.shows()), three_episodes());
    assert_eq!(files_under(h.library()), BTreeSet::new(), "a file under the Movies folder");
    let session = stored_session(h, SKETCHES.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint("movie-direct")), [(1, 1), (2, 2), (3, 0)]);
}

// The unknown TV season's stand-ins (`tv-unknown-season` and `tv-unknown-season-d2`), moved here from
// engine_tv_sheet.rs by Task 1 of phase 4's pull request 5, whose stand-in comparisons answer those discs too.

/// The show the name's search finds (`tv-mapped-season`'s), which the lookups take as the plan's identity.
pub const SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };

/// Records `SHOW`'s record and its season 1 from `tv-mapped-season`'s files.
pub fn answer_show(h: &Harness) {
    let record = fs::read(h.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(h.tools().join("tmdb-season-answer.json")).unwrap();
    h.http().answer(&lazymkv_clients::record_url(SHOW), 200, &record);
    h.http().answer(&lazymkv_clients::season_url(SHOW.id, 1), 200, &season);
}

/// A title's episodes answer.
pub fn episodes(title: u32, season: u32, numbers: &[u32]) -> Value {
    json!({"title": title, "role": "episodes", "season": season, "episodes": numbers})
}

/// A title not wanted.
pub fn not_wanted(title: u32) -> Value {
    json!({"title": title, "role": "ignored"})
}

/// The season's second disc: a synthetic disc in tok1, whose scan is `tv-unknown-season-d2`'s `scan-d2-named.txt`
/// (the first disc's titles under another volume name, pinned by engine_tv.rs). TheDiscDB does not know it
/// (`Harness::miss_disc`). Its label names the show and a disc number but no season, so its name's search finds
/// `SHOW`, as the first disc's does.
pub const SECOND: &str = "stand-in_show_d2";

/// `tv-unknown-season` with the second disc in tok1: `tv-unknown-season-d2` holds both discs' scans and rips.
pub const TWO_DISCS: [&str; 5] =
    ["movie-direct", "tv-mapped-season", "tv-mapped-season-d2", "tv-unknown-season", "tv-unknown-season-d2"];

/// A harness with a Shows folder over `TWO_DISCS` and then `more`, with `settings`, `SHOW` answered and the second
/// disc's lookups recorded as a miss.
pub fn two_discs(more: &[&str], settings: Value) -> Harness {
    let scenarios = [&TWO_DISCS[..], more].concat();
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let search = fs::read_to_string(h.tools().join("tmdb-search-show.json")).unwrap();
    h.miss_disc(SECOND, &search);
    answer_show(&h);
    h
}

/// The record of the film `tmdb-search-show.json` lists beside the show (made up). The lookups ask it first and then
/// choose the show's record by the disc's kind (`tmdb-replaced`, T42-R15); `tv-unknown-season`'s http.json does not
/// record it.
const FILM_RESULT: &str = r#"{"id":900209,"title":"Stand-in Show","original_title":"Stand-in Show",
    "release_date":"2003-04-05","original_language":"en","runtime":101,"external_ids":{"imdb_id":"tt0900209"}}"#;

/// Records `FILM_RESULT`, so no lookup of an unknown TV disc of `SHOW` asks a URL the test has not recorded.
/// Unrecorded, each such job waits some seconds for that answer before it is held. It is recorded with
/// `Harness::answer_record`, so each scan waits for the record's status line: the first round has then ended, and the
/// plan is made with the search's answer, names `SHOW` and writes the job's sessions.json on every system.
pub fn answer_film_result(h: &Harness) {
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900209 };
    h.answer_record(film, FILM_RESULT.as_bytes());
}

/// The episodes each title's line shows, by title key, in the sheet's order.
pub fn lines_of(doc: &ReviewDoc) -> Vec<(String, Vec<u32>)> {
    let line = |title: &lazymkv_core::review_doc::DocTitle| title.episode.as_ref().map(|line| line.episodes.clone());
    doc.titles.iter().map(|title| (title.key.clone(), line(title).unwrap_or_default())).collect()
}

/// The episodes of each title's line, by its scan title, in the sheet's order.
pub fn numbers_on(doc: &ReviewDoc) -> Vec<(u32, Vec<u32>)> {
    lines_of(doc).into_iter().map(|(key, numbers)| (doc_title(doc, &key), numbers)).collect()
}

/// The scan title of `key` on the sheet.
pub fn doc_title(doc: &ReviewDoc, key: &str) -> u32 {
    doc.titles.iter().find(|title| title.key == key).map(|title| title.scan_title).expect("the title on the sheet")
}

/// Makes `change` to the answer of the scenario `file` in the tools folder whose needles are `needles`. Used by
/// engine_unread.rs, whose `spoil` undoes a change of `makemkvcon64.json`, and engine_extras.rs, as are the six helpers
/// after it.
pub fn change_answer(h: &Harness, file: &str, needles: &[&str], change: impl FnOnce(&mut Value)) {
    let path = h.tools().join(file);
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut answers = scenario["responses"].as_array_mut().unwrap().iter_mut();
    let answer = answers.find(|answer| answer["args_contain"] == json!(needles));
    change(answer.unwrap_or_else(|| panic!("no answer for {needles:?} in {file}")));
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// `change_answer` for the header that `ffprobe` gives of a file whose path has `file` in it.
pub fn header_answer(h: &Harness, file: &str, change: impl FnOnce(&mut Value)) {
    change_answer(h, "ffprobe-files.json", &["stream_disposition", file], change);
}

/// The number by which `wait_taken` knows the answer of the stand-in makemkvcon's scenario whose needles are `needles`
/// (`answer_place`).
pub fn answer_number(h: &Harness, needles: &[&str]) -> String {
    answer_place(h, "makemkvcon64", needles)
}

/// The number by which `wait_answered` knows the answer of the file `<name>.json` whose needles are `needles`: the
/// position in the file of the first one that has them.
pub fn answer_place(h: &Harness, name: &str, needles: &[&str]) -> String {
    let path = h.tools().join(format!("{name}.json"));
    let scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut answers = scenario["responses"].as_array().unwrap().iter();
    let position = answers.position(|answer| answer["args_contain"] == json!(needles));
    position.unwrap_or_else(|| panic!("no answer for {needles:?} in {name}.json")).to_string()
}

/// Writes `bytes` to a file beside `path` that is then renamed over it. The engine may be running, and a stand-in that
/// reads the file meanwhile gets the old one or the new one, never half of one (as `change_responses` does).
pub fn put(path: &Path, bytes: &[u8]) {
    let partial = path.with_extension("partial");
    fs::write(&partial, bytes).unwrap();
    fs::rename(&partial, path).unwrap();
}

/// The title key of every rip asked of makemkvcon, in order: the name of its last argument, the title folder
/// `<staging>/<job>/rip/<key>`. It counts the rips of both drives and of both discs, whose keys are the same.
pub fn rips(h: &Harness) -> Vec<String> {
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    rips.map(|spawn| Path::new(spawn.args.last().unwrap()).file_name().unwrap().to_str().unwrap().to_string()).collect()
}

/// The first job of `disc`, in any drive.
pub fn job_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Inserts `disc` in `drive`, waits until its job is Filed or Failed, and settles: the job's ID. It is for a disc's
/// first insertion only: a job that has ended before is in such a state already, and the wait would return at once.
pub fn run_job(h: &Harness, drive: &str, disc: &str) -> String {
    h.insert(drive, disc);
    let id = job_of(h, disc);
    h.wait("the job ends", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

/// The text of the job's job.log.
pub fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// `lazymkvctl` over the harness's test pipe with `stdin` as its input: the exit code, standard output and standard
/// error. At a terminal when `interactive`, so `review` asks its questions and reads the answers from `stdin`.
pub fn ctl_as(harness: &Harness, argv: &[&str], stdin: &[u8], interactive: bool) -> (i32, String, String) {
    let scratch = Scratch::new("ctl-engine");
    let ctx = Ctx::for_test(&scratch.0);
    let connector = harness.client();
    let mut input = stdin;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
    let (stdin, out_to, err_to) = (&mut input, &mut out, &mut err);
    let env = Env { ctx: &ctx, connector: Some(&connector), stdin, out: out_to, err: err_to, interactive };
    let code = run(&argv, env);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// What the steps said so far of the long work of the job `id`, in order, for the expected times: "<kind> <title>
/// <size>: <what>", with "-" for what the piece does not say. `what` is "measured" or "done" at its end, and at its
/// beginning the first run that job.log names after it, which has to be the piece's own.
pub fn news_of(h: &Harness, id: &str) -> Vec<String> {
    let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap();
    let run_after = |lines: usize| {
        let run = log.lines().skip(lines).find_map(|line| line.strip_prefix("run "));
        run.and_then(|run| run.split_once(": ")).map_or("no run", |(name, _)| name)
    };
    let line = |news: NewsSeen| {
        let what = match (news.done, news.ms) {
            (false, _) => run_after(news.log_lines),
            (true, Some(_)) => "measured",
            (true, None) => "done",
        };
        let (kind, title) = (json!(news.work.kind), news.work.title.unwrap_or_else(|| "-".to_string()));
        let size = news.work.size.map_or_else(|| "-".to_string(), |size| size.to_string());
        format!("{} {title} {size}: {what}", kind.as_str().unwrap())
    };
    h.news().into_iter().filter(|news| news.job == id).map(line).collect()
}

/// The news at the end of the measuring step for `movie-direct`'s film: each piece of the title is done, whether it
/// ran or not, and then the menu map, which no agent program makes here.
pub const TITLE_MEASURED: [&str; 5] = [
    "subtitles t00-00800 4096: done",
    "levels t00-00800 4096: done",
    "checksums t00-00800 4096: done",
    "reading t00-00800 -: done",
    "menu_map - -: done",
];

/// Where the harness's clock stands until a test moves it, in Unix seconds: 2026-10-24 00:00:00, also in local time.
pub const START: u64 = 1_792_800_000;

/// Moves the harness's clock to `seconds` after `START`.
pub fn clock_at(h: &Harness, seconds: u64) {
    h.host().set_now_ms((START + seconds) * 1000);
}

/// What the tests of the expected times know of earlier discs: how many seconds a rip, the pass over the sound for the
/// tuning evidence, and a remux took.
pub const SPEEDS: [(PaceKind, u64); 3] = [(PaceKind::Rip, 3600), (PaceKind::Levels, 1200), (PaceKind::Remux, 1800)];

/// A sample of `seconds`, a rip or a disc copy in tok0 from a Blu-ray.
pub fn sample(kind: PaceKind, size: Option<u64>, seconds: u64) -> Sample {
    let is_read = matches!(kind, PaceKind::Rip | PaceKind::Copy);
    let (drive, disc) = (is_read.then(|| "tok0".to_string()), is_read.then_some(DiscFormat::BluRay));
    Sample { kind, drive, disc, size, ms: seconds * 1000 }
}

/// Writes `pace.json` with `samples` and restarts the engine, which reads the file as it starts.
pub fn with_samples(h: &Harness, samples: impl IntoIterator<Item = Sample>) {
    let mut pace = Pace::default();
    for sample in samples {
        assert!(pace.add(sample.clone()), "{sample:?}");
    }
    fs::write(h.data().join("pace.json"), serde_json::to_vec(&pace).unwrap()).unwrap();
    h.restart();
}

/// `with_samples` with ten equal samples of each kind of `speeds`, which took so many seconds: of 4096 bytes, the size
/// of `movie-direct`'s title, but for a menu map, which has no size. Ten keep the few milliseconds of a stand-in's own
/// run out of the median.
pub fn with_speeds(h: &Harness, speeds: &[(PaceKind, u64)]) {
    let ten = |&(kind, seconds): &(PaceKind, u64)| {
        let size = (kind != PaceKind::MenuMap).then_some(4096);
        std::iter::repeat_n(sample(kind, size, seconds), 10)
    };
    with_samples(h, speeds.iter().flat_map(ten));
}

/// `with_speeds` with `SPEEDS`. A test that runs on them has `keep_tuning_evidence` on, or no levels pass is to come.
pub fn with_pace(h: &Harness) {
    with_speeds(h, &SPEEDS);
}

/// The samples that the engine keeps in `pace.json`.
pub fn samples(h: &Harness) -> Vec<Sample> {
    Pace::read(&fs::read(h.data().join("pace.json")).unwrap()).unwrap().samples
}

/// The job `id` as a new client's snapshot has it.
pub fn seen(h: &Harness, id: &str) -> Value {
    let snapshot = Client::open(h).snapshot();
    let job = snapshot["jobs"].as_array().unwrap().iter().find(|job| job["id"] == json!(id));
    job.cloned().unwrap_or_else(|| panic!("no {id} in {snapshot}"))
}

/// The expected times in a job's summary: when its disc is out and when it is in the library, in seconds after `START`,
/// and the words for both.
pub fn times(summary: &Value) -> (Option<u64>, Option<u64>, &str) {
    let after = |key: &str| summary.get(key).map(|unix| unix.as_u64().unwrap() - START);
    let words = summary["expected"].as_str().unwrap_or_else(|| panic!("no words in {summary}"));
    (after("expected_disc_out_unix"), after("expected_in_library_unix"), words)
}
