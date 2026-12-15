# Agent mode, step 5, first pull request: starting the agent

These are the notes of the first pull request of step 5 of agent mode, branch `claude/agent-mode-start-agent`. The plan
is `docs/superpowers/plans/2026-12-15-menu-agent-mode-start-agent.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). The notes of step 4 are
`docs/menu-agent/step-4-map-builder.md` and `docs/menu-agent/step-4-session-tool.md`. The notes are written for the
owner and for whoever builds the rest of step 5. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's rulings are named SA-1 to SA-22; the rulings made while the build ran are named SB-1 onward in their
own place below. What the agent program is started with is `docs/menu-agent/agent-harness.md`; the verb, the run folder,
`run.json` and the fixed sentences are in `docs/menu-agent/menu-command.md` ("The verb `menu run`"). These notes do not
repeat them.

These notes are a first form. The first half is what the pull request holds and does not hold, the rulings and the
known limits. The three sections at the end, the proofs, are filled in by the proofs when they have been run.

## What this pull request holds

A way to start a user's own agent program for the three roles of agent mode, between the stages of the map builder,
and to make a map from what it hands in. It runs one disc, as a library function and one developer verb.

- **The agent's command line** (`lazymkv-tools::menu_agent::command`): a list, the program then its arguments, with the
  placeholders `{brief}` and `{work}`, read from JSON, checked, and filled in with a role's two full paths.
- **One role** (`role.rs`): the bind of the explorer's and the checker's command, the start of the program in its work
  folder with the bound copy's folder first on its search path, its output into two files, the wait after it, the
  checks that make a role void, the count of the role's session folders, and the answer read as a plain file,
  parsed, and copied new.
- **The reader's work folder** (`reader.rs`): the brief, the ids and two pictures an id, decoded and written new.
- **The guard's frames** (`guard.rs`): the label pictures read by lazymkv's own text recognition worker through a new
  frame form of `lazymkv-ocr`, which reads each picture twice, as its luma and as the luma turned over.
- **One disc's run** (`run.rs`): the nine stages in their order, `run.json` written whole after each, the logs copied
  and read back before the job's session folders are removed.
- **The split of the map builder's `build_all`** into its stages (`menu_build::Build`), so that a role can start
  between them. `build_all` gives what it gave.
- **The verb `lazymkv-dev menu run`** and its documents: `agent-harness.md`, `menu-command.md`, and these notes.
- **Two stand-ins** in the `fake-tools` crate: `fake-agent`, which plays a plan file as an agent program would, and
  `fake-menu-command`, which is the source file of `lazymkv-menu` built under another name so that tests of this
  crate reach the one command.
- **A CI step** that builds the worker for Windows as a release build after the tests and keeps it, with the stand-in
  agent, beside the two programs kept before (SA-22).

## What this pull request does not hold

- **The engine is not touched.** Nothing in `lazymkv-engine`, `lazymkvctl`, the settings or any job file starts the
  mode: the map reaches no job yet (SA-1). `menu_agent_command` stays a switch that nothing starts.
- **No release runtime.** The driver and the launcher are still the owner's own build; nothing in the repository builds,
  pins or ships them. The runtime file is where their answer plugs in.
- **No second start of a role.** A role that ends without an accepted answer fails the run; nothing is started twice,
  and a run that was interrupted is not taken up again (SA-5).
- **No change to the briefs, the worker's subtitle form, `lazymkv-menu`'s behaviour or `build_all`'s.**

## Rulings

None of the planner's rulings SA-1 to SA-22 has been ruled on by the owner in words; the owner's answers to the plan's
questions are the recommended ones. Each is given as it was built, and where the code differs from the ruling's first
wording the difference is said.

### The planner's rulings (SA-1 to SA-22) as built

- **SA-1 (the scope).** As written: the runner as a library and one verb. The engine's step, the setting, the worked
  example and the release's runtime are not in it. If wrong: the map reaches no job yet.
- **SA-2 (where the code lives).** As written: `lazymkv-tools::menu_agent` and `lazymkv-dev menu run`; no new package,
  and `Cargo.lock` does not change.
- **SA-3 (priority).** As written: the agent is started at normal priority.
- **SA-4 (the time stops).** As written: explorer 5,400 s and 150 sessions, checker 3,600 s, reader 900 s, disc 10,800 s,
  replays three an entry; a role's stop is the smaller of its own and what is left of the disc's. The difference: a
  role that the disc's remaining time cut ends with the role's own sentence, `ended at the time stop`, and not `the
  disc's time stop`, which only a cancel or an over-long disc found before a stage gets (see the limits).
- **SA-5 (failures).** As written: any role that ends without an accepted answer fails the run at its stage, nothing
  starts twice, an interrupted run is not taken up again. An addition: a role that `run_role` refused before the start
  fails the run with the one sentence `the role cannot be run` (SB-6).
- **SA-6 (the command line).** As written: a list, the two placeholders replaced wherever they stand in an argument,
  full paths as spelled, the explorer's command for a role without one, refusals before anything is made. The
  difference: a command folder that cannot stand as one entry of a search path is refused too (SB-9), and the refusals
  of every role's command are made in the first stage, before the run folder.
- **SA-7 (the role's output).** As written: two files in the role's folder, each up to 64 MiB, the rest read and
  dropped, `cut` in the record.
- **SA-8 (the harness).** As written for what lazymkv does: it starts the program in its work folder, puts the bound
  copy's folder first on the search path, ends the process tree at the stop on Windows, closes the state after it,
  counts the session folders, reads the answer as a plain file of bounded size and removes what it made. The
  difference from "hands it no variable of its own": lazymkv adds no variable beside `PATH` (and one on Windows), but on
  Unix the agent inherits the runner's environment, and on Windows it gets only the system's named variables, so an
  agent program that takes a key from a variable of the user's gets none there (SB-8). On Unix only the direct child
  is ended at the stop. The contract is `agent-harness.md`.
- **SA-9 (a file named like the command).** As written: on Windows `NoDefaultCurrentDirectoryInExePath=1`, and on every
  system a role whose work folder holds such an entry is void. Built stricter than the wording: the name is folded up to
  its first dot, and a work folder that is a link or cannot be listed is void too (SB-11). Whether the variable does
  what it should is shown only by a Windows test in CI.
- **SA-10 (counting sessions).** As written: after a role lazymkv lists the role's folder itself; an explorer may have at
  most its limit of folders named `eNNN`, a checker folders `v-ID-K` for the ids it was given with `K` from 1 to the
  limit, anything else makes the role void (`the session folder holds something else`, `more sessions than the
  limit`). The state's own count is recorded as `used` and decides nothing.
- **SA-11 (the wait after a role).** As written: the state is closed, which waits for a command still running; when it
  still marks a session or cannot be read, the wait is the session's seconds and 120 more, once, and nothing cuts it
  short; a state whose last fault is `process left` makes the role void. A state that cannot be closed is void as
  `the state cannot be read` (SB-10).
- **SA-12 (Play's check).** As written: lazymkv plays the map's Play script itself as `play/v-play-1`, and again as
  `v-play-2` only when the first did not run or gave no effect; no picture is kept. Two details: a map whose Play
  script cannot be read is not checked, and a session that left a process running, a cancel or the disc's time stop
  during the check stops the run.
- **SA-13 (text recognition that cannot run).** As written: a frame the worker cannot read counts as no role word found
  for its entry; a worker that is missing, refuses, is ended at its stop (600 s) or writes something else fails the run
  at the guard stage with `text recognition failed`; with no frame the worker is not started and need not exist.
- **SA-14 (both passes always).** As written: the worker's frame form writes both readings, as the luma and as the luma
  turned over, one start for both.
- **SA-15 (the record and the logs).** As written: `run.json` rewritten whole after every stage; `log.txt`, `script.txt`
  and `stdout.txt` of every session copied into the run folder before a session folder is removed, each written new
  and read back through the plain-file read and compared; a copy that fails keeps the session folders. A session
  folder or a role's folder that is not a real folder counts as a copy that could not be made.
- **SA-16 (removal).** As written: at the end of a run, also a failed one, the job's session folders under the runtime's
  root and the two copies of the command are removed; the closed state files, the work folders, the outputs and the
  map stay. The job's folder is removed only when it is a real folder whose real parent is the runtime's `run`
  folder. A removal of the session folders that fails is recorded (`sessions_removed` false); a copy of the command
  that cannot be removed is not.
- **SA-17 (the stand-ins).** As written: `fake-agent` and `fake-menu-command` in the `fake-tools` crate, which takes
  `lazymkv-tools` and `lazymkv-platform` as plain dependencies. As built: the stand-in agent's commands are counted from
  1 in its output, a command's standard output is printed before its standard error after it ends, and a plan it
  cannot read is exit 64.
- **SA-18 (the map's `made`).** As written: `by` is `agent-explorer`, `checked_by` is `agent-checker`, `date` is the
  caller's, `driver_sha256` is the runtime file's hash of its driver, `profile` is the run's, `libbluray` and `java`
  are `null`. If wrong: the map records neither version; the runtime file should name them.
- **SA-19 (the profile).** As written: the run's profile goes to every bind, to Play's check and into the map; the
  verb's flags default to region `A`, country `us` and `eng` three times.
- **SA-20 (the played-back agent in the proofs).** To be filled in by the proofs: the free proofs start the stand-in agent
  with plans made privately from a stored run.
- **SA-21 (removal in the Windows proof).** To be filled in by the proof on Windows: the code under test removes its own
  session folders after its own compared copy.
- **SA-22 (the Windows worker from CI).** As written: after its tests the Windows job builds `lazymkv-ocr` once as a
  release build (the models are restored on every system, so the build script finds them) and the step that keeps the
  Windows programs keeps the worker and the stand-in agent beside the two it kept before, for 14 days. It costs some
  minutes in every Windows run. No count that a workflow or a test pins changes.

### Rulings made during the build (SB-1 to SB-18)

Each with its cost if wrong; none has been ruled on by the owner.

- **SB-1 (a frame's path).** A frame of the guard names its picture by the path spelled from the sessions folder, not
  by its real path, because paths handed to a program are used as they are spelled.
- **SB-2 (a frame that cannot be read).** A frame on which the worker's detection fails is that frame's error line
  `not recognised` and the worker still ends with exit 0; `the models did not load` is only for the models. Cost:
  none known.
- **SB-3 (the kill after the reaping).** The second use of the kill handle after a process was reaped is the role's
  start only (`launch_recorded`'s private flag); `launch`, which plays a session, is left as it was, since on Windows
  it would turn a session's `streams_open` false. The two differ in that flag and in where the bytes go.
- **SB-4 (the helpers of `bind`).** `Made`, `failure` and `remove_made` are public in `bind.rs` so that the verb's two
  unit tests stay unedited; `bind_program` stays in the verb. Cost: three items that are public only for a test.
- **SB-5 (derived traits).** `Stopped`, `Recorded`, `RoleReport`, `WorkerEnd` and `GuardEnd` derive what the tests
  compare or print. `GuardEnd` derives `Debug` although its lines carry recognised text; nothing prints it.
- **SB-6 (a refusal of `run_role`).** `run_role` makes a bind's refusal an I/O error with the refusal's sentence as its
  text, which keeps its signature; a caller cannot match the sentence by type, and the run reports `the role cannot be
  run` without the text, because a system error's words are not a fixed sentence. A diagnosis needs the run again.
- **SB-7 (a test's reach into the state).** The test that the binds use the briefs' numbers reads the cap and the
  seconds from the state file's JSON; the state's view is not widened for it.
- **SB-8 (the variables on Unix).** On Unix a spawn that is not bare inherits the runner's whole environment, and the
  platform's `Spawn` has no way to remove a variable (the platform crate is not widened). So a variable of the runner
  that starts with `LAZYMKV_` reaches the agent on Unix; lazymkv adds none. The test says so: on Unix it asserts that
  every such name the agent sees is one the test's own process has, on Windows that there is none. The engine's
  pull request settles what the agent should be given.
- **SB-9 (the command folder on the search path).** `the command folder cannot be put on the search path` is refused,
  since without it the bare name would silently not mean the bound copy: a run folder whose path holds the list's
  separator, is not plain text or is not a full path cannot be used.
- **SB-10 (a state that cannot be closed).** A state that cannot be closed or read after the role makes the role void,
  as `the state cannot be read`: the safer end for the rule that no build stage starts while a process may run.
- **SB-11 (the work folder's check).** The name is folded up to its first dot, so `lazymkv-menu.x.y` voids a role too;
  a work folder that is a link or cannot be listed is void with the same sentence. Stricter than the plan.
- **SB-12 (a refused `fill` after the bind).** A `fill` refusal after the bind leaves what the bind made, with the state
  closed. A run checks every command before any role, so a run never reaches it: a leftover folder in a path nobody
  takes.
- **SB-13 (the role's folder is a full path).** `run_role` refuses a folder that is not a full path
  (`the role's folder is not a full path`), and `agent_env` never gives a relative entry, because a relative command
  folder on the search path would be looked up from a folder the agent writes.
- **SB-14 (the reader's and the guard's folders).** `prepare_reader` refuses an id that cannot be a plain file name and
  a repeated id before anything is made, and removes its work folder whole on a failure; `read_guard` makes its folder
  new and, with no frame, makes nothing. A hidden variant takes the worker's time cap so that a hang can be tested
  without waiting ten minutes.
- **SB-15 (an error from a role).** An error from `run_role` fails the run at that stage with `the role cannot be run`;
  the error's own text is neither recorded nor printed.
- **SB-16 (the run folder).** Stage `prepare` refuses a run folder that is not a full path (`the run folder is not a
  full path`); the verb makes its paths full the way the other verbs do. It also refuses a date that is not
  `YYYY-MM-DD`.
- **SB-17 (how a run ends).** A run that ends well early returns its own stage, so the last line is `RUN ok stage=select
  reason=no-role-choice` and not `finish`; `roles` in `run.json` is keyed by the role word; a hidden `run_disc_with`
  takes a clock so that the disc's time stop can be tested; a guard error after the list was written is `text
  recognition failed`; the stand-in runtime was not changed.
- **SB-18 (the verb).** The date is today's in UTC, from the system clock through the library's existing civil-date
  function (no new crate). The last line's reason is the run's with every space made a dash and nothing else changed.
  `--agent` is read as a plain file of at most 64 KiB; a file that cannot be read or is not of the form is a failed run
  at stage `prepare` (exit 1, last line `RUN failed stage=prepare reason=the-agent-file-cannot-be-read` or
  `reason=the-agent-command-is-not-of-its-form`), not a usage fault, and nothing is made. The verb prints only what
  `run_disc` gives it and its last line: no path of the agent's, no text of the agent file. A default worker beside the
  running program need not exist.

## Known limits

- **On Unix a program the agent started and left running is not ended** by lazymkv; only the direct child is. On Windows
  the tree is ended with its Job Object.
- **On Windows an agent program that takes its key from a variable of the user's does not get it;** on Unix the agent
  inherits the runner's environment, a `LAZYMKV_` variable included (SB-8). The engine's pull request settles it.
- **The harness is the user's.** lazymkv cannot make the agent program refuse other commands or other folders
  (`agent-harness.md`); a map is protected only by part 10's checks on it.
- **A wait of up to seven minutes after a role ended in the middle of a session** may run past the disc's time stop by as
  much; a `process left` fault that a later fault overwrote is not seen (the state keeps only the last).
- **A role's session folders are counted by lazymkv; an agent that can also delete folders below the runtime's root is
  not caught.**
- **Text recognition on a broken worker** costs every map with a role choice: the run fails at the guard stage.
- **Some tens of MiB a job are kept** in the run folder (the log copies); the second pull request decides how long a job
  keeps them. A failed run's pictures are gone with its session folders; its logs are not.
- **The map records neither the library's nor Java's version** (SA-18).
- **Minor points known now (the final review decides which are fixed before the pull request is ready):**
  - A `launch_recorded` that fails after the spawn is reported as `not started`.
  - An agent that makes `answer.json` in the role's own folder (outside its work folder) turns the role into an error,
    `the role cannot be run`, not a void role.
  - `e000` is accepted as an explorer's session name, and counts.
  - On Unix the test that the agent gets no variable proves only that lazymkv added none.
  - An id that is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, in any letters)
    passes the reader's id check, and a picture of that name opens the device: the call succeeds with a picture missing.
    A fix is planned.
  - There is no test of the guard's `cancelled`.
  - Links inside the run folder are followed: the folder for the log copies is made with `create_dir_all`, so a planted
    link would take the copies outside the run folder while `logs_kept` reads true, and a copy of the command is removed
    without checking that its folders are real. A fix is planned.
  - The check of a builder sentence accepts a capitalised word in any slot of a template (`no choice with id Zebra`
    passes). A fix is planned: allow the error-kind word only in its own template.
  - A role cut by the disc's remaining time fails the run with the role's own sentence, and no test holds that cap.
    A fix is planned.
  - When the cancel or the disc's time ends Play's check, the session's `left` is not looked at and the last stage then
    removes the session folders; they should be kept, and the record say so, when a process was left. A fix is planned.
  - The builder's fixed sentences are a list kept by hand (a sentence not on it is `the build failed`, which fails
    safe); nothing yet feeds the real failures through it.
  - The guard's failure sentence is guessed from whether its list file exists; `prepare` reads the program with
    `fs::metadata`, so a link to a plain file passes; there is no test of `v-play-2`, of a kept or replaced build reason
    end to end, or of a write failure at the last stage.
- **What only CI shows (Windows).** The code behind `cfg(windows)` cannot be compiled on the Mac, so CI compiles it first.
  CI must show these Windows tests compile and pass: `the_time_stop_ends_the_agents_children_too`,
  `cmd_does_not_take_a_planted_file_for_the_command`,
  `the_agents_search_path_starts_with_the_command_folder_and_holds_no_relative_entry`,
  `the_agent_gets_no_variable_of_lazymkvs_own` (no `LAZYMKV_` name at all), and the whole of `menu_agent_run`, with the
  three tests of the verb. The first of them shows whether the Job Object ends a helper the agent started, the third
  and fourth whether the search path and the environment are what `agent-harness.md` says.

## The free proofs on the Mac

To be filled in by the free proofs.

## The paid run

To be filled in by the paid run.

## The proof on Windows

To be filled in by the proof on Windows.
