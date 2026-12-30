# Phase 5a, PU-10: stopping and coming back

These are the notes of the installer's second pull request (krcm0209/lazymkv#146), built on the branch
`claude/installer-pr2-watcher`. The plan is
`docs/superpowers/plans/2026-12-29-installer-pr2-stopping-and-coming-back.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 5.5 and 6.2.
The notes of the first pull request are `docs/phase5/small-protections.md`. The rest of PU-10 comes with the
installer's other pull requests.

"The data folder" is `C:\ProgramData\lazymkv`, or the folder that `--data` names.

## What was built

| Part | Where | What it does |
|---|---|---|
| The watcher | `crates/engine/src/watcher.rs`; `run_watched` in `native.rs` | Starts an engine that ended by itself again |
| A part that fails | `spawn_part` in `crates/engine/src/owner.rs`; `log_failed_parts` in `store.rs` | A failed thread of the drives or of the clients ends the engine |
| The message | `send_and_keep` in `owner.rs`; `words.rs` | `engine_restarted`, to the webhooks at once and to the app when it is there |
| The stop that waits | `wait` of `shutdown`, in `crates/core/src/ipc.rs` and `owner.rs` | The running steps end, no other starts, then the engine stops |
| The kept answers | `kept-answers.json`, in `store.rs` and `owner.rs` | An answer that waits for its turn is still there after the next start |
| The command | `crates/ctl/src/engine_cmds.rs` | `lazymkvctl stop --wait` |
| The crash window | `hide_crash_window` in `crates/platform/src/win/mod.rs` | A crashed engine is not held open by a window of Windows |

## The watcher

With `--no-window`, `lazymkv-engine.exe` starts itself once more as the real engine, waits for its end and starts it
again after a crash. It takes no mutex and no pipe, starts no thread and makes no Job Object. An engine that is started
without `--no-window` has no watcher.

| The engine ends with | What it means | The watcher |
|---|---|---|
| 0 | stopped, also any other clean end | ends with 0 |
| 1 | a refused start, or a stop that was asked for and did not end cleanly | ends with 1 |
| 2 | wrong arguments | ends with 2 |
| 3 | it ended by itself: a part of it failed, and nobody had asked for a stop | starts it again |
| any other code, or none | a crash, such as a panic, or a program that was ended from outside | starts it again |

Task Manager ends a program with 1, so an engine that a person ends there stays down.

- A new start comes after a pause of 2 seconds. There are at most 3 new starts in 10 minutes and 5 in 24 hours, in
  windows that move.
- When the watcher gives up, it leaves "lazymkv stopped by itself several times, so it was not started again." in
  `start-refused.json`, but only if the data folder passes the engine's own check (WR-R4). It ends with the engine's
  last code, or 1 when there is none.
- When the watcher itself can't start the engine, it says so on standard error and ends with 1.
- The new engine writes `the engine before this one ended by itself with the code <code>` to `engine.log`. A code above
  255 reads as Windows' own lists show it, such as `0xC0000005`.
- A watched engine also writes `a part of lazymkv failed at <file>:<line>` for a thread that fails, without the text of
  the failure, which can hold a path.

**The message.** An engine that follows a crash sends `engine_restarted`, with no job and no disc: "lazymkv stopped by
itself and was started again. A disc in work repeats the step it was at. If this happens often, please report it." The
webhooks that are on get it at once. The desktop app gets it as a `notice` after the `ok` of the first `hello` that an
app of the engine's own version says ([SP-E96](app-status.md#rulings)). It is kept in memory only.

**"End" in Task Scheduler** ends only the program that the task started, which is the watcher. The engine goes on
without one, so a running rip is not lost. `lazymkvctl stop` is the way to stop lazymkv.

## The stop that waits

`shutdown` takes `wait`. `lazymkvctl stop --wait` sends it, and says on standard error: "lazymkv stops as soon as no
step runs, which can take an hour or more. To take this back, end this command." With no step running the engine stops
at once. `--wait` and `--force` can't be given together, and a request with both counts as forced. An engine from
before does not know `wait` and refuses the stop while a step runs.

**While it waits**

- No step starts, and no job gets the disc phase's token or the file phase's slot. A new disc waits in the queue as
  behind another disc.
- Three steps still run, since they belong to the step before them: `VerifyFile`, so that an hour of ripping is not
  done twice; `Eject`, so that a bad disc is not copied again; and `DeletePartialFile`, which no restart would do.
  `DeletePartialFile` goes on only when nothing but these three is in its step: with a `Remux` behind it, it is held.
- All else goes on: requests, notices, timers, lookups, checks, the cleanup and the copies of tuning evidence.
  `cancel` ends a step that runs, and the stop follows.

**Several may ask.** The engine stops for the first one that is still there. A plain `shutdown` is refused while a step
runs, as before. A forced one takes over, and all of them get their `ok`.

**Taking it back.** When nobody who asked is connected any more, the engine goes on. A client that does not read its
lines is closed by the engine and counts as gone. The steps that were held back start then, unless the job has moved on
or its disc has left. `engine.log` says when a wait begins and when it is taken back.

**The exit of `stop --wait`** is 0 when the engine answers the waiting stop with `ok`, also when a forced stop, a stop
from the console or a failed part ends the wait early. A `stop --wait` that arrives while the engine already stops gets
`stopping` alone and no `ok`: it says "the engine closed the connection before replying" and ends with 4, as it does
whenever the engine is gone without an answer.

## The kept answers

An approval, a Retry, a filing again and the return of a job that waited can each wait for their turn, and they were
only in memory. They are now written to `kept-answers.json` in the data folder when a `shutdown` stops the engine and
when a failed part ends it. The next start deletes the file and then gives the answers again, in their order. A sign-out
or a restart of Windows ends the engine without a stop, so no file is written then.

- An answer is dropped, with a line, when its job no longer takes it, has changed since or is gone.
- A file that can't be deleted gives nothing at that start. A damaged one is deleted and named in `engine.log`.
- A file that can't be written is named in `engine.log`, and each job's `job.log` says that its answer is lost.
- A forced stop while a step runs drops a filing again whose answers are not saved yet, as before, and keeps the rest.
- After a crash, a sign-out or a restart of Windows the answers are lost, as before.

The backup takes the file (`crates/engine/src/backup.rs`). The problem report does not read it.

## Rulings

WR-R1 to WR-R21 stand in the plan. None of them was changed. Two are built a little further than they read: WR-E5 for
WR-R17, and WR-E6 for WR-R19. The reason that WR-R5 gives for a sign-out is not right (see "What is not known"). These
matter to later work:

| Ruling | In short | Who needs it |
|---|---|---|
| WR-R1 | The watcher adds `--watched`, and after a crash `--restarted-after <code>`. Neither is in the usage line | Whoever reads an engine's command line |
| WR-R5 | The watcher handles no Ctrl+C, closed window or sign-out. No engine is to be started during a sign-out or a restart of Windows | The proof on one PC |
| WR-R8 | A part that fails ends the engine, at the cost of a step that runs | Whoever adds a thread to the engine |
| WR-R11 | The messages kept for the app are a list | Pull request 3 |
| WR-R12 | The three steps above are the only ones that start while a stop waits | Whoever adds a step |
| WR-R18 | Answers that wait are kept through a stop | Whoever adds an answer that can wait |
| WR-R21 | The wait has no key of its own in the snapshot | The desktop app, if it is to show it |

These were made while it was built. **The owner has not ruled on WR-E1 to WR-E11 yet.**

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| WR-E1 | A watched engine turns off, for its own process, the window that Windows Error Reporting can show after a crash (`WerSetFlags` with `WER_FAULT_REPORTING_NO_UI`). Such a window could hold the dead engine until someone answers it. `SEM_NOGPFAULTERRORBOX` is not used: with it Windows Error Reporting is not called at all, child programs inherit it, and it does not cover Rust's abort. Not tried on a desktop. | No window tells of a crashed engine, or one still holds it and no new one starts. |
| WR-E2 | A `shutdown` that arrives after a failed part has ended the engine's loop is not taken: the client reads `stopping` with `restart` and no `ok`, and the watcher starts the engine again. | Whoever wants the stop asks again, as Setup will have to. |
| WR-E3 | The kept message goes to the first app that says `hello` (since 2026-12-30 only to one of the engine's own version, [SP-E96](app-status.md#rulings)), and is lost if that connection ends at that moment. The webhooks and `engine.log` have it. | A user without webhooks misses one message. |
| WR-E4 | An event of a step that could not be saved, which a timer would try again, is lost by a waiting stop as by a plain one. A stop that waited for it might never come. | The job repeats that step after the start. |
| WR-E5 | Whether an asker is still there is asked of the engine's list of clients after each message, not only heard from the client's own thread: a client that takes no more lines is closed without such a word. | A stop is taken back that somebody still wanted. |
| WR-E6 | `kept-answers.json` is read, deleted and only then decoded, so a damaged file is deleted too. Each answer carries its job's `updated_unix` and is dropped when the job has another one at the start, so none counts twice. | An answer is dropped that could still have counted, and is given again by hand. |
| WR-E7 | A sign-out or a restart of Windows ends the engine without a stop, so no file is written. | The waiting answers are lost then, as before this pull request. |
| WR-E8 | A forced stop now keeps waiting approvals and Retries, which it lost before. It drops only the filings again whose answers are not saved yet, and only while a step runs. | An answer counts after a forced stop that was meant to drop it. |
| WR-E9 | `stop --wait` ends with 0 when the engine answers the waiting stop with `ok`, also when a forced stop, a stop from the console or a failed part ends the wait early. With no answer it ends with 4, as a plain stop does, also when it arrives while the engine already stops. | A script takes a stop for done that it did not cause, or asks once more. |
| WR-E10 | The line of a failed part is written without the log's lock. | If it meets the log's turn-over at 10 MB, `engine.previous.log` can be lost. |
| WR-E11 | One case is left. A start can't delete the file, the user approves by hand and names another film, the engine crashes while that approval still waits for its turn, and a later start can delete the file. | The old approval then counts, and it could approve the length of the other film. A second mark would close it. |

## What Windows showed on CI

In the runs of 2026-12-29:

- The released program was ended from outside, and a new engine answered `status` after about 2 seconds. `lazymkvctl
  stop` then ended both processes, the watcher with 0. `packaging/release/smoke.ps1` does this in every dry run of the
  release.
- "End" of a task ended only the program that the task had started. The test
  `the_end_of_a_task_leaves_the_engine_running` in `crates/platform/src/win/tasks.rs` shows it with two programs of
  Windows that stand for the two.
- `WerGetFlags` answers 0x80070490 (not found) in a process that never set such flags. That counts as no flags.

The numbers of the last run are in the pull request's text.

## What is not known

CI can't show these. They are looked at on the owner's PC with pull request 6, in steps that are asked by name.

- What a sign-out and a restart of Windows do to the two processes. Each ends the engine without a stop. The engine
  loads `user32`, so no console event is expected to reach it, or the watcher, which is the same program. WR-R5 says
  that both are told; that is not right. What it wants stays: no engine is started during a sign-out. Not tried: whether
  the watcher is ended before it can start a new engine.
- Whether Windows' own window about a crashed program can hold a crashed engine open (WR-E1). The watcher starts the
  next one only when the crashed one is really gone.

One thing follows from the code: during the 2 seconds before a new start no engine answers, so a `stop` in that moment
says that none runs, and one starts right after.

## What the next pull requests take

| Who | What it takes from here |
|---|---|
| Pull request 3, the version notice | `send_and_keep` for `new_version`. It does not send to an app that is already connected, so `new_version` goes there as other notices do ([notes](version-notice.md)) |
| Pull request 4, `setup stop` | `wait` over a connection that it holds and reads, so that the wait ends when Setup ends. It waits until **both** processes of `lazymkv-engine.exe` have ended, since the watcher keeps the file open too. If the engine's whole process crashes while a stop waits, it is started again, unless the watcher gives up, so Setup asks the new engine again, as after WR-E2. An engine whose owner thread fails while a stop waits is not started again, since the stop was asked for: the connection closes without an `ok`, and both processes end. Setup takes that as stopped. When another part of the engine fails then, the engine answers the stop with `ok` and ends, and it is not started again either. "No engine is running" means nothing while the watcher's process is alive, since a new engine can start within seconds |
| The app's status page | It starts no dead engine by itself, waits up to 30 seconds, and gets `engine_restarted` as a `notice` after its `hello`. While a stop waits, the expected times of a job whose next step is held go on as if it were about to start; the page may say that lazymkv is about to stop. Its pull request puts `lazymkv.exe` into the release, so the second start in `smoke.ps1` then starts the desktop app too, and its clean-up must end the app |

`smoke.ps1` run on a PC with stored notification addresses sends the real message about a restart.
