# The Disc's Label Suggests Films and Shows (PU-14, second part) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a disc's own name finds no film or show, the review sheet also lists what TMDb finds for the disc's
volume label.

**Architecture:** The engine's review worker (`crates/engine/src/review_build.rs`) already asks TMDb for a record while
it builds a sheet. It now also searches for the label, and `core` adds the results to the sheet's list. Nothing is
saved, so no plan, decision or replay can see a result found this way.

**Tech Stack:** Rust; `lazymkv-core`, `lazymkv-engine`. No new crate.

**Spec:** `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, section 8.1 and PU-14 in 16.1. The owner's answers of
2026-12-27 ("Accept all"): B1, search the label as a suggestion on the sheet; B2, even out accents and "&" only to
order that list.

## Global Constraints

- "A result found only by these two never files a disc by itself."
- One more request to TMDb for each sheet that needs it, and none for any other sheet.
- The numbers of the rows that are listed today do not change.
- The repository is public: no title of the owner's discs, job ID, host, path or user name.
- Signed commits, no attribution line. No live request, push or pull request without the owner's word.
- On the Mac only the changed crates are built and tested. The whole workspace is the pull request's CI.

## Rulings

- **PU14-S1. The search is made while the sheet is built, and is not saved.** The first idea was one more step in the
  lookups, with its own saved file. That would have changed the status file, the restart, the six-month refetch and the
  replay, and a planner could have read it by mistake one day. Cost: the search is made again each time the sheet is
  opened.
- **PU14-S2. When.** The plan has no TMDb ID and no plausible result, the sheet is not built for a film or show the
  owner picked, its identity point can be answered, and the label is worth a search: the disc has a name of its own
  (else the label was searched already), the label is not generic, and it differs from both forms of the name once
  folded.
- **PU14-S3. One request,** for the label's cleaned form.
- **PU14-S4. The rows** come after today's rows, so a number means what it meant. A film or show already listed is not
  repeated. At most five are added: first those whose title equals the label once accents and "&" are evened out, then
  the others in TMDb's order. Each says `<- found by the disc's label`. Enter never takes one. After the review: a
  title that equals the label with its tags kept (`Piranha 3D`) comes before one that equals the cleaned label.
- **PU14-S5. TMDb does not answer:** the sheet is shown without those rows and says so in one sentence.
- **PU14-S6. The number of such a row is not sent unseen** (added after the review): the search is made again for each
  sheet, so `--answer "identity=7" --yes` is refused for such a row, with the film's own ID to give in its place.

## Review Focus

- The label finds the film that the name's list already holds: it is listed once.
- The name is generic, so nothing was searched before: the label's rows are the whole list.
- The show of the last disc filed stays first and stays the default.
- TMDb is slow or down: the sheet still opens.
- A picked film: the sheet built for it asks nothing for the label.

---

### Task 1: The label's query, and evened-out names

**Files:** Modify and test `crates/core/src/lookup/name.rs`.

**Interfaces:** Produces `pub fn label_to_search(name: &DiscName, volume_label: Option<&str>) -> Option<DiscName>` and
`pub fn evenly_equal(result: &TmdbSearchResult, name: &str) -> bool` (`plausible` with "&" read as "and" and accents
dropped on both sides).

- [x] **Step 1: Failing tests.**
  - `the_label_is_searched_only_when_it_says_something_else`: `Example Show: Season Three` with label
    `EXAMPLE_SHOW_S3D2` gives `EXAMPLE SHOW`; None for a name that came from the label, for label `EXAMPLE_SHOW` beside
    the name `Example Show`, for `PIRANHA` beside `Piranha 3D`, for `DVD_VIDEO`, for a blank label and for no label.
  - `accents_and_the_ampersand_are_evened_out`: `AMELIE` fits `Amélie`, `ROMEO AND JULIET` fits `Romeo & Juliet`, and
    the other way round; `plausible` fits neither; `AMELIE 2` does not fit `Amélie`; an empty name fits nothing.
- [x] **Step 2: Run them; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit** with Task 2.

### Task 2: The rows on the sheet

**Files:** Modify and test `crates/core/src/review_doc.rs`; `crates/core/src/review_tv.rs` (`identity_rows`).

**Interfaces:** Consumes `evenly_equal`. Produces `IdentityCandidate.by_label: bool` and
`DocIdentity.label_unanswered: Option<String>` (neither written when empty), and
`pub fn add_label_results(doc: &mut ReviewDoc, label: &DiscName, found: Result<&TmdbSearch, String>)`.

- [x] **Step 1: Failing tests.**
  - `the_labels_results_come_after_the_names_and_say_so`: a list of five, and a label search that holds one of them, a
    person, five other films and a show that equals the label with an accent: ten rows, the first five as before, then
    the equal one, then four in TMDb's order, each with the mark. The number of such a row answers with that film.
  - `a_label_that_finds_nothing_changes_nothing_and_no_answer_is_said`, on a film's sheet.
  - `the_labels_rows_never_take_the_default`, on a show's sheet: the show of the last disc filed stays row 1 and the
    default; a search with no answer is said there too.
- [x] **Step 2: Run them; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit** with Task 1.

### Task 3: The engine asks

**Files:** Modify `crates/engine/src/review_build.rs`; test there and in `crates/fake-tools/tests/engine_unsure.rs`.

**Interfaces:** Consumes `label_to_search` and `add_label_results`.

- [x] **Step 1: Failing tests.**
  - Engine test `the_sheet_lists_what_the_discs_label_finds`: a held film with no identity whose name and label differ:
    the reply holds the label's film, marked; the search is asked once; the job folder's files are the same before and
    after; the job is still `NeedsReview`; picking that film files it.
  - `a_label_search_with_no_answer_still_gives_the_sheet`.
  - `a_job_with_plausible_films_does_not_search_the_label`. (The first test also checks the sheet of a picked film.)
- [x] **Step 2: Run them; they fail. Step 3: Implement. Step 4: Run; all pass. Step 5: Commit.**

### Task 4: Notes, the design's text, one review

- [x] Bring `docs/phase6/untidy-disc-names.md` and the design (8.1's "Planned" line and PU-14 in 16.1) in line.
- [x] One review of the whole branch by a fresh reviewer; fix what it finds, tests first.
- [ ] Ask the owner for the push and a draft pull request, so that CI runs the whole workspace.
