# The engine's start and share login (OR-3, OR-4, OR-10)

These are the notes of the work on three of the owner's rulings of 2026-12-14 at phase 3's acceptance (pull request
krcm0209/lazymkv#60, `docs/phase3/acceptance.md`), branch `engine-start-share-login`, pull request
krcm0209/lazymkv#64. It is later work, not tied to a phase. The design is
`docs/superpowers/specs/2026-12-14-engine-start-and-share-login-design.md` ("the design"), which the owner approved on
2026-12-14, and the plan is `docs/superpowers/plans/2026-12-14-engine-start-and-share-login.md` ("the plan"). "Ruling"
below means a decision with its reason and its cost if it is wrong; the rulings made while the work ran are named ES-E1
to ES-E17, and the owner accepted all of them as recommended on 2026-12-15 (Rulings, below).

## The owner's rulings

From `docs/phase3/acceptance.md`:

- **OR-3 (on AC-3, the share login): "Design a fix next".** "It becomes its own small task: first a trial on the mini
  PC of which way Windows allows (the engine connects at each start with its own stored login, or a login is stored
  from the non-elevated side), then the build. Until then the owner runs `net use` in an elevated prompt after a
  restart or a sign-out."
- **OR-4 (on AC-3, the task's trigger): "Yes, at sign-in".** "The engine's task gets a sign-in trigger. It is a
  standing change on the mini PC, made at the next install."
- **OR-10 (on AC-8): "Start with no window".** "The task will start the engine hidden: a small change to the start
  script, in effect at the next install."

The owner chose way A of the design and a second trial in the signed-out-and-in state ("Yes, both"), and the build in
this session ("Native, here").

## What was wrong

Since the 2026-12 security update on the mini PC's preview build of Windows, the elevated half of the owner's logon,
where the engine runs, has no usable saved login for the share after a restart or a sign-out: the share refuses the
engine's own access (Windows error 1326), and Credential Manager refuses to list or store anything on that side (error
1312). So `lazymkvctl secret set` of a share's login, which runs in the elevated engine, could not store one, and the
owner typed `net use` in an elevated prompt after each restart (AC-3). The engine's task had no trigger, so after a
restart the engine stayed down until started by hand (AC-3), and the task's console window could be closed at the
desktop, which stopped the engine without its request (AC-8).

## The trial

### Part 1 (2026-12-14)

Run with made-up values only, through one-off desktop-session tasks at both run levels, in the logon session where
the owner had typed `net use` on 2026-12-11. Every one-off task and value was removed after it.

- The mini PC uses plain UAC (admin approval mode 1), not Windows' Administrator protection.
- In that session the elevated side now lists and stores Credential Manager entries, which failed with 1312 on
  2026-12-11 before the owner's `net use`. So an elevated connection with an explicit login most likely gave the
  elevated half its credential store back, until the next sign-out or restart.
- An entry in lazymkv's format (generic, user name `lazymkv`, the UTF-8 value `user` newline `password`, persisted
  for the machine) stored at the limited level is read by name, its value equal, at the elevated level, which can also
  remove it. On 2026-12-11, in the refusing state, the elevated side also read lazymkv's own entries by name.
- DPAPI, at both scopes, works at both levels.
- A console program the task starts gets a classic console window (conhost, not Windows Terminal). Detaching from the
  console (`FreeConsole`) leaves that window open as long as the program runs; hiding it (`ShowWindow` with `SW_HIDE`)
  hides it.

So way A: the owner stores lazymkv's share login from the side that is not elevated, and the engine's existing
fallback (design part 6.1 of phase 2, P7: try the session's own access, and on a refusal connect with lazymkv's stored
login) reads it by name.

### Part 2 (the state right after a sign-out and sign-in)

Run on 2026-12-15 with the same made-up values and the same one-off tasks, in a new logon session: the owner signed
out and in, opened nothing, and typed no `net use`. The engine had stopped at the sign-out. Every one-off task and
value was removed after it.

- The limited level lists, stores and reads lazymkv's entries, and DPAPI works at both scopes.
- The elevated level is refused listing and storing (1312), as on 2026-12-11. It reads the entry stored at the limited
  level by name, its value equal, and DPAPI works at both scopes, including what the limited level protected.
- The elevated level cannot remove that entry: the delete answers 1168 (not found) for the entry it has just read, and
  the entry stays.
- Then the owner typed `net use` for the share in an elevated Command Prompt, with an explicit login, in the same logon
  session. After it the elevated level lists, stores and removes entries, and a removal there is seen at the limited
  level. So it is the elevated `net use` that gives the elevated half its credential store back, as part 1 supposed.

So way A holds in the state a restart or a sign-out leaves: lazymkv's login, stored from the limited side, is read by
the elevated engine. The removal reported a false success, fixed afterwards on the owner's word (built item 7).

The trial was closed with the owner's yes ("Yes, close it"): the engine's task was started again, with the build it
had, and `selftest` passed all 11 checks, and the trial's folder on the mini PC was deleted.

## What was built

1. **`lazymkvctl share-login SHARE`** (`crates/ctl/src/share_login.rs`), one of the commands lazymkvctl runs itself
   with no engine and no pipe, so it works in a Command Prompt that is not elevated. SHARE is `\\server\share` or a
   root below it, read as the engine reads a root (`share_of`). It writes `user name for \\server\share: ` on standard
   error and reads a line, then `password (not shown): ` and reads a line with the console's echo off, turns the echo
   on again however that read ends, and stores `user` newline `password` under `share:\\server\share` in Credential
   Manager, the entry the engine's share connector reads. On success it prints `stored lazymkv's login for
   \\server\share; the engine uses it when the share refuses the engine's own access`. It prints neither the user name
   nor the password. Exit codes: 0 stored; 1 refused (an empty user name or password, input that ends, text that is
   not UTF-8, or the store's refusal); 2 an argument error; 4 on Linux and macOS, which have no Credential Manager.
   When the store refuses with 1312 a second line says `this prompt cannot store a login; run lazymkvctl share-login
   in a Command Prompt that is not elevated`.
2. **`secret set` meeting 1312.** When the store refuses the engine's `secret_set` of a share's login with 1312, the
   refusal adds `an elevated program cannot store a login in this Windows session: run lazymkvctl share-login
   \\server\share in a Command Prompt that is not elevated`. Other secrets, and other codes, keep the plain refusal.
   Amended 2026-12-30 (phase 5a, the desktop app's set-up): for any other secret the refusal with 1312 now names
   `lazymkvctl store-secret` and the secret's name. Other codes keep the plain refusal.
3. **`lazymkv-engine --no-window`** (`crates/engine/src/lib.rs`, `native.rs`): the usage line is now `usage:
   lazymkv-engine [--no-window] [--data DIR]`. With `--no-window` the engine hides its console window right after
   reading its arguments, before the elevation check, and every refusal after that goes to the hidden window.
   `platform::win::hide_console_window` does `ShowWindow(GetConsoleWindow(), SW_HIDE)` when the engine is the only
   process on its console, as when the task starts it, and leaves a console it shares, such as a Command Prompt's,
   shown;
   `platform::win::set_input_echo` turns `ENABLE_ECHO_INPUT` off and on and leaves standard input that is not a console
   alone. On Linux and macOS the argument is accepted and the binary exits 1 as before.
4. **`scripts/engine-task.ps1`.** The task's action is `lazymkv-engine.exe --no-window [--data DIR]`. The task gets a
   sign-in trigger for the task's own user (`whoami`), with a 30-second delay so the network and the share are up.
   The settings stay (no time limit, priority 7, `-MultipleInstances IgnoreNew`, so a sign-in while the engine runs
   changes nothing), and the script still starts the task at once. When `lazymkvctl status` never answers, its text
   now says that a start-up refusal goes to the task's hidden console window, and the command it prints, without
   `--no-window`, shows it in the console it is run from.
5. **The run folder's access list** (the owner's ruling "Add execute" on review C1, below): `C:\lazymkv\run` gives the
   owner's account read and execute instead of read (`platform::security::run_folder_sddl`, `D:PAI(A;OICI;FA;;;SY)
   (A;OICI;FA;;;BA)(A;OICI;FRFX;;;<owner>)`), so the run folder's `lazymkvctl.exe` starts from a Command Prompt that
   is not elevated. Execute adds no write right, and the owner's account could already read, and so copy and run,
   every program there. The data folder keeps read only.
6. **Documents.** Spec part 4.1's sentence on the development task, the phase 2 design's parts 3.1, 3.5 and 3.9 and
   its P5, the README and CONTRIBUTING (ES-E16).
7. **`secret unset` meeting 1168** (the owner's "Yes, fix it here", after part 2 of the trial and the install). Where
   the elevated store refuses, CredDeleteW answers 1168 (not found) for an entry that is there, and the store read
   1168 as nothing stored, so `secret unset` of a share's login said it was removed while the entry stayed and the
   engine went on using it. `CredentialStore::remove` now asks `platform::shares::removal_result`, which on 1168 reads
   the entry by name, as that side still can: when nothing reads it is Ok as before, and when the entry is still there
   the removal is refused with `Credential Manager could not remove the entry lazymkv:share:\\server\share: it
   answered that there is none (...), but the entry is still there, as an elevated program finds after a restart or a
   sign-out on some Windows builds; remove it at the desktop in Credential Manager, under Windows Credentials`, after
   the engine's `<name> could not be removed: `, and the engine's list of stored share logins is left as it was.
   Other errors keep their text and read nothing.

### The commits

- `df5d188` the design; `5fcf6a1` the plan.
- `9824fc8`, `a8d93b7`, `f0fc767`: the tests of the console calls, `--no-window` and the script, first, with stubs
  that panic, pushed as the draft pull request so that the Windows job could show them failing; `969a37f` let the
  stub compile on Windows (ES-E10).
- `574ef46` `share-login` and the 1312 sentence, with their tests, red on the Mac first.
- `fc4f36d`, `81aef76`, `aaae468`: the console calls, `--no-window` and the script.
- `53cd565` main (`1454460`, phase 3's acceptance) merged in (ES-E11).
- The review's fixes, below; `cad24ae` main (`f15ef0d`) merged in (ES-E16); `b6da90d` the install's notes; the
  `secret unset` fix (built item 7) in the commit after it.

## The whole-branch review

A fresh reviewer read the branch at `7c19f6d` on 2026-12-14. Its findings and what became of each:

- **C1 (critical): the installed `lazymkvctl.exe` could not start from a prompt that is not elevated.** The run folder's
  protected list gave the owner's account read only (`FR`, which holds no execute right), and in a token that is not
  elevated the Administrators entry grants nothing. Confirmed on the mini PC by reading the list, unchanged. The owner
  ruled "Add execute" on 2026-12-14 (built item 5); tests `the_run_folder_descriptor_adds_execute_for_the_owner`,
  `the_run_folders_list_is_the_data_folders_with_execute_for_the_owner` and, on Windows,
  `the_run_folders_list_reads_back_as_read_and_execute`.
- **C2 (critical): a Windows-only test still expected the old usage line** (`crates/engine/tests/binary.rs`). Fixed.
- **I1: no CI run had built the Windows code yet.** Pushed; see Tests.
- **M1, graded up to important: `--no-window` typed at a Command Prompt hid the prompt's own window.** Fixed (ES-E14);
  test `a_console_shared_with_another_process_is_left_alone`, seen failing on Windows before the fix.
- **M5, graded up to important: ES-E7 gave a wrong reason.** Rewritten.
- **M6: `crates/engine/src/main.rs`'s first line still said `[--data DIR]`.** Fixed.
- Left as minor, for the owner: M2, a failed `SetConsoleMode` at the password is ignored, so in that rare case the
  password would show under "(not shown)"; M3, Ctrl+C at the password prompt leaves the console's echo off (Command
  Prompt and PowerShell reset it); M4, no test pins that `share-login` keeps the share's typed case, which works
  because Credential Manager compares names without regard to case; M7, the hints do not quote the share and do not
  say "at the machine's desktop" (an SSH logon also gets 1312); M8, phase 2 design part 3.1 still opens "The task has
  no trigger;" before its amendment.

## Rulings

The owner merged the pull request (krcm0209/lazymkv#64) on 2026-12-15 as main `6cdc775`. Asked then for the rulings
left open, the owner answered **"accept all the rulings as recommended"**. So ES-E1 to ES-E17 below are accepted as
written. The review's minors M2, M3, M4, M7 and M8 are not rulings and stay as listed under the review.

- **ES-E1.** `share-login` is one of lazymkvctl's own commands (`OWN_COMMANDS`, now `licenses`, `export-models`,
  `share-login`), listed with them in the help, since it needs no engine. ctl's tests that pin that list and the help
  now name it. Cost if wrong: one line of the help moves.
- **ES-E2.** The prompts and refusals go to standard error and the success line to standard output, as lazymkvctl's
  other commands split them; the user name is read with the echo on, since it is no secret. Cost if wrong: the user
  name shows on the screen as it is typed.
- **ES-E3.** A line ends at `\n`, with one `\r` before it removed and nothing else trimmed, so a password with spaces
  at either end is stored as typed; the last line may lack its `\n`, so piped input works. Bytes that are not UTF-8
  are refused, as `share_credential` reads text. Cost if wrong: a password whose last character is a `\r` cannot be
  typed.
- **ES-E4.** The echo is a seam (`Vault::echo`), turned off just before the password's prompt and on again after the
  read on every path, an input that ends included. Off Windows and in tests the seam does nothing or records the calls;
  on Windows it is `set_input_echo`, which changes nothing when standard input is not a console. Cost if wrong: none
  seen; a failed `SetConsoleMode` is ignored, so the password could then show as typed.
- **ES-E5.** The 1312 sentence is chosen by the text `(os error 1312)` in the store's refusal, which is how
  `CredentialStore` writes Windows' error in its message, in both lazymkvctl and the engine. Cost if wrong: if that
  text changed, the hint would be missing and the refusal itself would still show.
- **ES-E6.** The engine's hint is given only for a share's login (`share:` names): the TMDb token and the webhook are
  stored already, and storing them anew where the elevated store refuses is a known limit (the design's non-goals).
  Amended 2026-12-30: they have a hint too, since `lazymkvctl store-secret` stores them from a prompt that is not
  elevated.
- **ES-E7.** `--no-window` hides the window after the arguments are read and before anything else; a usage error comes
  first only because the arguments must be read to see `--no-window`. The task's console closes as soon as the engine
  exits, so no refusal, before or after the hiding, can be read there; the task script's text gives the command that
  shows it. That a process without a console window has nothing to hide is not an error. Cost if wrong: none seen.
- **ES-E15.** CI's Ubuntu job on `bcf3611` failed `each_in_flight_action_cancels_to_its_design_part_9_4_event`
  (`fake-tools/tests/engine_ipc.rs`), a test this work does not touch: its last check read the last notification as
  soon as `cancel` answered, but the engine's notifier thread delivers it a moment later. The race was reproduced on
  the Mac by slowing the test sink's delivery for one run (the test failed), and the check now waits for the
  notification, as the harness waits for any other thread's effect (it passed with the slowed sink). Cost if wrong:
  none; the check asserts the same notification.
- **ES-E14 (whole-branch review M1).** `hide_console_window` hides the window only when `GetConsoleProcessList` finds
  the engine alone on its console, as the task starts it. `lazymkv-engine --no-window` typed in a Command Prompt would
  otherwise hide the prompt's own window until the sign-out, with the engine running out of sight. Cost if wrong: if
  Windows ever put another process on the task's console before the engine's start, the window would stay shown.
- **ES-E8.** `NativeOptions` gains `hide_window`, a seam the engine's tests set to a flag; None, the production value,
  calls `hide_console_window`. The tests pin that the hiding comes before the elevation refusal, that nothing is
  hidden without `--no-window`, and that a usage error comes before it.
- **ES-E9.** The trigger is the task's own user's sign-in with a 30-second delay (the design's item 4).
  `-MultipleInstances IgnoreNew` already keeps a second engine from starting. Cost if wrong: an engine that starts
  before the network is up meets the share later, through the waiting states.
- **ES-E10.** The first Windows run of the stubs stopped at a compile error: the engine's `run` names every field of
  `NativeOptions`, and the new field was missing there. It was fixed in a commit of its own, `969a37f`, before the
  code, so the next run showed the tests failing for the right reason.
- **ES-E11.** Main moved to `1454460` (phase 3's acceptance) after the branch was cut from `26691b3`. It was merged in
  rather than rebased, so the draft pull request's commits keep their ids; the documents this work changes (the README
  and spec part 4.1) were changed by that merge first.
- **ES-E12.** `share-login` refuses extra words and a SHARE that is not a network share (exit 2, in argparse's words
  like lazymkvctl's other argument errors), and stores nothing then.
- **ES-E13.** Only sentences that describe the task as it is now were amended. Records of what was decided or approved
  earlier keep "no trigger" and "the console window shown" as history: phase 2's notes (`docs/phase2/engine.md`), its
  plan, and the phase 2 design's list of the owner's yeses and its table of new spec sentences. Cost if wrong: a
  reader of those records meets the old task, with this file one search away.
- **ES-E16.** Main moved again, to `f15ef0d`, and rewrote the README for users (#65) while this branch was open, so the
  README conflicted. Main was merged in, again rather than rebased. The README takes main's text; this branch's two
  facts went into it: the "Network shares" note now gives `share-login` from a Command Prompt that is not elevated,
  with the elevated `net use` kept as the other way, and the "Start at sign-in" row says the task script does it on
  the maintainer's machine and is still "Not yet" otherwise. The maintainer's own paragraph (the mini PC, its update,
  `C:\lazymkv\run`) was dropped from the README, as main moved such matters to CONTRIBUTING, whose line on
  `engine-task.ps1` now names the sign-in start and `--no-window`. "The engine's window" note stays: a user's engine,
  started from their own PowerShell, shares that window, which `--no-window` leaves shown. Cost if wrong: a wording
  change in the README.
- **ES-E17 (built item 7).** The decision lives in `platform::shares`, compiled and tested on every system, with the
  read as a closure, so the Windows store only supplies CredDeleteW's error and its own `get`. The refusal points to
  Credential Manager's window rather than adding a removal to `share-login`, which stays a command that only stores;
  `cmdkey` was not tried on this kind of entry, so it is not named. The refusal is for every secret, not only a
  share's login, since the TMDb token and the webhook meet the same 1168. The case cannot be made on continuous
  integration, whose elevated runner has a working store; the vault test's second `remove` of an absent entry still
  pins the Ok side on Windows. Cost if wrong: the owner removes the entry by hand once, as the refusal says.

## Known limits

- A window may show for a fraction of a second when the task starts the engine.
- If Windows ever hosts the task's console in Windows Terminal, hiding the console window would not hide Terminal's
  window. The trial found conhost.
- A start-up refusal goes to the hidden window; the task script's text gives the command that shows it.
- Any program of the owner's account can read lazymkv's stored login, as with every Credential Manager entry (phase 2
  design part 6.1).
- Changing the TMDb token or the webhook where the elevated store refuses still needs the owner's elevated `net use`
  first (part 1 of the trial), or waits for a later change. Amended 2026-12-30: that change is `lazymkvctl
  store-secret`, run from a prompt that is not elevated.
- The sign-in trigger starts the engine at a sign-in only; an engine that stopped on its own stays down until the next
  sign-in or a start by hand.
- `secret unset` where the elevated store refuses (after a restart or a sign-out) cannot remove a secret: it says so
  and names the entry to remove in Credential Manager at the desktop (built item 7), or the owner's elevated `net use`
  comes first.

## Tests

The new tests:

- `platform::win::console`: `a_new_console_window_is_hidden`, `a_process_with_no_console_hides_nothing`,
  `echo_is_turned_off_and_on_at_a_console_and_left_alone_elsewhere` (Windows only, each in a child process).
- `engine` (`lib.rs`): `data_and_no_window_are_optional_in_either_order`, and the usage line in the two usage tests.
- `fake-tools/tests/engine_native.rs` (Windows only): `no_window_hides_the_console_first_even_for_a_refusal`,
  `without_no_window_nothing_is_hidden`, `a_usage_error_comes_before_the_hiding`.
- `ctl` (`share_login.rs`): eight tests, of the stored value, piped lines, a root below the share and forward slashes,
  argument errors, an empty or missing line with the echo restored, the 1312 sentence, no vault, and the help.
- `fake-tools/tests/engine_ipc.rs`: `a_share_login_the_store_refuses_with_1312_names_share_login`.
- `fake-tools/tests/scripts.rs`: `the_task_script_names_the_task_the_run_folder_and_the_sign_in_trigger`, the hidden
  window in the no-answer text, `the_run_folders_list_is_the_data_folders_with_execute_for_the_owner` and, on Windows,
  `the_run_folders_list_reads_back_as_read_and_execute`.
- `platform::security`: `the_run_folder_descriptor_adds_execute_for_the_owner`.
- `platform::shares` (built item 7): `a_delete_that_finds_no_entry_while_the_entry_still_reads_is_refused` and
  `a_delete_that_finds_no_entry_is_ok_when_none_reads`, seen failing on the Mac before the fix (the first got Ok, the
  second never read the entry), and `another_refused_delete_keeps_its_text_and_reads_nothing`, which passed before it,
  as it pins the text kept.
- `platform::win::console` (Windows only): `a_console_shared_with_another_process_is_left_alone`.

The runs:

- CI on the stubs: on `f0fc767` the Windows job stopped at a compile error (ES-E10); on `574ef46` it failed the two
  `--no-window` tests of `engine_native.rs` because the stub refused the argument, and Ubuntu failed the script test.
  The console probes' failure was not seen, since CI stops at the first failing test file; their stubs panicked.
- CI on `bcf3611` (the code, with M1's test before its fix): on Windows every new test passed but
  `a_console_shared_with_another_process_is_left_alone`, whose inner probe printed `shared hidden=true after=false`;
  Ubuntu failed the notifier race of ES-E15.
- CI on `f83b0ab` (the code with every fix): green on all three systems. Summed over each job's test runs, Windows
  4765 passed and 14 ignored, Ubuntu 4684 passed and 5 ignored, macOS 4645 passed and 5 ignored, none failed.
- The Mac, on the code: 4637 passed, 5 ignored, and 3 failed, the real-mkvmerge tests of `layer2.rs`, which fail
  only because `CI` was set for the run and the Mac has no mkvmerge.
- The Mac, after main was merged in at `f15ef0d` (ES-E16): 4867 passed, 5 ignored, and the same 3 failed.
- The Mac, with the `secret unset` fix (built item 7): 4870 passed, 5 ignored, and the same 3 failed.
- CI on `9e1cccc` (the `secret unset` fix): green on all three systems, Windows 4984 passed and 14 ignored, Ubuntu
  4912 passed and 5 ignored, macOS 4873 passed and 5 ignored, none failed; on Windows the vault tests, whose removals
  now go through `removal_result`, passed.

## The install at the mini PC

Run on 2026-12-15, each step with the owner's yes, with the release zip the Release workflow built for `cad24ae` (the
pull request merged with main, whose own CI run was green on all three systems: Windows 4981 passed and 14 ignored,
Ubuntu 4909 passed and 5 ignored, macOS 4870 passed and 5 ignored, none failed).

1. **The deploy** ("Yes, deploy"). The zip's SHA-256 was checked against the run's `SHA256SUMS`, the zip and this
   branch's `engine-task.ps1` were copied to the mini PC, and the engine, idle with every job filed or discarded, was
   stopped with `lazymkvctl stop`. The first run of `engine-task.ps1 -Zip ... -Sha256 ...` refused before changing
   anything, because `C:\lazymkv` lets every signed-in user write (Owner decision 13 of phase 2); with the owner's yes
   ("Yes, accept it") the second run passed `-AcceptWritableBuild`, as every install since phase 2 has, printed the
   one `accepted:` line for `C:\lazymkv` and ended `ENGINE-TASK-DONE status=ok`. The task then ran `...\bin\lazymkv-
   engine.exe --no-window`, at the run level Highest and the logon type Interactive, with one trigger, at the owner's
   sign-in with a delay of 30 seconds; the run folder's list read back as `D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)
   (A;OICI;0x1200a9;;;<owner>)`, read and execute; the installed `lazymkvctl` lists `share-login`; and `selftest`
   passed all 11 checks, on the owner's elevated `net use` of that morning.
2. **The login** ("Login stored"). The owner ran the run folder's `lazymkvctl.exe share-login` with the share in a
   Command Prompt that was not elevated, at the mini PC's desktop, and typed the login themself. It was not read back
   over SSH, whose logon session has no credential store.
3. **The restart.** The owner restarted the mini PC, signed in, and opened nothing: no `net use`, no File Explorer on
   the share.
4. **After the sign-in.** Windows started at 09:39:41 and the owner signed in at 09:39:52; the task started the engine
   at 09:40:28, 36 seconds later (the trigger's delay is 30 seconds), in the owner's desktop session, and the engine's log says `engine started` at
   09:40:32. `selftest` passed all 11 checks, the three share roots among them, each taking a write, a rename and a
   delete. The engine's log has no refusal from the share since the restart; its last ones (error 1326) are of
   2026-12-11, before that day's `net use`. No log line names the way the engine reached the share, but in this state
   the elevated side's own access is refused (error 1326, seen after a restart and after a sign-out on 2026-12-11),
   so the login stored by `share-login` is the one it used. The owner saw no window of the engine's after signing in ("No window").

So OR-3, OR-4 and OR-10 hold on the mini PC: after a restart the engine starts by itself, hidden, and reaches the
share with no `net use`. The zip and the script copied for the deploy are in `C:\lazymkv\tmp\install-cad24ae`.
