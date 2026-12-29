# One Unreadable Title No Longer Stops the Disc (PU-5) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A title that cannot be read costs only itself: the other titles are ripped, it is tried once more at the
end, the disc is ejected, and the message says which title to come back for.

**Architecture:** No new job state. Each title record counts the read failures since the disc last went in, and one
pure function in `core` picks the next title from those counts. The reducer gains two events: one goes on to the next
title, the other ejects a disc that still has an unread title, after which the job is `Failed(MediaReadError)` as
today, so the disc put in again resumes it by the rules that exist. The `makemkvcon` driver gains one more watchdog:
a time limit for a run that prints read errors and makes no progress.

**Tech Stack:** Rust (the workspace toolchain, `serde`), the stand-in tools of `crates/fake-tools` with scenario
folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"): PU-5 in section 16.1, and the sections
it changes: 6.2, 6.3, 10.1 to 10.4, 12, 14. Beside it: `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the
phase 3 design"), parts 9.2, 9.4 and 9.6 and the call Z14; `docs/phase3/failures.md`; `docs/phase3/whole-disc-copy.md`
(T36-R11, R15, R22).

**When:** the build starts after step 3 of the menu runtime is merged
(`docs/superpowers/plans/2026-12-27-menu-runtime-step-3.md`). Both change `crates/engine/src/steps.rs`, `owner.rs`,
`testkit.rs`, `crates/fake-tools/tests/engine_ipc.rs` and the spec's settings table. Line numbers below are those of
main `4b199eef` and move with that merge; names do not.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models"
  cargo`. Every run adds `--locked --offline`. Never shorten it.
- Few local builds (the owner, 2026-12-27): a task builds only the crates it changes, with a test filter, never
  `--workspace`. The whole suite is CI's, on the draft pull request (CI runs neither clippy nor rustfmt). One
  `target` folder for this worktree, never shared with another worktree, deleted when the work waits for the owner.
- No new crate: `Cargo.lock` does not change. The protocol stays at `v` 1.
- Commits are signed through the global git config as it stands, with no attribution line of any kind, never with
  `--no-gpg-sign` or `--no-verify`. The controller commits, one commit per task; an implementer never does. After
  each: `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G` and the owner's noreply identity.
- Nothing is pushed, no pull request is opened or marked ready, nothing is merged and nothing is installed on the
  mini PC without the owner's word for that one thing.
- Every subagent is given a `model`: sonnet for Tasks 1 and 3, opus for the others and for the reviews.
- The repository is public: no title of the owner's discs, job ID, fingerprint, host, share, path or user name.
  Every scenario value is made up (`no_scenario_holds_a_clone_value`, RP21). `scripts/phase0/check-names.sh` exits 0
  before every commit.
- `core` stays pure: no file, clock, process or network (RP19). No share is read on the engine's owner thread. Every
  transition is persisted before its actions run (spec 10.1).
- A `state.json` and a settings file written before this change still load. A new key of a record is optional and is
  left out when 0.
- No test waits for a real limit. A stand-in runs at least five times as long as the limit that must end it, and a
  limit a run must stay under is at least ten times its longest gap. No test asserts that something was fast.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns, no Mermaid diagrams.
- Rulings made while building are labelled PU5-E1, PU5-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-27-unreadable-title/progress.md` (git-ignored).

## What the recordings show

Every recorded MakeMKV output of the owner's was read for this plan (private; counts only here).

- **There is exactly one real read failure**, the DVD rip of phase 0 that spec 10.2 describes. It saved normally to
  about 84 percent and then stood still:

  | Seconds since the last moved `PRGV` | What MakeMKV printed |
  |---|---|
  | 0 to 63 | nothing at all |
  | 63 to 211 | 24 `MSG:2003` lines at one offset, about 7 s apart |
  | 212 | `MSG:5003`, then `2023`, `5004`, `5037`, exit code 0, no file left |

  So MakeMKV gave the title up by itself, 212 s after the last progress. After the disc was cleaned the rip succeeded.
- `MSG:2003` alone proves nothing: the scan and the good rip of that disc print it too, at one early offset, and go on.
- **No job of the engine has ever ended as `MediaReadError`.** There is no read failure on a Blu-ray or a UHD, none
  that MakeMKV did not end itself, and none in which progress crept on.
- In 67 successful runs with time stamps, the longest stretch without moved progress is 74.5 s, then 67.9 s and
  32.2 s. The longest run took 5270 s.

**One failure on one DVD is too few to set the time limit.** The plan therefore builds it as a setting with a
provisional value that only acts as a backstop: 15 minutes is four times the recorded failure and twelve times the
longest healthy stretch. The smallest recording that would set it properly: **one** rip, with time stamps, of one
Blu-ray or UHD title that really cannot be read, left until MakeMKV ends by itself or for 60 minutes. The engine
already keeps every rip's output with its time stamps in the job folder, so the first real failure is that recording.

## Questions for the owner

**Answered 2026-12-27:** the owner approved the plan with all six recommended answers, 1 (a), 2 (a), 3 (a), 4 (a),
5 (a) and 6 (a), and chose the build by subagents. The plan is written for these answers.

1. **The time limit's value** (`read_error_limit_min`).
   - (a) **15 minutes, provisional** (*recommended*): looked at again after the first real failure.
   - (b) 30 minutes, as `exit_wait_min`: safer for a slow drive, and twice the wait for each bad title.
   - (c) No limit until a recording exists. Then Task 3 is left out, and only `cancel` ends such a run, as today.
2. **A film with one title.** Nothing else is on the job's list, so a second try would follow at once and can cost the
   whole rip again.
   - (a) **One try, then the disc is ejected with the message** (*recommended*): cleaning the disc helps more than
     reading the same spot again.
   - (b) A second try at once, then the eject. This changes one line of `tries` (Task 2) and two tests.
3. **A whole-disc copy that fails on a read error the first time.** Today the disc stays in.
   - (a) **It is ejected too, with the same kind of message** (*recommended*), so an ejected disc and a message mean
     the same thing in both modes. The second failure falls back to direct mode as today.
   - (b) The disc stays in. Then Task 6 is left out.
4. **A job that waits for a title is never cleaned up by age.** The 30-day clean-up deletes only filed jobs' data, so
   the verified titles of a waiting job stay on staging until the disc comes back or you discard the job.
   - (a) **Leave it so** (*recommended*).
   - (b) A reminder after some days. That is a new notification and gets its own plan.
5. **The recording that would set the limit.**
   - (a) **Make none on purpose** (*recommended*): the first real failure records itself.
   - (b) One spare disc that you know to be damaged, ripped once on the mini PC.
6. **One look at the slot-loading drive.** Spec 10.3 says it is not known what that drive does with an ejected disc
   that is left in its slot. If it pulled the disc in again by itself, a disc with an unread title would be tried,
   ejected and pulled in without end while nobody is there.
   - (a) **You look once** (*recommended*): after the eject of any disc, leave it in the slot for five minutes and say
     whether it goes back in. The build does not wait for this; the install on the mini PC does. If it goes back in, a
     guard is added first.
   - (b) No look; the risk is written into the notes.

## This plan's rulings

- **PU5-R1. No new state.** While other titles are ripped the job is `Ripping`. After the eject it is
  `Failed { MediaReadError, from: Ripping }`, the state it has today. If wrong: a client that wants to show "waits for
  a title" apart from "failed" needs a state, and every client and rule with it.
- **PU5-R2. What is put off.** Only a rip that ended with class `MediaReadError`, which the share check has already
  passed (spec 10.2). `Output`, `Licence`, `NeedsNetwork` and `NeedsMakeMkvUpdate` wait as today. `Unknown`, which
  includes `cancel`, fails the job with the disc left in, as today. If wrong: a title that fails without one read
  error line still stops the disc.
- **PU5-R3. The order.** Among the titles not done and with tries left, the one with the fewest read failures comes
  first, then the plan's order. So all titles are tried once, then the unread ones once more.
- **PU5-R4. The number of tries.** Two for each time the disc goes in, but only when at least one other title of the
  disc was read and checked in that time; otherwise one. So a film with one title, a disc put in again for its last
  missing title, and a disc of which nothing can be read get one pass and come out. A job that fell back from a copy
  gets one pass too: the copy has read the disc twice, and one bad file on the disc can spoil several of its candidate
  titles. If wrong: a disc that would have read on a second pass in the same drive must be put in again.
- **PU5-R5. What starts the count again.** The disc arriving, and a `retry` of a job that failed as
  `MediaReadError`. A disc that arrives while its job waits (for the share, say) counts too: the count starts again
  with the job's return. A restart of the engine, a wait and its return, and a `retry` after `cancel` keep the count,
  so a restart never gives endless tries.
- **PU5-R6. The disc is known by its fingerprint**, as today (`job_lookup`). Another copy of the same pressing works
  and so does the other drive. Another pressing is another disc and gets its own job.
- **PU5-R7. What is missing is what is not done**: a title is done when its rip was verified, or kept after its second
  failed verification. Only the others are ripped when the disc comes back. Verified files are not checked again.
- **PU5-R8. A read failure leaves no partial file.** The title's staging folder is emptied when its rip fails, and the
  folder of a failed copy is deleted at the first failure too, not only at the second, since the job may wait for
  weeks. If wrong: nothing is lost, as no step reads a partial rip or copy.
- **PU5-R9. A rip killed for silence is put off like any other** (spec 10.4). The driver returns only after the
  process has ended and 10 s have passed. A drive that then answers nothing shows itself at the next listing.
- **PU5-R10. A job that had an unreadable title never becomes `Unknown` in `Ripping`.** The record keeps a mark,
  `unread`, set at the first read failure and never cleared, also when the count starts again. While the mark is set
  and a title is not done, a failure of RipTitle or VerifyFile of class `Unknown` (a silent drive listing, the drive
  missing from it, the index guard) is given as `MediaReadError`, with the unread titles added to its sentence when
  there are any. The disc stays in, as for any drive trouble. Without this the disc put in again would start a new job
  and rip everything again. `cancel` stays `Unknown`. If wrong: the class reads as a read error where the drive or its
  cable is the cause; the sentence says which. Known limit: a step that panics and a transition that cannot be written
  still give `Unknown`; `retry` resumes such a job, but the disc taken out and put in again starts a new one.
- **PU5-R11. The message is made by the Eject step** and travels with `Ejected` or `EjectFailed`, because only a
  waiting or failed state keeps a message. Only `failed` is sent, not `disc_done`. When the eject fails, `eject_failed`
  is sent as well.
- **PU5-R12. `retry` is refused while the disc is out** for a job that failed as `MediaReadError`, with sentence 6.
  Today it puts the job into `Ripping` with no disc, which drops the message and makes the job impossible to discard.
  The same holds for a `retry` that waited behind another disc: it is dropped when its turn comes and the disc is out
  by then, with sentence 6 in job.log.
- **PU5-R13. The time limit's rule.** The run is ended when no `PRGV` has moved for `read_error_limit_min` and at
  least one `MSG:2003` came since the last move, before the final message. The limit has its own clock: the stall
  check (`stall_timeout_s`) starts its own again after each healthy answer and must not touch this one. The share is
  asked after the kill, as for a silent run. It holds for a rip and a copy. This amends Z14. Known limit: a run whose
  progress creeps on between errors is not ended; `cancel` does.
- **PU5-R14. Out of scope, unchanged:** a fingerprint, a scan or a plan that fails on a read error. No title of the
  disc is known then, so the job fails with the disc left in, as today. A rescan after the index guard is a scan too.

### The state table

| State | Event | New state and actions | Today |
|---|---|---|---|
| `Ripping` | `TitleUnreadable` (new) | `Ripping`, `[RipTitle]` | `TitleRipFailed` with `MediaReadError`: failed |
| `Ripping` | `DiscUnfinished` (new) | `Ripping`, `[Eject]` | none |
| `Ripping` | `Ejected` | `Failed { MediaReadError, from: Ripping }`, `[Notify failed]` | rejected |
| `Ripping` | `EjectFailed` | the same state, `[Notify failed, Notify eject_failed]` | rejected |
| `Ripping` | `TitleRipFailed { MediaReadError }` | `Failed`, disc left in | the same; now only from PU5-R10 and a rescan (PU5-R14) |
| `Copying` | `CopyFailed { MediaReadError, second: false }` | `Copying`, `[Eject]` | failed, disc left in |
| `Copying` | `Ejected`, `EjectFailed` | as for `Ripping`, `from: Copying` | rejected |

Resuming does not change: `MediaArrived` in `Failed { MediaReadError, from: Ripping }` gives `Ripping` with
`[EmptyTitleDirectory, RipTitle, Notify resumed]`. RipTitle finds the next title by PU5-R3.

### New sentences

1. `title 0 (season 1 episode 1, 44 min) could not be read`. Two or more: `titles 0 (season 1 episode 1, 44 min) and
   2 (season 1 episode 4, 44 min) could not be read`, with commas before the last. The number is the scan's title
   number. The episode is named only when it is not a suggestion (`PlannedTitle.suggested` false). A film's title has
   the running time alone. A title with no known length has no bracket, or the episode alone.
2. The `failed` message after the eject: `<sentence 1>; 2 of 3 titles are kept; the disc was ejected; clean it and put
   it in again`. With nothing kept the middle part is `no title is kept`; with one planned title it is left out. The
   notifier adds `; try the other drive`, as today.
3. The same after a failed eject: `the disc could not be ejected; take it out by hand, clean it and put it in again`
   in place of the last two parts.
4. `the disc could not be copied; the disc was ejected; clean it and put it in again`, with sentence 3's last part
   after a failed eject.
5. `makemkvcon printed read errors with no progress for read_error_limit_min and was killed` (a rip and a copy).
6. `job <id> waits for its disc; put it in again and it goes on by itself` (the refusal of `retry`).
7. job.log, at each read failure: `<key>: the title could not be read (try <n>): <MakeMKV's reason>`; for a copy
   `the copy failed on a read error: <reason>`.

### What follows from it, for the owner to know

- An older version's job that failed on a read error loads as it is. Its disc is still in the drive. `retry`, or
  taking the disc out and putting it in again, goes on with the new rules and rips only what is missing. An older
  version reading a newer job ignores the new counts.
- A TV job is filed only when every title is there. While disc 1 waits for a title, its episodes are not yet known to
  the planning of disc 2, so an unmapped disc 2 can get worse suggestions. It is never filed wrongly by that.
- A disc of which nothing can be read still costs one try for each title, each at most the time limit after its last
  progress. `cancel` ends it at once.
- If the computer stops between the eject and the write of the result, the job stays `Ripping`, sends no message, and
  goes on when the disc is put in. The same gap exists today after a successful disc. If the disc was put in before the
  engine started again, the count was kept, so the disc comes out once with its message and the next insertion rips.
- A panic in the eject step gives the panic's text as the message, not the title's name. job.log has the title.

## Where each part is built

| PU-5 says | Task | The test that pins it |
|---|---|---|
| The other titles are ripped, the unread one is tried once more at the end | 2, 5 | `one_unreadable_title_is_tried_twice_and_the_disc_is_ejected` |
| The disc is ejected; an ejected disc means "insert the next disc" | 1, 5, 7 | `another_disc_goes_through_while_one_waits_for_a_title` |
| The message says which title to come back for | 2, 5 | `the_sentence_names_the_missing_title_and_what_is_kept` |
| Putting the disc in again rips only what is missing | 5, 7 | `the_disc_in_again_rips_only_the_missing_title` |
| A time limit ends a title that keeps failing (Z14) | 3, 5 | `a_rip_that_only_prints_read_errors_is_ended_after_the_limit` |
| A lost share, a full disk and a licence problem wait as today | 7 | `a_lost_share_after_an_unreadable_title_waits_and_goes_on` |
| A film with one title | 2, 5 | `a_film_that_cannot_be_read_is_tried_once_and_ejected` |
| A whole-disc copy | 6 | `a_copy_that_fails_on_read_errors_ejects_and_a_second_time_falls_back` |
| An older version's job | 7 | `a_job_an_older_version_failed_rips_only_what_is_missing` |
| The 30-day clean-up leaves a waiting job alone | 7 | `a_job_that_waits_for_a_title_keeps_its_files_through_a_cleanup_pass` |

## Review Focus

1. The owner pulls the disc out by hand while the other titles are being ripped, cleans it and puts it back. Expected:
   the unread title is tried first again with a fresh count, and nothing verified is ripped again. Task 7,
   `a_disc_pulled_after_an_unreadable_title_starts_the_count_again`.
2. A large partial file of the unread title fills staging while the job waits for weeks. Expected: nothing of it is
   left. Task 5, `nothing_of_an_unread_title_is_left_on_staging`.
3. The drive hangs for good on the bad spot, so the next title cannot even be listed. Expected: the job stays
   resumable by its disc and keeps its verified titles. Task 5,
   `a_drive_that_answers_nothing_after_an_unreadable_title_leaves_the_job_resumable`.
4. The owner cancels a later title, then sends `retry`. Expected: the job goes on, the unread title still gets its one
   more try, and no more. Task 7, `a_cancel_and_a_retry_keep_the_count`.
5. A title's first rip fails its verification, and its second rip cannot be read. Expected: the other titles go on, and
   both counts stand, so a later bad verification is the second one. Task 7,
   `a_title_that_failed_its_check_and_then_cannot_be_read_keeps_both_counts`.

## File structure

| File | Change |
|---|---|
| `crates/core/src/job.rs`, `job/tests.rs` | two events, six rows of the state table |
| `crates/core/src/record.rs` | `TitleRecord.read_failures`, `JobRecord.titles_read`, `JobRecord.unread` |
| `crates/core/src/unread.rs` (new), `lib.rs` | which title is next, which are unread, the sentences; nothing else |
| `crates/core/src/settings.rs` | `read_error_limit_min` |
| `crates/tools/src/record.rs`, `makemkv.rs` | `Limits.read_errors`, `Kill::ReadErrors`, sentence 5 |
| `crates/engine/src/steps.rs` | RipTitle, VerifyFile, EmptyTitleDirectory, Eject, CopyDisc |
| `crates/engine/src/owner.rs`, `ipc_server.rs` | the count started again, `retry` with the disc out |
| `corpus/scenarios/tv-unreadable/` (new) | three failed rips' outputs, made up |
| `crates/fake-tools/tests/engine_unread.rs` (new) | the whole-job tests of this plan |
| `crates/fake-tools/tests/makemkv_driver.rs`, `engine_failures.rs`, `engine_disc_phase.rs`, `engine_ipc.rs` | the driver's tests, and the tests whose outcome changes |
| `docs/phase5/unreadable-title.md` (new), the spec, the phase 3 design, two phase 3 notes, `README.md` | Task 8 |

---

### Task 0: Start (controller)

- [ ] **Step 1: The answers.** Write the owner's answers to the six questions into the ledger. An answer other than
  the recommended one is worked into the plan first, in its own commit.
- [ ] **Step 2: The base.** `git fetch origin`. Check that menu runtime step 3 is on `origin/main`:
  `git log origin/main --oneline -- docs/superpowers/plans/2026-12-27-menu-runtime-step-3.md` prints a commit and its
  pull request is merged. If it is not, stop. Merge `origin/main` into the branch (a merge, so nothing is re-dated).
- [ ] **Step 3: What moved.** In the merged tree find `current_title`, `rip_title`, `verify_rip`, `eject`,
  `persist_transition`, `retry` and `without_disc`. Read `git diff 4b199eef -- crates/engine/src/steps.rs
  crates/engine/src/owner.rs`. Write to the ledger whether any rule above no longer holds.
- [ ] **Step 4: Baseline, from CI and not from a local build.** Read the last `ci.yml` run on `origin/main`: green on
  the three systems. Write its test counts to the ledger. Nothing is built on the Mac before Task 1.

### Task 1: Two events and the rows of the state table

**Files:**
- Modify: `crates/core/src/job.rs` (`Event` 454, `direct_line` 810, `copy_line` 901), `crates/core/src/job/tests.rs`

**Interfaces:**
- Produces: `Event::TitleUnreadable` (a rip ended on read errors; the job goes on) and `Event::DiscUnfinished` (no
  title is left to try and at least one is unread), both without fields, and the rows of "The state table" for
  `Ripping`. The two rows for `Copying` are Task 6's.

- [ ] **Step 1: Write the failing tests** in `job/tests.rs`, with the file's `step`, `walk`, `failure`, `boxed` and
  `notify`:
  - `an_unreadable_title_goes_on_to_the_next_one`: `step(&Ripping, &TitleUnreadable)` is
    `(Ripping, vec![RipTitle])`.
  - `an_unfinished_disc_is_ejected_and_the_job_waits_for_it`: from `Ripping`, `[DiscUnfinished, Ejected]` ends in
    `Failed { MediaReadError, from: Ripping }` with the actions `[Eject]` and
    `[Notify { Failed { MediaReadError } }]`; then `MediaArrived` gives `(Ripping, [EmptyTitleDirectory, RipTitle,
    Notify { Resumed }])`.
  - `an_unfinished_disc_that_cannot_be_ejected_says_both`: `EjectFailed` gives the same state and
    `[Notify { Failed { MediaReadError } }, Notify { EjectFailed }]`.
  - `only_ripping_takes_the_two_new_events`: every other state of the file's list of states rejects both.
  - Add both events to `sample_events` and correct the count in its comment (77).
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline job::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the events and the rows. All four rows go into `direct_line`, so that
  `no_state_and_event_pair_is_held_by_two_rules` stays true. `failures`' row for `TitleRipFailed` stays as it is.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit** `core: an unreadable title goes on, and an unfinished disc is ejected`.

### Task 2: Which title is next, and the words for what is missing

**Files:**
- Create: `crates/core/src/unread.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/record.rs` (`JobRecord` 71, `TitleRecord` 144), every literal of
  the two records that the compiler names (tests in core, engine, dev and fake-tools)

**Interfaces:**
- Consumes: `is_zero` (record.rs), `episode_numbers_text` (plan/season.rs), `PlannedTitle`, `PlannedRole::Episode`.
- Produces:
  - `TitleRecord.read_failures: u32` and `JobRecord.titles_read: u32`, each `#[serde(default, skip_serializing_if =
    "is_zero")]`. The first counts the title's rips that ended on read errors, the second the titles that became done,
    both since the disc last went in (PU5-R5). `titles_read` goes up when a title is done and not when its rip
    succeeds, so a title waiting for its second rip never counts as another title (PU5-R4), and a successful rip
    changes nothing `next_title` reads: VerifyFile finds the title just ripped.
  - `JobRecord.unread: bool`, `#[serde(default, skip_serializing_if = "std::ops::Not::not")]` (PU5-R10).
  - `pub fn is_done(title: &TitleRecord) -> bool` (the engine's function of that name, moved).
  - `pub fn next_title(record: &JobRecord) -> Option<usize>` (PU5-R3, PU5-R4).
  - `pub fn unread_titles(record: &JobRecord) -> Vec<usize>`: not done and `read_failures > 0`, in plan order.
  - `pub fn unread_text(record: &JobRecord) -> Option<String>`: sentence 1; None with no unread title.
  - `pub fn unfinished_text(record: &JobRecord, ejected: bool) -> Option<String>`: sentences 2 and 3.
  - `pub fn uncopied_text(ejected: bool) -> String`: sentence 4.
  - `pub fn start_count_again(record: &mut JobRecord)`: sets `unread` when a title has a read failure or the state is
    `Failed { MediaReadError, from: Ripping }` (so an older version's job gets the mark), then every `read_failures`
    and `titles_read` to 0. It is called while the record still holds the old state.

- [ ] **Step 1: Write the failing tests** in `unread.rs`, on a record of three titles (scan titles 0, 1, 2; 44, 88 and
  44 min; season 1, episodes 1, 2 and 3, 4; `suggested` false):
  - `every_title_is_tried_once_before_a_second_try`: with `titles_read` 1 and failures `[1, 0, 0]`, title 0 not done
    and title 1 verified, `next_title` is 2; with title 2 verified too it is 0; with failures `[2, 0, 0]` it is None.
  - `two_unread_titles_are_tried_again_in_plan_order`: failures `[1, 0, 1]`, title 1 verified: 0; then `[2, 0, 1]`: 2.
  - `a_disc_of_which_nothing_was_read_gets_one_pass`: `titles_read` 0, failures `[1, 1, 1]`: None.
  - `a_single_title_gets_one_try`: one title, failures `[1]`, `titles_read` 0: None.
  - `a_job_fallen_back_from_a_copy_gets_one_pass`: `copy_read_failures` 2, `titles_read` 1, failures `[1, 0]` with
    title 1 verified: None.
  - `a_title_ripped_well_whose_check_failed_gives_itself_no_second_try`: one title, `verify_failures` 1, failures `[1]`,
    `titles_read` 0: None.
  - `starting_the_count_again_keeps_the_mark`: failures `[2, 0, 0]`: after `start_count_again` the failures and
    `titles_read` are 0, `unread` is true and `next_title` is 0; the same for a record in
    `Failed { MediaReadError, from: Ripping }` with no count at all; a fresh record gets no mark.
  - `a_title_kept_after_its_second_failed_check_is_done`.
  - `the_sentence_names_the_missing_title_and_what_is_kept`: failures `[2, 0, 0]`, titles 1 and 2 verified,
    `unfinished_text(.., true)` is `title 0 (season 1 episode 1, 44 min) could not be read; 2 of 3 titles are kept; the
    disc was ejected; clean it and put it in again`.
  - `two_missing_titles_are_named_in_one_sentence`; `a_suggested_episode_is_not_named`;
    `a_films_title_has_its_length_alone` (one title, 133 min: `title 0 (133 min) could not be read; the disc was
    ejected; clean it and put it in again`); `a_title_of_no_known_length_has_no_empty_bracket`;
    `nothing_kept_says_so`; `a_failed_eject_says_to_take_the_disc_out_by_hand`;
    `the_sentence_for_a_copy`.
  - In `record.rs`: `a_record_without_the_read_counts_reads_as_zero_and_writes_back_unchanged`, for all three keys, in
    the form of the existing test for `copy_read_failures`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline unread`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `tries` is a private function: 2 when `titles_read > 0 && copy_read_failures == 0`, else 1.
  `next_title` takes the smallest `(read_failures, position)` among the titles not done with `read_failures < tries`.
  Minutes are the plan's seconds rounded to the nearest minute.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`, then `CARGO check -p lazymkv-engine
  -p lazymkv-dev -p fake-tools --locked --offline --all-targets`. Expected: PASS, and no missing field. From Task 5
  on, the `state.json` of every directly ripped job holds `titles_read`; an expected text that lists all keys gains it.
- [ ] **Step 5: Commit** `core: which title is next when some cannot be read, and what the message says`.

### Task 3: The time limit in the driver

Left out with answer 1 (c).

**Files:**
- Modify: `crates/core/src/settings.rs` (263, 309, 509 and the tests at 615, 639, 1185), the eight files of
  `crates/dev/src/cmd/decide/characterisation/` that hold `exit_wait_min` (one line each),
  `crates/tools/src/record.rs` (`Limits` 95), `crates/tools/src/makemkv.rs` (`Kill` 694, `run_makemkv` 831,
  `rip_outcome_listing` 478, `copy_outcome` 394), every `Limits` literal and `match` on `Kill` the compiler names
- Test: `crates/fake-tools/tests/makemkv_driver.rs`

**Interfaces:**
- Produces: `Settings.read_error_limit_min: u32`, default 15, 0 refused by the watchdog list as
  `read_error_limit_min is 0: it must be at least 1`; `Limits.read_errors: Duration` from it; `Kill::ReadErrors`;
  `pub const READ_ERRORS_PAST_LIMIT: &str` (sentence 5).

- [ ] **Step 1: Write the failing tests** in `makemkv_driver.rs`, with the file's helpers. The read errors come from
  `read_errors_text`, with a pause of 100 ms before each line as in
  `a_rip_that_keeps_printing_read_errors_is_never_killed_as_silent`.
  - `a_rip_that_only_prints_read_errors_is_ended_after_the_limit`: 100 errors, `read_errors` 1 s, `stall` and
    `exit_wait` 60 s, healthy share. The failure is `MEDIA_READ_ERROR` with `READ_ERRORS_PAST_LIMIT`, `timed_out` is
    true and the exit code is not 0. Assert the constant's text word for word.
  - `progress_between_read_errors_starts_the_limit_again`: 40 errors with one moved `PRGV` after each, `read_errors`
    2 s: the run ends by itself, `timed_out` false.
  - `the_stall_check_does_not_start_the_limit_again`: as the first test with `stall` 100 ms: ended by the limit, and
    the marks hold `Struggle::NoProgress`.
  - `a_long_still_stretch_without_a_read_error_is_not_ended_by_the_limit`: `STALLED_RIP`, `read_errors` 100 ms: ripped.
  - `an_early_read_error_followed_by_progress_does_not_count`: a moved `PRGV`, one read error, a moved `PRGV`, a pause
    of 1.5 s, then the saved title, `read_errors` 300 ms: ripped. This is the shape of the harmless lines of a good DVD
    rip. The first `PRGV` keeps a slow process start out of the test.
  - `read_errors_past_the_limit_with_the_share_lost_are_output`: the share lost: `Output` with `ShareUnreachable`.
  - `a_copy_that_only_prints_read_errors_is_ended_after_the_limit`: with `copy_watched`.
  - In `settings.rs`: the default, the golden text and the zero check gain the key.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test makemkv_driver`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Two values beside `last_progress`: `last_moved`, stored only when a `PRGV` moved, and
  `erring`, set by a `ReadError` line and cleared by a moved `PRGV`. The check stands after the one for `Silence` and
  before the one for `stall`. It asks no share: the outcome functions class `Kill::ReadErrors` through
  `did_not_exit`, as they do `Kill::Silence`. Amend the comments of `run_makemkv` and of the never-silent test: such a
  run is not silent, and this limit is what ends it.
- [ ] **Step 4: Run** the command of step 2, `CARGO test -p lazymkv-core --locked --offline settings`,
  `CARGO test -p lazymkv-dev --locked --offline decide` and `CARGO check -p lazymkv-tools -p lazymkv-engine
  -p lazymkv-dev -p fake-tools --locked --offline --all-targets`: about fifteen `Limits` literals in tests need the new
  field, and only the last command names them all. Expected: PASS.
- [ ] **Step 5: Commit** `tools: a run that only prints read errors is ended after read_error_limit_min`.

### Task 4: Stand-ins for a disc with unreadable titles

**Files:**
- Create: `corpus/scenarios/tv-unreadable/rip-unread-t00.txt`, `rip-unread-t01.txt`, `rip-unread-t02.txt`,
  `crates/fake-tools/tests/engine_unread.rs`

**Interfaces:**
- Consumes: the scenario `tv-mapped-season` (titles `t00-00801`, `t01-00802`, `t02-00803`; episodes 1, 2 and 3, 4 of
  season 1 of a mapped show).
- Produces, in `engine_unread.rs`:
  - `fn tv(change: impl FnOnce(&mut Limits)) -> Harness`: `Harness::with_shows` over `movie-direct`,
    `tv-mapped-season`, `tv-mapped-season-d2` and `tv-unreadable`, with the short limits of `engine_failures.rs`'s
    `limits`. In it the disc named `movie-direct` is the season's first disc, and `standin-second`, answered through
    `answer_disc` as in `engine_tv.rs`, is the second one. The third scenario lists both drives and answers `disc:0`
    (`tok0`) and `disc:1` (`tok1`).
  - `enum Bad { Fails, Never, Silent }` and `fn spoil(tools: &Path, titles: &[(&str, Bad)])`: writes
    `makemkvcon64.json` in `tools` (`h.tools()`) from the one of `tv-mapped-season-d2`, where the `disc:0` rips of the
    named keys answer with `rip-unread-<t>.txt` and exit code 1, and create a partial `.mkv`. `Never` adds a 100 ms
    pause before each of 200 read errors. `Silent` hangs after the third line. An empty list restores the good
    answers. The text goes to a file beside it that is then renamed over it, as `change_responses` does. It takes a
    path, so that an `on_spawn` action, which must be `'static`, can own a copy and call it.
  - `fn rips(h: &Harness) -> Vec<String>`: the title keys of the `mkv` spawns, in order.
- Each text file: `MSG:1005`, `MSG:3307` naming the title's own playlist and number (the index guard reads it),
  `MSG:5015`, one `PRGV` at a quarter, 24 `MSG:2003` at one offset, `MSG:5003`, `MSG:2023`, `MSG:5004`, `MSG:5037`: the
  shape of the recorded failure with made-up values.

- [ ] **Step 1: Write the test** `the_stand_ins_fail_as_the_recorded_disc_did`: with t00 `Fails` the job ends
  `Failed { MediaReadError, from: Ripping }` after the rips `["t00-00801"]`. This is today's behaviour; Task 5 replaces
  the test.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unread`. Expected: FAIL (no scenario).
- [ ] **Step 3: Write the scenario and the helpers.**
- [ ] **Step 4: Run** the same, and `CARGO test -p lazymkv-dev --locked --offline --test clone_values`. Expected: PASS.
- [ ] **Step 5: Commit** `tests: stand-ins for a disc with unreadable titles`.

### Task 5: The disc phase goes on without the unread title

**Files:**
- Modify: `crates/engine/src/steps.rs` (`is_done` 523, `current_title` 528, `rip_title` 1869, `verify_rip` 2067,
  `eject` 2211, `empty_title_directory` 2224), `crates/engine/src/owner.rs` (`persist_transition` 2961),
  `crates/engine/src/notify.rs` (tests only)
- Test: `crates/fake-tools/tests/engine_unread.rs`, `engine_failures.rs`, `engine_ipc.rs`

**Interfaces:**
- Consumes: Tasks 1, 2 and 4, and Task 3's `Limits.read_errors` and `READ_ERRORS_PAST_LIMIT`.
- Produces:
  - RipTitle, VerifyFile in `Ripping` and EmptyTitleDirectory work on `core::unread::next_title`; `current_title` is
    gone. `extraction_target` keeps its own order and uses `core`'s `is_done`.
  - RipTitle with no next title gives `DiscUnfinished` when a title is not done, before it looks for any tool, and
    `none("every planned title is ripped")` otherwise.
  - A rip of class `MediaReadError` writes sentence 7, empties the title's staging folder (an error goes to job.log),
    posts `read_failures + 1` and `unread` true, and gives `TitleUnreadable`.
  - In `Ripping`, `verify_staged` and `verify_failed` post `titles_read + 1` together with the edit that makes the title
    done (verified, or kept after its second failed check). In `Extracting` they do not.
  - `verify_rip`'s `last` is true when every other title is done, whatever its place.
  - A result `TitleRipFailed { Unknown }` of RipTitle or of VerifyFile in `Ripping`, while the record's `unread` is set
    and a title is not done, is given as `MediaReadError` with its message, and `; <sentence 1>` when a title is unread
    now (PU5-R10). This is done at one place, where the two steps are called, so no path is missed. A cancelled result
    is not touched.
  - Eject in `Ripping` gives `Ejected` or `EjectFailed` with `unfinished_text`; the ejector's own reason stays in
    job.log. Eject in any other state is as today.
  - `persist_transition` calls `start_count_again` when the event is `MediaArrived`, or `Retry` from
    `Failed { MediaReadError, .. }`, before it sets the new state. `route` pushes the same edit into `Job::edits` of a
    waiting job whose disc arrives, so it lands with the job's return (PU5-R5).

- [ ] **Step 1: Write the failing tests** in `engine_unread.rs`. "Restored" means `spoil` with an empty list.
  - `one_unreadable_title_is_tried_twice_and_the_disc_is_ejected` (replaces Task 4's test): t00 `Fails`. The rips are
    `[t00, t01, t02, t00]`; the ejector was called once, for `tok0`; the state is
    `Failed { MediaReadError, from: Ripping }`; the record's message is sentence 2 with `2 of 3 titles are kept`; the
    notifications are one `failed`, ending in `; try the other drive`, and no `disc_done`; job.log holds sentence 7
    twice; the drive is not marked struggling at the end.
  - `a_title_that_reads_on_its_second_try_files_the_job`: an `on_spawn` action for t02's rip restores the answers. The
    job is `Filed` with no command, and the notifications are `disc_done` and `filed`.
  - `an_unreadable_last_title_is_tried_again_at_once`: t02 `Fails`: `[t00, t01, t02, t02]`.
  - `two_unreadable_titles_are_both_named`: t00 and t02: `[t00, t01, t02, t00, t02]`, and the message names both.
  - `a_disc_of_which_nothing_can_be_read_gets_one_pass`: all three: `[t00, t01, t02]`, `no title is kept`, ejected.
  - `a_film_that_cannot_be_read_is_tried_once_and_ejected`: scenario `movie-direct-read-errors`: one rip, one eject.
  - `a_title_that_never_stops_failing_is_ended_and_the_others_are_ripped`: t00 `Never`, `read_errors` 1 s: the first
    line of sentence 7 carries sentence 5, and t01 and t02 are verified. (With answer 1 (c) this test is left out.)
  - `a_silent_title_is_killed_and_the_next_one_is_ripped`: t00 `Silent`, `exit_wait` at `floor()`.
  - `nothing_of_an_unread_title_is_left_on_staging`: after the first test's end, t00's rip folder holds no file, and
    t01's and t02's hold one each.
  - `a_drive_that_answers_nothing_after_an_unreadable_title_leaves_the_job_resumable`: t00 `Fails`, and an `on_spawn`
    action for its rip replaces `drive-list.txt` by one without the drive. The state is
    `Failed { MediaReadError, from: Ripping }`, the message holds both the listing's sentence and sentence 1, and the
    disc was not ejected. The disc is taken out and put in again while the list is still broken: the same state and the
    same job ID, though the count started again. With the list and the answers restored, the disc taken out and put in
    once more files the same job.
  - `a_failed_eject_says_both_things`: `fail_next("stuck")`: `failed` with sentence 3 and `eject_failed`.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unread`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Change the tests whose outcome changes.** In `engine_failures.rs`:
  `read_errors_with_a_failed_title_fail_the_job_as_media_read_error` and
  `a_disc_with_read_errors_ends_failed_and_says_to_try_the_other_drive` expect one eject;
  `a_silent_rip_is_killed_and_fails_as_media_read_error_with_no_eject` becomes `.._and_the_disc_is_ejected`, with
  sentence 2 as the message and `RIP_SILENT` in job.log. `engine_ipc.rs`'s
  `a_media_read_error_failure_message_says_try_the_other_drive` feeds `TitleRipFailed` by script and stays. No other
  test may change its expectation without a line in the ledger.
- [ ] **Step 5: Run** `CARGO test -p fake-tools --locked --offline --test engine_unread --test engine_failures --test
  engine_ipc --test engine_disc_phase --test engine_restart --test whole_job` and `CARGO test -p lazymkv-engine
  --locked --offline`. Expected: PASS.
- [ ] **Step 6: Commit** `engine: one unreadable title no longer stops the disc`.

### Task 6: A whole-disc copy that cannot be read is ejected too

Left out with answer 3 (b).

**Files:**
- Modify: `crates/core/src/job.rs` (`copy_line` 901), `job/tests.rs`, `crates/engine/src/steps.rs` (`eject`,
  `read_failure` 2683)
- Test: `crates/fake-tools/tests/engine_disc_phase.rs`

**Interfaces:**
- Consumes: `uncopied_text` (Task 2).
- Produces: the two rows for `Copying`. `CopyFailed` of any other class, and with `second: true`, is as today. Eject
  in `Copying` gives `Ejected` or `EjectFailed` with sentence 4. `read_failure` writes the reason to job.log (sentence
  7) and deletes the failed copy's folder at the first failure as at the second, under the same `copy_is_complete`
  check (PU5-R8). A restart before the eject copies again, as `resume(Copying)` does today.

- [ ] **Step 1: Write the failing tests.**
  - `job/tests.rs`: `a_copy_that_cannot_be_read_is_ejected_and_waits_for_its_disc`; amend
    `reinserting_the_disc_after_a_copy_read_failure_restarts_the_copy_from_scratch` and the assertions at 1255
    (`Copying` rejects `Ejected` no longer) and 1296; `a_cancelled_copy_leaves_the_disc_in` (class `Unknown` still
    gives `Failed` with no Eject).
  - `engine_disc_phase.rs`: `a_copy_that_fails_on_read_errors_fails_and_a_second_time_falls_back` becomes
    `a_copy_that_fails_on_read_errors_ejects_and_a_second_time_falls_back`: one eject and sentence 4 after the first
    failure; the disc in again copies again; the second failure falls back while the disc is in, as today.
    `a_silent_copy_is_killed_and_fails_as_a_read_error` expects the eject and sentence 4, with the driver's sentence in
    job.log. New: `nothing_of_a_failed_copy_is_left_on_staging` after the first failure. New:
    `a_film_fallen_back_from_a_copy_gets_one_pass`: the scenario's rip answer is replaced by that of
    `movie-direct-read-errors` before the second insertion: one `mkv` run, two ejects in all, sentence 2 for that
    title.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline job::` and `CARGO test -p fake-tools --locked
  --offline --test engine_disc_phase copy`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** both again, and `--test engine_copy`. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a disc that cannot be copied is ejected with its message`.

### Task 7: The disc comes back

**Files:**
- Modify: `crates/engine/src/owner.rs` (`retry` 4493, `deliver` 4533), `crates/engine/src/ipc_server.rs` (beside
  `no_retry` 214)
- Test: `crates/fake-tools/tests/engine_unread.rs`

**Interfaces:**
- Produces: `pub(crate) fn waits_for_its_disc(id: &str) -> String` (sentence 6). `retry` answers with it, as an error,
  for a job in `Failed { class: MediaReadError, from }` with a disc-phase `from` and no disc in a drive. `deliver`
  drops a queued `Retry` of such a job before `without_disc`, gives the token on and writes sentence 6 to job.log. A
  successful eject that ends in `Failed` clears `Job::disc` at once, so a `retry` sent before the drive reports the
  removal is refused as well. A failure of class `Unknown` with the disc out is as today
  (`a_retry_with_the_disc_absent_feeds_media_removed_and_frees_the_token` stays unchanged).

- [ ] **Step 1: Write the tests.** The three marked (new code) fail first; the others pin what Tasks 1 to 6 give, and a
  failure there is a finding for the task that owns the code.
  - `the_disc_in_again_rips_only_the_missing_title`: t00 `Fails`; then the answers restored and the disc in `tok0`
    again. One more rip, of t00; `attempts` of t01 and t02 stay 1 and their staged files keep size and time; `Filed`
    under the same job ID, with `resumed`, `disc_done` and `filed` after the `failed`.
  - `the_other_drive_can_finish_the_disc`: the same disc in `tok1`, whose answers are never spoiled: one rip with
    `disc:1`, and the eject names `tok1`.
  - `a_disc_still_unreadable_gets_one_more_try_and_comes_out_again`: put in again with t00 still `Fails`: one rip of
    t00 and a second `failed` (PU5-R4).
  - `another_disc_goes_through_while_one_waits_for_a_title`: `standin-second` in `tok1` is ripped and ejected in
    between, and the first job's record is unchanged. The test asserts the second disc's `disc_done`, not its filing.
  - `a_retry_with_the_disc_out_is_refused_and_the_job_can_be_discarded` (new code): sentence 6, the state and the
    message unchanged; then `discard` works.
  - `a_queued_retry_is_dropped_when_the_disc_was_taken_out` (new code): `fail_next("stuck")` for the first disc's eject;
    `standin-second` holds the token with a `Silent` rip (a changed `disc:1` answer); `retry` for the first job is
    queued; `tok0` is emptied; the second job is cancelled. The first job is still `Failed` with its message, and
    job.log holds sentence 6.
  - `a_retry_after_a_failed_eject_tries_the_title_again` (new code): the disc still in: `retry` starts the count again.
  - `a_disc_pulled_after_an_unreadable_title_starts_the_count_again` (Review Focus 1): t01 is `Silent`, and the disc is
    removed during its rip. With t00 alone spoiled it is put in again: the rips from then on are
    `[t00, t01, t02, t00]`.
  - `a_cancel_and_a_retry_keep_the_count` (Review Focus 4): t00 `Fails` and t01 is `Silent`: `cancel` during t01, then
    with t00 alone spoiled `retry`: in all, t00 is ripped twice.
  - `a_title_that_failed_its_check_and_then_cannot_be_read_keeps_both_counts` (Review Focus 5).
  - `a_lost_share_after_an_unreadable_title_waits_and_goes_on`: t00 and t01 `Fails`, and an `on_spawn` action for t01's
    rip makes the staging root unreachable, so t01's failure is `Output`: `AwaitingShare`, t01 has no read failure. With
    t00 alone spoiled the root answers again: t00 is ripped twice in all, and t01 is verified.
  - `a_full_share_after_an_unreadable_title_waits`: the same with no free bytes on staging: `AwaitingSpace`.
  - `a_licence_message_after_an_unreadable_title_waits`: t01's answer holds the licence line of
    `movie-direct-rip-licence`: `AwaitingMakeMkv`, t00's count is 1, no eject.
  - `a_disc_cleaned_while_its_job_waits_starts_the_count_again`: as the lost-share test, but the disc is taken out and
    put in again before the share answers: t00 is tried first again and gets two tries.
  - `a_restart_between_two_titles_keeps_the_count`: `run_until_event` at the first `TitleUnreadable`, `restart`: the
    same rips in all as without it, and the disc is ejected once.
  - `a_restart_before_the_eject_ejects_the_disc`: `run_until_event` at `DiscUnfinished`, `restart`: no more rip, one
    eject, `Failed` with sentence 2.
  - `a_restart_after_the_eject_waits_for_the_disc`: as before, but the disc is taken out before `restart`: the job is
    `Ripping` and not failed, no notification; the disc in again goes on with a fresh count.
  - `a_job_an_older_version_failed_rips_only_what_is_missing`: a `state.json` in `Failed { MediaReadError, from:
    Ripping }` with t00 not verified and none of the new keys, the disc in the drive; `retry` rips t00 and files the
    job.
  - `a_job_that_waits_for_a_title_keeps_its_files_through_a_cleanup_pass`: the clock 400 days later, one pass: t01's
    and t02's staged files are there.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unread`. Expected: the three marked
  fail.
- [ ] **Step 3: Implement** the refusal and the dropped `Retry`.
- [ ] **Step 4: Run** it again, with `--test engine_ipc --test engine_restart`. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a job that waits for a title goes on when its disc comes back`.
- [ ] **Step 6: The whole-branch review** (controller): one fresh reviewer on opus over the whole diff, given this
  plan's rulings and state table; one fix wave, its own commit, and a second look at the fixes.
- [ ] **Step 7: Stop for the owner:** the word to push the branch and open the draft pull request, for CI on three
  systems. Report every PU5-E ruling with its reason and its cost if wrong.

### Task 8: Documents and close (controller)

**Files:**
- Create: `docs/phase5/unreadable-title.md`
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, `docs/superpowers/specs/2026-11-24-phase-3-design.md`,
  `docs/phase3/failures.md`, `docs/phase3/whole-disc-copy.md`, `README.md`

- [ ] **Step 1: Read CI** on the pushed head. Fix what it finds, each fix in the task's own words. A new push is asked
  for again.
- [ ] **Step 2: The notes**, in the form of `docs/phase3/failures.md`: what changed, how a disc with one unreadable
  title looks to the owner (a made-up notification and `status` line), the owner's answers, the rulings PU5-R and
  PU5-E with their cost if wrong, "What the recordings show" with the open value of the limit, known limits, counts.
- [ ] **Step 3: The spec.** 6.2 step 8 and 10.3 lose their "Planned" words and say what is built; 6.3's last paragraph
  and 10.3 say that a copy's first read failure ejects; 10.1's table has the new rows; 10.2's `MediaReadError` row says
  that the other titles go on and only the missing ones are ripped later; 10.4 gains the time limit and says a silent
  title is put off; 12's `failed` row says the message names the missing titles; 14 gains `read_error_limit_min | 15 |
  minutes without progress, with read errors, after which a rip or copy is ended (10.4; provisional, one recorded
  failure)`; 16.1's PU-5 says it is built, by which pull request, and what stays for a later design; the list of
  values the owner can still change loses the two of PU-5 once they are answered. 10.3 also says what the look at the
  slot-loading drive showed (question 6).
- [ ] **Step 4: The phase 3 papers.** Part 9.2 and Z14 of the phase 3 design, `failures.md` and `whole-disc-copy.md`
  (T36-R15) gain one dated line each that points to the notes.
- [ ] **Step 5: `README.md`** gains one line beside "It asks when it is unsure": `**One bad spot does not stop a
  disc.** The other titles are ripped, the disc comes out, and the message says which title is missing. Clean the disc
  and put it in again: only that title is ripped.`
- [ ] **Step 6: Run** `scripts/phase0/check-names.sh`, commit `docs: one unreadable title no longer stops the disc`.
- [ ] **Step 7: Stop for the owner:** the word to push the documents and mark the pull request ready. The merge is the
  owner's. The mini PC gets the build with its next install, asked for by name, after the look of question 6. No run on
  a real disc is planned: no disc that is known to be damaged is at hand (question 5).

## Not in this plan

- Filing the good episodes while one is missing, or giving up on a title for good. Until that has its own design, a
  job whose title can never be read waits until it is discarded.
- A disc whose scan or fingerprint fails on a read error (PU5-R14).
- A limit for a run whose progress creeps on between read errors. No recording shows one.
- A reminder for a job that has waited long (question 4).
- Any change to when a drive is marked as struggling, and to the class of a title that fails without a read error.
