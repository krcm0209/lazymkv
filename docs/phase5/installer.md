# Phase 5a: the installer

These are the notes of the installer's fifth pull request (krcm0209/lazymkv#167), built on the branch
`claude/installer-pr5-the-installer`. The plan is
`docs/superpowers/plans/2026-12-30-installer-pr5-the-installer.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), parts 4.2, 5, 7 and 9.1. What Setup calls is
described in [the set-up's notes](tasks-and-setup.md).

It builds Setup, the uninstaller and their test. The test runs on GitHub's Windows. Nothing here was tried on a real
PC, and no release has been published.

## What was built

| Part | Where | What it does |
|---|---|---|
| Setup and the uninstaller | `packaging/installer/lazymkv.iss` | One script for Inno Setup 7.1.1 |
| The build | `packaging/installer/build.ps1` | Gets the pinned Inno Setup, compiles the script, fails on a warning |
| The install test | `packaging/installer/install-test.ps1` | Runs the made Setup and its uninstaller in three parts |
| The busy job | `packaging/installer/busy-job/` | Keeps an engine at work on a PC without a drive |
| Files of earlier versions | `packaging/release/retired.txt`, `earlier.ps1` | What an update deletes, and the check that none is forgotten |
| `--answer FILE` | `crates/ctl/src/setup/answer.rs` | The answer of a long `setup stop`, in a file |
| The earlier task | `crates/platform` | The task `lazymkv-engine` no longer counts as the engine's |
| The script for the maintainer's PC | `scripts/engine-task.ps1` | Deleted. Setup does its work |

The release workflow makes `lazymkv-<version>-setup.exe` beside the zip. It is one of the files in `SHA256SUMS`.

## What Setup does

Setup asks Windows for administrator rights. It shows one page with the button "Install", then a bar, then the last
page with the button "Finish". An installation, an update and a repair take the same steps.

| Step | What runs | If it fails |
|---|---|---|
| 1. Look, nothing is changed | The folder is compared, then `lazymkvctl setup check [--installed VERSION]` from Setup's temporary folder | The sentence is shown. 7 |
| 2. Stop | `lazymkvctl setup stop --watch <Setup's process>` | A disc in work: see below. Another failure: the sentence, lazymkv is started again, 7 |
| 3. Files | The files of `retired.txt` are deleted, then every file of the release is put in place | Inno Setup's own box. 5 in a silent run |
| 4. The tasks | `lazymkv.exe --install-tasks --quiet` | The last page shows the reason and "Run this file again." 100 |
| 5. Start | `lazymkvctl setup start` | The last page shows the reason. 101 |

A run that breaks off after step 2 starts lazymkv again (`StartAgain` in the script), before it shows a box.

| Exit code | Means |
|---|---|
| 0 | Done |
| 1 | Setup did not begin: another Setup or removal is open, or Windows or the processor is wrong |
| 2 | Cancelled on the page before the installation, or "No" to Windows' question about administrator rights (source) |
| 5 | A file could not be replaced |
| 7 | Refused, or a disc is in work. Nothing was changed |
| 100 | The files are there, the tasks are not |
| 101 | The files and the tasks are there, the engine did not start |

Codes 3 and 4 are Inno Setup's own, for a fatal error. 1, 2, 3 and 4 are read from Inno Setup's help and source. Of
them the test meets 1, for a second Setup.

**A silent run** is `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`. It asks nothing and does not wait for a disc. Without
`/SUPPRESSMSGBOXES` Inno Setup itself shows a refusal in a box (source). Every sentence of ours goes to the log.

### While lazymkv works on a disc

A box shows the sentence of `setup stop` with the buttons "Wait" and "Not now". A removal also has "Stop now", with the
line "lazymkv gives up the disc it is working on. You can put it in again later."

After "Wait", Setup shows a small window: "lazymkv is finishing its current step. Then the update goes on by itself.
You can use this PC meanwhile." It has the button "Not now". After "Stop now" the window says "lazymkv gives up the disc
and stops. This can take some minutes." It has no button.

After "Not now" Setup says: "Nothing was changed, and lazymkv goes on with the disc. Run this file again at any time."
A removal says: "Nothing was removed, and lazymkv goes on with the disc."

**How the window waits.** Inno Setup turns its own window off while it waits for a program. So the script starts
`setup stop --wait ... --answer FILE` without waiting for it, and looks at FILE twice a second.

- `lazymkvctl` holds FILE open while it runs, so nobody else can read it. At the end it writes the exit code, a line
  feed and the sentence.
- "Not now" writes `FILE.end`. `lazymkvctl` looks for it four times a second and ends. Its connection to the engine
  breaks, and the engine takes the stop back. FILE stays empty.
- A FILE that can be read and is empty means that `lazymkvctl` ended without an answer. A FILE that is not there after
  30 seconds means that it never began. Both count as failed.
- `--watch` still ends `lazymkvctl` when Setup itself is ended.

The text of the window has the focus. A stray Enter, Space or N does nothing. Tab and then Enter, Esc, Alt+N and the
window's X press "Not now". The test tries these; for the X it sends the window what Windows sends then. By the script,
Tab and then Space does too.

## What the removal does

Windows' list of apps starts the uninstaller. The steps come in this order:

1. Inno Setup's question, "Remove lazymkv from this PC?".
2. The look. A missing program of ours ends it: "A part of lazymkv is missing, so it can't be removed. Run its Setup
   again, then remove it." Then `lazymkvctl setup check --remove`.
3. "Also delete your settings, lazymkv's list of discs, and the stored passwords?" with "Your movies and shows stay
   where they are in any case, and so do unfinished rips." "No" is chosen already.
4. `setup stop --remove`, with the box and the window above.
5. `lazymkv.exe --remove-tasks --quiet`. If it fails, `--install-tasks` makes the tasks again, lazymkv is started and
   the removal ends.
6. `setup undo`, with `--all` after "Yes".
7. Inno Setup deletes the files it installed and the folders that are empty.
8. A last box names what `setup undo` could not delete.

The exit code is 0, or 1 when the removal was broken off before any file was deleted. A silent removal keeps the data
unless it has the switch `/ALL`. A silent removal of a busy lazymkv changes nothing and ends with 1.

The uninstaller ends before its last files are gone. Whoever waits for it has to look at the folder, or wait for the
process `_unins.tmp`.

## How the Setup file is built

`packaging/release/assemble.ps1` calls `packaging/installer/build.ps1` with the release tree that it has checked.
`Get-ReleaseFiles` in `packaging/release/tree.ps1` stays the one list of files. The script names only `lazymkvctl.exe`
and `lazymkv.exe`, which it calls, and the folders. Tests in `crates/fake-tools/tests/scripts.rs` hold `[Files]` to two
lines, `lazymkvctl.exe` unpacked early and then the whole tree, and hold `[Dirs]` to the folders of that list, the
second on Windows only.

`build.ps1` takes the Inno Setup that `packaging/tools.json` pins under `inno_setup`, from `main`'s kept downloads or
from its GitHub release. It checks the SHA-256, installs a portable copy and checks that `ISCC.exe` says the pinned
version. Any warning of the compiler fails the build.

**To raise Inno Setup:**

1. Change `version`, `url` and `sha256` under `inno_setup` in `packaging/tools.json`.
2. Read its list of changes, and look again at what the script and the test lean on: the exit codes, its own boxes and
   sentences, how many processes Setup and the uninstaller run as, the protection against links, and how text in the
   script is handled. Version 7.2 was said to change the second process and the default compression level (read on
   2026-12-30, in its preview).
3. Let the release workflow run. The job `install` tries the new Setup.

### `retired.txt`

An update leaves an old file in place unless somebody names it. `packaging/release/retired.txt` names the files that an
earlier release had and this one does not, one path below `bin\`, `resources\`, `menu-runtime\` or `licenses\` a line.
It is empty today. It only grows, since a user can update from any version, with one exception: a file that comes back
has to be taken off, and `earlier.ps1` asks for that.

Setup deletes these files at each installation and writes a line to its log for one that stays. A line may hold letters,
digits and a few marks only, since Windows reads more than the eye does as a wildcard or as another file.

`packaging/release/earlier.ps1` runs in the release workflow. It reads the file list of every `v*` tag and fails for a
file that is neither in this release nor in `retired.txt`. There is no tag yet, so it has not met an earlier release.

## The install test

The job `install` of `release.yml` runs `install-test.ps1` in three parts, each on a fresh Windows at the same time.
The logs, and pictures of the screen, are the artifacts `lazymkv-install-<part>`.

| Part | What it tries | The script's own time on 2026-12-31 |
|---|---|---|
| `update` | A stranger's task (100), installation, the same again, a held file (5), an engine that does not start (101), removal without `/ALL` beside a stranger's password, and with `/ALL` beside a stranger's files and password | 12 steps, 64 s |
| `refused` | Another folder, an earlier task with a data folder of its own, a disc in work, a missing program, each time with nothing changed | 9 steps, 25 s |
| `window` | Setup and the uninstaller with their windows, their buttons and keys, also while a disc is in work; "Cancel" and then "No" on Setup's first page; Setup started while one of the two is open | 16 steps, 137 s |

The part `window` reads each window through Windows' UI Automation and presses keys as a keyboard does. No screen
reader ran. One of its waits lasts 35 s, since only a wait over 30 s shows that the script knows a file that
`lazymkvctl` holds from one that never came. One step of `refused`, a newer version that was here before, is left out
while the version is 0.0.0.

The part `update` also looks in the logs for the two ways in which `setup check` is called: `--installed` with the
version that Windows lists, and the answer to `--remove`.

On GitHub's Windows Setup took 6 to 9 s and a removal 2 s.

### The busy job

A test of "a disc in work" needs an engine that works for minutes. The busy job is a prepared job of 20 titles whose
next step asks a stand-in `ffprobe.cmd`, which waits 60 s before each answer. It needs no disc image, drive or MakeMKV.

Its `state.json` is what this version writes for a job. When that form changes,
`cargo test -p fake-tools --test busy_job` fails. Renew the file with
`LAZYMKV_RENEW_BUSY_JOB=1 cargo test -p fake-tools --test busy_job this_version_writes`, look at the difference and
commit it.

## The plan's rulings

The plan has them in full. Where the code differs, the line says how.

- **IN-R1.** Setup's window can't be used while it waits for a program, so only the short calls run the plain way.
- **IN-R2.** Whether Inno Setup reads what `lazymkv.exe --quiet` writes is settled by the test. It does, so there are
  no words `tasks` in `lazymkvctl`.
- **IN-R3.** The uninstaller ends with 1 when nothing was removed and 0 otherwise.
- **IN-R4.** A busy engine is a prepared job with a stand-in for `ffprobe`.
- **IN-R5.** `lazymkvctl.exe` is unpacked into Setup's temporary folder, which ordinary programs can only read.
- **IN-R6.** Everything before the first change is in `PrepareToInstall`, since only a refusal there gives code 7.
- **IN-R7.** The installed version is read from Setup's own entry in Windows' list of apps.
- **IN-R8.** `StartAgain` starts lazymkv after a stop that no installation followed. IN-E5 and IN-E8 add to it.
- **IN-R9.** The long wait runs beside Setup, with `--answer` and a window of its own.
- **IN-R10.** An empty answer file, or none after 30 seconds, counts as failed.
- **IN-R11.** Nothing cancels Setup while it replaces files, since replaced files do not come back. Inno Setup's box
  for a file it can't replace offers to skip it.
- **IN-R12.** The last page has one sentence that is true after an installation and after an update.
- **IN-R13.** After 100 and 101 the last page shows the reason, and there is no box.
- **IN-R14.** Setup and a removal from Windows' list of apps write a log in the temporary folder. A removal started by
  hand has one only with `/LOG`.
- **IN-R15.** Only one of Setup and the uninstaller runs. `SetupMutex` holds only Setup, so the uninstaller looks for
  its two names and takes them itself.
- **IN-R16.** English only. The style follows Windows' light or dark setting. The icon is the app's.
- **IN-R17.** `retired.txt` only grows and is held against every earlier tag. A file that comes back is taken off.
- **IN-R18.** A retired file that could not be deleted is logged and is no failure.
- **IN-R19.** `build.ps1` fails on any warning of the compiler.
- **IN-R20.** Hidden files would be left out without a word, and the test would see it.
- **IN-R21.** The order of a removal, as above. Up to the tasks it can be broken off.
- **IN-R22.** A silent removal of a busy lazymkv changes nothing and ends with 1.
- **IN-R23.** What `setup undo` could not delete is shown last and is in the log.
- **IN-R24.** The README's text about Windows' warnings comes with pull request 6.
- **IN-R25.** The task `lazymkv-engine` no longer counts as the engine's. `setup start` still starts it if it is the
  only one. IN-E2 says what the app offers then.
- **IN-R26.** The app design and the PU-10 paragraph of the main design are not changed here.
- **IN-R27.** The script names the folders, so that the uninstaller also deletes an empty one.
- **IN-R28.** Inno Setup's protection against links stays on. A link that an ordinary program made is an error for
  Setup and for what it starts.

## The rulings made while it was built

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| IN-E1 | `setup start` asks for the task's start every 5 s for 30 s while no new engine was seen. Task Scheduler sees a program's end a moment late and ignores a start until then. | A few starts too many, which Windows ignores. |
| IN-E2 | With only the earlier task there, the self-test's row and the app say that Windows does not start lazymkv by itself, and the app offers "Repair". This replaces the last words of IN-R25 in the plan. | One untrue sentence with the right advice. |
| IN-E3 | `CONTRIBUTING.md` names `tree.ps1`, `assemble.ps1`, `tools.json` and, for the menu runtime, `gate.sh`. | None. |
| IN-E4 | The lines of `retired.txt` are held to a list of allowed characters, and `earlier.ps1` reads this commit's files as a tag's in every run. | A file with an odd name can't be named until the list is widened. |
| IN-E5 | When an update breaks off, lazymkv is started first and the sentence comes after. A box waits for a click, and lazymkv would stay stopped until then. | The sentence comes up to 3 minutes later. |
| IN-E6 | When `--remove-tasks` fails in a removal, the script runs `--install-tasks` before lazymkv is started again. | One more call on a path that hardly ever comes. |
| IN-E7 | In the waiting window the text has the focus, not "Not now". A screen reader gets the text. | One Tab more. |
| IN-E8 | After "Not now", when lazymkv could not be started again, its sentence is shown and not "lazymkv goes on with the disc". | None seen. |
| IN-E9 | The uninstaller's box after "Not now" has the information sign, since the person chose it. Refusals keep the error sign. | One constant. |
| IN-E10 | Setup's page after "Not now" has no error sign, for the same reason. A refusal keeps it, and so does a lazymkv that could not be started again. | One line. |
| IN-E11 | The owner changed five texts of Setup (2026-12-31): the last page; the window after "Wait"; the line under "Stop now"; Setup's sentence while one of the two is open already, which now ends with "then click OK"; and the box before Setup closes, "Nothing has been changed. You can run Setup again at any time." The uninstaller keeps its own sentence, "Finish that first.", since its box has only OK and ends it. | A few words. |

One sentence is in no plan and not in the design. When the deletion after "Yes" could not run at all, the last box
adds: "Your settings, lazymkv's list of discs and the stored passwords are still there."

After "Not now", "Another version of lazymkv answers" does not count as a failed start, since in a real update the old
engine runs on.

## Known limits

What comes from reading source and was not tried is marked so.

**Setup**

- The first page says of MakeMKV "lazymkv shows you how to get it". That is true once the app has its set-up page.
- The last page does not say that the app's window opens, since there is no set-up page yet (IN-R12).
- A wrong Windows or processor ends with 1 and not 7 (source).
- A second Setup, or a removal, while one is open ends with 1. A second removal beside an open one was not tried.
- The refusal of an older Setup over a newer lazymkv was not tried yet. A build with the version 0.0.0 refuses nothing.
- A failed update leaves old and new files side by side until Setup runs again.
- Inno Setup's box for a file that can't be replaced offers "Skip this file", which would leave an old file (source).
- With a window, a file that another program holds was not tried. lazymkv stays stopped while that box stands there
  (source).
- Setup that is killed after the stop leaves lazymkv stopped until the next sign-in, until somebody starts it in the
  app, or until Setup runs again (source).
- A `lazymkvctl.exe` that somebody runs in a console, such as `watch`, holds its file. An update then ends with Inno
  Setup's box, or with 5. A removal leaves the file and says 0 (source).
- A caller can give Inno Setup switches such as `/DIR`, `/LOADINF` and `/CLOSEAPPLICATIONS` (source). Another folder
  is refused. `/CLOSEAPPLICATIONS` turns on again Inno Setup's own closing of programs that hold a file.
- Under each refusal Inno Setup writes its own "Setup cannot continue. Please click Cancel to exit."
- "Nothing has been changed", in the box before Setup closes, is untrue in one case: Setup stopped lazymkv and could not
  start it again, and somebody then presses "Back" and closes Setup. No file or setting is changed, and lazymkv starts
  at the next sign-in (source).
- Setup's windows grow with the display's scaling, but not with Windows' own setting for larger text (source).
- In a silent run the sentence about a disc in work says "the update follows by itself". That is true for "Wait" only.
  The run ends with 7.
- Setup that a deployment tool runs as SYSTEM would make the tasks for SYSTEM.
- With "Administrator protection" on, a Windows 11 setting that is off by default, Setup refuses. The account on the
  page comes from `GetUserNameString` and would be Windows' hidden one (source). Not built.
- An engine that would refuse its data folder is refused by `setup check`, with what to do. The sentence still quotes
  the engine's own words, such as `(design part 3.5)`, and can name an account by its number.

**The start**

- A new engine that appears between two looks of `setup start` counts as the old one. After 3 silent minutes the words
  would be wrong.
- A hung engine costs six minutes before "Restart the PC": `setup stop` waits 3 minutes for it, then `setup start` 3
  more (source).
- An update switches the start at sign-in on again that somebody switched off in Task Scheduler, since the tasks are
  made anew (source).

**The removal**

- The question about the settings has only "Yes" and "No". Whoever changes their mind there can stop the removal only
  while a disc is in work.
- After the box about what could not be deleted, Inno Setup still says that lazymkv was removed (source).
- After "Yes" and a deletion that did not start, the program that could delete the data is gone. Install and remove
  again.
- "lazymkv gives up the disc it is working on" says too much for a disc whose copy is finished. Retry keeps what it
  needs.
- If Task Scheduler fails right after it deleted both tasks, the sentence ends with "its tasks are removed" although
  they were made again (source).
- A removal started by hand has no log without `/LOG` (IN-R14).
- A chosen folder behind a link that an ordinary program made leaves the data folder as it is (IN-R28, source).

**The release run**

- A `v*` tag on a commit without `packaging/release/tree.ps1` fails every release run until the tag is deleted
  (source).

**Windows**

- While the window waits, Windows asks before a sign-out or a shutdown. "Shut down anyway" ends it without harm
  (source).
- On GitHub's Windows the engine's console was a window of Windows Terminal, minimised. Closing it would probably end
  the engine. This was seen, not tried, and no crate was changed for it.

## What only a real PC shows

Pull request 6 tries these on one real PC, each step asked by name (the design, 9.2):

- the browser's and Windows' warnings, word by word;
- an installation over the script's, with its engine running;
- the start at sign-in, with the account named by its number;
- an update during a real rip;
- a removal.

CI can't show these:

- the question for administrator rights and the account behind it;
- a second account at the desktop;
- `menu-remove` with the user's ordinary rights after a real removal;
- the clearing of real stored passwords;
- a screen reader over Setup's windows;
- Setup's windows with 200% scaling, and in one of Windows' contrast themes.

## What pull request 6 takes

- The proof above.
- The README's text of the design's 7.3, and the line of the release notes that points to it.
