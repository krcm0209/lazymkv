# Phase 4b: guards against filing wrongly without a question

These are the notes of phase 4b (design, section 16.1, PU-1 to PU-3). The plan is
`docs/superpowers/plans/2026-12-27-phase-4b-guards.md` ("the plan"). The design is
`docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the design"), parts 8.3 to 8.5, 8.8, 9.4, 11 and 12. "Ruling"
means a decision with its reason and its cost if it is wrong. The rulings made while the phase was built are named 4B-R1
to 4B-R55.

The owner approved the plan on 2026-12-27 with all thirteen recommended answers. It was built in these pull requests:

| Pull request | What it brought | Merged as |
|---|---|---|
| [krcm0209/lazymkv#87](https://github.com/krcm0209/lazymkv/pull/87) | the plan and the command that counts | 369d069e, 2026-12-27 |
| [krcm0209/lazymkv#111](https://github.com/krcm0209/lazymkv/pull/111) | PU-1: a film that is far too short is held | 5c1102b1, 2026-12-28 |
| [krcm0209/lazymkv#119](https://github.com/krcm0209/lazymkv/pull/119) | PU-2: a wrongly numbered episode is held | 871a29a1, 2026-12-28 |
| [krcm0209/lazymkv#127](https://github.com/krcm0209/lazymkv/pull/127) | PU-3: every message in plain words | aaaea19d, 2026-12-28 |

The fifth and last brings these notes, after one real disc.

## What changed

- **A film under 75% of TMDb's running time is held** (`film_too_short`), whatever chose its title: TheDiscDB, a label
  or the length. The sheet says "This disc holds 1 h 46 min of a film that runs 2 h 59 min. It may be one of two discs."
  The check runs again when TMDb's answer comes after the plan, and when the owner names the film in the review.
- **An episode whose name belongs to another episode is held** (`episode_misnumbered`). The sheet proposes the number
  that fits the name, and `approve` alone is refused, so the wrong number is never filed by one key.
- **An episode more than 50% off TMDb's length is held** (`episode_length_off`). Its number stands, and `approve` files
  it. A smaller difference stays a mark, as the owner ruled on F7 of phase 4.
- **TheDiscDB's name for a film is no cut's name** when it differs from the film's title only in punctuation.
- **Every message begins with the film's or the show's name** and says in plain words what happened and which command
  answers it. The fields of the JSON are as before; only `message` changed.
- **A disc of the wrong region is recognised** when a scan fails with MakeMKV's message 3032.
- **`lazymkvctl test-message`** sends a test message to every channel and says what became of it.

What did not change: a film or an episode the owner answered before is not checked again. Joining the halves of a film
is not planned.

## The counts

`lazymkv-dev guards films` and `lazymkv-dev guards episodes` print them, over TheDiscDB's data repository at commit
b54d1922. The plan's section "The counts" has the tables and what was read by hand. In short:

| Rule | Discs filed today without a question | Held by the rule | Needlessly |
|---|---|---|---|
| A film under 75% | 2,589 | 41, all 32 known halves among them | 1 or 2 (under 0.1%) |
| A name of another episode | 2,523 | 96 | none seen |
| A length more than 50% off | 2,523 | 63 | 15 to 17 (under 0.9% of the 1,977 right discs) |

The goal was under 2% for each rule. No one watched the discs: the episode counts rest on TheDiscDB's names, TMDb's
names and the lengths.

## Rulings

The plan's own choices stand in the plan. These were made while it was built. The owner read the changed texts of PU-3
before pull request #127 was pushed and merged; the other rulings are not ruled on one by one. Numbers that are missing
were about how the work was done, or were replaced by a later one.

### The length of a film (PU-1)

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| 4B-R5 | A remembered film is not checked again only while the job's answers name neither titles nor a film. | One more hold on a rare disc. |
| 4B-R6, R15 | On a sheet built for another film or show than the job's own, the sentences about lengths and numbers are left out: they are the first one's. | One filter goes. |
| 4B-R7 | A sentence on the sheet must be true. So the length is not said on a filed job's sheet, nor "Approving files it as it stands." beside a taken place. | One condition each goes. |
| 4B-R8, R9 | An approval that names another film than the plan's does not approve the first film's length, also while an earlier approval waits, and also when a filed job is filed again. Nothing is filed against a length the owner never saw. | One more hold. |
| 4B-R10 | When a title long enough to be the film is on the disc but not filed as it, the sheet says that in place of "one of two discs". The guided review names `review JOB --all` once, for a disc that holds another film. | One condition and one line go. |
| 4B-R11 | A sheet that advises to discard the job and remember the film also offers to do it. A menu's loop is not "long enough". | A sentence differs on a rare disc. |

### The number and the length of an episode (PU-2)

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| 4B-R13 | The fitting numbers are proposed in ascending order, and not at all when one of them would be given twice. | One line stays open. |
| 4B-R14 | An approval that names another show does not approve a number or a length of the first one. `episode_unlisted` keeps its rule. | One more hold. |
| 4B-R18 | A bare `approve` is refused also when the sheet cannot be built. | One condition goes. |
| 4B-R19, R25, R27 | A number that another disc of the season holds is still proposed, and the title's line says so. Numbers that are no run are not proposed, since no answer word writes them. | One more sentence on the sheet. |
| 4B-R20 | When no season is named, the sheet opens on the season of the first misnumbered title. | The season comes from another place. |
| 4B-R21 | A misnumbered title gives no point about a taken place: that place belongs to the wrong number. | One filter goes. |
| 4B-R28 | The fitting numbers and TMDb's lengths stay out of the problem report, since they are TMDb's data. | Two rows are missing there. |
| 4B-R29 | A title list that lazymkv remembered by its own rules is not checked again, as every remembered list. | A wrong number is filed once more, as before PU-2. |

### The words (PU-3)

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| 4B-R32 | The message about a short film says the sheet's own sentence. | One file less is read. |
| 4B-R33, R41, R44, R49 | A drive is written "drive D". It is "the disc that was in drive D" once the disc is out, by the job's state. | Two words. |
| 4B-R36, R37 | `filed` begins with the title it is filed under. The JSON's `title` stays the plan's title while the film is in doubt. | One word; a heading. |
| 4B-R38, R43 | A failure of a job that is filed already does not say "this disc is not filed". | A clause is missing. |
| 4B-R39 | A hold with several reasons names them in the plan's order, not the new one first. | One look at the sheet. |
| 4B-R40 | The share's text also covers a failed write. | Four words. |
| 4B-R42 | The wrong region's text ends with "Then put the disc in again." | One sentence. |
| 4B-R45 | A job that may go on but whose disc is out says "I can go on. Put the disc in again." | One sentence. |
| 4B-R46, R51 | A hold for want of a library folder says so. Since krcm0209/lazymkv#131 the review files such a job once the folder is set, and the text names the review. | One sentence. |
| 4B-R47, R50 | A missing or refused TMDb token has its own words, since waiting never solves it. | One sentence. |
| 4B-R48 | A film with more than one file gives the count and the folder. | One sentence. |
| 4B-R52 | `test-message` leaves out a channel that is switched off, and says how to switch it on. | One line. |
| 4B-R54 | A disc with an unread title keeps the general text, so the advice to clean the disc stands there twice. | A long message. |
| 4B-R55 | A failed job whose disc does not come out says "Take it out by hand." | Words. |

## The real disc

Task 14 ran on 2026-12-29 on the mini PC, on the build of aaaea19d, with the first 4K disc of a film that is spread over
two discs. No committed file gives that disc a slug, so it is named by its kind.

**The test message.** `lazymkvctl test-message` said that Home Assistant took it and that no second webhook is set up.
Home Assistant then showed it. The owner has no push to the phone at present, so every message of this section was read
in Home Assistant and not on a phone.

**What the disc did.**

| Step | What happened |
|---|---|
| Recognised | No. TheDiscDB has another pressing of the same disc. The disc's own name ends in marks for the edition and the part, so no TMDb result was close enough to it (H1). |
| Ripped | Twice, without a read error. A fault of lazymkv's own check refused a good file both times (H2). |
| Held, first time | `identity_unknown` and `verify_failed`. The message named the disc by its own name and said "I could not tell which film or show this is. The ripped file failed its checks twice." |
| The owner names the film | It was the first of the films the review offered. The sheet was then asked for again and said how much of the film the disc holds, before "File it now?". |
| Held, second time | `film_too_short` and `verify_failed`, two seconds after the owner's yes. Nothing was filed. The message began with the film's name and said the sheet's own sentence. |

So Task 14 passes: the job was held with the new reason, the messages read as the plan's table says, and the two lengths
are right. The order of the reasons in the second message is the plan's (4B-R39).

**What it does not show.** The film was named by the owner. That a half film which lazymkv recognises by itself is held
rests on the tests and on the counts. PU-2 met no real disc.

**What it found.** Neither is a fault of phase 4b.

- **H1. A disc's name with marks for the edition and the part matches no film.** The first of TMDb's results was the
  right film, but the marks stay in the name that is compared with it. In TheDiscDB's data all six discs of that set are
  named this way. T45-E15 of phase 4 and PU-14 are about the same kind of fault, with other marks. It is not
  fixed here.
- **H2. A good rip failed its check.** MakeMKV counts 6 channels in the DTS core of a 6.1 track, and mkvmerge counts 7 and
  calls it `DTS-ES`. Fixed by [krcm0209/lazymkv#138](https://github.com/krcm0209/lazymkv/pull/138), merged as f2f27915.
  The fix has not met a real disc yet.

## Known limits

- The wrong region is proved with a made-up output only: no recorded disc has printed message 3032.
- An earlier file under a wrong number is not found or moved.
- Two files of one episode whose names differ do not collide by their place.
- `film_too_short` counts only the titles that are filed. Versions that the user's answers leave out are not counted.
