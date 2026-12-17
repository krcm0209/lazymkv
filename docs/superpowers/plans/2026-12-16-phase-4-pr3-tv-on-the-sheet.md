# Phase 4 Pull Request 3: TV on the Review Sheet Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A TV disc that no database maps is held with a sheet that names the show, the season and one suggested
episode per ripped title; the owner answers it, it files into the Shows folder, and the next disc of the season starts
at the next episode. A filed TV job can be changed afterwards, and a disc planned as the wrong kind can be answered as
the other.

**Architecture:** `core` first measures and then fixes the order of suggestions, lets the owner's identity decide the
disc's kind, and builds review document v3: a show's sheet is built from the stored sessions as they stand when it is
asked for, for an identity and a season that the request may name. The engine fetches the show's record and season on
the review worker, holds them in memory until an approval is accepted, and checks every approval against a document
built for the answers. `lazymkvctl` asks the show and the season first, asks for the sheet again with them, and sends
every accepted suggestion as an explicit episode answer. The reducer does not change.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools` with
scenario folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"; its parts 8, 10 source 1, 12, 13, 14
item 3, 15.1, 17 and 18). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec")
sections 5, 7, 8.2, 8.3, 8.5 and 11, as pull request 1 amended them. Beside them: `docs/phase4/known-tv.md` ("What pull
requests 3 to 5 take from this one"), `docs/phase3/review.md`, `docs/phase3/unsure-discs.md` and
`docs/phase3/fix-after.md`.

This plan covers pull request 3 of the design's part 14. Pull requests 4 and 5 each get their own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. The Mac's command prefix, written `CARGO` below:
  `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
  The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). A build without `LAZYMKV_OCRS_MODELS` downloads,
  so the prefix is never shortened. The Mac has no clippy and no rustfmt; CI runs both.
- No new crate: `Cargo.lock` does not change. `main` pins Rust 1.100.1, which the Mac has.
- One download is planned, and only on the owner's word (question 1): TheDiscDB's public data, read by Task 1 from a
  folder outside the repository. Nothing of it is committed but counts.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task.
- Nothing is pushed, no pull request is opened and no build is started without the owner's word (prerequisites 1, 4
  and 5). The mini PC is used only for the owner's reading of one real sheet (question 3).
- Every subagent is given a `model`, the smallest tier that fits: sonnet for Tasks 1, 8 and 12's documents, opus for
  the other tasks and for the whole-branch review. No subagent takes the session's own model by default. A subagent
  runs a long test directly and never waits on it with a `pgrep` loop.
- The repository is public. No title of the owner's discs, job ID, fingerprint, host, share, user name or drive serial
  in the repository or the ledger; recordings are named by their slugs. `scripts/phase0/check-names.sh` exits 0 before
  every commit. Every value in a new scenario folder is made up (`no_scenario_holds_a_clone_value`, ruling RP21).
  `~/lazymkv-menu-spike/` is never listed and is not read here.
- No subtitle text in any file the engine or a test writes into a job folder, a recording, `job.log`, `engine.log` or a
  push message. A grouped subtitle point shows its three lines on the sheet only, as a film's does (Z3).
- `core` stays pure: no file, clock, process or network access (RP19). A share is never read on the engine's owner
  thread. A secret's value never appears in a log, a reply or an error.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1 (Z4-26). The reducer
  gains no state and no row (design part 13).
- The engine never overwrites a library file it did not create in the same job. It deletes nothing inside a library
  root except what spec 7 names, and this pull request builds the one deletion pull request 1 added there: a folder
  the job's own deleted file left empty (Z4-16), removed with a call that cannot remove a folder that holds anything.
- A session is advice only (Z4-2): no code path raises a review reason, refuses a request or fails a job because of
  what a session holds or because a session file cannot be read or written. The engine files only episode numbers it
  was sent, a database gave or a remembered decision holds (design 8.3).
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched.
- No layer-2 test is added, so `ffmpeg.yml`'s count stays. No test waits a real limit.
- Documents are plain short sentences, no long dashes, lines of at most 120 columns, no Mermaid.
- Rulings made while building are written to the ledger `.superpowers/sdd/2026-12-16-phase-4-pr3-tv-on-the-sheet/
  progress.md` (git-ignored) as T43-E1 onward, and go into the notes in Task 12.

## Owner prerequisites and decisions

| # | What | When | Who |
|---|---|---|---|
| 1 | The word to start the build from this plan | before Task 0 | owner |
| 2 | Answers to questions 1 to 3 below | before Task 0 | owner |
| 3 | A reading of rulings T43-R1 to T43-R25; a changed one is changed in the plan first | before Task 0 | owner |
| 4 | The word to push the branch and open the pull request | after Task 11 | owner |
| 5 | Question 3 as recommended: the word to build on the mini PC, one TV disc, the sheet read | Task 12 | owner |
| 6 | The Shows folder set on the mini PC (`tv_root`), as pull request 2 needed it | before 5 | owner |

## Questions for the owner

1. **May Task 1 fetch TheDiscDB's public data?** It is the repository `TheDiscDb/data` on GitHub (MIT), read at the
   commit the corpus already pins (T43-R1), as a partial clone of its `data/series` folder into
   `$HOME/lazymkv-thediscdb-data`, outside the repository. The size is not known before the fetch; the controller
   reports it and stops if it is over 5 GiB. **Recommended: yes.** If no: Task 1 measures only the four series discs
   the corpus pins, the order stays MakeMKV's title order as today, and the notes say the measurement is owed. Tasks 2
   onward do not change.
2. **Do you want to see the measurement's counts before the order is fixed?** The design (Z4-4) already says to use the
   order that is right most often for the disc's format, even when it is right on fewer than half the discs.
   **Recommended: no stop.** The builder sets the table by T43-R4 and the notes record the counts. If yes: the build
   stops after Task 1 and Task 2 starts on your word. No task changes.
3. **How will you read the sheet of one real TV job (design 8.1)?** **Recommended:** on the mini PC after Task 11. On
   your word the controller builds this branch there and installs it beside the running version; you put in one TV disc
   that TheDiscDB does not know and run `lazymkvctl review` on the held job; the wording is corrected from what you
   say; the job is then filed or discarded as you choose and the earlier version is put back. Otherwise: you read the
   stand-in sheets printed in the notes, and the real reading moves to acceptance (pull request 5). That departs from
   the design's "before pull request 3 is done" and the notes would say so; only Task 12 changes.

## This plan's rulings

Each was left to the builder by the design's part 18 or was found open while reading the code.

- **T43-R1. The measurement reads TheDiscDB's data at the commit the corpus pins**
  (`b54d1922080fb1947912500db126cf95dcdfaa45`), folder `data/series`. Reason: the four pinned series discs are then
  the same files as the clone's, so the tool is tested on what it measures. If wrong: discs added since that commit
  are not counted; the shares would move little, and a later run at a newer commit is one command.
- **T43-R2. A disc is counted as lazymkv would see it.** Each `discNN.json` is read with its scan log `discNN.txt`
  through lazymkv's own scan reader, candidate filter, groups, play-all rule and title matching. A disc whose log or
  record cannot be read, or none of whose titles match, is counted as skipped under its cause. If wrong: discs with
  odd logs are left out; the skipped counts say how many.
- **T43-R3. The two orders are the title number and the source.** `title_number` is MakeMKV's title number (today's
  order). `source` is the playlist's file name on a Blu-ray or UHD (attribute 16) and the DVD's own title number on a
  DVD (attribute 24), since a DVD title has no source file name; a title without the value sorts after the others, by
  title number. If wrong: a third order is one more variant and one more column.
- **T43-R4. The decision rule.** For each format, the order under which more of its discs with two or more episode
  titles have their episodes in order is used. A tie keeps `title_number`. A format with fewer than 20 such discs
  takes the order that wins over all formats together. The best order is used even when it is right on fewer than half
  (Z4-4). The builder sets the table constant from the counts without stopping (question 2). If wrong: one constant.
- **T43-R5. The format at run time comes from the scan,** by the rule `census` already uses for its UHD, Blu-ray and
  DVD column, moved into `core`. The measurement groups discs by the same function, and counts how often TheDiscDB's
  own `Format` differs. If wrong: a disc is measured under one format and suggested under another; the count shows it.
- **T43-R6. The sheet's kind is the kind of the identity it is built for;** with no identity, the plan's kind. A plan
  whose kind and identity disagree raises `identity_ambiguous` today, so the guided flow asks the identity first
  either way. If wrong: a `--json` reader sees film roles on a job planned as TV until an identity is given.
- **T43-R7. An episode line is an item of the new kind `episode`,** with the ID `<key> episode`. Its answers are a
  number, `a-b` for every episode from a to b, `s<N>e<M>` or `s<N>e<a>-<b>` for another season, and `n` or
  `not_wanted`. The season is the item `season` (`0` is the specials). A show is `identity=tv <id>`. A range has no
  upper size: a mistyped range is seen on the `Files as:` line before anything is filed. If wrong: other words are a
  change in one parser and its tests.
- **T43-R8. The identity question keeps today's form:** a number of the list, `movie <id>`, `tv <id>`, and any other
  text is searched. The design's example shows a letter `s` for the search; today any text searches, and a second way
  would be one more thing to learn. If wrong: one prompt and one branch in `lazymkvctl`.
- **T43-R9. The list does not show a show's number of seasons.** The design's example does, but TMDb's search does
  not give it, and one more request per listed show would be needed. The year tells two shows apart. If wrong: one
  request per listed show when the sheet is built.
- **T43-R10. "Written last" is the session file's modified time** (Z4-7's default show). If wrong, after a restore
  from a backup or a clock change, the sheet's default show is another one; it is a default on a held sheet.
- **T43-R11. Once a show's sheet has an open episodes point, `lazymkvctl` sends a role for every ripped title:** the
  line as shown for Enter, the typed episodes, or not wanted (T34-R8, design 8.3). A title with nothing shown has no
  Enter and must be typed. If wrong: an answer set is larger than it had to be; it files the same.
- **T43-R12. `approve JOB` is refused only where a wanted title has no episode number that stands.** A job held for
  `episode_unlisted` alone has numbers a database gave, and `approve` still files it, as pull request 2 built it
  (T42-R2). If wrong: one condition in `check`.
- **T43-R13. An approval fetches what it names and is refused when TMDb does not reply:** the show's record when it
  is not in hand (Z22), and each season the answers name that is not in hand. A season TMDb says it does not have is
  accepted, and the files carry no episode name (Z4-27). Reason: with TMDb down the files would be filed without
  names that a later hour would have given. If wrong: an approval waits for TMDb where it could have filed.
- **T43-R14. The engine holds one fetched record per job in memory,** the one of the last sheet asked for, until an
  approval is accepted, the job is discarded or the engine restarts. An approval for the same identity uses it and
  asks TMDb for nothing but seasons it lacks. If wrong: the record filed under is as old as the sheet the owner read.
- **T43-R15. A season answer makes the plan be made again** (`Overrides::change_the_plan`), so the plan's titles and
  the stored session hold the answered season. If wrong: nothing; without it a season answer alone would write no
  session.
- **T43-R16. The plan made again takes its kind from the answers:** episode roles make it TV, film roles a film, and
  with no title role the kind of an identity answer; else it keeps the earlier plan's. Its kind source is then
  `owner`. The mode stays the earlier plan's. If wrong: the wrong library root and space check; the whole jobs of Task
  11 pin both directions.
- **T43-R17. A remembered file with no title is replaced by nothing but a filed job or another such discard,** and
  `discard` with an identity replaces any remembered file of the disc. Reason: the held job that is being discarded
  came from that file. If wrong: earlier remembered roles of the disc are lost; the rip is needed again anyway.
- **T43-R18. `discard` with an identity does not ask TMDb.** The identity is stored as given; the next insertion's
  lookups fetch its record. The remembered file is written before the job is discarded, and a write that fails
  refuses the discard. If wrong: a mistyped ID holds the next rip with an unknown identity.
- **T43-R19. Track points are grouped by position.** Titles are one group when, stream by stream in order, the
  signatures, what stands, the answers allowed and the point's reasons are equal. A group's answer reaches each title's
  stream at the same position, not the same stream number. `--all` builds no groups; the letter `e` asks each title of
  a group by itself. In the one-line form an answer to an item of the group's first title is the group's, and an answer
  to another title's item is that title's alone. If wrong: one function in `core`.
- **T43-R20. Empty folders are found by asking the file system to remove them.** After the job's own old file is
  deleted, the engine calls the plain remove-folder call on that file's folder and then on the folder above, stops at
  the first refusal, and never calls it on a library root or on anything that is not below one. Nothing is listed. A
  folder that holds anything, a media server's own files included, stays. If wrong: a folder with only such files
  stays behind; nothing can be lost, since the call cannot remove a folder that holds anything.
- **T43-R21. The engine learns the sheet's file names from `core`:** the document carries what `naming::tv_path`
  needs for the show, and `lazymkvctl` computes the `Files as:` line for the typed numbers itself. If wrong: the
  preview and the filed name could differ; Task 11 pins that they are equal.
- **T43-R22. Without a terminal and without `--answer`, nothing is fetched:** the sheet is built for the identity and
  season as they stand, from what the job already has. If wrong: a script sees lengths only where TMDb had more.
- **T43-R23. A film's sheet on a TV plan and a show's sheet on a film plan offer `r`** at the last question: discard
  the job and remember the film or the show (Z4-9, Z4-35). It is offered only where the scan lists a fitting title
  that was not ripped. The command form is `lazymkvctl discard JOB --remember "tv <id>"`. If wrong: one letter.
- **T43-R24. The new code for a show's sheet lives in `crates/core/src/review_tv.rs`;** the document's types stay in
  `review_doc.rs`, which is near 5,000 lines. If wrong: a file to move.
- **T43-R25. The before and after run of the planner reads the evidence clone's recordings and, through the existing
  tests, the pinned corpus.** The scans captured for the menu work are not read: their folder's names hold film
  titles, and of this pull request's rules only the order of suggestions reaches a scan that carries no answer. If
  wrong: a suggestion order that moved on one of those scans is not listed in the notes.

## New sentences

Every sentence the owner can read that this pull request adds or changes. All names are made up, and `<job>` stands
where a job ID goes.

1. Head line of a TV sheet: `Held since 14 Dec. A TV disc that TheDiscDB does not know. Two points need your answer.`
   For a disc TheDiscDB maps: `Held since 14 Dec. A TV disc. One point needs your answer.`
2. Identity point: `1. Which show: TMDb has two shows and one film called "Made Up".` The label is `Which show`,
   `Which film`, or `Which film or show` when no identity stands.
3. A row's mark: `1. TV show  Made Up (2005)   TMDb 900401   <- the show of the last disc you filed with this name`
4. Identity question (changed): `Which film or show is this? Type a number from the list, a name to search TMDb for,
   or "movie" or "tv" and a TMDb ID.     [Enter = 1]` (`[Enter = leave it as it is]` when the list has no default).
5. Episodes point: `2. Episodes: 7 titles are long enough to be episodes.`
6. Where the season came from: `The disc's name says season 3.` `The disc before was season 3.` `TheDiscDB says season
   3.` `You answered season 3.` `The season is not known.`
7. The order: `The suggestions follow the order of the disc's playlists` (source, Blu-ray and UHD), `The suggestions
   follow the order of the DVD's own titles` (source, DVD), `The suggestions follow MakeMKV's title order`.
8. The start: `and start after episode 11, the last one taken by the disc before.` or `and start at episode 1: no
   earlier disc of this season is known.`
9. `To check one, play it from: S:\staging\<job>\rip`
10. `Season?     [Enter = 3]` With no season known: `Season?  Type a number, or 0 for the specials.` After a wrong
    answer: `Not a season. Type a number, or 0 for the specials.`
11. An episode line: `title 3   44:10   episodes 12-13   "Made Up Twelve" / "Made Up Thirteen"   TMDb 22 + 22 min`
    Its mark: `length does not fit`. A title with nothing to show: `title 4   8:02   no suggestion`. A title not
    wanted: `title 4   8:02   not wanted`. Enter on a line with no suggestion: `This title has no suggestion. Type a
    number, or n.`
12. `Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted`
13. `TMDb did not answer (timed out), so episode names and running times are not shown. You can still type the
    numbers, or come back later.`
14. Before the last question (Z4-27): `Episode 23 is not in TMDb's list for season 3 (22 episodes), so its file will
    carry no episode name.`
15. A film plan answered as a show (Z4-9): `The scan lists 5 more titles long enough to be episodes. They were not
    ripped, because the disc was planned as a film. You can file what was ripped, or discard the job and remember the
    show: the disc is then planned as TV when you put it in again.`
16. A TV plan answered as a film (Z4-35): `If the film is a title that was not ripped, discard the job and remember
    the film: the disc is then planned as a film when you put it in again.`
17. The last question with T43-R23's letter: `File it now?  y yes   n not yet   x discard the job   r discard it and
    remember the show     [Enter = n]` (`remember the film` on a film's sheet). After `r`: `Discard the job and
    remember tv 900401?  y yes   n no     [Enter = n]`
18. `Files as: Shows\Made Up (2005) {tmdb-900401}\Season 03\Made Up (2005) - S03E12-E13 - Made Up Twelve & Made Up
    Thirteen.mkv  and 5 more` (the file name is whatever `naming::tv_path` gives; `and 5 more` is new).
19. A grouped track point: `3. Subtitles, episodes 12 to 19 (7 titles with the same tracks): two English tracks look
    alike.` Its question gains `e each title by itself`.
20. Refusal: `job <job>: title 2 has no episode. Give every title an episode number, or mark it not wanted.`
21. Refusal (Z4-12): `job <job>: titles 2 and 5 both name season 3 episode 14. One episode is one file.`
22. Refusal: `job <job>: the answers mix film roles and episodes. A disc is filed as a film or as a show.`
23. Refusal: `job <job>: a show's titles take episode numbers, not film roles.` and `job <job>: a film's titles take
    film roles, not episode numbers.`
24. `approve` on an open episodes point: `job <job> has titles with no episode number yet. Answer them with:
    lazymkvctl review <job>`
25. One-line form with no season: `"t01-00802 episode=14" needs a season. Add --answer season=3, or write s3e14.`
26. `"1x4" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.`
27. Sentence 18 of phase 3 for a show, and its new form for a season: `TMDb did not answer (timed out), so tv 900401
    could not be checked; nothing was changed` and `TMDb did not answer (timed out), so season 2 of tv 900401 could not
    be read; nothing was changed`
28. On the sheet of a job held again (design 8.6), on the episodes point: `Nothing was filed: no Shows folder is set.
    Set tv_root and file the job again.` or `Nothing was filed: title 2 has no season.` or `Nothing was filed: no show
    is known.`
29. `lazymkvctl discard <job> --remember "tv 900401"` prints `Discarded. The disc is remembered as tv 900401: put it
    in again and it is planned as a show.` Its refusal: `job <job> is Filed: only a held job can be discarded with an
    identity to remember`
30. `job.log`: `t01-00802: removed the empty folder M:\Shows\Made Up (2005) {tmdb-900401}\Season 03` and, for an error
    other than a folder that holds something: `t01-00802: the folder M:\Shows\... was left: <error>`
31. Plan evidence: `the kind is the owner's: the remembered identity is a show` and `the remembered decision names the
    show only: the titles are planned`. The kind source prints as `owner`.
32. `lazymkv-dev episode-order` (a developer's command) prints one row per format with the columns `format`, `discs`,
    `2+ episodes`, `title order`, `source order`, `both`, `neither`, `with a title that is no episode`, then `skipped:
    12 no scan log, 3 unreadable, 40 no title matched` and `TheDiscDB names another format than the scan on 7 discs`.
33. Unchanged, named for question (b): an older `lazymkvctl` against this engine, or this `lazymkvctl` against an older
    engine, exits 4 with `lazymkvctl: the engine's review document is not one this version of lazymkvctl reads`.

Removed: sentence 19 of phase 3 (`ONLY_DISCARD`), `TV_IDENTITY`, `TV_PLAN_IDENTITY`, the season refusal of `check`,
and `this version does not take season answers yet`.

## Version 3 and an older client

The document's `format` becomes `lazymkv review document v3`. `review.json` stays `lazymkv review v1`: an episode role
and a season already fit its `Overrides`. The protocol stays `v` 1: the `review` request's `identity` and `season` and
the `discard` request's `remember` are optional keys, and an older engine ignores unknown keys. `lazymkvctl` accepts
only the exact format it was built for (T34-R16), so a mixed pair cannot misread a sheet: it exits 4 with sentence 33.
Both programs ship in one release zip, and a mixed pair exists only during an install. An older client that sends
`discard` with no `remember`, `review` with no identity, or `review_action` with film answers gets what it got before.

## Where each part of the design is built

| Design part | Task | Test that pins it |
|---|---|---|
| 8.3 the order, measured (Z4-4) | 1 | `the_four_pinned_series_discs_are_counted_as_their_summaries_say` |
| 8.3 suggestions follow the measured order | 2 | `suggestions_follow_the_order_given` |
| 8.3 marks (Z4-5) | 2 | `a_length_outside_15_percent_does_not_fit` |
| 10 source 1, the play-all rule (Z4-34) | 3 | `the_owners_kind_comes_before_thediscdb_and_structure` |
| 8.4 the kind follows the answers | 3 | `a_plan_made_again_with_episode_roles_is_tv` |
| 13 a remembered file with no title | 3 | `a_remembered_show_with_no_title_gives_an_unmapped_tv_plan` |
| 8.1 the document, v3 | 4 | `the_sheet_of_an_unknown_tv_disc_is_the_designs_example` |
| 8.2 the default show (Z4-7) | 4 | `a_show_with_a_stored_session_is_first_and_the_default` |
| 8.3 made when the sheet is built (Z4-3) | 4 | `suggestions_are_made_from_the_sessions_given_not_the_plans` |
| 8.3 the answers | 5 | `an_episode_answer_reads_each_form` |
| 8.6 the checks | 5 | `two_titles_naming_one_episode_are_refused` and its neighbours |
| 8.3 `approve` refused (T43-R12) | 5, 7 | `approve_is_refused_while_an_episode_has_no_number` |
| 8.5 grouped track points (Z4-11) | 6 | `titles_with_the_same_tracks_and_verdicts_are_one_group` |
| 12 `review` with an identity and a season (Z4-31) | 7 | `a_sheet_asked_for_a_show_is_built_for_it_and_saves_nothing` |
| 8.2 an approval fetches the show (Z22) | 7 | `an_approval_naming_a_show_not_in_hand_fetches_it_first` |
| 8.6 held again with what is missing | 7 | `a_tv_job_with_no_shows_folder_is_held_again_and_says_so` |
| 12 `discard` with `remember`, 8.4 (Z4-9, Z4-35) | 8 | `a_job_discarded_with_its_show_remembered_is_planned_as_tv` |
| 8.7 fix-after on a filed TV job | 9 | `a_fix_after_changes_an_episode_number_and_the_file_moves` |
| 8.7 empty folders (Z4-16) | 9 | `a_season_folder_left_empty_is_removed_and_the_show_folder_after_it` |
| 8.1, 8.2 the guided flow in two steps | 10 | `the_show_and_the_season_are_asked_first_and_the_sheet_is_asked_again` |
| 8.5 a group's answer and its split | 10 | `a_groups_answer_is_sent_for_every_title`, `the_letter_e_asks_each_title` |
| 15.1 the one-line form gives the same request | 10 | `the_one_line_form_sends_what_the_guided_answers_send` |
| 14 item 3's whole jobs | 11 | `engine_tv_sheet.rs`, six tests named in Task 11 |
| 13 every changed plan listed | 3, 12 | the before and after run of Task 3, in the notes |
| 8.1 the owner reads one real sheet | 12 | the owner's word |

## Review Focus

Inputs the design implies that no part of it names a test for, most likely first. Each has its test in the task that
owns the code.

1. **Two unknown discs of one season are ripped before either is reviewed.** The second sheet must start after the
   episodes the first was approved with, not after what its own plan suggested. Task 4:
   `suggestions_are_made_from_the_sessions_given_not_the_plans`. Task 11:
   `two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow`.
2. **An answer changes the show after the first plan.** The session of the new show is written and the disc's entries
   under the old show are released, though the job's `sessions.json` copy holds the old show's sessions (T42-E13).
   Task 11: `an_answer_that_changes_the_show_writes_the_new_shows_session_and_releases_the_old`.
3. **The engine restarts between the sheet and the approval.** The record held in memory is gone. The approval fetches
   again, or is refused with nothing saved when TMDb does not reply. Task 7:
   `an_approval_after_a_restart_fetches_the_show_again` and
   `an_approval_after_a_restart_with_tmdb_down_is_refused_and_nothing_is_saved`.
4. **A folder that only looks empty, or is the root.** A season folder that holds another job's episode, a show folder
   that holds another season, a library root written in another letter case or with a trailing separator: none is
   removed. Task 9: `a_folder_that_holds_another_file_stays`, `the_library_root_is_never_removed`,
   `a_root_written_in_another_case_is_still_the_root`.
5. **Two filed episodes trade numbers in one fix-after.** Each new file is filed before an old one is deleted, and no
   file is lost when the new path of one is the old path of the other. Task 9:
   `two_episodes_trade_numbers_and_no_file_is_lost`.

Branch `claude/phase-4-tv-on-the-sheet`, cut from this plan's commit, which sits on `origin/main` at `0b27b92`.

## What reading the code found, for every task

- `crates/core/src/review_doc.rs` (4,967 lines; tests from line 2081) holds the document's types, `build` (985),
  `answers_of` (1387), `check_titles` (1493), `check` (1593), `naming_every_title` (1662) and `render` (1928). Item IDs
  are `<key> title`, `<key> audio <n>` and `<key> sub <n>`. `only_discard` (917) and the constants `ONLY_DISCARD` (42),
  `TV_IDENTITY` (1320) and `TV_PLAN_IDENTITY` (1323) are what the design removes.
- `DocInputs` is built in three places, and all three must be changed together: `crates/engine/src/review_build.rs:86`
  (the worker), `crates/engine/src/owner.rs:1035` (`local_doc`, on the owner thread, for the checks) and
  `crates/dev/src/cmd/sheet.rs:108` (and a test at 599).
- `tv::suggest_by_runtime` (`crates/core/src/plan/tv.rs:235`) sorts its groups by `group.titles[0]` itself.
  `tv::unmapped` (291) calls it. `plan()` in `crates/core/src/plan/mod.rs` leaves a play-all group out before it calls
  `unmapped`, and releases the disc's own session entries first (T42-R7).
- `kind::disc_kind` (`crates/core/src/plan/kind.rs:236`) takes TheDiscDB's record, the groups and the name.
  `KindSource` has five values with `ALL`, `as_str` and `FromStr`. A kind that disagrees with a TMDb identity raises
  `identity_ambiguous` (`kind_disagreement`, `plan/mod.rs:1077`).
- `made_again` (`plan/mod.rs:608`) keeps the earlier plan's `kind`, `kind_source`, `mode`, `notes` and `session`.
  `Overrides::change_the_plan` (`crates/core/src/remembered.rs:479`) is true for an identity or a title role only.
- `TitleRole::Episodes { season: u32, episodes: Vec<u32> }` exists and `decision::filed_role` already files it; an
  episode with no season takes `overrides.season`. `decision::episode_unlisted` is silent once titles are reviewed.
- The engine: `Owner::review` (`crates/engine/src/owner.rs:3462`) hands `spawn_review`
  (`crates/engine/src/review_build.rs:46`) a `JobContext`; the worker reads no TMDb record. `Owner::approval` (4683)
  refuses a season answer through `read_answers` (1055) and checks against `local_doc` (1027). An identity answer is
  fetched by `spawn_fetch` (`crates/engine/src/identity.rs:68`) with `Seasons::None`; `save_record` (105) drops every
  `season-<n>` line of `lookup-status.txt` and writes none. `clients::refetch::Seasons` already has `One`, `Listed` and
  `Chain { season, plan }`, and `refetch_record` returns which seasons it merged.
- `Owner::discard` (4444) takes a job ID only. The remembered file is written only by `remember_answers`
  (`crates/engine/src/steps.rs:3666`), after a job files; `Store::write_remembered` is at `store.rs:272`.
- Fix-after deletes the job's old file in `file_phase::settle_unwanted` (`crates/engine/src/file_phase.rs:1159`),
  reached from `settle_earlier` and `settle_not_wanted` in `steps.rs`. No library folder is removed anywhere today.
  File calls on a share are plain `std::fs` calls made on a worker after `ShareConnector::reach`.
- `lazymkvctl review` (`crates/ctl/src/review_cmd/`) asks `review` once and accepts only `review_doc::DOC_FORMAT`.
  Its tests script a fake peer (`tests.rs`: `Say`, `peer`, `review`). `crates/fake-tools/tests/ctl_engine.rs` runs the
  library entry point over the harness's pipe with scripted input (`ctl_as`).
- The harness (`crates/engine/src/testkit.rs`): `Harness::with_shows` sets a Shows folder; `answer_disc` records a
  TheDiscDB hit for a second disc, and there is no helper for a miss. Scenario folders are layered file by file.
  `tv-mapped-season` holds a five-title scan (44, 88 and 44 minutes, a play-all of 176 and an extra of 27) with a
  show's TMDb record and season 1; `tv-mapped-season-d2` is the same disc under a second volume name on `tok1`.
- The pinned corpus holds four series discs (two DVD, two UHD) under `corpus/thediscdb/series/`, each as `discNN.txt`
  (the scan log), `discNN.json` (PascalCase, read by `lookup::discdb::parse_dischash`) and `discNN-summary.txt`.
  A dev command is a file in `crates/dev/src/cmd/` and a row of `COMMANDS` in `crates/dev/src/lib.rs`; the test
  `census_is_reached_through_its_row_of_the_command_table` (`census.rs:373`) pins the rows after `census` and the
  table's length, so a new last row changes that test.

---

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-16-phase-4-pr3-tv-on-the-sheet/progress.md` (git-ignored)

- [ ] **Step 1:** Confirm prerequisites 1 to 3 in the owner's words, and write the answers to questions 1 to 3 into
  the ledger.
- [ ] **Step 2:** `git fetch origin`, then cut `claude/phase-4-tv-on-the-sheet` from this plan's commit. Confirm
  `git merge-base HEAD origin/main` is `0b27b92` or later.
- [ ] **Step 3:** Run the whole run of Global Constraints. Expected: every test passes; write the count into the
  ledger (pull request 2's head had 5005 on the Mac).
- [ ] **Step 4 (question 1 answered yes):** fetch the data.

```bash
git clone --filter=blob:none --no-checkout https://github.com/TheDiscDb/data.git "$HOME/lazymkv-thediscdb-data"
git -C "$HOME/lazymkv-thediscdb-data" sparse-checkout set data/series
git -C "$HOME/lazymkv-thediscdb-data" checkout b54d1922080fb1947912500db126cf95dcdfaa45
du -sh "$HOME/lazymkv-thediscdb-data"
```

  Expected: the checkout ends on that commit. The `checkout` runs in the background and the folder is measured while
  it runs; if it passes 5 GiB it is stopped and the owner is told.

### Task 1: The order of suggestions, measured (sonnet)

**Files:**
- Modify: `crates/core/src/plan/tv.rs` (new items after `suggest_by_runtime`)
- Create: `crates/dev/src/cmd/episode_order.rs`
- Modify: `crates/dev/src/cmd/mod.rs`, `crates/dev/src/lib.rs` (`COMMANDS`), `crates/dev/src/cmd/census.rs:373`
  (the pinned table test, and `DiscType`'s rule moves to `core`)
- Test: `crates/core/src/plan/tv.rs` (unit), `crates/dev/tests/episode_order.rs`
- Create: `docs/phase4/tv-on-the-sheet.md` (its first section, "The order of suggestions")

**Interfaces:**
- Produces, in `lazymkv_core::plan::tv`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestOrder { TitleNumber, Source }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscFormat { Dvd, BluRay, Uhd }

/// The disc's format from its scan (T43-R5): the rule `census` used for its column.
pub fn disc_format(disc: &Disc) -> DiscFormat;
/// `groups` in `order` (T43-R3). A group is placed by its first title.
pub fn in_order<'a>(groups: &[&'a Group], disc: &Disc, order: SuggestOrder) -> Vec<&'a Group>;
/// The order per format, set from the measurement (T43-R4).
pub const SUGGEST_ORDER: [(DiscFormat, SuggestOrder); 3];
pub fn suggest_order(format: DiscFormat) -> SuggestOrder;
```

- Produces, in `lazymkv_dev::cmd::episode_order`:

```rust
pub const USAGE: &str = "episode-order <dir>";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscOrder {
    pub format: DiscFormat,
    /// Suggested groups that TheDiscDB labels as episodes with a number.
    pub episodes: usize,
    pub by_title: bool,
    pub by_source: bool,
    /// Suggested groups that are not such episodes.
    pub other_titles: usize,
    /// TheDiscDB's `Format` names another format than `format`.
    pub format_differs: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped { NoLog, Unreadable, NoMatch }
pub fn disc_order(log: &str, json: &str, shown: &str) -> Result<DiscOrder, Skipped>;
pub fn report(rows: &[Result<DiscOrder, Skipped>]) -> Vec<String>;
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32;
```

**What it reads and counts.** `run` walks `<dir>` for every `disc*.json` that has a `disc*.txt` beside it, in path
order. `disc_order` reads the log with the scan reader the `plan` command uses and the record with
`lookup::discdb::parse_dischash`, then takes the groups exactly as `plan()` hands them to `tv::unmapped`:
`kind::groups` over `kind::candidate_filter` with default settings, `tv::without_play_all` (not on a DVD), then
`kind::episode_length_groups`. `lookup::discdb::match_titles` gives each group's record title. A group is an episode
when that title's item is of type `Episode` and `tv::parse_episode_numbers` reads at least one number. A disc is in
order under an order when, with its episode groups sorted by `in_order`, the pairs (season, first episode number) rise
strictly. `report` prints sentence 32: per format and for all formats, the discs read, those with two or more
episodes, and of those how many are in order by title, by source, by both and by neither; the discs with one or more
episodes that also hold a suggested group that is no episode; then the skipped counts and the format disagreements.
Exit 0; 2 for a usage error or a folder that cannot be read.

- [ ] **Step 1: Write the failing tests in `tv.rs`**

```rust
#[test]
fn title_number_order_is_by_the_first_title() {
    // groups whose first titles are 3, 0, 2: in_order(.., TitleNumber) gives 0, 2, 3
}
#[test]
fn source_order_on_a_blu_ray_is_by_the_playlists_file_name() {
    // titles 0, 1, 2 with source files 00803.mpls, 00801.mpls, 00802.mpls: Source gives titles 1, 2, 0
}
#[test]
fn source_order_on_a_dvd_is_by_the_dvds_own_title_number() {
    // DVD titles 0, 1, 2 with attribute 24 "03", "01", "02": Source gives titles 1, 2, 0
}
#[test]
fn a_title_without_a_source_sorts_after_the_others_by_title_number() {
    // titles 0 (no source file), 1 (00802.mpls), 2 (no source file), 3 (00801.mpls): Source gives 3, 1, 0, 2
}
#[test]
fn every_format_has_one_order() {
    for format in [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd] {
        assert_eq!(SUGGEST_ORDER.iter().filter(|(of, _)| *of == format).count(), 1);
    }
}
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core plan::tv -- --test-threads=2`. Expected: the five fail to compile.
- [ ] **Step 3:** Implement the four items. `SUGGEST_ORDER` starts as `TitleNumber` for every format. Move the
  format rule out of `census.rs` into `disc_format` and make `census` call it; `census`'s own tests stay green.
- [ ] **Step 4: Write the failing tests in `crates/dev/tests/episode_order.rs`**

  Before running anything, read the four `discNN-summary.txt` files under `corpus/thediscdb/series/` by hand and write
  down, per disc, the episode titles with their title index, source and episode number. From that, write the expected
  `DiscOrder` of each disc into `the_four_pinned_series_discs_are_counted_as_their_summaries_say` as literal values,
  and report the hand-made table with the task.

```rust
#[test]
fn the_four_pinned_series_discs_are_counted_as_their_summaries_say() { /* four literal DiscOrder values */ }
#[test]
fn the_pinned_series_folder_reports_two_dvd_discs_and_two_uhd_discs() {
    // run over corpus/thediscdb/series: exit 0; the DVD row and the UHD row each start with 2 discs; no Blu-ray disc
}
#[test]
fn a_disc_whose_episodes_fall_in_title_order_but_not_source_order_is_counted_so() {
    // a made-up log and record: titles 0, 1, 2 = 00803, 00802, 00801, episodes 1, 2, 3
    // -> by_title true, by_source false, episodes 3, other_titles 0
}
#[test]
fn an_episode_length_extra_is_counted_as_a_title_that_is_no_episode() { /* other_titles == 1 */ }
#[test]
fn a_record_without_its_scan_log_is_skipped_as_no_log() { /* run over a temp folder: "skipped: 1 no scan log" */ }
#[test]
fn a_record_none_of_whose_titles_match_is_skipped_as_no_match() { /* Err(Skipped::NoMatch) */ }
#[test]
fn episode_order_is_reached_through_its_row_of_the_command_table() { /* the row after "sheet" */ }
```

- [ ] **Step 5:** Run `CARGO test -p lazymkv-dev --test episode_order -- --test-threads=2`. Expected: fails to
  compile.
- [ ] **Step 6:** Implement the command and its row; raise the length in `census.rs`'s table test by one.
- [ ] **Step 7:** Run both test commands and `CARGO test -p lazymkv-dev census`. Expected: pass.
- [ ] **Step 8 (controller, question 1 answered yes):** run
  `CARGO run -p lazymkv-dev -- episode-order "$HOME/lazymkv-thediscdb-data/data/series"`. Write the printed counts,
  the commit and the date into `docs/phase4/tv-on-the-sheet.md`. No title, path or disc name goes into the notes.
  With question 2 answered yes, stop here for the owner.
- [ ] **Step 9 (controller):** set `SUGGEST_ORDER` by T43-R4 from the counts; write the ruling's arithmetic into the
  notes (per format: the two counts, the winner, and whether the winner is right on at least half). Run Step 7's
  commands again.
- [ ] **Step 10:** Commit: `phase 4: the order of episode suggestions, measured on TheDiscDB's series`.

### Task 2: Suggestions in the measured order, and the mark (opus)

**Files:**
- Modify: `crates/core/src/plan/tv.rs:235-345` (`suggest_by_runtime`, `unmapped`), `crates/core/src/plan/mod.rs` (the
  call of `tv::unmapped` in `plan()`)
- Test: both files' test modules; `crates/core/tests/thediscdb_corpus.rs` if a pinned plan moves

**Interfaces:**
- Consumes: Task 1's `SuggestOrder`, `disc_format`, `in_order`, `suggest_order`.
- Produces:

```rust
/// As before, but the groups are taken in the order given: the caller orders them.
pub fn suggest_by_runtime(groups: &[&Group], episodes: &[TmdbEpisode], start: u32,
    session: Option<&SeasonSession>) -> Vec<(u32, Vec<u32>)>;
pub fn unmapped(groups: &[Group], disc: &Disc, order: SuggestOrder, season: Option<u32>, start: u32,
    episodes: Option<&TmdbSeason>, session: Option<&SeasonSession>) -> TvPlan;
/// Z4-5: whether `seconds` is within TV_RUNTIME_TOLERANCE of the sum of `minutes`; None when one is not known.
pub fn fits(seconds: u32, minutes: &[Option<u32>]) -> Option<bool>;
```

  `unmapped`'s evidence sentence names the order: `episode-length titles suggested from episode 1 in source order: 3,
  by TMDb's episode runtimes`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn suggestions_follow_the_order_given() {
    // groups first-titled 2, 0, 1 handed in that order, start 5: [(2, [5]), (0, [6]), (1, [7])]
}
#[test]
fn unmapped_suggests_in_the_order_it_is_told() {
    // a Blu-ray with titles 0, 1, 2 = 00803, 00801, 00802 (44 min each):
    // Source -> titles 1, 2, 0 take episodes 1, 2, 3; TitleNumber -> titles 0, 1, 2 take 1, 2, 3
}
#[test]
fn a_two_episode_title_takes_two_in_either_order() { /* 88 min between two of 44, TMDb 44 each */ }
#[test]
fn a_length_outside_15_percent_does_not_fit() {
    assert_eq!(fits(27 * 60 + 15, &[Some(22)]), Some(false));
    assert_eq!(fits(22 * 60 + 5, &[Some(22)]), Some(true));
    assert_eq!(fits(44 * 60 + 10, &[Some(22), Some(22)]), Some(true));
    assert_eq!(fits(44 * 60, &[Some(22), None]), None);
}
#[test]
fn the_plan_suggests_in_the_order_of_the_discs_format() {
    // plan() over a scan with no TheDiscDB record: the suggestions equal
    // unmapped(.., suggest_order(disc_format(&disc)), ..)'s
}
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core plan:: -- --test-threads=2`. Expected: fail to compile.
- [ ] **Step 3:** Implement. `suggest_by_runtime` loses its sort; `unmapped` orders with `in_order`; `plan()` passes
  the disc and `suggest_order(disc_format(disc))`. Every existing caller and test of both functions is updated.
- [ ] **Step 4:** Run `CARGO test -p lazymkv-core -- --test-threads=2` and
  `CARGO test -p lazymkv-dev --test plan -- --test-threads=2`. Expected: pass. A pinned plan whose suggestions moved
  is a result of the measured order: list it in the ledger for Task 3's before and after run, and update its golden.
- [ ] **Step 5:** Commit: `phase 4: episode suggestions follow the measured order, and the mark for a length`.

### Task 3: The kind follows the owner (opus)

**Files:**
- Modify: `crates/core/src/plan/kind.rs:200-260` (`KindSource`, `disc_kind`), `crates/core/src/plan/mod.rs` (`plan()`
  where it calls `disc_kind` and applies rule 3.1; `assigned_roles`; `made_again` at 608; `answered_title`),
  `crates/core/src/remembered.rs:479` (`change_the_plan`)
- Test: the three files' test modules

**Interfaces:**
- Produces:

```rust
pub enum KindSource { Owner, Discdb, Structure, SeasonMarker, PlayAll, Default }   // "owner"; ALL has six
pub fn disc_kind(owner: Option<TmdbKind>, discdb: Option<&DiscDbRecord>, groups: &[Group],
    name: Option<&DiscName>) -> (Kind, KindSource);
impl Overrides { pub fn change_the_plan(&self) -> bool; }   // an identity, a season or a title role
pub const REMEMBERED_IDENTITY_ONLY: &str = "the remembered decision names the show only: the titles are planned";
```

  In `plan()`: `owner` is the kind of `overrides.identity`, else of the remembered file's identity. Rule 3.1's
  play-all turns a film into TV only when the source is `Structure`, `SeasonMarker` or `Default` (Z4-34). A
  remembered file with no title sets the identity and the kind and assigns no role.
  In `made_again` (T43-R16): the kind is TV when every title role but `Ignored` is `Episodes`, a film when every one is
  `Feature` or `Cut`, the identity answer's kind when no such role is given, else the earlier plan's. When the answers
  decided it, `kind_source` is `Owner`. With a season answer and no title role, each earlier episode with no season
  takes the season. An `Episodes` role gives `PlannedRole::Episode` with that season and those numbers, `suggested`
  false. `session` is the fresh plan's when the answers hold an identity or a season, else the earlier plan's. `mode`
  stays the earlier plan's.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_owners_kind_comes_before_thediscdb_and_structure() {
    // TheDiscDB says Series, three 44-minute groups: disc_kind(Some(TmdbKind::Movie), ..) == (Movie, Owner)
    // one 120-minute group, no record: disc_kind(Some(TmdbKind::Tv), ..) == (Tv, Owner)
}
#[test]
fn without_an_owner_the_kind_is_as_before() { /* each of the five earlier sources, unchanged */ }
#[test]
fn a_play_all_group_does_not_make_an_owners_film_tv() {
    // groups 44, 44, 88 (the play-all of the two), remembered identity a film: plan.kind == Movie, source Owner
}
#[test]
fn a_remembered_show_with_no_title_gives_an_unmapped_tv_plan() {
    // one 120-minute and three 44-minute groups, Remembered { tmdb: tv 900401, titles: vec![] }:
    // kind Tv, source Owner, the three 44-minute titles planned and suggested, reviews contain TvUnmapped,
    // identity.tmdb == tv 900401, evidence contains REMEMBERED_IDENTITY_ONLY
}
#[test]
fn a_remembered_film_with_no_title_plans_a_film() { /* three near-equal 100-minute groups: kind Movie, source Owner */ }
#[test]
fn a_season_answer_changes_the_plan() {
    assert!(Overrides { season: Some(3), ..Overrides::default() }.change_the_plan());
}
#[test]
fn a_plan_made_again_with_episode_roles_is_tv() {
    // earlier: a film plan with two ripped titles; answers: identity tv 900401, titles 0 -> Episodes{3,[1]},
    // 1 -> Episodes{3,[2]}: kind Tv, source Owner, both roles Episode(season Some(3)), suggested false, mode kept
}
#[test]
fn a_plan_made_again_with_film_roles_is_a_film() { /* earlier TV with three titles; Feature, Ignored, Ignored */ }
#[test]
fn a_plan_made_again_with_only_a_season_fills_the_titles_that_have_none() {
    // earlier TV plan, episodes mapped with season None; answers season 2: every episode season Some(2); kind kept
}
#[test]
fn a_plan_made_again_with_only_not_wanted_keeps_its_kind() {}
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core -- --test-threads=2`. Expected: fail to compile.
- [ ] **Step 3:** Implement. Update every caller of `disc_kind` and every match on `KindSource`.
- [ ] **Step 4:** Run the same command and `CARGO test -p lazymkv-dev -- --test-threads=2`. Expected: pass.
- [ ] **Step 5 (controller): the before and after run of design part 13 (T43-R25).** With `LAZYMKV_EVIDENCE` set,
  run `lazymkv-dev plan <slug>` for every recording of the evidence clone, saving each output under the scratchpad,
  once from a second worktree at `0b27b92` and once here; `diff -r` the two folders. Write every plan that changed
  into the ledger by its slug, with the reason. Expected: only unmapped TV plans whose order moved (Task 2). Any other
  change is a finding to fix before the commit.
- [ ] **Step 6:** Commit: `phase 4: the owner's identity gives the disc's kind, and a plan made again follows it`.

### Task 4: Review document v3 for a show (opus)

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`DOC_FORMAT` 34, `ONLY_DISCARD` 42 removed, the types 60-336, `build` 985,
  `doc_identity` 1160, `candidates` 930, `only_discard` 917 removed, `render` 1928, `identity_question` 1814)
- Create: `crates/core/src/review_tv.rs`; Modify: `crates/core/src/lib.rs` (`pub mod review_tv;`)
- Modify: `crates/engine/src/review_build.rs:86`, `crates/engine/src/owner.rs:1035`, `crates/dev/src/cmd/sheet.rs:108`
  and `:599` (they fill the new `DocInputs` fields with what they have: no sessions, `ReviewWith::default()`, the
  job's settings, and the record of the job's book or `tmdb-record.json`; Task 7 gives the engine the rest)
- Test: `review_doc.rs` and `review_tv.rs` test modules; `crates/ctl/src/review_cmd/tests.rs` (its doc builders gain
  the new fields)

**Interfaces:**
- Consumes: Task 1's `SuggestOrder`, `disc_format`, `in_order`, `suggest_order`; Task 2's `suggest_by_runtime`,
  `fits`; `tv::release`, `tv::find`; `naming::tv_path`; `kind::groups`, `kind::episode_length_groups`,
  `tv::without_play_all`.
- Produces, in `review_doc`:

```rust
pub const DOC_FORMAT: &str = "lazymkv review document v3";
pub const SEASON_ID: &str = "season";
pub enum ItemKind { Audio, Subtitle, Collision, Title, Episode }

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReviewWith {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<TmdbIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
}

pub struct ReviewDoc { /* as now, without only_discard */ pub tv: bool, pub show: Option<DocShow>,
    /// Titles of the scan that fit the sheet's kind and were not ripped (Z4-9, Z4-35, T43-R23).
    pub not_ripped: u32 }
pub struct DocIdentity { /* as now */ pub default: Option<usize> }          // an index into `candidates` (Z4-7)
pub struct IdentityCandidate { /* as now */ pub last_filed: bool }
pub struct Point { /* as now */ pub group: Vec<String> }                     // filled by Task 6
pub struct DocTitle { /* as now */ pub episode: Option<EpisodeLine> }

pub struct DocShow {
    pub season: Option<u32>,
    pub season_from: SeasonFrom,
    /// TMDb's episodes of `season`; empty when they are not in hand.
    pub listed: Vec<DocEpisode>,
    /// Sentence 13 when TMDb did not answer.
    pub tmdb_missing: Option<String>,
    pub order: SuggestOrder,
    pub start: u32,
    /// The highest episode another disc holds in the session, None when no earlier disc is known.
    pub after: Option<u32>,
    pub play_from: Option<String>,
    pub naming: Option<DocNaming>,
}
pub enum SeasonFrom { Name, Session, Discdb, Answer, Unknown }             // snake_case
pub struct DocEpisode { pub number: u32, pub name: Option<String>, pub minutes: Option<u32> }
pub struct DocNaming { pub root: String, pub title: String, pub year: Option<i32>, pub tmdb: i64,
    pub jellyfin10_compat: bool }
pub struct EpisodeLine {
    pub season: Option<u32>,
    /// What stands, else the sheet's suggestion; empty when there is neither.
    pub episodes: Vec<u32>,
    pub suggested: bool,
    pub fits: Option<bool>,
    pub file: Option<String>,
}

pub struct DocInputs<'a> { /* as now, and: */
    pub with: ReviewWith,
    /// The record of the identity the sheet is built for, with its seasons, when it is in hand.
    pub tmdb: Option<&'a TmdbRecord>,
    pub tmdb_missing: Option<&'a str>,
    pub sessions: &'a [SeasonSession],
    /// Show IDs by their newest session file, newest first (T43-R10).
    pub session_order: &'a [i64],
    pub settings: &'a Settings,
}
```

  Every new field of a serialised type has `#[serde(default)]` and is skipped when empty, as `tv` is today.
- Produces, in `review_tv`:

```rust
/// T43-R6.
pub fn sheet_kind(plan: &Plan, with: &ReviewWith) -> Kind;
/// The show block and one line per ripped title, for a sheet whose kind is TV.
pub fn show_block(inputs: &DocInputs<'_>, plan: &Plan) -> (DocShow, BTreeMap<String, EpisodeLine>);
/// The file a title would be filed as (T43-R21), through naming::tv_path; None with no naming or no season.
pub fn episode_path(show: &DocShow, season: Option<u32>, episodes: &[u32]) -> Option<String>;
/// Sentence 11 for one title.
pub fn episode_row(title: &DocTitle, show: &DocShow) -> String;
```

**How `show_block` makes the lines (design 8.3, Z4-3).** The season is `with.season`, else the season the plan's
episodes hold, else the disc name's, else the single open session's (`tv::find`), else none; `season_from` says which.
A ripped title whose planned role is an episode that is not `suggested` keeps its numbers: they stand. Every other
ripped title of episode length is suggested: the groups are `kind::groups` over the ripped titles' numbers, in
`in_order(.., suggest_order(disc_format(disc)))`; the sessions are `tv::release(inputs.sessions, fingerprint)`; the
session is `tv::find` for the show and season; the start is its next free episode, or 1; numbers that stand on this
sheet are skipped like a session's. A ripped title that is not of episode length gets an empty line. `fits` is
`tv::fits` over the line's episodes in `listed`. `file` is `episode_path`. With a film's sheet (`sheet_kind` is a
film) there is no show block, and the titles point is a film's, on whatever plan. The document's `not_ripped` is, on a
show's sheet, the episode-length groups of the whole scan (after `without_play_all` off a DVD) none of whose titles
was ripped; on a film's sheet for a TV plan, the groups of `kind::candidate_filter` longer than episode length, or
dropped as a play-all, none of whose titles was ripped; else 0.

**The default show (Z4-7).** In `candidates`: a show whose ID is in `session_order` moves to the front (of several,
the earliest in `session_order`), gets `last_filed`, and `DocIdentity.default` is its index. The identity point is
answerable on every plan.

- [ ] **Step 1: Write the failing tests** (in `review_tv.rs` unless said)

```rust
#[test]
fn the_format_is_v3() { assert_eq!(DOC_FORMAT, "lazymkv review document v3"); }           // review_doc.rs
#[test]
fn the_sheet_of_an_unknown_tv_disc_is_the_designs_example() {
    // render(build(..)) for seven ripped titles, the season from the name, a session ending at episode 11,
    // TMDb's season in hand: equals a literal sheet made of sentences 1, 2, 3, 5 to 12 and 18, with the
    // design's 8.1 numbers (44:10 -> episodes 12-13; 27:15 against 22 min -> "length does not fit")
}
#[test]
fn suggestions_are_made_from_the_sessions_given_not_the_plans() {
    // the plan suggests episodes 1, 2, 3; inputs.sessions holds 1 to 3 from another fingerprint:
    // the lines show 4, 5, 6 and start == 4, after == Some(3)
}
#[test]
fn the_discs_own_entries_in_a_session_are_left_out() {
    // the session holds 1 to 3 under this job's fingerprint: the lines show 1, 2, 3
}
#[test]
fn a_number_that_stands_is_kept_and_skipped_by_the_suggestions() {
    // title 0 planned as episode 2 (not suggested), titles 1 and 2 suggested: lines 2, 1, 3
}
#[test]
fn with_no_earlier_disc_the_sheet_starts_at_1_and_says_so() { /* after == None; render has sentence 8's second form */ }
#[test]
fn a_season_given_with_the_request_is_the_sheets_season() { /* with.season = Some(2): season_from Answer */ }
#[test]
fn the_season_says_where_it_came_from() { /* Name, Session, Discdb, Unknown: one case each, sentence 6 */ }
#[test]
fn without_tmdbs_season_the_lines_show_lengths_and_numbers_only() {
    // tmdb None, tmdb_missing Some(..): listed empty, fits None on every line, render has sentence 13
}
#[test]
fn a_show_with_a_stored_session_is_first_and_the_default() {
    // search: film 1, show 900402, show 900401; session_order [900401]: candidates[0] is 900401 with last_filed,
    // default == Some(0); with session_order [900402, 900401] the first is 900402
}
#[test]
fn a_sheet_built_for_a_film_on_a_tv_plan_offers_film_roles() {
    // plan Tv with three ripped titles, with.identity a film: doc.tv false, show None, three items of kind Title
    // whose answers are feature, cut, not_wanted; with a 130-minute title in the scan that was not ripped,
    // not_ripped == 1 and render has sentence 16
}
#[test]
fn a_sheet_built_for_a_show_on_a_film_plan_offers_episodes_and_counts_what_was_not_ripped() {
    // film plan, one 88-minute title ripped, scan lists three more 44-minute titles, with.identity a show:
    // doc.tv true, one item of kind Episode, doc.not_ripped == 3, render has sentence 15
}
#[test]
fn a_tv_job_with_no_shows_folder_has_no_file_names_and_says_why() { /* naming None; sentence 28's first form */ }
#[test]
fn the_identity_point_of_a_tv_job_can_be_answered() { /* answerable true on a mapped TV plan with --all */ }
#[test]
fn a_film_document_is_as_before_but_for_its_format() {
    // each existing film golden of review_doc.rs: unchanged text; the JSON differs in `format` only
}
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core review -- --test-threads=2`. Expected: fail to compile.
- [ ] **Step 3:** Implement the types, `review_tv`, and `build` and `render` for a show's sheet. Remove
  `only_discard`, `ONLY_DISCARD` and their tests. Update the three `DocInputs` builders and the `lazymkvctl` test
  builders so the workspace compiles; `lazymkvctl`'s own `only_discard()` branch goes with the field.
- [ ] **Step 4:** Run `CARGO test -p lazymkv-core -p lazymkv-ctl -p lazymkv-dev -p lazymkv-engine -- --test-threads=2`.
  Expected: pass, but for the engine and whole-job tests that pinned a TV refusal; list those in the ledger for
  Tasks 5 and 7 and mark none as ignored.
- [ ] **Step 5:** Commit: `phase 4: review document v3 holds a show, its season and one line per title`.

### Task 5: The answers and the checks (opus)

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`identity_of` 1337, `answers_of` 1387, `check_titles` 1493, `check` 1593,
  `naming_every_title` 1662, `TV_IDENTITY` 1320 and `TV_PLAN_IDENTITY` 1323 removed), `crates/core/src/review_tv.rs`
- Test: both test modules

**Interfaces:**
- Consumes: Task 4's document.
- Produces, in `review_tv`:

```rust
/// T43-R7: "14", "12-13", "s2e5", "s0e3-4", "n", "not_wanted". `season` is the sheet's; a plain number with no
/// season is sentence 25. Anything else is sentence 26.
pub fn episode_answer(id: &str, word: &str, season: Option<u32>) -> Result<TitleRole, String>;
/// A whole number; 0 is the specials. Else sentence 10's third form.
pub fn season_answer(word: &str) -> Result<u32, String>;
/// Sentence 14, once for each answered episode that `show.listed` does not hold; empty when `listed` is empty.
pub fn unlisted_notes(show: &DocShow, titles: &[TitleOverrideEntry]) -> Vec<String>;
/// Design 8.6 for a show's sheet: sentences 20 to 23. Called by `check`.
pub fn check_episodes(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), String>;
```

  `answers_of` reads `identity=tv <id>` and a show's list number, `season=<n>` into `Overrides.season`, and
  `<key> episode=<word>` through `episode_answer` with the season of the answers, else the sheet's. On a show's sheet
  with one episode answered, `naming_every_title` gives each other ripped title the line it shows; a title that shows
  nothing is sentence 20. `check` on a show's sheet: a film role is sentence 23; two titles naming one (season,
  episode) are sentence 21; an identity whose kind is not the sheet's kind is sentence 23's other form; a mix is
  sentence 22. `check` with no answer at all on a show's sheet where a wanted title's line is suggested or empty is
  sentence 24 (T43-R12); where every wanted title's numbers stand it passes.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn an_episode_answer_reads_each_form() {
    let role = |word, season| episode_answer("t00-00801 episode", word, season);
    assert_eq!(role("14", Some(3)), Ok(TitleRole::Episodes { season: 3, episodes: vec![14] }));
    assert_eq!(role("12-13", Some(3)), Ok(TitleRole::Episodes { season: 3, episodes: vec![12, 13] }));
    assert_eq!(role("s2e5", Some(3)), Ok(TitleRole::Episodes { season: 2, episodes: vec![5] }));
    assert_eq!(role("S0E3-4", None), Ok(TitleRole::Episodes { season: 0, episodes: vec![3, 4] }));
    assert_eq!(role("n", None), Ok(TitleRole::Ignored));
    assert_eq!(role("not_wanted", None), Ok(TitleRole::Ignored));
}
#[test]
fn a_number_with_no_season_is_refused_with_the_way_to_give_one() { /* sentence 25, exact text */ }
#[test]
fn anything_else_is_not_an_episode_answer() { /* "1x4", "13-12", "0", "", "s2", "e5": sentence 26 */ }
#[test]
fn season_0_is_the_specials_and_a_word_is_refused() {}
#[test]
fn a_tv_identity_and_a_shows_list_number_are_taken() { /* identity=tv 900401; identity=1 on a list led by a show */ }
#[test]
fn a_season_answer_alone_is_taken() { /* season=2 -> Overrides.season == Some(2); check passes on a mapped disc */ }
#[test]
fn one_answered_episode_names_every_title_as_shown() {
    // lines 12-13, 14, 15; the answer names title 1 as 16: titles hold [12,13], [16], [15], each with season 3
}
#[test]
fn a_title_with_nothing_shown_must_be_answered() { /* sentence 20 */ }
#[test]
fn two_titles_naming_one_episode_are_refused() { /* sentence 21; also when one of the two is a range that holds it */ }
#[test]
fn the_same_number_in_two_seasons_is_two_episodes() { /* s1e5 and s2e5 pass */ }
#[test]
fn film_roles_on_a_shows_sheet_and_episodes_on_a_films_are_refused() { /* sentence 23, both forms */ }
#[test]
fn a_mix_of_film_roles_and_episodes_is_refused() { /* sentence 22 */ }
#[test]
fn approve_as_it_stands_is_refused_while_an_episode_has_no_number() { /* check(doc, &default) == sentence 24 */ }
#[test]
fn approve_as_it_stands_passes_when_every_number_stands() { /* an episode_unlisted hold */ }
#[test]
fn an_episode_tmdb_does_not_list_is_noted_before_filing() { /* unlisted_notes: sentence 14, exact text */ }
#[test]
fn the_answers_of_a_film_sheet_are_read_as_before() { /* the existing answers_of and check tests, unchanged */ }
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core review -- --test-threads=2`. Expected: the new tests fail.
- [ ] **Step 3:** Implement. Remove the two TV identity constants, the season refusal and their tests.
- [ ] **Step 4:** Run `CARGO test -p lazymkv-core -- --test-threads=2`. Expected: pass.
- [ ] **Step 5:** Commit: `phase 4: a show, a season and episode numbers are answers, with design 8.6's checks`.

### Task 6: One track answer for like episodes (opus)

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`build`, where audio and subtitle points are made; `render`; `question`
  1799; `answers_of`), `crates/core/src/review_tv.rs`
- Test: both test modules

**Interfaces:**
- Consumes: Task 4's `Point.group`; `remembered::signature`.
- Produces, in `review_tv`:

```rust
pub const EACH_LETTER: &str = "e";
/// T43-R19: the audio and subtitle points of a show's sheet folded into groups. Not called when `all`.
pub fn group_tracks(points: Vec<Point>, titles: &[DocTitle], disc: &Disc) -> Vec<Point>;
/// The items of `key` that stand at the positions of `point`'s items: (the first title's item ID, this title's).
pub fn group_items(doc: &ReviewDoc, point: &Point, key: &str) -> Vec<(String, String)>;
/// T43-R19 for the one-line form: an answer to an item of a group's first title, repeated for every other title of
/// the group that has no answer of its own at that position.
pub fn expand_groups(doc: &ReviewDoc, words: &[(String, String)]) -> Vec<(String, String)>;
```

  A grouped point keeps the first title's `title_key`, `items`, `reasons` and evidence, lists every covered key in
  `group` (first title first, in the order of their episodes), and its sentence is sentence 19. `answers_of` runs
  `expand_groups` first.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn titles_with_the_same_tracks_and_verdicts_are_one_group() {
    // three episode titles, each with two English subtitle tracks held as subtitle_ambiguous:
    // one Subtitles point, group == the three keys, items == the first title's two; sentence 19
}
#[test]
fn a_title_with_another_track_is_its_own_group() { /* the third title has a third stream: two points */ }
#[test]
fn a_title_with_another_verdict_is_its_own_group() { /* same streams, one track stands as commentary on one title */ }
#[test]
fn audio_and_subtitle_points_are_grouped_apart() {}
#[test]
fn a_films_points_and_a_one_title_group_have_no_group() { /* group is empty and the sentence is as before */ }
#[test]
fn with_all_nothing_is_grouped() {}
#[test]
fn a_groups_answer_reaches_each_title_by_position_when_stream_numbers_differ() {
    // title A's subtitle streams are 4 and 5, title B's are 6 and 7, same signatures:
    // [("tA sub 5", "sdh")] expands to that and ("tB sub 7", "sdh")
}
#[test]
fn an_answer_to_another_title_of_the_group_is_that_titles_alone() {
    // [("tA sub 5", "sdh"), ("tB sub 7", "drop")] stays as it is
}
#[test]
fn the_question_of_a_grouped_item_offers_each_title_by_itself() { /* question() ends with "e each title by itself" */ }
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core review -- --test-threads=2`. Expected: fail to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `CARGO test -p lazymkv-core -- --test-threads=2`. Expected: pass.
- [ ] **Step 5:** Commit: `phase 4: titles with the same tracks and verdicts share one track point`.

### Task 7: The engine builds the sheet for a show and takes its approval (opus)

**Files:**
- Modify: `crates/core/src/ipc.rs` (`Request::Review` 157, `ReviewDocPayload` 248, `decode_request` 337, the parse
  tests near 800)
- Modify: `crates/engine/src/identity.rs` (`spawn_fetch` 68, `fetch` 83, `save_record` 105, `take_record` 131)
- Modify: `crates/engine/src/review_build.rs` (`spawn_review` 46, `build_review` 80, `inputs` 86)
- Modify: `crates/engine/src/owner.rs` (`local_doc` 1027, `read_answers` 1055, `kept_or_discarded` 1015, the `Owner`
  struct 1579, `PendingRefile` 1549, `review` 3462, `on_request` 3968, `approval` 4683, `fetch_identity` 4732,
  `identity_fetched` 4757, `take_approval` 4784, `delete_job_data` 4468, `Msg::ReviewBuilt`)
- Modify: `crates/engine/src/store.rs` (beside `sessions` 299), `crates/engine/src/ipc_server.rs:181`
  (`not_answered_yet` goes if nothing else uses it)
- Test: the files' test modules; `crates/fake-tools/tests/engine_tv_sheet.rs` (created here, grown in Tasks 8, 9, 11)
- Modify: `crates/engine/src/testkit.rs` (one helper), `crates/fake-tools/tests/engine_unsure.rs`,
  `crates/fake-tools/tests/engine_tv.rs` (the tests that pinned a refusal this pull request lifts)
- Create: `corpus/scenarios/tv-unknown-season/` (`http.json`, `tmdb-search-show.json`)

**Interfaces:**
- Consumes: Tasks 3 to 6.
- Produces:

```rust
// core::ipc
Request::Review { job: String, all: bool, with: ReviewWith }      // payload keys `identity` and `season`, optional

// engine::identity
pub(crate) struct Fetched {
    pub identity: TmdbIdentity,
    pub files: Vec<SavedFile>,
    pub record: TmdbRecord,
    /// Each season asked, with its status: 200 merged, 404 not there.
    pub seasons: Vec<(u32, u16)>,
}
pub(crate) fn fetch(http: &dyn HttpTransport, token: Option<&str>, identity: TmdbIdentity, seasons: Seasons,
    today: &str) -> Result<Fetched, String>;                        // Err is sentence 27
pub(crate) fn spawn_fetch(http: Arc<dyn HttpTransport>, token: Option<String>, identity: TmdbIdentity,
    seasons: Seasons, today: String, reply: impl FnOnce(Result<Fetched, String>) + Send + 'static) -> JoinHandle<()>;
pub(crate) fn save_record(job_dir: &Path, fetched: &Fetched) -> Result<(), String>;   // writes `season-<n> <status>`
pub(crate) fn take_record(job_dir: &Path, fetched: &Fetched, lookups: &Mutex<LookupBook>, today: &str)
    -> Result<(), String>;

// engine::review_build
pub(crate) struct ReviewJob {
    pub context: JobContext, pub with: ReviewWith, pub all: bool,
    pub sessions: Vec<SeasonSession>, pub session_order: Vec<i64>,
    pub held: Option<Fetched>, pub http: Arc<dyn HttpTransport>, pub token: Option<String>, pub today: String,
}
pub(crate) struct Built { pub doc: Result<ReviewDoc, String>, pub fetched: Option<Fetched> }
pub(crate) fn spawn_review(job: ReviewJob, shares: Arc<dyn ShareConnector>, now_unix: u64,
    reply: impl FnOnce(Built) + Send + 'static) -> JoinHandle<()>;

// engine::store
/// Show IDs by the modified time of their newest session file, newest first; ties by file name (T43-R10).
pub(crate) fn session_order(&self) -> Vec<i64>;

// engine::testkit
/// Records a TheDiscDB miss for a synthetic disc: its dischash and discid URLs answer 404 and its name's searches
/// answer `search_body`.
pub fn miss_disc(&self, disc: &str, search_body: &str);
```

**What the worker does (Z4-31, T43-R14, T43-R22).** The identity the sheet is for is `with.identity`, else the plan's.
The season is `with.season`, else as `show_block` finds it. With neither key in the request nothing is fetched. With
one, the worker uses the job's lookup book when it holds that identity's record and that season, else `held` when it
does, else it calls `fetch` with `Seasons::Chain { season, plan: plan_seasons(&plan) }` (`Seasons::None` for a film).
A fetch that fails gives a document with `tmdb_missing`, not an error. The owner thread reads the stored sessions and
`session_order` from its own data folder when it hands the job over, and on `Msg::ReviewBuilt` keeps `fetched` in
`shown: BTreeMap<String, Fetched>`, replacing the job's earlier one. Nothing is written to the job folder.

**What an approval does (design 8.6, T43-R13).** `read_answers` no longer refuses a season. `approval` builds
`local_doc` with `ReviewWith { identity: answers.identity, season: answers.season }` and the record in hand (the book's
or `shown`'s), so `check` runs against the sheet the answers are for. With no answer at all it runs `check` as today,
which now gives sentence 24. An approval needs a fetch when its identity's record is not in hand, or a season its
answers name is not: it then goes the way an identity answer goes today (`answering`, `spawn_fetch`,
`Msg::IdentityFetched`) with the seasons named, and is refused with sentence 27 when TMDb does not reply.
`take_approval` saves the record with `take_record` before `review.json`, from the fetch or from `shown`, and drops the
job's `shown` entry. `delete_job_data` drops it too. A fix-after goes the same way: `PendingRefile.files` becomes a
`Fetched`.

- [ ] **Step 1: Write the failing unit tests**

```rust
// core::ipc
#[test]
fn review_takes_an_identity_and_a_season() {
    // {"job":"j","identity":{"kind":"tv","id":900401},"season":3} -> with == ReviewWith { tv 900401, Some(3) }
    // {"job":"j"} -> ReviewWith::default(); {"job":"j","identity":"x"} -> "the review payload does not fit: ..."
}
// engine::identity
#[test]
fn a_saved_show_record_lists_its_seasons_in_the_status_file() {
    // Fetched { tv 900401, seasons [(3, 200), (9, 404)] }: lookup-status.txt holds "tmdb tv/900401 200",
    // "season-3 200", "season-9 404", and no season line of the record it replaced
}
#[test]
fn a_season_tmdb_does_not_answer_for_is_sentence_27() {}
// engine::store
#[test]
fn shows_are_ordered_by_their_newest_session_file() {}
```

- [ ] **Step 2: Write the failing whole-job tests in `engine_tv_sheet.rs`**

  The harness: `Harness::with_shows` over `["movie-direct", "tv-mapped-season", "tv-unknown-season"]`. The new folder
  answers the disc's dischash and discid with 404 and its name's search with one show (the `tv 900201` of
  `tv-mapped-season`) and one film; the show's record and season 1 are answered by the test, as `answer_show` does in
  `engine_tv.rs`. First confirm in a scratch test that this job is planned as TV and held with `tv_unmapped`, its
  three episode-length titles ripped. If the plan comes out a film, give the folder a `disc.json` whose label ends in
  a season marker, and write that into the ledger.

```rust
#[test]
fn a_sheet_asked_for_a_show_is_built_for_it_and_saves_nothing() {
    // review {job, identity: tv 900201, season: 1}: doc.tv, show.season == Some(1), three lines with TMDb's names;
    // the job folder's files are byte for byte what they were; a second ask sends no TMDb request
}
#[test]
fn with_tmdb_down_the_sheet_says_so_and_shows_lengths_only() { /* tmdb_missing is sentence 13; no error reply */ }
#[test]
fn a_sheet_asked_with_nothing_fetches_nothing() { /* T43-R22: no request after the job was held */ }
#[test]
fn an_unknown_tv_disc_is_answered_and_filed() {
    // review_action approve with identity tv 900201 and titles Episodes{1,[1]}, {1,[2,3]}, {1,[4]}:
    // Filed; the Shows folder holds the three files of engine_tv.rs's mapped test; review.json holds the answers;
    // lookup-status.txt has "season-1 200"; the stored session holds episodes 1 to 4 under this fingerprint
}
#[test]
fn an_approval_naming_a_show_not_in_hand_fetches_it_first() { /* no review before it: the record URL is asked once */ }
#[test]
fn an_approval_whose_show_tmdb_does_not_answer_for_is_refused_and_nothing_is_saved() { /* sentence 27 */ }
#[test]
fn an_approval_after_a_restart_fetches_the_show_again() { /* review, h.restart(), approve: Filed */ }
#[test]
fn an_approval_after_a_restart_with_tmdb_down_is_refused_and_nothing_is_saved() {}
#[test]
fn an_approval_naming_another_season_fetches_that_season() { /* one title as s2e1: the season 2 URL is asked */ }
#[test]
fn approve_is_refused_while_an_episode_has_no_number() { /* approve with no overrides: sentence 24; still held */ }
#[test]
fn a_season_answer_alone_files_a_mapped_disc_whose_season_was_not_known() {}
#[test]
fn two_titles_given_one_episode_are_refused_by_the_engine() { /* sentence 21; nothing saved */ }
#[test]
fn a_tv_job_with_no_shows_folder_is_held_again_and_says_so() {
    // Harness::new (no tv_root), the same answers: NeedsReview again; the sheet's episodes point holds sentence 28
}
#[test]
fn a_restart_between_the_approval_and_the_decision_files_the_same_episodes() {}
```

  In `engine_unsure.rs`, `a_tv_identity_is_refused_before_tmdb_is_asked` and
  `an_unmapped_tv_job_refuses_an_approval_and_keeps_its_rips` pinned refusals that are lifted: each is rewritten to
  what now happens (the show is fetched; `approve` gets sentence 24 and the rips stay) and keeps its place.

- [ ] **Step 3:** Run `CARGO test -p lazymkv-core ipc`, `CARGO test -p lazymkv-engine -- --test-threads=2` and
  `CARGO test -p fake-tools --test engine_tv_sheet -- --test-threads=2`. Expected: fail to compile.
- [ ] **Step 4:** Implement, the unit level first.
- [ ] **Step 5:** Run Step 3's commands and
  `CARGO test -p fake-tools --test engine_tv --test engine_unsure --test engine_review --test engine_refile --
  --test-threads=2`.
  Expected: pass.
- [ ] **Step 6:** Commit: `phase 4: the engine builds a show's sheet on request and files what the owner answers`.

### Task 8: Discard and remember the show or the film (sonnet)

**Files:**
- Modify: `crates/core/src/ipc.rs` (`Request::Discard` 117, `decode_request`; a payload struct beside `JobPayload`)
- Modify: `crates/engine/src/owner.rs` (`discard` 4444, `on_request`), `crates/engine/src/store.rs` (`remembered_file`
  728, if it refuses a file with no title)
- Test: `crates/core/src/ipc.rs`, `crates/engine/src/store.rs`, `crates/fake-tools/tests/engine_tv_sheet.rs`
- Create: `corpus/scenarios/movie-direct-episodes/` (`scan.txt`, `makemkvcon64.json`, rip files: the film disc's scan
  with one 118-minute title and three 44-minute titles)

**Interfaces:**
- Produces: `Request::Discard { job: String, remember: Option<TmdbIdentity> }`;
  `Owner::discard(&mut self, job_id: &str, remember: Option<TmdbIdentity>) -> Result<Value, String>`. With
  `remember`: a job that is not `NeedsReview` is refused with sentence 29; the file
  `Remembered { fingerprint, tmdb, titles: vec![] }` is written with `Store::write_remembered` before the discard, and
  a write that fails refuses the discard with its error (T43-R17, T43-R18).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn discard_takes_an_identity_to_remember() { /* ipc: {"job":"j","remember":{"kind":"tv","id":900401}} */ }
#[test]
fn a_remembered_file_with_no_title_reads_back() { /* store: write_remembered then remembered(): equal */ }
#[test]
fn a_job_discarded_with_its_show_remembered_is_planned_as_tv() {
    // ["movie-direct", "movie-direct-episodes"]: planned as a film, the long title ripped, held (the test holds it
    // with an unknown identity); discard with remember tv 900201; the same disc is put in again:
    // plan.kind Tv with source Owner, the three 44-minute titles ripped, held with tv_unmapped,
    // plan.identity.tmdb == tv 900201
}
#[test]
fn a_tv_job_discarded_with_a_film_remembered_is_planned_as_a_film() { /* the unknown TV disc of Task 7 */ }
#[test]
fn a_filed_job_cannot_be_discarded_with_an_identity() { /* sentence 29; the job stays Filed */ }
#[test]
fn a_discard_without_an_identity_is_as_before() { /* no remembered file is written */ }
#[test]
fn a_remembered_file_that_cannot_be_written_refuses_the_discard() { /* the job stays held */ }
```

- [ ] **Step 2:** Run `CARGO test -p lazymkv-core ipc`, `CARGO test -p lazymkv-engine store` and
  `CARGO test -p fake-tools --test engine_tv_sheet -- --test-threads=2`. Expected: the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the same commands. Expected: pass.
- [ ] **Step 5:** Commit: `phase 4: a held job can be discarded with its show or film remembered`.

### Task 9: Fix-after on a filed TV job, and the folders it empties (opus)

**Files:**
- Modify: `crates/engine/src/file_phase.rs` (`settle_earlier` 1131, `settle_unwanted` 1159, the doc comments at 1129
  and 1158 that say a folder stays)
- Modify: `crates/engine/src/steps.rs` (`settle_earlier` 3794, `settle_not_wanted` 3859)
- Modify: `crates/engine/src/owner.rs` (`refile_answers` 4871, `save_refile` 4961, if Task 7 left either film-only)
- Test: `crates/engine/src/file_phase.rs`, `crates/fake-tools/tests/engine_tv_sheet.rs`

**Interfaces:**
- Produces, in `file_phase`:

```rust
/// Z4-16, T43-R20: after the job's own file `old` was deleted, removes `old`'s folder and then the folder above it
/// with `fs::remove_dir`, each only while it is strictly below `root`. Stops at the first folder that is not removed.
/// Returns the folders removed and, for an error other than a folder that holds something or is gone, its text.
pub(crate) fn remove_emptied(old: &Path, root: &Path) -> (Vec<PathBuf>, Option<String>);
```

  It is called where `settle_unwanted` has deleted a file, for a moved title and for a title no longer wanted, with
  the library root the old file is under (the Movies root for a film's file, the Shows root for an episode's, whatever
  the job's kind is now). Paths are compared as paths (`settings::same_path`), not as text. Each removed folder is
  sentence 30 in `job.log`.

- [ ] **Step 1: Write the failing unit tests in `file_phase.rs`** (each on a scratch folder)

```rust
#[test]
fn a_season_folder_left_empty_is_removed_and_the_show_folder_after_it() {}
#[test]
fn a_folder_that_holds_another_file_stays() { /* another episode in the season: nothing removed, no error text */ }
#[test]
fn a_show_folder_that_holds_another_season_stays() { /* the season folder goes, the show folder stays */ }
#[test]
fn the_library_root_is_never_removed() { /* old directly under root, and old one folder below an empty root */ }
#[test]
fn a_root_written_in_another_case_is_still_the_root() { /* and one with a trailing separator */ }
#[test]
fn a_path_that_is_not_below_the_root_removes_nothing() {}
#[test]
fn at_most_two_folders_are_removed() { /* root/a/b/c/old with a, b, c empty: c and b go, a stays */ }
```

- [ ] **Step 2: Write the failing whole-job tests in `engine_tv_sheet.rs`** (each starts from Task 7's filed job)

```rust
#[test]
fn a_fix_after_changes_an_episode_number_and_the_file_moves() {
    // refinalise: title 2 from Episodes{1,[4]} to Episodes{1,[5]}: Filed; S01E05 exists, S01E04 does not;
    // job.log names the deleted earlier file; the stored session holds 1, 2, 3, 5 for this disc
}
#[test]
fn a_fix_after_that_moves_every_episode_to_another_season_removes_the_empty_season_folder() {
    // season answer 2 with the season-2 URL answered: "Season 01" is gone, "Season 02" holds three files,
    // job.log holds sentence 30 for "Season 01"; the show folder stays
}
#[test]
fn a_fix_after_that_gives_the_job_another_show_removes_the_old_show_folder() {}
#[test]
fn two_episodes_trade_numbers_and_no_file_is_lost() {
    // titles 0 and 2 trade episodes 1 and 4: both files exist afterwards and each holds the other title's bytes
}
#[test]
fn a_filed_episode_marked_not_wanted_has_its_file_deleted() {}
#[test]
fn a_filed_tv_job_is_given_a_film_and_its_file_moves_to_the_films_folder() {
    // identity a film, titles Feature, Ignored, Ignored: one file under Movies; the show folder is removed
}
#[test]
fn a_filed_film_is_given_a_show_and_its_file_moves_to_the_shows_folder() { /* the film's folder is removed */ }
#[test]
fn a_track_answer_on_one_filed_episode_refiles_that_title_only() {}
```

- [ ] **Step 3:** Run `CARGO test -p lazymkv-engine file_phase` and
  `CARGO test -p fake-tools --test engine_tv_sheet -- --test-threads=2`. Expected: the new tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** Run Step 3's commands and
  `CARGO test -p fake-tools --test engine_refile --test engine_unsure -- --test-threads=2`. Expected: pass. A film
  test that listed a folder left empty after a move now finds it removed: update it and name it in the ledger.
- [ ] **Step 6:** Commit: `phase 4: a filed TV job can be changed, and a folder its old file emptied is removed`.

### Task 10: `lazymkvctl` asks the show, the season and the episodes (opus)

**Files:**
- Modify: `crates/ctl/src/review_cmd/mod.rs` (`run`, `Session`, the constants), `guided.rs` (`questions`, `ask_item`,
  `ask_file_it`), `identity.rs` (`ask_identity`, `TV_ROW` removed), `one_line.rs` (`one_line`, `print_answers`),
  `discard.rs`
- Create: `crates/ctl/src/review_cmd/episodes.rs` (the season question, the episode lines, a group's questions)
- Modify: `crates/ctl/src/engine_cmds.rs` (`ENGINE_COMMANDS`: `discard JOB [--yes] [--remember "KIND ID"]`),
  `crates/core/src/review_doc.rs` (`identity_question` takes the default: sentence 4)
- Test: `crates/ctl/src/review_cmd/tests.rs`, `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Consumes: Tasks 4 to 8 (`ReviewWith`, `DocShow`, `EpisodeLine`, `episode_answer`, `season_answer`, `episode_path`,
  `unlisted_notes`, `group_items`, `EACH_LETTER`, the `review` and `discard` payloads).
- Produces: no new public item; the behaviour below.

**The guided flow.** After the first document: if its identity point is open, or `--all` is given, ask the identity
(sentence 4; Enter takes `default` when there is one). If the sheet is then a show's and its episodes point is open,
ask the season (sentence 10; Enter takes the sheet's). If either answer differs from what the document was built for,
ask `review` again with `identity` and `season` and go on with the new document; an error reply prints and ends with
exit 1. Then the episodes point: its sentences, then each title's row (sentence 11) one at a time, reading Enter, a
number, a range, `s2e5` or `n` through `episode_answer`; a wrong answer prints its sentence and asks again. Then the
track points: a grouped point asks its questions once, and the letter `e` at its first question asks each title of
the group instead. Before the last question print each title's file (sentence 18, from `episode_path` over the
answers) and `unlisted_notes`. The last question offers `r` by T43-R23. `y` sends one `review_action` with the
identity, the season, one `Episodes` or `Ignored` role per ripped title (T43-R11) and the track answers, a group's
written out per title with `group_items`. `r` asks sentence 17's second question and, on `y`, sends `discard` with
`remember`. "Not yet" sends nothing.

**The one-line form.** `--answer identity="tv 900401"`, `--answer season=3` and `--answer "<key> episode=12-13"` are
read by `answers_of`. With `--yes` the request is the one the guided answers give. Without `--yes`, when an identity
or a season is among the answers, `review` is asked with them and the sheet for them is printed (design 8.2). The
line the guided flow prints for copying holds every answer in this form.
`lazymkvctl discard JOB --remember "tv 900401" [--yes]` sends the preview, asks, and sends `discard` with `remember`.

- [ ] **Step 1: Write the failing tests in `tests.rs`** (the fake peer; `tv_doc()` is a new builder: the design's
  example with three titles)

```rust
#[test]
fn the_show_and_the_season_are_asked_first_and_the_sheet_is_asked_again() {
    // stdin "2\n3\n\n\n\ny\n", the first doc with an open identity point and season 1 as it stands:
    // kinds == ["review", "review", "review_action"]; the second review's payload holds identity (row 2) and season 3
}
#[test]
fn enter_at_the_show_and_the_season_asks_the_sheet_once() { /* defaults equal to what the doc was built for */ }
#[test]
fn enter_on_every_line_sends_each_suggestion_as_an_episode_answer() {
    // titles == Episodes{3,[12,13]}, Episodes{3,[14]}, Episodes{3,[15]}; identity and season in the overrides
}
#[test]
fn a_typed_number_a_range_another_season_and_n_are_sent_as_typed() { /* "16\n12-13\ns2e5\n" and one "n" */ }
#[test]
fn a_wrong_episode_answer_is_asked_again() { /* "1x4\n14\n": sentence 26 once, then the next line */ }
#[test]
fn a_title_with_no_suggestion_has_no_enter() { /* Enter prints sentence 11's last form and asks again */ }
#[test]
fn the_files_and_an_unlisted_episode_are_shown_before_the_last_question() { /* sentences 18 and 14 in `out` */ }
#[test]
fn not_yet_sends_nothing() { /* kinds == ["review"] or ["review", "review"] */ }
#[test]
fn a_groups_answer_is_sent_for_every_title() { /* one answer typed; the request holds one entry per title */ }
#[test]
fn the_letter_e_asks_each_title() { /* "e\n" then one answer per title, each shown with its own evidence */ }
#[test]
fn the_one_line_form_sends_what_the_guided_answers_send() {
    // the line the guided run printed, run with --yes against the same doc: the review_action payloads are equal
}
#[test]
fn an_identity_answer_without_yes_prints_the_sheet_for_that_show() { /* kinds == ["review", "review"]; exit 0 */ }
#[test]
fn r_discards_the_job_and_remembers_the_show() { /* kinds end with "discard"; payload.remember == tv 900401 */ }
#[test]
fn r_is_not_offered_when_every_fitting_title_was_ripped() {}
#[test]
fn discard_with_remember_sends_the_identity() { /* discard JOB --remember "tv 900401" --yes */ }
#[test]
fn discard_with_a_remember_that_is_not_an_identity_is_a_usage_error() { /* exit 2, nothing sent */ }
#[test]
fn a_v2_document_is_not_read() { /* exit 4, sentence 33 */ }
#[test]
fn a_films_sheet_is_asked_and_answered_as_before() { /* the existing guided tests, unchanged but for sentence 4 */ }
```

- [ ] **Step 2:** In `ctl_engine.rs`, write `review_over_the_test_pipe_answers_a_tv_job`: Task 7's harness, the held
  job, `ctl_as(&h, &["review", id], b"\n\n\n\n\ny\n", true)`; exit 0, `out` ends with the accepted line, the job
  files the three files of Task 7, and `out` holds the same `Files as:` path the engine then filed (T43-R21).
- [ ] **Step 3:** Run `CARGO test -p lazymkv-ctl -- --test-threads=2` and
  `CARGO test -p fake-tools --test ctl_engine -- --test-threads=2`. Expected: the new tests fail.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** Run the same commands. Expected: pass.
- [ ] **Step 6:** Commit: `phase 4: lazymkvctl review asks the show, the season and each title's episode`.

### Task 11: Whole jobs on stand-ins (opus)

**Files:**
- Modify: `crates/fake-tools/tests/engine_tv_sheet.rs`, `crates/fake-tools/tests/ctl_engine.rs`
- Create: `corpus/scenarios/tv-unknown-season-d2/` only if `tv-mapped-season-d2` cannot be layered as it is
- Modify: the test that lists every scenario folder (`no_scenario_holds_a_clone_value`'s file), if it names them
- The replay test follows `a_tv_job_records_and_replays_with_its_sessions` (`engine_tv.rs:890`): `command-relay`
  layered last, `relayed(&h, &id, &["plan", "--job", &id])` and the same for `decide`, compared with `state.json`

**Interfaces:**
- Consumes: everything above; `Harness::miss_disc` for the second disc.

- [ ] **Step 1: Write the tests** (design part 14 item 3, and Review Focus 1 and 2)

```rust
#[test]
fn an_unknown_tv_disc_is_held_answered_and_filed() { /* Task 7's test, kept as the first of the six */ }
#[test]
fn the_next_discs_sheet_starts_at_the_next_episode() {
    // disc 1 filed with episodes 1 to 4; disc 2 on tok1 (tv-mapped-season-d2, missed by TheDiscDB) is held;
    // its sheet, asked with nothing: show.after == Some(4), start == 5, lines 5, 6-7, 8;
    // the identity list's first row is the show, with last_filed, and default == Some(0)
}
#[test]
fn the_second_disc_answered_with_enter_files_and_closes_the_session() { /* through ctl_as; eight episodes; closed */ }
#[test]
fn two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow() {
    // both held; disc 1's sheet shows 1 to 4, and so does disc 2's; disc 1 is approved;
    // disc 2's sheet, asked again, shows 5 to 8
}
#[test]
fn an_answer_that_changes_the_show_writes_the_new_shows_session_and_releases_the_old() {
    // a session of show A holds this disc's fingerprint from an earlier plan; the approval names show B:
    // B's session holds the episodes, A's no longer holds the fingerprint
}
#[test]
fn a_disc_planned_as_tv_is_answered_as_a_film_and_filed() {
    // the unknown TV disc; identity a film, titles Feature, Ignored, Ignored: one file under Movies, none under
    // Shows, no session holds the fingerprint, the plan made again has kind Movie and source Owner
}
#[test]
fn a_film_plan_answered_as_a_show_files_what_was_ripped() {
    // ["movie-direct", "movie-direct-episodes"]; identity a show, the ripped title as Episodes{1,[1,2]}:
    // one file under Shows; the document for the show had not_ripped == 3
}
#[test]
fn a_filed_tv_disc_put_in_again_files_by_itself_from_the_remembered_answers() { /* Z6: no command the second time */ }
#[test]
fn an_answered_tv_job_records_and_replays() { /* the relayed plan and decisions equal state.json's */ }
#[test]
fn an_answered_tv_job_runs_with_no_unrecorded_url() {}
```

- [ ] **Step 2:** Run `CARGO test -p fake-tools --test engine_tv_sheet --test ctl_engine -- --test-threads=2`.
  Expected: the tests that need nothing new pass; fix what the others find, in the task that owns the code, and write
  each finding into the ledger.
- [ ] **Step 3:** Run the whole run of Global Constraints. Expected: every test passes; write the count into the
  ledger beside Task 0's.
- [ ] **Step 4:** Commit: `phase 4: whole jobs for an unknown TV disc, its next disc, and both wrong kinds`.

### Task 12: Notes, the owner's reading, and the close (controller; sonnet for the documents)

**Files:**
- Modify: `docs/phase4/tv-on-the-sheet.md` (begun in Task 1)
- Modify: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (part 12's "as built" paragraph, as pull request 2
  added one), and `README.md` where it describes `review` and `discard`
- Check only: spec section 7 names the empty-folder deletion (pull request 1's amendment); if it does not, stop and
  tell the owner

- [ ] **Step 1:** Write the notes in the form of `docs/phase4/known-tv.md`: how to use it (the sheet printed from the
  stand-in job, the one-line forms, `discard --remember`), the measurement's counts and the order chosen, every
  ruling T43-R1 to T43-R25 with what was built, the execution rulings T43-E1 onward, every plan the before and after
  run found changed, "Known limits", and "What pull requests 4 and 5 take from this one" (the proposals of part 9 on a
  film's sheet for a TV plan, the kind's TMDb source, the copy-mode TV sheet, acceptance on real discs).
- [ ] **Step 2:** `scripts/phase0/check-names.sh` exits 0. Commit: `phase 4: notes on TV on the review sheet`.
- [ ] **Step 3:** Whole-branch review by a fresh opus reviewer, split by area (core, engine, `lazymkvctl`, tests),
  given this plan, the design and the diff, not this session's conclusions. Fix what it finds; one commit per round.
- [ ] **Step 4 (stop for the owner):** report the branch, the test counts and the open rulings; ask for the word to
  push and open the pull request (prerequisite 4). After the push, CI must be green on the three systems; a push
  cancels a running CI, so nothing more is pushed until it ends.
- [ ] **Step 5 (question 3 as recommended; the owner's word and hands, prerequisites 5 and 6):** build the branch on
  the mini PC, install it beside the running version, and ask the owner to put in one TV disc and run
  `lazymkvctl review` on the held job. Before any folder is deleted there, fetch the session's logs (the owner's rule
  of 2026-12-15). Correct the wording from what the owner says, with tests, as its own commit. The sheet's text is
  kept private; the notes record only that it was read and which sentences changed. Then the earlier version is put
  back, or the new one stays, as the owner says.
- [ ] **Step 6:** The owner merges. Nothing is merged by the controller.

## Not in this plan

- Part 9's proposals for cuts, part 10's TMDb source for the kind and part 11's TV plan in copy mode: pull request 4.
  A TV job held after a whole-disc copy keeps its sheet of pull request 2's time, but for the format.
- Acceptance on real discs (part 15.2): pull request 5.
- A show's number of seasons on the identity list (T43-R9), and any way to edit a stored session by hand beyond pull
  request 2's `sessions close` and `sessions forget`.
- Reading subtitle dialogue to tell episodes apart (the spec's later-features item 2).
