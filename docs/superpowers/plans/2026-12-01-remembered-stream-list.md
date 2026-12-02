# Remembered stream list Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A rip whose scan lists other audio or subtitle streams than a title's remembered answers were given for is held for review with a reason of its own, and those answers are not applied to that title.

**Architecture:** `core::remembered` keeps each remembered title's stream signature list and compares it with the scan title's; `decision::decide` takes the outcome as an input, drops the title's remembered track answers and raises the new review reason; `lazymkv-dev decide` (which the engine's Decide runs) asks `core` where it reads the remembered title today; `core::review_doc` words the reason on the sheet.

**Tech Stack:** Rust workspace (`core`, `dev`, `engine`, `ctl`, `fake-tools`), serde_json. Tests on the Mac, offline:
`env CI=1 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge --test-threads=2`

**Spec:** `docs/superpowers/specs/2026-12-01-remembered-stream-list-design.md`

## Global Constraints

- `core` stays pure: no file, clock or process access.
- The repository is public: no real disc title, job id, host, share or user name. `bash scripts/phase0/check-names.sh` exits 0 before every commit.
- Commits are signed with the owner's key and the noreply identity and carry no agent attribution. Nothing is pushed and no pull request is opened without the owner's word.
- The remembered file's format string stays `lazymkv remembered v1`; the new key is optional, and a file without it behaves exactly as before.
- The new reason's spelling is `remembered_streams_differ`, placed after `subtitle_ambiguous` and before `path_collision`.
- The sheet's sentence, exact: `this rip lists different tracks than your earlier answers for this disc were given for, so those answers were not used. The choices below were made without them.` (The second sentence was "The choices below are lazymkv's own." when this plan was written and built; the owner changed it on 2026-12-02.)
- Never wait for a test run with a `pgrep -f` loop.

## Review Focus

1. A remembered file written before this change (no `streams` key) must decide exactly as before, with no new reason.
2. The eng selection narrows the ripped title: the list is compared over the scan title, never the narrowed one, so an unchanged disc under either selection is not held.
3. A title the owner ignored (role `ignored`) or a remembered title that matches no scan title never raises the reason.
4. A job held with the reason must file when approved: the reason must not make the reducer hold it again after approval.
5. A title with no subtitle item on the sheet must not get an empty, unanswerable subtitles point from the reason.

---

### Task 1: The list, the comparison and Remember

**Files:**
- Modify: `crates/core/src/remembered.rs` (`RememberedTitle`, new functions, tests)
- Modify: `crates/core/src/decision.rs` (`remembered_title`, `remember`'s doc, tests' `RememberedTitle` literals)
- Modify: every other `RememberedTitle { .. }` literal the compiler names (`crates/core/src/plan/mod.rs`, `crates/dev/src/cmd/plan.rs`, `crates/dev/src/cmd/decide.rs`): add `streams: None`

**Interfaces:**
- Produces, in `core::remembered`:
  - `RememberedTitle.streams: Option<Vec<StreamSignature>>`, with `#[serde(default, skip_serializing_if = "Option::is_none")]`, declared after `role` and before `audio`.
  - `pub fn stream_list(streams: &[Stream]) -> Vec<StreamSignature>`: `signature` of every audio and subtitle stream, in order.
  - `pub fn same_streams(remembered: &RememberedTitle, streams: &[Stream]) -> bool`: true when `remembered.streams` is None; else whether it and `stream_list(streams)` hold the same signatures, order aside (compare sorted copies).
  - `pub enum TrackAnswers<'a> { Unmatched, Differ, Given(&'a RememberedTitle) }` (derive Clone, Copy, Debug, PartialEq).
  - `pub fn track_answers<'a>(remembered: &'a Remembered, disc: &Disc, title: u32) -> TrackAnswers<'a>`: `matched_titles(remembered, disc)`'s entry for `title`; `Unmatched` without one or when the disc lacks the title, `Differ` when `same_streams` is false over that scan title's streams, else `Given`.
- `decision::remember` stores `streams: Some(stream_list(&title.streams))` for every remembered title (in `remembered_title`).

- [ ] **Step 1: Write the failing tests** in `remembered.rs`'s tests, on a title built with the module's existing scan-text helpers, holding two identical English PGS streams and two different audio streams:
  - `stream_list_names_the_audio_and_subtitle_streams_in_order`: no video signature; the two PGS streams have positions 0 and 1.
  - `a_title_remembered_without_a_list_is_the_same_streams_whatever_the_scan`: `streams: None` gives true for the full title and for one with a stream removed.
  - `a_missing_an_added_and_a_changed_stream_differ`: with `streams: Some(stream_list(full))`, false for the title without one PGS stream, with a third PGS stream, and with one audio stream's channels changed; true for the full title.
  - `the_same_streams_in_another_order_are_the_same`: the two audio streams swapped gives true.
  - `track_answers_gives_the_matched_title_or_says_the_list_differs`: `Given` for the unchanged disc, `Differ` for the disc without one PGS stream, `Unmatched` for a title number no remembered title matches; on a two-title disc where only title 0 differs, title 1 is still `Given`.
  - `a_remembered_title_without_a_list_writes_no_streams_key_and_reads_back`: JSON of `streams: None` has no `streams` key; JSON without the key reads as None; `Some(list)` round-trips.
  In `decision.rs`'s tests: extend `remember_stores_the_identity_every_planned_title_and_every_track_of_the_job`'s expected `RememberedTitle` with `streams: Some(stream_list(&title.streams))`, and give the other expected literals of `remember`'s tests the same; add `remember_stores_the_list_for_an_ignored_title_too`.
- [ ] **Step 2: Run** `cargo test -p lazymkv-core remembered` (with the environment above). Expected: does not compile (`streams`, `stream_list`, `same_streams`, `track_answers` unknown).
- [ ] **Step 3: Implement** the interfaces above; update the module doc of `remembered.rs` and the docs of `RememberedTitle`, `matched_titles` and `remember` to say what the list is and when answers apply.
- [ ] **Step 4: Run** `cargo test -p lazymkv-core`. Expected: PASS.
- [ ] **Step 5: Commit** `core: a remembered title keeps the list of its stream signatures`.

### Task 2: The reason, the decision and the sheet

**Files:**
- Modify: `crates/core/src/review.rs` (`ReviewReason`, `ALL`, `as_str`, module doc, tests)
- Modify: `crates/core/src/decision.rs` (`DecisionInputs`, `decide`, its doc, tests)
- Modify: `crates/core/src/review_doc.rs` (`sentence`, `kind_of`, `build`, tests)
- Modify: the three other `DecisionInputs { .. }` constructors (`crates/core/src/plan/mod.rs` tests twice, `crates/dev/src/cmd/decide.rs`): `remembered_differs: false` for now

**Interfaces:**
- Consumes: Task 1's `stream_list`.
- Produces:
  - `ReviewReason::RememberedStreamsDiffer`, spelled `remembered_streams_differ`, after `SubtitleAmbiguous`; `ALL` has 16.
  - `DecisionInputs.remembered_differs: bool`: the remembered title matched to this scan title was remembered for another list of streams. When true, `decide` clears `remembered` in its copies of the audio and subtitle facts and adds the reason to the decision's reviews.
  - `review_doc`: `kind_of(RememberedStreamsDiffer)` is `PointKind::Audio`; in `build`'s per-title loop the reason is also raised for `PointKind::Subtitles` when that point has an item. Its sentence is the Global Constraints' text.

- [ ] **Step 1: Write the failing tests.**
  - `review.rs`: the spelling test and the order test cover the new reason (`remembered_streams_differ` between `subtitle_ambiguous` and `path_collision`).
  - `decision.rs`, on `film_disc` or a two-PGS variant of it, with remembered entries that would drop a stream:
    - `a_remembered_list_that_differs_holds_the_title_and_applies_no_remembered_answer`: `remembered_differs: true` with remembered audio and subtitle entries in the facts gives reviews containing `RememberedStreamsDiffer`, disposition `NeedsReview`, no `AudioDrop::Remembered` and no `SubtitleDrop::Remembered`, no track `decided_by` "remembered", and `audio.confidence` 0.95.
    - `a_remembered_list_that_matches_files_as_before`: the same facts with `remembered_differs: false` cover every stream, track confidence 1.00, disposition `AutoFile`, no new reason.
    - `the_owners_answers_still_apply_when_the_remembered_list_differs`: with `overrides` dropping one audio stream, that stream is `AudioDrop::Reviewed` and the reason is still raised.
  - `review_doc.rs`:
    - `the_remembered_reason_opens_the_audio_and_the_subtitles_point`: a held title whose decision carries the reason has an audio point and a subtitles point, each with the reason and a sentence ending in the Global Constraints' text after its label; `render` prints `The choices below were made without them.` on its own line.
    - `the_remembered_reason_opens_no_subtitles_point_without_a_subtitle_item`: a decision with no subtitle item gets the audio point only.
- [ ] **Step 2: Run** `cargo test -p lazymkv-core`. Expected: does not compile.
- [ ] **Step 3: Implement.** Fix every exhaustive `match` on `ReviewReason` the compiler names in any crate; add the arm, never a wildcard.
- [ ] **Step 4: Run** `cargo test -p lazymkv-core`, then `cargo build --workspace --exclude lazymkv-ocr --tests`. Expected: PASS and a clean build.
- [ ] **Step 5: Commit** `core: hold a title whose streams differ from the remembered ones`.

### Task 3: Decide reads it (dev and the engine)

**Files:**
- Modify: `crates/dev/src/cmd/decide.rs` (`remembered_overrides`, `decision_section`, their docs, tests)
- Modify: `crates/fake-tools/tests/engine_file_phase.rs` (two engine tests)

**Interfaces:**
- Consumes: `remembered::track_answers`, `TrackAnswers`, `DecisionInputs.remembered_differs`.
- `remembered_overrides` returns a third value, whether the list differs: `Differ` gives `(None, None, true)`, `Unmatched` `(None, None, false)`, `Given` today's two lists and false. The comparison is over `scanned.streams` through `track_answers(found, typed, scanned.number)`.

- [ ] **Step 1: Write the failing tests** in `decide.rs`'s tests, beside `decide_applies_a_remembered_decisions_track_overrides`, with `remembered_for` given a new last argument for the list (`Option<Vec<StreamSignature>>`):
  - `a_remembered_decision_without_a_list_decides_as_before`: the existing test's assertions hold with `None` (the existing tests pass `None` unchanged).
  - `a_remembered_decision_with_the_scans_own_list_decides_the_same`: `Some(stream_list(scan streams))` gives a decision equal to the one with `None`, under both `all-tracks` and `eng-only`.
  - `a_remembered_decision_for_another_list_is_held_and_not_applied`: the list of the scan title with one stream removed, and with one more stream of an existing signature, each gives reviews containing `RememberedStreamsDiffer`, `needs_review`, and no track decided by "remembered".
  In `engine_file_phase.rs`:
  - extend `a_reviewed_job_is_remembered_when_it_files`: the written file's title has `streams` equal to the scan title's audio and subtitle signatures.
  - `a_remembered_file_for_another_stream_list_holds_the_job`: modelled on `a_remembered_decisions_track_overrides_reach_decide_json`, with a `streams` list holding one more signature than the scan; the job ends `NeedsReview` at the gate, its decide.json's reviews hold `remembered_streams_differ`, and approving it unchanged files it.
- [ ] **Step 2: Run** `cargo test -p lazymkv-dev decide::` and `cargo test -p lazymkv-fake-tools --test engine_file_phase remembered`. Expected: FAIL (the new assertions).
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the workspace command of the header. Expected: PASS.
- [ ] **Step 5: Commit** `decide: a remembered title given for other streams is held, not applied`.

### Task 4: Replays, spec and notes

**Files:**
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (section 5's remembered paragraph; 8.8's table)
- Modify: `docs/phase3/review.md` (T32-E24 and choice 4: ruled, with a pointer)
- Create: `docs/phase3/remembered-streams.md` (the rule, the owner's three answers, calls S1 to S7, the replays' result)
- Modify: `docs/phase1/decision-core.md` (RP16: one sentence pointing forward), `docs/phase2/engine.md` if it describes the remembered file's keys

- [ ] **Step 1: Run the replays** and record each command and its result in `docs/phase3/remembered-streams.md`: the workspace tests (which hold `compare_job` and the `lazymkv-dev decide` goldens); `lazymkv-dev decide` and `plan` on every corpus recording that has a remembered file, on this branch and on `origin/phase-3-review`, with the two outputs compared byte for byte.
- [ ] **Step 2: Amend spec 5:** after "position among identical streams)" add that each title also holds the list of its audio and subtitle stream signatures as scanned, that a later scan's title whose list holds other signatures gets none of that title's track answers and the review reason `remembered_streams_differ`, and that a file without the list applies as before. Amend the sentence "A remembered decision sets the confidence it covers to 1.00" only by reference. Add the reason's row to 8.8's table: raised by 5.
- [ ] **Step 3: Write the notes;** mark T32-E24 as ruled on 2026-12-01 ("Hold such a job") in `review.md`.
- [ ] **Step 4: Run** `bash scripts/phase0/check-names.sh` (exit 0) and the workspace tests once more.
- [ ] **Step 5: Commit** `docs: spec 5 and phase 3's notes for the remembered stream list`.
