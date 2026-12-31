# Phase 5a: the desktop app's shell

These are the notes of the desktop app's first pull request, krcm0209/lazymkv#98. The design is
`docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), the plan
`docs/superpowers/plans/2026-12-27-tray-app-shell.md` ("the plan"). The owner approved the plan on 2026-12-27.

A "ruling" is a decision with its reason and its cost if it is wrong. The plan's own are SH-R1 to SH-R13, those made
while it was built SH-E1 to SH-E47. Both are in tables below.

## What this pull request delivers

`lazymkv.exe` exists. It is an icon beside the clock and one window in the approved look.

- A double-click on it opens the window without a question from Windows.
- The window can be closed, and the icon stays. The icon opens it again.
- Each signed-in user has one app at a time. A second start shows the window of the first.
- It follows Windows' text size and contrast themes at once, and has a zoom of its own from 100% to 200%.
- Every control on the page works by keyboard and has a name for a screen reader.

In this pull request it did nothing with a disc: the status page held one sign and one card, and the release zip did not
carry the app. Since pull request 3 the app talks to the engine ([notes](app-status.md)) and the zip carries it. Help
still says that it comes later. What each later pull request adds is in the last sections.

## How it fits together

| Part | What it holds |
|---|---|
| `crates/app-model` | what the app decides and says: the arguments and what a start does, what follows from each event, colors and their contrast, sizes, every sentence, the log. No Windows call and no GPUI, so it is tested on all three systems |
| `crates/platform` | the Windows calls: icon and messages, one app at a time, text size and contrast themes, message boxes, web pages, the two tasks, and what the window's top bar needs beside GPUI |
| `crates/ui` | the program: it draws, and carries out what `app-model` decides. A workspace of its own with its own lock file |

**A start.** The app needs highest rights, since the engine has them. Started by the user it has none. It first asks an
app that already runs to show its window. If there is none, it starts the task `lazymkv\app`, which Task Scheduler runs
with highest rights and without a question, and waits up to 15 seconds for that app to answer. If that fails, Windows
asks its usual question.

**The two tasks.** `lazymkv\engine` starts the engine 30 seconds after sign-in. `lazymkv\app` starts the app and has no
trigger. `lazymkv.exe --install-tasks` makes both and `--remove-tasks` removes them; that is for the installer, which
calls both since [its pull request 5](installer.md). An ordinary program may start the app's task and only read the
engine's.

**While it runs.** Clicks, a second start, the window's opening and closing and the answers of message boxes all go
through one channel to one thread. There `Shell` in `app-model` says what to do next. So two quick clicks open one
window, and that is tested without a window.

**With the window closed** the app lets its graphics go. Only the icon and a few waiting threads stay.

**The top bar** is the app's own. Windows still moves and snaps the window and takes the presses of the mouse on
Minimize, Maximize and Close, because the app tells it which part of the bar is which.

**What it writes.** The folder `lazymkv-app` beside the engine's data folder, which only administrators can change. It
holds `app.log`, `app.previous.log`, the empty file `app-closed-once`, and since pull request 3 `app-zoom`.
`app.previous.log` is the last run's log, or the earlier part of a long run's, since `app.log` is turned over at 2 MB.
No title and no path is in the log. Of GPUI's reason for a window that did not open only Windows' error code is there
(SH-E45).

## What CI runs, and what it measured

**`ci.yml`** tests `app-model` and `platform` with the rest of the workspace on three systems. One test there compares
the two lock files. The job `notices` also makes the licence notices of the app's crates and compares them with
`crates/ui/crate-notices.txt`.

**`app.yml`** is the app's own job, on Windows. It runs when something changes that the app is built from.

1. It tests the app twice, plain and with the feature `demo`. That feature makes the trial program, which has buttons to
   try things with and names of its own. It is never in a release.
2. It keeps pictures of the pages, to look at. A green run does not prove that they were made: the test says "skipped"
   when Windows gives it no graphics.
3. It builds both programs and checks that neither needs the Visual C++ runtime.
4. It really starts the trial program, with `.github/scripts/app-start.ps1`, on the runner's own desktop. The script
   tries a second start, closing and opening the window, a screen reader's presses, and the top bar. There it moves the
   mouse and presses its buttons and some keys through Windows, as a hand would. It goes by what the window says is
   under the mouse, by the colors on the screen, and by the picture that the window gave the mouse last. The runner has
   a mouse, but Windows does not draw it there.
5. Since pull request 3 it then starts the shipped program too, for a short time.

| Step | First run, without a cache | Run on `cc870217`, with the cache |
|---|---|---|
| The tests | 4 min 24 s, with everything compiled for the first time | 1 min 25 s |
| The tests with `demo` | 9 s | 38 s |
| The program | 8 min 38 s | 1 min 3 s |
| The trial program | 6 s | 6 s |
| The start of the trial program | not there yet | 54 s |
| The whole job | 14 min 7 s | 5 min 8 s |
| The program as a zipped artifact | 5.1 MB | 6.2 MB |

Both runs are of 2026-12-28. The first one had a window that showed only the name. The cache has 1.2 GB; GitHub keeps
10 GB for the whole repository. A run that fails saves no cache.

What the start test measured on GitHub's machine, which has 4 processors:

| Commit | Window open after | Processor time in 30 s | Working set | Private memory |
|---|---|---|---|---|
| `6a2f9f52` | 0.3 s | 0.09 s | 49 MB | 31 MB |
| `0d5b9b66` | 0.3 s | 0.14 s | 49 MB | 30 MB |
| `cbc1829c` | 0.1 s | 0.09 s | 47 MB | 31 MB |
| `cc870217` | 0.2 s | 0.06 s | 51 MB | 34 MB |

The working set is what the program has in the PC's memory at that moment. Private memory is what it alone has asked
for, in the memory or put aside by Windows.

One licence came that the root's list does not have: BSD-2-Clause, for `arrayref`, as the plan expected. The others are
Apache-2.0, BSD-3-Clause, MIT, Unicode-3.0 and Zlib.

## The trial on the owner's Windows PC

The trial program ran with a task, a folder and names of its own. The engine and its task were not touched.

### First sitting

On 2026-12-28, with the program of `0d5b9b66`, on Windows 11 with a screen of 1920 by 1080 at 100% and 4 processors.
Windows' question for administrators (User Account Control) was switched on.

| # | What was tried | What came of it |
|---|---|---|
| 1 | A double-click on the program | It opened, and Windows asked nothing |
| 2 | The look, and a line with Cyrillic and Japanese letters | Right, but the window was too short for its page |
| 3 | A test message, with another window on top | The message came, and a click on it brought the window to the front |
| 4 | "Open a web page", then the end of the app | The browser stayed open. The page had opened behind the app's window |
| 5 | A second double-click, then the window closed | The icon was there and a message said so. The window had opened behind Explorer's |
| 6 | Explorer restarted | The icon came back |
| 7 | Windows' text size to 150% and back | The text grew without a restart |
| 8 | A contrast theme and back | Everything was readable |
| 9 | The window open, with a change each second, for 600 s | 0.57% of the processor, 0.66% in the highest minute (limit 5%); 27 MB of private memory, 23 MB working set (limit 120 MB) |
| 10 | The window closed, for 600 s | 0% of the processor, at most 0.01% in a minute (limit 0.5%); 10 MB of private memory, 5 MB working set |

Rows 9 and 10 show that the graphics are really let go when the window closes (SH-R8).

After the sitting the task and the folder were removed. The PC was as before, and the engine's task was unchanged.

What the sitting changed:

| Found | Cause | Now |
|---|---|---|
| The first window was too short, and the carpet was cut off | the trial's page was about 815 px high and the window 760; the carpet had a fixed height | the window is 1120 by 900, and the carpet takes the room that is left, or stands below a page that is longer than the window (SH-E35) |
| The carpet had another color than the page; the owner did not like it | the design had a ground for it | it lies on the page's black |
| A web page opened behind the app | the app did not hand on the right to come to the front | it does, right before it opens the page |
| After a double-click the window opened behind Explorer's | nothing asked for the front once the window was there | the app asks for it |
| Buttons did not answer to the mouse; the owner missed it | neither the design nor the plan had it | a look under the mouse and one while pressed (SH-E34) |
| The owner wanted the app's own bar at the top | a wish, no fault | the app draws it (SH-E37) |

### Second sitting

On 2026-12-28, with the program of `cc870217`, on the same PC.

| # | What was tried | What came of it |
|---|---|---|
| 1 | A double-click on the program, with Explorer in front | The window came to the front, and the carpet was whole |
| 2 | "Open a web page" | The browser came to the front |
| 3 | The looks of the buttons under the mouse and while pressed | Plain enough, so the colors stay (SH-E34) |
| 4 | The places that Windows offers for the window on Maximize, also at the button's very top edge | They came both times, and the window snapped. But after the mouse had been at the window's edge beside the buttons, the arrows for the size stayed on Maximize and no places came |
| 5 | Windows with the arrow keys | All of it works, and the full screen looks right. At half a screen the owner did not like the faint line below the bar, nor that Help had left the bar |
| 6 | Moving the window by the bar, a double-click twice, a right-click | All three work |
| 7 | Windows' scale to 125% and back while the window fills the screen | Right both times (SH-E40) |
| 8 | Narrator. The PC has no speaker, so its words were read in its speech recap | "Status, button, Current page", then Help, Minimize, Maximize and Close, each with "button" |

After the sitting the task and the folder were removed, and the PC was as before.

What the sitting changed:

| Found | Cause | Now |
|---|---|---|
| The arrows stayed on Maximize, and the places did not come | Windows asks what is under the mouse before it tells the window of a move, and GPUI answers for the last place that it was told of. When the mouse rests after one quick move, the answer for the place before stays | the window tells GPUI of the mouse's place before it asks (SH-E43) |
| At half a screen Help was not in the bar, and a line was below it | the bar had one limit with the cards, 980 px, and half of a screen that is 1920 wide has 960 | the bar has one row down to 640 px, and there is no line (SH-E44) |

With one row in the bar there was a faint line below it too, which the whole-branch review found. The page is cut off at
the bar, and the sign stood 8 px below that, so its glow ended there in a straight line. The sign now has room for all
of its glow. It stands 31 px lower at 100%. The bar is as before, and so is the carpet of the plain page. The trial
program's page is longer, so in a window of 1120 by 900 its carpet has less room and is less high.

None of this has been looked at on a PC since. For the arrows there is a check in the start test, and for the room above
the sign one in the tests of the page.

## Rulings

### The owner's decisions

| Date | Decision |
|---|---|
| 2026-12-27 | The plan with its recommended answers: GPUI Kit without its styled layer, the licence BSD-2-Clause for `arrayref` in the app's list, the fonts, the first lock file made on the Mac |
| 2026-12-28 | An exception from the 14-day rule for GPUI Kit 1.1.0. It covers the kit, the crates that the kit pins exactly, and `gpui-base` 1.1.0 (SH-E22). So the work on the app began at once and not on 2027-01-04 |
| 2026-12-28 | `serde` 1.0.230 in the root's lock file, since 1.0.229 was withdrawn |
| 2026-12-28 | The app draws the window's top bar itself, as long as snapping, keyboard, screen reader and contrast themes stay as good as with Windows' own (SH-E37) |
| 2026-12-28 | The 14-day rule is dropped, after the shell was merged (DB6 in `docs/phase2/engine.md`). So the exception above is no longer needed |

The owner has not ruled on the others by name. For the greatest width of the page (SH-E36) the owner was asked and did
not object.

### The plan's rulings

The plan has them in full, and the owner approved it with them. A dash in the last column of the two tables means that
no cost was named.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SH-R1 | The kit's styled layer is left out, since the look is our own. That saves about 64 crates. | Two parts are ours to keep: the styles of the controls, and the element that tells a screen reader of a change. |
| SH-R2 | The lock file starts from the kit's own, so the app is built from the versions its makers tested. | Newer versions come with an upgrade of the kit. |
| SH-R3 | Who starts the app is told by an argument: `--elevated` for the task, and `--quiet` as well for the engine, which wants only the icon. | One argument. |
| SH-R4 | The app's task allows a second instance. Else a click in the first second after sign-in would be lost. | A program that starts and ends at once. |
| SH-R5 | The app's task has priority 5, which is normal. Task Scheduler's usual 7 is below normal. | One number. |
| SH-R6 | A standard account and a missing task are told in Windows' own boxes, before there is a window. | The page for it comes with pull request 3. |
| SH-R7 | The app reads Windows' text size itself, since GPUI does not. With the app's own zoom it goes up to 225%. | – |
| SH-R8 | No graphics while the window is closed. | The other way is to ask for them once and keep them. The first sitting showed that it is not needed. |
| SH-R9 | The app keeps a small log. Without it a crash of a program without a console leaves no trace. | – |
| SH-R10 | "lazymkv keeps working" is said once on each PC. | One file. |
| SH-R11 | The release zip does not carry the app yet. An empty page is of no use to anyone. Since pull request 3 it does. | – |
| SH-R12 | The kit's test window counts every letter as 0.6 of the font size, so real letters are looked at in pictures and in the trial. | A text that is cut off with real letters would be seen late. |
| SH-R13 | The tasks are only made for programs that no ordinary program can change. Else such a program could put its own in that place and get highest rights without a question. | An installation in another folder is refused. |

### The rulings made while it was built

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SH-E1 | A start that is to make the tasks and has no rights gives the same answers as any start that asked for them. So the installer gets exit code 1 and a sentence. | One line. |
| SH-E2 | After the app was told to end, nothing more happens. Else closing the icon with the window open would say "lazymkv keeps working". | One test. |
| SH-E3 | The draft pull request was opened early and each task pushed after its review, since Windows code is compiled only in CI. | A few more CI runs. |
| SH-E4 | The ring around the control with the focus has a color of its own, held by the contrast test on every ground. In a contrast theme it is the color of the window's text, the only one that Windows pairs with the window's color. | One color. |
| SH-E5 | The page titles are with all other sentences, so the owner can read them as one list. | Nothing. |
| SH-E6 | A message that comes while the icon is not in the taskbar is kept, the last one only. At sign-in the taskbar can come late, and Explorer can start again. | The messages before the last are lost; the status page has the news. |
| SH-E7 | The icon's size is asked from Windows each time it is shown, for the scale of the screen where the taskbar is. After a new scale it is shown anew, since the taskbar then asks for all icons again. Microsoft says that of Windows 10. On Windows 11 nobody has looked. | A slightly soft icon until its next change. |
| SH-E8 | The draft was opened during the review of the third task, not after it. CI answers what a reader cannot. | One CI run. |
| SH-E9 | Which message a click means is settled in pull request 3, where a click leads to a job. Here every click opens the window. Settled on 2026-12-30 ([notes](app-status.md#windows-messages)). | Nothing now. |
| SH-E10 | After Esc in the icon's menu the keyboard is back in the taskbar. | – |
| SH-E11 | An ordinary program may send the signal that shows the window, but not wait for it. The plan's rights had both, and a program that waits could swallow every signal. | One number and one test. |
| SH-E12 | A program of the same user that takes the app's name first keeps the app from starting. That is accepted, as it is for the engine. The app says so. That program gains no rights and cannot touch the engine or a disc. | The PC has to be restarted. |
| SH-E13 | Web addresses with `?`, `=`, `&` or `#` are refused. For an address with a query Explorer can open a folder in place of the browser. | Nothing now. Pull request 4 needs another way if a page has such an address. |
| SH-E14 | The small points of the fourth task's review were taken at once. | – |
| SH-E15 | The tasks belong to Administrators and not to the user. An owner can always change who may do what. | – |
| SH-E16 | The user may start the app's task and only read the engine's. The right to start a task is also the right to end it, and a program without rights must not stop a disc in work. That the app's own task can be ended is accepted. | One more question from Windows, if something without rights ever has to start the engine. |
| SH-E17 | The small points of the fifth task's review were taken at once. | – |
| SH-E18 | The tasks are made through Task Scheduler's own programming interface and not with `schtasks.exe`. That one left the old owner and the old rights on a task that was there. Looking up, starting and removing stay with `schtasks.exe`. (Since the installer's part 4 removing and reading go through the interface too, TS-R1.) | One small module with unsafe code. |
| SH-E19 | When a message box is not above other windows in CI, the test compares it with a window of its own. SH-E24 and SH-E25 replaced this. | – |
| SH-E20 | The app sets `SystemRoot` and `windir` to the folder that Windows itself names. The user's environment can hold another one, and a program with highest rights might load parts of Windows from there. | Nothing. |
| SH-E21 | Two small points went into the same commit. | – |
| SH-E22 | The owner's exception is read narrowly: GPUI Kit 1.1.0 and what it pins exactly. Any other crate younger than 14 days is taken in an older version, or the owner is asked. | One question. |
| SH-E23 | Each task is removed first and then made, and a name that is taken again in between is an error. Task Scheduler's own interface also keeps the old owner and the old rights of a task that is there. | For a moment a task is missing. If making it fails, it stays missing, and the error says so. |
| SH-E24 | A box that is not above other windows did not fail the test, since it changed from run to run. SH-E25 replaced this. | – |
| SH-E25 | A message box belongs to a hidden window that is above all others. Since then the test asks for it again, and it has held in CI. | The trial would show a box behind a window. |
| SH-E26 | Four of five small points on the CI job were taken. The fifth stays: a run that fails saves no cache. | One slow run. |
| SH-E27 | The name's glow was drawn again to match the approved one, with the small points on the pictures. The app icon keeps its glow and its cream ring. | – |
| SH-E28 | A screen reader says "Current page" after the name of the button of the page that is shown. Windows tells "selected" only of tabs, lists and trees. | One sentence. |
| SH-E29 | Eight of eleven small points on the page were taken at once. | – |
| SH-E30 | Help says "Current page" too while it is shown. | Nothing. |
| SH-E31 | No scrollbar yet. The one page is longer than the window only with large text or in a small window, and wheel, touch and keyboard scroll it. | The next pull request brings one. |
| SH-E32 | The app has a folder of its own, `lazymkv-app`, beside the engine's. In the engine's folder a file that the engine was just writing could make the check of the folder fail. A refusal is told, and the app runs on without a log. | One more folder for the uninstaller. |
| SH-E33 | The start test requires the window, closes and opens it again, and ends the app by a button through Windows' interface for screen readers. | – |
| SH-E34 | Every button has a look under the mouse and one while it is pressed. Nothing moves or is animated. Every later control needs both too. | A look at the colors. |
| SH-E35 | On a page that fits into the window the carpet takes only the room that is left, at most 112 px, and is left out below 40. So it is never cut off and never makes a page scroll that fits without it. **The owner's, of 2026-12-31:** a page that is longer than the window ends with all of the carpet, 112 px. Until then it had none. Whether a page is longer is judged without the carpet, or the strip could come and go from one drawing to the next. | The end of a long page is 112 px further down. |
| SH-E36 | The page is at most 1280 px wide and stands in the middle. Only the carpet goes across the whole window. | One number. |
| SH-E37 | **The owner's.** The app draws the window's top bar itself. The plan has the ruling in full. | The way back is Windows' own bar in the page's black. |
| SH-E38 | In a contrast theme the button of a page that is not shown gets no line under it when the mouse is there. It would look like the current page. | One line. |
| SH-E39 | The strip at the window's top edge belongs to the three buttons where they are. GPUI would change the window's size there, so the places to snap to would not come up. | One small hook on the window. |
| SH-E40 | A window that fills the screen is put in its right place when the screen's scale changes. GPUI gives it the screen without the taskbar and leaves out its frame. By GPUI's source a part of Close would then be cut off, but nobody has seen that, and Windows may put it right by itself (SH-E46). | A few lines. |
| SH-E41 | The window's menu at a right-click is opened with a message that Microsoft does not document. Other programs with a bar of their own open this menu themselves too. | Only that menu. Alt+Space does not depend on it. |
| SH-E42 | A button is lit also after a quick move of the mouse from the page to the bar. A picture of the start test showed that it was not. | – |
| SH-E43 | The window tells GPUI where the mouse is before it asks what is there, since GPUI's own answer is one move late. Snapping as good as with Windows' own bar was the owner's condition. This needs a guard: GPUI is told only when Windows asks ahead of a message of the mouse. So it is not told while the window itself looks for the mouse, or the messages could run in a circle; not when another program asks, or a real move could be lost; and not while a button is down, or GPUI would take it as let go. The other way was to let Windows ask again after a late answer. That comes too late for the first one, and needs a guard too. | A few lines in the hook on the window that is there for SH-E39. |
| SH-E44 | The bar keeps its one row down to a width of 640 px and not 980, and no line is between the two rows below that. Half of a screen that is 1920 wide is the most common width of a snapped window, and all of the row fits there. | One number for each later page that makes the row longer. |
| SH-E45 | When the window does not open, the log gets a fixed line and Windows' error code if there is one, and none of GPUI's own text. No path may be in the log (SH-R9), and nobody knows what GPUI puts into its text. The plan's task 9 has it otherwise. | Less to go by when a window fails on somebody's PC. |
| SH-E46 | What SH-E40 does stays, though it may not be needed. On GitHub's runner Windows itself puts such a window in its place when it is given exactly the screen without the taskbar. That was at a scale that did not change. Which frame Windows takes at a new one is not known, and a new one was only tried by a person with SH-E40 in place. Where Windows has done it already, SH-E40 changes nothing. | About 25 lines that may never be needed. |
| SH-E47 | The test `windows_own_question_tells_of_the_mouse` is gone. It was to show that Windows' own question ahead of a move comes on the window's own thread, which the guard of SH-E43 counts on. It needed the desktop for itself, and in CI it stands beside tests that show boxes in the middle of the screen, where the mouse is. There Windows did not ask its window, and whether that was the reason is not known. The start test shows the same with the real program and a real mouse, was red without the told move, and runs for every change of `crates/platform`. | `ci.yml` alone does not notice it, only `app.yml` does. |

## The app's lock file

The app is a workspace of its own, `crates/ui`, with its own `crates/ui/Cargo.lock`. That file was made on 2026-12-28
from GPUI Kit's own lock file at `v1.1.0` (commit `69b14e8f8481e4e675b179c38dfff33e29b304f5`), without compiling
anything and without fetching a crate's source.

The counts below come from the lock file and from crates.io's index, read on 2026-12-28, not from a build.

| Counted | Crates |
|---|---|
| In GPUI Kit's lock file | 1230 |
| In the app's lock file, for every system | 807: 803 from crates.io and our own 4 |
| Of these, used by a build of the app for Windows | 341, of which 23 only by build scripts |
| From git, or from anywhere else | 0 |
| Withdrawn on crates.io | 0 |

**Compared with the kit's lock file.** No crate is older than the kit has it. Four are newer, since our own crates use
the newer version in the root's `Cargo.lock`:

| Crate | In the kit's lock file | In the app's | Released |
|---|---|---|---|
| `regex` | 1.13.1 | 1.13.2 | 2026-11-18 |
| `regex-automata` | 0.4.18 | 0.4.19 | 2026-11-18 |
| `regex-syntax` | 0.8.11 | 0.8.12 | 2026-11-18 |
| `serde_json` | 1.0.151 | 1.0.157 | 2026-12-07 |

Four are there for our own crates and not in the kit's file in this version: `fancy-regex` 0.20.2 (2026-11-11),
`unicode-normalization` 0.1.26 (2026-10-16), `windows-sys` 0.101.0 and `windows-link` 0.101.0 (both 2026-11-30).
`fancy-regex` is at 0.22.0 since the crate bumps of 2026-12-28 (DB7 in `docs/phase2/engine.md`).

**Younger than 14 days.** 17 of the 803 were released after 2026-12-14, all on 2026-12-21. Every other crate is from
2026-12-14 or before.

- `gpui-kit` 1.1.0 and `gpui-base` 1.1.0 are built into the app. They are two parts of GPUI Kit, released together.
  The kit asks for `gpui-base` from 1.1.0 on, so no older version fits. Both are allowed by the owner's exception of
  2026-12-28 from the 14-day rule: it covers the kit, the crates the kit pins exactly, and `gpui-base`.
- 15 are only named in the lock file. They belong to features of the kit that the app leaves off: `gpui-component`,
  `gpui-component-macros` and `gpui-kit-assets` 1.1.0, and the twelve `gpui-fast` crates 0.1.24. The exception does not
  cover them. They may stay in the file as long as no build for Windows uses them, and none does.

`gpui` 0.3.0 and the crates that belong to it were released on 2026-12-09.

**`serde` moved in the root's lock file too.** The root's `Cargo.lock` had `serde`, `serde_core` and `serde_derive`
1.0.229. That version was withdrawn on crates.io on 2026-12-08, with no reason given, and cargo does not move a lock
file to a withdrawn version. The app's lock file has 1.0.230, released on the same day, as the kit's has. With the
owner's yes of 2026-12-28 the root moved to 1.0.230 as well: the version and the checksum of these three entries, and
nothing else in the file.

So both files give our own crates the same version of every crate they name. The test
`our_crates_use_the_same_versions_in_both_locks` compares the nine crates they name and passes.

## What the next pull requests take

- **Pull request 2:** done, see [its notes](app-engine.md):
  - the engine starts the app with `--quiet` (`win::DesktopApp`, `engine::app_run`);
  - `hello` and `ui_quit` are answered by the engine;
  - one version constant is in `core` (`lazymkv_core::VERSION`);
  - the engine's reason for not starting is in `start-refused.json`.
- **Pull request 3:** done, see [its notes](app-status.md):
  - the pipe, the status page, the bulbs, titles that get smaller, the page for "not running";
  - the icon's state, tooltip and menu ([notes](app-status.md#the-icon));
  - Windows' messages with a click that leads to the disc (SH-E9, [notes](app-status.md#windows-messages));
  - the release zip with the app, the fonts' licences and the app's notices, and `release.yml` no longer leaves out
    changes of `crates/ui` and `crates/app-model`;
  - CI starts the shipped program;
  - `Page::ALL` is the one list of the pages, and a button, a card and a `Live` text take a name that is made while the
    program runs;
  - version information in `app.rc`.
- **Pull request 4:** all optical drives, mapped drive letters, the helper with ordinary rights for keys, Windows'
  folder dialog; another way to open a page if its address has a query (SH-E13).
- **Pull request 5:** Help, and the checks by hand.
- **The first pull request with a page longer than the window:** done, see [the status page's notes](app-status.md):
  a scrollbar that one can see, with a contrast of 3 to 1 and 24 px to press on (SH-E31), and a focus that stays in view
  after a zoom.
- **Every later control:** a look under the mouse and one while it is pressed (SH-E34).

**The pull request with the installer** (where each point was answered: [the set-up's notes](tasks-and-setup.md) and the
design `docs/superpowers/specs/2026-12-29-installer-design.md`, part 6.5):

- the program's folder, and `--install-tasks` for real. Each step of it can take up to 30 seconds. Part 4 built `--quiet` and
  the folder; the program's folder came with pull request 5 ([notes](installer.md));
- `scripts/engine-task.ps1` still makes the task `lazymkv-engine` and must stop doing so then. Done by pull request 5,
  which deleted the script;
- `--install-tasks` gives the engine's task only `--no-window`. A task that the script made with `-Data` also has
  `--data DIR`. That must be carried over or refused, or the engine looks for its data in the usual folder. Refused
  (TS-R3, TS-R7);
- the engine's task names the user by the account's number (SID). Windows takes it, but nobody has seen it fire at
  sign-in. Still open: the proof on a real PC (the design, 9.2);
- an ordinary program can make the folder `\lazymkv` in Task Scheduler first. What it can do there then is not known. In
  the trial the folder had Task Scheduler's own rights, by which any signed-in user may write to it. The task in it had
  ours. Such a folder is made anew with our rights (TS-R4);
- a task of our name whose rights leave out Administrators: can it be removed? If not, each installation fails with an
  error, and nothing is taken over. It can't, and the error is a sentence (TS-R8);
- when a removal and the look-up after it both fail, the task counts as gone. For the earlier task `lazymkv-engine` that
  could leave two engine tasks without an error. Only Windows' code for "not there" counts now (TS-R2);
- the uninstaller also removes the folder `lazymkv-app`. `lazymkvctl setup undo` does.

## What stays open

- Windows 11 can put a new icon behind the small arrow beside the clock. "You find it beside the clock" is then not
  quite true. In the trial the icon was found.
- A program that takes the app's name first keeps it from starting (SH-E12).
- With User Account Control switched off the app cannot open a web page with ordinary rights. It shows the address in a
  box instead.
- A taskbar that always refuses the newer kind of icon (`NIM_SETVERSION`) would make the icon come and go.
- At its start the app drops the variables that are not Windows' own, but keeps `SystemDrive`, `ComSpec` and
  `ProgramData` as the user's environment has them. The place of its own folder does not come from them.
- When the folder `lazymkv-app` is refused, "lazymkv keeps working" is said again in each run.
- A right press on the bar that is let go outside the window is remembered until the next button is let go in it.
- One call in the test of the message boxes has no time limit of its own. A box that hangs would hold the test until the
  job's limit.
- A second screen has not been tried, so neither has a window that goes to a screen with another scale.
- After a quick move onto a button in the bar, the button can stay dark for one move of the mouse or two more. That
  takes an app that was busy just then, and that Windows' own part of the bar asks to hear when the mouse leaves. Nobody
  knows whether it does.
- GPUI's source says that Windows can ask for the part under the mouse while GPUI draws, on the app's own thread. The
  guard of SH-E43 cannot tell that from the question ahead of a move, so that move could be lost. The answer is then
  late until the next move.
- One failure can be told twice. When the app that the task starts refuses with a box of its own, the first process
  hears nothing of it. It waits its 15 seconds, asks Windows' question and starts another app, which may refuse for the
  same reason. The two processes would need a way to tell each other.
- When two administrators are signed in at the same time, each has an app of their own, but the PC has one folder
  `lazymkv-app`. Both apps then write into the same log, and the later start moves the log of the other one aside.

## Tests

- On the Mac, `-p lazymkv-app-model`: 39 passed, and 1 for the lock files.
- On the Mac, `-p lazymkv-platform --lib --features fakes`: 187 passed, 1 ignored.
- In `app.yml` on `a9ffb789` (run 52368048838): green with the whole start test, 48 passed plain and 54 with `demo`. On
  `67be3053` (run 52359687513) it was green too.
- The runner has a mouse, and Windows only does not draw it: `SM_MOUSEPRESENT` is 1, and the flags of `GetCursorInfo`
  are 2, which is `CURSOR_SUPPRESSED`. So the start test goes by the picture that the window gave the mouse last.
- Without the told move (SH-E43) the start test is red, as it should be. In run 52364785654 it was taken out, and the
  test stopped at the first jump from Help to Close. The check of the mouse's picture comes later in the start test and
  was not reached, so nobody has seen it red by itself.
- In the same run three tests of `platform` were red. Two of them are still there:
  `the_first_answer_is_for_the_place_where_the_mouse_is` and `a_question_without_a_move_behind_it_tells_of_none`. The
  third was `windows_own_question_tells_of_the_mouse`. The tests ran one at a time there, and this one still counted the
  questions of other threads. So it did not show that Windows itself had asked. It is gone since (SH-E47).
- In `ci.yml` on `6a2f9f52`: green on three systems, with 6322 tests on Windows. In some runs GitHub had no machine for
  the macOS job, so it did not start.
- In `ci.yml` on `67be3053`: one test red on Windows, the one of a window that fills the screen at a new scale. It had
  never passed. Each push ends the run before it, and so between `20e4af02` and `67be3053` no run came to its end on
  Windows. That is why it was found late (SH-E46).
- In `ci.yml` on `a9ffb789` (run 52368048809): the test of the new scale is green on Windows, and 359 tests of
  `platform` passed. The only red one is gone since (SH-E47).
- The tests of the top bar that need a mouse fail in CI when there is none. Elsewhere they say "skipped" and pass.

The Windows half and the app itself are compiled only in CI.
