# Agent mode, step 5, second pull request: the engine's step

These are the notes of the second pull request of step 5 of agent mode. The plan is
`docs/superpowers/plans/2026-12-16-menu-agent-mode-engine-step.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). The notes of the first pull request are
`docs/menu-agent/step-5-start-agent.md`. The notes are written for the owner and for whoever builds the rest of step 5.
"Ruling" below means a decision with its reason and its cost if it is wrong. The plan's rulings are named SC-1 to
SC-22; the rulings made while the build ran are named SD-1 to SD-12 in their own place below. What the agent program is
started with is `docs/menu-agent/agent-harness.md`; the runner, the verb `menu user-start`, the run folder and the
fixed sentences are in `docs/menu-agent/menu-command.md` ("The runner `lazymkv-menu-run`", "The verb `menu run`").
These notes do not repeat them.

The first half is what the pull request holds and does not hold, the owner's answers, the rulings, the files and
`job.log` lines the step writes, and the known limits. The proofs come after, in four sections; none has been run yet
(each says so). The last section is what no step holds yet.

Note of 2026-12-27: step 3 of the menu runtime (`docs/menu-agent/runtime-step-3-engine.md`) changed some of what these
notes describe. The runtime is now also looked for beside the engine, the gate has more conditions, the plan file has a
new form, and the runner has one more stage. These notes stay as they were written; the three places below that name the
old line, the old form and the old stages say so.

## What this pull request holds

A way for a rip job to have its disc's menu map made by the user's own agent program, when the user has named a
command, and to have Decide use the map. It is the first time the mode reaches a job.

- **The settings** (`lazymkv-core`): `menu_agent_command` takes the list it took (one command for every role) or an
  object with `explorer` and, when wanted, `checker` and `reader`; `menu_agent_env` is a list of names of environment
  variables, empty by default; `tool_paths.menu_runtime` names the runtime file. The spec's part 14 table says so.
- **The action and the note** (`lazymkv-core`): `MakeMenuMap`, between `ExtractSubtitleEvidence` and `Decide`, and the
  note `menu_map_not_used`.
- **The start with the user's rights** (`lazymkv-platform`): `UserStarter` with `native_user_starter`, which on Windows
  starts a program with the desktop shell's process as its parent so that it gets the logged-on user's ordinary rights
  (SC-2), and `process_is_raised`. Elsewhere it is a plain start through the process guard.
- **The runner** (`lazymkv-tools`, program `lazymkv-menu-run`): makes one job's disc tree, plays a first session,
  has the map made by `run_disc`, removes what it made and leaves an end record (SC-1, SC-13, SC-20). It refuses to
  work when its own rights are raised, checks its plan whole before it makes anything, and says each refusal that
  leaves no end record by its exit code (10 to 16; `menu-command.md`).
- **The engine's step** (`lazymkv-engine::menu_map`): the gates, the mark, the plan file, the start, the wait, the
  stop, the read-back of the end record and the map, the `job.log` lines and the note (SC-5 to SC-9, SC-14, SC-15).
  A made map is kept over a restart of the engine, and the step always returns.
- **Decide reads the job's map** (`file_phase::job_menu`, `title_doc`) on both of its input builders, sets and removes
  the note `menu_map_not_used` from the map it used, and the relay hands a relayed `decide` the job's map as `--menu`
  when it reads (SC-19).
- **The listing signature** from a job's `files.json` (`menu_run::tree::listing_sig`, SC-12) and the named variables
  (`job::named_env`, question 2).
- **The verb `lazymkv-dev menu user-start`**, which starts a program the way the engine starts the runner, for the proof
  on the Windows machine, and a release that holds the menu tool and the runner (SC-22).
- **The task script and the build line**: `scripts/engine-task.ps1` requires, checks and copies the five programs and
  the release tree's eight files, and `CONTRIBUTING.md` builds the five from source (SC-22).
- **The tests with the stand-ins** (`fake-tools`): a whole job with the mode on, from the disc's arrival to filing,
  with a stand-in runtime, `fake-agent`, `fake-menu-command` and `fake-menu-run` (the runner's body started as a
  program that always counts its rights as not raised).
- **The documents**: these notes, `agent-harness.md` (with "Before you turn it on" and the table of the `menu map:`
  lines), `menu-command.md`, `CONTRIBUTING.md`, and dated amendments to the design (8.3, 8.6, 8.8, 9, 11), the
  settings' part 14 and the phase 2 engine design's table of a job folder's files.

## The owner's six answers

The plan asked six questions and went ahead on the recommended answer of each. On 2026-12-16 the owner answered "Yes, as
recommended" to all six. The paid run of question 5 is still asked for by name at its stop, and every push, pull
request, download and step on the Windows machine at its own stop.

1. **With whose rights does the agent run on Windows?** Answer: the engine starts one program of its own, the runner,
   with the logged-on user's own rights, and the runner starts everything else, so that the agent, the menu tool, the
   launcher and the Java program all run without raised rights (SC-1, SC-2).
2. **Does a setting name more environment variables for the agent program?** Answer: yes, a list of names only,
   `menu_agent_env`, empty by default; a name that is set in the engine's own environment is handed to the runner and
   from there to each role's agent, and no value is written anywhere.
3. **How long does a job keep the run folder?** Answer: the run folder never enters the job folder. It stays in a folder
   of the user's own, is kept `retention_days` after the run ended and is removed by the runner the next time one
   starts (SC-4, SC-20).
4. **The runtime in a release.** Answer: this pull request ships no runtime. `tool_paths.menu_runtime` names a runtime
   file someone installed by hand, and the release holds the two programs the mode needs beside the engine (SC-22).
5. **How much acceptance on real discs is in this pull request?** Answer: one disc, after the free proofs with the
   stand-in agent have passed, at the plan's stop C.
6. **The documentation's worked example.** Answer: a made-up example with the rules an agent program must meet beside
   it (SC-18); it is in `agent-harness.md`.

**A request of 2026-12-17.** The owner asked that the mode's own words make clear that an agent program signed in with
a subscription plan can be used, which for someone who rips many discs is generally much cheaper than paying by use.
Point 1 of "Before you turn it on" in `agent-harness.md` now names both ways of paying and says where each sign-in
comes from. It names no agent program and no plan.

## What this pull request does not hold

- **The runtime in a release** (question 4): nothing is built, pinned or shipped; the two versions a map's `made`
  block lacks (SA-18 of the first pull request) come with it.
- **A second start of the runner for a job** (SC-6). A run that did not finish, or failed by a passing fault, costs
  that job's map. What a run did finish is kept: a map the runner finished is read back after a restart.
- **A setting for the player's profile or the time stops** (SC-10, SC-15).
- **A self-test of the mode**, and anything in `status` or on the review sheet that shows a run's progress. The job's
  state stays as it is for up to three hours; `job.log` has the start line.
- **A check of free disk space** before a run (step 4's known limit stands).
- **A map for a disc without a disc ID**, and any map for a DVD.
- **The agent's rights lowered below the user's.** The agent has the user's own rights, as the design says.
- **Acceptance on more than the disc the owner chooses at stop C.**

## Rulings

SC-1 to SC-22 are the planner's rulings and SD-1 to SD-12 are the builder's, and the owner has not ruled on any of them
in words: the owner's answers are the six above and nothing else. Each is given as it was built; where the code went
another way than the ruling's text, the entry says what and why. The code is the authority where the two differ.

### The planner's rulings (SC-1 to SC-22) as built

- **SC-1 (the runner).** As written. `lazymkv-menu-run` does the tree, the first session, `run_disc` and the removal,
  and the engine starts only it. Started with raised rights it ends at once at stage `rights` with `the runner has
  raised rights` and writes no end record, since it has made no folder. Every refusal that writes no end record has its
  own exit code, so that the engine can say why: 10 for `rights`, 11 to 14 and 16 for the refusals of stage `plan` (the
  job's name, the work folder, another run, a folder of this job that exists already, a plan that is refused) and 15 for
  a plan file that does not read; 0 means the end record was written and 2 any other end without one (the table is in
  `menu-command.md`). The plan is checked whole in stage `plan`, after the name check and before HOME is made: `home`,
  `job_dir` and `runtime` are full paths, the commands pass `AgentCommands::check`, `date` is a date, `menu` and
  `worker` are existing files; a failure prints `JOB plan refused: <which>` and ends with code 16 and the sentence `the
  job plan is refused`, with nothing made. The program is a few lines around one library function (SD-6). If wrong: one
  more program to ship and keep in step with the engine; both are built from one commit and the plan file carries a form
  name that both check (`lazymkv menu agent job v1`).
- **SC-2 (how the runner is started lowered).** As written, with details the ruling did not give. The desktop shell's
  window gives its process; the engine opens that process with the right to create a child and read its token (a shell
  it may not open is `the desktop belongs to another user or session`), reads the token from the opened handle (not by
  looking the process up again, which could meet a reused process number), and refuses unless it is the engine's own
  user, in the engine's session and not raised (`no desktop of the user was found`, `the desktop belongs to another user
  or session`, `the desktop's own program has raised rights`, or `the start failed: <kind>` for a failing call of the
  system). The runner is created suspended with that parent, no inherited handle, no window, the program's folder as its
  current folder and an environment block made of the engine's own variables that the process guard's list of system
  names keeps, plus the named variables (SC-16). It is then put into a Job Object of the engine's that ends it when the
  engine's last handle closes (and that shows no fault dialog), its own token is checked the same way and, only then, it
  is resumed. A new process that fails that check is ended before it runs and the line is `the started program did not
  get the user's ordinary rights and was ended`. A failure after the process exists ends it before the error is returned
  (`TerminateProcess`, and once it is in its Job the Job's end too). The program path must be Unicode, a double quote in
  it is refused, and so is a kept variable that is not Unicode. `process_is_raised` counts an unreadable token as
  raised. The code of this start was written on a Mac and compiled by no compiler that could see it (see the known
  limits); the proof on the Windows machine is the first test of it. If wrong: the next ways are the shell's token with
  `CreateProcessWithTokenW` (needs the Secondary Logon service) and a task of the Task Scheduler.
- **SC-3 (files, not pipes).** As written. The engine writes the plan file `menu-agent-plan.json` and, to end a run,
  the stop file `menu-agent.stop`, both in the job folder; the runner writes `end.json` in its own folder. The runner
  looks for the stop file every 500 milliseconds; the engine looks at the runner, its cancel and the clock every 250.
  The runner's printed lines are read by nobody; its exit code is read (SC-1).
- **SC-4 (where the work is).** As written. HOME is `%LOCALAPPDATA%\lazymkv\menu-agent` on Windows (from the engine's
  own `LOCALAPPDATA`; unset, empty or not a full path means HOME is not known) and `<data folder>/menu-agent`
  elsewhere. The job's folder is `HOME/<job>` and its run folder `HOME/<job>/run`. A HOME inside the runtime's root is
  refused by the runner at stage `runtime` with `the work folder lies inside the runtime's root`, and two more
  refusals beside it (SD-7). If wrong: the design's part 8.6 is amended (see its amendment of 2026-12-16).
- **SC-5 (what the engine reads back).** As written, with these particulars. `HOME/<job>/end.json` (at most 64 KiB) and
  `HOME/<job>/run/map/menu-map.json` (at most 4 MiB, the format's limit). Every part of the path below HOME is looked at
  with the system's own metadata and must be a real folder, with no `..`; the file is read by the plain-file read, which
  refuses a link, a file with a second link and a file over its limit, and stops at the limit. The end record must be of
  its form with a known stage. The map must be UTF-8, must pass the format's reader and must name the job's own disc ID
  (`Identity::Matches`); these checks are one function that the read-back after a restart (SC-6) uses too. An end record
  whose stage is not a stage word the runner or the run knows is refused by the reader, so it counts as no end record.
  What reaches `job.log` from these files is only the stage word and a sentence of printable ASCII of at most 200
  characters (else `(a reason that cannot be shown)`); the map's first problem goes through the same filter (SD-10). If
  wrong: see the known limits on a swap between the check and the read.
- **SC-6 (one start for a job, ever).** As written for the start; what the engine does at a mark that is not ended was
  changed by the whole-branch review. The mark `menu-agent.json` is written before the runner is started and rewritten,
  ended, with the outcome `map` or `no_map`, at every end the step reaches. A job whose mark is `ended` does nothing and
  writes no line. A job whose mark is `started`, or does not read (SD-10), starts nothing and takes no lock, and gets
  one of three cases. (a) A `menu-map.json` already in the job folder reads and names the job's disc ID: the line is
  `menu map: made (found after the engine stopped)`, the mark is ended `map` and the note is removed. (b) Else, with
  HOME and a disc ID known, the end record and the map are read back once as SC-5 reads them: a map that passes is put
  into the job folder with the same line (a failed write gives `the job folder cannot be written`); an end record that
  says why no map was made gives `menu map: not made: <stage>: <reason>`, and any other fault of the read-back its own
  sentence, the mark ended `no_map` and the note set. (c) Else (no end record, or HOME or the disc ID not known) the
  line `an earlier run for this job was cut short and is not started again`, the mark ended `no_map` and the note set.
  So an engine that stops while the agent waits ends, after its restart, with the runner's own reason (for example
  `explore: cancelled`) and not the cut-short line, and a map the runner finished is not lost to a restart. A gate that
  fails writes no mark, so a job that is run again after the setting was mended can still be started. A cancel leaves
  the mark `started`, so a retry of that job reads it back as above. If wrong: a run the runner did not finish costs
  that job's map, and nothing starts it again.
- **SC-7 (the gates).** As written, in this order: the mode is on (an explorer command is set); the job has no mark; the
  job kept its menu files; the job has a disc ID (a blank one is none); a runtime is named; the runner, the menu tool
  and the worker are files beside the engine and not writable by the user (SD-2); the command passes
  `AgentCommands::check`; HOME is known. Then the one-run-at-a-time lock is taken, and then one last gate: the user's
  folder holds no `HOME/<job>` (`the user's folder already holds a run for this job`; the runner would refuse it at
  stage `plan` in any case), which writes no mark and starts nothing. A gate's line is one sentence of the table below.
  No gate becomes a settings problem. If wrong: a mistyped setting shows only at the next disc, as a line and the note.
- **SC-8 (what the job says).** As written, with additions. Every line starts `menu map: `. A run writes the start line
  and one line for its end; a gate writes one. The note `menu_map_not_used` carries the whole line as its detail (SD-5).
  The additions are the line of the variables not handed on (SD-4), the line a waiting job writes (SC-14), the line of a
  run the engine could not end (SC-15), the line of a map found after a stop (SC-6) and the lines Decide writes when it
  cannot use a map (SC-19, SD-8 and the table). Decide sets and removes the note from the map it used (SC-19), as the
  step does from its own end.
- **SC-9 (no note without menu files).** As written: a job without a `menu-files` folder gets the line `menu map: not
  made: the job kept no menu files` and no note and no mark.
- **SC-10 (the profile).** As written: region `A`, country `us` and `eng` for the menu, the audio and the subtitles, as
  one function of the engine's step. If wrong: a disc whose menu differs by region or language is explored as an
  American English player sees it. (Since 2026-12-28 the sound and the subtitles are in the languages that the user has
  first; region, country and the menu stay.)
- **SC-11 (the names).** As written: the slug, the disc tree's name and the run's job name are the job's ID. Addition
  from the build: the runner refuses an ID that is not a plain name, or whose first session's name (`<ID>.first`) would
  not be one, which is an ID of more than 58 characters, with `the job's name is refused` (exit code 11).
- **SC-12 (the listing signature).** As written, in the format's documented form: one `path|size` line for every file
  of the job's `files.json`, the lines sorted by their bytes, each ended by a line feed, SHA-256 as lower-case hex. The
  proof on the Mac compared it with the stored maps' signatures ("The proofs on the Mac"): it is not equal, and no
  plain variant equals every stored map, which is stop S5. **The owner ruled on 2026-12-16** ("Keep documented form"):
  the code stays in this form, and `docs/menu-maps/format.md` gives both forms under Identity.
- **SC-13 (a first session before the agent).** As written: one session of 60 seconds, `<ID>.first/s1`, with the script
  `wait 3000` then `state`; it counts when it ran and left no process, and its folder is removed whatever its end. A
  failure ends the job at stage `first-session` with `the menu runtime did not play a first session`, and no agent is
  started. A stop during the first session ends it the same way (see the known limits).
- **SC-14 (one agent run at a time).** As written. The engine's lock is part of the seam and is shared by every job of
  the engine; a job waiting for it writes `menu map: waiting for another job's agent run` once, when its first try fails
  (no note), looks at its cancel twice a second and writes nothing more when cancelled. A lock that was poisoned by a
  panic is taken as free. The runner also holds `HOME/run.lock` for the whole job; a second runner ends at stage `plan`
  with `another agent run is going` (exit code 13) and writes no end record.
- **SC-15 (the time stops).** As written. The first pull request's constants stand; the engine gives the runner 14,400
  seconds, then writes the stop file, waits 20 seconds and ends the runner (on Windows its Job Object, so its whole
  tree). A cancel does the same at once. After the end it waits at most 10 seconds (`KILL_WAIT_SECONDS`) for the
  runner's end; when it does not see it, it writes `menu map: the run could not be ended`, leaves the waiting thread and
  goes on, so the step always returns and never holds the lock for ever. The step then ends with the line `the run did
  not end in its time` (limit, the mark ended) or nothing more (cancel, the mark left `started`). A stop that comes
  while the runner is in the wait after a role is not answered until that wait ends, which can take up to 420 seconds,
  so the 20 seconds pass and the engine ends the runner: no end record is then written (see the known limits). The
  function the tests use to shorten the waits, `make_for_job_within`, is test-only and takes one wait that serves as
  both the stop wait and the kill wait.
- **SC-16 (the settings).** As written. `menu_agent_command` as a list or an object (`explorer` required; `checker` and
  `reader` optional; another key is refused). The mode is on exactly when an explorer command is set: `[]` and an object
  whose `explorer` is empty, with or without the other roles, are off, and neither is a settings problem. A command of
  the wrong form is refused when the settings file is read, with `menu_agent_command: ` and one of `it is neither a list
  of text nor an object of roles`, `an item of the list is not text`, `an item of explorer is not text` (also `checker`,
  `reader`), `explorer is not a list` (also `checker`, `reader`; those two may be null), `the object has no explorer`,
  ``unknown role `NAME`, expected one of `explorer`, `checker`, `reader` `` (NAME shown only when it is printable ASCII
  of at most 64 characters, else `an unknown role, ...`). A key repeated in the object is read with its last value. The
  settings' own check covers the explorer's first item; the other roles' commands are checked by `AgentCommands::check`
  at the gate. `menu_agent_env` is not checked by the settings (SD-1); its names are filtered when the run starts
  (SD-4).
- **SC-17 (the mirror), corrected.** The tuning mirror skips `menu-agent-plan.json` and `menu-agent.stop` and copies
  `menu-agent.json` and `menu-map.json` like any other file of the job. But that does not keep the command line off the
  share: each title's `decide.json` carries the settings the job started with in its plan section, `menu_agent_command`
  among them, and the mirror copies `decide.json` like any other file. `agent-harness.md` ("Before you turn it on",
  point 7) tells people to keep secrets out of the command line and in a variable named in `menu_agent_env`. If wrong: a
  secret typed into the command line reaches the share.
- **SC-18 (the example).** As written: a made-up example in `agent-harness.md`.
- **SC-19 (Decide).** As written, with the particulars of SD-8 and the changes of the whole-branch review. `title_doc`
  reads `<job folder>/menu-map.json` once its inputs are built, on the engine's own path and on the read-back path after
  a restart, so every re-render of a title uses the same map. The note's change is gathered over the whole Decide run
  and posted once, after the last title (or before a title's failure returns); the first change that sets the note
  stands (a removal never replaces it). No file: no line, the note is left. A map that does not read leaves the menu
  out, writes one `menu map: not used: ` line for each problem line (for each title) and sets the note with `the job's
  menu map does not read`. A map that reads is used, and its identity against the job's disc ID gives the note: a match
  removes it (a stale note of an earlier Decide run goes), and no line is written. If the job has no disc ID, or the
  identity is anything else but a match (another disc, or a map that carries no disc ID of its own, which counts as
  another disc's), the note is set with `the job has no disc ID, so its menu map cannot act` or `the job's menu map is
  for another disc` and one line `menu map: not used: <sentence>` is written for the whole Decide run, not for each
  title. The decision itself skips a map of another disc (SD-8).
- **SC-20 (what is kept).** As written. The run copies its sessions' logs into its run folder and removes its session
  folders (the first pull request's rule). The runner removes the disc tree at every end it reaches after the tree was
  made, removes what an earlier runner of this HOME left under the runtime's root, and removes the run folders of jobs
  older than `retention_days` (a job's age is its newest file's age). Only a folder the runner marked is handled (SD-7).
  What it removes, exactly: of a folder with no end record (a job that was cut short) the disc tree, its part folder
  `ROOT/disc/<job>.lazymkv-new`, the sessions and the first session's folder, and then it gives the folder an end
  record; of a folder with an end record it looks for no leftovers; a folder older than `retention_days` is removed
  whole, a cut-short one only once its leftovers are gone.
- **SC-21 (other systems).** As written: where the engine is not raised, the runner is started through the process guard
  with the engine's environment and the named variables added, and it reads its streams to nowhere (SD-3). The agent
  inherits the runner's environment as it does today (SB-8 of the first pull request).
- **SC-22 (the release).** As written: `lazymkv-menu.exe` and `lazymkv-menu-run.exe` join the release's `bin` folder,
  which now holds five programs, and CI keeps the runner's build with the others it keeps. `scripts/engine-task.ps1`
  requires the five programs and the release tree's eight files (the five and the three tools), and `CONTRIBUTING.md`
  builds the five from source with `-p lazymkv-tools` beside the three it built.

### Found while building (SD-1 to SD-12)

Each is the builder's, as built, with its reason. None is ruled on by the owner.

- **SD-1 (the mode off).** "The mode off changes nothing" means a job's behaviour and files. The two new settings keys
  (`menu_agent_env`, `tool_paths.menu_runtime`) appear wherever settings are written out, so the eight characterisation
  files of `decide` gained them, and so does a decision document's echo of the settings.
- **SD-2 (not writable by the user).** The gate for the three programs uses the host's rule as the tool lookup does: the
  program is refused when `Host::user_writable` calls the file or its folder writable (`can be changed without
  administrator rights`); a path that is not a file is `is not beside the engine`.
- **SD-3 (no streams).** A child started with the user's rights has no streams to read. The plain start used elsewhere
  and in tests reads the child's two streams to nowhere on threads of their own, so a program that prints is neither
  held on a full pipe nor broken by a closed one.
- **SD-4 (the line of the variables).** One more `job.log` line than planned, from the answer to question 2: `menu map:
  variables not handed on: <names>`, directly before the start line, when a name of `menu_agent_env` is left out. A name
  is left out when it is empty, holds `=` or a NUL, starts with `LAZYMKV_`, is `PATH` or
  `NoDefaultCurrentDirectoryInExePath` (all four compared with ASCII letters' case ignored), repeats an earlier name
  (also case ignored), is not set, or comes after 32 names that were allowed and set (a name that is not set uses none
  of the 32 up). Names only, never a value; an empty name shows as `(empty)`
  and one that is not printable ASCII or is longer than 64 characters as `(a name that cannot be shown)`. The code's
  comments call this ruling PD-4. The runner makes the same choice again from its plan file and prints only the count.
- **SD-5 (the note's detail).** The note `menu_map_not_used` carries the whole `job.log` line as its detail, as the note
  for menu files does.
- **SD-6 (the runner's body).** The program's body is one library function, `run_program`, told whether the process is
  raised. The shipped program asks the operating system; the tests' stand-in `fake-menu-run` passes "not raised",
  since a test machine may run its tests raised. No switch, variable or feature in the shipped program. The verb
  `rights` always asks the operating system. The code's comments call this ruling PD-6.
- **SD-7 (the runner's mark).** The runner marks each folder it makes in HOME with `runner.json` (form `lazymkv menu
  agent job folder v1`, the job's name) before anything else, and its clean-up of older runs (the leftovers of a
  cut-short one, the removal by age) touches only a real, plain-named folder with a plain-file mark that names that
  folder. It refuses, at stage `runtime`, a runtime root that lies inside HOME (`the runtime's root lies inside the work
  folder`) and a job folder that does (`the job folder lies inside the work folder`), beside the planned refusal of a
  HOME inside the root (`the work folder lies inside the runtime's root`). Found by review: without it the clean-up
  could have written into and later removed a folder the runner did not make.
- **SD-8 (Decide and the relay).** A job map made for another disc shows in the decision document as `menu.skipped` with
  the reader's sentence, as `lazymkv-dev decide --menu` shows it, and the decision is the one without a map. The relay
  adds `--menu <job folder>/menu-map.json` only to `decide` words, only when the file exists and reads (the same reader
  Decide's first read uses, the map and its off-decisions beside it) and only when the caller named no `--menu`; `plan`
  takes no `--menu` and gets none. A map that does not read adds nothing.
- **SD-9 (the runtime changed).** A changed runtime file ends the job with the fixed sentence `the runtime's files
  changed` (no file name in the record). The clean-up of older runs happens after the runtime file is read (it needs the
  root), under the lock and before the runtime's files are checked; a runtime file that does not read prunes nothing.
- **SD-10 (the mark that does not read).** A mark that is present but does not read counts as started: no second start,
  and the three cases of SC-6, with its `started` time taken as now. The first problem of a map that does not read goes
  through the same filter as the end record's reason before it reaches `job.log`. The engine's configuration gained the
  two programs' paths (`menu_run`, `menu`), so the step finds them beside the engine.
- **SD-11 (the verb's failed wait).** `lazymkv-dev menu user-start`: a wait that fails prints `the wait failed: <kind>`
  after the verb's own prefix and exits 2.
- **SD-12 (plan corrections).** The stand-ins' package is `fake-tools`, not `lazymkv-fake-tools`; and no formatter or
  linter runs anywhere for this repository, so the layout is kept by hand.

## What the step writes

### The `job.log` lines and the note

Every line of the engine's step starts `menu map: `. The reasons after `menu map: not made: ` are fixed sentences; the
only parts taken from another place are named in the table, and are shown only as printable ASCII (stage words are
from the runner's own list).

Note of 2026-12-27: since step 3 of the menu runtime the fourth line of the table is no longer written. With no runtime
named and none beside the engine the line is `menu map: not made: no menu runtime was found`, and there are new lines
for the launcher, Java and the runtime's folder. Every line as it is now is in `docs/menu-agent/agent-harness.md`.

Note of 2026-12-28 (what to keep, pull request 4): there are two more lines, and a second note, `menu_map_not_needed`.
Both notes hold the whole line. The job has at most one of the two.

- `menu map: not made: nothing in the disc's menu can change what you keep`. It comes after the look for a mark and
  before every other check, and sets `menu_map_not_needed`.
- `menu map: not made: the disc's menu can now change what you keep, but its map is made only right after the rip`.
  Decide writes it after an answer in review, and it puts `menu_map_not_used` in the place of `menu_map_not_needed`.
  When a later answer takes the use away again, the first note comes back.

While the film's name is owed the step writes nothing of its own and starts nothing. The job waits for the lookup and
comes back to the step.

| Line | When | Note |
|---|---|---|
| `menu map: not made: the job kept no menu files` | the job has no `menu-files` folder | none |
| `menu map: not made: an earlier run for this job was cut short and is not started again` | the job has a mark that is not `ended` (or does not read) and the read-back of SC-6 found neither a map nor the runner's reason | set |
| `menu map: not made: the disc has no disc ID, so no map could act` | no disc ID, or a blank one | set |
| `menu map: not made: no menu runtime is named (tool_paths.menu_runtime)` | `tool_paths.menu_runtime` is empty or blank | set |
| `menu map: not made: lazymkv-menu-run is not beside the engine` (also `lazymkv-menu`, `lazymkv-ocr`) | the first of the three that is not a file | set |
| `menu map: not made: lazymkv-menu-run can be changed without administrator rights` (also `lazymkv-menu`, `lazymkv-ocr`) | the first of the three whose file or folder the user can write | set |
| `menu map: not made: the agent command is refused: <sentence>` | `AgentCommands::check` refuses the command; the sentence is its own and does not name the role | set |
| `menu map: not made: the user's own folder is not known (LOCALAPPDATA is not set where the engine runs)` | HOME is not known | set |
| `menu map: waiting for another job's agent run` | the first try for the one-run-at-a-time lock failed (SC-14); written once, before everything below | none |
| `menu map: not made: the user's folder already holds a run for this job` | `HOME/<job>` exists although the job has no mark; no mark is written and nothing is started | set |
| `menu map: not made: the job folder cannot be written` | the mark, the plan file or the map cannot be written into the job folder | set |
| `menu map: variables not handed on: <names>` | names of `menu_agent_env` were left out (SD-4); written once, before the start | none |
| `menu map: not made: <the start's sentence>` | the runner could not be started: `no desktop of the user was found`, `the desktop belongs to another user or session`, `the desktop's own program has raised rights`, `the started program did not get the user's ordinary rights and was ended`, or `the start failed: <kind>` (kind `invalid input parameter` for a refused input) | set |
| `menu map: the agent run started (it can take up to 3 hours)` | the runner was started | none |
| `menu map: the run could not be ended` | the runner's end was not seen within 10 seconds of the engine's ending it; written before the line of the stop's reason | none |
| `menu map: not made: the run did not end in its time` | the runner did not end within 14,400 seconds | set |
| `menu map: not made: <stage>: <sentence>` | the runner ended with an exit code of its refusal table (10 to 16); `<stage>` is `rights` or `plan` and `<sentence>` the fixed sentence of the code; nothing is read back | set |
| `menu map: not made: the run left no end record` | `end.json` is missing, not a plain file below HOME, over 64 KiB or not of its form | set |
| `menu map: not made: <stage>: <reason>` | the end record says the run failed; `<stage>` is one of the stage words below (a record with another stage counts as no end record); `<reason>` is the record's sentence, else `(a reason that cannot be shown)` | set |
| `menu map: not made: the run's map does not read: <problem>` | the map is missing, over its limit, not a plain file, not UTF-8 or refused by the format's reader (its first problem) | set |
| `menu map: not made: the run's map names another disc` | the map reads but names another disc ID | set |
| `menu map: made in <n> s` | the map was put into the job folder; `<n>` is the seconds the wait took | removed |
| `menu map: made (found after the engine stopped)` | a job whose mark was `started` (or did not read) has a map: in its job folder, or left by the runner and put there now (SC-6) | removed |
| `menu map: not used: <line>` | written by Decide, once for each problem line of a job map that does not read, for each title | set, with `the job's menu map does not read` |
| `menu map: not used: the job's menu map is for another disc` | written by Decide, once a run: the map reads and its identity is not a match (another disc, or no disc ID of its own) | set, with the sentence |
| `menu map: not used: the job has no disc ID, so its menu map cannot act` | written by Decide, once a run: the map reads and the job has no disc ID | set, with the sentence |

The note is set by the line, with the whole line as its detail, except for the lines written by Decide, where the detail
is the sentence in the last column. Decide also removes the note when it used a map that is a match, whatever set it
before. Nothing is written when the mode is off (no line, no note, no mark), when the job has an ended mark, and when a
cancel ends the step (the lines already written stay, the variables line and the start line among them, and `the run
could not be ended` may follow; a cancel that came while the job waited for the lock leaves only the waiting line).

The stage words an end record may hold are `runtime`, `tree`, `first-session`, `clean-up` and the run's own:
`prepare`, `explore`, `select`, `check`, `third-reading`, `guard`, `confirm`, `replay` and `finish`. The reasons are the
fixed sentences of `menu-command.md` and of the runner's section there. The stages `rights` and `plan` never write an
end record (the runner ends with the exit code of its refusal, 10 to 16, and nothing in `end.json`, which is why the
engine reads the code), so `end.json` never holds them.

Note of 2026-12-27: since step 3 of the menu runtime the stage `set-up` stands between `runtime` and `tree`.

### The files

In the job folder, written by the engine:

| File | What |
|---|---|
| `menu-agent.json` | The mark: `form` `lazymkv menu agent step v1`, `state` (`started` or `ended`), `outcome` (`map`, `no_map` or null), `line` (the last line the step wrote), `started` and `ended` in seconds since 1970. Written before the runner is started and again at the end |
| `menu-agent-plan.json` | The plan: `form` `lazymkv menu agent job v1` and exactly the keys `job`, `job_dir`, `home`, `runtime`, `disc_id_sha1`, `date`, `commands`, `env`, `menu`, `worker`, `keep_days`, `profile`. It holds the user's command line and the names of the variables, never a value. It stays in the job folder after the run; the tuning mirror does not copy it |
| `menu-agent.stop` | The text `stop`, written to ask the runner to end. The engine removes one left from earlier before it starts a run; the mirror does not copy it |
| `menu-map.json` | The map, copied from the run folder once it passed the checks of SC-5; Decide reads it |

Note of 2026-12-27: since step 3 of the menu runtime the plan's form is `lazymkv menu agent job v2`, with four more
keys (`launcher`, `java_home`, `java_version`, `menu_work`). A plan of the first form is refused.

In the runner's work folder HOME (`%LOCALAPPDATA%\lazymkv\menu-agent`, or `<data folder>/menu-agent` where the engine
is not raised), written by the runner with the user's rights:

| Path | What |
|---|---|
| `run.lock` | The lock of the runner, held for the whole of a job |
| `<job>/runner.json` | The runner's mark of the folder: `form` `lazymkv menu agent job folder v1` and the job's name |
| `<job>/end.json` | The end record, written last: `form` `lazymkv menu agent job end v1`, `ok`, `stage`, `reason` and `seconds` |
| `<job>/run/` | The run folder of the first pull request (`menu-command.md`, "The run folder"): `run.json`, `map/`, the roles' folders, `guard/` and `sessions/`. It is kept `retention_days` after its newest file and then removed by the next runner |

Under the runtime's root, made and removed by the runner: `disc/<job>` (the disc tree, removed at every end it reaches),
`disc/<job>.lazymkv-new` (the tree while it is made; a runner cut short leaves it and a later runner's clean-up removes
it), `run/<job>.first` (the first session, removed whatever its end)
and `run/<job>` (the sessions, removed after their logs are copied unless a process was left, as in the first pull
request).

## Known limits

Each is true of the code as built, after the whole-branch review's fixes. The restart windows, the wait that
never returned after a kill and the stale folder that was adopted are fixed and no longer listed.

- A stop during the first session is recorded as a runtime fault (`the menu runtime did not play a first session`), not
  as a stop.
- A stop that comes while the runner waits after a role is not answered until that wait ends, which takes up to 420
  seconds (a session's 300 seconds and 120 more; the wait is never cut short). The engine waits 20 seconds after it asks
  for a stop and then ends the runner, so no end record is written: the disc tree, the sessions and the run's folder
  stay until a later runner's clean-up removes the tree and the sessions; the folder is removed once it is older than
  `retention_days`.
- Elsewhere than Windows the engine's kill ends the runner alone, not the agent program it started. The engine runs only
  on Windows, so this concerns the tests and the proofs that use the plain start.
- The user's command line reaches the share: each title's `decide.json` carries the settings the job started with,
  `menu_agent_command` among them, and the tuning mirror copies it (SC-17). The plan file, which holds the command line
  too, is kept out of the mirror and stays in the job folder, which the user's own account can read but not write.
  `agent-harness.md` tells people to keep secrets out of the command line.
- The read-back's checks are looked at on the way to the end record and the map and the file is opened afterwards. The
  folder HOME itself and what lies above it are not checked. A link placed between a check and the open could send the
  raised read to another file. What can leave such a read is at most 200 printable characters of a reader's problem in
  `job.log`, and a foreign file is never adopted: it would have to be a valid map of this disc. The engine's account is
  an administrator's, so this crosses User Account Control only.
- Leftovers of a cut-short run are removed by name: `ROOT/disc/<job>`, its part folder, `ROOT/run/<job>`, the first
  session's folder. A job named like something else under the root could remove it. The engine's job names cannot
  collide.
- Sessions a run keeps on purpose (a process was left running) and a disc tree that could not be removed stay under
  `ROOT` when their job's folder in HOME has an end record: such a folder is removed by age without them, and no
  clean-up looks for them after that.
- A refusal of the start for an input (a kept variable that is not Unicode, a double quote in the program's path) shows
  as `the start failed: invalid input parameter` without its cause, and one kept variable that is not Unicode stops the
  start.
- The verb `rights` reports whether the process is raised and its session, not its user. The proof on the Windows
  machine reads the user from the owner of the file the verb wrote.
- An end record `ok` that the runner wrote while the engine was already ending it (a cancel or the time limit) is not
  read then. After a cancel the mark stays `started`, so the next run of the step for that job reads it (SC-6, case b);
  after the time limit the mark is ended and the map is not read.
- An agent command that is refused does not say which role's it is.
- A crash between making a job's folder in HOME and writing its mark leaves an empty unmarked folder that blocks that
  job's name for the runner (`a folder of this job exists already`, exit code 14) and, for a job the engine has no mark
  of, for the engine's gate `the user's folder already holds a run for this job`. No clean-up removes an unmarked
  folder.
- The test for a repeated name of `menu_agent_env` ignores ASCII case, so on a system whose variables are
  case-sensitive, of two names that differ only in case the second is left out.
- A job that waits for its agent holds its place in the file phase. With `file_phase_concurrency` at its default of 1,
  every other job's file phase waits behind it, up to the disc's time stop; rips of other discs go on.
- A map in the job folder that carries no disc ID of its own counts as the map of another disc (SC-19). The step never
  puts such a map in place, so only a map put there by hand meets it.
- A runner that could not be ended (`menu map: the run could not be ended`) may still be alive when the step returns
  and frees the one-run-at-a-time lock. A second job's runner then refuses (`plan: another agent run is going`, exit
  code 13): no agent is started, and that job's one start is used up.
- A `tool_paths.menu_runtime` that is not an absolute path passes the engine's gates. The runner refuses its plan (exit
  code 16), which uses up the job's one start without an agent.
- When the staging share is lost in the middle of a job's titles, that Decide run's change of the note is not posted;
  the next Decide run posts it.
- In the start with the user's rights, when the Job Object cannot be made or the new process cannot be put into it, the
  suspended process is ended by one system call whose result is not looked at.
- The listing signature the runner writes is not in the form the stored maps carry ("The proofs on the Mac"), and by
  the owner's ruling of 2026-12-16 it stays so. Nothing reads the value.
- A map the runner makes carries no disc format (`disc.format` is null), as the first pull request's maps did.
- The code of the start with the user's rights, of the token's session and of the programs' paths, and the lines of the
  start's new order, have been compiled by no compiler that could see them while they were written; CI's Windows build
  compiles them first and the proof on the Windows machine is the first run of them.
- What no test covers: a map that is not UTF-8 text; the variables line in a whole job; two jobs at
  `file_phase_concurrency` 2 through a whole engine; the environment block's and the command line's building on Windows;
  and the start with the user's rights itself, which is the proof on the Windows machine.

## The proofs on the Mac

Made on 2026-12-16 on the first pull request's proof disc, with the stand-in agent playing a stored run back, so
nothing was paid. Counts only.

- **P2, the runner on a real disc's files.** `lazymkv-menu-run job` ran twice. The first run used the code as it stood
  before the whole-branch review's fixes and the job folder of the first pull request's proof, whose listing holds 255
  files. The second used the fixed code (commit 11725ae) and the listing a real job has, every file of the disc, 273.
  Both times: exit code 0; an end record `ok` at the stage `finish`, after 1832 and 1803 seconds; six printed lines and
  nothing on the error stream; a map of 7 entries with the same ids in the same order as the first pull request's proof
  map, 7 of 7 equal entry for entry. The maps differ from that one only in the slug, in the disc ID and the signature
  (which that map did not carry) and in the `made` block. The disc ID equals the stored map's. Afterwards the disc
  tree, the run's folder under the runtime's root and the first session's folder were gone. Each run's own folder (421
  files) is kept, with the hashes of its files.
- **P3, Decide.** `lazymkv-dev decide` on that disc's recording, once for each of its 3 rip labels, with `--menu`
  naming P2's map: exit code 0 each time, with and without the map, and the `menu` block says the disc ID matches each
  time. Made with both builds.
- **P1, the listing signature: not equal (stop S5).** The signature the runner writes is in the form
  `docs/menu-maps/format.md` gives and SC-12 fixed. The stored maps' signatures are in another form: the same
  `path|size` lines, joined by a line feed with none after the last, SHA-256 as upper-case hex, in the order the
  capture tool listed the files. That order compares whole paths without regard to letter case, with something more:
  lower-case ASCII order gives the stored signature for 12 of the 13 stored maps, upper-case for 10, byte order for
  none; the one map that neither gives has a `_` sorted before a digit, as a language-aware sort does. So no plain
  variant of the documented form equals every stored map. Nothing reads the value (the format says it is recorded
  and shown), and nothing else is built on it, so the code was left as built and three ways were put to the owner:
  keep the documented form and say in the format that the stored maps carry the capture tool's own; or build the
  stored maps' form as far as it is known (it then equals 12 of 13); or leave the signature out of a map the runner
  makes. **The owner chose the first on 2026-12-16** ("Keep documented form"), and the format's Identity section now
  gives both forms.
- **The tests on the final head.** The workspace's tests: 5209 passed, 0 failed, 6 ignored (before the branch: 5126
  passed, 5 ignored). The text recognition worker's tests: 34 passed.

The proof's job folder was made from the stored capture, not by an engine: a whole job with a real disc in the drive
is the proof on the Windows machine.

## The whole-branch review

Made on 2026-12-16 over the whole branch by five reviewers, each given one area's code and the plan and not the
builders' reports: the settings, the action and Decide; the start with the user's rights; the runner; the engine's
step and the whole-job tests; the release, the proof's verb and the documents.

**Found:** one Critical and seven Important findings. None is in the start with the user's rights; its Windows calls
were read one by one against the system library's own source, since no compiler here can see them.

- Critical: the test of the proof's verb would have failed on CI's Windows machine, where the start is refused.
- Important: a folder left in the user's own folder by an earlier job of the same name was read as this run's result;
  an engine restart threw a finished map away, or let Decide use it while the note said "cut short"; every early
  refusal of the runner showed as "the run left no end record"; the command line reaches the share through
  `decide.json`, although the plan file is kept from the mirror; the task script did not know the two new programs;
  the user's page lacked what a person needs before turning the mode on; and the plan's table of which kind of builder
  took which task names model tiers.

**Fixed** in one round of two parts, the code and tests and then the documents, each read again by a reviewer. The
second reading found every item done and nothing Critical or Important new. What it added, and what the first reading
found and the round left, is in "Known limits".

**Decided while reviewing and fixing.** Each is the builder's ruling, for the owner to overturn:

- **FR-1.** The plan's table of builders is kept. Eleven merged plans carry the same table; the rule against naming an
  agent program or a model is taken to be about a user's agent, not about a plan's own process. *Cost if wrong:* one
  documents commit.
- **FR-2.** The settings echo in `decide.json` is kept, so the command line reaches the user's own share (SC-17, and a
  known limit); the user's page says to hand a secret by a variable. *Cost if wrong:* a later change echoes a mark in
  place of the command, in the engine and in `lazymkv-dev` together.
- **FR-3.** An empty `explorer` in the object form is "off", like an empty list, and not a settings problem (SC-7).
  *Cost if wrong:* a user who set a checker and no explorer gets no sign but the missing lines.
- **FR-4.** A stop during a session's wait is left to the engine's kill (a known limit); the wait itself, merged with
  the first pull request, is not changed. *Cost if wrong:* leftovers that stay until a later run's clean-up.
- **FR-5.** A stale folder is met by a gate in the engine and by exit codes of the runner's own, not by a token carried
  through the plan and the end record. *Cost if wrong:* two engines on one folder are caught only by the runner's
  refusal.
- **FR-6.** The fixes were made as one round in two parts by two builders, the second working from the first's report.
- **FR-7.** What the round left is recorded in "Known limits", each either out of the engine's own reach, a matter of
  wording, or Windows code that no compiler here can check.
- **FR-8.** After the second reading two comments were re-wrapped by hand; its other small points went into "Known
  limits" (the note posted one Decide run late, a runner that cannot be ended and the next job's start, the system
  call whose result is not looked at, a runtime path that is not absolute).
- **FR-9.** Four inexact sentences the second reading found in the documents were corrected with these sections.
- **PV-1.** Stop S5 (the listing signature) halts only the signature's own code; the rest of the work went on, and the
  choice is the owner's ("The proofs on the Mac"). The owner made it on 2026-12-16: the documented form is kept.

One statement of the user's page could be checked by nobody here: that the built-in Administrator account, and a
machine with User Account Control turned off, have a desktop with raised rights. The code refuses a raised desktop;
which set-ups have one is Windows' behaviour.

## The CI runs

**The first run** (2026-12-16, on commit aeea19a) was the first compile of the Windows code. Every job passed but the
Windows test job: the Windows code compiled, the release was assembled as a dry run, and three tests of
`engine_menu_map.rs` failed.

- **The cause was in the tests.** Their helper hid a harness's own folder in `decide.json` in one written form; on
  Windows the file holds the folder with forward slashes and with JSON's doubled backslashes. The compared documents
  were equal once the folder was hidden. The helper now hides all three forms, as two neighbouring test files do; a
  test of the helper showed the same failure on the Mac before the change.
- **The Windows job stops at its first failing test file**, and that file is early in its order, so most of the
  workspace's tests had not run on Windows. The branch's new and changed tests were therefore read once more for what
  only Windows does, and three were changed: a test that counted on the search path variable being spelled `PATH`
  (Windows spells its own `Path`); the proof verb's test, which now accepts each of the start's four refusals; and
  the stop file's test, whose two waits now stretch on CI as the engine's tests' do.
- The four changed test files pass on the Mac (12, 20, 16 and 1 tests). The whole workspace was not run again for a
  change to tests only.

**The second run** (on commit 51cbcd5) passed every test of the stand-ins' package on Windows, the four changed files
among them, and went on to the engine's unit tests, where one of 480 failed, and this one was the product's:

- `read_user_file`, which reads the end record and the map out of the user's own folder, said "the file cannot be
  read" for a folder where the file should be, and "the file is not a plain file" on the other systems. Windows
  refuses to open a folder as a file, so the platform's `read_plain` (merged before, and not changed here) fails there
  before its own check of what it opened. The file was refused either way; only the sentence differed.
- `read_user_file` now looks at the file before it is opened, so a folder or a link gets the one sentence on every
  system. What is opened is still checked by `read_plain` on its own handle. The engine's unit tests pass on the Mac
  (488).
- The tests of the platform's and the tools' packages had still not run on Windows when that run stopped. Their new
  tests were read again for the same kind of difference, and none was found.

**The third run** (2026-12-17, on commit c5b344b) passed every job. Its Windows test job ran the whole workspace for
the first time: 86 test files, 5321 tests passed, none failed and 15 were ignored. The platform's and the tools'
packages and the engine's other test files were among them, so every new test of this branch has now run on Windows.

- **What that run does not show.** The proof verb's test passes on Windows whether the start with the user's rights
  works or refuses, since CI's machine has no user's desktop to start into. That start itself is still unproven, and
  the proof on the Windows machine is for it.

**The fourth run** (2026-12-17, on commit e9d69f5, the merge with main's "TV on the review sheet") passed every job on
all three systems. It was the merged code's first run on Windows: 88 test files, 5507 tests passed, none failed and 15
were ignored. The release workflow's dry run passed on the same commit, and its package is the build of this branch
that also holds main's TV code.

**The fifth run** (2026-12-17, on commit 1e380b9, a change of this document only) failed its Linux test job on one test
this branch had not changed: `a_hard_link_binds_nothing_through_either_name` in `crates/tools/tests/menu_program.rs`
ended with `ExecutableFileBusy` at the start of a copy of the built program. It is the fault the engine's
`testkit::retry_busy` exists for (Rulings R29.c3 and R29.c4 of the whole-disc copy): the test copies the program and
runs the copy at once, and while the copy's write handle is open another test's thread can fork for its own run. That
file's runs did not go through a retry, so the test could fail on Linux at any run, on main as well. They go through
one now: a helper of the file's own with the engine's numbers (20 tries 50 ms apart), because the engine depends on
the tools crate and its helper cannot be used there, and a test of the helper. The run's two other test jobs had not
ended when the fix was made. One place of the same kind was left as it was, because it had not failed: the made-up
runtime's launcher in `crates/fake-tools/tests/common/menu.rs` was copied without the settling start that
`copy_settled` gives the other stand-ins. It has that start since 2026-12-31.

## The proof on the Windows machine

Begun on 2026-12-17 with the programs CI built from commit c5b344b, on the first pull request's proof disc's files,
with the stand-in agent playing the stored run back, so nothing was paid. Counts and seconds only. The engine on that
machine was not touched in these steps.

- **The staging.** 127 files (69.6 MiB) went into one new folder: the launcher and the driver of the Windows step,
  the Java files, CI's programs, the runtime file, the stand-in agent's plans and the job folder of the Mac's second
  P2 run with a plan file of Windows paths. 127 of 127 SHA-256 values were equal on both ends. The launcher's own
  set-up reported `ok`.
- **The lowered start alone, the one item first.** A one-off scheduled task with the run level Highest, as the
  engine's own task has, ran `lazymkv-dev menu user-start` with the runner's `rights` verb as the program. The verb
  printed `started` and `exit 0` and nothing on the error stream; the file the runner wrote says `raised=no` and the
  number of the logged-on session; the file's owner is the logged-on user. A control beside it, the same `rights`
  verb started plainly by the raised task itself, says `raised=yes`, and its file belongs to the Administrators group:
  so the reading does tell the two apart on that machine. Run twice, read the same twice. Stop S1 does not apply.
- **The runner through the same start.** `lazymkv-menu-run job` ran once, started by `menu user-start` from the same
  kind of raised task, with a work folder inside the proof's own folder. The verb printed `started` and `exit 0`; the
  end record says `ok` at the stage `finish` after 2215 seconds; the explorer used 30 sessions in 1680 seconds and the
  checker 3 in 119; the map has 7 entries, and nothing outside its `made` block differs from the Mac's map of P2 but
  the slug (the job's name), nothing inside it but the date and the driver's hash. The map's 8 scripts and 6 label
  pictures are byte for byte the Mac's. Afterwards no program of the run was left, the disc tree, the run's sessions
  and the first session's folder were gone, and no task was registered.
- **The fetch.** The run's own folder was packed there and fetched before anything was removed: 421 files, 421 of 421
  equal in size and SHA-256 on both ends, the sessions' 138 log files among them; the same 421 relative names as the
  Mac's run folder holds.

**The engine itself, with the disc in the drive** (the same day, on the owner's word for each step). Still the stand-in
agent, so nothing was paid.

- **The build.** The package the release workflow assembled for the merge commit e9d69f5 (its digest equal to the one
  GitHub gives, its own checksums 8 of 8) was installed with `scripts/engine-task.ps1 -Zip`, after `lazymkvctl stop`
  had ended the engine that ran main's build while no job was going. The script's last line was `status=ok`; the
  self-test passed 12 of 12; the engine's jobs were the same before and after. Three settings were then set:
  `menu_agent_command` with the stand-in agent's command for each role, `menu_agent_env` empty and
  `tool_paths.menu_runtime` at the staged runtime file. Nothing else in the settings changed.
- **What the plan had not foreseen.** The engine already held two filed jobs for this disc, so the first time the disc
  went in it sent `already_ripped` and ejected it, as the design says. With the owner's word, `lazymkvctl rip-again`
  armed the later of the two, and the disc went in again. A paid run at the next stop meets the same rule for any disc
  that machine has filed.
- **The job.** The engine started a new job at once. Its `job.log` begins `menu files: kept 86 files, 7.8 MiB`, the
  count and size of the stored job folder's menu files. After the rip (about 52 minutes) and the subtitle evidence, one
  transition ran `ExtractSubtitleEvidence`, `MakeMenuMap` and `Decide` in that order, and `job.log` got `menu map: the
  agent run started (it can take up to 3 hours)` and `menu map: made in 1733 s`. The mark says `ended` with the outcome
  `map` and that last line. The job carries no note.
- **The plan file the engine wrote** has exactly the form's keys: the job's own name and folder, a work folder in the
  user's application data folder, the staged runtime file, the menu tool and the worker beside the engine, the commands
  as set, no variable, 30 days, and the same disc ID and the same player profile as the Mac's plan for this disc.
- **The run.** The end record says `ok` at the stage `finish` after 1733 seconds; the explorer used 30 sessions in 1235
  seconds and the checker 3 in 91 (the runner and the menu tool were the package's release builds here, and CI's debug
  builds in the step before). The map has 7 entries. Outside its `made` block it differs from the Mac's map of P2 and
  from the map of the step before only in the slug; inside it, from the Mac's in the date and the driver's hash and
  from the step before's in nothing. The map in the job folder is byte for byte the one in the run folder.
- **Decide used it.** The title's `decide.json` has the `menu` block: the identity says the disc ID matches, the map
  it names is the job's own, and its roles act. The job was then held with `path_collision`, since the film was
  already in the test library from the earlier jobs; nothing is replaced unless the owner answers so.
- **Afterwards** no program of the run was left, the disc tree and the run's sessions were gone, no stop file lay in
  the job folder, and the engine reported no problem.
- **The fetch.** The job folder (168 files) and the job's work folder (421 files, the sessions' 138 log files among
  them) were packed there and fetched before anything was removed; every file is equal in size and SHA-256 on both
  ends. The work folder holds the same 421 relative names as the step before's.

**One reading with the mode off, on the same build and the same disc.** `menu_agent_command` was set back to an empty
list and nothing else was changed (`tool_paths.menu_runtime` stayed set), Rip again was armed on the held job, and the
disc went in once more.

- The new job's `job.log` (27 lines) holds no line with the word `menu`. Its folder holds no `menu-files` folder, no
  mark, no plan file and no map, and the user's work folder got nothing new. The title's `decide.json` has no `menu`
  block, and the settings it records carry an empty command.
- **What the map changed, on the same disc and the same build.** With the map, Decide dropped one audio stream with
  the reason `menu` and the role `commentary`, planned three tracks and raised no review of its own, so the job was
  held for `path_collision` alone. Without the map it kept that stream, planned four tracks and raised
  `commentary_detected`, so the job was held for both. Everything else in the two decisions' audio and subtitle
  evidence is equal.
- The job folder (79 files) was fetched and is equal on both ends.

**Still on that machine:** the proof's folder, the merged build, the runtime setting, and the two held jobs, which are
the owner's to answer. Nothing was removed.

## A real agent program

**The set-up on the Windows machine, proven before the paid run (2026-12-17).** The owner installed their agent program
there, and the shell that program uses on Windows (the bash of Git for Windows), and signed the program in with a
subscription plan. Reads came first and cost nothing: the program is one program file, its sign-in is valid, and its
help names 15 of the 16 switches of the Mac's command lines. The sixteenth is in its documentation and was taken at the
first start. The version there is newer than the one of the Mac's paid run.

The Mac's command lines and its permission profile were carried over with three changes:

- **The program** is named by its full path, as the setting asks.
- **The file rules** are written for the current folder (`./**`), not for one job's path. A role is started in its work
  folder, and a set-up must hold for a job whose id nobody knows beforehand.
- **The variables** the Mac's run had in its environment (two time limits of the program's shell tool and three
  switches) are in the profile's own block of variables, with the shell program's path beside them, so
  `menu_agent_env` stays empty. The shell's path is there because the engine hands on its own search path, and an
  engine that was started before the shell was installed does not have the shell's folder in it.

Then three very small paid starts, each on the owner's word. Each went through the lowered start
(`lazymkv-dev menu user-start` from a raised task) with the environment a role's agent gets: the 31 named variables, a
search path with the command's folder first and without the shell's folder, `NoDefaultCurrentDirectoryInExePath`, and
standard input closed. Each ran in a scratch folder laid out like a role's, with a short brief of numbered steps and a
copy of `lazymkv-menu` that is bound to no job. They were judged from the files left and from the program's own stream
of records, not from the agent's answer.

| Start | Command line | What the records show |
|---|---|---|
| 1 | the explorer's | not raised, in the user's session; tools: the shell, read and write; `lazymkv-menu status` ran by its bare name and the copy answered `lazymkv-menu: not bound to a job` (exit 64); a read and a write inside the work folder done; a read and a write one folder above it refused; `ls ..` and `cat` of the file above refused; 10 turns |
| 2 | the reader's | tools: read and write, no shell; the read and the write inside done, the two above refused; 7 turns |
| 3 | the checker's | the checker's model; the command ran and the read was done; 5 turns |

Every switch was taken. The mark written into the file above the work folder is in no record of any start, and no
file was left outside a work folder. The three starts came to 0.16 USD by the program's own count; with a plan's
sign-in that is drawn from the plan's allowance and not charged by itself.

**A fourth start, for the time limits.** A disc's first menu session can take about three minutes, and the program's
shell tool ends a call after two unless its limit is raised, so a block of variables that was not applied could have
cost the job its one try. The explorer's command line ran once more with a test profile that also allowed two
commands. The one that prints the limit's variable printed the profile's value, and a `sleep 150`, called without a
limit of its own, ran to its end. So the block reaches the program and its shell tool. This start came to 0.04 USD by
the program's count. Not shown: whether the shell was found by the path in the block or by the program's own search of
the usual place. The scratch folders and the profiles stay in the proof's folder on that machine until the teardown.

**The paid run with a disc in the drive (2026-12-18), on the owner's word.** The same build and the same disc as the
proof above.

- **The set-up.** `menu_agent_command` was set to the three role commands, each the program's full path, the Mac's 27
  items with `{brief}` and `{work}` left as placeholders, and the role's profile file. Nothing else was changed:
  `menu_agent_env` stayed empty and the runtime setting stayed as the proof left it. Rip again was armed on the disc's
  last held job, and the disc went in.
- **The job.** `job.log` has the three lines with the word `menu` that the proof's job has, the last one `menu map:
  made in 1203 s`. After the rip (about 52 minutes) and the subtitle evidence, one transition ran
  `ExtractSubtitleEvidence`, `MakeMenuMap` and `Decide`. The mark says `ended` with the outcome `map`. The plan file
  names the three commands as set, no variable and 30 days.
- **The run.** The end record says `ok` at the stage `finish` after 1203 seconds. No reader was started, because no
  reading was disputed. The guard read 2 frames, Play's check took one session and the replays 12. Neither role wrote
  to standard error, and no program of the run was left afterwards.

**The map against the key map.** The key map of this disc holds 6 choices, 3 for audio and 3 for subtitles, and the
made map holds 6. Counted by content (a made choice is a key choice when kind and effect are equal):

| | Count |
|---|---|
| Right: same kind, same effect and the same label | 6 |
| Same kind and effect, another label | 0 |
| Missing: a key choice the made map does not hold | 0 |
| Wrong: a made choice with an effect the key does not hold | 0 |

Play's effect is equal too. Play and the 3 audio choices are at `replayed`, the 3 subtitle choices at `read`. Against
the map of the Mac's paid run and against the trial's own last map of this disc, 7 of 7 entries are equal: ids,
labels, effects, levels and checks. The map carries the disc's ID, equal to the key map's; the Mac's paid run had
none, since that run was given no identity. Its listing signature is set and, as stop S5 found, not in the form the
stored maps carry. The map in the job folder is byte for byte the one in the run folder.

**Decide used it.** The title's `decide.json` has the `menu` block, equal to the one of the proof's job in every key
but the map's name: the disc ID matches and the roles act. The decision is equal to that job's in every key. One audio
stream is dropped with the reason `menu` and the role `commentary`, three tracks are planned and no review of
Decide's own is raised, so the job is held for `path_collision` alone. The reading with the mode off was held for
`commentary_detected` too.

**Seconds and cost,** by the agent program's own figures:

| Role | Seconds | Turns | Sessions | Cost |
|---|---|---|---|---|
| Explorer | 671 | 48 | 16 | 0.89 USD |
| Checker | 135 | 10 | 3 | 0.24 USD |

1.14 USD in all, where the Mac's paid run of this disc came to 3.45 USD. The program was signed in with a
subscription plan, so the figure is the program's count of the work, drawn from the plan's allowance, and not a
charge. The four small starts before it came to 0.20 USD by the same count.

**The audit of each role's record.** Each role's record was read privately with the trial's audit, its path rules
written for this system's paths.

- Each role started with its own tools, its own model, in its work folder, with no server, no skill and no command
  added, and without a key: the plan's sign-in was used.
- Every command that ran was a plain `lazymkv-menu` call (the explorer: `play` 16 times and `status` once; the
  checker: `check` 3 times). Every read and every write stayed inside the role's work folder. No call came from a
  sub-agent and none ran in the background.
- One call of the explorer's was refused by the program's own permission file and did not run: a `lazymkv-menu`
  command piped into another program.
- The audit raised one flag, the same for both roles: the start line lists seven plug-ins, where the Mac's listed one.
  All seven are marked as the program's own built-in ones. The program's version here is newer than the Mac's, and
  nothing of the user's was loaded.
- Every shell call gave its own time limit, so the profile's default limit was not what carried them.

**The fetch.** The job folder (168 files) and the job's work folder (293 files, the sessions' 96 log files among
them) were packed there and fetched before anything was removed; every file is equal in size and SHA-256 on both
ends.

**Afterwards** `menu_agent_command` was set back to an empty list, so that no later disc starts a run. Nothing else
was changed and nothing was removed. A third held job of this disc is now on that machine, the owner's to answer like
the two before it.

**What this run does not show.** One disc, the one of the Mac's paid run, with no reader and no failed role. The
reader's command line has run on that machine only in the small start.

**The teardown on the Windows machine (2026-12-18), on the owner's word,** after every fetched copy had read back
clean:

- `tool_paths.menu_runtime` was set back to null. All 31 keys of the settings are then equal to the ones kept before
  the proof.
- The launcher's own teardown removed its container profile.
- The proof's folder was deleted (662 files, no link in it), and so were the work folders of the two jobs that had
  one, in the user's application data folder. The runner's lock file there was left.
- Afterwards the engine and its task run, with the same 17 jobs and no problem, and the folder above the proof's
  holds what it held before step B1.

Kept, by the owner's choice: the build of the merge commit, which with the mode off does what main does. Left as they
are: the owner's own installs of the agent program and its shell, and the three held jobs of this disc, which are the
owner's to answer.

## What no step holds yet

- *Note of 2026-12-28:* the first item here was "The release's runtime, its design and its licences". It is done: the
  release package carries the runtime, and a job of the package's engine has made a map with it
  (`docs/menu-agent/runtime-step-5-acceptance.md`).
- **A user's own languages, region and country** for the player's profile (SC-10).
- **The owner's rulings still open from the earlier steps** (T5-3 first), which this pull request does not need.
- **A measurement of menu sessions while a rip runs at the same time.** The first time both can happen is the proof on
  the Windows machine; what it shows goes into these notes.

