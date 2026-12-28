# A Changed TheDiscDB Is Noticed (PU-6) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-27 ("Accept all"), with U1, U2 and U3 as proposed. Nothing is built. It
is built after step 3 of the menu runtime and PU-3 are merged, by one session that does the tasks in order, because each
task uses the one before it. One fresh reviewer reads the whole branch at the end.

**Goal:** When TheDiscDB answers but lazymkv cannot read the answers for about a day, the job goes on without it, is
held for review, and says that lazymkv needs an update.

**Architecture:** The job's lookup book (`crates/clients/src/chain.rs`) remembers since when TheDiscDB's answers cannot
be read, in the job's `lookup-status.txt`. After the limit the book no longer counts TheDiscDB as pending, so the job
leaves `AwaitingLookup` by the way that exists. A flag tells `core` that the source is missing, and `core` adds a review
reason that always holds the job. One small file in the data folder keeps the time for the whole engine, so later discs
do not each wait a day.

**Tech Stack:** Rust; `lazymkv-core`, `lazymkv-clients`, `lazymkv-engine`, `lazymkv-dev`. No new crate.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, sections 8.1, 8.8, 10.1 and 13, and PU-6 in 16.1.

## The owner's three answers (2026-12-27, all as proposed)

- **U1. How long?** Proposed: 24 hours from the first answer that could not be read. The job asks every hour meanwhile.
  Shorter means a held disc sooner when TheDiscDB only had a bad evening. Longer means finished rips wait on the staging
  drive.
- **U2. Does each disc wait its own day?** Proposed: no. The day counts once for the whole engine. A disc put in on day
  three is held after its rip at once. The count ends as soon as TheDiscDB gives one record that lazymkv can read.
- **U3. Do refusals count as "cannot be read"?** Proposed: yes for an answer that says "moved", "not allowed" or "gone"
  (HTTP 3xx, and 4xx other than 404, 408, 425 and 429). These are what a changed site sends. An error of the site itself
  (5xx), "too many requests", a time-out and no connection are waited for without end, as today.

## Global Constraints

- "When its answers arrive but cannot be read for about a day, the job goes on without that source, is always held, and
  says that lazymkv needs an update."
- "A site that cannot be reached is waited for as today."
- "The self-test gets a row that asks for one disc known to be listed."
- TMDb's lookups keep today's rule: a TMDb answer that is still missing keeps the job in `AwaitingLookup`.
- The repository is public: no title of the owner's discs, job ID, host, path or user name.
- Signed commits, no attribution line. No live request, push or pull request without the owner's word.
- On the Mac only the changed crates are built and tested. The whole workspace is the pull request's CI (the owner's
  rule of 2026-12-27).
- Built after step 3 of the menu runtime and PU-3 are merged: both change files this plan touches (`selftest.rs`;
  `notify.rs`).

## What the code does today

- An answer of 200 that does not parse is `Pending { Unparsed }`. Any status but 200 and 404 is `Pending { Status }`.
  Both are asked again every hour without end (`run_round`, `on_round_done`).
- **A changed answer can also pass for "not listed".** `parse_dischash` reads any JSON object without a filled `titles`
  list as a miss, for example `{"error": "not found"}`. If TheDiscDB renamed `titles`, every listed disc would look
  unlisted, and a film found by its name alone would be filed without TheDiscDB's data and without a word. PU-6 only
  works if this is closed too (Task 1).
- lazymkv follows no redirect, so a moved address answers 301 or 308 and is asked for ever.

## Rulings of this plan

- **PU6-R1. What cannot be read.** A 200 whose body is not empty and is neither a record nor an empty list. A record is
  an object with a `titles` list and a `media` object. An object with an empty `titles` list stays a miss. All 19
  recorded answers, public and private, are records by this rule. The capitalised form of TheDiscDB's data files stays
  as it is.
- **PU6-R2. The day is counted from the first unreadable answer,** by the PC's clock. It ends when every TheDiscDB
  lookup of the job is answered. An hour without connection neither ends it nor counts as unreadable, and a job is never
  given up while one of its TheDiscDB lookups waits for a site that did not answer.
- **PU6-R3. Given up is final for the waiting, not for the source.** The lookups are still asked in every later round of
  the job. When one can be read again before the decision, the job uses it and the reason goes away.
- **PU6-R4. The engine's time** is cleared only by an answer that holds a record. A 404 or an empty list proves nothing.
- **PU6-R5. The reason `thediscdb_unreadable` always holds,** also a disc whose answers are remembered. It stands in the
  point that asks which film or show it is, and an answer to that point settles it.
- **PU6-R6. After an update** a held job is not asked again by itself. The owner answers its sheet, or rips it again.
- **PU6-R7. The time file is not precious.** One that cannot be read counts as absent and is written again.

## The sentences

1. On the sheet: `TheDiscDB's answers can no longer be read, so lazymkv needs an update. What this sheet suggests was
   found without TheDiscDB: please check it.`
2. In `job.log` and `engine.log`, once: `TheDiscDB's answers could not be read since <local time>: the job goes on
   without TheDiscDB. lazymkv needs an update.`
3. In the plan's evidence: `TheDiscDB's answers could not be read: the titles are planned from the scan`.
4. Self-test, good: `TheDiscDB answered and lazymkv can read it`.
5. Self-test, bad: `TheDiscDB answered, but lazymkv cannot read the answer (<reason>): lazymkv needs an update`.
6. Self-test, bad: `TheDiscDB no longer knows a disc it is known to list: lazymkv may need an update`.
7. Self-test, bad: `TheDiscDB could not be asked: <reason>`.

The notification uses the words PU-3 gives a held job, with the first half of sentence 1 as its reason.

## Review Focus

- The PC is off for two days: the first round after the start gives up at once if TheDiscDB is still unreadable, and
  not if it only cannot be reached.
- The engine restarts during the day: the time is kept, not started again.
- One lookup is unreadable and the other timed out: the job waits.
- TMDb is also missing: the job waits for TMDb, and is held afterwards.
- A TV disc, and a film copied whole: both end held, with the reason on the sheet.
- One broken entry at TheDiscDB while others are fine: that job is held after a day; other discs are not touched.

---

### Task 1: What "cannot be read" means

**Files:** Modify `crates/core/src/lookup/discdb.rs` (`parse_dischash`, `parse_discid`),
`crates/clients/src/lookups.rs`; tests in both and in `crates/dev/src/cmd/plan.rs`.

**Interfaces:** Produces `pub fn discdb_unreadable(reason: &PendingReason) -> bool` in `lookups.rs`. The two parsers
keep their signatures.

- [ ] **Step 1: Failing tests.**
  - `an_answer_that_is_no_record_is_an_error_not_a_miss`: `parse_dischash` gives Err for `{"error": "not found"}`,
    `"error"`, `{"media": {}, "disc_titles": [{}]}` and `{"titles": [{"index": 0}]}` (no `media`); the Err starts with
    the shown name and says `the answer is not a disc record`. `Ok(None)` stays for an empty body, `[]`, and
    `{"media": {}, "titles": []}`.
  - `a_disc_id_list_of_things_that_are_no_records_is_an_error`: `parse_discid(r#"[{"id": 1}]"#, ..)` is Err; `[]` and an
    empty body are `Ok(vec![])`.
  - `which_reasons_are_unreadable`: true for `Unparsed`, `Status` 301, 308, 400, 401, 403, 410; false for `Timeout`,
    `Unreachable`, `Status` 408, 425, 429, 500, 503, `Stale`.
- [ ] **Step 2: Run them; they fail.** `cargo test -p lazymkv-core -p lazymkv-clients --lib --locked --offline`
- [ ] **Step 3: Implement.** Old expectations that change: the `{"error": "not found"}` and `"error"` lines of
  `discdb.rs`'s miss test, and the `{"errors": "x"}` cases of `dev`'s `plan.rs`, which become `failed`. A made-up record
  in an old test that holds titles and no `media` gets a `media` object. `hit_rate`'s own rule is the port of a Python
  program and stays.
- [ ] **Step 4: Run again; all pass, the 19 recorded answers among them. Step 5: Commit.**

### Task 2: `core` knows the source is missing and holds the job

**Files:** Modify `crates/core/src/review.rs`, `lookup/mod.rs`, `plan/mod.rs`, `decision.rs`, `review_doc.rs`,
`review_tv.rs`; `crates/dev/src/cmd/plan.rs`.

**Interfaces:** Produces `LookupInputs.discdb_unread: bool` (never true together with `discdb_pending`),
`ReviewReason::ThediscdbUnreadable` (`"thediscdb_unreadable"`, after `IdentityAmbiguous`), and
`ReviewReason::is_identity(self) -> bool`, true for the three identity reasons, which replaces the two-reason `matches!`
in `decision.rs` (one place) and `plan/mod.rs` (two places).

- [ ] **Step 1: Failing tests.**
  - `plan/mod.rs`: `a_plan_without_thediscdb_is_held`: a film found by name at step 4 with `discdb_unread` has the
    reviews `[ThediscdbUnreadable]`, confidence 0.90 and sentence 3. The same with a remembered identity.
  - `plan/mod.rs`: `the_reason_goes_when_thediscdb_can_be_read_again`: `refresh_identity` over readable lookups drops
    it, and over `discdb_unread` lookups adds it once.
  - `decision.rs`: `naming_the_film_answers_the_missing_source`: with `overrides.identity` the decision has no such
    reason; without it the disposition is held.
  - `review_doc.rs`: `the_sheet_says_that_lazymkv_needs_an_update`: the identity point is open with sentence 1 on a film
    and on a show, and Enter keeps the film it found.
  - `dev`: a recording whose status file holds `thediscdb-unreadable 1798400000 given-up` and `dischash unparsed` is
    planned with `discdb_pending` false and the reason; with `waiting`, as pending.
- [ ] **Step 2: Run; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit.**

### Task 3: The lookup book counts the day

**Files:** Modify `crates/clients/src/chain.rs`; `crates/engine/src/restart.rs` (`rebuild_book`).

**Interfaces:**
- `pub const DISCDB_UNREADABLE_LIMIT_S: u64 = 24 * 60 * 60;`
- `pub struct DiscDbUnread { pub since: u64, pub given_up: bool }`, held as `LookupBook.discdb_unread:
  Option<DiscDbUnread>`.
- `pub fn note_discdb(&mut self, now: u64, engine_since: Option<u64>)` on `LookupBook`, called after a round. Every
  TheDiscDB lookup answered: None. Already given up: unchanged. One unreadable: `since` is the earliest of the kept
  time, `engine_since` and `now`; given up when the limit has passed and no TheDiscDB lookup waits for another reason.
  Otherwise unchanged.
- `pub enum DiscDbSeen { Record, Unreadable, Nothing }` and
  `pub fn discdb_seen(before: &LookupBook, after: &LookupBook) -> DiscDbSeen`, what this round learned (PU6-R4).
- `pending()` gives false for TheDiscDB once given up; `lookup_inputs` then sets `discdb_unread`. `status_file` writes
  `thediscdb-unreadable <since> waiting` or `... given-up`; `rebuild_book` reads it back.

- [ ] **Step 1: Failing tests** in `chain.rs`: `a_day_of_unreadable_answers_gives_thediscdb_up` (one second before the
  limit still pending, at the limit not), `a_site_that_cannot_be_reached_is_never_given_up`,
  `one_unreadable_and_one_timed_out_lookup_wait`, `an_answer_that_reads_ends_the_count`,
  `an_older_engine_time_gives_up_at_once`, `a_given_up_lookup_is_asked_again_and_used`. In `restart.rs`:
  `the_time_and_the_giving_up_survive_a_restart`.
- [ ] **Step 2: Run; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit.**

### Task 4: The engine goes on without TheDiscDB

**Files:** Modify `crates/engine/src/store.rs`, `crates/engine/src/steps.rs` (`spawn_round`);
test `crates/fake-tools/tests/engine_file_phase.rs`, `engine_restart.rs`, `engine_copy.rs`, `engine_tv.rs`.

**Interfaces:** Produces `Store::note_discdb(&self, now: u64, seen: DiscDbSeen) -> Option<u64>`: under the writing lock,
clears or sets `<data>/thediscdb.json` (`{"format": 1, "unreadable_since": <unix s>}`) and gives the time that stands.
`spawn_round` calls it after `run_round`, then `book.note_discdb`, saves the status file, and logs sentence 2 when the
job was given up in this round. `on_round_done` and `job.rs` do not change.

- [ ] **Step 1: Failing tests**, with the existing scenario `movie-direct-lookup-unparsed` and `set_now_ms`:
  - `a_day_of_unreadable_answers_holds_the_job_and_says_why`: `AwaitingLookup`; a round 23 hours later still waits; one
    at 24 hours ends in `NeedsReview` with `thediscdb_unreadable`, sentence 2 in both logs once, and nothing filed.
  - `a_day_without_connection_still_waits`: the same with `movie-direct-lookup-down`.
  - `the_next_disc_does_not_wait_a_day`: a second disc after the first was given up is held without `AwaitingLookup`.
  - `a_readable_record_ends_the_count_for_the_engine`: the time file is gone, and a later unreadable disc waits.
  - `the_day_goes_on_over_a_restart`; `a_film_copied_whole_is_held_with_the_reason`; `a_show_is_held_with_the_reason`;
    `approving_the_sheet_files_the_film`.
- [ ] **Step 2: Run; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit.**

### Task 5: The self-test asks for one known disc

**Files:** Modify `crates/engine/src/selftest.rs` (`first_selftest`, `selftest`, one new function); the tests that count
sixteen checks, there and in `crates/fake-tools/tests/engine_ipc.rs`.

**Interfaces:** Produces `pub(crate) fn discdb_check(http: &dyn HttpTransport) -> SelfTestCheck`, named `thediscdb`, the
eleventh of seventeen checks, after `tmdb_token`.

It asks once for the fingerprint `76E63EBB5B66F73B0C37BFAB59B8ABA5`, the John Wick 4K disc of the public corpus. It is
good only when the record names TMDb's film 245891 and its main film is `00001.mpls`. So it also catches a site that
answers 404 to everything, or that renamed a field inside the titles. It sends nothing about the user's discs. If
TheDiscDB's users ever change that entry, the row is wrong until lazymkv names another disc.

- [ ] **Step 1: Failing test** `the_thediscdb_check_reads_one_known_disc`: the corpus answer gives sentence 4; `{}` and
  a 301 give sentence 5; a 404 and another film's record give sentence 6; a time-out gives sentence 7. The start lists
  seventeen checks.
- [ ] **Step 2: Run; it fails. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit.**

### Task 6: Notes, the design's text, one review

- [ ] Write `docs/phase5/changed-thediscdb.md`; amend the design: 8.1 (the lookup bullet and its "Planned" line), 8.8's
  table (the new reason), 10.1 (`AwaitingLookup`), 13 (the self-test) and PU-6 in 16.1; `README.md` where it lists the
  self-test.
- [ ] One review of the whole branch by a fresh reviewer; fix what it finds, tests first.
- [ ] Ask the owner for the push and a draft pull request, so that CI runs the whole workspace on three systems; 0
  failed. Ask for one live self-test on the mini PC after the install.
