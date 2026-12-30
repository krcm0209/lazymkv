# Phase 6, PU-14: a film or show is found when the disc's name is untidy

These are the notes of PU-14 (design, section 16.1), built early, before the rest of phase 6. The first part cleans the
disc's name. It was built on the branch `claude/lookups-untidy-names-5adeab`, cut from main `4b199eef`, by the plan
`docs/superpowers/plans/2026-12-27-untidy-disc-names.md`. The owner ruled on it on 2026-12-25, as finding F15 of phase
4's acceptance (`docs/phase4/acceptance.md`). The second part lists what the volume label finds on the review sheet. It
was built on the branch `claude/label-search-suggestions`, on top of the first. The third part finds a film whose disc
name ends in marks for the edition and the part. It comes from finding H1 of phase 4b, a real 4K disc. The fourth part
reads a disc number that is in brackets, a word or a Roman numeral. It was built on the branch
`claude/disc-number-words`, on top of the third. The fifth part keeps a year that is the title's own. It was built on the
branch `claude/title-year`, cut from main `9342b0a1`. The sixth part reads a season number that is in words. It was built
on the branch `claude/season-words`, cut from main `d700e3ce`.

## What changed

Some discs carry a name such as `EXAMPLE FILM - Ultra HD Blu-ray™`. lazymkv asked TMDb for the whole of it, and TMDb
found nothing. Now the format phrase at the end is dropped before the search, with its trademark sign and the hyphen
before it, so TMDb is asked for `EXAMPLE FILM`.

The change is in `crates/core/src/lookup/name.rs`. The search and the comparison of its results both read the cleaned
name, so they follow by themselves. A disc found this way is judged like any other: one plausible result and a fitting
running time give 0.90 (section 8.1, step 4), which files by itself. One small change in `crates/clients/src/chain.rs`
goes with it (R7).

## The rules (rulings PU14-R1 to R8)

- **R1. What a phrase is.** The last words of the name, all from this list: `Ultra HD` (also `Ultra-HD`, `UltraHD`),
  `4K`, `UHD`, `Blu-ray`, `Bluray`, `BD`, `DVD`; `Disc` straight after a Blu-ray word; `3D` or `S3D` after another word
  of the list. Each may carry ™ or ® and may stand in brackets, in any case. A disc number or a season marker after the
  phrase does not hide it.
- **R2. When it counts.** Only when it holds a trademark sign. `Example - Ultra HD` and `EXAMPLE_UHD` keep today's rule.
  Why: a title may end in the words themselves, such as a scenic disc named `Fireplace 4K Ultra HD`, and it is found
  today. All three recorded phrases carry the sign. If wrong: a disc with the phrase and no sign is still not found.
- **R3. It goes from both forms** that are searched, the cleaned name and the name with its tags kept (ruling H1).
  Otherwise `The Story of Us - Ultra HD™` would find nothing, because the cleaned form also loses `Us`.
- **R4. The separators before it go too:** a hyphen, a dash, a colon or a bar standing alone. One with no phrase after
  it stays, as today. A phrase starts after the last separator, so in `Example 4K - Ultra HD™` the `4K` stays.
- **R5. `3D` never starts a phrase,** so `PIRANHA 3D Blu-ray™` is still searched as Piranha 3D.
- **R6. A placeholder with a phrase is still a placeholder.** `UNTITLED - Blu-ray™` is never searched. The first version
  of the change missed this: it would have searched for a film named Untitled. The measurement below found it.
- **R7. A job that was already searched keeps its answers** when the new version is installed. A new rip of the disc is
  searched with the new name. A search that still waits for TMDb is asked with the new name too. If that name has no
  letter (`1917 - Ultra HD Blu-ray™` is now read as `1917`, which section 8.1 never searches), the waiting search is
  dropped. Without that the job would have waited for ever.
- **R8. A bare year before a phrase stays in the form with the tags.** `Blade Runner 2049 - Ultra HD™` is searched as
  `Blade Runner` and as `Blade Runner 2049`, and a result that equals the longer name wins (ruling H1). A release year
  costs one more request and nothing else. A year in brackets leaves both forms. The fifth part made this the rule for
  every name, with or without a phrase.

The season and the disc number are still read from the whole name.

## The measurement

Made on 2026-12-27 with a scratch program that is not in the repository. It printed what the code makes of each name,
before and after the change. No request was sent to TMDb.

| Names | How many | What changed |
|---|---|---|
| Public: every disc name and volume label of the 2,782 scans in TheDiscDB's data | 4,067 | none |
| Recorded: the names and labels of `corpus/` and of the owner's private recordings | 37 | 3, each the phrase alone |
| Made up: each public name with four phrases that carry no sign | 16,268 | none |
| Made up: each public name with ten phrases that carry a sign | 40,670 | see below |

- **No recorded name that finds its title today loses it.** Only names that carry a phrase can change at all, and no
  public name carries one. So the public scans whose name equals the show's title are the same before and after: 1,601
  by the disc's name and 1,521 by the volume label.
- **The three recorded names.** Two become the film's name exactly. The third becomes the film's name followed by the
  name of its cut in brackets (`EXAMPLE FILM (Unrated)`), and TMDb's title does not hold that. Only the volume label
  would find it.
- **The made-up names with a sign.** 40,426 give exactly what the name without the phrase gives. In the other 244 the
  cleaned form is the same and only the form with the tags differs: 120 end in a year, which now stays (R8), and 124
  end in a plain tag with no separator before the phrase (`EXAMPLE_UHD_ULTRA_HD™`), which counts as part of it. The
  season and the disc number are the same in all of them.

What this does not show. The public data holds shows only. Its names come from MakeMKV, which drops the phrase itself,
so it cannot say how many discs carry one. And the three cleaned names were not sent to TMDb: that is a live request,
which needs the owner's word. During phase 4's acceptance TMDb found nothing for two of the three names, sent with the
phrase.

## The second part: the label suggests films and shows

The owner answered both questions on 2026-12-27 ("Accept all"). **B1:** the volume label is searched too, as a
suggestion on the review sheet. **B2:** accents and "&" are evened out only to order that list. Why, on the same 2,782
public scans:

| What is compared with the show's title | Scans it finds |
|---|---|
| The disc's name, as today | 1,601 |
| The volume label, where the name finds nothing | 272 more |
| Accents and "&" evened out, where both find nothing | 1 more |
| None of these | 908 |

A disc's name often holds more than the title (`Example Show: Season Three (Disc 2)`), while its label is short
(`EXAMPLE_SHOW_S3D2`). A row on the sheet looks like this:

```text
   2. TV show   Example Show (2005)   TMDb 900403   <- found by the disc's label
```

The plan is `docs/superpowers/plans/2026-12-27-label-search-suggestions.md`. Its rulings:

- **PU14-S1. The search is made while the sheet is built, and is not saved.** So no plan, decision or replay can read
  it, and a film it finds is filed only when the owner picks it. The first idea was one more step in the lookups with a
  saved file of its own. That would have changed the status file, the restart and the six-month refetch too. Cost: TMDb
  is asked again each time such a sheet is built, and the sheet waits for the answer, at most 10 seconds.
- **PU14-S2. When it is made.** The plan has no TMDb ID and no plausible result, the sheet is not built for a film or
  show the owner picked, and the label says something else than the name. A disc whose name was its label is not
  searched twice, and a placeholder label is never searched.
- **PU14-S3. One request,** for the label's cleaned form.
- **PU14-S4. Its rows come after today's rows,** so the number of an older row means what it meant. A film or show
  already listed is not repeated, and at most five are added. Enter never takes one. First come the results that equal
  the label with its tags kept (`PIRANHA_3D` is searched as `PIRANHA`, and `Piranha 3D` comes first), then those that
  equal what was searched, then the rest.
- **PU14-S5. When TMDb does not answer** the sheet is shown without those rows, and one sentence says so.
- **PU14-S6. The number of such a row is not sent unseen.** The search is made again for each sheet, so row 7 can be
  another film the next time. `lazymkvctl review JOB --answer "identity=7" --yes` is therefore refused for such a row.
  The refusal names the film it is now and the words that take it, for example `identity=movie 900403`. The guided
  questions, and the printed line without `--yes`, send the film's own ID, so they need no such rule.

What is sent: the cleaned label goes to TMDb. Before this, a label was sent only for a disc with no name of its own.

## The third part: marks for the edition and the part at the end of the name

A film on two discs can carry a name such as `EXAMPLE FILM (EXT.) PT. 1`. TMDb's first result was the right film, but
lazymkv wants the film's title to equal the disc's name, and `(EXT.) PT. 1` is not in the title. So the job was held as
an unknown film, and the check for a film that is too short could not run, because it needs the film. After the owner
named the film, the job was held a second time as too short.

The owner said yes to this rule on 2026-12-29 ("Build it"):

- **PU14-M1. The full name first.** The rule runs only when no result equals the name as today. A title that itself
  ends in `Part Two` is therefore found as before, and can file by itself.
- **PU14-M2. What is dropped.** One part mark at the end, then one edition mark in brackets at the end, with the
  separators before them. A part mark is `PT`, `PT.` or `PART` with a number (`1` to `99`, `One` to `Ten`, `I` to `X`),
  in brackets or not, also `PT1`. An edition mark is, in round or square brackets, `EXT.`, `Extended`, `Unrated`,
  `Uncut`, `Theatrical`, `Remastered` or `Restored`, alone or before `Cut`, `Edition`, `Version` or `Release`; and
  `Director's`, `Special`, `Final`, `Ultimate` or `International` before one of those four words. What is left is
  cleaned again, so a year before the mark goes too. A tag or a year may be the title's own, so the shorter name that
  keeps it is compared first: `EXAMPLE 2049 (Extended)` is `EXAMPLE 2049` before it is `EXAMPLE` (ruling H1). A name
  with nothing left to search keeps its marks.
- **PU14-M3. No new search.** The results in hand are compared again with the shorter name. The film's record is then
  fetched, as for any film found by its name. The volume label is no longer searched for such a disc, because the sheet
  now names a film (PU14-S2).
- **PU14-M4. A part that may be the title's own stays.** When a result is called `EXAMPLE FILM Part III` (or `Pt.`,
  `Part3`), the disc `EXAMPLE FILM Part 3` is not taken for `EXAMPLE FILM`. This matters only when a part mark would go:
  a disc `EXAMPLE FILM (Remastered)` is still found when the results also list a third part.
- **PU14-M5. It never files by itself.** The film is always step 5 of section 8.1 (0.50, `identity_ambiguous`), also
  when its running time fits. The sheet names it and the owner confirms it. Why: another film can have the shorter name
  and the same length. In the data below the one wrong film has the right one's running time to the minute.
- **PU14-M6. It does not give the disc's kind** (section 8.2, source 3). That source needs a match on the full name.
- **PU14-M7. The sheet hides no other result.** The film it found comes first, and TMDb's other results follow it, five
  in all. Before the change such a sheet listed the first five results, so the right film stays in view when the
  shorter name found a wrong one.

The check for a film that is too short now runs the first time, because the record is there. One sheet then asks which
film it is and says that the disc holds too little of it.

### The count

Made on 2026-12-29 over 5,655 scans in TheDiscDB's data, of which 5,579 have a disc name and a TMDb title. No request
was sent to TMDb.

| Disc names that end in such marks | How many | The title itself | Right without the marks | Wrong | Nothing |
|---|---|---|---|---|---|
| Edition in brackets, then part | 12 | 0 | 12 | 0 | 0 |
| Edition in brackets only | 22 | 0 | 22 | 0 | 0 |
| Part only | 38 | 16 | 17 | 1 | 4 |
| Together | 72 | 16 | 51 | 1 | 4 |

- **The one wrong name** is a third part that TMDb writes `Part III` and the disc writes `Part 3`. M4 stops it.
- **After the change** the finished code read all of these scans. Each name was compared with every title of the data
  that starts with the same word. The rule found the right film or show for 51, nothing for 4, and stopped at 1 (M4). It
  found no wrong one. All 51 are held.

What this does not show. The data does not hold TMDb's own answers. That TMDb lists the film when it is asked for the
full name was seen on one real disc only, whose name ends in both marks. When TMDb's answer does not hold the film, the
rule finds nothing and the disc is held as before. One recorded name of the first part ends in an edition in brackets.
Its recorded answer is empty, but it was asked with the format phrase, so it does not say what TMDb gives without the
phrase. If TMDb leaves the other parts out of its answer, or calls the part `EXAMPLE FILM 3` or `Chapter Three`, M4
cannot see it. The film is then named wrongly on the sheet. M5 still holds it, and M7 lists the other results.

## The fourth part: a disc number in brackets, in words or in Roman numerals

lazymkv read `Disc 1` and `D1` as a disc number, but not `(Disc 1)`, `DISC ONE` or `Disc II`. Those stayed in the name,
so no result was equal to it, and the job was held as an unknown film or show.

The owner said yes to the rule and to the hold on 2026-12-29 ("Rule and hold"):

- **PU14-D1. What is read.** `disc` and a number: digits, a word from `one` to `ten`, or a Roman numeral from `I` to
  `X`. It may stand anywhere in the name, as before. A word or a Roman numeral that a hyphen joins to more is not read:
  `EXAMPLE DISC I-II` stays whole.
- **PU14-D2. Brackets.** Round or square brackets may stand around the disc number, and go with it. They must hold
  nothing else: `(Disc 1 of 2)` stays in the name. `(D1)` is read too.
- **PU14-D3. A lone `D` needs digits.** `D ONE` and `D II` stay, because a title can hold them.
- **PU14-D4. A film on disc 2 or higher is held.** A film that only its name found is step 5 of section 8.1 (0.50,
  `identity_ambiguous`) when the name gives disc 2 or higher in any spelling, also when its running time fits. The sheet
  names the film and the owner confirms it. Why: such a disc often holds the extras, and one of them can run as long as
  the film. A show is not concerned, because a show found by its name is held anyway. A disc that TheDiscDB knows, or
  that the owner has named, is not concerned either. A number that cleaning leaves in the name is the title's and does
  not count: `D2: EXAMPLE FILM` is not held for it, and `D2: EXAMPLE FILM (Disc 2)` is.

These follow from it, or came from the review:

- **PU14-D5. The marks of the third part are uncovered.** `EXAMPLE FILM (Extended) (Disc 1)` is now found as `EXAMPLE
  FILM`, and held (M5). A disc number after a hyphen leaves that hyphen at the end of the name. The third part now skips
  it, so `EXAMPLE FILM (Extended) - Disc 1` is found and held as well.
- **PU14-D6. A year may be the title's own.** `EXAMPLE 2000 (Disc 1)` is searched as `EXAMPLE` and as `EXAMPLE 2000`,
  and the second wins when TMDb has it (as in R8). Without this the disc could file by itself as the film `EXAMPLE`. It
  covered only the new spellings. The fifth part made it the rule for every name.
- **PU14-D7. A placeholder with a disc number is still a placeholder.** `Untitled (Disc 1)` is never searched. This
  covers `UNTITLED_DISC_1` too, which was searched as `UNTITLED` before.
- A show's disc now has its number, so from disc 2 on the sheet asks for the first episode when no earlier disc is known
  (PU-15).

### The count

Made on 2026-12-29 over the same 5,655 scans. The finished code read the disc's own name of each, before and after. No
request was sent to TMDb.

| Written as | Scans whose name changes | The right title now | Another title | Still nothing |
|---|---|---|---|---|
| `(Disc 1)` | 224 | 114 | 0 | 110 |
| `DISC ONE` | 68 | 32 | 1 | 35 |
| `Disc II` | 2 | 2 | 0 | 0 |
| Together | 294 | 148 (42 films, 106 shows) | 1 | 145 |

- No name that was right before is lost, no season number changes, and no disc number that was read before changes.
- The number equals the one in TheDiscDB's own entry in 217 of the 218 scans that have both.
- The one other title is one show found in place of another. A show found by its name is held.
- About 110 of the 145 that still find nothing write the season as a word (`Season One`). The sixth part reads those.
- PU14-D5 finds two more scans, both of one film.
- Why the hold: four scans of one film's bonus disc have a title as long as the film that is not the film. Their names
  are in the new spelling, so before the change they were held as unknown. The hold also stops two discs that hold no
  film although a length fits, and six discs that would have been right. Four of those six are in the old spelling:
  they could file by themselves before, and now the owner confirms them.

What this does not show: the data holds the titles, not TMDb's own answers.

## The fifth part: a year that is the title's own

Cleaning drops a year at the end of the name, because it is mostly the year of the release. In `BLADE_RUNNER_2049` it is
the title's own, and lazymkv took the disc for the film `Blade Runner`. The length of the film was then the only guard.
A film `EXAMPLE 2000` of 88 minutes could have been filed as a film `EXAMPLE` of 90. The first and the fourth part had
found this and closed it for their own names only (R8 and D6).

The owner said yes to the fix on 2026-12-29 ("Yes, fix it"):

- **PU14-Y1. With the year first.** Every name that ends in a bare year is searched with the year and without it. A
  result that equals the name with the year is the only plausible one. When there is none, the name without the year
  counts, as before. A year in brackets is always the release's.
- **PU14-Y2. A tag keeps its place.** There are two searches at most. `EXAMPLE_3D_2010` is still searched as `EXAMPLE`
  and `EXAMPLE 3D`, because the tag may be the title's own. The results of those two are then compared with the form
  with both (`EXAMPLE 3D 2010`), then with the tag, then with the year (`EXAMPLE 2010`), then with neither. The first
  form that any result equals decides.
  R8 and D6 had put the year next to the tag, so `Example 3D 2010 - Blu-ray™` was not found as `Example 3D`. That is
  mended.

A job from before the new version keeps its answers, and they are compared by the new rule. When its lookups were not
finished, the second search is asked too. If TMDb cannot be reached then, the job waits for it, as for any lookup. A job
that is held or filed under another film can therefore change to the right one when the owner answers something else on
its sheet. It is then held once more, because the record of that film is not in hand.

### The count

Made on 2026-12-29 over the same 5,655 scans, by the disc's own name and by the volume label. No request was sent to
TMDb.

| Read from | Scans whose name ends in a bare year | Another film before, right now | Right before and now | Nothing |
|---|---|---|---|---|
| The disc's name | 22 | 7 | 14 | 1 |
| The volume label | 33 | 7 | 24 | 2 |

- These are discs of three films, whose titles end in 1984, 2000 and 2049. Their lengths differ enough from the shorter
  titles that none would have been filed wrongly. The job would have been held, with the wrong film on the sheet.
- No name that was right before is lost, and nothing else about any of these names changes. Each of them costs one more
  search, but for one label that has a tag too (Y2).

What this does not show: the data holds the titles, not TMDb's own answers.

## The sixth part: a season number in words

lazymkv read `Season 1` as a season number, but not `Season One` or `The Complete First Season`. Those words stayed in
the name, so no show was equal to it, and the job was held as an unknown show with no season.

The owner said yes to this on 2026-12-29 ("Yes, build it"):

- **PU14-W1. The number after the word.** `season` or `series` and a number from `one` to `ninety-nine`, with a hyphen
  or a space inside it (`Season Twenty-One`). A lone `S` needs digits. A Roman numeral is not read (`Series II`), and
  neither is a word that a hyphen joins to more (`Mini-Series One`).
- **PU14-W2. The number before the word.** `First Season`, `Fifteenth Season`, `Second Series`, from `first` to
  `ninety-ninth`. `The`, `Complete` or both straight before it go with it: `EXAMPLE SHOW: The Complete First Season` is
  searched as `EXAMPLE SHOW`. `The Final Season` has no number, so it stays.
- **PU14-W3. A sign after the number.** A comma, a colon or a semicolon at the end of the season number goes with it:
  `Season One: Disc One`. This holds for digits too. `EXAMPLE SHOW - Season 7, Disc 1` lost the word before, but not the
  `7,`, so nothing was found.
- **PU14-W4. Only after the show's name.** A name that begins with such words may be a title (`The First Season`), so it
  stays as it was. For the same reason `Series 7: EXAMPLE` keeps its `7:`. A tag or a disc number is no show's name, so
  `4K The First Season` stays too.
- **PU14-W5. A title may end in such a word.** `SAFETY FIRST SEASON 2` is season 2 of `SAFETY FIRST`, not season 1 of
  `SAFETY`: when another season number follows, the ordinal is the title's. After `Complete` it is the season's. `First
  and Second Season` names no one season, so it stays.

A name with two seasons is read as it was with digits. `Season One & Two` leaves `& Two` in the name, so the show is not
found. `Season One & Season Two` is read as season 1, and so is `Season 1, Season 2` now that its comma goes. The disc is
held, and the owner can give another season on the sheet.

A show that is found by its name is never filed without the owner's episode numbers (section 8.5). What changes is the
sheet: it now names the show and the season. Such a name also says that the disc is TV (section 8.2). In one case the
season decides more, as with digits before: when TheDiscDB knows the disc and gives its episode numbers but no season,
the season comes from the name, and the disc can file by itself.

### The count

Made on 2026-12-29 over the same 5,655 scans, by the disc's own name. No request was sent to TMDb.

| Written as | Scans whose name changes | The right title now | Still nothing |
|---|---|---|---|
| `Season One` | 207 | 194 | 13 |
| `The Complete First Season` | 90 | 80 | 10 |
| `Season 7,` or `Season 1:` | 62 | 33 | 29 |
| Together | 359 | 307 | 52 |

- No name finds another title, none that was right before is lost, and no name of a film changes.
- The season number is new in 297 of them. TheDiscDB's own entry gives a season in 294 of the 359, and the two agree in
  every one.
- The volume label changes in 55 scans: 33 find the right title now, and 22 still find nothing.
- What still finds nothing has more words in the name (`The` at its end as in `EXAMPLE, The: Season 2`, `Side A`, a part
  or a subtitle of the season), `&` where TMDb has `and`, or a show that TMDb lists under a longer title.

What this does not show: the data holds the titles, not TMDb's own answers.

## The reviews

**The first part.** One fresh reviewer read the whole change and ran about 150 difficult names through the old and the
new code. Two faults in the first version were found and fixed, tests first. A title that ends in a year was cut to
another film's name (`Blade Runner 2049` to `Blade Runner`; now R8). And `Ultra HD` counted without a sign, so a title
that ends in those words lost them (now R2). The waiting search of R7 was the third.

**The second part.** One fresh reviewer read the change and followed every reader of the list. Nothing the label finds
can file by itself. One real fault was found and fixed, tests first: a number typed with `--yes` could name another
film than the one the owner had read (now S6). Two small ones were in the order of the list: the label's tags were not
looked at, and a title with a `™` could be missed (now S4).

**The third part.** One fresh reviewer read the change and followed every reader of the identity. Nothing found this way
can file by itself. These faults were found and fixed, tests first. A tag or a year of the title's own was lost, so
another film could be named although the right one was in the same answer (now in M2). The sheet then listed only the
wrong film (now M7). M4 missed `Pt.2`, `Part2` and a part after a hyphen. A name with two parts (`Part 1&2`) and a
placeholder with a part (`DVD_VIDEO_PART_1`) were shortened. The case of a film beside a show of the same name, which
ruling A2 files by itself, had no test: the code was right, and the new test fails when the code is broken on purpose.

**The fourth part.** One fresh reviewer read the change, ran 368 names through the old and the new code and followed
every reader of the disc number. Four faults were found and fixed, tests first. A title that itself begins like a disc
number (`D2: EXAMPLE FILM`) was held for it (now in D4). A year of the title's own was cut, so another film could be
found, and file by itself when the lengths are close (now D6). `DISC I-II` was cut after the first numeral (now in D1).
A placeholder with a disc number was searched (now D7).

**The fifth part.** One fresh reviewer read the change, ran 135 difficult and 60,000 generated names through the old and
the new code and followed saved and waiting jobs through a restart. The cleaned name, the season and the disc number
never differ. One fault was found and fixed, test first: a title with a tag word and a year of its own (`EXAMPLE US
2049`) was not compared whole (now in Y2). A name with a tag, then an edition or part mark, then a year can now find the
title with the tag, where only the shorter one was compared before. It is held, as every film found without its marks.

**The sixth part.** One fresh reviewer read the change, ran about 300 difficult and 300,000 generated names through the
old and the new code, broke the code in 21 ways to see if the tests notice, and followed the season to the plan and the
sheet. One real fault was found: an ordinal at the end of a title was taken as the season (now W5). Four smaller ones: a
tag or a disc number counted as the show's name (now in W4), `First and Second Season` was read as season 2 (W5),
`EXAMPLE, The - Second Season` was not read, and `Mini-Series One` was (now in W1). All are fixed, tests first. Two
sentences of these notes said too much and were corrected: the one on two seasons and the one on filing. After the
fixes, 60,000 new generated names kept every disc number and every season that they had, except names that hold two
different season numbers.

## Tests

**The first part.** Nine new tests: six in `name.rs`, two in `lookup/tests.rs` and one in `chain.rs`. No old test
changed.

- After the review's fixes, on the Mac: all unit tests of `lazymkv-core` (2,494) and `lazymkv-clients` (109) pass.
- Before those fixes, on the Mac, the whole workspace without `lazymkv-ocr` and the real-`mkvmerge` tests: 5,759 passed,
  0 failed, 6 ignored. It was not run again there after the fixes. The pull request's CI does that on three systems.

**The second part.** Eleven new tests: two in `name.rs`, three in `review_doc.rs`, one in `review_tv.rs`, one in the
terminal client and four in `engine_unsure.rs`, which run the whole engine. No old test's expectation changed. On the
Mac, after the review's fixes: all unit tests of `lazymkv-core` (2,500) and `lazymkv-ctl` (200), the 71 unit tests of
`lazymkv-engine` that touch the review, and 161 whole-engine tests in five files pass, 0 failed. The whole workspace was
not run there. The pull request's CI does that on three systems.

**The third part.** Twenty-three new tests: nine in `name.rs`, eleven in `lookup/tests.rs`, and one each in
`plan/mod.rs`, `review_doc.rs` and `chain.rs`. No old test changed. On the Mac, after the review's fixes: all tests of
`lazymkv-core` (3,370 unit tests) and `lazymkv-clients` (110) pass, 0 failed. The whole workspace was not run there. The
pull request's CI does that on three systems.

**The fourth part.** Eighteen new tests: ten in `name.rs` and eight in `lookup/tests.rs`. No old test changed. On the
Mac, after the review's fixes: all tests of `lazymkv-core` (3,388 unit tests) and `lazymkv-clients` (110) pass, 0
failed. The whole workspace was not run there. The pull request's CI does that on three systems.

**The fifth part.** Six more tests than before: one in `name.rs` and five in `lookup/tests.rs`. The test of D6 became
the test of Y1. Of two old lines that pinned `BLADE_RUNNER_2049` without its year, one now expects it and one no longer
names it. On the Mac, after the review's fix: all tests of `lazymkv-core` (3,394 unit tests) and `lazymkv-clients` (110)
pass, 0 failed. The whole workspace was not run there. The pull request's CI does that.

**The sixth part.** Six more tests than before: five in `name.rs` and one in `lookup/tests.rs`. One old test pinned that
`Season One` is not read. It became the tests of the new rules, and what it says of brackets stayed. One line of an
older test had `Season Three` as an example of a name that is not found, and has another example now. On the Mac, after
the review's fixes: all tests of `lazymkv-core` (3,425 unit tests) and `lazymkv-clients` (110) pass, 0 failed. The whole
workspace was not run there. The pull request's CI does that.

## Limits

- A phrase in the middle of a name stays. Words that are not on the list stay too: `EXAMPLE FILM - Limited Edition
  Blu-ray™` is searched as `EXAMPLE FILM - Limited Edition`, which finds nothing, as today.
- These stay as they are today: a phrase with no sign, or with `(TM)` or `(R)` in place of one; one followed by a year
  or a region; and one written without a space (`FILM-Ultra HD Blu-ray™`).
- A title that itself ends in such words and a trademark sign would lose them. No public or recorded name does.
- The label is not searched for a disc whose TheDiscDB entry has a title but no TMDb ID when the label says the same as
  the disc's name. It is not searched either when Windows could not read the label and the disc has no name, although
  MakeMKV's scan may hold one. Both are rare.
- A name with a tag and a year is searched with the tag, not with the year (Y2). `EXAMPLE_2049_UHD` finds the film
  `EXAMPLE 2049` only when TMDb lists it on the first page of its answers for `EXAMPLE` and `EXAMPLE UHD`. If it does
  not, the disc is read as `EXAMPLE`, as before, and only the length can stop it.
- When a name ends in the year of the release and TMDb also has a title that is the name with that year (a short film
  `EXAMPLE 2018` beside the film `EXAMPLE`), that title counts alone. The length then holds the disc, unless it fits,
  and the sheet lists only that title. How often TMDb has such titles was not checked.
- **Found, not changed:** when the disc has a name of its own with no disc number, and only the volume label says disc 2,
  the film is not held (D4 reads the name). One film disc of the data is like this, and its length does not fit.
- An edition with no brackets stays in the name (`EXAMPLE FILM: Extended Edition`).
- A season in brackets stays in the name (`(Season 2)`), and so do a season in Roman numerals (`Series II`), words that
  name no season number (`The Final Season`, `The Complete Series`), `Disc A`, `Discs 1`, a disc number above ten in
  words, and one in brackets with other words (`(Disc 1 of 2)`).
- `1st Season` is not read either, nor is `SEASON-ONE` after a hyphen (`EXAMPLE-SEASON-ONE`). `Season One Hundred` is read
  as season 1. `The Complete Season One` leaves `The Complete` in the name.
- `Series Four Disc Set` is read as season 4, as `Series 4 Disc Set` was before.
- A show whose title is only digits (`24: Season One`) leaves no letter when the season goes, so it is not searched. That
  was so for `24: Season 1` too.
- **Found, not changed:** a film whose title itself ends in a season number is taken for a show's disc. `Open Season 2`
  is searched as `Open`, season 2, as before all six parts.
- A job that was held as unknown before this change is installed has no record of the film. The owner names the film
  once more, or the disc is ripped again.
