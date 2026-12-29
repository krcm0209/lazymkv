# Phase 4b: Guards Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-27 ("Approve all 13"): the plan with every recommended answer, so Task 8b (a
length more than 50% off holds the disc, which changes the ruling on F7) is part of it, and it is built by subagents, one
pull request at a time. Pushes of new branches, pull requests, merges and the mini PC are still asked for by name.

**Goal:** A film that is far too short and an episode with another episode's name are held in place of being filed
without a question, and every notification is in plain words with the film's or show's name first.

**Architecture:** Both rules are pure functions in `core` that `decision::decide` calls beside `episode_unlisted`, the
one point every job passes before filing, so they also see a TMDb answer that came late and a film the owner named.
Each adds one review reason and one optional field of `FileDecision`; the review sheet says what is wrong from that
field. The developer command `lazymkv-dev guards` counts the same functions over TheDiscDB's public data. The
notification texts change in the engine's notify layer only: `record.message`, the log lines and the JSON's fields stay.

**Tech Stack:** Rust (the workspace toolchain), the fake-tools engine harness, TheDiscDB's public data repository, TMDb.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: PU-1 to PU-3 in section 16.1, D25, and the sections
they change (8.1, 8.3 rule 4, 8.4, 8.5, 8.8, 9.4, 10.2, 11, 12). Also ruling T34-R7 (`docs/phase3/unsure-discs.md`),
Z4-5 and Z4-6 (`docs/superpowers/specs/2026-12-15-phase-4-design.md`) and finding F7 (`docs/phase4/acceptance.md`).

## Global Constraints

- **No rule is built before the owner has approved this plan, and PU-2's rule not before its count is in the section
  "The counts" below.** Pushing, opening a pull request, downloads and anything on the mini PC are asked for by name.
- Tests first: each test is seen to fail for the stated cause before the code is written.
- The Mac's command prefix, written `CARGO` below and always typed in full:
  `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The same flags on every call; others compile everything
  again. No `cargo fmt`, no clippy (neither is on the Mac).
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools`
  only the test files it names, by name. Never `--workspace`, no release build, no target folder shared with another
  worktree, and none below 15 GB of free disk. The whole suite runs on CI, on the pull request, on three systems. A
  reviewer builds nothing. The target folder is deleted when a pull request is merged.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line in a commit
  or a pull request's text. After each, `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity
  and no agent line. The controller makes every commit; an implementer never commits.
- The repository is public. No private film list, path, name or subtitle text goes into it. The fixtures use the
  stand-in names already in the tests, or TheDiscDB's public Firefly record. Before each commit
  `scripts/phase0/check-names.sh` exits 0, run with the main checkout's `scripts/phase0/box.env` exported.
- Nothing is taken from Engram, its source or a note about its source.
- `crates/tools/src/menu_run` and `crates/tools/src/menu_agent` belong to another session and are not touched.
- `PROTOCOL_VERSION` stays 1 and the review document's format stays v3: every new field is optional and left out when
  empty, so a record written before this phase reads and writes byte for byte as before.
- `lazymkvctl` and the engine ship in one zip. An older `lazymkvctl` cannot read a new review reason (exit 4); that is
  accepted, as it was for `episode_unlisted`.

## Review Focus

1. **A job filed before this phase and changed afterwards** (`lazymkvctl review` on a filed half-film): it is held once
   with the new sentence, and `approve` then files it. Task 5.
2. **TMDb's answer arrives after the plan:** the film was planned with no running time; it must still be held at the
   decision, not filed. Task 5.
3. **An episode name that is only signs, or in another script** (`"???"`, `"一"`): signs alone count as no name and raise
   nothing; letters of any script are compared. Task 6.
4. **A fitting number that another title of the disc already has:** no number is proposed, so pressing Enter through the
   sheet never gives two titles one episode. Task 8.
5. **A disc with no title and a name like `LOGICAL_VOLUME_ID`:** the message starts "The disc in drive D", never with a
   made-up name. Task 10.

## Pull requests

| Pull request | Tasks | What it holds |
|---|---|---|
| 1 (this branch) | 1 | the count command, this plan, the counts |
| 2 | 2 to 5 | PU-1 and the punctuation fix |
| 3 | 6 to 9, with 8b | PU-2 |
| 4 | 10 to 13 | PU-3 |
| 5 | 14 | one real disc held with the new words, and the notes of the phase |

2, 3 and 4 each start from `main` after the one before it is merged: all three touch `review_doc.rs` or the reasons.

**Beside other work** (as of 2026-12-27):

- "Menu runtime step 3" changes the engine's `owner.rs`, `steps.rs`, `testkit.rs` and `selftest.rs`. Tasks 5, 10 and 12
  touch `owner.rs`, so pull requests 2 and 4 start after that one is merged. Nothing here touches the other three.
- "Three small fixes" (krcm0209/lazymkv#90) changes `crates/core/src/decision.rs`, `naming.rs` and the engine's
  `owner.rs`, which Tasks 3, 5, 7, 8b, 10 and 12 also touch: pull request 2 starts after that one is merged too.
- PU-6 and PU-14 change `crates/core/src/lookup/`. This plan adds nothing there; it only calls `fold_name`. If that
  function changes, both counts are printed again.
- PU-15 and PU-16 build their rules in `crates/core/src/plan/` after pull request 3. Their count reads the same data;
  the two share `records_below` and `read_disc` of `crates/dev/src/cmd/episode_order.rs`.
- PU-7 (library folders) is planned after this phase and adds the reason `folder_found`; PU-8 plans a waiting reason
  `answers`. Each adds its row to Task 10's tables; the test there that walks every reason fails until it does.

## The counts

Printed by `lazymkv-dev guards films` and `lazymkv-dev guards episodes` (Task 1), over TheDiscDB's data repository at
commit `b54d1922080fb1947912500db126cf95dcdfaa45`.

### Films (PU-1), counted 2026-12-27

2,864 film discs were read, and 5 left out (3 unreadable, 2 with no title that matches). For 2,650 TheDiscDB names the
main movie. 2,589 would be filed today without a question. 32 are known halves: two discs of one release, neither of
which holds the film alone and which hold it together.

| Floor | Held, of those filed today | Known halves among them | Others |
|---|---|---|---|
| 50% | 9 | 6 | 3 |
| 60% | 21 | 17 | 4 |
| 65% | 26 | 21 | 5 |
| 70% | 34 | 28 | 6 |
| **75%** | **41** | **32 (all)** | **9** |
| 80% | 41 | 32 | 9 |
| 85% | 43 | 32 | 11 |
| 90% | 51 | 32 | 19 |
| 95% | 67 | 32 | 35 |

At 75% the rule asks about 41 of 2,589 discs (1.6%). The 9 that are no known halves were read by hand:

- **Right to hold, 7.** Two bonus discs and a disc of extras would each be filed as the film ("Ben-Hur" 2026 disc 3, a
  title of 2 minutes; "The Two Towers" disc 5; "The Woman King" disc 2, 9 minutes). "Snake Eyes" would be filed as
  "Face/Off", and "The Count of Monte Cristo" as a cut of "Zorro", both from double features. "Xenosaga Episode I" (three
  chapters) and a concert in two titles would be filed as cuts of themselves.
- **Needless, 1.** "Brazil", Criterion disc 3: the short "Love Conquers All" version, rightly named.
- **Not known, 1.** "Death on the Nile" (1978), Kino Lorber: 1 h 41 min on the disc, 2 h 20 min at TMDb. The records do
  not say which is wrong.

So one or two of 2,589 are held needlessly, under 0.1%. No floor below 75% has all the halves; the longest half is 72%
of its film. 80% gives the same discs as 75%.

The other 151 discs under 75% are held today already; TheDiscDB names no main movie on any of them.

The study of 2026-12-27 counted 47 held discs of 3,682, with 34 halves. Its programs and its data are not kept, and this
commit of the data holds 2,869 film discs in all, so the two cannot be compared disc by disc. They agree in what matters:
every known half is held, and about two discs needlessly.

**The punctuation fault** (Task 2): TheDiscDB's name for the main movie is taken for a cut's name 572 times, and 63 of
those are the film's own title in other punctuation, on 63 discs ("Spider-Man Across the Spider-Verse" among them).

### Episodes (PU-2)

Counted 2026-12-27, with TMDb's episode lists fetched the same day by the owner with their own token. 2,772 TV discs were
read, and 7 left out (1 with no scan log, 6 unreadable). TheDiscDB numbers the episodes of 2,676. For 65 of those a season
or the whole show is not at TMDb, or TMDb gave no answer. 2,523 would be filed today without a question. On 1,977 of them
every name is the listed episode's own; these are the "right discs" below.

| Rule | Held, of those filed today | Right discs among them | Share of all right discs | Not right, and missed by the name rule |
|---|---|---|---|---|
| **Name of another episode** | **96** | **0** | **0.0%** | |
| Length off by more than 15% | 227 | 85 | 4.3% | 115 |
| Length off by more than 25% | 114 | 20 | 1.0% | 68 |
| Length off by more than 33% | 92 | 12 | 0.6% | 60 |
| **Length off by more than 50%** | **63** | **6** | **0.3%** | **47** |
| Length off by more than 75% | 44 | 3 | 0.2% | 36 |
| Length off by more than 100% | 21 | 0 | 0.0% | 19 |
| Length of exactly one other episode | 33 | 14 | 0.7% | 13 |

The 15% row first read 229 and 117: since the rule moved to whole numbers (Task 8b), four titles exactly on the band
count as within it.

Measured beside the disc's other titles, a length rule finds less for the same needless holds (at 50%: 36 in place of 47,
6 right discs both times).

**The name rule passes the stop rule.** Its 0 is true by the way a right disc is defined, so it proves nothing alone: a
disc whose number is right and whose name is wrong would be held needlessly and not show in the table. All 96 discs (27
shows) were therefore read by hand, by name, number and length, and none looks like that:

- Most are a season shifted by one, because TheDiscDB counts a double episode as two and TMDb as one
  (Star Trek: Deep Space Nine, Star Trek: Voyager, Knight Rider, Miami Vice, Monk), or a season in the disc's own order
  (Firefly, Farscape, Seinfeld, Cowboy Bebop).
- Where the length can tell the two episodes apart (15 titles over all mapped discs), it fits the name's episode on 14.
  The other one, Sons of Anarchy season 4, has two different titles numbered 4, so there the number is wrong too.

No one watched the discs: this rests on TheDiscDB's names, TMDb's names and the lengths.

**The length rule at 50% passes it too.** The 47 discs that only it holds, read by hand:

- **Filed wrongly today, 36.** 16 discs of one Doctor Who box, whose extras of up to 24 minutes are numbered as episodes;
  four ReZERO discs that hold two episodes in each title under one number; The Good Place, 30 Rock, Avatar: The Last
  Airbender, The West Wing, Shogun and others with two or more episodes under one number; three play-all titles of The
  Jetsons; a deleted scene of Gotham and a feature of Seinfeld numbered as the episode.
- **Right, so held needlessly, 9.** Extended episodes (Battlestar Galactica, "Unfinished Business", twice) and shows whose
  length at TMDb is not the disc's (The War, The Six Million Dollar Man, Wyrd Sisters, SpongeBob SquarePants, one Doctor
  Who disc).
- **Not clear, 2.** Friends season 5 disc 11 (one double episode in two files) and "The Daleks in Color".

With the 6 right discs of the table that makes 15 to 17 needless holds, under 0.9% of the right discs. At 33% it holds 13
discs more, several of them extended cuts or the halves of a double episode, which are right, so 50% is the better place.

What one test already shows by running
(`the_pinned_firefly_disc_would_be_filed_under_the_wrong_numbers_without_the_two_checks`): without the rules of Tasks 7
and 8b, the Firefly DVD of the spec's example is filed with no question and with all three numbers wrong. "Serenity" gets 1
in place of 11, "The Train Job" 2 in place of 1, "Bushwhacked" 3 in place of 2.

---

### Task 1: The count command and the counts (pull request 1)

**Files:**
- Created: `crates/dev/src/cmd/guards.rs`, `crates/dev/src/cmd/guards/{films,episodes,fetch}.rs`,
  `crates/dev/tests/guards.rs`
- Modify: this file, the section "The counts"

**Interfaces:**
- Produces: `lazymkv-dev guards films <dir> [--list]`, `guards episodes <dir> --answers DIR [--list]`,
  `guards fetch <dir> --answers DIR` (the token from `TMDB_TOKEN`; it can be stopped and started again).

- [x] **Step 1: The command, tests first.** 24 tests in `crates/dev/tests/guards.rs`; the crate's suite passes.
- [x] **Step 2: Fetch the film half (after the owner's yes).** Widen the sparse checkout of `~/lazymkv-thediscdb-data`,
  at the same commit, to `data/movie`'s `disc*.json`, `disc*.txt`, `metadata.json`, `release.json`, `tmdb.json` and
  `data/series`'s `metadata.json`, `release.json`, `tmdb.json`: about 800 MB, no pictures. Only files are added: the
  commit stays, and the series' `disc*.json` and `disc*.txt` stay where they are, since another count reads them.
- [x] **Step 3: Count the films.** Run `guards films <dir> --list`. Read by hand every disc held at 75% that is not a
  known half, and sort it: right to hold, or needless. Compare with the study (47 of 3,682 held, 34 halves, about 2
  needless); a difference is explained, not smoothed over.
- [x] **Step 4: Fetch the episode lists (after the owner's yes).** The owner runs one command and types their own TMDb
  token at its hidden prompt. The answers stay outside the repository.
- [x] **Step 5: Count the episodes.** Run `guards episodes <dir> --answers DIR --list`.
- [x] **Step 6: Write the counts into "The counts"**: films held at each floor, halves among them, needless ones; right
  TV discs held by the name rule and by each length rule, as a count and a percentage. Commit.

**Stop rule:** if the name rule holds 2% or more of the right TV discs, tasks 6 to 9 go back to the owner before they
are built. A length rule is added to them only if its own count is under 2% **and** it holds wrong discs that the name
rule misses. Otherwise a length stays a mark, as ruled in F7.

**Outcome:** the name rule passes, so tasks 6 to 9 stand. The length rule at 50% passes as well and is Task 8b; since it
changes the ruling on F7, it needed the owner's yes to open choice 3, given on 2026-12-27.

---

### Task 2: One comparison of names, and a title that differs only in punctuation names no cut (pull request 2)

**Files:**
- Create: `crates/core/src/plan/guards.rs`
- Modify: `crates/core/src/plan/mod.rs` (the module), `crates/core/src/plan/movie.rs:485` (`item_edition`),
  `crates/dev/src/cmd/guards.rs` (its `letters` goes)
- Test: the test modules of `guards.rs` and `movie.rs`

**Interfaces:**
- Produces: `pub fn letters_and_digits(text: &str) -> String` in `plan::guards`: `fold_name` with its spaces removed.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn letters_and_digits_leave_out_spaces_and_punctuation() {
    assert_eq!(letters_and_digits("Spider-Man"), letters_and_digits("Spider Man"));
    assert_eq!(letters_and_digits("WALL\u{b7}E"), "walle");
    assert_eq!(letters_and_digits("???"), "");
}

#[test]
fn an_item_title_that_differs_from_the_films_in_punctuation_only_names_no_edition() {
    assert_eq!(item_edition("Spider Man", Some("Spider-Man")), None);
    assert_eq!(item_edition("Film: Part One", Some("Film - Part One")), None);
    assert_eq!(item_edition("Film (Director's Cut)", Some("Film")), Some("Director's Cut".to_string()));
}
```

- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline -- letters_and_digits punctuation_only`.
  Expected: the first does not compile; with the function added, the second fails with `Some("Spider Man")`.
- [ ] **Step 3: Implement.** `item_edition` returns None when the two names' `letters_and_digits` are equal and not
  empty, before the search for the media title. Point `lazymkv-dev guards` at the core function.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS, except
  `the_films_own_title_with_other_punctuation_is_taken_for_a_cuts_name_today`, which pins today's fault: change it to
  expect 0 such cuts and give it the name `..._is_no_cuts_name`.
- [ ] **Step 5: Commit** `fix: a film's own title in other punctuation is not a cut's name`

---

### Task 3: The film rule and its review reason (pull request 2)

**Files:**
- Modify: `crates/core/src/plan/guards.rs`, `crates/core/src/review.rs` (the enum after `TitleAmbiguous`,
  `ALL` now 18, `as_str`), `crates/core/src/decision.rs` (`FileDecision`, `decide`), the places a `FileDecision` is
  written out in full (`review_doc.rs:2642`, `review_tv.rs:2293`, `job/tests.rs:1069`,
  `crates/dev/src/cmd/sheet.rs:516`), `crates/core/src/review_doc.rs` (`sentence`, `kind_of`: the titles point),
  `crates/dev/src/cmd/guards/films.rs` (`too_short` calls the core rule)
- Test: the test modules of `guards.rs`, `decision.rs`, `review.rs`

**Interfaces:**
- Produces, in `plan::guards`:

```rust
/// PU-1: a film every planned title of which runs under this share of TMDb's running time is held.
pub const FILM_SHARE_FLOOR_PERCENT: u32 = 75;

/// What holds a film for `film_too_short`: its longest title and TMDb's running time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ShortFilm { pub seconds: u32, pub runtime_min: u32 }

/// None when the longest is at or over `floor` percent, when a title has no length, when there is no title, or when
/// TMDb gives no running time (0 counts as none).
pub fn short_film(planned: &[Option<u32>], runtime_min: Option<u32>, floor: u32) -> Option<ShortFilm>
```

- Produces: `ReviewReason::FilmTooShort` (`film_too_short`); `FileDecision.short: Option<ShortFilm>`, with the serde
  attributes of `unlisted`.

- [ ] **Step 1: Write the failing tests of the pure rule**

```rust
#[test]
fn a_film_is_short_only_under_the_floor() {
    let half = ShortFilm { seconds: 6360, runtime_min: 179 };
    assert_eq!(short_film(&[Some(6360)], Some(179), 75), Some(half));
    assert_eq!(short_film(&[Some(5400)], Some(120), 75), None, "exactly 75% is not under it");
    assert_eq!(short_film(&[Some(5399)], Some(120), 75), Some(ShortFilm { seconds: 5399, runtime_min: 120 }));
    assert_eq!(short_film(&[Some(2000), Some(7100)], Some(120), 75), None, "one title is long enough");
}

#[test]
fn nothing_is_short_without_both_lengths() {
    assert_eq!(short_film(&[Some(60)], None, 75), None);
    assert_eq!(short_film(&[Some(60)], Some(0), 75), None);
    assert_eq!(short_film(&[Some(60), None], Some(120), 75), None);
    assert_eq!(short_film(&[], Some(120), 75), None);
}
```

- [ ] **Step 2: Write the failing tests of the decision**, beside those of `episode_unlisted`, with the film fixtures of
  that module. Each asserts `reviews`, `short` and `disposition`:
  - `a_film_far_under_tmdbs_running_time_is_held`: rule 1's plan, 6360 s against 179 min: `[FilmTooShort]`,
    `NeedsReview`, title confidence still 0.98, the path unchanged.
  - `a_short_film_beside_a_long_enough_one_raises_nothing`.
  - `the_owners_title_answers_do_not_clear_a_short_film`: with `overrides.titles` set, the reason is still raised.
  - `a_remembered_film_is_not_held_for_its_length`: `planned.remembered` true: nothing.
  - `a_record_without_a_running_time_raises_nothing`, `an_episode_is_never_a_short_film`.
  - `a_decision_without_a_short_film_writes_no_key`: the JSON holds no `"short"`.
- [ ] **Step 3: Run them.** `CARGO test -p lazymkv-core --locked --offline -- short`. Expected: does not compile, then
  the decision's tests fail with empty `reviews`.
- [ ] **Step 4: Implement.** `decide` calls `short_film` over the lengths of the plan's wanted titles whose
  `filed_role` is a feature, with the movie record's runtime. The static sentence for `sentence(FilmTooShort)` is
  `"this disc holds far less than the whole film. It may be one of two discs."`. Rule 4 of 8.3 stays as it is, so a film
  that rule 3 chose and that is under 75% has both reasons.
- [ ] **Step 5: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. The tests that list every reason
  (`review.rs:305`, `:351`, `:368`) gain the new row. Expected: PASS.
- [ ] **Step 6: Commit** `feat: a film far under TMDb's running time is held`

---

### Task 4: The sheet says how short it is (pull request 2)

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`build`, `point_sentence`), `crates/core/src/review_cuts.rs`,
  `crates/ctl/src/review_cmd/episodes.rs:119` (`another_film`) and the identity step that calls it
- Test: the test modules of `review_doc.rs` and `review_cuts.rs`; `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Consumes: `ShortFilm`, `short_film`, `FileDecision.short`.
- Produces: `pub fn hours_and_minutes(minutes: u32) -> String` and `pub fn short_film_line(short: &ShortFilm) -> String`
  in `review_cuts`. Task 10 uses both.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_length_reads_in_hours_and_minutes() {
    assert_eq!(hours_and_minutes(106), "1 h 46 min");
    assert_eq!(hours_and_minutes(120), "2 h");
    assert_eq!(hours_and_minutes(46), "46 min");
}

#[test]
fn the_short_films_line_is_the_specs() {
    assert_eq!(
        short_film_line(&ShortFilm { seconds: 6360, runtime_min: 179 }),
        "This disc holds 1 h 46 min of a film that runs 2 h 59 min. It may be one of two discs."
    );
}
```

  And on the document: `a_film_held_as_too_short_says_so_on_the_titles_point` (the titles point's sentence is
  `Titles: ` plus the line plus ` Approving files it as it stands.`, and the static sentence is not said beside it);
  `the_sheet_of_a_film_the_owner_names_says_when_the_disc_is_too_short_for_it` (`with.identity` set, that film's record
  given: the **identity** point ends with the line); `..._says_nothing_when_it_fits`.
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline -- short`. Expected: FAIL.
- [ ] **Step 3: Implement.** Seconds are rounded to the nearest minute. On the sheet of the job's own film the line comes
  from the decisions' `short`; on the sheet of another film it is computed with `short_film` over the ripped wanted
  titles and `review_cuts::film_runtime`, and goes into the empty third argument of the identity point's
  `point_sentence`. A hold after a whole-disc copy says nothing: no title is ripped yet, and the decision holds it after
  the extraction.
- [ ] **Step 4: Write the failing test of `lazymkvctl`** in `ctl_engine.rs`: the guided review of a held film, given
  another film's TMDb number, asks the engine for the sheet again and prints the line before its next question, on a
  sheet that asks no titles. Expected: FAIL, since `another_film` asks again only when titles are asked.
- [ ] **Step 5: Implement.** `another_film` no longer looks at whether titles are asked; the identity step prints the new
  sheet's identity sentence when it holds the line.
- [ ] **Step 6: Run** `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline` and `CARGO test -p
  fake-tools --test ctl_engine --locked --offline`. Expected: PASS.
- [ ] **Step 7: Commit** `feat: the review sheet says how much of the film a short disc holds`

---

### Task 5: The engine holds it in every order of events, and the documents (pull request 2)

**Files:**
- Modify: `crates/engine/src/owner.rs` (`take_approval`, `approval`), the spec (8.3 rule 4, 8.4, 8.8's table, 11),
  `docs/phase3/unsure-discs.md:402` (T34-R7)
- Test: `crates/fake-tools/tests/engine_file_phase.rs`, `engine_ipc.rs`

- [ ] **Step 1: Write the failing engine tests**
  - `a_half_of_a_film_is_held_and_approve_files_it`: one hold with `[FilmTooShort]`, nothing in the library folder;
    `approve` files it.
  - `a_running_time_that_comes_late_holds_the_film`: TMDb answers 503 until the job is in `AwaitingLookup`, then a record
    with 179 min: the job is held, not filed (Review Focus 2).
  - `a_film_named_in_review_that_is_too_long_for_the_disc_is_held_once_more`: a job held for `identity_unknown` is given
    a film of 179 min: held with `[FilmTooShort]`; a plain `approve` then files it.
  - `a_second_film_that_is_too_long_is_held_too`: a job held as too short for one film is given another film, also too
    long: held again, though the first hold's reasons were approved.
  - `a_filed_half_film_changed_afterwards_is_held_once` (Review Focus 1).
- [ ] **Step 2: Run them.** `CARGO test -p fake-tools --test engine_file_phase --test engine_ipc --locked
  --offline -- --test-threads=2`. Expected: the fourth fails (the job files); the others show whether Task 3's place in
  `decide` is enough, and pass if it is.
- [ ] **Step 3: Implement.** When an approval's answers name another film than the plan's, `FilmTooShort` is taken out of
  the reasons it approves. Look at the harness's other fixtures whose TMDb running time is 119 minutes: a stand-in film
  that is now held gets a fitting `runtime` in its own fixture, never an exemption in the rule.
- [ ] **Step 4: Change the documents.** The "Planned" sentence of 8.3 rule 4 becomes the rule; 8.8's table gets the row
  `film_too_short` | 8.3; T34-R7 gets one sentence: since phase 4b, the length of a film the owner names is checked.
- [ ] **Step 5: Run** the two test files again, and leave every other file of `fake-tools` to CI. Expected: PASS.
  **Commit** `feat: the length check runs on a late answer and on a film named in review`

---

### Task 6: The name rule in core (pull request 3)

**Precondition:** met. The count of Task 1 is in "The counts" and the name rule is under 2%.

**Files:**
- Modify: `crates/core/src/plan/guards.rs`; `crates/dev/src/cmd/guards/episodes.rs` (its `name_verdict` and `Listed` go)
- Test: the test module of `guards.rs`

**Interfaces:**
- Produces, in `plan::guards`, moved from the count command, so that the rule is the thing that was counted:

```rust
/// Whose name TheDiscDB gives a title, among TMDb's episodes of its season.
pub enum NameVerdict { Own, Another(Vec<u32>), Nobody, Unknown }

pub fn name_verdict(name: Option<&str>, numbers: &[u32], listed: &[TmdbEpisode]) -> NameVerdict
```

- [ ] **Step 1: Move the three name tests** of `crates/dev/tests/guards.rs` to core with the function's new argument, and
  add the failing one of Review Focus 3:

```rust
#[test]
fn a_name_of_signs_alone_is_no_name_and_letters_of_any_script_are_compared() {
    let listed = season(&[(1, "一"), (2, "二"), (3, "???")]);
    assert_eq!(name_verdict(Some("!!!"), &[1], &listed), NameVerdict::Unknown);
    assert_eq!(name_verdict(Some("二"), &[1], &listed), NameVerdict::Another(vec![2]));
    assert_eq!(name_verdict(Some("一"), &[1], &listed), NameVerdict::Own);
}
```

- [ ] **Step 2: Run.** `CARGO test -p lazymkv-core --locked --offline -- name`. Expected: does not compile.
- [ ] **Step 3: Move the function.** Its rule does not change: names are compared by `letters_and_digits`; a title of two
  episodes is read name by name at the slash; a name that two other episodes share names neither.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`, then `guards episodes` once more.
  Expected: PASS, and the counts are those written above. **Commit** `refactor: the episode-name check moves to core`

---

### Task 7: A wrongly numbered episode is held (pull request 3)

**Files:**
- Modify: `crates/core/src/review.rs` (`EpisodeMisnumbered` after `EpisodeUnlisted`, `ALL` now 19),
  `crates/core/src/decision.rs`, `crates/core/src/review_doc.rs` (`sentence`, `kind_of`), the four places of Task 3
- Test: the test modules of `decision.rs`, `review.rs`

**Interfaces:**
- Consumes: `name_verdict`.
- Produces: `ReviewReason::EpisodeMisnumbered` (`episode_misnumbered`); `FileDecision.misnumbered`, with the serde
  attributes of `unlisted`:

```rust
/// A mapped episode whose name TMDb gives to other episodes of the season (PU-2).
pub struct MisnumberedEpisode {
    pub season: u32,
    /// The numbers TheDiscDB gives, ascending.
    pub episodes: Vec<u32>,
    /// TheDiscDB's name.
    pub name: String,
    /// The numbers TMDb gives that name, one for each name of the title.
    pub fitting: Vec<u32>,
}
```

- [ ] **Step 1: Write the failing tests**, beside those of `episode_unlisted`. The `season` helper there gets the names.
  - `an_episode_with_another_episodes_name_is_held`: season 1 lists 1 "The Train Job", 2 "Bushwhacked", 11 "Serenity";
    the title is episode 1, "Serenity": `[EpisodeMisnumbered]`, `NeedsReview`,
    `misnumbered == Some(MisnumberedEpisode { season: 1, episodes: vec![1], name: "Serenity".into(), fitting: vec![11] })`,
    title confidence still 0.98.
  - `an_episode_with_its_own_name_a_new_name_or_none_raises_nothing`: three titles, no reason.
  - `the_owners_title_answers_and_a_remembered_title_are_not_checked`; `a_suggested_title_is_not_checked`.
  - `a_season_that_is_not_in_hand_raises_nothing`.
  - `a_number_tmdb_does_not_list_with_another_episodes_name_has_both_reasons`.
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline -- episode`. Expected: does not compile, then
  empty `reviews`.
- [ ] **Step 3: Implement** `fn episode_misnumbered(planned, role, record, titles_reviewed) -> Option<MisnumberedEpisode>`
  with the same exemptions as `episode_unlisted`; the shared conditions go into one helper that gives the mapped season
  and its answer. The static sentence (`EPISODE_MISNUMBERED` in `crates/core/src/review_doc.rs`) is: `"TheDiscDB's
  number for an episode does not fit its name: TMDb gives that name to another episode of the season. Filed as it
  stands, a media server would show the wrong episode."` It replaces a first wording that was not true for a number
  TMDb does not list.
- [ ] **Step 4: Run** the crate's tests. Expected: PASS. **Commit** `feat: an episode with another episode's name is held`

---

### Task 8: The sheet proposes the fitting numbers (pull request 3)

**Files:**
- Modify: `crates/core/src/review_tv.rs` (`show_block`), `crates/core/src/review_doc.rs` (`build`: the titles point's
  lines)
- Test: the test module of `review_tv.rs`; `crates/fake-tools/tests/engine_tv_sheet.rs`

**Interfaces:**
- Consumes: `FileDecision.misnumbered`.
- Produces: no new type. A held title's line is open: `EpisodeLine { suggested: true, episodes: fitting, .. }`, so it
  stands as nothing, the guided review gives its number on Enter, and `approve JOB` is refused with today's sentence
  "job ... has titles with no episode number yet" and never files the wrong number.

- [ ] **Step 1: Write the failing tests**
  - `a_misnumbered_title_shows_the_fitting_number_as_a_suggestion`: three titles 1, 2, 3 whose names fit 11, 1, 2: three
    lines with `suggested` and `[11]`, `[1]`, `[2]`, each file named with the suggested number.
  - `a_fitting_number_another_title_stands_on_is_not_proposed` (Review Focus 4): title A is 1 and fits 2, title B stands
    as 2: A's line is open and empty, B's stands.
  - `two_titles_that_fit_one_number_are_both_left_open`.
  - `the_sheet_of_another_show_does_not_use_the_fitting_numbers`: `with.identity` is another show.
  - The point's line: `t00-00801 (season 1): TheDiscDB says episode 1, but names it "Serenity", and TMDb gives that name
    to episode 11.` For two: `episodes 1 and 2 ... to episodes 3 and 4`, in `episode_numbers_text`'s words.
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline -- fitting misnumbered`. Expected: FAIL.
- [ ] **Step 3: Implement** in `show_block`, before the suggestions: the proposals of all misnumbered titles are taken
  together; a number that a standing line or a second proposal holds is proposed for nobody. The proposals count as taken
  for the other titles' suggestions.
- [ ] **Step 4: Write the engine test** `a_wrongly_numbered_disc_is_filed_under_the_right_numbers_with_enter`: held with
  `[EpisodeMisnumbered]`; `approve` refused; the guided review with Enter on each line and `y` files the three episodes
  under 11, 1 and 2, each with TMDb's name.
- [ ] **Step 5: Run** both crates' tests. Expected: PASS. **Commit** `feat: the sheet proposes the number an episode's
  name fits`

---

### Task 8b: An episode's length that is far off holds the disc (pull request 3)

**Files:**
- Modify: `crates/core/src/plan/guards.rs`, `crates/core/src/review.rs` (`EpisodeLengthOff` after `EpisodeMisnumbered`,
  `ALL` now 20), `crates/core/src/decision.rs`, `crates/core/src/review_doc.rs` (`sentence`, `kind_of`, the titles
  point's lines), the four places of Task 3, `crates/dev/src/cmd/guards/episodes.rs` (`held_by_length` calls the rule)
- Test: the test modules of `guards.rs`, `decision.rs`, `review_doc.rs`; `crates/fake-tools/tests/engine_tv_sheet.rs`

**Interfaces:**
- Consumes: the helper of Task 7 that gives a mapped title's season and answer; `hours_and_minutes` (Task 4).
- Produces: `ReviewReason::EpisodeLengthOff` (`episode_length_off`); `FileDecision.off_length: Option<OffLength>`, with
  the serde attributes of `unlisted`; in `plan::guards`:

```rust
/// PU-2: a listed episode whose length is further than this from TMDb's is held.
pub const EPISODE_LENGTH_BAND_PERCENT: u32 = 50;

/// A mapped episode title whose running time is far from its episodes' minutes at TMDb.
pub struct OffLength { pub season: u32, pub episodes: Vec<u32>, pub seconds: u32, pub listed_min: u32 }

/// None when the length is within `band` percent of the sum of the episodes' minutes (exactly on it counts as within),
/// or when the title's length or the minutes of any of its episodes are not known (0 counts as not known).
pub fn off_length(season: u32, episodes: &[u32], seconds: Option<u32>, listed: &[TmdbEpisode], band: u32) -> Option<OffLength>
```

- [ ] **Step 1: Write the failing tests**
  - `a_length_is_off_only_past_the_band`: 47 minutes listed, band 50: 12 min is off with `seconds: 720, listed_min: 47`;
    70 min is not (149%); 71 min is (151%). Two episodes of 47 are measured against 94.
  - `a_length_that_is_not_known_is_never_off`: no seconds; one of two episodes with no minutes; 0 minutes.
  - On the decision: `a_mapped_episode_far_off_its_length_is_held`: `[EpisodeLengthOff]`, `NeedsReview`, the title's
    confidence still 0.98; `an_owners_a_remembered_and_a_suggested_title_are_not_measured`;
    `a_title_with_another_episodes_name_is_held_for_the_name_alone`: the length is compared with a wrong number there, so
    it is not said.
  - On the document: the number stands and `approve` files it as it is. The titles point's line is `t00-00801: this title
    runs 12 min, and TMDb gives 47 min for season 1, episode 1.`
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline -- off_length far_off`. Expected: does not
  compile, then empty `reviews`.
- [ ] **Step 3: Implement.** The static sentence is: `"An episode's running time is far from what TMDb gives for its
  number. The title may be an extra, or hold more than one episode."`
- [ ] **Step 4: Write the engine test** `an_extra_numbered_as_an_episode_is_held_and_filed_when_approved`: held with
  `[EpisodeLengthOff]`; `approve` files it under the number it has.
- [ ] **Step 5: Run** both crates' tests, then `guards episodes` once more. Expected: PASS, and the counts are those
  written above. **Commit** `feat: an episode far off its running time is held`

---

### Task 9: The documents of PU-2 (pull request 3)

**Files:** the spec (8.5's bullets and its "Planned" line, 8.8's table, 11's Assign titles),
`docs/superpowers/specs/2026-12-15-phase-4-design.md` (Z4-6: one sentence with the link), `docs/phase4/acceptance.md`
(F7: the count, and the owner's ruling of 2026-12-27: a length more than 50% off holds the job, under that it stays a
mark)

- [ ] **Step 1: Write them**, with the counts and the command that prints them.
- [ ] **Step 2: Run** `scripts/phase0/check-names.sh`, exit 0. **Commit** `docs: a mapped episode's number is checked
  against its name`

---

### Task 10: The words of the messages (pull request 4)

**Files:**
- Create: `crates/engine/src/words.rs` (the texts; `notify.rs` keeps the delivery)
- Modify: `crates/engine/src/notify.rs` (`message` goes), `crates/engine/src/owner.rs` (`notify_job`, `already_ripped`,
  `on_arrival`), `crates/engine/src/arrival.rs` (the kind of a failed arrival), `crates/core/src/plan/season.rs`
  (`episodes_sentence` split in two)
- Test: the test module of `words.rs`; `owner/tests.rs`, and in `crates/fake-tools/tests/` the tests that pin a text
  (`engine_disc_phase.rs`, `engine_failures.rs`, `engine_file_phase.rs`, `engine_ipc.rs`, `engine_tv.rs`,
  `engine_tv_sheet.rs`)

**Interfaces:**
- Consumes: `short_film_line` (Task 4), `FileDecision.short`, `ReviewReason`.
- Produces:

```rust
/// What a message is about: its first words.
pub(crate) struct About<'a> { pub record: Option<&'a JobRecord>, pub disc_name: Option<&'a str>, pub drive: Option<&'a str> }

pub(crate) fn message(event: &NotifyEvent, about: &About<'_>) -> String
pub(crate) fn arrival_message(drive: &str, failure: &ArrivalFailure) -> String
```

  In `arrival.rs`: `pub(crate) struct ArrivalFailure { pub kind: ArrivalFailureKind, pub sentence: String }` with the
  kinds `NoFiles`, `Unreadable`, `NotAFilmDisc`; `sentence` is today's text and still goes to engine.log. In `season.rs`:
  `pub fn episodes_text(plan: &Plan) -> Option<String>`, `episodes_sentence` without the show.

**The first words.** The title of the plan's identity; when that identity is in doubt (`identity_unknown` or
`identity_ambiguous`) or there is no plan yet, `The disc "PANS LABYRINTH"` with the disc's own name; when that name is
generic or missing, `The disc in drive D`. Then a colon.

**The wording, for the owner to read.** `Casablanca` and `The Office` stand for any name, `JOB` for the job's number.
"Details" is today's technical sentence (`record.message`), added only where the table shows it and only when there is
one.

| Event | Today | New |
|---|---|---|
| `disc_done` | the disc phase is done and the disc was ejected | Casablanca: the disc is out. You can put in the next one. |
| `already_ripped` | the disc was already ripped as job JOB and was ejected | Casablanca: this disc was ripped before, so it comes out again. To rip it once more: lazymkvctl rip-again JOB |
| `filed`, a film | filed at PATH | Casablanca: it is in the library. The file is PATH |
| `filed`, a show | filed The Office (2005), season 2, episodes 1 to 4 as 4 files under FOLDER | The Office: season 2, episodes 1 to 4 are in the library, 4 files under FOLDER ("episode 2 is in the library, 1 file under" for one) |
| `needs_review` | held for review: tv_unmapped | The Office: I need to know which season and episodes these are. Answer with: lazymkvctl review JOB |
| `waiting`, `share` | waiting: share: ... | Casablanca: I cannot reach the network share. Check that the storage is on. I try again by myself. Details: ... |
| `waiting`, `space` | waiting: space: ... | Casablanca: there is not enough free space. Free some, and I go on by myself. Details: ... |
| `waiting`, `makemkv` | waiting: makemkv: ... | Casablanca: MakeMKV's key has run out, or this MakeMKV is too old. On the ripping PC, open MakeMKV, choose Help, then Register, and type a current key, or install the newest MakeMKV. I go on by myself after that. Details: ... |
| `waiting`, `network` | waiting: network: ... | Casablanca: MakeMKV needs the internet for this disc and cannot reach it. Check the connection. I try again by myself. Details: ... |
| `waiting`, `lookup` | waiting: lookup: ... | Casablanca: TheDiscDB or TMDb gave no usable answer. I try again by myself. Details: ... |
| `waiting`, `tool` | waiting: tool: ... | Casablanca: a program I need is missing or too old. To see which one: lazymkvctl selftest --plain. I go on by myself once it is there. Details: ... |
| `resumed` | resumed | Casablanca: I am going on again. |
| `failed`, `MediaReadError` | MESSAGE; try the other drive | Casablanca: the drive could not read the whole disc. Clean the disc and put it in again, and I go on where I stopped. If that does not help, try the other drive. Details: ... |
| `failed`, `DriveIncapable` | MESSAGE | Casablanca: this drive cannot read this kind of disc. Try the other drive. Details: ... |
| `failed`, wrong region (Task 11) | MESSAGE | Casablanca: the drive is set to another region than the disc. Use a drive of the disc's region, or change this drive's region in Windows: Device Manager, the drive, Properties, DVD Region. Windows allows five changes in all, and the last one stays. Details: ... |
| `failed`, cancelled by the owner | cancelled by the owner | Casablanca: stopped, as you asked. To start it again: lazymkvctl retry JOB |
| `failed`, any other class | MESSAGE, or failed with class CLASS | Casablanca: something went wrong, and this disc is not filed. To try again: lazymkvctl retry JOB. Details: ... (`class CLASS` with no message) |
| `eject_failed` | the eject failed; remove the disc by hand | Casablanca: I am done with the disc, but the drive did not let it go. Take it out by hand. |
| `failed` before a job: the drive shows no files | the volume did not appear within ... | The disc in drive D: the drive shows no files on it. Take it out, clean it and put it in again. Details: ... |
| `failed` before a job: the files cannot be read | the disc's fingerprint could not be computed: ... | The disc in drive D: I could not read its list of files. Take it out, clean it and put it in again. Details: ... |
| `failed` before a job: no film disc | the disc's fingerprint could not be computed: the volume holds no BDMV/STREAM or VIDEO_TS files | The disc in drive D: this is no Blu-ray or DVD film disc, so I leave it alone. |

A `needs_review` message says the first two reasons in the order of the review reasons, then "There is 1 more question."
or "There are N more questions." when more are left, then "Answer with: lazymkvctl review JOB".

| Reason | New sentence |
|---|---|
| `identity_unknown` | I could not tell which film or show this is. |
| `identity_ambiguous` | I am not sure which film or show this is. |
| `title_ambiguous` | I could not tell which title on the disc is the film. |
| `film_too_short` | This disc holds 1 h 46 min of a film that runs 2 h 59 min. It may be one of two discs. |
| `multiple_features` | More than one title on the disc could be the film. |
| `unnamed_cut` | The disc holds another cut of the film, and I need its name. |
| `tv_unmapped` | I need to know which season and episodes these are. |
| `episode_unlisted` | TMDb does not list one of the episode numbers. |
| `episode_misnumbered` | An episode's name does not fit its number. |
| `episode_length_off` (Task 8b) | An episode is much shorter or longer than TMDb says. |
| `original_language_missing` | No sound track is in the original language. |
| `no_wanted_audio` | No sound track is in a language you want. |
| `audio_reference_unclear` | I could not tell which sound track is the main one. |
| `commentary_detected` | One sound track may be a commentary. |
| `subtitle_ambiguous` | Two English subtitle tracks differ, and I could not tell which one is right. |
| `remembered_streams_differ` | The tracks are not the ones you answered for last time. |
| `path_collision` | There is already a file where this one would go. |
| `copy_hash_errors` | Parts of the disc's copy are damaged. |
| `verify_failed` | The ripped file failed its checks twice. |
| `read_errors` | The drive could not read parts of the disc. |
| none (a low confidence alone; today the message ends after the colon) | I am not sure enough to file this by myself. |

Changed after these tables were made (`crates/engine/src/words.rs` has the texts as built): the wait with the reason
`answers` has words of its own; the share's row says "I cannot reach the network share or write to it"; "and this disc
is not filed" is left out for a job that has a filed title; a disc of a job past the disc phase, named by its drive, is
"The disc that was in drive D", but `eject_failed` and `already_ripped`, whose disc is in the drive, always say "The
disc in drive D"; the region's words end with "Then put the disc in again."; `film_too_short` gives the sheet's own line
on the film's length; a filed job is named by its plan's title also after a doubt the owner approved. After the review
of the whole branch: a job that may go on while its disc is out says "I can go on. Put the disc in again."; a failed
step of the disc phase says that `retry` needs the disc in the drive; a hold with no reason and no library folder says
that no folder for films or shows is set, and to set one and answer the review (since 2026-12-28; before, to rip the
disc again), and a hold with a reason says it after its reasons; a wait for a lookup with no working TMDb token says how
to set one, and that lazymkv goes on within an hour; `path_collision` reads "The place where a file would go is already
taken."; a film of more than one file names their number and the folder; a read error in a copy says "I try again".
`test-message` (Task 12) leaves out a channel that the setting `messages` has switched off and says so. `eject_failed`
for a disc that could not be read (PU-5) says "the drive did not let the disc go. Take it out by hand."

- [ ] **Step 1: Write the failing tests**: one test per table that walks every row and compares the whole text;
  `the_first_words_are_the_title_the_discs_name_or_the_drive` with the four cases (a sure identity; an ambiguous one;
  no plan; the generic name `LOGICAL_VOLUME_ID`, Review Focus 5); `three_reasons_say_two_and_count_the_rest`;
  `a_hold_with_no_reason_says_so`; `every_event_reason_class_and_wait_has_words`, over `ReviewReason::ALL`,
  `FailureClass::ALL` and the wait reasons, asserting that no text holds an underscore or a snake_case word before
  "Details".
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-engine --locked --offline -- words`. Expected: does not compile.
- [ ] **Step 3: Implement.** `notify_job` reads the disc's name with `arrival::chain_inputs(job_dir)` (local files only)
  when the plan gives no sure title. `record.message` is not changed anywhere, so the about 200 test lines that pin it
  stay; only the tests of a notification's text change.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-engine --locked --offline`, then in the six fake-tools files the tests whose
  expected text changed, by name. Expected: PASS; the rest of the six is CI's. **Commit** `feat: every message in plain words with the title first`

---

### Task 11: A disc of the wrong region is recognised (pull request 4)

**Files:**
- Modify: `crates/core/src/robot/lines.rs` (`RunSummary`, `LineReader`), `crates/tools/src/makemkv.rs` (`scan`, the
  incomplete scan), `crates/engine/src/words.rs`, the spec (9.4's table and the paragraph under it)
- Test: the test modules of both files

**Interfaces:**
- Produces: `RunSummary.region_mismatch: bool`; `pub const REGION_MISMATCH: u32 = 3032;` in `lines.rs`; `pub const
  WRONG_REGION: &str = "MakeMKV says the drive's region does not match the disc's (3032)";` in `makemkv.rs`, which starts
  the failure's message; `words.rs` knows the case by that start.

MakeMKV prints `3032` also for discs that it then reads well: users report it as information in most cases. So the
message alone fails nothing; it only explains a scan that failed.

- [ ] **Step 1: Write the failing tests**: `a_scan_with_3032_that_completes_is_done`;
  `a_scan_with_3032_that_ends_early_names_the_region` (class still `Unknown`, message `WRONG_REGION` + `: ` + today's
  sentence); `a_licence_message_beside_3032_stays_the_cause`.
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core -p lazymkv-tools --locked --offline -- 3032`. Expected: FAIL.
- [ ] **Step 3: Implement**, and write 9.4's row: recognised, no class of its own, not yet seen in a recording of ours.
- [ ] **Step 4: Run** both crates' tests. Expected: PASS. **Commit** `feat: a failed scan names a wrong region`

---

### Task 12: A command that sends a test message (pull request 4)

**Files:**
- Modify: `crates/core/src/job.rs` (`NotifyEvent::Test`), `crates/core/src/ipc.rs` (`Request::TestMessage`,
  `parse_request`), `crates/engine/src/notify.rs`, `crates/engine/src/owner.rs` (`on_request`),
  `crates/ctl/src/engine_cmds.rs` (`ENGINE_COMMANDS` now 16, `exchange_of`), `README.md`'s command table, the spec (4.5,
  12)
- Test: the test modules of `ipc.rs` and `notify.rs`; `crates/fake-tools/tests/engine_ipc.rs`, `ctl_engine.rs`

**Interfaces:**
- Produces: `lazymkvctl test-message`; the request `test_message` with no payload; its answer
  `{"channels": [{"name": "ha_webhook_url", "result": "delivered"}, {"name": "webhook_url", "result": "not_set"}]}`, a
  failed one `{"name": ..., "result": "failed", "reason": "webhook_url: HTTP 404 after 3 attempts"}`.
- Produces: `pub fn deliver_each(&self, notification: &Notification) -> Vec<ChannelResult>` on `WebhookSink`; `deliver`
  is written with it, so the test goes the way of every real message.

The message: `This is a test message from lazymkv. If you can read it, messages reach you here.` Its event is `test`, and
`job_id`, `fingerprint`, `title` and `drive` are null.

- [ ] **Step 1: Write the failing tests**: both channels set: two POSTs, both `delivered`; one unset: `not_set` and no
  POST for it; a 404: `failed` with the reason, which holds no URL; the engine answers other requests meanwhile (it runs
  on a thread of its own, like `identity_search`). In `ctl_engine.rs`: one plain line per channel ("Home Assistant:
  delivered.", "webhook: not set up."), exit 0 when at least one channel is set and every set one delivered, else 1; with
  none set it says how to set one (`lazymkvctl secret set ha_webhook_url`).
- [ ] **Step 2: Run them.** Expected: does not compile. **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-engine -p lazymkv-ctl --locked --offline` and the two
  fake-tools files. Expected: PASS. **Commit** `feat: lazymkvctl test-message`

---

### Task 13: The documents of PU-3 (pull request 4)

**Files:** the spec (10.2's sentences on messages, 12's table and its "Planned" line), and one line in the notes that
quote an old text (`docs/phase3/failures.md`, `docs/phase3/acceptance-sentences.md`, `docs/phase4/known-tv.md`,
`docs/phase4/titles-left-out.md`, `docs/phase2/engine.md`): the texts are those of the time, today's are in `words.rs`

- [ ] **Step 1: Write them. Step 2: Run** `scripts/phase0/check-names.sh`, exit 0. **Commit** `docs: the messages'
  new words`

---

### Task 14: One real disc, and the notes (pull request 5)

**Files:** Create `docs/phase4b/guards.md` (the counts, the rulings, what the disc showed); the spec's row of phase 4b

- [ ] **Step 1: Ask the owner by name** for the install of the merged build on the mini PC and for the disc. The engine is
  stopped before the install script, and no `cargo` runs there.
- [ ] **Step 2: Send the test message**; the owner says whether it reached the phone.
- [ ] **Step 3: Rip the disc.** It passes when the job is held with the new reason, the message on the phone reads as
  Task 10's table says, and the sheet's line gives the right lengths or names. The owner then answers or discards the job.
- [ ] **Step 4: Write the notes**, the disc by slug only. **Commit** `docs: phase 4b's notes`

---

## Open choices for the owner

Each has the recommendation this plan is written with. The owner took them all on 2026-12-27 ("Approve all 13").

1. **The floor of 75% for a short film.** Recommended: keep 75%. It is the lowest floor that holds every known half, and
   it asks needlessly about one or two discs of 2,589. 80% gives the same discs; 90% asks about 10 more and finds no
   further half.
2. **The goal of under 2% needless holds for TV.** Recommended: keep it, for each rule by itself. The name rule asks about
   96 of 2,523 discs that are filed by themselves today (3.8%), and none of them looks needless.
3. **May a length hold a TV disc?** This would change your ruling on F7 ("left a mark"). Recommended: yes, but only when a
   title is more than 50% off TMDb's length. It asks about 47 more discs; 36 of them are filed wrongly today and 9 are
   right. Under 50% a length stays a mark, as you ruled. Your no takes out Task 8b and nothing else.
4. **How names are compared.** Recommended: letters and digits only, the same season only. A small spelling difference
   ("Pt. 2" and "Part 2") then fits nobody and raises nothing, so the rule stays quiet when it is unsure.
5. **A wrongly numbered disc and `approve`.** Recommended: `approve` is refused until the numbers are answered; Enter on
   each line of the review takes the fitting numbers.
6. **One more hold after you name a film that is too long for the disc.** The review shows the sentence beside your
   answer, and the job is then held once more until you approve. Recommended: keep it. It is rare and needs no new part
   in the protocol; the other way is one more field that says you have read it.
7. **A disc you answered before.** Recommended: a remembered film or episode is not checked again.
8. **The words** of the two tables in Task 10. Two things differ from the spec's example "The Office: the disc is out. I
   need to know which season this is": the hold does not say that the disc is out, because the message before it said so
   and because it is not true after a failed eject; and it ends with the command that answers.
9. **The name twice in Home Assistant.** Your automation's heading already shows the title, so the name would stand in the
   heading and in the text. Recommended: change the automation's heading to `lazymkv` alone. That is a change in your Home
   Assistant and is asked for by name in Task 14.
10. **The test message's event and command.** Recommended: a ninth event, `test`, and `lazymkvctl test-message`. The other
    way, sending it as `disc_done`, would start whatever you hang on that event.
11. **The wrong region.** Recommended: only a failed scan names it, since MakeMKV prints the same line for discs it then
    reads well. No recorded disc has shown it, so it stays unproven on a real one.
12. **The real disc of Task 14.** Recommended: the first disc of a film split over two discs, if you have one; else a TV
    disc that the count lists as wrongly numbered.
13. **How it is built.** Recommended: subagent-driven, one pull request at a time.
