# Phase 4, pull request 4: cuts and leftovers

These are the notes of pull request 4 of phase 4, branch `claude/phase-4-cuts-and-leftovers`, written on 2026-12-18.
The pull request was opened as a draft on 2026-12-19, krcm0209/lazymkv#78. The branch was cut from main `bc73967`
(pull request krcm0209/lazymkv#73). The plan is
`docs/superpowers/plans/2026-12-18-phase-4-pr4-cuts-and-leftovers.md` ("the plan"), commit `acf6f16`, and the code
head is `8b77a88`, the fix wave that followed the whole-branch review. The design is
`docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), parts 9, 10 (source 3), 11, 12, 13 and 15, with
the calls Z4-10, Z4-13, Z4-20, Z4-33 and Z4-34. The notes of the pull requests before are
`docs/phase4/tv-on-the-sheet.md` and `docs/phase4/titles-left-out.md`. These notes are written for the owner and for
whoever builds pull request 5. "Ruling" below means a decision with its reason and its cost if it is wrong. The plan's
rulings are named T44-R1 to T44-R24, the two rulings made before the first task P1 and P2, and the rulings made while
the work ran T44-E1 to T44-E8. The work was recorded in a build ledger in a git-ignored folder; these notes carry
everything of it that matters.

The owner answered the plan's three questions on 2026-12-18 with "Yes, as recommended" (they are under "The owner's
answers to the plan's questions"). Those answers settle the three questions, the second of which is T44-R19. On
2026-12-19 the owner read the new sheets on the stand-ins and said "Words are fine" (question 1). Beyond these, none of
the rulings T44-R1 to T44-R24, P1, P2 and T44-E1 to T44-E8 has been ruled on by the owner in words.

## What this pull request delivers

The design's pull request 4 (part 14, item 4) has three parts. In the owner's terms:

- **Two cuts that nothing names cost one typed name (part 9).** When a held film's disc has two or more ripped titles
  that could each be the film, and TMDb gives the film's running time, the sheet shows each title's difference from
  that time. When exactly one title fits (within 3 %), it is proposed as the film and every other one as a named cut.
  Enter takes the proposal; for a cut it asks the name at once. Nothing is proposed when no title or more than one
  fits, and no name is ever proposed. The design's ending: two unnamed rivals are held, the sheet proposes the film,
  the owner names the other, and two editions file (`two_unnamed_rivals_are_proposed_named_and_filed` and
  `review_over_the_test_pipe_takes_the_proposed_film_and_cut`).
- **A disc of near-equal feature-length titles can be a film (part 10's third source).** When TheDiscDB has no record
  of the disc, the name's search leaves exactly one plausible result, its record is in hand and its running time fits
  the disc, the disc's kind is that result's kind. A film found this way on a disc that structure, a season marker or
  a play-all would have made TV is always held at 0.60 for the owner to confirm. The plan records whether the match
  could be read, and a replay follows that record. The design's ending: a scan of three alike feature-length titles
  with a film's record plans as a film (`three_alike_titles_that_fit_one_film_are_planned_as_the_film_held_and_filed`).
- **A TV disc copied whole can be answered (part 11).** A TV plan with no plannable title is copied whole and held, as
  before; its sheet is now a show's sheet over every title of the copy, with suggested episodes for the titles of
  episode length. The owner answers the show, the season and each line; only the titles given an episode are
  extracted, and they file into the Shows folder. A title not answered is not wanted. A DVD is still never copied: such
  a plan on a DVD fails with the disc left in. The design's ending: a TV plan with no title is copied, answered,
  extracted and filed (`a_tv_disc_copied_whole_is_answered_with_its_suggestions_extracted_and_filed` and
  `review_over_the_test_pipe_answers_a_copied_show`).

All of it is tested on stand-in discs only. The review document stays `lazymkv review document v3` and the protocol
stays at `v` 1: the new keys are optional and left out when empty. No new crate; `Cargo.lock` did not change. The
reducer gains no state and no row.

What it does not do, by the plan's "Not in this plan": suggestions that move up after a typed `n` (question 3); a
proposal at a hold after the copy of a film; naming a cut from its length, or new rows of the label table; a rule for
DVDs; anything on the mini PC. Real discs are pull request 5's.

### Task by task

Task 0 (the start) and Task 10 (the plans that changed, the reviews and these notes) make no code commit. The
commits, from `git log --oneline bc73967..8b77a88`, after the plan's `acf6f16`. The controller made every commit,
signed; a fix round is its own commit here.

- **Task 0, the start.** The baseline whole run on `acf6f16`: 5451 passed, 0 failed, 6 ignored, no warning. A build of
  main's `bc73967` was kept for the planner's before and after (see "The plans that changed").
- **Task 1, the proposal in the review document.** The new module `crates/core/src/review_cuts.rs` (`TmdbDiff`,
  `film_runtime`, `propose`, `diff_words`), the title item's optional keys `proposed` and `tmdb_diff`, the rows and the
  question's `[Enter = f]` or `[Enter = c]`, and the fixture `crates/core/tests/fixtures/review-doc-proposal.json`.
  Commit `43a2903` "phase 4: a held film's titles point proposes the film from TMDb's running time".
- **Task 2, Enter takes what the line shows.** In `lazymkvctl review`, Enter on a proposed title sends `feature`, or
  asks a proposed cut's name at once; the name prompt's new words; Enter on an empty name goes back to the title's
  question. Commit `cb9767b` "phase 4: Enter takes a proposed film or cut in lazymkvctl review".
- **Task 3, two unnamed rivals, whole.** The scenario `movie-direct-rivals-longer` and two whole jobs, one over the test
  pipe. No product change. Commit `40210b7` "phase 4: two unnamed rivals are proposed, named and filed".
- **Task 4, the kind's third source.** `KindSource::TmdbMatch`, `disc_kind` with the match, `lookup::kind_match`, the
  plan's record of the match, the forced hold (`HELD_BY_TMDB_MATCH`). Commit `a831fe5` "phase 4: one fitting TMDb match
  gives the disc's kind". Two fix rounds: `81d36a8` "phase 4: a plan made again reads the kind's match only where the
  earlier plan did" (T44-E1) and `201683f` "phase 4: a plan made again and a replay follow the plan's record of the
  kind's match" (T44-E2, which replaced T44-E1).
- **Task 5, a replay follows the plan's record.** `--planned FILE` on `lazymkv-dev plan` and `decide`, passed by the
  engine's relay and its own replays whenever the job's `state.json` holds a plan, and by `lazymkvctl`'s relayed
  `decide`. Commit `2a37750` "phase 4: a replay follows the plan's record of the kind's lookup". One fix round,
  `803cd2d` "phase 4: a whole job shows the replay follows the plan's record" (the scenario
  `movie-direct-record-late`, a whole job that proves `--planned`, and the helper of `engine_command.rs`).
- **Task 6, three alike titles and one film, whole.** The scenario `movie-direct-three-alike` and two whole jobs. No
  product change. Commit `32e2768` "phase 4: three alike titles and one fitting film plan as a film".
- **Task 7, the sheet of a show held after its copy.** `review_doc::after_copy` builds by the identity's kind;
  `review_tv::show_block_after_copy`, `COPIED_WHOLE_SHOW`, the `To play:` line and the line under the rows; `check`'s
  order at a show's copy hold. Commit `d5a8777` "phase 4: a show held after its copy has a sheet with episode lines".
  One fix round, `38ea9ff` "phase 4: an episodes answer with no number is refused at a show's copy hold".
- **Task 8, the engine takes a copied show's answers, whole.** The scenarios `tv-copy-plan`, `tv-copy` and
  `tv-copy-dvd`, and nine whole jobs in `engine_copy.rs`. The engine needed no change in behaviour: Task 7's document
  and the existing plumbing do it, and only three doc comments changed. Commit `8e0a868` "phase 4: a TV disc copied
  whole is answered, extracted and filed".
- **Task 9, `lazymkvctl` asks a copied show's questions.** `settle_the_sheet` no longer returns early at a copy hold;
  `guided_copied_show`; `NO_EPISODE_ANSWERED`; the whole-job helpers moved to `crates/fake-tools/tests/common/mod.rs`.
  Commit `98e6429` "phase 4: a copied show is answered from lazymkvctl review".
- **The fix wave after the whole-branch review.** 22 items in one commit, `8b77a88` "phase 4: the whole-branch review's
  fixes" (see "The whole-branch review").

## How each part looks to the owner

Every value in this part is made up. The sheets and runs are as the tests printed them. A temporary folder of the
test harness is written `<root>`, a job ID `<job>`, and a line in parentheses inside a block shortens repeated lines.

### Two rivals, one of which fits TMDb (Tasks 1 to 3)

The sheet of the whole job on `movie-direct-rivals-longer`, as `lazymkvctl review` printed it over the test pipe, with
the guided questions after it. The owner pressed Enter, Enter, typed `Extended Cut`, and answered `y`:

```
Held since 24 Oct. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the film.
   Several titles look alike, or the likeliest one runs far from the film's length.
   Titles t00-00800 and t01-00801 would be filed as one file.
   Say which is the film, name the other as a cut, or mark it not wanted.
   TMDb gives this film 119 min.
   Title t00-00800 fits it and is suggested as the film; each other title is suggested as a named cut, and you type its name.

   title t00-00800   1:59:10   12 chapters   0.0 GB   the film?       the length TMDb gives
   To watch: <root>/staging/<job>/rip/t00-00800/title_t00.mkv
   title t01-00801   2:08:00   12 chapters   0.0 GB   a named cut?    9 min longer than TMDb's 119 min
   To watch: <root>/staging/<job>/rip/t01-00801/title_t01.mkv

   As it stands: title t00-00800 the film, title t01-00801 the film.

Files as: <root>/library/Movies/Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv
Files as: <root>/library/Movies/Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv

title t00-00800 is:  f the film   c a named cut   n not wanted     [Enter = f]
title t01-00801 is:  f the film   c a named cut   n not wanted     [Enter = c]
Name of this cut, 1 to 32 characters, for example Extended Cut or Director's Cut. Enter goes back:
Your answers:
  title t00-00800: the film
  title t01-00801: the cut "Extended Cut"
File it now?  y yes   n not yet   x discard the job     [Enter = n]
To give these answers again without the questions:
lazymkvctl review <job> --answer "t00-00800 title=feature" --answer "t01-00801 title=cut Extended Cut" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

The job then files two files under the one film folder, `... - 1080p Theatrical Cut.mkv` and `... - 1080p Extended
Cut.mkv` (12 chapters and 0.0 GB are the stand-in scan's values).

- **The sentence after the point's own.** One of four: as above when one title fits; `TMDb gives this film 119 min. No
  title fits it, so nothing is suggested.`; `TMDb gives this film 119 min. 2 titles fit it, so nothing is suggested.`;
  `TMDb gives this film 119 min. A title has no length, so nothing is suggested.` The sheet prints a point's sentences
  one per line, so `TMDb gives this film 119 min.` stands on its own line and the rest on the next, where the plan's
  "New sentences" showed them as one wrapped line.
- **The row.** The proposal (`the film?`, `a named cut?`) in place of the role as it stands, then the difference: `the
  length TMDb gives`, `9 min longer than TMDb's 119 min`, `3 min shorter than TMDb's 119 min`. With no proposal the
  row keeps the role as it stands and still shows the difference. A row with no difference is as before.
- **`As it stands:` and `Files as:`** still say what stands before the answers, here both titles as the film at one
  path (the existing behaviour).
- **The name prompt** is the same for a proposed cut and a typed `c`. Enter on an empty name goes back to the title's
  question.
- **The one-line form** sends only the words given: `--answer` takes nothing from a proposal by itself.

### Another film picked on such a sheet (the fix wave, T44-E7)

When the owner picks a film at the identity question that is not the film the sheet was built for, `lazymkvctl` asks
the engine for the sheet of the picked film and asks the title questions from it, so the differences and Enter's
proposals are that film's. The `lazymkvctl` test's terminal, the input `1`, Enter, `Extended Cut`, Enter, `y`:

```
Held since 14 Nov. Identified by TMDb (0.90). 2 points need your answer.

1. Which film: made-up sentence.

   1. film   Made Up One (2001)   TMDb 11
   2. TV show   Made Up Show (2002)   TMDb 22
   3. film   Made Up Three   TMDb 33

   As it stands: film Made Up (2000), TMDb 900001.

2. Titles: made-up sentence.

   title t00-00801   1:40:00   12 chapters   0.0 GB   the film?
   title t01-00802   1:40:00   12 chapters   0.0 GB   a named cut?

   As it stands: title t00-00801 the film, title t01-00802 the film.

Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv
Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv

Which film or show is this? Type a number from the list, a name to search TMDb for, or "movie" or "tv" and a TMDb ID.     [Enter = leave it as it is]

Held since 14 Nov. Identified by TMDb (0.90). One point needs your answer.

1. Titles: made-up sentence.

   title t00-00801   1:40:00   12 chapters   0.0 GB   a named cut?
   title t01-00802   1:40:00   12 chapters   0.0 GB   the film?

   As it stands: title t00-00801 the film, title t01-00802 the film.

Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv
Files as: M:/Movies/Made Up (2000)/Made Up (2000) - 2160p.mkv

title t00-00801 is:  f the film   c a named cut   n not wanted     [Enter = c]
Name of this cut, 1 to 32 characters, for example Extended Cut or Director's Cut. Enter goes back:
title t01-00802 is:  f the film   c a named cut   n not wanted     [Enter = f]
Your answers:
  the film: Made Up One (2001), TMDb 11
  title t00-00801: the cut "Extended Cut"
  title t01-00802: the film
File it now?  y yes   n not yet   x discard the job     [Enter = n]
To give these answers again without the questions:
lazymkvctl review made-up-1 --answer "identity=movie 11" --answer "t00-00801 title=cut Extended Cut" --answer "t01-00802 title=feature" --yes
Accepted. The job is queued to file; watch it with: lazymkvctl watch
```

Enter at the identity question, or the sheet's own film, asks nothing again. A refusal of the second request ends the
run with exit 1, as on a show's sheet.

### Three alike titles that all fit (Task 6)

The film's sheet of the whole job on `movie-direct-three-alike`, planned with the record in hand: `(movie, tmdb_match)`,
held at 0.60 with `title_ambiguous` (and `multiple_features`). All three titles fit, so nothing is proposed:

```
Held since 24 Oct. Identified by TMDb (0.90). One point needs your answer.

1. Titles: lazymkv cannot tell which title on the disc is the film.
   Several titles look alike, or the likeliest one runs far from the film's length.
   The disc holds more than one title that looks like the film, and their contents differ.
   They may be different cuts.
   Titles t00-00800, t01-00801 and t02-00802 would be filed as one file.
   Say which is the film, name the other as a cut, or mark it not wanted.
   TMDb gives this film 119 min.
   3 titles fit it, so nothing is suggested.

   title t00-00800   1:57:10   12 chapters   0.0 GB   the film    2 min shorter than TMDb's 119 min
   To watch: <root>/staging/<job>/rip/t00-00800/title_t00.mkv
   title t01-00801   1:58:10   12 chapters   0.0 GB   the film    1 min shorter than TMDb's 119 min
   To watch: <root>/staging/<job>/rip/t01-00801/title_t01.mkv
   title t02-00802   1:59:10   12 chapters   0.0 GB   the film    the length TMDb gives
   To watch: <root>/staging/<job>/rip/t02-00802/title_t02.mkv

   As it stands: title t00-00800 the film, title t01-00801 the film, title t02-00802 the film.

Files as: <root>/library/Movies/Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv
(the same "Files as:" line three times)

title t00-00800 is:  f the film   c a named cut   n not wanted     [Enter = f]
```

Each line offers `[Enter = f]`, so Enter on every line would give three films, which the engine refuses; the owner
types the answers. The test's answer (the second title the film, the others not wanted) files one film.

The same disc planned while the TMDb record was late (the scenario `movie-direct-record-late` stacked on it) plans as TV
by structure with the mark `kind_lookup_pending` and is held for `tv_unmapped`. Its sheet is a film's sheet at once
(fix wave item F10): the plan's identity is the film that the name's search found, and a sheet takes its identity's
kind (T43-R6). Its titles point reads `Titles: this looks like a TV disc, and no database says which episodes its
titles are. TMDb gives this film 119 min. 3 titles fit it, so nothing is suggested.`, each title stands as `episode`,
and the differences are -2, -1 and 0 minutes. A review asked with the film's identity gives the same sheet. Answered as
the film, it files the same one film.

### A TV disc copied whole (Tasks 7 to 9)

The whole job on `tv-copy-plan` and `tv-copy`: a Blu-ray of nine titles, three of 22:00 that are each two clips of
11:00, and the six clips. The three are dropped as play-alls of the clips, so the plan is TV with no title, in copy
mode, and the job is held after the copy; its sheet has the identity's point and the episodes' point. `lazymkvctl
review` over the test pipe, the owner's input in angle brackets:

```
Held since 24 Oct. A TV disc that TheDiscDB does not know. Two points need your answer.

1. Which show: TMDb has one show called "Stand-in Sketches".
   1. TV show   Stand-in Sketches (2014)   TMDb 900221

2. Episodes: 3 titles are long enough to be episodes.
   The disc was copied whole.
   Say which titles are episodes.
   Nothing is extracted until you do.
   Each title names a file of the copy to play.
   The season is not known.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.

   Season?  Type a number, or 0 for the specials.
   title 1   22:00   episode 1
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00003.m2ts
   title 2   22:00   episode 2
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00005.m2ts
   title 0   22:00   episode 3
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
   title 3   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
   title 4   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00002.m2ts
   title 5   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00003.m2ts
   title 6   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00004.m2ts
   title 7   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00005.m2ts
   title 8   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00006.m2ts
   Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Which film or show is this? Type a number from the list, a name to search TMDb for, or "movie" or "tv" and a TMDb ID.     [Enter = leave it as it is]
<owner presses Enter>
Season?  Type a number, or 0 for the specials.
<owner types 1 and presses Enter>

Held since 24 Oct. A TV disc that TheDiscDB does not know. Two points need your answer.

1. Which show: TMDb has one show called "Stand-in Sketches".
   1. TV show   Stand-in Sketches (2014)   TMDb 900221

2. Episodes: 3 titles are long enough to be episodes.
   The disc was copied whole.
   Say which titles are episodes.
   Nothing is extracted until you do.
   Each title names a file of the copy to play.
   You answered season 1.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.

   Season?     [Enter = 1]
   title 1   22:00   episode 1       "Sketch One"     TMDb 22 min
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00003.m2ts
   title 2   22:00   episode 2       "Sketch Two"     TMDb 22 min
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00005.m2ts
   title 0   22:00   episode 3       "Sketch Three"   TMDb 22 min
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
   title 3   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
   title 4   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00002.m2ts
   title 5   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00003.m2ts
   title 6   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00004.m2ts
   title 7   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00005.m2ts
   title 8   11:00   no suggestion
   To play: <root>/staging/<job>/backup/BDMV/STREAM/00006.m2ts
   Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: <root>/library/shows/Stand-in Sketches (2014) {tmdb-900221}/Season 01/Stand-in Sketches (2014) - S01E01 - Sketch One.mkv  and 2 more

Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
title 1   22:00   episode 1   "Sketch One"   TMDb 22 min
To play: <root>/staging/<job>/backup/BDMV/STREAM/00003.m2ts
<owner presses Enter>
title 2   22:00   episode 2   "Sketch Two"   TMDb 22 min
To play: <root>/staging/<job>/backup/BDMV/STREAM/00005.m2ts
<owner presses Enter>
title 0   22:00   episode 3   "Sketch Three"   TMDb 22 min
To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
<owner presses Enter>
title 3   11:00   no suggestion
To play: <root>/staging/<job>/backup/BDMV/STREAM/00001.m2ts
<owner presses Enter>
(titles 4 to 8 the same way, each with its own file to play)
Files as: <root>/library/shows/Stand-in Sketches (2014) {tmdb-900221}/Season 01/Stand-in Sketches (2014) - S01E01 - Sketch One.mkv
Files as: <root>/library/shows/Stand-in Sketches (2014) {tmdb-900221}/Season 01/Stand-in Sketches (2014) - S01E02 - Sketch Two.mkv
Files as: <root>/library/shows/Stand-in Sketches (2014) {tmdb-900221}/Season 01/Stand-in Sketches (2014) - S01E03 - Sketch Three.mkv
To give these answers again without the questions:
lazymkvctl review <job> --answer "identity=tv 900221" --answer "season=1" --answer "t00-00803 episode=3" --answer "t01-00801 episode=1" --answer "t02-00802 episode=2" --answer "t03-00011 episode=not_wanted" --answer "t04-00012 episode=not_wanted" --answer "t05-00013 episode=not_wanted" --answer "t06-00014 episode=not_wanted" --answer "t07-00015 episode=not_wanted" --answer "t08-00016 episode=not_wanted" --yes
Accepted. The titles are extracted from the copy now.
```

The job then extracts exactly the three titles, never the clips, files `S01E01` to `S01E03` under the Shows folder and
stores the season's session with the three episodes.

- **The questions.** The show, the season, then each title's line. No track is asked and there is no last question, as
  on a copied film (T36-R10): the answers are sent after the last line. With no identity the first sheet shows the
  suggested numbers without names (T44-E3); the sheet is asked again with the show and the season, which gives the names
  and the `Files as:` line.
- **Enter at the identity question** sends the show the sheet was built for, here `identity=tv 900221` though the owner
  only pressed Enter (T44-E8). The one-line form sends only what was typed.
- **Every line answered `n`** prints `Not answered: which titles are episodes. Nothing is extracted until one is
  answered.` and sends nothing.
- **A film picked** at the identity question leads to the film's copy sheet and questions, and the job files one film.
- **The DVD** of `tv-copy-dvd` (six 11-minute titles and a season marker in its label) plans as TV with no title and
  fails with sentence 22, the disc left in.
- **The line under the rows**, `Each title:  Enter = as shown, or not wanted where nothing is shown ...`, is printed on
  the sheet and again before the first question, as at the gate.

### A play-all at a copy hold (the fix wave, T44-E6)

At a copy hold a play-all of other episode-length titles is no longer suggested. Its row stays, with no suggestion,
and Enter on it answers not wanted. The episodes' point of the sheet of the core test with a 66-minute play-all of the
three episodes, no identity yet (the sheet's head and its first point are left out here):

```
2. Episodes: 4 titles are long enough to be episodes.
   The disc was copied whole.
   Say which titles are episodes.
   Nothing is extracted until you do.
   Each title names a file of the copy to play.
   The season is not known.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.

   Season?  Type a number, or 0 for the specials.
   title 1   22:00     episode 1
   To play: S:\staging\job-1\backup\BDMV\STREAM\00001.m2ts
   title 2   22:00     episode 2
   To play: S:\staging\job-1\backup\BDMV\STREAM\00002.m2ts
   title 0   22:00     episode 3
   To play: S:\staging\job-1\backup\BDMV\STREAM\00000.m2ts
   title 3   11:00     no suggestion
   To play: S:\staging\job-1\backup\BDMV\STREAM\00003.m2ts
   (titles 4 to 7 the same)
   title 8   11:00     no suggestion   not in the copy's scan
   title 9   1:06:00   no suggestion
   To play: S:\staging\job-1\backup\BDMV\STREAM\00009.m2ts
   Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
```

Before the fix the 66-minute title, whose playlist sorts first, took episode 1 and every real episode moved one on.
The count line still says 4 titles are long enough to be episodes, the play-all among them (see "Known limits").
Title 8 is a title the copy's scan lacks: it has no `To play:` line and takes no episode.

## The owner's answers to the plan's questions (2026-12-18, "Yes, as recommended")

1. **The words** on the sheet and in the questions are those of the plan's "New sentences", with `[Enter = f]` for the
   design's `[Enter = film]`. The owner reads them on a stand-in's sheet before the pull request is marked ready; a
   correction is its own commit. Read on 2026-12-19, as the sheets under "How each part looks to the owner" with each
   new sentence listed: "Words are fine". No word was changed.
2. **A copied TV disc: a title the owner does not answer is not wanted** and is not extracted, as on a copied film
   (T36-R9). Built as T44-R19.
3. **Suggestions that move up after a typed `n`** on a TV line are left for later, not in this pull request, which
   then holds exactly the design's three parts.

## Rulings

### The plan's rulings (T44-R1 to T44-R24), and what was built for each

Cuts (design part 9):

- **T44-R1 (where).** Built: `propose` is called only from `review_doc::build`'s film branch at a gate hold; a hold
  after the copy returns earlier and a filed job is excluded
  (`a_hold_after_the_copy_and_a_filed_job_propose_nothing`). If wrong: a proposal where nothing is ripped.
- **T44-R2 ("no settled role").** Built: a title item that stands as `feature` or `episode`; a named cut and not wanted
  are settled; two or more such titles are needed. The fix wave (item F2) also leaves out a title that was never
  extracted, as "a ripped title" says. The check that the point takes answers is that it has title items, which the
  final review judged equal on the film branch (see "Known limits").
- **T44-R3 (the running time).** Built as `review_cuts::film_runtime`: the record's running time only when the record
  is the film the sheet is built for (`with.identity`, else the plan's identity); a show's record, another film's, a
  record with no running time or with 0 gives nothing (`a_record_that_is_not_the_sheets_film_changes_nothing`; the 0
  case was added in the fix wave, item F5).
- **T44-R4 (the difference).** Built as written: the seconds less the minutes times 60, rounded to the nearest whole
  minute (half away from zero); "fits" is `lookup::within` on the seconds (`fits_is_on_the_seconds`: 7354 s fits a
  119-minute film's 3 %, 7355 s does not, both read +4 min).
- **T44-R5 (the proposal).** Built as written, with the four sentences of "New sentences".
- **T44-R6 (in the document).** Built: `Item.proposed` and `Item.tmdb_diff`, each left out when empty; `check` does not
  read them; the new fixture `review-doc-proposal.json`; a document without them reads.
- **T44-R7 (Enter).** Built in `lazymkvctl`'s guided questions: Enter on a proposed film sends `feature`, also where
  the title already stands as the film; on a proposed cut it asks the name at once; Enter on an empty name goes back to
  the question; `--answer` takes no proposal. Widened by T44-E7 (another film picked asks the sheet again). The fix
  wave (item F4) counts only `feature` and `cut` as a proposal, so an unknown word from a newer engine is shown and
  answered as no proposal. As built, a typed word equal to what stands on a proposed title is also sent (the request
  is the same; only the printed one-line form differs).
- **T44-R8 (no name is proposed).** Built: only one title is ever proposed as the film; a cut's name is typed, and
  `check` refuses a repeated name as before.

The kind (design part 10, source 3):

- **T44-R9 (the new source).** Built: `KindSource::TmdbMatch`, written `tmdb_match`, after `discdb` (`ALL` has seven),
  and the kind's sentence `the disc is a movie: one TMDb match fits (phase 4 design, part 10)`. Amended by T44-E2: a
  plan the match decides also carries the key `kind_match_fit`, so it changes in `kind_source`, one sentence and one
  key (`a_film_the_match_only_names_changes_in_its_source_one_sentence_and_the_one_key`).
- **T44-R10 (when it is read).** Built in `lookup::kind_match`: no TheDiscDB record in hand (either kind of record,
  also one that states no kind), a name that is not generic, exactly one plausible result by the identification's own
  rule (H1 included), that result's record in hand, and nothing pending. The owner's kind skips it.
- **T44-R11 ("fits").** Built on the existing checks: a film by `movie_runtime_ok` over every group's seconds; a show
  by `tv_runtime_ok` over the episode-length groups that are no play-all, against the season in the name or the whole
  show. `tv::without_play_all` moved above the kind so those groups are in hand.
- **T44-R12 (the record in the plan, Z4-33).** Amended by T44-E2: the plan records two keys, `kind_lookup_pending`
  (the match could not be read, with its sentence) and `kind_match_fit` (it was read and gave the kind), each left out
  when false; `LookupInputs.kind_match_closed` became `kind_match_record` (`Pending`, `Fit` or `No`). A plan made again
  and a replay follow that record. A plan made again with the owner's kind has neither key (Task 6's whole job).
- **T44-R13 (the hold, Z4-34).** Built: `MoviePlan::hold_ambiguous` with `HELD_BY_TMDB_MATCH`, put on the film's plan
  after rule 4, since rule 2's second pass replaces the whole movie plan and would drop an earlier hold. Rule 3.1's
  play-all on such a film adds the sentence `... but the TMDb match is a film (phase 4 design, part 10), so rule 3 runs
  without 3.1` and rule 3 runs without it; rule 3.5's hold still applies.
- **T44-R14 (the match gives a show).** No new code: the match makes the kind TV and the existing unmapped path holds
  it with `tv_unmapped`. Two plan tests were rewritten to it, as the plan said.
- **T44-R15 (the replay).** Built: `--planned FILE` on `lazymkv-dev plan` and `decide`; the engine's relay passes it
  last among the replay flags, after `--again` when there are answers, whenever the job's `state.json` holds a plan,
  and the engine's own replays do the same; `lazymkvctl` makes a relayed `decide`'s path absolute. A file that is
  missing or does not parse exits 2, as `--again`'s does. Amended by T44-E2 (the record followed is pending, fit or
  neither); the help text says so since the fix wave (item F7).

A TV plan in whole-disc copy mode (design part 11):

- **T44-R16 (the sheet's kind).** Built: `review_doc::after_copy` picks the kind with `review_tv::sheet_kind`. A show,
  or a TV plan with no identity, gets a show's sheet; a film gets phase 3's film copy sheet. T43-E49 is lifted. The
  fix wave (item F16) compares the whole film copy sheet with the one built before: equal.
- **T44-R17 (nothing stands).** Built: every item stands as nothing, the plan's not-wanted roles are no answer, and
  every offered title has an episode item and a line.
- **T44-R18 (the suggestions).** Built as `review_tv::show_block_after_copy`: offered titles that the copy's scan
  holds, that pass spec 8.2's candidate filter and whose group is of episode length, ordered and suggested by the
  gate's own functions (the gate's `show_block` was split into helpers both use, its output unchanged). Amended by
  T44-E6: a play-all among those titles is dropped. With no identity the lines are as at the gate (T44-E3).
- **T44-R19 (a title not named is not wanted).** Built: `naming_every_title` names every unnamed title not wanted at a
  hold after the copy, and `lazymkvctl` sends an explicit word for every line it asked.
- **T44-R20 (`check`).** Built in this order: a track or collision answer (sentence 15), no title answer (sentence 11),
  then `check_episodes` with a title not offered (sentence 21), the title the copy lacks (sentence 13) and answers that
  want no title (sentence 12). Task 7's fix round added a refusal before sentences 13 and 12: an episode answer with no
  number gets the gate's sentence 20, which the protocol's JSON could otherwise pass.
- **T44-R21 (the questions).** Built in `lazymkvctl` (`guided_copied_show`): the show, the season, each line; no
  track question and no last question. It prints the `Files as:` lines and the one-line form before sending, as a
  copied film's run prints its one-line form.
- **T44-R22 (to play).** Built: each row is followed by `To play:` and its file of the copy; the show block has no
  folder to play from. `Files as:` is still printed when a line has a path, which Task 7's review judged compliant
  (the "folder" of the ruling is the block's play-from folder).
- **T44-R23 (after the approval).** Built with no engine change in behaviour: the approval's after-copy branch, the
  record's fetch, the saved answers, the extraction and the file phase already did it once Task 7's document was a
  show's. Three doc comments changed. A restart between the approval and the extraction extracts the same three titles
  (`a_restart_between_a_shows_approval_and_the_extraction_extracts_the_same_three_titles`).
- **T44-R24 (a DVD).** Built: a TV plan with no title on a DVD fails with sentence 22 and the disc left in, on its own
  scenario (T44-E5).

### How the build was run (P1, P2, and the rest)

- **The controller commits.** An implementer never commits, stages, pushes or stashes. The controller made every
  commit, signed, with no attribution, after `scripts/phase0/check-names.sh` exited 0. A fix round is its own commit.
- **Each task had its own review.** Tasks 1, 3, 5, 6 and 9 were reviewed by a sonnet reviewer and Tasks 4, 7 and 8 by
  an opus reviewer; Task 2's review was clean. Fix rounds ran in Task 4 (two), Task 5 (one) and Task 7 (one), each
  followed by a scoped re-review (Task 4's first round and Tasks 5 and 7 by sonnet, Task 4's second round by opus).
  The other tasks were approved without one.
- **No whole test run while an implementer edits the tree.** Whole runs were made at Task 0, after Task 9 and after the
  fix wave.
- **The Mac's command.** Every cargo command ran with `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo ... --locked --offline`. The Mac has no clippy and no
  rustfmt; lines were checked for 120 columns.
- **P1 (Task 1's render test).** The test pins the forms of "New sentences" (the point's added sentence, `the film?`,
  `a named cut?`, the difference words) with the fixture's own values, such as `19 min shorter than TMDb's 119 min`,
  since the plan's block is an illustration and the fixture is what the test builds. If wrong: one test's expected
  text.
- **P2 (tests between Tasks 7 and 9).** Task 7's implementer also ran the engine's, `lazymkvctl`'s and the whole-job
  tests that pin a TV copy hold's document; a test failing only because that document now has a show was to be
  updated and listed, any other failure reported. It keeps every commit green. None needed changing. If wrong: a pin
  updated one task early.

### The execution rulings (T44-E1 to T44-E8)

In the order they were made.

- **T44-E1 (Task 4's first fix round; superseded by T44-E2, kept here as the record).** With an earlier plan in the
  inputs and no kind from the owner, the fresh pass read the match only when the earlier plan's `kind_source` was
  `tmdb_match`, and otherwise none; the mark and its sentence of a plan made again were exactly the earlier plan's.
  Why: T44-R12 says a plan made again follows the earlier plan, and `made_again` keeps the earlier kind, so the fresh
  pass must be made under the kept kind; Task 4's review had found a plan made again whose evidence and identity
  reviews were computed under the match's kind while it kept another. Cost if wrong: a job planned before this build
  never gains the match on a plan made again (its kind is kept either way). It was superseded because Task 5 found it
  broke two `compare_job` whole jobs: a job answered with title roles is made again with the source `owner`, and a
  replay of that saved plan then no longer read the match, so the kind's sentence differed.
- **T44-E2 (Task 4's second fix round; replaces T44-E1, amends T44-R12 and T44-R15).** The plan records what its fresh
  pass did with the kind's match in two optional keys of `PlanEvidence`, each left out when false:
  `kind_lookup_pending` (could not be read) and `kind_match_fit` (read and fit). A plan made again and a replay told
  the plan with `--planned` follow that record when the owner gives no kind: pending gives no match, the mark and the
  sentence; fit reads the match from the inputs with the pending check left out (the data must still be there and
  fit); neither gives no match, no mark and no sentence. `LookupInputs.kind_match_closed` became
  `kind_match_record: Option<KindMatchRecord>` (`Pending`, `Fit`, `No`). Why: the source alone cannot carry the fact,
  since `made_again` turns it to `owner`, and a replay must reproduce the plan, not decide afresh from lookup flags that
  change after the plan (Task 4's concern, which Task 5 confirmed). Cost if wrong: one more optional key in a plan
  document whose kind came from the match, so T44-R9's "changes in `kind_source` and one sentence only" becomes "and
  one key".
- **T44-E3 (Task 7).** With no identity, a show's copy sheet gives its lines exactly what the gate's sheet gives with
  no identity: suggested numbers, no names. The brief's "lines with lengths only" was loose, and T44-R18 says "as at
  the gate". Why: one rule for both holds, and `lazymkvctl` asks the show and the season first and then asks the sheet
  again. Cost if wrong: suggested numbers shown on a sheet nobody reads before naming the show.
- **T44-E4 (Task 7).** Sentence 28 (no Shows folder is set) is not shown at a copy hold. Why: its words ("Nothing was
  filed ... file the job again") are untrue there, and the job is held again at the gate after the extraction, where
  they are true. A warning at the copy hold needs new words and is left as a known limit. Cost if wrong: the owner
  learns of the missing folder one step later; the extraction is kept. Since 2026-12-28 the sentence ends with "then
  answer this review", and an approval at either hold takes the folder that is set by then (spec 4.5).
- **T44-E5 (Task 8).** The DVD scenario is its own scan (11-minute titles and a season marker in the label), not "the
  same plan on a DVD scan". Why: the play-all rule is never applied on a DVD, so the Blu-ray's shape would plan its
  22-minute titles as episodes in Direct mode on a DVD; the scenario only has to give a TV plan with no title on a DVD.
  Cost if wrong: T44-R24 is proven on one shape only.
- **T44-E6 (the whole-branch review; amends T44-R18).** At a show's copy hold, among the offered titles of episode
  length, a play-all of other episode-length titles is dropped (`tv::without_play_all` over the episode-length groups
  only) before suggesting; its row stays, with an empty line. Why: the gate never suggests a play-all, and the owner's
  first real sheet was off by one for the same class of reason. Cost if wrong: a long title built from the same
  segments as shorter episode-length titles that really is an episode gets no suggestion, and the owner types its
  number.
- **T44-E7 (the whole-branch review; extends T44-R7).** At a gate-held film's sheet, a film picked at the identity
  question that is not the film the sheet was built with makes `lazymkvctl` ask the sheet again for that film before
  the title questions, so the differences and Enter's proposals are the picked film's. Why: before it, Enter down the
  sheet could file a title as the picked film because it fit the other one (final review finding A1). Cost if wrong:
  one more request with one more TMDb fetch, and the sheet printed a second time, for an owner who picks another film.
- **T44-E8 (the whole-branch review).** The one-line form sends only what was typed, at a show's copy hold too; a
  standing but unsettled show is not sent on the owner's behalf there (in the guided form, Enter at the identity
  question is the owner's word, and the sheet's show is sent). The second hold at the gate that follows is what a
  film's copy hold already does (T36-R10). Pinned by a kept whole job and a `lazymkvctl` test. A line telling the owner
  of the second hold needs new words and goes to the owner's list. Cost if wrong: an owner who types the one-line form
  without `identity=` waits for an extraction and is then asked only the show.

### The whole-branch review

Three opus reviewers read the branch by part, each with the plan, the design, its part's diff and the rulings: A, the
cuts (`acf6f16..40210b7`); B, the kind (`40210b7..32e2768`); C, the copy (`32e2768..98e6429`). Each said "ready to
merge with fixes". None found a Critical issue.

- **A (cuts).** T44-R1 to R8 and the sentences as written; `--answer` takes nothing from a proposal. One Important
  finding: a different film picked at the identity question kept the old film's proposals on Enter (A1, settled by
  T44-E7). Minor: a title never extracted was counted as unsettled (A2); two doc comments named a user that does not
  use them (A3); an unknown `proposed` word was shown as no proposal but Enter sent the standing word (A4); no test of a
  running time of 0 (A5); Task 2's cut-name test ended its input at the wrong question (A6).
- **B (the kind).** Every path that makes a plan follows one record; T44-E2 a sound repair; backward reading tested; no
  Critical or Important finding in the code. Findings: the help text of `--planned` and the doc of `replay_options`
  still described the superseded rule (B1, close to Important); ragged doc lines in `plan()` (B2); lines over 120
  columns in `compare_job.rs` (B3); the late-record three-alike test never read a sheet, and nothing covered design 8.4
  with part 9 end to end (B4).
- **C (the copy).** T44-R16 to R24 and the sentences as written; the gate's show block shared; the gate's and a film's
  copy behaviour unchanged. Two Important findings: a play-all of the episodes was suggested as an episode at a copy
  hold (C1, settled by T44-E6), and the one-line form at a show's copy hold sends no identity unless typed, so the job
  is extracted and held again at the gate while the client says only that it was extracted (C2, ruled as built by
  T44-E8 and pinned by tests).

One fix wave, one opus implementer, 22 items (F1 to F22), commit `8b77a88`. Product behaviour changed in F1 (T44-E7),
F2, F4 and F11 (T44-E6), each test first:

- **Part A:** F1 another film asks the sheet again; F2 a title never extracted is not counted; F3 the doc comments; F4
  only `feature` and `cut` are a proposal; F5 a running time of 0; F6 the cut-name test's input.
- **Part B:** F7 the words of `--planned` (help of `plan` and `decide`, doc of `replay_options`); F8 `plan()`'s doc
  paragraph rewrapped, words unchanged; F9 `compare_job.rs` rewrapped; F10 the late-record three-alike test reads both
  sheets. F10 found the held sheet is a film's sheet at once (see "Three alike titles that all fit"); no product code
  changed.
- **Part C:** F11 no play-all suggested at a copy hold. Its first failing run did not fail as described, because the
  fixture gave every title 1 GB, so the picture rule already left the play-all out; with the play-all at the bytes of
  what it plays (3 GB, 2 GB for a 44-minute one) it took episode 1 and moved every episode one on, as the review said.
  F12 a kept whole job for the one-line form with no identity (extracted, held again at the gate with
  `identity_ambiguous` alone, nothing filed); F13 a `lazymkvctl` test that such a request carries no identity; F14
  `tv_held` asserts the plan's kind source (`structure`); F15 a doc comment rewrapped; F16 the whole film copy sheet
  compared (equal); F17 a test renamed to say what it asserts; F18 `tv-copy-dvd`'s scan label made equal to its
  `disc.json` label (the plan byte-identical) and the DVD job asserts `season_marker`; F19 `approval`'s doc comment;
  F20 the "To give these answers again" block printed by one helper (output unchanged); F21 a comment on a line form
  that cannot occur at a copy hold; F22 a whole job where parts B and C meet: the copied show, filed, then `compare-job`
  over it finds no difference.

One existing test's expectation changed in the wave beyond those named:
`the_identity_is_asked_before_the_titles_and_the_tracks`, which picks another film on a gate sheet with a title
question and so now sends a second `review` request (F1).

The scoped re-review of the fix wave (one opus reviewer, the wave's diff) found every one of the 22 items addressed,
no new breakage and no assertion weakened. It confirmed that F10's changed expectation follows T43-R6 and hides no
defect, and that F11 drops only a title that is exactly two or more other episode-length titles joined, so an episode
with segments of its own keeps its suggestion. It named three small points, left as built: another film picked costs
one more `review` request and one more TMDb fetch; the "long enough to be episodes" count includes the play-all that
gets no suggestion; and the compare of the copied show's job asserts the relayed plan's kind and mode, not its kind
source.

Left as built, and why: the items under "Known limits" below, among them those each reviewer named as known limits,
and the points under "For the owner to check".

## The plans that changed (design part 13, Z4-30)

No recorded plan changed. `lazymkv-dev plan` and `decide` were run with a build of main's `bc73967` (before) and of
`98e6429` (after Task 9), over the pinned and stand-in scans and, with the private evidence clone, its recordings and
scan logs, by the method of pull request 2. The fix wave changed no planning code: in `plan` only doc comments, and
beside them the words of `--planned`'s help and two doc comments in the engine.

- **90 calls on each build, none differs.** The exit codes are equal on both: 83 exit 0, 3 exit 1 and 4 exit 2.
- **The kinds and their sources** of the 86 outputs that hold one, on the head: a movie by default 49, by TheDiscDB
  19, by the owner 2; TV by TheDiscDB 9, by a play-all 3, by a season marker 1, by structure 3.
- **The third source fires on none.** No output has `kind_match_fit` or `kind_lookup_pending` true. This is expected:
  no recording holds a full TMDb record that fits while TheDiscDB is silent, so none can show the new source. The real
  disc of this shape is acceptance item 4 of pull request 5. The plan's two groups ("the kind or the titles changed";
  "only `kind_source` and its sentence changed") are therefore both empty.
- **One stand-in plan does change, in its source only.** The scans above carry no TMDb record, so the comparison
  cannot show it; the whole jobs do. A job on the scenario `movie-direct`, with its recorded TMDb answers, is now a
  film by `tmdb_match` with `kind_match_fit` set, where it was a film by default. Its kind, its titles and its mode
  are the same (`compare_job.rs` pins the source and the key).

## For the owner to check

1. **The sheets' words, on the stand-ins, before the pull request is marked ready (question 1): read on 2026-12-19,
   "Words are fine".** They are quoted under
   "How each part looks to the owner": the four TMDb sentences, the rows' `the film?`, `a named cut?` and difference
   words, the question's `[Enter = f]` and `[Enter = c]`, the name prompt, sentence 16's and sentence 20's show forms,
   the line under a copied show's rows and the `To play:` lines. A correction is its own commit with tests.
2. **Every execution ruling**, T44-E1 to T44-E8, under "Rulings". None has been ruled on in words. The ones that change
   what you see or what the engine does are T44-E3, T44-E4, T44-E6, T44-E7 and T44-E8.
3. **A TV plan answered as a film.** Every other unsettled title is proposed as `a named cut?` when one title fits, also
   a 45-minute episode far from the film's length, as T44-R5 rules. You mark such a title `n`.
4. **Three alike titles that all fit** propose nothing, and each line offers `[Enter = f]`, so Enter on every line gives
   three films, which the engine refuses: you type the answers. The same disc planned while the record was late shows a
   film's sheet at once with every title standing as `episode`, the differences shown and nothing proposed.
5. **No Shows folder at a copy hold (T44-E4).** The copy hold says nothing of it; the job is extracted and then held
   at the gate with sentence 28. A warning at the copy hold would need new words: say whether you want them.
6. **The one-line form at a copied show without `identity=` (T44-E8).** The approval is accepted, the titles are
   extracted, and the job is held again at the gate for its identity, while `lazymkvctl` says only `Accepted. The
   titles are extracted from the copy now.` A line telling you of the second hold would need new words: say whether
   you want them.
7. **`Files as:` before the answers** on a rivals' sheet shows every title at the one path the answers as they stand
   would give (existing behaviour, flagged by Task 3).
8. **A copied film where you pick a show** at the identity question now asks the season and the sheet again, then the
   show's questions (it follows from T44-R16).

## Known limits

The cuts proposal:

- **The proposal's guard** counts the titles point's items (`!ids.is_empty()`) rather than the point's own test of
  taking answers; the final review judged the two equal on the film branch.
- **A titles point shown with no reason of its own** (only with `all`, or only waiting) has the TMDb sentence as its
  only sentence.
- **No proposal at a hold after the copy of a film**, where the differences could help choose among many titles (the
  plan's "Not in this plan").
- **A typed word equal to what stands on a proposed title is sent** as an explicit answer, as Enter's is; only the
  printed one-line form differs.
- **The guided pipe test of the rivals does not check the remembered file**; the whole job in `engine_unsure.rs` does.
- **The one-fit sentence is held twice** as a test constant in two test modules.

The kind's third source:

- **A match that fit and no longer fits.** A plan made again whose record is `Fit` but whose refetched data no longer
  fits keeps `(kind, tmdb_match)` (`made_again` keeps kind and source) with `kind_match_fit` false and evidence and
  identity reviews from structure's pass, so an answered job can be held again. Safe and rare; a later fix could record
  the kind itself.
- **A late TheDiscDB answer under a `Pending` record** gives TheDiscDB's kind in a replay and loses the mark, as a late
  TheDiscDB answer changed a replay before this pull request; `compare-job` compares only the identity of a job planned
  with a lookup pending. The same holds for an earlier `tmdb_match` plan made again after TheDiscDB answers: it reads no
  match while `made_again` keeps the earlier kind.
- **An older build cannot read a plan holding `tmdb_match`**: going back to an earlier build is not supported.
- **`--planned` reads the raw JSON** of the state file rather than calling `kind_match_record`; a `state.json` whose
  `plan` is present but not an object gives `No`, while `--again` refuses such a file with exit 2. The engine never
  writes one. The state file is read more than once per `replay_options` call.
- **`KIND_LOOKUP_PENDING`** is pushed from inside `lookup::kind_match` rather than by the planner.
- **In `decide`, a `--planned` file that does not read** skips the plan section and names the file, as `--sessions`
  does; `plan` exits 2.
- **`plan()`'s doc comment** was rewrapped in the fix wave with its words unchanged, so its sentence around source 3
  still reads awkwardly.
- **Tests:** under a `Fit` record three of T44-R10's conditions (a TheDiscDB record now in hand, two plausible results,
  a generic name) share one code path with no test of their own; the owner's closed case is proven only by the absent
  mark and sentence; two checks in `compare_job.rs` are loose but covered by stronger ones beside them; the compare of
  the copied show's job asserts the relayed plan's kind and mode, not its kind source; test paths in `Scratch::write`
  are written with `/`, as the neighbours do (creation only).
- **No recording shows the new source** (see "The plans that changed"); it is proven on stand-ins.

A TV plan copied whole:

- **The count line at a copy hold goes by length.** "4 titles are long enough to be episodes" counts a play-all that
  gets no suggestion, a menu loop of episode length or a title the copy lacks; 3 are suggested.
- **Sentence 28 is not shown at a copy hold** (T44-E4), and **the one-line form without an identity** is held again at
  the gate with no word of it (T44-E8).
- **`episode_row` tells a copy hold by an empty title role** (no document in hand); a future sheet that leaves a role
  empty elsewhere would be read as a copy hold.
- **An empty episode entry for a title the copy lacks** gets sentence 20 rather than 13 (T44-R20 does not order them),
  and which of several empty entries is named first is not pinned by a test.
- **Refusals of a show's copy sheet only** (sentences 21 and 13, a doubled episode) are tested in `core`, not through
  the engine.
- **The one-line form with every line `not_wanted`** is sent, and the engine refuses it with sentence 12; only the
  guided questions say `Not answered: which titles are episodes. ...` before sending.
- **Whole-job helpers** such as `files_under` are copies of those in `engine_tv_sheet.rs`; Task 9 moved the copy-hold
  ones to `crates/fake-tools/tests/common/mod.rs`.
- **`tv-copy-dvd`'s scan** gives a 1080p AVC video with DTS-HD audio, not a DVD's; the plan and the failure are what the
  test needs.
- **Text held more than once:** the line under a copied show's rows is held in `core`, in `lazymkvctl` and in a test
  (a test checks the first two say the same words); a made-up path in `lazymkvctl`'s tests is one string with `/`
  (text only); one test names `TitleRole` fully.
- **A line form with numbers that are not one run** is left out of a copied show's answers, so it counts as not
  wanted; it cannot occur at a copy hold, where a suggestion is one episode.
- **A DVD is never copied** (T36-R25): a TV plan with no title on a DVD fails.
- **Suggestions do not move up** after a typed `n` (question 3).
- **All of it is on stand-ins.** No real TV disc has been copied whole.

## What pull request 5 takes from this one

Pull request 5 is the acceptance on real discs (design part 15.2):

- **Item 4**, the real disc of three near-equal feature-length titles, ends as a filed film. Its recording holds no
  full TMDb record, so the planner run above cannot show it; if TheDiscDB knows the disc, the kind rule and the film
  answer on a TV plan are accepted on stand-ins and on the disc's captured scan (Z4-28).
- **The cut proposal** is accepted on a real disc only if one of the owner's plans two unnamed rivals with its database
  answers, checked with `lazymkv-dev plan` on its capture first; otherwise on recorded scans and stand-ins.
- **A TV disc copied whole** is not an acceptance item; it is proven on stand-ins only unless a real one comes up.
- **The owner's word on new sentences**, if wanted: a warning of the missing Shows folder at a copy hold (T44-E4), and
  a line naming the second hold of the one-line form (T44-E8).

2026-12-25: pull request 5 filed item 4's disc as a film, by TheDiscDB's record. The cut proposal and a TV disc copied
whole stay on recorded scans and stand-ins, since no disc of the run was one. On the two new sentences the owner said
"Neither (Recommended)", so both stay known limits (`docs/phase4/acceptance.md`).

### Follow-ups outside this pull request

- **A test that depends on the process ID.**
  `menu_agent_run::a_replay_session_that_leaves_a_process_keeps_the_session_folders` fails whenever the test
  process's ID starts with `1`: its fault fires in any session whose path holds `replay-1`, and the scratch folder's
  name holds the process ID. It is on main and untouched here; a fix is a tag without `replay`, or matching a whole
  path component.
- **A timing failure under load.**
  `engine_tv_sheet::two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow` failed once, waiting
  10 s for the job's end in a run under load, and passed alone and in a rerun. It is to be watched in later runs.

## Records owed from before this pull request

- **Pull request krcm0209/lazymkv#75** (a title that is not an episode is suggested as not wanted): its second CI run
  was green on the three systems (Windows 5478 passed, 14 ignored; Ubuntu 5419 passed, 5 ignored; macOS 5369 passed, 5
  ignored). The owner marked it ready and merged it on 2026-12-18 as main `bf53a87`.
- **Main `bc73967`'s release build was installed on the mini PC** on 2026-12-18 on the owner's word: self-test 12 of
  12, the same jobs, the settings unchanged.
- **The held real TV job was answered on its sheet and filed.** The owner then answered it: season 1, episodes 1 to 3.
  The special feature of episode length was suggested as not wanted and was not filed. It is the first real TV job
  answered on the sheet and filed.

## Tests

The whole run on the Mac, with the evidence clone set:

```
env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" \
  cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- \
  --skip real_mkvmerge --test-threads=2
```

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `acf6f16` (Task 0) | 5451 | 0 | 6 |
| `98e6429`, after Task 9, before the fix wave | 5523 | 0 | 6 |
| `8b77a88`, the code's head, after the fix wave | 5531 | 0 | 6 |

All three runs had no compiler warning and no failure, so the two known flaky tests (see "Follow-ups") passed in each.
`scripts/phase0/check-names.sh` exits 0, and `Cargo.lock` is unchanged. The branch changes nothing under `.github`, and
no test was added to `crates/fake-tools/tests/layer2.rs`, so `ffmpeg.yml`'s count is unchanged.

CI's first run, on `caba107` (the code of `8b77a88` with these notes), was green on all three systems: Windows 5641
passed, 0 failed, 15 ignored; Ubuntu 5584 passed, 0 failed, 6 ignored; macOS 5534 passed, 0 failed, 6 ignored. The
other checks passed too: the repository guards, the crate notices, the OCR models, the minimal FFmpeg build and its
Windows smoke test, the Windows package's dry run and the code scanning.

80 tests were added, net of two plan tests that were rewritten in place: 72 in Tasks 1 to 9 (the difference of the
first two runs above) and 8 in the fix wave (the difference of the last two). By file:

| File | New tests |
|---|---|
| `crates/core/src/review_cuts.rs` | 9: the proposal, the differences, the running time, never-extracted titles |
| `crates/core/src/review_doc.rs` | 11: the proposal in the document, its rows and question, a copied TV plan answered |
| `crates/core/src/plan/mod.rs` | 11: the third source, the hold, the record, plans made again (two more rewritten) |
| `crates/core/src/plan/kind.rs` | 1: the order of the sources |
| `crates/core/src/review_tv.rs` | 8: a show's copy sheet, its suggestions, `check`'s order, a play-all not suggested |
| `crates/ctl/src/review_cmd/tests.rs` | 17: Enter and proposals, another film, a copied show's questions |
| `crates/dev/src/cmd/plan.rs` | 3: `--planned` followed and refused |
| `crates/dev/src/cmd/decide.rs` | 1: `--planned` for the plan section |
| `crates/engine/src/file_phase.rs` | 1: `--planned` only when the state holds a plan |
| `crates/engine/src/relay.rs` | 1: `--planned` last among the replay flags |
| `crates/fake-tools/tests/compare_job.rs` | 2: the replay follows the record; a copied show compares equal |
| `crates/fake-tools/tests/ctl_engine.rs` | 2: guided runs over the test pipe, the rivals and a copied show |
| `crates/fake-tools/tests/engine_copy.rs` | 10: whole jobs of a copied show, a film answer, the DVD, no identity |
| `crates/fake-tools/tests/engine_unsure.rs` | 3: two rivals; three alike, with the record in hand and late |

Existing tests whose expectation changed, each for its ruling: two plan tests rewritten to T44-R14; one plan test
whose show now gives `(tv, tmdb_match)` (T44-R9); one whose second run now carries the mark (T44-R12); the plan tests
that Task 4's fix rounds rewrote to T44-E1 and then T44-E2; the pin of the name prompt's words and the cut-name test
(T44-R7, then the fix wave's F6); `a_tv_plan_held_after_its_copy_cannot_be_answered_yet`, rewritten as
`..._can_be_answered` (T44-R16); `a_tv_row_after_the_copy_asks_no_season`, rewritten as
`a_tv_row_after_the_copy_asks_its_season_and_the_sheet_again` (T44-R21); the six tests of `engine_command.rs` whose
helper now ends with `--planned` (T44-R15); the two pinned lists of flags in `crates/ctl/src/tests.rs`, which gained
`--planned` (T44-R15); and in the fix wave the tests named under "The whole-branch review". No
test was marked ignored or weakened.

The scenarios added, all made up:

- `corpus/scenarios/movie-direct-rivals-longer`: `movie-direct-rivals` with its second title at 2:08:00, nine minutes
  longer than the film's 119, and that title's own length in the stand-in checks.
- `corpus/scenarios/movie-direct-record-late`: `movie-direct` whose TMDb record times out once and then answers.
- `corpus/scenarios/movie-direct-three-alike`: three titles of 1:57:10, 1:58:10 and 1:59:10, each with its own segment
  map, each within 3 % of 119 minutes and none over 120, and their three rips.
- `corpus/scenarios/tv-copy-plan`: a Blu-ray of nine titles (three of 22:00, each two clips' segments, in playlist
  order 1, 2, 0; six clips of 11:00), whose name finds one made-up show of 22-minute episodes; TheDiscDB answers 404.
- `corpus/scenarios/tv-copy`: the copy's output and scan, and the extraction and probe answers of the three titles.
- `corpus/scenarios/tv-copy-dvd`: a DVD of six 11-minute titles whose label has a season marker.
