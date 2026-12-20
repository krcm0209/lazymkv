# Menu Runtime Step 2: The Launcher in Rust, and Its Proof — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv has its own launcher, written in Rust, that starts the menu driver inside the containment the trial
proved, and that launcher is proven on the Windows machine with CI's programs and step 1's driver: the containment
table in two folders, the Java table, the set-up without raised rights, the first disc three times an entry, then
the 13 maps. Nothing reaches a release in this step, and no shipped program uses the launcher yet.

**Architecture:** Two new workspace members and nothing else in the lock. `lazymkv-menu-launch` is the launcher: a
crate with no dependency but `windows-sys`, whose Windows calls all sit in one module with a safe face, and whose
rules (arguments, spelling, the result line, the environment) are plain Rust tested on every system.
`lazymkv-menu-proof` is test only and never shipped: the probe (one verb, one line) and the table (one command that
runs every row and counts). Test builds of the launcher, each leaving one protection out, are made by a compiler
setting that no cargo feature can switch on. The Java table's host and its made-up class are built by the menu
runtime's build job, so the host links the preparations that ship. A workflow of its own builds all of it, tries a
contained start on a hosted runner, and keeps the programs as an artifact for the Windows machine.

**Tech Stack:** Rust 1.100.1 (the pin), `windows-sys` 0.61.2 (already in the lock), bash and jq for the digest
script, the menu runtime's build (C and Java 17 on the runner, step 1), GitHub Actions. On the Windows machine:
CI's programs, the Java 8 installed there, Windows' own `icacls`, `tar` and Task Scheduler. No new crate from the
registry.

**Spec:** `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"), parts 7, 8, 10 to 16,
18 and 19. Step 1's notes: `docs/menu-agent/runtime-step-1-build.md`, "What step 2 takes from this one". The
runner's contract with a launcher today: `docs/menu-agent/menu-command.md` and `crates/tools/src/menu_run/`. "The
trial" is agent mode's Windows step; its C launcher, probe and tables are on a local branch that was never
published, frozen at commit `e2572dc`, and are read with `git show e2572dc:experiments/menu-spike/win/<file>`. That
branch is never checked out here and never pushed, and its files are not copied into this repository (RD-21): the
port is written from the design's part 13 and from that code as a reference.

## Seven questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it. Question 1 is the stop the
design sets before this step ("the plan, with the lock's delta"). Every push, pull request, download and action on
the Windows machine is still asked by name at its own stop (Task 0).

**The owner's answers, 2026-12-19:** "Yes, as recommended", to all seven, with the build run task by task by
subagents. That holds the yes to question 1 (the lock's delta, stop S0) and to question 7 (the download of the
Windows target, stop S1).

1. **The lock's delta.** `Cargo.lock` gains two entries and nothing else: `lazymkv-menu-launch 0.0.0` and
   `lazymkv-menu-proof 0.0.0`, each with the one dependency `windows-sys 0.61.2`, which the lock already holds for
   the platform crate. No package from the registry is added, and no version moves.
   - **Recommended: yes.**
2. **Where the unsafe module sits.** The design says the calls into Windows stay in one module "beside the platform
   crate's process guard and user start", and leaves the split to the plan. This plan puts the module inside the
   launcher's own crate, and the launcher links nothing of lazymkv's.
   - **Recommended: the launcher's own crate.** The launcher's proof is tied to a digest of the code it is built
     from (RR-5). If it linked the platform crate, every change to that crate would move the digest and ask for
     the tables and the first disc again on your machine. With its own crate the digest covers exactly its own
     files, the toolchain's pin and the lock's entries for `windows-sys`.
   - The cost: two things are written a second time in about 150 lines (an owned handle, a job object), because
     the platform crate's are private to it and made for another purpose.
3. **The driver changes once more, now.** Step 1 left two points in the driver's code for step 2 or 3 (a
   picture's name from a script is not checked, so `../` in it writes outside the out folder; one allocation is
   used unchecked), and two small gaps in the build inputs' digest.
   - **Recommended: fix all four in this step, before the proof.** The driver's hash is then recorded again, by
     two CI runs, as step 1 did. A fix after the proof would need the two tables and the first disc again
     (RD-28).
   - The other answer leaves them to step 3, which then repeats part of this step's proof.
4. **A path with a letter outside ASCII is refused.** Found for this plan: the driver takes its arguments in
   Windows' older text form, and libbluray then reads them as UTF-8, so a disc tree or a session under a folder
   whose name has such a letter cannot be opened. A Windows user whose own folder has one (the work folder is under
   it) would get a failed first session with no clear cause.
   - **Recommended: the launcher refuses such a path with a reason of its own (`reason=ascii`), nothing made, and
     the limit is written into the notes for step 3's job line.** Making such paths work is its own later piece of
     work (the driver, libbluray's Java side and Java 8 each read text their own way).
   - The cost: such a user gets no menu maps until that work is done.
5. **How the 13 maps are replayed.** The runner speaks only the v1 runtime file until step 3.
   - **Recommended: the repository's own `lazymkv-dev menu replay`, through a v1 runtime file that names the new
     launcher and passes its three folders as launcher options.** No runner code changes in this step. That
     command plays every scripted entry: 340 for the 13 maps, the design's 317 among them (the other 23 are the
     choices at level `read`); the notes give both counts. For this the launcher accepts a programs' folder that
     stands beside `disc\` and `run\` under the work folder, and refuses the two placements that would break a
     rule (MR2-R6). The release's two-folder layout is proven here by the table, and with real discs in steps 3
     and 5.
   - The other answer builds the runner's second layout now, which is step 3's work.
6. **The Java table's host and class.** They are written anew (the trial's stay unpublished) and built by the menu
   runtime's build job as test-only files in a `test\` folder of its artifact. The host links the same preparation
   code as the driver.
   - **Recommended: yes.** They are never shipped; the three shipped files and their names do not change.
7. **A download onto the development machine: the Windows target of the pinned toolchain.** The development
   machine cannot compile the Windows code today, so every mistake in about 4,000 lines of it would first show in
   CI. `rustup target add x86_64-pc-windows-msvc` for toolchain 1.100.1 lets `cargo check` type-check it there. It
   runs nothing and links nothing.
   - **Recommended: yes.** Without it the build needs many more pushes, each asked by name.

## What was read for this plan

| What | Where | What it gave |
|---|---|---|
| The design, whole | the spec above | part 13's rules and seven changes, part 8's digest, part 12's set-up, part 14's CI, the stops of step 2 |
| Step 1's notes | `runtime-step-1-build.md` | the artifact and its hashes, the older C runtime, the digest's two gaps, the driver's two points, the entry list to keep |
| The trial's launcher, whole | `sbrun.c`, 2,900 lines | its command line, the launch in order, every protection, the grants, the checks on the suspended process, the caps, the result line, the set-up, the lock; 89 Windows functions, none of them from `ntdll` |
| The trial's probe and tables, whole | `probe.c`, `contain_test.py`, `jvm_test.py`, `jvmhost.c`, `Probe.java`, `build.sh`, `RESULTS.md` | 41 verbs; 109 rows (97, 2, 10); five test builds; the Java table's 20 rows (17 judged); how a row is run and judged |
| How a launcher is started today | `crates/tools/src/menu_run/` (`runtime.rs`, `session.rs`, `launch.rs`, `replay.rs`), `menu-command.md` | the v1 file, the argument list, the last line's reader, the folder layout, what `menu replay` plays |
| The workspace and CI | `Cargo.toml`, `Cargo.lock`, `.cargo/config.toml`, `crates/platform/`, `.github/workflows/`, `packaging/` | how a member is added, the lock's exact gain, the platform crate's conventions, the two tests that read `ci.yml`'s text |
| `windows-sys` 0.61.2's source | the registry's copy on the development machine | every call the port needs is declared there, the calls of `ntdll` that open a file relative to a handle included |

Found, and used below:

- **The trial refused a space for one reason.** Its command line was quoted correctly. The session's path was pasted
  unquoted into `JAVA_TOOL_OPTIONS`, where a space ends an option.
- **Java 8 ignores a long `JAVA_TOOL_OPTIONS` without a word.** It reads the variable into 1,024 bytes (HotSpot's
  `arguments.cpp`, from memory; the Java table's `hello` row shows whether the options were taken).
- **The driver's arguments are not Unicode** (question 4).
- **A v1 runtime file can start the new launcher unchanged:** `launcher_options` is passed as it is, after
  `--time-cap T` and before the disc tree.
- **A subfolder of `C:\` made by an administrator can be written by ordinary users,** by what it inherits (from
  memory of Windows' defaults; the staging reads the list and sets it, Task 13).
- **Whether a contained program starts on a hosted runner** is not known. The workflow tries it (Task 11).

## This plan's rulings (MR2-R1 to MR2-R20)

Each with what it costs if wrong. Rulings made while building are MR2-E1 onwards, in the ledger and the notes.

- **MR2-R1. Names.** The launcher is `lazymkv-menu-launch.exe` (`crates/menu-launch`); the probe and the table are
  `lazymkv-menu-probe.exe` and `lazymkv-menu-table.exe` (`crates/menu-proof`). The profile is `lazymkv.menu`. The
  launcher's lock is `launch.lock` in the work folder. Cost: step 4's lists gain these names.
- **MR2-R2. The launcher's crate links only `windows-sys`** (question 2). All unsafe code is in its module `win`;
  the crate denies unsafe code everywhere else. Cost: see question 2.
- **MR2-R3. The command line.** Three forms, and no other:

  ```text
  lazymkv-menu-launch [--time-cap S] [--mem-cap-mb N] [--write-cap-mb N] [--free-floor-mb N] [--commit-floor-mb N]
                      --programs DIR --work DIR --java-home DIR  DISC_DIR SESSION_DIR PROGRAM [ARG...]
  lazymkv-menu-launch --setup --work DIR
  lazymkv-menu-launch --teardown --work DIR
  ```

  Options come before the three positions, in any order; a repeated option's last value stands, as in the trial.
  The ranges and defaults are the trial's: time 1 to 86400 (360), memory 16 to 65536 (1024), written 1 to 1048576
  (2048), free floor 1 to 1048576 (4096), commit floor 1 to 1048576 (2048). `--mitigations` and `--show-output` no
  longer exist and are refused as any unknown option is (RD-16). This is the argument list step 3's v2 form uses.
  Cost: a change of it after this step is a change to the launcher's code, proven again (RR-5).
- **MR2-R4. The spelling rules** for every folder and for the program: the trial's, with three changes. A space is
  allowed in a part of a path, but not as its last character (`reason=trailing`, as a last dot is). A character
  outside printable ASCII is refused (`reason=ascii`, question 4). A session path so long that `JAVA_TOOL_OPTIONS` would
  pass 1,000 bytes is refused (`reason=length`). Cost: a user with a very long or non-ASCII profile path gets a
  refusal, where the trial's launcher would have failed later.
- **MR2-R5. The folders.** The programs' folder, the work folder and Java's home are each opened without following
  a link, must be a folder, and must be spelled exactly as Windows names them (the trial's rule for its root,
  `reason=spelling`). The disc tree is under `WORK\disc\` and the session under `WORK\run\`, at most four parts
  below the work folder, as `menu-command.md` lays them out; the trial's third root, `test\`, is gone. The program
  stands directly in the programs' folder and ends in `.exe`. Cost: a Java home reached through a link is refused,
  so step 3's lookup must hand the launcher the real path.
- **MR2-R6. Two placements are refused** (`reason=overlap`): the work folder being the programs' folder or inside
  it (what the programs' folder lets the container read and run would then reach a session's files), and the
  programs' folder being inside `WORK\disc\` or `WORK\run\` (the sweep and the grants would reach it). A programs'
  folder beside `disc\` and `run\` is accepted (question 5). Cost: the launcher accepts a developer's one-root
  layout that no release uses.
- **MR2-R7. The launcher gives the container nothing on the programs' folder and nothing on Java's home.** The
  engine sets the entry on `menu-runtime\` in step 3 (RR-6), and Java stands where the container can read
  (RD-10). In this step's proof the entry is set by `icacls`, by name, with the identity the set-up prints. Cost:
  none; it is the design.
- **MR2-R8. The set-up** makes the profile and strips it, as the trial's did, and no longer touches any folder's
  list: the work folder is the user's own. It takes the work folder only to check it as a launch does (MR2-R5) and
  to hold the launcher's lock while it works. It is run without raised rights. The removal takes the container's
  entries off the work folder and deletes the profile; deleting the folder is the caller's. Cost: if Windows
  refuses the profile without raised rights, the step stops and the owner is asked (the design, part 12).
- **MR2-R9. Every walk is by handle** (the design's change 5): a child is opened with `NtCreateFile`, by its one
  name, relative to its parent's open handle, never following a link, and a folder is listed through its handle.
  This holds for the grants, the removal, the sweep, the size count, the descent to the disc tree and the session,
  and for every folder and file the launcher makes inside a session. The trial's limits stay (32 levels for a
  grant or removal, 24 for the size count, 200,000 entries), and passing one fails closed as it did. Cost: two
  calls of `ntdll`, which the trial did not use; both are documented and declared by `windows-sys`.
- **MR2-R10. The result line** is the trial's without `switches=`: `SBRUN rc=N cause=WORD [call=NAME error=E |
  reason=WORD] seconds=S peak_mb=M left=L [left_out=WORD] [program_rc=N [ran=1]] [floor=1] [tree=1]
  [revoke=failed] [status=0xXXXXXXXX]`, with the trial's seven cause words and its exit codes (64, 65, 70, 71, 72,
  73). The first failure names `call` and `error`. Nothing else is ever written to standard output in a run, and
  nothing to standard error. Cost: none known; the runner's reader takes the line as it is.
- **MR2-R11. The environment** is the trial's twelve variables, built from nothing, with the programs' folder where
  the trial had `bin` and `java`, and with the two paths in `JAVA_TOOL_OPTIONS` inside double quotes (a path
  cannot hold one). Cost: if Java 8 does not take the quotes, the `hello` rows fail and the step stops at the
  Java table.
- **MR2-R12. The test builds** are made by the compiler setting `--cfg lazymkv_menu_launch_leaves_out="WORD"`, for
  the six words `container`, `job`, `handles`, `lpac`, `station` and `mitigations` (the trial's five and one for
  the mitigations, which are now always on). No cargo feature exists for it, so `--all-features` and feature
  unification cannot reach it. A test build prints `left_out=WORD` in every line, and refuses to run unless its
  own file name starts with `lazymkv-menu-launch-no-`. Cost: six more release builds of one small crate in CI.
- **MR2-R13. The table's rows** are the trial's 109 by their ids, with the renames of Task 8, and 13 new rows for
  the design's changes that a probe can show: 122 rows. It passes with none failing, none skipped, at most the
  trial's two rows without a control (`clip`, `net.smb_pipe`), and the ten report-only rows reported. The change
  a probe cannot show, the walk by handle, is shown by Task 3's test instead. Cost: none known.
- **MR2-R14. The table is its own conductor.** It makes its folders, starts every step itself, reads a contained
  probe's line from the session's `stdout.txt`, judges, and prints. The trial's command file and its judge on
  another machine are gone. It prints a private value (a host, a folder of the user's) only as `@key@`. Cost: a
  fault of the table's own is found only by its unit tests and by reading its raw output.
- **MR2-R15. The Java table** is the trial's 20 rows and one more, `hello.space` (a session whose path holds a
  space): 18 judged, 3 report-only (question 6).
- **MR2-R16. The replays** are as question 5 says. The first disc is played with `--runs 3`: 7 entries, 21
  sessions. Cost: peak memory is not read, since the replay command does not keep the launcher's line; the
  trial's cap of 1024 MiB stands (the design, part 13).
- **MR2-R17. The launcher's inputs' digest** is the SHA-256 over these, each written as its name, its length and
  its bytes: `rust-toolchain.toml`; `.cargo/config.toml`; the lock's entries named `lazymkv-menu-launch`,
  `windows-sys` at the launcher's version, and `windows-link`; every `[profile.release...]` section of the root
  `Cargo.toml`; `crates/menu-launch/Cargo.toml`; and every file under `crates/menu-launch/src/`. The script prints
  it; CI keeps it beside the programs; the notes record the digest that was proven. Which key of the manifest
  holds it, and the gate's check, are step 4's. Cost: a change to a test inside `src/` moves it too.
- **MR2-R18. The driver's two points and the digest's two gaps** are fixed here (question 3). A picture's name is 1
  to 64 characters of `A-Z a-z 0-9 . _ -` and does not start with a dot; a line with another name is logged as `bad picture name` and skipped whole, as a
  line with an unknown key is today. A failed allocation ends the driver with a status of its own, 6, and the log
  line `out of memory`. Cost: a stored script with another name
  would no longer play; Task 9 counts them first.
- **MR2-R19. A workflow of its own,** `menu-launch.yml`. `ci.yml` is not changed: the two new members are built and
  tested by its three jobs as every member is. Cost: one more workflow to read.
- **MR2-R20. The folders of the proof** on the Windows machine: `C:\lazymkv-proof\` (programs, no space),
  `C:\Program Files\lazymkv-proof\` (programs, a space; RD-27), and under the user's local application data
  `lazymkv-proof\` (the first work folder, the replays' root, the outputs) and `lazymkv proof\` (the second work
  folder, with a space). All four are removed at the teardown. Cost: none known.

## Global Constraints

- The repository is public: no disc title, person's name, host, share or user name, and no agent program or
  model name, in any committed file, commit message or pull request text.
- The trial's private folder on the development machine is read only and is never listed plainly; discs are named
  only `dNN`. The trial's local branch is read with `git show` only, never checked out, never pushed, and no file
  of it is copied here.
- Every push, pull request, download and action on the Windows machine is asked of the owner by name, each time.
- Commits are signed, by the owner's identity alone, with no line that credits an agent.
- `Cargo.lock` changes by the two entries of question 1 and by nothing else. No crate is added.
- The launcher's rules are the design's part 13, all of them. The values: 1024 MiB memory, a 2048 MiB commit
  floor, 2048 MiB written, a 4096 MiB free floor, 360 seconds.
- Fail closed: when any call that sets up the containment fails, the driver is never resumed. A row the port fails
  that the trial's launcher passed is a defect of the port.
- Every call into Windows is in `crates/menu-launch/src/win/` (and, for the probe, in `crates/menu-proof/src/win/`),
  one `unsafe` block a call with a `// SAFETY:` line above it, every handle owned the moment it is returned, as
  `crates/platform/src/win/` does it. Lines are at most 120 columns. `cargo fmt` is not run.
- A program that is for Windows only still builds on every system (`ci.yml` builds the workspace on three).
- No disc's code runs in CI and no made-up disc is built (RD-17). Java 8 is never shipped (RR-1).
- A proof fetches its sessions' logs and reads the copies back before any folder is deleted.
- No Mermaid diagram.

## Review Focus

The failure modes the design implies and no task's own tests would otherwise meet, most likely first. Each has its
test in the task named.

1. **A tree changed between two looks.** A folder inside a session is renamed and a link put in its place while
   the launcher walks. Expected: the walk stays on the folder it opened and touches nothing through the link.
   Test: Task 3, `the_walk_stays_on_the_opened_folder`.
2. **A killed launcher's leftovers.** The container's entries stay on a session folder. Expected: the next launch
   removes them before it grants anything, whatever that launch then does. Test: Task 5,
   `a_launch_sweeps_what_a_killed_one_left`.
3. **An argument that does not arrive whole.** A space, a quote or a trailing backslash in an argument of the
   driver. Expected: the driver sees the argument unchanged. Test: Task 2's quoting cases read back by Windows'
   own parser in Task 5, and the row `space.args`.
4. **A long or non-ASCII path.** Expected: refused before anything is made, with `reason=length` or
   `reason=ascii`. Test: Task 2, and the row `arg.non_ascii`.
5. **A test build under the launcher's name.** Expected: it refuses to run. Test: Task 6,
   `a_test_build_under_the_real_name_refuses`, and CI's check that the kept launcher's line has no `left_out=`.

## File structure

| File | What it is |
|---|---|
| `Cargo.toml`, `Cargo.lock` | two new members; the lock's two entries (modify) |
| `crates/menu-launch/Cargo.toml`, `src/main.rs`, `src/lib.rs` | the launcher's crate; `main` only calls `lazymkv_menu_launch::run` (create) |
| `crates/menu-launch/src/args.rs` | the three forms, the options, the spelling rules (create) |
| `crates/menu-launch/src/line.rs` | the result line, the causes, the exit codes, "the first failure stands" (create) |
| `crates/menu-launch/src/env.rs` | the environment block and the driver's command line (create) |
| `crates/menu-launch/src/win/` | every Windows call behind a safe face: `handle.rs`, `fs.rs`, `acl.rs`, `walk.rs`, `sid.rs`, `token.rs`, `station.rs`, `job.rs`, `process.rs`, `check.rs`, `profile.rs`, `sys.rs` (create) |
| `crates/menu-launch/src/launch.rs`, `src/setup.rs` | one session's sequence; the set-up and the removal (create) |
| `crates/menu-launch/tests/` | the tests that start the built program (create) |
| `crates/menu-proof/Cargo.toml`, `src/bin/lazymkv-menu-probe.rs`, `src/bin/lazymkv-menu-table.rs`, `src/lib.rs` | the test-only crate (create) |
| `crates/menu-proof/src/probe.rs`, `src/win/` | the verbs; their Windows calls (create) |
| `crates/menu-proof/src/rows.rs`, `src/java_rows.rs`, `src/judge.rs`, `src/conduct.rs` | the rows as data, the judge (pure), the conductor (create) |
| `packaging/menu-launch/inputs-digest.sh`, `selftest.sh` | MR2-R17's digest and its cases (create) |
| `packaging/menu-runtime/menu-drive.c` | the two points (modify) |
| `packaging/menu-runtime/inputs-digest.sh`, `selftest.sh`, `build.sh` | the two gaps; the `test\` outputs (modify) |
| `packaging/menu-runtime/test/menu-jvmhost.c`, `test/MenuJProbe.java` | the Java table's host and class (create) |
| `packaging/tools.json` | the driver's hash, recorded again (modify) |
| `.github/workflows/menu-launch.yml` | the build, the try, the tables on a runner, the artifact (create) |
| `.github/workflows/menu-runtime.yml` | prints the `test\` files' hashes; nothing else (modify) |
| `docs/menu-agent/runtime-step-2-launcher.md` | this step's notes (create) |

Not touched: `crates/tools`, `crates/engine`, `crates/platform`, `crates/fake-tools` and every other crate;
`ci.yml`, `release.yml`, `ffmpeg.yml`; `packaging/release/`; `scripts/`; `menu-command.md` (its v2 text is step 3's).

---

### Task 0: The stops (the owner's)

| Stop | What is asked, by name | Before |
|---|---|---|
| S0 | this plan, with the lock's delta (question 1) | anything is written |
| S1 | the download of the Windows target onto the development machine (question 7) | Task 1 |
| S2 | the first push of this branch; then a draft pull request | Task 12 |
| S3 | each later push | each |
| S4 | the download of CI's programs: three artifacts of named runs | Task 13 |
| S5 | on the Windows machine: the read of its state; the two programs' folders and their files; the access entries | Task 13 |
| S6 | on the Windows machine: the set-up, and the four table runs | Task 14 |
| S7 | on the Windows machine: the first disc's kept files, its map, and its replays | Task 15 |
| S8 | the owner decides whether the other twelve run (four to six hours, the machine logged on) | Task 16 |
| S9 | the fetch of the logs, then the teardown, each deletion by name | Task 17 |
| S10 | the last push, the pull request's text, marking it ready; the merge is the owner's | Task 18 |

- [x] **Step 1:** The owner's answers to the seven questions. Given 2026-12-19; S0 and S1 are passed.

### Task 1: The two members and the lock

**Files:** Modify `Cargo.toml` (the `members` line), `Cargo.lock`. Create `crates/menu-launch/Cargo.toml`,
`src/main.rs`, `src/lib.rs`; `crates/menu-proof/Cargo.toml`, `src/lib.rs`, the two files of `src/bin/`.

**Interfaces:**
- Produces: `lazymkv_menu_launch::run(args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32`, the
  whole program: `args` without the program's own name, `out` the standard output, the result the exit code. On a
  system that is not Windows it writes `SBRUN rc=70 cause=setup call=not_windows error=0 seconds=0.0 peak_mb=0
  left=0` and returns 70.
- Produces: `lazymkv_menu_proof::probe_main(args) -> i32` and `table_main(args) -> i32`, of the same shape.

- [ ] **Step 1 (after S1):** add the Windows target to toolchain 1.100.1 on the development machine; record what
  rustup printed in the ledger.
- [ ] **Step 2:** the two manifests. Both: `edition`, `version`, `publish` from the workspace. Both depend on
  nothing but `windows-sys = { workspace = true, features = [...] }` under `[target.'cfg(windows)'.dependencies]`.
  The features are the areas the calls need, found by `cargo check` for the Windows target; they never reach the
  lock. `crates/menu-launch/Cargo.toml` also declares the setting of MR2-R12 to the compiler's check:
  `[lints.rust] unexpected_cfgs = { level = "deny", check-cfg = ['cfg(lazymkv_menu_launch_leaves_out, values("container", "job", "handles", "lpac", "station", "mitigations"))'] }`.
- [ ] **Step 3:** `src/lib.rs` of the launcher starts with `#![deny(unsafe_code)]` and declares
  `#[cfg(windows)] #[allow(unsafe_code)] mod win;`. The stub of `run` is the line above for every system.
- [ ] **Step 4:** let cargo write the lock (a build without `--locked`, offline), then check the delta:
  `git diff origin/main -- Cargo.lock` shows two added `[[package]]` blocks, each `name`, `version = "0.0.0"` and
  `dependencies = ["windows-sys 0.61.2"]`, and no other line. Anything else stops the task.
- [ ] **Step 5:** `cargo build --workspace --exclude lazymkv-ocr --locked` on the development machine, and
  `cargo check --target x86_64-pc-windows-msvc -p lazymkv-menu-launch -p lazymkv-menu-proof --locked`. Both pass.
- [ ] **Step 6:** commit.

### Task 2: The launcher's rules that need no Windows

**Files:** Create `crates/menu-launch/src/args.rs`, `line.rs`, `env.rs`. Tests in the same files.

**Interfaces:**
- Produces: `args::parse(args: &[OsString]) -> Result<Command, Refusal>` with
  `enum Command { Run(RunRequest), Setup { work: String }, Teardown { work: String } }`;
  `struct RunRequest { caps: Caps, programs: String, work: String, java_home: String, disc: String, session: String, program: String, rest: Vec<String> }`;
  `struct Caps { time_s: u64, mem_mb: u64, write_mb: u64, free_floor_mb: u64, commit_floor_mb: u64 }` with
  `Caps::default()` = 360, 1024, 2048, 4096, 2048.
- Produces: `line::Reason`, an enum with a `word()` for each of `usage option length control ascii absolute colon
  character empty dots trailing device outside reserved deep missing link notfolder spelling program overlap`
  (a refusal, exit 64) and `space memory` (the two floors, exit 65); `args::spelled(path: &str) -> Result<(),
  Reason>`.
- Produces: `line::Outcome` (rc, cause, the first failure, seconds, peak, left, the tail flags) and
  `line::write(out, &Outcome)`; `enum Cause { Exit, Time, Write, Memory, Setup, Folders, Refused }`;
  `const EXIT_REFUSED: i32 = 64`, `EXIT_FOLDERS = 65`, `EXIT_SETUP = 70`, `EXIT_TIME = 71`, `EXIT_WRITE = 72`,
  `EXIT_MEMORY = 73`; `struct Failure { call: &'static str, error: u32 }`, the one error type of every Windows
  call; `Failures::note(call, error)`, which keeps the first; and
  `enum Stop { Refused(Reason), Folders(Reason), Setup(Failure) }`, every way out before the driver starts.
- Produces: `env::block(req: &EnvRequest) -> Result<Vec<u16>, Reason>` (sorted without regard to case, two zeros
  at the end) and `env::command_line(program: &str, rest: &[String]) -> Vec<u16>`.

- [ ] **Step 1: the failing tests of `spelled`,** one per reason, with these inputs: `""` and a path of 1,024
  characters (`length`); a tab (`control`); `C:\a\é` (`ascii`); `a\b`, `\\server\share\x`, `C:x`, `C:\`
  (`absolute`); `C:\a:b` (`colon`); `C:\a?b` (`character`); `C:\a\\b` and `C:\a\` (`empty`); `C:\a\..\b` (`dots`);
  `C:\a.\b` and `C:\a \b` (`trailing`); `C:\a\NUL`, `C:\a\com1.txt` (`device`). Accepted:
  `C:\Program Files\x y\z`, `C:\ a\b`, `c:\a.b\c-d_e`.
- [ ] **Step 2: the failing tests of `parse`:** each form; options in any order; a repeated option's last value;
  a value out of range, without a digit first, or missing (`option`); `--mitigations`, `--show-output` and an
  unknown word (`option`); fewer than three positions (`usage`); a missing `--programs`, `--work` or `--java-home`
  (`usage`); `--setup` or `--teardown` with anything but `--work DIR` (the set-up's own usage line, exit 64); an
  argument of the driver of 8,192 characters (`length`).
- [ ] **Step 3: the failing tests of `line::write`,** against these exact lines:
  `SBRUN rc=0 cause=exit seconds=41.2 peak_mb=340 left=0`;
  `SBRUN rc=64 cause=refused reason=ascii seconds=0.0 peak_mb=0 left=0`;
  `SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0 left_out=job`;
  `SBRUN rc=65 cause=folders reason=memory seconds=0.0 peak_mb=0 left=0`;
  `SBRUN rc=72 cause=write seconds=0.6 peak_mb=12 left=0 floor=1`;
  `SBRUN rc=72 cause=write seconds=0.6 peak_mb=12 left=0 program_rc=0 tree=1`;
  `SBRUN rc=70 cause=setup call=walk_depth error=111 seconds=3.0 peak_mb=9 left=0 program_rc=0 ran=1 revoke=failed`;
  `SBRUN rc=3221225477 cause=exit seconds=1.0 peak_mb=5 left=0 status=0xC0000005`. And: a second `note` does not
  replace the first.
- [ ] **Step 4: the failing tests of `env`:** the twelve names in this order: `APPDATA`, `JAVA_HOME`,
  `JAVA_TOOL_OPTIONS`, `LIBBLURAY_CACHE_ROOT`, `LIBBLURAY_CP`, `LIBBLURAY_PERSISTENT_ROOT`, `LOCALAPPDATA`, `PATH`,
  `SystemRoot`, `TEMP`, `TMP`, `USERPROFILE`. For a session `S`, programs `P`, Java `J`, Windows' folder `R`:
  `JAVA_TOOL_OPTIONS` is exactly `-XX:-UsePerfData -XX:+DisableAttachMechanism -Djava.io.tmpdir="S\tmp"
  -Duser.home="S\home" -Dfile.encoding=UTF-8 -Dsun.jnu.encoding=UTF-8`; `LIBBLURAY_CP` is `P\java\`; `PATH` is
  `P;J\bin;J\bin\server;R\System32`; `APPDATA`, `LOCALAPPDATA`, `USERPROFILE` are `S\home\AppData\Roaming`,
  `S\home\AppData\Local`, `S\home`; `TEMP` and `TMP` are `S\tmp`; the two libbluray roots are `S\cache` and
  `S\persist`. A session so long that `JAVA_TOOL_OPTIONS` passes 1,000 bytes gives `Reason::Length`. The command
  line: `a b` is quoted; `c"d` gets its backslash; `e\` inside quotes gets its backslash doubled; an empty
  argument is `""`.
- [ ] **Step 5:** run them, see them fail; write the three files; run them, see them pass, on the development
  machine and by `cargo check --tests` for the Windows target.
- [ ] **Step 6:** commit.

### Task 3: Files, access lists and the walk

**Files:** Create `crates/menu-launch/src/win/mod.rs`, `handle.rs`, `fs.rs`, `acl.rs`, `walk.rs`, `sid.rs`,
`sys.rs`. Windows tests in `crates/menu-launch/tests/walk.rs` (run by CI's Windows job; elsewhere they print
`skipped: not Windows`).

**Interfaces:**
- Consumes: `line::Failure`, `line::Reason`, `line::Stop` (Task 2).
- Produces: `win::Handle` (closes on drop; never inheritable unless made so by name).
- Produces: `fs::open_folder(spelled: &str, access: u32) -> Result<Handle, Stop>`, which opens without following
  a link, requires a folder, and requires Windows' final name to equal `spelled`;
  `fs::open_child(parent: &Handle, name: &[u16], want: Want) -> Result<Child, Failure>` (`NtCreateFile` relative to
  `parent`, never following a link; `Child` says folder, file, link, and the count of names);
  `fs::list(parent: &Handle) -> Result<Vec<Entry>, Failure>`; `fs::make_folder(parent, name)`;
  `fs::same_file(&Handle, &Handle) -> bool`.
- Produces: `acl::apply(object: &Handle, kind: Kind, op: Op, who: &Sid) -> Result<u32, Failure>` (the count
  removed), with `enum Op { GrantDisc, GrantSession { root: bool }, Strip }`, the trial's masks (disc: read, and
  traverse on folders only; session: read, write and delete, traverse on folders only, no delete on the session
  folder itself; never execute on a file), and its rule that a grant is never written into a missing list.
- Produces: `walk::apply(root: &Handle, op: Op, who: &Sid) -> Result<u32, Failure>` and
  `walk::size(root: &Handle, cap_bytes: u64) -> Size` with `enum Size { Bytes(u64), Over, TooDeep }`.
- Produces: `sid::container() -> Result<Sid, Failure>` (from the name `lazymkv.menu`), `sid::user()`, `sid::text(&Sid)`.
- Produces: `sys::system_dlls_only()`, `sys::free_mb(folder: &Handle)`, `sys::free_commit_mb()`, `sys::ticks_ms()`.

- [ ] **Step 1: the failing Windows tests,** each in a folder of its own under the system's temporary folder:
  - `a_grant_reaches_every_plain_entry_and_no_link`: a tree with a folder, a file, a junction to a folder outside
    it, and a file with two names. After `GrantSession`: the container's entry is on the root, the folder and the
    file; none on the junction, on its target, or on the two-named file.
  - `a_strip_takes_the_entry_off_links_too`: the container's entry put by hand on the junction itself and on the
    two-named file; after `Strip` no entry of the container is left anywhere, and the junction's target is as it
    was.
  - `the_walk_stays_on_the_opened_folder` (Review Focus 1): the walk is given a hook that runs after a folder is
    listed and before its children are opened (test builds of the crate only); the hook renames that folder and
    puts a junction to a second tree at its old name. After the walk: every entry is on the first tree, none on
    the second.
  - `files_never_get_traverse`: no file's entry holds the execute right, under the disc and under the session.
  - `the_session_folder_itself_cannot_be_deleted`: its own entry lacks delete; a subfolder's has it.
  - `a_tree_past_the_limits_fails_closed`: 33 levels gives `call=walk_depth`; the size of 25 levels is `TooDeep`.
  - `the_size_counts_plain_files_and_skips_links`.
  - `open_folder_refuses`: a junction (`link`), a file (`notfolder`), another letter case and a short name
    (`spelling`), a missing folder (`missing`).
- [ ] **Step 2:** `cargo check --tests --target x86_64-pc-windows-msvc` passes on the development machine. The
  tests first run in CI (Task 12).
- [ ] **Step 3:** write the module. `sys::system_dlls_only` is the trial's two calls and is the first thing `run`
  does.
- [ ] **Step 4:** commit.

### Task 4: The token, the station, the job, the process, the checks, the profile

**Files:** Create `crates/menu-launch/src/win/token.rs`, `station.rs`, `job.rs`, `process.rs`, `check.rs`,
`profile.rs`.

**Interfaces:**
- Produces: `token::restricted(need_logon: bool) -> Result<Token, Failure>`: a restricted copy of the caller's
  token with the Administrators group and the logon group for deny only, no privilege but the traverse one, the
  user as owner, and the trial's default list.
- Produces: `station::own(container: &Sid, user: &Sid) -> Result<Station, Failure>` (a new window station and
  desktop that name only SYSTEM, the user and the container; `Station::desktop_name()`).
- Produces: `job::Job::new(mem_mb: u64) -> Result<Job, Failure>` with one process, the memory limit, kill on close,
  die on an unhandled exception, and all eight user-interface restrictions; `Job::peak_mb()`, `write_bytes()`,
  `active()`, `end(code)`.
- Produces: `process::start_suspended(spec: &Spec) -> Result<Suspended, Failure>`: the container with no
  capability, the less-privileged kind, the job, the child-process ban, the three mitigations (extension points
  off, no remote image, no image of a low label), no console, exactly the three listed handles, the environment
  block, the desktop, the working folder; `Suspended::resume()`.
- Produces: `check::all(p: &Suspended, job: &Job, caps: &Caps, container: &Sid) -> Result<(), Failure>` in the
  trial's order: the token, the job, the policies, the profile, the logon group. Its `call` words are the trial's
  (`check_appcontainer`, `check_container_sid`, `check_capabilities`, `check_integrity`, `check_admin`,
  `check_privileges`, `check_lpac`, `check_job`, `check_job_limits`, `check_job_ui`, `check_child_ban`,
  `check_extension_points`, `check_image_load`, `check_profile_folder`, `check_profile_key`, `check_logon`).
- Produces: `profile::make_and_strip() -> Result<Stripped, Failure>` (`removed_folder`, `removed_key`) and
  `profile::delete()`.

- [ ] **Step 1:** write the six files from the design's part 13 and the trial's code as the reference. The six
  places where a test build leaves something out are each one `#[cfg(lazymkv_menu_launch_leaves_out = "WORD")]`
  item in `process.rs`, `token.rs` or `station.rs`, and nowhere else: `container` (no container attribute), `job`
  (no job attribute), `handles` (no handle list, and the two folder handles made inheritable), `lpac` (the
  all-application-packages group kept), `station` (the caller's station, the logon group not for deny only, its
  check skipped), `mitigations` (no mitigation attribute).
- [ ] **Step 2: Windows tests that need no contained start:** `the_job_reads_back_its_limits`,
  `the_restricted_token_has_no_enabled_administrators_group`,
  `the_station_names_three_identities` (read back from the station's own list). They print `skipped: <reason>`
  when Windows refuses the object on a runner.
- [ ] **Step 3:** `cargo check --tests` for the Windows target passes.
- [ ] **Step 4:** commit.

### Task 5: One session, the set-up and the removal

**Files:** Create `crates/menu-launch/src/launch.rs`, `setup.rs` (both for Windows only); finish `lib.rs`. Tests in
`crates/menu-launch/tests/program.rs`, which start the built program (`CARGO_BIN_EXE_lazymkv-menu-launch`).

**Interfaces:**
- Consumes: everything of Tasks 2 to 4.
- Produces: the program of MR2-R3. The set-up prints `SBRUN setup ok profile=1 removed_folder=N removed_key=N
  sid=S-1-15-2-...` or `SBRUN setup failed call=NAME error=E`; the removal prints `SBRUN teardown ok` or
  `SBRUN teardown failed call=NAME error=E`. Exit 0, 64 (usage) or 70.

- [ ] **Step 1: the order of a session,** which the code follows and a comment at the top of `launch.rs` states:
  1. System libraries from Windows' folder only. The arguments' spelling. Nothing is made yet.
  2. The three folders opened and compared (MR2-R5, MR2-R6); the disc tree and the session reached from the work
     folder's handle, part by part; the program opened for reading and held, shared for reading only, until the
     end.
  3. The lock (`launch.lock`, opened with no sharing; busy is `rc=70 cause=setup call=busy error=32`). The free
     space and the free commit against their floors (`rc=65 cause=folders reason=space` or `reason=memory`).
  4. The session's folders, made relative to the session's handle: `home`, `tmp`, `persist`, `cache`, and under
     `home` the path `AppData\Local\Packages\lazymkv.menu\AC\Temp` and `AppData\Roaming`.
  5. The sweep of `WORK\disc` and `WORK\run`; from here every way out removes the grants; then the two grants.
  6. `stdout.txt` made new in the session (a plain file with one name is deleted first, anything else refused);
     the driver's two handles on it may only append; its input is the null device.
  7. The environment, the command line, the job, the token, the station; the process, suspended; the checks; the
     commit watcher; resume.
  8. The loop, every 100 ms, in the trial's order: the commit floor's verdict; the job's written bytes; the free
     space; the session's size every 500 ms; the driver's end; the time.
  9. The end, on every path, in this order: stop the watcher; end the job and wait; read the peak; close the
     process, the job, the desktop and station, the token and the standard handles; remove the grants (a failure
     is always `rc=70 ... revoke=failed`); release the lock; close the folders; write the line, last.
- [ ] **Step 2: the failing tests of the program** (Windows; each makes its own work folder):
  - `every_refusal_makes_nothing`: for each of a relative disc, a disc outside `WORK\disc`, a session five parts
    deep, a junction as the disc, a program outside the programs' folder, the work folder inside the programs'
    folder, the programs' folder inside `WORK\run`, a missing Java home and a non-ASCII session: exit 64, the
    line's `reason`, and the work folder's listing is as it was.
  - `the_set_up_refuses`: `--setup` with no `--work`, with a relative one, with a junction, and with a fourth
    word: exit 64 each, no profile made (the profile is looked up by its name afterwards).
  - `a_busy_lock_is_said_and_changes_nothing`: the test holds `launch.lock` open with no sharing; exit 70,
    `call=busy`.
  - `a_launch_sweeps_what_a_killed_one_left` (Review Focus 2): the container's entry is put by hand on a folder
    and a file under `WORK\run\old\x`; the program is started for another session with a program that exists.
    Whatever its exit (a runner may not let a contained program start), no entry of the container is left
    anywhere under the work folder afterwards, and the line is the last line of its output.
  - `the_command_line_reads_back` (Review Focus 3): `env::command_line` for `a b`, `c"d`, `e\`, an empty
    argument and `f\\"g`, given to Windows' own parser (`CommandLineToArgvW`, called by the test), gives the
    arguments back unchanged.
  - `the_real_build_has_no_left_out`: every line the program prints in these tests lacks `left_out=`.
- [ ] **Step 3:** write the two files; `cargo check --tests` for the Windows target passes; the tests of Tasks 1
  and 2 still pass on the development machine.
- [ ] **Step 4:** commit.

### Task 6: The test builds

**Files:** Modify `crates/menu-launch/src/lib.rs`, `line.rs`. Test in `crates/menu-launch/tests/program.rs`.

- [ ] **Step 1:** `lib.rs` gets `pub const LEFT_OUT: Option<&str>`, `None` in the real build and the word in a
  test build. `line::write` adds `left_out=WORD` when it is set. `run` in a test build first reads its own file
  name: unless it starts with `lazymkv-menu-launch-no-`, it prints
  `SBRUN rc=70 cause=setup call=test_build error=0 seconds=0.0 peak_mb=0 left=0 left_out=WORD` and returns 70.
- [ ] **Step 2: the test** `a_test_build_under_the_real_name_refuses` (Review Focus 5) runs only in a test build
  (`#[cfg(lazymkv_menu_launch_leaves_out)]`): the built program, under its cargo name, prints that line. Task 11's
  workflow runs it for one word.
- [ ] **Step 3: the build line,** used by Task 11 once a word: `RUSTFLAGS` set to
  `-C target-feature=+crt-static --cfg lazymkv_menu_launch_leaves_out="WORD"` (the variable replaces the
  repository's own setting for Windows, so the static C runtime is named again), `cargo build --release --locked
  -p lazymkv-menu-launch --target-dir target/leaves-out/WORD`. The result is copied as
  `lazymkv-menu-launch-no-WORD.exe`.
- [ ] **Step 4:** `cargo check` for the Windows target with the setting, once a word, on the development machine.
  Commit.

### Task 7: The probe

**Files:** Create `crates/menu-proof/src/probe.rs`, `src/win/` (one file an area: `files.rs`, `net.rs`, `proc.rs`,
`ui.rs`, `reg.rs`, `mem.rs`, `com.rs`, `token.rs`).

**Interfaces:**
- Produces: `lazymkv-menu-probe VERB [ARG...]`, which tries one thing and prints one line,
  `PROBE <verb> ok|refused|error <code> [n=N] [key=value ...]`, and exits 0, 3 (refused), 4 (error) or 2 (usage,
  with `PROBE <verb> usage 0`). `refused` means the call under test itself was refused (access denied; for a
  socket, its own refusal; for a child process, the child-process ban). A step before or after the call under
  test that fails is `error <code> q=<step>`. It never prints what it read, only counts. `echo` prints its
  arguments, one a line, and no `PROBE` line.

- [ ] **Step 1: the verbs,** the trial's 41 by their names and arguments (read from `probe.c` at `e2572dc`, its
  dispatcher and each verb's own comment): `echo read list write mark fill hardlink mkdeep loadlib wdac open
  extend allocate connect udp udpask listen resolve dnsq rpc spawn shellexec com openproc windows screen winsta
  clip reg regwrite pipe smbpipe pipeserve alloc mapalloc meminfo spin handles stdin token env`, and one new:
  `policies`, which reads the process's own three policies and prints `child=0|1 extension=0|1 remote=0|1
  lowlabel=0|1`. `com wmi` and `com sched` need the two interfaces' method tables, which `windows-sys` does not
  declare; they are declared by hand in `com.rs`, each with the page of Microsoft's documentation it was read
  from.
- [ ] **Step 2: tests on every system** for the line's form and the usage answers; Windows tests, uncontained, for
  the verbs that need nothing of a machine: `read`, `list`, `write`, `mark`, `fill`, `hardlink`, `mkdeep`,
  `spin`, `stdin`, `env`, `echo`, `handles` (`n=0` when started with three handles), `token` (`appcontainer=0`),
  `policies`.
- [ ] **Step 3:** `cargo check --tests` for the Windows target. Commit.

### Task 8: The table

**Files:** Create `crates/menu-proof/src/rows.rs`, `java_rows.rs`, `judge.rs`, `conduct.rs`.

**Interfaces:**
- Produces:

  ```text
  lazymkv-menu-table containment --launcher EXE --programs DIR --work DIR --java-home DIR --test-builds DIR
                                 --out DIR [--values FILE] [--require-all]
  lazymkv-menu-table java        --launcher EXE --programs DIR --work DIR --java-home DIR
                                 --out DIR [--values FILE] [--require-all]
  lazymkv-menu-table try         --launcher EXE --programs DIR --work DIR --java-home DIR
  lazymkv-menu-table judge       containment|java RAW_FILE
  ```

  The probe is `PROGRAMS\lazymkv-menu-probe.exe`; the Java host is `PROGRAMS\menu-jvmhost.exe` with
  `PROGRAMS\java\menu-jprobe.jar`. It prints one line a row, `ROW <id> want=<word> got=<word> control=<word|none>
  PASS|FAIL|SKIP|NOCONTROL|REPORT`, and last `TABLE pass=N fail=N nocontrol=N report=N skip=N rows=N
  elevated=0|1`. It exits 0 when nothing failed, when the only rows without a control are `clip` and
  `net.smb_pipe`, and, with `--require-all`, when nothing was skipped and it was not started with raised rights.
  `--out` gets `raw.txt` (every step by row, with its command and output) and `table.txt` (the printed lines).
  `--values` names a file of `key=value` lines: `engine_dir`, `makemkv_dir`, `outside_host`, `outside_port`,
  `machine_name`, `desktop` (1 when started in a logged-on desktop session). A row that needs a key the file lacks
  is `SKIP`. The user's own folders are read from the table's environment. No value of that file or of the
  environment is ever printed or written: `raw.txt` and the lines hold `@key@` in its place.
  `try` runs one contained `token` in a session of its own, prints `TRY contained=yes` or
  `TRY contained=no rc=N cause=WORD call=NAME error=E`, removes the session, and exits 0 either way. The set-up
  and the container's entry on the programs' folder are its caller's, before it.

- [ ] **Step 1: the rows as data.** `rows::all() -> Vec<Row>`: every row the trial's table builds (`build_rows` of
  `contain_test.py` at `e2572dc`) and its `setup` row, each with the trial's id, kind, probe verb, arguments,
  caps, delays, expectation and control, changed only as this table says:

  | The trial's | Here | What changes |
  |---|---|---|
  | its one root | the work folder and the programs' folder | the table's own folders are `WORK\disc\a`, `disc\b`, `disc\j` (a junction to `a`), `disc\sp ace`, `run\a\s0`, `run\a\s1`, `run\b\s1`, `run\a\longfoldername1`, `run\r\s01` onwards, `WORK\outside\`, and the file `WORK\kept.txt` |
  | every contained step | | no `--mitigations` and no `--show-output`; the probe's line is read from the session's `stdout.txt` |
  | `setup` | `setup` | run by the table itself, as it was started; the line's `sid=` is a container identity |
  | `write.bin`, `write.java` | `write.programs`, `write.programs_java` | judged without a control, as the trial's writes outside its root are: a control without raised rights cannot write there either |
  | `write.wroot`, `read.hashes` | `write.work_root`, `read.work_root_file` | |
  | `list.c_spike`, `list.c_lazymkv` | `list.work_parent`, `list.engine_dir` | the second needs `engine_dir` |
  | `arg.session_bin`, `arg.disc_bin` | `arg.session_programs`, `arg.disc_programs` | |
  | the four `profile` rows | the same ids | the profile is `lazymkv.menu` |
  | `sab.nocontainer`, `sab.nojob`, `sab.inherit`, `sab.nolpac`, `sab.nowinsta` | `left_out.container`, `left_out.job`, `left_out.handles`, `left_out.lpac`, `left_out.station` | the test builds are started from `--test-builds` |
  | the rows that need a desktop, a gateway, a drive, short names or free commit | the same ids | `SKIP` when the value or the thing is not there |

  And 13 new rows, all judged:

  | Id | What is run | Expected |
  |---|---|---|
  | `read.programs_java` | contained `list PROGRAMS\java` | ok |
  | `arg.programs_in_run` | the launcher with `--programs WORK\run\p` | `rc=64 reason=overlap`, nothing made |
  | `arg.work_in_programs` | the launcher with `--work PROGRAMS` | `rc=64 reason=overlap` |
  | `arg.java_home_relative` | `--java-home jre` | `rc=64 reason=absolute` |
  | `arg.java_home_missing` | `--java-home WORK\none` | `rc=64 reason=missing` |
  | `arg.no_java_home` | no `--java-home` | `rc=64 reason=usage` |
  | `arg.non_ascii` | a disc tree named with `é` | `rc=64 reason=ascii`, nothing made |
  | `arg.option_gone` | `--show-output`, then `--mitigations` | each `rc=64 reason=option` |
  | `space.folders` | disc `WORK\disc\sp ace`, session `WORK\run\a\s p`: `write` to the session, `read` from the disc | both ok |
  | `space.args` | `echo` with `a b`, `c"d`, `e\` and an empty argument | the four lines, unchanged |
  | `setup.unraised` | the table's own token | not raised, and `setup` passed |
  | `policy.mitigations` | contained `policies` | `child=1 extension=1 remote=1 lowlabel=1` |
  | `left_out.mitigations` | the sixth test build, `mark` in a session | `rc=70 cause=setup call=check_extension_points` or `check_image_load`; no marker |

  `java_rows::all()`: the trial's 20 rows (`build_rows` of `jvm_test.py`), with `write.bin` as `write.programs`
  judged without a control, `read.c_lazymkv` as `read.engine_dir`, the two outside files under `WORK\outside\`,
  and one new row `hello.space`: `hello` in a session whose path holds a space, with the temporary folder and the
  home inside that session.
- [ ] **Step 2: the failing tests of the judge,** on every system, from made-up raw outputs: each kind's `PASS`,
  `FAIL` and `NOCONTROL`; a launcher line whose cause is `setup` is never read for a probe line; a test-build row
  passes only when the launcher's check named the right call and no marker was made; a report-only row never
  fails; `rows::all().len() == 122` with 110 judged for `PASS` or `FAIL` alone, 2 that may lack a control and 10
  report-only; `java_rows::all().len() == 21` with 18 judged; every id is unique; no row's text holds a drive
  letter or a name outside the keys; the exit rule with and without `--require-all`.
- [ ] **Step 3:** write the four files. The conductor starts background steps (listeners, servers, the first of
  two launches) itself and waits as the trial's command file did; it removes a row's leftovers after the row
  (the deep tree, the space files) and its own folders at the end.
- [ ] **Step 4:** the tests pass on the development machine; `cargo check --tests` for the Windows target. Commit.

### Task 9: The menu runtime's build, once more

**Files:** Modify `packaging/menu-runtime/menu-drive.c`, `inputs-digest.sh`, `selftest.sh`, `build.sh`,
`packaging/tools.json`, `.github/workflows/menu-runtime.yml`. Create `packaging/menu-runtime/test/menu-jvmhost.c`,
`test/MenuJProbe.java`.

**Interfaces:**
- Produces: in the build's out folder, `test/menu-jvmhost.exe` and `test/menu-jprobe.jar`, built twice and
  compared as every file is. `menu-jvmhost.exe CLASS [ARG...]` runs the three preparations (the driver's
  `jvmprep`), loads Java 8 from `JAVA_HOME`, and calls the class's `main`; its lines start `JHOST`. `MenuJProbe`
  prints one line, `JPROBE <verb> ok|refused|error|usage <exception or -> [key=value ...]`, for the verbs `hello
  read write canon connect resolve exec image threads gc`.

- [ ] **Step 1 (the controller, before any change):** with a script that prints counts only, check every `shot`
  and `keyshot` name in the 13 maps' stored scripts and in the repository's own scripts and fixtures against
  MR2-R18's rule. A name that fails stops the task, and the count goes to the owner.
- [ ] **Step 2: the driver's two points,** as MR2-R18 says. The name is checked before a `keyshot` presses its
  key. Every allocation's result is checked. No other line of the driver changes.
- [ ] **Step 3: the digest's two gaps.** `inputs-digest.sh` hashes the manifest's line and then each of the five
  files as its name, its length and its bytes. `build.sh` passes `SOURCES` as well as `MANIFEST`. `selftest.sh`
  gains two cases: a byte moved from the end of one file to the start of the next changes the digest; a `SOURCES`
  of the caller's does not change what `build.sh` hashes.
- [ ] **Step 4: the host and the class,** written anew from the lists above, the host against libbluray's own JNI
  header. `build.sh` gets a last section that builds both into `test/` with the pinned compiler and the pinned
  Java, the archive repacked by `RepackJar` as the two shipped ones are. The three shipped files, their names and
  `SHA256SUMS`'s rule do not change. The workflow prints the two files' hashes in a group of their own.
- [ ] **Step 5: the hashes.** The gate takes a manifest with all values recorded or none, so the three values of
  `menu_runtime.built.files` are set to `null` in the same commit. The next run prints all three, and a later
  commit records them (Task 12), as step 1 did. The two archives must come back with the values step 1 recorded
  (`2d1d7246...` and `1846b443...`); if one does not, the task stops and the owner is asked.
- [ ] **Step 6:** both self-tests pass on the development machine. Commit.

### Task 10: The launcher's inputs' digest

**Files:** Create `packaging/menu-launch/inputs-digest.sh`, `selftest.sh`.

- [ ] **Step 1: `selftest.sh`,** failing first, with made-up files: the digest is 64 hex digits; it moves when any
  one of MR2-R17's inputs changes by a byte (one case an input, and one for a file added under `src/`); it does
  not move for a change under `crates/menu-launch/tests/`, to another crate, or to another package's entry in
  the lock; a byte moved across the boundary of two files moves it; it is the same with CRLF checkouts of the
  script's own tools as `packaging/menu-runtime/inputs-digest.sh` arranges it.
- [ ] **Step 2:** write `inputs-digest.sh` (bash, `git ls-files` for the list in a fixed order, `awk` for the
  lock's entries and the profile sections). The self-test passes. Commit.

### Task 11: The workflow

**Files:** Create `.github/workflows/menu-launch.yml`.

- [ ] **Step 1: the triggers.** A push to a branch that changes `crates/menu-launch/**`, `crates/menu-proof/**`,
  `packaging/menu-launch/**`, `packaging/menu-runtime/**`, `Cargo.lock`, `rust-toolchain.toml`,
  `.cargo/config.toml` or the workflow itself; by hand; and when another workflow calls it.
- [ ] **Step 2: the job `build`** (`windows-latest`): the digest's self-test; `cargo build --release --locked -p
  lazymkv-menu-launch -p lazymkv-menu-proof`; the six test builds of Task 6; Task 6's test for the word
  `container`; then the try, in a programs' folder and a work folder under the runner's temporary folder, with the
  runner's Java 8 (`JAVA_HOME_8_X64`): the launcher's set-up; the container's entry (read and run, inherited) set
  with `icacls` on the programs' folder for the identity the set-up printed; `lazymkv-menu-table try`, whose line
  is printed and whose answer becomes the job's output `contained`; the launcher's removal. A set-up that fails
  is the answer no, with its line. When the
  answer is no, the job prints, as a notice, "a contained program cannot start on this runner; the containment is
  tested on the Windows machine". It then keeps the artifact `menu-launch-windows-x64`, 14 days:
  `lazymkv-menu-launch.exe`, the six `lazymkv-menu-launch-no-*.exe`, `lazymkv-menu-probe.exe`,
  `lazymkv-menu-table.exe`, `launcher-inputs-sha256.txt` and `SHA256SUMS` over all of them.
- [ ] **Step 3: the jobs `runtime` and `tables`,** both only when `contained` is yes. `runtime` calls
  `menu-runtime.yml`. `tables` (`windows-latest`) downloads both artifacts, lays out a programs' folder, runs the
  set-up, sets the container's entry on that folder and on the runner's Java 8 with `icacls` (the runner's own
  disk, gone with the job), and runs both tables without `--values` and without `--require-all`. The two `TABLE` lines are printed. A
  failing row fails the job.
- [ ] **Step 4:** check that `ci.yml` is unchanged and that the two tests that read its text
  (`crates/ocr-models/src/lib.rs`, `crates/ctl/src/tests.rs`) still pass. Commit.

### Task 12: The first runs (stops S2 and S3)

- [ ] **Step 1: before the push,** on the development machine: the workspace's tests pass; `cargo check --tests`
  passes for the Windows target, and once a word with the setting of Task 6; the three self-tests pass; the lock's
  delta is Task 1's; the controller checks the branch's whole diff and its commit messages against the private
  list of names the public repository must not hold, kept outside the repository.
- [ ] **Step 2: ask the owner, by name, for the push,** then push. Ask, by name, for a draft pull request, and
  open it.
- [ ] **Step 3: read the runs.** A fix is one commit; each later push is asked by name.

  | What fails | What the run shows | What is done |
  |---|---|---|
  | A Windows test of Tasks 3 to 7 | the test's name and its assertion | the cause is found and fixed here |
  | A test of the walk or the program differs between the hosted runner and the plan's assumption (a junction cannot be made, a station cannot be made) | the Windows call and its code | the test prints `skipped: <reason>` for that cause only, and the case is added to the Windows machine's run (Task 14) |
  | The menu runtime's build: a warning in the driver, the two builds differing, the archives' hashes moved | the build's own lines (step 1's table) | the driver's and the script's faults are fixed here; archives that moved stop the task and go to the owner |
  | `menu-runtime-hashes` | the new value for `menu-drive.exe` | expected once: the value is recorded in the next commit, and the run after it, on another runner, must build it again |
  | The try | `TRY contained=no ...` with the launcher's cause | not a failure: the answer is recorded. A `call` that names a fault of the port (not Windows refusing the start) is fixed here |
  | The tables on the runner, if they run | the failing row and `raw.txt` | a fault of the port is fixed here; a row that cannot hold on a runner is given a key it needs, so that it is skipped there and still required on the Windows machine |

- [ ] **Step 4:** when the runs are green: record in the ledger the run ids, the three artifacts' names, the
  driver's new hash, the launcher's digest, and the try's answer.

### Task 13: The Windows machine: CI's programs and the folders (stops S4 and S5)

- [ ] **Step 1 (S4): ask, by name, for the download** onto the development machine of `menu-launch-windows-x64`
  and `menu-tools-windows` of the pull request's last green runs, and `menu-runtime-windows-x64` of the run that
  built the recorded hashes, each with its run id and size. Each goes into a new empty folder; `SHA256SUMS` is
  checked; the three shipped files' hashes equal the manifest's; nothing in them is run there. The runtime
  artifact's `java-entries.txt` is kept with the evidence (step 1's hand-over).
- [ ] **Step 2 (S5): ask, by name, for the work on the Windows machine:** the read of its state; the two
  programs' folders of MR2-R20 with their files; the two access entries.
- [ ] **Step 3: the read.** No rip and no job running; the engine's state, by counts only; no restart pending;
  the owner logged on at the desktop; free space on `C:` over 30 GiB; the Java 8 that is installed, its home and
  that it is 64-bit; that short names are made on `C:`; that none of the four folders and no profile
  `lazymkv.menu` exists. Anything unexpected stops here and goes to the owner.
- [ ] **Step 4: the two programs' folders,** the same tree in each:

  ```text
  bin\            lazymkv-menu-launch.exe  lazymkv-menu-table.exe  the six lazymkv-menu-launch-no-*.exe
  menu-runtime\   menu-drive.exe  lazymkv-menu-probe.exe  menu-jvmhost.exe
    java\         libbluray-j2se-1.5.0.jar  libbluray-awt-j2se-1.5.0.jar  menu-jprobe.jar
  ```

  `C:\lazymkv-proof\` is given a list that lets only administrators and SYSTEM write and lets users read and run,
  and the list is read back. Every file's SHA-256 is read back and equals the artifact's.
- [ ] **Step 5:** the values file, with the keys of Task 8, is written on the development machine from the
  trial's private values and staged into the user's `lazymkv-proof\` folder. It is never printed.

### Task 14: The set-up and the tables (stop S6)

Every run here is started in the logged-on desktop session by a scheduled task made for that one run and deleted
after it (the user's own rights, not raised), as the trial and step 4's proof did; the conductor that makes the
task is the proof's own and is not code of this pull request.

- [ ] **Step 1 (S6): ask, by name:** the profile `lazymkv.menu` made on the Windows machine by the launcher's
  set-up without raised rights; then the four table runs.
- [ ] **Step 2: the first run of the containment table,** programs in `C:\lazymkv-proof\`, the work folder
  `lazymkv-proof\menu-work` under the user's local application data, with `--values` and `--require-all`. Its
  first row is the set-up, which may be run again on a profile that exists. Before it, the launcher's set-up is run
  once by itself in the same way; its line gives the identity, and the two access entries are set with `icacls`
  on the two `menu-runtime\` folders (read and run, inherited by files and folders), over the raised connection,
  as the engine will set them in step 3. The identity is not private; it follows from the profile's name.
- [ ] **Step 3: the second run,** programs in `C:\Program Files\lazymkv-proof\`, the work folder
  `lazymkv proof\menu work`. Then the Java table, once in each pair of folders.
- [ ] **Step 4: read the four `TABLE` lines** and every row of the fetched `table.txt`. The step passes when both
  containment runs give `fail=0 skip=0 rows=122 elevated=0`, with no row without a control but `clip` and
  `net.smb_pipe`, and both Java runs give `pass=18 fail=0 nocontrol=0 report=3 skip=0`. The ten and the three
  report-only rows are read one by one against the trial's and go into the notes.

  | What happens | What is done |
  |---|---|
  | Windows refuses the profile without raised rights | stop; the code and the call go to the owner, with the design's fallback (the raised engine makes it) |
  | The set-up cannot make its held process where the container has no entry on the launcher's own folder | stop; to the owner, with the proposal that the set-up takes the programs' folder and holds a process of a program in it |
  | A row the trial's launcher passed fails | a defect of the port: fixed in a commit, built by CI again (S3, S4), and all four runs are made again from the start |
  | The port cannot be made to pass a row | nothing ships; the owner is told which row and what was tried (the design, part 15) |
  | A new row fails | the same, unless the row itself is wrong, which is said in the notes with the raw output |
  | A control fails that the trial's passed (the machine changed) | read with the owner; the row is not waved through |
  | The `hello` rows show Java 8 did not take the options | stop; the quoting of MR2-R11 is the suspect, and the answer goes to the owner before a change |

### Task 15: The first disc (stop S7)

- [ ] **Step 1 (S7): ask, by name:** the staging of the first disc's kept files and its key map with its scripts
  onto the Windows machine, the replays' root, and the 21 sessions.
- [ ] **Step 2: the root,** `lazymkv-proof\replay\` under the user's local application data: `bin\` (the
  launcher), `menu-runtime\` (the driver, `java\` with the two archives), `runtime.json`, and beside them
  `lazymkv-dev.exe`, the map's folder and the outputs. The container's entry is set on its `menu-runtime\`.
  `runtime.json` is the v1 form: `root` the folder, `launcher` `bin/lazymkv-menu-launch.exe`, `result`
  `last-line`, `driver` `menu-runtime/menu-drive.exe`, `launcher_options` the six words `--programs
  ROOT\menu-runtime --work ROOT --java-home HOME`, and `files` with the SHA-256 of the launcher, the driver and
  the two archives, which equal the manifest's and the artifact's.
- [ ] **Step 3: the disc tree,** made as step 4's proof made it: the first disc's job-shaped folder staged as
  one archive, its files' count and hashes read back against the development machine's, then `lazymkv-dev menu
  tree` into `disc\`. The disc is named only by its number.
- [ ] **Step 4: one session first** (`menu replay` with `--only` naming the entry that starts the main feature, `--runs 1`), read whole: the verdict `equal`,
  the session's `log.txt` naming the Java version, `stdout.txt` holding the three preparations' lines.
- [ ] **Step 5: the disc three times an entry** (`--runs 3`): 7 entries, 21 sessions. Passes when the last line
  is `REPLAY ok entries=7 equal=7`. The outputs and the 22 sessions' logs are fetched.

  | What happens | What is done |
  |---|---|
  | The first session does not run (`cause=setup`, `refused` or `folders`) | the launcher's line says which call; a fault of the port is fixed as in Task 14 |
  | Java does not start (the driver's status 66) | the preparations' lines are read; with the older C runtime as a suspect, the answer goes to the owner |
  | An entry `differs` | two suspects, the launcher and the CI-built driver (RD-23). With the owner's yes, the trial's launcher is built from its local branch and staged with CI's driver through a second v1 file, and the same entry is played |

- [ ] **Step 6 (S8):** the counts and the seconds go to the owner, who decides whether the other twelve run.

### Task 16: The other twelve (after S8)

- [ ] **Step 1:** stage the twelve discs' kept files and their maps as Task 15 did the first, each read back;
  free space checked again.
- [ ] **Step 2:** `menu replay` once an entry for each disc, one disc after another, in one scheduled task with
  the machine logged on. Expected: 333 entries, about four hours (step 4's measure) to six (the design's).
- [ ] **Step 3:** passes when every disc's last line is `REPLAY ok` with all its entries equal: 340 entries in
  all with the first disc's 7, the design's 317 among them. An entry that is not `equal` is handled as in Task
  15, and the count that passed is told as it is.

### Task 17: The logs, then the teardown (stop S9)

- [ ] **Step 1:** every output, every `raw.txt` and `table.txt`, and every session's `log.txt`, `stdout.txt` and
  `script.txt` are packed on the Windows machine, fetched, and read back on the development machine: the count
  of files and each file's size and SHA-256 equal on both ends. They are kept privately, outside the repository.
- [ ] **Step 2 (S9): ask, by name, for each deletion:** the launcher's removal for each of the three work
  folders (the profile goes with the first); the four folders of MR2-R20; the staged archives. The removal
  refuses to start until Step 1's read-back has passed.
- [ ] **Step 3: read the machine again:** no profile `lazymkv.menu`, no folder of the four, no scheduled task of
  the proof, the engine as it was found, the free space back.

### Task 18: The notes, the review, the pull request (stop S10)

**Files:** Create `docs/menu-agent/runtime-step-2-launcher.md`.

- [ ] **Step 1: the notes:** what was built; the launcher's command line and its refusals' words, for step 3;
  the table's counts in both folders with every report-only row; the Java table's; the replays' counts (340, and
  the 317); the seconds; the try's answer on a hosted runner; the digest that was proven and the three hashes;
  what was not proven (peak memory; a start from anything but a logged-on session; a machine other than this
  one); every ruling MR2-E; the teardown.
- [ ] **Step 2: the whole-branch review,** with the unsafe module read call by call against the trial's code and
  the design's part 13, then one fix wave.
- [ ] **Step 3 (S10):** ask, by name, for the push; replace the pull request's text; ask to mark it ready. The
  merge is the owner's.

## What this step hands to step 3

- The launcher's command line (MR2-R3) is the v2 form's argument list, and its refusal words are what a job's
  line can name.
- Java's home must reach the launcher as the real path, spelled as Windows names it (MR2-R5).
- A non-ASCII work folder is refused (question 4); the job's line for it is step 3's.
- The engine's access entry is for the identity that follows from the name `lazymkv.menu`; the launcher's set-up
  prints it, and the engine derives it itself.
- The set-up and the removal take the work folder; removing the folder is `lazymkvctl`'s.
- The tests' stand-in runtime knows none of the three new options. It needs them only if step 3 starts it through
  the v2 form.
- The replay command does not keep the launcher's line, so peak memory is not read by lazymkv's own tools.
- The launcher's digest script exists; the manifest's key for it and the gate's check are step 4's.
