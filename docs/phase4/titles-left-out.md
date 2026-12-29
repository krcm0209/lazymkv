# Phase 4, an extra pull request: a title that is not an episode is suggested as not wanted

These are the notes of the extra pull request that sits between pull requests 3 and 4 of phase 4, branch
`claude/phase-4-tv-extra-suggestion`, pull request krcm0209/lazymkv#75 (opened as a draft on 2026-12-17). It was cut
from main `617fa57` (pull request 3, krcm0209/lazymkv#74, squash merged on 2026-12-17). The plan is
`docs/superpowers/plans/2026-12-17-phase-4-tv-titles-left-out.md` ("the plan"), commit `1ed8c40`, and the four task
commits end at `a7c4c09`. The fix wave after the whole-branch review is `77184e5`. The design is
`docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), part 8.3 and its call Z4-5, which this pull
request amends. The notes of the pull request before are `docs/phase4/tv-on-the-sheet.md`. These notes are written for
the owner and for whoever builds pull request 4. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's rulings are named LO-R1 to LO-R9, the pre-flight rulings PF-1 to PF-3, and the rulings made while the
work ran LO-E1 to LO-E22. The work was recorded in a build ledger in the git-ignored folder
`.superpowers/sdd/2026-12-17-phase-4-tv-titles-left-out/`; these notes carry everything of it that matters.

The owner said "Yes, plan it" on 2026-12-17, and "Yes, as recommended" to the plan's six questions the same day (they
are under "The owner's answers to the plan's questions"). None of the rulings has been ruled on by the owner in words.

The plan's "Review Focus" list names five points the build had to pin: a plan title with no numbers through rip,
inspection and hold (1); a job held by the earlier build (2); a disc where every title would be left out (3); no TMDb,
or a season TMDb does not list (4); and a filed job answered again (5).

CI: the pull request's first run, on `1c53224` (2026-12-17), ended green on all three systems. Windows: 5478 passed, 0
failed, 14 ignored. Ubuntu: 5419 passed, 0 failed, 5 ignored. macOS: 5369 passed, 0 failed, 5 ignored (it got a runner
this time). Windows and Ubuntu each count 53 more than pull request 74's second run did, the 53 tests this pull request
adds. The Release workflow and the repository's guards passed too.

## The whole-branch review

It was made on `a7c4c09` by one reviewer. The verdict was ready to merge with fixes: no Critical and no Important
finding. All five Review Focus lines hold, each pinned by a named test:

1. A plan title with no numbers: `a_feature_on_an_unknown_tv_disc_is_ripped_held_and_suggested_as_not_wanted`,
   `enter_on_every_line_files_three_episodes_and_no_feature` and `the_next_disc_after_a_feature_starts_at_episode_4`
   (`engine_tv_sheet.rs`), and `review_over_the_test_pipe_leaves_out_a_feature_with_enter` (`ctl_engine.rs`).
2. A job held by the earlier build:
   `a_sheet_built_again_for_a_job_held_by_the_earlier_build_suggest_titles_anew` (`review_tv.rs`).
3. Every title left out: `no_form_leaves_out_every_title` and `suggest_titles_never_leaves_every_title_out_by_lengths`
   (`plan/tv.rs`).
4. No TMDb, or a season TMDb does not list: `suggest_titles_without_tmdb_episodes_leaves_nothing_out_by_lengths` and
   the second half of `suggest_titles_in_the_plan_give_the_feature_no_numbers_and_say_why` (`plan/tv.rs`).
5. A filed job answered again: `a_title_that_stands_is_not_suggest_titles_again`,
   `a_filed_jobs_sheet_does_not_count_a_title_that_stands` and
   `a_title_that_stands_as_not_wanted_reads_not_wanted_and_is_not_counted`.

The seams it checked: the plan and the sheet use one function; answers go by item, so the plan's title keys and the
sheet's order cannot mix; a fix-after sheet shows a standing not wanted; an older `lazymkvctl` reads a `left_out` line
as "no suggestion"; and this `lazymkvctl` reads an older engine's document as before. It agreed with PF-1 to PF-3 and
LO-E1 to LO-E5.

It asked for three small fixes, made in one fix wave as commit `77184e5`: the doc comment of `LEAVE_OUT` (on
DVDs no form changes the count of wholly right discs), the design's example fixture in `review_tv.rs` (its two-episode
title now holds twice the data, so the sheet no longer passes the data-rate rule by a hair), and a doc comment in
`engine_tv_sheet.rs` that said the opposite of its test. With them went two more comments: `chosen_form`'s reading of
the rule, and why the `left_out` arm of `row_parts` cannot shadow a standing not wanted. No behaviour, test name,
assertion or expected text changed. One scoped re-review of the fix wave followed: it approved the fix wave and
found each new comment true of its code.

## What this pull request delivers

On the sheet of a TV disc that no database maps, a ripped title that is plainly not an episode is suggested as not
wanted, and the episode numbers go to the other titles. One special feature of episode length no longer moves every
episode by one.

- **Two rules leave a title out of the suggestions.** One reads the title's picture and data rate, in a form set per
  disc format from a measurement on public data. The other reads TMDb's running times.
- **One function makes the suggestions.** `tv::suggest_titles` is called by the plan (`tv::unmapped`) and by the sheet
  (`review_tv::show_block`), so the two cannot drift apart.
- **The review document's episode line gains one optional key,** `left_out`, with the value `picture`, `rate` or
  `lengths`. A document without it reads as before.
- **The sheet says it.** The title reads `not wanted?` with the reason, and a count line says how many titles look like
  special features.
- **Enter on that line** in `lazymkvctl review` answers not wanted, exactly as a typed `n` does.
- **`lazymkv-dev episode-order` prints a second table,** the measurement that set the picture rule's form.
- **Whole jobs on stand-ins:** two new scenarios and five new whole-job tests.

What it does not do: a title left out is still ripped, inspected and shown on the sheet, and it is filed as an episode
the moment the owner types a number on its line (LO-R1). Nothing files without the owner's answer, as before.

## Why: the owner's reading of one real TV sheet (2026-12-17)

The design asked the owner to read the sheet of one real TV job (part 14, item 3), and pull request 3 left that
reading to be made after its merge. It was made on 2026-12-17, on the mini PC, on main `617fa57`'s release build (the
Release artifact of pull request 74's CI run), installed the same day by the method of `docs/phase3/engine-start.md`
("The install at the mini PC"). `tv_root` was set that day to a Shows folder in the test library, beside the test
library's Movies folder, and the self-test passed 12 of 12 after it. `lazymkvctl` reaches the engine only from an
elevated prompt, so the owner ran `review` from one. The job's logs were fetched to a private folder before anything
was deleted (the owner's rule of 2026-12-15). The sheet's text is kept private.

The disc, by its shape only: a UHD of a set that TheDiscDB does not list. It was ripped in about 1 h 50 min and held
for `tv_unmapped` with a show's sheet of four titles of episode length. Three have a picture 2160 lines high and are
the season's first three episodes; their lengths are within 1 % of TMDb's running times. One is 1080 lines high, about
35 minutes long, and is a special feature. In the order of the playlists (T43-R3 for a UHD) the feature comes first.

What the sheet showed: the feature as episode 1 and each real episode as the one after it, so all four suggestions
were wrong. The first two lines carried `length does not fit`; the last two did not. The owner's note, in substance:
the title suggested as episode 4 is on the set's next disc, and this disc holds special features. No other sentence of
the sheet was named as wrong. The job was left held, so the owner can read the same sheet again on this pull request's
build (question 4).

Pull request 3 had measured that about one TV disc in four holds a title that is not an episode (657 of the discs
counted) and had left the correction to the owner (design Z4-5). On this disc that meant four typed answers where
none was needed.

A quick count made while planning, by a script over TheDiscDB's disc records (an approximation, not lazymkv's own
reader): among 2598 discs with two or more candidates and one or more episodes, 678 hold a candidate that is no
episode. A picture lower than the disc's highest marked a non-episode 332 times and an episode 16 times. A data rate
below half the median marked a non-episode 342 times and an episode 11 times. A differing count of audio tracks marked
467 and 953, and of subtitle tracks 392 and 422. The track counts were wrong more often than right, so they were no
candidate.

### The same sheet on this pull request's code (2026-12-18)

The held job's folder had been fetched to a private folder on 2026-12-17. `lazymkv-dev sheet` built the job's sheet
again from that folder on the Mac, on this branch at `1c53224`, with no install and nothing written to the mini PC. The
feature's row reads `not wanted?` with `smaller picture than the other titles`. The three episodes are suggested as
episodes 1, 2 and 3, and none carries `length does not fit`. The count line reads `1 title looks like a special feature
and is suggested as not wanted.` The command knows no staged file, so this sheet has no `To check one, play it from:`
line; the engine's own sheet has it. The sheet's text is kept private.

The owner was sent that sheet and was asked whether reading it counts as the second reading of question 4. The owner
said "Yes, read here" on 2026-12-18 and named no correction. The build was not installed on the mini PC for it: the mini
PC ran another pull request's build that day, for that pull request's proof, and an install would have replaced it. The
job stays held. The owner answers it once a build with this change runs on the mini PC. Until then, what Enter sends on
a `not wanted?` line is proven on stand-in discs only.

## The two rules in plain words

The picture rule runs first, then the running-time rule over the titles that remain (LO-R4).

### The picture rule

A title is left out when its picture is smaller than the other titles', or its data rate is far lower. Which of the
two the rule reads is set per disc format (`LeaveOut`, LO-R2):

- `None` leaves nothing out.
- `Height` leaves out a title whose video height is lower than the greatest height among the titles being suggested.
- `Rate` leaves out a title whose bytes per second (the scan's size over the length) are below half the median over
  those titles. The median of an even count is the mean of the two middle values, compared in integers.
- `HeightOrRate` leaves out a title that either one leaves out. A title that both mark reads `picture`.

A title with no height, size or length is never left out by the form that needs it. The rule never leaves every title
out: `Height` and `Rate` keep the greatest, and `HeightOrRate` leaves nothing out when its two kinds together would
leave out every title (LO-E1), so a disc always keeps a title as an episode.

Example, made up. A UHD disc has four titles of episode length: title 7 at 1080 lines and 35:00, and titles 1, 2 and 3
at 2160 lines. The greatest height is 2160, so title 7 is lower and is left out as `picture`. The others are suggested
as episodes 1, 2 and 3. For the rate: four titles at 2, 10, 11 and 12 MB/s have the median 10.5, half of it is 5.25,
and 2 is below it, so the first is left out as `rate`. With 6, 10, 11 and 12 nothing is left out, since 6 is not
below 5.25.

### The running-time rule

It is used only where TMDb lists the season (LO-R5). Each title is either kept, and then takes the next free episode
or the next two exactly as before, or is left out. The cost of an answer is the number of titles left out plus the
number of kept titles whose length does not fit TMDb's running time (`tv::fits` is `Some(false)`, within 15 %; an
unknown running time costs nothing). The answer with the least cost is taken; of equal costs the one with the fewest
titles left out; of those the one that keeps the earlier title. So a title is left out only when that removes more
misfits than it leaves titles out. A single misfit at the end of a disc stays an episode with its mark, as before.

Example, made up. A disc has four titles of 35:00, 42:00, 33:20 and 31:00, and TMDb lists the season's episodes as 42,
33, 31, 34, 37 and 31 minutes. Keeping every title gives the numbers 1 to 4 and two misfits (35:00 against 42, and
42:00 against 33): cost 2. Leaving the first title out gives 42:00 for episode 1, 33:20 for episode 2 and 31:00 for
episode 3, all fitting: cost 1. The second is taken: the first title is suggested as not wanted (`lengths`) and the
others as episodes 1, 2 and 3.

## The measurement

### What was measured

- **The data.** TheDiscDB's public data, folder `data/series`, at commit `b54d1922`, the one pull request 3 measured
  (T43-R1). Nothing of it is committed but counts.
- **The command.** `lazymkv-dev episode-order <folder>`. It now prints a second table after the first, counts only: no
  title, path or disc name of the data. The first table is unchanged from pull request 3's. The whole output is kept
  in the build ledger.
- **How a disc counts as wholly right (LO-R3).** Each disc is read through lazymkv's own reader, as in pull request 3.
  A disc is wholly right under a form when no title left out is an episode in TheDiscDB's record, every title kept is
  an episode with a number, and the kept titles' numbers rise strictly in the order used for the format. Against `None`
  the table counts *gained* (right with the form, not without) and *lost* (right without, not with). Only discs with
  one or more episodes among the suggested groups are counted.
- **How the form was chosen (LO-R3).** A format takes the form with the most wholly right discs, if `lost * 10 <=
  gained`. A tie takes the earlier of `None`, `Height`, `Rate`, `HeightOrRate`. The running-time rule is not in these
  counts: the public data holds no TMDb running times.

### The counts

Per form, the discs wholly right, then gained and lost against no rule.

| Format | Discs | No rule | Height | Rate | Height or rate | Form set |
|---|---|---|---|---|---|---|
| DVD | 601 | 464 | 464, 0, 0 | 464, 0, 0 | 464, 0, 0 | none (a tie) |
| Blu-ray | 1839 | 1111 | 1212, 103, 2 | 1243, 134, 2 | 1263, 154, 2 | height or rate |
| UHD | 182 | 124 | 150, 26, 0 | 135, 11, 0 | 150, 26, 0 | height (a tie with height or rate takes the earlier) |
| All | 2622 | 1699 | 1826, 129, 2 | 1842, 145, 2 | 1877, 180, 2 | |

The table that was set is `LEAVE_OUT` in `crates/core/src/plan/tv.rs`: a DVD `None`, a Blu-ray `HeightOrRate`, a UHD
`Height`. A test of `lazymkv-dev` (`the_table_of_forms_is_what_the_measured_counts_choose`) pins the table against these
counts. UHD did not get `None`, so the plan's stop (LO-R3) was not reached.

What this means for the owner: with the forms set, the suggestions are wholly right on 1877 of 2622 discs against 1699
before (71.6 % against 64.8 %). 180 discs gained and 2 were lost. Both lost discs are Blu-rays where TheDiscDB marks a
lower-picture or low-rate title as an episode; they are within the one-tenth bound. On a DVD no form changes any disc,
so a DVD gets no title left out by picture or data rate; only the running-time rule can act there. The running-time rule
could not be measured on public data, so it is built cautious (LO-R5) and checked on stand-ins of the read disc's
shape.

## How the sheet looks before and after

Before, on the read disc's shape (the numbers made up, the feature first in the playlists' order): the feature is
episode 1, each real episode the one after it, and the first two lines carry `length does not fit`.

After, with every value made up (this is the plan's "New sentences" sheet, rendered by a test from `Episodes:` on):

```
2. Episodes: 4 titles are long enough to be episodes.
   The disc's name says season 1.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   1 title looks like a special feature and is suggested as not wanted.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   title 7   35:00   not wanted?   smaller picture than the other titles
   title 1   42:00   episode 1     "Made Up One"     TMDb 42 min
   title 2   33:20   episode 2     "Made Up Two"     TMDb 33 min
   title 3   31:00   episode 3     "Made Up Three"   TMDb 31 min
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
```

- **The count line** comes on its own line after the sentence that says where the suggestions start: `1 title looks
  like a special feature and is suggested as not wanted.` or `<n> titles look like special features and are suggested
  as not wanted.` It is left out when no title is left out.
- **The row** reads `not wanted?` in the place of the numbers, then the reason: `smaller picture than the other
  titles` (`picture`), `far less data per minute than the other titles` (`rate`), or `the other titles fit TMDb's
  running times without it` (`lengths`). A title whose role stands as not wanted still reads `not wanted`, without the
  question mark.
- **The order of the rows.** A title suggested as not wanted comes first among the rows, by scan title, which also makes
  it the first guided question (LO-E5).
- **No other sentence changes.** `Files as:` and its `and <n> more` count wanted lines only, as before. A sheet with
  nothing left out is the same text as before, byte for byte (the design's example is pinned by a test).
- **What Enter does.** Enter on a `not wanted?` line in `lazymkvctl review` sends exactly what a typed `n` sends, in the
  request and in the printed one-line form (LO-R8), for example `--answer "t00-00801 episode=not_wanted"`. The tracks of
  such a title are not asked. A typed number or `s2e5` overrides it, as on any line. A line with neither numbers nor a
  reason still says that it has no suggestion.

## The owner's answers to the plan's questions (2026-12-17, "Yes, as recommended")

The controller asked "Build it as planned, with the six answers as recommended?" and the owner answered "Yes, as
recommended".

1. **The words on the sheet** are those of the plan's "New sentences", as shown above.
2. **Picture or data rate.** The measurement above sets the form per format by LO-R3.
3. **The rule by running times** is built, cautious (LO-R5), without a wide measurement.
4. **The owner's second reading.** When CI is green, this pull request's build is installed on the mini PC and the
   owner opens the held job's sheet again with the same helper, before the merge. That install needs the owner's word,
   and the mini PC is shared with the agent-mode session, which is asked first. A correction from that reading is its
   own commit with tests; the sheet's text stays private. As it went: the owner read the sheet as this pull request's
   code builds it on the Mac, with no install, and took that as the second reading on 2026-12-18 ("The same sheet on
   this pull request's code").
5. **Suggestions that move up after a typed `n`** (so the lines after it need no typing) are left for later, not in
   this pull request.
6. **The records still owed from pull request 3** go into these notes and into `docs/phase4/tv-on-the-sheet.md`, not
   into a documents-only pull request.

## Rulings

### The plan's rulings (LO-R1 to LO-R9), and what was built for each

- **LO-R1 (a suggestion only).** A title left out is still ripped, still inspected and still shown on the sheet. It is
  filed as an episode the moment the owner types a number on its line. Built so: nothing in rip, inspection or filing
  reads `left_out`. If wrong: a disc's feature is filed by hand on the owner's word only.
- **LO-R2 (the picture rule's forms).** `LeaveOut` is `None`, `Height`, `Rate`, `HeightOrRate`, as described above.
  Built in `left_out_by_picture`. If wrong: one form more is one variant and one column.
- **LO-R3 (how the form is set).** Built as `LEAVE_OUT`, from the counts above. If wrong: the table is one constant.
- **LO-R4 (the order of the rules).** The picture rule first, the running-time rule over the titles that remain. Built
  in `suggest_titles`. If wrong: the two swap in one function.
- **LO-R5 (the running-time rule).** Built as `kept_by_lengths`, a memoised search over (title index, next free
  episode) from the last title back, so that a tie keeps the earlier title. It is used when TMDb lists the episodes of
  the season at all (LO-E13). If wrong: a title is left out that should have been kept, and the owner types its
  number.
- **LO-R6 (one function).** `tv::unmapped` and `review_tv::show_block` both call `tv::suggest_titles`.
  `suggest_by_runtime` stays as the step for a kept title (it now shares `take_episodes` with the search; its output
  is unchanged, and a test compares the two on six made-up inputs when nothing is left out).
- **LO-R7 (in the plan and in the document).** In the plan a title left out is an `Episode` role with no numbers,
  `suggested: true`, and the evidence sentence `title <n> suggested as not wanted: <reason>`. In the document its
  `EpisodeLine` has no numbers, `suggested: true` and `left_out`. `left_out` is written only when set and read as
  `None` when absent.
- **LO-R8 (Enter).** Built in `as_shown` of `crates/ctl/src/review_cmd/episodes.rs`: a line with no numbers whose
  `left_out` is set gives the word `not_wanted`, the one a typed `n` sends.
- **LO-R9 (the design is amended).** Part 8.3's "Marks (Z4-5)" paragraph and part 17's Z4-5 line say that a title is
  left out of the suggestions by these two rules and that `length does not fit` stays a mark for every other title.
  Part 8.3 also gains an "as built" paragraph (LO-E22). Apart from the Marks paragraph, Z4-5 and that paragraph,
  nothing of the design changed.

### The pre-flight rulings (PF-1 to PF-3)

- **PF-1.** The task that adds a field to `EpisodeLine` adds it at every place that builds one, in any crate, so the
  workspace compiles after each task. Cost: a wider diff in Task 2 (one test of `lazymkv-ctl` built one).
- **PF-2.** The reasons' words are one function, `left_out_words` in `plan/tv.rs`, made by Task 2 and used by Task 3,
  so there is one copy of each sentence. If wrong: Task 3 moves it.
- **PF-3.** `Rate` reads the group's first title's size over the group's seconds. The group's representative is its
  first title, and a group whose members differ in size is rare (the same segments).

### The execution rulings (LO-E1 to LO-E22)

LO-E1 to LO-E5, LO-E21 and LO-E22 were made by the controller. LO-E6 to LO-E20 are the implementers' own rulings,
numbered on here in the order of the tasks (the reports did not number them). An implementer's ruling that is one of
the controller's is not repeated.

- **LO-E1 (Task 1; the one that changes behaviour beyond the plan).** `HeightOrRate` leaves nothing out when its two
  kinds together would leave out every title. LO-R2 is a plain union, but a disc must keep a title (Review Focus 3), and
  the measured counts are of this rule. If wrong: such a disc gets no "not wanted" suggestion, as before this pull
  request.
- **LO-E2 (Task 1).** LO-R3 is read as "the form with the most wholly right discs among those within the one-in-ten
  bound". Both readings give the same table on the measured data. Cost: none today.
- **LO-E3 (Task 2).** The plan's count sentence (`... suggested from episode N in ... order: <count>, ...`) keeps
  counting every episode-length title, the ones suggested as not wanted too. It is evidence text, and each such title
  has its own sentence after it. Cost: one number read as "4 episodes" by a reader of `job.log`.
- **LO-E4 (Task 2).** On the sheet the picture rule reads only the titles being suggested (the titles that do not
  stand), as LO-R2 says. A standing title's height does not count toward the greatest. Cost: a feature beside standing
  episodes might not be left out by picture.
- **LO-E5 (Task 3).** A title suggested as not wanted sorts first among the rows, by scan title. The plan's sample shows
  it first, and the owner settles the doubtful line before the episodes. This also puts it first among the guided
  questions. If wrong: one sort key (`line_order`) moves.
- **LO-E6 (Task 1).** A group's rate is integer bytes per second (size over seconds, truncated), and the median is
  compared as four times the rate against twice the median. Cost: the truncation is under one byte per second.
- **LO-E7 (Task 1).** "Wholly right" uses the dev command's own idea of an episode: a record title that is an `Episode`
  item with at least one parsed number. An `Episode` item with no number counts as no episode. Cost: a handful of discs
  may move between right and wrong.
- **LO-E8 (Task 1).** The second table prints after the first table's skipped and format-differs lines, separated by a
  blank line, with the column words `no-rule`, `height-ok gained lost`, `rate-ok ...` and `both-ok ...`.
- **LO-E9 (Task 1).** The second table's base is the discs with one or more episodes among the suggested groups, for
  every column, as the first table's "1+ episodes" base is. A skipped record is not in it.
- **LO-E10 (Task 1).** `chosen_form`, LO-R3's selection rule, lives in the dev command (public) so that the pin test can
  apply it to the counts. `core` has no such function: the table there is data.
- **LO-E11 (Task 1).** The doc comment of `LEAVE_OUT` points at this notes file.
- **LO-E12 (Task 2).** A group with no title gets no entry from `suggest_titles`, as `suggest_by_runtime` skips it.
  Cost: none in practice, since a group always has a title.
- **LO-E13 (Task 2).** "TMDb lists the season" is read as the episode list not being empty. A season listed with no
  running times gives no lengths rule in effect, since an unknown running time costs nothing. Cost: none; it only skips
  the rule.
- **LO-E14 (Task 3).** The reason of a title left out stands in the names column, outside the width of that column, so
  that the TMDb column stays aligned as in the plan's sample. Cost: only the layout of one row.
- **LO-E15 (Task 3).** The count line sits inside the block of suggestions, so it needs a suggested line, which a title
  left out always is.
- **LO-E16 (Task 4).** Typing a number on the feature's line is tested on the first disc, where the three episodes are
  suggested. On the second disc episode 4 is suggested for another title. Cost: one more whole-job test.
- **LO-E17 (Task 4).** The two new scenarios reuse the made-up show of the existing stand-ins (TMDb ID 900201 and its
  season of 44-minute episodes) rather than a new show, since the whole-job helpers already serve it.
- **LO-E18 (Task 4).** The feature in the scenario is 40 minutes and the episodes 44, because the longest title must be
  2160 lines high or the disc reads as a Blu-ray (the feature would still be left out there, but the plan asks for a
  UHD).
- **LO-E19 (Task 4).** `status` and `history` are read through the IPC in `engine_tv_sheet.rs` and through the real
  `lazymkvctl status` in the guided run.
- **LO-E20 (Task 4).** On the second disc the plan puts a title with no number last (`plan::episode_order`, as before),
  so the feature's key there is the last, while the sheet still asks it first. A test asserts both.
- **LO-E21 (the whole-branch review).** The plan's Global Constraints say CI runs clippy and rustfmt. No workflow runs
  either: `ci.yml` builds, tests and runs the repository's guards. The plan's file is left as it was asked, and the
  correction is this note. Cost if wrong: one wrong sentence stays in the plan.
- **LO-E22 (the notes).** The design gets an "As built" paragraph at the end of part 8.3, beside LO-R9's two
  amendments, because the design keeps such a paragraph for every pull request that changed what a part says. Apart
  from the Marks paragraph, Z4-5 and this paragraph, nothing of the design changed. Cost if wrong: one paragraph to
  remove.

### The deferred minor findings, as they stand

Found at the task reviews and not fixed in the task. None changes behaviour.

Fixed in the fix wave (`77184e5`):

- **Task 1.** The doc comment of `LEAVE_OUT` now says what the table shows for a DVD. The doc comment of `chosen_form`
  now states LO-E2's reading.
- **Task 2.** The design's example fixture in `review_tv.rs` gives its 44:10 title 2 GB, as `after_eleven` did.
- **Task 3.** A comment at the `left_out` arm of `row_parts` says why it cannot shadow a standing not wanted.
- **Task 4.** The doc comment in `engine_tv_sheet.rs` near its test on `status` now agrees with the test.

Settled earlier: the Task 3 minor that no test pinned the titles point beginning with the left-out title was settled by
Task 4's whole-job tests, which assert the first item.

Left as they are:

- **Task 1.** The plan's test filter `left_out_by_picture` matches no test name (the run used `plan::tv`).
- **Task 1.** The dev tests have no recorded failing run.
- **Task 1.** The UHD row's 2 in the second table's test wants a comment.
- **Task 2.** `assert_eq!(record.plan, stored)` cannot fail, since the sheet takes `&record`.
- **Task 4.** No test sends an answer on a disc where the title key's order and the sheet's order differ.
- **Task 4.** The `s2e5` override of LO-R8 is not tested (a typed `1` is).
- **Task 4.** The first whole job's held-notification filter does not filter by job.

## Known limits

- **A feature with the episodes' picture and data rate, on a show whose episodes all run the same length, is not
  caught.** The owner types `n` on its line, and the lines after it still need their numbers typed. Suggestions that
  move up after a typed `n` are left for later (question 5).
- **On a DVD nothing is left out by picture or data rate.** Only the running-time rule can act there.
  (Since PU-16 the play-all rule acts there too: `docs/phase6/episode-suggestions.md`.)
- **The running-time rule was not measured on public data,** which holds no TMDb running times. It is checked on
  stand-ins only.
- **Every episode-length title is still ripped,** a feature too. Leaving a title out of the rip is a change of its own.
- **A job held by the earlier build** shows the new suggestions: the sheet is built again from the scan, and nothing
  stored changes (Review Focus 2, pinned by a test with a record made by the old plan).
- **`status` names no episode for a held unknown disc,** a suggestion never being listed there (T42-E20, as before).
  `history` has no row for a held job, and the held notification reads `held for review: tv_unmapped`
  (the text of that time; today's messages are in `crates/engine/src/words.rs`).
- **No real job was answered on this pull request's build yet.** The owner read the held job's sheet as this code
  builds it (question 4), but the job is still held on the mini PC, which runs a build without this change.

## What pull request 4 takes from this one

- Pull request 4 (cuts and leftovers) keeps its own list in `docs/phase4/tv-on-the-sheet.md`, "What pull requests 4 and
  5 take from this one". This pull request adds to it:
  - the held job on the mini PC, still to be answered by the owner on a build with this change (the first real job
    where Enter on a `not wanted?` line is sent to the engine);
  - suggestions that move up after a typed `n` (question 5), a change to the guided questions of its own;
  - a rule for DVDs, only if a later measurement sets one;
  - the running-time rule's measurement, when a source of TMDb running times is at hand.
- The design's later-features list still holds dialogue matching (reading subtitle dialogue to tell episodes apart),
  which would also tell a feature from an episode. It is not in this pull request.

## Tests

The whole run on the Mac, as Task 4 ran it on `a7c4c09`, with the evidence clone set:

```
env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" \
  cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- \
  --skip real_mkvmerge --test-threads=2
```

It exited 0 with 82 test binaries: 5366 passed, 0 failed, 5 ignored. Pull request 74's last whole run on the Mac was
5192 passed at `d3858ee`; main's later tests and this pull request's make the rest. `scripts/phase0/check-names.sh`
exits 0 and `Cargo.lock` is unchanged. The branch changes nothing under `.github`.

Whole run after the fix wave, on `77184e5`, with the same command: 82 test binaries, 5366 passed, 0 failed, 5
ignored.

53 tests were added (counted as the test attributes the four code commits add), by file:

| File | New tests |
|---|---|
| `crates/core/src/plan/tv.rs` | 25: the picture rule and the table (Task 1), `suggest_titles` and the plan (Task 2) |
| `crates/core/src/review_tv.rs` | 11: three on the document (Task 2), eight on the sheet (Task 3) |
| `crates/ctl/src/review_cmd/tests.rs` | 4: Enter, a typed number, a line with no suggestion, the tracks not asked |
| `crates/dev/tests/episode_order.rs` | 8: the second table, `chosen_form`, and the pin of the table |
| `crates/fake-tools/tests/engine_tv_sheet.rs` | 4 whole jobs on the new scenarios |
| `crates/fake-tools/tests/ctl_engine.rs` | 1 guided run over the test pipe with Enter on every line |

Existing test helpers and fixtures changed. The `bluray` helper in `review_tv.rs` now calls `pictured` (the same disc).
`made_up` in `crates/dev/tests/episode_order.rs` now calls `made_up_shaped`, and that file's `order()` helper and one
`DiscOrder` literal gained the `wholly` field. One `EpisodeLine` literal in `crates/ctl/src/review_cmd/tests.rs` gained
`left_out: None` (PF-1). The fixture `after_eleven` in `review_tv.rs` gave every title one size, so its 44:10 title ran
at half the data rate and the Blu-ray rule left it out; and, in the fix wave, the design's example fixture `example()`
passed the same rule by a hair. Each now gives its two-episode title twice the size, as a real one would have.
No assertion changed and no test was removed, weakened or ignored. `golden check` with the evidence clone: 49 pass, 0
fail, 21 skipped, and no golden file changed.

The new scenarios, both made up, are `corpus/scenarios/tv-unknown-feature` (a UHD stand-in with one 1080-line title of
40 minutes first in the playlists' order and three 2160-line titles of 44 minutes) and
`corpus/scenarios/tv-unknown-feature-d2` (the season's next disc). The whole jobs show:

- the disc is ripped (four titles) and verified, and held for `tv_unmapped` alone; the plan's feature title is an
  `Episode` with no numbers and the evidence sentence of LO-R7 (Review Focus 1);
- what a held job says for the title with no numbers: `status` lists no episodes for a held unknown disc (suggestions
  are never listed there, as before), `history` has no row for a held job, and the held notification reads `held for
  review: tv_unmapped`; no line of `job.log` ends in `episode` with nothing after it;
- the document has the feature as `left_out: "picture"` and episodes 1, 2 and 3;
- the answers Enter gives file three episodes as `S01E01` to `S01E03` under the Shows folder and no fourth file, and the
  stored session holds episodes 1 to 3; `status` and `history` then read `season 1, episodes 1 to 3`;
- typing `4` on the feature's line files it as episode 4;
- a second disc of the season starts at episode 4;
- one guided run over the test pipe, with Enter on every line, leaves the feature out and files three files.
