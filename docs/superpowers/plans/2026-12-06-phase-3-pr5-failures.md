# Phase 3 Pull Request 5: Failures Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A job that stalls, loses a share, runs out of room or hits read errors ends where spec 10 says, and comes
back by itself when the cause is gone, with no command from the owner.

**Architecture:** The watchdogs live in the tool drivers of `crates/tools`, beside the limits they already have, and
report through callbacks. One wrapper around the share connector gives every share call its 30 s bound. The engine's
owner thread starts a timer for each waiting job and runs the re-check that `retry` runs today. A space check that is
short asks the owner thread for one filed job's rip at a time: the owner marks that job's record first, and the
asking thread deletes the folder. The reducer does not change.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools` with
scenario folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"; its parts 9, 11, 12, 13 item 5, 14.1,
16 and 17). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec") sections 7, 10.1,
10.2, 10.4, 12, 13 and 14. Beside them: `docs/phase3/review.md` ("Pull request 5 (failures)"),
`docs/phase3/fix-after.md` ("What pull requests 4 and 5 take from this one"), `docs/phase3/unsure-discs.md` ("What
pull requests 5 to 7 take from this one", "Known limits") and `docs/phase2/engine.md` (its "Phase 3" list).

This plan covers pull request 5 of the design's part 13. Pull requests 6 and 7 each get their own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). No new crate: `Cargo.lock` does not change.
- `main` pins Rust 1.100.1 and three newer crates (`regex` 1.13.2, `fancy-regex` 0.20.2, `ureq` 3.5.2). The Mac has
  1.100.0 and works offline. Nothing is downloaded without the owner's yes (question 2).
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task.
- Nothing is pushed and no pull request is opened without the owner's word (prerequisites 2 and 3).
- Every subagent is given a `model`, the smallest tier that fits: sonnet for Tasks 1, 2, 5 and 14, opus for the other
  tasks and for the whole-branch review. No subagent takes the session's own model by default.
- No title of the owner's discs, job ID, host, share, user name or drive serial in the repository or the ledger.
  `scripts/phase0/check-names.sh` exits 0 before every commit. Every value in a new scenario folder is made up
  (`no_scenario_holds_a_clone_value`, ruling RP21).
- No subtitle text in any file the engine or a test writes into a job folder, a recording, `job.log`, `engine.log` or a
  push message.
- `core` stays pure: no file, clock, process or network access (RP19). A share is never read on the engine's owner
  thread. A secret's value never appears in a log, a reply or an error.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1. The reducer gains no
  row (design part 9.4).
- The engine never overwrites a library file it did not create in the same job, and deletes nothing inside a library
  root except what spec 7 names. This pull request adds one deletion on the staging share: the rip of a filed job,
  before its retention ends, when another job is short of room (design part 9.5).
- No test waits for a real limit. Every limit a test meets is given short through `Limits` or `Bounded::new`. A
  stand-in's pause is at least five times the limit it must pass, and a limit a run must stay under is at least ten
  times the stand-in's longest gap. No test asserts that something took less than a given time.
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched. The engine never writes
  `audio-labels.json` or `subtitle-labels.json` (T5-R15). No layer-2 test is added, so `ffmpeg.yml`'s count stays.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns.
- Rulings made while executing are labelled T35-E1, T35-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-06-phase-3-pr5-failures/progress.md` (git-ignored) and carried into the notes by Task 17.
  This plan's own rulings are T35-R1 to T35-R30.

## Owner prerequisites and decisions

| # | What | When |
|---|---|---|
| 1 | Reading this plan, and answers to the two questions below (or "as recommended") | before Task 0 |
| 2 | The word to push the branch and open it as a draft pull request | end of Task 16 |
| 3 | Marking the pull request ready for review | end of Task 17 |

## Questions for the owner

The plan is written for the recommended answer of each. Another answer changes only the tasks named.

**Answered by the owner on 2026-12-06: the recommended answer for each of the two ("As recommended"): 1 (a), 2 (a).**
No task changes. The owner approved the plan with these answers on the same day. Answer 2 (a) is the owner's yes to
the one download on the Mac that Task 0 makes.

1. **The three small things pull request 4 left for the review command.** They are: splitting
   `crates/ctl/src/review_cmd.rs` into parts, the head line of a mapped TV plan's sheet ("One point needs your answer."
   while nothing can be answered), and `--answer ... --yes` not saying that an approval will be held again. None of
   them is a failure rule. Options: (a) they are done here, as Tasks 1 and 2, before anything else; (b) they wait for
   pull request 6. Recommended: (a). The two sentences are wrong today, and the split is a move with no change that
   pull request 6 would otherwise have to make before it adds answers. With (b), Tasks 1 and 2 are dropped.
2. **A download on the Mac.** The build needs Rust 1.100.1 and the three bumped crates, which this Mac does not have.
   Options: (a) the Mac fetches them once (the toolchain with `rustup`, the crates with `cargo fetch --locked`), and
   every task is tested on the Mac as before; (b) nothing is fetched, the tasks are written without a local test run,
   and only CI tests them after the push. Recommended: (a). With (b), Task 0's baseline and every "Run" step become
   one CI run per push, each push needs the owner's word, and a failing test is found a task or more late.

## This plan's rulings

Each is the planner's call where the design is silent or leaves the choice to the builder. "If wrong" is the cost.

- **T35-R1.** `review_cmd.rs` becomes the folder `crates/ctl/src/review_cmd/` with seven files (Task 1). It is a move:
  no sentence, signature or test changes. If wrong: the files are cut at other lines later; nothing the owner sees
  changes.
- **T35-R2.** The sheet's head line counts an identity point that cannot be answered as "cannot be answered yet". A rip
  point still counts as needing an answer, as T32-R4 has it. If wrong: one head line reads differently.
- **T35-R3.** `--answer ... --yes` names the open titles point and the open identity as the guided review does, and
  prints the existing sentence "Accepted. The job will be held again until ... is answered." It still sends the
  approval. If wrong: the owner wanted it refused; that is a one-line change.
- **T35-R4.** The message-code table is `core::robot::lines::message_class`. The line reader keeps the first message
  the table names with its class (`RunSummary.classed`), a scan fails with that class, and a rip fails with it unless
  it is a licence message, which keeps its own event. So a new row needs no other change (Z13). If wrong: a first
  sighting of a new class also needs a line in the drivers.
- **T35-R5.** "Progress" is a `PRGV` line whose three numbers differ from the `PRGV` line before it; the first one
  counts. "Silence" is no line on standard output; standard error does not count, since `makemkvcon` prints its
  robot lines on standard output. If wrong: a run that only repeats one `PRGV` line is called stalled when it is not.
- **T35-R6.** The stall count of a rip starts when the run starts and again at each progress. The share is asked each
  time `stall_timeout_s` passes without progress, not once, so a share that drops later in one long stall is still
  seen. The check runs on the driver's watch thread, so a `cancel` that arrives during it waits for the share's
  answer, at most the 30 s bound. If wrong: a cancel is up to 30 s late in that one case.
- **T35-R7.** The silence rule covers a rip before its final message. After the kill the rip is classed by the share
  check with "read errors" true, so a healthy share gives `MediaReadError`. The phase 2 kill after the final message
  (`exit_wait_min`) is classed the same way for a rip. A scan or a drive listing killed by the exit wait stays
  `Unknown`, since it wrote nothing to staging and spec 10.4's sentence names a rip or copy. If wrong: a scan that
  hangs after its last line needs `retry` where it could have resumed at the next insertion.
- **T35-R8.** More than `read_error_rate` `MSG:2003` lines within any 60 s, by the driver's own clock, marks the drive
  as struggling. Exactly the rate does not. If wrong: the mark comes one line early or late.
- **T35-R9.** A scan that prints no line for `stall_timeout_s` before its final message is killed and shares the one
  retry of the scan past `scan_timeout_min`. A job's drive listing gets the same rule and fails its step as `Unknown`,
  as its other kills do. The design names only the scan; a listing that hangs would hold the disc phase for ever. If
  wrong: a listing slower than 300 s without a line is ended.
- **T35-R10.** For `mkvmerge` any `#GUI#progress` line counts, moved or not, as spec 10.4 words it, and the count
  starts at the run's start. A remux killed this way is classed by `reach` of the staging root and of the library
  root; an extraction by `reach` of the staging root. If wrong: a remux that repeats one percentage for ever is not
  ended.
- **T35-R11.** `ffmpeg`'s passes run with `-nostats`, so they print nothing and cannot take the silence rule (design
  part 17). Each run of step 10a, and the `ffprobe` packets run, gets a ceiling: the longer of `exit_wait_min` and the
  title's own running time. A pass slower than the film plays is taken as stuck. Past the ceiling the run is killed
  and the step is classed by the share check. If wrong: a good pass on a very slow share is killed; the job waits or
  fails `Unknown`, and `retry` runs it again.
- **T35-R12.** "Drive struggling" is kept in the owner thread's memory, never in the job's record. `JobSummary` gains
  `struggling`, a boolean that is always written. It is set at the first mark of a step, stays until that step ends
  however it ends, sends a `job_update` when it changes and writes one `job.log` line when it is set. A restart starts
  with no job marked. If wrong: after a crash the mark is lost until the run stalls again.
- **T35-R13.** `stall_timeout_s`, `exit_wait_min` and `scan_timeout_min` of 0 are settings problems. `read_error_rate`
  may be 0. If wrong: a settings file with a 0 there is refused where it was read before.
- **T35-R14.** A root found unreachable before a step touches it feeds `ShareLost` with a sentence, as CheckSpace
  does. A tool or file error of a step is classed after it: when a root the step uses does not answer, the step's own
  failure event carries `Output` with `ShareUnreachable`; otherwise it stays `Unknown`. This is done for VerifyFile in
  Ripping, Probe, the extraction, step 10a, Decide, Remux, VerifyFile in Remuxing and File. If wrong: a step that
  fails for another reason while a share is also down waits for the share first, and then fails as before.
- **T35-R15.** `refile::rip_state` asks `reach` again before it reports a title folder gone, because Windows reports a
  dropped share as "not found" (`review.md`). No other place needs it: File and Decide ask again already, and a
  deletion that finds nothing deletes nothing. If wrong: one more `reach` per fix-after check.
- **T35-R16.** The 30 s bound is one wrapper, `Bounded`, around the share connector. At most one call per root and
  kind (`reach`, `free_bytes`) runs at a time; a second caller waits for the same answer. A call that has not
  answered after 30 s counts as unreachable, and its thread stays parked until the system gives up. So a share that
  never answers costs at most two parked threads per root. If wrong: those threads live until the engine stops.
- **T35-R17.** "A listing" in the design's part 9.3 is the two listings a step's verdict rests on: the title folder
  after a rip (`mkv_files`) and the library folder Decide reads (`library_facts`). Other file calls on a share (a
  stat, a rename, a delete) keep the system's own time-out. If wrong: such a call on a dead share holds its thread
  until Windows gives up, as today.
- **T35-R18.** The waiting checks use the engine's `Timers`: 1 minute for AwaitingShare, 10 for AwaitingSpace, 60 for
  AwaitingTool and AwaitingMakeMkv. The first check comes one period after the job starts to wait. A timed check is
  the re-check `retry` runs, with no client to answer. If wrong: the first return is up to one period late.
- **T35-R19.** A job that a timed check returns and that waits again before any step of it succeeds is checked half as
  often each time: 1, 2, 4 minutes and so on, up to 60. The count starts again once a step of the job succeeds. This
  is what keeps a share that answers `reach` but refuses writes from ripping one title again every minute. `retry`
  is not slowed. If wrong: a share that drops often brings a job back later than it could.
- **T35-R20.** A job is held in AwaitingTool for `mkvmerge`, `ffprobe` or `ffmpeg` below its minimum, in the states
  where it is held when that tool is missing. Only a version read as below the minimum holds; no version, an
  unreadable one or a version run that fails does not, as the self-test judges them. A tool file is judged once per
  engine run, again when its size or time changes. If wrong: one short version run per tool and engine run that
  nobody needed.
- **T35-R21.** Room is made only on the staging volume: the rips of filed jobs are there. When the short volume is the
  library's and staging is another volume, nothing is deleted. If wrong: nothing; no other data may be deleted.
- **T35-R22.** A filed job's rip may go early when its state is `Filed`, it has a filing day, its staging root is on
  the short volume, its tuning copy is not pending, it is not being filed again and its rip did not go early before.
  The oldest filing goes first; of two with one second, the lower job ID.
- **T35-R23.** The owner thread picks the job, writes the day into its record (`rip_deleted_unix`) and only then
  answers; the asking thread deletes the folder and keeps `replaced\`. So a fix-after that arrives at that moment is
  refused from the record, and no rip is deleted under a re-filing. A folder that a crash or an error left is deleted
  by the next cleanup pass. If wrong: a rip whose deletion failed is refused for fix-after while its files are still
  there for a while.
- **T35-R24.** Only an early deletion writes the day into the record. The day a retention ends is computed from the
  filing day, as the refusal does today. If wrong: nothing the owner sees.
- **T35-R25.** Room is asked for by CheckSpace before a rip, CheckSpace before a remux, and AwaitingSpace's check,
  timed or by `retry`. If wrong: none; these are all the space checks.
- **T35-R26.** `SpaceShort` now carries a sentence that says how much room is missing, so the record, `status` and
  the `waiting` notification show it (design part 9.5). This reverses the final review's N1 of pull request 3, which
  kept the notification at "waiting: space". Sizes are decimal gigabytes with one decimal, the missing amount rounded
  up. If wrong: one notification text.
- **T35-R27.** `secret unset` of a name that is not stored is `ok`. An unknown name is refused, as `secret set`
  refuses it. If wrong: a typing error in a known name is not noticed; `status` shows which secrets are set.
- **T35-R28.** At most 8 review workers run at a time (`review`, `identity_search`, the discard preview, the fix-after
  check, the identity fetch). One more request is refused with a sentence. They are still not joined at stop, since
  each may sit in a file call on a share. If wrong: a ninth request in a row has to be sent again.
- **T35-R29.** A discarded job whose data a pass found gone on every root is left out of later passes of that engine
  run. This is kept in memory; after a restart it is checked once more. If wrong: one more check per restart.
- **T35-R30.** The stand-in tool gains pauses between lines, and nothing else: read errors, a write error and a failed
  title are plain scenario text, silence until killed is `hang_after_line`, and the fake shares already stop
  answering, block and come back. They gain free space that changes after a number of reads.

### New sentences

The sheet (`core`):

1. `This job's rip was deleted on <day month> to make room for another disc, so the job cannot be filed again. To
   change it, rip the disc again (rip-again).`

The terminal (`lazymkvctl`):

2. `invalid choice: '<action>' (choose from 'set', 'unset')`

The engine's refusals:

3. `job <id>'s rip was deleted on YYYY-MM-DD to make room for another job: to change the job, rip the disc again
   (rip-again)`
4. `the engine is working on 8 review requests already; ask again in a moment`
5. `<key> is 0: it must be at least 1` (a settings problem, written in `core`)

The job's message, shown by `status` and sent with `waiting` or `failed`:

6. `makemkvcon printed no line for exit_wait_min and was killed: process did not exit`
7. `makemkvcon did not exit within exit_wait_min of its final message and was killed: process did not exit` (a rip)
8. `makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the rip was ended`
9. `the scan printed no line for stall_timeout_s and was killed`; the second kill of one scan adds ` twice` when both
   kills were the same, and otherwise reads `<second kill's sentence>, after one retry`
10. `makemkvcon printed no line of the drive listing for stall_timeout_s and was killed`
11. `mkvmerge printed no progress line for stall_timeout_s and was killed`
12. `<program> did not finish within <n> s and was killed`
13. `<root> does not answer (<why>)`, added after `; ` to the sentence of a step that failed while that root was down
14. The four sentences of Decide, Remux and File about a library share that does not answer keep their words up to the
    last comma. Their tails become: `and the job decides again once the share answers` (both of Decide's),
    `and it runs once the share answers` (Remux), `and the job files it once the share answers` (File).
15. `<root> needs <n> GB more room (<needed> GB needed, <free> GB free)`
16. `<tool> is version <version>, below the minimum <minimum>` (the self-test's words)
17. `<root> did not answer within <n> s`

`job.log` and `engine.log`:

18. `cleanup: <id>: its rip is deleted early to make room for job <other>` (`engine.log` and both jobs' `job.log`)
19. `cleanup: <id>: its rip could not be deleted early: <error>` (the same three places)
20. `<key>: the drive is struggling: no progress for stall_timeout_s`
21. `<key>: the drive is struggling: more than <rate> read errors in a minute`

## Where each part of the design is built

| The design (part 13, item 5, and what earlier pull requests left) | Task | The test that pins it |
|---|---|---|
| The message-code table (9.1, 12) | 3 | `every_row_of_the_message_table_is_a_licence_code_today` |
| A rip that stops making progress (9.2) | 7, 9 | `a_stalled_rip_with_the_share_lost_waits_in_awaiting_share` |
| A rip that goes silent (9.2, Z14) | 7, 9 | `a_silent_rip_is_killed_and_fails_as_media_read_error_with_no_eject` |
| Read errors (9.2) | 7, 9 | `read_errors_with_a_failed_title_fail_the_job_as_media_read_error` |
| A silent scan (9.2) | 7, 9 | `a_silent_scan_is_retried_once_and_the_job_goes_on` |
| `mkvmerge` without progress (9.2) | 8, 10 | `a_remux_without_a_progress_line_is_killed_after_the_stall_limit` |
| `ffmpeg`'s ceiling (17) | 8 | `a_pass_past_its_ceiling_is_killed_and_says_so` |
| "Drive struggling" (9.2, 11, Z15) | 4, 9 | `a_stalled_rip_with_the_share_healthy_shows_struggling_and_is_filed` |
| Share loss in any step (9.3) | 10 | `a_library_share_lost_during_decide_waits_in_awaiting_share_and_writes_nothing` |
| The share call bound (9.3, Z16) | 6 | `a_call_that_never_returns_is_unreachable_after_the_limit` |
| Waits that end by themselves (9.4) | 11 | `a_job_waiting_for_the_share_returns_by_itself_when_the_share_is_back` |
| The tool-minimum hold (9.4) | 12 | `a_job_is_held_for_a_tool_below_its_minimum` |
| Deletion when space is short (9.5) | 4, 13 | `a_rip_short_of_room_deletes_the_oldest_filed_rip_and_goes_on` |
| An early deletion's day (`fix-after.md`) | 4, 13 | `the_sheet_of_a_job_whose_rip_went_early_names_the_day` |
| `secret unset` (11) | 14 | `secret_unset_removes_a_stored_secret_and_the_snapshot_shows_it_unset` |
| The stand-ins' new faults (14.1) | 5 | `a_response_pauses_after_the_lines_it_names` |
| "Not found" on a lost share (`review.md`) | 10 | `a_rip_folder_that_reads_as_missing_on_a_lost_share_is_unanswered` |
| The review workers' bound, a discarded job done (`review.md`) | 15 | `the_ninth_review_request_is_refused` |
| The review command's leftovers | 1, 2 | `a_mapped_tv_plans_head_line_says_its_point_cannot_be_answered_yet` |
| The ending: no command given (13 item 5) | 16 | `a_share_dropped_mid_rip_and_back_files_with_no_command` |

## Review Focus

1. A share that answers `reach` but refuses every write, or that drops and returns again and again: the job must not
   rip one title every minute for ever or send a notification pair a minute. Tests in Task 11 (T35-R19).
2. A share call that never returns while the engine is asked to stop, while a rip is cancelled, or while several jobs
   ask at once: the engine stops, the cancel is honoured, and no more than one call per root waits. Tests in Tasks 6
   and 7.
3. A restart at a bad moment: after a rip was marked for early deletion and before its folder went, while a job was
   marked struggling, and while a job waited with a timer running. The folder goes at the next pass, no job starts
   marked, and the timer is started again. Tests in Tasks 9, 11 and 13.
4. Room asked for while the only candidates are jobs that must keep their rips: a job being filed again, one with a
   pending tuning copy, a held, failed, waiting or running job, a job on another volume, a `replaced\` folder. None is
   touched, and the asking job waits with the missing amount named. Tests in Task 13.
5. Limits at their edges: a setting of 0, exactly `read_error_rate` read errors, a run that prints only read errors for
   longer than `exit_wait_min`, `mkvmerge`'s first progress line coming late but inside the limit. Tests in Tasks 4, 7
   and 8.

---

Branch `phase-3-failures` from this plan's commit, which sits on `origin/main` at `6995b8c`.

What reading the code found, for every task:

- The tool drivers are in `crates/tools` (`makemkv.rs`, `mkvmerge.rs`, `ffmpeg.rs`, `ffprobe.rs`, `record.rs`), not in
  `crates/clients`. `run_makemkv` already has a watch thread that checks every 20 ms for the cancel, the exit wait and
  the scan's limit, and names its kill (`Kill`). `Limits` is built by `Limits::from_settings`; tests replace it
  (`EngineConfig.limits_override`, which `Harness::start` sets to 10 s for each limit). `stall_timeout_s` and
  `read_error_rate` are read nowhere yet.
- `core::robot::lines::LineReader` parses each line. It reads `PRGV` as `total / max`, sets a flag for `MSG:2003` and
  `MSG:2019`, and knows the licence codes (`LICENCE_CODES`). `core::job::classify_title_failure` already takes "read
  errors" true for a stalled read and a process that did not exit.
- The reducer takes `ShareLost` and `SpaceShort` in every working state, sends a failure of class `Output` to
  AwaitingShare or AwaitingSpace, and returns from each waiting state on its event. Today `ShareBack`, `SpaceFreed`
  and `ToolFound` are fed only through `CheckEnv::recheck` (`crates/engine/src/selftest.rs`), which `retry` queues as
  `CheckWork::Recheck`; checks run one at a time and each answers a client.
- `JobSummary` (`crates/core/src/ipc.rs`) is built from the record alone at three places: `Owner::publish`,
  `ipc_server::snapshot_jobs` and `ipc_server::history_page`. `status` and `watch` print the engine's lines as they
  come, so a new summary field needs no change in `lazymkvctl`.
- The file-phase steps (`crates/engine/src/steps.rs`) ask `reach` of a library root before they touch it and fail as
  `Unknown` with a sentence that tells the owner to retry. `space_result` drops a `SpaceShort`'s sentence. The space
  checks (`crates/engine/src/space.rs`) return `(Event, Option<String>)` and know the free and needed bytes.
- The cleanup pass (`crates/engine/src/cleanup.rs`, `run_pass`) works from a copy of the records that the owner makes
  when the pass starts, leaves out a job being filed again (`left_out_of_cleanup`), and logs to `engine.log` only.
  `delete_staging_but_replaced` deletes a job's staging folder and keeps `replaced\`.
- `SecretStore` (`crates/platform/src/lib.rs`) has `get` and `set`. The Windows store's `remove` is compiled for tests
  only. `MemorySecrets` is the fake.
- The stand-in tool (`crates/fake-tools/src/scenario.rs`) replays a response's lines at once; `hang_after_line` then
  sleeps until killed. `FakeShares` has `set_reach`, `set_reach_after`, `stall`, `set_free` and `set_free_error`.
  `ManualTimers` (`crates/engine/src/testkit.rs`) has `fire_all`, `fire_lasting` and `pending`.
- The self-test runs each tool's version (`selftest::tool_version`) and judges it (`toolver::standing`). The scenario
  `movie-direct-old-tools` answers with versions below the minimum.

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-06-phase-3-pr5-failures/progress.md` (git-ignored ledger)

- [ ] **Step 1: Check the base.** `git fetch origin`, then `git merge-base --is-ancestor 6995b8c HEAD` exits 0. If
  `origin/main` has moved, merge it in (a merge, so no commit is re-dated) and say so in the ledger.
- [ ] **Step 2: The toolchain** (question 2, answer (a)). `rustup toolchain install 1.100.1` and
  `CARGO fetch --locked`, each once, with the network. Every later command runs offline again.
- [ ] **Step 3: Baseline.** Run the whole run of Global Constraints. Expected: about 3990 passed, 0 failed, 5 ignored
  (pull request 4's head had 3991 on macOS in CI). Write the three numbers to the ledger as N0, with the owner's
  answers to the two questions.

### Task 1: `review_cmd.rs` in seven parts

**Files:**
- Delete: `crates/ctl/src/review_cmd.rs`
- Create: `crates/ctl/src/review_cmd/mod.rs`, `peer.rs`, `guided.rs`, `identity.rs`, `one_line.rs`, `discard.rs`,
  `tests.rs`

**Interfaces:**
- Produces: the same items under the same names, so `crates/ctl/src/lib.rs` keeps `mod review_cmd;` and its calls of
  `review_cmd::run` and `review_cmd::discard`. What each file holds:
  - `mod.rs`: the sentences, `Options`, `options`, `run`, `Session` and what every mode uses (`filed`, `print_sheet`,
    `sheet_only`, `read_line`, `send`, `nothing_changed`, `unanswered_points`, `unanswered_collisions`, `full_id`,
    `in_document_order`, `not_wanted_keys`).
  - `peer.rs`: `Peer`, `Failure`, `unreadable`.
  - `guided.rs`: `guided`, `only_discard`, `questions`, `title_line`, `ask_item`, `ask_cut_name`, `confirm_replace`,
    `ask_file_it`.
  - `identity.rs`: `SEARCH_ROWS`, `TV_ROW`, `TMDB_SILENT`, `Identified`, `Asked`, `asks_identity`, `ask_identity`,
    `search`, `movie_id`.
  - `one_line.rs`: `on_the_command_line`, `refuse_given`, `print_answers`, `answer_text`, `titled`, `one_line`,
    `approval`.
  - `discard.rs`: `discard`, `discard_job`, `confirm_discard`, `gigabytes`, and `Session::discard`.
  - `tests.rs`: the test module as it is.
- An item moves with its doc comment. Visibility widens only to `pub(super)`, and only where the compiler asks.

- [ ] **Step 1: Count.** `CARGO test -p lazymkv-ctl --locked --offline review_cmd 2>&1 | tail -3`. Write the number of
  tests to the ledger (77 at `6995b8c`).
- [ ] **Step 2: Move the code.** No line of a function body, sentence or test changes.
- [ ] **Step 3: Run** the same command. Expected: the same number, all passing. Then
  `CARGO clippy -p lazymkv-ctl --locked --offline --all-targets -- -D warnings`. Expected: no warning.
- [ ] **Step 4: Commit** `ctl: review_cmd in seven files, with no change in what it does`.

### Task 2: Two sentences of the review that were wrong

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`render`), `crates/ctl/src/review_cmd/one_line.rs`
- Test: `crates/core/src/review_doc.rs`, `crates/ctl/src/review_cmd/tests.rs`

**Interfaces:**
- `render`'s count of points that wait: a point waits when the job can only be discarded, when it is a titles point
  that is not answerable, or when it is an identity point that is not answerable (T35-R2).
- `on_the_command_line` passes `send` the points `unanswered_points` names together with `unanswered_collisions`, as
  `guided` does (T35-R3).

- [ ] **Step 1: Write the failing tests.**
  - `a_mapped_tv_plans_head_line_says_its_point_cannot_be_answered_yet`: a held TV plan above the threshold whose only
    open point is its identity. `render`'s head line is `One point is open and cannot be answered yet.`
  - `a_rip_point_still_counts_as_needing_an_answer`: a film held with `ReviewReason::ReadErrors` only. The head
    line is `One point needs your answer.`
  - `the_one_line_form_says_an_approval_will_be_held_again_for_open_titles`: `titles_doc()` with
    `--answer "sub 9=keep" --yes` and an `ok` from the peer. Standard output ends with the line `guided` prints for
    the same document when the titles are left open: `Accepted. The job will be held again until ... is answered.`
    with the same words between. One `review_action` was sent.
  - `the_one_line_form_with_nothing_left_open_says_queued_to_file`: unchanged output, `ACCEPTED`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_doc` and
  `CARGO test -p lazymkv-ctl --locked --offline review_cmd`. Expected: the first and third FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** both again, then the goldens: `CARGO test -p lazymkv-core --locked --offline golden`. Expected:
  PASS. A golden whose head line changes is a TV plan's; update it by hand and name it in the ledger.
- [ ] **Step 5: Commit** `review: the head line of a mapped TV plan, and --yes says when the job is held again`.

### Task 3: The message-code table, and what the line reader tells the driver

**Files:**
- Modify: `crates/core/src/robot/lines.rs`, `crates/tools/src/makemkv.rs` (`scan`, `rip_outcome`, the line callback
  of `run_makemkv`)
- Test: both files' unit tests

**Interfaces:**
- Produces, in `core::robot::lines`:
  - `pub const MESSAGE_CLASSES: [(u32, FailureClass); 5]`: 5021, 5050, 5052, 5055 and 5095, each `Licence`.
  - `pub fn message_class(code: u32) -> Option<FailureClass>`.
  - `RunSummary.classed: Option<(FailureClass, Message)>`: the first message whose code the table names.
    `RunSummary.licence` stays, and is Some exactly when that class is `Licence`.
  - `LineEvent::Progress { fraction: f64, moved: bool }` (T35-R5), and `LineEvent::ReadError`, one per `MSG:2003`.
- In `crates/tools`: `scan` fails with `classed`'s class and text. `rip_outcome` keeps `RipOutcome::Licence` for a
  licence message and gives `Failed` with the class for any other classed message, checked right after the licence
  (T35-R4). The line callback ignores `moved` and `ReadError` until Task 7.

- [ ] **Step 1: Write the failing tests.** In `lines.rs`:
  - `every_row_of_the_message_table_is_a_licence_code_today`: the table's codes are `LICENCE_CODES`, each `Licence`.
  - `a_code_outside_the_table_has_no_class`: 2003, 2019, 5003 and 0 give None.
  - `the_first_classed_message_is_kept_with_its_class`: two licence lines; `classed` holds the first, and `licence`
    the same message.
  - `a_prgv_line_with_the_numbers_of_the_one_before_has_not_moved`: `PRGV:1,2,10` gives `moved` true; the same line
    again false; `PRGV:2,2,10` true.
  - `every_2003_line_gives_a_read_error_event`: three `MSG:2003` lines give three events, and `read_errors` is true.
  In `makemkv.rs`: `a_classed_message_of_another_class_fails_the_title_with_it`: `rip_outcome` with a summary made by
  hand whose `classed` is `(DriveIncapable, <message>)` gives `Failed` with that class and the message's text.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline robot::lines` and
  `CARGO test -p lazymkv-tools --locked --offline makemkv`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-tools -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `core: the table of MakeMKV message classes, and progress that moved`.

### Task 4: The record's day, the summary's mark, the sheet's sentence and three settings

**Files:**
- Modify: `crates/core/src/record.rs`, `crates/core/src/ipc.rs`, `crates/core/src/review_doc.rs`,
  `crates/core/src/settings.rs`, `crates/engine/src/refile.rs` (`RipState`, `rip_state`),
  `crates/engine/src/ipc_server.rs` (sentence 3), `crates/engine/src/owner.rs` (where a `refinalise` is refused for
  its rip's state)
- Test: the four `core` files' unit tests, the review document's goldens, `crates/engine/src/refile.rs`

**Interfaces:**
- Produces:
  - `JobRecord.rip_deleted_unix: Option<u64>`, declared after `tuning_copy`, with
    `#[serde(default, skip_serializing_if = "Option::is_none")]`: the second the job's rip was given up for room.
  - `JobSummary.struggling: bool`, the last field, always written. `job_summary` gives false (T35-R12).
  - `RipCheck::DeletedEarly { on_unix: u64 }`, for which `cannot_refile` gives sentence 1 with `day_month`.
  - `RipState::DeletedEarly { on_unix: u64 }`: `rip_state` gives it, before any share is asked, when the record's
    `rip_deleted_unix` is set, and `check` maps it to `RipCheck::DeletedEarly`. The owner refuses a `refinalise` for
    it with `ipc_server::rip_deleted_early(id: &str, on_unix: u64) -> String`, sentence 3 with the day in UTC. Task 13
    is what sets the record's field.
  - `Settings::validate` adds sentence 5 for a 0 in `stall_timeout_s`, `exit_wait_min` or `scan_timeout_min`
    (T35-R13).

- [ ] **Step 1: Write the failing tests.**
  - `a_record_without_rip_deleted_unix_reads_and_writes_as_before`: a record's JSON from before this change reads,
    and writes the same bytes; with the field set it writes `"rip_deleted_unix":<n>` and reads back.
  - `the_summary_of_a_record_is_never_struggling`, and `the_summary_writes_struggling_as_its_last_key`.
  - `a_filed_job_whose_rip_went_early_says_the_day`: a document built with `RipCheck::DeletedEarly` has sentence 1 as
    `cannot_refile`, and its sheet prints it.
  - `a_watchdog_setting_of_0_is_a_problem`: each of the three keys at 0 gives one problem with sentence 5;
    `read_error_rate` 0 gives none.
  - In `refile.rs`: `a_record_marked_as_deleted_early_is_deleted_early_and_no_share_is_asked`: the fake shares count
    no `reach`, and the title folders are still there.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Every literal `JobSummary` and every match on `RipCheck` or `RipState` in the workspace
  takes the new field or arm.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `core: the day a rip went early, the struggling mark, and watchdog settings above 0`.

### Task 5: Limits, stand-ins and the harness for what follows

**Files:**
- Modify: `crates/tools/src/record.rs` (`Limits`), `crates/fake-tools/src/scenario.rs`,
  `crates/fake-tools/src/main.rs`, `crates/platform/src/fakes.rs` (`FakeShares`), `crates/engine/src/testkit.rs`
- Create, under `corpus/scenarios/`, each laid over `movie-direct`: `movie-direct-rip-stall`,
  `movie-direct-read-errors`, `movie-direct-read-errors-slow`, `movie-direct-write-error`, `movie-direct-remux-slow`,
  `movie-direct-two-subs-extract-hang`
- Test: `crates/fake-tools/tests/replay.rs`, `crates/platform/src/fakes.rs`, `crates/tools/src/record.rs`

**Interfaces:**
- Produces:
  - `Limits.stall: Duration` (`stall_timeout_s` seconds) and `Limits.read_error_rate: u32`, both from
    `Limits::from_settings`. Nothing reads them before Task 7.
  - `Response.pauses: Vec<Pause>`, `Pause { after_line: usize, ms: u64 }`: the stand-in sleeps `ms` once it has
    printed `after_line` lines of standard output (0: before the first). Several pauses are taken in order (T35-R30).
  - `FakeShares::set_free_after(&self, root: &str, reads: usize, bytes: u64)`: the next `reads` calls of `free_bytes`
    answer as before; every later one answers `bytes`.
  - `Harness::set_limits(&self, limits: Limits)`: the limits the next start passes, so a test calls it and then
    `restart()` before it inserts a disc. The harness's own limits gain `stall` 10 s and `read_error_rate` 20.
- The scenarios, every value made up:
  - `movie-direct-rip-stall`: the rip prints its first lines and a `PRGV` line, then the same `PRGV` line five times
    with a pause of 500 ms before each, then goes on as `movie-direct`'s rip and saves the title.
  - `movie-direct-read-errors`: the rip prints 25 `MSG:2003` lines at once, then `MSG:5003`, a final `MSG:5037`, and
    exits 1 with no file.
  - `movie-direct-read-errors-slow`: 30 `MSG:2003` lines with 100 ms before each, then the same ending.
  - `movie-direct-write-error`: the rip prints one `MSG:2019`, then `MSG:5003` and the final message, and exits 1.
  - `movie-direct-remux-slow`: the remux prints `#GUI#progress 10%`, pauses 500 ms five times with a progress line
    after each, then ends as `movie-direct`'s remux.
  - `movie-direct-two-subs-extract-hang`: laid over `movie-direct-two-subs`; the extraction prints nothing and hangs.
  - Kept as they are and used later: `movie-direct-hang` (a rip that goes silent), `movie-direct-scan-hang`,
    `movie-direct-listing-hang`, `movie-direct-remux-hang`.

- [ ] **Step 1: Write the failing tests.**
  - `replay.rs`: `a_response_pauses_after_the_lines_it_names`: a response of three lines with a pause of 300 ms after
    line 1. The first line is read before 300 ms have passed since the start, and the run takes at least 300 ms.
  - `fakes.rs`: `free_space_changes_after_the_reads_it_was_given`.
  - `record.rs`: `limits_from_settings_are_120s_30min_30min_10s` also checks `stall` 300 s and `read_error_rate` 20.
  - `crates/dev/tests/clone_values.rs`'s `no_scenario_holds_a_clone_value` must pass with the new folders.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test replay` and
  `CARGO test -p lazymkv-platform -p lazymkv-tools --locked --offline`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, and write the six folders.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `stand-ins: pauses, read errors, a write error, and free space that changes`.

### Task 6: Every share call answers within 30 s

**Files:**
- Create: `crates/platform/src/bounded.rs`
- Modify: `crates/platform/src/lib.rs` (the module and its exports), `crates/engine/src/native.rs` (where
  `share_connector` is called), `crates/engine/src/testkit.rs`, `crates/tools/src/makemkv.rs` and
  `crates/engine/src/steps.rs` (`mkv_files`), `crates/engine/src/file_phase.rs` (`library_facts`)
- Test: `crates/platform/src/bounded.rs`, `crates/fake-tools/tests/engine_failures.rs` (new file)

**Interfaces:**
- Produces, in `lazymkv_platform`:
  - `pub const SHARE_CALL_LIMIT: Duration` = 30 s.
  - `pub struct Bounded`, `Bounded::new(inner: Arc<dyn ShareConnector>, limit: Duration) -> Bounded`, with
    `impl ShareConnector`: `reach` and `free_bytes` run on a thread of their own. No answer within `limit` is
    `Reach::Unreachable` with sentence 17, or an `io::Error` of kind `TimedOut` with the same text. While a call of
    one root and kind has not returned, another caller of it waits for that call's answer, up to `limit`, and starts
    none (T35-R16). `volume` and `access` go straight through.
  - `pub fn within<T: Send + 'static>(limit: Duration, call: impl FnOnce() -> T + Send + 'static) -> Option<T>`:
    `call`'s value, or None when it has not returned in time.
- The native engine wraps its connector in `Bounded::new(.., SHARE_CALL_LIMIT)`. `Harness::set_share_limit(&self,
  limit: Duration)` makes the next start wrap the fake shares the same way; `Harness::shares` still gives the fake.
- `mkv_files` (both) and `library_facts` list through `within(SHARE_CALL_LIMIT, ..)`; None is an error whose text is
  `<folder> did not answer within 30 s` (T35-R17).

- [ ] **Step 1: Write the failing tests.** In `bounded.rs`, over `FakeShares` with a limit of 200 ms:
  - `a_call_that_answers_in_time_is_passed_through` (reach, free bytes, and an unreachable answer with its text).
  - `a_call_that_never_returns_is_unreachable_after_the_limit`: `stall` on the root; `reach` gives sentence 17.
  - `free_bytes_that_never_returns_is_a_timed_out_error`.
  - `a_second_caller_waits_for_the_same_call_and_starts_no_other`: two threads ask a stalled root; the fake counts
    one `reach`, and both get sentence 17.
  - `a_root_answers_again_once_its_slow_call_ended`: the gate is released; the next `reach` is `Reachable`.
  - `another_root_is_not_held_by_a_stalled_one`, and `volume_and_access_never_wait`.
  - `within_gives_the_value_or_none`.
  In `engine_failures.rs`: `a_reach_that_never_returns_waits_in_awaiting_share_after_the_limit`: `set_share_limit`
  300 ms, the staging root stalled before the disc goes in; the job is in AwaitingShare, and its message is sentence
  17 after `<root> is unreachable: `. `the_engine_stops_while_a_share_call_never_returns`: the same, then the harness
  is dropped; the test ends.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-platform --locked --offline bounded`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `platform: a share call that does not answer in 30 s counts as unreachable`.

### Task 7: The watchdogs of `makemkvcon`

**Files:**
- Modify: `crates/tools/src/makemkv.rs`
- Test: `crates/tools/src/makemkv.rs` (unit), `crates/fake-tools/tests/makemkv_driver.rs`

**Interfaces:**
- Consumes: `Limits.stall`, `Limits.read_error_rate`, `Limits.exit_wait`, `LineEvent::Progress { moved, .. }`,
  `LineEvent::ReadError`, the scenarios of Task 5.
- Produces:
  - `pub enum Struggle { NoProgress, ReadErrors }`.
  - `pub struct RipWatch<'a> { pub staging: &'a (dyn Fn() -> StagingHealth + Sync), pub struggling: &'a (dyn
    Fn(Struggle) + Sync) }`. `rip` takes `watch: &RipWatch` in place of `staging`.
  - `Kill` gains `Silence` (a rip without a line for `exit_wait`), `NoLine` (a scan or listing without a line for
    `stall`) and `ShareLost` (a rip without progress whose staging share does not answer).
  - `pub const RIP_SILENT`, `RIP_SHARE_LOST`, `SCAN_SILENT`, `LISTING_SILENT`: sentences 6, 8, 9 and 10. Sentence 7 is
    `EXIT_WAIT_PASSED` followed by `: process did not exit`.
- The rules, all in `run_makemkv`'s watch thread and line callback, before the call's final message only:
  - A rip: each time `stall` passes since the start or the last moved `PRGV`, `watch.staging()` is asked. Not healthy:
    the run is killed as `ShareLost`. Healthy: `watch.struggling(NoProgress)`, and the count starts again (T35-R6).
  - A rip: `exit_wait` without a line of standard output kills it as `Silence`. Every line starts the count again, a
    `MSG:2003` line included (Z14).
  - A rip: more than `read_error_rate` `ReadError` events within 60 s give `watch.struggling(ReadErrors)` (T35-R8).
  - A scan or a drive listing: `stall` without a line kills it as `NoLine` (T35-R9).
- `rip_outcome`: `ShareLost` is `Failed` with `Output` and `ShareUnreachable`, sentence 8. `Silence` and `ExitWait`
  are `Failed` with `classify_title_failure(share healthy, out of space, the summary's write error, true)` and
  sentence 6 or 7 (T35-R7). `scan` gives `Failed` with `Unknown` and `SCAN_SILENT` for `NoLine`; `list_drives`
  reports the kill as it reports its others.

- [ ] **Step 1: Write the failing tests** in `makemkv_driver.rs`, each with `limits.stall` or `limits.exit_wait` set
  on the test's own `Limits`:
  - `a_rip_without_progress_and_a_healthy_share_is_marked_struggling_and_goes_on`: `movie-direct-rip-stall`, `stall`
    100 ms. `struggling` was called with `NoProgress`, never with `ReadErrors`, and the outcome is `Ripped`.
  - `a_rip_without_progress_and_a_lost_share_is_ended_as_output`: the same, `staging` answering not healthy. The
    outcome is `Failed` with `Output` and `ShareUnreachable`, the message is `RIP_SHARE_LOST`, and the stand-in was
    killed (no exit code).
  - `a_silent_rip_is_killed_after_the_exit_wait_and_fails_as_media_read_error`: `movie-direct-hang`, `exit_wait` 300
    ms, `stall` 10 s. `Failed` with `MediaReadError` and `RIP_SILENT`.
  - `a_silent_rip_with_the_share_lost_fails_as_output`.
  - `a_rip_that_does_not_exit_within_the_exit_wait_is_killed_and_fails_saying_so` (there today): now
    `MediaReadError`, and its message ends with `: process did not exit`.
  - `more_read_errors_in_a_minute_than_the_rate_mark_the_drive_struggling`: `movie-direct-read-errors`, rate 20.
    `struggling(ReadErrors)` was called, and the outcome is `Failed` with `MediaReadError`.
  - `read_errors_at_the_rate_do_not_mark_it`: the same with rate 25; `struggling` was never called.
  - `a_rip_that_keeps_printing_read_errors_is_never_killed_as_silent`: `movie-direct-read-errors-slow`, `exit_wait`
    1 s. The run ended by itself with its exit code, after more than 1 s.
  - `a_write_error_fails_the_title_as_output`: `movie-direct-write-error`; `Output` with `WriteError`.
  - `a_silent_scan_is_killed_after_the_stall_limit`: `movie-direct-scan-hang`, `stall` 300 ms, the scan's limit 10 s.
    `Failed` with `Unknown` and `SCAN_SILENT`.
  - `a_silent_job_listing_is_killed_after_the_stall_limit`: `movie-direct-listing-hang`, no limit given; the kill is
    `NoLine`.
  - `a_cancel_during_the_share_check_ends_the_rip_as_cancelled`: `staging` blocks 300 ms; the cancel is raised
    meanwhile; the outcome is `CANCELLED`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test makemkv_driver`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** The engine's one call of `rip` passes a `RipWatch` whose `struggling` does nothing until
  Task 9.
- [ ] **Step 4: Run** the whole run. Expected: PASS, except the whole-job tests that pin the old class of a rip
  killed by the exit wait; change those to `MediaReadError` and name them in the ledger.
- [ ] **Step 5: Commit** `tools: makemkvcon's stall, silence and read-error rules`.

### Task 8: `mkvmerge` without progress, and a ceiling for `ffmpeg`

**Files:**
- Modify: `crates/tools/src/mkvmerge.rs` (`run_gui`), `crates/tools/src/ffmpeg.rs` (`run_ffmpeg`),
  `crates/tools/src/ffprobe.rs` (`packets`), `crates/engine/src/step10a.rs` and `crates/engine/src/step10.rs` (the
  callers)
- Test: `crates/fake-tools/tests/mkvmerge_ffprobe_driver.rs`, `crates/fake-tools/tests/ffmpeg_driver.rs`,
  `crates/tools/src/ffmpeg.rs`

**Interfaces:**
- Produces:
  - `pub const STALLED: &str` in `mkvmerge`: sentence 11. `remux` and `extract` give it as their `Err` text when
    `limits.stall` passed since the start or the last `#GUI#progress` line and the run was killed (T35-R10). The pause
    after a kill is taken as after any kill.
  - `pub fn pass_ceiling(limits: &Limits, title_seconds: u64) -> Duration`: the longer of `limits.exit_wait` and
    `title_seconds` (T35-R11).
  - `run_ffmpeg(ctx, program, args, out, cwd, ceiling: Duration)` and `packets(ctx, program, args, out, ceiling:
    Duration)`: past the ceiling the run is killed and the `Err` text is sentence 12, with the program's file stem.
- The engine passes `pass_ceiling(limits, the scan title's seconds)` to every run of step 10a and to the packets run.

- [ ] **Step 1: Write the failing tests.**
  - `a_remux_without_a_progress_line_is_killed_after_the_stall_limit`: `movie-direct-remux-hang`, `stall` 300 ms;
    `Err(STALLED)`.
  - `a_remux_that_keeps_printing_progress_is_not_killed`: `movie-direct-remux-slow`, `stall` 5 s; `Ok`, after more
    than 2 s.
  - `an_extraction_without_a_progress_line_is_killed_after_the_stall_limit`.
  - `a_cancelled_remux_is_cancelled_and_not_stalled`.
  - `a_pass_past_its_ceiling_is_killed_and_says_so`: a hanging `ffmpeg` stand-in, ceiling 1 s; the text is
    `ffmpeg did not finish within 1 s and was killed`.
  - `the_ceiling_is_the_longer_of_the_exit_wait_and_the_title`: 1800 s and 7000 s give 7000 s; 1800 s and 600 s give
    1800 s.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test mkvmerge_ffprobe_driver --test
  ffmpeg_driver`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `tools: mkvmerge is ended without progress, and ffmpeg's passes have a ceiling`.

### Task 9: The engine shows a struggling drive and retries a silent scan

**Files:**
- Modify: `crates/engine/src/owner.rs` (`Msg`, the owner's fields, `publish`, `snapshot`, `on_step_done`, the start
  that builds `RealSteps`), `crates/engine/src/ipc_server.rs` (`snapshot_jobs`, `history_page`),
  `crates/engine/src/steps.rs` (`RealSteps`, `rip_title`, `run_scan`)
- Test: `crates/fake-tools/tests/engine_failures.rs`, `crates/fake-tools/tests/engine_restart.rs`

**Interfaces:**
- Consumes: `RipWatch`, `Struggle`, `SCAN_SILENT`, `JobSummary.struggling`, `Harness::set_limits`.
- Produces:
  - `Msg::Struggling { job: String }`, sent by a closure `RealSteps` holds; the owner keeps the marked jobs in a set,
    gives every summary it builds the mark, and sends `job_update` when a job's mark changes. `on_step_done` and a
    cancelled or dropped worker clear it (T35-R12).
  - `rip_title` passes a `RipWatch` whose `struggling` writes sentence 20 or 21 to `job.log`, once per kind and run,
    and sends the message.
  - `run_scan`: a scan that ended with `SCAN_SILENT` takes the one retry, like `SCAN_PAST_LIMIT`. The second kill's
    message follows sentence 9.

- [ ] **Step 1: Write the failing tests** in `engine_failures.rs`, with `set_limits` giving `stall` 100 ms or
  `exit_wait` 300 ms as each needs:
  - `a_stalled_rip_with_the_share_healthy_shows_struggling_and_is_filed`: `movie-direct-rip-stall`. A `job_update`
    with `struggling` true arrives while the state is `Ripping`; a later one has it false; the job is `Filed`;
    `job.log` holds sentence 20 once; no notification names it.
  - `a_stalled_rip_with_the_share_lost_waits_in_awaiting_share`: the same, the staging root made unreachable when the
    rip starts (`h.on_spawn`). The state is AwaitingShare returning to `Ripping`, and the message is sentence 8.
  - `read_errors_with_a_failed_title_fail_the_job_as_media_read_error`: `movie-direct-read-errors`. `Failed` with
    `MediaReadError` from `Ripping`; `job.log` holds sentence 21; the `failed` notification ends with
    `; try the other drive`.
  - `a_silent_rip_is_killed_and_fails_as_media_read_error_with_no_eject`: `movie-direct-hang`. The message is
    sentence 6, and the fake ejector was not called.
  - `a_write_error_waits_in_awaiting_share`: `movie-direct-write-error`.
  - `a_silent_scan_is_retried_once_and_the_job_goes_on`: `movie-direct-scan-hang`, `stall` 300 ms. `job.log` holds
    the retry line with sentence 9, and the job is `Filed`.
  - `the_mark_is_cleared_when_the_rip_is_cancelled`: `cancel` during the stall; the next `job_update` has it false.
  - In `engine_restart.rs`: `a_restart_starts_with_no_job_struggling`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_failures`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a struggling drive is shown, and a silent scan is retried once`.

### Task 10: A share lost in any step waits for the share

**Files:**
- Modify: `crates/engine/src/steps.rs` (`verify_rip`, `probe`, `extract_subtitle_evidence`, `unit_result`, `decide`,
  `remux`, `verify_partial`, `file`), `crates/engine/src/refile.rs` (`rip_state`)
- Test: `crates/fake-tools/tests/engine_file_phase.rs`, `engine_ipc.rs`, `engine_restart.rs`, `engine_failures.rs`,
  `crates/engine/src/refile.rs`

**Interfaces:**
- Consumes: `mkvmerge::STALLED`, sentences 11 to 14.
- Produces, in `steps.rs`:
  - `fn lost_root(&self, roots: &[Option<&str>]) -> Option<String>`: `reach` of each root that is set, in order;
    sentence 13 for the first that does not answer.
  - `fn share_or_unknown(&self, failed: fn(Failure) -> Event, roots: &[Option<&str>], message: String) ->
    StepResult`: with a lost root, `failed` of `Output` with `ShareUnreachable` and `<message>; <sentence 13>`;
    otherwise `unknown(failed, message)` (T35-R14).
- The changes:
  - Decide's two `reach` answers, Remux's and File's feed `Event::ShareLost` with the sentences of 14.
  - A tool error, a kill by `STALLED` or by the ceiling, and a file error go through `share_or_unknown`: staging for
    VerifyFile in Ripping, Probe, the extraction and step 10a's runs (`unit_result`'s `Failed`); staging and the
    library root for Remux; the library root for VerifyFile in Remuxing and for File's metadata errors.
  - A cancel stays `CANCELLED`, a missing tool `ToolMissing`, a collision the collision.
  - `rip_state`: a title folder that reads as not found is `Gone` only when `reach` of the staging root still answers;
    otherwise `Unanswered` with the reason (T35-R15).

- [ ] **Step 1: Change the tests that pin the old class**, giving each its new name and ending:
  - `a_library_share_that_stops_answering_during_decide_fails_it_and_writes_nothing` becomes
    `a_library_share_lost_during_decide_waits_in_awaiting_share_and_writes_nothing`.
  - `file_with_the_library_share_unreachable_fails_naming_the_share_and_a_retry_files_it` becomes
    `file_with_the_library_share_lost_waits_naming_the_share_and_a_retry_files_it`.
  - `a_restart_into_remuxing_with_the_library_share_unreachable_fails_remux_without_writing` becomes
    `a_restart_into_remuxing_with_the_library_share_lost_waits_without_writing`.
  - `an_ident_past_the_header_limit_in_ripping_fails_the_rip_as_unknown` stays, and gains a twin with staging down:
    AwaitingShare.
- [ ] **Step 2: Write the new failing tests** in `engine_failures.rs`:
  - `a_remux_that_stalls_with_the_library_share_lost_waits_in_awaiting_share`: `movie-direct-remux-hang`, `stall` 300
    ms, the library root made unreachable when the remux starts. AwaitingShare returning to `Remuxing`; the message is
    sentence 11, `; ` and sentence 13.
  - `a_remux_that_stalls_with_the_shares_healthy_fails_as_unknown`.
  - `an_extraction_that_stalls_with_staging_lost_waits_in_awaiting_share`: `movie-direct-two-subs-extract-hang`.
  - `a_partial_files_check_with_the_library_lost_waits_in_awaiting_share` (`movie-direct-ident-error`).
  - `a_probe_that_fails_with_staging_lost_waits_in_awaiting_share` (`movie-direct-probe-error`).
  - `a_remux_error_with_the_shares_healthy_still_fails_as_unknown` (`movie-direct-remux-error`).
  In `refile.rs`: `a_rip_folder_that_reads_as_missing_on_a_lost_share_is_unanswered`: `set_reach_after(staging, 1,
  Unreachable)` and no title folder; the state is `Unanswered`, not `Gone`.
- [ ] **Step 3: Run** `CARGO test -p fake-tools --locked --offline --test engine_failures --test engine_file_phase
  --test engine_ipc --test engine_restart`. Expected: the changed and new tests FAIL.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** the whole run. Expected: PASS.
- [ ] **Step 6: Commit** `engine: a share lost in any step waits in AwaitingShare`.

### Task 11: Waiting states are checked by the engine

**Files:**
- Modify: `crates/engine/src/lib.rs` (the constants), `crates/engine/src/owner.rs` (`Msg`, `feed`, the restart's
  resume, `CheckWork`, `start_check`, `on_checked`, `cleanup_ended`)
- Test: `crates/fake-tools/tests/engine_failures.rs`, `crates/fake-tools/tests/engine_restart.rs`

**Interfaces:**
- Produces:
  - `pub const SHARE_CHECK_MINUTES: u32 = 1`, `SPACE_CHECK_MINUTES: u32 = 10`, `TOOL_CHECK_MINUTES: u32 = 60`,
    `WAIT_CHECK_MOST_MINUTES: u32 = 60` (T35-R18).
  - `Msg::WaitCheck { job: String, round: u64 }`. The owner keeps, per job, the round of its running timer and how
    often a timed check returned it. A timer whose round is not the job's current one does nothing.
  - `fn arm_wait_check(&mut self, id: &str)`: for a job in AwaitingShare, AwaitingSpace, AwaitingTool or
    AwaitingMakeMkv it starts a timer of the state's minutes, doubled once per counted return and never above 60
    (T35-R19). `feed` calls it after a persisted transition into one of the four, and the restart's resume for each
    loaded job in one.
  - `CheckWork::Timed(String)`: `start_check` runs `CheckEnv::recheck` for it as for `Recheck`; `on_checked`
    delivers its event, answers no client, counts the return, and arms the next timer when the job still waits.
  - `cleanup_ended` queues a `Timed` check for every job in AwaitingSpace (design part 9.4).
  - The count of returns starts again at the first transition of the job that neither enters nor leaves a waiting
    state.

- [ ] **Step 1: Write the failing tests** (`h.timers().fire_lasting(n)` fires the timers of `n` minutes):
  - `a_job_waiting_for_the_share_returns_by_itself_when_the_share_is_back`: the staging root is down at CheckSpace;
    the root is set reachable; `fire_lasting(1)`; the job is `Filed`. The client sent no request. The notifications
    hold `waiting` and then `resumed`.
  - `a_share_still_down_keeps_the_job_waiting_and_arms_the_next_check`: after `fire_lasting(1)` the job still waits
    and `h.timers().pending()` is `[1]`.
  - `a_job_waiting_for_space_is_checked_after_a_cleanup_pass`: free space raised, `h.run_cleanup()`; `SpaceFreed`.
  - `a_job_waiting_for_space_is_checked_every_ten_minutes`: free space raised, `fire_lasting(10)`.
  - `a_job_waiting_for_a_tool_is_checked_hourly`: as `no_makemkvcon_waits_in_awaiting_tool`, the tool put back,
    `fire_lasting(60)`; the job goes on.
  - `a_job_waiting_for_makemkv_is_checked_hourly`: `movie-direct-licence-update`; `fire_lasting(60)` runs the MakeMKV
    check, the change is seen and `MakeMkvChanged` returns the job.
  - `a_job_that_waits_again_right_after_its_return_is_checked_half_as_often`: `movie-direct-write-error` with the
    share answering. After the first `fire_lasting(1)` the job rips, fails and waits again, and `pending()` is `[2]`;
    after `fire_lasting(2)` it is `[4]`.
  - `a_step_that_succeeds_starts_the_count_again`.
  - `a_timer_of_an_earlier_wait_does_nothing`: the job waits, `retry` returns it, it waits again; one timer fires
    with the old round; one check ran, not two.
  - `a_timed_check_answers_no_client`: a connected client receives no reply line for it.
  - In `engine_restart.rs`: `a_restart_arms_the_check_of_a_waiting_job`, and
    `a_restart_while_waiting_for_the_share_returns_by_itself`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_failures waiting`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS. A test that counted pending timers may now see one more; fix its
  count and name it in the ledger.
- [ ] **Step 5: Commit** `engine: waiting jobs are checked every minute, ten minutes or hour`.

### Task 12: A job is held for a tool below its minimum

**Files:**
- Modify: `crates/engine/src/steps.rs` (`RealSteps`, `Step::tool` and its callers), `crates/engine/src/selftest.rs`
  (`CheckEnv::tool_found`)
- Create: `corpus/scenarios/movie-direct-old-ffprobe` (laid over `movie-direct`; only `ffprobe`'s version is old)
- Test: `crates/fake-tools/tests/engine_ipc.rs`, `crates/fake-tools/tests/engine_failures.rs`,
  `crates/engine/src/selftest.rs`

**Interfaces:**
- Consumes: `selftest::tool_version`, `selftest::judged`, `toolver::minimum`, `toolver::standing`.
- Produces:
  - `fn usable(&self, tool: Tool) -> Result<PathBuf, StepResult>` on `Step`: the tool's path; `ToolMissing { tool }`
    when it is not found; `ToolMissing { tool }` with sentence 16 when its version is below the minimum. Every place
    that gives `ToolMissing` for `mkvmerge`, `ffprobe` or `ffmpeg` today asks it (T35-R20). `makemkvcon` keeps
    `check_version`, and `java` is not judged.
  - `RealSteps` remembers each judged file by path, size and modification time. The version run is recorded as
    `<job folder>/<tool>-version.txt`.
  - `CheckEnv::tool_found` gives `ToolFound` only when each tool it needs is found and not below its minimum.

- [ ] **Step 1: Write the failing tests.**
  - `no_job_is_held_for_a_tool_below_its_minimum` becomes `a_job_is_held_for_a_tool_below_its_minimum`:
    `movie-direct-old-tools`. The job is in AwaitingTool returning to `Fingerprinted`, its message is sentence 16 for
    `mkvmerge`, and no scan ran.
  - `an_old_ffprobe_lets_the_disc_phase_finish_and_holds_the_file_phase`: `movie-direct-old-ffprobe`; the disc is
    ejected and the job waits in AwaitingTool returning to `Inspecting`.
  - `a_tool_whose_version_cannot_be_read_holds_no_job`: a stand-in that prints no version; `Filed`.
  - `a_tool_is_judged_once_per_engine_run`: two jobs; `h.spawns()` holds one version run per tool.
  - `the_check_returns_a_held_job_once_the_tool_is_new_enough`: the scenario folder is replaced by `movie-direct`'s
    in the harness's tools folder, as the missing-tool tests put a tool back; `retry` gives `ToolFound` and the job is
    `Filed`.
  - In `selftest.rs`: `tool_found_is_none_while_a_needed_tool_is_below_its_minimum`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_ipc minimum` and
  `--test engine_failures tool`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS. A whole-job test that counts every spawn now sees the version
  runs; fix its count and name it in the ledger.
- [ ] **Step 5: Commit** `engine: a job waits for a tool that is below its minimum version`.

### Task 13: Room is made from filed jobs' rips before a job waits for space

**Files:**
- Create: `crates/engine/src/room.rs`
- Modify: `crates/engine/src/space.rs` (the checks' return type), `crates/engine/src/steps.rs` (`check_space`,
  `remux_space`, `space_result`), `crates/engine/src/selftest.rs` (`space_freed`), `crates/engine/src/owner.rs`
  (`Msg`, the grant), `crates/engine/src/cleanup.rs` (`run_pass`), `crates/engine/src/lib.rs` (the module)
- Test: `crates/engine/src/room.rs`, `crates/engine/src/space.rs`, `crates/engine/src/cleanup.rs`,
  `crates/fake-tools/tests/engine_failures.rs`, `crates/fake-tools/tests/engine_restart.rs`

**Interfaces:**
- Consumes: `JobRecord.rip_deleted_unix`, `RipState::DeletedEarly` and its refusal (Task 4),
  `FakeShares::set_free_after`, `cleanup::delete_staging_but_replaced`, `space::volume_of`, the timed checks of Task
  11.
- Produces:
  - In `space.rs`: `pub(crate) struct Shortfall { pub root: String, pub volume: String, pub missing: u64, pub needed:
    u64, pub free: u64 }` and `pub(crate) struct SpaceCheck { pub event: Event, pub why: Option<String>, pub short:
    Option<Shortfall> }`. `rip_check`, `rip_check_reached`, `staged_remux_check` and `remux_check` return it. A
    `SpaceShort` has `short` set and `why` sentence 15, made by `pub(crate) fn short_sentence(short: &Shortfall) ->
    String` (T35-R26).
  - In `room.rs`:
    - `pub(crate) struct RoomGrant { pub job: String, pub staging_root: String }`.
    - `pub(crate) trait RoomDesk: Send + Sync { fn ask(&self, for_job: &str, volume: &str) -> Option<RoomGrant>; }`.
      The engine's desk sends `Msg::RoomAsk { for_job, volume, reply }` and waits at most 30 s for the answer.
    - `pub(crate) fn with_room(desk: &dyn RoomDesk, for_job: &str, staging_volume: &str, check: &mut dyn FnMut() ->
      SpaceCheck, log: &dyn Fn(Option<&str>, String)) -> SpaceCheck`: runs `check`; while it is short on
      `staging_volume`, it asks the desk, deletes the granted job's staging folder except `replaced\`, writes
      sentence 18 to both jobs' `job.log`, or sentence 19 to both and to `engine.log`, through `log` (a job ID for
      that job's `job.log`, None for `engine.log`), and runs `check` again. It ends when the check is not short, when
      it is short on another volume (T35-R21), or when the desk gives None.
  - In `owner.rs`: `Msg::RoomAsk`. The owner picks by T35-R22, with each job's volume from `ShareConnector::volume`,
    which reads no share. It sets `rip_deleted_unix` to now, persists the record, writes sentence 18 to `engine.log`,
    and answers; a record that cannot be persisted answers None (T35-R23, T35-R24). From then on Task 4's `rip_state`
    refuses a fix-after of that job with sentence 3, and its sheet shows sentence 1.
  - `RealSteps` and `CheckEnv` each hold an `Arc<dyn RoomDesk>`.
  - `check_space`, `remux_space` and `space_freed` run their check through `with_room` (T35-R25). `space_result`
    passes a `SpaceShort`'s sentence on.
  - `run_pass`: a filed job whose `rip_deleted_unix` is set and whose staging folder still holds more than
    `replaced\` has it deleted the same way, at every pass until it is gone. A retention that has ended deletes the
    whole folder, as now.

- [ ] **Step 1: Write the failing tests.** In `room.rs`, with a desk made by hand and real folders in a scratch:
  - `room_is_asked_until_the_check_passes`: the check is short twice; two grants are deleted, the third job is kept.
  - `room_ends_when_none_is_left_and_the_check_stays_short`.
  - `a_check_short_on_another_volume_asks_for_nothing`.
  - `the_replaced_folder_of_a_rip_that_went_early_is_kept`.
  - `a_rip_that_cannot_be_deleted_is_logged_and_the_next_is_asked`.
  In `space.rs`: `a_short_check_names_the_root_and_the_missing_bytes`, and `the_sentence_rounds_the_missing_amount_up`
  (1 byte missing reads `0.1 GB`). In `cleanup.rs`:
  `a_marked_rip_still_there_is_deleted_at_the_next_pass_and_replaced_is_kept`.
  In `engine_failures.rs` (two jobs filed first, the older one named A; then a third disc):
  - `a_rip_short_of_room_deletes_the_oldest_filed_rip_and_goes_on`: `set_free` short, and `set_free_after` making
    the staging root's free space enough from the read after the first check on. A's staging folder is gone and B's
    is there; A's record has `rip_deleted_unix`; `engine.log` and both jobs' `job.log` hold sentence 18; the third
    job was never in AwaitingSpace and is `Filed`.
  - `with_no_filed_rip_left_the_job_waits_and_the_notification_says_how_much_is_missing`: the `waiting` notification's
    message is `waiting: space: ` and sentence 15.
  - `a_rip_is_never_deleted_for_room_while_its_job_is_held_failed_waiting_or_running`.
  - `a_filed_job_with_a_pending_tuning_copy_is_never_deleted_for_room`.
  - `a_filed_job_being_filed_again_is_never_deleted_for_room`: a `refinalise` whose check is held by a stalled share.
  - `a_filed_job_on_another_volume_is_never_deleted_for_room`.
  - `a_job_waiting_for_space_gets_the_room_pass_at_its_check`: a job files while another waits for space;
    `fire_lasting(10)`; the filed job's rip goes and the waiting job returns.
  - `refinalise_of_a_job_whose_rip_went_early_is_refused_naming_the_day`: sentence 3.
  - `the_sheet_of_a_job_whose_rip_went_early_names_the_day`: the `review` answer's `cannot_refile` is sentence 1.
  - In `engine_restart.rs`: `a_restart_after_the_mark_lets_the_next_pass_delete_the_rip`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline room` and
  `CARGO test -p fake-tools --locked --offline --test engine_failures room`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS, after `short_staging_space_waits_in_awaiting_space` and the test
  that pins `waiting: space` take sentence 15.
- [ ] **Step 5: Commit** `engine: a job short of room takes the oldest filed rips first`.

### Task 14: `secret unset`

**Files:**
- Modify: `crates/platform/src/lib.rs` (`SecretStore`), `crates/platform/src/win/creds.rs`,
  `crates/platform/src/fakes.rs` (`MemorySecrets`), `crates/core/src/ipc.rs` (`Request`),
  `crates/engine/src/owner.rs` (beside `secret_set`), `crates/ctl/src/engine_cmds.rs` (`secret`, `ENGINE_COMMANDS`)
- Test: each file's unit tests, `crates/fake-tools/tests/engine_ipc.rs`, `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Produces:
  - `SecretStore::remove(&self, name: &str) -> Result<(), String>`: Ok also when nothing was stored. The Windows
    store's `remove` is built always. `MemorySecrets` gains it, and `refuse_removes(&self, reason: &str)`.
  - `Request::SecretUnset { name: String }`, read from `"secret_unset"`, a request that changes something, like
    `secret_set`.
  - `Owner::secret_unset(&mut self, name: &str) -> Result<Value, String>`: an unknown name is refused with
    `ipc_server::not_a_secret`; the store's `remove`; a share credential's share leaves `share_secrets`; the answer is
    `null` (T35-R27).
  - `lazymkvctl secret unset NAME` sends it and reads no standard input. `ENGINE_COMMANDS`'s line is
    `secret set NAME | secret unset NAME`. Another action is exit 2 with sentence 2.

- [ ] **Step 1: Write the failing tests.**
  - Platform: `a_removed_secret_reads_as_unset_and_removing_it_again_is_ok`; on Windows
    `a_test_secret_round_trips_and_is_removed` keeps passing through the trait.
  - `engine_ipc.rs`: `secret_unset_removes_a_stored_secret_and_the_snapshot_shows_it_unset`,
    `secret_unset_refuses_an_unknown_name`, `secret_unset_of_a_share_credential_takes_its_share_off_the_list`,
    `a_secret_the_store_cannot_remove_is_an_error_and_stays_set`, `secret_unset_of_a_name_not_stored_is_ok`.
  - `engine_cmds.rs`: `secret_unset_sends_the_name_and_reads_no_stdin`,
    `secret_with_another_action_is_an_argument_error`.
  - `ctl_engine.rs`: `secret_unset_over_the_test_pipe`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-platform -p lazymkv-core -p lazymkv-ctl --locked --offline secret`.
  Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `secret unset: a stored secret can be removed`.

### Task 15: Two leftovers of the review pull request

**Files:**
- Modify: `crates/engine/src/owner.rs` (the pushes onto `reviews`, `start_cleanup`, `left_out_of_cleanup`, `Msg`),
  `crates/engine/src/cleanup.rs` (`run_pass`), `crates/engine/src/ipc_server.rs` (sentence 4)
- Test: `crates/engine/src/cleanup.rs`, `crates/fake-tools/tests/engine_review.rs`

**Interfaces:**
- Produces:
  - `pub(crate) const REVIEW_WORKERS_MOST: usize = 8`. Before the owner starts a review worker it drops the ended
    ones from `reviews`; with 8 still running the request is refused with sentence 4 (T35-R28).
  - `Msg::DiscardCleaned { job: String }`, sent by the pass for a discarded job when every root it has was reached
    and nothing of the job was left there. The owner keeps those jobs in a set, and `left_out_of_cleanup` leaves
    them out (T35-R29).

- [ ] **Step 1: Write the failing tests.**
  - `the_ninth_review_request_is_refused`: the staging root stalled; eight `review` requests for a filed job; the
    ninth is refused with sentence 4; the gate is released and the eight are answered.
  - `a_discarded_job_whose_data_is_gone_is_left_out_of_later_passes`: after the pass that deleted it, a second pass
    with the staging root down logs no skipped job.
  - `a_discarded_job_is_kept_in_the_passes_while_a_root_was_not_reached`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_review ninth` and
  `CARGO test -p lazymkv-engine --locked --offline cleanup`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: at most 8 review workers, and a discarded job is cleaned once`.

### Task 16: Whole jobs

**Files:**
- Test: `crates/fake-tools/tests/engine_failures.rs`, `crates/fake-tools/tests/ctl_engine.rs`,
  `crates/fake-tools/tests/engine_restart.rs`

- [ ] **Step 1: Write the tests.** They are expected to pass on the code of Tasks 1 to 15; a failure is a finding for
  the task that owns the code. In each of the first five the test's client sends no request after the disc goes in.
  - `a_share_dropped_mid_rip_and_back_files_with_no_command` (design part 14.2 item 4, on stand-ins):
    `movie-direct-rip-stall`, the staging root made unreachable when the rip starts. The job waits in AwaitingShare.
    The root answers again, `fire_lasting(1)`. The title folder was emptied, the title is ripped again from its
    start, and the job is `Filed`. The notifications are `waiting`, `resumed`, `disc_done` and `filed`.
  - `a_job_short_of_room_files_after_an_older_rip_is_deleted_with_no_command`.
  - `a_job_short_of_room_with_nothing_to_delete_returns_by_itself_when_room_appears`.
  - `a_stalled_remux_files_once_the_library_share_is_back_with_no_command`.
  - `a_disc_with_read_errors_ends_failed_and_says_to_try_the_other_drive`.
  - `a_share_that_refuses_every_write_does_not_rip_every_minute`: `movie-direct-write-error`; six firings of the
    pending timer give at most six rips, and the pending period after them is 60.
  - In `ctl_engine.rs`: `status_and_watch_show_struggling_over_the_test_pipe`.
  - In `engine_restart.rs`: `a_restart_while_a_job_waits_for_space_asks_for_room_again`.
- [ ] **Step 2: Run** the whole run. Expected: PASS. Write the counts to the ledger.
- [ ] **Step 3: Commit** `tests: whole jobs that stall, lose a share and run out of room`.
- [ ] **Step 4: The whole-branch review** (controller): three reviewers by area (core, tools and platform; the engine;
  ctl, stand-ins and tests), each on opus, one fix wave, a re-review of the fixes, and one commit for the wave.
- [ ] **Step 5: Stop for the owner** (prerequisite 2): the word to push and open the draft pull request. Report every
  T35-E ruling with its reason and its cost if wrong.

### Task 17: Notes and close (controller)

**Files:**
- Create: `docs/phase3/failures.md`
- Modify: `docs/superpowers/specs/2026-11-24-phase-3-design.md` (parts 9.2 to 9.5, 11 and 17, where a ruling or an
  owner's answer changed what they say), `docs/phase3/review.md`, `docs/phase3/fix-after.md` and
  `docs/phase3/unsure-discs.md` (one dated line each under what they left for this pull request),
  `docs/phase2/engine.md` (one dated line under its "Phase 3" list, and where it says a secret is removed with
  `cmdkey`)

- [ ] **Step 1: Read CI** on the pushed head, on the three systems. Fix what it finds before the notes are written.
- [ ] **Step 2: Write the notes**, in the form of `docs/phase3/unsure-discs.md`: what the pull request delivers, how
  each failure looks to the owner (one made-up `status` line and notification for a stall, a lost share, a short
  volume and read errors), the owner's answers, every ruling T35-R and T35-E with its reason and its cost if wrong,
  known limits, what pull requests 6 and 7 take, and the test counts on the Mac and in CI.
- [ ] **Step 3: Amend the design** where the notes say it changed.
- [ ] **Step 4: Run** `scripts/phase0/check-names.sh`, commit `docs: the notes of phase 3's pull request 5`, push, and
  update the pull request's description.
- [ ] **Step 5: Stop for the owner** (prerequisite 3): the pull request is marked ready for review.

## Not in this plan

- Whole-disc copy, and with it the watchdogs of a copy, the resume rows for Copying and Extracting, and the
  stand-ins' `backup`, `info file:` and `mkv file:` runs with `5070`, `5069` and `5079`: pull request 6. Its copy run
  takes `RipWatch` as the rip does.
- The network cable pulled on the mini PC, and what `makemkvcon` prints then: pull request 7 (design part 14.2, item
  4).
- Cancelling lazymkv's own share connections and listing stored share names: not built (Z23).
- Rows of the message table for `DriveIncapable`, `NeedsNetwork` and `NeedsMakeMkvUpdate`: each waits for its first
  recording (Z13).
- A time bound on every file call on a share. Only the connector's calls and two listings are bounded (T35-R17).
- From `docs/phase3/unsure-discs.md`'s known limits, tied to no pull request: the client does not ask again after the
  engine refuses a title answer; the test helper `filed_after_the_no_audio_hold` can read too early;
  `crates/fake-tools/tests/ocr_driver.rs` has no time limit of its own.
