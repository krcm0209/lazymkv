# Phase 5a: the engine's part for the desktop app

These are the notes of the desktop app's second pull request, first half, "the connection",
krcm0209/lazymkv#118. The [design](../superpowers/specs/2026-12-27-tray-app-design.md) is "the design", the
[plan](../superpowers/plans/2026-12-28-tray-app-engine.md) is "the plan". The owner approved the plan on 2026-12-28.

The engine now tells a connected program what the desktop app has to show, and starts the app and keeps it running.
The app itself does not talk to the engine yet, and no release carries it.

The second half, "the checks", adds its part to this file later.

## What the engine sends and answers

The protocol's version stays 1. Fields were added; none was renamed, moved or taken away.

| What | What it holds now |
|---|---|
| `snapshot` | as before, and two new keys: `engine` (`version`, `started_unix`) and `drives`, every optical drive with `drive`, `name`, `state` (`empty`, `reading`, `disc`) and `label`. `keep_open` and `discs_waiting` come from the [questions on what to keep](what-to-keep.md) |
| a job's summary | `filed_unix`, when it was filed, or `null`. `sentence`, the text of the message about a job that waits, is held or failed; `null` in every other state |
| `overview` | new: the snapshot without its jobs, so with `keep_open` and `discs_waiting`. It is sent when something in it changed, at most once a second. A new client and a stop do not wait for the second. No second `snapshot` comes on a connection |
| `notice` | new: the object that the webhooks get, sent to every client for each notification, whatever the settings say |
| `progress` | `overall`, how far the whole disc is. It is there while a title is ripped or a disc is copied and the sizes are known |
| `stopping` | new: `reason` is `stop`, `restart` or `update`. It is the last line before a connection ends because the engine stops. A client that connects while the engine stops gets this line alone, with the same `reason`, and then the end; its requests are not read. In the last moment before the pipe closes, the end can still come without the line. Windows ending the engine at sign-out sends none |
| `shutdown` | takes an optional `reason`. `lazymkvctl stop --for restart` or `--for update` sets it |
| `hello` | new: `client` and `version`. The reply holds the engine's `version` and `started_unix`. A client that says `app` is taken for the desktop app |
| `ui_quit` | accepted from a client that said `hello` as the app: the engine does not start the app again. From any other client: `ui_quit is for the desktop app, after its hello` |

A drive's name is the one in MakeMKV's last listing, without a serial number at its end. Before the first listing it is
`null`. An edit of `settings.json` by hand is seen at the next change or connection.

**A disc that waits.** A disc for which no job starts stands in `discs_waiting` with its drive, its label and the reason
as a sentence. Its drive shows `disc` with the label, not `reading`, since the engine has read it. Once the reason is
settled by a change of the settings, the disc leaves the list in the same `overview` that shows the change. If it then
waits for something else, it comes back with that reason. The one message about a disc that waits for the answers is a
`notice` like the others, with a drive and no job.

**Channel switches.** The new setting `messages` has `windows`, `home_assistant` and `webhook`, all on. A webhook that
is off is not called, keeps its address, and passes its row of the self-test with `switched off; it sends nothing`.
The engine shows no Windows message itself; the app will, while `messages.windows` is on. An older engine does not
read a `settings.json` that has this key. A `lazymkvctl` from before this change cannot run `keep` against this engine:
it says that the engine's snapshot is not one it reads, and ends with exit code 4. Both are installed together.

**The app.** Only an engine that runs with `--no-window` starts it, and only if `lazymkv.exe` is beside the engine. It
looks at once and then as follows:

- An app runs that has not said `hello`: look again after 10 seconds. None runs: start one.
- The second look in a row that finds such an app writes one line to `engine.log`, once in the engine's run:
  `the desktop app runs, but it has not reported to the engine`. A start that is still under way does not count. The
  line can also come for an app that did say `hello`, when its connection ended while its process stays.
- A connected app went away: look after 2 seconds.
- After the first app the engine makes at most 3 starts in 10 minutes. Then one line goes to `engine.log`, and nothing
  more is started until the engine's next start. The first app is the one that the engine started, or one found open
  that has said `hello`. An app found open that never said `hello` and then ends does not count: it gets four starts.
- After `ui_quit` nothing is started. If the user opens the app again and it says `hello`, it is watched again.

**A refused start.** If a start fails after the data folder was found safe, the engine writes the time, its version and
the reason to `start-refused.json` there. The next start that succeeds removes the file. When no engine answers,
`lazymkvctl` adds the reason as a second line. The exit code is as before. It looks only in the default data folder, so
after a refused start with `--data` it shows no second line.

## What GitHub's Windows machine showed

The run on `1c1728f0` (2026-12-28) was green. Stand-ins played the engine and the app.

- The app starts at normal priority, also from a program below normal, with a clean environment.
- It takes over no handle of the program that starts it, and it outlives that program.
- A task, like the engine's, could start its program again while the app that the last run had started still ran. So
  nothing more is needed to keep the app apart from the task.

The Windows tests of the code written after that run are not covered by these lines.

## What no test shows

- A real `lazymkv.exe` started by the engine.
- A real drive's state. It takes a PC with an optical drive.
- Whether the app takes over the low memory and disk priority of the engine's task.
- What happens to the app when somebody ends the engine's task by hand.

## Rulings

### The plan's rulings

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| EP-R1 | The overview is one struct inside the snapshot, so the two cannot differ. | One struct is taken apart again. |
| EP-R2 | A change sets a mark, and the overview is built when it is due, since building it reads the settings and the secrets. | A forgotten place shows up late, at the next change or connection. |
| EP-R3 | The engine's main loop waits with a time limit in place of a timer thread. | None seen. |
| EP-R4 | The drives come from Windows, their names from MakeMKV. | A longer name on the status page. |
| EP-R5 | `reading` ends with the engine's own read of the disc. A disc that could not be read shows as `disc` without a label. | None: the failure has its own message. |
| EP-R6 | `overall` counts the bytes of the planned titles, and a title that is ripped again counts once. | A percentage that falls back when a title is ripped again, and then climbs a second time. |
| EP-R7 | `notice` is always sent, since only the app shows Windows messages. | A program that ignores the setting shows a message. |
| EP-R8 | `stopping` is sent on every way out that the engine chooses, so the app knows a stop from a crash. | – |
| EP-R9 | `hello` is believed, and no process is watched: only this user's programs with raised rights reach the pipe. The end of the connection is the end of the app. | An app that hangs is not noticed. |
| EP-R10 | The engine sees a running app by the app's own mutex, and never starts a second one. | – |
| EP-R11 | After `ui_quit` nothing is started until the engine's next start. So an update brings the icon back. The exception: an app that the user opens again is watched again. | A closed icon returns after an update. |
| EP-R12 | The app starts outside the engine's Job Objects, at normal priority, with a clean environment, and only from a folder that no ordinary program can change. | – |
| EP-R13 | The reason of a refused start is written only into a data folder that is known to be safe. | For the earlier refusals the app has no reason to show. |

### The rulings made while it was built

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| EP-E1 | The line about giving up names no number, since an app that was already open and has said `hello` is started only 3 times. | Nothing. |
| EP-E2 | A Windows test is first seen to fail by a type check for Windows on the Mac, since each push costs a whole CI run. | A failure with another cause than the compiler's is seen only in CI. |
| EP-E3 | The test package is `fake-tools`, not the name that the plan had. | Nothing. |
| EP-E4 | An overview that is still owed goes out before a stop, and `stopping` after it, so the last word is the last. | Nothing. |
| EP-E5 | While `settings.json` cannot be read, every channel is on, like every setting at its default. The engine rips nothing then, and the user should hear of trouble. | A message goes to a channel that was switched off, at the user's own address. |
| EP-E6 | A program whose command still runs at a stop gets `stopping` too. | Nothing. |
| EP-E7 | The app is started with `CreateProcessW` and no inherited handles, since std's `Command` always hands them on. The app gets no streams. | Nothing. |
| EP-E8 | If the engine may not look at the app's mutex, it takes it that no app runs, since the real app lets it look. | Four useless starts (the first and three more), then one log line. |
| EP-E9 | A failed start gives the bare reason, and the log line says that the app was not started. | Nothing. |
| EP-E10 | Giving up lasts until the engine's next start, also if the user opens the app later. | That app is not started again after a crash. |
| EP-E11 | A start that is under way counts as an app that runs. | Nothing: without it a slow start gets a second app. |
| EP-E12 | The thread that starts the app writes its own line to `engine.log`, since a stop would lose it. | Nothing. |
| EP-E13 | A start that is refused before the folder check leaves an older reason in place. `lazymkvctl` shows it with its time. | An old reason stands beside a new refusal. |
| EP-E14 | A program that hears `stopping` with a reason it does not know takes it as `stop`: versions differ during an update, and a stop on purpose must not look like a crash. A `shutdown` with an unknown reason is still refused. | A later fourth reason shows as a plain stop. |
| EP-E15 | A drive's state gets no such word, since the app reads the engine's version before the rest. | Nothing while the versions are compared first. |
| EP-E16 | A disc that starts or stops waiting, and a change of the open questions, go out as `overview`. The second `snapshot` of KP3-R7 is gone: no command of `lazymkvctl` needs it, and one change should not come twice. `lazymkvctl watch` prints every line, so it now shows the `overview` there. | A program that reads only `snapshot` hears of it when it connects again. |
| EP-E17 | A change of the settings takes every disc off the list whose reason it settles, not only those that waited for the answers. Else the `overview` would show the finished set-up beside a disc that waits for it. | A disc that also waits for something else is off the list until the engine has read it again. |

## What pull request 3 takes

From the plan:

- The app says `hello` and sends `ui_quit`.
- It compares the versions, ends itself at `stopping` with `update`, reads `start-refused.json`, and shows `notice`
  while `messages.windows` is on.
- `lazymkv.exe` goes into the release, `packaging/release/tree.ps1` and `scripts/engine-task.ps1`.
- The first real start of the app by the engine is looked at on the owner's PC.
- A test of Windows' own message. The plain sentence for a disc that waits, is held or failed is in its job's summary
  (`sentence`), and `test_message` tests the webhooks.

And what the app has to know:

- `notice` comes a moment before the `job_update` of the same change.
- It reads `engine.version` first (`core::ipc::engine_version`), since the rest of another version's line may not fit.
- `start-refused.json` can be older than the last refusal (EP-E13). Its `time` says which start it speaks of.
- An engine started with `--data` writes that file into its own folder. A program that looks in the default data folder
  does not find it.
- After the engine gave up starting the app, that holds until the engine's next start.
- `overall` can fall back or be missing within one disc. It falls when a title is ripped again, by that title's share.
  It also falls when a title cannot be read and the next one starts, and it ends short of 1 while a title is unread
  (PU-5, [One unreadable title](unreadable-title.md)).
  A whole-disc copy that cannot be used is followed by a rip that starts near 0, and taking titles out of a good copy
  has no `overall`.
- For a disc that waits and is already in the drive when the engine starts, the message goes out before the engine
  accepts a program. The app never gets that `notice`; it sees the disc only in `discs_waiting` of the snapshot.
- The message about a disc that waits for the answers ends with `Answer with: lazymkvctl keep ask`. The app
  gets that text as `notice`.
- An app that needs more than 10 seconds from its start until it holds its mutex is started again, so the first real
  start is to be timed.
