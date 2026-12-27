# Phase 6, counted first: suggested episode numbers (PU-15) and play-all titles by length (PU-16)

These are the counts that PU-15 and PU-16 of the design's section 16.1 ask for before anything is built. They were made
on 2026-12-27 on branch `claude/episode-counts-e8a78a`. No rule of lazymkv has changed. The rules the counts support are
proposed in `docs/superpowers/plans/2026-12-27-episode-suggestions.md`.

The data is TheDiscDB's public repository at commit `b54d1922`: every `discNN.json` with its scan log `discNN.txt`,
2,779 series records and the film records. Both commands print counts only, and either can be run again:

```
lazymkv-dev episode-replay <folder of TheDiscDB's data>
lazymkv-dev episode-order <folder of TheDiscDB's data>
```

"Right" below means that the sheet's suggestion needs no correction: every title that TheDiscDB labels as an episode is
suggested with that episode's numbers, and no other title is suggested a number.

## PU-15: the suggested numbers, disc by disc

`episode-replay` puts the discs of each release in, one after another, and asks `tv::unmapped`, the function the plan
uses, for the numbers. A test holds its answers against `plan::plan`. Each disc is counted three times: with the earlier
discs of the season known, with none known, and with none known but the disc's first episode typed by the owner.

| Discs | Format | Discs | Titles | Earlier discs known: titles, discs right | None known: titles, discs right | First episode typed: titles, discs right |
|---|---|---|---|---|---|---|
| First of a season | DVD | 168 | 778 | 557, 99 | 557, 99 | 605, 112 |
| | Blu-ray | 568 | 3,162 | 2,308, 371 | 2,308, 371 | 2,338, 377 |
| | UHD | 65 | 317 | 280, 54 | 280, 54 | 284, 55 |
| Later | DVD | 436 | 1,708 | 1,445, 299 | 0, 0 | 1,540, 319 |
| | Blu-ray | 1,277 | 6,011 | 4,525, 811 | 67, 5 | 4,746, 852 |
| | UHD | 120 | 469 | 393, 90 | 12, 0 | 410, 94 |
| All | all | 2,634 | 12,445 | 9,508, 1,724 | 3,224, 529 | 9,923, 1,809 |

- With the earlier discs known, 1,724 of 2,634 discs (65%) and 9,508 of 12,445 titles (76%) are right.
- With none known, a later disc is almost never right: 5 of 1,833.
- Typing one number, the first episode, repairs most of that: 1,265 of 1,833.
- By order alone, setting aside which titles are no episodes, 1,434 of 1,833 later discs are right (78%).

**What the disc's own number says.** Every disc, taken as if no other were known:

| Number in the disc's name | Discs | Start at episode 1 | Start later | Right from episode 1 | Right with the first episode typed |
|---|---|---|---|---|---|
| none | 626 | 209 | 417 | 148 | 436 |
| 1 | 556 | 538 | 18 | 364 | 374 |
| 2 or higher | 1,452 | 26 | 1,426 | 17 | 999 |

So a disc that calls itself "disc 2" or higher starts at episode 1 in 26 of 1,452 cases (2%). 20 of those 26 are in sets
that count their discs on through the seasons, so that "disc 5" opens season 2: in turn, 24 such discs open a season and
20 of them start at episode 1. A disc with no number in its name starts at episode 1 in 207 of 234 cases when it is the
first disc of its season in the set.

**Against the study.** The study counted 1,213 of 1,584 later Blu-ray discs right by order alone (77%). This count gives
970 of 1,277 (76%) for the later discs of a season, and 1,219 of 1,630 (75%) for every Blu-ray disc after the first of
its set, which is probably how the study counted. The study's programs are not in the repository.

## PU-16: a title as long as two or more others in a row

`episode-order` takes the rule as the design words it: a title within 3 s of the sum of two or more consecutive other
episode-length titles. It also counts a slack of 1 s and 5 s, and a stricter form, "alike", in which the longest part is
at most 15% longer than the shortest, the limit 8.2 already sets for a disc's episodes. The command's first two tables
are the ones it printed before.

**Discs that become right** (discs with an episode among the suggested titles; "today" is with the picture rule):

| Format | Discs | Right today | 3 s, parts of any length | 3 s, alike |
|---|---|---|---|---|
| DVD | 601 | 464 | 476 (13 gained, 1 lost) | 476 (13 gained, 1 lost) |
| Blu-ray | 1,839 | 1,263 | 1,263 (2 gained, 2 lost) | 1,263 (2 gained, 2 lost) |
| UHD | 182 | 150 | 150 (0, 0) | 150 (0, 0) |

On DVDs 1 s gives the same 476, and 5 s gives 475 (14 gained, 3 lost).

**Titles caught on DVDs at 3 s:**

| Parts | No episode | Repeats other titles' episodes | An episode, wrongly | Discs | Shows |
|---|---|---|---|---|---|
| any length | 32 | 1 | 3 | 29 | 16 |
| alike | 31 | 1 | 1 | 27 | 15 |

Two of the three wrong catches are episodes whose length two reels of deleted scenes happen to add up to; "alike" avoids
both. The third is a double-length finale, exactly as long as two other episodes. "Alike" gives up one right catch, a
play-all with a double-length episode among its parts.

**Discs taken for TV when nothing but the disc says so** (no database, no TMDb match, no owner), with the season marker
of the disc's name counted:

| DVDs | Discs | Today | Rule in 8.2 only | Also in 8.3's rule 3.1 |
|---|---|---|---|---|
| of episodes, any length | 601 | 504 | 509 | 548 |
| of episodes, alike | 601 | 504 | 509 | 534 |
| of films, any length | 408 | 11 | 12 | 14 |
| of films, alike | 408 | 11 | 12 | 13 |

The two film DVDs that "alike" adds are collections of TV episodes that TheDiscDB files as films. The one more that "any
length" adds is a real film. On Blu-ray the rule adds almost nothing, since the segments already show a play-all there.

**Against the study.** The study caught 16 titles on 14 of 140 DVDs, from 8 of 71 shows, and none of 636 labelled
episodes. This count is over 601 DVDs: 33 right catches on 29 discs of 16 shows, and 3 of 2,486 labelled episodes, which
does not contradict 0 of 636. The study's catches are denser (10% of its discs, 5% here); which 140 discs it took is not
recorded, so the reason is not known.

## Limits

- The data holds no TMDb running times. So a title of two episodes is suggested as one, and the rule that leaves a title
  out by running times never acts. With TMDb's answer the real numbers are somewhat better.
- A disc's place in its set is the number of its file in TheDiscDB, and every earlier disc counts as answered correctly.
- A release that holds a season in two formats is replayed once per format.
- One disc has no scan log and 9 records or logs cannot be read; on 2 no title matched. These are in no count.
- The two commands count slightly different discs (2,634 and 2,622), because `episode-replay` also reads labels such as
  `1 & 2` and a label on any title of a group.
- A film disc is one whose record names a main movie and no episode. Bonus discs with neither are not counted.
