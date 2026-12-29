# Phase 3, pull request 2: review

These are the notes of pull request 2 of phase 3, the draft pull request krcm0209/lazymkv#44, branch `phase-3-review`.
It was cut from `main` at `b3de095` (pull request 1, the design, merged as #34) and its head is `380eac4`. The design is
`docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"), and the plan is
`docs/superpowers/plans/2026-11-24-phase-3-pr2-review.md` ("the plan"). The notes are written for the owner and for
whoever builds pull requests 3 to 5. "Ruling" below means a decision with its reason and its cost if it is wrong. The
plan's own rulings are named T32-R1 to T32-R9, and the rulings made while the work ran are named T32-E1 to T32-E32. The
work was recorded in a build ledger in the git-ignored folder `.superpowers/sdd/2026-11-24-phase-3-pr2-review/`; these
notes carry everything of it that matters.

## What this pull request delivers

A job that the engine holds for its tracks or for a path collision can now be settled from the terminal. The owner reads
a sheet, answers a few short questions, and the job files with those answers. A job's data can be freed with a discard.
The owner's answers are kept in the job folder, used again if the engine restarts, and remembered for a second rip of
the same disc. A file that is already in the library is never replaced without the owner typing the word `replace`.

In short:

- the engine builds one review document per held job and `lazymkvctl review` prints it as a sheet;
- the owner's answers (track answers and collision answers) go to the engine as one request, are saved as `review.json`
  in the job folder, and reach the decision;
- a discard frees a held, failed or waiting job's rip, and keeps a replaced library file until its retention is over;
- a collision found when the file is about to be filed holds the job, and "keep both" or "replace" settles it;
- identity, season and title answers are not taken yet; they arrive with pull request 4.

### Task by task

Tasks 0 and 1 belong to pull request 1. Tasks 2 to 16 and the added tasks are this pull request's. The commits are
listed by short hash and subject, taken from `git log --oneline b3de095..380eac4` (the commits main brought in with the
merge are not listed).

- **Task 0, start.** The plan was committed, and a baseline whole run was made (3434 passed). Commit `fd94472` "docs:
  the plan for phase 3's pull requests 1 and 2 (design and review)", merged in pull request 1 (`b3de095`).
- **Task 1, the spec's amendments.** The design spec was amended in place for phase 3. Commits `3ffb95a` "docs: the spec
  amended for phase 3 (Y1 to Y5, Z1 to Z28)" and `af0eb7b` "docs: the spec's phase 3 amendments, corrected after
  review", merged in pull request 1 (`b3de095`).
- **Task 2, merging and strict reading of answers.** The owner's answers from two reviews of one job can be merged, and
  an answers object with a misspelt key is refused. Commit `041c3ee` "core: merge review answers and read them
  strictly".
- **Task 3, the reducer's two new kinds of row.** A waiting job can be discarded, and a file collision found while
  filing sends the job back to the gate. Commit `c90c394` "core: hold a collision found at filing, and let a waiting job
  be discarded".
- **Task 4, the review document.** `core` builds the document from a job's record: the points, the items the owner can
  answer, and how each answer is checked. Commit `90506d7` "core: the review document and its answers".
- **Task 5, subtitle lines and the sheet.** `core` picks up to three lines of text for each subtitle track and renders
  the sheet. Commits `224f502` "core: subtitle lines and the review sheet" and `db2d0a3` "core: keep each sentence's
  full stop on the review sheet".
- **Task 6, the new requests.** The `review` and `discard_preview` requests were added to the engine's protocol, which
  stays at version 1. Commit `8fcf88d` "core: the review and discard_preview requests".
- **Task 7, `review.json` and Decide with the answers.** The engine keeps the owner's answers in the job folder and the
  decision applies them. Commit `061d6bc` "engine: keep review answers in the job folder and decide with them".
- **Task 8, approval with answers.** `review_action` with `approve` takes track and collision answers, checks them
  against the document, saves them, and writes the owner's labels. Commit `d325a0d` "engine: approve a held job with
  track and collision answers".
- **Task 9, the review request.** The engine answers `review` with the job's document, filling in the subtitle lines and
  the colliding file on a worker thread, never on the owner thread. Commit `a9f83ca` "engine: answer review with the
  job's document".
- **Task 10, discard.** A held, failed or waiting job can be discarded; its data goes at the cleanup's next pass.
  Commits `99e727f` "engine: discard a held, failed or waiting job" and, after the review, `c1afca1` "engine: test the
  cleanup's root guard and the hold during a tuning copy".
- **Task 11, collisions at filing, and "replace".** A file at the final path that is not the job's holds the job.
  "Replace" moves the existing file into the job's `replaced` folder before filing. Commits `b118a2d` "engine: hold a
  collision found at filing, and replace on the owner's answer" and, after the review, `07d3f0c` "engine: a discard
  keeps a replaced library file until its retention".
- **Task 11b, added: the next free copy label.** "Keep both" takes the next free copy label instead of always copy 2.
  Commit `7bee282` "core, engine: keep both takes the next free copy label".
- **Task 11c, added: nothing at the path.** A collision point whose path holds nothing says so and asks only to try
  again. Commits `30a1963` "core, engine: a collision with nothing at the path asks only to try again" and, after the
  review, `696aad2` "core: the sheet keeps a path with a full stop in one piece".
- **Task 12, remember after filing.** After a reviewed job files, its answers are written to a remembered file, so a
  second rip of the disc starts with them. Commit `3037705` "engine: remember a reviewed job's answers when it files".
- **Task 13, `lazymkv-dev sheet`.** A developer command prints the sheet of a job folder. Commits `b46e8c5` "dev: print
  a job folder's review sheet" and, after the review, `ea7daa7` "dev: sheet names a missing scan, and its error paths
  are tested".
- **Task 14, `lazymkvctl review`.** The owner's command: the sheet, the questions, the one-line form. Commit `cd0e35b`
  "ctl: review a job from the terminal".
- **Task 15, `lazymkvctl discard`.** The owner's command to free a job's data. Commit `b3379b2` "ctl: discard a job".
- **Task 16, whole jobs.** Six whole-job tests on stand-in tools, from a held job to a filed one through `review`.
  Commit `79b754b` "tests: whole jobs through a review".
- **Task 16b, added: main merged in.** `main` had moved on, so it was merged into the branch (a merge, so no commit was
  re-dated) before the final review and before the push. Commit `8f25e01` "Merge main into phase-3-review".
- **The fix wave after the final whole-branch review.** Three reviewers read the branch by area; one fix pass settled
  their findings (items F0 to F10) and one scoped re-review confirmed them. Commit `380eac4` "Fixes after the
  whole-branch review". The fixes: the Windows test failure, a replaced library file that could be lost, the
  missing-scan error, a later "default" answer that was ignored, a job with no wanted audio that offered nothing to
  answer, a two-title test, the terminal saying "filing" when the job would be held again, the answers listed before the
  question, the discard question naming the job, `[Enter = n]` on the last question, and small things.
- **Task 17, the owner reads one real sheet.** Not done yet. See the section below.
- **Task 18, these notes.** This document, and two corrections to the design (part 11's exit-code sentence, and the
  example's last question line).

## How to use it

### `lazymkvctl review`

```
review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]
```

`review JOB` asks the engine for the job's document and prints the sheet. What happens next depends on how it is run.

- **At a terminal, with no `--answer` and no `--yes`** (guided): after the sheet it asks one short question for each
  item of each point it can answer. Each question lists the letters on offer and ends with what Enter does, for example
  `[Enter = r]`. A letter that is not on offer is refused with `That is not one of the choices.` and the question is
  asked again. Enter keeps the item as it stands. A collision item has no standing answer, so its Enter is `[Enter =
  leave unanswered]`. A point with no item (the rip point, a collision point with nothing at the path) and a point that
  cannot be answered yet (identity, titles) are shown and not asked.
- **After the last question** it prints `Your answers:` with one line for each answer that differs from how the item
  stands (or `Your answers change nothing: the job would file as it stands.`). For each collision left unanswered it
  prints `Not answered: the file at <path>. Filing now would hold the job again.` Then it asks `File it now?  y yes   n
  not yet   x discard the job     [Enter = n]`.
  - `y` sends the answers as one approval, prints the same answers as a one-line command under the heading `To give
    these answers again without the questions:`, and, when the engine accepts, prints `Accepted. The job is queued to
    file; watch it with: lazymkvctl watch`. It does not wait for the remux (T32-R6). With
    a collision left unanswered it prints `Accepted. The job will be held again until the file at <path> is answered.`
    instead.
  - `n`, `no` or Enter sends nothing and prints `Nothing was changed.` The job stays as it was. The end of the input
    does the same.
  - `x` asks the engine what a discard would delete and asks for the word `discard` (see `lazymkvctl discard` below).
- **Letters.** Audio: `k` keep, `p` keep and play by default, `c` commentary (dropped), `d` drop. Subtitles: `r`
  regular, `s` SDH, `f` forced, `c` commentary (dropped), `d` drop. Collision: `k` keep both, `r` replace the existing
  file. (Since the questions on what to keep, the word in brackets follows the user's answer: `commentary (kept)`
  where commentaries are kept; `docs/phase5/what-to-keep.md`.) After `r` on a collision the command asks the owner to
  type the word `replace`: `Replace moves the file now at <path> into this job's replaced folder (kept until its
  retention ends) and files this film there. Type replace to go on, or anything else to choose again:`. The terminal
  does not get the number of days, so the sentence does not give it. Any other text prints `Not replaced.` and the
  collision question is asked again.
- **A job with several titles** names the title before its questions: `Title <key> (files as <file name>):`.
- **A job that is not held** (already filed) gets its sheet and the line `This job is not held, so there is nothing to
  answer.`
- **Not at a terminal, with no answers:** the sheet is printed, then `To answer it, run lazymkvctl review <job> at a
  terminal, or give --answer ID=WORD and --yes. An ID is "sub 9" or "audio 2" for a track, and "collision" for a file
  already in the library.` The sheet itself prints no ids.
- **The one-line form:** `--answer ID=WORD` (as many times as needed) and `--yes` give the answers with no questions.
  `--answer` without `--yes` sends nothing: it prints `Nothing was sent. To send these answers, add --yes:` and the line
  that would send them. `--yes` alone approves the job as it stands. An id is `<title key> audio <stream>`, `<title key>
  sub <stream>` or `<title key> collision`; with one title the key may be left out (`sub 9`). The words are `keep`,
  `default`, `commentary`, `drop` for audio; `regular`, `sdh`, `forced`, `commentary`, `drop` for subtitles;
  `keep_both`, `replace` for a collision (T32-R3). Typing `replace` in the one-line form, with `--yes`, counts as the
  typed word. Answering one item twice, or using a short id on a job with several titles, is refused with exit 2 before
  anything is sent.
- **`--all`** lists every item of the job, not only the open points. **`--json`** prints the document itself and sends
  nothing; it does not go with `--answer` or `--yes`.
- **Identity, season and title answers** are refused by the engine with `this version does not take <key> answers yet`
  (T32-R1).
- **Exit codes:** 0 once the engine has accepted the answers, on "not yet", and when only the sheet was printed; 1 when
  the engine refused; 2 on an argument error; 4 when no engine answered or it closed the connection.

An example of a guided review. The names, the lines of text and the paths are made up. What the owner types is on its
own line after each question.

```
$ lazymkvctl review made-up-1
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Subtitles: two full English tracks that do not match each other.
   lazymkv cannot tell which one carries the film's dialogue.

   track 9   English  1,224 lines   "Made-up line alpha" / "Made-up line beta"
   track 10  English  1,410 lines   "Made-up line gamma" / "Made-up line delta"
   To watch first: S:\staging\made-up-1\rip\t00-00801\title.mkv

   As it stands: track 9 regular, track 10 regular.

Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv

track 9 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]
s
track 10 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]
c
Your answers:
  track 9: SDH
  track 10: commentary (dropped)
File it now?  y yes   n not yet   x discard the job     [Enter = n]
y
To give these answers again without the questions:
lazymkvctl review made-up-1 --answer "t00-00801 sub 9=sdh" --answer "t00-00801 sub 10=commentary" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

### `lazymkvctl discard`

```
discard JOB [--yes]
```

A discard frees a held, failed or waiting job's data. It is refused for a job with a step running (it names `cancel`,
which fails the job so that it can then be discarded), and for a job in any other state.

- At a terminal the command first asks the engine what a discard would delete, then asks: `Discard deletes job <job>'s
  rip: <n> files, <size>. The disc would have to be ripped again. Type discard to go on:` (`1 file` for one file). When
  the staging share does not answer, the middle reads `its size is unknown (<reason>)`. Only the word `discard` goes on.
  Any other line, or the end of the input, sends nothing and prints `Nothing was changed.` (exit 0).
- When the engine accepts, it prints `Discarded. Job <job>'s rip will be deleted (now, or when the staging share
  answers).` The job is `Discarded` at once; its files go at the cleanup's next pass, which may be later when the
  staging share is down. `<job>` is the id as the command was given it; review's `x` prints it too.
- A library file that a "replace" moved aside stays in the job's `replaced` folder until its retention is over.
- With `--yes` the command sends the discard without asking. Without a terminal and without `--yes` it exits 2 and says
  that the word `discard` needs a terminal.
- Exit codes: 0 when the engine accepted or the owner did not type the word; 1 when the engine refused; 2 on an argument
  error; 4 when no engine answered.

### For developers

- **`lazymkv-dev sheet <job folder> [--text DIR (one title's reading: a job with one title)] [--held] [--all]`** builds
  and prints the sheet of a job folder (T32-R8). It reads `state.json` and `scan.txt` and looks at no share. `--text
  DIR` holds one title's OCR reading (`sub-<n>.ocr.jsonl` files) and gives each subtitle track its lines. `--held` shows
  a filed job as it was when it was held. `--all` gives every title an audio and a subtitles point. Exit 0, or 2 for an
  argument error, an unreadable folder, or a job with nothing to review. It is not an owner command.
- **`lazymkv-dev decide ... [--overrides FILE]`** (and `plan`) replays a decision with the owner's answers (T32-R9).
  FILE is a job folder's `review.json`, and the flag reads its `overrides` key strictly. A file that cannot be read, or
  that the strict reader refuses, exits 2 and names the file. The relayed forms that `lazymkvctl` sends to the engine
  pass the job's `review.json` on their own.

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan states no cost for its own rulings, so
the cost given for T32-R1 to T32-R9 is the notes' own reading of them. The execution rulings are copied from the ledger.
Cross-references between rulings are marked where one amends another.

### The plan's rulings (T32-R1 to T32-R9)

- **T32-R1 (what pull request 2 answers).** Track answers and collision answers only. An `overrides` value that holds
  `identity`, `season` or `titles` is refused with `this version does not take <key> answers yet`. The sheet still shows
  the identity and titles points, marked not answerable. Why: those answers arrive with pull request 4. If wrong: an
  owner who sees a wrong identity cannot correct it from the terminal until pull request 4.
- **T32-R2 (which tracks are items), amended by T32-E25.** Every kept audio and subtitle track of a title is an item,
  and so is every dropped one whose reason the owner can overrule. Audio: `flagged`, `secondary`, `duplicate`,
  `described`, `remembered`, `reviewed`. Subtitles: `directors_comments`, `outside_dialogue_group`, `partial`,
  `extra_dialogue_track`, `extra_forced`, `closed_captions_unused`, `remembered`, `reviewed`. A track dropped as
  `derived`, `unwanted_language`, `other_language`, `derived_forced_only_empty`, `derived_forced_only_unused` or
  `no_events` is never an item. T32-E25 makes an audio track dropped as `unwanted_language` an item when its title
  carries `no_wanted_audio`. Task 16b also made a track dropped on the menu's word an item (T32-E20); the plan's list
  does not name that reason. Why: a track is only worth a question when the owner's answer can change it. If wrong: the
  sheet asks about too few or too many tracks, and the list is one table in `core`.
- **T32-R3 (item ids and answer words).** An item's id is `<title key> audio <stream>`, `<title key> sub <stream>` or
  `<title key> collision`. Words: audio `keep`, `default`, `commentary`, `drop`; subtitles `regular`, `sdh`, `forced`,
  `commentary`, `drop`; collision `keep_both`, `replace`. Letters on the sheet: `k`, `p`, `c`, `d`; `r`, `s`, `f`, `c`,
  `d`; `k`, `r`. `--answer` takes `<id>=<word>`, and the title key may be left out when the job has one title. Why: one
  name for each answer in the sheet, the one-line form and the engine. If wrong: the words are what the owner types and
  what `review.json` holds, so a change touches the tests, the notes and any saved answers.
- **T32-R4 (the rip point).** `verify_failed` and `read_errors` give a point with no item: filing accepts the rip as it
  is, and the other way is discard and `rip-again`. `original_language_missing` and `no_wanted_audio` head the audio
  point. Why: a damaged rip has no track the owner could choose between. If wrong: an owner who wants a third way (for
  example filing with a warning kept) has none until a later version.
- **T32-R5 (the three moments).** Subtitle lines are taken at 25%, 50% and 75% of the title's length: for each track the
  first event with text at or after that moment. A line is cut to 60 characters, control characters removed. Why: every
  track is read at the same three moments, so lines can be compared. If wrong: the lines may not tell two tracks apart,
  and the moments are one constant (see also T32-E7).
- **T32-R6 (`review` returns when the engine accepts), as it stands.** `lazymkvctl review` exits 0 once the engine has
  replied `ok` to the answers, and says how to watch the job; it does not wait for the remux. This narrows the design's
  part 11 sentence on exit codes, which this pull request corrected (task 18). Why: a remux can take a long time and the
  owner has `watch`. If wrong: an owner who reads "accepted" may miss that the remux later fails, and sees it only in
  `watch`.
- **T32-R7 (the size before a discard).** A new request, `discard_preview`, returns the bytes and file count of the
  job's staging folder, counted on a worker thread. When the share does not answer it returns the reason, and the
  question says the size is unknown. Why: a share is never read on the engine's owner thread. If wrong: the question
  shows "size unknown" in cases where the share would have answered.
- **T32-R8 (a developer command for sheets).** `lazymkv-dev sheet <job folder> [--text DIR] [--held] [--all]` builds and
  prints a sheet from a job folder. It serves the tests and the wording trial; it is not an owner command. Why: the
  sheet can then be tested and shown without an engine. If wrong: one developer command is removed.
- **T32-R9 (`--overrides FILE`).** FILE is a `review.json`; the flag reads its `overrides` key. Why: a replay can then
  use the file the engine wrote. If wrong: a replay needs the key taken out of the file by hand.

### Standing ruling

- **Commits (no label in the ledger).** An implementer never commits. The controller commits after each implementer
  reports, then builds the review package from the task's base to its head. The plan's Global Constraints and the
  owner's commit rules (signed, the noreply identity, no attribution line) outrank any tool's template. Why: the owner's
  commit rules. If wrong: it costs one controller step per task.

### The execution rulings (T32-E1 to T32-E32)

- **T32-E1 (the branch).** Pull request 2's tasks start on branch `phase-3-review`, cut from pull request 1's tip
  without waiting for its merge. After the owner merged pull request 1 the branch was rebased onto main, with author and
  committer dates preserved; the push and the merge are the owner's. Why: no code task depends on them. If wrong: one
  rebase, and a docs-only conflict if pull request 1 changed in review. It was carried out once, onto `b3de095`.
- **T32-E2 (the Mac's whole run).** While the machine is loaded, the whole run and the `fake-tools` tests are run with
  `CI=1` and `--no-fail-fast`. Why: the caps are the test harness's own knob for a slow machine, and CI itself runs with
  it. If wrong: nothing in coverage; a real hang would still fail at 40 seconds.
- **T32-E3 (the Mac's whole run, exact).** The command is `CI=1 cargo test --workspace --exclude lazymkv-ocr --locked
  --offline --no-fail-fast -- --skip real_mkvmerge`, plus `cargo test -p fake-tools --locked --offline --test layer2`
  without `CI`. Why: `CI=1` turns the Mac's two layer-2 skips (it has no `mkvmerge`) into failures by design. If wrong:
  nothing, because CI's three systems run layer 2 for real.
- **T32-E4 (`serde(default)` on `Overrides`).** It stands going into review. Why: the pipe and `review.json` send
  partial objects and the task's own test needs it; unknown keys are still refused by `overrides_from_value`. If wrong:
  a record with a missing key now reads as empty instead of failing, which could hide a truncated file.
- **T32-E5 (empty points).** With `all`, or on a filed job, a title's audio or subtitles point is shown only when it has
  an item; a point a reason raised is always shown, with `answerable` false when it has no item. Why: the brief says
  such a point "lists all its items", and an empty point with no reason tells the owner nothing. If wrong: a filed title
  with no English subtitle track shows no subtitles point, so the sheet has nowhere to show that it has none.
- **T32-E6 (the head line), refined by T32-E6a.** The head line counts answerable open points as needing an answer and
  says separately how many open points cannot be answered yet. Why: until pull request 4 an identity or titles point
  cannot be answered here, and the old line told the owner to answer it. If wrong: one more sentence shape to keep in
  step.
- **T32-E6a (the head line's counts, refines T32-E6).** The counts go by kind: Identity and Titles points with reasons
  "cannot be answered yet"; every other point with reasons "needs your answer", a rip point included, since filing or
  discarding settles it. Why: a rip point is not waiting for a later version. If wrong: nothing.
- **T32-E7 (three lines).** `sample_lines` fills up to three lines: after the three moments' picks, the remaining slots
  take the earliest unused events with text, and the lines come back in time order. Why: a track whose few events all
  fall before the first moment (a short forced track) otherwise shows no line although text exists. If wrong: a sparse
  track's lines are not at the same moments as its neighbours', which they cannot be.
- **T32-E8 (a restart in Verified).** A restart in Verified that finds a file of another size at the final path (the
  partial file gone or not) holds with `path_collision` instead of failing as Unknown. The test
  `a_restart_in_verified_with_another_size_at_the_final_path_fails_as_unknown` was renamed
  `..._holds_with_path_collision` and expects NeedsReview and FileCollided with the file untouched. Why: design 6.7
  makes a file at the final path that is not the job's a hold; the new row deletes the partial and the approval remuxes,
  so a missing partial changes nothing. A missing partial with nothing at the final path stays Unknown. If wrong: one
  test's expectation and one restart case that holds where it should fail.
- **T32-E9 (the next free copy label).** "Keep both" takes the next free copy label (design 6.7), not always copy 2.
  Before, a job whose copy-2 path was taken was a dead end (replace or discard only). It became added Task 11b, which
  also settled the reviewer's first minor finding on Task 11. Why: design 6.7. If wrong: one extra task and a new
  serde-default field in the library facts that replays must carry (see T32-E12 for what a replay does carry).
- **T32-E10 (the collision point with nothing at the path).** The review of Task 11 found a real gap and a plan
  omission: design 6.7's L7 line and part 13 put "the LIB-8 and L7 holds" in pull request 2, but no plan task owned the
  point's wording. It became added Task 11c, with a fresh implementer, because it lives in `core` and the engine,
  outside Task 11's files. The point says nothing is at the path, says a folder the share could not open clears by
  itself within minutes, and has no item: the approval is the "try again", as for the rip point (T32-R4). Why: design
  6.7 and part 13. If wrong: one extra dispatch.
- **T32-E11 (what a discard keeps).** For a Discarded job the cleanup deletes everything in the job's staging folder
  except a real, non-empty `replaced` folder, which goes only when now is later than the record's `updated_unix` plus
  `retention_days`. The discard preview does not count it. A Filed job is unchanged. Why: design 6.7 says the replaced
  file is "deleted only by age", and `updated_unix` is never earlier than the move. If wrong: a discarded job's replaced
  file is kept for `retention_days` longer than the owner expects, never shorter.
- **T32-E12 (replays and library facts).** Task 11b's assertion on `decide.json` was dropped: the test checks the
  record's decision path and the files on disk. Library facts are not added to `decide.json`, and `crates/dev` is not
  touched. Why: the brief was wrong, and adding facts to `decide.json` would change the R-B1 comparison and every
  collision job's `decide.json`. If wrong: a replay of a collision job with `lazymkv-dev decide` still decides with
  empty library facts, as before this task. See "Known limits".
- **T32-E13 (no label prefix on the nothing-at-the-path sentence).** The sentence carries no "Already in the library: "
  prefix. Why: the brief said both "exactly" and "under the point's usual heading", and the heading is that prefix; here
  the prefix would say the opposite of the sentence. If wrong: one point on the sheet reads without the label the other
  collision points have. The owner's reading of a real sheet is where wording is settled.
- **T32-E14 ("review.json holds answers").** It means any answer, a collision answer included (`!overrides.is_empty()`).
  `Remembered` has no collision field, so a remembered file never carries keep-both or replace to a later rip. Why:
  design 6.6 says "every approval ... that carries an answer". If wrong: a collision-only approval writes a remembered
  file that holds the identity and titles and no track override. Since the questions on what to keep, a bare approval
  of an asked question is an answer too, for a job that has the user's answers (KP3-R9, KP3-E11).
- **T32-E15 (the discard question), amended by T32-E28.** Task 14 builds `confirm_discard(job, preview, input, out) ->
  bool` in `review_cmd.rs` with Task 15's signature and question wording. The unknown-size question is `Discard deletes
  this job's rip: its size is unknown (<reason>). The disc would have to be ripped again. Type discard to go on:`. Why:
  Task 14's `x` needs it, and Task 15 only shares it; the plan gives only the question's middle. If wrong: one sentence
  of the discard question changes. T32-E28 changed the sentence (it names the job).
- **T32-E16 (`x` and another word).** `x` and then a word other than `discard` sends `discard_preview` and withholds
  `discard`; the brief said it sends neither. Why: the question shows the size, and the preview is read-only. If wrong:
  one read-only request more than the brief said.
- **T32-E17 (several titles).** When the document holds more than one title, the guided questions name the title before
  that title's questions (the question lines say only "track 9 is:"). Why: an answer given to the wrong title's track
  would drop the wrong track. If wrong: one extra line per title at the prompt.
- **T32-E18 (a document that is not of a held job).** Guided mode prints the sheet, says so in one sentence and asks
  nothing (exit 0). The one-line form is still sent and the engine's refusal is its answer. Why: asking every question
  and then being refused wastes the owner's answers. If wrong: pull request 3 (fix-after) changes this branch, so it
  removes one branch. Accepted as built with it: `replace` typed right after choosing `r` in guided mode, and `replace`
  in `--answer` plus `--yes` counting as typed in the one-line form; `x` only at "File it now?"; `--yes` alone approves
  unchanged; `--json` with `--answer` or `--yes` exits 2; `--answer` without `--yes` prints no sheet.
- **T32-E19 (the order of the final review).** The final whole-branch review runs over Tasks 0 to 16 before Tasks 17 and
  18, and Task 17's wording commit gets a scoped review of its own. Why: the code is complete, a known engine defect and
  the deferred minor findings wait for one fix wave, and the owner should read reviewed code. If wrong: one small extra
  review for the wording commit.
- **T32-E20 (main merged in, and the owner's answer against the menu's word).** Task 16b merges origin/main into the
  branch (a merge commit, not a rebase) before the final review and before any push. Where the owner's review answer and
  the menu's word speak about one audio track, the owner's answer wins: `keep` or `default` keeps a track the menu
  confirms as commentary or audio description. A track dropped on the menu's word is an item on the sheet, as flagged
  and described drops are (T32-R2's rule). Why: an answer the decision ignored could never be applied, and the owner's
  ruling for the menu was about automatic decisions. If wrong: a held job's keep answer would have to yield to the menu,
  a one-line order change in `decide`. The work found that `decide` needed no code change for the first half, because
  main's own rule MR-3 already applies the owner's overrides before the menu; two tests pin it. For the owner's list.
- **T32-E21 (how the final review ran).** Three reviewers in parallel, one per area (core; engine with the whole-job
  tests; the ctl and dev commands), each with its area's diff over main `3f1d73d`, the seams it shares with the other
  areas, and the deferred list to triage for its area; then one fix pass with the complete findings and one scoped
  re-review. Why: the branch is 7,898 added lines (638 KB of diff), more than one reviewer can hold. If wrong: a defect
  that only shows across two areas is missed; each reviewer was told to check its seams.
- **T32-E22 (the replaced file is put back).** After a "replace" moved the library file aside, a failed rename puts it
  back (never replacing). When it cannot be put back, or a foreign file appeared at the path, the failure or hold
  sentence ends with where the library file now is. A warning in the discard question about a kept `replaced` folder is
  not built now. Why: the put-back closes the loss; the warning needs a new field in the `discard_preview` reply. If
  wrong: a held job whose replaced file could not be put back loses that file at retention after a discard, with the
  sentence in `job.log` and on the sheet as the only notice. The warning is for the owner's list.
  Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E23 (a two-title job held at filing).** Parked for pull request 3, which builds the rule that a job's own filed
  file is not a collision (Z26). A job with several titles that is held at filing after its first title filed is held
  again on its own file after approval, and "replace" (the job's own file moved aside and filed again) is the way out.
  Why: it is real, but nothing is lost, and pull request 3 is next and owns the rule. If wrong: a TV disc that meets a
  folder that will not open mid-filing costs the owner a second answer and a second remux until pull request 3. For the
  owner's list. Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E24 (remembered answers and a scan that differs).** Parked for the owner. Remembered answers are matched by a
  stream's signature and its position among identical streams (spec 5, phase 2). A second rip of the same disc whose
  scan lacks one of two identical streams gives the remaining one the other's answer, with no hold. The proposed fix is
  to keep each remembered title's signature list and treat a different list as not covered. Why it is parked: this
  changes spec 5's matching, with replays to re-run, and the exposure is low (a reviewed disc ripped again whose scan
  differs). If wrong: one wrongly dropped or kept track on such a second rip.
  Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E25 (no wanted audio), amends T32-R2.** An audio track dropped as `unwanted_language` is an item when its title
  carries `no_wanted_audio`. Why: the design's table gives that reason the answer "each track: keep, ..."; the plan
  ruling contradicted it. If wrong: one more kind of item on a rare sheet.
- **T32-E26 (an unanswered collision is said).** Before `File it now?` the terminal prints `Not answered: the file at
  <path>. Filing now would hold the job again.` and the closing line then says the job will be held again; Enter at the
  collision question still leaves it unanswered. Why: the terminal must not say "filing" when the job goes back to held.
  If wrong: two sentences to reword at Task 17.
- **T32-E27 (the answers are listed).** Design 6.3's "shows what would be filed, with the changes" is built as a list of
  the answers that differ from how the item stands (`Your answers:`) before the question. The final path after the
  changes is not shown, because only the engine can work it out. Why: it is the feasible part of the design's sentence.
  If wrong: the owner wants the new path too, which needs a preview request (the design has Preview as a printed path
  until phase 5, Z4). For the owner's list. Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E28 (the discard question names the job), amends T32-E15.** The question reads `Discard deletes job <job>'s rip:
  ...` and says `1 file` for one. Why: design 6.8 says "naming the job". If wrong: wording.
- **T32-E29 (Enter at the last question).** `File it now?` shows `[Enter = n]`, and Enter means not yet (nothing is
  sent). Why: design part 2 says every prompt says what Enter does, and this is the safe side. If wrong: an owner who
  presses Enter through a sheet must run the command again to file.
- **T32-E30 (left or parked from the final review).** "Keep" stays offered on the item that stands as default; a
  "replace" answer on a copy-labelled path does nothing (K-M1, E-M5; for pull request 3); the approval event after an
  answered review carries empty overrides (E-M7); labels can be appended twice after a crash (E-M8); `discard_due` never
  turns false (E-M9); `discard` as a word at `File it now?` (C-M4); the `--yes` hint on a job that is not held (C-M8);
  line widths (C-M9); the document's closed serde enums (K-M5: `lazymkvctl` and the engine ship together, and the
  document format is bumped with a new kind); `render` cleaning lines again (K-M4); nested override entries reading
  unknown keys (K-M7); and the reviewers' wording points W1, W3 to W6, which go to Task 17. Why: each is harmless today
  or belongs to a later pull request. If wrong: each is a small local change. Each is described under "The owner's
  decisions (2026-12-01)". Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E31 (the cross-volume put-back).** Parked, and deferred to pull request 3, which reworks replace for fix-after.
  When a put-back crosses volumes, its copy lands at `<final path>.partial` in the library title folder; the checked
  copy's last rename would replace a file already there, a failed copy removes it, and a crash leaves a stray file no
  cleanup removes. Why: the owner's library file itself is never at risk (it stays in `replaced` until the
  never-replacing rename succeeds), a foreign `<name>.mkv.partial` in a film folder is not expected, and staging and the
  libraries are on one share in production. Landing in `<root>/.lazymkv-partial/` is the fix. If wrong: a foreign
  `.partial` file beside a film could be replaced or deleted during a cross-volume put-back.
  Decided by the owner on 2026-12-01: see "The owner's decisions".
- **T32-E32 (a wording point of the put-back).** When the copy back succeeded and the moved file could not be removed,
  the sentence still ends "is now at <moved>" though the file is in both places. Why: wording, nothing is lost. If
  wrong: the owner looks in `replaced` for a file that is also back in the library. Decided by the owner on 2026-12-01:
  see "The owner's decisions".

## The owner's decisions (2026-12-01)

On 2026-12-01 the owner answered every item that this section listed, as questions with options. Nothing here changed
what the code does except the five sentences of part (c), which are applied in this pull request. Each item says what
happens today, then gives the owner's decision and where it lands. The per-task review findings that the final review
judged fine to leave are not listed.

### (a) Behaviour

1. **A track the menu dropped is an item on the sheet (T32-E20).** Main's rule MR-3 already says the owner's answer wins
   over the menu's word. This pull request added that such a dropped track shows on the sheet as an item the owner can
   overrule.
   Decision: yes, as built.
2. **Remembered answers after a second review (Task 12 and Task 16b).** A new remembered file stores an audio track an
   earlier file marked as commentary as a drop, and leaves out the titles an earlier "assign titles" answer ignored.
   Decision: carry them over. In pull request 3.
3. **A remembered file of a newer format (Task 12).** `write_remembered` replaces an existing remembered file of another
   major format version, where the drives file's writer refuses. It matters only after a downgrade.
   Decision: refuse, as the drives file does. The job still files, the newer file is left alone, and `job.log` says
   why. In pull request 3.
4. **A second rip whose scan differs (T32-E24).** Today the remaining one of two identical streams takes the answer of
   the missing one, with no hold.
   Decision: hold such a job. Each remembered title keeps its list of streams, and a scan whose list differs is not
   covered by the remembered answers. This is its own small pull request, with phase 2's replays run again. It is
   built, and its notes are `docs/phase3/remembered-streams.md`.
5. **A warning in the discard question (T32-E22).** Today the question does not say that a `replaced` folder is kept.
   Decision: add the warning. In pull request 3.
6. **The final path after the changes (T32-E27).** Today the list of answers does not show the file's path after the
   changes.
   Decision: not now. The design keeps the preview for phase 5.
7. **"Keep" on the item that stands as default (Task 4, T32-E30).** Today `keep` is offered on it and changes nothing
   unless another track is made the default.
   Decision: leave it.
8. **Two questions the final review left unjudged.**
   - A dataset copy that finishes after a discard lands that job's dataset in `tuning_root`.
     Decision: remove it, as a copy that had not started is dropped. In pull request 3.
   - A disc stays in the drive when a waiting job of the disc phase is discarded (its token is released).
     Decision: leave it in the drive.
9. **Small parked findings (T32-E30).** Each is harmless today.
   Decision: leave them as built. They are:
   - The approval event after an answered review records empty overrides, though the decision applies `review.json`
     (E-M7).
   - Labels can be written twice if the engine crashes after writing them and before the approval is granted (E-M8).
   - A labels write that fails after `review.json` was written leaves the answers saved while the approval is refused;
     only an I/O failure on the job folder can cause it (Task 8).
   - `discard_due` never turns false, so every pass asks each discarded job's library shares, and the two `replaced` log
     lines repeat each pass until retention (E-M9).
   - The word `discard` is not taken at `File it now?`, only `x` (C-M4).
   - `--answer` without `--yes` on a job that is not held still says to add `--yes`, and the engine then refuses (C-M8).
   - A few lines in `crates/dev/src/cmd/plan.rs` and elsewhere run past 120 columns (C-M9).
   - The document's serde enums are closed, so an older `lazymkvctl` cannot read a new kind of item (K-M5); the format
     is bumped with each new kind.
   - `render` trusts that lines were cleaned by the caller (K-M4).
   - Nested override entries ignore unknown keys, though the strict read refuses them at the top level (K-M7).

### (b) Things left for pull request 3

1. **A job's own filed file (T32-E23, Z26).** Today a two-title job held at filing meets its own first file after the
   approval, and "replace" is the way out.
   Decision: pull request 3 builds its rule Z26, that a job's own filed file is not a collision.
2. **"Replace" on a copy-labelled path (K-M1, E-M5).** Today "replace" on that path does nothing; the job files at the
   next free copy.
   Decision: the sheet offers only "keep both" there. In pull request 3.
3. **A "replace" answer kept after a hold.** After a hold for a file that appeared after the move, `review.json` still
   holds `replace` for that path.
   Decision: ask again. The earlier answer is forgotten for that path, and the sheet shows the new file. In pull
   request 3.
4. **The cross-volume put-back (T32-E31).** Today the copy lands beside the library file.
   Decision: fixed in pull request 3. The copy lands in `<root>/.lazymkv-partial/`.

### (c) Wording

1. **The replace question.** Applied now, exactly as proposed, except that the sentence reads "kept until its retention
   ends" because the terminal does not get the number of days: `Replace moves the file now at <path> into this job's
   replaced folder (kept until its retention ends) and files this film there. Type replace to go on, or anything else
   to choose again:`
   Decision: the proposed sentence, applied now.
2. **The one-line form's heading.** Now `To give these answers again without the questions:`.
   Decision: the proposed sentence, applied now.
3. **The discard line.** Now `Discarded. Job <job>'s rip will be deleted (now, or when the staging share answers).`
   The job is the id as the command was given it.
   Decision: the proposed sentence, applied now.
4. **The accepted line.** Now `Accepted. The job is queued to file; watch it with: lazymkvctl watch`.
   Decision: the proposed sentence, applied now.
5. **The ids.** The sheet prints no ids, while `--answer` takes `sub 9` or `audio 1`.
   Decision: the sheet stays plain. The hint printed without a terminal gains an example id (applied now): `An ID is
   "sub 9" or "audio 2" for a track, and "collision" for a file already in the library.`
6. **Sheet sentences of Task 4.** "an SDH track" is an abbreviation; "failed its checks twice"; "TheDiscDB" is named
   twice; a `Flagged` reason gives "commentary or a description"; "Filing it accepts the rip" has no clear subject.
7. **Identity wording of Task 5.** "Identified by no database (0.00)" and "Identified by TMDb (0.50)" for an ambiguous
   identity read oddly.
8. **Notes written for logs.** The document's `note` evidence carries texts written by other modules for logs. The
   printed sheet does not show `note` or `verdict` evidence; only the JSON does.
9. **The menu's note and verdict.** The document carries main's `menu_dropped` note and the verdict line added here in
   nearly the same words. Only the JSON shows them.
10. **The put-back sentence (T32-E32).** After a successful copy back, the sentence still says "is now at <moved>".
11. **Control characters.** They are removed from a subtitle line, not turned into spaces, so "Hello" and "world" on two
    lines of one text can join (T32-R5).
12. **Sentences written in the fix wave and by implementers.** `<file>: this file could not be read`, `the answers make
    both <id> and <id> the default; a title has one default track`, `dropped: its language is not one you want`, the
    nothing-at-the-path sentence without its label (T32-E13), the `Not answered:` and `Your answers:` lines (T32-E26,
    T32-E27) and the unknown-size discard question (T32-E15, T32-E28) were chosen by their authors, not by the owner.
    Decision for items 6 to 12: left as built, to be taken up when a real sheet shows one to be unclear.

## What pull request 3 takes from these decisions

- Carry remembered answers over after a second review: a "commentary" stored as a drop, and not-wanted titles left out
  (a, item 2).
- Refuse a remembered file of a newer format, as the drives file does; the job still files and `job.log` says why (a,
  item 3).
- Warn in the discard question when a `replaced` folder is kept (a, item 5).
- Remove a dataset copy that finishes after a discard (a, item 8, first half).
- The rule that a job's own filed file is not a collision, Z26 (b, item 1).
- Offer only "keep both" on a copy-labelled path (b, item 2).
- Ask again after a hold for a file that appeared: forget the earlier "replace" for that path (b, item 3).
- Land the cross-volume put-back's copy in `<root>/.lazymkv-partial/` (b, item 4).

The second-rip rule (a, item 4) is its own small pull request, with phase 2's replays run again.

2026-12-02: these eight are built in pull request 3 (krcm0209/lazymkv#48); its notes are `docs/phase3/fix-after.md`.

## What is left for pull requests 3 to 5 that this one met

Pull request 3 (fix-after):

- What the owner decided on 2026-12-01 is in "What pull request 3 takes from these decisions" and is not repeated here.
- `lazymkvctl review` on a filed job: guided mode today prints the sheet and asks nothing for such a job (T32-E18), and
  pull request 3 changes that branch.

Pull request 4 (unsure discs):

- Identity, season and title answers, refused today (T32-R1). When they arrive, the document format is bumped with each
  new kind of item (K-M5), the two-title seam tested in this pull request (`track_id`, `answers_of`, `check`) is the one
  they touch, and the sentence "lazymkv cannot file episodes yet" changes with phase 4.
- The engine's Plan step passes no overrides while the relayed child plans with them. This is latent while T32-R1
  refuses identity and title answers.
- `Remembered` has no collision field (T32-E14). The matching of remembered streams (T32-E24) is decided above: it is
  its own small pull request.

Pull request 6 (whole-disc copy): `HeldAs::AfterCopy` is defined and not used until then. The design names three states.
Guided mode would still ask a job held that way, and the document builder refuses one.

Pull request 5 (failures). The ledger names no pull request for these; they concern share loss and stalls, which the
design's part 13 gives to pull request 5:

- On Windows, `ERROR_BAD_NETPATH` and `ERROR_BAD_NET_NAME` map to "not found", so a share that drops between the
  engine's reach check and its stat of the path reads as "nothing at the path" (it only gives a try-again prompt).
- The `Owner.reviews` list has no bound, so repeated `review` requests against a stalled share pile up blocked threads;
  the review worker is not joined at a stop.
- A discarded job is checked at every later pass and counts in "N job(s) skipped" while a share is down (T32-E30's
  `discard_due`).

2026-12-08: pull request 5 took these three in krcm0209/lazymkv#51; its notes are `docs/phase3/failures.md`. The
Windows mapping is kept, and a rip folder that reads as "not found" is asked again with `reach` before it is called
gone (T35-R15). At most 8 review workers run at a time and a ninth request is refused; the workers are still not joined
at a stop (T35-R28). A discarded job whose data is gone is handed to later passes with no root, so it asks no share and
counts in no "skipped" line (T35-R29, T35-E27).

Other documents:

- `docs/phase2/engine.md` S76 still quotes the retired refusal texts (`discard waits for phase 3's review commands` and
  `<action> waits for phase 3's review commands`). It was not edited here.
- The plan's Task 14 text still shows the earlier discard sentence; the code's (T32-E28) is the one that holds.

## Known limits

- **A replay of a collision job.** `lazymkv-dev decide --overrides FILE` does not look at the library, so a replay of a
  job with a collision answer does not reproduce its copy-labelled path (T32-E12). `decide.json` does not record the
  library facts, and the replay decides with empty library facts, as before.
- **`--text` of `lazymkv-dev sheet`.** It is for a job with one title. It reads one title's lines and gives them to
  every title of the job, so a job with several titles would show the first title's lines on the others.
- **Lines of text.** A sparse track's lines are not at the same moments as its neighbours' (T32-E7). A track with no
  event with text shows why it has no lines.
- **No English subtitle track on a filed title** shows no subtitles point on its sheet (T32-E5).
- **The reader of `review.json`.** A record with a missing key reads as empty instead of failing, which could hide a
  truncated file (T32-E4). The engine's reader refuses a `review.json` with no `reviews` key, while the developer tools'
  reader accepts it.
- **A later sheet and an earlier "commentary".** An audio track that an earlier "commentary" answer dropped shows as
  `drop` on a later sheet, because the reducer's reason does not say which kind of review dropped it.
- **A move across volumes.** Moving a library file aside across volumes relies on the free name found just before a
  replacing rename inside `replaced/`; it can never replace a file in the library. The cross-volume put-back leaves a
  `.partial` file beside the library file (T32-E31). Production keeps staging and the libraries on one share, so it does
  not take this path.
- **Tests that depend on the machine.** On a loaded Mac some timing tests of the engine fail and pass when run alone,
  for example `a_rip_result_that_cannot_be_persisted_fails_the_job_and_gives_the_token_back`,
  `a_staging_share_that_stops_answering_during_the_extraction_waits_as_awaiting_share` and
  `rerun::a_staged_folder_that_cannot_be_deleted_waits_with_a_write_error`; the `compare_job` tests and the `fake-tools`
  tests can need `CI=1` (T32-E2). The Mac has no `mkvmerge`, so the layer-2 tests skip there and CI runs them (T32-E3).
- **The Windows branches of two tests.** The junction branches of the link tests, and the `mklink /J` path of
  `discard_preview_counts_the_staging_folder`, run only in CI's Windows job. Two of them built the junction's path with
  a forward slash, which `mklink` reads as the start of a switch; CI's Windows job found both, one run after the other,
  because that job stops at the first test program that fails. The closed-folder assertions of
  `review_of_a_job_held_for_a_folder_that_would_not_open_says_nothing_is_there` are made on Unix only, because a Windows
  stand-in folder closed with a share-mode-0 handle still lets a stat of a child through (the product behaves the same
  on both).

## The owner's reading of one real sheet (Task 17)

On 2026-12-01 the owner read the sheet of a real job kept from phase 2's acceptance (`fama-05`, a film whose two full
English subtitle tracks do not match each other), and the questions the terminal asks after it. The sheet was printed
by `lazymkv-dev sheet <job folder> --held --text DIR` with the two tracks' OCR text, so each track showed its line
count and three of its lines. The text was copied for the reading with the owner's yes and deleted afterwards; nothing
of it is in the repository.

The one question was: what on this sheet is unclear or missing? The owner's answer: "Nothing unclear".

No sentence was changed after the reading. The wording points were put to the owner afterwards, and the answers are
under "The owner's decisions (2026-12-01)", part (c).

## Tests

The whole run, on the Mac, with `CI=1` while the machine is loaded (T32-E2, T32-E3):

```
CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
cargo test -p fake-tools --locked --offline --test layer2
```

`cargo` here is the Mac's own prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The numbers the ledger records:

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| Baseline, before Task 1 (Task 0) | 3434 | 0 | 5 |
| Task 6 | 3464 | 0 | 5 |
| Task 7 | 3470 | 0 | 5 |
| Task 8 | 3480 | 0 | 5 |
| Task 9 | 3490 | 0 | 5 |
| Task 10 | 3499 | 0 | 5 |
| Task 10, after the fix round | 3501 | 1 (under load, passes alone) | 5 |
| Task 11 | 3512 | 0 | 5 |
| Task 11b | 3522 | 0 | 5 |
| Task 11c | 3528 | 0 | 5 |
| Task 12 | 3534 | 0 | 5 |
| Task 13 | 3536 | 2 (one a pin fixed afterwards, one under load) | 5 |
| Task 14 | 3560 | 1 (under load, passes alone) | 5 |
| Task 15 | 3571 | 0 | 5 |
| Task 16 | 3577 | 0 | 5 |
| The merge of main (Task 16b) | 3682 | 1 (under load, passes alone) | 5 |
| The fix wave | 3703 | 0 | 5 |
| The last code commit (`5c3d855`, after two test-only fixes for Windows) | 3703 | 0 | 5 |
| Main merged in again (`3e22940`, with the MKVToolNix 104.0 pin) | 3705 | 0 | 5 |

The baseline counts the two layer-2 tests as the Mac's skips (3432 passed and 2 failed with `CI=1`; with them skipped
the count is 3434 and 0 failed). The numbers for Tasks 2 to 5 were recorded for the `core` crate alone and are left out.

CI's three systems, on the head with main merged in (`3e22940`):

| System | Passed | Failed | Ignored |
|---|---|---|---|
| Windows | 3833 | 0 | 13 |
| Linux | 3746 | 0 | 5 |
| macOS | 3707 | 0 | 5 |

Every other check of the pull request passes on that commit too (CodeQL, the FFmpeg build and its Windows smoke test,
the package dry run, the guards).

The macOS job could not reach its tests for a while. Homebrew moved MKVToolNix to 104.0 on about 2026-12-01, and the
workflow's install step accepted only the pinned 103.0 (P33), so the job stopped there on every branch. The owner chose
a new pin in its own pull request (#45, merged as `b228304`), and main was merged into this branch again as `3e22940`.
On the Mac the whole run on that merge gives 3705 passed, 0 failed, 5 ignored. The numbers CI gives did not change with
the merge, because CI tests a pull request merged with main, so main's tests were already counted.

The Windows job stops at the first test program that fails, so its three runs each showed one failure: the
closed-folder review test (fixed in the fix wave), then the junction path of
`discard_preview_counts_the_staging_folder` (`61421f9`), then the junction path of a cleanup test (`5c3d855`). On
`5c3d855` the job ran every test program, the link and junction tests among them, and passed.

