# How the engine starts and reaches the share on the mini PC (OR-3, OR-4, OR-10)

Approved by the owner on 2026-12-14 ("Yes, both": way A, and a second trial in the signed-out-and-in state). Later
work, not tied to a phase. The findings are AC-3 and AC-8 of phase 3's acceptance (pull request
krcm0209/lazymkv#60); the trial and the build are recorded in `docs/phase3/engine-start.md`.

## Why

Since the 2026-12 security update on the mini PC's preview build, the elevated half of the owner's logon, where the
engine runs, has no usable saved login for the share after a restart or a sign-out: the share refuses it (Windows
error 1326), and Credential Manager refuses to list or store anything there (error 1312). Until now the owner had to
type `net use` in an elevated prompt after each restart. The engine's task also has no trigger, so after a restart the
engine stayed down until started by hand, and closing the engine's console window stopped it.

What the owner wants: after a restart or a sign-out the engine comes back by itself and reaches the share with no
step of theirs, and closing a window on the desktop can never stop it.

## Goals, non-goals

- Goal (OR-3): the engine reaches the share after a restart or a sign-out with a login the owner stores once.
- Goal (OR-4): the engine's task starts the engine when the owner signs in.
- Goal (OR-10): the task starts the engine with no window to close.
- Non-goals: storing the TMDb token or a webhook URL when the elevated store refuses (they are stored already and are
  read by name; a later change of them is a known limit); a task that runs while nobody is signed in; restarting an
  engine that stopped on its own; phase 5's tray application.
- Anti-goal: anything that types, stores or prints the owner's password for them.

## What the trial showed

Part 1 (2026-12-14, dummy values, in the logon session where the owner had typed `net use` on 2026-12-11):

- The mini PC uses plain UAC (`TypeOfAdminApprovalMode` 1), not Windows' Administrator protection.
- In that session the elevated side now lists and stores Credential Manager entries, which failed with 1312 on
  2026-12-11 before the owner's `net use`. So an elevated connection with an explicit login most likely gave the
  elevated half its credential store back, until the next sign-out or restart.
- An entry in lazymkv's format (generic, user name `lazymkv`, the UTF-8 value `user` newline `password`, persisted
  for the machine) stored at limited level is read by name, value equal, by the elevated side, which can also remove
  it. On 2026-12-11, in the refusing state, the elevated side also read lazymkv's own entries by name.
- DPAPI, at both scopes, works at both levels.
- A console program the task starts gets a classic console window (conhost, not Windows Terminal). Detaching from the
  console (`FreeConsole`) leaves that window open as long as the program runs; hiding it (`ShowWindow` with
  `SW_HIDE`) hides it.

Part 2 (in the state right after a sign-out and sign-in, before any `net use`) is recorded in
`docs/phase3/engine-start.md` when it has run.

## Approaches

For the share login (OR-3):

- **A, chosen: store lazymkv's share login from the side that is not elevated.** A new `lazymkvctl share-login`
  command, run in an ordinary Command Prompt, asks for the user name and the password and stores the same
  Credential Manager entry `secret set` would. The engine already reaches a share with its own session's access
  first and, when the share refuses that, connects with lazymkv's stored login (design part 6.1, P7), at each start.
  Only the storing was missing.
- B: the engine keeps the login in a DPAPI-protected file of its own, so `secret set` works unchanged. A second store
  for secrets, its access list and its tests: more to build and review for the same result.
- C: no build: after one `net use`, store the login with `secret set`. Every change of the password needs the
  `net use` again, and nothing tells the owner so.

For the window (OR-10):

- **Chosen: the engine hides its own console window when the task starts it**, with a new argument `--no-window`.
- `conhost.exe --headless` as the task's program: no flash, but the switch is undocumented, security tools flag it, and
  ending the task would end the console host, not the engine.
- The engine as a program with no console at all: console runs over SSH would no longer wait for it or show its
  output.
- A task that runs whether the owner is signed in or not: Windows would store the owner's password, and the engine
  would leave the desktop session that design part 3.1 puts it in.

For the trigger (OR-4) there is one way: a sign-in trigger.

## The design

1. **`lazymkvctl share-login SHARE`**, one of the commands lazymkvctl runs itself (no engine, no pipe), so it works in
   a prompt that is not elevated. SHARE is `\\server\share` or a root below it (read with `share_of`). It writes
   `user name for \\server\share: ` and reads a line, then `password (not shown): ` and reads a line with the
   console's echo off, and stores `user` newline `password` under the secret name `share:\\server\share` through the
   Credential Manager store the engine reads (`CredentialStore`). It refuses an empty user name or password and prints
   neither. On success it says the login is stored and that the engine uses it when the share refuses the engine's
   own access. When the store refuses with 1312 it says to run the command in a prompt that is not elevated. On Linux
   and macOS it says there is no Credential Manager in that build.
2. **`secret set` meeting 1312.** When the store refuses the engine's `secret_set` of a share's login with 1312,
   the engine's refusal adds that `lazymkvctl share-login` stores it from a prompt that is not elevated.
3. **`lazymkv-engine --no-window`.** The engine hides its console window first, before any start-up check, and then
   starts as before. A start-up refusal still goes to that console, now hidden; the task script's text says so and
   gives the command without `--no-window` to read it. On Linux and macOS the argument is accepted and the binary
   exits 1 as before.
4. **`scripts/engine-task.ps1`.** The task's action gets `--no-window` before `--data`. The task gets a sign-in
   trigger for the task's own user only, 30 seconds after the sign-in so the network is up. The settings stay (no time
   limit, priority 7, one instance). The script still starts the task at once after registering it.
5. **Documents.** `docs/phase3/engine-start.md` (the trial, the build, the rulings, the known limits, the install);
   spec part 4.1's and the phase 2 design's part 3.1 sentences on the task without a trigger and on the console window;
   the README's install steps.

## Known limits

- A window may show for a fraction of a second when the task starts the engine.
- If Windows ever hosts the task's console in Windows Terminal, hiding the console window would not hide Terminal's
  window. The trial found conhost.
- Any program of the owner's account can read lazymkv's stored login, as with every Credential Manager entry (design
  part 6.1).

## Left to the builder

The exact texts; how the prompt's echo is turned off behind a seam the tests can drive; the tests of each part.
