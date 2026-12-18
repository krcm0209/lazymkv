# Phase 4 Pull Request 4: Cuts and Leftovers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A pair of cuts that nothing names costs the owner one typed name; a disc of three feature-length titles
whose name finds one fitting film is planned as a film; and a TV disc that had to be copied whole can be answered,
extracted and filed.

**Architecture:** Three changes that share no rule. (1) `core` adds a proposal to a film's titles point in the review
document, from TMDb's running time, and `lazymkvctl` makes Enter take it. (2) `core`'s planner gains a third source of
the disc's kind, one TMDb match that fits, with a record in the plan of whether the match could be read, which a
replay follows. (3) The sheet of a job held after its copy is built by the kind of its identity, so a show gets
episode lines over the copy's titles, and the engine and `lazymkvctl` take its answers as they take a film's. The
reducer gains no state and no row.

**Tech Stack:** Rust (the workspace toolchain, `serde`), the stand-in tools of `crates/fake-tools`, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), parts 9, 10 (source 3), 11, 12, 13,
15 and the calls Z4-10, Z4-13, Z4-20, Z4-33, Z4-34. Beside it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md`
("the spec"), sections 8.2 and 8.4 as amended; `docs/phase3/whole-disc-copy.md` (copy mode, rulings T36-R8 to R10,
R20, R25, R28); `docs/phase4/tv-on-the-sheet.md` (T43-R11, T43-E49, T43-E55) and `docs/phase4/titles-left-out.md`.

This is the design's pull request 4 (part 14, item 4). Pull request 5 is the acceptance on real discs.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is `env CI=1 CARGO test --workspace
  --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge --test-threads=2`, with
  `LAZYMKV_EVIDENCE` set to the evidence clone. The Mac has no clippy and no rustfmt, and no workflow runs either
  (LO-E21). Lines are at most 120 columns.
- No new crate: `Cargo.lock` does not change.
- Nothing is pushed, no pull request is opened and nothing is installed or started on the mini PC without the
  owner's word.
- Commits are made as the owner, signed through the global git config, with no agent attribution line of any kind,
  never with `--no-gpg-sign` or `--no-verify`. `scripts/phase0/check-names.sh` exits 0 before every commit. The
  controller makes every commit; an implementer never commits.
- The repository is public: no title of the owner's discs, no job ID, fingerprint, host, share or user name and no
  subtitle text in any file. Every value in a test, a scenario or a document is made up. No absolute home path.
- The review document stays `lazymkv review document v3` and the protocol stays at `v` 1 (Z4-26): a new key is
  optional, is left out when empty, and a document without it reads as before.
- A job folder, a `state.json`, a remembered file and a `review.json` written before this pull request still load.
- `core` stays pure. Planning never waits for a lookup.
- A path in a test is joined part by part, never as one string with `/` in it (Windows prints `\`).
- A test added to `crates/fake-tools/tests/layer2.rs` raises the count in `.github/workflows/ffmpeg.yml`.
- No whole test run while an implementer edits the tree.
- No Mermaid diagrams.

## Questions for the owner

Each has a recommendation; "Yes, as recommended" takes all three.

1. **The words** on the sheet and in the questions are those of "New sentences" below. The design's `[Enter = film]`
   is written `[Enter = f]`, since every question of the sheet names Enter's letter. *Recommended: as written; you
   read them on a stand-in's sheet before the pull request is marked ready, and a correction is its own commit.*
2. **A copied TV disc: a title you do not answer is not wanted** and is not extracted, as on a copied film
   (T36-R9). The copy's list can hold dozens of short clips, and asking a number or `n` for each would be the
   other choice (T43-E55's rule at the gate). *Recommended: not wanted.*
3. **Suggestions that move up after you type `n`** on a TV line were left for this pull request to take up or
   leave (`docs/phase4/titles-left-out.md`, question 5). It needs the sheet asked again from the engine after
   each `n`. *Recommended: later, not in this pull request, which then holds exactly the design's three parts.*

## This plan's rulings

Cuts (design part 9):

- **T44-R1. Where.** The proposal is made on a film's sheet (`review_tv::sheet_kind` is a film) of a job held at
  the gate. Not at a hold after the copy, where nothing is ripped, and not on a filed job, whose roles stand.
- **T44-R2. "No settled role"** is a ripped title whose title item stands as `feature` or `episode` (a TV plan
  answered as a film, design part 8.4). A named cut and a title not wanted are settled. The proposal needs two or
  more such titles and a titles point that takes answers. The three reasons the design names are the ones that
  leave two titles standing as the film; the count is what is tested.
- **T44-R3. The running time** is `TmdbRecord.runtime` of the record in the builder's hands, only when that record
  is the film the sheet is built for (`with.identity`, else the plan's identity). Any other record gives nothing.
- **T44-R4. The difference** is on every unsettled title that has a length: its seconds less TMDb's minutes times
  60, rounded to the nearest whole minute. "Fits" is `lookup::within(seconds, minutes * 60,
  MOVIE_RUNTIME_TOLERANCE)`, on the seconds, not on the rounded minutes.
- **T44-R5. The proposal.** When every unsettled title has a length and exactly one fits: that title is proposed
  as `feature`, every other unsettled title as `cut`. Otherwise nothing is proposed and the differences stay.
- **T44-R6. In the document** a title item gains two optional keys: `proposed` (`"feature"` or `"cut"`) and
  `tmdb_diff` (`{"minutes": 9, "tmdb_minutes": 119}`, `minutes` signed). `check` never reads them.
- **T44-R7. Enter** on a title's question gives the proposal when the item has one: `feature` is sent as an
  explicit word, also where the title already stands as the film (Z4-13); `cut` asks the name at once. The name
  prompt, for a proposed cut and for a typed `c` alike, gives two examples, and Enter on an empty name goes back
  to the title's question. The one-line form sends only the words given: `--answer` takes no proposal by itself.
- **T44-R8. No name is proposed** (Y4-3), and two titles are never proposed as one file: one film, and cuts whose
  names the owner types, which `check` refuses when they repeat.

The kind (design part 10, source 3):

- **T44-R9. The new source** is `KindSource::TmdbMatch`, written `tmdb_match`, after `discdb`. It is the source
  whenever it gives the kind, also where structure would have said the same (the design: "the kind's source names
  the TMDb match when it was used"). Such a plan changes in `kind_source` and one evidence sentence only.
- **T44-R10. When it is read.** No kind from the owner; TheDiscDB answered and has no record of the disc; no
  lookup is pending (`discdb_pending` and `tmdb_pending` are both false); the search on the disc's name leaves
  exactly one plausible result, by the rule the identification uses (ruling H1's tagged name included); and that
  result's record is in hand.
- **T44-R11. "Fits".** A film: some candidate group (`kind::groups`, every group) lasts within 3% of the record's
  running time. A show: `lookup::tv_runtime_ok` over the episode-length groups that are no play-all, against the
  record's episode running times for the season in the disc's name, or the whole show's when it has none.
- **T44-R12. The record in the plan (Z4-33).** `PlanEvidence.kind_lookup_pending` is true, with one evidence
  sentence, when the owner gave no kind, no TheDiscDB record is in hand and a lookup was pending, so the match
  could not be read. A replay that is told so (`LookupInputs.kind_match_closed`) reads no match either and sets
  the mark again. A plan made again from an earlier plan follows the earlier plan's mark. The mark is not written
  when false, so a plan document without it is unchanged and an older `state.json` reads.
- **T44-R13. The hold (Z4-34).** Where the match gives a film and `disc_kind` without it gives TV, or spec 8.3's
  rule 3.1 finds its play-all, the film's plan is held with `MoviePlan::hold_ambiguous`: title confidence at most
  0.60 and `title_ambiguous`, whatever rule chose the titles. Rule 3.1 does not turn the disc to TV: rule 3 runs
  without it, as for the owner's film, and rule 3.5's hold still applies.
- **T44-R14. The match gives a show** and structure a film: the plan is spec 8.5's unmapped plan, held with
  `tv_unmapped` as built.
- **T44-R15. The replay** is told by a new option, `--planned FILE`, a job's `state.json`: `lazymkv-dev plan` and
  `decide` read the plan's mark from it. The engine's relay and its own plan made again pass it whenever the job
  has a plan, with or without answers. `--again` keeps its meaning.

A TV plan in whole-disc copy mode (design part 11):

- **T44-R16. The sheet's kind** at a hold after the copy is `review_tv::sheet_kind`'s, as at the gate. A show, or
  a TV plan with no identity, gets a show's sheet; a film gets the film's sheet of pull request 6 of phase 3,
  whatever the plan's kind was. T43-E49 is lifted: the document has a show, the identity point takes an answer,
  and the sheet is asked in the design's two steps.
- **T44-R17. Nothing stands** at a hold after the copy: the not-wanted role `plan::offering` gives is no answer.
  Every offered title has an episode item and a line.
- **T44-R18. The suggestions** go to the offered titles that the copy's scan holds, that pass spec 8.2's
  candidate filter, and whose group is of episode length. No play-all is dropped here: a TV plan has no title
  exactly when each episode-length group was dropped as one, so they are what is left to suggest. The order, the
  start, the picture rule and the running-time rule are `tv::suggest_titles`'s, as at the gate.
- **T44-R19. A title the answers do not name is not wanted** (question 2), and `lazymkvctl` sends an explicit
  word for every line it asked: the line as shown, or not wanted for a line that shows nothing.
- **T44-R20. `check`** on a show's sheet after the copy refuses, in this order: a track or collision answer
  (sentence 15), no title answer (sentence 11), then what `review_tv::check_episodes` refuses at the gate, with a
  title the sheet does not offer (sentence 21), a title the copy does not hold (sentence 13) and answers that
  want no title (sentence 12) in the place of its "did not rip" and "every title needs a line" refusals.
- **T44-R21. The questions** at a show's copy hold: the show, the season, each title's line. No track is asked
  and there is no last question, as on a copied film (T36-R10): the answers are sent after the last line.
- **T44-R22. To play.** Each row is followed by its file of the copy to play, as on a copied film. The show
  block names no folder.
- **T44-R23. After the approval** nothing is new: the plan is made again from the saved answers (T36-R28), only
  the titles given a role are extracted (T36-R29), and the file phase, the gate, the session and filing take
  them as ripped titles.
- **T44-R24. A DVD** is still never copied (T36-R25): a TV plan with no title on a DVD fails with sentence 22.

## New sentences

Every value is made up. A held film with two rivals, one of which fits TMDb's 119 minutes:

```
1. Titles: lazymkv cannot tell which title on the disc is the film.
   Several titles look alike, or the likeliest one runs far from the film's length.
   Titles t00-00800 and t01-00801 would be filed as one file.
   Say which is the film, name the other as a cut, or mark it not wanted.
   TMDb gives this film 119 min. Title t00-00800 fits it and is suggested as the film; each other title is
   suggested as a named cut, and you type its name.

   title t00-00800   1:59:10   24 chapters   40.0 GB   the film?       the length TMDb gives
   To watch: S:\staging\job-1\rip\t00-00800\title.mkv
   title t01-00801   2:08:00   24 chapters   43.0 GB   a named cut?    9 min longer than TMDb's 119 min
   To watch: S:\staging\job-1\rip\t01-00801\title.mkv

   As it stands: title t00-00800 the film, title t01-00801 the film.
```

- The sentence after the point's own: as above when one title fits; `TMDb gives this film 119 min. No title fits
  it, so nothing is suggested.`; `TMDb gives this film 119 min. 2 titles fit it, so nothing is suggested.`; with a
  title that has no length, `TMDb gives this film 119 min. A title has no length, so nothing is suggested.`
- The row: the role as it stands, or `the film?` and `a named cut?` for a proposal, then the difference: `the
  length TMDb gives` (0 minutes), `9 min longer than TMDb's 119 min`, `3 min shorter than TMDb's 119 min`.
- The question: `title t01-00801 is:  f the film   c a named cut   n not wanted     [Enter = c]`.
- The name prompt: `Name of this cut, 1 to 32 characters, for example Extended Cut or Director's Cut. Enter goes
  back:`

A show held after its copy:

- Sentence 16 for a show: `The disc was copied whole. Say which titles are episodes. Nothing is extracted until
  you do. Each title names a file of the copy to play.`
- Sentence 20 for a show: `Not answered: which titles are episodes. Nothing is extracted until one is answered.`
- Under the lines: `Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for
  two   s2e5 for another season   n not wanted`

Evidence sentences of the plan (in `job.log` and `lazymkvctl plan`, not on the sheet): `the disc is a movie: one
TMDb match fits (phase 4 design, part 10)`; `the kind's TMDb match could not be read: a lookup was pending when
the plan was made (phase 4 design, part 10)`; `the TMDb match makes the disc a film where structure, the name or a
play-all would have made it TV, so the plan is held at 0.60 for review (phase 4 design, part 10)`.

## Review Focus

1. **A record that is not the sheet's film.** After an identity answer the builder may hold the earlier record,
   or a show's. No proposal and no difference may come from it. Task 1.
2. **A title with no length** among the unsettled titles: nothing is proposed, nothing panics. Task 1.
3. **An answer that arrives after the plan.** The kind must not change at the refresh, at a plan made again or in
   a replay, and `compare-job` must find no difference. Tasks 4 and 5.
4. **A job planned by the earlier build.** Its `state.json` has no mark and no `tmdb_match`; it loads, and its
   plan made again keeps its kind. Task 4.
5. **A restart between the answers at a show's copy hold and the extraction.** The saved episode answers are read
   back by the strict reader and only the answered titles are extracted. Task 8.
6. **A copy's list of many short titles.** Menu loops and clips are offered but never suggested, and a title the
   copy's scan lacks takes no episode. Task 7.

## What reading the code found

- A film's titles point is built in `review_doc::build`: `title_item(key, scanned, staged, &role)` per title, the
  point's sentence by `point_sentence(kind, reasons, extra)`. `DocInputs.tmdb` is the record; `TmdbRecord.runtime`
  is in minutes. `Item` has no Enter field: `asked()` works the letter out from `stands`. The film document's key
  lists are pinned by `a_film_document_is_as_before_but_for_its_format` and by
  `crates/core/tests/fixtures/review-doc-gate.json`.
- In `lazymkvctl`, `guided()` takes Enter as `item.stands` and sends a word only when it differs; `ask_cut_name`
  loops on `CUT_NAME`. `review_doc::answers_of` gives every title a role once one is named.
- `kind::disc_kind(owner, discdb, groups, name)` has two callers: `plan::plan` and
  `subtitle/labels/row14.rs`. `KindSource` is matched whole in `kind.rs` (`ALL`, `as_str`) and in
  `plan::kind_source_words`. Rule 3.1's branch for the owner's film is in `plan::plan`.
- `LookupInputs` (`lookup/mod.rs`) derives `Default`; `PlanInputs`, `Plan` and `PlanEvidence` do not, and have no
  serde defaults. "TheDiscDB has no record" is both records `None` with `discdb_pending` false. The name's
  plausible results come from the private `plausible_by_name`. `tmdb_pending` stays true while a season is owed.
- `refresh_identity` and `made_again` keep the plan's kind. A replay with no answers plans afresh from the
  answers saved by then, and nothing tells it what was in hand: `replay_options` (`file_phase.rs`) and the
  relay's `child_words` pass `state.json` as `--again` only beside answers.
- `review_doc::after_copy` reads `plan.kind`, gives a TV plan no item and `show: None`. `review_tv::show_block`
  suggests only titles that do not stand, and `standing` counts `NotWanted`. `naming_every_title` and `check`
  branch on `doc.show` before the copy rules. `plan::mode` puts a TV plan in copy mode only with no title.
- `owner::approval`'s branch for a hold after the copy builds `local_doc` from `doc_facts(job, answered_with(..))`
  and runs `check`; `record_source` and `take_approval` then fetch and save as at the gate.
  `review_build::read_evidence` returns early at a copy hold.
- In `lazymkvctl`, `settle_the_sheet` returns at once for a job held after its copy, and `guided_show` asks
  tracks and the last question.
- A scenario is folders copied over each other (`Harness::new`); `http.json` serves each address's answers in
  order, and `{"error":"timeout"}` makes one late. `movie-direct-rivals` holds two titles of one length, both
  within 3% of its film's 119 minutes. No scenario has three feature-length titles of one length, and none gives
  a TV plan with no title.

---

### Task 0: The start (controller)

- [ ] **Step 1:** The baseline whole run on the branch's first commit. Its count goes into the ledger.
- [ ] **Step 2:** The planner's "before": the base's `lazymkv-dev` built from `git archive` of main, run over
  every scenario scan and, with `LAZYMKV_EVIDENCE`, every recording, one saved plan per input, outside the
  repository (the method of pull request 2's `plan-diff.sh`).

### Task 1: The proposal in the review document (opus)

**Files:**
- Create: `crates/core/src/review_cuts.rs`, `crates/core/tests/fixtures/review-doc-proposal.json`
- Modify: `crates/core/src/review_doc.rs`, `crates/core/src/lib.rs`
- Modify: `crates/ctl/src/review_cmd/tests.rs` (only where an `Item` is built by hand)

**Interfaces:**
- Produces: `pub struct TmdbDiff { pub minutes: i64, pub tmdb_minutes: u32 }` (`Clone, Debug, PartialEq, Eq,
  Serialize, Deserialize`); `Item.proposed: Option<String>` and `Item.tmdb_diff: Option<TmdbDiff>`, each
  `#[serde(default, skip_serializing_if = "Option::is_none")]`;
  `pub(crate) fn propose(titles: &mut [DocTitle], runtime_min: u32) -> Option<String>` in `review_cuts.rs` (it
  fills the two keys and gives the sentence for the point, None with fewer than two unsettled titles);
  `pub fn diff_words(diff: &TmdbDiff) -> String`; `review_doc::question` names the proposal's letter.

- [ ] **Step 1: Failing tests** in `review_cuts.rs` and `review_doc.rs`, on `rival_disc()` and `rivals()` with a
  film's record (lengths 1:58:42 and 1:40:00):
  - runtime 119: the first item has `proposed` `feature` and `tmdb_diff` `{0, 119}`, the second `cut` and
    `{-19, 119}`; the point's sentence ends with the one-fit sentence;
  - runtime 109 (neither fits): no `proposed`, both differences, the no-fit sentence;
  - two titles of 1:58:42 and 1:59:30 with runtime 119: no `proposed`, the 2-titles sentence;
  - no record, a show's record, a film's record of another ID than the sheet's, and a record with no runtime:
    the document equals the one built today, byte for byte (Review Focus 1);
  - a title with no length: the no-length sentence, a difference on the other only (Review Focus 2);
  - one title standing as the film beside a named cut and a title not wanted: nothing;
  - a TV plan's sheet built `with` a film identity, three titles standing as `episode`, one fits: proposals;
  - held after the copy, and filed: nothing;
  - `question` of a proposed cut ends `[Enter = c]`, of a proposed film `[Enter = f]`;
  - `render` of the first case is "New sentences"' block, and of a sheet with no proposal is as before;
  - a document serialised without the two keys parses, and `a_film_document_is_as_before_but_for_its_format` and
    the fixture test pass unchanged;
  - the first case's document equals the new fixture `crates/core/tests/fixtures/review-doc-proposal.json`, read
    by the test that reads `review-doc-gate.json` (design part 15.1).
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline review_`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R1 to R6 and R8: `propose` is called from `build`'s film branch at a gate hold
  when T44-R3 gives a running time; the rows and the question follow "New sentences".
- [ ] **Step 4:** `CARGO test -p lazymkv-core -p lazymkv-ctl -p lazymkv-dev --locked --offline`. Expected: PASS.
  Commit: `phase 4: a held film's titles point proposes the film from TMDb's running time`.

### Task 2: Enter takes what the line shows (sonnet)

**Files:**
- Modify: `crates/ctl/src/review_cmd/guided.rs`, `crates/ctl/src/review_cmd/mod.rs`,
  `crates/ctl/src/review_cmd/tests.rs`

**Interfaces:**
- Consumes: `Item.proposed`, `review_doc::question`.
- Produces: `CUT_NAME` with "New sentences"' words; Enter by T44-R7.

- [ ] **Step 1: Failing tests** with `review(..)` and a `titles_doc` whose items carry proposals:
  - input `\n\nExtended Cut\ny\n`: the request's roles are `feature` for the first title and the cut `Extended
    Cut` for the second, and the printed one-line form names both titles;
  - Enter, Enter, an empty name, then `n`, `y`: `feature` and `not_wanted`, and the title's question is printed
    twice;
  - a typed `c` on an item with no proposal, an empty name: the question is asked again;
  - an item with no `proposed`: Enter keeps what stands and sends no word for it, as today;
  - `--answer` with one title's cut and `--yes` on a document with proposals sends that cut and the other
    title's standing role, nothing from `proposed`;
  - the one-line form printed by the first case, given back word for word as `--answer` values with `--yes`,
    sends the same request.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-ctl --locked --offline review`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R7 in `guided` and `ask_item_as`; update the tests that pin `CUT_NAME`'s words.
- [ ] **Step 4:** Run it again. Expected: PASS. Commit: `phase 4: Enter takes a proposed film or cut in
  lazymkvctl review`.

### Task 3: Two unnamed rivals, whole (opus)

**Files:**
- Create: `corpus/scenarios/movie-direct-rivals-longer/` (over `movie-direct` and `movie-direct-rivals`: the
  second title 2:08:00, both ripped, their stand-in answers)
- Modify: `crates/fake-tools/tests/engine_unsure.rs`, `crates/fake-tools/tests/ctl_engine.rs`

- [ ] **Step 1: Whole jobs.** In `engine_unsure.rs`: the disc is ripped twice and held; the document's first
  title item is proposed `feature`, the second `cut` with `tmdb_diff` 9 against 119; an approval naming the film
  and the cut `Extended Cut` files two files under one film folder, one with `Theatrical Cut` and one with
  `Extended Cut` in its name, and the remembered file holds both roles. In `ctl_engine.rs`: one guided run over
  the test pipe with Enter, Enter, the typed name and `y`, ending in the same two files.
- [ ] **Step 2:** `CARGO test -p fake-tools --locked --offline --test engine_unsure --test ctl_engine --
  --test-threads=2`. Expected: PASS. Commit: `phase 4: two unnamed rivals are proposed, named and filed`.

### Task 4: The kind's third source (opus)

**Files:**
- Modify: `crates/core/src/plan/kind.rs`, `crates/core/src/plan/mod.rs`, `crates/core/src/lookup/mod.rs`,
  `crates/core/src/subtitle/labels/row14.rs`

**Interfaces:**
- Produces: `KindSource::TmdbMatch` (`tmdb_match`; `ALL` has seven);
  `pub fn disc_kind(owner: Option<TmdbKind>, discdb: Option<&DiscDbRecord>, tmdb_match: Option<TmdbKind>, groups:
  &[Group], name: Option<&DiscName>) -> (Kind, KindSource)`;
  `pub enum KindMatch { Fits(TmdbKind), Pending, No }` and `pub fn kind_match(inputs: &LookupInputs<'_>,
  group_seconds: &[u32], episode_seconds: &[u32], evidence: &mut Vec<String>) -> KindMatch` in `lookup`
  (`Pending` when TheDiscDB has no record in hand and a lookup is pending or `kind_match_closed` is set; it is
  not called with an owner's kind);
  `LookupInputs.kind_match_closed: bool`;
  `PlanEvidence.kind_lookup_pending: bool` with `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`;
  `pub const KIND_LOOKUP_PENDING: &str` and `pub const HELD_BY_TMDB_MATCH: &str`, the two evidence sentences.

- [ ] **Step 1: Failing tests** in `plan/mod.rs` on made-up discs (`made_disc`, `searched`), TheDiscDB answered
  with no record unless said:
  - three groups of 100, 101 and 102 minutes, one plausible film of 101: `(Movie, TmdbMatch)`, title confidence
    0.60, `title_ambiguous`, Direct mode, three titles;
  - the design's 100, 101 and 115 minutes with a film of 115: held the same way;
  - one title of 119 minutes and a film of 119: `(Movie, TmdbMatch)`, and titles, confidences, reviews and mode
    equal to the plan with `kind_match_closed`;
  - two episode-length titles of 50 and 55 minutes, their play-all of 105 and a film of 105 (structure alone
    does not say TV, rule 3.1 would): `(Movie, TmdbMatch)`, held, and rule 3 ran without 3.1;
  - one title of 100 minutes and one plausible show whose episodes run 100: an unmapped TV plan with
    `tv_unmapped` (the tests `a_search_identity_of_the_other_kind_than_the_planned_disc_is_held` and
    `firefly_disc_1_without_thediscdb_and_a_tv_search_identity_is_held` are rewritten to this);
  - closed, with the plan as today: a TheDiscDB record in hand; two plausible results; a film whose running time
    no group fits; a show's record with no episode running time; a generic name; an owner's kind;
  - `discdb_pending`, or `tmdb_pending` with the record missing: the kind is structure's,
    `kind_lookup_pending` is true and the sentence is there; the same inputs with nothing pending and the record
    in hand but `kind_match_closed` give the same kind and the mark (Review Focus 3);
  - `refresh_identity` of that plan with the record in hand keeps the kind, the source and the mark;
  - a plan made again from an earlier plan that has the mark reads no match, and one from an earlier plan built
    by today's code (no mark, source `structure`) keeps its kind (Review Focus 4);
  - a `Plan` serialised by today's code parses, and a plan with the mark false serialises without the key.
  In `kind.rs`: `disc_kind`'s order with the new argument, and the spelling test with seven sources.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline plan::`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R9 to R14. `tv::without_play_all` moves above the kind, so the episode-length
  groups are in hand for `kind_match`. The forced hold is put on the film's plan before the titles are taken
  from it. `kind_match` is closed when `inputs.earlier` has the mark.
- [ ] **Step 4:** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`, then the whole of `fake-tools`
  (`CARGO test -p fake-tools --locked --offline -- --skip real_mkvmerge --test-threads=2`), since `movie-direct`
  (one plausible film, its record in hand, no TheDiscDB record) now plans with `tmdb_match`. Expected: PASS but
  for tests that pin `"kind_source": "default"` or its sentence on a plan the match now decides; each is listed
  in the report with its reason and its expectation changed to `tmdb_match` only where T44-R9 says so. A test
  whose kind, titles or hold changed is not edited: it is reported. Commit: `phase 4: one fitting TMDb match
  gives the disc's kind`.

### Task 5: A replay follows the plan's record (sonnet)

**Files:**
- Modify: `crates/dev/src/cmd/plan.rs` (and where `decide` reads the plan's options), `crates/dev/src/lib.rs`
  (the usage text), `crates/engine/src/file_phase.rs` (`replay_options`), `crates/engine/src/relay.rs`
- Modify: `crates/fake-tools/tests/compare_job.rs`

**Interfaces:**
- Consumes: `LookupInputs.kind_match_closed`, `PlanEvidence.kind_lookup_pending`.
- Produces: `PlanOptions.planned: Option<PathBuf>` and the option `--planned FILE` of `plan` and `decide`;
  `replay_options(..).planned`; the relay's `--planned` flag after `--again`.

- [ ] **Step 1: Failing tests.** `dev`: `plan` with `--planned` of a `state.json` whose plan has the mark, and a
  search and record that would fit, gives structure's kind and the mark; without `--planned`, the match; a file
  that does not read is refused with exit 2, as `--again`'s is. `relay.rs`: `child_words` of a job with a
  `state.json` and no `review.json` ends its replay flags with `--planned`; with a `review.json`, `--again` then
  `--planned`. `compare_job.rs`: a whole job on `movie-direct` whose TMDb record answers late
  (`scan_waits_for_lookups(false)` and a first answer that times out) is planned with the mark, and
  `compare-job` on its saved `lazymkvctl plan` and `decide` output finds no difference.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-dev -p lazymkv-engine --locked --offline plan relay`. Expected: FAIL.
- [ ] **Step 3:** Implement T44-R15, following `--sessions`' path through the same four places.
- [ ] **Step 4:** Run them and `--test compare_job` of `fake-tools`. Expected: PASS. Commit: `phase 4:
  a replay follows the plan's record of the kind's lookup`.

### Task 6: Three alike titles and one film, whole (opus)

**Files:**
- Create: `corpus/scenarios/movie-direct-three-alike/` (over `movie-direct`: three titles of 1:57:10, 1:58:10 and
  1:59:10 with their own segment maps, each within 3% of 119 minutes and none over the 120 minutes an episode
  may run, three rips and their stand-in answers; the name's search, the film's
  record of 119 minutes and TheDiscDB's 404 are `movie-direct`'s)
- Modify: `crates/fake-tools/tests/engine_unsure.rs`

- [ ] **Step 1: Whole job.** The plan is `(movie, tmdb_match)`, held at 0.60 with `title_ambiguous`, and all three
  titles are ripped; the sheet is a film's, with three differences and no proposal (all three fit); an approval
  naming the second title the film and the others not wanted files one film under the Movies folder. A second
  test with the late record of Task 5: the plan is TV by structure with the mark, the job is held with
  `tv_unmapped`, and answering it as a film (design part 8.4) files the same film.
- [ ] **Step 2:** `CARGO test -p fake-tools --locked --offline --test engine_unsure -- --test-threads=2`.
  Expected: PASS. Commit: `phase 4: three alike titles and one fitting film plan as a film`.

### Task 7: The sheet of a show held after its copy (opus)

**Files:**
- Modify: `crates/core/src/review_doc.rs`, `crates/core/src/review_tv.rs`

**Interfaces:**
- Produces: `after_copy` builds by `sheet_kind`; `pub(crate) fn show_block_after_copy(inputs: &DocInputs<'_>,
  plan: &Plan) -> (DocShow, BTreeMap<String, EpisodeLine>)` in `review_tv.rs`; `pub const COPIED_WHOLE_SHOW:
  &str`; `check` and `naming_every_title` by T44-R19 and R20; `render` and `review_tv::episode_row` by T44-R22.

- [ ] **Step 1: Failing tests** on a made-up record held after its copy: a TV plan with no title, offered nine
  titles (three of 22:00 that are each two clips, six clips of 11:00), one clip with no `copy_index`:
  - the document has `tv: true`, a `show`, an answerable identity point and titles point, one episode item per
    offered title, sentence 16's show form, and `play_from` None;
  - with the show's record and season 1: the three 22-minute titles are suggested episodes 1, 2, 3 in the
    format's order, the clips have empty lines, and a menu loop of 20 minutes among the offered is not suggested
    (Review Focus 6); a stored session that holds episodes 1 to 3 starts them at 4;
  - with no identity: lines with lengths only;
  - built `with` a film identity: the film's copy sheet of today; and a film's copy plan built `with` a show:
    a show's sheet over the plan's offered titles;
  - `check`: episode answers for two titles pass; a track answer, no title answer, a title not offered, the
    title the copy lacks, every title not wanted, two titles for one episode, a film role beside an episode
    role and a wanted title with no season are each refused with their sentence (T44-R20);
  - `naming_every_title` gives every unnamed title not wanted, sorted by title;
  - `render` shows each row with its `To play:` line and the new line under the rows;
  - `a_tv_plan_held_after_its_copy_cannot_be_answered_yet` is rewritten to "can be answered".
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core --locked --offline review_`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R16 to R20 and R22.
- [ ] **Step 4:** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS. Commit:
  `phase 4: a show held after its copy has a sheet with episode lines`.

### Task 8: The engine takes a copied show's answers, whole (opus)

**Files:**
- Create: `corpus/scenarios/tv-copy-plan/` (a Blu-ray scan of Task 7's shape, a name that finds one made-up
  show whose episodes run 22 minutes, its TMDb answers, TheDiscDB's 404) and `corpus/scenarios/tv-copy/` (the
  copy's output and scan, the extraction and probe answers of three titles), stacked as `movie-direct-copy` is;
  `corpus/scenarios/tv-copy-dvd/` (the same plan on a DVD scan)
- Modify: `crates/engine/src/review_build.rs`, `crates/engine/src/owner.rs`, `crates/engine/src/owner/tests.rs`,
  `crates/fake-tools/tests/engine_copy.rs`

**Interfaces:**
- Consumes: Task 7's document.
- Produces: the three scenarios; no new IPC key.

- [ ] **Step 1: Failing tests.** In `owner/tests.rs`, or in `engine_copy.rs` where the stand-in tools are needed:
  a `review` request with an identity and a season for a job held after its copy gives the show's sheet, built
  with the stored sessions and the fetched record; an approval with a show, a season and two episode answers is
  checked against that sheet, fetches the show's record when it is not in hand, is refused with nothing saved
  when TMDb does not answer, and saves a `review.json` in which every other offered title is not wanted.
  Whole jobs in `engine_copy.rs`: the plan is TV with no title and in copy mode; the disc is copied, ejected and
  held after the copy; the document suggests episodes 1 to 3; an approval with the show, season 1 and the three
  suggestions extracts exactly three titles, files `S01E01` to `S01E03` under the Shows folder and stores the
  session with three episodes; the clips are never extracted. The engine stopped and started between the
  approval and the extraction extracts the same three (Review Focus 5). The same job answered as a film at the
  copy hold extracts and files one film. On the DVD scan the job fails with sentence 22 and the disc is left in
  (T44-R24).
- [ ] **Step 2:** Run `CARGO test -p lazymkv-engine --locked --offline review` and `CARGO test -p fake-tools
  --locked --offline --test engine_copy -- --test-threads=2`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R19 and R23 in the engine: `read_evidence` gives a copy hold's sheet its sessions
  and its record; `approval`'s after-copy branch checks a show's answers against the show's sheet.
- [ ] **Step 4:** Run them again. Expected: PASS. Commit: `phase 4: a TV disc copied whole is answered, extracted
  and filed`.

### Task 9: lazymkvctl asks a copied show's questions (sonnet)

**Files:**
- Modify: `crates/ctl/src/review_cmd/episodes.rs`, `crates/ctl/src/review_cmd/guided.rs`,
  `crates/ctl/src/review_cmd/mod.rs`, `crates/ctl/src/review_cmd/tests.rs`,
  `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Consumes: Task 7's document, Task 8's scenarios.
- Produces: `NO_EPISODE_ANSWERED` (sentence 20's show form) in `lazymkvctl`.

- [ ] **Step 1: Failing tests** in `review_cmd/tests.rs`: at a show's copy hold the show and the season are asked
  and the sheet is asked again; Enter on a suggested line sends its episode, Enter on an empty line sends not
  wanted, no track and no last question is asked, the request is `approve` and the last line is `EXTRACTED`;
  every line answered `n` prints `NO_EPISODE_ANSWERED` and sends nothing; a film picked at the identity question
  leads to the film's copy questions. `a_tv_row_after_the_copy_asks_no_season` is rewritten. In `ctl_engine.rs`:
  one guided run over the test pipe on `tv-copy`, Enter on every line, ending in Task 8's three files.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-ctl --locked --offline review`. Expected: FAIL on the new tests.
- [ ] **Step 3:** Implement T44-R21: `settle_the_sheet` no longer returns early at a copy hold; `guided_show`
  skips the tracks and the last question there and sends an explicit word for every asked line (T44-R19).
- [ ] **Step 4:** Run it and `CARGO test -p fake-tools --locked --offline --test ctl_engine -- --test-threads=2`.
  Expected: PASS. Commit: `phase 4: a copied show is answered from lazymkvctl review`.

### Task 10: The plans that changed, the notes and the close (controller; sonnet for the documents)

**Files:**
- Create: `docs/phase4/cuts-and-leftovers.md`
- Modify: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (an "As built" paragraph in parts 9, 10, 11 and
  12, and a line under part 17), `docs/superpowers/specs/2026-10-04-lazymkv-design.md` only where the build
  differs from its amended words, `docs/phase3/whole-disc-copy.md` (T36-R20's known limit points here),
  `README.md` (the TV row, the cuts and copy rows where they name what is now built)

- [ ] **Step 1: The planner, before and after** (design part 13, Z4-30): Task 0's inputs planned again with the
  branch's build and compared. The notes list every plan that changed, by slug, in two groups: the kind or the
  titles changed; only `kind_source` and its sentence changed.
- [ ] **Step 2: The whole run** of "Global Constraints". Expected: PASS, with the count in the report.
- [ ] **Step 3: The whole-branch review** (opus, split by the three parts), one fix wave, the whole run again.
- [ ] **Step 4: The notes:** what the pull request delivers; how each part looks to the owner, with the sheets
  of Tasks 3, 6 and 8; the rulings T44-R1 to R24 and the execution rulings, each with its cost if wrong; the
  plans that changed; the known limits; what pull request 5 takes; the tests. And the records owed:
  - pull request krcm0209/lazymkv#75: its second CI run was green on the three systems (Windows 5478 passed, 14
    ignored; Ubuntu 5419, 5 ignored; macOS 5369, 5 ignored); marked ready and merged by the owner on 2026-12-18
    as main `bf53a87`;
  - main `bc73967`'s release build was installed on the mini PC on 2026-12-18 on the owner's word (self-test 12
    of 12, the same jobs, the settings unchanged);
  - the owner then answered the held real TV job on its sheet and it filed: season 1, episodes 1 to 3; the
    special feature of episode length was suggested as not wanted and was not filed. It is the first real TV
    job answered on the sheet and filed. Shapes and numbers only.
  The README's TV row says so in place of "not yet on a real one".
- [ ] **Step 5:** A fact check of the notes against the code and the reports by a fresh reader (sonnet).
- [ ] **Step 6: Stop.** Ask the owner for the word to push and open a draft pull request. CI's counts go into
  the pull request's text. The owner reads the stand-in sheets of question 1 before it is marked ready.

## Not in this plan

- Suggestions that move up after a typed `n` (question 3).
- A proposal at a hold after the copy of a film, where the differences could help choose among many titles.
- Naming a cut from its length, and new rows of the label table (Y4-3, Z4-23).
- A rule for DVDs, and a measurement of the running-time rule (`docs/phase4/titles-left-out.md`).
- The real `jard-02`: its recording holds no full TMDb record, so the planner run over the recordings cannot
  show it. It is acceptance item 4 of pull request 5; here its shape is a stand-in.
- Anything on the mini PC. Real discs are pull request 5.
