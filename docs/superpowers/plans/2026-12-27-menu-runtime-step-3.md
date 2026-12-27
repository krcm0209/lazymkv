# Menu Runtime Step 3: lazymkv Finds and Uses It — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With nothing set but the agent command, a job with the mode on finds the menu runtime beside the engine,
finds the user's Java 8, and plays its menu sessions through lazymkv's own launcher, with the programs in the
release's folder and the work in the user's own. It is shown by the whole job passing with the stand-ins on three
systems, by one job on the Windows machine with a runtime staged by hand in the release's layout, and by the
first disc replayed there with Eclipse Temurin 8 (RR-7). Nothing reaches a release in this step (that is step 4).

**Architecture:** The runtime file gets a second form, `lazymkv menu runtime v2`, read beside an unchanged v1. One
`Runtime` value serves both: it names a programs' folder and a work folder, which are one folder in v1 and two in
v2. The engine, which runs raised, only looks and checks: it finds the runtime file (the setting, then
`menu-runtime\runtime.json` beside its `bin\`), the launcher beside itself, and Java 8 by a lookup of its own that
never starts Java; it adds the one access entry to the release's folder; and it hands what it found to the runner in
a new form of the plan file. The runner, which has the user's own rights, makes the work folder, asks the launcher
for the set-up, plays every session through the launcher's v2 command line, keeps the launcher's whole answer, and
rebuilds each session folder after its launch so that nothing a disc's program made stays. `lazymkvctl menu-remove`
takes the set-up away again. The launcher's crate is not touched.

**Tech Stack:** Rust 1.100.1 (the pin). No new crate and no change to `Cargo.lock` or the root `Cargo.toml`. One new
`windows-sys` feature, `Win32_Security_Isolation`, in the platform crate's own `Cargo.toml`. The tests' stand-in
runtime (`fake-menu-runtime`) learns the launcher's three forms. On the Windows machine: CI's programs, the Java 8
installed there, `scripts/engine-task.ps1`, Windows' own `icacls`, `tar` and Task Scheduler.

**Spec:** `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"), parts 7, 10 to 15, 17
and 19. Step 2's notes: `docs/menu-agent/runtime-step-2-launcher.md` ("the launcher's notes"), the sections "The
launcher's command line and its answers, for step 3", "Known limits of the launcher" and "What step 3 takes from
this one". The runner's contract today: `docs/menu-agent/menu-command.md`. The engine's step today:
`docs/menu-agent/step-5-engine-step.md`. The design's amendment of 2026-12-27 (RR-7 and RD-29: Eclipse Temurin 8
as the recommended Java 8, on a condition that this step tests) is on pull request 82, which was open when this plan
was written. The plan takes it as the owner's answer of that day; Task 14 edits the design on that text once `main`
holds it.

## Five questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it. Every push, pull request,
download and action on the Windows machine is still asked by name at its own stop (Task 0).

1. **The launcher's folder, or the launcher's code (MR2-E85).** The launcher loads one library, `userenv.dll`, that
   Windows looks for beside the launcher first. Either the launcher's folder is kept unwritable by the user, or the
   launcher is changed to load every system library by its full path.
   - **Recommended: keep the folder unwritable, and leave the launcher as it is.** The engine's gate already refuses
     a program beside it whose file or folder the user can write; the launcher joins that rule, and `lazymkvctl
     menu-remove` holds the launcher it starts to the same rule (MR3-R4, MR3-R22).
   - The other answer changes the launcher's source. Its digest moves, and the two tables and the first disc are
     run again on the Windows machine before a release (RR-5).
   - The cost of the recommended answer: the rule is a check of two access lists, not a property of the program. A
     folder that only some third account can write is not seen by it (the check asks what the logged-on user could
     write).
2. **Four sentences of the design are reworded** (the section "Four sentences of the design" below gives each as it
   stands and as proposed).
   - **Recommended: accept the four.** They are made in this step's documents task, as the design's part 17 says of
     every amendment.
3. **The job on the Windows machine has two parts, and the second replaces the engine there.** Part 1 runs the
   runner alone through the lowered start, with a staged tree; the engine there is not touched. Part 2 installs this
   branch's package as that machine's engine, adds the launcher and `menu-runtime\` by hand, and runs one disc with
   the stand-in agent, which costs nothing. The engine there today is phase 4's acceptance build, whose fixes are
   not on `main` until pull request 80 is merged.
   - **Recommended: part 2 waits until pull request 80 is merged and this branch holds `main` with it, and the build
     then stays installed.** The machine never loses phase 4's fixes that way.
   - The other answer: part 1 closes this step and part 2 moves to step 5. The cost: the engine's own new code (the
     lookup beside it, the registry read, the access entry) would first run on Windows in step 5.
4. **A session folder that cannot be removed stops the mode for that user** until `lazymkvctl menu-remove` has run
   (MR3-R15). After every launch the runner rebuilds the session folder from the few files lazymkv keeps. When the
   old folder cannot be deleted, no later session starts from that work folder, in this job or the next, and the job
   line says so.
   - **Recommended: yes.** The launcher's notes ask for exactly this ("deleted before the next contained program
     starts", "words for a folder that it cannot delete"), and the launcher itself already refuses every later
     launch in the case that is known (B-I1).
   - The cost: one disc whose program manages it costs every later map until the user runs one command. Mending such
     a folder by taking its access list back is left to step 4's four tries on the Windows machine.

5. **Which Java 8 plays the menus on a machine that has two.** The design's order takes the registry's entry before
   `PATH`. Temurin's installer, with its defaults, only adds itself to `PATH`. So beside an older Java 8 that has a
   registry entry, a newer Temurin 8 would not be the one that runs. The design leaves the order to this plan
   (RR-7).
   - **Recommended: the newest update wins.** With `tool_paths.java` empty, every Java 8 that the registry and
     `PATH` give is judged, and the one with the highest update number is taken; equal numbers go by the design's
     order. A Java named in `tool_paths.java` still wins over all (MR3-R7).
   - The other answer keeps the registry first. Then Temurin is chosen on the Windows machine by naming it in
     `tool_paths.java`, which also changes the Java the ripping program is told to use.
   - The cost of the recommended answer: installing a newer Java 8 changes which Java plays the menus, with no
     setting touched. The plan file and the self-test's row say which one it is.

**The owner's answers, 2026-12-27.** "Approve, subagents", to the question whether the plan is approved with the
five recommended answers and carried out by subagents. So: (1) the launcher's folder is kept unwritable and the
launcher is not changed; (2) the four sentences are accepted; (3) part 2 waits for pull request 80, and the build
then stays installed; (4) yes; (5) the newest update wins. Stop S1 was asked the same day and answered "Yes, look
now". What the look found on the Windows machine: the Java 8 home holds `release`, with `JAVA_VERSION="1.8.0_471"`
and `OS_ARCH="amd64"`; the runtime's registry key `1.8` has `JavaHome`, and the kit's key is not there; the local
application data folder's path is 27 characters, all ASCII. So MR3-R7's two facts from memory hold there.

**Not asked here,** because this step does not need them: the rulings MR2-E1 to MR2-E91 of step 2, whether the
launcher's known limits are mended now or with its next change (MR2-E51), the other twelve discs with the changed
launcher, actions pinned by hash, the driver's early end, and Windows device names as picture names (MR2-E15). They
stay open with the owner as the launcher's notes list them.

## What was read for this plan

| What | Where | What it gave |
|---|---|---|
| The design, whole | the spec above | part 7's v2 form, part 10's Java rules, part 11's lookup and access entry, part 12's set-up, removal, job lines and self-test rows, part 15's scope of this step, part 17's documents |
| The launcher's notes | `runtime-step-2-launcher.md` | the three command forms, every word of the answer lines, the two locks, the known limits, and the 20 points this step takes (table below) |
| Step 1's notes | `runtime-step-1-build.md` | the artifact `menu-runtime-windows-x64`, its three shipped files and their hashes |
| The runner | `crates/tools/src/menu_run/` (`runtime.rs`, `session.rs`, `launch.rs`, `command.rs`, `replay.rs`), `crates/tools/src/menu_agent/` (`job.rs`, `run.rs`, `role.rs`) | where the one root is used as two things, the exact key sets of the three files, the four fields kept of the answer line, the grace |
| The engine's step and self-test | `crates/engine/src/menu_map.rs`, `selftest.rs`, `native.rs`, `steps.rs` | the gate's order and sentences, the seam the tests use, the twelve rows and where their names are pinned |
| The tool lookup and the platform | `crates/tools/src/lookup.rs`, `crates/platform/src/` | what exists (a registry read, a whole-list write, the writability test) and what does not (a Java home, a version without a start, one added entry, the container's identity) |
| `lazymkvctl` | `crates/ctl/src/` | the pattern of a command run without the engine (`share_login.rs`), the pinned help text |
| The stand-ins and the whole-job tests | `crates/fake-tools/` | what `fake-menu-runtime` takes and prints, the helper that writes a runtime file, the seven tests that start the runner through the engine |
| The launcher's sources, read only | `crates/menu-launch/src/` (`args.rs`, `env.rs`, `setup.rs`, `line.rs`) | what it does with Java's home, what `left_out=` is, that both set-up forms need the work folder |
| CI | `.github/workflows/`, `packaging/menu-launch/inputs-digest.sh` | the digest's inputs, the path filters, the one counted test file |

Found, and used below:

- **The launcher puts `HOME\bin` and `HOME\bin\server` on the driver's path** (`env.rs`). So Java's home must hold
  `bin\server\jvm.dll`; for a development kit of Java 8 that is its `jre` folder.
- **`left_out=` is the mark of a test build of the launcher** (`line.rs`): it is on every line such a build prints.
- **The engine cannot read the launcher's answer.** A program started with the user's rights gives the engine no
  output stream. Everything that talks to the launcher is therefore the runner's, the menu tool's or `lazymkvctl`'s.
- **The runner's session lock and the launcher's locks already work together:** step 2's replays ran the runner
  with the new launcher and `run\session.lock` in the launcher's work folder (340 entries).
- **The identity of the profile `lazymkv.menu`** is recorded in the launcher's notes (the set-up's line); it follows
  from the name alone, so a test can pin it.
- **The stand-in's two answers that differ from the real launcher's** (`busy` with `error=0`, a refused space with
  `rc=64`) are pinned by v1 tests and stay; its new v2 forms answer as the real launcher does.
- **The driver's log does not record Java's version** (its start line gives libbluray's). So the version in a map
  is the one the engine read (MR3-R20).
- **Temurin 8 has passed the Java table on the hosted runner** (17 of 17 judged rows, the design's part 10 as
  amended) and has played no disc's menu on Windows yet.
- **From memory, to be checked at stop S1:** a Java 8 runtime's home holds a text file `release` with a line
  `JAVA_VERSION="1.8.0_NNN"`; Java's installer writes `JavaHome` under `SOFTWARE\JavaSoft\Java Runtime
  Environment\1.8` (and `...\Java Development Kit\1.8` for a kit) in the machine's 64-bit registry view.
- **From memory:** setting an access list by name without the protected flag keeps what the folder inherits and
  passes a new inheritable entry on to the files already there; Windows' limit for a working folder is about 248 to
  258 characters.

## This plan's rulings (MR3-R1 to MR3-R28)

Each with what it costs if wrong. Rulings made while building are MR3-E1 onwards, in the ledger and the notes.

**Names and forms**

- **MR3-R1. Names.** The v2 form is `lazymkv menu runtime v2`. The release's file is `menu-runtime\runtime.json`
  beside the engine's `bin\`. The launcher beside the engine is `lazymkv-menu-launch.exe`. The work folder is
  `menu-work`, beside the run folders' `menu-agent` in `%LOCALAPPDATA%\lazymkv\`. The plan file's new form is
  `lazymkv menu agent job v2`, the state file's `lazymkv menu command state v2`. The new stage is `set-up`. The
  command is `lazymkvctl menu-remove`. The self-test's new rows are `menu_runtime`, `menu_launcher`, `menu_access`
  and `menu_java`. Cost: step 4's lists and the documents carry these names.
- **MR3-R2. The v2 file's keys are exactly the design's five:** `form`, `result`, `driver`, `libbluray`, `files`.
  `result` must be `last-line`. `driver` is one plain name that ends in `.exe` and is a key of `files`. A key of
  `files` is one or two plain names joined by `/`. `libbluray` is digits and dots, at most 16 characters. The form
  is read before the keys, so each form's key sentence is the right one (today a v2 file is refused with the wrong
  sentence). Cost: one v1 test's "another form" case must name a form that does not exist (`v9`).
- **MR3-R3. One `Runtime` for both forms,** with `programs` and `work` in place of `root`. In v1 both are `root` and
  nothing else changes: its arguments, its lock, its working folder and every v1 test stay. A v2 file needs three
  places from its caller (the launcher, the work folder, Java's home); without them it is refused with `the runtime
  file needs a launcher, a work folder and Java's folder`. Cost: every use of `rt.root` is touched once (about 20
  places in seven files).

**The engine**

- **MR3-R4. The lookup.** A non-empty `tool_paths.menu_runtime` wins and is taken as given, v1 or v2, as every tool
  path in settings is. Otherwise the engine takes `<its folder>\..\menu-runtime\runtime.json` when that is a file;
  it is refused when the folder `menu-runtime` is a link, or when anything in it is a link or could be written by
  the user (everything below it is looked at, no link is followed, since Windows passes the new entry on through a
  junction below). The launcher is needed only for a v2 file and is held to the gate's rule for the runner (a file beside the
  engine; neither it nor its folder writable by the user). Cost: the writability test judges each path alone, not
  the folders above it, as for the other programs today.
- **MR3-R5. The engine reads the runtime file at the gate, for its form and its file names only.** The hashes stay
  the runner's check before every session, and the self-test's. Cost: a changed file is first seen by the runner
  (`runtime: the runtime's files changed`), as today.
- **MR3-R6. The gate's order and sentences** are the table in Task 9. Two of the design's cases get a sentence of
  their own that the design did not list: a runtime beside the engine that the user can write, and an access entry
  that could not be set. Cost: two more lines in the documents.
- **MR3-R7. The menu's Java lookup** (Task 7). The setting `tool_paths.java`, when set, is the only candidate
  (RD-26). Otherwise the candidates are the registry's `JavaHome` under the runtime's key `1.8`, the kit's, and
  every absolute `PATH` folder named `bin` that holds the Java program, where the user can write neither the folder
  nor the file, nor the home that follows from it, its `bin`, its `bin\server`, `jvm.dll`, or its `release` and the
  folder that stands in. The `PATH` folder is made a real path before it is judged, so what is judged is what is handed on. A
  candidate is a home when it holds `bin\server\jvm.dll`; when only its `jre` folder does, that
  folder is the home. The version is the `JAVA_VERSION` of the `release` file in the home, or in the kit's top
  folder, and must begin `1.8.`; a home found by the registry's `1.8` key without that file counts as `1.8`, update
  0. 64-bit is read from the header of `jvm.dll` (machine 0x8664). Of the candidates that pass, the highest update
  number wins, and equal numbers go by the order above (question 5). Nothing is started, and the build's maker is
  not looked at (RR-7). Temurin's own registry keys are not read: its default installation is found on `PATH`.
  Cost: a Java 8 that has no `release` file and is named by the setting or found on `PATH` is not taken, and the
  job says `the Java found does not say its version`; an engine that was running when a Java was installed sees the
  new `PATH` only after a restart.
- **MR3-R8. Paths are handed on as Windows names them, and three kinds are refused before the launcher is called.**
  Java's home, the runtime file's folder and the work folder are made real paths (the standard library's
  canonical form with its `\\?\` prefix taken off; a network path is refused). A path with a letter outside ASCII,
  with a `;`, or longer than its bound is refused with a line of its own: 100 characters for the work folder, 200
  for the programs' folder and Java's home, and 200 for a session's folder, which the runner checks. Cost: a user
  whose own folder has such a letter, or a very long name, gets no maps; the bounds are conservative and are the
  plan's guess at what leaves room under Windows' limit.
- **MR3-R9. The plan file gets four new keys, not one:** `launcher`, `java_home`, `java_version` and `menu_work`,
  each a string or `null` (all `null` for a v1 runtime file). The engine writes only the new form and the runner
  reads only the new form. Cost: three keys more than the design's "one new key"; a plan file of the first form
  left in a job folder by an older engine is refused as `the job plan is of another form`.
- **MR3-R10. The access entry.** One allowed entry on the release's `menu-runtime` folder for the identity that
  follows from `lazymkv.menu`, read and execute (0x1200A9), inherited by folders and files. The engine adds it when
  it is missing, at two moments: when it starts with the mode on, and at the gate of every job that uses the
  release's runtime, after every other check has passed. Never on the folder of a runtime that a setting names
  (RD-11), never taken away by lazymkv. Cost: a standing change to one access list, made by a raised program, as
  RR-6 says.

**The runner and the launcher**

- **MR3-R11. The set-up is asked for at every job,** in the new stage `set-up` between `runtime` and `tree`, only
  for a v2 file. It is safe to repeat and takes the entries off again each time. Only exit 0 with a last line that
  begins `SBRUN setup ok ` and holds no `left_out=` counts; every other answer is a failure (MR2-E14). The launcher
  is ended after 60 seconds. Cost: about one process start a job.
- **MR3-R12. The v2 arguments** are `--time-cap T --programs P --work W --java-home J D S P\<driver> D S
  S\script.txt -maxsec M -persist S\state` and the profile's five options, where `T` is `M` plus 60. The other four
  caps keep the launcher's defaults. The launcher's working folder is the work folder. Cost: none known; this is
  step 2's command line (MR2-R3).
- **MR3-R13. The whole answer line is kept** (Task 3): `call`, `error`, `reason`, `peak_mb`, `left_out`,
  `program_rc`, `ran`, `floor`, `tree`, `revoke`, `status`, `station`, and the line's own text. It is written into
  the session folder as `launch.txt`, which the run's `finish` copies with the three files it copies today. A line
  with `left_out=` is a test build's: the session did not run and the session is refused with `the launcher is a
  test build`. A line with `ran=1` ran, whatever its cause, unless its `program_rc` is 66: with `ran=1` that
  word is the result the launcher had before it failed itself, and 66 says that Java did not start. The state file's `fault` stays two words, as documented.
  Cost: one more small file a session.
- **MR3-R14. `call=busy error=32`: the caller that started the launcher tries again,** every second for at most 30
  seconds, with the same session folder (nothing contained ran in it). After that the session did not run, with the
  line as its cause. The set-up is tried again the same way. `lazymkvctl menu-remove` does not try again: it says
  that a session is running. Cost: a holder that keeps the user's lock for more than 30 seconds costs that job its
  map (a second launch from another work folder, which only a developer's own tools make).
- **MR3-R15. A session folder is rebuilt after every v2 launch, under the session lock** (Task 4). The runner
  copies what lazymkv keeps into a new folder of its own outside `run\` (`script.txt`, `log.txt`, `stdout.txt`, the
  pictures it converted, `launch.txt`), deletes the old session folder whole, and moves the new one to the same
  name. So a session's name is used once (today's rule), and nothing a disc's program made (its files, its `state`
  folder, the driver's cache, any access list) is there when the next contained program starts. When the old folder
  cannot be deleted, or the session left a process, its name goes into `uncleaned.txt` in the work folder; every
  later session of that work folder first tries the deletion again and is refused with `a session's folder could
  not be removed` while it fails. The name is written there before the session's folder is made and taken out
  after the rebuild, so a runner that is ended in between leaves a name, and the next session deletes that folder. Cost: question 4; and a session's `state` folder and the driver's cache are no
  longer there to look at afterwards.
- **MR3-R16. After `revoke=failed`** the rebuild is the deletion the launcher's notes ask for. The line is kept in
  `launch.txt`; when the folder went, the next launch may start. Cost: none beyond MR3-R15.
- **MR3-R17. The time the launcher gets outside its own cap is 180 seconds in v2** (60 today): the runner ends it
  after `M` + 60 + 180. The role's wait after a session it cannot read follows: `M` + 270 in v2, which is the 60, the 180 and the 30
  seconds the busy tries may take before the launch (`M` + 120 in v1,
  as today). MR3-R15 also keeps what the launcher's sweep walks small. The Windows job measures the largest
  difference between the runner's clock and the line's `seconds`, and the notes record it against this number. Cost:
  a stuck launcher holds a role two minutes longer.
- **MR3-R18. The runner's session lock stays `run\session.lock`,** now in the work folder, beside the launcher's
  own two locks. Cost: none known (step 2's replays ran that way).
- **MR3-R19. The state file gets three new keys** (`launcher`, `java_home`, `menu_work`, each a string or `null`)
  and the new form for every bind. The command's rule that nothing it trusts may stand in the agent's work folder
  gains these three places and the programs' folder. Cost: a state file of the first form is refused; none lives
  longer than its run.
- **MR3-R20. A map's `made` block** gets `libbluray` from the v2 file and `java` from the plan's `java_version`,
  which the engine read. For a v1 file both stay `null`. The design says the runner reads Java's version; the
  session's log does not hold it, so the engine's reading is handed on. Cost: the map shows the version of the
  `release` file, not what the running Java reported.

**The command, the tools and the tests**

- **MR3-R21. The self-test's four rows** read only. With the mode off each passes and its detail begins `agent mode
  is off`, followed by what was found. With the mode on: `menu_runtime` passes when the file is found and its files
  have their hashes; `menu_launcher` when a v2 file's launcher stands beside the engine and cannot be written by the
  user (a v1 file: passes, `not needed by a runtime file of the first form`); `menu_access` when the entry is there
  (a runtime named in settings: passes, `not set by lazymkv for a runtime named in settings`); `menu_java` when the
  lookup finds Java 8, with its version and home. Cost: a release's smoke run (step 4) with the mode off must read
  the rows' `path` and detail, since `ok` is true either way.
- **MR3-R22. `lazymkvctl menu-remove`** (Task 11) runs without the engine, and refuses to run with raised rights:
  it deletes a folder a user can write, which a raised program must not walk. It finds the launcher beside itself
  and holds it to question 1's rule, makes the work folder when it is gone (B-M7), asks the launcher for the
  removal, takes only `SBRUN teardown ok` with exit 0 as done, then deletes the work folder. It knows the user's
  lock file by name and says so when it is still there. It leaves the run folders (`menu-agent`) and the access
  entry. Cost: a user at a raised prompt has to open an ordinary one.
- **MR3-R23. `lazymkv-dev menu replay`, `bind` and `run` take a v2 file** with three new options, `--launcher FILE
  --menu-work DIR --java-home DIR`, all three or none. For a v2 file `replay` adds the answer's `cause`, `rc`,
  `peak_mb` and `station` to each entry's line. Cost: three more options on a developer's tool.
- **MR3-R24. The stand-in speaks the launcher's three forms** beside its v1 form (Task 2), checks the launcher's
  folder rules, and answers as the launcher's notes say. Its v1 behaviour and tests do not change. Cost: the
  stand-in's v2 answers are a copy of the notes; a change of the launcher's must be made twice.
- **MR3-R25. Nothing the launcher's digest covers is touched:** nothing under `crates/menu-launch/`, not the root
  `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` or `.cargo/config.toml`. The digest is `main`'s, before and
  after: `ce18a56e8381a299b4abbf16cf4d63b1fd8bc37bd89603ad74d164b157ec9123` since pull request 84 moved
  `windows-sys` (it was `74064ab9...4e60` when this plan was written). Task 13 checks it. Names the launcher owns
  (`lazymkv.menu`, `lazymkv-menu-launch.lock`) are repeated as constants and held equal by tests that read the
  launcher's source text. Cost: two names written twice.
- **MR3-R26. The documents say what is true after this step,** not after step 5. "lazymkv ships none" in
  `agent-harness.md` becomes: a tree that carries a runtime beside the engine needs no setting, and until a release
  carries one a user names their own. The spec's table gets a row for the menu runtime as "installed by hand"
  (step 5 changes it to "shipped"). The item "The release's runtime" of `step-5-engine-step.md` waits for steps 4
  and 5, and the README is touched only by Task 18's one sentence. Cost: two of part 17's changes are made later
  than "the step that builds the thing".
- **MR3-R27. No drawing is added.** If the documents task finds one is needed, it is an SVG file under
  `docs/images/` in the form of the four there, never a Mermaid block. Cost: none.
- **MR3-R28. Temurin 8 on the Windows machine (RR-7, RD-29)** (Task 18). It is installed there with its
  installer's defaults, by the owner or on the owner's word. The lookup is shown to find such an installation
  where it is the only Java in two ways: a test with a tree shaped as that installation and an empty registry, and
  a read-only look at the real installation and at the machine's `PATH`. On that machine, which has an older Java 8
  too, it is chosen by question 5's rule, and the self-test's row names it. The first disc's scripted entries are
  then replayed once each through the release's layout. Until every entry gives its stored effect the documents say
  "Java 8 (64-bit)" and name no build. Cost: one more sitting of the Windows machine, and the first disc's kept
  files and map staged there again.

## What step 3 takes from step 2, point by point

Every point of the launcher's notes' last section, with the task that takes it or the reason it has none.

| The point | Where |
|---|---|
| The command line is the v2 form's argument list | Task 3 (MR3-R12) |
| Java's home as the real path; a link or a home inside `disc\` or `run\` is refused | Tasks 7 and 9 (MR3-R8); the launcher's own refusal reaches the job through Task 5's reason |
| A work folder outside ASCII: the job's line | Task 9 |
| The access entry for the identity that follows from `lazymkv.menu` | Tasks 8 and 9 (MR3-R10) |
| The set-up and the removal take the work folder; every line but `ok` is a failure | Tasks 5 and 11 (MR3-R11, MR3-R22) |
| A launch no longer waits for a station; a failed join still fails | No task: the three `call=` words reach the job through Task 5's reason and `launch.txt` |
| The line's last word `station=` is kept | Task 3 |
| The entries on a joined station stay | No task: nothing of lazymkv's removes them; the documents say so (Task 14, and sentence 2 below) |
| A session folder is never reused or trusted, and is deleted before the next contained program | Task 4 (MR3-R15) |
| After `revoke=failed`, delete before the next launch, with words for a folder that cannot be deleted | Task 4 (MR3-R16) |
| One launch at a time per user; `call=busy error=32`; the caller tries again | Tasks 3 and 5 (MR3-R14) |
| The user's lock file is outside the work folder | Task 11; the installer of phase 5 is told in the hand-over |
| The launcher's folder unwritable, or system libraries by full path | Question 1; Tasks 9 and 11 |
| The runner keeps four fields only; `left_out=` is not run | Task 3 (MR3-R13) |
| The runner's 60 s grace | Task 3 (MR3-R17), measured in Task 16 |
| The removal needs the work folder | Task 11 |
| An over-long path or a `;` | Tasks 3 and 9 (MR3-R8) |
| The stand-in knows none of the three options | Task 2 |
| The replay command keeps neither the line nor the cause | Task 12 |
| An early end leaves the driver's cache | Task 4: the rebuild drops it |
| For step 4 (digest key, `verified`, the lists, the four tries) | Not this step's; carried in the hand-over |

## Four sentences of the design

Step 2 left these inexact. Each is amended in the design with a dated note, in Task 14.

1. **Part 11, the work folder.** As it stands: "It holds the disc trees, the sessions and the lock, laid out as
   `menu-command.md` says." Proposed: "It holds the disc trees, the sessions, the runner's session lock and the
   launcher's own lock, laid out as `menu-command.md` says. A second lock of the launcher's, one for each user, is
   a file outside it: `lazymkv-menu-launch.lock` in the user's local application data folder."
2. **Part 12, what stays and who removes it.** As it stands: "the profile (one name, the same for every release,
   RD-12), the work folder, and the one access entry on `menu-runtime\`", and "it takes the container's entries off
   the work folder, deletes the profile and removes the work folder (RD-13)". Proposed: "the profile (one name, the
   same for every release, RD-12), the work folder, the user's empty lock file in the local application data
   folder, the one access entry on `menu-runtime\`, and at most two entries on a window station that the launcher
   joined, which go when that station ends", and "it makes the work folder when it is gone, takes the container's
   entries off it, deletes the profile and the user's lock file, and removes the work folder (RD-13)".
3. **Part 13, system libraries.** As it stands: "System libraries are loaded from Windows' own folder only."
   Proposed: "System libraries that the launcher loads once it runs are loaded from Windows' own folder only. One
   library, `userenv.dll`, is loaded for it by Windows before that and is looked for beside the launcher first, so
   the rule holds only where the user cannot write the launcher's folder; the engine's gate and `lazymkvctl` refuse
   a launcher whose file or folder the user can write."
4. **Part 14, the hosted runner.** As it stands: "whether a contained program can start on a hosted runner at all
   is not known. The trial found it starts only from a logged-on desktop session, and a runner's job is not one.
   Step 2 tries it. If it starts, the table and the made-up Java class run on every change to the launcher. If it
   does not, CI says so in a line, and the containment is tested where it can be: on the Windows machine, before
   `verified` is set." Proposed: "a contained program does start on a hosted runner, where a job runs raised and
   has no desktop session (step 2 found it). The table and the made-up Java class run there on every change to the
   launcher. 14 rows of the containment table and one of the Java table need what a runner's job lacks; they are
   skipped there and are required on the Windows machine, before `verified` is set." The risk in part 16, "A hosted
   runner may not run the table", is reworded to match: "A hosted runner skips 15 rows, so those rows' regression
   test lives on the owner's machine."

## Global Constraints

- **The repository is public.** No disc title, person's name, host, share or user name, no agent program or model
  name, no browser product name and no process id goes into any committed file, commit message or pull request
  text. Discs are `d01` to `d13`. "The Windows machine" and "the development machine" are the only machine names.
- **Nothing is built before the owner approves this plan** (stop S0).
- **Every push, pull request, download and action on the Windows machine is asked by name, each time** (Task 0).
  Nothing runs on the Windows machine beside a rip; each sitting first checks that no job is going and watches for
  one starting. A proof fetches its logs before anything is deleted.
- **The launcher is not changed.** No file under `crates/menu-launch/`, and none of the digest's other inputs
  (MR3-R25). A task that finds it needs such a change stops and asks.
- **v1 keeps today's contract whole** (RD-7, RD-25). No v1 test's expectation changes except the one MR3-R2 names.
- **No change to `Cargo.lock`.** CI builds with `--locked`. A new `windows-sys` feature goes into
  `crates/platform/Cargo.toml`, never onto the workspace's line.
- **The exact values:** the work folder `%LOCALAPPDATA%\lazymkv\menu-work\`; the profile `lazymkv.menu`; exactly
  Java 8, 64-bit, any update; the first session 60 seconds; the launcher's caps at their defaults (1024 MiB memory,
  a 2048 MiB commit floor, 2048 MiB written, a 4096 MiB free floor); a session 300 seconds by default.
- **Pinned texts that change with this step, each in the task that owns it:** the self-test's row names (listed
  twice in `selftest.rs`, and in `crates/fake-tools/tests/engine_ipc.rs`), `lazymkvctl`'s help text and
  `OWN_COMMANDS` (`crates/ctl/src/tests.rs`), `lazymkv-dev menu`'s usage line (`crates/dev/src/cmd/menu.rs`, twice).
- **No test is added to `crates/fake-tools/tests/layer2.rs`:** `ffmpeg.yml` counts its six.
- **A new required method on the platform's `Host` trait is avoided** (seven implementations); new platform calls
  are free functions behind a seam of the caller's.
- **Tests' waits are injectable.** No new test waits on a real clock for more than a second; caps that tests set
  take CI's factor where the file already uses it.
- **On the development machine:**
  `env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo test --workspace --exclude lazymkv-ocr --locked --offline`
  (add `-- --test-threads=2` when another session is building), and the Windows type-check with the same
  variables: `cargo check --workspace --exclude lazymkv-ocr --target x86_64-pc-windows-msvc --locked --offline
  --all-targets`. No `cargo fmt` or `cargo clippy` there. "Run the tests" in a task means the first command,
  narrowed with `-p` and a test name while a task is in work, and whole before its commit.
- **Commits** are signed through the global configuration and carry the owner's public identity as author and
  committer, with no line that credits an agent; never `--no-gpg-sign`, `--no-verify` or an amend. Each is checked
  with `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` (`G`, that identity, no agent line). If signing fails,
  stop and tell the owner.
- **Subagents get a named model:** the smaller tiers for a narrow, mechanical task, the larger for Tasks 1, 3, 4, 8
  and 9 and for every review; never the session's own by default.
- **The private folder of the discs' kept files is read only and never listed plainly.** Tasks 1 to 14 do not need
  it.
- **The ledger** is `.superpowers/sdd/2026-12-27-menu-runtime-step-3/`, which git ignores.

## Review Focus

The five things the design implies, that a person using this would meet, each pinned by a test in the task that owns
the code.

1. **A user whose own folder has a letter outside ASCII,** so the work folder does too: a plain job line and
   nothing started, not a failed first session. `a_work_folder_outside_ascii_gets_its_line_and_starts_nothing`
   (Task 9).
2. **A Java 8 that is a development kit, or a newer Java named in `tool_paths.java` for the ripping program:** the
   kit's `jre` folder is the home; the newer one is refused and the line names its version.
   `a_kit_of_java_8_gives_its_jre_folder_as_the_home`, `a_newer_java_named_in_settings_is_refused_with_its_version`
   (Task 7).
3. **Another program holds the user's lock for a moment:** the session is tried again, counts nothing against the
   agent, and no map is lost. `a_busy_answer_is_tried_again_and_counts_nothing` (Task 3).
4. **An engine updated while files of the earlier forms lie around:** a plan file or a state file of the first form
   is refused with its fixed sentence and nothing starts. `a_plan_of_the_first_form_is_refused_as_another_form`
   (Task 5), `a_state_of_the_first_form_is_refused` (Task 6).
5. **The removal run in the wrong place or twice:** from a raised prompt it refuses and touches nothing; with the
   work folder already deleted by hand it still removes the profile; run again it ends well.
   `a_raised_start_is_refused_and_nothing_is_touched`, `a_missing_work_folder_is_made_and_the_removal_still_runs`,
   `a_second_removal_ends_well` (Task 11).

## File structure

| File | New or changed | What it holds |
|---|---|---|
| `crates/tools/src/menu_run/runtime.rs` | changed | both forms, `RuntimeFile`, `Runtime`, `Places` |
| `crates/tools/src/menu_run/places.rs` | new | `real_path`, the three path refusals, the bounds |
| `crates/tools/src/menu_run/launch.rs` | changed | the whole answer line |
| `crates/tools/src/menu_run/session.rs` | changed | the v2 arguments, the busy tries, the times, the call of the rebuild |
| `crates/tools/src/menu_run/rebuild.rs` | new | the session folder's rebuild and `uncleaned.txt` |
| `crates/tools/src/menu_run/setup.rs` | new | asking the launcher for the set-up |
| `crates/tools/src/menu_run/command.rs`, `replay.rs`, `mod.rs` | changed | the state file's form, the mark's time, the names |
| `crates/tools/src/menu_agent/job.rs`, `run.rs`, `role.rs` | changed | the plan file's form, the stage `set-up`, the first session's reason, `made` |
| `crates/tools/src/menu_java.rs` | new | the menu's Java lookup |
| `crates/platform/src/win/container.rs`, `lib.rs`, `Cargo.toml` | new, changed | the registry text, the identity, the access entry |
| `crates/engine/src/menu_map.rs`, `native.rs`, `lib.rs`, `steps.rs`, `owner.rs`, `testkit.rs` | changed | the lookup, the gate, the seam, the entry at the start |
| `crates/engine/src/selftest.rs` | changed | the four rows |
| `crates/ctl/src/menu_remove.rs`, `lib.rs`, `main.rs`, `tests.rs` | new, changed | the command |
| `crates/dev/src/cmd/menu.rs`, `menu_run.rs` | changed | the three options, the replay's line |
| `crates/fake-tools/src/menu_runtime.rs` | changed | the stand-in's three new forms |
| `crates/fake-tools/tests/common/menu.rs` | changed | the helper for a v2 tree |
| `crates/fake-tools/tests/` (`menu_runtime.rs`, `menu_session.rs`, `menu_agent_job.rs`, `menu_command.rs`, `menu_replay.rs`, `engine_menu_map.rs`, `engine_ipc.rs`, new `menu_remove.rs`) | changed, new | the v2 siblings of today's tests |
| `docs/menu-agent/runtime-step-3-engine.md` | new | this step's notes |
| `docs/menu-agent/menu-command.md`, `agent-harness.md`, the two specs, the agent mode design, the design, `CONTRIBUTING.md` | changed | Task 14's list |

**Not touched:** `crates/menu-launch/**`, `crates/menu-proof/**`, `packaging/**`, the root `Cargo.toml`,
`Cargo.lock`, `rust-toolchain.toml`, `.cargo/config.toml`, `.github/workflows/**`, `scripts/engine-task.ps1`,
`README.md` but for Task 18's one sentence, `crates/fake-tools/tests/layer2.rs`, `crates/tools/src/lookup.rs` (the ripping program's Java check
stays as it is, RD-26).

---

### Task 0: The stops (the owner's)

Each is asked in chat, in a question that names the action, and waits for the owner's own yes. A yes covers that one
action.

| Stop | Before | What is asked |
|---|---|---|
| S0 | anything is built | this plan, the five questions, and how it is carried out |
| S1 | Task 7 | one read-only look on the Windows machine: the file names in the top folder of the Java 8 home and whether `release` is there with its `JAVA_VERSION` and `OS_ARCH` lines; the two `JavaHome` registry values; the length of the local application data folder's path and whether it is ASCII. Nothing is written there, and no account name is copied into the repository |
| S2 | each push | the push of this branch, each time, with what it holds |
| S3 | Task 15 | opening the pull request as a draft |
| S4 | Task 16 | the downloads, by name and size: this branch's `lazymkv-release-dry-run` package, `menu-tools-windows`, `menu-runtime-windows-x64`, and the launcher's artifact from a `menu-launch` run whose inputs' digest is MR3-R25's |
| S5 | Task 16 | the staging on the Windows machine: one new proof folder in the release's layout, and the proof disc's stored job folder and the stand-in agent's plans from the private folder (the proof disc is the one agent mode's own Windows proof used, `step-5-engine-step.md`) |
| S6 | Task 16 | part 1's run: one access entry set by hand on the proof folder's `menu-runtime`, a one-off raised task that starts the runner lowered, the profile made on the owner's account at first use |
| S7 | Task 17 | part 2's install: stopping the engine when no job is going, `scripts/engine-task.ps1 -Zip`, the launcher and `menu-runtime\` added by hand, three settings |
| S8 | Task 17 | the disc: the owner puts the proof disc in (and `rip-again`, if that machine has filed it) |
| S9 | Task 17 | after the fetch: what is removed and what stays (the proof folder, the settings, the build, the profile through `lazymkvctl menu-remove`) |
| S10 | Task 18 | Temurin 8: its installation on the Windows machine with the installer's defaults, by the owner or on the owner's word; a restart of the engine's task; the staging of the first disc's kept files and its map from the private folder; the replay |
| S11 | Task 19 | marking the pull request ready; the merge is the owner's |

### Task 1: The runtime file's two forms

**Files:**
- Modify: `crates/tools/src/menu_run/runtime.rs`, and every use of `rt.root` and `rt.launcher`:
  `menu_run/session.rs`, `command.rs`, `replay.rs`, `menu_agent/job.rs`, `run.rs`, `role.rs`,
  `crates/dev/src/cmd/menu_run.rs`
- Test: the unit tests of `runtime.rs`

**Interfaces:**
- Produces:

```rust
pub const RUNTIME_FORM: &str = "lazymkv menu runtime v1";      // as today
pub const RUNTIME_FORM_V2: &str = "lazymkv menu runtime v2";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout { V1, V2 }
/// What a v2 file needs from its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places { pub launcher: PathBuf, pub work: PathBuf, pub java_home: PathBuf }
/// What the file says, before any place is known.
pub struct RuntimeFile {
    pub layout: Layout,
    pub programs: PathBuf,              // v1: `root`; v2: the folder the file is in
    pub result: ResultForm,
    pub driver: String,
    pub files: BTreeMap<String, String>,
    pub libbluray: Option<String>,      // v2 only
    pub launcher: Option<String>,       // v1 only: the relative name
    pub launcher_options: Vec<String>,  // v1 only
}
pub struct Runtime {
    pub layout: Layout,
    pub programs: PathBuf,
    pub work: PathBuf,                  // v1: `root`; v2: `places.work`
    pub launcher: PathBuf,              // the full path, in both forms
    pub java_home: Option<PathBuf>,     // v2 only
    pub result: ResultForm,
    pub launcher_options: Vec<String>,
    pub driver: String,
    pub files: BTreeMap<String, String>,
    pub libbluray: Option<String>,
}
pub fn read_runtime_file(path: &Path) -> Result<RuntimeFile, String>;
pub fn parse_runtime_file(bytes: &[u8], file: &Path) -> Result<RuntimeFile, String>;
impl RuntimeFile { pub fn with(self, places: Option<&Places>) -> Result<Runtime, String>; }
pub fn read_runtime(path: &Path, places: Option<&Places>) -> Result<Runtime, String>;
pub fn parse_runtime(bytes: &[u8], file: &Path, places: Option<&Places>) -> Result<Runtime, String>;
impl Runtime { pub fn path_of(&self, name: &str) -> PathBuf; }      // `programs` joined with the name
pub fn check_files(rt: &Runtime) -> Result<(), String>;
pub fn check_files_in(programs: &Path, files: &BTreeMap<String, String>) -> Result<(), String>;
```

- [ ] **Step 1: Write the failing tests** in `runtime.rs`:
  - `a_v2_file_reads_with_its_places`: the design's example (part 7) with three made-up hashes, in a file
    `SCRATCH/rel/menu-runtime/runtime.json`, read with places: `layout == V2`, `programs` is the file's folder,
    `work`, `launcher` and `java_home` are the places', `driver == "menu-drive.exe"`, `libbluray ==
    Some("1.5.0")`, `launcher_options` is empty.
  - `a_v2_file_without_places_is_refused`: `Err("the runtime file needs a launcher, a work folder and Java's
    folder")`.
  - `a_v2_file_is_held_to_its_keys`: one case each for a sixth key (`root`), a missing `libbluray`, `result:
    "exit-code"`, a driver `menu-drive` (no `.exe`), a driver that is no key of `files`, a file name of three parts,
    a `libbluray` of `1.5.0-rc`; the first two give `the runtime file does not hold exactly its keys`, the others
    one fixed sentence each, named in the test (`the runtime file's result is not last-line`, `... driver is not
    one program name`, `... driver is not one of its files`, `... files are not of their form`, `... libbluray is
    not a version`).
  - `a_v1_file_reads_as_before`: today's good file gives `layout == V1`, `programs == work == root`, `launcher ==
    root` joined with the name, and the same answer with and without places.
  - Change `an_unknown_key_a_missing_key_or_another_form_is_refused`: its "another form" case names `lazymkv menu
    runtime v9`; nothing else in it changes.
- [ ] **Step 2: Run them; they fail to compile** (`RUNTIME_FORM_V2` is not defined).
- [ ] **Step 3: Implement the interfaces.** `form` is read first: not a string, the keys' sentence; an unknown
  string, `the runtime file is of another form`; then that form's exact key set. v1's checks and sentences are
  moved, not changed.
- [ ] **Step 4: Replace every `rt.root`.** Where a path is under `disc` or `run`, or is the launcher's working
  folder or the session lock's folder, it becomes `rt.work`; `rt.path_of(..)` stays the way to a program; the
  launcher's path is `rt.launcher`. Callers that read a runtime pass `None` for now (Tasks 5, 6 and 12 give them
  places). The hand-made `Runtime` in `role.rs`'s unit test gets the new fields.
- [ ] **Step 5: Run the whole test set.** Every test that passed before passes, with no expectation changed but
  Step 1's one.
- [ ] **Step 6: Commit** (`menu runtime: read the v2 file beside v1`).

### Task 2: The stand-in speaks the launcher's three forms

**Files:**
- Modify: `crates/fake-tools/src/menu_runtime.rs`, `crates/fake-tools/tests/common/menu.rs`
- Test: `crates/fake-tools/tests/menu_runtime.rs`

**Interfaces:**
- Produces, for every later test:
  - The program, beside its v1 form: `--setup --work DIR`, `--teardown --work DIR`, and the launch form
    `[--time-cap S] [--mem-cap-mb N] [--write-cap-mb N] [--free-floor-mb N] [--commit-floor-mb N] --programs DIR
    --work DIR --java-home DIR DISC SESSION PROGRAM DISC SESSION SCRIPT -maxsec N -persist DIR` and the five
    profile pairs. It is the v2 form when the first argument is `--setup` or `--teardown`, or `--programs` is among
    the options; else v1, as today.
  - `WORK/fake-launch.json`, optional, with the keys `setup` (`ok`, `fail`, `garbage`, `silent`, `test-build`), `teardown` (`ok`,
    `fail`) and `busy_first` (a number: that many calls of any form answer busy first).
  - `WORK/fake-launch-calls.txt`: one word a line for every v2 call, `setup`, `teardown` or `launch`.
  - New words of `fault` in a disc's `fake-menu.json`, v2 only: `revoke` (the menu is played, and the line is the launcher's own for a grant it could not take away: `rc=70 cause=setup ... program_rc=0 ran=1 revoke=failed station=new`),
    `test-build` (` left_out=WORD`, one of the launcher's own words), `late-setup` (`rc=70 cause=setup call=CreateProcessAsUserW error=267`, with a
    log written), `leave-files` (leaves a file `left-by-program.bin` and a folder `state/deep` with a file in the session folder), and on Unix `keep-out` (as `leave-files`, and `state` is left without the right to write in it, so the session folder cannot be deleted).
  - In `common/menu.rs`: `pub fn runtime_v2(tag: &str) -> MenuRoot`, which lays `SCRATCH/rel/bin/` (the stand-in
    copied as the launcher, with `copy_settled`), `SCRATCH/rel/menu-runtime/` (`runtime.json` of the v2 form,
    `menu-drive.exe`, `java/libbluray-j2se-1.5.0.jar`, `java/libbluray-awt-j2se-1.5.0.jar`, made-up bytes with
    their true hashes), `SCRATCH/menu work/disc/d01/fake-menu.json` (the space is on purpose) and `SCRATCH/java/`
    with `bin/server/jvm.dll` (a 64-bit header) and `release` (`JAVA_VERSION="1.8.0_471"`). `MenuRoot` gains
    `places() -> Option<Places>` and `launcher()`; its `root()` answers the work folder for a v2 tree.
- The answers, as the launcher's notes give them:

```text
SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-15-2-1-2-3-4-5-6-7        exit 0
SBRUN setup failed call=CreateAppContainerProfile error=5                                 exit 70
SBRUN setup failed call=busy error=32                                                     exit 70
SBRUN setup failed call=missing error=0                (the work folder is not there)     exit 64
SBRUN teardown ok                                                                         exit 0
SBRUN teardown failed call=walk_depth error=111                                             exit 70
SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0                   exit 70
SBRUN rc=64 cause=refused reason=WORD seconds=0.0 peak_mb=0 left=0                        exit 64
SBRUN rc=N cause=WORD seconds=S peak_mb=1 left=L station=new                              a launch's end
```

  `garbage` prints `SBRUN setup done` with exit 0; `silent` prints nothing with exit 0; `test-build` prints what a
  test build of the launcher answers a set-up with, `SBRUN setup failed call=test_build error=0 left_out=WORD`, exit
  70. Through the v2 form the fault `left` ends as the launcher does when a process was left:
  `rc=70 cause=setup call=job_not_empty error=1 ... left=1 program_rc=0 ran=1 station=new`. The folder words are
  `outside` (the disc not strictly below `WORK/disc`, or the session not strictly below `WORK/run`), `deep` (more
  than four parts below the work folder), `program` (not directly in the programs' folder, or no `.exe`) and
  `missing` (the disc tree, the folder above the session, or Java's home is not there). A repeated option's last
  value stands; an unknown option is `rc=64 cause=refused reason=option`. The fault words of the v1 form work
  through the v2 form too; `refuse` is then the free-space floor's line, `rc=65 cause=folders reason=space`. (The
  folder words' line and the `revoke` line were corrected on 2026-12-27 against the launcher's source, which Task
  2's implementer found to differ from this plan's first text.)

- [ ] **Step 1: Write the failing tests** in `tests/menu_runtime.rs`: `the_v2_form_plays_the_made_up_menu` (a
  launch through `runtime_v2`'s tree ends `cause=exit`, its line ends ` station=new`, `fake-args.txt` holds the
  three folder options, and the session folder was made by the stand-in when it was missing);
  `the_set_up_and_the_removal_answer_in_their_forms` (each row of the block above); `busy_first_answers_busy_that
  _many_times`; `a_folder_outside_its_place_is_refused_with_64` (one case a word). The four v1 tests of the file
  are not edited.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement** the three forms and the helper.
- [ ] **Step 4: Run `cargo test -p fake-tools --test menu_runtime`; all pass, the v1 tests unchanged.**
- [ ] **Step 5: Commit** (`fake-tools: the stand-in runtime speaks the launcher's three forms`).

### Task 3: A v2 launch, and the whole answer

**Files:**
- Create: `crates/tools/src/menu_run/places.rs`
- Modify: `crates/tools/src/menu_run/launch.rs`, `session.rs`, `mod.rs`
- Test: unit tests of `launch.rs` and `places.rs`; `crates/fake-tools/tests/menu_session.rs`

**Interfaces:**
- Consumes: `Runtime`, `Layout` (Task 1); `runtime_v2` (Task 2).
- Produces:

```rust
// mod.rs
pub const OUTSIDE_SECONDS_V2: u32 = 180;
pub const BUSY_TRIES: u32 = 30;
pub const SESSION_PATH_MAX: usize = 200;
pub const LAUNCH_NAME: &str = "launch.txt";
pub fn mark_grace(layout: Layout) -> u64;            // V1: 120, V2: 270

// places.rs
pub const WORK_PATH_MAX: usize = 100;
pub const PROGRAMS_PATH_MAX: usize = 200;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathProblem { Ascii, Semicolon, Long, Unreal }
impl PathProblem { pub fn sentence(self) -> &'static str; }
pub fn real_path(path: &Path) -> Result<PathBuf, PathProblem>;         // Unreal: cannot be resolved, or a network path
pub fn path_problem(path: &Path, max: usize) -> Option<PathProblem>;   // Ascii, then Semicolon, then Long

// launch.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station { New, Joined }
pub struct LastLine {
    pub rc: i32, pub cause: Cause, pub left: u32, pub seconds: f64,     // as today
    pub call: Option<String>, pub error: Option<String>, pub reason: Option<String>,
    pub peak_mb: Option<u64>, pub left_out: Option<String>, pub program_rc: Option<i32>,
    pub ran: bool, pub floor: bool, pub tree: bool, pub revoke_failed: bool,
    pub status: Option<String>, pub station: Option<Station>,
    pub text: String,                                                   // the line, printable ASCII, at most 1,024 bytes
}
impl LastLine {
    pub fn busy(&self) -> bool;       // cause `setup` with `call=busy`
    pub fn detail(&self) -> String;   // `cause=W rc=N`, then ` call=C error=E` or ` reason=R`, ` revoke=failed`, ` left=N` when not 0
}

// session.rs
pub struct Waits { pub grace: Duration, pub outside: Duration, pub busy_pause: Duration, pub busy_limit: Duration }
impl Waits { pub fn of(rt: &Runtime) -> Waits; }    // 60 s; 60 s (v1 last-line), 0 (v1 exit-code), 180 s (v2); 1 s; 30 s
pub fn run_session_with(rt: &Runtime, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool,
                        req: &SessionRequest, waits: &Waits) -> Result<SessionEnd, SessionRefused>;
/// Whether a line's session ran: not for `refused`, `folders` or `setup`, not for `rc=66`, never with `left_out=`;
/// but with `ran=1` always, unless `program_rc=66`.
pub fn ran_of(line: &LastLine) -> bool;
// SessionEnd gains: pub line: Option<LastLine>, pub uncleaned: bool (Task 4 sets it)
// SessionRefused gains: TestBuild, Unclean (Task 4); their words: `the launcher is a test build`,
// `a session's folder could not be removed`
```

  A v2 path that is not valid Unicode is refused before the launch with `Name("a path of the runtime is not plain
  text")`: the platform's start takes its arguments as text, and no path goes through a lossy conversion.
  The sentences of `PathProblem`: `its path has a letter outside ASCII`, `its path has a semicolon`, `its path is
  too long`, `its path cannot be read`. A word of the line is kept only when it is 1 to 64 characters of
  `A-Z a-z 0-9 _ . -` and `x`-prefixed hex for `status`; any other value is left out.

- [ ] **Step 1: Write the failing unit tests.** In `launch.rs`: `every_word_of_a_line_is_kept` (the line `SBRUN
  rc=70 cause=setup call=CreateProcessAsUserW error=267 seconds=1.5 peak_mb=3 left=0 program_rc=1 ran=1 floor=1
  tree=1 revoke=failed status=0xc0000005 station=joined` gives each field, and `detail()` is `cause=setup rc=70
  call=CreateProcessAsUserW error=267 revoke=failed`); `a_v1_line_reads_as_before` (`SBRUN rc=0 cause=exit left=0
  seconds=2.0`); `a_word_that_is_not_plain_is_left_out` (`call=a/b`). In `places.rs`:
  `a_path_is_refused_for_one_of_three_things` (a `é`, a `;`, 101 characters against 100) and
  `a_real_path_has_no_prefix` (a scratch folder reached through `./`).
- [ ] **Step 2: Write the failing tests in `tests/menu_session.rs`:**
  - `the_launcher_gets_the_v2_command_line`: `fake-args.txt` is exactly `--time-cap`, `360`, `--programs`, P,
    `--work`, W, `--java-home`, J, D, S, `P/menu-drive.exe`, D, S, `S/script.txt`, `-maxsec`, `300`, `-persist`,
    `S/state`, and the five profile pairs, for a session of 300 seconds; the launcher's working folder is W.
  - `a_busy_answer_is_tried_again_and_counts_nothing` (Review Focus 3): `busy_first: 2` and a pause of zero give a
    session that ran, three `launch` lines in `fake-launch-calls.txt`, and one session folder.
  - `thirty_busy_answers_end_the_session_as_not_run`: `busy_first: 99` gives `ran == false`, `line.busy()`, and 30
    `launch` lines.
  - `a_test_builds_line_is_refused`: fault `test-build` gives `Err(SessionRefused::TestBuild)`.
  - `a_late_failure_did_not_run_and_keeps_its_call`: fault `late-setup` gives `ran == false` and `line.call ==
    Some("CreateProcessAsUserW")`.
  - In `session.rs`'s unit tests, `a_line_with_ran_1_ran_whatever_its_cause`: the rule `ran_of(&LastLine) -> bool`
    is true for `cause=setup ... program_rc=0 ran=1`, false for `cause=setup ... program_rc=66 ran=1`, false for
    `cause=setup` without `ran=1`, false for `rc=66`, and false for any line with `left_out=`.
  - `a_session_path_past_200_is_refused_before_the_launch`: a job name of 64 and a session name of 64 under a long
    scratch folder give `Err(Name("the session's path is too long"))` and no `launch` line.
  - `the_launcher_is_ended_after_its_time_and_the_outside_time`: fault `hang` with `maxsec` 1, a grace of 100 ms
    and an outside time of 200 ms ends as `killed`, not before 1.3 s and well within 30 s.
  - `the_busy_tries_end_at_their_time_limit`: `busy_first: 99`, a pause of zero and a `busy_limit` of zero give
    one `launch` line and a session that did not run.
  - In `session.rs`'s unit tests, `the_waits_of_a_runtime_are_its_layouts`: `Waits::of` for a v1 last-line, a v1
    exit-code and a v2 runtime gives the values above.
  - `the_launcher_gets_the_documented_command_line` (v1) is not edited.
- [ ] **Step 3: Run them; they fail.**
- [ ] **Step 4: Implement.** `last_line` keeps every `key=value` word it knows; `run_session` and
  `run_session_with_grace` stay as they are named today and call `run_session_with` with `Waits::of(rt)` (the
  second with its grace, which stays the outside time of a v1 last-line launcher too, as today). For v2: the path
  check, the arguments of MR3-R12, the busy loop around the launch (the pause through `waits.busy_pause`, ended by
  `cancel`, by `BUSY_TRIES` launches or by `waits.busy_limit` since the first launch, whichever comes first), the end after `maxsec + grace + outside`, `ran` by `ran_of`, and `TestBuild`. `command.rs` and `role.rs` take their bound from `mark_grace(rt.layout)` in place of
  `MARK_GRACE`.
- [ ] **Step 5: Run the tests of `lazymkv-tools` and `fake-tools`; all pass.**
- [ ] **Step 6: Commit** (`menu sessions: the v2 command line, and the launcher's whole answer`).

### Task 4: A session folder is rebuilt after its launch

**Files:**
- Create: `crates/tools/src/menu_run/rebuild.rs`
- Modify: `crates/tools/src/menu_run/session.rs`, `crates/tools/src/menu_agent/job.rs` (the clean-up of earlier
  jobs), `run.rs` (`finish` copies `launch.txt` too), `crates/fake-tools/src/menu_runtime.rs` (a v2 launch also
  writes its arguments, one a line, to `WORK/fake-launch-args.txt`, the last launch's: a rebuilt session folder
  no longer holds `fake-args.txt`)
- Test: unit tests of `rebuild.rs`; `crates/fake-tools/tests/menu_session.rs`

**Interfaces:**
- Consumes: `LastLine.text`, `SessionEnd.uncleaned`, `SessionRefused::Unclean`, `LAUNCH_NAME` (Task 3).
- Produces:

```rust
pub const KEPT_DIR: &str = "kept";                  // WORK/kept: where a rebuilt folder is made
pub const UNCLEAN_FILE: &str = "uncleaned.txt";     // WORK/uncleaned.txt: one session a line, its two or three
                                                    // names under `run` joined with `/`
/// Copies the kept files into a new folder under WORK/kept, deletes `session` whole, and moves the new folder to
/// its name. `Err` when the old folder could not be deleted; then nothing of it was changed back.
pub fn rebuild_session(work: &Path, session: &Path, line: Option<&str>, pictures: &[String])
    -> Result<(), &'static str>;
pub const LEFT_OUT_FILE: &str = "left-out.txt";     // in a rebuilt folder: the kept files that were not plain
pub fn note_uncleaned(work: &Path, session_names: &str) -> io::Result<()>;
/// Takes one session's line out again; the file goes with its last line.
pub fn forget_uncleaned(work: &Path, session_names: &str) -> io::Result<()>;
/// Tries to delete every session `uncleaned.txt` names; true when none is left (and the file is gone).
pub fn clear_uncleaned(work: &Path) -> bool;
```

  The kept files: `script.txt`, `log.txt`, `stdout.txt`, the picture files the runner's own conversion wrote in
  this session (`pictures`, each one plain file name; a `.png` a disc's program wrote itself is not one of them),
  and `launch.txt`, which is written from `line`. Each is read as a plain file with one link, at most 64 MiB, and
  written new. One that is missing is left out; one that is there but not plain, or too large, is left out and
  named in `left-out.txt` in the new folder, one name a line; any other error of the read is tried again and then
  fails the copy, with the old folder untouched. Nothing else is copied. A link is never followed, in the copy or
  in the deletion.

- [ ] **Step 1: Write the failing tests.** Unit tests of `rebuild.rs`:
  `a_rebuilt_session_holds_only_the_runners_files` (a folder with the three files, two `.png` named in
  `pictures`, a third `.png` that is not, a `.ppm`, a folder `state/deep` with a file, and a link named `x.png` to
  a file outside: afterwards exactly `script.txt`, `log.txt`, `stdout.txt`, the two named `.png` and `launch.txt`,
  byte for byte, and the file outside is untouched); `a_kept_file_that_is_not_plain_is_named_in_left_out`;
  `a_read_error_fails_the_copy_and_keeps_the_old_folder` (`#[cfg(unix)]`, a `log.txt` without its read right);
  `a_noted_session_is_cleared_when_it_can_be_deleted`. In `tests/menu_session.rs`:
  `what_a_program_left_is_gone_after_the_session` (fault `leave-files`: the returned folder holds no
  `left-by-program.bin` and no `state`, the log and the pictures are read as before, and `launch.txt` is the
  line); `an_unremovable_session_stops_the_next_launch` (`#[cfg(unix)]`, fault `keep-out`: the first session returns
  `uncleaned == true` and `uncleaned.txt` names it, the next gives `Err(SessionRefused::Unclean)` with no `launch`
  line, and after the test gives `state` its write right back the next one runs and `uncleaned.txt` is gone);
  `a_session_that_left_a_process_is_noted_and_not_rebuilt` (fault `left`);
  `a_failed_revoke_ran_and_its_folder_is_rebuilt` (MR3-R16, fault `revoke`: `ran == true`, `line` says
  `revoke_failed`, `launch.txt` holds the line with `revoke=failed`, nothing the program left is there, and the next
  session runs); `a_session_ended_before_its_rebuild_is_deleted_by_the_next` (a folder `run/j1/a/s1` with a file
  and the line `j1/a/s1` in `uncleaned.txt`, as a runner ended mid-session leaves them: the next session runs, and
  the folder and the file are gone); `a_first_session_of_two_names_is_noted_and_cleared` (`#[cfg(unix)]`, a
  two-name session with fault `keep-out`: its line has two names, and after the write right is back the next
  session runs); `a_v1_session_folder_is_left_as_today`.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** In `run_session_with`, for v2 only: at the start, under the session lock,
  `clear_uncleaned`, else `Unclean`; then the session is noted, before its folder is made (a note that cannot be
  written refuses the session with `Name("the work folder could not be written")`, and nothing is made); after
  the read-back and the pictures' conversion, still under the lock, the rebuild, and after a rebuild that worked
  the note is taken out again. A rebuild that failed, `left > 0`, or a note that could not be taken out leaves the
  note and sets `uncleaned`. A session that did not run and whose folder was removed is taken out too. The lock is
  dropped after the rebuild in v2, and where it is dropped today in v1. The runner's clean-up of earlier jobs removes `WORK/kept` whole, under the
  session lock. `finish` copies `launch.txt` when it is there; for a v2 runtime it takes a session's files from the
  runner's copy under `WORK/kept` when there is one, and a session folder that holds `left-out.txt` says that the
  logs were not kept (tests `the_logs_of_a_session_come_from_the_runners_copy_when_there_is_one` and
  `a_left_out_file_says_the_logs_were_not_kept`, beside `finish`'s own tests).
- [ ] **Step 4: Run the tests of both crates; all pass.**
- [ ] **Step 5: Commit** (`menu sessions: rebuild a session folder after its launch`).

### Task 5: The plan file's new form, the set-up, and the first session's reason

**Files:**
- Create: `crates/tools/src/menu_run/setup.rs`
- Modify: `crates/tools/src/menu_agent/job.rs`, `run.rs`
- Test: unit tests of `job.rs` and `setup.rs`; `crates/fake-tools/tests/menu_agent_job.rs`

**Interfaces:**
- Consumes: `Places`, `read_runtime` (Task 1); `LastLine::detail`, `real_path`, `BUSY_TRIES` (Task 3).
- Produces:

```rust
// job.rs
pub const JOB_FORM: &str = "lazymkv menu agent job v2";
pub const JOB_STAGES: [&str; 7] = ["rights", "plan", "runtime", "set-up", "tree", "first-session", "clean-up"];
// PLAN_KEYS: today's 13 and "launcher", "java_home", "java_version", "menu_work"
// JobPlan gains: pub launcher: Option<String>, pub java_home: Option<String>,
//                pub java_version: Option<String>, pub menu_work: Option<String>

// setup.rs
pub enum SetupEnd { Ok, Busy, Failed { call: String, error: String }, NoAnswer }
/// The answer's reading alone: `Ok` only for exit 0 and a last `SBRUN` line that begins `SBRUN setup ok ` and
/// holds no `left_out=`.
pub fn setup_answer(exit: Option<i32>, stdout: &[u8]) -> SetupEnd;
pub fn ask_setup(launcher: &Path, work: &Path, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool,
                 busy_pause: Duration) -> SetupEnd;

// run.rs: RunPlan gains  pub places: Option<&'a Places>,  pub java_version: Option<&'a str>
```

  The new fixed sentences: stage `plan`'s words for a refused plan gain `launcher`, `java_home`, `menu_work` and
  `java_version`; stage `runtime`: `the menu work folder cannot be made`, `the job plan does not fit the runtime
  file` (a v2 file and a plan without the three places); stage `set-up`: `the container profile could not be made
  (call=<NAME> error=<N>)`, `the launcher was busy`, `the launcher gave no answer`; stage `first-session`, v2 only:
  `the menu runtime did not play a first session (<detail>)`, where the detail is `LastLine::detail()`, or the
  refusal's own words when the session was refused (the words the menu command gives for a refused session), or
  `no line`. For a v1 file the first session's sentence is today's.

- [ ] **Step 1: Write the failing tests.** In `job.rs`: `the_plan_file_round_trips` with the four keys (strings,
  then all `null`); `a_plan_of_the_first_form_is_refused_as_another_form` (Review Focus 4: today's v1 plan gives
  `the job plan is of another form`, exit code 15); `a_plan_with_one_place_but_not_all_is_refused` (`JOB plan
  refused: launcher`). In `setup.rs`: `every_line_but_ok_is_a_failure` (`setup_answer` for `SBRUN setup done` with exit 0,
  an empty output, `SBRUN setup failed call=CreateAppContainerProfile error=5` with exit 70, the `ok` line with
  ` left_out=token`, the `ok` line with exit 70, `SBRUN setup failed call=busy error=32`, and a test build's own
  `SBRUN setup failed call=test_build error=0 left_out=token` with exit 70: `NoAnswer`, `NoAnswer`, `Failed{..}`,
  `NoAnswer`, `NoAnswer`, `Busy`, `Failed{..}` with the call `test_build`; only the `ok` line with exit 0 gives
  `Ok`). In
  `tests/menu_agent_job.rs`, v2 siblings of the good job and three failures:
  `a_v2_job_sets_up_once_and_plays_through_the_launcher` (`fake-launch-calls.txt` begins `setup`, `launch`; the
  work folder was made by the runner; the end record is `ok`; no `uncleaned.txt`, no `kept`);
  `a_refused_profile_ends_the_job_at_set_up` (end record `set-up`, `the container profile could not be made
  (call=CreateAppContainerProfile error=5)`, no `launch` line, no agent started);
  `a_failed_first_session_names_the_launchers_cause` (fault `late-setup`: `first-session`, `the menu runtime did
  not play a first session (cause=setup rc=70 call=CreateProcessAsUserW error=267)`);
  `a_busy_set_up_is_tried_again`; `a_refused_first_session_names_the_refusal` (a line in `uncleaned.txt` that
  names a folder which cannot be deleted: `the menu runtime did not play a first session (a session's folder
  could not be removed)`). Until Task 6 the two tests of a job that plays on end at `explore`, since the menu
  command cannot read a v2 file before it. The v1 tests of the file change only their plan's form and four `null`
  keys.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** The stage `runtime` for a plan with places: make the one folder `menu_work` (its
  parent is there since stage `plan` made HOME; a link or a file of that name is refused), make it a real path,
  read the runtime with the places, then today's three inside-checks with HOME against both the work folder and
  the programs' folder (today's three sentences), the clean-up of earlier jobs, the files' hashes. Then `set-up`
  (skipped for v1), `tree`, `first-session`. `ask_setup` runs `LAUNCHER --setup --work WORK` through the same
  `launch` a session uses, ended after 60 s, with the busy loop.
- [ ] **Step 4: Run the tests of both crates; all pass.**
- [ ] **Step 5: Commit** (`menu runner: the plan file's second form, the set-up at first use`).

### Task 6: The menu tool's state file, and a map's two versions

**Files:**
- Modify: `crates/tools/src/menu_run/command.rs`, `crates/tools/src/menu_agent/run.rs`, `role.rs`
- Test: unit tests of `command.rs`; `crates/fake-tools/tests/menu_command.rs`, `menu_agent_run.rs`

**Interfaces:**
- Consumes: `Places` (Task 1); `RunPlan.places`, `RunPlan.java_version` (Task 5).
- Produces: the state form `lazymkv menu command state v2` with exactly 21 keys (today's 18 and `launcher`,
  `java_home`, `menu_work`); `Binding` gains `pub places: Option<Places>`; `made()` writes `"libbluray"` from
  `rt.libbluray` and `"java"` from the plan's `java_version`, each `null` when there is none.

- [ ] **Step 1: Write the failing tests:** `the_state_file_holds_its_21_keys` (bound through `runtime_v2`: the
  three are the places; bound through `runtime`: the three are `null`); `a_state_of_the_first_form_is_refused`
  (Review Focus 4); `a_place_inside_the_agents_work_folder_is_refused_at_the_bind` (one case each for the launcher,
  the programs' folder, the menu work folder and Java's home; today's sentence of T8-3); in
  `tests/menu_command.rs`, `play_runs_through_the_launcher_of_the_state` (a v2 bind, one `play`: the work folder's
  `fake-launch-args.txt` holds the three options); in `tests/menu_agent_run.rs`, `a_v2_runs_map_names_both_versions` (`made.libbluray ==
  "1.5.0"`, `made.java == "1.8.0_471"`) and that today's run still writes two `null`s; and in
  `tests/menu_agent_job.rs` the two v2 tests that ended at `explore`
  (`a_v2_job_sets_up_once_and_plays_through_the_launcher`, `a_busy_set_up_is_tried_again`) now end `ok` at `finish`.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** Every later call of the command builds its `Runtime` from the state's runtime file and
  places. `binding()` in `run.rs` hands the plan's places on.
- [ ] **Step 4: Run the tests of both crates; all pass.**
- [ ] **Step 5: Commit** (`menu tool: the state file's second form; a map names libbluray and Java`).

### Task 7: The menu's Java lookup

Stop S1 comes first: its answers (is `release` there, the registry values' names) are written into the ledger, and
a difference from MR3-R7's "from memory" is put to the owner before this task is built.

**Files:**
- Create: `crates/tools/src/menu_java.rs`
- Modify: `crates/tools/src/lib.rs` (the module), `crates/platform/src/lib.rs` and `win/mod.rs` (one public
  function)
- Test: unit tests of `menu_java.rs`

**Interfaces:**
- Consumes: `real_path` (Task 3); `Host::user_writable`, `Found`, `exe_name` (today's).
- Produces:

```rust
// lazymkv-platform
/// A text value of the machine's registry, 64-bit view; `None` when it is not there, and always off Windows.
pub fn machine_registry_text(key: &str, value: &str) -> Option<String>;

// lazymkv-tools::menu_java
pub const JRE_KEY: &str = r"SOFTWARE\JavaSoft\Java Runtime Environment\1.8";
pub const JDK_KEY: &str = r"SOFTWARE\JavaSoft\Java Development Kit\1.8";
pub const HOME_VALUE: &str = "JavaHome";
pub struct MenuJava { pub home: PathBuf, pub version: String, pub found: Found }
#[derive(Debug, PartialEq, Eq)]
pub enum NoJava { None, Other(String), NotSixtyFour, NoVersion }
impl NoJava { pub fn sentence(&self) -> String; }
pub fn find_menu_java(settings: &Settings, host: &dyn Host, path_var: Option<&OsStr>,
                      registry: &dyn Fn(&str, &str) -> Option<String>) -> Result<MenuJava, NoJava>;
```

  The sentences: `no Java 8 was found: no Java was found`, `no Java 8 was found: found Java <version>` (the version
  cut to 32 printable ASCII characters), `no Java 8 was found: the Java 8 found is not 64-bit`, `no Java 8 was
  found: the Java found does not say its version`. `found` is `Settings`, `InstallFolder` (the registry) or `Path`.
  When no candidate passes, the answer is the first candidate's reason, or `None` when there was none. The update
  number is the digits after `_` in the version, 0 when there are none.

- [ ] **Step 1: Write the failing tests,** each on a made-up home in a scratch folder (`bin/server/jvm.dll` with a
  64-bit or 32-bit header, `release`):
  `the_registrys_runtime_is_found` (version `1.8.0_471`, `InstallFolder`);
  `a_kit_of_java_8_gives_its_jre_folder_as_the_home` (Review Focus 2: the kit's key, the JVM under `jre`);
  `a_newer_java_named_in_settings_is_refused_with_its_version` (Review Focus 2: `release` says `17.0.9`, a good
  Java 8 stands in the registry, and the answer is `Other("17.0.9")`);
  `a_setting_that_names_java_8_wins`; `a_32_bit_java_8_is_refused`;
  `a_home_without_a_release_file_counts_only_from_the_registry` (`1.8` from the registry, `NoVersion` from the
  setting); `a_pointer_on_path_outside_a_home_is_not_taken` (a folder not named `bin`, and a `bin` whose parent
  holds no JVM); `a_path_folder_the_user_can_write_is_skipped`; `a_home_is_handed_on_as_its_real_path` (a home
  reached through `x/../home`); `no_java_at_all_says_so`;
  `a_default_temurin_installation_is_found_on_path_alone` (MR3-R28: an empty registry, and on `PATH` the `bin` of
  a kit folder `jdk-8.0.514.7-hotspot` with the Java program in `bin`, the JVM under `jre/bin/server` and `release`
  in the kit's top folder saying `1.8.0_514`: the home is its `jre` folder, the version `1.8.0_514`, `found` is
  `Path`); `the_newest_update_of_two_wins` (question 5: the registry's runtime at `1.8.0_471` and that kit on
  `PATH` give the kit; two of the same update give the registry's; a `PATH` candidate that fails its check does not
  hide a registry candidate that passes).
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement** by MR3-R7. The header's reading: bytes `MZ`, the offset at 0x3C, `PE\0\0`, the machine
  word. `release` is read as a plain file of at most 64 KiB. No process is started: the module does not use
  `ProcessGuard` or `std::process`.
- [ ] **Step 4: Run the tests and the Windows type-check; both pass.**
- [ ] **Step 5: Commit** (`menu runtime: a Java lookup of its own, which starts nothing`).

### Task 8: The container's identity and the one access entry

**Files:**
- Create: `crates/platform/src/win/container.rs`
- Modify: `crates/platform/src/lib.rs`, `win/mod.rs`, `crates/platform/Cargo.toml` (the feature
  `Win32_Security_Isolation`)
- Test: Windows-only unit tests in `container.rs`

**Interfaces:**
- Produces (free functions of `lazymkv-platform`; off Windows the first and third give `Err` of kind
  `Unsupported`, the second `Ok(true)`):

```rust
pub const READ_EXECUTE: u32 = 0x0012_00A9;
/// The identity that follows from a container profile's name, as text.
pub fn container_sid(profile: &str) -> io::Result<String>;
/// True when `folder`'s own list has an allowed entry for `sid` that holds READ_EXECUTE and is inherited by
/// folders and files.
pub fn folder_entry_present(folder: &Path, sid: &str) -> io::Result<bool>;
/// Adds that entry and leaves every other entry, and what the folder inherits, as it is.
pub fn add_folder_entry(folder: &Path, sid: &str) -> io::Result<()>;
```

- [ ] **Step 1: Write the failing tests** (`#[cfg(windows)]`):
  `the_identity_of_the_profile_name_is_the_one_the_launcher_printed`: `container_sid("lazymkv.menu")` is
  `S-1-15-2-1891080060-4276903923-656229085-3841198087-2423902025-831708893-409857602` (the launcher's notes);
  `an_entry_is_added_once_and_reaches_the_files`: on a scratch folder with a file in it, `present` is false, then
  `add`, then `present` is true, the list read back with the crate's test-only reader names the identity once on
  the folder and as inherited on the file, a file made afterwards has it too, a second `add` leaves one entry, and
  the entries that were there before are all still there.
- [ ] **Step 2: Run the Windows type-check; it fails** (the functions are not defined).
- [ ] **Step 3: Implement** with `DeriveAppContainerSidFromAppContainerName`, `GetNamedSecurityInfoW`,
  `SetEntriesInAclW` (grant, `READ_EXECUTE`, inherited by sub-folders and files) and `SetNamedSecurityInfoW` with
  the access list alone. The unsafe code stays in this one module with the crate's conventions for owned memory.
- [ ] **Step 4: Run the type-check and the crate's tests on the development machine; they pass** (the Windows
  tests run in CI, Task 15).
- [ ] **Step 5: Commit** (`platform: a container's identity, and one access entry on a folder`).

### Task 9: The engine's lookup and gate

**Files:**
- Modify: `crates/engine/src/menu_map.rs`, `native.rs`, `lib.rs`, `steps.rs`, `owner.rs`, `testkit.rs`
- Test: unit tests of `menu_map.rs` and `native.rs`

**Interfaces:**
- Consumes: `read_runtime_file`, `Layout` (Task 1); `real_path`, `path_problem`, the bounds (Task 3); `JobPlan`'s
  new fields (Task 5); `find_menu_java` (Task 7); the three platform functions (Task 8).
- Produces:

```rust
// menu_map.rs
pub const MENU_PROFILE: &str = "lazymkv.menu";
pub const LAUNCHER_NAME: &str = "lazymkv-menu-launch";
pub const MENU_WORK_DIR: &str = "menu-work";
pub trait RuntimeAccess: Send + Sync {
    fn present(&self, folder: &Path) -> io::Result<bool>;
    fn add(&self, folder: &Path) -> io::Result<()>;
}
// AgentSeam gains:
//   pub launcher: Option<PathBuf>,           the launcher beside the engine
//   pub release_runtime: Option<PathBuf>,    <the engine's folder>/../menu-runtime/runtime.json
//   pub menu_work: Option<PathBuf>,          beside `home`: <home's parent>/menu-work
//   pub path_var: Option<OsString>,
//   pub registry: Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>,
//   pub access: Arc<dyn RuntimeAccess>,
pub(crate) struct FoundRuntime { pub file: PathBuf, pub named: bool, pub parsed: RuntimeFile }
/// Rows 5 and 6 of the gate as one function, which the self-test calls too; `Err` holds the row's reason.
pub(crate) fn found_runtime(seam: &AgentSeam, host: &dyn Host, settings: &Settings) -> Result<FoundRuntime, String>;
/// Called once, where the engine first has its settings: adds the entry when the mode is on, the release's v2
/// file is found and the entry is missing. A failure goes to the engine's own log and stops nothing.
pub(crate) fn set_access_at_start(seam: &AgentSeam, host: &dyn Host, settings: &Settings, log: &mut dyn FnMut(&str));

// native.rs
pub(crate) struct BinaryPaths { pub resources: PathBuf, pub ctl: PathBuf, pub ocr: PathBuf, pub menu_run: PathBuf,
                                pub menu: PathBuf, pub menu_launch: PathBuf, pub menu_runtime: PathBuf }
pub(crate) fn binary_paths(exe: &Path) -> BinaryPaths;
// EngineConfig gains: pub menu_launch: Option<PathBuf>, pub menu_runtime: Option<PathBuf>
```

- The gate, in order; the first that fails writes `menu map: not made: <reason>` and starts nothing. Rows 1 to 4
  and 9 to 12 are today's.

| # | Check | The reason when it fails |
|---|---|---|
| 1 to 4 | the mode is on; no mark; menu files kept; a disc ID | as today |
| 5 | the runtime file: the setting, else the release's (MR3-R4) | `no menu runtime was found`; or `the menu runtime beside the engine can be changed without administrator rights` |
| 6 | the file reads, for its form | `the menu runtime file cannot be read: <the file's own sentence>` |
| 7 | the runner, the menu tool, the worker beside the engine; for v2 also the launcher | today's two sentences, with `lazymkv-menu-launch` as a fourth name |
| 8, v2 only | Java 8 (Task 7) | the lookup's sentence |
| 8a, v2 only | the three paths: the programs' folder and Java's home made real and held to 200, the work folder held to 100 | `<what> cannot be used: <PathProblem's sentence>`, with `the menu runtime's folder`, `Java's folder` or `the menu work folder` |
| 9 to 12 | the command's check; HOME known; the lock; HOME not taken | as today |
| 13, the release's v2 file only | the access entry is there, or is added | `the menu runtime's folder could not be opened to the container (Windows error <N>)` |
| then | the mark; the plan file of the new form, with the four keys (`null` for v1); the start | as today |

  `NO_RUNTIME`'s old sentence, `no menu runtime is named (tool_paths.menu_runtime)`, goes. The names of a v2
  file's files come from the file, so rows 5 and 6 are the one function `found_runtime`. The plan's `runtime` is the
  file's real path for a v2 file; a v1 file's path is handed on as it is spelled, as today. Java's home is held to
  `PROGRAMS_PATH_MAX`.

- [ ] **Step 1: Write the failing tests** in `menu_map.rs`, with a fake `RuntimeAccess` that counts, a registry
  closure, and a scratch release tree:
  - Extend `each_gate_writes_its_line_and_starts_nothing` with a row for each new reason above (twelve rows: the
    two of row 5, one of row 6, the launcher missing and writable, three of Java, three of 8a, the entry's error).
    Each asserts the exact line, zero starts, and zero `add` calls but in the last.
  - `a_release_runtime_the_user_can_write_is_refused`: one case each for the folder, the file, a named file, the
    folder `java`, a file that the runtime file does not name, a link below the folder, and the folder itself being a
    link.
  - `a_named_runtime_wins_over_the_releases`.
  - `a_work_folder_outside_ascii_gets_its_line_and_starts_nothing` (Review Focus 1): `menu map: not made: the menu
    work folder cannot be used: its path has a letter outside ASCII`.
  - `the_plan_file_holds_the_four_places_for_v2_and_nulls_for_v1`.
  - `the_entry_is_added_once_and_only_on_the_releases_folder`: a first job calls `present` then `add`; a second
    only `present`; a v2 file named by the setting calls neither.
  - `a_v1_runtime_needs_no_launcher_and_no_java`: a v1 file named by the setting, no launcher in the seam, an
    empty registry: the runner is started.
  - `the_engine_sets_the_entry_when_it_starts_with_the_mode_on`, and not with the mode off.
  - In `native.rs`: `binary_paths` gives `bin\lazymkv-menu-launch.exe` and `bin\..\menu-runtime\runtime.json`.
  - `the_names_are_the_launchers`: the text of `crates/menu-launch/src/win/sid.rs` holds `"lazymkv.menu"`, and the
    launcher's sources hold `lazymkv-menu-launch.lock` (MR3-R25; the file is only read).
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** `AgentSeam::native` takes the two new paths and builds the registry closure from
  `machine_registry_text` and the access from Task 8's functions with `container_sid(MENU_PROFILE)`. The test
  kit's seam has a registry that knows nothing and an access that says present.
- [ ] **Step 4: Run the engine's tests and the Windows type-check; both pass.** The seven whole-job tests of
  `crates/fake-tools/tests/engine_menu_map.rs` pass with only their seam's new fields added.
- [ ] **Step 5: Commit** (`engine: find the menu runtime, the launcher and Java 8; set the access entry`).

### Task 10: The self-test's four rows

**Files:**
- Modify: `crates/engine/src/selftest.rs`, `owner.rs` (what `CheckEnv` is given)
- Test: unit tests of `selftest.rs`; `crates/fake-tools/tests/engine_ipc.rs`

**Interfaces:**
- Consumes: `found_runtime`, `FoundRuntime`, `RuntimeAccess` (Task 9); `check_files_in` (Task 1);
  `find_menu_java` (Task 7).
- Produces: sixteen rows, the four new ones last, in the order `menu_runtime`, `menu_launcher`, `menu_access`,
  `menu_java`. Their details, with the mode on:

| Row | Passes with | Fails with |
|---|---|---|
| `menu_runtime` | `found, files unchanged` (`path` is the file; `found` is `settings` or `resources`) | the gate's reason of rows 5 and 6, or `the runtime's files changed` |
| `menu_launcher` | `beside the engine`; or `not needed by a runtime file of the first form` | the gate's reason of row 7 for the launcher |
| `menu_access` | `the entry is there`; or `not set by lazymkv for a runtime named in settings`; off Windows `not checked on this system` | `missing; the next job with the mode on sets it, and so does a restart of the engine`; or `cannot be read (Windows error <N>)` |
| `menu_java` | `Java <version>` (`path` is the home, `version` the version) | the lookup's sentence |

  With the mode off every one of the four passes, and its detail is `agent mode is off; ` and then the detail it
  would have had. A row whose runtime was not found reports the others as `no menu runtime was found`.

- [ ] **Step 1: Write the failing tests:** change the two tests that pin the row names (`selftest.rs`, and the
  names array in `tests/engine_ipc.rs`) to sixteen; `the_four_rows_pass_for_a_release_tree_with_the_mode_on`;
  `the_four_rows_pass_with_the_mode_off_and_say_what_they_found`; `a_changed_file_fails_the_runtime_row`;
  `a_missing_entry_fails_the_access_row_and_is_not_added` (the fake access sees no `add`);
  `no_row_starts_a_program` (the processes fake of `CheckEnv` saw no start for the four).
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** `CheckEnv` is given the engine's `AgentSeam` (or `None`, where every row says `not
  checked: the engine has no agent step`). Both lists of names in `selftest.rs` gain the four.
- [ ] **Step 4: Run the engine's tests and `cargo test -p fake-tools --test engine_ipc`; all pass.**
- [ ] **Step 5: Commit** (`self-test: four rows for agent mode's runtime`).

### Task 11: `lazymkvctl menu-remove`

**Files:**
- Create: `crates/ctl/src/menu_remove.rs`, `crates/fake-tools/tests/menu_remove.rs`
- Modify: `crates/ctl/src/lib.rs`, `main.rs`, `tests.rs`

**Interfaces:**
- Produces:

```rust
// crates/ctl/src/menu_remove.rs
pub const LAUNCHER: &str = "lazymkv-menu-launch";       // the program's name, without `.exe`
pub const WORK_DIR: &str = "menu-work";
pub const USER_LOCK: &str = "lazymkv-menu-launch.lock";
/// What the command needs from the machine; `main.rs` builds it on Windows, the tests build their own.
pub struct Removal<'a> {
    pub raised: bool,
    pub exe_dir: Option<PathBuf>,                       // the folder `lazymkvctl` itself is in
    pub local: Option<PathBuf>,                         // %LOCALAPPDATA%
    pub writable: &'a dyn Fn(&Path) -> bool,            // could the user write this path
    pub run: &'a dyn Fn(&Path, &[OsString]) -> io::Result<(i32, Vec<u8>)>,   // exit code and standard output
}
pub fn run(argv: &[String], env: Env, removal: Option<Removal>) -> i32;
```

  `menu-remove` joins `OWN_COMMANDS` and the usage text (`  lazymkvctl menu-remove      remove agent mode's
  container profile and its work folder (run without administrator rights)`). The steps, and what is printed:

| Step | When it fails | Exit |
|---|---|---|
| not Windows (`removal` is `None`) | `menu-remove works on Windows only` | 4 |
| any argument after the command | the usage line | 2 |
| not raised | `menu-remove must be run without administrator rights; it works on your own account's folders` | 4 |
| `%LOCALAPPDATA%` known | `the user's own folder is not known (LOCALAPPDATA is not set)` | 1 |
| the launcher is a file beside `lazymkvctl` | `lazymkv-menu-launch is not beside lazymkvctl` | 1 |
| neither it nor its folder writable by the user | `lazymkv-menu-launch can be changed without administrator rights` | 1 |
| the work folder is made when it is gone | `the folder <path> cannot be made` | 1 |
| `LAUNCHER --teardown --work <path>`: exit 0 and the last line `SBRUN teardown ok` | `call=busy`: `a menu session is running; run this again when it has ended`. Anything else: `the set-up could not be removed: <the launcher's last line, or "no answer">`; the work folder is left | 1 |
| the work folder is deleted whole, no link followed | `the container profile is removed, but the folder <path> could not be deleted; delete it as an administrator` | 1 |
| the user's lock file, if it is still there, is deleted when it is an empty plain file | `the lock file <path> is still there` | 1 |
| done | `removed: the container profile, the lock file and <path>`, then `left: the runs' folders in <menu-agent's path>, and the access entry on the menu-runtime folder, which goes with that folder` | 0 |

- [ ] **Step 1: Write the failing tests** in `crates/ctl/src/tests.rs` and `menu_remove.rs`, with a `run` closure
  that records its calls: `a_raised_start_is_refused_and_nothing_is_touched` (Review Focus 5: exit 4, no call, the
  work folder still there); `a_missing_work_folder_is_made_and_the_removal_still_runs` (Review Focus 5: the call's
  arguments are `--teardown`, `--work`, the path; exit 0; the folder is gone afterwards);
  `a_second_removal_ends_well` (Review Focus 5); `a_busy_answer_says_a_session_is_running`;
  `every_line_but_teardown_ok_leaves_the_folder` (`SBRUN teardown failed call=walk_depth error=111`, an empty
  output, `SBRUN teardown ok` with exit 70, a line with ` left_out=x`);
  `a_launcher_the_user_can_write_is_refused`; the two pinned texts (the help block, `OWN_COMMANDS` with four
  names). In `crates/fake-tools/tests/menu_remove.rs`: `the_removal_runs_the_stand_in` (a `run` closure that
  starts `runtime_v2`'s launcher for real: exit 0, `fake-launch-calls.txt`'s last word was `teardown` before the
  folder went) and `the_names_are_the_same_in_every_crate` (`lazymkv_ctl::menu_remove::{LAUNCHER, WORK_DIR}` equal
  the engine's `LAUNCHER_NAME` and `MENU_WORK_DIR`).
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** `main.rs` builds the `Removal` on Windows from `process_is_raised()`, the program's
  own folder, the variable `LOCALAPPDATA`, the platform's `user_writable`, and `std::process::Command` with its
  standard output piped and no input. `lib.rs` dispatches the name before `own`, as `share-login` is.
- [ ] **Step 4: Run `cargo test -p lazymkv-ctl` and `-p fake-tools --test menu_remove`; all pass.**
- [ ] **Step 5: Commit** (`lazymkvctl: menu-remove takes agent mode's set-up away`).

### Task 12: `lazymkv-dev menu` takes a v2 file

**Files:**
- Modify: `crates/dev/src/cmd/menu.rs`, `menu_run.rs`
- Test: the unit tests of both; `crates/fake-tools/tests/menu_replay.rs`

**Interfaces:**
- Consumes: `Places`, `read_runtime` (Task 1); `SessionEnd.line` (Task 3).
- Produces: `replay`, `bind` and `run` take `[--launcher FILE --menu-work DIR --java-home DIR]`. All three or none
  (`menu: --launcher, --menu-work and --java-home go together`); given with a v1 file they are refused (`menu: a
  runtime file of the first form names its own launcher`); a v2 file without them gets the file's own sentence
  (Task 1). `bind` and `run` hand them on as the binding's and the run's places. For a v2 file, each entry's line
  of `replay` ends with ` cause=<word> rc=<N> peak_mb=<M> station=<new|joined>` of its last run (a word that the
  line did not hold is left out); a v1 replay's lines are today's.

- [ ] **Step 1: Write the failing tests:** the usage line (pinned twice in `menu.rs`);
  `the_three_options_go_together`; `a_v1_file_refuses_them`; in `tests/menu_replay.rs`,
  `a_v2_replay_prints_the_launchers_words` (an entry's line ends ` cause=exit rc=0 peak_mb=1 station=new`) and
  that the v1 replay's lines are unchanged.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `cargo test -p lazymkv-dev` and `-p fake-tools --test menu_replay`; all pass.**
- [ ] **Step 5: Commit** (`lazymkv-dev menu: replay, bind and run take a v2 runtime file`).

### Task 13: The whole job with the mode on, through the release's layout

**Files:**
- Modify: `crates/fake-tools/tests/engine_menu_map.rs`
- Test: the same file

**Interfaces:**
- Consumes: everything above. The file's helper `agent(tag)` gets a sibling `agent_v2(tag)`: `runtime_v2`'s tree;
  a seam whose `launcher` and `release_runtime` are that tree's, whose `menu_work` is `SCRATCH/menu work`, whose
  registry answers the runtime's key with the made-up home, and whose access is a counting fake; settings with the
  agent command and **no** `tool_paths.menu_runtime` and no `tool_paths.java`.

- [ ] **Step 1: Write the tests** (they should pass at once; a failure is a defect of an earlier task, mended
  there):
  - `a_job_with_nothing_set_but_the_command_files_with_its_map`: `job.log` holds `menu map: the agent run started`
    and `menu map: made in`; the plan file in the job folder has the form `lazymkv menu agent job v2` and the four
    places; the access fake saw one `add` for `rel/menu-runtime`; `fake-launch-calls.txt` begins `setup`,
    `launch`; the work folder's `fake-launch-args.txt` names the three folders; the map's `made` has `libbluray`
    `1.5.0` and `java` `1.8.0_471`; afterwards the work folder holds no disc tree, no session, no `kept` and no
    `uncleaned.txt`.
  - `no_java_8_gives_its_line_and_the_job_goes_on`: the registry knows nothing: `menu map: not made: no Java 8 was
    found: no Java was found`, the note `menu_map_not_used`, the job files as with the mode off.
  - `a_refused_profile_gives_its_line`: `menu map: not made: set-up: the container profile could not be made
    (call=CreateAppContainerProfile error=5)`.
  - `a_first_session_the_launcher_fails_names_its_cause`: `menu map: not made: first-session: the menu runtime did
    not play a first session (cause=setup rc=70 call=CreateProcessAsUserW error=267)`.
  - `a_tree_without_a_runtime_says_none_was_found`: no `rel/menu-runtime`: `menu map: not made: no menu runtime
    was found`.
- [ ] **Step 2: Run the whole test set on the development machine,** then the Windows type-check. Both pass.
- [ ] **Step 3: Check what must not have moved:** `bash packaging/menu-launch/inputs-digest.sh` prints MR3-R25's
  value; `git diff --stat origin/main -- crates/menu-launch Cargo.toml Cargo.lock rust-toolchain.toml .cargo
  packaging .github crates/fake-tools/tests/layer2.rs` prints nothing.
- [ ] **Step 4: Commit** (`tests: the whole job with the mode on, through the release's layout`).

### Task 14: The documents

**Files:**
- Create: `docs/menu-agent/runtime-step-3-engine.md`
- Modify: `docs/menu-agent/menu-command.md`, `docs/menu-agent/agent-harness.md`,
  `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`,
  `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`,
  `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md`, `docs/phase2/engine.md`, `CONTRIBUTING.md`

| Document | What changes |
|---|---|
| `menu-command.md` | "A runtime" and the paragraph that says no pull request ships a launcher; "The runtime file": the v2 form beside v1, its keys, who gives it its three places; the command line: v2's beside v1's, the times (60 and 180), the busy tries; "The layout": the two folders, `kept`, `uncleaned.txt`, `launch.txt`, the rebuild; "What counts as not run": `left_out=`, `ran=1`; the bind's rule and the state file's 21 keys; `replay`'s options and words; the plan file's new form and keys; the stage `set-up` and the new sentences; the wait of up to 570 seconds for v2; what the runner removes |
| `agent-harness.md` | "Before you turn it on": the count of points; point 4 by MR3-R26; a new point for Java 8, 64-bit, installed where its installer puts it, with no build named (Task 18 names one), and that the engine is restarted after Java is installed; a new point that a disc's program can fill the drive until the free-space floor ends it (the design's part 16); the table of lines: the changed first row, the launcher as a fourth program, and a row for each new line of Tasks 5 and 9; the example's `tool_paths` line goes; a section for `lazymkvctl menu-remove` and what stays on the machine |
| The spec, 4.4 and its settings table | a row for the menu runtime, "installed by hand" for now; the Java row gains agent mode and "Java 8"; the lookup sentence names the runtime file; `tool_paths.menu_runtime`'s default is the file beside the engine; the self-test's sentence names the four rows |
| The phase 2 design, 3.6, 11.1 and 11.5 | the lookup's sentence; the Java row; one sentence that the engine also finds `menu-runtime\` beside `bin\` (the tree itself is step 4's) |
| `docs/phase2/engine.md` | the self-test's sixteen rows |
| The agent mode design, 8.2, 8.3 and 12 | three dated notes that point at the design and at this step's notes (the runtime's parts, the gate's new order, which Java) |
| The design | the four sentences above and part 16's echo, each with a dated note; part 10's "which the runner reads" by MR3-R20 and its lookup order by question 5; part 12's first row by MR3-R6 |
| `CONTRIBUTING.md` | the launcher as a sixth program a source build needs beside the engine for a v2 file, and how a source build names a runtime |

  The notes file follows steps 1 and 2: what was built, the owner's answers, the rulings as built (MR3-R and
  MR3-E), every fixed sentence and where it is written, the proofs (Tasks 13, 15 to 18, counts only), what was not
  proven, and "What step 4 takes from this one" (below).

- [ ] **Step 1: Write the documents.** Every sentence is checked against the code as built, not against this
  plan. No name the repository must not hold.
- [ ] **Step 2: Check:** `grep -rn "no menu runtime is named" docs/ crates/` finds nothing; every fixed sentence
  of Tasks 1, 3, 5, 7, 9 and 11 is found in a document by `grep -F`.
- [ ] **Step 3: Commit** (`docs: the menu runtime's step 3`).

### Task 15: The push, the pull request and CI

| What happens | What is done |
|---|---|
| Stop S2 | the first push of the branch, asked by name |
| CI runs on three systems | the Windows job runs Task 8's tests for the first time; a failure is mended in its task and pushed again, each push asked |
| The `menu-launch` and `menu-runtime` workflows | neither starts, since none of their paths changed; that they did not start is recorded |
| Stop S3 | the pull request, as a draft, with a text that holds no agent line; its checks are read with the app's own tools, not polled |
| The counts | each system's test count, and the release workflow's dry-run package, go into the notes |

- [ ] **Step 1: Ask S2, push, and read CI's result when the owner says it has ended.**
- [ ] **Step 2: Ask S3 and open the draft pull request.**
- [ ] **Step 3: Record the counts in the notes; commit.**

### Task 16: The Windows machine, part 1: the runner alone

Nothing here touches the engine on that machine. Each row waits for its stop. Before every sitting: no job is
going, and the sitting watches for one starting.

| What happens | What is done |
|---|---|
| Stop S4 | the four downloads onto the development machine, each checked against the hash its run published |
| Stop S5 | one new proof folder, made over a raised connection, its access list read and set so that the user cannot write it: `rel\bin\` (CI's runner, menu tool, worker, `lazymkv-dev`, the stand-in agent, the launcher), `rel\menu-runtime\` (the driver, `java\` with the two archives, and a `runtime.json` of the v2 form written by hand with the three hashes, which must equal step 1's recorded values), the proof disc's stored job folder, the stand-in agent's plans, and a plan file of the new form with that machine's paths (the launcher, Java's home from S1, the real `menu-work` path). Every file's SHA-256 is compared on both ends |
| Stop S6, first half | the one access entry on `rel\menu-runtime`, set by hand with `icacls` for the identity of Task 8's test; the list is read back |
| Stop S6, second half | a one-off raised task runs `lazymkv-dev menu user-start` with the runner's `job` and the plan file, as agent mode's own proof did |
| It passes when | the end record says `ok` at `finish`; `launch.txt` of the first session shows `cause=exit`; the launcher's set-up made the profile without raised rights (the work folder is the user's own, made by the runner); the map equals the earlier proof's map of that disc outside its `made` block, and `made` names libbluray 1.5.0 and the Java 8 of that machine; no program of the run is left; the work folder holds no disc tree, no session, no `kept` and no `uncleaned.txt` |
| What is measured | for every session, the runner's own seconds less the line's `seconds`; the largest goes into the notes against MR3-R17's 180; each session's `station` and `peak_mb` |
| The fetch | the run's folder is packed there and fetched, compared by size and SHA-256, before anything is removed |
| When it does not pass | the step stops, the owner is told what failed with the fetched logs, and nothing of part 2 is asked |

- [ ] **Step 1: S4, S5, S6, each asked by name; the run; the fetch.**
- [ ] **Step 2: Write the results into the notes (counts and seconds only); commit.**

### Task 17: The Windows machine, part 2: the engine and one disc

By question 3 this waits until phase 4's pull request is merged and this branch holds `main` with it (a merge of
`main` into the branch, then CI again, each push asked).

| What happens | What is done |
|---|---|
| Stop S7 | with no job going: `lazymkvctl stop`; `scripts/engine-task.ps1 -Zip` with this branch's package and its published hash; then, by hand, the launcher into the installed tree's `bin\` and the folder `menu-runtime\` beside it, with the same four files as part 1; their hashes read back; the tree's access list read (the user cannot write it) |
| The self-test, with the mode off | the settings are read as found first. Sixteen rows; the four new ones pass with `agent mode is off` and name the runtime file, the launcher and the Java 8 they found |
| The settings | `menu_agent_command` with the stand-in agent's command for each role, `menu_agent_env` empty, and `tool_paths.menu_runtime` left empty; nothing else changes |
| The self-test, with the mode on | `menu_access` fails with `missing` until the engine has started once with the mode on or a job has run; after a restart of the engine's task all sixteen pass. Both readings are recorded |
| Stop S8 | the owner puts the proof disc in; if that machine has filed it, `lazymkvctl rip-again` on the owner's word |
| It passes when | `job.log` holds `menu map: the agent run started` and `menu map: made in`; the plan file in the job folder has the new form, the launcher beside the engine, the Java home the registry gave and the work folder in the user's own folder; `icacls` shows one entry for the container's identity on the installed `menu-runtime`; the map's `made` names both versions; Decide used the map; afterwards nothing of the run is left |
| The fetch | the job folder and the run's folder, packed there and fetched, equal on both ends, before anything is removed |
| Stop S9 | the owner says what stays. Asked one by one: `lazymkvctl menu-remove` from an ordinary prompt (its lines are recorded, and that the work folder and the lock file are gone); the settings back as they were found; the proof folder of part 1 deleted; the build left installed |

- [ ] **Step 1: S7 and the two self-tests.**
- [ ] **Step 2: S8, the job, the fetch.**
- [ ] **Step 3: S9, then the results into the notes; commit.**

### Task 18: Temurin 8 on the Windows machine (RR-7)

It needs Task 16's proof folder, and can run before or after part 2. By RD-29 it is the first disc, once an entry.

| What happens | What is done |
|---|---|
| Stop S10, first | the owner installs Eclipse Temurin 8, 64-bit, with its installer's defaults, on the Windows machine; or says in words that the session may fetch the installer file the owner names from its maker's site, check it against the published SHA-256 and run it |
| A read-only look | the installation's folder: whether it is a kit or a runtime, where `release` and `jvm.dll` are, its `JAVA_VERSION`; that the machine's `PATH` now holds its `bin`; that the user cannot write that folder. A difference from Task 7's made-up tree is mended in Task 7's test and code first, and pushed (asked) |
| How it is chosen there | by question 5's rule it is the newer of the two Java 8 on that machine. After a restart of the engine's task (asked at S10) the self-test's `menu_java` row names its home and its version. With the other answer to question 5 it is named in `tool_paths.java` for this task, and the setting is put back afterwards |
| Stop S10, second | the first disc's kept files, as a disc tree in `disc\` of the user's own work folder, and its map with the stored scripts, from the private folder; hashes compared on both ends |
| The replay | `lazymkv-dev menu replay` on that map, once an entry, with the proof folder's v2 runtime file and `--launcher`, `--menu-work` and `--java-home`, the last at Temurin's home; started in the logged-on session, not raised |
| It passes when | every scripted entry of the first disc is `equal` and the last line is `REPLAY ok`, with the count of entries step 2's replay of that disc had; each line's `station` and `peak_mb` are recorded |
| When it passes | one commit names Temurin 8 as the recommended Java 8 in `agent-harness.md`, and in the README where it speaks of Java |
| When it does not | the documents keep "Java 8 (64-bit)", and the owner is told which entries differed, with the fetched logs |
| The fetch, then what stays | the replay's logs are fetched before anything is deleted; the staged files are removed on the owner's word; Temurin stays installed unless the owner says otherwise |

- [ ] **Step 1: S10, the look, the restart and the self-test's row.**
- [ ] **Step 2: The staging, the replay, the fetch.**
- [ ] **Step 3: The results into the notes; the documents' commit when it passed.**

### Task 19: The review, and the hand-over

- [ ] **Step 1: A whole-branch review** by fresh reviewers on the larger model, split by area (the runner's files;
  the engine and the platform; `lazymkvctl` and the stand-in; the documents against the code). Each finding is
  checked before it is mended; what is not mended is written into the notes with its reason.
- [ ] **Step 2: The digest and the untouched paths are checked once more** (Task 13, Step 3).
- [ ] **Step 3: The notes are completed,** with the rulings made while building (MR3-E1 onwards), each marked as
  not yet ruled on by the owner.
- [ ] **Step 4: Stop S11:** the pull request's final text is posted and it is marked ready. The merge is the
  owner's.

## What this step hands to step 4

- The release's tree gains `bin\lazymkv-menu-launch.exe` and `menu-runtime\` with `runtime.json`, written by the
  assembly in the v2 form of MR3-R2. Every list of a tree's programs and files changes there:
  `.github/workflows/release.yml`, `packaging/release/assemble.ps1`, `scripts/engine-task.ps1` and the test that
  pins it, `packaging/release/gate.sh`. Until then Task 17's two files are added by hand.
- The smoke run reads the self-test's rows `menu_runtime` and `menu_launcher`: with the mode off they pass either
  way, so it reads their `path` and their detail (MR3-R21).
- The launcher's digest key in the manifest, the gate's check, `verified`, and the launcher built in a cargo call
  of its own are unchanged from the launcher's notes.
- The four tries on a Windows machine before a release, from the launcher's known limits. MR3-R15 answers two of
  them from the caller's side (what a program leaves, and a folder that cannot be deleted); whether a folder that
  takes the owner's rights away can be deleted by taking its list back is still to be tried.
- For phase 5's installer and uninstaller: the launcher's folder must not be writable by the user (question 1);
  the uninstaller calls `lazymkvctl menu-remove` as the user, not raised; the user's lock file is outside the work
  folder.
- The README, "The release's runtime" in `step-5-engine-step.md`, and the spec's row from "installed by hand" to
  "shipped" are step 5's.
