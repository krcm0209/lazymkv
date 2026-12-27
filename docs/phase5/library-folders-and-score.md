# Phase 5a, PU-7: the library folders and the score

These are the notes of PU-7 (design, section 16.1), built on the branch `claude/library-folders-plan-e05fb9`. The
plan is `docs/superpowers/plans/2026-12-27-library-folders-and-score.md` ("the plan"). PU-7 has two parts:

- **The score** (the plan's Tasks 7 and 8) is built. These notes are about it.
- **The folder question** (Tasks 1 to 6) is not built. It changes the same code as phase 4b's guards, so it waits until
  they are merged. Until then lazymkv never lists the library root, as before.

Moving the owner's lazymkv to the real Movies and Shows folders is the owner's word later (Y4-2). Nothing here does it.

## What the score is

`lazymkvctl score` asks the engine how many discs were filed without a question, how many asked and why, and how many
were corrected afterwards. With made-up numbers:

```
Discs filed since 3 Jan 2027: 23
  without a question    17    1 corrected later, 1 ripped again
  after a question       5    0 corrected later, 0 ripped again
  after a failure        1    0 corrected later, 0 ripped again

Why lazymkv asked (one disc can have several reasons):
  subtitle_ambiguous     4
  path_collision         2

Not filed: 2 wait for your answer, 1 failed, 0 at work, 1 discarded
Left out: 0 with a gap in their history, 11 first ripped for other library folders
A file you rename, move or replace by hand is not counted: lazymkv does not see it.
These counts stay on this computer.
```

With no filed disc, `No disc has been filed into these library folders yet.` stands in place of the first four lines, or
`None of the discs counted here has been filed yet.` when some discs are left out. `lazymkvctl score --json` prints the
engine's answer: `since_unix`; the rows `without_question`, `after_question` and `after_failure`, each with `discs`,
`corrected` and `ripped_again`; `reasons`; and `waiting`, `failed`, `at_work`, `discarded`, `gaps` and `elsewhere`.

## How it counts

- It reads each job's `state.json` and `transitions.jsonl` when it is asked. It writes nothing, and it also counts the
  discs that were ripped before it was built.
- One disc is one fingerprint, whatever number of jobs it took. A filed disc is in one row, by the worst that happened
  before it was first filed: a question, else a failure, else neither.
- "Corrected later" is a filed job answered again. "Ripped again" is a later job of the same disc that filed. The disc
  keeps its row.
- Only discs first ripped for the library folders set now are in the rows. So the score starts again by itself when a
  library folder is changed in the settings.
- A history that does not fit together is a gap, and so is a job folder the engine could not read when it started. The
  disc is then in no other number.
- When `settings.json` cannot be read the command says so and prints no counts, because without the settings every disc
  would seem to be for other folders. It does the same when the engine could not read the job folders when it started.
- The answer holds counts and reasons only: no title, path or job ID.

## Decisions

The owner approved the plan on 2026-12-27 ("Yes, as recommended"), with its rulings LF-R16 to LF-R21 on the score. These
were made while it was built, and the owner has not ruled on them:

| Decision | Why | Cost if it is wrong |
|---|---|---|
| The state and the history of a job are read under the lock that writes them | a job that moves on meanwhile would look like a gap | the engine waits for one small read per job |
| A job with no plan counts for today's folders when both its own library folders are the ones set now | it keeps discs that failed early in the count | a wrong "failed" or "other library folders" number |
| "Other library folders" is decided before "gap" | a disc of a test library is no gap of the real one | one number |
| The date is the earliest filing of any counted disc | it heads all the rows | the date in the first line |
| A disc's jobs are taken in the order of their numbers, not by time | a disc whose first job asked did ask, also when a second job filed first | one disc in the wrong row |
| A job folder that could not be read at the start is a gap | it may hide a question | a gap for a folder that is no disc's |
| An unreadable `settings.json`, or a jobs folder that could not be read at the start, refuses the request | the counts would be wrong, with a wrong reason | no counts until it is mended and, for the jobs folder, the engine is started again |
| `None of the discs counted here has been filed yet.` when no counted disc is filed but some are left out | the approved sentence would be false: a film first ripped for a test library and ripped again for the real one is in the library, but not counted | one sentence |

## Known limits

- A file that is renamed, moved or replaced by hand is not seen. The command says so each time.
- Two lines missing from a history, where the job returned to the state it left, are not noticed as a gap.
- A power cut between the two writes of one step, the job's state and its history line, leaves that disc a gap for good.
- On Windows a virus scanner can hold a job's file at the moment it is read. The disc is then a gap in that one answer.
- The reasons are those of every disc that asked, also of one not filed yet, so they can add up to more than the row
  "after a question". A hold for low confidence alone has no reason of its own and is in the row but not in the list.
- "At work" also holds the jobs that wait for a share, for free space, for a MakeMKV update or for the disc.
- A disc that only had to wait counts as "without a question", also when the owner had to free some space.
- A rip the owner cancelled and tried again counts as "after a failure".
- An answer to a filed job that only adds labels counts as "corrected later".
- A job whose own copy of the settings cannot be read counts as one for the folders set when the engine started. A later
  version that removes a setting must check this, since every job made before it would then lose its own folders.
- A broken job folder that is deleted while the engine runs stays a gap until the engine starts again.
- The score shares its workers with the review sheets. While eight of them are at work it is refused with the sentence
  they use, and can be asked again.

## Tests

`crates/core/src/score.rs` holds the rules' unit tests. `crates/fake-tools/tests/engine_score.rs` runs whole jobs with
the stand-in tools: filed at once, held and corrected, failed and retried, discarded, asked in the middle of a job, an
engine restarted in the middle of a job, a history with a line cut out, a job folder that cannot be read, another movies
folder, an unreadable settings file and an unreadable jobs folder. `crates/ctl/src/engine_cmds.rs` pins the printed
text. No real disc was used.