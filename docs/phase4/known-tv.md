# Phase 4, pull request 2: known TV

These are the notes of pull request 2 of phase 4, the draft pull request krcm0209/lazymkv#72, branch
`phase-4-known-tv`. It was cut at `6e532d5` (main `b0e9bd7`, the plan `fb72de5` and the owner's answer to its question)
and its code head is `69a34c8`. The design is `docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"),
parts 7, 12, 13, 14 item 2 and 15.1, and the plan is `docs/superpowers/plans/2026-12-15-phase-4-pr2-known-tv.md` ("the
plan"). These notes are written for the owner and for whoever builds pull requests 3 to 5. "Ruling" below means a
decision with its reason and its cost if it is wrong. The plan's own rulings are named T42-R1 to T42-R22, and the
rulings made while the work ran are named T42-E1 to T42-E22 and P1 to P4. The work was recorded in a build ledger in
the git-ignored folder `.superpowers/sdd/2026-12-15-phase-4-pr2-known-tv/`; these notes carry everything of it that
matters.

The owner answered the plan's one question on 2026-12-15 ("As recommended"), said "Start the build" the same day, was
shown the new sentences as built with every ruling T42-E on 2026-12-15, and said "Yes, push" on 2026-12-16. None of the
rulings T42-R1 to T42-R22, T42-E1 to T42-E22 and P1 to P4 has been ruled on by the owner in words, and the one wording
point put with the sentences (under "For the owner to check") was not answered, so it stays as built.

## What this pull request delivers

A TV disc that TheDiscDB maps is ripped, decided and filed into the Shows folder with nobody at the keyboard, and the
next disc of the same season joins the season the first one started.

In more detail:

- **The Shows folder (design 7.1).** `tv_root` is used for the first time. The self-test has a twelfth check for it.
  For an episode the engine reads the library once, at the episode's final path, and lists no folder.
- **The path of a mapped disc (7.2).** Every title TheDiscDB marks as an episode is planned, ripped, decided and filed
  as `<show> (<year>) {tmdb-<id>}/Season <NN>/<show> (<year>) - S<NN>E<NN> - <name>.mkv`; a title of two episodes
  reads `S<NN>E<NN>-E<NN>`. Play-all titles are not ripped, and extras only when the user keeps them (since 2026-12-29;
  `docs/phase5/what-to-keep.md`, pull request 6). One `filed` notification is sent for the job.
- **An episode TMDb does not list (7.2, Z4-6).** A new review reason, `episode_unlisted`, holds a mapped title whose
  season answer does not list one of its numbers. It is checked at Decide, and before Decide the engine makes sure the
  season answer of every season the plan names is in hand (the owner's answer to question 1).
- **Season sessions (7.3).** A job that leaves the gate towards filing writes its episodes to
  `sessions\<tmdb show id>-s<NN>.json`. The next disc's plan reads the stored sessions. A discard releases the disc's
  entries. A session is advice only: it holds and refuses nothing (Z4-2).
- **`lazymkvctl sessions`, `sessions close ID` and `sessions forget ID`** (7.3, 12, Z4-17), over two new requests,
  `sessions` and `session_action`. The protocol stays at `v` 1.
- **The show's record (7.4, Z4-14).** Once the plan gives the disc's kind, the TMDb record is chosen again with it, so
  a show whose name exactly one film shares gets the show's record and its seasons in the next lookup round.
- **The show and the episodes (7.2, Z4-24).** `status` and `history` gain an `episodes` key on a TV job's row, and a
  TV job's `filed` notification names the show, the season, the episodes, the number of files and the show's folder.
  A film's row and message are byte for byte what they were.
- **The replay (7.3, Z4-18).** The job folder keeps `sessions.json`, and `lazymkv-dev plan` and `decide` take
  `--sessions FILE`. The relayed forms pass the job's copy, so `compare-job` compares like with like.

What it does not deliver is under "What pull requests 3 to 5 take from this one": an unknown TV disc is still held and
can only be kept or discarded, and the sheet cannot change a show, a season or an episode number yet.

### Task by task

Task 0 (the start) and Task 12 (these notes) make no code commit. The commits are listed by short hash and subject,
from `git log --oneline 6e532d5..69a34c8`. Each task is one commit, made by the controller (P1).

- **Task 0, start.** The base was checked (`b0e9bd7` is an ancestor of the branch) and a baseline whole run was made:
  4870 passed, 0 failed, 5 ignored.
- **Task 1, the sessions of a plan in force.** `sessions_in_force` and `plan_seasons` in the new module
  `crates/core/src/plan/season.rs`, `release` in `plan/tv.rs`, the two format strings in `record.rs`, and the sentence
  for a disc's own entries in `plan/mod.rs` (T42-R4 to T42-R7).
  Commit `742b6ec` "core: the sessions of a plan in force, and a disc's release from them".
- **Task 2, `episode_unlisted`.** `ReviewReason::EpisodeUnlisted`, the check in `decide` (T42-R1), the optional key
  `unlisted` on a title's decision (T42-E3) and the sheet's sentences 1 and 2 (T42-R2). Commit `c84bf67` "core:
  episode_unlisted holds a mapped episode TMDb's season does not list".
- **Task 3, the record choice takes the kind.** `record_to_fetch(inputs, kind)` and the planner's pending mark with
  sentence 14 (T42-R14, narrowed by T42-E7). No recorded plan changed. Commit `e0d0b4a` "core: the TMDb record is
  chosen again once the plan gives the kind".
- **Task 4, the Shows folder and the first stand-in TV disc filed.** The twelfth self-test check (T42-R16), the
  episode's one library read (T42-R17), `Harness::with_shows` and `answer_disc`, the scenario `tv-mapped-season` and
  the whole-job program `engine_tv.rs`. The whole job found no fault in the file phase. Commit `2cc7e98` "engine: a
  Shows folder, its self-test probe, and a mapped TV disc filed on stand-ins".
- **Task 5, the chain is told the plan's kind and seasons.** The lookup round after the eject and Decide's refetch of
  a stale record both ask for the plan's seasons (T42-R3, T42-E12), a job with a season still owed waits in
  `AwaitingLookup`, and `lookup-status.txt` keeps the replaced record's line (T42-R15, T42-E9). Its review found one
  Important item (the stale-record refetch asked only the name's season), fixed in one round. Commit `547c27a`
  "engine: the lookup chain takes the plan's kind and seasons".
- **Task 6, `--sessions FILE`.** On `plan` and `decide`, read strictly (T42-R20); the relay passes the job's copy when
  it reads (T42-E13). One fix round (doc lines over 120 columns, and a damaged copy that would have failed a job).
  Commit `2abaacb` "plan and decide take --sessions FILE, and the relay passes the job's".
- **Task 7, the engine stores sessions.** `Store::sessions`, `update_sessions` and `forget_session`, the Plan step's
  `sessions.json` (T42-R10) and an unreadable file's handling (T42-R11, narrowed by T42-E14). Commit `93b2c6a`
  "engine: season sessions are stored and handed to the planner".
- **Task 8, written at the gate and released on discard.** The write sits in `persist_transition`, at a persisted
  `DecisionDone` whose actions hold `CheckSpace` (T42-R8), and the release in `delete_job_data` (T42-R9). The scenario
  `tv-mapped-remux-error`. Commit `0203e0c` "engine: a TV job's session is written at the gate and released on
  discard".
- **Task 9, the three commands.** The requests `sessions` and `session_action` (T42-R12, T42-R13) and `lazymkvctl
  sessions`, `sessions close ID`, `sessions forget ID`. Commit `8267142` "sessions: the list, close and forget".
- **Task 10, the show and the episodes.** `episodes_sentence`, `JobSummary.episodes` and the TV `filed` message
  (T42-R18). Commit `833c1d4` "status, history and filed name the show and the episodes".
- **Task 11, whole jobs.** Six tests and the scenario `tv-mapped-season-d2` (a second drive and the season's second
  disc). No product code. Commit `263e518` "tests: whole TV jobs on stand-ins, one disc and the next of its season".
- **The fix wave after the whole-branch review.** Three reviewers read the branch by area. None found a Critical
  issue. Three Important and ten Minor items were fixed by one implementer, and one scoped re-review found all thirteen
  addressed. Commit `69a34c8` "known TV: the fixes after the whole-branch review". The items are under "The
  whole-branch review" below.

## How a mapped TV job looks to the owner

Every value in this part is made up.

### A row of `status` and `history`

The row of a TV job has one new key, `episodes`, right after `title`:

```
{"id": "0123abcd-1", "state": {"state": "Filed"}, "title": "Stand-in Show",
 "episodes": "Stand-in Show (2011), season 1, episodes 1 to 4", ...}
```

Other forms of the value:

- one episode: `Stand-in Show (2011), season 1, episode 2`
- a gap: `Stand-in Show (2011), season 1, episodes 1 to 3 and 5`
- two seasons: `Stand-in Show (2011), season 1, episodes 21 to 22; season 2, episode 1`
- specials: `Stand-in Show (2011), specials, episode 2`
- no year known: `Stand-in Show, season 1, episodes 1 to 4`

A film's row has no `episodes` key. A held unknown TV disc has none either: its episode numbers are guesses (T42-E20).

### The `filed` notification

These are the texts of that time; today's are in `crates/engine/src/words.rs`.

```
filed Stand-in Show (2011), season 1, episodes 1 to 4 as 3 files under M:/Shows/Stand-in Show (2011) {tmdb-900201}
```

One file reads `as 1 file`. A film's message stays `filed at <path>`.

### `lazymkvctl sessions`

One row per stored season, printed as `status` prints its rows:

```
[{"id":"900201-s01","show_id":900201,"show":"Stand-in Show","season":1,"episodes":[1,2,3,4],"count":8,"discs":1,"closed":false}]
```

A file that cannot be read is a row `{"id":"900201-s02","error":"..."}`. `sessions close 900201-s01` closes a season,
and `sessions forget 900201-s01` deletes its file and touches no job. The refusals:

- `lazymkvctl: no session 900201-s09`
- `session_action takes close or forget, not frob` (only a program that talks to the engine directly sees this)
- `lazymkvctl sessions: error: invalid choice: 'frob' (choose from 'close', 'forget')`
- `lazymkvctl sessions: error: the following arguments are required: ID`

### The sheet of a job held for `episode_unlisted`

```
Held since 15 Jan. Identified by TMDb (0.90). One point is open and cannot be answered yet.

1. Titles: TheDiscDB gives an episode number that TMDb's season does not list.
   Filed under that number, a media server that reads TMDb may not find the episode.
   This sheet cannot change the number yet: approving files it as it stands.
   t02-00803: season 1, episode 4; TMDb lists 3 episodes in season 1.

Files as: T:/Shows/Show (2001)/Season 01/Show (2001) - S01E04.mkv
```

The last line of the point has these other forms:

- `t02-00803: season 1, episodes 3 to 4; TMDb lists 2 episodes in season 1.`
- `t02-00803: season 1, episodes 1 and 3; TMDb lists 2 episodes in season 1.`
- `t02-00803: season 1, episode 4; TMDb lists 1 episode in season 1.` (T42-E5)
- `t02-00803: season 3, episode 1; TMDb lists no season 3.`

`approve JOB` files the job under TheDiscDB's numbers, and `discard JOB` discards it (T42-R2).

### The self-test

It has twelve checks. `tv_root` comes after `movies_root`:

- set: `M:/Shows/.lazymkv-partial takes a write, a rename and a delete`
- not set: `tv_root is not set; a TV disc is held until it is`

### The logs, the plan's evidence and `lookup-status.txt`

- `job.log`, when a job passes the gate: `sessions: 900201-s01 holds this disc's episodes 1 to 4`
- `job.log`, at a discard that released any: `sessions: this disc's episodes were released`
- `job.log` and `engine.log`: `sessions: 900201-s01 could not be written: <error>`
- `engine.log`: `sessions: 900201-s01.json is not read: <error>`
- `engine.log`: `sessions: 900201-s01 could not be forgotten: <error>` (not in the plan's list; it came with `forget`)
- the plan's evidence: `the record is chosen again with the disc's kind (8.1): tmdb tv/900301 in place of tmdb
  movie/900302, which the next lookup round asks for`
- the plan's evidence: `this disc's own entries in season session 900201-s01.json do not count as taken (8.5)`
- a line of `lookup-status.txt`: `tmdb-replaced movie/900302 200`

### What the files are

- `sessions\<tmdb show id>-s<NN>.json` in the engine's data folder, format string `lazymkv session v1`: the show's
  TMDb ID, the season, the discs seen, each assigned episode with its disc and title, TMDb's episode count, and
  whether it is closed. The folder is made only when a session is written (T42-E15).
- `<job>\sessions.json`, format string `lazymkv sessions v1`: the sessions of the plan's show as the Plan step read
  them. It holds other discs' fingerprints, so it is private data like the rest of a recording (Z4-18).

## The owner's answer to the plan's question (2026-12-15, "As recommended")

1. When `episode_unlisted` is checked: (a) at Decide, title by title, never at plan time. Before Decide the engine
   makes sure the season answer of every season the plan names is in hand: it asks for a missing one itself, and while
   TMDb does not answer, the job waits in `AwaitingLookup` like any job with a pending lookup. Nothing is filed under a
   number that was not checked. Its cost, as the plan said: with TMDb down, a mapped TV disc waits after its rip.

## Rulings

Each ruling has what was decided, why where the reason is not plain, and what it costs if it is wrong. Where one
ruling amends another, it is marked.

### The plan's rulings (T42-R1 to T42-R22)

- **T42-R1 (what "the season answer is in hand" means).** Decide checks a wanted title whose planned role is an
  episode with a season and at least one number, that TheDiscDB mapped (not a suggestion, not a remembered or assigned
  role), in a job whose answers give no title roles. With the show's record in hand: a season the record does not
  list at all counts as listing none of its episodes, so the title is held; a season whose answer holds no episode
  (not fetched, or TMDb answered 404 for it) is "not in hand" and raises nothing; otherwise the title is held when any
  of its numbers is not among the answer's episode numbers. A record that lists no season at all raises nothing.
  Season 0 is checked like any season. If wrong: specials are held more often than the owner wants, and one line
  changes.
- **T42-R2 (an `episode_unlisted` hold before pull request 3).** The sheet stays v2, so the titles point of a TV job
  is shown as open and "cannot be answered yet". `approve JOB` files the job as it stands and `discard JOB` discards
  it. If wrong: the owner wanted `approve` refused already; that is one condition, and such a job could then only wait
  or be discarded until pull request 3.
- **T42-R3 (which seasons are asked for).** The chain and Decide's refetch ask for the disc name's season as before,
  and also for every season the plan's wanted episodes name that the show's record lists. A season the record does
  not list is not asked for. If wrong: one request more or less per job.
- **T42-R4 (a disc is released from every show).** `release` and `sessions_in_force` take every stored session, not
  only the plan's show's, so a disc whose show is changed by a later answer leaves nothing behind. If wrong: nothing
  the owner sees.
- **T42-R5 (what `release` leaves).** A session no disc is left in is dropped and its file deleted. A session that was
  closed and full opens again when a release leaves it short; a session the owner closed while it was short stays
  closed. If wrong: `lazymkvctl sessions` shows a session open or closed where the owner expected the other, and
  `sessions close` sets it right.
- **T42-R6 (what is assigned), amended by T42-E20.** The sessions in force take every wanted episode title of the
  plan that has a season and a number, mapped or answered. A new session takes TMDb's episode count from the show's
  record when that is in hand. A film plan, or a TV plan with no show, only releases. If wrong: one condition.
- **T42-R7 (the disc's own entries, Z4-25).** The planner releases the disc's own entries from the sessions it is
  given before it reads them. If wrong: a disc ripped again starts past its own episodes until pull request 3.
- **T42-R8 (when the engine writes).** One persisted transition: the event is `DecisionDone` and its actions hold
  `CheckSpace`. That is every way a job leaves the gate towards filing: it passed with no hold, its approval was
  accepted, its fix-after was accepted, and the re-decide after a restart. The write comes right after the transition
  is persisted and before its actions run. A write that fails is logged and the job goes on. If wrong: a session is
  written a step early or late.
- **T42-R9 (a discard when another job of the disc is filed), widened by T42-E21.** A discard releases the disc,
  unless another job of the same disc keeps its episodes: then that job's episodes are assigned again. If wrong: the
  next unknown disc's suggestions start too early, and the final path's `path_collision` holds it.
- **T42-R10 (`sessions.json`).** The engine hands the planner every stored session. The job's `sessions.json` holds
  only the sessions of the plan's show, and is written by the Plan step only; a plan with no show leaves no file and
  removes an older one. If wrong: the file's layout changes; only the replay reads it.
- **T42-R11 (a session file that cannot be read), narrowed by T42-E14.** It is skipped and written to `engine.log`,
  listed by `sessions` with its ID and the error, never overwritten. No job fails or is held for it. A file whose name
  is not `<digits>-s<two or more digits>.json`, or whose content names another show or season than its name, counts
  as unreadable. If wrong: the owner deletes such a file by hand.
- **T42-R12 (what `sessions` answers).** JSON rows: `id`, `show_id`, `show`, `season`, `episodes`, `count`, `discs`
  and `closed`. No title is stored in a session file and no fingerprint is in the answer. If wrong: a key is renamed,
  or the rows become a table.
- **T42-R13 (`session_action`).** The ID is looked up among the files of `sessions\` by name, after a check of its
  form; no path is built from other text. An ID that is not stored, or not of the form, is refused. Closing a closed
  session is `ok`. `forget` deletes the file and touches no job. If wrong: one refusal's words.
- **T42-R14 (the record choice), narrowed by T42-E7.** `record_to_fetch` takes the kind. With the kind TV, and several
  plausible results of which exactly one is a show and every other a film, it gives the show; every other case is as
  before. The planner makes the choice again with its own kind and marks the TMDb lookup pending. If wrong: the mark
  belongs in the engine, and such a disc's plan differs by one sentence.
- **T42-R15 ("`lookup-status.txt` keeps both lines", Z4-32).** The show's record takes the one `tmdb <kind>/<id>`
  line, and the film's is kept as `tmdb-replaced movie/<id> 200`, so every reader that takes "the `tmdb` line" still
  finds exactly one. If wrong: the kept line's first word changes; no reader depends on it.
- **T42-R16 (the self-test).** `tv_root` is always one of the checks, so there are twelve. Unset, it passes with its
  sentence, as an unset webhook passes. If wrong: the check is left out when unset.
- **T42-R17 (the library read of an episode, Z4-19).** The role decides: for an episode the engine asks only whether
  the final path exists. If wrong: nothing the owner sees.
- **T42-R18 (the show and the episodes, Z4-24).** `status` and `history` print JSON, so the sentence is one new key of
  the job summary, written only for a TV plan that names an episode. If wrong: the key moves or is renamed, or the
  words change.
- **T42-R19 (the stand-ins).** Scenario folders and two harness calls; every value in them is made up. Six folders
  were made, not the plan's four (P3, T42-E11, Task 11). If wrong: names only.
- **T42-R20 (`--sessions FILE`).** Read strictly, like `--overrides`: a missing file, another format string or an
  entry that is not a session is refused naming the file, exit 2. The relay passes it last and only when the job
  folder holds the file (and it reads, T42-E13). If wrong: its place among the relay's words.
- **T42-R21 (what stays for pull request 3).** `ONLY_DISCARD`, the refusal of an approval for a TV job that cannot be
  filed, and `check`'s refusals of a TV identity, a season and an episode role are not touched.
- **T42-R22 (the notes).** They are this file, in the form of `docs/phase3/unsure-discs.md`.

### How the build was run (P1 to P4)

- **P1 (the controller commits).** An implementer never commits. The controller commits each task's work, signed, and
  a fix round amends its task's commit with the author and committer dates kept, so each task stays one commit. Why:
  the plan's Global Constraints say so. If wrong: a task has two commits; the pull request is squash-merged anyway.
- **P2 (who built what).** A smaller model built and reviewed the four narrow tasks (1, 6, 9, 10); a larger one built
  and reviewed the other seven and made the whole-branch review. If wrong: a narrow task's review missed something the
  whole-branch review had to find.
- **P3 (Task 5's late answer).** The implementer may add the stand-in it needs for a season answer that comes late,
  and reports it. It added the scenario `tv-mapped-unlisted-late`. If wrong: one more stand-in folder.
- **P4 (Task 11 writes tests only).** A test that fails for a reason in product code is reported, and the controller
  rules on it. None did. If wrong: one more round.

### The execution rulings

Rulings that change what the owner sees or what the engine does:

- **T42-E3 (the key `unlisted`).** A held title's decision gains one optional key, `unlisted`: the season, every
  number of the title, and the count in the season answer (none when the record does not list the season). It is set
  exactly when `decide` raises `episode_unlisted` and left out otherwise, so a film's record is byte for byte what it
  was. Why: the sheet is built from the job's record alone, and the other way has the engine read the TMDb record at
  four call sites. If wrong: one optional key that pull request 3 would move or rename.
- **T42-E5 (a count of one).** `TMDb lists 1 episode in season <s>.` Why: plain English. If wrong: one line.
- **T42-E6 (capitals on the sheet).** The sheet keeps the first letter of a sentence that starts with a name
  (TheDiscDB, TMDb) and no longer capitalises the lines after a point's first sentence, so a title's key stays
  lower-case. Older sentences print as before. If wrong: one line.
- **T42-E7 (the pending mark), narrows T42-R14.** The planner drops the record in hand and marks TMDb pending only
  when the kind is what changed the choice: the choice with the kind differs from the choice without it, and a record
  of another identity than the chosen one is in hand. Why: sentence 14 would be false for a reviewed or remembered
  identity, and phase 3's flows for them stay as they were. If wrong: a reviewed identity whose record was not fetched
  is not pending by this rule, as before this pull request.
- **T42-E9 (`tmdb-replaced`).** The line is written whenever a round replaces an answered record with one of another
  identity, a film replaced by a film included, so a film job's `lookup-status.txt` gains it when TheDiscDB answers
  late. If wrong: one condition.
- **T42-E13 (a damaged job copy).** The relay gives `sessions` only when `<job>\sessions.json` reads; a file that
  does not read is treated as absent, by the engine and by the relay's child alike, so no job fails for it (Z4-2).
  `lazymkv-dev plan --sessions FILE` typed by hand still refuses a bad file (T42-R20). If wrong: a plan made again
  after a damaged file starts an unknown disc's suggestions at episode 1.
- **T42-E14 (`forget` and stray files), narrows T42-R11.** `forget` removes only a file whose name has the ID's form.
  A file under `sessions\` with another name is listed with its error and is the owner's to delete by hand. Why: no
  path is ever built from typed text, and the engine never wrote such a file. If wrong: one manual delete.
- **T42-E15 (the sessions folder).** It is made only when a session is written, so a film job leaves no empty folder.
  If wrong: nothing.
- **T42-E17 (the "could not be written" line).** It is logged once per session the change would have written or
  deleted, or with `*` when the change never ran. If wrong: a log line more or less.
- **T42-E18 (the rows' order).** Readable sessions by show and season, then unreadable files by ID. If wrong: one
  sort.
- **T42-E19 (`count` and `show` of a row).** `count` is the session's episode count or null. `show` is the title of
  the newest job, by its last update, whose plan names that show, or null. If wrong: one field.
- **T42-E20 (guessed episodes are not named), amends T42-R6.** `season_pairs` leaves out suggested titles, so the
  `episodes` key of `status` and `history` and the sessions in force name only mapped or answered episodes. The
  lookup chain still asks for a suggestion's season. Why: a guess read as a known episode misleads. If wrong: one
  condition.
- **T42-E21 (a discard beside a newer rip), widens T42-R9.** At a discard, the job whose plan keeps the disc's
  entries is the newest other job of the same disc with a TV plan that is past the gate: `Decided`, `Remuxing`,
  `Verified`, `Filed`, or a waiting state that returns to one of them. A failed, discarded or held job does not
  count. `Decided` counts whole, approved or not. Why: "rip again, then discard the old job" is the natural order,
  and it wiped the newer job's entries. If wrong: one condition; a failed job's entries are released when another job
  of its disc is discarded.
- **T42-E22 (the `filed` message's first title).** A TV job's message takes the first title that has a filed path,
  not the first title; before, a disc whose first title was not wanted sent a bare `filed`. A film's message is left
  byte for byte as it is, though it has the same flaw (see "Follow-ups"). If wrong: one line.

Rulings inside the code and the tests:

- **T42-E1.** The "own entries" sentence is a function, `own_entries_do_not_count(file)`, because it holds a file
  name. If wrong: a name.
- **T42-E2.** `sessions_in_force` fills the episode count from the record for a new session or a stored one with no
  count; a stored count is kept. If wrong: a session closes one disc early or late; a session is advice only.
- **T42-E4.** The check for an unlisted episode reads the planned role, as T42-R1 words it. If wrong: nothing.
- **T42-E8.** `core::decision::filed_role` is public, so the sheet reads the role a title is filed under by the rule
  `decide` uses. If wrong: one word.
- **T42-E10.** `Harness::answer_disc` makes a scan wait only for the lookups of the disc it named. If wrong: a test
  waits longer.
- **T42-E11.** A fifth scenario folder, `tv-mapped-unlisted-late` (a 503 for the season, then the answer), by P3.
- **T42-E12.** One rule, `chain::seasons_for`, names the seasons asked for in a lookup round and at Decide's refetch
  of a stale record. If wrong: nothing the owner sees.
- **T42-E16.** At a discard, the other job of the disc is taken from the engine's jobs in memory, newest by creation
  time. If wrong: with three jobs of one disc, another one's plan is used.

Rulings on what was left:

- **The fix wave's scope.** It took the thirteen items listed below. The other minor findings were left, each with
  its reviewer's reason, and are under "Known limits". If wrong: each is a small later change.
- **The reviewers' "declined to judge" points.** All six are left for later work: the own-entries sentence when a
  release makes two open sessions; a film's record answering 404 after the search listed it; a stale record at a
  Decide outside `Inspecting` failing as `Unknown` (older than the branch); `sessions_in_force` assigning into a
  session the owner closed (T42-R5's rule); a job copy that holds only the first show's sessions when an answer
  changes the show (pull request 3 refuses a TV identity answer today); and a Plan step reading `sessions\` while a
  gate deletes. If wrong: none can be reached by a person in this pull request but the closed-session one, which is
  advice only.
- **The ledger folder was kept** past the clean whole-branch review, because these notes read every ruling from it.

### The whole-branch review

Three reviewers read `6e532d5..263e518` by area: core and clients; the engine; ctl, dev, the stand-ins and the tests.
None found a Critical issue, and nothing was found that can delete or damage a library file. One fix wave settled
every item below (`69a34c8`), and one scoped re-review found each addressed.

Core and clients:

- **A1 (Important).** `season_pairs` did not leave out suggested titles, so `status` and `history` named an unknown
  disc's guessed episodes as known. Now it does (T42-E20).
- **A2.** Two doc lines over 120 columns in `review_doc.rs`. Rewrapped.
- **A3.** The doc of `refetch_record` did not name `Seasons::Chain`. Added.
- **A4.** No test pinned T42-E2's two halves. Added.

The engine:

- **B1 (Important).** A discard released the entries of a newer rip of the same disc that was past the gate and not
  yet filed. Now that job keeps them (T42-E21).
- **B2 (Important).** A TV job's `filed` message was a bare `filed` when its first title was not wanted. Now it takes
  the first filed title (T42-E22).
- **B3.** As A3.

ctl, dev, the stand-ins and the tests:

- **C1.** `decide --sessions` with a bad file skips its plan section and exits 0, while `plan` exits 2; the test's
  name said otherwise. The behaviour stays, the test is renamed, and both help texts say so.
- **C2.** No whole job showed that a damaged job copy fails no job. Added.
- **C3, C4.** Two test docs said more than, or cited another case than, the test shows. Reworded.
- **C5.** Two short doc lines in `crates/dev/src/cmd/plan.rs`. Rewrapped.
- **C6.** The second disc's scan is a copy of the first with one line changed. A test now pins that they differ in
  that line only.

## The plans that changed (design part 13, Z4-30)

No recorded or captured plan changed, and no recorded decision gained `episode_unlisted`.

`lazymkv-dev plan` and `decide` were run on a build of main's `b0e9bd7` and on a build of the head, on the Mac on
2026-12-16, with `TMDB_TOKEN` unset so that nothing was fetched. The loop is kept in the ledger folder. 84 calls were
made on each build, and every output and every exit code is equal, byte for byte:

- **66 `plan` calls.** The eight recordings of the private clone, each with spec 14's default settings and again with
  both library roots set (16); the five job folders of phase 3's acceptance run, plain and, for the four that have
  answers, as the relay replays them with `--overrides` and `--again` (9); the ten other scan logs of the clone, each
  as a scan file; and the 31 scans of the public corpus that both commits hold (the 18 pinned TheDiscDB logs and 13
  stand-in scans). One exits 2 on both builds: the stand-in `movie-direct-no-title`, whose scan lists no title on
  purpose. Of the 65 plans, 8 are TV and 57 are films.
- **18 `decide` calls.** Every rip label of the clone: nine by slug and label, nine by the label's folder. Three exit
  1 on both builds (a reconcile verdict of no, on the three labels of the two DVD recordings), and three exit 2 on
  both (the three whole-disc copy trials' extracted labels, which have no scan beside them and so have not what a
  replay needs). Of the fifteen decisions, none holds `episode_unlisted`.

This is what the plan expected ("no plan differs but those Task 3 named"): Task 3's run changed no golden plan and
named none for this list.

What the run does not show: the one TV recording, `the-office-2005-s3d3-bluray`, plans as mapped TV with six episode
titles on both builds, but its saved TMDb record holds no list of seasons, so T42-R1 raises nothing for it and the
`episode_unlisted` check read no real season answer. Real discs are pull request 5's (design part 15.2).

## The decided items

Where each part of the design is built, with the plan's row for each and the test that pins it.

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

The design's ending of pull request 2 is `a_second_disc_of_the_season_joins_the_stored_session_and_closes_it`, in
`crates/fake-tools/tests/engine_tv.rs`: the first disc of a season files with no request, the second disc goes in and
files, the season's folder holds six files for eight episodes, and the stored session has two discs, eight entries and
is closed. Beside it: two discs in two drives ripped before either is decided
(`two_discs_ripped_before_either_is_decided_both_file`), a filed disc ripped again
(`a_filed_tv_disc_ripped_again_collides_and_keeps_its_session`), the replay
(`a_tv_job_records_and_replays_with_its_sessions`), and the terminal over the test pipe
(`status_and_history_show_the_episodes_over_the_test_pipe`, `sessions_close_and_forget_over_the_test_pipe`).

## For the owner to check

1. **None of the rulings has been ruled on in words.** The ones worth your eye change what you see or what the engine
   does: T42-E7, T42-E13, T42-E14, T42-E20, T42-E21 and T42-E22, and T42-R2 (an approval files a job held for
   `episode_unlisted` as it stands, until pull request 3).
2. **One wording point, not answered.** The sheet's line writes `season 0` where `status` writes `specials`:
   `t02-00803: season 0, episode 5; TMDb lists 1 episode in season 0.` As built it stays. The line sets two counts of
   one season side by side, and "TMDb lists 1 episode in specials" reads worse. The other way is one change, and both
   would then read `specials`.
3. **The sentences.** The plan listed sixteen, and each is in the code as the plan words it, with T42-E5 and T42-E6.
   Each is quoted under "How a mapped TV job looks to the owner". One was added by the builders:
   `sessions: <id> could not be forgotten: <error>` in `engine.log`.
4. **The design is amended.** Parts 7.1, 7.2, 7.3, 7.4, 12 and 17 gain a short dated paragraph each where a ruling or
   the answer changed what they say. `docs/phase3/acceptance.md` and `docs/phase2/engine.md` gain one dated line each,
   and `README.md` names `tv_root`, the three `sessions` commands and what a TV disc does now.

## Known limits

- **No real disc was read.** Every whole job is on stand-ins, and the one TV recording holds no season answer (see
  "The plans that changed"). Real discs, the mini PC and the release are pull request 5's.
- **A release can be lost.** If the engine stops between a discard's persisted transition and the release of the
  disc's entries, the entries stay. `sessions forget ID` is the remedy; a later job of one of the session's discs
  makes the session again.
- **A discard can leave taken-over episodes unassigned.** When a discarded disc had taken an episode over from
  another disc, the release leaves that episode with no disc. A session is advice, and the file is in the library.
- **Two discs that group a shared episode differently both file.** One files `S01E02-E03` and the other `S01E03`:
  the paths differ, so they do not meet as a `path_collision`, and Z4-2's "meet at the library" does not hold for
  them.
- **`season 0` on the sheet, `specials` in `status`** (the wording point above).
- **`Plan.session` and the stored session can disagree on the count.** The plan's copy is as the planner read it; the
  stored one takes the record's count at the gate (T42-E2).
- **`tmdb-replaced` is never cleared.** After the owner answers with the replaced film, `lookup-status.txt` holds both
  `tmdb movie/<id>` and `tmdb-replaced movie/<id>`. Nothing reads the second line.
- **A reply can carry local text.** A failed `forget` or `close` answers with the store's error, which holds the data
  folder's path, and an unreadable file's `error` can quote a value of the damaged file. The pipe is local and for
  administrators only, and the same text is in `engine.log`.
- **The "could not be written" line can name too much.** When one of several writes fails, it can name a session that
  was in fact written.
- **`*` stands for a sessions folder that cannot be listed.** That is a real file name on Linux; Windows forbids it.
- **The gate locks the lookup book with a blocking lock.** No round of the same job holds it there. If one did
  across a network call, the engine's owner thread would wait for it.
- **`decide --sessions` with a bad file** skips its plan section and exits 0, while `plan` exits 2 (C1).
- **A job in `Decided` with an approval counts as past the gate** in T42-E21, though its decision is made again and
  may hold it. A held job's later discard releases the entries again.

The deferred minor findings of the task reviews that the final reviewers judged may stay:

- **Tests that could pin more.** No test of a film job at the gate releasing its disc from an old session, of the
  `*` form of the "could not be written" line, of a disc spanning two seasons end to end, of a discard that leaves
  another disc's session, of a failing `sessions.json` write, of the empty `"sessions": []` copy, of `planned_again`
  itself with a damaged copy, or of one show with two films and a film's record in hand; the late-season and the
  held-episode whole jobs pass without Task 5's code (the season-2 test and the unit tests pin it);
  `session_action_close_closes_and_is_ok_twice` compares bytes only; the empty `.lazymkv-partial` check of
  `engine_tv.rs` passes when the folder is absent; the two-disc test's hold has a longer limit than the outer wait,
  so a hold that runs out fails with the less clear message.
- **Edges judged harmless.** A directory entry of `sessions\` that fails to read or has a name that is not UTF-8 is
  dropped with no row; the logged name of an unreadable file is rebuilt as `<id>.json`; on Linux `forget` does not
  remove an unreadable `900201-s01.JSON`; `replay_options` reads the job copy once to check it and `plan_doc` reads it
  again; an episode's library-read error names the show folder, which was never listed; `read_sessions` reports a
  wrong format before an unknown key; `close` reads the folder twice.
- **Code shape.** `SESSION_KEYS` and `ASSIGNED_KEYS` in `crates/dev/src/cmd/plan.rs` repeat `SeasonSession`'s field
  names with no test that they stay in step; `own_entries_do_not_count` is public; `replay_options` builds its own
  `Ctx`; some helpers repeat between `engine_tv.rs` and `compare_job.rs`; the sheet's sentence 2 and
  `episodes_sentence` word a list of numbers by two functions; two expected-string test lines of `notify.rs` are over
  120 columns.

## What pull requests 3 to 5 take from this one

Pull request 3 (TV on the review sheet):

- **The key `unlisted`** (T42-E3). The review document v3 may move or rename it; the sheet's line for an unlisted
  episode is written from it today.
- **`approve` on an open episodes point.** Today an approval files a job held for `episode_unlisted` as it stands
  (T42-R2). Pull request 3 refuses `approve` while an episodes point is open (Z4-3) and lets the number be changed.
- **`ONLY_DISCARD`, the TV refusals of `check` and the refusal of an approval for a TV job that cannot be filed**
  (T42-R21) are untouched and are its to lift.
- **The disc's own entries** (T42-R7): the sheet's suggestions release them as the planner does.
- **`season_pairs` and `plan_seasons`** (T42-E20): the first names mapped or answered episodes only, the second also
  a suggestion's season. Pull request 3 checks that a suggestion the owner accepts is then named and assigned.
- **A job copy and a changed show.** `sessions.json` holds the first plan's show's sessions; an answer that changes
  the show needs the new show's sessions in it (one of the "declined to judge" points).
- **`season 0` or `specials`** on the sheet, if the owner wants one word.
- **A session that stores the show's title, a count filled in later, and a table in place of the JSON rows** of
  `lazymkvctl sessions` (the plan's "Not in this plan").

Pull request 4 (cuts, the kind's sources, TV in copy mode): the kind now reaches the record choice
(`record_to_fetch(inputs, kind)`, T42-R14), so a new source of the kind changes which record is asked for. Whether a
TV plan in whole-disc copy mode reaches the gate's write as a Direct plan does was not tried here.

Pull request 5 (real discs, design part 15.2): what this pull request could not show on stand-ins. `tv_root` set
on the share and the twelve checks on the mini PC, a real season answer read by the `episode_unlisted` check, and
`compare-job` on a filed TV job with its `sessions.json`.

2026-12-25: pull request 5 did all three on real discs. The twelve checks were ok, `episode_unlisted` read a real season
and was not raised, and `compare-job` found no difference on each filed TV job (`docs/phase4/acceptance.md`).

### Follow-ups outside this pull request

- **A replay's disc name.** The engine takes a disc's name from the volume label in `meta.json`; a replay takes it
  from the scan's `CINFO:32`. Where the two differ, or the label could not be read, a replayed plan's name differs
  from the job's. Fixing it changes every replay, so it needs its own run over the recordings.
- **A film's `filed` message** is a bare `filed` when its first title is not wanted. Older than this branch; left
  byte for byte (T42-E22).
- **A test fixture in `crates/engine/src/file_phase.rs`** uses a real show's TMDb ID and name. Older than this
  branch; this branch's tests extend it.

## Tests

The whole run on the Mac:

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The `--skip` filters out the layer-2 tests that need the
real `mkvmerge`, which the Mac does not have; this pull request adds no layer-2 test.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `6e532d5` (Task 0) | 4870 | 0 | 5 |
| Task 1 | 4886 | 0 | 5 |
| Task 2 | 4902 | 0 | 5 |
| Task 3 | 4912 | 0 | 5 |
| Task 4 | 4920 | 0 | 5 |
| Task 5, after its fix round | 4937 | 0 | 5 |
| Task 6, after its fix round | 4945 | 0 | 5 |
| Task 7 | 4955 | 0 | 5 |
| Task 8 | 4963 | 0 | 5 |
| Task 9 | 4975 | 0 | 5 |
| Task 10 | 4991 | 0 | 5 |
| Task 11 (`263e518`) | 4997 | 0 | 5 |
| The fix wave, the head `69a34c8` | 5005 | 0 | 5 |

One timing failure was seen once and did not come again: in Task 10's implementer's run,
`a_call_that_answers_in_time_is_passed_through` of `lazymkv-platform`, a crate this branch does not touch. It passed
three times alone, and the controller's whole run on the same commit was 4991 passed.

This worktree has no private evidence clone, so in every run above the tests that read the recordings skipped (46
skip lines). On 2026-12-16 the whole run was made once more on `69a34c8` with `LAZYMKV_EVIDENCE` naming the clone:
5005 passed, 0 failed, 5 ignored, and 38 of those skips ran. The other eight tests look for the clone at
`corpus/owner` by path; with the clone linked there for one run, the `dev` crate's tests gave 619 passed, 0 failed,
and none skipped for want of the clone. The recordings' subtitle sections still skip on the Mac, which has no OCR
text for them. CI never has the clone, so these tests run only on a machine that has it.

`Cargo.lock` did not change: no new crate.

New files:

- `crates/core/src/plan/season.rs`: the sessions of a plan in force, the seasons a plan names, and the sentence of
  the show and the episodes, with their unit tests.
- `crates/fake-tools/tests/engine_tv.rs`: 24 tests, whole jobs through mapped TV discs, sessions, discards and
  restarts.
- The scenario folders `tv-mapped-season`, `tv-mapped-season-d2`, `tv-mapped-unlisted`, `tv-mapped-unlisted-late`,
  `tv-name-show-and-film` and `tv-mapped-remux-error` under `corpus/scenarios/`. Every value in them is made up.

New tests were also added to `engine_ipc.rs`, `engine_refile.rs`, `engine_restart.rs`, `compare_job.rs` and
`ctl_engine.rs` under `crates/fake-tools/tests/`, and to the unit tests of the crates touched.

CI on the head `69a34c8` (run 49814488876, 2026-12-16):

- ubuntu-24.04: 5047 passed, 0 failed, 5 ignored;
- windows-latest: 5119 passed, 0 failed, 14 ignored;
- macos-latest: the job never got a runner and was cancelled after 15 minutes in the queue, with no step run ("The
  job was not acquired by Runner of type hosted even after multiple attempts"). It is not a test failure, but it
  shows as a failed check and as a failed run. The Mac's own whole run above stands in for it.

The layer-2 smoke job on Windows passed (12 tests passing in its log). The other checks passed too: CodeQL, the crate
notices, the repository guards, the OCR models, the minimal FFmpeg build and the Windows package dry run. CI runs once
more on the commit of these notes, which changes documents only.
