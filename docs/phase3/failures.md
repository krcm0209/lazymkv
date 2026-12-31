# Phase 3, pull request 5: failures

These are the notes of pull request 5 of phase 3, pull request krcm0209/lazymkv#51, branch
`phase-3-failures`. It was cut at `f2209de` (main `6995b8c`, the plan `c65e68c` and the owner's answers to its
questions). The build's last commit that changes code is `c3ab814`; four later commits change tests only, up to
`c49e348` (see "Tests"). Three more commits change code after the owner's rulings of 2026-12-08 (see "The owner's
rulings on the four open questions"). The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the
design"), parts 9, 11, 12, 13 item 5, 14.1, 16 and 17, and the plan is
`docs/superpowers/plans/2026-12-06-phase-3-pr5-failures.md` ("the plan"). The notes of pull request 4 are
`docs/phase3/unsure-discs.md`, those of pull request 3 are `docs/phase3/fix-after.md`, and those of pull request 2 are
`docs/phase3/review.md`. These notes are written for the owner and for whoever builds pull requests 6 and 7. "Ruling"
below means a decision with its reason and its cost if it is wrong. The plan's own rulings are named T35-R1 to T35-R30,
and the rulings made while the work ran are named T35-E0 to T35-E34. The owner's rulings of 2026-12-08 are named OR-1
to OR-5. The work was recorded in a build ledger in a git-ignored working folder; these notes carry everything of it
that matters. A later fix, a tool that Windows cannot end, has its own part at the end, with T35-R31 to T35-R36.

The owner approved the plan on 2026-12-06 with the recommended answer to each of its two questions, said "Yes, build it"
the same day, and said "Yes, push it" on 2026-12-08. Four rulings were open questions put to the owner: T35-E25 (with
its stricter rule), T35-E28 (with T35-E31), T35-E29 (with the new sentence 22) and T35-E30 (which amends T35-R19). The
owner answered all four on 2026-12-08 (OR-1 to OR-4), and three changes were built for the answers (T35-E32 to
T35-E34). The owner then left the four narrow cases of T35-E32 as they are (OR-5). Every other ruling of T35-E0 to
T35-E27, and the other details of T35-E32 to T35-E34 beyond the owner's words, has not been ruled on by the owner
yet.

## What this pull request delivers

A job that stalls, loses a share, runs out of room or hits read errors now ends where spec 10 says, and comes back by
itself when the cause is gone, with no command from the owner.

In more detail, as built by this pull request (what a rip does after a read error or a silent run was changed by PU-5,
`docs/phase5/unreadable-title.md`):

- **The watchdogs of `makemkvcon`.** A rip whose progress stands still for `stall_timeout_s` (300) has its staging
  share asked. When the share does not answer, the rip is ended and the job waits in AwaitingShare. When it answers,
  the drive is marked "struggling" and the rip goes on. A rip that prints no line for `exit_wait_min` (30) is killed
  and, with the share healthy, fails as `MediaReadError` with "process did not exit", and the disc is not ejected. More
  than `read_error_rate` (20) read errors in a minute mark the drive as struggling; nothing is killed for them. A scan
  or a drive listing that prints no line for `stall_timeout_s` is killed; the scan takes its one retry.
- **`mkvmerge` and `ffmpeg`.** A remux or a subtitle extraction that prints no progress line for `stall_timeout_s` is
  killed. Each `ffmpeg` pass of step 10a, and the `ffprobe` packets run, has a ceiling: the longer of `exit_wait_min`
  and the title's own running time.
- **A share lost in any step.** VerifyFile in Ripping, Probe, the extraction, step 10a, Decide, Remux, VerifyFile in
  Remuxing and File each wait in AwaitingShare when a root they use does not answer, before they start or as the cause
  of their failure. Before, every step but the rip failed as `Unknown`.
- **A question to a share is answered within 30 s.** Reachability and free space go through one wrapper, `Bounded`;
  the title folder listed after a rip and the library folder Decide reads are bounded too. A call that does not answer
  in time counts as a share that does not answer, and so does a listing, the rip's own among them (T35-E28, T35-E33).
- **Waits that end by themselves.** The engine checks a waiting job every minute (AwaitingShare), every 10 minutes
  and after every cleanup pass (AwaitingSpace) or every hour (AwaitingTool, AwaitingMakeMkv), as `retry` checks it. A
  job that comes back and waits again at once is checked half as often each time, up to once an hour. Amended
  2026-12-30: for AwaitingMakeMkv a `retry` does more than the hourly check (`docs/phase2/engine.md`, "S80 and S81,
  2026-12-30").
- **A tool below its minimum version holds the job.** `mkvmerge`, `ffprobe` or `ffmpeg` below its minimum now holds the
  job in AwaitingTool, where phase 2 only reported it.
- **Room made before a job waits for space.** A space check short on the staging volume first deletes the rips of
  filed jobs, oldest filing first, before their retention ends. The job's record keeps the day, its sheet and its
  fix-after refusal name it, and `job.log` and `engine.log` say which rip went for which job. The `waiting`
  notification says how much room is missing. No other filed job's rip is granted on a volume while an early deletion
  there has not finished, or after one that freed nothing until the volume shows more room (OR-1, OR-3, T35-E32).
- **`lazymkvctl secret unset NAME`** removes a stored secret.
- **The job summary gains `struggling`**, shown by `status` and `watch`.

With it come the leftovers that earlier notes gave to this pull request:

- from pull request 4 (question 1 of the plan, answered (a)): `crates/ctl/src/review_cmd.rs` split into seven files;
  the head line of a mapped TV plan's sheet, which said "One point needs your answer." while nothing could be
  answered; and `--answer ... --yes`, which did not say that an approval would be held again;
- from pull request 3: the day of an early deletion is recorded;
- from pull request 2: a share that reads as "not found" is asked again before a rip folder is called gone, the review
  workers are bounded, and a discarded job whose data is gone stops being checked at every pass.

### Task by task

Task 0 (the start) and Task 17 (these notes) make no code commit. The commits are listed by short hash and subject,
from `git log --oneline 6995b8c..c3ab814`; `c65e68c` is the plan and `f2209de` the owner's answers. Each task is exactly
one commit (T35-E0).

- **Task 0, start.** The base was checked (`6995b8c` is an ancestor of the branch, and `origin/main` had not moved).
  With the owner's answer 2 (a), the Mac fetched Rust 1.100.1 and five crate files once: `regex` 1.13.2, `fancy-regex`
  0.20.2 and `ureq` 3.5.2, and with them `regex-syntax` 0.8.12 and `regex-automata` 0.4.19, the lock's own versions
  (the plan named three). Every later command ran offline, but for one build on 2026-12-08 (see "Tests"). The baseline
  whole run: 3988 passed, 0 failed, 5 ignored.
- **Task 1, `review_cmd` in seven files.** `crates/ctl/src/review_cmd/` holds `mod.rs`, `peer.rs`, `guided.rs`,
  `identity.rs`, `one_line.rs`, `discard.rs` and `tests.rs`. It is a move: 77 tests before and after (T35-R1, T35-E2,
  T35-E14). Commit `4374016` "ctl: review_cmd in seven files, with no change in what it does".
- **Task 2, two sentences of the review that were wrong.** A mapped TV plan whose only open point cannot be answered
  reads `One point is open and cannot be answered yet.` (T35-R2), and `--answer ... --yes` says when the job will be
  held again (T35-R3, T35-E3). Commit `d0c8dc3` "review: the head line of a mapped TV plan, and --yes says when the job
  is held again".
- **Task 3, the message-code table.** `core::robot::lines::MESSAGE_CLASSES` and `message_class`, today the five licence
  codes; `RunSummary.classed`; `LineEvent::Progress { moved }` and `LineEvent::ReadError` (T35-R4, T35-R5). Commit
  `c00a1f7` "core: the table of MakeMKV message classes, and progress that moved".
- **Task 4, the record's day, the summary's mark, the sheet's sentence and three settings.**
  `JobRecord.rip_deleted_unix`, `JobSummary.struggling`, `RipCheck::DeletedEarly` and `RipState::DeletedEarly`,
  sentences 1, 3 and 5 (T35-R12, T35-R13, T35-E16). Commit `4912197` "core: the day a rip went early, the struggling
  mark, and watchdog settings above 0".
- **Task 5, limits, stand-ins and the harness.** `Limits.stall`, `Limits.no_line` (T35-E5) and `Limits.read_error_rate`;
  pauses in the stand-in tool (`Response.pauses`, T35-R30, T35-E17); `FakeShares::set_free_after`;
  `Harness::set_limits`; four scenario folders (T35-E6). Commit `d14e922` "stand-ins: pauses, read errors, a write
  error, and free space that changes".
- **Task 6, every share call answers within 30 s.** `crates/platform/src/bounded.rs`: `SHARE_CALL_LIMIT`, `Bounded`,
  `within` and sentence 17 (T35-R16, T35-R17, T35-E7). The native engine wraps its connector in `Bounded`. Commit
  `a0920b0` "platform: a share call that does not answer in 30 s counts as unreachable".
- **Task 7, the watchdogs of `makemkvcon`.** `RipWatch`, `Struggle`, the kills `Silence`, `NoLine` and `ShareLost`, and
  sentences 6 to 10 (T35-R5 to T35-R9, T35-E8, T35-E18). Commit `3fdde16` "tools: makemkvcon's stall, silence and
  read-error rules".
- **Task 8, `mkvmerge` without progress, and a ceiling for `ffmpeg`.** `mkvmerge::STALLED` (sentence 11), `pass_ceiling`
  and sentence 12; one shared watcher, `run_watched`, for both drivers (T35-R10, T35-R11, T35-E13, T35-E19). Commit
  `b2c4ea5` "tools: mkvmerge is ended without progress, and ffmpeg's passes have a ceiling".
- **Task 9, the engine shows a struggling drive and retries a silent scan.** `Msg::Struggling` with the step's
  generation, sentences 20 and 21, and the scan's one retry after `SCAN_SILENT` (T35-R12, T35-E9). Commit `6134c57`
  "engine: a struggling drive is shown, and a silent scan is retried once".
- **Task 10, a share lost in any step waits for the share.** `lost_root`, `share_or_unknown`, sentences 13 and 14, and
  `rip_state`'s second `reach` (T35-R14, T35-R15, T35-E10, T35-E20 to T35-E22). Commit `b2e50d2` "engine: a share lost
  in any step waits in AwaitingShare".
- **Task 11, waiting states are checked by the engine.** `SHARE_CHECK_MINUTES` (1), `SPACE_CHECK_MINUTES` (10),
  `TOOL_CHECK_MINUTES` (60) and `WAIT_CHECK_MOST_MINUTES` (60) in `crates/engine/src/lib.rs`; `Msg::WaitCheck`, the
  timed check and the doubling (T35-R18, T35-R19). Commit `505586a` "engine: waiting jobs are checked every minute, ten
  minutes or hour".
- **Task 12, a job is held for a tool below its minimum.** `Step::usable`, the shared memory of judged tool files,
  `<tool>-version.txt` in the job folder, and `tool_found`'s list of tools per return state (T35-R20, T35-E11). New
  scenario folders `movie-direct-old-ffprobe` and `movie-direct-old-ffmpeg`. Commit `77b807f` "engine: a job waits for a
  tool that is below its minimum version".
- **Task 13, room is made from filed jobs' rips.** `crates/engine/src/room.rs` (`RoomDesk`, `with_room`, the ask's
  handshake), `Msg::RoomAsk`, `SpaceCheck` and `Shortfall`, sentences 15, 18 and 19, and the cleanup's deletion of a
  marked rip (T35-R21 to T35-R26, T35-E12, T35-E23 to T35-E26). Commit `c9641e9` "engine: a job short of room takes the
  oldest filed rips first".
- **Task 14, `secret unset`.** `SecretStore::remove`, `Request::SecretUnset`, `Owner::secret_unset` and
  `lazymkvctl secret unset NAME`, with sentence 2 (T35-R27). Commit `40b3d3c` "secret unset: a stored secret can be
  removed".
- **Task 15, two leftovers of the review pull request.** `REVIEW_WORKERS_MOST` (8) with sentence 4, and a discarded job
  whose data is gone handed to later passes with no root (T35-R28, T35-R29, T35-E27). Commit `f8ff0cb` "engine: at most
  8 review workers, and a discarded job is cleaned once".
- **Task 16, whole jobs.** Eight whole jobs: a share dropped mid-rip and back, room made from an older rip, room that
  appears by itself, a stalled remux, read errors, a share that refuses every write, `status` and `watch` showing the
  mark, and a restart while a job waits for space. Commit `395371e` "tests: whole jobs that stall, lose a share and run
  out of room".
- **The fix wave after the whole-branch review.** Three reviewers read the branch by area (core, tools and platform; the
  engine; `lazymkvctl`, the stand-ins and the tests). None found a Critical issue. One fix wave settled every item, and
  one scoped re-review found every item addressed. Commit `c3ab814` "failures: the fixes of the whole-branch review".
  The items are under "The whole-branch review" below.

## How each failure looks to the owner

The names, IDs, hosts, paths, sizes and times below are made up. `S:\staging` stands for the staging root and
`M:\Movies` for the library root.

`lazymkvctl status` prints the engine's snapshot as JSON with one space of indent per level; each job is one entry of
its `jobs` list, shown here on its own. An entry carries `message` only for a failed job (phase 2's ruling T7-c), so a
waiting job's sentence is read in the `waiting` notification and in the job's record (`state.json`), not in `status`.
Since 2026-12-29 (phase 5a, krcm0209/lazymkv#128) an entry ends with `sentence`, the text of that notification, for a
job that waits, is held or failed.
`lazymkvctl watch` prints the same entry in each `job_update` push, one JSON line each. A notification is the JSON
object the engine posts to each webhook: `event`, then `reason` or `class` where the event has one, `job_id`,
`fingerprint`, `title`, `drive`, `message` and `time`. Below, only its `event` and `message` are shown. A message is one
line; it is wrapped here.

The message texts quoted here are those of the time; today's are in `crates/engine/src/words.rs`.

### A stall

A rip whose progress stood still for `stall_timeout_s` while the staging share answered. The drive is marked, the rip
goes on, and no notification is sent for the mark (Z15). `status` shows the job's entry so:

```
{
 "id": "made-up-1",
 "state": {
  "state": "Ripping"
 },
 "title": "Made Up",
 "fingerprint": "MADEUP1",
 "drive": "E:",
 "created_unix": 1800000000,
 "updated_unix": 1800000420,
 "review_reasons": [],
 "notes": [],
 "class": null,
 "message": null,
 "struggling": true
}
```

`job.log` gets `t00-00800: the drive is struggling: no progress for stall_timeout_s` once. `struggling` goes back to
`false` when the rip ends, however it ends.

Had the staging share not answered at that check, the rip would have been ended and the job would wait in
AwaitingShare to return to `Ripping`. Its notification:

```
event: waiting
message: waiting: share: makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the
rip was ended
```

Once the share answers, a check of the next minute returns the job to `Ripping` with no command, and `resumed` is
sent.

### A lost share

The library share stopped answering when File was about to rename the partial file. The job waits in AwaitingShare to
return to `Verified`:

```
{
 "id": "made-up-2",
 "state": {
  "state": "AwaitingShare",
  "return_to": {
   "state": "Verified"
  }
 },
 ...
 "class": null,
 "message": null,
 "struggling": false
}
```

The keys left out are as in the stall's entry. The notification:

```
event: waiting
message: waiting: share: t00-00800: the library share holding M:\Movies does not answer (no route to the server); the
partial file M:\Movies\.lazymkv-partial\made-up-2-t00-00800.mkv.partial was not checked or renamed, and the job files
it once the share answers
```

A check every minute asks the share; when it answers, the job files with no command. A share call that never answers
reads `S:\staging is unreachable: S:\staging did not answer within 30 s` at CheckSpace, and a listing that never
answers names its folder: `<folder> did not answer within 30 s`.

### A short volume

The staging volume has too little room for the next rip, and no filed job's rip is left to delete. The job waits in
AwaitingSpace to return to `Planned`:

```
{
 "id": "made-up-3",
 "state": {
  "state": "AwaitingSpace",
  "return_to": {
   "state": "Planned",
   "mode": "direct"
  }
 },
 ...
 "message": null,
 "struggling": false
}
```

The notification:

```
event: waiting
message: waiting: space: S:\staging needs 12.4 GB more room (52.0 GB needed, 39.6 GB free)
```

Had a filed job's rip been there, it would have gone first. `engine.log` and both jobs' `job.log` then read `cleanup:
made-up-0: its rip is deleted early to make room for job made-up-3`, and with room enough the job would have ripped with
no wait. The sheet of `made-up-0` then says `This job's rip was deleted on 15 Jan to make room for another disc, so the
job cannot be filed again. To change it, rip the disc again (rip-again).`, and a fix-after of it is refused with `job
made-up-0's rip was deleted on 2027-01-15 to make room for another job: to change the job, rip the disc again
(rip-again)`.

Had that deletion failed, or freed no room, `made-up-3` would wait for space, and no other filed job's rip on that
volume would go at its later checks: not while the deletion of `made-up-0`'s rip has not finished, and after a deletion
that freed nothing not until the volume shows more room (OR-1, OR-3, T35-E32). `engine.log` says which it was, with
`cleanup: made-up-0: its rip could not be deleted early: <error>` or `cleanup: S:\staging shows no more room after the
rip of made-up-0 was deleted; no other rip is deleted for job made-up-3`.

### Read errors

More than 20 read errors in a minute, then MakeMKV failed the title. The drive was marked while the rip ran, and the
job fails as `MediaReadError` from `Ripping`:

```
{
 "id": "made-up-4",
 "state": {
  "state": "Failed",
  "class": "MediaReadError",
  "from": {
   "state": "Ripping"
  }
 },
 ...
 "class": "MediaReadError",
 "message": "MakeMKV reported the title failed (exit code 1)",
 "struggling": false
}
```

`job.log` gets `t00-00800: the drive is struggling: more than 20 read errors in a minute` once. The notification:

```
event: failed
message: MakeMKV reported the title failed (exit code 1); try the other drive
```

Changed 2026-12-28 by PU-5 (`docs/phase5/unreadable-title.md`): the job no longer stops at the first such title. The other titles
are ripped, the disc is ejected and the message names what is missing. Read errors with no progress for
`read_error_limit_min` (15) now end a rip. As built by this pull request:

Read errors alone never end a rip; only the mark is set. A rip that printed no line at all for `exit_wait_min` is killed
and fails the same way with `makemkvcon printed no line for exit_wait_min and was killed: process did not exit`.

### Other things the owner sees

- **`lazymkvctl secret unset NAME`** sends `secret_unset` and reads no standard input. It exits 0 also when nothing was
  stored, and 1 for a name that is not a secret (`<name> is not a secret name (design part 9.4)`) or a store that
  cannot remove it (`<name> could not be removed: <error>`). `status` then shows the secret as not set.
  `lazymkvctl secret` with another action exits 2 with `invalid choice: '<action>' (choose from 'set', 'unset')`.
- **A ninth review request in a row** (`review`, `identity_search`, a discard's preview, a fix-after's check or an
  identity's fetch, while eight still run) is refused with `the engine is working on 8 review requests already; ask
  again in a moment`.
- **A tool below its minimum** holds the job in AwaitingTool with the self-test's words, for example
  `mkvmerge is version <version>, below the minimum <minimum>`. The hourly check runs the version again and returns
  the job once the tool is new enough.
- **A setting of 0** in `stall_timeout_s`, `exit_wait_min` or `scan_timeout_min` is a settings problem:
  `<key> is 0: it must be at least 1`. `read_error_rate` may be 0.

## The owner's answers to the plan's two questions (2026-12-06, "As recommended")

1. The three small things pull request 4 left for the review command: (a) they are built here, as Tasks 1 and 2,
   before anything else.
2. A download on the Mac: (a) the Mac fetches Rust 1.100.1 and the bumped crates once, and every task is tested on the
   Mac as before.

The owner then said "Yes, build it" on 2026-12-06, and "Yes, push it" on 2026-12-08: the word to push the branch and
open the draft pull request (the plan's prerequisite 2). The pull request was marked ready for review (prerequisite 3)
on 2026-12-08 at the owner's word, "Mark it ready".

## The owner's rulings on the four open questions (2026-12-08)

The owner asked "Walk me through the four open questions", was given each question with what is built, why, its cost
if wrong and a pick, and answered "Yes, all four" to "Take my pick on all four?". The picks as they were put to the
owner, which the owner's words cover and nothing wider:

- **OR-1 (on T35-E25).** The stricter rule: "grant nothing more on a volume while an early deletion there has not
  finished."
- **OR-2 (on T35-E28 and T35-E31).** T35-E28 is kept, "and let the rip's own listing follow, so every listing behaves
  the same."
- **OR-3 (on T35-E29).** "keep the rule and the sentence, and apply question 1's cap here too: after a deletion that
  freed nothing, grant nothing more on that volume until it shows more room." The owner was told that the last part was
  the builder's suggestion and not in these notes. Sentence 22's words and the amendment of design part 9.5 were part
  of the same question and are accepted with it.
- **OR-4 (on T35-E30).** "keep it, and drop the count when a job ends" (the parked finding M1).
- **Where.** "My picks mean three small code changes (the cap for 1 and 3, the rip's own listing, the dropped count). I
  would build them on this branch before the merge, with tests, and record your rulings in the notes."

So T35-E25, T35-E28, T35-E29 and T35-E30 are ruled on by the owner: kept, with the additions above. T35-E31 is
replaced by T35-E33. The three changes are T35-E32 (the cap of OR-1 and OR-3), T35-E33 (OR-2) and T35-E34 (OR-4),
under "The execution rulings". Each was built by one implementer, reviewed before its commit, and is one commit:

- `d26084b` "makemkv: a title folder listing that does not answer after a rip is a lost share" (T35-E33);
- `20b801a` "engine: a job's count of returns is dropped when the job ends" (T35-E34);
- `6370826` "engine: a volume is held while an early deletion is unfinished or freed nothing" (T35-E32).

**OR-5 (on the narrow cases of T35-E32), the same day.** The owner was told of the four narrow cases in which one more
filed job can still be marked for no room, and that the second and third could be closed at the price of a hold that
only a restart ends when an asking thread dies. Asked "Leave the cap's four narrow cases as recorded, or close two of
them before the merge?", the owner answered "Leave them". So the four cases stay under "Known limits" and nothing
more is built for them. The words cover the four cases and nothing wider.

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan's rulings are its calls where the
design is silent or leaves the choice to the builder; their reasons are the plan's own words where it gives one, and
the plan gives no cost for T35-R22 and T35-R30. The execution rulings are taken from the ledger, each as it finally
stands. Where one ruling amends another, it is marked. The owner has ruled on T35-E25, T35-E28, T35-E29 and T35-E30
(OR-1 to OR-4, above) and on the four narrow cases of T35-E32 (OR-5), and on no other execution ruling.

### The plan's rulings (T35-R1 to T35-R30)

- **T35-R1 (the split).** `review_cmd.rs` becomes the folder `crates/ctl/src/review_cmd/` with seven files. It is a
  move: no sentence, signature or test changes. If wrong: the files are cut at other lines later; nothing the owner
  sees changes. As built, two items sit elsewhere than the plan's list (T35-E2, T35-E14).
- **T35-R2 (the head line).** The sheet's head line counts an identity point that cannot be answered as "cannot be
  answered yet". A rip point still counts as needing an answer, as T32-R4 has it. If wrong: one head line reads
  differently.
- **T35-R3 (`--yes` says so).** `--answer ... --yes` names the open titles point and the open identity as the guided
  review does, and prints the existing sentence "Accepted. The job will be held again until ... is answered." It still
  sends the approval. If wrong: the owner wanted it refused; that is a one-line change.
- **T35-R4 (the message-code table).** The table is `core::robot::lines::message_class`. The line reader keeps the
  first message the table names with its class (`RunSummary.classed`), a scan fails with that class, and a rip fails
  with it unless it is a licence message, which keeps its own event. So a new row needs no other change (Z13). If
  wrong: a first sighting of a new class also needs a line in the drivers.
- **T35-R5 (progress and silence).** "Progress" is a `PRGV` line whose three numbers differ from the `PRGV` line before
  it; the first one counts. "Silence" is no line on standard output; standard error does not count, since `makemkvcon`
  prints its robot lines on standard output. If wrong: a run that only repeats one `PRGV` line is called stalled when
  it is not.
- **T35-R6 (the stall's share check).** The stall count of a rip starts when the run starts and again at each
  progress. The share is asked each time `stall_timeout_s` passes without progress, not once, so a share that drops
  later in one long stall is still seen. The check runs on the driver's watch thread, so a `cancel` that arrives during
  it waits for the share's answer, at most the 30 s bound. If wrong: a cancel is up to 30 s late in that one case. As
  built the wait can be 60 s (T35-E18). Since the fix wave, a check that answers "not healthy" ends the rip only when
  no progress moved while it was asked (the review's A1).
- **T35-R7 (a silent rip, and the exit wait).** The silence rule covers a rip before its final message. After the kill
  the rip is classed by the share check with "read errors" true, so a healthy share gives `MediaReadError`. The phase
  2 kill after the final message (`exit_wait_min`) is classed the same way for a rip. A scan or a drive listing killed
  by the exit wait stays `Unknown`, since it wrote nothing to staging and spec 10.4's sentence names a rip or copy. If
  wrong: a scan that hangs after its last line needs `retry` where it could have resumed at the next insertion.
- **T35-R8 (read errors).** More than `read_error_rate` `MSG:2003` lines within any 60 s, by the driver's own clock,
  marks the drive as struggling. Exactly the rate does not. If wrong: the mark comes one line early or late.
- **T35-R9 (a silent scan or drive listing).** A scan that prints no line for `stall_timeout_s` before its final
  message is killed and shares the one retry of the scan past `scan_timeout_min`. A job's drive listing gets the same
  rule and fails its step as `Unknown`, as its other kills do. The design names only the scan; a listing that hangs
  would hold the disc phase for ever. If wrong: a listing slower than 300 s without a line is ended.
- **T35-R10 (`mkvmerge`).** Any `#GUI#progress` line counts, moved or not, as spec 10.4 words it, and the count starts
  at the run's start. A remux killed this way is classed by `reach` of the staging root and of the library root; an
  extraction by `reach` of the staging root. If wrong: a remux that repeats one percentage for ever is not ended.
- **T35-R11 (`ffmpeg`'s ceiling).** `ffmpeg`'s passes run with `-nostats`, so they print nothing and cannot take the
  silence rule (design part 17). Each run of step 10a, and the `ffprobe` packets run, gets a ceiling: the longer of
  `exit_wait_min` and the title's own running time. A pass slower than the film plays is taken as stuck. Past the
  ceiling the run is killed and the step is classed by the share check. If wrong: a good pass on a very slow share is
  killed; the job waits or fails `Unknown`, and `retry` runs it again. The job's message keeps the step's prefix
  (T35-E19).
- **T35-R12 ("drive struggling").** It is kept in the owner thread's memory, never in the job's record. `JobSummary`
  gains `struggling`, a boolean that is always written. It is set at the first mark of a step, stays until that step
  ends however it ends, sends a `job_update` when it changes and writes one `job.log` line when it is set. A restart
  starts with no job marked. If wrong: after a crash the mark is lost until the run stalls again. As built the line is
  written once per kind (sentence 20 or 21) and rip run; see "Known limits".
- **T35-R13 (settings of 0).** `stall_timeout_s`, `exit_wait_min` and `scan_timeout_min` of 0 are settings problems.
  `read_error_rate` may be 0. If wrong: a settings file with a 0 there is refused where it was read before.
- **T35-R14 (a step's failure classed by the share).** A root found unreachable before a step touches it feeds
  `ShareLost` with a sentence, as CheckSpace does. A tool or file error of a step is classed after it: when a root the
  step uses does not answer, the step's own failure event carries `Output` with `ShareUnreachable`; otherwise it stays
  `Unknown`. This is done for VerifyFile in Ripping, Probe, the extraction, step 10a, Decide, Remux, VerifyFile in
  Remuxing and File. If wrong: a step that fails for another reason while a share is also down waits for the share
  first, and then fails as before. Extended by T35-E21 and T35-E22.
- **T35-R15 ("not found" on a lost share).** `refile::rip_state` asks `reach` again before it reports a title folder
  gone, because Windows reports a dropped share as "not found" (`review.md`). No other place needs it: File and Decide
  ask again already, and a deletion that finds nothing deletes nothing. If wrong: one more `reach` per fix-after check.
- **T35-R16 (the 30 s bound).** The bound is one wrapper, `Bounded`, around the share connector. At most one call per
  root and kind (`reach`, `free_bytes`) runs at a time; a second caller waits for the same answer. A call that has not
  answered after 30 s counts as unreachable, and its thread stays parked until the system gives up. So a share that
  never answers costs at most two parked threads per root. If wrong: those threads live until the engine stops. The
  two listings of T35-R17 are not merged this way (see "Known limits").
- **T35-R17 (which listings are bounded).** "A listing" in the design's part 9.3 is the two listings a step's verdict
  rests on: the title folder after a rip (`mkv_files`) and the library folder Decide reads (`library_facts`). Other file
  calls on a share (a stat, a rename, a delete) keep the system's own time-out. If wrong: such a call on a dead share
  holds its thread until Windows gives up, as today. Amended by T35-E28: a listing by a step (VerifyFile in Ripping,
  Probe, the extraction, Remux, Decide's library folder) past the bound is a lost share. Since T35-E33 the rip's own
  listing of the title folder is one too.
- **T35-R18 (the periods of the timed checks).** The waiting checks use the engine's `Timers`: 1 minute for
  AwaitingShare, 10 for AwaitingSpace, 60 for AwaitingTool and AwaitingMakeMkv. The first check comes one period after
  the job starts to wait. A timed check is the re-check `retry` runs, with no client to answer. If wrong: the first
  return is up to one period late. Amended 2026-12-30: in AwaitingMakeMkv a `retry` returns the job also when nothing
  changed and MakeMKV and its key pass; the timed check still needs a change (`docs/phase2/engine.md`, "S80 and S81,
  2026-12-30").
- **T35-R19 (half as often).** A job that a timed check returns and that waits again before any step of it succeeds
  is checked half as often each time: 1, 2, 4 minutes and so on, up to 60. The count starts again once a step of the
  job succeeds. This is what keeps a share that answers `reach` but refuses writes from ripping one title again every
  minute. `retry` is not slowed. If wrong: a share that drops often brings a job back later than it could. Amended by
  T35-E30, which the owner kept (OR-4); a job that ends loses its count (T35-E34).
- **T35-R20 (the tool-minimum hold).** A job is held in AwaitingTool for `mkvmerge`, `ffprobe` or `ffmpeg` below its
  minimum, in the states where it is held when that tool is missing. Only a version read as below the minimum holds;
  no version, an unreadable one or a version run that fails does not, as the self-test judges them. A tool file is
  judged once per engine run, again when its size or time changes. If wrong: one short version run per tool and engine
  run that nobody needed. How a held job is checked again is T35-E11.
- **T35-R21 (only the staging volume).** Room is made only on the staging volume: the rips of filed jobs are there.
  When the short volume is the library's and staging is another volume, nothing is deleted. If wrong: nothing; no
  other data may be deleted.
- **T35-R22 (which rip may go), amended by T35-E24.** A filed job's rip may go early when its state is `Filed`, it has
  a filing day, its staging root is on the short volume, its tuning copy is not pending, it is not being filed again
  and its rip did not go early before. The oldest filing goes first; of two with one second, the lower job ID. The plan
  gives no cost. As built the job must also not be the asking job, have a name shaped like a job ID, have no dataset
  copy running, and have a retention that has not ended (T35-E24).
- **T35-R23 (mark first, then delete).** The owner thread picks the job, writes the day into its record
  (`rip_deleted_unix`) and only then answers; the asking thread deletes the folder and keeps `replaced\`. So a
  fix-after that arrives at that moment is refused from the record, and no rip is deleted under a re-filing. A folder
  that a crash or an error left is deleted by the next cleanup pass. If wrong: a rip whose deletion failed is refused
  for fix-after while its files are still there for a while. As built the owner first claims the ask and grants
  nothing to an asker that gave up, and grants nothing once the engine is stopping (the safety review's I1).
- **T35-R24 (only an early deletion writes the day).** The day a retention ends is computed from the filing day, as
  the refusal does today. If wrong: nothing the owner sees.
- **T35-R25 (who asks for room).** CheckSpace before a rip, CheckSpace before a remux, and AwaitingSpace's check, timed
  or by `retry`. If wrong: none; these are all the space checks.
- **T35-R26 (the missing amount).** `SpaceShort` now carries a sentence that says how much room is missing, so the
  record, `status` and the `waiting` notification show it (design part 9.5). This reverses the final review's N1 of
  pull request 3, which kept the notification at "waiting: space". Sizes are decimal gigabytes with one decimal, the
  missing amount rounded up. If wrong: one notification text. As built, `status` does not show it: a summary carries
  `message` only for a failed job (phase 2's T7-c). The record and the notification do. Since 2026-12-29 (phase 5a)
  `status` shows it too, at the end of the job's `sentence`.
- **T35-R27 (`secret unset`).** `secret unset` of a name that is not stored is `ok`. An unknown name is refused, as
  `secret set` refuses it. If wrong: a typing error in a known name is not noticed; `status` shows which secrets are
  set.
- **T35-R28 (the review workers' bound).** At most 8 review workers run at a time (`review`, `identity_search`, the
  discard preview, the fix-after check, the identity fetch). One more request is refused with a sentence. They are
  still not joined at stop, since each may sit in a file call on a share. If wrong: a ninth request in a row has to be
  sent again.
- **T35-R29 (a discarded job cleaned once).** A discarded job whose data a pass found gone on every root is left out
  of later passes of that engine run. This is kept in memory; after a restart it is checked once more. If wrong: one
  more check per restart. Built as T35-E27 says.
- **T35-R30 (the stand-ins).** The stand-in tool gains pauses between lines, and nothing else: read errors, a write
  error and a failed title are plain scenario text, silence until killed is `hang_after_line`, and the fake shares
  already stop answering, block and come back. They gain free space that changes after a number of reads. The plan
  gives no cost. As built the fake shares also gained a listing that stalls while the root answers
  (`FakeShares::stall_listings`, the fix wave's B1).

### Standing rulings of the build

- **T35-E0 (one commit per task).** Each task's work is staged, reviewed as a staged tree, and committed once the review
  is clean, so each task is exactly one commit and none is amended or re-dated. Why: the plan's Global Constraints say
  so (as T34-E1). If wrong: a task's work sits uncommitted during its review; each staged tree's id was written in the
  ledger.
- **T35-E1 (no clippy).** `clippy` is not on the Mac (the toolchain's minimal profile), and CI does not run it, so the
  plan's clippy step is a build of all targets that prints no warning. Why: installing clippy would be a download the
  owner's yes to question 2 does not cover. If wrong: a lint clippy would have found is not found; CI would not have
  found it either.
- **T35-E15 (reviews tiered by stakes).** Tasks 1 to 5, 14 and 15 (narrow, with a complete specification) were
  reviewed at a lighter tier, and Tasks 6 to 13 and 16 (watchdogs, share calls, timers, room and deletion) at the
  deepest tier, as the whole-branch review was. When a lighter review refutes something that would matter if true, one
  deep check decides. Why: the owner's standing rule that verification is tiered by stakes. If wrong: a defect in a
  narrow task reaches the whole-branch review.
- **T35-E20 (settle before reading transitions), extended.** A whole-job test that waits for a state and then reads
  transitions or notifications settles first (`h.settle()`, or a wait on the thing it reads), because the store writes
  `state.json` before it appends to `transitions.jsonl` and the notifier runs on its own thread. It was first ruled for
  `a_staging_share_that_stops_answering_during_the_extraction_waits_as_awaiting_share` (on main already, which Task 10
  owns because it changes that failure's class), then extended to every such test this build met:
  `a_remembered_file_for_another_stream_list_holds_the_job`, `a_restart_after_the_replace_takes_the_rename_as_done`,
  and in the fix wave C1 to C5. Why: each failed once under load and passed alone; the missing settle alone explains
  it. If wrong: one line in a test the plan does not name.
- **T35-E23 (two reviewers for Task 13).** Task 13 was reviewed by two reviewers at once, one for the specification
  and quality, one only for the safety of the deletion (its rules, scenarios and a test per rule). Why: it is this pull
  request's one new deletion and its diff was large. If wrong: one more review seat.

### The execution rulings

- **T35-E2 (two items the plan did not place).** `fn discarded` went to `mod.rs`, and `enum Verdict` to its one user's
  file; any other unnamed item likewise. Why: the plan's list of Task 1 did not place them. If wrong: an item sits in
  another file than a reader expects; nothing the owner sees.
- **T35-E3 (Task 2's tests).** The one-line test builds its document with the test module's helpers so that the titles
  point is open and the one-line form reaches `send`, and gives an ID with its title key; the assertions stay. The
  existing `a_rip_point_needs_an_answer_and_is_not_for_a_later_version` pins the plan's second test, and no twin was
  added. Why: the plan's `titles_doc` cannot reach `send`, and the second test existed already. If wrong: none the owner
  sees; a test has another fixture than the plan named.
- **T35-E4 (the pause test), replaced by T35-E17.** It first ruled that the stand-in's pause test asserts at least
  300 ms between reading line 1 and line 2, and no upper bound, against the plan's "before 300 ms" (the Global
  Constraints forbid asserting that something took less than a given time). If wrong: none. T35-E17 replaced its
  assertion.
- **T35-E5 (`no_line` beside `stall`).** `Limits` gains `no_line` beside `stall`. Both are `stall_timeout_s` in
  `from_settings`, so the engine behaves as the plan says. `stall` is the rip's progress rule only; `no_line` is the
  scan's and the listing's `NoLine` and `mkvmerge`'s `STALLED`. The harness gives both 10 s. In a whole-job test, a
  limit a healthy run must also stay under (`no_line`, `exit_wait`, `header`, `scan`) is never below 2 s times the CI
  factor. Why: one short `stall` would also bound the first line of every healthy listing, scan and remux of a whole
  job, which is flaky under load. If wrong: one more field than the plan; a few tests wait 2 s (8 s with `CI` set) for a
  kill.
- **T35-E6 (driver tests build their stand-ins inline).** The driver test files keep building stand-ins inline, with
  the shape the plan gives for the named scenario. Task 5 created the four folders a whole-job test names
  (`movie-direct-rip-stall`, `movie-direct-read-errors`, `movie-direct-write-error`,
  `movie-direct-two-subs-extract-hang`), not `movie-direct-read-errors-slow` and `movie-direct-remux-slow`, which only
  driver tests use. Why: those files read no corpus folder. If wrong: two folders are added later.
- **T35-E7 (sentence 17's number).** `<n> s` is whole seconds when whole (`30 s`), else seconds as a decimal without
  trailing zeros (`0.3 s`), from integer nanoseconds. One helper, `seconds_text`, makes it, and sentence 12 uses it
  too. Why: a limit under a second (tests only) needs a form, and a float gave noise such as `1.1179999999999999 s`
  (Task 6's review). If wrong: wording of a test-only case.
- **T35-E8 (the listing's kill).** Task 7 also edits `crates/engine/src/steps.rs`, and a job's listing killed as
  `NoLine` fails with `LISTING_SILENT` (sentence 10). The rule is in the driver, so a listing outside a job (the
  self-test's) has it too; where it also has a header limit, whichever passes first ends it. Why: no task mapped the
  kill, and the engine matches `Kill` exhaustively. If wrong: a self-test listing that is silent for `stall_timeout_s`
  is ended as "silent" and not at its other limit.
- **T35-E9 (a mark carries its step's generation).** `Msg::Struggling` carries the running step's generation, as
  `StepDone` does, and a mark of another generation is dropped. Why: a late mark could land on the next step. If wrong:
  none.
- **T35-E10 (Task 10's scenarios).** The partial file's check test uses a new folder,
  `movie-direct-partial-ident-error`, with made-up values, that fails the `-J` of the `.partial`. The Ripping twin is
  `movie-direct-ident-error` with staging lost, in `engine_failures.rs`. The header-limit test stays as it is and gains
  no twin, so no new test waits 10 s. Why: the scenario the plan named fails the title's ident in Ripping, not the
  partial's. If wrong: none the owner sees. Since 2026-12-30 both scenarios fail `ffprobe`'s header read in its place.
- **T35-E11 (how a tool's version is remembered).** The memory of judged tool files is one value shared by the steps
  and the re-check. A step judges a file once per engine run. A re-check of a job that waits for a tool runs the
  version again on its own thread and replaces the memory's entry, so a newer tool is seen at the next check; one that
  cannot start drops the entry, and one its cancel ended returns no job. No tool runs on the owner thread: there
  `tool_found` reads the memory only. The version run is recorded in the job folder as `<tool>-version.txt`, with its
  run files. `tool_found` needs, per return state: for `Inspecting` and `Ejected`, `mkvmerge`, `ffprobe` and `ffmpeg`;
  for `Verified`, none; for any other file-phase return, `mkvmerge`. Why: a memory keyed on the file alone cannot see a
  newer version, and `tool_found` also runs on the owner thread after a self-test. The list per state came from Task
  12's review: with `ffmpeg` missing from it, a job held for an old `ffmpeg` was returned and held again every hour. If
  wrong: one version run per waiting job and check (hourly).
- **T35-E12 (one deletion function).** The deletion of a job's staging folder but its `replaced` folder is one
  `pub(crate)` function, `delete_rip_but_replaced`, that returns the error and logs nothing; the cleanup's old function
  and `room.rs` both call it. The restart test may write the mark into the saved record as a crash would have left it.
  Why: the old function was private, took a `kept` argument and logged. If wrong: none.
- **T35-E13 (small gaps).** `pass_ceiling` lives in `crates/tools/src/ffmpeg.rs`; a file the plan does not list is
  edited where the compiler asks and named in the task's report; a test filter that misses some of a task's tests is
  replaced by the whole test file. Why: the plan left these open. If wrong: none.
- **T35-E14 (`Asked` stays in `guided.rs`).** The plan listed `Asked` under `identity.rs`, but it is "what the owner
  typed at an item's question", and only `ask_item` in `guided.rs` uses it. Why: following the list would widen its
  visibility for no user; the plan's list was wrong there. If wrong: none the owner sees.
- **T35-E16 (an early deletion's day wins).** A record's early-deletion day wins over an ended retention, on the sheet
  and in the refusal, and the owner thread reads the record before anything else (no share read). Why: the plan said
  "before any share is asked" and was silent on the retention. If wrong: the sheet of such a job names the deletion's
  day and not the retention's last day.
- **T35-E17 (the pause test), replaces T35-E4's assertion.** The stand-in's pause is 1000 ms; the test asserts at least
  300 ms between the two reads and at least 1000 ms for the run, and no upper bound. Why: Task 5's review found no
  tolerance for a reader that wakes late for line 1. If wrong: the test waits 1 s.
- **T35-E18 (a cancel during the stall check can wait 60 s).** The rip's stall check asks `reach` and then, when the
  root answers, `free_bytes`; each is bounded at 30 s. A cancel that arrives during the check can so wait up to 60 s,
  not T35-R6's 30 s, in the one case where `reach` answers and the free-space read does not. Why: the build kept it as
  it is (not ruled on by the owner); both calls are needed to call the share healthy. If wrong: a cancel is up to 60 s
  late in that case.
- **T35-E19 (a ceiling kill's message keeps its prefix).** A ceiling kill's job message keeps the step's own prefix
  (`<key>: ` in step 10a, `subtitle stream s:<n>: ` in step 10) before sentence 12, as every other failure of those
  steps does; the driver's own text is sentence 12 alone. Why: consistency with those steps' other failures. If wrong:
  a few words stand before sentence 12 in the message.
- **T35-E21 (File's folder and rename classed by the share), amended.** File's creation of the final folder and its
  plain rename failure (no file moved aside) go through `share_or_unknown` with the library root, so they wait in
  AwaitingShare when that root does not answer. A failed replace with a file moved aside, and the put-back, stay
  `Unknown` as before: running File again with a moved-aside file is not proven harmless. It first also made Decide's
  title-document error ask staging; that part was taken out again, since that error cannot come from a staging read (an
  unreadable staged text reads as a skipped section), and it is classed by the library root only. Why: design part 10
  binds over the plan's narrower list: every step that finds a root it needs unreachable, before it starts or as the
  cause of a failure, waits in AwaitingShare. If wrong: a File that fails for another reason while the share is also
  down waits for the share first, and then fails as before.
- **T35-E22 (Remux's partial folder).** When Remux cannot create the partial folder and the library root does not
  answer, the step gives the same `ShareLost` and sentence as its own `reach` check a moment earlier would have
  (sentence 14's Remux sentence), not the folder sentence with sentence 13 added. Why: nothing was started, and the
  folder sentence tells the owner to retry, which a waiting job does not need. If wrong: the folder's own error text is
  not shown in that one case.
- **T35-E24 (a rip past its retention is never picked).** A filed job whose retention has ended is never picked for
  room. Its folder is the cleanup pass's, whole, at its next pass. T35-R22's list gains that condition. Why: Task 13's
  review found a Critical issue: on an engine that had run longer than `retention_days`, the first shortage would walk
  every old filed job first, write today's day into each record, log sentence 18 for rips long gone, and give each one
  a false day on its sheet and in its refusal. If wrong: room held by a rip whose retention ended since the last pass
  is freed one pass later.
- **T35-E25 (the first failed deletion ends the run). Ruled on by the owner (OR-1): kept, with the stricter rule,
  built as T35-E32.** `with_room` ends its run at the
  first deletion that fails, and asks for no other rip. The test is
  `a_rip_that_cannot_be_deleted_is_logged_and_no_other_is_asked` (the plan named
  `a_rip_that_cannot_be_deleted_is_logged_and_the_next_is_asked`). Why: the design is silent on a failed deletion, and
  means the early end of a fix-after as the price of room really made. As the plan had it, one shortage on a share that
  refuses deletions (read-only, a permission, a full volume) would mark every filed job, end all their fix-after
  windows, and have the next good cleanup pass delete all those rips though no room was needed any more. As first
  built, one job was marked per check, so a share that refused deletions for hours marked one more filed job at every
  check of a waiting job. The stricter rule, nothing more granted on a volume while an early deletion there has not
  finished, caps it at one (OR-1, T35-E32): a later check is granted no other rip while that deletion is unfinished.
  If wrong: with one locked file (a rip open in a player) the job waits for space until a cleanup pass deletes that
  rip, and only then is the next rip granted.
- **T35-E26 (a cancelled step asks for no room).** `with_room` asks for nothing more once the step or check it runs in
  is cancelled. Why: a cancelled job needs no room (a minor finding of Task 13's review). If wrong: none.
- **T35-E27 (a cleaned discarded job keeps one deletion).** A discarded job whose data a pass found gone on every root
  is not left out by `left_out_of_cleanup`, as the plan's Task 15 said; it is handed to later passes with no staging,
  library or tuning root (`cleanup::without_roots`). Why: the plan's way would stop the six-month deletion of the job's
  old TMDb copies for the rest of the run; this way asks no share, counts in no "skipped" line and keeps that deletion.
  If wrong: such a job is named cleaned again by every pass (one set insert).
- **T35-E28 (a listing that does not answer is a lost share). Ruled on by the owner (OR-2): kept, and the rip's own
  listing follows (T35-E33).** A listing that does not
  answer within the share limit is a lost share at once, with no second `reach` question: the job waits in
  AwaitingShare, and its message keeps the step's sentence with sentence 17 in it (sentence 13 is not added). This holds
  for the engine's listings: the title folder listed by VerifyFile in Ripping, Probe, the extraction and Remux, and the
  library folder Decide reads. As first built, the rip's own listing of the title folder (`rip_outcome` in
  `crates/tools/src/makemkv.rs`) was left out (T35-E31); since T35-E33 it is a lost share too. Why: design part 9.3
  says so in words ("a call that does not answer counts as
  unreachable"); T35-R17 built the bound and not the class, so with the root answering `reach` and the listing hanging,
  the job ended `Failed` and needed `retry` (the whole-branch review's B1). If wrong: a share whose root answers while
  one folder hangs gives a job that waits and returns (after 1, 2, 4 ... 60 minutes, with one hung listing of 30 s per
  return) where it ended `Failed` before; the owner sees a waiting job, not a failed one. The other way was to take
  T35-E28 back, and T35-E30 would then not be needed.
- **T35-E29 (a deletion that frees no room ends the run). Ruled on by the owner (OR-3): the rule and sentence 22 are
  kept, with the cap of T35-E32.** `with_room` ends its run when
  a deletion that succeeded did not raise the volume's free room, and writes a new line, sentence 22, to `engine.log`
  and to the asking job's `job.log`: `cleanup: <root> shows no more room after the rip of <id> was deleted; no other rip
  is deleted for job <other>`. The step then goes on as when nothing is left to delete: AwaitingSpace with sentence 15.
  A deletion that raised the free room, but not enough, goes on to the next rip. Why: design part 9.5 says "until the
  check passes or none is left"; this reads it by its purpose (room really made), as T35-E25 read it for a refused
  deletion. On a share with a recycle bin or snapshots the literal rule would delete every filed rip of the volume in
  one run for nothing and end all their fix-after windows. The engine deletes less than the design's words, never
  more. If wrong: on a share that shows freed room late the job waits for its next check (10 minutes) though room was
  made. As first built, one more rip still went at each later check while the job waited; since T35-E32 none goes
  until the volume shows more room than it did after that deletion. The owner accepted this rule, sentence 22's words
  and the amendment of design part 9.5 (OR-3).
- **T35-E30 (when the count of returns starts again), amends T35-R19. Ruled on by the owner (OR-4): kept, and the
  count is dropped when a job ends (T35-E34).** A job's count of
  returns starts again only when a step of the job succeeded and the job then waits in another state than at its last
  timed wait. A job that comes back to the same wait (the same state with the same `return_to`) keeps its count
  although a step succeeded in between. Why: T35-R19 as built ("the count starts again once a step of the job
  succeeds") let a listing that hangs after a rip that succeeded rip the title again every minute for ever, which the
  plan's Review Focus 1 forbids, and T35-E28 opened that path (the fix wave saw the timer fire after 1, 1 and 1 minute;
  with this ruling 1, 2, 4 and 8). If wrong: on a disc with several titles, a share that drops once during each title
  brings the job back after 2, 4, ... minutes (at most 60) and not after 1 each time. The other way was to take T35-E28
  back (a hung listing with an answering root ends the job `Failed` as in phase 2); the design's words in part 9.3
  decided against it.
- **T35-E31 (the rip's own listing is left as it is). Replaced by T35-E33 after the owner's ruling OR-2.** Made on
  2026-12-08, after the notes were checked against the code. The rip's own listing of the title folder (`rip_outcome`
  in `crates/tools/src/makemkv.rs`) was bounded at 30 s but not changed by T35-E28. Why: the whole-branch review allows
  one fix wave, that wave was done, and T35-E28 was itself an open question for the owner, who decided that the rip's
  own listing follows. While it stood, a share whose root answered while the title folder's listing hung right at a
  rip's end failed that job `Unknown`, as in phase 2.
- **T35-E32 (the cap on early deletions), under OR-1 and OR-3.** The owner thread keeps one hold per volume, in memory
  only, with two facts, and grants nothing on a volume while either stands. The first fact, `unfinished`, is the job
  whose early deletion was granted and is not known to have finished. It is set at the grant. It ends when the asking
  thread reports how that deletion ended, when a cleanup pass reports that job's rip gone (`PassDone::rip_gone`,
  `Msg::RipsGone`), or when that job is gone or no longer `Filed` with its mark. The second fact, `floor`, is the free
  room read after a deletion that freed nothing. It ends at an ask whose own reading is higher, and when two reports
  meet the larger floor is kept. Each ask carries the asking thread's own reading of the free room
  (`RoomDesk::ask(for_job, volume, free)`), so the owner thread still reads no share. The asking thread reports once
  per deletion that succeeded (`RoomDesk::done`, `Msg::RoomDone`), right after its next check and with that check's
  reading: `NoGain` with the free room when the check is still short on the volume and reads no more than before the
  deletion (sentence 22 is written then, also for a cancelled run), `Deleted` for any other answer. So a hold stands
  until the asker has read the room after its deletion. A deletion that failed and a grant that was refused report
  nothing, so that hold stands until a pass finds the rip gone or the job is no longer `Filed` and marked. One job's
  report never ends another job's fact, and a hold on one volume says nothing about another. No sentence is added: a
  held volume refuses without a log line, and sentence 18 at the grant, then sentence 19 or 22, says why. Why: OR-1
  and OR-3. As first built, T35-E25 and T35-E29
  ended one run, but each later check of the waiting job (every 10 minutes and after each cleanup pass) marked one
  more filed job, for no room, on a share that refuses deletions or has a recycle bin. If wrong: a job waits for space
  while older rips could go, until the stuck deletion finishes or the volume shows more room; a share that always
  refuses a deletion holds its volume until a restart (the cost the owner was told). The owner's words are OR-1 and
  OR-3; what "finished" means, when each fact ends, the larger floor, that a restart forgets the holds and that no
  log line is added are the builder's and are not ruled on; the four narrow cases are left as they are by the owner
  (OR-5). The task's first review found a fault in the first form
  of this ruling (with two askers on one volume a second filed job could be granted in a gap); the form above is the
  amended one, and its re-review traced the orders in which two or three askers, a pass and a stop can meet and found
  at most one grant outstanding per volume. Tests: in `room.rs`
  `an_ask_carries_the_free_room_and_a_deletion_is_reported_after_the_next_check`,
  `a_deletion_after_which_the_room_is_no_higher_reports_no_gain_with_the_reading_after_it`,
  `a_deletion_after_which_the_check_passes_or_the_room_rose_reports_deleted`,
  `a_cancelled_run_after_a_deletion_that_freed_nothing_still_reports_no_gain` and
  `a_deletion_that_failed_and_a_refused_grant_report_nothing`; in `cleanup.rs`
  `a_pass_names_the_marked_jobs_whose_rip_is_gone` and `a_pass_names_no_marked_job_whose_deletion_failed` (Unix only);
  in `owner/tests.rs` `a_rooms_hold_keeps_its_two_facts_apart` and
  `the_owners_unfinished_hold_stands_only_for_a_filed_marked_job`; in `engine_failures.rs` the whole jobs
  `while_an_early_deletion_has_not_finished_no_other_rip_is_granted_on_the_volume` and
  `after_a_deletion_that_freed_no_room_nothing_is_granted_until_the_volume_shows_more_room`, and against a running
  engine `a_hold_on_one_volume_does_not_stop_a_grant_on_another_volume` and
  `a_report_for_one_deletion_never_clears_the_hold_of_another`. `two_short_jobs_at_once_get_different_rips` changed
  with the ruling: the second ask is now refused while the first deletion is unfinished and granted after its report.
  Commit `6370826`.
- **T35-E33 (the rip's own listing follows), under OR-2; replaces T35-E31.** In `rip_outcome`
  (`crates/tools/src/makemkv.rs`), a listing of the title folder that does not answer within the share limit (30 s)
  fails the rip as `Output` with `ShareUnreachable`, whatever the summary says (title failed, no success summary, or
  all well), and the staging share is not asked again. The message is as before: the summary's sentence, then
  `; <dir> did not answer within 30 s`. The job then waits in AwaitingShare, where it failed `Unknown` before; the
  failure goes the way a rip ended for a lost share goes (`RIP_SHARE_LOST`: `steps.rs`, then the reducer's
  `failure_outcome`). A listing that
  answers with an error is classed by the staging share as before. Everything decided before the listing (the kills,
  the index guard, a licence message, a classed message, a rejected profile) is unchanged. Why: OR-2, and T35-E28's own
  rule of no second question. If wrong: a title MakeMKV reported failed, with the listing hanging by chance, waits for
  the share and is ripped again once before it fails for its real cause. Tests, beside the code (the listing is given
  to `rip_outcome_listing` as a closure, since no test may wait 30 s):
  `a_rip_whose_listing_does_not_answer_fails_as_a_lost_share_without_asking_staging` (three summaries) and
  `a_rip_whose_listing_answers_with_an_error_is_still_classed_by_staging`. No whole job covers it: the rip's own
  listing reads the real file system, not the stand-in share. Commit `d26084b`.
- **T35-E34 (a job's count is dropped when it ends), under OR-4; closes M1.** `WaitChecks::ended` removes a job's
  entry when a persisted transition takes the job into a state that is none of the disc phase, the file phase and a
  waiting state: Filed, NeedsReview, Failed or Discarded. Its next wait is then first checked after one period, and a
  timer of it that fires later runs no check. T35-E30 is unchanged: a job that comes back to the same wait without
  ending keeps its count. Why: OR-4; these four are the states a job leaves only by the owner's command, so no loop
  can pass through them by itself. If wrong: none seen. Tests: the unit test
  `an_ended_jobs_count_of_returns_starts_again_at_its_next_wait` and, at the owner thread's level,
  `a_job_that_failed_and_waits_again_is_first_checked_after_one_period` (two share losses, a failure, `retry`, a loss
  again: the timer is due after one period, then two, and after the `retry` after one again). No whole job: a rip
  again makes a new job, and a waiting job cannot fail in the stand-ins without a new seam. The second test covers
  Failed only (a deferred minor finding).
  Commit `20b801a`.

### The whole-branch review

Three reviewers read `f2209de..395371e` by area: core, tools and platform; the engine; `lazymkvctl`, the stand-ins and
the tests. None found a Critical issue. The safety of Task 13's deletion had been checked by its own reviewer (T35-E23)
and was checked again by the engine's reviewer: only a `Filed` job's staging folder but its `replaced` folder is
deleted, after the owner thread marked and persisted the record. One fix wave settled every item below (`c3ab814`),
and one scoped re-review found each item addressed, with no Critical or Important finding in the fix. Four minor
findings of the re-review were parked (M1 to M4, under "Known limits"); M1 was closed later by T35-E34.

Core, tools and platform:

- **A1.** A share check that answered "not healthy" ended a rip even when MakeMKV moved on while the share was asked (a
  check can take up to 60 s, T35-E18), so a working rip was thrown away. Now the rip goes on when progress moved
  meanwhile. Test: `a_share_check_that_fails_after_progress_moved_meanwhile_does_not_end_the_rip`.
- **A2.** A doc line of 124 columns in `crates/tools/src/makemkv.rs`. Rewrapped.
- **A3.** `mkvmerge`'s header limit wrote sentence 12's number in another form than `ffmpeg`'s. Now both use
  `seconds_text`.
- **A4.** A test that no code is in two rows of the message table.

The engine:

- **B1.** A listing past its 30 s bound was classed by a second `reach`, so with the root answering the job ended
  `Failed` where design part 9.3 says it waits. Now it is a lost share at once (T35-E28). `ShareConnector` gained two
  default methods, `listing_limit` and `before_listing`, so that the harness gives a listing a short limit and the
  fake shares can stall one. Tests: `a_title_folder_listing_that_does_not_answer_waits_in_awaiting_share`,
  `a_library_folder_listing_that_does_not_answer_waits_in_awaiting_share` and
  `a_listing_that_keeps_not_answering_is_checked_half_as_often_each_time` (with T35-E30). The fix wave left the rip's
  own listing of the title folder (`rip_outcome` in `crates/tools/src/makemkv.rs`) as it was (T35-E31); it follows
  since T35-E33. The whole-job tests stall only the engine's listings.
- **B2.** Nothing checked that free room rose after a deletion. Now a deletion that freed no room ends the run, with
  sentence 22 (T35-E29). Tests: `a_deletion_that_frees_no_room_ends_the_run` and
  `a_deletion_that_frees_some_room_goes_on_to_the_next_rip`. A reading of the code confirmed that `room_for` never picks
  a job that already has `rip_deleted_unix`.
- **B3.** `crates/engine/src/timers.rs`'s module doc named only AwaitingNetwork's and AwaitingLookup's timers. Now it
  names the timed checks too.

`lazymkvctl`, the stand-ins and the tests:

- **C1 to C5.** Tests that read transitions or notifications right after a wait on a state, with no settle:
  `a_staging_share_that_stops_answering_during_step_10a_waits_as_awaiting_share`,
  `a_refiling_whose_answers_cannot_be_saved_at_its_grant_stays_filed`,
  `rerun::a_staged_folder_that_cannot_be_deleted_waits_with_a_write_error`, two tests of
  `crates/engine/src/owner/tests.rs`, `notifications_reach_the_sink_in_order` and
  `a_media_read_error_failure_message_says_try_the_other_drive`. Each now settles or waits on what it reads (T35-E20).
- **C6.** `the_ninth_review_request_is_refused` could be refused falsely after the eight answers, since a worker
  answers before its thread has finished. Now it sends the follow-up again while it gets the busy sentence, within a
  bounded wait.
- **C7.** No test of sentence 9's two forms. Added: `a_scan_silent_on_both_runs_fails_saying_twice` and
  `a_scan_killed_another_way_on_its_retry_fails_saying_after_one_retry`.
- **C8.** No whole-job test of a silent drive listing. Added: `a_silent_drive_listing_fails_the_job_with_sentence_10`.
- **C9.** The guard of `status_and_watch_show_struggling_over_the_test_pipe` could panic inside its `Drop` and abort
  the test binary. Now its drop cannot panic.
- **C10.** `the_remux_hangs_once` rewrote a scenario file in place after the engine started. Now it writes a temporary
  file and renames it over.
- **C11.** Comments and words: a proof comment, a restart comment that said "deletes nothing" without its condition, a
  doc line broken short, a doc line that `layer2.rs` had moved onto `CEILING`. The item's "T35-5" in `scenario.rs` was
  dropped: it is the task tag of the plan's Task 5, not a slip for T35-E5.
- **C12.** `lazymkvctl secret` with no action said only `set` was required. Now it reads `the following arguments are
  required: set or unset`, pinned by `secret_with_no_action_names_both_actions`.

## The new sentences

The plan listed sentences 1 to 21, and T35-E29 added sentence 22. Each was checked against the code at `c3ab814`, and
each is in the code as written here.

The sheet (`core`):

1. `This job's rip was deleted on <day month> to make room for another disc, so the job cannot be filed again. To
   change it, rip the disc again (rip-again).`

The terminal (`lazymkvctl`):

2. `invalid choice: '<action>' (choose from 'set', 'unset')`

The engine's refusals:

3. `job <id>'s rip was deleted on YYYY-MM-DD to make room for another job: to change the job, rip the disc again
   (rip-again)`
4. `the engine is working on 8 review requests already; ask again in a moment`
5. `<key> is 0: it must be at least 1` (a settings problem, written in `core`)

The job's message, sent with `waiting` or `failed` (and shown by `status` for a failed job only):

6. `makemkvcon printed no line for exit_wait_min and was killed: process did not exit`
7. `makemkvcon did not exit within exit_wait_min of its final message and was killed: process did not exit` (a rip)
8. `makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the rip was ended`
9. `the scan printed no line for stall_timeout_s and was killed`; the second kill of one scan adds ` twice` when both
   kills were the same, and otherwise reads `<second kill's sentence>, after one retry`
10. `makemkvcon printed no line of the drive listing for stall_timeout_s and was killed`
11. `mkvmerge printed no progress line for stall_timeout_s and was killed`
12. `<program> did not finish within <n> s and was killed`
13. `<root> does not answer (<why>)`, added after `; ` to the sentence of a step that failed while that root was down
14. The four sentences of Decide, Remux and File about a library share that does not answer keep their words up to the
    last comma. Their tails become: `and the job decides again once the share answers` (both of Decide's),
    `and it runs once the share answers` (Remux), `and the job files it once the share answers` (File).
15. `<root> needs <n> GB more room (<needed> GB needed, <free> GB free)`
16. `<tool> is version <version>, below the minimum <minimum>` (the self-test's words)
17. `<root> did not answer within <n> s`

`job.log` and `engine.log`:

18. `cleanup: <id>: its rip is deleted early to make room for job <other>` (`engine.log` and both jobs' `job.log`)
19. `cleanup: <id>: its rip could not be deleted early: <error>` (the same three places)
20. `<key>: the drive is struggling: no progress for stall_timeout_s`
21. `<key>: the drive is struggling: more than <rate> read errors in a minute`
22. `cleanup: <root> shows no more room after the rip of <id> was deleted; no other rip is deleted for job <other>`
    (`engine.log` and the asking job's `job.log`; T35-E29)

Where each is written: `engine.log` gets sentence 18 when the owner thread marks the record, before the asking thread
deletes the folder, so a deletion that then fails leaves sentence 18 and sentence 19 both in `engine.log`. Sentence 17
for a listing names the folder: `<folder> did not answer within 30 s`. At CheckSpace it follows `<root> is unreachable:
`.

## The decided items

Where each part of the design is built, with the plan's row for each and the test that pins it.

| The design (part 13, item 5, and what earlier pull requests left) | Task | The test that pins it |
|---|---|---|
| The message-code table (9.1, 12) | 3 | `every_row_of_the_message_table_is_a_licence_code_today` |
| A rip that stops making progress (9.2) | 7, 9 | `a_stalled_rip_with_the_share_lost_waits_in_awaiting_share` |
| A rip that goes silent (9.2, Z14) | 7, 9 | `a_silent_rip_is_killed_and_fails_as_media_read_error_with_no_eject` |
| Read errors (9.2) | 7, 9 | `read_errors_with_a_failed_title_fail_the_job_as_media_read_error` |
| A silent scan (9.2) | 7, 9 | `a_silent_scan_is_retried_once_and_the_job_goes_on` |
| `mkvmerge` without progress (9.2) | 8, 10 | `a_remux_without_a_progress_line_is_killed_after_the_stall_limit` |
| `ffmpeg`'s ceiling (17) | 8 | `a_pass_past_its_ceiling_is_killed_and_says_so` |
| "Drive struggling" (9.2, 11, Z15) | 4, 9 | `a_stalled_rip_with_the_share_healthy_shows_struggling_and_is_filed` |
| Share loss in any step (9.3) | 10 | `a_library_share_lost_during_decide_waits_in_awaiting_share_and_writes_nothing` |
| The share call bound (9.3, Z16) | 6 | `a_call_that_never_returns_is_unreachable_after_the_limit` |
| Waits that end by themselves (9.4) | 11 | `a_job_waiting_for_the_share_returns_by_itself_when_the_share_is_back` |
| The tool-minimum hold (9.4) | 12 | `a_job_is_held_for_a_tool_below_its_minimum` |
| Deletion when space is short (9.5) | 4, 13 | `a_rip_short_of_room_deletes_the_oldest_filed_rip_and_goes_on` |
| An early deletion's day (`fix-after.md`) | 4, 13 | `the_sheet_of_a_job_whose_rip_went_early_names_the_day` |
| `secret unset` (11) | 14 | `secret_unset_removes_a_stored_secret_and_the_snapshot_shows_it_unset` |
| The stand-ins' new faults (14.1) | 5 | `a_response_pauses_after_the_lines_it_names` |
| "Not found" on a lost share (`review.md`) | 10 | `a_rip_folder_that_reads_as_missing_on_a_lost_share_is_unanswered` |
| The review workers' bound, a discarded job done (`review.md`) | 15 | `the_ninth_review_request_is_refused` |
| The review command's leftovers | 1, 2 | `a_mapped_tv_plans_head_line_says_its_point_cannot_be_answered_yet` |
| The ending: no command given (13 item 5) | 16 | `a_share_dropped_mid_rip_and_back_files_with_no_command` |

The design's ending of pull request 5 (part 13 item 5) is met on stand-ins, with no command given after the disc goes
in: a stall with the share lost and back (`a_share_dropped_mid_rip_and_back_files_with_no_command`), a short volume
(`a_job_short_of_room_files_after_an_older_rip_is_deleted_with_no_command` and
`a_job_short_of_room_with_nothing_to_delete_returns_by_itself_when_room_appears`), a stalled remux
(`a_stalled_remux_files_once_the_library_share_is_back_with_no_command`) and read errors
(`a_disc_with_read_errors_ends_failed_and_says_to_try_the_other_drive`), all in
`crates/fake-tools/tests/engine_failures.rs`. A share that refuses every write:
`a_share_that_refuses_every_write_does_not_rip_every_minute`. The mark over the test pipe:
`status_and_watch_show_struggling_over_the_test_pipe` (`crates/fake-tools/tests/ctl_engine.rs`).

## For the owner to check

1. **None of T35-E0 to T35-E24, T35-E26 and T35-E27 has been ruled on.** The ones worth your eye change behaviour:
   T35-E8 (a silent drive listing in a job, and a self-test listing, ends as "silent"), T35-E11 (a version run per
   waiting job each hour, and which tools each state needs), T35-E16, T35-E18, T35-E19, T35-E21, T35-E22, T35-E24 and
   T35-E27.
2. **The four open questions are answered** (OR-1 to OR-4, 2026-12-08), and built as T35-E32 to T35-E34. What the
   builder chose beyond your words, for you to check:
   - T35-E32: "has not finished" is read as: the asking thread has not read the room after its deletion, no cleanup
     pass has found the rip gone, and the job is still `Filed` and marked. A held volume writes no log line. Four
     narrow cases are left in which one more filed job can be marked for no room (all under "Known limits"): a
     restart, which forgets the holds; a cleanup pass that ends a hold before the asker has read the room; a failed
     deletion that a later pass finishes; and an ask whose reading was taken before another asker's deletion. The
     second and third could be closed, at the price of a hold that only a restart ends when an asking thread dies.
     You answered "Leave them" (OR-5), so the four stay as they are.
   - T35-E33: a title MakeMKV reported failed, whose listing then does not answer, waits for the share and is ripped
     once more before it fails for its real cause.
   - T35-E34: "a job ends" is read as Filed, NeedsReview, Failed or Discarded.
3. **`status` does not show a waiting job's message.** T35-R26 and the plan's list of sentences say `status` shows the
   missing room. It does not: a summary carries `message` only for a failed job (phase 2's T7-c). The `waiting`
   notification and the record do. Changing it would widen T7-c. Closed on 2026-12-29 (phase 5a): the new key
   `sentence` holds the text of the notification, the missing room included, and `message` stays as T7-c has it. The
   amount is the one from when the job began to wait.
4. **Sentences chosen by the builders, not by the owner:**
   - `One point is open and cannot be answered yet.`, `<n> points are open and cannot be answered yet.` and
     `<...> <n> more cannot be answered yet.` on the sheet's head line (T35-R2);
   - `the following arguments are required: set or unset` and `usage: lazymkvctl secret set NAME | secret unset NAME`
     (C12, Task 14);
   - `<name> could not be removed: <error>` for a store that cannot remove a secret (Task 14);
   - `<root> could not be asked: <error>` when no thread can be started for a share call (Task 6);
   - `a check panicked: <text>` in `engine.log` for a timed check whose thread panicked (Task 11);
   - `<id>: state.json could not be written for the early deletion: <error>` in `engine.log` (Task 13);
   - `the job was granted before` and `the name is not shaped like a job ID of another job` as the error of sentence 19
     (Task 13);
   - sentence 22 (T35-E29), which the owner accepted on 2026-12-08 (OR-3).
5. **The plan's 21 sentences**, which the owner approved with it, are each in the code as the plan words them.
6. **The design is amended.** Parts 7, 9.2, 9.3, 9.4, 9.5, 11 and 17 and the call Z16 gain a dated paragraph each where
   a ruling or an answer changed what they say; the phase 2 design gains `secret unset NAME` in its command table and
   `<tool>-version.txt` in its list of a job folder's files; the notes of pull requests 2, 3 and 4 and
   `docs/phase2/engine.md` gain one dated line each that points here. Where `engine.md` quotes a sentence or a test
   name that changed (V3, V7, R28, the tool-minimum test), a dated paragraph says what it is now, and its `cmdkey`
   step names `lazymkvctl secret unset NAME`. After your rulings of 2026-12-08, parts 9.3, 9.4 and 9.5 and the call
   Z16 say what you ruled and what was built for it.

## Known limits

- **No machine of the build compiled the Windows-only code.** `crates/engine/src/native.rs`, which wraps the share
  connector in `Bounded`, and `crates/platform/src/win/creds.rs`, whose `remove` is now built always, were read as a
  compiler would by their reviewers. CI's Windows job was their first compile: it compiled both in its first run, and
  `engine_native.rs` passed there.
- **A restart forgets the holds on early deletions** (T35-E32). After a restart, the first short check on a volume
  whose last early deletion failed or freed nothing is granted one more filed job's rip.
- **A share that always refuses a deletion holds its volume until a restart** (OR-1's cost). The waiting job waits for
  space. Sentence 19, written when the asker's deletion fails and again at each cleanup pass that tries it, is the
  only sign of the hold. A held volume refuses without a log line, and `status` shows no hold.
- **A cleanup pass can end a hold before the asker has read the room** (T35-E32). With two jobs short on one volume at
  once, a pass that finds the first job's granted rip gone before its asker reported, on a share where that deletion
  freed nothing, lets the second job's check after the pass be granted one more rip. The floor stands from then on.
- **A failed early deletion that a later pass finishes ends the hold with no floor** (T35-E32). When that deletion
  freed nothing, one more rip is granted before the floor stands.
- **An ask whose reading was taken before another asker's deletion can pass a floor set after it** (T35-E32).
- **A hold left by a failed deletion stands through every pass that skips the job**, until one reaches it, and a
  second job short on the same volume waits one check longer while the first job's deletion runs (T35-E32).
- **No test on Windows covers a cleanup pass that names nothing for a deletion that failed**: the test is Unix only,
  since no way to force the failure on every system was found (T35-E32).
- **`JobSummary.struggling` has no serde default**, so an older summary without the field does not parse. No client
  deserialises a summary today.
- **A room request waits at most 30 s** for the owner thread to claim it, and the step then goes on as if nothing could
  be granted. Once the owner has claimed it, the step waits for the answer.
- **Only the first `.mks` extraction of `movie-direct-two-subs-extract-hang` hangs**; a second extraction or a retry
  gets the remux response.
- **The 2 s floor for test limits** (T35-E5) is a convention the code does not enforce.
- **Not proven at whole-job level:** a healthy extraction that stalls; an `ffmpeg` ceiling kill (a driver test only);
  File's return from AwaitingShare without `retry`; the early deletion keeping `replaced` (a restart cleanup test
  only).
- **A cancel during a rip's stall check can be up to 60 s late** (T35-E18).
- **A listing thread that cannot start reads as a lost share** (M2, parked). This needs resource exhaustion; such a
  job waits and returns where it failed before.
- **Listing threads that time out are not capped per root** (M3, parked). Each return of a job whose listing hangs
  leaves one parked thread, at most 24 a day at the cap, until the system gives the call up. `Bounded` caps `reach` and
  `free_bytes` at one call per root and kind; `within` merges nothing.
- **The new whole-job tests' 300 ms share limit is not scaled for slow CI runners** (M4, parked). It now also bounds
  every listing of those jobs. A flake on a very slow runner is possible; the fix is one multiplication.
- **A grant whose rip folder was already gone still marks the job** and writes sentence 18, and with T35-E29 that run
  then ends. With T35-E32 nothing more is granted on the volume until it shows more room than it did then.
- **A marked rip is read at every pass.** A filed job marked `rip_deleted_unix` is reached and read at every cleanup
  pass until its retention ends, and counts in the pass's "skipped" line while staging does not answer.
- **A job whose need is larger than all filed rips can free** takes them one by one and still waits ("until the check
  passes or none is left"). Each deletion that raises the free room goes on to the next rip (T35-E29).
- **A staging share that drops between the short check and the deletion** can read as "not found" on Windows, so
  sentence 18 is logged for a rip that is still there until the next pass deletes it. No data is harmed.
- **The deletion itself has no time limit** on a stalled share, as the cleanup pass's deletion has none.
- **An early deletion sets `updated_unix`**, which lengthens how long the job's `replaced` folder is kept: the safe
  direction, and not written in the design.
- **Decide goes on without the staged subtitle text** if the staging share drops during that read: Decide asks
  staging before it reads the text, but a drop during the read gives a skipped subtitles section, silently. This is
  older behaviour; a second `reach` of staging after the read would close it.
- **Off Windows, a half-done hard link** left while the share was down, on a path with a `replace` answer, has the
  job's own linked file moved aside on the next run: the film is filed and a redundant copy is left under `replaced`.
  `retry` could reach this before this pull request too.
- **The struggling line can be written twice for one mark.** A re-rip after an index mismatch can write sentence 20 or
  21 a second time while the mark is still set: the line is once per kind and rip run, where T35-R12 says one line
  when the mark is set. Clearing the mark sends one `job_update` with the old state just before the transition's own.
- **A row of another class in the message table** would change one order: a licence message that comes after a
  message of that class would no longer give the licence's own event (T35-R4 checks the classed message first).
  Every row is a licence code today.
- **Counts of returns that err by one.** A refused queued return followed by a move to another waiting state lets a
  later `retry` count as a timed return (high by one); a return fed with no disc in the drive is never counted (low by
  one); a return from AwaitingMakeMkv is not counted (its period is the cap already). A check queued by an earlier
  wait's timer still runs once after the job entered a new wait. A flip-flop between two waits is never counted. A job
  that ends has no count any more (T35-E34).
- **`free_copy`'s library probe in Decide's title document is not bounded** by the 30 s limit.
- **Two steps that miss the tool memory at once** both run the version; a re-check records its version run without
  removing an old `.exit.json` and without the `run` and `ended` lines of `job.log`.
- **A panic in the watch callbacks** (`watch.staging` or `watch.struggling`) would leave the run without a watcher.
- **When a share call's inner thread panics**, its callers wait the whole limit.

Three things found on the way that are not this pull request's, for the owner:

- `engine_tuning`'s `a_refresh_that_cannot_reach_tuning_root_writes_job_log_and_runs_at_the_next_trigger`, on main, is
  load-sensitive: a refresh queued while `tuning_root` does not answer can fail after the test reads its count.
- `Settings::validate` refuses a tuning root inside the staging root, but not a staging root inside the tuning root.
- A record whose `id` names another job is loaded under that ID with no check against its folder's name.

The deferred minor findings of the task reviews that the final reviewers judged may stay:

- **Tests that could pin more.** Two "lost" tests depend on the exact count of `reach` calls of their healthy twin;
  the stalled-remux test checks `return_to` and not the return itself; the read-errors whole job mostly repeats an
  earlier one; no positive control in the remux path of the never-deleted-for-room test; no test of a link directly
  inside a job's folder under another name than `replaced`, nor at engine level that the other job's record is
  untouched after a failed deletion; the first half of the handshake unit test does not reliably reach its
  abandon-then-wait branch; `a_tool_whose_version_cannot_be_read_holds_no_job` passed before the change; no unit test
  of `doubled_minutes` at the cap; `a_timed_check_answers_no_client` catches only a reply with a wrong client ID;
  `review_cmd/one_line.rs`'s one-line identity case has no test; the self-test's `NoLine` arm has no test of its own;
  `engine_ipc.rs`'s `a_scan_past_its_limit_is_killed...` can now end by `NoLine` and asserts no message; the Unix-only
  unreadable-partial test fails under a root user; some older tests wait the harness's real 10 s limits; the
  held-again test leans on `rivals_doc()`'s shape without a comment.
- **Edges judged harmless.** The stop flag is not read again after a won claim, so a grant can follow it by a moment
  (mark and deletion stay consistent); `delete_staging_but_replaced` logs only the first failing entry and still writes
  its "kept" line after an unreadable folder; on non-Windows `write_atomic` does not sync the folder; the 20 ms race
  between a tool's natural end and a verdict in `run_watched`; `rip_outcome`'s 30 s listing limit is a constant no
  driver test can meet short; a panic before `open_the_library` in a test leaves a temporary folder read-only; the
  stand-in's calls file is read and rewritten with no lock (older code).
- **Code shape.** `owner.rs` is about 4,700 lines; `LICENCE_CODES` is written twice (a test pins the two equal);
  `step10a.rs` spots a ceiling kill by comparing text; `steps.rs` reads a title a second time with `.ok()`;
  `run_watched` leaves copying `ctx.cancel` to each verdict; `RunGuard` repeats an older pattern; the self-test's
  "disc phase or Extracting" test is written twice; `use` lines not in rustfmt's order (CI does not run rustfmt); a
  few short-broken doc lines in `cleanup.rs`, `space.rs`, `selftest.rs` and Remux's comment; `open_words`' doc comment
  may still name only the titles point.

## What pull requests 6 and 7 take from this one

Pull request 6 (whole-disc copy):

- Whole-disc copy, and with it the watchdogs of a copy (its copy run takes `RipWatch` as the rip does), the resume rows
  for Copying and Extracting, and the stand-ins' `backup`, `info file:` and `mkv file:` runs with `5070`, `5069` and
  `5079`.
- From pull request 4, still open: the five stand-in tests that set `direct_candidates_max` to 0 for copy mode's
  failure are to be brought to the copy mode it builds.

2026-12-09: phase 3's pull request 6 built these (whole-disc copy with the copy's watchdogs, the resume rows for
Copying and Extracting, the stand-ins' three runs, and the five tests moved to copy mode as built, T36-R26); its notes
are `docs/phase3/whole-disc-copy.md`.

Pull request 7 (acceptance):

- The network cable pulled on the mini PC during an acceptance rip, and what `makemkvcon` prints then (design part
  14.2, item 4). It is the first real share drop, so it also shows on a real disc what this pull request proves on
  stand-ins only (a job's return with no command).
- Read errors, stalls, a hung `makemkvcon` and deletion when space is short are accepted on stand-ins, and the first
  real one is recorded when it happens (design part 14.2).

2026-12-14: pull request 7 pulled the cable during `ctrm-01`'s rip: MakeMKV's write failed 31 s after the pull
(`MSG:2018` "The network path was not found"), it failed the title itself (`MSG:5003`, `MSG:5004`, `MSG:5037`) and
exited with code 0 36 s after the pull, and the job waited in AwaitingShare, returned by itself 4 s after the cable was
back with no command, ripped the title again and filed. No read error, stall, hung `makemkvcon` or deletion for space
happened for real, so they stay accepted on stand-ins; its notes are `docs/phase3/acceptance.md`.

Not built, and tied to no pull request: cancelling lazymkv's own share connections and listing stored share names
(Z23); rows of the message table for `DriveIncapable`, `NeedsNetwork` and `NeedsMakeMkvUpdate`, each waiting for its
first recording (Z13); a time bound on every file call on a share (T35-R17). From pull request 4's known limits, still
tied to no pull request: the client does not ask again after the engine refuses a title answer; the test helper
`filed_after_the_no_audio_hold` can read too early; `crates/fake-tools/tests/ocr_driver.rs` has no time limit of its
own. From this one: an audit of the whole-job tests that read transitions without settling, or a `transitions()` that
settles by itself (T35-E20 hardened only those met).

## Tests

The whole run on the Mac (T33-E5 and T32-E2 of the earlier pull requests):

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. The `--skip` filters out the layer-2 tests that need the
real `mkvmerge`, which the Mac does not have; this pull request adds no layer-2 test, so CI's layer-2 count of six is
unchanged. The Mac ran Rust 1.100.1 from Task 0 on.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `f2209de` (main `6995b8c` and two documents; Task 0) | 3988 | 0 | 5 |
| Task 1 | 3987 | 1 | 5 |
| Task 2 | 3991 | 0 | 5 |
| Task 3 | 3997 | 0 | 5 |
| Task 4 | 4004 | 0 | 5 |
| Task 5 | 4007 | 0 | 5 |
| Task 6 | 4017 | 1 | 5 |
| Task 7 | 4032 | 0 | 5 |
| Task 8, after its fix round | 4040 | 1 | 5 |
| Task 9 | 4051 | 0 | 5 |
| Task 10, after its first fix round | 4063 | 1 | 5 |
| Task 11, after its fix round | 4077 | 1 | 5 |
| Task 12, after its first fix round | 4086 | 0 | 5 |
| Task 13, after its fix round | 4115 | 0 | 5 |
| Task 14 | 4125 | 0 | 5 |
| Task 15 | 4130 | 0 | 5 |
| Task 16 | 4137 | 1 | 5 |
| The fix wave, the head `c3ab814` | 4152 | 0 | 5 |

The Mac at `c3ab814`: 4152 passed, 0 failed, 5 ignored, with no warning. The base had 3988.

Each failure above was a timing failure of a test, not of the code it tests:

- Task 1: `a_restart_after_the_replace_takes_the_rename_as_done`, which passed alone; it failed again after Task 11's
  fix round and was given a settle (T35-E20).
- Task 6: main's `engine_tuning` test named under "Known limits", which passed three times alone and twice with its
  file. No changed code is on its path.
- Task 8's fix round: `a_staging_share_that_stops_answering_during_the_extraction_waits_as_awaiting_share`, a test on
  main that read transitions without settling; it passed alone three times and was given a settle in Task 10
  (T35-E20).
- Task 10's first fix round: `a_remembered_file_for_another_stream_list_holds_the_job`, the same race; given a settle,
  its file then passed 117 of 117.
- Task 11's fix round: `a_restart_after_the_replace_takes_the_rename_as_done`, the same race; given a settle.
- Task 16: `owner::tests::a_rip_result_that_cannot_be_persisted_fails_the_job_and_gives_the_token_back`, the same race
  (on the base too); the engine's unit tests then passed 369 of 369, and the fix wave's C4 made it wait on the
  transition itself.

Task 11's first whole run also had one failure that was a count, not a race: an `engine_ipc` test counted pending
timers `[1]` and now saw `[60, 1]`, the hourly check of a job waiting for MakeMKV; its count was changed, as the plan's
step said. Task 12's first whole run had one failure of the same kind: `whole_job`'s list of a job folder's files now
holds the three version runs. Some fix rounds that changed tests only were checked by their test files, not by a whole
run. The fix wave ran every added or changed test five times in a row.

`Cargo.lock` did not change: no new crate.

New files:

- `crates/fake-tools/tests/engine_failures.rs`: 62 whole jobs that stall, lose a share, run out of room, hit read
  errors and wait for a tool.
- `crates/platform/src/bounded.rs`: the 30 s bound, with 9 unit tests.
- `crates/engine/src/room.rs`: room made from filed jobs' rips, with 12 unit tests.
- `crates/ctl/src/review_cmd/`: the seven files of Task 1.
- The scenario folders `movie-direct-rip-stall`, `movie-direct-read-errors`, `movie-direct-write-error`,
  `movie-direct-two-subs-extract-hang`, `movie-direct-partial-ident-error`, `movie-direct-old-ffprobe` and
  `movie-direct-old-ffmpeg` under `corpus/scenarios/`. Every value in them is made up. Since 2026-12-30
  `movie-direct-old-ffprobe` is gone, and `mkvmerge_ffprobe_driver.rs`, named below, is `ffprobe_driver.rs`.

New tests were also added to `engine_ipc.rs`, `engine_restart.rs`, `engine_review.rs`, `ctl_engine.rs`,
`makemkv_driver.rs`, `mkvmerge_ffprobe_driver.rs`, `ffmpeg_driver.rs` and `replay.rs` under `crates/fake-tools/tests/`,
and to the unit tests of the crates touched. `engine_file_phase.rs` has 117 tests at main `6995b8c` and at `c3ab814`;
one of them was renamed, to `a_library_share_lost_during_decide_waits_in_awaiting_share_and_writes_nothing`.

The first CI run on `c3ab814` failed on windows-latest in one older test,
`a_restart_in_the_second_titles_remux_files_both_editions`, with Windows error 32: the test helper `rivals_mkvmerge`
rewrote a file that a hanging stand-in could still have open for its copy. The helper and the test are pull request 4's.
Commit `2344c2d` makes the helper leave a file alone when it already holds its bytes.

The second run, on `2344c2d`, failed on two systems, each in tests of this pull request and not in the code they test:

- ubuntu-24.04: `a_filed_job_with_a_pending_tuning_copy_is_never_deleted_for_room` and
  `a_filed_job_on_another_volume_is_never_deleted_for_room` timed out. Each started the next job and restarted the
  engine at once. Under load the old engine got as far as the fingerprint, the job's TMDb lookup was lost at the
  restart (pull request 4's known behaviour), and the job was held where the test waited for it to be filed or to wait
  for space. The Mac showed the same within about 30 rounds under load. Commit `84867b9` restarts first and starts the
  job in the new engine, in these two tests and in a third of the same shape; the three then passed 60 rounds under
  load.
- windows-latest: three tests of `makemkv_driver.rs`, a file the first run never reached, asserted that a killed rip has
  no exit code. That holds on Unix only: Windows gives a killed process exit code 1. Commit `3713b57` makes them assert
  an exit code other than 0, as the older `an_index_mismatch_kills_the_rip` does. No code outside the tests reads a
  missing exit code as a kill.

CI stops a system at its first failing test file and runs the stand-in tests first, so on Windows no unit test of the
other crates had run on this branch after two runs. The added and changed tests that Windows had not reached were then
read for what holds on Unix only. One thing was found, in two unit tests (`cleanup.rs`'s
`the_rip_deletion_follows_no_link_and_needs_a_folder` and `room.rs`'s
`a_rip_that_cannot_be_deleted_is_logged_and_no_other_is_asked`): each built the text it expects from a path joined with
a forward slash, while the code joins the root and the job ID, and the two differ by one separator on Windows. Commit
`c49e348` joins the path as the code does.

The four commits change tests only, so the test counts are those of `c3ab814`. The Mac at `c49e348`: 4152 passed,
0 failed, 5 ignored, with no warning.

CI on `c49e348` (run 48101787758): ubuntu-24.04 4194 passed, 0 failed, 5 ignored; windows-latest 4272 passed, 0 failed,
13 ignored; the layer-2 smoke job on Windows passed with six tests. The macos-latest job was cancelled after 15 minutes
because no runner took it ("The job was not acquired by Runner of type hosted even after multiple attempts"), which is
not a test failure. Its last result then was that of the first run, on `c3ab814`: 4155 passed, 0 failed, 5 ignored.

After the owner's rulings of 2026-12-08, three commits change code again (T35-E32 to T35-E34). The whole run on the
Mac, each time with no warning:

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| T35-E33 and T35-E34, `20b801a` | 4156 | 0 | 5 |
| T35-E32, `6370826` | 4169 | 0 | 5 |

Each new or changed whole job of T35-E32 ran ten times in a row and 30 rounds under load at its first fix round; the
last round changed no whole job. `engine_failures.rs` now holds 66 whole jobs and `room.rs` 17 unit tests.

One whole run of T35-E32's last fix round was started without `LAZYMKV_OCRS_MODELS`. The build step of
`lazymkv-ocr-models` then downloaded its two pinned model files (about 12 MB, checked against their pinned hashes) into
the build folder. The run was stopped and started again with the variable set, which gave the counts above. The
owner's yes for a download on the Mac (answer 2) did not cover this one; nothing was installed.

CI on `20b801a` (run 48110981631): macos-latest 4159 passed, 0 failed, 5 ignored; ubuntu-24.04 4198 passed, 0 failed,
5 ignored; windows-latest 4276 passed, 0 failed, 13 ignored; the layer-2 smoke job on Windows and every other check
passed. CI on the later commits is shown on the pull request.

## A tool that cannot be ended (2026-12-31)

A later fix, on a branch of its own. The rulings below (T35-R31 to T35-R36) were made while it was built. The
owner accepted them all, and the three new sentences, on 2026-12-31 ("Accept all").

### What went wrong

In a test the network share stopped answering in the middle of a rip. After five minutes without progress the engine
killed `makemkvcon64.exe`, as T35-R6 says. The kill succeeded, but Windows could not finish it: one thread of the
process was stuck in a write to the dead share, and Windows ends a process only after its last thread. More than an hour
later the job still stood in `Ripping` at 1 %. No message, no notification and no line in `job.log` said why.

The recorder (`run_kept`) had no limit on what follows a kill:

- Such a process keeps its output pipes open, so the read of its standard output never ended. The recorder hung there.
- The wait for the process came after that read and had no limit either. Nor had the join of the thread that reads
  standard error, nor `reap`, the way out after an error or a panic.

So the reason for the kill was known (`Kill::ShareLost`), and the step never got to say it. The unlimited wait dates
from phase 2, pull request 2. The test that shows it, a stand-in whose kill succeeds and whose `wait` and pipes do not
end (`Stuck` in `testkit.rs`), failed with "the run did not return" before the fix. That the stall check was what killed
the rip in the real case is inferred from the times: a kill wrote no line of its own then.

A second hang of the same kind showed after the restart of the PC. The job went on by itself, and RipTitle began to
empty the title's folder, where the first try had left a half-written file. The network storage answered everything
else, but not the calls for that one file: even another computer could not read it. The deletion never returned, and the
job stood in `Ripping` again without a word. The held file may also be what stopped the first rip; that is inferred.

### What happens now

1. The rip is killed as before. 90 seconds later the engine stops waiting for the process.
2. The job goes where the kill's reason leads: for a lost share, to `AwaitingShare`. Its message ends in
   `; makemkvcon could not be ended and still runs`, and `job.log` has
   `ended <name>: exit none after <n> ms; it could not be ended and still runs`.
3. The user reads that MakeMKV hangs and that the ripping PC has to be restarted.
4. The share comes back while the old `makemkvcon` is still there: the job waits in `AwaitingTool` for its end. The
   engine looks every minute.
5. The old process ends, or the PC was restarted: the job goes on by itself and rips the title again.

### The rulings

- **T35-R31 (a limit on what follows a kill).** After the first kill a run waits at most `Limits::kill_wait`, 90
  seconds, for the tool's pipes and its end. Then it returns with `left_running` true and no exit code, and the threads
  that still wait are left behind; each ends with the tool. `.exit.json` gets `"left_running":true` in this case only. A
  run that nobody kills has no such limit. The failure keeps the class that the kill's reason gives. Why 90 seconds:
  Windows gives up on an SMB request after about 60 seconds, so a process that ends by itself then raises no false
  alarm. If wrong: a job tells of its failure up to 90 seconds later than it could, or a slow end is called a hang and
  the job waits a minute longer.
- **T35-R32 (another `makemkvcon` runs: the job waits).** The engine starts no MakeMKV while another one runs (S55), and
  the job failed for good then. Now a running `makemkvcon` makes the job wait in `AwaitingTool`, the state for a program
  that cannot be used yet. No state is new. MakeMKV's open window still fails the job, as it can stay open for days. A
  drive listing or a scan that was killed and still runs makes the job wait too. A rip or a copy killed for read errors
  keeps its class (PU5-R1, T36-R15): counted as such, it ends one day, where a wait could begin again and again on a
  bad disc. A rip, an extraction and a copy ask before they empty their folder, since the old process holds a file in
  it. The self-test's check no longer sends such a job on while the other MakeMKV is there: the job would go to and
  fro. This wait is checked every minute, like the share's, and not every hour; the doubling of T35-R19 holds. If wrong:
  a job waits quietly while somebody uses MakeMKV's command line by hand for hours, where it failed at once before.
- **T35-R33 (the words).** Three sentences are new, and stand below. The desktop app says "Waiting for MakeMKV" for this
  wait and not "Waiting for a missing program". A job that has its turn next, behind another job's rip, no longer shows
  a sentence that asks for a restart, of the PC or of the storage: it would end that rip. The line on the expected time
  says "a program that is missing or still busy." If wrong: only words change.
- **T35-R34 (a restart).** Nothing is added for it: both waiting states are in `state.json`, and a restart starts their
  timed checks again. After a restart of the engine alone the old process is still listed, and the job waits on. After
  a restart of the PC it is gone, and the title is ripped again from its start. If wrong: nothing is lost, the job
  waits and `retry` starts it.
- **T35-R35 (which tools have the limit).** Every tool that runs through the recorder: `makemkvcon` (listing, scan, rip,
  copy, extraction), `ffmpeg`, `ffprobe`, the subtitle reader and the self-test's calls. Three places have a wait of
  their own and stay as they are: the capture program (a developer's tool), a command that `lazymkvctl` runs through
  the engine (`relay.rs`), and the menu runtime (`menu_run/launch.rs`). None of them takes part in ripping or
  filing a disc. If wrong: one of them can hang as the rip did.
- **T35-R36 (a staging folder that the share does not let go of).** A deletion of a folder on staging runs on a thread
  of its own (`emptying.rs`). When nothing in the folder was deleted for the share limit of T35-R16, 30 seconds, the
  step gives up and the job waits in `AwaitingShare`, like after a listing that does not answer (T35-E28). A folder of
  many files may take longer in all, since each deleted file starts the 30 seconds again. If the share answers `reach`,
  the message ends in `; the share answers, but holds a file in that folder`, and the user reads that and not that the
  share is gone. The deletion that was given up goes on and can end much later. So there is one deletion per folder at a
  time: the next step that wants the folder empty waits for the old one, 30 seconds at most, and writes nothing before
  it ended. The rule holds for an extra too: the job waits, and no extra is left out for lack of room or as not written,
  since the held file may be what takes the room. If wrong: a job waits one check longer than it must, or the user is
  told to restart a storage that is only slow.

### The new sentences

For the user:

- `I cannot reach the network share, and MakeMKV hangs because of it and does not end. Check that the storage is on,
  then restart the ripping PC. I go on by myself after that.`
- `MakeMKV is still running from before, so I cannot start it again. If it does not end within a few minutes, restart
  the ripping PC. I go on by myself after that.`
- `The network storage holds on to an old file of this disc, so I cannot delete it. I try again by myself. If that does
  not help within a few minutes, delete the folder that the details name in the storage's own web page, or restart the
  storage.` The owner chose the end of this sentence on 2026-12-31. What did help that day: the file was deleted in the
  storage's own web page. The hung deletion on the ripping PC then returned, and MakeMKV started by itself 14 seconds
  later, without a restart of anything. That the deletion of the whole folder there helps too, and a restart of the
  storage, are assumptions. The folder holds nothing but the copy that was cut off.

They are on the owner's page too (`docs/phase5/app-status-words.md`).

### Known limits

- **No test has a process that Windows really cannot end.** The stand-in only acts like one. The proof on a real PC, a
  share that hangs in the middle of a rip, is still to be made.
- **A stuck `ffmpeg` is not looked for.** Its job waits for the share and starts again when the share is back. If the
  old `ffmpeg` still holds the partial file then, the new run fails and the job fails with it. The rip is kept, and
  `retry` after a restart of the PC files it.
- **Other calls for a held file have no limit.** The engine also deletes, renames and looks at single files on the
  shares: the partial file in the library, the cleanup's deletion of a whole job folder, and the like. A share that
  holds such a file stops that step, or the cleanup, without a word.
- **A disc on which every scan hangs is scanned again and again** when Windows needs more than 90 seconds to end each of
  them: the job waits, goes on when the old process is gone, and meets the same hang. The doubling of T35-R19 keeps
  that to one try an hour in the end, and the message names the scan.
- **With two drives a job can say twice that MakeMKV still runs.** A check that finds another job at work does not look
  at the list of processes, so the job can get its turn while the old process is still there, and waits again.
- **The self-test calls the old process another program.** Its row reads "Another program is using MakeMKV. Wait until
  it is done, then choose Check again."
- **After a restart of the engine nobody can tell** a `makemkvcon` that hangs from one that somebody started by hand.
  The second sentence fits both.
