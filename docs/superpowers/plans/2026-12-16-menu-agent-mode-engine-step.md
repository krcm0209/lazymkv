# Agent Mode Step 5, Pull Request 2: The Engine's Step — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With agent mode on, a job whose disc has a Java menu gets its menu map made at rip time: the engine finds
out whether there is anything to do, has the disc's map made from the job's kept files by the user's agent program,
puts the map into the job folder, says in `job.log` and in one note what happened, and Decide uses the map. With the
mode off, and whenever no map can be made, the job is decided exactly as today.

**Architecture:** One new action, `MakeMenuMap`, between the subtitle evidence and Decide in the file phase. The
engine has raised rights and the user's agent program must not get them, so the engine does not call `run_disc`
itself: it starts one program of its own, the runner `lazymkv-menu-run`, with the logged-on user's own rights. The
runner makes the disc tree from the job's kept files, plays one first session, calls
`lazymkv_tools::menu_agent::run::run_disc` and removes the tree. It works in a folder of the user's own and leaves a
short end record there. The engine reads the end record and the map back as files it does not trust, checks the
map against the job's disc ID, and copies it into the job folder. Decide reads the job's own map through the reader
`lazymkv-dev decide --menu` already uses, and a replay does the same.

**Tech Stack:** Rust (the workspace's pinned toolchain), `serde_json`, `sha2` and `windows-sys` as the workspace
already has them. No new crate and no change to `Cargo.lock`.

**Spec:** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, part 12 "Step 5" with parts 8.3, 8.6, 8.8,
9 and 11, and the calls AM-4, AD-2, AD-4, AD-16. The engine's side of reading a map is
`docs/superpowers/specs/2026-11-24-engine-menu-maps-design.md`, parts 10.3 to 15, where they do not speak of a share
(the agent mode design's part 9 carries them over). What the first pull request hands over is in
`docs/menu-agent/step-5-start-agent.md` ("What this pull request does not hold", "What no step holds yet", "Known
limits", "The proof on Windows"); the contract with the user's command is `docs/menu-agent/agent-harness.md`; the
verb `menu run`, the run folder and `run.json` are in `docs/menu-agent/menu-command.md`.

## Six questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it. Questions 1 to 4 are the four
the first pull request left open. Question 5 is asked again at its stop, because it spends your tokens.

**The owner's answer (2026-12-16): "Yes, as recommended", to all six.** Question 5's paid run is still asked by name
at stop C, and every push, pull request, download and step on the mini PC at its own stop. The SC rulings below are
not ruled on by this answer.

1. **With whose rights does the agent run on Windows?** The engine runs with raised rights, and what it starts
   inherits them. The design says the agent has the user's own rights (part 11), and the engine's own rule is that it
   never runs a program the user can write to with raised rights (W17). An agent program is such a program.
   - **Recommended: the engine starts one program of its own, the runner, with the logged-on user's own rights, and
     everything else is started by the runner.** The agent, the menu tool, the launcher and the Java program then
     all run without raised rights, which is the one arrangement the first pull request's Windows proof measured
     (the verb was started without raised rights in the logged-on session). Cost: a new piece of the Windows layer
     (about 250 lines that the Mac cannot compile; CI compiles it first and the mini PC proves it), one more
     program in a release, and one early proof on the mini PC before the rest is trusted (stop B, "one item
     first").
   - The other answer, the engine calls `run_disc` itself and everything inherits raised rights, needs no new
     Windows code. It costs: the user's agent program runs as an administrator, against part 11 and W17; the
     launcher has never been run under a raised parent; and a work folder the agent wrote would be read and deleted
     by raised code.
   - A third way (only the agent lowered, the rest raised) is not recommended: Play's check and the replays would
     run raised while the agent's own sessions run lowered, two arrangements instead of one.
2. **Does a setting name more environment variables for the agent program?** On Windows a started program gets only
   the system's 31 named variables, so an agent program that reads its login from a variable finds nothing.
   - **Recommended: yes, a list of names only**, `menu_agent_env` (empty by default). A named variable that is set
     in the engine's own environment is handed to the runner and from there to each role's agent. No value is ever
     written into the settings, the plan file, a log or the job folder. Names that are empty, hold `=`, start with
     `LAZYMKV_`, or are `PATH` or `NoDefaultCurrentDirectoryInExePath` are left out, with a line saying so. Cost: one
     more setting, and a named secret reaches the agent program's whole process tree (it is the user's own program
     and the user's own secret; the menu sessions themselves get none of it, the launcher's rule stands).
   - No setting costs nothing to build and means that on Windows only an agent program that keeps its login in a
     file of the user's profile works.
3. **How long does a job keep the run folder, and do its session logs fall under the job's retention?** Measured: a
   run folder is about 25 MiB (419 files) a disc.
   - **Recommended: the run folder never enters the job folder.** It stays in a folder of the user's own
     (`%LOCALAPPDATA%\lazymkv\menu-agent\<job>\` on Windows), is kept `retention_days` (the staging folder's
     setting) after the run ended, and is removed by the runner the next time one starts. The job folder gets only
     the map and two small files of the engine's own. Reasons: the job folder can be written only with raised
     rights, so raised code would have to copy and later delete free-form files a user-writable program wrote; the
     tuning mirror copies a job folder to the share, and an agent's output can hold account details; and nothing
     deletes a job folder today, so 25 MiB a disc would stay for good. Cost: the logs of a run are not beside the
     job, they are found by the job's ID under the user's folder, and they are gone after the retention days.
   - The other answer, the whole run folder copied into the job folder, keeps everything in one place for ever and
     costs the three things above.
4. **The runtime in a release.** No Java, player library, driver or launcher is built, pinned or shipped by the
   repository. Your answer of 2026-12-15 was that the runtime gets a design of its own, "approved before the second
   pull request is planned". That design does not exist yet, and this plan was asked for first, so the plan says
   plainly what it assumes.
   - **Recommended: this pull request ships no runtime.** A new setting `tool_paths.menu_runtime` names a runtime
     file someone installed by hand (the first pull request's proof staged one). The two programs the mode needs
     beside the engine, `lazymkv-menu` and `lazymkv-menu-run`, join the release's `bin` folder. The mode then works
     only where a runtime was installed by hand, which today is the mini PC under proof; it stays off by default
     and is not announced. The release's runtime (what CI builds, which Java, the licences, who writes the runtime
     file, and the two versions a map's `made` block lacks, SA-18) stays its own design. Cost: a user of a release
     cannot use the mode until that design is built.
   - The other answer, the runtime's design first and this pull request after it, keeps the order you gave and
     delays the engine's step by that design's whole length.
5. **How much acceptance on real discs is in this pull request?** Step 5 ends with you accepting the mode on real
   discs in the mini PC's drive with your own agent program. That needs the agent program installed and signed in
   on the mini PC (your own steps) and paid runs (about 40 minutes and about 5 USD of your tokens a disc, as
   measured on the Mac).
   - **Recommended: one disc in this pull request**, after the free proofs with the stand-in agent passed (stop C).
     It is the first time the real chain runs: a disc in the drive, the engine, the runner, your agent program,
     Decide. Then you decide whether more discs follow here or as the step's acceptance after the merge. Cost: one
     paid run, and the time to install your agent program there.
   - No paid run here leaves the first real start of the whole chain to the acceptance.
6. **The documentation's worked example.** The design asks for a worked example "for at least the agent program the
   owner uses" (part 8.6). The repository is public and holds no agent program's or model's name.
   - **Recommended: a made-up example** (a program `C:\Tools\agent\agent.exe` with made-up options), with the rules
     an agent program must meet beside it. Your real command line stays in your private notes. Cost: a reader must
     translate the example to their own program.
   - Naming a real program needs your word that the rule is lifted for that one name.

## What needs your yes, and when

Approving this plan approves the build on the Mac, the free proofs there and the whole-branch review (Tasks 0 to 10
and the first steps of Task 11). It does not approve a push, a pull request, a download, a paid run or anything on
the mini PC. Each is asked at its stop.

**On the Mac (with the plan's approval):**

- **M1.** Files only in the worktree and under `~/lazymkv-menu-spike/out/agent-mode-engine-step/` (job folders made
  from stored captures, run folders, the fetched logs). Under 4 GiB at any time. Removed only on your word.
- **M2.** One release build of the worker on the Mac (offline, from the crates already there).
- No download, no install, no change to the Rust toolchain, no paid run.

**Asked at stop A (after the Mac proofs), each by name:** push the branch; open a draft pull request; download the
programs CI built for Windows from that run.

**Asked at stop B (before anything on the mini PC).** The earlier folder there is gone, so everything is staged
anew. B2, B3 and B6 are each asked by name; a yes to the list as a whole is not taken as a yes to them.

- **B1.** Reads: free space, a pending restart, running programs, the installed Java, the engine's task and build.
- **B2.** Staging from the Mac into a new folder `WROOT`: the launcher and the driver as the Windows step built
  them, the Java files, CI's programs, the runtime file, the stand-in agent's plans and one disc's stored job
  folder and map (private). Every file's SHA-256 is compared on both ends.
- **B3.** The launcher's own set-up, run once with raised rights in the logged-on session.
- **B4. One item first: the lowered start alone.** A scheduled task with raised rights (as the engine has them)
  runs `lazymkv-dev menu user-start` once. It starts the runner's `rights` verb, which writes what rights it got.
  Nothing else runs until this reads: your user, not raised, the logged-on session. Otherwise S1.
- **B5.** The runner started the same way with the stand-in agent on the stored job folder (about 40 minutes, one
  core, nothing paid). Its run folder and logs are fetched and compared before anything is deleted.
- **B6. The engine itself.** The engine's task is stopped, a build of this branch is installed beside the current
  one (the current one is kept to go back to; the build is the package the release workflow assembles for the pull
  request if it keeps one, otherwise a build on the mini PC as the earlier installs were made, and which of the two
  is said when B6 is asked), the settings get the three agent mode keys with the stand-in agent
  as the command, and you put one Java-menu disc into the drive. The job is ripped and filed as any job; its map
  comes from the stand-in agent playing the stored run back, so the proof is only meaningful with the disc the
  stored run was made from. This writes one film to the staging share and, if you approve the sheet, to the
  library.
- **B7.** Only after every fetch read back clean: the settings as they were, the earlier build back in place or
  this one kept (your choice), the launcher's teardown, `WROOT` deleted.
- Needed from you: to be logged on at the mini PC's desktop, a time when no job runs, and the disc.

**Asked at stop C (question 5's yes):** installing and signing in your agent program on the mini PC are your own
steps. Then each paid run is asked by name, with its disc.

**The final stop:** the pull request marked ready for your review. The merge is yours.

## What was found while planning

1. **The job folder cannot be written without raised rights.** The data folder's access list gives the system and
   administrators full control and the owner read only. The design's "a working folder inside the job's menu
   folder" (part 8.6) cannot hold for an agent with the user's own rights. The plan puts the work in a folder of
   the user's own (question 3) and records the difference as an amendment to part 8.6.
2. **The settings hold no language list, region or country.** "The first of the user's wanted languages" (part 8.8)
   has nothing to read: lazymkv's wanted languages come from the title's original language and English, and are
   known only after the lookup. The plan fixes the player's profile at region `A`, country `us`, English for menu,
   audio and subtitles, as the 13 maps were made (SC-10).
3. **The engine has no listing signature.** Nothing computes one; `lazymkv-dev` only passes a typed one through.
   The format gives its form (the SHA-256 of one `path|size` line per file, sorted), so the runner computes it from
   the job's `files.json` (SC-12). Nothing checks the value; the proof compares it with a key map's.
4. **A map can only act with a disc ID.** Decide compares the map's `disc_id_sha1` with the job's and nothing else.
   A job without a disc ID (a DVD, an unreadable key file) can never use a map, so no agent is started for it.
5. **The slug is the job's ID.** It is the disc's fingerprint and a count, holds nothing of the title, and is a
   plain name, so it also names the disc tree and the session folders.
6. **A release holds three programs** (`lazymkv-engine`, `lazymkv-ocr`, `lazymkvctl`). `lazymkv-menu` is built by
   CI and shipped nowhere; an installed engine has no menu tool beside it.
7. **The engine's first pull request for maps is not built on the engine's side.** `engine_decide_inputs` and
   `read_back_inputs` give `menu: None`, the relay has no `--menu`, and the note `menu_map_not_used` the engine's
   design names is not in the code. This pull request builds those parts, without the share lookup.
8. **No code starts a process with another token.** The Windows layer reads tokens (for its access checks) and
   starts every process through one Job Object guard that copies the caller's rights.
9. **A step that waits must end when the engine stops.** The engine's stop cancels every worker and then waits for
   each. The new step can wait three hours, so it must answer a cancel within seconds.
10. **The file phase runs one job at a time by default** (`file_phase_concurrency`). A job that waits for its
    agent holds that place: with the default, every other job's file phase waits behind it, up to the disc's time
    stop. Rips of other discs go on.

## Global Constraints

- **Public repository.** No disc title, person's name, host, share, user name, agent program's or model's name in
  any committed file, test, commit message or pull request text. A disc is `disc-NN`; the mini PC's folder is
  `WROOT`. No text of a real disc's menu in a test: every test uses made-up text and the stand-ins.
- **Private data.** `~/lazymkv-menu-spike/` is read by the controller only, never listed plainly, never copied into
  the repository or the worktree.
- **Commits** are the owner's: signed through the global git configuration, the owner's noreply address only, no
  agent line of any kind. Before a commit is called done: `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows
  `G`, the owner, no agent line. Never `--no-verify`, never `--no-gpg-sign`. If signing fails, stop.
- **Nothing leaves the machine without a yes:** no push, pull request, download, paid run or step on the mini PC.
  A push is asked each time, also one that a fix after CI leads to. CI is not polled; the owner says when it ended.
- **Cargo on the Mac** (written `CARGO` below): `env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`, always with `--locked --offline`.
  The workspace run: `CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip
  real_mkvmerge`. The worker's own tests: `CARGO test -p lazymkv-ocr --locked --offline`. When other sessions load
  the Mac, add `--test-threads=2`. No formatter and no linter runs for the repository, on the Mac or in CI: the layout follows the neighbouring
  code by hand, and a compiler warning is a defect.
- **`cfg(windows)` code is first compiled by CI.** Whatever can be a plain function compiled everywhere is one, so
  the Mac tests it.
- **The mode off changes nothing.** With `menu_agent_command` empty, no line, file, process or wait is added to any
  job. This is tested, not assumed.
- **The agent never fails, holds or delays a job past its time stop** (the design's anti-goals). Every way the new
  step can end leads to Decide.
- **No waiting loop on a process name** in any script or test; a long run is started directly.
- **Proofs fetch their logs before anything is deleted** (the owner's rule of 2026-12-15).

## Early stops

Each ends the work until the owner answers.

- **S1.** On the mini PC the lowered start does not give a process of the same user, not raised, in the logged-on
  session (B4). The second and third ways (SC-2) are new decisions, not fallbacks to take alone.
- **S2.** The launcher refuses under the runner, or a session started through the runner does not play.
- **S3.** A new crate, or any change to `Cargo.lock`, turns out to be needed. A new feature of `windows-sys` that
  leaves `Cargo.lock` as it is does not stop the work; it is named in the notes.
- **S4.** A test would need a real disc's text, a real title or the owner's command line.
- **S5.** The listing signature in the format's documented form does not equal a key map's for the same listing
  under any of the plain variants (SC-12).
- **S6.** CI's Windows build of the new Windows code fails in a way a fix of the code does not settle.
- **S7.** A paid run gives no accepted answer of a role, or its audit finds a command other than the menu tool or
  a path outside the work folder.
- **Fixed stops:** A (push, draft pull request, download), B (the mini PC), C (a paid run), the final stop.

## The planner's rulings

None is ruled on by the owner yet. Each has its reason and what it costs if it is wrong.

- **SC-1 (the runner).** A new program `lazymkv-menu-run` beside the engine does everything the user's rights are
  needed for: the tree, the first session, `run_disc`, the removal. The engine starts only it. It refuses to work
  when its own rights are raised. *Reason:* question 1. *Cost if wrong:* one more program to ship and keep in step
  with the engine; they are built from one commit and the plan file carries a form name both check.
- **SC-2 (how the runner is started lowered).** With the desktop shell's process as the new process's parent: the
  shell's window gives its process, the engine opens it for creating a process, checks that its token is the
  engine's own user, not raised, in the engine's session, and creates the runner suspended with that parent and an
  environment block of the engine's making. Before the runner is resumed, its own token is checked the same way and
  it is put into a Job Object of the engine's that ends it when the engine ends. *Reason:* the new process gets the
  user's ordinary logon, with the ordinary saved logins, and no extra service is needed. A token the engine derives
  from its own (the same logon with rights taken away) would keep the raised half's logon, whose saved logins were
  unreliable on this machine; the other half's token as the system hands it to an administrator cannot start a
  process. *Cost if wrong:* S1; the next ways are the shell's token with `CreateProcessWithTokenW` (needs the
  Secondary Logon service) and a task of the Task Scheduler (what the proofs used by hand).
- **SC-3 (files, not pipes).** The engine and the runner speak through files only: the engine writes a plan file
  and, to end a run, a stop file, both in the job folder (the runner can read there); the runner writes an end
  record in its own folder. *Reason:* a handle given to a process with another parent would have to be made
  inheritable in the shell's process. *Cost:* the runner looks for the stop file twice a second.
- **SC-4 (where the work is).** `HOME\<job>\` with `HOME` = `%LOCALAPPDATA%\lazymkv\menu-agent` on Windows and
  `<data folder>/menu-agent` elsewhere (where the engine is not raised and tests run). The run folder is
  `HOME\<job>\run`. A `HOME` inside the runtime's root is refused (the bind refuses a work folder there).
  *Reason:* question 3 and finding 1. *Cost:* the design's part 8.6 is amended.
- **SC-5 (what the engine reads back).** Two files, as files it does not trust: `HOME\<job>\end.json` (at most 64
  KiB) and `HOME\<job>\run\map\menu-map.json` (at most the format's 4 MiB). Each part of the path below `HOME` must
  be a real folder and the file a regular file, not a link; the read stops at the limit; a sentence taken from the
  end record goes into `job.log` only as printable ASCII of at most 200 characters. The map must pass the format's
  reader and name the job's own disc ID. *Cost if wrong:* between the check and the read a program of the user's
  could swap a file; the worst end is a file's bytes going through a JSON reader and, only if they are a valid map
  of this disc, into the job folder.
- **SC-6 (one start for a job, ever).** The engine writes its mark `menu-agent.json` into the job folder before it
  starts the runner. A job that has the mark never starts a runner again: not after a restart of the engine, a
  Retry, a lookup wait or a lost share. A run cut short costs that job's map. *Reason:* each start can cost the
  user's tokens, and the names a cut-short run leaves refuse a second run until removed. *Cost:* a restart of the
  machine in the middle of a run loses the map for that disc (the job decides as today); a second try is in "What
  this pull request does not hold".
- **SC-7 (the gates).** In this order, the first that fails ends the step: the mode is on; the job has no mark;
  the job kept its menu files; the job has a disc ID; a runtime is named; the runner, the menu tool and the worker
  stand beside the engine and are not writable by the user; the command passes `AgentCommands::check`; `HOME` is
  known. Nothing new becomes a settings problem, because a settings problem stops every job and the mode must
  never hold one. *Cost:* a mistyped setting shows only at the next disc, as a line and the note.
- **SC-8 (what the job says).** Every line starts `menu map: `. A run writes two lines, one when the runner is
  started and one for the end; a gate writes one. One note, `menu_map_not_used` (the engine's design's name), is
  set with the same sentence whenever the mode is on, the disc has menu files and no map is used; it is removed
  when a map is put into the job folder. *Reason:* the design asks for one line and one note; the start line is
  added because a run takes up to three hours and the job shows nothing else meanwhile.
- **SC-9 (no note without menu files).** A job that kept no menu files gets the line and no note of this step's:
  step 3 already said why (its own line, and its own note when the files were wanted and not kept), and a disc
  with no Java menu is the common case.
- **SC-10 (the profile).** Region `A`, country `us`, `eng` for the menu, audio and subtitle languages, as a
  constant. *Reason:* finding 2. *Cost:* a disc whose menu differs by region or language is explored as an
  American English player sees it; a setting is a later step.
- **SC-11 (the names).** The slug, the disc tree's name and the run's job name are the job's ID.
- **SC-12 (the listing signature).** The runner computes it from the job's `files.json`: one `path|size` line per
  file with the path as the listing spells it, the lines sorted by their bytes, each ended by a line feed, SHA-256
  as hex in the case the format's reader accepts. The Mac proof compares it with a key map's for the same listing;
  the plain variants (no last line feed, the other case) are tried, the matching one is built, S5 otherwise.
- **SC-13 (a first session before the agent).** The runner plays one session of 60 seconds with a script that
  waits and reads the state, and starts no agent unless it counts as run and leaves no process. *Reason:* "a Java
  runtime is found; the containment is available" (part 8.3) can only be known by trying, and an agent started on
  a broken runtime spends tokens on nothing. *Cost:* about 40 seconds a disc.
- **SC-14 (one agent run at a time).** A lock of the engine's, whatever `file_phase_concurrency` is; a job that
  waits for it answers a cancel. The runner also holds a lock file in `HOME`.
- **SC-15 (the time stops).** The first pull request's constants stand (explorer 5,400 s, checker 3,600 s, reader
  900 s, the disc 10,800 s). The engine gives the runner 14,400 seconds in all, then asks it to stop. After a stop
  is asked (a cancel or that limit) the engine waits 20 seconds and ends the runner's Job Object.
- **SC-16 (the settings).** `menu_agent_command` takes the list it takes today (one command for every role) or an
  object with `explorer` and optionally `checker` and `reader` (AD-4), the same JSON the verb's `--agent` file
  holds. `tool_paths.menu_runtime` names the runtime file. `menu_agent_env` is question 2.
- **SC-17 (the mirror).** The tuning mirror skips the plan file and the stop file (the plan file holds the user's
  command line). It copies the map and the mark like any other file of the job.
- **SC-18 (the example).** Question 6.
- **SC-19 (Decide).** Decide reads `<job folder>\menu-map.json` through `read_menu_pair` and `menu_input`, on both
  of its input builders, so the file a replay prints equals the engine's. A map that does not read decides as
  today, with every problem in `job.log` and the note.
- **SC-20 (what is kept).** The run removes its session folders (the logs are copied into the run folder first,
  as built). The runner removes its disc tree at every end it reaches, removes what an earlier runner of this
  `HOME` left under the runtime's root, and removes run folders older than `retention_days`.
- **SC-21 (other systems).** Where the engine is not raised, the runner is started plainly through the process
  guard and the agent inherits the environment as today (SB-8 stands).
- **SC-22 (the release).** `lazymkv-menu.exe` and `lazymkv-menu-run.exe` join the release's `bin` folder.

## Review Focus

The five conditions most likely to hurt a user that the design implies and no test would otherwise hold:

1. **The mode is off.** Nothing of this pull request may show: no line, no file, no start, no wait. A user who
   never turned the mode on expects yesterday's behaviour to the byte. (Task 9, test 2.)
2. **The engine stops or the machine restarts in the middle of a run.** The stop must not hang, no agent may be
   paid for twice, and the job must go on to Decide after the restart. (Task 7 tests 6 and 7; Task 9 test 4.)
3. **What raised code reads from a folder the user can write.** A link in place of the end record or the map, a
   file over its limit, a map of another disc, a sentence with control characters: none is adopted and each ends
   as "no map". (Task 7 tests 8 to 11.)
4. **A command line with spaces and quotes.** A program under `C:\Program Files\...` with an argument holding a
   quote or ending in a backslash must reach the agent unchanged through the settings, the plan file and the
   Windows command line. (Task 3 test vectors; Task 6 the plan file's round trip.)
5. **A runtime that is missing, changed or does not play.** No agent is started and the line names the cause.
   (Task 6 tests 3 to 5.)

## Models

| Task | Implementer | Reviewer |
|---|---|---|
| 1 the settings | sonnet | sonnet |
| 2 the action and the note | sonnet | sonnet |
| 3 the lowered start | opus | opus |
| 4 the listing signature, the named variables | sonnet | sonnet |
| 5 Decide reads the job's map | sonnet | opus |
| 6 the runner | opus | opus |
| 7 the engine's step | opus | opus |
| 8 the dev verb, the release, CI | sonnet | sonnet |
| 9 the whole job, tested | opus | opus |
| 10 the documents | sonnet | sonnet |
| 11 whole-branch review (split by area) | | opus |

Tasks 0 and 11 to 13 are the controller's. Only the controller reads the owner's data, starts a paid run or reaches
the mini PC. Task 3's Windows code is the one place where a wrong answer hands raised rights to a user's program;
if the owner wants a second reading of it by the strongest model, it is one reviewer of one file.

## The files

| File | Holds |
|---|---|
| `crates/core/src/settings.rs` | `AgentCommandSetting`, `menu_agent_env`, `tool_paths.menu_runtime` |
| `crates/core/src/job.rs`, `crates/core/src/job/tests.rs` | `Action::MakeMenuMap` in the `ProbeDone` row |
| `crates/core/src/review.rs` | `Note::MenuMapNotUsed` |
| `crates/platform/src/lib.rs` | `UserSpawn`, `UserStartError`, `UserStarter`, `native_user_starter`, `plain_user_starter` |
| `crates/platform/src/cmdline.rs` | `windows_command_line`, `windows_env_block` (compiled everywhere) |
| `crates/platform/src/win/user_start.rs` | the Windows start with the shell as the parent |
| `crates/tools/src/menu_run/tree.rs` | `listing_sig` |
| `crates/tools/src/menu_agent/run.rs`, `role.rs` | `RunPlan::env`, the pairs on the agent's start |
| `crates/tools/src/menu_agent/job.rs` | the runner's work: `JobPlan`, `JobEnd`, `run_job`, `prune` |
| `crates/tools/src/bin/lazymkv-menu-run.rs` | the runner's `main`, the stop file's watcher, the `rights` verb |
| `crates/engine/src/menu_map.rs` | the step: the gates, the mark, the start, the wait, the read back, the line and the note |
| `crates/engine/src/menu_keep.rs` | `apply_note` taking the note it keeps |
| `crates/engine/src/steps.rs`, `owner.rs`, `native.rs`, `testkit.rs`, `tuning.rs`, `relay.rs` | the dispatch, the no-event list, the programs beside the engine, the mirror's skips, the relay's `--menu` |
| `crates/engine/src/file_phase.rs` | the job's menu input on both builders |
| `crates/dev/src/cmd/menu.rs` (and its verb table) | the verb `menu user-start` |
| `crates/fake-tools/tests/{menu_agent_job,engine_menu_map}.rs` | the tests that start a process |
| `.github/workflows/{ci,release}.yml`, `packaging/release/assemble.ps1` | the Windows programs kept; the release's two more programs |
| `docs/menu-agent/{step-5-engine-step,agent-harness,menu-command}.md`, the three specs named in Task 10 | the notes, the contract, the amendments |

---

### Task 0: The ledger and the baseline (the controller)

- [ ] **Step 1:** The plan's workspace and ledger (the subagent-driven-development skill's `sdd-workspace`), with
  the owner's answers to the six questions as its first entries. An answer other than the recommended one changes
  the tasks it names before any is started.
- [ ] **Step 2:** The baseline on the branch's head: the workspace run of Global Constraints and the worker's own
  tests. Record passed, failed, ignored.

### Task 1: The settings (`lazymkv-core`)

**Files:**
- Modify: `crates/core/src/settings.rs`
- Modify (users of the key): `crates/engine/src/arrival.rs:98`, `crates/engine/src/menu_keep.rs:91-93`,
  `crates/fake-tools/tests/engine_menu_files.rs:35`
- Modify: the eight files under `crates/dev/src/cmd/decide/characterisation/` where they hold the settings as
  serialised (the test that compares them says which)
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, part 14's table (row `menu_agent_command` reworded,
  two rows added)

**Interfaces:**
- Produces:

```rust
/// `menu_agent_command`: one command for every role, or one for each (AD-4). Serialises as it was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentCommandSetting { One(Vec<String>), Roles(AgentRoleCommands) }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentRoleCommands {
    pub explorer: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub checker: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub reader: Option<Vec<String>>,
}

impl AgentCommandSetting {
    pub fn is_off(&self) -> bool;                 // One([]) only
    pub fn explorer(&self) -> &[String];
    pub fn checker(&self) -> Option<&[String]>;
    pub fn reader(&self) -> Option<&[String]>;
}
// Settings: pub menu_agent_command: AgentCommandSetting   (default One(vec![]))
//           pub menu_agent_env: Vec<String>                (default empty; directly after menu_agent_command)
// ToolPaths: pub menu_runtime: Option<String>              (default None; after java)
```

- [ ] **Step 1: The failing tests** in `settings.rs`'s test module:
  - `the_defaults_serialise_as_spec_14s_keys_in_its_order`: the expected text now ends
    `"menu_agent_command":[],"menu_agent_env":[],"tool_paths":{"makemkvcon":null,"mkvmerge":null,"ffprobe":null,"ffmpeg":null,"java":null,"menu_runtime":null}}`.
  - `every_default_is_the_default_column_of_spec_14`: `menu_agent_command.is_off()`, `menu_agent_env.is_empty()`,
    `tool_paths.menu_runtime.is_none()`.
  - `menu_agent_command_reads_as_a_list_or_as_roles`: `{"menu_agent_command":["/opt/a/agent","{brief}"]}` reads as
    `One` and serialises to the same text; `{"menu_agent_command":{"explorer":["/opt/a/agent","{brief}"],
    "reader":["/opt/a/agent","--small","{brief}"]}}` reads as `Roles` with `checker() == None` and serialises to
    the same text; `{"menu_agent_command":{"explorer":["/opt/a/agent"],"other":[]}}` and
    `{"menu_agent_command":{"checker":["/opt/a/agent"]}}` are refused.
  - `menu_agent_command_reads_from_a_settings_file_and_its_program_may_not_be_empty` (existing): its sentence
    stands for a list and for `explorer` of the roles form; a blank program of `checker` or `reader` is not a
    settings problem (SC-7).
  - `an_odd_menu_agent_env_name_is_not_a_settings_problem`: `{"menu_agent_env":["", "A=B", "PATH"]}` validates with
    no problem.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline settings`. Expected: the new tests fail to
  compile or fail.
- [ ] **Step 3:** Implement the types and the three fields. The three users of the key call `is_off()` where they
  called `is_empty()`.
- [ ] **Step 4:** Run the workspace run. Expected: pass; the characterisation files are changed only by the two new
  keys at their places.
- [ ] **Step 5:** Part 14's table: `menu_agent_command` "empty (off) | the agent mode's only switch: one command (a
  program and its arguments) for every role, or an object with `explorer`, `checker`, `reader`; empty means off";
  `menu_agent_env` "empty | names of environment variables handed to the agent program; names only, never values";
  `tool_paths.menu_runtime` "none | the runtime file agent mode plays menus with; without it no map is made".
- [ ] **Step 6: Commit.** `menu: the settings of agent mode's engine step`

### Task 2: The action and the note (`lazymkv-core`, the engine's lists)

**Files:**
- Modify: `crates/core/src/job.rs:592-` (the enum), `:829-831` (the row); `crates/core/src/job/tests.rs:992,1216,1440`
- Modify: `crates/core/src/review.rs:126-200` and its tests (`note_round_trips`, the spelling list)
- Modify: `crates/engine/src/owner.rs:114-115`, `crates/engine/src/steps.rs:1101-1139`,
  `crates/engine/src/testkit.rs:322-323`, `crates/engine/src/selftest.rs:802`
- Modify (scripted sequences that name the row's actions): `crates/fake-tools/tests/engine_ipc.rs:51,830,1639`,
  `engine_restart.rs:700,972`, `engine_tuning.rs:475`
- Modify: every place that lists `Note::MenuFilesNotKept` by name (search the workspace), for the new note beside it

**Interfaces:**
- Produces: `Action::MakeMenuMap` (unit variant, after `ExtractSubtitleEvidence`); `Note::MenuMapNotUsed`, spelled
  `menu_map_not_used`, the last of `Note::ALL: [Note; 18]`; `NO_EVENT_ACTIONS: [&str; 5]` with `"MakeMenuMap"`.
- The dispatch gets `(Action::MakeMenuMap, _) => step.make_menu_map()`; in this task `make_menu_map` returns the
  no-event result and does nothing (Task 7 fills it).

- [ ] **Step 1: The failing tests.** In `job/tests.rs` the three tests that pin the row expect
  `vec![Action::ExtractSubtitleEvidence, Action::MakeMenuMap, Action::Decide]`. In `review.rs`: `Note::ALL.len() ==
  18`, `Note::MenuMapNotUsed.as_str() == "menu_map_not_used"`, the round trip, and the spelling list with the new
  name last. One more in `job/tests.rs`, `resume_from_inspecting_and_from_decided_is_unchanged`: `Inspecting` resumes
  with `[Action::Probe]`, `Decided` with `[Action::Decide]`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline`. Expected: fail.
- [ ] **Step 3:** Implement; then the engine's lists and the scripted sequences.
- [ ] **Step 4:** The workspace run. Expected: pass.
- [ ] **Step 5: Commit.** `menu: the engine's action for a menu map, and its note`

### Task 3: The lowered start (`lazymkv-platform`)

**Files:**
- Modify: `crates/platform/src/lib.rs`
- Create: `crates/platform/src/cmdline.rs`, `crates/platform/src/win/user_start.rs`
- Modify: `crates/platform/src/win/mod.rs`, `crates/platform/Cargo.toml` (only a `windows-sys` feature, if one is
  missing; S3 for anything else)
- Test: `crates/platform/src/cmdline.rs` (unit tests), `crates/platform/tests/user_start.rs`

**Interfaces:**
- Consumes: `Spawn`, `GuardedChild`, `KillHandle`, `ProcessGuard`, `native_guard`, `security::child_environment`
  and `win/token.rs` (`own_token`, `token_facts`, `elevation_type`, `token_of_process`) as they are.
- Produces:

```rust
/// One start with the logged-on user's own rights. No stream of the new process is given back.
pub struct UserSpawn { pub program: PathBuf, pub args: Vec<String>, pub env: Vec<(String, String)>, pub cwd: PathBuf }

#[derive(Debug)]
pub enum UserStartError {
    NoDesktop,        // "no desktop of the user was found"
    NotTheUser,       // "the desktop belongs to another user or session"
    Raised,           // "the desktop's own program has raised rights"
    Os(io::Error),
}
impl fmt::Display for UserStartError  // the sentences above; Os as "the start failed: {kind}"

pub trait UserStarter: Send + Sync {
    fn start(&self, spawn: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError>;
}
/// Windows: the start of SC-2. Elsewhere: `plain_user_starter(native_guard())`.
pub fn native_user_starter() -> Arc<dyn UserStarter>;
/// A start through `guard` with the caller's own rights: for systems where the engine is not raised, and for tests.
pub fn plain_user_starter(guard: Arc<dyn ProcessGuard>) -> Arc<dyn UserStarter>;
/// Whether this process has raised rights (Windows: the token's elevation; elsewhere false).
pub fn process_is_raised() -> bool;

// cmdline.rs, compiled on every system
/// The command line `CommandLineToArgvW` splits back into `program` and `args`. Err for a NUL in any of them.
pub fn windows_command_line(program: &str, args: &[String]) -> Result<String, &'static str>;
/// The environment block: `NAME=value` items sorted by name without regard to ASCII case, each ended by one NUL,
/// the block by one more. Err for an empty name, a name holding `=` or NUL, a value holding NUL.
pub fn windows_env_block(pairs: &[(String, String)]) -> Result<Vec<u16>, &'static str>;
```

The Windows start, in this order; a failure after the process exists ends that process before the error is
returned:

1. `GetShellWindow`; none is `NoDesktop`. `GetWindowThreadProcessId` gives the shell's process.
2. `OpenProcess` with `PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION`.
3. The shell's token (`token_of_process`): its user must equal the engine's own token's user and its session the
   engine's session (`NotTheUser` otherwise); it must not be raised (`Raised` otherwise).
4. An attribute list with `PROC_THREAD_ATTRIBUTE_PARENT_PROCESS`; `CreateProcessW` with
   `EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT`, no handle
   inherited, the command line of `windows_command_line`, the block of `windows_env_block` over
   `child_environment(the engine's own variables, &spawn.env)`, the directory `spawn.cwd`.
5. The new process's token is checked as in 3.
6. A new Job Object with `KILL_ON_JOB_CLOSE`, the process assigned, the thread resumed.
7. The child's `take_stdout` and `take_stderr` give `None`; `killer()` ends the Job Object; `wait()` gives the exit
   code.

- [ ] **Step 1: The failing tests** in `cmdline.rs`:

```rust
#[test] fn a_command_line_quotes_as_the_system_splits() {
    let line = |p: &str, a: &[&str]| windows_command_line(p, &a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(line(r"C:\bin\a.exe", &["plain"]).unwrap(), r#""C:\bin\a.exe" plain"#);
    assert_eq!(line(r"C:\Program Files\a\a.exe", &["two words"]).unwrap(), r#""C:\Program Files\a\a.exe" "two words""#);
    assert_eq!(line(r"C:\bin\a.exe", &[""]).unwrap(), r#""C:\bin\a.exe" """#);
    assert_eq!(line(r"C:\bin\a.exe", &[r#"say "hi""#]).unwrap(), r#""C:\bin\a.exe" "say \"hi\"""#);
    assert_eq!(line(r"C:\bin\a.exe", &[r"C:\dir with space\"]).unwrap(), r#""C:\bin\a.exe" "C:\dir with space\\""#);
    assert_eq!(line(r"C:\bin\a.exe", &[r#"a\\"b"#]).unwrap(), r#""C:\bin\a.exe" "a\\\\\"b""#);
    assert_eq!(line(r"C:\bin\a.exe", &[r"back\slash"]).unwrap(), r#""C:\bin\a.exe" back\slash"#);
    assert!(line("C:\\bin\\a.exe", &["nul\0inside"]).is_err());
}
#[test] fn an_environment_block_is_sorted_and_ended_twice() {
    let block = windows_env_block(&[("b".into(), "2".into()), ("A".into(), "1".into())]).unwrap();
    assert_eq!(String::from_utf16(&block).unwrap(), "A=1\0b=2\0\0");
    assert!(windows_env_block(&[("".into(), "x".into())]).is_err());
    assert!(windows_env_block(&[("A=B".into(), "x".into())]).is_err());
    assert!(windows_env_block(&[("A".into(), "x\0y".into())]).is_err());
}
```

  In `tests/user_start.rs`: `a_plain_start_runs_the_program_and_gives_its_exit_code` (the plain starter starts the
  test's own stand-in program with an exit code of 7 and `wait()` gives `Some(7)`; `take_stdout()` is `None`);
  `a_plain_start_can_be_ended` (`killer()` ends a program that sleeps, within 5 seconds); and, `cfg(windows)` only,
  `the_native_start_either_starts_lowered_or_names_why_not` (it returns `Ok` or one of the three named errors, never
  `Os`, for the stand-in program; CI's runner has no desktop, so `NoDesktop` is what CI sees).
- [ ] **Step 2:** Run `CARGO test -p lazymkv-platform --locked --offline`. Expected: fail.
- [ ] **Step 3:** Implement `cmdline.rs`, the trait, the plain starter, `process_is_raised`, and the Windows start.
- [ ] **Step 4:** Run again. Expected: pass on the Mac (the Windows file is not compiled there).
- [ ] **Step 5: Commit.** `platform: a start with the logged-on user's own rights`

### Task 4: The listing signature and the named variables (`lazymkv-tools`)

**Files:**
- Modify: `crates/tools/src/menu_run/tree.rs`, `crates/tools/src/menu_agent/run.rs`, `crates/tools/src/menu_agent/role.rs`
- Modify: `crates/dev/src/cmd/menu_agent.rs` (the verb passes `env: &[]`)
- Test: the modules' own tests; `crates/fake-tools/tests/menu_agent_role.rs`

**Interfaces:**
- Produces:

```rust
// tree.rs
/// The listing signature of a job's `files.json` (SC-12). Err with `make_tree`'s sentence for a listing that
/// does not read.
pub fn listing_sig(job_dir: &Path) -> Result<String, String>;

// run.rs: one more field of RunPlan (and of RolePlan, handed on unchanged)
/// Variables handed to each role's agent on top of `agent_env`'s. A pair whose name equals one of `agent_env`'s
/// without regard to ASCII case is left out.
pub env: &'a [(String, String)],
```

- [ ] **Step 1: The failing tests.**
  - `listing_sig_is_the_sha256_of_the_sorted_path_size_lines`: a `files.json` of
    `[{"path":"BDMV/index.bdmv","size":280},{"path":"BDMV/BDJO/00000.bdjo","size":1024}]` gives the SHA-256 of the
    bytes `BDMV/BDJO/00000.bdjo|1024\nBDMV/index.bdmv|280\n`, computed in the test with `sha2`; the same listing in
    the other order gives the same value; a `files.json` that is not JSON gives `Err`.
  - `a_role_gets_the_plans_variables_and_cannot_have_path_replaced` (`menu_agent_role.rs`): the stand-in agent,
    asked to write its environment, shows `AGENT_KEY=made-up` for `env = [("AGENT_KEY","made-up"),("Path","x")]`
    and a `PATH` that is `agent_env`'s.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-tools --locked --offline listing_sig` and `CARGO test -p
  fake-tools --locked --offline --test menu_agent_role`. Expected: fail.
- [ ] **Step 3:** Implement. The case of the hex is the one `crates/core/src/menu/validate.rs` accepts for
  `listing_sig`; if it accepts both, lower case.
- [ ] **Step 4:** The workspace run. Expected: pass.
- [ ] **Step 5: Commit.** `menu: the listing signature from a job's listing; named variables for the agent`

### Task 5: Decide reads the job's map (`lazymkv-engine`)

**Files:**
- Modify: `crates/engine/src/file_phase.rs:396-440`, `crates/engine/src/steps.rs:2964-` (`title_doc` and the two
  callers that build the same inputs, `plain_path_of` and `free_copy`), `crates/engine/src/relay.rs:101-161`
- Modify: `crates/engine/src/menu_keep.rs` (`apply_note`)
- Test: `crates/engine/src/file_phase.rs` and `relay.rs` test modules; `crates/fake-tools/tests/engine_menu_map.rs`
  (created here, grown in Task 9)

**Interfaces:**
- Consumes: `lazymkv_dev::cmd::decide::{read_menu_pair, menu_input, rec_folder, MenuInput, DecideInputs}`;
  `lazymkv_core::menu::FILE_NAME`.
- Produces:

```rust
// file_phase.rs
/// The menu input of a job folder: None when the folder has no `menu-map.json`; Err with one line for each
/// problem when the map, or the off-decisions beside it, does not read.
pub fn job_menu(ctx: &Ctx, job_dir: &Path, key: &str, inputs: &DecideInputs) -> Option<Result<MenuInput, Vec<String>>>;

// menu_keep.rs: the note is named by the caller; exactly one of that note is kept
pub fn apply_note(record: &mut JobRecord, note: Note, change: NoteChange);
```

Both input builders end by setting `inputs.menu` from `job_menu`, in one place that `title_doc`, `plain_path_of` and
`free_copy` all go through. On `Err`: `inputs.menu` stays `None`; `job.log` gets `menu map: not used: <line>` for
each line; the note `menu_map_not_used` is set with the detail `the job's menu map does not read`. The relay adds
`--menu <job folder>/menu-map.json` when the file exists and the caller typed no `--menu`.

- [ ] **Step 1: The failing tests.**
  - `a_job_with_a_map_decides_with_it` (`engine_menu_map.rs`): a scripted job of the Java-menu fixture step 3's
    test uses; the test writes a made-up valid map (the fixture of `crates/core/src/menu`'s tests, with the job's
    disc ID) into the job folder before `ProbeDone`. Expected: `decide.json` has the key `menu`, placed before the
    two version keys, whose identity says the map matches; the job has no `menu_map_not_used` note.
  - `a_map_of_another_disc_is_shown_and_does_not_act`: the same with another disc ID. Expected: the `menu` key says
    the map is for another disc; the kept streams equal the run without a map.
  - `a_map_that_does_not_read_decides_as_today`: `menu-map.json` holding `{`. Expected: `decide.json` equals the
    run without a map byte for byte; `job.log` has a line starting `menu map: not used: `; the note is set.
  - `the_relay_names_the_jobs_map` (`relay.rs`): `child_words` for a job folder with the file holds `--menu` and
    the file's path once; without the file, and with a typed `--menu other.json`, it adds none.
- [ ] **Step 2:** Run the two test targets. Expected: fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The workspace run. Expected: pass; every existing `decide.json` comparison is unchanged.
- [ ] **Step 5: Commit.** `menu: Decide reads the job's own menu map`

### Task 6: The runner (`lazymkv-tools`, `lazymkv-menu-run`)

**Files:**
- Create: `crates/tools/src/menu_agent/job.rs`, `crates/tools/src/bin/lazymkv-menu-run.rs`
- Modify: `crates/tools/src/menu_agent/mod.rs`, `crates/tools/Cargo.toml` (the program, as `lazymkv-menu` is named)
- Test: `crates/fake-tools/tests/menu_agent_job.rs` (with `fake-agent`, `fake-menu-runtime` and the fixtures
  `menu_agent_run.rs` uses)

**Interfaces:**
- Consumes: `make_tree`, `listing_sig`, `read_runtime`, `check_files`, `run_session`, `SessionRequest`, `Pictures`,
  `run_disc`, `RunPlan`, `RunLimits`, `AgentCommands`, `Profile`, `plain_name`, `ToolCtx`; the session lock's way of
  holding a file (`menu_run::session`); `lazymkv_platform::process_is_raised`.
- Produces:

```rust
pub const JOB_FORM: &str = "lazymkv menu agent job v1";
pub const PLAN_FILE: &str = "menu-agent-plan.json";   // in the job folder, written by the engine
pub const STOP_FILE: &str = "menu-agent.stop";        // in the job folder, written by the engine to end a run
pub const END_FORM: &str = "lazymkv menu agent job end v1";
pub const END_FILE: &str = "end.json";                // in HOME/<job>, written last by the runner
pub const LOCK_FILE: &str = "run.lock";               // in HOME
pub const FIRST_SESSION_SECONDS: u32 = 60;
pub const FIRST_SESSION_SCRIPT: &[u8] = b"wait 3000\nstate\n";
/// The stages a job can end in before or after the run's own (`run::STAGES`).
pub const JOB_STAGES: [&str; 6] = ["rights", "plan", "runtime", "tree", "first-session", "clean-up"];

pub struct JobPlan {
    pub job: String,            // the job's ID: the slug, the disc tree's name, the run's job name
    pub job_dir: PathBuf,
    pub home: PathBuf,          // HOME, full path
    pub runtime: PathBuf,       // the runtime file
    pub disc_id_sha1: String,
    pub date: String,           // YYYY-MM-DD
    pub commands: AgentCommands,
    pub env: Vec<String>,       // names only
    pub menu: PathBuf,          // lazymkv-menu
    pub worker: PathBuf,        // lazymkv-ocr
    pub keep_days: u32,
    pub profile: Profile,
}
impl JobPlan { pub fn from_json(bytes: &[u8]) -> Result<JobPlan, String>; pub fn to_json(&self) -> Vec<u8>; }

pub struct JobEnd { pub ok: bool, pub stage: String, pub reason: String, pub seconds: u64 }
impl JobEnd { pub fn from_json(bytes: &[u8]) -> Result<JobEnd, String>; pub fn to_json(&self) -> Vec<u8>; }

pub fn job_home(home: &Path, job: &str) -> PathBuf;     // HOME/<job>
pub fn run_folder(home: &Path, job: &str) -> PathBuf;   // HOME/<job>/run
/// The names of `names` that are allowed (question 2) and set, with their values, and the names left out.
pub fn named_env(names: &[String], get: &dyn Fn(&str) -> Option<String>) -> (Vec<(String, String)>, Vec<String>);
/// Removes, under the lock: what an earlier job of this HOME left under the runtime's root, and each
/// HOME/<job> whose newest file is older than `keep_days` days. Never follows a link; never touches a name
/// that is not a folder of HOME.
pub fn prune(home: &Path, root: &Path, keep_days: u32, now_unix: u64, on_line: &mut dyn FnMut(&str));
/// One job's whole work. Writes END_FILE whenever HOME/<job> could be made.
pub fn run_job(ctx: &ToolCtx, plan: &JobPlan, raised: bool, get_env: &dyn Fn(&str) -> Option<String>,
               now_unix: u64, on_line: &mut dyn FnMut(&str)) -> JobEnd;
```

`run_job` in order, each failure ending the job at the named stage with the fixed sentence:

| Stage | Does | Ends with |
|---|---|---|
| `rights` | refuses when `raised` | `the runner has raised rights` |
| `plan` | `plain_name(job)`; `HOME` exists or is made; the lock `HOME/run.lock` is taken; `HOME/<job>` is made anew; `prune` | `the job's name is refused`, `another agent run is going`, `a folder of this job exists already`, `the work folder cannot be made` |
| `runtime` | `read_runtime`, `check_files`; `HOME` not inside the root | their own sentences; `the work folder lies inside the runtime's root` |
| `tree` | `make_tree(job_dir, ROOT/disc/<job>)`; `listing_sig` | `make_tree`'s sentences |
| `first-session` | one session `<job>.first/s1` (SC-13), removed afterwards | `the menu runtime did not play a first session` |
| the run's own | `run_disc` with `run = HOME/<job>/run`, `disc = job = slug = <job>`, the disc ID, the signature, `RunLimits::default()`, `keep_sessions: false`, `env` from `named_env` | `RunEnd`'s stage and reason |
| `clean-up` | removes `ROOT/disc/<job>` (from `tree` on, whatever the end) | on a run that was `ok`, a tree that cannot be removed leaves `ok` and adds a line |

The program `lazymkv-menu-run`: `lazymkv-menu-run job PLANFILE` builds its `ToolCtx` as `lazymkv-dev menu run`
does, starts a thread that looks for `<job_dir>/menu-agent.stop` twice a second and cancels the context's token,
calls `run_job` with `process_is_raised()`, and exits 0 when an end record was written, 2 otherwise.
`lazymkv-menu-run rights OUT` writes one line to the file `OUT` and exits 0: `raised=<yes|no>` followed by
`session=<n>` on Windows.

- [ ] **Step 1: The failing tests** in `menu_agent_job.rs`:
  1. `a_job_makes_its_map_and_removes_its_tree`: the stand-in agent plays the fixture run on a made-up job folder.
     Expected: `JobEnd { ok: true, .. }`; `HOME/<job>/run/map/menu-map.json` reads with `core::menu::read`, its
     `disc.slug` is the job's ID, its `disc_id_sha1` the plan's, its `listing_sig` equals `listing_sig(job_dir)`;
     `ROOT/disc/<job>` and `ROOT/run/<job>.first` are gone; `end.json` reads back as the returned `JobEnd`.
  2. `a_raised_runner_does_nothing`: `raised = true` gives stage `rights` and makes no folder.
  3. `a_missing_runtime_file_starts_no_agent`: stage `runtime`; the stand-in agent's start count is 0.
  4. `a_changed_runtime_file_starts_no_agent`: one byte of a file of the runtime changed; stage `runtime`; count 0.
  5. `a_runtime_that_does_not_play_starts_no_agent`: the stand-in runtime in its "Java did not start" mode; stage
     `first-session`; count 0; the tree is gone.
  6. `a_failed_run_hands_over_no_ok`: the stand-in agent's failing mode; `ok` is false with the run's stage; the
     tree is gone.
  7. `the_stop_file_ends_a_run`: the stand-in agent in its waiting mode, the context's token cancelled after one
     second; the job ends within 15 seconds, `ok` false; the tree is gone.
  8. `a_second_job_cleans_up_after_a_cut_short_one`: `HOME/<old>` without an end record, `ROOT/disc/<old>` and
     `ROOT/run/<old>` present; after the new job both are gone and `HOME/<old>` stays (it is young).
  9. `an_old_run_folder_is_removed_and_a_young_one_kept`: `keep_days = 7`, `now_unix` set 8 days and 6 days after.
  10. `prune_leaves_what_it_did_not_make`: a folder `ROOT/disc/other` with no `HOME/other` stays; a link named as
      a job in `HOME` is not followed.
  11. `the_plan_file_round_trips`: a `JobPlan` whose command is `["C:\\Program Files\\agent\\agent.exe", "--say",
      "a \"b\"", "{brief}"]` equals itself after `to_json` and `from_json`; a file of another form is refused.
  12. `named_env_leaves_out_what_is_reserved`: for `["AGENT_KEY", "", "A=B", "LAZYMKV_X", "path", "UNSET"]` with
      `AGENT_KEY` and `path` set, the pairs are `[("AGENT_KEY", ..)]` and the names left out are the other five.
- [ ] **Step 2:** Run `CARGO test -p fake-tools --locked --offline --test menu_agent_job`. Expected: fail.
- [ ] **Step 3:** Implement `job.rs` and the program.
- [ ] **Step 4:** Run the test target, then the workspace run. Expected: pass.
- [ ] **Step 5: Commit.** `menu: the runner, one job's menu map with the user's own rights`

### Task 7: The engine's step (`lazymkv-engine`)

**Files:**
- Create: `crates/engine/src/menu_map.rs`
- Modify: `crates/engine/src/steps.rs` (`RealSteps` holds an `AgentSeam`; `make_menu_map`),
  `crates/engine/src/native.rs:327` (`binary_paths` also gives `lazymkv-menu` and `lazymkv-menu-run` beside the
  engine), `crates/engine/src/tuning.rs:309-316` (`refresh_skips` gains `menu-agent-plan.json` and `menu-agent.stop`), `crates/engine/src/testkit.rs`
- Test: `crates/engine/src/menu_map.rs` test module (a counting starter and temp folders; no process)

**Interfaces:**
- Consumes: Tasks 1 to 6; `menu_keep::{NoteChange, apply_note}`; `Store::job_log`; `Host::user_writable`;
  `lazymkv_tools::menu_agent::job::{JobPlan, JobEnd, PLAN_FILE, STOP_FILE, END_FILE, job_home, run_folder,
  named_env}`;
  `AgentCommands::check`; `lazymkv_core::menu::{read, FILE_NAME, MAP_MAX_BYTES}`.
- Produces:

```rust
pub const MARK_FILE: &str = "menu-agent.json";
pub const MARK_FORM: &str = "lazymkv menu agent step v1";
pub const RUNNER_SECONDS: u64 = 14_400;
pub const STOP_WAIT_SECONDS: u64 = 20;
pub const END_MAX_BYTES: u64 = 64 * 1024;
pub const SENTENCE_MAX: usize = 200;

/// What the step needs from outside the job; the tests give a counting starter and temp folders.
pub struct AgentSeam {
    pub starter: Arc<dyn UserStarter>,
    pub home: Option<PathBuf>,        // SC-4; None when it is not known
    pub runner: Option<PathBuf>,      // lazymkv-menu-run beside the engine
    pub menu: Option<PathBuf>,
    pub worker: Option<PathBuf>,
    pub lock: Arc<Mutex<()>>,         // SC-14
    pub env: Arc<dyn Fn(&str) -> Option<String> + Send + Sync>,
}

/// The mark: `{"form", "state": "started"|"ended", "outcome": "map"|"no_map", "line", "started", "ended"}`.
pub enum MarkState { Started, Ended }
pub enum Outcome { Map, NoMap }
pub struct Mark { pub state: MarkState, pub outcome: Option<Outcome>, pub line: String, pub started: u64, pub ended: Option<u64> }

/// The whole step for one job. Calls `log` for each `job.log` line and gives the note's change.
pub fn make_for_job(seam: &AgentSeam, host: &dyn Host, job_dir: &Path, record: &JobRecord, settings: &Settings,
                    cancel: &CancelToken, log: &mut dyn FnMut(&str)) -> NoteChange;

/// A file of a folder the user can write: every part of `path` below `below` a real folder, the file a
/// regular file and no link, at most `max` bytes read.
pub fn read_user_file(below: &Path, path: &Path, max: u64) -> Result<Vec<u8>, &'static str>;
/// A sentence from such a file as it may enter job.log: printable ASCII, at most SENTENCE_MAX characters;
/// anything else becomes "(a reason that cannot be shown)".
pub fn shown_sentence(text: &str) -> String;
```

The step in order. A gate's line is written once; the lines are fixed text (`<...>` filled as said):

| Condition | `job.log` | Note |
|---|---|---|
| the mode is off | nothing | left |
| a mark with `state: ended` | nothing (the line was written then) | left |
| a mark with `state: started` | `menu map: not made: an earlier run for this job was cut short and is not started again`; the mark becomes `ended`, `no_map` | set |
| no `menu-files` folder in the job | `menu map: not made: the job kept no menu files` | left (SC-9) |
| no disc ID | `menu map: not made: the disc has no disc ID, so no map could act` | set |
| `tool_paths.menu_runtime` not set | `menu map: not made: no menu runtime is named (tool_paths.menu_runtime)` | set |
| a program missing or user-writable | `menu map: not made: <name> is not beside the engine` or `... <name> can be changed without administrator rights` | set |
| `AgentCommands::check` refuses | `menu map: not made: the agent command is refused: <its sentence>` | set |
| `home` is `None` | `menu map: not made: the user's own folder is not known` | set |
| the lock is waited for and a cancel comes | nothing; no mark | left |
| the start fails | `menu map: not made: <UserStartError's sentence>`; the mark `ended`, `no_map` | set |
| the runner is started | `menu map: the agent run started (it can take up to 3 hours)` | left |
| a cancel while it runs | the stop file, the wait, the end of the Job Object; nothing more is written, the mark stays `started` | left |
| `RUNNER_SECONDS` pass | as a cancel, then `menu map: not made: the run did not end in its time` | set |
| the end record does not read | `menu map: not made: the run left no end record` | set |
| the end record says not ok | `menu map: not made: <stage>: <shown_sentence(reason)>` | set |
| the map does not read | `menu map: not made: the run's map does not read: <first problem>` | set |
| the map names another disc | `menu map: not made: the run's map names another disc` | set |
| the map is copied | `menu map: made in <n> s` | removed |

Before the start the engine writes, each as a whole file put in place by a rename: the mark (`started`) and the
plan file (`JobPlan` with the job's ID, the job folder, `home`, the runtime's path, the disc ID, `host.local_date()`,
the commands of the setting, the names of `menu_agent_env`, the two programs, `retention_days`, SC-10's profile).
The runner is started with `UserSpawn { program: runner, args: ["job", <plan file>], env: the allowed names of
menu_agent_env that are set in the engine's own environment, cwd: the runner's folder }`. The wait looks at the
child, the cancel token and the clock at least once a second. The map's bytes are written to
`<job folder>/menu-map.json` as read, by a rename, and only then the mark becomes `ended`, `map`. A line the
caller's `log` cannot take is not an error of the step.

`steps.rs`: `make_menu_map` calls `make_for_job` with the step's `log` and hands the note's change over with
`post_edit` and `apply_note(record, Note::MenuMapNotUsed, change)` (not when cancelled), and always returns the
no-event result.

- [ ] **Step 1: The failing tests** in `menu_map.rs`, each with a starter that counts its calls and, where a run is
  needed, runs a closure in place of the runner (the closure writes the end record and the map into `home`):
  1. `the_mode_off_does_nothing`: no line, no file in the job folder, the starter not called, `NoteChange::Leave`.
  2. `each_gate_writes_its_line_and_starts_nothing`: one case for each gate row of the table, asserting the exact
     line, the note's change and a starter count of 0; for the gates after the mark none writes a mark.
  3. `a_made_map_is_put_into_the_job_folder`: the closure leaves a valid map with the job's disc ID. Expected: the
     two lines (`started`, `made in`), `menu-map.json` equal to the closure's bytes, the mark `ended` and `map`,
     `NoteChange::Remove`, the plan file reads as a `JobPlan` with the job's ID and SC-10's profile.
  4. `the_plan_file_holds_names_and_no_values`: `menu_agent_env = ["AGENT_KEY"]` with the value `made-up-secret`
     in the seam's environment. The plan file, the mark and the lines do not hold `made-up-secret`; the starter's
     `UserSpawn.env` holds the pair.
  5. `a_failed_run_says_its_stage_and_reason`: the end record `{ok: false, stage: "explore", reason: "the explorer
     ran out of time"}` gives `menu map: not made: explore: the explorer ran out of time` and the note set.
  6. `a_cancel_ends_the_runner_and_writes_nothing_more`: a runner that never ends; the token is cancelled after
     the start. Expected: the stop file exists, the child's `killer` was used within `STOP_WAIT_SECONDS` (the test
     shortens it through a `#[doc(hidden)]` variant with the waits as arguments), `make_for_job` returns, the mark
     is `started`, the only line is the start line.
  7. `a_job_with_a_started_mark_is_never_started_again`: the job of test 6 run again: the "cut short" line, the
     starter's count still 1, the mark `ended`.
  8. `a_link_in_place_of_the_end_record_is_not_read` (`cfg(unix)`): `end.json` a link to a readable file with a
     valid end record; the line is `... the run left no end record`.
  9. `a_map_over_its_limit_is_not_read`: a map of `MAP_MAX_BYTES + 1` bytes; `... the run's map does not read: ...`.
  10. `a_map_of_another_disc_is_not_adopted`: a valid map with another disc ID; its line; no `menu-map.json`.
  11. `a_reason_with_control_characters_is_not_shown`: a reason holding a line feed and an escape character gives
      `(a reason that cannot be shown)` in the line.
  12. `the_runner_is_given_its_time_and_no_more`: with the shortened waits, a runner that outlives the limit is
      asked to stop, ended, and the line is `... the run did not end in its time`.
  13. `a_second_job_waits_for_the_lock_and_answers_a_cancel`: the lock held by the test; `make_for_job` on another
      thread returns within 3 seconds of a cancel, with no line and no mark.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-engine --locked --offline menu_map`. Expected: fail.
- [ ] **Step 3:** Implement `menu_map.rs`, the seam in `RealSteps` (the native one: `native_user_starter()`, `home`
  by SC-4, the programs from `binary_paths`, the process's environment), `make_menu_map`, the mirror's two skips.
- [ ] **Step 4:** The workspace run. Expected: pass.
- [ ] **Step 5: Commit.** `menu: the engine's step, a menu map for a job`

### Task 8: The dev verb, the release, CI

**Files:**
- Modify: `crates/dev/src/cmd/menu.rs` and the verb's table and usage text
- Modify: `.github/workflows/release.yml` (the build line), `packaging/release/assemble.ps1:123` (`$programs`),
  `.github/workflows/ci.yml:268-280` (the kept Windows programs gain `target/debug/lazymkv-menu-run.exe`)
- Modify: `crates/engine/src/selftest.rs` only if a release's file list is checked there
- Test: `crates/dev` verb tests as the other `menu` verbs have them

**Interfaces:**
- Produces: `lazymkv-dev menu user-start PROGRAM [ARG...]`: starts `PROGRAM` through `native_user_starter()` in the
  program's own folder with no extra variable, waits, prints `started` and then `exit <code>`, or prints the
  `UserStartError`'s sentence and exits 2. It is for the proof of B4 and for nobody's daily use.
- The release's `bin` folder holds five programs: the three of today, `lazymkv-menu.exe`, `lazymkv-menu-run.exe`.

- [ ] **Step 1: The failing test:** `menu_user_start_runs_a_program_and_prints_its_exit` (not `cfg(windows)`; the
  plain start): the stand-in program with exit 3 prints `started` and `exit 3`; a program that does not exist
  prints the start's failure and exits 2.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-dev --locked --offline menu_user_start`. Expected: fail.
- [ ] **Step 3:** Implement the verb; change the two workflow files and the packaging script. The release's
  licence and notice steps are not changed (no new crate).
- [ ] **Step 4:** The workspace run. Expected: pass. The release workflow's own run is CI's (it runs for a pull
  request that touches `crates/**` or `packaging/**`).
- [ ] **Step 5: Commit.** `menu: the proof's start verb; the release holds the menu tool and the runner`

### Task 9: The whole job, tested (`fake-tools`)

**Files:**
- Modify: `crates/fake-tools/tests/engine_menu_map.rs` (Task 5 made it)
- Modify: the test support the engine's process tests share, for an engine whose seam is the plain starter and a
  `home` under the test's folder (an environment variable read only by the test build is not added: the seam is
  set through the test kit)

**Interfaces:**
- Consumes: everything above; `fake-agent`, `fake-menu-runtime`, step 3's Java-menu fixture.

- [ ] **Step 1: The tests** (each a whole scripted job through the real engine code with the stand-ins):
  1. `a_job_with_the_mode_on_files_with_its_map`: `menu_agent_command` the stand-in agent, `tool_paths.menu_runtime`
     the stand-in runtime. Expected: `job.log` has the start line and `menu map: made in`; `<job>/menu-map.json`
     equals `HOME/<job>/run/map/menu-map.json`; `decide.json` has `menu` and its identity matches; no
     `menu_map_not_used` note; no folder `ROOT/disc/<job>`; the job reaches the state it reaches without the mode.
  2. `the_mode_off_is_todays_job`: the same job with the mode off: `job.log` holds no `menu map:` line,
     the job folder no `menu-agent` file and no `menu-map.json`, and
     `decide.json` equals the stored expectation the existing test of that fixture uses.
  3. `a_failed_agent_changes_nothing_but_the_line_and_the_note`: the stand-in agent's failing mode. `decide.json`
     equals test 2's; one `menu map: not made:` line; the note is set with the same sentence.
  4. `an_engine_stopped_in_a_run_goes_on_without_a_second_start`: the stand-in agent's waiting mode; the engine is
     shut down while the runner runs and returns within 30 seconds; no runner or agent process is left; after the
     restart the job reaches Decide, `job.log` has the "cut short" line, and the stand-in agent's start count is 1.
  5. `a_replay_reads_the_jobs_map`: `lazymkvctl decide --job` for test 1's job prints the `menu` key the engine's
     file has.
- [ ] **Step 2:** Run `CARGO test -p fake-tools --locked --offline --test engine_menu_map`. Expected: tests
  1, 3, 4 and 5 fail before the wiring of the test kit; pass after.
- [ ] **Step 3:** The workspace run and the worker's own tests. Expected: pass; the count against the baseline is
  recorded in the ledger.
- [ ] **Step 4: Commit.** `menu: a whole job with agent mode, tested with the stand-ins`

### Task 10: The documents

**Files:**
- Create: `docs/menu-agent/step-5-engine-step.md`
- Modify: `docs/menu-agent/agent-harness.md`, `docs/menu-agent/menu-command.md`, `README.md` where it speaks of the
  settings (if it does)
- Modify: `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` (amendments, dated, at the parts they
  change: 8.3 the first session; 8.6 the work folder and the rights; 8.8 the profile; 9 the files of the job
  folder), `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md` (the job folder's table: `menu-map.json`,
  `menu-agent.json`, `menu-agent-plan.json`)

- [ ] **Step 1:** `agent-harness.md`: who starts the agent now (the runner, with the user's own rights, in the
  logged-on session); the variables (the system's named ones, `PATH`, and the names of `menu_agent_env`); the
  **plain-words warning** of part 11, word for word in the settings' documentation too: what the agent program is
  given (the brief, a work folder, the menu tool and through it pictures and text of the disc's menus), that
  whatever that program sends to its maker's service leaves the machine and lazymkv neither sees nor limits it,
  that it runs with the user's own rights and can do what the user can, and that the mode is off until the user
  names a command. The worked example of question 6.
- [ ] **Step 2:** `menu-command.md`: the program `lazymkv-menu-run` (its two verbs, the plan file, the stop file,
  `HOME`, the end record, what it removes and when), and the verb `menu user-start`.
- [ ] **Step 3:** The notes `step-5-engine-step.md`, in the form of the first pull request's notes: what the pull
  request holds; every SC ruling as built; a section "Found while building" for the SD rulings; known limits; what
  it does not hold; what no step holds yet. The proofs' sections are filled by Tasks 11 to 13.
- [ ] **Step 4:** The amendments and the job folder's table.
- [ ] **Step 5:** Search every changed and new file for a private name (Global Constraints). Expected: none.
- [ ] **Step 6: Commit.** `menu: the documents of agent mode's engine step`

### Task 11: The proofs on the Mac, the whole-branch review, stop A (the controller)

- [ ] **Step 1 (P1, the signature).** For one disc whose key map and stored listing are both private, the
  `listing_sig` of a job folder made from that listing against the key map's value. Equal, or the variant that is
  equal built in (SC-12), or S5. Only "equal" or the variant's name goes into the notes.
- [ ] **Step 2 (P2, the runner on a real disc's files).** A job folder made privately from the stored capture of
  the first pull request's proof disc (`files.json`, `nav`, `menu-files`, `meta.json`), the runtime file of the
  session tool's proof root, and the stand-in agent playing that disc's stored run back. `lazymkv-menu-run job`
  once. Expected: an end record with `ok`; a map whose entries equal the first pull request's proof map for that
  disc entry for entry, apart from the slug, the signature and the date; the tree removed. Counts only in the
  notes.
- [ ] **Step 3 (P3, Decide).** `lazymkv-dev decide` on that disc's recording with `--menu` naming P2's map: the
  `menu` block says the identity matches. Nothing of its text goes into the notes.
- [ ] **Step 4:** P2's run folder and logs are copied to `~/lazymkv-menu-spike/out/agent-mode-engine-step/` and
  compared (sizes, SHA-256) before any proof folder is removed; nothing is removed without the owner's word.
- [ ] **Step 5:** The whole-branch review on opus, split by area (the settings, the action and Decide; the lowered
  start; the runner; the engine's step and the whole-job tests; the release and the documents), each reviewer
  given the code and this plan, not the implementers' reports. Findings are fixed, or recorded as known limits
  with the owner's question beside them.
- [ ] **Step 6:** The workspace run and the worker's tests on the final head; the count against the baseline.
- [ ] **Step 7:** The notes' proof sections. Commit: `menu: the notes of agent mode step 5, part 2`.
- [ ] **Step 8: Stop A.** The results, and three questions each by name: push the branch? open a draft pull
  request? download CI's Windows programs when the run is green? CI is not polled; the owner says when it ended.

### Task 12: The proof on the mini PC, stop B (the controller)

Only after stop A's answers and CI's green run, and only with stop B's answers (B1 to B7 above, B2, B3 and B6 each
by name).

- [ ] **Step 1:** B1's reads. A pending restart or a running job ends the step until the owner says when.
- [ ] **Step 2:** B2 and B3.
- [ ] **Step 3 (B4, one item first).** The lowered start alone. Expected in the file the runner's `rights` verb
  wrote: `raised=no` and the logged-on session's number; the verb printed `started` and `exit 0`. The verb does not
  report the user, so the user is read from the file's owner: the logged-on user (a file a raised process makes
  belongs to the Administrators group). Anything else is S1, and nothing further runs.
- [ ] **Step 4 (B5).** The runner through the same start with the stand-in agent. Expected: as P2 on the Mac, entry
  for entry. The run folder and the logs are fetched and compared. S2 when the launcher refuses.
- [ ] **Step 5 (B6).** The engine itself with a disc in the drive. Expected: the job's `job.log` has the start line
  and `menu map: made in`; the job folder has `menu-map.json` and the mark; `decide.json` has the `menu` block with
  a matching identity; the job is filed or held exactly as the sheet says; the engine's task stopped and started
  cleanly once while no run was going. The job's `job.log`, `decide.json`, `menu-map.json` and mark, and the run
  folder, are fetched and compared.
- [ ] **Step 6:** One more reading with the mode off on that build: a job's `job.log` holds no `menu map:` line (a
  second disc, or the same disc again, as the owner chooses).
- [ ] **Step 7 (B7).** Only after every fetch read back clean. The notes' section "The proof on Windows" (counts
  and seconds only). A push of the notes is asked by name, after CI's run in progress, if any, has ended.

### Task 13: A real agent program, stop C, the final stop (the controller)

Only with question 5's yes.

- [ ] **Step 1:** The owner installs and signs in the agent program on the mini PC and says so. The settings get
  the owner's command line (typed by the owner or from the owner's private notes; it enters no committed file).
- [ ] **Step 2: Stop C.** The disc, the expected time and cost, and the question by name. With the yes: the disc in
  the drive, one job. Afterwards: the map against the key map where the disc has one (entries right, wrong,
  missing: counts), each role's seconds, and each role's record read privately with the first pull request's
  audit. S7 when a role gives no accepted answer or the audit finds a breach. The logs are fetched before anything
  is removed.
- [ ] **Step 3:** The owner decides whether more discs follow here.
- [ ] **Step 4: The final stop.** The notes complete; the pull request's text (no agent line, no private name);
  the question whether it is marked ready. The merge is the owner's.

## What this pull request does not hold

- **The runtime in a release** (question 4): nothing is built, pinned or shipped; the two versions a map's `made`
  block lacks (SA-18) come with it.
- **A second try for a job** (SC-6). A run cut short, or failed by a passing fault, costs that job's map.
- **A setting for the player's profile or the time stops** (SC-10, SC-15).
- **A self-test of the mode**, and anything in `status` or on the review sheet that shows a run's progress. The
  job's state stays as it is for up to three hours; `job.log` has the start line.
- **A check of free disk space** before a run (step 4's known limit stands).
- **A map for a disc without a disc ID**, and any map for a DVD.
- **The agent's rights lowered below the user's.** The agent has the user's own rights, as the design says.
- **Acceptance on more than the discs the owner chooses at stop C.**

## What no step holds yet

- The release's runtime, its design and its licences.
- A user's own languages, region and country for the player's profile.
- The owner's rulings still open from the earlier steps (T5-3 first), which this pull request does not need.
- A measurement of menu sessions while a rip runs at the same time (ST-14); B6 is the first time both can happen,
  and what it shows goes into the notes.
