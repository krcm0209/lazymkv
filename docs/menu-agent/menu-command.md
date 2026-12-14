# The agent's command, the runtime file and the layout

This document describes the part of agent mode that lets an agent program play a disc's menu without touching
anything else: the runtime file that tells lazymkv where the contained runtime is, the layout of the folders a session
uses, the one command `lazymkv-menu` that the agent runs, the state file that binds the command to one role, and the
three developer verbs `tree`, `replay` and `bind` of `lazymkv-dev menu`. It is written from the code of
`lazymkv-tools::menu_run` (`runtime.rs`, `session.rs`, `launch.rs`, `command.rs`, `replay.rs`, `tree.rs`) and the verbs
in `crates/dev/src/cmd/menu_run.rs`. The notes of the pull request that built it are
`docs/menu-agent/step-4-session-tool.md`. The rulings named here (ST-n, Tn-n) are listed there with their costs.
Every example below is made up.

## What the pieces are

- A **runtime** is the owner's own build of a launcher, a driver and the files they need. lazymkv does not build it
  here and knows it only through the runtime file. The launcher contains the driver; the driver plays a disc's Java
  menu headlessly from a key script and writes a log and pictures.
- A **session** is one script played once on one disc tree. It has a folder of its own.
- The **command** `lazymkv-menu` is the one program an agent is allowed to run. It plays or checks sessions of one job
  for one role and counts them.
- A **role** is `explorer` (writes scripts and plays them) or `checker` (runs a map's stored scripts by id and gets
  one picture of each back).

Nothing in this part starts an agent program. A session needs a launcher, and this pull request does not ship one:
the runtime file names where the owner put it.

## The runtime file

One JSON file (ST-6), a plain file with one link and at most 1 MiB, read with exactly these keys and no others:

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

The command line the launcher gets, in order (`launcher_args`): for `last-line` only, `--time-cap T` where `T` is the
session's seconds plus the grace (60 s); then `launcher_options`; then the disc tree, the session folder, the driver,
the disc tree, the session folder again, the session's `script.txt`, `-maxsec M`, `-persist` with the session's
`state`, and the player's profile as `-region R -country C -menulang L -audiolang L -pglang L` (ST-10). The launcher
runs with the runtime's root as its working folder, at normal priority (ST-14). On Unix it gets nothing of the
caller's environment: its only variable is `PATH=/usr/bin:/bin` (FW-2). On Windows it gets the few variables the
platform's process guard passes to every child (`CHILD_ENV_NAMES`). It is ended by lazymkv after `M` plus
the grace (`exit-code`) or `M` plus twice the grace (`last-line`), or at once when the caller cancels. Each of its two
output streams is kept in memory, the last 8 MiB. A session is given 300 seconds by default and 1 to 3,600 at most.

**A requirement on a launcher of the `last-line` kind (T3-1).** lazymkv takes the last line that starts with `SBRUN
rc=` of the launcher's standard output as the launcher's verdict. The launcher therefore must not pass the contained
program's output through to its own standard output: a disc's program that could print such a line could say that a
session ran and how it ended. The Windows launcher writes the program's output into the session folder unless it is
asked to show it; a runtime file must not ask for it (no `--show-output` among the `launcher_options`). Nothing in the
code checks this. If a runtime file broke it, the harm would be one session counted as run; the effect of a session is
read from its log, never from that line.

## The layout (ST-7)

Everything a session touches is under the runtime's root:

```text
ROOT/disc/NAME                    a disc tree: the files a rip job kept, and a stand-in for every video clip
ROOT/run/session.lock             held (an exclusive file lock) while a launcher runs, so sessions of one root never
                                  overlap while the launcher runs
ROOT/run/JOB/FOLDER/SESSION       a session
```

`NAME`, `JOB`, `FOLDER` and `SESSION` are plain names. `FOLDER` is the role's folder (`explorer-1`, `checker-1`) or a
replay's (`replay-N`). `SESSION` is `eNNN` (an explorer's, three digits from `e001`), `v-ID-K` (a checker's run `K` of
the id `ID`) or `ID-K` (a replay's run `K` of an entry). A session is given as two or three plain names, `JOB/SESSION`
or `JOB/FOLDER/SESSION`. The Windows launcher takes the disc and the session folder only under its root's `disc`, `run`
or `test` folder, at most four folders below the root, with no space and in the folders' exact letter case (the
Windows step's measurements); this layout meets that.

Before a session is made, in this order: the names are checked; `ROOT/disc` and the disc tree must be real folders
(else `the disc is not a folder of the runtime`); no existing part of the session's path below `ROOT/run` may be a link
or anything but a folder; no folder above the session may hold `log.txt` or `script.txt` (a session must not be inside a
session); the session folder must not exist; `ROOT/run/session.lock` is taken; the folder checks are made again; and the
runtime's files are checked against their hashes, under the lock, just before the start (A-M3). The check and the start
are still not one atomic step: a file changed between them is not seen. The session folder is then made, with
`script.txt` as a byte-for-byte copy of the script, written new. A refusal at any of these steps makes no session
folder and leaves the lock free.

### The disc tree

`lazymkv-dev menu tree` makes `ROOT/disc/NAME` from a job's folder (below). It is the files the job kept under `nav/`
and `menu-files/`, copied to the same paths, and an empty sparse file for every clip that the job's listing names under
`BDMV/STREAM`, of the listed size, so that a player finds a clip of the right length and the tree takes no space for it
(ST-18). On Windows a stand-in is marked sparse before it gets its length, and a file system that refuses the mark (FAT,
exFAT) refuses the tree. A tree is a copy under the runtime's root; it is not used where the job keeps its files.

### What a session folder holds afterwards

- `script.txt`: the script, as lazymkv wrote it.
- `log.txt`: the driver's log (read up to 64 MiB). The driver runs a disc's own program, so the log is untrusted text.
- `state`: the driver's persistent storage for the session.
- `SHOT.png` and `SHOT_half.png` for each picture the driver wrote as `SHOT.ppm` (a shot name is one or two lower-case
  letters and one to three digits): the full frame and its half size (a 1920x1080 frame gives 960x540). The `.ppm` is
  removed. At most 500 pictures are converted; a picture that is not a plain file with one link, is larger than 4,096 on
  a side, is not a picture or has an output that exists already is left as it was. A replay converts nothing: each
  `.ppm` with a shot name is removed without being converted (ST-11). A `.ppm` under any other name is not touched in
  either case, so a replay of a map whose shots are named otherwise leaves its pictures in the folder.
- `stdout.txt`, with `exit-code` runtimes only: the launcher's kept standard output and then its standard error. With
  `last-line` runtimes the launcher writes the program's output into the folder itself.
- Whatever else the contained program wrote. Everything in the folder is untrusted: lazymkv looks at it without
  following a link and reads a file only if it is a plain file with one link.

The session's end, as the command and the replayer read it (`SessionEnd`): the result code (the last line's `rc`, or
the launcher's exit; `-9` when lazymkv ended it in the `exit-code` form; `-1` when there is none), the cause, the
processes left (`left`, at least 1 when an output stream outlived the launcher), the seconds, and whether the session
**ran**. When the session folder is no longer a real folder after the launch (a link or nothing stands there), nothing
is read from it and the end says the folder was **replaced**; a folder that is still a real folder but cannot be listed
is not that, and gives only reasons for what could not be read.

### What counts as not run (ST-16)

With a last line, a session did not run when the cause is `refused`, `folders` or `setup`, or the result code is 66 (the
driver could not prepare Java). Without a last line (`exit-code`), a session did not run when the folder holds no
`log.txt`. If a `last-line` launcher printed no last line, the cause is `killed` when lazymkv ended it (the session ran
and its time ran out) and `setup` otherwise (a launcher that ended without its line did not run). A session that did not
run is not counted against the agent and is written into the state as a fault (below).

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
   as inside). Nor may the work folder lie inside the runtime's root (FW-4).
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
the start plus the session's seconds plus 120. The mark is cleared when the session ends. The mark's time is taken
before the wait for the root's lock (B-M4), so a session that waited long for the lock and whose command was then
killed can outlive its mark.

A command that was killed leaves its mark (and, if it was killed after the launcher started, perhaps a session that is
still running). Nothing here catches a signal. The next command finds the mark when it takes the lock, prints `waiting N
s for an earlier session to end` and sleeps until `T`, never more than the session's seconds plus 120 from now whatever
the file says; a mark without a readable `until` is waited out for the whole bound. The wait is only in `play` and
`check`, after the runtime check; `status` never sleeps for a mark, though it waits for the lock like every verb. After
a killed command the next one waits for up to the session's seconds plus 120 (7 minutes at the default 300). Nothing is
taken back for the dead command's session.

A session that **did not run**, or that `run_session` refused, is taken back: `used` and a check's session name are
given back, but never the session's number (the next session gets a new number). The refusal printed is `the session
could not be started` (a session folder that exists already is refused as `session eNNN already exists`), and for a
session that did not run or was not started the state's `fault` says why. A session that ran and left a process behind
(`left` 1 or more) is counted and printed as usual, and `fault` is set to `process left` so that the caller can stop the
role (T5-1). The runtime file is read once before each session; one that does not read, whose hash is not `runtime_sha`
or that does not parse is the runtime stop (`STOP: the menu runtime changed`, exit 69), and nothing is counted.

### The state file

A JSON object of exactly these 18 keys, at most 1 MiB; a state with a missing, extra or ill-typed key is "not bound".
Every value is read within bounds, so no content makes the command panic; what the state names (runtime file, work
folder, scripts) is trusted. This example is made up:

```json
{
 "form": "lazymkv menu command state v1",
 "role": "explorer",
 "runtime": "/made-up/runtime.json",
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

- `form` is `lazymkv menu command state v1`. `role` is `explorer` or `checker`.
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
```

Plays every scripted entry of the map folder `MAP` again, `N` times each (1 to 9, 3 when not given), as the sessions
`JOB/replay-N/ID-K` of the runtime (`N` is the first free folder number, `K` the run). The player's profile is the map's
`made.profile`, each session gets the map's script byte for byte, and a replay converts no picture (a picture whose
name is not a shot name stays in the session folder; see "What a session folder holds afterwards"). A run is never
played again to make it agree (ST-13). It prints one line for each entry, `ID VERDICT runs=N seconds=S`, where
`VERDICT` is:

- `equal`: every run gives the map's stored effect;
- `differs`: the runs ran, gave effects, and at least one is not the stored effect;
- `no-effect`: a run that ran gives no effect;
- `not-run`: a run did not run, or there is none;
- `no-stored-effect`: the map's entry has no stored effect to compare with.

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
`the program lazymkv-menu was not found beside lazymkv-dev`, `the program file cannot be read`, `the map cannot be
read`, `no id has a script in the map`, `the disc, the job and the folder must be plain names`, `the cap must be at
least 1`, `the runtime file does not read`, `the command folder must not be inside the work folder`, `the work folder is
inside the command folder`, `the runtime file is inside the work folder`, `the runtime root is inside the work folder`,
`the map is inside the work folder`, `the work folder is inside the runtime root`, `the program is inside the work
folder`, `the role's folder exists already`, `the disc is not a folder of the runtime`, `the command folder cannot be
made`, `the command folder holds the program or the
state file already`, `the work folder already holds a file this bind would write`, `the work folder cannot be prepared`,
`the program cannot be copied`, or a refusal of the state's own binding (`the state file ...`). A usage error (a missing
argument, a role that is not `explorer` or `checker`, a `--cap` below 1, a `--maxsec` outside 1 to 3,600, an empty id in
`--ids`, or an id that is not letters and digits only, such as one with a space) exits 2.
