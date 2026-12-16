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
  work when its own rights are raised.
- **The engine's step** (`lazymkv-engine::menu_map`): the gates, the mark, the plan file, the start, the wait, the
  stop, the read-back of the end record and the map, the `job.log` lines and the note (SC-5 to SC-9, SC-14, SC-15).
- **Decide reads the job's map** (`file_phase::job_menu`, `title_doc`) on both of its input builders, and the relay
  hands a relayed `decide` the job's map as `--menu` (SC-19).
- **The listing signature** from a job's `files.json` (`menu_run::tree::listing_sig`, SC-12) and the named variables
  (`job::named_env`, question 2).
- **The verb `lazymkv-dev menu user-start`**, which starts a program the way the engine starts the runner, for the proof
  on the Windows machine, and a release that holds the menu tool and the runner (SC-22).
- **The tests with the stand-ins** (`fake-tools`): a whole job with the mode on, from the disc's arrival to filing,
  with a stand-in runtime, `fake-agent`, `fake-menu-command` and `fake-menu-run` (the runner's body started as a
  program that always counts its rights as not raised).
- **The documents**: these notes, `agent-harness.md`, `menu-command.md`, and dated amendments to the design (8.3, 8.6,
  8.8, 9), the settings' part 14 and the phase 2 engine design's table of a job folder's files.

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

## What this pull request does not hold

- **The runtime in a release** (question 4): nothing is built, pinned or shipped; the two versions a map's `made`
  block lacks (SA-18 of the first pull request) come with it.
- **A second try for a job** (SC-6). A run cut short, or failed by a passing fault, costs that job's map.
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
  raised rights` and writes no end record, since it has made no folder. The program is a few lines around one library
  function (SD-6). If wrong: one more program to ship and keep in step with the engine; both are built from one commit
  and the plan file carries a form name that both check (`lazymkv menu agent job v1`).
- **SC-2 (how the runner is started lowered).** As written, with details the ruling did not give. The desktop shell's
  window gives its process; the engine opens that process with the right to create a child and read its token, reads the
  token from the opened handle (not by looking the process up again, which could meet a reused process number), and
  refuses unless it is the engine's own user, in the engine's session and not raised (`no desktop of the user was
  found`, `the desktop belongs to another user or session`, `the desktop's own program has raised rights`, or `the
  start failed: <kind>` for a failing call of the system). The runner is created suspended with that parent, no
  inherited handle, no window, the program's folder as its current folder and an environment block made of the
  engine's own variables that the process guard's list of system names keeps, plus the named variables (SC-16). Its own
  token is checked the same way, then it is put into a Job Object of the engine's that ends it when the engine's last
  handle closes (and that shows no fault dialog), and resumed. A failure after the process exists ends it before the
  error is returned. The program path must be Unicode and a double quote in it is refused. `process_is_raised` counts
  an unreadable token as raised. The code of this start was written on a Mac and compiled by no compiler that could see
  it (see the known limits); the proof on the Windows machine is the first test of it. If wrong: the next ways are the
  shell's token with `CreateProcessWithTokenW` (needs the Secondary Logon service) and a task of the Task Scheduler.
- **SC-3 (files, not pipes).** As written. The engine writes the plan file `menu-agent-plan.json` and, to end a run,
  the stop file `menu-agent.stop`, both in the job folder; the runner writes `end.json` in its own folder. The runner
  looks for the stop file every 500 milliseconds; the engine looks at the runner, its cancel and the clock every 250.
  The runner's printed lines are read by nobody.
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
  (`Identity::Matches`). An end record whose stage is not a stage word the runner or the run knows is refused by the
  reader, so it counts as no end record. What reaches `job.log` from these files is only the stage word and a sentence
  of printable ASCII of at most 200 characters (else `(a reason that cannot be shown)`); the map's first problem goes
  through the same filter (SD-10). If wrong: see the known limits
  on a swap between the check and the read.
- **SC-6 (one start for a job, ever).** As written. The mark `menu-agent.json` is written before the runner is started
  and rewritten, ended, with the outcome `map` or `no_map`, at every end the step reaches. A job whose mark is `ended`
  does nothing and writes no line; a job whose mark is `started`, or does not read (SD-10), gets the line `an earlier
  run for this job was cut short and is not started again`, its mark is ended as `no_map` and the note is set. A gate
  that fails writes no mark, so a job that is run again after the setting was mended can still be started. A cancel
  leaves the mark `started`, so a retry of that job says `cut short`. If wrong: a restart of the machine in the middle
  of a run loses the map for that disc.
- **SC-7 (the gates).** As written, in this order: the mode is on; the job has no mark; the job kept its menu files;
  the job has a disc ID (a blank one is none); a runtime is named; the runner, the menu tool and the worker are files
  beside the engine and not writable by the user (SD-2); the command passes `AgentCommands::check`; HOME is known. Then
  the one-run-at-a-time lock is taken. A gate's line is one sentence of the table below. No gate becomes a settings
  problem. If wrong: a mistyped setting shows only at the next disc, as a line and the note.
- **SC-8 (what the job says).** As written, with two additions. Every line starts `menu map: `. A run writes the start
  line and one line for its end; a gate writes one. The note `menu_map_not_used` carries the whole line as its detail
  (SD-5). The additions are the line of the variables not handed on (SD-4) and the lines Decide writes when it cannot
  read a map (SD-8 and the table).
- **SC-9 (no note without menu files).** As written: a job without a `menu-files` folder gets the line `menu map: not
  made: the job kept no menu files` and no note and no mark.
- **SC-10 (the profile).** As written: region `A`, country `us` and `eng` for the menu, the audio and the subtitles, as
  one function of the engine's step. If wrong: a disc whose menu differs by region or language is explored as an
  American English player sees it.
- **SC-11 (the names).** As written: the slug, the disc tree's name and the run's job name are the job's ID. Addition
  from the build: the runner refuses an ID that is not a plain name, or whose first session's name (`<ID>.first`) would
  not be one, which is an ID of more than 58 characters, with `the job's name is refused`.
- **SC-12 (the listing signature).** As written, in one of the plain variants: one `path|size` line for every file of
  the job's `files.json`, the lines sorted by their bytes, each ended by a line feed, SHA-256 as lower-case hex. The
  comparison with a key map's signature for the same listing, and the choice of another variant if it differs (stop
  S5), is the proof on the Mac's ("The proofs on the Mac"); it has not been made.
- **SC-13 (a first session before the agent).** As written: one session of 60 seconds, `<ID>.first/s1`, with the script
  `wait 3000` then `state`; it counts when it ran and left no process, and its folder is removed whatever its end. A
  failure ends the job at stage `first-session` with `the menu runtime did not play a first session`, and no agent is
  started. A stop during the first session ends it the same way (see the known limits).
- **SC-14 (one agent run at a time).** As written. The engine's lock is part of the seam and is shared by every job of
  the engine; a job waiting for it looks at its cancel twice a second and writes nothing when cancelled. A lock that
  was poisoned by a panic is taken as free. The runner also holds `HOME/run.lock` for the whole job; a second runner
  ends at stage `plan` with `another agent run is going` and writes no end record.
- **SC-15 (the time stops).** As written. The first pull request's constants stand; the engine gives the runner
  14,400 seconds, then writes the stop file, waits 20 seconds and ends the runner's Job Object. A cancel does the same
  at once. The step then ends with the line `the run did not end in its time` (limit) or nothing (cancel).
- **SC-16 (the settings).** As written. `menu_agent_command` as a list or an object (`explorer` required; `checker`
  and `reader` optional; another key is refused). The settings' own check covers the explorer's first item; the other
  roles' commands are checked by `AgentCommands::check` at the gate. `menu_agent_env` is not checked by the settings
  (SD-1); its names are filtered when the run starts (SD-4).
- **SC-17 (the mirror).** As written: the tuning mirror skips `menu-agent-plan.json` and `menu-agent.stop` and copies
  `menu-agent.json` and `menu-map.json` like any other file of the job.
- **SC-18 (the example).** As written: a made-up example in `agent-harness.md`.
- **SC-19 (Decide).** As written, with the particulars of SD-8. `title_doc` reads `<job folder>/menu-map.json` once its
  inputs are built, on the engine's own path and on the read-back path after a restart, so every re-render of a title
  uses the same map. A map that does not read leaves the menu out, writes one `menu map: not used: ` line for each
  problem line and sets the note with `the job's menu map does not read`. A map that reads leaves the note as it is. No
  file: no line, no note.
- **SC-20 (what is kept).** As written. The run copies its sessions' logs into its run folder and removes its session
  folders (the first pull request's rule). The runner removes the disc tree at every end it reaches after the tree was
  made, removes what an earlier runner of this HOME left under the runtime's root, and removes the run folders of jobs
  older than `retention_days` (a job's age is its newest file's age). Only a folder the runner marked is handled (SD-7).
- **SC-21 (other systems).** As written: where the engine is not raised, the runner is started through the process guard
  with the engine's environment and the named variables added, and it reads its streams to nowhere (SD-3). The agent
  inherits the runner's environment as it does today (SB-8 of the first pull request).
- **SC-22 (the release).** As written: `lazymkv-menu.exe` and `lazymkv-menu-run.exe` join the release's `bin` folder,
  which now holds five programs, and CI keeps the runner's build with the others it keeps.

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
  adds `--menu <job folder>/menu-map.json` only to `decide` words, only when the file exists and only when the caller
  named no `--menu`; `plan` takes no `--menu` and gets none.
- **SD-9 (the runtime changed).** A changed runtime file ends the job with the fixed sentence `the runtime's files
  changed` (no file name in the record). The clean-up of older runs happens after the runtime file is read (it needs the
  root), under the lock and before the runtime's files are checked; a runtime file that does not read prunes nothing.
- **SD-10 (the mark that does not read).** A mark that is present but does not read counts as started: the "cut short"
  line, no second start. The first problem of a map that does not read goes through the same filter as the end record's
  reason before it reaches `job.log`. The engine's configuration gained the two programs' paths (`menu_run`, `menu`), so
  the step finds them beside the engine.
- **SD-11 (the verb's failed wait).** `lazymkv-dev menu user-start`: a wait that fails prints `the wait failed: <kind>`
  after the verb's own prefix and exits 2.
- **SD-12 (plan corrections).** The stand-ins' package is `fake-tools`, not `lazymkv-fake-tools`; and no formatter or
  linter runs anywhere for this repository, so the layout is kept by hand.

## What the step writes

### The `job.log` lines and the note

Every line of the engine's step starts `menu map: `. The reasons after `menu map: not made: ` are fixed sentences; the
only parts taken from another place are named in the table, and are shown only as printable ASCII (stage words are
from the runner's own list).

| Line | When | Note |
|---|---|---|
| `menu map: not made: the job kept no menu files` | the job has no `menu-files` folder | none |
| `menu map: not made: an earlier run for this job was cut short and is not started again` | the job has a mark that is not `ended` (or does not read) | set |
| `menu map: not made: the disc has no disc ID, so no map could act` | no disc ID, or a blank one | set |
| `menu map: not made: no menu runtime is named (tool_paths.menu_runtime)` | `tool_paths.menu_runtime` is empty or blank | set |
| `menu map: not made: lazymkv-menu-run is not beside the engine` (also `lazymkv-menu`, `lazymkv-ocr`) | the first of the three that is not a file | set |
| `menu map: not made: lazymkv-menu-run can be changed without administrator rights` (also `lazymkv-menu`, `lazymkv-ocr`) | the first of the three whose file or folder the user can write | set |
| `menu map: not made: the agent command is refused: <sentence>` | `AgentCommands::check` refuses the command; the sentence is its own | set |
| `menu map: not made: the user's own folder is not known` | HOME is not known | set |
| `menu map: not made: the job folder cannot be written` | the mark, the plan file or the map cannot be written into the job folder | set |
| `menu map: variables not handed on: <names>` | names of `menu_agent_env` were left out (SD-4); written once, before the start | none |
| `menu map: not made: <the start's sentence>` | the runner could not be started: `no desktop of the user was found`, `the desktop belongs to another user or session`, `the desktop's own program has raised rights`, or `the start failed: <kind>` | set |
| `menu map: the agent run started (it can take up to 3 hours)` | the runner was started | none |
| `menu map: not made: the run did not end in its time` | the runner did not end within 14,400 seconds | set |
| `menu map: not made: the run left no end record` | `end.json` is missing, not a plain file below HOME, over 64 KiB or not of its form | set |
| `menu map: not made: <stage>: <reason>` | the end record says the run failed; `<stage>` is one of the stage words below (a record with another stage counts as no end record); `<reason>` is the record's sentence, else `(a reason that cannot be shown)` | set |
| `menu map: not made: the run's map does not read: <problem>` | the map is missing, over its limit, not a plain file, not UTF-8 or refused by the format's reader (its first problem) | set |
| `menu map: not made: the run's map names another disc` | the map reads but names another disc ID | set |
| `menu map: made in <n> s` | the map was put into the job folder; `<n>` is the seconds the wait took | removed |
| `menu map: not used: <line>` | written by Decide, once for each problem line of a job map that does not read | set, with `the job's menu map does not read` |

The note is set by the line, with the whole line as its detail, except for the two lines written by Decide, where the
detail is the sentence in the last row. Nothing is written when the mode is off (no line, no note, no mark), when the
job has an ended mark, and when a cancel ends the step (the start line, if it was written, stays).

The stage words an end record may hold are `runtime`, `tree`, `first-session`, `clean-up` and the run's own:
`prepare`, `explore`, `select`, `check`, `third-reading`, `guard`, `confirm`, `replay` and `finish`. The reasons are the
fixed sentences of `menu-command.md` and of the runner's section there. The stages `rights` and `plan` never write an
end record (the runner ends with exit code 2 and nothing in `end.json`), so `end.json` never holds them.

### The files

In the job folder, written by the engine:

| File | What |
|---|---|
| `menu-agent.json` | The mark: `form` `lazymkv menu agent step v1`, `state` (`started` or `ended`), `outcome` (`map`, `no_map` or null), `line` (the last line the step wrote), `started` and `ended` in seconds since 1970. Written before the runner is started and again at the end |
| `menu-agent-plan.json` | The plan: `form` `lazymkv menu agent job v1` and exactly the keys `job`, `job_dir`, `home`, `runtime`, `disc_id_sha1`, `date`, `commands`, `env`, `menu`, `worker`, `keep_days`, `profile`. It holds the user's command line and the names of the variables, never a value. It stays in the job folder after the run; the tuning mirror does not copy it |
| `menu-agent.stop` | The text `stop`, written to ask the runner to end. The engine removes one left from earlier before it starts a run; the mirror does not copy it |
| `menu-map.json` | The map, copied from the run folder once it passed the checks of SC-5; Decide reads it |

In the runner's work folder HOME (`%LOCALAPPDATA%\lazymkv\menu-agent`, or `<data folder>/menu-agent` where the engine
is not raised), written by the runner with the user's rights:

| Path | What |
|---|---|
| `run.lock` | The lock of the runner, held for the whole of a job |
| `<job>/runner.json` | The runner's mark of the folder: `form` `lazymkv menu agent job folder v1` and the job's name |
| `<job>/end.json` | The end record, written last: `form` `lazymkv menu agent job end v1`, `ok`, `stage`, `reason` and `seconds` |
| `<job>/run/` | The run folder of the first pull request (`menu-command.md`, "The run folder"): `run.json`, `map/`, the roles' folders, `guard/` and `sessions/`. It is kept `retention_days` after its newest file and then removed by the next runner |

Under the runtime's root, made and removed by the runner: `disc/<job>` (the disc tree, removed at every end it reaches),
`disc/<job>.lazymkv-new` (the tree while it is made), `run/<job>.first` (the first session, removed whatever its end)
and `run/<job>` (the sessions, removed after their logs are copied unless a process was left, as in the first pull
request).

## Known limits

Each is true of the code as built; some may be closed by the fixes that follow the whole-branch review, which then edits
this list.

- A stop during the first session is recorded as a runtime fault (`the menu runtime did not play a first session`), not
  as a stop.
- A runner killed while it makes the tree leaves the part folder `ROOT/disc/<job>.lazymkv-new`; no clean-up removes it.
- Sessions a run keeps on purpose (a process was left running) stay under `ROOT/run/<job>` after the job's folder in
  HOME has aged out.
- If the runner cannot be ended (the kill fails or the wait never returns), the step waits for ever and holds the
  one-run-at-a-time lock.
- Restart windows. An engine that dies after it copied the map but before it ended its mark says "not made" while the
  map is used. One that dies after the runner left its end record but before the read-back says "cut short" and the map
  is never read.
- The engine looks at the folders on the way to the end record and the map and opens the file afterwards. In between,
  the user's own account could swap a folder for a link. What that gains is small: a plain file's bytes go only through
  the end record's or the map's reader, and at most 200 printable characters of a sentence reach `job.log`.
- A crash between making a job's folder in HOME and writing its mark leaves an empty unmarked folder that blocks that
  job's name for the runner (`a folder of this job exists already`).
- The test for a repeated name of `menu_agent_env` ignores ASCII case, so on a system whose variables are
  case-sensitive, of two names that differ only in case the second is left out.
- A job that waits for its agent holds its place in the file phase. With `file_phase_concurrency` at its default of 1,
  every other job's file phase waits behind it, up to the disc's time stop; rips of other discs go on.
- The plan file, which holds the user's command line, stays in the job folder, which the user's own account can read but
  not write; it is kept out of the tuning mirror only.
- The Windows code of the start with the user's rights, of the token's session and of the programs' paths has been
  compiled by no compiler that could see it while it was written; CI's Windows build compiles it first and the proof on
  the Windows machine is the first run of it.

## The proofs on the Mac

Not run yet.

## The whole-branch review

Not run yet.

## The proof on the Windows machine

Not run yet.

## A real agent program

Not run yet.

## What no step holds yet

- **The release's runtime**, its design and its licences.
- **A user's own languages, region and country** for the player's profile (SC-10).
- **The owner's rulings still open from the earlier steps** (T5-3 first), which this pull request does not need.
- **A measurement of menu sessions while a rip runs at the same time.** The first time both can happen is the proof on
  the Windows machine; what it shows goes into these notes.

