# Phase 4: A Title That Is Not an Episode Is Suggested as Not Wanted Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On the sheet of a TV disc that no database maps, a ripped title that is plainly not an episode is suggested
as not wanted, and the episode numbers go to the other titles, so one special feature no longer moves every episode
by one.

**Architecture:** `core` gains two rules that leave a title out of the episode suggestions: one by the title's picture
or data rate, chosen per disc format from a measurement on public data, and one by TMDb's running times. Both the
plan and the sheet make their suggestions through one new function. The review document's episode line gains one
optional key, the sheet shows the title as `not wanted?` with the reason, and Enter on that line in `lazymkvctl review`
answers not wanted. Every episode-length title is still ripped, and nothing files without the owner's answer.

**Tech Stack:** Rust (the workspace toolchain, `serde`), the stand-in tools of `crates/fake-tools`, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), part 8.3 and its call Z4-5, which
this plan amends with the owner's word of 2026-12-17 ("Yes, plan it"). Beside it: `docs/phase4/tv-on-the-sheet.md`
("the notes"), parts "The order of episode suggestions, measured" and "How an unknown TV job looks to the owner".

This is an extra pull request between the design's pull requests 3 and 4. It changes nothing of parts 9 to 11.

## Why

The owner read one real TV sheet on 2026-12-17 (the design's part 14, item 3). The disc was a UHD with four titles of
episode length: three episodes with a picture 2160 lines high, and one special feature 1080 lines high. In the order of
the playlists the feature came first, so it was suggested as episode 1 and each real episode as the one after it: all
four suggestions were wrong. The sheet marked two lines `length does not fit` and did nothing more, as Z4-5 says.
Pull request 3 had measured that about one TV disc in four holds such a title (657 of the discs counted) and left the
correction to the owner. On this disc that meant four typed answers where none was needed.

A quick count made while planning, by a script over TheDiscDB's disc records (an approximation, not lazymkv's own
reader): a title whose picture is lower than the highest among the disc's episode-length titles was not an episode in
332 of 348 cases, and one with less than half the median data rate in 342 of 353. A differing count of audio or
subtitle tracks was wrong more often than right, so it is no candidate. On DVDs neither signal marks anything.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). The prefix is never shortened. The Mac has no
  clippy and no rustfmt; CI runs both. Lines are at most 120 columns.
- No new crate: `Cargo.lock` does not change.
- Nothing is pushed, no pull request is opened and nothing is installed on the mini PC without the owner's word.
- Commits are made as the owner, signed through the global git config, with no agent attribution line of any kind,
  never with `--no-gpg-sign` or `--no-verify`. `scripts/phase0/check-names.sh` exits 0 before every commit.
- The repository is public: no title of the owner's discs, no job ID, fingerprint, host, share or user name and no
  subtitle text in any file. Every value in a test or a document is made up. The owner's disc is described by its
  shape only.
- TheDiscDB's data is read from `~/lazymkv-thediscdb-data/data/series` (commit `b54d1922`, the one pull request 3
  measured). Nothing of it is committed but counts.
- A path in a test is joined part by part, never as one string with `/` in it (Windows prints `\`).
- A test added to a suite that `.github/workflows/ffmpeg.yml` counts raises that count.
- Review document format: a new key is optional, is left out when empty, and a document without it reads as before.
- No Mermaid diagrams.

## Questions for the owner

Each has a recommendation; "Yes, as recommended" takes all six.

1. **The words on the sheet** are those of "New sentences" below. *Recommended: as written.*
2. **Picture or data rate.** Task 1 measures three forms of the rule with lazymkv's own reader and takes, per disc
   format, the one that makes the most discs wholly right, by the rule LO-R3. *Recommended.* The other choice: fix
   "lower picture" now and skip the measurement.
3. **The rule by running times** cannot be measured on the public data, which holds no TMDb running times. It is
   built cautious (LO-R5: it leaves a title out only when that removes more misfits than it leaves titles out) and
   checked on stand-ins of the read disc's shape. *Recommended: build it.* The other choice: leave it out.
4. **Your second reading.** When CI is green, the pull request's build is installed on the mini PC and you open the
   held job's sheet again with the same helper, before the merge. *Recommended.*
5. **Suggestions that move up after you type `n`** on a line (so the lines after it need no typing) are a change to
   the guided questions of their own. *Recommended: later, not in this pull request.*
6. **The records still owed from pull request 3** (your reading, CI's second run, the merge, the install) go into
   this pull request's notes, not into a documents-only pull request. *Recommended.*

## This plan's rulings

- **LO-R1. A suggestion only.** A title left out is still ripped, still inspected, and still shown on the sheet. It
  is filed as an episode the moment the owner types a number on its line.
- **LO-R2. The picture rule's forms** (`LeaveOut`): `None`; `Height`, a title whose video height is lower than the
  greatest video height among the titles being suggested; `Rate`, a title whose bytes per second (scan size over
  length) are below 50 % of the median over the titles being suggested (the median of an even count is the mean of
  the two middle values, compared in integers); `HeightOrRate`. A title with no height, size or length is never left
  out by the form that needs it.
- **LO-R3. How the form is set.** For each disc format Task 1 counts the discs that are *wholly right* under each
  form: no title left out is an episode in TheDiscDB's record, every title kept is an episode with a number, and the
  kept titles' numbers rise strictly in the order used for the format. Against `None` it counts *gained* (right with
  the form, not without) and *lost* (right without, not with). The format takes the form with the most wholly right
  discs, if `lost * 10 <= gained`; a tie takes the earlier of `None`, `Height`, `Rate`, `HeightOrRate`. The table is
  `LEAVE_OUT` in `crates/core/src/plan/tv.rs`. If UHD gets `None`, the build stops and the owner is asked.
- **LO-R4. The order of the rules.** The picture rule first; the running-time rule over the titles that remain.
- **LO-R5. The running-time rule.** Used only where TMDb lists the season. A title is either kept, and then takes
  the next free episode or the next two exactly as `suggest_by_runtime` decides today, or is left out. The cost of an
  answer is the count of titles left out plus the count of kept titles whose length does not fit (`tv::fits` is
  `Some(false)`; an unknown running time costs nothing). The answer with the least cost is taken; of equal costs the
  one with the fewest titles left out; of those the one that keeps the earlier title. So with no gain nothing is left
  out, and a single misfit at the end of a disc stays an episode with its mark, as today.
- **LO-R6. One function.** `tv::unmapped` (the plan) and `review_tv::show_block` (the sheet) both call
  `tv::suggest_titles`. `suggest_by_runtime` stays as the step for a kept title.
- **LO-R7. In the plan** a title left out is an `Episode` role with no numbers, `suggested: true`, and an evidence
  sentence `title <n> suggested as not wanted: <reason>`. **In the document** its `EpisodeLine` has no numbers,
  `suggested: true` and `left_out: "picture" | "rate" | "lengths"`. A title that `HeightOrRate` marks by both reads
  `picture`.
- **LO-R8. Enter on such a line** in `lazymkvctl review` sends exactly what a typed `n` sends today, in the request
  and in the printed one-line form. A typed number or `s2e5` overrides it as on any line.
- **LO-R9. The design is amended:** part 8.3 "Marks" and part 17's Z4-5 say that a title is left out of the
  suggestions by these two rules, and that `length does not fit` stays a mark for every other title.

## New sentences

A UHD sheet where title 7 has the lower picture (every value made up):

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

- The count line, on its own line after the sentence that says where the suggestions start: `1 title looks like a
  special feature and is suggested as not wanted.` or `<n> titles look like special features and are suggested as not
  wanted.` It is left out when no title is left out.
- The row: `not wanted?` in the place of the numbers, then the reason: `smaller picture than the other titles`
  (`picture`), `far less data per minute than the other titles` (`rate`), `the other titles fit TMDb's running times
  without it` (`lengths`). A title whose role stands as not wanted still reads `not wanted`, without the question
  mark.
- No other sentence changes. `Files as:` and its `and <n> more` count wanted lines only, as today.

## Review Focus

1. **A plan title with an `Episode` role and no numbers** goes through rip, inspection, the hold, `status`, `history`
   and the notification of a held job. Nothing may panic, print `episode ` with nothing after it, or file it. Task 4's
   whole job pins it.
2. **A held job from the earlier build.** Its stored plan holds the old suggestions; the sheet is built again from
   the scan, so it must show the new ones with nothing stored changed. Task 2 pins it with a record made by the old
   plan.
3. **Every title left out.** A disc with one real episode and three features must keep the episode: `Height` and
   `Rate` can never mark every title. A unit test in Task 1.
4. **No TMDb, or a season TMDb does not list.** The running-time rule leaves nothing out; the picture rule still
   works. Task 2.
5. **A filed job answered again** (fix-after): a title that stands as an episode or as not wanted is not suggested
   again and is not counted in the count line. Task 3.

## What reading the code found

- `tv::suggest_by_runtime(groups, episodes, start, session) -> Vec<(u32, Vec<u32>)>` gives every title the next free
  episode. Its two callers: `tv::unmapped` (`crates/core/src/plan/tv.rs`) and `review_tv::show_block`
  (`crates/core/src/review_tv.rs`), each after `tv::in_order`.
- The sheet suggests only titles whose plan role does not stand (`review_tv::standing`), so a sheet built by a new
  build shows new suggestions for a job held by an old one.
- `Title::video_height()`, `Title.size` and `Title.seconds` are on `disc::Title`; a `Group`'s first title is its
  representative.
- `review_doc::EpisodeLine { season, episodes, suggested, fits, file }`; `review_tv::row_parts` builds a row;
  `numbers_words` prints `no suggestion` for a line with no numbers.
- `crates/ctl/src/review_cmd/episodes.rs`: `as_shown` gives Enter's answer; `NO_SUGGESTION` is said for a line with
  nothing to show; `NOT_WANTED` is the word a typed `n` sends.
- `lazymkv-dev episode-order` (`crates/dev/src/cmd/episode_order.rs`) reads every disc record through lazymkv's own
  reader and already knows, per suggested group, whether TheDiscDB marks it as an episode with a number.

---

### Task 1: The picture rule, measured and set (sonnet)

**Files:**
- Modify: `crates/core/src/plan/tv.rs`
- Modify: `crates/dev/src/cmd/episode_order.rs`

**Interfaces:**
- Produces: `pub enum LeaveOut { None, Height, Rate, HeightOrRate }` and `pub enum LeftOut { Picture, Rate, Lengths }`
  (both `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`, `snake_case`);
  `pub fn left_out_by_picture(groups: &[&Group], disc: &Disc, rule: LeaveOut) -> Vec<(u32, LeftOut)>` (the
  representatives left out, in the order of `groups`); `pub const LEAVE_OUT: [(DiscFormat, LeaveOut); 3]`;
  `pub fn leave_out(format: DiscFormat) -> LeaveOut`.

- [ ] **Step 1: Failing unit tests** in `plan/tv.rs` for `left_out_by_picture`, each on a made-up disc:
  heights 1080, 2160, 2160, 2160 under `Height` gives the first title as `Picture`; all 1080 gives nothing; one title
  of 2160 and three of 1080 gives the three (the greatest stays); sizes that make rates 2, 10, 11, 12 MB/s under
  `Rate` give the first as `Rate`; rates 6, 10, 11, 12 give nothing (6 is not below half the median 10.5); two titles
  with rates 2 and 12 give the first (the median of two is their mean 7, and 2 is below 3.5); a title with no size is
  never marked by `Rate`, one with no height never by `Height`; `HeightOrRate` marks a title by both as `Picture`;
  `None` gives nothing.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline left_out_by_picture`. Expected: FAIL, not defined.
- [ ] **Step 3:** Implement the two enums and `left_out_by_picture` (LO-R2).
- [ ] **Step 4:** Run the same command. Expected: PASS.
- [ ] **Step 5: The measurement.** `episode-order` prints a second table after the first, counts only:
  `Format | Discs with 1+ episodes | Right, no rule | Height: right, gained, lost | Rate: right, gained, lost |
  Height or rate: right, gained, lost`, one row per format and one for all, as LO-R3 defines the counts, each disc in
  the order `suggest_order` gives its format. Unit tests on made-up records: a disc with a lower-picture feature
  first counts as gained under `Height`; a disc whose lower-picture title is an episode counts as lost.
- [ ] **Step 6:** Run `CARGO run -p lazymkv-dev --locked --offline -- episode-order
  ~/lazymkv-thediscdb-data/data/series` and keep the output in the report. Set `LEAVE_OUT` by LO-R3, with a doc
  comment that names the rule and the notes. A test pins the table against the counts written into the test.
- [ ] **Step 7:** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS. Commit:
  `phase 4: the picture rule for titles that are not episodes, measured`.

### Task 2: Titles left out of the suggestions (opus)

**Files:**
- Modify: `crates/core/src/plan/tv.rs`, `crates/core/src/review_doc.rs`, `crates/core/src/review_tv.rs`

**Interfaces:**
- Consumes: Task 1's `LeaveOut`, `LeftOut`, `left_out_by_picture`, `leave_out`.
- Produces: `pub struct Suggested { pub title: u32, pub episodes: Vec<u32>, pub left_out: Option<LeftOut> }`;
  `pub fn suggest_titles(ordered: &[&Group], disc: &Disc, rule: LeaveOut, episodes: &[TmdbEpisode], start: u32,
  session: Option<&SeasonSession>) -> Vec<Suggested>` (one entry per group, in the order given);
  `EpisodeLine.left_out: Option<LeftOut>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`.

- [ ] **Step 1: Failing unit tests** for `suggest_titles` (lengths in minutes, TMDb's running times in brackets):
  - the read disc's shape with `LeaveOut::None`: titles 35, 42, 33:20, 31 against [42, 33, 31, 34, 37, 31] gives the
    first as `Lengths` and the others episodes 1, 2, 3;
  - the same with `Height` and the first title's picture lower: the first is `Picture`, the others 1, 2, 3;
  - the design's example (44:10, 22:05, 21:40, 22:12, 21:58, 30:02, 27:15 from episode 12, the list of
    `the_sheet_of_an_unknown_tv_disc_is_the_designs_example`) is unchanged: 12-13, 14 to 19, nothing left out;
  - one misfit in the middle (22, 30, 22, 22 against [22, 22, 22, 22]) leaves nothing out;
  - two equal answers (22, 22, 40 against [22, 40, 22]): the second title is left out, the first kept;
  - no TMDb episodes: nothing is left out by lengths, and every kept title takes one episode;
  - a session that holds episodes 1 to 3: the kept titles start at 4 and skip what it holds;
  - with nothing left out, the pairs equal `suggest_by_runtime`'s on six made-up inputs.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline suggest_titles`. Expected: FAIL, not defined.
- [ ] **Step 3:** Implement `suggest_titles` (LO-R4, LO-R5): the picture rule, then a search over keep or leave out
  per title whose kept step is `suggest_by_runtime`'s.
- [ ] **Step 4:** `tv::unmapped` and `review_tv::show_block` call it with `leave_out(disc_format(disc))` (LO-R6,
  LO-R7). Tests: the plan of the read disc's shape holds the feature with no numbers and the evidence sentence; a
  record whose stored plan suggests episodes 1 to 4 (the old build's) gives a document whose lines are `left_out`
  for the feature and 1, 2, 3 (Review Focus 2); a document serialised without `left_out` parses and equals one with
  `None`; a standing episode and a standing not wanted are not suggested again (Review Focus 5).
- [ ] **Step 5:** `CARGO test -p lazymkv-core --locked --offline`, then, with `LAZYMKV_EVIDENCE` set to the evidence
  clone, `CARGO run -p lazymkv-dev --locked --offline -- golden check`. Expected: PASS; a recorded plan that changes
  is named in the report with its change (by slug only) and its golden file is written again only for that. Commit:
  `phase 4: titles left out of the episode suggestions`.

### Task 3: The sheet says it (sonnet)

**Files:**
- Modify: `crates/core/src/review_tv.rs` (and `crates/core/src/review_doc.rs` where the point's sentences are built)

**Interfaces:**
- Consumes: `EpisodeLine.left_out`.
- Produces: the count line and the row of "New sentences".

- [ ] **Step 1: Failing tests:** the sheet of "New sentences" is rendered exactly as shown there; the plural count
  line with two titles; the rows for `rate` and `lengths`; no count line when nothing is left out (the design's
  example renders byte for byte as before); a title that stands as not wanted reads `not wanted`; `Files as:` names
  the first wanted line and counts two more; on a filed job's sheet a standing title is not in the count.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline review_tv`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement the row and the count line.
- [ ] **Step 4:** Run it again, and `CARGO test -p lazymkv-dev --locked --offline sheet`. Expected: PASS. Commit:
  `phase 4: the sheet shows a title suggested as not wanted`.

### Task 4: `lazymkvctl` and whole jobs on stand-ins (opus)

**Files:**
- Modify: `crates/ctl/src/review_cmd/episodes.rs`, `crates/ctl/src/review_cmd/tests.rs`
- Modify: `crates/fake-tools/tests/engine_tv_sheet.rs`, `crates/fake-tools/tests/ctl_engine.rs`
- Create: `corpus/scenarios/tv-unknown-feature/` and `corpus/scenarios/tv-unknown-feature-d2/`, made as
  `tv-unknown-season` and `tv-unknown-season-d2` are: a UHD stand-in with three 2160-line titles and one 1080-line
  title, all of episode length, the 1080-line one first in playlist order; and the season's next disc

**Interfaces:**
- Consumes: the document of Tasks 2 and 3.

- [ ] **Step 1: Failing tests in `ctl`:** Enter on a `left_out` line sends what a typed `n` sends (LO-R8), in the
  request and in the printed one-line form; a typed `1` on it sends episode 1; `NO_SUGGESTION` is still said for a
  line with neither numbers nor `left_out`; the tracks of a title answered this way are not asked.
- [ ] **Step 2:** Run `CARGO test -p lazymkvctl --locked --offline review`. Expected: FAIL on the new tests.
  Implement in `as_shown`. Run again. Expected: PASS.
- [ ] **Step 3: Whole jobs** in `engine_tv_sheet.rs` on the new scenario: the disc is ripped (four titles) and held
  for `tv_unmapped`; `status` and the held notification read as for any held TV job and name no episode for the
  feature (Review Focus 1); the document has the feature `left_out: "picture"` and episodes 1, 2, 3; the answers
  Enter gives file three episodes as `S01E01` to `S01E03` under the Shows folder and no fourth file; the stored
  session holds episodes 1 to 3; a second disc of the season then starts at episode 4; typing `4` on the feature's
  line files it as episode 4. In `ctl_engine.rs`: one guided run over the test pipe with Enter on every line.
- [ ] **Step 4:** The whole run of "Global Constraints". Expected: PASS, with the count of tests in the report.
  Raise `ffmpeg.yml`'s count if a counted suite grew. Commit: `phase 4: whole jobs with a title suggested as not
  wanted`.

### Task 5: Notes, the design, and the close (controller; sonnet for the documents)

**Files:**
- Create: `docs/phase4/titles-left-out.md`
- Modify: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (part 8.3 "Marks", part 17's Z4-5; LO-R9),
  `docs/phase4/tv-on-the-sheet.md` (the records of question 6, and a pointer from "Known limits"), `README.md` if a
  row names the suggestions

- [ ] **Step 1:** The notes: why (the owner's reading, by shape), the measurement's table and the form set per
  format, the two rules in plain words, the sheet before and after, the rulings LO-R1 to LO-R9 and the execution
  rulings, the tests, the known limits (a feature with the episodes' picture and uniform running times is not
  caught; the owner types `n`, and the lines after it still need their numbers), and what pull request 4 takes.
- [ ] **Step 2:** A fact check of the notes against the code and the reports by a fresh reader (sonnet).
- [ ] **Step 3:** The whole-branch review (opus), its one fix wave, the whole run again.
- [ ] **Step 4: Stop A.** Ask the owner for the word to push and open the pull request. CI's counts go into the
  pull request's text and the notes.
- [ ] **Step 5: Stop B** (question 4). On the owner's word: the pull request's release zip is installed on the mini
  PC as `docs/phase3/engine-start.md` describes, the owner opens the held job's sheet again with the helper, and
  says what reads wrong. A correction is its own commit with tests. The sheet's text stays private; the notes record
  that it was read and what changed. The mini PC is shared with the agent-mode session: it is asked first.

## Not in this plan

- Suggestions that move up after a typed `n` (question 5).
- Leaving a title out of the rip. Every episode-length title is still ripped.
- A rule for DVDs, unless Task 1's counts set one.
- Dialogue matching (the design's later-features list).
