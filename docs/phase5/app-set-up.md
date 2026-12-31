# Phase 5a: the desktop app's guided set-up

These are the notes of the desktop app's fourth pull request. Its first half (4a), krcm0209/lazymkv#165, is what lies
under the page and has no window. The second half (4b) is the page itself and will add its part here. The design is
`docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), the plan
`docs/superpowers/plans/2026-12-30-tray-app-set-up.md` ("the plan"). The owner approved the plan on 2026-12-30.

A "ruling" is a decision with its reason and its cost if it is wrong. The plan's own are SU-R1 to SU-R30 and stand
there. Those made while it was built are SU-E1 and on, in the table below.

## What the first half delivers

- **MakeMKV's key has a check of its own,** the row `makemkv_key`. The row `makemkvcon` is about the program alone.
- **The running free trial is no problem.** MakeMKV's message 5050 fails no scan any more. 5053, "no key, and no trial
  begun", now counts as a message about the key.
- **A disc that waits for MakeMKV goes on** after a new key was entered or the trial began, and when somebody presses
  "Try again" and MakeMKV and its key pass. Before, "Try again" alone did nothing.
- **The rules of asking what to keep are in `core`** (`keep::asking`), so that the app asks by the same ones as
  `lazymkvctl keep ask`. Nothing changed for a user of that command.
- **`lazymkvctl store-secret`** keeps a key, an address or a share's login with the user's ordinary rights, for the PCs
  where Windows stores nothing for a program with raised rights.
- **MakeMKV's window** can be opened for the user, with ordinary rights.
- **A network drive's full name** can be looked up from its letter, since a program with raised rights does not see the
  drives that the user connected.
- **Three help pages** in `docs/help/`: MakeMKV's key, Java, and TMDb's key.

Nothing calls the last three pieces of code yet. The page does, in 4b.

## MakeMKV's key

Both rows come from one listing of the drives, so MakeMKV is not started twice, and whoever asks for one row gets both.

| MakeMKV's message at the listing | A key is stored | No key is stored |
|---|---|---|
| none | `ok` | `no_key` |
| 5050, the trial runs | `trial` | `trial` |
| 5021, this version has stopped working | `not_checked`; `makemkvcon` says `outdated` | the same |
| 5052 or 5055, the trial is over | `licence_refused` | `trial_over` |
| 5053, no key and no trial begun | `licence_refused` | `no_key` |
| 5095, meaning not known | `licence_refused` | `licence_refused` |

`ok`, `trial` and `no_key` pass. "Passes" does not mean that MakeMKV accepts the key: it says that only when it opens a
Blu-ray. The key itself is in no row, no log and no file of lazymkv. The engine holds a hash of it in memory, to see
that it changed.

**What wakes a waiting disc by itself:** a changed version or message, as before; a new or changed key; a trial that
began. The engine looks each hour and at every check. What it finds is handed out before the end of a running step is
handled, so a disc whose own scan met a refused key is not scanned a second time.

## The way of a secret to the helper

1. The app makes a pipe with a random name, for one client, open to the user's account alone.
2. It starts `lazymkvctl store-secret NAME PIPE` with the user's ordinary rights.
3. Whoever connects must be that very process. Any other program gets nothing, and the exchange ends.
4. The value goes over once. The helper stores it, reads it back, and answers `ok` or the reason.
5. From the moment the helper runs, the exchange has 30 seconds. Then the helper is ended and the pipe is cut,
   whatever the other end does. The limit does not cover Windows' own start of the helper.

A program with the user's rights can stop this by being first at the pipe, but it learns nothing that way. It could
read the helper's memory; such a program can read Credential Manager's entry as well.

Without PIPE the command asks for the value in the console and does not show it. That is the last way out, when the
helper fails too.

## The new sentences

The owner accepted these on 2026-12-31. One that changes after the sitting goes to the owner again. The sentences of
the page itself come with 4b.

| Where | Text |
|---|---|
| MakeMKV's line, 5021 | This version of MakeMKV has stopped working. Install the newest one over it, then choose Check again. |
| the key's line, a key is stored | MakeMKV has a key. |
| the key's line, the trial runs | MakeMKV is in its free trial. It needs a key when that ends. |
| the key's line, no key | MakeMKV has no key yet. DVDs work without one. A Blu-ray needs a key or MakeMKV's free trial. The trial lasts 30 days. MakeMKV offers it once, when you open a Blu-ray in its window. |
| the key's line, the trial is over | MakeMKV's free trial is over. Get a key. Then open MakeMKV, choose Help, then Register, and paste it. Then close MakeMKV. |
| the key's line, a key that is not accepted | MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. Then close MakeMKV. |
| a disc that waits for MakeMKV, in the app | MakeMKV has no key yet, its key or free trial has run out, or it is too old. Open MakeMKV. Choose Help, then Register, and paste a key, or start the free trial by opening a Blu-ray there. If MakeMKV is too old, install the newest one. Then close MakeMKV and choose Try again. |
| the same, on the phone | MakeMKV has no key yet, its key or free trial has run out, or it is too old. On the ripping PC, open MakeMKV. Choose Help, then Register, and paste a key, or start the free trial by opening a Blu-ray there. If MakeMKV is too old, install the newest one. Then close MakeMKV and choose Try again on the status page, or run lazymkvctl retry {job}. |
| `store-secret`, in the list of commands | store a key or a password that lazymkv could not (run without administrator rights) |
| `store-secret`, asking | Your TMDb key (not shown): / Address of the webhook in Home Assistant (not shown): / Web address (not shown): |
| `store-secret`, done | Stored. Go back to lazymkv and choose Check again. |
| `store-secret`, refused | This could not be stored: {reason} |
| a reason | no value was given |
| a reason | Credential Manager took the entry but does not give it back |
| `store-secret` typed in a window that can store nothing | Windows stores nothing from this window. Open the Start menu, type cmd and press Enter. In that window, go to the folder of lazymkvctl.exe and type the same command. |
| `secret set`, when Windows stores nothing for the engine | {name} could not be stored: {Windows' words}; an elevated program cannot store it in this Windows session: run lazymkvctl store-secret {name} in a Command Prompt that is not elevated |
| the README, step 5 | If one could not be stored, or step 6 finds none, open a Command Prompt that is **not** elevated, go to the `bin` folder and run `.\lazymkvctl.exe store-secret tmdb_token` (or `ha_webhook_url`). It asks for the value there. |
| the privacy page | **Your MakeMKV key.** lazymkv reads it for two purposes: to remove it from the MakeMKV logs that it keeps, and to see whether there is a key and whether it changed. It stays on this PC, and lazymkv saves it nowhere. |
| a wrong command line | NAME is one of tmdb_token, ha_webhook_url, webhook_url and share:\\server\share |
| a wrong command line | it takes one NAME, and never the value as a word |
| `ACCESSIBILITY.md` | names `store-secret` beside `share-login`, twice |
| the help pages | [MakeMKV's key](../help/makemkv-key.md), [Java](../help/java.md), [TMDb's key](../help/tmdb-key.md) |

For a share's login `store-secret` asks as `share-login` does. What `share-login` itself says is unchanged.

## Rulings made while it was built

The owner accepted all 13 on 2026-12-31.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| SU-E1 | Task 1 was built on main and last, not on top of krcm0209/lazymkv#157. So this pull request shows its own changes only. Main was taken in once, after krcm0209/lazymkv#156 and krcm0209/lazymkv#157. | One merge with small conflicts. |
| SU-E2 | `core` also exports `stands_alone`, so that `lazymkvctl` and the app share the rule for "every" and "none". | Nothing. |
| SU-E3 | A typed `store-secret` that can store nothing says where it can, for Windows' error 1312 and for an entry that Windows took and did not keep. The engine's answer to `secret set` names `store-secret` in the first case. Else the last way out ends without a next step. | Two sentences. |
| SU-E4 | `store-secret` asks in the app's words ("Your TMDb key"), not with the secret's name (`tmdb_token`). | Nothing. |
| SU-E5 | The helper refuses an empty value, and a share's login that is not a name and a password. It does not look at the two web addresses: the app tries each value first, and the engine's check says when a stored address is none. | One check more in the helper. |
| SU-E6 | A program that connected before the helper existed, ended, and whose process number Windows then gave to the helper would pass the check. That is written in the code and not closed, since such a program can read the helper's memory anyway. | One more step at the helper's start. |
| SU-E7 | `Z:` without a folder counts as a drive. `Z:Movies`, which means "the folder that is open on Z:", does not. | One condition. |
| SU-E8 | A drive's name is given only when it is a share's. The page shows it before it is saved, since any program of the user can write it. | – |
| SU-E9 | A key that was taken away and a trial that ended wake no waiting disc. | One condition. |
| SU-E10 | After a start of the engine the first look at the key is no change. Else every start would scan a waiting disc again. So a key that was entered while the engine did not run, or while MakeMKV's window was open at its start, wakes a disc by itself only if MakeMKV's version or message at the listing changed with it. "Try again" wakes it in any case. | The hash would have to be kept in a file. |
| SU-E11 | A listing that was cut short is not looked at for the key or the trial. | – |
| SU-E12 | The message of a disc that waits for MakeMKV is new. It said "MakeMKV's key has run out", which is wrong for somebody who never had one, and "I go on by myself after that", which is not always so (SU-E10). The app's text has no command, since the button "Try again" stands beside it. | Two texts. |
| SU-E13 | Spaces and tabs around a key or an address that somebody types or pastes into `store-secret` are removed. A share's name and password stay as typed. | One line. |

## What CI showed

On Windows, the helper's exchange ran with a second process of the test program: the value arrives once, a stranger gets
no byte, the reason comes back, and a helper that never comes, says nothing or has ended does not hold the app longer
than the limit. The drive's name was read from a registry key of the test's own. The refusals of `open_makemkv` ran. The
engine's own pipe, which now shares its making with this one, passed its tests as before.

## Not tested

- **What MakeMKV prints during the trial, after it, and for a key that has run out,** at the listing and at a disc. If
  the listing says nothing about the trial, a trial that began wakes no disc by itself. Then "Try again" does. The
  sitting on a PC with a Blu-ray drive shows it (the plan, Task 6). It uses up that PC's one free trial.
- **The helper started with ordinary rights by a program with raised ones.** CI has no desktop to start it from.
- **MakeMKV's window:** that it opens in front, with ordinary rights, and stays when the app ends. Also that it reads a
  Blu-ray with ordinary rights, on which the way into the free trial depends. The engine's own MakeMKV has raised ones.
- **The help pages' steps in MakeMKV's window and behind TMDb's sign-in.** No one has followed them there yet. The page
  on MakeMKV's key says how to open a disc, from a picture of an older window.
- Under Administrator protection the pipe, the window and the drive's name need the user's real account, which comes
  with krcm0209/lazymkv#163. The three places are marked in the code.

## Before the merge

1. The sitting, and what it changes in the table and the sentences above.
2. The owner reads the new sentences. Done on 2026-12-31, except for what the sitting changes.
3. A look at the newest statement of Adoptium, whose Java the page on Java names. Its build systems were broken into on
   2026-12-24, and on 2026-12-30 it was still looking into it. It had found no changed release file.

## What others take

**4b, the page:** `keep::asking`; `win::hand_over` with its four ways to fail; `win::open_makemkv` and `window_beside`;
`drive_letter`, `on_share` and `win::network_drive`; the row `makemkv_key` and its words. The branch's review found
these points for the page:

- A disc that is put in while MakeMKV's window is open becomes a failed job, whose message names a running process.
  That is how it was before, but a button "Open MakeMKV" makes it common. "Try again" while the window is open
  answers yes, and nothing happens. Both need words.
- "Open MakeMKV" and "Where to get a key" are needed beside "MakeMKV has a key." too. A free key that has run out may
  look like that, as the listing may say nothing about it.
- "Check again" is needed beside the command to type, which the plan's Task 9 leaves out there. The command is shown
  with the full path of the program.
- The helper's reason comes from a program with ordinary rights. The page may show it, and nothing logs it.
- The sentences "changed from somewhere else" and "no longer possible" are still in `lazymkvctl` (`keep_cmd.rs`).

**krcm0209/lazymkv#163, Administrator protection:** whichever is merged second takes the other in.

- The licence codes in `robot/lines.rs` are 5021, 5052, 5053, 5055 and 5095, without 5050.
- Its reason why MakeMKV's key could not be copied belongs in the row `makemkv_key`. Without a stored key that row says
  `no_key`, which passes and shows its own sentence. So the reason would be seen in `detail` only, and that needs a
  decision.
- Its `CredentialStore::set` reads back what it stored and has words of its own when nothing was kept. `store-secret`
  gives its advice only for its own words, and the engine only for error 1312. No test would fail. So the two need one
  shared text, and `store-secret` need not read back any more.
- `makemkv_and_drives` in `selftest.rs` does a lot. A function of its own for the key's row waits for that merge.
