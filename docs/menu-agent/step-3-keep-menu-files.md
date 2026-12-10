# Agent mode, step 3: the job keeps the menu's files

These are the notes of step 3 of agent mode, branch `claude/agent-mode-keep-menu-files`. The plan is
`docs/superpowers/plans/2026-12-10-menu-agent-mode-keep-menu-files.md` ("the plan"), committed as `3d3dee6`. The design
is `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md` ("the design"), part 12 "Step 3", with AD-2 and AD-17;
it carries over part 10 of `docs/superpowers/specs/2026-11-24-menu-crawler-design.md` (CM-8). These notes are written
for the owner and for whoever builds step 4. "Ruling" below means a decision with its reason and its cost if it is
wrong. The plan's own rulings are named KF-1 to KF-17. The rulings made before and while the build ran are named PF-1
to PF-7 (made in the pre-flight scan of the plan, PF-7 after the first reviews) and KF-E1 to KF-E9 (KF-E7 to KF-E9 came
from the whole-branch review). T10-1 was made for the real disc.

The owner approved the plan on 2026-12-10 with the recommended answer to each of its three questions (see "The owner's
answers"). The code of the build was written and reviewed task by task. The head of the code is `82f32d7`: `0537d4a`
when the tasks ended, then the three fixes of the whole-branch review. Nothing is pushed.

## What this pull request delivers

When agent mode is on, a job copies the files a Blu-ray Java menu needs into `<job>\menu-files\` while the disc is in
the drive. The mode is on when the new settings key `menu_agent_command` is not empty. The copy has caps (512 MiB, 4,096
files, 120 seconds) and it is whole or not at all. With the mode off, a job behaves as it does on `main`. A later step,
not built here, lets a user's own agent program read these files and make the disc's menu map.

The pull request holds:

- **The rule** in `lazymkv-core`: which files are menu files, and whether a listing may be kept.
- **The copy** in `lazymkv-tools`: `keep_menu_files`, into a temporary folder that is renamed only when every file is
  whole.
- **The setting** `menu_agent_command` and **the note** `menu_files_not_kept`.
- **The engine's two call sites**, which run the copy inside the Fingerprint work on both paths a job in `Detected`
  has: a new job's recording thread, and the Fingerprint step of a restart, a return or a Retry.
- **The tuning share's copy** of a job folder, which leaves the menu files out.
- **A developer command**, `lazymkv-dev menu keep ROOT --out DIR`, which runs the same copy on any folder or drive.
- **The design document** `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`, which this pull request also
  brings to the main branch, because the branch is `main` with the design's commit merged in (KF-16). The plans and
  results of agent mode's steps 1 and 2 stay on their local branches.

No new crate. `Cargo.lock` does not change. `tools::snapshot`, `SNAPSHOT_ENTRIES`, the reducer in `core/src/job.rs` and
`crates/capture` do not change.

## How it looks to the owner

### The setting

`menu_agent_command` is a list: the program, then its arguments. Empty is off, and it is the default. Until the mode's
later steps ship, a set command only makes a job keep the files. Nothing starts the command. Every serialised settings
block now carries `"menu_agent_command":[]`, and a settings file whose first item is blank has the one problem in
sentence 16.

### The folder

`<job>\menu-files\` is made while the job is `Detected`, after the disc's recording is written and before the job moves
on. It holds the disc's own relative paths: every file under `BDMV\JAR`, `BDMV\BDJO`, `BDMV\CLIPINF`, `BDMV\AUXDATA`
and `CERTIFICATE`, at any depth, compared without regard to case. So there are paths such as `menu-files\BDMV\JAR\...`
and `menu-files\CERTIFICATE\...`. Nothing under `AACS` or `BDMV\STREAM` is copied, and `BDMV\BACKUP` is not kept. The
files are made new, so no attribute of the disc's file is carried over.

The folder exists only whole. It is made as `menu-files.lazymkv-new\`, and a rename gives it its name when every file
has been copied, compared with the listed size and flushed. On Windows that rename is tried again every 100 ms while
the system holds the folder, at most 50 tries (KF-E7); on other systems it is tried once. A job that already has
`menu-files\` is not copied to again. A leftover `menu-files.lazymkv-new\` is removed first.

The recording (a new job) or the Fingerprint step (a restart) is the job's running step, and it ends after the copy, so
the job's next step waits for the copy's seconds. A job in `Detected` also holds the disc phase's token (the phase 2
engine design's part 5.4), and the engine has one such token, so a disc in another drive waits for the copy too: at
most 120 seconds, and up to 5 more for the rename's tries. The copy plans from the job's own `files.json`, not from a
new walk of the disc.

### What a job writes to `job.log`

With the mode off, nothing. With the mode on, one line a pass (sentences 1 to 6):

- `menu files: kept 185 files, 13.0 MiB`
- `menu files: already kept`
- `menu files: none kept, the disc has no Java menu`
- `menu files: the copy was stopped` (the job was cancelled or the disc was removed)
- the note's sentence, when the disc's menu files are over a cap
- the note's sentence, when they could not be kept

### The note

`menu_files_not_kept` is put on the job in two cases, and its detail is the sentence that says which:

1. `the disc's menu files are 600.0 MiB in 5 files, over the cap of 512 MiB or 4096 files, so none was kept and agent
   mode has nothing to read for this job`
2. `the disc's menu files could not be kept (<reason>), so agent mode has nothing to read for this job`

A copy that ran out of time (120 seconds) gives the second sentence with the reason `the copy took longer than 120 s`.
There is no note when files were kept, when the disc has no Java menu, or when the copy was stopped by a cancel or a
removed disc. A later pass that keeps the files, or finds none to keep, takes the note away (KF-13, KF-E6). A job holds
at most one such note.

### What a failure does to the job

Nothing but the line and the note. A failure of the copy never fails, holds or fails over the job: the temporary folder
is removed, one line goes to `job.log`, one note is put on the job, and the job goes on to the next step as it does
today. A panic in the copy is caught and counts as a failure.

### The developer command

`lazymkv-dev menu keep ROOT --out DIR` lists `ROOT` (a folder or a drive), runs the same copy into `DIR` (the copy
needs `DIR` to exist; the command does not look at it first, see "Known limits") with the two caps and no stop, and
prints one line (sentences 17 to 21). Exit 0 when the files are kept, were
already kept, or the disc has no Java menu. Exit 1 for any other outcome. Exit 2 for a usage error or a `ROOT` that
cannot be listed, as the other verbs of `lazymkv-dev menu` do. `lazymkv-dev menu -h` and `docs/menu-maps/format.md` name
five verbs now.

## The owner's answers

On 2026-12-10 the owner said "Approve it" to the plan, which means its three recommended answers:

1. **Which setting switches the keeping on?** The mode's own key, added now as `menu_agent_command` (KF-1).
2. **Where does cargo run?** On the Mac, after one download: toolchain 1.100.1 and the lock's crates. The download was
   done (`rustup toolchain install 1.100.1 --no-self-update`, then `cargo fetch --locked`).
3. **One real disc before the pull request?** Yes. It waits for the stop after the whole-branch review, and for the
   owner to put a disc in the drive.

Not covered by that yes: a push, a pull request, and anything on the mini PC before the real disc.

After the whole-branch review, on 2026-12-10, the owner put a disc in the drive and said "Yes, disc is in". That yes
covers a build of this branch on the mini PC in a folder of its own, one output folder that is deleted afterwards, and
reads of the disc. The result is under "What was measured".

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. None of the planner's rulings (KF-1 to KF-17)
and none of the execution rulings (PF-1 to PF-7, KF-E1 to KF-E9, T10-1, engine decision 2) has been ruled on by the
owner in words. The owner's yes to the plan covers the three questions only.

### The planner's rulings (KF-1 to KF-17)

- **KF-1 (the switch).** The mode's own key, `menu_agent_command`, a list; empty is off. AD-2 says the mode has no
  second switch. If wrong: the key's name and type are fixed before step 5 is planned. An on/off key of its own costs
  more: it is a second switch against AD-2, and it can never be removed, because every job keeps a copy of its settings
  and an unknown key is refused.
- **KF-2 (the place).** `<job>\menu-files\`, holding the disc's own relative paths. If wrong: step 4 puts `nav\`, this
  folder and the stand-ins together into one tree (CM-8).
- **KF-3 (which files).** Everything under `BDMV/JAR/`, `BDMV/BDJO/`, `BDMV/CLIPINF/`, `BDMV/AUXDATA/` and
  `CERTIFICATE/`, at any depth, compared without regard to case. `BDMV/BACKUP` is not kept. If wrong: a disc whose menu
  reads a backup copy or a file elsewhere gets no working menu. The proof covers 13 discs.
- **KF-4 (a Java menu).** A disc has one when its listing holds a `BDMV/BDJO/*.bdjo` file. Nothing reads `index.bdmv`.
  If wrong: a disc with such a file and a menu that never uses it keeps a few megabytes nobody reads.
- **KF-5 (the caps are constants).** 512 MiB and 4,096 files, checked on the listing before a byte is copied; 120
  seconds for the copy. 512 MiB is about four times the largest real need measured (the crawler design's measurement
  of 31 discs, the largest about 130 MB, not the 13 discs' 13.0 MiB) and a quarter of the padded disc. If
  wrong: a real menu over a cap gets no map until the constant is raised; a setting would be one more pinned key.
- **KF-6 (no space check).** The data folder's free space is not read. A copy that runs out of space ends as any failed
  copy. If wrong: with under 512 MiB free the copy can take the volume to nothing for a moment before it fails.
- **KF-7 (the files stay).** Step 3 never deletes kept files; they stay in the job folder as everything there does. If
  wrong: with the mode on, 4.3 to 13.0 MiB a disc collects on the data volume (the 13 measured discs), at most 512
  MiB a disc. When they may go is step 5's to say (proposal: once the job's map is written).
- **KF-8 (the mirror leaves them out).** The tuning share's copy of the job folder skips `menu-files` and
  `menu-files.lazymkv-new` (the plan's ruling names only the first; its Task 6 names both). If wrong: that copy is no
  longer the whole job folder; a job folder restored from it has no menu files.
- **KF-9 (kept is kept).** A job folder that has `menu-files\` is not copied to again; a leftover
  `menu-files.lazymkv-new\` is removed first. The Fingerprint step compares the fingerprint before, so the folder is
  this disc's as far as lazymkv can tell. If wrong: none known; the folder is whole by how it is made. The plan's step
  order in the copy was amended twice: by KF-E3 (the leftover goes before the kept folder is looked at) and by KF-E5 (a
  leftover that cannot be removed does not hide a kept folder).
- **KF-10 (inside Fingerprint).** No new state, action or event; the copy runs after the recording and before
  `FingerprintDone`, on both paths. If wrong: the job holds the disc phase's token for the copy's seconds, so its own
  next step and a disc in another drive wait that long, and two call sites must stay alike.
- **KF-11 (the listing is the job's).** The copy plans from `<job>\files.json`, not from a new walk of the disc. A file
  whose copied bytes differ from the listed size fails the copy. If wrong: none known. PF-4 adds that a file longer
  than listed is not read to its end.
- **KF-12 (names).** A menu file path is refused when a part of it is empty, `.` or `..`, holds one of
  `\ : * ? " < > |` or a control character, ends in a space or a dot, or when the whole path is over 150 bytes (the 13
  discs' longest is 65; with 150 a kept file's full path stays under Windows' 260 in the default data folder). One
  refused path means nothing is kept. If wrong: a disc with such a name in a menu folder gets no map. Amended by KF-E2:
  a part that is a Windows device name is refused too.
- **KF-13 (one note).** `menu_files_not_kept`, with the sentence as its detail, for "over the cap" and "could not be
  kept". No note when files were kept, when the disc has no Java menu, or when the copy was stopped by a cancel or a
  removed disc. A later pass that keeps the files takes the note away. If wrong: a user with the mode on and a disc
  without a Java menu sees the reason only in `job.log`. Amended by KF-E6: a disc without a Java menu takes a stale
  note away. The plan's table of sentences and notes is amended by KF-E6 in that one row.
- **KF-14 (cancel).** The new job's recording thread gets the worker's cancel token, and only the menu copy reads it.
  If wrong: a cancel during the recording itself still waits for it, as today.
- **KF-15 (a developer command).** `lazymkv-dev menu keep ROOT --out DIR` runs the same function on any folder or
  drive. If wrong: one more verb; it is what the kept-set check and the real disc use.
- **KF-16 (the design comes along).** The branch is `main` with the design document's commit merged in, so the pull
  request that builds step 3 also brings the approved design to `main`. If wrong: the design becomes public with this
  pull request; the step 1 and step 2 plans and results stay on their local branches.
- **KF-17 (the notes file).** `docs/menu-agent/step-3-keep-menu-files.md`, in the form phase 3's notes have. If wrong:
  a new docs folder. Where the plan wrote it in the tasks was amended by PF-7: the file is written whole at the end,
  not half in Task 7.

### The execution rulings

Made in the order below. PF-1 to PF-6 came from the pre-flight scan of the plan, before any code. PF-7 was made after
the first reviews, with the rulings around it.

- **PF-1 (one size formatter).** `crates/tools/src/menu_files.rs` also exports `pub fn size_text(bytes: u64) -> String`
  ("13.0 MiB", MiB with one decimal), used by the engine and the developer command. Why: one formatter instead of two
  copies. If wrong: one more public function in tools.
- **PF-2 (the restart test that must run everywhere).** The test that a restart keeps the files "a first pass could
  not" makes its first pass fail by the cap (the jar 600 MiB by `set_len`), shrinks the jar before the restart, and so
  runs on all three systems; the unreadable-file test stays `cfg(unix)`. Why: the restart writes a new `files.json`,
  and the fingerprint reads only the clips' sizes. If wrong: the restart path's "note taken away" is tested for the cap
  only.
- **PF-3 (K4 is read as "for a reason this plan does not name").** The plan's early stop K4 forbids changing a test for
  any reason but the new key or note; the plan itself mandates the new verb in the developer command's usage line and
  invalid-choice line, so two existing tests change for it. If wrong: none, it is the plan's own step.
- **PF-4 (a file longer than listed is not read to its end).** The copy stops reading as soon as it has read more than
  the listed size and fails with `<path> is longer than the <m> bytes the disc listed`; a shorter file keeps the plan's
  sentence with both numbers. Why: a padded or swapped file must not be copied past its listed size. If wrong: a
  second sentence for one failure.
- **PF-5 (the settings test is about the key).** If a bare settings file has problems of its own, the test asserts that
  the key adds none and a blank program adds exactly one, keyed `menu_agent_command`. If wrong: none. A bare file has
  none, so the plan's test was used as written.
- **PF-6 (`lazymkv-tools` is a plain dependency of `lazymkv-dev`).** It was optional (feature `ocr-trial`); the feature
  keeps only `dep:lazymkv-ocr`. `Cargo.lock` must not change by it, and it did not. If wrong: every dev build compiles
  tools.
- **KF-E2 (amends KF-12: Windows device names).** A menu file path is also refused when a part of it, cut at its first
  dot and without regard to case, is `CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9` or `LPT0` to `LPT9`. Why: on Windows
  such a name opens a device, not a file, for the read and for the copy. Found by the review of Task 2; Task 1 was
  reopened for it. If wrong: a disc with such a name in a menu folder gets no map.
- **KF-E3 (amends KF-9: the order of the copy's first steps).** `keep_menu_files` removes a leftover temporary folder
  first and only then answers `AlreadyKept`; the engine's own removal went. Why: the plan's order answered
  `AlreadyKept` before it looked at a leftover, so a restart test and KF-9 could not both hold; one place for every
  caller. If wrong: none known.
- **KF-E5 (amends KF-E3).** When `menu-files` is a whole folder, a leftover that cannot be removed does not change the
  answer: `AlreadyKept`; the leftover stays for the next pass. Why: the note would otherwise say something false. If
  wrong: a leftover that never goes away is never reported. KF-E5 and KF-E6 were made together, after the review of
  Task 5.
- **KF-E6 (amends KF-13 and the plan's table).** `NoJavaMenu` takes the note away; the line is unchanged. Why: with no
  Java menu nothing is missing, and a note from an earlier pass would be stale. If wrong: none known.
- **PF-7 (the notes file is written whole at the end).** Task 7 is the command only; this file is written from the plan
  and the build's own working record (not committed) after the build. Why: the rulings changed during the build. If
  wrong: the notes get one review instead of two.
- **KF-E4 (a disc pulled during the copy stands as a known limit).** The note is true: nothing was kept. A second try
  at `Fingerprinted` would be a new action, which KF-10 rules out. If wrong: a job whose disc was pulled in those
  seconds gets no map although the disc came back. See "Known limits".
- **KF-E1 (no clippy run).** Neither toolchain on the Mac has clippy or rustfmt, CI's workflows run neither, and the
  owner's yes for a download names only the toolchain and the lock's crates. The plan's Task 9 step 1 line "clippy ...
  as CI runs it" was the planner's error: CI does not run it. If wrong: none for CI; lint-level remarks are left to
  review by reading. (This amends the plan's Task 9, step 1.)
- **KF-E7 (the final rename is tried again while Windows holds the folder).** The final rename is tried again while
  Windows answers os error 5, 32 or 33, every 100 ms for at most 5 s (50 tries), asking for a stop between tries; on
  other systems one try. Why: a folder cannot be renamed on Windows while a scanner holds one of its just-written
  files; the same lesson as the engine's file replace. If wrong: a rename refused for a real permission problem delays
  the job by 5 s before the same note; a holder that stays longer than 5 s still gives the note; the real refusal is
  first met on Windows by CI and by the real-disc run, here only the loop is tested with a stand-in. Made by the
  whole-branch review.
- **KF-E8 (a refused file name is written escaped).** A refused file name is written in Rust's debug form: in quotes,
  with control characters, `\` and `"` escaped. Why: the rule refuses exactly the names that could break a log line.
  If wrong: none known. The plan shows the sentence without the quotes. Made by the whole-branch review.
- **KF-E9 (the over-cap tests leave nothing large behind).** The tools over-cap test uses a small cap and no large
  file. The developer command's over-cap test and the engine's whole-job tests keep their 600 MiB file, because their
  folders are removed when the test ends, also when it fails. Why: 600 MiB left behind each run is real space on NTFS.
  If wrong: none. Made by the whole-branch review.
- **T10-1 (the real disc's tool is built without a download on the mini PC).** The mini PC has toolchain 1.100.0, not
  the pinned 1.100.1, and its cargo cache lacks the lock's three newer crates. The lock's crates were copied from the
  Mac's cache (`cargo vendor --locked --offline`) and sent along inside the build folder, and the tool was built there
  with `cargo +1.100.0 build -p lazymkv-dev --locked --offline`. Why: the owner's yes names a build in a folder of its
  own, and a download there would have been a new question. If wrong: the measured tool was built by 1.100.0, a patch
  release behind the pin; what was measured is disc reads.

The engine task made decisions of its own. One matters here:

- **Engine decision 2 (a posted note change checks the pass's cancel token again when the owner applies it).** The
  engine checks the token before it posts a note change, but that is a check and not a lock: the owner can cancel after
  the check and before the post, and a stale pass's `StepDone` can be handled while another pass of the same job runs.
  So the posted edit carries a clone of the pass's token and does nothing when the token is cancelled at the moment it
  is applied. A token is never lowered and every pass has its own, so a stale edit changes nothing wherever it ends up,
  and the later pass in `Detected` sets or removes the note afresh. The task's review checked it against every place
  the owner cancels a token and judged it correct and sufficient. If wrong: none found; a cancelled pass's edits are
  dropped by design already (R22.11).

## The new sentences

Each is copied from the code at `82f32d7`; `{...}` names the value the code puts there. Sizes are MiB with one decimal
(`size_text`).

The lines of `job.log` (`crates/engine/src/menu_keep.rs`):

1. `menu files: kept {n} files, {size}`
2. `menu files: already kept`
3. `menu files: none kept, the disc has no Java menu`
4. `menu files: the copy was stopped`
5. also the note's detail: `the disc's menu files are {size} in {n} files, over the cap of 512 MiB or 4096 files, so
   none was kept and agent mode has nothing to read for this job`
6. also the note's detail: `the disc's menu files could not be kept ({reason}), so agent mode has nothing to read for
   this job`

The reasons that sentence 6 can carry (`crates/tools/src/menu_files.rs` and `menu_keep.rs`):

7. `a file name the job does not copy: "{path}"` (the path in quotes, with control characters, `\` and `"` escaped,
   KF-E8)
8. `{path} is {n} bytes, the disc listed {m}`
9. `{path} is longer than the {m} bytes the disc listed`
10. `{path}: {the system's error}`
11. `menu-files is not a folder`
12. `menu-files.lazymkv-new: {the system's error}` (the leftover could not be removed, or the temporary folder could not
    be made), and `menu-files: {the system's error}` (the last rename, or looking at the folder)
13. `files.json: {error}`, and `files.json: {path} has the negative size {n}`
14. `it panicked: {text}`
15. `the copy took longer than 120 s`

The setting (`crates/core/src/settings.rs`):

16. `menu_agent_command is set but its first item, the program, is empty` (a settings problem keyed
    `menu_agent_command`)

The developer command (`crates/dev/src/cmd/menu.rs`):

17. `kept {n} files, {size}, in {s} s`
18. `already kept`
19. `none kept: the disc has no Java menu`
20. `none kept: over the cap ({size} in {n} files)`
21. `none kept: {reason}`, with the reasons of sentences 7 to 15 that the copy can give; `none kept: the copy was
    stopped` is in the code but cannot come, since the command's stop never stops

The usage line is `usage: lazymkv-dev menu keep [-h] ROOT --out DIR`. A missing argument or a missing value prints
that usage line, then `lazymkv-dev menu keep: error: <message>`, such as `the following arguments are required: ROOT,
--out`. An extra positional argument prints the menu's own usage line, then `lazymkv-dev menu: error: unrecognized
arguments: ...`.

## What was measured

**The 13 mapped discs** need 43 to 309 menu files and 4.3 to 13.0 MiB each (296 `JAR`, 120 `BDJO`, 1,456 `CLIPINF`,
11 `AUXDATA` and 102 `CERTIFICATE` files in all). The deepest path has 5 parts, the longest 65 characters, and no name
leaves ASCII. The crawler design measured 0.5 to 130 MB over the 31 captured Java discs, one disc with 2.1 GB of
padding in its Java folder. Phase 3's whole-disc copy met a disc that lists two Java files of about 1 GB.

**The kept set is enough to run the menu (the proof).** For each of the 13 discs a tree was built from only what a job
would hold (the files `is_nav_file` keeps today, the five folders, and empty stand-ins of the clips' sizes from the
listing), and the Mac's map was replayed on it in the spike's sandbox (the macOS sandbox the earlier trial steps ran a
disc's Java in), one run an entry. The trees leave out what the Mac's working copies have beyond that: `BDMV\BACKUP`
(2,666 files in all) and the `BDMV\META` files that are not `DL\*.xml`. There are 13 discs and 317 entries (13 plain
Plays and 304 choices). The first disc, disc-08, gave the map's effect on 7 of 7 entries; its tree held 86 menu files,
23 navigation files and 60 stand-ins, and left out 84 files under `BDMV\BACKUP` and 2 under `BDMV\META`. At the time of
writing 9 discs (152 entries) had finished and every entry agreed with its map; the other 4 discs (165 entries) were
still running. An entry that differs or has no effect would be the plan's stop K1.

**The built tool keeps those files (Task 8).** `lazymkv-dev menu keep` ran on the Mac's 13 working copies at `0537d4a`:
13 of 13 print `kept`, with 43 to 309 files, 4.3 to 13.0 MiB, and 0.1 to 1.1 seconds each, from a solid-state disk,
which says nothing about a disc drive. For each disc the kept paths and their SHA-256 are equal to the menu files the
proof's own rule picks from the working copy: 13 of 13 equal, with 0 missing, 0 extra and 0 differing, and no macOS
metadata file kept. So the proof's replays hold for what the Rust code keeps.

**The copy from a real drive (Task 10).** On 2026-12-10 the tool was built from `044a35c` on the mini PC, the Windows
machine the engine runs on (T10-1 says how), and `lazymkv-dev menu keep D:\ --out <a new folder>` was run on the
acceptance disc in its drive. The disc is disc-09 of the 13, the one with the most menu files.

| Run | The tool's line | The whole command |
|---|---|---|
| First read of the disc | `kept 309 files, 7.0 MiB, in 8.4 s` | 14.7 s |
| Second read, straight after, into a second folder (the system's cache) | `kept 309 files, 7.0 MiB, in 1.7 s` | 1.7 s |
| Again into the first folder | `already kept` | 0.1 s |

The first read is the number: 8.4 seconds for the copy, about 27 ms a file. The other 6.3 seconds of the first command
are the listing of the disc, which a job makes anyway for its recording. 8.4 seconds is under the plan's line of 30
seconds for a finding, and 7 percent of the 120-second cap. Both folders held 309 files and 7,335,524 bytes, and no
temporary folder was left. The 309 kept files are equal in path and SHA-256 to the menu files of the Mac's working copy
of the same disc, so that disc's replays in the proof hold for what a job keeps from the real disc. This was also the
first run of the copy on Windows: the rename gave the folder its name each time (whether a second try was needed is
not shown). Before the run the mini PC had 52.8 GiB free, no pending restart, and no rip, transcode or build running;
afterwards the build folder and the output folder were removed and 52.8 GiB were free again. One disc and one drive:
the number says nothing about a scratched disc or another drive.

## Known limits

- **The caps are constants** (KF-5): 512 MiB, 4,096 files, 120 seconds.
- **No free-space check** (KF-6).
- **Kept files are never deleted by this step** (KF-7).
- **The tuning share's copy leaves them out** (KF-8).
- **A disc pulled during the copy** (KF-E4). If the read error is handled before the removal, the job reaches
  `Fingerprinted` with the note naming the system's error. A re-insert resumes at `Fingerprinted`, so the copy is not
  tried again and the note stays. The job is never failed or held by it. KF-13's "a removed disc gives no note" holds
  only when the removal is handled first. Before the owner has handled the removal, the copy stops at its next check
  with `menu files: the copy was stopped` and no note.
- **A read the system blocks on is not cut short by the 120 seconds.** The time is checked before each file and after
  every chunk of 1 MiB, not inside a read.
- **The copy's seconds on a real drive are measured on one disc and one drive only**: 8.4 seconds for 309 files (Task
  10).
- **The tests have not run on Windows or Linux yet.** On Windows only the developer command has run, on the real
  disc. The three-system CI runs after a push. No linter ran (KF-E1).
- **The file cap of 4,096 sits close to the time cap on a disc drive.** At the measured 27 ms a file, 4,096 small
  files would take about 111 of the 120 seconds, so a very large menu on a slower drive or disc gets the "took longer
  than 120 s" note, not the cap's sentence. The 13 measured discs need at most 309 files. (The whole-branch review,
  before the measurement, judged that the file cap could not be reached at all.)
- **The mode is read from the job's own copy of the settings**, taken when the job was made. Switching
  `menu_agent_command` on later keeps nothing for a job that already exists, and a restarted job uses its own stored
  setting (the design's AD-17 names this cost).
- **`lazymkv-dev menu keep --out DIR` does not look at `DIR` before it answers** "no Java menu" or "over the cap", so
  with a missing `DIR` those two answers are still given; only a real copy fails.
- **Two passes of one job can meet on the temporary folder** after a very quick re-insert. The likely result is a "could
  not be kept" note. The recording has the same exposure today (from the review of Task 5).
- **The device-name rule does not catch a name with a space before its dot or a superscript digit**, such as `con .jar`
  or `COM` followed by a superscript one. Windows may treat both as devices (from the re-review of Task 1).
- **A blank program is a settings problem like any other.** A settings file whose `menu_agent_command` has an empty
  first item has the problem in sentence 16, and while the settings have a problem no job starts (the engine's log says
  so, as for every settings problem). `settings set` refuses to write such a value.
- **One test skips when run as root.** The unreadable-file whole-job test cannot make its failure there (engine
  decision 8). CI runners are not root.

## Task by task

Commits are by short hash. The plan commit `3d3dee6` is the base. Every commit is signed and none was amended.

- **Task 0, start.** The build's working record, cargo (toolchain 1.100.1), the baseline (see "Tests"). No commit.
- **Task 1, the rule.** In `lazymkv-core`'s `snapshot.rs`: the three constants, `is_menu_file`, `MenuFilesPlan` and
  `menu_files_plan` (KF-3, KF-4, KF-5, KF-12). Reopened for KF-E2, which also pinned the 150 and 151 bytes boundary and
  a strange name outside the menu folders. Commits `077cfac`, `26016c2`.
- **Task 2, the copy.** In `lazymkv-tools`: `keep_menu_files`, `MenuFilesKept`, `Stop`, the two folder names,
  `size_text` (PF-1) and PF-4's early stop. The review found a job folder recreated by the copy and a read-only test
  that could not fail; both fixed. Commits `0538fa6`, `da99814`.
- **Task 3, the setting.** `menu_agent_command` with its default, its one problem, the eight characterisation files
  (one line each) and one row in spec 14's table. Commit `984936f`.
- **Task 4, the note.** `Note::MenuFilesNotKept`, the last variant and the last of `Note::ALL` (now 17). Commit
  `f19d93b`.
- **Task 5, the engine.** `menu_keep.rs` (the report, `keep_for_job`, `hand_over`, `apply_note`), the two call sites,
  18 unit tests and 7 whole-job tests. Then KF-E3 (moved the leftover's removal into the copy), KF-E5 and KF-E6.
  Commits `74086b4`, `eba73c1`, `6d2ae76`, `1d5c49c`, `0537d4a`.
- **Task 6, the mirror.** `refresh_skips` in `tuning.rs` also skips `menu-files` and `menu-files.lazymkv-new`; one
  test; and the phase 2 engine design's parts 7.1 and 7.5 (see "The documents changed"). Commit `1d59afc`.
- **Task 7, the command.** `lazymkv-dev menu keep`, with usage, help and six tests; `lazymkv-tools` as a plain
  dependency (PF-6). Commit `9c92729`.
- **Task 8, the kept-set check.** Private, on the Mac's 13 working copies (see "What was measured"). No commit.
- **Task 9, the whole-branch review.** See "The whole-branch review". Its three fixes are the commits `abfcfb0`
  (KF-E7), `917a606` (KF-E8) and `82f32d7` (KF-E9). These notes are the commit `098f857`, which also brings two lines up
  to date: the usage lines in `docs/menu-maps/format.md` and the tree caption of part 7.5 of the phase 2 engine design
  (both under "The documents changed"). The notes' corrections after the review are `3c563cc` and the commit after it.
- **Task 10, one real disc.** Run on 2026-12-10 on the mini PC with the owner's yes (see "What was measured" and
  T10-1). The commit `docs: the menu files' copy on one real disc` adds the numbers here.

`6d2ae76` only wraps a doc comment of `eba73c1` within 120 columns, because a commit may not be amended. Squash at merge
if one commit is wanted.

### The documents changed

- `docs/menu-maps/format.md`: the usage lines of `lazymkv-dev menu` now name the fifth verb `keep`, and one sentence
  says what it is and points here.
- `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`, part 7.1: a line for `menu-files\` in the job folder's
  tree and a row for it in the table of files (Task 6, `1d59afc`). Part 7.5: a new sentence under the tuning share's
  tree saying that the copy of the job folder leaves `menu-files\` out (Task 6, `1d59afc`), and the tree's caption for
  the recordings folder now says that the copy is of the job folder "without menu-files" (the notes' commit).
- `docs/superpowers/specs/2026-10-04-lazymkv-design.md`, spec 14's table: one row for the new key (Task 3).

## Deferred minor findings

The tasks' reviews called these minor and the build left them. Findings that a later commit dealt with (KF-E2,
KF-E5, KF-E6, the 150 and 151 boundary, the strange name outside the menu folders, the two documents above) are left
out.

Task 1:
- No test that `Refused` names the first bad file and wins over `OverCap`.
- No test of an upper-case `.BDJO` name alone.
- `has_java_menu` repeats the upper-case prefix idiom, and menu files are cloned before the refusal and cap checks.
- `con .jar` and `COM` with a superscript digit are not refused (see "Known limits").

Task 2:
- `a_file_far_longer_than_listed_is_not_read_to_its_end` has a check that cannot fail; the `Endless` test is the proof.
- A read that returns `Interrupted` fails the copy instead of being tried again.
- A leftover temporary folder that is a directory link is not removable on Windows.
- An empty `menu-files` made by someone else between step 1 and the rename is replaced.
- Folders and the rename are not flushed; names that differ only in case fail with a plain reason; no test pins "a
  link named menu-files is not a folder"; the private enum `Interrupted` reads like the I/O error kind.
- The read-only test's guard does not restore modes under the job folder's copies.

Task 3:
- The new test does not pin the problem's message text.
- A needless `.to_string()` on the message literal.

Task 4:
- The doc comment above `Note::ALL` does not mention agent mode.

Task 5:
- Two passes of one job can race on the temporary folder after a quick re-insert (see "Known limits").
- No test of a missing `files.json`, of a caught panic, or of `OutOfTime` through `keep_for_job`.
- On NTFS `set_len(600 MiB)` sets real space aside (about 1.2 GiB for two tests at once).
- `MenuKeeping`'s fields are `pub` in a `pub(crate)` struct. They stay: the module's other struct, `Arrival`, has `pub`
  fields.
- With a failed removal and a `menu-files` that is not a folder, the reason names the leftover.

Task 6:
- `refresh_skips`' comment does not say the skip holds at any depth.

Task 7:
- No test of the `Failed` line's text.
- `dir.unwrap_or_default()` after a guard.
- The module doc comment's line break.
- The seconds are measured around `keep_menu_files` only, not the listing.

Whole-branch review:
- No test fails if a new job's copy were handed a fresh cancel token instead of the worker's; an engine stop or a
  removed disc would then wait up to 120 s for the copy.
- At 512 MiB plus one byte the cap's sentence reads "512.0 MiB ... over the cap of 512 MiB".
- The rename's retry (KF-E7) is not also applied to removing the temporary folder after a failure; a leftover is
  removed by the next pass.
- On Windows a rename that is refused because `menu-files` appeared in the meantime (a second pass of the same job)
  also counts as held, so it waits the 5 s before the same "could not be kept" answer.
- The test of "held" itself (the three Windows error codes and the check for Windows) has no test of its own; the
  loop's tests pass their own stand-in for it.

## The whole-branch review

After the seven code tasks the branch was read once more as one piece, `3d3dee6` to `098f857` (14 commits): once for
the code and its tests, once for the documents against the code. Then one round of fixes, and one review of those.

**The code: nothing critical.** What the review checked and found right:

- **Mode off is today.** With `menu_agent_command` empty nothing is read, no file is made, no line is logged and no
  note change is posted. The only difference from `main` is the new key in serialised settings.
- **The two call sites agree.** Both copy only after a recording that was written and whose fingerprint matched, both
  use the job's own settings and the pass's cancel token, and both hand the result over through one function.
- **A stale pass changes nothing.** Every place where the engine starts a new pass of a job cancels the old pass's
  token, so engine decision 2 holds.
- **The pieces fit.** The engine and the developer command plan from the same kind of listing. Nothing in the engine
  deletes a job folder, so the copy cannot make part of one again. No test sleeps.

**One important finding, fixed.** The folder's rename was tried once. On Windows a scanner that holds a just-written
file makes that rename fail, and the job would get a "could not be kept" note for a good copy. Fixed by KF-E7
(`abfcfb0`).

**Minor findings.** Fixed: a refused file name reached the log unescaped (KF-E8, `917a606`); one test left a 600 MiB
file behind each run (KF-E9, `82f32d7`). Left, and listed under "Deferred minor findings": the missing test of a new
job's cancel wiring, the cap's sentence at its boundary, and the cleanup after a failed rename. The review also went
through the tasks' deferred findings: none has to be fixed before a push, the rest may wait or are not worth doing.

**The documents.** Every quoted sentence, constant, commit and ruling in these notes agreed with the code, the plan and
the build's working record. Corrected in `3c563cc`: the description of the developer command's usage errors, the list
of changed documents, three known limits that were missing, and wording.

**The review of the fixes.** The three code fixes do what their rulings say, and the review found no new critical or
important problem in the code. It found one mistake the round of fixes had made in these notes: the sentence that a
job holds the disc phase's token during the copy had been taken out on a wrong reading of the code. It is back, in
"The folder" and at KF-10, in the commit after `3c563cc`. That commit also wrote this section and "Tests", and had no
review of its own. Two more minor points from this review are in the deferred list (the 5 s wait when `menu-files`
appeared in the meantime, and the untested check for "held").

**What the review set aside**, as outside the plan: a read the system blocks on (a known limit), a disc pulled during
the copy (KF-E4), paths near Windows' length limit (about 236 characters at most in the default data folder), and how
the step behaves on Windows, which only CI and the real disc can show.

## Tests

All runs are on the Mac, with CI's command for it: `cargo test --workspace --exclude lazymkv-ocr --locked --offline
--no-fail-fast -- --skip real_mkvmerge`. No test has run on Windows or Linux; CI runs there after a push.

| When | Commit | Test binaries | Passed | Failed | Ignored |
|---|---|---|---|---|---|
| Before the build (the baseline) | `3d3dee6` | 64 | 4308 | 0 | 5 |
| After the seven tasks | `0537d4a` | 65 | 4367 | 0 | 5 |
| After the whole-branch review's fixes | `3c563cc` | 65 | 4373 | 0 | 5 |

So the build adds 65 tests and one test binary (`engine_menu_files`, the 7 whole-job tests). No run gave a warning.
The main groups of new tests: the rule in `lazymkv-core`'s `snapshot.rs`; 23 tests of the copy in `menu_files.rs`; 18
unit tests in `menu_keep.rs`; the 7 whole-job tests; 6 tests of the developer command. `Cargo.lock`, `crates/capture`,
`core/src/job.rs` and `tools/src/snapshot.rs` are unchanged against `3d3dee6`.
