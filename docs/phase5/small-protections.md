# Phase 5a, PU-10: the small protections

These are the notes of the installer's first pull request, built on the branch `claude/blissful-dirac-56c971`. The plan
is `docs/superpowers/plans/2026-12-29-installer-pr1-small-protections.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 6.1, 6.3 and 6.4. The owner approved both
on 2026-12-29, the plan with its two recommended answers. The rest of PU-10 comes with the installer's other pull
requests.

"The data folder" is `C:\ProgramData\lazymkv`, or the folder that `--data` names.

## What was built

| Part | Where | What it does |
|---|---|---|
| The rule about folders | `own_folder` in `crates/core/src/settings.rs`; lazymkv's own folders in `crates/engine/src/own_folders.rs`, kept in `Store::own` | Says by name whether a folder lies in one of lazymkv's own folders or holds one |
| The real place | `refused_by_place` in `crates/engine/src/check_value.rs` | Sees through a junction, a short name and a `subst` drive, for a folder that is only tried |
| The logs' limits | `append_rotated` in `crates/platform/src/lib.rs`; `store.rs`; `crates/app-model/src/log.rs` | `engine.log`, `app.log` and `job.log` stop growing |
| The backup | `crates/engine/src/backup.rs`, over the tar writer in `crates/core/src/ustar.rs` | Keeps the settings and records before a new version's first start |

### Folders that are refused

`staging_root`, `movies_root`, `tv_root` and `tuning_root` may not be one of these folders, lie in one or hold one:

| lazymkv's own | Which folder that is |
|---|---|
| the program's folder | the one above `bin`, with all that is in it. An engine that is in no `bin`, such as a developer's build, has only the folder it is in. So has one whose `bin` is at the top of a drive or a share (SP-E2) |
| the data folder | as above |
| the desktop app's folder | `C:\ProgramData\lazymkv-app`, whatever `--data` says |

So `C:\` and `C:\Program Files` are refused too. Before names are compared, `.` and `..` are worked out, dots and spaces
at the end of a name are dropped, and `\\?\` at the start is taken off. Upper and lower case of A to Z are the same. A
name that only begins like lazymkv's, such as `C:\ProgramData\lazymkv-films`, is fine.

| Where the rule is asked | How | When a folder is refused |
|---|---|---|
| `check_value` | by name, then by its real place | the word `inside_lazymkv` or `holds_lazymkv` |
| `make_folder` | by name | the same two words, and nothing is made |
| `settings_set` | by name | `settings_set refused: <n> problems`, and nothing is written. The rule is asked only when the other rules find nothing (SP-R6) |
| `settings.json`, each time it is read for a disc or a snapshot | by name | no disc starts, and the reason names the folder. A job in work goes on with its own settings |
| the approval of a held job that takes the library folder it had none of | by name | the approval is refused, and nothing changes (SP-R7) |
| the self-test's rows of the four folders | by name, before anything else | the row has one of the two words and fails, and the folder is not touched (SP-E6) |
| the look at the folders after each start | the self-test's rows of `movies_root`, `tv_root` and `staging_root` | the one message about folders that lazymkv can't use names it, with the word's sentence |

`holds_lazymkv` is new. Its sentence is "lazymkv itself is inside this folder. Please choose another one."

### The logs

| File | Limit | Then |
|---|---|---|
| `engine.log` | 10,000,000 bytes | it becomes `engine.previous.log`, in place of the older one, and a new one begins |
| `app.log` | 2,000,000 bytes | the same with `app.previous.log`, which each start of the app replaces too |
| `job.log` of one job | 5,000,000 bytes | its last line is "This log has reached its limit of 5 MB. Nothing more is written here." One that was over the limit before this version gets no such line |

The size is looked at before a line is added, so a file can be one line over its limit. If the file can't be renamed at
that moment, the line is added all the same, and the next line tries again.

### The backup

- **When.** `last-version.txt` in the data folder names the version that used the folder last. When the engine that
  starts has another number, it makes the backup before it writes anything else there. Then it writes its own number
  into the file. A missing file counts as `0.0.0` and always means a backup, if there is anything to keep.
- **What.** `settings.json`, `drives.json`, `folders.json`, the `.json` files in `remembered\` and `sessions\`, and of
  each job `settings.json`, `state.json`, `transitions.jsonl`, `review.json` and `review-labels.json`. Since the second
  pull request also `kept-answers.json` (`stopping-and-coming-back.md`).
- **What not.** The recordings, the logs, the copies of TMDb's and TheDiscDB's answers, and the passwords, which are in
  no file. A job's `folder.json` is not in it either: a folder that a person picked is also in `review.json` and, once
  the film or show is filed, in `folders.json`, as is one that was found by its ID. Any other is looked up again.
- **Where.** `backups\<version>-<yyyy-MM-dd>-<HHmmss>.tar`, with the PC's own time. The version is the one that the
  records come from, not the new one. `engine.log` names the file right after `engine started`.
- **How many.** Three: the one just made and the newest two others by the date in the name. A file with another kind of
  name in `backups\` is never touched.
- **If it fails,** the engine does not start and changes no record. The reason stands in `start-refused.json`: "the
  settings and records could not be backed up before the first start of version 0.2.0, and nothing was changed", then
  the file and Windows' own words. When only `last-version.txt` can't be written, it is the same with "the version could
  not be noted" at the start, and the new backup is taken away again.
- **If it keeps failing,** free some room on the drive when the reason says that it is full. Or start without a backup:
  write the new version's number, which the reason names, into `last-version.txt`, the way step 3 below writes the old
  one and in the same kind of PowerShell. There is then no copy of the old version's records.
- **A record that can't be read** is left out and named in `engine.log`, and the engine starts (the owner's first
  answer).
- **A file that another program holds,** as a virus scanner does for a moment, is waited for on Windows: up to two
  seconds to write the backup, two to write `last-version.txt`, and two for all files together that are read (SP-E7).
  After that a record counts as one that can't be read.
- **A half-written backup** that a crash left, with `.lazymkv-tmp` at the end of its name, is deleted before the new one
  is written, which can need its room.

Until release 0.1 every build is version `0.0.0`. So the first start of this build makes one backup, and the builds
after it make none.

## Who may change lazymkv's own folders

Added on 2026-12-30 by a pull request of its own. The design is
`docs/superpowers/specs/2026-12-30-folder-safety-design.md`, and FS-1 to FS-7 are its rulings.

The engine and the app run with administrator rights and trust what is in their folders. So only Administrators and
Windows itself (SYSTEM) may change the data folder, the app's folder and what is in them, at any depth. Every other
account may read and run, and no more. This is checked at each start, by `setup check` and by `setup undo`, together
with the owner and with links. The rule is `list_fault` in `crates/platform/src/security.rs`.

A folder that fails is refused, and nothing in it is repaired: rights that are set right now do not show whether
something was changed before.

| Who refuses | What you see |
|---|---|
| The engine | It does not start. The desktop app's page says why, and what to do |
| The desktop app, its own folder | It says so once, and works without a log |
| Setup | It changes nothing, and the old version goes on running |
| The removal | The folder stays whole and is named |

**What to do:** rename the folder and start lazymkv again. It makes a new one. A new data folder is without your
settings and your list of discs. A new folder of the app is only without its log and the zoom you set.

**To keep what was in it,** and only when you know the files: rename the folder, start lazymkv once, stop it, and
**copy** the files into the new folder as an administrator. A copy gets the new folder's rights. A file that you move
there keeps its old ones, and lazymkv then refuses the folder and names the file.

A folder that you make by hand in `C:\ProgramData` is refused, since Windows lets others write there. Let lazymkv make
it.

What this check does not see: it goes by the rights of the moment. A folder that a version before this one took over
passes. With `--data` the folders above the named one are not looked at.

## Putting a backup back by hand

There is no command for it (IC-11). In this example version `0.2.0` runs, and you go back to `0.1.0`. Use a Windows
PowerShell that was opened with "Run as administrator", since the engine refuses a data folder with a file in it that an
ordinary account owns or may change. Start in the `bin` folder of the version that runs now.

```powershell
# 1. Stop the engine. It refuses while a step runs. Go on when the second line shows nothing, which can take a minute.
.\lazymkvctl.exe stop
Get-Process lazymkv-engine -ErrorAction SilentlyContinue

# 2. Unpack the backup into the data folder.
cd C:\ProgramData\lazymkv
dir backups
& "$env:SystemRoot\System32\tar.exe" -xf backups\0.1.0-2027-01-10-201500.tar

# 3. Say which version used the folder last.
Set-Content last-version.txt '0.1.0'
```

4. Start the older version. If Setup installed lazymkv: remove it, answer "No" to the question about your settings, and
   run the older version's Setup file. The older version's Setup refuses without step 3 ("lazymkv 0.2.0 was here before.
   This is 0.1.0, and it may not be able to read your settings."). From the zip: start `lazymkv-engine.exe` in that
   version's `bin` folder. This way back has not been tried with Setup.

Good to know:

- **`tar` by its full name.** Another program's `tar` can come first, and it takes `C:` for a computer.
- **Step 3 is needed.** Without it the older version makes a backup of its own records under the newer version's number.
  Do not write the file with `>`: Windows PowerShell then uses a form that lazymkv can't read.
- **Today's records are replaced** and are then in no backup. If you may want them back, copy the data folder first.
- **A job that has gone on since the backup** is back at the step it had then, since the engine goes by `state.json`.
- **A job that was filed since the backup** goes back to its old step too, while its rip may be deleted already. Then it
  can't be filed again: you can only discard it or rip the disc again.
- **What the backup does not hold stays as it is,** also the jobs, sessions and remembered decisions made since. If the
  older version can't read the `state.json` of one of those jobs, it leaves the job alone and says so in `engine.log`.
- **A job's own settings.** If the older version can't read the `settings.json` of a job made since, because a key in it
  is new, it goes on with that job under the engine's settings. Nothing says so.

The tests unpack a backup with the system's own `tar` into an empty folder, and on Windows also into a data folder,
which the engine then still accepts. The whole way back has not been tried.

## Rulings

SP-R1 to SP-R14 stand in the plan. These were made while it was built, and the owner has not ruled on them yet.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SP-E1 | A path from the root without a drive, such as `/ProgramData/lazymkv/films`, is not known by its name, since it does not say which drive it means. `check_value` finds it by its real place. | One that is saved without a try gets past. |
| SP-E2 | When `bin` is at the top of a drive or a share, `bin` itself is the program's folder (this amends SP-R1). Otherwise every folder of that drive would be refused. | What lies beside `bin` there, such as `resources`, is not guarded. |
| SP-E3 | While a refused folder stands in the settings, a job's own disc that is put back in waits too, as with every other problem of the settings. The settings were always asked before the job is looked up. | Nothing is lost. The disc goes on once the folder is changed. |
| SP-E4 | The backup just made always stays and counts as one of the three, even when its date is not the newest (this amends SP-R13). Otherwise a PC whose clock was set back would delete the copy it has just made. | An older copy with a later date goes in its place. |
| SP-E5 | A job's `remembered.json` and `sessions.json` are not in the backup, as in the design's list. They are the job's own copies of what its plan was given. The step that plans the job makes them afresh from `remembered\` and `sessions\`, which are in the backup, and unpacking leaves in place those that are there. | A job that is set back to a later step finds the copies of its last plan. When it was planned again since the backup, they can be newer than its step had, or gone. All are missing only if the backup is unpacked into an empty folder, and such a job goes on without them. |
| SP-E6 | The self-test asks the rule too, by name, for its four rows of folders. Otherwise the row of a saved folder that is refused said `ok` while no disc started, and the small file was written in lazymkv's own folder. Folders that lie in each other (`overlaps`) are not asked there, as before. | A row fails for a folder that opens. Its sentence says why. |
| SP-E7 | On Windows a start waits for a file that another program holds (errors 32 and 33, for a file that is written also 5): two seconds for each of the two it writes, and once two seconds for all it reads, `last-version.txt` among them. Otherwise a virus scanner that looks at a file for a moment kept the engine down until somebody started it again. | The first start of a new version takes up to about six seconds longer before it goes on or is refused, and any other start up to two, for `last-version.txt`. A record that is held for longer is left out of the backup and named in `engine.log`. |

## Known gaps

- **Saved without a try.** `settings_set`, `settings.json` and `make_folder` are judged by name only. A junction, a
  short name or a `subst` drive that leads into lazymkv's own folders gets past there, above all one written into
  `settings.json` by hand. The self-test goes by the name too, so it does not find it later. The set-up is to try each
  folder with `check_value` before it saves it.
- **By way of the network.** A mapped drive or a share that leads back to this PC is not seen, not by `check_value`
  either.
- **Three dots.** A name of three or more dots is dropped, while Windows takes it for a real name. After it a `..` takes
  one name too many away, as in `C:\Films\...\..`, so such a path can be judged wrongly.
- **Two refused folders** have to be changed in one `settings_set`. Until then every other change is refused too, as
  with every problem of the settings.
- **The settings are read last.** All reads of a backup share one wait of 2 seconds (SP-E7). When a record before them
  stays held for all of it, `settings.json` gets one try. If it is held at that moment too, the backup lacks it, and
  only `engine.log` says so.
- **A `last-version.txt` that stays held** for 2 seconds counts as one that can't be read. Then also a start of the same
  version makes a backup named `unknown`, or is refused if the file is still held when the version is noted. The next
  start works again once the file is free.

## What CI measured

**The check of the folders** (2026-12-30). Over 5,000 small files it takes 191 ms on GitHub's Windows computer. The calls
that it replaces took 240 ms, in turn with it in the same test (`the_look_is_timed_over_5000_files`, at 924b7499).

**A folder in use for months** (2026-12-30). A script that only reads went over the two folders of a real installation,
with some 4,650 files. By the rights and owners it read, the new check refuses none of them, and there was no link.

**The first pull request.**

Both Windows test jobs were green at 3ea52aa7, the commit that added the backup. Among the tests that passed there, and
that need Windows to say anything:

- Windows' own `tar` unpacks the backup.
- A list of the files in something that is a file, not a folder, gives Windows' error 267, and the backup names it.
- The reason of a failed backup stands in `start-refused.json`.
- `check_value` sees through a junction.
- A program whose `bin` is at the top of a drive claims only that `bin`.

The wait for a held file (SP-E7) came after that commit, and its test holds a real file on Windows. The full name of a
relative `--data` came after it too. CI only compiles it, and no test starts an engine with one. The numbers of the last
run are in the pull request's text (krcm0209/lazymkv#139).

## What the next pull requests take

Two things hold for all of them. The backup takes only what `backup.rs` names, so a new kind of record needs a line
there. And the test kit's data folder has a `last-version.txt` with today's number, so its engine makes a backup only
when a test writes another one.

| Pull request | What it takes from here |
|---|---|
| 2, stopping and coming back | A failed backup is a refused start with exit code 1, which the watcher does not try again. `backup::before_start` has to stay the first thing in `start_until` |
| 3, the version notice | `version-check.json` is new in the data folder. The backup does not take it, so an older version that is put back still knows what was told ([notes](version-notice.md)) |
| 4, the set-up commands | `last-version.txt` for `setup check`, so that it refuses an older Setup (IC-5). lazymkv's own folders, as `Store::own` has them, for Setup's check. `backups\`, `last-version.txt` and `engine.previous.log` for the list of what the engine writes |
| 5, the installer | CI's update writes an older number into `last-version.txt` and then looks for one backup (design, 9.1) |
| 6, the proof on one PC | First a look at that PC's settings: everything beside and below `bin` is lazymkv's own now, so a staging folder there stops each new disc. A `subst` drive and a mapped drive are tried there, which CI can't do |

The app's pages show `holds_lazymkv` through `check_text` without a change of their own. The page with the folders has
to send two changed folders in one `settings_set`.
