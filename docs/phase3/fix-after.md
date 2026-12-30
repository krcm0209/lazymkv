# Phase 3, pull request 3: fix-after

These are the notes of pull request 3 of phase 3, the draft pull request krcm0209/lazymkv#48, branch
`claude/phase-3-fix-after-3fe6a1`. It was cut at `033531d` (main `ad1e909`, the plan `a98707b` and the owner's answers
to its questions) and its code head is `de36f8f`. The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md`
("the design"), parts 6.6, 6.7, 6.8, 7, 11 and 13 item 3, and the plan is
`docs/superpowers/plans/2026-12-02-phase-3-pr3-fix-after.md` ("the plan"). The notes of pull request 2 are
`docs/phase3/review.md`. These notes are written for the owner and for whoever builds pull requests 4 and 5. "Ruling"
below means a decision with its reason and its cost if it is wrong. The plan's own rulings are named T33-R1 to T33-R17,
and the rulings made while the work ran are named T33-E1 to T33-E27. The work was recorded in a build ledger in the
git-ignored folder `.superpowers/sdd/2026-12-02-phase-3-pr3-fix-after/`; these notes carry everything of it that
matters.

## What this pull request delivers

A filed job can now be changed from the terminal while its rip is kept. `lazymkvctl review` on a filed job shows the
sheet, asks every track, and sends the changes. The engine checks that the rip is still there, waits for the file-phase
slot, and files the job again. The new file replaces the job's own library file only while that file still matches what
the job's record says it put there. Anything else at the path is left alone, and the job is held as for any collision.

With it come the eight decisions of 2026-12-01 that the owner gave to this pull request (the notes of pull request 2,
"What pull request 3 takes from these decisions"):

- a second review carries the earlier remembered answers over (a commentary, and the titles an earlier answer
  ignored);
- a remembered file of a newer format is never overwritten;
- the discard question says when a `replaced` folder is kept;
- the dataset copy of a discarded job whose copy was dropped is removed;
- a job's own filed file is no collision and no earlier copy (Z26);
- a collision on a copy-labelled path offers only "keep both";
- a "replace" answer is asked again after a hold for a file that appeared;
- the put-back across volumes lands its copy in the library root's `.lazymkv-partial` folder.

### Task by task

Task 0 (the start) and Task 15 (these notes) make no code commit. The commits are listed by short hash and subject, from
`git log --oneline 033531d..de36f8f`. Each task is exactly one commit (T33-E1).

- **Task 0, start.** The base was checked (`origin/main` had not moved from `ad1e909`), and a baseline whole run was
  made: 3724 passed, 0 failed, 5 ignored.
- **Task 1, remember carries the earlier answers over.** `decision::remember` takes the remembered file the job's plan
  applied. A dropped audio track that file marked as commentary is stored as commentary again, and a title it ignored
  is kept. (Since what-to-keep's pull request 2 the same holds for a subtitle.) Commit `8ac12e1` "core: remember
  carries an earlier file's commentary and ignored titles over".
- **Task 2, a newer remembered file is refused.** The store refuses to overwrite a remembered file of another major
  format, as the drives file does; the job still files and `job.log` says why. The engine hands `remember` the job's
  own copy of the remembered file. Commit `51b70da` "engine: a newer remembered file is refused, and remember reads the
  job's earlier copy".
- **Task 3, the copy label.** A decision records the copy label of its path (`FileDecision.copy`), and a collision item
  on such a path offers only "keep both". Commit `2d81f3a` "core: a decision records its copy label, and a
  copy-labelled collision offers only keep both".
- **Task 4, a replace answer is used once.** A hold for a collision found at filing forgets the job's earlier answer
  for that path, and a filed job forgets its `replace` answers; `keep_both` answers stay. Commit `f8da5c5` "engine: a
  replace answer is forgotten after a hold at its path and once the job files".
- **Task 5, the put-back's landing.** A put-back across volumes copies into
  `<library root>/.lazymkv-partial/<job id>-<key>.put-back.partial` and renames from there, never beside the library
  file. The cleanup and DeletePartialFile remove that landing. Commit `1562683` "engine: a put-back across volumes lands
  its copy in the partial folder".
- **Task 6, the discard question says what is kept.** `discard_preview` also counts a `replaced` folder the discard
  keeps, and the question names it. Commit `514e838` "engine, ctl: the discard question says which replaced library
  file is kept".
- **Task 7, a dropped copy's dataset.** The cleanup deletes `<tuning_root>/dataset/<job id>` of a discarded job whose
  tuning copy was dropped. Commit `871e85f` "engine: the cleanup removes the dataset of a copy a discard dropped".
- **Task 8, the record keeps the job's library file.** Each title's record gains `in_library`: the path, size and
  modification time of the file the job last put in the library. `lazymkv_platform::rename_replacing` is added. Commit
  `fda0599` "core, engine: a title's record keeps the file the job put in the library".
- **Task 9, Z26.** When Decide reads the library, the job's own file is no collision and no earlier copy for the
  edition names. Commit `1886d7a` "engine: a job's own filed file is no collision and no earlier copy (Z26)".
- **Task 10, File replaces the job's own file.** File puts the new file in place of the job's own file with one
  replacing rename, and deletes or keeps the job's earlier file when the title moves to another path. Commit `e09b3eb`
  "engine: File replaces a job's own file and deletes or keeps its earlier one".
- **Task 11, the sheet says when a job cannot be filed again.** The review document gains `cannot_refile`, and the
  sheet ends with that sentence. Commit `8a6ecda` "core: the sheet of a filed job says when it cannot be filed again".
- **Task 12, the engine takes `refinalise`.** The new module `refile.rs` checks the rip on a worker thread; the owner
  thread refuses or queues the re-filing, and the cleanup leaves a job being filed again out of its passes. Commit
  `7985a3d` "engine: refinalise files a filed job again while its rip is kept".
- **Task 13, `lazymkvctl review` on a filed job.** Every item is asked, and the answers go as `refinalise`. Commit
  `039201b` "ctl: review changes a filed job and files it again".
- **Task 14, whole jobs.** Whole jobs on the stand-in tools through a fix-after, restarts in the middle of one, a
  relayed decide, the terminal over the test pipe, and one layer-2 test with the real `mkvmerge`. Commit `d149b4f`
  "tests: whole jobs through a fix-after".
- **The fix wave after the final whole-branch review.** Three reviewers read the branch by area; one fixer settled
  their findings and one scoped re-review confirmed them. Commit `fa4517a` "engine, ctl: the fixes of the whole-branch
  review". The fixes: the answers of an accepted re-filing are saved only at its turn (T33-E19); a rip folder that
  cannot be read is not "gone" (T33-E22); a dangling link at the final path is a collision (T33-E23); a `replace`
  answer never moves a file the check could not read (T33-E24); an earlier file that is gone gives no note (T33-E20);
  two new tests (a held re-filing discarded, and the sheet's sentence when the staging share is down); and doc comments,
  a blank line and a line of 122 columns.
- **CI's layer-2 count.** The new layer-2 test makes six, and the workflow `.github/workflows/ffmpeg.yml` had pinned the
  count of its Windows layer-2 smoke job at five. Commit `32ed6d7` "ci: the layer 2 smoke job expects six tests"
  (T33-E26).
- **Task 14b, added: a filed job's sheet has no open point.** The fact-check of these notes found that the sheet of a
  filed job raised a point for every reason its record still carried, so a job that was held, approved and filed said
  `One point needs your answer.` Now a filed job's sheet raises no point from a reason. Commit `c7d3e7d` "core: the
  sheet of a filed job has no open point" (T33-E27). Its tests:
  `a_filed_job_that_was_approved_with_a_reason_has_no_open_point`,
  `a_filed_job_with_a_job_reason_shows_no_identity_point`, `a_held_job_with_the_same_reasons_is_unchanged` and
  `a_filed_job_whose_record_carries_a_collision_has_no_collision_item` in `crates/core/src/review_doc.rs`, and one
  assertion added to the whole job `a_filed_job_is_changed_and_its_file_replaced`.
- **Windows test fixes.** CI's first Windows run found three test faults: a path string the engine made was compared
  with one the test joined with `/` (twice in `engine_refile.rs`, once in the remembered-file test of
  `crates/engine/src/store.rs`). No product change. Commit `de36f8f` "tests: library paths are compared as paths, for
  Windows".

## How to use it

### `lazymkvctl review` on a filed job

```
review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]
```

The command is the one of pull request 2. When the engine's document says the job is filed, it works as follows
(T33-R13). A held job's review is unchanged.

- **At a terminal, with no `--answer` and no `--yes`** (guided): after the sheet it asks one question for every item,
  with the same letters as for a held job. A filed job has no open point, whatever reasons its record still carries
  from an earlier hold: each audio and subtitles point reads `nothing is open here, and each track can still be
  changed.`, points of the other kinds (identity, titles, collision, rip) are not shown, and the head line ends
  `Nothing is open.` A filed job's sheet has no collision item (T33-R1, T33-E27). The JSON document's `reasons` list
  still holds the record's reasons.
- **When no answer changes an item** (Enter at every question, or a letter for what the item already stands as), it
  prints `Your answers change nothing, so the job stays as it is filed.` and sends nothing (exit 0).
- **Otherwise** it prints `Your answers:` with one line for each change, then asks
  `File it again with these changes?  y yes   n not yet     [Enter = n]`. There is no `x`: a filed job is never
  discarded from here, and `x` gets `That is not one of the choices.`
  - `y` or `yes` sends the answers as one `review_action` with the action `refinalise`, prints the one-line form under
    `To give these answers again without the questions:`, and, when the engine accepts, prints
    `Accepted. The job is queued to file again; watch it with: lazymkvctl watch`. It does not wait for the remux.
  - `n`, `no` or Enter sends nothing and prints `Nothing was changed.` So does the end of the input at any question.
- **The one-line form:** `--answer ID=WORD ... --yes` sends `refinalise` with no questions. `--yes` alone, or answers
  that change nothing, print `Your answers change nothing, so the job stays as it is filed.` and send nothing.
  `--answer` without `--yes` sends nothing and prints the line that would send the answers, as for a held job.
- **Not at a terminal, with no answers:** the sheet, then `To change it, run lazymkvctl review <job> at a terminal, or
  give --answer ID=WORD and --yes. An ID is "sub 9" or "audio 2" for a track.`
- **A filed job that cannot be filed again:** the sheet ends with a blank line and one of the sentences below, and
  nothing is asked (exit 0). The one-line form is still sent, and the engine's refusal is its answer (T33-E17).
- **Identity, season and title answers** are refused by the engine, as for a held job:
  `this version does not take <key> answers yet` (T33-R1).
- **Exit codes**, as for a held job: 0 once the engine has accepted, on "not yet", when only the sheet was printed, and
  when the answers change nothing; 1 when the engine refused; 2 on an argument error; 4 when no engine answered or it
  closed the connection.

An example of a guided review of a filed job. The names, the lines of text and the paths are made up. What the owner
types is on its own line after each question; the first question is answered with Enter.

```
$ lazymkvctl review made-up-1
Filed on 15 Jan. Identified by TMDb (0.90). Nothing is open.

1. Audio: nothing is open here, and each track can still be changed.

   track 1  English  TrueHD Atmos 7.1
   To watch first: S:\staging\made-up-1\rip\t00-00801\title.mkv

   As it stands: track 1 default.

2. Subtitles: nothing is open here, and each track can still be changed.

   track 9   English  1,224 lines   "Made-up line alpha" / "Made-up line beta"
   track 10  English  1,410 lines   "Made-up line gamma" / "Made-up line delta"
   To watch first: S:\staging\made-up-1\rip\t00-00801\title.mkv

   As it stands: track 9 regular, track 10 regular.

Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv

track 1 is:  k keep   p keep, play by default   c commentary (dropped)   d drop     [Enter = p]

track 9 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]
s
track 10 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]
c
Your answers:
  track 9: SDH
  track 10: commentary (dropped)
File it again with these changes?  y yes   n not yet     [Enter = n]
y
To give these answers again without the questions:
lazymkvctl review made-up-1 --answer "t00-00801 sub 9=sdh" --answer "t00-00801 sub 10=commentary" --yes
Accepted. The job is queued to file again; watch it with: lazymkvctl watch
```

### What the engine checks before it accepts

`review_action` with the action `refinalise` is checked on the engine's owner thread first, in this order, and the
first that fails is the refusal (T33-R1 to T33-R3). Nothing is saved on a refusal, and the job stays `Filed` with its
file untouched.

1. The job is `Filed`: else `job <id> is <state>: only a filed job can be filed again`.
2. No re-filing of the job is being checked or waits for the slot: else `job <id> is already queued to file again`.
3. The job's retention has not ended, by the cleanup's own test (`refile::retention_ended`, which
   `cleanup::retention_due` also uses): else `job <id>'s rip was kept until <YYYY-MM-DD> and is deleted: to change the
   job, rip the disc again (rip-again)`. The day is the end of the retention in UTC (question 3).
4. The answers are read strictly. `identity`, `season` and `titles` are refused as for `approve`.
5. At least one answer or label is given: else `job <id>: no answer was given, so there is nothing to file again`
   (question 4).
6. Each answer fits the filed job's document, and the job's labels file can be read.

Then a worker thread checks the rip (`refile::rip_state`): it reaches the staging share and looks for exactly one ripped
`.mkv` in `<staging>/<job id>/rip/<key>/` for each title. The owner thread reads no share. (Since 2026-12-29 an extra's
rip is asked for only when the answers make it the movie, a version or an episode.) When the check answers:

- the staging share did not answer, or a title folder could not be read (T33-E22), or the check itself panicked
  (T33-E16): `the staging share did not answer (<why>), so the rip of job <id> could not be checked; nothing was
  changed`;
- a title folder is not there or holds no ripped file: `job <id>'s rip is not on the staging share (<folder> holds no
  ripped file): to change the job, rip the disc again (rip-again)`;
- the job is no longer `Filed`: refusal 1 again;
- the rip is kept: the reply is `ok`, and the job waits for the file-phase slot with `ReFinalise`.

An action other than `approve` and `refinalise` gets `"<action>" is not a review action (approve, refinalise)`.

### When the answers are saved (ruling T33-E19)

An accepted `refinalise` keeps its answers and labels in the engine's memory with the queued re-filing. They are
written only when the job's turn at the file-phase slot comes: the labels are appended to `review-labels.json`, the
review is recorded in `review.json` with the action `refinalise`, and `ReFinalise` is delivered right after. Decide then
runs with every answer in `review.json`, so a second fix-after keeps the first one's answers (Z5).

- A crash, a sign-out or restart of Windows, or a forced stop while a step runs, before the turn comes loses the queue
  and the answers. The job stays filed, its file is untouched, and nothing is saved that the filed file does not have.
  The owner types the change again. (Amended 2026-12-29: any other stop now saves the answers and keeps the filing again
  for the next start, `docs/phase5/stopping-and-coming-back.md`.)
- If the answers cannot be written at the turn, `job.log` gets `refinalise: <error>; the job stays as it is filed`, the
  slot goes to the next job, and the job stays filed. The owner was already told "Accepted".
- A job queued to file again is left out of cleanup passes, so its rip is not deleted under it (T33-R15).

A job filed before `in_library` existed gets it from its `filed` entry when `ReFinalise` is delivered (T33-R4). The job
is `Filed` again, `filed` is sent again, and `filed_unix` and the retention start again from the new filing (Z17).

### What happens to the library file

Each title's record keeps `in_library`, the file the job last put in the library. "The job's own file" is a file at
that path with that size and that modification time in whole seconds, read without following a link (T33-R4,
T33-E12).

- **The same path.** File checks that the file at the final path is the job's own, then puts the new partial file in
  its place with one replacing rename (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows). `job.log` says
  `<key>: <path> held the job's earlier file, which was replaced` (T33-R5).
- **A file that no longer matches.** Another size, the same size at another time, a folder, or a link at the path is
  not the job's own. Decide sees it as a collision, so the job is held with `path_collision` before any remux starts,
  and the sheet shows the file as a collision item with its size. If the file changes during the remux, File finds it
  and holds the job the same way. The file is never touched. "Keep both" then files under the next copy label.
- **A program that holds the file open** (a media server playing it): the replacing rename fails, the step fails with
  `<partial> could not replace <path>: <error>`, both files stay, and `retry` files the job.
- **Another path** (today, a job that leaves or gains a copy label): the new file is filed first. The job's earlier
  file is then deleted if it is still the job's own: `<key>: deleted the job's earlier file <old path>; the title is
  now filed as <new path>`. If it no longer matches, cannot be deleted, or its share does not answer, it is left,
  `job.log` says `<key>: the earlier file <old path> was left where it is: <why>`, and the record gets the note
  `old_file_kept` with that sentence (T33-R6, T33-E14). If it is no longer there, `job.log` says `<key>: the job's
  earlier file <old path> is no longer there; the title is now filed as <new path>` and no note is made (T33-E20). A
  folder the deletion leaves empty is left.
- **A copy label.** A job filed as `... 2.mkv` beside the owner's file is filed again at its own copy path, since its
  `keep_both` answer stays (T33-R7). If the owner's file at the plain path is gone by then, the job files at the plain
  path and its copy is deleted as an earlier file.
- **A re-filing that is held** (T33-R14) can be answered or discarded at the gate as any job. A discard deletes its
  rip and leaves its library file, and history shows the job as discarded.

### The sheet of a filed job that cannot be filed again

The engine's `review` fills `cannot_refile` for a filed job whose rip it cannot use (T33-R3, T33-E15). The sheet ends
with a blank line and one sentence:

- the retention has ended, whether or not a cleanup pass has deleted the rip yet: `This job's rip was kept until <day
  month> and is deleted, so the job cannot be filed again. To change it, rip the disc again (rip-again).`;
- a title has no ripped file: `This job's rip is no longer on the staging share, so the job cannot be filed again. To
  change it, rip the disc again (rip-again).`;
- the staging share does not answer, or a rip folder cannot be read: `The staging share does not answer (<why>), so the
  job cannot be filed again now.`

### The discard question

When a discard keeps a `replaced` folder, the question says so (T33-R10):

```
Discard deletes job made-up-1's rip: 3 files, 41.3 GB. It keeps 1 library file that replace moved aside (38.0 GB) in
this job's replaced folder until its retention ends. The disc would have to be ripped again. Type discard to go on:
```

The terminal prints it as one line; it is wrapped here. With two or more files it says `library files`. A `replaced`
folder that cannot be read makes the size unknown, and the question is the one for an unknown size (T33-E10).

## The owner's answers to the plan's four questions (2026-12-02, "As recommended")

1. A title that is no longer wanted: pull request 4 builds the deletion with the title answers.
2. Which dataset copies a discard removes: the cleanup removes the dataset of every discarded job whose copy is marked
   dropped, at any pass.
3. The day in the refusal: the refusal names the day the job's retention ended, which the record gives.
4. A fix-after with no answer: refused, naming that nothing was changed.

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan gives a cost for T33-R5 and T33-R7
only; the others are stated as it states them. The execution rulings are taken from the ledger. Where one ruling amends
or withdraws another, it is marked.

### The plan's rulings (T33-R1 to T33-R17)

- **T33-R1 (what fix-after answers).** Track answers only, as in pull request 2. `identity`, `season` and `titles` are
  still refused with `this version does not take <key> answers yet`. A filed job's sheet has no collision item.
- **T33-R2 (an answer is needed).** A `refinalise` with no answer and no label is refused (question 4).
- **T33-R3 (while the rip is there).** The engine accepts `refinalise` when the job is `Filed`, no re-filing of it is
  queued, its retention has not ended (the cleanup's test), and a worker thread finds one ripped file for each title on
  the staging share. A refusal names the day the retention ended, or the folder that holds no ripped file, or why the
  staging share did not answer. Nothing is saved on a refusal.
- **T33-R4 (the job's own files).** Each title's record gains `in_library`, written by File beside `filed`. VerifyFile
  replaces `filed` and leaves `in_library`. A record written before the key existed gets it from `filed` when
  `ReFinalise` is delivered. T33-E12 narrows "the job's own file": a link is never one.
- **T33-R5 (the same path).** File checks that the file at the final path is the job's own, then puts the partial file
  in its place with one replacing rename. If wrong: a file that takes the place of the job's own between the check and
  the rename, a few milliseconds, is replaced. The other way, moving the old file aside first, leaves the library
  without the film if the engine stops between the two moves.
- **T33-R6 (another path).** The new file is filed first. The job's old file is then deleted if it is still the job's
  own; a file that no longer matches, or that cannot be deleted, is left with the note `old_file_kept`. A folder the
  deletion leaves empty is left: spec 7 names only the file. Narrowed by T33-E20 (a file that is gone).
- **T33-R7 (a replace answer is used once).** Any hold for a collision found at filing forgets the job's earlier
  collision answer for that path, so the sheet asks again. Once a job files, its `replace` answers are forgotten.
  `keep_both` answers stay, so a job filed under a copy label is filed there again. A `replace` answer never applies to
  the job's own file. If wrong: after a hold for a folder that would not open, the owner types `replace` once more.
- **T33-R8 (the copy label).** `FileDecision` gains `copy`, written only when the path has a keep-both label. A
  collision item of such a path offers only `keep_both`.
- **T33-R9 (the put-back's landing).** A put-back across volumes lands its copy at
  `<library root>/.lazymkv-partial/<job id>-<key>.put-back.partial`. The cleanup deletes a discarded job's files in
  that folder whose names start with `<job id>-` and end with `.partial`, and DeletePartialFile removes the landing.
- **T33-R10 (the discard warning).** `discard_preview` also returns `kept_files` and `kept_bytes` for a `replaced`
  folder the discard keeps, and the question says what is kept.
- **T33-R11 (a dropped copy's dataset).** Question 2's answer. `recordings` and every other folder under `tuning_root`
  stay untouched, and so does the dataset of a discarded job whose copy had landed before the discard.
- **T33-R12 (what is carried over).** `remember` takes the remembered file the job's plan applied (the job folder's
  `remembered.json`). An audio track that file marked as commentary, dropped again and not answered in this job, is
  stored as commentary, but only where that file's track answers applied (the second-rip rule); since what-to-keep's
  pull request 2 the same holds for a subtitle (KP2-R9). A title that file
  ignored is kept as it was, unless the new file already holds that title. With an answer of the job's own for which
  titles to file, nothing is carried for titles. A job copy that cannot be read writes no remembered file and says so
  in `job.log`.
- **T33-R13 (the terminal on a filed job).** Every item of the sheet is asked. With no changed answer nothing is sent.
  The last question offers no discard. The plan lists the sentences.
- **T33-R14 (a re-filing that is held).** A re-filed job whose decision raises a new reason, or meets a file that no
  longer matches its record, is held at the gate as any job, and can be answered or discarded there. A discard deletes
  its rip and leaves its library file, and history then shows the job as discarded.
- **T33-R15 (a queued re-filing), amended by T33-E19.** A job queued to file again is left out of cleanup passes. A
  restart before the slot is granted loses the queue: the job stays filed and its file is untouched. The plan said the
  saved answers then apply with the next re-filing; since T33-E19 nothing is saved before the grant, so a restart loses
  the answers too. (Amended 2026-12-29: only after a crash, a sign-out or restart of Windows, or a forced
  stop while a step runs, see `docs/phase5/stopping-and-coming-back.md`.)
- **T33-R16 (two titles held at filing).** No stand-in job files two titles before pull request 4. Ruling T32-E23's case
  is pinned here by unit tests on the library read and by the one-title whole jobs, which run the same code. Its own
  whole-job test is written with pull request 4.
- **T33-R17 (wording).** No reading of a real sheet was planned. The new sentences were listed in the plan for the
  owner to check with it.

### Standing rulings of the build

- **T33-E1 (one commit per task).** An implementer never commits. The controller has each task's work reviewed as a
  staged tree and commits once the review is clean, so each task is exactly one commit and none is amended or
  re-dated. Why: the plan says one commit per task, and the owner's rules forbid re-dating. If wrong: a task's work
  sits uncommitted during its review; each staged tree's id was written in the ledger so it could be recovered.
- **T33-E2 (the branch).** The build stays on the session's branch `claude/phase-3-fix-after-3fe6a1`, not a new branch
  `phase-3-fix-after` as the plan says. Why: the session was started on this branch from the plan's commit, and the
  name on GitHub is chosen at the push. If wrong: nothing. It was pushed under the session's name.
- **T33-E5 (no second download).** The baseline run's build script of `lazymkv-ocr-models` downloaded its two pinned
  OCR model files from the project's pinned public URL, because the command given to the build did not set
  `LAZYMKV_OCRS_MODELS`. Nothing private was sent. Every later cargo command sets
  `LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models"`, the Mac's documented command, so no build downloads again.
  Why: the owner's rule is that a network fetch needs their yes. If wrong: one rebuild of that crate.
- **T33-E18 (the ledger is kept).** The plan's working folder is not deleted when the final review is clean, as the
  build's skill would do. Why: these notes carry every ruling from it, and they come after the push. If wrong: nothing.
- **T33-E25 (the notes' push).** The notes commit of Task 15 is pushed to the same draft under the owner's same word
  ("Yes, push it"). Why: pull request 2 did the same for its later pushes, and the plan's last stop is the owner
  marking the pull request ready. If wrong: one documents commit on the draft that the owner did not see first.

### The execution rulings (T33-E3 to T33-E24)

- **T33-E3 (no test of a repeated name).** Task 9 writes no test named `with_no_own_file_the_facts_are_as_before`.
  Every existing `library_facts` test passes an empty own list and keeps its assertions, which is what the plan's
  bullet describes. Why: a test of that name would repeat an existing one. If wrong: nothing; the behaviour is pinned.
- **T33-E4 (an earlier file that is gone), amended by T33-E20.** It first ruled that an earlier file that is gone gives
  `old_file_kept` with "it is no longer there", in place of "it no longer matches the job's record". T33-E20 replaced
  this: such a file gives a `job.log` line and no note.
- **T33-E6 (the newer-format refusal).** `write_remembered` does not call `refuse_foreign`; it runs its two parts
  (`read_existing`, then `check_bytes`) after making the folder. Why: the refusal's kind and text are the same, a read
  error names its path, and the existing blocked-folder test keeps its error. If wrong: three repeated lines.
- **T33-E7 (two sentences of Task 4).** The `job.log` line `forget: <error>` when the `replace` answers cannot be
  forgotten after a filing, and `<key>: <error>` as the failure's sentence when the held path's answer cannot be
  forgotten. Why: the plan gave none; they follow `remember: <error>` and the step's other sentences. If wrong:
  wording.
- **T33-E8 (the forced shutdown's deleter).** The deleter of a forced shutdown, which matches `<id>-*.mkv.partial`, is
  not widened to the put-back's landing. Why: T33-R9 names only the cleanup and DeletePartialFile, and that deleter then
  deletes less, never more. If wrong: a landing that a forced shutdown leaves in the middle of a cross-volume put-back
  stays in `.lazymkv-partial` until the job's next DeletePartialFile or its discard; if the job files, it stays.
  Production keeps staging and the libraries on one share and never copies across volumes.
- **T33-E9 (the checked copy's leftover).** DeletePartialFile also removes `<landing>.partial`, the checked copy's own
  partial. Why: it is the job's own file under T33-R9's rule. If wrong: nothing.
- **T33-E10 (an unreadable kept folder).** A kept `replaced` folder that cannot be read makes the whole
  `discard_preview` reply `unknown`, so the question is the unknown-size one and does not name the kept file. Before
  this pull request the folder was skipped unread and the rip's size was shown. Why: an honest "size unknown" is better
  than a count that leaves the kept file out, and the discard itself still keeps the folder. If wrong: on a folder that
  cannot be listed, the owner sees no size and no warning. The final review let it stand.
- **T33-E11 (a dataset that cannot be deleted).** The line `cleanup: <id>: its dataset copy could not be deleted:
  <error>`. The dataset is deleted after the staging folder and the partial files. Why: the plan gave only the success
  line. If wrong: wording.
- **T33-E12 (a link is never the job's own file), amends the plan's Task 8.** `is_own` reads the path with
  `fs::symlink_metadata`, so a link at a recorded path is never the job's own, in Decide and in File alike. The plan's
  text read it with `fs::metadata`, which follows a link. Why: Task 9's reviewer found that a link the owner put at the
  path, to a file of the recorded size and time, would have been replaced; the rule that the engine never overwrites a
  library file it did not create outranks the plan's wording, and a file the job renamed into place is never a link.
  If wrong: nothing known. A folder link above the file is still followed; a link at the film's own path is held with
  `path_collision`.
- **T33-E13, withdrawn.** It accepted as a known limit that a stop after `record_filed` and before the earlier file is
  settled would leave the film twice in the library. The final review showed this cannot happen: a step's record edits
  are saved only with the step's result, so such a stop restarts with the old `in_library` and settles the earlier
  file. Two real residues took its place: the first is removed by T33-E20, the second is under "Known limits".
- **T33-E14 (three choices in File).** The root asked with `reach` before the earlier file is settled is the configured
  movies or TV root that holds it, else the new path's root; the earlier file is also settled on the restart path where
  the partial file is gone; the `old_file_kept` note's detail is the whole `job.log` sentence. Why: the brief left them
  open, and the reviewer found each safe (the wrong root's answer can only give a `Kept` note, never a delete). If
  wrong: wording, or one note more.
- **T33-E15 (the sheet past the retention).** The sheet of a filed job whose retention has ended says it cannot be
  filed again, with the day, even when no cleanup pass has deleted the rip yet. Why: the plan took the sheet's state
  from the files alone, so the owner would have answered every question and then been refused with the day. The sheet
  and the refusal now agree. If wrong: the sheet says "is deleted" up to one cleanup pass before the files are gone,
  which the refusal already says.
- **T33-E16 (a panic in the rip check).** A panic of the rip check answers "the staging share did not answer" with
  `the check panicked: ...`. Why: the plan did not say, and a job left among the re-filings being checked would refuse
  every later `refinalise` as "already queued". If wrong: wording of a case that should never happen.
- **T33-E17 (the one-line form on a job that cannot be filed again).** With `cannot_refile` set, `--answer ... --yes`
  with a real change is still sent and the engine's refusal is its answer, while `--yes` alone or unchanged answers
  print `Your answers change nothing, so the job stays as it is filed.` and send nothing. Why: the brief's two rules
  overlap there, and T32-E18 says the engine answers the one-line form. If wrong: which sentence the owner reads.
- **T33-E19 (the answers are saved at the grant), amends T33-R15.** An accepted `refinalise` keeps its answers and
  labels in memory with the queued re-filing, and writes `review.json` and the labels only when the file-phase slot is
  granted, right before `ReFinalise` is fed. A restart before the grant loses the queue and the answers, so nothing is
  saved that the filed file does not have. Why: under T33-R15 the saved answers would apply with the next re-filing,
  but the sheet cannot show them and the owner cannot take them back, so a later change would silently carry an answer
  the owner may have dropped. The reviewer advised asking the owner first; the controller ruled because the change is
  small, can be undone, and removes a hidden effect. If wrong: after a restart during the wait for the slot the owner
  types the change again (under T33-R15 they also had to type at least one answer again), and if the save fails at the
  grant, the owner was already told "Accepted" and the job stays filed with a `job.log` line.
  (Amended 2026-12-29: a stop now saves them too and keeps the filing again, so only a crash, a sign-out or restart
  of Windows, or a forced stop while a step runs loses them: WR-R18, `docs/phase5/stopping-and-coming-back.md`.)
- **T33-E20 (an earlier file that is gone), amends T33-E4.** An earlier file that is gone when the title is filed at
  another path gives no `old_file_kept` note. File writes one `job.log` line, `<key>: the job's earlier file <old path>
  is no longer there; the title is now filed as <new path>`. Why: a file that is not there is not kept, and after a
  restart between the delete and FileDone the note would name a file the job itself deleted. If wrong: an owner who
  removed the old file by hand sees a log line and no note.
- **T33-E21 (a save that fails at the grant).** The `job.log` line `refinalise: <error>; the job stays as it is filed`.
  Why: the plan had no such case. If wrong: wording.
- **T33-E22 (a rip folder that cannot be read).** A title's rip folder that cannot be read or listed (any error but
  "not there") makes the rip check answer that the staging share did not answer, not that the rip is gone. Why: the
  plan's `rip_state` counted every listing error as gone, which told the owner to rip the disc again after a passing
  I/O error. If wrong: a folder that is broken for good reads as "cannot be filed again now" instead of "rip again".
- **T33-E23 (a dangling link at the final path).** `library_facts` reads the final path without following a link, so
  anything at the path that is not the job's own file, a dangling link included, is a collision in Decide. Why: before,
  a dangling link read as nothing there, and File then held the job at every approval with no answer that got it out
  (in `main` too). If wrong: nothing known.
- **T33-E24 (a file the check cannot read).** A stored `replace` answer moves a file aside only when the check says the
  file is not the job's own. When the check cannot read the file, nothing is moved and the step fails. Why: before, a
  read error counted as "not the job's own", and the job's own file could be moved into `replaced`. If wrong: one
  failed step and a retry. It has no test: no hook can make the check fail there, and it was checked by reasoning.
- **T33-E26 (the layer-2 count in CI).** `.github/workflows/ffmpeg.yml` now expects six layer-2 tests, in its comment
  and its two lines (commit `32ed6d7`, made by the controller). Why: the plan's Task 14 added a sixth layer-2 test and
  did not name the workflow's pin, so the Windows layer-2 smoke job failed on the count with all six tests green. If
  wrong: nothing; the job fails again if a test is added or lost.
- **T33-E27 (a filed job's sheet has no open point), added Task 14b.** The sheet of a filed job raises no point from
  the reasons its record still carries. Its audio and subtitles points say that nothing is open there, other points
  are not shown, and the head line ends `Nothing is open.` Why: design part 7 says a filed job's sheet has no open
  point, but `build` raised a point for every reason whatever the state, so a job that was held, approved and filed
  said `One point needs your answer.`; the plan missed it and no test asserted it. If wrong: a filed job's sheet no
  longer shows the reasons it was once held for (the JSON document's `reasons` list still does).

### Findings the final review parked, with a ruling

- **Labels before `review.json` at the grant.** A failed `review.json` write leaves the labels appended, and a repeated
  `refinalise` appends them again. Ruling: stands. Labels first is the right order (the reverse leaves unseen answers,
  which T33-E19 removes), and a doubled label entry is harmless: `retune` does not read the file in phase 3 (design
  6.6).
- **The answers saved and `ReFinalise` not persisted.** If the answers are written and the `ReFinalise` transition then
  cannot be persisted, the answers stay in `review.json` and the job stays `Filed`; the engine logs that `ReFinalise`
  was not delivered. Ruling: real, and left. It needs the job folder's store to fail between two writes, and the log
  line records it.
- **A rip folder that is a dangling link** reads as "the staging share did not answer" instead of "gone". Ruling: left;
  it fails safe and nothing is deleted.
- **A cleanup pass already running at the acceptance.** The re-reviewer noted that such a pass could delete the rip
  under a queued re-filing. Ruling: the outcome cannot happen. A pass deletes a filed job's rip only if the retention
  had ended at the pass's own earlier time, and then the retention has also ended at the request's later time, so the
  `refinalise` is refused with the day. This assumes the host clock does not go backwards.
- **Nits.** An uneven line break in `file`'s doc comment; `drop_queued_refiles` is defensive and no test shows it is
  needed; T33-E24 has no test.

## The decided items

The owner's decisions of 2026-12-01 that this pull request built, with the plan's row for `lazymkvctl review` on a
filed job (T32-E18). Where the final review found a row pinned by the named test together with sibling tests, the
siblings are listed.

| The owner's decision (the notes of pull request 2) | Task | The test that pins it |
|---|---|---|
| 1. Carry remembered answers over (a, 2) | 1, 2 | `a_commentary_an_earlier_file_marked_stays_commentary` |
| 2. Refuse a remembered file of a newer format (a, 3) | 2 | `a_newer_remembered_file_is_left_alone_and_the_job_files` |
| 3. Warn in the discard question (a, 5) | 6 | `the_discard_question_says_what_is_kept` |
| 4. Remove a dataset copy that ends after a discard (a, 8) | 7 | `a_copy_that_ends_after_a_discard_is_removed` |
| 5. A job's own filed file is no collision, Z26 (b, 1) | 8-10 | `the_jobs_own_file_at_the_final_path_is_no_collision` |
| 6. Only "keep both" on a copy-labelled path (b, 2) | 3 | `a_collision_on_a_copy_labelled_path_offers_only_keep_both` |
| 7. Ask again after a hold for a file that appeared (b, 3) | 4 | `a_file_that_appears_after_the_move_is_asked_again` |
| 8. The put-back's copy lands in `.lazymkv-partial` (b, 4) | 5 | `the_put_back_lands_in_the_partial_folder` |
| 9. `lazymkvctl review` on a filed job (T32-E18) | 11 to 13 | `guided_answers_on_a_filed_job_send_refinalise` |

Rows 1, 3 and 5 are pinned by the named test together with sibling tests:

- Row 1: `titles_an_earlier_answer_ignored_are_carried_over` (the ignored titles; `crates/core/src/decision.rs`) and
  `a_reviewed_jobs_new_remembered_file_keeps_an_ignored_title_of_the_earlier_one` (the whole job of Task 2).
- Row 3: `the_preview_counts_the_kept_replaced_folder_apart` (the engine's preview; `crates/engine/src/discard.rs`).
- Row 5: `a_partial_file_replaces_the_jobs_own_file` (File's replace; `crates/engine/src/file_phase.rs`) and
  `a_keep_both_job_is_filed_again_at_its_own_copy_path` (a whole job; `crates/fake-tools/tests/engine_refile.rs`).

Other rows have a second test too: row 2 `a_remembered_file_of_another_major_version_is_never_overwritten`, row 4
`a_dropped_copys_dataset_is_deleted_for_a_discarded_job`. The design's two endings of pull request 3 (part 13 item 3)
are `a_filed_job_is_changed_and_its_file_replaced` and `a_file_that_no_longer_matches_its_record_is_left_alone`, both
in `crates/fake-tools/tests/engine_refile.rs`. A collision at a copy-labelled path gets out by an approval:
`a_file_that_appears_at_the_copy_path_before_the_rename_holds_the_job`.

## For the owner to check

1. **Ruling T33-E19 amends T33-R15, which the owner approved with the plan.** The plan saved a fix-after's answers when
   the engine accepted it. Now they are saved only when the job's turn to file comes, so a restart in the wait loses
   them and the owner types the change again. The reviewer advised asking the owner first. (Since 2026-12-29 a stop
   keeps them, unless it is forced while a step runs; a crash, a sign-out and a restart of Windows still lose them.)
2. **One network download (T33-E5).** The first build fetched the project's two pinned OCR model files from its pinned
   public URL. Nothing private was sent, and no later build downloaded.
3. **Sentences chosen by the builders, not by the owner:**
   - `forget: <error>` in `job.log`, and `<key>: <error>` as a failure's sentence (T33-E7);
   - `cleanup: <id>: its dataset copy could not be deleted: <error>` (T33-E11);
   - `<key>: the job's earlier file <old path> is no longer there; the title is now filed as <new path>` (T33-E20);
   - `refinalise: <error>; the job stays as it is filed` (T33-E21);
   - `the check panicked: <text>` as the reason inside `the staging share did not answer (<why>), ...` (T33-E16);
   - `<folder>: <error>` as the reason inside that refusal and inside the sheet's `The staging share does not answer
     (<why>), ...` (T33-E22).
4. **The fifteen sentences of the plan**, which the owner approved with it: the five of the terminal (the last question,
   the accepted line, the no-change line, the hint without a terminal, the discard question with what is kept), the
   three of the sheet that cannot be filed again, and the engine's seven refusals. Each is quoted under "How to use
   it", and each is in the code character for character (the final review checked them).
5. **A filed job's sheet no longer shows the reasons it was once held for (T33-E27).** It shows no open point, only
   the tracks to change, and the head line ends `Nothing is open.` The reasons stay in the JSON document.
6. **The design and the notes of pull request 2 are amended.** The design's parts 6.7, 6.8, 7 and 11 are amended where
   this pull request settled or narrowed them, and `docs/phase3/review.md` gains one dated line that points here. Part
   6.8's sentence that nothing under `tuning_root` is deleted now has one exception, by the owner's decision of
   2026-12-01: the dataset copy of a discarded job whose copy the discard dropped.

## Known limits

- **No whole job files two titles (T33-R16).** T32-E23's case, a two-title job held at filing after its first title
  filed, is pinned by unit tests on the library read and by the one-title whole jobs. Its own whole-job test comes with
  pull request 4.
- **The sheet of a job queued to file again** is a normal sheet. The owner can answer every question, and the engine
  then answers `job <id> is already queued to file again`. If the retention ends while the job waits for the slot, that
  sheet can say that the rip was kept until a day and is deleted, though the rip is not deleted under a queued
  re-filing.
- **A `cancel` between the rename into the new path and the settling of the earlier file**, followed by a discard
  instead of a retry, leaves the old and the new file in the library.
- **Two or more ripped files in a title's folder** read as "holds no ripped file" (the engine's refusal that names the
  folder, and the sheet's sentence that the rip is no longer on the staging share), because the check wants exactly
  one `.mkv` (`crates/engine/src/refile.rs`).
- **Tested as a predicate only.** That a cleanup pass leaves a job being filed again out is tested on
  `left_out_of_cleanup` (`a_job_queued_to_file_again_is_left_out_of_a_pass`), not through a whole pass.
- **A replay of a collision job**, as in the notes of pull request 2 (T32-E12): `lazymkv-dev decide --overrides FILE`
  does not look at the library, so a replay of a job with a collision answer does not reproduce its copy-labelled path.
  `compare-job` on a re-filed job prints `no difference` (`a_refiled_jobs_relayed_decide_equals_its_decide_json`).
- **Code that runs only in CI.** The Mac has no `mkvmerge`, so the new layer-2 test
  `real_mkvmerge_writes_a_second_remux_that_replaces_the_first` (the real `mkvmerge` writes a second remux, and
  `rename_replacing` puts it in place of the first) is skipped there, and no code under `cfg(windows)` is compiled on
  the Mac. CI's first run, on `fa4517a`, ran that layer-2 test green on Windows, so the replacing rename
  (`MoveFileExW`) has run on a real file there. In that run the Windows test job stopped at `engine_refile`, so
  `engine_restart`, `engine_tuning` and the unit tests of the engine, platform, core and ctl crates had not yet run on
  Windows. CI's second run, on `de36f8f`, ran all of them green on Windows. The link tests of Tasks 9 and 10 and the
  fix wave are Unix-only, so the Windows reparse-point case is not tested.
- **A 40-second stall on Windows (open).** In CI's first run,
  `a_program_that_holds_the_file_open_fails_the_step_and_a_retry_files_it` timed out in its setup (`waited 40s for the
  job is held`), and the three other tests of its batch of four each took about 48 seconds where the first batch took
  8, so all four engines stood still for about 40 seconds at once. No cause was found, and everything this branch
  added was ruled out by reading. It did not happen again in CI's second run (the eleven tests of `engine_refile` took
  22 seconds). To watch on the next Windows runs: a gap of 30 seconds or more with several tests ending together.
- **The parked findings** above: labels written before `review.json`, answers saved and `ReFinalise` not persisted, and
  a rip folder that is a dangling link.

The deferred minor findings of the task reviews that the final reviewers judged may stay:

- **Tests that could pin more.** No test that an earlier ignored title matching no scan title is carried, or of the
  order of two carried titles; the titles-answer test of Task 1 asserts a length, not equality; no test of a job copy
  of the remembered file that cannot be read; the ctl test of Task 3 pins a guard that already existed;
  `a_file_that_appears_after_the_move_is_asked_again` would also pass if the second approval were held at Decide; no
  "other job whose number begins with this one's" case for the landing's shapes; the loosened preview test of Task 6
  overlaps the new one, and no test pins the reply for a kept folder that cannot be read; `free_copy`'s own-file branch
  has no unit test (the keep-both whole job reaches it); a test of Task 11 depends on the key being last in the JSON;
  in the whole jobs of Task 14, a 50 ms pause in `refile_until` (it can only fail loudly), a remembered `drop` counted
  without its stream, a second round that writes the same bytes as the first, a search for FileCollided over all
  transitions, and one assertion without a message.
- **Edges judged harmless.** In `collided_noting` the forget runs before the record edit is posted, so a cancelled job
  loses its answer with no hold; DeletePartialFile and the put-back do not check that `.lazymkv-partial` is not a link,
  and the cleanup does not check `<tuning_root>/dataset`; `same_path` ignores letter case, so on a case-sensitive volume
  another file whose name differs only in case and whose size and second match would count as the job's own; off
  Windows, a half-done hard-link rename whose file matched the earlier record would be logged as a replace and leave
  the partial name; `confirm_discard` falls back to the earlier question when `kept_files` comes without `kept_bytes`
  (the engine always sends both); a filed job's review asks the staging share twice.
- **Wording.** The cannot-be-filed-again sentence is one unwrapped line at the end of the sheet; `--answer` without
  `--yes` on a filed job whose answers change nothing still says to add `--yes`, and that form then says the answers
  change nothing.
- **Code shape.** `track_answers` is called once per decision; `append_labels` keeps its own copy of the write that
  `record` shares; a doc comment compares that write to the state file's writer, unchecked; an import's place in
  `file_phase.rs`; the notes code of Task 10 uses `contains` and `sort_by_key` where other code uses `sorted_unique`;
  `steps.rs` and `owner.rs` keep growing.

## What pull requests 4 and 5 take from this one

Pull request 4 (unsure discs):

- **The not-wanted-title rule** (question 1, design part 7): a title that is no longer wanted has its filed file deleted
  under the same match rule. Only a title answer can make a title not wanted, and title answers arrive with pull
  request 4.
- **The two-title whole job** (T33-R16): a two-title job held at filing after its first title filed, met again on its
  own file, as T32-E23 described it.
- **Another path by an answer.** The design's other-path case is a changed identity or edition, which needs pull
  request 4's answers. Today's whole jobs reach another path only through a copy label.

2026-12-06: pull request 4 took these three (the not-wanted-title rule, the two-title whole job, and another path by an
answer) in krcm0209/lazymkv#49; its notes are `docs/phase3/unsure-discs.md`.

Pull request 5 (failures):

- **Recording the day of an early deletion** (question 3). Deletion when space is short (design part 9.5) deletes a
  filed job's rip before its retention ends. The engine does not record that day, so such a job's refusal says that its
  rip is not on the staging share, without a day. Option (b) of question 3, the cleanup reporting each deletion and the
  record gaining the day, belongs there.

2026-12-08: pull request 5 built it (the record keeps the day, and the sheet and the refusal name it) in
krcm0209/lazymkv#51; its notes are `docs/phase3/failures.md`.

## Tests

The whole run on the Mac (T33-E5; T32-E2 and T32-E3 of pull request 2):

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The `--skip` filters out the three layer-2 tests that
need the real `mkvmerge`, the new one among them; without `CI` they print `skipped:`.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `033531d` (Task 0) | 3724 | 0 | 5 |
| Task 1 | 3730 | 0 | 5 |
| Task 2 | 3733 | 0 | 5 |
| Task 3 | 3736 | 0 | 5 |
| Task 4 | 3740 | 0 | 5 |
| Task 5 | 3743 | 0 | 5 |
| Task 6 | 3746 | 0 | 5 |
| Task 7 | 3752 | 0 | 5 |
| Task 8 | 3758 | 0 | 5 |
| Task 9, after its fix round | 3763 | 0 | 5 |
| Task 10 | 3771 | 0 | 5 |
| Task 11 | 3775 | 0 | 5 |
| Task 12, with T33-E15 | 3790 | 0 | 5 |
| Task 13 | 3799 | 0 | 5 |
| Task 14 (`d149b4f`) | 3813 | 0 | 5 |
| The fix wave, `fa4517a` | 3819 | 0 | 5 |
| Task 14b and the Windows test fixes, the head `de36f8f` | 3823 | 0 | 5 |

At `fa4517a` the run had 60 test binaries. Task 14b added four tests. In Task 2's run,
`a_panicking_step_fails_its_job_and_gives_the_token_back`
failed once under load and passed three times of three alone; it is counted as passed above. `Cargo.lock` did not
change: no new crate.

New test files:

- `crates/fake-tools/tests/engine_refile.rs`: eleven whole jobs through a fix-after (the same path, a file that no
  longer matches, the same size at another time, a held re-filing discarded, the two copy-label cases, an earlier file
  that changed, a second fix-after, a program that holds the file open, a file that changes during the remux, and
  answers that cannot be saved at the grant).
- `crates/engine/src/refile.rs`: the rip check and the end of the retention, with four unit tests.

New tests were also added to `engine_ipc.rs`, `engine_restart.rs`, `engine_file_phase.rs`, `engine_tuning.rs`,
`compare_job.rs`, `ctl_engine.rs` and `layer2.rs` under `crates/fake-tools/tests/`, and to the unit tests of the crates
touched.

CI's first run, on `fa4517a` (run 46967879095):

| System | Passed | Failed | Ignored | Result |
|---|---|---|---|---|
| ubuntu-24.04 | 3861 | 0 | 5 | green |
| macos-latest | 3822 | 0 | 5 | green |
| windows-latest | 388 (9 test programs ran, 8 of them in `engine_refile`) | 3 | 0 | failed in `engine_refile` |

The Windows test job stops at the first test program that fails, so the programs after `engine_refile` did not run.
Two of its three failures were the path comparisons fixed in `de36f8f`. The third,
`a_program_that_holds_the_file_open_fails_the_step_and_a_retry_files_it`, timed out in its setup; see the 40-second
stall under "Known limits". The job `ffmpeg / smoke (Windows, layer 2)` ran all six layer-2 tests green, the new
`real_mkvmerge_writes_a_second_remux_that_replaces_the_first` among them, and then failed only on its pinned count of
five, which `32ed6d7` corrects (T33-E26).

CI's second run, on the last code commit `de36f8f` (run 46975094749):

| System | Passed | Failed | Ignored | Result |
|---|---|---|---|---|
| ubuntu-24.04 | 3865 | 0 | 5 | green |
| macos-latest | not run | not run | not run | cancelled: no runner |
| windows-latest | 3948 | 0 | 13 | green |

The macOS job was cancelled after 15 minutes of waiting for a runner. No step of it ran and it has no log, so it is
no test result. macOS last ran green on `fa4517a`, and the Mac's own whole run at `de36f8f` is the last row of the
table of stages above. The push of these notes starts a new run on all three systems.

This is the first Windows run in which every test program of this branch ran: `engine_refile` (11 passed in 22
seconds, no stall), `engine_restart`, `engine_tuning` and the unit tests of the engine, platform, core and ctl crates.
Both layer-2 smoke jobs on Windows passed with six tests, and the package dry run passed.
