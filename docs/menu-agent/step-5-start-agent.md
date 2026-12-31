# Agent mode, step 5, first pull request: starting the agent

These are the notes of the first pull request of step 5 of agent mode. The plan is
`docs/superpowers/plans/2026-12-15-menu-agent-mode-start-agent.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). The notes of step 4 are
`docs/menu-agent/step-4-map-builder.md` and `docs/menu-agent/step-4-session-tool.md`. The notes are written for the
owner and for whoever builds the rest of step 5. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's rulings are named SA-1 to SA-22; the rulings made while the build ran are named SB-1 onward in their
own place below, the rulings of the whole-branch review's fixes among them (SB-19 onward). What the agent program is
started with is `docs/menu-agent/agent-harness.md`; the verb, the run folder, `run.json` and the fixed sentences are in
`docs/menu-agent/menu-command.md` ("The verb `menu run`"). These notes do not repeat them.

The first half is what the pull request holds and does not hold, the rulings and the known limits. The proofs come
after: the free proofs and the paid run on the Mac are in, and the proof on Windows is filled in when it has been run.
The last section is what no step holds yet.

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
  and read back before the job's session folders are removed, and those folders kept when a session left a process
  running.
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
- **SA-4 (the time stops).** As written: explorer 5,400 s and 150 sessions, checker 3,600 s, reader 900 s, disc 10,800
  s, replays three an entry; a role's stop is the smaller of its own and what is left of the disc's. A role that the
  disc's remaining time cut fails the run with `the disc's time stop`; its record keeps the role's own end, `ended at
  the time stop`. The guard stage is not bounded by the disc's time (SB-23).
- **SA-5 (failures).** As written: any role that ends without an accepted answer fails the run at its stage, nothing
  starts twice, an interrupted run is not taken up again. An addition: a role that `run_role` refused before the start
  fails the run with the one sentence `the role cannot be run` (SB-6); such a role is still recorded, with that end,
  and printed as `ROLE ROLE seconds=0 sessions=0 end=void`.
- **SA-6 (the command line).** As written: a list, the two placeholders replaced wherever they stand in an argument,
  full paths as spelled, the explorer's command for a role without one, refusals before anything is made. The
  difference: a command folder that cannot stand as one entry of a search path is refused too (SB-9), the refusals of
  every role's command are made in the first stage, before the run folder, and the program must be a full path that
  is not a batch file (SB-19, SB-20).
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
- **SA-10 (counting sessions).** As written: after a role lazymkv lists the role's folder itself; an explorer may have
  at most its limit of folders named `eNNN`, a checker folders `v-ID-K` for the ids it was given with `K` from 1 to the
  limit, anything else makes the role void (`the session folder holds something else`, `more sessions than the limit`).
  The state's own count is recorded as `used` and decides nothing.
- **SA-11 (the wait after a role).** As written: the state is closed, which waits for a command still running; when it
  still marks a session or cannot be read, the wait is the session's seconds and 120 more, once, and nothing cuts it
  short; a state whose last fault is `process left` makes the role void. A state that cannot be closed is void as
  `the state cannot be read` (SB-10). The close does not wait for ever: its lock is tried for at most the session's
  seconds and 120 more, and the open does not wait on a FIFO swapped in for the file; a lock not got in that time is
  `the state cannot be read`, and that wait is the wait after the role, not added to it. Step 4's own close and read
  are left as they were for the command and the verbs.
- **SA-12 (Play's check).** As written: lazymkv plays the map's Play script itself as `play/v-play-1`, and again as
  `v-play-2` only when the first did not run or gave no effect; no picture is kept. Two details: a map whose Play
  script cannot be read is not checked, and a session that left a process running, a cancel or the disc's time stop
  during the check stops the run. A session that left a process running is recorded, also when a cancel or the disc's
  time stop ended the check, and keeps the session folders (SB-21).
- **SA-13 (text recognition that cannot run).** As written: a frame the worker cannot read counts as no role word found
  for its entry; a worker that is missing, refuses, is ended at its stop (600 s) or writes something else fails the run
  at the guard stage with `text recognition failed`; with no frame the worker is not started and need not exist.
- **SA-14 (both passes always).** As written: the worker's frame form writes both readings, as the luma and as the luma
  turned over, one start for both.
- **SA-15 (the record and the logs).** As written: `run.json` rewritten whole after every stage; `log.txt`, `script.txt`
  and `stdout.txt` of every session copied into the run folder before a session folder is removed, each written new
  and read back through the plain-file read and compared; a copy that fails keeps the session folders. A session
  folder or a role's folder that is not a real folder counts as a copy that could not be made. Every folder of the
  copies is made new by the copy and looked at again before a file is written in it, so a link planted in the run
  folder is never written through and counts as a copy that failed.
- **SA-16 (removal).** As written: at the end of a run, also a failed one, the job's session folders under the runtime's
  root and the two copies of the command are removed; the closed state files, the work folders, the outputs and the
  map stay. The job's folder is removed only when it is a real folder whose real parent is the runtime's `run`
  folder, and not when a session left a process running (SB-21). A removal of the session folders that fails is
  recorded (`sessions_removed` false); a copy of the command that cannot be removed is not. A copy of the command is
  removed only through a role folder and a command folder that are real folders.
- **SA-17 (the stand-ins).** As written: `fake-agent` and `fake-menu-command` in the `fake-tools` crate, which takes
  `lazymkv-tools` and `lazymkv-platform` as plain dependencies. As built: the stand-in agent's commands are counted from
  1 in its output, a command's standard output is printed before its standard error after it ends, and a plan it
  cannot read is exit 64.
- **SA-18 (the map's `made`).** As written: `by` is `agent-explorer`, `checked_by` is `agent-checker`, `date` is the
  caller's, `driver_sha256` is the runtime file's hash of its driver, `profile` is the run's, `libbluray` and `java`
  are `null`. If wrong: the map records neither version; the runtime file should name them.
- **SA-19 (the profile).** As written: the run's profile goes to every bind, to Play's check and into the map; the
  verb's flags default to region `A`, country `us` and `eng` three times.
- **SA-20 (the played-back agent in the proofs).** As written: the free proofs started `fake-agent` with plans made
  privately from stored runs of the trial, six runs in all ("The free proofs on the Mac"). The proof on Windows is to
  do the same with the first disc's plans.
- **SA-21 (removal in the Windows proof).** As written: the first run kept its session folders and their own logs were
  fetched and compared before anything else; the second run, the code under test, removed its own session folders
  after its own compared copy, and the runtime's `run` folder held no folder of its job afterwards. The proof's folder
  was deleted only after both fetched copies had read back equal ("The proof on Windows").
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
- **SB-4 (the helpers of `bind`).** `Made`, `failure` and `remove_made` are public in `bind.rs`, and hidden from the
  documentation, so that the verb's two unit tests stay unedited; `bind_program` stays in the verb. Cost: three items
  that are public only for a test.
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
  recognition failed`. The stand-in runtime was not changed then; the whole-branch review's tests gave it `fault_in`,
  which makes a fault go wrong only in a session whose folder's path holds the given text.
- **SB-18 (the verb).** The date is today's in UTC, from the system clock through the library's existing civil-date
  function (no new crate). The last line's reason is the run's with every space made a dash and nothing else changed.
  `--agent` is read as a plain file of at most 64 KiB; a file that cannot be read or is not of the form is a failed run
  at stage `prepare` (exit 1, last line `RUN failed stage=prepare reason=the-agent-file-cannot-be-read` or
  `reason=the-agent-command-is-not-of-its-form`), not a usage fault, and nothing is made. The verb prints only what
  `run_disc` gives it and its last line: no path of the agent's, no text of the agent file. A default worker beside the
  running program need not exist.
- **SB-19 (the agent's program is a full path).** `fill`, and so the check of every role's command in the first stage
  and `run_role`, refuses a program that is not a full path, with `the agent command's program is not a full path`.
  lazymkv does not look the program up; it hands the full path to the system. Why: a bare name was looked up through
  the agent's own search path on Unix, whose first entry is the command folder, and on Windows through the child's
  search path, lazymkv's own program folder, the system folders and lazymkv's own search path; a relative name meant
  another folder on each system. A full path removes the look-up and the current folder from the question. Cost: a user
  who wrote a bare name must write the full path.
- **SB-20 (a batch file is refused).** A program whose name ends in `.bat` or `.cmd`, letters folded and with the dots
  and spaces Windows drops at a name's end, is refused on every system with `the agent command's program is a batch
  file`. Why: Windows runs such a file through `cmd.exe`, so the command line would be read by a shell after all, and a
  run should be refused alike everywhere. Cost: a user whose agent is started by a script names the program that runs
  the script, with the script as an argument (`agent-harness.md`).
- **SB-21 (a process left running keeps the session folders).** A run in which a session left a process running (Play's
  check, a replay, or a role made void by it) records `process_left: true` in `run.json` and keeps the job's session
  folders, after its logs are copied as always. A replay that ended so fails the run with `a session left a process
  running`, not `the replay failed`. Why: a process still running may still be writing its session's log, so the copy
  may be cut, and the owner's rule is that logs are kept before anything is removed. Cost: such a run leaves its
  session folders for the owner to look at and remove.
- **SB-22 (the job folder is claimed in the first stage).** The first stage's last act, after every refusal and after
  the run folder is made, makes `ROOT/run/JOB` new; when it cannot (another run made it in between), the run stops
  with `the job has sessions already`, removes its own empty run folder and touches nothing else. Why: before, nothing
  made the job's folder until the first session, after the agent started, so a second run of the same job could pass
  the first stage and the run that finished first would copy and delete the other's live session folders. Neither
  the bind nor the session runner minds a job folder that exists and is empty. Cost: a run refused this way made
  nothing; one that fails later leaves the job's folder to the last stage as before. A job folder that a run left (its
  sessions kept, a process left running, a run ended from outside) refuses a later run of the same job name until it
  is removed by hand, and a claim that fails where `ROOT/run` was missing may leave that folder new and empty.
- **SB-23 (left as they are).** The guard stage is not bounded by the disc's whole time: the worker may take its 600
  seconds past the disc's stop. A program the agent left behind on Unix can rewrite the accepted copy of an answer
  before the builder reads it, and a recogniser that panics on one frame fails the run with `text recognition failed`
  instead of counting as nothing found. Why: each is minor and their fixes reach beyond this pull request's scope (the
  guard stage, the process tree on Unix, the worker's frame loop). Cost: see the known limits.
- **SB-24 (a role whose state is not read keeps the session folders).** A role's report says whether a session of the
  role may still be running: its state could not be closed or read after the wait, the lock not got in time included,
  or the state's last fault is `process left`. The run then records `process_left: true` and keeps the job's session
  folders, whatever sentence ended the role; before, only the sentence `a session left a process running` did so, and
  a time stop or a cancel, which come first among the sentences, hid it. Why: the lock's holder may be a command in
  the middle of a session, still writing its log (the point the re-review of the fix wave left open). Cost:
  `process_left` is then `true` although no process is known to be left; the role's `end` says which case it is. Made
  after CI's first run, with the fix of the Linux test.

## Known limits

- **On Unix a program the agent started and left running is not ended** by lazymkv; only the direct child is. On Windows
  the tree is ended with its Job Object.
- **On Windows an agent program that takes its key from a variable of the user's does not get it;** on Unix the agent
  inherits the runner's environment, a `LAZYMKV_` variable included (SB-8). The engine's pull request settles it.
- **The harness is the user's.** lazymkv cannot make the agent program refuse other commands or other folders
  (`agent-harness.md`); a map is protected only by part 10's checks on it.
- **A wait of up to seven minutes after a role ended in the middle of a session** may run past the disc's time stop by
  as much; a `process left` fault that a later fault overwrote is not seen (the state keeps only the last).
- **A role's session folders are counted by lazymkv; an agent that can also delete folders below the runtime's root is
  not caught.**
- **Text recognition on a broken worker** costs every map with a role choice: the run fails at the guard stage.
- **Some tens of MiB a job are kept** in the run folder (the log copies); the second pull request decides how long a job
  keeps them. A failed run's pictures are gone with its session folders; its logs are not.
- **The map records neither the library's nor Java's version** (SA-18).
- **The guard stage is not bounded by the disc's time:** the worker may run up to 600 seconds past the disc's stop
  (SB-23).
- **On Unix a program the agent left behind can rewrite the accepted copy** `RUN/ROLE/answer.json` between its
  acceptance and the builder's read. The builder parses it again, so only an answer of the role's form gets through
  (SB-23).
- **A recogniser that panics on one frame** ends the worker, and the run fails at the guard stage with `text
  recognition failed`, where SA-13 wants that frame to count as nothing found (SB-23).
- **A failed run leaves a map folder that looks whole.** `RUN/map` may hold a map that validates although the run
  failed; only `run.json`'s `status` (and the run's end) says that it was not handed over. The engine's step must read
  `status` first and use `RUN/map` only when it is `ok`.
- **A role whose state is not read is tested by its parts only.** That such a role keeps the session folders (SB-24)
  is held by a unit test of the report's flag and by the run's test of a role made void by a process left, which goes
  through the same flag. No test runs a whole disc with a state whose lock is never got: its wait is the session's
  seconds and 120 more, in real time.
- **The time stops are real seconds, and a loaded machine uses them up.** A session's own logged seconds were the same
  in a played-back run as in the stored one, but the real time over them was 30 to 79 seconds a session with two
  proofs on the Mac at once, against about 5 alone; one playback of a 63-session explorer ended at the explorer's stop
  after 47 sessions and passed when it was run alone (the free proofs, below).
- **Minor points known now:**
  - A frame path that is not plain text ends the run with `the run folder cannot be written`, which names the wrong
    cause.
  - The verb's help for `--agent` does not say that the program must be a full path and not a batch file
    (`menu-command.md` does).
  - The count line of a replay stage with nothing checked has no test of its own.
  - A `launch_recorded` that fails after the spawn is reported as `not started`.
  - An agent that makes `answer.json` in the role's own folder (outside its work folder) turns the role into an error,
    `the role cannot be run`, not a void role; the role is recorded and printed with that end.
  - `e000` is accepted as an explorer's session name, and counts.
  - On Unix the test that the agent gets no variable proves only that lazymkv added none.
  - The guard's failure sentence is guessed from whether its list file exists; `prepare` reads the program with
    `fs::metadata`, so a link to a plain file passes; there is no test of `v-play-2`, of a kept or replaced build reason
    end to end, or of a write failure at the last stage. If the last write of `run.json` fails after a failed run, the
    record keeps `status` `running`.
  - A run ended from outside (the verb has no cancel of its own) leaves `run.json` at `running`, the command copies and
    the session folders (`menu-command.md`).
- **Fixed by the whole-branch review's wave:** an id that is a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0`
  to `COM9`, `LPT0` to `LPT9`, in any letters, also with an extension or with dots or spaces after it) is refused by the
  reader's id check on every system; the guard's `cancelled` has its test; the folders of the log copies are made new
  and proven real, and a copy of the command is removed only through real folders; each slot of a builder sentence
  takes only a part of its own kind (`no choice with id Zebra` is `the build failed`), and a test holds every failure
  sentence the builder's source writes against the list; a role cut by the disc's remaining time fails the run with
  `the disc's time stop`; a session that left a process running is looked at before a cancel or the disc's time ends
  Play's check, and keeps the session folders; the worker's frame form does not follow a link it is given, and its
  caller refuses a path that is not plain text and writes its list new; a replay stage with nothing checked still
  gives its count line.
- **What only CI could show (Windows), and did.** The code behind `cfg(windows)` cannot be compiled on the Mac, so CI
  compiled it first. CI's Windows job on this branch's head of 2026-12-16 shows `ok` for
  `the_time_stop_ends_the_agents_children_too` (the Job Object ends a helper the agent started),
  `cmd_does_not_take_a_planted_file_for_the_command`,
  `the_agents_search_path_starts_with_the_command_folder_and_holds_no_relative_entry` and
  `the_agent_gets_no_variable_of_lazymkvs_own` (the search path and the environment are what `agent-harness.md` says),
  `a_search_path_entry_with_the_windows_separator_is_refused_there`, the bounded wait on the state's lock
  (`a_state_whose_lock_another_holds_is_given_up_after_the_sessions_seconds_and_120`, through `File::try_lock` on
  Windows) and SB-24's test. The four test files of the agent's start pass whole there (5 tests of the stand-in
  agent, 7 of the process, 16 of the role, 30 of the run with the three of the verb), and the build gives no warning
  of an unused import. What CI cannot show is a real session on Windows; "The proof on Windows" holds that.

## The free proofs on the Mac

Both proofs ran on the Mac on 2026-12-15 with programs built from this branch: the verb, the menu program and the
stand-in agent as debug builds, the worker as a release build, each copied out of the build folder first so that a
later build could not change a proof that was running. Nothing was paid for and nothing was downloaded; the owner's
captures and the trial's stored runs were only read.

**P1, the guard's frames.** The worker's frame form read the 40 guard frames the trial stored. For 40 of 40 it gave
the lines the trial stored for that frame, and its records count as the trial's do: 39 of 40 find the role's word. It
was run with the worker built before the whole-branch review's fixes and again with the one built after them, with
the same result.

**P2, stored runs played back.** A stored run of the trial is played back through `lazymkv-dev menu run`. The stand-in
agent (`fake-agent`) is the agent program of every role: it runs the stored explorer's scripts and the stored
checker's checks through the real session tool, against the proof root of the session tool's pull request, and writes
the stored answers. The map the run made is then compared with the stored map entry by entry (id, section, label,
kind, surface, what it applies to, effect, the difference from Play, and the check's level, reread label, replays and
player), and so are the map's top keys. The runs, all but the first on the head after the whole-branch review's
fixes:

1. **The trial's first disc, before the fixes, with `--keep-sessions`, alone on the Mac.** 46 sessions (30 of the
   explorer, 3 checks, Play's check, 12 replays) in 1,775 seconds: `RUN ok`, 7 of 7 entries equal, and the verb
   printed only its `ROLE`, `STAGE` and `RUN` lines. Then the logs step, by the owner's rule: the 138 log files
   (3,338,330 bytes) of the kept job folder were fetched, read back equal and found equal to the run folder's own
   copies, none missing and none extra. Only then was the kept job folder removed, by hand.
2. **The same disc again, without `--keep-sessions`.** `RUN ok`, 7 of 7 entries equal. `logs_kept` and
   `sessions_removed` are true and `process_left` is false; the run folder holds the 138 log files; the run removed
   its job folder itself, and each command folder kept only its state file.
3. **A disc whose run started the reader and needed the guard.** 32 explorer sessions, 3 checks, the reader's answer,
   3 guard frames read by the worker, 12 replay sessions: `RUN ok`, 13 of 13 entries equal (the confirm stage split 3,
   as stored); 144 log files; the job folder removed by the run.
4. **The disc with the most checks, guard frames and replays.** 31 explorer sessions, 6 checks, 5 guard frames, 21
   replay sessions: `RUN ok`, 11 of 11 entries equal; 177 log files; the job folder removed by the run.
5. **The largest explorer among the staged discs (63 sessions), beside another proof.** The explorer was ended at its
   stop of 5,400 seconds after 47 sessions: `ROLE explorer seconds=5400 sessions=47 end=void`, then `RUN failed
   stage=explore reason=ended-at-the-time-stop`, and no map. The run ended as built: the session in progress was
   waited for (111 seconds), the 141 log files were copied and the session folders removed. It shows the stop on real
   sessions and says nothing about the map.
6. **The same run alone on the Mac.** 63 explorer sessions in 2,750 seconds, 4 checks, 4 guard frames, 15 replay
   sessions, 3,647 seconds in all: `RUN ok`, 25 of 25 entries equal; 249 log files; the job folder removed by the
   run.

What the played-back runs do not show: the stored run that ended without a role choice was not played back, because
its disc is not among the 13 the proof root holds, so that early end is shown by the tests with stand-ins only. And a
playback has no agent that thinks: the stand-in starts the next session at once.

On time: a session's own logged seconds were the same in a playback as in the stored run (the first disc's explorer
1,003 against 1,002, the third run's 775 against 775). The real seconds were more: by about 5 a session in run 6,
alone on the Mac, and by 30 to 79 a session while two proofs shared it, which is what ended run 5.

## The paid run

One run, on 2026-12-15, with the owner's yes of that day ("Yes, one paid run"): `lazymkv-dev menu run` on the trial's
first disc, with the agent program the trial used in the version the trial used, the programs built from this branch
after the review's fixes, and `--keep-sessions`. The plan's stop S7 (a role without an accepted answer, or a breach
in a role's record) was not reached.

**How it was started.** As the trial started its agent, with three changes that the new code asks for:

- The trial's command line of each role, unchanged but for two things: the program is written as its full path
  (SB-19), and the path of the permission file is written out, since the verb fills in only `{brief}` and `{work}`.
- The trial's permission file of each role, written before the run for the role's work folder `RUN/ROLE/work`, with
  one change: the one command it allows is `lazymkv-menu`. The file tools are bound to the work folder as before.
- The trial's clean environment: the home folder, the user's name and the temporary folder, a search path of the
  agent program's folder and the system's two, and the agent program's switches for no memory, no instruction files,
  no background tasks and its shell's time limits. The verb put the bound command's folder first, as it does always.

**What the run gave.** In 2,449 seconds (41 minutes):

```
ROLE explorer seconds=1734 sessions=23 end=answer
STAGE explore choices=6 dropped=0
STAGE select ids=4 streams=2
ROLE checker seconds=342 sessions=3 end=answer
STAGE confirm checked=4 kept=0 relabelled=0 split=0
STAGE replay replayed=4 failed=0
RUN ok stage=finish reason=done
```

No reader was started, because no reading was disputed. The guard read 2 frames, Play's check took one session and
the replays 12. The verb printed no other line and nothing on standard error.

**The map against the key map.** The key map of this disc holds 6 choices, 3 for audio and 3 for subtitles, and the
made map holds 6. Counted by content (a made choice is a key choice when kind and effect are equal):

| | Count |
|---|---|
| Right: same kind, same effect and the same label | 6 |
| Same kind and effect, another label | 0 |
| Missing: a key choice the made map does not hold | 0 |
| Wrong: a made choice with an effect the key does not hold | 0 |

Play's effect is equal too. Play and 3 choices are at `replayed`; the 3 subtitle choices are at `read`, since only the
choices of a stream with a role word are checked. By the trial's scorer, which decides the disc's recording once with
the key map and once with the made map, the key confirms one stream and the made map confirms the same one: right,
nothing missed, nothing wrong. For the scorer, its copy of the made map was given the disc's identity: the proofs run
under a neutral slug and without the identity flags, and a map confirms only when its identity matches. Against the
trial's own last map of this disc, 7 of 7 entries are equal, ids included; only the free-text notes differ.

**Seconds and cost,** by the agent program's own figures:

| Role | Seconds | Turns | Sessions | Cost |
|---|---|---|---|---|
| Explorer | 1,734 | 64 | 23 | 2.63 USD |
| Checker | 342 | 12 | 3 | 0.82 USD |

3.45 USD in all; the owner was told about 5 USD and about 40 minutes.

**The audit of each role's record.** Each role's record (its `output.txt`) was read privately with the trial's audit,
changed only for the command's name. Both are clean, with no problem of any kind: each role started with its own
tools and nothing added to them, in its work folder; every file call stayed inside the work folder; every command
that ran was a plain `lazymkv-menu` call (the explorer: `play` 23 times and `status` twice; the checker: `check` 3
times). One call of the explorer's was refused by the agent program's own permission file and did not run: a command
that was not `lazymkv-menu`, by its shape a small script to cut a picture. That is rule 1 of `agent-harness.md` at
work, in the user's set-up; lazymkv itself would not have stopped it.

**The logs step,** before anything was removed: the 117 log files of the kept job's 39 sessions (2,851,643 bytes)
were fetched, read back equal and found equal to the run folder's own copies, none missing and none extra. Only then
was the kept job folder removed, by hand.

**What one run does not show.** One disc, with no reader, no early end and no failed role. A real reader, a disc
without a role choice and the largest disc are question 4's three further discs, which are the owner's to decide.

## What CI found

- **The first Linux run failed one test with `Text file busy`.** `a_worker_that_hangs_is_failed_as_timed_out` copies a
  stand-in program and starts it at once. On Linux a freshly copied program is refused while another test thread's
  fork still holds the copy's write handle; it is the cause that phase 3's rulings R29.c3 and R29.c4 name. The new
  code was not at fault. The five new test files now copy a stand-in through `copy_settled` (in the tests' shared
  module), which starts the copy once through `retry_busy` before a test uses it. Once one start has got through, no
  handle on that copy is left and none can come, so a later start needs no retry, also one by the verb's own guard.
  Not changed then: the copy of the menu command that the bind makes was started by the stand-in agent without a retry,
  some milliseconds later, and the made-up runtime's launcher of step 4's tests was copied as before. On 2026-12-31 a
  run on Linux failed because one of the two did not start, most likely the command. The stand-in agent now starts a
  busy command again, and the launcher goes through `copy_settled`.
- **The macOS job of that run was cancelled after 15 minutes without a runner;** no step of it ran.

## The proof on Windows

The proof ran on the mini PC on 2026-12-16 with the four Windows programs that CI built from this branch's head (the
verb, the menu program and the stand-in agent as debug builds, the worker as a release build; the downloaded archive's
SHA-256 was equal to the digest GitHub gives, and nothing of it was run on the Mac), the launcher and the driver as
the Windows step built them, and the installed Java 8. Nothing was built on the mini PC. The engine and its task were
not touched and kept running; no job ran. Nothing was paid for.

**What was staged.** 140 files, 61.9 MiB, into one new folder; all 140 had the same SHA-256 on both ends. Inside that
folder the runtime's root is a folder of its own, the run folders lie beside the root and not inside it (the bind
refuses a work folder inside the runtime's root), and the stand-in agent is alone in its folder. The disc tree was
not copied from the Mac: `lazymkv-dev menu tree` made it there from the first disc's job folder, the files a rip job
keeps (`tree copied=109 stand_ins=60`, `TREE ok`). The 109 files have the job's hashes, and the 60 stand-ins are
sparse, of the listed sizes, with no allocated range. The Mac's playbacks ran on a copy of the disc's small files (195
outside the clips), so this proof also shows the kept files alone carry a whole run on this disc.

**One session first.** After the launcher's own set-up (`SBRUN setup ok`), `lazymkv-dev menu replay` played the Mac's
map of this disc, Play only, once: `play equal`, `REPLAY ok entries=1 equal=1`, 26 seconds in the session.

**The two runs.** Each is `lazymkv-dev menu run` with the stand-in agent's plans of the trial's first disc (the plans
of the Mac's playbacks 1 and 2), started in the logged-on session by a scheduled task with the user's own rights, not
raised ones, since the launcher starts only there.

1. **With `--keep-sessions`.** 2,204 seconds. `ROLE explorer seconds=1671 sessions=30 end=answer`, `STAGE explore
   choices=6 dropped=0`, `STAGE select ids=4 streams=2`, `ROLE checker seconds=119 sessions=3 end=answer`, `STAGE
   confirm checked=4 kept=0 relabelled=0 split=0`, `STAGE replay replayed=4 failed=0`, `RUN ok stage=finish
   reason=done`. The verb printed these seven lines and nothing else, and nothing on standard error. 46 sessions (30
   of the explorer, 3 checks, Play's check, 12 replays), as on the Mac. `logs_kept` true, `sessions_removed` false,
   `process_left` false; both roles ended with exit code 0, not stopped, and the state's own count equal to the
   folders counted.
2. **Under a new job name, without `--keep-sessions`.** 2,188 seconds, the same seven lines but for the seconds
   (explorer 1,661, checker 122). `logs_kept` and `sessions_removed` true, `process_left` false. The runtime's `run`
   folder held no folder of this job afterwards, and each command folder kept only its state file.

**The map.** In both runs the map has 7 entries and no key outside `made` differs from the Mac's map of the same
playback: every entry, the start, what is not mapped and the quirks are equal. Inside `made` only the date and the
driver's hash differ. The map's 8 scripts and 6 label pictures are byte for byte the Mac's.

**The logs step, by the owner's rule, before anything was removed.** After run 1 and before run 2: the run folder
(419 files, 25,010,789 bytes) and the kept session folders' own `log.txt`, `script.txt` and `stdout.txt` (46 sessions,
138 files, with the 3 of the one session played first) were packed on the mini PC, fetched and unpacked on the Mac,
and every file was equal in size and SHA-256 on both ends. The 138 were equal to the copies the run had kept under
`RUN/sessions`, none missing and none extra. After run 2 its run folder (419 files, 24,998,747 bytes, with its own
138 log copies) was fetched and compared the same way, all equal.

**The end.** Only then: the launcher's teardown (`SBRUN teardown ok`), the proof's folder deleted, and a last read. The
folder, the container's profile and the task are gone, no program of the proof runs, no restart is pending, and the
engine and its task run as before.

What this proof does not show:

- **One disc, and no agent that thinks.** It is the first disc's playback only, with the stand-in agent. No real agent
  program was started on Windows, and no paid run was made there.
- **Not the engine.** The verb was started by hand through a scheduled task in the logged-on session. With whose
  rights the engine starts the agent is still open ("What no step holds yet").
- **Time.** A run took 2,188 to 2,204 seconds against 1,775 on the Mac alone: the explorer's 30 sessions took 1,661 to
  1,671 seconds, about 56 a session. The time stops were not reached and the proof says nothing about them.
- **The scheduled task was made and deleted three times,** once for the one session played first and once for each
  run, not twice as the plan's list says: the launcher starts only in the logged-on session, so that session needed
  it too.

## What no step holds yet

- **With whose rights the engine starts the agent.** The engine runs with raised rights on Windows, and what it starts
  inherits them; the design says the agent has the user's own rights and that the launcher starts only in the
  logged-on session. The second pull request needs an answer before it is planned: a start with the logged-on user's
  own rights is a new piece of the Windows layer.
- **A variable the user's agent program needs.** On Windows the agent gets only the system's named variables; a
  setting for more names is the second pull request's question.
- **The two versions in the map's `made`** (SA-18), until a runtime file names them.
- **How long a job keeps the run folder,** and whether its session logs fall under the job's retention.
- **The disc's identity in the map.** The proofs ran under a neutral slug and without the identity flags. The engine
  has to hand the disc's slug, ID and listing signature to the run: in the paid run's scoring the made map confirmed
  nothing as it was, and one stream once it held the disc's identity.
- **The earlier rulings not yet ruled on,** T5-3 and FW-9 first.
