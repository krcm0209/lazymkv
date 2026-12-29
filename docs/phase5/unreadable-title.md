# Phase 5a, PU-5: one unreadable title no longer stops the disc

These are the notes of PU-5 (design, section 16.1), pull request
[krcm0209/lazymkv#112](https://github.com/krcm0209/lazymkv/pull/112), branch `claude/unreadable-title-plan-a59c3a`. The
plan is `docs/superpowers/plans/2026-12-27-unreadable-title.md` ("the plan"). The design is
`docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the design"), parts 6.2, 6.3, 10.1 to 10.4, 12 and 14.
"Ruling" means a decision with its reason and its cost if it is wrong. The plan's rulings are named PU5-R1 to PU5-R14,
and those made while it was built PU5-E0 to PU5-E9. It was merged on 2026-12-28 as main b579f36e.

The owner approved the plan on 2026-12-27 with all six recommended answers. No real disc with a bad spot was at hand,
so everything here is proved with stand-ins for MakeMKV, not with a disc.

## What changed

Before, the first title that could not be read failed the job. The disc stayed in the drive and the titles after it
were not tried. Now:

- **The other titles are ripped.** The unread title is put off and tried once more at the end.
- **The second try has a condition.** It is made only when another title of the disc was read and checked since the
  disc went in. So a film with one title gets one try, and so does each title of a disc of which nothing can be read.
- **The disc is ejected**, and one message says which titles are missing and what is kept.
- **The disc put in again rips only what is missing**, in either drive and after any time, with a fresh count of tries.
  No command is needed. Verified titles are neither ripped nor checked again.
- **A time limit ends a title that only prints read errors.** After `read_error_limit_min` (15 minutes) without
  progress the rip or copy is killed. Before, only MakeMKV itself or `cancel` ended it.
- **A whole-disc copy that cannot be read ejects its disc** at the first failure too. At the second one the job falls
  back to ripping titles, as before. With nothing to fall back to, the disc comes out each time.
- **`retry` is refused while the disc is out**, with a sentence that says what to do.
- **No partial file of an unread title stays on staging** while the job waits.

What did not change: a lost share, a full disk and a licence message wait as before. A failure of another class stops
the disc with the disc left in, and so does `cancel`. A rip killed because it printed nothing for `exit_wait_min` counts
as a read error, so it is put off too. A scan or a plan that fails is `Unknown`, with the disc left in, and a disc whose
fingerprint cannot be read starts no job: no title is known then (PU5-R14).

**A TV disc is filed only when all its titles are there.** Until the missing one is read, or the job is discarded, the
good episodes wait on staging. They are not cleaned up by age.

## How it looks to the owner

A made-up disc with three episodes, whose first one has a bad spot. The notification, after the eject:

```
event: failed
message: The Office: the drive could not read the whole disc. Clean the disc and put it in again, and I go on where I
         stopped. If that does not help, try the other drive. Details: title 0 (season 1 episode 1, 44 min) could not
         be read; 2 of 3 titles are kept; the disc was ejected; clean it and put it in again
```

`lazymkvctl status` shows the job as `Failed` with class `MediaReadError`, the part after `Details:` as `message`, and,
since 2026-12-29, the whole text as `sentence`.
`job.log` has one line for each try:

```
t00-00801: the title could not be read (try 1): <MakeMKV's reason>
t00-00801: the title could not be read (try 2): <MakeMKV's reason>
```

The number is MakeMKV's number of the title. The episode is named only when lazymkv is sure of it, not when it is a
suggestion. The other sentences:

- After a failed eject the message ends with `the disc could not be ejected; take it out by hand, clean it and put it
  in again`, and `eject_failed` is sent as well.
- For a copy: `the disc could not be copied; the disc was ejected; clean it and put it in again`.
- For the time limit, in `job.log`: `makemkvcon printed read errors with no progress for read_error_limit_min and was
  killed`.
- The refusal of `retry`: `job <id> waits for its disc; put it in again and it goes on by itself`.

## What the recordings show, and the time limit

Every recorded MakeMKV output of the owner's was read for the plan. They hold one real read failure, a DVD rip of phase
0 (design, 10.2). MakeMKV gave that title up by itself, 212 seconds after the last progress. In 67 good runs with time
stamps the longest stretch without progress was 74.5 seconds.

**One failure on one DVD is too few to set the limit.** 15 minutes is about four times that failure and twelve times
the longest good stretch, so it is only a backstop. The recording that would set it is one Blu-ray or UHD title that
really cannot be read, with time stamps. The engine keeps every rip's output with its time stamps in the job folder, so
the first real failure is that recording. The value is looked at again then.

## How it is built

- `crates/core/src/unread.rs` decides which title is next, which are unread, and words the messages. It is pure.
- The reducer has two new events, `TitleUnreadable` and `DiscUnfinished`, and no new state. While other titles are
  ripped the job is `Ripping`; after the eject it is `Failed { MediaReadError, from: Ripping }`, as before.
- `state.json` has three new keys: `read_failures` for each title, and `titles_read` and `unread` for the job. Each is
  left out when it is 0 or false. A file written before still loads.
- `unread` is a mark that is set at the first read failure and never cleared. While it is set, a drive that stops
  answering fails the job as `MediaReadError` instead of `Unknown`, so the disc still resumes the job (PU5-R10).
- The time limit has its own clock in the driver of `makemkvcon`, beside the stall check (PU5-R13).

**An older version's job** that failed on a read error goes on with the new rules, by `retry` or by its disc.

**Going back to an older version:** it ignores the new keys of `state.json`. It refuses a `settings.json` that holds
`read_error_limit_min` until that key is removed. It cannot read the two new events in `transitions.jsonl`, so
`lazymkvctl score` there counts such a job as a gap.

## The owner's answers (2026-12-27, all as recommended)

1. The time limit is 15 minutes, provisional.
2. A film with one title gets one try, then the disc comes out.
3. A copy's first read failure ejects the disc too.
4. A job that waits for a title is never cleaned up by age, and there is no reminder.
5. No recording of a damaged disc is made on purpose.
6. The owner looks once whether the slot-loading drive pulls an ejected disc in again by itself. **Answered on
   2026-12-28: "It stays out".** So no guard was added. A drive that does pull it in would try and eject a disc with an
   unread title without end while nobody is there.

## Rulings

The plan's rulings stand as the plan words them, and all were built. The ones to know:

| Ruling | What it says |
|---|---|
| PU5-R2 | Only a title that ended with a read error is put off. Every other failure ends as before |
| PU5-R4 | Two tries when another title was read since the disc went in, else one; one after a failed copy |
| PU5-R5 | The disc put in again starts the count again, and so does `retry` after a read error. A restart of the engine, a wait and a `cancel` do not |
| PU5-R6 | The disc is known by its fingerprint, so another copy of the same pressing works too |
| PU5-R10 | A job that had an unread title stays one that its disc resumes |
| PU5-R12 | `retry` is refused while the disc is out |
| PU5-R13 | The time limit's rule. It amends Z14 of the phase 3 design |

Made while it was built. The owner accepted them all on 2026-12-28 ("Accept all"). The question listed PU5-E3, E6, E8
and E9 in plain words and linked this list. PU5-E7, which also decides what lazymkv does, was explained after the answer:

| Ruling | Why | Cost if it is wrong |
|---|---|---|
| PU5-E0. The build's controller commits, not the subagents | One signed commit for each task | More commits; the merge is a squash |
| PU5-E1. `is_done` moved to `core::unread` | One copy of the rule | None |
| PU5-E2. A count in a test's comment is 78 | It was wrong before | None |
| PU5-E3. No guard for an eject that reports after the disc is already back | It needs an eject that takes longer than the 10 seconds of settling and the disc's walk | One more insertion, and perhaps one failed job of another disc |
| PU5-E4. Wordings the plan left open: "1 of 3 titles is kept", "episode 4" with no known season | They follow the code beside them | Words of a message |
| PU5-E5. The stand-in for a failed rip exits with 1 and leaves a partial file, unlike the recorded one | PU5-R8 needs a partial file to delete | None; the class comes from the lines |
| PU5-E6. The eject has no time limit of its own | MakeMKV has ended by then, so the drive answered, and no recording shows an eject that hangs | No message until the drive answers; until then `cancel` is refused and a stop of the engine waits |
| PU5-E7. A copy's read failure does not set the mark `unread` | Nothing kept is at stake before a title is verified | After the fall back, a silent drive makes the next insertion a new job, as before |
| PU5-E8. The limit also counts time before the first read error | The rule the owner approved | A title that might have been read is named as missing; its `rip.txt` shows it |
| PU5-E9. A problem report shows `read_failures`, `titles_read`, `unread` and `read_error_limit_min` | Numbers and one yes or no; they explain why a disc came out | A reader learns how often titles could not be read |

## Known limits

What the owner may meet:

- **The time limit can end a rip that might have worked:** when MakeMKV needs more than about 37 seconds for each of
  its 24 tries at one spot; when six or more nearly unreadable spots lie inside one step of its progress; or when the
  first read error comes after 15 minutes without progress (PU5-E8).
- **A title whose progress creeps on between read errors is never ended by lazymkv.** `cancel` ends it, but `retry`
  then starts the same title first. A cancelled job is `Unknown`, so its disc taken out and put in again starts a new
  job unless `retry` is sent first.
- **A title that can never be read** keeps the job waiting until it is discarded. Filing the good episodes without it
  needs its own design.
- **While disc 1 of a season waits, disc 2 can get worse suggestions**, since the episodes of disc 1 are not known yet.
  Nothing is filed wrongly by that.
- **After a copy failed and the job fell back to ripping titles**, a title gets one try per insertion for good.
- **The refusal of `retry` can be out of date:** the disc is in again but waits behind another disc. The job goes on by
  itself.
- **An eject that reports success while the disc stays in** gives no sign from the drive, so the job waits and `retry`
  is refused. Take the disc out and put it in again, or restart the engine and then send `retry`.
- **The advice to try the other drive is also given** when it is the check of a finished rip that keeps failing in a job
  with an unread title.

Rare cases around a stop or a restart:

- **A new job instead of the old one.** A crash inside a step, a job folder that cannot be written, or a forced
  shutdown during a later rip still ends as `Unknown`. The disc put in again then starts a new job; `retry` before that
  resumes the old one.
- **One insertion too many.** The fresh count is lost when the engine stops while a job waits, or when the disc is
  pulled during a rip and put back while the engine is off. The disc may then come out once without a new try. The same
  happens when the computer starts with the ejected disc in an open tray that closes by itself: one more pass and one
  more `failed` message.
- **A disc that starts nothing.** The eject failed, and the disc was taken out, cleaned and put back in the same drive
  while the engine was off. `retry` works.
- **No message.** When the computer stops between the eject and the write of its result, the job goes on when the disc
  is put in, but `failed` was never sent.
- **A partial file stays** when the share drops just as the folder of the unread title is emptied. It goes when the
  title is tried again.

## Tests

85 new tests. Most are whole jobs with stand-in tools (`crates/fake-tools/tests/engine_unread.rs`, scenario
`corpus/scenarios/tv-unreadable/`, made up). The others are in the reducer, `core::unread`, the settings, the
`makemkvcon` driver and the copy's jobs.

CI on `f20b28c8`, the last commit of the code before a newer main was merged in (run
[52349316953](https://github.com/krcm0209/lazymkv/actions/runs/52349316953)), against main `4a2db7f3`, which it was
built on:

| System | Passed on main | Passed here | Failed | Ignored |
|---|---|---|---|---|
| Ubuntu | 6338 | 6423 | 0 | 6 |
| Windows | 6469 | 6554 | 0 | 16 |
| macOS | no result, the job was cancelled | 6373 | 0 | 6 |

Not tested: a real disc with a bad spot, and an eject that hangs. That the slot-loading drive leaves an ejected disc
out is what the owner saw, not a test with lazymkv.

## On the mini PC

The mini PC runs a build with PU-5 since 2026-12-29: a package of main aaaea19d, installed at the end of the menu
runtime's step 5 with the owner's yes. Its self-test passed 16 of 16. The self-test does not touch what PU-5 changed,
and no disc was put in for it.

## For whoever comes next

- The problem report (`lazymkvctl report`) lists every key of a job's files. This change's keys, its setting and its two
  events are in `crates/core/src/report/`; a later key needs its own row there.
- The desktop app can show "waits for a title" by the class `MediaReadError` with a title whose `read_failures` is
  not 0. There is no state of its own for it (PU5-R1).
- PU-3 reworded every message (`crates/engine/src/words.rs`). The sentences here, in `core::unread`, are now what
  follows `Details:`. After a failed eject of such a disc `eject_failed` says only that the drive did not let the disc go.
