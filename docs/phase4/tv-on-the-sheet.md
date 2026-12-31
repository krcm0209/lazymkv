# Phase 4, pull request 3: TV on the review sheet

These are the notes of pull request 3 of phase 4, branch `claude/phase-4-tv-on-the-sheet`, pull request
krcm0209/lazymkv#74 (pushed and opened on 2026-12-17 on the owner's word, and squash-merged by the owner the same day
as main `617fa57`). It was cut at `69b6925` (the plan, on main
`0b27b92`) and its code head is `d3858ee`, the fix wave and its correction round that followed the whole-branch review
(`bfe9a1a`, Task 11's commit, is the one before it). `3fadb39` after it changes two tests only, for Windows (see
"Tests"). The design is `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), part 8 with part 10's
source 1, parts 12, 13, 14 item 3 and 15.1, and the plan is
`docs/superpowers/plans/2026-12-16-phase-4-pr3-tv-on-the-sheet.md` ("the plan"). These notes are written for the owner
and for whoever builds pull requests 4 and 5. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's own rulings are named T43-R1 to T43-R25, and the rulings made while the work ran are named T43-E1 to
T43-E63 (and P1 to P4, made before the first task). The work was recorded in a build ledger in the git-ignored folder
`.superpowers/sdd/2026-12-16-phase-4-pr3-tv-on-the-sheet/`; these notes carry everything of it that matters.

The owner answered the plan's three questions on 2026-12-16 with "Yes, as recommended" (they are under "The owner's
answers to the plan's questions"). None of the rulings T43-R1 to T43-R25 and T43-E1 to T43-E63 has been ruled on by
the owner in words.

## What this pull request delivers

An unknown TV disc, one that TheDiscDB does not map, is held with a sheet that names the show, the season and one
suggested episode per ripped title. The owner answers it, it files into the Shows folder, and the next disc of the
season starts at the next episode. A filed TV job can be changed afterwards, and a disc planned as the wrong kind can
be answered as the other. All of it is tested on stand-in discs only.

In more detail:

- **The order of the suggestions (design 8.3, Z4-4).** Measured on TheDiscDB's public series data, then fixed per disc
  format: a DVD keeps MakeMKV's title number, a Blu-ray and a UHD follow the playlist's file name. The sheet says which
  order it used, and a title whose length does not fit TMDb's running time carries a mark.
- **The kind follows the owner (design 8.4 and part 10, source 1).** The kind of an identity the owner answered or a
  remembered file holds is the disc's kind, before TheDiscDB's and before structure. A plan made again after an
  answer takes its kind from the answers.
- **Review document v3 (design 8.1, 8.2).** A show's sheet has the show on the identity point (answerable on every
  plan), the season with where it came from, one line per ripped title, the folder to play from, and a `Files as:`
  line. The sheet of a TV plan can no longer only be kept or discarded: `ONLY_DISCARD` and its refusals are gone.
- **The answers (design 8.3, 8.6).** A show (`identity=tv <id>`), a season, and an episode per title (a number, a
  range, `s2e5` for another season, or not wanted), with the design's checks.
- **One track answer for like episodes (design 8.5).** Titles whose tracks and verdicts are the same share one
  track point; the letter `e` asks each title by itself.
- **The engine builds a show's sheet on request (design 8.2).** The `review` request takes an identity and a
  season; the engine fetches the show's record and the season on a worker, keeps them in memory for the approval, and
  saves nothing until an approval is accepted. An approval is checked against a sheet built for its own answers, fetches
  what it names, and is refused when TMDb does not answer.
- **Discard with a show or a film remembered (design 8.4, 12; Z4-9, Z4-35).** `lazymkvctl discard JOB --remember "tv
  ID"` stores the identity for the disc with no title, so that the disc is planned as that show or film when it is put
  in again.
- **Fix-after on a filed TV job (design 8.7).** Any item of a filed TV job can be changed while its rip is kept. The
  new files are filed first and the old ones deleted after; a season or show folder that the job's own deletion left
  empty is then removed (Z4-16).
- **`lazymkvctl review`** asks the show and the season first, asks the engine for the sheet again with them, asks each
  title's line, and sends every accepted suggestion as an explicit episode answer. The one-line form gives the same
  request.
- **`lazymkv-dev episode-order`**, the command that made the measurement. It prints counts only.
- **Whole jobs on stand-ins.** 45 tests in `engine_tv_sheet.rs`, through the real engine on stand-in tools, and two
  over the test pipe in `ctl_engine.rs`. They hold the design's ending of this pull request (part 14 item 3): an
  unknown stand-in TV disc is held, answered and filed
  (`an_unknown_tv_disc_is_held_answered_and_filed`); the next disc's sheet starts at the next episode
  (`the_next_discs_sheet_starts_at_the_next_episode`); a fix-after changes an episode number and the file moves
  (`a_fix_after_changes_an_episode_number_and_the_file_moves`); a disc planned as TV is answered as a film and filed
  (`a_disc_planned_as_tv_is_answered_as_a_film_and_filed`). The fifth part, the owner's reading of one real sheet, was
  made on 2026-12-17, after the merge (see "The owner's reading of one real sheet" below).

What it does not deliver is under "What pull requests 4 and 5 take from this one": part 9's proposals on a film's
sheet for a TV plan, the kind's TMDb source (part 10), a TV plan in whole-disc copy mode (part 11), and acceptance on
real discs (part 15.2). The owner's reading of one real TV sheet (question 3) was made on 2026-12-17, after the merge,
and led to an extra pull request (see below).

### Task by task

Task 0 (the start) and Task 12 (these notes) make no code commit. The commits are listed by short hash and subject, from
`git log --oneline 69b6925..bfe9a1a`, and the fix wave after them. Each task and the fix wave is one commit, made by the
controller, with its fix rounds folded in (see "How the build was run"). All are signed.

- **Task 0, start.** The base was checked (`0b27b92` is the merge base with main) and a baseline whole run was made:
  5005 passed, 0 failed, 5 ignored, equal to pull request 2's head. TheDiscDB's data was fetched as a sparse partial
  clone of only `disc*.json` and `disc*.txt` under `data/series` at `b54d192`, outside the repository: 393 MB, 2781
  records, 2784 logs (T43-E1).
- **Task 1, the order of suggestions, measured.** `SuggestOrder`, `DiscFormat`, `disc_format`, `in_order`,
  `SUGGEST_ORDER` and `suggest_order` in `crates/core/src/plan/tv.rs`; the developer's command `lazymkv-dev
  episode-order` in `crates/dev/src/cmd/episode_order.rs` (a row of `COMMANDS` after `sheet`); `census` now calls
  `disc_format`. The controller ran the command over the data and set the table from the counts (T43-E8). One fix
  round: a subfolder that cannot be read is counted and the walk goes on, with no path printed (T43-E7), and lines over
  120 columns were wrapped. Commit `7fc1e0b` "phase 4: the order of episode suggestions, measured on TheDiscDB's
  series".
- **Task 2, suggestions in the measured order.** `suggest_by_runtime` no longer sorts: it takes the groups in the order
  given. `unmapped` orders the episode-length groups with `in_order`, the plan's evidence names the order (T43-E9,
  T43-E10), and `fits` gives the mark for a length (T43-E11). No pinned plan moved. Commit `a6da229` "phase 4: episode
  suggestions follow the measured order, and the mark for a length".
- **Task 3, the kind follows the owner.** `KindSource::Owner`, `disc_kind(owner, ...)`, the play-all rule for an owner's
  film (Z4-34, T43-E12), `REMEMBERED_IDENTITY_ONLY`, and `made_again` taking the kind from the answers (T43-R16,
  T43-E13); `Overrides::change_the_plan` is true for a season answer too (T43-R15). The controller's before and after
  run is under "The plans that changed". Commit `a2b0643` "phase 4: the owner's identity gives the disc's kind, and a
  plan made again follows it".
- **Task 4, review document v3.** `DOC_FORMAT` is `lazymkv review document v3`; `ReviewWith`, `DocShow`, `DocNaming`,
  `EpisodeLine`, `ItemKind::Episode`, `Point.group`, `DocIdentity.default`, and the new module
  `crates/core/src/review_tv.rs` (T43-R24) that builds a show's block and one line per title and renders them. The
  four engine and tool builders of `DocInputs` were changed together. `only_discard` and `ONLY_DISCARD` are gone. One
  fix round (five items, T43-E17, T43-E18). Commit `2e744c5` "phase 4: review document v3 holds a show, its season and
  one line per title".
- **Task 5, the answers and the checks.** `episode_answer`, `season_answer`, `unlisted_notes` and `check_episodes` in
  `review_tv.rs`; `identity_of` takes `tv <id>`; `check` refuses film roles on a show's sheet and the reverse, a title
  with no episode, two titles naming one episode, and an `approve` while an episode has no number that stands.
  `TV_IDENTITY`, `TV_PLAN_IDENTITY` and the season refusal are gone. No fix round. Commit `970062f` "phase 4: a show, a
  season and episode numbers are answers, with design 8.6's checks".
- **Task 6, one track answer for like episodes.** `group_tracks`, `group_items`, `expand_groups` and `EACH_LETTER` in
  `review_tv.rs`, `group_question` in `review_doc.rs`, and the expansion inside `answers_of`. One fix round pinned the
  rule that an answer to another title's own item is that title's alone (T43-E27). Commit `7c0eba1` "phase 4: titles
  with the same tracks and verdicts share one track point".
- **Task 7, the engine builds a show's sheet and files what the owner answers.** `Request::Review` gains `with`;
  `Seasons::Named` and `identity::Fetched`; the sheet's record is fetched on the review worker (`review_build.rs`);
  `Owner.sheet_records` holds the last sheet's record in memory; an approval fetches what it names and is checked
  against a document built for it; `Store::session_order`; the scenario `tv-unknown-season`; and `engine_tv_sheet.rs`.
  Two fix rounds (six items, then four). Commit `83e4464` "phase 4: the engine builds a show's sheet on request and
  files what the owner answers".
- **Task 8, discard and remember.** `Request::Discard` gains `remember`; `Owner::discard` writes a remembered file with
  the identity and no title before the job is discarded; the scenario `movie-direct-episodes`. No fix round. Commit
  `65093c0` "phase 4: a held job can be discarded with its show or film remembered".
- **Task 9, fix-after on a filed TV job and the folders it empties.** `file_phase::remove_emptied` and its call after
  each deletion of the job's own file in `steps.rs`; eight whole-job tests of a changed number, a changed season, a
  changed show, a trade of numbers, a title no longer wanted, a track answer and both changes of kind. One fix round.
  Commit `5402e1c` "phase 4: a filed TV job can be changed, and a folder its old file emptied is removed".
- **Task 10, `lazymkvctl review`.** The new `crates/ctl/src/review_cmd/episodes.rs`; the identity question takes a show
  (sentence 4); `discard JOB --remember "KIND ID"`; the one-line form asks the sheet again for another show or season;
  `r` at the last question. One fix round (nine items, T43-E46, T43-E47). Commit `3a4aa57` "phase 4: lazymkvctl review
  asks the show, the season and each title's episode".
- **Task 11, whole jobs.** Nine tests in `engine_tv_sheet.rs` and one in `ctl_engine.rs`, `Harness::miss_disc`, the
  scenario `tv-unknown-season-d2`, and one finding fixed in core: a filed job's sheet offered the show filed last as
  the identity's default (T43-E54). Commit `bfe9a1a` "phase 4: whole jobs for an unknown TV disc, its next disc, and
  both wrong kinds".
- **The fix wave after the whole-branch review.** One wave and one correction round, in one commit, `d3858ee`. Item A:
  the engine files only the numbers it was sent, a database gave or a remembered decision holds (T43-E55). B: a season
  answer beside titles that already stand in another season is refused (T43-E56). C: `r` is offered on a show's sheet
  only where the plan was a film's (T43-R23). D: the list before the last question names a group's change under each
  title it reaches. E: a folder that is a link is never removed (T43-E57). F: `approve` with no answer on a job held for
  `tv_unmapped` whose sheet cannot be built is refused (T43-E58). G: a film given alone on a TV plan's titles is refused
  (T43-E61). H: the no-Shows-folder test now proves that the job is held again. I: small fixes (the guided film flow
  uses `changes_nothing` on a filed job; stale comments; new pins and asserts in the tests; `steps::deepest_root`). The
  correction round (T43-E62, same commit) made three changes: an episode answer equal to what stands is kept as an
  explicit answer when a season answer of another season is given, which item B's refusal had made impossible in the
  guided flow; the new arm of item F applies only for a held job; and one test pin.

## How an unknown TV job looks to the owner

Every value in this part is made up. The sheets and the run are as tests pin them or as a test printed them.

### The sheet of a held show

The sheet of an unknown TV disc, as `the_sheet_of_an_unknown_tv_disc_is_the_designs_example` in
`crates/core/src/review_tv.rs` pins it:

```
Held since 14 Dec. A TV disc that TheDiscDB does not know. Two points need your answer.

1. Which show: TMDb has two shows and one film called "Made Up".
   1. TV show   Made Up (2005)   TMDb 900401   <- the show of the last disc you filed with this name
   2. TV show   Made Up (2001)   TMDb 900402
   3. film   Made Up (1999)   TMDb 900403

2. Episodes: 7 titles are long enough to be episodes.
   The disc's name says season 3.
   The suggestions follow the order of the disc's playlists
   and start after episode 11, the last one taken by the disc before.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 3]
   title 3   44:10   episodes 12-13   "Made Up Twelve" / "Made Up Thirteen"   TMDb 22 + 22 min
   title 2   22:05   episode 14       "Made Up Fourteen"                      TMDb 22 min
   title 1   21:40   episode 15       "Made Up Fifteen"                       TMDb 22 min
   title 0   22:12   episode 16       "Made Up Sixteen"                       TMDb 22 min
   title 7   21:58   episode 17       "Made Up Seventeen"                     TMDb 22 min
   title 6   30:02   episode 18       "Made Up Eighteen"                      TMDb 30 min
   title 5   27:15   episode 19       "Made Up Nineteen"                      TMDb 22 min   length does not fit
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: M:\Shows\Made Up (2005) {tmdb-900401}\Season 03\Made Up (2005) - S03E12-E13.mkv  and 6 more
```

Where this differs from the design's example in part 8.1: the rows show TMDb's ID and no count of seasons (T43-R9), the
search has no letter `s` (T43-R8), the file name of a two-episode title carries no episode name (T43-E20), and "and 6
more" counts the lines left after the one shown (T43-E19).

How to read it:

- **The head line** counts the points by what can be done: `Two points need your answer.`, `One point needs your
  answer. Two more cannot be answered yet.`, `One point is open and cannot be answered yet.` or `Nothing is open.` A
  job that is not held for `tv_unmapped`, and whose lines hold numbers that are not suggestions, starts `A TV disc.`
  and not `A TV disc that TheDiscDB does not know.` (Task 4's ruling R9, in its report).
- **The identity point.** Its label is `Which show` when an identity stands and `Which film or show` when none does
  (`Which film` is the label of a film's sheet). The show of the last disc filed with this name is listed first, is the
  Enter default and carries the mark `<- the show of the last disc you filed with this name` (Z4-7). Of several, the one
  whose session file was written last (T43-R10).
- **Where the season came from.** One of `The disc's name says season 3.`, `The disc before was season 3.`, `TheDiscDB
  says season 3.`, `You answered season 3.` or `The season is not known.`
- **The order and the start.** `The suggestions follow the order of the disc's playlists` or `The suggestions follow
  MakeMKV's title order`, then `and start after episode 11, the last one taken by the disc before.` or `and start at
  episode 1: no earlier disc of this season is known.`
- **A line** is `title <n>`, its length, the episode or the two it stands for, TMDb's names in quotes and TMDb's
  running times. `length does not fit` is a mark and not a decision: the owner types `n`. A title with nothing to
  show reads `title 4   8:02   no suggestion`, and one answered not wanted `title 4   8:02   not wanted`.
- **TMDb not answering.** The lines then show lengths only, and the point says `TMDb did not answer (<why>), so episode
  names and running times are not shown. You can still type the numbers, or come back later.`
- **Two ways the disc can be the wrong kind.** After the lines the point can say: `The scan lists 5 more titles long
  enough to be episodes. They were not ripped, because the disc was planned as a film. You can file what was ripped, or
  discard the job and remember the show: the disc is then planned as TV when you put it in again.` On a film's sheet
  of a TV plan: `If the film is a title that was not ripped, discard the job and remember the film: the disc is then
  planned as a film when you put it in again.`
- **No Shows folder.** A held show with no `tv_root` shows its episodes point with `Nothing was filed: no Shows folder
  is set. Set tv_root, then answer this review.` The point cannot be answered on the sheet, and the head line says so.
  Once the folder is set, approving the review files the show (spec 4.5 and 11). Until 2026-12-28 the sentence ended
  with `Set tv_root and file the job again.`, and the job could never be filed, because it kept its own settings. A
  film's sheet says the same of `movies_root` on its titles point.

### The guided questions

`lazymkvctl review JOB` at a terminal prints the sheet and then asks, in this order. A run is shown below.

1. **Which film or show is this?** Asked when the sheet's identity point takes an answer. The
   question is `Which film or show is this? Type a number from the list, a name to search TMDb for, or
   "movie" or "tv" and a TMDb ID.     [Enter = 1]`. A number picks from the list, `movie <id>` or `tv <id>` is taken as
   typed, and any other text is searched: the first ten rows are printed and the question is asked again. Enter takes
   the default (the show of the last disc filed with this name) while the sheet's own list is shown; with no default,
   or after a search, it reads `[Enter = leave it as it is]` and leaves the identity as it is.
2. **Season?** `Season?     [Enter = 3]` takes the sheet's season. With none known it reads `Season?  Type a number, or
   0 for the specials.`, and Enter is not an answer, since every episode needs a season (T43-E49). A word that is not a
   number says `Not a season. Type a number, or 0 for the specials.` and asks again. A film picked on a show's sheet,
   and a job held after its whole-disc copy, are asked no season.
3. **The sheet again.** When the show or the season is not what the sheet was built for, `lazymkvctl` asks the engine
   for the sheet again with them, prints a blank line and the new sheet, and asks the lines of that sheet (design 8.2).
   A film picked on a film's sheet is sent with the approval as in phase 3.
4. **Each title's line.** After `Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season
   n not wanted`, each line is printed as its question. Enter takes the line as shown and sends it as an explicit
   answer. A typed answer is read as the sheet reads it; a wrong one says `"1x4" is not an episode answer. Type a
   number, 12-13 for two, s2e5 for another season, or n.` and the line is asked again. A line with nothing to show has
   no Enter: `This title has no suggestion. Type a number, or n.`
5. **The track points.** A group of titles with the same tracks is asked once, under its sentence, for example
   `Subtitles, episodes 12 to 19 (7 titles with the same tracks): <sentence>` The question gains `e
   each title by itself`. With `e`, each wanted title of the group is shown with its own tracks and asked, and each
   gets its own answer, Enter included (T43-E27). The tracks of a title answered not wanted are not asked.
6. **The files.** One `Files as: <path>` per wanted title, and `Episode 23 is not in TMDb's list for season 3 (22
   episodes), so its file will carry no episode name.` for each episode the season does not list (Z4-27). When a track
   answer changed, `Your answers:` follows, with each changed word under the line of the title it reaches, also a title
   that is not the first of its group; `Your answers change nothing, so the job stays as it is filed.` is printed only
   where the request carries no change.
7. **The last question.** `File it now?  y yes   n not yet   x discard the job     [Enter = n]`. On a held job (not
   after its copy) with an identity (the one picked in this run, else the one the sheet is built for), whose scan lists
   a fitting title that was not ripped, it also offers `r discard it and remember the show` (`the film` on a film's
   sheet): `File it now?  y yes   n not yet   x discard the job   r discard it and remember the show     [Enter = n]`.
   On a show's sheet `r` is offered only where the plan was a film's (T43-R23); a TV plan's sheet never offers it. After
   `r`: `Discard the job and remember tv 900401?  y yes   n no     [Enter = n]`; `y` goes through the same size preview
   and typed word as `x` (T43-E46), and `n` or Enter asks the last question again. `y` at the last question prints the
   line that gives the same answers again, and `Accepted. The job is queued to file; watch it with: lazymkvctl watch`. A
   refusal (for example `job <job>: titles 2 and 5 both name season 3 episode 14. One episode is one file.`) is printed
   and the exit code is 1.

Two refusals come from the engine, printed on standard error with exit code 1 (the fix wave, T43-E56 and T43-E61; the
first is met by the one-line form, and the guided flow meets the second only after `y`):

- `job <job>: title 2 already has season 3 episode 5. To move it, answer the title itself, as in s2e5.` A season
  answered beside titles that already stand in another season would change nothing, so it is refused, naming the first
  such title; a title of several episodes reads `episodes 5-6` or `episodes 5, 7`. So a filed disc is moved to another
  season by typing each title's line as `s<new>e<n>`. The one-line `season=<other>` alone is still refused with this
  sentence. A sheet whose lines stand in two seasons (one title answered `s2e5` earlier, or a special of season 0) can
  be answered as before. In the guided flow, changing the season at the season question and pressing Enter on lines that
  stand in the old season is not refused after the correction round (T43-E62): each such line is sent as it stands, in
  its own season, so nothing moves, and the job is filed again all the same after `y` (a limit, see "Known limits").
- `job <job> has no title that is the film yet. Answer the titles with: lazymkvctl review <job>` A film given on a TV
  plan's sheet with no title given a film role.

`lazymkvctl approve JOB` with no answer, on a job held for `tv_unmapped` whose sheet cannot be built (for example its
scan file is gone), is refused with the build's error and nothing is saved, since the plan's titles there carry
suggestions (T43-E58); a film's job is as before.

The request that `y` sends holds the identity and the season only when they were asked in this run or given with
`--answer`, and an episode role for every ripped title once the episodes point was asked (T43-R11, T43-E47). The engine
files only numbers it was sent, a database gave or a remembered decision holds (T43-E55): where one title is answered, a
title left out is filled only from a line that stands (not wanted, or numbers a database gave, a remembered decision
holds or the job was filed with), and a title whose line is a suggestion or empty is refused with sentence 20. The
guided flow sends every title's line, so it meets this only through a line with nothing shown. A show's sheet held for a
track point alone sends the track answers only, as a film's does.

One guided run, as `review_over_the_test_pipe_answers_a_tv_job` in `crates/fake-tools/tests/ctl_engine.rs` runs it
against the real engine over the test pipe. The job's name, the job ID and the harness's temporary folder are
shortened to made-up ones, and the Mac's forward slashes are kept. Typed answers are not echoed by a pipe, so each is
marked `<< typed: ...` at the end of the question it answers. The disc's show is known to TMDb but its season is not,
so there is no identity question.

```
Held since 24 Oct. A TV disc that TheDiscDB does not know. One point needs your answer.

1. Episodes: 4 titles are long enough to be episodes.
   The season is not known.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   To check one, play it from: /tmp/harness/staging/job-1/rip

   Season?  Type a number, or 0 for the specials.
   title 0   44:00     episode 1
   title 1   1:28:00   episode 2
   title 2   44:00     episode 3
   title 4   27:00     episode 4
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Season?  Type a number, or 0 for the specials.          << typed: 1

Held since 24 Oct. A TV disc that TheDiscDB does not know. One point needs your answer.

1. Episodes: 4 titles are long enough to be episodes.
   You answered season 1.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   To check one, play it from: /tmp/harness/staging/job-1/rip

   Season?     [Enter = 1]
   title 0   44:00     episode 1      "First"              TMDb 44 min
   title 1   1:28:00   episodes 2-3   "Second" / "Third"   TMDb 44 + 44 min
   title 2   44:00     episode 4      "Fourth"             TMDb 44 min
   title 4   27:00     episode 5      "Fifth"              TMDb 44 min   length does not fit
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: /tmp/harness/library/shows/Stand-in Show (2011) {tmdb-900201}/Season 01/Stand-in Show (2011) - S01E01 - First.mkv  and 3 more

Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
title 0   44:00   episode 1   "First"   TMDb 44 min          << typed: Enter
title 1   1:28:00   episodes 2-3   "Second" / "Third"   TMDb 44 + 44 min          << typed: Enter
title 2   44:00   episode 4   "Fourth"   TMDb 44 min          << typed: Enter
title 4   27:00   episode 5   "Fifth"   TMDb 44 min   length does not fit          << typed: n
Files as: /tmp/harness/library/shows/Stand-in Show (2011) {tmdb-900201}/Season 01/Stand-in Show (2011) - S01E01 - First.mkv
Files as: /tmp/harness/library/shows/Stand-in Show (2011) {tmdb-900201}/Season 01/Stand-in Show (2011) - S01E02-E03.mkv
Files as: /tmp/harness/library/shows/Stand-in Show (2011) {tmdb-900201}/Season 01/Stand-in Show (2011) - S01E04 - Fourth.mkv
File it now?  y yes   n not yet   x discard the job     [Enter = n]          << typed: y
To give these answers again without the questions:
lazymkvctl review job-1 --answer "season=1" --answer "t00-00801 episode=1" --answer "t01-00802 episode=2-3" --answer "t02-00803 episode=4" --answer "t03-00810 episode=not_wanted" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

The test checks that each `Files as:` line before the last question is a path the job was filed under (T43-R21). The
run is the one the plan's Task 10 describes: no season known, so `1` is typed and the sheet is asked again; Enter on
the first three lines; `n` on the fourth, whose length does not fit; then `y`. `r` is not offered, because every fitting
title was ripped. `the_second_disc_answered_with_enter_files_and_closes_the_session` runs the season's second disc:
Enter at the season (`Season?     [Enter = 1]`, taken from the open session), Enter at the lines of episodes 5, 6-7 and
8, `n` at the 27-minute title, then `y`. The season's eight episodes are then filed in six files, and the stored session
holds all eight and is closed.

### The one-line form

The same answers without the questions. `--answer ID=WORD` is given once per answer and `--yes` sends them:

```
lazymkvctl review JOB --answer "identity=tv 900401" --answer "season=3" --answer "t00-00801 episode=12-13" \
  --answer "t01-00802 episode=14" --answer "t02-00803 episode=not_wanted" --yes
```

- `identity=` takes a number of the list, `movie <id>` or `tv <id>`; `season=` a number (0 is the specials); `<title>
  episode=` a number, a range `12-13`, `s2e5`, `s2e5-6`, or `n` or `not_wanted`. A plain number with no season known
  says `"t01-00802 episode=14" needs a season. Add --answer season=N, or write sNe14.`
- A show or a season that differs from what the sheet was built for asks the sheet again first, with or without
  `--yes`. Without `--yes` the new sheet is printed, then the answers with the line that sends them
  (`Nothing was sent. To send these answers, add --yes:`), and nothing is sent. With no terminal and no `--answer`,
  nothing is fetched and the request carries neither identity nor season (T43-R22).
- An answer that names only some titles of a sheet whose other lines are suggestions is refused with sentence 20 before
  anything is sent, with or without `--yes`: `lazymkvctl review: error: ` and the sentence, exit 2 (T43-E55). The engine
  refuses the same for any other client. A title whose line stands is still filled in. A season given beside titles left
  out, that stand in another season, is refused with the sentence of T43-E56.
- The guided run's last line is the one-line form of its answers, and the test
  `the_one_line_form_sends_what_the_guided_answers_send` pins that the two send byte-equal requests.
  `the_letter_e_asks_each_title` pins it for `e`.

### Discard and remember

`lazymkvctl discard JOB --remember "tv 900401"` (or `"movie 900403"`) discards a held job and stores the identity for
its disc with no title. At a terminal it asks the engine what a discard deletes and asks for the word `discard`, as
`discard` does; with `--yes` it sends only the discard. It prints:

```
Discarded. The disc is remembered as tv 900401: put it in again and it is planned as a show.
```

(`movie 900403` ... `planned as a film`.) The refusals:

- `job <job> is Filed: only a held job can be discarded with an identity to remember` (the state's name is the
  job's; a failed or waiting job gets the same sentence).
- `job <job> has no disc fingerprint, so nothing can be remembered for it` (a held job with no fingerprint).
- `--remember takes "movie" or "tv" and a TMDb ID, as in "tv 900401", not "<given>"` (an argument error, exit 2).
- A remembered file that cannot be written refuses the discard and leaves the job as it was (T43-R18).

The remembered file is written before the job is discarded and replaces any remembered file of the disc (T43-R17). No
TMDb request is made (T43-R18). When the disc is put in again, the plan takes the show's kind, plans every
episode-length title and suggests it, and holds the job with `tv_unmapped`, its sheet with the show in place.

### A filed TV job changed

`lazymkvctl review JOB` on a filed TV job prints a sheet of the same lines, with no default show (T43-E54) and with
like track points grouped (T43-E28). The last question is `File it again with these changes?  y yes   n not yet
[Enter = n]`. When every answer is what stands, nothing is sent and it says `Your answers change nothing, so the job
stays as it is filed.` What the engine does with an accepted change:

- Every wanted title is filed again, also when the answer names one title (T43-E44). Each new file is filed first and
  the job's old file is deleted after, so two episodes that trade numbers lose nothing.
- A title now answered not wanted has its file deleted. A changed show or season moves the files, and the session is
  written again.
- After the job's own old file is deleted, the engine asks the file system to remove that file's folder and then the
  folder above it, and stops at the first refusal (T43-R20). It never does so for a library root or for anything that
  is not below one, and the call cannot remove a folder that holds anything. `job.log` says `<key>: removed the empty
  folder <folder>` or `<key>: the folder <folder> was left: <error>`.
- A filed film can be given a show, and a filed TV job a film: the file moves to the other library root.
- A season answered alone on a filed disc whose titles stand in another season is refused (T43-E56). The disc is moved
  to another season by answering each title as `s<new>e<n>`. A season answered at the season question with Enter on
  lines that stand in the old season sends each line as it stands, in its own season, so nothing moves, and the job is
  filed again after `y` (T43-E62, a limit).
- A folder that is a link is never removed (T43-E57): the walk ends there quietly, nothing is removed and nothing is
  logged. On Windows this covers any reparse point, a junction included.
- On a filed film's sheet, the job's own identity typed again is no change: the guided flow prints `Your answers change
  nothing, so the job stays as it is filed.` and sends only the `review` request, as the one-line form does.

### The two wrong kinds

- **A TV plan answered as a film.** The identity question takes a film; the sheet is then a film's sheet (T43-R6) and
  the ripped titles take film roles. The test `a_disc_planned_as_tv_is_answered_as_a_film_and_filed` files one file
  under Movies, none under Shows, writes no session, and the plan made again has kind `Movie` and kind source `Owner`.
  When the film is a title that was not ripped, `r` discards the job and remembers the film (sentence 16 says so). A
  film given with no title given a film role, where a title still stands as an episode, is refused with `job <job> has
  no title that is the film yet. ...` (T43-E61).
- **A film plan answered as a show.** Only the film's candidates were ripped. Answered as a show they take episode
  roles; `a_film_plan_answered_as_a_show_files_what_was_ripped` files one file, `S01E01-E02`, under Shows. When the scan
  lists episode-length titles that were not ripped, the point says how many, and `r` discards the job and remembers the
  show. This is so only on a film plan's show sheet: a TV plan's sheet counts no unripped episode and never offers `r`
  (item C). On the second insertion the planner suggests every candidate title as an episode, the film-length title
  included, so it is ripped too and the owner answers it not wanted (T43-E42).

### A disc put in again

A disc whose job was filed through the sheet is filed by itself the next time: the remembered answers hold the show and
each title's episodes, and the job files with no review
(`a_filed_tv_disc_put_in_again_files_by_itself_from_the_remembered_answers`). A disc already ripped is ejected as
`already_ripped` unless Rip again is armed (spec 4), so the test sends `rip_again` first (T43-E53).

## The order of episode suggestions, measured

When TheDiscDB does not map a TV disc, lazymkv suggests an episode number for each episode-length title. The design
left open in which order the titles take the numbers (part 18): by MakeMKV's title number, as before this pull
request, or by the source (the playlist's file name on a Blu-ray or a UHD, the DVD's own title number on a DVD;
T43-R3). This pull request measured both on public data and set the order per disc format from the counts.

### What was measured

- **The data.** TheDiscDB's public data, repository `TheDiscDb/data`, folder `data/series`, at commit
  `b54d1922080fb1947912500db126cf95dcdfaa45` (the commit the pinned corpus under `corpus/thediscdb/` names; T43-R1).
  Only the disc records and their scan logs were fetched (2781 files named `disc*.json`, of which the command reads the
  2779 named `disc<number>.json`, 2772 discs read and 7 skipped; 393 MB). The run was made on 2026-12-16.
- **The command.** `lazymkv-dev episode-order <folder>`, a developer's command this pull request adds. It prints
  counts only: no title, path or disc name of the data.
- **How a disc is counted (T43-R2).** Each disc record is read with its scan log through lazymkv's own scan reader,
  candidate filter, groups, play-all rule and title matching, so a disc is counted as lazymkv would see it. The
  episode-length groups that would get a suggestion are put in each order, and the order counts as right when the
  episode numbers TheDiscDB gives those titles then rise strictly. Only a disc with two or more such episodes can
  tell the orders apart.
- **The format** is the one lazymkv reads from the scan (T43-R5): a DVD, or a Blu-ray whose main title is 2000 lines
  high or more (a UHD), or a Blu-ray.

### The counts

| Format | Discs read | With 2+ episodes | Title order right | Source order right | Both | Neither |
|---|---|---|---|---|---|---|
| DVD | 634 | 583 | 547 | 547 | 547 | 36 |
| Blu-ray | 1950 | 1766 | 842 | 1444 | 807 | 287 |
| UHD | 188 | 172 | 58 | 161 | 55 | 8 |
| All | 2772 | 2521 | 1447 | 2152 | 1409 | 331 |

Skipped: 1 record with no scan log, 6 whose record or log could not be read, 0 with no title matched. TheDiscDB names
another format than the scan on 16 discs. On 657 of the discs with one or more episodes (109 DVD, 499 Blu-ray, 49
UHD) a title that would get a suggestion is one TheDiscDB does not mark as an episode; such a title pushes the
numbers after it by one under either order, and the owner corrects it on the sheet. The owner's reading of one real
sheet found exactly this, and the extra pull request that followed it now suggests such a title as not wanted
(`docs/phase4/titles-left-out.md`).

### The table that was set (T43-R4)

The rule: for each format, the order that is right on more of its discs with two or more episodes is used; a tie
keeps the title number; a format with fewer than 20 such discs takes the order that wins over all formats together.

| Format | Title order | Source order | Used | The used order is right on |
|---|---|---|---|---|
| DVD | 547 of 583 | 547 of 583 | title number (a tie) | 93.8 % |
| Blu-ray | 842 of 1766 (47.7 %) | 1444 of 1766 (81.8 %) | source | 81.8 % |
| UHD | 58 of 172 (33.7 %) | 161 of 172 (93.6 %) | source | 93.6 % |

Every format has more than 20 such discs, and the used order is right on more than half in each. On a DVD the two
orders agreed on every disc where either was right. The table is `SUGGEST_ORDER` in `crates/core/src/plan/tv.rs`.

What this means for the owner: on a Blu-ray or a UHD the suggested numbers now follow the playlist's file name, which
was right on about four discs of five (Blu-ray) and nine of ten (UHD) in the data, against about half and a third
for the title number. On about one Blu-ray in six neither order is right, so a suggestion stays a suggestion: the
sheet shows it and the owner confirms or changes it.

## The owner's answers to the plan's questions (2026-12-16, "Yes, as recommended")

The controller asked "Start the build with the three recommended answers?" and the owner answered "Yes, as recommended".

1. **May Task 1 fetch TheDiscDB's public data?** Yes. The repository is `TheDiscDb/data` on GitHub, read at the commit
   the corpus pins (T43-R1), as a partial clone of its `data/series` folder into a folder outside the repository, with
   a stop if it was over 5 GiB. It was 393 MB (T43-E1). Had the answer been no, Task 1 would have measured only the four
   pinned series discs.
2. **Do you want to see the measurement's counts before the order is fixed?** No stop. The builder set the table by
   T43-R4 (T43-E8), and the counts are in the measurement section above.
3. **How will you read the sheet of one real TV job?** On the mini PC after the whole-job tests. On the owner's word the
   controller builds this branch there and installs it beside the running version; the owner puts in one TV disc that
   TheDiscDB does not know and runs `lazymkvctl review` on the held job; the wording is corrected from what the owner
   says; the job is then filed or discarded as the owner chooses and the earlier version is put back. This was done
   after the merge, on 2026-12-17, on main `617fa57`'s release build; the owner answered that the reading comes before
   pull request 4 is built. See "The owner's reading of one real sheet" below. Had it been no, the real reading would
   move to acceptance (pull request 5), and the notes would say that this departs from the design's "before pull
   request 3 is done".

None of the rulings T43-R1 to T43-R25 and T43-E1 to T43-E63 has been ruled on by the owner in words. They stand as the
plan's and the builders'.

## The owner's reading of one real sheet (2026-12-17)

The reading was made after the merge, on the mini PC, on main `617fa57`'s release build (see
`docs/phase4/titles-left-out.md`, "Why", for how, and for what the sheet showed, by its shape only). The owner answered
on 2026-12-17 that this reading comes before pull request 4 is built. It found one fault: a special feature of episode
length, first in the playlists' order, took episode 1 and moved every real episode by one, so all four suggestions
were off by one. No other sentence of the sheet was named as wrong, so the sentences of this pull request stand as
built. The fault is the one that "The order of episode suggestions, measured" counted (657 of the discs) and Z4-5 left
to the owner. The correction is the extra pull request whose notes are `docs/phase4/titles-left-out.md`.

## Rulings

Each ruling has what was decided, why where the ledger gives a reason, and what it costs if it is wrong. Where the
ledger gives no reason or cost, the entry carries the controller's own, from its notes.

### The plan's rulings (T43-R1 to T43-R25), and what was built for each

The plan's own words for each are in the plan. Here each is given as decided, as built, and with its cost if wrong.

- **T43-R1 (the data and its commit).** The measurement reads TheDiscDB's data at the commit the corpus pins,
  `b54d1922080fb1947912500db126cf95dcdfaa45`, folder `data/series`, so that the four pinned series discs are the same
  files as the clone's. Built: the clone of T43-E1, run on 2026-12-16. If wrong: discs added since that commit are not
  counted; a later run is one command.
- **T43-R2 (a disc is counted as lazymkv would see it).** Built in `episode_order.rs`; a disc whose record or log
  cannot be read, or none of whose titles match, is counted as skipped under its cause: 1 with no scan log, 6
  unreadable, 0 with no title matched. If wrong: discs with odd logs are left out, and the skipped counts say how many.
- **T43-R3 (the two orders).** `SuggestOrder::TitleNumber` and `SuggestOrder::Source`. The source is the playlist's file
  name on a Blu-ray or UHD and the DVD's own title number on a DVD; a title without the value sorts after the others,
  by title number (T43-E3). If wrong: a third order is one more variant and one more column.
- **T43-R4 (the decision rule).** The order under which more of a format's discs with two or more episode titles have
  their episodes in order, a tie keeping the title number. Built as `SUGGEST_ORDER` without a stop (T43-E8): DVD title
  number (a tie), Blu-ray source, UHD source. If wrong: one constant.
- **T43-R5 (the format comes from the scan).** `disc_format` in `plan/tv.rs` is the rule `census` already used, moved
  into `core`; `census` calls it. TheDiscDB names another format than the scan on 16 discs. If wrong: a disc is measured
  under one format and suggested under another; the count shows it.
- **T43-R6 (the sheet's kind).** `review_tv::sheet_kind`: the kind of the identity the sheet is built for, else the
  plan's kind. If wrong: a `--json` reader sees film roles on a job planned as TV until an identity is given.
- **T43-R7 (the episode answers).** `episode_answer` reads a number, `a-b`, `s<N>e<M>`, `s<N>e<a>-<b>`, and `n` or
  `not_wanted`; the season is the item `season` (`SEASON_ID`); a show is `identity=tv <id>`. The plan said a range has
  no upper size; T43-E21 gives it one (1000). If wrong: other words are a change in one parser and its tests.
- **T43-R8 (the identity question keeps today's form).** Sentence 4: a number of the list, `movie <id>`, `tv <id>`, and
  any other text is searched; there is no letter `s`. If wrong: one prompt and one branch in `lazymkvctl`.
- **T43-R9 (no number of seasons on the list).** The rows show the kind, title, year and TMDb ID. If wrong: one request
  per listed show when the sheet is built.
- **T43-R10 ("written last" is the session file's modified time).** `Store::session_order`. If wrong, after a restore
  from a backup or a clock change, the sheet's default show is another one; it is a default on a held sheet.
- **T43-R11 (a role for every ripped title).** Once the episodes point is open, `lazymkvctl` sends a role for every
  ripped title: the line as shown for Enter, the typed episodes, or not wanted. The engine fills what is left out only
  from lines that stand (`naming_every_title`, T43-E55), and refuses the answers with sentence 20 where a left-out line
  is a suggestion. T43-E47 narrows when this applies. If wrong: an answer set is larger than it had to be; it files the
  same.
- **T43-R12 (`approve` is refused only where a wanted title has no episode number that stands).** Sentence 24 in
  `check_episodes`. A job held for `episode_unlisted` alone still files with `approve JOB`, as pull request 2 built it.
  If wrong: one condition in `check`.
- **T43-R13 (an approval fetches what it names).** The show's record when it is not in hand and each season the answers
  name; TMDb silent refuses the approval (sentence 18 for a show, 27 for a season) and nothing is saved; a season TMDb
  says it does not have is accepted and the files carry no episode name (T43-E39). If wrong: an approval waits for TMDb
  where it could have filed.
- **T43-R14 (one fetched record per job in memory).** `Owner.sheet_records`, the record of the last sheet asked for. An
  approval for the same identity uses it and asks TMDb only for seasons it lacks. The record is dropped when the job's
  data is deleted. If wrong: the record filed under is as old as the sheet the owner read.
- **T43-R15 (a season answer makes the plan be made again).** `Overrides::change_the_plan` is also true for a season
  answer. If wrong: nothing; without it a season answer alone would write no session.
- **T43-R16 (the plan made again takes its kind from the answers).** `answered_kind` in `plan/mod.rs`: episode roles
  make it TV, film roles a film, and with no title role the kind of an identity answer; else the earlier plan's. The
  kind source is then `owner`; the mode stays. If wrong: the wrong library root and space check; whole jobs pin both
  directions.
- **T43-R17 (a remembered file with no title).** `remember_answers`, the only caller of `write_remembered`, is
  unchanged. A discard with an identity replaces any remembered file of the disc. If wrong: earlier remembered roles
  of the disc are lost; the rip is needed again anyway.
- **T43-R18 (`discard` with an identity does not ask TMDb).** In `Owner::discard` the identity is stored as given and
  the remembered file is written before the job is discarded; a write that fails refuses the discard and leaves the job
  as it was. If wrong: a mistyped ID holds the next rip with an unknown identity.
- **T43-R19 (track points are grouped by position).** `group_tracks`, `group_items` and `expand_groups`. Titles are one
  group when their signatures, what stands, the answers allowed, the reasons and the verdict text are equal. `--all`
  builds no groups; `e` asks each title by itself. See T43-E27 and T43-E28. If wrong: one function in `core`.
- **T43-R20 (empty folders are found by asking the file system).** `file_phase::remove_emptied`: after a deletion of the
  job's own file, `remove_dir` on that file's folder and then the one above, strictly below a library root, stopping at
  the first refusal. If wrong: a folder with only a media server's own files stays; nothing can be lost, since the call
  cannot remove a folder that holds anything.
- **T43-R21 (the engine learns the sheet's file names from `core`).** `DocNaming` and `review_tv::episode_path`; see
  T43-E17 and T43-E18. A whole-job test pins that the sheet's `Files as:` for a one-episode title equals the path the
  job is filed under. If wrong: the preview and the filed name could differ.
- **T43-R22 (without a terminal and without `--answer`, nothing is fetched).** Pinned on both sides by
  `a_sheet_asked_with_nothing_fetches_nothing` and a `lazymkvctl` test. If wrong: a script sees lengths only where TMDb
  had more.
- **T43-R23 (`r` at the last question).** Sentence 17, offered on a held job with an identity when the scan lists a
  fitting title that was not ripped (`ReviewDoc.not_ripped`): on a show's sheet only where the plan was a film's, on a
  film's sheet where the plan was TV's. T43-E46 changes its confirmations. If wrong: one letter.
- **T43-R24 (the new code lives in `review_tv.rs`).** `crates/core/src/review_tv.rs`, 2844 lines with its tests;
  `review_doc.rs` keeps the document's types and is 5454 lines. If wrong: a file to move.
- **T43-R25 (the before and after run reads the evidence clone's recordings).** Done by the controller after Task 3; see
  "The plans that changed". The scans captured for the menu work were not read. If wrong: a suggestion order that moved
  on one of those scans is not listed.

### How the build was run (P1 to P4, and the rest)

- **The controller commits.** An implementer never commits, stages, pushes, switches branches or stashes, and never
  dispatches a subagent. A task's review package is therefore the staged diff against the task's base, and the
  controller commits it once, signed, with no attribution, after its review is clean. One commit per task, with a fix
  round folded into its task's commit.
- **Each task had its own review.** Tasks 1, 2 and 8 were reviewed by a sonnet reviewer and the other tasks by an opus
  reviewer (T43-E16). A fix round was followed by a re-review: sonnet for Tasks 1, 4, 6, 9 and 7's second round, opus
  for Tasks 7's first round and 10. At most five fix rounds were allowed per task. Fix rounds ran in Tasks 1, 4, 6, 9
  and 10 (one each) and Task 7 (two); Tasks 2, 3, 5, 8 and 11 were approved without one.
- **No whole test run while an implementer works.** Task 0's baseline run showed one error, a `lazymkv-dev` doc test,
  that was not the baseline's: Task 1's implementer was editing the tree while the run compiled it. The ledger's
  lesson: no whole run while an implementer works.
- **The Mac's command.** Every cargo command was run with the prefix `env RUSTUP_AUTO_INSTALL=0
  PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo ... --locked --offline`,
  because without `LAZYMKV_OCRS_MODELS` a build downloads. `--test-threads=2` ran the `fake-tools` and `lazymkv-engine`
  tests. The Mac has no clippy and no rustfmt, so code was written in the surrounding style and checked for lines over
  120 columns; CI runs both on other systems. No new crate; `Cargo.lock` did not change.
- **P1 (the identity question).** Task 10 changes `identity_question` (it takes the default); Task 4 leaves it, because
  Task 4's golden does not hold sentence 4. If wrong: one function moves a task earlier.
- **P2 (the removed field).** Task 4 removes `ReviewDoc.only_discard`, which `engine_tv.rs` names. Task 4 makes the
  smallest change that compiles in `crates/fake-tools/tests/`; what such a test should now assert is Task 7's. The
  plan's file list for Task 4 missed that file.
- **P3 (one test, two names).** The first whole-job test is named `an_unknown_tv_disc_is_held_answered_and_filed` from
  Task 7 on, since Task 11's table is the one the design table points at.
- **P4 (tests that pinned a lifted refusal).** Between Tasks 4 and 7 a task's own commands decide; tests that fail only
  because a TV refusal was lifted are listed in the ledger and none is marked ignored; Task 7 had to leave none failing.
  If wrong: a red whole run on three commits inside the branch.

### The execution rulings (T43-E1 to T43-E63)

In the order of the ledger, with the task that made each. T43-E55 to T43-E63 were made after the whole-branch review.


- **T43-E1 (Task 0, the fetch).** A sparse partial clone of only `disc*.json` and `disc*.txt` under `data/series`. Why:
  the measurement reads nothing else and the pictures are most of the size. If wrong: nothing.
- **T43-E2 (Task 1).** A record with no log counts as "no scan log", and the walk takes every record. Why: the brief
  said both. If wrong: one count moves between two skipped causes.
- **T43-E3 (Task 1).** The source key is the playlist's file name, then the DVD's own title number as a number, then no
  source; ties go by title number (T43-R3). If wrong: one function.
- **T43-E4 (Task 1).** A missing season counts as 0 when numbers are compared, since records of one season often leave
  it out. If wrong: a disc that mixes seasons with and without the field is misjudged.
- **T43-E5 (Task 1).** A `Format` text of TheDiscDB that is not one of the three counts as a difference. If wrong: a
  disc whose record words its format in another way is counted as a difference of format. A count only.
- **T43-E6 (Task 1).** "1 discs" is not made singular, to keep sentence 32 exact. If wrong: one line of the developer's
  command reads "1 discs".
- **T43-E7 (Task 1, from its review).** A subfolder that cannot be read counts as unreadable and the walk goes on; no
  path below the typed folder is printed, counts only. If wrong: nothing; a count only.
- **T43-E8 (Task 1, Step 9).** `SUGGEST_ORDER` is DVD title number (a tie), Blu-ray source, UHD source, from the counts
  by T43-R4. If wrong: one constant.
- **T43-E9 (Task 2).** The evidence sentence's order words are `title order` and `source order`. If wrong: two words of
  one evidence sentence.
- **T43-E10 (Task 2).** The evidence sentence without TMDb's episodes drops its old "in title order", which would be
  false under source order. If wrong: on a DVD, where the order is the title order, the sentence says less than it
  could.
- **T43-E11 (Task 2).** `fits` is None for an empty list of episodes. If wrong: nothing the owner sees; a line with no
  number shows no mark either way.
- **T43-E12 (Task 3).** An owner's film whose only feature is a play-all of other titles is still held by rule 3.5,
  since the design exempts only TheDiscDB's movie. If wrong: the owner answers one more sheet.
- **T43-E13 (Task 3).** In T43-R16 "no such role" means no title role other than not wanted; a mix of film and episode
  roles keeps the earlier plan's kind. If wrong: an answer that only marks titles not wanted keeps the earlier plan's
  kind where the owner meant to change it; an identity answer changes it.
- **T43-E14 (Task 3).** The remembered-show test uses a 125-minute title, since 120 minutes is still episode length. If
  wrong: nothing; a stand-in value of one test.
- **T43-E15 (Task 3, Step 5).** The before and after run covers the 8 recordings and the 6 recorded job folders that
  hold a scan; the clone's five other folders hold none. All 14 are equal. See "The plans that changed". If wrong: a
  plan that changed on a recording outside those 14 is not listed; the clone holds no other scan.
- **T43-E16 (process).** A task review runs on sonnet when the task was built by sonnet or its diff is small and narrow,
  and on opus otherwise, as the owner's tiering rule says. If wrong: a missed finding is caught by the whole-branch
  review.
- **T43-E17 (Task 4, from its review).** A line whose numbers stand as the plan's, on a sheet built for the plan's own
  identity, shows the decision's `final_path` when the title has one, else the path computed with the plan's own episode
  name first, as `decision::episode_name` does. A suggested line, a typed answer and a sheet built for another identity
  are computed by `episode_path`. Why: the sheet must show what approve files (T43-R21). If wrong: one branch.
- **T43-E18 (Task 4, from its review).** `DocNaming` gains `tvdb: Option<i64>`, not written when None, so the Jellyfin
  10 tag on the show folder is the filed one. The brief's field list missed it. If wrong: one optional field.
- **T43-E19 (Task 4).** `and N more` counts the lines that have a file, less the one shown: 6 for the design's example
  of seven titles. The design's and the plan's "and 5 more" is a slip. If wrong: one number in one sentence.
- **T43-E20 (Task 4).** A two-episode title's file carries no episode name on the sheet, as filing gives it
  (`decision::episode_name`); the plan's sentence 18 shows names. If wrong: a file of two episodes gets both names, in
  `decision::episode_name`, for the sheet and the filed file together.
- **T43-E21 (Task 5).** A range of more than 1000 episodes is refused with sentence 26. T43-R7 said "no upper size", but
  `1-4000000000` would allocate about 16 GB. If wrong: a real season of more than 1000 episodes cannot be typed as one
  range, and the refusal says "is not an episode answer", which misleads for a range that is only too long.
- **T43-E22 (Task 5).** Sentence 25 writes `season=N` and `sNe14`, since it shows only where no season is known. If
  wrong: the example in one sentence.
- **T43-E23 (Task 5).** Four new sentences: `job <job>: title 2 has no season. Answer the season too (season=N).`, `job
  <job>: the answers leave no title to file. Give at least one title an episode number, or discard the job.`, the
  changed third sentence of the `episode_unlisted` reason, and the identity refusal that now names `tv`. If wrong:
  wording only; each is one format string with its test.
- **T43-E24 (Task 5).** Sentence 24 is given whenever no title role is answered and a wanted title has no standing
  number, also beside a season or identity answer, since a season alone makes no suggestion stand (T43-R12). If wrong:
  an approval that gives only a season is refused where the owner expected the suggestions to be taken; design 8.3 says
  a suggestion is never filed unsent.
- **T43-E25 (Task 5).** A season answer on a film's sheet is refused with `no item "season" on this sheet`. If wrong:
  the wording of one refusal.
- **T43-E26 (Task 5).** Sentence 21 names the first clash in scan-title order, at the lowest shared episode. If wrong:
  the sentence names another of several clashing pairs.
- **T43-E27 (Task 6, from its review).** The expansion stays in core's `answers_of` (T43-R19: in the one-line form an
  answer to the first title's item is the group's). When the owner answers each title by itself (`e`), the guided flow
  and its copy line give every title of the group an explicit pair, its standing word included; `expand_groups` takes
  such a pair as that title's own and `answers_of` turns a standing word into no override. One rule for both forms, and
  the copy line replays to the same answers. If wrong: the expansion moves to `lazymkvctl`'s one-line parsing, as the
  design's 8.5 words it.
- **T43-E28 (Task 6).** A filed show's sheet is grouped too; only `--all` shows each title's points apart. Why: seven
  like episodes are one answer in a fix-after as well. If wrong: one condition.
- **T43-E29 (Task 6).** The grouped question is `group_question(item)`; `question(item)` keeps its signature, and `e
  each title by itself` is the last choice before `[Enter = ...]`. If wrong: one function's name, and the place of one
  letter in the question.
- **T43-E30 (Task 6).** Sentence 19's other forms: numbers that are not one run read `episodes 1 and 3` or `episodes 1
  to 3 and 5`; a group with a title that has no number, or lines of different seasons, reads `titles 2, 3 and 5`; audio
  points read the same with `Audio, `. If wrong: the wording of a point's heading.
- **T43-E31 (Task 7, from its review).** The slim saved record keeps each episode's `name` (`slim_season`,
  `splice_season`). Why: design 8.9 names a one-episode file with TMDb's name of the episode, T43-R13's reason is that
  names are filed, and T43-R21 wants the preview and the filed name equal. If wrong: one more key per episode in a job's
  saved record, and two lines to take out. A record saved before this has no names and files as before. A saved file's
  content changes.
- **T43-E32 (Task 7, from its review).** A film identity answer is fetched each time, as T34-R11 says; only a show's
  record in hand is used without a fetch (T43-R13, T43-R14). If wrong: one request more per film identity answer, as
  before this pull request. (Amended 2026-12-30 by RF-E40, `docs/phase5/review-answers.md`: the plan's own film, when
  the job has its record, is not fetched again.)
- **T43-E33 (Task 7, from its review).** `Harness::miss_disc` is not built in Task 7: the scenario's `http.json` records
  the 404s and the search, so the helper would have no caller. Task 11 builds it if its second disc cannot be recorded
  the same way. If wrong: Task 11 writes one helper. (Task 11 built it.)
- **T43-E34 (Task 7).** The new scenario rips four titles (the 27-minute title is of episode length); tests that want
  three files answer it not wanted. If wrong: nothing for the owner; the stand-in has one title more than the brief
  assumed.
- **T43-E35 (Task 7).** A sheet asked with an identity and no season fetches the show's record alone unless the first
  build finds a season. If wrong: such a sheet shows lengths without TMDb's running times until a season is answered;
  one request is saved.
- **T43-E36 (Task 7).** No `engine.log` line for an unreadable session folder. If wrong: a sessions folder that cannot
  be read is seen only as a sheet that starts at episode 1.
- **T43-E37 (Task 7).** A held show with no Shows folder shows its episodes point with sentence 28, a small core change.
  If wrong: one condition in core.
- **T43-E38 (Task 7).** A season answer on a film's sheet is refused with `no item "season" on this sheet`, in the three
  `engine_ipc.rs` assertions that pinned the old words (the same ruling as T43-E25) If wrong: the wording of one
  refusal.
- **T43-E39 (Task 7).** An approval asks TMDb for every season the answers name, listed or not, and a season TMDb
  answers 404 for is accepted (T43-R13, Z4-27). If wrong: one request per named season at an approval; a season TMDb
  does not list files with no episode names (Z4-27).
- **T43-E40 (Task 7, fix round 1).** A core change so that the head line of a held show with no Shows folder reads `One
  point is open and cannot be answered yet.` If wrong: the wording of one head line.
- **T43-E41 (Task 7, fix round 2).** The re-review's point (d) is taken into a second fix round with (a), (b) and (c):
  it changes what a job with no owner's answer has fetched before filing, in a function every job runs, and the reviewer
  could not prove it harmless. The safer condition leaves the plan's seasons out only when the plan names another show
  than the book's record. If wrong: one round more on Task 7.
- **T43-E42 (Task 8).** The film-length title is ripped on the remembered show's plan and the owner answers it not
  wanted. Why: the unmapped TV plan suggests every candidate title and this task changes no planner rule. If wrong: a
  longer rip on such a disc.
- **T43-E43 (Task 8).** New sentence `job <job> has no disc fingerprint, so nothing can be remembered for it`; a failed
  or waiting job with `remember` gets sentence 29's refusal with its state's name. If wrong: the wording of two
  refusals.
- **T43-E44 (Task 9).** On any fix-after the engine remuxes and files every wanted title of the job again, also when the
  answer names one title. Why: the file phase decides every wanted title again (design 8.6), as for a film job with
  several titles. If wrong: a seven-episode disc is remuxed seven times for one track answer.
- **T43-E45 (Task 9).** The walk's root is the deepest configured library root that holds the old file (one root may sit
  inside the other); `AlreadyExists` counts as "holds something" beside `DirectoryNotEmpty` and `NotFound`. Why: with
  one root inside the other, the outer root would let a folder of the inner library be walked as if it were the outer's.
  If wrong: an empty folder stays in the library (the walk can only remove less).
- **T43-E46 (Task 10, from its review).** `r`, after sentence 17's second question is answered `y`, goes through the
  same size preview and typed word as `x` and as `lazymkvctl discard JOB --remember` before `discard` is sent. Why: a
  discard deletes a rip, and phase 3 fixed one confirmation for it (T32-E15, T32-E28); the design does not say
  otherwise. If wrong: one typed word more at `r`.
- **T43-E47 (Task 10, from its review).** A show's approval carries the identity and the season only when their question
  was asked in this run or given with `--answer`, and a role per ripped title only once the episodes point was asked
  (T43-R11 conditions on the open episodes point). A show's sheet held for a track point alone sends the track answers
  only, as a film's does. Why: otherwise a disc TheDiscDB maps would have its plan made again from the client's echo of
  it for an answer that names a subtitle track. If wrong: the engine fills what is left out only from lines that stand
  (T43-E55).
- **T43-E48 (Task 10).** Two new sentences: `--remember takes "movie" or "tv" and a TMDb ID, as in "tv 900401", not
  "<given>"` and sentence 29's film form, `Discarded. The disc is remembered as movie 900403: put it in again and it is
  planned as a film.` The implementer's other rulings (the sheet is asked again only when a show is involved; with no
  season known Enter is not taken at the season question; Enter at the identity takes the default only while the sheet's
  own list is shown; one `Files as:` line per wanted title before the last question; `r` then `n` returns to the last
  question; a list number in the one-line form is sent as `kind id` of the first sheet's row) are in its report. If
  wrong: wording.
- **T43-E49 (Task 10).** On a show's sheet the season is also asked when no identity is known; only a film skips it. A
  show's sheet is never held after its copy (the document then has no show), and a TV row picked after the copy asks no
  season and no second sheet. If wrong: one question more on a show's sheet with no identity.
- **T43-E50 (Task 11).** The second stand-in disc's label names the show and a disc number, not a season. Why: the discs
  of a box set share a name, so the name's search finds the show, as the tests' numbers assume. If wrong: a second disc
  whose name finds no show is not covered by a kept whole-job test.
- **T43-E51 (Task 11).** The second disc's scan has the label as its volume name (`scan-d2-named.txt`). Why: the plan
  made again after an approval reads the disc's name from the scan, the live plan from the drive's label; on a real disc
  they are one. If wrong: nothing for the engine; a test pins the copy against the scan it was copied from.
- **T43-E52 (Task 11).** TMDb movie 900209 is recorded by the one test that needs it, not by the scenario. Why: recorded
  in the scenario, it would make every scan of the first disc wait up to its 5 s cap for a status line the engine writes
  under another key. If wrong: the scenario's other tests run with that one URL unrecorded, as before.
- **T43-E53 (Task 11).** "Put in again" for a filed disc deletes the show's folder and sends `rip_again`, since spec 4
  ejects a filed disc otherwise. If wrong: nothing; the test shows that the remembered answers are applied with no hold.
- **T43-E54 (Task 11).** A filed job's sheet has no session default and marks no row (design 8.2, Z4-7 give that default
  to a held sheet only). This was a finding of Task 11's test, fixed in one line of core; it also covers a filed film's
  sheet, and it closes Task 10's open check. If wrong: a filed job of the show filed last no longer shows that show as
  Enter's choice; Enter leaves the job's own show either way.
- **T43-E55 (the whole-branch review; the tests review's Important 2, engine I1, core Minor 6).** The design wins over
  the plan's Task 5 text. `named_as_shown` fills a title the answers leave out only from a line that stands
  (`standing_episodes`: not wanted, or numbers a database gave, a remembered decision holds or the job was filed with; a
  line that stands with numbers and no season takes the answered season). A title whose line is a suggestion or empty is
  left out, and `check_episodes` refuses the answers with sentence 20. The guided flow is not changed: it sends every
  title's line once the episodes point is asked (T43-R11). A one-line form that names some titles of a sheet with
  suggestions is refused until every title is named, by `lazymkvctl` before anything is sent (exit 2) and by the engine
  for any other client. Why: design 8.3 says "The engine files only numbers it was sent, a database gave or a remembered
  decision holds" and "Once one title is given a role every title needs one". If wrong: one more answer to type per
  suggested title in the one-line form.
- **T43-E56 (core Important 1).** A season answer beside titles left to the fill that already stand in another season is
  refused with a new sentence, `job <job>: title 2 already has season 3 episode 5. To move it, answer the title itself,
  as in s2e5.`, not silently dropped and not made to move the titles. Why: the design gives a season answer alone only
  the titles that have no season (8.6), and a refusal loses nothing. If wrong: the owner wanted `season=2` to move a
  whole filed disc and must answer each title instead. Amended by T43-E62: a title answered as it stands is not left to
  the fill.
- **T43-E57 (engine M1).** `remove_emptied` never removes a symbolic link or, on Windows, a reparse point (a junction):
  the walk ends quietly there. Why: the spec's "a call that cannot remove a folder that holds anything" is not true of
  `RemoveDirectoryW` on a link. If wrong: an empty linked folder stays in the library.
- **T43-E58 (engine M4).** `approve` with no answer on a job held for `tv_unmapped` whose document cannot be built is
  refused with the build's error; a film's job is as before (T34-E14). Why: the plan's titles there carry suggestions
  (design 8.3). If wrong: such a job can only be reviewed or discarded, which is what the design says.
- **T43-E59 (engine M3, left as it is).** A sheet worker that ends after its job filed, or a `review` with an identity
  on a filed job not followed by `refinalise`, leaves one held record per job until a restart, and a later fix-after of
  that show may use it without a fetch. Why it stays: it is one record per job, as old as the engine's run at most, and
  changing the guard in the fix wave risks more than it saves. If wrong: an episode name TMDb changed within the
  engine's run is filed in its older form.
- **T43-E60 (core Minor 2, left as it is).** Sentence 28's second and third forms (`title 2 has no season`, `no show is
  known`) are not built. Why it stays: T43-E23's refusal stands for the second where a title is answered, and the
  identity point of the sheet held again asks the show for the third. If wrong: a job answered with episodes and no show
  is held again with no sentence that says why.
- **T43-E61 (core Minor 3).** A film identity with no title answer, where a title's role still stands as an episode (a
  TV plan answered as a film), is refused with a new sentence, `job <job> has no title that is the film yet. Answer the
  titles with: lazymkvctl review <job>`. Before, the approval was accepted and the job held again with nothing said. If
  wrong: one refusal more.
- **T43-E62 (the re-review's Important 1, a correction round).** One correction of the fix wave's own regression was
  made, though the build's method allows one fix wave. Item B's refusal (T43-E56) could not be passed in the guided flow
  on a sheet whose lines stand in two seasons: the guided flow sends the season once it is asked (T43-E47), and
  `answers_of` dropped an episode answer equal to what stands. A filed show with one title in another season, or a
  mapped disc with a special of season 0, was refused on any change, a track answer alone included. The change: in
  `answers_of`, an episode answer equal to what stands is kept as an explicit answer when a season answer is given and
  the title's season differs from it. Enter on such a line, or its own words typed, keeps the title where it stands, and
  a title truly left out is still refused. With it, two minors: a test pins that a suggestion with no season gets
  sentence 20, and the new arm of item F (T43-E58) applies only for a held job (`unmapped_and_held`; since phase 4b
  `held_for_its_numbers`, which also covers a job held for `episode_misnumbered`), so `refinalise` of a filed job whose
  plan lists `tv_unmapped` and whose scan is gone says `nothing_to_refile` as before. Why: the fault
  was made by this wave's own ruling T43-E56, it blocked a real flow, and parking it would have shipped a regression
  knowingly. If wrong: one more round than the method's cap, and the same reviewer read that diff alone.
- **T43-E63 (the re-review's out-of-scope observation, left as it is).** `standing()` does not look at the sheet's
  identity, so when the answers name another show and only some titles, the others are filled with the numbers TheDiscDB
  gave for the plan's show. It was so before the wave. The guided flow asks the sheet again for the new show and sends
  every line. Why it stays: a mapped disc answered as another show through a partial one-line form is rare, and a
  fix-after repairs it. If wrong: such a title is filed under the new show with the old show's number.

### The whole-branch review

Four reviewers read `69b6925..bfe9a1a` by area: core; the engine and the clients; `lazymkvctl` and `lazymkv-dev`; the
whole-job tests and their stand-ins. Each was given the plan, the design, its area's diff, the rulings and the task
reviews' deferred minor findings. None found a Critical issue, and nothing was found that can delete or damage a library
file. Their counts, as Critical, Important and Minor: core 0, 2, 6; the engine 0, 1, 9; `lazymkvctl` 0, 1, 4; the tests
0, 2, 11. Every one said "ready to merge with fixes". Of the six Important findings, two (the engine's I1 and the tests'
Important 2) are one fault, found by two reviewers on their own: the engine filing suggested numbers it was not sent.
One fix wave settled the items below (`d3858ee`; items A to I of its brief), and one scoped re-review followed. The
build's method allows no second wave.

The Important findings:

- **The engine filed suggested numbers it was not sent (engine I1, tests Important 2).** Once one title was answered,
  `named_as_shown` gave every other title the numbers its line showed, a suggestion included, so an answer naming one
  title filed a suggestion nobody had sent (the 27-minute extra as an episode). The plan's Task 5 text asked for it; the
  design (8.3) says otherwise. Item A, T43-E55: a title left out is filled only from a line that stands, and the answers
  are refused with sentence 20 otherwise. The one-line form is refused by `lazymkvctl` before anything is sent.
- **A season answer was lost without a word (core Important 1).** Where the lines' numbers already stood in another
  season, `season=2` alone changed nothing, and with one episode typed beside it the disc was split across two seasons.
  Item B, T43-E56: it is refused with a new sentence that names the first such title and what to type. The correction
  round (T43-E62) made this refusal pass where the owner answers the title itself.
- **`r` was offered on a TV plan's show sheet (core Important 2, and the `lazymkvctl` review).** `not_ripped` counted
  unripped episode-length titles on any show's sheet, against T43-R23 and Z4-9. Item C: it counts them only where the
  plan was a film's.
- **The list before the last question said "Your answers change nothing" for a change (`lazymkvctl` Important 1).** A
  group's track answer that reached only titles other than the group's first (the first title not wanted, or `e`) was
  not listed, though the request carried it. Item D: the list names each changed word under the line of the title it
  reaches, and the "nothing changed" line is printed only where the request carries no change.
- **The no-Shows-folder test passed even if the approval did nothing (tests Important 1).** Every assertion was true on
  the first hold. Item H: the test counts the transitions before the approval and asserts a persisted `ReviewApproved`,
  a later `NeedsReview`, the answers in `review.json`, and that the sheet's lines now stand as answered. It was not run
  failing first: it tightens a test of behaviour that already worked.

The other items of the wave:

- **E (engine M1, T43-E57).** `remove_emptied` could remove a folder that is a link. It ends the walk quietly at a
  symbolic link and, on Windows, at any reparse point. A Unix test pins it. The Windows branch uses only std calls; it
  was not built on the Mac, and CI's Windows job built it in its first run (2026-12-17).
- **F (engine M4, T43-E58).** `approve` with no answer on a job held for `tv_unmapped`, whose sheet could not be built,
  filed the plan's suggestions. It is refused with the build's error.
- **G (core Minor 3, T43-E61).** A film given alone on a TV plan's titles was accepted and the job held again with
  nothing said. It is refused with a new sentence. In the guided flow the refusal appears after `y`, from the engine.
- **I, small fixes.** The guided film flow uses `changes_nothing` on a filed job, as the one-line form does
  (`lazymkvctl` Minor 2). Comments (engine M6, M7, the wrong comment in `engine_tv_sheet.rs`, the doc comments on
  `SECOND` and in `ctl_engine.rs`, `miss_disc`'s doc, which is the tests' Minor 9) and `lazymkvctl` Minor 3 (the
  `--again` help text and the doc comment of `lazymkv-dev plan`). Tests: a pin that `scan-d2-named.txt` differs from
  `scan-d2.txt` in the `CINFO:32` line only; the `season-1 200` assertion that proved nothing dropped (tests Minor 2);
  the second sheet asked with nothing after disc 1's approval (tests Minor 3); the stored sessions asserted in the
  season and show fix-afters (Minor 4); the refused discards assert the rips are still there (Minor 5); the disc planned
  from a remembered show has its show in place (Minor 11); `review.json`'s `overrides.titles` asserted end to end (Minor
  10); and `steps::deepest_root` with its test (engine M8). `root_holding` itself, which takes the first configured root
  and is used only for `reach`, was left alone.

What was left, and why: T43-E59 (engine M3) and T43-E60 (core Minor 2) are rulings above. The rest go to "Known limits"
and to the owner's list: engine M2, M5 and M9; core Minor 1, 4 and 5, and a raw `remember` with an ID below 1;
`lazymkvctl` Minor 1 and 4; tests Minor 1, 6, 7 and 8; the refusal test of a failed or waiting job, and a held job with
an empty fingerprint. Each is one line there.

The re-review (one reviewer, the whole wave's diff) found every item A to I addressed and no Critical finding. It found
one new Important issue that item B had made: the season refusal could not be passed in the guided flow on a sheet whose
lines stand in two seasons, because the guided flow sends the season once it is asked and an episode answer equal to
what stands was dropped. It also found two minors: a suggestion with no season got sentence 20 and no test pinned it,
and `refinalise` of a filed job whose plan lists `tv_unmapped` and whose scan is gone answered the scan's read error in
place of `nothing_to_refile`.

By ruling T43-E62 one correction round was made, though the method allows one fix wave, because the fault was the wave's
own. The correction made three changes:

- An episode answer equal to what stands is kept as an explicit answer when a season answer of another season is given.
- The new arm of item F applies only for a held job.
- One test pin.

The same reviewer approved the round with no new Critical or Important issue. T43-E63, the reviewer's out-of-scope
observation, is left as it is. One limit was recorded (see "Known limits").

## The plans that changed (design part 13)

No recorded plan changed. The planner was run over the private evidence clone's recordings on three builds, as T43-R25
and T43-E15 say:

- the build of main's `0b27b92`, before this pull request;
- the build of `a6da229`, after Task 2, which changes the order of suggestions;
- the working tree after Task 3, which changes the kind and `made_again`.

The clone holds 8 recordings with a scan file and 6 recorded job folders with one; its five other top-level folders hold
no scan file. All 14 plans exit 0, and all 14 are byte-equal between the builds before and after Task 3. The plan
expected "only unmapped TV plans whose order moved". None moved: none of the 14 is an unmapped TV plan, so the
measured order moves none of the owner's recordings, and the planner reads no remembered file for these. This also
settled Task 2's cannot-verify item, that no pinned plan moved. Task 7's check of the known-TV whole-job tests
(`engine_tv.rs`, 24 tests) found that nothing moved there either.

What the run does not show: the clone holds no unmapped TV recording, so the new order of suggestions has not been run
on a real unknown disc. Task 3 also changes plans of a kind the 14 do not include, on purpose: a remembered decision
that names titles now gives the kind from its identity before its roles are applied, so its kind source reads `owner`
and its kind sentence changes (design part 10 asks for it); and a season answer alone now makes the plan again. Real
discs are pull request 5's (design part 15.2). The scans captured for the menu work were not read (T43-R25).

## For the owner to check

1. **None of the rulings has been ruled on in words.** The ones that change what you read or what the engine does are
   in the items below; the full list is under "Rulings".
2. **Every sentence this pull request added or changed, as built.** The sentences of a show's sheet and of the guided
   flow are quoted under "How an unknown TV job looks to the owner". The rest, in one list:
   - **The head line.** `Nothing is open.`, `One point is open and cannot be answered yet.`, `Two points are open and
     cannot be answered yet.`, `One point needs your answer.`, `Two points need your answer.` and `One point needs your
     answer. Two more cannot be answered yet.` The first words are `A TV disc.` or `A TV disc that TheDiscDB does not
     know.`
   - **The identity point.** `Which show: TMDb has two shows and one film called "Made Up".`, with the label `Which
     show` or `Which film or show`; `Which show: lazymkv could not tell which show this disc holds.`; `Which show:
     nothing is open here, and the show can still be changed.`; and the row mark `<- the show of the last disc you
     filed with this name`.
   - **The episodes point.** `Episodes: 7 titles are long enough to be episodes.` (with a singular and a none form);
     the five season sources; `The suggestions follow the order of the disc's playlists` or `... MakeMKV's title
     order`, then `and start after episode 11, the last one taken by the disc before.` or `and start at episode 1: no
     earlier disc of this season is known.`; `To check one, play it from: <folder>`; the three season questions; the
     line forms and the mark `length does not fit`; `This title has no suggestion. Type a number, or n.`; and the
     explanation lines quoted above (sentences 12 to 16 of the plan).
   - **TMDb's answers.** `TMDb did not answer (<why>), so episode names and running times are not shown. You can still
     type the numbers, or come back later.` and `Episode 23 is not in TMDb's list for season 3 (22 episodes), so its
     file will carry no episode name.` (also singular). The third sentence of the `episode_unlisted` reason, which said
     `This sheet cannot change the number yet: approving files it as it stands.`, now reads `The number can be changed
     on this sheet, and approving files it as it stands.`
   - **The wrong kind.** `The scan lists 5 more titles long enough to be episodes. ...` (also singular) and `If the film
     is a title that was not ripped, discard the job and remember the film: ...`.
   - **A grouped track point.** `N. Subtitles, episodes 12 to 19 (7 titles with the same tracks): <sentence>`, its other
     forms (T43-E30), and the choice `e each title by itself`.
   - **No Shows folder.** `Nothing was filed: no Shows folder is set. Set tv_root, then answer this review.` (the end
     changed on 2026-12-28) Only this first form of the plan's sentence 28 is built.
   - **The guided flow.**
     - `Season?     [Enter = 3]`
     - `Season?  Type a number, or 0 for the specials.`
     - `Not a season. Type a number, or 0 for the specials.`
     - Sentence 12:
       `Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted`
     - `File it now?  y yes   n not yet   x discard the job     [Enter = n]`, and its form with `r`,
       `File it now?  y yes   n not yet   x discard the job   r discard it and remember the show     [Enter = n]`
       (`the film` on a film's sheet)
     - `Discard the job and remember tv 900401?  y yes   n no     [Enter = n]`
     - `File it again with these changes?  y yes   n not yet     [Enter = n]`
     - `Your answers change nothing, so the job stays as it is filed.`
     - `Accepted. The job is queued to file; watch it with: lazymkvctl watch`
     - `Accepted. The job is queued to file again; watch it with: lazymkvctl watch`
     - `Nothing was changed.`
   - **Refusals of an answer** (sentences 20 to 26):
     - `job <job>: title 3 has no episode. Give every title an episode number, or mark it not wanted.` (Since
       2026-12-29, while extras are kept, it ends `or mark it an extra or not wanted.`)
     - `job <job>: titles 2 and 5 both name season 3 episode 14. One episode is one file.`
     - `job <job>: the answers mix film roles and episodes. A disc is filed as a film or as a show.`
     - `job <job>: a show's titles take episode numbers, not film roles.`
     - `job <job>: a film's titles take film roles, not episode numbers.`
     - `job <job> has titles with no episode number yet. Answer them with: lazymkvctl review <job>`
     - `"t01-00802 episode=14" needs a season. Add --answer season=N, or write sNe14.`
     - `"1x4" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.`
     - Added beyond the plan (T43-E23): `job <job>: title 2 has no season. Answer the season too (season=N).`
     - Added beyond the plan (T43-E23): `job <job>: the answers leave no title to file. Give at least one title an
       episode number, or discard the job.`
     - Added beyond the plan (T43-E23): `"<word>" is not an answer for identity (a number of the list, or "movie" or
       "tv" and a TMDb ID)`
   - **Refusals added by the fix wave** (T43-E56, T43-E61):
     - `job <job>: title 2 already has season 3 episode 5. To move it, answer the title itself, as in s2e5.` (several
       episodes read `episodes 5-6` or `episodes 5, 7`)
     - `job <job> has no title that is the film yet. Answer the titles with: lazymkvctl review <job>`
     - Sentence 20 is unchanged, but `lazymkvctl` now prints it before sending, as `lazymkvctl review: error: ` and the
       sentence (exit 2).
   - **TMDb at an approval.** `TMDb did not answer (<reason>), so tv 900401 could not be checked; nothing was changed`,
     `TMDb did not answer (<reason>), so season 2 of tv 900401 could not be read; nothing was changed` and `TMDb has no
     <kind> <id>; nothing was changed`.
   - **Discard and remember.** `Discarded. The disc is remembered as tv 900401: put it in again and it is planned as a
     show.` and its film form; `job <job> is Filed: only a held job can be discarded with an identity to remember`;
     `job <job> has no disc fingerprint, so nothing can be remembered for it`; `--remember takes "movie" or "tv" and a
     TMDb ID, as in "tv 900401", not "<given>"`.
   - **The folders** (`job.log`): `<key>: removed the empty folder <folder>` and `<key>: the folder <folder> was left:
     <error>`.
   - **The plan's evidence** (not on the sheet): `the disc is TV: the owner's identity gives the kind (phase 4 design,
     part 10)`, `the remembered decision names the show only: the titles are planned`, `8.3 rule 3.1: group <key> is
     play-all shaped, but the owner's identity is a film (phase 4 design, part 10), so rule 3 runs without 3.1`, and
     the order's own sentence, `episode-length titles suggested from episode 1 in source order: 3, by TMDb's episode
     runtimes` (or `in title order`; without TMDb's episodes `one episode each (no TMDb episodes for the season)`).
     The kind source `owner` is written as `the owner's identity gives the kind (phase 4 design, part 10)`.
   - **The client's check.** `lazymkvctl: the engine's review document is not one this version of lazymkvctl reads`
     (exit 4) for a document that is not v3.
   - **Removed.** Phase 3's `ONLY_DISCARD` and `DISCARD_THE_JOB`, `TV_IDENTITY`, `TV_PLAN_IDENTITY`, the season refusal,
     the second sentence of `TV_UNMAPPED` (`lazymkv cannot file episodes yet.`), and three more phase 3 sentences the
     base had: `That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.` (the identity list's
     `TV_ROW`), `title N is given episodes, and lazymkv cannot file episodes yet`, and `job N is a TV disc: lazymkv
     cannot file episodes yet, so it can only be kept as it is or discarded`.
3. **T43-E46.** `r` at the last question asks the same size preview and typed word as a plain discard. The plan gave it
   one `y`. If wrong: one typed word more at `r`.
4. **T43-E47.** An approval carries the show, the season and a role per title only when they were asked or given. A
   show's sheet held for a track point alone sends the track answers only. If wrong: the engine fills what is left out
   only from lines that stand (T43-E55).
5. **T43-E54.** A filed job's sheet has no default show, so Enter at its identity question leaves the job's own
   identity. A held sheet keeps the default (Z4-7).
6. **T43-E44.** Any change to a filed TV job files every wanted title again, not only the changed one. If wrong: a
   seven-episode disc is remuxed seven times for one track answer.
7. **T43-E42 and T43-E43 (discard and remember).** After `discard --remember "tv ID"` the planner suggests every
   candidate title as an episode, the film-length title too, so it is ripped and the owner answers it not wanted (a
   longer rip on such a disc). A failed or waiting job with `--remember` is refused with sentence 29's refusal and its
   state's name.
8. **T43-E31.** The saved TMDb record keeps each episode's name, so a saved file's content changes: one more key per
   episode in a job's saved record. A record saved before this has no names and files as before.
9. **T43-E28.** A filed show's sheet groups titles too; only `--all` shows them apart.
10. **T43-E19, T43-E21, a two-episode file and sentence 13.** The `and N more` count (6 for seven titles, where the
    design says 5); the cap of 1000 episodes on a range and its message; a file of two episodes carries no episode name
    (as filing names it); and the wording of sentence 13, `TMDb did not answer (<why>) ...`, for a show TMDb answers 404
    for, which reads oddly where TMDb has no such show.
11. **A season question before the sheet is asked again.** With a disc whose name finds no show, the client asks the
    season before it asks the engine for the sheet again, so a number must be typed where the sheet for that show would
    have offered one. Should the sheet be asked again right after the show? (Task 11's finding, T43-E50.)
12. **The reading of one real TV sheet** (question 3) was made on 2026-12-17, after the merge, with the owner's word. It
    found one fault, a title that is not an episode taking an episode number; the correction is its own pull request
    (`docs/phase4/titles-left-out.md`), with tests.
13. **T43-E55.** An answer that names only some titles of a sheet with suggestions is refused with sentence 20, by
    `lazymkvctl` before anything is sent and by the engine for any other client. Before the fix wave the engine filled
    the rest with the suggestions. If wrong: one more answer to type per suggested title in the one-line form.
14. **T43-E56 and T43-E62, and moving a filed disc to another season.** A season answered beside titles left to the fill
    that already stand in another season is refused: `job <job>: title 2 already has season 3 episode 5. To move it,
    answer the title itself, as in s2e5.` So a filed disc is moved to another season by typing each title's line as
    `s<new>e<n>`, and the one-line `season=<other>` alone is refused with that sentence. Changing the season at the
    season question and pressing Enter on lines that stand in the old season is not refused: each such line is sent as
    it stands, in its own season, so nothing moves, and the job is filed again all the same after `y`. A sheet whose
    lines stand in two seasons (one title answered `s2e5` earlier, or a special of season 0) can be answered as before.
    If wrong: you wanted `season=2` to move a whole filed disc, or you wanted that refiling to be refused.
15. **T43-E57.** A folder that is a link is never removed, on Windows any reparse point. If wrong: an empty linked
    folder stays in the library.
16. **T43-E58.** `approve` with no answer is refused on a job held for `tv_unmapped` whose sheet cannot be built.
17. **T43-E60.** Sentence 28's second and third forms are not built; a job answered with episodes and no show is held
    again with no sentence that says why.
18. **T43-E61.** A film given on a TV plan's sheet with no title given a film role is refused: `job <job> has no title
    that is the film yet. Answer the titles with: lazymkvctl review <job>`. In the guided flow it appears after `y`,
    from the engine, with exit code 1.
19. **Sentence 8 and out-of-order discs (core Minor 1).** The sentence about where the numbers start names the highest
    episode taken by the discs before, while the lines start at the first gap. When discs of a season are put in out of
    order (disc 2 filed as 5 to 8 first), disc 1's sheet reads "and start after episode 8, the last one taken by the
    disc before." while its lines show 1 to 4. Nothing is misfiled, since the lines are what Enter takes. A third form
    of the sentence is the owner's to word.
20. **The default show on a film plan's sheet (core Minor 4).** The show of the last disc filed with this name is listed
    first and is Enter's choice on a film plan's sheet too, as design 8.2 words it. Enter then rebuilds the sheet as a
    show's, so it is seen before anything is sent.
21. **The how-to line of a show's sheet without a terminal (`lazymkvctl` Minor 1).** It still says `"identity" for the
    film` and names neither `season` nor `<key> episode`, so a script user is not told the two new IDs. One wording per
    kind of sheet is the owner's to word.
22. **The design and the README are amended.** Part 12 of the design gains a paragraph, "As built in pull request 3
    (2026-12-16)", and the README's status row for TV discs and its command table say what is built. The spec's section
    7 already names the removal of a folder the engine's own deletion left empty (design 8.7, Z4-16); the controller
    checked it early in Task 12 and nothing is added.
23. **T43-E63.** An answer that names another show and only some titles (a partial one-line form on a mapped disc) fills
    the other titles with the numbers TheDiscDB gave for the plan's show. It was so before the fix wave, the guided flow
    sends every line, and a fix-after repairs it. If wrong: such a title is filed under the new show with the old show's
    number.

## Known limits

- **No real disc was read when the pull request was built.** Every whole job is on stand-ins, and the clone holds no
  unmapped TV recording. The owner's reading of one real sheet was made on 2026-12-17, after the merge (see "The
  owner's reading of one real sheet"). The release and acceptance on real discs are still to come (pull request 5).
- **A title that is not an episode takes an episode number and moves the others.** This was the known limit of the order
  measurement above, and the owner's reading met it on a real disc. The extra pull request after this one suggests such
  a title as not wanted, by its picture and data rate or by TMDb's running times, and says where it falls short
  (`docs/phase4/titles-left-out.md`, "Known limits").
- **Only the first form of sentence 28 is built.** A held show with no `tv_root` says so. The plan's other forms (`title
  2 has no season`, `no show is known`) are not produced; the approval's own refusals (T43-E23) say it (T43-E60). The
  first form also shows on a first hold, though filing was never tried (plan-mandated).
- **A range of more than 1000 episodes cannot be typed** (T43-E21).
- **A fix-after remuxes every wanted title** (T43-E44).
- **A held record that lacks a season is fetched again whole** with the named seasons, not the missing season alone
  (T43-R14 says "nothing but seasons it lacks"). One request more.
- **Two jobs filing into one season at once.** One job's `remove_dir` could fall between the other's create-folder and
  its first write; that job's filing would fail and no file is lost.
- **A folder that is a link is never removed** (T43-E57), so an empty linked folder stays. The engine makes no links.
  The Windows branch (any reparse point, tested with `file_attributes() & 0x400`) uses std calls only; it was not built
  on the Mac. CI's Windows job built it in its first run; the engine's unit tests had not yet run there when that run
  stopped (see "Tests"); the second run ran them (see "CI's second run").
- **A fix-after of a filed show after a restart needs TMDb (engine M2).** A filed job's lookup book is empty after a
  restart, so a fix-after that changes an episode number or the season always fetches TMDb again, and is refused with
  sentence 27 while TMDb is down, though the job folder's saved record holds the show and its season.
- **A held record can outlive its sheet (T43-E59, engine M3).** A sheet worker that ends after its job filed, or a
  `review` with an identity on a filed job not followed by `refinalise`, leaves one held record per job until a restart;
  a later fix-after of that show may use it without a fetch. An episode name TMDb changed within the engine's run is
  then filed in its older form.
- **A job held across the upgrade files with no episode names (engine M5).** The saved TMDb record keeps names from this
  version on (T43-E31); a job held across the upgrade has a book built from a slim file without them, so its episodes
  file with no names, and a fix-after of the same show cannot add them. Not harmful, but the file names differ from a
  job ripped after the upgrade.
- **A `review` with an identity asks TMDb before the document is refused (engine M9).** For a running or discarded job a
  request is spent on a sheet that is then refused. Harmless.
- **The engine does not check a raw `review_action`'s episodes list (core Minor 5), nor a `remember` with an ID below
  1.** A repeated or unsorted list (`[5, 5]`, `[13, 12]`) passes and is filed as such. `lazymkvctl` cannot send either:
  its `episode_answer` makes only runs, and `typed_identity` guards the command. Only another client reaches them.
- **A filed show whose season is changed at the season question, with Enter on every line, is filed again though nothing
  moves** (the re-review's recorded limit). `guided_show` does not ask `changes_nothing` once the sheet was asked again,
  so the owner is asked "File it again?" and a `refinalise` is sent, with each title kept in its own season.
  `review.json` then holds the season answered beside titles of another season. The stored sessions are worked out from
  the titles' own seasons, so no session of the answered season is written. This was so before the fix wave, and the
  correction round only made the path reachable (before it, the same run was refused by item B). A later fix would ask
  `changes_nothing` against the new sheet. No whole-job test shows what the stored sessions do with that saved season.
- **T43-E63 (left as it is).** An answer that names another show and only some titles fills the others with the numbers
  TheDiscDB gave for the plan's show. It was so before the wave, and the guided flow sends every line.
- **The refusal of T43-E61 reaches the guided flow after the owner's `y`**, from the engine (exit code 1), not before
  the last question. The refusal of T43-E56 is met by the one-line form; the guided flow sends every line (T43-E62).
- **`print_files` prints a `Files as:` line also when no episodes point was asked** (a mapped disc held for a track
  reason), which is informational only (`lazymkvctl` Minor 4). The owner's reading of 2026-12-17 named no sentence of
  it as wrong.
- **Gaps of the stand-ins (tests Minor 1, 6, 7, 8).** `a_sheet_asked_with_nothing_fetches_nothing` cannot fail on its
  stand-in, because the job's lookups already hold the show and season, so T43-R22 is unpinned end to end; no whole-job
  test shows a grouped track point on a real document, since the stand-in's titles carry one audio track each; the
  show listed first (Z4-7) is not proven end to end, since the stand-in's search already lists it first; the
  `makemkvcon64.json` copies of `tv-unknown-season-d2` and `tv-unknown-season` repeat earlier folders' answers and
  nothing keeps them in step.
- **A job answered on this version cannot be read by the version before.** Its plan has `kind_source` `owner`, which the
  earlier engine cannot read. For a reading on the mini PC: such a job is discarded before the earlier version
  is put back, or this version stays.
- **A test-kit gap.** The lookup guard waits for `tmdb movie/<id>` while the engine writes `tmdb-replaced movie/<id>`
  (pull request 2's T42-E9), so a film's TMDb record can be recorded only inside the one test that needs it (T43-E52).
- **The plan made again after an approval reads the disc's name from the scan** (`CINFO:32`), where the live plan reads
  the drive's label. On a real disc they are one. This pull request met it once, in a stand-in (T43-E51).
- **The guided row questions are not aligned.** A title asked as its own question does not line up as on the sheet.
- **A grouped track point does not show the notes and unread evidence of the group's later titles** (by design, Z3).
- **A track answer given with `--answer` for a title also answered `n` is dropped** without a line saying so.
- **The one-line form.** A film's list number on a film's sheet is printed and sent as `movie <id>` (phase 3 printed it
  as typed), and without `--yes` the sheet is not printed again when the identity or the season given equals what
  stands.
- **Document and wording leftovers.** Identity rows keep three spaces after `TV show`, where the plan's sentence 3 shows
  two. `REMEMBERED_IDENTITY_ONLY` says "names the show only" but is also written for a remembered film with no title. A
  fresh plan with a film identity and episode roles writes two kind sentences that disagree. Sentence 5 counts titles by
  each title's own length and the suggestions by the group's.
- **A stale doc comment.** `Owner::refinalise`'s doc still says a season answer is refused and a TV identity is refused
  with sentence 17, which this pull request lifted. The other comments of this kind (`file_phase.rs`, `plan.rs` and
  `decide.rs` of `lazymkv-dev`) were corrected in the fix wave.

The deferred minor findings of the task reviews that were not fixed, grouped:

- **Tests that could pin more.** `fits` at the exact tolerance edge, for a sum that saturates, and for a total of 0
  minutes (a 0 runtime could count as unknown); `review_built`'s guard; a failed or waiting job's refusal of
  `--remember` and a held job with an empty fingerprint; the season answer beside lines left standing (`before[1..]`);
  two grouped titles whose lines show the same episode, which read `episode 5 (2 titles ...)`.
- **Code shape.** `show_block` restates the core of `tv::unmapped`, so the two can drift; `named_path` repeats the name
  order of the private `decision::episode_name`; `as_shown` in `episodes.rs` and `print_files` repeat what
  `review_tv::named_as_shown` does; the choice of record (book, then held, then fetch) is written twice
  (`Owner::record_source` and `review_build::sheet_record`); `refinalise`'s nested `match other` could be one match;
  `guided_show` is about 47 lines doing sequencing, the filed check, printing and sending; `episode_item`, `track_rows`
  and `build`'s TV branches could move to `review_tv.rs` (`review_doc.rs` is 5454 lines); `disc_format` repeats
  `census`'s main-title rule; `source_key` compares playlist file names as text; `episode_of` looks up a group by its
  first title only; the film-identity refusal on a show's sheet and sentence 22 are each produced in two places
  (`check` and `check_episodes`); `line_word` writes a standing pair that is not a run as `12,14`, which is no T43-R7
  form; the `ipc_server`
  import list in `owner.rs` is wrapped unevenly; `review_tv.rs` has two blank lines before its tests; a lone `use` after
  the `review_doc` block.
- **Other.** `with.identity` naming another show than the plan's still takes the season from the plan's episode roles; a
  standing line takes the decision's path even if `with.season` changed the line's season (judged unreachable);
  `local_doc` falls back to default settings for a folder with no `settings.json`; a discard whose transition is not
  persisted after the remembered file was written leaves the disc's file replaced (a retry is idempotent;
  `Owner::discard`'s doc comment now says so); a point shown only for `--all` with no naming now counts as open.

## What pull requests 4 and 5 take from this one

Pull request 4 (design part 14 item 4: cuts and leftovers):

- **Part 9's proposals** on a film's sheet for a TV plan.
- **Part 10's TMDb source for the kind.** The kind now reaches the plan through the owner's identity
  (`disc_kind(owner, ...)`), so the new source comes after it in the order.
- **Part 11, a TV plan in whole-disc copy mode.** A show's sheet is never held after a copy (T43-E49): the document then
  has no show, and `lazymkvctl` asks such a job no season and no second sheet.

Pull request 5 (design part 15.2, acceptance on real discs): what this pull request could not show on stand-ins. The
measured order on a real unknown disc (the reading of one real TV sheet, question 3, was made on 2026-12-17), and a
fix-after on a filed TV job with Jellyfin checked.

2026-12-25: pull request 5 did both. On one real unknown disc the owner changed none of the three suggested numbers, and
a filed TV job was changed and changed back with Jellyfin checked each time. Two discs ripped before either is reviewed
stay on stand-ins, by the owner's ruling "Disc 2 alone" (`docs/phase4/acceptance.md`).

Not in this pull request, by the plan's "Not in this plan": a show's number of seasons on the identity list (T43-R9),
editing a stored session by hand, and reading subtitle dialogue to tell episodes apart.

### Follow-ups outside this pull request

- **The lookup guard and `tmdb-replaced`** (pull request 2's T42-E9), under "Known limits".
- **A replay's disc name**, under "Known limits": `CINFO:32` against the drive's label.

## Tests

The whole run on the Mac, as Task 11 ran it (the plan's Global Constraints give the same with `CARGO` for the prefix):

```
env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" \
  cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- \
  --skip real_mkvmerge --test-threads=2
```

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `69b6925` (Task 0, `LAZYMKV_EVIDENCE` set) | 5005 | 0 | 5 |
| After Task 7's first fix round (75 result lines) | 5113 | 0 | 5 |
| `bfe9a1a`, before the fix wave (75 result lines) | 5175 | 0 | 5 |
| After the fix wave, before the correction round | 5187 | 0 | 5 |
| The head, `d3858ee` (the correction round's run) | 5192 | 0 | 5 |

The evidence run of four crates (`lazymkv-core`, `lazymkv-dev`, `lazymkv-engine`, `lazymkv-clients`) with
`LAZYMKV_EVIDENCE` naming the private clone: 3586 passed, 0 failed, 4 ignored at `bfe9a1a` (28 result lines), and 3592
passed, 0 failed, 4 ignored after the fix wave. On the head `d3858ee` it is 3593 passed, 0 failed, 4 ignored (28 result
lines). `no_scenario_holds_a_clone_value` and
`no_file_in_crates_holds_a_value_only_the_evidence_clone_holds` ran and passed. `scripts/phase0/check-names.sh` exits 0
and `Cargo.lock` is unchanged. The branch changes nothing under `.github`.

The head has 187 tests more than the base: 170 at `bfe9a1a`, 12 in the fix wave (core 4, `lazymkvctl` 2, the engine's
own tests 2, the whole-job tests 4) and 5 in the correction round (core 1, `lazymkvctl` 3, the whole-job tests 1); the
branch marks none `#[ignore]`. A test that pinned a refusal this pull request lifts was rewritten to what now happens,
and the task reports name each one. One timing test, `ocr_driver::a_worker_exit_101_is_exited_and_quotes_no_stderr`, in
a crate this branch does not touch, failed once under load in the runs of Tasks 7 and 9 and passed alone and in its own
target; it passed in the whole runs at `bfe9a1a` and on the head.

New files and what each proves:

- `crates/core/src/review_tv.rs`: the show's block and lines, the answers and their checks, the grouped track points and
  the rendering of a show's sheet, with 56 unit tests. Among them the sheet as a golden
  (`the_sheet_of_an_unknown_tv_disc_is_the_designs_example`) and `a_filed_jobs_sheet_has_no_session_default`.
- `crates/dev/src/cmd/episode_order.rs` and `crates/dev/tests/episode_order.rs`: the measurement's command, with 8
  tests. They prove that the four pinned series discs are counted as their summaries say, that a disc whose episodes
  fall in title order but not source order is counted so, that an extra of episode length is counted as a title that is
  no episode, that a record with no scan log and one none of whose titles match are skipped under their causes, that an
  unreadable folder or a missing argument exits 2, and that the command is reached through its row of the command
  table.
- `crates/ctl/src/review_cmd/episodes.rs`: the guided flow of a show's sheet. Its 30 new tests are in
  `crates/ctl/src/review_cmd/tests.rs`. They prove that the show and season are asked first and the sheet is asked
  again, that Enter on every line sends each suggestion as an explicit answer, that a typed number, range, other season
  and `n` are sent as typed, that a wrong answer is asked again, that a group is answered once and `e` asks each title,
  that the one-line form sends what the guided answers send, that `r` discards and remembers (and is not offered when
  every fitting title was ripped), that `discard --remember` sends the identity, that a v2 document is not read, and
  that a film's sheet is asked and answered as before.
- `crates/fake-tools/tests/engine_tv_sheet.rs`: 45 whole-job tests on stand-in tools. They hold: the sheet asked for a
  show (built for it, saving nothing; the plan's own show using the job's record; TMDb down; nothing fetched when
  nothing is asked); an unknown disc held, answered and filed; approvals (one title answered, an identity with a
  season, a show not in hand fetched first, TMDb silent refusing and saving nothing, a restart between, another season
  or show named); refusals (`approve` while an episode has no number, two titles with one episode, no Shows folder);
  discard and remember (a show, a film, a filed job refused, a discard with no identity as before, a remembered file
  that cannot be written); fix-after on a filed TV job (a number changed and the file moved, a season or a show
  changed and the empty folder removed, a trade of numbers, a title no longer wanted, a film given to a filed show and
  the reverse, a track answer on one episode); the next disc starting at the next episode and two discs ripped before
  either is reviewed; a show changed and its session written and the old one released; both wrong kinds; a filed disc
  put in again and filed by itself; a replay; no unrecorded URL; and a filed job's sheet with no default show.
- `crates/fake-tools/tests/ctl_engine.rs` has two new tests over the test pipe:
  `review_over_the_test_pipe_answers_a_tv_job` and `the_second_disc_answered_with_enter_files_and_closes_the_session`.
- The fix wave's new tests, and what each proves. In core: `one_answered_episode_names_the_titles_that_stand` (lines
  that stand are filled as before, on a mapped disc, a held one and a filed one);
  `a_season_answer_beside_numbers_of_another_season_is_refused`; `a_tv_plans_sheet_counts_no_unripped_episode` (so `r`
  is not offered); `a_film_given_alone_on_a_tv_plans_titles_is_refused` (and a film plan's own sheet with the identity
  alone passes). In `lazymkvctl`: `the_one_line_form_naming_some_titles_beside_suggestions_is_refused` (exit 2, sentence
  20, only the `review` request, with and without `--yes`); `a_filed_films_own_film_typed_again_sends_nothing`. In the
  engine: `a_linked_season_folder_and_its_target_stay` (a symbolic link to an empty folder; the link, its target and the
  show folder stay); `the_deepest_root_holding_a_path_is_its_root`. Whole jobs:
  `a_season_answer_alone_on_a_filed_show_is_refused_and_nothing_changes`;
  `approve_with_no_sheet_does_not_file_suggestions` (the job's scan file removed; refused with the build's error;
  nothing filed); `a_film_given_alone_on_a_tv_disc_is_refused`; and in `engine_tv.rs`
  `the_unknown_second_discs_scan_differs_from_the_mapped_ones_in_its_volume_name_only`. Changed to what now happens:
  `one_answered_episode_beside_suggestions_is_refused` (core, was `one_answered_episode_names_every_title_as_shown`),
  `an_approval_answering_one_title_beside_suggestions_is_refused` (whole job, was
  `an_approval_answering_one_title_files_the_others_as_their_lines_show`), and the tests that had relied on the fill now
  answer every title. Failing first was shown for each new test by putting the old behaviour back by hand, except for
  item H, which tightens a test of behaviour that already worked.
- The correction round's tests (5 new; each but one failed first with the change switched off). In core:
  `a_line_answered_as_it_stands_in_another_season_than_the_answered_one_is_kept` (lines standing in season 3 but one in
  season 2: `season=3` plus that title answered as it stands, `s2e5` or `S2E5`, is kept and `check` passes; season 3's
  own line answered as it stands is still nothing; with no season answer the line's own word is still nothing;
  `season=3` alone is still refused). In `lazymkvctl`:
  `a_track_answer_on_a_filed_show_with_a_title_in_another_season_is_sent_and_not_refused` (Enter at identity, season and
  every line, then a group track answer; the request carries the season, all three titles and the subtitle answers, and
  `check` passes); `enter_everywhere_on_a_filed_shows_standing_lines_sends_nothing` (one season and two seasons: nothing
  is sent and the no-change sentence is said; it passes with and without the change, so it is the one that did not fail
  first, and pins that the change does not turn "no change" into a request);
  `another_season_with_enter_on_every_line_sends_every_line_in_its_own_season` (the season changed from 3 to 2, Enter on
  every line: the request is season 2 plus all three titles in season 3 at their numbers, then "File it again?"). Whole
  job: `refinalise_with_no_answer_and_no_sheet_on_a_filed_show_has_nothing_to_file_again` (a filed show with
  `tv_unmapped` written into its state and its scan removed: `refinalise` with no answer says there is nothing to file
  again, the job stays filed and no file changes). The minor pin is an added case of
  `a_title_with_numbers_but_no_season_is_refused`: the same numbers suggested with no season, answered `s3e1` with or
  without `season=3`, are refused with sentence 20; no code changed there. The track-answer and the season-change tests
  also run the printed one-line form again and assert it sends the request the guided answers sent.
- The scenario folders `tv-unknown-season`, `tv-unknown-season-d2` and `movie-direct-episodes` under
  `corpus/scenarios/`; every value in them is made up.

New tests were also added to `crates/core/src/review_doc.rs`, `plan/tv.rs`, `plan/mod.rs`, `plan/kind.rs`,
`remembered.rs` and `ipc.rs`; to `engine_ipc.rs` and `engine_unsure.rs` under `crates/fake-tools/tests/`; and to the
unit tests of `file_phase.rs`, `identity.rs`, `store.rs`, `saved.rs` and `refetch.rs`.

### CI's first run (2026-12-17, on `1e15863`)

CI ran on the pull request's merge with main `d6cfba0`, so its counts include main's newer tests.

| System | Passed | Failed | Ignored |
|---|---|---|---|
| ubuntu-24.04 | 5366 | 0 | 5 |
| macos-latest | 5316 | 0 | 5 |
| windows-latest (stopped at its first failing file) | 709 | 2 | 0 |

The other jobs passed: the layer-2 smoke job on Windows, the Windows package dry run, the minimal FFmpeg build, the
repository guards, the crate notices, the OCR models and CodeQL.

The Windows job built every crate and then failed two tests of `engine_tv_sheet.rs`,
`a_fix_after_changes_an_episode_number_and_the_file_moves` and `a_filed_episode_marked_not_wanted_has_its_file_deleted`,
both for one fault of the tests. Each built the job.log line it expects from the Shows folder joined with a name that
has `/` between its parts; Windows prints such a path with `/` there, while the engine's own path has `\`. The engine's
two lines were right, and the other 43 tests of the file passed. `3fadb39` joins each part by itself (`in_shows`), so
the expected path prints as the engine's does on every system; the file's 45 tests pass on the Mac after it.

The Windows job stops at its first failing file, so the files after `engine_tv_sheet.rs` and the unit tests of
`lazymkv-core`, `lazymkv-clients`, `lazymkv-ctl`, `lazymkv-dev` and `lazymkv-engine` did not run there. Before the next
push the branch's new tests in that set were read once for faults that only Windows shows (a path compared as text, an
operating system's error text, links, names Windows refuses, line endings, the Windows branch of `remove_emptied`).
Nothing certain or likely was found. One thing is possible: `remove_emptied`'s unit tests expect `remove_dir` to
succeed at once, which a scanner holding a fresh folder open could make fail by chance.

A push cancels a running CI, so nothing is pushed while one runs.

### CI's second run (2026-12-17, on `e6cff3a`)

CI's second run was on the pull request's head `e6cff3a`, after `3fadb39` had fixed the two Windows tests.

| System | Passed | Failed | Ignored |
|---|---|---|---|
| windows-latest | 5425 | 0 | 14 |
| ubuntu-24.04 | 5366 | 0 | 5 |
| macos-latest | cancelled, no runner took the job | | |

The macOS job was cancelled because no runner took it. No step ran, so it is not a test failure. Pull request 74 was
squash-merged by the owner on 2026-12-17 as main `617fa57`.
