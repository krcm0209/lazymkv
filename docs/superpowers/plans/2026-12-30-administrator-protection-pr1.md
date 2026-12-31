# Administrator Protection, Pull Request 1: Install, Start, Rip and Remove — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-30, to be built with subagents. The yes covers one draft pull request and the pushes to it.

**Goal:** lazymkv can be installed, started, used for a rip and removed on a Windows 11 PC on which Administrator protection is switched on, and nothing changes where it is off.

**Architecture:** With the protection on, a program with raised rights runs as a hidden account of its own. One new question to Windows, "who is the user behind this process", answers it from the linked token. Every place that means the user, and today takes its own account, asks it. What only the user's own account can do (delete the user's passwords) is done by a program that is started as the user. MakeMKV's key is copied to the hidden account before each run of MakeMKV.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate. One more feature of `windows-sys`, `Win32_System_Environment`.

**Spec:** There is no design document. The part "What the trials showed" stands in for it. Beside it: `docs/superpowers/specs/2026-12-29-installer-design.md`, parts 5.6 and 5.7, and `docs/superpowers/specs/2026-12-27-tray-app-design.md`, part 9.9. Line numbers are those of main at `deb4cfe0`.

## What the owner is asked

**1. GitHub.** One draft pull request from this branch with this plan and the code, and pushes to it as the tasks need CI.

- **Recommended: yes.** Merging stays your word.
- *The other answer:* everything stays on the Mac, and Windows is met only at the end.

**2. The spare PC.** At the end, one sitting with you at it (Task 8): this pull request's build is installed there, one disc is ripped, the NAS is tried, lazymkv is removed again. Each step is asked then, and nothing of it is part of this yes.

Nothing here touches the mini PC.

## What the trials showed

Four trials on 2026-12-30, on a spare PC with Windows 11 Home 26H2 (26300), with the protection off and on. "The user" is the account that signs in, "the hidden account" the one Windows makes for its raised programs.

| | With the protection on |
|---|---|
| The accounts | The hidden account has its own SID, profile, part of the registry (`HKEY_CURRENT_USER`) and environment. Its SID stays the same after a restart, and after the protection was off and on again |
| The linked token | A raised program's linked token names the user, and is not raised. The Windows session and the desktop's program name the same user |
| Over SSH | A raised program is the user's own account, as without the protection |
| A start task with highest rights | Made for the user, it starts by itself at sign-in, asks nothing, and runs as the hidden account. Made for the hidden account, it never starts |
| Files | What a raised program makes belongs to Administrators, as before |
| The desktop | A raised program may open the desktop's program and start a child of it. With variables made from that program's token, the child has the user's own folders. It needs no `SeDebugPrivilege`: PowerShell, in which the trials ran, turns that on by itself, and the fourth trial turned it off first |
| The show event | The user can signal an event whose rights name the user's SID |
| Passwords, start task | It reads the user's store. It can neither store (1312) nor delete (1168). That is so without the protection too |
| Passwords, a window raised by a question | It has a store of its own, not the user's |
| **A password that is lost** | Stored by an ordinary program and read first by the start task, it was gone in 8 of 8 tries. Read once by an ordinary program first, it stayed in 9 of 9, though one of the 9 was gone later that day. With the protection off none was lost |
| MakeMKV 2.1.0 as the hidden account | It sees the drive and uses LibreDrive. It does not find the user's key and prints `5053`, "This functionality is shareware. You may evaluate it for 30 days ...", then `5010`. With `app_Key` copied from the user's part of the registry it read the same disc: 8 titles in 27 seconds |

**Not tried:** a whole rip, a network share from the start task, lazymkv itself. Task 8 does.

## Global Constraints

- **With the protection off nothing changes.** Each new branch is taken only when the user's SID differs from the process's own.
- Not built here: agent mode with the protection on (pull request 2); `lazymkvctl store-secret` (the app's set-up, app design 9.9); the README's line (after Task 8).
- Sentences, letter for letter:
  - Agent mode: "agent mode does not work yet while Windows' Administrator protection is on"
  - A stored password that does not read back: "Credential Manager took the entry but does not give it back; try once more"
  - `setup forget`: "The stored passwords are gone." and "The stored passwords are still there: *reason*"
  - `setup who`: the name alone, or "Windows did not say which account this is: *reason*"
  - In `setup undo`, as the reason: "the program that deletes them did not do it", "it did not end", or the start's own reason
  - After a licence message in the self-test: "; MakeMKV's key could not be copied for lazymkv: *reason*"
- MakeMKV's key is never printed, logged, put in an error or in a test's output.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`), `// SAFETY:` at each `unsafe` block. All calls into Windows stay in `crates/platform/src/win`.
- Tests first: each is seen to fail for the stated cause. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- Windows' half is type-checked on the Mac with `CARGO check -p lazymkv-platform --tests --features fakes --target x86_64-pc-windows-msvc --locked --offline`, and runs in CI only.
- As few builds on the Mac as possible (the owner, 2026-12-27): a task builds the crates it changes, never `--workspace`, no release build, no shared target folder, none below 15 GB of free disk. A reviewer builds nothing.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up accounts and folders only.
- Subagents get a model by name: Opus for Tasks 1 and 3 and for the review, Sonnet for Tasks 2, 4, 5, 6 and 7.

## Review Focus

1. The protection is switched on or off after lazymkv was installed. The tasks belong to the user in both cases, so the start, an update and the removal go on. (Tasks 1 and 2)
2. The user types a new key into MakeMKV while the engine runs, as every month with the free one. The next run of MakeMKV has it, without a restart. (Task 5)
3. Somebody else's administrator password is typed at Setup's question. The sentence names the two people, and not a hidden account. (Task 2)
4. The removal runs where nobody is signed in at the desktop, so no program can be started as the user. The removal goes on and says that the passwords are still there. (Task 4)
5. Names and folders with letters outside ASCII in the user's environment. (Task 3)

## This plan's rulings (AP-R1 to AP-R15)

Rulings made while building are AP-E1 onwards, in the notes.

- **AP-R1.** The user behind a process is the linked token's account, if the process is the raised half of a split token and the linked token is not raised. In every other case it is the process's own account.
- **AP-R2.** If Windows does not give the linked token of a raised half, that is an error, and lazymkv does not go on with its own account. A task made for the wrong account would never start, and nobody would see why.
- **AP-R3.** The registry's switch is not read. It says what holds after the next restart, not what holds now.
- **AP-R4.** The mutex, the pipe, the engine's own checks and MakeMKV's debug log stay with the process's own account. The engine, the app and a raised `lazymkvctl` are all the hidden account.
- **AP-R5.** The user gets the read right on the data folder and on the app's folder, as today. The hidden account needs no entry, since it is an administrator.
- **AP-R6.** A program started as the user gets the user's own variables, made from the desktop program's token and cut to `CHILD_ENV_NAMES`. With the protection off it keeps the variables it gets today.
- **AP-R7.** So links open in the browser as soon as this is merged. Agent mode would start too, but in the hidden account's folder, which the user's program can't read. Until pull request 2 it refuses with its own sentence, and the disc goes on without a menu map.
- **AP-R8.** Every stored password is read back at once, on every PC. It costs nothing, and it is what kept the passwords in the trial.
- **AP-R9.** A removal deletes the passwords twice when the protection is on: its own store, and the user's through `lazymkvctl setup forget`, started as the user.
- **AP-R10.** MakeMKV's key is copied before each run of MakeMKV, if it differs. Only `app_Key` is copied, and only if it is 1 to 128 printable ASCII letters without a space. Other settings of MakeMKV, such as a path to Java, do not reach the hidden account. lazymkv gives MakeMKV its own profile in any case.
- **AP-R11.** If the user has no key, the copy is left as it is. A removal leaves it too, as it leaves MakeMKV's own key.
- **AP-R12.** A key that can't be copied stops nothing. MakeMKV then prints its licence message, the job waits as for any key problem, and the self-test says why.
- **AP-R13.** `5053` becomes the sixth licence message, on every PC. MakeMKV printed it where no key was entered and no trial had begun. Today lazymkv says only that the scan failed.
- **AP-R14.** The problem report cuts the names of both accounts, whichever of them makes it.
- **AP-R15.** Setup's page "lazymkv will be installed for *account* on this PC" takes the name from `lazymkvctl setup who`, since Inno Setup's own function gives the hidden account's. Without an answer the page leaves out "for *account*".

## Files

| File | What |
|---|---|
| `crates/platform/src/security.rs`, `src/win/token.rs`, `src/win/mod.rs` | who the user is |
| `crates/platform/src/win/{tasks,instance}.rs`, `crates/engine/src/native.rs`, `crates/ui/src/start.rs` | they ask it |
| `crates/platform/src/setup.rs`, `src/win/setup.rs`, `src/fakes.rs`, `crates/ctl/src/setup/{mod,check}.rs` | the set-up's check, the check before a removal, `setup who` |
| `packaging/installer/lazymkv.iss` (from the installer's part 5) | the name on Setup's page |
| `crates/platform/src/cmdline.rs`, `src/win/user_start.rs`, `src/win/app.rs`, `Cargo.toml`, `crates/engine/src/{menu_map,selftest_menu}.rs` | a program started as the user; agent mode's sentence |
| `crates/platform/src/shares.rs`, `src/win/creds.rs`, `crates/ctl/src/setup/{mod,undo}.rs`, `crates/ctl/src/lib.rs` | passwords |
| `crates/platform/src/lib.rs`, `src/win/host.rs`, `crates/tools/src/makemkv.rs`, `crates/engine/src/selftest.rs`, `crates/core/src/robot/lines.rs`, `crates/fake-tools/tests/makemkv_driver.rs` | MakeMKV's key, `5053` |
| `crates/ctl/src/report.rs` | names in the problem report |
| `docs/phase5/administrator-protection.md` (new) and older documents | notes |

---

### Task 1: Who the user is

**Files:**
- Modify: `crates/platform/src/security.rs` (beside `token_verdict`, 119), `src/win/token.rs`, `src/win/mod.rs:92`, `src/win/tasks.rs:41-42`, `src/win/instance.rs:145-146`
- Modify: `crates/engine/src/native.rs:193,237,247`, `crates/ui/src/start.rs:31-36`

**Interfaces:**
- Produces: `security::user_behind(own: &TokenFacts, linked: Option<&TokenFacts>) -> &str` (pure); `win::real_user_sid() -> io::Result<String>`, public as `own_token` is.

- [x] **Step 1: Failing test** in `security.rs`, with the tests' `peer(sid, elevated, type)`, `OWN` and `OTHER`:

```rust
/// AP-R1.
#[test]
fn the_user_behind_a_raised_process_is_the_one_of_its_ordinary_half() {
    use ElevationType::{Default, Full, Limited};
    let ordinary = peer(OTHER, false, Limited);
    let raised = peer(OTHER, true, Full);
    // The hidden account of Administrator protection, and a raised program as it always was.
    assert_eq!(user_behind(&peer(OWN, true, Full), Some(&ordinary)), OTHER);
    assert_eq!(user_behind(&peer(OWN, true, Full), Some(&peer(OWN, false, Limited))), OWN);
    // An ordinary program is the user, though its linked token names the hidden account.
    assert_eq!(user_behind(&peer(OWN, false, Limited), Some(&raised)), OWN);
    // Over SSH, and a linked token that is raised itself.
    assert_eq!(user_behind(&peer(OWN, true, Default), None), OWN);
    assert_eq!(user_behind(&peer(OWN, true, Full), Some(&raised)), OWN);
}
```

- [x] **Step 2:** `CARGO test -p lazymkv-platform --features fakes --locked --offline the_user_behind`. Expected: it does not compile, `user_behind` is missing.
- [x] **Step 3: Implement** `user_behind`, and `real_user_sid` in `win/token.rs`: own facts; for an elevated `Full` token also `linked_token` and `token_facts` of it, whose error is returned (AP-R2); then `user_behind`. Windows test beside the token's others: `the_user_of_a_process_without_the_protection_is_its_own`, which asserts `real_user_sid().unwrap() == own_token().unwrap().user_sid`.
- [x] **Step 4: Use it.**
  - `SchTasks::install`: the specs' `user_sid`. The error keeps today's words, "this process's token could not be read: ...".
  - `instance.rs`, `show_event`: the SID in `show_event_sddl`.
  - `native.rs`, `run_watched`: `leave_given_up`. `run`: the SID for `protect_data_folder` is `real_user_sid()` when `options.token` is None, and the given token's `user_sid` when a test gives one.
  - `ui/src/start.rs`: the SID for `app::run`; the token itself still goes to `decide`.
  - Not changed: `win/{client,pipe,mutex,host}.rs` (AP-R4), and `win/open_up.rs`, which is agent mode's (pull request 2).
- [x] **Step 5:** The test passes; the Windows type check of the Global Constraints passes, and the same for `-p lazymkv-engine`.
- [x] **Step 6: Commit** `feat: lazymkv's tasks belong to the user behind a raised program`.

### Task 2: The set-up's check, and the check before a removal

**Files:**
- Modify: `crates/platform/src/setup.rs:83-84`, `src/win/setup.rs:77-79,103-109`, `src/fakes.rs:1110-1226,1331`, `crates/ctl/src/setup/{check,mod}.rs`, `crates/ctl/src/lib.rs:91`, `crates/ctl/src/tests.rs:411`

**Interfaces:**
- Consumes: `win::real_user_sid`.
- Produces: `SetupPc::user_sid(&self) -> Result<String, String>`, "the user of this program: its own account, or with Administrator protection the one behind it". `own_sid` stays. `FakePc.user: Result<String, String>` (Ada in `fresh`), `FakePc::HIDDEN: &str = "S-1-5-21-1000-2000-3000-1009"`, named `ADMIN_Ada` in `accounts`, and `FakePc::protected(self) -> FakePc`, which sets `own` to `HIDDEN`. For Task 7: `lazymkvctl setup who`, 0 with the user's name as `SetupPc::account` gives it, 1 with the sentence, and the codes 2 and 4 as for the other `setup` commands.

- [x] **Step 1: Failing tests** in `check.rs`:

```rust
#[test]
fn administrator_protection_is_no_reason_to_refuse() {
    assert_eq!(check(&fresh().protected(), "0.2.0", None), Ok(()));
    // Review Focus 1: installed before the protection was switched on.
    let pc = FakePc { tasks: Ok(vec![task("engine", ADA), task("app", ADA)]), ..with_folders("0.1.0\n") }.protected();
    assert_eq!(check(&pc, "0.2.0", Some("0.1.0")), Ok(()));
    assert_eq!(check_removal(&pc), Ok(()));
}

/// Review Focus 3.
#[test]
fn no_sentence_names_the_hidden_account() {
    let pc = FakePc { signed_in: Some(JUERGEN.into()), ..fresh() }.protected();
    let expected = "lazymkv has to be installed by the account that uses it, and that account has to be an \
                    administrator. You are signed in as Jürgen and gave the password of Ada.";
    assert_eq!(check(&pc, "0.2.0", None), refused(expected));
}
```

  And in the tests of `setup/mod.rs`, `who_names_the_user_and_never_the_hidden_account`: `fresh().protected()` gives 0 and "Ada\n"; with `user: Err("no token".into())` 1 and "Windows did not say which account this is: no token\n"; with an account that Windows does not name 1 and "Windows did not say which account this is: it has no name\n"; `setup who now` gives 2.
- [x] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline setup::`. Expected: it does not compile, `protected` is missing. With the trait and the stand-in in place, both fail with the sentence about another account.
- [x] **Step 3: Implement.** In `check.rs`, `own_account` asks `user_sid`; its error sentence stays, and `an_account_that_is_not_known_passes_no_check` sets `user` in place of `own`. `ThisPc::user_sid` is `real_user_sid`. The closure in `ThisPc::tasks` that gives "this program's own account" gives the user's. `setup who` joins the help's line and the usage error, as "check, who, stop, start or undo".
- [x] **Step 4:** All of `setup::` passes, and the Windows type check.
- [x] **Step 5: Commit** `feat: Setup's check knows the user behind Administrator protection`.

### Task 3: A program that is started as the user

**Files:**
- Modify: `crates/platform/Cargo.toml` (`Win32_System_Environment`), `src/cmdline.rs:64`, `src/win/user_start.rs:57-131`, `src/win/app.rs:72`, `src/win/setup.rs:131-134`
- Modify: `crates/engine/src/menu_map.rs:97,143-199,501`, `src/selftest_menu.rs:104`; `refused: None` where tests build an `AgentSeam` whole (`menu_map.rs:991`, `menu_runtime.rs:298`, `selftest_menu.rs:226`, `pace/tests.rs:105`, `crates/fake-tools/tests/engine_menu_map.rs:376`)

**Interfaces:**
- Consumes: `win::real_user_sid`.
- Produces: `cmdline::read_env_block(block: &[u16]) -> Vec<(String, String)>`; `win::user_start::user_variables() -> Option<Vec<(String, String)>>`, None without a desktop or when Windows does not give them; `AgentSeam.refused: Option<&'static str>`.

- [x] **Step 1: Failing tests** in `cmdline.rs`:

```rust
#[test]
fn an_environment_block_is_read_back_as_it_was_written() {
    let pairs = [("Path", r"C:\a;C:\b"), ("USERPROFILE", r"C:\Users\Jürgen"), ("X", "a=b"), ("Z", "")]
        .map(|(name, value)| (name.to_string(), value.to_string()));
    assert_eq!(read_env_block(&windows_env_block(&pairs).unwrap()), pairs);
    assert_eq!(read_env_block(&windows_env_block(&[]).unwrap()), []);
}

/// Windows' own entries begin with `=`. What comes after the end is not read, and what is not Unicode is left out.
#[test]
fn an_environment_block_from_windows_is_read_to_its_end() {
    let mut block: Vec<u16> = "=C:=C:\\x\0A=1\0".encode_utf16().collect();
    block.extend([u16::from(b'B'), u16::from(b'='), 0xD800, 0, 0]);
    block.extend("C=2\0\0".encode_utf16());
    let expected = [("=C:", r"C:\x"), ("A", "1")].map(|(name, value)| (name.to_string(), value.to_string()));
    assert_eq!(read_env_block(&block), expected);
}
```

  And in `menu_map.rs`, one more row of the gates' table (1284):

```rust
("protected", Box::new(|case: &mut Case| case.seam.refused = Some(PROTECTED)),
    not_made("agent mode does not work yet while Windows' Administrator protection is on"), true),
```

  And in `selftest_menu.rs`, `the_launchers_row_says_that_agent_mode_waits`: with the same `refused` and all else in place, the launcher's row is `CheckCode::Failed` with the bare sentence.

- [x] **Step 2:** `CARGO test -p lazymkv-platform --features fakes --locked --offline environment_block`. Expected: it does not compile, `read_env_block` is missing.
- [x] **Step 3: Implement.**
  - `user_start.rs`: a private `variables_of(process: HANDLE) -> io::Result<Vec<(String, String)>>` opens the process's token with `TOKEN_QUERY | TOKEN_DUPLICATE`, calls `CreateEnvironmentBlock` without inheriting, copies up to the two NULs, and frees with `DestroyEnvironmentBlock`.
  - `environment_block(base, extra)` takes the variables it starts from. `DesktopApp` gives the process's own, as today.
  - `start_lowered`: `lowered_verdict` compares with `real_user_sid()`. If that differs from the own SID, the base is `variables_of(shell)`, else the process's own (AP-R6).
  - `ThisPc::user_folder`: `LOCALAPPDATA` out of `user_variables()` if the two SIDs differ, else as today.
  - `AgentSeam::native`: `refused` is `Some(PROTECTED)` on Windows if the two SIDs differ, or if they can't be read; else None. The gate at line 501 looks at it before HOME, and so does the self-test's `launcher_check`, whose row is then `Failed` with the same sentence.
- [x] **Step 4:** The tests pass, `CARGO test -p lazymkv-engine --locked --offline menu_map` passes, and the Windows type check. In CI `the_native_start_either_starts_lowered_or_names_why_not` still passes.
- [x] **Step 5: Commit** `feat: a program started as the user has the user's own folders`.

### Task 4: Passwords that stay, and passwords that go

**Files:**
- Modify: `crates/platform/src/shares.rs:73`, `src/win/creds.rs:149-170`
- Modify: `crates/ctl/src/setup/{mod,undo}.rs`, `crates/ctl/src/lib.rs:91`, `crates/ctl/src/tests.rs:411`

**Interfaces:**
- Consumes: `SetupPc::user_sid`, `FakePc::protected`, a start as the user that works (Task 3).
- Produces: `shares::stored_result(value: &str, read: Option<&str>) -> Result<(), String>`; `lazymkvctl setup forget`: 0 done, 1 with the sentence, and the codes 2 and 4 as for the other `setup` commands.

- [x] **Step 1: Failing tests.** In `shares.rs`:

```rust
/// AP-R8.
#[test]
fn a_password_counts_as_stored_only_when_it_reads_back() {
    let refused = Err("Credential Manager took the entry but does not give it back; try once more".to_string());
    assert_eq!(stored_result("a sentinel", Some("a sentinel")), Ok(()));
    assert_eq!(stored_result("a sentinel", None), refused);
    assert_eq!(stored_result("a sentinel", Some("another")), refused);
}
```

  In `undo.rs`:

```rust
/// AP-R9.
#[test]
fn with_the_protection_the_users_own_passwords_go_too() {
    let forget = vec!["setup".to_string(), "forget".to_string()];
    let pc = installed().protected();
    assert_eq!(undo(&pc, true), Vec::<String>::new());
    assert!(pc.passwords_forgotten() && pc.started().contains(&forget));
    // Without it, and without "all", nobody is asked to.
    for (pc, all) in [(installed(), true), (installed().protected(), false)] {
        undo(&pc, all);
        assert!(!pc.started().contains(&forget));
    }
}

/// Review Focus 4. The first two starts are `menu-remove`'s.
#[test]
fn passwords_that_stay_with_the_user_are_named() {
    let gone = || Ok(Some(0));
    for (answer, reason) in [
        (Err("no desktop of the user was found".to_string()), "no desktop of the user was found"),
        (Ok(Some(1)), "the program that deletes them did not do it"),
        (Ok(None), "it did not end"),
    ] {
        let pc = FakePc { user_codes: vec![gone(), gone(), answer], ..installed() }.protected();
        let line = format!(
            "The stored passwords are still there ({reason}). You find them in Windows' Credential Manager. Their \
             names begin with lazymkv:"
        );
        assert_eq!(undo(&pc, true), [line]);
        assert!(!data(&pc).join("settings.json").exists(), "the rest goes on");
    }
}
```

  In the tests of `setup/mod.rs`, `forget_says_what_became_of_the_passwords`: with `passwords: Ok(())` the code is 0 and the output "The stored passwords are gone.\n"; with `Err("Windows' error 5")` it is 1 and "The stored passwords are still there: Windows' error 5\n"; `setup forget now` gives 2. It works with `raised: false`.
- [x] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline setup`. Expected: the new tests fail, since nothing starts `setup forget` and the command is unknown.
- [x] **Step 3: Implement.** `CredentialStore::set` ends with `stored_result(value, self.get(name).as_deref())`. In `undo.rs` a function `forget(pc) -> Result<(), String>` calls `forget_passwords`, and if `own_sid` and `user_sid` differ also `as_user(own_program, ["setup", "forget"], MOST)`; both are tried, and the first error counts. An error of `user_sid` is a reason too. The help's line becomes `  setup check|who|stop|start|undo|forget  for the installer`. The usage error, which `a_wrong_word_is_an_argument_error` pins, becomes "the following arguments are required: check, who, stop, start, undo or forget".
- [x] **Step 4:** The tests pass, and the Windows type check. In CI the vault's tests in `win::creds` pass with the read-back in place.
- [x] **Step 5: Commit** `fix: a stored password is read back, and a removal finds the user's own`.

### Task 5: MakeMKV's key

**Files:**
- Modify: `crates/core/src/robot/lines.rs:86-97` and its tests (496, 750)
- Modify: `crates/platform/src/security.rs`, `src/lib.rs:709`, `src/win/host.rs:195`, `src/fakes.rs` (`FakeHost`)
- Modify: `crates/tools/src/makemkv.rs:898`, `crates/engine/src/selftest.rs:1236`
- Test: `crates/fake-tools/tests/makemkv_driver.rs`, beside the test at 572

**Interfaces:**
- Consumes: `win::real_user_sid`.
- Produces: `Host::bring_makemkv_key(&self) -> Result<(), String>`, by default `Ok(())`; `security::is_key_text(text: &str) -> bool`; `FakeHost::set_key_trouble(&self, reason: &str)` and `FakeHost::key_brought(&self) -> usize`.

- [x] **Step 1: Failing tests.**
  - `lines.rs`: `each_licence_code_is_reported` expects `[5021, 5050, 5052, 5053, 5055, 5095]`. New, `a_disc_without_any_key_is_a_licence_problem`: a scan of `MSG:5053` and then `MSG:5010` gives `summary.licence` with the code 5053.
  - `security.rs`: `only_a_plain_text_counts_as_a_key`: true for `"T-abc_123@XYZ"` and for 128 letters; false for `""`, 129 letters, `"T abc"`, `"T-ü"` and `"T-a\n"`.
  - `makemkv_driver.rs`: `makemkv_gets_its_key_before_each_run`: a scan and a listing with the stand-in for makemkvcon bring it once each. A run that is refused because MakeMKV is open brings none. A run with `set_key_trouble` goes on and gives the same outcome.
  - `selftest.rs`: `a_licence_message_says_that_the_key_could_not_be_copied`: with a listing that prints `5053` and `set_key_trouble("access denied")`, the detail ends with "; MakeMKV's key could not be copied for lazymkv: access denied". Without trouble it ends as today. An `Ok` row never has it.
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline robot`, then `-p fake-tools --test makemkv_driver`. Expected: 5053 has no class; `key_brought` is missing.
- [x] **Step 3: Implement.**
  - The row `(5053, FailureClass::Licence)`, both arrays with 6 entries.
  - `WinHost::bring_makemkv_key`: nothing if the two SIDs are equal. Else it reads `app_Key` (`RRF_RT_REG_SZ | RRF_NOEXPAND`) below `HKEY_USERS` in `<user's SID>\Software\MakeMKV`. None there: `Ok` (AP-R11). Not `is_key_text`: Err "MakeMKV's key has an unusual form". If it differs from `app_key()`, `RegSetKeyValueW` writes it to `HKEY_CURRENT_USER\Software\MakeMKV`; its error is given with Windows' code and without the value.
  - `run_makemkv` calls it right after the look whether MakeMKV is open, and ignores an Err, with a comment that names AP-R12. The self-test asks again for the reason, only after a licence message.
- [x] **Step 4:** The tests pass, `CARGO test -p lazymkv-engine --locked --offline selftest` passes, and the Windows type check.
- [x] **Step 5: Commit** `feat: MakeMKV finds its key with Administrator protection on`.

### Task 6: Both names in the problem report

**Files:**
- Modify: `crates/platform/src/lib.rs`, `src/win/token.rs`, `crates/ctl/src/report.rs:116,215`, `crates/ctl/src/tests.rs:1007`

**Interfaces:**
- Produces: `lazymkv_platform::account_names() -> Vec<String>`: the names, without the domain, of the process's own account and of its linked token's, each once; empty where Windows gives none, and on other systems. `this_pc(env, data, accounts: &[String])`.

- [x] **Step 1: Failing test:** in `what_is_private_about_this_pc_is_what_the_environment_and_the_data_folder_say`, `this_pc(&env, data, &["Zqhidden".to_string(), "Zqperson".to_string()])` gives `user_names` `["Zqperson", "zqunix", "Zqprofile", "zqhome", "Zqhidden"]`: a name that is there already is not added.
- [x] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline what_is_private`. Expected: it does not compile, one argument too many.
- [x] **Step 3: Implement** with `look_up_account` (`win/mutex.rs:146`). A Windows test asserts that `account_names()` holds the name that `ThisPc::account` gives for the own SID, and prints no name when it fails.
- [x] **Step 4:** The test passes, and the Windows type check.
- [x] **Step 5: Commit** `fix: a problem report cuts the names of both accounts`.

### Task 7: Setup's page, documents, review, CI

- [x] **Step 1: Setup's page,** after main with part 5 is merged in. In `packaging/installer/lazymkv.iss`, `CurPageChanged(wpReady)` extracts `lazymkvctl.exe`, as `PrepareToInstall` does, and runs `setup who` through `RunOurs`. Code 0: its answer stands in place of `GetUserNameString`. Any other, or an exception: "lazymkv will be installed on this PC. ..." with the rest as it is (AP-R15). The install test's part `window` looks for the runner's account on the page. Commit `feat: Setup names the user behind Administrator protection`.
- [x] **Step 2: Notes** in `docs/phase5/administrator-protection.md`: what was built, the trials' table, AP-R and AP-E, known limits, and what pull request 2 takes. The known limits:
  - Over SSH a raised `lazymkvctl` is the user and the engine the hidden account, so the engine refuses it. At the PC's own screen it works.
  - MakeMKV's other settings do not reach the hidden account (AP-R10). MakeMKV's trial, begun without a key, was not tried there.
  - Why Windows loses a password is not known. One of nine was gone later in spite of the read-back.
  - A key for TMDb can't be stored by an engine from a start task, on any PC, until the app's set-up has part 9.9.
- [x] **Step 3: Older documents.**
  - `docs/phase5/tasks-and-setup.md:163`, and the same known limit in part 5's `docs/phase5/installer.md`: the limit is gone, with a link to the notes.
  - `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: the row at 637 gets `5053`; 4.1 gets one sentence about the two accounts. `crates/fake-tools/tests/engine_command.rs:436` reads this document, so its tests are run.
  - `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md:220`: the list of codes gets `5053`; 9.6 names `setup forget`.
  - `docs/superpowers/specs/2026-12-29-installer-design.md`: "As built" at 5.6 and 5.7.
  - `docs/superpowers/specs/2026-12-27-tray-app-design.md:275`: a PC without key and trial prints `5053`, so there are six messages.
- [ ] **Step 4: Shared notes** for the installer's session and the app's: `setup forget`, `5053`, and that Setup itself runs as the hidden account, so its script must use no folder or registry part of "the user".
- [ ] **Step 5: Draft pull request**, CI green on three systems, `app.yml` and the release's dry run among it.
- [ ] **Step 6: A review of the whole branch** by a fresh Opus reviewer with this plan. It builds nothing. It looks above all for a place that still takes its own account and means the user, for the reverse, and for a way in which an ordinary program chooses what a raised one writes. Fix what is real.

### Task 8: The sitting at the spare PC

With the owner at the PC. Each line is asked by name before it is done. The protection is on there.

- [ ] **Step 1: Put it there.** The Setup file of this pull request's dry run, checked against its digest. MKVToolNix, unless the release has FFmpeg do its work by then.
- [ ] **Step 2: Install.** Setup, started by a double click, names the user on its page, installs and starts lazymkv. Restart, sign in: the engine runs by itself, without a question, as the hidden account. The app opens from the desktop, and a second start brings its window to the front. A link in the app opens in the user's own browser. The app's text follows Windows' text size, at 150 % and back. The icon beside the clock is there.
- [ ] **Step 3: Self-test:** MakeMKV and the drive are fine, and the key is found. Then the key is changed to a wrong one in MakeMKV and back: the next check says so without a restart, and is fine again (Review Focus 2).
- [ ] **Step 4: The NAS:** `share-login` in a raised window refuses first. Then `share-login` in an ordinary window, then the self-test, a restart, and the self-test again. Only a test folder that the owner names is written to.
- [ ] **Step 5:** TMDb's key is stored first: through `store-secret`, if krcm0209/lazymkv#165 is merged by then, else by a small script that runs as the user and that the owner sees before. Then **one disc,** from the tray to the library folder.
- [ ] **Step 6: The protection off, restart, on, restart:** the engine starts by itself each time (Review Focus 1). While it is off: a second start of the app, and a link.
- [ ] **Step 7: Remove** through Windows' list of apps, with "Yes" to the user's own data. No task, no `lazymkv:` entry in the user's Credential Manager or in the hidden account's and no lazymkv folder is left but those the user chose. Entries of other programs are counted before and after.
- [ ] **Step 8: Afterwards:** results into the notes; what failed is fixed first. The README's "You need" gets: "Windows' Administrator protection may be on. Agent mode does not work with it yet." It gets two more: the line about `net use` "in an elevated prompt" does not work with the protection, and `$HOME` in the README's step 3 is the hidden account's folder then. Then ask the owner to mark the pull request ready and to merge it, and whether the spare PC is put back as it was (the protection, the SSH access, the trial's folders).

## Order, and overlaps with other work

The installer's part 5 is merged first, this pull request after it. Part 5 is approved and being built. Its session agreed to this split on 2026-12-30. Tasks 1 to 6 can be built before that. Main is merged in before Task 7, and Task 8 uses the real Setup.

| Work | What meets |
|---|---|
| The installer (part 5) | It changes `tasks.rs:303`, `security.rs:75-83`, `win/tasks.rs:568`, `ctl/src/setup/start.rs`, `--answer` in `ctl/src/setup/mod.rs`, and perhaps `platform/src/fakes.rs`. Everything about the real user is built here alone: the tasks' account, `check.rs`, `undo.rs`, `setup who` and `setup forget`, and the name on Setup's page |
| The app's icon and messages (#157) | None of the files that this plan changes (checked at `56bf564d`) |
| The folders that lazymkv takes over at its first start | It is about `protect_folder` in `win/folder.rs`, which this plan does not change. With the protection on, what a raised program makes still belongs to Administrators, so `owner_allowed` stays right as it is |
| FFmpeg in place of mkvmerge (#156) | `engine/src/selftest.rs`, at other checks |

## What only the sitting can show

GitHub's PCs do not have the protection, so CI shows only that nothing changed without it, and tests the choice of the account with stand-ins. That covers everything in the table of the trials, but not lazymkv's own code on such a PC.
