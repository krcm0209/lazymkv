# Menu Runtime Step 5: Acceptance from the Package — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A job on the Windows machine makes a menu map with nothing but the release package and the agent command, and
the records that a release asks for say that the package's launcher and menu runtime were proven there.

**Architecture:** One package is built by CI from `main`'s tree and checked by hash. On the Windows machine it is
extracted under Program Files, as the README says. First its launcher and driver go through the owed proof: both
tables, one try of an administrator's command and the first disc's replays. Then the engine is started from that tree
for one disc with the stand-in agent and one paid run. The engine that stands on that machine today is stopped and
left as it is until the package has passed, so the way back is short at every point.

**Tech Stack:** GitHub Actions artifacts; Windows PowerShell 5.1 and one-off scheduled tasks on the Windows machine,
over a raised connection; Python scripts on the development machine that send, check and fetch; bash and jq for the
digests and the gate. No Rust is written and none is compiled. No file of the product's code changes.

**Spec:** `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"), part 15, step 5, with
RR-5, RD-27 and RD-28. The hand-over: `docs/menu-agent/runtime-step-4-release.md`, "What step 5 takes from this one".
How the earlier proofs ran: `docs/menu-agent/runtime-step-2-launcher.md` and `docs/menu-agent/runtime-step-3-engine.md`.

**Before anything:** step 4's pull request (krcm0209/lazymkv#100) is merged into `main`. The merge is the owner's. This
plan was written against its head `302330bc`; Task 1 compares.

## Six questions for the owner

**Answered on 2026-12-28:** the owner approved the plan with the recommended answer to all six, carried out by one
session.

The plan is written for the recommended answer of each. A push, a download, a start of a workflow, a paid run and
everything on the Windows machine are asked again by name at their own stops (Task 0).

1. **Does the launcher stay as it is?** One of step 4's tries found that a file which a disc's program leaves open to
   all restricted programs can be read by a later session. lazymkv rebuilds the session's folder after every launch, so
   nothing is left to read.
   - **Recommended: yes, it stays.** This must be settled first: any change to the launcher voids the proof that this
     step makes.
   - No means a change of the launcher, a new package, and this step after that.
2. **How is the engine started from Program Files?**
   - **Recommended: by a one-off task that the session makes and starts.** The README's folder, program and raised
     rights are the same; only the console window is hidden, so nobody can close it in the middle of a rip. The
     installed engine is stopped, its sign-in start is switched off for the time, and its files are not touched.
   - The other answer: the owner types the README's two lines in a raised PowerShell and leaves the window open.
3. **Which disc does the paid run take?**
   - **Recommended: d08, the disc of the stand-in run and of the earlier paid run.** The answer is known (6 of 6
     choices), so a difference points at the package. That run came to 1.14 USD by the agent program's own count,
     drawn from the plan's allowance and not billed.
   - Another disc with a key map would say more about agent mode and less about the package. Its count can be higher:
     other discs came to 2 to 4 USD in the trials.
4. **What if a disc's program can leave a folder that lazymkv cannot delete?** The tables answer this. Such a folder
   stops menu maps for that user until a person removes it; ripping goes on.
   - **Recommended: go on with this step, and teach lazymkv the other ways of deleting in a pull request of its own
     before release 0.1.** That change is outside the launcher, so the proof stays valid.
   - The other answer is to stop here and mend it first.
   - If such a folder cannot be removed without raised rights in any way, the table fails, and this step stops whatever
     the answer is.
5. **What stays on the Windows machine at the end?**
   - **Recommended: the proven package becomes the installed build, by the maintainer's script, and the tree under
     Program Files goes.** Agent mode is off again. The machine then holds no part laid in by hand.
   - The other answer is today's build again.
6. **How is it carried out?**
   - **Recommended: by one session itself, with a fresh reviewer for the scripts before they run and one for the whole
     branch at the end.** The tasks hang on one machine and on each other's results, so a fresh worker for each would
     mostly read itself in again.
   - The other answer is a fresh subagent for each task.

## What was read for this plan, and what it showed

- **The record commit moves no digest.** The launcher's digest does not read `packaging/tools.json`. The runtime's
  reads four blocks of it (`.menu_runtime.libbluray`, `.freetype`, `.runner`, `.apt`) and not `.built`.
- **Settings survive both ways.** `crates/core/src/settings.rs` is the same in the installed build (`e8659c5d`) and in
  step 4's head, so either engine reads what the other wrote. Two words are new and unknown to the
  installed build: `commentary` for a subtitle, in a review or a remembered show, and the note `title_left_out` in a
  job's record, which nothing writes with today's rules. `decide.json`'s words were not compared; Task 1 does it.
- **The package's tree under Program Files passes the engine's own check of who can write it** when its owner is
  Administrators, which files made with raised rights normally have. From memory; Task 4 reads it back.
- **The container can read everything under Program Files**, so for the time of this step a disc's program could read
  the engine's tree there. That is the README's own place and is listed in the design's known limits.
- **The six test builds, the probe and the table are not in a package.** They are in the artifact
  `menu-launch-windows-x64`. The merge into `main` starts that workflow by itself, since it changes its paths.
- **Open pull requests that could move the launcher's digest:** krcm0209/lazymkv#98 changes the root `Cargo.toml` and
  the lock, and neither the lines nor the entries that the digest reads. Task 1 and Task 7 compute it again anyway.

## This plan's rulings (MR5-R1 to MR5-R14)

The owner approved the plan as a whole on 2026-12-28; the questions named the six points above and not each ruling.

- **MR5-R1 (the package).** A Release run started by hand on `main`, not the pull request's last package. Why: the
  package then names a commit of `main`, and it becomes the installed build. Cost: one more CI run.
- **MR5-R2 (one tree for everything).** The package, the proof's programs and the tools of CI all come from runs of the
  same `main` commit. When `main` has moved in between, a run counts if both digests and the files it is taken for are
  unchanged between the two commits. Cost: a check by hand in Task 2.
- **MR5-R3 (one place for the proof).** Both tables run once in each station mode, with the programs under Program
  Files only. This departs from RD-27, which names two folders. RR-5 asks for the tables and the first disc after a
  change of the launcher; the other folder was proven in step 2 and the change since then is not about folders. Cost:
  a fault that shows only outside Program Files is met later, at the install of Task 8.
- **MR5-R4 (the held station runs too).** `--station held` is the state of a desktop with a browser open. Cost: about
  six minutes.
- **MR5-R5 (Temurin 8 is the Java of the proof).** It is what the lookup takes on that machine and what the README
  recommends. Cost: Oracle's Java 8 is not run again; it passed with the same driver in step 3.
- **MR5-R6 (the proof's own work folder).** The tables and the try use a folder of their own in the user's local data,
  made by the user, who has every right on it. Never the engine's `menu-work`. Cost: one more folder to remove.
- **MR5-R7 (what the proof made goes before the engine starts).** The container's profile, `menu-work` and the lock
  file are removed with the package's own `lazymkvctl menu-remove`, so that the engine's first job makes them itself.
  Cost: a removal inside the proof's stop, named in its question.
- **MR5-R8 (the record comes before the engine).** Both `verified` blocks are committed as soon as the proof has
  passed, in one commit that holds nothing else. `date` is the Windows machine's date of the last of the two parts. Why:
  what RR-5 asks for is then complete, and a failure of the engine's part says nothing about the launcher. Cost: none.
- **MR5-R9 (the installed engine rests).** It is stopped and its task disabled, not removed. Why: a restart of Windows
  in the middle would else start the old engine with agent mode on. Cost: after such a restart no engine runs until
  the session or the owner starts one.
- **MR5-R10 (no review is answered while the package's engine is on trial).** The jobs of this step wait, and nothing
  is remembered from them. Why: the word the installed build does not know. Cost: they wait for the owner until Task 8.
- **MR5-R11 (the paid run is judged on the package).** It passes when the map is made, every session ended with
  `cause=exit`, and nothing of the run is left. What the agent read right or wrong is counted against the key map and
  reported, and is no reason to fail the package. Cost: a poor map can pass this step, and the notes must say so.
- **MR5-R12 (the documents wait).** No document says that the package works before Task 6 has passed. They name what
  was shown and keep "no release has been published".
- **MR5-R13 (one pull request).** The plan, the record, the notes and the documents, the record as its own commit.
  Cost: a squash merge makes one commit of them; the digests are therefore checked on the merged tree too.
- **MR5-R14 (scripts stay out of the repository).** They are adapted from step 3's or written anew, lie in the
  maintainer's private ledger, and hold that machine's paths. Cost: the notes must say in words what they did.

## Global Constraints

- **A yes is for one stop.** Each question names its files, folders, sizes and what cannot be undone. A yes for one
  stop never covers the next.
- **Fetch before delete.** Every log, table, picture and job folder is fetched and equal by size and SHA-256 on both
  ends before a folder that held it is deleted. The deleting script checks that itself and refuses otherwise.
- **Nothing private in the repository:** no disc title, job ID, host, user name or path of a user. It says "the Windows
  machine" and `d01` to `d13`, and "the agent program". Raw self-test and status output is never printed.
- **One package.** Every file that is run on the Windows machine is compared with the hash of Task 2 before it runs.
- **Not raised:** the tables, the replays and `menu-remove` run with the user's ordinary rights in the signed-in
  session, started by a one-off task. Only the engine, the extraction and the try of an administrator's command are
  raised.
- **Before every step that changes something there:** no job is going, the drive is empty unless the step is the
  disc's, no restart of Windows is pending, and the last look is newer than ten minutes. During a rip the drive is
  never asked anything.
- **A long run guards itself on that machine:** a time limit, a stop when a job begins, and an end of its own programs
  only.
- **The notification server that runs beside the engine is not touched.** Its session gets one line before each disc
  and before each change of the engine.
- **Only the agent command is set** (`menu_agent_command`). `menu_agent_env` stays empty, and `tool_paths.menu_runtime`
  and `tool_paths.java` stay unset.
- **Both film libraries are the test library.** The look judges the two roots and says `test`, `other` or `unset`.
- **Commits** are signed through the global configuration, and neither commits nor the pull request's text hold a line
  that credits an agent.

## Review Focus

1. **The extracted files belong to the user and not to Administrators.** The engine then refuses its own tools. A
   person expects the README's way to work: Task 4, Step 3.
2. **Windows restarts in the middle of a disc's run.** The old engine must not take the job up with agent mode on:
   Task 5, Step 3, and "The way back".
3. **A folder that a disc's program made cannot be deleted.** The person must have a command that works: Task 4, Step 6.
4. **The agent program is signed out or its plan's allowance is used up on the day.** The job should go on without a
   map and say so, and the one try is spent: Task 6, Step 5 looks first.
5. **`main` moves between the proof and the merge** and changes an input. The record would then name a digest that is no
   longer `main`'s: Task 7, Step 5.

## Files

| File | What happens |
|---|---|
| `packaging/tools.json` | the two `verified` blocks (Task 4) |
| `docs/menu-agent/runtime-step-5-acceptance.md` | new: the notes of this step (begun in Task 2, written on in 4, 5, 6 and 8) |
| `README.md`, `CONTRIBUTING.md`, `docs/menu-agent/agent-harness.md`, `docs/menu-agent/step-5-engine-step.md`, the three designs and two notes named in Task 7 | what is true after a package has made a map |
| `.superpowers/sdd/2026-12-28-menu-runtime-step-5/` (ignored by git) | the ledger, the scripts, everything fetched |

On the Windows machine:

| Folder | What it is |
|---|---|
| `C:\Program Files\lazymkv\lazymkv-0.0.0\` | the package, extracted ("the tree") |
| `C:\Program Files\lazymkv-proof\` | the proof's programs: `lazymkv-menu-table.exe`, `lazymkv-menu-probe.exe`, `menu-jvmhost.exe`, `java\menu-jprobe.jar`, `test-builds\` (six programs), `lazymkv-dev.exe` |
| `C:\lazymkv-proof6\` | closed to the user's writes: the stand-in agent alone in `agent\`, its plans, the settings files, the saved settings and records, the scripts, what waits to be fetched |
| `%LOCALAPPDATA%\lazymkv-proof6\` | the user's: the tables' work folder `work\`, their results `out\`, the values file |

---

### Task 0: The stops (the owner's)

| Stop | What the yes is for | Asked in |
|---|---|---|
| S0 | this plan and its six answers | now |
| S1 | starting the Release workflow on `main`, and downloading four artifacts to the development machine | Task 2 |
| S2 | the read-only look at the Windows machine | Task 3 |
| S3 | the staging (four folders, and `menu-work` for the replays), the owed proof, and the removal of what the proof itself made (MR5-R7) | Task 4 |
| S4 | only if a folder row does not say `x=plain`, and only if question 4 was answered "stop" | Task 4 |
| S5 | the engine from the tree, agent mode on with the stand-in agent, d08 in the drive | Task 5 |
| S6 | **the paid run**, with its disc and the expected count, and the disc once more | Task 6 |
| S7 | the push of the branch and a draft pull request | Task 7 |
| S8 | the package as the installed build; then, one by one, each deletion and what happens to the two jobs | Task 8 |
| S9 | the pull request's final text, marking it ready; the merge is a word of its own | Task 9 |

### Task 1: What moved since this plan

**Produces:** `MAIN`, the commit of `main` that this step accepts, and the two digests `LAUNCH` and `RUNTIME`.

- [ ] **Step 1:** Fetch. `gh pr view 100 -R krcm0209/lazymkv --json state,mergeCommit` says `MERGED`. If not, stop
  here. Merge `origin/main` into this branch.
- [ ] **Step 2:** `git diff 302330bc origin/main --stat -- packaging crates/menu-launch crates/menu-proof scripts
  docs/menu-agent README.md crates/core/src/settings.rs`. Read each difference and correct this plan where it is no
  longer true.
- [ ] **Step 3:** Run both digest scripts on the clean checkout.
  Expected: `packaging/menu-launch/inputs-digest.sh` prints
  `1ed27920dcd7efb88c706d10d50a6ded85a1957a24c36cb7a82e03edf8bb337d`, `packaging/menu-runtime/inputs-digest.sh` prints
  `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131`. Another value is taken as the new one only when
  the commit that moved it is found and named in the notes.
- [ ] **Step 4:** Compare by reading what the installed build can read of the new one's files: `git diff e8659c5d
  origin/main -- crates/core/src crates/engine/src/store.rs`, `settings.rs`, `review.rs`, `review_doc.rs`,
  `remembered.rs`, `record.rs` and the decision's types first, for each word and field that is written to
  `state.json`, `decide.json`, the review or the remembered shows. Write the list of what `e8659c5d` cannot read into
  the ledger. It decides how Task 8's way back treats the jobs of this step.

### Task 2: The package and the proof's programs

**Produces:** `stage/package/lazymkv-0.0.0-windows-x64.zip` with its SHA-256 `ZIP`; `stage/proof/` with the files of
the table above; `manifest.json` with size and SHA-256 of every file to be sent.

- [ ] **Step 1: Stop S1.** The question names the Release workflow, a start of Menu launcher or a repeat of CI when
  `main` has no finished run of them, the four artifacts with their rough sizes (93, 28, 2 and 1 MB on 2026-12-28), and
  that nothing is published.
- [ ] **Step 2:** `gh workflow run release.yml -R krcm0209/lazymkv --ref main`. `MAIN` is that
  run's `headSha`. The Menu launcher run and the CI run were started by the merge; if there is no Menu launcher run,
  start `menu-launch.yml` the same way. A later push to `main` cancels a CI run that is still going, and CI has no start
  by hand: repeat the cancelled run with `gh run rerun`. Expected: Release and Menu launcher green; of CI the Windows
  job green; the commit of each is `MAIN`, or MR5-R2 holds.
- [ ] **Step 3:** For each run list the artifacts with `gh api
  repos/krcm0209/lazymkv/actions/runs/<run>/artifacts --jq '.artifacts[] | [.id, .name, .size_in_bytes, .digest,
  .expires_at]'`, then fetch these four as zip files (`…/actions/artifacts/<id>/zip`), each into its own empty folder:

  | Artifact | Run | Taken from it |
  |---|---|---|
  | `lazymkv-release-dry-run` | Release | the package's zip, `SHA256SUMS`, the notices |
  | `menu-launch-windows-x64` | Menu launcher | the table, the probe, the six test builds, `launcher-inputs-sha256.txt` |
  | `menu-runtime-windows-x64` | Release | `test\menu-jvmhost.exe`, `test\menu-jprobe.jar`, `inputs-sha256.txt` |
  | `menu-tools-windows` | CI | `lazymkv-dev.exe`, `fake-agent.exe` |

  Expected: `shasum -a 256` of each zip equals the artifact's `digest`; every `SHA256SUMS` inside checks.
- [ ] **Step 4:** Check the package without running it. Expected: 31 files under `lazymkv-0.0.0\` (6, 3, 4 and 18 in
  the four folders); `runtime.json` names the three hashes of `menu_runtime.built.files` in `packaging/tools.json` and
  the three files have them; both input digest files say `LAUNCH` and `RUNTIME`. The launcher's own hash is noted: its
  bytes differ in every build, so the notes must say which file was proven.
- [ ] **Step 5: The way back's files.** Copy from step 3's private ledger (the staging folder of its second proof)
  into this one: the zip of `e8659c5d`, that commit's `engine-task.ps1`, the launcher and the four files of
  `menu-runtime\`. Expected: the script equals `git show e8659c5d:scripts/engine-task.ps1`, and the others have the
  hashes in that ledger's manifest. Without all seven, S8 is not asked.
- [ ] **Step 6:** Keep the four zips and their digests in the ledger, since CI deletes them after 14 days. Begin the
  notes with "The package" (commit, run numbers, hashes) and commit them.

### Task 3: The scripts, their review, and the look

**Produces:** the scripts of the later tasks, each with `--read` (looks only), `--write` (writes on the development
machine only) and `--change S<n>` (refuses another stop's name).

- [ ] **Step 1: What must be written anew.** Step 2's ledger was not found on the development machine (2026-12-28), and
  with it the table's starter, its idle check and the values file. The starter is written after the pattern of step 3's
  guarded replay, with the arguments of Task 4, Step 4. The values file is written from
  `crates/menu-proof/src/table.rs` (`FILE_NAMES`, `outside_port`, `desktop`): the installed engine's folder, MakeMKV's
  folder, a machine and an open port of the home network, the machine's name. It holds private values and stays out of
  the repository. The role commands and the profile file of the paid run are looked for in the maintainer's private
  folder of the engine step, with a script that prints no name of a disc; if they are gone, they are written anew from
  `docs/menu-agent/step-5-engine-step.md`, and Task 6 then needs the small paid starts of that run again, each a yes.
- [ ] **Step 2:** Adapt the earlier ones. From step 3's `windows-proof-3` the staging, the guarded replay, the fetch
  and the teardown; from `windows-proof-2` the settings, the self-tests, the disc's follower, the fetch and the
  comparison. What is new: the extraction under Program Files, the engine's one-off task, disabling and enabling the
  installed engine's task, and the try of Task 4, Step 6.
- [ ] **Step 3:** Run every script in its dry mode, and every PowerShell text through the parser (`ps/parse.ps1`, on the
  Windows machine only after S2). Expected: no error, and no private value in any printed line.
- [ ] **Step 4:** One fresh reviewer (Opus) reads the scripts and the values file against this plan, for: a deletion
  without its check, a stop's name that lets another stop's step run, a raised start of something that must not be
  raised, and an end of a program that is not ours. Its findings are mended before S3.
- [ ] **Step 5: Stop S2**, then the look. It reads and says in words:

  | It reads | It must say |
  |---|---|
  | the engine, its task with its arguments, its build | runs, `e8659c5d`; mode off; no job going; whether the task has `--data`, which the one-off task and Task 8's script then get too |
  | the settings | equal to the copy that is saved with them; the three keys of the Global Constraints empty; no `tool_paths` entry that leads into the installed tree |
  | the two library roots | `test` and `test` |
  | both Java 8 | the lookup takes Temurin 8 (1.8.0_514) |
  | leftovers | no `C:\Program Files\lazymkv`, no folder of this step, no profile `lazymkv.menu`, no `menu-work`, no one-off task |
  | the disk, a pending restart | at least 5 GiB free on the system drive; none pending |
  | d08's last job, privately | its state, and so whether `rip-again` is needed |

  A line that differs is told to the owner before S3 is asked.

### Task 4: The owed proof

**Consumes:** Task 2's stage. **Produces:** the two `verified` blocks; the words of the two folder rows; the command
that deletes such a folder.

- [ ] **Step 1: Stop S3.** The question names the four folders of the table above and
  the engine's own `menu-work`, their sizes, about 20 minutes of runs, that a table may
  leave a folder that only raised rights remove, and what is removed at the end of this task. The engine stays as it is
  and may take no disc meanwhile; the runs stop when one goes in.
- [ ] **Step 2:** Send the stage. Extract the package from a raised Windows PowerShell with `Expand-Archive
  -DestinationPath 'C:\Program Files\lazymkv'`, and nothing else done to it. Lay out the other folders. The user's
  folder is made by the user's own one-off task.
- [ ] **Step 3:** Read back. Expected: every file equal by hash on both ends; every item of the tree owned by
  Administrators; the user can write nothing in the tree and in the proof's programs. If the owner of the tree is
  another account, that is a finding about the README's step: note it, set the owner with `icacls /setowner`, and the
  README gets that command in Task 7.
- [ ] **Step 4: The tables.** The launcher's set-up for each work folder, not raised:
  `lazymkv-menu-launch.exe --setup --work <work n>`. Expected: `SBRUN setup ok`. Then four runs, not raised, each with
  a `--work` of its own below `work\`:

  ```text
  lazymkv-menu-table.exe containment --launcher <tree>\bin\lazymkv-menu-launch.exe --programs <proof> --work <work n>
      --java-home <Temurin 8> --test-builds <proof>\test-builds --values <values> --out <out n> --require-all
  lazymkv-menu-table.exe java --launcher <tree>\bin\lazymkv-menu-launch.exe --programs <proof> --work <work n>
      --java-home <Temurin 8> --values <values> --out <out n> --require-all
  ```

  and the same two with `--station held`. The values file is Task 3's; its `engine_dir` names the
  installed tree and not the one under Program Files, which every container can read.

  | Run | Passes when |
  |---|---|
  | containment, both | exit 0; `fail=0 skip=0 rows=132 elevated=0`; `nocontrol=0`, or only the rows `clip` and `net.smb_pipe`, which the table allows and the notes then name. By step 2's counts and the new rows about 119 pass and 13 report |
  | Java, both | exit 0; `fail=0 nocontrol=0 skip=0 rows=21 elevated=0`; 18 pass, 3 report |
  | the two folder rows, in all their lines | `revoke=failed`, and the word `x=`, which is noted |
  | the other five new rows | noted beside the hosted runner's answers. `leave.packages` readable is expected (question 1); a new answer of `leave.object`, `leave.nolist` or `load.own_image` goes to the owner before the replays |

  `NOCONTROL` in a folder row means that the list did not hold the launcher up: look at that machine's rights first
  (MR4-E7). A `fail` ends the task: fetch, tell the owner, record nothing.
- [ ] **Step 5: The first disc's replays.** The user's one-off task makes `%LOCALAPPDATA%\lazymkv\menu-work` and lays
  d08's kept files as a disc tree into `menu-work\disc\<id>`, since the replay refuses a work folder that is not there;
  the map with its stored scripts lies in `C:\lazymkv-proof6\map`. Not raised:

  ```text
  lazymkv-dev.exe menu replay <map> --runtime <tree>\menu-runtime\runtime.json --disc <id> --job <name> --runs 1
      --launcher <tree>\bin\lazymkv-menu-launch.exe --menu-work <the user's menu-work> --java-home <Temurin 8>
  ```

  Expected: `REPLAY ok entries=7 equal=7`, and `cause=exit rc=0` for every session. About four minutes.
- [ ] **Step 6: The try of MR4-E5.** For each of the kinds `deny` and `ownerless`: start the launcher once by hand, not
  raised, with the probe's `make <session>\own <kind>`, as the folder rows do and with their limits
  (`crates/menu-proof/src/rows.rs`, `own.deny_folder`). Read that the folder is there and that the launcher's line says
  `revoke=failed`. Then, in a raised Command Prompt, the first of these that removes the session's folder:
  1. `rmdir /s /q "<folder>"`, what `agent-harness.md` says today;
  2. `takeown /f "<folder>" /r /d y`, then `icacls "<folder>" /reset /t /c`, then 1;
  3. an empty folder mirrored over it with `robocopy <empty> "<folder>" /mir /b`, then 1.

  2 and 3 are from memory and may fail. `/d y` is the English letter and differs on a Windows in another language. What
  each one printed is kept. When none works, the probe, run raised from the try's work folder as its working
  folder, takes the inner folder away with `clear <session>\own` (its fourth way), then the session's folder goes the
  ordinary way, and the document says that no command of Windows' own was found.
- [ ] **Step 7: Fetch,** then judge again on the development machine. Fetched: each run's `raw.txt`, `table.txt`,
  `image.png`, the starts' output, the replays' sessions, the try's output. Expected: equal on both ends, and none of
  the values file's private values in the tables' files. The counts are read from the fetched files, not from the
  screen.
- [ ] **Step 8: Remove what the proof made** (inside S3's yes): the tree's own `lazymkvctl.exe menu-remove`, not raised.
  Expected: exit 0 and its two lines; the profile, `menu-work` and the lock file read back as gone. The proof's own
  folders stay until S8.
- [ ] **Step 9: The record,** when Steps 4 and 5 passed. In `packaging/tools.json`, with the hashes read on the Windows
  machine from the tree:

  ```json
  "menu_launch": { "verified": { "date": "YYYY-MM-DD", "inputs_sha256": "<LAUNCH>" } }
  ```

  and in `menu_runtime.built`:

  ```json
  "verified": {
    "date": "YYYY-MM-DD",
    "inputs_sha256": "<RUNTIME>",
    "files": {
      "menu-drive.exe": "550709f73b2d667bdecb1c7a289b59874f05ba9c38ceefcfab57202e7bf3ad47",
      "java/libbluray-j2se-1.5.0.jar": "2d1d7246d9701044036d7bc8a053282b6849f73c476572df3ba50922feb18b9c",
      "java/libbluray-awt-j2se-1.5.0.jar": "1846b443f04ac9afe75dbc4ec2ce0a95b3394fe973db58ceb6e2d0da4f3bd53f"
    }
  }
  ```

  The date is a real day: the gate does not refuse an impossible one.
- [ ] **Step 10:** `bash packaging/release/gate.sh status`.
  Expected: `ffmpeg: verified`, `menu-runtime: verified`, `menu-launch: verified`. Both digest scripts print the same
  values as in Task 1. `bash packaging/release/gate-selftest.sh` passes. `gate.sh publish refs/tags/v0.0.0 0.0.0` still
  refuses. Commit `packaging/tools.json` alone: "packaging: the launcher and the menu runtime are verified on the
  Windows machine".
- [ ] **Step 11:** Write "The owed proof" into the notes: counts, seconds, the proven launcher's hash, the seven rows'
  answers, the try. Commit. If a folder row did not say `x=plain`: with the recommended answer to question 4, note it
  as the next pull request and go on; else stop S4.

### Task 5: The engine from the package, and one disc with the stand-in agent

- [ ] **Step 1: Stop S5.** The question names: the installed engine stopped and its sign-in start switched off, about
  1 hour 40 minutes for the disc, that a restart of Windows meanwhile leaves no engine running, and the way back.
- [ ] **Step 2: Save.** The settings, `drives.json`, the remembered shows, the sessions and every job's `state.json` are
  copied into `C:\lazymkv-proof6\saved` and compared by hash. Task 3's look is made again.
- [ ] **Step 3: The change of engines.** `lazymkvctl stop` from the installed tree, never `--force`; its process is
  gone; `Disable-ScheduledTask lazymkv-engine`. Then a one-off task `lazymkv-package-engine`: the signed-in user,
  interactive, highest rights, no trigger, no time limit, action `<tree>\bin\lazymkv-engine.exe --no-window` with
  `<tree>\bin` as its working folder. Expected: the tree's `lazymkvctl` reaches the engine; the engine's process runs
  from the tree; every job's record is unchanged. A task without a trigger does not start again after a restart, and
  the installed one is disabled, so no engine takes a job up by itself.
- [ ] **Step 4: The self-test, mode off.** Expected: 16 rows pass; the four of the menu begin with `agent mode is off; `
  and name the tree's runtime and launcher and Temurin 8.
- [ ] **Step 5: The mode on,** with `menu_agent_command` naming the stand-in agent for the three roles. Expected:
  exactly one key differs from the saved settings. Self-test: `menu_access` alone fails, with `missing`. Stop and start
  the package's engine. Self-test: all 16 pass, and the one entry of the container stands on the tree's `menu-runtime`.
- [ ] **Step 6: The disc.** One line to the notification server's session. `rip-again` on d08's last job if the look
  said so. The owner puts d08 in. **As soon as the new job's folder holds its own `settings.json` with the command,
  the mode is switched off:** a job keeps the settings it began with, so d08's goes on with the agent and a later
  disc's does not. Expected: no key of the engine's settings differs from the saved ones. A follower then reads the
  job's state and its `menu` lines, and never the drive. A job of another disc that began in between is stopped with
  `lazymkvctl cancel <job>` before its rip ends, and the owner is told: the stand-in's answers are d08's, and in Task
  6 it would be a paid run that nobody approved.
- [ ] **Step 7: Fetch** the job folder, the run's folder below `%LOCALAPPDATA%\lazymkv\menu-agent`, the engine's log
  since the start and the self-tests. Expected: equal on both ends, and the mode still off.
- [ ] **Step 8: Judge the fetched files.** It passes when all of these hold:

  | Read | Passes when |
  |---|---|
  | `job.log` | `menu map: the agent run started (it can take up to 3 hours)` and one `menu map: made in N s` |
  | the end record and the mark | `ok` at `finish`; ended with a map |
  | the plan file | the launcher and the runtime of the tree under Program Files; Temurin's home; the user's own `menu-work` |
  | the job's own settings | the mode's command and nothing else about the menu: no runtime, no Java, no variable |
  | the sessions | each has its script, its log and the launcher's line with `cause=exit` |
  | the map | equal to step 3's map of d08 outside `made` and the job's name; `made` names libbluray 1.5.0, Temurin's version and the driver's hash |
  | `decide.json` | a title with the `menu` block, matched by the disc's ID |
  | what is left | the profile and `menu-work` were made by this run, and there is no program, disc tree, session, `kept`, `uncleaned.txt` or stop file |

  That the job is then held for `path_collision` is expected: the film lies in the test library already. It is left as
  it is (MR5-R10). If a line does not hold, S6 is not asked; the owner gets the finding and the way back.
- [ ] **Step 9:** Write "The engine from the package" into the notes and commit.

### Task 6: One paid run

- [ ] **Step 1: The set-up, without starting it.** The role commands and the profile file of the engine step's paid run
  (`docs/menu-agent/step-5-engine-step.md`, "A real agent program") are taken from the private ledger: the program by
  its full path, `{brief}` and `{work}` left as placeholders, the file rules for the current folder, the variables in
  the profile. The profile goes into `C:\lazymkv-proof6\agent-real\`, where the user can read and not write.
- [ ] **Step 2:** Read, on that machine, the agent program's version and that its sign-in is a plan's and valid, by the
  program's own status command, which starts no model. If the version is another than in that run, compare the switches
  with its help text. A changed switch is told to the owner before S6; a small paid start to try it is a yes of its own.
- [ ] **Step 3: Stop S6.** The question says in plain words: the agent program and the disc; about 1 hour 20 minutes;
  the expected count, about 1.14 USD by the program's own count for d08, drawn from the plan's allowance and not
  billed; that pictures and text of the disc's menus go to the program's maker; that a job has one try, so a failure
  is not repeated without a new yes.
- [ ] **Step 4:** As Task 5, Steps 5 and 6, with these commands: the mode on, the self-test (all 16 pass), one line to
  the notification server's session, `rip-again`, the disc, the mode off as soon as the job has its own settings.
- [ ] **Step 5:** Right before the disc goes in, read the sign-in once more (Step 2's command).
- [ ] **Step 6:** Fetch as Task 5, Step 7. The roles' own records are fetched too.
- [ ] **Step 7: Judge.** The rows of Task 5, Step 8, without the comparison with step 3's map and
  without the line that this run made the profile and `menu-work`: Task 5's run did. Beside them, reported and
  not judged (MR5-R11): the choices right, missing and wrong against the key map; seconds, turns, sessions and the
  count for each role; the audit of each role's record with the earlier run's rules (which tools, which folders, which
  calls refused).
- [ ] **Step 8:** Write "The paid run" into the notes and commit. The notes say that the count is the program's own and
  that the sign-in was a plan's.

### Task 7: The documents, the push

Only after Task 5 has passed; what speaks of an agent's own map only after Task 6.

- [ ] **Step 1:** Change these, each to what was shown and no more:

  | Where | What it says now | What it says then |
  |---|---|---|
  | the lazymkv design (`2026-10-04-lazymkv-design.md`), row "Menu runtime" | "Installed by hand for now: no release carries it …" | "Shipped", in the release zip beside `bin`, since step 4; accepted from a package on the date; no release is published yet |
  | `README.md`, the note under agent mode and "Once that part ships" | the part is not in the zip | the zip that a reader builds holds it; what is needed is Java 8, an agent program and the one setting |
  | `README.md`, "What works today", row "Agent mode" | "Built, not usable yet" | usable from the zip; proven on how many real discs |
  | `README.md`, the licence sentence | mkvmerge, FFmpeg and the models | also libbluray and FreeType, in the menu runtime |
  | `README.md`, the extraction step | | only when Task 4, Step 3 found something |
  | `CONTRIBUTING.md`, "Changing a pin" | "The menu runtime and the launcher have not" | all three have been checked |
  | `agent-harness.md`, point 4 | "no package has made a map yet" | a package has; no release is published |
  | `agent-harness.md`, "When `menu-remove` says that a folder must be deleted" | `rmdir`; the resisting list "was not tried" | the command that worked in Task 4, Step 6, and what did not |
  | `step-5-engine-step.md`, "What no step holds yet" | "The release's runtime" | the line goes, with a pointer to the notes |
  | the runtime design, part 15 step 5; `runtime-step-2-launcher.md`, "For step 4"; `runtime-step-4-release.md`, "What was not proven" and "What the four tries gave so far"; the phase 2 design, part 11.4 | open, or "no release has been published yet" where it means that nothing was run | one dated sentence each, with a pointer to the notes |

- [ ] **Step 2:** `grep -rn -i 'installed by hand\|not in the release zip\|no package has made\|once that part ships'
  README.md CONTRIBUTING.md docs/menu-agent docs/superpowers/specs`. Expected: only sentences about the past.
- [ ] **Step 3:** Search the whole diff for private words with the list in the ledger (titles, job IDs, hosts, user
  names). Expected: none. Commit the documents.
- [ ] **Step 4: Stop S7:** push the branch and open a draft pull request. CI must be green on Windows and Linux; a
  macOS job that gets no runner is not a test that failed.
- [ ] **Step 5:** Before every later merge of `main` and before S9: both digests on the merged tree equal the recorded
  ones, and `gate.sh status` says `verified` three times. If not, the record is void: name the commit that moved the
  input, and ask the owner whether the proof is run again now or before the release.

### Task 8: What stays on the Windows machine

- [ ] **Step 1: Fetched?** Every folder that S8 will name has its copy, equal by size and SHA-256. The lists are kept.
- [ ] **Step 2: Stop S8, the install.** The question says which build comes, that it holds the correction of the Windows
  folder's name (`8a8a56e4`, krcm0209/lazymkv#103) that the owner asked for with the next install, that the parts laid
  in by hand go, and the way back.
- [ ] **Step 3: The install.** The mode is off and no job is going. The way back's seven files lie in
  `C:\lazymkv-proof6\`, equal by hash. `lazymkvctl stop` from the tree; the one-off task `lazymkv-package-engine` stays
  for now; the installed engine's task enabled; then `MAIN`'s own `scripts/engine-task.ps1 -Zip <zip> -Sha256 <ZIP>
  -AcceptWritableBuild`. Expected: `ENGINE-TASK-DONE status=ok`; 31 files equal by hash in the installed tree; no
  launcher left in the run folder; every job's record unchanged; the settings equal to the saved ones; the self-test's
  16 rows pass. This is the script's first deploy of a package that holds the menu runtime, and it removes
  the old installed tree before it looks into the new one, so a refusal leaves no installed engine. Then the package's
  engine is started again from Program Files by its one-off task, the finding goes to the owner, and nothing is
  deleted. The one-off task is deleted when the self-test has passed.
- [ ] **Step 4: The deletions,** each a question of its own that says what is lost for good:
  1. the two jobs of this step: answered by the owner, discarded, or left. Before a way back to the old build they are
     discarded if Task 1, Step 4 says that it cannot read them;
  2. `lazymkvctl menu-remove`, not raised (the profile, `menu-work`, the lock file), and the two runs' folders;
  3. `C:\Program Files\lazymkv\` and `C:\Program Files\lazymkv-proof\`;
  4. `C:\lazymkv-proof6\`, with the saved settings and records, and the user's folder. The saved copy goes last.
- [ ] **Step 5:** Read back: the engine runs, build `MAIN`, mode off, no folder or task of this step left. Write "What
  stays" into the notes and commit.

### Task 9: The review and the pull request

- [ ] **Step 1:** One fresh reviewer (Opus) reads the branch: every number of the notes against the fetched files, every
  changed sentence of the documents against the notes, the record against the gate's own rules. Findings are checked
  before they are mended.
- [ ] **Step 2:** The notes list the rulings made on the way (MR5-E1 onwards) as not yet ruled on by the owner, and what
  was not shown: one machine, one or two discs, a tree extracted by a raised PowerShell and not by a person in the
  Explorer, a zip that came without the browser's mark, no other Java.
- [ ] **Step 3: Stop S9.** The final text and marking it ready. The merge is asked by itself.
- [ ] **Step 4:** After the merge, once: the digests and `gate.sh status` on `main`.

## The way back

| From | The way |
|---|---|
| Task 4 | nothing of the engine changed. Remove the folders after the fetch (S8's questions) |
| Tasks 5 and 6 | mode off; an unfinished job of this step is cancelled, since it keeps the mode in its own settings; `lazymkvctl stop` from the tree; delete the task `lazymkv-package-engine`; enable and start `lazymkv-engine`; the self-test names `e8659c5d`'s tree. Minutes |
| Tasks 5 and 6, when no engine answers (after a restart of Windows, or the package's engine does not start) | first start `lazymkv-package-engine` again; when it answers, the row above. When it does not: with no engine running, put the saved `settings.json` back, write the empty command into the `settings.json` of an unfinished job of this step too, then enable and start `lazymkv-engine`. That job then goes on without a map, or is cancelled on the owner's word |
| after Task 8's install | the zip of `e8659c5d` with **that commit's own** `engine-task.ps1`; then the launcher and `menu-runtime` laid in as in step 3. The files are Task 2, Step 5's |
| the settings and records | the saved copy of Task 5, Step 2, kept until the last deletion |

## What this step does not do

The sources and licence texts of the libraries inside `mkvmerge.exe`, and the workspace's version, which a release still
asks for (`gate.sh publish` refuses without them); a change of the launcher or of the runner; Java 11 or 17; more discs
for agent mode; a published release.
