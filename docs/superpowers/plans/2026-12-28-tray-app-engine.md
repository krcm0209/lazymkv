# The Desktop App, Pull Request 2: The Engine's Part — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-28 ("Approve, subagents"), with the five recommended answers. Built by subagents, a review after each task.

**Goal:** The engine tells a connected program everything the desktop app has to show, tries what a user types before it is saved, and starts the app and keeps it running. All of it can be tried without the app.

**Architecture:** The messages, the words for each check's result and their sentences sit in `core`, which has no I/O. The engine's owner thread sends the new messages; whatever may wait on a share, a key or a program runs on the check thread that the self-test already uses. Three new Windows calls (drives without a disc, starting the app, looking a task up) go behind seams in `platform` with fakes, so all but them is tested on three systems.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate and no new feature of `windows-sys`, unless Task 4 names one.

**Spec:** `docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), part 11 without `setup_done`, with the parts it points to: 7.1 to 7.3, 8.1, 8.3, 9.2 to 9.9, 10. What pull request 1 left: `docs/phase5/app-shell.md`, "What the next pull requests take".

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 5. The mini PC (Task 15) is asked again by name when it is time.

1. **Two pull requests in place of one.** 2a is "the connection" (Tasks 1 to 7): what the status page needs. 2b is "the checks" (Tasks 8 to 15): what the set-up needs.
   - **Recommended: yes.** Pull request 3 can start after 2a. Four other sessions change the same two files (`owner.rs`, `ipc.rs`), and two smaller changes meet them more easily than one large one.
   - *The other answer:* one pull request, about twice as long to review.
2. **The plain sentence for a waiting or failed disc, and the test message, wait for PU-3.** PU-3 (plain words for every message) is planned but not built. Writing the sentences here would make them twice.
   - **Recommended: yes.** Task 14 does it if PU-3 is on main by then. If not, pull request 3 takes that task as it is written here.
3. **When the engine starts the app.** Only when the engine itself runs in the background, as at sign-in. An engine that somebody starts by hand in a black window starts nothing.
   - **Recommended: yes.** Otherwise each test by hand would open the app too.
4. **A folder that does not open after a start.** The engine checks the three folders after each start and sends a message if one no longer opens (the design, 9.4). Right after sign-in the network is often not there yet.
   - **Recommended: look a second time after 2 minutes, and send the message only if it fails twice.**
   - *The other answer:* a message at once, with false alarms on some mornings.
5. **GitHub.** One draft pull request for each half, and pushes to its branch as the tasks need CI. Merging stays your word each time.

The sentences marked *new* in Task 8 are mine. You read them before 2b is merged, as TO-6 says.

## Global Constraints

- `v` stays 1. A field that older programs do not know may be added; none is renamed, moved or taken away. `lazymkvctl` of today must still read every line.
- The app never writes `settings.json`, never talks to TMDb or a share, never reads a disc (the design, part 11). So each of these is a request to the engine.
- A value that is only tried (`check_value`) goes into no setting, no secret, no log and no error text. `lazymkvctl` reads it from standard input only.
- The owner thread waits for nothing slow: no share, no network, no program. Those run as a check (`CheckWork`), one at a time.
- Every new `Msg` has its arm in `on_message` and in `quiet_message`.
- Texts of the design's part 9 are taken letter for letter. The word is "movie". No sentence prefers one answer on what to keep (D24).
- Every Win32 call sits in `platform::win`, each `unsafe` with a `// SAFETY:` line. Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`).
- Tests first: each is seen to fail for the stated cause before the code is written. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. The whole suite and every line of `win` run in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- A push cancels the CI run before it. `ci.yml` finishes on Windows before the next push.
- Commits: signed, the owner's identity, no agent lines, and none in the pull requests' texts. Nothing private in the repository: made-up servers (`homeserver`), folders and names only.
- Subagents get a model by name: Sonnet for Tasks 1, 3, 6 and 7, Opus for the others and for every review.

## Review Focus

1. Several settings change within a second, or the engine is busy: a connected client still ends with the last state, never with the one before. (Task 2)
2. The app crashes at each start: three more tries, one line in the log, then quiet. The engine and a disc in work notice nothing. (Task 5)
3. A folder on a computer that is switched off, or a password typed wrong: the answer comes within 30 seconds of its turn, the account is tried once for each press, and neither a disc in work, a new disc nor the engine's stop waits for it. (Tasks 11, 12)
4. A key, address or password that is only tried, and the engine's check panics with the value in its message, or the pipe breaks: the value is in no log and no answer. (Task 12)
5. An older or newer engine on the other end: its version can always be read, even when the rest of its line cannot, and an unknown word for a result shows the engine's own text instead of nothing. (Tasks 1, 8)

## This plan's rulings (EP-R1 to EP-R30)

Rulings made while building are EP-E1 onwards, in the ledger and the notes.

**What is sent**

- **EP-R1. `overview` is a struct of its own inside `Snapshot`** (`#[serde(flatten)]`), so the two can never differ, and the snapshot's line keeps its keys in today's order with the new ones at its end. *Cost if wrong:* one struct is taken apart again.
- **EP-R2. A mark says that something changed; nothing compares after each message.** Building the overview reads `settings.json` and the store of secrets, too slow for every progress line. The mark is set at the places Task 2 lists. When it is due, the overview is built and only sent if its line differs from the last one that went out. A new client's snapshot counts as the last one, and before it goes out the clients already there get what is still due. Otherwise one of them could keep an old state. *Cost if wrong:* a forgotten place shows up late, at the next change or connection.
- **EP-R3. The owner loop waits with a deadline** (`recv_timeout`) for the next overview and the next look at the app, instead of a timer thread. Both deadlines are owner state. *Cost:* none seen; `Timers` knows whole minutes only.
- **EP-R4. The drives come from Windows, their names from MakeMKV.** `Host::optical_drives` lists the letters, disc or not. The name is the drive's own from MakeMKV's last listing, without the serial number at its end. Before the first listing it is `null`. *Cost if wrong:* a longer name on the status page. The same list serves pull request 4, which had it on its list.
- **EP-R5. `reading` ends with the engine's own walk of the disc.** After a disc that could not be read the state is `disc` without a label: something is in the drive. *Cost:* none; the failure has its own message.
- **EP-R6. `Progress.overall` counts bytes of the planned titles.** While a title is ripped: the titles already ripped plus this one's share. While a whole disc is copied: the copy's share. In every other step, or when a size is unknown, it is left out. A title that is ripped again counts once. *Cost if wrong:* a percentage that stands still for a while.
- **EP-R7. `notice` is always sent, whatever the settings say.** The app decides with `messages.windows`, since only it shows Windows messages. *Cost:* a program that ignores the setting shows a message.
- **EP-R8. `stopping` is sent on every way out**: `lazymkvctl stop`, a stop at the console, a forced stop. Not when Windows ends the engine at sign-out; the app then ends too.

**The app**

- **EP-R9. `hello` is believed.** The pipe lets in only this user's programs with raised rights, and such a program could do anything the app can. So no process is watched: the end of the connection is the end of the app. This narrows the design's 7.1 ("the engine then watches that process"). *Cost if wrong:* an app that hangs is not noticed; a watched process would not notice either.
- **EP-R10. The engine sees a running app by the app's own mutex**, the one a second app looks at. Three rules follow. No app runs: start one. One runs and has not said hello: wait 10 seconds, look again, never start a second. A connected app went away: start one after 2 seconds, at most 3 more times in 10 minutes, then one log line and no more until the engine's next start.
- **EP-R11. After `ui_quit` the engine starts nothing until its own next start.** If the user opens the app again and it says hello, the engine watches it again. The design leaves this case open. An engine that was replaced by an update brings the icon back, also for a user who had closed it: the design's 7.3 wants the new engine to start the new app, and the engine keeps no memory of the closed icon.
- **EP-R12. The app is started outside every Job Object of the engine**, at normal priority (the engine's task runs below it), with the engine's rule for the environment of its children, only from a folder that no ordinary program can change (SH-R13), and with `--elevated --quiet` (SH-R3). If `lazymkv.exe` is not beside the engine, one log line says so and nothing more happens. That is the case in every release until pull request 3 (SH-R11).
- **EP-R13. The reason of a refused start is only written once the data folder is known to be safe.** A start refused before that (no raised rights, another engine, a folder that others can change) leaves no file. The app finds the first two out by itself. *Cost:* for the rest it says "lazymkv did not start" without a reason.

**The checks**

- **EP-R14. A closed list of words** (`CheckCode`), and for every row and word a sentence in `core::check_text`. An unknown word of a newer engine reads as `Other` and shows `detail`. MakeMKV's five messages about its key share the word `licence_refused` until pull request 4 has looked them up; it then splits the word (the design names `key_expired`).
- **EP-R15. Three more fields than the design names:** `host` (the computer the row is about), `minimum` (the version asked for) and, on a check of a folder, `free_bytes`. Without the first two a sentence would have to be cut out of `detail`.
- **EP-R16. Why a share did not open is asked for beside `reach`**, with `ShareConnector::refusal`, as `access` already says how it got in. `Reach::Unreachable(String)` stays: about 140 places use it. *Cost if wrong:* two checks of one share at the same moment may show each other's word; both are answers of that share from the last seconds.
- **EP-R17. Three cases that all look "busy" today get words of their own.** MakeMKV's window is open: `makemkv_open`. Somebody else runs its command line: `makemkv_busy`. The engine runs it for a disc: the last word stays. In the first two the row now fails, so that the set-up can say what to close. The field `busy` stays true in all three, since a job that waits for MakeMKV goes on by it.
- **EP-R18. `drive` and `start_at_sign_in` are rows of the self-test.** The drive row fails too if Windows sees a drive that MakeMKV does not. The start row accepts today's older task name `lazymkv-engine`, since the installer is not there yet.
- **EP-R19. A check of some rows keeps the others as they were**, and `finished_unix` is the end of the last whole self-test. "Last check, 6:00 PM" would otherwise be said of rows that are a day old.
- **EP-R20. `check_value` waits its turn behind the check that runs, before all that wait.** Two checks at once would write the same probe file into one folder. *Cost:* while MakeMKV is being checked, the answer to a folder takes up to its time. If that is felt in pull request 4, the probe file gets a name of its own and the value a thread of its own.
- **EP-R21. A folder that is tried is not changed**, except for the one small file. The self-test makes a missing staging folder and `.lazymkv-partial`; a tried folder gets neither.
- **EP-R22. A login that was tried stays open in Windows' session** until the restart. Closing it could cut the share off under a disc in work. A refused one is not entered in the engine's memory of refused logins, which is about the stored one. *Cost:* after a login under the wrong but valid name, the right one gives "already connected under another name" and needs a restart, as the design's sentence says.
- **EP-R23. A channel that is off passes its row** with the word `switched_off`. `messages` has all three channels on by default; for a new user the other two send nothing because they have no address (TC-17).
- **EP-R24. The three folders are checked as part of the self-test's rows**, so a client sees the result. New event `folders_closed`, one message for all folders that do not open. A stored login that is wrong is tried once at each start of the engine; the second look does not try it again, since the engine remembers a refused one while it runs.
- **EP-R25. `lazymkvctl` keeps its JSON output.** `selftest --plain` and `check-value` print the sentences of `check_text`.
- **EP-R26. `lazymkvctl` says neither `hello` nor `ui_quit`.** Both are only for the app. They are tried through the tests' client and seen in `engine.log`.

- **EP-R27. An unset `tuning_root` passes while `keep_tuning_evidence` is off.** Today that row fails, also when nothing needs the folder. Every new user would see a problem in the last check that no step can solve. This and MakeMKV's open window (EP-R17) are the only verdicts the plan changes.
- **EP-R28. The file calls of a folder's check get the 30 seconds that the calls to a share have.** Today only `reach` and `free_bytes` have a limit. A share that hangs at the write would block every later check and the engine's stop, and Task 13 now asks at each start.
- **EP-R29. Folders inside each other get a sentence of their own.** The design has one sentence for this and for lazymkv's own folder ("Please choose a folder outside lazymkv's own folder."). It would be untrue for a work folder inside the movies. The owner reads the new one with the others.
- **EP-R30. Two answers of a share get words the design does not have:** no folder of that name is shared there (`missing`, not "does not answer"), and the login is right but may not open the folder (`no_access`).

## Files

| File | Holds | Half |
|---|---|---|
| `crates/core/src/ipc.rs`, `lib.rs` | the messages and requests; `VERSION` | both |
| `crates/core/src/progress.rs` (new) | `overall` | 2a |
| `crates/core/src/settings.rs` | `Messages` | 2a |
| `crates/core/src/check_text.rs` (new) | `CheckCode`, `check_text` | 2b |
| `crates/platform/src/lib.rs`, `fakes.rs`, `win/host.rs`, `win/app.rs` (new) | `Host::optical_drives`, `AppProgram`, `DesktopApp`, `IpcConnector::last_refusal` | 2a |
| `crates/platform/src/{shares,bounded,tasks}.rs`, `win/tasks.rs` | `NoReach`, `try_login`, `Autostart::state` | 2b |
| `crates/engine/src/app_run.rs` (new) | when the app is started | 2a |
| `crates/engine/src/check_value.rs` (new) | trying a value, making a folder | 2b |
| `crates/engine/src/{owner,native,notify,selftest,testkit,ipc_server}.rs` | sending, starting, rows and their words | both |
| `crates/ctl/src/engine_cmds.rs` | the new commands | both |
| `crates/fake-tools/tests/engine_app.rs`, `engine_checks.rs` (new) | the tests over the pipe, in files of their own so that they meet no other session's | both |
| `docs/phase5/app-engine.md` (new) | what was built and measured | both |

---

# Pull request 2a: the connection

### Task 1: `core`: the version, the messages, the progress of a whole disc

**Files:** Modify `crates/core/src/{lib,ipc}.rs`. Create `crates/core/src/progress.rs`. Modify the uses of `env!("CARGO_PKG_VERSION")`: `crates/clients/src/transport.rs`, `crates/engine/src/{owner,steps}.rs`, `crates/engine/src/owner/tests.rs`, `crates/dev/src/cmd/decide.rs`, `crates/fake-tools/tests/{whole_job,engine_file_phase}.rs`; and the places that build a `Snapshot`, `JobSummary`, `Progress` or `Request::Shutdown`. Tests that pin today's texts and move with this task: `ipc.rs` (the snapshot's keys and the end of a job's summary, near 924 to 1019; `Request::Shutdown` at 832), `crates/fake-tools/tests/ctl_engine.rs` (the five keys, near 70).

**Interfaces:**
- Consumes: `JobRecord`, `Plan::wanted_titles`, `PlannedTitle.size`, `TitleRecord.rip_index`.
- Produces:

```rust
// lib.rs
/// The one version of the engine, lazymkvctl and the app.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
// ipc.rs
#[derive(Default)] pub struct EngineInfo { pub version: String, pub started_unix: u64 }
#[derive(Default)] pub enum DriveState { #[default] Empty, Reading, Disc }    // "empty", "reading", "disc"
pub struct DriveSummary { pub drive: String, pub name: Option<String>, pub state: DriveState, pub label: Option<String> }
pub struct Overview { pub settings: Settings, pub problems: Vec<SettingsProblem>, pub secrets: BTreeMap<String, SecretState>,
                      pub selftest: SelfTest, #[serde(default)] pub engine: EngineInfo, #[serde(default)] pub drives: Vec<DriveSummary> }
pub struct Snapshot { pub jobs: Vec<JobSummary>, #[serde(flatten)] pub overview: Overview }
#[derive(Default)] pub enum StopReason { #[default] Stop, Restart, Update }   // "stop", "restart", "update"
pub struct Stopping { pub reason: StopReason }
pub enum ClientKind { App, #[serde(other)] Other }
pub struct StartRefused { pub time: u64, pub version: String, pub message: String }
pub const START_REFUSED_FILE: &str = "start-refused.json";
/// `engine.version` of a `snapshot` or `overview` payload, read before anything else of it.
pub fn engine_version(payload: &Value) -> Option<&str>;
// Push gains Overview(Overview), Notice(Notification), Stopping(Stopping): "overview", "notice", "stopping"
// Request gains Hello { client: ClientKind, version: String }; Shutdown { force: bool, reason: StopReason }
// JobSummary gains, last, filed_unix: Option<u64>
// Progress gains, after fraction, #[serde(default, skip_serializing_if = "Option::is_none")] overall: Option<f64>
// progress.rs
pub fn overall(record: &JobRecord, step: &str, title: Option<&str>, fraction: f64) -> Option<f64>;
```

- [ ] **Step 1: Write the failing tests** in `ipc.rs`

```rust
#[test]
fn the_overview_is_the_snapshot_without_its_jobs() {
    let snapshot = Snapshot { jobs: vec![], overview: overview() };            // overview(): a test helper, two drives
    let mut whole = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(serde_json::from_value::<Snapshot>(whole.clone()).unwrap(), snapshot);
    assert_eq!(whole.as_object_mut().unwrap().remove("jobs"), Some(json!([])));
    assert_eq!(whole, serde_json::to_value(overview()).unwrap());
}

#[test]
fn the_snapshot_keeps_its_keys_in_order() {
    let line = push_line(&Push::Snapshot(Snapshot { jobs: vec![], overview: overview() }), None);
    let at = |key: &str| line.find(&format!("\"{key}\":")).unwrap_or_else(|| panic!("{key}"));
    let keys = ["jobs", "settings", "problems", "secrets", "selftest", "engine", "drives"];
    assert!(keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])));
}

#[test]
fn a_snapshot_of_an_older_engine_reads_with_no_version() {
    let mut old = serde_json::to_value(Snapshot { jobs: vec![], overview: overview() }).unwrap();
    for key in ["engine", "drives"] { old.as_object_mut().unwrap().remove(key); }
    let read: Snapshot = serde_json::from_value(old).unwrap();
    assert_eq!((read.overview.engine, read.overview.drives), (EngineInfo::default(), vec![]));
}

#[test]
fn the_version_of_a_newer_engine_is_read_although_its_settings_are_not() {
    let mut new = serde_json::to_value(Snapshot { jobs: vec![], overview: overview() }).unwrap();
    new["settings"]["a_key_of_tomorrow"] = json!(1);
    new["engine"]["version"] = json!("9.0.0");
    assert!(serde_json::from_value::<Snapshot>(new.clone()).is_err());        // `Settings` refuses unknown keys, as today
    assert_eq!(engine_version(&new), Some("9.0.0"));
    assert_eq!(engine_version(&json!({"jobs": []})), None);
}

#[test]
fn hello_and_the_reason_of_a_stop_are_read() {
    let read = |line: &str| parse_request(line).unwrap().1;                    // as the tests beside it take the request
    assert_eq!(read(r#"{"v":1,"type":"hello","id":1,"payload":{"client":"app","version":"0.1.0"}}"#),
        Request::Hello { client: ClientKind::App, version: "0.1.0".into() });
    assert_eq!(read(r#"{"v":1,"type":"hello","id":1,"payload":{"client":"else","version":""}}"#),
        Request::Hello { client: ClientKind::Other, version: "".into() });
    assert_eq!(read(r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false}}"#),
        Request::Shutdown { force: false, reason: StopReason::Stop });
    assert_eq!(read(r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false,"reason":"update"}}"#),
        Request::Shutdown { force: false, reason: StopReason::Update });
    // An unknown reason is an error, as an unknown value is everywhere else.
    assert!(parse_request(r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false,"reason":"lunch"}}"#).is_err());
}

#[test]
fn a_filed_job_says_when() { /* job_summary of a record with filed_unix Some(7): Some(7); its key is there as null for None */ }
```

  and in `progress.rs`, over a record whose plan wants titles of 60, 30 and 10 bytes and does not want one of 500:

```rust
#[test]
fn the_whole_disc_counts_bytes_of_the_wanted_titles() {
    assert_eq!(overall(&none_ripped(), "RipTitle", Some("t00"), 0.5), Some(0.30));
    assert_eq!(overall(&first_ripped(), "RipTitle", Some("t01"), 0.5), Some(0.75));
    assert_eq!(overall(&all_ripped(), "RipTitle", Some("t02"), 1.0), Some(1.0));
}

#[test]
fn a_title_ripped_again_counts_once() {
    assert_eq!(overall(&all_ripped(), "RipTitle", Some("t00"), 0.0), Some(0.40));
}

#[test]
fn a_copy_is_its_own_share_and_other_steps_have_none() {
    assert_eq!(overall(&none_ripped(), "CopyDisc", None, 0.25), Some(0.25));
    assert_eq!(overall(&first_ripped(), "Remux", Some("t00"), 0.5), None);
    assert_eq!(overall(&one_size_unknown(), "RipTitle", Some("t00"), 0.5), None);
    assert_eq!(overall(&no_plan(), "RipTitle", Some("t00"), 0.5), None);
    assert_eq!(overall(&none_ripped(), "RipTitle", Some("t99"), 0.5), None);   // not a wanted title
}
```

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-core ipc:: progress::` (two runs). Expected: does not compile, `Overview` not found.
- [ ] **Step 3: Implement.** `Overview` gets no `deny_unknown_fields`. Replace every `env!("CARGO_PKG_VERSION")` outside `lib.rs` by `lazymkv_core::VERSION`; `grep -rn CARGO_PKG_VERSION crates` then finds `lib.rs` and the app's own workspace only. `crates/ui` takes the constant in pull request 3.
- [ ] **Step 4: Run** `-p lazymkv-core` and `-p fake-tools --test ctl_engine`, then `CARGO check --locked --offline -p lazymkv-engine -p lazymkv-ctl -p lazymkv-dev --tests`. Expected: passes; the owner builds the overview with `EngineInfo::default()` and no drives until Task 2.
- [ ] **Step 5: Commit** `feat: the messages the desktop app needs, one version, the progress of a whole disc`.

### Task 2: `platform`, engine: the overview and the drives

**Files:** Modify `crates/platform/src/{lib,fakes}.rs`, `src/win/host.rs`; `crates/engine/src/{owner,arrival,selftest,testkit}.rs`, `crates/fake-tools/tests/common/mod.rs`. Create `crates/fake-tools/tests/engine_app.rs`.

**Interfaces:**
- Consumes: Task 1.
- Produces:

```rust
// platform: trait Host
/// The IDs of the optical drives, with a disc or without (`drive_id`'s form), sorted.
fn optical_drives(&self) -> Vec<String> { Vec::new() }
// FakeHost
pub fn set_optical_drives(&self, drives: &[&str]);
// engine, owner.rs
const OVERVIEW_EVERY: Duration = Duration::from_secs(1);
const OPTICAL_EVERY: Duration = Duration::from_secs(2);
enum Msg { /* … */ Optical(Vec<String>) }
struct Drive { /* … */ state: DriveState, label: Option<String> }
fn spawn_drive_thread(drives: Box<dyn DriveWatcher>, host: Arc<dyn Host>, sender: Sender<Msg>, stop: Arc<AtomicBool>) -> JoinHandle<()>;
// arrival.rs: `Msg::Arrival(Result<Arrival, ArrivalFailure>)`
pub(crate) struct ArrivalFailure { pub drive: String, pub number: u64, pub sentence: String }
impl Owner { fn overview(&self) -> Overview; fn mark_overview(&mut self); fn next_due(&self) -> Option<Instant>; fn on_due(&mut self, now: Instant); }
// selftest.rs, MakeMkv
pub(crate) fn drives_listed(&self, drives: &[Vec<String>]);                   // `summary.drives`: each DRV line's fields
pub(crate) fn drive_name(&self, drive: &str) -> Option<String>;
fn shown_name(field: &str) -> Option<String>;
// fake-tools/tests/common: Client
pub fn next_overview(&mut self) -> Value;                                      // the payload of the next `overview` push
pub fn next_overview_within(&mut self, wait: Duration) -> Option<Value>;       // None when none came
pub fn until_overview(&mut self, done: impl Fn(&Value) -> bool) -> Value;
```

- [ ] **Step 1: Let today's tests step over the new pushes.** `Client::line` in `common/mod.rs`, which all its other readers use, keeps each `overview`, `notice` and `stopping` in a queue of its own and reads on; `next_overview` (and later `next_notice`, `next_stopping`) reads that queue. So the tests that expect the end of the connection (`assert_eq!(c.line(), None)`, eight in `engine_ipc.rs`) stay true. The client in `crates/engine/src/owner/tests.rs` gets the same. `lazymkvctl watch` prints the new lines; its tests in `ctl_engine.rs` and `engine_command.rs` compare only the kinds they name.
- [ ] **Step 2: Write the failing tests** in `engine_app.rs`

```rust
#[test]
fn a_client_hears_of_a_changed_setting_without_connecting_again() {
    let h = scripted(vec![]);
    let (mut a, mut b) = (Client::open(&h), Client::open(&h));
    a.snapshot(); b.snapshot();
    a.ok("settings_set", json!({"changes": {"minlength_s": 200}}));
    assert_eq!(b.next_overview()["settings"]["minlength_s"], json!(200));
    assert!(b.next_overview_within(Duration::from_millis(1500)).is_none());    // one change, one push
}

#[test]
fn many_changes_give_few_overviews_and_the_last_one_is_right() {
    // 20 settings_set of minlength_s 201..=220 in a row; read overviews until one shows 220.
    // Asserted: their number is at most 2 + the whole seconds that passed, and none comes after it.
}

#[test]
fn a_state_that_comes_back_is_sent_again() {
    // with set_optical_drives: a client sees ["tok0"] in an overview and leaves; with no client it becomes ["tok0", "tok1"];
    // a new client's snapshot has both; back to ["tok0"]: this client gets an overview with one
}

#[test]
fn a_new_client_does_not_swallow_what_the_others_are_owed() {
    // client a; two settings_set within a second, so the second is still due; client b connects at once: a gets the second value too
}

#[test]
fn overviews_come_through_a_stream_of_progress() { /* a step that reports every 10 ms for 3 s; a setting changes: its overview comes within 2 s */ }

#[test]
fn setting_the_same_value_sends_nothing() { /* settings_set to today's value: no overview within 1.5 s */ }

#[test]
fn a_stored_and_a_removed_secret_are_seen() { /* secret_set tmdb_token: secrets.tmdb_token.set true; secret_unset: false; the value is in neither line */ }

#[test]
fn a_finished_selftest_is_in_the_overview() { /* run_selftest by client a: client b's next overview holds its checks */ }

#[test]
fn a_drive_goes_from_empty_to_reading_to_disc() {
    let h = scripted(vec![]);
    h.host().set_optical_drives(&["tok0", "tok1"]);
    let mut c = Client::open(&h);
    c.snapshot();
    c.until_overview(|o| drives(o) == ["tok0 empty", "tok1 empty"]);          // drives(): "<drive> <state>[ <label>]"
    h.insert("tok0", DISC_A);
    c.until_overview(|o| drives(o)[0].starts_with("tok0 disc"));
    h.remove("tok0");
    c.until_overview(|o| drives(o) == ["tok0 empty", "tok1 empty"]);
}

#[test]
fn a_disc_that_cannot_be_read_is_a_disc_without_a_label() { /* insert_root of an empty folder: "tok0 disc" */ }
```

  In `owner/tests.rs`, where the walk can be held: `a_disc_being_walked_is_reading`, `the_walk_that_settings_set_starts_leaves_the_drive_at_disc`, and `a_late_failure_of_a_disc_that_is_gone_changes_nothing` (pulled out during the walk: `empty` stays; replaced: `reading` stays; the failure's log line and message come as today). In `selftest.rs`:

```rust
#[test]
fn a_drives_name_is_shown_without_its_serial_number() {
    assert_eq!(shown_name("BD-RE EXAMPLE BD-RE XY40N 1.03 K9AB12C3456"), Some("BD-RE EXAMPLE BD-RE XY40N 1.03".into()));
    assert_eq!(shown_name("BD-RE EXAMPLE XY40N"), Some("BD-RE EXAMPLE XY40N".into()));   // no serial number
    assert_eq!(shown_name(""), None);
}
```

- [ ] **Step 3: Run** `CARGO test --locked --offline -p fake-tools --test engine_app`. Expected: the first test ends with "no line from the engine within 20 s".
- [ ] **Step 4: Implement.** `overview` is what `snapshot` builds today without the jobs, plus `EngineInfo { VERSION, started_unix }` (taken once in `start` from `Host::now_unix`) and the drives: every ID of the last `Msg::Optical` and every drive with a root, sorted. `mark_overview` is called at the end of a successful `settings_set`, `secret_set`, `secret_unset`; in `on_checked` after a self-test; in `on_arrived`, `on_arrival`, `on_removed` and for `Msg::Optical`. The owner keeps when the last overview was sent and its line. Due is one second after the last one, at once if that is past. The loop's `recv` becomes `recv_timeout` until `next_due`; `on_due` runs after a time-out and after every message whose end is past the due time, so neither waits for a quiet moment. `next_due` is None while the engine stops (`quiet` or `stopping`), so the loop never spins, and its overview half is None without a client; a mark made then is dropped. `on_connect` sends an overview that is still due to the clients already there, then builds the snapshot and keeps its overview as the last line. `on_arrival` changes a drive's state only if the walk's number is still the drive's, on success and on failure. `Msg::Optical` comes from the drive thread, which asks `optical_drives` every `OPTICAL_EVERY` and sends the list when it differs from the last one (the first one always). A drive name's last word is the serial number if it has 6 or more characters, only letters and digits, and a digit among them. `drives_listed` is called wherever `MakeMkv::observe` is.
- [ ] **Step 5: `WinHost::optical_drives`** with `GetLogicalDrives` and `GetDriveTypeW`, as `win/drives.rs::scan` asks. CI test `the_optical_drives_are_a_list_without_a_disc_too`: the call returns, sorted, each entry a letter and a colon (GitHub's machine may have none).
- [ ] **Step 6: Run** `engine_app`, `engine_ipc`, `ctl_engine`, `engine_command`, `-p lazymkv-engine --lib`, `-p lazymkv-platform --lib --features fakes`. Expected: all pass.
- [ ] **Step 7: Commit** `feat: a connected client hears of changed settings, secrets, checks and drives`.

### Task 3: engine: messages, progress, the last word before a stop

**Files:** Modify `crates/core/src/settings.rs`, `crates/engine/src/{owner,notify,selftest,testkit}.rs`, `crates/ctl/src/engine_cmds.rs`, `crates/fake-tools/tests/{engine_app,common/mod}.rs`.

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces:

```rust
// settings.rs: Settings gains `pub messages: Messages`, after today's last key
pub struct Messages { pub windows: bool, pub home_assistant: bool, pub webhook: bool }   // each default true, deny_unknown_fields
impl Messages { pub fn allows(&self, secret: &str) -> bool; }       // "ha_webhook_url", "webhook_url"; true for any other name
// notify.rs
pub trait NotifySink: Send { fn deliver(&mut self, notification: &Notification, messages: &Messages) -> Result<(), String>; /* … */ }
// lazymkvctl
// stop [--force] [--for restart|update]
```

- [ ] **Step 1: Write the failing tests**

```rust
// settings.rs
#[test]
fn every_channel_is_on_until_it_is_switched_off() {
    assert_eq!(serde_json::to_value(Settings::default()).unwrap()["messages"],
        json!({"windows": true, "home_assistant": true, "webhook": true}));
    let read: Settings = serde_json::from_value(json!({"messages": {"webhook": false}})).unwrap();
    assert_eq!((read.messages.home_assistant, read.messages.webhook), (true, false));
    assert!(serde_json::from_value::<Settings>(json!({"messages": {"pager": true}})).is_err());
}
// notify.rs
#[test]
fn a_channel_that_is_off_is_not_called_and_keeps_its_address() {
    // both URLs stored; home_assistant off: one request, to HOOK; both off: none, and Ok
}
// engine_app.rs
#[test]
fn a_notice_is_the_object_the_webhooks_get() {
    // use_webhook_sink, both URLs answered; a disc to `filed`: each `notice` equals the body of the recorded request,
    // in the same order; with every channel off the notices still come and no request is made
}
#[test]
fn switching_a_channel_off_counts_for_the_next_message() { /* settings_set {"messages": {"home_assistant": false}} between two discs */ }
#[test]
fn the_progress_of_a_rip_says_how_much_of_the_disc_is_done() {
    // the two-title scenario: a RipTitle progress of the second title has overall > fraction × its part; a Remux has no key "overall"
}
#[test]
fn a_stop_says_why() {
    // shutdown {"force": false, "reason": "update"}: the ok, then `stopping` {"reason":"update"}, then the end of the connection;
    // without a reason, with force while a step runs, and through shutdown_handle(): "stop"; exactly one each time
}
// ctl
// ("stop", "--for", "update") -> shutdown {"force": false, "reason": "update"}; "--for lunch" and "--for" alone: exit 2 with the synopsis;
// ("stop") and ("stop", "--force") send {"force": …} and nothing else, as today's table test pins it
```

- [ ] **Step 2: Run and see them fail**, `-p lazymkv-core settings::`, `-p lazymkv-engine --lib notify::`, `--test engine_app`, `-p lazymkv-ctl --lib`.
- [ ] **Step 3: Implement.** The pinned text of the default settings gets the new object at its end. `Owner::send` pushes `notice` first, then hands the notification on. `spawn_notifier` reads `store.settings().0.messages` for each notification. The webhook rows of the self-test pass while their channel is off, with the detail `switched off; it sends nothing`, and ask nobody. `on_progress` calls `core::progress::overall` with the job's record. `say_stopping_and_close(reason)` sends once, from `close_and_stop` and `shut_down`, before the clients are closed; `Quiet` carries the reason of a forced stop.
- [ ] **Step 4: Run, all pass.** **Step 5: Commit** `feat: notices, a switch for each message channel, whole-disc progress and a reason for a stop`.

### Task 4: `platform`: starting the app

**Files:** Modify `crates/platform/src/{lib,fakes,tasks}.rs`, `src/win/{mod,instance}.rs`. Create `crates/platform/src/win/app.rs`.

**Interfaces:**
- Consumes: `security::{AppNames, child_environment}`, `win::instance::app_runs`, `tasks::refuse_changeable`.
- Produces:

```rust
// lib.rs
/// The desktop app as the engine sees it (the design, 7.1).
pub trait AppProgram: Send + Sync {
    /// Whether an app runs in this session.
    fn runs(&self) -> bool;
    /// Starts it with raised rights and only its icon. Ok says that it was started, not that it came up.
    fn start(&self) -> Result<(), String>;
}
pub const APP_PROGRAM: &str = "lazymkv.exe";
pub const QUIET_APP: [&str; 2] = ["--elevated", "--quiet"];
// win/app.rs
pub struct DesktopApp { /* program, arguments, names, host */ }
impl DesktopApp { pub fn new(program: PathBuf, arguments: &[&str], names: AppNames, host: Arc<dyn Host>) -> DesktopApp; }
// fakes.rs; clones share one state
pub struct FakeApp;
impl FakeApp { pub fn new() -> FakeApp; pub fn set_runs(&self, runs: bool); pub fn starts(&self) -> usize;
               pub fn fail_start(&self, text: Option<&str>); pub fn comes_up(&self, comes: bool); }  // whether a start makes it run; it does unless told otherwise
```

- [ ] **Step 1: Write the failing tests** in `win/app.rs` (they run in CI only). The stand-in is a copy of the test program in a scratch folder, started with the arguments that select one `#[ignore]` test, as `win/console.rs` and `win/instance.rs` do it.

```rust
#[test]
fn the_app_starts_at_normal_priority_with_a_clean_environment() {
    // this process is put below normal first; the stand-in writes its priority class, the names of its variables and
    // its current folder into a file: NORMAL_PRIORITY_CLASS, only names of CHILD_ENV_NAMES, the program's own folder
}
#[test]
fn the_app_outlives_the_program_that_started_it() {
    // a second stand-in calls DesktopApp::start and ends; the first one still writes a line afterwards
}
#[test]
fn a_program_that_others_can_change_is_not_started() { /* FakeHost with user_writable: Err names the folder, and nothing ran */ }
#[test]
fn a_running_app_is_seen_by_its_mutex() { /* AppNames of a test's own: false; AppInstance::take: true; dropped: false */ }
#[test]
fn a_task_can_start_again_while_the_app_its_program_started_still_runs() {
    // a task of the test's own (`Trial`, with IgnoreNew): its program starts a stand-in that sleeps, writes a line, ends.
    // The task is run twice; the second line must come within 20 s while the first sleeper still runs.
}
```

- [ ] **Step 2: See them fail to compile** on the Mac (`DesktopApp` not found): `CARGO check --locked --offline -p lazymkv-platform --tests --features fakes --target x86_64-pc-windows-msvc`. The rest runs as `CARGO test --locked --offline -p lazymkv-platform --lib --features fakes`.
- [ ] **Step 3: Implement.** `CreateProcessW` with `NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW` and no inherited handles (std's `Command` always hands them on), so the app gets no streams; the environment is `child_environment(vars_os(), &[])`, the current folder the program's. `refuse_changeable` runs before each start; the end of its texts ("so no task is made for it") moves to the callers that make tasks, and here it is "so the desktop app is not started". `app_runs` becomes `pub(crate)`.
- [ ] **Step 4: Push, read CI.** If the last test fails, Task Scheduler takes the app for a part of the engine's task. Then add `CREATE_BREAKAWAY_FROM_JOB`. If Windows refuses that flag, stop and ask: the way out is to start the app through its own task `lazymkv\app`, which needs a quiet form of that task.
- [ ] **Step 5: Commit** `feat: the engine's way to start the desktop app`.

### Task 5: engine: `hello`, `ui_quit` and keeping the app running

**Files:** Create `crates/engine/src/app_run.rs`. Modify `crates/engine/src/{lib,owner,native,ipc_server,testkit}.rs`, `crates/fake-tools/tests/{engine_app,engine_ipc}.rs` (`ui_quit_is_refused_naming_phase_5` pins the text that changes here).

**Interfaces:**
- Consumes: Task 4's `AppProgram`; Task 1's `Request::Hello`; `Msg::Gone { client }`; Task 2's `next_due`, `on_due`.
- Produces:

```rust
// app_run.rs, no I/O and no clock of its own
pub struct AppTimes { pub look: Duration, pub again: Duration, pub window: Duration, pub most: usize }   // default: 10 s, 2 s, 600 s, 3
pub(crate) enum AppStep { Start, GiveUp }
pub(crate) struct AppKeeper;
impl AppKeeper {
    pub(crate) fn new(times: AppTimes, now: Instant) -> AppKeeper;            // first look: now
    pub(crate) fn due(&self) -> Option<Instant>;                              // the next look; None while an app is connected or none is wanted
    pub(crate) fn look(&mut self, runs: bool, now: Instant) -> Option<AppStep>;
    pub(crate) fn hello(&mut self, client: u64);
    pub(crate) fn quit(&mut self);
    pub(crate) fn gone(&mut self, client: u64, now: Instant);
    pub(crate) fn is_app(&self, client: u64) -> bool;
}
// owner.rs: Services gains
pub app: Option<(Arc<dyn AppProgram>, AppTimes)>,
// native.rs: NativeOptions gains `pub app: Option<Arc<dyn AppProgram>>`; BinaryPaths gains `app`
// testkit.rs: from the next restart on
pub fn use_app(&self, times: AppTimes) -> FakeApp;
// ipc_server.rs: UI_QUIT_REFUSED becomes "ui_quit is for the desktop app, after its hello"
```

- [ ] **Step 1: Write the failing tests** of the keeper (`at(s)` is an `Instant` s seconds after the start)

```rust
#[test]
fn an_app_is_started_when_none_runs() {
    let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
    assert_eq!(keeper.due(), Some(at(0)));
    assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
    keeper.hello(4);
    assert_eq!(keeper.due(), None);
    assert!(keeper.is_app(4) && !keeper.is_app(5));
}

#[test]
fn a_running_app_gets_ten_seconds_and_never_a_second_one_beside_it() {
    let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
    assert_eq!(keeper.look(true, at(0)), None);
    assert_eq!(keeper.due(), Some(at(10)));
    assert_eq!(keeper.look(true, at(10)), None);                              // still no hello: look again, start nothing
    assert_eq!(keeper.look(false, at(20)), Some(AppStep::Start));             // the old one ended meanwhile
}

#[test]
fn an_app_that_crashes_is_started_three_more_times_and_then_no_more() {
    let mut keeper = started_and_connected();                                 // first start at 0, client 1
    for (turn, client) in [(1, 1), (2, 2), (3, 3)] {
        keeper.gone(client, at(turn * 10));
        assert_eq!(keeper.due(), Some(at(turn * 10 + 2)));
        assert_eq!(keeper.look(false, at(turn * 10 + 2)), Some(AppStep::Start));
        keeper.hello(client + 1);
    }
    keeper.gone(4, at(40));
    assert_eq!(keeper.look(false, at(42)), Some(AppStep::GiveUp));
    assert_eq!(keeper.due(), None);
}

#[test]
fn a_crash_after_ten_quiet_minutes_counts_anew() { /* three restarts at 10, 20, 30; gone at 700: Start */ }

#[test]
fn an_app_that_dies_before_its_hello_counts_as_a_crash() { /* look(false, 0) Start; due at 10; look(false, 10): Start, 1 of 3 */ }

#[test]
fn a_closed_icon_stays_closed_until_the_user_opens_the_app() {
    let mut keeper = started_and_connected();
    keeper.quit();
    keeper.gone(1, at(5));
    assert_eq!(keeper.due(), None);
    keeper.hello(7);                                                          // opened from the Start menu
    keeper.gone(7, at(50));
    assert_eq!(keeper.due(), Some(at(52)));
}

#[test]
fn another_clients_end_means_nothing() { /* gone(9): due stays None */ }
```

  and over the pipe in `engine_app.rs`, with `look` 200 ms and `again` 50 ms:

```rust
#[test]
fn hello_is_answered_with_the_engines_version_and_start() {
    // ok("hello", {"client":"app","version":"0.0.0"}) == {"version": VERSION, "started_unix": the snapshot's engine.started_unix}
}
#[test]
fn only_the_app_may_close_the_icon() {
    // err("ui_quit") of a client without hello, and of one that said "else": UI_QUIT_REFUSED; after hello as "app": ok
}
#[test]
fn the_engine_starts_the_app_and_starts_it_again_after_a_crash() {
    // use_app, restart: starts() == 1; a client says hello and is dropped with set_runs(false): starts() == 2
}
#[test]
fn a_start_that_fails_is_one_line_in_the_log_for_each_try_and_no_disc_waits() { /* fail_start; a disc still files; four tries, then the line that ends with "no more tries until the engine's next start" */ }
#[test]
fn an_engine_without_an_app_program_starts_nothing() { /* today's harness: no line about the app in engine_log() */ }
#[test]
fn a_stopping_engine_starts_nothing() { /* shutdown while a restart of the app is due: starts() stays */ }
```

- [ ] **Step 2: Run and see them fail.** `CARGO test --locked --offline -p lazymkv-engine --lib app_run`, `--test engine_app`.
- [ ] **Step 3: Implement.** The owner asks `runs()` only when a look is due. `start()` runs on a thread of its own, which writes the result to `engine.log` itself. Lines in `engine.log`: `the desktop app was started`, `the desktop app could not be started: <error>`, `the desktop app said hello (<version>)`, `the desktop app was closed by the user`, `the desktop app did not stay open; no more tries until the engine's next start`. A `hello` of `Other` is answered and changes nothing.
- [ ] **Step 4: `native.rs`.** With `--no-window`, and unless a test gives its own, `DesktopApp::new(paths.app, &QUIET_APP, AppNames::release(), host)`. If the file is not there: None, and the line `the desktop app is not beside the engine`. Without `--no-window`: None (question 3). CI tests: `a_background_engine_starts_the_app_beside_it` over the native harness with a fake, `an_engine_with_a_window_starts_none`, and `binary_paths_gives_the_siblings_and_the_two_folders` with `lazymkv.exe`.
- [ ] **Step 5: Run, push, read CI.** **Step 6: Commit** `feat: the engine starts the desktop app and keeps it running`.

### Task 6: the reason of a refused start

**Files:** Modify `crates/engine/src/native.rs`, `crates/platform/src/lib.rs`, `src/win/client.rs` (`PipeConnector`), `crates/ctl/src/engine_cmds.rs`.

**Interfaces:**
- Consumes: `StartRefused`, `START_REFUSED_FILE`, `VERSION`.
- Produces: `<data folder>/start-refused.json`; `trait IpcConnector { /* … */ fn last_refusal(&self) -> Option<StartRefused> { None } }`, which `PipeConnector` answers from `win::program_data()`. So `lazymkvctl` and later the app ask the same place, and `Env`, which about 15 tests build, stays as it is. An engine started with `--data` writes into that folder, where neither looks.

- [ ] **Step 1: Write the failing tests.** In `native.rs` (CI): `a_start_refused_after_the_folder_was_checked_leaves_its_reason` (the pipe's name is taken: the file holds the version and the text that `run` returned); `a_start_leaves_no_old_reason` (the file is there before, gone after a start); `a_second_engine_writes_no_reason`; `a_folder_that_others_can_change_gets_no_file`; `an_engine_that_ran_and_stopped_badly_leaves_no_reason`. In `ctl`, on every system:

```rust
#[test]
fn a_command_without_an_engine_says_why_the_last_start_was_refused() {
    // a connector of the test's own: connect gives NotRunning, last_refusal gives {"time":1767225600,"version":"0.1.0","message":"the drive watcher could not start"}
    // stderr is NOT_RUNNING, then "The last start was refused (2026-01-01 00:00 UTC, lazymkv 0.1.0): the drive watcher could not start"
    // exit code 4 as today; None: only NOT_RUNNING. In CI: PipeConnector gives None for no file and for one that is not JSON
}
```

- [ ] **Step 2: Run, see them fail.** **Step 3: Implement.** `run` is cut in two after `protect_data_folder`, and again where `start` has returned. Only an `Err` between the two cuts writes the file (to a temporary name, then renamed) and is returned as before; what goes wrong later, such as a stop that was not clean, writes none. An error of writing is ignored, since the start has already failed. A successful `start` removes the file.
- [ ] **Step 4: Run, push, read CI. Commit** `feat: a refused start leaves its reason in a file`.

### Task 7: 2a's documents, review, ready

- [ ] **Step 1: Notes** `docs/phase5/app-engine.md`: what was built, the rulings EP-R and EP-E, what CI measured, what pull request 3 takes (the list at this plan's end).
- [ ] **Step 2: The spec** (`2026-10-04-lazymkv-design.md`): 4.1 (the limit on restarts, `ui_quit`), 4.3 (drives without a disc; `AppProgram`), 4.5 (the new messages, `hello`, `ui_quit`, the reason of a stop), 12 (Windows messages as a channel), 14 (`messages`). The phase 2 design's part on `ui_quit` gets a pointer. The design's part 19: what is now verified, and EP-R9 as a correction of 7.1. `docs/phase5/app-shell.md`: its four points for this pull request are done.
- [ ] **Step 3: A review of the whole branch** by a fresh Opus reviewer with this plan and the design. Fix what is real.
- [ ] **Step 4:** Commit, push, CI green on three systems, then ask the owner to mark the pull request ready and to merge it.

---

# Pull request 2b: the checks

Starts from main after 2a is merged, on a branch of its own.

**Corrections of 2026-12-28, evening.** main got the problem report (#109), the questions on what to keep (#117) and the check of episode numbers (#119) after this plan was written. The tasks below were compared with the code by reading. Where a task says something else, this list holds.

- **Task 8.** `ipc.rs` pins `"payload":{"checks":[]}` for `selftest_result`: it gets `"finished_unix":null`. A test in `selftest.rs` builds a whole `SelfTestCheck` and needs the four new fields.
- **Task 9.** EP-R27 is on main already, as KP3-E10: `tuning_root_check` passes with `not set, and not needed: no tuning evidence is kept`. The function, its text and its tests stay; it only gets its word, `NotSet`. `root_check` still fails an unset folder, and `an_unset_root_fails_its_check` stays.
- `root_check`, `tv_root_check` and `tuning_root_check` all take the shares, so all three change. They share the map `down`, which keeps the text of a share that did not answer; it keeps the `NoReach` too, else the second folder of that share has no word.
- `SwitchedOff` is set in `selftest()`, where a webhook that is off gets its row, and `ModeOff` in `selftest_menu.rs`, where the four rows are written anew.
- The program that keeps MakeMKV busy is named in the private `struct Busy` of `crates/tools/src/makemkv.rs`. That file and `-p lazymkv-tools` belong to the task.
- **Task 10.** `last_four` in `selftest_menu.rs` takes the last four rows; with `start_at_sign_in` last it has to pick them by name. The drive row takes its letters from the listing that `makemkv_check` runs, not from the names that `MakeMkv` keeps: a job's listing feeds those too. `native.rs` builds the real `Autostart` (`SchTasks`) as `crates/ui/src/start.rs` does, and the harness sets its fake to `Ready`.
- **Task 11.** A test in `engine_cmds.rs` pins `selftest x` as a wrong argument; now the engine refuses an unknown row. The call in `selftest_menu.rs` changes too.
- **Task 12.** Two tests in `engine_cmds.rs` pin the usage line of `secret`, and `ENGINE_COMMANDS` has a fixed length.
- **Task 14** is skipped while PU-3 is not on main.
- **Task 15, step 5.** The merged build has the questions on what to keep: after the installation no new disc starts until `lazymkvctl keep ask` is answered, and tuning evidence is off unless it is turned on. The question to the owner says so in place of "It changes no setting", and asks for a copy of `settings.json` first.

### Task 8: `core`: a word and a sentence for every result

**Files:** Create `crates/core/src/check_text.rs`. Modify `crates/core/src/{lib,ipc}.rs`, and every place that builds a `SelfTestCheck` (`crates/engine/src/{selftest,selftest_menu}.rs`).

**Interfaces:**
- Produces:

```rust
pub enum CheckCode { Ok, NotChecked, Cancelled, NotFound, NotRun, BelowMinimum, MakemkvOpen, MakemkvBusy, LicenceRefused, NotSet,
    SwitchedOff, ModeOff, Missing, NotAPath, NoAnswer, AsksLogin, LoginRefused, OtherLogin, SessionLogin, NoAccess, NoWrite, LittleRoom, InsideLazymkv,
    Overlaps, KeyRefused, ShortKey, NotAnAddress, NoDrive, DriveUnseen, NoTask, TaskOff, Failed, #[default] #[serde(other)] Other }
impl CheckCode { pub const ALL: [CheckCode; 33]; }
// SelfTestCheck gains, after `busy`:
#[serde(default)] pub code: CheckCode, pub host: Option<String>, pub minimum: Option<String>, pub free_bytes: Option<u64>
// SelfTest gains, after `checks`:
#[serde(default)] pub finished_unix: Option<u64>
pub const CHECK_ROWS: [&str; 18];                         // the self-test's rows in its order, `drive` after `makemkvcon`, `start_at_sign_in` last
pub const ROOM_FOR_A_DISC: u64 = 100_000_000_000;
pub fn check_text(check: &SelfTestCheck) -> String;
```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn every_word_has_a_sentence_in_every_row() {
    for row in CHECK_ROWS.into_iter().chain(["share:\\\\homeserver\\media", "folder"]) {
        for code in CheckCode::ALL {
            let text = check_text(&full(row, code));       // full(): host homeserver, version 1.17, minimum 2.0.0, 40 GB free, detail "engine text"
            assert!(text.ends_with(['.', '?']) || text == "engine text", "{row} {code:?}: {text}");
            assert!(!text.contains("None") && !text.contains("film"), "{row} {code:?}: {text}");
        }
    }
}
#[test]
fn the_sentences_are_the_designs() { /* one assertion for each line of the table below, letter for letter */ }
#[test]
fn a_word_of_a_newer_engine_shows_the_engines_own_text() {
    let read: SelfTestCheck = serde_json::from_value(json!({"name": "tmdb_token", "ok": false, "detail": "engine text", "path": null,
        "version": null, "found": null, "busy": false, "code": "moon_phase"})).unwrap();
    assert_eq!((read.code, check_text(&read)), (CheckCode::Other, "engine text".to_string()));
}
#[test]
fn a_check_of_an_older_engine_reads() { /* the object without the four new keys: Other, None, None, None */ }
```

- [ ] **Step 2: Run, see them fail** (`-p lazymkv-core check_text::`). **Step 3: Implement**, with exactly these texts. `{host}`, `{version}`, `{minimum}`, `{n}` come from the check. A pair of row and word that no line names gets `detail`.

| Row | Word | Sentence |
|---|---|---|
| any | `not_checked` | Not checked yet. |
| any | `cancelled` | The check was stopped. Choose Check again. *new* |
| `makemkvcon` | `ok` | Version {version} is installed. |
| | `not_found` | MakeMKV is not installed. Open its website, download it and install it. Then choose Check again. |
| | `below_minimum` | Version {version} is too old. lazymkv needs {minimum} or newer. Install the new one over it. |
| | `makemkv_open` | MakeMKV is open. Close its window, then choose Check again. |
| | `makemkv_busy` | Another program is using MakeMKV. Wait until it is done, then choose Check again. *new* |
| | `licence_refused` | MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. Then close MakeMKV. *new, until pull request 4* |
| | `not_run` | MakeMKV did not answer. Restart the PC, then choose Check again. *new* |
| `drive` | `ok` | One drive found. / {n} drives found. *the second is new* |
| | `no_drive` | No disc drive found. Plug it in, wait a moment, then choose Check again. |
| | `drive_unseen` | Windows sees the drive, but MakeMKV does not. Restart the PC, then choose Check again. *new* |
| `mkvmerge`, `ffprobe`, `ffmpeg` | `ok` | Ready. *new* |
| | `not_found`, `not_run`, `below_minimum` | A part of lazymkv is missing. Install lazymkv again. Your settings stay. |
| `java` | `ok` | Java {n} is installed. (`1.8.0_…` is 8, else the first number) |
| | `not_found` | Not installed. On some discs MakeMKV uses it to tell the real movie from copies made to mislead. |
| the four folders | `ok` | lazymkv can open this folder and save in it. *new* |
| | `not_set` | Choose a folder first. *new* / for `tv_root`: No folder for TV shows yet. A disc with episodes waits until there is one. *new* / for `tuning_root`, when it passes: Not needed. *new* |
| | `missing` | This folder does not exist. Choose another one, or make it first. |
| | `not_a_path` | This is not a full name of a folder. It starts with a drive letter or with two backslashes. *new* |
| | `no_answer` | The computer {host} does not answer. Is it switched on? / without a host: This drive is not there. Is it plugged in? *new* |
| | `asks_login` | This folder asks for a name and a password. |
| | `login_refused` | {host} did not accept this name and password. |
| | `other_login` | Windows is already connected to {host} under another name. Restart the PC, then enter the name and password here. |
| | `session_login` | lazymkv gets in now. To make sure it still does after a restart, enter the name and password you use for {host}. |
| | `no_access` | {host} knows this name, but does not let it open this folder. On that computer, let your account in. Then check again. *new* |
| | `no_write` | lazymkv can open this folder but can't save in it. On the computer that holds the folder, let your account change files there. Then check again. |
| | `little_room` | Only {n} GB are free. A 4K disc can need about 100 GB. |
| | `inside_lazymkv` | Please choose a folder outside lazymkv's own folder. |
| | `overlaps` | One of lazymkv's folders is inside another. The work in progress needs a folder of its own, beside the movies and not in them. *new* |
| `tmdb_token` | `ok` | TMDb accepts this key. *new* |
| | `not_set` | Paste your key here first. |
| | `short_key` | This is the short key. lazymkv needs the long one, called API Read Access Token. It is on the same page. |
| | `key_refused` | TMDb does not accept this key. Copy it again, the whole text. |
| | `no_answer` | TMDb does not answer. Is this PC online? |
| the two addresses | `ok` | {host} answers. *new* |
| | `not_set`, `switched_off` | It sends nothing: no address yet. *new* / Switched off. *new* |
| | `not_an_address` | This is not a web address. It starts with http:// or https://. |
| | `no_answer` | {host} does not answer at this address. |
| `share:…` | `ok` | {host} accepts this name and password. *new* |
| | `login_refused`, `other_login`, `no_answer` | as for a folder |
| `folder` (`make_folder`) | `ok` | The folder is there now. *new* |
| | `missing` | The folder above it does not exist either. Choose another one. *new* |
| | the others | as for a folder |
| the four of agent mode | `ok`, `mode_off` | Ready. *new* / Agent mode is off. *new* |
| `start_at_sign_in` | `ok` | lazymkv starts when you sign in. *new* |
| | `no_task` | Windows does not start lazymkv by itself. Install lazymkv again. Your settings stay. *new* |
| | `task_off` | The start at sign-in is switched off in Windows' Task Scheduler. Switch it on there. *new* |

- [ ] **Step 4: Run, all pass. Step 5: Commit** `feat: a word and a plain sentence for every result of a check`.

### Task 9: engine: each row says its word

**Files:** Modify `crates/platform/src/{lib,shares,bounded,fakes}.rs`, `crates/engine/src/{selftest,selftest_menu}.rs`.

**Interfaces:**
- Consumes: Task 8.
- Produces:

```rust
// platform
pub enum NoReach { NoAnswer, NoShare, AsksLogin, LoginRefused, OtherLogin, NoAccess }
trait ShareConnector { /* … */
    /// Why the last `reach` of the share holding `root` failed; None after one that got in, and for a connector that does not say.
    fn refusal(&self, _root: &str) -> Option<NoReach> { None } }
pub const SESSION_ACCESS: &str;                           // the text `access` gives today, now public
// FakeShares
pub fn refuse(&self, root: &str, why: NoReach);           // unreachable with this reason
// engine, selftest.rs
pub(crate) fn check(name: &str, code: CheckCode, detail: String) -> SelfTestCheck;     // `ok` follows from the word
pub(crate) fn check_passing(name: &str, code: CheckCode, detail: String) -> SelfTestCheck;   // `ok` whatever the word
```

- [ ] **Step 1: Write the failing tests.** In `shares.rs`, beside each test of an attempt's text, its word: no answer gives `NoAnswer`, but Windows' error 67 (nothing is shared under this name) `NoShare`; refused without a stored login, or with one that is not two lines, gives `AsksLogin`; a stored login refused, also from memory, `LoginRefused`; 1219 `OtherLogin`; refused again after the login was taken `NoAccess`; after success None. In `bounded.rs`: a call past its limit is `NoAnswer`, `refusal` never waits, and **each word of the inner connector comes through**: the engine's tests use `FakeShares` alone, so a missing pass-through shows nowhere else. In `selftest.rs` one table test over `root_check`, `token_check`, `webhook_check`, `version_check` and `makemkv_check`:

```rust
#[test]
fn a_root_says_why() {
    for (set, code, ok) in [
        (Case::Refused(NoReach::AsksLogin), CheckCode::AsksLogin, false), (Case::Refused(NoReach::LoginRefused), CheckCode::LoginRefused, false),
        (Case::Refused(NoReach::OtherLogin), CheckCode::OtherLogin, false), (Case::Refused(NoReach::NoAnswer), CheckCode::NoAnswer, false),
        (Case::Refused(NoReach::NoShare), CheckCode::Missing, false), (Case::Refused(NoReach::NoAccess), CheckCode::NoAccess, false),
        (Case::HangsAtTheWrite, CheckCode::NoAnswer, false),
        (Case::NoFolder, CheckCode::Missing, false), (Case::ReadOnly, CheckCode::NoWrite, false), (Case::Unset, CheckCode::NotSet, false),
        (Case::SessionOnly, CheckCode::SessionLogin, true), (Case::SessionWithStoredLogin, CheckCode::Ok, true),
        (Case::Free(40_000_000_000), CheckCode::LittleRoom, true), (Case::Free(400_000_000_000), CheckCode::Ok, true),
    ] { /* staging_root over FakeShares: code and ok; host is Some("homeserver") for \\homeserver\media, None for a drive letter */ }
}
#[test]
fn an_unset_tuning_root_is_a_problem_only_while_evidence_is_kept() { /* off: NotSet and ok; on: NotSet and not ok */ }
#[test]
fn only_the_work_folder_warns_of_little_room() { /* movies_root with 40 GB free: Ok, free_bytes Some(40_000_000_000) */ }
#[test]
fn makemkvs_window_is_told_from_the_engines_own_run() {
    // host().set_running: ["makemkv.exe"]: MakemkvOpen; ["makemkvcon64.exe"], started by somebody else: MakemkvBusy; both with
    // ok false, busy true, version and place as last seen. A makemkvcon that runs for a job: the last check's word and ok, busy true.
    // A job in AwaitingTool goes on in all three, as today
}
#[test]
fn every_row_of_a_selftest_has_a_word() { /* a whole self-test of the harness: no row is Other; first_selftest: all but makemkvcon are NotChecked */ }
```

  The tests that count rows or pin an unset root change with their task: `an_unset_root_fails_its_check` here (EP-R27), `a_start_lists_the_sixteen_checks_as_not_checked` in Task 10. Also: TMDb's 401 is `KeyRefused`, its 500 and no answer `NoAnswer`; a webhook's `host` is the address's host; the menu rows are `ModeOff` while the mode is off, else `Ok` or `Failed`.
- [ ] **Step 2: Run, see them fail. Step 3: Implement.** No `detail` changes but one: `lazymkvctl selftest` prints today's texts, and the tests that pin them stay. The one is an unset `tuning_root` while `keep_tuning_evidence` is off (EP-R27): it passes with `tuning_root is unset; no tuning evidence is kept`. `ok` is true for `Ok`, `SessionLogin`, `LittleRoom`, `SwitchedOff`, `ModeOff`, and for `NotSet` of `tv_root` and of the two addresses, which pass today, and of `tuning_root` as said. For these `check` is given the verdict (`check_passing(name, code, detail)`). The two busy words come from the name in `ResourceBusy`'s text (`tools::makemkv`, `makemkv_running`), handed out as a value. A folder's file calls (is it there, make it, probe) run under `within(shares.listing_limit(), …)`; past it the row is `NoAnswer`. They call `before_listing` first, where `FakeShares::stall_listings` can hold them; for that `root_check` takes the shares as an `Arc`. `probe` gives the error's kind too; only a refused access is `NoWrite`, any other is `Failed`. Several words at once: a failure before a warning, `SessionLogin` before `LittleRoom`. The free bytes are asked only after the folder passed.
- [ ] **Step 4: Run** `-p lazymkv-platform --lib --features fakes`, `-p lazymkv-engine --lib selftest`, `--test engine_ipc`. **Step 5: Commit** `feat: every row of the self-test says its result in one word`.

### Task 10: the drive and the start at sign-in as rows

**Files:** Modify `crates/platform/src/{lib,tasks,fakes}.rs`, `src/win/tasks.rs`; `crates/engine/src/{selftest,owner,native,testkit}.rs`, `crates/fake-tools/tests/engine_ipc.rs` (the list of rows).

**Interfaces:**
- Produces:

```rust
pub enum TaskState { Ready, Off, Missing }
pub trait Autostart { /* … */ fn state(&self, kind: TaskKind) -> Result<TaskState, String>; }
pub(crate) fn task_is_off(xml: &str) -> bool;             // tasks.rs
impl FakeAutostart { pub fn set_state(&self, state: Result<TaskState, String>); }
// Platform gains `pub autostart: Arc<dyn Autostart + Send + Sync>`, CheckEnv the same
fn drive_check(windows: &[String], makemkv: Option<&[String]>) -> SelfTestCheck;     // `found` is "D:, E:"; None: no whole listing of MakeMKV
fn start_check(autostart: &dyn Autostart) -> SelfTestCheck;
```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_task_is_off_when_it_or_its_trigger_is_off() {
    assert!(!task_is_off(&task_xml(&engine_spec())));                         // the text of the tasks we make
    assert!(task_is_off("<Settings><Enabled>false</Enabled></Settings>"));
    assert!(task_is_off("<LogonTrigger>\r\n <Enabled> false </Enabled>"));
    assert!(!task_is_off("<Settings><Enabled>true</Enabled></Settings>"));
}
#[test]
fn the_drive_row() {
    assert_eq!(word(drive_check(&["D:".into()], Some(&["D:".into()]))), (CheckCode::Ok, Some("D:")));
    assert_eq!(word(drive_check(&["D:".into()], None)), (CheckCode::Ok, Some("D:")));
    assert_eq!(word(drive_check(&[], None)), (CheckCode::NoDrive, None));
    assert_eq!(word(drive_check(&["D:".into()], Some(&[]))), (CheckCode::DriveUnseen, Some("D:")));
    // One of several is enough: Windows also calls a mounted disc image a drive.
    assert_eq!(word(drive_check(&["D:".into(), "F:".into()], Some(&["D:".into()]))), (CheckCode::Ok, Some("D:, F:")));
}
#[test]
fn a_listing_that_was_cut_off_says_nothing_about_the_drive() { /* killed at its limit, silent, cancelled, not started: the drive row is Ok from Windows' list alone */ }
#[test]
fn the_start_row() { /* Ready Ok, Off TaskOff, Missing NoTask, Err("x") Failed with the detail x */ }
```

  In CI, with tasks of the test's own: `a_registered_task_is_ready`, `a_task_that_was_switched_off_is_off` (`schtasks /Change /DISABLE`), `an_older_task_counts`, `no_task_is_missing`.
- [ ] **Step 2: Run, see them fail. Step 3: Implement.** `state` asks as `is_there` does, first the task's own name, then the set's `earlier` name; then `schtasks /Query /XML` for the one found, whose output `run_to_end` would cut, so it is read whole (at most 64 KB). The row's MakeMKV half uses the letters of the listing that ran in the same self-test, without the entries that have no letter. It is None unless that listing ended whole. The rows stand where `CHECK_ROWS` has them. The harness's fake is `Ready` and its optical drives are the ones it was given, so its drive row is `NoDrive` unless a test sets one.
- [ ] **Step 4: Run, push, read CI. Commit** `feat: the self-test looks for the drive and for the start at sign-in`.

### Task 11: some rows only, and when the last whole check ended

**Files:** Modify `crates/core/src/ipc.rs`, `crates/engine/src/{owner,selftest}.rs`, `crates/ctl/src/engine_cmds.rs`, `crates/fake-tools/tests/engine_checks.rs` (new).

**Interfaces:**
- Produces: `Request::RunSelftest { names: Vec<String> }` (empty: all); `CheckWork::Selftest { names }`; `CheckEnv::selftest(&self, settings, busy, listed, names: &[String], last: &SelfTest) -> SelfTest`; `lazymkvctl selftest [--plain] [NAME ...]`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn one_row_is_checked_and_the_others_stay() {
    // a whole self-test; then the TMDb answer changes to 401 and ffmpeg is taken away; run_selftest {"names": ["tmdb_token"]}:
    // tmdb_token is KeyRefused, ffmpeg still Ok, finished_unix as before, no drive listing ran (spawns())
}
#[test]
fn an_unknown_row_is_refused() { /* {"names": ["tmdb_token", "moon"]}: err 'the self-test has no row "moon"', and nothing ran */ }
#[test]
fn the_end_of_a_whole_selftest_is_kept() { /* the snapshot's finished_unix: null at start, then the host's clock */ }
#[test]
fn a_disc_does_not_wait_for_a_check_that_hangs() {
    // run_selftest {"names": ["movies_root"]} on a share that stalls; a disc put in meanwhile is scanned at once
}
#[test]
fn a_row_can_be_checked_while_a_disc_is_ripped() { /* names ["movies_root"] during a RipTitle: answered, and the token is not taken */ }
```

  In `ctl`: `selftest tmdb_token` sends the names and prints only these rows; `--plain` prints `tmdb_token: TMDb accepts this key.` for each row; `selftest` alone prints what it does today plus the new keys.
- [ ] **Step 2: Run, see them fail. Step 3: Implement.** `lists_drives` becomes a `match` over every `CheckWork`, so that a new kind does not compile without its answer: true for a self-test that has `makemkvcon` or `drive` among its rows, or all; as today for a re-check; false for Task 12's and Task 13's work. What does not list the drives takes no disc-phase token and is never `busy`. `deliver_tool_found` runs only after a self-test with `makemkvcon`. A payload of `null`, as today's client sends it, means all.
- [ ] **Step 4: Run, all pass. Commit** `feat: check one row of the self-test again`.

### Task 12: trying a value, making a folder, a secret stored by the helper

**Files:** Create `crates/engine/src/check_value.rs`. Modify `crates/core/src/ipc.rs`, `crates/platform/src/{lib,shares,bounded,fakes}.rs`, `crates/engine/src/{lib,owner,selftest,space}.rs` (`space.rs`: its test connector), `crates/ctl/src/engine_cmds.rs`, `crates/fake-tools/tests/engine_checks.rs`.

**Interfaces:**
- Consumes: Tasks 8 and 9.
- Produces:

```rust
// core
Request::CheckValue { name: String, value: String }, Request::MakeFolder { path: String }, Request::SecretStored { name: String }
pub const CHECKED_VALUES: [&str; 7];     // the four folders, then SECRET_NAMES; a `share:` name counts too
// platform
trait ShareConnector { /* … */ /// One try of a login that is stored nowhere. Err: why not.
    fn try_login(&self, share: &str, user: &str, password: &str) -> Result<(), NoReach>; }       // no default: each connector says it
impl FakeShares { pub fn accept_login(&self, share: &str, user: &str, password: &str); pub fn logins(&self) -> usize; }
// engine
pub(crate) struct Tried(String);         // a value; its Debug prints "…"
impl CheckEnv {
    pub(crate) fn check_value(&self, settings: &Settings, own: &[PathBuf], name: &str, value: &Tried) -> SelfTestCheck;
    pub(crate) fn make_folder(&self, own: &[PathBuf], path: &str) -> SelfTestCheck;      // its name is "folder"
}
```

- [ ] **Step 1: Write the failing tests** over the pipe

```rust
#[test]
fn a_folder_is_tried_and_nothing_is_saved() {
    // movies_root to a new empty folder: Ok, free_bytes there; the folder is empty afterwards (no .lazymkv-partial);
    // settings.json byte for byte as before; no overview is pushed
}
#[test]
fn each_folder_that_will_not_do_has_its_word() {
    // "" NotSet; "Movies" NotAPath; a missing one Missing, and it is still missing, for staging_root too; the data folder and one
    // inside it InsideLazymkv; staging_root inside movies_root Overlaps; refused shares as in Task 9
}
#[test]
fn a_key_an_address_and_a_login_are_tried() {
    // tmdb_token: 32 hex digits ShortKey, with no request made; 200 Ok; 401 KeyRefused
    // webhook_url: "homeserver/hook" NotAnAddress; "http://homeserver:8123/x" Ok, one connection, nothing posted
    // share:\\homeserver\media with "user\npassword": Ok; a wrong one LoginRefused; logins() is 1 after each
}
#[test]
fn a_wrong_login_that_was_tried_does_not_stop_the_stored_one() { /* after LoginRefused, reach with the stored login still connects */ }
#[test]
fn a_tried_value_is_nowhere() {
    // the sentinel "sentinel-5d1e" as key, address and password; then once more with fakes that panic with the value in their
    // message: the answer is 'the check of tmdb_token failed inside lazymkv', and the sentinel is in no file below the data folder, no push, no error text; an unknown name gives an error with the name, not the value
}
#[test]
fn a_share_that_hangs_gives_an_answer_and_holds_nothing() {
    // a stalled share and a small limit: NoAnswer after the limit; the next check runs; shutdown ends the engine at once
}
#[test]
fn a_value_goes_before_the_checks_that_wait() { /* a self-test runs, a second waits, then check_value: its answer comes before the second's */ }
#[test]
fn a_folder_is_made_only_beside_others() {
    // make_folder of <scratch>/shows: Ok, it is there; again: Ok; <scratch>/a/b: Missing and neither is there; inside the data folder: InsideLazymkv
}
#[test]
fn a_secret_that_the_helper_stored_is_listed() {
    // stored straight in the fake store: secret_stored share:\\homeserver\media: ok, and the next overview lists it as set;
    // one that is not there: err 'nothing is stored under the name share:\\homeserver\media'; an unknown name: as secret_set
}
```

  In `shares.rs`: `try_login` calls `connect` once and enters nothing in `refused`; 1219 is `OtherLogin`, 67 `NoShare`. In `bounded.rs`: the inner answer comes through, and past the limit it is `NoAnswer`. In `ctl`: `check-value NAME [--json]` reads the value from standard input, prints the sentence and exits 0 if the check is ok, else 1; the value as an argument is exit 2; `make-folder PATH`; `secret stored NAME`.
- [ ] **Step 2: Run, see them fail. Step 3: Implement.** Order for a folder: `NotSet`, `NotAPath` (`is_absolute_root`), `InsideLazymkv` (`path_inside` the data folder or the engine's program folder, `own`), `Overlaps` (`validate` of the settings with this one value changed gives a problem that today's do not), then `reach`, the folder, the probe in the folder itself, room and login as in Task 9. The work goes to the front of the check queue. One value has 30 seconds in all: the whole of `check_value` and of `make_folder` runs under `within(shares.listing_limit(), …)`, and past it the word is `NoAnswer`. A panic of either is answered and logged with the fixed text of the test above, never with the panic's own. `Request`'s own `Debug` must not print a value either: `SecretSet` and `CheckValue` get `Tried`'s way, with a test on `format!("{:?}")`. A share's value has two lines, as for `secret_set`; another shape is `Failed` with `SHARE_VALUE_SHAPE`. `secret_stored` for a webhook name also checks the address, as `secret_set` does.
- [ ] **Step 4: Run, all pass. Push, read CI. Commit** `feat: try a folder, a key, an address or a login before it is saved`.

### Task 13: the three folders after each start

**Files:** Modify `crates/core/src/job.rs` (`NotifyEvent`), `crates/engine/src/{owner,notify,native,testkit}.rs`, `crates/fake-tools/tests/engine_checks.rs`.

**Interfaces:**
- Produces: `NotifyEvent::FoldersClosed { folders: Vec<String> }` (`"folders_closed"`); `EngineConfig.folders_at_start: bool` (native: true; the harness: false, and `Harness::check_folders_at_start()` for these tests); `CheckWork::Folders { second: bool }`; `Msg::FoldersAgain`; `const SECOND_LOOK_MINUTES: u32 = 2`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn folders_that_open_say_nothing() { /* the three rows are Ok in the snapshot without a self-test; no notification, no timer pending */ }
#[test]
fn a_folder_that_stays_closed_gives_one_message() {
    // movies_root and tv_root refused with AsksLogin: no notification yet, timers().pending() == [2]; fire: one `folders_closed`
    // with ["movies_root", "tv_root"], job_id null, and the message below; a third look never comes
}
#[test]
fn a_network_that_comes_late_gives_no_message() { /* unreachable, then reachable before the timer fires: rows Ok, nothing sent */ }
#[test]
fn a_disc_put_in_right_after_the_start_does_not_wait() { /* the folder check hangs on a stalled share: the disc is scanned */ }
#[test]
fn an_engine_that_was_never_set_up_checks_nothing() { /* all three unset: no timer, no message */ }
```

- [ ] **Step 2: Run, see them fail. Step 3: Implement.** The check runs `run_selftest`'s rows `staging_root`, `movies_root`, `tv_root`, as many as are set, and its result is kept and pushed like any other. The message is made by `fn closed_text(rows: &[SelfTestCheck]) -> String`: `lazymkv can't open the folder for <name>.` for one, `lazymkv can't open the folders for <names>.` for more, then the `check_text` of each row, the same text only once. The names are "movies", "TV shows" and "work in progress", in this order, with commas and an "and" before the last. A table test holds all seven combinations, and one with two computers. The exhaustive matches on `NotifyEvent` in `job.rs`, its tests and `notify.rs` get their arm.
- [ ] **Step 4: Run, all pass. Commit** `feat: the engine looks at its folders after each start`.

### Task 14: plain sentences for a job, and the test message (only after PU-3)

Done only if `crates/engine/src/words.rs` of PU-3 (Tasks 10 to 12 of `2026-12-27-phase-4b-guards.md`) is on main when this task starts. If not, pull request 3 takes it, and the notes say so.

**Files:** Modify `crates/core/src/ipc.rs`, `crates/engine/src/{owner,ipc_server,words}.rs`, `crates/fake-tools/tests/engine_checks.rs`.

**Interfaces:**
- Consumes: PU-3's `words::message(event: &NotifyEvent, about: &About<'_>) -> String`, `Request::TestMessage` and its answer `{"channels": [{"name", "result", "reason"}]}`.
- Produces: `JobSummary.sentence: Option<String>`, after `filed_unix`; `pub(crate) fn event_of(state: &State, record: &JobRecord) -> Option<NotifyEvent>` in `words.rs`; the result word `off` for a channel that `messages` switches off.

- [ ] **Step 1: Write the failing tests:** `the_sentence_of_a_waiting_held_or_failed_job_is_its_messages_text` (for each state that waits, `NeedsReview` and `Failed`: equal to the `message` of the notification that the same job sent; every other state: null); `a_test_message_names_each_channel` (one off, one without an address, one that answers).
- [ ] **Step 2: Run, see them fail. Step 3: Implement**, without a sentence of our own. PU-3's row for `folders_closed` is Task 13's text, and `film_too_short` has its row already. **Step 4: Run. Commit** `feat: a waiting, held or failed job says so in one sentence`.

### Task 15: 2b's documents, review, ready, and one look on the mini PC

- [ ] **Step 1: Notes**: 2b's part of `docs/phase5/app-engine.md`, with the table of Task 8 as built.
- [ ] **Step 2: The spec**: 4.3 (`Autostart` can look a task up), 4.5 (the new requests), 12 (`folders_closed`), 13 (the rows of the self-test). The README's list of `lazymkvctl` commands. The design's part 11: the three fields of EP-R15; its 9.4: EP-R29 and EP-R30.
- [ ] **Step 3: The sentences.** Give the owner the table's *new* lines on one page and ask for a yes or changes (TO-6).
- [ ] **Step 4: A review of the whole branch** by a fresh Opus reviewer. Fix what is real. Commit, push, CI green, then ask the owner to mark the pull request ready and to merge it.
- [ ] **Step 5: The mini PC, asked by name:** "May I install the merged build on the mini PC and run four checks there? It changes no setting. I need you once, for about 2 minutes, to type a password." With no disc in work. Over SSH: `lazymkvctl selftest --plain`; `lazymkvctl check-value movies_root` with the folder that is set; `lazymkvctl status` for the drives and their names; `lazymkvctl stop --for restart`, then the engine's task again. At the screen: the owner types the share's login into `check-value` themself. Expected: every row its true sentence, both drives with their names, no folder changed. If the right login gives `other_login`, because Windows already has a connection to that computer, write it down: the set-up asks for a login in exactly that case (`session_login`), and pull request 4 then needs another sentence there. A wrong password is not tried, since the computer that holds the folders may lock the account.
- [ ] **Step 6: Delete** this worktree's `target` after the merge.

---

## Overlaps with other sessions

As of 2026-12-28, main `5c1102b1`. Whoever merges second adapts.

| Who | State | Where we meet, and what is agreed here |
|---|---|---|
| The keep choices, plan 3 (questions; plan in #104 and #108, built in #117) | draft | It adds `keep_open` and `discs_waiting` to `Snapshot` and pushes a second `snapshot` when they change (KP3-R7). With 2a they go into `Overview`, and that push becomes `mark_overview`. Its test `a_client_hears_of_a_waiting_disc_without_connecting_again` then waits for `overview`. It also adds fields to `struct Drive` and changes `on_arrival` and `on_removed`, as Task 2 does. `setup_done` and `keep_tuning_evidence` off stay its work, and both plans add a key at the end of `Settings` |
| The keep choices, plan 5 (times) | planned | `JobSummary` gets its three fields after `filed_unix`; `Progress` gets `part` and `limit_s` after `overall`. `overall` is left out when there is none, so its pinned line stays true |
| The keep choices, plans 4 and 6 | planned | Plan 4 changes `selftest.rs` and `engine_ipc.rs`. Plan 6 adds `keep_news` to `Snapshot`, which then goes into `Overview`, and `NotifyEvent::NewQuestion`, which stands beside `FoldersClosed` in the same exhaustive matches |
| Phase 4b, PU-3 (plain words, `test_message`) | planned | Task 14. It makes `ArrivalFailure` with `kind` and `sentence`; Task 2 makes it with `drive`, `number` and `sentence`, and PU-3 then adds `kind`. `deliver_each` must ask `Messages::allows`. `folders_closed` needs a row in its table |
| Phase 4b, PU-1 `film_too_short` (#111) | merged | nothing here; its reason needs a row in PU-3's words |
| PU-5, a title that cannot be read (#112) | draft | Same files: `ipc.rs`, `settings.rs`, `owner.rs`, `notify.rs`, `selftest.rs`, `testkit.rs`, `engine_ipc.rs`. A new setting moves the pinned text of the default settings. Its second try of a title counts once in `overall` (EP-R6) |
| PU-11, the problem report (#109) | draft | `lazymkvctl` gets `report` in `OWN_COMMANDS`. Its table of what may leave the PC needs a row for each new key: `messages.windows`, `messages.home_assistant`, `messages.webhook`. Its test fails until the row is there. It also brings an `env!("CARGO_PKG_VERSION")` in `lazymkvctl`, which becomes `VERSION`. Neither `start-refused.json` nor the self-test's `host` goes into a report |
| Menu runtime, steps 3 and 4 (#88, #100) | merged | The self-test's four rows of agent mode exist since then; the design does not count them. They keep their place |
| PU-7, `score` (#97) and the library folders | `score` merged, the folders planned | The folders add two requests to `ipc.rs` and change `owner.rs` and `engine_cmds.rs`; no shared meaning |
| PU-6, a changed TheDiscDB (`2026-12-27-changed-thediscdb.md`) | approved, not built | Its Task 5 adds the self-test row `thediscdb` after `tmdb_token`. Whoever is second makes `CHECK_ROWS` 19 rows, moves the tests that count them, and gives the row its words and sentences |
| Dependency updates (#113 to #115) | open | Rust 1.101.0 moves the toolchain; nothing here depends on it |

What of part 11 is already on main: nothing. `ui_quit` is known and refused; `stop`, `selftest` and `secret` exist and are widened.

## What only GitHub's CI can check

- Everything in `platform::win` and `engine::native`: the list of drives, the start of the app (priority, environment, that it outlives the engine), the look at its mutex, the tasks and their state, the file of a refused start, the engine with `--no-window` starting its app. The Mac does not compile these lines.
- That a task can start again while the app from its last run still lives (Task 4). Without it "Start lazymkv" would do nothing after a crash of the engine.
- That today's whole suite passes with the new pushes on three systems.

**Not even CI can check:** a real optical drive's name and state, a share that asks for a login, error 1219, MakeMKV's own window beside the engine (Task 15 looks at the first two), and the app that answers with `hello`, which comes with pull request 3.

## Left to later pull requests

- 3: the app says `hello` and sends `ui_quit`, compares the versions (TC-8), ends itself at `stopping` with `update`, reads `start-refused.json`, shows `notice` when `messages.windows` is on; `lazymkv.exe` in the release, `packaging/release/tree.ps1` and `scripts/engine-task.ps1`; the first real start of the app by the engine, looked at on the mini PC; Task 14, if PU-3 came late.
- 4: mapped drive letters, the helper with ordinary rights, Windows' folder dialog; MakeMKV's five messages about its key and the words for them, "MakeMKV accepts its key." as a line of its own; whether a wait for `check_value` is felt (EP-R20).
- 5: Help.
- With the installer: both tasks for real, so that the row `start_at_sign_in` no longer needs the older name.
