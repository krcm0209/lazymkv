# The Review Page, Pull Request 1: The Answers in One Place — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-30 ("Approve, subagents"), with the recommended answers to the four questions below.

**Goal:** Everything the app's review page needs is in `core` and the engine, and `lazymkvctl review` already runs on it. An answer to a question that has changed since is refused, never used.

**Architecture:** The rules of the conversation leave `crates/ctl/src/review_cmd` and become `core::review_flow`, one piece without input or output. The review document gets facts beside its sentences, and `core::review_words` makes the page's sentences from them. The engine puts a stamp into each document, checks it when an answer comes back, and gives each refusal a code and a place.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-29-app-review-page-design.md` ("the design"), part 9 with the parts it points to: 5.3, 5.4, 6, 7, 8.1, 9.1, 11, 15. Line numbers are those of main at `3ed2a4f7`.

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 4.

1. **Two pull requests in place of one.** 1a is "the document and the engine" (Tasks 1 to 6), 1b is "the conversation and the words" (Tasks 7 to 11).
   - **Recommended: yes.** Two other pull requests change the same files as 1a (krcm0209/lazymkv#152 and the second half of the status page). A smaller one meets them more easily.
   - *The other answer:* one pull request, about twice as long to review.
2. **"Movie" in `lazymkvctl`'s sheet too.** Your word of 2026-12-29 was about the messages, and the status page's second half changes those. The sheet still says "film" in about 40 places.
   - **Recommended: yes** (Task 10). You read every changed sentence before the merge. The problem reports hold no such sentence, so nothing changes there.
   - *The other answer:* the terminal keeps "film", and only the app says "movie".
3. **What `lazymkvctl review` does when the disc changed while you were answering.** Today it sends the old answers, and the engine takes those that still fit.
   - **Recommended:** it says "This job changed while you were answering, so nothing was sent. Here are its questions as they are now.", and starts again with the new sheet.
   - *The other answer:* it only says so and ends.
4. **GitHub.** One draft pull request for each half, and pushes to its branch as the tasks need CI. Merging stays your word each time.

The design promised that `lazymkvctl review` changes in two places only. With this plan it is five: those two faults, points 2 and 3, and one more request. After a whole-disc copy the guided form always sends the movie, as it does for a show today. Without that, a user who agreed to lazymkv's guess gets the same question again.

## Global Constraints

- `v` stays 1 and `DOC_FORMAT` stays. A field may be added, as optional and left out when empty; none is renamed, moved or taken away.
- `core` stays pure: no file, no clock, no thread. The owner thread reads no share.
- The word is "movie". Names in the code, stored keys (`film_audible`), reason codes (`film_too_short`), job files and recorded evidence stay as they are.
- `lazymkvctl review` prints and sends what it does today, but for the five changes named above. A test in `crates/ctl/src/review_cmd/tests.rs` is changed only for one of them, and the commit says which.
- The page's sentences have no title key, no stream number, no command, no path and no "film". The design's sentences are taken letter for letter.
- No log line, error or test holds a real title, server or user name. Made-up names only: "Seven Quiet Kettles", "Marmalade Station", `homeserver`.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`).
- Tests first: each is seen to fail for the stated cause. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. The whole suite runs in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- A macOS job that got no runner is not started again; the report says that its tests did not run. One that ran and failed is a real failure.
- Commits: signed, the owner's identity, no agent lines, and none in the pull requests' texts.
- Subagents get a model by name: Sonnet for Tasks 3 and 10, Opus for the others and for every review.
- krcm0209/lazymkv#152 changes `ipc.rs`, `owner.rs`, `words.rs`, `store.rs` and `lib.rs`; the status page's second half changes `ipc.rs`, `words.rs`, `owner.rs` and `review_cuts.rs`. Whoever is second merges main first. `held_short_line` and `words.rs` are the status page's, not this plan's.
- krcm0209/lazymkv#143 (the status page's first half) names `JobSummary` and `Request::Discard` in full in `crates/app-model`: in the tests' helpers of `src/{incoming,picture,samples}.rs`, and in tests in `src/{asks,session}.rs` and `tests/pipe.rs`. Once it is in main, Task 2 adds `answered: false` and `stamp: None` there and runs `CARGO test --locked --offline -p lazymkv-app-model` too. If this plan's first half is in main first, that pull request adds them. The app's own line for `answered` is the status page's second half's.

## Review Focus

1. A user leaves a question open for an hour, and the disc is answered in another window or decided again meanwhile: nothing of the old answer is saved, and the user is told which of the two happened. (Tasks 2, 8)
2. A user answers the sound, goes back and picks another movie: answers about tracks that are the same stay, "replace the file" for the old movie's file is gone, and is never sent. (Task 7)
3. A user agrees to lazymkv's guess on a disc that was copied whole: the disc does not come back with the same question. (Task 7)
4. A user answers a group of six episodes at once and then leaves out the first of them: the other five keep the answer. (Task 7)
5. The engine is a version newer than the program that reads its document: an unknown fact or code leads to a general sentence or the engine's own text, never to an error. (Tasks 1, 4, 9)

## This plan's rulings (RF-R1 to RF-R20)

Rulings made while building are RF-E1 onwards, in the ledger and the notes.

**The stamp and the refusals**

- **RF-R1. The stamp is made of content, not of the time.** It is two short hashes with a hyphen between them, `answers-decision`, each the first 16 characters of a SHA-1. `answers` covers the bytes of the job's `review.json` (none counts as empty) and whether an answer waits for its turn. `decision` covers the record's `state`, `plan`, `titles`, `collisions` and `notes`. `updated_unix` is in neither, since the record is also written for reasons no user sees. *Cost if wrong:* a needless "something changed".
- **RF-R2. A job that was decided again with the same result keeps its stamp.** Nothing the user has not seen is approved then. The stamp also survives a restart of the engine.
- **RF-R3. The two halves tell the two refusals apart.** Other `answers`: `answered_already`. Same `answers`, other `decision`: `out_of_date`. The stamp is looked at before every other refusal but `no_job`, so a job that is already in the library because somebody else answered says "answered already" and not "not held".
  *Cost:* a job from before the questions on what to keep writes no line for an approval without answers. Once it goes on, its old sheet says `out_of_date`.
- **RF-R4. The owner thread makes the stamp when the request for the document comes in,** from the same record that goes to the worker. Made at the end, it could belong to a later record than the sheet.
- **RF-R5. `answered` begins when the answer is taken,** not while TMDb is still being asked, since the engine can still refuse then. It ends when the job goes on. An update goes out at both moments; today none goes out until the job's turn.
- **RF-R6. A refusal keeps its text and gets `code` and `about` beside it.** An error of a program (an unknown key, a label that does not exist) and a file that cannot be read or written get no code. `about` is an answer ID (`identity`, `season`, `folder`, an item) or a title key; the page finds the place with it.
- **RF-R7. The check still stops at the first problem.** The page finds the others itself, with the same `core` code.

**The document**

- **RF-R8. What only the engine knows is put into the document after `build`,** as `suggest_by_label` does today: stamp, the name for a second file, the day files are kept until, a track's place. `DocInputs` stays as it is, and the replays of `dev` are untouched.
- **RF-R9. One list of tracks for each video, `DocTitle.tracks`,** holds the facts of a track, also of those that no question is about. An item finds its track by its stream number. A second copy of the facts at the item could differ.
- **RF-R10. A fact holds the decision's own structs** (`ShortFilm`, `UnlistedEpisode`, `MisnumberedEpisode`, `OffLength`, `MissingPass`), so no number is copied by hand. A kind of fact that a program does not know reads as `Other`.
- **RF-R11. A track's place is given only for a finished rip whose tracks all matched** (`VerifyReport.tracks_ok`). It is counted among the tracks of the same kind in the staged file, from 1. In every other case, a disc that was copied whole among them, it is left out.
- **RF-R12. "The new one gets a 2 in its name" is asked of the same namer that files it,** with the first number that is free now. If the library does not answer, the name is left out, and the page says "a number". Decide looks again when it files.
- **RF-R13. Files that are moved aside are kept until today plus `retention_days`,** by the job's own settings. That is the cleanup's rule, counted from the answer.

**The conversation**

- **RF-R14. The piece knows questions and choices, not pages.** Season, first episode and the rows are one question of three kinds of fields; `lazymkvctl` asks them one after the other as today. Damage is a question that `lazymkvctl` does not ask: it prints its sentence as today.
- **RF-R15. What may be bad is marked, and each program does its own with the mark.** `Choice.confirm` is on "The new one" and both choices that delete the copy: the page asks a second time. `Field.must_choose` is on a number that TMDb does not list or whose length is far off, on a movie that is too short, on a file in the way and on a damaged copy: the page has nothing chosen there. `lazymkvctl` takes Enter as today, so `proposed` still holds the word that stands.
- **RF-R16. The movie or show goes with the answers of a disc that was copied whole once its question was passed,** by a click, by Next or by Enter. The one-line form (`--answer`) asked nothing, so it sends only what it was given, as today.
- **RF-R17. A file in the way stops counting when its video no longer goes there:** another movie or show, another folder, another version name, another season or number, or the video is left out. Then it is not asked, not listed as missing, and an answer about it is not sent.
- **RF-R18. "The old one" leaves out this video where others are kept, and else is the choice to delete the copy.**

**The words**

- **RF-R19. `docs/phase5/review-words.md` is made by the code** and holds every sentence of `review_words` with made-up names. A test compares the file. The owner reads that page (TO-6), and it can never be out of date.
- **RF-R20. A name from outside** (disc, TMDb, folder, file) goes through `shown_text` before it stands in a sentence, as on today's sheet.

## Files

| File | Holds | Half |
|---|---|---|
| `crates/core/src/refusal.rs` (new) | `Refusal`, `RefusalCode` | 1a |
| `crates/core/src/ipc.rs` | `code` and `about` in an error; `stamp` in two requests; `JobSummary.answered` | 1a |
| `crates/core/src/review_doc.rs`, `review_tv.rs`, `review_cuts.rs` | typed refusals; the document's new fields | 1a; "movie" 1b |
| `crates/core/src/review_facts.rs` (new) | `Fact`, `DocTrack`, `Became`, `NotChangeable`, and how they are made | 1a |
| `crates/core/src/review_stamp.rs` (new) | the stamp and its check | 1a |
| `crates/engine/src/{owner,ipc_server,identity,review_store,review_build,discard}.rs` | codes, stamp, `answered`, what only the engine knows | 1a |
| `crates/ctl/src/peer.rs`, `review_cmd/identity.rs` | the code in `Failure::Refused` | 1a |
| `crates/core/src/review_flow.rs`, `review_flow/{questions,request,tests}.rs` (new) | the conversation | 1b |
| `crates/ctl/src/review_cmd/*.rs` | only asking and printing | 1b |
| `crates/core/src/review_words.rs` (new), `docs/phase5/review-words.md` (new) | the page's sentences | 1b |
| `docs/phase5/review-answers.md` (new) | the notes | both |

## The codes

`about` is given where the third column names something. The last column is `review_words`' sentence. A sentence with `*` is new; the others are the design's.

| Code | Today's refusals | About | The page says |
|---|---|---|---|
| `answered_already` | the stamp; `already_answered`, `already_refiling` | | This disc was answered already. |
| `out_of_date` | the stamp | | * This disc changed. Here are its questions as they are now. |
| `busy` | `reviews_busy` | | One moment |
| `no_job` | `no_job` | | * lazymkv does not know this disc any more. |
| `not_waiting` | `nothing_to_review`, `not_held`, `not_filed`, `no_discard` | | * There is nothing to answer for this disc now. |
| `step_running` | `discard_running`, `no_rip_again` | | * lazymkv is working on this disc. Wait until it is done, or stop it first. |
| `not_saved` | `discard_not_persisted` | | * lazymkv could not save that. Please try again. |
| `nothing_changed` | `nothing_to_refile` | | You have not changed anything. |
| `copy_gone` | `rip_deleted`, `rip_deleted_early`, `rip_missing` | | * The copy of this disc is gone, so this can't be changed any more. Put the disc in to copy it again. |
| `folder_silent` | `rip_unchecked` | | * The folder for unfinished copies does not answer. |
| `library_folder` | `take_missing_folder` | | * The library folder can't be used. Please check it in the set-up. |
| `tmdb_silent` | `Missed` and `searched` without an answer | `identity` | * TMDb did not answer. Please try again in a moment. |
| `tmdb_unknown` | `Missed` where TMDb has no such record | `identity` | * TMDb does not have that one. |
| `needs_a_name` | `SEARCH_NEEDS_A_NAME` | `identity` | * Type a name to search for. |
| `nothing_to_remember` | `not_held_to_remember`, `no_identity_to_remember` | | * lazymkv can't remember this disc. |
| `not_an_identity` | `identity_of` | `identity` | * Pick a movie or show from the list, or search for it. |
| `not_on_sheet` | `no_item`, "no collision with" | the ID | * This question is gone. |
| `not_a_choice` | `offered`, `extra_takes_no_answer` | the item | * This can't be chosen here. |
| `twice` | `named_twice` | the item | * This was answered twice. |
| `folder_not_in_list` | `no_folder_answer`, `no_such_folder` | `folder` | * Pick a folder from the list, or make a new one. |
| `version_needs_name` | a `cut` without a name | the item | * Give this version a name. |
| `same_name` | two titles with one role and name | the second title | * Two videos have the same name. Give each version its own. |
| `nothing_kept` | "at least one title must be the film", `NOTHING_TO_EXTRACT`, `nothing_to_file`, `no_title_after_copy` | | Choose the video that is the movie. |
| `needs_an_answer` | `unsaid` | the title | * Say what this video is. |
| `not_copied` | `did_not_rip`, `not_in_copy`, `not_offered` | the title | * This video was not copied, so it can't be chosen. |
| `no_sound` | `check_sound`, both texts | the title | Keep at least one sound track with the movie's own sound. |
| `two_first` | two `default` for one title | the second item | * Only one sound track can play first. |
| `no_movie_yet` | `no_film_yet` | | * Choose the movie first. |
| `tracks_later` | `tracks_after_copy` | the item | * lazymkv asks about sound and subtitles after it took the videos from the copy. |
| `other_kind` | `mixed`, `shows_take_episodes`, `films_take_roles` | `identity` | * These answers do not fit a movie. / … a show. |
| `not_an_episode` | `not_an_episode`; a number that needs a season | the item | * Type a number, such as 3, 12-13 or s2e5. |
| `not_a_season` | `NOT_A_SEASON` | `season` | * Type a season number. 0 stands for the specials. |
| `not_a_first` | `NOT_A_FIRST` | `first` | * Type the number of the first episode on this disc. |
| `needs_an_episode` | `no_episode`, `no_number_yet` | the title | * Type an episode number, or leave this video out. |
| `needs_a_season` | `no_season` | `season` | * Type the season first. |
| `same_episode` | two titles with one episode | the second title | * Two videos have the same episode. |
| `other_season` | `stands_in_another_season` | the title | * This video has a number of another season. Type its number again. |

A refusal that has none of these keeps its text alone, and the page shows that text.

---

## Half 1a: the document and the engine

### Task 1: A refusal says what is wrong, and where

**Files:** Create `crates/core/src/refusal.rs`. Modify `crates/core/src/{lib,ipc,review_doc,review_tv}.rs`, `crates/engine/src/{ipc_server,identity,owner,review_store,review_build}.rs`, `crates/ctl/src/peer.rs`, `crates/ctl/src/review_cmd/identity.rs`, the callers in `crates/dev` and `crates/ctl/examples/keep_ask.rs`.

**Interfaces:** Produces:

```rust
// refusal.rs
#[serde(rename_all = "snake_case")]
pub enum RefusalCode { AnsweredAlready, OutOfDate, /* one for each row of "The codes" */ #[serde(other)] Other }
impl RefusalCode { pub const ALL: &'static [RefusalCode]; }        // without Other
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal { pub message: String, pub code: Option<RefusalCode>, pub about: Option<String> }
impl Refusal {
    pub fn new(code: RefusalCode, message: impl Into<String>) -> Refusal;
    pub fn about(self, place: impl Into<String>) -> Refusal;
}
impl From<String> for Refusal { /* no code, no place */ }
impl fmt::Display for Refusal { /* the message */ }
// ipc.rs
pub fn reply_error(id: Option<u64>, refusal: &Refusal, problems: &[SettingsProblem]) -> String;
Reply::Error { id, message, problems, code: Option<RefusalCode>, about: Option<String> }
// ctl peer.rs
Failure::Refused { message: String, problems: Vec<SettingsProblem>, code: Option<RefusalCode> }
```

- [ ] **Step 1: Write the failing tests.** `refusal.rs`: `each_code_has_its_own_word_and_reads_back` (over `ALL`), `an_unknown_code_reads_as_other`. `ipc.rs`: `a_refusal_without_a_code_writes_the_line_of_today` (today's exact line of the test at 1852), `a_refusal_with_a_code_writes_it_after_the_problems`:

```rust
let refusal = Refusal::new(RefusalCode::NoSound, "no sound").about("t00-00801");
assert!(reply_error(Some(3), &refusal, &[])
    .ends_with(r#""payload":{"message":"no sound","problems":[],"code":"no_sound","about":"t00-00801"}}"#));
```

  `review_doc.rs` and `review_tv.rs`: `each_refusal_has_its_code_and_place`, one table for each file with the answers that bring each row of "The codes" that `core` gives, today's text, the code and the place. The tests that pin the texts stay, comparing `.message`.
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-core refusal:: ipc::`.
- [ ] **Step 3: Implement in `core`.** The checks and word readers give `Result<_, Refusal>`: `offered`, `stream_of`, `identity_of`, `answers_of`, `answers_given`, `folder_answer`, `check_folder_word`, `check_titles`, `check`, `check_after`, `check_sound`, `copy_refusals`, and in `review_tv` `episode_answer`, `season_answer`, `first_answer`, `every_title_named`, `check_episodes`. The functions that only make a text (`no_item`, `unsaid`, `mixed` and the like) give the `Refusal` with its code, so a caller cannot forget it. `build` and `build_to_check` give `Refusal` too, for `nothing_to_review`. No text changes.
- [ ] **Step 4: Implement in the engine and `lazymkvctl`.** `Owner::reply` takes `Result<Value, Refusal>`; `?` turns every other `String` into one without a code. The functions of `ipc_server.rs` in the table give `Refusal`. `Missed.refusal` and `searched`'s error are `Refusal`s with `tmdb_silent` or `tmdb_unknown`. `identity.rs` of `lazymkvctl` asks for the code `TmdbSilent` in place of the text `TMDB_SILENT`, and the const goes.
- [ ] **Step 5: Engine test.** `crates/fake-tools/tests/engine_review.rs`, `a_refused_answer_names_its_code_and_its_place`: a job of `hold_two_subs` is sent an unknown item, a word the item does not offer and a title that is left without sound; each error line has the code and the place, and `review.json` is not there.
- [ ] **Step 6: Run, pass.** `CARGO test --locked --offline -p lazymkv-core -p lazymkv-ctl`, `-p lazymkv-engine ipc_server:: identity:: review_store::`, `-p lazymkv-fake-tools --test engine_review --test ctl_engine`.
- [ ] **Step 7: Commit** `feat: a refused answer says what is wrong and where`.

### Task 2: The stamp, and "answered"

**Files:** Create `crates/core/src/review_stamp.rs` (in `core`, which has `sha1` already, so `Cargo.lock` stays as it is). Modify `crates/core/src/{lib,ipc,review_doc}.rs`, `crates/engine/src/{owner,review_build}.rs`, `crates/ctl/src/review_cmd/{one_line,discard,mod}.rs`.

**Interfaces:** Consumes `Refusal`. Produces:

```rust
// review_stamp.rs
/// `review`: the bytes of the job folder's review.json, empty without one. `waits`: an answer waits for its turn.
pub fn stamp(record: &JobRecord, review: &[u8], waits: bool) -> String;
/// None: go on. The refusal's code is AnsweredAlready or OutOfDate (RF-R3).
pub fn refused(job: &str, given: Option<&str>, now: &str) -> Option<Refusal>;
// review_doc.rs, in ReviewDoc, last, left out when None
pub stamp: Option<String>
// ipc.rs
Request::ReviewAction { .., stamp: Option<String> }, Request::Discard { .., stamp: Option<String> }
JobSummary { .., /* last, left out when false */ pub answered: bool }
```

The engine's texts: `job <id> was answered already` and `job <id> changed since this sheet was made; ask for it again`.

- [ ] **Step 1: Write the failing tests.** `review_stamp.rs`: `the_stamp_is_the_same_for_the_same_content` (another `updated_unix`, `tuning_copy`), `each_thing_a_user_was_shown_changes_the_stamp` (state, a title's decision, a collision, a note, the plan: the second half; `review.json`, `waits`: the first), `the_two_halves_tell_the_refusals_apart`, `a_stamp_that_cannot_be_read_is_out_of_date`. `ipc.rs`: `a_request_without_a_stamp_reads_as_today`, `a_summary_without_an_answer_writes_the_line_of_today`.
- [ ] **Step 2: Write the failing engine tests** in `engine_review.rs`:
  - `an_answer_to_an_old_sheet_is_refused_and_nothing_is_saved`: the sheet is asked for, a second client approves, the disc files and is held again for another reason; the first client's approval gets `answered_already`; `review.json` and the record are byte for byte as before.
  - `a_job_decided_again_with_another_result_is_out_of_date`: `retry` of the decision with another file in the library, code `out_of_date`; `discard` with the same old stamp is refused too, and the staging folder is there.
  - `a_job_decided_again_with_the_same_result_takes_the_old_sheet`.
  - `a_program_without_a_stamp_is_treated_as_today`.
  - `an_answer_can_be_corrected_while_the_disc_waits_for_its_turn`: another job holds the slot; answer; ask anew; answer again; both counted, the later one wins.
  - `an_answered_disc_says_so_until_it_goes_on`: with the slot held, one `job_update` with `answered: true` follows the approval, the snapshot of a new client has it, and the update after the slot is granted has not. The same for an approval without any answer. A `retry` that waits for the slot never sets it. An event that could not be delivered (`h.refuse_persists`) takes it back.
  - `engine_restart.rs`, `the_stamp_survives_a_restart`; `engine_refile.rs`, `a_change_of_a_filed_movie_needs_its_present_stamp`.
- [ ] **Step 3: Run, fail.**
- [ ] **Step 4: Implement.** `Owner::stamp_of(&self, id: &str) -> Option<String>` reads `review.json` from the local job folder; `Owner::waits_with_answer(&self, id: &str) -> bool` is true for a held or filed job with `ReviewApproved` or `ReFinalise` in `slot_events`, or in `placed`. `review` hands the stamp to `ReviewJob`, `build_review` puts it into the document. `review_action` (both actions) and `discard` call `refused` right after `no_job`. `with_sentence` sets `answered`. The job is published wherever this changes without a transition: after `wait_for_slot` in `take_approval`, `refile_kept` and `approval` (an approval with nothing in it) when the job still waits, and in `refile_not_saved`, `give_place_back` and `grant_next`'s undelivered event. `lazymkvctl` sends the document's stamp with `review_action` and with the discard of its review; the command `lazymkvctl discard`, which shows no sheet, sends none.
- [ ] **Step 5: Run, pass.** `-p lazymkv-core ipc:: review_stamp::`, `-p lazymkv-ctl`, `-p lazymkv-fake-tools --test engine_review --test engine_restart --test engine_refile`.
- [ ] **Step 6: Commit** `feat: an answer to an outdated sheet is refused, and an answered disc says so`.

### Task 3: What the sheet was made for

**Files:** Modify `crates/core/src/review_doc.rs`, `crates/core/src/review_doc/tests/choices.rs`, `crates/ctl/src/review_cmd/tests.rs` (literals).

**Interfaces:** Produces, in `ReviewDoc`, each left out when None:

```rust
pub built_for: Option<BuiltFor>,
pub disc_name: Option<String>,         // the scan's volume label
pub struct BuiltFor { pub identity: Option<TmdbIdentity>, pub title: Option<String>, pub year: Option<i32>,
    pub season: Option<u32>, pub first: Option<u32>, /* another than the job's own */ pub another: bool, pub all: bool }
```

`title` and `year` are those of the TMDb record in hand for `identity`, else the plan's when it is the plan's identity.

- [ ] **Step 1: Write the failing tests** (`review_doc.rs`, `review_tv.rs`): `the_sheet_says_what_it_was_made_for` (plain; another movie; a show with season and first episode; no identity), `a_sheet_for_another_movie_has_nothing_of_the_old_one`: a job with `path_collision` and two titles with one path, built for another movie: every `final_path` is None, there is no `Collision` item or point, no `OneName` text, and no point has the reason `path_collision`; `ReviewDoc.reasons` is as before. `a_sheet_for_another_season_keeps_no_old_path` for a show. `the_disc_s_own_name_is_the_scan_s_label`.
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-core review_doc:: review_tv::`.
- [ ] **Step 3: Implement.** In `document`: `not_taken` is also true for each title when `other` is Some, or when `with.season` is another than the title's own; `shared` is empty then; `PathCollision` joins `its_own`.
- [ ] **Step 4: Run, pass,** then `-p lazymkv-ctl` and `-p lazymkv-fake-tools --test engine_tv_sheet --test engine_unsure --test engine_library_folders`. A changed line of `lazymkvctl` here is the first fault of the design's part 9.
- [ ] **Step 5: Commit** `fix: a sheet for another movie shows nothing of the old one`.

### Task 4: Facts beside the sentences

**Files:** Create `crates/core/src/review_facts.rs`. Modify `crates/core/src/{lib,review_doc,review_tv,review_cuts}.rs`, the document literals of `crates/ctl/src/review_cmd/tests.rs`.

**Interfaces:** Produces:

```rust
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Fact {
    Reason { reason: ReviewReason, title: Option<String> },
    ShortMovie { held: ShortFilm, long_enough: Vec<String> },      // the keys of the titles that are
    Unlisted { title: String, held: UnlistedEpisode },
    Misnumbered { title: String, held: MisnumberedEpisode, taken: Vec<u32> },
    LengthOff { title: String, held: OffLength },
    OneName { titles: Vec<String> },
    FolderGone { name: String }, FoldersFound { count: u32 }, FoldersNotListed,
    NoLibraryFolder { kind: Kind },
    NotCopied { count: u32, kind: Kind },                          // the kind the disc was copied as
    NothingThere { title: String },
    NotMeasured { title: String, pass: MissingPass },
    MenuOnMain { title: String, role: Option<AudioRole> },
    NoOwnSound { title: String, why: NoOwnSound },                 // one for each text of `missing_sound`
    CopiedWhole, LeftOpenIsExtra, FilesAsItStands,
    LeftOut { titles: Vec<String>, plays_all: Vec<String> },       // the line above the rows of 6.2
    #[serde(other)] Other,
}
pub struct DocTrack { pub stream: u32, pub kind: StreamKind, pub language: Option<String>, pub codec: String,
    pub object: Option<ObjectAudio>, pub channels: Option<u32>, pub lines: Option<usize>,
    pub became: Became, pub first: bool, pub place: Option<u32> }
#[serde(tag = "as", rename_all = "snake_case")]
pub enum Became {
    KeptSound { kind: Option<SoundKind> }, LeftOutSound { why: AudioDrop, by_rules: bool },
    KeptSubtitles { role: SubtitleRole, commentary: bool, how: String },
    LeftOutSubtitles { why: SubtitleDrop, by_rules: bool },
}
#[serde(tag = "why", rename_all = "snake_case")]
pub enum NotChangeable { Kept { until_unix: u64 }, Gone, NoAnswer, MadeRoom { on_unix: u64 }, #[serde(other)] Other }
// Point: `pub facts: Vec<Fact>`; DocTitle: `pub tracks: Vec<DocTrack>`; ReviewDoc: `pub not_changeable: Option<NotChangeable>`.
// Each is left out when it is empty.
```

- [ ] **Step 1: Write the failing tests.** `review_facts.rs`: `every_reason_is_a_fact_of_its_point` (over `ReviewReason::ALL`, with the made-up jobs the tests of `review_doc.rs` have for each), `a_kind_nobody_knows_reads_as_other`, `the_tracks_of_a_video_are_all_there` (a title with 3 sound tracks and 5 subtitle tracks, two of them dropped for their language and one derived: 8 tracks in the scan's order, `first` on exactly one sound track and on `layout`'s default subtitle), `a_copy_that_is_gone_has_its_day`. `review_doc.rs`: `the_facts_change_no_sentence`: every document that a test there pins has the sentences of today.
- [ ] **Step 2: Run, fail.**
- [ ] **Step 3: Implement.** A fact is made at the place where its sentence is made and from the same values. `points` of a group of episodes carry the facts of each title. After the copy, `tracks` is empty.
- [ ] **Step 4: Run, pass.** `-p lazymkv-core review_`, `-p lazymkv-ctl`.
- [ ] **Step 5: Measure.** The test `a_large_sheet_stays_small` builds 50 titles with 40 tracks each under `all` and asserts that the document's line is below 4 MiB (`MAX_LINE_BYTES`). The number goes into the notes.
- [ ] **Step 6: Commit** `feat: the review document carries facts beside its sentences`.

### Task 5: What only the engine knows

**Files:** Modify `crates/core/src/review_doc.rs`, `crates/engine/src/{review_build,discard,owner,steps}.rs`.

**Interfaces:** Consumes `DocTrack.place`. Produces:

```rust
// review_doc.rs
/// The final path of the title `key` with the copy number `n`, by the namer that files it; None without a path.
pub fn path_as_copy(inputs: &DocInputs<'_>, key: &str, n: u32) -> Option<String>;
// Item, on a collision item, each left out when None
pub second_path: Option<String>, pub file: Option<FileThere>
pub struct FileThere { pub bytes: u64, pub modified_unix: u64 }
// ReviewDoc, left out when None: `pub aside_until_unix: Option<u64>`; the answer of `discard_preview` gets the same key
// beside `kept_files`
```

- [ ] **Step 1: Write the failing tests.** `review_doc.rs`: `a_second_file_is_named_as_decide_names_it`: for each `EditionStyle`, a movie, a version and an episode, `path_as_copy(.., 2)` equals the path that `decide` gives for `keep_both`. `review_build.rs`: `the_first_free_number_is_taken` (2 is there: 3), `a_library_that_does_not_answer_gives_no_name`, `a_track_has_its_place_only_when_all_matched` (a report with one mismatch gives none; one with a removed empty subtitle stream counts without it; a disc that was copied whole gives none). `discard.rs`: `the_preview_says_until_when_files_are_kept`.
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-engine review_build:: discard::`.
- [ ] **Step 3: Implement.** After `build`, in the worker's thread. The place comes from `verify_rip` over the job folder's `mkvmerge.json`, as `Step::staged_report` makes it; the shared part of that function moves out of `Step` so that both call it. Up to `COPY_LABEL_MAX` names are looked at, only under a root that answered, each with `symlink_metadata`.
- [ ] **Step 4: Run, pass,** and `-p lazymkv-fake-tools --test engine_review`.
- [ ] **Step 5: Commit** `feat: the sheet names the second file, the day and a track's place`.

### Task 6: 1a's end

- [ ] **Step 1: Notes.** `docs/phase5/review-answers.md`: the stamp, the codes, the new fields, the rulings made while building, what 1b takes. The spec's 4.5: `stamp`, `code` and `about`. The app's design, 8.1: "Answered. It goes on in a moment." (RC-14).
- [ ] **Step 2: Whole-branch review** (Opus, fresh). The findings are worked in.
- [ ] **Step 3: CI** is green on Ubuntu and Windows. The test counts go into the notes, with a word on macOS.
- [ ] **Step 4: The owner is asked** for the merge by name.

---

## Half 1b: the conversation and the words

### Task 7: `core::review_flow`

**Files:** Create `crates/core/src/review_flow.rs`, `crates/core/src/review_flow/{questions,request,tests}.rs`. Modify `crates/core/src/{lib,review_doc,review_tv}.rs` (what `render` works out alone today, such as which points are open, becomes functions that both use). `changes` and `as_shown` of `crates/ctl/src/review_cmd/episodes.rs` move here in Task 8.

**Interfaces:** Consumes everything of 1a. Produces:

```rust
pub enum By { User, Proposal }
pub enum QuestionId { Identity, Folder, Episodes, Titles, Sound(String), Subtitles(String), Collision(String), Damage } // a title key; a group's first
pub struct Question { pub id: QuestionId, pub open: bool, pub facts: Vec<Fact>, pub titles: Vec<String>, pub fields: Vec<Field> }
pub struct Field { pub id: String /* "identity", "copied", "season", "first", "folder", "whole", "damage" or an item's ID */,
    pub in_doubt: bool, pub must_choose: bool, pub choices: Vec<Choice>, pub proposed: Option<String>, pub given: Option<Given> }
pub struct Given { pub word: String, pub by: By }
pub struct Choice { pub word: String, pub does: Does, pub confirm: bool, pub sends: bool }
pub enum Does { ThisOne, GoOn, DeleteAndRemember, UseFolder, NewFolder, LookAgain, TheMovie, Version, Extra, LeaveOut, Episode, Keep, KeepAsItIs,
    PlayFirst, KeepAsCommentary, LeaveOutAsCommentary, KeepUsual, KeepForDeaf, KeepParts, KeepFurther, Both, TheNewOne,
    TheOldOne, UseAsItIs, AnotherMovie, UseAnyway, DeleteCopy }
pub enum Missing { Identity, Folder, NoLibraryFolder(Kind), Season, Episodes(Vec<String>), Video, SameName(Vec<String>),
    FileInTheWay(String), OwnSound(String) }
pub struct Renewed { pub kept: usize, pub new: Vec<QuestionId>, pub dropped: Vec<String> }

impl Flow {
    pub fn new(doc: ReviewDoc) -> Flow;
    pub fn doc(&self) -> &ReviewDoc;
    pub fn questions(&self) -> Vec<Question>;                       // in the design's order, answered ones included
    pub fn answer(&mut self, field: &str, word: &str, by: By) -> Result<(), Refusal>;   // refused: nothing changes
    pub fn accept(&mut self, field: &str) -> Result<(), Refusal>;   // Next or Enter: the proposal, if there is one
    pub fn take_back(&mut self, field: &str);
    pub fn one_by_one(&mut self, group: &QuestionId);               // "Answer for each episode"
    pub fn wants(&self) -> Option<ReviewWith>;                      // the document has to be asked for with this
    pub fn renew(&mut self, doc: ReviewDoc) -> Renewed;
    pub fn missing(&self) -> Vec<Missing>;                          // what would only hold the disc again
    pub fn changes(&self) -> bool;                                  // for one in the library
    pub fn remembers(&self) -> Option<TmdbIdentity>;                // "Delete this copy and remember the show"
    pub fn deletes(&self) -> bool;                                  // the choice made is "Delete this copy"
    pub fn approval(&self) -> Result<Value, Refusal>;               // review_action's payload, with `named` and stamp
    pub fn discard(&self) -> Value;                                 // discard's
}
```

Words that the sheet does not have: at `identity` a choice's word is `movie ID` or `tv ID`, never the number of a row; `copied` (in Identity, when videos of the right length were not copied) takes `go_on` and `delete_and_remember`; `whole` (in Titles, a too-short movie without a longer video) takes `use` and `another_movie`; `damage` takes `use` and `delete`; a collision takes `keep_old` beside today's two. None of them is ever sent as a word.

- [ ] **Step 1: Write the failing tests,** each over made-up documents:
  - `the_questions_come_in_the_design_s_order`, and `only_open_ones_without_all`; `a_disc_without_a_question_has_none`; `a_damaged_whole_copy_is_a_fact_of_the_videos_and_no_question`.
  - `what_may_be_bad_is_marked`: `must_choose` is set in exactly the five cases of RF-R15; `proposed` is None at a damaged copy and a file in the way, and the number that stands at the two episode cases; `confirm` is set on `TheNewOne`, `DeleteCopy` and `DeleteAndRemember` alone.
  - `the_only_folder_is_proposed`, but not when it is used for something else or a picked one is gone.
  - `next_counts_as_the_proposal_and_a_click_as_the_user_s_word`: the same word by both ways gives the same `overrides`; only the click is in `named`. `keep_it_as_it_is_sends_nothing`.
  - `a_video_left_out_takes_its_questions_with_it`; `a_group_keeps_its_answer_without_its_first_episode`; `one_by_one_makes_a_question_of_each_and_keeps_the_answers`.
  - `a_file_in_the_way_is_no_question_once_its_video_goes_elsewhere`: one case for each of RF-R17; none of them sends the collision's answer or lists it as missing. Back to the first movie: the question is there again, unanswered.
  - `the_old_one_leaves_out_one_video_or_deletes_the_copy`.
  - `another_movie_wants_a_new_document`, `another_season_too`, `a_first_episode_too`; the job's own does not.
  - `answers_that_still_fit_stay_after_a_new_document`: same question, choices and proposal: kept; another list of choices, another proposal or another track at that number: dropped and named in `Renewed`; a folder is kept by its name and not by its place in the list; typed episode numbers stay when the first episode changes.
  - `after_a_whole_copy_the_movie_goes_with_the_answer`, for a movie and a show, each accepted and clicked; `every_video_starts_left_out_but_the_likeliest`; `a_single_line_sends_only_what_it_was_given`: answers without `accept` on the identity.
  - `what_is_missing_is_named`: one case for each `Missing`.
  - `every_request_passes_the_engine_s_own_check`: for every document of this file and each choice of each field, `approval()` is refused, or its `overrides` pass `check_after` on the same document.
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-core review_flow::`.
- [ ] **Step 3: Implement.** The rules are those of `Session` and its files, moved and not written anew. `.superpowers/sdd/2026-12-29-app-review-page/inventory.md` (git-ignored), section 8 C, lists all sixteen with their places. `answer` checks a word with `review_doc::offered`, `identity_of`, `folder_answer` and `review_tv`'s three readers. A title's answer names every title of the sheet, as `answers_for` does. What `core` does not know (that something is being asked, printed or waited for) stays outside.
- [ ] **Step 4: Run, pass.**
- [ ] **Step 5: Commit** `feat: the review's questions and answers in one place`.

### Task 8: `lazymkvctl review` runs on it

**Files:** Modify `crates/ctl/src/review_cmd/{mod,guided,episodes,folder,identity,discard,one_line,tests}.rs`.

**Interfaces:** Consumes `Flow`. `Session` keeps `connector`, `job`, `all`, `input`, `out`, `err` and gets `flow: Flow`; `doc`, `built`, `picked`, `season_given`, `folder`, `by_enter` and `confirmed` go.

- [ ] **Step 1: Write the failing tests** in `tests.rs`:
  - `a_file_is_not_asked_about_once_its_episode_has_another_number`, and the same for a version's name and a season (the second fault). For another movie the test of Task 3 stands.
  - `after_a_whole_copy_enter_at_the_movie_sends_it`: the payload has `identity`; today it has none.
  - `a_job_that_changed_meanwhile_starts_again_with_its_new_sheet`: the first `review_action` gets `out_of_date`; the program prints `This job changed while you were answering, so nothing was sent. Here are its questions as they are now.`, asks for `review` again, prints the new sheet, asks its questions, and sends the new stamp. It does so as often as it is needed.
  - `a_job_that_was_answered_elsewhere_ends_the_review`: the engine's text, exit 1, nothing asked again.
  - `the_one_line_form_reports_an_old_sheet`: the engine's text and `Run the same command again to answer the sheet as it is now.`, exit 1.
  - `crates/fake-tools/tests/ctl_engine.rs`, `the_shared_questions_answer_a_real_engine`: a movie held for its subtitles, a show with a group of episodes and a disc that was copied whole, each answered through the guided form and filed.
- [ ] **Step 2: Run, fail,** all other tests of the crate passing as they are.
- [ ] **Step 3: Implement.** The files keep only the prompts, the order in which the fields of one question are asked, and the printed lines. Logic that `Flow` has is deleted here, not kept twice: afterwards no file of `review_cmd` reads `Point.reasons`, builds `Overrides`, or calls `check` or `answers_of`.
- [ ] **Step 4: Run, pass.** `CARGO test --locked --offline -p lazymkv-ctl`, then `-p lazymkv-fake-tools --test ctl_engine`. `git diff` of `tests.rs` is read line by line: each changed expectation belongs to a named change.
- [ ] **Step 5: Commit** `feat: lazymkvctl review uses the shared questions and notices a changed job`.

### Task 9: `core::review_words`

**Files:** Create `crates/core/src/review_words.rs`, `docs/phase5/review-words.md`. Modify `crates/core/src/lib.rs`.

**Interfaces:** Produces:

```rust
pub fn asks(flow: &Flow, question: &Question) -> String;                    // the sign's large line
pub fn why(doc: &ReviewDoc, fact: &Fact) -> Option<String>;                 // None: another sentence says it
pub fn choice(flow: &Flow, field: &Field, choice: &Choice) -> ChoiceText;   // { head: String, more: Option<String> }
pub fn track(track: &DocTrack) -> TrackText;                                // { name: String, became: String }
pub fn missing(flow: &Flow, missing: &Missing) -> String;
pub fn refusal(doc: &ReviewDoc, code: RefusalCode) -> Option<String>;       // None for Other: the engine's own text
pub fn not_changeable(why: &NotChangeable) -> String;
pub fn video(doc: &ReviewDoc, title: &str) -> String;                       // "Video 2"
pub fn page() -> String;                                                    // all of them, for the owner
```

The words are the design's (6.1 to 6.9, 7, 8.1), those of "The codes", and these new ones:

| Fact | Sentence |
|---|---|
| `identity_unknown` | lazymkv could not find out which movie or show this is. |
| `identity_ambiguous` | lazymkv is not sure which movie or show this is. |
| `title_ambiguous` | Several videos look alike, or the likeliest one is much longer or shorter than the movie. |
| `multiple_features` | More than one video looks like the movie. They may be different versions. |
| `unnamed_cut` | One video looks like another version of the movie, but the disc does not say which. |
| `tv_unmapped` | lazymkv does not know which episodes these videos are. |
| `original_language_missing` | The disc has no sound in the movie's original language. |
| `no_wanted_audio` | The disc has no sound in a language you want. |
| `audio_reference_unclear` | lazymkv is not sure which sound track is the movie's own. |
| `commentary_detected` | One sound track sounds like people talking about the movie. |
| `subtitle_ambiguous` | Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the movie. |
| `remembered_streams_differ` | You answered this disc before, but its tracks are different now. So lazymkv asks again. |
| `copy_hash_errors` | Parts of the copy are not right, so some picture or sound may be damaged. |
| `verify_failed` | The copy of this video failed its check twice, so it may not be complete. |
| `read_errors` | The drive could not read parts of the disc. |
| `MenuOnMain` | The disc's menu calls the main sound track a commentary. / … a track for blind viewers. / The disc's menu points to another sound track as the main one. |
| `NotMeasured` | levels: lazymkv did not measure these sound tracks, so one of them could be a commentary. checksums: the design's sentence (6.5). subtitles: lazymkv did not read these subtitles, so it only knows how many lines they have. |
| `NoOwnSound` | commentary or special: The only sound in your languages is a commentary or something else that is not the movie's own sound. may be: … may be a commentary. without a language: One track does not say its language. It is kept, since it may be the right one. |

- [ ] **Step 1: Write the failing tests:** `every_reason_answer_problem_and_refusal_has_a_sentence` (over `ReviewReason::ALL`, every `Does`, `Missing`, `RefusalCode::ALL`, `Became` with every `AudioDrop` and `SubtitleDrop`, `NotChangeable`; the lists are `match`es without a wildcard, so a new one does not compile without its words), `no_sentence_names_the_inside`: over `page()`, none has a title key (`t\d\d-`), "stream", "lazymkvctl", "--", "title t", "film" in any case, a backslash, or two spaces; each ends with a full stop, a question mark or, for a head, none; `a_fact_nobody_knows_has_the_general_sentence` (`Fact::Other`: "lazymkv was not sure enough to do this by itself. Please look it over."), `names_from_outside_are_cleaned` (a movie's name with a line break and a mark that turns the writing direction), `the_page_of_words_is_current` (compares `docs/phase5/review-words.md` with `page()`).
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-core review_words::`.
- [ ] **Step 3: Implement.** Lengths through `review_cuts::hours_and_minutes`, days through `day_month`, the languages' names through `lang::language_name`; a language without a name is "a language lazymkv does not know".
- [ ] **Step 4: Write the page** with `CARGO test --locked --offline -p lazymkv-core review_words::write_the_page -- --ignored`, an ignored test that writes the file. Read it once from top to bottom as a user would.
- [ ] **Step 5: Run, pass. Commit** `feat: the review page's words`.

### Task 10: "Movie" in the sheet

**Files:** Modify `crates/core/src/{review_doc,review_tv,review_cuts}.rs` (not `held_short_line`), `crates/ctl/src/review_cmd/*.rs`, the tests that pin these texts, found with `grep -rln "film" crates/ctl/src crates/core/src/review_doc crates/fake-tools/tests`. Append the changed sentences, old and new side by side, to `docs/phase5/review-answers.md`.

- [ ] **Step 1: Change the expected texts** in the tests first, and see them fail.
- [ ] **Step 2: Change the texts.** "film" becomes "movie", "Which film" becomes "Which movie", `kind_word` gives "movie". No other word of a sentence changes, but for an article. "Film" in a comment, a name or a key stays.
- [ ] **Step 3: Check.** This prints nothing but the lines of `held_short_line` while the status page has not changed them:

```bash
for f in crates/core/src/review_{doc,tv,cuts}.rs crates/ctl/src/review_cmd/{mod,guided,episodes,folder,identity,discard,one_line}.rs; do awk '/^mod tests/{exit} !/^ *\/\//' "$f" | grep -nE '"[^"]*\b[Ff]ilms?\b' ; done
```

- [ ] **Step 4: Run, pass.** `-p lazymkv-core review_`, `-p lazymkv-ctl`, and the test files of `fake-tools` that changed.
- [ ] **Step 5: Commit** `feat: "movie" in the review sheet`.

### Task 11: 1b's end

- [ ] **Step 1: Documents** (the design's part 15). The spec, section 11: the stamp, and that who decided is `core::review_flow`'s. The phase 3 design, part 6: the document's facts and stamp. `docs/phase5/review-answers.md`: the rulings, and what pull requests 2 and 3 take. That list has the test the page needs from the start: a question that stays open does not cost the connection to the engine.
- [ ] **Step 2: Whole-branch review** (Opus, fresh), with the design's parts 6 and 9 as its list. The findings are worked in.
- [ ] **Step 3: The words go to the owner:** `docs/phase5/review-words.md`, the changed sentences of Task 10, and the new sentences of Tasks 2 and 8.
- [ ] **Step 4: CI** is green on Ubuntu and Windows; counts and a word on macOS in the notes.
- [ ] **Step 5: The owner is asked** for the merge by name. The mini PC is not touched by this plan.

## Where each part of the design is built

| The design says | Task |
|---|---|
| `core::review_flow` (4, 9) | 7 |
| `lazymkvctl review` uses it; the two faults (9) | 8; the first fault 3 |
| For which movie the sheet was built, nothing of the old one (9) | 3 |
| Facts beside sentences, tracks, why nothing can be changed (9) | 4 |
| `core::review_words` and its test (9, 11) | 9 |
| The stamp (9.1) | 2, 8 |
| Code and place (9) | 1 |
| `answered` (9, RC-14) | 2 |
| All tracks and what becomes of each (9) | 4 |
| Disc's own name; second file's name; the day (9) | 3, 5 |
| A track's place in the file (9) | 5 |
| Order, reasons, choices (5.3, 6) | 7, words in 9 |
| What stays after a new document (5.4) | 7 |
| What is still open at the end (7) | 7 |
| Other documents (15) | 6, 11 |
