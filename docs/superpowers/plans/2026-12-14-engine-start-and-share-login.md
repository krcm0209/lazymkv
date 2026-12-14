# The engine's start and share login (OR-3, OR-4, OR-10) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** after a restart or a sign-out the engine comes back by itself, hidden, and reaches the share with a login
the owner stored once.

**Architecture:** a new `lazymkvctl share-login` stores lazymkv's share login in Credential Manager without the
engine, so it works in a prompt that is not elevated; the engine's existing fallback (design part 6.1, P7) reads it.
The engine takes `--no-window` and hides its console window first. `scripts/engine-task.ps1` passes `--no-window` and
gives the task a sign-in trigger.

**Tech Stack:** Rust 1.100.1 workspace (`crates/ctl`, `crates/engine`, `crates/platform`), `windows-sys`, Windows
PowerShell 5.1.

**Spec:** `docs/superpowers/specs/2026-12-14-engine-start-and-share-login-design.md`

## Global Constraints

- The repository is public: no film title, job ID, host, share or user name in any file; examples use
  `\\server\share`, discs are named by slug.
- Commits are signed, as krcm0209 with the noreply address, and carry no agent attribution.
- No test writes the owner's Credential Manager: ctl's and the engine's tests use `MemorySecrets`
  (`lazymkv_platform::fakes`); the existing vault tests keep their `lazymkv-test-` prefix and gating.
- `scripts/engine-task.ps1` stays ASCII (Windows PowerShell 5.1 reads it in the system code page).
- The password is never printed, logged or put in an error text; the user name is not printed either.
- Windows-only code (`#[cfg(windows)]`) is checked by CI only; the Mac runs
  `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline`.
- Nothing is built on the mini PC.

## Review Focus

- `share-login` with standard input piped, not a terminal (two lines): it stores the login; the echo calls do nothing
  harmful. Test in Task 3.
- A password with spaces at either end or non-ASCII letters, typed at a console that ends the line with `\r\n`: stored
  exactly, only the line ending removed. Test in Task 3.
- A share typed as `//server/share`, in another case, or as a root below it (`\\server\share\Movies`): stored under
  `share_of`'s `\\server\share`. Test in Task 3.
- Standard input ends before the password: nothing is stored and the echo is turned back on. Test in Task 3.
- `--no-window` with a refusal (not elevated): the window is hidden first and the refusal still reaches standard
  error with exit 1; a usage error (an unknown argument) is printed before anything is hidden. Test in Task 2.

---

### Task 1: Two console calls in the platform crate

**Files:**
- Modify: `crates/platform/src/win/console.rs` (add two functions and their tests)
- Modify: `crates/platform/src/win/mod.rs` (export them)

**Interfaces:**
- Produces: `pub fn hide_console_window() -> bool` (true when this process had a console window and
  `ShowWindow(GetConsoleWindow(), SW_HIDE)` was called on it; false when it has none) and
  `pub fn set_input_echo(on: bool) -> io::Result<()>` (sets or clears `ENABLE_ECHO_INPUT` on the standard input's
  console mode; Ok and no change when standard input is not a console, that is when `GetConsoleMode` fails), both
  exported from `lazymkv_platform::win`.

- [ ] **Step 1: Write the failing tests** in `console.rs`'s tests, using the probe pattern of
  `win::job::tests` (the test binary run again with `LAZYMKV_TEST_HELPER` naming a mode, `--exact` on one ignored
  helper test):
  - `a_new_console_window_is_hidden`: a probe child started with `CREATE_NEW_CONSOLE` calls `hide_console_window()`
    and prints `hidden=<bool> visible=<IsWindowVisible(GetConsoleWindow())>`; the test asserts
    `hidden=true visible=false`.
  - `a_process_with_no_console_hides_nothing`: a probe child started with `DETACHED_PROCESS` prints
    `hidden=false`.
  - `echo_is_turned_off_and_on_at_a_console_and_left_alone_elsewhere`: a probe child with `CREATE_NEW_CONSOLE` sets
    its standard input to a handle of `CONIN$`, calls `set_input_echo(false)`, prints whether `ENABLE_ECHO_INPUT` is
    set, calls `set_input_echo(true)` and prints it again (`echo=false echo=true`); then sets standard input to a
    handle of `NUL` and prints `nul=<set_input_echo(false).is_ok()>` (`nul=true`).
- [ ] **Step 2: Push to the branch and see the three fail on CI's Windows job** (they do not compile without the
  functions). Linux and macOS do not compile this module.
- [ ] **Step 3: Implement both functions** with `GetConsoleWindow`, `ShowWindow`, `GetStdHandle(STD_INPUT_HANDLE)`,
  `GetConsoleMode`, `SetConsoleMode`; add the `windows-sys` features they need in `crates/platform/Cargo.toml` if
  missing.
- [ ] **Step 4: CI's Windows job passes them.**
- [ ] **Step 5: Commit** `platform: hide the console window and turn the console's echo off (OR-3, OR-10)`.

### Task 2: `lazymkv-engine --no-window`

**Files:**
- Modify: `crates/engine/src/lib.rs` (the arguments, `USAGE`, `main_with` off Windows, tests)
- Modify: `crates/engine/src/native.rs` (`NativeOptions.hide_window`, `run_with`)
- Modify: `crates/engine/src/testkit.rs:1510-1530`, `crates/fake-tools/tests/engine_native.rs:62-79` (the new field)
- Test: `crates/engine/src/lib.rs` tests; `crates/fake-tools/tests/engine_native.rs`

**Interfaces:**
- Consumes: `lazymkv_platform::win::hide_console_window` (Task 1).
- Produces: `pub(crate) struct StartArgs { pub data: Option<String>, pub no_window: bool }` and
  `pub(crate) fn start_args(args: &[String]) -> Result<StartArgs, String>`, replacing `data_arg`;
  `USAGE` becomes `"usage: lazymkv-engine [--no-window] [--data DIR]"`;
  `NativeOptions.hide_window: Option<Box<dyn FnOnce() + Send>>` (None: `win::hide_console_window`, its bool
  ignored).

- [ ] **Step 1: Write the failing tests.** In `lib.rs`: `start_args` of `[]` is `{None, false}`, of
  `["--no-window", "--data", "D"]` and `["--data", "D", "--no-window"]` is `{Some("D"), true}`, of `["--no-window",
  "x"]` is Err `unrecognized arguments: x`; the existing `data_arg` tests move to `start_args`. In `engine_native.rs`:
  `no_window_hides_the_console_first_even_for_a_refusal`: `refused_with(["--no-window", "--data", <dir>], options)`
  with a token that is not elevated (as `a_native_engine_that_is_not_elevated_says_so_before_the_mutex` builds it) and
  `hide_window` a closure that sets a flag; asserts exit 1, the not-elevated text on standard error, and the flag set.
  `without_no_window_nothing_is_hidden`: the same without `--no-window`; the flag stays clear.
  `a_usage_error_comes_before_the_hiding`: `["--no-window", "--bogus"]` exits 2 with `USAGE` and the flag clear.
- [ ] **Step 2: Run** `cargo test -p lazymkv-engine start_args` on the Mac: FAIL (no `start_args`). The
  `engine_native` tests fail on CI's Windows job.
- [ ] **Step 3: Implement.** `start_args` reads `--no-window` with `Args::switch` before `flag("--data")`.
  `run_with` hides, through `hide_window` or the production call, right after the arguments parse and before
  `run`'s elevation check. `main_with` off Windows checks the arguments with `start_args`. Update the doc comments
  of `main.rs`, `lib.rs` and `native.rs` that name the arguments.
- [ ] **Step 4: Run the Mac command** (Global Constraints): all pass. CI's Windows job passes the `engine_native`
  tests.
- [ ] **Step 5: Commit** `engine: --no-window hides the console window first (OR-10)`.

### Task 3: `lazymkvctl share-login`, and `secret set` meeting 1312

**Files:**
- Create: `crates/ctl/src/share_login.rs`
- Modify: `crates/ctl/src/lib.rs` (`Vault`, `run_with_vault`, `OWN_COMMANDS`, `USAGE`), `crates/ctl/src/main.rs`
- Modify: `crates/engine/src/owner.rs` (`secret_set`'s refusal text)
- Test: `crates/ctl/src/tests.rs` (or the new module's tests); `crates/fake-tools/tests/engine_ipc.rs`

**Interfaces:**
- Consumes: `lazymkv_platform::SecretStore`; `lazymkv_platform::shares::{share_of, share_secret_name}`;
  `lazymkv_core::ipc::share_credential`; on Windows `win::CredentialStore::new()` and `win::set_input_echo` (Task 1).
- Produces: `pub struct Vault<'a> { pub secrets: &'a dyn SecretStore, pub echo: &'a dyn Fn(bool) }`;
  `pub fn run_with_vault(argv: &[String], env: Env, vault: Option<Vault>) -> i32`, with `run(argv, env)` equal to
  `run_with_vault(argv, env, None)`; `pub const NO_VAULT: &str =
  "lazymkvctl share-login: no Credential Manager exists in this build"`.

Behaviour (`lazymkvctl share-login SHARE`):
- SHARE through `share_of`; None is an argument error (exit 2):
  `<SHARE> is not a network share such as \\server\share`. Any word after SHARE: `unrecognized arguments: ...`.
- Writes `user name for \\server\share: ` to standard error and reads one line; then calls `echo(false)`, writes
  `password (not shown): `, reads one line, calls `echo(true)` whatever the read gave, and writes a newline to
  standard error. A line is the bytes up to `\n`, with one `\r` before it removed; nothing else is trimmed.
- An empty user name, an empty password, or standard input ending before a line: exit 1,
  `lazymkvctl share-login: no user name was given` or `...: no password was given`; nothing is stored.
- The value `user\npassword` must pass `share_credential`; it is stored with
  `secrets.set(&share_secret_name(&share), &value)`.
- Success, exit 0, on standard output:
  `stored lazymkv's login for \\server\share; the engine uses it when the share refuses the engine's own access`.
- A refused store, exit 1: `lazymkvctl share-login: <the store's text>`; when that text contains `(os error 1312)`,
  a second line: `lazymkvctl share-login: this prompt cannot store a login; run lazymkvctl share-login in a Command Prompt that is not elevated`.
- `vault` None: `NO_VAULT`, exit 4.
- The engine's `secret_set` of a share name whose store refusal contains `(os error 1312)` adds
  `; an elevated program cannot store a login in this Windows session: run lazymkvctl share-login <share> in a Command Prompt that is not elevated`
  to its refusal, `<share>` being the name after `share:`.

- [ ] **Step 1: Write the failing tests** with `MemorySecrets` and a recording `echo`:
  `share_login_stores_the_two_lines_under_the_shares_name` (stdin `user-sentinel\r\n pass sentinel é \r\n`, SHARE
  `\\server\share`: stored `share:\\server\share` = `user-sentinel\n pass sentinel é `, echo calls `[false, true]`,
  exit 0, the success line, neither sentinel in out or err);
  `share_login_reads_a_root_below_the_share_and_forward_slashes` (`//server/share/Movies` stores under
  `share:\\server\share`);
  `share_login_refuses_a_local_path` (`C:\x`: exit 2, nothing stored);
  `share_login_refuses_an_empty_user_or_password_and_a_missing_line` (stdin `\n`, `u\n\n`, `u\n`, ``: exit 1,
  nothing stored, echo ends `true` whenever it was turned off);
  `share_login_says_where_to_run_it_when_the_store_refuses_with_1312` (`refuse_sets("Credential Manager refused the
  entry: x (os error 1312)")`: exit 1, both lines);
  `share_login_without_a_vault_exits_4` (`run` with `["share-login", "\\\\server\\share"]`: exit 4, `NO_VAULT`).
  In `engine_ipc.rs`, beside the test at line 464: a share name's 1312 refusal carries the share-login sentence, and
  a 1312 refusal of `tmdb_token` does not.
- [ ] **Step 2: Run** `cargo test -p lazymkv-ctl share_login` and `cargo test -p fake-tools --test engine_ipc`: FAIL.
- [ ] **Step 3: Implement** `share_login.rs`, the dispatch in `run_with_vault` (with `OWN_COMMANDS`), the USAGE
  line `share-login SHARE`, `main.rs` (on Windows a `CredentialStore::new()` and an echo closure over
  `win::set_input_echo` that ignores its error; elsewhere None), and the engine's sentence in `secret_set`.
- [ ] **Step 4: Run the Mac command**: all pass. CI's three jobs pass.
- [ ] **Step 5: Commit** `ctl: share-login stores a share's login without the engine (OR-3)`.

### Task 4: The task script: sign-in trigger and hidden start

**Files:**
- Modify: `scripts/engine-task.ps1`
- Test: `crates/fake-tools/tests/scripts.rs`

**Interfaces:**
- Consumes: the engine's `--no-window` (Task 2).

- [ ] **Step 1: Change the tests first.** Rename `the_task_script_names_the_task_the_run_folder_and_no_trigger` to
  `the_task_script_names_the_task_the_run_folder_and_the_sign_in_trigger`; its needles gain
  `$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user`, `$trigger.Delay = 'PT30S'`,
  `-Trigger $trigger`, `-Argument "--no-window --data $Data"` and `-Argument '--no-window'`, and the `absent` list
  loses its two entries. In `the_task_scripts_no_answer_text_follows_the_tasks_state_and_result` the needle
  `console window` becomes `hidden console window`, and the command passed is the one without `--no-window`. In
  `the_task_script_takes_its_safety_steps_in_order` nothing moves.
- [ ] **Step 2: Run** `cargo test -p fake-tools --test scripts` on the Mac: the needle test FAILS (the Windows-only
  ones fail on CI).
- [ ] **Step 3: Implement.** `$user = whoami` once, used by the principal and the trigger; the action's argument
  `--no-window` or `--no-window --data $Data`; `Register-ScheduledTask ... -Trigger $trigger`; `$command` for the
  no-answer text stays without `--no-window`; `Get-NoAnswerText`'s two sentences say "the task's hidden console
  window"; the header and the settings comment say the task starts at the owner's sign-in, 30 s after it, with its
  console window hidden, and that the script still starts it at once.
- [ ] **Step 4: Run** the scripts tests on the Mac: pass; CI's Windows job passes the parse and call tests.
- [ ] **Step 5: Commit** `scripts: the engine's task starts at sign-in with no window (OR-4, OR-10)`.

### Task 5: The notes and the documents

**Files:**
- Create: `docs/phase3/engine-start.md`
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (part 4.1's sentence on the development script),
  `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md` (part 3.1: no trigger; part 3.8 if it names the
  window), `docs/phase2/engine.md` if it says the task has no trigger, `README.md` (the install steps: `share-login`
  once in a prompt that is not elevated; the engine comes back at sign-in).

- [ ] **Step 1:** Write `engine-start.md`: the rulings OR-3, OR-4, OR-10 quoted; the trial (parts 1 and 2, with
  what each showed, no host, share or user name); the design in short; the build (commits, test counts from the last
  Mac run and CI); the builder's calls as rulings `ES-E1`... for the owner; known limits; the install at the mini PC
  and its result (filled in at Task 6).
- [ ] **Step 2:** Amend the design sentences and the README.
- [ ] **Step 3:** `grep -rn -i -E 'no trigger|console window' docs README.md scripts` shows no stale sentence.
- [ ] **Step 4: Commit** `docs: the engine's start and share login (OR-3, OR-4, OR-10)`.

### Task 6: Pull request and install (owner's steps)

- [ ] **Step 1:** Push the branch, open one pull request against main, CI green on Linux, macOS and Windows.
- [ ] **Step 2:** Ask the owner for the install (the release zip of the head, or the build's programs, through
  `scripts/engine-task.ps1`), then for `share-login` typed by them in a prompt that is not elevated, then for a
  restart; after their sign-in, check without any `net use`: the task started the engine, no console window,
  `lazymkvctl selftest` 11 of 11. Record the result in `engine-start.md` and push.
