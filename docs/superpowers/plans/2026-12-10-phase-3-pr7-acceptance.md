# Phase 3 Pull Request 7: Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove phase 3 on real discs with a release zip's programs, by the five items of design part 14.2, and write
the results into `docs/phase3/acceptance.md`.

**Architecture:** One code task comes first. It compares stand-in jobs of the three shapes the acceptance meets for
the first time (a collision answered "replace" and a later re-filing, a title ripped again after the share came back,
a copy-mode job), so a difference shows before a disc is ripped. That task changes `crates/`, so the Release workflow
builds the zip on this pull request's head. Then the run on the mini PC: an install and a rehearsal with no disc,
which also does the discard of item 3; three sittings with a disc each; the close; and the notes.

**Tech Stack:** Rust (the workspace toolchain), Windows PowerShell 5.1, bash and ssh from the Mac, GitHub Actions
(`ci.yml`, `release.yml`), Home Assistant's history for the notifications.

**Spec:** `docs/superpowers/specs/2026-11-24-phase-3-design.md`, part 14.2 (the checklist and when it passes) and
part 13 (pull request 7). What earlier pull requests hand over is in `docs/phase3/unsure-discs.md`, `failures.md` and
`whole-disc-copy.md`, each under its "What pull request ... take(s) from this one". The precedent is phase 2's
acceptance: `docs/superpowers/plans/2026-11-23-phase-2-pr7-acceptance.md` and `docs/phase2/engine.md`, "Pull request 7".

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below and always typed in full:
  `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`
  The whole run is `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip
  real_mkvmerge`. No `cargo fmt`, no clippy. Every subagent gets the prefix in full.
- The acceptance runs the release workflow's zip, never a mini PC build (phase 2's decision A1), and only a zip of a
  head whose CI is green on the three systems (the owner's condition for phase 2's install, `docs/phase2/engine.md`).
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line in a commit
  or in the pull request's body. The controller makes every commit; an implementer never commits. After each commit
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no agent line. New commits only.
- The repository is public. No title of the owner's discs, job ID, host, share, user name or drive serial goes into
  the repository, the ledger or the notes. Discs are named by slug. A job ID lives in a shell variable and in folder
  names under the git-ignored `.superpowers/pr7-p3/jobs/` only. Before each commit, `scripts/phase0/check-names.sh`
  (no argument; it reads the tracked files and the index) exits 0, run from the worktree root with `LAZYMKV_BOX`
  exported from the main checkout's `scripts/phase0/box.env`.
- No subtitle text in any file. A sheet's output is never redirected into a file.
- The mini PC's ssh target is `$BOX`, read from the main checkout's git-ignored `scripts/phase0/box.env`
  (`LAZYMKV_BOX`). `scripts/box.sh` is never run: it empties a folder other sessions use. The machine is shared: one
  `makemkvcon` at a time, and other sessions are asked before a standing change. The LAN name is never pinged.
- The ssh logon cannot read the share. The share is read by a job in the owner's desktop session
  (`scripts/phase0/job.sh <script.ps1> <log> [args]`, then `scripts/phase0/wait.sh <log>`; exit 3 means run `wait.sh`
  again). A one-off script is copied to `C:\lazymkv\src\scripts\phase0\`, run, and removed again.
- During the run the engine's roots are its own staging folder, its own tuning folder and the test library's `Movies`
  folder. The real library is never a root. Nothing is deleted on the share by hand without the owner's yes after the
  folder was listed.
- A standing change on the mini PC (the task's registration, a setting, a discard) runs only after the owner's yes
  for that step. What the yes to this plan covers is listed below.
- `compare-job`'s rules and the replay do not change once Task 3 has started. A difference is ruled on by the owner.
- `lazymkvctl retry` is never sent to a job that waits for the share: item 4 is a return "by itself".
- Notifications are read in Home Assistant by the state history of the owner's notifications automation, with its
  attributes, as in phase 2's acceptance (the entity's name is in the private ledger). That automation's config and
  traces are never read: the webhook's address is a secret.
- Windows Update restarts the mini PC at about 17:30. No disc goes in while a restart is pending.
- CI is read through the app's pull request tools and is never polled.
- Rulings made while executing are labelled T37-E1, T37-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-10-phase-3-pr7-acceptance/progress.md`, each as what was decided, why, and what it costs
  if wrong, and are carried into the notes by Task 7. This plan's own rulings are T37-R1 to T37-R15.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns.

## What the owner's yes to this plan covers

Covered: Task 0's push and draft pull request; Task 1's code and its pushes; downloading the zip from the release
workflow's own run; reading the mini PC over ssh; listing the engine's three roots on the share with a read-only
desktop job; copying the zip and one command file into `C:\lazymkv\tmp\pr7-p3`, and the install script and the two
one-off scripts (`list-run.ps1`, `watch-share.ps1`) to where they run, the one-off ones removed after use; pulling
job folders to the Mac; cancelling and discarding a candidate disc's job that plans otherwise (T37-R6, T37-R10); the
watcher of T37-R5; the commits of the notes.

Not covered, each asked at its step: installing the zip and changing a setting; the two discards of item 3; every
review answer; the cable; removing anything the run left; marking the pull request ready.

## Owner prerequisites and decisions

1. Answers to this plan's three questions. Before Task 0.
2. Yes to installing the zip behind the task and to `retention_days` 30. The owner is logged on at the mini PC's own
   monitor; a locked session is enough. Task 2, Step 4.
3. Yes to discarding the two cancelled jobs, after their staging folders are listed; a word on the third failed job,
   of 2026-11-12. Task 2, Step 11.
4. Sitting 1: insert `fama-05`; say which subtitle track is the commentary; yes to "replace"; Jellyfin twice; yes to
   one change after filing. Task 3.
5. Sitting 2: insert the two-cuts disc; pull the network cable for ten minutes when asked and plug it back; name the
   cuts; Jellyfin. Task 4.
6. Sitting 3: insert the copy disc; say which title is the film; answer the second sheet if there is one; Jellyfin.
   Task 5.
7. What to remove of what the run left; whether `retention_days` stays 30. Task 6.
8. Marking the pull request ready for review. Task 7.

Time: each sitting is hours of engine time (about 4, 5.5 and 3.5), with the owner needed only at the points named.

## Questions for the owner

1. **Who types the review answers?** `lazymkvctl review` asks its questions only at a terminal on the mini PC, in an
   elevated window. The same answers can be sent as one line over ssh.
   - **Chat, one guided run (recommended).** The controller prints each sheet into this chat, the owner answers in a
     word, the controller sends the line. The sheet's subtitle lines then pass through the chat: they go into no file
     of the repository, the ledger or the notes, but the session's own transcript on the Mac keeps them. Once, at
     the hold after the copy, the owner does the guided run at the mini PC: it is one or two letters, and its missing
     last question is the first open point of pull request 6. A film that no database named needs a search by name,
     which only the guided run has (T37-R15); that answer is then also given at the mini PC.
   - **All in chat.** The guided questions then stay proven on stand-ins only.
   - **All at the mini PC.** Four guided runs in an elevated window.
2. **The `waiting` message of item 4 cannot arrive.** The pulled cable also carries the webhook. The engine tries
   three times and drops it; nothing sends it later. Design part 14.2 passes only when "every notification arrives".
   - **The engine's own record counts (recommended).** The proof is the line in `engine.log` that the message was not
     delivered, and a copy of the waiting job's `state.json` taken on the mini PC during the wait (T37-R5). `resumed`
     and every later message must arrive. The design's sentence gets this exception, marked.
   - **Pull the NAS's cable instead.** Then the message arrives and ssh stays up, but the NAS is gone for the house
     for ten minutes, and the design's own words name the mini PC's cable.
3. **How is the plan run?** Subagent-driven is recommended: Task 1 gets a fresh implementer and a fresh reviewer, the
   whole branch a final review, and Tasks 2 to 7 are the controller's own work with the owner in any case.

## This plan's rulings

- **T37-R1 (the zip).** The zip is the `lazymkv-release-dry-run` artifact of the Release run on this pull request's
  head after Task 1, checked against that run's `SHA256SUMS` on the Mac. Why: A1, and the owner's condition for
  phase 2's install (only once CI is green). If wrong: a second install. If a later fix changes the head, the new
  head's zip is installed by Task 2's Steps 1, 5 and 6.
- **T37-R2 (the order).** The rehearsal with item 3, then item 1, then item 2 with item 4 inside it, then item 5.
  Why: the best-known disc first; the copy last, so that `direct_candidates_max` 0 can touch no other job. If wrong:
  only time.
- **T37-R3 (the cable's moment).** Five minutes into the rip of the second title of item 2's job, out for ten
  minutes by the clock, default watchdog settings. Why: the stall check needs 300 s, then 30 s and 10 s; a pull under
  about six minutes may never reach AwaitingShare though the engine is right; the second title also shows that a
  title already ripped is kept. Never during a scan, a decision, a filing or a copy. If item 2's job has no second
  direct rip, the pull is made five minutes into its only rip. If wrong: one more rip of that title.
- **T37-R4 (item 4's notification).** As question 2's answer says. Until answered, the recommended answer holds.
- **T37-R5 (the watcher).** The waiting sentence is in `state.json` only while the job waits, and ssh is down then.
  A one-off script in the owner's desktop session copies `state.json` once while a job is in AwaitingShare. Its text
  is in Task 4. It reads the engine's data folder and writes one file under `C:\lazymkv\tmp\pr7-p3`. It is not
  committed. If wrong: the sentence is inferred from the failed rip's output instead.
- **T37-R6 (item 5's lever and disc).** `direct_candidates_max` 0 sends a film to copy mode only when its title
  confidence is below `auto_threshold` (0.85) and the disc is not remembered (`crates/core/src/plan/mod.rs`, `mode`).
  `fama-05` plans at 0.85 and is remembered after item 1, so it cannot be the copy disc. The candidates, in order:
  `pixelogic-03` (one title, 0.60 from structure), then the two-cuts disc Task 4 did not use, then `ctrm-01`. A
  candidate whose job plans `direct` is cancelled and discarded, and the next goes in. If none plans `copy`, the
  controller stops and asks the owner whether `auto_threshold` may be raised for that one job; that would be a
  difference from the design's words and is recorded as one.
- **T37-R7 (item 2's disc).** `walk-06` first, then `walk-03`. Why: `walk-06` has no pressing on record, so a
  database answer is less likely to plan it otherwise. If the job does not plan two feature titles in direct mode,
  it is cancelled and discarded and the other disc goes in; after both, `ctrm-01` is taken as "another unsure disc"
  and the difference is recorded (design part 14.2, item 2).
- **T37-R8 (the change after filing).** One answer that writes no label: dropping a track the owner does not want,
  or which audio track plays by default. Why: a label says what a track is, and a made-up one would spoil the tuning
  labels. The controller proposes it from the job's `decide.json`; the owner says yes or names another.
- **T37-R9 (`copy_hash_errors`).** The replay never adds that reason, so a real copy with `MSG:5079` would compare as
  different in `/decision/decision/reviews` and `/decision/decision/disposition`. It is not built now: no real copy
  has printed `MSG:5079`. Task 1 pins the shape of that difference. If it happens, it is a named, explained
  difference, and the owner rules. If wrong: one fix in `crates/dev/src/cmd/decide.rs` and a new zip.
- **T37-R10 (a candidate that plans otherwise).** `cancel` once the job shows `Ripping` (it is refused while the
  room check runs; then it is sent again), then `discard --yes`. A cancelled job does not eject, so the owner takes
  the disc out by hand. Its `failed` notification, "cancelled by the owner", is expected and is listed with the
  sitting's others. The slug and why go to the ledger. Why: it leaves no half job behind, and it is one more real
  discard.
- **T37-R11 (the settings).** `retention_days` 30 for the whole run (design part 14.2). `direct_candidates_max` 0 only
  from just before item 5's disc goes in until that disc is ejected after its copy, then 4 again: a change of
  settings reads every disc that is in a drive anew, so it is made only with the drive empty. Every other setting
  stays.
  The settings before the run are saved under `.superpowers/pr7-p3/`.
- **T37-R12 (the third failed job).** The store holds a failed job of 2026-11-12 that is not one of the two of design
  part 14.2. It is listed for the owner and is discarded only on the owner's word.
- **T37-R13 (the install script).** `scripts/engine-task.ps1` has not changed since phase 2's acceptance. Its copy on
  the mini PC is hashed against the repository's and replaced by `scp` of that one file if it differs.
- **T37-R14 (identity and title roles together).** `docs/phase3/unsure-discs.md` names this as a known limit of
  `compare-job`. If item 2's sheet has an open identity point, the owner answers it with the title roles and the
  limit is covered. If it has none, the limit stays and the notes say so.
- **T37-R15 (an open identity point).** The candidate discs plan with `identity_unknown` from structure alone; the
  lookups on the mini PC may or may not name the film. The one line takes `identity=<a number of the sheet's list>`
  or `identity=movie <TMDb ID>`; a search by name exists only in the guided run, which asks the identity before
  anything else. So when a sheet's Identity point is open, the controller reads the list from `review --json`
  first. With a list, the owner picks a number in chat. Without one, the owner gives the film's TMDb ID, or does
  that sheet as a guided run at the mini PC. If wrong: the job is held again with no path, and asks again.

## Review Focus

1. A job record written by phase 2's build, read by the new engine: `status` must list all seven old jobs with no
   problem, `review` must print the old filed job's sheet, and `discard` must take an old `Failed` record. Checked in
   Task 2, Steps 7, 9 and 11, before any disc.
2. A collision answered "replace" on a job ripped again, then filed again after a change: the replay reads no library,
   so its decision must still equal the engine's. Test in Task 1.
3. A title ripped again after the share came back, with the first attempt moved aside: both sides must read the kept
   attempt. Test in Task 1.
4. A copy-mode job, whose plan was made again from the owner's title answer and whose title has another number in the
   copy than on the disc. Test in Task 1.
5. Outputs saved too early: before the job's last decision, or before `"tuning_copy": "done"`, a relayed `decide`
   lacks `--text` and differs. Tasks 3 to 5 save only after both, and as bytes over ssh.

---

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-10-phase-3-pr7-acceptance/progress.md` (git-ignored ledger)
- Create: `.superpowers/pr7-p3/` (git-ignored private evidence)

- [ ] **Step 1: Branch.** `git switch -c phase-3-acceptance` from the commit that holds this plan.
- [ ] **Step 2: Baseline.** The whole run of Global Constraints. Expected: 0 failed. The three numbers go to the
  ledger as N0.
- [ ] **Step 3: Push and open the draft pull request** against `main`, titled "Phase 3 pull request 7: acceptance".
  The body names this plan and design part 14.2 and carries no attribution line. Bind it with the app's pull request
  tools and read its CI. Expected: green on three systems, CodeQL 0.

### Task 1: Stand-in comparisons of the shapes the acceptance meets first

**Files:**
- Modify: `crates/fake-tools/tests/compare_job.rs`
- Modify: `crates/fake-tools/tests/common/mod.rs` and the test file a helper leaves (`engine_refile.rs`,
  `engine_failures.rs` or `engine_copy.rs`), only to move a helper that two test files now share

**Interfaces:**
- Consumes, in `compare_job.rs`: `harness`, `settled`, `outputs`, `compared`, `no_difference`, `Decided`, `KEY`.
  In `common/mod.rs`: `Client`, `held_after_copy`, `approve_titles`, `dropping_the_first_kept`, and
  `second_rip_holds_the_slot` as the pattern for a second job of one disc. File-local helpers to follow or move:
  `collision_item` and `answering_the_collision` (`engine_refile.rs`); `watched`, `limits`, `lose_at_spawn`,
  `root`, `updates_until` and the scenario
  `movie-direct-rip-stall` (`engine_failures.rs`, test `a_share_dropped_mid_rip_and_back_files_with_no_command`);
  `copy_harness`, `wait_filed` and the scenarios `movie-direct-copy` and `movie-direct-copy-hash`
  (`engine_copy.rs`, tests `a_film_forced_into_copy_mode_is_copied_held_extracted_and_filed` and
  `a_copy_with_hash_errors_is_held_again_at_the_gate`).
- Produces: five tests and no change outside the tests folder.

Each job runs to `Filed` with `keep_tuning_evidence` on, waits for `TuningCopy::Done`, and the engine is restarted,
as `settled` does, before `outputs` and `compared` are called. Four things the helpers as they are do not give:

- The job of the first two tests is a real second job: the first job is filed, `rip_again` is set on it, and the
  disc goes in again. Its ID ends in `-2`, so `settled`, which names `-1`, gets a form that takes the ID.
  `hold_two_subs` is not that: it plants a foreign file under the first job.
- The second test's change is `dropping_the_first_kept`, which writes no label, as T37-R8's change does.
  `refinalise_with_a_label` writes one.
- The copy tests need `keep_tuning_evidence` true and the scenario `command-relay`. `copy_only()` sets the first to
  false and `copy_harness` lacks the second, so their harness is built in `compare_job.rs`.
- A helper that moves out of another test file leaves that file changed; it keeps its tests passing.

- [ ] **Step 1: Write the tests.**

```rust
/// Item 1: a second job of the same disc meets the first job's file, is given a subtitle answer and `replace`,
/// and files. Asserts `compared(...) == no_difference()` and that the first job's file is in the replaced folder.
#[test] fn a_job_ripped_again_that_replaced_the_earlier_file_compares_with_no_difference()
/// Item 1's second half: that job filed again after one track answer (`refinalise`), compared after the re-filing.
#[test] fn that_job_filed_again_after_a_track_change_compares_with_no_difference()
/// Item 4: the staging share is lost in the rip and comes back; `<KEY>/attempt-1/rip.txt` is a file; compared.
#[test] fn a_job_whose_title_was_ripped_again_after_the_share_came_back_compares_with_no_difference()
/// Item 5: `direct_candidates_max` 0, copy, the hold after the copy, `approve_titles`, extraction, filed. Asserts
/// the record's `copy_index` is set, the saved plan's `/plan/mode` is "copy", and no difference.
#[test] fn a_copy_mode_job_compares_with_no_difference()
/// T37-R9: scenario `movie-direct-copy-hash`, approved at the gate and filed. Asserts exit 1 and that every
/// difference line starts with `decide <key>: /decision/decision/reviews` or
/// `decide <key>: /decision/decision/disposition`.
#[test] fn a_copy_with_hash_errors_differs_only_in_its_decision_reviews_and_disposition()
```

- [ ] **Step 2: Run them.** `CARGO test -p fake-tools --locked --offline --test compare_job`. Expected: all pass.
  A failure of one of the first four is the finding this task exists for. Then: stop, write the differing pointers
  to the ledger (never their values), and bring it to the controller. The controller rules whether the engine or the
  replay is at fault. A fix is its own task with its test first, and the owner hears of it before any disc is
  ripped. If the fifth shows other pointers than T37-R9 names, T37-R9 is corrected to what the test shows.
- [ ] **Step 3: Run the whole workspace** (Global Constraints). Expected: N0's passed count plus five, 0 failed.
- [ ] **Step 4: Commit and push** (controller): `tests: compare-job on a replaced file, a title ripped again and a
  copy-mode job (phase 3 pull request 7)`. Expected in CI: green on three systems; the Release workflow runs on this
  head and uploads `lazymkv-release-dry-run`.

### Task 2: Install the zip, rehearse, and discard (item 3) (controller; no disc)

**Files:**
- Create (git-ignored): `.superpowers/pr7-p3/zip/<short sha>/`, `.superpowers/pr7-p3/settings-before.json`,
  `.superpowers/pr7-p3/listings/`

Shell variables for Tasks 2 to 6: `BOX`; `CTL='C:\lazymkv\run\release\lazymkv-0.0.0\bin\lazymkvctl.exe'`; `ID` the
job in hand; `OLD` phase 2's filed job of `fama-05`; `P=.superpowers/pr7-p3`. Every `$CTL ...` below is
`ssh "$BOX" "$CTL ..."`, and an answer with a space keeps its quotes through ssh as `--answer \"sub 9=commentary\"`.
In zsh, take `$?` before any pipe. `STATE` is `ssh "$BOX" "type C:\\ProgramData\\lazymkv\\jobs\\$ID\\state.json"`
(a doubled backslash, so that `$ID` is still expanded). `status` shows a job's state, reasons and notes; a waiting
job's sentence, `rip_again`, `tuning_copy` and the plan are read from `STATE`.

The listing script, `list-run.ps1`, is written in the Mac's scratch folder, copied to `C:\lazymkv\src\scripts\phase0\`
for its run, and not committed. It names no share: it reads
`staging_root`, `tuning_root` and `movies_root` from `C:\ProgramData\lazymkv\settings.json`, and prints, for each
folder directly under each root and for each folder one level below that, its name, file count and bytes; then each
file directly in a film folder with its bytes and date; then the free bytes of each root's volume. It writes
nothing.

- [ ] **Step 1: Fetch the zip.** `gh run list --workflow release.yml --branch phase-3-acceptance --limit 5` gives the
  run on Task 1's head. `gh run download <run> -n lazymkv-release-dry-run -D $P/zip/<short sha>`. The zip's line in
  `SHA256SUMS` equals `shasum -a 256` of `lazymkv-0.0.0-windows-x64.zip`. CI on the same head is green on three
  systems. Ledger: the run's number, the commit, the hash.
- [ ] **Step 2: Read the mini PC, changing nothing.** The state of the task `lazymkv-engine` (expected: Ready, no
  engine process); the tree under `C:\lazymkv\run`; the seven job folders with each state; free space on `C:`; the
  MakeMKV version (expected 2.1.0); whether a restart is pending; whether a disc is in the drive (expected: none);
  the sleep timeout on mains power (`powercfg /q SCHEME_CURRENT SUB_SLEEP STANDBYIDLE`); processes of other sessions
  (`makemkvcon`, `java`). Any linked session that uses the mini PC is asked whether it is free.
- [ ] **Step 3: List the share.** Run `list-run.ps1` by `job.sh`, keep its log under `$P/listings/before.txt`.
  Expected: the staging root holds the two cancelled jobs' folders, one file each (134,217,728 bytes for the first
  try of `fama-05`, 1,308,622,848 bytes for `hdmv-01`), perhaps the folder of 2026-11-12 (1,040,187,392 bytes), and
  not the two filed jobs' folders, which the cleanup deleted. If one of the other two old filed jobs still has a
  staging folder, the owner is told before Step 6: those jobs keep their own `retention_days` 7, so the new
  engine's first cleanup deletes it. The test library holds `fama-05`'s film as one file of 64,536,103,608 bytes and
  `pans-labyrinth-2006-uhd`'s of 52,975,753,309 bytes. The free bytes are set against the whole run: with
  `retention_days` 30 nothing of it is deleted meanwhile, and the three sittings write about 600 GB if the staging
  folder and the test library are on one volume (rips and the copy about 300 GB, filed films about 240 GB, one
  more film's size for a short time at each filing). If that does not fit, the owner is asked now what may go,
  since otherwise the engine deletes item 1's rip early or a job waits for room in the middle of a sitting.
- [ ] **Step 4: Ask the owner** (prerequisite 2), listing the standing changes: the zip's tree replaces phase 2's
  under `C:\lazymkv\run`; the task is registered again at it and started; `retention_days` becomes 30. Proceed only
  on a yes.
- [ ] **Step 5: Copy.** Create `C:\lazymkv\tmp\pr7-p3` and `scp` the zip into it. Hash
  `C:\lazymkv\src\scripts\engine-task.ps1` there against the repository's file; if it is missing or differs, `scp`
  that one file (T37-R13).
- [ ] **Step 6: Install.**
  `ssh "$BOX" 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\lazymkv\src\scripts\engine-task.ps1 -Zip
  C:\lazymkv\tmp\pr7-p3\lazymkv-0.0.0-windows-x64.zip -Sha256 <hash> -AcceptWritableBuild'` (one line).
  Expected last line: `ENGINE-TASK-DONE status=ok`. Any other outcome: stop, read the refusal, and do not retry with
  other flags without a ruling.
- [ ] **Step 7: The old records.** `$CTL status`: `problems` is empty, and `jobs` lists the seven old jobs, four
  `Filed` and three `Failed` with class `Unknown` from `Ripping`. The end of `C:\ProgramData\lazymkv\engine.log`
  names no job folder that could not be read. If a record is not listed: stop; it is a fault of the new build on
  old records, fixed with its test first before anything else.
- [ ] **Step 8: Settings and self-test.** `$CTL settings get > $P/settings-before.json`. Write
  `{"retention_days": 30}` to a file in `C:\lazymkv\tmp\pr7-p3` and `$CTL settings set <file>`. `settings get` then
  shows `retention_days` 30, `direct_candidates_max` 4, `auto_threshold` 0.85, `movies_root` the test library's
  `Movies`, `tv_root` null, `keep_tuning_evidence` true and both FFmpeg tool paths null. `$CTL selftest`: eleven
  checks, each `ok`: `MakeMKV 2.1.0`; `mkvmerge 104.0`, `ffprobe 9.0.2` and `ffmpeg 9.0.2` found in `resources`;
  java; the three roots each "takes a write, a rename and a delete"; TMDb answered 200; the Home Assistant webhook
  accepted a connection; `webhook_url` not set.
- [ ] **Step 9: The old filed job's sheet.** With `OLD` the filed job of `fama-05`:
  `ssh "$BOX" "$CTL review $OLD --json"` piped on the Mac into a filter that prints only the document's `format`,
  `held` and `cannot_refile`. Expected: `lazymkv review document v2`, `filed`, and the sentence that the rip was kept
  until a day and is deleted, ending "To change it, rip the disc again (rip-again)."
- [ ] **Step 10: The same path.** Save `$CTL plan --job $OLD` and `$CTL decide --job $OLD --title t00-00801` as bytes
  under `$P/jobs/$OLD/saved/`, pull that job folder with `scp -r`, and run
  `target/debug/lazymkv-dev compare-job $P/jobs/$OLD/job --plan ... --decide t00-00801=...`. An older build made this
  job, so differences are expected and are only listed by pointer in the ledger. What counts: no line is
  `decide t00-00801: /decision/decision/path`. Then the new build names the film at the path phase 2's file is at,
  and item 1 will meet `path_collision`. If the path differs: stop and bring it to the owner before Sitting 1.
- [ ] **Step 11: Item 3, the discard.** Show the owner the two cancelled jobs by slug with their folders' bytes from
  Step 3, and the third failed job (T37-R12), and ask (prerequisite 3). On the yes, for each of the two:
  `$CTL discard $ID --yes`. Expected: `Discarded. Job <id>'s rip will be deleted (now, or when the staging share
  answers).`, exit 0. Then: `$CTL history` shows both with `{"state":"Discarded"}`; their job folders are still in
  the data folder; `list-run.ps1` again (`$P/listings/after-discard.txt`) shows both staging folders gone and every
  other folder as before; Home Assistant's history shows no notification for them. Record the lines `engine.log`
  got. Item 3 passes when all of that holds.
- [ ] **Step 12: Leave the engine up**, the task Running, nothing active. Tell any session asked in Step 2. Ledger.
  No commit.

### Task 3: Sitting 1, `fama-05` again (item 1) (controller and the owner)

The owner's steps are marked **Owner**. A wait for a job's next state is a background command on the Mac that asks
`$CTL status` once a minute and ends when the job's state changes. If `status` exits 4, the engine is down, as after
a restart of the mini PC: the owner is asked to log on there, and the job resumes.

- [ ] **Step 1: Before the disc.** No restart is pending, and the sitting's engine time (about four hours) ends
  before 17:30 or starts after it. The drive is empty. `status` shows nothing active. `settings get` is as Task 2's
  Step 8 left it. `OLD`'s `STATE` shows `Filed`.
- [ ] **Step 2: Arm the repeat.** `$CTL rip-again $OLD`. Expected: exit 0, and `OLD`'s `STATE` shows
  `"rip_again": true`.
- [ ] **Step 3: The rip.** **Owner:** insert `fama-05` and give no command. Within minutes the new job's `STATE`
  shows `plan.identity.step` `tmdb_one`, `plan.mode` `direct` and one title, `t00-00801`. Expected then: the rip
  (68 minutes in phase 2), `disc_done` and the eject, the reading of the two English subtitle streams, and
  `NeedsReview` held at `disposition_gate` with the reasons `subtitle_ambiguous` and `path_collision` together, and
  one `needs_review`. If `path_collision` is missing: no answer is sent; the decided path is compared with the file's
  in Step 3's listing of Task 2, and the owner is asked.
- [ ] **Step 4: The sheet and the answers** (by question 1's answer). The sheet shows a Subtitles point with both
  English tracks and up to three lines each, and an "Already in the library" point with the file of 64,536,103,608
  bytes. **Owner:** which track is the commentary; yes to "replace". The line, with `<N>` the commentary's stream:
  `ssh "$BOX" "$CTL review $ID --answer \"sub <N>=commentary\" --answer collision=replace --yes"`. Expected:
  `Accepted. The job is queued to file; watch it with: lazymkvctl watch`. The network cable stays in during the
  filing.
- [ ] **Step 5: Filed.** Expected: `Filed`, and `filed` arrives. Then, from the pulled job folder and a listing:
  `review-labels.json` has one entry of kind `subtitle` with label `commentary` for stream `<N>` (the label is
  written); `t00-00801/decide.json` keeps exactly one English subtitle stream; `job.log` has
  `t00-00801: <path> was moved to <a path under the job's replaced folder> before filing (replace)` and
  `the replace answers of this filing are used and forgotten`;
  `<staging>\<job>\replaced` holds one file of 64,536,103,608 bytes; the film's folder in the test library holds one
  file; `C:\ProgramData\lazymkv\remembered\` holds a file for this disc.
- [ ] **Step 6: Jellyfin.** The controller states the film's title and year, its default audio track and its one
  English subtitle track from `decide.json`. **Owner:** it shows once, plays, and has that one English subtitle
  track: yes or no.
- [ ] **Step 7: The change after filing.** The controller proposes one answer by T37-R8. **Owner:** stop the film
  and leave its page in Jellyfin first, since a program that holds the file open makes the replacing fail; then yes,
  or another change. `ssh "$BOX" "$CTL review $ID --answer \"<item>=<word>\" --yes"`. Expected:
  `Accepted. The job is queued to file again; watch it with: lazymkvctl watch`; the states `Decided`, `Remuxing`,
  `Verified`, `Filed` (about 30 minutes); `job.log` has
  `t00-00801: <path> held the job's earlier file, which was replaced`; `filed` arrives a second time; no
  `needs_review`; the file is at the same path with a new time.
- [ ] **Step 8: Jellyfin again.** **Owner:** the film still shows once, plays, and shows the change: yes or no.
- [ ] **Step 9: The comparison.** When `STATE` shows `"tuning_copy": "done"` and the job is `Filed` again: save
  `$CTL plan --job $ID` and `$CTL decide --job $ID --title t00-00801` as bytes under `$P/jobs/$ID/saved/`, pull the
  job folder, and run `compare-job` as in Task 2's Step 10. Expected: `compare-job: no difference`, exit 0.
- [ ] **Step 10: Notifications and paths.** Home Assistant's history holds, in order and at the times of
  `transitions.jsonl`: `disc_done`, `needs_review`, `filed`, `filed`. Every share path the job wrote to (its staged
  files, its replaced folder, its filed file, its tuning copy), read from `state.json`, `transitions.jsonl` and
  `job.log`, is under the engine's staging or tuning folder or the test library; every local path is in the
  engine's data folder or the release tree. Ledger.

### Task 4: Sitting 2, two cuts and the share drop (items 2 and 4) (controller and the owner)

The watcher of T37-R5, `watch-share.ps1`, written in the Mac's scratch folder, copied to
`C:\lazymkv\src\scripts\phase0\` for its run, and not committed:

```powershell
$out = 'C:\lazymkv\tmp\pr7-p3\awaiting-share-state.json'
$end = (Get-Date).AddMinutes(60)
while ((Get-Date) -lt $end -and -not (Test-Path $out)) {
  foreach ($f in Get-ChildItem C:\ProgramData\lazymkv\jobs -Filter state.json -Recurse -Depth 1) {
    if ((Get-Content -LiteralPath $f.FullName -Raw) -match '"state"\s*:\s*"AwaitingShare"') {
      Copy-Item -LiteralPath $f.FullName -Destination $out
    }
  }
  Start-Sleep -Seconds 10
}
```

- [ ] **Step 1: Before the disc.** As Task 3's Step 1, with about five and a half hours of engine time, and
  `direct_candidates_max` is 4. The sleep timeout read in Task 2 is "never" or above 30 minutes; if not, the owner
  is asked before the cable is pulled. Nothing else is in its file phase. Every linked session that uses the mini
  PC is told that its network will be gone for about fifteen minutes during this sitting and that the desktop job
  slot (`job.sh`) is taken for up to an hour then; its answer goes to the ledger.
- [ ] **Step 2: The disc.** **Owner:** insert `walk-06` (T37-R7). Within minutes `STATE` shows the plan. Expected:
  `mode` `direct`, two titles with the role `feature`, and `multiple_features` among the plan's reviews. Otherwise,
  by T37-R10: `$CTL cancel $ID` once the job is `Ripping`, `$CTL discard $ID --yes`, the owner takes the disc out,
  the ledger gets the slug and why, and the next candidate goes in.
- [ ] **Step 3: The first title.** Its rip ends with `{"event":"TitleVerified","last":false}` in
  `transitions.jsonl`. The second title's rip starts: `job.log` has `run <second key>/rip.txt`.
- [ ] **Step 4: The pull.** Five minutes after that line, with the rip's progress moving: stop the Mac's background
  wait, so that a failed ssh call is not read as a change of state, and start `watch-share.ps1` by `job.sh` (it
  holds the desktop job slot until it ends). **Owner:** pull the mini PC's network cable now, wait ten minutes by
  the clock, plug it back, and say "back". The controller sends nothing over ssh until then, and never `retry`.
- [ ] **Step 5: After "back".** Wait for `ShareBack`, without a command. Expected in `transitions.jsonl`, in order:
  `TitleRipFailed` with class `Output` and output `share_unreachable` or `write_error`, into
  `{"state":"AwaitingShare","return_to":{"state":"Ripping"}}` with a `waiting` notification of reason `share`; then
  `ShareBack` into `Ripping` with `EmptyTitleDirectory`, `RipTitle` and a `resumed` notification. Also expected: the
  watcher's copy of `state.json` holds the waiting sentence; `job.log` has `the earlier attempt was moved to` the
  second title's `attempt-1`, and only one `run <first key>/rip.txt` line; `engine.log` has a line that starts
  `notification waiting for <id> was not delivered:`; Home Assistant has `resumed` and, by T37-R4, no `waiting`.
  Recorded: the seconds from the pull to AwaitingShare and from the plug to `ShareBack`; which way the rip ended
  (MakeMKV failed the title, or the stall check ended it); and what `makemkvcon` printed: the message codes of
  `attempt-1\rip.txt` with their counts, its exit code and its `.stderr`, kept whole in the private evidence. That
  is the share-drop half of
  experiment 4. If the job never waited: it is a finding, and the pull is made once more, for twelve minutes, on the
  owner's yes.
- [ ] **Step 6: The hold.** The second title is ripped again from its start and verified; `disc_done` and the eject;
  then `NeedsReview` at `disposition_gate`. Expected: exactly one `needs_review` before any answer, whose reasons
  hold `multiple_features`.
- [ ] **Step 7: The sheet and the answers.** The sheet's Titles point lists both titles, each with a file to watch.
  **Owner:** which is the film and what the other cut is called (the test library is not the real one, so two names
  can be given even if the cuts turn out alike; what they are is recorded). If an Identity point is open, the owner
  answers it too, in the way T37-R15 gives (T37-R14). The line uses full item IDs, since the job has two titles:
  `ssh "$BOX" "$CTL review $ID --answer \"<key 1> title=feature\" --answer \"<key 2> title=cut <name>\" --yes"`,
  with any track or identity answers added. Expected:
  `Accepted. The job is queued to file; watch it with: lazymkvctl watch`. If the decision then holds the job again
  for a reason not yet shown, that sheet is answered the same way and recorded.
- [ ] **Step 8: Filed.** Expected: `Filed`, `filed` once; two files in one film folder of the test library, each
  named with its edition, the film's as `Theatrical Cut`; both titles have a `decide.json`.
- [ ] **Step 9: Jellyfin.** **Owner:** one film with two versions, each plays: yes or no.
- [ ] **Step 10: The comparison.** After `"tuning_copy": "done"`: the saved plan and one saved decide per title;
  `compare-job <job> --plan ... --decide <key 1>=... --decide <key 2>=...`. Expected: `compare-job: no difference`.
- [ ] **Step 11: Notifications and paths.** In order: `resumed`, `disc_done`, `needs_review`, `filed`, with `waiting`
  only in the engine's own record; before them one `failed` for each candidate cancelled by T37-R10. Paths as in
  Task 3's Step 10. Remove `watch-share.ps1` from the mini PC. Ledger.

### Task 5: Sitting 3, whole-disc copy (item 5) (controller and the owner)

- [ ] **Step 1: Before the disc.** As Task 3's Step 1, with about three and a half hours of engine time. A listing
  shows the staging volume's free bytes above 200 GB (the copy, the extracted title and the filed film).
- [ ] **Step 2: The lever.** With the drive empty: `$CTL settings set` a file holding `{"direct_candidates_max": 0}`;
  `settings get` shows 0.
- [ ] **Step 3: The disc.** **Owner:** insert `pixelogic-03` (T37-R6). Within minutes `STATE` shows the plan.
  Expected: `mode` `copy`, and the plan's last evidence sentence `title confidence 0.60, 1 candidate title (limit
  0): whole-disc copy mode (6.3)`. The lever is not touched while a disc is in the drive (T37-R11); the job keeps
  its own 0 in any case. If the plan is `direct`: cancel and discard (T37-R10), the owner takes the disc out, the
  next candidate goes in, and the lever is still 0 for it.
- [ ] **Step 4: The copy.** Expected in `transitions.jsonl`: `Copying`, then `CopyDone` with
  `scan_listed_titles` true into `RipVerified` with `after_copy` true, the eject, `disc_done`, then
  `NeedsReview` held `after_copy` and one `needs_review`. Recorded: the copy's minutes and exit code; the message
  codes of `backup.txt` in order against the stand-in `corpus/scenarios/movie-direct-copy/copy.txt` (`MSG:1005`,
  progress, `MSG:5070`, `MSG:5081`); whether `MSG:5079` or `MSG:5069` appears; `copy-scan.txt` against `scan.txt`
  title by title (numbers, source files, any `MSG:3309`); each title's `copy_index` in `STATE`; the bytes of the
  job's `backup` folder from a listing; and that during the hold no job is in a disc-phase state, so the drive is
  free for another disc. Once `disc_done` has arrived and the drive is empty: `settings set`
  `{"direct_candidates_max": 4}`, and `settings get` shows 4.
- [ ] **Step 5: The hold after the copy.** The controller writes `C:\lazymkv\tmp\pr7-p3\review.cmd`, one line that
  runs `lazymkvctl review` on this job. **Owner** (if question 1's answer has a guided run): at the mini PC, open an
  elevated command window and run that file. The sheet says `The disc was copied whole. Say which title is the film.
  Nothing is extracted until you do. Each title names a file of the copy to play.` and names a file under the job's
  `backup\BDMV\STREAM`. If the sheet's first point is Identity, the first question is which film it is: type a
  number of the list or the film's name to search for it, never `f` there (T37-R15). At the title's question type
  `f` for the film (or `c` and a name). It sends at once, with no last question. Expected: `Accepted. The titles are
  extracted from the copy now.` **Owner:** one sentence on how that read; it is recorded for the first open point of
  pull request 6. Without a guided run: `ssh "$BOX" "$CTL review $ID --answer title=feature --yes"`, with the
  identity's answer added by T37-R15 if that point is open.
- [ ] **Step 6: Extraction and filing.** Expected: `Extracting`, `<key>\extract.txt` with exit 0, then the file
  phase. A decision with a reason holds the job once more at `disposition_gate` with a second `needs_review` (an
  approval after a copy approves no reason); that sheet is answered by question 1's answer. Then `Filed` and
  `filed`. Recorded: the extraction's minutes and its message codes against the stand-in `extract-00.txt`; the
  `job.log` line for any title not wanted; that the plan in `STATE` carries a sentence that starts `the plan was made
  again after the rip` and has `mode` `copy`.
- [ ] **Step 7: Jellyfin.** **Owner:** the film shows once and plays with the tracks the controller names: yes or no.
- [ ] **Step 8: The comparison.** After `"tuning_copy": "done"`: `compare-job` with one `--decide` for each title
  that has a `decide.json`. Expected: `compare-job: no difference`. With `MSG:5079` in `backup.txt`, the expected
  result is exit 1 with only the pointers of T37-R9, and the owner rules.
- [ ] **Step 9: Notifications, paths and the lever.** In order: `disc_done`, `needs_review`, a second `needs_review`
  if the job was held again, `filed`; before them one `failed` for each candidate cancelled by T37-R10. Paths as
  before, the copy's folder included. `settings get` shows
  `direct_candidates_max` 4. Remove `review.cmd`. Ledger.

### Task 6: Close the run (controller and the owner)

- [ ] **Step 1: The pass rule, item by item.** A table in the ledger: each of the five items with its result; each
  filed job's `compare-job` exit code; each notification with whether it arrived; "nothing outside the engine's
  folders and the test library", from the three pulled job folders and a last `list-run.ps1`
  (`$P/listings/after.txt`) set against `before.txt`.
- [ ] **Step 2: What cannot be provoked.** Read errors, stalls, a hung `makemkvcon` and deletion when space is short
  stay accepted on stand-ins (design part 14.2). If one happened for real during the run, it is recorded with what
  the owner saw.
- [ ] **Step 3: What the run left.** List it for the owner by slug: the films in the test library, the staging and
  tuning folders with bytes, the replaced folder, the job folders, the remembered files, `C:\lazymkv\tmp\pr7-p3`,
  the settings changed. **Owner** (prerequisite 7): what to remove, and whether `retention_days` stays 30. Each
  removal on the share is done only after that yes, by a desktop job, and listed again.
- [ ] **Step 4: Leave the engine up** with nothing active, the task Running, and tell any session asked in Task 2.

**When a step fails:** stop the sitting at that step. A fault in lazymkv is a fix task with its test first, a new
zip (T37-R1), and the disc again with `rip-again`. A fault in a tool or a disc is a finding for the owner. A result
that differs from this plan's expectation but is right by the design is a ruling in the ledger and a line in the
notes. A job left half done is cancelled or discarded only on the owner's word, apart from T37-R10's candidates.
A filing that fails with `could not replace` (a program held the file open) is sent `retry` on the owner's word,
once the film is closed, and recorded as a ruling.

### Task 7: The notes, and closing phase 3

**Files:**
- Create: `docs/phase3/acceptance.md`
- Modify: `docs/superpowers/specs/2026-11-24-phase-3-design.md` (part 14.2, amended in place and marked)
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (section 10's `Output` row; section 16 row 3;
  section 17 row 4)
- Modify: `docs/phase3/unsure-discs.md`, `docs/phase3/failures.md`, `docs/phase3/whole-disc-copy.md` (one dated
  line each under what pull request 7 takes, saying what was done)
- Modify: `README.md` (phase 3's state)

- [ ] **Step 1: `docs/phase3/acceptance.md`**, in the form of the other phase 3 notes: what was accepted; the zip's
  run number, commit and SHA-256; the rehearsal; each item with its result by slug, its times and its notifications;
  the share drop in full (the transitions, the two durations, the message codes `makemkvcon` printed); the copy
  against its stand-in; each `compare-job` result; the owner's words; this plan's rulings and the ledger's T37-E
  rulings; the findings; what stays a known limit (T37-R9, T37-R14 if not covered, what cannot be provoked); what
  is left for phase 4; the counts of CI's three jobs on the final head.
- [ ] **Step 2: The design, amended in place and marked** as earlier pull requests marked theirs: part 14.2's pass
  sentence with the exception for item 4's `waiting`; item 5's lever as T37-R6 found it; item 3's two jobs as
  discarded; each item's result in one sentence.
- [ ] **Step 3: The spec.** Section 10's `Output` row loses "not yet verified: EXP-04: not run" and names the
  messages seen. Section 17 row 4 gains the share-drop result. Section 16 row 3 gains its result in one sentence.
- [ ] **Step 4: Check the documents.** `check-names.sh` exits 0 on the staged files. No line is over 120 columns. The
  whole run of Global Constraints passes (tests read some documents).
- [ ] **Step 5: Commit and push** (controller): `docs: phase 3's acceptance, results and notes (pull request 7)`.
  Read CI's three counts from the run of this head; if they differ from Step 1's, correct them in one more commit.
- [ ] **Step 6: The whole-branch review**, one Opus reviewer over `main..HEAD`, told what the notes may not hold.
  Its fixes are their own commits. Then the pull request's final body, and the question to the owner whether to mark
  it ready for review (prerequisite 8). The private recordings of the run go into the evidence clone as one signed
  commit, not pushed without the owner's word.
