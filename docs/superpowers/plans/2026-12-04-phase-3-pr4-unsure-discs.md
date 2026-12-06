# Phase 3 Pull Request 4: Unsure Discs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A film whose titles lazymkv cannot choose between is ripped as its few candidate titles, held once, and filed
from the owner's answers: which title is the film, which is a named cut, which is not wanted, and which film it is.

**Architecture:** `core` gets the mode rule of the design's part 8.1 and lists the candidate set as the plan's titles,
so the engine rips, probes and decides every candidate with the code it has. `core` already applies title and identity
answers in `plan::plan` and `decision::decide`. The engine stops refusing them, makes the plan again at Decide with the
ripped titles' keys kept, and leaves a title that is not wanted out of Decide, Remux and File. An identity answer is
checked with TMDb on a worker thread before the engine takes it. `lazymkvctl review` asks the two new kinds of item.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools` with
scenario folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"; its parts 6.2, 6.4, 6.5, 7, 8, 11, 12,
13 item 4 and 14.1). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec") sections 5,
7, 8.1, 8.3, 8.4, 8.8, 8.9, 11 and 14. Beside them: `docs/phase3/review.md` (T32-R1, and "What is left for pull requests
3 to 5 that this one met") and `docs/phase3/fix-after.md` ("What pull requests 4 and 5 take from this one").

This plan covers pull request 4 of the design's part 13. Pull requests 5 to 7 each get their own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). No new crate: `Cargo.lock` does not change.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task.
- Nothing is pushed and no pull request is opened without the owner's word (prerequisites 2 and 3).
- No title of the owner's discs, job ID, host, share, user name or drive serial in the repository or the ledger.
  `scripts/phase0/check-names.sh` exits 0 before every commit. Every value in a new scenario folder is made up
  (`no_scenario_holds_a_clone_value`, ruling RP21).
- No subtitle text in any file the engine or a test writes into a job folder, a recording, `job.log`, `engine.log` or a
  push message. Test fixtures use made-up lines.
- `core` stays pure: no file, clock, process or network access (RP19). A share is never read, and TMDb is never asked,
  on the engine's owner thread. The TMDb token never appears in a log, a reply or an error.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1.
- The engine never overwrites a library file it did not create in the same job, and deletes nothing inside a library
  root except what spec 7 names (design part 4). This pull request adds one deletion: the filed file of a title that is
  no longer wanted, and only while it still matches the job's record.
- A title's key never changes after its rip (design part 6.5). No rule of spec section 8 changes (design part 12).
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched. The engine never writes
  `audio-labels.json` or `subtitle-labels.json` (T5-R15).
- Documents: plain short sentences, no long dashes, lines of at most 120 columns.
- Rulings made while executing are labelled T34-E1, T34-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-04-phase-3-pr4-unsure-discs/progress.md` (git-ignored) and carried into the notes by Task
  16. This plan's own rulings are T34-R1 to T34-R21.

## Owner prerequisites and decisions

| # | What | When |
|---|---|---|
| 1 | Reading this plan, and answers to the three questions below (or "as recommended") | before Task 0 |
| 2 | The word to push the branch and open it as a draft pull request | end of Task 15 |
| 3 | Marking the pull request ready for review | end of Task 16 |

## Questions for the owner

The plan is written for the recommended answer of each. Another answer changes only the tasks named.

**Answered by the owner on 2026-12-05: the recommended answer for each of the three ("As recommended"): 1 (a), 2 (b),
3 (a).** No task changes. The owner approved the plan with these answers on the same day.

1. **A TV show as the identity.** The design's part 8.4 lets the owner pick any TMDb result, and its part 8.5 says no TV
   disc can be filed before phase 4. Options: (a) an identity answer must be a film; a TV result is shown in a search
   and refused when picked, with the reason; (b) a TV identity is taken, and the job is then held with no path until
   phase 4. Recommended: (a). With (b), Tasks 6, 11 and 13 take `tv <id>`, and the fetch of Task 11 also fetches the
   show's seasons.
2. **Which other titles of a group are candidates.** The design's part 8.1 adds, for a rival group in which rule 3.4
   could not pick, "that group's other titles". Rule 3.4 first sets aside the titles without chapters when another title
   of the group has chapters, and only then fails to pick. Options: (a) every other title of the group is ripped; (b)
   only the titles still in the running when the rule failed are ripped, so a copy without chapters is not.
   Recommended: (b): fewer rips, and a group of more than four titles is not sent to copy mode, which fails until pull
   request 6. With (a), Task 2 lists every other title, and its test expects three titles where it now expects two.
3. **The eight characterisation files.** Adding the setting `direct_candidates_max` adds one key to the settings that
   `lazymkv-dev decide` prints, and the eight files under `crates/dev/src/cmd/decide/characterisation/` are compared
   key for key. Their test says they are never regenerated (R29.c1). Options: (a) one line, the new key at its default,
   is added by hand to each of the eight files, and nothing else in them changes; (b) the files stay as they are and
   their test leaves that one key out of the comparison. Recommended: (a). With (b), Task 1 edits the test and not the
   files.

## This plan's rulings

- **T34-R1 (the mode rule).** `plan::mode` takes the plan's kind, the title confidence, the number of candidates and the
  settings. At or above `auto_threshold`: Direct. Below it: a TV plan with at least one title is Direct; a film with 1
  to `direct_candidates_max` candidates is Direct; any other plan is Copy. `direct_candidates_max` is a whole number,
  default 4. 0 is allowed and sends every film below the threshold to copy mode. It has no upper check.
- **T34-R2 (the candidate set).** It is the plan's titles in the plan's order, and after the pick of each rival group in
  which rule 3.4 could not pick, that group's other titles still in the running, in title order (question 2). "Most
  likely first" is the plan's own order; no new ranking is built. A film in Direct mode below the threshold lists its
  whole candidate set in `Plan.titles`, so every candidate has a key, a rip, a probe and a decision. An added title has
  the role of its group's pick. A plan in copy mode lists its titles as today.
- **T34-R3 (two cases that were copy mode on purpose).** A film whose search identity is of the other kind, and a lone
  feature shaped like a play-all, are held at 0.60 today so that the disc is copied whole. Under the design's rule they
  are Direct with the titles the plan lists. If wrong: the titles ripped are not the ones wanted and the disc is needed
  again (`rip-again`). The other way fails every such disc until pull request 6.
- **T34-R4 (a plan in copy mode).** It still fails with the disc left in (design part 10). Its sentence no longer names
  phase 3 (sentence 20). The five stand-in tests that use such a failure set `direct_candidates_max` to 0.
- **T34-R5 (a title that is not wanted).** The plan gains the role `PlannedRole::NotWanted`. Such a title keeps its key,
  its record and its rip. It gets no decision, no `decide.json`, no remux, no partial file and no path, and its size is
  not counted for the remux.
- **T34-R6 (the plan made again).** When a job's saved answers hold an identity or a title role, Decide makes the plan
  again with `PlanInputs.earlier`, the plan the titles were ripped by. Kept from the earlier plan: every title with its
  key, order, length, size and source file; the mode, the kind, the notes and the season session. Made anew: the
  identity, its confidence and reasons, and the wanted languages. With title roles in the answers, each title's role and
  edition name come from the answers, the title confidence is 1.00 and the title reasons are gone. Without them, the
  roles, the title confidence and the title reasons stay. Making it again from its own result gives the same plan. The
  relay hands `lazymkv-dev plan` and `decide` the earlier plan (`--again`), so `compare-job` compares like with like. A
  job with no such answer is not planned again. If wrong: a plan that differs between the engine and the relay shows as
  a difference in `compare-job`.
- **T34-R7 (an identity answer alone).** It does not run spec 8.3's rule 4 again: the title confidence stays, as
  `refresh_identity` leaves it today when a lookup arrives late. If wrong: a film picked by hand whose runtime is far
  from the title's length is filed without a `title_ambiguous` hold. The sheet shows the length beside the question.
- **T34-R8 (what title answers may say).** A role is `feature`, `cut` with a name, or `ignored`. `episodes` is refused
  (sentence 12). Once one title is given a role, every title of the sheet must have one. At least one title is wanted.
  A cut's name, sanitised as `naming::edition_label` sanitises it, has 1 to 32 characters; a longer name is refused, not
  cut. Refused too, since both would be one file: two titles given `feature`; two cuts whose sanitised names are equal
  without regard to case; and a cut whose name names the theatrical cut (`movie::is_theatrical`) beside a title given
  `feature`. If wrong: an owner with a long cut name types a shorter one.
- **T34-R9 (two titles on one path).** A path that two titles of one job share is part of the titles point. It never
  gives a collision item, and the job cannot file while it lasts (`blocks_filing` already holds `path_collision`).
- **T34-R10 (a TV job that cannot be filed).** These are the design's two cases: a job whose plan is TV and that has
  `tv_unmapped`, or a title with no path. It is ripped, held and kept. Its document says that it can only be kept or
  discarded (sentence 4). The engine refuses `approve` and `refinalise` for it (sentence 19), and the terminal asks only
  whether to discard it. Before, an approval was taken and the job was held again. A mapped TV job that has its paths
  (the owner set `tv_root`) is not touched by this ruling.
- **T34-R11 (an identity answer).** It is a film (question 1), given as `movie <id>` or as a number of the sheet's list.
  The engine always fetches its record on a worker thread before it takes the answer. A fetched record is saved as the
  job's `tmdb.json` and `tmdb-record.json`, and its line in `lookup-status.txt` is written, before `review.json`. For a
  fix-after, the record is held in memory with the answers and written with them when the job's turn to file comes
  (T33-E19). TMDb not answering, no token and an unknown ID each refuse the request, and nothing is changed.
- **T34-R12 (the list on the sheet).** It is the plausible results of the job's saved search, in the search's order,
  each with kind, title, year and TMDb ID. When none is plausible it is the first five results of the saved search. A
  job with no saved search has no list. If wrong: wording only.
- **T34-R13 (`identity_search`).** One `/search/multi` request, its first page, people left out, no test of
  plausibility. The reply holds every result; the terminal prints the first ten. Nothing is saved or logged but the
  request's kind.
- **T34-R14 (the lookup chain).** `ChainInputs` gains `reviewed`, read from the job's `review.json`. It comes before a
  remembered identity, so a round fetches and keeps the reviewed identity's record. Every refresh of a plan's identity
  passes it too. Today a round starts only for a job that waits for a lookup or was planned with one pending, so a job
  that was answered at the gate gets none; the rule is there for the rounds that can run.
- **T34-R15 (the third filing rule).** After every wanted title is filed, File settles each title that is not wanted
  and has a filed file: deleted if it is still the job's own; left with the note `old_file_kept` if it no longer matches
  or cannot be deleted; a line in `job.log` and no note if it is gone. The title's `filed` and `in_library` are then
  cleared. This is question 1 of pull request 3's plan, which the owner gave to this pull request.
- **T34-R16 (formats).** The review document becomes `lazymkv review document v2`: it has two new kinds of item. The
  terminal reads v2 only. `review.json` stays `lazymkv review v1`: `Overrides` does not change.
- **T34-R17 (what is asked, and in what order).** The identity, then the titles, then each wanted title's tracks, then
  collisions. A held job is asked its open points; with `--all`, and on a filed job, the identity and every title are
  asked too. Enter keeps an item as it stands. A title answered "not wanted" is not asked its tracks, and no track
  answer is sent for it.
- **T34-R18 (the characterisation files).** Question 3.
- **T34-R19 (the stand-in discs).** The two rivals have the same length and streams and no subtitle track, because one
  stand-in answer serves every remuxed file and the OCR stand-in hands its records out in run order. "The plan's
  reasons and the tracks' reasons together" is pinned in `core`, where it is built, not by a whole job.
- **T34-R20 (remember).** Nothing changes: `decision::remember` already stores title roles and the identity. A later
  job of the same disc plans by them and rips only the wanted titles. No whole job is added for it.
- **T34-R21 (wording).** No reading of a real sheet is planned here; the two-cuts disc is read at acceptance (pull
  request 7). The new sentences are listed below for the owner to check with the plan.

### New sentences

On the sheet (written in `core`):

1. A title's row and its path: `title <key>   <h:mm:ss>   <n> chapters   <size>   <role as it stands>`, then
   `To watch: <staged path>`. The roles read `the film`, `the cut "<name>"`, `not wanted`.
2. `Titles <key> and <key> would be filed as one file. Say which is the film, name the other as a cut, or mark it not
   wanted.`
3. A row of the identity list: `<n>. film   <Title> (<year>)   TMDb <id>`, or `TV show` for `film`. With no list:
   `TMDb gave no result for the disc's own name.`
4. `This is a TV disc. lazymkv cannot file episodes yet, so this job can only be kept as it is or discarded. Its rip is
   kept.`

On the terminal (`lazymkvctl`):

5. `title <key> is:  f the film   c a named cut   n not wanted     [Enter = <letter>]`
6. `Name of this cut, 1 to 32 characters:`
7. `Which film is this? Type a number from the list, a name to search TMDb for, or "movie" and a TMDb ID.     [Enter =
   leave it as it is]`
8. `TMDb found nothing for "<text>".` and `TMDb did not answer (<why>).`, each followed by question 7 again.
9. `That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.`
10. `Discard the job?  x discard the job   n keep it as it is     [Enter = n]`
11. Without a terminal: `To answer it, run lazymkvctl review <job> at a terminal, or give --answer ID=WORD and --yes. An
    ID is "sub 9" or "audio 2" for a track, "title" for a title, "identity" for the film, and "collision" for a file
    already in the library.`

The engine's refusals:

12. `title <n> is given episodes, and lazymkv cannot file episodes yet`
13. `the answers name title <n>, which this job did not rip: to file it, rip the disc again (rip-again)`
14. `the answers do not say what title <n> (<key>) is: once one title has a role, every title needs one`
15. `the answers leave no title to file: at least one title must be the film or a named cut`
16. `title <n>'s cut needs a name of 1 to 32 characters` and `titles <a> and <b> are given the same role and name, so
    both would be one file`
17. `lazymkv cannot file a TV show yet, so a TV identity is not taken`
18. `TMDb did not answer (<why>), so <kind> <id> could not be checked; nothing was changed`, and `TMDb has no <kind>
    <id>; nothing was changed`
19. `job <id> is a TV disc: lazymkv cannot file episodes yet, so it can only be kept as it is or discarded`
20. `the plan needs whole-disc copy mode, which this version does not have yet`
21. `identity_search needs a name to search for`, and `job <id> is already being answered`

In `job.log`:

22. `<key>: not wanted; nothing is filed for it and its rip is kept`
23. `<key>: the title is no longer wanted; deleted the file the job had filed for it, <path>`, and with the note
    `old_file_kept`: `<key>: the title is no longer wanted; its filed file <path> was left where it is: <why>`

In the plan's evidence, below the threshold (the sentence at or above it does not change):

24. `title confidence <c>, a TV disc: Direct mode for every planned title (8.8)`
25. `title confidence <c>, <n> candidate titles (limit <max>): Direct mode for all of them (8.8)`, and with `whole-disc
    copy mode (6.3)` for the last clause when there are none or more than the limit. One candidate reads `1 candidate
    title`.

## Where each part of the design is built

| The design (part 13, item 4, and what earlier pull requests left) | Task | The test that pins it |
|---|---|---|
| The mode rule and its setting (8.1) | 1, 2 | `the_mode_rule_follows_design_part_8_1` |
| Ripping a candidate set (8.2) | 2, 3 | `two_rivals_are_both_ripped_and_the_job_is_held_once` |
| TV discs in phase 3 (8.5) | 2, 3, 5, 7, 12 | `an_unmapped_tv_job_refuses_an_approval_and_keeps_its_rips` |
| The titles point (8.3) | 4 to 7, 12 | `two_rivals_assigned_as_the_film_and_a_cut_are_filed_as_two_editions` |
| The plan made again, keys kept (6.5, 17) | 4, 7, 14 | `making_the_plan_again_twice_gives_the_same_plan` |
| A title no longer wanted (7; pull request 3's question 1) | 8 | `a_filed_cut_marked_not_wanted_has_its_file_deleted` |
| The identity point (8.4) | 5, 6, 11, 13 | `a_job_with_no_identity_is_given_one_and_filed` |
| `identity_search` (8.4, 11) | 10, 13 | `identity_search_returns_tmdbs_results_and_saves_nothing` |
| The reviewed identity in the lookup chain (8.4) | 9 | `the_reviewed_identity_is_fetched_before_the_remembered_one` |
| The two-title job held at filing (T33-R16) | 15 | `a_two_title_job_held_at_filing_meets_its_own_first_file` |
| Another path by an answer (fix-after.md) | 8, 15 | `a_second_fix_after_renames_a_cut_and_moves_its_file` |

## Review Focus

1. Title answers that leave nothing to file, name a title that was not ripped, leave a ripped title without a role, or
   give two titles one name: refused naming which, nothing saved, the job still held. Tests in Tasks 6 and 7.
2. TMDb not answering, no token, or an ID TMDb does not have, at the moment an identity is given or a name is searched:
   refused with the reason, nothing changed, and the job never waits on the lookup. Tests in Tasks 10, 11 and 13.
3. A restart between the answers and the filing, and a lookup round in a job whose answers hold an identity: the same
   plan is made again, a title not wanted is not remuxed, and the reviewed identity's record is not replaced. Tests in
   Tasks 7, 9 and 11.
4. A fix-after on a job with several filed titles: a filed file that someone changed is left with a note when its title
   is no longer wanted, and a title not wanted is brought back while its rip is kept. Tests in Task 8.
5. Input that ends in the middle of the title or identity questions, a cut name that is empty, too long or made of path
   characters, and a search with no result: nothing is sent, or the question is asked again. Tests in Tasks 6, 12 and
   13.

---

Branch `phase-3-unsure-discs` from this plan's commit, which sits on `origin/main` at `67e73d5`.

What reading the code found, for every task:

- Every file-phase step loops over `Plan.titles` and finds files by `PlannedTitle.key`. `Step::plan`
  (`crates/engine/src/steps.rs`) makes one `TitleRecord` per planned title, in order. The key is
  `title_key(position in Plan.titles, ..)`.
- `core` already applies answers: `plan::plan` takes `PlanInputs.overrides` (`assigned_roles`, `assigned_entries`, the
  reviewed identity), `decision::decide` takes roles through `filed_role` and names through `job_features` and
  `movie::edition_names`, and `decision::remember` stores roles and the identity. The engine's Plan step passes
  `overrides: None`, and its Decide never plans again.
- Two refusals guard title and identity answers: `read_answers` (`crates/engine/src/owner.rs`, the sentence
  `this version does not take <key> answers yet`) and the first lines of `review_doc::check`.
- `refinalise` shows how a request waits for a worker: checks on the owner thread, a pending entry in memory, a worker
  thread, a message back (`Msg::RefileChecked`), then the acceptance. `review` (`spawn_review`) shows the read-only
  form.
- Whole jobs answer TMDb from a `RecordedTransport`. A URL the job's own chain does not ask for must be answered at run
  time with `h.http().answer(..)`, never listed in a scenario's `http.json`: the harness waits before each scan for a
  status line of every URL that file lists.

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-04-phase-3-pr4-unsure-discs/progress.md` (git-ignored ledger)

- [ ] **Step 1: Check the base.** `git fetch origin`, then `git merge-base --is-ancestor 67e73d5 HEAD` exits 0. If
  `origin/main` has moved, merge it in (a merge, so no commit is re-dated) and say so in the ledger.
- [ ] **Step 2: Baseline.** Run the whole run of Global Constraints. Expected at `67e73d5`: 3823 passed, 0 failed, 5
  ignored. Write the three numbers to the ledger as N0, with the owner's answers to the three questions.

### Task 1: The setting `direct_candidates_max`

**Files:**
- Modify: `crates/core/src/settings.rs` (the field, its default, its tests)
- Modify: the eight files of `crates/dev/src/cmd/decide/characterisation/` (one line each, by hand; question 3)

**Interfaces:**
- Produces: `Settings.direct_candidates_max: u32`, default 4, declared between `auto_threshold` and
  `feature_min_minutes` as spec 14 orders them. `validate` gains no check (T34-R1).

- [ ] **Step 1: Write the failing tests** in `settings.rs`:
  - `every_default_is_the_default_column_of_spec_14` gains `assert_eq!(settings.direct_candidates_max, 4)`.
  - `the_defaults_serialise_as_spec_14s_keys_in_its_order`: its literal gains `"direct_candidates_max":4` right after
    `"auto_threshold":0.85`.
  - `direct_candidates_max_reads_from_a_settings_file_and_may_be_0`: `from_json(r#"{"direct_candidates_max":0}"#)` is
    Ok with the value 0 and no problem; `{"direct_candidates_max":-1}` is Err.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline settings::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the field, its doc line and its default.
- [ ] **Step 4: Add the line to the eight files.** In each, after the line `"auto_threshold": 0.85,` add a line with
  the same indentation and line ending: `"direct_candidates_max": 4,`. Change nothing else, and do not write the files
  from the program's output.
- [ ] **Step 5: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS, with
  `decide_prints_the_characterised_document_for_each_made_up_fixture` among them.
- [ ] **Step 6: Commit** `core: the setting direct_candidates_max`.

### Task 2: The mode rule and the candidate set

**Files:**
- Modify: `crates/core/src/plan/mod.rs` (`mode`, `mode_sentence`, `plan`, `movie_entries`, the comments that say a hold
  is "for whole-disc copy mode"), `crates/core/src/plan/movie.rs` (`Feature`, `choose_title`, `by_structure_as_movie`),
  `crates/core/src/plan/tv.rs` (its module doc), `crates/core/src/decision.rs` (its `Feature` literal gains
  `unpicked: Vec::new()`)
- Modify: `crates/engine/src/steps.rs` (`COPY_PLAN`, sentence 20)
- Test: `crates/core/src/plan/mod.rs`, `crates/core/src/plan/movie.rs`, `crates/dev/src/cmd/plan.rs`,
  `crates/dev/tests/plan.rs`, and the five stand-in tests named in Step 4

**Interfaces:**
- Consumes: `Settings.direct_candidates_max` (Task 1).
- Produces:
  - `pub fn mode(kind: Kind, title_confidence: f64, candidates: usize, settings: &Settings) -> Mode` (T34-R1).
  - `movie::Feature` gains `pub unpicked: Vec<u32>`: the other titles of its group that were still in the running when
    rule 3.4 could not pick, in title order; empty when the rule picked (question 2). Every other maker of a `Feature`
    gives it empty.
  - In `plan()`, once the title confidence is final: the candidate count of a film is its features plus their
    `unpicked` titles, and of a TV plan its entries. A film below `auto_threshold` whose mode is Direct lists each
    feature and then its `unpicked` titles, each with the feature's role (T34-R2). Assigned titles (a remembered
    decision or the owner's answers) are never widened.
  - The evidence sentences 24 and 25.

- [ ] **Step 1: Write the failing tests** in `plan/mod.rs`, on the made-up discs its tests already build:
  - `the_mode_rule_follows_design_part_8_1`: with the default settings, `mode(Kind::Movie, 0.85, 1, ..)` is Direct;
    `(Movie, 0.60, 1)`, `(Movie, 0.60, 4)` are Direct; `(Movie, 0.60, 5)` and `(Movie, 0.60, 0)` are Copy;
    `(Tv, 0.60, 9)` is Direct and `(Tv, 0.60, 0)` is Copy. With `direct_candidates_max` 0, `(Movie, 0.60, 1)` is Copy
    and `(Movie, 0.85, 1)` is Direct.
  - `two_rival_cuts_are_both_planned_for_a_direct_rip`: two rival groups of one title each whose segment maps differ by
    at most 0.25: two titles with keys `t00-..` and `t01-..`, mode Direct, title confidence 0.60, `title_ambiguous`,
    and sentence 25 with `2 candidate titles (limit 4)`.
  - `a_group_rule_3_4_could_not_pick_lists_its_other_titles_after_its_pick`: one rival group of three titles, two with
    chapters and different audio, one without chapters. The plan lists the pick and then the other title with
    chapters, both with the pick's role; the title without chapters is not listed; mode Direct.
  - `five_candidates_plan_copy_mode_with_the_plans_own_titles`: five rival groups: mode Copy, and `titles` is what the
    plan lists today.
  - `direct_candidates_max_0_copies_every_film_below_the_threshold`, and `a_plan_with_no_candidate_is_copy_mode`.
  - `an_unmapped_tv_disc_is_planned_for_a_direct_rip`: the disc of
    `an_unmapped_tv_disc_is_suggested_by_runtime_at_0_60_with_tv_unmapped`: mode Direct, sentence 24.
  - `assigned_titles_are_never_widened`: a remembered decision that names one title of an undecided group: one title.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline plan::`. Expected: FAIL to compile (`mode` takes
  two arguments).
- [ ] **Step 3: Implement.** `choose_title` also returns the titles still in the running. Reword the two evidence
  sentences and the comments that name copy mode as a hold's purpose (T34-R3); the kind contradiction's sentence ends
  `with title_ambiguous (8.8 Limits of D1)`.
- [ ] **Step 4: Bring the existing tests to the rule.** Each test of `plan/mod.rs`, `plan/movie.rs` and
  `crates/dev/src/cmd/plan.rs` that asserts `Mode::Copy` keeps its confidence and its reasons, and its mode becomes
  what T34-R1 gives (`movie.rs`'s test that calls `mode` directly takes the new arguments, and the `--settings` test of
  `crates/dev/src/cmd/plan.rs` that expects Copy for a 0.98 plan under `auto_threshold` 0.99 now expects Direct); a
  test whose subject is copy mode itself (`a_whole_disc_copy_needs_the_disc_size_plus_2_percent`,
  `auto_threshold_decides_the_mode`, `a_higher_auto_threshold_sends_a_0_85_plan_to_copy_mode`) sets
  `direct_candidates_max` to 0 and keeps its expectation. The five stand-in tests that need a job failed with the disc
  left in add `"direct_candidates_max": 0` to their harness settings and change nothing else:
  `a_copy_plan_fails_plan_failed_naming_whole_disc_copy_mode_and_keeps_the_disc_in` (`engine_disc_phase.rs`),
  `a_disc_left_in_after_a_copy_mode_failure_starts_nothing_at_a_restart` (`engine_restart.rs`),
  `settings_set_does_not_turn_a_handled_disc_into_an_arrival_again`,
  `a_retry_after_a_restart_plans_again_with_the_disc_left_in` and `a_retry_after_a_restart_plans_with_the_saved_answers`
  (`engine_ipc.rs`).
- [ ] **Step 5: The recorded scans** (design part 14.1). In `crates/dev/tests/plan.rs`, beside the tests that read the
  evidence clone and skip without it: `the_mode_rule_on_the_recorded_scans_planned_from_structure_alone`. Each recorded
  scan is planned with no lookup answer. It asserts that no TV plan is Copy, that every film plan below the threshold in
  Direct mode lists 1 to 4 titles, and that every Copy plan is a film below the threshold. It prints one line of
  counts (Direct, Copy, the largest candidate set) and no name. The controller runs it once with the clone
  (`LAZYMKV_EVIDENCE`) and writes the counts to the ledger.
- [ ] **Step 6: Run** the whole run. Expected: PASS.
- [ ] **Step 7: Commit** `core, engine: the mode rule of design part 8.1 and the candidate set`.

### Task 3: Stand-in discs for unsure titles, unsure identities and unmapped episodes

**Files:**
- Create: `corpus/scenarios/movie-direct-rivals/` (`scan.txt`, `makemkvcon64.json`, `mkvmerge.json`, `rip-01.txt`)
- Create: `corpus/scenarios/movie-direct-no-identity/` (`http.json`, `tmdb-search-empty.json`)
- Create: `corpus/scenarios/movie-direct-two-films/` (`http.json`, `tmdb-search-two.json`)
- Create: `corpus/scenarios/tv-direct-unmapped/` (`scan.txt`, `makemkvcon64.json`, `mkvmerge.json`, the identification
  and rip texts its three titles need)
- Create: `crates/fake-tools/tests/engine_unsure.rs`
- Modify: `crates/fake-tools/tests/common/mod.rs` (helpers that take a title key where today's read `titles[0]`)

**Interfaces:**
- Consumes: the mode rule (Task 2). Each folder holds only the files it changes and is laid over `movie-direct`.
- Produces, for later tasks:
  - `movie-direct-rivals`: two titles, `00800.mpls` and `00801.mpls`, the same length, chapters and streams as
    `movie-direct`'s title, segment maps `1,2,3,4` and `1,2,5,3,4`. Planned at 0.60 with `title_ambiguous`, Direct, keys
    `t00-00800` and `t01-00801`. The identity is `movie-direct`'s (TMDb 900001, 0.90).
  - `movie-direct-no-identity`: both TheDiscDB lookups answer 404 and `{search}` answers 200 with no result; no record
    URL is listed. Identity step `nothing`, `identity_unknown`, title confidence 0.85, Direct, one title.
  - `movie-direct-two-films`: `{search}` answers 200 with two films of the disc's own name, TMDb 900001 (2001) and
    900002 (1961); no record URL is listed. Identity step `tmdb_several` at 0.50, `identity_ambiguous`, Direct, one
    title, and no path until an identity is given (spec 8.1, step 5).
  - `tv-direct-unmapped`, laid over `movie-direct` and `movie-direct-no-identity`: three titles of 44 minutes with three
    different segment maps and no TheDiscDB answer. Planned TV, 0.60, `tv_unmapped`, Direct, three titles.
  - In `common/mod.rs`: `pub fn title<'a>(record: &'a JobRecord, key: &str) -> &'a TitleRecord`, and
    `pub fn held(h: &Harness, disc: &str) -> String` (inserts, waits for `NeedsReview`, returns the job ID).

What a second title needs (the two- and three-title folders that exist show each): a `makemkvcon64.json` answer whose
needles hold its key and that creates `title_t<scan number>.mkv` with `dir_arg_from_end: 1`; a `mkvmerge.json` answer
for `-J title_t<NN>.mkv`. The answers for the remux, the remuxed file's identification, `ffprobe` and `ffmpeg` name no
title, so one serves every title (T34-R19).

- [ ] **Step 1: Write the failing tests** in `engine_unsure.rs`:
  - `two_rivals_are_both_ripped_and_the_job_is_held_once`: `["movie-direct", "movie-direct-rivals"]`. The job reaches
    `NeedsReview`. Its plan is Direct with the two keys; both titles are verified; staging holds
    `rip/t00-00800/title_t00.mkv` and `rip/t01-00801/title_t01.mkv`; the disc was ejected once; there is one
    `disc_done` and exactly one `needs_review` notification, whose reasons hold `title_ambiguous`; both titles have a
    decision; `h.http().unrecorded()` is empty.
  - `a_film_with_no_identity_is_ripped_and_held_with_identity_unknown`: `["movie-direct", "movie-direct-no-identity"]`.
    Held, the reasons hold `identity_unknown`, the plan's identity step is `nothing`, the title's decision has no path,
    and the rip is on staging.
  - `a_film_with_two_plausible_results_is_held_with_identity_ambiguous`: `["movie-direct", "movie-direct-two-films"]`.
    Held, the reasons hold `identity_ambiguous`, the plan's identity lists both films as plausible, and the title's
    decision has no path.
  - `an_unmapped_tv_disc_is_ripped_title_by_title_and_held`: the three folders. The plan is TV and Direct, three titles
    are ripped and verified, the reasons hold `tv_unmapped`, and no title has a path.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unsure`. Expected: FAIL (the scenario
  folders are missing).
- [ ] **Step 3: Write the scenario folders.** Check each plan with
  `CARGO run -p lazymkv-dev --locked --offline -- plan <a folder holding the scan as scan.txt>` before writing a test's
  keys. Every value is made up.
- [ ] **Step 4: Run** `CARGO test -p fake-tools -p lazymkv-dev --locked --offline`. Expected: PASS, with
  `no_scenario_holds_a_clone_value` among them.
- [ ] **Step 5: Commit** `tests: stand-in discs for unsure titles, unsure identities and unmapped episodes`.

### Task 4: A title that is not wanted, and the plan made again

**Files:**
- Modify: `crates/core/src/plan/mod.rs` (`PlannedRole`, `PlanInputs`, `plan`, `Plan`), `crates/core/src/remembered.rs`
  (`Overrides`), `crates/core/src/decision.rs` (`decide`'s refusal for such a title)
- Modify: every `match` on `PlannedRole` in `crates/core`, `crates/engine` and `crates/dev` (the compiler names them)
- Modify: every `PlanInputs` literal (`earlier: None`: `crates/engine/src/steps.rs`, `space.rs`, `restart.rs`) and
  every `PlanOptions` literal (`again: None`: `crates/engine/src/file_phase.rs`, `crates/dev/src/cmd/decide.rs`,
  `crates/dev/src/cmd/plan.rs`, `crates/fake-tools/tests/engine_restart.rs`, `engine_file_phase.rs`)
- Modify: `crates/dev/src/cmd/plan.rs` (`PlanOptions`, `plan_doc`, the option `--again`), `crates/dev/src/cmd/decide.rs`
  (the same option)

**Interfaces:**
- Produces:
  - `PlannedRole::NotWanted`, written `{"role": "not_wanted"}` (T34-R5).
  - `impl Plan { pub fn wanted_titles(&self) -> impl Iterator<Item = &PlannedTitle> }`: every title whose role is not
    `NotWanted`, in plan order.
  - `impl Overrides { pub fn change_the_plan(&self) -> bool }`: an identity or at least one title role.
  - `PlanInputs.earlier: Option<&'a Plan>`. `None` gives exactly what `plan` gives today. `Some` gives the plan made
    again by T34-R6. Without title roles in the answers, the title reasons are `earlier`'s reviews less its identity
    reasons, as `refresh_identity` takes them, and the made-again plan holds no `REFRESHED_IDENTITY` sentence. With
    title roles in `overrides`, a title of `earlier` that the roles ignore is `NotWanted`, and one they do not name is
    the Err `the owner's Assign titles does not name title <n> (<key>)`.
  - `decide` on a planned title whose role is `NotWanted`: Err `title <n> (<key>) is not wanted, so nothing is filed for
    it`.
  - `PlanOptions.again: Option<PathBuf>`: a job's `state.json`. `plan_doc` passes its `plan` as `earlier` only when the
    overrides it read `change_the_plan()`; otherwise the option changes nothing. `lazymkv-dev plan` and `decide` take
    `--again FILE`. `decide` on a title that is not wanted prints its skipped entry with the sentence above.

- [ ] **Step 1: Write the failing tests** in `plan/mod.rs`, on a made-up disc with two rival cuts and its first plan:
  - `a_plan_made_again_keeps_every_ripped_titles_key_and_order`: roles given for both titles in the other order: the
    keys, their order, the lengths, sizes and source files are the first plan's.
  - `title_roles_give_names_and_a_title_confidence_of_1_00`: `feature` and `cut "Extended Cut"`: the roles are
    `Feature { edition: Some("Theatrical Cut"), theatrical: true }` and `Feature { edition: Some("Extended Cut"),
    theatrical: false }`; the title confidence is 1.00; the reviews hold no `title_ambiguous`.
  - `an_ignored_title_stays_in_the_plan_as_not_wanted`: title 1 ignored: two titles, the second `NotWanted` with its
    key; `wanted_titles()` gives one; the first has no edition name.
  - `an_identity_alone_keeps_the_roles_and_the_title_confidence`: an identity and no role: the step is `reviewed`, the
    identity confidence 1.00, the roles and the title confidence are the first plan's, the reviews keep
    `title_ambiguous` and lose `identity_unknown`.
  - `a_plan_made_again_keeps_the_mode_the_kind_and_the_notes`.
  - `making_the_plan_again_twice_gives_the_same_plan`: `plan` with `earlier` set to its own result equals that result,
    for the roles case and for the identity case.
  - `a_role_list_that_leaves_a_ripped_title_out_is_an_error`.
  In `decision.rs`: `a_title_that_is_not_wanted_is_never_decided` (the Err sentence).
  In `crates/dev/src/cmd/plan.rs`: `again_keeps_the_keys_of_a_job_whose_answers_ignore_its_first_title` (a made-up job
  folder whose `review.json` ignores title 0: with `--again` the second title keeps `t01-..`; without it the key is
  `t00-..`), and `again_changes_nothing_for_answers_that_name_only_tracks`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline plan`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** The plan made again starts from `plan`'s usual work with the overrides, then rebuilds
  `titles` from `earlier` as T34-R6 says, and adds one evidence sentence: `the plan was made again after the rip: every
  ripped title keeps its key (phase 3 design, part 6.5)`.
- [ ] **Step 4: Run** the whole run. Expected: PASS. The engine passes `earlier: None` and `again: None` until Task 7.
- [ ] **Step 5: Commit** `core, dev: a plan made again keeps the ripped titles, and a title can be not wanted`.

### Task 5: The review document shows the titles and the identity

**Files:**
- Modify: `crates/core/src/review_doc.rs` (types, `build`, `render`, sentences 1 to 4, `DOC_FORMAT`)
- Modify: `crates/engine/src/review_build.rs`, `crates/engine/src/owner.rs` (`review_answers`),
  `crates/dev/src/cmd/sheet.rs` (each hands the saved search in)
- Modify: `crates/ctl/src/review_cmd.rs` (reads v2; until Tasks 12 and 13 it asks nothing for the two new kinds of item)

**Interfaces:**
- Consumes: `PlannedRole::NotWanted` (Task 4); `lookup::tmdb::{TmdbSearch, parse_search}`.
- Produces:
  - `DOC_FORMAT = "lazymkv review document v2"` (T34-R16).
  - `ItemKind::Title` (`title`), with the item ID `<key> title`; a title's item is the first of its `DocTitle.items`.
    The identity is no `Item` (an item belongs to a title): it is the ID `identity`, which the identity point lists in
    its `items`, and `answers_of`, `check` and the terminal read what it offers from `DocIdentity`.
  - `DocTitle.role: String`, the role as it stands, in the answers' own words: `not_wanted`; `episode`; `cut <name>`
    for a feature that has an edition name and is not the theatrical cut; `feature` for every other feature. The name
    is the decision's when the title has one, else the plan's.
  - `DocIdentity` gains `tmdb: Option<TmdbIdentity>` and `candidates: Vec<IdentityCandidate>`;
    `pub struct IdentityCandidate { pub kind: TmdbKind, pub id: i64, pub title: String, pub year: Option<i32> }`
    (T34-R12).
  - `ReviewDoc.only_discard: Option<String>`: sentence 4 for a job whose plan is TV and that has `tv_unmapped` or a
    title with no path, else `None` (T34-R10).
  - `DocInputs.search: Option<&'a TmdbSearch>`: the job's saved search, read by the engine's worker from
    `tmdb-search.json`.
  - Points. The identity point is answerable and lists the one ID `identity`. The titles point of a film is
    answerable and holds one title item for each title of the record, in plan order. A TV job's titles point holds no
    item and is not answerable. A held job raises them by its reasons, as today; with `all`, and on a filed job, both
    are present and not open. A title that is not wanted has no audio, subtitles or collision item.
  - T34-R9: when the decisions of two titles hold the same path, `path_collision` is a reason of the titles point, that
    path gets no collision item, and the point's sentence ends with sentence 2.
  - `render`: the rows of sentences 1 and 3, `As it stands:`, and `only_discard` as the sheet's last line. The lines
    `This sheet cannot answer it yet.` and `This can be answered from a later version of lazymkv.` are no longer
    written.

- [ ] **Step 1: Write the failing tests** in `review_doc.rs`, one whole sheet as an expected string for each new kind
  of point (design part 14.1), on hand-made records with made-up names:
  - `the_sheet_of_two_rivals_lists_both_titles_and_their_paths_to_play`.
  - `two_titles_on_one_path_are_part_of_the_titles_point_and_no_collision`: no item of kind `collision`; the titles
    point's reasons hold `path_collision`; the sheet holds sentence 2 with both keys.
  - `the_sheet_of_a_job_with_no_identity_lists_what_tmdb_found`: the numbered rows, and with no search, the second
    line of sentence 3.
  - `the_identity_list_is_the_plausible_results_or_the_first_five`.
  - `a_tv_job_says_it_can_only_be_kept_or_discarded`: for `tv_unmapped`, and for a mapped TV plan with no path;
    `only_discard` is sentence 4; no item is answerable.
  - `a_filed_job_lists_its_identity_and_titles_and_none_is_open`: the head line ends `Nothing is open.`
  - `a_title_that_is_not_wanted_shows_so_and_has_no_track_item`.
  - The existing tests of a point that cannot be answered (`a_point_that_cannot_be_answered_says_when_it_can`,
    `the_head_line_says_which_points_cannot_be_answered_yet`,
    `an_identity_reason_gives_a_point_that_cannot_be_answered_yet`) are rewritten for the TV point, the only one left.
  In `engine_ipc.rs`, `review_returns_the_document_of_a_held_job_with_its_subtitle_lines` expects the v2 format.
  In `engine_unsure.rs`: `the_review_of_two_rivals_holds_a_title_item_for_each`: the `review` request's document has the
  two items `t00-00800 title` and `t01-00801 title`, each with its staged path, and no collision item.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_doc`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `review_build` reads `<job folder>/tmdb-search.json` on its worker; a file that is absent
  or cannot be read gives `None`.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `core, engine: the review document shows each title and the identity`.

### Task 6: Answers for titles and the identity

**Files:**
- Modify: `crates/core/src/review_doc.rs` (`answers_of`, `check`, `question`, `letter_word`, the choice tables)
- Modify: `crates/core/src/naming.rs` (the cut-name check)

**Interfaces:**
- Consumes: the items of Task 5.
- Produces:
  - Words. A title item takes `feature`, `not_wanted` or `cut <name>`. The ID `identity` takes `movie <id>` or a
    number of `DocIdentity.candidates`, counted from 1.
  - `pub fn cut_name(typed: &str) -> Result<String, String>` in `naming.rs`: the name sanitised as `edition_label`
    sanitises it, but not cut; Err with the first half of sentence 16's wording when it is empty or longer than
    `EDITION_MAX_CHARS`.
  - `answers_of`: a title word gives one `TitleOverrideEntry`; when any title is named, every title of the sheet that
    is not named is added with its role as it stands. An identity word gives `Overrides.identity`.
  - `check`: the refusals of T34-R8, T34-R10 and question 1, in this order: `only_discard` (sentence 19), a TV identity
    (17), `episodes` (12), a title the sheet lacks (13), a title without a role (14), nothing left to file (15), a cut
    name (16), two titles with one role and name (16, the three cases of T34-R8). Its first lines no longer refuse
    `identity` and `titles`.
  - `TITLE_CHOICES`: `f` the film, `c` a named cut, `n` not wanted. `question` gives sentence 5 for a title item;
    `pub fn identity_question() -> &'static str` gives sentence 7. `letter_word` maps `f` to `feature` and `n` to
    `not_wanted`; `c` has no word of its own, since the name follows.

- [ ] **Step 1: Write the failing tests** in `review_doc.rs`:
  - `title_words_become_title_roles`: `feature` and `cut Extended Cut` give `Feature` and
    `Cut { edition: "Extended Cut" }` for scan titles 0 and 1.
  - `naming_one_title_fills_the_others_with_how_they_stand`.
  - `an_identity_word_or_a_list_number_becomes_the_identity`: `movie 900001`, and `1` on a sheet whose first candidate
    is that film, both give `{ kind: Movie, id: 900001 }`; `0`, a number past the list, and `film 9` are refused.
  - One test for each refusal of `check`, asserting the whole sentence: `episodes_are_refused`,
    `a_title_the_sheet_lacks_is_refused`, `a_title_without_a_role_is_refused`, `answers_that_leave_nothing_are_refused`,
    `a_cut_without_a_name_and_a_name_of_33_characters_are_refused`, `two_films_and_two_cuts_of_one_name_are_refused`,
    `a_cut_named_as_the_theatrical_cut_beside_the_film_is_refused`,
    `a_tv_identity_is_refused`, `nothing_is_taken_for_a_tv_job`.
  - `a_cut_name_of_path_characters_only_is_refused`: `cut_name("///")` is Err; `cut_name(" Extended: Cut ")` is
    `Extended - Cut`.
  - `the_title_question_offers_three_letters_and_enter_keeps_the_role`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline review_doc naming`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `core: answers for which title is the film and which film it is`.

### Task 7: The engine takes title answers

**Files:**
- Modify: `crates/engine/src/owner.rs` (`read_answers`, `review_action`, `refile_answers`)
- Modify: `crates/engine/src/steps.rs` (Decide, Remux, VerifyFile, File, DeletePartialFile, the remux space check),
  `crates/engine/src/file_phase.rs` (`replay_options`, the plan made again), `crates/engine/src/space.rs`
- Test: `crates/fake-tools/tests/engine_unsure.rs`, `crates/fake-tools/tests/engine_ipc.rs`

**Interfaces:**
- Consumes: `PlanInputs.earlier`, `Plan::wanted_titles`, `Overrides::change_the_plan`, `PlanOptions.again` (Task 4);
  `check` (Task 6).
- Produces:
  - `read_answers` refuses only `season` (`this version does not take season answers yet`). An identity answer is
    still refused here, with `this version does not take identity answers yet`, until Task 11.
  - `review_action` and `refile_answers` build the job's document from its local files, as they do to check answers,
    also for a request with no answer, and refuse with sentence 19 when its `only_discard` is set.
  - Decide: when the job's saved answers `change_the_plan()`, it makes the plan again with the record's plan as
    `earlier`, through `plan_doc` over the job folder and `replay_options` (the readers the relay's child uses), and
    posts it to the record before it decides.
    It decides the wanted titles only. For a title that is not wanted it clears the record's decision, removes
    `<job folder>/<key>/decide.json` and writes sentence 22 once.
  - `replay_options` gives `again: <job folder>/state.json` when that file exists.
  - Remux, VerifyFile, File, DeletePartialFile and the remux space check work on `wanted_titles()`.

- [ ] **Step 1: Write the failing tests.** In `engine_unsure.rs`, on `["movie-direct", "movie-direct-rivals"]`:
  - `two_rivals_assigned_as_the_film_and_a_cut_are_filed_as_two_editions` (the design's first ending): approved with
    title 0 `feature` and title 1 `cut` named `Extended Cut`. The job reaches `Filed`. The film's folder holds the files
    ending `- 1080p Theatrical Cut.mkv` and `- 1080p Extended Cut.mkv`. The record's plan keeps both keys, holds both
    edition names, title confidence 1.00 and mode `direct`. There is one `filed` notification. The remembered file
    holds both titles with their roles.
  - `a_rival_marked_not_wanted_is_not_remuxed_and_its_rip_stays`: title 1 `ignored`. `Filed`; one file, ending
    `- 1080p.mkv`; no `mkvmerge -o` spawn names `t01-00801`; `rip/t01-00801/title_t01.mkv` is still on staging; the
    record's second title has no decision and the role `not_wanted`; `t01-00801/decide.json` is gone; `job.log` holds
    sentence 22; the remembered file holds title 1 as `ignored`.
  - `a_restart_between_the_answers_and_the_decision_files_the_same_two_editions`, after the pattern of
    `engine_review.rs`'s restart test.
  - `answers_that_leave_nothing_to_file_are_refused_and_nothing_is_saved`: both `ignored`: sentence 15, no
    `review.json`, the job still `NeedsReview`.
  - `a_title_the_job_did_not_rip_is_refused` (sentence 13), and `two_titles_given_the_film_are_refused` (sentence 16).
  - `an_approval_as_it_stands_holds_two_rivals_again`: an approval with no answer: the job is `NeedsReview` again and
    nothing is in the library.
  - `an_unmapped_tv_job_refuses_an_approval_and_keeps_its_rips`: sentence 19; `NeedsReview`; the three rips are there.
  In `engine_ipc.rs`: `identity_and_titles_answers_wait_for_a_later_version` and
  `identity_and_titles_answers_are_still_refused_on_a_filed_job` are rewritten for what is still refused: `season`,
  and `identity` until Task 11; a `titles` answer that ignores a one-title job's only title gets sentence 15.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unsure --test engine_ipc`. Expected:
  FAIL on the new tests.
- [ ] **Step 3: Implement.** The plan is made again at every Decide of such a job, so a restart and a fix-after need
  nothing of their own. A job with no wanted title cannot pass `check`; Decide still fails it as `DecisionFailed {
  Unknown }` with `no title of this job is wanted`.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: title answers are taken, the plan is made again, and a title not wanted is left out`.

### Task 8: File deletes the filed file of a title that is no longer wanted

**Files:**
- Modify: `crates/engine/src/file_phase.rs` (beside `settle_earlier`), `crates/engine/src/steps.rs` (File)
- Test: `crates/engine/src/file_phase.rs`, `crates/fake-tools/tests/engine_unsure.rs`

**Interfaces:**
- Consumes: `is_own`, `own_files`, `Earlier`, the step's `settle_earlier` wrapper and its `reach` of the earlier root.
- Produces:
  - `pub(crate) fn settle_unwanted(earlier: &FiledFile) -> Earlier` (`Deleted`, `Gone` or `Kept(why)`, never `Same`).
    File calls it for each title that is not wanted and has `in_library`, after every wanted title is filed and
    settled, writes sentence 23 or its `Gone` line, adds the note `old_file_kept` for `Kept`, and clears that title's
    `filed` and `in_library` (T34-R15).
  - A recorded path that is the final path of one of the job's wanted titles is never deleted, by this rule or by the
    step's `settle_earlier`: that title's file is there, or will be. It gets one line in `job.log`
    (`<key>: its earlier path <path> now holds title <other key>'s file, so nothing is deleted`) and no note. Today
    only a title's own new path is skipped, so two titles that trade paths could delete a file the job had just filed
    whenever its size and second matched the other title's record.
  - A library root that does not answer leaves the file with the note `old_file_kept` and does not fail the step, as
    for an earlier file today. The root asked is the configured library root that holds the recorded path (T33-E14).

- [ ] **Step 1: Write the failing tests.** In `file_phase.rs`:
  `a_file_of_a_title_no_longer_wanted_is_deleted_while_it_matches`, `one_that_no_longer_matches_is_left`,
  `one_that_is_gone_is_reported_gone`, on Unix `a_link_at_its_path_is_left`, and
  `a_path_another_wanted_title_files_at_is_never_deleted` (the file there has the size and second of the record).
  In `engine_unsure.rs`, each starting from the two filed editions of Task 7's first test:
  - `a_filed_cut_marked_not_wanted_has_its_file_deleted`: `refinalise` with title 1 `ignored`. `Filed` again. The cut's
    file is gone. The film is now the file ending `- 1080p.mkv`, and its earlier `Theatrical Cut` file is gone. The
    second title's `filed` and `in_library` are empty. `job.log` holds sentence 23.
  - `a_changed_file_of_a_title_no_longer_wanted_is_left_with_a_note`: the cut's file is rewritten with other bytes
    first. It stays, and the job's notes hold `old_file_kept`. The film keeps its `Theatrical Cut` name, since the
    folder still holds an edition-named file that is not the job's own.
  - `the_film_and_a_title_not_wanted_trade_places_and_no_file_is_lost`: filed first with title 0 the film and title 1
    `ignored`; then `refinalise` with title 0 `ignored` and title 1 `feature`. The plain path holds title 1's new file,
    the job has no `old_file_kept` note, and `job.log` holds the line above.
  - `the_film_and_a_cut_trade_names_and_both_files_are_there`: two editions filed, then `refinalise` with title 0 the
    cut `Extended Cut` and title 1 `feature`: both files exist, each is the other title's new remux, and no note.
  - `a_title_not_wanted_is_brought_back_while_its_rip_is_kept`: filed first with title 1 `ignored`, then `refinalise`
    with both roles: both editions are filed, and the plain file is gone.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline file_phase` and
  `CARGO test -p fake-tools --locked --offline --test engine_unsure not_wanted`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: File deletes the filed file of a title that is no longer wanted`.

### Task 9: The lookup chain carries the reviewed identity

**Files:**
- Modify: `crates/clients/src/chain.rs` (`ChainInputs`, `wanted`)
- Modify: `crates/engine/src/arrival.rs` (`chain_inputs`, `round_inputs`), `crates/engine/src/file_phase.rs`
  (`refreshed_plan`, the fallback `ChainInputs`), `crates/engine/src/owner.rs` (the `RefreshIdentity` action),
  `crates/dev/src/cmd/plan.rs` (its `ChainInputs` literal gains `reviewed: None`)
- Test: `crates/clients/src/chain.rs`, `crates/engine/src/arrival.rs`, `crates/engine/src/file_phase.rs`,
  `crates/engine/src/steps.rs`

**Interfaces:**
- Produces: `ChainInputs.reviewed: Option<TmdbIdentity>` (T34-R14). `wanted` copies it into `LookupInputs.reviewed`.
  `round_inputs` reads it from the job's `review.json`; a file that is absent or cannot be read gives `None`. Each
  refresh of a plan's identity passes the same value as `lookups.reviewed`.

- [ ] **Step 1: Write the failing tests.** In `chain.rs`, after
  `the_remembered_identity_is_fetched_before_the_search_top_result`:
  `the_reviewed_identity_is_fetched_before_the_remembered_one` (one record request, for the reviewed identity), and
  `the_status_file_names_the_reviewed_identitys_record`.
  In `arrival.rs`: `round_inputs_take_the_reviewed_identity_from_the_jobs_answers`.
  In `steps.rs`, on `spawn_round`: `a_round_keeps_the_record_of_an_identity_the_answers_hold`: a job folder whose
  `review.json` holds an identity and whose saved search names another film: after the round, `tmdb-record.json` is the
  reviewed film's and `lookup-status.txt` names its record.
  In `file_phase.rs`: `a_refresh_keeps_an_identity_the_answers_hold`: a plan whose step is `tmdb_one`, a book whose
  search names another film, and a `review.json` with an identity: the refreshed step is `reviewed`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-clients -p lazymkv-engine --locked --offline reviewed`. Expected: FAIL to
  compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `clients, engine: the lookup chain carries the reviewed identity`.

### Task 10: `identity_search`

**Files:**
- Modify: `crates/core/src/ipc.rs` (`Request`, `parse_request`, `decode_request`)
- Create: `crates/engine/src/identity.rs` (the workers that ask TMDb)
- Modify: `crates/engine/src/owner.rs` (the request, `Msg`, the stop), `crates/engine/src/ipc_server.rs` (sentences),
  `crates/engine/src/lib.rs`
- Test: `crates/core/src/ipc.rs`, `crates/fake-tools/tests/engine_unsure.rs`

**Interfaces:**
- Consumes: `lookups::tmdb_search`, `lookups::reason_text`, the owner's `parts.http` and `parts.secrets`;
  `review_doc::IdentityCandidate` (Task 5).
- Produces:
  - `Request::IdentitySearch { job: String, query: String }`, kind `identity_search`, payload `job` and `query`.
  - `pub(crate) fn spawn_search(http: Arc<dyn HttpTransport>, token: Option<String>, query: String, reply: impl
    FnOnce(Result<Vec<IdentityCandidate>, String>) + Send + 'static) -> JoinHandle<()>` in `identity.rs`; a panic
    answers as an error, as `spawn_review` does.
  - `Msg::IdentitySearched { client, id, answer: Result<Value, String> }`. The reply is
    `{"results": [{"kind": "movie", "id": 900001, "title": "..", "year": 2001}, ..]}` (T34-R13). The request is
    refused at once for an unknown job and for an empty or blank `query` (sentence 21). TMDb not answering, a missing
    token included, is the error `TMDb did not answer (<reason_text>)`. A 404 is an empty list.

- [ ] **Step 1: Write the failing tests.** In `ipc.rs`: `identity_search_is_parsed_with_its_job_and_query`, and
  `identity_search_without_a_query_is_refused`. In `engine_unsure.rs`, on the job of
  `a_film_with_no_identity_is_ripped_and_held_with_identity_unknown`:
  - `identity_search_returns_tmdbs_results_and_saves_nothing`: the test answers `search_url("made up film")` at run
    time with a body of two films and one TV show. The reply lists the three in order with kind, ID, title and year.
    The job folder's file names and `lookup-status.txt` are unchanged, and the job is still held.
  - `identity_search_says_when_tmdb_does_not_answer`: the URL fails with a timeout: the error is
    `TMDb did not answer (no answer within 10 s)`.
  - `identity_search_without_a_token_asks_nothing`: after `h.secrets().forget("tmdb_token")`: the error names the
    missing token, and `h.http().requests()` holds no search for the query.
  - `identity_search_for_an_unknown_job_or_a_blank_name_is_refused`.
  - `the_token_is_in_no_reply_and_no_log`: after the first test, neither `engine.log` nor the reply holds `test-token`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline ipc` and
  `CARGO test -p fake-tools --locked --offline --test engine_unsure identity_search`. Expected: FAIL.
- [ ] **Step 3: Implement.** During a forced shutdown the answer is still sent, as `ReviewBuilt` is.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `core, engine: identity_search asks TMDb for a name and saves nothing`.

### Task 11: The engine takes an identity answer

**Files:**
- Modify: `crates/engine/src/identity.rs` (the record's fetch), `crates/engine/src/owner.rs` (`read_answers`,
  `review_action`, `refinalise`, the pending entries, `Msg`, the stop)
- Test: `crates/fake-tools/tests/engine_unsure.rs`, `crates/fake-tools/tests/engine_ipc.rs`

**Interfaces:**
- Consumes: `refetch::refetch_record` (it returns the record's two files); `ChainInputs.reviewed` (Task 9); the plan
  made again (Task 7); `check` (Task 6).
- Produces (T34-R11):
  - `read_answers` no longer refuses `identity`.
  - `pub(crate) fn spawn_fetch(http, token, identity: TmdbIdentity, today: String, reply: impl
    FnOnce(Result<Vec<SavedFile>, String>) + Send + 'static) -> JoinHandle<()>`: Err is one of sentence 18's two forms.
  - An approval with an identity: the checks of today run first on the owner thread and refuse before anything is
    asked. The answers then wait in memory, a second `review_action` for the job is refused with sentence 21, and the
    worker's message `Msg::IdentityFetched { client, id, job, fetched }` finishes the request. On Ok, everything that
    can still refuse runs first: the job's state is checked again and the label file is read (`read_labels`). Then the
    two files and the record's line `tmdb movie/<id> 200` in `lookup-status.txt` are written, then `review.json` and
    the labels, then the wait for the slot. On Err, or when the job is no longer held, the request is refused and
    nothing is written. One window stays, for the notes' known limits: if `review.json` cannot be written after the two
    files, the request is refused with that error, and the files name a film the plan does not until an identity is
    answered again.
  - A fix-after with an identity: its worker fetches the record first and checks the rip only when that succeeded. The
    files wait in the job's pending entry and are written at the slot grant, before the labels and `review.json`.
  - A forced shutdown refuses a waiting request with `STOPPING` and drops its entry, as it does for a re-filing.

- [ ] **Step 1: Write the failing tests** in `engine_unsure.rs`, on the job with no identity. The test answers
  `record_url(movie 900001)` at run time with `movie-direct`'s record:
  - `a_job_with_no_identity_is_given_one_and_filed` (the design's second ending): approved with the identity
    `movie 900001`. `Filed` at `movie-direct`'s final path. The plan's identity step is `reviewed` at 1.00.
    `tmdb-record.json` is that film's record, `review.json` holds the identity, and the remembered file holds it.
  - `an_identity_tmdb_does_not_answer_for_is_refused_and_nothing_changes`: the URL fails with a timeout: sentence 18's
    first form; no `review.json`, no `tmdb-record.json`; `NeedsReview`; a second try after the URL answers files the
    job.
  - `an_identity_tmdb_does_not_have_is_refused` (a 404, the second form), and
    `an_identity_answer_without_a_token_is_refused`.
  - `a_tv_identity_is_refused_before_tmdb_is_asked`: sentence 17, and no request for `/tv/`.
  - `a_second_answer_while_tmdb_is_asked_is_refused`: the URL is held with `h.http().gate(..)`: sentence 21; after the
    gate opens the first request is accepted.
  - `a_job_discarded_while_tmdb_is_asked_takes_no_answer`: discarded behind the gate: the request is refused, and
    neither file is written.
  - `a_restart_after_the_answer_files_the_job_under_its_new_identity`.
  - `a_job_with_two_plausible_films_is_given_the_second_and_filed`, on `movie-direct-two-films`: the sheet's identity
    item lists both films; the answer is the word `2` through `answers_of`; the test answers `record_url(movie 900002)`
    with a made-up record. `Filed` in the folder of the 1961 film.
  - `a_filed_jobs_identity_is_changed_and_its_file_moves`: `movie-direct` filed, then `refinalise` with another made-up
    film whose record the test answers, while a second job holds the file-phase slot (`second_rip_holds_the_slot`).
    While it waits, `tmdb-record.json` is still the first film's. Once the slot is free the job is `Filed` again, its
    file is in the new film's folder, the earlier file is gone, and `tmdb-record.json` is the new film's.
  In `engine_ipc.rs`: the two tests of Task 7 lose their `identity` case.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_unsure identity`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: an identity answer is checked with TMDb before it is taken`.

### Task 12: `lazymkvctl review` asks the titles

**Files:**
- Modify: `crates/ctl/src/review_cmd.rs`

**Interfaces:**
- Consumes: `review_doc::{question, letter_word, answers_of}`, `naming::cut_name`, `ReviewDoc.only_discard`.
- Produces: the guided questions for title items (sentences 5 and 6), the one-line words `feature`, `not_wanted` and
  `cut <name>` for the ID `<key> title` (or `title` on a one-title job), the order of T34-R17, the TV question
  (sentence 10), and sentence 11.

- [ ] **Step 1: Write the failing tests**, with the scripted peer of the file's tests and hand-made documents:
  - `guided_title_answers_send_every_titles_role`: input `f`, `c`, `Extended Cut`, `y`: one `review_action` whose
    `overrides.titles` holds `feature` for title 0 and `cut` named `Extended Cut` for title 1. The repeat line names
    only what differs from how the items stand: `--answer "t01-00801 title=cut Extended Cut" --yes`.
  - `the_one_line_form_sends_the_same_request_as_the_guided_answers`.
  - `one_title_named_on_the_command_line_keeps_the_others_as_they_stand`.
  - `a_cut_name_that_is_empty_or_too_long_is_asked_again`: Enter, then 33 letters, then a name: sentence 6 is printed
    three times and the last name is sent.
  - `a_title_marked_not_wanted_is_not_asked_its_tracks`: no track question follows for that title, and no track answer
    is sent for it.
  - `enter_at_every_title_question_changes_nothing`, and `input_that_ends_in_a_title_question_sends_nothing`.
  - `a_tv_job_is_only_asked_whether_to_discard_it`: the sheet, then sentence 10; `n`, Enter and the end of the input
    print `Nothing was changed.` and send nothing; `x` goes on to the discard question.
  - `without_a_terminal_the_hint_names_the_new_ids` (sentence 11); the two existing tests that assert today's hint
    are brought to it, and the filed job's hint gains the same two IDs.
  - `subtitle_lines_go_to_standard_output_only` still passes with a titles point on the sheet.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-ctl --locked --offline review_cmd`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-ctl -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `ctl: review asks which title is the film, a named cut or not wanted`.

### Task 13: `lazymkvctl review` asks which film it is

**Files:**
- Modify: `crates/ctl/src/review_cmd.rs`

**Interfaces:**
- Consumes: the ID `identity`, `identity_question` and `DocIdentity.candidates` (Tasks 5 and 6); `identity_search`
  (Task 10), sent on the connection the command already holds (`Peer::ask`).
- Produces: question 7 and its answers. A number picks from the list last shown (the sheet's, or the latest search's
  first ten). `movie <id>` is taken as typed. Any other text is searched, its results are printed as sentence 3's
  rows, and the question is asked again. A TV row cannot be picked (sentence 9). The one-line form takes
  `--answer "identity=movie <id>"` or a number of the sheet's list; the repeat line always prints the `movie <id>`
  form.

- [ ] **Step 1: Write the failing tests:**
  - `a_number_picks_a_film_of_the_sheets_list`.
  - `a_typed_name_searches_tmdb_and_a_number_picks_from_its_results`: the peer receives `identity_search` with the
    text, then one `review_action` whose `overrides.identity` is the picked film.
  - `movie_and_an_id_is_taken_as_typed`, and `a_tv_row_cannot_be_chosen` (sentence 9, then the question again).
  - `a_search_with_no_result_and_a_search_tmdb_does_not_answer_ask_again` (sentence 8).
  - `enter_leaves_the_identity_as_it_is`, and `input_that_ends_in_the_identity_question_sends_nothing`.
  - `the_identity_is_asked_before_the_titles_and_the_tracks` (T34-R17).
  - `the_one_line_form_takes_an_identity`, and `a_refusal_of_the_engine_is_printed_and_exits_1` (sentence 18).
- [ ] **Step 2: Run** `CARGO test -p lazymkv-ctl --locked --offline review_cmd`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test -p lazymkv-ctl -p fake-tools --locked --offline`. Expected: PASS.
- [ ] **Step 5: Commit** `ctl: review asks which film a job is and searches TMDb`.

### Task 14: The relay hands the earlier plan on, and compare-job covers reviewed titles

**Files:**
- Modify: `crates/engine/src/relay.rs` (the words of `plan --job` and `decide --job`)
- Test: `crates/engine/src/relay.rs`, `crates/fake-tools/tests/compare_job.rs`

**Interfaces:**
- Consumes: `--again` (Task 4); the jobs of Tasks 7 and 11.
- Produces: the relayed `plan` and `decide` gain `--again <job folder>/state.json` after `--overrides`, when both files
  exist. `compare_job.rs`'s helpers `outputs` and `compared` take the title keys to compare.

- [ ] **Step 1: Write the failing tests.** In `relay.rs`: `the_relay_hands_the_earlier_plan_on_with_the_answers`, and
  `a_job_without_answers_gets_no_again`. In `compare_job.rs`, after the pattern of
  `a_reviewed_jobs_relayed_decide_equals_its_decide_json`:
  - `a_job_filed_as_two_editions_compares_with_no_difference`: one `--decide` for each key;
    `compare-job: no difference`.
  - `a_job_with_a_title_not_wanted_compares_with_no_difference`: only the wanted title has a `decide.json`. The output
    is the line `not compared: title t01-00801 has no decide.json`, then `compare-job: no difference`, with exit code 0.
    The relayed `decide` for the other key prints its skipped entry.
  - `a_job_given_an_identity_compares_with_no_difference`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline relay` and
  `CARGO test -p fake-tools --locked --offline --test compare_job`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: the relay hands the earlier plan on, and compare-job covers reviewed titles`.

### Task 15: Whole jobs

**Files:**
- Test: `crates/fake-tools/tests/engine_unsure.rs`, `crates/fake-tools/tests/ctl_engine.rs`,
  `crates/fake-tools/tests/engine_restart.rs`

- [ ] **Step 1: Write the tests.** They are expected to pass on the code of Tasks 1 to 14; a failure is a finding for
  the task that owns the code.
  - `a_two_title_job_held_at_filing_meets_its_own_first_file` (T33-R16): two editions are assigned; a file is put at
    the cut's final path when the second remux starts (`h.on_spawn`), as `engine_file_phase.rs`'s collision-at-filing
    test does. The film is filed, the job is held with `path_collision`, and its sheet has one collision item, for the
    cut. Answered `keep_both`, the job is `Filed`: the film's file was replaced by the job's own new file (`job.log`
    holds `held the job's earlier file, which was replaced`), and the cut is filed under a copy label.
  - `a_second_fix_after_renames_a_cut_and_moves_its_file`: two editions filed, then `refinalise` with the cut renamed:
    the file with the new name is there, the file with the old name is gone, and the film's file is untouched.
  - In `ctl_engine.rs`: `review_over_the_test_pipe_files_two_editions` (the one-line form), and
    `review_over_the_test_pipe_gives_a_job_its_identity` (a search and a pick, with the answers added at run time).
  - In `engine_restart.rs`: `a_restart_while_tmdb_is_asked_loses_the_request_and_the_job_stays_held`, and
    `a_restart_in_the_second_titles_remux_files_both_editions`.
- [ ] **Step 2: Run** the whole run. Expected: PASS. Write the counts to the ledger.
- [ ] **Step 3: Commit** `tests: whole jobs through title and identity answers`.
- [ ] **Step 4: The whole-branch review** (controller): three reviewers by area (core; engine; ctl, relay and tests),
  one fix wave, a re-review of the fixes, and one commit for the wave.
- [ ] **Step 5: Stop for the owner** (prerequisite 2): the word to push and open the draft pull request. Report every
  T34-E ruling with its reason and its cost if wrong.

### Task 16: Notes and close (controller)

**Files:**
- Create: `docs/phase3/unsure-discs.md`
- Modify: `docs/superpowers/specs/2026-11-24-phase-3-design.md` (parts 6.2, 6.4, 6.5, 8.1, 8.3, 8.4, 8.5 and 11, where
  a ruling or an owner's answer changed what they say), `docs/phase3/fix-after.md` (one dated line under "What pull
  requests 4 and 5 take from this one")

- [ ] **Step 1: Read CI** on the pushed head, on the three systems. Fix what it finds before the notes are written.
- [ ] **Step 2: Write the notes**, in the form of `docs/phase3/fix-after.md`: what the pull request delivers, how to
  use it (with one made-up guided review of two rivals and one of a job with no identity), the owner's answers, every
  ruling T34-R and T34-E with its reason and its cost if wrong, known limits, what pull requests 5 to 7 take, and the
  test counts on the Mac and in CI.
- [ ] **Step 3: Amend the design** where the notes say it changed.
- [ ] **Step 4: Run** `scripts/phase0/check-names.sh`, commit `docs: the notes of phase 3's pull request 4`, push, and
  update the pull request's description.
- [ ] **Step 5: Stop for the owner** (prerequisite 3): the pull request is marked ready for review.

## Not in this plan

- `secret unset`, the watchdogs, share loss and deletion when space is short: pull request 5.
- Whole-disc copy, and with it a film of more than `direct_candidates_max` candidates or of none: pull request 6.
- The two-cuts disc on the mini PC, and the owner's reading of its sheet: pull request 7 (design part 14.2, item 2).
- Season answers, episode roles and TV filing: phase 4.
- `docs/phase2/engine.md` still says layer 2 ends with five tests; the workflow has expected six since pull request 3.
