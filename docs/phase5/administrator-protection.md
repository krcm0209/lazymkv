# Phase 5: lazymkv with Windows' Administrator protection

These are the notes of krcm0209/lazymkv#163, built on the branch `claude/administrator-protection`. The plan is
`docs/superpowers/plans/2026-12-30-administrator-protection-pr1.md` ("the plan"). There is no design document. What
the trials showed stands in for it.

"Administrator protection" is a setting of Windows 11, off by default. With it on, a program with raised rights runs as
a hidden account of its own. In these notes "the user" is the account that signs in, and "the hidden account" is the one
that Windows makes for the user's raised programs.

With this change lazymkv should install, start, rip and remove on such a PC. **That is not proved yet.** lazymkv itself
has not run on a PC with the protection. Only the trials below did, with other programs. Agent mode does not work with
the protection yet. With the protection off lazymkv works as before, but for three things: each stored password is
read back, `5053` is a licence message, and Setup's page takes the name from `setup who`.

## What was built

| Part | Where | What it does |
|---|---|---|
| Who the user is | `user_behind` in `crates/platform/src/security.rs`, `real_user_sid` in `src/win/token.rs` | The account of the linked token for a raised program under the protection, else the program's own |
| Who asks it | the tasks, the app's "show" event, the engine's data folder, the app's start, `setup check` | They mean the user, and no longer the program's own account |
| `lazymkvctl setup who` | `crates/ctl/src/setup/` | Prints the user's name with code 0. Else code 1 and "Windows did not say which account this is: *reason*" |
| Setup's page | `packaging/installer/lazymkv.iss` | "lazymkv will be installed for *account* on this PC." with the name from `setup who`. Without an answer it leaves out "for *account*" |
| A program started as the user | `crates/platform/src/win/user_start.rs` | With the protection it gets the variables that Windows makes for the user, so its folders are the user's |
| Agent mode | `crates/engine/src/menu_map.rs`, `selftest_menu.rs` | Refused with "agent mode does not work yet while Windows' Administrator protection is on", in the job's `job.log` and in the self-test |
| Stored passwords | `crates/platform/src/win/creds.rs` | Each one is read back at once, on every PC. Else: "Credential Manager took the entry but does not give it back; try once more" |
| `lazymkvctl setup forget` | `crates/ctl/src/setup/` | Deletes the passwords of the account that runs it. A removal with "Yes" to the user's data deletes its own, and starts this as the user too when the two accounts differ |
| `share-login` | `crates/ctl/src/share_login.rs` | In a window that does not run as the user it refuses before it asks for anything, with "this prompt cannot store a login; ..." |
| The size of text | `crates/platform/src/win/look.rs` | The app reads and watches it in the user's part of the registry |
| MakeMKV's key | `bring_app_key` in `crates/platform/src/win/host.rs` | Copies the user's key to the hidden account before each run of MakeMKV |
| Message 5053 | `crates/core/src/robot/lines.rs` | The sixth licence message, on every PC |
| The problem report | `crates/ctl/src/report.rs` | Cuts the names of both accounts |

## What the trials showed

Four trials on 2026-12-30, on a spare PC with Windows 11 Home 26H2 (26300), with the protection off and on. lazymkv was
not run.

| | With the protection on |
|---|---|
| The accounts | The hidden account has its own SID, profile, part of the registry (`HKEY_CURRENT_USER`) and environment. Its SID stays the same after a restart, and after the protection was off and on again |
| The linked token | A raised program's linked token names the user, and is not raised. The Windows session and the desktop's program name the same user |
| Over SSH | A raised program is the user's own account, as without the protection |
| A start task with highest rights | Made for the user, it starts by itself at sign-in, asks nothing, and runs as the hidden account. Made for the hidden account, it never starts |
| Files | What a raised program makes belongs to Administrators, as before |
| The desktop | A raised program may open the desktop's program and start a child of it. With variables made from that program's token, the child has the user's own folders. It needs no `SeDebugPrivilege`: PowerShell, in which the trials ran, turns that on by itself, and the fourth trial turned it off first |
| The show event | The user can signal an event whose rights name the user's SID |
| Passwords, start task | It reads the user's store. It can neither store (1312) nor delete (1168). That is so without the protection too |
| Passwords, a window raised by a question | It has a store of its own, not the user's |
| **A password that is lost** | Stored by an ordinary program and read first by the start task, it was gone in 8 of 8 tries. Read once by the program that stored it, it stayed in 7 of 7. Read once by another ordinary program, it stayed in 2 of 2, but one of these two was gone later that day. With the protection off none was lost |
| MakeMKV 2.1.0 as the hidden account | It sees the drive and uses LibreDrive. It does not find the user's key and prints `5053`, "This functionality is shareware. You may evaluate it for 30 days ...", then `5010`. With `app_Key` copied from the user's part of the registry it read the same disc: 8 titles in 27 seconds |

The trials did not try a whole rip or a network share from the start task.

## The plan's rulings

The plan has them in full. A line with "see AP-E..." has a later ruling, in the next part, that adds to it.

- **AP-R1.** The user behind a process is the linked token's account, if the process is the raised half of a split token
  and the linked token is not raised. Else it is the process's own.
- **AP-R2.** If Windows does not give the linked token of a raised half, that is an error. lazymkv does not go on with
  its own account.
- **AP-R3.** The registry's switch is not read. It says what holds after the next restart.
- **AP-R4.** The mutex, the pipe, the engine's own checks and MakeMKV's debug log stay with the process's own account.
- **AP-R5.** The user gets the read right on the data folder and on the app's folder, as before.
- **AP-R6.** A program started as the user gets the user's own variables. With the protection off it keeps the ones it
  got before.
- **AP-R7.** Links open in the user's browser (read from the code, not tried). Agent mode is refused with its own
  sentence, and the disc goes on without a menu map (see AP-E1).
- **AP-R8.** Every stored password is read back at once, on every PC.
- **AP-R9.** With the protection a removal deletes the passwords twice: its own store, and the user's through
  `setup forget`.
- **AP-R10.** Only `app_Key` of MakeMKV is copied, only if it is 1 to 128 printable ASCII characters without a space,
  and only if it differs.
- **AP-R11.** If the user has no key, the copy is left as it is. A removal leaves it too (see AP-E3).
- **AP-R12.** A key that can't be copied stops nothing. MakeMKV prints its licence message, the job waits, and the
  self-test adds "; MakeMKV's key could not be copied for lazymkv: *reason*".
- **AP-R13.** `5053` is the sixth licence message, on every PC.
- **AP-R14.** The problem report cuts the names of both accounts, whichever of them makes it (see AP-E5).
- **AP-R15.** Setup's page takes the name from `setup who`, since Inno Setup's own function gives the hidden account's.
  Without an answer the page leaves out "for *account*" (see AP-E7).

## The rulings made while it was built

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| AP-E1 | The engine looks for the protection before it looks at Java and at the menu work folder. Else a user with a letter outside ASCII in the name would read about that folder. | Only which sentence comes first. |
| AP-E2 | Whether a program can be started as the user without `SeDebugPrivilege` was measured before any change. The fourth trial showed that it can, so no code changed. | A start as the user would fail on a PC with the protection. |
| AP-E3 | An empty `app_Key` of the user counts as no key. MakeMKV writes an empty one when the key is taken out. | No reason is shown. |
| AP-E4 | A test holds that the user's passwords are deleted even when the own store fails. | One test more than needed. |
| AP-E5 | The name of the user's profile folder is not added to the report's cuts when it differs from the account's name. The report cuts whole paths and takes names from paths below `Users` itself. | That bare name could stay in a text. |
| AP-E7 | Setup's page builds one sentence, with or without "for *account*". A test counts each sentence once, and two whole sentences would drift apart. | Nothing. |
| AP-E8 | `setup who` keeps `DOMAIN\name` for an account of a domain. All of setup's sentences use that form. | A longer name on one page. |
| AP-E10 | `share-login` refuses in a window that does not run as the user, before it asks for anything. A false "stored" would cost hours at the NAS. | One refusal where storing would have worked. |
| AP-E11 | The app reads and watches the size of text in the user's part of the registry, else it would open at 100 % for a user with larger text. | The app's text stays at 100 %. |
| AP-E12 | The README gets all of its lines after the sitting. Until then nothing there promises the protection. | Nothing. |

## Known limits

What was only read from the code or inferred is marked so.

- Over SSH a raised `lazymkvctl` is the user and the engine is the hidden account, so the engine refuses it (read from
  the code, and from the trials for the accounts). At the PC's own screen it works (inferred, not tried).
- MakeMKV's other settings do not reach the hidden account (AP-R10). MakeMKV's free trial, begun without a key, was not
  tried there.
- Why Windows loses a password is not known. lazymkv reads each one back once, itself, and in the trial all 7 read
  that way were kept. But one that another program had read once was gone later that day, so a later loss can't be
  ruled out.
- An engine that a start task started refuses every `secret set`: TMDb's key (`tmdb_token`) and also the two addresses
  for messages, the webhooks `ha_webhook_url` and `webhook_url`. In the trials Windows refused to store there (1312)
  with the protection and without it. The app's set-up, part 9.9 of its design, has the way around it and is not built.
- If only the deletion in the hidden account's own store fails, the removal says "You find them in Windows' Credential
  Manager". That names the user's store, where they are not.
- When the program started as the user can't delete the passwords, the removal says only that it did not. That
  program's own reason is not seen.
- A user's key that can't be read from the registry counts as no key, so the self-test gives no reason.
- The problem report cuts whole paths and the two accounts' names. The bare name of the profile folder is not cut when
  it differs from the account's name (AP-E5).
- A new key for MakeMKV must be typed into a MakeMKV that was opened normally. One typed into a MakeMKV opened as
  administrator goes to the hidden account, and the next run puts the user's old key back over it.
- An engine started by hand in a raised window reads the hidden account's own store. It does not find a login stored in
  an ordinary window, and what `secret set` stores through it is not found by the engine that the start task starts.
- `net use` in a raised window reaches only programs of that same raising, so it is no way to give the engine a share
  there.
- A name of an account that Windows does not give is left out of the report's cuts without a sign.
- The app's form of time and date probably comes from the hidden account (inferred, not tried).

## What only the sitting can show

GitHub's PCs do not have the protection. CI tests the choice of the account with stand-ins, and shows that what its
tests try still works without the protection. Their token is not split, so the way over the linked token, which an
ordinary PC takes, never runs there. The sitting has to show it with the protection off, too. The whole way on a PC
with the protection is proved in one sitting at a real PC (the plan's Task 8). **It is not done yet.** It has to show:

- that Setup names the user, installs and starts lazymkv, and that the engine starts by itself after a restart;
- that the app opens, that a second start brings its window to the front, and that a link opens in the user's browser;
- that MakeMKV finds the key, that a new key is taken without a restart, and that the copy also works where the hidden
  account has no MakeMKV settings yet;
- that `5050`, the running free trial, is not printed, if a free trial was begun on that PC;
- that a password for a share stays after a restart, and a whole rip to it;
- that the engine still starts after the protection was switched off and on again;
- that a problem report, made once raised and once not, cuts both names;
- that `share-login` in a raised window refuses;
- that the app's text follows Windows' text size, at 150 % and back;
- that the icon beside the clock is there and a message of Windows is shown, and what form the time has;
- that a removal with "Yes" to the user's data leaves no task, no `lazymkv:` entry in the user's Credential Manager or
  in the hidden account's, and no lazymkv folder but those that the user chose;
- that with the protection **off** the engine starts after a restart, a second start of the app brings its window to
  the front, and a link opens.

## What pull request 2 takes

Agent mode, with its own plan. Until then it is refused with "agent mode does not work yet while Windows'
Administrator protection is on".

## For whoever merges next

- krcm0209/lazymkv#165 gives the self-test a row `makemkv_key`. The reason why the key could not be brought then
  belongs in that row. Without a stored key that row passes with its own sentence, so where the reason shows has to be
  decided then.
- The same pull request takes `5050`, the running free trial, out of the licence codes. The tests here that use `5050`
  as "a licence message" change with it.
- It also gives the advice to use `store-secret` only for error 1312. The read-back's refusal has other words, so the
  advice is lost there. One shared text is needed.
- `explorer_line`, which opens a video, is on main. Nothing starts it yet. Whatever will must go through
  `start_lowered`, or it opens as the hidden account.
- The app's set-up must start MakeMKV's window through `start_lowered`, else the key is typed into the hidden account.
- `store-secret` needs the same refusal as `share-login`: `runs_as_the_user`.
