# Agent mode, step 4: the session tool

These are the notes of step 4 of agent mode, second pull request, branch `claude/agent-mode-session-tool`. The plan is
`docs/superpowers/plans/2026-12-10-menu-agent-mode-session-tool.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"). The notes of the first pull request of
step 4 are `docs/menu-agent/step-4-map-builder.md`. The notes are written for the owner and for whoever builds step 5.
"Ruling" below means a decision with its reason and its cost if it is wrong. The plan's rulings are named ST-1 to ST-20.
Rulings made while the build ran are named in their own place below. The command, the runtime file and the layout are
described in `docs/menu-agent/menu-command.md`; these notes do not repeat them.

These notes are in two halves. The first is what the pull request holds and does not hold, the owner's answers, every
ruling, and the known limits. The second, from "Proofs" on, is the proofs, what the review found and the tests'
counts.

## What this pull request holds

A way to play a disc's menu one session at a time through a contained runtime, to give an agent program one command to
do it with, and to check that a map's stored scripts still give their stored effects. No agent is started.

- **The disc tree** (`lazymkv-tools::menu_run::tree`, `lazymkv-platform::make_sparse_file`): the files a job kept,
  copied, and an empty sparse stand-in for every clip the job's listing names, so a tree takes no space for the video.
- **The runtime file and the launch** (`runtime.rs`, `launch.rs`): one JSON file that tells lazymkv where the launcher
  and the driver are, how the launcher reports and the SHA-256 of every file that must not change; a launcher started
  through the platform's process guard with a time limit, a cancel, bounded output and the reading of the Windows
  launcher's last line.
- **One session** (`session.rs`, `ppm.rs`, `shown.rs`): the folders, the checks, the launch, the log read back, the
  pictures converted to PNG in full and half size, and the log lines an agent may be shown.
- **The agent's command** `lazymkv-menu` (`command.rs` and the program `src/bin/lazymkv-menu.rs`): `play`, `check` and
  `status`, bound to one role by a state file beside the program.
- **The replayer** (`replay.rs`): plays a map's scripted entries again and judges each entry against the effect the
  map stores, in the form the map builder's `apply_replays` reads.
- **The three briefs** (`briefs.rs` and `briefs/*.md`): what the explorer, the checker and the reader are told. The
  lines, codes, limits and refusals a brief states are held to the code by tests; the rest is typed text.
- **Three developer verbs** of `lazymkv-dev menu`: `tree`, `replay` and `bind`.
- **A stand-in runtime** for tests (`fake-menu-runtime` in the `fake-tools` crate): a small program that plays a
  made-up menu so that the session code can be tested without a disc or a launcher.
- **A CI step** that keeps the two Windows programs, `lazymkv-dev.exe` and `lazymkv-menu.exe`, as built by the Windows
  test job (the artifact `menu-tools-windows`, kept 14 days; ST-12).
- **Two documents**: `docs/menu-agent/menu-command.md` and these notes.

One new line in `Cargo.lock`: `sha2` in the dependency list of `lazymkv-tools` (an edge to a package that is already in
the workspace; ST-3). No new package.

## What this pull request does not hold

- **Starting the agent** (the design's part 8.2, item 5): the command line with its two placeholders, the Job Object
  and the time caps for a role, the role's output file, the answer's check, the stages in their order, the wait after
  a role, the split of `build_all` (FR-1) and the reader's working folder. Step 5's first pull request.
- **Text recognition on a menu frame** for the guard (MB-8), as a mode of the `lazymkv-ocr` worker. Step 5's first pull
  request.
- **The engine's step and the setting** (parts 8.3 and 9). Step 5.
- **The runtime in the release.** The driver is C against libbluray and the launcher is C; both exist only on a local
  branch and were built by hand. Nothing in the repository builds them, pins their sources or carries their licences,
  and the main design ships neither Java nor a disc library. This needs its own design before step 5's second pull
  request. The runtime file (ST-6) is where its answer plugs in.

## The owner's answers

The owner said "Approve it" to the plan, which means the recommended answer of each of its four questions:

1. **Does this pull request stop short of starting the agent?** Yes (ST-1).
2. **One try of the new explorer brief with a real agent, on one disc, on the Mac?** Yes (ST-2).
3. **May `lazymkv-tools` use the `sha2` crate?** Yes (ST-3).
4. **How large is the run on the Windows machine?** The Windows step's size: the first disc three times an entry and
   the other twelve once, 331 sessions (ST-4).

That approval covered the build and the proof on the Mac. It did not cover a push, a pull request, a download of the
two programs CI builds for Windows, or anything on the Windows machine; each of those is asked separately, at its stop.

The owner's later answers, each at its stop:

- **The push, the draft pull request and the download** of the two programs CI built for Windows: yes to all three.
- **The run on the Windows machine**, as listed (ST-4's size, everything inside the Windows step's folder, the
  launcher's set-up undone and the new folders deleted at the end): yes. A rip was running on the machine then; the
  owner chose that the run waits for it and then starts by itself (PW-2).
- **One folder outside the runtime's root** on that machine for the command by hand, deleted at the end: yes. The bind
  refuses a work folder inside the root (FW-4), which the plan's list had not foreseen.
- **The pictures a replay left**, found by that run: asked whether to push the notes or fix the fault first, the owner
  said to fix it first (PW-3).
- **The four rulings of the Windows proof** (PW-1 to PW-4): put to the owner one by one on 2026-12-15, each with its
  cost. The owner accepted all four, PW-4 with a rule for step 5 (see PW-4). The answers came after the pull request
  was merged, so a later pull request that changes only these notes records them.
- **The Windows step's folder** on that machine: deleted on the owner's word on 2026-12-15, after a read showed it as
  that step had left it. A later proof there must stage the launcher, the driver, the Java files and the disc copies
  again and run the launcher's set-up again.

## Rulings

None of the planner's rulings ST-5 to ST-20 has been ruled on by the owner in words. ST-1 to ST-4 are the owner's
answers above.

### The planner's rulings (ST-1 to ST-20)

- **ST-1 (the scope).** Question 1's answer. With it, the split of `build_all` (FR-1) and the recognition of text on a
  frame (MB-8) move to step 5's first pull request, which is the first to need them. If wrong: the builder's
  `build_all` stays one call for now, and the briefs meet an agent only as far as question 2 goes. Everything in this
  pull request. The other way: about twice the code in one review, and a proof with agents that costs tokens before
  the session tool is proven on Windows.
- **ST-2 (the agent's try).** Question 2's answer: one start of an agent program, the explorer only, on one disc, for
  counts (sessions used, refusals met, choices found) and no pass mark. If wrong: a fault in the brief is found in
  step 5 instead of here. Cost of the try: about 40 minutes and about 5 USD of the owner's tokens.
- **ST-3 (`sha2`).** Question 3's answer. If wrong: one line in `Cargo.lock` (a new edge, no new package, no new
  version). The other way was SHA-1 from the crate `lazymkv-core` already uses, a weaker pin for programs that run a
  disc's code.
- **ST-4 (the size of the Windows run).** Question 4's answer. If wrong: a disc of the twelve whose second or third
  replay would differ is not seen until step 5. Three times every entry is 951 sessions and about 11 hours on a machine
  that phase 3's acceptance also uses.
- **ST-5 (where the code lives).** `lazymkv-tools::menu_run`; the program `lazymkv-menu` as a second target of the same
  crate; the verbs in `lazymkv-dev`. No new package. If wrong: none known; step 5 adds the program to the release.
- **ST-6 (a runtime file).** The code is told about a runtime by one JSON file: the root, the launcher and how it
  reports, the driver and the hash of every file that must not change. Who writes it for a user is step 5's and the
  release's question. If wrong: one small form that step 5 may have to change when the launcher is written in Rust.
- **ST-7 (the layout).** A disc tree is `ROOT/disc/NAME`; a session is `ROOT/run/JOB/FOLDER/SESSION`; every name is 1
  to 64 of `A-Z a-z 0-9 . _ -`. If wrong: a job's tree is copied under the runtime's root instead of being used where
  the job keeps it, and the Windows launcher allows nothing else.
- **ST-8 (the command's name and its binding).** The program is `lazymkv-menu`, so that a user can allow their agent
  exactly one command (part 11). **Changed in the build by T5-2:** the plan said the program finds its state through
  an environment variable, and the plan's text still says so; the code has no environment variable. The program is
  bound by where it stands (T5-2 to T5-4 below). If wrong, as changed: a copy of the program for each role, and step 5
  must make the role's folder.
- **ST-9 (the texts stay the trial's).** The output lines, the exit codes 0, 1, 64, 69 and 75, the refusal words and the
  picture names are the trial's, which two runs of 13 discs proved with agents. Changed: the command's name, and `STOP:
  the menu runtime changed` in place of the sandbox's name. If wrong: none known.
- **ST-10 (the player's profile is always passed).** Every session passes region, country and the three languages to
  the driver; the role's state holds them and a replay takes them from the map's `made.profile`. The briefs name no
  language and no region (part 8.8 makes the language the user's). If wrong: a wording the trial's briefs did not have,
  which question 2's try reads once.
- **ST-11 (replays keep no pictures).** A replay session's pictures are deleted without being converted. If wrong: a
  replay that differs cannot be looked at, only its log.
- **ST-12 (CI builds for Windows).** The Windows test job uploads the two programs it built. The branch is therefore
  pushed, as a draft pull request, before the Windows machine's proof. If wrong: a fault found on the Windows machine is
  fixed by further commits on an open draft, and the upload step stays in CI until step 5 ends. The other ways were a
  Windows target added to the Mac's Rust (a download and a build path never tried, not the target the release uses) or
  cargo on the Windows machine (in the folder phase 3's acceptance uses).
- **ST-13 (no retry by stretching time).** The Windows step replayed a differing entry again alone, then with all waits
  doubled and then quadrupled, and never needed it. The replayer does not stretch; the proofs replay a differing entry
  once more alone and count it apart. If wrong: a slower machine than the two measured would miss entries.
- **ST-14 (normal priority, no waiting for a busy machine).** A session runs at normal priority, as measured, and the
  code does not wait for a rip to end. If wrong: step 5 has to decide both for a job; a lower priority may lose key
  presses, which is why it is not tried here.
- **ST-15 (a killed command).** `lazymkv-menu` marks a session in its state before it starts one. A command that finds
  the mark of a session it cannot account for waits until that session's time is over. Nothing here catches a signal.
  If wrong: after a command was killed, the next one waits up to the session's seconds plus 120 (7 minutes at the
  default 300). The wait is only in `play` and `check`, after the runtime check.
- **ST-16 (what counts as not run).** With a last line: the causes `refused`, `folders` and `setup`, and an exit of 66
  (the driver could not prepare Java). Without one: no `log.txt` in the session folder. A session that did not run is
  not counted against the agent and is written into the state as a fault. If wrong: with an `exit-code` runtime "ran"
  means only that `log.txt` exists, so an exit of 66 with a log is counted against the agent (with `last-line` it is
  not), and the disc's own program can write `log.txt`.
- **ST-17 (shown lines are plain ASCII).** A character of a log line outside printable ASCII is shown as an escape. The
  trial escaped only what Python calls unprintable. If wrong: text in another alphabet reaches the agent as escapes; an
  agent reads labels from pictures, not from the log.
- **ST-18 (the stand-ins need a sparse file).** On Windows a stand-in is marked sparse before it gets its length, and a
  file system that refuses the mark refuses the tree. If wrong: no tree on a volume without sparse files (FAT, exFAT);
  without the rule one disc's stand-ins would take the disc's size in real space.
- **ST-19 (the tree's proof).** The tree made from a job-shaped folder must hold the working copy's bytes file for file
  where both have the file, and the first disc's key map must replay on it. If wrong: the other twelve discs are
  replayed on the working copies the trial made, not on new trees; step 3's own proof replayed kept sets of all of them.
- **ST-20 (the documents).** `docs/menu-agent/menu-command.md` for the runtime file, the layout and the command; these
  notes, in the form the map builder's notes have. If wrong: none known.

### Rulings made during the build

Made on the owner's behalf while the plan was run. The owner has ruled on PW-1 to PW-4 (accepted on 2026-12-15) and on
none of the others. PF rulings were made before the tasks, BL-1 for the starting counts, the rest while a task was
built or reviewed (T followed by the task's number).

- **PF-1 (the program's name is proven by a test of `lazymkv-tools`).** An integration test starts the built program
  with no state beside it and expects exit 64 and the line `lazymkv-menu: not bound to a job`. Why: the plan's test
  cannot be written as worded. If wrong: none; it costs one test file.
- **PF-2 (a made-up map for the replayer's tests).** The test writes the map as JSON, in the shape of the map fixture,
  as long as `load_map` accepts it and `apply_replays` promotes it. Why: running explore, check and confirm in a replay
  test would test the builder again. If wrong: the fixture can drift from what the builder writes; `load_map`'s
  validation is the guard.
- **PF-3 (a helper may be made public).** A task may make an existing private helper of `lazymkv-core` or
  `lazymkv-tools` `pub` or `pub(crate)` without changing what it does. Why: "nothing that exists changes its
  behaviour" is about behaviour. If wrong: a slightly wider public surface.
- **PF-4 (the tree's part folder).** The part folder's name is the target's name with `.lazymkv-new` appended, as step
  3's `menu-files.lazymkv-new`; the tests use a target without a dot. Why: it is the rule step 3 already
  follows, and a test had used a different one. If wrong: none.
- **BL-1 (the starting counts stand).** The starting count, 4620 tests passed, was taken without a second run: its
  doc-test phase had met a build started in the same target folder. The doc tests are run again by the first task's
  workspace run. If wrong: a doc test that was already broken is met by that task and reported.
- **T1-1 (moving the part folder).** The part folder is moved with `rename_no_replace` only on Windows and with
  `fs::rename` elsewhere. Why: the platform's function is link-then-remove on Unix and cannot move a folder. If wrong:
  on Unix an empty folder that appears at the target between the check and the move is replaced (a folder with
  something in it, or a file, refuses).
- **T1-2 (PF-3 used once).** `lazymkv_core::snapshot::menu_file_name_refused` is now `pub`, unchanged. Why: PF-3 allows
  it and the tree needs the same name rule as the snapshot. If wrong: none.
- **T1-3 (the usage lines in `docs/menu-maps/format.md`).** That document lists the `menu` verbs' error prefixes and
  usage lines, so each task that adds a verb (`tree`, `replay`, `bind`) updates the paragraph. Why: the plan's file
  lists missed it. If wrong: none.
- **T1-4 (small findings ride along).** Five small code findings of the first review were fixed in the same round as
  the label fix that round needed anyway. Why: the same files were open for the label, so one round was cheaper than
  two. If wrong: a slightly larger re-review.
- **T3-1 (what the last line rests on).** `last_line` rests on a condition that the code does not check: a launcher of
  the `last-line` kind does not pass the contained program's output to its own standard output (the Windows launcher
  writes it into the session folder unless asked to show it). It is stated in the doc comment and in
  `menu-command.md`. Why: the line `SBRUN rc=` on standard output could be forged by a disc's program otherwise. If
  wrong: a runtime file that asks the launcher to show the output lets a disc's program forge the line; the harm is one
  session counted as run, and the effect still comes from the log.
- **T3-2 (a process that holds the pipes).** After the launcher is reaped, the reading of its output streams is bounded,
  and a stream that is still open counts as at least one process left (`SessionEnd.left`). Why: a process that held the
  pipes made `launch` never return, past its time limit and its cancel. If wrong: a harmless background process that
  holds the pipes counts as a process left, which ends a replay (FW-6).
- **T4-1 (the grace in tests).** The grace is passed through `#[doc(hidden)] pub fn run_session_with_grace(.., grace)`,
  and `run_session` calls it with 60 s. Why: a crate-private value cannot be reached from the tests, which live in
  `fake-tools`. If wrong: one more public function in the tools crate.
- **T4-2 (an earlier function may be fixed in place).** The code that first runs `launch` may fix a function of the
  earlier task in place, with a test. Why: it is the first to start a process. If wrong: two reviews overlap on the
  same lines.
- **T4-3 (accepted as built).** A missing `log.txt` adds no skipped entry, and the folder faults of the session's
  second rule are a `Name` refusal with a fixed word. Why: both are as the reference the code follows, and a test for
  each was in place. If wrong: none known.
- **T4-4 (one SHA-256 for the tests).** The tests' own SHA-256 helper is replaced by `pub fn sha256_hex` in
  `runtime.rs`. Why: a hand-written hash in a public repository's tests invites doubt for no gain. If wrong: the
  tests' expected hashes come from the code under test's hash function; `check_files`' own tests stay independent.
- **T5-1 (a session that left a process).** A session that ran but left a process (`left` of 1 or more) still counts and
  prints, and sets the state's `fault` to `process left` so that step 5's runner can stop the role. Why: the plan names
  `left` only for the replayer. If wrong: the command keeps serving the agent after a process was left; an
  overlapping session could give a wrong effect, which the builder's second reading and three equal replays must
  catch.
- **T5-2 (the program is bound by where it stands; a CHANGE from ST-8).** `lazymkv-menu` reads only
  `lazymkv-menu.state.json` in the folder of its own executable; no environment variable and no argument can name
  another state. Whoever binds a role copies the program beside the role's state file, in a folder outside the role's
  work folder, and lets the agent run that copy. The bind refuses a state that is not named so, whose folder does not
  exist or that is inside the work folder. Why: with the environment variable an agent that can write one file in its
  work folder and set one variable on its one allowed command escapes the containment, since the state names a
  runtime and so any program; design part 8.6 says the tool is bound to this job's sessions. If wrong: a copy of the
  program (a few MiB) for each role, and step 5 must make the role's folder and allow the agent exactly that copy's full
  path. The plan's text of ST-8 is not rewritten (PL-1); this ruling is the change.
- **T5-3 (the state pins the runtime file).** The state records the runtime file's SHA-256 at the bind (`runtime_sha`);
  a session whose runtime file reads with another hash ends with the runtime stop line (exit 69) and counts nothing.
  Why: the state beside the program becomes the single root of trust; it pins the runtime file, which pins the
  launcher, the driver and the files they need. If wrong: one more state key (18 in all), and a runtime file rewritten
  with equal content but other bytes stops the role until it is bound again. **Not taken**, with the reason: an HMAC
  over the binding, an owner or mode check, and counts kept in storage the agent cannot write. The command runs as the
  agent's own user, so a key it can read and a file it can write are readable and writable by anything else running as
  that user; none of the three is a boundary. What holds the agent is its harness (one allowed command, file tools only
  in the work folder), which is step 5's to set up and prove. If wrong: an agent whose harness lets it write outside
  its work folder can rebind itself.
- **T5-4 (the program takes its real path).** The program takes the real path of its own file before it looks beside
  it (this closes a symbolic link) and answers "not bound" when its own file has more than one link (this closes a hard
  link), using the platform crate's link-count check. Why: `current_exe` gives the path the program was started by, so
  a link placed in the work folder would have read the work folder's state. If wrong: a role's program must be a real
  copy (a link to an installed program is not bound); step 5 states the precondition that the agent's allowed command is
  the bound copy's exact absolute path.
- **T6-1 (the replay's last word follows the exit).** With `--apply`, the last line's word follows the exit code
  (`REPLAY ok` when the apply succeeded), and `cancel` is looked at before each run (a cancel ends the replay as an
  error). Why: a line that says failed with exit 0 contradicts itself. If wrong: none known.
- **T6-2 (`--apply` is refused for runs that did not run).** `--apply` is refused when any run did not run, and a
  session folder that was replaced during a replay ends the replay (a process left now ends it too, FW-6). Why: the map
  builder reads only `log.txt`, so it could promote an entry that the verdict calls `not-run`. If wrong: one run that
  did not run refuses the apply of the whole replay, and a replay has to be run again. A folder replaced by a link is
  tested with the stand-in's `link-folder` fault; a folder swapped for a new real folder cannot be told from the
  session's own and gives "another script" (the `swap-folder` fault).
- **T6-3 (the script is read back).** After each run the session's `script.txt` is read back and judged: a script that
  was rewritten is an error of that run's effect. Why: without it a rewritten script is `equal` here and "another
  script" in the builder (FR-9). If wrong: one more read of a file in an untrusted folder for each run.
- **T7-1 (the briefs' facts are held by code).** The three lines the command prints (the session line, the check line
  and the waiting line) and the checker's runs for each id (`CHECK_RUNS_DEFAULT`) are made by small public functions and
  a constant of `command.rs`, which the command itself uses and the briefs' tests call; the half size of a picture is
  derived from `ppm::half`. After the whole-branch review the answer's limits, the shown lines' bounds and the session
  and shot names are held the same way. The lines, codes, limits and refusals a brief states are held by tests; the
  rest is typed. Why: a fact checked as typed text would not fail if the code changed it. If wrong: more public
  items: three in `command.rs`, and `is_session` and `is_shot` of the core crate's `menu::answer`.
- **PL-1 (the plan's text is not rewritten).** The approved plan's text of ST-8 stays as approved; T5-2 is recorded here
  and in `menu-command.md` as a change from ST-8. Why: the plan is what the owner approved. If wrong: a reader of the
  plan alone sees the old binding.
- **T8-1 (`menu bind` takes the command folder).** The verb's first argument after the role is the role's command
  folder, not a state file: the verb makes the folder, prepares the work folder, copies the program in as a new file
  (`--program FILE`, else `lazymkv-menu` beside `lazymkv-dev`) and writes the state last. Why: T5-2 to T5-4 need a real
  copy beside the state, and the proofs and step 5 would each have to do that by hand otherwise. If wrong: the verb's
  shape differs from the plan's `bind ... STATE`.
- **T8-2 (a failed bind leaves nothing of its own).** The verb refuses everything it can know in advance before it
  makes anything, and lists what it makes; a later failure removes that list, last made first, touching only what the
  call made (a folder only if it is empty). `prepare_work` removes its own `BRIEF.md` when the second item fails. A
  removal that fails adds `; a leftover could not be removed` to the reason. Why: a half-made bind left `BRIEF.md` or a
  copy behind, so the same bind could not be run again and the caller had to clean up by hand. If wrong: a removal
  that fails leaves a leftover that the caller must remove; the work folder itself stays when this call made it.
- **T8-3 (nothing the command trusts stands in the work folder).** The bind refuses `the work folder is inside the
  command folder`, `the runtime file is inside the work folder`, `the runtime root is inside the work folder`, `the
  work folder is inside the runtime root` (FW-4) and, for a checker, `the map is inside the work folder` (real paths,
  equal counts as inside), both in the verb before it makes anything and in `bind_explorer` and `bind_checker`. Why:
  the agent writes anywhere in its work folder, so nothing the command trusts may stand there. If wrong: five more
  refusals; a set-up that keeps a map under the work folder must move it.
- **T8-4 (the verb's checks are public items).** This task made these items of `command.rs` public: `check_bind`,
  `check_scripts`, `work_taken`, `prepare_work`, `LEFTOVER`, `EXPLORER_CAP_DEFAULT`, `CHECK_RUNS_DEFAULT`,
  `session_line`, `check_line` and `waiting_line`. Why: the verb must refuse before it writes, the defaults were typed
  in two places, and the briefs' tests call the three line functions. If wrong: none known.
- **T8-5 (the notes name the branch).** The first line of these notes keeps the branch's real name, as the merged map
  builder's notes do. Why: a reader finds the work by it. If wrong: the branch prefix names an agent program in a
  public file.
- **P9-1 (the agent's command is proven with an agent-made map).** The Mac proof's `play` and `check` use the first
  disc's map made by the map builder's proof, not the hand-made key map; the replays keep the key maps. Why: the key
  map was made before agent mode, and all its shot names fall outside the command's rule, so `play` refuses its
  scripts and `check` gives no picture; `lazymkv-menu` is for agent mode's own maps. If wrong: the plan's words "the
  key map's Play script" are not followed, and a map made before agent mode gets no picture from `check`.
- **FW-1 (the briefs' forbidden words stay as they are).** The list in `briefs.rs` that keeps an agent program's name
  out of the briefs keeps that name. Why: the merged design already names the program, the list is what holds ST-10,
  and it is neither credit nor private data. If wrong: one more public file names the program.
- **FW-2 (the launcher gets nothing of the caller's environment on Unix).** On Unix the launcher starts with an empty
  environment but for `PATH=/usr/bin:/bin`, through a field of the platform's `Spawn` (`bare_env`) that no other
  caller sets; on Windows the guard's list of passed names stays. Why: T5-2 counts an agent that can set a variable on
  its one command inside the threat, and a variable reaching the launcher (a Java option, a search path) is exactly
  that. If wrong: a launcher that needs a variable of the caller's stops working; on Windows the listed names' values
  still come from the caller.
- **FW-3 (a bound on what `play` shows).** At most 2,000 log lines: the first 1,000 and the last 1,000 with the one
  line `... K lines not shown ...` between them; a shown line is at most 260 bytes as printed, cut after its escapes
  and never inside one. Why: a disc's program must not flood the agent or push the `== session` line out of view, and
  the end of a log holds the result. If wrong: the middle of a flood is lost, and a line in another alphabet shows
  about 43 characters.
- **FW-4 (no work folder inside the runtime's root).** The bind refuses `the work folder is inside the runtime root`.
  Why: the root holds the sessions and the trees the command trusts. If wrong: one more refusal.
- **FW-5 (a refused session ends the replay).** A session that `run_session` refuses (it never started) ends the replay
  at once with `REPLAY failed: REASON`, exit 1, with or without `--apply`; a session that started and did not run
  stays a `not-run` run. Why: every later session would meet the same refusal, and its reason was never shown. If
  wrong: one refusal ends a long replay that might have gone on.
- **FW-6 (a left process ends the replay).** The first run that left a process ends the replay with `REPLAY failed: a
  session left a process running`, exit 1, with or without `--apply`. Why: the next session would overlap a disc's
  program still alive in the same root, and FR-14 held only on the apply path. If wrong: a process falsely counted as
  left (an output stream held open by a harmless process) now ends a replay.
- **FW-7 (two more early refusals of the bind).** When the runtime file parses, the bind refuses `the role's folder
  exists already` and `the disc is not a folder of the runtime` before it makes anything. Why: both give a binding
  that looks right and then refuses every session. If wrong: two more refusals.
- **FW-8 (the bound copy's name and place).** The copy is always named `lazymkv-menu` (with the system's suffix),
  whatever `--program`'s file name, and a program inside the work folder is refused. Why: the briefs and the harness
  name one command, and the agent can write anything in its work folder. If wrong: none known.
- **FW-9 (four limits left to step 5).** No code: the known limits below say that the briefs name the command bare,
  that the briefs' numbers are the defaults', that the verb binds one fixed profile and that it stores no label shot.
  Why: all four are settled where the agent is started, which this pull request stops short of. If wrong: a developer
  who binds with other numbers hands the agent a brief whose numbers are not the bound ones.
- **FW-10 (a small correction after the one re-review).** The four older bind tests that spelled the bound copy without
  the system's suffix, and three sentences the fix wave had made untrue, were corrected in one small commit after the
  re-review of the wave. Why: the tests would have failed on Windows, and the CI artifact needs a green Windows job.
  If wrong: that commit was read by the controller only, not by a reviewer; its Windows spelling is first run by CI.
- **FW-11 (a swapped session folder is not detected).** A session folder that a disc's program swaps for a new real
  folder cannot be told from the session's own; its run gives "another script", so its entry is never `equal` and
  nothing is promoted, and the replay goes on. A folder replaced by a link, or gone, ends the replay. Why: the code
  holds no identity of the folder across the launch, and the outcome is safe. If wrong: T6-2's words hold only for a
  link or a missing folder.
- **OR-1 (the review before the long proof).** The whole-branch review and its fix wave ran before the replay of all
  13 discs and the agent's try, so both ran once, on the code after that wave. Why: a fix after them would have made
  the long run and the paid try run again. If wrong: the plan's order is not followed. One fix did come after them
  (PW-3); neither was run again for it.
- **P9-2 (the agent's try before the 13 discs).** The agent's try ran before the replay of all 13 discs. Why: both use
  the one runtime root, whose sessions never overlap, and the short paid try was the likelier to show a fault that
  changes code. If wrong: none known.
- **PW-1 (the command by hand is short on the Windows machine).** One `play`, one `check` asked of an explorer and one
  `check` by a checker, as the plan's step lists. The Mac's longer list (the cap, a script outside the work folder, a
  third id, a second bind) was not repeated there. Why: that code is the same on both systems, and the tests that hold
  it run on Windows in CI. If wrong: a fault of one of those refusals that only a real Windows machine shows is not
  seen. Accepted by the owner on 2026-12-15.
- **PW-2 (the proof ran on a quiet machine).** The run started after ten minutes without a rip, a remux, a text
  recognition or a build on the machine, and looked again before each disc; it never had to pause. Why: nothing sets a
  priority (ST-14), so a loaded machine would have measured the load. If wrong: the proof says nothing about a session
  beside a rip. Accepted by the owner on 2026-12-15.
- **PW-3 (the pictures a replay left: fixed after the proofs).** A replay removed a `.ppm` only when its name was a
  shot name of agent mode (one or two lower-case letters and one to three digits). The 13 key maps were made before
  agent mode and name every shot otherwise, so each of their replay sessions kept its pictures as the driver wrote
  them: about 6 MiB a picture and 30 MiB a session, 10.6 GiB after the run on the Windows machine and 11.7 GiB after
  the Mac's runs, where the plan expected under 3 GiB. A read of the Windows machine's folders before they were
  deleted found it. Asked whether to push the notes or fix this first, the owner said to fix it first. The fix is one
  commit after both proofs: when a session drops its pictures, every entry whose name ends in `.ppm` is taken,
  whatever the name; the cap of 500, the plain-file check and the rule never to follow a link are unchanged, and a
  session that keeps its pictures does what it did. Why: ST-11 says a replay keeps no pictures. If wrong: the two
  long proofs ran the code before this commit (what was run again is under "Proofs"); a `.ppm` that a disc's program
  wrote itself is now removed in a replay; a session with more than 500 still leaves the rest. Accepted by the owner
  on 2026-12-15, without the long proofs run again.
- **PW-4 (the sessions' own logs were not fetched).** The verbs' outputs, with every verdict line, were fetched from the
  Windows machine; the 364 session folders, their logs among them, were deleted there at the end without a copy. Why:
  every entry was `equal`, so no log had to be read. If wrong: the plan's step said "the outputs and logs fetched", and
  a later question about one of those sessions has only its verdict line to go on. Accepted by the owner on
  2026-12-15, with a rule for step 5: a proof fetches its sessions' own logs before any of its folders is deleted.
  Step 5's plan must carry that as a step of its own.
- **Parked at the whole-branch review.** Real, but nothing in this pull request builds on them; each stays a deferred
  minor for step 5:
  - A-M5: a failed wait for the launcher is reported as a failed start, and the session folder is removed.
  - A-M6: a `last-line` session the tool had to kill counts as run even without a log (ST-16 stands).
  - A-M9: no bound on the work of converting pictures (500 large pictures); the lock is free by then.
  - A-M10: the stand-in has no `time` fault. The proof on the Windows machine ended no session at its time cap either
    (every session ended by itself), so in this pull request the launcher's `time` cause is held only by the test that
    reads its last line.
  - B-M5: the state's 1 MiB limit is not held at the bind (out of reach at the defaults).
  - B-M6: a picture copy that failed shows as `pictures 0`, like a session that took no picture.
  - B-M7: `write_frame`'s clean-up goes through the path again (the `shots` race class).
  - B-M9: no test of two commands at once, or of a kill between the saved mark and the session.
  - D-M13: the ST-10 test forbids only two phrases; short words would match ordinary text.

## Known limits

- **A session needs a launcher this pull request does not ship.** The runtime file names where the owner put one;
  nothing here builds, pins or carries a launcher or a driver (see "What this pull request does not hold").
- **On Windows the launcher starts nothing outside the logged-on desktop session.** Over SSH or as a service the
  contained program dies at its start, so a lazymkv that runs as a service could not use the mode.
- **A killed command leaves its session to end on its own time** (ST-15). The next `play` or `check` waits for it, up to
  the session's seconds plus 120 (7 minutes at the default); nothing catches a signal.
- **The state beside the program is the single root of trust, and it is a file of the agent's own user.** Nothing in the
  command holds an agent that can write outside its work folder or that can start a program other than the bound copy:
  a copy of `lazymkv-menu` with a state of its own beside it included. Step 5 must set the agent's harness so that it
  cannot (allow exactly the bound copy by its full path, file tools only in the work folder, the command folder not
  writable through the agent's tools), and should count a role's session folders rather than trust the state's
  `used` alone (T5-2, T5-3).
- **The launcher's limits are the Windows step's, with its open points unchanged.** Disk space set aside for a session
  is not held (1 GiB set aside under a 100 MiB cap went unnoticed); the containment starts only in the logged-on desktop
  session; the accepted Java versions were measured on Windows only for Java 8.
- **A launcher of the `last-line` kind must not pass the program's output through** (T3-1). Nothing checks it.
- **The tree is a copy under the runtime's root**, not the job's own files (ST-7), and it needs a file system with
  sparse files on Windows (ST-18).
- **No priority is set and nothing waits for a busy machine** (ST-14): a session runs at normal priority, and a rip that
  loads the machine can slow a session.
- **FR-14's two conditions are kept by this code and stay the runner's to keep.** The contained folder is the session
  folder itself, never the role folder or the sessions folder, and a replay ends at the first run that left a process,
  with or without `--apply` (FW-6). A build must still start only after every contained process of every session
  has ended.
- **The Windows code of this pull request is first compiled and first run by CI.** That is the code behind
  `cfg(windows)`, the sparse stand-ins among it; the Mac cannot build for Windows. The proof on the Windows machine ran
  the two programs CI built; nothing was built there.
- **One case has no test.** A launcher that says "did not run" beside a log that holds the stored effect: the stand-in
  runtime cannot make it. A session folder replaced by a link during a session or a replay is tested (the stand-in's
  `link-folder` fault); one swapped for a new real folder cannot be told from the session's own folder, and its run
  gives "another script" (the `swap-folder` fault).
- **A variable set on `lazymkv-menu` itself is outside the binding** (T5-2). The launcher gets nothing of the caller's
  environment on Unix (FW-2), but a variable set on the command when it is started (a loader variable, say) acts on
  the command itself, before any code of it runs. The real boundary is the agent's harness, which step 5 sets up.
- **The briefs name the command by its bare name** (FW-9 a), while the binding holds only the bound copy reached by
  its own path. Step 5 must make that name mean the bound copy and nothing else, and must not let the agent set a
  variable on it.
- **The briefs' numbers are the defaults'** (FW-9 b). A bind with another `--maxsec`, or a checker's `--cap` other than
  2, gives the agent a brief whose numbers are not the bound ones.
- **The verb binds one fixed profile** (FW-9 c): region A, country us and language eng, with no flag. A disc of another
  region cannot be explored through it, and "the language is the user's" (ST-10) is step 5's to carry.
- **The verb stores no label shot** (FW-9 d), so a bound check's picture is the log's default shot. That is the wrong
  frame when the explorer took a shot between selecting and Play; step 5 must pass the label shots.
- **Some brief facts rest on the trial** and cannot be checked in this repository: the script language, the forms of
  the log lines, the frame size and the seconds a session takes.
- **A shown line can hold the disc tree's path.** The driver's start line names the folder of the disc tree, and
  `play` shows it, so the place of the runtime's root reaches the agent (seen in the Mac proof). The binding does not
  rest on that place being unknown.
- **`lazymkv-menu` is for agent mode's own scripts and maps** (P9-1). A map made before agent mode, whose shot names are
  not one or two letters and one to three digits, has its scripts refused by `play`, and `check` gives it no picture
  (`picture none`). The replayer is not affected.
- **Nothing removes the folder of a session that ran.** Its script, its log, its state and whatever the contained
  program wrote stay under the runtime's root; the command, the replayer and the verbs never delete one. Step 5's
  runner must remove them, or the root grows with every session. A replay's pictures are removed (PW-3); a `.ppm` in
  a session that keeps its pictures stays when its name is not a shot name.
- **On Unix only the launcher is ended at the cap**, not what it started (A-M4): a process the launcher started can
  outlive the session, and the root's lock is free once the launcher has ended.
- **Windows CI may not run Review Focus 1's link cases.** A runner without the right to make links skips the log that is
  a link (`a_log_that_is_a_link_gives_an_empty_log_and_a_reason`), the picture that is a link
  (`a_picture_that_is_a_link_or_whose_output_exists_is_skipped_with_its_reason`), the session folder replaced by a link
  and the link parts of the folder and script tests; each prints a skip line instead (A-M10).
- **A sparse stand-in needs a file system with sparse files.** On a Unix file system without them (HFS+, exFAT, FAT)
  `make_sparse_file` takes the full size or fails; nothing refuses it there. Only Windows refuses a volume that does
  not take the mark (A-M7).

## Proofs

Counts only: no disc is named, and no label, reading or log line is quoted. The discs, their maps and every recording
are the owner's private data.

### The Mac

Run on the Mac with the trial's runtime (its launcher, its driver and its sandbox profile, each pinned by its hash in a
runtime file) on working copies of the 13 discs the trial used. The single session, the first disc's three runs and
the command by hand were run before the whole-branch review and again after its fix wave, with the same results. The
agent's try and the replay of all 13 discs were run once, on the code as it stood after the fix wave (OR-1). The
programs were built at the fix wave's commit. Of the commits after it, one changes what the code does: the pictures'
fix (PW-3), which came after both proofs. After it the first disc's map was replayed once more on the Mac with the
fixed program: 7 of 7 entries `equal`, 273 seconds, and the seven session folders held no `.ppm` (42 files, 0.5 MiB,
where the same replay had left 41 pictures and 243 MiB before).

- **One session.** Play of the first disc, replayed once: `equal`, 30 seconds. The Mac's launcher works with the bare
  environment of FW-2.
- **The first disc, three runs an entry.** 7 of 7 entries `equal`, 21 sessions, 814 seconds: 39 seconds a session.
- **All 13 discs, one run an entry.** 340 entries: 339 `equal` at the first try, and the one that differed was
  `equal` when it was replayed once more alone (ST-13). None stayed different, so the plan's stop S5 was not reached.
  341 sessions, 13,278 seconds: 39 seconds a session, 3.7 hours in all.
- **340, not the plan's 317.** The plan's number is what the Windows step replayed: the 13 Play entries and the 304
  choices the key maps hold at `replayed`. The replayer plays every scripted entry, so it also played the 23 choices
  the key maps hold at `read`; all 23 gave their stored effect. On the Windows machine the run of ST-4 is therefore
  354 sessions, not 331.
- **The disc tree.** From the first disc's job folder (a snapshot, and the 86 files, 7.8 MiB, that `menu keep` kept),
  `menu tree` made a tree of 169 files: 109 copied (the 86 kept files and the snapshot's 23 navigation files), each
  equal byte for byte to the working copy's, and 60 stand-ins, each with its listed size. The stand-ins list 56.6 GB
  and take no block on disk. The working copy has 255 files; the 86 the tree leaves out are the disc's backup folder
  (84) and its metadata folder (2). The first disc's map replayed on the tree: 7 of 7 entries `equal`.
- **The command by hand**, on the first disc with the map the map builder's proof made for it (P9-1). A bind made the
  command folder (the program and the state) and the work folder (the brief and `scripts`). `status` said 0 of 150.
  `play` of a script printed the shown lines and its `== session` line with exit 0, and left one picture in full size
  (1920x1080) and half size (960x540). A script outside the work folder, by its full path and through `..`, and
  `check` asked of an explorer were each refused with exit 64 and counted nothing. With a cap of 1 the second `play`
  printed `session stop reached` with exit 75. A checker bound to two ids ran `check` on each (exit 0, 26 and 37
  seconds, a picture in both sizes), refused a third id with exit 64, and `status` said 2 of 4. A second bind into the
  same folders, and a bind with the command folder inside the work folder, each failed with exit 1 and made nothing.
- **The explorer with a real agent** (question 2; one start, the first disc, no pass mark). The agent program, its
  command line, its model and its permission profile were the trial's, but for the command's name. The bare name
  `lazymkv-menu` meant the bound copy because the command folder stood first on the agent's search path and its
  profile allowed no other command (the first known limit of FW-9 is settled this way here, and is still step 5's).
  - The agent ended by itself after 29 minutes and 66 turns, with an answer. The trial's audit of its record found
    nothing: only its three tools, only `lazymkv-menu` commands, no path outside its work folder. One call was refused
    by the agent program's own permissions (a listing of its folder) before the command was ever run.
  - It used 23 of its 150 sessions and wrote 21 scripts. All 23 sessions ended with exit 0. The command refused
    nothing. A session took 38 seconds on average (the median is 28); the trial's five explorers on the same disc
    took 33 on average (median 26) over 128 sessions.
  - Tokens: 1,105 in, 60,226 out, 7.0 million read from the cache and 221,590 written to it. Cost: 2.89 USD.
  - `menu build` with the explorer's answer alone: `explore choices=6 dropped=0`, `select ids=4 streams=2`,
    `BUILD ok level=read choices=6`. The key map of that disc has 6 choices too, of the same kinds (3 audio, 3
    subtitle). The choices were not compared one by one with the key map: this try has no pass mark.

What the Mac proof does not show: a session that fails, a refusal by the runtime check, a wait after a killed command
and every hostile input (only the tests with the stand-in runtime cover those), and everything on Windows.

### The Windows machine

Run with the owner's yes on the Windows machine of the Windows step, on that step's working copies of the same 13
discs, with its launcher, its driver and its Java as that step left them. The two programs were the ones CI's Windows
job built at the commit the draft then stood at, which is the code before the pictures' fix (PW-3); nothing was built
on the machine. The runtime file had the `last-line`
form and the option `--mitigations` and pinned the launcher, the driver and the two jars by their hashes. Each verb
was started in the logged-on desktop session by a scheduled task made for that one run and deleted after it, as the
Windows step did it; that harness is the proof's own and is not code of this pull request. The run started on a quiet
machine (PW-2).

- **One session.** Play of the first disc, replayed once: `equal`, 34 seconds. The Windows launcher works when it is
  started through the process guard, with the environment the guard passes.
- **The first disc, three runs an entry.** 7 of 7 entries `equal`, 21 sessions, 808 seconds: 38 seconds a session. The
  Mac took 39 and the Windows step 40.5.
- **The other twelve discs, one run an entry.** 333 of 333 entries `equal` at the first try; no entry had to be
  replayed again. 333 sessions, 14,469 seconds: 43 seconds a session, 4.1 hours from the first to the last.
- **ST-4's run as a whole.** 340 entries on 13 discs, every one `equal`, in 354 sessions and 15,277 seconds: 43 seconds
  a session against the Mac's 39. Every replay ended `REPLAY ok`. No stop of the plan was reached.
- **The disc tree.** From the first disc's job-shaped folder (111 files), `menu tree` made a tree of 169 files: 109
  copied, each equal by its hash to the working copy's file, and 60 stand-ins with the clips' names and listed sizes.
  The stand-ins list 56.6 GB; each is marked sparse and has no allocated range. This is the first run of the Windows
  sparse code outside CI. The first disc's map replayed on the tree: 7 of 7 entries `equal`, 272 seconds.
- **The command by hand**, in its short form (PW-1), on the first disc with the map the map builder's proof made for it
  (P9-1). The command folders and the work folders stood in one folder outside the runtime's root, which FW-4
  requires. A bind made the explorer's command folder (the program and the state, nothing else) and its work folder;
  `status` said 0 of 150. `play` of a script printed 108 shown lines and its `== session` line with exit 0 after 25
  seconds, and left one picture in full and half size; `status` then said 1 of 150. `check` asked of the explorer was
  refused with exit 64 and counted nothing. A checker bound to one id ran `check` on it: exit 0 and a picture in both
  sizes, and `status` said 1 of 2.
- **In all** 364 sessions: the one, the 354, the tree's 7 and the command's 2.
- **What the run left, and the end.** The 364 session folders held 3,495 files and 10.6 GiB, and free space fell by as
  much. The Mac's folders of the same replays are within a mebibyte of these sizes and are nearly all pictures that a
  replay of a key map left then (PW-3, fixed since). At the end the launcher's own teardown undid its set-up, and
  every folder the run had made was deleted, the one outside the root included. A read after that showed the Windows
  step's folder as that step had left it (its launcher and Java files equal by hash, the folders of its 13 working
  copies in place), no container profile, no task, and the free space back where it was. That folder was deleted
  later, on the owner's word (see "The owner's answers").

What the Windows proof does not show: an agent (none was started there); a session that fails or is ended at its time
cap; the refusals the Mac's longer list covers (PW-1); a session beside a rip (PW-2); a launch from anywhere but the
logged-on desktop session; a Java other than 8. Peak memory is not reported: the replayer and the command do not keep
the launcher's last line, where the launcher states it. The sessions' own logs were not kept (PW-4).

## What the build found, and how it was checked

### The whole-branch review

When the eight tasks were built and each had passed its own review, four reviewers read the whole branch, one each
for the session and the launch, the command and its state, the replayer with the verbs and CI, and the briefs with
the documents. They looked for what no task review could see: hostile input from a disc's program or from the agent,
the places where two tasks meet, and sentences the code does not bear out.

- **Nothing Critical was found in the code.** One reviewer graded the agent program's name in a test's list of
  forbidden words as Critical by the rule it had been given; the rule was too wide, and the list stays (FW-1).
- **Eleven Important findings**, all taken up in one fix wave:
  - on Unix the launcher got the caller's whole environment (FW-2);
  - nothing bounded the number of log lines `play` shows (FW-3);
  - the bind did not refuse a work folder inside the runtime's root (FW-4);
  - a replay refused at every session never said why (FW-5);
  - a run that left a process did not end a replay without `--apply` (FW-6);
  - the bind took a role folder that exists and a disc that is not there (FW-7);
  - the briefs name the command bare while the binding needs the bound copy, and state numbers a bind can change
    (FW-8 for the copy's name, FW-9 for the rest);
  - the checker's brief called the picture's number the run's number, which is false after a refusal;
  - these notes said every fact of a brief is held by a test;
  - two known limits were missing (the fixed profile, no label shot).
- **The small findings** were fixed in the same wave, or are parked with a ruling (the list under "Parked at the
  whole-branch review"), or are listed below.
- **One more review** read the fix wave alone. Every item was done. It found one new fault of the wave itself: four
  older tests of the bind still spelled the bound copy without the system's suffix and would have failed on Windows.
  That and three sentences were corrected in one small commit (FW-10).
- **One finding could not be fixed as ruled** (FW-11): a session folder swapped for a new real folder cannot be told
  from the session's own.
- After the fix wave the single session, the first disc's three runs and the command by hand were run again, with
  the same results as before.

### What CI and the Windows machine found

- **The first Windows run of CI failed two tests of the briefs.** The three briefs are built into the program as they
  are checked out, and a Windows checkout had turned their line endings into CRLF, so the brief an agent would be given
  held carriage returns. That was a fault of a Windows build and not only of its tests. A rule in `.gitattributes` now
  keeps the three files LF on every checkout, and a test holds the rule. CI was green on three systems after it.
- **The command by hand could not run inside the Windows step's folder.** The plan's list kept everything on that
  machine inside that folder, which is the runtime's root, and since the fix wave the bind refuses a work folder
  there (FW-4). The folders went outside the root, with the owner's yes.
- **A replay of a key map left its pictures** (PW-3). Neither proof's counts had shown it; a read of the session
  folders' sizes on the Windows machine did. It was fixed afterwards, with one test of the picture code and one
  process test, both seen failing before the change. A reviewer read the fix and approved it.
- **No session on the Windows machine failed.** The two faults the plan had feared there did not occur: the launcher
  ran under the process guard's Job Object, and it took a root that holds the session lock's file.

### The deferred minor findings

Small findings of the task reviews that were left as they are. The whole-branch reviewers read each and judged that
all can wait. None changes what a session does or what the command refuses.

- **Tests that could be stronger.** No test of the command with a missing or linked runtime file (the session tests
  cover that path). The dev crate's test of a failed replay uses a runtime file that does not read, not a map that
  differs. The process test of a bound copy repeats the verb's copy steps instead of calling them. No picture test
  has an output that exists as a link to nothing, and none has an entry that fails to read. The test of two sessions
  of one root can wait about three minutes when an earlier test left a process, and some tests' helper processes
  outlive them by up to 20 seconds. Two lists in the briefs' tests (the highlight words and the printed words) and
  the checker's "a third run" are typed copies.
- **The stand-in runtime**, a test program only: a malformed count in a script is taken as 0, a shot name is not
  checked, the script's path is compared as a path, and its link fault reports any failure to make a link as "cannot
  make links".
- **Code corners.**
  - `save` writes the state in place and is not one atomic step; after B-M2 a write cut off partway still reads.
  - `take_lock` waits without looking at the cancel.
  - The root's lock is free while a process a session left may still run, and such a process's output is read for as
    long as it lives, up to 16 MiB a stream.
  - A process can be counted as left falsely after a slow kill (the cost FW-6 names).
  - Folders made above a session stay, empty, when a later step refuses.
  - The launcher's saved output can reach twice its limit in the `exit-code` form.
  - A new session folder swapped for a link between its making and the first write is not caught there.
  - The replay's guard for a replaced folder looks only at the session folder, not at the folder above it.
  - The verb reads the map again after the runs.
  - `command.rs` is about 1,700 lines and could be split.
- **From the review of the pictures' fix** (PW-3).
  - Two doc comments say "every `.ppm`"; an entry whose name is not text is never listed, so it is neither removed
    nor skipped, and entries past the 500 stay.
  - The names in a replay session's skipped list were shot names before; now they are any text a disc's program chose
    that ends in `.ppm`. Nothing shows that list today. Code that shows it later must treat the names as hostile.
  - The new picture test has no lower-case shot name beside its free names (two of the planned names are one file
    where a file system ignores case); an older test covers that case alone.
- **Wording.** A few doc comments say less than the code does (the picture reader's reasons, the runtime parser, the
  one-link check). About 34 lines of `menu.rs` and five of `docs/menu-maps/format.md` that are older than this
  branch are over 120 columns.

### The tests' counts

On the Mac, the whole workspace but for the text-recognition crate and the tests that need the real `mkvmerge`, the
same run as before this branch:

- before the branch (main `26691b3`): 4,620 passed, 0 failed, 5 ignored;
- on the final code, at the commit of the pictures' fix: 4,845 passed, 0 failed, 5 ignored. That is 225 more tests.
- Where the 225 are: `lazymkv-tools` 85 (316 now), `lazymkv-dev` 24 (517 now), `lazymkv-platform` 3 (110 now), the
  stand-in runtime's own 4, and 109 in five new files of process tests (the command 33, the session 27, the replayer
  21, the stand-in 19, the built program 9). `lazymkv-core` is unchanged at 2,233.
- Three of the 225 came after the whole-branch review: one for the briefs' line endings and two for the pictures'
  fix. The run before them counted 4,842.
- `Cargo.lock` differs from main by one line: `sha2` among the dependencies of `lazymkv-tools` (ST-3).
- A private scan of every changed file found no disc's name, no label of a real menu, and no host, share or user
  name.

Not run here: clippy and rustfmt (neither is installed on the Mac, and CI runs neither). CI ran every test on Linux,
Windows and macOS after the first push and compiled the code behind `cfg(windows)` for the first time there; it was
green on all three at the last code commit before the pictures' fix, and green on all three again at the branch's last
commit, which holds that fix.
