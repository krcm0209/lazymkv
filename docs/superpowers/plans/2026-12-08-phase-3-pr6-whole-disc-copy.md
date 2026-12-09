# Phase 3 Pull Request 6: Whole-Disc Copy Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A film with more candidates than `direct_candidates_max`, or with none, is copied whole, held with its
titles to choose from, and the chosen titles are extracted from the copy and filed, with no second read of the disc.

**Architecture:** Two stages. Stage 1 is the trial on real discs with the phase 0 scripts as they are; its result
decides whether stage 2 is built. In stage 2 the tool drivers gain a copy run and take a copy folder as the source of
a scan and of a rip, the line reader gains the copy's messages, and the engine builds `CopyDisc`,
`EmptyCopyDirectory`, `ExtractTitle` and the two steps of Extracting on the rows the reducer already has. The hold
after the copy reuses pull request 4's titles answer and its plan made again. The reducer gains no row.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools` with
scenario folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`), and for the trial the PowerShell scripts of
`scripts/phase0/` on the mini PC.

**Spec:** `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"; its parts 10, 8.1, 9.2, 9.6, 11, 12,
13 item 6, 14 and its calls Z10, Z19, Z20, Z28). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md`
("the spec") sections 6.3, 6, 7, 8.8, 10.1, 10.4 and 11. Beside them:
`docs/phase0/experiments/EXP-03-whole-disc-copy.md`, `docs/phase3/failures.md` ("What pull requests 6 and 7 take
from this one"), `docs/phase3/unsure-discs.md` ("What pull requests 5 to 7 take from this one"),
`docs/phase3/review.md` (its line on `HeldAs::AfterCopy`) and `docs/phase2/engine.md` ("The pull request that builds
copy mode").

This plan covers pull request 6 of the design's part 13. Pull request 7 gets its own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). No new crate: `Cargo.lock` does not change.
- Every cargo command carries the whole prefix. A build without `LAZYMKV_OCRS_MODELS` downloads two model files, and
  nothing is downloaded or installed without the owner's yes. Every subagent is told so in its brief.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task, never amended.
- Nothing is pushed and no pull request is opened without the owner's word (prerequisite 5).
- Every subagent is given a `model`, the smallest tier that fits: sonnet for Tasks 2, 6 and 12, opus for the other
  build tasks and for the whole-branch review. No subagent takes the session's own model by default.
- No title of the owner's discs, job ID, host, share, user name or drive serial in the repository or the ledger.
  `scripts/phase0/check-names.sh` exits 0 before every commit. Every value in a new scenario folder is made up
  (`no_scenario_holds_a_clone_value`, ruling RP21). The trial's discs are named only by their slugs,
  `copy-trial-a`, `copy-trial-b` and `copy-trial-dvd`.
- The trial's recordings go only into the private evidence clone. The repository gets counts and facts.
- The mini PC is touched only by Task 1. There: one `makemkvcon` at a time; every write goes under the staging
  share's `lazymkv-staging` folder, never into the libraries; share work runs in the owner's desktop session through
  `scripts/phase0/job.sh` and is waited for with `scripts/phase0/wait.sh`; the box is shared with other sessions, so
  Task 1 first checks that no other job runs. The engine's task is stopped and started only with the owner's yes.
- `core` stays pure: no file, clock, process or network access (RP19). A share is never read on the engine's owner
  thread. A secret's value never appears in a log, a reply or an error.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1. The job record's
  format stays `lazymkv job v1`: new keys are optional and are not written when empty. The reducer gains no row
  (T36-R5).
- The engine never overwrites a library file it did not create in the same job, and deletes nothing inside a library
  root except what spec 7 names. This pull request adds two deletions on the staging share, both inside the job's own
  folder: a copy that is not complete (`<staging>\<job id>\backup\`), and one title's extraction folder before it is
  extracted again (`<staging>\<job id>\extract\<title key>\`).
- No test waits for a real limit. Every limit a test meets is given short through `Limits`. A stand-in's pause is at
  least five times the limit it must pass. No test asserts that something took less than a given time.
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched. No layer-2 test is added, so
  `ffmpeg.yml`'s count stays at 6.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns.
- Rulings made while executing are labelled T36-E1, T36-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-08-phase-3-pr6-whole-disc-copy/progress.md` (git-ignored) and carried into the notes by
  Task 15. This plan's own rulings are T36-R1 to T36-R29.

## Owner prerequisites and decisions

| # | What | When |
|---|---|---|
| 1 | Reading this plan, and answers to the two questions below (or "as recommended") | before Task 0 |
| 2 | The word to build (see below) | before Task 0 |
| 3 | For the trial: the engine's task stopped meanwhile, and three disc changes (see below) | Task 1 |
| 4 | For the trial: a yes to delete each trial folder on staging (see below) | Task 1 |
| 5 | The word to push the branch and open it as a draft pull request | end of Task 14 |
| 6 | Marking the pull request ready for review | end of Task 15 |

- **2, the word to build.** It covers the trial and, when the trial passes by T36-R1, the build. Any other result
  of the trial comes back to the owner first.
- **3, the trial's hours.** A yes to stop the engine's task for about four hours and to start it again after. Disc A
  is put in at the start. One swap to disc B follows when asked, at any time in the first two hours. The DVD comes
  at the end if question 2 is yes.
- **4, the trial's room.** Each trial folder on staging is listed first, and deleted once its evidence is on the
  Mac. Up to about 150 GB is in use meanwhile.

## Questions for the owner

The plan is written for the recommended answer of each. Another answer changes only the tasks named.

1. **Which two discs the trial copies.** The design asks for two of the owner's UHDs.
   - (a, recommended) `fama-05` and `decoy-uhd-01`. The first is the disc phase 2 was accepted on, so its rip is
     known good and the extracted title can be compared with what was filed. The second has decoy playlists (24
     titles, 4 long, 236 playlists), the kind of disc copy mode exists for, and it is the likeliest to show the
     scan crash of EXP-03 again.
   - (b) Two other UHDs the owner names.
   Changes Task 1 only.
2. **A DVD in the trial.** The spec writes one copy command for every disc, and EXP-03 ran it on a UHD only. Whether
   MakeMKV 2.0.0 copies a DVD whole at all is not known.
   - (a, recommended) Yes: ten more minutes with one DVD in the drive, the copy command only. If the copy works and
     scans, a DVD in copy mode is built like any disc. If it does not, a DVD in copy mode takes the fallback at once
     (T36-R25).
   - (b) No: a DVD in copy mode takes the fallback at once, and the notes say that it was never tried.
   Changes Task 1's last disc and which form of T36-R25 Task 8 builds.

## This plan's rulings

Each is the planner's call where the design and the spec leave a choice. "If wrong" says what changing it costs.

**The trial**

- **T36-R1 (when the trial passes).** A disc passes when its copy ended with `MSG:5070` and no `MSG:5069`, the
  copy's scan ended with `MSG:5011` and a `TCOUNT` line, every title of the disc's scan is matched by exactly one
  title of the copy's scan (source file, segment map, duration within 2 s), and the title extracted from the copy
  reconciles against the disc's scan with every verdict yes. The build goes on when at least one UHD passes and the
  other either passes or fails only at the copy's scan (the fallback's case). Everything else stops the plan and goes
  to the owner: both scans fail (the design's own rule), a scan that lists titles which do not match, an extraction
  that does not reconcile, or a copy that fails on both discs. If wrong: the gate moves; nothing is built before it.
- **T36-R2 (the trial's tools).** The trial runs phase 0's scripts as they are (`record-disc.ps1`,
  `backup-disc.ps1`, `extract-from-copy.ps1`) under new slugs, and the Mac's `lazymkv-dev compare-scans` and
  `lazymkv-dev reconcile`. No engine code is written first (design part 10). A script that must change is changed in
  Task 1's commit and the notes say why. If wrong: nothing.
- **T36-R3 (what the trial records).** The facts F1 to F10 of Task 1's table, each named by the task that reads it.
  If wrong: a fact is missing and a build task takes its ruling's fallback form.
- **T36-R4 (order and room).** Disc A is recorded, copied and extracted, and its folder deleted, before disc B is
  copied, so staging holds one copy and one extracted title at a time. If wrong: about 60 GB more is in use for two
  hours.

**What the trial gave (2026-12-09, MakeMKV 2.1.0; the notes are `docs/phase3/whole-disc-copy.md`)**

- **T36-R6** stands as written. A copy that worked printed `MSG:5070`, then `MSG:5081`, and exited with 0.
- **T36-R12** is widened by T36-E9, with the owner's yes of 2026-12-09: see below it.
- **T36-R17**: an extraction prints the title lines (F4), so the guard stays. The file the guard compares is the
  copy's scan's, not the disc's scan's (T36-E10, below T36-R17).
- **T36-R25**: no DVD was tried, so `CopyDisc` on a DVD runs no copy.
- The copy's scan numbered two titles of one disc otherwise than the disc's scan did, so `copy_index` is needed.
- A copy's scan has no `CINFO:32` line (the volume name). Nothing may need it from a copy's scan.

**Core**

- **T36-R5 (no new reducer row).** Design part 12 names the reducer's only new rows, and none is for copy mode.
  Z28's failure is fed as `CopyFailed { failure: Unknown, second: false }` with its sentence. A licence message, a
  cancel and any other end of an extraction are fed as `ExtractFailed`. An extraction never fails as
  `MediaReadError`, so the row that resumes it when a disc arrives is never reached. If wrong: one row per case in
  `copy_line`, each with its test.
- **T36-R6 (the copy's messages).** A copy is done when its output holds `MSG:5070` or `MSG:5079` and no
  `MSG:5069`. `MSG:5079` also means hash failures. Any of the three starts the driver's wait for the exit. If the
  trial or a later disc shows `MSG:5079` beside a failure, the condition is one line. If wrong: that line.
- **T36-R7 (a copy plan lists its candidate set).** A film's plan in copy mode lists its whole candidate set, in the
  plan's order, as a Direct plan below the threshold does (T34-R2, which left a copy plan with its picks only). Why:
  the hold after the copy offers these titles, each needs a key and a record, and the fallback takes the first
  `direct_candidates_max` of them. If wrong: the offered titles are computed in a second place.
- **T36-R8 (what the hold offers).** The plan's titles. For a plan with none (Z10, and a TV plan with no title),
  every title of the disc's scan that the copy's scan matches, in title order, each `NotWanted` until the owner
  gives it a role; they are added to the plan and the record in the write of `CopyDone`. If wrong: the offer is
  wider or narrower; the answers' checks stay.
- **T36-R9 (a title the answers do not name).** At a hold after the copy, a title the owner's answers do not name is
  not wanted. The engine writes that into the saved answers, so the plan made again sees every title named. Why: a
  disc of this kind can offer dozens of titles, and the owner names one or two. If wrong: one function.
- **T36-R10 (what an approval after the copy carries).** It must give at least one title a role. It may give the
  film's identity. Track answers and labels are refused: no title is extracted yet. Its reasons are not carried, as
  the reducer's row drops them, so a job whose decision still has a reason is held a second time at the gate, as
  the design allows. If wrong: the reasons are saved and passed at `DecisionDone`.
- **T36-R11 (what is kept about the copy).** Whether a copy is complete is read from the job folder's `backup.txt`
  (the copy run's output, on the local disk) with the line reader, not kept in the record. The record gains
  `copy_read_failures` (how many copies failed on a read error) and each title gains `copy_index` (its number in
  the copy's scan). Why: an edit a step posts is written only with the step's own transition, so a restart between
  the end of the copy and the end of its scan would lose a flag and copy the disc again. If wrong: a flag and its
  write.
- **T36-R12 (matching).** A title of the disc's scan is matched when exactly one title of the copy's scan has the
  same source file, an agreeing segment map and a duration within 2 s (`disc::same_scan_title`). None or several is
  no match. A copy's scan "lists titles" when it ended with `MSG:5011` and a `TCOUNT` line and at least one offered
  title is matched. An offered title with no match stays on the sheet, marked, and cannot be given a role. If wrong:
  the rule is one function.
- **T36-E9 (equal titles; the owner's yes of 2026-12-09).** A disc can hold two playlists that play the same
  clips. MakeMKV keeps one and skips the other with `MSG:3309`, "Title X is equal to title Y and was skipped", and
  the trial saw the disc's scan keep one and the copy's scan keep the other. So when no title of the copy's scan
  has the same source file, a title is also matched by exactly one title of the copy's scan whose segment map
  agrees, whose duration is within 2 s, and whose source file a `MSG:3309` line of either scan ties to the title's
  own (one of the two was skipped as equal to the other). Two titles with the same source file stay no match. If
  wrong: such a title stays unmatched.
- **T36-R13 (`copy_hash_errors`).** `CopyDisc` puts the reason into every offered title's `rip_reviews`, and the
  extraction's verification keeps it, so the hold after the copy and the gate both show it. If wrong: one more
  field.

**The engine**

- **T36-R14 (room).** Before the copy only staging is checked, for the disc's size plus 2 percent
  (`staging_bytes_needed`); the library is not, since no title is chosen yet. Before the extraction staging is
  checked for the wanted titles' sizes plus 5 percent (`write_bytes_needed`). Both are promised as
  `PromisedStep::Rip`, the job's staged data. The library is checked before the remux, as for any job. If wrong: a
  new promise kind.
- **T36-R15 (the fallback).** When the copy's scan lists no title, or the copy fails a second time on a read error,
  the step posts the plan cut to its first `direct_candidates_max` titles with mode Direct, and the title records
  cut with it, then returns the event the reducer answers with `Planned { mode: Direct }`. After a second read
  failure the step deletes the partial copy first. After a failed scan the complete copy stays (spec 6.3 step 6a).
  With nothing to fall back to (the plan has no title, or the setting is 0): a failed scan is Z28's failure, and a
  read failure stays `MediaReadError` however often it happens. If wrong: the cut is one function.
- **T36-R16 (one `makemkvcon`).** An extraction runs `makemkvcon`, and spec 10.4 allows one at a time. A job in
  Extracting therefore holds the disc phase's token as well as the file-phase slot. It takes the slot first, then
  waits for the token while it keeps its place in the slot. It gives the token back when it leaves Extracting or
  waits. So a disc put in during an extraction waits for it, and titles are not extracted while another disc rips.
  If wrong (the owner would rather not have the file phase wait behind a rip): the order of the two waits.
- **T36-R17 (the extraction).** `mkv file:<copy> <copy_index> <staging>\<job id>\extract\<title key>\` with the
  scan's flags, read as a rip (`Call::Rip`), with the rip's watchdogs on staging and no struggling mark. If the
  trial shows that such a run prints the title lines the index guard reads (F4), the guard stays: a mismatch scans
  the copy again, matches again and extracts once more, and a second mismatch fails the title. If it prints none,
  the extraction runs without the guard, verification alone stands, and the notes say so. If wrong: the guard's
  switch.
- **T36-E10 (the guard's file).** F4: an extraction scans the copy itself and prints `MSG:3307`, "File X was added
  as title #N", for each title, with the names and numbers of the copy's scan. So the source file the guard
  expects under `copy_index` is the one the copy's scan lists there, read from the job folder's `copy-scan.txt`,
  not the disc's scan's. For a title matched through T36-E9 the two differ. If wrong: one argument.
- **T36-R18 (where a title's staged file is).** `<staging>\<job id>\extract\<key>\` when the title's record has a
  `copy_index` and the plan's mode is Copy, else `<staging>\<job id>\rip\<key>\`. One helper gives it to every
  reader. If wrong: one function.
- **T36-R19 (the sheet of a copy hold).** `review_doc::build` gives `HeldAs::AfterCopy`: the titles point, the
  identity point when the plan has an identity reason, every offered title with its length, chapters, size and
  segment map, and as its path to play the largest stream file of its segments in the copy. No track point and no
  collision point. The document's format stays `lazymkv review document v2`: `segments` is a new optional key. A DVD
  title has no path to play. If wrong: a format bump.
- **T36-R20 (a TV plan).** A TV plan in copy mode is copied and held, and can only be kept or discarded until phase
  4 (T34-R10 as it stands). If wrong: nothing in this pull request.
- **T36-R21 (fix-after on a copy job).** A title that was never extracted cannot be given a role on a filed job: the
  request is refused with sentence 14. Extracting from a kept copy after filing is not built. If wrong: a second
  extraction path, its own pull request.
- **T36-R22 (`cancel`).** `cancel_event` gains two rows: a step of Copying gives `CopyFailed { Unknown, second:
  false }`, a step of Extracting gives `ExtractFailed { Unknown }`. A cancelled copy fails with the disc left in,
  and `retry` deletes the partial copy and copies again. This changes R-A7's table (`docs/phase2/engine.md`).
- **T36-R23 (waits).** A job that waits for the share from Copying or Extracting is checked on staging only. A job
  that waits for space is checked with the check of the step it returns to. A job in Extracting that waits keeps
  the slot and gives up the token.
- **T36-R24 (the hold is fed by the engine).** The owner thread feeds `HoldForReview` when a transition enters
  `Ejected { after_copy: true }`, and at a restart for a job found there. Its reasons are the job summary's; when
  that list is empty it is `title_ambiguous`, since a copy job always goes to review (spec 6.3). A feed whose
  transition could not be persisted is kept and fed again.
- **T36-R25 (a DVD).** Decided by question 2 and F9. Until a DVD's copy is seen to scan, `CopyDisc` on a DVD runs
  no copy: it takes T36-R15's fallback at once, with job.log sentence 8. If wrong: the branch is removed.
- **T36-R26 (the five tests).** The three that need a failed job with its disc left in take Z28's failure. The two
  that need a failed Plan take a new scenario whose scan lists no title, which `plan` refuses. Task 13 names each.
- **T36-R28 (the plan an extraction works from).** Every step of Extracting works from the plan made again with
  the owner's answers. A step that finds a plan whose evidence does not carry `MADE_AGAIN` makes it again
  (`planned_again`) and posts it first. Why: `resume` and `retry` start Extracting at `ExtractTitle`, not at
  `CheckSpace`, and before the plan is made again every candidate still carries a role. If wrong: a restart at
  that moment extracts every candidate.
- **T36-R29 (titles with no staged file).** In a plan in copy mode, the steps that walk the plan's titles (Probe,
  the subtitle evidence, the staged size) take the wanted titles only, since a title that is not wanted was never
  extracted. `VerifyFile` in Extracting takes the title `ExtractTitle` took and counts `last` over the wanted
  titles. A Direct plan is not touched: its unwanted titles keep their rips (T34-R5). If wrong: one filter.
- **T36-R27 (known limit: `compare-job`).** A job that fell back to Direct mode, and a plan with no candidate, hold a
  plan that a replay of the planner alone does not give. `compare-job` on such a job without answers reports the
  mode and the titles as different. The notes list it for the owner. If wrong: the fallback moves into `core::plan`.

### New sentences

Exact text. `{n}` is a title number, `{id}` a job ID, `{count}` a number.

The copy and its scan (`crates/tools`, `crates/engine`):

1. `the copy ended without MSG:5070 (exit code {code})`
2. `the copy failed (MSG:5069): {text}`
3. The share-lost sentence of a rip, `RIP_SHARE_LOST`, with `copy` in place of `rip`, as `COPY_SHARE_LOST`.
4. `the copy of the disc could not be scanned, and the plan has no title to rip directly: the copy is kept and the
   disc is left in`
5. job.log: `the copy's scan ended without MSG:5011 and a TCOUNT line: direct mode for {count} titles`
6. job.log: `the copy's scan matches none of the {count} offered titles: direct mode for {count} titles`
7. job.log: `the copy failed a second time on a read error: direct mode for {count} titles`
8. job.log: `a DVD is not copied whole: direct mode for {count} titles`
9. job.log: `the copy's scan does not list title {n}`
10. The note's detail, replacing today's: `the whole-disc copy could not be used, so the job switched to direct mode
    for its most likely titles (spec 6.3); job.log says why`

The hold and its answers (`crates/core`, `crates/engine`):

11. `job {id} is held after its copy: say which titles to extract (review {id})`
12. `the answers leave no title to extract: give at least one title a role, or discard the job`
13. `title {n} is not in the copy's scan, so it cannot be extracted`
14. `title {n} was not extracted from the copy: this version cannot extract it after the job is filed`
15. `job {id} is held after its copy: its tracks are answered once its titles are extracted`
16. The titles point of a copy hold: `The disc was copied whole. Say which title is the film. Nothing is extracted
    until you do. Each title names a file of the copy to play.`
17. A title with no match, on the sheet: `not in the copy's scan`

The extraction (`crates/engine`):

18. `the copy listed another title under index {i} twice: title {n} was not extracted`

The terminal (`crates/ctl`):

19. `Accepted. The titles are extracted from the copy now.`
20. `Not answered: which title is the film. Nothing is extracted until it is answered.`

## Where each part of the design is built

| Design part | Task | Pinned by |
|---|---|---|
| 10, the trial (Z19) | 1 | the notes' F1 to F10, and T36-R1's verdict in the ledger |
| 10, `CopyDisc` and its messages | 2, 5, 7 | `a_copy_plan_copies_the_disc_and_is_held_after_the_copy` |
| 10, the copy's scan while the disc is in | 5, 7 | `the_copy_is_scanned_before_the_disc_is_ejected` |
| 10, the hold after the copy and its sheet | 4, 9 | `a_copy_hold_offers_every_candidate_with_scan_data_only` |
| 10, matching, extraction, verification | 2, 10 | `the_extraction_takes_the_copy_scans_index_not_the_disc_scans` |
| 10, a second hold for tracks | 13 | `a_copy_job_with_two_english_subtitle_tracks_is_held_twice` |
| 10, the fallback (Z20) | 3, 8 | `a_copy_whose_scan_fails_rips_the_most_likely_titles_directly` |
| 10, no candidate (Z10, Z28) | 3, 8 | `a_plan_with_no_candidate_fails_with_its_copy_kept` |
| 10, `cancel` rows (R-A7) | 8, 10 | `cancel_event_covers_copying_and_extracting` |
| 9.2, the copy's watchdogs (`RipWatch`) | 5, 8 | `a_silent_copy_is_killed_and_fails_as_a_read_error` |
| 9.6, resume of Copying and Extracting | 7, 11 | `a_finished_copy_is_not_emptied_at_a_restart` |
| 14.1, the stand-ins' three runs | 6 | the scenario folders and `no_scenario_holds_a_clone_value` |
| 14.2 item 5 (for pull request 7) | 13 | `a_film_forced_into_copy_mode_is_copied_held_extracted_and_filed` |
| spec 10.4, one `makemkvcon` | 11 | `a_disc_put_in_during_an_extraction_waits_for_it` |
| spec 7, room | 7, 10 | `the_copy_asks_staging_for_the_disc_and_not_the_library` |

## Review Focus

Five conditions the spec implies and no line of it tests, most likely first. Each has its test in the task that owns
the code.

1. **A restart between the end of the copy and the end of its scan.** The owner expects the 40 minute copy to be
   kept. Task 7: `a_finished_copy_is_not_emptied_at_a_restart`.
2. **A disc put in while titles are extracted.** The owner expects it to wait, not to fail with "a `makemkvcon` is
   already running". Task 11: `a_disc_put_in_during_an_extraction_waits_for_it`.
3. **The copy's scan numbers the titles in another order than the disc's scan.** The owner expects the title they
   chose, not the one with the same number. Task 10: `the_extraction_takes_the_copy_scans_index_not_the_disc_scans`.
4. **The staging share is lost in the middle of the copy.** The owner expects the job to wait and to copy again
   from scratch, never to go on with a copy that only looks complete. Task 8:
   `a_share_lost_during_the_copy_waits_and_copies_again`.
5. **An approval after the copy that names no title, or a title the copy does not hold.** The owner expects a
   refusal that says what to do, before anything is written or extracted. Tasks 4 and 9:
   `an_approval_after_the_copy_without_a_wanted_title_is_refused`.

## What reading the code found

Facts the tasks build on, read at `d627a87`. Line numbers move; the names do not.

- **The reducer is ready** (`crates/core/src/job.rs`, `copy_line`): `Planned { Copy }` and `SpaceOk` give Copying
  with `CopyDisc`; `CopyDone { scan_listed_titles: true, .. }` gives `RipVerified { after_copy: true }` with `Eject`;
  `CopyDone { scan_listed_titles: false, .. }`, and `CopyFailed { MediaReadError, second: true }`, give
  `Planned { Direct }` with `RecordNote { DirectModeFallback }` and `CheckSpace`; any other `CopyFailed` is its
  failure's outcome; `Ejected { after_copy: true }` and `HoldForReview` give `NeedsReview { AfterCopy }`; that and
  `ReviewApproved` give Extracting with `CheckSpace`; in Extracting `SpaceOk` gives `ExtractTitle`, `TitleExtracted`
  gives `VerifyFile`, and the verify events go to the next title or to Inspecting with `Probe`. `resume` gives
  Copying `[EmptyCopyDirectory, CopyDisc]` and Extracting `[EmptyTitleDirectory, ExtractTitle]`. About 20 tests pin
  these rows.
- **The engine builds none of it** (`crates/engine/src/steps.rs`): `CopyDisc`, `ExtractTitle`, `EmptyCopyDirectory`,
  `(CheckSpace, Extracting)` and `(VerifyFile, Extracting)` end in "is not built in this version", and `Step::plan`
  fails a Copy plan with `COPY_PLAN`. Nothing feeds `HoldForReview`. `approval` and `take_approval`
  (`owner.rs`) take only `Held::DispositionGate`.
- **The tools know only a disc** (`crates/tools/src/makemkv.rs`): `scan_args` and `rip_args` write `disc:{drive}`;
  there is no copy run; `Ending::of(call)` has no copy ending; `core::robot::lines::Call` is `DriveList`, `Scan` or
  `Rip { index, source }`, and 5069, 5070 and 5079 are read nowhere.
- **The plan** (`crates/core/src/plan/mod.rs`): a Copy plan keeps its picks only; `made_again` keeps the earlier
  plan's titles, keys and mode, and wants every earlier title named once titles are answered;
  `staging_bytes_needed` already gives a Copy plan the disc's size plus 2 percent. The engine makes a plan again
  from the job folder with `file_phase::planned_again`.
- **The review document** (`crates/core/src/review_doc.rs`): `HeldAs::AfterCopy` exists and is never produced;
  `nothing_to_review` refuses that hold; `check_titles` refuses a title with no item on the sheet.
- **The staged folder is written as `rip` in five places**: `steps.rs` (`rip_dir`), `space.rs` (`staged_bytes`),
  `refile.rs` (`rip_state`), `review_build.rs` (`read_evidence`) and `staged_report`, which with `verify_rip` reads
  `rip.txt` only, though `core::reconcile::RIP_LOG_NAMES` already names `extract.txt` too.
- **The token and the slot** (`crates/engine/src/owner.rs`): `keeps_token` is true for disc-phase states only;
  `deliver` queues an event for the token only when its new state is a disc-phase state; `grant_next` feeds a slot
  event at once; `Worker::runs_makemkv` knows `RunScan` and `RipTitle`. `restart.rs`'s `holds_slot` and
  `held_promise` do not know Copying or Extracting.
- **The file phase walks every title of the plan**: Probe and the subtitle evidence step call `staged_file` for
  each title of `plan.titles`; `verify_rip` takes the first title that is not done, feeds `TitleRipFailed` (which
  Extracting rejects) and counts `last` over every later title; `staged_bytes` takes the plan alone;
  `rebuild_promises` promises a remux on the library for `RipVerified` and `Ejected` whatever `after_copy` is.
  `Plan::wanted_titles` exists, and Decide uses it.
- **EXP-03** (MakeMKV 2.0.0, one UHD): the copy to the share worked (56.9 GB in 39 minutes, `MSG:5070`, 73,557
  lines, so progress lines are printed); its command line had no `--minlength` and no `--profile`; the copy's scan
  crashed after about 10 s with no `MSG:5011`; `mkv file:` was never run.
- Three maps of the code, written for this plan, are in `.superpowers/plan-pr6/` of the planning worktree
  (git-ignored): `map-core.md`, `map-tools.md`, `map-engine.md`. They may be given to an implementer when present.

---

### Task 0: Start (controller)

- [ ] **Step 1:** `git fetch origin`. Make the branch `phase-3-whole-disc-copy` from `origin/main` (at or after
  `d627a87`) with this plan's commit on it. `git status` is clean.
- [ ] **Step 2:** Make the ledger's folder with the sdd-workspace script, and write the ledger's first line, the
  owner's answers to the two questions, and the pre-flight table.
- [ ] **Step 3:** Run the whole run. Expected: 0 failed. Record the counts in the ledger as the baseline.

## Stage 1: the trial

### Task 1: The trial on real discs (controller, with the owner)

Nothing is built or changed in `crates/`. The owner's part is three disc changes and one-word answers.

**Files:**
- Create: `docs/phase3/whole-disc-copy.md` (its first part, "The trial")
- Private, not in this repository: the recordings `copy-trial-a`, `copy-trial-b` and `copy-trial-dvd` in the
  evidence clone of the main checkout

**What the trial records (T36-R3).** Per disc, in the notes:

- **F1.** The copy's last messages in order, its exit code, which of 5070, 5069 and 5079 it printed, its lines,
  seconds and MB/s. Read by T36-R6 and Task 5.
- **F2.** Whether progress lines come all through the copy, the longest gap between two lines, and the longest
  stretch with progress not moving. Read by Tasks 5 and 8, for the watchdogs' limits.
- **F3.** Whether the copy's scan ended with `MSG:5011` and a `TCOUNT` line, and its seconds; for a crash, the exit
  code and the codes of its last ten lines. Read by T36-R1 and Task 7.
- **F4.** Which of 3307, 3308, 3028, 5014, 5015, 5003, 5004, 5005, 5036 and 5037 an `mkv file:` run prints, and in
  which order. Read by T36-R17 and Task 10.
- **F5.** `compare-scans`: titles on one side only, whether a matched pair has the same number in both scans, and
  whether their stream lists agree. Read by T36-R12 and Tasks 2 and 10.
- **F6.** `reconcile` of the extracted title against the disc's scan: every verdict. Read by T36-R1.
- **F7.** The copy folder's top-level names, and whether every `BDMV\STREAM` file has the size `files.json` gives.
  Read by Task 9, for the path to play.
- **F8.** The extraction's seconds, MB/s and exit code. For the notes.
- **F9.** The DVD: what the copy command prints and leaves, and whether `info file:` scans it. Read by T36-R25 and
  Task 8.
- **F10.** MakeMKV's version, and the drive's name as listed, without its serial. For the notes.

- [ ] **Step 1: Check the mini PC.** Over SSH: it answers; `C:\lazymkv\src\scripts\phase0\` holds `env.ps1`,
  `record-disc.ps1`, `backup-disc.ps1` and `extract-from-copy.ps1` with this branch's hashes (copy only these files
  with `scp` when they are missing; never run `scripts/box.sh`, which empties that folder under another session); no
  phase 0 job is running; the engine shows no job in a working state; staging has 150 GB free (a listing job in the
  desktop session). Anything else: stop and ask the owner.
- [ ] **Step 2: Ask the owner** for prerequisites 3 and 4 in one message, with the two discs named by their real
  titles in chat only. Then `Stop-ScheduledTask lazymkv-engine`.
- [ ] **Step 3: Disc A, record and copy.** With disc A in:
  `scripts/phase0/job.sh record-disc.ps1 copy-trial-a-record -Slug copy-trial-a`, then
  `scripts/phase0/wait.sh copy-trial-a-record` (exit 3 means run it again); then
  `scripts/phase0/job.sh backup-disc.ps1 copy-trial-a-backup -Slug copy-trial-a` and its wait. Expected last line:
  `RESULT ok`, or `RESULT FAILED:` with the scan's crash, which is a result, not an error of the trial. Tell the
  owner the disc can be swapped for disc B now.
- [ ] **Step 4: Disc A, compare.** From the main checkout: `scripts/phase0/pull-recording.sh copy-trial-a`. Then
  `CARGO run -p lazymkv-dev --locked --offline -- compare-scans <rec>/scan.txt <rec>/backup/scan-file.txt`. Pick K,
  the number in the copy's scan of the title matched to the disc's main feature, and N, that feature's number in
  the disc's scan. When the copy's scan failed, skip Steps 5 and 6 for this disc.
- [ ] **Step 5: Disc A, extract.** `scripts/phase0/job.sh extract-from-copy.ps1 copy-trial-a-extract -Slug
  copy-trial-a -Title K` and its wait. No disc is needed.
- [ ] **Step 6: Disc A, verify.** Pull again. `CARGO run -p lazymkv-dev --locked --offline -- reconcile
  <rec>/scan.txt N <rec>/extract/mkvmerge.json --selection all --rip-log <rec>/extract/extract.txt`. Expected: exit
  0, every verdict yes.
- [ ] **Step 7: Delete disc A's folder on staging.** List it, show the owner the listing's total, and delete it on
  the yes of prerequisite 4, in the desktop session.
- [ ] **Step 8: Disc B.** Steps 3 to 7 with `copy-trial-b`.
- [ ] **Step 9: The DVD** (question 2 (a)). Ask for the DVD. Steps 3 and 4 with `copy-trial-dvd`; no extraction.
  Delete its folder as in Step 7.
- [ ] **Step 10: Start the engine's task again** (`Start-ScheduledTask lazymkv-engine`), and check that it answers
  `lazymkvctl status`. Tell the owner the drive is free.
- [ ] **Step 11: Write the notes' first part**, "The trial": the day, MakeMKV's version, F1 to F10 for each
  disc, and the verdict by T36-R1. No title, no job ID, no path of the share. Commit the three recordings in the
  evidence clone (signed, not pushed).
- [ ] **Step 12: The gate.** Write the verdict into the ledger as a ruling. On "the build goes on": write next to
  each of T36-R6, R12, R17 and R25 which form the facts give, and go on. On anything else: commit the notes, give
  the owner the result with the choices the design names, and stop.
- [ ] **Step 13: Commit** `docs: the whole-disc copy trial`.

## Stage 2: the build

### Task 2: The line reader reads a copy; the record and the match

**Files:**
- Modify: `crates/core/src/robot/lines.rs`, `crates/core/src/record.rs`, `crates/core/src/disc.rs`
- Test: the three files' unit tests

**Interfaces:**
- Produces, in `core::robot::lines`: `Call::Backup`; `RunSummary.copy_done: bool` (a `MSG:5070` or `MSG:5079` was
  read), `RunSummary.copy_failed: bool` (`MSG:5069`), `RunSummary.copy_hash_errors: bool` (`MSG:5079`);
  `pub fn copy_complete(&self) -> bool` on `RunSummary`: `copy_done && !copy_failed`. The three are set only while
  reading `Call::Backup`. Progress, read errors, write errors and classed messages are read in a copy as in a rip.
- Produces, in `core::record`: `JobRecord.copy_read_failures: u32` and `TitleRecord.copy_index: Option<u32>`, each
  `#[serde(default)]` and not written when 0 or None.
- Produces, in `core::disc`: `pub fn equal_titles(scan: &Scan) -> Vec<(String, String)>`: for each `MSG:3309` line
  of a parsed scan, its last two parameters, the skipped file and the kept file. `Disc` gains no field.
- Produces, in `core::disc`: `pub fn match_in_copy(title: &Title, copy: &Disc, equal: &[(String, String)]) ->
  Option<u32>`: the number of the one title of `copy` for which `same_scan_title` holds; None when several do. When
  none does: the number of the one title of `copy` whose segment map agrees (`segment_maps_agree`), whose duration
  is within `DURATION_MATCH_S`, and whose source file and the title's own are the two files of one pair of `equal`,
  in either order; None when none or several are (T36-R12, T36-E9). Callers pass the pairs of both scans.

- [ ] **Step 1: Write the failing tests.**
  - `a_copy_is_done_at_5070_without_5069`: lines ending with a 5070 line give `copy_complete()` true, hash errors
    false.
  - `a_5079_is_a_done_copy_with_hash_errors`: a 5079 line alone gives `copy_done`, `copy_hash_errors` and
    `copy_complete()` true.
  - `a_5069_fails_the_copy_whatever_else_it_printed`: 5070 then 5069, and 5069 alone, give `copy_complete()` false.
  - `a_scan_never_sets_the_copy_fields`: the 5070 line read as `Call::Scan` leaves all three false.
  - `a_copy_reads_progress_and_read_errors_as_a_rip_does`: two `PRGV` lines and one `MSG:2003` line give the events
    a rip's reader gives.
  - `a_record_without_copy_keys_reads_and_writes_back_unchanged`, and `copy_keys_are_written_only_when_set`.
  - `a_title_is_matched_by_exactly_one_copy_title`: one agreeing title under another number gives that number; none
    gives None; two agreeing titles give None; a title with the same number and another source file is not it.
  - `the_equal_title_lines_of_a_scan_are_read`: a scan text with two `MSG:3309` lines gives the two pairs, skipped
    file first; a scan with none gives an empty list.
  - `a_title_is_matched_through_an_equal_title_line`: the title is `00801.mpls`, the copy lists `00040.mpls` with
    the same segment map and duration; with the pair in either order it is matched, with no pair it is not, with
    another segment map or a duration 3 s off it is not, and with two such titles in the copy it is not.
  - `a_title_with_its_own_source_file_in_the_copy_is_not_matched_through_a_pair`: the copy lists both files; the
    one with the same source file is the match.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline robot::lines record disc`. Expected: FAIL to
  compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `core: a copy's messages, the record's copy keys and the match of a title in a copy`.

### Task 3: The plan in copy mode, its fallback and its offer

**Files:**
- Modify: `crates/core/src/plan/mod.rs`
- Test: `crates/core/src/plan/` tests, and any golden that changes

**Interfaces:**
- Changes: a film's plan in copy mode lists its candidate set (T36-R7): the widening that T34-R2 gave a Direct plan
  below the threshold applies to both modes.
- Produces: `pub fn fallen_back(plan: &Plan, max: u32) -> Option<Plan>`: None when `max` is 0 or the plan has no
  title; else the plan with `mode: Mode::Direct` and its first `max` titles, nothing else changed (T36-R15).
- Produces: `pub fn offering(plan: &Plan, disc: &Disc, numbers: &[u32], dvd: bool) -> Plan`: a plan with titles is
  returned as it is; a plan with none gets one `PlannedTitle` per number of `numbers`, in that order, with role
  `PlannedRole::NotWanted`, the key `title_key(position, title, dvd)` and the scan's length, size and source file
  (T36-R8).

- [ ] **Step 1: Write the failing tests.**
  - `a_copy_plan_lists_its_whole_candidate_set`: a made-up disc with three rivals and no pick; with
    `direct_candidates_max` 2 the plan is Copy with three titles; with 4 it is Direct with the same titles and keys.
  - `a_copy_plan_whose_candidates_are_all_picks_lists_each_once`.
  - `the_fallback_keeps_the_first_titles_and_their_keys`: five titles and `max` 2 give the first two, mode Direct,
    the same keys, identity and reviews.
  - `there_is_nothing_to_fall_back_to_without_titles_or_with_a_limit_of_0`.
  - `a_plan_with_no_title_offers_every_given_title_as_not_wanted`: numbers 3, 0, 7 give keys `t00-`, `t01-`, `t02-`
    in that order; a plan with titles comes back equal.
  - `a_plan_made_again_from_an_offered_plan_keeps_every_key`: `plan` with `earlier` the offered plan and answers that
    name every title give the answered roles under the offered keys.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline plan`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS. A golden that
  changed is named in the report with its reason; only a plan in copy mode may change.
- [ ] **Step 5: Commit** `core: a copy plan lists its candidates, falls back and offers every title`.

### Task 4: The review document of a hold after the copy

**Files:**
- Modify: `crates/core/src/review_doc.rs`
- Test: its unit tests and goldens

**Interfaces:**
- Consumes: `TitleRecord.copy_index` (Task 2).
- Produces: `nothing_to_review` admits `NeedsReview { held: Held::AfterCopy }`. `build` gives `HeldAs::AfterCopy`
  for it (T36-R19): the identity point when the plan has an identity reason; the titles point with sentence 16,
  listing every title of the plan; no track point and no collision point; `copy_hash_errors`, when a title carries
  it, as the existing `COPY_HASH_ERRORS` sentence among the titles point's evidence.
- Produces: `DocTitle.segments: Option<String>`, not written when None: the scan's segment map of a title at a copy
  hold, None on every other document. `DocTitle.staged_path` is what `DocInputs.staged` gives for the key, as today.
  `DocTitle.missing_from_copy: bool`, not written when false: true at a copy hold for a title whose record has no
  `copy_index`; its item carries sentence 17.
- Produces: `check` at a copy hold refuses, in this order: a track answer or a collision answer (sentence 15); no
  title answer (sentence 11); a role for a title that is `missing_from_copy` (sentence 13); answers that leave no
  title wanted (sentence 12). The checks of T34-R8 (two films, a cut's name, an episode role) stay. Labels are not
  `check`'s: Task 9 refuses them.
- Produces: `pub fn naming_every_title(doc: &ReviewDoc, overrides: Overrides) -> Overrides`: at a copy hold, the
  answers with a not-wanted entry added for every title of the document they do not name (T36-R9); on any other
  document, the answers unchanged.
- `render` prints a copy hold's titles with their segment map and their path to play, and sentence 17 where it
  applies. `question` and `answer_line` serve a title of a copy hold as they serve a ripped one.

- [ ] **Step 1: Write the failing tests.**
  - `a_copy_hold_offers_every_candidate_with_scan_data_only`: a record held after its copy with three titles gives
    `HeldAs::AfterCopy`, one titles point with sentence 16, three titles each with length, chapters, size, segments
    and the given path, and no audio or subtitle item.
  - `a_copy_hold_with_no_identity_asks_for_the_film_too`.
  - `a_title_the_copy_does_not_hold_is_marked_and_takes_no_role`: sentence 17 on the sheet, sentence 13 from `check`.
  - `an_approval_after_the_copy_without_a_wanted_title_is_refused`: no title answer gives sentence 11; every title
    not wanted gives sentence 12; a track answer gives sentence 15.
  - `titles_the_answers_do_not_name_are_not_wanted`: `naming_every_title` on answers that name one of three titles
    gives three entries; on a gate's document it changes nothing.
  - `a_copy_hold_shows_hash_errors`.
  - `a_gate_document_has_no_new_key`: a golden of a gate's document is byte for byte what it was.
  - A golden of the rendered sheet of a copy hold with made-up values.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_doc`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `core: the review document of a hold after the copy`.

### Task 5: The tool drivers copy a disc and read from a copy

**Files:**
- Modify: `crates/tools/src/makemkv.rs`, `crates/tools/src/lib.rs` (re-exports), every caller of `scan`, `rip`,
  `scan_args` and `rip_args` in `crates/engine` and `crates/dev` (the new argument only)
- Test: `crates/tools/src/makemkv.rs` unit tests, `crates/fake-tools/tests/makemkv_driver.rs`

**Interfaces:**
- Consumes: `Call::Backup`, `RunSummary::copy_complete` (Task 2).
- Produces:
  - `pub enum Source<'a> { Disc(u32), Copy(&'a Path) }`: written as `disc:<n>` or `file:<folder>`.
  - `pub fn scan_args(flags: &MakemkvFlags, source: Source<'_>) -> Vec<String>` and
    `pub fn rip_args(flags: &MakemkvFlags, source: Source<'_>, title: u32, dir: &Path) -> Vec<String>`; `scan` and
    `rip` take `source: Source<'_>` where they took `drive: u32`. Everything else about them stays.
  - `pub fn backup_args(flags: &MakemkvFlags, drive: u32, dir: &Path) -> Vec<String>`: `-r --messages=-stdout
    --progress=-same`, `--debug` when the flags say so, `--cache=<cache_mb>`, then `backup --decrypt disc:<drive>
    <dir>`. No `--minlength` and no `--profile`, as EXP-03 ran it.
  - `pub enum CopyOutcome { Copied { hash_errors: bool }, Licence { message: String }, Failed { failure: Failure,
    message: String } }` and `pub struct CopyRun { pub outcome: CopyOutcome, pub run: RunResult, pub summary:
    RunSummary }`.
  - `pub fn copy(ctx: &ToolCtx, program: &Path, flags: &MakemkvFlags, drive: u32, dir: &Path, out: &Path, watch:
    &RipWatch<'_>) -> io::Result<CopyRun>`: runs through `run_makemkv` with `Call::Backup` and the rip's limits and
    watchdogs. `Ending::of(Call::Backup)` is a line that starts with `MSG:5069,`, `MSG:5070,` or `MSG:5079,`.
    `Copied` when `copy_complete()`. Otherwise `Failed`: a kill and a classed message are classed as a rip's are; a
    share lost on staging gives sentence 3; `MSG:5069` gives sentence 2, classed `MediaReadError` when the run read
    a read error and `Unknown` otherwise; no final message gives sentence 1.
  - `pub const COPY_SHARE_LOST: &str`.

- [ ] **Step 1: Write the failing tests.** Unit: `a_copy_folder_is_written_as_file_and_a_drive_as_disc`;
  `the_copy_command_has_no_minlength_and_no_profile`. Driver tests, with scenarios written inline as the file's
  other tests do, needles `"backup"`, `"file:"` and `"disc:0"` (never `"mkv"` alone, which matches a path that
  holds `lazymkv`):
  - `a_copy_that_ends_with_5070_is_copied`, `a_copy_that_ends_with_5079_is_copied_with_hash_errors`.
  - `a_copy_that_ends_with_5069_after_read_errors_is_a_read_error`, and without read errors is `Unknown` with
    sentence 2.
  - `a_copy_that_exits_with_no_final_message_fails_with_its_exit_code`: sentence 1.
  - `a_silent_copy_is_killed_and_fails_as_a_read_error`: `hang_after_line`, a short `Limits`.
  - `a_copy_ends_when_staging_stops_answering`: the watch's staging health turns bad; sentence 3.
  - `a_copy_is_scanned_through_file`: `scan` with `Source::Copy` passes `file:<folder>` and reads a scan that ends
    with 5011 and `TCOUNT`; one that ends without them fails with the scan's own sentence.
  - `a_title_is_extracted_through_file`: `rip` with `Source::Copy` passes `mkv file:<folder> <index> <dir>` and
    gives `Ripped`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-tools -p fake-tools --locked --offline makemkv`. Expected: FAIL to
  compile.
- [ ] **Step 3: Implement.** Callers pass `Source::Disc(drive)`.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-tools -p fake-tools -p lazymkv-engine -p lazymkv-dev --locked
  --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `tools: copy a disc whole, and scan and rip from a copy`.

### Task 6: Stand-in scenarios for a copy

**Files:**
- Create under `corpus/scenarios/`, each layered on `movie-direct-copy-plan` (two titles, `00800` and `00801`):
  `movie-direct-copy`, `movie-direct-copy-hash`, `movie-direct-copy-scan-crash`, `movie-direct-copy-reordered`,
  `movie-direct-copy-read-errors`, `movie-direct-copy-hang`, `movie-direct-copy-twin`, and `movie-direct-no-title`
  (on `movie-direct`)
- Modify: `crates/fake-tools/tests/common/mod.rs`, `crates/fake-tools/src/scenario.rs` (only the unit test that
  says `backup` matches nothing)
- Test: `crates/dev/tests/clone_values.rs` (unchanged, must pass), a new `crates/fake-tools/tests/copy_scenarios.rs`

**Interfaces:**
- Produces the scenarios. Every value is made up. No new scenario key is needed.
  - `movie-direct-copy`: a `backup` response whose output ends with `MSG:5070` and which creates
    `BDMV/index.bdmv` and one `BDMV/STREAM/<clip>.m2ts` per clip of the two titles; an `info` `file:` response
    listing the same two titles under the same numbers, ending with 5011 and `TCOUNT:2`, and with no `CINFO:32`
    line, as a real copy's scan has none; one `mkv` `file:` response per title that creates its `.mkv` in the
    `extract` folder, with the title lines F4 showed; `mkvmerge -J` answers for the extracted files. F4's lines, in
    order: one `MSG:3307`, "File <source file> was added as title #<n>", for each title of the copy's scan, with
    the copy's scan's names and numbers; `MSG:5011`; `MSG:5015`; progress lines; `MSG:5005`; `MSG:5036`.
  - `-copy-hash`: the copy ends with `MSG:5079`.
  - `-copy-scan-crash`: the copy's scan prints EXP-03's shape (no 5011, no `TCOUNT`) and exits with a made-up
    non-zero code.
  - `-copy-reordered`: the copy's scan lists the two titles under each other's numbers.
  - `-copy-twin` (T36-E9): the copy's scan lists title 0 under another playlist name, `00802.mpls`, with the same
    segment map and duration, and holds the line `MSG:3309` saying that `00800.mpls` is equal to `00802.mpls` and
    was skipped. Its `mkv` `file:` run for title 0 prints `MSG:3307` with `00802.mpls`.
  - `-copy-read-errors`: the copy prints `MSG:2003` lines and ends with `MSG:5069`.
  - `-copy-hang`: the copy stops printing after its tenth line.
  - `movie-direct-no-title`: the disc's scan ends with 5011 and `TCOUNT:0`.
- Produces, in `common`: `pub fn copy_only() -> Value` (the test settings with `direct_candidates_max` 0),
  `pub fn held_after_copy(h: &Harness, disc: &str) -> String` (inserts, runs to `NeedsReview`, asserts the hold is
  `Held::AfterCopy`, returns the job ID), and `pub fn approve_titles(c: &mut Client, id: &str, film: u32)` (the
  approval that gives title `film` the role of the film and names no other).

- [ ] **Step 1: Write the failing test** `every_copy_scenario_answers_its_three_runs` in `copy_scenarios.rs`: for
  each scenario above that has them, the stand-in `makemkvcon` run with the copy's, the copy scan's and one
  extraction's arguments exits as the scenario says and creates what it says.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline copy_scenarios`. Expected: FAIL.
- [ ] **Step 3: Write the scenarios and the helpers.**
- [ ] **Step 4: Run** `CARGO test -p fake-tools -p lazymkv-dev --locked --offline`. Expected: PASS, with
  `no_scenario_holds_a_clone_value` among them.
- [ ] **Step 5: Commit** `stand-ins: a copy, its scan and an extraction`.

### Task 7: The engine copies the disc

**Files:**
- Modify: `crates/engine/src/steps.rs` (the dispatch, `Step::plan`, `check_space`, new `copy_disc` and
  `empty_copy_directory`), `crates/engine/src/space.rs`, `crates/engine/src/restart.rs` (`held_promise`),
  `crates/engine/src/owner.rs` (`Worker::runs_makemkv`, `NO_EVENT_ACTIONS`)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_disc_phase.rs`

**Interfaces:**
- Consumes: `tools::makemkv::copy`, `scan` with `Source::Copy` (Task 5); `RunSummary::copy_complete`,
  `match_in_copy`, `copy_index` (Task 2); `plan::offering` (Task 3).
- Produces:
  - `Step::plan` returns `PlanDone { mode: plan.mode }`. `COPY_PLAN` is removed.
  - `check_space` in `Planned { mode: Copy }` asks staging alone for `staging_bytes_needed(plan, disc_size)` and
    promises it as `PromisedStep::Rip` (T36-R14). `held_promise(State::Copying)` is `Some(PromisedStep::Rip)`, and
    `released_steps` releases it when a transition leaves Copying.
  - `pub(crate) fn copy_dir(staging: &str, id: &str) -> PathBuf`: `<staging>/<id>/backup`.
  - `pub(crate) fn copy_is_complete(job_dir: &Path) -> bool`: the job folder's `backup.txt` read with the line
    reader as `Call::Backup` gives `copy_complete()` (T36-R11). False when the file is missing.
  - `EmptyCopyDirectory`: deletes `copy_dir` unless `copy_is_complete`; returns no event (added to
    `NO_EVENT_ACTIONS`).
  - `CopyDisc`, in this order: when `copy_is_complete` and `copy_dir` holds `BDMV`, skip the copy; else make
    `copy_dir`, run `copy` with the drive's index from the listing, the job's `RipWatch` and the debug log's rule of
    a rip, saving the output as `<job dir>/backup.txt`. Then scan the copy with the disc scan's flags, saving
    `<job dir>/copy-scan.txt`. Then match, giving `match_in_copy` the `equal_titles` of the disc's scan and of the
    copy's scan together (T36-E9): for a plan with no title, `offering` over every title of the disc's scan
    that `match_in_copy` finds; then `copy_index` for every title of the plan. The step posts, as one edit, the
    plan, a title record for every title the offer added, each `copy_index`, and `copy_hash_errors` in each offered
    title's `rip_reviews` when the copy had hash errors (T36-R13). It returns
    `CopyDone { scan_listed_titles: true, hash_errors }` when at least one offered title is matched. The other ends
    are Task 8's.
  - `Worker::runs_makemkv` is true for `CopyDisc` and `ExtractTitle` too.
  - `rebuild_promises` promises no remux for `RipVerified { after_copy: true }` and `Ejected { after_copy: true }`:
    no title is chosen yet (T36-R14).

- [ ] **Step 1: Write the failing tests.** Unit: `a_copy_plan_is_planned_as_a_copy`;
  `a_job_ejected_after_its_copy_promises_nothing_on_the_library`;
  `the_copy_asks_staging_for_the_disc_and_not_the_library` (a library with no room does not stop the copy; staging
  short of the disc's size plus 2 percent gives `SpaceShort`); `a_complete_copy_is_read_from_backup_txt` (5070 true;
  5069, a file cut before its last line, and no file false); `a_copying_job_holds_its_promise_across_a_restart`.
  Whole jobs (`engine_disc_phase.rs`):
  - `a_copy_plan_copies_the_disc_and_is_held_after_the_copy` (replaces
    `a_copy_plan_fails_plan_failed_naming_whole_disc_copy_mode_and_keeps_the_disc_in`): `movie-direct-copy` with
    `copy_only()` runs Planned, Copying, RipVerified, Ejected and stops in `NeedsReview` once Task 9 feeds the hold;
    until then the test waits for `Ejected { after_copy: true }`. `backup.txt` and `copy-scan.txt` are in the job
    folder, both titles have a `copy_index`, and `disc_done` was sent.
  - `a_title_the_copy_lists_under_its_equal_playlist_is_matched`: `movie-direct-copy-twin` with `copy_only()`: both
    titles have a `copy_index`, and the job is held as any copy job.
  - `the_copy_is_scanned_before_the_disc_is_ejected`: in `transitions.jsonl` the `CopyDone` line comes before the
    line with `Eject`, and the stand-in's log shows `info file:` before the eject.
  - `a_finished_copy_is_not_emptied_at_a_restart`: the engine is stopped while the copy's scan hangs (a variant
    response with `hang_after_line`), restarted with the scan answering; the stand-in's log holds one `backup` run,
    the copy folder's files are the first run's, and the job reaches `Ejected { after_copy: true }`.
  - `a_copy_cut_short_is_emptied_and_copied_again_at_a_restart`: stopped during the copy; after the restart the
    folder is emptied and the log holds two `backup` runs.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools --locked --offline`. Expected: PASS, except the
  four other tests of T36-R26, which Task 13 moves; they are marked `#[ignore = "moved by Task 13"]` here.
- [ ] **Step 5: Commit** `engine: a plan in copy mode copies the disc and scans the copy`.

### Task 8: Every other end of the copy

**Files:**
- Modify: `crates/engine/src/steps.rs` (`copy_disc`), `crates/engine/src/owner.rs` (`note_detail`),
  `crates/engine/src/ipc_server.rs` (`cancel_event`)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_disc_phase.rs`

**Interfaces:**
- Consumes: `plan::fallen_back` (Task 3), `CopyOutcome` (Task 5), `JobRecord.copy_read_failures` (Task 2).
- Produces, in `copy_disc`:
  - `CopyOutcome::Licence` is fed as a rip's licence message is.
  - `CopyOutcome::Failed` with `MediaReadError`: the step posts `copy_read_failures + 1`. On the first, or with
    nothing to fall back to, it returns `CopyFailed { failure, second: false }`. On a later one with a fallback, it
    deletes `copy_dir`, posts the fallen-back plan and title records, writes job.log sentence 7 and returns
    `CopyFailed { failure, second: true }` (T36-R15).
  - Any other `CopyOutcome::Failed` returns `CopyFailed { failure, second: false }`; a share lost on staging goes
    to AwaitingShare by the reducer's own outcome.
  - A copy's scan that fails, or that matches no offered title: with a fallback, the step posts it, writes job.log
    sentence 5 or 6 and returns `CopyDone { scan_listed_titles: false, hash_errors }`; the copy stays. With none it
    returns `CopyFailed { failure: Unknown, second: false }` with sentence 4 (Z28).
  - A title of the plan with no match gets job.log sentence 9 and keeps `copy_index` None.
  - A DVD (T36-R25, in the form the trial gave): no copy runs; the fallback with job.log sentence 8, or sentence
    4's failure when there is none.
- Produces: `note_detail(Note::DirectModeFallback)` is sentence 10. `cancel_event` gives
  `CopyFailed { failure, second: false }` for the tags `CopyDisc` and `EmptyCopyDirectory` and for any other tag in
  `State::Copying` (T36-R22).

- [ ] **Step 1: Write the failing tests.** Unit: `cancel_event_covers_copying_and_extracting` (its Copying half
  here; Task 10 adds the other); `the_fallback_note_says_why_is_in_the_log`. Whole jobs:
  - `a_copy_whose_scan_fails_rips_the_most_likely_titles_directly`: `-copy-scan-crash` with
    `direct_candidates_max` 1 and a title confidence below the threshold: the record's plan is Direct with one
    title, the note `direct_mode_fallback` is there, the copy folder is kept, the title is ripped from `disc:0`,
    and the job goes on as a Direct job.
  - `a_plan_with_no_candidate_fails_with_its_copy_kept`: `-copy-scan-crash` with `copy_only()`: `Failed` with class
    `Unknown` from Copying, sentence 4, no eject, the copy folder kept. A `retry` runs `[EmptyCopyDirectory,
    CopyDisc]`, the log holds one `backup` run and two `info file:` runs.
  - `a_copy_that_fails_on_read_errors_fails_and_a_second_time_falls_back`: `-copy-read-errors` with
    `direct_candidates_max` 1: the first failure is `MediaReadError` with the disc left in and
    `copy_read_failures` 1; the disc inserted again copies again, fails, the partial copy is gone, and the job is
    `Planned { Direct }` with the note.
  - `a_share_lost_during_the_copy_waits_and_copies_again`: staging stops answering during the copy; the job waits
    in AwaitingShare, the share comes back, the partial copy is emptied, the copy runs again and the job is held.
  - `a_silent_copy_is_killed_and_fails_as_a_read_error`: `-copy-hang` with short limits.
  - `a_cancelled_copy_fails_with_the_disc_left_in_and_copies_again_on_retry`.
  - `a_copy_with_hash_errors_is_kept_and_says_so`: `-copy-hash`: both titles' `rip_reviews` hold
    `copy_hash_errors`.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a copy that fails, falls back or cannot be scanned`.

### Task 9: The hold after the copy and its approval

**Files:**
- Modify: `crates/engine/src/owner.rs` (the feed of `HoldForReview`, `kept_on_refusal`, `approval`,
  `take_approval`, `review_answers`), `crates/engine/src/restart.rs` (`plan_restart`),
  `crates/engine/src/review_build.rs` (`read_evidence`), `crates/ctl/src/review_cmd/` (the wording)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_review.rs`,
  `crates/ctl/src/review_cmd/tests.rs`

**Interfaces:**
- Consumes: Task 4's document, `check` and `naming_every_title`; `copy_dir` (Task 7).
- Produces:
  - After a persisted transition into `Ejected { after_copy: true }` the owner feeds `HoldForReview { reasons }`
    (T36-R24). `plan_restart` lists such a job so the restart feeds it too. `kept_on_refusal` keeps
    `(Ejected { after_copy: true }, HoldForReview { .. })`.
  - `read_evidence` at a copy hold gives, per title, the path of the largest clip among the title's segments as
    `<copy_dir>\BDMV\STREAM\<clip>.m2ts`, sized from the job folder's `files.json`; no share is read. No path for a
    DVD or for a title whose clips `files.json` does not list.
  - `approval` and `take_approval` take a job held as `Held::AfterCopy` too. For it: a label is refused with
    sentence 15 before anything else; answers are required and checked by `check`; `kept_or_discarded` applies
    (T36-R20); the answers saved in `review.json` are `naming_every_title`'s; the event is `ReviewApproved` with
    those answers and no approved reason (T36-R10); it waits for the slot as a gate's approval does.
  - `crates/ctl`: at a copy hold the terminal prints sentence 19 after an approval and sentence 20 where a gate's
    job would say that filing now holds the job again; it does not offer "file it now"; the guided questions ask
    the identity and the titles only.

- [ ] **Step 1: Write the failing tests.** Unit: `a_job_ejected_after_its_copy_is_fed_the_hold`;
  `a_hold_that_could_not_be_persisted_is_fed_again`; `a_restart_holds_a_job_left_ejected_after_its_copy`;
  `the_path_to_play_is_the_largest_clip_of_the_titles_segments` (a title of three clips; none on a DVD). Whole
  jobs:
  - `a_copy_hold_is_reviewed_with_scan_data_and_a_file_to_play`: `held_after_copy`; the `review` reply is
    `HeldAs::AfterCopy` with both titles, their segments and a path under `backup\BDMV\STREAM`; `needs_review` was
    sent.
  - `an_approval_after_the_copy_without_a_wanted_title_is_refused`: an approval with no answers gets sentence 11;
    both titles not wanted gets sentence 12; a track answer and a label each get sentence 15; nothing was written
    and the job is still held.
  - `an_approval_after_the_copy_saves_every_title_and_starts_the_extraction`: `approve_titles` for one title;
    `review.json` names both, the other as not wanted; the transition is `ReviewApproved` to Extracting with
    `CheckSpace`. (Until Task 10 the test ends there.)
  - `a_job_held_after_its_copy_can_be_discarded`: the whole job folder on staging, the copy with it, is gone.
  ctl: the scripted guided run of a copy hold asks the titles and prints sentence 19; with the titles left
  unanswered it prints sentence 20 and sends nothing.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.** Remove the wait for `Ejected` that Task 7's first whole-job test used.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools -p lazymkv-ctl --locked --offline`. Expected:
  PASS.
- [ ] **Step 5: Commit** `engine: a job is held after its copy and its titles are answered`.

### Task 10: The extraction

**Files:**
- Modify: `crates/engine/src/steps.rs` (the dispatch, `check_space`, `extract_title`, `verify_rip`,
  `empty_title_directory`, `staged_file`, `staged_report`, `needs_step10`, `write_rip_summary`, Probe and the
  subtitle evidence step), `crates/engine/src/space.rs` (`staged_bytes`, `rebuild_promise`),
  `crates/engine/src/selftest.rs` (the caller of `staged_bytes`), `crates/engine/src/refile.rs` (`rip_state`),
  `crates/engine/src/review_build.rs`, `crates/engine/src/ipc_server.rs` (`cancel_event`),
  `crates/engine/src/restart.rs` (`held_promise`)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_file_phase.rs`

**Interfaces:**
- Consumes: `rip` with `Source::Copy` (Task 5), `file_phase::planned_again`, `copy_dir`, `copy_index`.
- Produces:
  - `pub(crate) fn staged_dir(staging: &str, id: &str, plan: &Plan, title: &TitleRecord) -> PathBuf` (T36-R18):
    `<staging>/<id>/extract/<key>` when `plan.mode` is Copy and the title has a `copy_index`, else
    `<staging>/<id>/rip/<key>`. `rip_dir`, `staged_file`, `staged_bytes`, `rip_state` and `read_evidence` use it.
    `staged_bytes` becomes `staged_bytes(staging: &str, id: &str, plan: &Plan, titles: &[TitleRecord])` and, for a
    plan in copy mode, sums the wanted titles only (T36-R29); its three callers pass the record's titles.
    `staged_report`, `verify_rip` and `needs_step10` read the title's log under the names of
    `core::reconcile::RIP_LOG_NAMES` (`rip.txt` and `extract.txt`, as `file_phase.rs` already does), where they
    read `rip.txt` alone today.
  - Every step of Extracting starts from T36-R28's plan: when the record's plan does not carry
    `plan::MADE_AGAIN` in its evidence, the step runs `planned_again`, posts the plan it gives and works from it.
  - `(CheckSpace, Extracting)`: staging alone is asked for `write_bytes_needed` of the sum of the wanted titles'
    sizes, promised as `PromisedStep::Rip` (T36-R14). `held_promise(State::Extracting)` is
    `Some(PromisedStep::Rip)`, and `rebuild_promise` gives a job in Extracting that same amount, not the disc's size.
  - Probe and the subtitle evidence step take the wanted titles only when the plan is in copy mode (T36-R29).
  - `ExtractTitle`: the first title of the plan, in order, that is not `NotWanted` and not verified. It runs `rip`
    with `Source::Copy(copy_dir)`, the title's `copy_index`, for the guard the source file the copy's scan lists
    under that number (read from `<job dir>/copy-scan.txt`, T36-E10), the folder
    `staged_dir`, the output `<job dir>/<key>/extract.txt`, the job's `RipWatch` with a `struggling` that does
    nothing, and the debug log's rule of a rip. `Ripped` posts `rip_index` and returns `TitleExtracted`.
    `IndexMismatch` (only when F4 kept the guard, T36-R17): scan the copy again to `copy-scan.txt`, match every
    title again, extract once more; a second mismatch is `ExtractFailed { Unknown }` with sentence 18. `Licence` is
    `ExtractFailed` with class `Licence`. `Failed` is `ExtractFailed` with its class, except that `MediaReadError`
    becomes `Unknown` (T36-R5).
  - `(VerifyFile, Extracting)`: the rip's verification against the disc's scan, with the extraction's folder and
    log, for the title `ExtractTitle` took (the first wanted title that is not verified, not the first title that
    is not done). Its failure event is `ExtractFailed`, never `TitleRipFailed`, which Extracting rejects. It keeps
    `copy_hash_errors` in the title's `rip_reviews` when the title had it (T36-R13). `last` is true when no wanted
    title is left unverified.
  - `EmptyTitleDirectory` in Extracting empties `staged_dir` of the title `ExtractTitle` takes next.
  - `cancel_event` gives `ExtractFailed { failure }` for any tag in `State::Extracting` (T36-R22).

- [ ] **Step 1: Write the failing tests.** Unit: `a_title_of_a_copy_job_is_staged_under_extract_and_a_ripped_one_
  under_rip` (a job that fell back is under `rip`); `the_extraction_asks_staging_for_the_wanted_titles_only`;
  `cancel_event_covers_copying_and_extracting` (the Extracting half); `an_extraction_never_fails_as_a_read_error`;
  `a_file_that_cannot_be_verified_in_extracting_feeds_extract_failed`;
  `the_last_wanted_title_ends_the_extraction_with_unwanted_titles_after_it`;
  `an_extracting_job_promises_its_wanted_titles_after_a_restart`;
  `the_staged_size_of_a_copy_job_counts_the_wanted_titles_only`.
  Whole jobs, each from `held_after_copy` and `approve_titles`:
  - `the_chosen_title_is_extracted_verified_and_filed`: `extract/<key>/` holds the file, `rip/` does not exist,
    `extract.txt` is in the job folder, the other title was never extracted and never probed, and the job is
    `Filed`.
  - `a_restart_right_after_the_approval_extracts_only_the_chosen_title`: the engine is stopped once
    `ReviewApproved` is persisted and before the space check ends; after the restart the stand-in's log holds one
    `mkv file:` run, for the chosen title.
  - `the_extraction_takes_the_copy_scans_index_not_the_disc_scans`: `-copy-reordered`; the stand-in's log shows the
    `mkv file:` run with the other number, and the filed file is the chosen title's.
  - `a_title_matched_through_its_equal_playlist_is_extracted_without_a_mismatch`: `-copy-twin`; one `mkv file:`
    run, no second scan of the copy, and the job is `Filed`.
  - `two_titles_are_extracted_one_after_the_other`: the film and a named cut; two `mkv file:` runs, two files filed
    as editions.
  - `a_title_whose_extraction_does_not_verify_is_extracted_again`: the first `mkvmerge -J` answer disagrees; the
    folder is emptied and the title extracted a second time.
  - `a_cancelled_extraction_fails_and_extracts_again_on_retry`.
  - `staging_short_before_the_extraction_waits_for_space`: the job waits in AwaitingSpace and returns by itself
    when room is there.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `engine: the chosen titles are extracted from the copy and verified`.

### Task 11: One `makemkvcon`, restarts and waits

**Files:**
- Modify: `crates/engine/src/owner.rs` (`keeps_token`, `deliver`, `grant_next`), `crates/engine/src/restart.rs`
  (`plan_restart`, `holds_slot`), `crates/engine/src/selftest.rs` (`share_back`, `space_freed`)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_restart.rs`, `engine_file_phase.rs`

**Interfaces:**
- Produces (T36-R16, T36-R23):
  - `keeps_token(state, actions)` is true for `State::Extracting` too.
  - `deliver` treats an event whose new state is Extracting as one that needs the token: it takes it or queues the
    event as a `Waiting::Return`; with the token it feeds the event and never goes through `without_disc`.
  - `grant_next`: a head whose waiting event leads to Extracting is granted its place and then handed to `deliver`.
    It keeps the place while it waits for the token. A discard of the job meanwhile takes it out of both queues.
    When the event is at last delivered and is rejected, or its transition cannot be persisted, the job leaves the
    slot (`slots.leave`), job.log gets the line `grant_next` writes for an event that was not delivered, and
    `grant_next` runs, so no place is held with nothing left to free it.
  - `holds_slot` is true for Extracting and for a wait that returns to it. `plan_restart` gives the token to the
    oldest job in Extracting before any disc-phase job, which then queues as an arrival does.
  - `share_back` checks staging alone for a return to Copying or Extracting. `space_freed` runs Task 7's check for
    a return to `Planned { Copy }` and Task 10's for a return to Extracting.

- [ ] **Step 1: Write the failing tests.** Unit: `an_extracting_job_keeps_the_token_and_gives_it_up_when_it_waits`;
  `an_extracting_job_holds_the_slot_across_a_restart`; `a_restart_gives_the_token_to_the_extraction_first`. Whole
  jobs:
  - `a_disc_put_in_during_an_extraction_waits_for_it`: the extraction hangs; a second disc is inserted; no job is
    made for it and the stand-in's log shows no second `makemkvcon` start; the extraction is released; the second
    disc's job starts and both end.
  - `an_approval_during_another_discs_rip_extracts_after_it`: a second disc's rip hangs; the held job is approved;
    it has the slot and no extraction starts; the rip is released; the extraction runs.
  - `a_job_discarded_while_it_waits_for_the_token_leaves_both_queues`: the next job's file phase is granted.
  - `an_approval_that_cannot_be_persisted_once_the_token_is_free_gives_its_place_back`: the store refuses the
    write; the job is still held, and the next job's file phase is granted.
  - `a_restart_during_an_extraction_empties_the_title_and_extracts_it_again`.
  - `a_share_lost_during_an_extraction_waits_and_returns`: only staging is asked.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `engine: an extraction takes the disc phase's turn`.

### Task 12: Fix-after, discard and cleanup on a copy job

**Files:**
- Modify: `crates/engine/src/refile.rs`, `crates/engine/src/owner.rs` (`review_answers` for a filed job),
  `crates/core/src/review_doc.rs` (`check` on a filed copy job)
- Test: `crates/engine` unit tests, `crates/fake-tools/tests/engine_refile.rs`

**Interfaces:**
- Consumes: `staged_dir` (Task 10).
- Produces: on a filed job whose plan is in copy mode, `rip_state` asks only for the staged files of titles that
  have a role or are given one. `check` refuses a role for a title that has no staged file with sentence 14
  (T36-R21). A filed copy job's sheet lists a never-extracted title as not wanted, with no path. Cleanup, discard
  and the early deletion of pull request 5 delete the job's whole folder on staging, the copy with it; nothing
  changes there.

- [ ] **Step 1: Write the failing tests.**
  - `a_title_that_was_never_extracted_cannot_be_given_a_role_after_filing`: sentence 14, nothing written.
  - `a_filed_copy_jobs_track_answer_is_refiled_from_the_extracted_file`: a subtitle answer on the filed job remuxes
    from `extract/<key>/` and replaces the file.
  - `a_filed_copy_jobs_retention_deletes_the_copy_with_the_rest`: after `retention_days` the job's folder on
    staging is gone.
- [ ] **Step 2: Run** the new tests. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine -p fake-tools -p lazymkv-core --locked --offline`. Expected:
  PASS.
- [ ] **Step 5: Commit** `engine: fix-after on a job that was copied whole`.

### Task 13: Whole jobs, and the five tests

**Files:**
- Modify: `crates/fake-tools/tests/engine_disc_phase.rs`, `engine_restart.rs`, `engine_ipc.rs`,
  `engine_file_phase.rs`
- Create: `crates/fake-tools/tests/engine_copy.rs`

**Interfaces:**
- Consumes: everything above. Produces tests only. A fault it finds is fixed in the file that owns it, and the
  ledger says so.

- [ ] **Step 1: Write the whole-job tests** in `engine_copy.rs`:
  - `a_film_forced_into_copy_mode_is_copied_held_extracted_and_filed`: the pull request's ending and acceptance
    item 5 on stand-ins: `copy_only()`, copy, scan of the copy, eject, `disc_done`, the hold, the sheet, the
    approval, the extraction, the file phase, `Filed`, `filed` sent. The transitions' states are asserted in order.
  - `a_copy_job_with_two_english_subtitle_tracks_is_held_twice`: after the extraction the job is held at the gate
    with the tracks' reason, the second sheet shows the tracks, and its approval files it.
  - `a_copy_with_hash_errors_is_held_again_at_the_gate`: `-copy-hash`; the gate's reasons hold `copy_hash_errors`.
  - `a_job_that_fell_back_is_filed_from_its_rip`: `-copy-scan-crash`, `direct_candidates_max` 1; filed from
    `rip/<key>/`, the copy folder still on staging until the job's data goes.
  - `the_second_disc_rips_while_the_first_is_held_after_its_copy`: a held copy job keeps neither the token nor the
    slot.
- [ ] **Step 2: Move the five tests** (T36-R26), each keeping what it proves:
  - `a_copy_plan_fails_plan_failed_naming_whole_disc_copy_mode_and_keeps_the_disc_in`: replaced in Task 7.
  - `a_disc_left_in_after_a_copy_mode_failure_starts_nothing_at_a_restart` becomes
    `a_disc_left_in_after_a_copy_that_cannot_be_scanned_starts_nothing_at_a_restart`, on `-copy-scan-crash` with
    `copy_only()`.
  - `settings_set_does_not_turn_a_handled_disc_into_an_arrival_again`: the same swap of scenario; its assertions
    stay.
  - `a_retry_after_a_restart_plans_again_with_the_disc_left_in` and
    `a_retry_after_a_restart_plans_with_the_saved_answers`: on `movie-direct-no-title` with the default settings;
    the Plan fails with core's sentence for a scan with no title, and their assertions stay. If a scan with
    `TCOUNT:0` does not reach Plan, the implementer stops and reports; the controller rules.
  - The two assertions of `engine_file_phase.rs` that no copy ran in a Direct job stay as they are.
- [ ] **Step 3: Run** the whole run. Expected: 0 failed, no test ignored for Task 13. Record the counts.
- [ ] **Step 4: Commit** `tests: whole jobs in copy mode, and the five tests moved to it`.

### Task 14: The whole-branch review, the push and the draft (controller)

- [ ] **Step 1:** One whole-branch review by an opus subagent, given the diff as a file, the spec's 6.3, the
  design's part 10 and this plan's rulings and Review Focus. One wave of fixes, each a commit, each with a scoped
  re-review.
- [ ] **Step 2:** The whole run. Expected: 0 failed. `scripts/phase0/check-names.sh` on the branch's files exits 0.
- [ ] **Step 3:** Ask the owner for the word to push (prerequisite 5). On it: push, open a draft pull request
  whose body has no attribution line, bind it with the pull request tools, and read CI on the three systems. A
  failure there is fixed by a new commit.

### Task 15: Notes, the spec's amendments and the close (controller)

**Files:**
- Modify: `docs/phase3/whole-disc-copy.md`, `docs/superpowers/specs/2026-10-04-lazymkv-design.md`,
  `docs/superpowers/specs/2026-11-24-phase-3-design.md`, `docs/phase2/engine.md`, `docs/phase3/failures.md`

- [ ] **Step 1: Finish the notes** in the form of `docs/phase3/failures.md`: what was built; the trial; this plan's
  rulings as they stand; the T36-E rulings; the new sentences as built; known limits (T36-R21, T36-R27, the TV
  plan of T36-R20, a DVD by T36-R25); "For the owner to check"; "What pull request 7 takes from this one" (the
  acceptance job of 14.2 item 5 and what to watch in it).
- [ ] **Step 2: Amend the spec and the design**, each change one sentence with its ruling's label:
  - Spec 6.3 step 6: `MSG:5079` alone also ends a copy (T36-R6); the trial's facts replace "Verified in phase 0" where
    they add to it.
  - Spec 6.3 step 6a and step 8: each "Not yet verified" sentence is replaced by what the trial saw; a title the
    copy's scan does not match cannot be extracted (T36-R12); after a second read failure the partial copy is
    deleted (T36-R15).
  - Spec 6, first paragraph: an extraction from a copy takes the disc phase's turn while it runs (T36-R16).
  - Spec 7: before the copy only staging is checked (T36-R14).
  - The design's part 10: a paragraph "Settled by pull request 6" naming the notes and the rulings that changed
    its text (T36-R7 to R10, R15, R16, R21).
  - `docs/phase2/engine.md`: R-A7's table gains the two rows (T36-R22), and "The pull request that builds copy
    mode" is marked done with the pull request's number.
  - `docs/phase3/failures.md` and `docs/phase3/unsure-discs.md`: their lines for pull request 6 are marked done.
- [ ] **Step 3:** The name check, then commit `docs: phase 3 pull request 6's notes and the spec's amendments`, and
  push it to the open pull request.
- [ ] **Step 4:** Give the owner the report: what was built, the trial's result, the open points, and that marking
  the pull request ready and merging are theirs (prerequisite 6).

## Not in this plan

- Acceptance on real discs (design part 14.2), which is pull request 7. The trial is not an acceptance run: it uses
  phase 0's scripts, not the engine.
- Extracting another title from a kept copy after the job is filed (T36-R21).
- Episode roles and filing a TV disc (phase 4; T36-R20).
- A ranking of candidates beyond the plan's own order (T34-R2: "most likely first" is the plan's order).
- Any change to how MakeMKV is told to copy: no partial copy, no copy of single playlists.
- A replay that gives a fallen-back plan (T36-R27).
