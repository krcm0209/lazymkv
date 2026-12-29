# Phase 5a, PU-7: the library folders and the score

These are the notes of PU-7 (design, section 16.1). The plan is
`docs/superpowers/plans/2026-12-27-library-folders-and-score.md` ("the plan"). PU-7 has two parts:

- **The folder question** (Tasks 1 to 6), built on the branch `claude/library-folders` once phase 4b's guards PU-1 and
  PU-2 were on main.
- **The score** (Tasks 7 and 8), on main since krcm0209/lazymkv#97.

Moving the owner's lazymkv to the real Movies and Shows folders is the owner's word later (Y4-2). Nothing here does it.

# The folder question

## What it does

Before lazymkv makes a new folder for a film or show, it looks whether the library already has one under another name.
It reads the names of the folders directly in the Movies or Shows folder and compares them with TMDb's title, original
title and year. In the show's folder that it then uses, it reads the names of the season folders. It opens no file. It
looks again when another film or show is picked on a review sheet.

| What it finds | What happens |
|---|---|
| The folder it would make itself, or one it remembers | that folder is used, and the library is not listed |
| Exactly one folder with the same TMDb, IMDb or TheTVDB ID in its name | it is used, with no question |
| One or more folders with the same title, with no year or one at most a year away | the job is held with `folder_found` |
| Nothing | a new folder with lazymkv's own name, as before |

When Movies and Shows are one and the same folder, an ID is not enough: a film and a show can have the same TMDb ID. The
title must fit too, and the folder is only offered, never used without a question.

The sheet of a held job, with a made-up film:

```
1. Folder: your library already has a folder that looks like this one.

   1  Synthetic Movie (2001)
   new  a new folder, Synthetic Movie (2001) {tmdb-900001}

   As it stands: not answered.
```

`lazymkvctl review` then asks:

```
Which folder should it go in? Type a number from the list, or "new".     [Enter = 1]
```

The question comes after the film or show, its season and its first episode, and before the titles. With several
folders, or one that lazymkv uses for another film or show, Enter leaves the question open. In one line the answer is
`--answer folder=1` or `--answer folder=new`, with `--yes` to send it.

A film's files are named after the folder they go in, as Jellyfin and Plex want for versions: `Synthetic Movie
(2001)/Synthetic Movie (2001) - 2160p.mkv`. A show's episodes keep lazymkv's names and go into the season folder that is
there (`Season 1` for `Season 01`), else into a new one. No folder that is there is ever renamed or moved.

When a folder that you picked, or that lazymkv found or remembers, is not there any more, lazymkv asks again and never
makes it itself. Give the folder its name back and approve the job without an answer, and it is used again. A folder
that lazymkv made with its own name can be made again.

## What it remembers

- Once every title is filed, `folders.json` in lazymkv's data folder keeps the folder that was found by its ID or that
  you picked, `new` included. The next disc of that film or show is not asked, and the library is not listed for it.
- Discs that wait together for the same answer go on by themselves after the first of them is filed. One that also
  waited for something else stays held, also when you have answered that part already: `lazymkvctl approve JOB` files
  it then. A disc for which you picked a folder that is gone by now stays held too, and waits for a new answer.
- `lazymkvctl folders` lists what is remembered, and `lazymkvctl folders forget movie-900001` drops one entry. No file
  is touched.
- `lazymkvctl review JOB --answer folder=2 --yes`, with the number from the job's sheet, files a filed job again in that
  folder while its rip is kept, and deletes the job's own old file. A folder that this leaves empty is removed, also one
  that you made.
- An older disc that is filed again does not take back a newer choice, and an entry that was forgotten does not come
  back with it.
- A film filed as the wrong one and corrected leaves no entry behind for the wrong one.

## Decisions of the folder question

The owner approved the plan on 2026-12-27 ("Yes, as recommended") and set its target: the layout that Jellyfin's
documentation gives, not the names in the owner's own library. These were made while it was built, and the owner has not
ruled on them:

| Decision | Why | Cost if it is wrong |
|---|---|---|
| No problem report holds the found folders or the folder answer (LF-R22) | they are names from the user's library | the replay of such a job shows one explained difference |
| A review that named only the folder is no remembered decision about the disc (LF-R23) | the folder belongs to the film, not to the disc | the disc's next job asks what it would have asked |
| A picked folder that is gone when the file is to be put there holds the job again, also after a crash in between (LF-R11) | the job must not make a folder that the user removed | one question more |
| Enter leaves the question open while a picked folder is gone, also when another one is listed | the other one may be another film's, and the old one may have its name back | one number typed |
| The message of a held job names no folder | it leaves the PC | one look at the sheet |
| A `folder.json` that does not read fails the filing | lazymkv cannot say which folder was meant | the file has to be mended or deleted |
| One folder with the same ID is used also when it is remembered for another work | the ID says that it is this one | two works in one folder |
| The answer that equals what stands is dropped only on a filed job | on a held job it may take back an earlier answer | job.log says "your answer" in place of "the same ID" |
| Another film picked for a filed job asks the sheet again, with that film's folders | the film and its folder are answered in one go | one request more |
| After another folder is picked for a show, the client names the file and the folder, not the full path | it does not know that folder's season folders | a shorter line |
| A job filed again in the folder it was in writes no entry | an older job would take back a newer choice | the folder is asked for once more |
| A job that wrote the entry of the wrong film, and is corrected to another inside the same folder, writes the entry of the right one | else the right film would have none | one entry |
| A waiting disc with a folder answer of its own is not sent on by another disc | its answer counts before what is remembered, so it would only be held again | one answer more |
| No first-episode question (PU-15) on the sheet of a filed show that cannot be filed again | nothing can follow from the answer | one question missing |
| `lazymkvctl folders` leaves out entries of another library root | they are not used while that root is not set | an entry is not seen until the root is set again |

## Known limits of the folder question

It finds no folder, and makes a new one, for:

- a title in another language than TMDb's title and original title;
- a film one level deeper, as in a folder for a collection, and a loose film file in the library's root;
- a cut's own folder in Plex's layout (`{edition-…}`), which is one cut's and never offered;
- a title that stands wholly in square brackets, and dotted initials that begin with A (`A.B.C.(2001)`).

What is not matched is not in the list and cannot be picked. In some scripts the vowel signs are dropped when titles are
compared, so a folder too many can be offered, never used unasked.

Other limits:

- A file you named by hand for the same film or episode is not noticed. The new file is filed beside it.
- A library that never lists its folders within 30 seconds keeps the job waiting for the share. Making the film's own
  folder by hand ends that.
- A folder renamed only in upper and lower case is not noticed.
- When the share drops for just the moment in which lazymkv checks, at filing, that a picked folder is there, the job is
  held as if the folder were gone. Approving it as it stands files it.
- A disc that had to be copied whole can ask twice in a row: first for its titles, then for the folder.
- So can a disc that was held because no library folder was set. The folder that is set by then is first looked in when
  the review is approved. When it has a folder that looks like the film or show, the disc is held once more, although
  the message, the review and the line after the approval said that it would be filed.
- A show's folder can be renamed while one of its jobs has filed some episodes and not all. When you picked that folder,
  or lazymkv found or remembers it, the job asks again; with the answer `new`, the episodes that were filed before stay
  in the renamed folder too. When lazymkv made the folder itself, or when a season folder was renamed, the job fails
  until the old name is back or the disc is ripped again.
- A season folder that is renamed while its first episodes are being made is made again under its old name.
- When lazymkv is updated while a disc waits for its folder, and another disc's filing sends it on, a title that the new
  version is less sure of is filed without a question.
- With `jellyfin10_compat` on and no TMDb record in hand, a sheet can leave out a file's path.
- A very long title is cut. The folder's name that the sheet shows after `new` can then be a few letters longer or
  shorter than the one that is made.
- A folder's number in the one-line form is that of the sheet as it is now. A number read on an earlier sheet can mean
  another folder. The folder's name is printed with it, and without `--yes` nothing is sent.
- When the list holds the folder that lazymkv would make itself, and you pick it by its number, you are not asked about
  a file that is in the way there. The job is then held once more, for that file.
- The sheet of a filed job can say "approve the job without answering this" about a folder that is gone. A filed job
  cannot be approved: press Enter at the question and answer the last one with `y`.
- In a job that was held at filing because its folder was gone, a replay shows the question while the recorded decision
  does not, until the job is decided again.
- A waiting disc can stay held although its folder is known by then: after a stop of the engine at that moment, or with
  `file_phase_concurrency` above 1. Approving it as it stands files it, and so does the next filing of that film or
  show.
- A disc that was put in before a library folder was changed in the settings, and is filed after that, can replace the
  entry of the new library folder with one of the old. The next disc is then asked.
- In two rare cases nothing is remembered and the next disc is asked: a film corrected inside the same folder after its
  entry was forgotten or replaced, and a move to a new folder that was stopped just before the entry was written.

## Tests of the folder question

`crates/core/src/folders.rs` holds the matching's unit tests, `crates/core/src/review_doc/tests/folders.rs` the sheet's
and `crates/ctl/src/review_cmd/tests.rs` the questions'. `crates/fake-tools/tests/engine_library_folders.rs` runs whole
jobs with the stand-in tools, and `ctl_engine.rs` the commands against a real engine. No real disc and no real library
was used.

# The score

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

## Decisions of the score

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

## Known limits of the score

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
- A disc that was held because no library folder was set is left out, as one of other library folders, from the moment
  one is set until its review is approved. Once it is filed it counts as "after a question". That hold gives no reason
  for the list.
- A job whose own copy of the settings cannot be read counts as one for the folders set when the engine started. A later
  version that removes a setting must check this, since every job made before it would then lose its own folders.
- A broken job folder that is deleted while the engine runs stays a gap until the engine starts again.
- The score shares its workers with the review sheets. While eight of them are at work it is refused with the sentence
  they use, and can be asked again.

## Tests of the score

`crates/core/src/score.rs` holds the rules' unit tests. `crates/fake-tools/tests/engine_score.rs` runs whole jobs with
the stand-in tools: filed at once, held and corrected, failed and retried, discarded, asked in the middle of a job, an
engine restarted in the middle of a job, a history with a line cut out, a job folder that cannot be read, another movies
folder, an unreadable settings file and an unreadable jobs folder. `crates/ctl/src/engine_cmds.rs` pins the printed
text. No real disc was used.