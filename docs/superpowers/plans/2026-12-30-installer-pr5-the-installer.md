# The Installer, Pull Request 5: The Installer — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-30, to be built with subagents, one draft pull request and pushes to it. krcm0209/lazymkv#157, which it waited for, is on main since 2026-12-30 (`2db83769`).

**Goal:** Each run of the release workflow makes `lazymkv-<version>-setup.exe`, and installs, updates and removes lazymkv with it on a fresh Windows.

**Architecture:** One Inno Setup script takes the checked release tree as it is and calls the four `lazymkvctl setup` commands and `lazymkv.exe --install-tasks`. What decides something stays in Rust. Inno Setup can't wait for a program and keep a button alive, so `lazymkvctl` writes the answer of a long wait to a file, and the script shows a small window of its own meanwhile. A new job on GitHub's Windows runs the real thing in three parts beside each other.

**Tech Stack:** Inno Setup 7.1.1 (pinned by SHA-256), PowerShell 7 and UI Automation on `windows-latest`, Rust 1.100.1. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 4.2, 5, 7, 9.1, 13 and 16. Line numbers are those of main at `deb4cfe0`; "157" marks a file as krcm0209/lazymkv#157 leaves it.

## What the owner is asked

**1. GitHub.** One draft pull request from this branch with this plan and the code, and pushes to it as the tasks need CI. CI then downloads Inno Setup from its GitHub release (14 MB) and runs the made Setup on GitHub's own machines.

- **Recommended: yes.** Merging stays your word. Nearly all of this runs on Windows only, so without CI nothing here can be tried.
- *The other answer:* the script stays untried text until later.

**2. Three things that differ from the approved design.** Each is recommended as it stands here.

- **The last page (IN-R12).** The design says "Its window opens by itself." That is true only once the app has its set-up page, and never after an update. The page now says: "lazymkv is installed. You find it in the Start menu and as an icon beside the clock."
- **The README's warning text (IN-R24).** The design's 7.3 names buttons of Windows and is to be checked on real screens before it is merged. That is the proof on your PC, so the text comes with pull request 6. Until then the README says only that Windows warns.
- **Where somebody presses "Wait" (IN-R9).** Setup shows a small window of its own with "Not now", since its main window can't take a click while a program of ours runs.

**Good to know.** An older Setup over a newer version is refused in the code from the start. CI can try it only from the first real version on, since 0.0.0 refuses nothing (TS-R18). And "Administrator protection", a Windows 11 setting that is off by default, stays unsupported until you decide about it, as part 4's notes say.

Nothing here touches the mini PC. After the merge its next installation needs the Setup file, since `scripts/engine-task.ps1` is gone (IC-13).

## Global Constraints

- Begin only when krcm0209/lazymkv#157 is on main. Merge main into this branch first and look at every file named "157" again.
- Not built here: the proof on a real PC and the README's text of 7.3 (pull request 6), a signature, a version number, `CHANGELOG.md`, a pre-release.
- The Setup file is `lazymkv-<version>-setup.exe`. The program's folder is `C:\Program Files\lazymkv`, fixed. The Start menu entry is "lazymkv". `AppId` is `lazymkv` and never changes.
- Setup's exit codes: 0 done; 7 refused or busy, nothing changed; 100 the files are there, the tasks are not; 101 the files and tasks are there, the engine did not start. The uninstaller has only 0 and 1.
- Sentences, letter for letter. Those of `lazymkvctl setup` and `lazymkv.exe` are shown as they come and stand nowhere in the script.
  - The one page: "lazymkv will be installed for *account* on this PC. It starts by itself when you sign in. It also needs MakeMKV, a program of another maker. lazymkv shows you how to get it." Its button: "Install".
  - The lines: "Looking at this PC", "Stopping lazymkv", "Setting up the start at sign-in", "Starting lazymkv".
  - The box while a disc is in work: the sentence of `setup stop`, with "Wait" and "Not now", at a removal also "Stop now" with the second line "The disc in work is given up. You can put it in again later."
  - The waiting window: "lazymkv finishes the step it is at. Then the update goes on by itself. You can use this PC meanwhile." At a removal "the removal". Its button: "Not now".
  - The same window after "Stop now", without a button: "lazymkv gives up the disc and stops. This can take some minutes."
  - After "Not now": "Nothing was changed, and lazymkv goes on with the disc. Run this file again at any time." At a removal: "Nothing was removed, and lazymkv goes on with the disc."
  - Another folder: "lazymkv can only be installed in *folder*."
  - Broken off: "The update did not finish. Run this file again." Without an older version: "The installation did not finish. Run this file again."
  - The last page: "lazymkv is installed. You find it in the Start menu and as an icon beside the clock." With "lazymkv is still starting." after it when `setup start` says so. Its button: "Finish".
  - The last page after 100: what `lazymkv.exe` wrote, then "Run this file again." After 101: what `setup start` wrote.
  - The uninstaller's question: "Also delete your settings, lazymkv's list of discs, and the stored passwords?" and below it "Your movies and shows stay where they are in any case, and so do unfinished rips." "No" is chosen already.
  - A program of ours is missing at a removal: "A part of lazymkv is missing, so it can't be removed. Run its Setup again, then remove it."
  - A program of ours does not start, or ends with a failure and says nothing: "A part of lazymkv, *program*, could not run. Windows or a virus scanner may have blocked it." The code is in the log.
  - Both open at once: "lazymkv's Setup or its removal is open already. Finish that first."
- Setup never writes into the data folder. The script has no line that deletes with a wildcard, no `[UninstallDelete]`, no `[Run]` and no `[UninstallRun]`.
- `Get-ReleaseFiles` in `packaging/release/tree.ps1` stays the one list of files. The script names only the two programs it calls and the icon's.
- A silent run is always called with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`, and then it asks nothing. Without `/SUPPRESSMSGBOXES` Inno Setup itself shows a refusal in a box; that can't be changed, and the notes say it. Every sentence goes to the log, shown or not.
- Lines at most 120 columns. Scripts begin with a comment that says what they do and how they are called, as those of `packaging/release` do. PowerShell sets `$ErrorActionPreference = 'Stop'`, uses `-LiteralPath`, and checks each native program's exit code.
- Tests first: each is seen to fail for the stated cause. For the script that means: the step of the install test is pushed before the script's part, or with it and proved by breaking the script once (say which in the report).
- The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test file it names. Never `--workspace`, no release build, none below 15 GB of free disk. A reviewer builds nothing. The target folder is deleted after the merge.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up folders and names only.
- Subagents get a model by name: Sonnet for Tasks 2, 3, 4 and 10, Opus for Tasks 1 and 5 to 9 and for every review.
- What was read of Inno Setup's source and help is in the ledger folder, `inno-facts.md`, and of a busy engine in `busy-engine.md`. An implementer of Tasks 1 and 5 to 9 reads the one that concerns the task before writing.

## Review Focus

1. "Not now", X or Esc is pressed in the very second in which the engine has finished its step and stops: lazymkv runs afterwards in either case, and nobody finds it stopped the next day. (Tasks 2 and 8)
2. The account's name has a space or a letter outside ASCII, so Setup's temporary folder has too ("Jürgen und Anna"): every call with a path in it still works. (Tasks 6 and 8)
3. A file of lazymkv is held open, as by a virus scanner, while Setup replaces files: Setup ends with a code that is not 0, says that it did not finish, and the engine runs again. (Task 6)
4. Setup is started while the uninstaller is open, or the other way round: the second one refuses, and nothing is half installed. (Task 8)
5. Somebody deleted `lazymkvctl.exe` or the whole `bin` folder by hand and then removes lazymkv: a sentence, exit code 1, and Setup run again mends it. (Task 7)

## This plan's rulings (IN-R1 to IN-R28)

Rulings made while building are IN-E1 onwards, in the notes.

**What the design left open (its part 16)**

- **IN-R1.** Setup's window does not stay usable while it waits for a program: Inno Setup disables it for the whole call. So the long wait runs beside it (IN-R9). The short calls run the plain way, with a line that says what happens.
- **IN-R2.** Whether Inno Setup reads the output of `lazymkv.exe --quiet` is settled by a step of the install test: a stranger's task makes `--install-tasks` fail, and Setup's log has to hold its sentence. *If it does not:* `lazymkvctl setup` gets the words `tasks` and `tasks --remove`, which start `lazymkv.exe` and hand its sentence on, as the design's way out says.
- **IN-R3.** The uninstaller's exit code is 1 when nothing was removed and 0 otherwise. It ends before its last files are gone, so whoever waits for it looks at the folder.
- **IN-R4.** A busy engine is a prepared job whose next step asks a stand-in for `ffprobe`, 20 titles of 60 seconds each. No disc image, no drive, no MakeMKV.

**Setup**

- **IN-R5.** `lazymkvctl.exe` is unpacked into Setup's own temporary folder, right before it is used. When Setup is raised, ordinary programs may only read there, so it is as safe as Setup itself.
- **IN-R6.** Everything before the first change happens in `PrepareToInstall`, since only a refusal there gives code 7. Every exception in it becomes a text. Otherwise a silent Setup would end with 1 and one with a window would hang there.
- **IN-R7.** The installed version is read from Setup's own entry in Windows' list of apps (`HKLM64`, `DisplayVersion`) and given to `setup check --installed`. No entry, no `--installed`.
- **IN-R8.** One procedure, `StartAgain`, runs `setup start` hidden when a stop was asked for and lazymkv was not installed after it. It is called at each refusal after the stop, and in `DeinitializeSetup`, which always runs. Its answer goes to the log only. When `setup stop` says 3, nothing was stopped, so nothing is started either. It can find an engine that is still ending: Windows then takes the start and does nothing, since the task's program still runs. So `setup start` starts the task a second time when such an engine is gone (Task 2).
- **IN-R9.** The long wait: the script starts `setup stop --wait … --answer FILE` without waiting for it and shows its own small window, which looks at FILE twice a second. "Not now" and X write `FILE.end`. After "Stop now" there is no way back, so the window has neither. `lazymkvctl` sees that within half a second and ends, its connection breaks, and the engine takes the stop back. *Not taken:* Windows' own calls for processes from the script. Their structures have to be padded by hand in Inno's language, and nothing tests them.
- **IN-R10.** `lazymkvctl` holds FILE open for itself while it runs and writes the code and the sentence at the end. A file that can be read and is empty means that it ended without an answer, and one that is not there after 30 seconds that it never began. Both count as failed.
- **IN-R11.** Files can't be cancelled while they are replaced (`AllowCancelDuringInstall=no`), since Inno Setup does not bring replaced files back. If a file can't be replaced, its own box says so; a silent Setup ends with 5, and the old engine is started again. That box also offers "Skip this file (not recommended)", which would leave an old file beside new ones. It can't be taken out, so the notes name it.
- **IN-R12.** The last page has one sentence that is true after an installation and after an update. The design's "Its window opens by itself" needs TC-5, which the app's set-up page builds. That pull request may put the sentence back; a line in the shared notes tells its session.
- **IN-R13.** After 100 and 101 there is no box: the last page shows the reason.
- **IN-R14.** `SetupLogging` and `UninstallLogging` are on. Setup leaves a log in the user's temporary folder, on this PC only, and so does a removal that was begun in Windows' list of apps. A removal that somebody starts by hand has one only with `/LOG`; Inno Setup has no setting for that.
- **IN-R15.** Setup and the uninstaller share one name in Windows (`SetupMutex`), so only one of them runs.
- **IN-R16.** English only, as the app. The style follows Windows' light or dark setting. The icon is the app's.

**Files**

- **IN-R17.** `retired.txt` only grows. The release job holds today's list against that of **every** earlier `v*` tag, not only the last: a user may update from any version, and the file is deleted at each installation anyway. Without a tag it says so and passes.
- **IN-R18.** Deleting a retired file can fail without a word. So Setup looks after it and writes a line to the log. It is no failure, since no program reads a file that its version does not know.
- **IN-R19.** `build.ps1` fails on any warning of Inno's compiler. The compiler itself can't be told to.
- **IN-R20.** Hidden files would be left out of a Setup without a word. The install test compares the installed folder with the list, so that shows.

**Removal**

- **IN-R21.** The order is: Inno's question, the look, our question, the stop, the tasks, `setup undo`, the files. Up to the tasks everything can still be broken off with nothing deleted.
- **IN-R22.** A silent removal of a busy lazymkv changes nothing and ends with 1.
- **IN-R23.** What `setup undo` could not delete is shown in a last box after the files are gone, and is in the log.

**The rest**

- **IN-R24.** The README's 7.3 comes with pull request 6 (see above).
- **IN-R25.** The self-test's row and the app no longer take the task `lazymkv-engine` for the engine's task. `lazymkvctl setup start` and the app's "Start lazymkv" still start it if it is the only one (SP-R4).
- **IN-R26.** The app design, its phase table and the PU-10 paragraph of the main design are not changed here. Their session gets a line in the shared notes.
- **IN-R27.** The folders below the program's folder are named in the script, so that the uninstaller also deletes an empty one that was there before, as after a removal that left a stranger's file. A test holds them against `Get-ReleaseFiles`.
- **IN-R28.** Inno Setup's protection against links (RedirectionGuard) stays on. Programs that Setup or the uninstaller starts have it too, so a link that an ordinary program made is an error for them. Somebody whose chosen folder lies behind such a link gets a removal that leaves the data folder as it is and says so. Known limit.

**Beside krcm0209/lazymkv#156** (FFmpeg takes mkvmerge's place): the lists come from `Get-ReleaseFiles`, so whichever is merged second has little to do. As long as no release is out, a file that goes needs no line in `retired.txt`.

## Files

| File | What |
|---|---|
| `packaging/installer/lazymkv.iss` (new) | The script: settings, files, the entry in the Start menu, the code |
| `packaging/installer/build.ps1` (new) | Gets Inno Setup, compiles the script, fails on warnings |
| `packaging/installer/install-test.ps1` (new) | The install test in three parts: `update`, `refused`, `window` |
| `packaging/installer/busy-job/{state.json,settings.json,ffprobe.cmd}` (new) | The job that keeps an engine busy |
| `packaging/release/retired.txt` (new, empty), `packaging/release/earlier.ps1` (new) | Files of earlier versions, and the look at the earlier tags |
| `packaging/release/{tree,assemble}.ps1`, `packaging/tools.json` | The rules for `retired.txt`; the Setup file as an asset; the pin `inno_setup` |
| `.github/workflows/release.yml` | The earlier tags, the test's second Setup, the job `install` |
| `crates/ctl/src/setup/{mod,answer}.rs` (`answer.rs` new) | `--answer FILE` |
| `crates/fake-tools/tests/busy_job.rs` (new), `tests/common/setup.rs` (new), `tests/setup_stop.rs` | The guard of the busy job, a shared helper |
| `crates/fake-tools/tests/scripts.rs` | The end of the task script's tests; tests over the new scripts' text |
| `crates/platform/src/{tasks,security}.rs`, `src/win/tasks.rs` | The earlier task no longer counts |
| `scripts/engine-task.ps1` | Deleted |
| `docs/phase5/installer.md` (new), older documents | Task 10 |

---

### Task 1: The busy job

A Setup test needs an engine that works for minutes on a PC without a drive. This comes first, because one point of it was only read and never tried: whether the engine's guard starts a `.cmd`.

**Files:**
- Create: `packaging/installer/busy-job/state.json`, `settings.json`, `ffprobe.cmd`; `crates/fake-tools/tests/busy_job.rs`; `crates/fake-tools/tests/common/setup.rs`
- Modify: `crates/fake-tools/tests/setup_stop.rs` (`setup_stop` and what it needs move to `common/setup.rs`)

**Interfaces:**
- Produces:
  - `pub fn setup_stop(h: &Rc<Harness>, words: &[&str]) -> (i32, String, String)` in `common::setup`
  - the job `0000000000000000000000000000c1c1-1` in the state `Inspecting`, whose files name `C:\lazymkv-ci\staging`, `C:\lazymkv-ci\library` and `C:\lazymkv-ci\ffprobe.cmd`
  - the keys of its 20 titles, `t01` to `t20`

The two small files, letter for letter:

```json
{
  "staging_root": "C:\\lazymkv-ci\\staging",
  "movies_root": "C:\\lazymkv-ci\\library",
  "keep_tuning_evidence": false,
  "tool_paths": { "ffprobe": "C:\\lazymkv-ci\\ffprobe.cmd" }
}
```

```bat
@"%SystemRoot%\System32\ping.exe" -n 61 127.0.0.1 >nul
@echo {"streams":[]}
@exit /b 0
```

- [ ] **Step 1: Write the failing tests** in `busy_job.rs`:

```rust
/// The record is made as the engine's own tests make one (`plan_of` and `record_of` in the engine's `pace/tests.rs`):
/// a plan over `corpus/scenarios/movie-direct/scan.txt`, whose first title is there 20 times with the keys t01 to t20,
/// `lookup_pending: false`, the state `Inspecting`.
/// With LAZYMKV_RENEW_BUSY_JOB=1 it writes the file instead of comparing it.
#[test]
fn the_busy_job_is_what_this_version_writes() {
    assert_eq!(on_disk("state.json"), serde_json::to_value(busy_record()).unwrap(), "{RENEW}");
}

#[test]
fn the_busy_jobs_settings_are_read_without_a_problem() {
    let (settings, problems) = Settings::from_json(&text_of("settings.json")).unwrap();
    assert_eq!(problems, []);
    assert_eq!(settings.tool_paths.ffprobe.as_deref(), Some(r"C:\lazymkv-ci\ffprobe.cmd"));
}

/// On Windows with the real ffprobe.cmd, elsewhere with fake-tool, which hangs in its place.
#[test]
fn the_busy_job_keeps_an_engine_at_work() {
    let (h, id) = laid_down(); // the files with the scratch folder's paths, 20 empty .mkv files, then h.restart()
    for _ in 0..2 {
        assert_eq!(setup_stop(&h, &[]).0, 3, "{}", h.job_log(&id));
        assert_eq!(h.state_of(&id), "Inspecting");
        thread::sleep(Duration::from_secs(5));
    }
    assert_eq!(h.ctl(&["cancel", &id]).0, 0);
    h.wait("the step ended", |h| h.state_of(&id) == "Failed");
    assert_eq!(setup_stop(&h, &[]).0, 0, "nothing holds it any more");
}
```

  `h.job_log` and `h.ctl` stand for what the tests beside it already do: reading `h.job_dir(&id)/job.log`, and a command as `ctl_engine.rs` gives one.

- [ ] **Step 2:** Run `CARGO test -p fake-tools --test busy_job --locked --offline`. Expected: the first two fail because the files are not there.
- [ ] **Step 3:** Move the helper, write the three files (`state.json` with the variable), and run again, with `--test setup_stop` too. Expected: pass.
- [ ] **Step 4:** Commit and push. Expected in CI on Windows: `the_busy_job_keeps_an_engine_at_work` passes with the real `.cmd`. *If the guard can't start it:* the fixture uses `fake-tool.exe` as `ffprobe.exe` with an `ffprobe.json` beside it, and the package job builds it (`cargo build --locked --release -p fake-tools --bin fake-tool`) and adds it to the artifact of Task 6. That is a ruling IN-E.

```bash
git commit -m "test: a prepared job that keeps an engine busy for minutes"
```

---

### Task 2: `setup stop --answer FILE`, and a start behind an engine that ends

**Files:**
- Create: `crates/ctl/src/setup/answer.rs`
- Modify: `crates/ctl/src/setup/mod.rs` (`Command::Stop`, `run_stop`, `read_stop`, the module's own help text), `crates/ctl/src/setup/start.rs`
- Test: in both

**Interfaces:**
- Produces, for Task 8: `lazymkvctl setup stop [--wait|--force] [--remove] [--watch PID] --answer FILE`
  - FILE is made anew at the start and held open so that no other program can read it (on Windows `share_mode(0)`)
  - at the end it holds the exit code, a line feed, and the sentence, in UTF-8 without a byte order mark; the same sentence still goes to standard output
  - when `FILE.end` is there, the program ends within half a second with the code 1 and leaves FILE empty
- For `StartAgain`: `setup start` starts the task a second time, with 30 new seconds, if an engine ran at its first look and that engine then ended without a refusal of this start. Only once.
- `pub(super) struct AnswerFile` (`Answer` is taken in that module), with `fn open(path: &Path) -> Result<AnswerFile, String>`, `fn give(self, code: i32, sentence: &str)` and `fn end_asked(path: &Path) -> bool`

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn an_answer_is_the_code_and_the_sentence() {
    let scratch = Scratch::new("ctl-setup-answer");
    let file = scratch.0.join("Jürgen und Anna.txt");
    fs::write(&file, "of an earlier run, and longer than the new one").unwrap();
    let answer = AnswerFile::open(&file).unwrap();
    answer.give(3, "lazymkv is working on a disc.");
    assert_eq!(fs::read_to_string(&file).unwrap(), "3\nlazymkv is working on a disc.");
}

#[test]
fn a_program_that_ends_without_an_answer_leaves_an_empty_file() {
    // open over an old text, drop: the file is there and empty.
}

#[cfg(windows)]
#[test]
fn nobody_reads_an_answer_that_is_not_there_yet() {
    // open; fs::read(&file) fails with the error number 32; give; fs::read works.
}

#[test]
fn an_end_is_asked_for_by_a_file_beside_it() {
    // end_asked is false; write "<file>.end"; true.
}

#[test]
fn a_stop_takes_a_file_for_its_answer() {
    // read_stop(["--wait", "--watch", "7", "--answer", "a b.txt"]) has Some("a b.txt");
    // "--answer" without a word after it is an argument error, 2.
    // run ["setup", "stop", "--answer", file] on an idle PC: 0, and the file holds "0\nlazymkv has stopped."
}

#[test]
fn a_file_that_cannot_be_made_stops_nothing() {
    // --answer <a folder that is not there>/x.txt: the code 1, the sentence on standard output, no request sent.
}
```

  And in `start.rs`, with its `FakePc` and `Version`:

```rust
/// Windows takes the start of a task whose program still runs and does nothing.
#[test]
fn an_engine_that_was_still_ending_is_followed_by_a_new_one() {
    // an engine runs at the first look and answers nobody, is gone after three looks, and comes back only when the
    // task is started again: Runs, and start_engine was called twice
}

#[test]
fn a_new_engine_that_ends_is_not_started_again() {
    // no engine at the first look, one from the second on, gone after five: Failed, and start_engine was called once
}

#[test]
fn an_ending_engine_is_followed_by_one_try_only() {
    // as the first test, but nothing comes after the second start: Failed after 30 more seconds, two calls
}
```

- [ ] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline setup::`. Expected: errors, `answer` is not found. With that part in place, the first and the third test of `start.rs` fail: one call, not two.
- [ ] **Step 3: Implement.** `AnswerFile::open` comes before `--watch` and before the first request. The look at `FILE.end` runs on a thread of its own every 250 ms and ends the program as `--watch` does (`run_stop`'s `end`), so the engine sees the same broken connection. In a test that end can't be called; the engine's half is covered by `a_waiting_stop_that_ends_leaves_the_engine_running`.
- [ ] **Step 4:** Run again, expected: pass. Type-check Windows' half with `CARGO check -p lazymkv-ctl --tests --target x86_64-pc-windows-msvc --locked --offline` if the Mac can (a crate with C code may stop it; then CI is the check). Commit:

```bash
git commit -m "feat: setup stop writes its answer to a file, and setup start follows an engine that ends"
```

---

### Task 3: The end of the script's task

**Files:**
- Delete: `scripts/engine-task.ps1`
- Modify: `crates/platform/src/tasks.rs:303` (`state`), its comments at 78 and 596; `crates/platform/src/win/tasks.rs:568`; `crates/platform/src/security.rs:75-83` and its test at 318; `crates/fake-tools/tests/scripts.rs` (157); `.github/scripts/scope.sh` (157, the line with `scripts/engine-task.ps1`); `CONTRIBUTING.md` (157, the parts "The desktop app", "Build the release zip" and "Scripts you can ignore")

**Interfaces:**
- Produces: `TaskSet::state` looks at the set's own task only. `run_folder_sddl` is gone.

- [ ] **Step 1: Change the tests first.** In `win/tasks.rs`, `an_older_task_counts` becomes:

```rust
/// IN-R25: a removal of the installer's own task has to show, whatever an old script left.
#[test]
fn an_older_task_does_not_count() {
    let trial = Trial::protected();
    trial.make_earlier();
    assert_eq!(trial.tasks.state(TaskKind::Engine), Ok(TaskState::Missing));
    assert_eq!(trial.tasks.state(TaskKind::App), Ok(TaskState::Missing));
}
```

  A test for every system in `tasks.rs`, over stand-ins for `call` and `look`: with only the earlier task there, `state` gives `Missing` and `start` still starts the earlier one (SP-R4).
- [ ] **Step 2:** `CARGO test -p lazymkv-platform --features fakes --locked --offline tasks::`. Expected: the new test fails, `state` is `Ready`.
- [ ] **Step 3:** `state` asks for `self.task(kind)` alone. Delete the script, `run_folder_sddl` with its test, and in `scripts.rs` every test of the script, up to and including `a_copied_app_is_not_planted`, with the helpers that nothing else uses then. Four tests among them are not the script's and stay: `the_release_scripts_parse_without_errors`, `a_pinned_file_comes_from_a_good_kept_copy_or_from_its_address`, `the_platform_ignored_script_parses_and_runs_one_session_of_platform_tests` and `the_engine_ocr_trial_script_parses_sets_rten_num_threads_for_rows_and_prints_numbers_only`. CI's compiler names a helper that is left over. The file's header says what is left. In `scope.sh` the case names `scripts/box.sh` in its place.
- [ ] **Step 4:** `CONTRIBUTING.md`: the desktop app's paragraph ends after how it is built. A new program, tool or file of the menu runtime goes into `tree.ps1`, a new licence also into `assemble.ps1`'s list; nothing else has a list. "Scripts you can ignore" names `scripts/box.sh` and `scripts/phase0/`.
- [ ] **Step 5:** `git grep -n "engine-task"` names only: the historical notes and plans, `docs/phase5/*` and `docs/menu-agent/agent-harness.md` (Task 10), and the README (Task 10). Run `bash .github/scripts/scope.sh selftest`, the platform tests, and `CARGO test -p fake-tools --test scripts --locked --offline`. Expected: pass. Commit:

```bash
git commit -m "feat!: the maintainer's task script is gone, and its task no longer counts"
```

---

### Task 4: `retired.txt`

**Files:**
- Create: `packaging/release/retired.txt` (0 bytes), `packaging/release/earlier.ps1`
- Modify: `packaging/release/tree.ps1` (157), `.github/workflows/release.yml` (157, the job `package`), `crates/fake-tools/tests/scripts.rs`

**Interfaces:**
- Produces, in `tree.ps1`:
  - `Get-Retired([string]$File) -> string[]`: the lines, in order, without empty ones. It throws on a line that is not a plain path under `bin\`, `resources\`, `menu-runtime\` or `licenses\`: `*`, `?`, `/`, `:`, `"`, `{`, `..`, a space at either end, or the same line twice.
  - `Get-RetiredProblem([string[]]$Retired, [string[]]$Today, [string[]]$Earlier) -> string`: `''`, or the first of `retired.txt names <file>, which this release ships` and `an earlier release had <file>, which is neither in this one nor in retired.txt`. Paths are compared without regard to case, as Windows does.
- `earlier.ps1` takes no arguments. It fetches the `v*` tags (`git fetch --depth 1 origin '+refs/tags/v*:refs/tags/v*'`), reads `packaging/release/tree.ps1` and `packaging/tools.json` of each with `git show`, calls that tag's `Get-ReleaseFiles` in a scope of its own, and throws what `Get-RetiredProblem` finds, with the tag's name. Without a tag it prints `no earlier release` and passes.

- [ ] **Step 1: Write the failing tests** in `scripts.rs`, with `define_and_call` on Windows as the tests of `tree.ps1` beside them do:

```rust
#[cfg(windows)]
#[test]
fn a_file_that_a_release_no_longer_has_must_be_named() {
    let cases = [
        ("@()", "@('bin\\a.exe')", "@('bin\\a.exe')", ""),
        ("@()", "@('bin\\a.exe')", "@('bin\\a.exe', 'bin\\b.exe')",
            "an earlier release had bin\\b.exe, which is neither in this one nor in retired.txt"),
        ("@('bin\\b.exe')", "@('bin\\a.exe')", "@('bin\\a.exe', 'bin\\b.exe')", ""),
        ("@('bin\\b.exe')", "@('bin\\a.exe')", "@('bin\\B.exe')", ""),
        ("@('bin\\A.exe')", "@('bin\\a.exe')", "@()", "retired.txt names bin\\A.exe, which this release ships"),
    ];
    // for each: Get-RetiredProblem $retired $today $earlier prints the last column
}

#[cfg(windows)]
#[test]
fn a_line_that_is_no_plain_path_is_refused() {
    // each of: bin\*.dll, bin/a.exe, ..\a.exe, bin\..\..\a.exe, C:\a.exe, a.exe, "bin\a.exe ", {app}\a.exe, a line twice
}

/// On every system.
#[test]
fn the_release_job_looks_at_the_earlier_releases() {
    // the job `package` runs packaging\release\earlier.ps1 before the assembly; retired.txt is there
}
```

  `the_release_scripts_parse_without_errors` also takes `earlier.ps1`.
- [ ] **Step 2:** `CARGO test -p fake-tools --test scripts --locked --offline the_release_job`. Expected: fails, the job has no such step.
- [ ] **Step 3:** Write the functions, the script and the step. The comment above the step says what to do when it fails: add the line to `retired.txt`.
- [ ] **Step 4:** Run again, commit, push. Expected in CI: the Windows tests pass, and the job prints `no earlier release`.

```bash
git commit -m "feat: files that a release no longer has are named in one list"
```

---

### Task 5: The Setup file is built

Everything of the script but its code, so that the build is proved first.

**Files:**
- Create: `packaging/installer/lazymkv.iss`, `packaging/installer/build.ps1`
- Modify: `packaging/tools.json`, `packaging/release/assemble.ps1` (157: step 6, step 7, the header), `.github/workflows/release.yml` (157: the comments that count files), `crates/fake-tools/tests/scripts.rs`

**Interfaces:**
- Consumes: `Get-Pinned` (`archive.ps1`), `Get-Retired` (Task 4).
- Produces:
  - in `tools.json`: `"inno_setup": { "version": "7.1.1", "url": "https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe", "sha256": "8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0" }`
  - `build.ps1 -Tree <dir> -Version <version> -Out <dir> -Work <dir> [-Retired <file>]`, which writes `<Out>\lazymkv-<version>-setup.exe`. `-Retired` is `packaging/release/retired.txt` when it is left out.
  - the release's folder holds twelve files: eleven assets and `SHA256SUMS`

- [ ] **Step 1: Write the failing tests** in `scripts.rs`, on every system, over the text of the files:

```rust
#[test]
fn the_setup_script_deletes_nothing_by_a_wildcard() {
    // of lazymkv.iss without its comments:
    // no [UninstallDelete], [Run], [UninstallRun]; no "filesandordirs", "dirifempty", DelTree, "restartreplace";
    // no `*` or `?` in [InstallDelete] and in a line of [Code] with DeleteFile or RemoveDir;
    // in [Files] a `*` stands in one line only
}

/// IN-R27.
#[cfg(windows)]
#[test]
fn the_setup_script_names_each_folder_of_the_release() {
    // the names of [Dirs] are {app} and each folder that Get-ReleaseFiles' paths have, menu-runtime\java too
}

#[test]
fn the_setup_script_has_the_settings_that_the_plan_fixes() {
    // each `Name=Value` of the block below stands in [Setup], once
}

#[test]
fn the_setup_file_is_an_asset_of_the_release() {
    // assemble.ps1 calls build.ps1 after the signing step's line and before SHA256SUMS,
    // and names "lazymkv-$version-setup.exe" among the wanted assets
}
```

- [ ] **Step 2:** Run them. Expected: fail, the files are not there.
- [ ] **Step 3: Write `lazymkv.iss`.** `Version`, `Tree` and `Retired` come from the command line, and each that is missing is an `#error`. The settings:

```ini
[Setup]
AppId=lazymkv
AppName=lazymkv
AppVersion={#Version}
AppVerName=lazymkv {#Version}
AppPublisher=lazymkv
AppPublisherURL=https://github.com/krcm0209/lazymkv
VersionInfoVersion={#Copy(Version, 1, Pos("-", Version + "-") - 1)}
OutputBaseFilename=lazymkv-{#Version}-setup
SetupIconFile=..\..\crates\ui\assets\icons\app.ico
UninstallDisplayName=lazymkv
UninstallDisplayIcon={app}\bin\lazymkv.exe
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.22000
PrivilegesRequired=admin
DefaultDirName={commonpf64}\lazymkv
UsePreviousAppDir=no
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
DisableReadyMemo=yes
DisableFinishedPage=no
AllowCancelDuringInstall=no
CloseApplications=no
RestartApplications=no
RestartIfNeededByRun=no
SetupMutex=lazymkv-setup,Global\lazymkv-setup
SetupLogging=yes
UninstallLogging=yes
SolidCompression=yes
WizardStyle=modern dynamic
```

  The files, in this order, since a file that is unpacked early should come first:

```ini
[Dirs]
Name: "{app}"; Flags: uninsalwaysuninstall
Name: "{app}\bin"; Flags: uninsalwaysuninstall
Name: "{app}\resources"; Flags: uninsalwaysuninstall
Name: "{app}\menu-runtime"; Flags: uninsalwaysuninstall
Name: "{app}\menu-runtime\java"; Flags: uninsalwaysuninstall
Name: "{app}\licenses"; Flags: uninsalwaysuninstall

[Files]
Source: "{#Tree}\bin\lazymkvctl.exe"; Flags: dontcopy
Source: "{#Tree}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{commonprograms}\lazymkv"; Filename: "{app}\bin\lazymkv.exe"
```

  `[InstallDelete]` takes `retired.txt` by a loop of the preprocessor. A missing file gives no error by itself, so it is asked for first:

```ini
[InstallDelete]
#if !FileExists(Retired)
  #error the list of retired files is missing
#endif
#define RetiredFile
#define RetiredLine
#sub OneRetired
  #define RetiredLine = Trim(FileRead(RetiredFile))
  #if RetiredLine != ""
Type: files; Name: "{app}\{#RetiredLine}"
  #endif
#endsub
#for {RetiredFile = FileOpen(Retired); RetiredFile && !FileEof(RetiredFile); ""} OneRetired
#if RetiredFile
  #expr FileClose(RetiredFile)
#endif
```

  `[Messages]` gives the page and the buttons the sentences of the Global Constraints: `WizardReady=Install lazymkv`, `FinishedHeadingLabel=lazymkv`, `ClickFinish=` empty, `ConfirmUninstall=Remove lazymkv from this PC?`, `WindowsVersionNotSupported=lazymkv needs Windows 11 on a PC with a 64-bit Intel or AMD processor.` (Inno Setup shows this one for a wrong processor too, and then ends with 1), and `SetupAppRunningError` the sentence for both open at once, which is what `SetupMutex` shows. The settings' test holds these too. The page's own text needs the account's name, so it comes with the code (Task 6).
- [ ] **Step 4: Write `build.ps1`.** It reads the pin, takes the file with `Get-Pinned` into `-Work`, and installs it there without a trace: `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /PORTABLE=1 /CURRENTUSER /DIR=<Work>\inno`. What an earlier call put into `-Work` is used again. `ISCC.exe` must be in that folder and say `7.1.1`; the older one of GitHub's image is never called. It checks `-Retired` with `Get-Retired`, then calls `ISCC.exe --messages-jsonl --no-ide-signtools --output-dir=<Out> --define=Version=… --define=Tree=… --define=Retired=… lazymkv.iss`, with standard error in a file. It fails on an exit code other than 0, and on any line of that file with `"severity":"warning"`, which it prints. It ends with the made file's size.
- [ ] **Step 5:** `assemble.ps1` calls it with the checked tree after the line about signing. The comment there says the order of a later signature: the tree's programs, then Setup with `SignTool` (the design, 4.2). The list of wanted assets has eleven names, and the two counts in the comments change.
- [ ] **Step 6:** Commit and push. Expected in CI: the package job prints the Setup's size, and `lazymkv-release-dry-run` holds twelve files. Look into the job's log: no warning, and with the empty `retired.txt` the section `[InstallDelete]` is empty.

```bash
git commit -m "feat: the release has a Setup file"
```

---

### Task 6: Setup installs, updates, repairs and refuses

**Files:**
- Modify: `packaging/installer/lazymkv.iss` (`[Code]`), `.github/workflows/release.yml`, `crates/fake-tools/tests/scripts.rs`
- Create: `packaging/installer/install-test.ps1`

**Interfaces:**
- Consumes: `setup check`, `setup stop`, `setup start` (`docs/phase5/tasks-and-setup.md`), `lazymkv.exe --install-tasks --quiet`, the busy job (Task 1).
- Produces, in the script, for Tasks 7 to 9:

```pascal
function GetCurrentProcessId: DWORD; external 'GetCurrentProcessId@kernel32.dll stdcall';

{ Runs one of our programs hidden and waits. False when it did not start. Said is its output, lines joined by #13#10;
  where there is none and it failed, it is the sentence for a program that could not run. }
function RunOurs(const Exe, Words: String; var Code: Integer; var Said: String): Boolean;
{ Writes Text to the log, and shows it in a box unless this run is silent. }
procedure Say(const Text: String);
{ IN-R8. Does nothing when nothing was stopped. It shows the line "Starting lazymkv" meanwhile, up to 3 minutes. }
procedure StartAgain;
{ Stops lazymkv. '' when it has stopped, else the sentence to end with. }
function StopIt(const Removal: Boolean): String;
```

  `Ctl: String` is the program's path: in `{tmp}` for Setup, in `{app}\bin` for the uninstaller. `Quiet: Boolean` is `WizardSilent` or `UninstallSilent`, set at the start of each.
- Produces, in `install-test.ps1`, for Tasks 7 to 9:
  - its parameters: `-Setup <exe> -Update <exe> -Part update|refused|window -Out <dir>`; the version is read from the file's name
  - `Invoke-Setup [string]$Exe [int]$Code [string[]]$More`: the switches `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /LOG=<Out>\NN-setup.log`, 10 minutes at most; it returns the log's text, and any other code than `$Code` prints the log and throws
  - `Assert-Installed`, `Get-EngineStart` (`engine.started_unix` from `lazymkvctl status`), `Write-Step [string]$Text`
  - `Start-BusyJob` (lays the job down between `setup stop` and `setup start`, gives the files to Administrators as `busy-engine.md` says, and then calls `setup stop` once: any other code than 3 prints `engine.log` and throws), `Stop-BusyJob` (`cancel`, then `discard --yes`)

- [ ] **Step 1: Write the test's first two parts and the job.** The job `install` needs `package` and runs on `windows-latest` with a matrix over the parts (`fail-fast: false`, 30 minutes), so each part has a fresh Windows and they run beside each other. It downloads `lazymkv-release-dry-run` and `lazymkv-update-setup`, and uploads `-Out` as `lazymkv-install-<part>` whether or not it passed. `publish` needs it. The package job builds the second Setup with `build.ps1`, the same tree and a list with the one line `bin\retired-test.txt`, into a folder of its own, and uploads it as `lazymkv-update-setup` (1 day).

  The part `update`:

| # | Step | Expected |
|---|---|---|
| 1 | A stranger's task `lazymkv\theirs` is made with `schtasks.exe`. Setup | 100. The log has `something else: theirs` (IN-R2). All files are there, no task of ours |
| 2 | The stranger's task goes. Setup | 0 and `Assert-Installed` |
| 3 | `lazymkvctl settings set FILE`, where FILE holds `{"stall_timeout_s": 600}`. Setup again | 0. `settings.json` has the same SHA-256, `Get-EngineStart` is another |
| 4 | `licenses\SOURCES.txt` is held open by the test. Setup | 5. The log has "The update did not finish. Run this file again." The engine answers (Review Focus 3) |
| 5 | `setup stop`; `last-version.txt` gets `0.0.9`, a plain **file** `backups` is laid into the data folder, both owned by Administrators; `bin\retired-test.txt` is laid down. The second Setup | 101. The log has "could not be backed up". The retired file is gone |
| 6 | The file `backups` goes. The second Setup | 0. The same settings, exactly one file `backups\0.0.9-*.tar`, `last-version.txt` is this version |
| 7 | `lazymkvctl.exe` from the zip runs `setup check --installed <version>` | 0: no ordinary program can change the installed folder |

  The part `refused`. After each step the engine that answers is the one from before, by its process number and its start, and the program's files are unchanged:

| # | Step | Expected |
|---|---|---|
| 1 | Setup | 0 |
| 2 | Setup with `/DIR=C:\lazymkv-ci\elsewhere` | 7, "lazymkv can only be installed in C:\Program Files\lazymkv." |
| 3 | An earlier task `lazymkv-engine` whose program has `--data C:\lazymkv-ci\data`. Setup | 7, "This PC starts lazymkv with a data folder of its own." The test removes the task afterwards |
| 4 | Only if the version is not 0.0.0: `last-version.txt` gets `99.0.0`. Setup | 7, "lazymkv 99.0.0 was here before." With 0.0.0 the step prints that it was left out (TS-R18) |
| 5 | `Start-BusyJob`. Setup | 7. The log has "lazymkv is working on a disc." The job is `Inspecting`, `transitions.jsonl` has the same bytes |
| 6 | The same with `TMP` and `TEMP` set to `C:\lazymkv-ci\Jürgen und Anna` | 7, with the same sentence (Review Focus 2) |

  `Assert-Installed`: the folder holds exactly `Get-ReleaseFiles`, `unins000.exe` and `unins000.dat`; the Start menu entry leads to `{app}\bin\lazymkv.exe`; the two tasks of the folder `\lazymkv` are there and `lazymkv-engine` is not; Windows' list of apps has `DisplayVersion`; `lazymkvctl selftest` finds each tool in `resources` as `smoke.ps1` asks for it, with `start_at_sign_in` ok, and misses MakeMKV. The engine runs because its task started it.

  Text tests in `scripts.rs`: the job `install` runs each part that `install-test.ps1` knows and needs `package`; `publish` needs `install`; `the_release_scripts_parse_without_errors` takes the scripts of `packaging/installer`. It wants plain ASCII in them, so `install-test.ps1` makes the "ü" with `[char]0xFC`.
- [ ] **Step 2:** Commit and push. Expected in CI: `update` fails at step 1 with the code 0, and `refused` at step 2 with the code 0, since the script has no code yet.
- [ ] **Step 3: Write Setup's code.**
  - `CurPageChanged(wpReady)`: the page's text with `GetUserNameString`, and `WizardForm.AdjustLabelHeight` after it.
  - `PrepareToInstall`, all of it in `try … except`:
    1. the folder: `PathSame` of `WizardDirValue` and `{commonpf64}\lazymkv`;
    2. "Looking at this PC": `ExtractTemporaryFile('lazymkvctl.exe')`, then `setup check`, with `--installed` as IN-R7 says;
    3. "Stopping lazymkv": `StopIt(False)`, which runs `setup stop --watch <pid>`. Code 0 goes on; 3 gives the sentence (Task 8 adds the box); everything else gives the sentence after `StartAgain`.

    The lines are shown on a page from `CreateOutputMarqueeProgressPage`.
  - `CurStepChanged`: `ssInstall` notes that files have begun. `ssPostInstall`, with `WizardForm.StatusLabel`: the retired files that are still there go to the log (IN-R18); the tasks, where another code than 0 sets the exit code 100 and calls `StartAgain`; the start, where another code than 0 sets 101. Then the note that the installation finished.
  - `CurPageChanged(wpFinished)`: the last page's text (IN-R12, IN-R13).
  - `GetCustomSetupExitCode`: 0, 100 or 101.
  - `DeinitializeSetup`: when files had begun and the installation did not finish, the sentence by `Say`; then `StartAgain`.
- [ ] **Step 4:** Push until both parts pass. Expected at the end: each is green in under 10 minutes. The report has each step's time.
- [ ] **Step 5:** Break it once to see that the test sees: without the line that calls `--install-tasks`, step 2 of `update` must fail. Take that back.

```bash
git commit -m "feat: Setup looks, stops, installs, makes the tasks and starts lazymkv"
```

---

### Task 7: The uninstaller

**Files:**
- Modify: `packaging/installer/lazymkv.iss`, `packaging/installer/install-test.ps1`

**Interfaces:**
- Consumes: Task 6's procedures; `setup check --remove`, `setup stop --remove`, `setup undo [--all]`, `lazymkv.exe --remove-tasks --quiet`; the lists in `crates/core/src/data_folder.rs`.
- Produces: the switch `/ALL` of the uninstaller; in `install-test.ps1` `Invoke-Remove [int]$Code [string[]]$More` (as `Invoke-Setup`, then up to 60 seconds until no process `_unins.tmp` runs: the uninstaller's second half goes on after the first has given its code, and holds the shared name until its end) and `Assert-Removed [bool]$All`.

- [ ] **Step 1: Write the test's steps.** At the end of the part `update`:

| # | Step | Expected |
|---|---|---|
| 8 | Remove, without `/ALL` | 0 and `Assert-Removed $false`: no program folder, no Start menu entry, no entry in Windows' list, no task of ours, no folder `\lazymkv` in Task Scheduler, no process of lazymkv, no `C:\ProgramData\lazymkv-app`. The data folder's `settings.json` has the same SHA-256 |
| 9 | Setup | 0, and `lazymkvctl settings get` still gives 600 |
| 10 | Two made-up passwords are stored with `lazymkvctl secret set NAME`, which reads each from its standard input. `theirs.txt` is laid into `{app}\bin` and into the data folder, the latter owned by Administrators. Remove with `/ALL` | 0. Both files are there with their folders, nothing else of either folder is, and `cmdkey /list` names no `lazymkv:` |
| 11 | Setup, with both files still there | 0, and beside the list the folder holds only the stranger's file |
| 12 | Both files are deleted. Remove with `/ALL` | 0 and `Assert-Removed $true`: neither the program's folder nor the data folder is there (IN-R27) |

  At the end of the part `refused`:

| # | Step | Expected |
|---|---|---|
| 7 | Remove, while the busy job works | 1. Nothing is removed, the same engine answers (IN-R22) |
| 8 | `Stop-BusyJob`. `bin\lazymkvctl.exe` is deleted. Remove | 1, "A part of lazymkv is missing" (Review Focus 5) |
| 9 | Setup, then remove with `/ALL` | 0 and 0, `Assert-Removed $true` |

- [ ] **Step 2:** Push. Expected: step 8 of `update` and step 7 of `refused` fail.
- [ ] **Step 3: Write the code** (IN-R21):
  - `InitializeUninstall`: the shared names: `CheckForMutexes` with both, then `CreateMutex` once for each, since it takes one name. If one is taken, the sentence, and False.
  - `CurUninstallStepChanged(usAppMutexCheck)`: `lazymkvctl.exe` and `lazymkv.exe` are both there, or the sentence and `Abort`; `setup check --remove`, code 1 gives its sentence and `Abort`; then the question, `SuppressibleMsgBox(…, mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO)`. A silent run takes `/ALL` for "Yes" and nothing else, by a loop over `ParamStr`.
  - `usUninstall`, with `UninstallProgressForm.StatusLabel`: `StopIt(True)`; `--remove-tasks --quiet`; `setup undo`, with `--all` after "Yes". If one of the first two fails: its sentence, `StartAgain`, `Abort`. The lines of `setup undo` are kept.
  - `usPostUninstall`: the kept lines, by `Say`, if its code was not 0.
- [ ] **Step 4:** Push until green, then break it once: without `--remove-tasks`, step 8 of `update` must fail. Take that back.

```bash
git commit -m "feat: the uninstaller stops lazymkv, removes the tasks and asks about the settings"
```

---

### Task 8: The wait for a disc in work

**Files:**
- Modify: `packaging/installer/lazymkv.iss` (`StopIt`), `packaging/installer/install-test.ps1` (the part `window`), `.github/workflows/release.yml` (the matrix)

**Interfaces:**
- Consumes: `--answer` (Task 2), `Start-BusyJob` and Task 6's procedures. `.github/scripts/app-start.ps1` (157) shows how a button is pressed through UI Automation and how a picture is taken on this runner.
- Produces:
  - in the script: `function WaitForStop(const Words, Text: String; const MayEnd: Boolean; var Code: Integer; var Said: String): Boolean;` False when "Not now" was pressed. Without `MayEnd` the window has no button and can't be closed
  - in `install-test.ps1`, for Task 9: `Start-Window [string]$Exe` (starts it with `/LOG` alone), `Wait-Window [string]$Text`, `Read-Window`, `Push-Button [string]$Name`, `Save-Picture [string]$Name`, each with 60 seconds at most, and with a picture when it fails

- [ ] **Step 1: Write the part `window`,** all of it with `TMP` and `TEMP` set to `C:\lazymkv-ci\Jürgen und Anna` (Review Focus 2). Where a line of `engine.log` is expected, it is one that was not there before the step:

| # | Step | Expected |
|---|---|---|
| 1 | Setup, silent. `Start-BusyJob`. Setup with its window, "Install" | The box with the sentence of `setup stop`, "Wait" and "Not now" |
| 2 | "Not now" | Setup shows the sentence. "Cancel" ends it with 7. The same engine works on |
| 3 | Again, and "Wait" | The waiting window with its text and "Not now". `engine.log` has "a stop waits for the running steps" |
| 4 | Meanwhile a second Setup and the uninstaller are started, both silent | Each ends with another code than 0. The first goes on waiting (Review Focus 4) |
| 5 | "Not now" | `engine.log` has "the stop was taken back". Setup ends with 7. The same engine works on |
| 6 | Again to the waiting window, then the process that runs Setup's script is ended from outside: the `.tmp` program that the Setup file started, not the Setup file itself | Within 10 seconds the stop is taken back and no `lazymkvctl.exe` runs. The same engine works on |
| 7 | Again to the waiting window. The test cancels the job | The window closes by itself, and Setup goes on to its last page: 0 |
| 8 | `Start-BusyJob` and again to the waiting window. The test cancels the job and presses "Not now" at once | Setup ends with 7, or has gone on already to its last page. In both cases an engine answers within a minute (Review Focus 1) |

- [ ] **Step 2:** Push. Expected: step 1 fails, no box comes.
- [ ] **Step 3: Write the box and the waiting window.** In `StopIt`, on code 3 of a run that is not silent:
  - Setup: `TaskDialogMsgBox('lazymkv is working on a disc', <the sentence>, mbConfirmation, MB_OKCANCEL, ['Wait', 'Not now'], 0)`. The uninstaller: `MB_YESNOCANCEL` with `['Wait', 'Stop now'#10'The disc in work is given up. You can put it in again later.', 'Not now']`. Esc and X are "Not now" in both, and so is the answer 0.
  - "Wait" is `WaitForStop` with `--wait`. "Stop now" is `WaitForStop` with `--force`, its own text and no way back: that can take six minutes, and the disc is given up from the first second on.

  `WaitForStop` needs two more of Windows' functions. Its state is in global variables, since the timer's procedure has only Windows' own parameters (`CodeDll.iss` among Inno Setup's examples has the form):

```pascal
function SetTimer(Wnd: HWND; Id: UINT_PTR; Elapse: UINT; Proc: NativeInt): UINT_PTR; external 'SetTimer@user32.dll stdcall';
function KillTimer(Wnd: HWND; Id: UINT_PTR): BOOL; external 'KillTimer@user32.dll stdcall';
```

  1. A name for FILE that this run has not used. `Exec(Ctl, 'setup stop ' + Words + ' --watch ' + <pid> + ' --answer "' + FILE + '"', '', SW_HIDE, ewNoWait, …)`. When it does not start, the sentence for that comes at once and no window.
  2. A form from `CreateCustomForm`, with the text in a `TNewStaticText` and the one button. `ShowModal`, and `SetTimer` every 500 ms.
  3. Each tick: `LoadStringsFromFile(FILE)` works when the program has ended. The first line is the code, the rest the sentence. No line at all, or no FILE after 30 seconds, is the code 1 with "lazymkv did not say whether it stopped." The form closes.
  4. "Not now" and X write `FILE.end`, turn the button off, and let the timer go on until FILE can be read, 15 seconds at most. Whatever FILE then says, the result is "Not now", and `StartAgain` follows, since the engine may be ending in that very second (Review Focus 1). `setup start` copes with one that still ends (Task 2).
  5. `KillTimer` in `finally`.
- [ ] **Step 4:** Push until green, twice in a row. Step 8 does not meet the moment each time; what it leaves to chance is held by Task 2's tests. The report says which way it went.

```bash
git commit -m "feat: Setup and the uninstaller wait for a disc in work, and can be told not now"
```

---

### Task 9: The pages and boxes

What nobody sees in a silent run.

**Files:**
- Modify: `packaging/installer/install-test.ps1` (the part `window`), `packaging/installer/lazymkv.iss` where the pictures show a fault

**Interfaces:**
- Consumes: Task 8's functions for windows.

- [ ] **Step 1: Write the steps,** the first two at the beginning of the part, the others at its end:

| # | Step | Expected |
|---|---|---|
| a | Setup with its window on a PC without lazymkv | One page with the text of the Global Constraints and the runner's account in it, "Install", no "Back" |
| b | "Install" | The last page's sentence and "Finish"; then 0. The app's icon program runs, and no window of it |
| c | `Start-BusyJob`. The uninstaller with its window | "Remove lazymkv from this PC?"; "Yes". Then both sentences of our question, and "No" has the focus |
| d | Enter | The box with "Wait", "Stop now" and "Not now" |
| e | "Not now" | The sentence, and nothing is removed: the same engine works on |
| f | Again to the box, and "Stop now" | The window without a button, with its own text, then the last box: removed. `Assert-Removed $false`, and the settings are there |

  A window's text is read from its elements' names, which is also what a screen reader gets. Each button of ours must be reachable with Tab, and Enter must press the one with the focus. Each new page and box gets a picture.
- [ ] **Step 2:** Push. Look at every picture yourself: nothing cut off, nothing overlapping, the text readable in the window's size, the icon there. Hand the first page, the box, the waiting window and the last page to the controller for the owner.
- [ ] **Step 3:** Mend what they show. Expected at the end: `window` is green, twice in a row. A step that fails now and then is a fault of the test and gets a wait for the thing itself, never a longer sleep.

```bash
git commit -m "test: Setup's pages and boxes, pressed as a user would"
```

---

### Task 10: Documents

**Files:** as named. Short sentences, no claim that nobody has seen. What runs in CI "is tried on GitHub's Windows"; nothing says that it was tried on a real PC.

- [ ] **Step 1:** `docs/phase5/installer.md` (new), as `docs/phase5/tasks-and-setup.md` is built: what is built; the one sequence with its exit codes; the wait with `--answer` and `FILE.end`; how the Setup file is built and how Inno Setup is raised to a new version (pin, `inno-facts` to look at again, the install test); `retired.txt`; the install test's three parts; the busy job and how it is renewed; the rulings IN-R1 to IN-R28 in a line each and IN-E; known limits; what only a real PC shows; what pull request 6 takes: the proof of 9.2 and the README's 7.3 with the line of the release notes that points to it.

  Known limits to name: the last page does not say that the window opens (IN-R12); an engine that refuses its data folder still says so in the words it has today; a failed update leaves old and new files side by side until Setup runs again; `/LOADINF` and other switches of Inno Setup that a caller can give; "Skip this file" (IN-R11); no log of a removal started by hand (IN-R14); links that ordinary programs made (IN-R28); a wrong Windows or processor ends with 1 and not 7; the refusal of an older Setup was not tried yet; Administrator protection; Setup run as SYSTEM by a deployment tool.
- [ ] **Step 2:** `README.md` (157): the rows and the first three steps.
  - "Desktop app": it is installed by Setup; no set-up page yet, so settings are made with `lazymkvctl`.
  - "Download": not yet; until the first release you make the Setup file yourself.
  - "Start at sign-in": "**Built, tried on GitHub's Windows only.** Setup sets it up."
  - "Getting started" 1: the workflow's artifact holds `lazymkv-<version>-setup.exe`. In one line: the zip beside it is for people who want no installer, and has no start at sign-in.
  - 2: "Run it. Windows warns you first, since lazymkv is not signed, and asks whether it may make changes. Then click **Install**." lazymkv runs from then on and starts when you sign in.
  - 3 goes, and "In a second elevated PowerShell" (157, line 218) becomes "In an elevated PowerShell". The commands after it begin with `cd 'C:\Program Files\lazymkv\bin'`. Step 7's sentence about the last check that fails goes.
  - A line on removal: in Windows' settings under "Installed apps".
- [ ] **Step 3:** The other documents:

| Document | Change |
|---|---|
| `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, D17 | Inno Setup and the file's name. Row 5a of the phase table is the app design session's |
| The phase 2 design, 11.5, 11.6, P24 | Setup beside the zip; the order of signing |
| The installer's design, 4.2, 5.1, 5.3, 5.5, 5.7, 7.3, 9.1, 16 | "As built" notes, the last page and 7.3 among them |
| `docs/phase5/{app-shell,app-engine,app-status,tasks-and-setup}.md` | The points that waited for pull request 5 |
| `docs/menu-agent/agent-harness.md` | The uninstaller does the removal; line 121 names the installer in place of the script |
| `docs/privacy.md` | Setup connects to nothing; CI downloads Inno Setup; "the release zip" becomes "the release" where Setup has the same content; Setup's log stays on the PC |
| `SECURITY.md`, `ACCESSIBILITY.md` (157, lines 108 to 112) | "The engine's window has to stay open" and "The app's set-up and an installer are planned" are no longer true as they stand. Setup runs with administrator rights, what it checks before; Setup's windows were read through UI Automation, by no screen reader |
| `CONTRIBUTING.md` | "Build the release zip" also builds Setup; a file that goes needs a line in `retired.txt`; the artifact of the install job |
| `docs/ci.md` | The job `install`, its three parts and times; Inno Setup among the kept downloads |

- [ ] **Step 4:** `CARGO test -p fake-tools --test scripts --locked --offline`, `bash .github/scripts/scope.sh selftest`, and each relative link of the changed documents leads somewhere. Expected: pass. Commit:

```bash
git commit -m "docs: the installer"
```

---

## After the last task

- One review of the whole branch on Opus, with this plan, the design and the Review Focus. Then one round of fixes.
- The pull request leaves draft only when the owner says so, and it is merged on the owner's word.
- A line in the shared notes for the app's design session: TC-5 and the last page's sentence (IN-R12), D17's row 5a, the app design's 7.1.

## What pull request 6 takes

- The proof on one real PC (the design, 9.2), each step asked by name: the browser's and Windows' warnings word by word, an installation over the script's, the start at sign-in with the account named by number, an update during a real rip, a removal.
- What CI can't show: the question for administrator rights and the account behind it, a second account at the desktop, `menu-remove` with the user's ordinary rights after a real removal, a screen reader over Setup's windows.
- The README's text of 7.3, and the line of the release notes that points to it.
