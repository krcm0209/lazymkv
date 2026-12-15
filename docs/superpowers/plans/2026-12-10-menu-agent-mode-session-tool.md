# Agent Mode Step 4, Pull Request 2: The Session Tool — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv can play one menu session through the contained runtime, give an agent its one command, make a
playable tree from the files a job kept, and replay a map's scripts; the 317 entries of the 13 key maps replay to
their stored effects through this code, on the Mac and on the mini PC.

**Architecture:** One new module, `lazymkv-tools::menu_run`, beside the map builder. It knows the runtime only through
a small runtime file (where the launcher and the driver are, how the launcher reports, which files must have which
hashes), so the same code drives the Mac's sandbox and the Windows launcher, and a stand-in in the tests. The agent's
command is one small program, `lazymkv-menu`, bound to one role's sessions by a state file. Three developer verbs
(`menu tree`, `menu bind`, `menu replay`) put the parts to work on stored material. Nothing here starts an agent, and
the engine is not touched.

**Tech Stack:** Rust (the workspace's pinned toolchain), `serde_json`, `png`, and `sha2`, which the workspace already
has (question 3). The spike's sandbox, driver and Python only for the private proof on the Mac; the Windows step's
launcher and driver, as they are, for the proof on the mini PC.

**Spec:** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, part 12 "Step 4" with parts 8.2, 8.5, 8.6,
8.7 and 8.8 and the calls AD-3, AD-5, AD-20. What the map builder expects of sessions is in
`docs/menu-agent/step-4-map-builder.md` (the rules as built, FR-9, FR-14, the known limits).

**The reference:** the trial's Python and C, frozen on the local branch `claude/agent-mode-windows` (never pushed):
`experiments/menu-spike/menu/{session,setup,replay,pngio,labelimg}.py`, `menu/menu_drive.c` (its command line, its
script language and its log lines), `agentmode/{tool,agent}.py`, `agentmode/briefs/*.md`, `agentmode/test_briefs.py`
and `win/{sbrun.c,winreplay.py}` (the launcher's command line and last line). The code is written anew (AD-20).
Where this plan gives a text, a limit or a name, the plan decides; where it is silent, the reference does.

## Four questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it.

1. **Does this pull request stop short of starting the agent?** Recommended: yes. It holds what the last plan listed:
   the session tool, the agent's command, the disc tree, the replayer and the three briefs. The part that starts the
   agent program for each role, runs the stages one after the other and reads a frame's text for the guard belongs
   to the design's step 5, whose plan comes next and will likely be two pull requests (that part first, then the
   engine's step and the setting). Cost: the builder's `build_all` stays one call for now (FR-1), and the briefs meet
   an agent only as far as question 2 goes. The other answer, everything in this pull request, is about twice the
   code in one review and a proof with agents that costs tokens before the session tool itself is proven on Windows.
2. **One try of the new explorer brief with a real agent, on one disc, on the Mac?** Recommended: yes. The briefs
   are the trial's with a new command name and a few changed facts; a test checks the facts, but only an agent shows
   whether the text still works. One start of the agent program the trial used, the explorer only, on the trial's
   first disc: about 40 minutes and about 5 USD of your tokens (the trial's 13 discs cost 89.49 USD for all three
   roles). It gives counts, not a pass mark: sessions used, refusals met, choices found against the key map's
   number. Cost of the other answer (no try): a fault in the brief is found in step 5.
3. **May `lazymkv-tools` use the `sha2` crate?** The runtime's files are checked against their SHA-256 before every
   session. Recommended: yes. `sha2` is in the workspace and in the release already (the OCR models' pins). Cost: one
   line in `Cargo.lock` (a new edge, no new package, no new version). The other answer is SHA-1 from the crate
   `lazymkv-core` already uses, which is a weaker pin for programs that run a disc's code.
4. **How large is the run on the mini PC?** Recommended: as the Windows step ran it, the first disc three times an
   entry and the other twelve once: 331 sessions, about 4 hours. Cost: a disc of the twelve whose second or third
   replay would differ is not seen until step 5. The other answer, three times every entry, is 951 sessions and
   about 11 hours on a machine phase 3's acceptance also uses.

## What needs your yes, and when

Approving this plan approves the build on the Mac (Tasks 0 to 10). It does not approve a push, a pull request or
anything on the mini PC; each is asked at its stop, with this list again.

**On the Mac (with the plan's approval):**

- **M1.** Files only in the worktree and under `~/lazymkv-menu-spike/out/agent-mode-session-tool/`: a proof root
  installed by the spike's own set-up as it is, the 13 working copies as copy-on-write clones under neutral names,
  and the session folders (logs, no pictures for replays). Under 3 GiB; the Mac has 35 GiB free. Removed only on
  your word.
- **M2.** With question 2's yes: one headless start of the agent program, with the trial's clean profile.
- No download, no install, no change to the Rust toolchain.

**Asked at stop A (after the Mac proof):** push the branch, open a draft pull request, and (M3) download the two
programs CI built for Windows from that run (ruling ST-12).

**Asked at stop B (before anything on the mini PC), all inside the Windows step's folder (`WROOT`):**

- **B1.** Reads: the folder's state, free space, a pending restart, running programs, the Java the launcher's
  settings file names.
- **B2.** The launcher's own set-up run once more: it makes the container profile `lazymkv.menu.trial` again and the
  container's access entries inside `WROOT`. Both stay until B7.
- **B3.** New folders in `WROOT`: `rs\` (the two programs, the runtime file, the outputs), `maps\` (the 13 key maps:
  the map file and its scripts), `job\` (one job-shaped folder for the first disc), `disc\t08` (the tree the new
  code makes from it), and the session folders under `run\`.
- **B4.** A scheduled task in the logged-on session, made and deleted for each run (about 16 runs), as the Windows
  step did.
- **B5.** Processes: the two programs, the launcher, the driver with the Java 8 that is installed. About 340
  sessions, about 4 hours, one core, up to about 364 MiB each (measured in the Windows step).
- **B6.** The results and logs fetched to the Mac.
- **B7.** At the end: the launcher's own teardown (the profile and the entries removed) and the folders of B3
  deleted. `WROOT` itself and its 13 disc copies stay as they are; whether they go is an older open point.
- Not touched: the folder phase 3's acceptance uses, MakeMKV, the engine and its task, Java, `PATH`, the firewall,
  any setting. No cargo on the mini PC.
- Needed from you: to be logged on at the mini PC's desktop for the run (the launcher starts nothing otherwise), and
  a time when phase 3's acceptance runs no job.
- One yes at stop B covers the first disc and, when every entry of it is equal, the other twelve. Anything else
  stops and is reported first.

## What was found while planning

- **Nothing of this exists on `main`.** No launcher, driver, tree builder, replayer or brief; `menu_agent_command`
  is stored and nothing reads it; `lazymkv-ocr` reads only subtitle streams.
- **The two launchers report differently.** The Windows launcher prints one last line (`SBRUN rc=N cause=... left=N
  ...`) and puts the program's output into the session folder itself. The Mac's launcher hands over to the sandbox,
  so the exit code is the driver's and there is no line. Both take `DISC SESSION PROGRAM ARGUMENTS`.
- **The Windows launcher is strict about paths:** the disc and the session folder only under `disc\`, `run\` or
  `test\` of its root, at most four folders below the root, no space, the folders' exact letter case; the program
  only from `bin\`. The trial's layout on the Mac is five folders deep, so the layout here is new: `run\JOB\ROLE
  FOLDER\SESSION`. One launch at a time for a root.
- **The Windows launcher starts a program only from the logged-on desktop session.** Over SSH or as a service the
  contained program dies at its start. The Windows step ran every session through a scheduled task for that reason.
- **The trial's replay kept no session name and no exit code for a run.** The map builder needs both (`ReplayRun`),
  so the replayer here records them.
- **A job's `files.json` lists every file of the disc with its size,** the clips included, so the stand-ins need
  nothing more than step 3 already keeps.
- **A session outlives the program that started it** unless something ends it: the trial used a mark in the state
  file and a wait. On Windows the engine's Job Object ends the whole tree; the mark and the wait stay for the case
  that it does not.
- **The stand-in for tests has to compute.** `fake-tool` only replays canned output. A menu session's log depends
  on the script, so the tests get a second small stand-in program that plays a made-up menu.
- **The Mac cannot build for Windows** (one Rust target, offline), and the mini PC's cargo lives in the folder phase
  3's acceptance uses. CI builds for Windows on every push (ruling ST-12).
- **The numbers to expect:** a session takes about 40 s on both machines (longest seen 76 s); the Windows step's 331
  sessions were all equal at the first try.

## Global Constraints

- The repository is public: no disc title, person's name, host, share, user name or machine path of the owner's in
  any committed file, commit message or pull request text. A disc is `disc-NN` or nothing; the Windows step's folder
  is `WROOT`. The owner's data under `~/lazymkv-menu-spike/` is only read; writing is allowed only under
  `~/lazymkv-menu-spike/out/agent-mode-session-tool/`. Nothing of it is copied into the repository.
- **Every test's data is made up.** No line of a stored log, no script, no label and no file name of a real disc
  goes into a test, a fixture, a comment or a document.
- **What may be printed.** `lazymkv-menu` prints the driver's log lines to the agent that asked, which is what it is
  for. No other new code prints, logs or puts into an error a log line, a label or a reading; the developer verbs
  print ids, counts, numbers and fixed words.
- Commits are signed with the owner's key through the global git config, as `krcm0209
  <17315774+krcm0209@users.noreply.github.com>`; never `--no-gpg-sign` or `--no-verify`; no agent attribution in a
  commit or in pull request text. `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` must show `G`.
- Nothing is pushed, no pull request is opened and nothing is downloaded without the owner's word. Nothing is run
  on, written to or changed on the mini PC without the owner's yes to the list above; only the controller runs
  anything there.
- **A disc's Java runs only inside a containment:** on the Mac the spike's existing sandbox, installed by its own
  set-up as it is; on the mini PC the Windows step's launcher as it is (the build that ran the 317 entries). No code
  of this plan starts the driver directly.
- No new crate. `Cargo.lock` changes by the one edge of question 3 and nothing else.
- **Nothing that exists changes its behaviour.** The map builder, `core::menu`, the engine, `lazymkvctl`, the
  settings and every job file are untouched; `lazymkv-dev`'s other verbs print what they print today, but for the
  `menu` usage line, which gains three verbs.
- The limits are constants with the trial's values: a played script 65,536 bytes, a line 500 bytes with its line
  end, a word 63 bytes; a shown log line 260 characters; a log 64 MiB; 500 pictures a session, each at most 4,096
  pixels a side; a session 300 s with 60 s of grace; the launcher's output kept up to 8 MiB.
- **Paths given to a launcher are built from the runtime file's root as it is spelled** and names this code made.
  A canonical path is used only to compare (on Windows it carries a prefix the launcher refuses).
- **Sessions run one at a time for a runtime root.**
- Cargo on the Mac is always run as `CARGO`, which stands for `env CI=1 RUSTUP_AUTO_INSTALL=0
  PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`, with `--locked
  --offline`. The one exception is Task 3's step that adds the `sha2` edge. The workspace run is `CARGO test
  --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`; when other sessions
  load the Mac, the engine's stand-in tests are run again with `-- --test-threads=2`. There is no clippy and no
  rustfmt on the Mac; CI runs neither. Code behind `cfg(windows)` is first compiled by CI.

## Early stops

Each is written to the ledger and sent to the owner with its facts; nothing after it runs without an answer.

- **S1.** The first real session through the new code on the Mac does not give the key map's effect for plain Play,
  and the cause is not a fault of the new code.
- **S2.** A launcher refuses the layout or the command line of this plan and it cannot be met without changing a
  launcher, a sandbox file or the driver.
- **S3.** The work needs a new crate, a second change to `Cargo.lock`, or a change to what the map builder or
  `core::menu` give.
- **S4.** A test cannot be written without text from a real disc.
- **S5.** An entry of the 317 does not replay to its stored effect on the Mac, also when replayed again alone.
- **S6.** On the mini PC: a launch fails under the new code, or an entry of the first disc is not equal.
- **S7.** With question 2's yes: the agent gives no answer the builder accepts.

Three stops always happen: **A** after the Mac proof and the whole-branch review (push and draft pull request?),
**B** before anything on the mini PC (the list), **C** at the end (the results; ready for review?).

## The planner's rulings

Each with what it costs if wrong. None is ruled on by the owner yet.

- **ST-1 (the scope).** Question 1's recommended answer. With it: the split of `build_all` (FR-1) and the
  recognition of text on a frame (MB-8) move to step 5's first pull request, which is the first to need them; the
  reader's working folder is made there too. Cost: as said in question 1.
- **ST-2 (the agent's try).** Question 2's recommended answer. Cost: as said there.
- **ST-3 (`sha2`).** Question 3's recommended answer. Cost: as said there.
- **ST-4 (the size of the Windows run).** Question 4's recommended answer. Cost: as said there.
- **ST-5 (where the code lives).** `lazymkv-tools::menu_run`; the program `lazymkv-menu` as a second target of the
  same crate; the verbs in `lazymkv-dev`. No new package. Cost: none known; step 5 adds the program to the release.
- **ST-6 (a runtime file).** The code is told about a runtime by one JSON file: the root, the launcher and how it
  reports, the driver, and the hash of every file that must not change. Who writes it for a user is step 5's and the
  release's question; here the controller writes it for the two proofs. Cost: one small form that step 5 may have to
  change when the launcher is written in Rust.
- **ST-7 (the layout).** A disc tree is `ROOT/disc/NAME`; a session is `ROOT/run/JOB/FOLDER/SESSION`, where `FOLDER`
  is `explorer-N`, `checker-N`, `play` or `replay-N` and `SESSION` is `eNNN`, `v-ID-K` or `ID-K`. Every name is 1 to
  64 of `A-Z a-z 0-9 . _ -`. Cost: a job's tree is copied under the runtime's root instead of being used where the
  job keeps it; the Windows launcher allows nothing else.
- **ST-8 (the command's name and its binding).** The program is `lazymkv-menu`, so that a user can allow their agent
  exactly one command (part 11). It finds its state file through the environment variable `LAZYMKV_MENU_STATE`,
  which whoever starts the agent sets. Cost: an agent program that does not hand its environment on to the commands
  it runs cannot use it; step 5 would then write a wrapper file into the role's folder.
- **ST-9 (the texts stay the trial's).** The output lines, the exit codes 0, 1, 64, 69 and 75, the refusal words and
  the picture names are the trial's, which two runs of 13 discs proved with agents. Changed: the command's name, and
  `STOP: the menu runtime changed` in place of the sandbox's name. Cost: none known.
- **ST-10 (the player's profile is always passed).** Every session passes region, country and the three languages
  to the driver; the role's state holds them and a replay takes them from the map's `made.profile`. The briefs name
  no language and no region (part 8.8 makes the language the user's). Cost: a wording the trial's briefs did not
  have; question 2's try reads it once.
- **ST-11 (replays keep no pictures).** A replay session's pictures are deleted without being converted; nothing
  reads them. Cost: a replay that differs cannot be looked at, only its log.
- **ST-12 (CI builds for Windows).** The Windows test job uploads the two programs it built. The branch is therefore
  pushed, as a draft pull request, before the mini PC's proof, at stop A. Cost: a fault found on the mini PC is fixed
  by further commits on an open draft; the upload step stays in CI until step 5 ends. The other ways are a Windows
  target added to the Mac's Rust (a download, a build path never tried, and not the target the release uses) or
  cargo on the mini PC (in the folder phase 3's acceptance uses).
- **ST-13 (no retry by stretching time).** The Windows step replayed a differing entry again alone, then with all
  waits doubled, then quadrupled, and never needed it. The replayer does not stretch; the proofs replay a differing
  entry once more alone and count it apart. Cost: a slower machine than the two measured would miss entries.
- **ST-14 (normal priority, no waiting for a busy machine).** A session runs at normal priority, as measured, and
  the code does not wait for a rip to end. Cost: step 5 has to decide both for a job; a lower priority may lose key
  presses, which is why it is not tried here.
- **ST-15 (a killed command).** `lazymkv-menu` marks a session in its state before it starts one. A command that
  finds the mark of a session it cannot account for waits until that session's time is over. Nothing here catches a
  signal. Cost: after a command was killed, the next one waits up to six minutes.
- **ST-16 (what counts as not run).** With a last line: the causes `refused`, `folders` and `setup`, and an exit of
  66 (the driver could not prepare Java). Without one: no `log.txt` in the session folder. A session that did not
  run is not counted against the agent and is written into the state as a fault. Cost: none known.
- **ST-17 (shown lines are plain ASCII).** A character of a log line outside printable ASCII is shown as an escape.
  The trial escaped only what Python calls unprintable. Cost: text in another script reaches the agent as escapes;
  an agent reads labels from pictures, not from the log.
- **ST-18 (the stand-ins need a sparse file).** On Windows a stand-in is marked sparse before it gets its length,
  and a file system that refuses the mark refuses the tree. Cost: no tree on a volume without sparse files (FAT,
  exFAT); without the rule one disc's stand-ins would take the disc's size in real space.
- **ST-19 (the tree's proof).** The tree made from a job-shaped folder must hold the working copy's bytes file for
  file where both have the file, and the first disc's key map must replay on it. Cost: the other twelve are replayed
  on the working copies the trial made, not on new trees; step 3's own proof replayed kept sets of all of them.
- **ST-20 (the documents).** `docs/menu-agent/menu-command.md` for the runtime file, the layout and the command;
  the notes in `docs/menu-agent/step-4-session-tool.md`, in the form the map builder's notes have. Cost: none known.

## Review Focus

Five conditions the spec implies and that are most likely to bite. Each has its test in the task named.

1. **A session folder a disc's program tampered with:** `log.txt` is a link or over the limit, a picture's header
   claims 5,000 pixels a side, a picture already exists as a link. The session still ends, the bad file is skipped
   with its reason, nothing outside the folder is read or written. Tasks 3, 4.
2. **A launcher that does not behave:** no last line, a last line that says the program never ran, a process left
   behind, a launcher that never returns. The session ends within its time, is counted only when it ran, and a
   replay with a process left is never applied to a map. Tasks 3, 4, 6.
3. **An agent that pushes at its command:** a script outside its working folder or through a link, a script of
   65,537 bytes, an id that is not on its list, one session more than its limit, an extra word after the script.
   Each is refused with its fixed sentence, runs nothing and counts nothing. Task 5.
4. **A name that could leave the root:** a disc, job, folder or session name with a separator, `..`, a space, a
   trailing dot or 65 characters; a listing entry that climbs out of the tree. Refused before anything is made.
   Tasks 1, 4.
5. **A runtime that changed:** one hashed file differs, is missing or is a link. No session starts, the command
   exits 69 with its stop line, and the count is unchanged. Tasks 3, 5.

## Models

| Task | Implementer | Reviewer |
|---|---|---|
| 1 the disc tree | sonnet | sonnet |
| 2 the stand-in runtime | sonnet | sonnet |
| 3 the runtime file, the launch, the pictures | sonnet | opus |
| 4 one session | opus | opus |
| 5 the agent's command | opus | opus |
| 6 the replayer | sonnet | opus |
| 7 the three briefs | opus | opus |
| 8 the binding verb, CI, the documents | sonnet | sonnet |
| 10 whole-branch review | | opus |

Tasks 0, 9, 10 and 11 are the controller's. Only the controller reads the owner's data or reaches the mini PC.

## The files

| File | Holds |
|---|---|
| `crates/platform/src/lib.rs`, `crates/platform/src/win/files.rs` | `make_sparse_file` |
| `crates/tools/src/menu_run/mod.rs` | the names, the limits, `Profile` |
| `crates/tools/src/menu_run/tree.rs` | the disc tree |
| `crates/tools/src/menu_run/runtime.rs` | the runtime file, the hash check |
| `crates/tools/src/menu_run/launch.rs` | starting a launcher, its last line |
| `crates/tools/src/menu_run/ppm.rs` | a session's pictures |
| `crates/tools/src/menu_run/shown.rs` | the log lines an agent is shown |
| `crates/tools/src/menu_run/session.rs` | one session |
| `crates/tools/src/menu_run/command.rs` | the state file and the three verbs |
| `crates/tools/src/menu_run/replay.rs` | the replayer |
| `crates/tools/src/menu_run/briefs.rs`, `briefs/{explorer,checker,reader}.md` | the briefs and their test |
| `crates/tools/src/bin/lazymkv-menu.rs` | the program |
| `crates/fake-tools/src/menu_runtime.rs` | the stand-in launcher and driver (`fake-menu-runtime`) |
| `crates/fake-tools/tests/menu_{session,command,replay}.rs` | the tests that start a process |
| `crates/dev/src/cmd/menu_run.rs` | the verbs `tree`, `bind`, `replay` |
| `docs/menu-agent/menu-command.md`, `docs/menu-agent/step-4-session-tool.md` | the contract and the notes |

---

### Task 0: The ledger, the reference, the baseline (the controller)

- [ ] **Step 1:** The plan's workspace and ledger (the subagent-driven-development skill's `sdd-workspace`), with
  the owner's answers to the four questions as its first entries.
- [ ] **Step 2:** The reference, exported read-only into the workspace (which git ignores): `git archive
  claude/agent-mode-windows` of the files named under "The reference", unpacked under `<workspace>/reference/`.
  Every implementer's brief names that folder and says that only the files this plan names are read there. `git
  status --short` shows nothing of it.
- [ ] **Step 3:** The baseline: the workspace run of Global Constraints on the branch's head. Record passed, failed,
  ignored (4,620 passed on `main` at the map builder's merge).

### Task 1: The disc tree (`lazymkv-platform`, `lazymkv-tools`, `lazymkv-dev`)

**Files:**
- Modify: `crates/platform/src/lib.rs`, `crates/platform/src/win/files.rs`, `crates/tools/src/lib.rs` (`pub mod
  menu_run;`), `crates/dev/src/cmd/mod.rs`, `crates/dev/src/cmd/menu.rs` (the verb word, the usage lines and their
  four asserts), `crates/dev/src/lib.rs` (the synopsis)
- Create: `crates/tools/src/menu_run/mod.rs`, `crates/tools/src/menu_run/tree.rs`, `crates/dev/src/cmd/menu_run.rs`

**Interfaces:**
- Consumes: `lazymkv_platform::{read_plain, rename_no_replace}`; the listing's entry type and the name rule step 3
  uses for a kept file (`lazymkv_core::snapshot`, `lazymkv_core::recording::files`); `menu_build::testutil::{link_file,
  skip}` in tests.
- Produces:
  - `lazymkv_platform::make_sparse_file(path: &Path, len: u64) -> io::Result<()>`: makes the file new (never opens
    an existing one), marks it sparse where the system needs a mark (Windows: `FSCTL_SET_SPARSE`; a refused mark is
    the error and the file is removed), then sets its length.
  - `menu_run::{DISCS_DIR = "disc", SESSIONS_DIR = "run", NAME_MAX = 64}` and `menu_run::plain_name(name: &str) ->
    bool`: 1 to 64 of `A-Z a-z 0-9 . _ -`, not `.` or `..`, no dot at the end.
  - `menu_run::tree::make_tree(job_dir: &Path, out: &Path) -> Result<TreeReport, String>` and `TreeReport { copied:
    usize, copied_bytes: u64, stand_ins: usize, stand_in_bytes: u64 }`.
  - The verb `lazymkv-dev menu tree JOB --out DIR`, usage `menu tree [-h] JOB --out DIR`.

**The rules of `make_tree`:**
- It reads `JOB/files.json` (through `read_plain`, at most 64 MiB), `JOB/nav/` and `JOB/menu-files/`; each folder
  must be a real folder.
- `out` and `out` + `.lazymkv-new` must not exist and `out`'s parent must. The tree is built in the second and
  renamed with `rename_no_replace`; any failure removes what was built and leaves `out` absent.
- Every plain file below `nav/` and `menu-files/` is copied to the same relative path. A link, or anything that is
  neither a plain file nor a folder, refuses the tree. A path in both refuses the tree.
- Every listing entry whose path, ASCII letters folded, begins with `BDMV/STREAM/` gets a stand-in of the listed
  size at the listing's spelling, made with `make_sparse_file`. Its name must pass step 3's name rule and must not
  be a copied file. A listing with no such entry refuses the tree (`the listing names no clip`).
- The verb prints `tree copied=N stand_ins=K` then `TREE ok`, exit 0; a refusal prints `TREE failed: REASON`, exit
  1; a usage fault exits 2 in the form the other `menu` verbs have.

- [ ] **Step 1: Write the failing tests** (in `tree.rs` and `platform`; made-up job folders with
  `lazymkv_core::testsupport::Scratch`)

```rust
#[test] fn the_tree_holds_the_kept_files_and_a_stand_in_for_every_clip() {
    // nav/BDMV/index.bdmv "i", nav/BDMV/PLAYLIST/00001.mpls "p", menu-files/BDMV/JAR/00000.jar "j";
    // files.json lists those three, BDMV/STREAM/00001.m2ts size 3_000_000_000 and BDMV/STREAM/00002.m2ts size 0
    let report = make_tree(&job, &out).unwrap();
    assert_eq!((report.copied, report.stand_ins, report.stand_in_bytes), (3, 2, 3_000_000_000));
    assert_eq!(fs::read(out.join("BDMV/JAR/00000.jar")).unwrap(), b"j");
    assert_eq!(fs::metadata(out.join("BDMV/STREAM/00001.m2ts")).unwrap().len(), 3_000_000_000);
    assert!(!out.with_extension("lazymkv-new").exists());
}
#[test] fn a_stand_in_takes_no_space()                    // Unix: blocks * 512 < 1 MiB; Windows: the sparse attribute is set
#[test] fn an_existing_target_is_refused_and_left_alone()
#[test] fn a_link_among_the_kept_files_refuses_the_tree() // nothing is left of the part folder
#[test] fn a_listing_name_that_climbs_out_is_refused()    // "BDMV/STREAM/../../x.m2ts"
#[test] fn a_clip_spelled_in_another_case_gets_its_stand_in() // "bdmv/stream/00003.M2TS"
#[test] fn a_listing_without_a_clip_is_refused()          // Err("the listing names no clip")
#[test] fn a_file_in_both_folders_is_refused()
// platform
#[test] fn make_sparse_file_sets_the_length_and_refuses_an_existing_file()
// menu_run
#[test] fn plain_name_takes_only_the_plain_names() // "e001", "v-c001-2", "a.b" yes; "", ".", "..", "a b", "a/b", "a\\b", "a.", 65 chars no
```

  In `crates/dev/src/cmd/menu.rs`'s tests: `menu tree JOB --out DIR` gives `(0, "tree copied=3 stand_ins=2\nTREE
  ok\n", "")`; an existing `DIR` gives exit 1 and a line that starts `TREE failed: `; no `--out` gives exit 2. The
  usage line becomes `menu [-h] {show,check,off,publish,keep,build,tree} ...` in its four asserts and in the
  invalid-choice line.

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_run` and `-p
  lazymkv-platform ... make_sparse` and `-p lazymkv-dev ... menu`. Expected: they do not compile.
- [ ] **Step 3: Implement** the three signatures above and the verb. The verb's function lives in
  `cmd/menu_run.rs`; `cmd/menu.rs` only names the word and calls it.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: a playable tree from a job's kept files`.

### Task 2: The stand-in runtime (`fake-tools`)

**Files:**
- Modify: `crates/fake-tools/Cargo.toml` (`[[bin]] name = "fake-menu-runtime"`, `path = "src/menu_runtime.rs"`)
- Create: `crates/fake-tools/src/menu_runtime.rs`, `crates/fake-tools/tests/menu_runtime.rs`

**Interfaces:**
- Consumes: `lazymkv_core::menu::log::{parse, effect_of}` in its test only.
- Produces: the program `fake-menu-runtime`, which later tasks' tests reach as
  `env!("CARGO_BIN_EXE_fake-menu-runtime")`. It stands for the launcher and the driver in one.

**What it does.** It is started as a launcher is: `[--time-cap S] [--mitigations] DISC SESSION PROGRAM DISC SESSION
SCRIPT -maxsec N -persist DIR -region R -country C -menulang L -audiolang L -pglang L`. Anything else is exit 64.
It reads the made-up menu from `DISC/fake-menu.json`:

```json
{ "result": "last-line",
  "effects": { "": {"playlist": 1, "audio": 1, "pg": 4095, "pg_on": 0},
               "DOWN ENTER": {"playlist": 800, "audio": 2, "pg": 3, "pg_on": 1} },
  "clock": 4.25, "frame": [16, 12], "fault": null }
```

It writes the arguments it was given, one a line, to `SESSION/fake-args.txt`, plays `SCRIPT` line by line and
writes `SESSION/log.txt` in the driver's form (each line `[%9.3f] ` and the
text, the time one second on for each script line): `menu_drive start: ...` first; `SCRIPT n: WORDS` for each line;
`key K [N]` gives N lines `KEY K -> 0`; `shot NAME` writes `SESSION/NAME.ppm` (a `P6` picture of the `frame` size
whose every pixel is `(40 * keys pressed so far mod 256, 0, 0)`) and the lines `SHOT NAME.ppm WxH nonblack=N
bbox=0,0-W,H (argb draws pg=0 ig=1 bg=0, yuv events=0)` and `PIC line n shot NAME: FIRST|CHANGED hash=... nonblack=N
changed_area=0,0-W,H (WxH, N px)`; `keyshot K NAME` is the key then the shot; `state` writes the two register lines
and a `STATE(script)` line from the `effects` entry whose key is the keys pressed so far joined by one space (the
entry `""` when there is none), with `tell_time` the `clock`; `until PLAYLIST n MAX` writes `HIT after 0.10s` when
that entry's playlist is `n`, else `TIMEOUT after MAXs`; any other verb gives only its `SCRIPT` line. It ends with
`STATE(end) ...` and `closed`. The exact spelling of each line is the one `crates/core/src/menu/log.rs` reads.

With `"result": "last-line"` it writes `SESSION/stdout.txt` and prints, as its last line, `SBRUN rc=0 cause=exit
seconds=1.0 peak_mb=1 left=0 switches=mitigations`. With `"exit-code"` it prints one line of its own and exits 0.

`"fault"` makes one thing go wrong: `"refuse"` (nothing written; `SBRUN rc=64 cause=refused reason=space ...` and
exit 64, or with `exit-code` the line `sbrun: refused` on standard error and exit 64); `"busy"` (`SBRUN rc=70
cause=setup call=busy error=0 ...`, exit 70); `"jvm"` (the log's first line only; `rc=66 cause=exit`, exit 66);
`"exit3"` (the whole log; `rc=3 cause=exit`, exit 3); `"hang"` (the log's first line, then it sleeps until it is
killed); `"no-line"` (the whole log, exit 0, no last line); `"left"` (`left=1`); `"log-link"` (`log.txt` is a link
to a file outside the session folder; skipped where the test cannot make a link); `"big-ppm"` (one picture whose
header says `5000 5000`); `"loud"` (9 MiB of other lines on standard output before the last line).

- [ ] **Step 1: Write the failing test** (`tests/menu_runtime.rs`): a disc folder with the JSON above and the script
  `key DOWN\nkey ENTER 1 0\nuntil PLAYLIST 800 30000\nshot a1\nstate\n`; start the program with the arguments above;

```rust
let log = lazymkv_core::menu::log::parse(&fs::read(session.join("log.txt")).unwrap());
let effect = lazymkv_core::menu::log::effect_of(&log).unwrap();
assert_eq!((effect.playlist.as_str(), effect.audio, effect.subtitle, effect.subtitle_shown), ("00800", Some(2), Some(3), true));
assert!(fs::read(session.join("a1.ppm")).unwrap().starts_with(b"P6\n16 12\n255\n"));
assert!(String::from_utf8_lossy(&output.stdout).lines().last().unwrap().starts_with("SBRUN rc=0 cause=exit "));
```

  and one test for each fault's exit code and last line.
- [ ] **Step 2: Run it and see it fail.** `CARGO test -p fake-tools --locked --offline --test menu_runtime`.
- [ ] **Step 3: Implement** the program (`serde_json` only; no thread, no clock but the sleep of `"hang"`).
- [ ] **Step 4: Run it and see it pass.**
- [ ] **Step 5: Commit:** `tests: a stand-in menu runtime that plays a made-up menu`.

### Task 3: The runtime file, the launch, the pictures (`lazymkv-tools`)

**Files:**
- Modify: `crates/tools/Cargo.toml` (`sha2.workspace = true`), `Cargo.lock` (that one edge),
  `crates/tools/src/menu_run/mod.rs`
- Create: `crates/tools/src/menu_run/{runtime,launch,ppm,shown}.rs`

**Interfaces:**
- Consumes: `lazymkv_platform::{read_plain, ProcessGuard, Spawn, GuardedChild, KillHandle}`;
  `menu_build::picture::{Picture, write_png_new}`; `menu_build::LOG_MAX_BYTES`.
- Produces:
  - `menu_run::Profile { region, country, menu_lang, audio_lang, pg_lang: String }` with `Profile::from_value(&Value)
    -> Result<Profile, String>` (exactly those five keys; region `A`, `B` or `C`; country two ASCII letters; each
    language three), `to_value(&self) -> Value` and `driver_options(&self) -> Vec<String>` (`-region R -country C
    -menulang L -audiolang L -pglang L`).
  - `menu_run::{SESSION_SECONDS: u32 = 300, GRACE_SECONDS: u32 = 60, OUTPUT_MAX: usize = 8 MiB, PICTURES_MAX: usize
    = 500}`.
  - `runtime::{RUNTIME_FORM = "lazymkv menu runtime v1", ResultForm { LastLine, ExitCode }, Runtime { root: PathBuf,
    launcher: PathBuf, result: ResultForm, launcher_options: Vec<String>, driver: PathBuf, files: BTreeMap<String,
    String> }, read_runtime(path: &Path) -> Result<Runtime, String>, check_files(rt: &Runtime) -> Result<(),
    String>}`.
  - `launch::{Cause { Exit, Time, Write, Memory, Setup, Folders, Refused, Killed }, LastLine { rc: i32, cause:
    Cause, left: u32, seconds: f64 }, last_line(stdout: &[u8]) -> Option<LastLine>, Launched { exit: Option<i32>,
    killed: bool, stdout: Vec<u8>, stderr: Vec<u8>, seconds: f64 }, launch(guard: &dyn ProcessGuard, spawn: &Spawn,
    cap: Duration, cancel: &dyn Fn() -> bool) -> io::Result<Launched>}`.
  - `ppm::{read_ppm(bytes: &[u8]) -> Result<Picture, &'static str>, half(picture: &Picture) -> Picture,
    convert_pictures(folder: &Path, keep: bool) -> (Vec<String>, Vec<(String, &'static str)>)}`.
  - `shown::{SHOWN_MAX: usize = 260, shown_lines(log: &[u8]) -> Vec<String>}`.

**The runtime file** (JSON, UTF-8, at most 1 MiB, read through `read_plain`, every key required, no other key):

```json
{ "form": "lazymkv menu runtime v1",
  "root": "/made/up/root",
  "launcher": "bin/sbrun",
  "result": "exit-code",
  "launcher_options": [],
  "driver": "bin/menu_drive",
  "files": { "bin/sbrun": "<64 hex digits>", "bin/menu_drive": "<64 hex digits>" } }
```

`root` is absolute and is kept as spelled. `launcher`, `driver` and each key of `files` are relative names with `/`
between parts, each part a `plain_name`; they are joined to `root` part by part. `launcher` and `driver` must be
keys of `files`. `result` is `last-line` or `exit-code`. `check_files` reads each file through `read_plain` (at
most 256 MiB) and compares its SHA-256, lower-case hex; its error is the relative name of the first file, in name
order, that is missing, not plain or different.

**The launch.** `launch` starts the program through the guard with no input, drains standard output and standard
error on their own threads keeping the last `OUTPUT_MAX` bytes of each, ends the process tree when `cap` has passed
or `cancel` says so (`killed` is then true), and never returns before the process has been reaped. `last_line`
takes the last line that starts with `SBRUN rc=` and reads `rc`, `cause` (the seven words of the Windows launcher)
and, when present, `left` and `seconds`; a line without a readable `rc` or with an unknown `cause` gives `None`.

**The pictures.** `read_ppm` takes `P6`, white space, width, white space, height, white space, `255`, one white
space byte, then exactly `width * height * 3` bytes; a side is 1 to 4,096. Its refusals are fixed words. `half`
keeps every second pixel of every second row from the first, so its size is `((w + 1) / 2, (h + 1) / 2)`.
`convert_pictures` takes the folder's entries that end in `.ppm` and whose stem is a shot name (one or two
lower-case letters and one to three digits), in name order, at most `PICTURES_MAX` (the rest are skipped as `too
many pictures`), reads each through `read_plain` (at most `4096 * 4096 * 3 + 64` bytes), and with `keep` writes
`STEM.png` and `STEM_half.png` with `write_png_new` (an existing output skips the picture as `output exists`); then
it removes the `.ppm`. Without `keep` it only removes. It returns the stems converted and the names skipped with
their reason (`not a plain file`, `more than one link`, `too large`, `not a picture`, `output exists`, `cannot
write`, `too many pictures`). It never fails.

**The shown lines.** A log line is shown when it holds one of: `menu_drive start`, `setting REGION`, `setting
AUDIO_LANG`, `setting PG_LANG`, `setting MENU_LANG`, `setting COUNTRY`, `bd_open_disc failed`, `opened in`,
`bd_play ->`, `SCRIPT `, `KEY `, `until `, `SETTLEPIC`, `settled after`, `SHOT `, `PIC `, `REG PSR`, `EVENT TITLE`,
`EVENT PLAYLIST`, `EVENT AUDIO_STREAM`, `EVENT PG_TEXTST`, `EVENT ERROR`, `EVENT MENU`, `EVENT POPUP`,
`STATE(script`, `STATE(end`, `maxsec`, `VCLIP open`, `unknown`, `bytes read`, `sandbox`, `deny`, `Denied`,
`Exception`, `ERROR`; and does not hold `EVENT END_OF_TITLE`. It is cut to 260 characters, and every character
outside `0x20` to `0x7e` is written as `\xNN`, `\uNNNN` or `\UNNNNNNNN` (ST-17).

- [ ] **Step 1: Add the edge.** `sha2.workspace = true` in `crates/tools/Cargo.toml`, then once `CARGO update
  --workspace --offline`. `git diff Cargo.lock` must show one added line, ` "sha2",`, in the block of
  `lazymkv-tools`, and nothing else; anything else is stop S3.
- [ ] **Step 2: Write the failing tests** (unit tests in the four files; made-up data only)

```rust
// runtime.rs
#[test] fn a_runtime_file_reads_and_keeps_the_root_as_spelled()
#[test] fn an_unknown_key_a_missing_key_or_another_form_is_refused()
#[test] fn a_launcher_that_is_not_among_the_files_is_refused()
#[test] fn a_name_with_a_parent_step_or_a_space_is_refused()      // "bin/../x", "bin/a b"
#[test] fn check_files_passes_then_names_the_file_that_changed()  // Err("bin/menu_drive") after one byte changes
#[test] fn check_files_refuses_a_missing_file_and_a_link()
// launch.rs
#[test] fn the_last_line_is_read() {
    let line = last_line(b"noise\nSBRUN rc=71 cause=time seconds=360.1 peak_mb=300 left=0 switches=mitigations\n").unwrap();
    assert_eq!((line.rc, line.cause, line.left), (71, Cause::Time, 0));
}
#[test] fn the_last_of_two_lines_counts_and_trailing_text_does_not_hide_it()
#[test] fn no_line_an_unknown_cause_or_an_unreadable_rc_gives_none()
// `launch` itself needs a process: its tests are Task 4's (the cap, cancel, output past the limit)
// ppm.rs
#[test] fn a_picture_reads_and_halves() {
    let p = read_ppm(b"P6\n3 2\n255\n\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12").unwrap();
    assert_eq!((p.width, p.height), (3, 2));
    let h = half(&p);
    assert_eq!((h.width, h.height, h.rgb), (2, 1, vec![1, 2, 3, 7, 8, 9]));
}
#[test] fn a_header_of_5000_pixels_a_short_body_or_another_depth_is_refused()
#[test] fn a_folder_is_converted_and_the_ppm_removed()             // a1.ppm -> a1.png, a1_half.png, no a1.ppm
#[test] fn without_keep_the_ppm_is_removed_and_nothing_written()
#[test] fn a_picture_that_is_a_link_or_whose_output_exists_is_skipped_with_its_reason()
#[test] fn a_name_that_is_no_shot_name_is_left_alone()             // "frame.ppm", "A1.ppm"
#[test] fn the_501st_picture_is_skipped()
// shown.rs
#[test] fn the_named_lines_are_shown_and_others_are_not()          // "[  1.000] KEY ENTER -> 0" yes; "[  1.000] LIB x" no
#[test] fn end_of_title_events_are_never_shown()
#[test] fn a_long_line_is_cut_at_260_and_a_strange_character_is_escaped() // U+202E -> "\u202e", 0x07 -> "\x07"
// mod.rs
#[test] fn a_profile_reads_checks_and_gives_the_driver_its_options()
```

- [ ] **Step 3: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline menu_run`.
- [ ] **Step 4: Implement** the signatures above.
- [ ] **Step 5: Run them and see them pass,** then the workspace run.
- [ ] **Step 6: Commit:** `menu: the runtime file, the launch and a session's pictures`.

### Task 4: One session (`lazymkv-tools`, tests in `fake-tools`)

**Files:**
- Create: `crates/tools/src/menu_run/session.rs`, `crates/fake-tools/tests/menu_session.rs`
- Modify: `crates/tools/src/menu_run/mod.rs`

**Interfaces:**
- Consumes: Task 3's `Runtime`, `check_files`, `launch`, `last_line`, `Cause`, `convert_pictures`, `Profile`; Task
  2's program; `lazymkv_platform::native_guard()` in the tests (so Windows runs them through its Job Object).
- Produces:
  - `session::{Pictures { Keep, Drop }, SessionRequest<'a> { disc: &'a str, session: &'a str, script: &'a [u8],
    profile: &'a Profile, maxsec: u32, pictures: Pictures }, SessionEnd { ran: bool, exit: i32, cause: Cause, left:
    u32, seconds: f64, folder: PathBuf, log: Vec<u8>, pictures: Vec<String>, skipped: Vec<(String, &'static str)> },
    SessionRefused { Name(&'static str), Exists, RuntimeChanged(String), NotStarted(String) }}`
  - `session::run_session(rt: &Runtime, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool, req: &SessionRequest)
    -> Result<SessionEnd, SessionRefused>`

**The rules, in this order:**
1. **Names.** `disc` is one `plain_name`. `session` is two or three `plain_name`s joined by `/` (job, an optional
   folder, the session). `maxsec` is 1 to 3,600. `script` is at most `menu_build::SCRIPT_MAX_BYTES`. A fault is
   `Name` with a fixed word.
2. **Folders.** `ROOT/disc/DISC` must be a real folder. Going down from `ROOT/run`, no existing part of the session's
   path may be a link, and no folder above the session may hold `log.txt` or `script.txt` (a session inside a
   session). The session folder must not exist: `Exists`.
3. **The runtime.** `check_files`; a difference is `RuntimeChanged(name)`. Nothing has been made yet.
4. **The lock.** `ROOT/run/session.lock` is made when missing and locked for the whole launch with the standard
   library's file lock, waiting for another session of the same root to end.
5. **The folder.** The parents and the session folder are made (a folder that appeared meanwhile is `Exists`);
   `script.txt` is written new with the script's bytes. A failure here removes the folder: `NotStarted`.
6. **The launch.** The command line is `LAUNCHER [--time-cap T] OPTIONS DISC_DIR SESSION_DIR DRIVER DISC_DIR
   SESSION_DIR SESSION_DIR/script.txt -maxsec M -persist SESSION_DIR/state` and the profile's five options. `T` is
   `maxsec + 60` and is passed only with `last-line`; `OPTIONS` are the runtime file's. Every path is the root as
   spelled joined with the platform's separator. The cap given to `launch` is `maxsec + 60` s with `exit-code` and
   `maxsec + 120` s with `last-line`. A launcher that cannot be started removes the folder: `NotStarted`.
7. **The end.** With `last-line`: the last line gives `exit`, `cause` and `left`; without a line, `cause` is
   `Killed` when the tool ended it and `Setup` otherwise, and `exit` is the launcher's own or -1. With `exit-code`:
   `exit` is the process's (-9 and `Killed` when the tool ended it), `cause` is `Exit`, and the launcher's kept
   output is written new as `SESSION/stdout.txt` when no such file exists.
8. **Whether it ran** (ST-16). `last-line`: not when the cause is `Refused`, `Folders` or `Setup`, and not when the
   exit is 66. `exit-code`: only when `SESSION/log.txt` exists.
9. **What is read back.** The session folder must still be a real folder, else everything is skipped as `session
   folder replaced`. `log.txt` through `read_plain`, at most `LOG_MAX_BYTES`; unreadable is an empty log and a
   skipped entry with the reason. Then `convert_pictures(folder, keep)`.

- [ ] **Step 1: Write the failing tests** (`tests/menu_session.rs`; a helper `runtime(tag, result)` makes a root
  with `bin/` holding a copy of the stand-in under the launcher's name and an empty file as the driver, a `disc/d01`
  with `fake-menu.json`, and a runtime file with the true hashes)

```rust
#[test] fn a_session_runs_and_its_log_gives_the_effect() {          // both result forms
    let end = run_session(&rt, &*native_guard(), &|| false, &request("d01", "job/explorer-1/e001", SCRIPT)).unwrap();
    assert!(end.ran); assert_eq!((end.exit, end.cause, end.left), (0, Cause::Exit, 0));
    let effect = effect_of(&parse(&end.log)).unwrap();
    assert_eq!(effect.playlist, "00800");
    assert_eq!(end.pictures, ["a1"]);
    assert!(end.folder.join("a1.png").is_file() && end.folder.join("a1_half.png").is_file() && !end.folder.join("a1.ppm").exists());
    assert_eq!(fs::read(end.folder.join("script.txt")).unwrap(), SCRIPT);
}
#[test] fn with_pictures_dropped_no_picture_is_left()
#[test] fn the_launcher_gets_the_documented_command_line()   // fake-args.txt, line for line; with last-line it starts "--time-cap", "360", "--mitigations"
#[test] fn an_existing_session_folder_is_refused_and_untouched()
#[test] fn a_name_with_a_separator_a_parent_step_a_space_or_65_characters_is_refused_before_anything_is_made()
#[test] fn a_session_inside_a_session_is_refused()
#[test] fn a_changed_runtime_file_starts_nothing()            // Err(RuntimeChanged("bin/menu_drive")); no folder made
#[test] fn a_refused_launch_did_not_run()                     // fault "refuse": ran == false, both forms
#[test] fn a_busy_launcher_did_not_run()                      // fault "busy": cause Setup, ran == false
#[test] fn java_that_could_not_start_did_not_run()            // fault "jvm": exit 66, ran == false
#[test] fn a_driver_that_fails_ran_and_its_log_is_kept()      // fault "exit3": ran, exit 3
#[test] fn a_launcher_that_hangs_is_ended_and_the_session_ran()  // maxsec 1 and a test-only grace; cause Killed
#[test] fn cancel_ends_a_session_at_once()                    // fault "hang", cancel true after the log appears
#[test] fn output_past_the_limit_is_dropped_and_the_last_line_is_still_read()   // fault "loud"
#[test] fn a_missing_last_line_is_a_setup_fault()             // fault "no-line"
#[test] fn a_process_left_behind_is_reported()                // fault "left": end.left == 1
#[test] fn a_log_that_is_a_link_gives_an_empty_log_and_a_reason()   // fault "log-link"
#[test] fn a_picture_with_a_false_header_is_skipped()         // fault "big-ppm"
#[test] fn two_sessions_of_one_root_do_not_overlap()          // two threads; the second starts after the first's log is closed
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p fake-tools --locked --offline --test menu_session`.
- [ ] **Step 3: Implement** `run_session`. The grace is a crate-private value the tests can shorten; the public
  constant stays 60.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: one session through a launcher`.

### Task 5: The agent's command (`lazymkv-tools`, tests in `fake-tools`)

**Files:**
- Create: `crates/tools/src/menu_run/command.rs`, `crates/tools/src/bin/lazymkv-menu.rs`,
  `crates/fake-tools/tests/menu_command.rs`
- Modify: `crates/tools/src/menu_run/mod.rs`

**Interfaces:**
- Consumes: `run_session` and its types; `shown_lines`; `read_runtime`; `menu_build::CheckEntry`;
  `menu_build::picture::{read_png, write_png_new}`; `lazymkv_core::menu::log::{parse, default_shot}`.
- Produces:
  - `command::{COMMAND = "lazymkv-menu", STATE_ENV = "LAZYMKV_MENU_STATE", STATE_FORM = "lazymkv menu command state
    v1", EXIT_OK = 0, EXIT_FAILED = 1, EXIT_REFUSED = 64, EXIT_RUNTIME = 69, EXIT_STOP = 75, SCRIPT_MAX = 65_536,
    LINE_MAX = 500, WORD_MAX = 63, STOP_RUNTIME = "STOP: the menu runtime changed", STOP_SESSIONS = "session stop
    reached", USAGE = "usage: lazymkv-menu play SCRIPT | lazymkv-menu check ID | lazymkv-menu status"}`
  - `command::{Role { Explorer, Checker }, Binding { runtime: PathBuf, disc: String, job: String, folder: String,
    work: PathBuf, profile: Profile, maxsec: u32 }}`
  - `command::bind_explorer(state: &Path, binding: &Binding, cap: u32) -> Result<(), String>` and
    `command::bind_checker(state: &Path, binding: &Binding, runs_per_id: u32, entries: &[CheckEntry]) -> Result<(),
    String>`: each writes the state file new.
  - `command::close_state(state: &Path) -> Result<(), String>`; `command::read_state(state: &Path) ->
    Result<StateView, String>` with `StateView { role: Role, used: u32, checks: BTreeMap<String, Vec<String>>,
    running: bool, closed: bool, fault: Option<String> }` (what step 5's runner reads).
  - `command::main_with(args: &[String], state: Option<&Path>, guard: &dyn ProcessGuard, out: &mut dyn Write, err:
    &mut dyn Write) -> i32`. The program is its ten lines: the arguments, `STATE_ENV`, `native_guard()`, the exit.

**The state file** (JSON, written in place through the locked handle; every verb holds the standard library's
exclusive lock on it from its first read to its last write, the session included):

```json
{ "form": "lazymkv menu command state v1", "role": "checker", "runtime": "/made/up/runtime.json",
  "disc": "d01", "job": "job", "folder": "checker-1", "work": "/made/up/work",
  "profile": {"region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "eng", "pg_lang": "eng"},
  "maxsec": 300, "cap": 2,
  "entries": {"c001": {"script": "/made/up/map/scripts/c001.txt", "label_shot": "a1"}},
  "used": 0, "names": {}, "checks": {}, "running": null, "closed": false, "fault": null }
```

An explorer's `entries` is `{}` and its `cap` is its number of sessions; a checker's `cap` is the runs for one id.
An id is `play` or `c` and three digits. `names` holds the last number given to a session name, under `e` for an
explorer and under the id for a checker; it only goes up, so a name is never given twice, also after a session that
did not run.

**The verbs.**

| Verb | Role | Standard output | Exit |
|---|---|---|---|
| `play SCRIPT` | explorer | the shown lines, then `== session eNNN exit RC wall Ns pictures K` | 0 when RC is 0, else 1 |
| `check ID` | checker | `== check ID run N exit RC picture shots/ID-N.png`, or `... picture none` | 0 when RC is 0, else 1 |
| `status` | both | `sessions used U of C` (a checker's C is its cap times its ids) | 0 |

- **`play`.** The script's path is taken from `work`; its real path must be inside `work`'s real path; it is read
  through `read_plain` (at most `SCRIPT_MAX`). It must be printable ASCII with tab, CR and LF; a line with its line
  end at most 500 bytes; a word, after a `#` and what follows is cut, at most 63 bytes; the second word after `shot`
  and the third after `keyshot` a shot name. The session is `eNNN` with the next number of `names`. At `used >= cap` the verb prints
  `session stop reached` on standard error and exits 75. After the run, every `SHOT.png` and `SHOT_half.png` of the
  session with a shot name is read with `read_png` and written anew into `work/shots/eNNN/`; `K` counts the
  full-size ones.
- **`check`.** The id must be in `entries`; an id with `cap` names in `checks[ID]` already is refused. The session
  is `v-ID-N` with the next number of `names`; the script's bytes are read from the entry's path through `read_plain`. The picture is the frame of the entry's
  `label_shot`, or for a null shot the log's `default_shot`; it is written anew as `work/shots/ID-N.png` and
  `ID-N_half.png`; no such frame is `picture none`. The session's name is added to `checks[ID]`.
- **Counting** (ST-15, ST-16). The name's number, `used` (and the check's name) and `running = {"session": NAME,
  "until": SECONDS}` are written before the session starts; `until` is the Unix time of the start plus `maxsec` plus
  120. `used` and the check's name are taken back when `run_session` refuses or the session did not run; the number
  is not. A session that did not run also sets `fault` to its cause's word and its exit (`setup 70`, `exit 66`), a
  refusal to `not started`, and the verb is refused with `the session could not be started`. `running` is cleared
  after. A verb that finds `running` set and its time not yet over prints `waiting N
  s for an earlier session to end` on standard error and waits; `status` does not wait.
- **Refusals** go to standard error as `refused: REASON` with exit 64, and count nothing. The reasons are fixed
  sentences that never quote a file's content: `the script must be a file inside the work folder`, `the script is
  not a plain file with one link`, `the script is larger than 64 KiB`, `the script holds a character that is not
  printable ASCII`, `line N of the script is longer than 500 bytes`, `line N of the script has a word longer than 63
  bytes`, `line N of the script: a shot name must be a letter or two and a number`, `play is not a verb of the
  checker`, `check is not a verb of the explorer`, `play takes one script and nothing else`, `check takes one id and
  nothing else`, `status takes no argument`, `not an id of this check`, `ID has been run N times already`, `the
  verbs are play, check and status`, `shots/NAME already exists`, `session NAME already exists`, `the session could
  not be started`, `the state is closed`.
- **Other ends.** No state named, or one that cannot be read as the form: `lazymkv-menu: not bound to a job` on
  standard error, exit 64. Fewer than one argument: `USAGE` on standard error, exit 64. `RuntimeChanged`: the line
  `STOP: the menu runtime changed` on standard output, exit 69.

- [ ] **Step 1: Write the failing tests** (`tests/menu_command.rs`, with Task 4's helper; `main_with` is called in
  the test's own process)

```rust
#[test] fn play_runs_a_session_shows_its_lines_and_copies_its_pictures() {
    let (code, out, err) = menu(&state, &["play", "scripts/a.txt"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.lines().any(|l| l.contains("KEY ENTER -> 0")));
    let last = out.lines().last().unwrap();
    assert!(last.starts_with("== session e001 exit 0 wall ") && last.ends_with("s pictures 1"));
    assert!(work.join("shots/e001/a1.png").is_file() && work.join("shots/e001/a1_half.png").is_file());
    assert_eq!(read_state(&state).unwrap().used, 1);
}
#[test] fn the_second_play_is_e002()
#[test] fn play_at_the_cap_stops_with_75_and_runs_nothing()        // cap 1: err == "session stop reached\n"
#[test] fn a_script_outside_the_work_folder_or_through_a_link_is_refused()
#[test] fn a_script_of_65537_bytes_a_501_byte_line_a_64_byte_word_or_a_bad_shot_name_is_refused()   // each its sentence; used == 0
#[test] fn an_extra_word_after_the_script_is_refused()
#[test] fn check_runs_the_stored_script_and_gives_the_label_shots_frame() {
    let (code, out, _) = menu(&state, &["check", "c001"]);
    assert_eq!((code, out.as_str()), (0, "== check c001 run 1 exit 0 picture shots/c001-1.png\n"));
    assert_eq!(read_state(&state).unwrap().checks["c001"], ["v-c001-1"]);
    assert_eq!(fs::read(session_dir("checker-1/v-c001-1").join("script.txt")).unwrap(), fs::read(&stored_script).unwrap());
}
#[test] fn a_check_without_a_shot_takes_the_last_shot_before_the_last_enter()
#[test] fn a_check_with_no_frame_says_picture_none_and_still_counts()
#[test] fn a_third_run_of_an_id_is_refused()                       // cap 2: "refused: c001 has been run 2 times already"
#[test] fn an_id_that_is_not_on_the_list_is_refused()
#[test] fn each_role_is_refused_the_others_verb()
#[test] fn status_says_what_is_used()                              // "sessions used 1 of 150\n"; a checker with 3 ids and cap 2: "of 6"
#[test] fn a_session_that_did_not_run_counts_nothing_and_leaves_a_fault()   // fault "busy": exit 64, used == 0, fault == Some("setup 70")
#[test] fn the_play_after_one_that_did_not_run_gets_a_new_name()   // e001 did not run; the next is e002 and used == 1
#[test] fn a_failed_driver_counts_and_exits_1()                    // fault "exit3"
#[test] fn a_changed_runtime_stops_with_69_and_counts_nothing()    // out == "STOP: the menu runtime changed\n"
#[test] fn a_closed_state_refuses_every_verb()
#[test] fn no_state_or_a_state_of_another_form_is_not_bound()
#[test] fn a_mark_left_by_a_killed_command_makes_the_next_one_wait()  // "until" two seconds ahead; err starts "waiting "
#[test] fn the_state_file_is_written_new_and_never_over_another()  // bind twice: the second is an error
```

  And in the tools crate: `the_program_is_named_as_the_command` (the target's name in `Cargo.toml` equals
  `COMMAND`).
- [ ] **Step 2: Run them and see them fail.** `CARGO test -p fake-tools --locked --offline --test menu_command`.
- [ ] **Step 3: Implement** the signatures above and the program.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: the agent's one command`.

### Task 6: The replayer (`lazymkv-tools`, `lazymkv-dev`, tests in `fake-tools`)

**Files:**
- Create: `crates/tools/src/menu_run/replay.rs`, `crates/fake-tools/tests/menu_replay.rs`
- Modify: `crates/tools/src/menu_run/mod.rs`, `crates/dev/src/cmd/menu_run.rs`, `crates/dev/src/cmd/menu.rs` (the
  verb word, the usage lines and their four asserts), `crates/dev/src/lib.rs`

**Interfaces:**
- Consumes: `run_session` (with `Pictures::Drop`); `menu_build::{load_map, apply_replays, ReplayRun}`; the
  crate-private reading of an entry's script from the map folder and the comparison of an effect with a map's
  stored effect, both as `apply_replays` uses them; `lazymkv_core::menu::log::{parse, effect_of}`.
- Produces:
  - `replay::{ReplayPlan<'a> { map_dir: &'a Path, disc: &'a str, job: &'a str, folder: &'a str, only:
    Option<&'a [String]>, runs: u32, maxsec: u32 }, RunOutcome { session: String, exit: i32, ran: bool, left: u32,
    seconds: f64, effect: Result<Effect, String> }, EntryRuns { id: String, runs: Vec<RunOutcome> }, Verdict {
    Equal, Differs, NoEffect, NotRun, NoStoredEffect }}`
  - `replay::replay_map(rt: &Runtime, guard: &dyn ProcessGuard, cancel: &dyn Fn() -> bool, plan: &ReplayPlan) ->
    Result<Vec<EntryRuns>, String>`
  - `replay::verdict(map: &Value, entry: &EntryRuns) -> Verdict` and `replay::replay_runs(entries: &[EntryRuns]) ->
    BTreeMap<String, Vec<ReplayRun>>`
  - The verb `lazymkv-dev menu replay MAP --runtime FILE --disc NAME --job NAME [--runs N] [--only ID]...
    [--apply]`.

**The rules.**
- The map is read with `load_map`. The entries are `play` when it has a script, then every choice with an id and a
  script, in the map's order; `only` keeps the ids it names, and an id that names no such entry is an error.
- The profile is the map's `made.profile`; a map without a readable one is an error (`the map names no player
  profile`).
- `ROOT/run/JOB/FOLDER` must not exist. Each run is the session `JOB/FOLDER/ID-K`, K from 1 to `runs`, one after
  the other, with the script's bytes as the map folder holds them. `RunOutcome.session` is `FOLDER/ID-K`, which is
  the name `apply_replays` wants below `ROOT/run/JOB`.
- A refused session other than `RuntimeChanged` is a run with `ran` false and its reason as the effect's error;
  `RuntimeChanged` ends the replay with an error.
- `verdict`: `NotRun` when a run did not run; `NoEffect` when a run that ran gives no effect; `NoStoredEffect` when
  the map's entry has none; `Equal` when every run's effect equals the stored one; else `Differs`.
- The verb takes the first free `replay-N` as the folder; `--runs` is 1 to 9 and 3 when not given. It prints one
  line an entry, `ID VERDICT runs=N seconds=S` with the verdict as `equal`, `differs`, `no-effect`, `not-run` or
  `no-stored-effect`, then `REPLAY ok|failed entries=N equal=K`. Without `--apply` the map is never written, and the
  exit is 0 only when every entry is `equal`. With `--apply` the verb refuses when a run left a process (`a session
  left a process running`), else calls `apply_replays(MAP, ROOT/run/JOB, replay_runs(..))`, prints `replay
  replayed=N failed=N`, and exits 0 when that call succeeds. A usage fault exits 2.

- [ ] **Step 1: Write the failing tests** (`tests/menu_replay.rs`; a made-up map at level `checked` built with the
  map builder's own public calls, whose `play` and `c001` scripts and stored effects fit the stand-in's menu)

```rust
#[test] fn three_equal_runs_make_a_checked_entry_replayed() {
    let entries = replay_map(&rt, &*native_guard(), &|| false, &plan(&map_dir, 3)).unwrap();
    assert!(entries.iter().all(|e| verdict(&map, e) == Verdict::Equal && e.runs.len() == 3));
    assert_eq!(entries[1].runs[2].session, "replay-1/c001-3");
    let mut replayed = apply_replays(&map_dir, &root.join("run/job"), &replay_runs(&entries)).unwrap().replayed;
    replayed.sort();
    assert_eq!(replayed, ["c001", "play"]);
}
#[test] fn every_replay_session_holds_the_maps_script_and_no_picture()
#[test] fn a_run_that_gives_another_effect_differs()            // the disc's menu changed between the map and the replay
#[test] fn a_run_that_did_not_run_is_not_run_and_keeps_its_exit()    // fault "busy"
#[test] fn a_run_without_an_effect_is_no_effect()               // "clock": 0.5
#[test] fn only_keeps_the_named_ids_and_an_unknown_id_is_an_error()
#[test] fn an_existing_replay_folder_is_refused()
#[test] fn a_map_without_a_profile_is_refused()
#[test] fn a_changed_runtime_ends_the_replay()
#[test] fn apply_is_refused_when_a_run_left_a_process()         // fault "left": the verb exits 1, the map's bytes are unchanged
```

  In `crates/dev/src/cmd/menu.rs`'s tests, the faults that start no process: `menu replay` with no `--runtime`
  exits 2; `--runs 0` exits 2; a map folder that does not read exits 1 with a last line that starts `REPLAY
  failed`. The lines of a full run are asserted in `tests/menu_replay.rs` through `lazymkv_dev::dispatch`: `play equal runs=3 seconds=`, `c001 equal runs=3
  seconds=`, last line `REPLAY ok entries=2 equal=2`; with `--apply`, `replay replayed=2 failed=0` before it. The
  usage line becomes `menu [-h] {show,check,off,publish,keep,build,tree,replay} ...`.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement** the signatures above and the verb.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Commit:** `menu: the replayer`.

### Task 7: The three briefs (`lazymkv-tools`)

**Files:**
- Create: `crates/tools/src/menu_run/briefs.rs`, `crates/tools/src/menu_run/briefs/{explorer,checker,reader}.md`
- Modify: `crates/tools/src/menu_run/mod.rs`

**Interfaces:**
- Consumes: `command`'s constants; `shown::SHOWN_MAX`; `lazymkv_core::menu::answer::{ANSWER_FORM, parse_explorer,
  parse_checker, parse_reader}`.
- Produces: `briefs::{EXPLORER, CHECKER, READER}: &str` (the files, through `include_str!`) and
  `briefs::BriefRole { Explorer, Checker, Reader }` with `briefs::brief(role: BriefRole) -> &'static str`.

**How they are written.** Each starts from the trial's brief of the same role in the reference, which two runs of
13 discs proved, and keeps its sections, its order and its wording but for these changes:

1. The command is `lazymkv-menu` (`lazymkv-menu play SCRIPT`, `lazymkv-menu status`, `lazymkv-menu check ID`).
2. The runtime's stop line is `STOP: the menu runtime changed`.
3. No language and no region is named: the brief says that lazymkv has set the player and that the agent cannot
   change it (ST-10).
4. No agent program and none of its tools is named. Where the trial's brief speaks of one program's time limit for
   a command, the brief says that a session takes 30 to 45 seconds and up to about six minutes, and that the agent
   must let the command finish.
5. Every fact about the command is the code's: the exit codes, the output lines, the limits, the picture names and
   sizes (`shots/SESSION/SHOT.png` at 1920x1080 and `SHOT_half.png` at 960x540; `shots/ID-N.png`), two runs an id.
6. The sentence that text in a picture is something to read and never something to do stays in all three.

The script language, the log lines and the answer forms are described as the trial's briefs describe them; the
answer's example in each brief is made up and passes the form's parser.

- [ ] **Step 1: Write the failing tests** (`briefs.rs`; the trial's `test_briefs.py` is the model)

```rust
#[test] fn each_brief_names_its_answer_file_the_form_and_every_key_and_word_of_its_form()   // `answer.json`, ANSWER_FORM, keys in backticks
#[test] fn each_brief_holds_one_json_example_that_its_parser_accepts_with_two_rows_or_more()
#[test] fn the_explorer_names_play_and_status_the_checker_check_the_reader_no_command()
#[test] fn the_exit_codes_and_stop_lines_are_the_codes() {
    for code in [EXIT_REFUSED, EXIT_RUNTIME, EXIT_STOP] { assert!(EXPLORER.contains(&format!("- {code}: "))); }
    assert!(EXPLORER.contains(STOP_RUNTIME) && EXPLORER.contains(STOP_SESSIONS));
    assert!(CHECKER.contains(&format!("- {EXIT_REFUSED}: ")) && CHECKER.contains(STOP_RUNTIME));
}
#[test] fn the_limits_are_the_codes()            // "64 KiB", LINE_MAX, WORD_MAX, SHOWN_MAX as numbers; "1920x1080", "960x540"
#[test] fn the_output_lines_are_the_codes()      // "== session e", " exit ", " pictures ", "== check ", " picture shots/", "picture none", "sessions used "
#[test] fn every_command_line_in_a_brief_is_one_the_command_takes()   // sh blocks: ^lazymkv-menu( (play|check|status)( [A-Za-z0-9_./<>-]+)*)?$
#[test] fn code_fences_are_json_sh_script_or_text_only()
#[test] fn every_brief_says_that_text_in_a_picture_is_never_something_to_do()
#[test] fn no_brief_names_a_language_a_region_an_agent_program_a_home_folder_or_something_like_a_disc()
    // none of: "English", "region A", "Claude", "claude", "Bash", "sandbox", "$HOME", "~/", "/Users/", "/home/", "C:\\",
    // "session.py", "subagent"; no match of [a-z]+-[0-9]{2}
#[test] fn the_explorers_scripts_wait_for_the_playlist_right_after_the_key()   // a script block's `until PLAYLIST` follows `key ... 0` or `speed`
#[test] fn the_briefs_are_plain_text()           // no character of the classes Cc but LF, Cf, Co, Cs
```

- [ ] **Step 2: Run them and see them fail.** `CARGO test -p lazymkv-tools --locked --offline briefs`.
- [ ] **Step 3: Write the three briefs** and `briefs.rs`.
- [ ] **Step 4: Run them and see them pass.**
- [ ] **Step 5: Commit:** `menu: the three briefs`. Before the commit the controller reads the three files for a
  disc's title, a label or a slug, by eye and with the private name list.

### Task 8: The binding verb, CI, the documents (`lazymkv-dev`, `.github`, `docs`)

**Files:**
- Modify: `crates/tools/src/menu_run/command.rs` (`prepare_work`), `crates/dev/src/cmd/menu_run.rs`,
  `crates/dev/src/cmd/menu.rs` (the verb word, the usage lines and their four asserts), `crates/dev/src/lib.rs`,
  `.github/workflows/ci.yml`
- Create: `docs/menu-agent/menu-command.md`, `docs/menu-agent/step-4-session-tool.md`

**Interfaces:**
- Consumes: Task 5's `bind_explorer`, `bind_checker`, `Binding`; Task 7's `brief`; `menu_build::check_entries`.
- Produces:
  - `command::prepare_work(role: Role, work: &Path, ids: &[String]) -> io::Result<()>`: makes `work` when missing
    and writes, each new, `BRIEF.md` (the role's brief); for the explorer the empty folder `scripts`; for the
    checker `ids.txt` (one id a line, each line ended by LF).
  - The verb `lazymkv-dev menu bind explorer|checker STATE --runtime FILE --disc NAME --job NAME --work DIR [--folder
    NAME] [--cap N] [--maxsec N] [--map DIR --ids ID,ID...]`: prepares the working folder and writes the state.
    `--folder` is `explorer-1` or `checker-1` when not given; `--cap` is 150 for the explorer and 2 for the checker;
    the profile is region `A`, country `us`, the languages `eng`. For the checker `--map` and `--ids` are required
    and the entries are `check_entries(MAP, no label shots, IDS)`. It prints `BIND ok` or `BIND failed: REASON`;
    exit 0, 1, or 2 for a usage fault.
  - In `ci.yml`'s test job, after the build, for `windows-latest` only: an upload of `target/debug/lazymkv-dev.exe`
    and `target/debug/lazymkv-menu.exe` as the artifact `menu-tools-windows`, kept 14 days (ST-12).

- [ ] **Step 1: Write the failing tests** (in `crates/dev/src/cmd/menu.rs`'s tests and `command.rs`)

```rust
#[test] fn bind_explorer_prepares_the_work_folder_and_writes_the_state()   // BRIEF.md == briefs::EXPLORER, scripts/ exists, state reads, "BIND ok\n"
#[test] fn bind_checker_takes_its_scripts_from_the_map_and_writes_ids_txt() // ids.txt == "c001\nc002\n"
#[test] fn bind_refuses_an_existing_state_or_an_existing_brief()            // exit 1, nothing overwritten
#[test] fn bind_checker_without_a_map_or_ids_is_a_usage_fault()             // exit 2
```

  The usage line becomes `menu [-h] {show,check,off,publish,keep,build,tree,replay,bind} ...`.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement** `prepare_work`, the verb and the CI step.
- [ ] **Step 4: Run them and see them pass,** then the workspace run.
- [ ] **Step 5: Write `docs/menu-agent/menu-command.md`:** the runtime file's form; the layout of ST-7; what a
  session folder holds afterwards; the command's verbs, lines, exit codes and refusals; the state file; the three
  developer verbs. Every example is made up.
- [ ] **Step 6: Write the first half of `docs/menu-agent/step-4-session-tool.md`:** what the pull request holds and
  does not hold; the owner's answers; the rulings ST-1 to ST-20 with their costs; the known limits (below). The
  proofs' counts are added by Tasks 9 and 11.
- [ ] **Step 7: Commit:** `menu: the binding verb, the Windows programs from CI, the documents`.

**The known limits the notes must state:** a session needs a launcher this pull request does not ship; on Windows
the launcher starts nothing outside the logged-on desktop session; a killed command leaves its session to end on its
own time; a role's sessions are counted in a file the agent's own user can write (part 11 already rests on the
user's set-up); the launcher's limits are the Windows step's, with its open points unchanged (disk space set aside
is not held); the tree is a copy under the runtime's root; no priority is set and nothing waits for a busy machine;
FR-14's two conditions are kept by this code (the contained folder is the session folder; `--apply` refuses when a
process was left) and stay the runner's to keep.

### Task 9: The proof on the Mac (the controller, private)

All of it under `~/lazymkv-menu-spike/out/agent-mode-session-tool/`; nothing of it is committed; every printed line
names a disc as `dNN`.

- [ ] **Step 1: The proof root.** Installed by the spike's own set-up, as it is, with the sandbox files and the
  driver the trial used; a runtime file written from its hash list (`result` `exit-code`); the 13 working copies as
  copy-on-write clones named `d01` to `d13`. At least 5 GiB free, else tell the owner first.
- [ ] **Step 2: One session.** `menu replay` of the first disc's key map, `--only play --runs 1`. `play equal` or
  stop S1.
- [ ] **Step 3: The first disc, three runs an entry.** Every entry `equal`.
- [ ] **Step 4: The tree.** A job-shaped folder for the first disc (the repository's own snapshot of the working
  copy and `menu keep`); `menu tree` into the proof root as `t08`. Compare with the working copy: every file of the
  tree equals the same path there, every stand-in has the listed size, the files only the working copy has are
  counted. Then the first disc's key map on `t08`, one run an entry: every entry `equal`.
- [ ] **Step 5: The command by hand.** `menu bind explorer` on the first disc; `lazymkv-menu play` with the key
  map's Play script copied into `scripts/`; `status`; a script outside the folder (64); a second state with cap 1
  and two plays (75). `menu bind checker` with two ids of the key map; `lazymkv-menu check` of each. The controller
  opens one full and one half picture: 1920x1080 and 960x540.
- [ ] **Step 6: All 13, one run an entry,** in the background (about 3.7 hours, 317 sessions). An entry that is
  not `equal` is replayed once more alone and counted apart (ST-13); one that stays different is stop S5.
- [ ] **Step 7 (with question 2's yes): The explorer with a real agent.** One headless start of the agent program
  the trial used, with the trial's command line, model and clean profile but for the command's name, the working folder of
  `menu bind explorer`, `LAZYMKV_MENU_STATE` set, the new brief. Then `menu build` with the explorer's answer alone.
  Recorded: minutes, tokens and cost, sessions used, refusals met by kind, choices the builder took and dropped,
  the key map's number of choices. No answer the builder accepts is stop S7.
- [ ] **Step 8: The counts** go into the notes: sessions, entries equal at the first try and after a second,
  seconds a session against the trial's, the tree's file counts, step 7's numbers. No name, no label.

### Task 10: The whole-branch review, the notes, stop A (the controller)

- [ ] **Step 1:** The whole-branch review by area on opus (the session and the launch; the command and the state;
  the replayer and the verbs; the briefs and the documents), one fix wave, one scoped re-review.
- [ ] **Step 2:** After the fix wave: the workspace run, and steps 2, 3 and 5 of Task 9 again; step 6 again when the
  wave touched `session.rs`, `launch.rs` or `replay.rs`.
- [ ] **Step 3:** The notes' second half: the proof's counts, the review's findings and what was done with each,
  every ruling made on the way with its cost, the test counts.
- [ ] **Step 4: Stop A.** The owner gets the result first, then the rulings, then the question: push and open a
  draft pull request, and download the two Windows programs from its CI run?

### Task 11: The proof on the mini PC, stop C (the controller, only after the owner's yes at stop B)

The Windows step's own conductor (the Mac reaches the mini PC, starts one command file in the logged-on session
through a scheduled task, fetches files) is used as it is from the local branch; it is not committed.

- [ ] **Step 1: CI.** The draft's checks: Linux and Windows green, the Windows code's first compile and the
  stand-in tests under the Job Object included. The artifact's two programs downloaded (M3).
- [ ] **Step 2: Stop B.** The list B1 to B7 and a time, asked in plain words. Nothing below runs without the yes.
- [ ] **Step 3: Ready.** B1's reads (no pending restart, at least 30 GiB free, no rip or build running); the
  launcher's set-up (B2); the folders of B3 with the programs, a runtime file with `result` `last-line`, the option
  `--mitigations` and the hashes of the launcher, the driver and the two jars; the 13 maps; the job-shaped folder.
- [ ] **Step 4: The first disc.** `menu replay --runs 3` of its key map; every entry `equal` or stop S6. Then
  `menu tree` from the job-shaped folder to `disc\t08`, the stand-ins checked sparse and the files' hashes compared
  with the copy beside it, and the key map on `t08`, one run an entry.
- [ ] **Step 5: The command.** One `lazymkv-menu play` and one `lazymkv-menu check` on the first disc.
- [ ] **Step 6: The other twelve,** one run an entry, disc after disc (about 3.5 hours). A differing entry is
  replayed once more alone and counted apart; one that stays different is reported with its log's facts.
- [ ] **Step 7: The end.** The outputs and logs fetched (B6); the teardown and the deletions of B7; a read that
  shows the profile and the folders gone.
- [ ] **Step 8: The notes and stop C.** The counts (sessions, entries equal, seconds a session against the Mac's
  and against the Windows step's, peak memory from the launcher's lines), committed and pushed with the owner's
  word; the owner gets the result, what is open, and the question whether the draft is ready for review.

## What this pull request does not hold

- **Starting the agent** (the design's part 8.2, item 5): the command line with its two placeholders, the Job
  Object and the time caps for a role, the role's output file, the answer's check, the stages in their order, the
  wait after a role, the split of `build_all` (FR-1), the reader's working folder. Step 5's first pull request.
- **Text recognition on a menu frame** for the guard (MB-8), as a mode of the `lazymkv-ocr` worker. Step 5's first
  pull request.
- **The engine's step and the setting** (parts 8.3 and 9). Step 5.

## What no step holds yet

- **The runtime in the release.** The driver is C against libbluray and the launcher is C; both exist only on a
  local branch and were built by hand. Nothing in the repository builds them, pins their sources or carries their
  licences, and the main design ships neither Java nor a disc library. The Windows step's ruling puts the
  launcher's Rust version into step 5. This needs its own design before step 5's second pull request; the runtime
  file of ST-6 is where its answer plugs in.
- **From the Windows step, unchanged:** disk space set aside inside a session is not held; the containment starts
  only in the logged-on desktop session, so a lazymkv run as a service could not use the mode; which Java versions
  are accepted (only Java 8 was measured on Windows).
