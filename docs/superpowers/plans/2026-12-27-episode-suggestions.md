# Episode Suggestions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** Task 1 (the counts) is done. The owner approved the plan on 2026-12-27 with the recommended answer to each
of the nine choices ("Approve all nine"), built by subagents. The two rules are built only after phase 4b's pull
request 3 (PU-2) is merged, since it changes the same files. Pull request krcm0209/lazymkv#93 changes `review_doc.rs`
and `review_tv.rs` too: read both again before Task 2.

**Goal:** The review sheet of a TV disc no database knows asks which episode comes first when the disc says it is a
later one, and a DVD's play-all title is suggested as not wanted and no longer makes the disc look like a film.

**Architecture:** Both rules are small pure functions in `core`. The question is one optional field of the sheet's
request and one of the review document, asked again through the existing `review` request, as the season is. The
play-all rule is one function in `plan/kind.rs`, called where the suggestions are made and where the disc's kind is
decided. The measuring commands then call the same functions, and must print the counts of Task 1 again.

**Tech Stack:** Rust (the workspace toolchain), the fake-tools engine harness, TheDiscDB's public data repository.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: PU-15 and PU-16 in section 16.1, and 8.2, 8.3 rule
3.1, 8.5 and 11. Also Z4-5 and part 8 of `docs/superpowers/specs/2026-12-15-phase-4-design.md`. The counts are in
`docs/phase6/episode-counts.md`, the earlier rule on titles left out in `docs/phase4/titles-left-out.md`.

## What the counts say

- **The question is worth it.** Of 1,452 public discs that call themselves disc 2 or higher, 26 start at episode 1.
  From episode 1, 17 of the 1,452 sheets are right; with the first episode typed, 999.
- **The play-all rule is a small gain on DVDs and none elsewhere.** 13 of 601 DVDs become right and 1 is lost. Blu-ray
  gains 2 and loses 2, UHD nothing. TMDb's running times do not do the rule's work today: a play-all that fits no
  episode costs that rule as much as a title left out, so it keeps the title.
- **Its larger effect is on the disc's kind, and only through rule 3.1.** With nothing but the disc to go on, 504 of 601
  DVDs of episodes are taken for TV today. The rule in 8.2 alone makes that 509; in 8.3's rule 3.1 as well, 534. Of 408
  film DVDs, 11 are taken for TV today and 13 would be; the two more are collections of TV episodes.

## The nine choices

The owner approved the recommended answer to each on 2026-12-27.

| | Choice | Recommendation | Why, and what it costs |
|---|---|---|---|
| C1 | When the sheet asks for the first episode | When the disc's name says disc 2 or higher and no earlier disc of the season is known | 98% of such discs start later. The 26 that do start at episode 1 cost one typed digit |
| C2 | Sets whose disc numbers run on through the seasons ("disc 5" opens season 2) | Ask there too | 20 of 24 such discs start at episode 1, but they are few, and the exception would need the show's other seasons to be known |
| C3 | A disc with no number in its name | Leave as it is: offer episode 1, and say that no earlier disc is known | 207 of 237 such discs start at 1 when nothing of their season is known. Asking always would be a needless question for them |
| C4 | A gap: disc 4 is in, only disc 1 was seen | Leave as it is: go on after the last known episode | A season session does not keep disc numbers, and no count was made of it |
| C5 | Which formats the play-all rule covers | DVD only | On Blu-ray it loses as many as it gains, and the segments already show a play-all there |
| C6 | How close the lengths must be | 3 s, as the design says | 1 s gives the same discs; 5 s loses three discs instead of one |
| C7 | Whether the parts must be of about one length (15%, as in 8.2) | Yes. This is stricter than the design's words | Wrong catches fall from 3 to 1, and no real film becomes TV. One right catch is given up |
| C8 | Whether such a play-all also makes a DVD TV by itself (8.3 rule 3.1) | Yes | 25 more DVDs of 601 are planned as TV, for no real film among 408. Without it the rule changes the kind of 5 discs |
| C9 | A title that one of TMDb's episodes fits by itself | Never suggested as not wanted by this rule | It protects a double-length episode that TMDb lists as one. It cannot be counted, since the public data has no running times. It can only bring back today's answer |

With C5 to C9 as recommended, one kind of mistake stays: a double-length episode that TMDb lists as two, exactly as long
as two other titles. It was 1 disc of 601. The sheet says why it suggests "not wanted", the job is always held, and the
owner types the numbers in place of Enter.

## Global Constraints

- Nothing is built before phase 4b's pull request 3 (PU-2) is merged. Each pull request
  starts from the `main` that holds the one before it. Pushes, pull requests, merges, downloads and anything on the
  mini PC are asked for by name.
- Tests first: each test is seen to fail for the stated cause before the code is written.
- The Mac's command prefix, written `CARGO` below and typed in full:
  `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. As few builds on the Mac as possible: the crates a task
  changes, and of `fake-tools` only the test files it names. The whole suite runs on CI. A reviewer builds nothing.
- Commits are signed with the global git config and carry no attribution line, nor does a pull request's text.
- The repository is public: no title of the owner's discs, no job ID, host, path or user name. Fixtures are made up.
  `scripts/phase0/check-names.sh` exits 0 before each commit.
- `PROTOCOL_VERSION` stays 1 and the review document's format stays as it is: every new field is optional and left out
  when empty. `lazymkvctl` and the engine ship together, so a new enum value may be unreadable to an older one.
- No suggestion files by itself. `tv_unmapped`, its 0.60 and the hold stay as they are.

## Review Focus

1. **The disc was already filed, and the owner opens it again:** its numbers stand, so nothing is asked. Task 2.
2. **Two discs ripped before either is reviewed:** the second asks nothing once the first has been answered, since the
   sheet reads the sessions as they stand when it is opened. Task 4.
3. **The owner presses Enter at the new question:** every title is then asked with no number offered, and Enter on a
   title never drops it, also not at a hold after a whole-disc copy, where Enter on an empty line means "not wanted"
   today. Task 3.
4. **A first episode past the season's end** (typing 90 for 9): the numbers are shown before anything is sent, with
   TMDb's silence about them, and can be typed over. Task 3.
5. **A film DVD whose only TMDb match says "film" and whose extras add up to a play-all:** it is held for the owner, not
   planned as TV. Task 6.

## Pull requests

| Pull request | Tasks | What it holds |
|---|---|---|
| 1 (this branch) | 1 | the two counting commands, the counts, this plan |
| 2 | 2 to 4 | PU-15: the sheet asks for the first episode |
| 3 | 5 to 8 | PU-16: the play-all rule, the design's words, the counts again |

---

### Task 1: The counts (done)

**Files:** `crates/dev/src/cmd/episode_order.rs`, `crates/dev/src/cmd/episode_replay.rs`, their tests in
`crates/dev/tests/`, `docs/phase6/episode-counts.md`.

**Produces:** `lazymkv-dev episode-replay <dir>`; the "play-all", "tv by" and "films" tables of
`lazymkv-dev episode-order <dir>`; `episode_order::{PlayAllRule, play_all_by_length}`, which Task 5 moves to `core`.

---

### Task 2: The plan and the sheet offer no number when the first episode is not known (pull request 2)

**Files:**
- Modify: `crates/core/src/plan/tv.rs` (`unmapped`, `suggest_titles`), `crates/core/src/plan/mod.rs` (the arm that calls
  `unmapped`), `crates/core/src/review_doc.rs` (`ReviewWith`, `DocShow`), `crates/core/src/review_tv.rs` (`block_of`,
  `suggestions`, `open_line`, `row_parts`, `show_rows`), `crates/engine/src/owner.rs` (`answered_with`: `first: None`),
  `crates/dev/src/cmd/episode_replay.rs` (the changed parameter)
- Test: the test modules of `tv.rs`, `plan/mod.rs`, `review_tv.rs`, `ipc.rs`

**Interfaces:**
- Produces, in `plan/tv.rs`:

```rust
/// The disc's number when its first episode has to be asked for (PU-15): the disc's name gives 2 or higher and
/// `session`, without the disc's own entries, holds no episode. None otherwise.
pub fn first_unknown(disc_number: Option<u32>, session: Option<&SeasonSession>) -> Option<u32>;
```

  `unmapped` and `suggest_titles` take `start: Option<u32>`. With None the rules that need no episode number still act
  (the picture rule); the running-time rule does not; every kept title is `Suggested` with no episodes and
  `left_out: None`.
- Produces, in `review_doc.rs`: `ReviewWith.first: Option<u32>` and `DocShow.first: Option<FirstEpisode>`, both left out
  of the JSON when None:

```rust
#[serde(rename_all = "snake_case")]
pub enum FirstEpisode {
    /// The sheet asks for it; the number is the disc's, from its name.
    Ask(u32),
    /// The owner gave it with the request, and `DocShow.start` holds it.
    Given,
}
```

  A line with `suggested: true`, no episodes and no `left_out` means "a number is wanted here"; `row_parts` shows `?`.

- [ ] **Step 1: Write the failing tests.**
  - `tv.rs`, `the_first_episode_is_unknown_on_a_later_disc_alone`: `first_unknown(Some(2), None) == Some(2)`;
    `(Some(1), None)`, `(None, None)` and `(Some(0), None)` give None; `Some(3)` with a session that holds episode 1
    gives None; `Some(3)` with a session that holds no episode gives `Some(3)`.
  - `tv.rs`, `with_no_start_no_title_gets_a_number_and_the_picture_rule_still_acts`: a UHD of one 1080-line and three
    2160-line titles, `start: None`, TMDb episodes given: the first is `LeftOut::Picture`, the others have no episodes
    and `left_out: None`.
  - `plan/mod.rs`, `a_disc_that_says_disc_2_with_no_earlier_disc_is_planned_with_no_numbers`: the label `MADE_UP_S1_D2`,
    three 44-minute titles: kind TV, `[TvUnmapped]`, every planned episode has no numbers, and the evidence holds
    `the disc's name says disc 2 and no earlier disc of the season is known: review asks for its first episode (8.5)`.
    The same disc as `MADE_UP_S1_D1` is suggested episodes 1 to 3, as today.
  - `review_tv.rs`, `the_sheet_of_disc_3_alone_asks_for_the_first_episode`: `DocShow.first == Some(Ask(3))`, every line
    `suggested` with no episodes and no file, and the sheet holds, in this order:

```
The disc's name says disc 3, and no earlier disc of this season is known.
Season?     [Enter = 1]
First episode on this disc?  Type its number.
title 0   44:10   ?
```

  - `review_tv.rs`, `a_first_episode_given_starts_the_numbers_there`: with `ReviewWith.first == Some(9)` the lines are
    9, 10, 11, `first == Some(Given)`, and the sheet says `and start at episode 9, the first on this disc as you said.`
  - `review_tv.rs`, `a_later_disc_whose_numbers_stand_is_asked_nothing` (Review Focus 1) and
    `a_later_disc_with_an_earlier_one_known_goes_on_after_it`: `first` is None in both.
  - `review_doc.rs`: a document without `first` reads as one with None and writes the same bytes as before.
  - `ipc.rs`, `review_takes_a_first_episode`: `"first":9` reads as `ReviewWith { first: Some(9), .. }`; `"first":0` is
    refused with `a first episode is a number from 1`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- first`. Expected: does not compile.
- [ ] **Step 3: Implement.** The season is found first, as today; `first_unknown` is asked with the session found, so a
  sheet whose season changes is judged by the new season's session. A `first` that is given always wins.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline -- --test-threads=2`, then
  `episode-replay` over the public data. Expected: PASS, and the counts of `docs/phase6/episode-counts.md`.
  **Commit** `feat: a later disc with no earlier one known is offered no episode numbers`

---

### Task 3: `lazymkvctl review` asks for the first episode (pull request 2)

**Files:**
- Modify: `crates/core/src/review_tv.rs` (`first_answer`), `crates/ctl/src/review_cmd/episodes.rs`
  (`settle_the_sheet`, `sheet_again`, `as_shown`, `ask_episode`)
- Test: `crates/ctl/src/review_cmd/tests.rs`, the test module of `review_tv.rs`

**Interfaces:**
- Consumes: `DocShow.first`, `FirstEpisode`.
- Produces: `pub fn first_answer(word: &str) -> Result<u32, String>` in `review_tv.rs`: a whole number from 1; else
  `Not an episode number. Type a number from 1.`

The question comes after the season, and only when the sheet in hand (asked for again, if the season changed it) has
`Ask` and an episodes point that takes answers:

```
First episode on this disc?  Type its number, or Enter to type each title's number yourself.
```

A number asks `review` again with `first` and prints the new sheet. Enter goes on with the lines as they are.

- [ ] **Step 1: Write the failing tests** in `tests.rs`, beside those of the season:
  - `the_first_episode_is_asked_after_the_season_and_the_sheet_comes_again`: typed `1`, `9`: the second request is
    `{"job": JOB, "all": false, "season": 1, "first": 9}` with the identity as the season's tests send it, and Enter on
    each line then answers 9, 10 and 11.
  - `a_wrong_first_episode_is_asked_again`: `0`, `x`, then `9`: the refusal is printed twice.
  - `enter_at_the_first_episode_asks_every_title`: no second request; Enter on a title says
    `This title has no suggestion. Type a number, or n.` and asks again.
  - `at_a_copy_hold_enter_does_not_drop_a_title_that_wants_a_number` (Review Focus 3): the same with `held` after the
    copy; a line with `suggested: false` still takes Enter as not wanted, as today.
  - `a_first_episode_past_the_season_is_shown_as_unlisted` (Review Focus 4): the season lists 12, `90` is typed: the
    notes `Episode 90 is not in TMDb's list for season 1 (12 episodes), so its file will carry no episode name.` are
    printed before the last question.
  - `a_sheet_with_an_earlier_disc_known_asks_no_first_episode`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-ctl --locked --offline -- first_episode`. Expected: FAIL, the question is
  never printed.
- [ ] **Step 3: Implement.** `as_shown` gives `Shown::Nothing` for a line that is `suggested` with no episodes and no
  `left_out`, before it looks at the hold.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline -- --test-threads=2`. Expected:
  PASS.
  **Commit** `feat: lazymkvctl review asks which episode a later disc starts with`

---

### Task 4: Whole jobs with a later disc first (pull request 2)

**Files:**
- Test: `crates/fake-tools/tests/engine_tv_sheet.rs`, `crates/fake-tools/tests/ctl_engine.rs`
- Modify: section 8.5 and 11 of the design (the first half of 8.5's "Planned" line becomes the rule), the notes
  `docs/phase6/episode-suggestions.md` (new)

The scenario `corpus/scenarios/tv-unknown-season-d2` is a second disc and serves as it is.

- [ ] **Step 1: Write the tests.**
  - `a_second_disc_put_in_first_is_filed_from_the_episode_the_owner_names`: the disc is held for `tv_unmapped`; the
    sheet asks; asked again with `first: 4` its lines start at 4; the approval with those answers files them as such,
    and the stored session holds them.
  - `approve_is_refused_while_the_first_episode_is_not_known`: `approve` with no answers is refused and nothing is
    filed.
  - `the_second_disc_asks_nothing_once_the_first_is_answered` (Review Focus 2).
  - in `ctl_engine.rs`, one guided run over the test pipe: season Enter, `4`, Enter on each line, `y`.
- [ ] **Step 2: Run** those two files. Each older test in them that puts a second disc in alone and expects numbers from
  1 fails here: list it, and change its expectation only where the new rule is the cause.
- [ ] **Step 3: Write** the design's words and the notes. **Commit** `test: whole jobs with a later disc put in first`

---

### Task 5: The play-all rule in `core`, and the suggestions use it (pull request 3)

**Files:**
- Modify: `crates/core/src/plan/kind.rs`, `crates/core/src/plan/tv.rs` (`LeftOut`, `left_out_words`,
  `suggest_titles`), `crates/dev/src/cmd/episode_order.rs`
- Test: the test modules of `kind.rs` and `tv.rs`; `crates/dev/tests/episode_order.rs`

**Interfaces:**
- Produces, in `kind.rs`:

```rust
/// The seconds a DVD's play-all may be longer or shorter than its parts together (PU-16).
pub const PLAY_ALL_SLACK_S: u32 = 3;

/// The first titles of a DVD's play-alls by length (PU-16): a group as long, within PLAY_ALL_SLACK_S, as two or more
/// other groups that follow one another in title order, only the episode-length ones counted, the longest of them at
/// most TV_SPREAD_PERCENT longer than the shortest. Found again without the ones found until none is; the ones found
/// still count as parts of a longer one. Empty when `dvd` is false.
pub fn play_all_by_length(groups: &[Group], dvd: bool) -> Vec<u32>;
```

- Produces, in `tv.rs`: `LeftOut::PlayAll` (`play_all`), whose words are `a play-all: as long as other titles in a row`.
  In `suggest_titles` it acts first, before the picture rule. A title it finds is kept when one episode of the season
  that is still free fits its length by itself (`fits`, C9).

- [ ] **Step 1: Write the failing tests.** Move the cases of `crates/dev/tests/episode_order.rs` for
  `play_all_by_length` (sums, the 3 s limit, parts side by side, short parts, a play-all between the parts of another
  or as one of them, 15%) to `kind.rs`, and add:
  - `kind.rs`, `a_play_all_by_length_is_only_looked_for_on_a_dvd`: the same groups with `dvd: false` give nothing.
  - `tv.rs`, `a_dvds_play_all_is_suggested_as_not_wanted_and_the_numbers_go_on`: titles of 88, 22, 22, 22 and 22 minutes
    on a DVD: `[PlayAll, 1, 2, 3, 4]`.
  - `tv.rs`, `a_title_one_episode_fits_is_no_play_all`: 22, 22 and 44 minutes, TMDb lists 22, 22 and 44: suggested 1, 2
    and 3. With TMDb listing 22, 22, 22 and 22 the third is `PlayAll`.
  - `tv.rs`, `a_play_all_is_found_before_running_times_are_compared`: 22, 22 and 44 minutes, the season's next episodes
    all 22: the 44-minute title is not suggested as episodes 3 and 4.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- play_all`. Expected: does not compile.
- [ ] **Step 3: Implement.** `episode-order` keeps its forms for the table (`PlayAllRule`) and calls `core`'s function
  for the chosen one; the two are compared by a test over the lists above, so that they cannot drift apart.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline -- --test-threads=2`. Expected:
  PASS.
  **Commit** `feat: a DVD's play-all is suggested as not wanted`

---

### Task 6: The play-all no longer hides that a DVD is TV (pull request 3)

**Files:**
- Modify: `crates/core/src/plan/kind.rs` (`disc_kind`, `play_all_of_episodes`), `crates/core/src/plan/mod.rs` (the
  groups' seconds given to `kind_match`), `crates/core/src/subtitle/labels/row14.rs` (the changed parameter)
- Test: the test modules of `kind.rs`, `plan/mod.rs`

**Interfaces:**
- Consumes: `play_all_by_length`.
- `disc_kind` takes `dvd: bool` and leaves the play-alls out of `structure_says_tv`. `play_all_of_episodes` on a DVD
  returns the first group `play_all_by_length` finds. `tv::without_play_all` does not change: on a DVD nothing is
  dropped, so the play-all is ripped and the owner can still file it.

- [ ] **Step 1: Write the failing tests.**
  - `kind.rs`, `four_episodes_and_their_play_all_on_a_dvd_are_tv`: 22, 22, 22, 22 and 88 minutes, no name:
    `(Tv, Structure)` with `dvd: true`, `(Movie, Default)` with false. The existing test with `with_play_all` is the
    Blu-ray half and stays.
  - `plan/mod.rs`, `two_episodes_and_their_play_all_on_a_dvd_are_tv_by_rule_3_1`: 45, 45 and 90 minutes:
    `KindSource::PlayAll`, three planned titles, the 90-minute one with no numbers.
  - `plan/mod.rs`, `a_dvd_a_database_calls_a_film_stays_a_film`: the same disc with TheDiscDB's film record, and with
    the owner's film identity: `Kind::Movie`, 8.3's rule 3 without 3.1, as on a Blu-ray.
  - `plan/mod.rs`, `a_film_dvd_only_tmdb_knows_whose_extras_make_a_play_all_is_held` (Review Focus 5): titles of 90, 30,
    30 and 30 minutes, one fitting TMDb film: a film, held with `title_ambiguous` and the sentence `HELD_BY_TMDB_MATCH`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline -- dvd`. Expected: the new tests FAIL with
  `Movie`.
- [ ] **Step 3: Implement**, then run `golden check` with the evidence clone as `docs/phase4/titles-left-out.md`
  describes. Expected: no golden file changes. One that does is shown to the owner and not regenerated.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core --locked --offline -- --test-threads=2`. Expected: PASS.
  **Commit** `feat: a DVD's play-all makes the disc TV, as a Blu-ray's does`

---

### Task 7: The sheet says it, and a whole job (pull request 3)

**Files:**
- Modify: `crates/core/src/review_tv.rs` (`show_rows`)
- Create: `corpus/scenarios/tv-unknown-play-all-dvd` (a made-up DVD: 88, 22, 22, 22 and 22 minutes)
- Test: the test module of `review_tv.rs`; `crates/fake-tools/tests/engine_tv_sheet.rs`

- [ ] **Step 1: Write the failing tests.**
  - `the_sheet_counts_a_play_all_apart_from_special_features`: `1 title looks like a play-all of other titles and is
    suggested as not wanted.` beside today's sentence for special features; the plural is `N titles look like play-alls
    of other titles and are suggested as not wanted.`
  - the row reads `title 1   1:28:00   not wanted?   a play-all: as long as other titles in a row`.
  - `a_dvd_with_a_play_all_files_four_episodes_with_enter` (whole job): held for `tv_unmapped`, five titles ripped, the
    document's line has `left_out: "play_all"`, and Enter on every line files S01E01 to S01E04 and no fifth file.
  - `a_play_all_can_still_be_filed`: typing `5` on its line files it as episode 5.
- [ ] **Step 2: Run** the two files named. Expected: FAIL on the count line and the row.
- [ ] **Step 3: Implement. Step 4: Run** again. Expected: PASS. **Commit** `feat: the sheet names a DVD's play-all`

---

### Task 8: The counts again, the design and the notes (pull request 3)

**Files:** sections 8.2, 8.3 rule 3.1, 8.5, 11 and 16.1 of the design; Z4-5 of the phase 4 design gets a line that
points here; `docs/phase6/episode-suggestions.md`.

- [ ] **Step 1: Run** `episode-order` and `episode-replay` over the public data. Expected: on DVDs 476 of 601 right
  ("alike", 3 s), 534 of 601 discs of episodes and 13 of 408 film discs TV with the name's marker; Blu-ray and UHD as
  before. A difference is explained before anything is merged.
- [ ] **Step 2: Write** the design's words and the notes: the rules, the counts, the rulings made while building, and
  what was not done (C3, C4). **Commit** `docs: play-all titles on a DVD, as built`

## Not in this plan

- Asking for the first episode when the name holds no disc number (C3), or after a gap (C4).
- Suggestions that move up by themselves after a typed number: noted as later work in `docs/phase4/titles-left-out.md`.
- The desktop app's own form of the question (phase 5b): it reads the same field of the review document.
