# The Installer, Pull Request 2: Stopping and Coming Back — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-29 ("Yes, with subagents"), with the draft pull request. Built by subagents, a review after each task.

**Goal:** An engine that ends by itself is started again, and the user is told. An engine that is asked to stop can finish the step it is at first, and nothing is lost by it.

**Architecture:** `lazymkv-engine.exe --no-window` becomes two processes of the same program. The first, the watcher, only starts the second, the engine, and reads its exit code. The engine gives a code of its own, 3, when nobody asked it to stop. A waiting stop is a state of the owner thread: everything goes on but the start of a step, which is held at the one place where steps start (`Owner::hand`), at the token of the disc phase and at the queue of the file phase.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate, no new feature of `windows-sys`.

**Spec:** `docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 5.5 and 6.2, and parts 8, 13 and 16 where they speak of them. The line numbers are those of main at `50e9ed42`.

## What the owner is asked

**GitHub.** One draft pull request from this branch with this plan and the code, and pushes to it as the tasks need CI.

- **Recommended: yes.** Merging stays your word.
- *The other answer:* everything stays on the Mac until it is finished. Then most of the watcher is tried on Windows only at the end.

## Global Constraints

- No other part of the design is built here: no `setup` command, no installer, no version notice, nothing in the app.
- `v` stays 1. `wait` and `engine_restarted` are additions. A client that does not know them loses nothing.
- Sentences, letter for letter:
  - "lazymkv stopped by itself and was started again. A disc in work repeats the step it was at. If this happens often, please report it."
  - "lazymkv stopped by itself several times, so it was not started again."
- Numbers: a pause of 2 seconds before each new start; at most 3 new starts in 10 minutes and 5 in 24 hours.
- Exit codes of the engine: 0 stopped, also a clean end; 1 a refused start, or a stop that was asked for and did not end cleanly; 2 wrong arguments; 3 it ended by itself.
- Without `--no-window` there is no watcher, and today's behavior stays.
- The watcher takes no mutex and no pipe, starts no thread and makes no Job Object.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`). A new `unsafe` needs a reason; none is expected.
- Tests first: each is seen to fail for the stated cause. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. The whole suite runs in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up folders and names only.
- Subagents get a model by name: Sonnet for Tasks 1, 3 and 6, Opus for Tasks 2, 4 and 5 and for every review.

## Review Focus

1. An update is waiting while a title is ripped for an hour: the title is checked before the stop, the restart does not rip it again, and a disc that is done comes out. (Task 4)
2. The user answers a review or presses Retry while the update waits: the answer still counts after the restart. (Task 5)
3. Setup is closed while two discs are in work and one has already come to the end of its step: that one goes on too, not only the one that still runs. (Task 4)
4. The disc is taken out while its next step is held, and then the stop is taken back: no step starts for a drive that is empty. (Task 4)
5. The engine can't start at all after a crash, for example because its settings are damaged: the watcher does not try again and again, and the app finds the reason. (Task 2)

## This plan's rulings (WR-R1 to WR-R21)

Rulings made while building are WR-E1 onwards, in the notes.

**The watcher**

- **WR-R1.** The watcher starts its own program with its own arguments and one word more, `--watched`. After a crash it adds `--restarted-after <code>`. Both words are accepted by `start_args` and are not in the usage line.
- **WR-R2.** Codes 0, 1 and 2 end the watcher with the same code. Any other code, and an end with no code (a signal outside Windows), is a crash. Task Manager gives 1, so an engine that the user ends there stays down.
- **WR-R3.** The counts are of new starts, in a window that moves. Time is measured from the watcher's own start and not by the clock, which can be set back.
- **WR-R4.** After the last allowed start the watcher leaves the reason in `start-refused.json` and ends with the engine's code. Before it writes, it makes the same check of the data folder as the engine (`protect_data_folder`), and writes nothing if that fails.
- **WR-R5.** The watcher hides the console window, and the engine shares the console. So the engine finds two processes on it and leaves it alone, as it does at a command prompt. Ctrl+C, a closed window and a sign-out reach both. The watcher handles none of them, so Windows ends it, and no engine is started again during a sign-out.
- **WR-R6.** A code is written as a number up to 255 and as `0xC0000005` above, as Windows' own lists show it.

**How the engine ends**

- **WR-R7.** "Asked" is a flag that the owner thread sets when it takes a stop, and a waiting one too. `native::run` reads it when the engine has ended. An unclean end is 1 with it and 3 without it.
- **WR-R8.** A part that fails ends the engine. Today the thread of the drives, or the one that lets clients in, can fail while the rest runs on: then no disc is seen any more, or no app can connect, and nothing says so. Now such an end is a message to the owner thread, which writes a line, tells the clients `stopping` with `restart`, and ends. The cost: a rip that ran at that moment starts again.
- **WR-R9.** A watched engine writes `a part of lazymkv failed at <file>:<line>` to `engine.log` when any of its threads fails, as the app does in `app.log`. The text of the failure is left out, since it can hold a path. Without this line a report says nothing about the cause.

**The message**

- **WR-R10.** The message is made once, when the engine starts with `--restarted-after`, before any client is let in. The webhooks get it at once, if they are on. For the app it is kept until the first `hello` as the app, and sent after that `hello`'s `ok`. It is kept in memory only: another crash makes another message.
- **WR-R11.** The keeping is a list, so that `new_version` (pull request 3) uses it too.

**The waiting stop**

- **WR-R12.** While a stop waits, no step starts, with three exceptions that belong to the step before them:
  - `VerifyFile`. A title or film that was made and not yet checked is thrown away and made again by today's restart (`resume` in `core`). An hour of ripping would be done twice.
  - `Eject`, which takes seconds. After a first read error in a copy the job stays in `Copying` until the disc is out, and a restart in between copies the bad disc again. A finished rip whose disc the user takes out by hand would ask for its disc again.
  - `DeletePartialFile` alone. It cleans up after a film that was not filed, and no restart does it later.
- **WR-R13.** What is held is the list of actions of a transition that is already saved. After a stop, today's restart finds the same actions from the saved state. After a stop that was taken back, the held list is started, if the job has not moved on and its disc has not left.
- **WR-R14.** The token of the disc phase is not given to a job that has none, but a MakeMKV check may take it. So a new disc waits in the queue as it does behind another disc, and `lazymkvctl selftest` answers as usual.
- **WR-R15.** Everything else goes on: requests, notices, timers, lookups, checks, the cleanup, copies of tuning evidence. `cancel` ends a step that runs, and the stop follows. For a job whose next step is held, it answers as today for a job with no running step.
- **WR-R16.** Several may ask to wait. The engine stops for the first of them that is still there, and only when all have gone is the stop taken back. Another plain `shutdown` is refused as today while a step runs. A forced one takes over, and all get their `ok`. If one request has both `force` and `wait`, `force` counts.
- **WR-R17.** A client that does not read its lines for long is closed by the engine, as today. For a waiting stop that is the same as going away.
- **WR-R18.** Answers that were given and wait for their turn are kept through a stop: an approval, a Retry, a filing again, and the return of a job that waited. Today they are only in memory, which matters little, since a stop is refused while a step runs. With a wait of an hour it is the usual case. They are written to `kept-answers.json` at a stop that a `shutdown` asked for, and when a failed part ends the engine, and given again after the next start. A forced stop that cancels a step drops the filings again whose answers are not saved yet, as today, and keeps the rest.
- **WR-R19.** The file is deleted before its answers are given. If it can't be deleted, they are not given and a line says so. So no answer is ever given twice. An answer that its job no longer takes is dropped with today's line in `job.log`.
- **WR-R20.** The first client of `wait` is `lazymkvctl stop --wait`. It is what the proof on one PC and `setup stop` (pull request 4) are tried against. It says on standard error that it waits.
- **WR-R21.** The state has no key of its own in the snapshot. `engine.log` says when a wait begins and when it is taken back. If the app wants to show it, that is one field later.

## Files

| File | What |
|---|---|
| `crates/engine/src/watcher.rs` (new) | when to start again, the loop, the start of the engine |
| `crates/fake-tools/src/engine.rs` (new), `crates/fake-tools/Cargo.toml` | `fake-engine`, a stand-in that ends as told |
| `crates/fake-tools/tests/engine_watcher.rs` (new) | a real watcher over it |
| `crates/engine/src/{lib,native,owner,ipc_server,testkit}.rs` | the two words, code 3, a part that fails, the message, the waiting stop |
| `crates/engine/src/{store,backup,file_phase,words}.rs` | `kept-answers.json`, the message's words |
| `crates/core/src/{ipc,job}.rs` | `wait`, `EngineRestarted` |
| `crates/ctl/src/engine_cmds.rs` | `stop --wait` |
| `crates/platform/src/win/tasks.rs` | one test: "End" in Task Scheduler |
| `crates/fake-tools/tests/engine_wait.rs` (new), `engine_app.rs`, `engine_native.rs`, `ctl_engine.rs` | tests with the whole engine |
| `packaging/release/smoke.ps1` | the real program, ended and started again |
| `docs/phase5/stopping-and-coming-back.md` (new), five older documents | Task 7 |

---

### Task 1: The watcher

**Files:**
- Create: `crates/engine/src/watcher.rs`, `crates/fake-tools/src/engine.rs`, `crates/fake-tools/tests/engine_watcher.rs`
- Modify: `crates/engine/src/lib.rs` (`pub mod watcher;`), `crates/fake-tools/Cargo.toml` (`[[bin]] name = "fake-engine"`)

**Interfaces:**
- Produces, all in `lazymkv_engine::watcher`:
  - `pub const PAUSE: Duration` (2 s), `pub const WATCHED: &str = "--watched"`, `pub const RESTARTED_AFTER: &str = "--restarted-after"`
  - `pub const GIVEN_UP: &str`, the second sentence of the Global Constraints
  - `pub enum After { End(i32), StartAgain, GiveUp(i32) }` (`Debug, PartialEq, Eq`)
  - `#[derive(Default)] pub struct Restarts`, `pub fn after(&mut self, code: Option<i32>, now: Duration) -> After`; `StartAgain` counts as a start at `now`
  - `pub enum Watched { Ended(i32), GaveUp(i32) }` (`Debug, PartialEq, Eq`)
  - `pub fn watch(run: &mut dyn FnMut(Option<String>) -> io::Result<Option<i32>>, now: &dyn Fn() -> Duration, pause: &dyn Fn(Duration)) -> io::Result<Watched>`: `run` runs the engine once and gives its code; its argument is `exit_text` of the crash before, None at the first start; an `Err` of `run` ends the loop with it
  - `pub fn run_once(program: &Path, args: &[String], crashed: Option<&str>) -> io::Result<Option<i32>>`: `args`, then `WATCHED`, then `RESTARTED_AFTER <crashed>` if there is one; standard input, output and error are inherited
  - `pub fn exit_text(code: Option<i32>) -> String`

- [ ] **Step 1: Write the failing tests** in `watcher.rs`:

```rust
const MINUTE: u64 = 60;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn only_an_end_nobody_asked_for_starts_the_engine_again() {
    for code in [0, 1, 2] {
        assert_eq!(Restarts::default().after(Some(code), at(5)), After::End(code));
    }
    // 3 is the engine's own; the others are Windows' for a crash and for a program ended from outside.
    for code in [Some(3), Some(101), Some(-1), Some(-1_073_741_819), None] {
        assert_eq!(Restarts::default().after(code, at(5)), After::StartAgain, "{code:?}");
    }
}

#[test]
fn it_gives_up_after_three_in_ten_minutes_or_five_in_a_day() {
    let crashes = |times: &[u64]| {
        let mut restarts = Restarts::default();
        times.iter().map(|time| restarts.after(Some(3), at(time * MINUTE)) == After::StartAgain).collect::<Vec<_>>()
    };
    assert_eq!(crashes(&[0, 4, 9, 9]), [true, true, true, false]);
    assert_eq!(crashes(&[0, 4, 9, 11]), [true, true, true, true], "the first is more than ten minutes ago");
    assert_eq!(crashes(&[0, 60, 120, 180, 240, 300]), [true, true, true, true, true, false]);
    assert_eq!(crashes(&[0, 60, 120, 180, 240, 24 * 60 + 1]), [true; 6], "the first is more than a day ago");
    let mut restarts = Restarts::default();
    for _ in 0..3 {
        restarts.after(Some(3), at(0));
    }
    assert_eq!(restarts.after(Some(-1), at(1)), After::GiveUp(-1), "with the code of the last end");
    assert_eq!(restarts.after(None, at(1)), After::GiveUp(1), "an end without a code");
}

#[test]
fn a_code_reads_as_in_windows_own_lists() {
    let texts = [Some(3), Some(255), Some(-1), Some(-1_073_741_819), None].map(exit_text);
    assert_eq!(texts, ["3", "255", "0xFFFFFFFF", "0xC0000005", "none"]);
}
```

  And in `crates/fake-tools/tests/engine_watcher.rs`. `Stand` is the test's own: a scratch folder with `ends.txt`, one word for each start in turn, a clock that a test sets, and the list of the pauses. `stand.watch()` calls `watch` over `run_once` with `env!("CARGO_BIN_EXE_fake-engine")` and the arguments `--no-window --data <the scratch folder>`; `stand.starts()` reads the lines of `starts.txt`, without `--no-window --data <folder> ` at their start.

```rust
#[test]
fn a_crashed_engine_is_started_again_and_an_asked_stop_ends_the_watcher() {
    let stand = Stand::new(&["3", "0"]);
    assert_eq!(stand.watch(), Watched::Ended(0));
    assert_eq!(stand.starts(), ["--watched", "--watched --restarted-after 3"]);
    assert_eq!(stand.pauses(), [Duration::from_secs(2)]);
}

#[test]
fn a_refused_start_is_not_tried_again() {
    for (word, code) in [("0", 0), ("1", 1), ("2", 2)] {
        let stand = Stand::new(&[word]);
        assert_eq!(stand.watch(), Watched::Ended(code));
        assert_eq!(stand.starts().len(), 1, "{word}");
    }
    let stand = Stand::new(&["3", "1"]);
    assert_eq!(stand.watch(), Watched::Ended(1), "also after a crash");
    assert_eq!(stand.starts().len(), 2);
}

#[test]
fn a_panic_and_an_abort_count_as_crashes() {
    let stand = Stand::new(&["panic", "abort", "0"]);
    assert_eq!(stand.watch(), Watched::Ended(0));
    assert_eq!(stand.starts().len(), 3);
    assert!(stand.starts()[1].ends_with("--restarted-after 101"), "{:?}", stand.starts());
}

#[test]
fn it_gives_up_with_the_last_code() {
    let stand = Stand::new(&["3", "3", "3", "7", "0"]);
    assert_eq!(stand.watch(), Watched::GaveUp(7));
    assert_eq!(stand.starts().len(), 4, "the first start and three more");
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let missing = std::env::temp_dir().join("lazymkv-no-such-engine");
    let mut run = |_: Option<String>| run_once(&missing, &[], None);
    assert!(watch(&mut run, &|| Duration::ZERO, &|_| {}).is_err());
}
```

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-engine --lib watcher::`. Expected: does not compile, `Restarts` not found.
- [ ] **Step 3: Write `fake-engine`.** It takes the folder after `--data`, adds its arguments as one line to `starts.txt` there, takes the first word off `ends.txt`, and ends so: a number is the exit code, `panic` panics on the main thread, `abort` calls `process::abort()`. With no word left it ends with 0.
- [ ] **Step 4: Implement `watcher.rs`.** `Restarts` keeps the times of its starts as `VecDeque<Duration>` and drops those older than 24 hours. A start exactly 10 minutes ago no longer counts.
- [ ] **Step 5: Run** `CARGO test --locked --offline -p lazymkv-engine --lib watcher::` and `CARGO test --locked --offline -p fake-tools --test engine_watcher`. Expected: PASS.
- [ ] **Step 6: Commit** `feat: a watcher that starts a crashed engine again`.

### Task 2: The engine's own code for a crash, and the watcher in place

**Files:**
- Modify: `crates/engine/src/lib.rs` (`main_with` 168, `StartArgs` 201, `start_args` 210), `crates/engine/src/native.rs` (`run_with` 134, `run` 169, tests), `crates/engine/src/owner.rs` (`EngineHandle` 760 to 860, `Msg`, `spawn_drive_thread` 1569, `run` 2546, `shut_down` 3169, `shutdown` 6741), `crates/engine/src/ipc_server.rs` (`spawn_serve` 680), `crates/engine/src/testkit.rs`, `crates/platform/src/win/tasks.rs` (tests)
- Test: `crates/engine/src/{lib,native}.rs`, `crates/engine/tests/binary.rs`, `crates/fake-tools/tests/engine_app.rs`

**Interfaces:**
- Consumes: Task 1's module.
- Produces:
  - `StartArgs { data, no_window, watched: bool, restarted_after: Option<String> }`
  - `EngineHandle::stop_asked(&self) -> bool`; behind it an `Arc<AtomicBool>` that the owner has as `parts.asked`
  - `Msg::PartFailed(&'static str)`, with `"the drives' thread"` or `"the clients' thread"`
  - `native::run_watched(args: &[String], parsed: &StartArgs, err: &mut dyn Write) -> i32`
  - `Harness::fail_drives(&self)`: from the next `start`, the drives' thread panics at its first look; `Harness::ended(&self) -> (bool, Result<(), String>)`: waits for the engine's end, then gives `stop_asked` and the result of `stop`

- [ ] **Step 1: Write the failing tests.**

  In `lib.rs`: `data_and_no_window_are_optional_in_either_order` gets the two fields, and one test more:

```rust
/// WR-R1: the watcher's two words are for its own engine, so the usage line does not name them.
#[test]
fn the_watchers_words_are_read_and_not_shown() {
    let line = ["--no-window", "--data", "D", "--watched", "--restarted-after", "0xC0000005"];
    let start = StartArgs {
        data: Some("D".to_string()), no_window: true, watched: true, restarted_after: Some("0xC0000005".to_string()),
    };
    assert_eq!(start_args(&words(&line)), Ok(start));
    assert!(!USAGE.contains("watched") && !USAGE.contains("restarted"));
}
```

  In `engine_app.rs`:

```rust
/// WR-R8: without its drives' thread the engine would run on and see no disc.
#[test]
fn a_part_that_fails_ends_the_engine_unasked() {
    let h = scripted(vec![]);
    h.fail_drives();
    h.restart();
    let (asked, stopped) = h.ended();
    assert!(!asked);
    assert_eq!(stopped, Err("lazymkv-engine: an engine thread panicked".to_string()));
    assert!(h.engine_log().contains("the drives' thread failed, so the engine ends"), "{}", h.engine_log());
}

#[test]
fn a_stop_that_was_asked_for_is_known_as_one() {
    let h = scripted(vec![]);
    let (mut c, _) = opened(&h);
    c.ok("shutdown", json!({"force": false}));
    assert_eq!(h.ended(), (true, Ok(())));
}
```

  In `native.rs` (Windows' CI):
  - `an_engine_that_ends_by_itself_gives_3`: `run_with` with `PanickingDrives` and no console stop gives 3; standard error starts with `lazymkv-engine: the engine did not stop cleanly: `; there is no `start-refused.json`; `engine.log` has the line of the drives' thread.
  - `an_engine_that_ran_and_stopped_badly_leaves_no_reason` (731) keeps its code 1. The `next` of its drives now blocks until the test sets a flag, and then panics. The test sets the flag after it has called the console handler, so the stop was asked for first.
  - `a_watcher_that_gave_up_leaves_the_reason`, over the function that writes it: in a folder that `protect_data_folder` takes, `read_start_refused` gives `watcher::GIVEN_UP`; in a folder that it refuses, nothing is written.

  In `binary.rs` (Windows' CI), with the real program: `--no-window extra` gives 2 and the usage error once on standard error; `--no-window` alone, with a `ProgramData` variable that names another folder, gives 1 and the refusal once, within 30 seconds. That refusal comes before the engine's mutex (`native.rs:184`), so the test never meets an engine that runs on the same PC.

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-engine --lib the_watchers_words`. Expected: does not compile, no field `watched`.
- [ ] **Step 3: The two words and the flag.** `parts.asked` is set where `shutdown` takes a stop: with no running step, and with `force`. `EngineHandle::stop_asked` is read after `wait_for_exit`, before `stop` takes the handle.
- [ ] **Step 4: A part that fails.** Both threads get a guard whose drop sends `Msg::PartFailed` while the thread unwinds (`thread::panicking`). `run` writes `<part> failed, so the engine ends`, and leaves its loop; `shut_down` then says `stopping` with `restart`, unless a reason was told or waits already. During a forced shutdown the message is only a line in the log.
- [ ] **Step 5: `native.rs`.** `run` gives an error with its code: 1 for every refusal and for an asked stop that failed, 3 for the rest. With `watched` it sets, right after `protect_data_folder`, a panic hook that first calls the hook before it and then adds WR-R9's line to `engine.log` with `append_rotated`. Without `watched` no hook is set, so no test that runs an engine in its own process gets one.
- [ ] **Step 6: `main_with`** reads the arguments first. With `no_window` and not `watched` it is `run_watched`: `set_windows_folder_variables`, `hide_console_window`, then `watcher::watch` over `run_once` with `std::env::current_exe()`, an `Instant` taken at its start and `thread::sleep`. `GaveUp` leaves the reason (WR-R4; the folder is found as `run` finds it) and gives the code. An `Err` prints `lazymkv-engine: the engine could not be started: <error>` and gives 1. Everything else goes to `run_with` as today.
- [ ] **Step 7: "End" in Task Scheduler,** a test in `tasks.rs` (Windows' CI), over `Trial::protected()`: the engine's task, registered with a `TaskSpec` whose program is `cmd.exe` of the system folder (as `make_earlier` gives its own program), runs it with `/d /c ping.exe -n 4321 127.0.0.1`, one program that waits for another, as the watcher does. Once `ping.exe` with `4321` in its command line runs (asked through `Win32_Process`), `schtasks /End` is called. The test says after at most 10 seconds whether `cmd.exe` and `ping.exe` are gone, and ends what is left. The first run on CI only prints it. Then the assertion is written as found, and the notes say it (the design, part 16).
- [ ] **Step 8: Run** `CARGO test --locked --offline -p lazymkv-engine` and `CARGO test --locked --offline -p fake-tools --test engine_app`. Expected: PASS.
- [ ] **Step 9: Commit** `feat: an engine that ends by itself is started again`.

### Task 3: The message

**Files:**
- Modify: `crates/core/src/job.rs` (`NotifyEvent` 419), `crates/core/src/job/tests.rs` (340), `crates/engine/src/words.rs` (127, tests 1294), `crates/engine/src/lib.rs` (`EngineConfig`), `crates/engine/src/native.rs`, `crates/engine/src/owner.rs` (`run` 2546, `send` 4194, `hello` 5046 and its call 5140), `crates/engine/src/testkit.rs`, `packaging/release/smoke.ps1` (after 354)
- Test: `crates/fake-tools/tests/engine_app.rs`

**Interfaces:**
- Consumes: `StartArgs::restarted_after`.
- Produces:
  - `NotifyEvent::EngineRestarted`, `as_str` `engine_restarted`; `words::RESTARTED`
  - `EngineConfig::restarted_after: Option<String>`
  - `Owner::send_and_keep(&mut self, notification: Notification)`: to the notifier at once, and kept for the app (WR-R10, WR-R11)
  - `Harness::restarted_after(&self, code: &str)`: for the next `start` only

- [ ] **Step 1: Write the failing tests** in `engine_app.rs`:

```rust
#[test]
fn an_engine_that_crashed_tells_the_app_once_it_says_hello() {
    let h = scripted(vec![]);
    h.restarted_after("0xC0000005");
    h.restart();
    let line = "the engine before this one ended by itself with the code 0xC0000005";
    assert!(h.engine_log().contains(line), "{}", h.engine_log());

    // Another client gets nothing, and does not use the message up.
    let (mut other, _) = opened(&h);
    other.ok("hello", hello_as("else"));
    let (mut app, _) = opened(&h);
    app.ok("hello", hello_as("app"));
    let notice = app.next_notice();
    assert_eq!(notice["event"], "engine_restarted");
    assert_eq!(notice["message"], "lazymkv stopped by itself and was started again. A disc in work repeats the step \
                                   it was at. If this happens often, please report it.");
    for key in ["job_id", "fingerprint", "title", "drive"] {
        assert_eq!(notice[key], Value::Null, "{key}");
    }
    // Once: not to a second hello, not to the next app, and not after the next start.
    app.ok("hello", hello_as("app"));
    let (mut next, _) = opened(&h);
    next.ok("hello", hello_as("app"));
    h.restart();
    let (mut later, _) = opened(&h);
    later.ok("hello", hello_as("app"));
    h.restart();
    for client in [&mut other, &mut app, &mut next, &mut later] {
        let (_, news) = client.to_the_end();
        assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    }
}
```

  A second test, over `with_webhooks()`: after `h.restarted_after("3")` and `h.restart()`, both addresses in `posted` get `engine_restarted` with no client connected; with `messages.webhook` off only the other one does.

  In `core`, the table at `job/tests.rs:340` gets its row. In `words.rs`, the sentence stands alone, as `Test`'s does.

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-core --lib job::`. Expected: does not compile, no variant `EngineRestarted`.
- [ ] **Step 3: Implement.** `start_until` writes the log line right after `engine started` (`owner.rs:497`), so it is there when the start returns. The message is made in `Owner::run` before the loop. The kept ones go out in `on_request` right after the `ok` of a `hello` from the app, in the order they came.
- [ ] **Step 4: The real program: `smoke.ps1`,** after the first stop: start the engine again with `--no-window`, wait for `status`, find the one `lazymkv-engine.exe` whose parent is the started one (Windows' `conhost.exe` can be its child too), `Stop-Process -Force` on it, and wait for `status` once more, at most 60 seconds. Then: the started process still runs, the child has another process number, `engine.log` in `$Data` holds `ended by itself with the code`, `lazymkvctl stop` gives 0, and the started process ends with 0 within 30 seconds. The script's `finally` ends the watcher first and then its engine, since a watcher that is ended leaves its engine running. `release.yml` runs it on every pull request that changes a crate.
- [ ] **Step 5: Run** the tests of Step 2, `CARGO test --locked --offline -p lazymkv-engine --lib words::` and `CARGO test --locked --offline -p fake-tools --test engine_app`. Expected: PASS.
- [ ] **Step 6: Commit** `feat: lazymkv says when it was started again after a crash`.

### Task 4: A stop that waits for the step

**Files:**
- Modify: `crates/core/src/ipc.rs` (`Request::Shutdown` 217, `ShutdownPayload` 386, 521), `crates/engine/src/owner.rs` (`ShutdownHandle` 873, `DiscToken` 916, `Quiet` 1991, `run` 2546, `Msg::Gone` 2700, `commit` 3531, `grant_next` 3900, `hand` 4249, `on_request` 5118, `shutdown` 6741, `finish_shutdown`)
- Create: `crates/fake-tools/tests/engine_wait.rs`

**Interfaces:**
- Consumes: `parts.asked` of Task 2.
- Produces:
  - `Request::Shutdown { force: bool, wait: bool, reason: StopReason }`; `wait` is false when the payload has none
  - `struct Leaving { askers: Vec<Asker>, held: BTreeMap<String, Held> }`, `struct Asker { client: u64, id: Option<u64>, reason: StopReason }`, `struct Held { generation: u64, actions: Vec<Action> }`, and `Owner::leaving: Option<Leaving>`
  - `DiscToken::pause(&mut self, paused: bool)`

- [ ] **Step 1: Write the failing tests** in `engine_wait.rs`. `slow(event)` is `StepScript::After(Duration::from_secs(2) * ci_factor(), ..)` with that event, long enough for a test to ask while the step runs; `scripted`, `step`, `none`, `main_line` and `wait_for_call` are copied from `engine_ipc.rs`, as `engine_app.rs` has its own. `slow_at(tag, nth)` is `main_line()` with that entry made slow. `ask(&h)` opens a client, sends `shutdown` with `{"force": false, "wait": true, "reason": "update"}` and gives the client and the request's number. `stopped(c, id)` reads to the end of the connection and asserts that an `ok` for `id` came and that the last line is `stopping` with `update`.

```rust
#[test]
fn a_waiting_stop_lets_the_step_end_and_the_next_engine_goes_on() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, id) = ask(&h);
    // Everything else is as ever.
    let mut other = Client::open(&h);
    let job = other.snapshot()["jobs"][0]["id"].as_str().unwrap().to_string();
    other.ok("history", json!({}));
    let refused = other.err("shutdown", json!({"force": false}));
    assert_eq!(refused, format!("a step is running for {job}; stop --force cancels it (design part 3.8)"));
    stopped(c, id);
    assert_eq!(h.steps().calls(), ["RunScan"], "no step after it");
    assert_eq!(h.state_of(&job), "Scanned", "and its result is kept");
    h.restart();
    h.wait("the job is filed", |h| h.state_of(&job) == "Filed");
    assert_eq!(h.steps().calls().iter().filter(|call| *call == "RunScan").count(), 1);
}

/// WR-R12: a restart throws a title away that was not checked, so the check still belongs to the step, and so does the
/// eject after the last title.
#[test]
fn what_was_just_made_is_checked_before_the_stop() {
    for (tag, last) in [("RipTitle", "Eject"), ("Remux", "VerifyFile")] {
        let h = scripted(slow_at(tag, 0));
        h.insert("tok0", DISC_A);
        wait_for_call(&h, tag, 1);
        let (c, id) = ask(&h);
        stopped(c, id);
        assert_eq!(h.steps().calls().last().map(String::as_str), Some(last), "{tag}");
        h.restart();
        h.wait("the job is filed", |h| h.state_of(&h.job_ids()[0]) == "Filed");
        let calls = h.steps().calls();
        assert_eq!(calls.iter().filter(|call| *call == tag).count(), 1, "{tag}: {calls:?}");
        assert_eq!(calls.iter().filter(|call| *call == "VerifyFile").count(), 2, "{tag}: {calls:?}");
    }
}

#[test]
fn with_no_step_running_it_stops_at_once() {
    let h = scripted(vec![]);
    let (c, id) = ask(&h);
    stopped(c, id);
}

#[test]
fn a_stop_whose_asker_went_away_is_taken_back() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, _) = ask(&h);
    h.wait("the wait began", |h| h.engine_log().contains("a stop waits for the running steps"));
    drop(c);
    h.wait("the job is filed", |h| h.job_ids().first().is_some_and(|id| h.state_of(id) == "Filed"));
    assert!(h.engine_log().contains("the stop was taken back: nobody waits for it any more"), "{}", h.engine_log());
}
```

  Of the same kind, each with its own test:
  - `one_that_came_to_its_end_goes_on_too`: disc A is in `Remux`, slow; disc B's `RunScan` ends while the stop waits, and B's calls stop there (looked at with `h.wait` on B's state `Scanned` and no `Plan` in the calls). The asker goes: B's `Plan` runs before A's `Remux` ends.
  - `a_disc_put_in_while_it_waits_is_taken_after_the_restart`: only A's file-phase step runs, so the token is free. B is put in: no job for B while the stop waits, one after the restart. A second run where the asker goes instead: B's job starts without a restart.
  - `two_steps_both_end_before_the_stop`: A in `Remux`, B in `RunScan`, both slow, B's shorter. The `ok` comes after both, and both results are saved.
  - `a_held_step_of_a_disc_that_left_is_not_started`: A's `Remux` runs; B's scan has ended and its `Plan` is held; B's disc is removed; the asker goes. No `Plan` for B, and B waits for its disc. Put in again, it goes on.
  - `a_second_asker_keeps_the_stop`: the first goes, the second gets the `ok`, and `stopping` has the second's reason, `restart`.
  - `a_forced_stop_takes_a_waiting_one_over`: a hanging step; both clients get their `ok`, `stopping` says the forced one's reason, and the step was cancelled.
  - `a_bad_disc_comes_out_before_the_stop`: a job in copy mode whose slow `CopyDisc` gives `CopyFailed` with `MediaReadError` and `second: false`. `Eject` runs, the job is `Failed`, then the stop follows. After the restart `CopyDisc` has still run once.
  - `rip_again_leaves_a_held_step_alone`: another client sends `rip_again` for the job whose step is held; the asker goes; the step runs.
  - `a_cancel_while_it_waits_is_carried_out`: a hanging `RipTitle` is cancelled by another client: that client gets its `ok`, the job is `Failed`, and then the stop follows.
  - `a_check_runs_while_it_waits`: `run_selftest` is answered while only a file-phase step runs, and the stop still comes after the step.
  - `a_part_that_fails_while_it_waits_is_still_an_asked_stop`: drives that panic when the test says so, a hanging step, a waiting stop: `h.ended().0` is true.

  In `core/src/ipc.rs`: `shutdown` without `wait` decodes to `wait: false`, with it to true, and a `wait` that is no boolean is an error.

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p fake-tools --test engine_wait`. Expected: the tests compile, and those that ask fail with `a step is running for`, since the field is not known yet.
- [ ] **Step 3: The request.** `shutdown` with `wait`, not `force`, and a running step adds an asker. The first one also makes `Leaving`, pauses the token, sets `parts.asked` and writes `a stop waits for the running steps of <jobs>`. With no running step it is today's stop at once.
- [ ] **Step 4: The places that hold.**
  - `hand` keeps the actions in `held` in place of a start, unless each of them is `VerifyFile`, `Eject` or `DeletePartialFile`. So `[DeletePartialFile, Remux]` is held. Of a held list nothing else in `hand` is done: no `ejecting` mark, no copy of tuning evidence.
  - `persist_transition` drops the job's entry in `held` where it takes the job out of `refeed`: unless the transition is `record_only` (3757). `rip_again` for a job with a held step changes no state and starts nothing, so its step must stay held.
  - `DiscToken::take` is false for a free token, unless `CHECK_HOLDER` asks, and `next_free` gives nothing. A holder still gives the token back.
  - `grant_next` returns at once, as with `quiet`.
- [ ] **Step 5: The end.** In `run`, after each message: with `leaving` and no worker that `is_running_step`, all askers get their `ok`, then `close_and_stop` with the first asker's reason. A step that a pulled disc left behind is no running step, as today, and `shut_down` waits for it.
- [ ] **Step 6: Taken back.** `Msg::Gone` removes the client's askers. With none left: the log line, `parts.asked` false, the token no longer paused, then the held actions whose generation is still the job's (`hand`), then the token's queue (`route_queue`), then `grant_next`.
- [ ] **Step 7: A forced stop** takes `leaving`: its askers go into `Quiet`, whose end answers them all. `held` is dropped. A stop from the console is a forced one already.
- [ ] **Step 8: Run** Step 2's command, `CARGO test --locked --offline -p lazymkv-core --lib ipc::`, and `CARGO test --locked --offline -p fake-tools --test engine_ipc --test engine_app`. Expected: PASS.
- [ ] **Step 9: Commit** `feat: a stop can wait for the step that runs`.

### Task 5: Answers that wait are kept

**Files:**
- Modify: `crates/engine/src/store.rs`, `crates/engine/src/file_phase.rs` (`SlotQueue` 66), `crates/engine/src/owner.rs` (`load` 2220, `restart` 2373, `deliver` 5512, `wait_for_slot` 5586, `save_refile` 6278, `close_and_stop`), `crates/engine/src/backup.rs` (151, tests)
- Test: `crates/fake-tools/tests/engine_wait.rs`, `store.rs`

**Interfaces:**
- Consumes: Task 4's waiting stop.
- Produces:
  - `store::KEPT_ANSWERS_FILE: &str = "kept-answers.json"`, `#[derive(Serialize, Deserialize)] pub(crate) struct KeptAnswer { pub job: String, pub event: Event }`
  - `Store::keep_answers(&self, answers: &[KeptAnswer]) -> io::Result<()>`; the file is `{"format": "lazymkv kept answers v1", "answers": [..]}`
  - `Store::take_kept_answers(&self) -> Result<Vec<KeptAnswer>, String>`: reads, deletes, then gives them; no file gives none; a file that can't be read or deleted is an `Err` for the log (WR-R19)

- [ ] **Step 1: Write the failing tests** in `engine_wait.rs`. `held_and_busy(tag)` gives a harness, a job A in the state the test needs, and a job B whose step `tag` is slow and holds the file phase's place.

```rust
#[test]
fn an_approval_given_while_it_waits_counts_after_the_restart() {
    let (h, a, _) = held_and_busy("Remux");
    let (c, id) = ask(&h);
    let mut other = Client::open(&h);
    other.snapshot();
    other.ok("review_action", json!({"job": a, "action": "approve"}));
    stopped(c, id);
    assert_eq!(h.state_of(&a), "NeedsReview", "it waited for its turn");
    assert!(h.data().join("kept-answers.json").exists());
    h.restart();
    h.wait("the approved job is filed", |h| h.state_of(&a) == "Filed");
    assert!(!h.data().join("kept-answers.json").exists());
    let approvals = |h: &Harness| h.transitions(&a).iter()
        .filter(|line| matches!(line.event, Some(Event::ReviewApproved { .. }))).count();
    assert_eq!(approvals(&h), 1);
    h.restart();
    assert_eq!(approvals(&h), 1, "an answer is given once");
}
```

  Of the same kind:
  - `a_retry_given_while_it_waits_counts_after_the_restart`, once for a job that failed in `Remux` and once for one that failed in `RunScan` with its disc still in the drive.
  - `a_filing_again_given_while_it_waits_is_carried_out`: a filed job of `common::filed_with_both_subtitles`, `refinalise` with one label while B runs. After the restart it is filed with the new answer, and the label is in `review-labels.json` once.
  - `a_forced_stop_keeps_the_approval_and_drops_the_filing_again`.
  - `an_answer_the_job_no_longer_takes_is_dropped`: the file names a discarded job, and one that does not exist: the engine starts, `job.log` of the first has `rejected ReviewApproved in Discarded`, and nothing else happens.
  - `a_damaged_file_does_not_stop_the_start`: `kept-answers.json` holds `{`: the engine starts, and `engine.log` names the file.

  In `store.rs`: what `keep_answers` writes, `take_kept_answers` gives once. An empty list writes no file and removes an old one.

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p fake-tools --test engine_wait an_approval`. Expected: FAIL at `kept-answers.json`.
- [ ] **Step 3: Write them down** in `close_and_stop` before the clients are closed, and in `run` where a failed part ends the loop: first each filing again in `refile_saves` is saved with `save_refile` (one that can't be saved is dropped with today's line), then `slot_events` in the order of the slot's queue (a new `SlotQueue::queued(&self) -> impl Iterator<Item = &str>`), with those in `placed`, then the token's queue without its arrivals. A file that can't be written is a line in the log.
- [ ] **Step 4: Give them again** at the end of `restart`, after the arrivals. A `Retry` goes as `retry` sends it: `deliver` for a job that failed in its disc phase, else `wait_for_slot`. `ReviewApproved` and `ReFinalise` go to `wait_for_slot`, the rest to `deliver`. A job that is not there, or whose state does not take the event (`reduce`), is dropped before it joins a queue, with `deliver`'s line.
- [ ] **Step 5: The backup** gets the file in its list (`backup.rs:151`) and in its test's `KEPT`, which then has 11 names: it is there exactly when a new version starts for the first time after an update that waited.
- [ ] **Step 6: Run** `CARGO test --locked --offline -p lazymkv-engine --lib store:: backup::` and `CARGO test --locked --offline -p fake-tools --test engine_wait --test engine_restart --test engine_refile`. Expected: PASS.
- [ ] **Step 7: Commit** `feat: answers that wait for their turn survive a stop`.

### Task 6: `lazymkvctl stop --wait`

**Files:**
- Modify: `crates/ctl/src/engine_cmds.rs` (34, 225 to 238, tests 1194), `README.md` if it lists `stop`
- Test: `crates/fake-tools/tests/ctl_engine.rs`

- [ ] **Step 1: Write the failing tests.** In the table at 1194: `["stop", "--wait"]` sends `{"force": false, "wait": true}`, and `["stop", "--wait", "--for", "update"]` the reason too. `stop` and `stop --force` send what they send today, without the key. The table compares standard error too (1217), so what it expects there gets the sentence below for the two rows. `stop --force --wait` is a usage error, exit 2: `argument --wait: not allowed with argument --force`. In `ctl_engine.rs`: with a slow step, `stop --wait` gives 0 after the step has ended, with nothing on standard output and this on standard error:

```text
lazymkvctl: lazymkv stops as soon as no step runs, which can take an hour or more. To take this back, end this command.
```

- [ ] **Step 2: Run** `CARGO test --locked --offline -p lazymkv-ctl --lib engine_cmds`. Expected: FAIL, `unrecognized arguments: --wait`.
- [ ] **Step 3: Implement.** The synopsis is `stop [--force | --wait] [--for restart|update]`. The line goes out before the request is sent.
- [ ] **Step 4: Run** Step 2's command and `CARGO test --locked --offline -p fake-tools --test ctl_engine`. Expected: PASS.
- [ ] **Step 5: Commit** `feat: lazymkvctl stop --wait`.

### Task 7: documents, review, ready

- [ ] **Step 1: Notes** in `docs/phase5/stopping-and-coming-back.md`: what was built, the exit codes, the rulings WR-R and WR-E, what "End" in Task Scheduler does (Task 2, Step 7), what CI measured, what is not known (below), and what the others take:
  - Pull request 3: `send_and_keep` for `new_version`.
  - Pull request 4, `setup stop`: `wait` over a connection that it holds and reads; it ends when Setup ends; it waits until **both** processes of `lazymkv-engine.exe` have ended, since the watcher also keeps the file open; an engine that crashes while a stop waits is started again by the watcher, so it asks again.
  - The app's status page: it starts no dead engine by itself, waits up to 30 seconds, and gets `engine_restarted` as a `notice` after its `hello`.
- [ ] **Step 2: Older documents.**
  - `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: 4.1 (the two processes, the watcher, the codes, `wait`), 4.5 (`shutdown` with `wait`; `kept-answers.json`; what a client that goes away does), 10 (a crash and a waiting stop at a restart, `VerifyFile`), 12 (the row `engine_restarted`, and that it is kept for the app). The phase table and PU-10's paragraph are left to the app design session, and so are the app design's 7.1, 7.3 and TC-21. That session gets a line in the shared notes.
  - `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`: 3.1 (the watcher's words), 3.8 (the waiting stop), 9.4 (`stop --wait`, line 903), the table of paths (`kept-answers.json`).
  - `docs/phase2/engine.md` (389): the event `engine_restarted`. `docs/phase5/app-engine.md` (75): its row in the table of events.
  - `docs/superpowers/specs/2026-12-29-installer-design.md`: 5.5 gets WR-R12 and WR-R18, 6.2 gets WR-R8 and that the sign-out is tried on the owner's PC with pull request 6 and not here, part 15 points to WR-R1 to WR-R21, and part 16 gets the answer about "End".
- [ ] **Step 3: A review of the whole branch** by a fresh Opus reviewer with this plan and the design's two parts. It builds nothing. Fix what is real.
- [ ] **Step 4:** Commit, push, CI green on three systems, the release's dry run with `smoke.ps1` among it. Then ask the owner to mark the pull request ready and to merge it.

## Overlaps with other pull requests

| Pull request | What meets |
|---|---|
| A slow answer to `review` no longer loses the connection (#141) | `crates/ctl`, but not `engine_cmds.rs` |
| FFmpeg in place of mkvmerge (#130) | None of this plan's files on 2026-12-29 |
| The menu runtime's step 5 (#133), the library sources (#116) | None of `crates/engine`; `packaging/release/` may meet in `smoke.ps1` |
| Rust 1.101.0 (#113) | Nothing here depends on it |
| The app's status page | It leaves out its own restart of a dead engine (the design, part 10) |

## What only GitHub's CI can check

- `native.rs` and `binary.rs`: code 3 from a real run, the refusals through a real watcher, the reason after giving up.
- What `schtasks /End` does to the second process.
- The real program ended from outside and started again (`smoke.ps1`).

**Not even CI can check,** so it is looked at on the owner's PC with pull request 6, in steps that are asked by name:

- What a sign-out and a restart of Windows do. Both processes should be told, and the watcher then ends by itself (WR-R5). Windows does not tell a console program that has loaded `user32` or `gdi32`, so this is expected and not proven.
- Whether Windows' own window about a crashed program can hold a crashed engine open. The watcher starts the next one only when the crashed one is really gone.
