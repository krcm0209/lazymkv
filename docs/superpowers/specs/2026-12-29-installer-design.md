# The Windows installer and the protections of PU-10

Date: 2026-12-29.
Status: approved by the owner on 2026-12-29, with the recommended answer to each of the eight questions in part 14 ("Accept the first 7", then "Yes, a pre-release"). The designer's own calls are in part 15 (IC-1 to IC-25). A fresh reviewer checked it against the code and the documents on 2026-12-29, and the findings are worked in.

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`. "The app design" is `docs/superpowers/specs/2026-12-27-tray-app-design.md`. This document works out the last piece of phase 5a before the test with a stranger: the installer (P24) and the protections of PU-10.

"Setup" is the installer while it runs. "The program's folder" is `C:\Program Files\lazymkv`. "The data folder" is `C:\ProgramData\lazymkv`.

## 1. Purpose

Release 0.1 goes to people who have never seen lazymkv. Today they would extract a zip into a protected folder and start the engine from an administrator's PowerShell. With the installer they run one file, and the window with the set-up opens.

PU-10 is a list of protections that must be in the first public version. A version that is already on somebody's PC can't be given a safer uninstaller or a backup later.

## 2. What is decided already

| Decision | Where |
|---|---|
| Installing must be dead simple. Everything but MakeMKV is in the package. Nothing is downloaded at run time | D17 |
| The installer puts the same files in place as the release zip | P24, phase 2 design 11.5 |
| Releases are unsigned until a certificate exists. The signing step is there and does nothing. The Microsoft Store is ruled out, since lazymkv needs administrator rights | P15 |
| Nothing is public until the owner says so | P28 |
| Two tasks, `lazymkv\engine` and `lazymkv\app`, made by `lazymkv.exe --install-tasks`, only for programs that no ordinary program can change | app design 7.1, SH-R13 |
| Only programs with administrator rights may talk to the engine | P6 |
| The uninstaller calls `lazymkvctl menu-remove` as the user, before the programs go | `docs/menu-agent/runtime-step-3-engine.md` |
| A stranger sets lazymkv up without help before release 0.1 | TO-1 |
| The app's review page is part of release 0.1, so a held disc is answered in the app | the owner, 2026-12-29 |
| lazymkv never updates itself | the spec, 16.1, "Not taken" |

`mkvmerge.exe` leaves the package (krcm0209/lazymkv#130 and the two after it). Nothing here names it: the installer takes whatever the release's file list holds.

## 3. Goals, non-goals and anti-goals

Goals:

- One download, one question from Windows, one click, and the set-up window opens.
- An update never ends work on a disc, and never loses a setting.
- After a removal nothing of lazymkv's own is left that the user did not choose to keep, and nothing of anybody else's is gone.
- If a step fails, Setup says which one and why. It never leaves a PC with a stopped engine and no word about it.

Non-goals:

- An update that installs itself. A choice of folder, language or parts.
- Going back to an older version by itself (5.4).
- A package for `winget` or the Store. A version for Windows on Arm.
- Installing MakeMKV or Java. The app's set-up names MakeMKV (app design 9.3).

Anti-goals:

- An uninstaller that deletes a folder with everything in it. People put films into the strangest places.
- Rules that live in the installer's script. A script can only be tried on Windows, as a whole. What decides something is Rust, with tests.
- Words that talk a user out of a security warning.

## 4. The installer's tool

### 4.1 Compared

All facts were read on the makers' pages on 2026-12-29 (part 17).

| | Inno Setup 7.1.1 | WiX 7.0.1 (MSI) | NSIS 3.13 | Velopack |
|---|---|---|---|---|
| Build on `windows-latest` | The image has 6.7.1. 7.1.1 is one signed file on GitHub | The image has the old 3.14.1. 7 comes as a .NET tool | Not on the image's list | A .NET tool |
| Licence | Free. Its maker asks "commercial users" to buy one: above 5000 USD a year, donations included. lazymkv earns nothing | Free below 10,000 USD a year, but each build has to accept a licence agreement in writing | Free (zlib) | Free |
| Administrator rights | Asks once, then runs as the user's own raised account. Our `--install-tasks` needs exactly that | Steps of our own run inside Windows Installer. With raised rights they run as Windows' own account, not the user's, so the tasks would be made for the wrong one (from general knowledge, not on the page read) | Asks once, as Inno Setup | Installs for one user into a folder that any program can change. An MSI for all users exists |
| Update, removal | Keeps its own record of what it installed and removes only that | The best: also undoes a failed update | The script must delete each file by name | Built around updating itself, which lazymkv does not do |
| Signing later | One line signs Setup and the uninstaller | Yes | Yes | Yes |

Also looked at: **MSIX** falls with P15. **A PowerShell script** beside the zip shows a stranger a black window. **An installer of our own** is a second app to build and test.

### 4.2 Recommended: Inno Setup 7.1.1

It fits what exists: the user's own raised account, a record of installed files, one small script. WiX is the stronger technology, but its strength, undoing a failed update, is worth less here than the steps of our own that it makes hard. A failed update is mended by running Setup again.

**Cost.** One script in Inno Setup's own language, about 200 lines, that only Windows can run. A tool to pin and to raise by hand now and then. Setup cannot undo a half-done update (5.4).

**How it is built.** In `release.yml`, in the job `package`, after the tree is assembled and held to its list and after the empty signing step.

- CI downloads `innosetup-7.1.1-x64.exe` from its GitHub release and checks the SHA-256 that stands in `packaging/tools.json`, as for every other tool. The copy on GitHub's image is not used, since it changes without our doing (IC-1).
- The script is `packaging/installer/lazymkv.iss`. It takes two values, the version and the tree's folder, and installs that tree as it is. `Get-ReleaseFiles` in `tree.ps1` stays the one list of files, so the script lists none.
- Every file is marked to be replaced whatever its version says. By Inno Setup's own rule a file with the same or a newer version number stays, and two builds of one version would then be mixed.
- The result is `lazymkv-<version>-setup.exe`, beside the zip, and in `SHA256SUMS`.
- The zip stays a part of the release. The README names it in one line for people who want no installer (IC-2).

**When there is a certificate,** the order is: sign the programs in the tree, build Setup with `SignTool`, which signs the uninstaller and Setup itself. Until then the line is not there.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). The script takes a third value, the list of retired files, since the install test builds a second Setup with a list of its own. `packaging/installer/build.ps1` gets Inno Setup and compiles it, and a warning fails the build. The script is several times the 200 lines of the estimate.

## 5. What Setup does

### 5.1 What the user sees

1. Windows' question whether to allow the program (part 7).
2. One page: "lazymkv will be installed for *account* on this PC. It starts by itself when you sign in. It also needs MakeMKV, a program of another maker. lazymkv shows you how to get it." The button says "Install".
3. A bar, with a line for each step.
4. The last page: "lazymkv is installed. Its window opens by itself. Later you find lazymkv in the Start menu and as an icon beside the clock." The button says "Finish".

The window is not opened by Setup. The engine starts the app, and the app opens its window by itself as long as the set-up is unfinished (TC-5). After an update only the icon comes back.

There is no licence page, since none of the licences asks for a click, and no page for a folder. The licences are in the program's folder, as in the zip.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). The last page says "lazymkv is installed. You'll find it in the Start menu and as an icon beside the clock." (IN-E11), with "lazymkv is still starting." after it where that holds. The window does not open by itself until the app has its set-up page, and never after an update (IN-R12).

### 5.2 Where things go

**The program's folder** is `C:\Program Files\lazymkv`, with `bin`, `resources`, `menu-runtime` and `licenses` right below it. It is fixed (IC-3).

- **Why there.** Ordinary programs can read and start what is in Program Files but not change it. That is what the engine, the menu launcher and `--install-tasks` all ask for. A folder elsewhere, say on `D:`, lets any signed-in user write unless every folder above it is protected too.
- **No free choice.** Setup shows no folder page. Inno Setup has command-line switches that set a folder all the same, so the script compares the folder it ended up with and refuses any other.
- **Who checks.** `--install-tasks` refuses programs that an ordinary program can change (`refuse_changeable`). Setup asks the same question about a folder that is there already, before it copies anything.
- **Cost.** Somebody with a full `C:` has no way out in 0.1.

Beside lazymkv's files lie Inno Setup's own: `unins000.exe` and its data file.

**The Start menu** gets one entry, "lazymkv", for `lazymkv.exe`. The app design counts on it (7.1). There is no icon on the desktop.

### 5.3 One sequence for every case

The first installation, an update, a repair, and an installation over a zip or over the maintainer's script all take the same steps.

| Step | Who | If it fails |
|---|---|---|
| 1. Look, before anything is changed | `lazymkvctl setup check`, from Setup's own temporary folder | Setup says why and ends. Nothing was changed |
| 2. Stop the engine and the app, whichever run. None is fine too | `lazymkvctl setup stop` | The same |
| 3. Delete the files that this version no longer has, put the new ones in place | Setup | Setup offers to try again or to stop |
| 4. Make both tasks | `lazymkv.exe --install-tasks --quiet` | Setup shows the reason. The programs stay, and running Setup again goes on from here |
| 5. Start the engine by its task, and wait until it answers with this version's number | `lazymkvctl setup start` | "lazymkv is installed, but it did not start", with the reason |

- **Step 2 also on a "first" installation.** Taking a task away does not end the program it started. An engine from the script would go on, the new one would be refused, and the old one would answer in its place.
- **Step 5 takes time.** The engine first asks MakeMKV for its version and drives, which can take two minutes, and takes up its jobs, before it answers anybody. Setup waits up to 3 minutes. If the engine's program ended, that is an error, and its reason is in `start-refused.json`, if that file is from this start. If it still runs, Setup ends well and says "lazymkv is still starting."
- **If anything fails after step 2,** the last thing Setup does is start the engine's task again, if there is one.
- **A silent installation** (`/VERYSILENT`) takes the same steps and asks nothing. CI and the maintainer's PC use it.

`--quiet` is new. Today `--install-tasks` shows a refusal in a box of its own, and a silent installation would wait for a click on it for ever. With `--quiet` it writes the sentence to its standard output and shows nothing.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). When a file can't be replaced, Inno Setup's own box also offers to skip it (IN-R11), and a silent Setup ends with 5. After 100 and 101 the last page has the reason and there is no box (IN-R13). lazymkv is started again before any box, since a box waits for a click (IN-E5), and `setup start` asks for the task's start again while no new engine was seen (IN-E1).

### 5.4 Update and repair

Running a newer Setup is the update. Settings stay, since they are in the data folder, which Setup never writes to.

- **An older Setup is refused:** "lazymkv *newer* was here before. This is *older*, and it may not be able to read your settings." An older engine does refuse settings with keys that it does not know. `setup check` compares with the installed version and with the last version that used the data folder (6.3), so it also holds after a removal that kept the settings (IC-5).
- **Files that a new version no longer has.** Inno Setup alone would leave them. They are named in one file, `packaging/release/retired.txt`, which is empty for 0.1. Setup deletes exactly these. The release job compares the last release's list with today's and fails if a name is gone and not in the file (IC-14).
- **The backup** is made by the new engine at its first start, before it writes anything (6.3).
- **A half-done update** can leave old and new files side by side. Setup says "The update did not finish. Run this file again." The engine and the app also notice different versions by themselves (app design 7.3).

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). The release job holds `retired.txt` against every earlier `v*` tag and not only the last, since a user can update from any version (IN-R17).

**Repair** is the same Setup run again. The app's sentence "Install lazymkv again. Your settings stay." is then true as it stands. For the tasks alone the app has its own repair.

**Going back** to an older version is not built. The backup makes it possible by hand. The first version that could need it is 0.2, and its pull request then decides whether a command is worth it.

### 5.5 An update while lazymkv works on a disc

Today a stop is refused while any step runs, and `--force` makes the job fail. A 4K rip runs up to an hour, the work after it as long, and the next job may follow at once. "Try again later" could keep a user from ever finding the moment.

**Recommended: the engine finishes the step it is at, starts no other, and then stops (IO-2).** After the update it goes on with the next step, as after any restart (the spec, 10.1). No work is lost.

- `shutdown` gets a new field, `wait`. An engine from before knows no such field and answers as today.
- While it waits, the engine answers everything as usual, shows its progress and takes no new disc. This is not today's state after `--force`, in which every request is turned away. It is a state of its own, asked at the same places where a new step would start.
- Three steps still start, because they belong to the step before them: `VerifyFile`, `Eject` and, when it is the whole step, `DeletePartialFile` (WR-R12).
- Answers that were given and wait for their turn, such as an approval or a Retry, are written to `kept-answers.json` at the stop and given again after the next start (WR-R18).
- **It can be taken back.** If the program that asked goes away before the stop, the engine carries on with its queue. Windows does not end a program because the one that started it ended. So `setup stop` watches Setup's process and ends with it. Without that, an engine whose Setup was closed would stop an hour later with nobody there to start it.
- With no step running it stops at once, as today.

Setup says first: "lazymkv is working on a disc. It can finish the step it is at, and the update follows by itself. That can take an hour or more. Nothing is lost." The buttons are "Wait" and "Not now". A silent Setup does not wait: it ends with code 7 and has changed nothing.

**Cost.** The one real change to the engine's middle part in this design. The cheaper way is a box with "Try again" and "Cancel" and no new state.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). Inno Setup turns its window off while it waits for a program. So the script starts `setup stop` beside it with `--answer FILE` and shows a small window of its own with the button "Not now" (IN-R9).

### 5.6 `lazymkvctl setup`: the decisions, in Rust

Four commands for the installer, left out of the README's table. Each prints one sentence and gives an exit code. They sit in `lazymkvctl` because it is a program without a window, whose output Inno Setup can read.

**`setup check`** changes nothing. It refuses when:

- it has no administrator rights, or Windows is not one that lazymkv runs on (IC-4);
- **the raised account is not the one that is signed in.** If the user's own account is no administrator, Windows takes another one's password, and Setup then runs as that other account. The tasks would be made for it, and lazymkv would never start for the user. The sentence: "lazymkv has to be installed by the account that uses it, and that account has to be an administrator. You are signed in as *A* and gave the password of *B*." Without a desktop, as over SSH, there is nobody to compare with, and the check passes;
- **lazymkv's tasks belong to another account** that still exists on this PC: "lazymkv is installed for *A*. Sign in as *A* and remove it there first." The tasks and the data folder exist once on a PC, and the stored passwords belong to one account;
- the earlier task `lazymkv-engine` has a `--data` folder (6.5);
- the program's folder is there and an ordinary program can change it;
- the data folder is there and the engine would refuse it: another owner, a link in it. The engine cannot leave this reason in the file, since it does not trust the folder;
- a newer version was here before (5.4).

**`setup stop`** asks the engine to stop (5.5) and waits until its program has ended. After a stop the engine may need most of a minute for a share that hangs and for its last messages. Then it tells the app to end, which also works for an app that has lost its engine: the app gets a second named event, "close", beside today's "show yourself". `--force` is the removal's "Stop now".

**`setup start`** is step 5 of 5.3. **`setup undo`** is for the removal (5.7).

| Setup's exit code | Means |
|---|---|
| 0 | done |
| 7 | refused or busy, nothing changed. Inno Setup uses 7 for every such case, so the log names which one |
| 100 | the files are there, the tasks are not |
| 101 | the files and tasks are there, the engine did not start |

New calls into Windows for these commands: the list of stored passwords (`creds.rs` can only read, write and delete one it knows), a look at the data folder that changes nothing, and Task Scheduler's own interface (6.5). The account of the desktop, the start with ordinary rights and the names of accounts are there.

**As built** (2026-12-30; notes in `docs/phase5/tasks-and-setup.md`). The commands exit 0, 1 (with the sentence), 2 (wrong arguments), 3 (`stop` alone: working on a disc) or 4 (not on Windows); Setup's codes 7, 100 and 101 are the script's. "Signed in" is the user of Setup's own Windows session, not the desktop's process, which Windows may not let another account look at (TS-R14). The installed version comes from Setup as `--installed`, and the last one from `last-version.txt` (TS-R18). `stop` also takes `--wait`, `--remove` and `--watch`. The app's event is `Global\lazymkv-app-close`, since a `Local\` name is one session's (TS-R11).

**As built** (2026-12-31; Administrator protection; notes in `docs/phase5/administrator-protection.md`). With Windows' Administrator protection Setup runs as a hidden account. `setup check` and the removal's check ask for the user behind it, so the protection is no reason to refuse. There are two more commands: `setup who` prints the name that Setup's first page shows, and `setup forget` deletes the stored passwords of the account that runs it.

### 5.7 Removal

Windows' list of apps starts the uninstaller. Inno Setup's uninstaller has no pages, only boxes and a bar. First comes its own question whether to remove lazymkv, then ours:

> Also delete your settings, lazymkv's list of discs, and the stored passwords?
>
> Your movies and shows stay where they are in any case, and so do unfinished rips.

"No" is the answer already chosen (IO-4). Then:

| Step | What happens |
|---|---|
| 1. Look | The same check of accounts as in 5.6: "Sign in as *A* and remove it there." Another administrator can't stop *A*'s engine, since it speaks only with *A* (P6). If *A* no longer exists on this PC, the removal goes on |
| 2. Stop | As in 5.5, with a third button, "Stop now". The disc in work is then given up, and the box says so |
| 3. Tasks | `lazymkv.exe --remove-tasks --quiet` removes both, the earlier `lazymkv-engine`, and the folder `\lazymkv` in Task Scheduler. If one can't be removed, the removal stops here with the reason, and starts the engine again. A task that starts a program which is gone is worse than a removal that has to be tried again |
| 4. Agent mode | `lazymkvctl setup undo` starts `lazymkvctl menu-remove` with the user's ordinary rights (`UserStarter`). Inno Setup can start a program as the user only while it installs, not while it removes, so our own way is needed. It runs always, since on a PC that never used agent mode it does no harm |
| 5. After "Yes" | `setup undo --all` also deletes the stored passwords (every entry of Credential Manager whose name begins with `lazymkv:`), and has `menu-remove --runs` delete the agent's run folders. The run folders lie where any program can put a link, so nothing with raised rights deletes there |
| 6. The app's folder | `app.log`, `app.previous.log`, `app-closed-once` and `app-zoom` (the app's text size, from its status page on) in `C:\ProgramData\lazymkv-app` go by name, then the folder if it is empty |
| 7. After "Yes" | In the data folder, what is on lazymkv's list goes: every file and folder that the engine writes there. The list is one constant in Rust, `setup undo` works by it, and a test holds it against what the engine really writes. Only administrators can write there, and the engine refuses a data folder with a link in it |
| 8. Files | Inno Setup removes the files and the Start menu entry that it made. A folder goes only if it is empty |

Steps 4 to 7 are all done by `setup undo`, and none of them stops a removal. What could not be deleted is named in a last box, with its place. A program that is started as the user gives back only a number, no text. So `menu-remove` gets a number of its own for each step that can fail, and `setup undo` has the sentences.

**Never touched, whatever the answer:** the movie, TV, staging and tuning folders, MakeMKV and its key, Java, and any file in the program's folder that lazymkv did not put there.

The uninstaller has no line that deletes with a wildcard, and CI looks for one in the script. A silent removal keeps the settings unless it gets the switch `/ALL`.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). When a task can't be removed, the script also makes the tasks again before it starts lazymkv (IN-E6). A silent removal of a busy lazymkv changes nothing and ends with 1 (IN-R22). The uninstaller has only the exit codes 0 and 1 (IN-R3).

**As built** (2026-12-30; `setup undo` and the tasks; notes in `docs/phase5/tasks-and-setup.md`). `setup undo` does nothing while the engine or the app runs. `menu-remove` and `menu-remove --runs` are two starts, so that one failure does not hide the other (TS-R25). A folder that the user chose for movies, shows, staging or tuning, and that lies in the data folder, stays, and `settings.json` with it. A removal takes the app's task, the earlier one, the engine's and then the folder, which stays if it holds something of somebody else. `setup undo` deletes in a folder in `C:\ProgramData` only while it holds it open, so that no other program can put a link in its place meanwhile (TS-E14).

**As built** (2026-12-31; Administrator protection; notes in `docs/phase5/administrator-protection.md`). With the protection on, the passwords lie in the user's store, and the removal runs as a hidden account with a store of its own. After "Yes", `setup undo --all` empties its own and starts `setup forget` as the user.

## 6. The protections of PU-10

### 6.1 Refused folders

**What is there.** `check_value` refuses a folder inside the data folder or the folder of the engine's program. But saving does not: `settings_set` and a `settings.json` edited by hand are only held to `Settings::validate`, which knows nothing of lazymkv's own folders. And nothing refuses the other way round, a library that holds lazymkv.

**The rule.** For each of `staging_root`, `movies_root`, `tv_root` and `tuning_root`:

- not one of lazymkv's own folders, not inside one, and none of them inside it. So `C:\` and `C:\Program Files` are refused too;
- lazymkv's own folders are the program's folder with everything in it (today only `bin`), the data folder, and `C:\ProgramData\lazymkv-app`. An engine that does not stand in a folder `bin`, such as a build on a developer's PC, takes its own folder in place of the first.

**Where.** The rule is one function over names, without a look at the disk. It is called in five places: `check_value` and `make_folder`, `settings_set`, the settings' problems that the engine asks for before each new disc, the approval of a held job that takes the library folder it had none of (SP-R7), and the self-test's rows of the four folders (SP-E6). So a file edited by hand and settings from before an update meet it too. With such a problem no disc starts, and the reason is shown, as for every other problem of the settings.

**By name and by place.** Before names are compared, `.` and `..` are worked out, and dots and spaces at the end of a name are dropped, since Windows drops them. `check_value` alone, which touches the disk anyway and runs with a time limit, also asks a drive inside the PC for the folder's real place. That sees through a junction, a short name such as `PROGRA~1` and a drive letter made with `subst`. The app tries every folder there before it saves it. Somebody who writes a junction into `settings.json` by hand gets past, and so does a network path that leads back to this PC. Nothing is lost by it: the uninstaller deletes only by its list (IC-18).

**Words.** "Please choose a folder outside lazymkv's own folder." is there. New, with a code of its own: "lazymkv itself is inside this folder. Please choose another one."

**Cost.** Small. One new code in `check_text`, one rule with table tests, one call into Windows.

### 6.2 A dead engine is started again

**What is there.** The app design lets the app start a dead engine (7.3). If the user closed the icon, nobody does, until the next sign-in.

**Looked at:**

| Way | Why or why not |
|---|---|
| Task Scheduler's own "restart if the task fails" | Microsoft's page does not say what counts as a failure. Users report that a program which starts and then ends badly counts as finished, not failed |
| A task that fires every few minutes | It would also undo a stop on purpose, unless the engine remembers one until the next sign-in |
| Only the app | Free. Leaves the closed icon |
| **A small watcher (recommended, IO-3)** | One place, tested on all three systems, needs nothing of Windows |

**The watcher.** `lazymkv-engine.exe --no-window` starts itself once more as the real engine and waits for its end.

| The engine ends with | The watcher |
|---|---|
| 0 or 1 after a stop that somebody asked for, clean or not | ends too |
| 1 or 2, a refused start | ends too, with the same code |
| 3, new: nobody asked for a stop, and a part of it failed | starts it again after 2 seconds |
| anything else, such as a panic or a crash | the same |

- **A stop that was asked for is never undone,** also when a part of the engine fails during it. Otherwise the watcher would start an engine while Setup replaces its files.
- At most 3 times in 10 minutes and 5 times in 24 hours. A disc that brings the engine down after half an hour of work would otherwise do so all night. Then the watcher ends and leaves the reason in `start-refused.json`: "lazymkv stopped by itself several times, so it was not started again." It writes there only after an engine of its own has run, since the engine checks that folder first.
- **The app no longer starts a dead engine by itself.** Its three tries (app design 7.3) would begin anew each time the watcher has given up. It waits up to 30 seconds for the engine to come back, and then shows "lazymkv is not running" with the reason and the button "Start". A person who presses it starts a new count. This changes the app design, and the session that builds the app's third pull request has to know it (part 10).
- A part of the engine that fails, the thread of the drives or the one that lets clients in, ends the engine, so that it does not go on half deaf. A rip that ran then starts again (WR-R8).
- Task Manager ends a program with code 1. An engine that a person ends by hand so stays down.
- The watcher holds no lock and talks to nobody. It uses no Job Object, because the app is the engine's child and must outlive it. If the watcher is killed, the engine goes on without one.
- An engine started by hand without `--no-window` has no watcher.
- "End" in Task Scheduler ends only the watcher, and the engine goes on without one (seen on CI, 2026-12-29).
- Not known: what a sign-out gives. It is tried on the owner's PC with pull request 6 (9.2), not in the pull request that builds the watcher.

**The message.** The new engine is told that it follows a crash. It sends one event, `engine_restarted`, with no job and no disc: "lazymkv stopped by itself and was started again. A disc in work repeats the step it was at. If this happens often, please report it." The webhooks get it at once. Windows' own messages are shown by the app, and just after a start no app is connected, so the engine keeps this one until the app has said `hello`. That is an exception to "Missed messages are not shown later" (TC-21, IC-20). A closed icon comes back too, since every start of the engine starts the app (EP-R11). `engine.log` gets the exit code.

**Cost.** One more process of a few megabytes for as long as the engine runs, a new exit code, a new event.

### 6.3 The backup

**When.** At its first start as another version than the last one that used the data folder, the engine makes the backup before it writes anything else. That version stands in `last-version.txt` in the data folder. If the file is missing and there are records, as on the maintainer's PC, it makes one too. So a backup also comes with an update by zip, and its code is tested on all three systems. Setup needs no part in it (IC-9).

**What.** The settings, `drives.json`, `folders.json`, `remembered`, `sessions`, and of each job `settings.json`, `state.json`, `transitions.jsonl`, `review.json` and `review-labels.json`, and `kept-answers.json`. Not the recordings, which are large, are never rewritten by a new version, and are not needed to go on. Not the passwords, which are not in files.

**Where.** One file, `backups\<version>-<date>-<time>.tar` in the data folder. The data folder's rights fit already. Windows 11 opens such a file by itself. One file, and not a folder, because the engine looks at every entry of the data folder at each start.

**How many.** The newest three. The one just made is always among them (SP-E4).

**If it fails,** for want of room, the engine does not start and says why, and `start-refused.json` carries it to Setup and the app. The old records are as they were. A record that can't be read does not stop the start: it is left out and named in `engine.log` (the owner, 2026-12-29).

**Builds without a number.** Until 0.1 every build is version 0.0.0, so an update from one to the next makes no backup. CI's test writes an older number into `last-version.txt` instead (9.1).

**Cost.** A writer for the tar format, about 60 lines without a new crate, and a check of its result by Windows' own `tar`.

### 6.4 The logs' limit

| File | Limit | Then |
|---|---|---|
| `engine.log` | 10 MB | becomes `engine.previous.log`, in place of the older one, and a new one begins. At most 20 MB |
| `app.log` | 2 MB | the same with `app.previous.log`, which today changes only at a start |
| `job.log` of one job | 5 MB | one line says that the limit is reached, and no more is written. The start of a job's story is worth more than its end repeated |

If the file can't be renamed at that moment, the engine writes on and tries again with the next line. **Cost.** Small.

### 6.5 Task Scheduler: the open points of the app's first pull request

`docs/phase5/app-shell.md` left eight points to this design.

| Point | Answer |
|---|---|
| 1. The program's folder, and `--install-tasks` for real. Each step can take 30 seconds | 5.2 and 5.3. While the tasks are made, Setup shows the line "Setting up the start at sign-in" and sets no limit of its own |
| 2. `scripts/engine-task.ps1` still makes `lazymkv-engine` | The script is deleted by the installer's pull request. The maintainer's PC then gets its builds as every user does, by the Setup file that each run of the release workflow makes, with `/VERYSILENT` (IC-13). The self-test's row `start_at_sign_in` no longer takes the older name |
| 3. A script-made task with `--data DIR` | **Refused,** in `setup check` and in `--install-tasks`, before anything is changed: "This PC starts lazymkv with a data folder of its own. Remove the task lazymkv-engine first." Only a developer can have one. Carrying it over would need the folder in the task, the app, `lazymkvctl` and the uninstaller |
| 4. Nobody has seen the engine's task fire at sign-in, with the user named by number | It is item 4 of the proof on a real PC (9.2). If it does not fire, the task names the account by its name instead |
| 5. An ordinary program can make the folder `\lazymkv` first | `--install-tasks` makes the folder itself, with rights of ours: administrators and Windows may write, the user may read. A folder that is there with other rights or another owner is emptied of our two tasks, deleted and made anew. If something else is in it, the installation ends with an error that names it. A test on Windows makes such a folder with ordinary rights first and shows what its maker can still do afterwards |
| 6. A task of our name that leaves out administrators | A test on Windows shows whether it can be removed, alone or with its folder. If not, it stays an error: "Windows does not let lazymkv remove the task *name*." An ordinary program can then block an installation. It gains no rights by it |
| 7. A removal and the look-up after it both fail, and the task counts as gone | The look-up goes through Task Scheduler's own interface, whose answer "not there" is a code of its own. Only that code counts as gone. Everything else is an error |
| 8. The uninstaller also removes `lazymkv-app` | 5.7, step 6 |

Points 5 and 7 need three more calls of Task Scheduler's interface, for which `platform` has the beginnings (`task_service.rs`). The same interface deletes the empty folder at a removal, which `schtasks.exe` can't.

**As built** (2026-12-30; notes in `docs/phase5/tasks-and-setup.md`). Points 3, 5, 6, 7 and 8 are built as above; 2 and 4 are pull requests 5 and 6. A folder is ours if Administrators or SYSTEM own it and the user's ordinary rights can't write to it. A task that leaves out administrators can't be read or removed: it is not listed, and its folder can't be deleted. A folder that holds something Windows does not show stays at a removal, and an installation that has to make it anew says so.

### 6.6 The notice about a new version

- **What it asks.** Once a day the engine asks GitHub for `api.github.com/repos/krcm0209/lazymkv/releases/latest`. It sends its name and version, as with every request, and nothing else. GitHub refuses a request without a name. It also sees the internet address.
- **What it reads.** Only the version number, which must be digits and dots. The program's own number may have an ending such as `-rc.1`, and then counts as older than the same number without one. The address that the app opens is fixed in the program and never comes from the answer.
- **When.** Not before the set-up is finished (`setup_done`). So nobody's PC asks before they could read the page about it. Then a few minutes after a start, if the last time is a day ago. `version-check.json` holds the time, the newest version seen, and the one that was told.
- **What it says.** One message for each new version, the event `new_version`, to all channels, and kept for the app as in 6.2 if it is closed: "lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. Nothing is installed by itself." The page Help shows a line with a link for as long as it is so (app design 12), and `lazymkvctl status` holds it.
- **No answer** is nothing: no message, one line in the log.
- **Turning it off.** The setting `version_check`, on by default (IO-6), a switch on the page Help, and `lazymkvctl settings set`. Off means that no request is made.
- **Never** does lazymkv fetch or start a Setup.

**As built** (2026-12-29; rulings VN-R1 to VN-R16 in `docs/superpowers/plans/2026-12-29-installer-pr3-version-notice.md`, notes in `docs/phase5/version-notice.md`). The engine looks 5 minutes after a start and then every hour, and asks when the last request is a day old (VN-R1). The time is written before the request, so a try without an answer counts too (VN-R2). A version is told when it is newer than the program's own and than the last one told (VN-R10).

**What to watch.** GitHub leaves out drafts and pre-releases. A release therefore has to be published as a full one, or nobody hears of it. A build with version 0.0.0 asks nothing.

`docs/privacy.md` says today that lazymkv "does not look for a new version of itself". The same pull request changes that sentence, adds a row to the table and a section, and takes the point off "Planned".

**Cost.** One request a day to a company the user did not choose, named and with a switch. A few files in the engine; the network code is there.

## 7. What Windows shows for an unsigned Setup

### 7.1 The facts

| What | When | Way on |
|---|---|---|
| The browser says that the file is not often downloaded | often, for a new file | "Keep", in a menu |
| **SmartScreen:** "Windows protected your PC" | for a file from the internet without a reputation | "Run anyway", behind "More info" |
| Windows' question about administrator rights, with "unknown publisher" | always | "Yes" |
| **Smart App Control** may block it | only where it is on, which can be so on a newer PC with Windows 11. It judges each file by itself, and an unsigned file that Microsoft's service does not know is blocked | **none for one program.** The user can only turn it off for the whole PC |

- Without a signature each new file starts with no reputation, so the warning comes back with each release. Microsoft speaks of weeks and hundreds of installations until it goes.
- A signature takes away the "unknown publisher" at once and the SmartScreen warning in time. No certificate skips SmartScreen any more. A signature from a recognized authority is also what gets a program past Smart App Control when Microsoft's service does not know it.
- Smart App Control looks at every program at every start, not only at Setup. Turned on again later it can stop an installed lazymkv.
- Since updates of this year it can be turned on again without setting up Windows anew. An October 2026 update broke that for some PCs, and later updates mended it.

### 7.2 Sign release 0.1? (IO-5)

The cheapest way is Azure Artifact Signing, from 9.99 USD a month. A single person can use it only in the United States or Canada. The certificate then shows that person's legal name, city and state to everybody who looks at the file.

**Recommended: 0.1 stays unsigned, as P15 says.** The volunteers are few and know whom they got it from. The test with a stranger shows how hard the warnings are in truth, and the owner decides again after it. **Cost:** somebody with Smart App Control on may not be able to use 0.1 without turning off a protection of their PC.

### 7.3 The words for the README

This stands under "Getting started", right below the link to the download. The names of the buttons are checked against real screens in the proof (9.2) before it is merged.

> **Windows will warn you.** lazymkv is not signed yet, so Windows can't tell you who made it. This is what you will see:
>
> 1. Your browser may say that the file is not often downloaded. Choose to keep it.
> 2. A blue box says "Windows protected your PC". Click **More info**, then **Run anyway**.
> 3. Windows asks whether an app from an unknown publisher may make changes. lazymkv needs this to control the disc drive and to start by itself. Click **Yes**.
>
> The first two come because the file is new and few people have it yet. The third comes for every program that needs these rights. None of them says that something is wrong with the file, and none says that it is safe. Get lazymkv only from [its page on GitHub](https://github.com/krcm0209/lazymkv/releases/latest).
>
> **If Windows blocks lazymkv and offers no way on,** Smart App Control is on. You find it in Windows Security under "App & browser control". It has no exception for a single program. You can turn it off, but then it is off for every program on your PC. On an up-to-date Windows 11 you can turn it on again later, but it may then block lazymkv. If you would rather keep it on, wait for a signed version of lazymkv.

The release has the file `SHA256SUMS` as today. The README does not send a beginner to it: a sum from the same page shows that the download is whole, not that it can be trusted.

The first sentence of the release notes on this, which `release.yml` adds today, points to that section.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). The README says only that Windows warns. This text and the line of the release notes come with pull request 6, after its buttons were seen on a real PC (IN-R24).

## 8. How it is tested without a PC

| What | Where |
|---|---|
| Refused folders, the watcher's decisions, the backup and its limit of three, the logs, the version notice and its once a day, each against made-up files and answers | CI on three systems |
| A real watcher over a stand-in engine that ends with each code; an engine that finishes its step, stops, and goes on after a restart; one whose asker went away, and one whose asker's own parent was closed | CI on three systems, with the engine's test kit |
| The folder in Task Scheduler, the look-up, the tasks that others made | CI on Windows, under names of their own |
| `setup check` with each account, desktop, version, task and data folder | table tests, with stand-ins for Windows |
| The list of what the engine writes in its data folder, against a run that uses all of it | CI on three systems |

## 9. How it is proved

### 9.1 In CI, at each run of the release workflow

GitHub's `windows-latest` is a fresh Windows each time. A new job installs the Setup that the run has just built, silently and with a log:

1. **Install.** Exit code 0. The program's folder holds the release's list and Inno Setup's own files, nothing else. No ordinary user can write to it. The Start menu entry and both tasks are there as they should be. The engine answers, and its self-test finds every tool of the package. It misses MakeMKV, which is not on GitHub's PC.
2. **Again over it.** The settings are the same, and the engine that answers is a new one.
3. **Update.** A second Setup is built from the same tree with a `retired.txt` of the test, `last-version.txt` is set to an older number, and the retired file lies in the program's folder. Afterwards the file is gone, the settings are the same, and one backup is there. With a newer number in `last-version.txt` Setup refuses.
4. **While a step runs.** The data folder gets a prepared job whose next step works for minutes on a made-up film. No drive and no MakeMKV is needed for that. The silent Setup ends with 7, and the engine and its job go on.
5. **Remove,** once without and once with `/ALL`. Files of a stranger, planted in the program's folder and in the data folder, are still there. The tasks, the folder in Task Scheduler and the rest of the list are gone.

CI can't show a sign-in, SmartScreen, the question for administrator rights, a real drive, or the way down to the user's ordinary rights if the runner's account has none.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). The job `install` runs three parts beside each other: `update`, `refused` and `window`, which presses the buttons of Setup and the uninstaller. The busy engine of item 4 is a prepared job with a stand-in for `ffprobe` (IN-R4). The refusal of a newer version in item 3 is left out while the version is 0.0.0.

### 9.2 On one real PC, asked of the owner by name

Recommended: the owner's mini PC (IO-7). It has the drive, MakeMKV, an engine started by the script, and real settings to lose. Before the first step its data folder is copied, its settings are read for a folder that 6.1 would refuse, and its task for a `--data`.

| Step | Looked at |
|---|---|
| 1. Download with the browser and run | Every warning of 7.1, word by word, for the README |
| 2. Install over the script's installation, with its engine running | The old engine and the earlier task are gone, the new engine answers, the settings are as before, and a backup is there |
| 3. The Start menu | The window opens, and Windows asks nothing |
| 4. Restart and sign in | The engine's task fires, the icon comes, no question from Windows |
| 5. Update while a disc is ripped: once close Setup while it waits, once let it wait | The first time the rip and the queue go on. The second time the step ends, the new engine goes on, and the film is filed |
| 6. End the engine by hand with a code that is not 1 | It comes back, and one message says so. The same with the icon closed |
| 7. Remove, and answer "No" | Both tasks, the programs and agent mode's set-up are gone. Settings and library are there |
| 8. Install again | The old settings are in force |

The removal with "Yes" is tried in CI only, so that the owner's records are at no risk.

### 9.3 The test with a stranger (TO-1)

A PC that never had lazymkv, a person who never saw it, one disc, and only the README. If lazymkv holds the disc with a question, the person answers it in the app. Nobody helps. Where they stop, words change.

- **How they get the file (IO-8).** From a pre-release on GitHub, such as `v0.1.0-rc.1`, downloaded with a browser. Not on a stick: Windows then shows none of its warnings, and the test would leave out its hardest part. A draft release does not work, since only people who may write to the repository see it. The person gets the address of the pre-release's page, because the README's link leads to the latest full release only.
- **What that asks for.** The owner chose this way (IO-8). Publishing it still needs the owner's word at that time, since it is the first public release of any kind (P28). A version number of its own, raised by a pull request as for any release. The version notice must count `0.1.0-rc.1` as older than `0.1.0`, so that the tester hears of the real release.
- **The licences come first.** Whoever gets the program must be able to get its sources, a single tester too, by whatever way the file reaches them. So `mkvmerge.exe` has to be out of the package, or its libraries' sources attached, before this test and not only before the release.
- **Before it** the owner asks one question: is Smart App Control on? If it is, the test has its first result, and IO-5 is asked again.
- **At the end** the person removes lazymkv again.

## 10. The pull requests

Each gets its plan after this design is approved. None starts before that.

| | What | Waits for |
|---|---|---|
| 1. **Engine: small protections** | Refused folders (6.1), the logs' limit (6.4), the backup (6.3) | nothing |
| 2. **Engine: stopping and coming back** | The watcher and its message (6.2), the state for `wait` (5.5) | 1, since both change the engine's main file |
| 3. **Engine: the version notice** | 6.6, with `docs/privacy.md` | 2, for the message that is kept for the app. The line and the switch come with the app's page Help |
| 4. **Tasks and the set-up commands** | 6.5 but for the script, `--quiet`, the four `lazymkvctl setup` commands, `menu-remove --runs`, the app's event "close" | nothing for the most part. `setup stop` needs 2 |
| 5. **The installer** | The script, the build, `retired.txt`, CI's install job (9.1), the README, the end of `engine-task.ps1` | 1, 2 and 4, and the app's status page, whose pull request puts `lazymkv.exe` into the release |
| 6. **The proof on one PC** | 9.2, its notes and what it finds | 5, and the owner's word for each step on that PC |

**Beside the app.** Before the release come the app's status page, set-up, review page and Help, then the installer, then the stranger. Pull requests 1 to 4 can be built while the app's pages are. The proof (6) is best done when all pages are in, so that it is done once.

**One thing must be known early.** The app's pull request with the status page would build the app's own restart of a dead engine (app design 7.3). The owner took the watcher (IO-3), so it is left out there, or pull request 2 takes it out again.

Then the test with a stranger, which waits for 6, for all four of the app's pages, for `mkvmerge.exe` to be out of the package (or for its libraries' sources to be attached), and for the owner's word to publish the pre-release (9.3). Then release 0.1, on the owner's word.

## 11. If something goes wrong

| What | What happens |
|---|---|
| The PC loses power during an update | At the next sign-in the engine's task starts whichever engine is there, or none. Running Setup again mends both |
| Setup is closed while it waits for the disc | `setup stop` ends with it, and the engine goes on with its queue |
| Somebody starts the engine again while Setup replaces files | The file is in use. Setup's own box says so: try again or stop |
| The new engine refuses to start | Setup says so with the reason. The app shows the same |
| The new engine crashes at each start | The watcher gives up after three. The backup from before is there. The app shows the reason |
| The settings hold a folder that is refused since this version | No disc starts, and the reason names the folder. Nothing is deleted or moved |
| The data folder was made by another program before the first installation | `setup check` refuses with the sentence, before anything is changed |
| Antivirus holds a file | Setup's own box: try again or stop |

## 12. Safety

- Setup runs programs with raised rights from three places: its own temporary folder, the program's folder and Windows' folder. How Inno Setup protects the first against ordinary programs is not on its pages. The plan of pull request 5 reads its source and tries it, before the script relies on it.
- No path that Setup or the uninstaller deletes comes from the settings, a record or the network.
- What lies in the user's own folders is only deleted with the user's own rights.
- Every program that Setup starts is named with its full path.

## 13. What this changes in other documents

| Document | Change |
|---|---|
| The spec, 2 (D17) and 16 (row 5a) | The tool and the file's name |
| The spec, 4.1, 4.5 | The watcher, `wait`, the rights of the folder in Task Scheduler |
| The spec, 7, 10, 12, 14, 16.1 | Refused folders; restart and backup; the events `engine_restarted` and `new_version`; `version_check`; how PU-10 was built |
| The app design, 7.1, 7.3, 12, 15 (TC-21) | The app waits for the engine to come back and no longer starts it by itself; the event "close"; the two messages that are kept; the line and the switch in Help |
| The phase 2 design, 11.5, 11.6 and P24 | Setup beside the zip; the order of signing |
| `docs/phase5/app-shell.md`, `docs/phase5/app-engine.md` | The eight points are answered here |
| `docs/menu-agent/agent-harness.md` | The uninstaller does the removal; `--runs` |
| `README.md`, `docs/privacy.md`, `CONTRIBUTING.md` | Getting started and 7.3; the version notice; no more `engine-task.ps1` |

Each is changed by the pull request that builds it, not by this one.

## 14. The owner's questions

The owner accepted all eight recommended answers on 2026-12-29.

- **IO-1. The tool.** Inno Setup, WiX, or another? *Recommended: Inno Setup 7.1.1. It works with the account that lazymkv needs and removes only what it installed. It costs nothing for a project that earns nothing.*
- **IO-2. An update while a disc is in work.** Should the engine finish its step and then stop, or should Setup only say "try again later"? *Recommended: finish the step. It costs a new state in the engine. "Later" costs nothing, but a user with a pile of discs may never find the moment.*
- **IO-3. A dead engine with the icon closed.** A small watcher that starts it again, or only the app, as today's design has it? *Recommended: the watcher. It costs a second small process.*
- **IO-4. Removal.** Do settings, the list of discs and the passwords stay unless the user says otherwise? *Recommended: yes. Somebody who comes back finds everything. It costs some files that a person who leaves for good may not notice, so the uninstaller asks.*
- **IO-5. Signing release 0.1.** *Recommended: no, as P15 says, and ask again after the stranger's test. A signature costs about 10 USD a month and shows your legal name, city and state in every copy. Without one, somebody with Smart App Control on may not be able to use lazymkv.*
- **IO-6. The daily look for a new version.** On from the start, or only when the user turns it on? *Recommended: on, but only after the set-up is finished, with a switch in Help. Off by default would leave most users on a version with a known fault.*
- **IO-7. The proof on a PC.** May the installation, the update and the removal be tried on your mini PC? *Recommended: yes. Nothing else has the drive, MakeMKV and an older installation. Each step there is still asked by name.*
- **IO-8. The stranger's test.** Does the person get the file from a pre-release on GitHub, or by a private link from the owner? *Recommended: a pre-release (9.3). It is the way every later user takes. The cost is that it is public: anybody can find it, and P28 needs the owner's word before it. The first draft recommended the private link for that reason alone. The person for TO-1 is still to be named.*

## 15. The designer's calls, for the owner to check

- **IC-1.** Inno Setup is pinned by its hash and downloaded, though GitHub's image has an older one.
- **IC-2.** The zip stays in the release, without tasks. Its users run `lazymkv.exe --install-tasks` themselves.
- **IC-3.** The folder is fixed.
- **IC-4.** Only Windows 11 on x64 processors, told by its build number (22000 or newer), which GitHub's Windows Server passes too. Nothing else was ever tried. Setup says so on another PC.
- **IC-5.** An older Setup is refused over a newer version, and over settings that a newer version left.
- **IC-6.** One account for each PC. A second administrator is told so.
- **IC-7.** What decides something is in `lazymkvctl setup`, not in the script.
- **IC-8.** `--install-tasks` stays the one maker of the tasks, with `--quiet` for Setup.
- **IC-9.** The engine makes the backup, not Setup.
- **IC-10.** The backup leaves out the recordings, and three are kept.
- **IC-11.** No command for going back in 0.1.
- **IC-12.** A task with `--data` is refused, not carried over.
- **IC-13.** `scripts/engine-task.ps1` goes. The maintainer's PC takes CI's Setup file.
- **IC-14.** Files that a new version no longer has are named by hand in one file, and CI checks that none was forgotten.
- **IC-15.** The watcher's limits: 3 in 10 minutes, 5 in 24 hours.
- **IC-16.** An engine ended in Task Manager is not started again by the watcher.
- **IC-17.** The logs' limits: 10 MB and one older file, 2 MB for the app, 5 MB for a job.
- **IC-18.** Folders are compared by name everywhere, and by their real place only when a value is tried.
- **IC-19.** With a refused folder in the settings no disc starts, also after an update.
- **IC-20.** Two messages are kept until the app is there: lazymkv was started again, and a new version is out. The second comes once for each version. How the notice was built is in VN-R1 to VN-R16 of its plan.
- **IC-21.** The answer from GitHub gives a number and never an address.
- **IC-22.** Once the engine has stopped, a removal ends early only if a task can't be removed.
- **IC-23.** `menu-remove` runs at each removal, whether agent mode was used or not.
- **IC-24.** Setup shows no licence page, makes no icon on the desktop, and does not open the window itself.
- **IC-25.** With the watcher the app no longer starts a dead engine by itself.

The calls of pull request 1 are SP-R1 to SP-R14 in `docs/superpowers/plans/2026-12-29-installer-pr1-small-protections.md`. Those made while it was built are SP-E1 to SP-E7 in `docs/phase5/small-protections.md`.

The calls of pull request 2 are WR-R1 to WR-R21 in `docs/superpowers/plans/2026-12-29-installer-pr2-stopping-and-coming-back.md`. Those made while it was built are WR-E1 to WR-E11 in `docs/phase5/stopping-and-coming-back.md`.

## 16. What the plans have to settle

- Whether Setup's window stays usable while it waits for our program. The help pages do not say. If it does not, `setup stop` runs beside it, and Setup looks every second whether it has ended.
- Whether Inno Setup reads the standard output of a program that has a window (`lazymkv.exe --quiet`). If not, the tasks are made through `lazymkvctl setup`, by the same function. Answered in part by pull request 4: a test reads the sentence through a pipe from the real program (TS-R10). Whether Inno Setup reads it is still open.
- Which exit codes a sign-out and a shutdown give the engine.
- What "End" in Task Scheduler does to the watcher's engine. Answered by pull request 2: it ends only the watcher, and the engine goes on.
- Whether a stand-in job (9.1, item 4) or a mounted disc image is the simpler way to a busy engine on GitHub's PC.
- What the uninstaller's exit codes are. The help pages do not say.

**As built** (2026-12-30; notes in `docs/phase5/installer.md`). Setup's window can't be used while it waits, so `setup stop` runs beside it (IN-R9). Inno Setup does read what `lazymkv.exe --quiet` writes (IN-R2). The busy engine is a stand-in job (IN-R4). The uninstaller ends with 0 or 1 (IN-R3), and its boxes with words of our own work on GitHub's Windows. What a sign-out and a shutdown give the engine is still open, for pull request 6.

## 17. What is verified, and what is not yet

**Read on 2026-12-29:**

- Inno Setup: [versions](https://jrsoftware.org/isdl.php), [who should buy a licence](https://jrsoftware.org/isorder.php), [licence](https://jrsoftware.org/files/is/license.txt), [changes in 7](https://jrsoftware.org/files/is7-whatsnew.htm). Its help pages: a user without administrator rights gives another account's password, and [Setup then runs as that account](https://jrsoftware.org/ishelp/topic_setup_privilegesrequired.htm); starting a program as the original user is [not possible while removing](https://jrsoftware.org/ishelp/topic_isxfunc_execasoriginaluser.htm); [the warning about wildcards](https://jrsoftware.org/ishelp/topic_uninstalldeletesection.htm); [exit codes](https://jrsoftware.org/ishelp/topic_setupexitcodes.htm); [when a file is replaced](https://jrsoftware.org/ishelp/topic_filessection.htm); [signing](https://jrsoftware.org/ishelp/topic_setup_signtool.htm); [what a script can do in the uninstaller](https://jrsoftware.org/ishelp/topic_scriptevents.htm), where no page is listed, and an exit code of one's own after an installation; [boxes with words of one's own](https://jrsoftware.org/ishelp/topic_isxfunc_taskdialogmsgbox.htm).
- [WiX's maintenance fee](https://docs.firegiant.com/wix/osmf/), [NSIS](https://nsis.sourceforge.io/Download) and [its uninstaller](https://nsis.sourceforge.io/Docs/Chapter4.html), [Velopack's installer](https://docs.velopack.io/packaging/installer).
- [What is on GitHub's image](https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-VS2026-Readme.md) (2026-12-13): Inno Setup 6.7.1, WiX 3.14.1, no NSIS.
- [SmartScreen](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation), [Smart App Control](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) and [how it judges](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview), [the update that broke its switch](https://support.microsoft.com/en-us/servicing/os/windows-11/2026/10/kb5127648-windows-11-24h2-25h2-26h2-security-update), [who can use Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart).
- Task Scheduler's [restart on failure](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskschedulerschema-restartonfailure-settingstype-element) and [folders](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskfolder-deletefolder). GitHub's [latest release](https://docs.github.com/en/rest/releases/releases#get-the-latest-release), [limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) (60 requests an hour for one internet address) and [the name each request needs](https://docs.github.com/en/rest/using-the-rest-api/getting-started-with-the-rest-api).
- In the code of `f14484e7`: what parts 5 and 6 call "today" or "there already".

**Not verified:**

- Nothing was built or run for this design.
- "More info" in SmartScreen's box and the browser's words are from general knowledge. So is under which account MSI's raised steps run. Microsoft's page gives only "run with elevated privileges".
- What Smart App Control says to the user, and whether it judges Setup and each program alike.
- How Inno Setup protects its temporary folder.
- Whether Task Scheduler deletes a folder that still holds a task, and what the maker of a folder can do with it. Answered by CI in pull request 4: it does not (0x80070091), and once the folder is made anew with our rights its maker can neither make a folder in it nor delete it.
- The engine's task at a real sign-in.
- Whether a box with words of our own works in the uninstaller. If not, two plain questions do.
