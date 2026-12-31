# Phase 5a: the engine's part for the desktop app

These are the notes of the desktop app's second pull request, in two halves: "the connection", krcm0209/lazymkv#118,
and "the checks", krcm0209/lazymkv#128. The [design](../superpowers/specs/2026-12-27-tray-app-design.md) is "the
design", the [plan](../superpowers/plans/2026-12-28-tray-app-engine.md) is "the plan". The owner approved the plan on
2026-12-28.

The engine now tells a connected program what the desktop app has to show, and starts the app and keeps it running. Each
check of the self-test says its result in one word, with a plain sentence for it, and a value can be tried before it is
saved. The app itself did not talk to the engine yet, and no release carried it; [pull request 3](app-status.md) brought
both.

## What the engine sends and answers

The protocol's version stays 1. Fields were added; none was renamed, moved or taken away.

| What | What it holds now |
|---|---|
| `snapshot` | as before, and two new keys: `engine` (`version`, `started_unix`) and `drives`, every optical drive with `drive`, `name`, `state` (`empty`, `reading`, `disc`) and `label`. Since 2026-12-30 a drive can have `in_line` too ([below](#where-a-disc-is)). `keep_open` and `discs_waiting` come from the [questions on what to keep](what-to-keep.md). Since 2026-12-29 also `new_version`, the number of a newer lazymkv or `null` ([notes](version-notice.md)) |
| a job's summary | `filed_unix`, when it was filed, or `null`. `sentence`, the text of the message about a job that waits, is held or failed; `null` in every other state. Since 2026-12-30 `plain` beside it: the same message in its parts, left out in every other state ([below](#a-message-in-its-parts)). Since the same day `disc`, where the job's disc is ([below](#where-a-disc-is)) |
| `overview` | new: the snapshot without its jobs, so with `keep_open` and `discs_waiting`. It is sent when something in it changed, at most once a second. A new client and a stop do not wait for the second. No second `snapshot` comes on a connection |
| `notice` | new: the object that the webhooks get, sent to every client for each notification, whatever the settings say. Since 2026-12-30 with `plain`, the message in its parts ([below](#a-message-in-its-parts)). Only `engine_restarted`, and `new_version` and `new_question` while no app of the engine's own version is connected, go to the desktop app alone: to the first one that says `hello` with that version ([SP-E93 and SP-E96](app-status.md#rulings)) |
| `progress` | `overall`, how far the whole disc is. It is there while a title is ripped or a disc is copied and the sizes are known. Since 2026-12-30 nothing is sent while MakeMKV opens the disc for the first title. For a later one a `progress` with the `fraction` 0.0 comes when its rip begins, and to a client that connects during the opening right after its snapshot ([SP-E110 and SP-E111](app-status.md#rulings)) |
| `stopping` | new: `reason` is `stop`, `restart` or `update`. It is the last line before a connection ends because the engine stops. A client that connects while the engine stops gets this line alone, with the same `reason`, and then the end; its requests are not read. In the last moment before the pipe closes, the end can still come without the line. Windows ending the engine at sign-out sends none |
| `shutdown` | takes an optional `reason`. `lazymkvctl stop --for restart` or `--for update` sets it. Since 2026-12-29 also an optional `wait`, which `lazymkvctl stop --wait` sets: the engine stops once no step runs ([notes](stopping-and-coming-back.md)) |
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
The engine shows no Windows message itself; the app does, while `messages.windows` is on. An older engine does not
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

An engine that refuses the data folder itself leaves nothing in it. So the desktop app, after a start that failed or
when the engine is gone, first looks at the default data folder as the engine does. If the engine would refuse it, the
page shows that reason and what to do, and the file is not read (2026-12-30, `small-protections.md`).

### Where a disc is

Added 2026-12-30 (SP-E80 in [the notes on the status page](app-status.md)). Before, a client had to guess from the order
of the messages whose disc a drive holds.

| Field | What it says |
|---|---|
| `disc` of a job's summary | `in`: the job has its disc in a drive. `in_line`: its disc is in a drive and waits there for its turn, and the job goes on by itself. Left out while its disc is in no drive |
| `in_line` of a drive | `true` while the disc in it waits for its turn, with a job or without one. Left out else |

- A disc waits for its turn behind the disc in work. It can also wait for a check of MakeMKV, or because lazymkv is
  about to stop.
- The engine works on one disc at a time. A disc that has no job yet gets one when its turn comes, so until then only
  its drive tells of it. So it is with the disc of a failed copy: it gets a new job. Only one that could not be read goes
  on with its old job.
- While `disc` is `in_line`, `drive` of the summary is the drive in which the disc waits. That can be another one than
  before. The job's record has the new drive from its turn on.
- A job has `in` until the engine's own opening of the drive has ended, also when the drive reports the disc gone a
  moment before.
- `job_update` is sent when the place changes, also when nothing else of the job does. It goes out at once, and the
  `overview` with the drive up to a second later.
- After an engine start a disc whose copy is done can be in another drive than the one it was copied in. `drive` then
  names the drive that holds it, and the job's record keeps the old one.
- `plain` of a failed copy asks for the disc only while `disc` is left out. Two sentences are exceptions. After a read
  error it always says to clean the disc and put it in again, and for a drive of another region to put the disc in again
  after the change.

### A message in its parts

Added 2026-12-30 with the desktop app's status page. The text of a message has a command to type and technical details
in it. Beside a button both are in the way, so `notice`, the webhooks and a job's summary have the same message once
more, in `plain`:

| Key | What it holds | Example |
|---|---|---|
| `about` | the title. Without a sure one the disc's own name, or its drive. `lazymkv` in a message about no disc | `The Paper Lighthouse`, `The disc "PAPER LIGHTHOUSE"`, `The disc in drive E` |
| `said` | the sentence without `about`, a command, a path or the details. Its first letter is large, but for the name lazymkv | `Something went wrong, and this disc is not filed.` |
| `details` | the technical text after "Details:". Left out when there is none | the text of the tool that failed |

- `message` and `sentence` keep the whole text, letter for letter, but for one word: "movie" stands where "film" stood.
- Of `filed`, `said` leaves out the file or the folder, and how many files there are: `It is in the library, with 3
  extras.` Windows shows it in a corner of the screen, where a path tells nobody anything (SP-E92).
- Of `folders_closed`, `engine_restarted`, `new_version`, `new_question` and `test`, `said` is all of the text but its
  command and its details.
- `said` of a failed copy asks for the disc only while the disc is in no drive, with [two
  exceptions](#where-a-disc-is). The whole text always has a command that needs the disc.
- An engine from before this change sends no `plain`. A client then shows the whole text.
- [All sentences without their command](app-status-words.md#what-lazymkv-says-about-a-disc) are listed for the app.

## The checks

Everything here can be seen in `lazymkvctl`. A client that ignores the new keys works as before.

### New in the messages

| What | What it takes | What it answers | What it refuses |
|---|---|---|---|
| a row of the self-test | – | four new keys, always there, `null` when there is nothing to say: `code` (the result in one word, never `null`), `host` (the computer the row is about), `minimum` (the version asked for), `free_bytes` (the free room of a folder). `detail` and `ok` stay | – |
| `finished_unix` of the self-test | – | when the last whole self-test ended; `null` before the first one. A check of single rows, a cancelled one and the look after a start leave it as it is | – |
| `run_selftest` | nothing, `null` or `{"names": []}` for all rows; `{"names": ["tmdb_token"]}` for only these. The other rows stay as they were | `selftest_result` with all rows to every client, then `ok` with the same | `{}` or a misspelt key: ``the run_selftest payload does not fit: missing field `names` ``. An unknown row, and then nothing runs: `the self-test has no row "moon"` |
| `check_value` | `name` and `value`. The names are `staging_root`, `tuning_root`, `movies_root`, `tv_root`, `tmdb_token`, `ha_webhook_url`, `webhook_url` and `share:\\server\share`, whose value is the user name and the password on two lines | `ok` with one row, only to the client that asked | another name, which is not said again, since somebody may have put the value there: `no value of that name can be checked; the names are staging_root, tuning_root, movies_root, tv_root, tmdb_token, ha_webhook_url, webhook_url and share:\\server\share`. A value that is no text: `the check_value payload does not fit: the value is not a text`. A fault of lazymkv: `the check of tmdb_token failed inside lazymkv` |
| `make_folder` | `path`. It makes one folder, only if the one above it is there. One that is there already is fine | `ok` with the row `folder`, only to the client that asked | only a payload that does not fit: what is in the way of the folder is in the row |
| `secret_stored` | `name` of a secret that another program has stored itself, as the helper with ordinary rights will | `ok`; the next `overview` lists the secret as set | `moon is not a secret name (design part 9.4)`; `nothing is stored under the name tmdb_token`; for a webhook `webhook_url is stored, but the value must be an http or https URL with a host` |
| `folders_closed` | – | a new event for the webhooks and `notice`, with `folders`, such as `["movies_root", "tv_root"]`, and the message. `job_id`, `fingerprint`, `title` and `drive` are `null` | – |
| `new_question` | nothing | added 2026-12-29 (what to keep's pull request 6): an event for the webhooks and `notice` with the news on a question of a newer lazymkv, sent once. `job_id`, `fingerprint`, `title` and `drive` are `null`. `snapshot` and `overview` carry the same text as `keep_news` while it is news. Since 2026-12-30 the `notice` is kept while no app of the engine's own version is connected, until one says `hello`, and dropped when `keep_news` says something else by then: the engine mostly tells it as it starts, before the app is there | nothing |
| `engine_restarted` | – | added 2026-12-29: an event for the webhooks and `notice`, after the engine ended by itself and was started again, with the message. `job_id`, `fingerprint`, `title` and `drive` are `null`. The `notice` is kept until an app of the engine's own version says `hello` ([SP-E96](app-status.md#rulings), [notes](stopping-and-coming-back.md)) | – |
| `new_version` | – | added 2026-12-29: an event for the webhooks and `notice` when a newer lazymkv is out, once for each version, with `version`, such as `0.2.0`, and the message. `job_id`, `fingerprint`, `title` and `drive` are `null`. While no app of the engine's own version is connected, the `notice` is kept until one says `hello` ([notes](version-notice.md)) | – |

### The rows and their words

These are the eighteen rows in their order. Until 2026-12-30 there was one for `mkvmerge` (krcm0209/lazymkv#156) and
none for MakeMKV's key. Each can also have `ok`, `not_checked` (it has not run since the engine started) and, when the
engine stops during the check, `cancelled`. Only `drive` is never `cancelled` in a self-test. An address that is
switched off keeps `switched_off`.

| Row | What it looks at | Its other words |
|---|---|---|
| `makemkvcon` | MakeMKV is there, new enough and free, and still works | `not_found`, `not_run`, `below_minimum`, `outdated`, `makemkv_open`, `makemkv_busy` |
| `makemkv_key` | whether MakeMKV has a key or its free trial runs, and what it says about them when it lists the drives | `no_key`, `trial`, `trial_over`, `licence_refused` |
| `drive` | Windows has a disc drive that MakeMKV lists too. While MakeMKV gave no whole list, Windows' list alone counts | `no_drive`, `drive_unseen` |
| `ffprobe`, `ffmpeg` | the programs that come with lazymkv | `not_found`, `not_run`, `below_minimum`. `failed` in their place when `tool_paths` names the program |
| `java` | a Java that MakeMKV can use | `not_found`, `not_run` |
| `staging_root` | the folder for work in progress | `not_set`, `not_a_path`, `missing`, `no_answer`, `asks_login`, `login_refused`, `login_blocked`, `other_login`, `session_login`, `no_access`, `no_write`, `little_room`, `inside_lazymkv`, `holds_lazymkv`, `failed` |
| `tuning_root`, `movies_root`, `tv_root` | the other three folders | the same without `little_room` |
| `tmdb_token` | TMDb accepts the key | `not_set`, `key_refused`, `no_answer`, `failed` |
| `ha_webhook_url`, `webhook_url` | something answers at the address | `not_set`, `switched_off`, `not_an_address`, `no_answer` |
| `menu_runtime`, `menu_launcher`, `menu_access`, `menu_java` | [the parts of agent mode](../menu-agent/agent-harness.md) | `mode_off`, `failed` |
| `start_at_sign_in` | the task that starts the engine when the user signs in | `no_task`, `task_off`, `failed` |

Rows that only an answer has:

| Row | Its other words |
|---|---|
| a folder in `check_value` | those of its row, and `overlaps` |
| `tmdb_token` in `check_value` | those of its row, and `short_key` |
| an address in `check_value` | those of its row without `switched_off`: it is tried also while its channel is off |
| `share:\\server\share` in `check_value` | `not_set`, `failed` (the value is not two lines, or Windows could not use the login for a reason that only its own text says), `login_refused`, `login_blocked`, `other_login`, `no_answer`, `missing`, `no_access` |
| `folder` of `make_folder` | `not_set`, `not_a_path`, `inside_lazymkv`, `holds_lazymkv`, `missing`, `no_answer`, `asks_login`, `login_refused`, `login_blocked`, `other_login`, `no_access`, `no_write`, `failed` |

**What passes.** `ok`, `session_login`, `little_room`, `switched_off`, `mode_off`, `no_key` and `trial` pass. `not_set`
passes for `tv_root`, for the two addresses, and for `tuning_root` while no tuning evidence is kept. Every other word
fails its row. One case is special: while the engine itself runs MakeMKV for a disc, the rows `makemkvcon` and
`makemkv_key` keep their last word and verdict, with `busy` true.

**MakeMKV's key** has a row of its own since 2026-12-30. It and `makemkvcon` come from one listing of the drives, so a
check of one makes both. MakeMKV says whether it accepts a key only when a Blu-ray is opened, or if it complains at the
listing, so `ok` means that there is a key. Without a key a DVD still works, and the free trial reads everything, so
neither fails the row. The row is `not_checked` while MakeMKV is missing, does not run or has passed its time limit
(`outdated`). While MakeMKV is open or used by another program it repeats its last answer, with `busy` true. The key
itself is in no row: the engine keeps a hash of it, in memory only, to see that another one was entered.

The list is closed. A word that a program does not know reads as `other`, and so does no word at all, from an older
engine.

### The sentences

These are the sentences of `core::check_text`, letter for letter. `{host}` is the computer, `{version}` and `{minimum}`
are versions, `{n}` is a number. Java `1.8.0_471` is number 8, and `21.0.2` is 21. `{room}` is rounded down: `40 GB`,
and from 1 TB on `3.1 TB`. Where the table has no sentence, or the row does not name the computer, the version or the
number that the sentence needs, `check_text` gives the engine's own text, `detail`.

| Row | Word | Sentence |
|---|---|---|
| every row | `not_checked` | Not checked yet. |
| every row | `cancelled` | The check was stopped. Choose Check again. |
| `makemkvcon` | `ok` | Version {version} is installed. |
| | `not_found` | MakeMKV is not installed. Open its website, download it and install it. Then choose Check again. |
| | `below_minimum` | Version {version} is too old. lazymkv needs {minimum} or newer. Install the new one over it. |
| | `makemkv_open` | MakeMKV is open. Close its window, then choose Check again. |
| | `makemkv_busy` | Another program is using MakeMKV. Wait until it is done, then choose Check again. |
| | `outdated` | This version of MakeMKV has stopped working. Install the newest one over it, then choose Check again. |
| | `licence_refused`, only from an engine that has no row `makemkv_key` | as for `makemkv_key` |
| | `not_run` | MakeMKV did not answer. Restart the PC, then choose Check again. |
| `makemkv_key` | `ok` | MakeMKV has a key. |
| | `trial` | MakeMKV is in its free trial. It needs a key when that ends. |
| | `no_key` | MakeMKV has no key yet. DVDs work without one. A Blu-ray needs a key or MakeMKV's free trial. The trial lasts 30 days. MakeMKV offers it once, when you open a Blu-ray in its window. |
| | `trial_over` | MakeMKV's free trial is over. Get a key. Then open MakeMKV, choose Help, then Register, and paste it. Then close MakeMKV. |
| | `licence_refused` | MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. Then close MakeMKV. |
| `drive` | `ok`, one drive | One drive found. |
| | `ok`, more | {n} drives found. |
| | `no_drive` | No disc drive found. Plug it in, wait a moment, then choose Check again. |
| | `drive_unseen` | Windows sees the drive, but MakeMKV does not. Restart the PC, then choose Check again. |
| `ffprobe`, `ffmpeg` | `ok` | Ready. |
| | `not_found`, `not_run`, `below_minimum` | A part of lazymkv is missing. Install lazymkv again. Your settings stay. |
| `java` | `ok` | Java {n} is installed. |
| | `not_found` | Not installed. On some discs MakeMKV uses it to tell the real movie from copies made to mislead. |
| | `not_run` | Java is installed, but it does not start. On some discs MakeMKV uses it to tell the real movie from copies made to mislead. |
| the four folders | `ok` | lazymkv can save here. {room} free. |
| | `ok`, below 2 GB | lazymkv can save here, but less than 2 GB are free. |
| | `ok`, room not known | lazymkv can save here. |
| the four folders, `folder` | `not_set` | Choose a folder first. |
| `tv_root` | `not_set` | No folder for TV shows yet. A disc with episodes waits until there is one. |
| `tuning_root` | `not_set`, when it passes | Not needed. |
| the four folders | `missing` | This folder does not exist. Choose another one, or make it first. |
| the four folders, `folder` | `not_a_path` | This is not a full name of a folder. A full name looks like `D:\Movies` or `\\homeserver\media\Movies`. |
| | `no_answer`, on another computer | The computer {host} does not answer. Is it switched on? |
| | `no_answer`, on this PC | This drive is not there. Is it plugged in? |
| | `asks_login` | This folder asks for a name and a password. |
| | `login_refused` | {host} did not accept this name and password. |
| | `login_blocked` | {host} knows this name, but its account can't be used now. It may be locked, switched off, or in need of a new password. Look at it on that computer, then check again. |
| | `other_login` | Windows is already connected to {host} under another name. Restart the PC, then enter the name and password here. |
| | `session_login` | lazymkv gets in now. To make sure it still does after a restart, enter the name and password you use for {host}. |
| | `no_access`, on another computer | {host} knows this name, but does not let it open this folder. On that computer, let your account in. Then check again. |
| | `no_access`, on this PC | Windows does not let lazymkv open this folder. Choose another one. |
| | `no_write` | lazymkv can open this folder but can't save in it. On the computer that holds the folder, let your account change files there. Then check again. |
| | `little_room` | Only {room} are free. A 4K disc can need about 100 GB. |
| | `little_room`, below 2 GB | Less than 2 GB are free. A 4K disc can need about 100 GB. |
| | `inside_lazymkv` | Please choose a folder outside lazymkv's own folder. |
| | `holds_lazymkv` | lazymkv itself is inside this folder. Please choose another one. |
| | `overlaps` | One of lazymkv's folders is inside another. The work in progress needs a folder of its own, outside the movies and the TV shows. |
| `folder` | `ok` | The folder is there now. |
| | `missing` | The folder above it does not exist either. Choose another one. |
| `tmdb_token` | `ok` | TMDb accepts this key. |
| | `not_set` | Paste your key here first. |
| | `short_key` | This is the short key. lazymkv needs the long one, called API Read Access Token. It is on the same page. |
| | `key_refused` | TMDb does not accept this key. Copy it again, the whole text. |
| | `no_answer` | TMDb does not answer. Is this PC online? |
| | `failed` | TMDb has a problem right now. Try again later. |
| `ha_webhook_url`, `webhook_url` | `ok` | {host} answers at this address. |
| | `not_set` | It sends nothing: no address yet. |
| | `switched_off` | Switched off. |
| | `not_an_address` | This is not a web address. It starts with http:// or https://. |
| | `no_answer` | {host} does not answer at this address. |
| the four of agent mode | `ok` | Ready. |
| | `mode_off` | Agent mode is off. |
| `start_at_sign_in` | `ok` | lazymkv starts by itself when you sign in to Windows. |
| | `no_task` | Windows does not start lazymkv by itself. Install lazymkv again. Your settings stay. |
| | `task_off` | The start at sign-in is switched off in Windows' Task Scheduler. Switch it on there. |
| `share:\\server\share` | `ok` | {host} accepts this name and password. |
| | `login_refused`, `login_blocked`, `other_login`, `no_answer`, `missing`, `no_access` | as for a folder on another computer |

### What changed for today's users

- The row `makemkvcon` fails while MakeMKV's window is open, or while another program uses its command line. Before, it
  kept its last result. A job that waits for MakeMKV goes on as before.
- A work folder with less than 100 GB (100,000,000,000 bytes) of free room gets a warning. Its row still passes.
- Since 2026-12-30 MakeMKV's free trial is no problem any more, in no check and for no disc. `retry` sends a disc that
  waits for MakeMKV back to its scan whenever MakeMKV and its key pass. A new key or a trial that began does so by
  itself at the engine's next look, within an hour. If the engine was started again before that look, it cannot tell
  that the key or the trial is new. The disc then waits on, unless MakeMKV's version or message changed too. "Try again"
  (`retry`) sends it to its scan.
- There are two new rows, `drive` and `start_at_sign_in`. The second fails for everybody who has neither the engine's
  task nor the older `lazymkv-engine`. That stays so until the installer makes the task. Since the installer's pull
  request 5 only the task `lazymkv\engine` counts, and Setup makes it ([notes](installer.md), IN-R25).
- After a start the engine can send one message about folders that it cannot use (below).
- `lazymkvctl selftest [--plain] [NAME ...]` checks only the rows that are named. `--plain` prints one line for each
  row, `<name>: <sentence>`, instead of JSON. The exit code is 0 also when a row fails.
- New commands: `lazymkvctl check-value NAME [--json]` reads the value from standard input, `lazymkvctl make-folder
  PATH` makes a folder, and `lazymkvctl secret stored NAME` sends `secret_stored`. The first two print the sentence and
  exit with 0 when the row passes and with 1 when not.

The texts in `detail` stay as they were, but for two. If Windows gives no known reason why it could not use a stored
login, its text now follows `Windows could not use this login:`, where `does not answer:` stood. A stored TMDb key with
a line break reads `the token holds a line break or another character that no token has`.

### The look at the folders after each start

The engine checks its folders by itself at each start: `movies_root`, `tv_root` and `staging_root`, those that are set.
The result is in the self-test and goes to every client.

- A folder is **closed** when it does not open or when nothing can be saved in it. Little room, and a login that holds
  only until the restart, are not closed.
- If one is closed, a second look follows 2 minutes later, since the network of a PC that has just started may come
  late. It asks only the folders that were closed, with the settings of its own time. A folder that is changed in the
  settings during this look no longer counts.
- What is still closed then gives one message for all: `lazymkv can't use the folders for movies and TV shows.`, then
  the reason for each folder, the same one only once. There is no third look. A stop between the two ends it.
- Most reasons are the sentences above. A login has words of its own, since the message may be read on a phone:
  - `asks_login`: `homeserver asks for a name and a password.`
  - `login_refused`: `homeserver did not accept the name and password that lazymkv has.`
  - `other_login`: `Windows is already connected to homeserver under another name. Restart the ripping PC.`
  - `login_blocked`: `homeserver knows the name that lazymkv has, but its account can't be used now. It may be locked,
    switched off, or in need of a new password. Look at it on that computer.`
  - `no_access`: `homeserver knows the name that lazymkv has, but does not let it open this folder. On that computer,
    let the account in.`
- After one of the first two the message ends with what to do, one command for each share: `Enter them on the ripping
  PC, in a Command Prompt that is not opened as administrator: lazymkvctl share-login \\homeserver\media`. A second
  command follows after ` and `. A share's name with a space, a `&` or a `^` stands in quotation
  marks.
- A folder with `failed` reads `lazymkv could not check this folder. Details: ` and Windows' own text, after the reasons
  of the others and before the command.
- Like the self-test, a look writes, renames and deletes one small file: in the work folder itself, and in
  `.lazymkv-partial` inside the movies and the TV shows. It makes `.lazymkv-partial` if it is missing, and the work
  folder if only its last folder is missing.
- A disc does not wait for a look, and a stop does not either: the row in work and those after it become `cancelled`.

A job that waits for the share sends its own message as before.

### A value that is tried

- **Where it goes.** A folder gets one small file, which is renamed and deleted; nothing else is made in it. A key goes
  to TMDb, but not TMDb's short key, which is known by its form. At an address one connection is made, and no message is
  sent. A name and a password go to the computer that holds the share.
- **Where it never goes.** Into no setting, no secret, no log and no text of an error. The answer goes only to the
  client that asked. It names a folder, and of an address only the computer and its port.
- **In which order a folder is judged.** By its name first (`not_a_path`, `inside_lazymkv`, `holds_lazymkv`), then
  against the saved settings (`overlaps`), then by its real place (`inside_lazymkv` and `holds_lazymkv` again), then as
  in the self-test. `make_folder` judges by the name only. lazymkv's own folders are the program's folder, which is the
  one above `bin`, the data folder and the desktop app's `C:\ProgramData\lazymkv-app`
  ([the small protections](small-protections.md)).
- **How long.** `check_value` and `make_folder` have 30 seconds in all, counted from their turn. Then the word is
  `no_answer`.
- **Nothing changes after the answer.** A call that comes back late writes nothing more, and a folder that it made is
  taken away again.
- **One work at a time in one folder,** the self-test included. A second one waits for its turn within its own 30
  seconds. Works in other folders do not wait. The folder is known by its name, so one folder under two names, such as a
  drive letter and a share, has two turns.
- **A login that worked stays open in Windows** until the restart (EP-R22). Closing it could cut the share off under a
  disc in work.

## What GitHub's Windows machine showed

The run on `1c1728f0` (2026-12-28) was green. Stand-ins played the engine and the app.

- The app starts at normal priority, also from a program below normal, with a clean environment.
- It takes over no handle of the program that starts it, and it outlives that program.
- A task, like the engine's, could start its program again while the app that the last run had started still ran. So
  nothing more is needed to keep the app apart from the task.

The Windows tests of the code written after that run are not covered by these lines.

For the row `start_at_sign_in` the runs on `c6c2084d` and `ccfaca93` (2026-12-28) were green, with real tasks in
Windows' Task Scheduler:

- `a_registered_task_is_ready`: a task that lazymkv has made reads as ready.
- `a_task_that_was_switched_off_is_off`: one that is switched off reads as off, the whole task or only its trigger.
- `an_older_task_counts`: the older `lazymkv-engine` counts for the engine, and not for the app.
- `no_task_is_missing`: `schtasks.exe` ends with 1 for a name that it does not know. Since `ccfaca93` a task is called
  missing only after Task Scheduler's own interface has answered too, and it does.

## What no test shows

- A real `lazymkv.exe` started by the engine.
- A real drive's state. It takes a PC with an optical drive.
- Whether the app takes over the low memory and disk priority of the engine's task.
- What happens to the app when somebody ends the engine's task by hand.
- A real share that asks for a login, refuses one, or answers that Windows is connected under another name (error 1219).
- Which error Windows gives for a real account that is locked, switched off or expired.
- Whether Windows checks the password at all while a connection to that computer under the same name is open. If not, a
  wrong password reads as accepted.
- A drive that Windows has and MakeMKV does not list.
- A Task Scheduler that does not answer.
- MakeMKV's window beside the engine.
- How long the snapshot takes on the owner's PC with jobs that have no sure title. For each of them the engine reads
  the disc's name from the job's folder, on a Mac in about 0.4 ms.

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
| EP-R13 | The reason of a refused start is written only into a data folder that is known to be safe. | For the earlier refusals the app has no reason to show. Since 2026-12-30 it looks at the data folder itself and shows what it finds. |
| EP-R14 | Each result has one word from a closed list, and `core::check_text` has the sentence for each row and word. MakeMKV's five messages about its key share the word `licence_refused` until pull request 4 has looked them up. | A word that is not known shows the engine's `detail`. |
| EP-R15 | A row also names its computer (`host`) and the version asked for (`minimum`), beside the `code` and `free_bytes` of the design. Else a sentence would have to be cut out of `detail`. | Two keys too many. |
| EP-R16 | Why a share did not open is asked beside `reach`, with `ShareConnector::refusal`, since about 140 places use the answer of `reach` as it is. | Two checks of one share at the same moment may show each other's word. Both are answers of the last seconds. |
| EP-R17 | MakeMKV's open window (`makemkv_open`) and another program at its command line (`makemkv_busy`) have words of their own and fail the row, so that the set-up can say what to close. While the engine runs MakeMKV for a disc, the last word stays. `busy` is true in all three, since a waiting job goes by it. | A row fails that passed before. |
| EP-R18 | `drive` and `start_at_sign_in` are rows of the self-test. The second accepts the older task name `lazymkv-engine`, since the installer is not there yet. Since the installer's pull request 5 it does not (IN-R25). | The last row fails for everybody without a task. |
| EP-R19 | A check of some rows keeps the others as they were, and `finished_unix` is the end of the last whole self-test. "Last check, 6:00 PM" would else be said of rows that are a day old. | – |
| EP-R20 | `check_value` waits behind the check that runs and goes before all that wait. | While MakeMKV is checked, the answer to a folder takes up to that time. |
| EP-R21 | A folder that is tried is not changed, except for the one small file. The self-test makes a missing work folder and `.lazymkv-partial`; a tried folder gets neither. | – |
| EP-R22 | A login that was tried stays open in Windows until the restart, since closing it could cut the share off under a disc in work. A refused one is not remembered: that memory is about the stored login. | After a login under a wrong but valid name, the right one reads "already connected under another name" and needs a restart. |
| EP-R23 | A channel that is off passes its row with `switched_off`. | – |
| EP-R24 | The three folders are checked after each start as rows of the self-test, so that a client sees the result, with one message for all that stay closed. | A stored login that is wrong is tried at each start, once or a few times (Known small gaps). |
| EP-R25 | `lazymkvctl` keeps its JSON. `selftest --plain` and `check-value` print the sentences. | – |
| EP-R26 | `lazymkvctl` says neither `hello` nor `ui_quit`. Both are only for the app. | They are tried only in tests. |
| EP-R27 | An unset `tuning_root` passes while no tuning evidence is kept. Main had this already, as KP3-E10 of [What to keep](what-to-keep.md), and its text stays. | One row. |
| EP-R28 | The file calls of a folder's check get the 30 seconds that the calls to a share have. A share that hangs at the write would else block every later check. | A folder that needs longer reads as one that does not answer. |
| EP-R29 | Folders inside each other have a sentence of their own. The design's one sentence for both cases would be untrue for a work folder inside the movies. | One sentence. |
| EP-R30 | Two answers of a share have words that the design does not have: nothing is shared under that name (`missing`), and the login is right but may not open the folder (`no_access`). | Two words. |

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
| EP-E18 | The sentences of the design's pictures hold where the plan's table had others. `not_a_path`, `overlaps`, room below 2 GB, TMDb's other answers, a share's `missing` and `no_access`, and a Java that does not start got clearer texts. The owner reads all of them before pull requests 3 and 4 are merged (TO-6). | A text in one file. |
| EP-E19 | An `ffprobe` or `ffmpeg` that `tool_paths` names and that is missing, broken or too old is `failed`, since installing lazymkv again would not help. | The user reads the engine's `detail`. |
| EP-E20 | Error 5 of a share's login is `no_access`, not a wrong password, as Microsoft documents it. A login that was refused is not tried again by itself. After an error 5, or one of the errors of `login_blocked` (EP-E35), each check asks once more, since somebody may have put the account right; so does the second look after a start. After a wrong name or password (86, 1272, 1326) no check asks again until the stored login changes, since that could lock the account. | A server that answers 5 to a wrong password gets the wrong sentence. |
| EP-E21 | The row `drive` counts only drives that MakeMKV lists too, when its list ended whole, since Windows also calls a mounted image a drive. | Without a whole list a mounted image counts. |
| EP-E22 | `no_task` is said only if Task Scheduler itself answers. An answer that cannot be read is `failed`. The engine's own task is asked first: if it is there and off, the row is `task_off`, also while the older one is on. | A task that the engine may not see reads as missing. |
| EP-E23 | `run_selftest` with `{}` is refused, and `null` means all rows: a misspelt key must not run everything. | A client that sends `{}` gets an error. |
| EP-E24 | A check wakes a job that waits for a program only if it has the row `makemkvcon`, so a whole self-test does too. | A job that waits for another program goes on at its own next check, or at a `retry`. |
| EP-E25 | The limit of a tried value also stops its work, and a folder that a late call made is taken away again. | Nothing. |
| EP-E26 | One work at a time in one folder, by its name, so that "The folder is there now." stays true. | A second try on a disk that hangs hears `no_answer`. |
| EP-E27 | `overlaps` compares with the settings without this one value. So a folder that is saved already is judged like a new one. | Nothing. |
| EP-E28 | A call to a share that fails inside lazymkv is heard at once by all that wait for it, as `a call to a share failed inside lazymkv`. | A job's step then fails, where the job waited for the share before. |
| EP-E29 | The message after a start says "can't use", not "can't open": a folder can open and still take no file. | One word. |
| EP-E30 | Closed is what does not open or takes no file. Little room and `session_login` are not closed. | The user hears of a login that is gone only after the next restart. |
| EP-E31 | The second look asks only the folders that were closed, with the settings of its own time, and counts only a folder that the settings still have at its end. | A folder that closes between the two looks is not in the message. |
| EP-E32 | A stop does not wait for a folder. The row in work and those after it are `cancelled`; those that are done keep their word. | One more thread for each check. |
| EP-E33 | A job's `sentence` is made by the function that makes its message. The two can differ in three cases, told in [the engine's notes](../phase2/engine.md) at S84: a file that is already there, or a library folder that is gone, at filing, a lookup that is still open an hour later for another reason, and a library folder that was set after the message. `plain` comes from the same call and differs in the same cases, and when the disc of a failed copy came out or went in after the message. | In these three cases the page and the message say it differently. |
| EP-E34 | The message about closed folders has words of its own for a login, and ends with `lazymkvctl share-login` and the share. The form's sentences say "this folder" and "here", which mean nothing on a phone. The command comes last and without a full stop, so that it can be copied. | Five more sentences to keep in step with the form's. |
| EP-E35 | A login that Windows does not take says the true reason. `login_blocked` is new, for an account that is known and can't be used now: errors 1327 to 1331, 1385, 1793, 1907 and 1909. "Did not accept this name and password" would make people try again, and lock it for longer. `no_answer` is said only for errors that mean it: 51, 53, 59, 64, 121, 1203, 1222, 1231, 1232, 1236, 1256 and 1460. Any other error is `failed` and shows Windows' text. This holds for a tried login and for the stored one; the first look at a share stays as it was. | An error that belongs to a word reads in Windows' own words until it is added. |
| EP-E36 | A TMDb key with a line break or another control character is `key_refused`, and TMDb is not asked, since no request can carry it. Nothing is cut off: what was tried must be what is saved. | Nothing: the sentence says to copy the key again. |
| EP-E37 | After a stop the self-test asks nobody on the network any more. The rows of the key and the addresses are then `cancelled`. | Nothing: the next self-test asks them. |
| EP-E38 | CodeQL took made-up passwords in tests for leaks (15 alerts, none in code that ships). As in phase 2 the names were changed, and no alert was dismissed: the parameter is called `secret_half`. | CodeQL would not see a password written into the code at these calls. Names like this one were in use before. |

## What pull request 3 takes

From the plan:

- Done: the app says `hello` and sends `ui_quit` ([notes](app-status.md)).
- Done: it compares the versions, ends itself at `stopping` with `update`, reads `start-refused.json`, and shows
  `notice` while `messages.windows` is on ([notes](app-status.md#windows-messages)).
- Done: `lazymkv.exe` is in the release (`packaging/release/tree.ps1`), and Setup installs it. Until the installer's
  pull request 5 the script `scripts/engine-task.ps1` copied it.
- Done: the first real start of the app by the engine, on the owner's PC
  ([Task 15](app-status.md#task-15-the-first-try-on-a-real-pc) of that plan).
- Not taken: a test of Windows' own message. It moved to [pull request 4](#what-pull-request-4-takes), with the set-up
  (SP-E97). `test_message` tests the webhooks only. The plain sentence for a disc that waits, is held or failed is in
  its job's summary (`plain`).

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
  gets that text as `notice`, and without the command in the `plain` of it.
- An app that needs more than 10 seconds from its start until it holds its mutex is started again, so the first real
  start is to be timed.
- After a folder was changed while a check looked at it, the self-test holds the old folder's row until that row is
  checked again. So the app asks for the row (`run_selftest` with `names`) after it has saved a folder.
- An older engine sends no word for a row, so `check_text` shows its `detail`.
- `job_update` can hold three review reasons that are newer than the design: `episode_misnumbered` and
  `episode_length_off` (krcm0209/lazymkv#119), and `folder_found`
  ([the library folders](library-folders-and-score.md)).

## What pull request 4 takes

From the plan:

- Drive letters that stand for a network folder, the helper with ordinary rights that stores a secret, and Windows' own
  dialog for a folder.
- MakeMKV's five messages about its key and the words for them. They share `licence_refused` now. "MakeMKV accepts its
  key." becomes a line of its own. (Done 2026-12-30: the row `makemkv_key`.)
- Whether the wait for `check_value` is felt (EP-R20): it waits its turn behind the check that runs.
- A test of Windows' own message, from pull request 3.

And what the set-up has to know:

- For lazymkv's own folders, `..` and a dot or a space at the end of a name are seen through everywhere. A junction, a
  short name such as `MOVIES~1` and a drive letter made with `subst` are seen through by `check_value` only. A mapped
  drive or a share that leads back to this PC is not.
- For two of the user's folders none of this is seen through, neither by the settings nor by `check_value`. So one can
  lie inside the other without `overlaps`.
- A name and a password for a share that does not exist read "This folder does not exist. Choose another one, or make it
  first."
- Two folders that are closed for one reason read "This folder" once, such as "lazymkv can't use the folders for movies
  and TV shows. This folder does not exist. Choose another one, or make it first." A login names the computer instead.

Later: pull request 5 takes the page Help. The installer makes both tasks for real, and the row `start_at_sign_in` then
no longer needs the older name. The installer's [pull request 5](installer.md) did both.

## Known small gaps

- If the first look after a start ends by a fault of lazymkv, there is no second one, and only `engine.log` says so.
- If a cleanup of old rips ends by such a fault, the engine forgets which tuning recordings it had refreshed.
- A file call that never comes back keeps the turn of its folder until the engine restarts. Each later check of that
  folder then says `no_answer`.
- A program that comes with lazymkv reads as "A part of lazymkv is missing" also when it needs more than its two
  minutes, or when its record cannot be written because the system drive is full.
- A wrong stored login can be tried a few times at a start and not once, since jobs that go on ask the share at the same
  moment as the look at the folders.
- A stored login that is refused reads as `ok` until the restart if a right one was tried before and not saved, since
  Windows keeps the right one.
- A program whose own check still runs at a stop gets `stopping` and no answer to its request.
