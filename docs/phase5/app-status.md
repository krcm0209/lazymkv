# Phase 5a: the desktop app's status page

These are the notes of the desktop app's third pull request, which came in two halves: 3a, krcm0209/lazymkv#143, and
3b, krcm0209/lazymkv#157. The design is `docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), the plan
`docs/superpowers/plans/2026-12-29-tray-app-status.md` ("the plan"). The owner approved the plan on 2026-12-29.

A "ruling" is a decision with its reason and its cost if it is wrong. The plan's own are SP-R1 to SP-R33, those made
while it was built and after its reviews SP-E1 to SP-E115. Both are in [tables below](#rulings).

## What the two halves deliver

The app talks to the engine, and shows what lazymkv is doing. All of its sentences are in
[one list](app-status-words.md).

3a brought the status page:

- A sign says what matters most: which disc is in work, that a disc can come out, that something waits, or that
  lazymkv does not run.
- Beside it stand the share that is copied, when the disc comes out and when the movie is in the library.
- Cards below hold the four steps of the disc in work (without one, the last check), what waits for you, and what was
  added today.
- Buttons go on with a waiting disc, stop a copy, delete a failed copy, copy a disc once more, check again, and start
  or restart lazymkv. Before it stops or deletes, lazymkv asks.
- "Answer" opens the questions. Since the [review page](app-review.md) a movie's questions stand on a page of the app.
  Those about a show, and the one on what to keep, open in a console window, as `lazymkvctl review` and `lazymkvctl keep
  ask` show them.
- A screen reader is told once of a new state, of a disc or a question that comes to wait for you, and of a check of
  yours that ended. It is never told the percentage by itself.
- There is a scrollbar, and the app remembers its own zoom.

3b brought the rest of the pull request:

- [The icon beside the clock](#the-icon) says what lazymkv is doing.
- [Windows shows a message](#windows-messages) when something happens to a disc. A click on it opens the page at that
  disc.
- The page says whose disc waits for its turn, shows a new question on what to keep that came with an update, and says
  of an answered disc that it goes on.
- What the engine says to the app has no command, and says "movie" everywhere.
- The release zip carries the app as `bin\lazymkv.exe`, with the licences of its fonts and the notices of its crates in
  `licenses`.

## How it fits together

`crates/app-model` decides everything, without a window and without a Windows call. `crates/ui` draws and carries out
what it is told.

| In `app-model` | What it does |
|---|---|
| `Linker` | the connection as a machine: what follows from an event at a given time (SP-R1) |
| `Pipe` | the threads that open, read and write the engine's pipe |
| `Incoming` | reads one line of the engine |
| `Picture` | holds what the engine told |
| `status` | makes the whole page, one plain value, from the connection, the picture and the presses that wait. Its `Shown` holds the page of a window, and says from the page that was drawn last and the one that is drawn now what a screen reader is told |
| `tray_view` | makes the icon's picture, tooltip and menu from the connection and the picture, with the page's own functions |
| `Asks` | what a press on a button does: a request, a question first, or a program to open |
| `Messages` | makes Windows' messages from what the engine tells, and says when each one is due (SP-R26) |
| `Session` | holds `Linker`, `Picture`, `Asks` and `Messages`, takes each event and says what `ui` has to do (SP-E46) |
| `Shell` | decides about the window and the icon ([its notes](app-shell.md)), and keeps the job of a clicked message until there is a window |

| In `ui` | What it does |
|---|---|
| `parts/` | the sign, digits, bulbs, steps, entries, tickets, buttons, scrollbar |
| `page.rs` | draws the page's value, keeps the focus and what is in view |
| `app.rs` | one channel for all that happens, and carries out the session's commands |
| `threads.rs` | Windows' boxes, Task Scheduler and the console window, each on a thread of its own |

**A message from the engine.** A thread of `Pipe` reads the line and `Incoming` reads its meaning. It goes through the
app's channel to `Session`. `Linker` takes what concerns the connection, and `Picture` takes the rest while the app is
connected. `status` then makes the page anew, and it is drawn only when it differs from the last one.

**A press.** The button's press goes through the same channel. `Session` takes it only while a page made at that moment
still has the button. A press about the connection goes to `Linker`, any other to `Asks`. `Asks` gives a request for
the pipe, a question for a box of Windows, or a program to open. The engine's answer, or the box's, comes back through
the channel. Until then the button does nothing more.

### The icon

`tray_view` in `icon.rs` gives the whole icon as one plain value. The app asks for it after everything that happens,
also while the window is closed, and tells Windows only when it differs from the last one. The first row that fits
counts:

| Icon | When | Tooltip |
|---|---|---|
| Cannot work | the app is not connected, unless it looks for lazymkv or lazymkv starts or is being updated | "Cannot work: open to see why" |
| Needs you | an entry of "Waiting for you" is for a person | the disc in work, if there is one, then "Needs you:" with the title of the first such entry |
| Working | the page counts a disc as in work: it is read or copied, or lazymkv works on its copy | its title with the percentage, or with what happens with it |
| Cannot work | the set-up is not finished, so no disc starts (SP-E90) | as above |
| Ready | else | "Ready for a disc", or the disc that the sign tells of and its state |

**What is for a person.** `waiting.rs` makes the entries of the card, and says of each whether it needs somebody. So the
icon calls for nothing that is not on the page. These stand in the card and do not call:

- a job that waits for the network folder, the internet or the databases, which come back by themselves;
- a failed job that waits for its turn after "Try again" (SP-E68);
- a disc whose question was answered, until lazymkv goes on with it (SP-E85);
- an earlier try of a disc, one that failed or was stopped before a newer copy of the same disc began (SP-E103);
- the new question on what to keep (SP-E82);
- a disc that lazymkv does not copy, once it is out of its drive, and a disc that was copied before, until "Copy it
  again" is pressed (SP-E91). Such an entry stays until the next disc comes into that drive, and nothing has to be done
  about it.

A disc that has to be taken out by hand can be the one in work too. Then only "Needs you" tells of it. When something
else has waited longer, "Needs you" names that. The first line then says of this disc "The drive did not let it go", but
only while it is the first in work. A disc that another drive reads or copies comes before it, and so does a copy with
newer work.

**The room.** Windows takes 127 UTF-16 units for a tooltip. Only titles are cut, never what is said of them. Two long
ones share the room, and a short one leaves the other what it does not need. In the menu a title has at most 60 units.

**The menu** begins with the disc in work and, while it is copied, when the disc comes out.

### Windows' messages

The engine sends each of its notifications to the app too, as `notice`. `Messages` in `messages.rs` makes Windows'
messages from them:

- **Which:** all, but `resumed` only in one case. When what a job waited for is there again, nobody has to do anything,
  unless the job needs its disc and that is in no drive: then "I can go on. Put the disc in again." is shown (SP-E95).
  The app reads that from the job as it knows it when the notice comes. Messages are shown only while the app is
  connected and the user's switch `messages.windows` is on at that moment.
- **What it says:** the title is `about` and the text is `said` of [the message in its
  parts](app-engine.md#a-message-in-its-parts). So there is no command, no path and no job number in it. Windows takes
  63 and 255 UTF-16 units; what is longer is cut after a word and ends in "…".
- **When:** five seconds after the notice. Another one about the same job within that time joins it, and a text that is
  equal is said once. Messages about no job are never joined (SP-E83).
- **What takes one back:** a `resumed` within the five seconds, shown or not, takes back the text that the job waits,
  and the end of the app takes back all. An answer within that time takes back the question, as soon as the engine says
  that it has the answer or that the job goes on (SP-E100). The other texts about the job are still shown. A lost
  connection takes back none, since what the engine said stays true. When the app is connected again within that time,
  it takes back each question and each wait that is over by then.

**A click** opens the window or brings it to the front. Since the review page it opens the questions of that job, if it
asks something at that moment ([RP-E60](app-review.md)). Else it leads to what the page has of the job: its entry in
"Waiting for you", or the entry of its disc, else its ticket, else the page from its top. When there is no window yet,
`Shell` keeps the job until the window is there. A message about no job only opens the window.

**Which message was clicked** Windows does not say. It says when one comes on the screen (`NIN_BALLOONSHOW`), but not
which one either. So `MessageTags` in `platform` keeps the jobs of the messages that Windows took, in their order, and a
message that comes on the screen is the oldest of them. A click means the last one that came on. Without a word from
Windows it means the last one that Windows took (SP-R28). Of a message that it does not show, as when its own switch
for messages is off or somebody plays a game, Windows most likely says nothing. So a job counts for at most five
minutes, the longest time that Windows leaves a message on the screen, and at most 20 wait (SP-E94).

**With no app there,** the engine keeps three of its messages: `engine_restarted`, `new_version` and `new_question`
([notes](app-engine.md#what-the-engine-sends-and-answers)). The first app of the engine's own version that says `hello`
gets them (SP-E93, SP-E96).

### What it writes

The folder `lazymkv-app` now holds `app.log`, `app.previous.log`, `app-closed-once` and `app-zoom`. The log gets a line
when the connection changes: `connected`, `lost`, `not running`, `other version`. No text of a message is written down.

## What CI runs, and what it showed

The jobs are those of [the shell's notes](app-shell.md#what-ci-runs-and-what-it-measured). `ci.yml` tests
`app-model` and `platform` on Linux and Windows; a pull request's run has no macOS job ([docs/ci.md](../ci.md)).
`app.yml` builds and tests `crates/ui` on Windows, keeps pictures of the states, and starts the trial program and, for
a short time, the shipped one. In the release's trial run a real engine starts the shipped one (SP-E104). CI runs
neither clippy nor rustfmt.

The runs of 3a:

| Commit | What came of it |
|---|---|
| `163a0295` | The first run of the pull request: 23 checks passed, 1 skipped. 8016 tests on Linux; 1083 (engine) and 7160 (the rest) on Windows; 102 of the app, plain and `demo` together |
| `4d76db2f` | 19 checks passed, 1 skipped, with the parts of the page proven on Windows |
| `b2e5b3ec` | The first drawn page. Two tests of the app failed and were fixed. 63 pictures |
| `c9e8780a` | Every check passed. The app's tests: 86 plain and 92 with `demo` |
| `d808139b` | The app's job passed, with the page connected to the engine: 91 tests plain and 98 with `demo` |
| `a51b04c4` | Every check passed, with the changes after the last review and with the engine's watcher from `main`. 8315 tests on Linux; 1153 (engine) and 7406 (the rest) on Windows; the app's tests: 92 plain and 99 with `demo` |
| `3c3dbe7d` | Every check passed, with extras from `main` (krcm0209/lazymkv#151). 8544 tests on Linux; 1235 (engine) and 7551 (the rest) on Windows; the app's tests as before |

For the extras the app got one message and one field. After that `main` came in once more, with the notice about a new
version (krcm0209/lazymkv#152), and the app got one more of each. Nothing else in the code changed.

The runs of 3b:

| Commit | What came of it |
|---|---|
| `8ce11035` | The app's job passed, with the engine's part. One job on Windows failed: two tests of the list of words did not read its Windows line ends |
| `29ed1455` | Every check passed |
| `41ca3458` | Every check passed, on Linux and Windows |
| `881a9442` | The first release package with the app in it. One test of the engine failed on Windows: it held one of two right orders of an eject for the only one. The package's trial run counted no app and did not judge it |
| `ec9343ad` | Every check passed, with the changes after the last review and with `main` as of krcm0209/lazymkv#161. The package's trial run: a real engine started the shipped app, and the app said hello. 8943 tests on Linux; 1290 (engine) and 7899 (the rest) on Windows; the app's tests: 95 plain and 103 with `demo`. 76 pictures |
| `56bf564d` | Every check passed, with `main` as of krcm0209/lazymkv#153. 9068 tests on Linux; 1293 (engine) and 8062 (the rest) on Windows. This build was tried on the owner's PC ([Task 15](#task-15-the-first-try-on-a-real-pc)) |
| `2525cd40` | Every check passed, with the three changes after that try. 9082 tests on Linux; 1294 (engine) and 8075 (the rest) on Windows; the app's tests: 96 plain and 103 with `demo` |

The pictures of 3a show every made-up state, some also at 320 pixels, at 200% text and in a contrast theme. They were
looked through at `b2e5b3ec`, from which SP-E53 to E55 came. At `d808139b` all states were looked at again, by the final
review and by the session that built the page, and nothing was wrong with a drawing. The run of `a51b04c4` drew one new
state and two that changed; the others are the same to the last pixel. The states that 3b added or changed were looked
through at `881a9442`, with the contrast theme, 200% text and 320 pixels, and the three that changed after it at
`ec9343ad`. One reason of the engine had no full stop; nothing was wrong with a drawing. No picture shows "Next: ..." or
"lazymkv tries this one again ...".

The design has drawings of three states only: a disc that is copied, no disc, and lazymkv that does not run. The page
matches those but for two things. The title in the card "The disc in the drive" is not bold, and the bar has no "Set-up"
yet (SP-R20). The other states have no drawing to compare with. The runner's screen gives at most 1028 by 749 pixels, so
no picture shows a window of 1280.

## Rulings

### The owner's decisions

| Date | Decision |
|---|---|
| 2026-12-29 | The plan with its seven recommended answers: two pull requests; "Answer" opens the text sheet until the review page exists; both times' rows say "no estimate yet" until the engine tells them; "movie" in the older messages with 3b; one line in each lock file for `serde_json`; Windows' own box for an account that is not an administrator; one draft pull request for each half |
| 2026-12-29 | "Delete this copy" is the word for discard (given for the review page's design; SP-R33 and SP-E8) |
| 2026-12-30 | The new sentences on the page are right as they stand (the design, TO-6) |
| 2026-12-30 | The new and changed sentences of 3b, on the icon, in Windows' messages and on the page, are right as they stand (TO-6) |

### The plan's rulings

The owner approved the plan with these. SP-R25, R26 and R28 came with 3b. A dash means that no cost was named.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SP-R1 | The connection's decisions are a machine without threads, the threads are apart from it. So each row of the design's table 7.3 is a test without a wait. | Two files in place of one. |
| SP-R2 | While nothing answers, the app looks every second for 30 s after a start or a loss, then every 5 s. A pipe that sends no readable first message within 10 s counts as refused. SP-E69 makes this 30 s. | One failed call every 5 s. |
| SP-R3 | A start is asked for again every 5 s for 30 s, since Task Scheduler ignores a start while the old engine still ends. | – |
| SP-R4 | The earlier task `lazymkv-engine` is run when the new one is not there, or "Start lazymkv" would offer to make new tasks. | None. The installer removes the earlier task. With only the earlier task there, the app offers "Repair" since the installer's pull request 5 (IN-E2). |
| SP-R5 | After a stop on purpose nothing starts. After a restart the app waits 30 s. For an update it says so for 3 s and ends, and the new engine starts the new app. | – |
| SP-R6 | "Restart lazymkv" restarts the older of engine and app. A refusal while a disc is in work is asked again every 60 s. If nothing helps, the page says to restart the PC. | One press more. |
| SP-R7 | An engine that names no version counts as another one. | – |
| SP-R8 | Why a start failed is shown only when the engine wrote it after the app's own request, or after the loss. Since 2026-12-30 also when the app itself finds that the engine would refuse the data folder ([notes](app-engine.md)). | No reason is shown. |
| SP-R9 | An account that is not an administrator is told in Windows' own box, not on a page. Such an app has no icon and nothing to connect to. | One more state and a start without raised rights. |
| SP-R10 | One value holds the whole page. It is drawn only when it changes, and tests, trial and pictures use the same made-up ones. | – |
| SP-R11 | The order on the sign: not connected; set-up; a disc in work; a disc that needs a hand, was copied before or could not be copied; work that goes on without its disc; waiting; a disc with which nothing happens; no disc. A disc that was not copied keeps the sign for 10 minutes after it left. | One number. |
| SP-R12 | "The disc is out" shows only for a disc whose copy the app saw end. No program can know that an open drive was emptied. | An app that starts in the middle does not say it. |
| SP-R13 | "Copied before" is remembered by the app, since the engine only says it once. | An app that was not running does not know. |
| SP-R14 | A step comes from the job's state, and from the running action when the engine names one. | – |
| SP-R15 | The percentage is the engine's, also when it falls. 40 bulbs, 20 below 980 px, 10 below 640. Nothing is animated. | – |
| SP-R16 | The two times were to be read beside the types of `core`. SP-E57 replaced this: they are read from the engine's own fields. | – |
| SP-R17 | Minutes in a sentence are rounded to 5, below 5 "in a few minutes". | – |
| SP-R18 | "Free space" is the smallest of the three folders' free space, since any of them stops a disc. | – |
| SP-R19 | The last check has four lines, and a fifth, "Parts of lazymkv", only when it has a problem. | – |
| SP-R20 | Until the set-up exists, a failed check gets "Check again", a disc that waits on what to keep gets "Answer", and "Finish the set-up first" has no button. | Three places that pull request 4 changes. |
| SP-R21 | The questions before "Stop this copy" and "Delete this copy" are Windows' own boxes. | A box in our look, later. |
| SP-R22 | The questions open as `lazymkvctl` in a console window of its own, which waits for a key at its end. Since the review page that is so for a show and for what to keep. | – |
| SP-R23 | The app's zoom is remembered. | One file. |
| SP-R24 | A new state is said once, with title and state and never the percentage. Widened by SP-E74. | – |
| SP-R25 | The engine sends its messages in parts as well, beside the whole text ([notes](app-engine.md#a-message-in-its-parts)). A command to type is wrong beside a button, and cutting it out in the app would break with the next change of a word. | One optional key. |
| SP-R26 | A message waits five seconds before it is shown, and a second one for the same job joins it. None is shown for `resumed`, but for the one case of SP-E95. | Every message comes five seconds later. |
| SP-R27 | "Needs you" wins over "working" on the icon, and "cannot work" over both. The tooltip then has two lines: the disc in work, and what waits. | – |
| SP-R28 | Which message was clicked is told by `NIN_BALLOONSHOW` and a queue of tags. If Windows does not send it, the last one counts. Not tried on a real PC yet. | A click leads to another disc's entry. |
| SP-R29 | A disc is in work only while it is in its drive. A job without its disc waits, with no button. | – |
| SP-R30 | A button stands only where the engine takes it. | – |
| SP-R31 | Java never counts as a problem, since it stops nothing. | – |
| SP-R32 | The app starts an engine only when somebody presses the button, since the installer brings a watcher for the engine. | The watcher came with krcm0209/lazymkv#146. Once it gives up, a dead engine stays down until a press or a sign-in. |
| SP-R33 | "Delete this copy" is the word for discard. | – |

### The rulings made while it was built

The owner has not ruled on these, but for SP-E8, which records the owner's word.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SP-E1 | The presses of the connection can be put in order, as the set of waiting presses needs. | Nothing. |
| SP-E2 | The minutes while a disc is read count from when the app saw the drive begin, since the engine sends no time. | An app that starts in the middle counts from its own start. |
| SP-E3 | The app remembers that "Copy it again" was chosen. | One variant. |
| SP-E4 | The words of the steps and the check are with all others. | Nothing. |
| SP-E5 | One function writes a size, for the free space and the question before deleting. | Nothing. |
| SP-E6 | A sentence with parts has named places, so that the test over the list of words holds it. | Nothing. |
| SP-E7 | The app reads only the engine's two times, not its sentence on why there is none. | A less exact sentence. |
| SP-E8 | "Delete this copy". No "Answered" sentence until 3b (SP-E85), and no "Change something"; the window has Status and Help. | – |
| SP-E9 | A time that Windows gives no text for counts as unknown, so nothing on the page ends in an empty place. | Nothing. |
| SP-E10 | The connection's choices where the plan said nothing stand. Among them: an engine that still ends does not undo a start the user just asked for, and an answer of an engine with another protocol is still read. | – |
| SP-E11 | Once Task Scheduler took a start, a later request that fails ends nothing. Its reason is kept. | Up to 30 s more of "starting". |
| SP-E12 | One test on Windows shows that a start of a running task is no error. | Nothing. |
| SP-E13 | "Since" is when the app first heard of the job's present state. | After a start of the app it can be later than the truth. |
| SP-E14 | Replaced by SP-E80. Only another job that still needs its disc took a drive from a job. A disc's files are still worked on after it left. | One condition. |
| SP-E15 | A failure without a job is passed over while a job has its disc in that drive. Since SP-E80 the engine says whether one has. | Such a disc is told of only after that job. |
| SP-E16 | Replaced by SP-E80. Whose disc a drive holds was told by the job's last word, so one job claimed it. | Wrong for some seconds, or for minutes after an engine start. |
| SP-E17 | A verified copy shows 100% while the drive opens. | Nothing. |
| SP-E18 | The ten minutes of SP-R11 count from when the app saw that disc leave. | One field. |
| SP-E19 | Replaced by SP-E80. Once the app saw a drive begin to read, an older job could not claim that disc. | A disc that comes back while another is in work reads "Put the disc in again" until its turn. |
| SP-E20 | For 3b: the engine says whose disc is in a drive, and the guessing ends. 3a does not change `core`. Done on 2026-12-30, as SP-E80. | – |
| SP-E21 | A size is rounded down, as the check does. | 999.5 GB reads "999 GB". |
| SP-E22 | A step never goes back when a late action of the engine belongs to an earlier one. | An action that runs ahead shows the later step. |
| SP-E23 | The set-up is open until the engine says it was finished. | Nothing. |
| SP-E24 | The minutes while a disc is read count from the job's start when the app did not see the drive begin. Amended by SP-E31. | Some seconds. |
| SP-E25 | An expected time that is past counted as none. SP-E58 changes this. | – |
| SP-E26 | One rule says when a title is sure. | Nothing. |
| SP-E27 | A title with braces in it is never read as a place in a sentence. | Nothing. |
| SP-E28 | "The disc is out" also ends when the drive reads again. | A disc pushed back in loses the sentence. |
| SP-E29 | Ended by SP-E87. "Put the disc in again." went once the same disc had a younger job. | A younger job that the engine no longer sends brings it back. |
| SP-E30 | "You already have this one" goes when its job is deleted, and a failed job shows as failed. SP-E73 changes this. | – |
| SP-E31 | A job made more than 180 s after the drive began to read counts its minutes from its own start, since the disc waited. | A shorter wait counts in. |
| SP-E32 | A disc with a job comes before a drive that only reads, so a second drive does not take the percentage away. | The new disc shows only as "Also in work" at first. |
| SP-E33 | A failed disc leaves the sign once its drive reads another one. | The failed job is then only in the card. |
| SP-E34 | A question knows whether the disc is a show's, and speaks of episodes. | One argument. |
| SP-E35 | While a question is on the screen the button does not say that it waits, and a second press does nothing. | One set. |
| SP-E36 | A press about the connection goes to `Linker`, not to `Asks`. | Nothing. |
| SP-E37 | A refusal shows the engine's reason as it is, also with a job's number or a command in it. | An ugly sentence in a box. |
| SP-E38 | A press, and a Yes, count only while the page still has that button. So a late Yes cannot stop other work. | A late Yes does nothing. |
| SP-E39 | A question calls a disc without a title "your disc". | One text. |
| SP-E40 | When the movie is in the library already, the question says that it stays. | An older job the engine no longer sends brings the other sentence back. |
| SP-E41 | A question has a number, so an old box cannot answer a newer one. | – |
| SP-E42 | SP-E40 also while the disc's earlier job is worked on again. | If filing again fails, "stays" is untrue; the old file is kept among the older files. |
| SP-E43 | All bulbs are lit only at 100%, and one as soon as something is copied. | Nothing. |
| SP-E44 | An entry takes the focus only when the page leads there, not by a mouse press. A screen reader hears its title and what is said. | Nothing. |
| SP-E45 | The page and its connection were built and reviewed in two parts. | One review more. |
| SP-E46 | What follows from each event is in `Session`, in `app-model`, so it is tested on every system. | One file. |
| SP-E47 | The last check's rows look like the steps: name, word and mark. A ticket can have the focus. | Nothing. |
| SP-E48 | Between the two parts the real page only said that it was looking. It ended with the second. | – |
| SP-E49 | A sign, card, entry or ticket has the focus ring only after a key, but for the one the page led to. | Nothing. |
| SP-E50 | When a focused entry goes, the one in its place gets the focus, else the last one, else the card. | Nothing. |
| SP-E51 | When none of the cards is left, the sign gets the focus. | Nothing. |
| SP-E52 | Two entries with the same title are called by their season and episodes. | Two discs without a name stay equal. |
| SP-E53 | A button that waits looks like one that cannot be pressed. | Nothing. |
| SP-E54 | A time does not break between the number and AM or PM. | Nothing. |
| SP-E55 | A made-up state no longer has one movie in two places. | Nothing. |
| SP-E56 | A question names a disc as its entry does. | Nothing. |
| SP-E57 | The two times come from the engine's own fields, which it has since main `4c37cff4`. | Nothing. |
| SP-E58 | An expected time counts until it is five minutes past, since the engine sends a new one only then. | A time up to five minutes old. |
| SP-E59 | While a box still stands, the same question opens no second one. | The older box's second sentence can be out of date. |
| SP-E60 | Closing the icon told the engine only while connected. SP-E64 replaces this. | – |
| SP-E61 | While the app has let its names go to start the new one, it writes nothing. | – |
| SP-E62 | The trial program connects to nothing. | Nothing. |
| SP-E63 | The zoom is kept in the file `app-zoom` as its percentage. A file that does not read counts as none. | Nothing. |
| SP-E64 | Closing the icon tells the engine whenever the app has greeted it, also beside another version, and waits at most 2 s. | 2 s beside an engine that does not know the message. |
| SP-E65 | Only a zoom step can be kept. | Nothing. |
| SP-E66 | During those 2 s a second start brings no window. | The user starts lazymkv once more. |
| SP-E67 | "Try again" for the connection says "One moment…" until its look is answered and the next tick has come. "Restart lazymkv" says it while the engine has not answered, or while the app's own task is started. Else both took a press and showed nothing. | Nothing. |
| SP-E68 | "Try again" on a failed disc can only put it in line behind other work, and the engine does not tell that. The entry then says "lazymkv tries this one again when the work before it is done." in place of the button, until the job's state changes, a snapshot or a loss. | One more sentence. |
| SP-E69 | A pipe that opens and sends no snapshot counts as refused after 30 s, not 10 (SP-R2). The engine opens it before MakeMKV's first look at the drives, which took 5 to 12 s in 80 recorded starts. The page blamed another Windows user meanwhile. | An engine that hangs is told of 20 s later. |
| SP-E70 | The same "Answer" counts once in two seconds, since a double click would open two consoles with the same questions. Since the review page this holds only for what opens a console, a show's questions and those on what to keep, and counts from the moment in which it opens ([RP-E61](app-review.md)). | Nothing. |
| SP-E71 | The app hands on its right to come to the front before it starts its own task for "Restart lazymkv". Else the new window could open behind the others. | Nothing. Not tried on a real PC yet. |
| SP-E72 | A job that failed after its copy was done never takes the sign with "Could not be copied", and is in the card only. The copy is good, and the sign would send the user to clean the disc. | Nothing. |
| SP-E73 | "You already have this one" and "Done" show only when the disc's job is filed. For any other disc that was copied before, the line is "This one was copied before. The disc comes out." and the digits say "Out". One whose copy failed stays as in SP-E30. | One more sentence. |
| SP-E74 | A screen reader is also told once of a new entry in "Waiting for you" and of a check of the user's that ended. Not at the first page of a connection, and not of a disc that the sign's new line names already. Since 3b the page is compared with the one that was drawn last, so two changes before the window draws are said together. | Nothing. |
| SP-E75 | While a disc is in work, "Next: {title}" names each disc in another drive that waits for its turn, and one in the drive of a disc that is copied and gone, unless the sign tells of it. The engine lets such a disc wait without a message, and it looked refused. Since SP-E80 the engine says which these are, and a disc whose job is known has its title there. | Nothing. |
| SP-E76 | "Starting…" is gone, since the page changes at once and the word could never show. | Nothing. |
| SP-E77 | After an update the sign's line says what the card says: "lazymkv does the rest" once the restart was asked for, "Restart the PC to finish the update." when only that helps, else "Start it again to finish". | Nothing. |
| SP-E78 | 3b's engine work was built in three parts, each with its review: the messages in parts and "movie"; whose disc is in a drive; and what an update changed, with the news for a screen reader. | Nothing. |
| SP-E79 | A message about no disc has lazymkv's name as its title, and says its whole text without the command and the details, since a message of Windows needs a title. | One word. |
| SP-E80 | The engine says of each job whether its disc is in a drive or waits in line there, and of each drive whether its disc waits ([notes](app-engine.md#where-a-disc-is)). It replaces SP-E14, SP-E16, SP-E19 and the guess in SP-E75. A job whose disc waits in line asks for nothing. The app still notes by itself when a drive began to read and when a disc left, since the engine sends no times. | A mistake of the engine shows on the page at once. |
| SP-E81 | While an update's new question on what to keep is not answered, "Waiting for you" has a last entry for it: "What to keep", with what is new and "Answer". Whoever keeps everything has nothing to answer and gets no entry, since it would never go. "Other discs go on while this one waits." never stands because of it (SP-E89). | Who keeps everything and misses the one message reads it only in `lazymkvctl keep`. |
| SP-E82 | That entry does not make the icon say "Needs you", since no disc waits for it. | Nothing. |
| SP-E83 | Messages without a job are never joined with another, and a click on one only opens the window. Two texts that are equal are said once. The five seconds count from the first message of the job. | Two messages in a row. |
| SP-E84 | The release took the app without waiting for krcm0209/lazymkv#116, a draft that later work may make needless. | One merge by hand in the release's scripts. |
| SP-E85 | Done on 2026-12-30, once `main` had [the review's answers](review-answers.md) (krcm0209/lazymkv#154). From the moment in which the engine has an answer until it goes on with that disc, the disc's entry says "Answered. It goes on in a moment." and has no button and no details. The icon does not call for it, and a screen reader is told nothing of it. The app only shows the engine's `answered`, which is true too of a disc that the answer on another disc's folder set free. When the answer can't be saved, the question is back, and a screen reader is told that the disc waits. A filed disc that was answered again has only its ticket. | "In a moment" can be long ([what stays open](#what-stays-open)). |
| SP-E86 | 3b keeps the engine's refusals as they are (SP-E37). The review page's work gives them codes. | A refusal can still show a job's number. |
| SP-E87 | Of a failed copy the engine's own sentence asks for the disc, and only while that is in no drive. The page adds no line to it. SP-E103 ended its cost, that the entry of an old copy asked for the disc also while a new copy ran. | – |
| SP-E88 | A disc of which only the engine's `in_line` tells reads "This disc waits for its turn" on the sign, and "Nothing happens with this disc right now" is left for one of which nothing is known. The first kind comes before the second. | One more sentence. |
| SP-E89 | "Other discs go on while this one waits." is left out while "What to keep" stands in the card. That is the last entry, and "this one" has to be the disc. | With both, nobody reads that other discs go on. |
| SP-E90 | While the set-up is open and nothing waits for a person, the icon says "Cannot work: open to see why" and not "Ready", since no disc starts then. | The app's pull request 4, which builds the set-up, has to look at these words again. |
| SP-E91 | A disc that was copied before makes the icon "Needs you" only after "Copy it again" was pressed, when it has to be put in again. It has come out, its movie is in the library, and the button is an offer: the icon would call for weeks for nothing. A disc that lazymkv does not copy calls only while it is in its drive. | Whoever wants a second copy finds it on the page only. |
| SP-E92 | The plain sentence of a filed disc names no file and no folder: "It is in the library.", with extras "It is in the library, with 3 extras.", for a show "Season 2, episodes 1 to 4 are in the library." A message of Windows holds no path, and the page has the ticket. The whole text, for the webhooks and a phone, keeps the path. | It changes sentences that stood in the plan, so the owner read them again, and said yes. |
| SP-E93 | The engine keeps `new_question` for the first app that says `hello`, as it does `engine_restarted` and `new_version`, and drops it when the question was answered meanwhile. It tells it as it starts, before any app is there. | A client that is connected at that moment, such as `lazymkvctl watch`, does not get it. |
| SP-E94 | The job of a message that Windows took counts for five minutes while Windows does not say that the message came on the screen. After that a click means the last message given. A message that Windows left out would shift all later clicks. | A click can lead to another entry of the page. Nothing is pressed by it. |
| SP-E95 | `resumed` is shown in one case: the job needs its disc, and that is in no drive ("I can go on. Put the disc in again."). SP-R26 leaves it out because nobody has to do anything then, and here somebody has to. | One message more. |
| SP-E96 | The kept messages go to the first app that says `hello` with the engine's own version. An app of another version passes over them, and after an update by hand nobody would ever see them. | They wait until the app is started afresh. |
| SP-E97 | `lazymkvctl test-message` goes to the webhooks only, as before. The test of a message of Windows comes with the set-up (the app's pull request 4). | Nobody can try the switch without a disc. |
| SP-E98 | The release's trial run only prints whether the desktop app was started. Where an app runs already, the new one ends at once, and `app.yml` shows that the shipped program starts. SP-E104 changes this for a PC on which no app ran before. | – |
| SP-E99 | The app keeps its folder `lazymkv-app` in one place for each PC, also when the engine has another `--data`. The release's trial run removes it only when it was not there before. | A trial run on a PC with an installed app adds lines to its log. |
| SP-E100 | A question in a message of Windows that still waits for its five seconds is taken back when the engine tells of the answer, or that the job goes on. It would be untrue by the time it is shown. | If the answer then can't be saved, no message comes. The page and the icon ask again. |
| SP-E101 | "Other discs go on while this one waits." is left out when every held disc was answered, since the line belongs to a question. | Nothing. |
| SP-E102 | The card "Waiting for you" has no pink frame while every entry in it is an answered disc. Pink is the frame of what needs the user. With any other entry it keeps the frame, also with one that needs nobody, such as a job that waits for the network folder. | Nothing. |
| SP-E103 | An earlier try of a disc, a copy that failed or was stopped before a younger job of the same disc began, does not call for the user: the icon leaves it out, and so do the sign and what a screen reader is told by itself. Its entry stays with "Delete this copy" and says "This is an earlier try. The disc was put in again after it." The page itself advises to try the other drive, and the icon would else say "Needs you" for a disc that is in the library. | One more sentence. Who wants to know why the old copy failed finds the reason gone. |
| SP-E104 | Changes SP-E98. The release's trial run judges the start of the app where no `lazymkv.exe` ran before it, as on GitHub's runner: none within 30 s is a failure. Elsewhere it only prints. `release.yml` gives it a folder directly below `%ProgramFiles%`, since the engine starts no app from below a folder that an ordinary program could change (SH-R13). In the runner's temporary folder no app came. The run prints what `engine.log` says of the desktop app. Nothing else shows that the real engine starts the real app. | A run that fails because the runner was slow. |
| SP-E105 | The engine goes on refusing to start an app that an ordinary program could change (SH-R13), since the app gets raised rights. `engine-task.ps1` looks for that and says so: "the engine will not start the desktop app from here: an ordinary program could change {folder}". `-AcceptWritableBuild` does not silence it. | On a PC with such a folder the icon comes only when the user opens the app. |
| SP-E106 | A disc that was copied before and that the drive does not let go gets the message `eject_failed`, like one that was just copied. The page and the icon said that it comes out. | SP-E108. |
| SP-E107 | A folder check that failed after the engine's start stays until "Check again" or the engine's next start, also when discs are filed there meanwhile. Later work: a look after each filing is a change of the engine of its own. | The icon can say "Needs you" for a network folder that is back. |
| SP-E108 | "Take it out by hand" stands in the place of "Copy it again" for a disc that was copied before and stays in the drive. The offer comes back when the disc goes in again. | With a drive that never lets a disc go, only `lazymkvctl rip-again` copies it again. |
| SP-E109 | `engine-task.ps1` also counts a right that holds only for what is made in a folder, not for the folder itself. The engine asks Windows and does not. The script stays as it is, since the installer replaces it. The installer's pull request 5 deleted it. | The script says that the engine will not start the app from a folder, and the engine starts it. |
| SP-E110 | The percentage counts the copy alone. MakeMKV counts to the end while it looks for drives, and again while it opens the disc; the engine no longer passes that on. It knows both by MakeMKV's own numbers for them. Seen with the first real disc: 0%, 100%, 0%, 20%, 0%, and then the copy. | With a MakeMKV that uses other numbers the percentage jumps as before. |
| SP-E111 | While the disc is opened for a later title, the engine tells what is copied already: when that title begins, and to an app that connects then. | One more message for each title. |
| SP-E112 | An app that connects between two titles shows 0% until the disc is opened for the next one, 6 to 12 seconds in the recorded copies. | The page says for some seconds that the copy has just started. |
| SP-E113 | After a finished copy the page says "The disc is out", which stays true once the disc was taken. Nothing tells lazymkv of that with a slot drive or an open tray. "Take the disc out" stays for a disc that the drive did not let go. | Nothing asks the user to take the disc out but the open drive itself. |
| SP-E114 | With `keep_tuning_evidence` on, the engine counts the reading of the subtitles as still to come until the title's sound was measured, also where that reading is left out afterwards. So the page shows no time for the library before that. The setting is off unless somebody turns it on. Later work. | Whoever turns it on sees "No estimate yet" during the whole copy and longer. |
| SP-E115 | A message of Windows 11 is gone once it has left the screen: Windows no longer keeps the messages of an icon in its list of notifications, as Windows 10 did. The icon and the page go on saying what is needed. Messages that stay need another kind of message, which is work of its own. | Whoever is not at the PC misses the message. |

## What differs from the design

- The app never starts the engine by itself (SP-R32). The design has it try three times after 10 s. The app looks for
  30 s after a loss, then says that lazymkv is not running.
- An account that is not an administrator gets Windows' own box, not a page (SP-R9).
- "The disc is out" shows only for a copy that the app saw end (SP-R12).
- Minutes in a sentence are rounded to 5 (SP-R17).
- The sign's order is finer than the design's five cases (SP-R11).
- On the sign, a disc that waits says "Intermission" and "Waiting for" with a short word, and a failed one "Could not be
  copied". The engine's own sentence is in the card only.
- Until the set-up exists, the bar has no "Set-up" and "Finish the set-up first" names no step and has no button
  (SP-R20).
- Every message of Windows comes five seconds late (SP-R26). The design joins two messages for one job, and this is what
  it costs.
- There are messages the design does not name: that lazymkv stopped by itself, that it can't use a folder, that a new
  version is out, and what is new in what to keep. The engine keeps the first and the last two for an app that is not
  running, though the design has no message come later.

## What stays open

### What can go wrong

The page and its values:

- A disc that had to be taken out by hand stays on the page when the connection is lost, another disc takes its place
  meanwhile and nothing tells of that one.
- With a second client connected, the app's expected time can be almost ten minutes off until a new one is sent. It puts
  itself right.
- A drive that goes from empty to a disc without the app seeing it read keeps "The disc is out".
- "Take it out by hand" is lost when the engine starts again, and an app that starts later never has it. The engine says
  it once, as a message, and keeps nothing of it.
- A folder that could not be used after the engine's start goes on calling for the user when it is back, until "Check
  again" or the engine's next start (SP-E107).
- An app that starts in the middle of a copy shows 0% for about a second. Between two titles of a disc it is some
  seconds, until the disc is opened for the next one. From then on it shows what is copied.
- One refused look at the pipe can show "lazymkv can't be reached" for some seconds after a stop.
- A failed disc that is to be tried again keeps "lazymkv tries this one again ..." until the app connects anew, if the
  engine can't write that disc's record when its turn comes.
- A failed copy whose disc is put in again behind another one can ask for a disc that is in a drive already, until its
  turn. Then a new job begins. The entry stays, calls for nobody any more and says that it is an earlier try (SP-E103).
  Only a disc that could not be read goes on with its old job, and that entry goes at once.
- "Answered. It goes on in a moment." can stand for an hour during a long copy. It also stands for a disc that the
  answer on another disc's folder set free, which nobody answered ([RF-E8](review-answers.md)).
- An answer that waits can be corrected with `lazymkvctl review` only. The page has no button for it.
- A disc that waits for a TMDb key counts as one that goes on by itself, so the icon does not call for it. A failed
  check does.

Words and looks:

- A refusal can show the engine's text with a job's number or a command (SP-E37, SP-E86).
- "If it stops again" says to choose Help, which "shows what went wrong". The Help page does not do that yet. It has to
  before a release.
- A title with hyphens, or in Thai, can get smaller letters on the sign than it needs.
- Whoever used the mouse on "Status" and then scrolled jumps to the top when a zoom makes the bar one row or two.
- Windows may leave the sign "&" of a title out of the tooltip: its tooltips can take it for the mark of a shortcut, and
  Microsoft does not say what the taskbar does. It is passed on as it is, since writing it twice would show two where
  the taskbar takes it as a letter. In the menu it is always right.
- After an engine start, a disc whose copy is done and that came back in another drive is called "The disc that was in
  drive E" while it is in E.

Messages and the app:

- A click can lead to another disc than the message was about (SP-E94):
  - when Windows left out a message, without a word, less than five minutes before the one that was clicked;
  - when a message is clicked in Windows' list of notifications that is not the last one (Windows 10 only, SP-E115);
  - when that one is the last, but Windows only put it into its list and never said that it came on the screen, less
    than five minutes after another one did. The page then shows the disc of that other one.
- While the icon is not in the taskbar, as while Explorer starts again, only the last message is kept (SH-E6). Those
  about other discs are lost then, and only the page has the news.
- A message that comes within five seconds before the end of the app is not shown. The page has it at the next start.
- A message can be out of date: one up to five seconds after the engine is gone, one that waited for the icon, or one
  that Windows itself held back.
- `lazymkvctl test-message` goes to the webhooks only. The set-up of pull request 4 gets a test of Windows' messages
  (SP-E97).
- Closing the icon within a second of "Restart lazymkv" can leave the new app without the engine watching it.

### Task 15: the first try on a real PC

On 2026-12-30 the build of `56bf564d` ran on the owner's PC with Windows 11, with a real engine and one 4K disc.

| What | What came of it |
|---|---|
| The folder | An ordinary program could change `C:\lazymkv` (SP-E105). Its rights were set by hand, with the owner's yes |
| The engine starts the app | 5.4 s after its own start. The app said hello 0.13 s after it began |
| `lazymkvctl stop` | The app said at once that lazymkv is not running, and started nothing. After the next start it was connected again within 5 s |
| The engine ended by force | The app said that the connection was lost, the engine's watcher started a new one, and the app was connected again after 6.1 s |
| The page during a copy of 52 GB in 49 minutes | It followed the disc to the end, but the percentage jumped before the copy began (SP-E110). The time for the disc was 7 minutes too late at first, and 2 minutes before the end |
| The library | No time during the copy (SP-E114). After the sound was measured it said 17:00, later 16:55; the movie was there at 16:53 |
| The icon | It was there, and a click on it opened the window |
| Windows' messages | The one for the copied disc came on the screen while the window was open. It was gone before anybody clicked it, and was not in Windows' list (SP-E115) |
| Keyboard and text size | Tab, Enter, Ctrl + and Ctrl - work, by the owner's hand |
| Processor time | With the window closed 0.007% (limit 0.5%), with the window open during a copy 0.35% (limit 5%) |
| Memory | At most 32 MB (limit 120 MB) |

The owner's try led to three changes: the percentage (SP-E110 to SP-E112), "The disc comes out in about 5 minutes" in
place of "You can take the disc out ...", and "The disc is out" (SP-E113).

Not tried there:

- **The changed percentage with a real disc.** Its tests use the recorded lines of real copies.
- **A click on a message of Windows**, and with it whether Windows says that one came on the screen, whether it shows
  two for different discs one after the other or the second in place of the first, and whether a click on the older one
  leads to its disc (SP-R28).
- The boxes in front of the window, Task Scheduler's answers to "Start lazymkv" and "Repair", the console window with
  the questions (also from an app that restarted itself with raised rights), the restart after an update, closing the
  icon, and the zoom after a restart.
- Whether the window that "Restart lazymkv" starts comes to the front (SP-E71).
- Two lines in the icon's tooltip, a long title, one with "&", and the plain lines of the menu.
- **No screen reader has read the page**, and nobody has looked at it in a contrast theme on a real PC. What Narrator
  says after a click on a message whose disc has no entry on the page any more is not known either.

Not tested otherwise:

- "Restart lazymkv" with the app's task missing has no test of the part in `ui`.
- Titles in letters that are written from right to left are in no picture and no test.
- A long path in a disc's technical line is in no made-up state.
- The tests of the page use stand-in letters (SH-R12).

### What the next pull requests take

**Pull request 4, the set-up:** "Set-up" in the bar, the button to a check's step, the open step on the sign, what to
keep in the app, a button for a wrong setting, and a test of Windows' messages. On a fresh PC the icon's tooltip says
"Needs you: A setting" and not "Cannot work: open to see why", since the missing folder is an entry in "Waiting for you"
and an entry for a person comes first. The words have to fit the set-up (SP-E90).

**The review page:** done for a movie, by the review page's second pull request ([its notes](app-review.md)). Its third
one brings the questions about a show, and "Change something" on a ticket. The review sheet says "movie" since
krcm0209/lazymkv#154.

**The installer:** it removes the files of `lazymkv-app` by name, `app-zoom` among them. Done by `lazymkvctl setup undo`,
by the list `APP_FILES` in `core` ([the set-up's notes](tasks-and-setup.md)).

**Later work in the engine:**

- a job names its disc, so that two unnamed discs that wait can be told apart;
- `hello` and `ui_quit` are read under every protocol number, before that number ever changes. Else an engine of another
  protocol starts an app again that the user closed;
- "Restart when lazymkv is idle" asks again each minute. `shutdown` has a `wait` now, with which the engine would stop by
  itself after the running step; the page does not use it.
