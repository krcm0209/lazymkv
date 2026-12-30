# Phase 3, pull request 6: whole-disc copy

These are the notes of pull request 6 of phase 3, krcm0209/lazymkv#56, branch `phase-3-whole-disc-copy`. The owner
merged it on 2026-12-09 as main `f0c8c12`. It was cut at `d8385a2` (main `d627a87` and the plan). The design is
`docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"), part 10, and the plan is
`docs/superpowers/plans/2026-12-08-phase-3-pr6-whole-disc-copy.md` ("the plan"). These notes are written for the owner
and for whoever builds copy mode. "Ruling" below means a decision with its reason and its cost if it is wrong. The
plan's own rulings are named T36-R1 to T36-R29, and the rulings made while the work ran are named T36-E1 and up.

The owner approved the plan on 2026-12-08 with the recommended answer to each of its two questions: the trial's two
UHDs are two discs captured before, and a DVD is in the trial.

The note has two parts. The build's part comes first: what this pull request delivers, how copy mode looks to the
owner, the rulings, the whole-branch review, the new sentences, what is for the owner to check, the known limits, what
pull request 7 takes from this one, and the tests. The trial's part follows under "The trial", as it was written while
the trial ran; its rulings T36-E1 and T36-E4 to T36-E11 are there. A third part, "After the merge", was added on
2026-12-10: CI, the trial's folders, the DVD, and disc A's scan under MakeMKV 2.1.0.

The build ran on 2026-12-09 on the owner's "Yes, build it" (T36-E9). The head of its code is `01b4a0c`. The owner
said "Yes, push it" the same day, and the branch was pushed with these notes as the draft pull request.

## What this pull request delivers

A film that lazymkv is unsure of, with more candidate titles than `direct_candidates_max` or with none, is now copied
whole to staging, held with its titles to choose from, and the titles the owner chooses are extracted from the copy,
verified and filed. The disc is read once and ejected after the copy. Before, such a plan failed with the disc left in
(T34-R4).

In more detail:

- **The copy.** `backup --decrypt` of the whole disc into `<staging>\<job id>\backup\`, with the watchdogs of a rip.
  Before it only staging is checked, for the disc's size plus 2 percent.
- **The copy's scan**, while the disc is still in, and the match of each offered title of the disc's scan to one title
  of the copy's scan: the same source file, segment map and duration within 2 s, or MakeMKV's own line that calls two
  playlists equal (T36-E9). Each matched title keeps its number in the copy's scan (`copy_index`).
- **The hold after the copy.** The disc is ejected, `disc_done` is sent, and the job is held with a sheet of scan data:
  every offered title with its length, chapters, size, segment map and a file of the copy to play. The owner names the
  film, and any cut; every title the answers do not name is not wanted.
- **The extraction**, one title after the other, from the copy, with the index guard of a rip and the rip's
  verification against the disc's scan. It runs `makemkvcon`, so it takes the disc phase's turn while it runs.
- **The fallback.** A copy whose scan fails or matches no offered title, a copy that fails a second time on a read
  error, and a DVD in copy mode go to direct mode for the plan's first `direct_candidates_max` titles, with the note
  `direct_mode_fallback`. With nothing to fall back to, the job fails with the disc left in (after a read error the
  disc is ejected since PU-5, `docs/phase5/unreadable-title.md`).
- **Every other end:** a lost share, short space, a licence message, a cancel, a restart at each point, a second disc
  meanwhile, fix-after and cleanup of a job that was copied.
- **The five tests** that used the old failure of a plan in copy mode now use copy mode as built (T36-R26).

### Task by task

The commits are listed by short hash and subject, from `git log --oneline d627a87..01b4a0c`. Each build task from
Task 2 on is exactly one commit, signed and never amended.

- **Task 0, start.** The branch was cut at `d8385a2` (main `d627a87` and the plan). The baseline whole run: 4169
  passed, 0 failed, 5 ignored.
- **Task 1, the trial.** See "The trial". Commits `6928be8` "docs: the whole-disc copy trial", `6d17213` "docs: the
  whole-disc copy trial under MakeMKV 2.1.0" and `772a586` "docs: the copy trial's second copy of disc B, every step
  under MakeMKV 2.1.0". The plan took the trial's facts and T36-E9 in `545db3b` "docs: the plan takes the trial's
  facts and the rule for equal titles".
- **Task 2, the line reader reads a copy; the record and the match.** `Call::Backup`; `RunSummary` gains `copy_done`,
  `copy_failed`, `copy_hash_errors` and `copy_complete()`; `JobRecord.copy_read_failures` and
  `TitleRecord.copy_index`, not written when empty; `disc::equal_titles` and `disc::match_in_copy` (T36-R11,
  T36-R12, T36-E9). Commit `093ca8d` "core: a copy's messages, the record's copy keys and the match of a title in a
  copy".
- **Task 3, the plan in copy mode.** A film's plan in copy mode lists its whole candidate set (T36-R7).
  `plan::fallen_back` cuts a plan to its first `max` titles in direct mode (T36-R15). `plan::offering` offers every
  matched title of a plan that has none, each not wanted (T36-R8). Commit `064729a` "core: a copy plan lists its
  candidates, falls back and offers every title".
- **Task 4, the sheet of a hold after the copy.** `HeldAs::AfterCopy`: the titles point with sentence 16, the
  identity point when the plan has an identity reason, no track or collision point. `DocTitle` gains `segments` and
  `missing_from_copy`, not written when empty, so the format stays `lazymkv review document v2`. `check` refuses
  answers in the order of sentences 15, 11, 21, 13 and 12; `naming_every_title` (T36-R9). T36-E12 to T36-E14. Commit
  `ee50986` "core: the review document of a hold after the copy".
- **Task 5, the tool drivers.** `Source::Disc` or `Source::Copy`, written `disc:<n>` or `file:<folder>`, for `scan`
  and `rip`; `backup_args` with no `--minlength` and no `--profile`; `copy` with `CopyOutcome`, the rip's limits and
  watchdogs, and its end at `MSG:5069`, `MSG:5070` or `MSG:5079`; sentences 1 to 3. Commit `70c3df9` "tools: copy a
  disc whole, and scan and rip from a copy".
- **Task 6, the stand-ins.** Scenario folders stacked on `movie-direct-copy-plan` (T36-E16): `movie-direct-copy`, its
  variants `-hash`, `-scan-crash`, `-reordered`, `-read-errors`, `-hang` and `-twin`, and `movie-direct-no-title`. A
  stand-in copy prints `MSG:5081` after `MSG:5070` (T36-E15). Test helpers `copy_only`, `held_after_copy` and
  `approve_titles`; `copy_scenarios.rs`. Commit `f35610b` "stand-ins: a copy, its scan and an extraction".
- **Task 7, the engine copies the disc.** `Step::plan` gives a plan in copy mode. CheckSpace asks staging alone.
  `CopyDisc` copies, or keeps a copy that `backup.txt` shows complete (T36-R11), then scans the copy, matches and posts.
  `EmptyCopyDirectory` deletes a copy only when it is not complete. Two fix rounds: a complete copy is copied again
  only when staging answers and its `BDMV` folder is not there, and `backup.txt` goes before the folder is emptied.
  Commit `a8bef2c` "engine: a plan in copy mode copies the disc and scans the copy".
- **Task 8, every other end of the copy.** The fallback with sentences 5 to 8 and 10; the count of read failures;
  sentence 4; a DVD (T36-R25, T36-E17, sentence 22); a copy's scan that fails on a lost share or with another class
  (T36-E18); `cancel_event` for Copying (T36-R22). New scenario `movie-direct-copy-dvd`. Commit `347b3ac` "engine: a
  copy that fails, falls back or cannot be scanned".
- **Task 9, the hold and its approval.** The hold is fed when a job enters `Ejected { after_copy: true }` and at a
  restart (T36-R24). The path to play is the largest clip of the title's segments in the copy, sized from the job
  folder's `files.json`, with no share read (T36-R19). The approval at a copy hold (T36-R9, T36-R10); `lazymkvctl`'s
  sentences 19 and 20. Commit `33a807a` "engine: a job is held after its copy and its titles are answered".
- **Task 10, the extraction.** CheckSpace on staging for the wanted titles plus 5 percent; `ExtractTitle` from the
  copy with `copy_index` and the guard on the copy scan's file (T36-E10); `VerifyFile` against the disc's scan; the
  staged folder `extract\<key>\` (T36-R18); the plan made again first (T36-R28); the wanted titles only (T36-R29);
  `cancel_event` for Extracting. Commit `0409992` "engine: the chosen titles are extracted from the copy and verified".
- **Task 11, one `makemkvcon`.** A job in Extracting holds the disc phase's token as well as the file-phase slot
  (T36-R16). A restart gives the token to the oldest extraction first. A wait from Copying or Extracting checks staging
  only (T36-R23, T36-E20). One fix round: a job that waits for the token keeps its place in the slot through another
  transition. Commit `f21b361` "engine: an extraction takes the disc phase's turn".
- **Task 12, fix-after, discard and cleanup.** Track answers on a filed copy job are filed again from `extract\<key>\`.
  A title that was never extracted takes no role: sentence 14 on a filed job, sentence 23 at a later hold (T36-R21,
  T36-E21). Retention deletes the job's folder, the copy with it; a discard and an early deletion keep only its
  `replaced` folder. Commit `9165e76` "engine: fix-after on a job that was copied whole".
- **Task 13, whole jobs and the five tests.** Five whole jobs in `engine_copy.rs`, and four of the five tests moved
  (Task 7 had replaced the fifth; T36-R26, T36-E22). One fault was found and fixed: a copy with hash errors was
  filed without the gate's hold, so Decide now adds `copy_hash_errors` (`copy_hash_reviews`, T36-R13). New scenario
  `movie-direct-copy-two-subs`. Commit `7c36af1`
  "tests: whole jobs in copy mode, and the five tests moved to it".
- **The fix wave after the whole-branch review.** Commit `01b4a0c` "engine, tools: the fixes of the whole-branch review
  of copy mode". The items are under "The whole-branch review".

## How copy mode looks to the owner

The IDs, keys and paths below are made up. `S:\staging` stands for the staging root.

### The path of one job

1. **Which plans.** A film whose title confidence is below `auto_threshold` and whose candidate set has more than
   `direct_candidates_max` titles (default 4), or none (Z10). The plan lists the whole candidate set, most likely
   first (T36-R7). A TV plan with no title comes here too, and can only be kept or discarded (T36-R20). Phase 4's
   pull request 4 made such a plan answerable, as a show or as a film (`docs/phase4/cuts-and-leftovers.md`).
2. **Room.** Staging alone is asked for the disc's size plus 2 percent. The library is not asked, since no title is
   chosen yet (T36-R14). Short of room, the job waits in AwaitingSpace with the disc in.
3. **The copy.** `backup --decrypt disc:0 S:\staging\made-up-1\backup\`. Its output is kept as `backup.txt` in the
   job folder. On a UHD the trial's copies took 84 to 88 minutes.
4. **The copy's scan and the match.** `info file:S:\staging\made-up-1\backup\` with the flags of the disc's scan,
   kept as `copy-scan.txt`. Each offered title is matched (T36-R12, T36-E9). A title of the plan that the copy's scan
   does not list gets the job.log line `the copy's scan does not list title 3`. A copy that ended with `MSG:5079`
   gives every offered title the reason `copy_hash_errors` (T36-R13).
5. **The eject.** Only after the copy's scan: `disc_done` is sent and the drive is free for the next disc.
6. **The hold after the copy.** The job is `NeedsReview` with `held` `after_copy`, and `needs_review` is sent. Its
   reasons are the job's, or `title_ambiguous` when it has none (T36-R24). `lazymkvctl review made-up-1` shows the
   titles point, `The disc was copied whole. Say which title is the film. Nothing is extracted until you do. Each title
   names a file of the copy to play.`, the identity point when the plan has an identity reason, and each offered title
   with its length, chapters, size, segment map and a path to play such as
   `S:\staging\made-up-1\backup\BDMV\STREAM\00800.m2ts`. A title with no match says `not in the copy's scan`. A DVD
   title has no path to play. There is no audio, subtitle or collision item.
7. **The approval.** It must give at least one title a role, and it may give the film's identity. Every title it does
   not name is saved in `review.json` as not wanted (T36-R9). A label or a track answer is refused with sentence 15.
   The terminal then prints `Accepted. The titles are extracted from the copy now.` The guided run asks the identity
   and the titles only, and sends once the last title is answered; with no title answered it prints `Not answered:
   which title is the film. Nothing is extracted until it is answered.` and sends nothing. The approval waits for the
   file-phase slot, then for the disc phase's turn.
8. **The extraction.** The plan is made again from the answers. Staging alone is asked for the wanted titles' sizes
   plus 5 percent. Each wanted title, in the plan's order, is extracted with `mkv file:S:\staging\made-up-1\backup\ 0
   S:\staging\made-up-1\extract\t00-00800\`, its output kept as `t00-00800\extract.txt` in the job folder. When the
   index guard finds another title under that number, the copy is scanned again into `copy-rescan-2.txt`, the titles
   not yet extracted are matched again, and the title is extracted under its new number. A second time fails the job
   with sentence 18.
9. **Verification.** As a rip's, against the disc's scan. A file that does not verify is emptied and extracted once
   more, as a rip is ripped again.
10. **The file phase.** Probe, the subtitle evidence and Decide take the wanted titles only (T36-R29). Each title that
    was not wanted gets the job.log line `not wanted; nothing is filed for it and its rip is kept`.
11. **A second hold, at the gate,** when the decision has a reason, as for any job: two English subtitle tracks, or
    `copy_hash_errors`. There a role for a title that was never extracted is refused with sentence 23.
12. **Filing.** Remux, verification, `filed`. The copy and the extracted files stay on staging for `retention_days`.
13. **Fix-after on the filed job.** A track answer is filed again from the extracted file. A role for a title that was
    never extracted is refused with sentence 14 (T36-R21).
14. **Cleanup.** Retention deletes the job's whole folder on staging, the copy with it. A discard (also at the hold
    after the copy) and the early deletion of pull request 5 delete everything in it but the `replaced` folder.

### When something goes wrong

Changed 2026-12-28 by PU-5 (`docs/phase5/unreadable-title.md`): at a first read failure, and at every one with nothing to fall
back to, the partial copy is deleted at once and the disc is ejected before the job fails, and the message says to
clean the disc and put it in again. The first two points below tell it as this pull request built it.

- **A read failure.** A copy that ends with `MSG:5069` after read errors, on a healthy share, fails the job as
  `MediaReadError` from Copying with `the copy failed (MSG:5069): <text>`, and the disc is left in. The record counts
  the failure (`copy_read_failures`). When the disc goes in again, the incomplete copy is emptied and the disc is
  copied from scratch.
- **The second read failure.** The partial copy is deleted, the plan is cut to its first `direct_candidates_max`
  titles in direct mode, job.log says `the copy failed a second time on a read error: direct mode for 2 titles`, the
  note `direct_mode_fallback` is added, and the titles are ripped from the disc while it is in. With nothing to fall
  back to (no title, or a setting of 0) the job fails as `MediaReadError` however often it happens. A copy that ends
  with `MSG:5069` and no read error fails as `Unknown`; one with no final message fails with sentence 1, classed the
  same way; each waits for `retry`.
- **A copy that cannot be scanned, or matches nothing.** With titles to fall back to, the job goes to direct mode with
  sentence 5 or 6 in job.log and the note, and the copy stays on staging. With none, it fails as `Unknown` with
  sentence 4, the copy kept and the disc left in; `retry` keeps the complete copy and scans it again. A copy's scan
  that fails while staging does not answer waits for the share, and one that fails with another class fails by that
  class; neither falls back (T36-E18).
- **A DVD.** No copy is made (T36-R25). The plan goes to direct mode with job.log sentence 8 and the note, or with
  nothing to fall back to fails as `Unknown` with sentence 22 and the disc left in.
- **A lost share.** A copy whose progress stands still while staging does not answer is ended with sentence 3, and the
  job waits in AwaitingShare. A copy that ends by itself (`MSG:5069` or no final message) on a lost or full share, or
  after a write error, waits too, for the share or for space on a full one (T36-E24). The check every minute asks
  staging only. On the return the incomplete
  copy is emptied and the disc is copied again. During an extraction the job waits the same way and extracts the
  title again. A complete copy whose `BDMV` folder reads as missing is copied again only when staging still answers
  right after (T36-E26).
- **Short space.** Before the copy the job waits to return to `Planned` in copy mode, with the disc in. Before an
  extraction it waits to return to Extracting; it keeps its slot and gives up the disc phase's turn (T36-R23).
- **A licence message.** In the copy or in an extraction the job waits in AwaitingMakeMkv to return there.
- **A cancel.** A copy fails as `Unknown` with the disc left in, and `retry` empties the partial copy and copies again.
  An extraction fails as `Unknown` from Extracting, and `retry` empties the title's folder and extracts it again.
- **A restart.** During the copy: the incomplete copy is emptied and copied again once the disc is in. After the copy
  and before its scan ended: the copy is kept and only scanned again, once the disc is in. Ejected after the copy:
  the hold is fed. Held: the job stays held. An approval still waiting for its turn is lost and must be given again.
  After an approval and before the plan was made again: the plan is made again, and only the chosen titles are
  extracted. When the saved answers cannot be read, the job fails with sentence 24 and nothing is extracted. During
  an extraction: the title's folder is emptied and it is extracted again; the oldest extraction gets the disc phase's
  turn before any disc.
- **A second disc meanwhile.** While the first job is held after its copy, the second disc rips as usual: the held job
  keeps neither the disc phase's turn nor the file-phase slot. A disc put in during an extraction waits until the
  extraction ends. An approval given while another disc rips takes its slot and is extracted after that rip.

## The owner's words

- 2026-12-08, "Yes, as recommended": the plan, its two questions answered (a), and the word to build, which covered
  the build only on a pass by T36-R1.
- 2026-12-09, "Yes, update it": MakeMKV 2.1.0 on the mini PC and the trial going on with the extraction.
- 2026-12-09, "Yes, build it", to "Build copy mode, counting two playlists MakeMKV calls equal as one match?": T36-E9
  is ruled, and Tasks 2 to 13 ran.
- 2026-12-09, "Yes, push it", to "Push the branch and open a draft pull request?": the push and the draft pull
  request.
- 2026-12-09: the owner marked the pull request ready and merged it.
- 2026-12-09, "Yes, delete all", to "Delete the trial's three folders on staging for good?": the three folders are
  deleted.
- 2026-12-10, "DVD is in": the trial's DVD step.
- 2026-12-10, "Leave as built", to "Should copy mode be built for DVDs too?": T36-R25 stays as built.
- 2026-12-10, "Yes, delete it", to "Delete the DVD's trial folder on staging for good?": the folder is deleted.
- 2026-12-10, "disc A is in": disc A's scan under MakeMKV 2.1.0.

The owner has ruled on T36-E9 and on no other execution ruling. The last five answers are told under "After the
merge".

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan's rulings are given as they stand,
with the execution ruling that amended each. The execution rulings come from the build's ledger.

### The plan's rulings (T36-R1 to T36-R29)

- **T36-R1 (when the trial passes).** The gate of four points per disc. Applied twice: under 2.0.0 it did not pass;
  under 2.1.0 disc B passed and disc A passed only with T36-E9, which the owner accepted.
- **T36-R2 (the trial's tools).** Phase 0's scripts, with the new script of T36-E4 and the changes of T36-E6 and T36-E7.
- **T36-R3 (what the trial records).** F1 to F10; F9, the DVD, was run after the merge (see "After the merge").
- **T36-R4 (order and room).** Amended by T36-E5: no copy was deleted between the discs.
- **T36-R5 (no new reducer row).** Kept: `crates/core/src/job.rs` is unchanged on the branch.
- **T36-R6 (the copy's messages).** A copy is done with `MSG:5070` or `MSG:5079` and no `MSG:5069`. Amended by
  T36-E24: a copy that printed `MSG:5070` and was then ended because it did not exit is done.
- **T36-R7 (a copy plan lists its candidate set).** Built.
- **T36-R8 (what the hold offers).** The plan's titles, or for a plan with none every matched title, not wanted.
- **T36-R9 (a title the answers do not name).** Not wanted, written into the saved answers.
- **T36-R10 (what an approval after the copy carries).** At least one role, maybe the identity; labels and track
  answers refused; no approved reason.
- **T36-R11 (what is kept about the copy).** Completeness from `backup.txt`; `copy_read_failures`; `copy_index`.
- **T36-R12 (matching).** Widened by T36-E9 with the owner's yes. As built the equal-title case is tried when no copy
  title passes the same-title test, not only when none has the same source file (the review's A-M1; for the owner).
- **T36-R13 (`copy_hash_errors`).** On every offered title. Task 13 found it was lost at Decide and added it there;
  T36-E12 puts it among the titles point's reasons.
- **T36-R14 (room).** Staging alone before the copy and before the extraction. T36-E20 keeps a restart from promising
  library room early.
- **T36-R15 (the fallback).** Built as written; T36-E17 adds a DVD with nothing to fall back to, T36-E18 a failed scan
  that waits or fails by its class.
- **T36-R16 (one `makemkvcon`).** Built: Extracting holds the token and the slot.
- **T36-R17 (the extraction).** The guard stays (F4), on the copy scan's file (T36-E10), and the second scan goes to a
  numbered file (T36-E25).
- **T36-R18 (where a title's staged file is).** `staged_dir`.
- **T36-R19 (the sheet of a copy hold).** Built; T36-E13 adds sentence 21.
- **T36-R20 (a TV plan).** Kept or discarded only. Not tested by a whole job (see "Known limits"). Replaced on
  2026-12-18 by phase 4's pull request 4, which built its sheet and its whole jobs
  (`docs/phase4/cuts-and-leftovers.md`).
- **T36-R21 (fix-after on a copy job).** Widened by T36-E21: a title never extracted takes no role at a later gate
  hold either.
- **T36-R22 (`cancel`).** The two rows are built.
- **T36-R23 (waits).** Built; T36-E20 adds a return to Copying in `space_freed`.
- **T36-R24 (the hold is fed by the engine).** Built, with a refeed when the hold could not be persisted.
- **T36-R25 (a DVD).** No DVD was tried before the build, so a DVD is never copied. The DVD tried after the merge was
  copied only in a form copy mode cannot use, and the owner left this as built (see "After the merge"). T36-E17 gives
  its failure its own sentence.
- **T36-R26 (the five tests).** Moved; T36-E22 for one test's device and one scenario's layout.
- **T36-R27 (known limit: `compare-job`).** Stands (see "Known limits").
- **T36-R28 (the plan an extraction works from).** Amended by T36-E23: when the plan cannot be made again, nothing is
  extracted.
- **T36-R29 (titles with no staged file).** Built.

### The execution rulings

T36-E1 and T36-E4 to T36-E11 are under "The trial's rulings" below. T36-E9 is the one the owner ruled on. The others
here are not yet ruled on by the owner.

- **T36-E2 (the four tests to move).** Task 7 marks `#[ignore = "moved by Task 13"]` only on those of the four tests
  that fail after it, and Task 13 removes every mark. Why: an ignored test is a defect, and two of the four still
  passed. If wrong: none. Two were marked, and none is left.
- **T36-E3 (more scenarios).** Task 6 leaves `scenario.rs`'s unit test alone unless it fails, and later tasks may add
  the scenario variants their own tests need, with made-up values. Why: Task 7's restart test needed one more. If
  wrong: none.
- **T36-E12 (hash errors on the sheet).** At a copy hold `copy_hash_errors` is among the titles point's reasons. Why: a
  point has no evidence field. If wrong: one line.
- **T36-E13 (sentence 21).** An answer for a title the sheet does not offer is refused with `the answers name title
  {title}, which this sheet does not offer`. Why: the plan had no sentence for it. If wrong: one sentence.
- **T36-E14 (lower case after a label).** A sentence right after a point's label starts in lower case, as the file
  renders every point. If wrong: one line.
- **T36-E15 (`MSG:5081` in the stand-ins).** A stand-in copy that ends with `MSG:5070` prints `MSG:5081` after it.
  Why: the real copies did (F1). If wrong: one line per scenario.
- **T36-E16 (stacked scenarios).** `movie-direct`, `movie-direct-copy-plan`, `movie-direct-copy`, then at most one
  variant holding only the files that differ. If wrong: later tasks name four folders, not three.
- **T36-E17 (sentence 22).** A DVD in copy mode with nothing to fall back to fails with `a DVD is not copied whole, and
  the plan has no title to rip directly: the disc is left in`. Why: sentence 4 says "the copy is kept", and no copy was
  made. If wrong: one sentence.
- **T36-E18 (a failed copy scan that does not fall back).** When staging does not answer, the job waits for the share;
  a class other than `Unknown` or `MediaReadError` fails by that class. Both keep the copy. Why: a direct rip would hit
  the same wall. If wrong: one branch.
- **T36-E19 (sentence 6's counts).** The first number is the titles offered, the second the titles the fallback rips.
  If wrong: one argument. (Since 2026-12-29 neither counts an extra, and an extra found in the copy does not keep the
  job from falling back.)
- **T36-E20 (a restart and a return do as a live run does).** After a restart a copy-mode job in Inspecting or Decided
  gets no library promise; `space_freed` runs the copy's staging check for a return to Copying. Why: a live run makes
  no such promise (T36-R14). If wrong: two branches.
- **T36-E21 (a title never extracted).** A title of a copy job with no `rip_index` takes no role on any sheet after the
  extraction: at a hold with sentence 23, on a filed job with sentence 14. An extracted title that was later not wanted
  may be given a role again. Why: no second extraction is built, and sentence 14's "after the job is filed" is false at
  a gate hold. If wrong: one sentence and one condition.
- **T36-E22 (two test devices).** The moved test `a_retry_after_a_restart_plans_with_the_saved_answers` swaps in
  another scan while the engine is stopped, and `movie-direct-copy-two-subs` stands on `movie-direct-two-subs` below
  the copy plan, five layers. Why: the scan with no title never gives a plan, and the strict stack would repeat 12
  files. If wrong: one test's device and one scenario's layout.
- **T36-E23 (sentence 24).** When the saved answers of the hold cannot be read in Extracting, the step fails with
  `ExtractFailed { Unknown }` and `the answers of the hold after the copy cannot be read: no title is extracted`. Why:
  T36-R28 exists so the record's plan, with every candidate, is never extracted whole, and no reducer row leads back to
  the hold. If wrong: one sentence; the way out is a rip again or a discard.
- **T36-E24 (how a copy ends).** A copy with `MSG:5070` that then did not exit is `Copied`. A copy that ends by itself
  with `MSG:5069` or no final message is classed with the staging share asked first. Why: `copy_is_complete` reads that
  output as complete, and spec 10.2 puts the share first. If wrong: two branches. Since then a share or write failure
  no longer counts as a read failure, also when the copy printed a read error.
- **T36-E25 (the second scan).** Only titles not yet extracted, and the title being extracted again, take a new
  `copy_index`; the scan goes to `copy-rescan-<n>.txt` and replaces `copy-scan.txt` only once it reads as a scan. Why:
  an extracted title's folder must not move, and a cut scan must not strand the job. If wrong: one helper.
- **T36-E26 (`BDMV` not found).** It is believed only when the staging share still answers right after. Why: Windows
  reports a dropped share as "not found" (T35-R15), and a complete copy costs up to 90 minutes. If wrong: one more
  health call.
- **T36-E27 (R-A7's table).** The table is in the phase 2 engine design, part 9.4, not in `docs/phase2/engine.md` as
  the plan's Task 15 says. The two rows of T36-R22 go into that table, and `engine.md` gets a dated paragraph that
  names them. Why: the plan asks for the rows in the table, and the table is there. Cost if wrong: two rows.

## The whole-branch review

Two reviewers read `d627a87..7c36af1` by area: A, core, tools, `lazymkvctl`, `lazymkv-dev` and the scenarios; B, the
engine and its whole-job tests. Both said "with fixes", and neither found a Critical issue. One fix wave settled the
items below (`01b4a0c`), and one scoped re-review found each addressed, with no new finding.

- **A-I1, a failed copy was never classed by the staging share.** A copy that ended by itself with `MSG:5069` or no
  final message was classed by its read errors alone. Now the share is asked first (T36-E24). Four driver tests.
- **A-I2, a complete copy killed by the exit wait failed as a read error.** Now it is `Copied` (T36-E24). Test:
  `a_copy_that_hangs_after_its_done_line_is_copied`.
- **B-I1, a share that dropped at the `BDMV` look could delete a complete copy.** Now a "not found" is believed only
  when the share answers again (T36-E26). Test: `a_bdmv_not_found_on_a_share_that_then_drops_leaves_the_copy_as_it_is`.
- **B-I2, the extraction's index guard.** (a) The second match overwrote every title's `copy_index`; (b) the second
  scan overwrote `copy-scan.txt` in place; (c) no test reached the second scan, sentence 18 or the licence end. Now
  T36-E25, a new scenario `movie-direct-copy-moved`, and four whole jobs:
  `an_extraction_whose_title_moved_scans_the_copy_again_and_extracts_it_under_its_new_number`,
  `an_extraction_whose_title_moves_twice_fails_with_sentence_18`,
  `a_second_scan_of_the_copy_that_crashes_keeps_copy_scan_txt_and_a_retry_files` and
  `a_licence_message_in_an_extraction_waits_for_makemkv`.
- **B-M1, no plan made again in Extracting.** Now sentence 24 (T36-E23). Test:
  `answers_that_cannot_be_read_after_the_approval_extract_nothing`.
- **B-M2, five added lines over 120 columns.** Wrapped. One golden fixture line stays.
- **B-M5, the matching glue in two places.** Now one helper, `copy_matches`.

Not in the fix wave: A-I3 and B-M3, for the owner (items 1 and 3 of "For the owner to check"); A-M1, recorded here as
item 6; A-M2, item 7; A-M3, the scenario banners say MakeMKV 2.0.0 and the stand-in copy leaves out four messages the
reader does not read; A-M4, no driver test of the copy's licence, classed and busy branches; B-M4, item 9; the lasting
loop of Task 7's review, item 2.

Two points were parked when the re-review closed, ruled as follows:

- `match_again` replaces `copy-scan.txt` before it posts the new numbers. A stop between the two leaves the new scan
  with the old `copy_index`, and the guard could then pass on another title. Ruling: real and narrow; it needs a copy
  whose numbering moved between two scans, which the trial never saw, and a stop at that moment, and VerifyFile still
  compares the file with the disc's scan. It is not a regression: the code before the fix wrote in place before the
  same post. There is no second fix wave, so it goes to the owner as a follow-up (item 5). If wrong: one wrong
  extraction that verification most likely catches.
- The doc comment of `an_extraction_whose_title_moved_scans_the_copy_again_and_extracts_it_under_its_new_number` says
  an already extracted title keeps its file, which that test does not show; the unit test
  `a_title_already_extracted_keeps_its_copy_index_through_the_second_match` does. Ruling: a comment, for the same
  follow-up.

## The new sentences

The plan listed sentences 1 to 20. Sentences 21 to 24 were added by execution rulings: T36-E13, T36-E17, T36-E21 and
T36-E23. Each is copied from the code at `01b4a0c`; `{...}` names the value the code puts there.

The copy and its scan (`crates/tools`, `crates/engine`):

1. `the copy ended without MSG:5070 (exit code {code})`
2. `the copy failed (MSG:5069): {text}`
3. `makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the copy was ended`
   (`COPY_SHARE_LOST`)
4. `the copy of the disc could not be scanned, and the plan has no title to rip directly: the copy is kept and the
   disc is left in`
5. job.log: `the copy's scan ended without MSG:5011 and a TCOUNT line: direct mode for {count} titles`
6. job.log: `the copy's scan matches none of the {offered} offered titles: direct mode for {count} titles` (since
   2026-12-29 both numbers leave out the extras)
7. job.log: `the copy failed a second time on a read error: direct mode for {count} titles`
8. job.log: `a DVD is not copied whole: direct mode for {count} titles`
9. job.log: `the copy's scan does not list title {n}`
10. The note's detail: `the whole-disc copy could not be used, so the job switched to direct mode for its most likely
    titles (spec 6.3); job.log says why`

The hold and its answers (`crates/core`, `crates/engine`):

11. `job {job} is held after its copy: say which titles to extract (review {job})`
12. `the answers leave no title to extract: give at least one title a role, or discard the job`
13. `title {title} is not in the copy's scan, so it cannot be extracted`
14. `title {title} was not extracted from the copy: this version cannot extract it after the job is filed`
15. `job {job} is held after its copy: its tracks are answered once its titles are extracted`
16. The titles point of a copy hold: `The disc was copied whole. Say which title is the film. Nothing is extracted
    until you do. Each title names a file of the copy to play.` Since 2026-12-29, while extras are kept, there follows:
    `A title you leave open is kept as an extra, unless it only repeats another title.`
17. A title with no match, on the sheet: `not in the copy's scan`

The extraction (`crates/engine`):

18. `the copy listed another title under index {index} twice: title {n} was not extracted`

The terminal (`crates/ctl`):

19. `Accepted. The titles are extracted from the copy now.`
20. `Not answered: which title is the film. Nothing is extracted until it is answered.`

Added while the build ran:

21. `the answers name title {title}, which this sheet does not offer` (T36-E13)
22. `a DVD is not copied whole, and the plan has no title to rip directly: the disc is left in` (T36-E17)
23. `title {title} was not extracted from the copy: this version cannot extract it once the titles are chosen`
    (T36-E21)
24. `the answers of the hold after the copy cannot be read: no title is extracted` (T36-E23)

## The decided items

| The design (part 10, and what it names) | Task | The test that pins it |
|---|---|---|
| The trial (Z19) | 1 | the notes' F1 to F8, and T36-R1's verdict |
| `CopyDisc` and its messages | 2, 5, 7 | `a_copy_plan_copies_the_disc_and_is_held_after_the_copy` |
| The copy's scan while the disc is in | 5, 7 | `the_copy_is_scanned_before_the_disc_is_ejected` |
| The hold after the copy and its sheet | 4, 9 | `a_copy_hold_offers_every_candidate_with_scan_data_only` |
| Matching, extraction, verification | 2, 10 | `the_extraction_takes_the_copy_scans_index_not_the_disc_scans` |
| Equal titles (T36-E9) | 2, 7, 10 | `a_title_the_copy_lists_under_its_equal_playlist_is_matched` |
| A second hold for tracks | 13 | `a_copy_job_with_two_english_subtitle_tracks_is_held_twice` |
| The fallback (Z20) | 3, 8 | `a_copy_whose_scan_fails_rips_the_most_likely_titles_directly` |
| No candidate (Z10, Z28) | 3, 8 | `a_plan_with_no_candidate_fails_with_its_copy_kept` |
| `cancel`'s rows (R-A7) | 8, 10 | `cancel_event_covers_copying_and_extracting` |
| The copy's watchdogs (9.2) | 5, 8 | `a_silent_copy_is_killed_and_fails_as_a_read_error` |
| Resume of Copying and Extracting (9.6) | 7, 11 | `a_finished_copy_is_not_emptied_at_a_restart` |
| The stand-ins' three runs (14.1) | 6 | `every_copy_scenario_answers_its_three_runs` |
| Acceptance item 5 on stand-ins (14.2) | 13 | `a_film_forced_into_copy_mode_is_copied_held_extracted_and_filed` |
| One `makemkvcon` (spec 10.4) | 11 | `a_disc_put_in_during_an_extraction_waits_for_it` |
| Room (spec 7) | 7, 10 | `the_copy_asks_staging_for_the_disc_and_not_the_library` |

The plan's Review Focus, each with its test: a restart between the copy and its scan
(`a_finished_copy_is_not_emptied_at_a_restart`); a disc put in during an extraction
(`a_disc_put_in_during_an_extraction_waits_for_it`); the copy numbering titles otherwise
(`the_extraction_takes_the_copy_scans_index_not_the_disc_scans`); the share lost during the copy
(`a_share_lost_during_the_copy_waits_and_copies_again`); an approval with no title or a title not in the copy
(`an_approval_after_the_copy_without_a_wanted_title_is_refused`, in core and as a whole job).

## For the owner to check

1. **The guided run at the hold after the copy sends once the last title is answered,** with no last question. One
   wrong letter extracts another title, and after the extraction the way back is a new copy of the disc (rip again).
   The choice: a confirm question, in the form of "File it now?" with "extract", which needs a new sentence; or leave
   it.
2. **A complete copy that can be neither used nor checked on a healthy share** (a `BDMV` that is a file, a lasting
   refusal) makes the job go between waiting for the share and copying every minute, with two notifications each time
   and no cap. Nothing is lost. The choice: a cap, or Failed with Retry.
3. **The job.log line `not wanted; nothing is filed for it and its rip is kept`** (`NOT_WANTED_LINE`) is written for a
   title of a copy job that was never extracted, where no rip exists. The choice: new words for that case, or leave it.
4. **Sentences 21 to 24 are the controller's words,** not yet the owner's.
5. **A follow-up the fix wave parked:** `match_again` replaces `copy-scan.txt` before it posts the new numbers, so a
   stop between the two could let the next extraction take another title. The fix: post first, then replace.
6. **T36-E9 as built.** The equal-title rule is used when no copy title passes the same-title test
   (`same_scan_title`), where the ruling's words say "no copy title has the same source file" (review A, M1). It still
   needs an agreeing segment map, a duration within 2 s and MakeMKV's own `MSG:3309` line, so it cannot pick other
   clips. The choice: accept this reading, or narrow the code to the words.
7. **The sheet does not show that a title was never extracted.** The owner learns it only from the refusal (sentence
   23 or 14). Showing it needs new words.
8. **Still owed from the trial:** only the engine's scheduled task, which was left not running (T36-E1). The DVD and
   the scan of disc A under MakeMKV 2.1.0 were run and the trial's folders were deleted after the merge (see "After
   the merge").
9. **After the merge:** `crates/engine/src/steps.rs` is about 4500 lines; the copy and extraction steps, about 900,
   could move to their own module.
10. **The execution rulings other than T36-E9 are not ruled on.** Those that change what the owner sees: T36-E17,
    T36-E18, T36-E21, T36-E23, T36-E24 and T36-E26.

## Known limits

- **No extraction after the first** (T36-R21). A title never extracted takes no role after the extraction, at a gate
  hold or on a filed job (T36-E21). Extracting another title from a kept copy needs its own pull request.
- **`compare-job` on a job that fell back, or on a plan with no candidate** (T36-R27), reports the mode and the titles
  as different: a replay of the planner alone does not give the plan the engine posted.
- **A TV plan in copy mode** is copied and held, and can then only be kept or discarded until phase 4 (T36-R20). Its
  sheet's last line, `ONLY_DISCARD`, ends with "Its rip is kept.", where it is a copy. No whole job tests a TV plan in
  copy mode: it reaches copy mode only with no title, which needs a new family of scenarios. Phase 4's pull request 4
  built both on 2026-12-18: such a job is answered as a show or as a film, its answered titles are extracted and
  filed, and the scenarios `tv-copy-plan`, `tv-copy` and `tv-copy-dvd` test it (`docs/phase4/cuts-and-leftovers.md`).
- **A DVD is never copied** (T36-R25). MakeMKV 2.1.0 copies a DVD only as one image file, which copy mode as built
  cannot use, and the owner left it so on 2026-12-10 (see "After the merge"). A DVD in copy mode still passes the
  copy's space check for the disc's size first, so it can wait for staging room it does not need.
- **An approval still waiting for its turn when the engine restarts is lost** and must be given again. The same holds
  for a gate's approval waiting for the slot, since phase 2.
- **`lazymkv-dev compare-job` and `copy_hash_errors`.** Whether `compare-job` shows `copy_hash_errors` as a difference
  for a job held for it was not run. The reason is added by the engine's Decide (`copy_hash_reviews`), not by the
  replay, so it may.
- **`MSG:5069` and `MSG:5079` were never seen from a real copy.** Their exit codes and the lines around them are
  unknown; the stand-ins' values are made up.
- **Sentence 4 says "could not be scanned"** also for a copy that scanned and matched no offered title (review A
  declined to judge it).
- **A complete copy waits for its disc after a restart** before it is scanned again: the copy is scanned while the disc
  is in (design part 10).

The deferred minor findings of the task reviews, 17 in area A and 50 in area B, were triaged by the two final
reviewers. Those not fixed or listed above were ruled "leave":

- **Tests that could pin more.** No test of the "matches none" fallback (sentence 6), of sentence 9, of the copy
  scan's lost-share and own-class branches, of the complete-copy guard on a read failure, of an event refused at its
  delayed delivery, or of a rip again on a job failed from Extracting; sentence 23 is pinned in core only; the twin
  scenario's test does not assert its `MSG:3309` line; the label refusal's test also sends a title; the refile test
  does not assert its count is above zero; the early deletion of a copy job has a unit test only; `copy_hash_reviews`
  has no unit test of its own; VerifyFile in Extracting is unit-tested through one helper. (Since 2026-12-29 there is
  a test of the "matches none" fallback.)
- **Edges judged harmless.** The `BDMV` look, the emptying of the copy folder and its deletion are not bounded by the
  30 s share limit, as a rip's folder work is not; a local `backup.txt` that cannot be read counts as incomplete; a
  cancel between the deletion of a partial copy and the fallback's post leaves a plan a retry copies again; after a
  restart, before the plan is made again, Extracting's promise covers every candidate for a moment; an unreadable
  `files.json` gives no path to play and no log line; `offering` skips a number the scan does not list; two exits of
  `deliver` do not clear a waiting place; a torn last line of `transitions.jsonl` could panic one test hook.
- **Code shape.** `steps.rs`'s size (item 9); the staging reach check written in three places; the
  `rip\<key>` fallback in three; "add a reason, sort, hold" in three; copy-hold checks in two places of
  `lazymkvctl`; `ProbeHold`'s name; the sheet's one-line hint at a copy hold still names track answers, which the
  engine refuses with sentence 15; a few short-broken doc lines, imports out of order, and two byte-identical
  stand-in files.

## What pull request 7 takes from this one

The acceptance job of design part 14.2, item 5: one real film through copy mode on the mini PC, with
`direct_candidates_max` set so that it is copied. What to watch, since only a real disc shows it:

- the real output of a copy and of an extraction run by the engine, against what the stand-ins play (the order of
  messages, `MSG:5081`, the exit codes, the progress lines);
- the copy's scan against the disc's scan, title by title: numbers, source files and any `MSG:3309`;
- the time and the room: about 85 minutes and 90 GB on staging for a UHD's copy, and the extraction's time;
- the eject after the copy's scan, `disc_done`, and the drive free during the hold;
- the hold and its sheet as the owner sees them: the path to play, the guided run's lack of a last question (item 1);
- the open points above, among them the `NOT_WANTED_LINE` words and whether `compare-job` shows `copy_hash_errors`.

2026-12-14: pull request 7 ran item 5 on `pixelogic-03`: the real copy (76.8 min, 81.1 GB, codes 1004, 1011, 5072 and
5085 beyond the stand-in's) and extraction (20.0 min, end codes as the stand-in's), the copy's scan equal to the disc's
title by title, the eject, `disc_done` and the drive free during the hold, the guided run, the filing and `compare-job`
with no difference. The `NOT_WANTED_LINE` was written for the title never extracted; on 2026-12-14 the owner ruled "New
words" for that case (point 3 above; the acceptance's OR-11), for a small later pull request. No copy printed
`MSG:5079`, so `copy_hash_errors` was not met. Point 1 of "For the owner to check" is answered: the owner did the guided
run at the hold after the copy and answered "Fine as it is", so it is left as it is, with no confirm question. Its notes
are `docs/phase3/acceptance.md`.

Not tied to a pull request: a second extraction from a kept copy (T36-R21); a DVD in copy mode, which needs its own
form of copy and which the owner left as built on 2026-12-10 (see "After the merge"); a replay that gives a
fallen-back plan (T36-R27).

## Tests

The whole run on the Mac:

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The `--skip` filters out the layer-2 tests that need the
real `mkvmerge`; this pull request adds no layer-2 test, so CI's layer-2 count of six is unchanged.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `d8385a2` (Task 0) | 4169 | 0 | 5 |
| Task 2 | 4180 | 0 | 5 |
| Task 3 | 4186 | 0 | 5 |
| Task 4 | 4195 | 0 | 5 |
| Task 5 | 4207 | 0 | 5 |
| Task 6, after its fix round | 4211 | 0 | 5 |
| Task 7, before its two fix rounds | 4218 | 0 | 7 |
| Task 8 | 4232 | 0 | 7 |
| Task 9 | 4243 | 0 | 7 |
| Task 10 | 4259 | 0 | 7 |
| Task 11, before its fix round | 4272 | 0 | 7 |
| Task 12, after its fix round | 4287 | 0 | 7 |
| Task 13 | 4295 | 0 | 5 |
| The fix wave, the head `01b4a0c` | 4308 | 0 | 5 |

The head: 4308 passed, 0 failed, 5 ignored, with no warning. The five ignored are four `live_*` tests and one process
helper, as before this branch. From Task 7 to Task 12 two more were ignored, the two tests T36-E2 marked "moved by Task
13"; Task 13 moved them. The fix rounds of Tasks 7 and 11 were checked by their test files, not by a whole run. The
new whole jobs of Tasks 8 to 13 and of the fix wave ran ten times in a row; Task 7's test file ran two and three times
in a row. In Task 7's focused runs two older Direct tests timed out once on a 10 s wait and passed alone.
`Cargo.lock` did not change.

New files: `crates/fake-tools/tests/engine_copy.rs` (5 whole jobs), `crates/fake-tools/tests/copy_scenarios.rs` (6
tests), `crates/core/tests/fixtures/review-doc-gate.json`, and the scenario folders `movie-direct-copy`,
`movie-direct-copy-hash`, `-scan-crash`, `-reordered`, `-read-errors`, `-hang`, `-twin`, `-dvd`, `-two-subs`, `-moved`
and `movie-direct-no-title` under `corpus/scenarios/`. Every value in them is made up. New tests were also added to
`engine_disc_phase.rs`, `engine_file_phase.rs`, `engine_review.rs`, `engine_restart.rs`, `engine_refile.rs` and
`makemkv_driver.rs`, and to the unit tests of the crates touched.

CI on the three systems ran on the pull request for the first time; the Windows-only paths were not compiled before
it. Its first run failed on Linux in three tests of `copy_scenarios.rs`, and after one test-only fix every check
passed (see "After the merge").

## The trial

The design asks for a trial on real discs before any copy-mode code (part 10, Z19). It ran on the owner's mini PC,
with the drive listed as "BD-RE PIONEER BD-RW BDR-XS07U", firmware 1.01. Staging is a folder on a network share. The
two UHDs are named here `copy-trial-a` and `copy-trial-b`. Their recordings are kept in the private evidence
repository, not here.

The trial ran on two days and under two versions of MakeMKV (Windows, 64 bit):

- **2026-12-08, MakeMKV v2.0.0.** Both discs were scanned and copied. MakeMKV crashed scanning both copies.
- **2026-12-09, MakeMKV v2.1.0.** The owner said yes to the update. The two kept copies were scanned again, disc B
  was scanned again, and the film was extracted from each copy.

### The verdict

**Under MakeMKV 2.0.0 the trial did not pass.** On both UHDs the whole-disc copy worked, and on both MakeMKV crashed
while it scanned the copy. By the plan's ruling T36-R1 this is the case "both scans fail", and the result went to
the owner, who chose to try MakeMKV 2.1.0.

**Under MakeMKV 2.1.0 both copies scan, and the film extracted from each copy agrees with its disc's scan.** Point
by point, by T36-R1:

| T36-R1's point | Disc A | Disc B |
|---|---|---|
| The copy ended with `MSG:5070` and no `MSG:5069` | yes | yes |
| The copy's scan ended with `MSG:5011` and a `TCOUNT` line | yes | yes |
| Every title of the disc's scan is matched by one title of the copy's scan | 12 of 13 | 24 of 24 |
| The extracted title reconciles with every verdict yes | yes | yes |
| The disc passes | not by the rule as written | yes |

Disc B passes. Disc A meets every point but one. Its thirteenth title, the film, has another source file name in
the copy's scan than in the disc's scan. Each scan says, in its own `MSG:3309` line, that the other name is an equal
title which it skipped. The two have the same segment map, the same duration and the same 51 streams, and the film
extracted from the copy reconciles against the disc's title.

T36-R1 sends "a scan that lists titles which do not match" to the owner. So the result went to the owner once more,
with one proposal (T36-E9 below): count two titles as matched when MakeMKV itself calls their source files equal.
With that rule disc A passes too. **The owner answered "Yes, build it" on 2026-12-09**, so the build goes on with
that rule.

### The copy (facts F1, F2, F7), made by MakeMKV 2.0.0

The command is `backup --decrypt disc:0 <staging folder>`, with `-r --messages=-stdout --progress=-same --debug
--cache=1024`.

| Fact | Disc A (`copy-trial-a`) | Disc B (`copy-trial-b`) |
|---|---|---|
| The disc's own scan | exit 0, 36.4 s, 13 titles | exit 0, 116.5 s, 24 titles |
| Files on the disc | 802 | 855 |
| The copy's exit code | 0 | 0 |
| `MSG:5070` | once, as the last message but one | once, as the last message but one |
| `MSG:5069`, `5079`, `2003`, `2019` | none | none |
| Messages in order | 1005, 1004, 1011, 5072, 5085, 5070, 5081 | 1005, 1004, 5075, 1011, 5072, 5085, 5070, 5081 |
| Lines printed | 127,309 | 137,368 |
| Time | 5,271 s (88 minutes) | 5,046 s (84 minutes) |
| Size | 90,986,657,083 bytes in 943 files | 87,287,559,842 bytes in 894 files |
| Speed | 16.5 MB/s | 16.5 MB/s |
| Longest time between two lines | 8.1 s | 8.3 s |
| Longest time with progress not moving | 8.1 s | 9.1 s |
| Longest time with the total alone not moving | 34.0 s, at the start | 30.2 s, at the start |
| Top level of the copy | `BDMV`, `CERTIFICATE`, `MAKEMKV` | `BDMV`, `CERTIFICATE`, `MAKEMKV` |
| `BDMV/STREAM` files with the disc's size | 140 of 140 | 36 of 36 |
| Files of the disc with another size in the copy | none | none |
| Files of the disc not in the copy | the 22 under `AACS` | the 22 under `AACS`, and 2 under `BDMV/JAR` |
| Files only in the copy | 163 under `MAKEMKV` | 63 under `MAKEMKV` |

What this says for the build:

- **F1.** A copy that worked ends with exit 0 and `MSG:5070`, followed by `MSG:5081`. `MSG:5075` is MakeMKV's
  notice of a newer version; it can come in any run.
- **F2.** Progress lines come all through a copy. The longest silence was 8.3 s and the longest time without
  movement 9.1 s, far below `stall_timeout_s` (300). The watchdogs of a rip fit a copy as they are.
- **F7.** The copy holds every stream file at the disc's size. The path to play (T36-R19) can be built from the
  disc's own file listing. The two files of disc B that are not in the copy are listed by the disc with one and the
  same size of about 1 GB each. The trial did not read them.

Both copies were made by 2.0.0. Disc B was then copied once more by 2.1.0 (T36-E8): see "Disc B once more, every
step under MakeMKV 2.1.0".

### The scan of the copy under MakeMKV 2.0.0 (fact F3)

The command is `info file:<the copy>`, with the flags of the disc's own scan (`-r --messages=-stdout
--progress=-same --debug --minlength=120 --cache=1024 --profile=<all tracks>`).

| | Disc A | Disc B |
|---|---|---|
| Exit code | -1073741819 (0xC0000005) | -1073741819 (0xC0000005) |
| Time until the crash | 28.7 s | 47.7 s |
| Lines printed | 421 | 379 |
| `MSG:5011`, `TCOUNT` | neither | neither |
| Messages before the crash | 1005, 1004, 5075, 3006, 3344 | 1005, 1004, 5075, 3006, 3344, then 3025 nine times |
| Last stage named | "Processing titles" (3103) | "Processing titles" (3103) |
| Last lines | progress lines only | progress lines only |

Both scans pass "Processing AV clips", "Processing movie playlists", "Decrypting" and "Processing BD+ code", name the
Java runtime (3344), start "Processing titles" and crash there. This is the code and the stage of phase 0's crash on
a third UHD (EXP-03). So MakeMKV 2.0.0 has crashed on every copy of a UHD it was given here: three of three.

**The scan was run again** on the kept copies, with no disc needed, to tell what the crash depends on (ruling
T36-E4). A new script does it, `scripts/phase0/rescan-copy.ps1`.

| Variant | What differs | Disc A | Disc B |
|---|---|---|---|
| `same` | nothing | crash, 29.0 s; again after a restart of the mini PC: crash, 33.6 s | crash, 54.9 s |
| `bare` | no `--debug`, `--minlength`, `--cache`, `--profile` | crash, 21.1 s | crash, 55.1 s |
| `long` | `--minlength=3600` | crash, 21.2 s | crash, 51.6 s |
| `plain` | no flag at all, output for people | crash, 21.8 s | not run |
| `mapped` | the copy named through a drive letter, not `\\server\share` | not run | crash, 53.3 s |
| `robot` | `-r` only | exit -2 after 6.9 s, two lines, no scan | not run |

Every run that scanned crashed with the same code in the same stage. Under 2.0.0 the crash does not depend on
chance, on a flag, on robot mode or on how the path is written. `robot` says nothing about the crash: MakeMKV ended
before it opened the copy.

**The cause.** MakeMKV's own list of changes for version 2.1.0, dated the first day of this trial, names among its
fixes "Version 2.0.0 could crash reading unprotected discs". A decrypted copy has no `AACS` folder. Version 2.1.0
scans both copies (below), so this entry fits the crash.

### The update to MakeMKV 2.1.0

- The installer is `Setup_MakeMKV_v2.1.0.exe`, 15,161,167 bytes, from the link on MakeMKV's own download page. Its
  SHA-256 equals the one in MakeMKV's signed list for 2.1.0. The file carries no Windows signature; 2.0.0's
  programs carry none either.
- Before the install, 2.0.0's program folder was copied whole to `C:\lazymkv\makemkv-2.0.0` (28 files, every hash
  equal). 2.1.0 replaced 2.0.0 in its folder. Going back to 2.0.0 was not tried.
- The engine's setting `makemkv_min_version` is "2.0.0", a floor. Nothing in the code names 2.0.0 as the only
  version.
- **Disc B's own scan under 2.1.0** (113.1 s, 24 titles) equals its scan under 2.0.0 line for line, progress lines
  apart. Only the banner differs, and 2.0.0's notice of a newer version is gone. This is the one check made of
  2.1.0 against what the earlier phases read. No rip of a disc was made under 2.1.0.

### The scan of the copy under MakeMKV 2.1.0 (fact F3)

Same command, same flags, on the copies that 2.0.0 made.

| | Disc A | Disc B |
|---|---|---|
| Exit code | 0 | 0 |
| Time | 35.5 s | 63.8 s |
| Lines printed | 4,634 | 4,225 |
| `MSG:5011` | yes | yes |
| `TCOUNT` | 13, as the disc's scan | 24, as the disc's scan |

On disc B the copy's scan was compared with the disc's scan line by line, both under 2.1.0, progress lines apart.
The copy's scan lacks four lines and adds one, and every other line is the same:

- It lacks `MSG:1011` (LibreDrive), `MSG:3007` (direct disc access) and `MSG:5085` (the content hash table).
- It lacks `CINFO:32`, the disc's volume name. Disc A's copy lacks it too.
- It adds `MSG:3006`, "Opening files on harddrive".

### The two scans compared (fact F5)

| | Disc A | Disc B |
|---|---|---|
| The disc's scan made by | 2.0.0 | 2.1.0 (and 2.0.0, which gives the same) |
| The copy's scan made by | 2.1.0 | 2.1.0 |
| Titles in each scan | 13 and 13 | 24 and 24 |
| Matched by source file, segment map and duration | 12 | 24 |
| Matched only through MakeMKV's "equal title" line | 1, the film | 0 |
| Matched pairs with the same number in both scans | 11 of 13 | 24 of 24 |
| Matched pairs with the same stream list, every attribute | 13 of 13 | 24 of 24 |

Disc A in detail:

- The disc holds two playlists that play the same single stream file in full. MakeMKV keeps one of two equal titles
  and skips the other with `MSG:3309`, "Title X is equal to title Y and was skipped".
- The disc's scan keeps the higher-numbered playlist as title 0 and skips the lower one. The copy's scan keeps the
  lower one as title 0 and skips the higher one. Each scan's `MSG:3309` line names both.
- The disc's scan does not add its playlists in the order of their names. The copy's scan does. So two more titles
  have the numbers 1 and 2 on the disc and 2 and 1 in the copy.
- All else agrees: segment maps, durations, sizes and every stream attribute of all 13 pairs. Between the two
  scans the source file name differs on that one title and the output file name on these three, and nothing else.

**What causes this is not known.** Disc A's scan was made by 2.0.0 and its copy's scan by 2.1.0, so the version or
the copy may be the cause. On disc B neither changed anything. Disc A was not in the drive on the second day. A
scan of disc A under 2.1.0, which takes a minute, would tell. (It was run on 2026-12-10: the copy is the cause, not
the version. See "After the merge".)

What this says for the build:

- **A title's number in the copy's scan can differ from its number in the disc's scan.** The record's
  `copy_index` (T36-R11) is needed, as planned.
- **A title's source file name can differ too**, when the disc holds equal playlists. T36-R12 as written leaves
  such a title unmatched, and an unmatched title cannot be extracted. On disc A that title is the film. Ruling
  T36-E9 proposes the change.
- **The copy's scan has no volume name.** Nothing may read `CINFO:32` from a copy's scan.

### The extraction (facts F4, F8)

The command is `mkv file:<the copy> <title number in the copy's scan> <staging folder>`, with the scan's flags,
under 2.1.0. The film was taken from each copy: title 0 of disc A's copy, title 17 of disc B's.

| Fact | Disc A | Disc B |
|---|---|---|
| Exit code | 0 | 0 |
| Time | 1,573 s (26 minutes) | 1,313 s (22 minutes) |
| The file | 68,149,091,398 bytes, 30 tracks | 64,653,298,863 bytes, 14 tracks |
| Speed | 41.3 MB/s | 47 MB/s |
| `MSG:5011` (the run's own scan of the copy is done) | after 29.3 s | after 62.3 s |
| Longest time between two lines | 10.6 s, at the start | 30.9 s, in the run's own scan |
| Longest time between two lines after `MSG:5011` | 8.6 s | 3.5 s |
| `MSG:3307` | once for each title kept, 13 | once for each title added, 26 |
| `MSG:5015`, `5005`, `5036` | each once, in this order | each once, in this order |
| `MSG:3308`, `3028`, `5014`, `5003`, `5004`, `5037` | none | none |
| `MSG:4047` (an empty forced subtitle track left out) | 21 | 2 |
| `MSG:2008` (reads faster than it can write) | 10 | 1 |
| Read errors, write errors | 0, 0 | 0, 0 |
| The source file `MSG:3307` names for the title | the one the copy's scan names | the one the copy's scan names |

What this says for the build:

- **F4.** An extraction first scans the copy itself, and prints the title lines of a scan: `MSG:3307` for each
  title it adds, `MSG:3309` and `MSG:3025` for those it skips, then `MSG:5011`. Then come `MSG:5015`, the saving,
  `MSG:5005` and `MSG:5036`. So the lines the index guard reads are there (T36-R17: the guard stays).
- The run's own scan takes as long as the scan of the copy, half a minute to a minute, before any byte is saved.
  Its longest silence was 30.9 s. The rip's watchdogs fit.
- **F8.** An extraction from the share to the share ran at 41 to 47 MB/s, two and a half to three times the speed
  of the copy from the disc.

### The extracted film against the disc's scan (fact F6)

`lazymkv-dev reconcile` of the extracted file against the title of the disc's own scan, with the extraction's log.

| | Disc A | Disc B |
|---|---|---|
| The disc's title | title 0, by its other playlist name | title 17 |
| Streams the scan lists, streams MakeMKV left out | 51, 21 | 16, 2 |
| Track count | yes, 30 and 30 | yes, 14 and 14 |
| Order | yes | yes |
| Video | yes | yes |
| Chapters | yes, 20 and 20 | yes, 16 and 16 |
| Duration | yes, 6001 s and 6002.0 s | yes, 7812 s and 7813.0 s |
| Exit code | 0 | 0 |

Disc B's file reconciles the same against the disc's scan of either version. Disc A's file comes from the playlist
the copy's scan kept, and it reconciles against the equal playlist the disc's scan kept.

No direct rip of the same title was made, so the trial compares an extracted film with the scan, not with a rip.

### Disc B once more, every step under MakeMKV 2.1.0

Ruling T36-E8, slug `copy-trial-b2`. The scripts ran with their defaults: the disc's scan, the copy, the copy's scan,
the extraction of title 17.

| Step | Exit code | Time | Lines printed | Result |
|---|---|---|---|---|
| The disc's scan | 0 | 115.8 s | 3,918 | 24 titles |
| The copy | 0 | 5,030 s | 138,957 | 894 files, 87,287,559,842 bytes, 16.5 MB/s |
| The copy's scan | 0 | 56.4 s | 4,207 | `MSG:5011`, 24 titles |
| The extraction of title 17 | 0 | 1,312 s | 29,405 | 64,653,298,863 bytes, 14 tracks, 47 MB/s |

- **F1 under 2.1.0.** The copy's messages, in order: 1005, 1004, 1011, 5072, 5085, 5070, 5081. It ends with
  `MSG:5070`, then `MSG:5081`, and exit 0, as under 2.0.0. The longest silence was 9.1 s.
- **F2 and F7 under 2.1.0.** The copy's file list, with every size, equals the list of the copy that 2.0.0 made of
  the same disc: 894 files, the same bytes. 2.0.0 took 5,046 s.
- **F3 and F5.** The copy's scan equals the 2.1.0 scan of the copy that 2.0.0 made. The disc's scan equals the
  earlier 2.1.0 scan of the disc. Both were compared line by line, without the progress lines and the lines that
  name a path, a version or the drive. Against the disc's scan the copy's scan pairs 24 of 24 titles by source file,
  with the same numbers and the same stream lists.
- **F4.** The extraction scanned the copy first: `MSG:5011` came after 58.1 s. Its messages have the order the first
  extractions had. The longest silence was 26.1 s.
- **F6.** The extracted file was reconciled against the disc's title 17: every verdict is yes, and the output equals
  the first extraction's. The file has the size of the film extracted from the copy that 2.0.0 made.

So what the copies made by 2.0.0 showed holds for a copy made by 2.1.0, on this one disc.

### What was not run

- **The DVD (F9).** It needs a third disc from the owner. T36-R25 keeps the form the plan gives it for "no DVD's
  copy was seen to scan": copy mode makes no copy of a DVD. (It was run on 2026-12-10: see "After the merge".)
- **A scan of disc A under 2.1.0.** See "The two scans compared". (It was run on 2026-12-10: see "After the
  merge".)
- **A rip of a disc under 2.1.0.** The first job of the engine under 2.1.0 will be one.

### What happened besides

- Windows Update restarted the mini PC between the two discs on the first day, 28 minutes after disc A's copy had
  ended and 24 minutes after its last run. No run was cut. The mini PC was unreachable for two hours, until the
  owner logged on. One scan of disc A's copy was run again after the restart, with the same crash.
- The engine's scheduled task was found not running before the trial and was left so (ruling T36-E1).

### The trial's rulings

- **T36-E1.** The plan says to stop the engine's task before the trial and to start it after. It was found not
  running. It is left as found. If wrong: the owner starts it with one command.
- **T36-E4.** The crashed scan was run again under other flags, with a new script, before the next disc. Why: the
  design's question is whether MakeMKV scans a copy at all, and one run does not say whether a flag or chance is
  the cause. The copies were there and no disc was needed. T36-R2 allows a changed script in the trial's commit.
  If wrong: ten minutes.
- **T36-E5.** Neither copy was deleted (T36-R4 says to delete disc A's copy before disc B's is made). Why: a
  crashed scan can be tried again on a kept copy without its disc, for example with another version of MakeMKV, and
  a new copy costs 85 minutes with the disc in. Staging had room for both many times over. This is what made the
  second day's runs possible without a disc. If wrong: the copies stay in use until the owner says to delete them.
- **T36-E6.** `rescan-copy.ps1` gained `-Tag`. With it a recording is named `rescan-<variant>-<tag>.txt`, so
  2.1.0's scans stand beside 2.0.0's. Why: both are evidence. If wrong: nothing.
- **T36-E7.** `extract-from-copy.ps1` gained `-CopyScan`, the name of a later scan of the copy. Without it the
  script refuses a copy whose summary does not say ok, and both summaries say so because 2.0.0's scan crashed. With
  it the copy is used when its own part is good (`MSG:5070`, no failure code) and the scan named is a finished one.
  Why: a new copy of each disc would cost three hours and say nothing more about the extraction. If wrong: nothing;
  the script's default is as before.
- **T36-E8.** Disc B is copied a second time, under a new slug, with every step under 2.1.0 and the scripts'
  defaults: record, copy, the copy's scan, extraction. Why: both first copies were made by 2.0.0, and the engine
  will copy with 2.1.0, so F1, F2 and F7 should be seen under 2.1.0 once. The disc was in the drive and the owner
  need do nothing. If wrong: two hours of the mini PC and 152 GB on staging until they are deleted.
- **T36-E9, with the owner's yes of 2026-12-09.** T36-R12 gains one case. When no title of the copy's scan has
  the same source file, a title of the disc's scan is also matched by a title of the copy's scan when their segment
  maps agree, their durations are within 2 s, and one scan's `MSG:3309` line says that the one source file is equal
  to the other and was skipped. Still exactly one title of the copy's scan must fit. Why: MakeMKV itself calls the
  two titles equal, the trial found every stream of the pair the same, and without the rule the film of disc A
  cannot be extracted from its copy. If wrong: the rule is one function, and such a title stays unmatched.
- **T36-E10.** The index guard of an extraction expects, under the title's number in the copy's scan, the source
  file the copy's scan lists there, not the one the disc's scan lists. Why: an extraction prints the copy's scan's
  names (F4), and for a title matched through T36-E9 the two names differ, so the plan's wording would have
  failed every such extraction as a mismatch. If wrong: one argument.

- **T36-E11.** In the private evidence clone the trial's extraction evidence is kept one folder down, in
  `<slug>/backup/extract/`, with a note in each slug. Why: at `<slug>/extract/` the tuning report counted each
  extracted film as a rip missing from the tuning dataset, and one golden of the clone failed. The films are not
  tuning evidence. If wrong: one move back and a golden recorded again.

### What is on staging now

In the trial's folders: the two copies (91 GB and 87 GB), the two extracted films (68 GB and 65 GB), and the second
copy of disc B with its extracted film (87 GB and 65 GB). That is about 463 GB. All of it is deleted when the owner
says so, after the folders are listed. (It was deleted on 2026-12-09: see "After the merge".)

### What the build takes from the trial

The plan carries these under "What the trial gave": T36-R6 as written; T36-R12 widened by T36-E9; the index guard
kept (T36-R17) with the copy's scan's file (T36-E10); no copy of a DVD (T36-R25); and no `CINFO:32` in a copy's
scan.

## After the merge

The owner merged pull request krcm0209/lazymkv#56 on 2026-12-09 as main `f0c8c12`. This part was added on 2026-12-10,
by a pull request of its own that changes documents only. It tells what happened between the push and that day.

### CI

The first run failed on Linux, in three tests of `crates/fake-tools/tests/copy_scenarios.rs` (Task 6's file). Each
failed with "Text file busy" at the start of a freshly copied stand-in program. The file's two process starts were
bare `Command`s. Every other direct run of a copied stand-in goes through `lazymkv_engine::testkit::retry_busy`
(Rulings R29.c3 and R29.c4), and the Mac never shows this failure. The fix is commit `cfe656d` of the branch, a
test-only change: both starts go through `retry_busy`. On that commit every check passed, among them the tests on
Linux, macOS and Windows. The squash `f0c8c12` has the tree of `cfe656d`.

### The trial's folders

On 2026-12-09 the three trial folders on the staging share were listed: `copy-trial-a` (148.2 GiB), `copy-trial-b`
and `copy-trial-b2` (141.5 GiB each), each holding `backup` and `extract`. The owner answered "Yes, delete all". The
three folders were deleted in the desktop session by a one-off script. It takes only those three names, directly
under the staging folder, and only a folder that holds exactly `backup` and `extract`. The share's other folders
were not touched, and a listing after the deletion shows them.

### The DVD (fact F9)

Run on 2026-12-10 with one DVD of the owner's, under the slug `copy-trial-dvd`, with MakeMKV 2.1.0 and the trial's
drive. `record-disc.ps1` and `backup-disc.ps1` ran as they are. Two one-off scripts ran the probes of ruling T36-E28
below; they are not in the repository.

| Run | Result |
|---|---|
| The disc's scan | Exit 0, 70.2 s, 785 lines, `MSG:5011`, 7 titles: one of 1:50:06, six of about 2 to 3 minutes. |
| The copy into a folder created first | Refused: exit 0 after 6 s, codes 1005 1004 1011 5072 5068 5069 5080. |
| The copy into a path that does not exist | Done: exit 0, 611 s, 22,678 lines, codes 1005 1004 1011 5072 5070 5081. |
| `info file:` on what the copy left | Exit 10 after 6.8 s, 24 lines, no title. |
| `info iso:` on what the copy left | Exit 0, 15.3 s, 763 lines, `MSG:5011`, 7 titles. |

- **The refused copy.** `backup-disc.ps1` creates the destination folder empty before the call, as it did for the
  three UHD copies. For the DVD MakeMKV printed `MSG:5068`, "Folder ... already contains a backup, please choose
  another folder", then `MSG:5069`. Nothing was written.
- **The copy that worked.** The same command, with a destination that does not exist before the call. It printed no
  read error (`MSG:2003`), and the longest gap between two lines was 13.3 s. It left one file at that path, with no
  folder and no extension: 4,557,701,120 bytes, 7.1 MiB/s. So for a DVD the destination is an image file, and
  `MSG:5068` meant that the path exists.
- **The two scans of that file.** Named as a folder copy (`file:`, as copy mode names a copy) the scan ended at once
  with exit 10 and no message after its two start-up lines. Named as an image (`iso:`) it listed the disc's 7 titles.
  `compare-scans` of the disc's scan and the image's scan: 7 titles on each side, 7 in common, none on one side only.
  Every `TINFO`, `SINFO`, `CINFO` and `TCOUNT` line of the image's scan equals the disc's, the volume name among
  them. The disc's scan alone has six `MSG:1003` lines, one `MSG:1011` and three `MSG:2003` lines (a scrambled sector
  read without authentication); they did not stop it.
- **Not run.** No title was extracted from the image; the plan's DVD step has no extraction. So whether
  `mkv iso:` gives a file that reconciles with the disc's scan is not known.

**What it means.** MakeMKV 2.1.0 copies a DVD whole only as one image file, into a path that does not exist, and
scans the copy only when it is named as an image. Copy mode as built expects a folder with `BDMV` in it and names the
copy `file:` for its scan and its extractions. It cannot use a DVD's copy. T36-R25 as built is therefore right for
the copy mode that exists: a DVD takes the fallback at once (sentences 8 and 22).

**The owner's answer.** Asked "Should copy mode be built for DVDs too?", the owner answered "Leave as built" on
2026-12-10. A later build of copy mode for a DVD would need: a destination path that does not exist before the copy;
one image file where the completeness check and the review's play path expect a folder with `BDMV`; `iso:` for the
copy's scan and its extractions; and first a trial of an extraction from the image.

- **Ruling T36-E28.** One probe more with the DVD in: the same copy command into a path that does not exist before
  the call, and a scan of what it leaves, first as `file:` and then, when that gave no title, as `iso:`. Why:
  `MSG:5068` on an empty folder does not tell whether MakeMKV cannot copy a DVD or only objects to a destination
  that exists, and the three UHD copies went into folders created the same way. Cost if wrong: about 15 minutes of
  the mini PC and 5 GB on staging.

The recordings are in the private evidence clone under `copy-trial-dvd`. On staging the folder `copy-trial-dvd`
held the image (4.6 GB) and the empty folder of the refused copy. It was listed, the owner answered "Yes, delete it"
on 2026-12-10, and it was deleted in the desktop session by a one-off script that takes only that folder with
exactly those two entries. Nothing of the trial is left on staging.

### Disc A's scan under MakeMKV 2.1.0

Run on 2026-12-10 with disc A in the drive, by `record-disc.ps1` with `-ScanName scan-v210`, after pull request
krcm0209/lazymkv#57 had added the parts above. Exit 0, 35.8 s, 4291 lines, `MSG:5011`, 13 titles.

- **Against the disc's scan under 2.0.0.** Equal line for line, but for the version in the first line and the
  progress lines. The same playlist is kept and the same one skipped (`MSG:3309`), the titles have the same numbers,
  and each message code comes as often.
- **Against the copy's scan under 2.1.0.** Every difference told under "The two scans compared" is still there. The
  disc's scan keeps the higher-numbered of the two equal playlists and the copy's scan the lower one, and the two
  titles after it have the numbers 1 and 2 on the disc and 2 and 1 in the copy.

So the copy is the cause, not the version: one MakeMKV version scans this disc and its copy differently. The rule
for equal titles (T36-E9) and the copy's own title numbers (`copy_index`) are therefore needed for a copy as such;
the update to 2.1.0 did not remove the difference. The recording is in the private evidence clone under
`copy-trial-a`.

### What is still owed

The engine's scheduled task on the mini PC is still not running (T36-E1). Nothing else of the trial is owed.
