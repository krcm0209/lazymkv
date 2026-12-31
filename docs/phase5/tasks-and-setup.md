# Phase 5a, PU-10: the tasks and the set-up commands

These are the notes of the installer's fourth pull request (krcm0209/lazymkv#153), built on the branch
`claude/installer-pr4-tasks-and-setup`. The plan is
`docs/superpowers/plans/2026-12-30-installer-pr4-tasks-and-setup.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 5.3 to 5.7 and 6.5.

It builds what Setup calls. Setup itself came with pull request 5, and [its notes](installer.md) say what it does.

## What was built

| Part | Where | What it does |
|---|---|---|
| Task Scheduler's interface | `crates/platform/src/win/task_service.rs` | Reads, makes and removes a task and a folder |
| The steps for the tasks | `crates/platform/src/tasks.rs` | `--install-tasks` and `--remove-tasks` |
| `--quiet` | `Said` in `crates/app-model/src/start.rs`, `crates/ui/src/start.rs` | Writes a refusal in place of a box |
| The event "close" | `crates/platform/src/win/instance.rs` | Ends the desktop app, in every session |
| `lazymkvctl setup` | `crates/ctl/src/setup/` | `check`, `stop`, `start`, `undo`, `who`, `forget`; decisions over `SetupPc` (`platform/src/setup.rs`, `win/setup.rs`) |
| `menu-remove` | `crates/ctl/src/menu_remove.rs` | `--runs`, and a number for each step that can fail |
| The lists | `crates/core/src/data_folder.rs` | What lazymkv writes in its two folders in `C:\ProgramData` |

## The tasks

`--install-tasks` looks first, at an earlier task `lazymkv-engine` and at the folder `\lazymkv`, and changes nothing
until both pass. A folder is ours if Administrators or SYSTEM own it and the user's ordinary rights can't write to it.
One that is not ours is emptied of our two tasks, removed and made anew with `tasks_folder_sddl`: the user may read it
and start what is in it. Then come the app's task, the engine's, and the removal of the earlier one.

`--remove-tasks` removes the app's task, the earlier one, the engine's, and the folder if it is empty.

With `--quiet` a refusal is one sentence on standard output, in UTF-8. The exit code is 1, or 2 for an argument that
`lazymkv.exe` does not know.

## `lazymkvctl setup`

The exit codes are 0 done; 1 refused or failed, with the sentence on standard output; 2 wrong arguments; 3 lazymkv is
working on a disc (`stop` alone); 4 not on Windows.

**`check [--installed VERSION]`** changes nothing. The first of these that holds is the answer:

1. no administrator rights;
2. a Windows build below 22000, or a processor other than `AMD64`;
3. the account that is signed in is another than the user who runs Setup (with Administrator protection, the user
   behind the hidden account);
4. a task of lazymkv belongs to another account that is not gone;
5. the earlier task has a data folder of its own;
6. an ordinary program can change the program's folder, or `bin`, `resources`, `menu-runtime` or `licenses` in it;
7. the engine would refuse the data folder; the sentence says why, and to rename the folder;
8. a newer version was installed, or used the data folder last (`last-version.txt`).

`check --remove` asks for 1 and 4 only.

**`stop [--wait | --force] [--remove] [--watch PID]`** looks every half second which programs run, in all sessions. It
asks an engine that runs each time, and tells an app without an engine to end. It is done when two looks in a row find
neither; the very first look is enough alone. It gives up after 3 minutes without an answer from an engine that runs,
and 15 seconds after the engine's end if the app still runs. A connection that breaks after the engine's snapshot
starts the 3 minutes anew. Without `--remove` the engine gets the reason `update`. With `--watch` it ends with code 1
as soon as that program ends, and the engine takes a waiting stop back.

Since pull request 5, `stop` also takes `--answer FILE`. It holds FILE open while it runs, and at the end writes the
exit code, a line feed and the sentence into it. It looks four times a second for `FILE.end`, and ends with code 1 when
that is there. FILE then stays empty. Setup uses this to wait beside its own window.

**`start`** runs the engine's task and waits up to 3 minutes for an engine with this version's number. "lazymkv is still
starting." is code 0. If no engine appears within 30 seconds, or one that ran ends, it fails, with the reason from
`start-refused.json` if that is from this start.

Since pull request 5 it asks for the start again every 5 seconds while no new engine was seen, since Windows takes a
start of a task whose program has just ended and does nothing (IN-E1). An engine that ran before the start is the old
one until it is gone. While it is there, a start that Windows refuses is no failure: somebody may have started that
engine by hand, or switched the task off, and what counts is whether it answers.

**`undo [--all]`** does nothing while the engine or the app runs. It starts `lazymkvctl menu-remove` with the user's
ordinary rights (up to 2 minutes), then deletes the app's files by name. With `--all` it also starts
`menu-remove --runs`, deletes the stored passwords, and deletes what is on the list in the data folder. It goes on
after a failure and ends with code 1 and a line for each thing that is left.

**The folders that the user chose stay.** `undo --all` reads the four roots from `settings.json`. A folder of the list
that is a chosen folder, or holds one, stays whole and is named, and `settings.json` stays with it. A chosen folder is
recognised by name, and else by where both paths lead. With settings that can't be read or understood, nothing in the
data folder is deleted.

**`who`** and **`forget`** came with [Administrator protection](administrator-protection.md). `who` prints the user's
name, which Setup shows. `forget` deletes the stored passwords of the account that runs it. With the protection
`undo --all` also starts `forget` as the user.

**`menu-remove`** ends with 10 to 18, one for each step that can fail; `why` in `menu_remove.rs` has the words, and
`docs/menu-agent/agent-harness.md` the table. `--runs` deletes only the runs' folders, never through a link.

## The plan's rulings

The plan has them in full. Where the code differs, the line says how.

- **TS-R1.** Tasks and the folder are made, read and removed through Task Scheduler's interface; a start and the look
  whether a task is on stay with `schtasks.exe`.
- **TS-R2.** Only 0x80070002 and 0x80070003 mean "not there".
- **TS-R3.** An installation looks at the earlier task and the folder before it changes anything, and removes the
  earlier task last.
- **TS-R4.** A folder is ours by its owner and by what ordinary rights can write; one that can't be judged is not ours.
- **TS-R5.** Something else in the folder stops an installation only if the folder has to be made anew.
- **TS-R6.** A removal takes the engine's task after the others, then the folder; a folder that holds something else
  stays, and so does one that holds something Windows does not show (TS-E2).
- **TS-R7.** Any `--data` in the earlier task's arguments counts, and so does a beginning of the word such as `--dat`.
- **TS-R8.** CI answered: a task that leaves out administrators can't be read or removed, so "Windows does not let
  lazymkv remove the task *name*." is the error, with Windows' code.
- **TS-R9.** With `--quiet` and a task word every refusal is written and no box is shown.
- **TS-R10.** `crates/ui/tests/quiet.rs` reads the sentence through a pipe from the real program, and passes in CI.
- **TS-R11.** The event is `Global\lazymkv-app-close`, since a `Local\` name is one session's.
- **TS-R12.** Only administrators may set it, and the app starts without it; the line in `app.log` also names Windows'
  refusal as a cause (TS-E13).
- **TS-R13.** The app ends at once and asks nothing.
- **TS-R14.** Who is signed in is the user of Setup's own session; if Windows does not say, the check passes.
- **TS-R15.** An account is gone only when Windows says so. Where a task names an account that Windows can't look up,
  the sentence shows that name and not a number, and the program's own full name counts as its own account. A name that
  Windows does not know refuses nothing. Now and then Windows says "gone" of an account of a domain that it can't reach
  (see the limits below).
- **TS-R16.** A removal checks administrator rights and whose the tasks are.
- **TS-R17.** An entry that goes while `setup check` looks at the data folder is no reason to refuse.
- **TS-R18.** The installed version comes as `--installed`, the last one from `last-version.txt`; a version without a
  number, or 0.0.0, refuses nothing.
- **TS-R19.** What runs is told by the programs' names, in all sessions.
- **TS-R20.** `setup stop` asks again every half second; it also wants two looks in a row with nothing running (TS-E11).
- **TS-R21.** An update gives the reason `update`, a removal none.
- **TS-R22.** `--watch PID` ends `setup stop` when that program ends.
- **TS-R23.** `setup start` takes a refusal's reason only if it is not older than this start, and another version that
  answers is a failure.
- **TS-R24.** `menu-remove` has the exit codes 10 to 18; 2 and 4 stay.
- **TS-R25.** `setup undo --all` starts `menu-remove` and `menu-remove --runs`, so one failure does not hide the other.
- **TS-R26.** If nothing of agent mode is there, a start that fails is not reported.
- **TS-R27.** The lists are constants in `core`, and the engine's test kit holds the data folder against them at the end
  of every test with an engine.
- **TS-R28.** `setup undo` does nothing while lazymkv runs, or when Windows does not say what runs. It looks again
  before it deletes in each folder, and deletes nothing in a folder that the engine or the app would refuse, or that it
  can't hold (TS-E14).
- **TS-R29.** One line for each thing left, with its place where there is one to name.
- **TS-R30.** The app design's 7.1 and 7.3 are not changed here.

## The rulings made while it was built

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| TS-E1 | `setup stop` tells the app to close at each look, not once: the event is away for a moment when one copy of the app takes over from another. | Nothing. |
| TS-E2 | `delete_folder` gives false for a folder that is not empty, since Windows does not list a task that administrators may not read. A removal leaves such a folder, which is no failure; an installation that has to make it anew says that the folder holds something Windows does not show. | The two tasks are gone by then, and the error says so. |
| TS-E3 | A look at one of the tasks that fails ends an installation before anything changes, with the sentence of TS-R8: it would have to remove the task anyway. | The words are off when Task Scheduler itself does not answer; the detail shows it. |
| TS-E4 | Plain `menu-remove` goes on working through a link in the place of `%LOCALAPPDATA%\lazymkv`, since agent mode works behind it with the user's own rights. `--runs` deletes nothing behind one. | A real `menu-work` behind such a link is deleted. |
| TS-E5 | Every error after a folder that is not ours was emptied ends with `; now missing: …`, the tasks that were there and are not made anew. | A longer sentence. |
| TS-E6 | A removal whose folder step fails says `; its tasks are removed`. | Nothing. |
| TS-E7 | A task that can't be read, or not to its end, makes the look at the tasks fail, also before a removal. | A removal is refused where only the earlier task's end is unreadable. |
| TS-E8 | `undo --all` reads the chosen folders from `settings.json` and keeps what holds one: the design promises that they are never touched, and the settings can name a folder inside the data folder. With unreadable settings nothing there is deleted. | A removal leaves more behind in rare cases. |
| TS-E9 | `settings.json` stays while a chosen folder stays, or a second removal would not know the folder. | A new installation finds the old settings. |
| TS-E10 | The engine leaves `<data>\work` alone at its start when a chosen folder is it or lies in it, when a chosen folder has no whole path, or when the settings can't be read. Else the first start after a new installation would delete what `undo` kept. This is outside the plan, and amends part 3.5 of the phase 2 design. | A crashed step's files stay and take room. |
| TS-E11 | `setup stop` wants two looks in a row with nothing running, since an engine that Task Scheduler is just starting is in no list yet. | Half a second more. |
| TS-E12 | A connection that breaks after the snapshot starts the 3 minutes anew, however long the question was out. | See the limits below. |
| TS-E13 | The app starts whatever is wrong with the close event, and `app.log` says that Setup cannot end it. | Setup can't end that app; the user has to. |
| TS-E14 | `setup undo` holds a folder open while it looks at it and deletes in it, and keeps a file of its own, `lazymkv-removal`, in it for that time. It deletes nothing where no folder is, and refuses one that the engine or the app would refuse. Since 2026-12-30 that is also one that others may change (`small-protections.md`). Any user may make folders in `C:\ProgramData`, so a look by the path says nothing about the folder that a later deletion by the same path reaches: a junction can come in between. A held folder can't be renamed or deleted. The file is there since a program that opened the folder before, for its attributes or its access list alone, does not show in Windows' sharing and could still make a junction of it, but only while the folder is empty. | A folder that another program has open to change it, or whose rights were opened by hand, stays and is named. |

## What CI answered

**The maker of a folder** (the design, 6.5, point 5). A folder that the user made with ordinary rights is not ours, and
the user can make a folder in it. Removed and made anew with our rights, it refuses `CreateFolder` and `DeleteFolder`
of the same user with 0x80070005. (`RegisterTask` as that user was refused in both folders, so it proves nothing.)

**A task that leaves out administrators** (TS-R8). It is registered, owned by the user. After that `GetTask` and
`DeleteTask` give 0x80070005, `GetTasks` does not list it, and `DeleteFolder` of its folder gives 0x80070091. A task
owned by SYSTEM can't be registered (0xd000005a). **A folder** that leaves out administrators counts as not ours and is
removed and made anew.

**Also:** a folder is made anew while a program of its task runs, so the app's repair works; `lazymkv.exe --quiet`
writes through a pipe; `setup check` passes on the runner.

The run of `73663149`, which has all tasks, the small points of the reviews and the merge with `main`, is green on three
systems but for one test of krcm0209/lazymkv#130, a fault of ffprobe that krcm0209/lazymkv#160 has fixed since. The held
folder (TS-E14) came after it; its answer is the last run of the pull request.

## Known limits

- **Administrator protection** (a Windows 11 setting, off by default): the limit that `setup check` refused there is
  gone ([notes](administrator-protection.md); not tried yet on a PC with it). Agent mode does not work with it yet.
- `undo --all` and the engine's start go by the names in the settings. A folder that the user chose once and has changed
  since, or gave as a share of this same PC, is not recognised. The engine, unlike `undo`, does not follow a link that
  leads into `work`: asking for the real place at its start could wait for a computer that is off.
- `setup undo` does not see a program that opened one of the two folders before its rights were taken away, for the
  folder's attributes, its access list or its owner alone. Such a program can change those, and so also get at what is
  in the folder again, but can't lead the deletion elsewhere (TS-E14).
- A folder that Administrators own, that the user can move but not change, can be moved to the place of one of the two
  folders. `setup undo` takes it for lazymkv's own and deletes what has one of lazymkv's names in it, such as `backups`.
- An account of a domain that Windows can't reach can count as gone (TS-R15). Another administrator's Setup then takes
  over the tasks of that account.
- Setup that a deployment tool runs as SYSTEM in session 0 would make the tasks for SYSTEM.
- The engine's own words, such as `(design part 3.5)`, and raw account numbers can reach the user through `setup check`
  and a refused `--wait`. Pull request 5 did not change them.
- An engine that stays up and drops each connection after its snapshot would keep `setup stop` going. No way to such an
  engine is known.

## What pull request 5 takes

It took all of this. What it built is in [the installer's notes](installer.md).

| Setup's step | Calls | On another code than 0 |
|---|---|---|
| Look | `setup check --installed <its own entry>` | 1: show the sentence, end with 7 |
| Stop | `setup stop --watch <pid>` | 3: the box "Wait" / "Not now", then `setup stop --wait --watch <pid>`; silent: end with 7. 1: show the sentence, run `setup start`, end with 7. The answer of `setup start` is shown after "Not now" if lazymkv could not be started again (IN-E8) |
| Tasks | `lazymkv.exe --install-tasks --quiet` | show what it wrote, start again what can be started, end with 100 |
| Start | `setup start` | show the sentence, end with 101 |
| Cancelled | `setup start`, if the user cancels after the stop was asked for | its answer is not shown |
| Removal | `setup check --remove`, `setup stop --remove [--wait \| --force] --watch <pid>`, `lazymkv.exe --remove-tasks --quiet`, `setup undo [--all]` | the first three stop it (after a stop that failed, run `setup start`, or lazymkv stays installed and stopped; after a task that stays, start the engine again: the design, 5.7); the last is only shown |

- The output is UTF-8. `setup check` runs from Setup's temporary folder and needs nothing beside it.
- Setup always passes `--watch <its own process id>`.
- Where `setup start` runs after a stop or tasks that failed, its answer is not shown. It asks for this version's
  number, so an old engine that came back as it should counts as a failure there. Since pull request 5 there is one
  exception: after "Not now" its answer is shown if lazymkv could not be started again (IN-E8).
- A Setup that was killed can't run `setup start`. `--watch` then ends `setup stop`, and the engine takes a waiting stop
  back.
- A stop with `--force` can take about 6 minutes 10 seconds at worst.
- `retired.txt` has nothing to do with the lists of `data_folder.rs`.
- Pull request 5 built the rest: the Inno script, `retired.txt`, the end of `scripts/engine-task.ps1`, the self-test's
  row for the older task name, CI's install job and the README.

## What only a real PC shows

For pull requests 5 and 6, since CI can't check it:

- a second account at the desktop, also when its password was given to Setup;
- the clearing of the real stored passwords;
- `menu-remove` started by a raised `setup undo` at a desktop, after a real removal;
- the event ending the app of another session;
- `setup stop --watch` ending when Setup does, also when Setup is killed. Tried on GitHub's Windows by pull request 5;
- the engine's task starting at sign-in. After an installation it starts: tried on GitHub's Windows by pull request 5;
- whether Inno Setup reads what `lazymkv.exe --quiet` writes (the design, part 16). It does: tried on GitHub's Windows
  by pull request 5.

The whole sequence with real tasks and a real engine runs in pull request 5's install job (the design, 9.1).
