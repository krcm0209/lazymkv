# The Installer, Pull Request 4: Tasks and the Set-up Commands — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** waits for the owner's approval.

**Goal:** Everything that Setup and the uninstaller will ask lazymkv's own programs to do is there and tested, before the Setup file itself is built: look before anything changes, stop, make and remove the tasks, start, and clean up.

**Architecture:** The decisions are plain Rust over a trait, `SetupPc`, that stands for the PC. A stand-in plays the PC in table tests on three systems. The Windows half behind the trait is thin and is tested on GitHub's Windows. The tasks and their folder are made and removed through Task Scheduler's own interface, which `task_service.rs` already calls for one step.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate. One more feature of `windows-sys`, `Win32_System_RemoteDesktop`.

**Spec:** `docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 5.3 to 5.7 and 6.5, and parts 8, 13 and 16 where they speak of them. The line numbers are those of main at `e29f7cb9`.

## What the owner is asked

**GitHub.** One draft pull request from this branch with this plan and the code, and pushes to it as the tasks need CI.

- **Recommended: yes.** Merging stays your word. More of this pull request than of the three before runs on Windows only.
- *The other answer:* everything stays on the Mac until it is finished, and Windows is met only at the end.

Nothing here touches the mini PC.

## Global Constraints

- Not built here: the Inno script, `retired.txt`, the end of `scripts/engine-task.ps1`, the self-test's row for the older task name, CI's install job, the README (all pull request 5). Nothing is tried on the mini PC (pull request 6).
- `lazymkvctl setup` is for the installer. It is left out of the README's table and has one line in `--help`: `  setup check|stop|start|undo      for the installer`.
- Its exit codes: 0 done; 1 refused or failed, with the sentence on standard output; 2 wrong arguments; 3 lazymkv is working on a disc (`stop` alone); 4 not on Windows.
- Sentences, letter for letter:
  - "lazymkv has to be installed by the account that uses it, and that account has to be an administrator. You are signed in as *A* and gave the password of *B*."
  - "lazymkv is installed for *A*. Sign in as *A* and remove it there first." For a removal: "lazymkv is installed for *A*. Sign in as *A* and remove it there."
  - "This PC starts lazymkv with a data folder of its own. Remove the task lazymkv-engine first."
  - "lazymkv *newer* was here before. This is *older*, and it may not be able to read your settings."
  - "lazymkv is working on a disc. It can finish the step it is at, and the update follows by itself. That can take an hour or more. Nothing is lost." For a removal "the removal" in place of "the update".
  - "lazymkv is installed, but it did not start." and "lazymkv is still starting."
  - "Windows does not let lazymkv remove the task *name*."
- Limits: 30 seconds for one call to Task Scheduler; 3 minutes for a start; 3 minutes without any answer from an engine that should stop.
- No program with raised rights deletes anything in the user's own folders. Nothing is deleted by a wildcard.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`), `// SAFETY:` at each `unsafe` block. All calls into Windows stay in `crates/platform/src/win`.
- Tests first: each is seen to fail for the stated cause. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- Windows' half is type-checked on the Mac with `CARGO check -p lazymkv-platform --tests --features fakes --target x86_64-pc-windows-msvc --locked --offline`, and runs in CI only.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. A reviewer builds nothing. The target folder is deleted after the merge.
- Tests on Windows make tasks, events and passwords only under names of their own (`test_name`), and remove them.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up folders and names only.
- Subagents get a model by name: Sonnet for Tasks 3, 4 and 8, Opus for Tasks 1, 2, 5, 6 and 7 and for every review.

## Review Focus

1. An update over SSH, where nobody is signed in on that connection while the app runs on the PC's own screen: the check passes, and the app ends. (Tasks 3 and 5)
2. Setup starts while the engine is itself just starting and answers nobody for two minutes: it is waited for and stopped, not taken for "not running". (Task 6)
3. A `start-refused.json` from last week lies in the data folder when the new engine is slow: the old reason is never shown as today's. (Task 6)
4. Only half of it is there: the user deleted one task by hand, only the script's task exists, or an installation broke off between two steps. The next installation and the removal both go through. (Task 2)
5. Names with letters outside ASCII, an account "Jürgen", and an `&` in a folder's name in a task: the sentences come out right and the task is still read. (Tasks 2 and 5)

## This plan's rulings (TS-R1 to TS-R30)

Rulings made while building are TS-E1 onwards, in the notes.

**Task Scheduler**

- **TS-R1.** Making, reading and removing a task, and everything about the folder, go through Task Scheduler's own interface. Starting a task and the look whether it is switched on stay with `schtasks.exe` as they are. Both fall back to the earlier task since the app's status page (SP-R4), and that stays too.
- **TS-R2.** Only the codes 0x80070002 and 0x80070003 mean "not there". Every other failure is an error.
- **TS-R3.** `--install-tasks` looks at everything first: the data folder of the earlier task, then the folder. Up to there nothing is changed. Then come the folder, the app's task, the engine's, and at last the removal of the earlier one.
- **TS-R4.** A folder is ours if Administrators or Windows own it and an ordinary program of the user may not write to it. This is judged by rights, as for the programs' folder (W17), and not by comparing texts, since Windows writes such texts anew in its own way.
- **TS-R5.** Something else in the folder stops an installation only if the folder has to be made anew.
- **TS-R6.** The removal takes the app's task, the earlier one, the engine's, and then the folder. If it has to stop, the engine's task is the one most likely still there, and Setup can start the engine again. A folder that holds something of somebody else stays, and that is no failure: nothing of lazymkv is left in it.
- **TS-R7.** Any `--data` in the earlier task's arguments counts, however it is written.
- **TS-R8.** Whether a task that leaves out administrators can be removed is not known. CI answers it. If Windows refuses, the sentence of the Global Constraints is the error, with Windows' code after it.

**`lazymkv.exe` and `--quiet`**

- **TS-R9.** With `--quiet` and one of the two task words, every refusal goes to standard output and no box is shown. That includes the missing rights and an argument it does not know. `--quiet` alone stays what it is: only the icon.
- **TS-R10.** A test reads the sentence through a pipe from the real program. That a program with a window can write to a pipe is then shown. Whether Inno Setup reads it is seen in pull request 5, and the design's way out (part 16) stays open.

**The app's event "close"**

- **TS-R11.** The event is `Global\lazymkv-app-close`, not `Local\` as the other two names. Windows keeps `Local\` names apart for each session, so a Setup over SSH would never reach the app on the screen.
- **TS-R12.** Only administrators may set it. If another program has taken the name, the app starts all the same, writes one line to `app.log`, and can then only be ended by hand.
- **TS-R13.** The app ends at once and asks nothing. What was typed into a page and not saved is lost, as with Windows' own shutdown.

**`lazymkvctl setup`**

- **TS-R14.** Who is signed in is the user of Setup's own Windows session. The design speaks of the desktop's process, but Windows may not let another account look at it, which is just the case in question. If the session has no user, or Windows does not answer, the check passes. Cost: on a PC with a broken session service, the wrong account is not noticed.
- **TS-R15.** Whose the tasks are is read from the account that the task runs as. An account counts as gone only when Windows says that there is no such one. If Windows can't tell, as with a domain that is away, it counts as there, and the sentence shows its number.
- **TS-R16.** The check before a removal asks two things only: administrator rights, and whose the tasks are.
- **TS-R17.** The look at the data folder happens while the engine still writes there. A file or folder that is gone between two looks is no reason to refuse. At the engine's own start it stays one, as today.
- **TS-R18.** The installed version comes from Setup, as `--installed VERSION`: Setup finds it in its own entry in Windows' list of apps. The last version that used the data folder is read from `last-version.txt`. A build without a number (0.0.0) refuses nothing and is refused by nothing.
- **TS-R19.** Whether an engine or an app runs is told by the programs' names in Windows' list of processes, in all sessions. So the watcher counts too, which keeps the engine's file open.
- **TS-R20.** `setup stop` asks again every half second until no engine runs. So it also stops an engine that was still starting, or that the watcher started again.
- **TS-R21.** An update tells the engine `update`, which makes the app say "lazymkv is being updated". A removal gives no reason.
- **TS-R22.** `--watch PID` names Setup's process. When that ends, `setup stop` ends at once, its connection closes, and the engine takes the waiting stop back (WR-R16).
- **TS-R23.** `setup start` takes the reason from `start-refused.json` only if its time is not before this start. An engine of another version that answers is a failure.

**Removal**

- **TS-R24.** `menu-remove` gives each step that can fail its own exit code, 10 to 18, in place of 1. The codes 2 and 4 stay. This changes a documented table.
- **TS-R25.** `menu-remove --runs` deletes only the runs' folders. So `setup undo --all` starts it twice, and one failure does not hide the other.
- **TS-R26.** If agent mode was never used and the start with ordinary rights fails, as over SSH, nothing is said about it. A look whether its two folders are there decides.
- **TS-R27.** The list of what lies in the data folder is one constant in `core`. The test kit holds it against the folder at the end of **every** test that runs an engine, which is more than the one long run the design asks for.
- **TS-R28.** `setup undo` does nothing while an engine or an app runs, and deletes nothing in a folder that the engine or the app would refuse.
- **TS-R29.** What the user gets to read is one line for each thing left, with its place.

**Documents**

- **TS-R30.** The app design's 7.1 and 7.3 are not changed here, though the design's part 13 says so. Its own session keeps that document, as with pull requests 2 and 3, and gets a line in the shared notes.

## Files

| File | What |
|---|---|
| `crates/platform/src/win/task_service.rs`, `src/tasks.rs`, `src/win/tasks.rs`, `src/security.rs`, `src/win/host.rs` | Task Scheduler's interface, the folder, the order of the steps |
| `crates/ui/src/{start,app,demo}.rs`, `crates/ui/tests/quiet.rs` (new) | `--quiet`, the event "close" |
| `crates/platform/src/win/instance.rs` | the event "close" |
| `crates/platform/src/setup.rs` (new), `src/win/setup.rs` (new), `src/fakes.rs` | `SetupPc`, the real one, the stand-in |
| `crates/platform/src/win/{folder,creds,mutex}.rs` | a look at a folder that changes nothing; all stored passwords; accounts |
| `crates/ctl/src/setup/{mod,check,stop,start,undo}.rs` (new), `src/{lib,main,peer}.rs` | the four commands |
| `crates/ctl/src/menu_remove.rs` | `--runs`, the exit codes |
| `crates/core/src/data_folder.rs` (new), `src/new_version.rs` | the list, comparing two versions |
| `crates/engine/src/testkit.rs` | holds the list against each run |
| `crates/fake-tools/tests/setup_stop.rs` (new), `menu_remove.rs`, `engine_native.rs` | tests with the whole engine |
| `packaging/release/smoke.ps1` | `setup check` once from the real tree |
| `docs/phase5/tasks-and-setup.md` (new), older documents | Task 8 |

---

### Task 1: Task Scheduler's own interface

**Files:**
- Modify: `crates/platform/src/win/task_service.rs`, `crates/platform/src/tasks.rs` (the trait, `answer_within`), `crates/platform/src/security.rs`, `crates/platform/src/win/host.rs:262` (`writable`)
- Test: in `task_service.rs`, on Windows

**Interfaces:**
- Produces, in `crate::tasks`:

```rust
/// What a folder in Task Scheduler is like.
pub(crate) struct TasksFolder {
    /// TS-R4.
    pub(crate) ours: bool,
    /// The names of all tasks in it, the hidden ones too, and of the folders.
    pub(crate) holds: Vec<String>,
}
/// Task Scheduler itself. A name is a path without the first backslash, such as `lazymkv\engine`.
pub(crate) trait TaskService {
    fn xml(&self, task: &str) -> Result<Option<String>, String>;
    fn register(&self, task: &str, xml: &str, sddl: &str) -> Result<(), String>;
    /// Ok also when it is not there.
    fn delete(&self, task: &str) -> Result<(), String>;
    fn folder(&self, name: &str) -> Result<Option<TasksFolder>, String>;
    /// Err when there is one of that name.
    fn make_folder(&self, name: &str, sddl: &str) -> Result<(), String>;
    fn delete_folder(&self, name: &str) -> Result<(), String>;
}
```

  - `pub(super) struct Service;` in `task_service.rs` implements it. Each method runs one function of the same name of that file through `answer_within(LIMIT, …)`. Those functions are `pub(super)` and stay on the caller's thread, so a test can call them with ordinary rights.
  - `answer_within<T>` for any `T`; its text ends "…, so it is not known what came of it".
  - `pub fn tasks_folder_sddl(user_sid: &str) -> String` in `security.rs`: `O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;<user>)`.
  - `pub(super) fn descriptor_writable(descriptor: PSECURITY_DESCRIPTOR, rights: u32) -> io::Result<bool>` in `host.rs`, taken out of `writable`.

**What is known of the interface.** Entries count from 0; `IUnknown` has 0 to 2, `IDispatch` 3 to 6 (Wine's `taskschd.idl`, read 2026-12-30; Microsoft's pages for the parameters):

| Interface | Entries used |
|---|---|
| `ITaskFolder` | `get_Name` 7, `GetFolders(LONG, ITaskFolderCollection**)` 10, `CreateFolder(BSTR, VARIANT sddl, ITaskFolder**)` 11, `DeleteFolder(BSTR, LONG)` 12, `GetTask(BSTR, IRegisteredTask**)` 13, `GetTasks(LONG, IRegisteredTaskCollection**)` 14, `DeleteTask(BSTR, LONG)` 15, `RegisterTask` 16 (there), `GetSecurityDescriptor(LONG, BSTR*)` 18 |
| both collections | `get_Count(LONG*)` 7, `get_Item(VARIANT, T**)` 8, counted from 1 with a `VT_I4` |
| `IRegisteredTask` | `get_Name` 7, `get_Xml(BSTR*)` 20 |

`GetTasks` with 1 (`TASK_ENUM_HIDDEN`) gives the hidden tasks too. `CreateFolder` on a name that is there gives 0x800700b7.

- [ ] **Step 1: Write the failing tests** in `task_service.rs`, each under `test_name`, with a drop that removes what it made:

```rust
#[test]
fn what_is_not_there_is_no_error() {
    let folder = test_name("service-none");
    let task = format!(r"{folder}\engine");
    assert_eq!(Service.xml(&task), Ok(None));          // no folder either: 0x80070003
    assert_eq!(Service.xml(&folder), Ok(None));        // 0x80070002
    assert_eq!(Service.delete(&task), Ok(()));
    assert!(matches!(Service.folder(&folder), Ok(None)));
}

#[test]
fn a_folder_with_our_rights_is_ours() {
    let made = Made::folder("service-ours", &tasks_folder_sddl(&user()));
    let folder = Service.folder(&made.name).unwrap().unwrap();
    assert!(folder.ours && folder.holds.is_empty(), "{:?}", folder.holds);
    let again = Service.make_folder(&made.name, &tasks_folder_sddl(&user())).unwrap_err();
    assert_eq!(again, "CreateFolder failed with 0x800700b7");
}

#[test]
fn a_hidden_task_and_a_folder_are_listed() {
    // One task with <Hidden>true</Hidden> and one folder "inner" in it.
    assert_eq!(sorted(folder.holds), ["hidden", "inner"]);
}

/// The design, part 6.5, point 5: what the maker of a folder can still do once it was made anew.
#[test]
fn the_maker_of_a_folder_has_no_hold_on_the_new_one() {
    let name = test_name("service-maker");
    as_ordinary_user(|| make_folder_without_rights(&name)).unwrap();   // VT_EMPTY for the rights
    assert_eq!(owner_of_folder(&name), user(), "proves nothing: the folder is not the user's");
    assert!(!Service.folder(&name).unwrap().unwrap().ours);
    Service.delete_folder(&name).unwrap();
    Service.make_folder(&name, &tasks_folder_sddl(&user())).unwrap();
    let registered = as_ordinary_user(|| register(&format!(r"{name}\theirs"), &xml(), ""));
    assert_eq!(registered, Err("RegisterTask failed with 0x80070005".into()));
    assert_eq!(as_ordinary_user(|| delete_folder(&name)), Err("DeleteFolder failed with 0x80070005".into()));
    assert!(Service.folder(&name).unwrap().unwrap().ours);
}

/// TS-R8. CI says which of the two it is; the assertion then names that one (TS-E).
#[test]
fn a_task_that_leaves_out_administrators() {
    let made = Made::task("service-alone", "O:SYD:P(A;;FA;;;SY)");
    eprintln!("DeleteTask: {:?}", Service.delete(&made.task));
}
```

- [ ] **Step 2:** Type-check for Windows (Global Constraints). Expected: errors, `Service` is not found.
- [ ] **Step 3: Implement.** Name the entries of `FolderTable._between` that are used, and add tables for the two collections and `IRegisteredTask`, each with the compile-time check of its offsets that `FolderTable` has. A failure keeps its `HRESULT` until `is_not_there(code: i32) -> bool` has looked at it (TS-R2). `ours` is `owner_allowed(owner)` and not `descriptor_writable(…, FOLDER_WRITE_RIGHTS)`, over the text that `GetSecurityDescriptor(7)` gives (owner, group, list).
- [ ] **Step 4:** Type-check again, then commit and push. Expected in CI: the tests pass on Windows. If `as_ordinary_user` has no effect on these calls, the folder's owner says so. Then the maker's part is a `powershell.exe` started with `limited_token`, as a ruling TS-E.
- [ ] **Step 5:** Put CI's answer for the last test into its assertion, and commit:

```bash
git commit -m "feat: Task Scheduler's folder and tasks through its own interface"
```

---

### Task 2: The order of the steps, and `--quiet`

**Files:**
- Modify: `crates/platform/src/tasks.rs:111-137` and `:343` (`register`, `unregister`, `remove`), `crates/platform/src/win/tasks.rs` (`install`, `remove`, `register`), `crates/ui/src/start.rs`
- Create: `crates/ui/tests/quiet.rs`
- Test: in `tasks.rs` on every system, in `win/tasks.rs` on Windows

**Interfaces:**
- Consumes: `TaskService`, `TasksFolder`, `Service`, `tasks_folder_sddl` (Task 1).
- Produces:
  - `TaskSet::install(&self, specs: &[TaskSpec], service: &dyn TaskService) -> Result<(), String>` and `TaskSet::uninstall(&self, service: &dyn TaskService) -> Result<(), String>`, in place of `register` and `unregister`
  - `pub const DATA_OF_ITS_OWN: &str`, the third sentence of the Global Constraints
  - `pub(crate) fn text_of(xml: &str, parent: &str, name: &str) -> Option<String>`: the text of the first `name` right inside a `parent`, with `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&apos;` read back, built on the reader that `Switches::of` has
  - `pub(crate) fn other_data_folder(arguments: &str) -> bool` (TS-R7)

- [ ] **Step 1: Write the failing tests** in `tasks.rs`. The stand-in `Desk` implements `TaskService`, starts with the tasks and the folder it is given, and lists what really changed (a removal of what is not there is not listed):

```rust
const APP: &str = r"lazymkv\app";
const ENGINE: &str = r"lazymkv\engine";
const EARLIER: &str = "lazymkv-engine";

#[test]
fn a_first_installation_makes_the_folder_and_then_the_tasks() {
    let desk = Desk::default();
    assert_eq!(install(&desk), Ok(()));
    assert_eq!(desk.changes(), ["make lazymkv", r"register lazymkv\app", r"register lazymkv\engine"]);
}

#[test]
fn an_update_makes_each_task_anew_and_takes_the_earlier_one_last() {
    let desk = Desk::with(&[APP, ENGINE, EARLIER]).ours();
    assert_eq!(install(&desk), Ok(()));
    let expected = [r"delete lazymkv\app", r"register lazymkv\app", r"delete lazymkv\engine",
        r"register lazymkv\engine", "delete lazymkv-engine"];
    assert_eq!(desk.changes(), expected);
}

#[test]
fn a_folder_of_somebody_else_is_emptied_and_made_anew() {
    let desk = Desk::with(&[APP, ENGINE]).theirs();
    assert_eq!(install(&desk), Ok(()));
    let expected = [r"delete lazymkv\app", r"delete lazymkv\engine", "delete-folder lazymkv", "make lazymkv",
        r"register lazymkv\app", r"register lazymkv\engine"];
    assert_eq!(desk.changes(), expected);
}

/// TS-R5.
#[test]
fn something_else_in_the_folder_matters_only_when_it_must_be_made_anew() {
    let desk = Desk::with(&[APP, r"lazymkv\backup"]).theirs();
    let error = install(&desk).unwrap_err();
    assert_eq!(error, r"the folder lazymkv in Task Scheduler is not lazymkv's own, and it holds something else: backup");
    assert_eq!(desk.changes(), [""; 0]);
    assert_eq!(install(&Desk::with(&[r"lazymkv\backup"]).ours()), Ok(()));
}

#[test]
fn an_earlier_task_with_a_data_folder_stops_it_before_anything_changes() {
    let cases = [("--no-window", false), ("", false), (r"--no-window --data D:\x", true),
        (r#"&quot;--data&quot; &quot;D:\a &amp; b&quot;"#, true)];
    for (arguments, refused) in cases {
        let desk = Desk::with(&[APP]).ours().earlier(arguments);
        let expected = if refused { Err(DATA_OF_ITS_OWN.to_string()) } else { Ok(()) };
        assert_eq!(install(&desk), expected, "{arguments}");
        assert_eq!(desk.changes().is_empty(), refused, "{arguments}");
    }
}

/// Review Focus 4: whatever is left of an installation, both ways go through.
#[test]
fn half_an_installation_is_finished_or_removed() {
    for there in [&[][..], &[APP], &[ENGINE], &[EARLIER], &[APP, EARLIER], &[ENGINE, EARLIER]] {
        assert_eq!(install(&Desk::with(there).ours()), Ok(()), "{there:?}");
        let desk = Desk::with(there).ours();
        assert_eq!(uninstall(&desk), Ok(()), "{there:?}");
        assert!(desk.is_empty(), "{there:?}");
    }
    assert_eq!(uninstall(&Desk::default()), Ok(()));
}

/// TS-R6.
#[test]
fn a_removal_leaves_the_engines_task_for_last() {
    let desk = Desk::with(&[APP, ENGINE, EARLIER]).ours();
    assert_eq!(uninstall(&desk), Ok(()));
    let expected = [r"delete lazymkv\app", "delete lazymkv-engine", r"delete lazymkv\engine", "delete-folder lazymkv"];
    assert_eq!(desk.changes(), expected);

    let stuck = Desk::with(&[APP, ENGINE, EARLIER]).ours().refusing(EARLIER, "DeleteTask failed with 0x80070005");
    let error = uninstall(&stuck).unwrap_err();
    assert_eq!(error, "Windows does not let lazymkv remove the task lazymkv-engine. (DeleteTask failed with 0x80070005)");
    assert_eq!(stuck.changes(), [r"delete lazymkv\app"]);

    let shared = Desk::with(&[APP, ENGINE, r"lazymkv\backup"]).ours();
    assert_eq!(uninstall(&shared), Ok(()));
    assert_eq!(shared.changes(), [r"delete lazymkv\app", r"delete lazymkv\engine"]);
}
```

  Also: `text_of` over a real task's XML from the tests that are there, for `Exec`/`Arguments` and `Principal`/`UserId`, with an `&amp;`, with an empty element, with none, and with a `UserId` that stands only in the trigger (None).

- [ ] **Step 2:** `CARGO test -p lazymkv-platform --lib tasks` — Expected: does not build, `install` is not found.
- [ ] **Step 3: Implement** in the order of TS-R3 and TS-R6. The text about a task that "is now missing" stays for a registration that fails. `SchTasks::install` keeps its look at the programs before all this. The old tests of `register`, `unregister` and `remove` move over to `Desk` where they still say something, and go where they tested `schtasks.exe`.
- [ ] **Step 4:** Run again. Expected: all pass.
- [ ] **Step 5:** In `win/tasks.rs`, for CI: the tests that are there keep what they say. Where they call `register` they now call `Service`, and the one with "no XML" gets a `TaskService` that passes everything else on to `Service`. `tasks_that_the_user_owns_are_taken_over` also asserts that the folder is ours afterwards. New: `the_removal_takes_the_earlier_task_and_the_folder`.
- [ ] **Step 6: Write the failing test** `crates/ui/tests/quiet.rs`, with `#![cfg(all(windows, not(feature = "demo")))]`: the trial program has only the app's task and would make it. It starts `env!("CARGO_BIN_EXE_lazymkv")` with pipes and ends it after 60 seconds:

```rust
/// TS-R9 and TS-R10. The folder of a build holds no engine, so the installation stops before it changes anything.
#[test]
fn a_quiet_refusal_is_written_and_shows_no_box() {
    let ran = run(&["--install-tasks", "--quiet"]);
    assert_eq!((ran.code, ran.errors.as_str()), (Some(1), ""));
    assert!(ran.said.starts_with(words::TASKS_NOT_MADE), "{}", ran.said);
    assert!(ran.said.contains("lazymkv-engine.exe is not there"), "{}", ran.said);

    let unknown = run(&["--remove-tasks", "--quiet", "--nonsense"]);
    assert_eq!(unknown.code, Some(2));
    assert!(unknown.said.contains("--nonsense"), "{}", unknown.said);
}
```

- [ ] **Step 7: Implement** in `start.rs`: `enum Said { Box, Written }`, told from the words before they are parsed (TS-R9). `refuse` and the box for a wrong argument take it. The text is written in UTF-8 with one line end after it.
- [ ] **Step 8:** Commit, push, CI green (`ci.yml` and `app.yml`).

```bash
git commit -m "feat: --install-tasks makes the folder itself, --remove-tasks leaves nothing, and --quiet shows no box"
```

---

### Task 3: The app's event "close"

**Files:**
- Modify: `crates/platform/src/security.rs:158` (`AppNames`), `crates/platform/src/win/instance.rs`, `crates/platform/src/win/app.rs:406` (a test's call), `crates/app-model/src/shell.rs`, `crates/ui/src/app.rs:50` and `:121` (`Happened`, `take_names`), `crates/ui/src/demo.rs:25`
- Test: in `instance.rs` on Windows, in `shell.rs`

**Interfaces:**
- Produces:
  - `AppNames.close_event: String`; the release's is `Global\lazymkv-app-close`, the trial's `Global\lazymkv-trial-close`
  - `AppInstance::take(names: &AppNames, on_show: Box<dyn Fn() + Send>, on_close: Box<dyn FnOnce() + Send>) -> Result<AppInstance, InstanceRefusal>`, and `AppInstance::can_be_closed(&self) -> bool`
  - `pub fn close_app(names: &AppNames) -> Result<bool, String>` in `win::instance`: false when there is no such event
  - `pub fn close_event_sddl() -> &'static str`: `O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)`

- [ ] **Step 1: Write the failing tests** in `instance.rs`, whose `names()` gives the new name under `Global\`:

```rust
#[test]
fn a_raised_program_ends_the_app_from_any_session() {
    let names = names();
    assert_eq!(close_app(&names), Ok(false), "no app yet");
    let (app, closed) = app_that_tells(&names);
    assert!(app.can_be_closed() && names.close_event.starts_with(r"Global\"));
    assert_eq!(close_app(&names), Ok(true));
    assert_eq!(closed.recv_timeout(limit()), Ok(()));
    drop(app);
    assert_eq!(close_app(&names), Ok(false), "it goes with the app");
}

#[test]
fn an_ordinary_program_cannot_end_the_app() {
    let names = names();
    let (_app, closed) = app_that_tells(&names);
    assert!(as_ordinary_user(|| close_app(&names)).is_err());
    assert!(closed.recv_timeout(Duration::from_millis(300)).is_err());
}

/// TS-R12.
#[test]
fn a_taken_name_does_not_keep_the_app_from_starting() {
    let names = names();
    let _theirs = as_ordinary_user(|| plain_event(&names.close_event));
    let (app, _closed) = app_that_tells(&names);
    assert!(!app.can_be_closed());
}
```

- [ ] **Step 2:** Type-check for Windows. Expected: errors, `close_event` is not a field.
- [ ] **Step 3: Implement.** The event is made with a manual reset, so that the apps of two sessions both end. A second `Listener`, `lazymkv-close`, waits for it once. An event that is there and that Administrators do not own is left alone.
- [ ] **Step 4: The app.** `Event::EndAsked` in `shell.rs` gives `[Command::Quit]` in every state and nothing after it. Its test, on every system: with no window, while one opens, with one open, and while the question of the close button is asked. `app.rs` only passes `Happened::EndAsked` on to it, so the app ends in the usual way: it tells an engine that is still there, for a few seconds at most, and is gone within the 15 seconds that `setup stop` waits. When `can_be_closed` is false, `app.log` gets "another program holds the name by which Setup ends lazymkv".
- [ ] **Step 5:** Type-check, commit, push, CI green.

```bash
git commit -m "feat: Setup can tell the desktop app to end"
```

---

### Task 4: `menu-remove --runs` and its numbers

**Files:**
- Modify: `crates/ctl/src/menu_remove.rs`, `crates/ctl/src/lib.rs` (the line in `USAGE`), `docs/menu-agent/agent-harness.md:443-512`
- Test: in `menu_remove.rs`, `crates/fake-tools/tests/menu_remove.rs`

**Interfaces:**
- Produces, in `lazymkv_ctl::menu_remove`:

| Constant (`pub const …: i32`) | Code | `why(code)` |
|---|---|---|
| `NO_USER_FOLDER` | 10 | the user's own folder is not known |
| `NO_LAUNCHER` | 11 | the program that does it is not there |
| `LAUNCHER_CHANGEABLE` | 12 | an ordinary program could change the program that does it |
| `NO_WORK_FOLDER` | 13 | its work folder cannot be used |
| `SESSION_RUNS` | 14 | a menu session is running |
| `NOT_TAKEN_DOWN` | 15 | Windows did not remove its container |
| `WORK_FOLDER_LEFT` | 16 | its work folder could not be deleted |
| `LOCK_LEFT` | 17 | its lock file could not be deleted |
| `RUNS_LEFT` | 18 | a folder in it could not be deleted |

  - `pub fn why(code: i32) -> String`; any other code gives `it ended with the code <code>`

- [ ] **Step 1: Write the failing tests.** Each test of a refusal that is there now names its constant in place of 1. New:

```rust
#[test]
fn runs_deletes_the_runs_and_nothing_else() {
    let machine = Machine::new("runs");
    let runs = machine.runs("20261230-101500/log.txt");       // makes the file, gives the folder menu-agent
    let ran = machine.ran(&["menu-remove", "--runs"]);
    assert_eq!((ran.code, ran.out), (0, format!("removed: {}\n", runs.display())));
    assert!(!runs.exists() && machine.launcher_was_not_started());
    // Nothing there is fine too, and without the launcher.
    assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
}

#[test]
fn runs_follows_no_link() {
    // menu-agent/run holds a link to a folder outside; menu-agent itself is a link: the first goes, the second is code 18.
    assert!(outside.join("kept.txt").exists());
}

#[test]
fn runs_with_raised_rights_is_refused() { /* code 4, the sentence of menu-remove, nothing deleted */ }
```

- [ ] **Step 2:** `CARGO test -p lazymkv-ctl --lib menu_remove` — Expected: does not build, then the new tests fail with code 2.
- [ ] **Step 3: Implement.** `failed(sentence)` in `remove` takes its constant. `--runs` needs `raised` and `local` only, deletes `menu-agent` with `remove_dir_all` after the same `is_folder` as for the work folder, since a link in its place must stay. Both ways of the command then take the folder `lazymkv` away if it is empty, and a failure of that is no news: `menu-remove` itself makes that folder on a PC that never used agent mode.
- [ ] **Step 4:** Run both test files. Expected: all pass.
- [ ] **Step 5:** `agent-harness.md`: the new codes in its table, a paragraph on `--runs` (the engine must not be working on a disc, as for the command itself), and "delete them yourself" becomes this command.
- [ ] **Step 6: Commit.**

```bash
git commit -m "feat: menu-remove --runs, and a number for each step that can fail"
```

---

### Task 5: `setup check`

**Files:**
- Create: `crates/platform/src/setup.rs`, `crates/platform/src/win/setup.rs`, `crates/ctl/src/setup/mod.rs`, `crates/ctl/src/setup/check.rs`
- Modify: `crates/platform/src/fakes.rs`, `src/lib.rs`, `src/win/{mod,folder,mutex}.rs`, `Cargo.toml` (`Win32_System_RemoteDesktop`), `crates/core/src/new_version.rs`, `crates/ctl/src/{lib,main}.rs`, `packaging/release/smoke.ps1`, and the callers of `run_with`: `ctl/src/share_login.rs:153`, `ctl/src/menu_remove.rs:309`, `fake-tools/tests/menu_remove.rs:44`
- Test: in `check.rs`, `setup/mod.rs`, `win/setup.rs`, `win/folder.rs`

**Interfaces:**
- Consumes: `Service`, `text_of`, `other_data_folder`, `DATA_OF_ITS_OWN`, `TaskSet::release` (Tasks 1 and 2).
- Produces, in `lazymkv_platform::setup`:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountName { Named(String), Gone, Unknown }
/// One of lazymkv's tasks, the earlier one too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskThere { pub name: String, pub user_sid: Option<String>, pub other_data_folder: bool }
/// None where Windows did not say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsKind { pub build: Option<u32>, pub processor: Option<String> }

/// The PC, as `lazymkvctl setup` sees it. `win::ThisPc` is the real one, `fakes::FakePc` the stand-in.
pub trait SetupPc {
    fn raised(&self) -> bool;
    fn windows(&self) -> WindowsKind;
    fn own_sid(&self) -> Result<String, String>;
    fn signed_in_sid(&self) -> Option<String>;                       // TS-R14
    fn account(&self, sid: &str) -> AccountName;                     // TS-R15
    fn tasks(&self) -> Result<Vec<TaskThere>, String>;
    fn program_folder(&self) -> Option<PathBuf>;                     // C:\Program Files\lazymkv
    fn data_folder(&self) -> Option<PathBuf>;
    /// False when nothing is there, unlike `Host::user_writable`.
    fn ordinary_may_change(&self, path: &Path) -> bool;
    /// Whether the engine would refuse this folder, as `protect_data_folder` words it. Changes nothing; Ok when there is none.
    fn look_at_folder(&self, path: &Path) -> Result<(), String>;
}
```

  - In `lazymkv_ctl`: `#[derive(Default)] pub struct Parts<'a> { pub vault: Option<Vault<'a>>, pub removal: Option<Removal<'a>>, pub setup: Option<SetupNeeds<'a>> }`, and `run_with(argv, env, parts: Parts)` in place of the two parameters; `pub struct SetupNeeds<'a> { pub pc: &'a dyn SetupPc, pub connector: Arc<dyn IpcConnector + Send + Sync> }`
  - `pub(crate) fn check(pc: &dyn SetupPc, this: &str, installed: Option<&str>) -> Result<(), String>` and `check_removal(pc: &dyn SetupPc) -> Result<(), String>`; Err is the sentence
  - `pub fn is_older(this: &str, than: &str) -> bool` in `core::new_version`: false when either has no number; with equal numbers true only when `this` has an ending with `-` and `than` has none, since two endings are not compared
  - `pub fn look_at_data_folder(path: &Path) -> Result<(), String>` and `look_at_app_folder` in `win/folder.rs`, taken out of `protect_folder`; `check_below` gets a word for what an entry that is gone means (TS-R17)
  - Command line: `setup check [--installed VERSION]` and `setup check --remove`

- [ ] **Step 1: Write the failing tests** in `check.rs`. `FakePc::fresh(folder: &Path)` is an administrator "Ada" at the desktop of an x64 PC with build 26100, no task, and folders that are not there. Its fields are public. `fresh()` and `with_folders(last_version)` below are helpers of the test over it.

```rust
#[test]
fn a_fresh_pc_and_an_update_pass() {
    assert_eq!(check(&fresh(), "0.2.0", None), Ok(()));
    let pc = FakePc { tasks: Ok(vec![task("engine", ADA), task("app", ADA)]), ..with_folders("0.1.0\n") };
    assert_eq!(check(&pc, "0.2.0", Some("0.1.0")), Ok(()));
    assert_eq!(check(&pc, "0.1.0", Some("0.1.0")), Ok(()), "a repair");
}

#[test]
fn another_account_at_the_desktop_is_refused() {
    let pc = FakePc { signed_in: Some(JUERGEN.into()), ..fresh() };          // named "Jürgen"
    let expected = "lazymkv has to be installed by the account that uses it, and that account has to be an \
                    administrator. You are signed in as Jürgen and gave the password of Ada.";
    assert_eq!(check(&pc, "0.2.0", None), Err(expected.into()));
    // Review Focus 1: over SSH nobody is signed in in this session.
    assert_eq!(check(&FakePc { signed_in: None, ..fresh() }, "0.2.0", None), Ok(()));
}

#[test]
fn tasks_of_another_account_are_refused_while_it_exists() {
    for (name, shown) in [(Named("Jürgen".into()), Some("Jürgen")), (Unknown, Some(JUERGEN)), (Gone, None)] {
        let pc = with_task_of(JUERGEN, name);
        let first = shown.map(|a| format!("lazymkv is installed for {a}. Sign in as {a} and remove it there first."));
        assert_eq!(check(&pc, "0.2.0", None).err(), first);
        let there = shown.map(|a| format!("lazymkv is installed for {a}. Sign in as {a} and remove it there."));
        assert_eq!(check_removal(&pc).err(), there);
    }
}

#[test]
fn an_older_version_is_refused_over_a_newer_one() {
    let sentence = |newer: &str| Err(format!("lazymkv {newer} was here before. This is 0.1.0, and it may not be able \
                                              to read your settings."));
    assert_eq!(check(&fresh(), "0.1.0", Some("0.2.0")), sentence("0.2.0"));
    assert_eq!(check(&with_folders("0.3.0\n"), "0.1.0", None), sentence("0.3.0"), "after a removal");
    assert_eq!(check(&with_folders("0.3.0\n"), "0.1.0", Some("0.2.0")), sentence("0.3.0"), "the newest of the two");
    assert_eq!(check(&with_folders("0.1.0\n"), "0.1.0-rc.1", None), Err(/* … 0.1.0 … This is 0.1.0-rc.1 … */));
    for (this, there) in [("0.1.0-rc.1", "0.1.0-rc.1\n"), ("0.1.0-rc.2", "0.1.0-rc.1\n"), ("0.1.0", "0.1.0-rc.1\n")] {
        assert_eq!(check(&with_folders(there), this, None), Ok(()), "the stranger's test: {this} over {there}");
    }
    for unknown in ["0.0.0\n", "unknown\n", ""] {
        assert_eq!(check(&with_folders(unknown), "0.1.0", None), Ok(()), "{unknown:?}");
    }
    assert_eq!(check(&with_folders("0.3.0\n"), "0.0.0", None), Ok(()), "TS-R18");
}
```

  Also one row each for:

| The PC | The sentence |
|---|---|
| no raised rights, also for a removal | `Setup needs administrator rights.` |
| build 19045, or the processor `ARM64` | `lazymkv needs Windows 11 on a PC with an x64 processor.` |
| build and processor both None | passes |
| an earlier task with `other_data_folder` | `DATA_OF_ITS_OWN` |
| the tasks could not be read | `Windows did not say which tasks there are: <detail>` |
| the program's folder, or `bin`, `resources`, `menu-runtime` or `licenses` in it, can be changed | `An ordinary program can change <path>, so lazymkv can't be installed there. Rename the folder <program folder>, then run Setup again.` |
| the data folder would be refused | `lazymkv can't use its data folder. <detail>` |
| two reasons at once | the first in the order of the design's 5.6 |

  In `setup/mod.rs`: `setup`, `setup nonsense`, `setup check extra` and `setup check --remove --installed 1.0.0` give 2 on standard error; no machine gives 4 and `lazymkvctl: setup works on Windows only`; a refusal gives 1, its sentence and a line end on standard output, nothing on standard error; a pass gives 0 and `lazymkv can be installed.`

- [ ] **Step 2:** `CARGO test -p lazymkv-ctl --lib setup` — Expected: does not build, `SetupPc` is not found.
- [ ] **Step 3: Implement** the trait, `FakePc`, `check.rs`, `mod.rs` and `is_older`. The version to install is `env!("CARGO_PKG_VERSION")`, since Setup runs the new `lazymkvctl` from its own temporary folder. Of `last-version.txt` at most 64 bytes are read.
- [ ] **Step 4:** Run again, and `CARGO test -p lazymkv-core --lib new_version`. Expected: all pass.
- [ ] **Step 5: `ThisPc`** in `win/setup.rs`, with these sources:
  - `windows`: the registry values `CurrentBuildNumber` (`SOFTWARE\Microsoft\Windows NT\CurrentVersion`) and `PROCESSOR_ARCHITECTURE` (`SYSTEM\CurrentControlSet\Control\Session Manager\Environment`), which an environment cannot change
  - `signed_in_sid`: `WTSQuerySessionInformationW` with `WTSUserName` and `WTSDomainName` for `own_session()`, freed with `WTSFreeMemory`, then `LookupAccountNameW`; an empty name or any failure is None
  - `account`: `LookupAccountSidW`; `ERROR_NONE_MAPPED` alone is `Gone`
  - `tasks`: `Service.xml` for the three names of `TaskSet::release()`; the user is `text_of(xml, "Principal", "UserId")`, looked up by `LookupAccountNameW` when it is not a number
  - `program_folder`: the registry's `ProgramFilesDir` with `lazymkv`

  Tests for CI: the own account is `Named`, `S-1-5-21-1-2-3-4` is `Gone`, the processor is `AMD64`, the build is at least 20348; `tasks` over a `Trial`'s set finds the user of a task that names it by number and of one that names it as `DOMAIN\name`; `look_at_data_folder` gives the same sentences as `protect_data_folder` for a link, a file and another owner, is Ok for a folder that is not there, makes none, leaves the list of one that is there as it was, and passes a hundred times while a thread writes and deletes files and folders in it (TS-R17); `ordinary_may_change` is false for a folder that is not there, also inside one that is.
- [ ] **Step 6: The real program.** `main.rs` builds `Parts`. `smoke.ps1` runs `lazymkvctl setup check` once after the engine has ended and prints the code and the sentence. On GitHub (`$env:GITHUB_ACTIONS`) it must be 0. Elsewhere it is only printed.
- [ ] **Step 7:** Type-check for Windows, commit, push, CI green, the release's dry run among it.

```bash
git commit -m "feat: lazymkvctl setup check says why lazymkv cannot be installed, before anything changes"
```

---

### Task 6: `setup stop` and `setup start`

**Files:**
- Create: `crates/ctl/src/setup/stop.rs`, `crates/ctl/src/setup/start.rs`, `crates/fake-tools/tests/setup_stop.rs`
- Modify: `crates/ctl/src/peer.rs`, `crates/ctl/src/setup/mod.rs`, `crates/platform/src/{setup,fakes}.rs`, `crates/platform/src/win/setup.rs`
- Test: in both new files, `win/setup.rs`, `setup_stop.rs`

**Interfaces:**
- Consumes: `close_app` (Task 3), `SetupPc`, `SetupNeeds` (Task 5), `within`, `read_start_refused`, `engine_version`.
- Produces:
  - more of `SetupPc`:

```rust
    fn running(&self) -> Result<Running, String>;                    // TS-R19
    fn close_app(&self) -> Result<bool, String>;
    fn start_engine(&self) -> Result<(), String>;
    fn when_ended(&self, pid: u32, then: Box<dyn FnOnce() + Send>) -> Result<(), String>;
    fn now(&self) -> Duration;                                       // since any fixed moment
    fn unix(&self) -> u64;
    fn pause(&self, time: Duration);
/// Whether a program of that name runs, in any session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running { pub engine: bool, pub app: bool }
```

  - in `setup/mod.rs`: `pub(crate) enum Answer { Done, Refused(String), Nobody }` (`Clone`) and

```rust
/// The engine, asked over the pipe. `OverPipe` is the real one. Each question runs on a thread of its own, on a connection of its own, and
/// begins with the snapshot that a running engine sends to each new client. Without it in 10 seconds the answer is `Nobody`.
pub(crate) trait Engine {
    /// `most` counts from the snapshot on. None, for `--wait` alone, waits without limit.
    fn shutdown(&self, payload: &Value, most: Option<Duration>) -> Answer;
    fn version(&self, most: Duration) -> Option<String>;
}
```

  - `pub(crate) enum How { Ask, Wait, Force }`, `pub(crate) enum Stopped { Done, Busy, Failed(String) }`, `pub(crate) fn stop(pc: &dyn SetupPc, engine: &dyn Engine, how: How, update: bool) -> Stopped`
  - `pub(crate) enum Started { Runs, Starting, Failed(String) }`, `pub(crate) fn start(pc: &dyn SetupPc, engine: &dyn Engine, this: &str) -> Started`
  - Command line: `setup stop [--wait | --force] [--remove] [--watch PID]` and `setup start`

- [ ] **Step 1: Write the failing tests** in `stop.rs`. `FakePc` has a clock that only `pause` moves, and `at: Vec<(Duration, Running)>` says what runs from when on. `Scripted` gives its answers in turn, the last one again and again, and keeps the payloads:

```rust
#[test]
fn nothing_runs_and_nothing_is_asked() {
    let engine = Scripted::new([]);
    assert_eq!(stop(&idle(), &engine, How::Ask, true), Stopped::Done);
    assert!(engine.asked().is_empty());
}

#[test]
fn an_idle_engine_is_asked_until_its_programs_are_gone() {
    // The engine ends after 40 s, its watcher with it. The app ends with it.
    let pc = runs(ENGINE_AND_APP).until(secs(40), Running::default());
    let engine = Scripted::new([Answer::Done, Answer::Nobody]);
    assert_eq!(stop(&pc, &engine, How::Ask, true), Stopped::Done);
    assert_eq!(engine.asked()[0], json!({"force": false, "reason": "update"}));
    assert!(pc.now() >= secs(40) && !pc.app_was_told());
}

#[test]
fn a_disc_in_work_is_busy_and_nothing_changed() {
    let engine = Scripted::new([Answer::Refused("a step runs".into())]);
    assert_eq!(stop(&runs(ENGINE_AND_APP), &engine, How::Ask, true), Stopped::Busy);
    assert_eq!(engine.asked().len(), 1);
}

/// Review Focus 2.
#[test]
fn an_engine_that_is_still_starting_is_waited_for() {
    let pc = runs(ENGINE).until(secs(150), Running::default());
    let mut answers = vec![Answer::Nobody; 240];                      // 2 minutes, twice a second
    answers.push(Answer::Done);
    assert_eq!(stop(&pc, &Scripted::new(answers), How::Ask, true), Stopped::Done);
}

#[test]
fn an_engine_that_never_answers_is_a_failure_after_three_minutes() {
    let pc = runs(ENGINE);
    let said = Stopped::Failed("lazymkv runs but does not answer. Restart the PC, then run this again.".into());
    assert_eq!(stop(&pc, &Scripted::new([Answer::Nobody]), How::Force, false), said);
    assert!(pc.now() >= secs(180) && pc.now() < secs(182));
}

#[test]
fn the_app_that_lost_its_engine_is_told_to_end() {
    let pc = runs(APP).ends_when_told();
    assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), Stopped::Done);
    assert!(pc.app_was_told());
    let stays = Stopped::Failed("lazymkv's icon is still beside the clock. End lazymkv there, then run this again.".into());
    assert_eq!(stop(&runs(APP), &Scripted::new([]), How::Ask, true), stays);      // after 15 s
    // No event: only a box of lazymkv.exe is open, or another program has the name.
    let box_open = Stopped::Failed("A window of lazymkv is still open. Close it, then run this again.".into());
    assert_eq!(stop(&runs(APP).without_event(), &Scripted::new([]), How::Ask, true), box_open);
}
```

  Also: `--wait` sends `{"force":false,"wait":true,"reason":"update"}` with no limit, `--force` sends `{"force":true,"reason":"update"}`, and a removal sends no `reason` (TS-R21); a `Refused` to `--wait` or `--force` is `Failed` with the engine's own message; an engine that the watcher starts again after `Done` is asked again (TS-R20); `running` that fails is `Failed`.

- [ ] **Step 2: Write the failing tests** in `start.rs`:

```rust
#[test]
fn it_is_done_when_this_version_answers() {
    let pc = idle().starts(ENGINE);
    assert_eq!(start(&pc, &Version::after(4, "0.2.0"), "0.2.0"), Started::Runs);
    assert_eq!(start(&pc, &Version::after(4, "0.1.0"), "0.2.0"),
        Started::Failed("Another version of lazymkv answers, 0.1.0.".into()));
}

#[test]
fn an_engine_that_is_slow_is_still_starting() {
    let pc = idle().starts(ENGINE);
    assert_eq!(start(&pc, &Version::never(), "0.2.0"), Started::Starting);
    assert!(pc.now() >= secs(180));
}

/// Review Focus 3. The clock of the stand-in begins at 1_800_000_000.
#[test]
fn only_a_reason_from_this_start_is_shown() {
    for (time, shown) in [(1_800_000_000, true), (1_799_999_999, false)] {
        let pc = idle().starts_and_ends_after(secs(1)).refused(time, "The disc folder is not there.");
        let expected = if shown { "The disc folder is not there.".to_string() }
            else { format!("Its log may say why: {}", pc.log().display()) };
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), Started::Failed(expected), "{time}");
    }
}
```

  Also: an old reason while the engine still runs is `Starting`; an engine that began and ended between two looks and left a reason of this start is `Failed` with it; one that never appears is `Failed` after 30 seconds; a task that is not there or can't be started is `Failed` with the detail.

- [ ] **Step 3:** `CARGO test -p lazymkv-ctl --lib setup` — Expected: does not build.
- [ ] **Step 4: Implement both.** One look every 500 ms. The limit of an answer is 30 seconds for the plain question, 3 minutes for `--force`, whose `ok` comes when every step has ended, and 10 seconds for the version. A test of `OverPipe` over a `MemoryIpc` that takes the connection and stays silent: `Nobody` for each of the three ways, `--wait` too. For `setup start` the output is "lazymkv runs.", "lazymkv is still starting." (both 0), or "lazymkv is installed, but it did not start. " and the reason (1). For `setup stop` it is "lazymkv has stopped." (0), the sentence of the Global Constraints (3), or the failure (1). `Peer` gets `engine_version(&mut self) -> Option<String>`, which reads the first snapshot with `core::ipc::engine_version`, so another version's snapshot does no harm. `--watch` is taken before the first question, with `then` = `std::process::exit(1)`. A process that is already gone is `Failed("Setup has ended.")`.
- [ ] **Step 5:** Run again. Expected: all pass.
- [ ] **Step 6: With the whole engine,** `setup_stop.rs`: a `Harness` whose connector is behind `SetupNeeds`, and a `FakePc` with the real clock (`FakePc::real_time`, whose `pause` sleeps) whose `running` says whether that engine lives. Three tests: a job in a long step gives code 3 and goes on; `--wait` ends when the step ends, and the job goes on after a restart; the payload of `--wait` sent over a connection of the test's own, which is then dropped, leaves the engine running. That is what the end of `setup stop` does (TS-R22); its `exit` itself can't be called in a test.

Run: `CARGO test -p fake-tools --test setup_stop -- --test-threads=2` — Expected: 3 passed.
- [ ] **Step 7: `ThisPc`:** `running` over `WinHost::running_processes`, without regard to case, for `lazymkv-engine.exe` and `lazymkv.exe`; Err when the list does not hold this process, since an empty list is how that function fails. `start_engine` is `SchTasks::run(TaskKind::Engine)`. `when_ended` opens the process with `SYNCHRONIZE` at once and waits on a thread. Tests for CI: `running` finds a copy of `cmd.exe` under the name `lazymkv-engine.exe` in a scratch folder and no longer after its end; `when_ended` calls after a child's end, and not before; a number that no process has is Err.
- [ ] **Step 8:** Type-check for Windows, commit, push, CI green.

```bash
git commit -m "feat: lazymkvctl setup stop and setup start"
```

---

### Task 7: `setup undo`

**Files:**
- Create: `crates/core/src/data_folder.rs`, `crates/ctl/src/setup/undo.rs`
- Modify: `crates/platform/src/{setup,fakes}.rs`, `crates/platform/src/win/{setup,creds}.rs`, `crates/engine/src/testkit.rs:2074`, `crates/app-model/src/{kept,log}.rs` (a test each), `crates/fake-tools/tests/engine_native.rs`
- Test: in `undo.rs`, `creds.rs`, `testkit.rs`

**Interfaces:**
- Consumes: `why`, `RUNS_DIR`, `WORK_DIR` (Task 4), `look_at_app_folder` (Task 5), `Running` (Task 6), `TEMP_SUFFIX`.
- Produces:
  - in `lazymkv_core::data_folder`:

```rust
/// Every file and every folder that the engine writes right below its data folder. The uninstaller deletes these and nothing else there, so a new one belongs here too; the test kit says so at the end of each test (TS-R27).
pub const DATA_FILES: [&str; 10] = ["drives.json", "engine.log", "engine.previous.log", "folders.json", "kept-answers.json",
    "last-version.txt", "pace.json", "settings.json", "start-refused.json", "version-check.json"];
pub const DATA_FOLDERS: [&str; 6] = ["backups", "jobs", "remembered", "selftest", "sessions", "work"];
/// The same for the desktop app's folder.
pub const APP_FILES: [&str; 4] = ["app-closed-once", "app-zoom", "app.log", "app.previous.log"];
```

  - more of `SetupPc`: `fn app_folder(&self) -> Option<PathBuf>`, `fn own_program(&self) -> Result<PathBuf, String>`, `fn user_folder(&self) -> Option<PathBuf>` (`%LOCALAPPDATA%\lazymkv`), `fn as_user(&self, program: &Path, args: &[&str], most: Duration) -> Result<Option<i32>, String>` (None: it did not end and was ended), `fn forget_passwords(&self) -> Result<(), String>`, `fn look_at_app_folder(&self, path: &Path) -> Result<(), String>`
  - `CredentialStore::clear(&self) -> Result<usize, String>`: deletes every entry whose name begins with the store's prefix
  - `pub(crate) fn undo(pc: &dyn SetupPc, all: bool) -> Vec<String>`: a line for each thing that is left
  - Command line: `setup undo [--all]`

- [ ] **Step 1: Write the failing test of the list.** In `testkit.rs`, `pub fn not_on_the_list(data: &Path) -> Vec<String>` gives the names right below `data` that are neither in the two constants nor one of the files with `TEMP_SUFFIX`. Outside Windows it also passes `menu-agent` and `menu-work`, which are in the user's own folder on Windows. `Harness::drop` asserts that it is empty, after the engine has stopped and before the folder goes, unless the test is already failing. A test that puts something of its own there says so with `Harness::puts(&self, name: &str)`. `engine_native.rs` asserts the same for its data folder.

Run: `CARGO test -p fake-tools --test whole_job --test engine_restart --test engine_wait -- --test-threads=2` — Expected before the constants hold every name: failures that name the missing file. Leave `work` out of the constant once and see that it is named.
- [ ] **Step 2: Write the failing tests** in `undo.rs`, over a scratch folder with every name of the lists and one stranger's file in each folder:

```rust
#[test]
fn without_all_only_agent_mode_and_the_apps_files_go() {
    let pc = installed();
    assert_eq!(undo(&pc, false), [""; 0]);
    assert_eq!(pc.started(), [["menu-remove"]]);
    assert_eq!(names(&pc.app_folder), ["mine.txt"]);
    assert_eq!(names(&pc.data_folder).len(), DATA_FILES.len() + DATA_FOLDERS.len() + 1);
    assert!(!pc.passwords_forgotten());
}

#[test]
fn with_all_everything_of_lazymkv_goes_and_nothing_else() {
    let pc = installed();
    fs::write(pc.data_folder.join("jobs/a/more.txt"), "").unwrap();
    fs::write(pc.data_folder.join("settings.json.lazymkv-tmp"), "").unwrap();
    assert_eq!(undo(&pc, true), [""; 0]);
    assert_eq!(pc.started(), [vec!["menu-remove"], vec!["menu-remove", "--runs"]]);
    assert_eq!(names(&pc.data_folder), ["mine.txt"]);
    assert!(pc.passwords_forgotten());
}

#[test]
fn what_is_left_is_named_with_its_place_and_the_rest_goes_on() {
    let pc = FakePc { user_codes: vec![Ok(Some(WORK_FOLDER_LEFT)), Ok(Some(RUNS_LEFT))],
        passwords: Err("Windows' error 1312".into()), ..installed() };
    let user = pc.user_folder().unwrap();
    assert_eq!(undo(&pc, true), [
        format!("What agent mode set up is still there: its work folder could not be deleted. You find it in {}.", user.join("menu-work").display()),
        format!("The logs of agent mode are still there: a folder in it could not be deleted. You find them in {}.", user.join("menu-agent").display()),
        "The stored passwords are still there (Windows' error 1312). You find them in Windows' Credential Manager. Their names begin with lazymkv:".to_string(),
    ]);
    assert_eq!(names(&pc.data_folder), ["mine.txt"]);
}

/// TS-R26.
#[test]
fn without_a_desktop_agent_mode_is_named_only_if_it_was_used() {
    let no_desktop = || vec![Err("no desktop of the user was found".to_string())];
    assert_eq!(undo(&FakePc { user_codes: no_desktop(), ..never_used() }, false), [""; 0]);
    assert_eq!(undo(&FakePc { user_codes: no_desktop(), ..installed() }, false).len(), 1);
}

/// TS-R28.
#[test]
fn a_folder_with_a_link_in_it_and_a_running_engine_are_left_alone() {
    let pc = FakePc { data_look: Err("… is a link or a junction; …".into()), ..installed() };
    let left = undo(&pc, true);
    assert_eq!(left.len(), 1);
    assert!(left[0].starts_with("Your settings and lazymkv's list of discs are still there: "), "{}", left[0]);
    let runs = installed().running(ENGINE);
    assert_eq!(undo(&runs, true), ["lazymkv still runs, so nothing was deleted."]);
    assert!(runs.started().is_empty());
}
```

  Also: a folder that is not there at all is fine; a folder of the lists that holds nothing else goes too; a child that does not end within 2 minutes is "it did not end"; the last line of a pass is `Nothing of it is left.` with code 0, and lines that are left give 1.

- [ ] **Step 3:** `CARGO test -p lazymkv-ctl --lib setup::undo` — Expected: does not build.
- [ ] **Step 4: Implement.** `undo` looks at a folder once more right before it deletes in it. It goes by the names of the lists, files with their half-written copies, `remove_dir_all` for a folder, then `remove_dir` for the data folder itself, whose failure is no news.
- [ ] **Step 5: The app's names.** A test in `kept.rs` and one in `log.rs`: each of their names is in `APP_FILES`. For `log.rs` that is `app.log` and `app.previous.log`.
- [ ] **Step 6: Windows.** `as_user` is `native_user_starter()` with the folder `System32` as its working folder and the killer after `most`. `clear` is `CredEnumerateW` with `<prefix>*` and 0, `ERROR_NOT_FOUND` gives 0, then the store's own delete for each name; the doc sentence "It lists nothing (S77 stays)" becomes "Only `clear` lists, for the removal". Tests for CI, under the vault tests' condition: `clear` over a store with a prefix of its own deletes its two entries and leaves one of another prefix; a second one gives 0.
- [ ] **Step 7:** Run the tests again. Commit, push, CI green.

```bash
git commit -m "feat: lazymkvctl setup undo removes what the installer cannot"
```

---

### Task 8: Documents, review, ready

- [ ] **Step 1: Notes** in `docs/phase5/tasks-and-setup.md`: what was built, the rulings TS-R and TS-E, CI's answers (the maker of a folder, the task that leaves out administrators), what is not known, and what pull request 5 takes:

| Setup's step | Calls | On another code than 0 |
|---|---|---|
| Look | `setup check --installed <its own entry>` | 1: show the sentence, end with 7 |
| Stop | `setup stop --watch <pid>` | 3: the box "Wait" / "Not now", then `setup stop --wait --watch <pid>`; silent: end with 7. 1: show the sentence, run `setup start`, end with 7 |
| Tasks | `lazymkv.exe --install-tasks --quiet` | show what it wrote, start again what can be started, end with 100 |
| Start | `setup start` | show the sentence, end with 101 |
| Removal | `setup check --remove`, `setup stop --remove [--wait \| --force]`, `lazymkv.exe --remove-tasks --quiet`, `setup undo [--all]` | the first three stop it; the last is only shown |

  Also for pull request 5: the output is UTF-8, `setup check` runs from the temporary folder and needs nothing beside it, and `retired.txt` has nothing to do with the list of Task 7.
- [ ] **Step 2: Older documents.**
  - `docs/phase5/app-shell.md:337-352`: the list for the installer's pull request, each point with where it was answered. `docs/phase5/app-status.md:281`: the same for its line about the installer.
  - `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (a test reads it as text): 4.1 (the folder in Task Scheduler and its rights, the event "close"), 4.5 (that `setup` asks the same `shutdown`). The phase table and PU-10's paragraph are left to the app design session too (TS-R30).
  - `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`: 9.6 names `setup` and that the README leaves it out.
  - `docs/superpowers/specs/2026-12-29-installer-design.md`: "As built" at 5.6, 5.7 and 6.5, with TS-R6, TS-R11, TS-R14, TS-R18 and TS-R25; part 16 gets the answer about the pipe; part 17 the one about the folder.
- [ ] **Step 3: A review of the whole branch** by a fresh Opus reviewer with this plan and the design's parts 5.3 to 5.7 and 6.5. It builds nothing. It looks above all for a way in which an ordinary program makes something with raised rights delete or start what it should not. Fix what is real.
- [ ] **Step 4:** Commit, push, CI green on three systems, `app.yml` and the release's dry run among it. Then ask the owner to mark the pull request ready and to merge it.

## Overlaps with other pull requests

| Pull request | What meets |
|---|---|
| The app's next pages (the review page on branch `claude/review-flow`, the status page's part 3b) | `ui/src/app.rs`, `app-model/src/kept.rs` if the app keeps one more file: its name then belongs into `APP_FILES`, and the test says so |
| The library sources (#116) and the next part of FFmpeg in place of mkvmerge | `packaging/release/`; `smoke.ps1` was not changed by either on 2026-12-30 |
| Rust 1.101.0 (#113) | Nothing here depends on it |

## What only GitHub's CI can check

- Everything in `crates/platform/src/win`: Task Scheduler, the accounts, the event, the passwords, the processes.
- `lazymkv.exe --quiet` through a pipe, and `lazymkvctl setup check` from the release's tree.

**Not even CI can check,** so it is looked at with pull requests 5 and 6:

- The account at the desktop when another account's password was given. GitHub's PC has one account.
- `setup undo` with the user's ordinary rights after a real removal, on a PC with a desktop.
- The whole sequence with real tasks and a real engine is pull request 5's install job (the design, 9.1).
