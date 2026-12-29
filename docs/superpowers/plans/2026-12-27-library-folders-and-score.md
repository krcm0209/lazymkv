# The Real Library, With a Score: Implementation Plan (PU-7)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A film or show that already has a folder in the library under another name is filed into that folder, after
one question at most; and `lazymkvctl score` says how many discs were filed without a question, why the others asked,
and how many were corrected later.

**Architecture:** Two parts that share no code. (1) `core` gains a pure rule that says which folder names look like
the work, and the namer can build a path inside an existing folder. The engine's Decide lists the library root for a
work with no folder yet, writes what it found to the job's `folder.json`, which a replay reads, and raises one new
review reason. The answer is a job-level answer like the identity's; the folder is remembered per work in
`folders.json`. (2) The score is counted when it is asked for, from each job's `transitions.jsonl`. No job record,
state or event changes for it.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `unicode-normalization`, both already used), the stand-in
tools of `crates/fake-tools`, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the design"), sections 5, 7, 8.8, 8.9, 10, 11, 14
and PU-7 in 16.1. Beside it: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (Y4-2, Z4-16, Z4-19, Z4-21, part
18) and `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md` part 6.4 (LIB-7).

This is the first piece of phase 5a. Moving the owner's lazymkv to the real Movies and Shows folders is not in it.

## Global Constraints

- `CARGO` below is `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
  PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. On the Mac only the
  crate a task changes is built (`-p`, with a filter), never `--workspace`, always with these flags. The whole build
  uses one `target` folder, this worktree's own: subagents build in it too, it is never shared with another worktree,
  and it is deleted when the build ends or only waits for the owner. Whole test runs are CI's, on a draft pull request
  the owner is asked for by name.
- The Mac has no clippy and no rustfmt. Lines are at most 120 columns.
- No new crate: `Cargo.lock` does not change.
- Nothing is pushed, no pull request is opened, and nothing touches the mini PC or the share (listing the real
  library's folders included) without the owner's word.
- Commits are made as the owner, signed through the global git config, with no agent attribution line of any kind,
  never with `--no-gpg-sign` or `--no-verify`. `scripts/phase0/check-names.sh` exits 0 before every commit. The
  controller makes every commit; an implementer never commits.
- The repository is public: no title of the owner's discs or folders, no job ID, host, share, path or user name in any
  file. Every value in a test or a document is made up.
- The review document stays `lazymkv review document v3` and the protocol stays at `v` 1: a new key is optional, is
  left out when empty, and a document without it reads as before.
- A job folder, a `state.json`, a remembered file and a `review.json` written before this pull request still load.
- `core` stays pure: it gets names, never a path to read.
- A path in a test is joined part by part, never as one string with `/` in it.
- No whole test run while an implementer edits the tree. No Mermaid diagrams.

## Questions for the owner

**Answered 2026-12-27:** "Yes, as recommended". So 2 to 8 stand as recommended, and the plan is built by subagents,
one per task, with a review after each. Question 1 the same day: "Don't go based off how mine are named right now,
target what Jellyfin recommends". So the folder part is built for the layout of Jellyfin's documentation (LF-R0), not
for one library. Phase 4b was not merged that day, so Tasks 7 and 8 were built first (question 8), and are on main as
33eaf2c3 (krcm0209/lazymkv#97).

**2026-12-28:** phase 4b's rules are on main (krcm0209/lazymkv#111 and krcm0209/lazymkv#119), so Tasks 1 to 6 are built
from main 871a29a1 on the branch `claude/library-folders`. The names below are corrected for it: see "Corrected for
main 871a29a1".

Each has a recommendation; "Yes, as recommended" takes 2 to 8. Question 1 needs your own words.

1. **How are your real folders named?** (LIB-7's question, waiting since phase 2.) Is every film's folder directly
   under Movies and every show's directly under Shows? Do the names hold an ID, as in `Title (Year) {tmdb-123}`, or
   only the title and year? One line from memory is enough; nobody lists the share. *The plan works for both kinds of
   name. If your films sit one level deeper (by letter or genre), the look finds nothing, and the plan changes before
   Task 1.*
2. **The rule that changes.** Today lazymkv never lists a library root. It would list the root each time it decides on
   a film or show that has no folder yet, and read the names of the folders in it: no file, no folder's inside, no
   size or date. Once the work has a folder, nothing is listed. *Recommended: yes.*
3. **A folder that carries the same TMDb, IMDb or TVDB ID** is used without asking, since the ID says it is the same
   work. *Recommended: yes. The other choice is to ask here too.*
4. **A folder that matches by title only holds the job, also when the disc would have filed by itself.** You answer
   once per film or show: discs of one new show that wait together are all settled by the first answer, and later ones
   are not asked. If the folder you picked is gone later, lazymkv asks again and makes no new one by itself.
   *Recommended: yes. The other choice, filing into a new folder and telling you afterwards, leaves two folders of one
   film for you to clean up.*
5. **What counts as the same title.** Capitals, punctuation, spaces, accents, a leading "The", "A" or "An", and "&"
   against "and" make no difference. The year may be one apart or missing. *Recommended: yes. It only decides whether
   you are asked, never where a file goes.*
6. **Inside a show's folder that you picked,** lazymkv also reads the names of the season folders, so a `Season 1`
   that is there is used and no `Season 01` is made beside it. This is one more listing, of that one folder.
   *Recommended: yes.*
7. **What the score counts.** (a) A disc that filed without a question and was corrected later, whatever you changed,
   stays in its row, with the correction beside it. (b) A disc that failed on the way, so that you had to send `retry`
   or put it in again, has a row of its own. (c) A disc ripped again is still one disc, marked "ripped again": once
   the rip is deleted, that is the only way to correct it. (d) A disc first ripped for the test library is left out,
   also when it is ripped again for the real one, since your earlier answers make it look easy. *Recommended: all
   four.*
8. **When it is built.** Phase 4b changes the same places (Decide, the review reasons, the sheet). *Recommended: build
   this after phase 4b is merged. The score (Tasks 7 and 8) touches none of them and can be built first.*

The words are those of "New sentences". The owner reads them on a stand-in's sheet before the pull request is marked
ready; a correction is its own commit.

## This plan's rulings

The look:

- **LF-R0. The layout is Jellyfin's** (question 1), from its documentation, read 2026-12-27:
  [movies](https://jellyfin.org/docs/general/server/media/movies),
  [shows](https://jellyfin.org/docs/general/server/media/shows) and [metadata provider
  identifiers](https://jellyfin.org/docs/general/server/metadata/identifiers). A film has its own folder directly
  under Movies and a show directly under Shows. The folder is `Name (year) [metadata provider id]`, with the year and
  the ID optional. An ID is `tmdbid-`, `tvdbid-` or `imdbid-`, or the same without `id`, in square brackets,
  parentheses or curly braces, and there can be several. Season folders are `Season 01` and `Season 00`, and may carry
  an ID too. A version's file begins with exactly the folder's name. lazymkv's own names (8.9) are already within
  this, `{tmdb-ID}` included, so they do not change. A folder one level deeper is outside it and is not looked for.
- **LF-R1. What is read, and when.** In Decide, after the first `reach` of the plan kind's library root and before any
  title is decided, for a job whose identity has its own TMDb record and whose root is set. In this order, the first
  that applies ends it:
  1. The job's answer (`Overrides.folder`): a folder's name, or `new` for the namer's own folder.
  2. The job's own earlier `folder.json`, when it is for this identity and its question is closed. So a correction of
     one track never moves a film.
  3. The remembered entry of this work (`folders.json`) under the same root, a folder or `new`.
  4. The namer's own folder exists: it is used.
  5. One listing of the root (`read_dir`; each entry's name and `file_type()`), then LF-R4.
  - A named folder of steps 1 to 3 gets one metadata read. When it is no longer a folder, step 5 follows. A listing that
    has it after all settles it. Else, unless the listing finds exactly one folder with the same ID, the question is
    asked, with an empty list too. A film with an edition in the `plex` style is looked up by its folder without the
    edition tag.
- **LF-R2. What is never read:** a file's name is dropped as it is listed, no metadata is asked for any listed entry, no
  folder is opened but the picked show's (LF-R10), and a link is not followed or offered. Left out are a name that is
  not valid Unicode and one that `folders::usable` refuses, in the look and in an answer alike: empty, over
  `FOLDER_MAX_BYTES` (160), starting with `.` (so `.lazymkv-partial`), with `/`, `\`, `:` or a control character, or
  ending in a space or a period. 160 leaves room for the longest ` - 2160p 99 <edition> {edition-<edition>}.mkv` in
  plain letters within 255 bytes.
- **LF-R3. A share that is away or slow is never "no folder".** All reads of LF-R1 and LF-R10 run in `bounded_listing`
  (30 s for the whole listing; T35-R17). No answer in time waits for the share, as the film folder's listing does
  today (T35-E28), and the second `reach` of Decide covers a share that went away during the look: nothing is written
  then. A root that does not exist yet (`NotFound`, read twice with a `reach` that answers in between, since a share
  that drops for a moment gives `NotFound` too) holds no folder. Any other error fails Decide with the sentence
  and class a library read has today (Ruling W22). One listing asks nothing per entry, so thousands of folders cost
  one listing, whose time and count go to job.log. A root that never lists within 30 s while the share answers keeps
  the job waiting, with that sentence; making the film's own folder by hand ends it (step 4). This is a known limit.
- **LF-R4. What the names give.** Exactly one folder with the same ID: it is used, no question (question 3). Otherwise
  every match, same-ID folders first, then by name, is the list of the question. No match: the namer's own folder,
  unless a picked folder is gone (LF-R1). A folder that is remembered for another film or show under this root matches
  two works: it stays in the list, marked with that work's title, and Enter never takes it. While a picked folder is
  gone, Enter takes none.
- **LF-R5. The same title** (`folders::fit`):
  - *ID tags:* `tmdb`, `tvdb` or `imdb`, each with or without `id`, then `-` or `=` and the number, in `[…]`, `(…)` or
    `{…}`, ignoring case; an IMDb number with or without `tt`. A name can hold several. A tag that contradicts an ID
    the record has rules the folder out, whatever its title and its other tags. A tag equal to one makes it `SameId`.
    A tag for an ID the record lacks is ignored.
  - *Edition:* a folder with an `{edition-…}` tag is one cut's own folder and is never offered.
  - *Title and year:* the ID tags and every other `[…]` and `{…}` are removed, and `_` is read as a space. With a
    `(YYYY)`, the last one is the year and the text before it is the title. Otherwise the name is read two ways, and
    either may match: whole with no year, and cut before its last word of four digits from 1900 to 2099. In both
    cases a name with no space has its `.` read as a space too.
  - *Compared* (`title_key`): NFD with the combining marks dropped, a trailing `, The`, `, A` or `, An` dropped in any
    case, `&` read as `and`, `fold_name`, a leading `the`, `a` or `an` dropped, then the spaces removed. The trailing
    article comes first, since `fold_name` removes the comma. It equals the key of the record's title or original
    title, and the year is at most one apart or missing on either side. An empty key matches nothing.
  - *One root for films and shows* (`same_path` of the two settings): a TMDb number means two things there, so an ID
    without the title is not enough and a folder is only ever offered, never used unasked.
- **LF-R6. The question** is the review reason `folder_found`, raised by `decide` on each title that has a path while
  the list is not answered. The path shown until then is the namer's own. An approval without the answer holds the job
  again, as a collision does (`job::blocks_filing`): filing then would make the second folder the question is about.
- **LF-R7. It is not asked** when the work has no TMDb identity or the root is not set (no path is built; the look
  comes with the Decide after the answer), when LF-R1's steps 1 to 4 settle it, when nothing matches, at a hold after
  the copy, or for a title filed as nothing.
- **LF-R8. An answer that names an identity drops an earlier folder answer** (`Overrides::merged`) unless it is the
  identity of the earlier answers or brings its own folder. Earlier answers without an identity count as another one,
  since they cannot tell. The sheet asked again for another identity (`review` with an identity) makes the look for
  that work, so the film and its folder are answered in one go, for a job held at the gate or filed whose rip is
  still kept. A share that does not answer there gives a sheet
  without the folder point, and Decide asks later. For the job's own identity the sheet reads `folder.json` and never
  looks.

Filing into an existing folder:

- **LF-R9. The path.** The folder's name is taken exactly as it is on the share. A film's file is `<folder> - <Res>…`,
  as 8.9 builds it after its own folder name, so the servers group the versions and `namer_cut` reads them. In the
  `plex` style an edition's folder is `<folder> {edition-<Ed>}`. An episode's file name is unchanged; its season
  folder is the one LF-R10 found, else `Season NN`.
- **LF-R10. Season folders** (question 6): one listing of the picked show folder, names of folders only. `Season N` in
  any case and with any zeros is season N, also with ID tags after it, and `Specials` is season 0 like `Season 00`. Of
  two for one season, the namer's own spelling wins, then the first by name.
- **LF-R11. What is already in the folder** is not judged beyond today's reads: the final path, and a film folder's one
  listing (LIB-7). A hand-named file of the same film or episode stays, and the new file is filed beside it. File makes
  no picked folder: when it is gone by then (one metadata read before `create_dir_all`), the job is held with
  `folder_found` as a collision at filing holds it (`FileCollided`, the partial file deleted), and `folder.json` says
  the folder is gone, with its question open. An open `folder.json` that File meets is such a hold that a crash or a
  stop cut short, so File holds the job again; one that does not read fails File. A title that is in no place any more,
  because its picked folder was renamed after it was filed and the job was cut short, asks for the folder in the same
  way.
- **LF-R12. Remembered per work, not per disc.** `<data>/folders.json` holds one entry per kind and TMDb ID: its root,
  the folder or none for `new`, the title, how it was found (`id` or `answer`), the job that wrote it and when. It
  counts only while its root is the current one. It is written once every title is filed, beside the remembered
  decision, and a failure is one job.log line. A job filed again under another identity removes the entries it wrote
  for the old one, so a film misread once leaves nothing behind. A `folder` answer alone writes no remembered decision
  for the disc. A job filed again in the folder it was in writes no entry, unless it was corrected to another film or
  show: so an older disc takes back no newer choice, and a forgotten entry does not come back.
- **LF-R13. Discs that wait together.** When a job has filed and `folders.json` has an entry of its work, whichever job
  wrote it, each job of that work that is held at the gate for `folder_found` alone, and would file by itself without it
  (`disposition`), is decided again by itself: `ReviewApproved` with the answers it has and no approved reason, through
  `wait_for_slot`, with no line in its `review.json` and one in its job.log. Any other reason holds it again. A job
  that has a folder answer of its own is left as it is: that answer counts before the entry.
- **LF-R14. How it is changed:** `lazymkvctl folders` lists the entries, `lazymkvctl folders forget ID` drops one, and
  a filed job takes `lazymkvctl review JOB --answer folder=2 --yes` or `folder=new` while its rip is kept, which files
  it again and deletes the job's own old file (section 7's existing rule, Z4-16 for a folder left empty). Its list is
  the one it was asked with; a job whose folder was used without a question lists that folder alone. A folder already
  filed into is never renamed or moved.
- **LF-R15. The replay.** The engine writes `<job>/folder.json` when a folder is used, a list was found, a picked folder
  is gone or the answer, given or remembered, is `new`, and removes an older one otherwise. `found` is carried over from
  the earlier file of the same identity when no listing was made, without a folder that File found gone; a folder that
  is used is always in it. The relay hands it to `decide` as `--folder`, as it hands the menu map, so a replay builds
  the same path and raises the same reason. The library facts stay unread by a replay (T32-E12). One difference is
  accepted: a job that File held because its folder was gone keeps the `decide.json` it had until its next Decide, so a
  replay in between shows the folder's question where that file does not.

The score:

- **LF-R16. From the history, at the time of asking.** `transitions.jsonl` is read, never replayed into a state, so
  EVID-7 and EVID-11 stand. Job folders are never deleted, so the counts cover every job. A history whose lines do not
  parse, do not follow each other (`old` is not the `new` before it) or do not end in the job's state is counted as "a
  gap" and in no other row.
- **LF-R17. One disc is one fingerprint,** whatever number of jobs it took, and each filed disc is in exactly one row,
  by what happened in all its jobs, in the order of their numbers, before its first `Filed`: *after a question* when
  one was in `NeedsReview` at all; else *after a failure* when one was in `Failed` at all, since only the owner takes
  a disc out of it (`retry`, or the disc put in again); else *without a question*. So a disc answered, discarded with
  `--remember` and put in again is "after a question".
- **LF-R18. Why it asked:** the reasons of each `needs_review` notification before the first `Filed`, each reason once
  per disc, whatever became of the disc. A hold after a copy that has no other reason says `title_ambiguous`, as it
  does today.
- **LF-R19. Afterwards:** *corrected later* is an accepted `ReFinalise` after the first `Filed`, whatever it changed;
  *ripped again* is a later job of the disc that filed. Each counts a disc once, and the disc keeps its row.
- **LF-R20. Which discs:** a job is "here" when its own settings give the root of its plan's kind that is set now
  (`same_path`, or both not set); without a plan, when both its roots are the ones set now. A disc is counted when its
  first job is here; otherwise all of it is one number, "first ripped for other library folders". So the score starts
  again by itself when a library folder changes in the settings. Discs never filed are counted by the state of their
  last job.
- **LF-R21. Sent nowhere:** the engine answers the pipe and writes nothing. The answer holds counts and reasons, no
  title.

## New sentences

The reason's sentence, the point (label `Folder`), the question and the printed answers, with made-up values:

1. `Your library already has a folder that looks like this one.` Two or more: `Your library already has 2 folders that
   look like this one.` A picked folder that is gone: `The folder Synthetic Movie (2001) is not in your library any
   more. If it has its name back by now, approve the job without answering this: lazymkv looks for it again.`, before
   the other sentence when there is a list. Without a list to show: `lazymkv asked which folder of your library to
   use, but the list cannot be shown. Approve the job, and it looks again.`
2. The list, one line each: `1  Synthetic Movie (2001)`, and for a folder of LF-R4's last sentence `2  Synthetic Movie
   (2002)  (used for Another Synthetic Movie)`. Then `new  a new folder, Synthetic Movie (2001) {tmdb-900001}`,
   and `As it stands: not answered.` or `As it stands: the folder Synthetic Movie (2001).` On a sheet asked for another
   film or show: `Found for this film: the folder Synthetic Movie (2001).` (`this show`).
3. `Which folder should it go in? Type a number from the list, or "new".     [Enter = 1]` With two or more, or a
   marked one: `[Enter = leave it open]`. With no list: `Type "new" for a new folder. If the old one has its
   name back, just press Enter.     [Enter = leave it open]`. On a filed job: `[Enter = leave it as it is]`. For the
   folder found for another film or show: `[Enter = take it]`.
4. Under "Your answers:", and before the last line of the one-line form: `  the folder: Synthetic Movie (2001)`, or
   `  the folder: a new one`. Left open: `Not answered: which folder it goes in. Filing now would hold the job again.`,
   then `Accepted. The job will be held again until which folder it goes in is answered.`; for a folder that is gone
   `Filing now looks for the old folder again, and holds the job again if it is still gone.`, then `Accepted. lazymkv
   looks for the old folder again, and holds the job again if it is still gone.` A filed job is not held, so there the
   sentences say `hold`, `held` and `holds the job` without `again`.
5. Refusals: `there is no folder 4 on this sheet: answer with a number from 1 to 2, or new` (with one folder `answer
   with 1 or new`, with none `answer with new`), and `"<word>" is not an answer for folder (a number from the list, or
   new)`.
6. job.log: `library folder: Synthetic Movie (2001) (the same ID)`, `(your answer)` or `(remembered)`; `library
   folder: 1812 folder names read in 0.4 s, 2 look like this one`; `library folder: Synthetic Movie (2001) is not
   there any more`; `library folder: the folder of this film or show is known now, so the job is decided
   again`; `folders: <error>` when `folders.json` could not be read or written.
7. `lazymkvctl folders`: `movie-900001  Synthetic Movie  goes into  Synthetic Movie (2001)`, or `goes into  a folder
   of its own`; with none: `No folder is remembered for the library folders set now.` `forget`: `Forgotten. The next
   disc of it is looked up again.`, or `no folder is remembered as movie-900001`.
8. The message of a held job (PU-3's `words.rs`): `Your library already has a folder that looks like this one.`, or
   `The folder this belongs in is not in your library any more.` It names no folder.
9. `lazymkvctl score`:

```
Discs filed since 3 Jan 2027: 23
  without a question    17    1 corrected later, 1 ripped again
  after a question       5    0 corrected later, 0 ripped again
  after a failure        1    0 corrected later, 0 ripped again

Why lazymkv asked (one disc can have several reasons):
  subtitle_ambiguous     4
  folder_found           2

Not filed: 2 wait for your answer, 1 failed, 0 at work, 1 discarded
Left out: 0 with a gap in their history, 11 first ripped for other library folders
A file you rename, move or replace by hand is not counted: lazymkv does not see it.
These counts stay on this computer.
```

   With nothing filed: `No disc has been filed into these library folders yet.` in place of the first four lines.

## Review Focus

1. A folder of a remake or another work with the same title: never offered when it carries that work's ID or a year
   two or more apart (Task 1); marked, and never Enter's answer, when it was picked for that work before (Tasks 3 and
   5).
2. A share that stops answering during the look: the job waits, no `folder.json` or decision is written, and it is
   never read as "no folder" (Task 3).
3. The folder picked is renamed before Decide, or during the remux: asked again, and no folder of the old name is made
   (Task 3).
4. The owner answers the folder, then corrects the film: the old folder is not used for the new film, now or for a
   later disc of the old one (Tasks 2 and 6).
5. A disc that was easy only because the owner had answered it before, or that was put in again after a failure, is
   never "without a question" (Task 7).

## What reading the code found

- `LibraryFacts` is read per title and compared in `title_doc`'s loop until it settles. The folder is the job's, so it
  is a separate input and is settled before the loop.
- `DecisionInputs`, `DecideInputs` and `DocInputs` are built in few places; `movie_path` has 28 calls in its own tests
  and `tv_path` 19, so the new forms are new functions and the old ones call them.
- Every transition into `NeedsReview` carries `Notify { NeedsReview { reasons } }`, whichever event caused it.
- One fingerprint can have several jobs: after `rip-again`, after a discard, and after an `Unknown` failure in the
  disc phase (`job_lookup`). A `MediaReadError` goes on without `retry` when the disc is put in again (`failures`).
- Every state change goes through `persist_transition`, which writes `old` from the record. A gap comes only from a
  lost line or a crash between the two writes.
- `file` makes the final folder with `create_dir_all`, so a picked folder renamed during the remux would come back
  holding only the new file (LF-R11).
- `unicode-normalization` is already a dependency of `core` (`naming.rs`).
- `is_empty` of the answers decides whether a remembered decision is written; LF-R12 needs it asked without the
  folder.

## Corrected for main 871a29a1

What came to main after this plan was written, and what it changes here (Task 0, step 2):

- **LF-R22. The problem report (PU-11) never holds a folder's name.** Its tables need a ruling for every file and every
  value of a job folder. `folder.json` stays out, as "the names of folders in the library". The answer `folder` in
  `review.json` and `transitions.jsonl` stays out with all it holds. The word a user gave for it (`named`, `1` or
  `new`) passes as every answer's word does. A replay of a report decides without the folder, so `folder_found` counts
  as "something found in the library" there (`met_library` in `crates/dev/src/cmd/report.rs`).
- **LF-R23. A review that named only the folder is no answer about the disc.** Since the what-to-keep questions, a
  remembered decision is also written when a review asked about an item or the user named one (`remember_answers`). The
  ID `folder` counts for neither, so LF-R12's last sentence still holds.
- There are 20 review reasons now, so 21 with `folder_found`. It stands right after `identity_ambiguous`, as planned.
- `approved_with` (`owner.rs`) needs nothing: an approval never clears `folder_found` (LF-R6).
- `DecisionInputs` is now built in `decision.rs`, four times in `plan/mod.rs`, twice in `review_doc/tests/choices.rs`,
  in `engine/src/owner/tests.rs` and in `dev/src/cmd/decide.rs`. Each commit leaves the whole workspace compiling, so
  Task 2 gives all of them the new field.
- `DocInputs` is built in `owner.rs`, `review_build.rs` and `dev/src/cmd/sheet.rs`, and in the tests of `review_doc.rs`,
  `review_doc/tests/choices.rs`, `review_tv.rs` and `sheet.rs`.
- The sheet is asked again for another film by `settle_the_sheet` and `sheet_again` in `ctl/src/review_cmd/episodes.rs`,
  also for a film held as too short.
- Phase 4b's PU-3 is being built: every notification's text moves to `crates/engine/src/words.rs`. Whoever is second on
  main adds the row for `folder_found` there.

---

### Task 0: The start (controller)

- [x] **Step 1:** `git fetch origin` and bring the branch to `origin/main`. Write the owner's answers to the questions
  into this plan, in the owner's words, and commit it. An answer that differs from its recommendation changes its
  rulings first.
- [x] **Step 2: Phase 4b.** If it is merged, read its notes and what it changed in `decision.rs`, `review.rs`,
  `review_doc.rs`, `steps.rs` and `review_cmd/`, and correct the names in this plan. If it is not, do Tasks 7 and 8
  first and **stop** before Task 1 (question 8).
- [x] **Step 3: Baseline.** Record the counts of main's last CI run per system. No local whole run.

### Task 1: Which folder names look like the work (opus)

**Files:**
- Create: `crates/core/src/folders.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: `lookup::tmdb::TmdbRecord`, `lookup::name::fold_name`.
- Produces:
  - `pub const FOLDER_MAX_BYTES: usize = 160;`
  - `pub enum Fit { SameId, SameTitle }`
  - `pub fn fit(name: &str, record: &TmdbRecord, shared_root: bool) -> Option<Fit>`
  - `pub struct Matches { pub same_id: Vec<String>, pub same_title: Vec<String> }`, each sorted
  - `pub fn matches(names: &[String], record: &TmdbRecord, shared_root: bool) -> Matches`
  - `pub fn season_folders(names: &[String]) -> BTreeMap<u32, String>`

- [x] **Step 1: Failing tests** in `folders.rs`, over a made-up record: movie 900001, "The Synthetic Movie: Part &
  Parcel", original title "Película Sintética", 2001, `tt9000001`.

```rust
#[test]
fn an_id_tag_of_the_work_is_the_same_id_whatever_the_title() {
    let names = [
        "Old Name (1999) {tmdb-900001}", "Old Name [tmdbid-900001]", "x [TMDBID=900001]", "x {imdb-tt9000001}",
        "Old Name (1999) (tmdbid-900001)", "Old_Name (1999) [tmdbid-900001] [imdbid-9000001]",
    ];
    for name in names {
        assert_eq!(fit(name, &film(), false), Some(Fit::SameId), "{name}");
    }
}
#[test]
fn an_id_tag_of_another_work_is_never_offered() {
    let names = [
        "Synthetic Movie Part and Parcel (2001) {tmdb-900002}",
        "The Synthetic Movie - Part & Parcel (2001) [imdbid-tt9000002]",
        "The Synthetic Movie - Part & Parcel (2001) [tmdbid-900001] [imdbid-tt9000002]",
    ];
    for name in names {
        assert_eq!(fit(name, &film(), false), None, "{name}");
    }
}
#[test]
fn the_same_title_ignores_the_article_accents_punctuation_and_a_year_one_apart() {
    let names = [
        "The Synthetic Movie - Part & Parcel (2001)", "synthetic movie part and parcel (2002)",
        "Synthetic Movie Part and Parcel", "Synthetic Movie Part and Parcel, The (2001) [1080p]",
        "Synthetic.Movie.Part.and.Parcel.2001.1080p", "Pelicula Sintetica (2000)",
        "The Synthetic Movie - Part & Parcel (2001) {tvdb-5}", "The_Synthetic_Movie_Part_and_Parcel (2001)",
    ];
    for name in names {
        assert_eq!(fit(name, &film(), false), Some(Fit::SameTitle), "{name}");
    }
}
#[test]
fn another_year_another_title_and_a_cuts_own_folder_do_not_match() {
    let names = [
        "The Synthetic Movie - Part & Parcel (2003)", "The Synthetic Movie (2001)",
        "The Synthetic Movie - Part & Parcel (2001) {edition-Long Cut}", "(2001)", "",
    ];
    for name in names {
        assert_eq!(fit(name, &film(), false), None, "{name}");
    }
}
```

  And by name: `a_title_that_ends_in_a_year_matches_with_and_without_its_own` (a film "Stand-in 2049", 2017: `Stand-in
  2049` and `Stand-in 2049 (2017)` match, `Stand-in (2049)` does not; a film "Stand-in", 1982, does not match
  `Stand-in 2049`); `a_title_of_punctuation_alone_matches_no_title` (title "!!!" against `??? (2001)`);
  `in_a_root_shared_with_shows_an_id_needs_the_title_too` (`Old Name {tmdb-900001}` gives None, the title with that
  tag gives `SameTitle`); `a_decomposed_name_matches` (`Peli` + U+0301 + `cula Sintética`);
  `matches_puts_each_name_in_one_list`; `season_folders_read_season_1_and_specials` (`Season 1`, `season 002`, `Season
  03 [tvdbid-5]`, `Season 00`, `Specials`, and `Season 01` over `Season 1`; `Season One`, `Extras` and `Season 1 -
  Bonus` give nothing).
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline folders`. Expected: FAIL, the module is missing.
- [x] **Step 3:** Implement LF-R5 and LF-R10's reading. The tag reader and `title_key` are private functions.
- [x] **Step 4:** Run it again. Expected: PASS. Commit: `library folders: which folder names look like a film or
  show`.

### Task 2: The answer, the reason and the path in an existing folder (opus)

**Files:**
- Modify: `crates/core/src/folders.rs`, `naming.rs`, `remembered.rs`, `review.rs`, `decision.rs`, `job.rs`,
  `job/tests.rs`, `review_doc.rs` (the exhaustive matches: sentence 1 and `PointKind::Folder`, whose point Task 4
  builds), `report/tables.rs` (`overrides!`, LF-R22), and the field `folder: None` where `DecisionInputs` is built
  elsewhere (listed in "Corrected for main 871a29a1")

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `pub enum FolderAnswer { Use(String), New }`, JSON `{"use": "<name>"}` and `"new"`
  - `pub enum FolderHow { Id, Answer, Remembered }` (snake case)
  - `pub struct FoundFolder { pub name: String, pub used_for: Option<String> }`
  - `pub struct WorkFolder { pub format: String, pub identity: TmdbIdentity, pub using: Option<String>, pub how:
    Option<FolderHow>, pub found: Vec<FoundFolder>, pub gone: Option<String>, pub open: bool, pub seasons:
    BTreeMap<u32, String> }`, format `"lazymkv folder v1"`; `found` stays after the answer; `gone` names a picked
    folder that is no longer there; `open` is true while the question is not answered; `using` None with `open` false
    is the namer's own folder, by the answer `new`
  - `pub fn usable(name: &str) -> Result<(), String>` (LF-R2's last list), used by the look and by the answer
  - `Overrides.folder: Option<FolderAnswer>`, last key of `OVERRIDE_KEYS`, not written when None;
    `Overrides::about_the_disc(&self) -> Overrides` (the answers without the folder)
  - `ReviewReason::FolderFound` (`folder_found`), in the table right after `IdentityAmbiguous`, and
    `PointKind::Folder` right after `Identity`
  - `naming::work_folder(work: &Work, settings: &Settings) -> String`
  - `naming::movie_path_in(folder: Option<&str>, …)` and `naming::tv_path_in(folder: Option<(&str, Option<&str>)>,
    …)`, the rest as `movie_path` and `tv_path`, which call them with None
  - `DecisionInputs.folder: Option<&WorkFolder>`

- [x] **Step 1: Failing tests.**
  - `naming.rs`: `a_film_in_an_existing_folder_is_named_after_it`: folder `Synthetic Movie (2001)`, `2160p`, edition
    `Long Cut`: `jellyfin` gives `Synthetic Movie (2001)` / `Synthetic Movie (2001) - 2160p Long Cut.mkv`; `combined`
    the same folder and `… - 2160p Long Cut {edition-Long Cut}.mkv`; `plex` the folder `Synthetic Movie (2001)
    {edition-Long Cut}` and a file that begins with it; copy 2 gives `- 2160p 2`.
    `an_existing_folders_name_is_kept_as_it_is` (two spaces and a decomposed accent stay in both components).
    `an_episode_in_an_existing_folder_uses_its_season_folder` (`Season 1` when given, `Season 01` when not; the file
    name equals `tv_path`'s).
  - `remembered.rs`: the folder key reads both forms and writes them back; `""`, `.`, `..`, a name with `/`, `\`, `:`
    or a control character, one that ends in a space or a period, and a name over 160 bytes are refused with `folder:
    "<name>" is not the name of a folder`; `a_new_identity_drops_the_earlier_folder_answer` (Review Focus 4: dropped
    when the earlier answers name another identity and when they name none; kept when the identity is the same or the
    later answers give none; replaced when the later answers bring a folder); `change_the_plan` is false for a folder
    alone; `about_the_disc` of a folder alone `is_empty`; an old `review.json` without the key loads.
    `an_unknown_key_in_the_answers_is_refused_naming_it` names seven keys.
  - `review.rs`: `folder_found` reads and writes as its word, and the count of reasons is 21.
  - `decision.rs`: `using` gives the path in that folder and no reason; `open` gives the namer's own path,
    `folder_found` and NeedsReview; an identity that is not the record's is ignored; a title with no path gets no
    `folder_found`; None changes no byte of a decision.
  - `job/tests.rs`: `an_approval_does_not_clear_folder_found` (Decided with it approved, DecisionDone with it: held
    again).
  - `report/`: `a_folder_answer_stays_out_of_a_report`: a `review.json` and a `transitions.jsonl` line with `{"use":
    "Zq Folder (2001)"}` and with `"new"` lose the key `folder` whole, nothing is counted as unknown, and what is left
    still reads as `Overrides`.
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline`. Expected: FAIL to compile, then on the new tests.
- [x] **Step 3:** Implement LF-R6, LF-R8's first two sentences, LF-R9 and LF-R12's last sentence. `work_folder` is the
  first component `movie_path` (without an edition) or `tv_path` builds.
- [x] **Step 4:** Run it again. Expected: PASS. Commit: `library folders: an answer names the folder and the namer
  files in it`.

### Task 3: The engine looks, and a replay follows (opus)

**Files:**
- Create: `crates/engine/src/folders.rs`
- Create: `crates/fake-tools/tests/engine_library_folders.rs`
- Modify: `crates/engine/src/lib.rs`, `steps.rs` (`decide`, `title_doc`), `store.rs`, `file_phase.rs`
  (`engine_decide_inputs`), `relay.rs`; `crates/dev/src/cmd/decide.rs` (`--folder FILE`, `DecideInputs.folder`);
  `crates/dev/src/cmd/report.rs` (`met_library`), `crates/core/src/report/full.rs` (`RULINGS`) and
  `crates/fake-tools/tests/report.rs` (LF-R22); `crates/platform/src/fakes.rs`

**Interfaces:**
- Consumes: Tasks 1 and 2; `bounded_listing`, `Unlisted`, `space::library_root`.
- Produces:
  - `folders::look(shares: &Arc<dyn ShareConnector>, ask: &Ask) -> Result<Look, Unlisted>`, with `Ask { root,
    settings, record: TmdbRecord, answer: Option<FolderAnswer>, earlier: Option<WorkFolder>, remembered:
    Vec<StoredFolder> }` (`earlier` is the job's `folder.json`, `remembered` every entry of `folders.json`) and `Look
    { folder: Option<WorkFolder>, listed: Option<Listed> }`, `Listed { names: usize, seconds: f64 }`; `folder` is None
    when the namer's own folder is used and there was nothing to ask
  - `Store::folders(&self) -> Result<FoldersFile, String>` and `Store::update_folders(&self, change: impl FnOnce(&mut
    Vec<StoredFolder>)) -> io::Result<()>`, after `drives`/`write_drives`; `StoredFolder { kind, tmdb_id, title, root,
    folder: Option<String>, how, job, time_unix }` (`folder` None is `new`), format `"lazymkv folders v1"`
  - `FOLDER_COPY = "folder.json"` in the job folder
  - `FakeShares::listings(&self, dir: &str) -> usize`, counted in `before_listing` for exactly that folder; the look's
    metadata reads pass the folder they ask about, never the root

- [x] **Step 1: Failing tests.** In `folders.rs` over a scratch root and `FakeShares`: each step of LF-R1 ends the
  look (the root's listing count is 0 for steps 1 to 4 and 1 for step 5); `found` is still there after an answer and
  after `new` (step 2); an earlier `folder.json` of another identity, or one with its question open, ends nothing; a
  named folder that is gone gives an open question with `gone`, with an empty list too, and is settled by exactly one
  folder with the same ID; in the `plex` style with an edition the folder without the tag is looked for; a file named
  like the film, a link to a folder, `.Synthetic Movie (2001)`, a 161-byte name and a name that ends in a period are
  not offered; `a_folder_that_cannot_be_opened_is_still_offered` (Unix, mode 000: names only); a missing root gives
  nothing; two folders with the same ID are asked about; 5,000 folders give one listing; a remembered folder under
  another root is not used; a folder remembered for another film is in the list with `used_for`. In `store.rs`: a
  foreign `folders.json` is reported and never overwritten. Whole jobs in `engine_library_folders.rs` on
  `movie-direct` and `tv-mapped-season`:
  - `a_film_with_no_other_folder_files_as_before`: Filed at `common::FINAL`, no `folder.json`, `job_ids` unchanged by
    it.
  - `a_folder_with_the_same_id_is_used_without_a_question`: `Old Name (2001) {tmdb-900001}` made first; Filed in it,
    the file named after it, the job.log line of sentence 6.
  - `a_folder_with_the_same_title_holds_a_job_that_would_file_itself`: `Synthetic Movie (2001)`; NeedsReview with
    exactly `folder_found`; approved with `{"folder": {"use": "Synthetic Movie (2001)"}}`: filed there, no second
    folder.
  - `an_answer_new_makes_the_folder` and `an_approval_without_the_answer_holds_again`.
  - `a_folder_renamed_after_the_answer_is_asked_about_again` (Review Focus 3), to a name that no longer matches: held
    again with an empty list, sentence 6's third line, and no folder of the old name or the namer's.
  - `a_folder_renamed_during_the_remux_is_asked_about_again` (Review Focus 3): the same, with the partial file
    deleted.
  - `a_correction_of_one_track_stays_in_the_jobs_folder`: filed, the entry of `folders.json` changed by hand,
    `refinalise` with a track answer: filed again in the folder it was in, without a question.
  - `a_root_that_stops_answering_during_the_look_waits_for_the_share` (Review Focus 2, `stall_listings`):
    AwaitingShare, no `folder.json`, no `decide.json`; once it answers the job is held with `folder_found`.
  - `a_show_uses_the_season_folder_that_is_there`: `Stand-in Show (2011)` with `Season 1` inside; answered; the three
    episodes are in `Season 1`, and there is no `Season 01`.
  - `a_replay_builds_the_same_path`: the relayed `decide` words hold `--folder`; `compare-job` finds no difference.
  - In `report.rs`, a stand-in job held for `folder_found` and answered: no form of its report holds a folder's name
    (the list of what stays out names `folder.json`), and its replay says that the engine found something in the
    library.
- [x] **Step 2:** `CARGO test -p lazymkv-engine --locked --offline folders` and `CARGO test -p fake-tools --locked
  --offline --test engine_library_folders -- --test-threads=2`. Expected: FAIL.
- [x] **Step 3:** Implement LF-R1 to R4, R7, R10, R11's last sentence and R15. The hold at filing shares
  `collided_noting`'s steps with `folder_found` as its reason. `decide` calls `look` once, after the plan is settled
  and after the first `reach`; writes `folder.json` only after the second `reach`, before the first `decide.json`; and
  hands the `WorkFolder` to every `title_doc`. The entry names go to `core` as `Vec<String>`.
- [x] **Step 4:** Run both again, and `CARGO test -p fake-tools --locked --offline --test engine_file_phase --test
  compare_job -- --test-threads=2`. Expected: PASS. Commit: `library folders: a new film or show is looked up once by
  its folder's name`.

### Task 4: The folder on the review sheet (opus)

**Files:**
- Modify: `crates/core/src/review_doc.rs`, `crates/core/src/review_tv.rs`, `crates/engine/src/review_build.rs`,
  `crates/engine/src/owner.rs` (its `DocInputs`), `crates/dev/src/cmd/sheet.rs`,
  `crates/fake-tools/tests/engine_library_folders.rs`

**Interfaces:**
- Consumes: Tasks 2 and 3.
- Produces: `pub const FOLDER_ID: &str = "folder"`; `ReviewDoc.folder: Option<DocFolder>`, `DocFolder { found:
  Vec<FoundFolder>, gone: Option<String>, using: Option<String>, new: String, another: bool }`;
  `DocInputs.folder: Option<&WorkFolder>`;
  `review_doc::folder_question(doc: &ReviewDoc) -> String`; `answers_of` takes `folder` with a number or `new`.

- [x] **Step 1: Failing tests.** `review_doc.rs`: a job held for `folder_found` has one job-level point after the
  identity point, with sentence 1 for one and for two folders and sentence 2's lines, a marked folder's among them;
  `folder` `2` gives `Use` of the second name, `new` gives `New`, `4`, `0` and `yes` are refused with sentence 5; a
  filed job with a list shows the point closed, says which folder is used, and takes the answer; the answer that
  stands (`using`, or `new` while it is None and the job is filed) gives no change; control and hiding characters of a
  folder's name are not printed; a document without the key renders byte for byte as before; `check` accepts a folder
  answer with no list in hand, since the owner's thread reads no share and Decide checks the folder; a job whose
  folder is gone shows sentence 1's last form and takes `new` alone; a filed job whose folder was used without a
  question lists that folder and takes `new`; a filed job without `folder.json` has no folder point. `review_tv.rs`:
  the `Files as` lines of a show whose folder is `using` are in that folder and its season folder.
  `engine_library_folders.rs`: `a_sheet_asked_again_for_another_film_looks_for_its_folder` (LF-R8: a `review` request
  with an identity holds that film's folder; with the share stalled it holds none and is still answered), and an
  approval with that identity and folder files without a second hold.
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline review`, and Task 3's test command. Expected: FAIL on
  the new tests.
- [x] **Step 3:** Implement. `build_review` gives the job's `folder.json` for the job's own identity and never looks
  for it. For another identity, of a job held at the gate or filed, it calls `folders::look` with no answer and no
  `earlier`, after a `reach`, as `collision_files` does. It takes `&Arc<dyn ShareConnector>` in place of `&dyn
  ShareConnector`, since the bounded listing needs it.
- [x] **Step 4:** Run them again. Expected: PASS. Commit: `library folders: the review sheet lists the folders it
  found`.

### Task 5: lazymkvctl asks for the folder (sonnet)

**Files:**
- Modify: `crates/ctl/src/review_cmd/guided.rs`, `episodes.rs`, `one_line.rs`, `mod.rs`, `tests.rs`,
  `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Consumes: Task 4's `folder_question`, `FOLDER_ID` and `answers_of`.
- Produces: `Session::ask_folder(&mut self) -> Foldered` (`Word(String)`, `Enter`, `Ended`), called by `guided` and
  `guided_show` after the identity and the sheet asked again, before the titles.

- [x] **Step 1: Failing tests** in `tests.rs`: Enter with one folder sends it; Enter with two, or with one marked
  folder, sends no folder and prints `Not answered: …`; a number and `new` are sent; a wrong word is asked again; an
  empty list asks for `new` alone; a filed job is asked with `Enter = leave it as it is` and sends nothing on Enter; a
  sheet without folders asks nothing new; the answers list has sentence 4; the printed one line holds `--answer
  folder=1`; `--answer folder=1` twice is refused; `refuse_given` lets `folder` through on a job with several titles.
  In `ctl_engine.rs`: one guided run over the test pipe, Enter at the folder and `File it now?`, ending in the
  existing folder.
- [x] **Step 2:** `CARGO test -p lazymkv-ctl --locked --offline review`. Expected: FAIL on the new tests.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run it and `CARGO test -p fake-tools --locked --offline --test ctl_engine -- --test-threads=2`.
  Expected: PASS. Commit: `library folders: lazymkvctl review asks which folder`.

### Task 6: The folder is remembered and can be changed (opus)

**Files:**
- Modify: `crates/engine/src/steps.rs` (`file`), `crates/engine/src/owner.rs`, `crates/core/src/ipc.rs`,
  `crates/ctl/src/engine_cmds.rs`, `crates/fake-tools/tests/engine_library_folders.rs`, `ctl_engine.rs`

**Interfaces:**
- Consumes: Task 3's store, `Overrides::about_the_disc`.
- Produces: `Request::Folders` (`folders`) and `Request::FolderAction { id: String, action: String }`
  (`folder_action`, `forget`), shaped as `Sessions` and `SessionAction`; an entry's ID `movie-<TMDb ID>` or `tv-<TMDb
  ID>`; `ENGINE_COMMANDS` gains `folders | folders forget ID`.

- [x] **Step 1: Failing tests.** Whole jobs: `the_second_disc_of_a_show_is_not_asked` (`tv-mapped-season`, then
  `tv-mapped-season-d2`: the root is listed once in all, and both discs are in one folder);
  `discs_that_wait_together_take_the_first_answer` (both held for `folder_found`, one answered: the other files by
  itself in the same folder, with no line in its `review.json`; with a second reason it stays held);
  `a_film_filed_again_as_another_leaves_no_folder_behind` (Review Focus 4: answered, filed, corrected to another film:
  the first film's entry is gone, an entry another job wrote stays); a same-ID folder is remembered as `id`; a job
  that fails before every title is filed remembers nothing; a `folder` answer alone writes no
  `remembered/<fingerprint>.json`, also when the approval names it in `named` (LF-R23);
  `a_filed_film_moves_to_a_new_folder_when_told` (`refinalise` with `"new"`: the file is in the new folder, the old file
  is gone, a hand-made file beside it stays with its folder, and the entry says `new`, so the next disc of it is not
  asked); a `folders.json` that cannot be read files the job and leaves `folders: …` in job.log. `ipc.rs`: both requests
  parse; an action other than `forget` is refused. `ctl_engine.rs`: `folders`, `folders forget movie-900001`, an unknown
  ID (exit 1) and a missing one (exit 2), with sentence 7.
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline ipc`, and Task 3's test command. Expected: FAIL on
  the new tests.
- [x] **Step 3:** Implement LF-R12 to R14.
- [x] **Step 4:** Run them, and `--test ctl_engine --test engine_refile`. Expected: PASS. Commit: `library folders:
  the folder of a film or show is remembered, listed and forgotten`.

### Task 7: What the score counts (sonnet)

**Files:**
- Create: `crates/core/src/score.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Consumes: `record::Transition`, `job::{State, Event, Action, NotifyEvent}`.
- Produces:
  - `pub struct Story { pub asked: bool, pub failed: bool, pub reasons: Vec<ReviewReason>, pub filed_unix:
    Option<u64>, pub corrected: bool }`, the first three from before the first `Filed`
  - `pub fn story(lines: &[Transition], state: &State) -> Option<Story>`; None is a gap
  - `pub struct ScoreJob { pub fingerprint: String, pub number: u32, pub state: State, pub here: bool, pub story:
    Option<Story> }`
  - `pub fn score(jobs: &[ScoreJob]) -> Score`, which groups the jobs by fingerprint, in the order of their numbers;
    serde, with `since_unix`, `without_question`, `after_question` and `after_failure` (each `Row { discs, corrected,
    ripped_again }`), `reasons: Vec<(ReviewReason, u32)>` (most first, then the table's order), `waiting`, `failed`,
    `at_work`, `discarded` (discs never filed), `gaps`, `elsewhere`

- [x] **Step 1: Failing tests**, with transitions made by `job::reduce` from event lists, so they stay what the engine
  writes: a disc filed at once; held once with two reasons and filed; held twice for one reason, which counts once;
  held after the copy; failed, `Retry`, filed; held and retried, which is "after a question";
  `a_disc_put_in_again_after_a_failure_is_not_without_a_question` (Review Focus 5: `MediaReadError` and `MediaArrived`
  in one job, and an `Unknown` failure with a second job that files: one disc, after a failure, and none in `failed`);
  `a_disc_answered_and_discarded_before_is_after_a_question` (Review Focus 5: held, discarded, a second job filed at
  once); `a_correction_keeps_the_disc_in_its_row` (Filed, ReFinalise, held, approved, Filed is one disc, without a
  question, corrected, no reason counted); two corrections of one disc are one corrected disc; a ReFinalise that then
  fails or waits still counts, and the disc is not in `failed` or `waiting`; an automatic wait and return is no
  question; a missing line, and a last line that is not the job's state, are gaps, and one job with a gap makes its
  disc one; two filed jobs of one fingerprint are one disc in the first one's row, `ripped_again`; a first job with
  `here` false puts the disc in `elsewhere` alone, whatever its later jobs are; every disc is in one row, one of the
  not-filed counts, `gaps` or `elsewhere` (`elsewhere` before `gaps`), and these add up.
- [x] **Step 2:** `CARGO test -p lazymkv-core --locked --offline score`. Expected: FAIL, the module is missing.
- [x] **Step 3:** Implement LF-R16 to R19.
- [x] **Step 4:** Run it again. Expected: PASS. Commit: `score: discs filed without a question, with one, and after a
  failure`.

### Task 8: lazymkvctl score (sonnet)

**Files:**
- Create: `crates/engine/src/score.rs`, `crates/fake-tools/tests/engine_score.rs`
- Modify: `crates/engine/src/lib.rs`, `owner.rs`, `store.rs`; `crates/core/src/ipc.rs`;
  `crates/ctl/src/engine_cmds.rs`

**Interfaces:**
- Consumes: Task 7.
- Produces: `Request::Score` (`score`), answered with `Score` as JSON; `Store::history(&self, id: &str) ->
  Option<(State, Vec<Transition>)>`, the state of `state.json` and the lines of `transitions.jsonl` read under the
  store's `writing` lock, so a job that moves on meanwhile is no gap (None when either cannot be read or a line does
  not parse; a last line without its newline is dropped); `job::job_number` becomes `pub`; `ENGINE_COMMANDS` gains
  `score | score --json`.

- [x] **Step 1: Failing tests** in `engine_score.rs`: a filed disc, a held one and a corrected one give the rows of
  LF-R17 to R19; an engine restarted in the middle of a job leaves no gap; a job whose `transitions.jsonl` has a line
  cut out is one gap; after `settings_set` of another `movies_root` the filed discs are `elsewhere`; the answer holds
  no title, path or job ID. In `engine_cmds.rs`: the text of sentence 8 for a made-up `Score` and for an empty one,
  and `--json`; the day is written as the review sheet's `day_month` writes it, in UTC, with the year.
- [x] **Step 2:** `CARGO test -p fake-tools --locked --offline --test engine_score -- --test-threads=2` and `CARGO
  test -p lazymkv-ctl --locked --offline score`. Expected: FAIL.
- [x] **Step 3:** Implement LF-R20 and R21. The files are read on a thread of its own, as `spawn_review` does, never
  on the owner's thread.
- [x] **Step 4:** Run them again. Expected: PASS. **Stop** if a healthy job shows a gap: an engine path that changes a
  state without a line is a finding for the owner, not a case to allow for. Commit: `score: lazymkvctl prints the
  counts`.

### Task 9: The design, the notes and the close (controller; sonnet for the documents)

**Files:**
- Create: `docs/phase5/library-folders-and-score.md`
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, `README.md` (one line for each part)

- [x] **Step 1: The design.** Section 7, "Overwriting", in place of "The library is read only at the paths the namer
  builds: the final path, and one listing of the film's folder (LIB-7).":

  > The library is read at the paths the namer builds: the final path, and one listing of the film's folder (LIB-7).
  > There is one exception (PU-7): each time it decides on a film or show that has no folder yet and none remembered,
  > the engine lists the library root and reads only the names of the folders in it, to find the same work under
  > another folder name; in a show's folder that is then used, the names of its season folders are read too.

  Also: section 5's table and data files (`folder.json`, `folders.json`), 8.8's table (`folder_found`), 8.9 (a path in
  an existing folder), 11 (the folder answer, `folders`, `score`), section 7's "Planned" sentence on PU-7, D25's list of
  decisions that hold until built, and PU-7 (what is built, and that the move is still the owner's word). Also
  `docs/privacy.md`, "What is in your library": lazymkv now also reads the names of the folders in your Movies or Shows
  folder, keeps the list of the ones that look like the film or show on this PC, and no report holds it. The folder
  that is used is in the file's path, which a message to the webhook and the tuning copy can hold.
- [x] **Step 2: The whole-branch review** (opus, split by the two parts) and one fix wave with the crates' tests.
- [x] **Step 3: The notes:** how each part looks, with the stand-in sheets and a made-up score; the rulings LF-R0 to
  R23 and those of the build, each with its cost if wrong; the known limits: a title in another language than TMDb's
  title and original title, a film one level deeper, a loose file in the root, a cut's own folder, a hand-named copy
  of the same film or episode in the folder, a root that never lists within 30 s, a folder that is not matched and so
  cannot be picked, two questions in a row for a disc that had to be copied whole, and edits made by hand, which the
  score cannot see. A fact check by a fresh reader (sonnet).
- [ ] **Step 4: Stop.** Ask the owner by name for the push and the draft pull request, on which CI makes the whole run
  on Linux and Windows; then for the sentences to be read; then for the merge. CI's counts go into the pull request's
  text.

## After the merge, each on the owner's word

1. Phase 4b is merged, and the build is installed on the mini PC.
2. The owner sets the real Movies and Shows folders in the settings. The score starts at nothing by itself.
3. The first disc of a film that has a hand-named folder is the first real look. What to check: one question, the
   right folder in the list, the time of the listing in job.log, and how Jellyfin shows the film.

## Not in this plan

- The move itself, and any look at the real library.
- Putting an existing library in order: renaming, merging or moving folders, or finding copies.
- The guards against filing wrongly (phase 4b), and the rule that no library, staging or tuning folder is inside the
  program's folder (PU-10).
- TMDb's alternative titles, a folder's name typed by hand, and a look one level deeper.
- The score in the desktop app, by week, or by drive. The answer of `score` is made so that the app can show it.
