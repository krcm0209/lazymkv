# Agent Mode Step 5, Pull Request 1: Starting The Agent — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv can make one disc's menu map from start to end with a user's agent program: it starts the program
once for each role, waits for it safely, checks its answer, runs the builder's stages in their order with the guard's
text recognition and the replays, and leaves a map folder and a short record. One developer verb puts this to work
on a stored disc tree; the engine is not touched.

**Architecture:** One new module, `lazymkv-tools::menu_agent`, beside `menu_build` (the map builder) and `menu_run`
(the session tool). It owns the user's command line, one role's start and end, the reader's work folder, the guard's
frames and the stages in order. Three small changes feed it: the builder's `build_all` is split into stages that keep
their state between calls (FR-1), the binding moves from the developer verb into `menu_run` as a library call, and the
`lazymkv-ocr` worker gains a second form that reads whole menu frames (MB-8). The proofs use a stand-in agent that
plays a stored run back, so the whole chain runs on real discs before any paid agent run.

**Tech Stack:** Rust (the workspace's pinned toolchain), `serde_json`, `png`, and the crates the worker already has.
No new crate and no change to `Cargo.lock`. The trial's Python only as the reference, and privately for the proofs.

**Spec:** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, part 12 "Step 5" with parts 8.2 (item 5),
8.3, 8.5 to 8.8, 9, 10 and 11, and the calls AM-4, AD-3, AD-4, AD-5, AD-8, AD-9, AD-16, AD-21. What step 4 hands
over is in `docs/menu-agent/step-4-session-tool.md` ("What this pull request does not hold", "Known limits") and
`docs/menu-agent/step-4-map-builder.md` (FR-1, FR-2, FR-14, MB-7, MB-8). The command and the three verbs that exist
are in `docs/menu-agent/menu-command.md`.

**The reference:** the trial's runner, frozen on the local branch `claude/agent-mode-trial` (never pushed):
`experiments/menu-spike/agentmode/{runner,agent,guard,forms,tool}.py` and their tests. The code is written anew.
Where this plan gives a rule, a name or a limit, the plan decides; where it is silent, the reference does.

## Six questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it. Questions 4 and 5 are asked
again at their stops, because each spends something of yours.

1. **At which priority does the agent's process tree run?** The design (part 8.6) says below normal. Step 4 measured
   every session at normal priority and left the matter to step 5, with the warning that a lower priority may lose
   key presses (ST-14). On Windows a child takes a below-normal priority from its parent, so a below-normal agent
   means below-normal menu sessions, which nothing has measured. Recommended: normal priority in this pull request.
   Cost: while a role runs, a menu session uses one core at the same priority as a rip. The other answer, below
   normal as the design says, costs a measurement first (the 340 entries replayed again under load) and, when key
   presses are lost, maps in which nothing is confirmed.
2. **Which time stops?** The design wants one for each role and one for the disc, set from measured numbers (part
   8.7). Measured: an explorer 19 to 32 minutes, a whole disc 24 to 70 minutes. Recommended: explorer 90 minutes,
   checker 60, reader 15, the whole disc 3 hours, as constants that step 5's second pull request may turn into a
   setting. Cost: a job whose agent hangs waits up to 3 hours before it is decided as today. Tighter stops (say 45,
   30, 10 and 90 minutes) cut that wait in half and will end a slow but working agent on the largest discs.
3. **What happens when a role fails?** Recommended: the run ends as failed, no map is handed over, and nothing is
   started a second time (the design leaves a second start after an outside fault open, AD-16; the trial needed none
   in its counted runs, and plain code cannot tell an outside fault from another agent program's output). Cost: one
   passing fault of the agent program, or a reader that hangs, costs that disc's map, and the job is decided as
   today. The other answer, one more start of a role that ended without an answer, doubles the worst-case wait and
   the tokens of that role.
4. **How many paid agent runs on the Mac?** Recommended: one, on the trial's first disc, after the free proofs
   passed: about 40 minutes and about 5 USD of your tokens. It is the only step that shows three real roles started
   by the new code. Then you decide whether three more discs follow (about 15 USD, 3 hours: one that needs the
   reader, one that ends without a role choice, the largest). All 13 discs would be about 90 USD and 11 hours, and
   step 5's acceptance on real discs comes anyway. No paid run at all leaves the first real start to the second pull
   request.
5. **Is there a proof on the mini PC in this pull request?** Recommended: yes, one disc, with the stand-in agent
   playing the Mac's run back, so nothing is paid and no agent program is installed there. It shows the Windows code
   (the Job Object around the agent, the search path, the worker under its memory limit, the removal of session
   folders) on a real disc before the engine is in the way. Cost: the runtime staged again from the Mac, the
   launcher's set-up run again, you logged on at the desktop, about 2 hours of the machine. The other answers: none
   until the second pull request (Windows faults are found late, behind the engine), or a real agent there (needs an
   agent program installed and signed in on the mini PC: a download and steps of yours).
6. **When is the runtime in the release designed?** The launcher and the driver exist only as hand-built programs,
   and no user can get them. This pull request does not need the answer: it reads a runtime file that the proofs
   write by hand. Recommended: a design of its own (what is built in CI, how it is signed and installed, who writes
   the runtime file, which Java it accepts), started when this pull request's Mac proof has passed, and approved
   before the second pull request is planned. Cost: one more design round before agent mode can ship. The other
   answer, the second pull request first with a hand-installed runtime, lets you accept the mode on your own
   machine sooner and leaves the mode unusable for anyone else until the design is done.

## What needs your yes, and when

Approving this plan approves the build on the Mac, the free proofs (P1 and P2) and the whole-branch review (Tasks 0
to 10 and the first steps of Task 11). It does not approve a paid run, a push, a pull request, a download or
anything on the mini PC. Each is asked at its stop.

**On the Mac (with the plan's approval):**

- **M1.** Files only in the worktree, under `~/lazymkv-menu-spike/out/agent-mode-start-agent/` (run folders, the
  played-back plans, the fetched logs) and under the session tool's proof root
  `~/lazymkv-menu-spike/out/agent-mode-session-tool/run/` (session folders, which the new code removes itself).
  Under 6 GiB at any time; the Mac has 23 GiB free. Removed only on your word.
- **M2.** One release build of the worker on the Mac (offline, from the crates already there).
- No download, no install, no change to the Rust toolchain.

**Asked at stop M (after P1, P2 and the whole-branch review):** the one paid run of question 4, with the agent
program and the clean profile the trial used.

**Asked at stop A (after the Mac proofs), each by name:** push the branch; open a draft
pull request; download the four programs CI built for Windows from that run (A3).

**Asked at stop B (before anything on the mini PC).** The earlier folder was deleted on 2026-12-15, so everything is
staged anew. B2 and B3 are each asked by name; a yes to the list as a whole is not taken as a yes to them.

- **B1.** Reads: free space, a pending restart, running programs, the installed Java, whether anything is left of
  the earlier folder.
- **B2.** Staging from the Mac into a new folder `WROOT`: the launcher and the driver as the Windows step built
  them, the Java files, the tree of one disc, CI's four programs, the runtime file, the stand-in agent's plans and
  the Mac's map of that disc (one disc's scripts, answers and map, which are private) and the agent file. Every
  file's SHA-256 is compared on both ends.
- **B3.** The launcher's own set-up, run again in the logged-on session with raised rights: it makes the container
  profile and the container's access entries inside `WROOT`. Both stay until B8.
- **B4.** A scheduled task in the logged-on session, made and deleted for each run (two runs).
- **B5.** Processes: `lazymkv-dev`, the stand-in agent, `lazymkv-menu`, the launcher, the driver with the installed
  Java, the worker. About 2 hours, one core, up to about 364 MiB a session and up to 2 GiB for the worker.
- **B6.** The first run keeps its session folders. Its sessions' own logs and its run folder are fetched to the Mac
  and compared there (sizes and SHA-256 on both ends). This is its own step and it comes before B7 and B8.
- **B7.** The second run (a new job name) removes its own session folders, after it copied their logs into its run
  folder and compared them. Its run folder is fetched and compared the same way.
- **B8.** Only after B6 and B7 read back clean: the launcher's own teardown and `WROOT` deleted. If a fetch does not
  read back clean, nothing is deleted and you are asked.
- Not touched: the engine and its task, the folder the engine runs from, MakeMKV, Java, `PATH`, the firewall, any
  setting. No cargo on the mini PC.
- Needed from you: to be logged on at the mini PC's desktop for the runs, and a time when no job runs.

## What was found while planning

- **The builder's stages are all public already.** `build_all` only wires them and carries a few values between
  them; the explorer's label shots live in memory only. The split (FR-1) is a type that holds those values.
- **Play is not the checker's.** The trial's runner checked Play itself, with no agent, and the builder expects that
  session as `play/v-play-K`.
- **Nothing writes a role's output to a file with a bound.** `launch` keeps the last 8 MiB in memory; the recorder
  for tools writes files without a bound.
- **On Unix the process guard ends only the direct child.** A helper an agent started outlives it. On Windows the
  Job Object ends the whole tree. The state's mark and the wait after a role cover a session in flight on both.
- **On Windows a started process gets 31 named variables and nothing else.** An agent program that takes its key
  from a variable of the user's does not get it; one that keeps its login in the profile folder does.
- **On Windows `cmd.exe` looks in the current folder before the search path.** The agent's current folder is its
  work folder, which it writes. A bare `lazymkv-menu` could then mean a file the agent made (SA-9).
- **The worker has one command line and its driver is frozen** since the OCR trial. The frame form is a second entry
  beside it; the subtitle path does not change by a byte.
- **A debug build of the worker is too slow for a proof.** The proofs use a release build.
- **A test in `fake-tools` cannot reach the built `lazymkv-menu`.** Cargo gives a test only its own package's
  programs. The stand-in command is the same source file, built a second time under another name (SA-17).
- **The engine runs with raised rights on Windows.** A program it starts inherits them, and the design says the
  agent runs with the user's own rights (part 11). This pull request starts nothing from the engine; the point is
  listed under "What no step holds yet" for the second pull request.
- **The trial's check that the agent kept to its one command read one agent program's own record.** Plain code
  cannot do that for any agent program (AM-4, AD-21). What lazymkv can do for every program is listed in SA-8.
- **Numbers to expect:** a session about 40 s on both machines; a disc 24 to 70 minutes with real agents; the
  guard's frames about 2 a disc.

## Global Constraints

- The repository is public: no disc title, person's name, host, share, user name or machine path of the owner's in
  any committed file, commit message or pull request text. A disc is `disc-NN` or nothing; the mini PC's folder is
  `WROOT`. The owner's data under `~/lazymkv-menu-spike/` is only read, and never listed plainly (file names hold
  titles; a masking script and `names.json` are used); writing is allowed only in the two places of M1. Nothing of
  it is copied into the repository.
- **Every test's data is made up.** No line of a stored log, no script, no label, no reading and no file name of a
  real disc goes into a test, a fixture, a comment or a document. A test's label is a role word or a made-up word.
- **What may be printed or recorded.** The new code prints and writes into `run.json` only ids, counts, numbers,
  stage words and fixed sentences: never a label, a reading, a log line, a recognised line or an agent's output.
  Recognised text goes only into the guard's own file in the run folder; an agent's output only into the role's
  two output files. Nothing reads those back but the guard's parser.
- Commits are signed with the owner's key through the global git config, as `krcm0209
  <17315774+krcm0209@users.noreply.github.com>`; never `--no-gpg-sign` or `--no-verify`; no agent attribution in a
  commit or in pull request text. `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` must show `G`.
- Nothing is pushed, no pull request is opened, nothing is downloaded and no paid agent run is started without the
  owner's word at its stop. Nothing is run on, written to or changed on the mini PC without the owner's yes to the
  list above; only the controller runs anything there.
- **A proof fetches its sessions' own logs before any of its folders are deleted** (the owner's rule of
  2026-12-15), as its own step with a read-back, before any teardown.
- **One item first.** Every proof runs one disc, shows its result, and only then goes on.
- **A disc's Java runs only inside a containment:** on the Mac the spike's sandbox as installed; on the mini PC the
  Windows step's launcher as it is. No code of this plan starts the driver directly.
- No new crate. `Cargo.lock` does not change.
- **Nothing that exists changes its behaviour.** `build_all`, the dev verbs `build`, `tree`, `replay` and `bind`,
  `lazymkv-menu`, the worker's subtitle form, the engine, `lazymkvctl`, the settings and every job file give what
  they give today. `menu_agent_command` stays a switch that nothing starts. The `menu` usage line gains one verb.
- **The briefs do not change.** The runner binds only with the numbers the briefs state: two runs an id
  (`CHECK_RUNS_DEFAULT`) and a session of 300 s (`SESSION_SECONDS`).
- **A build stage starts only after every contained process of every session has ended** (FR-14). The wait after a
  role is never cut short, not by a time stop and not by a cancel.
- The limits are constants: an answer 1 MiB; a role's output 64 MiB a stream; a frame 64 MiB and 4,096 pixels a
  side; at most 1,000 frames a call of the worker; the guard's worker 600 s; three replays an entry; the time stops
  of question 2.
- Paths handed to a program are built from the given paths as they are spelled. A canonical path is used only to
  compare.
- Cargo on the Mac is always run as `CARGO`, which stands for `env CI=1 RUSTUP_AUTO_INSTALL=0
  PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`, with `--locked
  --offline`. The workspace run is `CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast
  -- --skip real_mkvmerge`; the worker's own tests are `CARGO test -p lazymkv-ocr --locked --offline`. When other
  sessions load the Mac, the engine's stand-in tests are run again with `-- --test-threads=2`. There is no clippy
  and no rustfmt on the Mac. Code behind `cfg(windows)` is first compiled by CI. A long test run is started
  directly, never behind a loop that waits on a process name.

## Early stops

Each is written to the ledger and sent to the owner with its facts; nothing after it runs without an answer.

- **S1.** The stand-in runtime's sessions cannot carry the builder through every stage, and making them do so needs
  a change to the builder or to `core::menu`.
- **S2.** The split of `build_all` cannot keep one of the existing tests unedited.
- **S3.** The work needs a new crate, a change to `Cargo.lock`, a change to a brief, or a change to the state file's
  form.
- **S4.** A test cannot be written without text from a real disc.
- **S5.** P1: the worker's frame form does not find the role word on the frames where the trial's guard found it.
- **S6.** P2: a played-back run's map is not equal to the stored run's map, also when run a second time.
- **S7.** P3: a real role gives no answer the builder accepts, or its record shows a command or a path outside what
  it was allowed.
- **S8.** On the mini PC: a start fails, or the played-back run's map is not equal to the Mac's.

Four stops always happen: **M** before the paid run (after the free proofs and the whole-branch review), **A**
after the Mac proofs, **B** before anything on the mini PC, **C** at the end (the results; ready for review?).

## The planner's rulings

Each with its reason and what it costs if wrong. None is ruled on by the owner yet.

- **SA-1 (the scope).** This pull request holds the runner as a library and one developer verb. The engine's step,
  the setting, the documentation's worked example and the runtime in the release are not in it. Reason: the task's
  own split. Cost: the map reaches no job yet.
- **SA-2 (where the code lives).** `lazymkv-tools::menu_agent`; the verb `lazymkv-dev menu run`. No new package.
  Reason: the builder and the session tool are there, and the engine already depends on `lazymkv-tools`. Cost: none
  known.
- **SA-3 (priority).** Question 1's recommended answer: `below_normal` is false for the agent. Cost: as said there.
- **SA-4 (the time stops).** Question 2's recommended answer. A role's stop is the smaller of its own and what is
  left of the disc's. Cost: as said there.
- **SA-5 (failures).** Question 3's recommended answer: any role that ends without an accepted answer fails the
  run; nothing starts twice; an interrupted run is not taken up again, a new run starts from the beginning. Cost: as
  said there, and a run that lazymkv's own end interrupted loses its paid work.
- **SA-6 (the command line).** The user's command is a list: the program, then its arguments. `{brief}` and
  `{work}` are replaced wherever they stand in an argument, with full paths. A command that never names `{brief}`,
  or whose program is empty or holds a placeholder, is refused before anything is made. `{work}` may be left out,
  because the agent is started in its work folder and the brief lies in it. There is a command for each role when
  given, else the explorer's (AD-4). Reason: AD-3, and the trial's form. Cost: a program that must be told its
  folder in another way needs a wrapper script of the user's.
- **SA-7 (the role's output).** Both streams go to files in the role's folder as they arrive, each up to 64 MiB;
  what comes after is read and dropped, and the record says so. Reason: part 8.6 wants a file, and an agent that
  floods must not fill the disk. Cost: the end of a very long record is lost; the trial's records were far smaller.
- **SA-8 (what lazymkv does about the agent's harness, and what it cannot).** For every agent program lazymkv:
  starts it in its work folder; puts the bound copy's folder first on its search path, so the bare name the briefs
  use means the bound copy; hands it no variable of its own; ends its process tree at the stop (Windows) and closes
  the state after it; counts the role's session folders against the limit itself; reads the answer as a plain file
  of bounded size; and removes what it made. It cannot make the agent program refuse other commands or other
  folders: that is the user's set-up (AM-4, AD-21). The contract for that set-up is a document of this pull request
  (`docs/menu-agent/agent-harness.md`): allow the one command `lazymkv-menu`, file tools only in the work folder,
  no variable set on the command. For the one agent program the proofs use, the proof checks its record privately.
  Cost: a user who sets their agent up loosely is protected only by part 10's checks on the map, as the design
  says.
- **SA-9 (a file named like the command in the work folder).** On Windows the agent's environment gets
  `NoDefaultCurrentDirectoryInExePath=1`, and on every system a role whose work folder holds an entry named
  `lazymkv-menu` (any extension, letters folded) is void. A Windows test in CI shows whether the variable does what
  it should; if it does not, the void check stays and the notes say so. Reason: see "What was found". Cost: the
  check finds a planted file only after the role.
- **SA-10 (counting sessions).** After a role lazymkv lists the role's folder under the runtime's root itself: an
  explorer may have at most its limit of folders named `eNNN`; a checker at most two named `v-ID-K` for each id it
  was given; anything else there makes the role void. The state's own count is recorded beside it and decides
  nothing. Reason: the state is a file of the agent's own user. Cost: an agent that can also delete folders under
  the runtime's root is not caught; that is outside what plain code can hold.
- **SA-11 (the wait after a role).** The trial's rule in this code's terms: the agent is ended; the state is closed,
  which waits for a command still running; when the state then still marks a session, or cannot be read, lazymkv
  waits the session's seconds plus 120 before anything else. A state whose last fault is `process left` makes the
  role void. Reason: FR-14, T5-1, ST-15. Cost: up to 7 minutes of waiting after a role that was ended in the
  middle of a session, which may run past the disc's time stop by as much; a `process left` that a later fault
  overwrote is not seen (the state keeps only the last).
- **SA-12 (Play's check).** lazymkv plays the map's Play script itself, as session `play/v-play-1`, and a second
  time as `v-play-2` only when the first did not run or its log gives no effect. No picture is kept. Reason: the
  trial, and the builder's form. Cost: none known.
- **SA-13 (text recognition that cannot run).** A frame the worker cannot read counts as "no role word found" for
  that entry. A worker that is missing, refuses, is ended at its stop or writes something else fails the run at the
  guard stage. With no frame to read, the worker is not started and need not exist. Reason: the trial. Cost: a
  broken worker costs every map with a role choice; the job is decided as today.
- **SA-14 (both passes always).** The worker reads every frame twice, as its luma and as the luma turned over, and
  writes both; the builder's own rule uses the second only where the first found no role. Reason: one start of the
  worker, and the same result as the trial's two starts. Cost: a few seconds a frame.
- **SA-15 (the record and the logs).** The run folder holds `run.json`, rewritten whole after every stage, and
  before a session folder is removed its `log.txt`, `script.txt` and `stdout.txt` are copied into the run folder
  and compared. A copy that fails keeps the session folders. Reason: the owner's rule of 2026-12-15, built into the
  code, and a map whose effects can be traced to their logs. Cost: some tens of MiB a job; the second pull request
  decides how long a job keeps them.
- **SA-16 (removal).** At the end of a run, also a failed one, lazymkv removes the job's session folders under the
  runtime's root and the two copies of the command; the closed state files, the work folders, the outputs and the
  map stay in the run folder. The disc tree is not this code's to remove. A removal that fails is recorded and is
  not an error. Reason: step 4's hand-over. Cost: a failed run's pictures are gone; its logs are not.
- **SA-17 (the stand-ins).** `fake-tools` gains `fake-agent`, which plays a plan file, and `fake-menu-command`,
  which is `lazymkv-menu`'s own source file built under another name; `lazymkv-tools` and `lazymkv-platform`
  become plain dependencies of `fake-tools`. Reason: see "What was found". Cost: none in the release, which holds
  neither.
- **SA-18 (the map's `made`).** `by` is `agent-explorer`, `checked_by` is `agent-checker`, `date` is the caller's,
  `driver_sha256` is the runtime file's hash of its driver, `profile` is the run's, and `libbluray` and `java` are
  null, because the runtime file names neither. Reason: MB-7. Cost: the map does not record the two versions the 13
  key maps record; the runtime's own design should add them to the runtime file.
- **SA-19 (the profile).** The run takes a player profile from its caller and hands it to every bind, to Play's
  check and into the map. The verb's flags default to region A, country `us` and language `eng`. Reason: part 8.8
  and FW-9 c. Cost: none known; the second pull request maps the user's languages to it.
- **SA-20 (the played-back agent in the proofs).** The free proofs start `fake-agent` with plans made privately
  from a stored run. Reason: the whole chain on real discs without tokens, and a result that must be equal. Cost: a
  stand-in program runs on the mini PC; it is deleted with `WROOT`.
- **SA-21 (removal in the mini PC proof).** B7 lets the code under test remove its own session folders, after its
  own compared copy. Reason: removal on Windows is otherwise unproven until the second pull request. Cost: if you
  read your rule as "the controller fetches, never the code", B7 is left out and removal is proven on the Mac only.

- **SA-22 (the Windows worker from CI).** CI builds the worker for Windows in its Windows job, as a release build,
  and keeps it with the other programs for 14 days. Today CI builds the worker on Linux only, by an earlier call.
  Reason: the mini PC proof needs a Windows worker that has the frame form, and nothing is built on the mini PC.
  Cost: some minutes more for every Windows run of CI. With question 5 answered "none", this step is left out.

**What stays open from step 4, and what changes here if you rule otherwise.** Only PW-1 to PW-4 are ruled on.

- **T5-3 (the state pins the runtime file's hash).** This plan binds through step 4's two functions and reads
  nothing of the pin. Another ruling changes those functions and no task here.
- **FW-9 a (the bare name).** SA-8 and SA-9 make the bare name mean the bound copy. If you rule that the agent must
  be given the full path, the smallest change is a third placeholder, `{command}`, which the design's two
  placeholders (AD-3) do not have, and a brief that is filled in instead of fixed.
- **FW-9 b (the briefs' numbers).** The runner cannot bind with other numbers (a test holds it). If you rule that
  the numbers become settings, the briefs become texts that are filled in.
- **FW-9 c and d (the profile, the label shots).** Carried by SA-19 and Task 8; nothing is left open by this plan.

## Review Focus

Five conditions the spec implies and that are most likely to bite. Each has its test in the task named.

1. **An agent that does not end, or leaves something behind:** it hangs, it is ended in the middle of a session, it
   leaves a helper running. The role ends at its stop, the wait after it is kept whole, no build stage starts
   early, and on Windows the helper is gone. Tasks 4, 6.
2. **An answer that is not one:** missing, a link, 1 MiB and one byte, not JSON, another role's form, written and
   then changed after lazymkv read it. The run fails with `bad answer`, no map is handed over, and later stages
   read only the accepted copy. Tasks 6, 8.
3. **An agent that got past its limit:** one session folder more than the limit, a third check of an id, a folder
   of another name in its session folder, a file named like the command in its work folder. The role is void.
   Task 6.
4. **Text recognition that fails:** no worker, a worker that hangs, an output of the wrong length, one frame that
   does not read. The first three fail the run at the guard stage only when a frame needs reading; the last counts
   as nothing found for that entry. Tasks 2, 7, 8.
5. **A path with a space, and a flood of output:** the run folder's path holds a space; the agent writes 70 MiB.
   The two paths reach the agent whole, each as part of one argument; each output file ends at 64 MiB and the
   record says it was cut (tested with a bound of 1 MiB). Tasks 4, 6.

## Models

| Task | Implementer | Reviewer |
|---|---|---|
| 1 the builder in stages | sonnet | opus |
| 2 the worker's frame form | sonnet | opus |
| 3 the stand-in agent and command | sonnet | sonnet |
| 4 the command line, the role's process | opus | opus |
| 5 the bind as a library call | sonnet | sonnet |
| 6 one role | opus | opus |
| 7 the reader's folder, the guard | sonnet | opus |
| 8 the run | opus | opus |
| 9 the verb, CI, the documents | sonnet | sonnet |
| 11 whole-branch review (split by area) | | opus |

Tasks 0, 10, 11 and 12 are the controller's. Only the controller reads the owner's data, starts a paid run or
reaches the mini PC.

## The files

| File | Holds |
|---|---|
| `crates/tools/src/menu_build/build.rs`, `mod.rs` | `Build`, `BuildStart`, `Frame`; `build_all` as their caller |
| `crates/ocr/src/frame.rs`, `crates/ocr/src/main.rs` | the worker's frame form |
| `crates/tools/src/ocr.rs`, `crates/tools/src/worker_limit.rs` | `frame_args`, `parse_frames`, `read_frames` |
| `crates/tools/src/menu_run/launch.rs` | `launch_recorded` |
| `crates/tools/src/menu_run/bind.rs` | `bind_role` |
| `crates/tools/src/menu_agent/mod.rs` | the names, the limits, the fixed sentences |
| `crates/tools/src/menu_agent/command.rs` | the user's command line |
| `crates/tools/src/menu_agent/role.rs` | one role: start, wait, count, answer |
| `crates/tools/src/menu_agent/reader.rs` | the reader's work folder |
| `crates/tools/src/menu_agent/guard.rs` | the guard's frames read |
| `crates/tools/src/menu_agent/run.rs` | the stages in order, `run.json`, the logs kept, the removal |
| `crates/fake-tools/src/agent.rs`, `Cargo.toml` | `fake-agent`, `fake-menu-command` |
| `crates/fake-tools/tests/{fake_agent,ocr_frames,menu_agent_process,menu_agent_role,menu_agent_run}.rs` | the tests that start a process |
| `crates/dev/src/cmd/menu_agent.rs`, `menu.rs`, `menu_run.rs` | the verb `run`; `bind` calling the library |
| `.github/workflows/ci.yml` | the Windows programs kept for the proof |
| `docs/menu-agent/{agent-harness,step-5-start-agent,menu-command}.md`, `docs/menu-maps/format.md` | the contract, the notes, the verb |

---

### Task 0: The ledger, the reference, the baseline (the controller)

- [ ] **Step 1:** The plan's workspace and ledger (the subagent-driven-development skill's `sdd-workspace`), with
  the owner's answers to the six questions as its first entries.
- [ ] **Step 2:** The reference, exported read-only into the workspace (which git ignores): `git archive
  claude/agent-mode-trial` of the files named under "The reference", unpacked under `<workspace>/reference/`.
  Every implementer's brief names that folder and says that only those files are read there. `git status --short`
  shows nothing of it.
- [ ] **Step 3:** The baseline: the workspace run of Global Constraints and the worker's own tests on the branch's
  head. Record passed, failed, ignored (4,845 passed, 5 ignored at the session tool's final code).

### Task 1: The builder in stages (`lazymkv-tools::menu_build`, FR-1)

**Files:**
- Modify: `crates/tools/src/menu_build/build.rs`, `crates/tools/src/menu_build/mod.rs` (the re-exports)

**Interfaces:**
- Consumes: what `build_all` calls today (`create_map`, `merge_explorer`, `relevant`, `check_entries`, `disputed`,
  `needs_guard`, `confirm`, `apply_replays`, and its own private helpers, `frame_readable` among them).
- Produces:

```rust
pub struct BuildStart<'a> {
    pub slug: &'a str, pub disc_id_sha1: Option<&'a str>, pub listing_sig: Option<&'a str>,
    pub made: Value, pub sessions: &'a Path, pub explorer: &'a ExplorerInput,
}
/// A check session's full-size picture of the label's frame: `<shot>.png` in that session's folder.
pub struct Frame { pub id: String, pub png: PathBuf }
pub struct Build { /* private: what crosses the stages */ }
impl Build {
    pub fn explore(start: BuildStart, out: &Path) -> Result<Build, BuildFailure>;
    /// `Some("no role choice")` or `Some("play has no effect")`: the build ends well here.
    pub fn select(&mut self) -> Result<Option<&'static str>, BuildFailure>;
    /// What the checker is bound to: the selected ids but Play, each with its script and label shot.
    pub fn check_entries(&self) -> Result<Vec<CheckEntry>, BuildFailure>;
    pub fn check(&mut self, checker: &CheckerInput) -> Result<(), BuildFailure>;
    /// The ids in dispute whose frame reads, in the map's order.
    pub fn disputed(&self) -> Result<Vec<Frame>, BuildFailure>;
    /// `reader` is read only when `disputed` is not empty.
    pub fn third_readings(&mut self, reader: Option<&Path>) -> Result<(), BuildFailure>;
    /// The ids the guard must read whose frame reads. Never Play.
    pub fn guard_frames(&self) -> Result<Vec<Frame>, BuildFailure>;
    /// Gives the checked ids, which are the ones to replay.
    pub fn confirm(&mut self, guard: &BTreeMap<String, GuardLines>) -> Result<Vec<String>, BuildFailure>;
    pub fn replay(&mut self, runs: &BTreeMap<String, Vec<ReplayRun>>) -> Result<(), BuildFailure>;
    pub fn stage(&self) -> &'static str;
    pub fn lines(&self) -> &[String];
}
```

**The rules:**
- `build_all` becomes a caller of these and gives, for every input, the same `Ok` or `Err`, the same lines and the
  same files. None of its tests, and none of the `menu build` verb's, is edited.
- The stages are taken in the order above. A call out of its order is `Err(BuildFailure { stage: <the stage
  called>, reason: "the stages are out of order", .. })` and changes nothing. `disputed`, `guard_frames`,
  `check_entries`, `stage` and `lines` do not move the order.
- `Frame.png` is the path `frame_readable` tests today; an id whose frame does not read is left out of both lists,
  as `build_all` leaves it out today.
- The FR-2 refusals (a check or replay session inside the explorer's folder) stay where they are, in `check` and
  `replay`.

- [ ] **Step 1: Write the failing tests** (in `build.rs`, with the made-up sessions of the tests there)

```rust
#[test] fn the_stages_one_by_one_give_what_build_all_gives() {
    // the full made-up inputs of the existing whole-build test, into two folders `a` (build_all) and `b` (stages)
    let outcome = build_all(&inputs, &a).unwrap();
    let mut build = Build::explore(start(&inputs), &b).unwrap();
    assert_eq!(build.select().unwrap(), None);
    build.check(inputs.checker.as_ref().unwrap()).unwrap();
    build.third_readings(inputs.reader.as_deref()).unwrap();
    let checked = build.confirm(&inputs.guard).unwrap();
    assert!(checked.iter().any(|id| id == "play"));
    build.replay(inputs.replays.as_ref().unwrap()).unwrap();
    assert_eq!((build.stage(), build.lines()), (outcome.stage, &outcome.lines[..]));
    assert_eq!(fs::read(a.join("menu-map.json")).unwrap(), fs::read(b.join("menu-map.json")).unwrap());
    assert_eq!(listing(&a), listing(&b));   // every file's relative path and bytes
}
#[test] fn a_stage_called_out_of_its_order_is_refused_and_changes_nothing()  // check before select
#[test] fn select_ends_the_build_when_no_choice_names_a_role()      // Ok(Some("no role choice")), stage "select"
#[test] fn select_ends_the_build_when_play_has_no_effect()          // Ok(Some("play has no effect"))
#[test] fn check_entries_carry_the_explorers_label_shot_and_never_play()
#[test] fn a_disputed_id_whose_frame_does_not_read_gets_no_frame()
#[test] fn the_guards_frames_are_the_check_sessions_full_size_pictures() // png ends "checker-1/v-c001-1/<shot>.png"
#[test] fn third_readings_without_a_dispute_read_no_answer()        // Some(a path that does not exist) is Ok
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_build`.
  Expected: they do not compile.
- [ ] **Step 3: Implement** `Build` by moving `build_all`'s body into the stage methods, stage by stage, and
  writing `build_all` over them. No stage function of `confirm.rs`, `explore.rs` or `replays.rs` changes.
- [ ] **Step 4: Run them and see them pass,** then `CARGO test -p lazymkv-tools ...` and `-p lazymkv-dev ... menu`
  whole (S2 when an existing test must be edited), then the workspace run.
- [ ] **Step 5: Commit:** `menu: the map builder in stages that keep their state (FR-1)`.

### Task 2: The worker's frame form (`lazymkv-ocr`, `lazymkv-tools`, MB-8)

**Files:**
- Create: `crates/ocr/src/frame.rs`, `crates/ocr/tests/frame.rs`, `crates/fake-tools/tests/ocr_frames.rs`
- Modify: `crates/ocr/src/main.rs` and `crates/ocr/src/lib.rs` (the second entry), `crates/tools/src/ocr.rs`,
  `crates/tools/src/worker_limit.rs`

**Interfaces:**
- Consumes: `lazymkv_ocr::{Ocr, Grey}` (`Ocr::load`, `Ocr::detect`), the `png` crate; in tools `run_worker_limited`,
  `WorkerEnd`, `ToolCtx`, `lazymkv_platform::read_plain`, `lazymkv_core::menu::settle::GuardLines`.
- Produces:
  - The command line `lazymkv-ocr frame --list FILE --out FILE`. The worker takes this form when its first
    argument is the word `frame`; every other command line goes to the subtitle form, whose code, usage text and
    exit codes do not change.
  - `frame::USAGE = "usage: lazymkv-ocr frame --list FILE --out FILE"`, `frame::FRAMES_MAX = 1000`,
    `frame::FRAME_MAX_BYTES = 64 * 1024 * 1024`, `frame::luma(rgb: [u8; 3]) -> u8`,
    `frame::read_frame(bytes: &[u8]) -> Result<Grey, &'static str>`,
    `frame::main_with(args: &[String], err: &mut dyn Write) -> i32`.
  - In `lazymkv-tools`: `ocr::frame_args(list: &Path, out: &Path) -> Vec<String>`; `ocr::parse_frames(out: &[u8],
    count: usize) -> Option<Vec<Option<GuardLines>>>`; `enum ocr::FramesEnd { Read(Vec<Option<GuardLines>>),
    Failed(WorkerEnd), BadOutput }`; `worker_limit::read_frames(ctx: &ToolCtx, program: &Path, frames: &[PathBuf],
    dir: &Path, cap: Duration) -> io::Result<FramesEnd>`.

**The rules of the worker's form:**
- `--list` names a UTF-8 file with one path a line, at most 1,000. `--out` must not exist and is made new.
- For each listed file, in the list's order, one JSON line: `{"file": PATH, "luma": [LINE, ...], "inverted":
  [LINE, ...]}`, where the two lists are `Ocr::detect`'s lines for the frame's luma and for 255 minus it; or
  `{"file": PATH, "error": WORD}` with `unreadable` (not a plain file, or over 64 MiB), `not a png`, `not an 8-bit
  colour picture` (anything but 8-bit RGB or RGBA; an alpha channel is dropped) or `too large` (over 4,096 a side).
- The luma is the trial's: `(299 * r + 587 * g + 114 * b + 500) / 1000`, in whole numbers.
- Exit 0 when every listed file was tried; 2 with `frame::USAGE` on standard error for an argument fault; 3 with
  one fixed line for a refusal: `the list cannot be read`, `the list holds more than 1000 files`, `the out file
  exists`, `the out file cannot be written`, `the models did not load`. Nothing is written to standard output, and
  no recognised text to standard error.

**The rules of the caller:**
- `read_frames` wants `dir` to exist and be empty. It writes `dir/frames.txt`, starts the worker through
  `run_worker_limited` with `frame_args(dir/frames.txt, dir/lines.jsonl)` and the capture `dir/worker.out`, and
  reads `dir/lines.jsonl` through `read_plain` (at most 16 MiB).
- `parse_frames`: line K is frame K. `None` when the number of lines is not `count`, a line is not an object of one
  of the two forms, or a list holds something that is not a string. A line with `error` is `None` in its place; a
  line with both lists is `Some(GuardLines { luma, inverted: Some(inverted) })`. The `file` value is not compared.
- A worker that ends as anything but `WorkerEnd::Read` is `Failed(end)`; an output that does not parse is
  `BadOutput`. An empty `frames` is `Read(vec![])` without a start.

- [ ] **Step 1: Write the failing tests.** In `crates/ocr/tests/frame.rs`, pictures drawn in the test (flat
  colours and bars; no text is asserted):

```rust
#[test] fn luma_is_the_trials_weighting() {
    assert_eq!([[255, 255, 255], [0, 0, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]].map(luma), [255, 0, 76, 150, 29]);
}
#[test] fn the_frame_form_writes_one_line_a_listed_file_in_the_lists_order() {
    // list: a.png (8-bit RGB, 64x32), missing.png, b.png (8-bit RGBA, 32x32)
    assert_eq!(main_with(&args(&list, &out), &mut err), 0);
    let lines = json_lines(&out);
    assert_eq!(lines.len(), 3);
    assert!(lines[0]["luma"].is_array() && lines[0]["inverted"].is_array() && lines[0].get("error").is_none());
    assert_eq!(lines[1]["error"], "unreadable");
    assert!(lines[2]["luma"].is_array());
    assert!(err.is_empty());
}
#[test] fn a_grey_png_is_an_error_line_and_not_a_failure()      // "not an 8-bit colour picture", exit 0
#[test] fn a_picture_of_4097_pixels_a_side_is_too_large()
#[test] fn an_existing_out_file_is_refused_with_exit_3_and_left_alone()
#[test] fn a_list_of_1001_files_is_refused_with_exit_3()
#[test] fn a_missing_flag_is_exit_2_with_the_frame_usage()
#[test] fn every_other_command_line_goes_to_the_subtitle_form() // the built program: `frames` as its first word
                                                                 // gives the subtitle usage text and exit 2
```

  In `crates/fake-tools/tests/ocr_frames.rs`, with `fake-tool` copied as `lazymkv-ocr` and a scenario that writes a
  canned file to the path after `--out`:

```rust
#[test] fn read_frames_gives_the_lines_of_each_frame_in_order() {
    // canned: {"file":"x","luma":["Commentary"],"inverted":[]} and {"file":"y","error":"not a png"}
    assert_eq!(end, FramesEnd::Read(vec![
        Some(GuardLines { luma: vec!["Commentary".into()], inverted: Some(vec![]) }), None]));
    assert_eq!(fs::read_to_string(dir.join("frames.txt")).unwrap().lines().count(), 2);
}
#[test] fn an_output_of_another_length_is_bad_output()
#[test] fn a_worker_that_refuses_is_failed_with_its_end()       // exit 3: Failed(WorkerEnd::Refused(_))
#[test] fn a_worker_that_hangs_is_failed_as_timed_out()         // cap 1 s
#[test] fn no_frame_starts_no_worker()                          // the program path does not exist; Read(vec![])
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-ocr --locked --offline frame` and `CARGO test
  -p fake-tools --locked --offline --test ocr_frames`. Expected: they do not compile.
- [ ] **Step 3: Implement** the form and the caller. `main.rs` chooses the entry by the first argument and calls
  the subtitle form's `main_with` with the arguments unchanged otherwise.
- [ ] **Step 4: Run them and see them pass,** then the worker's whole test run and the workspace run. `CARGO tree
  -p lazymkv-dev -e normal -i rten --locked --offline` still finds nothing.
- [ ] **Step 5: Commit:** `ocr: the worker reads whole menu frames for the guard (MB-8)`.

### Task 3: The stand-in agent and the stand-in command (`fake-tools`)

**Files:**
- Modify: `crates/fake-tools/Cargo.toml`
- Create: `crates/fake-tools/src/agent.rs`, `crates/fake-tools/tests/fake_agent.rs`

**Interfaces:**
- Produces: the programs `fake-agent` and `fake-menu-command`, which later tasks' tests reach as
  `env!("CARGO_BIN_EXE_fake-agent")` and `env!("CARGO_BIN_EXE_fake-menu-command")`.
- `Cargo.toml`: `[[bin]] name = "fake-agent"`, `path = "src/agent.rs"`; `[[bin]] name = "fake-menu-command"`, `path
  = "../tools/src/bin/lazymkv-menu.rs"`; `lazymkv-tools` and `lazymkv-platform` listed under `[dependencies]` as
  well. `fake-agent` itself uses only `std` and `serde_json`.

**What `fake-agent` does.** It is started as `fake-agent PLAN BRIEF [WORK]`; anything else is exit 64. `PLAN` is a
JSON file:

```json
{ "files": { "scripts/s01.txt": "key ENTER\nstate\n" },
  "commands": [["lazymkv-menu", "play", "scripts/s01.txt"], ["lazymkv-menu", "status"]],
  "answer": { "form": "lazymkv menu agent answer v1" },
  "answer_text": null, "exit": 0, "fault": null }
```

In this order: it prints `agent cwd=CWD`, and `agent work=WORK` when given; exits 9 with `brief missing` unless
`BRIEF` is a readable file; writes each of `files` below its current folder; starts each of `commands` by its first
word as given (so a bare name is looked up as the system looks it up), waits for it, and prints `CMD n exit=E` after
the command's own output; writes `answer.json` in its current folder as its last act (`answer` as JSON, or
`answer_text` as it is; neither means no file); exits with `exit`.

`fault` makes one thing different: `"hang"` (after the brief check it sleeps until it is ended); `"no-answer"`;
`"loud"` (it first writes `loud_mib` MiB of lines to standard output); `"child"` (it first starts a copy of itself
as `fake-agent --sleeper FILE SECONDS`, which keeps the output streams, sleeps and then writes `FILE`; the plan
gives `late_file` and `late_seconds`); `"env"` (it prints `ENV NAME` for every variable's name, sorted, and `PATH0
ENTRY` for the first entry of its search path); `"plant"` (it writes the plan's `plant_name` into its current
folder before the commands); `"late-answer"` (it writes the answer, then sleeps the plan's `late_seconds`
before it exits).

- [ ] **Step 1: Write the failing tests** (`tests/fake_agent.rs`, the program started with
  `std::process::Command` from a scratch folder)

```rust
#[test] fn it_writes_its_files_runs_its_commands_and_answers_last()
#[test] fn it_exits_9_without_a_brief_and_64_without_its_arguments()
#[test] fn the_env_fault_prints_names_only()        // a variable NAME=VALUE set by the test: "ENV NAME", no VALUE
#[test] fn the_child_fault_writes_the_late_file_when_nothing_ends_it()
#[test] fn the_stand_in_command_says_it_is_not_bound_when_no_state_stands_beside_it()  // exit 64, the fixed line
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p fake-tools --locked --offline --test fake_agent`.
- [ ] **Step 3: Implement.** Later tests copy `fake-agent` into their scratch folder before they start it, as the
  stand-in runtime's tests do: started from the build folder on Windows it would find the built `lazymkv-menu`
  beside itself before any search path.
- [ ] **Step 4: Run them and see them pass,** then the workspace run. `git diff --stat Cargo.lock` is empty.
- [ ] **Step 5: Commit:** `fake-tools: a stand-in agent that plays a plan, and the menu command as a stand-in`.

### Task 4: The command line and the role's process (`menu_agent`, `menu_run::launch`)

**Files:**
- Create: `crates/tools/src/menu_agent/mod.rs`, `crates/tools/src/menu_agent/command.rs`,
  `crates/fake-tools/tests/menu_agent_process.rs`
- Modify: `crates/tools/src/lib.rs` (`pub mod menu_agent;`), `crates/tools/src/menu_run/launch.rs`

**Interfaces:**
- Consumes: `lazymkv_platform::{ProcessGuard, Spawn}`; `launch`'s own waiting, polling, ending and settling, which
  `launch_recorded` shares with it; `menu_run::briefs::BriefRole`.
- Produces:

```rust
// menu_agent/command.rs
pub const BRIEF_MARK: &str = "{brief}";
pub const WORK_MARK: &str = "{work}";
pub struct AgentCommands { pub explorer: Vec<String>, pub checker: Option<Vec<String>>, pub reader: Option<Vec<String>> }
impl AgentCommands {
    /// A JSON list (one command for every role) or an object with `explorer` and, when wanted, `checker`, `reader`.
    pub fn from_json(bytes: &[u8]) -> Result<AgentCommands, String>;
    pub fn of(&self, role: BriefRole) -> &[String];
    pub fn check(&self) -> Result<(), String>;          // `fill`'s refusals, for every role's command
}
pub fn fill(template: &[String], brief: &Path, work: &Path) -> Result<(PathBuf, Vec<String>), String>;

// menu_run/launch.rs
pub enum Stopped { No, Time, Cancel }
pub struct Recorded { pub exit: Option<i32>, pub stopped: Stopped, pub seconds: f64, pub streams_open: bool, pub cut: bool }
pub fn launch_recorded(guard: &dyn ProcessGuard, spawn: &Spawn, cap: Duration, cancel: &dyn Fn() -> bool,
                       out: &Path, err: &Path, max_bytes: u64) -> io::Result<Recorded>;

// menu_agent/mod.rs
pub const ROLE_OUTPUT_MAX: u64 = 64 * 1024 * 1024;
```

**The rules of `fill`:** the first item is the program and is returned as it is; in every other item each
`{brief}` and `{work}` is replaced by the full path, and any other text in braces is left alone. The refusals are
fixed sentences: `the agent command is empty`, `the agent command's program is empty`, `the agent command's program
names a placeholder`, `the agent command never names {brief}`, `a path is not plain text` (a path that is not
UTF-8). `from_json` adds `the agent command is not of its form` and refuses an unknown key.

**The rules of `launch_recorded`:** `out` and `err` are made new before the start; when one exists, the error is
returned and nothing is started. Each stream is written to its file as it arrives, up to `max_bytes`; after that
it is still read to its end and dropped, and `cut` is true. The stop at `cap` gives `Stopped::Time`, the cancel
`Stopped::Cancel`; in both the process is ended as `launch` ends one. After the process was reaped, its kill handle
is used once more whatever the end was. A stream still open after `launch`'s settle time is given up and
`streams_open` is true. `launch` itself gives what it gives today.

- [ ] **Step 1: Write the failing tests.** In `command.rs`:

```rust
#[test] fn fill_puts_the_two_paths_wherever_they_stand() {
    let template = ["agent", "-p", "Read {brief} first. Folder: {work}.", "--dir={work}", "{other}"].map(String::from);
    let (program, args) = fill(&template, Path::new("/r u n/work/BRIEF.md"), Path::new("/r u n/work")).unwrap();
    assert_eq!(program, Path::new("agent"));
    assert_eq!(args, ["-p", "Read /r u n/work/BRIEF.md first. Folder: /r u n/work.", "--dir=/r u n/work", "{other}"]);
}
#[test] fn a_command_without_the_brief_is_refused()   // Err("the agent command never names {brief}")
#[test] fn an_empty_command_and_an_empty_program_are_refused()
#[test] fn a_placeholder_in_the_program_is_refused()
#[test] fn the_work_folder_may_be_left_out()
#[test] fn one_list_serves_every_role_and_an_object_names_them()
#[test] fn a_role_without_its_own_command_takes_the_explorers()
```

  In `crates/fake-tools/tests/menu_agent_process.rs`, with a copy of `fake-agent` and `native_guard()`:

```rust
#[test] fn the_output_goes_to_the_two_files_and_the_exit_is_kept()      // plan exit 7: exit Some(7), Stopped::No
#[test] fn output_past_the_bound_is_dropped_and_marked()   // loud 3 MiB, bound 1 MiB: the file is 1,048,576 bytes, cut
#[test] fn the_time_stop_ends_the_agent_and_says_so()      // hang, cap 1 s: Stopped::Time, seconds under 6
#[test] fn a_cancel_ends_the_agent_and_says_so()
#[test] fn an_existing_output_file_starts_nothing()        // Err; the plan's first file was not written
#[test] fn a_program_that_does_not_exist_is_an_error()
#[cfg(windows)] #[test] fn the_time_stop_ends_the_agents_children_too()  // child, late 3 s: no late file after 6 s
#[cfg(unix)] #[test] fn a_child_that_outlives_the_agent_is_reported()    // streams_open is true
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_agent` and
  `CARGO test -p fake-tools --locked --offline --test menu_agent_process`.
- [ ] **Step 3: Implement.** `launch_recorded` and `launch` share one private function for the waiting and the
  ending; they differ only in where a stream's bytes go.
- [ ] **Step 4: Run them and see them pass,** then the workspace run (the session tool's tests show `launch`
  unchanged).
- [ ] **Step 5: Commit:** `menu: the agent's command line, and a started program whose output goes to files`.

### Task 5: The bind as a library call (`menu_run::bind`)

**Files:**
- Create: `crates/tools/src/menu_run/bind.rs`
- Modify: `crates/tools/src/menu_run/mod.rs`, `crates/dev/src/cmd/menu_run.rs`

**Interfaces:**
- Consumes: `command::{Binding, Role, bind_explorer, bind_checker, check_bind, check_program, check_scripts,
  work_taken, prepare_work, COMMAND, STATE_FILE, LEFTOVER}`, `menu_build::CheckEntry`.
- Produces:

```rust
pub struct BindPlan<'a> {
    pub role: Role,
    pub dir: &'a Path,              // the command folder; it must not exist, its parent must
    pub program: &'a Path,          // the file copied into `dir` as `lazymkv-menu` (with the system's suffix)
    pub binding: &'a Binding,
    pub cap: u32,                   // the explorer's sessions, or the checker's runs for each id
    pub map: Option<&'a Path>,      // the checker's map folder
    pub entries: &'a [CheckEntry],  // the checker's entries, with their label shots
}
pub fn bind_role(plan: &BindPlan) -> Result<(), String>;
```

**The rules:** `bind_role` is the verb's own sequence from its checks to the state file, in the same order and with
the same sentences: the three checks, the refusals for a folder or a work folder that is taken, the command folder
made, the work folder prepared, the program copied as a new file and made runnable, the state written last; a
failure removes what was made, last made first, and adds the leftover words as today. The verb `menu bind` keeps
its flags, its fixed profile and its printed lines and calls `bind_role`. No test of the verb is edited.

- [ ] **Step 1: Write the failing tests** (in `bind.rs`; a made-up runtime file and a small file as the program)

```rust
#[test] fn bind_role_makes_the_folder_the_copy_the_work_files_and_the_state()
#[test] fn the_state_is_written_last()                 // a program that cannot be copied leaves no state and no folder
#[test] fn an_existing_command_folder_is_refused_and_left_alone()
#[test] fn a_checkers_entries_keep_their_label_shots() // the state's entry for c001 holds the shot given
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_run::bind`.
- [ ] **Step 3: Implement** by moving the verb's private helpers into `bind.rs`.
- [ ] **Step 4: Run them and see them pass,** then `CARGO test -p lazymkv-dev ... menu` and `-p fake-tools ...
  --test menu_replay --test menu_command` unedited, then the workspace run.
- [ ] **Step 5: Commit:** `menu: the bind is a library call that the verb uses`.

### Task 6: One role (`menu_agent::role`)

**Files:**
- Create: `crates/tools/src/menu_agent/role.rs`, `crates/fake-tools/tests/menu_agent_role.rs`
- Modify: `crates/tools/src/menu_agent/mod.rs`, `crates/tools/src/menu_run/command.rs` (`MARK_GRACE` becomes
  `pub`; nothing else there changes)

**Interfaces:**
- Consumes: Task 4's `fill`, `launch_recorded`, `Stopped`, `ROLE_OUTPUT_MAX`; Task 5's `bind_role`;
  `command::{close_state, read_state, StateView, Binding, Role, COMMAND, STATE_FILE, MARK_GRACE}`; `runtime::Runtime`;
  `lazymkv_core::menu::answer::{parse_explorer, parse_checker, parse_reader, ANSWER_MAX_BYTES}`;
  `lazymkv_platform::read_plain`; `menu_run::{SESSIONS_DIR, SESSION_SECONDS}`.
- Produces:

```rust
pub struct Bound<'a> {
    pub program: &'a Path, pub binding: Binding, pub limit: u32,
    pub map: Option<&'a Path>, pub entries: &'a [CheckEntry],
}
pub struct RolePlan<'a> {
    pub role: BriefRole,
    pub dir: &'a Path,            // the role's folder: it exists; `dir/work` exists already only for the reader
    pub command: &'a [String],
    pub cap: Duration,
    pub bound: Option<Bound<'a>>, // None for the reader
}
pub enum RoleEnd { Answer(PathBuf), Void(&'static str) }
pub struct RoleReport {
    pub exit: Option<i32>, pub stopped: Stopped, pub seconds: f64, pub cut: bool, pub streams_open: bool,
    pub waited: f64,                         // the seconds of the wait after the role
    pub sessions: u32,                       // the session folders counted
    pub used: Option<u32>,                   // the state's own count, recorded only
    pub checks: BTreeMap<String, String>,    // the checker: id -> `FOLDER/v-ID-K`, the last run of each id
    pub end: RoleEnd,
}
pub fn run_role(rt: &Runtime, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool, plan: &RolePlan) -> io::Result<RoleReport>;
#[doc(hidden)] pub fn run_role_with(rt: &Runtime, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool, plan: &RolePlan,
                                    sleep: &dyn Fn(Duration)) -> io::Result<RoleReport>;
pub fn agent_env(command_dir: Option<&Path>) -> Vec<(String, String)>;
```

**The layout of a role's folder:** `dir/work` (the agent's current folder), `dir/cmd` (the bound copy and its
state; not for the reader), `dir/output.txt` and `dir/output.err.txt`, and `dir/answer.json`, the accepted copy.

**The order, and it does not change:**
1. For a bound role `bind_role` with `dir/cmd`, the binding's work folder `dir/work`, the limit, the map and the
   entries. A refusal is `Err`.
2. `fill(command, dir/work/BRIEF.md, dir/work)`. The program is started with the work folder as its current
   folder, `below_normal` false, no memory limit, the system's usual environment, and `agent_env`.
3. `agent_env`: `PATH` is the command folder (when there is one), then every entry of this process's own search
   path that is an absolute path; on Windows also `NoDefaultCurrentDirectoryInExePath` = `1`.
4. `launch_recorded` with `ROLE_OUTPUT_MAX`. A start that fails is `Void("not started")` after step 5.
5. **The wait after the role** (a bound role): `close_state`; then `read_state`. When the state cannot be closed or
   read, or it marks a session, `sleep` is called once with the binding's seconds plus `MARK_GRACE` (120).
   Nothing cuts this step short.
6. The first of these that holds makes the role void, with its sentence: the time stop (`ended at the time stop`);
   the cancel (`cancelled`); `the state cannot be read`; a fault of `process left` (`a session left a process
   running`); an entry of the work folder whose name without its extension is `lazymkv-menu`, letters folded (`the
   work folder holds a program named as the command`); the session folders (below).
7. **The session folders** (SA-10): `ROOT/run/JOB/FOLDER` is listed, when it exists. Every entry must be a real
   folder named `eNNN` (explorer) or `v-ID-K` with `ID` among the entries and `K` from 1 to the limit (checker);
   else `the session folder holds something else`. More folders than the explorer's limit is `more sessions than
   the limit`. `checks` takes, for each id, the folder with the highest `K`.
8. **The answer:** `dir/work/answer.json` through `read_plain` with `ANSWER_MAX_BYTES`, then the role's parser. A
   file that does not read or parse is `Void("bad answer")`. The bytes that parsed are written new to
   `dir/answer.json`, and `RoleEnd::Answer` names that copy. The exit code is recorded and decides nothing (AD-5).

- [ ] **Step 1: Write the failing tests.** In `role.rs`, the wait on a state file the test binds and then edits as
  JSON, with a `sleep` that only records:

```rust
#[test] fn a_state_without_a_mark_waits_for_nothing()
#[test] fn a_state_that_marks_a_session_waits_the_sessions_seconds_and_120() {
    // "running": {"session": "e001", "until": 1} written into the state file; binding.maxsec 300
    assert_eq!(slept, [Duration::from_secs(420)]);
}
#[test] fn a_state_that_does_not_read_waits_the_same_and_makes_the_role_void()
#[test] fn the_agents_search_path_starts_with_the_command_folder_and_holds_no_relative_entry()
```

  In `crates/fake-tools/tests/menu_agent_role.rs`, with the stand-in runtime, a copy of `fake-agent` and
  `fake-menu-command` as the program:

```rust
#[test] fn an_explorer_that_plays_two_scripts_and_answers_is_accepted() {
    let report = run_role(&m.rt, &*native_guard(), &|| false, &plan).unwrap();
    assert_eq!((report.sessions, report.used, report.stopped), (2, Some(2), Stopped::No));
    let RoleEnd::Answer(copy) = &report.end else { panic!() };
    assert_eq!(fs::read(copy).unwrap(), fs::read(dir.join("work/answer.json")).unwrap());
    assert!(read_state(&dir.join("cmd").join(STATE_FILE)).unwrap().closed);
    let output = fs::read_to_string(dir.join("output.txt")).unwrap();
    assert!(output.contains("CMD 1 exit=0"));
    assert!(output.contains(&format!("agent work={}", dir.join("work").display())));  // `{work}` as its third word
    assert!(dir.join("work/scripts/s01.txt").is_file());  // the plan's file, written below the current folder
}
#[test] fn the_bare_name_means_the_bound_copy()             // env fault: PATH0 is dir/cmd; `lazymkv-menu status` exits 0
#[test] fn a_role_in_a_folder_with_a_space_gets_its_two_paths_whole()
#[test] fn a_role_ended_at_its_time_stop_is_void_and_its_answer_is_not_read()   // late-answer 30 s, a cap of 1 s
#[test] fn an_agent_that_answers_with_another_roles_form_is_a_bad_answer()
#[test] fn an_answer_of_one_byte_too_many_is_a_bad_answer() // 1,048,577 bytes
#[test] fn an_answer_that_is_a_link_is_a_bad_answer()       // skipped with a visible line where no link can be made
#[test] fn the_accepted_copy_does_not_change_when_the_work_folders_file_does() // the test rewrites it afterwards
#[test] fn one_session_folder_more_than_the_limit_makes_the_role_void()  // limit 1; the test makes e002 by hand
#[test] fn a_folder_of_another_name_among_the_sessions_makes_the_role_void()
#[test] fn a_file_named_like_the_command_in_the_work_folder_makes_the_role_void() // plant "LAZYMKV-MENU.cmd"
#[test] fn a_checker_gives_the_last_session_of_each_id()    // c001 checked twice: "checker-1/v-c001-2"
#[test] fn a_reader_is_started_without_a_command_folder()   // no dir/cmd; PATH0 is not inside dir
#[test] fn the_agent_gets_no_variable_of_lazymkvs_own()     // env fault: no name starts with LAZYMKV_
#[cfg(windows)] #[test] fn cmd_does_not_take_a_planted_file_for_the_command()
    // plant "lazymkv-menu.cmd" (it writes a marker file), commands [["cmd.exe", "/c", "lazymkv-menu", "status"]]:
    // no marker file, and the output holds the bound command's status line
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_agent::role` and
  `CARGO test -p fake-tools --locked --offline --test menu_agent_role`.
- [ ] **Step 3: Implement.** `run_role` is `run_role_with` and `std::thread::sleep`.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: one role of the agent, from its bind to its accepted answer`.

### Task 7: The reader's work folder and the guard's frames (`menu_agent::reader`, `menu_agent::guard`)

**Files:**
- Create: `crates/tools/src/menu_agent/reader.rs`, `crates/tools/src/menu_agent/guard.rs`
- Modify: `crates/tools/src/menu_agent/mod.rs`; tests added to `crates/fake-tools/tests/ocr_frames.rs`

**Interfaces:**
- Consumes: Task 1's `Frame`; Task 2's `read_frames`, `FramesEnd`; `menu_build::picture::{read_png,
  write_png_new}`, `menu_run::ppm::half`, `menu_run::briefs::READER`; `ToolCtx`.
- Produces:

```rust
/// Makes `work` new: `BRIEF.md`, `ids.txt` and, for each frame, `shots/<id>.png` and `shots/<id>_half.png`.
pub fn prepare_reader(work: &Path, frames: &[Frame]) -> io::Result<()>;
pub const GUARD_SECONDS: u64 = 600;
pub enum GuardEnd { Lines(BTreeMap<String, GuardLines>), Failed(&'static str) }
/// Makes `dir` new and reads the frames there. A frame the worker could not read gets no entry.
pub fn read_guard(ctx: &ToolCtx, worker: &Path, frames: &[Frame], dir: &Path) -> io::Result<GuardEnd>;
```

**The rules:** `prepare_reader` refuses an existing `work`; `ids.txt` holds one id a line in the frames' order;
each picture is decoded with `read_png` and written new with `write_png_new` (never copied as bytes), the half
with `half`; a frame that no longer reads is the error, and what was made is removed. `read_guard` with no frame
gives `Lines` empty and starts nothing. `Failed` is `text recognition failed` for `FramesEnd::Failed` of any end
but a cancel and for `BadOutput`, and `cancelled` for a cancel.

- [ ] **Step 1: Write the failing tests** (in `reader.rs` and `guard.rs`; the worker as in Task 2's caller tests)

```rust
#[test] fn the_readers_folder_holds_the_brief_the_ids_and_two_pictures_an_id() {
    // frames c003 (a made-up 4x2 picture) and c001: ids.txt is "c003\nc001\n"
    assert_eq!(size_of(&work.join("shots/c003.png")), (4, 2));
    assert_eq!(size_of(&work.join("shots/c003_half.png")), (2, 1));
    assert_eq!(fs::read_to_string(work.join("BRIEF.md")).unwrap(), READER);
}
#[test] fn an_existing_work_folder_is_refused_and_left_alone()
#[test] fn a_frame_that_does_not_read_fails_and_leaves_no_folder()
#[test] fn the_guards_lines_are_keyed_by_id_and_an_unread_frame_has_no_entry()
#[test] fn a_missing_worker_fails_only_when_a_frame_needs_reading()
#[test] fn a_worker_that_hangs_or_writes_another_length_is_text_recognition_failed()
```

- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: the reader's work folder, and the guard's frames read by the worker`.

### Task 8: The run (`menu_agent::run`)

**Files:**
- Create: `crates/tools/src/menu_agent/run.rs`, `crates/fake-tools/tests/menu_agent_run.rs`
- Modify: `crates/tools/src/menu_agent/mod.rs`; `crates/fake-tools/src/menu_runtime.rs` only when a made-up
  session lacks a line the builder needs (S1 when that is not enough)

**Interfaces:**
- Consumes: Tasks 1, 4, 6 and 7; `menu_run::{runtime::{read_runtime, check_files}, session::{run_session,
  SessionRequest, Pictures}, replay::{replay_map, replay_runs, ReplayPlan}, Profile, SESSION_SECONDS,
  SESSIONS_DIR, DISCS_DIR, plain_name}`; `command::{EXPLORER_CAP_DEFAULT, CHECK_RUNS_DEFAULT}`.
- Produces:

```rust
pub struct RunLimits {
    pub explorer_sessions: u32,   // 150
    pub explorer: Duration,       // 5,400 s
    pub checker: Duration,        // 3,600 s
    pub reader: Duration,         // 900 s
    pub disc: Duration,           // 10,800 s
    pub replay_runs: u32,         // 3
}
impl Default for RunLimits { /* the values above */ }
pub struct RunPlan<'a> {
    pub run: &'a Path,            // the run folder; it must not exist, its parent must
    pub runtime: &'a Path,        // the runtime file
    pub disc: &'a str, pub job: &'a str,
    pub slug: &'a str, pub disc_id_sha1: Option<&'a str>, pub listing_sig: Option<&'a str>,
    pub date: &'a str,            // `YYYY-MM-DD`, into the map's `made`
    pub profile: Profile,
    pub commands: &'a AgentCommands,
    pub program: &'a Path,        // `lazymkv-menu`
    pub worker: &'a Path,         // `lazymkv-ocr`
    pub limits: RunLimits,
    pub keep_sessions: bool,
}
pub struct RunEnd { pub ok: bool, pub stage: &'static str, pub reason: String }
pub const RUN_FORM: &str = "lazymkv menu agent run v1";
pub const RUN_FILE: &str = "run.json";
pub const STAGES: [&str; 9] =
    ["prepare", "explore", "select", "check", "third-reading", "guard", "confirm", "replay", "finish"];
/// `on_line` gets each `STAGE ...` and `ROLE ...` line as it is made.
pub fn run_disc(ctx: &ToolCtx, plan: &RunPlan, on_line: &mut dyn FnMut(&str)) -> RunEnd;
```

**The run folder:** `run.json`; `map/` (the map folder the builder makes); `explorer/`, `checker/`, `reader/`
(Task 6's layout); `guard/` (Task 7's files); `sessions/FOLDER/SESSION/{log.txt,script.txt,stdout.txt}`. The
sessions themselves are under `ROOT/run/JOB/`: `explorer-1`, `checker-1`, `play`, `replay-1`.

**The stages:**
1. **prepare.** Refused before anything is made, each with a fixed sentence and `stage` `prepare`: `the run folder
   exists`; a `job`, `disc` or `slug` that is not a plain name; a runtime file that does not read or whose files
   changed; `ROOT/disc/DISC` not a real folder; `ROOT/run/JOB` exists (`the job has sessions already`); the
   commands' `check`; a `program` that is not a plain file. Then the run folder and `run.json` (status `running`).
2. **explore.** `run_role` for the explorer: folder `explorer-1`, limit `limits.explorer_sessions`, seconds
   `SESSION_SECONDS`. Then `Build::explore` with the accepted answer, `sessions` = `ROOT/run/JOB`, the map at
   `run/map`, and `made` as SA-18.
3. **select.** `Build::select`; `Some(reason)` ends the run well with that reason, after stage 9's clean-up.
4. **check.** `check_entries`; when there is one, `run_role` for the checker: folder `checker-1`, limit
   `CHECK_RUNS_DEFAULT`, the map and the entries. Then Play's check (SA-12) by `run_session`, `Pictures::Drop`.
   Then `Build::check` with the checker's accepted answer (none when no entry) and each id's last session, Play's
   among them when it ran.
5. **third-reading.** `disputed`; when there is a frame, `prepare_reader(run/reader/work, ..)` and `run_role` for
   the reader; then `third_readings` with the accepted answer, or with `None`.
6. **guard.** `guard_frames`, `read_guard(ctx, worker, .., run/guard)`. `Failed` fails the run with its sentence.
7. **confirm.** `Build::confirm`.
8. **replay.** When an id was checked: `replay_map` with folder `replay-1`, `only` the checked ids,
   `limits.replay_runs` and `SESSION_SECONDS`, then `replay_runs` and `Build::replay`. A refusal of the replayer is
   `the replay failed`.
9. **finish**, which also runs after a run that failed after stage 1: every session folder's three files are
   copied into `run/sessions/` (each through `read_plain`, at most 64 MiB, written new, read back and compared; a
   file that is absent is skipped); then, unless `keep_sessions` or a copy failed, `ROOT/run/JOB` is removed, when
   it is a real folder directly under `ROOT/run` (real paths compared); then the copies of the command in
   `explorer/cmd` and `checker/cmd` are removed. `run.json` gets its last form.

**The rules across the stages:**
- A role whose end is `Void` fails the run with the role's sentence (SA-5). A `BuildFailure` fails it with the
  builder's reason when that is one of the builder's fixed sentences, else with `the build failed`.
- **The disc's time stop.** A role's `cap` is the smaller of its own stop and what is left of `limits.disc`.
  Before each stage, and through the cancel given to Play's check and to the replays, a disc whose time is over
  fails the run with `the disc's time stop`. A replay that was cut is not applied.
- **The cancel** (`ctx.cancel`) ends a role, Play's check, the worker and the replays; the run fails with
  `cancelled`. The wait after a role and stage 9 still run.
- `run.json` is written whole after every stage, to a new name and renamed: `form`, `status` (`running`, `ok`,
  `failed`), `stage`, `reason`, `date`, `disc`, `job`, `limits`, `roles` (for each role started: `seconds`, `exit`,
  `stopped`, `cut`, `streams_open`, `waited`, `sessions`, `used`, `end`), `lines` (the builder's), `play_checks`,
  `replay_sessions`, `logs_kept`, `sessions_removed`. Global Constraints say what may stand in it.
- `on_line` gets `ROLE <role> seconds=N sessions=K end=<answer|void>` after each role and `STAGE <line>` for each
  of the builder's lines.
- An error of the file system in the run's own folder fails the run with `the run folder cannot be written`; the
  wait after a role and the clean-up of stage 9 are still tried.

- [ ] **Step 1: Write the failing tests** (`crates/fake-tools/tests/menu_agent_run.rs`: a made-up menu in the
  stand-in runtime with Play and two audio choices of one stream, one labelled with a role word; three plans for
  `fake-agent`; `fake-tool` as the worker with canned lines; `RunLimits` with short stops)

```rust
#[test] fn a_whole_run_on_a_made_up_menu_ends_with_a_replayed_map() {
    let end = run_disc(&ctx, &plan, &mut |line| lines.push(line.to_string()));
    assert_eq!((end.ok, end.stage, end.reason.as_str()), (true, "finish", "done"));
    let map = load_map(&run.join("map")).unwrap();
    assert_eq!([level(&map, "play"), level(&map, "c001")], ["replayed", "replayed"]);
    assert_eq!(map["made"]["by"], "agent-explorer");
    assert_eq!(map["made"]["profile"]["menu_lang"], "eng");
    let record = run_json(&run);
    assert_eq!((record["status"].as_str(), record["sessions_removed"].as_bool()), (Some("ok"), Some(true)));
    assert!(!m.rt.root.join("run/job1").exists());
    assert!(run.join("sessions/explorer-1/e001/log.txt").is_file());
    assert!(run.join("sessions/play/v-play-1/log.txt").is_file());
    assert!(!run.join("explorer/cmd").join(command_file_name()).exists());
}
#[test] fn a_menu_without_a_role_choice_ends_well_at_select_and_starts_no_checker()  // reason "no role choice"
#[test] fn a_bad_explorer_answer_fails_the_run_and_makes_no_map()   // stage "explore", reason "bad answer"
#[test] fn a_checker_ended_at_its_time_stop_fails_the_run()
#[test] fn a_disputed_id_starts_the_reader_with_its_pictures()      // run/reader/work/shots/c001.png exists
#[test] fn no_dispute_starts_no_reader()                            // run/reader does not exist
#[test] fn a_missing_worker_fails_the_run_at_guard()                // reason "text recognition failed"
#[test] fn the_discs_time_stop_in_the_replays_fails_the_run_and_applies_no_replay()  // level stays "checked"
#[test] fn a_cancel_during_a_role_fails_the_run_after_the_wait_and_the_clean_up()
#[test] fn keep_sessions_leaves_the_session_folders_and_still_copies_the_logs()
#[test] fn a_log_that_cannot_be_copied_leaves_the_session_folders()  // the stand-in's log-link fault
#[test] fn an_existing_run_folder_or_job_folder_is_refused_before_anything_is_made()
#[test] fn the_binds_use_the_briefs_numbers()   // read_state: two runs an id; the binding's seconds are 300
#[test] fn the_checkers_bind_carries_the_explorers_label_shot()
#[test] fn the_record_and_the_printed_lines_hold_no_label_and_no_reading() {
    // the plans' label "Zebra commentary" and reading "Quagga": in neither run.json nor the lines
}
#[test] fn a_run_whose_first_stage_refuses_makes_nothing()          // a command without {brief}
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p fake-tools --locked --offline --test menu_agent_run`.
- [ ] **Step 3: Implement.** The first thing to make pass is the whole run; when the stand-in runtime's sessions
  lack something the builder reads, the stand-in gains it here, and the session tool's tests stay unedited.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: one disc's run, the agent's roles and the builder's stages in their order`.

### Task 9: The verb, CI, the documents

**Files:**
- Create: `crates/dev/src/cmd/menu_agent.rs`, `docs/menu-agent/agent-harness.md`,
  `docs/menu-agent/step-5-start-agent.md`
- Modify: `crates/dev/src/cmd/mod.rs`, `crates/dev/src/cmd/menu.rs` (the verb word, the usage line and its
  asserts, the invalid-choice line), `crates/dev/src/lib.rs` (the synopsis), `.github/workflows/ci.yml`,
  `docs/menu-agent/menu-command.md`, `docs/menu-maps/format.md` (the usage lines);
  `crates/fake-tools/tests/menu_agent_run.rs` (the verb's tests)

**Interfaces:**
- Consumes: Task 8's `run_disc`, `RunPlan`, `RunLimits`; Task 4's `AgentCommands::from_json`.
- Produces: the verb, usage `menu run [-h] RUN --runtime FILE --disc NAME --job NAME --agent FILE [--slug NAME]
  [--disc-id SHA1] [--listing-sig SIG] [--region R] [--country C] [--menu-lang L] [--audio-lang L] [--pg-lang L]
  [--program FILE] [--worker FILE] [--keep-sessions]`.

**The rules of the verb:** `--agent` names a JSON file in `from_json`'s form (read as a plain file, at most 64
KiB). `--slug` defaults to the disc's name; the profile to region A, country `us` and `eng` three times;
`--program` and `--worker` to `lazymkv-menu` and `lazymkv-ocr` beside the running program; the date is today's in
UTC; the limits are the defaults. It prints the run's lines as they come and ends with `RUN ok stage=finish
reason=done` or `RUN failed stage=STAGE reason=WORDS` (spaces as dashes); exit 0, 1, or 2 for a usage fault in the
other verbs' form. The `menu` usage line becomes `menu [-h]
{show,check,off,publish,keep,build,tree,replay,bind,run} ...`.

**CI (SA-22):** on Windows only, after the tests, one step `cargo build --release -p lazymkv-ocr --locked` (the
job restores the models on every system), and the step that keeps the Windows programs also keeps
`target/release/lazymkv-ocr.exe` and `target/debug/fake-agent.exe`. The comment above the build steps is brought
up to date. No count that a workflow or a test pins changes.

**The documents:**
- `agent-harness.md`: what an agent program is started with (the command line and its two placeholders, the
  current folder, the search path, the variables on each system, no input, the two output files); what lazymkv does
  and checks whatever the program is (SA-8 to SA-11); what the user's set-up must hold, as three plain rules; what
  lazymkv cannot hold (AM-4); the time stops. No agent program is named in it.
- `menu-command.md`: the verb, the run folder, `run.json`'s keys, the fixed sentences.
- `step-5-start-agent.md`: the notes in the form of step 4's (what this pull request holds and does not hold, the
  rulings SA-1 to SA-21 as built, the known limits, the proofs' counts), filled in by Tasks 10 to 12.

- [ ] **Step 1: Write the failing tests.** In `menu.rs`'s tests: the usage line in its asserts; `menu run` without
  `--agent` is exit 2 with the verb's usage. In `menu_agent_run.rs`, through `lazymkv_dev::dispatch`:

```rust
#[test] fn the_verb_runs_a_made_up_disc_and_prints_its_last_line() {
    assert_eq!(code, 0);
    assert!(out.ends_with("RUN ok stage=finish reason=done\n"));
    assert!(out.contains("ROLE explorer ") && out.contains("STAGE explore choices="));
}
#[test] fn a_failed_run_prints_its_stage_and_reason_and_exits_1()   // "RUN failed stage=explore reason=bad-answer\n"
#[test] fn an_agent_file_that_is_not_of_its_form_is_refused_before_anything_is_made()
```

- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement** the verb; write the two workflow lines and the documents.
- [ ] **Step 4: Run them and see them pass,** then the workspace run and the worker's tests. Every document is read
  once more against Global Constraints (no name, no path of the owner's, no agent program's name in
  `agent-harness.md`).
- [ ] **Step 5: Commit:** `menu: the verb that runs one disc with an agent, and the agent's contract`.

### Task 10: The proofs on the Mac (the controller)

Everything here is private: paths, plans, outputs and counts stay under M1's folders; the ledger and the notes
take counts and neutral names only.

- [ ] **Step 1 (P1, the worker).** `CARGO build --release -p lazymkv-ocr --locked --offline`. The frame form is run
  over the stored guard frames of the trial's runs; a private script puts each frame's lines through the builder's
  guard rule and compares the result with the trial's stored guard record. Expected: equal for every frame (the
  trial's guard was needed for 40 entries and found the role word for 39). First one run's frames, then the rest.
  S5 when a frame differs.
- [ ] **Step 2 (P2, one run played back).** A private script makes three plans for `fake-agent` from one stored
  run of the trial's first disc: the explorer's scripts in their order and its accepted answer, the checker's
  checks and answer, the reader's answer when there was one. `lazymkv-dev menu run` with `--keep-sessions`, the
  session tool's proof root as the runtime, and the release worker. Expected: `RUN ok`, and a map whose entries
  (ids, effects, levels, labels) equal the stored run's map; `made` is not compared.
- [ ] **Step 3 (the logs, before anything is deleted).** The sessions' own `log.txt`, `script.txt` and `stdout.txt`
  are copied from the proof root to M1's folder and read back (sizes and SHA-256); they are compared with the
  copies the run itself kept in its run folder. Only then are that run's session folders removed.
- [ ] **Step 4 (P2, the rest).** The same disc again under a new job name without `--keep-sessions` (the removal),
  then at most five more stored runs chosen for what they cover: one that ended without a role choice, one that
  started the reader, one that needed the guard, the largest explorer. S6 when a map differs twice.
- [ ] **Step 5:** The counts into the ledger and into `step-5-start-agent.md`. Commit: `menu: the notes hold the
  free proofs of the agent's start`.

### Task 11: The whole-branch review, the paid run, the notes, stop A (the controller)

- [ ] **Step 1:** The whole-branch review on opus, split by area (the builder's split; the worker and its caller;
  the process and the role; the run and the verb), each reviewer given the code and this plan, not the
  implementers' reports. Findings are fixed or recorded as known limits with the owner's question beside them.
- [ ] **Step 2:** The workspace run and the worker's tests on the final head, the count against the baseline, and
  P2's first disc played back once more on that head (equal again).
- [ ] **Step 3: Stop M.** The results of P1, P2 and the review, and question 4 again. Nothing paid starts without
  the answer.
- [ ] **Step 4 (P3, with the yes).** One run of `lazymkv-dev menu run` with the agent program the trial used, on
  the trial's first disc, started from a clean environment, with a command for each role and the trial's
  permission profiles written beforehand for this run's work folders, and `--keep-sessions`. Afterwards: the map
  against the key map (entries right, wrong, missing: counts, no pass mark), the seconds and the cost of each role,
  and each role's record read privately with the trial's audit, changed only for the command's name (no command
  but `lazymkv-menu`, no path outside the work folder). Task 10's Step 3 again for this run before its folders go.
  S7 when a role gives no accepted answer or the audit finds a breach.
- [ ] **Step 5:** The notes are completed: what the pull request holds and does not hold, every SA ruling as built
  with the deviations, the known limits, the proofs' counts, "What no step holds yet". Commit: `menu: the notes of
  agent mode step 5, part 1`.
- [ ] **Step 6: Stop A.** The results, and three questions each by name: push the branch? open a draft pull
  request? download CI's four Windows programs when the run is green (A3)? CI is not polled; the owner says when it
  ended.

### Task 12: The proof on the mini PC, stop C (the controller)

Only with question 5's yes, and only after stop B's answers.

- [ ] **Step 1: Stop B.** The list of "What needs your yes, and when", with what P2 showed. B2 and B3 are asked by
  name.
- [ ] **Step 2 (B1, B2):** the reads; the staging from the Mac with every hash compared on both ends; the runtime
  file written for `WROOT`, the stand-in agent in a folder of its own (Task 3's Step 3 says why); then one
  session as the first sign of life: `lazymkv-dev menu replay` of the staged map with `--only play --runs 1` and
  without `--apply` (one item first).
- [ ] **Step 3 (B3 to B5):** the launcher's set-up; the first run of `lazymkv-dev menu run` in the logged-on
  session through a scheduled task, with the stand-in agent's plans of P2's first disc, the release worker and
  `--keep-sessions`. Expected: `RUN ok` and a map equal to the Mac's map of P2, `made` aside. S8 otherwise.
- [ ] **Step 4 (B6, its own step):** the first run's session logs and run folder fetched and read back; compared
  with the copies the run kept.
- [ ] **Step 5 (B7):** the second run under a new job name without `--keep-sessions`; its run folder fetched and
  read back; `WROOT\run` holds no folder of that job.
- [ ] **Step 6 (B8):** only when Steps 4 and 5 read back clean: the launcher's teardown, `WROOT` deleted, and a
  last read that shows the machine as B1 found it.
- [ ] **Step 7:** The counts into the notes. Commit: `menu: the notes hold the Windows proof of the agent's start`.
- [ ] **Step 8: Stop C.** The results of every proof, the known limits, the questions still open; ready for
  review?

## What this pull request does not hold

- **The engine's step** (parts 8.3 and 9): finding out whether a disc has anything to do, making the disc tree
  from the job's kept files, calling `run_disc`, putting the map into the job folder, the one line in `job.log` and
  the one note, and handing the map to Decide.
- **The setting:** `menu_agent_command` still starts nothing, and nothing maps the user's languages to a profile.
- **The documentation for users,** with a worked example for one agent program, and the settings page's warning.
- **The runtime in the release** (question 6).
- **A second start of a role, and taking an interrupted run up again** (SA-5).
- **Ending an agent's helpers on Unix.** Only the direct child is ended there.

## What no step holds yet

- **With whose rights the engine starts the agent.** The engine runs with raised rights on Windows, and what it
  starts inherits them; the design says the agent has the user's own rights and that the launcher starts only in
  the logged-on session. The second pull request needs an answer before it is planned: a start with the logged-on
  user's own rights is a new piece of the Windows layer.
- **A variable the user's agent program needs.** On Windows the agent gets the 31 named variables; a setting for
  more names is the second pull request's question.
- **The two versions in the map's `made`** (SA-18), until a runtime file names them.
- **How long a job keeps the run folder,** and whether its session logs fall under the job's retention.
- **The earlier rulings not yet ruled on,** T5-3 and FW-9 first.
