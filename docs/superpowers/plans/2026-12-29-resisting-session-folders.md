# Session folders that resist deletion: a short plan

**Status:** approved by the owner on 2026-12-29 ("Approve the plan"): the recommended answer to question 1, and one
draft pull request with pushes to it. The merge and any work on the Windows machine are asked for on their own.

**Goal:** after a hostile disc, lazymkv removes the session folder by itself wherever a user without raised rights can,
and goes on failing closed where that user cannot.

**Where it comes from:** `docs/menu-agent/runtime-step-5-acceptance.md`, "The answers of the seven new rows"
(krcm0209/lazymkv#133), and the owner's answer 4 to that step's plan. Wanted before release 0.1.

## What was found while planning

The proof removed two kinds of folder. Only the first way carries over to the runner as it is.

| Kind | How the proof removed it | In the runner |
|---|---|---|
| **Denied:** the folder's list denies the user | It set the list back, then removed the folder | Works for any folder of this kind, whatever is in it |
| **Ownerless:** the list takes the owner's rights away too | It deleted `f.txt` by its name, then the empty folder | The proof had made `f.txt` itself. The runner cannot list the folder, so it does not know the names in it. Only an empty one can go |

A disc's program can also give the file inside a list of its own. By Windows' rules the user cannot delete that file
even by its name (not tried). So no way without raised rights covers every ownerless folder.

## What the owner was asked

1. **An ownerless folder that holds files.**
   - **Recommended: it stays, as today.** It is noted, no menu is played, jobs go on without a map, and the documented
     `rmdir` in a raised prompt takes it away. Everything else is removed.
   - *The other answer:* the runner also watches the session folder while the menu plays and notes each new name, to
     delete by name later. That takes away the folder of the proof. It is more code, a program can get round it as said
     above, and Windows has a switch that ends such reports (KB5058189, off by default).
2. **GitHub.** One draft pull request from this branch, and pushes to it, so that CI can compile and test. Merging stays
   the owner's word.

## The change

- **`crates/platform`, a new file in `src/win`:** one function that opens up a session's folder tree. It goes from the
  session folder down, opens each folder by handle without following a link, and checks two things before it writes: the
  handle is a real folder, and its final path is the expected one below `WORK/run`. Then it gives that one folder a list
  with full rights for the user. A folder whose list it may not change is removed by its name, which works when it is
  empty. It never changes the list of a file, since a file can have a second name outside the session.
- **`crates/tools/src/menu_run/rebuild.rs`:** `removed_session` tries the plain removal first, as today. At the first
  "access denied" it calls that function once and tries again. The rebuild, the clearing of `uncleaned.txt` and the
  removal after a refused start all go through it. The list, its lines and the waiting times stay as they are.
- **Not touched:** `crates/menu-launch`, `crates/menu-proof`, the menu runtime, `Cargo.lock`, `lazymkvctl menu-remove`.

Two small differences from the proof's code:

- The list written is a plain one for the user alone, and not one worked out from the folder above. The folder is
  deleted a moment later, and this needs fewer calls.
- The folder is opened without the right to wait on it, which `CreateFileW` always asks for. Else a list that denies
  *everything* would keep the runner out, though the user still owns the folder.

As built, three things differ from the text above. None lets the runner do more:

- Each folder is opened by its one name from the open handle of the folder above it, as the launcher does. A link is
  then never on the way, so there is no final path to compare.
- The new list also keeps the administrators' and the system's rights. Else a raised prompt of another account could no
  longer remove a folder that stays.
- A folder of any kind that is no real folder (a link, a junction, another reparse point) is left as it is; the removal
  that follows takes the link itself away.

The review found one limit: a folder below a path longer than Windows' longest (32,767 characters) stays shut, and the
session stays noted. In the whole-session tests the ordinary removal is not shown to fail first; the tests of the
rebuild show that for the same lists.

## Tests, written first

CI's Windows account has raised rights, and there the lists did not hold the launcher up in step 4. So each test runs
its removal on a thread with a limited copy of the account's token, without the administrators' group and the
privileges. Each first shows that the plain removal fails with "access denied", so none can pass without a folder that
resists.

1. A denied folder with files, one that denies everything, and one inside another: gone after the rebuild, and gone
   after `clear_uncleaned`.
2. An empty ownerless folder: gone. One with a file: it stays, the session stays in `uncleaned.txt`, the next session is
   refused.
3. A denied folder that holds a junction to a folder outside, and a session folder that is itself a junction: the
   outside files and the outside folder's list are as before.
4. A whole session with the stand-in launcher that leaves a denied folder: the next session plays.

## Steps

1. The tests, pushed alone: CI must show them failing for the stated reason.
2. The change: the same tests pass, and all others still do.
3. The documents, once krcm0209/lazymkv#133 is on main and brought in here: `agent-harness.md`, `menu-command.md` (the
   rebuild), the later-work sentences of the step 5 notes, and the known limit B-I1 / A-M1 of the step 2 notes.
4. `packaging/release/gate.sh status` says `verified` for all three parts.
5. One review by a fresh subagent (Opus), its findings mended, then the owner is asked about the merge.

## What this will not show

No disc's own program and no real Windows sign-in is part of the tests. The step 5 tables showed on the Windows machine
that a user without raised rights may change such a list. A try there with the new build is a separate question to the
owner.
