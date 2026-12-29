# The Desktop App, Pull Request 3: The Model and the Status Page — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** written on 2026-12-29 against main `f14484e7`, reviewed once, waits for the owner's approval.

**Goal:** The app shows what lazymkv is doing, when the disc can come out and whether it needs the user; the icon and Windows' messages say the same; and `lazymkv.exe` is in the release.

**Architecture:** Everything the app decides is in `crates/app-model`, without a window and without a Windows call: a machine for the connection (`link`), a copy of what the engine told (`picture`), and one function that makes the whole page out of both (`status`). `crates/ui` only draws that page and carries out commands. Threads of their own read and write the pipe, so the window never waits. The engine gets one small addition: its messages in parts, without the typed commands.

**Tech Stack:** Rust 1.100.1, GPUI Kit `=1.1.0`, the crates of today's two lock files. No new crate; `app-model` names `serde_json` as well. One more feature of `windows-sys` 0.101.0: `Win32_Globalization`, for the clock.

**Spec:** `docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), parts 5, 6, 7.2, 7.3, 8, 10, 13 and 14, with the pictures `status-*.svg` and `tray.svg`. What the first two pull requests left: `docs/phase5/app-shell.md`, "What the next pull requests take", and `docs/phase5/app-engine.md`, "What pull request 3 takes".

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 7. The sitting on the mini PC (Task 15) is asked again by name when it is time.

1. **Two pull requests in place of one.** 3a is the page (Tasks 1 to 9). 3b is the icon, the messages and the release (Tasks 10 to 15).
   - **Recommended: yes.** 3a touches the app's own crates, `platform`, the two lock files and one list in `.github/scripts/scope.sh`, so it meets none of the open pull requests. 3b changes the engine's words and the release, which two open ones change too: krcm0209/lazymkv#132 (`words.rs`) and krcm0209/lazymkv#116 (`tree.ps1`, `assemble.ps1`, `release.yml`). They can be merged first.
   - *The other answer:* one pull request, about twice as long to review, with those conflicts from the first day.
2. **What "Answer" opens until the review page exists.** The design says: today's text sheet, in a black window of its own.
   - **Recommended: yes.** It is one small function, and the review page takes its place before release 0.1.
   - *The other answer:* no button, only the command to type.
3. **The two times ("Disc out", "In your library") before the engine can tell them.** They are planned (the keep choices, plan 5) and not built.
   - **Recommended: both lines are there and say "no estimate yet", as the design has it.** They fill by themselves once an engine sends the times. That plan should then be built before release 0.1, or every disc says "no estimate yet".
   - *The other answer:* the two lines stay away until then.
4. **"Movie" in the older messages.** Nine sentences that go to the phone and to the app still say "film".
   - **Recommended: change these nine in 3b, and leave the text sheet's about forty places to the review page,** which takes over its texts.
   - *The other answer:* all of them in 3b.
5. **One line in each of the two lock files.** The page's crate reads JSON, so it names `serde_json`, which both lock files hold already. No new crate, no version changes.
   - **Recommended: yes.**
   - *The other answer:* the reading goes into `core`, and 3a then changes `core` too.
6. **An account that is not an administrator** gets its sentence in one of Windows' own boxes, as today. The design and the first pull request's notes promise a page for it here.
   - **Recommended: keep the box.** Such an app has no icon and nothing to connect to. A page would need a second kind of window for one sentence.
   - *The other answer:* the page, one more state in Task 8.
7. **GitHub.** One draft pull request for each half, and pushes to its branch as the tasks need CI. Merging stays your word each time.

You read all new sentences before each half is merged (TO-6). They are in this plan already, in the part "The words".

## Global Constraints

- The app shows what the engine says and never decides about a disc. It never writes `settings.json`, never talks to TMDb or a share, never reads a disc, and never sends `shutdown` with `force` (the design, part 11).
- The window's thread never waits: not for the pipe, Task Scheduler, a message box or a program. Each of those has a thread of its own and answers through the channel of `crates/ui/src/app.rs`.
- `v` stays 1. A field may be added; none is renamed, moved or taken away.
- The word is "movie". Every sentence of the app is in `crates/app-model/src/words.rs`, letter for letter as in "The words" below. What lazymkv says about a job comes from the engine, about a check from `core::check_text`.
- No title, no path and no name of a user goes into the app's log or the probe file. Tests, pictures and samples use the made-up titles of the design's pictures.
- For every control (WCAG 2.2 AA; the design, 5.2): a role and a name, a look under the mouse and one while pressed, a face of at least 44 px, the cream ring (3 px wide, 3 px away), nothing by color alone, nothing cut off from 1280 down to 320 px and at 200% text, and in a contrast theme only Windows' own colors.
- Every Win32 call sits in `platform::win`, each `unsafe` with a `// SAFETY:` line. Lines at most 120 columns, doc comments as each crate has them.
- Tests first: each is seen to fail for the stated cause before the code is written. Mac commands start with `CARGO`, always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible. A task builds only the crates it changes, never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. `ui` is built only in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- A push cancels the CI run before it, so `ci.yml` finishes on Windows before the next push. A macOS job that GitHub cancels for want of a runner is not run again.
- Commits: signed, the owner's identity, no agent lines, none in the pull requests' texts. `CHANGELOG.md` is not touched.
- Subagents get a model by name: Sonnet for Tasks 1, 4, 9 and 13, Opus for the others and for every review.

## Review Focus

1. **The user presses "Start lazymkv" while the old engine's process is still ending.** Task Scheduler ignores a start while the task's program runs (`IgnoreNew`). The app asks again until the engine is there, and does not say "did not start" after one lost request. (Task 2)
2. **A button goes away while the keyboard is on it**: "Stop this copy" after the stop, "Answer" once the question is answered. The next Tab goes on from the same card, not from the top of the window. (Task 8)
3. **The engine changes the job between the look and the press.** The engine refuses, the user reads a plain sentence with its reason, and the button works again. A second press before the answer sends nothing. (Task 6)
4. **A long or foreign title, or a disc without a name.** Nothing is cut off, nothing is empty, and the sign still says what happens. (Tasks 5, 7)
5. **Two messages wait in Windows' queue and the user clicks the older one.** The page opens at that one's job, not at the newest. (Task 12)

## This plan's rulings (SP-R1 to SP-R33)

Rulings made while building are SP-E1 onwards, in the ledger and the notes.

**The connection**

- **SP-R1. A machine without threads, and threads without decisions.** `Linker` takes events and the time and gives commands. `Pipe` holds the threads. So every row of 7.3 is a test without a wait. *Cost if wrong:* two files in place of one.
- **SP-R2. While nothing answers, the app keeps looking:** every second for the first 30 seconds after a start or a loss, then every 5 seconds, also while the pipe refuses it, since a busy pipe refuses too. So a window opened right after sign-in, before the engine's 30 seconds are over, fills by itself. A pipe that opens and sends no snapshot this app can read within 10 seconds counts as refused. *Cost:* one failed call every 5 seconds.
- **SP-R3. A start is asked for again every 5 seconds for 30 seconds** (Review Focus 1). After that the page says "lazymkv did not start".
- **SP-R32. The app starts an engine only when somebody presses the button.** The owner took a watcher process for the engine on 2026-12-29 (the installer design, 6.2, IO-3), so the design's own three starts in 10 minutes (7.3, TC-7) are not built. After a loss without `stopping` the app tries to connect for 30 seconds, then says "lazymkv is not running", with the reason if there is one. *Cost:* until the watcher is there, an engine that died stays down until somebody presses the button or signs in again.
- **SP-R4. `Autostart::run` takes the earlier task `lazymkv-engine` when the new one is not there,** as `state` does already. On the owner's PC only that one exists. Otherwise "Start lazymkv" would offer to make new tasks there. *Cost:* none; the installer removes the earlier task.
- **SP-R5. After `stopping`:** `stop` shows "not running" and starts nothing. `restart` waits 30 seconds for the engine to come back. `update` shows its sentence for 3 seconds and then ends the app without `ui_quit`, so that the new engine starts the new app. An ended app also frees its file for the installer.
- **SP-R6. "Restart lazymkv" restarts the older side.** The engine is older: `shutdown` with `restart`, then its task. The app is older: it lets its names go, runs its own task, and ends only once Task Scheduler took that. If the task is missing or fails, the app takes its names back and says to restart the PC; on the owner's PC the app's task does not exist yet. If the row comes back, the next press takes the other side. A refusal, since a disc is in work, is asked again every 60 seconds. If the engine takes no request of this version, the page says to restart the PC. *Cost if wrong:* one press more.
- **SP-R7. An engine that does not name its version counts as another version** (TC-8). All of those are older than pull request 2.
- **SP-R8. The reason of a start that failed** is `start-refused.json` only when its `time` is not older than the app's own request to start (EP-E13), and after a loss not older than that loss. Otherwise the page gives no reason. An engine with `--data` writes elsewhere; then there is none either.
- **SP-R9. An account that is not an administrator is told in Windows' own box, as today.** SH-R6 promised a page for it. But such an app has no icon, no name to hold and nothing to connect to, so a page would need a second kind of window for one sentence. *Cost if wrong:* one more state and a start without raised rights.

**The page**

- **SP-R10. One value holds the whole page** (`Status`, `PartialEq`). The window is drawn again only when it differs from the last one (8.3), and tests, trial program and pictures all use the same made-up ones (`samples`).
- **SP-R11. What wins on the sign,** where the design's order leaves a gap: not connected; the set-up; a disc in work; a disc that needs taking out by hand, was copied before, could not be copied or is not taken; work that goes on without its disc; waiting; a disc with which nothing happens; no disc. The fourth group keeps the sign while the drive holds the disc, and 10 minutes after the app saw it leave. Then it is only in the card, or "Put a disc in" would never come back. *Cost if wrong:* one number.
- **SP-R12. "Take the disc out" shows for a job whose copying the app saw end,** until that job leaves the work without its disc, with "You can put the next one in" below. No program can know that the user has taken the disc out of an open drive. A job that comes back to that work later (its question is answered, a name is found) has no disc to take out: it is only in the card, and the sign says "Put a disc in". *Cost:* an app that starts in the middle of that work does not say "Take the disc out".
- **SP-R13. "Copied before" is held by the app.** The engine has no state for it, only a `notice`. An app that was not running does not know of it.
- **SP-R14. A step comes from the job's state, and from the running action when `progress` names one.** Both matches are written out in full. The action's name is a word on the pipe, so a table of all 25 leads from the word to the action, and a test holds it against the names that `core` writes.
- **SP-R15. The percentage is `overall` as the engine sends it.** It can fall when a title is copied again; the page does not hide that. While `overall` is missing the last one of the same job and step stays. 40 bulbs, 20 below 980 px, 10 below 640. Nothing is animated.
- **SP-R16. The two times are read beside the types of `core`,** by the names the keep choices' plan 5 gives them (`expected_disc_out_unix`, `expected_in_library_unix`). So 3a does not change `core` and that plan does not wait for the app. When it is built it takes this reading out.
- **SP-R17. Minutes in a sentence are rounded to 5 like the clock times,** below 5 "in a few minutes". The picture says "about 22 minutes", but part 8.2 is the rule.
- **SP-R18. Free space is the smallest one** of the folders for work in progress, movies and TV shows, from the last check. Any of the three stops a disc when it is full.
- **SP-R19. The last check has the picture's four lines.** Every row of `core::CHECK_ROWS` belongs to one of them or to a fifth, "Parts of lazymkv", which shows only when it has a problem. A test holds the whole list.
- **SP-R20. Until the set-up exists (pull request 4)** the bar has no "Set-up", a failed check gets "Check again", and a disc that waits for the answers on what to keep gets "Answer", which opens `lazymkvctl keep ask` as SP-R22 opens the sheet. "Finish the set-up first" stands without a button. *Cost:* three places that pull request 4 changes.
- **SP-R21. Questions before "Stop this copy" and "Delete this copy" are Windows' own boxes,** as for the icon. They work with every screen reader and contrast theme already. *Cost if wrong:* a dialog in our look, later.
- **SP-R22. The sheet opens as `cmd.exe /d /c "title lazymkv & .\lazymkvctl.exe review <job> & pause"`** in the program's folder with a new console. Without `pause` the last line would vanish with the window. The folder's name is never on the command line, and a job's ID passes `job_id_shaped` first, so nothing in it needs quoting.
- **SP-R23. The app's zoom is remembered,** in one small file beside `app-closed-once`. Whoever needs 150% needs it every day. *Cost:* one file.
- **SP-R24. A new state is said once by an unseen line** with title and state, never the percentage. The sign alone would not do: two discs in a row both say "Reading the disc".
- **SP-R29. A disc is in work only while it is in its drive.** A pulled disc, or an engine that starts without it, leaves the job in the state "copying" for good. So a job in the disc phase counts as in work only while its drive shows a disc and no other job, notice or waiting disc of that drive is newer. Otherwise it waits for its disc: an entry without a button, since the engine refuses all of them then.
- **SP-R30. A button stands only where the engine takes it.** "Try again": every waiting job; a failed one unless its drive can't read such discs (`drive_incapable`), and for a step that needs the disc only while the disc is in. "Delete this copy": failed jobs, as the design has it. "Stop this copy": Ripping and Copying with the disc in. `Asks` still says a refusal in words (Review Focus 3).
- **SP-R33. "Delete this copy" is the word for discard,** button and question alike, as the owner approved for the review page on 2026-12-29 (its design, RV-2 and 8.1). It replaces "Set aside" of the design's 8.1.
- **SP-R31. Java never counts as a problem.** The design says it stops nothing. A PC without it would else say "Needs you" for ever.

**The icon, the messages, the release**

- **SP-R25. The engine sends its messages in parts as well** (`Plain`: who it is about, what is said, the details), beside today's whole text. Beside a button, "Answer with: lazymkvctl review …" would be wrong, and cutting a command out of a sentence in the app would break with the next change of a word. The webhooks get the parts too; their text stays as it is. *Cost if wrong:* one optional key.
- **SP-R26. A message waits 5 seconds before it is shown.** If another one for the same job comes, both become one. That is the design's rule; the price is that every message comes 5 seconds later. No message is shown for `resumed`.
- **SP-R27. Needs you wins over working on the icon,** and cannot work over both. The tooltip then has two lines: the disc in work, and what waits.
- **SP-R28. Which message was clicked** is told by `NIN_BALLOONSHOW`: the tags of the messages Windows took wait in a queue, and the one that comes on the screen is the current one. If Windows does not send it, the last one counts, as today. Task 15 looks at that on the owner's PC.

## The words

New sentences, all mine unless the design or its pictures have them (marked D). `{…}` is filled in. The sign is drawn in capitals.

**The sign: small line / title / line below**

| State | Text |
|---|---|
| no disc | Next show / Put a disc in / lazymkv does the rest (D) |
| reading | Now showing / {the disc's name, else "Your disc"} / Reading the disc (D) |
| copying | Now showing / {title} / Copying from the disc (D) |
| disc out, work goes on | All copied / Take the disc out (D) / You can put the next one in |
| the drive did not open | All copied / Take the disc out / The drive did not let it go; for a failed job: No show / {title} / Take it out by hand |
| waiting | Intermission / {title} / Waiting for {space: "free space"; share: "the network folder"; key: "MakeMKV"; internet: "the internet"; database: "its name"; program: "a missing program"; answers: "your answers"; a setting: "a setting"} |
| waits for its disc | Intermission / {title} / Put the disc in again |
| copied before | Seen before / {title} / You already have this one. The disc comes out. (D) |
| could not be copied | No show / {title} / Could not be copied (D) |
| stopped by the user | Stopped / {title} / You stopped this copy |
| a disc that lazymkv could not read or does not know | No show / {the disc's name, else "This disc"} / lazymkv does not copy this disc |
| a disc with which nothing happens | Intermission / {the disc's name, else "Your disc"} / Nothing happens with this disc right now |
| set-up not finished | Before the first show / Finish the set-up first (D) / No disc starts before that |
| not running | Closed / lazymkv is not running / A disc you put in now is not copied (D) |
| did not start | Closed / lazymkv did not start (D) / A disc you put in now is not copied |
| starting | One moment / lazymkv is starting / This takes up to half a minute |
| looking for the engine | One moment / lazymkv / Checking what your discs are doing |
| cannot be reached | Closed / lazymkv can't be reached (D) / Another Windows user may be running it |
| updating | One moment / lazymkv is being updated / This takes about a minute (D) |
| other version | One moment / lazymkv was updated / Start it again to finish (D) |

`{title}` is the title the engine is sure of. While the reasons hold `identity_unknown` or `identity_ambiguous`, or without a title, it is the name of the disc in the job's drive, else "Your disc". From 3b on `Plain::about` takes the place of that fallback.

**Which state has which row**

| State | Row | Digits, large |
|---|---|---|
| a drive `reading`; Detected, Fingerprinted, Scanned with the disc in | reading | {12 min} |
| Planned, Ripping, Copying, RipVerified with the disc in | copying | {62%}; before the first share "0%" |
| any of these seven without the disc (SP-R29) | waits for its disc | Waits |
| Ejected, Extracting, Inspecting, Decided, Remuxing, Verified | disc out, work goes on (SP-R12), else none | Out |
| the six Awaiting states | waiting | Waits |
| NeedsReview, Filed, Discarded | none, only in the cards | |
| Failed with the message `CANCELLED` | stopped by the user | Stopped |
| Failed, any other | could not be copied (SP-R11) | Stopped |
| `already_ripped`; `eject_failed`; `failed` without a job | copied before; the drive did not open; lazymkv does not copy this disc | Done; Out; Stopped |
| a disc in `discs_waiting` | waiting, for "your answers" while `keep_open` has a key, else "a setting" | Waits |
| a drive with a disc that none of the above tells of, such as one behind another in the queue | nothing happens | Waits |
| no disc; set-up open; not running, did not start, cannot be reached; starting, looking, updating, other version | their rows | Ready; Set-up; Off; Soon |

**Beside and below the sign**

| Place | Text |
|---|---|
| digits, large | {62%}, Ready (D), Off (D), {12 min} while reading, Out, Waits, Done, Stopped, Set-up, Soon |
| digits, rows | Disc out, In your library, Drive: Empty / Disc, Free space, Stopped (D); Started, Since |
| no time known | no estimate yet (D) |
| under the bulbs, before the first share | The copy has just started. |
| under the bulbs | {62}% copied. You can take the disc out in about {20} minutes. (D) · … in a few minutes. · {62}% copied. There is no estimate yet for the disc. |
| trouble | The drive has trouble with this disc. lazymkv keeps trying. (D) |
| the bar | Running, Not running (D), Starting, Not connected |

**The cards**

| Place | Text |
|---|---|
| This disc | Read the disc, Copy the movie, Check the copy, Put it in your library (D); for a show: Copy the episodes, Put them in your library |
| its right side | Done, Now, Next, About {9:05 PM} (D), Later |
| other work | Also in work: {title} |
| the last check | Last check, {6:00 PM}; MakeMKV, Folders, Movie names, Messages; OK (D); Problem, Not checked yet, Not needed; Parts of lazymkv; No check yet |
| Waiting for you, empty | Nothing. If lazymkv is not sure about a disc, it asks you here. (D) |
| Waiting for you, below | Other discs go on while this one waits. (D) |
| waits for its disc | Put the disc in again. lazymkv goes on with it. |
| failed while copying, the disc is out | … Put the disc in again. |
| "Copy it again" was chosen | Put the disc in again. lazymkv then copies it once more. |
| a disc or a setting waits | the engine's reason, its first letter large; for a setting the title "A setting" |
| Done today | {Movie}, added at {4:12 PM} (D) · {Season 1, episodes 1 to 3}, added at {6:31 PM} · … added on {12/24/2026} |
| Done today, empty | Nothing yet. What lazymkv puts in your library shows here. |
| set-up | The set-up comes with the next version of this app. |
| Start it again | Your library is safe. Nothing in it was changed. (D) |
| … the task is gone | Windows no longer starts it by itself. (D) |
| … with a reason | It gave this reason: {reason} |
| The disc in the drive | {title} was being copied. Leave the disc in. lazymkv goes on with it after it starts. (D) |
| If it stops again | Restart the PC. If that does not help, choose Help at the top. It shows what went wrong. (D) |
| Try again | Perhaps another Windows user on this PC is running it. (D) |
| Finish the update | lazymkv was updated. Start it again to finish. (D) |
| … asked while a disc is in work | It restarts by itself when the disc in work is done. |
| … nothing helps | Restart the PC to finish the update. |

**Buttons:** Answer, Try again, Delete this copy, Stop this copy, Copy it again, Check again, Start lazymkv, Repair, Restart lazymkv, Restart when lazymkv is idle (D); Start again. While an answer is awaited: Stopping…, Checking…, Starting…, One moment….

**Questions and boxes**

| When | Text |
|---|---|
| Stop this copy | Stop copying {title}? You can start it again later. |
| Delete this copy | Delete the copy of {title}? This frees {48 GB}. To have the movie, you need to put the disc in again and copy it once more. · for a show: To have the episodes, … |
| … the size is not known, or nothing is there | the same without "This frees {48 GB}." |
| … older files are kept | … {2} older files that lazymkv moved aside stay for now. |
| the engine refuses | lazymkv could not do that. {its reason, below} |
| the sheet does not open | lazymkv could not open the questions. |

**The icon:** Ready for a disc · lazymkv is starting · {title}: {62%} · {title}: {the state's line} · Needs you: {title} · Cannot work: open to see why · in the menu: Disc comes out at about {8:40 PM} (D).

**The engine's sentences without their command (Task 10)**

| Case | Text beside the button |
|---|---|
| copied before | This disc was copied before, so it comes out again. |
| no key for TMDb | I need a working TMDb key. I go on by myself within an hour after it is there. |
| a program is missing | A program I need is missing or too old. I go on by myself once it is there. |
| what to keep | Before I copy it, I need to know what to keep. |
| stopped by the user | Stopped, as you asked. · with the disc phase: … To start it again, put the disc in the drive first. |
| any other failure | Something went wrong, and this disc is not filed. · with the disc phase: … Before you try again, put the disc in the drive. |
| no folder is set | No folder for {movies} is set, so I could not file it. Set one first. |
| … set by now | No folder for {movies} was set when this disc came in. One is set now, so I can file it. |
| folders that ask for a login | today's text without its last sentence, which holds the commands |
| every other one | today's text without "Answer with: …" and "Details: …", its first letter large |

## Files

| File | Holds | Half |
|---|---|---|
| `crates/platform/src/win/{clock,console}.rs` (new), `tasks.rs` | the clock as Windows shows it, a program in a console window, the earlier task | 3a |
| `crates/app-model/src/link.rs`, `pipe.rs`, `incoming.rs` (new) | the connection: decisions, threads, reading a line | 3a |
| `crates/app-model/src/picture.rs`, `steps.rs` (new) | what the engine told; the four steps | 3a |
| `crates/app-model/src/status.rs`, `times.rs`, `checks.rs` (new) | the page; the times; the last check | 3a |
| `crates/app-model/src/asks.rs` (new) | what a button does | 3a |
| `crates/app-model/src/samples.rs` (new, feature `samples`) | a made-up `Status` for every state | 3a |
| `crates/app-model/src/{words,pages,kept,lib}.rs` | the words; the zoom | both |
| `crates/ui/src/parts/{digits,bulbs,steps,entry,ticket,scrollbar}.rs` (new), `{sign,button,card,live}.rs` | the parts of the page | 3a |
| `crates/ui/src/{page,app,demo,skin}.rs`, `tests/{page,pictures}.rs` | the page, the wiring | both |
| `crates/app-model/src/{icon,messages}.rs` (new) | icon, tooltip, menu lines; Windows' messages | 3b |
| `crates/core/src/{ipc,review_cuts}.rs`, `crates/engine/src/{words,owner}.rs` | `Plain`; "movie" | 3b |
| `crates/platform/src/{tray.rs,win/tray.rs}` | which message was clicked | 3b |
| `packaging/release/{tree,assemble}.ps1`, `scripts/engine-task.ps1`, `.github/workflows/{release,app}.yml`, `.github/scripts/{app-start.ps1,scope.sh}`, `crates/ui/build.rs`, `docs/ci.md` | the program in the release | 3b |
| `docs/phase5/app-status.md`, `app-status-words.md` (new) | the notes; all sentences on one page | both |

---

# Pull request 3a: the page

### Task 1: `platform`: the clock, a console window, the earlier task

**Files:** Create `crates/platform/src/win/clock.rs`, `win/console.rs`. Modify `win/mod.rs`, `src/tasks.rs`, `Cargo.toml` (`Win32_Globalization`).

**Interfaces:** Produces:

```rust
/// The time of day of `unix` in the form Windows is set to, without seconds: "8:40 PM", "20:40".
pub fn clock_time(unix: u64) -> String;
/// The local date of `unix` in Windows' short form: "12/24/2026".
pub fn short_date(unix: u64) -> String;
/// Starts `lazymkvctl.exe` of `folder` with `words` in a console window that waits for a key at its end (SP-R22).
pub fn open_in_console(folder: &Path, words: &[&str]) -> io::Result<()>;
/// The text after `/c`, or None when a word holds anything but letters, digits and `-`.
pub(crate) fn console_line(words: &[&str]) -> Option<String>;
```

- [ ] **Step 1: Write the failing tests.** `tasks.rs`: `the_earlier_task_is_started_when_the_new_one_is_not_there` (scheduler with only `lazymkv-engine`: `start(Engine)` runs `["/Run", "/TN", "lazymkv-engine"]`, `start(App)` is `Err(RunError::Missing)`; with both, `lazymkv\engine` runs). `console.rs`:

```rust
#[test]
fn only_plain_words_reach_the_console() {
    let line = |words: &[&str]| console_line(words);
    assert_eq!(line(&["review", "0a1b-2"]).as_deref(), Some(r"title lazymkv & .\lazymkvctl.exe review 0a1b-2 & pause"));
    for bad in ["a b", "a&b", "%PATH%", "\"", "", "..\\x"] { assert_eq!(line(&["review", bad]), None, "{bad}"); }
}
```

  `clock.rs` (Windows): `the_time_has_no_seconds_and_no_odd_spaces` (two calls 30 s apart inside one minute give the same text; the text holds neither U+202F nor U+200E, which Barlow and Jersey 10 lack; it is not empty).
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-platform tasks:: console` on the Mac (`console_line` is compiled on every system); the Windows half in CI.
- [ ] **Step 3: Implement.** `GetTimeFormatEx` with `TIME_NOSECONDS` and `GetDateFormatEx` with `DATE_SHORTDATE`, user's locale; U+202F becomes an ordinary space, direction marks go. `open_in_console`: `cmd.exe` by its full path in the system folder, `raw_arg`, `CREATE_NEW_CONSOLE`, `current_dir(folder)`; `InvalidInput` for a refused word.
- [ ] **Step 4: Run, pass. Step 5: Commit** `feat: Windows' clock and a console window for the sheet`.

### Task 2: the connection

**Files:** Create `crates/app-model/src/{link,incoming,pipe}.rs`, `tests/pipe.rs`. Modify `lib.rs`, `Cargo.toml` and both lock files (`serde_json`, one line each, written by hand and checked with `--locked`).

**Interfaces:**
- Consumes: `IpcConnector`, `ConnectError`, `RunError`, `TaskState`, `core::ipc::{read_reply, engine_version, Envelope, StartRefused, PROTOCOL_VERSION}`, `core::VERSION`.
- Produces:

```rust
// incoming.rs
pub enum Incoming {
    OtherVersion { version: Option<String>, same_protocol: bool, working: bool },
    Snapshot(Box<Snapshot>, BTreeMap<String, Times>), Overview(Box<Overview>), Job(Box<JobUpdate>, Times),
    Progress(Progress), SelfTest(SelfTest), Notice(Box<Notification>), Stopping(StopReason),
    Answer { id: u64, result: Result<Value, String> },
    Unknown,                                                                     // passed over
}
pub fn incoming(line: &str, own_version: &str) -> Incoming;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub struct Times { pub disc_out: Option<u64>, pub in_library: Option<u64> }
// link.rs
pub enum Link { Looking, Starting, Live, NotRunning { stopped: Option<u64>, task: TaskState, reason: Option<String> }, DidNotStart { reason: Option<String> },
    Unreachable, Updating, OtherVersion { idle: bool, asked: bool, hopeless: bool } }
pub enum LinkPress { Start, Repair, TryAgain, Restart }
pub enum LinkEvent { Connected, NoConnection(ConnectError), Lost, Came(Heard), EngineRun(Result<(), RunError>), AppRun(Result<(), RunError>),
    Task(Result<TaskState, String>),
    Repaired(Result<(), String>), Refusal(Option<StartRefused>), RestartAnswer(Result<(), String>), Pressed(LinkPress), Tick }
pub enum Heard { Snapshot, OtherVersion { version: Option<String>, same_protocol: bool, working: bool }, Stopping(StopReason) }
pub enum LinkCommand { Connect, Disconnect, SayHello, AskRestart, RunEngine, LookAtTask, Repair, ReadRefusal, RunApp, EndApp }
pub struct Linker;
impl Linker { pub fn new(own_version: &'static str) -> Linker; pub fn on(&mut self, event: LinkEvent, now_unix: u64) -> Vec<LinkCommand>;
    pub fn link(&self) -> &Link; }
// pipe.rs
pub enum PipeEvent { Connected, NoConnection(ConnectError), Came(Incoming), Lost }
pub struct Ids;                                              // the one source of request numbers, kept by `app.rs`
impl Ids { pub fn new() -> Ids; pub fn next(&mut self) -> u64 }
pub struct Pipe;
impl Pipe { pub fn new(connector: Box<dyn IpcConnector + Send>, tell: impl Fn(PipeEvent) + Send + Clone + 'static) -> Pipe;
    pub fn connect(&self); pub fn send(&self, kind: &str, id: u64, payload: Value); pub fn disconnect(&self); }
```

- [ ] **Step 1: Write the failing tests of `Linker`.** A helper `run(&[(event, second)])` returns the commands and the last `Link`. One test for each row of 7.3 and each ruling:

| Test | Asserts |
|---|---|
| `nothing_listens` | `NoConnection(NotRunning)` at the first start: `LookAtTask`, no `RunEngine`; with `Task(Ok(Missing))` the link is `NotRunning { stopped: None, task: Missing, reason: None }`; with `Task(Err(_))` it is `NotRunning` with `Ready`, so that "Start lazymkv" is there |
| `a_start_that_task_scheduler_refuses` | after a press `EngineRun(Err(Missing))` gives `NotRunning` with `Missing` at once, `EngineRun(Err(Failed(text)))` gives `DidNotStart { reason: Some(text) }` |
| `a_pipe_that_says_nothing` | `Connected` and no snapshot for 10 s: `Disconnect` and `Unreachable` |
| `it_keeps_looking` | `Connect` at each second up to 30, then at 35 and 40, not at 36 |
| `a_start_is_asked_for_again_until_it_is_there` | `Pressed(Start)` at 0: `RunEngine` at 0, 5, 10 … 25; `Connected` and a snapshot at 27: `Live`, and no further `RunEngine` |
| `it_did_not_start` | no connection for 30 s: `ReadRefusal`; a refusal with `time` 2 s after the press gives its `message`, one from before the press gives `None` |
| `a_lost_engine_is_looked_for_and_never_started` | `Lost` at 0 without `stopping`: `Looking` and `Connect` each second; a connection and a snapshot at 20: `Live`; without one `LookAtTask` and `ReadRefusal` at 30, then `NotRunning { stopped: Some(0), .. }` with the refusal's `message` when its `time` is 0 or later, else `None`; no `RunEngine` in 600 s |
| `only_a_press_starts_an_engine` | every event and 600 s of `Tick`s from each `Link`, without a `Pressed` before: never `RunEngine`; after `Pressed(Start)`, `Pressed(Repair)` with `Repaired(Ok)`, and `Pressed(Restart)` with `Lost`: `RunEngine` |
| `a_stop_on_purpose_starts_nothing` | `Stopping(Stop)`, `Lost`: `NotRunning { stopped: Some(now), .. }`, never `RunEngine` |
| `a_restart_is_waited_for` | `Stopping(Restart)`, `Lost`: `Starting`; at 30 s `NotRunning` |
| `an_update_ends_the_app` | `Stopping(Update)`: `Updating`, `EndApp` at 3 s |
| `the_older_side_is_restarted` | engine 0.1.0, app 0.2.0: `AskRestart`, after its ok and `Lost` `RunEngine`; engine 0.3.0: `RunApp`, and `EndApp` only after `AppRun(Ok)`; the row again after a restart of the engine: the next press gives `RunApp` |
| `an_app_that_cannot_be_started_again_stays` | `AppRun(Err(Missing))` and `AppRun(Err(Failed(_)))`: `hopeless: true`, no `EndApp` |
| `a_restart_waits_for_the_disc` | `RestartAnswer(Err)`: `asked: true`, `AskRestart` again after 60 s |
| `a_foreign_protocol` | `same_protocol: false`, press, `Err`: `hopeless: true` |
| `refused_and_not_elevated_read_the_same` | both give `Unreachable`; `Connect` again every 5 s and at `Pressed(TryAgain)`; a connection and a snapshot give `Live` |
| `no_state_is_a_dead_end` | from each `Link`, `Tick`s for 120 s give at least one `Connect`, `AskRestart` or `EndApp`, or the state has a button that gives a command |
| `the_task_is_repaired_then_started` | `Pressed(Repair)`: `Repair`; `Repaired(Ok)`: `RunEngine`; `Repaired(Err(text))`: `DidNotStart { reason: Some(text) }` |

- [ ] **Step 2: Write the failing tests of `incoming`**: `the_version_is_read_before_the_rest` (a snapshot whose `jobs` is a number, with version "9.9.9", is `OtherVersion`; the same with our version is `Unknown`), `another_protocol_is_another_version` (`"v":2`), `an_engine_without_a_version_is_another_one`, `an_unknown_message_is_passed_over`, `the_two_times_are_read_when_they_are_there` (a job with both keys, one with none). `working` is true when any job's `state` is in the disc or file phase.
- [ ] **Step 3: Write the failing tests over `MemoryIpc`** (`tests/pipe.rs`): `hello_goes_out_first`, `lines_arrive_in_order` (100 pushes), `a_closed_pipe_is_told_once`, `a_send_to_a_pipe_that_does_not_read_does_not_block` (the server never reads; 1000 sends return within 1 s), `every_request_is_one_the_engine_takes` (each kind of Task 6 passes `core::ipc::parse_request`).
- [ ] **Step 4: Run, fail. Step 5: Implement.** One thread connects and then reads; `connect` can take 5 s for a busy pipe, so it never runs on the caller's thread. One thread writes from a channel. A new `connect` or `disconnect` raises a generation number; what an older generation still tells is dropped.
- [ ] **Step 6: Run, pass.** `CARGO test --locked --offline -p lazymkv-app-model`. **Step 7: Commit** `feat: the app finds the engine, loses it and finds it again`.

### Task 3: what the engine told

**Files:** Create `crates/app-model/src/picture.rs`.

**Interfaces:** Consumes `Incoming`, `Times`. Produces:

```rust
pub struct Picture;
impl Picture {
    pub fn new() -> Picture;
    pub fn take(&mut self, incoming: Incoming, now_unix: u64);
    pub fn forget(&mut self);                                  // the connection was lost; `was_copying` stays
    pub fn overview(&self) -> Option<&Overview>;
    pub fn jobs(&self) -> impl Iterator<Item = &KnownJob>;      // by created_unix, then id
    pub fn disc_in(&self, job: &KnownJob) -> bool;              // SP-R29
    pub fn drive_empty_since(&self, drive: &str) -> Option<u64>; // None: not empty, or empty before the app looked
    pub fn aside(&self) -> &[Aside];                            // discs that no job's state tells of
    pub fn was_copying(&self) -> Option<&str>;                  // the title, for "The disc in the drive"
}
pub struct KnownJob { pub summary: JobSummary, pub times: Times, pub overall: Option<f64>, pub action: Option<String>, pub since: u64,
    pub saw_copy_end: bool }                                    // SP-R12: true from the disc phase's end until the file phase's
pub struct Aside { pub drive: String, pub kind: AsideKind, pub job: Option<String>, pub title: Option<String>, pub said: String,
    pub at: u64, pub copy_again_asked: bool }
pub enum AsideKind { CopiedBefore, NotCopied, ByHand }
```

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `a_snapshot_replaces_everything` | a job that the new snapshot lacks is gone; so is an `Aside` older than the snapshot's `engine.started_unix` |
| `a_progress_belongs_to_its_step` | `overall` stays while a progress of the same step lacks it; `overall` and `action` are `None` once the job's state changes, since most steps send no progress |
| `a_progress_before_its_job_is_kept` | `progress` for an unknown job, then its `job_update`: the share is there |
| `a_discarded_job_is_gone` | state `Discarded` |
| `a_disc_copied_before_is_held_from_the_notice` | `already_ripped` gives an `Aside` with the old job's ID; a new disc in that drive (`reading`) removes it |
| `a_disc_that_no_job_takes` | `failed` without a job: `NotCopied` with the message in `said`; `eject_failed`: `ByHand`, gone once the drive is `empty` |
| `the_title_survives_a_loss` | `forget` during `Ripping` leaves `was_copying`; a snapshot clears it |
| `a_disc_that_left_is_not_in_work` | `Ripping` and the drive goes `empty`: `disc_in` is false; the disc is back: true; another job on that drive, updated later: false for the first |
| `the_end_of_a_copy_is_seen_once` | `RipVerified` to `Ejected`: `saw_copy_end`; a snapshot that starts with `Inspecting`: not; `Decided`, `NeedsReview`, `Decided`: not |
| `a_notice_before_its_job_update` | `eject_failed` for a job, then the job's `Failed`: one `Aside` and one job, no job lost |
| `a_drive_that_empties_is_remembered` | `disc` to `empty` at 100: `drive_empty_since` is 100; empty in the first snapshot: `None` |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the app's picture of the engine`.

### Task 4: the four steps, the times, the last check

**Files:** Create `crates/app-model/src/{steps,times,checks}.rs`.

**Interfaces:** Produces:

```rust
// steps.rs
pub enum Step { Read, Copy, Check, Library }
pub enum Place { Step(Step), Beside }                    // Beside: Notify, StartTimer, RecordNote, WaitForDisc, ArmRipAgain
pub fn place_of(action: &Action) -> Place;               // all 25, no `_`
pub fn step_of_state(state: &State) -> Option<Step>;     // no `_`; a waiting or failed state gives its stored state's step
pub fn step(state: &State, action: Option<&str>) -> Option<Step>;
// times.rs
pub trait Clock { fn time(&self, unix: u64) -> String; fn date(&self, unix: u64) -> String; fn day(&self, unix: u64) -> String; }
pub fn rounded(unix: u64) -> u64;                        // to the nearest 5 minutes
pub fn in_minutes(until: u64, now: u64) -> Option<String>;  // "in about 20 minutes", "in a few minutes"; None when it is past
// checks.rs
pub enum Group { MakeMkv, Folders, MovieNames, Messages, Parts }
pub fn group_of(row: &str) -> Option<Group>;
pub enum Verdict { Ok, NotNeeded, NotChecked, Problem }
pub fn verdict(checks: &[SelfTestCheck], group: Group) -> Verdict;
pub fn free_space(checks: &[SelfTestCheck]) -> Option<String>;   // "3.1 TB", "850 GB"
```

The match: **Read** Fingerprint, RunScan, Plan, RefreshIdentity, MakeMenuMap. **Copy** CheckSpace, RipTitle, CopyDisc, EmptyTitleDirectory, EmptyCopyDirectory. **Check** VerifyFile, Eject, ExtractTitle, Probe, ExtractSubtitleEvidence, Decide. **Library** Remux, File, DeletePartialFile, DeleteJobData. States: Detected, Fingerprinted, Scanned are Read; Planned, Ripping, Copying Copy; RipVerified, Ejected, Extracting, Inspecting, NeedsReview Check; Decided, Remuxing, Verified, Filed Library; Discarded None.

- [ ] **Step 1: Write the failing tests:** `every_action_has_its_place` (one value of each of the 25, its serde tag looked up through `step`, compared with `place_of`; the count is 25), `an_action_beside_the_steps_leaves_the_states_step`, `an_unknown_word_leaves_the_states_step`, `a_waiting_job_stands_where_it_stopped`, `times_are_rounded_to_five_minutes` (17:42:29 to 17:40, 17:42:31 to 17:45), `minutes_in_words` (1320 s: "in about 20 minutes"; 299 s: "in a few minutes"; 0: None), `every_row_of_the_self_test_has_a_group` (over `CHECK_ROWS`), `a_row_not_checked_yet_is_no_problem`, `a_switched_off_channel_is_not_needed`, `java_is_never_a_problem` (`not_found` and `not_run`: MakeMKV is still OK), `the_smallest_free_space_counts`.
- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: four steps, two times and the last check in plain words`.

### Task 5: the page as one value

**Files:** Create `crates/app-model/src/{status,samples}.rs`, `docs/phase5/app-status-words.md`. Modify `words.rs`, `Cargo.toml` (feature `samples`), `.github/scripts/scope.sh`: the page of words joins `text_documents`, with one case in the self-test, since CI deletes every other document before it builds.

**Interfaces:** Produces:

```rust
#[derive(Clone, Debug, PartialEq)]
pub struct Status { pub sign: SignText, pub digits: Digits, pub bulbs: Option<Bulbs>, pub note: Option<String>, pub cards: Vec<Card>,
    pub running: Running, pub said: String }
pub struct SignText { pub small: String, pub title: String, pub line: String, pub lit: bool }
pub struct Digits { pub large: String, pub rows: Vec<(&'static str, String)>, pub lit: bool }
pub struct Bulbs { pub percent: u8 }
pub enum Running { Yes, No, Starting, NotConnected }
pub struct Card { pub id: &'static str, pub heading: String, pub calls: bool /* the pink frame */, pub body: Body }
pub enum Body { Text { paragraphs: Vec<String>, button: Option<PageButton> },
    Steps { rows: [StepRow; 4], also: Vec<String>, button: Option<PageButton> },
    Checks { rows: Vec<(Verdict, &'static str)>, button: Option<PageButton> },
    Entries { entries: Vec<Entry>, below: Option<String> }, Tickets(Vec<Ticket>) }
pub struct StepRow { pub label: &'static str, pub state: StepState, pub right: String }   // Done, Now, Next, Later
pub struct Entry { pub key: String, pub title: String, pub said: String, pub details: Option<String>, pub buttons: Vec<PageButton> }
pub struct Ticket { pub key: String, pub title: String, pub line: String, pub show: bool }
pub struct PageButton { pub label: &'static str, pub press: Press, pub main: bool, pub waits: bool }
pub fn status(link: &Link, picture: &Picture, pending: &BTreeSet<Press>, clock: &dyn Clock, now_unix: u64) -> Status;
pub fn samples() -> Vec<(&'static str, Status)>;          // samples.rs: one for each row below, under a short name
```

`Press` is Task 6's; it is declared here with its variants.

- [ ] **Step 1: Write the failing tests**, each from scripted messages through `Picture`, with a clock that writes `H:MM PM`:

| Test | Asserts |
|---|---|
| `every_state_has_its_sign` | a table of all rows of "The sign" and "Which state has which row": `(small, title, line, digits)` letter for letter, one case for each `State` and with the disc in and out |
| `a_doubtful_title_is_not_shown` | `identity_ambiguous` with a title: the disc's name in its place; without a name "Your disc" |
| `what_wins_on_the_sign` | all pairs of neighbours in SP-R11's order, both present: the first one is shown |
| `a_failed_disc_gives_the_sign_back` | shown with the disc in the drive, shown 599 s after the drive is empty, "Put a disc in" at 601 s; its entry stays |
| `copying_shows_the_share_and_the_times` | "62%", 25 of 40 bulbs lit, "8:40 PM", "9:05 PM", "62% copied. You can take the disc out in about 20 minutes." |
| `without_times_it_says_so` | both rows "no estimate yet"; the note is the sentence without a time |
| `trouble_leaves_the_times_out` | `struggling`: the note, and no row "Disc out" |
| `the_four_steps_of_a_copy` | Done, Now, Next, "About 9:05 PM"; without a time "Later" |
| `waiting_lists_the_oldest_first_with_its_buttons` | held: Answer; waiting: Try again; failed: Try again, Delete this copy; copied before: Copy it again; a failed check: Check again, after all jobs |
| `a_button_stands_only_where_the_engine_takes_it` | SP-R30, one row each: `drive_incapable`: only Delete this copy; a read error with the disc out, and `unknown` from `Ripping` with the disc out: Delete this copy and "Put the disc in again."; the same with the disc in: both; `Ripping` with the disc out: no button; Stop in `Ripping` and `Copying`, not in `Planned` and `RipVerified` |
| `a_disc_that_waits_without_a_job` | each `DiscWaiting` is an entry with its reason; "Answer" only while `keep_open` has a key; each of `problems` is an entry "A setting" |
| `a_disc_behind_another_is_not_nothing` | a drive `disc` that nothing tells of: never "Put a disc in" |
| `java_needs_nobody` | the failed row `java`: no entry |
| `a_filed_job_waits_for_nothing` | a job that is filed and has review reasons is only a ticket |
| `done_today_has_at_least_two` | three filed today and one before: three tickets; none today: the last two, with "added on 12/24/2026"; the day is the local one |
| `a_show_names_its_episodes` | "Season 1, episodes 1 to 3, added at 6:31 PM", also for a title with a comma |
| `each_link_has_its_cards` | the table below; `Missing` and `Off`: "Repair" |
| `nothing_is_ever_empty` | every sample: no empty label, title or row; no text holds "lazymkvctl", "film" or "None" |
| `a_new_state_is_said_once` | `said` is the same at 62% and 63%, and differs between two discs in the same state |
| `the_page_changes_only_when_something_visible_does` | two progresses inside one percent give equal values |
| `every_sentence_is_on_the_owners_page` | each `pub const` of `words.rs` (read with `include_str!`) stands in `app-status-words.md` |

  | Link | Cards |
  |---|---|
  | Live | This disc (without one: the last check), Waiting for you, Done today |
  | NotRunning, DidNotStart | Start it again (Start lazymkv, Repair, or Start again; with the reason when there is one); The disc in the drive, only when a title is known; If it stops again |
  | Unreachable | Try again |
  | OtherVersion | Finish the update, its button not when `hopeless` |
  | Looking, Starting, Updating | none |

  `nothing_is_ever_empty` needs `Plain` (Task 10) for the engine's texts. Until then samples carry sentences without a command, and a job without `plain` shows `sentence` as it is.
- [ ] **Step 2: Run, fail. Step 3: Implement**, the words from "The words". A show is a job with `episodes`, or with the review reason `tv_unmapped`. Its ticket line is what follows the title and the year in `episodes`. **Step 4: Run, pass.** **Step 5: Commit** `feat: the status page as one value`.

### Task 6: what a button does

**Files:** Create `crates/app-model/src/asks.rs`.

**Interfaces:** Consumes `Incoming::Answer`. Produces:

```rust
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Press { Answer(String), AnswerKeep, TryAgain(String), DeleteCopy(String), CopyAgain(String), Stop(String),
    CheckAgain(Option<String>), Link(LinkPress) }
pub enum Do { Send { id: u64, kind: &'static str, payload: Value }, Ask { question: String, about: Press }, Open(Vec<String>), Tell(String) }
pub struct Asks;
impl Asks { pub fn new() -> Asks; pub fn press(&mut self, press: Press, title: &str, ids: &mut Ids) -> Vec<Do>;
    pub fn confirmed(&mut self, about: Press, yes: bool, ids: &mut Ids) -> Vec<Do>; pub fn answered(&mut self, id: u64, result: Result<Value, String>) -> Vec<Do>;
    pub fn lost(&mut self); pub fn pending(&self) -> &BTreeSet<Press>; }
```

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `try_again_sends_retry` | `retry {job}`; an ok sends nothing more |
| `a_second_press_waits_for_the_first` | two presses, one `Send`; after the answer the next press sends again |
| `stop_asks_first` | `Ask`; No: nothing is sent; Yes: `cancel {job}`, pending until its ok, which comes when the step has ended |
| `deleting_says_how_much` | `discard_preview`; 48_300_000_000 bytes: "This frees 48 GB."; `unknown`: without that sentence; `kept_files` 2 and 1: the sentence on older files, "1 older file … stays for now."; then Yes: `discard {job}` without `remember` |
| `deleting_little` | 0 bytes: no size; under 1 GB: "This frees less than 1 GB." |
| `a_refusal_is_said_with_its_reason` | `Err("text")`: `Tell` with the sentence and the text, and nothing pending |
| `answer_opens_the_sheet` | `Open(["review", job])`; an ID that is not `job_id_shaped`: `Tell`, no `Open` |
| `what_to_keep_opens_its_questions` | `Open(["keep", "ask"])` |
| `check_again` | `run_selftest` with `names: []`, or with one row |
| `a_lost_connection_frees_the_buttons` | `lost`: nothing pending, and a late answer does nothing |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the page's buttons`.
- [ ] **Step 6: Push the branch, open the draft pull request 3a, read CI.** Expected: `test` green on Ubuntu and Windows with the new tests in its counts.

### Task 7: the parts

**Files:** Create `crates/ui/src/parts/{digits,bulbs,steps,entry,ticket,scrollbar}.rs`. Modify `parts/{mod,sign,button,card,live}.rs`, `crates/app-model/src/colors.rs`.

**Interfaces:** Consumes the types of Task 5. Produces:

```rust
pub fn sign(text: &SignText, digits: &Digits, bulbs: Option<&Bulbs>, note: Option<&str>, skin: &Skin) -> Sign;
pub fn button(id: impl Into<ElementId>, kind: ButtonKind, label: impl Into<SharedString>, skin: &Skin, on_click: …) -> Button;
pub fn card(id: impl Into<ElementId>, level: usize, heading: &str, calls: bool, skin: &Skin) -> Stateful<Div>;   // the body is a child
pub fn steps(rows: &[StepRow; 4], skin: &Skin) -> Div;
pub fn entry(entry: &Entry, buttons: Vec<Button>, focus: &FocusHandle, skin: &Skin) -> Stateful<Div>;
pub fn ticket(ticket: &Ticket, skin: &Skin) -> Stateful<Div>;
pub struct Scrollbar; impl Scrollbar { pub fn new(scroll: &ScrollHandle, skin: &Skin) -> Scrollbar; }
impl Live { pub fn unseen(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Live; }
```

- [ ] **Step 1: Colors.** `every_pair_meets_its_limit` gets the two pairs that are new, ink on gold and ink on teal (tickets, 4.5), only while `look.decorated`, since a contrast theme draws its tickets in the theme's text and window colors. `no_pair_is_lost` then counts 42. All others are there already.
- [ ] **Step 2: Write the failing tests** (`#[cfg(test)]` in each part; CI): `a_long_title_gets_a_second_line_then_smaller_letters_and_is_whole` (12, 40, 90 and 200 letters, at 1280 and 320 px: at most two lines above 38 px, never below 38 px, nothing outside the panel), `forty_twenty_or_ten_bulbs`, `a_step_says_its_state_in_words` (name "Copy the movie, Now"), `a_waiting_button_takes_no_press` (`waits`: the label of "While an answer is awaited", described as disabled to a screen reader, no click, keeps the focus), `the_thumb_can_be_pressed_on_24_pixels`, `an_unseen_line_takes_no_room`.
- [ ] **Step 3: Implement.** What the design leaves open:
  - The sign's title: the largest of 72, 60, 48 and 38 px at which the text needs at most two lines; at 38 px as many lines as it needs. Measured with the window's text system in the letters it is drawn with.
  - Digits stand beside the panel from 980 px on and below it under that. Their large text shrinks like the title when a clock of another language is long.
  - The bulbs are one element for a screen reader: a progress indicator named "Copied" with the value "62%". The marks of steps and tickets are pictures without a name; their words say the same.
  - The scrollbar shows only when the page is longer than the window. Its thumb is 8 px wide, its place 24 px. Dragging and a press on the track scroll; it is no stop for the Tab key, since the page's keys scroll already. The cards end before it.
  - A contrast theme: tickets, bulbs and the pink frame use the theme's text and window colors, a lit bulb is filled and an unlit one is a ring.
- [ ] **Step 4: Push, read CI, look at the pictures. Step 5: Commit** `feat: the parts of the status page`.

### Task 8: the page and the wiring

**Files:** Modify `crates/ui/src/{page,app,demo,skin,lib}.rs`, `tests/{page,pictures}.rs`, `Cargo.toml` (`samples` for tests and `demo`), `crates/app-model/src/{pages,kept,shell,words}.rs` (the four "Coming soon" texts go).

**Interfaces:**
- Consumes: `Linker`, `Pipe`, `Picture`, `status`, `Asks`, `win::{clock_time, short_date, open_in_console, PipeConnector, SchTasks}`.
- Produces: `MainPage::{show_status(&mut self, Status, cx), lead_to(&mut self, key: &str, window, cx)}`; `Happened::{Pipe(PipeEvent), Link(LinkEvent), Pressed(Press), Confirmed(Press, bool), Tick}`; `kept::{zoom(&Path) -> Option<u32>, remember_zoom(&Path, u32)}`.

- [ ] **Step 1: Write the failing tests** (`tests/page.rs`), over all of `samples()`:

| Test | Asserts |
|---|---|
| `every_state_fits_every_width` | 1280, 980, 979, 640 and 639 px at 100%, 640 px at 200% (the drawings' 320): no text outside its card or the window, no two controls overlap, no sideways scrolling, faces at least 44 px |
| `every_state_is_read_in_order` | bar, sign, digits, note, cards from the left; every control has a role and a name; two entries with equal buttons are told apart ("Try again, Seven Quiet Kettles") |
| `the_keyboard_reaches_every_button_of_every_state` | Tab goes through all and comes back; Enter and Space press |
| `the_focus_stays_with_its_job` | the focus on the second entry's button, the first entry goes: still the same button |
| `a_button_that_goes_leaves_the_focus_in_its_card` | "Stop this copy" focused, the next `Status` lacks it: the card has the focus, the next Tab goes to the next card |
| `nothing_is_drawn_for_an_equal_status` | the same value twice: one drawing |
| `a_zoom_keeps_the_focus_in_view` | Help focused in the second row, Ctrl and plus: Help is inside the page's part of the window |
| `lead_to_shows_the_job` | a key far down: the entry is in view and has the focus; an unknown key: the top of the page |
| `a_state_is_announced_without_its_share` | the unseen line of two samples that differ only in the percentage is equal |

- [ ] **Step 2: Implement the page.** `Page::ALL` becomes the one list the bar is made of, Help last and at the right. The bar says "Running" with its mark, from 760 px on; below that only the sign says it. "Set-up" is not there yet (SP-R20).
- [ ] **Step 3: Implement the wiring** in `app.rs`:
  - One `Pipe`; its events go into the channel. After each event the page is made anew and shown if it differs.
  - A tick each second while the link is not `Live` or a window is open, else every 5 seconds. It goes to `Linker::on(Tick)` first, then the page is made anew; it draws nothing by itself. 3b adds `Messages`, which gets a timer of its own for `next_due`.
  - One `Ids` for all requests. `app.rs` keeps the numbers of `AskRestart` and `ui_quit` and turns their answers into `RestartAnswer` and the app's end; every other answer goes to `Asks`.
  - Task Scheduler, message boxes, the sheet and `last_refusal` run on threads of their own and answer through the channel, as `say` does now.
  - `Command::Quit` after the close question sends `ui_quit`; the app ends at its answer or at a timer of 2 seconds. The window's thread does not wait. The end after `stopping` with `update` and for `RunApp` sends none; `RunApp` lets the names go first and takes them back after `AppRun(Err)`.
  - The log gets one line for each change of the link, by its name only: `connected`, `lost`, `not running`, `other version`.
- [ ] **Step 4: The trial program.** Its card gets "Next state", which goes through `samples()`; "Change every second" counts the percentage up. It connects to no engine.
- [ ] **Step 5: Pictures.** `tests/pictures.rs` draws every sample at 1280 px, and `copying`, `waiting` and `not_running` at 320 px, at 200% and in a contrast theme.
- [ ] **Step 6: Push, read CI, look at every picture beside the design's. Step 7: Commit** `feat: the status page`.

### Task 9: 3a's end

- [ ] **Step 1: `docs/phase5/app-status.md`:** what was built, the rulings, what is not tested, what 3b, 4 and the review page take. `app-status-words.md`: all sentences, grouped as above.
- [ ] **Step 2: Whole-branch review** (Opus, fresh, builds nothing): the diff against this plan, the design and the Review Focus. Work the findings in.
- [ ] **Step 3: The words.** Give the owner the page of sentences and the pictures of the states, and ask for a yes or changes (TO-6).
- [ ] **Step 4: Mark ready** once CI is green and the owner has read the words. The merge is asked for by name.

---

# Pull request 3b: the icon, the messages, the release

Starts from `main` after 3a. If krcm0209/lazymkv#132 is about to be merged, Task 10 waits for it; the same goes for Task 13 and krcm0209/lazymkv#116.

### Task 10: the engine's messages in parts, and "movie"

**Files:** Modify `crates/core/src/{ipc,review_cuts}.rs`, `crates/engine/src/{words,owner}.rs`, `docs/phase5/app-engine.md`, the tests that pin these texts, `crates/app-model/src/{status,picture}.rs`.

**Interfaces:** Produces:

```rust
// ipc.rs. In `JobSummary` and in `Notification`, last, left out when None: `pub plain: Option<Plain>`
/// A message in its parts, for a program that has buttons in place of commands.
pub struct Plain { pub about: String, pub said: String, #[serde(default, skip_serializing_if = "Option::is_none")] pub details: Option<String> }
// words.rs
pub(crate) fn plain(event: &NotifyEvent, about: &About<'_>) -> Plain;
```

- [ ] **Step 1: Write the failing tests.** `words.rs`: `the_parts_hold_no_command` (every event, every wait reason, failure class and review reason: neither part holds "lazymkvctl", "Details:" or "film"; `said` starts with a large letter and ends with a full stop or question mark), `the_whole_text_is_unchanged` (today's pinned texts, but for the word), one test for each row of "The engine's sentences without their command". `ipc.rs`: `an_older_summary_reads_without_its_parts`, and the line of a summary without parts is today's. `owner/tests.rs`: `the_notice_and_the_summary_have_the_same_parts`.
- [ ] **Step 2: Run, fail.** `CARGO test --locked --offline -p lazymkv-core ipc::` and `-p lazymkv-engine words::`.
- [ ] **Step 3: Implement.** Each arm of `message` gives its whole text and its plain one side by side, so that whoever changes one sees the other. Set `plain` in `with_sentence`, `notify_job`'s `Notification`, `already_ripped`, `arrival` and `folders_closed`. "Movie" in `words.rs`: `NotAFilmDisc` ("this is no Blu-ray or DVD movie disc"), `needs_review`'s folder ("movies"), and `IdentityUnknown`, `IdentityAmbiguous`, `TitleAmbiguous`, `FilmTooShort`, `MultipleFeatures`, `UnnamedCut`; in `review_cuts.rs`: `held_short_line`. Names of types and words on the pipe stay.
- [ ] **Step 4: Run, pass**, then the test files of `fake-tools` that pin a changed text, found with `grep -rln "film" crates/fake-tools/tests`. The app takes `plain`, and `sentence` only without it.
- [ ] **Step 5: Commit** `feat: messages in parts, and "movie" in all of them`.

### Task 11: the icon

**Files:** Create `crates/app-model/src/icon.rs`. Modify `crates/ui/src/app.rs`.

**Interfaces:** Produces `pub fn tray_view(link: &Link, picture: &Picture, clock: &dyn Clock, now_unix: u64) -> TrayView`.

- [ ] **Step 1: Write the failing tests:** `four_icons` (an entry that a person must act on: needs you; a job in the file phase, or in the disc phase with its disc in: working; `Looking`, `Starting` and `Updating`: ready, with "lazymkv is starting" or the sign's words; every other link that is not live: cannot work; else ready), `needs_you_wins_over_working` (tooltip "The Paper Lighthouse: 62%\nNeeds you: Seven Quiet Kettles"), `a_long_title_leaves_room_for_the_share` (200 letters: at most 127 UTF-16 units, the share is there, the title ends with "…"), `the_menu_has_the_disc_and_its_time` (with a time two lines, without one line), `nothing_changes_inside_a_percent`. A job that waits for something which comes back by itself (share, internet, database) does not need the user; space, MakeMKV, a program, answers and a job that waits for its disc do. Java does not (SP-R31).
- [ ] **Step 2: Run, fail. Step 3: Implement;** `Tray::show` is called only when the view differs. **Step 4: Run, pass. Step 5: Commit** `feat: the icon says what lazymkv is doing`.

### Task 12: Windows' messages and where a click leads

**Files:** Create `crates/app-model/src/messages.rs`. Modify `crates/platform/src/{tray.rs,win/tray.rs}`, `crates/ui/src/app.rs`, `crates/app-model/src/shell.rs`.

**Interfaces:** Produces:

```rust
// messages.rs
pub struct Messages;
impl Messages { pub fn new() -> Messages; pub fn take(&mut self, notice: &Notification, windows_on: bool, now_ms: u64);
    pub fn due(&mut self, now_ms: u64) -> Vec<TrayMessage>; pub fn next_due(&self) -> Option<u64>; }
// platform tray.rs
pub enum TrayClick { Open, Menu, Message, MessageShown, Nothing }            // 0x402 is MessageShown
```

- [ ] **Step 1: Write the failing tests.** `messages.rs`: `which_events_are_shown` (all of `NotifyEvent`, no `_`: all but `resumed`), `switched_off_shows_nothing`, `two_for_one_job_become_one` (`disc_done`, then `needs_review` 4 s later: one message, title of the job, "The disc is out. You can put in the next one. More than one title on the disc could be the movie."), `two_jobs_stay_two`, `six_seconds_apart_stay_two`, `the_tag_is_the_job` (without a job it is empty), `long_texts_are_cut_at_a_word` (63 and 255 units). `win/tray.rs` with its fake taskbar: `a_click_means_the_message_on_the_screen` (messages a and b are taken, shown: a, click: a; shown: b, click: b), `without_a_word_from_windows_the_last_one_counts`.
- [ ] **Step 2: Run, fail. Step 3: Implement.** The tags Windows took wait in a queue of at most 20; `MessageShown` takes the oldest. A click opens or fronts the window and leads to the job (`MainPage::lead_to`), also when the window has to be made first. A tag whose job is filed leads to its ticket.
- [ ] **Step 4: Run, pass; push, read CI. Step 5: Commit** `feat: Windows messages, and a click leads to the disc`.

### Task 13: the program in the release

**Files:** Modify `packaging/release/{tree,assemble}.ps1`, `scripts/engine-task.ps1`, `.github/workflows/{release,app}.yml`, `.github/scripts/{app-start.ps1,scope.sh}`, `crates/ui/build.rs`, `crates/ui/assets/icons/app.rc`, `crates/fake-tools/tests/scripts.rs`, `docs/ci.md`, `README.md` (the list of what the zip holds, if it has one).

- [ ] **Step 1: Write the failing tests** in `scripts.rs`: the release holds `bin\lazymkv.exe`, `licenses\Anton-OFL.txt`, `Barlow-OFL.txt`, `Jersey10-OFL.txt` and `app-crate-notices.txt` (five files more than on `main` at that time, 36 if it is still 31), and `$treeFiles` of `engine-task.ps1` holds the program (the two tests that pin its thirteen files, `the_task_script_requires_lazymkv_ocr` and the one that compares the lists, then say fourteen). `a_running_app_stops_the_install_before_anything_is_removed` and `a_copied_app_is_not_planted` (Windows).
- [ ] **Step 2: Implement.**
  - `release.yml`: a job of its own, beside `ffmpeg` and `menu-runtime`, builds `crates/ui` with `--locked --release` and app.yml's cache (read only), checks that the program needs no Visual C++ runtime, and hands it to `package`. The two exceptions in `paths` go, and with them their comment, and `scope.sh`'s check that expects them.
  - `assemble.ps1` takes `-App`, copies the program and the four texts. `lazymkvctl licenses` prints them by itself, since it prints every file of `licenses\` that it does not carry (T6-R9). In the script the four names join `$bundledTexts`, and its "eighteen files" becomes twenty-two.
  - `engine-task.ps1`: from `-Zip` the program is copied like the others. From a build it is copied when it is there, since `cargo build --workspace` does not make it; `Get-PlantedProblem` and the removal of loose programs know its name. While `lazymkv.exe` runs from the run folder the script refuses, before it removes anything: "the lazymkv icon is open; choose Close this icon in its menu, then run the script again". `lazymkvctl stop` leaves the app running, and its locked file would else stop the removal halfway.
  - `build.rs` writes a version resource from the version in the root's `Cargo.toml`: product "lazymkv", the version, the file's name. A test in `ui` reads it back from the built program.
  - `app-start.ps1` gets a second, short part for the shipped program: started with `--elevated --quiet` it still runs after 10 s and has no window; a second start without `--quiet` ends with code 0 and the first one opens its window; then it is stopped. It says how long the first start took until a second one was turned away.
- [ ] **Step 3: Push, read CI.** Expected: `release` green, the zip holds the program, the smoke run passes. The smoke run's engine has no `--no-window`, so it starts no app.
- [ ] **Step 4: Commit** `feat: the desktop app is in the release`.

### Task 14: 3b's end

- [ ] **Step 1: Notes.** `app-status.md` and the page of words are brought up to date; `app-shell.md` and `app-engine.md` get "done" at the points this pull request took, the rest is handed to pull request 4. The design and its phase table are not touched: tell the session "Design the tray app" what differs (SP-R9, SP-R12, SP-R17, SP-R26, SP-R32).
- [ ] **Step 2: Whole-branch review** (Opus, fresh). Work the findings in.
- [ ] **Step 3: The words of 3b** go to the owner on one page: the icon's, the engine's without commands, the nine with "movie".

### Task 15: the first real start on the owner's PC, asked for by name

Before it: no disc in work, an app that is already there closed, one line to the session of the phone messages, since the engine stops for the install. The build is the zip of 3b's release run, installed with `engine-task.ps1 -Zip -Sha256`. The engine there starts through the earlier task.

- [ ] **Step 1: The start.** The engine starts the app by itself. Measured from the engine's log line to `hello`, and until a second start is turned away: **at most 5 s; the engine starts a second one after 10** (EP-R10). If it is more, stop and find out why. The app has raised rights, only the icon shows, exactly one runs.
- [ ] **Step 2: Losing the engine.** `lazymkvctl stop`: the page says not running, and nothing starts. "Start lazymkv": it is back within 30 s. The engine's process ended by hand, with no disc in work: not running after 30 s, nothing starts by itself, and the button brings it back.
- [ ] **Step 3: One disc of the owner's choice,** from "Put a disc in" to its ticket. The owner looks; I compare each state with `lazymkvctl watch`. If it is held, "Answer" opens the sheet.
- [ ] **Step 4: Messages.** Two messages for different jobs close together: does `NIN_BALLOONSHOW` come, and does a click on the older one lead to its job (SP-R28)?
- [ ] **Step 5: By hand** (13.3, for this page): Narrator reads a state that changes, once and without the percentage; keyboard alone; a contrast theme; text at 200%.
- [ ] **Step 6: Measure** as in the first trial: the window open during a copy (at most 5% of the processor), closed (0.5%), memory (120 MB), 600 s each.
- [ ] **Step 7: Ask** whether the build stays installed. Write the results into the notes, commit, mark ready. The merge is asked for by name.

## What this plan leaves to others

| What | To |
|---|---|
| A test message in Windows' own form (step 5 of the set-up); asking for a folder's row after it was saved | pull request 4 |
| "Set-up" in the bar, the button to a check's step, "Finish the set-up first" with its open step, what to keep in the app | pull request 4 |
| "Answer" and a message about a question lead to the review page; the sheet's texts say "movie" | the review page |
| The Help page, the reason of a failure in full | pull request 5 |
| The two times | the keep choices, plan 5; it then takes SP-R16's reading out |
| The watcher that starts a dead engine again (IO-3), its message `engine_restarted`, the event that asks the app to close | the installer's own list of pull requests |
| Both tasks for real, the earlier one removed, the program closed before its file is replaced | the installer |
| A light look of our own (TO-3) | after the volunteers |
