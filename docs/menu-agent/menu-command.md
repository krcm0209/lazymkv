# The agent's command, the runtime file and the layout

This document describes the part of agent mode that lets an agent program play a disc's menu without touching
anything else: the runtime file that tells lazymkv where the contained runtime is, the layout of the folders a session
uses, the one command `lazymkv-menu` that the agent runs, the state file that binds the command to one role, and the
three developer verbs `tree`, `replay` and `bind` of `lazymkv-dev menu`. A fourth verb, `run`, which starts the user's
agent program, is described under "The verb `menu run`"; after it come the runner `lazymkv-menu-run`, which the engine
starts for a rip job, and the fifth verb, `user-start`. It is written from the code of
`lazymkv-tools::menu_run` (`runtime.rs`, `places.rs`, `session.rs`, `rebuild.rs`, `setup.rs`, `launch.rs`,
`command.rs`, `replay.rs`, `tree.rs`) and the verbs in `crates/dev/src/cmd/menu_run.rs`; the verb `run` is written from
`lazymkv-tools::menu_agent` and `crates/dev/src/cmd/menu_agent.rs`. The notes of the pull request that built it are
`docs/menu-agent/step-4-session-tool.md`. The rulings named here (ST-n, Tn-n) are listed there with their costs. The
second form of the runtime file, and all that came with it, is step 3 of the menu runtime; its notes, with the rulings
MR3-n, are `docs/menu-agent/runtime-step-3-engine.md`. Every example below is made up.

## What the pieces are

- A **runtime** is a driver and the files it needs, which a launcher starts. The launcher contains the driver; the
  driver plays a disc's Java menu headlessly from a key script and writes a log and pictures. lazymkv knows a runtime
  only through its **runtime file**, which has two forms. The **first form** describes a user's own build, launcher
  included. The **second form** is the one for a release: the driver and the Java archives that lazymkv's CI builds,
  started by lazymkv's own launcher, `lazymkv-menu-launch`, on Windows only.
- The **menu work folder** belongs to the second form only. It holds the disc trees and the sessions, apart from the
  programs, and is called `WORK` below. It is not a role's work folder, which is the folder an agent writes in.
- A **session** is one script played once on one disc tree. It has a folder of its own.
- The **command** `lazymkv-menu` is the one program an agent is allowed to run. It plays or checks sessions of one job
  for one role and counts them.
- A **role** is `explorer` (writes scripts and plays them) or `checker` (runs a map's stored scripts by id and gets
  one picture of each back).

Nothing in this part, up to the verb `run`, starts an agent program. A session needs a launcher. The source of lazymkv's
own is in `crates/menu-launch`; the release package holds it and a runtime since step 4 of the menu runtime
(2026-12-28), and no release has been published yet. A runtime file of the first form names the launcher that its owner
put beside the driver. What an agent program is started with, and what its set-up must hold, is
`docs/menu-agent/agent-harness.md`.

## The runtime file

One JSON file (ST-6), a plain file with one link and at most 1 MiB. Its `form` says which of the two forms it has, and
is read before the other keys. Each form is read with exactly its own keys and no others.

### The first form

```json
{
 "form": "lazymkv menu runtime v1",
 "root": "/made-up/runtime-root",
 "launcher": "bin/launcher",
 "result": "last-line",
 "launcher_options": ["--mitigations"],
 "driver": "bin/driver",
 "files": {
  "bin/launcher": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "bin/driver": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
 }
}
```

- `form` is `lazymkv menu runtime v1` (`RUNTIME_FORM`).
- `root` is an absolute path, kept exactly as spelled. It is never canonicalized, because on Windows a canonical path
  carries a `\\?\` prefix that the launcher refuses. Every path given to the launcher is `root` joined with the
  platform's separator.
- `launcher` and `driver` are relative names: parts separated by `/`, each part a plain name (below). Both must be
  keys of `files`.
- `result` says how the launcher reports a session. Two words, no others:
  - `last-line`: the launcher prints a last line on standard output, `SBRUN rc=N cause=WORD left=N seconds=S`. `rc` is
    the result code, `cause` is one of `exit`, `time`, `write`, `memory`, `setup`, `folders` and `refused`, `left` is
    the number of processes left behind and `seconds` is the launcher's own time. This is the Windows launcher.
  - `exit-code`: the launcher's own exit code is the result and it prints no line. This is the form of the
    launcher on a Mac.

  What the Windows launcher is and does (this item and the folder rules under "The layout") rests on the measurements
  of agent mode's Windows step, not on anything in this repository.
- `launcher_options` is a list of strings given to the launcher before the program it contains.
- `files` maps a relative name to the SHA-256 of that file in lower-case hex (64 digits). Before every session each
  file is read (a plain file with one link, at most 256 MiB, read whole) and hashed. A file that is missing, not
  plain or different stops the session before anything is made; the first such file in name order is named by its
  relative name. A link in a parent folder of a name is followed; the runtime's root is the owner's own folder.

A plain name (`plain_name`) is 1 to 64 characters of `A-Z a-z 0-9 . _ -`, not `.` or `..`, not ending in a dot, and
not a Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9` or `LPT0` to `LPT9`, in any letter case), with
or without an extension (`nul.txt` is refused too).
Such a name is the same on every system and cannot climb out of a folder.

### The second form (MR3-R2)

```json
{
 "form": "lazymkv menu runtime v2",
 "result": "last-line",
 "driver": "menu-drive.exe",
 "libbluray": "1.5.0",
 "files": {
  "menu-drive.exe": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
  "java/player.jar": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
 }
}
```

- `form` is `lazymkv menu runtime v2` (`RUNTIME_FORM_V2`).
- `result` is `last-line`, the only word allowed.
- `driver` is one plain name that ends in `.exe`, and a key of `files`.
- `libbluray` is the version of the library that plays the menu: digits and dots, 1 to 16 characters. It goes into a
  map's `made` block.
- `files` is as in the first form, but a name is one plain name or two joined by `/`, and the launcher is not among
  them.

The file names no folder. Its driver and files stand in the folder that the file itself is in, the **programs' folder**.
Three more places are needed, and the caller gives them (`Places`):

| Place | What it is | Who gives it for a rip job |
|---|---|---|
| the launcher | `lazymkv-menu-launch.exe` | the engine: the one beside itself |
| the menu work folder `WORK` | where the disc trees and the sessions are | the engine names `%LOCALAPPDATA%\lazymkv\menu-work`; the runner makes it |
| Java's home | the folder that holds `bin\server\jvm.dll` of a 64-bit Java 8 | the engine finds it (`agent-harness.md`, point 9) |

The engine hands them to the runner in the plan file, and a role's state file hands them to `lazymkv-menu`. A developer
gives them to `lazymkv-dev menu replay`, `bind` and `run` as `--launcher`, `--menu-work` and `--java-home`. Without them
a file of the second form is refused.

### The sentences of a file that does not read

| Form | Sentences |
|---|---|
| both | `the runtime file is not a plain file`, `the runtime file has more than one link`, `the runtime file is too large`, `the runtime file cannot be read`, `the runtime file is not JSON`, `the runtime file is not an object`, `the runtime file is of another form`, `the runtime file does not hold exactly its keys` |
| first | `the runtime's root is not an absolute path`, `the runtime's result is not last-line or exit-code`, `the runtime's launcher options are not a list of strings`, `the runtime's files are not an object`, `the runtime's files hold a bad name or hash`, `the runtime's launcher is not a relative name`, `the runtime's driver is not a relative name`, `the runtime's launcher or driver is not among its files` |
| second | `the runtime file's result is not last-line`, `the runtime file's driver is not one program name`, `the runtime file's files are not of their form`, `the runtime file's driver is not one of its files`, `the runtime file's libbluray is not a version`, `the runtime file needs a launcher, a work folder and Java's folder` |

### The launcher's command line

**In the first form** the launcher gets, in order (`launcher_args`): for `last-line` only, `--time-cap T` where `T` is
the session's seconds plus the grace (60 s); then `launcher_options`; then the disc tree, the session folder, the
driver, the disc tree, the session folder again, the session's `script.txt`, `-maxsec M`, `-persist` with the session's
`state`, and the player's profile as `-region R -country C -menulang L -audiolang L -pglang L` (ST-10). It is ended by
lazymkv after `M` plus the grace (`exit-code`) or `M` plus twice the grace (`last-line`).

**In the second form** it gets (`launcher_args_v2`, MR3-R12):

```text
lazymkv-menu-launch.exe --time-cap T --programs PROGRAMS --work WORK --java-home HOME DISC SESSION PROGRAMS\DRIVER
    DISC SESSION SESSION\script.txt -maxsec M -persist SESSION\state -region R -country C -menulang L -audiolang L
    -pglang L
```

`T` is `M` plus 60 here too. The launcher's other limits (memory, written bytes, the drive's free space) keep its own
defaults. It is ended by lazymkv after `M` + 60 + 180 seconds: the 180 are for its work before and after the program,
outside its own cap (MR3-R17). What the launcher checks and what it answers is in
`docs/menu-agent/runtime-step-2-launcher.md`.

**A busy launcher (MR3-R14).** lazymkv's launcher runs once at a time for each user. While another launch of that user
goes on it answers `cause=setup call=busy` and starts nothing. lazymkv then starts it again every second with the same
session folder, at most 30 launches in all and none more than 30 seconds after the first. After that the session did
not run.

**In both forms** the launcher runs at normal priority (ST-14), with the runtime's root (first form) or `WORK` (second
form) as its working folder. On Unix it gets nothing of the caller's environment: its only variable is
`PATH=/usr/bin:/bin` (FW-2). On Windows it gets the few variables the platform's process guard passes to every child
(`CHILD_ENV_NAMES`). It is ended at once when the caller cancels. Each of its two output streams is kept in memory, the
last 8 MiB. A session is given 300 seconds by default and 1 to 3,600 at most.

**A requirement on a launcher of the `last-line` kind (T3-1).** lazymkv takes the last line that starts with `SBRUN
rc=` of the launcher's standard output as the launcher's verdict. The launcher therefore must not pass the contained
program's output through to its own standard output: a disc's program that could print such a line could say that a
session ran and how it ended. The Windows launcher writes the program's output into the session folder unless it is
asked to show it; a runtime file must not ask for it (no `--show-output` among the `launcher_options`). Nothing in the
code checks this. If a runtime file broke it, the harm would be one session counted as run; the effect of a session is
read from its log, never from that line. A file of the second form has no options, and lazymkv's own launcher has no
switch that shows the output.

## The layout (ST-7)

In the first form everything a session touches is under the runtime's root:

```text
ROOT/disc/NAME                    a disc tree: the files a rip job kept, and a stand-in for every video clip
ROOT/run/session.lock             held (an exclusive file lock) while a launcher runs, so sessions of one root never
                                  overlap while the launcher runs
ROOT/run/JOB/FOLDER/SESSION       a session
```

In the second form the programs stay in the programs' folder, which nothing of a session is written in, and `WORK`
stands in the root's place. **Below, `ROOT/disc` and `ROOT/run` mean `WORK/disc` and `WORK/run` when the runtime file is
of the second form.** `WORK` holds three more things:

```text
WORK/disc, WORK/run               as above; session.lock is held until the session's folder is rebuilt
WORK/launch.lock                  the launcher's own lock; its second one, one for each user, is the file
                                  lazymkv-menu-launch.lock in the user's local application data folder
WORK/uncleaned.txt                the sessions whose folder still has to be deleted, one a line
WORK/kept/JOB+FOLDER+SESSION      the runner's copy of a session's files, while the session's folder is rebuilt
```

`NAME`, `JOB`, `FOLDER` and `SESSION` are plain names. `FOLDER` is the role's folder (`explorer-1`, `checker-1`) or a
replay's (`replay-N`). `SESSION` is `eNNN` (an explorer's, three digits from `e001`), `v-ID-K` (a checker's run `K` of
the id `ID`) or `ID-K` (a replay's run `K` of an entry). A session is given as two or three plain names, `JOB/SESSION`
or `JOB/FOLDER/SESSION`. The Windows launcher takes the disc and the session folder only under its root's `disc`, `run`
or `test` folder, at most four folders below the root, with no space and in the folders' exact letter case (the
Windows step's measurements); this layout meets that. That is the first form's Windows launcher. lazymkv's own, which
plays the second form, takes paths with a space and holds them to the rules in its notes.

Before a session is made, in this order: the names are checked; `ROOT/disc` and the disc tree must be real folders
(else `the disc is not a folder of the runtime`); no existing part of the session's path below `ROOT/run` may be a link
or anything but a folder; no folder above the session may hold `log.txt` or `script.txt` (a session must not be inside a
session); the session folder must not exist; `ROOT/run/session.lock` is taken; the folder checks are made again; and the
runtime's files are checked against their hashes, under the lock, just before the start (A-M3). The check and the start
are still not one atomic step: a file changed between them is not seen. The session folder is then made, with
`script.txt` as a byte-for-byte copy of the script, written new. A refusal at any of these steps makes no session
folder and leaves the lock free.

The second form adds three steps. Before the folders are looked at, every path on the launcher's command line must be
valid text, and the session folder's path at most 200 characters. Once the lock is taken, the sessions named in
`uncleaned.txt` are deleted first, and nothing is played while one of them stays. And the session's own name is written
into `uncleaned.txt` just before its folder is made.

The fixed words of a refused session are, for both forms, the names' and the folders'
(`the disc is not a folder of the runtime`, `the session folder exists` and others), `the runtime's files changed`, and
`the launcher cannot be started: <kind>`. The second form has these too:

- `a path of the runtime is not plain text`
- `the session's path is too long`
- `the work folder could not be written`
- `the launcher is a test build`: its last line holds `left_out=`, which only a build made for the launcher's own tests
  prints, with a part of the containment left out. Its session folder is deleted.
- `a session's folder could not be removed`: a session named in `uncleaned.txt` could not be deleted.

### The disc tree

`lazymkv-dev menu tree` makes `ROOT/disc/NAME` from a job's folder (below). It is the files the job kept under `nav/`
and `menu-files/`, copied to the same paths, and an empty sparse file for every clip that the job's listing names under
`BDMV/STREAM`, of the listed size, so that a player finds a clip of the right length and the tree takes no space for it
(ST-18). On Windows a stand-in is marked sparse before it gets its length, and a file system that refuses the mark (FAT,
exFAT) refuses the tree. A tree is a copy under `ROOT`; it is not used where the job keeps its files.

### What a session folder holds afterwards

- `script.txt`: the script, as lazymkv wrote it.
- `log.txt`: the driver's log (read up to 64 MiB). The driver runs a disc's own program, so the log is untrusted text.
- `state`: the driver's persistent storage for the session.
- `SHOT.png` and `SHOT_half.png` for each picture the driver wrote as `SHOT.ppm` (a shot name is one or two lower-case
  letters and one to three digits): the full frame and its half size (a 1920x1080 frame gives 960x540). The `.ppm` is
  removed. At most 500 pictures are converted; a picture that is not a plain file with one link, is larger than 4,096 on
  a side, is not a picture or has an output that exists already is left as it was. A `.ppm` under any other name is
  not touched. A replay keeps no pictures at all: each entry whose name ends in `.ppm`, whatever the name, is removed
  without being converted (ST-11), up to the same 500; one that is not a plain file is left and skipped.
- `stdout.txt`, with `exit-code` runtimes only: the launcher's kept standard output and then its standard error. With
  `last-line` runtimes the launcher writes the program's output into the folder itself.
- Whatever else the contained program wrote. Everything in the folder is untrusted: lazymkv looks at it without
  following a link and reads a file only if it is a plain file with one link.

With a runtime of the second form the folder is rebuilt after the launch, and then holds less (next section).

The session's end, as the command and the replayer read it (`SessionEnd`): the result code (the last line's `rc`, or
the launcher's exit; `-9` when lazymkv ended it in the `exit-code` form; `-1` when there is none), the cause, the
processes left (`left`, at least 1 when an output stream outlived the launcher), the seconds, and whether the session
**ran**. When the session folder is no longer a real folder after the launch (a link or nothing stands there), nothing
is read from it and the end says the folder was **replaced**; a folder that is still a real folder but cannot be listed
is not that, and gives only reasons for what could not be read. The second form keeps the whole last line of the
launcher too (`LastLine`): `call`, `error`, `reason`, `peak_mb`, `left_out`, `program_rc`, `ran`, `floor`, `tree`,
`revoke`, `status` and `station` beside the four words above, and the line's own text (printable ASCII, at most 1,024
bytes).

### The rebuild of a session's folder (second form, MR3-R15)

A disc's program can leave files in its session folder that a later program could open. So after every launch, still
under `session.lock`, lazymkv puts a new folder in the place of the old one:

1. It copies what it keeps into `WORK/kept/JOB+FOLDER+SESSION`: `script.txt`, `log.txt`, `stdout.txt`, the pictures that
   lazymkv itself converted in this session, and `launch.txt`, which holds the launcher's last line. Each is read as a
   plain file with one link, of at most 64 MiB. A missing one is left out. One that is there but refused is left out and
   named in a small file `left-out.txt`; so are the three text files when the session folder was replaced.
2. It deletes the old folder whole.
3. It moves the copy to the old folder's name, and takes the session's line out of `uncleaned.txt`.

Afterwards the folder holds nothing that the disc's program made beyond the files named above: no `state` folder, no
cache of the driver's, no access list.

On Windows a folder cannot be renamed or deleted while another program, a virus scanner say, has a file in it open. When
Windows says so (its errors 5, 32 and 33), a deletion or a move is tried again every 100 milliseconds. One rebuild waits
at most five seconds in all for that, and so does one clearing of the list before a session. A cancel is not looked at
during those seconds. Any other error of a deletion or a move, and an error of a read, is tried 10 times, 10
milliseconds apart.

**A folder that keeps the user out.** On Windows a disc's program can give a folder it makes an access list that denies
the user its removal. So the first time the deletion of a session's folder is answered with "access denied" (error 5),
lazymkv opens the session folder and every folder in it up, once, and tries again:

- Each folder gets a new list with every right for the user, the administrators and the system. The user may do that
  because the folder is the user's own.
- Where the program took the owner's rights away too, the list cannot be changed. Such a folder is deleted by its name,
  which works when it is empty.
- **One that holds anything stays.** It cannot be listed, so nobody but its maker knows which names to delete. The
  session stays in `uncleaned.txt`, as below. So does one with a folder that keeps the user out below a path of more
  than 32,767 characters, Windows' longest.
- No link and no junction is followed, and the list of a file is never changed, since a file can have a second name
  outside the session.

**When it does not work.** The session's name stays in `uncleaned.txt`, and the next session of that `WORK`, of this job
or a later one, tries the deletion first. While it fails, every session is refused with `a session's folder could not be
removed`. A line of `uncleaned.txt` is a session's two or three plain names joined by `/`; a line of another form, or
one whose path leads through a link, deletes nothing and holds every session back in the same way. What to do then is
in `agent-harness.md` ("Taking the mode's set-up away"). Three cases:

- The copy could not be made: the session folder stays as the launch left it, and the next session deletes it, its logs
  with it.
- The old folder could not be deleted: the copy stays under `WORK/kept`, and the job's end takes the logs from there.
- The session left a process running: nothing is copied or deleted, since that process may hold the folder. The session
  has no `launch.txt`, and the next session deletes its folder.

### What counts as not run (ST-16)

With a last line, a session did not run when the cause is `refused`, `folders` or `setup`, or the result code is 66 (the
driver could not prepare Java). Without a last line (`exit-code`), a session did not run when the folder holds no
`log.txt`. If a `last-line` launcher printed no last line, the cause is `killed` when lazymkv ended it (the session ran
and its time ran out) and `setup` otherwise (a launcher that ended without its line did not run). A session that did not
run is not counted against the agent and is written into the state as a fault (below).

The second form reads three more words of the line (`ran_of`, MR3-R13). `left_out=` is a test build's mark: the session
is refused. `ran=1` says that the launcher failed only after the program had ended: the session ran, whatever the cause,
unless `program_rc`, the result the launcher had before its own failure, is 66. `program_rc` without `ran=1` is the
program's own code: that session ran too, whatever the cause, unless the code is 66.

## The command

`lazymkv-menu` has three verbs:

```text
lazymkv-menu play SCRIPT
lazymkv-menu check ID
lazymkv-menu status
```

The program takes no option and no environment variable. It does not know where a runtime or a disc is; it knows only
the one state file that is bound to it.

### How a role is bound (T5-2 to T5-4, T8-1)

The program is bound by where it stands. It takes its own real path (a link it was started through is resolved) and
refuses to be bound if its own file is not a plain file with exactly one link (so a hard link in an agent's folder binds
nothing). It then reads only the file `lazymkv-menu.state.json` in the folder of that real path. No environment
variable and no argument can name another state; the old plan's variable `LAZYMKV_MENU_STATE` does not exist (T5-2).
Without such a state, or with one that does not read as the form, the program is "not bound".

A role is bound by `lazymkv-dev menu bind` (below), which does these things in order:

1. It makes the **command folder** `DIR`. `DIR` must be outside the agent's work folder, real paths compared, and must
   not already hold a file named like the program or like the state. The work folder must not lie in `DIR`, and
   nothing the command trusts may stand in the work folder, which the agent can write anywhere (T8-3): not the
   runtime file, not the runtime's root, not the program, and for a checker not the map's folder (equal paths count
   as inside). With a runtime file of the second form the programs' folder and the menu work folder are held to the
   rule in the root's place, and the launcher and Java's home join them. Nor may the work folder lie inside the
   runtime's root (FW-4), or inside the programs' folder, the menu work folder or Java's home. Each path is compared
   both as its real path and as it is spelled, so a link that stands in the agent's work folder counts as inside it
   wherever it leads, and so does a link whose end cannot be found. One case is not seen: a link outside the work
   folder that leads to a link inside it, which leads out again.
2. It prepares the **work folder**: `BRIEF.md` (the role's brief), and for the explorer an empty folder `scripts`, for
   the checker the file `ids.txt` (one id on a line, each line ended by a line feed). Each is written new.
3. It copies the program into `DIR` as a **real copy**, a new file always named `lazymkv-menu` (with `.exe` on
   Windows) whatever the program's own file name, executable; never a link.
4. It writes the **state** file `DIR/lazymkv-menu.state.json` last, so that a half-made binding is "not bound". The
   state pins the SHA-256 of the runtime file (`runtime_sha`, T5-3): a runtime file that has changed since the bind
   stops the role (exit 69).

The agent is then told to run that copy by its full path.

**The precondition, in plain words.** This command holds an agent only if the agent's harness allows exactly the bound
copy, by its full path, and nothing else. An agent that can start any other program, a copy of this one included, is
not held by this command: it could run a copy of `lazymkv-menu` with a state of its own beside it, or write the bound
state file, since the state is a file of the agent's own user. The agent's harness must also keep the agent from
writing outside its work folder, and the command folder must not be writable through the agent's tools. Setting that
up and proving it belongs to the step that starts an agent; this command cannot do it.

### Every line, and on which stream

All lines end with a line feed. Only the driver's shown log lines (below) carry text of a disc.

| Line | Stream | When | Exit |
|---|---|---|---|
| the shown log lines | stdout | `play`, before the last line | |
| `== session eNNN exit RC wall Ns pictures K` | stdout | after a `play` that ran | 0 if `RC` is 0, else 1 |
| `== check ID run N exit RC picture shots/ID-N.png` | stdout | a `check` that ran | 0 if `RC` is 0, else 1 |
| `== check ID run N exit RC picture none` | stdout | the same, no picture | 0 if `RC` is 0, else 1 |
| `sessions used N of M` | stdout | `status` | 0 |
| `waiting N s for an earlier session to end` | stderr | a mark of an earlier command is waited out (below) | |
| `refused: REASON` | stderr | a refusal; nothing is counted | 64 |
| `lazymkv-menu: not bound to a job` | stderr | no state, or one that does not read as the form | 64 |
| the usage line (below the table) | stderr | no verb | 64 |
| `session stop reached` | stderr | explorer: cap used up or number past 999; checker: number past 999 | 75 |
| `STOP: the menu runtime changed` | stdout | the runtime file or a file it names changed | 69 |

The usage line is `usage: lazymkv-menu play SCRIPT | lazymkv-menu check ID | lazymkv-menu status`.

The exit codes are 0 (`EXIT_OK`), 1 (`EXIT_FAILED`, a session whose result code is not 0), 64 (`EXIT_REFUSED`), 69
(`EXIT_RUNTIME`) and 75 (`EXIT_STOP`). The texts and the codes are the trial's, which two runs of 13 discs proved with
agents (ST-9); the changes are the command's name and `STOP: the menu runtime changed` in place of the sandbox's name.

`wall` is the session's seconds, cut to whole seconds. `pictures K` is the number of full-size pictures copied (below).
`N` of a check line is the session's number, which also names the picture; `K` of `v-ID-K` is the same number, not a
count of runs (a number is never given back, so after a take-back the two differ). `M` of `status` is an explorer's cap,
or a checker's cap times its ids.

**The shown lines (ST-17).** The driver's log holds a disc's own text, so `play` shows a log line only when it holds one
of the driver's own words (for example `KEY `, `until `, `SHOT `, `EVENT PLAYLIST`, `EVENT ERROR`, `Exception`), never
an `EVENT END_OF_TITLE` line. In a shown line every character outside printable ASCII is written as `\xNN`, `\uNNNN`
or `\UNNNNNNNN` first, and then the line is cut to at most 260 bytes as printed (`SHOWN_MAX`), never inside an escape,
so a cut line can end a few bytes short of 260. When more than 2,000 lines of one log would be shown
(`SHOWN_LINES_MAX`), only the first 1,000 and the last 1,000 are, with the one line `... K lines not shown ...` between
them, `K` the number left out (FW-3). `check` shows no log line at all.

**The refusals.** Each is one fixed sentence after `refused: ` that never quotes a file or a script. They are:

- `the state is closed`
- `the verbs are play, check and status`
- `status takes no argument`
- `play is not a verb of the checker`, `check is not a verb of the explorer`
- `play takes one script and nothing else`, `check takes one id and nothing else`
- `the script must be a file inside the work folder`
- `the script is larger than 64 KiB`
- `the script is not a plain file with one link`
- `the script holds a character that is not printable ASCII`
- `line N of the script has a carriage return that is not followed by a line feed`
- `line N of the script is longer than 500 bytes`
- `line N of the script has a word longer than 63 bytes`
- `line N of the script: a shot name must be a letter or two and a number`
- `shots/eNNN already exists`, `session eNNN already exists` (a check's: `session v-ID-N already exists`),
  `shots/ID-N.png already exists`
- `not an id of this check`
- `ID has been run N times already` (a checker at the id's cap: exit 64, not the stop)
- `the session could not be started` (nothing is counted; see "not run" above)

### `play SCRIPT` (explorer)

`SCRIPT` is a path taken from the work folder (an absolute path replaces it). Its real path must lie inside the work
folder's real path and be read as a plain file with one link and at most 64 KiB (65,536 bytes), and checked again after
the read. The script must be printable ASCII (a tab, a carriage return and a line feed too; a carriage return only
just before a line feed, B-M3); each line at most 500
bytes with its line end; each word before a `#` at most 63 bytes; a `shot` name or a `keyshot`'s third word is a shot
name. The command counts the session `eNNN` (the next number, at most 999), plays it as the session
`JOB/FOLDER/eNNN`, prints the shown lines, copies each picture the session converted into `work/shots/eNNN/` (the
folder is made new; `SHOT.png` and `SHOT_half.png`, each re-encoded from a PNG that was read as a plain file) and prints
the `== session` line. When `work/shots` is not a real folder (a link, also one to nothing, or a file), or
`shots/eNNN` cannot be made, no picture is copied and the line says `pictures 0`, with exit 0 when `RC` is 0.

### `check ID` (checker)

`ID` must be one of the ids the state holds. `lazymkv-dev menu bind` stores no label shot, so a check bound by it
always uses the log's default shot. The command plays the id's stored script (a map's script, read as a plain
file) as the session `JOB/FOLDER/v-ID-N`. It writes the picture of the label's shot (the explorer's `label_shot` for
the id, or when there is none the log's default shot: the last shot before the last `ENTER`) as `work/shots/ID-N.png`
and its half size as `work/shots/ID-N_half.png`, both new; if there is no such frame, or a file cannot be written,
nothing is left written and the line says `picture none`. Each id may be run at most the state's `cap` times (2 when
bound by the verb's default). Nothing is printed of the log.

### Counting, the lock and the wait (ST-15, ST-16)

Every verb holds the standard library's exclusive lock on the state file from its first read to its last write, the
session included, so one role's sessions run one at a time. Before a session the command saves, in the state, the new
number, the new `used`, a check's session name and a **mark** `running = {"session": NAME, "until": T}`, where `T` is
the start plus the session's seconds plus the **mark's grace** (`mark_grace`): 120 seconds in the first form of the
runtime file and 270 in the second (60 for the launcher's cap, 180 outside it and 30 for the tries of a busy launcher).
The mark is cleared when the session ends. The mark's time is taken before the wait for `ROOT/run/session.lock` (B-M4),
so a session that waited long for the lock and whose command was then killed can outlive its mark.

A command that was killed leaves its mark (and, if it was killed after the launcher started, perhaps a session that is
still running). Nothing here catches a signal. The next command finds the mark when it takes the lock, prints `waiting N
s for an earlier session to end` and sleeps until `T`, never more than the session's seconds plus the mark's grace from
now whatever the file says; a mark without a readable `until` is waited out for the whole bound. The wait is only in
`play` and `check`, after the runtime check; `status` never sleeps for a mark, though it waits for the lock like every
verb. At the default of 300 seconds a session, the command after a killed one waits up to 420 seconds in the first form
and up to 570 in the second. Nothing is taken back for the dead command's session.

A session that **did not run**, or that `run_session` refused, is taken back: `used` and a check's session name are
given back, but never the session's number (the next session gets a new number). The refusal printed is `the session
could not be started` (a session folder that exists already is refused as `session eNNN already exists`), and for a
session that did not run or was not started the state's `fault` says why. A session that ran and left a process behind
(`left` 1 or more) is counted and printed as usual, and `fault` is set to `process left` so that the caller can stop the
role (T5-1). The runtime file is read once before each session; one that does not read, whose hash is not `runtime_sha`
or that does not parse is the runtime stop (`STOP: the menu runtime changed`, exit 69), and nothing is counted.

### The state file

A JSON object of exactly these 21 keys, at most 1 MiB; a state with a missing, extra or ill-typed key is "not bound".
Every value is read within bounds, so no content makes the command panic; what the state names (runtime file, work
folder, scripts) is trusted. This example is made up:

```json
{
 "form": "lazymkv menu command state v2",
 "role": "explorer",
 "runtime": "/made-up/runtime.json",
 "launcher": null,
 "java_home": null,
 "menu_work": null,
 "disc": "d01",
 "job": "job",
 "folder": "explorer-1",
 "work": "/made-up/work",
 "profile": {"region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "eng", "pg_lang": "eng"},
 "maxsec": 300,
 "cap": 150,
 "entries": {},
 "used": 2,
 "names": {"e": 2},
 "checks": {},
 "running": null,
 "closed": false,
 "fault": null,
 "runtime_sha": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
}
```

- `form` is `lazymkv menu command state v2`. `role` is `explorer` or `checker`.
- `launcher`, `java_home` and `menu_work` are the three places that a runtime file of the second form needs. All three
  are absolute paths, or all three are `null` for a file of the first form (MR3-R19).
- `runtime` and `work` are absolute paths; `disc`, `job` and `folder` are plain names (`folder` is `explorer-1` or
  `checker-1` unless the bind said otherwise); `maxsec` is the driver's seconds, 1 to 3,600.
- `profile` is the player's profile of every session (ST-10): `region` is `A`, `B` or `C`, `country` two letters and
  each language three. The verb binds region `A`, country `us` and the languages `eng`.
- `cap` is an explorer's sessions in all, or a checker's runs of each id (150 and 2 when the bind gives none).
- `entries` is empty for an explorer. For a checker it maps each id (`play` or `c` and three digits; stored sorted,
  while `ids.txt` keeps the given order) to `{"script": ABSOLUTE PATH, "label_shot": SHOT NAME or null}`.
- `used` is the sessions counted, plays and checks alike. `names` holds the last number given: the key `e` for an
  explorer, an id for a checker. `checks` maps an id to the names of its counted sessions, in run order.
- `running` is `null` or the mark. `closed` is set by `close_state` (the caller ends a role with it); a closed state
  refuses every verb. `fault` is `null` or the last fault: a cause word and the exit, such as `setup 70` (the words are
  `exit`, `time`, `write`, `memory`, `setup`, `folders`, `refused` and `killed`), `not started`, `process left` or
  `script unreadable` (a checker's stored script that cannot be read; an owner-side cause, nothing is counted).
- `runtime_sha` is the SHA-256 of the runtime file's bytes at the bind.

The state beside the program is the single root of trust: it pins the runtime file, which pins the launcher, the driver
and the files they need. It is a file of the agent's own user, so nothing in the command holds an agent that can write
it or that can start another program; see the precondition above.

## The three developer verbs

All three are verbs of `lazymkv-dev menu`. Each prints ids, counts, numbers and fixed words only: no path, label or
log line, except that a usage error echoes the caller's own arguments. A usage error prints a usage line and then
`lazymkv-dev menu VERB: error: MESSAGE` on stderr and exits 2; an unrecognized argument is reported as
`lazymkv-dev menu: error: unrecognized arguments: ...` (no verb in the prefix).

### `menu tree JOB --out DIR`

Makes the disc tree `DIR` from the job folder `JOB` (its `files.json`, `nav` and `menu-files`). `DIR` must not exist, in
a folder that does, and `DIR` with `.lazymkv-new` added must not exist either; the tree is made whole in that part
folder and put in place by one rename, or not at all. Prints `tree copied=N stand_ins=K` and `TREE ok` and exits 0, or
`TREE failed: REASON` and exits 1.

### `menu replay MAP ...`

```text
lazymkv-dev menu replay MAP --runtime FILE --disc NAME --job NAME [--runs N] [--only ID]... [--apply]
    [--launcher FILE --menu-work DIR --java-home DIR]
```

The last three options are described under "A runtime file of the second form", below.

Plays every scripted entry of the map folder `MAP` again, `N` times each (1 to 9, 3 when not given), as the sessions
`JOB/replay-N/ID-K` of the runtime (`N` is the first free folder number, `K` the run). The player's profile is the map's
`made.profile`, each session gets the map's script byte for byte, and a replay keeps no pictures. A run is never played
again to make it agree (ST-13). It prints one line for each entry, `ID VERDICT runs=N seconds=S`, where `VERDICT` is:

- `equal`: every run gives the map's stored effect;
- `differs`: the runs ran, gave effects, and at least one is not the stored effect;
- `no-effect`: a run that ran gives no effect;
- `not-run`: a run did not run, or there is none;
- `no-stored-effect`: the map's entry has no stored effect to compare with.

With a runtime file of the second form the line goes on with the words of the launcher's line of the entry's last run:
`cause=WORD rc=N peak_mb=M station=new` (or `station=joined`). A word that the launcher's line did not hold is left out.

A session that started and did not run is a `not-run` run of its entry, and the replay goes on.

The last line is `REPLAY ok entries=N equal=K` or `REPLAY failed entries=N equal=K`, or `REPLAY failed: REASON`, alone
and with exit 1, with or without `--apply`, when the replay ended early: nothing could be played (a map without a
profile, an unknown id, a folder that exists), a session was refused and never started (the refusal's own fixed
words, such as `the disc is not a folder of the runtime` or `the runtime's files changed`; FW-5), a session left a
process running (`a session left a process running`, at the first such run; FW-6), or a session folder was replaced
(`a session folder was replaced`). Without `--apply` the map is never written and the exit is 0 only when every entry
is `equal`, else 1. With `--apply` the runs are given to the map builder's `apply_replays`, never when a session did not
run (`REPLAY failed: a session did not run`); then `replay replayed=N failed=N` comes before the last line, which is
`REPLAY ok` with exit 0 when the apply succeeded, whatever it promoted (T6-1: the word follows the exit code), and the
exit is 1 when it was refused.

### `menu bind explorer|checker DIR ...`

```text
lazymkv-dev menu bind explorer|checker DIR --runtime FILE --disc NAME --job NAME --work DIR [--program FILE]
    [--folder NAME] [--cap N] [--maxsec N] [--map DIR --ids ID,ID,...]
    [--launcher FILE --menu-work DIR --java-home DIR]
```

Binds a role as described under "How a role is bound". `DIR` is the **command folder**, not a state file (T8-1). It
refuses first, before anything is made or written, everything it can know in advance: a bad argument (exit 2), the
program, the map and its ids, the binding, the places of T8-3 (and a program or a work folder in the wrong place,
FW-4 and FW-8), a `DIR` that holds a file named like the program or the state file, a work folder that already holds
`BRIEF.md`, `scripts` or `ids.txt`, and, when the runtime file parses, a role's folder `ROOT/run/JOB/FOLDER` that
exists already or a disc that is not a folder of the runtime (FW-7). Then, in order, it makes `DIR` when it is missing
(only its last part; its parent must exist); prepares the work folder (`BRIEF.md`, then `scripts` or `ids.txt`, each
new; the work folder is made when missing); copies the program into `DIR` as a new file, never over one, always named
`lazymkv-menu` (with `.exe` on Windows), with the mode `rwxr-xr-x` where the system has modes; and writes
`DIR/lazymkv-menu.state.json` last. The program is `--program FILE`, else the file named `lazymkv-menu` (with `.exe` on
Windows) in the folder of the running `lazymkv-dev`.

**When a step fails (T8-2).** A step that makes a file removes it again itself when its own write fails, so a partly
written `BRIEF.md`, `ids.txt`, program copy or state file does not stay. The verb then removes what the earlier steps
made, last made first: the copy, `scripts` or `ids.txt`, `BRIEF.md`, and `DIR` only if this call made it and it is then
empty. Only what the call made is touched: a `DIR`, a work folder or a file that was there before stays as it was, and
the work folder itself stays even when this call made it. If something cannot be removed, the reason ends
`; a leftover could not be removed`, and that leftover may block a retry until it is removed by hand. In every other
failure, apart from the work folder, nothing the call made stays, so the same bind can be run again once the cause is
gone. A bind that is refused
before the first thing is made makes nothing at all.

- `--folder` is `explorer-1` or `checker-1` when not given; it must not exist yet below `ROOT/run/JOB`. `--cap` is
  150 sessions for the explorer and 2 runs of each id for the checker; session numbers end at 999 (`e999`,
  `v-ID-999`) whatever the cap. `--maxsec` is 300. The profile is region `A`, country `us`, languages `eng`.
- For the checker, `--map` and `--ids` are required and the entries are the map's stored scripts of the ids, in the
  order given, each id once; an id the map has no script for, and `play`, are left out, and `ids.txt` lists the ids that
  were kept. `--map` and `--ids` with the explorer are a usage error.

It prints `BIND ok` and exits 0, or `BIND failed: REASON` and exits 1. `REASON` is one fixed sentence without a path:
`the program lazymkv-menu was not found beside lazymkv-dev`, `the program file cannot be read`,
`the map cannot be read`, `no id has a script in the map`, `the disc, the job and the folder must be plain names`,
`the cap must be at least 1`, `the runtime file does not read`, `the command folder must not be inside the work folder`,
`the work folder is inside the command folder`, `the runtime file is inside the work folder`,
`the runtime root is inside the work folder`, `the map is inside the work folder`,
`the work folder is inside the runtime root`, `the program is inside the work folder`,
`the role's folder exists already`, `the disc is not a folder of the runtime`, `the command folder cannot be made`,
`the command folder holds the program or the state file already`,
`the work folder already holds a file this bind would write`, `the work folder cannot be prepared`,
`the program cannot be copied`, the sentences of "A runtime file of the second form" below, or a refusal of the state's
own binding (`the state file ...`, or `the launcher, Java's folder and the menu work folder must be absolute paths`). In
these sentences "the runtime root" stands for every place of a file of the second form too. A usage error (a missing
argument, a role that is not `explorer` or `checker`, a `--cap` below 1, a `--maxsec` outside 1 to 3,600, an empty id in
`--ids`, or an id that is not letters and digits only, such as one with a space) exits 2.

### A runtime file of the second form (MR3-R23)

`replay`, `bind` and the verb `run` below take the three places that such a file needs:

- `--launcher FILE`: the launcher. It is made a full path.
- `--menu-work DIR`: the menu work folder, which must exist. The disc tree `--disc` names stands in its `disc` folder.
- `--java-home DIR`: Java's home, which must exist.

All three are given or none. Some without the others are a usage error, exit 2:
`--launcher, --menu-work and --java-home go together`. The two folders and the runtime file's own path are made real
paths, since the launcher refuses a path through a link; how long a path may be is left to the launcher. The refusals,
each as the verb's `REASON` with exit 1:

- `a runtime file of the first form names its own launcher`: the options were given for a file of the first form.
- `the runtime file needs a launcher, a work folder and Java's folder`: they were not given for one of the second.
- `the menu runtime's folder cannot be used: its path cannot be read`, `the menu work folder cannot be used: ...` and
  `Java's folder cannot be used: ...`, with the same end: the path could not be made real, or it leads to the network.

These verbs do not ask the launcher for its set-up, so the container's profile must be there already: a rip job's run
makes it, and so does `lazymkv-menu-launch --setup --work DIR`. Nor do they add the access entry to the programs' folder
(`agent-harness.md`, "What the mode leaves on your machine").

## The verb `menu run`

The fourth developer verb starts the user's own agent program (agent mode step 5, first pull request). It is a thin
wrapper of `lazymkv_tools::menu_agent::run::run_disc`, which runs one disc: the explorer, the checker and, only for a
reading in dispute, the reader, between the stages of the map builder. The notes are
`docs/menu-agent/step-5-start-agent.md`; what the agent program is started with is `docs/menu-agent/agent-harness.md`.

```text
lazymkv-dev menu run [-h] RUN --runtime FILE --disc NAME --job NAME --agent FILE [--slug NAME] [--disc-id SHA1]
    [--listing-sig SIG] [--region R] [--country C] [--menu-lang L] [--audio-lang L] [--pg-lang L] [--program FILE]
    [--worker FILE] [--keep-sessions] [--launcher FILE --menu-work DIR --java-home DIR]
```

- `RUN` is the run folder. It must not exist and its parent must; a relative path is made full against the current
  folder, as the other verbs do.
- `--runtime`, `--disc` and `--job` are as for `replay` and `bind`. The job `JOB` must not exist below `ROOT/run`;
  the run makes `ROOT/run/JOB` itself as the last act of its first stage, so that a second run of the same job is
  refused while this one runs. A job folder an earlier run left (kept with `--keep-sessions`, kept because a process
  was left running, or left by a run ended from outside) refuses the name until it is removed by hand.
- `--agent FILE` is a JSON file of at most 64 KiB, read as a plain file (one link, not a link). It holds the agent's
  command: a list (the program, then its arguments) for every role, or an object with `explorer` and, when wanted,
  `checker` and `reader`; a role without its own command takes the explorer's. The program is a full path, and not a
  batch file (`.bat` or `.cmd`); `agent-harness.md` says why. In an argument, `{brief}` is replaced by the full path of
  the role's brief and `{work}` by the full path of its work folder. A command must name `{brief}`.
  A file that cannot be read, or is not of this form, ends the verb before anything is made.
- `--slug` is the disc's slug for the map (the disc's name when not given). `--disc-id` and `--listing-sig` are put in
  the map when given.
- `--region`, `--country`, `--menu-lang`, `--audio-lang` and `--pg-lang` are the player's profile of every session and
  of the map: region `A`, country `us` and `eng` three times when not given. A value that is not of the profile's form
  is a usage error.
- `--program` and `--worker` are the program bound as `lazymkv-menu` and the text recognition worker. When not given
  they are the files named `lazymkv-menu` and `lazymkv-ocr` (with `.exe` on Windows) beside the running `lazymkv-dev`.
  The worker is looked at only when a frame is to be read, so it need not exist for a menu that has none.
- `--keep-sessions` leaves the job's session folders in place after their logs are copied (below).
- `--launcher`, `--menu-work` and `--java-home` are as for `replay` and `bind`. With a runtime file of the second form
  the map's `made` block names libbluray's version from the runtime file, and its `java` is `null`: this verb takes
  Java's folder as given and reads no version from it.
- The date put in the map is today's, in UTC. The time stops are the defaults (below).

### What it prints and its exit codes

The verb prints what `run_disc` gives it as it comes, then one last line. A `ROLE` line, after each role that was
started: `ROLE explorer seconds=N sessions=K end=answer` (`end` is `answer` or `void`; `explorer`, `checker` or
`reader`); a role that could not be run gives `ROLE ROLE seconds=0 sessions=0 end=void`. A `STAGE` line for each of
the four lines of counts the map builder gives, and no other: `STAGE explore choices=N dropped=N`, `STAGE select ids=N
streams=N`, `STAGE confirm checked=N kept=N relabelled=N split=N` and `STAGE replay replayed=N failed=N` (also
`replayed=0 failed=0` when nothing was checked). The last line is

```text
RUN ok stage=STAGE reason=WORDS
RUN failed stage=STAGE reason=WORDS
```

with the reason's spaces written as dashes and nothing else changed. A run that went through every stage ends `RUN ok
stage=finish reason=done`. A run whose menu has no role choice ends well at the select stage and says so (`RUN ok
stage=select reason=no-role-choice`), as does a menu whose Play has no effect (`reason=play-has-no-effect`); no checker
is started for either. The exit code is 0 for `RUN ok`, 1 for `RUN failed` and 2 for an argument fault, which prints a
usage line and `lazymkv-dev menu run: error: MESSAGE` as the other verbs do. The verb prints no path, no label, no
reading, no log line and nothing the agent wrote, and no text of the agent file.

### The run folder

```text
RUN/run.json                        the record, written whole after every stage
RUN/map/                            the map folder the builder makes (menu-map.json, scripts, label pictures)
RUN/explorer/                       the explorer's folder
RUN/explorer/work/                  its current folder: BRIEF.md, scripts/, the shots, and answer.json once written
RUN/explorer/cmd/                   its command folder: the bound copy (removed at the end) and its state file
RUN/explorer/output.txt             what the agent program wrote on standard output (at most 64 MiB)
RUN/explorer/output.err.txt         the same on standard error
RUN/explorer/answer.json            the accepted copy of the answer
RUN/checker/                        the same, started only when there is an entry to check
RUN/reader/                         the reader's folder: work/ (BRIEF.md, ids.txt, shots/), the two output files and
                                    answer.json; no cmd/, since the reader has no command; only for a reading in dispute
RUN/guard/                          frames.txt (the list of the guard's pictures), lines.jsonl (what the worker read)
                                    and worker.out; only when a frame was read
RUN/sessions/FOLDER/SESSION/        a copy of log.txt, script.txt and stdout.txt of every session of the job, and of
                                    launch.txt, the launcher's last line, with a runtime of the second form, for a
                                    session whose folder was rebuilt or has the runner's copy
```

`FOLDER` and `SESSION` are the session folders' own names (`explorer-1/e001`, `checker-1/v-c001-1`, `play/v-play-1`,
`replay-1/c001-3`). The session logs and `RUN/guard/lines.jsonl` hold text of the disc's own menu; the output files and
the answers hold what the agent program wrote. They are kept as they are and are for the owner's eyes: nothing reads
them back but the answer's parser and the guard's reader, and nothing of them is printed.

### `run.json`

A JSON object, rewritten whole after every stage, with exactly these keys:

- `form`: `lazymkv menu agent run v1`.
- `status`: `running`, then `ok` or `failed`. `stage`: the stage the run is at, or ended at (`prepare`, `explore`,
  `select`, `check`, `third-reading`, `guard`, `confirm`, `replay`, `finish`). `reason`: `null` while running, then the
  last line's reason (before its spaces are made dashes).
- `date`, `disc`, `job`: the caller's, as spelled.
- `limits`: `explorer_sessions`, `explorer_seconds`, `checker_seconds`, `reader_seconds`, `disc_seconds`,
  `replay_runs`.
- `roles`: an object keyed by the role word (`explorer`, `checker`, `reader`), for each role that was started:
  `seconds` and `waited` (to a tenth), `exit` (the program's exit code or `null`; recorded only), `stopped` (`no`,
  `time` or `cancel`), `cut` (an output stream passed 64 MiB and the rest was dropped), `streams_open` (a stream was
  still open after the settle time), `sessions` (the session folders counted), `used` (the state's own count, recorded
  only; `null` when the state could not be read) and `end` (`answer`, or the role's fixed sentence). A role that could
  not be run has `end` `the role cannot be run` and every other key `null`.
- `lines`: the builder's lines, counts only.
- `play_checks`: the sessions played for Play's check (0 to 2). `replay_sessions`: the folders of the replays.
- `logs_kept`: `null` until the last stage, then whether every session's logs were copied and read back equal.
  `sessions_removed`: `null` until then, then whether the job's session folders were removed.
- `process_left`: `true` when a session left a process running (Play's check, a replay, or a role made void by it),
  or when a role's state could not be closed or read after the role, so that a session of it may still be running;
  else `false`. When it is `true` the session folders are kept.

The record holds only ids, counts, numbers, stage words and fixed sentences.

`logs_kept: false` on a run that ended well means the session folders were kept because a log could not be copied:
they are to be looked at, and removed by hand once their logs are safe. A run that was ended from outside (the verb
interrupted, the machine stopped) has no last stage: it leaves `run.json` with `status` `running`, the two copies of
the command in their role folders, and the job's session folders below `ROOT/run/JOB`, none of them copied or removed.

### The time stops and the limits

The explorer may start at most 150 sessions and runs for at most 5,400 seconds; the checker runs for at most 3,600
seconds and each id may be run twice; the reader runs for at most 900 seconds; the whole disc may take 10,800 seconds;
a session is given 300 seconds; the worker that reads the guard's frames is given 600 seconds; the replays are three a
checked entry. A role's time stop is the smaller of its own and what is left of the disc's. A cancel and the disc's
time are looked at before each stage. A cancel or a time stop ends the agent program, but never the wait after a role:
a build stage starts only after every contained process of every session has ended.

### The logs are kept before anything is removed

At the end of a run, also of one that failed after its first stage, the `finish` stage copies the `log.txt`,
`script.txt`, `stdout.txt` and `launch.txt` of every session of the job into `RUN/sessions`, each read as a plain file
of at most 64 MiB, written new, read back and compared; a file that is not there is passed over. With a runtime of the
second form a session's files are taken from `WORK/kept` when the runner's copy is still there, and the logs count as
not all kept when a session holds `left-out.txt`, or when `WORK/kept` cannot be listed or `uncleaned.txt` cannot be
read. `launch.txt` is taken only from the runner's copy and from a folder that was rebuilt, which is one that
`uncleaned.txt` does not name: anywhere else, and with a runtime of the first form, a file of that name is the disc's
program's own, and it is neither copied nor counted. One case is not seen: a session
whose copy failed, or whose command was ended before the rebuild, is deleted with its logs by the next session, and the
record does not say so. A run refused in its first stage made nothing and has no `finish`. Each folder below
`RUN/sessions` is made new by the copy and looked at again before a file is written in it, so a link planted in the run
folder is never written through: it counts as a copy that failed. Only when every copy was written and read back equal
are the job's session folders (`ROOT/run/JOB`) removed. Nothing is removed when a copy fails, when a session left a
process running or a role's state could not be read (a session may still be writing its log), or when `--keep-sessions`
is given; `run.json` says which (`logs_kept`, `sessions_removed`, `process_left`). The copies of the command in the role
folders are removed after the session folders, in any case, but only through role folders and command folders that are
real folders, not links. The disc tree is not the run's to remove.

### Every fixed sentence a run can end with

Each is one sentence that holds no path, label, reading or agent output. The last line holds it with dashes for spaces.

- **Stage `prepare`, refused before anything is made**: `the agent file cannot be read` and `the agent command is not of
  its form` (the verb's own); `the run folder is not a full path`; `the run folder exists`; `a name of the run is not a
  plain name`; `the date is not of the form YYYY-MM-DD`; the runtime file's refusals ("The sentences of a file that does
  not read") and those of "A runtime file of the second form"; `the runtime's files changed`; `the disc is not a folder
  of the runtime`; `the job has sessions already` (also when another run made `ROOT/run/JOB` between the look and the
  run's own claim of it); the command's refusals for every role (`the agent command is empty`, `the agent command's
  program is empty`, `the agent command's program names a placeholder`, `the agent command's program is not a full
  path`, `the agent command's program is a batch file`, `the agent command never names {brief}`, `a path is not plain
  text`); `the program is not a plain file`; and, once the run folder is to be made, `the run folder cannot be written`
  (it may end a later stage too).
- **A role** (stages `explore`, `check`, `third-reading`): `not started` (the program did not start); `ended at the time
  stop`; `cancelled`; `the state cannot be read`; `a session left a process running`; `the work folder holds a program
  named as the command`; `the session folder holds something else`; `more sessions than the limit`; `bad answer`;
  `the disc's time stop`, for a role ended at its time stop when that stop was what was left of the disc's time; and
  `the role cannot be run`, for a role that `run_role` refused before the start or whose accepted copy could not be
  made new. The refusal's own sentences (`the
  role's folder is not a full path`, `the role and its bind do not agree`, `the command folder cannot be put on the
  search path`, a bind's refusal) are not printed or recorded: the run says `the role cannot be run`.
- **The reader's folder**: `a frame picture does not read`.
- **Stage `guard`**: `text recognition failed` and `cancelled`.
- **The builder** (any stage it runs in): `the explorer's answer cannot be read`, `... is not of its form`, the same for
  the checker's and the reader's, `the sessions folder is missing`, `the explorer's sessions folder is missing`, `the
  stages are out of order`, `a choice of the map has no id`, `the map's choices are not a list`, `the map folder could
  not be made`, `the map folder already exists`, `the map file could not be written`, `the map file cannot be read`,
  `the map file is not JSON`, `a staging folder could not be made`, and the sentences with a part filled in by ids,
  session names, counts or an error's kind, each part only of its own kind (an id is `play` or `c` and three digits, a
  session name `e` and three digits, a count digits, and the error's kind only in the last sentence): `the new map does
  not validate (N problems)`, `the map does not validate (...)`, `the merged map does not validate (...)`, `session eNNN
  is outside the sessions folder`, `the script of session eNNN cannot be read`, `the script of ID could not be staged`
  (also `start`), `the label picture of ID could not be made`, `no choice with id ID`, `thirds names ID, which checks
  does not hold`, `guard names ID, which checks does not hold`, `the check of ID has no checker's row`, `the check
  session of ID is outside the sessions folder`, `ID and ID name one check session`, `the check of ID has no known
  level`, `nothing to replay with id ID`, `a replay session of ID is outside the sessions folder`, `a replay session is
  named more than once (by ID)`, `the check session of ID is inside the explorer's folder`, `a replay session of ID is
  inside the explorer's folder`, `a replay session of ID is also a check session` and `the map could not be saved
  (KIND)`. Any other reason of the builder is `the build failed`.
- **Stage `replay`**: `the replay failed`, and `a session left a process running`.
- **Any stage**: `cancelled`, and `the disc's time stop`, when the cancel or the disc's time is found before a stage.
  Play's check (stage `check`) also ends the run with `a session left a process running`, `cancelled` or `the disc's
  time stop`.
- **Stage `finish`**: `the run folder cannot be written`, for a run that went well but whose record or log copies could
  not be written.
- **Ending well**: `done` (stage `finish`), `no role choice` and `play has no effect` (stage `select`).

## The runner `lazymkv-menu-run`

The runner is the program the engine starts, with the logged-on user's own rights, to make one rip job's menu map with
the user's own agent program (agent mode step 5, second pull request). It does everything the user's rights are needed
for, so that the engine, which runs with raised rights on Windows, starts nothing but the runner; why is in
`docs/menu-agent/agent-harness.md` ("Who starts the agent program"). The notes are
`docs/menu-agent/step-5-engine-step.md`.

```text
lazymkv-menu-run job PLANFILE
lazymkv-menu-run rights OUT
```

Anything else prints `usage: lazymkv-menu-run job PLANFILE | lazymkv-menu-run rights OUT` and exits 2.

### `job PLANFILE`

`PLANFILE` is the plan file `menu-agent-plan.json` that the engine wrote into the job folder, a plain file of at most 1
MiB. It holds exactly 17 keys: `form` (`lazymkv menu agent job v2`), `job` (the job's ID, which is also the disc tree's
name and the run's job name), `job_dir` (the job folder), `home`, `runtime`, `disc_id_sha1`, `date`, `commands` (an
object with `explorer` and the roles that have their own command), `env` (names of variables, never values), `menu` (the
program bound as `lazymkv-menu`), `worker` (the text recognition worker), `keep_days`, `profile`, and four that a
runtime file of the second form needs and that are all `null` for one of the first (MR3-R9): `launcher`, `java_home`,
`java_version` (the version the engine read, such as `1.8.0_471`) and `menu_work`. A plan of the earlier form
`lazymkv menu agent job v1` is refused. A plan that cannot be read, is not of its form or is of another form prints
`lazymkv-menu-run: ` and one of the sentences `the job plan cannot be read`, `the job plan is not of its form`,
`the job plan is of another form` on standard error and exits 15.

The program reads the plan, then looks for the **stop file** `menu-agent.stop` in the job folder twice a second on a
thread of its own and, when it is there, cancels the job. A cancel ends a role and a session at once, but never the wait
after a role (see "The time stops and the limits"), which can last up to 570 seconds with a runtime of the second form
(a session's 300 seconds and 270 more) and up to 420 with one of the first. A stop that comes while that wait is running
is not answered until it ends, so the engine, which waits 20 seconds after it asks the runner to stop, ends the runner
first. Then no end record is written: the disc tree `ROOT/disc/<job>`, the sessions `ROOT/run/<job>` and the run's
folder `HOME/<job>` (which has no end record) stay until a later runner's clean-up removes what a cut-short job left
(below).

It runs the job and prints its lines, each starting with `JOB ` or one of the run's own (`ROLE`, `STAGE`, `RUN`), on
standard output; nobody reads them, since the engine gets no stream from a program started with the user's rights.
Its exit code says how the job ended:

| Exit code | Stage | When, and the sentence |
|---|---|---|
| 0 | any | The job's **end record** was written, whatever the job's own end (its `ok`, `stage` and `reason` are in the record) |
| 10 | `rights` | This process has raised rights: `the runner has raised rights` |
| 11 | `plan` | `the job's name is refused` |
| 12 | `plan` | `the work folder cannot be made` |
| 13 | `plan` | `another agent run is going` |
| 14 | `plan` | `a folder of this job exists already` |
| 15 | `plan` | The plan file does not read, is not of its form or is of another form: `the job plan cannot be read` (the code stands for all three sentences above) |
| 16 | `plan` | The plan is refused whole before anything is made: `the job plan is refused` |
| 2 | none | Any other ending without an end record (the end record could not be written), and a usage error |

None of 10 to 16 writes an end record, since each ends the job before `HOME/<job>` is this run's own; the engine reads
the code and writes the stage and the sentence of the row into `job.log`. The stage `plan` also checks the plan whole
(below).

HOME, the plan's `home`, is the runner's work folder: `%LOCALAPPDATA%\lazymkv\menu-agent` on Windows and
`<data folder>/menu-agent` where the engine is not raised. The job runs in these stages, and a refusal in any of them
ends the job there with a fixed sentence:

| Stage | What | Sentences |
|---|---|---|
| `rights` | Refuses to work when this process has raised rights. No end record: nothing was made, so `end.json` never holds `rights`. Exit code 10 | `the runner has raised rights` |
| `plan` | The job's name must be a plain name, and so must `<job>.first`. The plan is checked whole (below), before anything is made. HOME is made. `HOME/run.lock` is locked without waiting. `HOME/<job>` is made and, first of all in it, the runner's mark `runner.json`. No end record is written for a refusal in this stage, so `end.json` never holds `plan`. Exit codes 11 to 14 and 16 | `the job's name is refused`, `the job plan is refused`, `the work folder cannot be made`, `another agent run is going`, `a folder of this job exists already` |
| `runtime` | Reads the runtime file. For one of the second form it makes the menu work folder, that one folder only: its parent must be there, and a link or a file of that name is refused. Refuses a HOME inside the runtime's root, a root inside HOME and a job folder inside HOME (in the second form the programs' folder and the menu work folder each count as a root); removes what earlier jobs of this HOME left (below); checks the runtime's files against their hashes | the runtime file's refusals, `the job plan does not fit the runtime file` (the second form, and a plan without its places), `the menu work folder cannot be made`, `the work folder lies inside the runtime's root`, `the runtime's root lies inside the work folder`, `the job folder lies inside the work folder`, `the runtime's files changed` |
| `set-up` | The second form only (MR3-R11). Runs `LAUNCHER --setup --work WORK`, which makes the container's profile, or finds it there, and takes the container's entries off the profile's own folder and key. It is asked for at every job. Each try is ended after 60 seconds; a busy launcher is tried again as for a session. Only exit 0 with a last line that begins `SBRUN setup ok ` and holds no `left_out=` counts. A line of a launch (`SBRUN rc=`) with `call=` and `error=`, which the launcher prints when it fails before it knows what it was asked for, is read as that failure | `the container profile could not be made (call=NAME error=E)`, `the launcher was busy`, `the launcher gave no answer` (no such line, an `ok` line with another exit code, or a launcher that did not start or was ended) |
| `tree` | Makes `ROOT/disc/<job>` from the job folder's `nav` and `menu-files` and `files.json` (the same tree `menu tree` makes), and computes the listing signature | the tree's sentences |
| `first-session` | Plays one session of 60 seconds, `<job>.first/s1`, with the script `wait 3000` then `state`. It counts when it ran and left no process. No agent is started unless it counts | `the menu runtime did not play a first session`; with a runtime of the second form the sentence goes on with the cause in parentheses (below) |
| the run's stages | `run_disc` as the verb `menu run` runs it, with the plan's commands, the player's profile (region `A`, country `us`, `eng` for the menu, and since 2026-12-28 the user's first languages for audio and subtitles) and the variables the plan names that are set in the runner's own environment, the disc ID and the listing signature in the map, and no `--keep-sessions` | the sentences of "Every fixed sentence a run can end with" |
| `clean-up` | Removes the disc tree, whatever the end. Also the stage of the record that prunes a cut-short job | `the run was cut short` |

The **check of the plan** in stage `plan` runs after the name check and before HOME is made, in this order, and the
first that fails ends the job: `home`, `job_dir` and `runtime` are full paths; the commands pass the same check as the
verb `run`'s (`AgentCommands::check`, whose fixed sentences are in "Every fixed sentence a run can end with"); `date` is
of the form `YYYY-MM-DD`; `menu` and `worker` are existing regular files; `launcher`, `java_home` and `menu_work` are
all there and full paths, or all `null`, and then `java_version` is `null` too. The runner prints one line `JOB plan
refused: <which>`, where `<which>` is one of the words `home`, `job_dir`, `runtime`, `date`, `menu`, `worker`,
`launcher`, `java_home`, `menu_work` and `java_version` (the plan's key) or the fixed sentence of the command's check,
and ends with the stage `plan`, the sentence `the job plan is refused` and exit code 16. It makes nothing (no HOME, no
lock, no tree) and starts no agent.

The **cause of a failed first session** (second form) stands in parentheses after `the menu runtime did not play a first
session`:

- the words of the launcher's last line, `cause=WORD rc=N`, then `call=NAME error=E` or `reason=WORD`, then
  `revoke=failed` and `left=N` when they apply; for example `(cause=setup rc=70 call=CreateProcessAsUserW error=267)`.
  The words of `call=` and `reason=` are listed in `docs/menu-agent/runtime-step-2-launcher.md`;
- `no line`, when the launcher ended without one;
- the refusal's own words, when the session was refused, for example `(a session's folder could not be removed)`.

The **listing signature** is the SHA-256, as lower-case hex, of one line `path|size` for every file of the job's
`files.json`, the paths as the listing spells them, the lines sorted by their bytes, each ended by a line feed. A map
made from a capture carries the capture tool's own form of it (`docs/menu-maps/format.md`, Identity); the two forms
give different values for one disc.

The **end record** `HOME/<job>/end.json` is written last, with the lock still held, whenever `HOME/<job>` could be made:
`{"form": "lazymkv menu agent job end v1", "ok", "stage", "reason", "seconds"}`, where `stage` is `runtime`, `set-up`,
`tree`, `first-session`, `clean-up` or one of `run.json`'s stages (never `rights` or `plan`, which write no record) and
`reason` is a fixed sentence (or `done`), with the launcher's words where a row above says so. The record holds no path,
label or anything an agent wrote. The run folder is `HOME/<job>/run`, laid out as in "The run folder"; its map is
`HOME/<job>/run/map/menu-map.json`. The engine reads these two files back, and nothing else of the run.

**What the runner removes, and when.**

- The disc tree `ROOT/disc/<job>`, at every end it reaches after the tree was made.
- The run's session folders, after their logs are copied (the verb `run`'s rule).
- The first session's folder, whatever its end.
- With a runtime of the second form, `WORK/kept` whole, before the runtime's files are checked: the copies in it are of
  sessions of earlier jobs. It is removed under `WORK/run/session.lock`, never through a link. A job of another HOME on
  the same menu work folder loses its copies there too. The menu work folder itself stays (`agent-harness.md`, "Taking
  the mode's set-up away").
- Under the lock, after the runtime file is read and before its files are checked, for each folder of HOME that the
  runner marked (a real folder with a plain-file `runner.json` of form `lazymkv menu agent job folder v1` naming that
  folder; a link, a file or an unmarked folder is never touched, whatever its age; the running job's own folder is
  skipped):
  - A folder with **no end record** is a job that was cut short. Its leftovers are removed by name: the disc tree
    `ROOT/disc/<job>`, the part folder of a tree whose making was cut short `ROOT/disc/<job>.lazymkv-new`, the session
    folders `ROOT/run/<job>` and the first session's folder `ROOT/run/<job>.first`. Once none of them is left, the
    folder gets the end record `clean-up`, `the run was cut short`, so that the next clean-up does not look again.
  - A folder **with an end record** is not looked at for leftovers: a job that ended removed its own, and what it could
    not remove (the disc tree that `JOB the disc tree cannot be removed` names, sessions kept on purpose) stays.
  - A folder whose newest file is older than `keep_days` days is removed whole. A cut-short folder is removed only once
    its leftovers are gone; a folder with an end record is removed even when its tree or sessions are still there.
  It prints `JOB pruned cut-short=N old=M` when it did anything (`N` counts the folders with no end record, `M` those
  removed by age). The caller holds HOME's lock: the clean-up takes none.

It prints `JOB variables-left-out=N` when names of `env` were left out, `JOB the disc tree cannot be removed` and `JOB
the end record cannot be written` for those two failures.

### `rights OUT`

Writes one line to the file `OUT` and exits 0: `raised=yes` or `raised=no`, and on Windows ` session=<n>` (the number
of the logon session, or `unknown`), both asked of the operating system. A file that cannot be written prints
`lazymkv-menu-run: the file cannot be written` and exits 2. It is for the proof on the Windows machine: started the way
the engine starts the runner, it says what rights and session the runner got.

## The verb `menu user-start`

```text
lazymkv-dev menu user-start [-h] PROGRAM [ARG ...]
```

Starts `PROGRAM` the way the engine starts the runner, with the logged-on user's own rights (on Windows with the
desktop shell's process as the parent; elsewhere as a plain child), in `PROGRAM`'s own folder, with no variable beyond
what that start gives, and waits for it. `PROGRAM` is the program's file, `.exe` included on Windows, and must be a
program file, never a `.bat` or `.cmd`; it is made a full path against the current folder. Every word after it is the
program's, words that start with a dash too; only `-h` or `--help` directly after `user-start` is the verb's own.
It prints `started` as soon as the program runs, then `exit CODE` when it ends (`exit none` when it ended without a
code); the program's own output is not shown. It exits 0 when the program was started and waited for, whatever its code,
and 2 for a missing `PROGRAM` (a usage error), a failed start (the sentence of `UserStartError` after `lazymkv-dev menu
user-start: ` on standard error) or a failed wait (`the wait failed: <kind>`). The sentences of a failed start are `no
desktop of the user was found`, `the desktop belongs to another user or session`, `the desktop's own program has raised
rights`, `the started program did not get the user's ordinary rights and was ended` (the new process was created, but
its own token showed another user, another session or raised rights, so it was ended before it ran) and `the start
failed: <kind>`. It is for the proof of that start on a Windows machine, with `lazymkv-menu-run rights OUT` as the
program, and for nobody's daily use.
