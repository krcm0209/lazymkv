# Phase 6: the first episode of a later disc is asked (PU-15)

The design is section 8.5 of `docs/superpowers/specs/2026-10-04-lazymkv-design.md` and PU-15 of its section 16.1. The
plan is `docs/superpowers/plans/2026-12-27-episode-suggestions.md`. The play-all rule of the same plan (PU-16) is not
built by this work.

## What the rule does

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

## The counts behind it

`docs/phase6/episode-counts.md` counts TheDiscDB's public discs, each as if no other disc were known. Of 1,452 discs
that call themselves disc 2 or higher, 26 start at episode 1. From episode 1, 17 of the 1,452 sheets are right. With the
first episode typed, 999 are.

## The owner's choices, approved on 2026-12-27

- **C1.** Ask when the disc's name says disc 2 or higher and no earlier disc of the season is known. The discs that do
  start at episode 1 cost one typed digit.
- **C2.** Ask also in sets that number their discs on through the seasons, where "disc 5" can open season 2.
- **C3.** A disc with no number in its name is left as it was: episode 1 is offered, and the sheet says that no earlier
  disc is known.
- **C4.** A gap is left as it was: with an earlier disc known, the numbers go on after the last known episode.

## Rulings made while building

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

## Not done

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

## How it was checked

On the Mac, on stand-ins, with made-up discs:

- Whole jobs with a later disc put in first are in `engine_tv_sheet.rs` and `ctl_engine.rs` of `lazymkv-fake-tools`.
  Passed: `engine_tv_sheet` 66, `ctl_engine` 27, `engine_tv` 25, `compare_job` 26, `report` 39.
- `lazymkv-ctl`: 304 passed. `lazymkv-core`: 3,114 passed, and 1 and 6 in its other test files.
- `golden check` gave the same result before and after the plan change, and `episode-replay` over the public data
  printed the same lines. The goldens hold no plan, so the first of these does not see the rule.

The whole suite runs on CI. No real disc was tried.
