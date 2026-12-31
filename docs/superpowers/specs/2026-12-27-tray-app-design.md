# The desktop app: tray icon, guided set-up and status

Date: 2026-12-27.
Status: approved by the owner on 2026-12-27, with the recommended answer to each of the six points in part 16 (TO-1 to TO-6). The first pull request of part 15 is built since 2026-12-28 (krcm0209/lazymkv#98); its notes are `docs/phase5/app-shell.md`. Where it went another way, this document says so at that place. Reviewed once by a fresh reader, whose findings are worked in. The six points and their answers are in part 16, the designer's own calls in part 17 (TC-1 to TC-32).

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`. This document works out its section 13 for phase 5a (PU-9). "The keep design" is `docs/superpowers/specs/2026-12-27-what-to-keep-design.md`, written at the same time in another session. It owns the texts of the questions on what to keep and the two expected times.

The pictures are in `docs/superpowers/specs/2026-12-27-tray-app/`. All titles, hosts and folders in them are made up. They are drawn with the fonts of the reader's own system, so the letters differ from the app's.

## 1. Purpose

Release 0.1 goes to people who have never seen lazymkv. Their first disc has to work without the owner's help. The app is what they see: it leads them through the set-up, says what lazymkv is doing, and tells them when it needs something.

## 2. What the owner decided

| Decision | When |
|---|---|
| Rust with GPUI Kit (D5) | 2026-10 |
| The app runs elevated, started by the engine; only elevated programs may talk to the engine (P6) | 2026-10-21 |
| 5a is the tray icon, the set-up, the status and the choices of 13.1; history and settings pages are 5b (PU-9) | 2026-12-27 |
| The review page is part of release 0.1 too: "Yes, add it to 0.1" (the spec's D26). Until then it was in 5b | 2026-12-29 |
| The look: a 90s movie theater, dark and neon, that meets WCAG 2.2 (part 5) | 2026-12-27 |
| The set-up goes one step at a time | 2026-12-27 |
| lazymkv also shows Windows messages, and they can be switched off | 2026-12-27 |
| GPUI Kit 1.1, with a small tray part of our own | 2026-12-27 |

## 3. Goals, non-goals and anti-goals

Goals:

- A person who has never heard of a codec gets from a new PC to the first finished movie alone.
- One look at the status answers three questions: what is lazymkv doing, when can I take the disc out, does it need me?
- Every problem is said in plain words, with what to do about it.
- The app can be used by keyboard alone, with a screen reader, at 200% text size and in a Windows contrast theme.
- Closing or crashing the app never touches a disc.

A disc that lazymkv is not sure about is answered on the review page, which has a design of its own. It is there for a movie. Until its part for shows is built (part 15), a show's questions open today's text sheet in a console window, and the first goal does not hold for a show that lazymkv does not recognize. No release goes out in that state.

Non-goals:

- The review page (in 5a, with a design of its own), the history and settings pages (5b), the installer and the protections of PU-10, the texts on what to keep, other languages than English.
- Two drives working at once (the spec's 16.1, "Not taken").
- A look that can be themed by the user.

Anti-goals:

- A set-up that ends with "all good" and a first disc that then waits for something nobody mentioned.
- Theater words that hide what is happening. "Now showing" is decoration. The plain sentence stands beside it.
- A second set of rules in the app. The app shows what the engine says and never decides about a disc.
- Anything chosen here that the review page or 5b would have to undo (part 14).

## 4. Approaches considered

**The toolkit's version.** GPUI Kit moved from 0.7 to 1.1 since the October trial.

- *A, Kit 1.1.0 on `gpui` 0.3.0, with our own tray part* (the owner's choice). Newest; its makers promise no breaking change within 1.x; it has the better screen reader support. The published tray add-on does not fit it.
- *B, Kit 0.13.0 with `gpui-tray` 0.3.0.* No tray code of ours. But the add-on's makers say it was not run on Windows, and the move to 1.x would come later anyway.

**Where the app's code lives.** GPUI brings several hundred crates and long builds. CI builds and tests the whole workspace on three systems, and `Cargo.lock` is only moved on the owner's word.

- *A, two crates: `app-model` in the workspace, `ui` in a workspace of its own* (my call, TC-1). All logic and wording sits in `app-model`, which has no GPUI, builds in seconds and is tested on all three systems. `ui` holds only what draws. It has its own `Cargo.lock`, so today's lock gets one entry for `app-model` and no GPUI crate, today's CI commands stay, and nobody's local build pulls in GPUI. Cost: two lock files. A check in CI compares them for the crates that our own crates name directly, such as `windows-sys` and `serde`: these must have the same version in both.
- *B, one `ui` crate in the workspace.* Simpler to look at. But every `--workspace` command would need an exception, on Linux and macOS too, and the lock would grow by hundreds of entries.

**Windows messages.** The app runs elevated.

- *A, the tray icon's own messages* (`Shell_NotifyIconW` with `NIF_INFO`; my call, TC-2). Windows shows them like any other message. They need no registration by an installer and come from code we write anyway. They have no buttons: a click opens the app at the right place.
- *B, GPUI's own messages.* They can carry buttons. But they need an app identity that an installer registers, and Microsoft's own newer message library names elevated apps as not supported. Whether that also holds for the older calls that GPUI uses is not verified.

Both are tried in the first pull request on the mini PC (part 13.4). If A does not appear from an elevated app, B is tried. If neither does, the owner decides. A appeared in the first trial on 2026-12-28, and a click on it opened the app, so B was not tried.

**The start at sign-in.** Task Scheduler needs either the `windows` crate or `schtasks.exe`.

- *A, `schtasks.exe` with an XML file* (my call, TC-3). No new crate. The settings are the ones `scripts/engine-task.ps1` uses today. Success is read from the exit code, never from the translated output. The XML is written into the engine's protected data folder, and `schtasks.exe` is started by its full path in the system folder. In a temporary folder another program could swap the file and so get highest rights.
- *B, the `windows` crate.* Exact errors, but a large crate in `platform` for two calls. The phase 2 design kept it out for its build time.
- *C, Task Scheduler's own programming interface, called by hand over `windows-sys`* (**this is what was built**, SH-E18 and SH-E23). A was built first. CI then showed that `schtasks.exe` with an XML file leaves the old owner and the old rights on a task that is already there, so another program could keep its hold on ours. With C no file is written, so there is none to swap, and still no crate is new. Each task is removed first and then made. Looking up, starting and removing stay with `schtasks.exe`, by its full path and its exit code, as in A.

## 5. The look

![The status while a disc is copied](2026-12-27-tray-app/status-copying.svg)

A theater lobby at night: a lit sign with black letters in a neon frame, amber dot-matrix digits, ticket stubs, and a strip of black-light carpet at the bottom.

- **The sign** carries the one thing that matters on a page. On the status page that is the disc. In the set-up it is the question.
- **The row of bulbs** under the sign is the progress bar. A bulb lights when the copy moves on.
- **Ticket stubs** are finished work: gold for a movie, teal for episodes. The words say which, too.
- **The lights go out** when lazymkv is not running. The page then says so in words.

**The top bar** is the app's own, on the page's black, in place of Windows' title bar (Ruling SH-E37). One row holds the name, the pages, Help and, in the window's corner, Minimize, Maximize or Restore, and Close. It stays while the page scrolls below it. This is so down to a width of 640 px at 100%. When later pages make the row longer, its limit may grow, but at half of a screen that is 1920 wide (960 px at 100%) everything stays in the one row (Ruling SH-E44, from the second trial). Below the limit, which larger text reaches in a wider window, the bar holds only the name and the three buttons, and the pages and Help are in a second row that scrolls with the page. No line is between the two rows, nor below the bar. The bar must do all that Windows' own does: the app tells Windows which part of it is which, so Windows itself moves the window, snaps it and offers the places for that on Maximize. The app adds what Windows and GPUI then leave out: a screen reader's press on the three buttons, the window's menu at a right-click, an answer to Windows for the place where the mouse is now (GPUI's own is one move late, so the arrows of the window's edge could stay on Maximize; Ruling SH-E43), the buttons' top edge (where GPUI would change the window's size instead), the light on what the mouse rests on after a quick move from the page to the bar, and the right place of a window that fills the screen when the screen's scale changes. A control that is put into the bar later must keep the mouse from the ground behind it, or the window moves when it is pressed.

### 5.1 Colors and letters

![Colors, letters and controls](2026-12-27-tray-app/look.svg)

The colors are fixed names in one file of `app-model`. A unit test works out every pair's contrast and fails below the limit, so a later change of color cannot break it unnoticed.

| Name | Value | Used for | Lowest contrast | Limit |
|---|---|---|---|---|
| Black, card, sign black | `#0E0B12`, `#1A1522`, `#08060B` | grounds | | |
| Popcorn white | `#F7F1E6` | text | 15.9 | 4.5 |
| Dusk | `#C9BFD6` | side notes | 10.1 | 4.5 |
| Teal tube | `#3BE3D0` | works, links, second button | 11.1 | 4.5 |
| Bulb gold | `#FFC53D` | main button, progress, digits | 11.3 | 4.5 |
| Pink tube | `#FF5A78` | the frame of what needs the user | 5.9 | 3 |
| Exit coral | `#FF9C8F` | problems | 8.8 | 4.5 |
| Tube off | `#8A7F9C` | edges of fields and cards | 4.7 | 3 |
| Sign cream with ink `#15101C` | `#FFF3D6` | letters on the sign | 16.9 | 4.5 |
| Sign red on cream | `#B3122E` | the small line on the sign | 6.2 | 4.5 |
| Button under the mouse, pressed | `#342B4F`, `#241E36` | the ground of every button but the main one, under its letters and its edge | letters 11.6, edge 3.4 | 4.5, 3 |
| Main button under the mouse, pressed | `#FFD772`, `#E0A521` | its ground and its edge | 8.5 | 4.5 |
| Close under the mouse, pressed | `#B3122E`, `#8A0E24` | the ground of the button that closes the window, under its sign | 6.1 | 4.5 |

Every control answers to the mouse: its ground changes under it and once more while it is pressed, and nothing moves, changes its size or is animated (Ruling SH-E34, from the first trial). The fields, switches, links and choices of later pages need both states as well, and in a contrast theme both are the theme's highlight with the theme's own letters for it.

Fonts shipped with the app: Anton (letters on the sign), Jersey 10 (digits), Barlow (everything one reads). All are under the SIL Open Font License. Their licence texts go into `licenses\`. The fonts are three downloads that the owner is asked for by name when the first pull request starts.

A title may hold letters these fonts lack, such as Cyrillic or Japanese. Windows' own fonts then stand in. This is tested with made-up titles. A long title goes onto a second line, then gets smaller, down to 38 px. It is never cut off.

GPUI draws the glow of a frame, but it has no glow for text. The name "lazymkv" is therefore a picture, made once from Tilt Neon, with the word as its accessible name. The carpet is a picture too, and hidden from screen readers. It lies on the page's own black, since the owner did not like a ground of its own in the first trial. It never makes a page scroll that fits without it: there it takes the room that the page leaves in the window, at most 112 px, is drawn smaller where that is less, and is left out below 40 px. A page that is longer than the window ends with all of it (Ruling SH-E35).

### 5.2 Meeting WCAG 2.2, level AA

| Criterion | How |
|---|---|
| 1.1.1, 4.1.2 | every control has a role and a name; pictures without meaning are hidden from screen readers |
| 1.4.1 | no state by color alone: each has a mark and a word |
| 1.4.3, 1.4.11 | the table above, held by a test |
| 1.4.4, 1.4.10 | text up to 200%; below 980 px of width the cards form one column, and below 640 px only the name and the window's buttons stay at the top (Ruling SH-E44); no sideways scrolling, down to 320 px in the drawings; all but the carpet is at most 1280 px wide, which grows with the text, and stands in the middle (Ruling SH-E36) |
| 2.1.1, 2.1.2, 2.4.3 | everything by keyboard, in reading order, with no trap; the window's own three buttons are left out as in any window, and Alt+Space, Alt+F4 and Windows with an arrow do the same |
| 2.4.7, 2.4.11 | a cream ring, 3 px wide, 3 px away from the control; the page scrolls so that it is never hidden, and it scrolls below the top bar, not under it |
| 2.2.2, 2.3.1 | nothing blinks, scrolls or flickers |
| 2.5.8 | buttons are at least 44 px high; the limit is 24 |
| 3.2.6 | Help is always at the same place, top right |
| 3.3.1, 3.3.3 | a problem stands at its field and says what to do; "Next" leads to it |
| 3.3.7 | nothing is asked for twice |
| 3.3.8 | keys and passwords can be pasted and shown |
| 4.1.3 | a new state is announced once, politely; the percentage is not announced, it can be read on demand |

WCAG is written for web pages. For a desktop program it is applied as the W3C's note WCAG2ICT describes. Whether the app really meets it can only be said after the checks by hand in part 13.3.

**Contrast themes.** GPUI 0.3.0 has no code for them on Windows (searched in its source). `platform` reads the setting and Windows' own colors and tells the app when they change. The app then uses those colors, without glow, carpet or colored fills.

**Text size.** GPUI 0.3.0 does not read Windows' text size setting (corrected while the first plan was written). `platform` reads it and tells the app when it changes. The app also has Ctrl and plus, Ctrl and minus, from 100% to 200%. Both together go up to 225%.

## 6. The parts

| Part | What it holds | Depends on |
|---|---|---|
| `crates/app-model` (new, in the workspace) | the connection's state, the picture of the engine built from its messages, what each page shows, the steps of the set-up, the colors, every sentence that is not `core`'s | `core`, `platform` |
| `crates/ui` (new, a workspace of its own) | `lazymkv.exe`: windows, pages, controls, fonts, pictures | `app-model`, `gpui-kit` |
| `platform` (grows) | `Tray` with a fake; `Autostart` for Windows; Windows' colors; a list of all optical drives, empty ones too (today only drives with a disc are known); resolving a mapped drive letter; opening a link with ordinary rights and outside any Job Object | `windows-sys` |
| `core` (grows) | the new messages of part 11; `check_text`, the plain sentence for each result of a check | |
| `engine` (grows) | part 11; starting the app; `ui_quit` | |

**Threads.** One thread reads the pipe and passes messages to the app over a channel. The window's thread never waits for the pipe. The tray has a thread of its own with a hidden window, as `DriveWatcher` has.

**One place for words.** What lazymkv says about a job is made in the engine, in the words of PU-3 (phase 4b), and what it says about a check in `core`. Both are the same in the app, in `lazymkvctl` and in a message. The app's own words (titles of steps, buttons, hints) are in one file of `app-model`.

**Versions.** `gpui-kit =1.1.0`, `gpui =0.3.0`, pinned exactly, without the kit's styled layer: its unstyled one has the buttons, fields and dialogs, and the look is ours. An upgrade is a pull request of its own. The app and the engine take their own version from one constant in `core`, since both link it.

## 7. Starting, closing, stopping

### 7.1 Two tasks in Task Scheduler

| Task | Runs | Starts |
|---|---|---|
| `lazymkv\engine` | `lazymkv-engine.exe --no-window`, highest rights, own account | 30 seconds after sign-in |
| `lazymkv\app` | `lazymkv.exe --elevated`, highest rights, own account | only when asked |

The installer registers both. The app can repair them. Registering them removes today's task `lazymkv-engine` in the same step, so that two engines never race at sign-in. The trial on the mini PC uses names of its own and removes them again.

- **At sign-in** the engine starts, opens its pipe, and starts the app with normal priority. Only the icon appears. The window opens by itself only until the set-up was finished once.
- **From the Start menu** `lazymkv.exe` starts with ordinary rights. It first asks a running app to show its window, through a named event. If there is none, it runs the task `lazymkv\app`. Then it ends. This way Windows asks no question each time, as the first trial showed. If the task is missing or does not start, Windows' usual question appears.
- **One app at a time.** A named mutex sees to it. A second app asks the first to show its window and ends with code 0.

**Safety.** Both tasks run fixed programs from the program's folder, which only an administrator can change. An ordinary program can start the app's task, but it gives it no arguments. The engine's it can only read (SH-E16): the right to start a task is also the right to end it, and such a program must not stop a disc in work. An elevated program still inherits environment variables that any ordinary program may set. So the app cleans its own environment and that of what it starts by the engine's rule for its children, and loads libraries only from its own and the system folder.

**The app says who it is.** After it connects it sends `hello` with its version. The engine then watches that process (not so as built: part 19). Only this client may send `ui_quit`. An engine that was replaced waits 10 seconds for a running app to say hello before it starts one.

### 7.2 Closing

- Closing the window leaves the icon. The first time, a message says so: "lazymkv keeps working. You find it beside the clock."
- The icon's menu has "Close this icon (discs still work)" in place of "Quit" (TC-6). It asks once: "Discs still work. Windows messages stop until you open lazymkv again or sign in again." Then it sends `ui_quit` and the app ends. The engine does not start it again until then.
- If the app ends in any other way, the engine starts it again after 2 seconds, at most 3 times in 10 minutes. Then it stops trying until its own next start and writes that to the log.

### 7.3 When the engine is not there

![lazymkv is not running](2026-12-27-tray-app/status-not-running.svg)

| What the app finds | What it shows | What the user can do |
|---|---|---|
| Nothing listens on the pipe | "lazymkv is not running. A disc you put in now is not copied." | Start lazymkv (runs the task) |
| The task is missing | the same, with "Windows no longer starts it by itself" | Repair (registers both tasks, then starts) |
| It does not start within 30 seconds | "lazymkv did not start", with the reason. The engine writes why it refused to start into a small file in its data folder; today it says so only in a hidden window | Start again, Help |
| The Windows account is not an administrator | "lazymkv needs a Windows account that is an administrator. This one is not." The app sees this itself, before anything else. It says it in Windows' own box and ends: such an app has no icon and nothing to connect to (Ruling SP-R9) | nothing here |
| The pipe is there but refuses the app, or the other end is not this user's engine | "lazymkv can't be reached. Perhaps another Windows user on this PC is running it." | Try again |
| The engine goes away without `stopping` | the app looks for it for 30 seconds, then shows the first row. It never starts the engine by itself: the engine's own watcher does that, at most 3 times in 10 minutes (Ruling SP-R32; the installer's design, 6.2). This is PU-10's "a dead engine is started again" | Start lazymkv, once the first row is shown |
| The engine says it is being replaced | "lazymkv is being updated. This takes about a minute." | nothing; the app ends itself, and the new engine starts the new app |
| The engine's version is not the app's | "lazymkv was updated. Start it again to finish." | Restart lazymkv. While the engine works the button says "Restart when lazymkv is idle" and does so. It never forces a stop |
| The messages have another protocol version | the same row, and nothing else is shown | the same |

The app knows a stop on purpose from a crash by the `stopping` message (part 11).

## 8. The status page

### 8.1 What it shows

The sign, then three cards: this disc, what waits for the user, and what was done today.

![No disc in the drive](2026-12-27-tray-app/status-no-disc.svg)

| State | Sign | Digits |
|---|---|---|
| No disc, all well | "Put a disc in" | Ready; free space |
| A disc is being read | the disc's own name, "Reading the disc" | the time since the start |
| Copying | the title, "Copying from the disc" | percent; disc out; in your library |
| The drive has trouble reading | the same, with "The drive has trouble with this disc. lazymkv keeps trying." | the same; the times are left out |
| Disc out, work goes on | "The disc is out", the title in the card below. It stays true once the disc was taken, which no program can know of every drive. It shows only for a copy that the app saw end. "Take the disc out" is for a disc that the drive did not let go (Rulings SP-R12 and SP-E113) | in your library |
| Waiting for a thing (space, share, key, internet, database, program) | "Waiting", the title, its plain sentence (part 11) | since when |
| The disc was copied before | the title, "You already have this one. The disc comes out." | |
| A disc could not be copied | the title, "Could not be copied", its plain sentence (part 11) | |
| The set-up was never finished | "Finish the set-up first", with the open step | |

If several are true at once, the first of these wins: not running, a set-up never finished, a disc in the drive, waiting, no disc. Everything else is in the cards, so nothing is lost.

Once the set-up was finished, a check that fails later never takes the sign. It is a line under "Waiting for you" with a button to its step. A check that has not run since the engine started is shown as "not checked yet", not as a problem.

**This disc** has four steps in plain words: read the disc, copy the movie, check the copy, put it in your library. Every action of the engine belongs to one of the four. The match is written out in full, so a new action does not compile until it has its place.

**Waiting for you** lists held and waiting jobs, the oldest first, each with one sentence and one button. For a held job the button "Answer" opens the review page. Until that page's part for shows is built (part 15) it opens today's review sheet (`lazymkvctl review JOB`) for a show, in a window of its own. A held job that was answered and waits for its turn says "Answered. It goes on in a moment." in place of its question, and has no button (RC-14 of that page's design). For a waiting job it is "Try again", for a failed one "Try again" and "Delete this copy". "Delete this copy" asks first and says how much data it deletes (`discard_preview`). For a disc that was copied before there is "Copy it again" (`rip_again`).

**Stopping.** While a disc is copied, "This disc" has the button "Stop this copy" (`cancel`). It asks first. The disc then waits under "Waiting for you" with "Try again" and "Delete this copy".

**Done today** lists what was filed since midnight, and at least the last two. With the review page each gets "Change something" (that page's design, 8.4).

### 8.2 The two times

"Disc out" and "In your library" come from the engine (the keep design, part 11). They are clock times in the form Windows is set to, rounded to 5 minutes. A sentence has the minutes that are left, rounded to 5 as well: "The disc comes out in about 20 minutes." Below 5 it says "in a few minutes" (Ruling SP-R17). When the engine has none, the line says "no estimate yet", as the keep design has it. That is so for most of the first disc: the copy itself gets a time after a twentieth of its work, the library not before the first job is through. The app never works out a time of its own.

### 8.3 How often it changes

The engine sends progress at most once a second. The page is redrawn only when something visible has changed. With the window closed nothing is drawn, and only the icon's tooltip changes.

## 9. The guided set-up

### 9.1 How it is written

- One question on the sign. Under it one or two sentences that say why lazymkv asks.
- No word that needs looking up. Where another program uses one, such as "API Read Access Token", it is quoted as the thing to look for, never explained as a concept.
- A check says OK, Problem or Not needed, then what was found. A problem says what to do, in the order in which to do it.
- A folder, a key and an address are tried before they are saved. One that fails is not saved, and the old one stays.
- Everything can be opened again later from the list at the left, in any order. A finished step stays finished until its check fails.
- Nothing is asked for that lazymkv can find out by itself.

Each step is judged by its checks, not by a record. One thing is recorded: that "Finish" was pressed once (`setup_done`, part 11). A step that breaks later, such as a key that runs out, shows its problem in the same place with the same words, but it does not bring the set-up back.

### 9.2 Before the first step

The app first looks whether the Windows account is an administrator (7.3). The installer has put everything of lazymkv in place and started the engine. The window opens at step 1. FFmpeg and the text reader come with lazymkv, so no step names them (amended 2026-12-30, krcm0209/lazymkv#166: MKVToolNix left the release). If one is missing or changed, the last check says: "A part of lazymkv is missing. Install lazymkv again. Your settings stay."

A disc put in during the set-up is not copied. The engine has to learn this. Today it holds a disc back only while `staging_root` is unset or a setting is wrong, and with the keep design also while a question is open. A disc could so start after step 4 with settings that are not all there, and a job keeps the settings it began with. With `setup_done` it starts no new job before "Finish". The app says: "Your disc waits. lazymkv starts with it when the set-up is done."

### 9.3 Step 1: MakeMKV

![Step 1](2026-12-27-tray-app/setup-1-makemkv.svg)

| Check | Good | What a failed check says |
|---|---|---|
| MakeMKV is there | "Version 2.1.0 is installed." | "MakeMKV is not installed. Open its website, download it and install it. Then choose Check again." |
| It is new enough | | "Version 1.17 is too old. lazymkv needs 2.0.0 or newer. Install the new one over it." |
| MakeMKV is closed | | "MakeMKV is open. Close its window, then choose Check again." While it is open lazymkv cannot ask it, and repeats its last answer |
| MakeMKV does not complain about its key | "MakeMKV accepts its key.", or for a fresh install "MakeMKV is in its free trial. It needs a key when that ends." | "The key has run out. Open MakeMKV, choose Help, then Register, and paste a new key. Then close MakeMKV." With the buttons "Open MakeMKV" and "Where to get a key" |
| A drive is there | "One drive found." | "No disc drive found. Plug it in, wait a moment, then choose Check again." |
| Java (never stops the set-up) | "Java 8 is installed." | "Not installed. On some discs MakeMKV uses it to tell the real movie from copies made to mislead." |

MakeMKV has five messages about its key, and lazymkv treats all five as a stop. Which of them a fresh install prints, and what each means, was never recorded. This is looked up and recorded before pull request 4 writes its words, since a trial that still runs must not read as "run out".

**As built** (2026-12-31; notes in `docs/phase5/administrator-protection.md`). There are six messages: `5053` was added. MakeMKV 2.1.0 printed it on a PC where it found no key and no free trial had begun. The text above was written before that.

lazymkv never types a key into MakeMKV. The app starts MakeMKV's window itself, outside any Job Object, so that it stays open when the app ends. Whether MakeMKV's installer may be started from here is a later question (D17). "How to get it" for Java opens a page in the documents. It names Eclipse Temurin 8 (64-bit), which passed the check of the menu runtime's step 3 (`docs/menu-agent/agent-harness.md`, point 9 of "Before you turn it on").

### 9.4 Step 2: folders

![Step 2](2026-12-27-tray-app/setup-2-folders.svg)

Three folders: movies, TV shows, work in progress. All three are needed (TO-2). Beside an empty TV field stands the button "Make a folder for shows next to the movies". Without a TV folder a disc with episodes would be copied for an hour and then stop at a question that cannot be answered on the sheet.

| Check | What a failed check says |
|---|---|
| The folder is there | "This folder does not exist. Choose another one, or make it first." With the button "Make this folder" when the folder above it exists |
| The other computer answers | "The computer homeserver does not answer. Is it switched on?" |
| It lets lazymkv in | "This folder asks for a name and a password." The two fields open under it |
| The name and password are right | "homeserver did not accept this name and password." |
| Windows has no other login to that computer open (error 1219) | "Windows is already connected to homeserver under another name. Restart the PC, then enter the name and password here." |
| lazymkv can write, rename and delete | "lazymkv can open this folder but can't save in it. On the computer that holds the folder, let your account change files there. Then check again." |
| There is room | "Only 40 GB are free. A 4K disc can need about 100 GB." A warning, not a stop |
| It is not inside lazymkv's own folder | "Please choose a folder outside lazymkv's own folder." |
| None is inside another in a way the engine refuses (EP-R29) | "One of lazymkv's folders is inside another. The work in progress needs a folder of its own, outside the movies and the TV shows." |
| A folder is shared under that name (EP-R30) | "This folder does not exist. Choose another one, or make it first." |
| The name may open the folder (EP-R30) | "homeserver knows this name, but does not let it open this folder. On that computer, let your account in. Then check again." |

- **Folders on another computer: will it still open tomorrow?** An elevated program can get in today through a login that Windows forgets at the next restart. That happened on the mini PC. The engine can tell the two cases apart (`access`). If a folder opens, but not with lazymkv's own login, the step says: "lazymkv gets in now. To make sure it still does after a restart, enter the name and password you use for homeserver." This can be skipped, since some shares need no password.
- **After each start** the engine checks the three folders by itself, not only MakeMKV as today, and sends a message if one no longer opens (as built, a little later: part 19).
- **One try for each press.** The engine never repeats a refused password by itself, so that the account is not locked.
- **Drive letters.** An elevated program does not see drive letters that stand for a network folder. If the user types or picks `Z:\Movies`, the app looks up what `Z:` stands for and says: "Z: is \\homeserver\media. lazymkv uses that name." If it cannot find out, it asks for the full name.
- **Picking** uses Windows' own dialog. Dragging a folder in does not work for an elevated window, so the app does not offer it.

### 9.5 Step 3: movie names

![Step 3](2026-12-27-tray-app/setup-3-names.svg)

Each user needs a key of their own (ruled earlier). The step cannot be skipped: without it every new disc would wait. TMDb seems to ask in a form what the key is for. If so, the step says what to write there. The form is looked at when the words are written.

| Check | What a failed check says |
|---|---|
| Something is entered | "Paste your key here first." |
| It looks like the long key | "This is the short key. lazymkv needs the long one, called API Read Access Token. It is on the same page." |
| TMDb accepts it | "TMDb does not accept this key. Copy it again, the whole text." |
| TMDb answers | "TMDb does not answer. Is this PC online?" |

The line TMDb asks for is shown here and under Help: "This product uses the TMDB API but is not endorsed or certified by TMDB."

### 9.6 Step 4: what to keep

![Step 4](2026-12-27-tray-app/setup-4-what-to-keep.svg)

The app takes the questions, their answers, their pages and the refusals from `core::keep` and shows them as they are. The words in the picture are stand-ins. What the app adds:

- One page at a time: the broad question, then the pages of the keep design.
- All answers of a question look the same. None is chosen, marked or larger. "Skip" has the same place at each question.
- Each answer says how many questions follow it. "Keep everything" is followed by up to three on what plays first, "Let me choose" by the pages.
- The line "Your answer" says how many questions are open. When none is, it says back, in `core`'s words, what will be kept, before anything is saved. It is announced to screen readers when it changes.
- The step is finished when no question is open. Until then the list at the left says "3 questions open".

### 9.7 Step 5: messages

![Step 5](2026-12-27-tray-app/setup-5-messages.svg)

Three switches: Windows messages (on), Home Assistant (off), another program (off). In the picture Home Assistant is switched on to show its field. Switching one off keeps its address, so that it need not be entered again. "Send a test message" is PU-3's test message; it uses every channel that is on and says for each whether it went out. The check only finds out whether something answers at the address, so the text says no more than that.

The step has nothing that must be done, so it is always finished. The list says "You can skip this".

| Check | What a failed check says |
|---|---|
| The address is a web address | "This is not a web address. It starts with http:// or https://." |
| Something answers there | "homeserver does not answer at this address." |

### 9.8 Step 6: the last check

![Step 6](2026-12-27-tray-app/setup-6-last-check.svg)

This runs the whole self-test, with the start at sign-in as a further line. Pressing "Finish" sets `setup_done`, and a disc that waits then starts. The six lines are those of the steps, and a problem has a button that leads to its step. "Finish" opens the status page with "Put a disc in". It also says where the icon is, since Windows 11 hides new icons behind the small arrow beside the clock.

"Finish" cannot be pressed past a problem that would stop the first disc. It then says which one and leads there.

### 9.9 Keys, passwords and Windows' refusal

The app lets the engine try a value first (`check_value`) and then sends it with `secret_set`. On some PCs Windows refuses to store it for an elevated program (error 1312, seen on the mini PC since its December update). Then the app does by itself what `lazymkvctl share-login` does by hand today:

1. It opens a pipe with a random name that only this user may open.
2. It starts `lazymkvctl store-secret` with ordinary rights (`UserStarter`) and gives it the pipe's name.
3. It checks that the program on the other end is the one it started, then sends the value once.
4. The helper stores it, answers, and ends. The app tells the engine the name of what was stored (`secret_stored`), so that the engine reads it and lists it.

The value is never on a command line, in a file or in a log. If this fails too, the app says so and shows the one command to type.

## 10. The tray icon and the messages

![The icon, its menu and two messages](2026-12-27-tray-app/tray.svg)

- **Four icons:** ready, working, needs you, cannot work. They differ in shape, not only in color.
- **Tooltip:** the title and the percentage, or what lazymkv waits for.
- **Menu:** the disc and its time as plain lines, "Open lazymkv", "Close this icon (discs still work)". It is Windows' own menu, so it follows the user's theme and works with the keyboard.
- **A click** opens the window. If Explorer restarts, the icon is added again.

**Messages.** The engine sends each notification to the app as well, with the words PU-3 makes. The app shows it if Windows messages are on. A click on one opens the review page if its disc asks something at that moment, whatever the message said (RP-E60 in [that page's notes](../../phase5/app-review.md)). If it asks nothing, the status page opens at that job. A message that came while the app was not running is not shown later; the status page has it.

A message appears for: the disc can come out, the movie is in the library, a question, a problem, a disc that was copied before, and a disc that must be taken out by hand. Two of them for the same job within 5 seconds become one. For that every message waits five seconds before it is shown (Ruling SP-R26).

## 11. What the engine has to learn

All of these are additions. `v` stays 1. `lazymkvctl` shows them too, so each can be tried without the app.

**What the engine sends**

| Message | What it is for |
|---|---|
| push `overview`: the snapshot without its jobs, sent when any of it changed, at most once a second | today a connected client never learns that settings, secrets, problems or drives changed |
| in both, `engine`: `version`, `started_unix` | an older or newer engine (7.3) |
| in both, `drives`: for each drive its letter, its name, and `empty`, `reading` or `disc` with the disc's label | "Put a disc in", and a disc no job exists for yet |
| in both, `keep_open` and `discs_waiting`; in the job, `expected_disc_out_unix` and `expected_in_library_unix` | from the keep design, used as they are |
| `JobSummary.sentence` and `filed_unix` | the text of the job's own message while it waits, is held or failed, in PU-3's words, so more than one sentence as built; "added at 4:12 PM" |
| `Progress.overall` | the part of the whole disc that is copied, by bytes over all planned titles; today only the share of one title is sent |
| `SelfTest.finished_unix`; `SelfTestCheck.code`, `host`, `minimum` and `free_bytes` | "Last check, 6:00 PM"; the computer and the version that a sentence names (EP-R15); a stable word for each result (such as `not_checked`, `makemkv_open`, `key_expired` (as built `licence_refused`: part 19), `no_write`, `asks_login`, `session_login`, `other_login`, `below_minimum`), so that `core::check_text` can say it plainly; `detail` stays as it is |
| a self-test line for the drive and one for the start at sign-in | steps 1 and 6 |
| push `notice` | the same object the webhooks get |
| push `stopping` with `restart`, `update` or `stop` | 7.3; `shutdown` takes the word as an optional field |

**What the engine accepts**

| Request | What it is for |
|---|---|
| `hello` with the client's kind and version | the engine knows which client is the app (7.1) |
| `ui_quit`, from the app only | 7.2 |
| `check_value` with `name` and `value` | tries a folder, a key, an address, or a share's name and password before it is saved. It saves no setting and no secret, and the value goes into no log. For a folder it writes, renames and deletes one small file, as the self-test does; it makes no folder |
| `make_folder` with a path | makes one folder, and only if the folder above it exists |
| `run_selftest` with an optional list of `names` | one step's "Check again" |
| `test_message` | PU-3's; its answer needs the result for each channel |
| `secret_stored` with a name | 9.9 |

**What it keeps**

| Setting | Default | Meaning |
|---|---|---|
| `setup_done` | off for a new installation; a settings file from before this key, with `staging_root` set, counts as on | no new job starts while it is off. `lazymkvctl` can set it, for a PC without the app |
| `messages`: `windows`, `home_assistant`, `webhook` | on | a channel that is off sends nothing and keeps its address |

And one small file in the data folder with the reason of the last start that was refused (7.3).

**Needed from others first.**

| What | From |
|---|---|
| `keep_tuning_evidence` off by default. Until then `settings_set` refuses every change of a new user, because the default settings have a problem of their own | the keep design's questions (its pull request 3) |
| the questions, `keep_open`, `discs_waiting` | the same |
| the two times | the keep design's pull request 5 |
| plain words for every message, `test_message` | PU-3, phase 4b |
| the problem report | PU-11, for Help |
| `docs/privacy.md` | PU-9, for Help |
| a check that TheDiscDB answers | PU-6; the last check gets a line for it then |

**What the app must not do.** It never writes `settings.json`, never talks to TMDb or a share itself, never reads a disc, and never uses `shutdown` with `force`.

## 12. Help

One page: "Something is wrong" (makes the problem report of PU-11 for a chosen job and shows where the file is; nothing is sent), "What leaves this PC" (`docs/privacy.md`), the licences and the export of the models (D22), the version, and a line when a newer version exists (PU-10).

Links are fixed addresses in the program. They open in the user's browser with ordinary rights. `UserStarter` does not fit: it ends what it started when its handle is dropped, so a browser opened that way would close with the app. `platform` gets a second kind of start for this.

## 13. Testing and building

### 13.1 Without a window

| Layer | Where it runs | What it proves |
|---|---|---|
| `app-model` unit tests | CI on three systems, and the Mac (small build) | each state of 7.3 and 8.1 from scripted messages; each step's end; contrast of every color pair; every code of `core` has a sentence |
| `app-model` against the engine's fake pipe | CI on three systems | connecting, losing and finding the engine again; messages in any order; an unknown message |
| `ui` with GPUI's test window (`#[gpui_kit::test]`) | CI on Windows | every page in every state at 1280, 640 and 320 px and at double scale: nothing overlaps, nothing is cut off, no sideways scrolling; the whole set-up by keyboard alone; each control has a role and a name |

GPUI's test window compares no pixels on Windows and counts every letter as equally wide, so real letters are looked at in the running program. It also does not cover typing with an input method, the clipboard or announcements. Those are checked by hand.

A build feature `demo`, never in a release, feeds the app with made-up states. It serves for looking at screens without a disc.

### 13.2 In CI

The trial's build on the mini PC took 13 minutes for a debug build and 19 for a release build, and left 0.31 GB of memory free. So the app is not built there, and not on the Mac either.

- A new job on `windows-latest` builds `ui`, runs its tests and keeps the program as an artifact. It runs only when `crates/ui`, `app-model`, `core` or `platform` changed, with a cache of its own.
- `release.yml` builds `lazymkv.exe` beside the other six programs of `bin\`, since the third pull request, when the app had something to show. The folder of a release has 34 files (`Get-ReleaseFiles` in `packaging/release/tree.ps1`): these seven, two tools, four files of the menu runtime, and 21 licences and notices, four of them the app's. The zip and the Setup file both carry this folder, and they are two of the eleven files that a release has.
- The job that collects the licences of all crates reads today's lock file only. It gets a second run for `ui`. If one of GPUI's crates has a licence that is not on the accepted list in `about.toml`, the owner decides.
- What the job needs (the MSVC tools and the Windows SDK with `fxc.exe`) is on GitHub's Windows image. The first run took 14 minutes, without a cache; later runs with one take about 5 (measured on 2026-12-28).
- While a task is built, a person or an agent compiles `app-model` only, in one target folder for the whole piece of work.

### 13.3 By hand, once for each release

With Windows' Narrator: the set-up from start to end, and a status that changes. By keyboard alone: the same. A contrast theme. Text at 200%. The three screens a user sees first, looked at by the owner.

### 13.4 On the mini PC, asked for by name

First pull request: does a message appear from an elevated app; does the task start without a question; does a browser opened from the app stay open when the app ends; does the icon come back after Explorer restarts; does the app follow Windows' text size; memory and processor time. All answers were yes and all measurements within the limits, on 2026-12-28; the table is in `docs/phase5/app-shell.md`.

Limits, from the October trial with room to spare: at most 120 MB of memory; with the window closed at most 0.5% of the processor; with the window open during a copy at most 5%.

### 13.5 The real test

A person who has never seen lazymkv sets it up on a PC that never had it, and copies one disc. Nobody helps. Where they stop or ask, the words are changed. This comes before release 0.1 (TO-1). The disc is chosen so that lazymkv has to ask at least one question about it (RV-4 of the review page's design).

## 14. What the review page and 5b will need, and how it is kept open

- The pages are one list in `app-model`. History and Settings are added to it, and the bar at the top has room for five. The review page is about one disc, so it is not in the bar: "Status" stays lit while it is shown (RC-3 of its design).
- Each step of the set-up is a panel that loads, checks and saves by itself. The settings pages use the same panels.
- "Answer" goes through one function. It opens the review page over the same review document, and today's sheet for a show until the page has its part for shows.
- Messages open the app at a job, not at a page. The same function decides where that leads (part 10).
- The buttons, fields, cards and the sign are parts of `ui` with no knowledge of a page.

## 15. The pull requests

Each has its own plan. None starts before the owner has approved this design and then its plan.

1. **The shell.** `ui` with one empty page in the new look, the tray, both tasks, the CI job, the trials of 13.4. It holds every risk of this design, so it comes first. Needs the owner's yes for the new crates, their licences and three fonts.
2. **The engine's part.** Part 11 without the app, visible in `lazymkvctl`. Can run beside 1. `setup_done` goes to the keep design's session, since both hold a disc back at the same place.
3. **The model and the status page.** After 1 and 2, and after PU-3's words.
4. **The set-up.** After 3 and after the keep design's questions (its pull request 3).
5. **The review page.** Its design is `2026-12-29-app-review-page-design.md`, approved on 2026-12-29. It has three pull requests, each with its own plan. It comes before the test of 13.5, so that no unsure disc opens a console window there. What it needs from `core` and the engine can be a pull request of its own beside 3 or 4. Added on 2026-12-29 (the spec's D26).
6. **Help, and the checks of 13.3.** Then the test of 13.5, once the installer exists.

## 16. The owner's six points

The owner answered all six on 2026-12-27 as recommended ("Approve as recommended"). Still to be named by the owner: the person for TO-1.

- **TO-1. The test with a stranger (13.5).** Is it a condition for release 0.1, and do you know somebody? *Recommended: yes. It is the only proof that the set-up can be understood.*
- **TO-2. The TV folder.** Must every user name one? *Recommended: yes, with a button that makes one next to the movies. It costs an empty folder. Without it a disc with episodes is copied and then cannot be put away, and today the only way out is to copy it again.*
- **TO-3. A calmer look.** Some people read light text on black badly, or find the neon tiring. Windows' contrast themes already help some of them in 5a. A switch for a lighter look of our own could come in 5b. *Recommended: 5b, after the volunteers have spoken.*
- **TO-4. "Movie" or "film"?** The app says "movie", the texts on what to keep say "film". One word should do for everything a user reads. *Recommended: "movie", since the first readers are in the United States. The other session then changes its texts.*
- **TO-5. No disc before "Finish".** lazymkv takes no disc until the last check was passed once. *Recommended: yes. A disc that starts halfway through the set-up keeps the settings it began with.*
- **TO-6. The words.** You read all texts of the set-up and the status before pull requests 3 and 4 are merged, as with PU-3. *Recommended: yes, as one list on one page.*

## 17. The designer's calls, for the owner to check

- **TC-1.** Two crates, with `ui` in a workspace of its own (part 4).
- **TC-2.** Windows messages come from the tray icon, without buttons (part 4).
- **TC-3.** `schtasks.exe` with an XML file for the start at sign-in (part 4). *Built otherwise:* the tasks are made through Task Scheduler's own programming interface, and `schtasks.exe` does the rest.
- **TC-4.** Two tasks, so that a start from the Start menu asks nothing (7.1).
- **TC-5.** At sign-in only the icon appears; the window opens by itself only while the set-up is unfinished.
- **TC-6.** "Close this icon (discs still work)" in place of the spec's "Quit".
- **TC-7.** The engine starts a crashed app again at most 3 times in 10 minutes, and the app a crashed engine likewise. *Built otherwise:* a watcher beside the engine starts it again, and the app does not (7.3).
- **TC-8.** After an update the app and the engine must have the same version; there is no mixed operation.
- **TC-9.** The order in which one state wins on the sign (8.1).
- **TC-10.** Four plain steps for all of the engine's work on a disc.
- **TC-11.** Times rounded to 5 minutes, and "no estimate yet" when the engine has none.
- **TC-12.** "Set aside" as the word for discard. *Changed by the owner on 2026-12-29:* "Delete this copy", since the copy is deleted (RV-2 of the review page's design).
- **TC-13.** Each step is judged by its checks; only "Finish was pressed once" is recorded. After that a failed check is a line, not a return to the set-up.
- **TC-14.** A value is tried before it is saved, with `check_value`.
- **TC-15.** Java is shown and never stops the set-up.
- **TC-16.** Little free space is a warning, not a stop.
- **TC-17.** Windows messages are on for a new user; the other two channels are off.
- **TC-18.** "Finish" cannot be pressed past a problem that would stop the first disc.
- **TC-19.** The app moves a secret to a helper with ordinary rights when Windows refuses the elevated one (9.9).
- **TC-20.** Switching a message channel off keeps its address.
- **TC-21.** Missed messages are not shown later.
- **TC-22.** The app's own zoom from 100% to 200%, beside Windows' text size.
- **TC-23.** The limits of 13.4.
- **TC-24.** Color, font and picture as in part 5; the name and the carpet are pictures.
- **TC-25.** The app says `hello`, and only it may send `ui_quit`.
- **TC-26.** `overview` is sent whenever something outside the jobs changed.
- **TC-27.** The engine checks the three folders after each start.
- **TC-28.** For a folder on another computer the step offers to store a login even if it opens already.
- **TC-29.** "Stop this copy" and "Copy it again" are on the status page in 5a.
- **TC-30.** The app opens MakeMKV's window itself, elevated as the app is.
- **TC-31.** The task file lies in the protected data folder, and the app cleans its environment as the engine does. *Built otherwise:* there is no task file any more.
- **TC-32.** An account that is not an administrator is told so before the first step.

## 18. What this changes in other documents

| Document | Change |
|---|---|
| The spec, 4.1 | the two tasks, the start from the Start menu, the limit on restarts |
| The spec, 4.2 | the rows `app-model` and `ui` |
| The spec, 4.3 | `Tray`; `Autostart` for Windows; the drives without a disc |
| The spec, 4.5 | part 11; `ui_quit` is accepted |
| The spec, 4.6 | the pins: `gpui-kit =1.1.0`, `gpui =0.3.0`; `gpui-pre` and `gpui-tray` go |
| The spec, 12 and 14 | Windows messages as a channel; `messages`; `setup_done` |
| The spec, 13 | the menu's words; a pointer to this document |
| The phase 2 design, 14.1 | how the tasks are made (part 4, C); `ui_quit` and the elevated app are done in 5a |

They change with the pull request that builds each point, not before.

## 19. What is verified, and what is not yet

**Verified by the first pull request**, in CI and in the trial's two sittings on 2026-12-28:

- A message from the tray icon appears when the app is elevated (13.4).
- A program with ordinary rights may start a task with highest rights without a question (13.4).
- GitHub's Windows image has all that GPUI's release build needs. The job's times are in 13.2.
- The app hears of a new text size in Windows and follows it without a restart (13.4).
- GPUI lets its graphics go when the window closes, and a new window gets them again.

**Verified by the second pull request's first half**, in CI with stand-ins for the engine and the app ([notes](../../phase5/app-engine.md)):

- The app that the engine's code starts runs at normal priority with a clean environment, takes over no handle, and outlives the program that started it.
- A task can start its program again while the app of its last run still runs.

**Corrected.** Part 7.1 says that the engine watches the app's process. It watches none. `hello` is believed, and the end of the connection is the end of the app: only this user's programs with raised rights reach the pipe (EP-R9). An app that hangs is not noticed.

**Verified by the second pull request's second half**, in CI ([the same notes](../../phase5/app-engine.md)):

- With real tasks in Windows' Task Scheduler: a task of lazymkv reads as ready, one that is switched off as off, the older one counts for the engine, and one that is not there reads as missing.
- With stand-ins for the shares, for MakeMKV and for TMDb: each word of a check and its sentence; a value that is tried is stored nowhere; a folder that stays closed after a start gives one message; a disc and a stop do not wait for a folder.

**Corrected.** Part 11 names the word `key_expired`. As built, MakeMKV's six messages about its key (`5053` since 2026-12-31) share `licence_refused`, and pull request 4 splits it once they are looked up (EP-R14). Part 9.4 says that the engine sends a message if a folder no longer opens after a start. It sends it only if the folder is still closed two minutes later, and also if the folder opens but takes no file.

**Not verified yet:**

- How a real share answers that asks for a login, refuses one, or is in use under another name, and whether Windows checks a password at all while a connection to that computer under the same name is open. If not, a wrong password reads as accepted.
- What the checks say with a drive that MakeMKV does not list, with MakeMKV's window open, and with a Task Scheduler that does not answer.
- Whether the app takes over the low memory and disk priority of the engine's task, and what ending that task by hand does to the app.
- That a screen reader reads the app well (13.3). In the second sitting Narrator read Status, Help and the window's three buttons as it should. The rest of the page has not been heard, and CI only reads the roles and names that it gets.
- The way to MakeMKV's key ("Help", then "Register") in version 2.1.0, what each of its five messages about the key (six since 2026-12-31, with `5053`) means and which one a fresh install prints, and the form and the names on TMDb's pages. All are looked up before pull request 4 writes the words.
- That MakeMKV's window can be started from the elevated app and read its key from the same place.
- That Windows' folder dialog shows network computers to an elevated program.

What is known about GPUI Kit was read on 2026-12-27 on crates.io, in its release notes and in the source of `gpui` 0.3.0. Nothing was built for this design before the first pull request.
