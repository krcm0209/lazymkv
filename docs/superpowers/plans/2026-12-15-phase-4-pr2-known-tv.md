# Phase 4 Pull Request 2: Known TV Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A TV disc that TheDiscDB maps goes from insertion to filed episodes in a Shows folder with no command, its
season session is stored, and the next disc of the season joins it.

**Architecture:** `core` gains three pure pieces: the sessions of a plan in force (with `release`), the record choice
that takes the disc's kind, and the check for an episode TMDb does not list, made at Decide. The engine stores sessions
as files in its data folder, hands them to the planner, writes them when a TV job leaves the gate towards filing, and
releases them on discard. The lookup chain is told the plan's kind and seasons, so the existing waits (the round after
the eject, `AwaitingLookup`, Decide's refetch) do the rest. The reducer does not change.

**Tech Stack:** Rust (the workspace toolchain, `serde`, `serde_json`), the stand-in tools of `crates/fake-tools` with
scenario folders under `corpus/scenarios/`, GitHub Actions (`ci.yml`).

**Spec:** `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"; its parts 6, 7, 12, 13, 14 item 2,
15.1, 17 and 18). Binding above it: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec") sections 4.5,
5, 7, 8.1, 8.5, 8.8, 8.9 and 12, as pull request 1 amended them. Beside them: `docs/phase3/acceptance.md` ("What is
left for phase 4") and `docs/phase3/unsure-discs.md` ("A TV disc", T34-R10).

This plan covers pull request 2 of the design's part 14. Pull requests 3, 4 and 5 each get their own plan.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC, and this pull request does not use
  it. The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
  LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The whole run is
  `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge`
  (add `--test-threads=2` while another test run shares the machine). A build without `LAZYMKV_OCRS_MODELS` downloads,
  so the prefix is never shortened.
- No new crate: `Cargo.lock` does not change. `main` pins Rust 1.100.1, which the Mac has. Nothing is downloaded.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line. The
  controller makes every commit, and an implementer never commits. After each commit:
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no attribution line. One commit per
  task.
- Nothing is pushed, no pull request is opened and no build is started without the owner's word (prerequisites 1, 3
  and 4).
- Every subagent is given a `model`, the smallest tier that fits: sonnet for Tasks 1, 6, 9 and 10, opus for the other
  tasks and for the whole-branch review. No subagent takes the session's own model by default. A subagent runs a long
  test directly and never waits on it with a `pgrep` loop.
- The repository is public. No title of the owner's discs (other than Pan's Labyrinth), job ID, fingerprint, host,
  share, user name or drive serial in the repository or the ledger; recordings are named by their slugs.
  `scripts/phase0/check-names.sh` exits 0 before every commit. Every value in a new scenario folder is made up
  (`no_scenario_holds_a_clone_value`, ruling RP21). `~/lazymkv-menu-spike/` is never listed and is not read here.
- No subtitle text in any file the engine or a test writes into a job folder, a recording, `job.log`, `engine.log` or a
  push message.
- `core` stays pure: no file, clock, process or network access (RP19). A share is never read on the engine's owner
  thread; the sessions folder is in the engine's own data folder, which the owner thread already writes. A secret's
  value never appears in a log, a reply or an error.
- Every transition is persisted before its actions run (spec 10.1). The protocol stays at `v` 1 (Z4-26). The reducer
  gains no state and no row (design part 13). The review document stays `lazymkv review document v2` in this pull
  request; v3 is pull request 3's.
- The engine never overwrites a library file it did not create in the same job, and deletes nothing inside a library
  root except what spec 7 names. This pull request adds no deletion on a share. It adds one folder under the engine's
  data folder, `sessions\`, and one file per job folder, `sessions.json`.
- A session is advice only (Z4-2): no code path raises a review reason, refuses a request or fails a job because of
  what a session holds or because a session file cannot be read or written.
- The frozen OCR paths (`crates/core/src/subtitle/bitmap/`, T5-R54) are not touched. The engine never writes
  `audio-labels.json` or `subtitle-labels.json` (T5-R15). No layer-2 test is added, so `ffmpeg.yml`'s count stays.
- No test waits for a real limit, and none asserts that something took less than a given time. A whole-job test
  settles (`wait`, `run_until`) before it reads transitions.
- Documents: plain short sentences, no long dashes, lines of at most 120 columns. No Mermaid diagram.
- Rulings made while executing are labelled T42-E1, T42-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-15-phase-4-pr2-known-tv/progress.md` (git-ignored) and carried into the notes by Task 12.
  This plan's own rulings are T42-R1 to T42-R22.

## Owner prerequisites and decisions

| # | What | When |
|---|---|---|
| 1 | Reading this plan, the answer to question 1 (or "as recommended"), and the word to build | before Task 0 |
| 2 | Reading the new sentences as built (Z4-24 asks for it before this pull request is done) | end of Task 11 |
| 3 | The word to push the branch and open it as a draft pull request | end of Task 11 |
| 4 | Marking the pull request ready for review | end of Task 12 |

## Questions for the owner

The plan is written for the recommended answer. Another answer changes only the tasks named.

**Answered by the owner on 2026-12-15: the recommended answer ("As recommended"): 1 (a).** No task changes. The word to
start the build (prerequisite 1) is not given by this answer.

1. **When `episode_unlisted` is checked, if TMDb's season answer comes after the first plan** (the point the design's
   part 7.2 leaves to this plan). The first plan is made while the disc is scanned. The season answer it would need may
   not be there yet: TMDb may be slow or down, and today the chain asks only for the season in the disc's name, so a
   disc named for season 1 whose TheDiscDB entry says season 2 never gets season 2's answer at all. Options:
   - (a) The check is made at Decide, title by title, and never at plan time. Before Decide the engine makes sure the
     season answer of every season the plan names is in hand: it asks for a missing one itself, and while TMDb does
     not answer, the job waits in `AwaitingLookup` like any job with a pending lookup, and decides once it does. So it
     does not matter when the answer came. Nothing is filed under a number that was not checked.
   - (b) The check is made at the first plan and again when the identity is refreshed, with whatever is in hand. A
     season the chain never asked for is never checked, and an answer that comes after the refresh is not seen.
   - (c) The check is made at Decide with whatever is in hand, and the job never waits for the season answer. With
     TMDb down the episodes file unchecked.

   Recommended: (a). It is the only one in which "nobody would have seen it" (Z4-6) cannot happen. Its cost: with TMDb
   down, a mapped TV disc waits after its rip where under (c) it would file. A film already waits the same way for its
   record. Decide is also the one place the replay (`lazymkvctl decide`) reproduces whole, and the reason lands on the
   title's own decision, which pull request 3 needs to show that title's line as open. With (b), Task 2 moves the check
   into `plan` and `refresh_identity`, and Task 5 drops the seasons part. With (c), Task 5 drops the seasons part.

## This plan's rulings

Each is the planner's call where the design is silent or leaves the choice to the builder. "If wrong" is the cost.

- **T42-R1 (what "the season answer is in hand" means).** Decide checks a wanted title whose planned role is an
  episode with a season and at least one number, that TheDiscDB mapped (not a suggestion, not a remembered or assigned
  role), in a job whose answers give no title roles (Z4-27 accepts a number the owner gives). With the show's record
  in hand: a season the record does not list at all counts as listing none of its episodes, so the title is held; a
  season whose answer holds no episode (not fetched, or TMDb answered 404 for it) is "not in hand" and raises nothing;
  otherwise the title is held when any of its numbers is not among the answer's episode numbers. A record that lists
  no season at all raises nothing. Season 0 is checked like any season. If wrong: specials are held more often than
  the owner wants, and one line of `episode_unlisted` changes.
- **T42-R2 (an `episode_unlisted` hold before pull request 3).** The sheet stays v2, so the titles point of a TV job
  is shown as open and "cannot be answered yet", with sentences 1 and 2. `approve JOB` files the job as it stands,
  under TheDiscDB's numbers, and `discard JOB` discards it. Changing the number arrives with pull request 3, which
  also refuses `approve` while an episodes point is open (Z4-3). If wrong: the owner wanted `approve` refused already;
  that is one condition in `only_discard`, and such a job could then only wait or be discarded until pull request 3.
- **T42-R3 (which seasons are asked for).** The chain and Decide's refetch ask for the disc name's season as today,
  and now also for every season the plan's wanted episodes name that the show's record lists. A season the record does
  not list is not asked for. Without a season in the name every listed season is asked for, as today. If wrong: one
  request more or less per job.
- **T42-R4 (a disc is released from every show).** `release` and the function that gives the sessions in force take
  every stored session, not only the plan's show's, and release the disc from all of them. The design says "every
  session of the show". A disc whose show is changed by a later answer then leaves nothing behind under the old show.
  If wrong: nothing the owner sees, since a disc is in one show's sessions.
- **T42-R5 (what `release` leaves).** A session no disc is left in is dropped and its file deleted. A session that was
  closed and held every episode of TMDb's count opens again when a release leaves it short; a session closed while it
  was short (the owner's `sessions close`) stays closed. If wrong: after a discard `lazymkvctl sessions` shows a
  session as open or closed where the owner expected the other, and `sessions close` sets it right.
- **T42-R6 (what is assigned).** The sessions in force take every wanted episode title of the plan that has a season
  and a number, mapped or answered, with no test of how the identity was confirmed: the job is leaving the gate, so
  its answers are accepted. A new session takes TMDb's episode count from the show's record when that is in hand. A
  film plan, or a TV plan with no show, only releases. If wrong: one condition in `sessions_in_force`.
- **T42-R7 (the disc's own entries, Z4-25, in the planner).** The planner releases the disc's own entries from the
  sessions it is given before it reads them, both for where an unknown disc's suggestions start and for the session it
  records in the plan. Pull request 3 does the same when the sheet makes its suggestions. If wrong: a disc ripped again
  starts past its own episodes until pull request 3.
- **T42-R8 (when the engine writes).** The moment is one persisted transition: the event is `DecisionDone` and its
  actions hold `CheckSpace`. That is every way a job leaves the gate towards filing: it passed with no hold, its
  approval was accepted, its fix-after was accepted, and the re-decide after a restart. The engine writes right after
  the transition is persisted and before its actions run, on the owner thread. A write that fails is written to
  `job.log` and `engine.log` (sentence 12) and the job goes on. If wrong: a session is written a step early or late.
- **T42-R9 (a discard when another job of the disc is filed).** A discard releases the disc, unless another job of
  the same disc is `Filed` with a TV plan: then that job's episodes are assigned again, so discarding a second rip of
  a filed disc does not empty the season. If wrong: after such a discard the next unknown disc's suggestions start
  too early, and the final path's `path_collision` holds it (Z4-2).
- **T42-R10 (`sessions.json`).** The engine hands the planner every stored session. The job folder's `sessions.json`
  holds only the sessions of the plan's show, as they were read, and is written by the Plan step only; a plan with no
  show leaves no file and removes an older one. Its layout is `{"format": "lazymkv sessions v1", "sessions": [...]}`,
  each entry a `SeasonSession`. A plan made again reads the same file. If wrong: the file's layout changes; only the
  replay reads it.
- **T42-R11 (a session file that cannot be read).** It is skipped and written to `engine.log` (sentence 11), listed
  by `sessions` with its ID and the error, never overwritten, and removed by `sessions forget ID`. No job fails or is
  held for it. A file under `sessions\` whose name is not `<digits>-s<two or more digits>.json`, or whose content
  names another show or season than its name, counts as unreadable. If wrong: the owner deletes such a file by hand.
- **T42-R12 (what `sessions` answers).** JSON rows, printed like `status` and `history`: `id`, `show_id`, `show`,
  `season`, `episodes` (the numbers taken), `count`, `discs` (how many) and `closed`. `show` is the title of the newest
  job whose plan names that show, or `null`; no title is stored in a session file. No fingerprint is in the answer.
  If wrong: a key is renamed, or the rows become a table.
- **T42-R13 (`session_action`).** The ID is looked up among the files of `sessions\` by name, after a check of its
  form; no path is ever built from other text. An ID that is not stored, or not of the form, is refused with sentence
  8. Closing a closed session is `ok`. `forget` deletes the file and touches no job; a later job of one of its discs
  makes the session again with that disc alone. An action other than `close` or `forget` is refused with sentence 9.
  If wrong: one refusal's words.
- **T42-R14 (the record choice).** `record_to_fetch` takes the kind. Before the first plan the kind is not known and
  the rule is today's (A2). With the kind TV, and several plausible results of which exactly one is a show and every
  other a film, it gives the show; every other case is today's. The planner makes the choice again with its own kind,
  and when a record of another identity is in hand it drops that record and marks the TMDb lookup pending, with
  sentence 14. That pending mark is what starts the round after the eject, the wait in `AwaitingLookup` and the
  refresh before Decide, all of which exist. `refresh_identity` does not change. If wrong: the mark belongs in the
  engine, and the plan of such a disc differs by one sentence.
- **T42-R15 ("`lookup-status.txt` keeps both lines", Z4-32).** The show's record takes the one `tmdb <kind>/<id>`
  line. The film's line is kept as `tmdb-replaced movie/<id> 200`, so every reader that takes "the `tmdb` line" still
  finds exactly one. The book carries it across a restart. An identity the owner gives clears lines as it does today.
  If wrong: the kept line's first word changes; no reader depends on it.
- **T42-R16 (the self-test).** `tv_root` is always one of the checks, after `movies_root`, so there are twelve. Set,
  it is probed like `movies_root`, inside its `.lazymkv-partial`. Unset, it passes with sentence 7, as an unset
  webhook passes. If wrong: the check is left out when unset, and the count is eleven or twelve.
- **T42-R17 (the library read of an episode, Z4-19).** The role decides: for an episode the engine asks only whether
  the final path exists, and lists no folder; a film's read is unchanged. If wrong: nothing the owner sees.
- **T42-R18 (the show and the episodes, Z4-24).** `status` and `history` print JSON, and no job line exists. So the
  sentence is one new key of the job summary, `episodes`, after `title`, written only for a TV plan that names an
  episode, so a film's summary is byte for byte what it was. `title` stays the show's title. The `filed` message of a
  TV job is sentence 5; a film's stays `filed at <path>`. The words are sentences 3 to 5. If wrong: the key moves or
  is renamed, or the words change.
- **T42-R19 (the stand-ins).** Four scenario folders: `tv-mapped-season`, `tv-mapped-unlisted`,
  `tv-name-show-and-film` and `tv-mapped-remux-error`. The harness gains `Harness::with_shows` (a Shows folder, set
  as `tv_root`) and `Harness::answer_disc` (the lookup answers of a second disc). The second disc of the season is
  the harness's synthetic disc with its own TheDiscDB answer. If wrong: names only.
- **T42-R20 (`--sessions FILE`).** It is read strictly, like `--overrides`: a missing file, another format string or
  an entry that is not a session is refused naming the file, exit 2. The relay passes it last, after `--again`, and
  only when the job folder holds the file. If wrong: its place among the relay's words.
- **T42-R21 (what stays for pull request 3).** `ONLY_DISCARD`, sentence 19's refusal of an approval for a TV job that
  cannot be filed, and `check`'s refusals of a TV identity, a season and an episode role are not touched. An unknown
  TV disc is still held and can only be kept or discarded. If wrong: nothing; the design's part 13 gives these to the
  sheet's pull request.
- **T42-R22 (the notes).** They are `docs/phase4/known-tv.md`, in the form of `docs/phase3/unsure-discs.md`.

### New sentences

The sheet (`core`), on the titles point of a job held for `episode_unlisted`:

1. `TheDiscDB gives an episode number that TMDb's season does not list. Filed under that number, a media server that
   reads TMDb may not find the episode. This sheet cannot change the number yet: approving files it as it stands.`
2. One line per held title: `<key>: season <s>, episode <n>; TMDb lists <count> episodes in season <s>.` For several
   numbers `episodes <a> to <b>`. For a season the record does not list: `<key>: season <s>, episode <n>; TMDb lists
   no season <s>.`

The summary, the notification (`core`, `engine`):

3. The `episodes` key of `status` and `history`: `<show> (<year>), season <s>, episodes <a> to <b>`. One number reads
   `episode <n>`. Numbers with a gap read `episodes 1 to 3 and 5`, or `episodes 1, 3 and 5 to 6`. Two seasons are
   joined by `; `: `season 1, episodes 21 to 22; season 2, episode 1`. Season 0 reads `specials`. Without a year the
   brackets go; without a show's title the sentence starts at the season.
4. Made-up examples: `Stand-in Show (2011), season 1, episodes 1 to 4` and `Stand-in Show (2011), specials, episode 2`.
5. The `filed` message of a TV job: `filed <sentence 3> as <n> files under <show folder>`; one file reads
   `as 1 file`. Made up: `filed Stand-in Show (2011), season 1, episodes 1 to 4 as 3 files under M:/Shows/Stand-in
   Show (2011) {tmdb-900201}`.

The self-test:

6. `<tv_root>/.lazymkv-partial takes a write, a rename and a delete` (the existing words, for the new root)
7. `tv_root is not set; a TV disc is held until it is`

The engine's refusals and `lazymkvctl`:

8. `no session <id>`
9. `session_action takes close or forget, not <action>`
10. `invalid choice: '<action>' (choose from 'close', 'forget')`, and `the following arguments are required: ID`

`job.log` and `engine.log`:

11. `sessions: <file name> is not read: <error>` (`engine.log`)
12. `sessions: <id> could not be written: <error>` (`engine.log` and the job's `job.log`)
13. `sessions: <id> holds this disc's episodes <a> to <b>` (the job's `job.log`, at the gate; the numbers read as in
    sentence 3), and `sessions: this disc's episodes were released` (at a discard that released any)

The plan's evidence (`core`) and `lookup-status.txt`:

14. `the record is chosen again with the disc's kind (8.1): tmdb tv/<id> in place of tmdb movie/<id>, which the next
    lookup round asks for`
15. `this disc's own entries in season session <file> do not count as taken (8.5)`
16. `tmdb-replaced movie/<id> 200` (a line of `lookup-status.txt`)

## Where each part of the design is built

| The design (part 14, item 2) | Task | The test that pins it |
|---|---|---|
| The Shows folder is set (7.1) | 4 | `a_mapped_tv_disc_files_its_episodes_with_no_command` |
| The self-test's probe of `tv_root` (7.1) | 4 | `a_selftest_probes_the_shows_folder_when_it_is_set` |
| An episode's one library read (7.1, Z4-19) | 4 | `an_episode_reads_only_its_final_path` |
| The path of a mapped disc (7.2) | 4, 11 | `a_mapped_tv_disc_files_its_episodes_with_no_command` |
| `episode_unlisted` (7.2, Z4-6) | 2, 5 | `an_episode_the_season_answer_does_not_list_is_held` |
| When it is checked (question 1) | 2, 5 | `a_season_answer_that_comes_late_is_waited_for_before_the_job_decides` |
| The show and the episodes (7.2, Z4-24) | 10 | `the_summary_names_the_show_and_the_episodes` |
| The session file and its format (7.3) | 7 | `a_session_is_written_with_its_format_first_and_read_back` |
| Sessions in force, `release` (7.3, 13) | 1 | `a_second_disc_joins_the_stored_session_and_the_last_disc_closes_it` |
| Written at the gate and at a fix-after (7.3, Z4-1) | 8 | `a_tv_job_that_leaves_the_gate_writes_its_session` |
| Released on discard (7.3) | 8 | `a_discarded_tv_job_releases_its_episodes` |
| The disc's own entries (7.3, Z4-25) | 1 | `a_discs_own_entries_do_not_count_as_taken_when_it_is_planned_again` |
| `sessions` and its two actions (7.3, 12, Z4-17) | 9 | `sessions_close_and_forget_over_the_test_pipe` |
| `sessions.json`, `--sessions FILE` (7.3, 12, Z4-18) | 6, 7 | `compare_job_agrees_on_a_tv_job_that_read_a_session` |
| The show's record (7.4, Z4-14, Z4-32) | 3, 5 | `a_tv_disc_whose_name_a_film_shares_gets_the_shows_record` |
| The stand-ins (15.1) | 4, 5 | `no_scenario_holds_a_clone_value` |
| The ending (14 item 2) | 11 | `a_second_disc_of_the_season_joins_the_stored_session_and_closes_it` |
| Every plan that changed (13, Z4-30) | 12 | the notes' list |

## Review Focus

1. A session file that is damaged, half written, from another program, or named unlike its content: no job fails or
   is held, the file is never overwritten, `sessions` shows it and `sessions forget` removes it. Tests in Tasks 7
   and 9.
2. A `session_action` whose ID is not a stored session: path text (`..\x`, an absolute path), an empty string, a name
   that ends in `.json`, a number too long for the type. Each is refused with sentence 8 and nothing outside
   `sessions\` is touched. Tests in Task 9.
3. A restart at a bad moment: after the gate's transition is persisted and before the session is written; after a
   discard is persisted and before the release; while the show's record of part 7.4 is being fetched. The session is
   written at the re-decide and the record is asked for again: tests in Tasks 5 and 8. A release lost in that one
   window leaves entries that are advice only and that `sessions forget` removes; the notes name it as a known limit.
4. One disc more than once: a filed TV disc ripped again (its own entries do not push it on, and discarding the second
   job leaves the season as it was), two discs of a season at the gate one after the other, a disc whose episodes
   span two seasons. Tests in Tasks 1, 8 and 11.
5. Odd answers from TMDb: a season answer that is missing or empty, a show's record that lists no season, season 0, a
   two-episode title with one number unlisted, TMDb down when the show's record is asked for (the film's record is
   not used and the job waits). Tests in Tasks 2, 3 and 5.

---

Branch `phase-4-known-tv` from this plan's commit, which sits on `origin/main` at `b0e9bd7`.

What reading the code found, for every task:

- `core::plan::tv` has `SeasonSession { show_id, season, discs, assigned, episode_count, closed }` with `new`, `get`,
  `next_unassigned` and `file_name()` (`<show_id>-s<NN>.json`), and `find`, `suggest`, `assign` and `close`. There is
  no `release`. `find` with a season gives the session open or closed; without one, the show's only open session.
- `core::plan::plan` computes the kind before `identify`, drops a record that is not the identity's, uses
  `tv::find(inputs.sessions, ..)` for an unknown disc and `join_session` for `Plan.session`. `made_again` keeps the
  earlier plan's `kind` and `session`. Every caller passes `sessions: &[]`: the engine's Plan step
  (`crates/engine/src/steps.rs`, `fn plan`), `lazymkv_dev::cmd::plan::plan_doc` (which the engine's `planned_again`
  and the relay also run through), and the tests.
- `core::lookup::record_to_fetch` takes no kind; its one production caller is `wanted` in
  `crates/clients/src/chain.rs`. `run_round` replaces a record of another identity in hand, drops every `Season(_)`
  state, and asks `seasons_to_fetch(record, name)`: the name's season, else every season the record lists.
- A later round runs only for a plan whose `identity.lookup_pending` is true: the round after the eject
  (`owner.rs`, `grant_next`), the hourly round in `AwaitingLookup`, and Decide's refresh (`steps.rs`, `fn decide`,
  through `refreshed_plan`). `LookupBook::pending()` never compares the record in hand with the one wanted.
- Decide calls `refetch_stale` (`crates/engine/src/file_phase.rs`), whose owed-season path (`owed_by_book`) fetches
  seasons that are `Pending` in the book; an owed season it cannot fetch is `for_decide`'s Err, which in `Inspecting`
  becomes `LookupPending`. Decide's `DecisionInputs.record` holds the seasons the book merged.
- `lookup-status.txt` is written from the book by `status_file`. `status_record` (`crates/clients/src/refetch.rs`)
  takes the first `tmdb` line, `restart::rebuild_book` maps every `tmdb` line to the record, and `dev`'s
  `lookup_statuses` keys on a line's first word. `identity::save_record` removes every `tmdb ` and `season-` line.
- `core::decision::decide` builds a title's reasons from the plan's, the two track rules' and the rip's, and adds
  `tv_unmapped` when an episode has no season or number. `filing` builds an episode's path only with a show's record
  and a configured `tv_root`. `core::review::ReviewReason` has 16 values in spec 8.8's order (`ALL`).
  `core::review_doc` has exhaustive `sentence` and `kind_of`, shows a TV job's titles point with no item and
  `answerable: false`, and `open_words` already says "One point is open and cannot be answered yet."
- The gate is in the reducer (`crates/core/src/job.rs`): every way towards filing is a `DecisionDone` whose actions
  hold `CheckSpace`. The owner persists a transition in `persist_transition` (`owner.rs`) and then runs its actions
  (`perform`). A discard feeds `ReviewDiscarded`, whose action `DeleteJobData` runs `delete_job_data`.
- `crates/engine/src/store.rs` writes `remembered\<fingerprint>.json` with `write_remembered`: the `writing` lock,
  `create_dir_all`, a refusal of a foreign file, the format key first, `lazymkv_platform::write_atomic`. Formats are
  constants in `crates/core/src/record.rs`.
- `settings.tv_root` exists with `movies_root`'s checks. `space::library_root` and the file-phase steps take the root
  of the plan's kind. The self-test (`selftest.rs`, `CheckEnv::selftest`, `first_selftest`) lists eleven checks and
  probes `movies_root` only; two tests pin the eleven names. `file_phase::read_library_facts` always lists
  `film_folder(path)`, which for an episode is the show's folder.
- `status` and `history` print the engine's JSON (`JobSummary`, `crates/core/src/ipc.rs`); three tests pin its keys
  and that `struggling` is last. `filed` is sent once per job; `notify::message` names the first title's path.
- A request's type string is matched by hand in `ipc::parse_request` and `decode_request`; `Owner::on_request`
  matches `Request` exhaustively. `lazymkvctl`'s engine commands are `ENGINE_COMMANDS` (13) and `exchange_of` in
  `crates/ctl/src/engine_cmds.rs`; `secret set | unset` is the model of a two-word command.
- `plan::FLAGS` (7) and `decide::FLAGS` (11) in `crates/dev` are also the relay's lists
  (`crates/ctl/src/lib.rs`, `DECIDE_PATH_FLAGS`; `crates/ctl/src/tests.rs` pins them).
  `file_phase::replay_options` names a job folder's replay files, and `relay::child_words` turns them into flags in a
  fixed order that tests pin.
- The harness (`crates/engine/src/testkit.rs`) copies scenario folders in order, a later file replacing an earlier
  one. Only the first scenario's `disc.json` builds a volume; any other disc name gets a synthetic volume with its own
  fingerprint and the same `scan.txt`, and its lookups are unrecorded until a test adds them with
  `h.http().answer(..)`. Its settings have no `tv_root`. The test
  `a_tv_disc_identified_through_its_seasons_is_held_with_no_path` depends on that and stays as it is.

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-15-phase-4-pr2-known-tv/progress.md` (git-ignored ledger)

- [ ] **Step 1: Check the base.** `git fetch origin`, then `git merge-base --is-ancestor b0e9bd7 HEAD` exits 0. If
  `origin/main` has moved, merge it in (a merge, so no commit is re-dated) and say so in the ledger. Create the branch
  `phase-4-known-tv`.
- [ ] **Step 2: Baseline.** Run the whole run of Global Constraints. Expected: 0 failed. Write the three numbers
  (passed, failed, ignored) to the ledger as N0, with the owner's answer to question 1.

### Task 1: `core`: the sessions of a plan in force

**Files:**
- Create: `crates/core/src/plan/season.rs`
- Modify: `crates/core/src/plan/tv.rs` (`release`), `crates/core/src/plan/mod.rs` (the module, `plan`),
  `crates/core/src/record.rs` (the two format strings)
- Test: the three files' unit tests

**Interfaces:**
- Produces:
  - In `record.rs`: `pub const SESSION_FORMAT: &str = "lazymkv session v1";` and
    `pub const SESSIONS_FILE_FORMAT: &str = "lazymkv sessions v1";` (T42-R10).
  - In `tv.rs`: `pub fn release(sessions: &[SeasonSession], fingerprint: &str) -> Vec<SeasonSession>`. Each session
    comes back without the fingerprint in `discs` and without the entries of `assigned` that carry it, in the order
    given. A session then left with no disc and no entry is left out. `closed` follows T42-R5. A session that never
    held the disc is returned as it was.
  - In `season.rs`:
    - `pub fn sessions_in_force(plan: &Plan, fingerprint: &str, stored: &[SeasonSession], record:
      Option<&TmdbRecord>) -> Vec<SeasonSession>`: `release(stored, fingerprint)`; then, for a plan whose kind is TV
      and whose identity is a show, each wanted title (`Plan::wanted_titles`) whose role is an episode with a season
      and at least one number is assigned with `tv::assign` to the session of that show and season, made with
      `SeasonSession::new` where none is in the list, its count the record's for that season when `record` is that
      show's (T42-R6). The result is sorted by show and season.
    - `pub fn plan_seasons(plan: &Plan) -> Vec<u32>`: the seasons of the plan's wanted episode titles, sorted and
      unique; empty for a film plan.
  - In `plan`: when `PlanInputs.fingerprint` is given, the sessions the planner reads are
    `tv::release(inputs.sessions, fingerprint)`, for `tv::find` and for `join_session` (T42-R7). When that release
    took an entry from the session the suggestions start from, the evidence gains sentence 15.

- [ ] **Step 1: Write the failing tests.**
  - `tv.rs`: `release_takes_a_discs_entries_and_its_fingerprint_from_every_session`,
    `release_leaves_out_a_session_no_disc_is_left_in`,
    `release_opens_a_session_that_was_full_and_leaves_one_closed_while_short_closed` (count 4: four entries of two
    discs and `closed`, one disc released, the result is open; count 4, two entries and `closed`, one disc released,
    the result stays closed), `release_of_a_disc_no_session_holds_changes_nothing`.
  - `season.rs`, with plans built by hand (show `900201`, fingerprints `"disc-one"` and `"disc-two"`):
    - `a_mapped_plans_episodes_are_assigned_to_the_session_of_their_season`: titles 1 (S1E1), 2 (S1E2 and E3) and 3
      (S1E4) with a record whose season 1 has count 8 give one session `900201-s01`, `discs == ["disc-one"]`, four
      entries, episodes 2 and 3 both from title 2, `episode_count == Some(8)`, open.
    - `a_second_disc_joins_the_stored_session_and_the_last_disc_closes_it`: that session stored, a plan of
      `"disc-two"` with episodes 5 to 8 gives two discs, eight entries and `closed`.
    - `a_plan_with_two_seasons_gives_two_sessions`.
    - `a_disc_planned_again_with_other_episodes_leaves_nothing_behind`: the stored session holds episodes 1 to 4 of
      `"disc-one"`; a plan of `"disc-one"` with episodes 1 to 3 gives three entries.
    - `a_disc_moved_to_another_show_leaves_the_old_shows_session` (T42-R4): the old show's session is gone.
    - `a_film_plan_only_releases`, `a_tv_plan_with_no_show_only_releases`.
    - `a_title_with_no_season_or_no_number_and_a_title_not_wanted_are_left_out`.
    - `a_new_session_has_no_count_without_the_shows_record`.
    - `plan_seasons_are_the_wanted_episodes_seasons_once_each`.
  - `plan/mod.rs`: `a_discs_own_entries_do_not_count_as_taken_when_it_is_planned_again` (an unknown TV scan, a
    stored session of the show holding episodes 1 to 3 under the scan's own fingerprint: the suggestions start at
    episode 1 and the evidence holds sentence 15), `another_discs_entries_still_count_as_taken` (the same session
    under another fingerprint: they start at episode 4).
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline season`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** The reopening rule reads the session before the release: closed, a count, and every
  episode from 1 to the count assigned.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-dev --locked --offline`. Expected: PASS, with no change
  to a test that passes `sessions: &[]`.
- [ ] **Step 5: Commit** `core: the sessions of a plan in force, and a disc's release from them`.

### Task 2: `core`: an episode TMDb does not list

**Files:**
- Modify: `crates/core/src/review.rs` (`ReviewReason`, `ALL`, `as_str`, `FromStr`), `crates/core/src/decision.rs`
  (`decide`), `crates/core/src/review_doc.rs` (`sentence`, `kind_of`, `build`), every exhaustive match over
  `ReviewReason` the compiler names
- Test: the three files' unit tests, `crates/core/src/review_doc.rs`'s goldens

**Interfaces:**
- Produces:
  - `ReviewReason::EpisodeUnlisted`, written `episode_unlisted`, placed right after `TvUnmapped` (spec 8.8's table),
    so `ALL` has 17 values.
  - In `decision.rs`: `fn episode_unlisted(planned: &PlannedTitle, role: &PlannedRole, record: Option<&TmdbRecord>,
    titles_reviewed: bool) -> bool`, by T42-R1. `decide` pushes `ReviewReason::EpisodeUnlisted` when it is true. The
    title confidence, the path and the notes do not change (Z4-6: 0.98 stays, and the reason holds the job).
  - In `review_doc.rs`: `kind_of(EpisodeUnlisted)` is `PointKind::Titles`; `sentence(EpisodeUnlisted)` is sentence 1;
    `build` gives the titles point one line of sentence 2 for each title whose decision holds the reason, through
    `point_sentence`'s `more`. The point has no item and is not answerable, as a TV job's titles point is today
    (T42-R2).

- [ ] **Step 1: Write the failing tests.**
  - `review.rs`: `episode_unlisted_reads_and_writes_as_its_word_and_sorts_after_tv_unmapped`.
  - `decision.rs`, with a mapped episode title (season 1) and a show's record whose season 1 answer lists episodes
    1 to 3:
    - `an_episode_the_season_answer_does_not_list_is_held`: episode 4 gives `reviews == [EpisodeUnlisted]`,
      `disposition == NeedsReview`, `confidences.title == 0.98`, and the path is built.
    - `an_episode_the_season_answer_lists_raises_nothing`.
    - `a_two_episode_title_with_one_number_unlisted_is_held` (episodes 3 and 4).
    - `a_season_the_record_does_not_list_is_held` (season 2, the record lists season 1 only).
    - `a_season_whose_answer_is_not_in_hand_raises_nothing` (season 1 listed with a count and no episode).
    - `a_record_that_lists_no_season_raises_nothing`.
    - `season_0_is_checked_like_any_season`.
    - `a_suggested_or_remembered_episode_is_not_checked`, `an_episode_the_owner_assigned_is_not_checked` (overrides
      with a title role).
    - `a_film_is_never_checked`.
  - `review_doc.rs`: a golden `a_mapped_tv_job_held_for_an_unlisted_episode`: one titles point, not answerable, its
    sentence is sentence 1 then one line of sentence 2 (`t02-00803: season 1, episode 4; TMDb lists 3 episodes in
    season 1.`), the head line ends `One point is open and cannot be answered yet.`, and `only_discard` is None.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline unlisted`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-run`, then
  `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline`. Expected: every crate compiles, PASS.
- [ ] **Step 5: Commit** `core: episode_unlisted holds a mapped episode TMDb's season does not list`.

### Task 3: `core`: the record choice takes the kind

**Files:**
- Modify: `crates/core/src/lookup/mod.rs` (`record_to_fetch` and its doc), `crates/core/src/plan/mod.rs` (`plan`),
  `crates/clients/src/chain.rs` (`wanted`, which passes `None` until Task 5)
- Test: the two `core` files' unit tests, `crates/dev/tests/plan.rs`

**Interfaces:**
- Produces:
  - `pub fn record_to_fetch(inputs: &LookupInputs<'_>, kind: Option<Kind>) -> Option<TmdbIdentity>`, by T42-R14.
  - `pub const RECORD_CHOSEN_AGAIN: &str = "the record is chosen again with the disc's kind (8.1): ";` in
    `plan/mod.rs`, the start of sentence 14.
  - In `plan`, on the lookups `identify` is about to be given: when `record_to_fetch(&lookups, Some(planned_kind))`
    names an identity and a record of another identity is in hand, the record is dropped, `tmdb_pending` is set and
    sentence 14 is added. With no record in hand, or the chosen one in hand, nothing changes, so a record TMDb does
    not have (404) never leaves a job pending.

- [ ] **Step 1: Write the failing tests.**
  - `lookup/mod.rs`, over a search with made-up results:
    - `a_tv_kind_takes_the_one_show_among_films` (one show, one film; and one show, two films).
    - `a_tv_kind_with_two_shows_keeps_todays_choice` (two shows and one film give the film; two shows give None).
    - `a_movie_kind_and_no_kind_keep_todays_choice` (one show and one film give the film).
    - `one_plausible_result_is_taken_whatever_the_kind`.
    - `a_reviewed_a_remembered_and_a_discdb_identity_win_whatever_the_kind`.
  - `plan/mod.rs`:
    - `a_tv_plan_with_the_films_record_in_hand_asks_for_the_shows`: an unknown TV scan, a search with one show and
      one film, the film's record in hand: `identity.lookup_pending`, `identity.tmdb` is the show, and the evidence
      holds sentence 14 with both identities.
    - `the_shows_record_in_hand_leaves_nothing_pending`: the same with the show's record and its season answer:
      step 4, 0.90, not pending, no sentence 14.
    - `a_record_tmdb_does_not_have_leaves_nothing_pending`: the same with no record in hand.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline record`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `dev`'s second planning run under G3 (`plan_doc`) stays; check that it gives the same
  plan as the first run for the first test's inputs.
- [ ] **Step 4: Run** `CARGO test -p lazymkv-core -p lazymkv-clients -p lazymkv-dev --locked --offline`. Expected:
  PASS. A recorded plan that changes (a TV recording whose search holds one show and films) is written to the ledger
  by slug, for Task 12's list, and its golden is updated only after the difference is read: it may gain sentence 14
  and nothing else.
- [ ] **Step 5: Commit** `core: the TMDb record is chosen again once the plan gives the kind`.

### Task 4: The Shows folder, and the first stand-in TV disc filed

**Files:**
- Create: `corpus/scenarios/tv-mapped-season/` (`disc.json`, `scan.txt`, `makemkvcon64.json`, the rip texts,
  `mkvmerge.json` and its ident answers, `http.json`, `thediscdb-season-d1.json`, `thediscdb-season-d2.json`,
  `tmdb-tv-answer.json`, `tmdb-season-answer.json`, `tmdb-search-empty.json`),
  `crates/fake-tools/tests/engine_tv.rs`
- Modify: `crates/engine/src/testkit.rs` (`Harness::with_shows`, `Harness::shows`, `Harness::answer_disc`),
  `crates/engine/src/selftest.rs` (`CheckEnv::selftest`, `first_selftest`, the doc comments),
  `crates/engine/src/file_phase.rs` (`library_facts`, `read_library_facts`), `crates/engine/src/steps.rs`
  (`title_doc`)
- Test: `crates/engine/src/selftest.rs`, `crates/engine/src/file_phase.rs`, `crates/fake-tools/tests/engine_ipc.rs`,
  `crates/fake-tools/tests/engine_tv.rs`

**Interfaces:**
- Produces:
  - The scenario `tv-mapped-season`, every value made up. Its own `disc.json` (a name with no season in it). Five
    scan titles: `00801` of 0:44:00, `00802` of 1:28:00, `00803` of 0:44:00, `00800` of 2:56:00 built from the three
    others' clips (the play-all), and `00810` of 0:27:00 (the extra). `thediscdb-season-d1.json` is a series, show
    `900201` "Stand-in Show" of 2011, whose items are: `00801` episode S1E1 "First", `00802` episodes S1E2 and S1E3
    "Second and Third" (in the form `parse_episode_numbers` reads), `00803` episode S1E4 "Fourth", `00810` an extra,
    and no item for `00800`. `thediscdb-season-d2.json` maps the same three files to S1E5, S1E6 and S1E7, and S1E8.
    `tmdb-tv-answer.json` lists season 1 with 8 episodes; `tmdb-season-answer.json` lists episodes 1 to 8 with
    runtimes of 44. `http.json` answers the fingerprint with `thediscdb-season-d1.json`.
  - `Harness::with_shows(fake_tool: &Path, scenarios: &[&str], settings: Value) -> Harness`: as `new`, with a folder
    `shows` beside the library folder, made, and set as `tv_root`. `Harness::shows(&self) -> PathBuf`.
  - `Harness::answer_disc(&self, disc: &str, discdb_body: &str)`: answers that disc's fingerprint URL with the body
    (200), its disc ID URL with 404, and its name's searches with the scenario's empty search page.
  - The self-test has twelve checks; `tv_root` is the ninth, after `movies_root` (T42-R16): set, `root_check("tv_root",
    .., true, ..)`; unset, an ok check whose detail is sentence 7. `first_selftest` lists it as not checked.
  - `library_facts` and `read_library_facts` take `episode: bool`; with it true they ask `symlink_metadata` of the
    final path and nothing else, and every other fact is its default (T42-R17). `title_doc` passes the filed role.

- [ ] **Step 1: Write the failing tests.**
  - `selftest.rs`: `a_start_lists_the_twelve_checks_as_not_checked` (replaces the eleven-name test's list),
    `an_unset_tv_root_passes_and_says_so` (sentence 7), `a_set_tv_root_is_probed_inside_lazymkv_partial`.
  - `engine_ipc.rs`: the snapshot test's list gains `tv_root`; `a_selftest_probes_the_shows_folder_when_it_is_set`
    (with `with_shows`: the check is ok, `.lazymkv-partial` is a folder in `h.shows()`, and nothing else is there).
  - `file_phase.rs`: `an_episode_reads_only_its_final_path` (a show folder holding a loose file with a cut's name
    and a season folder: the facts are `path_collision: false` and every other field its default; with the final
    path present, `path_collision: true`), `a_films_library_read_is_unchanged`.
  - `engine_tv.rs`:
    - `a_mapped_tv_disc_files_its_episodes_with_no_command`: `with_shows(&["tv-mapped-season"], json!({}))`, the disc
      goes in, the test's client sends no request, the job is `Filed`. The plan's kind is TV by TheDiscDB, its wanted
      titles are the three episode titles and no other, and the rip ran for exactly those three keys. Under
      `h.shows()` there are exactly `Stand-in Show (2011) {tmdb-900201}/Season 01/Stand-in Show (2011) - S01E01 -
      First.mkv`, `... - S01E02-E03 - Second and Third.mkv` and `... - S01E04 - Fourth.mkv`, and
      `.lazymkv-partial` is empty. The Movies folder is empty. The notifications are `disc_done` and one `filed`.
    - `the_whole_tv_job_runs_with_no_unrecorded_url`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline selftest` and
  `CARGO test -p fake-tools --locked --offline --test engine_tv`. Expected: FAIL.
- [ ] **Step 3: Implement.** A fault the whole job finds in a film-only assumption of the file phase is fixed here and
  written to the ledger as a T42-E ruling.
- [ ] **Step 4: Run** the whole run. Expected: PASS; `a_tv_disc_identified_through_its_seasons_is_held_with_no_path`
  is unchanged.
- [ ] **Step 5: Commit** `engine: a Shows folder, its self-test probe, and a mapped TV disc filed on stand-ins`.

### Task 5: The chain is told the plan's kind and seasons

**Files:**
- Create: `corpus/scenarios/tv-mapped-unlisted/` (`http.json`, `tmdb-season-short.json`),
  `corpus/scenarios/tv-name-show-and-film/` (`http.json`, `tmdb-search-two.json`, `tmdb-movie-answer.json`,
  `tmdb-tv-answer.json`, `tmdb-season-answer.json`, and a `disc.json` if the name needs one)
- Modify: `crates/clients/src/chain.rs` (`ChainInputs`, `LookupBook`, `wanted`, `status_file`, `run_round`,
  `seasons_to_fetch`), `crates/engine/src/arrival.rs` (`chain_inputs`), `crates/engine/src/file_phase.rs`
  (`owed_by_book`, `refetch_stale`, `write_status`), `crates/engine/src/restart.rs` (`rebuild_book`)
- Test: `crates/clients/src/chain.rs`, `crates/clients/src/refetch.rs`, `crates/engine/src/file_phase.rs`,
  `crates/engine/src/restart.rs`, `crates/dev/src/cmd/plan.rs`, `crates/fake-tools/tests/engine_tv.rs`,
  `crates/fake-tools/tests/engine_restart.rs`

**Interfaces:**
- Consumes: `record_to_fetch(inputs, kind)` (Task 3), `plan_seasons` (Task 1), `ReviewReason::EpisodeUnlisted` (Task
  2), `Harness::with_shows` and `tv-mapped-season` (Task 4).
- Produces:
  - `ChainInputs` gains `pub kind: Option<Kind>` and `pub plan_seasons: Vec<u32>`. `chain_inputs` fills them from the
    plan in the job folder's `state.json` (`plan.kind`, `plan_seasons(plan)`); with no plan yet, or a file that does
    not read, they are `None` and empty. `wanted` passes the kind.
  - `pub fn seasons_to_fetch(record: &TmdbRecord, name: Option<&DiscName>, plan_seasons: &[u32]) -> Vec<u32>`: with a
    season in the name, that season and then each plan season the record lists, once each; without one, every listed
    season, as today (T42-R3).
  - `LookupBook` gains `pub replaced: Option<TmdbIdentity>`. `run_round` sets it to the record in hand when it
    replaces an answered record with one of another identity. `status_file` writes it as sentence 16.
    `rebuild_book` reads such a line back into it (T42-R15).
  - `owed_by_book(book: &LookupBook, plan_seasons: &[u32])`: the pending seasons as today, and each plan season the
    record lists for which the book has no `Season(n)` state. `refetch_stale` passes `plan_seasons(plan)`.
  - The scenario `tv-mapped-unlisted`, laid over `tv-mapped-season`: its season answer lists episodes 1 to 3 only.
  - The scenario `tv-name-show-and-film`, laid over `tv-direct-unmapped`: TheDiscDB knows nothing; the name's search
    gives two plausible results of one name, the show `900301` and the film `900302`; the film's record, the show's
    record with one season, and that season's answer with runtimes that fit the scan's three 0:44:00 titles.

- [ ] **Step 1: Write the failing tests.**
  - `chain.rs`: `a_round_told_the_kind_is_tv_replaces_the_films_record_with_the_shows` (the status file then holds
    `tmdb tv/900301 200` and sentence 16, and the film's seasons states are gone),
    `a_round_with_no_kind_keeps_the_film`, `a_round_asks_the_plans_season_beside_the_names`,
    `a_plan_season_the_record_does_not_list_is_not_asked`,
    `the_shows_record_pending_keeps_the_film_in_hand_and_the_book_pending`.
  - `refetch.rs`: `the_status_files_record_is_the_tmdb_line_not_the_replaced_one`.
  - `dev`'s `plan.rs`: `a_replaced_record_line_changes_no_pending_flag`.
  - `restart.rs`: `a_replaced_record_line_is_read_back_into_the_book`.
  - `file_phase.rs`: `a_plan_season_the_book_never_asked_is_owed_and_fetched_before_decide`,
    `a_plan_season_that_answered_404_is_not_owed_again`.
  - `engine_tv.rs`:
    - `an_episode_tmdb_does_not_list_holds_the_job_and_approve_files_it`: `tv-mapped-season` then
      `tv-mapped-unlisted`. The job is `NeedsReview` with `review_reasons == [episode_unlisted]`; the `review` answer
      is Task 2's golden shape; nothing is under `h.shows()` but `.lazymkv-partial`. `approve` is accepted, the job
      is `Filed`, and the S01E04 file is there (T42-R2).
    - `a_season_answer_that_comes_late_is_waited_for_before_the_job_decides`: the same two scenarios with the season
      URL unanswered. The job waits in `AwaitingLookup` and its message names `season-1`; nothing is decided. The
      test adds the short answer and fires the timer; the job is then `NeedsReview` with `episode_unlisted`.
    - `a_season_the_name_does_not_give_is_asked_for_before_decide`: a synthetic disc whose name the name parser
      reads as season 2, given `thediscdb-season-d1.json` with `answer_disc`, so TheDiscDB maps season 1. The test
      answers the show's `season/2` with 404. The first round asks `season/2` only; Decide's refetch asks
      `season/1`; the job files.
    - `a_tv_disc_whose_name_a_film_shares_gets_the_shows_record`: `tv-name-show-and-film`. The requests hold the
      film's record once, then the show's record and its season. The job ends `NeedsReview` with `tv_unmapped`; its
      plan's identity is `tv/900301` at step 4 with 0.90; `tmdb-record.json` is the show's; `lookup-status.txt` holds
      `tmdb tv/900301 200`, `tmdb-replaced movie/900302 200` and `season-1 200`; the plan's evidence holds
      sentence 14.
    - `with_tmdb_down_for_the_shows_record_the_job_waits_and_the_film_is_not_used`: the show's record URL unanswered:
      `AwaitingLookup`, the message names `tmdb record`; answered and the timer fired, it ends as the test above.
  - `engine_restart.rs`: `a_restart_while_the_shows_record_is_pending_asks_for_it_again`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-clients --locked --offline` and
  `CARGO test -p fake-tools --locked --offline --test engine_tv`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `identity::save_record` is not changed. `write_status`'s fallback inputs take `None` and
  an empty list.
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: the lookup chain takes the plan's kind and seasons`.

### Task 6: `--sessions FILE` on `plan` and `decide`

**Files:**
- Modify: `crates/dev/src/cmd/plan.rs` (`FLAGS`, `USAGE`, `HELP`, `PlanOptions`, `parse_args`, `plan_doc`),
  `crates/dev/src/cmd/decide.rs` (`FLAGS`, `USAGE`, `run`), `crates/dev/src/lib.rs` (the two synopsis lines),
  `crates/ctl/src/lib.rs` (`DECIDE_PATH_FLAGS`), `crates/engine/src/file_phase.rs` (`replay_options`),
  `crates/engine/src/relay.rs` (`child_words`)
- Test: `crates/dev/src/cmd/plan.rs`, `crates/dev/tests/plan.rs`, `crates/ctl/src/tests.rs`,
  `crates/ctl/src/engine_cmds.rs`, `crates/engine/src/relay.rs`

**Interfaces:**
- Consumes: `SESSIONS_FILE_FORMAT` (Task 1).
- Produces:
  - `PlanOptions.sessions: Option<PathBuf>`; `plan::FLAGS` has 8 entries and `decide::FLAGS` 12, `--sessions` last
    in each; `DECIDE_PATH_FLAGS` has 11.
  - `pub fn read_sessions(ctx: &Ctx, path: &Path) -> Result<Vec<SeasonSession>, Refused>` in `plan.rs`: the layout of
    T42-R10, read strictly (T42-R20). `plan_doc` passes its result as `PlanInputs.sessions`, and `&[]` without the
    flag.
  - `replay_options` adds `sessions: given("sessions.json")`. `child_words` adds `--sessions <file>` after `--again`.

- [ ] **Step 1: Write the failing tests.**
  - `dev`: `a_sessions_file_is_read_strictly` (a missing file, another format string, an entry with an unknown key:
    each refused naming the file, exit 2), `plan_with_sessions_starts_an_unknown_discs_suggestions_where_they_end`,
    `plan_without_the_flag_is_what_it_was`, `decide_takes_sessions_as_plan_does`; the usage texts.
  - `ctl`: `the_relay_reads_plans_and_decides_own_flag_lists` with the new lists;
    `a_relayed_plan_sends_its_relative_sessions_path_made_absolute`.
  - `relay.rs`: `a_job_with_a_sessions_file_gets_sessions_in_the_childs_words`, and the existing order test with no
    such file is unchanged.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-dev -p lazymkv-ctl -p lazymkv-engine --locked --offline sessions`.
  Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `plan and decide take --sessions FILE, and the relay passes the job's`.

### Task 7: The engine stores sessions and hands them to the planner

**Files:**
- Modify: `crates/engine/src/store.rs` (the sessions folder), `crates/engine/src/steps.rs` (`fn plan`)
- Test: `crates/engine/src/store.rs`, `crates/fake-tools/tests/engine_tv.rs`

**Interfaces:**
- Consumes: `SESSION_FORMAT`, `SESSIONS_FILE_FORMAT`, `tv::release` (Task 1); `replay_options` (Task 6).
- Produces, in `store.rs`:
  - `const SESSIONS_DIR: &str = "sessions";`
  - `pub(crate) struct StoredSessions { pub sessions: Vec<SeasonSession>, pub unreadable: Vec<(String, String)> }`:
    the sessions sorted by show and season, and each file that did not read as (its ID, the error).
  - `pub(crate) fn sessions(&self) -> StoredSessions`: every `sessions\*.json`, each read with the format check
    (`lazymkv session v1`), by T42-R11. A folder that is not there gives both lists empty.
  - `pub(crate) fn update_sessions(&self, change: &dyn Fn(&[SeasonSession]) -> Vec<SeasonSession>) ->
    Result<Vec<SeasonSession>, String>`: under the `writing` lock it reads the sessions, applies `change`, writes each
    session that is new or differs (the format key first, `write_atomic`, as `write_remembered` does), and deletes
    the file of each session `change` left out. It never writes over an unreadable file: that session's write is the
    Err. The Ok is the list after the change.
  - `pub(crate) fn forget_session(&self, id: &str) -> Result<bool, String>`: checks the ID's form
    (`<digits>-s<two or more digits>`), then deletes `sessions\<id>.json` whether it reads or not; false when the
    form is wrong or no such file is there.
- Produces, in `steps.rs`: the Plan step reads `self.steps.store.sessions()`, logs each unreadable file to
  `engine.log` with sentence 11, plans with `sessions: &stored.sessions`, and then writes `<job>/sessions.json` with
  the sessions of the plan's show in the layout of T42-R10, or removes the file when the plan names no show (the
  pattern of `remembered.json` and `drop_remembered_copy`).

- [ ] **Step 1: Write the failing tests.**
  - `store.rs`: `a_session_is_written_with_its_format_first_and_read_back`,
    `update_sessions_writes_what_changed_and_deletes_what_was_left_out`,
    `a_damaged_session_file_is_skipped_and_named`, `a_file_named_unlike_its_content_is_unreadable`,
    `a_foreign_file_under_sessions_is_never_written_over`, `forget_deletes_a_file_that_does_not_read`,
    `forget_refuses_an_id_that_is_not_of_the_form` (`..\x`, `C:\x`, an empty string, `900201-s01.json`, twenty
    digits: each false, and a file placed beside `sessions\` is still there).
  - `engine_tv.rs`:
    - `an_unknown_tv_disc_is_planned_from_the_stored_session`: the scenarios of Task 5's
      `a_tv_disc_whose_name_a_film_shares_gets_the_shows_record`, which give an unknown disc a show. Two session
      files are written into `h.data()` before the disc goes in: one of show `900301`, season 1, holding episodes 1
      to 3 of another disc, and one of another show. The first plan's suggestions start at episode 4, and
      `<job>/sessions.json` holds the first session and not the other show's.
    - `a_film_job_leaves_no_sessions_file`.
    - `a_damaged_session_file_fails_no_job`: a file of bad JSON under `sessions\`; the mapped disc still files, and
      `engine.log` holds sentence 11.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-engine --locked --offline sessions`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: season sessions are stored and handed to the planner`.

### Task 8: A session is written at the gate and released on discard

**Files:**
- Create: `corpus/scenarios/tv-mapped-remux-error/` (the remux fault alone)
- Modify: `crates/engine/src/owner.rs` (`persist_transition` or `commit`, `delete_job_data`)
- Test: `crates/fake-tools/tests/engine_tv.rs`, `crates/fake-tools/tests/engine_refile.rs`,
  `crates/fake-tools/tests/engine_restart.rs`

**Interfaces:**
- Consumes: `sessions_in_force`, `tv::release` (Task 1), `Store::update_sessions` (Task 7).
- Produces:
  - After a transition is persisted whose event is `DecisionDone` and whose actions hold `Action::CheckSpace`, for a
    job whose plan in force is TV: `update_sessions` with `sessions_in_force(plan, fingerprint, stored, record)`, the
    record being the job's book's when it is the plan's show's (the book locked only to copy it). Sentence 13 goes to
    `job.log` for each session that now holds the disc; an Err is sentence 12 in `job.log` and `engine.log`, and the
    job goes on (T42-R8). A film job whose disc a session still holds is released the same way.
  - In `delete_job_data`: `update_sessions` with `tv::release(stored, fingerprint)`, or, when another job of the
    same fingerprint is `Filed` with a TV plan, with `sessions_in_force` of the newest such job's plan and no record
    (T42-R9). Sentence 13's second form goes to `job.log` when an entry was released.

- [ ] **Step 1: Write the failing tests.**
  - `engine_tv.rs`:
    - `a_tv_job_that_leaves_the_gate_writes_its_session`: after `a_mapped_tv_disc_files_...`'s job,
      `sessions\900201-s01.json` has the format first, one disc, episodes 1 to 4, count 8 and `closed: false`. The
      file is there when the job's state first reads `Decided`, before any file is in the Shows folder.
    - `a_held_tv_job_writes_no_session_until_it_is_approved`: `tv-mapped-unlisted`: no file while `NeedsReview`; the
      file is there after `approve`.
    - `a_discarded_tv_job_releases_its_episodes`: `tv-mapped-season` then `tv-mapped-remux-error`, a new folder
      that makes the first remux fail as `movie-direct-remux-error` does for a film. The job passed the gate, so the
      session is written; it fails, and the session is still there (a failed job keeps its entries); after
      `discard` the session file is gone and `job.log` holds sentence 13's second form.
    - `a_discard_of_a_second_rip_leaves_the_filed_jobs_episodes` (T42-R9): the disc files, `rip-again`, the second
      job is discarded while held or waiting; the session still holds episodes 1 to 4.
    - `a_session_that_cannot_be_written_holds_no_job`: a folder named `900201-s01.json` under `sessions\`; the job
      files, and both logs hold sentence 12.
  - `engine_refile.rs`: `a_refinalise_of_a_filed_tv_job_writes_its_session_again`: the session file is deleted by
    hand after the job filed; an accepted `refinalise` with no change writes it again.
  - `engine_restart.rs`: `a_restart_after_the_gate_and_before_the_space_check_still_writes_the_session`: the engine
    is stopped at the `Decided` transition with the session file removed; after the restart the job files and the
    file is there.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_tv session`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `engine: a TV job's session is written at the gate and released on discard`.

### Task 9: `sessions`, `sessions close ID`, `sessions forget ID`

**Files:**
- Modify: `crates/core/src/ipc.rs` (`Request`, `parse_request`, `decode_request`), `crates/engine/src/owner.rs`
  (`on_request`, two handlers), `crates/engine/src/ipc_server.rs` (`session_rows`, sentences 8 and 9),
  `crates/ctl/src/engine_cmds.rs` (`ENGINE_COMMANDS`, `exchange_of`, a `sessions` function)
- Test: each file's unit tests, `crates/fake-tools/tests/engine_ipc.rs`, `crates/fake-tools/tests/ctl_engine.rs`

**Interfaces:**
- Consumes: `Store::sessions`, `update_sessions`, `forget_session` (Task 7), `tv::close`.
- Produces:
  - `Request::Sessions`, read from `"sessions"` with no payload, and `Request::SessionAction { id: String, action:
    String }`, read from `"session_action"` (design part 12).
  - `pub(crate) fn session_rows(stored: &StoredSessions, jobs: &[JobRecord]) -> Value` in `ipc_server.rs`: one row
    per session by T42-R12, then one row `{"id": .., "error": ..}` per unreadable file, sorted by ID.
  - `Owner::sessions(&self) -> Result<Value, String>` and `Owner::session_action(&mut self, id: &str, action: &str)
    -> Result<Value, String>`: `close` runs `update_sessions` with `tv::close` on the session whose `file_name()`
    is `<id>.json`; `forget` runs `forget_session`; the answers and refusals are T42-R13's. Both answer `null`.
  - `lazymkvctl sessions` sends `sessions` and prints the rows as `history` prints its array. `sessions close ID` and
    `sessions forget ID` send `session_action` and print nothing. `ENGINE_COMMANDS` has 14 entries; the new line is
    `sessions | sessions close ID | sessions forget ID`. Argument errors are sentence 10's, exit 2, before any
    connection.

- [ ] **Step 1: Write the failing tests.**
  - `ipc.rs`: two rows in `every_request_type_of_design_part_9_3_parses`;
    `a_session_action_missing_its_id_is_an_error_reply_naming_the_type`.
  - `ipc_server.rs`: `a_session_row_has_its_eight_keys_and_no_fingerprint`,
    `a_rows_show_is_the_newest_jobs_title_or_null`, `an_unreadable_file_is_a_row_with_its_error`.
  - `engine_ipc.rs`: `sessions_lists_every_stored_session`, `session_action_close_closes_and_is_ok_twice`,
    `session_action_forget_deletes_the_file_and_touches_no_job`, `session_action_refuses_an_id_that_is_not_stored`
    (the IDs of Review Focus 2, each sentence 8), `session_action_refuses_another_action` (sentence 9),
    `forget_removes_a_file_that_does_not_read`.
  - `engine_cmds.rs`: rows in `each_engine_command_sends_its_design_part_9_3_request` and in
    `engine_command_argument_errors_exit_2_without_connecting` (`sessions close`, `sessions forget`,
    `sessions frob X`, `sessions close A B`).
  - `ctl_engine.rs`: `sessions_close_and_forget_over_the_test_pipe`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core -p lazymkv-ctl --locked --offline session`. Expected: FAIL to
  compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `sessions: the list, close and forget`.

### Task 10: The show and the episodes in `status`, `history` and `filed`

**Files:**
- Modify: `crates/core/src/plan/season.rs` (`episodes_sentence`), `crates/core/src/ipc.rs` (`JobSummary`,
  `job_summary`), `crates/engine/src/notify.rs` (`message`)
- Test: the three files' unit tests, `crates/fake-tools/tests/engine_tv.rs`

**Interfaces:**
- Produces:
  - `pub fn episodes_sentence(plan: &Plan) -> Option<String>` in `season.rs`: sentence 3, from the plan's wanted
    episode titles that have a season and a number; None for a film plan or when no title has both.
  - `JobSummary.episodes: Option<String>`, after `title`, with `#[serde(default, skip_serializing_if =
    "Option::is_none")]`; `job_summary` fills it from the record's plan (T42-R18). `struggling` stays the last key.
  - `notify::message` for `Filed`: with a sentence 3 and at least one filed title, sentence 5, the show folder being
    the folder two above the first filed file; otherwise today's words.

- [ ] **Step 1: Write the failing tests.**
  - `season.rs`: `one_episode`, `a_run_of_episodes`, `a_run_and_a_single_number`, `two_runs_and_a_single_number`,
    `a_two_episode_title_counts_both_numbers`, `two_seasons_in_order`, `season_0_reads_specials`,
    `no_year_and_no_title`, `a_film_plan_has_none`, each asserting the exact sentence of the "New sentences" list.
  - `ipc.rs`: `the_summary_names_the_show_and_the_episodes` (the exact JSON, `episodes` after `title`);
    `a_films_summary_is_what_it_was` (the existing exact-JSON test, unchanged, passes).
  - `notify.rs`: `a_tv_jobs_filed_message_names_the_show_the_episodes_and_the_folder`,
    `one_file_reads_as_1_file`, `a_films_filed_message_is_unchanged`.
  - `engine_tv.rs`: `the_filed_notification_and_history_name_the_show_and_the_episodes`: the notification's message
    is sentence 5 with `as 3 files`, its `title` is `Stand-in Show`, and the `history` row's `episodes` is
    `Stand-in Show (2011), season 1, episodes 1 to 4`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline episodes`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the whole run. Expected: PASS.
- [ ] **Step 5: Commit** `status, history and filed name the show and the episodes`.

### Task 11: Whole jobs

**Files:**
- Test: `crates/fake-tools/tests/engine_tv.rs`, `crates/fake-tools/tests/compare_job.rs`,
  `crates/fake-tools/tests/ctl_engine.rs`

- [ ] **Step 1: Write the tests.** They are expected to pass on the code of Tasks 1 to 10; a failure is a finding for
  the task that owns the code. In the first two the test's client sends no request after a disc goes in.
  - `a_second_disc_of_the_season_joins_the_stored_session_and_closes_it` (the design's ending): the first disc of
    `tv-mapped-season` files. `answer_disc("standin-second", <thediscdb-season-d2.json>)`, the second disc goes
    in and files. The Shows folder's `Season 01` holds six files, S01E01 to S01E08 with two two-episode files. The
    second job's `sessions.json` holds the session as the first job left it (one disc, episodes 1 to 4), and its
    plan's `session` holds both discs. `sessions\900201-s01.json` has two discs, eight entries and `closed: true`.
    Two `filed` notifications, one per job.
  - `two_discs_ripped_before_either_is_decided_both_file`: both discs are in two drives and both jobs reach the file
    phase; both file, and the session holds eight entries.
  - `a_filed_tv_disc_ripped_again_collides_and_keeps_its_session`: `rip-again`; the second job is held for
    `path_collision` (Z4-2), and the session is unchanged.
  - `a_tv_job_records_and_replays_with_its_sessions`: for the second disc's job, the relayed `plan --job` and
    `decide --job` give the plan in `state.json` and each `decide.json`.
  - In `compare_job.rs`: `compare_job_agrees_on_a_tv_job_that_read_a_session`.
  - In `ctl_engine.rs`: `status_and_history_show_the_episodes_over_the_test_pipe`.
- [ ] **Step 2: Run** the whole run. Expected: PASS. Write the counts to the ledger.
- [ ] **Step 3: Commit** `tests: whole TV jobs on stand-ins, one disc and the next of its season`.
- [ ] **Step 4: The whole-branch review** (controller): three reviewers by area (core and clients; the engine; ctl,
  dev, stand-ins and tests), each on opus and each given the Review Focus list, one fix wave, a re-review of the
  fixes, and one commit for the wave.
- [ ] **Step 5: Stop for the owner** (prerequisites 2 and 3): the new sentences as built, each with one made-up
  example, and the word to push and open the draft pull request. Report every T42-E ruling with its reason and its
  cost if wrong.

### Task 12: Notes and close (controller)

**Files:**
- Create: `docs/phase4/known-tv.md`
- Modify: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (parts 7, 12 and 17, where a ruling or the owner's
  answer changed what they say), `docs/phase3/acceptance.md` (one dated line under "What is left for phase 4"),
  `docs/phase2/engine.md` (one dated line where it says the self-test has eleven checks), `README.md` (where it
  lists roots and commands: `tv_root`, the three `sessions` commands)

- [ ] **Step 1: Read CI** on the pushed head, on the three systems. Fix what it finds before the notes are written.
- [ ] **Step 2: The plans that changed** (design part 13, Z4-30). Run `lazymkv-dev plan` over every recording and
  captured scan under `corpus/` and under the private clone `corpus/owner` (with `LAZYMKV_EVIDENCE` set as a replay
  in a worktree needs), once on a build of `b0e9bd7` and once on the head, with a loop kept in the ledger folder.
  List every plan that differs by its slug and say what differs. Expected: no plan differs but those Task 3 named.
  Then run `lazymkv-dev decide` the same way over every recording that has what a replay needs, and list every
  decision that gained `episode_unlisted`.
- [ ] **Step 3: Write the notes**, in the form of `docs/phase3/unsure-discs.md`: what the pull request delivers, how
  a mapped TV job looks to the owner (one made-up `status` row, one `filed` notification, one `sessions` answer, one
  sheet held for `episode_unlisted`), the owner's answer to question 1, every ruling T42-R and T42-E with its reason
  and its cost if wrong, the list of Step 2, known limits, what pull requests 3 to 5 take from this one, and the test
  counts on the Mac and in CI.
- [ ] **Step 4: Amend the design** where the notes say it changed.
- [ ] **Step 5: Run** `scripts/phase0/check-names.sh`, commit `docs: the notes of phase 4's pull request 2`, push, and
  update the pull request's description (no attribution line).
- [ ] **Step 6: Stop for the owner** (prerequisite 4): the pull request is marked ready for review.

## Not in this plan

- The review document v3, the show, the season and the episode lines on the sheet, the suggestions' order and marks,
  the measurement on TheDiscDB's data, the film and show answers, the grouped track points, fix-after that changes an
  episode's number, and the folders a move leaves empty: pull request 3. With them go `ONLY_DISCARD`, the TV
  refusals of `check`, and the refusal of `approve` while an episodes point is open (T42-R21).
- The kind's new sources, the cut pre-fill and a TV plan in whole-disc copy mode: pull request 4.
- Real discs, the mini PC and the release zip: pull request 5 (design part 15.2).
- A2's second limit, which the owner kept (Y4-7). A name several shows share stays at step 5 and held.
- A session that stores the show's title, a count that is filled in later for a session made without one, and a
  table in place of the JSON rows of `lazymkvctl sessions` (T42-R12).
- A sweep that finds a session entry whose job is gone. `sessions forget ID` is the remedy (Z4-17).
- Changing `identity::save_record` so that an identity the owner gives also keeps the replaced record's line
  (T42-R15).
