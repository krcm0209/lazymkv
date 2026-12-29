# Phase 6: suggested episode numbers (PU-15) and a DVD's play-all (PU-16)

The design is section 8.5 of `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (for PU-16 also 8.2 and 8.3 rule
3.1) and PU-15 and PU-16 of its section 16.1. The plan is `docs/superpowers/plans/2026-12-27-episode-suggestions.md`.
The counts made before anything was built are in `docs/phase6/episode-counts.md`.

## PU-15: the first episode of a later disc is asked

### What the rule does

The disc's name can say that it is disc 2 or higher of its set. When no disc known in the season's session holds
episode 1, lazymkv does not know where such a disc starts. It then offers no episode number: the plan has none, and the
sheet asks for the first episode. The titles that want a number are listed in the order the numbers will follow. The
season is asked first, as before. The sheet of a made-up disc, once the season is given:

```
1. Episodes: 4 titles are long enough to be episodes.
   You answered season 1.
   The disc's name says disc 2, and no earlier disc of this season is known.
   The titles are listed in the order of the disc's playlists.
   To check one, play it from: <the job's rip folder>

   Season?     [Enter = 1]
   First episode on this disc?  Type its number.
   title 0   44:00     ?
   title 1   1:28:00   ?
   title 2   44:00     ?
   title 4   27:00     ?
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
```

`lazymkvctl review` asks the question after the season. A number starts the suggestions there, and the sheet is printed
again. Enter leaves the lines empty, and each title's number is typed at its line. Enter on such a line never marks the
title not wanted, not even at a hold after a whole-disc copy.

The `review` request takes an optional `first`, and the document's show block an optional `first`: `{"ask": 2}` with the
disc's number, or `"given"`. The protocol version and the document's format are unchanged. `first` is never filed by
itself: the engine files the episode numbers it was sent, and `tv_unmapped` and its hold stay as they are.

### The counts behind it

`docs/phase6/episode-counts.md` counts TheDiscDB's public discs, each as if no other disc were known. Of 1,452 discs
that call themselves disc 2 or higher, 26 start at episode 1. From episode 1, 17 of the 1,452 sheets are right. With the
first episode typed, 999 are.

### The owner's choices, approved on 2026-12-27

- **C1.** Ask when the disc's name says disc 2 or higher and no earlier disc of the season is known. The discs that do
  start at episode 1 cost one typed digit.
- **C2.** Ask also in sets that number their discs on through the seasons, where "disc 5" can open season 2.
- **C3.** A disc with no number in its name is left as it was: episode 1 is offered, and the sheet says that no earlier
  disc is known.
- **C4.** A gap is left as it was: with an earlier disc known, the numbers go on after the last known episode.

### Rulings made while building

- **R1.** The question is put only when a line wants a number, and not on a disc held for `episode_misnumbered`. A disc
  TheDiscDB maps has numbers, so the question would ask what the names already say.
- **R2.** Beside `ask` the document's `start` is 1, and beside `given` it is the number given. No suggestion uses it
  beside `ask`. The document's format stays as it is, and a reader that ignores `first` shows the earlier sentence.
- **R3.** The one-line form sends no `first`. The plan puts the question in the guided form only; in the one-line form
  each title is typed with its number anyway.
- **R7.** While the question stands, the titles that want a number are listed in the order the numbers will follow, and
  the sheet says which order that is. The owner plays the first row to answer, and by scan title that row is another
  title on many Blu-rays.
- **R8.** A `review` request that gives only `first` makes the engine fetch nothing from TMDb. A request is
  fetched for only when it names an identity or a season, and a first episode names neither.
- **R9.** A later disc is also asked when the session holds episodes of other discs but not episode 1. Without this, the
  disc after a set started from a later disc would be offered episode 1. This goes a little further than the words of C1
  and C4 as the owner approved them, and it was put to the owner with the pull request. The cost is one typed number on
  each further disc of such a set.
- **R10.** When the first episode given is taken, the sheet says so and names the episode the numbers start at.
- **R11.** When a disc is asked and no season is known, neither the sheet nor the plan says "of this season": there is
  no season that "this" could name.
- **R12.** TMDb's running times may still leave out the title listed first once the start is given, so the first number
  goes to the next title. The rule on running times is unchanged.
- **R13.** When another disc holds a later episode, the sheet says `and start at episode 1, the first one that no other
  disc holds.` The older sentence, "start after episode N", would be untrue there, and putting disc 2 in first makes
  this state ordinary.
- **R14.** On a sheet built with a given first episode, an answer for a group of tracks is written out for every wanted
  title, in the printed one-line form too. That form sends no `first`, so it must send by itself what the guided run
  sent.

### Not done

- No question for a disc with no number in its name (C3) or after a gap (C4).
- The one-line form of `lazymkvctl review` sends no `first`: there each title is given its number.
- `lazymkvctl score` does not count the question.
- The desktop app's own form of the question comes with its review page (phase 5a since 2026-12-29).
- A disc that is not asked, with no season known, still reads "no earlier disc of this season is known".
- The sentence on where the numbers start can name a number that the open lines skip, when a line of the same sheet
  already stands on it.
- While the question stands, a point about audio or subtitles still lists its titles by scan title.
- The line that says what Enter does stands above rows that show `?`, both at the gate, where it says `Enter = as
  shown`, and at a hold after a whole-disc copy, where it says that Enter means "not wanted" where nothing is shown.
  Enter on such a row is refused, and the refusal says what to type.

### How it was checked

On the Mac, on stand-ins, with made-up discs:

- Whole jobs with a later disc put in first are in `engine_tv_sheet.rs` and `ctl_engine.rs` of `lazymkv-fake-tools`.
  Passed: `engine_tv_sheet` 66, `ctl_engine` 27, `engine_tv` 25, `compare_job` 26, `report` 39.
- `lazymkv-ctl`: 304 passed. `lazymkv-core`: 3,114 passed, and 1 and 6 in its other test files.
- `golden check` gave the same result before and after the plan change, and `episode-replay` over the public data
  printed the same lines. The goldens hold no plan, so the first of these does not see the rule.

The whole suite runs on CI. No real disc was tried.

## PU-16: a DVD's play-all is found by its length

A "play all" title plays several episodes in one. On a Blu-ray its segments show that it repeats the other titles. A
DVD's segments start again in every title, so before this rule a DVD's play-all of at most 120 minutes was offered an
episode number, and four 22-minute episodes beside their 88-minute play-all were planned as a film when nothing else
said TV.

### What the rule does

A DVD title is a play-all when it is within 3 s of the sum of two or more other titles that follow one another in title
order. Only titles of episode length (15 to 120 minutes) count as parts, and the longest part is at most 15% longer than
the shortest. The play-all itself may have any length. A Blu-ray or UHD is as before. A disc that TheDiscDB maps takes
its episodes from TheDiscDB, as before.

- Where one of at most 120 minutes is on the sheet, it is suggested as not wanted, and the episode numbers go to the
  other titles.
- A longer one is on a show's sheet only when the disc was planned as a film and it was ripped. Its line is empty, and
  the owner types `n`.
- The parts count also when they were not ripped, or when their numbers stand already (R28).
- A title that one free episode of TMDb's season fits by itself (within 15% of its running time) is never suggested so.
- A play-all does not count when lazymkv decides from the titles' lengths whether the disc is TV, or compares them with
  a show's running times. A DVD with a play-all is TV, unless the owner, TheDiscDB or a TMDb match says film.
- The rule files nothing. A play-all of at most 120 minutes is ripped, and a number typed on its line files it. A
  longer one is not ripped from a TV disc no database knows, also when it is the rule that made the disc TV.

The sheet of a made-up disc, once the season is given:

```
1. Episodes: 5 titles are long enough to be episodes.
   You answered season 1.
   The suggestions follow MakeMKV's title order
   and start at episode 1: no earlier disc of this season is known.
   1 title looks like a play-all of other titles and is suggested as not wanted.
   To check one, play it from: <the job's rip folder>

   Season?     [Enter = 1]
   title 0   1:28:00   not wanted?   a play-all: as long as other titles in a row
   title 1   22:00     episode 1     "First"    TMDb 22 min
   title 2   22:00     episode 2     "Second"   TMDb 22 min
   title 3   22:00     episode 3     "Third"    TMDb 22 min
   title 4   22:00     episode 4     "Fourth"   TMDb 22 min
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted
```

The protocol version and the review document's format are unchanged. The document has a new reason a title is left out,
`play_all`.

### The counts behind it

Both counting commands were run again on the public data with the rule built.

`episode-order` printed the same lines as before. For the form of the rule that was built it now asks lazymkv's own
function, so the built rule answers as the counted one. All over DVDs, without TMDb's running times:

| | Without the rule | With it |
|---|---|---|
| Discs of episodes with every suggestion right (of 601) | 464 | 476 (13 gained, 1 lost) |
| Discs of episodes taken for TV from the disc alone (of 601) | 504 | 534 |
| Film discs taken for TV from the disc alone (of 408) | 11 | 13 |

`episode-replay` asks `tv::unmapped`, which has the rule now. Only its DVD rows changed, and the totals that hold them.
A play-all is no longer given an episode number, so the titles after it get their own. No "right by order alone" number
changed. Over the 604 DVDs it replays:

| DVDs | Earlier discs known | None known | First episode typed |
|---|---|---|---|
| Titles right | 1,996 to 2,021 | 557 to 569 | 2,145 to 2,179 |
| Discs right | 397 to 406 | 99 to 101 | 431 to 442 |

So two numbers of PU-15's counts are now a little better. With the first episode typed, 1,001 of the 1,452 later discs
are right (999, above). Over every disc, 1,820 are (1,809, in `docs/phase6/episode-counts.md`).

A further look over the public DVDs, with code that is not in the repository, at the discs with a play-all by length, by
TheDiscDB's labels and with the season marker of the disc's name counted:

| Discs with a play-all | Discs | Play-all over 120 minutes | 120 minutes or less |
|---|---|---|---|
| Of episodes, TV already without the rule | 214 | 205 | 9 |
| Of episodes, TV only with the rule | 30 | 12 | 18 |
| Of films, TV only with the rule | 2 | 0 | 2 (81 and 67 minutes) |
| Neither film nor episodes, TV only with the rule | 2 | 0 | 2 |

The two film discs are collections of TV episodes that TheDiscDB files as films. No film DVD of 408 loses a title longer
than 120 minutes.

### The owner's choices, approved on 2026-12-27

- **C5.** DVD only. On Blu-ray the rule loses as many discs as it gains, and the segments already show a play-all there.
- **C6.** Within 3 s. 1 s gives the same count; 5 s loses three discs in place of one.
- **C7.** The parts must be of about one length (15%). This is stricter than the design's first words. Wrong catches
  fall from 3 to 1.
- **C8.** Such a play-all also makes a DVD TV (8.3 rule 3.1). 25 more DVDs of episodes are TV than with the rule in 8.2
  alone.
- **C9.** A title that one of TMDb's episodes fits by itself is never suggested as not wanted by this rule.

### Rulings made while building

- **R19.** "Free" in C9 means an episode that TMDb lists with a running time and that the season's session does not
  hold, whatever the disc's first episode is. The rule and C9 act the same while the first episode is not known (PU-15).
  The cost: at worst one title is offered an episode number, as before the rule.
- **R20.** In the choices of what to keep, a play-all is no matter of taste: it repeats other titles.
- **R22.** A DVD's play-alls are left out of the comparison with a show's running times too, in both places the plan
  makes it, as a Blu-ray's are.
- **R25.** A film whose only feature is a DVD's play-all by length is not held for it (8.3 rule 3.5 still reads segments
  only). So a DVD that the owner calls a film can file its longest title without a second question. A length is weaker
  proof than segments, and a film that only a TMDb match made a film is held anyway.
- **R26.** None for the owner: only the order of a function's parameters.
- **R27.** What happens with a long play-all:
  - A play-all of at most 120 minutes is ripped and can be filed. A longer one is not ripped from a TV disc no database
    knows.
  - **The approved plan was wrong here.** It said "On a DVD nothing is dropped, so the play-all is ripped and the owner
    can still file it". That holds only up to 120 minutes. Ripping the longer ones too would copy the whole disc a
    second time on 217 of the 601 public DVDs of episodes.
  - The cost: on a disc that was TV already, this is as before. On a disc that the rule makes TV it is new, since the
    long title was ripped there as a film before. That is 12 of the public DVDs of episodes (by TheDiscDB's labels) and
    no film.
  - A film whose halves are titles too is planned as TV without its long title. Answered as a film, the sheet says to
    discard the job and remember the film, and the disc is ripped again. No such film is among the public ones.
  - The owner was told on 2026-12-28, and the pull request says it.
- **R28.** The plan and the sheet look for a play-all among all titles the plan considers (no menu loops, none too
  short), also the ones that were not ripped or whose numbers stand. Before, a play-all ripped alone from a DVD taken
  for a film was offered as episode 1 once the owner said it is a show.

### Not done, and what stays wrong

- A play-all over 120 minutes is not ripped from a TV disc no database knows (R27).
- A play-all with a double-length episode among its parts is not caught (C7).
- A double-length episode that TMDb lists as two, exactly as long as two other episodes, is suggested as not wanted.
  It was 1 disc of 601. The owner types its numbers.
- C9's cost: a real play-all is offered an episode number when TMDb lists a free episode of about its length. The owner
  types `n`.
- Without TMDb's season C9 cannot act: a double-length episode that is as long as two others is suggested as not wanted.
- Also without TMDb's running times: episodes that are each as long as two other titles in a row, such as two
  featurettes of half their length, are suggested as not wanted, and the featurettes get the numbers. No guard was
  built: it would be a rule nobody has counted (R29).
- A film DVD whose episode-length extras add up to the film, known to nothing but the disc, is now planned as TV. It is
  held, as every TV disc without a database is.
- A film DVD that a TMDb match names, with extras of episode length that add up to the film, used to file by itself. It
  is now held for the owner's yes (T44-R13).
- Nothing was tried on a real disc.

### How it was checked

On the Mac, on stand-ins, with made-up discs:

- Whole jobs on a made-up DVD (`corpus/scenarios/tv-unknown-play-all-dvd`) are in `engine_tv_sheet.rs`: Enter files the
  four episodes, and a number typed on the play-all's line files it.
- Passed, after the last change to the code: `engine_tv_sheet` 68, `ctl_engine` 28, `engine_tv` 25, `compare_job` 26
  and `report` 39 of `lazymkv-fake-tools`. `lazymkv-core`: 3,184, and 1 and 6 in its other test files. `lazymkv-ctl`:
  305. `lazymkv-dev`: 743.
- `engine_copy` 19 and `engine_disc_phase` 74 passed after the kind change.
- `golden check` gave the same result as before: 49 pass, 0 fail, 24 skipped.

The whole suite runs on CI.
