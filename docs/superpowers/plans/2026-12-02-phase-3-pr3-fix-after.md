# Phase 3 Pull Request 3: Fix-after Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A filed job can be changed from the terminal while its rip is kept: `lazymkvctl review` on a filed job asks
every track, and the job is filed again by spec 7's replace rules. The eight decisions of 2026-12-01 that the owner gave
to this pull request are built with it.

**Architecture:** The reducer already takes `ReFinalise` from `Filed` to `Decided`. The engine gains the `refinalise`
action of `review_action`: it checks the answers on the owner thread, checks on a worker thread that the rip is there,
saves the answers and delivers `ReFinalise` once the file-phase slot is free. Each title's record keeps the file the job
put in the library (`in_library`). Decide leaves those files out of what it reads of the library (Z26), and File
replaces a job's own file only while it matches that record. `lazymkvctl review` asks a filed job's items and sends
`refinalise`.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools`,
GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"; its parts 6.6, 6.7, 6.8, 7, 11 and 13
item 3). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec") sections 5, 7
("Overwriting", "Retention"), 10.1 and 11. Beside them: `docs/phase3/review.md` ("the notes"), sections "The owner's
decisions (2026-12-01)", "What pull request 3 takes from these decisions" and "What is left for pull requests 3 to 5
that this one met"; and `docs/phase3/remembered-streams.md` for the second-rip rule that `main` holds since `ad1e909`.

This plan covers pull request 3 of the design's part 13. Pull requests 4 to 7 each get their own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). No new crate: `Cargo.lock` does not change.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task.
- Nothing is pushed and no pull request is opened without the owner's word (prerequisites 2 and 3).
- No title of the owner's discs, job ID, host, share, user name or drive serial in the repository or the ledger.
  `scripts/phase0/check-names.sh` exits 0 before every commit.
- No subtitle text in any file the engine or a test writes into a job folder, a recording, `job.log`, `engine.log` or a
  push message. Test fixtures use made-up lines.
- `core` stays pure: no file, clock or process access (RP19). A share is never read on the engine's owner thread. Share
  reads run on a step, check or worker thread.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1.
- The engine never overwrites a library file it did not create in the same job, and deletes nothing inside a library
  root except what spec 7 names (design part 4). In this pull request that is: a job's own file that still matches its
  record, replaced or deleted by File; and the job's own files in `.lazymkv-partial`.
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched. The engine never writes
  `audio-labels.json` or `subtitle-labels.json` (T5-R15).
- Documents: plain short sentences, no long dashes, lines of at most 120 columns.
- Rulings made while executing are labelled T33-E1, T33-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-02-phase-3-pr3-fix-after/progress.md` (git-ignored) and carried into the notes by Task 15.
  This plan's own rulings are T33-R1 to T33-R17.

## Owner prerequisites and decisions

| # | What | When |
|---|---|---|
| 1 | Reading this plan, and answers to the four questions below (or "as recommended") | before Task 0 |
| 2 | The word to push the branch and open it as a draft pull request | end of Task 14 |
| 3 | Marking the pull request ready for review | end of Task 15 |

## Questions for the owner

The plan is written for the recommended answer of each. Another answer changes only the tasks named.

**Answered by the owner on 2026-12-02: the recommended answer for each of the four ("As recommended").** No task
changes. The owner approved the plan with these answers on the same day.

1. **A title that is no longer wanted.** The design's part 7 gives fix-after a third filing rule: a title that is no
   longer wanted has its filed file deleted. Only a title answer can make a title not wanted, and title answers arrive
   with pull request 4 (T32-R1). Options: (a) pull request 4 builds this rule with the title answers, where a whole job
   can test it; (b) this pull request builds the deletion now, with no whole job that reaches it. Recommended: (a).
   With (b), Task 10 gains the rule and a test on a hand-made record.
2. **Which dataset copies a discard removes.** The owner decided that a dataset copy that finishes after a discard is
   removed. The design's part 6.8 still says nothing under `tuning_root` is deleted. Options: (a) the cleanup pass
   removes the dataset folder of every discarded job whose copy is marked dropped, at any pass, so a share that was
   down and files an earlier failed attempt left are covered too; (b) only the copy that ran through the discard is
   removed, once, when it ends. Recommended: (a). With (b), Task 7 becomes a removal at the copy's end in the owner.
3. **The day in the refusal.** The design says a refused fix-after says when the rip was deleted. The engine does not
   record when the cleanup deleted a rip. Options: (a) the refusal names the day the job's retention ended, which the
   record gives; (b) the cleanup reports each deletion and the record gains the day. Recommended: (a). With (b), Tasks
   8, 11 and 12 gain a record key and the pass's report.
4. **A fix-after with no answer.** The design does not say whether a filed job may be filed again unchanged. Options:
   (a) refused, naming that nothing was changed; (b) filed again as it stands, which costs one remux. Recommended:
   (a). With (b), Tasks 12 and 13 drop one refusal each.

## This plan's rulings

- **T33-R1 (what fix-after answers).** Track answers only, as pull request 2. An `overrides` value that holds
  `identity`, `season` or `titles` is still refused with `this version does not take <key> answers yet`. A filed job's
  sheet has no collision item.
- **T33-R2 (an answer is needed).** `refinalise` with no answer and no label is refused (question 4).
- **T33-R3 (while the rip is there).** The engine accepts `refinalise` when the job is `Filed`, no re-filing of it is
  queued, its retention has not ended (the test the cleanup uses), and a worker thread finds one ripped file for each
  title on the staging share. A refusal names the day the retention ended (question 3), or the folder that holds no
  ripped file, or why the staging share did not answer. Nothing is saved on a refusal.
- **T33-R4 (the job's own files).** Each title's record gains `in_library`: the path, size and modification time of the
  file the job last put in the library for it. File writes it beside `filed`. VerifyFile replaces `filed` and leaves
  `in_library`. A record written before the key existed gets it from `filed` when `ReFinalise` is delivered. "The
  job's own file" below means a file at a path of an `in_library` entry with that entry's size and modification time.
- **T33-R5 (the same path).** File checks that the file at the final path is the job's own, then puts the partial file
  in its place with one replacing rename (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows). If wrong: a file
  that takes the place of the job's own between the check and the rename, a few milliseconds, is replaced. The other
  way, moving the old file aside first, leaves the library without the film if the engine stops between the two moves.
- **T33-R6 (another path).** The new file is filed first. The job's old file is then deleted if it is still the job's
  own. A file that no longer matches, or that cannot be deleted, is left with the note `old_file_kept`. A folder the
  deletion leaves empty is left: spec 7 names only the file.
- **T33-R7 (a replace answer is used once).** Any hold for a collision found at filing forgets the job's earlier
  collision answer for that path, so the sheet asks again. Once a job files, its `replace` answers are forgotten.
  `keep_both` answers stay, so a job filed under a copy label is filed there again. A `replace` answer never applies to
  the job's own file. If wrong: after a hold for a folder that would not open, the owner types `replace` once more.
- **T33-R8 (the copy label).** `FileDecision` gains `copy`, the keep-both label of its path, written only when there is
  one. A collision item of a path with a copy label offers only `keep_both`.
- **T33-R9 (the put-back's landing).** A put-back across volumes lands its copy at
  `<library root>/.lazymkv-partial/<job id>-<key>.put-back.partial`. The cleanup deletes a discarded job's files in
  that folder whose names start with `<job id>-` and end with `.partial`, and DeletePartialFile removes the landing.
- **T33-R10 (the discard warning).** `discard_preview` also returns `kept_files` and `kept_bytes` for a `replaced`
  folder the discard keeps. The question then says what is kept (sentence 5 below).
- **T33-R11 (a dropped copy's dataset).** Question 2's recommended answer. `recordings` and every other folder under
  `tuning_root` stay untouched, and so does the dataset of a discarded job whose copy had landed before the discard.
- **T33-R12 (what is carried over).** `remember` takes the remembered file the job's plan applied (the job folder's
  `remembered.json`). An audio track that file marked as commentary, dropped again and not answered in this job, is
  stored as commentary, but only where that file's track answers applied (the second-rip rule). A title that file
  ignored is kept as it was, unless the new file already holds that title. With an answer of the job's own for which
  titles to file, nothing is carried for titles. A job copy that cannot be read writes no remembered file and says so
  in `job.log`.
- **T33-R13 (the terminal on a filed job).** Every item of the sheet is asked. With no changed answer nothing is sent.
  The last question offers no discard. The sentences are listed below.
- **T33-R14 (a re-filing that is held).** A re-filed job whose decision raises a new reason, or meets a file that no
  longer matches its record, is held at the gate as any job. It can be answered or discarded there. A discard deletes
  its rip and leaves its library file, and history then shows the job as discarded.
- **T33-R15 (a queued re-filing).** A job queued to file again is left out of cleanup passes. A restart before the
  slot is granted loses the queue: the job stays filed, its file is untouched, and the saved answers apply with the
  next re-filing.
- **T33-R16 (two titles held at filing).** No stand-in job files two titles before pull request 4. Ruling T32-E23's
  case is pinned here by unit tests on the library read and by the one-title whole jobs, which run the same code. Its
  own whole-job test is written with pull request 4.
- **T33-R17 (wording).** No reading of a real sheet is planned. The new sentences are listed here for the owner to
  check with the plan.

### New sentences

On the terminal (`lazymkvctl`):

1. `File it again with these changes?  y yes   n not yet     [Enter = n]`
2. `Accepted. The job is queued to file again; watch it with: lazymkvctl watch`
3. `Your answers change nothing, so the job stays as it is filed.`
4. Without a terminal: `To change it, run lazymkvctl review <job> at a terminal, or give --answer ID=WORD and --yes.
   An ID is "sub 9" or "audio 2" for a track.`
5. `Discard deletes job <job>'s rip: <n> files, <size>. It keeps <k> library file(s) that replace moved aside (<size>)
   in this job's replaced folder until its retention ends. The disc would have to be ripped again. Type discard to go
   on:`

On the sheet of a filed job that cannot be filed again (written in `core`):

6. `This job's rip was kept until <day month> and is deleted, so the job cannot be filed again. To change it, rip the
   disc again (rip-again).`
7. `This job's rip is no longer on the staging share, so the job cannot be filed again. To change it, rip the disc
   again (rip-again).`
8. `The staging share does not answer (<why>), so the job cannot be filed again now.`

The engine's refusals of `refinalise`:

9. `job <id> is <state>: only a filed job can be filed again`
10. `job <id> is already queued to file again`
11. `job <id>'s rip was kept until <YYYY-MM-DD> and is deleted: to change the job, rip the disc again (rip-again)`
12. `job <id>'s rip is not on the staging share (<folder> holds no ripped file): to change the job, rip the disc again
    (rip-again)`
13. `the staging share did not answer (<why>), so the rip of job <id> could not be checked; nothing was changed`
14. `job <id>: no answer was given, so there is nothing to file again`
15. `"<action>" is not a review action (approve, refinalise)`

## Where each decided item is built

| The owner's decision (the notes, 2026-12-01) | Task | The test that pins it |
|---|---|---|
| Carry remembered answers over (a, 2) | 1, 2 | `a_commentary_an_earlier_file_marked_stays_commentary` |
| Refuse a remembered file of a newer format (a, 3) | 2 | `a_newer_remembered_file_is_left_alone_and_the_job_files` |
| Warn in the discard question (a, 5) | 6 | `the_discard_question_says_what_is_kept` |
| Remove a dataset copy that ends after a discard (a, 8) | 7 | `a_copy_that_ends_after_a_discard_is_removed` |
| A job's own filed file is no collision, Z26 (b, 1) | 8 to 10 | `the_jobs_own_file_at_the_final_path_is_no_collision` |
| Only "keep both" on a copy-labelled path (b, 2) | 3 | `a_collision_on_a_copy_labelled_path_offers_only_keep_both` |
| Ask again after a hold for a file that appeared (b, 3) | 4 | `a_file_that_appears_after_the_move_is_asked_again` |
| The put-back's copy lands in `.lazymkv-partial` (b, 4) | 5 | `the_put_back_lands_in_the_partial_folder` |
| `lazymkvctl review` on a filed job (T32-E18) | 11 to 13 | `guided_answers_on_a_filed_job_send_refinalise` |

## Review Focus

1. A fix-after whose rip is gone, whose retention has ended, or whose staging share does not answer: refused naming
   which, nothing saved, the job still `Filed`, its file untouched. Tests in Task 12.
2. A library file that someone changed or replaced between the filing and the fix-after (another size, the same size
   and another time, a folder in its place): left alone, and the job held or noted. Tests in Tasks 9, 10 and 14.
3. A program that holds the library file open during the replace, as a media server playing it does: the step fails,
   the old file is whole, and a retry files it. Tests in Tasks 10 and 14.
4. A restart in the middle of a re-filing, and a cleanup pass or the end of the retention while a re-filing waits for
   the slot: the film is never missing from the library, and the rip is not deleted. Tests in Tasks 12 and 14.
5. Input that ends in the middle of a filed job's questions, and Enter at every question: nothing is sent, and the job
   stays as it is filed. Tests in Task 13.

---

Branch `phase-3-fix-after` from this plan's commit, which sits on `origin/main` at `ad1e909`.

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-02-phase-3-pr3-fix-after/progress.md` (git-ignored ledger)

- [ ] **Step 1: Check the base.** `git fetch origin`, then `git merge-base --is-ancestor ad1e909 HEAD` exits 0. If
  `origin/main` has moved, merge it in (a merge, so no commit is re-dated) and say so in the ledger.
- [ ] **Step 2: Baseline.** Run the whole run of Global Constraints. Expected: 0 failed, apart from the two layer-2
  tests the Mac skips for want of `mkvmerge`, which `CI=1` reports as failed (T32-E3). Write passed, failed and ignored
  to the ledger as N0, with the owner's answers to the four questions.

### Task 1: Remember carries the earlier file's answers over

**Files:**
- Modify: `crates/core/src/decision.rs` (`remember`, its tests), `crates/core/src/plan/mod.rs` (one test call)
- Modify: `crates/engine/src/steps.rs` (`remembered_decision` passes `None` until Task 2)

**Interfaces:**
- Consumes: `remembered::{track_answers, TrackAnswers, apply_audio, match_title}`.
- Produces: `pub fn remember(fingerprint: &str, disc: &Disc, plan: &Plan, decisions: &[FileDecision],
  overrides: &Overrides, earlier: Option<&Remembered>) -> Result<Remembered, String>`. `earlier` is the remembered
  decision the job's plan applied. `None` gives exactly what the function gives today.

Rules (T33-R12):
- A dropped audio stream that `overrides` does not name is stored as `AudioOverride::Commentary` when
  `track_answers(earlier, disc, planned.title)` is `Given(found)` and `apply_audio(&found.audio, &title.streams)` gives
  `Commentary` for it. Otherwise `Drop`, as today.
- When `overrides.titles` is empty, each title of `earlier` whose role is `Ignored` and which `match_title` matches to
  no scan title the new file already holds is appended unchanged, after the planned titles, in `earlier`'s order.

- [ ] **Step 1: Write the failing tests** in `decision.rs`'s `tests`, on the fixtures of the existing `remember` tests:
  - `a_commentary_an_earlier_file_marked_stays_commentary`: `earlier` holds the planned title with one audio entry
    `Commentary`; the decision drops that stream; `overrides` is empty. The new file's entry for that signature is
    `AudioOverride::Commentary`. With `earlier` `None` it is `AudioOverride::Drop`.
  - `an_earlier_commentary_is_not_carried_when_the_stream_list_differs`: the same, with `earlier`'s `streams` listing
    one stream more than the scan: the entry is `Drop`.
  - `the_owners_answer_for_the_track_wins_over_the_earlier_file`: `overrides.audio` names the stream with `Drop`: the
    entry is `Drop`.
  - `titles_an_earlier_answer_ignored_are_carried_over`: `earlier` holds the planned title and a second title with role
    `Ignored`; the new file holds both, the ignored one last and equal to `earlier`'s entry.
  - `an_ignored_title_the_new_file_already_holds_is_not_carried_twice`: `earlier` ignores the title the plan now files:
    the new file holds that title once, under its planned role.
  - `an_answer_for_which_titles_to_file_carries_no_earlier_title`: with `overrides.titles` not empty, the new file's
    titles are that answer's, as today.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline decision::tests`. Expected: FAIL to compile, the
  function takes five arguments.
- [ ] **Step 3: Implement**, and give every existing call of `remember` a last argument `None`.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-engine --locked --offline remember`. Expected: PASS.
- [ ] **Step 5: Commit** `core: remember carries an earlier file's commentary and ignored titles over`.

### Task 2: The store refuses a newer remembered file, and the engine hands remember the job's copy

**Files:**
- Modify: `crates/engine/src/store.rs` (`write_remembered`), `crates/engine/src/steps.rs` (`remembered_decision`)
- Test: `crates/engine/src/store.rs` (its `tests`), `crates/fake-tools/tests/engine_file_phase.rs`

**Interfaces:**
- Consumes: `remember` (Task 1); `store::remembered_file(path, fingerprint)`; `store::refuse_foreign`.
- Produces: `Store::write_remembered` returns `ErrorKind::InvalidData` with `<path>: <reason>` and writes nothing when
  the existing file is not JSON that passes `check_format(REMEMBERED_FORMAT)`, as `write_drives` does.

- [ ] **Step 1: Write the failing tests.**
  - In `store.rs`: `a_remembered_file_of_another_major_version_is_never_overwritten`: a file with format
    `lazymkv remembered v2` is there; `write_remembered` is Err of kind `InvalidData` whose text holds
    `lazymkv remembered v2`; the file's bytes are unchanged. A file with format `lazymkv remembered v1.3` is replaced.
  - In `engine_file_phase.rs`, on `movie-direct-two-subs`:
    `a_newer_remembered_file_is_left_alone_and_the_job_files`: `<data>/remembered/<fingerprint>.json` holds format
    `lazymkv remembered v2` before the disc goes in. The job is held as the file's other review tests hold it, is
    approved with one subtitle answer, and reaches `Filed`. The file's bytes are unchanged, and `job.log` holds a line
    that starts `remember: ` and names the file and `lazymkv remembered v2`.
  - `a_reviewed_jobs_new_remembered_file_keeps_an_ignored_title_of_the_earlier_one`: after the pattern of
    `a_differing_job_approved_with_an_answer_is_remembered_for_its_own_list`, with one more title of role `ignored` in
    the seeded file, whose source file the scan does not list. After the approval with an answer and the filing, the
    new file still holds that title, unchanged.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline store::tests::a_remembered` and
  `CARGO test -p fake-tools --locked --offline --test engine_file_phase remembered`. Expected: FAIL on the new tests.
- [ ] **Step 3: Implement.** `write_remembered` calls `refuse_foreign(&path, REMEMBERED_FORMAT)` before it writes.
  `remembered_decision` reads `<job folder>/remembered.json` with `remembered_file`: absent is `None`; a copy that
  cannot be read is the Err, so `remember_answers` writes its one `remember: <error>` line and no file (T33-R12).
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a newer remembered file is refused, and remember reads the job's earlier copy`.

### Task 3: The copy label, and only "keep both" on a copy-labelled path

**Files:**
- Modify: `crates/core/src/decision.rs` (`FileDecision`, `decide`), `crates/core/src/review_doc.rs`
  (`collision_item`, `build`)
- Modify: every `FileDecision { .. }` literal, which gains `copy: None`: `crates/core/src/job/tests.rs`,
  `crates/core/src/review_doc.rs`, `crates/dev/src/cmd/decide.rs`, `crates/dev/src/cmd/sheet.rs`
- Test: `crates/ctl/src/review_cmd.rs` (its `tests`)

**Interfaces:**
- Produces: `FileDecision.copy: Option<u32>`, after `path`, with
  `#[serde(default, skip_serializing_if = "Option::is_none")]`: `Some(n)` exactly when the keep-both rule built `path`
  with the copy label `n`. A decision without one writes no key, so every stored document keeps its bytes.
- Produces: a collision item whose title's decision has `copy` `Some` has `answers == ["keep_both"]` (T33-R8).

- [ ] **Step 1: Write the failing tests.**
  - In `decision.rs`, in the existing keep-both tests: the decision with `copy_labels_taken: 1` has `copy == Some(3)`;
    a plain decision and a `replace` decision have `copy == None`; and
    `a_decision_without_a_copy_label_writes_no_copy_key`.
  - In `review_doc.rs`: `a_collision_on_a_copy_labelled_path_offers_only_keep_both`: with `path_collision` and
    `copy = Some(2)` on the fixture's decision, the item's `answers` are `["keep_both"]`; `question(item)` ends
    `k keep both     [Enter = leave unanswered]` and holds no `r `; `check` of a `replace` answer for that path is Err
    `"replace" is not an answer for t00-00801 collision (keep_both)`.
  - In `review_cmd.rs`: `a_collision_that_offers_only_keep_both_refuses_the_letter_r`: on a collision fixture whose item
    offers only `keep_both`, input `r\nk\ny\n` prints `That is not one of the choices.` once and sends `keep_both`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline copy` and
  `CARGO test -p lazymkv-core --locked --offline keep_both`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS, the goldens unchanged.
- [ ] **Step 5: Commit** `core: a decision records its copy label, and a copy-labelled collision offers only keep both`.

### Task 4: A replace answer is used once

**Files:**
- Modify: `crates/engine/src/review_store.rs`, `crates/engine/src/steps.rs` (`collided_noting`, `file`)
- Test: `crates/engine/src/review_store.rs` (its `tests`), `crates/fake-tools/tests/engine_file_phase.rs`

**Interfaces:**
- Produces: `pub(crate) fn forget_collisions(job_dir: &Path, keep: &dyn Fn(&CollisionAnswer) -> bool)
  -> Result<bool, String>`: rewrites `review.json` without the collision answers `keep` refuses, every other answer
  and the `reviews` list unchanged; `Ok(true)` when the file changed; a missing file is `Ok(false)`.

Rules (T33-R7):
- `collided_noting`, before it posts its record edit, forgets every collision answer for the held path
  (`settings::same_path`) and, when one was forgotten, writes the `job.log` line `<key>: the earlier answer for <path>
  is forgotten, so the sheet asks again`. An Err of the write gives `FileFailed { Unknown }` with its sentence, and no
  hold.
- `file`, after its last title is filed and `remember_answers` has run, forgets every `Replace` answer and, when one
  was forgotten, writes `the replace answers of this filing are used and forgotten`. An Err is one `job.log` line and
  changes nothing else.

- [ ] **Step 1: Write the failing tests.**
  - In `review_store.rs`: `forgetting_a_collision_answer_keeps_every_other_answer_and_the_reviews`.
  - In `engine_file_phase.rs`, beside
    `a_file_that_appears_after_the_move_holds_the_job_and_says_where_the_library_file_is`:
    `a_file_that_appears_after_the_move_is_asked_again`: after that hold, `review.json` holds no collision answer
    for the path; an `approve` with no answer leaves the job held again with `path_collision`, and the file that
    appeared keeps its bytes; the `review` document shows a collision item whose `file` evidence gives that file's
    size.
  - `a_used_replace_answer_is_forgotten_once_the_job_files`: after a `replace` filing, `review.json` holds no `replace`
    answer and still holds the job's track answer.
  - `a_keep_both_answer_stays_after_the_job_files`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline review_store` and
  `CARGO test -p fake-tools --locked --offline --test engine_file_phase answer`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a replace answer is forgotten after a hold at its path and once the job files`.

### Task 5: The put-back's copy lands in the partial folder

**Files:**
- Modify: `crates/engine/src/file_phase.rs` (`put_back_with`), `crates/engine/src/steps.rs` (`file`,
  `delete_partial_file`), `crates/engine/src/cleanup.rs` (`delete_partial_files`, `PARTIAL_SUFFIX`)

**Interfaces:**
- Produces: `pub(crate) fn put_back_landing(library_root: &str, job_id: &str, key: &str) -> PathBuf`, which is
  `<library root>/.lazymkv-partial/<job id>-<key>.put-back.partial`.
- Produces: `pub(crate) fn put_back_with(moved: &Path, target: &Path, landing: &Path,
  rename: &dyn Fn(&Path, &Path) -> io::Result<()>, copy: &dyn Fn(&Path, &Path) -> io::Result<()>)
  -> Result<(), String>`. Across volumes the copy goes to `landing`, whose folder is made when missing, and `landing`
  is then renamed to `target` with `rename`, which never replaces. A failed copy or rename removes `landing` and the
  checked copy's own partial. Nothing is ever written beside `target`.
- Produces: `PARTIAL_SUFFIX` is `.partial` (T33-R9).

- [ ] **Step 1: Write the failing tests.**
  - In `file_phase.rs`, replacing `across_volumes_the_put_back_copies_and_renames_the_copy_in`:
    `the_put_back_lands_in_the_partial_folder`: a file named `<target>.partial` written beside the
    library file before the put-back keeps its bytes after a put-back that succeeds and after one whose copy fails; the
    copy's destination is the landing; after success the landing is gone and `target` holds the moved file.
    `across_volumes_the_put_back_never_replaces_a_file_that_appeared` stays, with the landing.
  - In `cleanup.rs`: `a_discarded_jobs_put_back_landing_is_deleted_with_its_partial_files`: for a discarded job,
    `<id>-t00.put-back.partial` and `<id>-t00.put-back.partial.partial` go, and another job's files of those shapes
    stay.
  - In `engine_file_phase.rs`: `a_partial_file_delete_also_removes_a_put_back_landing`: a landing a stopped run left is
    gone after the job's DeletePartialFile runs.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline put_back` and
  `CARGO test -p lazymkv-engine --locked --offline cleanup`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a put-back across volumes lands its copy in the partial folder`.

### Task 6: The discard question says what is kept

**Files:**
- Modify: `crates/engine/src/discard.rs` (`preview`, `count`), `crates/ctl/src/review_cmd.rs` (`confirm_discard`)

**Interfaces:**
- Produces: the reply of `discard_preview` gains `"kept_files": n` and `"kept_bytes": n`, the count and size of the
  regular files of a `replaced` folder the discard keeps (`cleanup::keeps_replaced`). Both keys are absent when no such
  folder is kept and in an `unknown` reply.
- Produces: `confirm_discard` prints sentence 5 of "New sentences" when `kept_files` is 1 or more (`1 library file`,
  `2 library files`), and the earlier question otherwise.

- [ ] **Step 1: Write the failing tests.**
  - In `discard.rs`: `the_preview_counts_the_kept_replaced_folder_apart`: on the fixture of
    `the_preview_does_not_count_the_replaced_folder_a_discard_keeps` the answer is
    `{"bytes": 5, "files": 1, "kept_bytes": 12, "kept_files": 1}`; a job with no `replaced` folder has no `kept_` key.
  - In `review_cmd.rs`: `the_discard_question_says_what_is_kept`: a preview with `kept_files` 1 and `kept_bytes`
    38000000000 asks `Discard deletes job made-up-1's rip: 3 files, 41.3 GB. It keeps 1 library file that replace
    moved aside (38.0 GB) in this job's replaced folder until its retention ends. The disc would have to be ripped
    again. Type discard to go on:`; and `a_preview_without_kept_files_asks_as_before`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline discard` and
  `CARGO test -p lazymkv-ctl --locked --offline discard`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine, ctl: the discard question says which replaced library file is kept`.

### Task 7: A dropped copy's dataset is removed

**Files:**
- Modify: `crates/engine/src/cleanup.rs` (`CleanupJob`, `run_pass`, the module's first comment),
  `crates/engine/src/owner.rs` (`start_cleanup`)
- Test: `crates/engine/src/cleanup.rs` (its `tests`), `crates/fake-tools/tests/engine_tuning.rs`

**Interfaces:**
- Produces: `CleanupJob.tuning_root: Option<String>`, the job's own setting.
- Produces: in `run_pass`, for a job for which `discard_due` holds and whose `record.tuning_copy` is
  `Some(TuningCopy::Dropped)`: once the share of its tuning root answers this pass (through `reached`, named `tuning
  root` in the pass's line), `<tuning_root>/dataset/<job id>` is deleted as the staging folder is, with the line
  `cleanup: <id>: deleted its dataset copy, which was dropped by the discard`. A root that is unset, blank or `/` is
  none (`configured_root`). Nothing else under `tuning_root` is read or deleted (T33-R11).

- [ ] **Step 1: Write the failing tests.**
  - In `cleanup.rs`: `a_dropped_copys_dataset_is_deleted_for_a_discarded_job` (the folder
    `<tuning>/dataset/<id>` goes, `<tuning>/recordings/<id>` and another job's dataset stay);
    `a_discarded_job_whose_copy_landed_keeps_its_dataset` (`tuning_copy` `Done`);
    `a_filed_job_past_retention_keeps_its_dataset`; `an_unreached_tuning_root_keeps_the_dataset_and_is_logged`;
    `a_dataset_folder_that_is_a_link_is_removed_and_not_followed`.
  - In `engine_tuning.rs`: `a_copy_that_ends_after_a_discard_is_removed`: with `copy_with` holding the copy until the
    job is discarded (the pattern of `a_discarded_jobs_pending_tuning_copy_is_dropped`), the copy ends, a pass runs,
    and `<tuning>/dataset/<id>` is gone while the job folder and `<tuning>/recordings/<id>` are there.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline cleanup` and
  `CARGO test -p fake-tools --locked --offline --test engine_tuning discard`. Expected: FAIL.
- [ ] **Step 3: Implement.** `the_cleanup_never_touches_tuning_root` keeps its assertions for every job whose copy is
  not dropped.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: the cleanup removes the dataset of a copy a discard dropped`.

### Task 8: The record keeps the file a job put in the library

**Files:**
- Modify: `crates/core/src/record.rs` (`TitleRecord`), `crates/platform/src/lib.rs`
- Modify: `crates/engine/src/steps.rs` (`record_filed`), `crates/engine/src/file_phase.rs`
- Modify: every `TitleRecord { .. }` literal, which gains `in_library: None`
- Test: `crates/fake-tools/tests/engine_file_phase.rs`

**Interfaces:**
- Produces: `TitleRecord.in_library: Option<FiledFile>`, after `filed`, with
  `#[serde(default, skip_serializing_if = "Option::is_none")]` (T33-R4).
- Produces: `pub fn lazymkv_platform::rename_replacing(from: &Path, to: &Path) -> io::Result<()>`: `win::move_replacing`
  on Windows, `std::fs::rename` elsewhere.
- Produces, in `crate::file_phase`:
  - `pub(crate) fn own_files(record: &JobRecord) -> Vec<FiledFile>`: each title's `in_library`.
  - `pub(crate) fn is_own(path: &Path, own: &[FiledFile]) -> io::Result<bool>`: true when an entry's path is `path`
    (`settings::same_path`) and `fs::metadata(path)` is a regular file of that entry's size and modification time in
    whole seconds. NotFound and any difference are `Ok(false)`. Any other read error is the Err.
- `record_filed` writes the same `FiledFile` to `filed` and to `in_library`.

- [ ] **Step 1: Write the failing tests.**
  - In `record.rs`: `a_title_record_without_in_library_reads_and_writes_back_unchanged`; `in_library_round_trips`.
  - In `platform/src/lib.rs`: `rename_replacing_puts_the_file_in_place_of_an_existing_one`, and
    `rename_replacing_moves_when_the_target_is_free`.
  - In `file_phase.rs`: `a_file_is_the_jobs_own_only_at_its_path_size_and_time` (the same path in another letter case
    is own; one byte more is not; a modification time one second later is not; a folder at the path is not; a path no
    entry names is not).
  - In `engine_file_phase.rs`: `filed_records_path_size_mtime_and_filed_unix` also asserts
    `titles[0].in_library == titles[0].filed`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core -p lazymkv-platform -p lazymkv-engine --locked --offline in_library`
  and `CARGO test -p lazymkv-platform --locked --offline rename_replacing`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `core, engine: a title's record keeps the file the job put in the library`.

### Task 9: Decide leaves the job's own files out of the library (Z26)

**Files:**
- Modify: `crates/engine/src/file_phase.rs` (`library_facts`), `crates/engine/src/steps.rs` (`title_doc`, `free_copy`)

**Interfaces:**
- Consumes: `own_files`, `is_own` (Task 8).
- Produces: `pub(crate) fn library_facts(path: &NamedPath, style: EditionStyle, own: &[FiledFile])
  -> Result<LibraryFacts, String>`: `path_collision` is false when the file at `path.path` is the job's own, and a
  file of the film's folder that is the job's own is not listed for the edition facts. A file at a recorded path that
  does not match its record counts as any other file. `core`'s `LibraryFacts` does not change.
- Produces: `fn free_copy(inputs: &mut DecideInputs, doc: DecideDoc, copy: NamedPath, own: &[FiledFile])
  -> Result<DecideDoc, String>`: a copy-labelled path that holds the job's own file counts as free.
- `title_doc` passes `own_files(&self.job.record)` to both. A read error of `is_own` is `library_unread`'s sentence.

- [ ] **Step 1: Write the failing tests** in `file_phase.rs`, beside the `library_facts` tests:
  - `the_jobs_own_file_at_the_final_path_is_no_collision`: with the film's plain file recorded as own, the facts equal
    `LibraryFacts::default()`.
  - `the_jobs_own_file_is_no_earlier_copy_for_the_edition_names`: the folder holds the job's own plain file and
    another job's `Director's Cut` file: `earlier_edition_names` holds only the director's cut, and
    `folder_has_edition_named_file` is true.
  - `a_file_at_the_recorded_path_that_does_not_match_counts_as_any_other_file`: the recorded size is one byte off:
    `path_collision` is true and `earlier_edition_names` holds `theatrical`.
  - `with_no_own_file_the_facts_are_as_before`: every existing `library_facts` test passes an empty list.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline file_phase::tests`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a job's own filed file is no collision and no earlier copy (Z26)`.

### Task 10: File replaces the job's own file, and deletes or keeps its old one

**Files:**
- Modify: `crates/engine/src/file_phase.rs`, `crates/engine/src/steps.rs` (`RealSteps`, `file`),
  `crates/engine/src/owner.rs` (`TestHooks`), `crates/engine/src/testkit.rs` (`Harness`)

**Interfaces:**
- Consumes: `is_own`, `own_files`, `rename_replacing` (Task 8); `Note::OldFileKept`.
- Produces, in `crate::file_phase`, the two parts of `file` that a test can run on plain folders:

```rust
pub(crate) enum Placed { Renamed, ReplacedOwn }
pub(crate) enum NotPlaced {
    /// Something that is not the job's own file is at the final path.
    Taken,
    /// The rename failed for another reason.
    Failed(io::Error),
    /// The file there is the job's own, and the replacing rename failed.
    ReplaceFailed(io::Error),
}
/// `rename(partial, target)`, which never replaces. On `AlreadyExists`, when `is_own(target, own)`, `replace(partial,
/// target)`. An `is_own` that cannot read the file is `Failed`.
pub(crate) fn place_with(partial: &Path, target: &Path, own: &[FiledFile],
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>, replace: &dyn Fn(&Path, &Path) -> io::Result<()>)
    -> Result<Placed, NotPlaced>;

pub(crate) enum Earlier { Same, Deleted, Kept(String) }
/// What becomes of a title's earlier library file once the title is filed at `filed_path`: `Same` when it is that
/// path; `Deleted` when it was still the job's own and was removed; `Kept(why)` when it no longer matches its record
/// (`it no longer matches the job's record`) or could not be read or removed (the error's text).
pub(crate) fn settle_earlier(earlier: &FiledFile, filed_path: &str) -> Earlier;
```

- Produces: `TestHooks.file_replace: Option<RenameFn>`; `RealSteps::with_file_replace(self, replace: Option<RenameFn>)
  -> RealSteps`; `fn replace_into_place(&self, from: &Path, to: &Path) -> io::Result<()>` (the hook, else
  `rename_replacing`); `Harness::file_replace_with(&self, replace: impl Fn(&Path, &Path) -> Option<io::Result<()>> +
  Send + Sync + 'static)`, as `file_rename_with` is.

Rules for each title in `file`, added to what it does today (T33-R5 to T33-R7):
1. `replace_existing` is not called when the file at the final path is the job's own.
2. The rename is `place_with` over `rename_into_place` and `replace_into_place`. `ReplacedOwn` writes the `job.log`
   line `<key>: <path> held the job's earlier file, which was replaced`. `Taken` goes on as today's `AlreadyExists`
   does: the `one_file` branch first, then the collision. `Failed` goes on as today's other errors do. `ReplaceFailed`
   is `FileFailed { Unknown }` with `<partial> could not replace <path>: <error>`; both files stay.
3. After `record_filed`, for the title's earlier `in_library` as the step's record held it: after `reach` of its root,
   `settle_earlier`. `Deleted` writes `<key>: deleted the job's earlier file <old path>; the title is now filed as
   <new path>`. `Kept(why)`, and a root that does not answer, write `<key>: the earlier file <old path> was left where
   it is: <why>` and post the note `old_file_kept` with that sentence as its detail. None of these fails the step.

- [ ] **Step 1: Write the failing tests** in `file_phase.rs`, on scratch folders:
  - `a_partial_file_replaces_the_jobs_own_file`: `Ok(ReplacedOwn)`; the target holds the partial's bytes and the
    partial is gone.
  - `a_free_path_is_renamed_into_and_nothing_is_replaced`: `Ok(Renamed)`, and `replace` is never called.
  - `a_file_that_is_not_the_jobs_own_is_never_replaced` (Review Focus 2): a file of another size, one of the same
    size and a later time, and a folder at the path each give `Err(Taken)`; `replace` is never called and the target
    keeps its bytes.
  - `a_replace_that_fails_leaves_both_files` (Review Focus 3): `replace` answers `PermissionDenied`:
    `Err(ReplaceFailed)`, and the old file and the partial file keep their bytes.
  - `an_earlier_file_that_is_still_the_jobs_own_is_deleted`; `an_earlier_file_that_changed_is_kept_saying_why`
    (`Kept("it no longer matches the job's record")`, the file there); `an_earlier_file_at_the_filed_path_is_the_same`
    (in another letter case too); `an_earlier_file_that_is_gone_is_kept_saying_so`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline file_phase::tests`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the two functions, the hook and rules 1 to 3. The whole jobs that run them come with
  Tasks 12 and 14, once a filed job can be filed again.
- [ ] **Step 4: Run** the whole run. Expected: PASS: no job of today's tests has an earlier file of its own.
- [ ] **Step 5: Commit** `engine: File replaces a job's own file and deletes or keeps its earlier one`.

### Task 11: The sheet of a filed job says when it cannot be filed again

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`DocInputs`, `ReviewDoc`, `build`, `render`)
- Modify: every `DocInputs { .. }` literal, which gains `rip: RipCheck::Kept`: `crates/engine/src/owner.rs`
  (`review_answers`), `crates/engine/src/review_build.rs`, `crates/dev/src/cmd/sheet.rs`

**Interfaces:**
- Produces, in `lazymkv_core::review_doc`:

```rust
/// What the engine found of a filed job's rip. A held job is always `Kept`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RipCheck<'a> {
    Kept,
    /// The staging share did not answer: why.
    Unanswered(&'a str),
    /// A title has no ripped file. `kept_until_unix` is the end of the job's retention when that end has passed.
    Gone { kept_until_unix: Option<u64> },
}
pub struct DocInputs<'a> { /* as today, and: */ pub rip: RipCheck<'a> }
pub struct ReviewDoc { /* as today, and last: */ pub cannot_refile: Option<String> }
```

- `cannot_refile` has `#[serde(default, skip_serializing_if = "Option::is_none")]`. `build` sets it only for a filed
  job whose `rip` is not `Kept`, to sentence 6, 7 or 8 of "New sentences" (`<day month>` through `day_month`).
- `render` ends a sheet whose `cannot_refile` is set with a blank line and that sentence, after the `Files as:` lines.

- [ ] **Step 1: Write the failing tests** in `review_doc.rs`, on the filed fixture of
  `a_filed_job_shows_every_title_with_both_points`:
  - `a_filed_job_whose_rip_is_gone_says_so_and_when`: `Gone { kept_until_unix: Some(1_800_604_800) }` gives sentence
    6 with `22 Jan`; `Gone { kept_until_unix: None }` gives sentence 7; `Unanswered("timed out")` gives sentence 8 with
    `(timed out)`.
  - `a_held_job_never_says_it_cannot_be_filed_again`: a held record with `Gone` has `cannot_refile == None`.
  - `the_sheet_of_a_filed_job_ends_with_why_it_cannot_be_filed_again`: `render` ends with a blank line and the
    sentence; with `Kept` the sheet is byte for byte what it is today.
  - `a_document_without_the_key_reads_as_one_that_can_be_filed_again`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_doc`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `core: the sheet of a filed job says when it cannot be filed again`.

### Task 12: The engine takes refinalise

**Files:**
- Create: `crates/engine/src/refile.rs`
- Modify: `crates/engine/src/lib.rs` (the module), `crates/engine/src/owner.rs` (`Msg`, `Owner`, `on_request`,
  `on_message`, `persist_transition`, `start_cleanup`), `crates/engine/src/ipc_server.rs` (the refusal texts),
  `crates/engine/src/cleanup.rs` (`retention_due`), `crates/engine/src/review_build.rs` (`read_evidence`)
- Test: `crates/engine/src/refile.rs`, `crates/engine/src/owner/tests.rs`, `crates/fake-tools/tests/engine_ipc.rs`

**Interfaces:**
- Consumes: `Event::ReFinalise { approved_reasons }`; `review_answers`; `review_store::{record, read_labels,
  append_labels, Reviewed}`; `steps::mkv_files`; `review_doc::RipCheck` (Task 11).
- Produces, in `crate::refile`:

```rust
pub(crate) enum RipState {
    Kept,
    Unanswered(String),
    /// `folder` is the first title folder with no ripped file, as shown.
    Gone { folder: String, kept_until_unix: Option<u64> },
}
/// `filed_unix` plus `retention_days` days, when the cleanup would delete the job's rip at `now_unix`.
pub(crate) fn retention_ended(record: &JobRecord, retention_days: u32, now_unix: u64) -> Option<u64>;
/// Runs on a worker thread: `reach` of the staging root, then one `.mkv` in `<staging>/<id>/rip/<key>/` per title.
pub(crate) fn rip_state(job: &JobContext, shares: &dyn ShareConnector, now_unix: u64) -> RipState;
pub(crate) fn spawn_check(job: JobContext, shares: Arc<dyn ShareConnector>, now_unix: u64,
    reply: impl FnOnce(RipState) + Send + 'static) -> JoinHandle<()>;
```

- `cleanup::retention_due` is `retention_ended(..).is_some()`, so the two cannot differ. An unset staging root is
  `Unanswered("staging_root is unset")`. `Gone.kept_until_unix` is `retention_ended`'s value.
- Produces, in `owner.rs`: `Msg::RefileChecked { client: u64, id: Option<u64>, job: String, rip: RipState }`;
  `Owner.refiles: BTreeMap<String, PendingRefile>` with `struct PendingRefile { answers: Overrides, entries:
  Vec<LabelEntry>, reasons: Vec<ReviewReason>, time_unix: u64 }`; and
  `fn left_out_of_cleanup(state: &State, copy_runs: bool, refiling: bool) -> bool`, which `start_cleanup` filters by.
- Produces, in `ipc_server.rs`: `not_filed`, `already_refiling`, `rip_deleted`, `rip_missing`, `rip_unchecked`,
  `nothing_to_refile`, with sentences 9 to 14, and `not_a_review_action` with sentence 15.

What `refinalise` does (T33-R1 to T33-R4, T33-R15):
- On the owner thread, refused in this order: `no_job`; a state other than `Filed` (9); a job in `refiles` or queued
  for the slot with `ReFinalise` (10); `retention_ended` (11, the day in UTC); answers read strictly, with `identity`,
  `season` and `titles` refused as for `approve`; no answer and no label (14); `review_answers` of the filed job's
  document; a labels file that does not read. Then the pending re-filing is kept in `refiles` and `spawn_check` starts.
  Nothing is written yet.
- On `Msg::RefileChecked`: the pending entry is taken. A job that is no longer `Filed` gets 9. `Unanswered` gets 13 and
  `Gone` gets 11 or 12. `Kept`: `review_store::record` with action `refinalise` and the filed decision's reasons, the
  labels appended, `wait_for_slot` with `ReFinalise`, and `ok`.
- `persist_transition`, for `ReFinalise`: each title with no `in_library` takes its `filed` (T33-R4).
- `left_out_of_cleanup` is true for a discarded job whose copy runs, as today, and for a job with `refiling` true: one
  in `refiles`, or queued with `ReFinalise`.
- `read_evidence` gives a filed job's document `RipCheck` from `rip_state`. A held job's stays `Kept`.

- [ ] **Step 1: Write the failing tests.**
  - In `refile.rs`: `the_retention_ends_when_the_cleanup_would_delete_the_rip` (the cases of
    `retention_is_due_only_for_a_filed_job_older_than_its_days_without_a_pending_copy`);
    `a_title_folder_without_a_ripped_file_is_gone_naming_it`; `a_staging_share_that_does_not_answer_is_unanswered`.
  - In `owner/tests.rs`: `a_job_queued_to_file_again_is_left_out_of_a_pass` (Review Focus 4), on `left_out_of_cleanup`.
  - In `engine_ipc.rs`, each on a `movie-direct-two-subs` job that has reached `Filed` with both subtitle tracks:
    - `refinalise_files_a_filed_job_again_with_the_answer`: with one subtitle `drop` and its label, the reply is `ok`;
      the job passes `Decided` and reaches `Filed`; the transitions hold `ReFinalise`; `review.json` holds a review
      with action `refinalise`; `review-labels.json` holds the label; the last remux keeps one subtitle track;
      `filed_unix` is the host's later time (Z17); two `filed` notifications were sent.
    - `refinalise_of_a_job_that_is_not_filed_is_refused_naming_its_state` (a held job; sentence 9).
    - `refinalise_without_an_answer_is_refused` (sentence 14; no `review.json` change).
    - `refinalise_after_the_retention_ended_is_refused_naming_the_day`: with the host's clock eight days on and the
      rip still there, sentence 11 with that day, and nothing saved.
    - `refinalise_of_a_job_whose_rip_is_missing_is_refused_naming_rip_again`: the title's rip folder emptied by the
      test; sentence 12; the job is `Filed` and its library file untouched.
    - `refinalise_while_the_staging_share_is_down_is_refused_and_nothing_is_saved` (sentence 13).
    - `a_second_refinalise_while_the_first_is_checked_is_refused` (the fake share's `stall`; sentence 10).
    - `identity_and_titles_answers_are_still_refused_on_a_filed_job`.
    - `an_unknown_action_names_both_actions` (sentence 15, replacing `an_unknown_action_is_refused`'s text).
    - `review_of_a_filed_job_whose_rip_is_gone_says_it_cannot_be_filed_again`: the document's `cannot_refile` is
      sentence 7.
    - `a_job_filed_before_in_library_existed_is_filed_again_in_place`: `state.json` rewritten without `in_library`
      while the engine is stopped; after `refinalise` the job is `Filed`, never held, with one file in the film's
      folder.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline refile` and
  `CARGO test -p fake-tools --locked --offline --test engine_ipc refinalise`. Expected: FAIL.
- [ ] **Step 3: Implement.** The owner thread reads no share: the only share reads are `rip_state`'s, on its worker.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: refinalise files a filed job again while its rip is kept`.

### Task 13: lazymkvctl review on a filed job

**Files:**
- Modify: `crates/ctl/src/review_cmd.rs`

**Interfaces:**
- Consumes: `ReviewDoc.cannot_refile` (Task 11); the engine's `refinalise` (Task 12).
- Produces: `fn approval(job: &str, answers: &Answers, action: &str) -> Value`; the constant `NOT_HELD` goes.

What changes for a document whose `held` is `Filed` (T33-R13; a held job's review is unchanged):
- `cannot_refile` set: guided mode and the sheet-only mode print the sheet, which ends with the sentence, and nothing
  more (exit 0). The one-line form is still sent, and the engine's refusal is its answer, as ruling T32-E18 has it.
- Guided: every item of every answerable point is asked, as for a held job. With no changed answer it prints sentence
  3 and exits 0 with nothing sent. Otherwise it prints `Your answers:` and asks sentence 1, which takes `y`, `yes`,
  `n`, `no` and Enter; `x` is not a choice. On `y` it prints the one-line form and sends `review_action` with action
  `refinalise`; on `ok` it prints sentence 2.
- The one-line form: `--answer ... --yes` sends `refinalise`. `--yes` alone, or answers that change nothing, print
  sentence 3 and send nothing (exit 0). `--answer` without `--yes` is as today.
- Without a terminal and without answers: the sheet, then sentence 4.

- [ ] **Step 1: Write the failing tests**, on a filed fixture of two subtitle tracks made with the file's helpers:
  - `guided_answers_on_a_filed_job_send_refinalise`: input `s\nc\ny\n` sends one `review_action` whose `action` is
    `refinalise`, with `Keep sdh` and `Drop` and the two labels; the output holds sentence 1, the one-line form and
    sentence 2.
  - `enter_at_every_question_of_a_filed_job_sends_nothing` (Review Focus 5): `\n\n` prints sentence 3, exit 0.
  - `input_that_ends_in_a_filed_jobs_questions_sends_nothing` (Review Focus 5): `s\n` then the end of the input prints
    `Nothing was changed.`, exit 0.
  - `not_yet_on_a_filed_job_sends_nothing`; `x_is_not_a_choice_on_a_filed_job` (`s\n\nx\nn\n` prints
    `That is not one of the choices.` once and sends nothing).
  - `answers_on_the_command_line_file_a_filed_job_again`: `--answer "sub 9=sdh" --yes` sends `refinalise`;
    `yes_alone_on_a_filed_job_sends_nothing`.
  - `a_filed_job_that_cannot_be_filed_again_is_shown_and_not_asked`: with `cannot_refile` set and a terminal, only
    `review` is sent, the output ends with the sentence, and the exit is 0.
  - `a_filed_job_without_a_terminal_says_how_to_change_it` (sentence 4).
  - `a_refused_refinalise_exits_1_with_the_engines_words`.
  - Removed with `NOT_HELD`: `a_job_that_is_not_held_is_shown_and_not_asked` and
    `a_job_that_is_not_held_gets_no_hint_to_answer_it`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-ctl --locked --offline review_cmd`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `ctl: review changes a filed job and files it again`.

### Task 14: Whole jobs

**Files:**
- Create: `crates/fake-tools/tests/engine_refile.rs`
- Modify: `crates/fake-tools/tests/compare_job.rs`, `crates/fake-tools/tests/ctl_engine.rs`,
  `crates/fake-tools/tests/engine_restart.rs`, `crates/fake-tools/tests/layer2.rs`,
  `crates/fake-tools/tests/common/mod.rs` (shared helpers only)

**Interfaces:**
- Consumes: the harness and `Client` of `crates/fake-tools/tests/common`; `Harness::file_replace_with` (Task 10).

- [ ] **Step 1: Write the tests** (they should pass at once; a failure is a fault in Tasks 8 to 13):
  - `a_filed_job_is_changed_and_its_file_replaced` (the design's first ending): from the insertion of
    `movie-direct-two-subs` to `Filed` with two subtitle tracks, then `review` (a document whose `held` is `filed`,
    with every track an item and `cannot_refile` absent), then `refinalise` with one `drop` built by `answers_of`. The
    job is `Filed` again; the film's folder holds one file, at the same path; the last remux kept one subtitle track;
    the remembered file holds that `drop`; `review-labels.json` is unchanged by a `drop`.
  - `a_file_that_no_longer_matches_its_record_is_left_alone` (the design's second ending, Review Focus 2): the library
    file is rewritten with other bytes after the filing; `refinalise` with an answer is accepted; the job is held with
    `path_collision` before any remux starts; the file keeps those bytes; the sheet shows a collision item with its
    size. Then `keep_both` files `... - 1080p 2.mkv`, the changed file is still there, and the record holds the note
    `old_file_kept`.
  - `the_same_size_at_another_time_is_not_the_jobs_own_file` (Review Focus 2): the file's bytes are kept and its
    modification time set ten seconds later; the job is held as above.
  - `a_keep_both_job_is_filed_again_at_its_own_copy_path`: a job filed as `... 2.mkv` beside the owner's file is
    filed again with an answer; the copy path holds the new file, the owner's file keeps its bytes, and no `... 3.mkv`
    exists.
  - `a_keep_both_job_whose_collision_is_gone_moves_to_the_plain_path`: the owner's file is removed before the
    `refinalise`; the job files at the plain path, `... 2.mkv` is gone, and `job.log` holds Task 10's rule 3 line.
  - `a_moved_job_whose_old_file_changed_keeps_it_with_a_note`: the same, with `... 2.mkv` rewritten first; both files
    are there and the record holds `old_file_kept`.
  - `a_refiled_job_can_be_changed_a_second_time`: two `refinalise` rounds, each changing one track; the second keeps
    the first's answer (Z5).
  - `a_program_that_holds_the_file_open_fails_the_step_and_a_retry_files_it` (Review Focus 3): with
    `file_replace_with` answering `PermissionDenied` once, the job is `Failed` with Task 10's rule 2 sentence, the old
    file keeps its bytes, and `retry` reaches `Filed` with the new file.
  - `a_file_that_changes_during_the_remux_is_a_collision` (Review Focus 2): the library file is rewritten with other
    bytes while the job is in `Remuxing` (`on_spawn`); the job is held with `path_collision`, and the file keeps those
    bytes.
  - In `engine_restart.rs`: `a_restart_during_a_refiling_remux_finishes_it` (Review Focus 4): stopped in `Remuxing`,
    the restarted job deletes its partial, remuxes and replaces its file; the library held the old file all the while.
    `a_restart_after_the_replace_takes_the_rename_as_done`: stopped at `FileVerified`, the test moves the partial file
    over the library file itself, as a File stopped right after its replace leaves them; the restarted File finds the
    partial gone and the verified size at the path, records it, and `in_library` is the new file.
    `a_restart_while_a_refiling_waits_for_its_check_leaves_the_job_filed`: with the staging share stalled, the
    engine restarts before the check answers; the job is `Filed`, its file untouched and `review.json` unchanged.
  - In `compare_job.rs`: `a_refiled_jobs_relayed_decide_equals_its_decide_json`: `compare-job` prints `no difference`.
  - In `ctl_engine.rs`: `review_over_the_test_pipe_files_a_filed_job_again`, with `--answer` and `--yes`.
  - In `layer2.rs` (the design's part 14.1, real tools on small files):
    `real_mkvmerge_writes_a_second_remux_that_replaces_the_first`: the real `mkvmerge` remuxes one generated file
    twice, first with two audio tracks to the final path, then with one to a partial file beside it;
    `lazymkv_platform::rename_replacing` puts the second in place of the first; `mkvmerge -J` of the final path lists
    one audio track, and no partial file is left. It skips on the Mac and runs on CI's three systems, as the file's
    other tests do.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_refile --test compare_job --test
  ctl_engine --test engine_restart --test layer2`. Expected: PASS, the layer-2 test printing `skipped:` on the Mac.
- [ ] **Step 3: Run** the whole run. Write the three numbers to the ledger.
- [ ] **Step 4: Commit** `tests: whole jobs through a fix-after`. Then stop for prerequisite 2. On the owner's word:
  push, open the draft pull request with no attribution line in its body, bind it with the app's pull request tools
  and read its CI on the three systems.

### Task 15: Notes and close (controller)

**Files:**
- Create: `docs/phase3/fix-after.md`
- Modify: `docs/superpowers/specs/2026-11-24-phase-3-design.md`, only where this pull request settled or narrowed it:
  part 6.7 (a replace answer is used once; the put-back's landing), part 6.8 (a dropped copy's dataset is deleted; the
  discard question's warning), part 7 (what "while the rip is there" checks, that an answer is needed, the note for a
  file that could not be deleted, and where the not-wanted rule is built), part 11 (`review_action`'s `refinalise`
  row)
- Modify: `docs/phase3/review.md`, one dated line under "What pull request 3 takes from these decisions" that points
  to the new notes

- [ ] **Step 1: Write the notes:** what the pull request delivers, task by task with commits; how to use fix-after,
  with one made-up example of a guided review of a filed job; the owner's answers to the four questions; rulings
  T33-R1 to T33-R17 and every T33-E, each with its reason and its cost if wrong; the table of the eight decided items
  with the tests that pin them; known limits (T33-R15's restart, T33-R16's missing whole job, a replay of a collision
  job as in the notes of pull request 2); what pull requests 4 and 5 take from this one (the not-wanted rule, the
  two-title whole job, recording the day of an early deletion); the test counts of the Mac and of CI's three jobs.
- [ ] **Step 2: Run** `scripts/phase0/check-names.sh` and the whole run. Expected: exit 0, 0 failed apart from the
  Mac's two layer-2 skips.
- [ ] **Step 3: Commit** `docs: the notes of phase 3's pull request 3`, push on the owner's word, and stop for
  prerequisite 3.
