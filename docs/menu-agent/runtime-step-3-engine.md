# The menu runtime in a release, step 3: lazymkv finds and uses it

These are the notes of step 3 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-27-menu-runtime-step-3.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). The notes of the steps before are
`runtime-step-1-build.md` and `runtime-step-2-launcher.md` ("the launcher's notes"), beside this file. The notes are
written for the owner and for whoever builds step 4.

Some words, as they are used here:

- **The menu runtime**: the driver that plays a disc's Java menu, two Java archives, and the runtime file that lists
  them with their SHA-256 values.
- **The first and the second form**: the runtime file's two forms, `lazymkv menu runtime v1` and
  `lazymkv menu runtime v2`. The first describes a user's own build, launcher included. The second is the release's.
- **The launcher**: `lazymkv-menu-launch`, which starts the driver inside a Windows container. "The container's profile"
  is the record that Windows wants before it starts one; ours is called `lazymkv.menu`.
- **The runner**: `lazymkv-menu-run`, which the engine starts with the signed-in user's ordinary rights.
- **The gate**: the checks the engine makes before it starts the runner for a job.
- **The programs' folder**: the folder that holds the runtime. **The menu work folder**: the user's own folder with the
  disc trees and the sessions. In the first form both are one folder.
- **A ruling**: a decision with its reason and its cost if it is wrong. The plan's are MR3-R1 to MR3-R28; those made
  while building are MR3-E1 to MR3-E22.
- "The Windows machine" is the one the earlier proofs ran on; "the development machine" does not run Windows. Discs are
  named d01 to d13 only.

**The result so far.** With the mode on and nothing set but the agent command, a job finds the runtime beside the
engine, finds the user's Java 8, has the container set up and plays its sessions through lazymkv's own launcher. This is
shown with stand-ins, by tests. On the Windows machine **all three proofs have passed,** each on one disc's real menu:
first the runner alone, then the installed engine with a job from the disc to its map, both with the stand-in agent, and
then a replay of that disc's scripted entries with Eclipse Temurin 8 in place of Oracle's Java 8. The launcher and the
runtime were put in place by hand. Nothing of this step reaches a release: no release holds the launcher or a runtime
until step 4.

How the pieces work now is told in two other documents, which this step brought up to date:
`docs/menu-agent/agent-harness.md` for a user who turns the mode on, and `docs/menu-agent/menu-command.md` for the files
and the command lines. These notes say what was decided and why, what is shown and what is not.

## What was built, and from what

| Part | Where | What it is |
|---|---|---|
| The runtime file's second form | `crates/tools/src/menu_run/runtime.rs` | Read beside an unchanged first form; one value serves both |
| The paths | `crates/tools/src/menu_run/places.rs` | Real paths, and the three things a path is refused for |
| The session in the second form | `crates/tools/src/menu_run/session.rs`, `launch.rs` | The launcher's command line, its whole last line kept, the tries at a busy launcher |
| The rebuild | `crates/tools/src/menu_run/rebuild.rs` | A session's folder made anew after each launch, and the list `uncleaned.txt` |
| The set-up | `crates/tools/src/menu_run/setup.rs` | The launcher asked for the container's profile |
| The Java lookup | `crates/tools/src/menu_java.rs` | Finds a 64-bit Java 8 by its files, and starts nothing |
| The runner | `crates/tools/src/menu_agent/` | The plan file's new form, the stage `set-up`, the menu work folder |
| The bound command | `crates/tools/src/menu_run/command.rs` | The state file's new form; what may not stand in an agent's work folder |
| The gate | `crates/engine/src/menu_runtime.rs`, `menu_map.rs` | Finds the runtime, the launcher and Java, checks the three paths, adds the access entry |
| The self-test | `crates/engine/src/selftest_menu.rs` | Four new rows, sixteen in all |
| The access entry | `crates/platform/src/win/container.rs` | The container's identity from its name, and one entry added to a folder's access list |
| The removal | `crates/ctl/src/menu_remove.rs` | `lazymkvctl menu-remove` |
| The developer's verbs | `crates/dev/src/cmd/menu_run.rs`, `menu_agent.rs` | `replay`, `bind` and `run` with a file of the second form |
| The stand-in runtime | `crates/fake-tools/src/menu_runtime.rs` | Answers as the real launcher does, for the tests |

The launcher's sources, the root `Cargo.toml`, `Cargo.lock` and the workflows were not touched, and no crate was added.
The platform crate asks for one more part of the Windows bindings it already uses (`Win32_Security_Isolation`).

**One job, in short:**

1. The engine finds the runtime file: the one `tool_paths.menu_runtime` names, else `menu-runtime\runtime.json` beside
   its own `bin` folder.
2. It checks the programs beside itself, the launcher among them, finds Java 8, and makes sure that the container may
   read the programs' folder. It starts neither the launcher nor Java.
3. It writes the plan file with what it found, and starts the runner.
4. The runner makes the menu work folder, checks the runtime's files against their hashes, and asks the launcher for the
   set-up.
5. It plays one session. When that session counts, the agent is started, and the rest goes as before.
6. After every session the session's folder is made anew, so that nothing a disc's program left is there for the next.

## The owner's answers to the five questions

The owner approved the plan on 2026-12-27 with all five recommended answers.

1. **The launcher's folder, or the launcher's code.** Windows loads one library, `userenv.dll`, for the launcher and
   looks for it beside the launcher first. Recommended: keep that folder unwritable by the user and leave the launcher
   as it is. The other answer: change the launcher, and run its tables and the first disc again. **Answer: as
   recommended.** The gate and `lazymkvctl menu-remove` refuse a launcher whose file or folder the user can write. The
   cost: this is a check of two access lists, not a property of the program. A folder that only some third account can
   write is not seen.
2. **Four sentences of the design.** Step 2 had found them inexact. Recommended: accept the plan's wording. **Answer: as
   recommended.** They stand in the design's parts 11, 12, 13 and 14, with a line in part 16, each with a dated note.
3. **The job on the Windows machine.** Part 1 runs the runner alone; part 2 installs this branch's build as that
   machine's engine and runs one disc. Recommended: part 2 waits until pull request 80 is merged and this branch holds
   it, and the build then stays installed. The other answer: part 2 moves to step 5. **Answer: as recommended.** Pull
   request 80 has been merged since, and the branch holds it.
4. **A session folder that cannot be removed.** Recommended: it stops the mode for that user until the folder is gone,
   so that no later disc meets what it left. **Answer: as recommended.** The cost: one disc whose program manages this
   costs every later map until the user acts. The question named one command, `lazymkvctl menu-remove`, as the way out.
   **As built that command alone does not always end it.** When the launcher itself cannot walk the folder (its known
   limit B-I1), its removal is refused too. The command's sentence then says to delete the menu work folder as an
   administrator and to run the command again (MR3-E19). `agent-harness.md` gives the command for that; what was tried
   of it and what was not is under "What was not proven".
5. **Which Java 8 plays the menus on a machine that has two.** The design took the registry's entry before `PATH`.
   Recommended: the newest update wins. The other answer: the registry stays first. **Answer: as recommended.** A Java
   named in `tool_paths.java` still wins over all. The cost: installing a newer Java 8 changes which one plays the
   menus, with no setting touched. The plan file and the self-test's row `menu_java` say which one it is.

One more yes was given that day, for a look at the Windows machine that changed nothing. It confirmed what the plan had
from memory: Java's home there holds a file `release` with `JAVA_VERSION="1.8.0_471"`, and the registry's entry for the
Java 8 runtime names that home.

## The plan's rulings (MR3-R1 to MR3-R28)

As built. None of them is the owner's beyond the five answers above. **"Changed"** after a ruling's name says that the
text the owner approved was another one: see "What changed in the plan after it was approved", after this list.

**Names and forms**

- **MR3-R1 (names).** The runtime file beside the engine is `menu-runtime\runtime.json`, the menu work folder
  `%LOCALAPPDATA%\lazymkv\menu-work`, the plan file's form `lazymkv menu agent job v2`, the state file's
  `lazymkv menu command state v2`, the new stage `set-up`, the command `lazymkvctl menu-remove`. Cost: step 4's lists
  carry these names.
- **MR3-R2 (the second form's keys).** Exactly `form`, `result`, `driver`, `libbluray` and `files`. The form is read
  before the keys, so each form is refused with its own words. Cost: none known.
- **MR3-R3 (one value for both forms).** The code knows a programs' folder and a work folder; in the first form they are
  one. The first form's arguments, lock and folders are as before. A file of the second form needs three places from its
  caller: the launcher, the menu work folder and Java's home. Cost: every use of the old root was touched once.

**The engine**

- **MR3-R4 (the lookup), changed.** A file named in settings wins and is taken as given. The one beside the engine is
  refused when its folder, or anything in it, is a link, can be written by the user or cannot be read. Cost: each path
  is judged alone, not the folders above it, as for the other programs.
- **MR3-R5 (what the gate reads).** The gate reads the runtime file for its form and its names only. The hashes are the
  runner's check before every session, and the self-test's. Cost: a changed file is seen by the runner and not earlier.
  The engine now reads a named runtime file of the first form itself too. So one that only your own sign-in can read, on
  a mapped drive letter say, is refused with the gate's sentence, and a damaged one gets the gate's line in place of the
  runner's.
- **MR3-R6 (the gate's order and sentences).** The order is in `agent-harness.md`. Two cases got a sentence that the
  design did not have: a runtime beside the engine that the user can write, and an access entry that could not be set.
  Cost: two more lines to document.
- **MR3-R7 (the Java lookup), changed.** The setting is the only candidate when it is set. Otherwise the registry's two
  entries for Java 8 and every folder of `PATH` are judged, and the highest update wins. A Java is judged by its files:
  the version by the text file `release`, 64-bit by the header of `jvm.dll`. Nothing is started, and who built it is not
  looked at. On `PATH` a Java counts only when the user can write nothing that decides which Java runs: the program, the
  home, its `bin` and `bin\server`, `jvm.dll`, and the `release` file with its folder. Cost: a Java 8 without a
  `release` file is taken only when the registry names it.
- **MR3-R8 (paths), changed.** The runtime's folder and Java's home are handed on as their real paths, since the
  launcher refuses a path through a link; the runner makes the menu work folder's path real. A path is refused when it
  has a letter outside ASCII, when it has a `;`, or when it is too long: more than 100 characters for the menu work
  folder, 200 for the other two and for a session's folder. One that is not valid text is refused too (MR3-E1). Cost: a
  user whose account name has such a letter, or is very long, gets no maps. The three bounds are the plan's guess at
  what leaves room under Windows' limit.
- **MR3-R9 (the plan file).** Four new keys, `launcher`, `java_home`, `java_version` and `menu_work`, all null for the
  first form. The design had foreseen one. Cost: a plan that an older engine left in a job's folder is refused.
- **MR3-R10 (the access entry).** One entry on the `menu-runtime` folder beside the engine: read and run, for the
  container's identity, passed on to what lies below. The engine adds it when it is missing, at its start with the mode
  on and at the gate of each job. It never adds one to a folder that a setting names, and never takes one away. Cost: a
  standing change to one access list, made by a program with raised rights.

**The runner and the launcher**

- **MR3-R11 (the set-up at every job).** It is safe to repeat. Only exit 0 with a line that begins `SBRUN setup ok `
  and has no `left_out=` counts. It is ended after 60 seconds. Cost: about one more process start a job.
- **MR3-R12 (the launcher's arguments).** Those of step 2's proof; the four limits on memory and space keep the
  launcher's defaults. Cost: none known.
- **MR3-R13 (the whole last line is kept), changed.** It goes into the session's folder as `launch.txt` and is copied
  into the run's folder at the end, only from a rebuilt folder or the runner's copy: anywhere else a file of that name
  is the disc's program's own. A line with `left_out=` is a test build's and is refused. With `ran=1` the session ran,
  since the launcher failed only after the program had ended. A line with `program_rc` and no `ran=1` holds the
  program's own code, so that session ran too. In both cases it did not run when `program_rc` is 66, which says that
  Java did not start. Cost: one more small file a session.
- **MR3-R14 (a busy launcher), changed.** It is started again every second for at most 30 seconds. Cost: something that
  keeps the user's lock longer costs that job its map.
- **MR3-R15 (the rebuild), changed.** After every launch lazymkv copies the few files it keeps, deletes the session's
  folder and puts the copy in its place. The session is written into `uncleaned.txt` before its folder is made, so a
  runner that is ended in between leaves a name, and the next session deletes that folder first. Cost: question 4; and a
  session's `state` folder and the driver's cache are gone afterwards.
- **MR3-R16 (after `revoke=failed`).** The launcher could not take its grants back. The rebuild is the deletion that its
  notes ask for. Cost: none beyond MR3-R15.
- **MR3-R17 (180 seconds), changed.** The launcher gets 180 seconds outside its own cap; a launcher of the first form
  gets 60 seconds. The wait after a role that was ended in a session is the session's seconds and 270 more. Cost: a
  stuck launcher holds a role two minutes longer. The number was a guess; the runner's proof on the Windows machine
  has since measured at most 0.506 seconds (see "The proofs").
- **MR3-R18 (the runner's lock).** It stays `run\session.lock`, now in the menu work folder. Cost: none known.
- **MR3-R19 (the state file), changed.** Three new keys and a new form. What the command trusts may not stand in the
  agent's work folder, and these three places and the programs' folder joined that rule. Cost: a state file of the first
  form is refused; none lives longer than its run.
- **MR3-R20 (a map's `made` block).** It gets libbluray's version from the runtime file, and Java's from the plan file,
  where the engine wrote what it read. The design said the runner reads Java's version, but the session's log does not
  hold it. Cost: the map shows what the file `release` says, not what the running Java reported.

**The command, the tools, the tests and the documents**

- **MR3-R21 (the self-test's rows), changed.** They only read, and all pass while the mode is off. Cost: step 4's smoke
  run must read a row's path and detail, since a pass alone says nothing there.
- **MR3-R22 (`lazymkvctl menu-remove`), changed.** It works without the engine and refuses raised rights, since it
  deletes a folder that the user can write. It leaves the runs' folders and the access entry. Cost: a user at a raised
  prompt has to open an ordinary one.
- **MR3-R23 (the developer's verbs).** `replay`, `bind` and `run` take `--launcher`, `--menu-work` and `--java-home`. A
  replay's lines name the launcher's cause, exit, memory and station. Cost: three more options.
- **MR3-R24 (the stand-in).** It answers in the launcher's three forms. Cost: a change of the launcher's answers must be
  made there too.
- **MR3-R25 (the launcher is unchanged), changed.** Its inputs' digest is `main`'s, before and after this step:
  `ce18a56e8381a299b4abbf16cf4d63b1fd8bc37bd89603ad74d164b157ec9123`. It is another value than step 2's proof has,
  because pull request 84 moved the crate `windows-sys` on `main`. A launcher with this digest has run on the Windows
  machine in all three proofs there (one disc), after the launcher's notes were written. Names that the launcher owns
  are repeated here and held equal by tests. Cost: two names written twice.
- **MR3-R26 (the documents).** They say what is true after this step: no release carries a runtime yet. Cost: two of the
  design's changes to other documents are made in step 5.
- **MR3-R27 (no drawing).** None was added. Cost: none.
- **MR3-R28 (Temurin 8).** Until the first disc has been replayed with it on the Windows machine, the documents say
  "Java 8, 64-bit" and name no build. Cost: one more sitting there. That replay passed on 2026-12-28 (see "The
  proofs"), and the documents now name Temurin 8 as the recommended one.

## What changed in the plan after it was approved

The owner approved the plan as it stood in this branch's commit `8878c127`. The table holds the places where what was
built is not what that text said, or where that text said less than the owner needs to know. Smaller points follow it.
**The owner accepted them all on 2026-12-28** ("Accept all"), after the 16 places had been listed in plain words.

| Place | What the approved text said | What was built | Why |
|---|---|---|---|
| MR3-R4: the runtime beside the engine | It is skipped when the user can write one of four things: the folder, the runtime file, a file it names, the folder `java` | It is refused with a line of its own. Everything below the folder is looked at, and a link there refuses it too (MR3-E15) | MR3-R6 and the gate's table of the same text already gave the case that line. Windows passes the access entry on through a link, and a list of places can miss one |
| MR3-R7: a Java on `PATH` | The user must not be able to write its `bin` folder and the program | Java's home, `bin\server`, `jvm.dll` and the `release` file with its folder are held to that too, and the `PATH` folder is made a real path first | A program without raised rights could else choose which Java plays the menus |
| MR3-R8: paths | A path is refused for a letter outside ASCII, a `;` or its length | A path that is not valid text is refused too, with a sentence of its own (MR3-E1) | Turned into text it would name another folder |
| MR3-R13: whether a session ran | With `ran=1` it ran, whatever the cause | Not when `program_rc` is 66. A line with `program_rc` and no `ran=1` also counts as run, whatever the cause, unless the number is 66 | 66 says that Java did not start, so no menu was played. The launcher says that `program_rc` without `ran=1` is the program's own code |
| MR3-R13: `launch.txt` | The launcher's line is written into the session's folder | Not for a session that left a process running (MR3-E7). It is copied into the run's folder only from a rebuilt folder or the runner's copy | That process may hold the folder, so it is not touched. In a folder that was not rebuilt, a file of that name is the disc's program's own |
| MR3-R15: the list `uncleaned.txt` | A session is written there when its folder could not be deleted, or when it left a process | It is written there before its folder is made, and taken out after a good rebuild. When the list cannot be written, or holds a line that is no session's name, no session is played (MR3-E4) | A runner that is ended in between would leave a folder that nothing names |
| MR3-R15: which files are kept | Every `.png` of the session's folder, by the text of Task 4, where the ruling said only the converted ones. A file that is not plain is left out without a word | Only the pictures that lazymkv converted (MR3-E5). A file that is refused is named in `left-out.txt`, the run says that not all logs were kept, and that job's session folders stay (MR3-E6) | A disc's program can write a picture of its own, and a log must not go missing in silence |
| MR3-R15: when the copy fails | The session is written into `uncleaned.txt`, so the next session deletes its folder. That its logs go too is not said | The same. The logs are lost, and the job's record does not say so (MR3-E8) | To count these as "not kept" would leave a job's folders behind after every command that is ended at its time stop |
| MR3-R14 and MR3-R17: the tries at a busy launcher, and the wait after a role | 30 tries, one a second. The wait is the session's seconds and 240 more | The tries also end 30 seconds after the first (MR3-E2). The wait is 270 more | The tries can put the launch off by 30 seconds, which the wait has to cover; a number of launches alone can take longer |
| MR3-R19: what may not stand in an agent's work folder | The launcher, the programs' folder, the menu work folder and Java's home | The same, and a link in the work folder counts as inside it wherever it leads. The work folder may not lie inside Java's home either (MR3-E13) | The agent could turn such a link |
| MR3-R21: the self-test's rows | `menu_runtime`, `menu_launcher` and `menu_java` do not look at the three paths. For a runtime file of the first form only the launcher's row says `not needed` | They hold the runtime's folder, the menu work folder and Java's folder to the gate's rules, so they can fail with those reasons too. For a file of the first form `menu_java` passes as not needed, and so does `menu_access` when no setting names the file (MR3-E18) | With an account name outside ASCII every row would pass while every job is refused. A file of the first form names its own Java |
| The line of a failed first session | The launcher's own last words, or `no line` | For a session that was refused, the refusal's own sentence (MR3-E12) | It tells a test build, a folder that could not be cleared and a launcher that did not start apart |
| Question 4 and MR3-R22: the way out | One command, `lazymkvctl menu-remove`, ends the state in which a session's folder cannot be removed | When the launcher cannot walk the folder, the command is refused, and its sentence says to delete the menu work folder as an administrator and to run it again (MR3-E19). It says so only after a failure of the launcher, not a refusal, and only for a folder that was there before the command. The command to type is in `agent-harness.md`; it was not tried on a folder whose access list resists deletion | In the case of its known limit B-I1 the launcher refuses its removal as well as every launch. The approved text named only the launches |
| MR3-R21: the access row's words | `missing; the next job with the mode on sets it, and so does a restart of the engine` | `missing; with the mode on, the next job or the engine's start sets it` | With the mode off a restart sets nothing |
| `menu-remove`: a launcher that does not start | `the set-up could not be removed: <the launcher's last line, or "no answer">` for everything but busy | `the set-up could not be removed: lazymkv-menu-launch could not be started (error <n>)` | A program that never ran gave no answer to speak of, and the number says why |
| MR3-R25: the launcher's digest | `74064ab91460e912f12438f5863962ac196274d3b5464e494b30e3c2bce74e60` | `main`'s, `ce18a56e8381a299b4abbf16cf4d63b1fd8bc37bd89603ad74d164b157ec9123` | Pull request 84 moved the crate `windows-sys` on `main` meanwhile. The rule itself stands: this step changes nothing that the digest covers |

Smaller points that the approved text left open or put a little differently:

- the session folder of a test build of the launcher is deleted (MR3-E3), and a held file is waited for up to five
  seconds where any other failure of a deletion, a move or a read is tried ten times (MR3-E9);
- `kept` is emptied under the session lock (MR3-E10), and the runner makes the folder `disc` (MR3-E11);
- a program in `tool_paths.java` that belongs to no Java folder has a sentence (MR3-E14);
- the runtime's real path is worked out once (MR3-E16), and the engine's start does not wait for the access entry
  (MR3-E17);
- an argument after `menu-remove` gives an argument error and not the usage text, and a work folder that the command
  made itself goes again when the launcher refuses (MR3-E19);
- three new sentences: `the work folder could not be written` (a session),
  `the launcher, Java's folder and the menu work folder must be absolute paths` (the bound command), and
  `the folder <path> cannot be used: its path cannot be read, or it is on the network` (`menu-remove`);
- the developer's verbs tell a usage error from a refusal and make the folders real paths (MR3-E20), and `menu run`
  leaves a map's Java version empty (MR3-E21).

The plan's lines of the stand-in's answers, and some tests' names, waits and expectations, were corrected too, most of
them after the launcher's source; nothing outside the tests depends on them (MR3-E22).

## Rulings made while building (MR3-E1 to MR3-E22), accepted by the owner

The owner accepted them on 2026-12-28 ("Accept all"). The question listed in plain words what the 16 places above did
not already say. It also named three small faults that are left in:

- `uncleaned.txt` itself is removed with one try, so while another program holds it, one session is lost;
- after one rare failure of `menu-remove`, its sentence still names a way out that does not help;
- a test with a time limit of zero may fail once on a machine that stands still for a moment.

**A session**

- **MR3-E1 (paths are text).** A path that is not valid text is refused with `a path of the runtime is not plain text`.
  Why: turned into something near it, it would name another folder. Cost: such a folder cannot be used.
- **MR3-E2 (the tries end by number and by time).** At most 30 launches, and none more than 30 seconds after the first.
  The mark that makes the next command wait counts these 30 seconds, so its grace is 270 seconds. Why: a launch takes
  time of its own, so a number alone could last longer than the mark. Cost: a role that was ended in a session is waited
  for 30 seconds longer.
- **MR3-E3 (a test build's folder).** The session folder that a test build of the launcher played in is deleted. Why: it
  was played with a part of the containment left out. Cost: nothing of it is left to look at.

**The rebuild**

- **MR3-E4 (the list's form).** A line of `uncleaned.txt` is a session's two or three plain names. A line of another
  form, or one whose path goes through a link, deletes nothing and holds every session back. Why: the runner must never
  delete a folder that the line's writer did not mean. Cost: a damaged list stops the mode until the user acts.
- **MR3-E5 (which pictures are kept).** Only those that lazymkv itself converted in that session. Why: any other picture
  is the disc's program's own file. Cost: none known.
- **MR3-E6 (a file that is there but refused).** It is named in `left-out.txt` in the session's folder, and the run then
  says that not all logs were kept. A file that cannot be read makes the whole copy fail. Why: a log must not go missing
  in silence. Cost: that job's session folders then stay in the menu work folder; no later job removes them.
- **MR3-E7 (three failures are answered differently).** When the copy fails, the old folder stays as it is. When the old
  folder cannot be deleted, the copy stays under `kept` and the job's end takes the logs from there. A session that left
  a process is not rebuilt at all, since that process may hold the folder. Why: each keeps as much as it safely can.
  Cost: the last kind has no `launch.txt`.
- **MR3-E8 (one gap left as built).** When the copy failed, or the runner was ended before the rebuild, the next session
  deletes the folder with its logs, and the job's record does not say so. A disc's program might cause it on purpose, by
  making its log unreadable. Why it was left: counting these as "not kept" would make every command that is ended at its
  time stop leave the job's folders behind. Cost: such a session's log is lost without a word.
- **MR3-E9 (the tries).** When Windows says that another program holds a file or folder (its errors 5, 32 and 33), a
  deletion or a move of the rebuild is tried every 100 milliseconds. One rebuild waits at most five seconds in all for
  that, and so does one clearing of the list; it is the rule that the copy of a disc's menu files already has. Any other
  error of a deletion or a move, and an error of a read, is tried 10 times, 10 milliseconds apart. Why: a scanner may
  hold a new file for some tenths of a second, and a tenth of a second of tries then ended a whole run with no map.
  Cost: a folder that really cannot be deleted takes five seconds to give up, in the rebuild and again before each later
  session, and a cancel is not looked at meanwhile. The wait after an ended role does not count these seconds.
- **MR3-E10 (`kept` is emptied at a job's start).** The runner removes the folder whole, under the session lock. Why:
  copies of earlier jobs are of no use to this one. Cost: a job of another run folder on the same menu work folder loses
  its copies too; only a developer's own set-up has two.

**The runner and the command**

- **MR3-E11 (the folder `disc`).** The runner makes `disc` in a new menu work folder. Why: the disc tree's maker expects
  it to be there. Cost: none.
- **MR3-E12 (the words of a failed first session).** The line says the launcher's own last words, or `no line`, or, for
  a session that was refused, the refusal's sentence. A cancel during the set-up is recorded as the
  launcher's failure. Why: the cause is what a report needs; a cancelled job writes no line at all. Cost: the end record
  of a cancelled run names the wrong cause.
- **MR3-E13 (links in the agent's work folder).** Every trusted path is looked at as it is spelled and as it resolves. A
  link that stands in the agent's work folder counts as inside it wherever it leads, and so does a link that cannot be
  resolved. The agent's work folder may not lie inside Java's home either. Why: the agent could turn such a link. Cost:
  one case is not seen (see "Known limits").

**The engine**

- **MR3-E14 (which refusal of a Java is said).** The version is judged before 64-bit, and when no Java passes the line
  is about the first one looked at. A program in `tool_paths.java` that belongs to no Java folder gives
  `the Java found does not say its version`. Why: one sentence is enough for one line. Cost: a user with several unfit
  Javas hears of one.
- **MR3-E15 (the whole runtime folder is walked).** Not a list of places, as the plan first had it. Why: Windows passes
  the access entry on through a link below the folder, and a list can miss one. Cost: a handful of checks more.
- **MR3-E16 (one real path).** The runtime's real path is worked out once and used for the bounds, the plan file and the
  access entry. Why: worked out twice, it could name two folders. Cost: none.
- **MR3-E17 (the engine's start).** The entry is added beside the start, which does not wait for it; a stop of the
  engine does wait. What stands in the way is one line in the engine's own log for each start, also when there is no
  runtime. Why: a user who turned the mode on wants to know. Cost: one line a start.
- **MR3-E18 (the self-test's rows).** When no runtime is found, the first row says why and the other three fail with
  `no menu runtime was found`. For a file of the first form the launcher's and Java's rows pass, since it names its own.
  The rows also hold the three paths to the gate's rules. Why: with an account name outside ASCII every row would else
  pass while every job is refused. Cost: three more ways for a row to fail. The runner, the menu tool and the text
  recognition worker have no row.

**The tools and the tests**

- **MR3-E19 (`menu-remove`).** When the launcher's removal failed over a folder that was there already, the sentence
  names the way out: delete the folder as an administrator, then run the command again. The command makes the menu work
  folder when it is gone, because the launcher needs it, and takes the one it made away again when the launcher refuses.
  It looks at the launcher's locks and not at the runner's. Why: question 4 promised a way out, and in that case the
  command alone is none. Cost: a user who runs it between two sessions of a job costs that job its map; the document
  says to run it while no job is running.
- **MR3-E20 (the verbs' faults).** Some of the three options without the others is an error of the command line. A file
  of the wrong form for the options is a refusal of the verb. The folders are made real paths; their length is left to
  the launcher. Why: a developer may want to see the launcher's own refusal. Cost: none.
- **MR3-E21 (`menu run` and Java's version).** On a file of the second form the verb writes no Java version into the
  map. Why: it takes Java's folder as given and reads nothing from it. Cost: such a map's `made.java` is null.
- **MR3-E22 (the stand-in's answers).** Where the stand-in's older answers differed from the real launcher's, its second
  form follows the launcher's notes. Why: a test should meet the answer that the machine gives. Cost: the first form's
  tests keep the older answers.

## Every fixed sentence, and where it is written

"Harness" is `docs/menu-agent/agent-harness.md` and "command" is `docs/menu-agent/menu-command.md`.

| Sentences of | Where |
|---|---|
| the runtime file, both forms | command, "The sentences of a file that does not read" |
| a session that is refused | command, "The layout (ST-7)" |
| the runner's stages `runtime` and `set-up`, and the first session's cause | command, "The runner `lazymkv-menu-run`"; for a user, harness, "The `menu map:` lines" |
| the plan file's check | command, "The runner `lazymkv-menu-run`" |
| the binding and the state file | command, "`menu bind explorer\|checker DIR ...`" |
| `replay`, `bind` and `run` with the second form | command, "A runtime file of the second form (MR3-R23)" |
| the gate, Java, the three paths and the access entry | harness, "The `menu map:` lines" |
| the engine's own log | harness, below the same table |
| the self-test's four rows | harness, "The self-test's four rows" |
| `lazymkvctl menu-remove` | harness, "Taking the mode's set-up away" |

Three sentences of the rebuild are for the code alone and reach no log: `the session's files could not be copied`,
`the session's folder could not be deleted` and `the session's files could not be put back`.

## The proofs

**The tests on the development machine (2026-12-27).** Run crate by crate as the parts were built, each with no failure.
Later fixes changed some of these counts; CI's are the ones that stand.

| Tests | Passed |
|---|---|
| `lazymkv-tools` | 443 |
| `lazymkv-dev` | 649 |
| `lazymkv-ctl` | 219 |
| `lazymkv-platform` | 124, and 2 ignored |
| `lazymkv-engine` | 541, and 2 that start the program itself |
| the engine over its pipe (`engine_ipc`) | 158 |
| the engine's whole jobs with the mode on (`engine_menu_map`) | 17 |
| the runner's jobs (`menu_agent_job`) | 30 |
| the agent's runs (`menu_agent_run`) | 32 |
| the bound command (`menu_command`) | 35 |
| the replays (`menu_replay`) | 23 |
| the removal (`menu_remove`) | 2 |

The whole workspace was not run there at the end; CI does that. The code for Windows was type-checked there and not run.

**The whole job, with stand-ins.** Five of the 17 tests lay out a release's tree and set nothing but the agent command:

- a job makes its map; the plan file has the new form and the four places; the access entry is added once; the map names
  libbluray 1.5.0 and Java 1.8.0_471; and afterwards the menu work folder holds no disc tree, no session, no copy and no
  `uncleaned.txt`;
- without a Java 8 the job says so and goes on without a map;
- a container profile that is refused gives its line, with the call and the error;
- a first session that the launcher fails names the launcher's cause;
- a tree without a runtime says that none was found.

**CI** on commit `e8659c5d` (2026-12-28 UTC) was green on all three systems, and so were CodeQL and the release
workflow's dry run:

| System | Passed | Failed | Ignored |
|---|---|---|---|
| Windows | 6154 | 0 | 15 |
| Ubuntu | 6024 | 0 | 6 |
| macOS | 5974 | 0 | 6 |

- The dry run's package, `lazymkv-release-dry-run`, is 87,988,881 bytes, SHA-256
  `fe13ab1978af9ccdbe6113351faa567135959507d9b0971a8bb42085939de893`.
- In the run before, on `d14665e9`, Ubuntu and macOS were green and Windows failed one test,
  `a_pending_copy_is_retried_at_the_cleanup_pass_of_an_idle_engine`, where its job stopped. The test is in an area that
  this branch does not touch. One line was missing from a job's log; the cause is not proven. It passed in the runs
  before and in the run on `e8659c5d`.
- The workflow `menu-runtime` never started on this branch by itself. `menu-launch` ran once, on `f0fc10ea`, green,
  because the merge of `main` before it brought a change of the launcher's inputs that `main` had made. This step's own
  commits change none of its paths.

**What must not have moved.** The launcher's inputs' digest is the one in MR3-R25, and nothing differs from `main` under
`crates/menu-launch`, `packaging` and `.github`, nor in the root `Cargo.toml` and `Cargo.lock`.

**The Windows machine.** All three have been run.

- **The runner alone, with a staged tree: passed (2026-12-28 UTC), 13 of 13 checks,** on d08 with the stand-in agent.
  The programs were the packages that CI built on `e8659c5d`, with the launcher and the runtime from a `menu-launch` run
  on `main` with the same inputs' digests. They stood in the release's layout, in a folder that the user cannot write,
  with a `runtime.json` of the second form; every file's hash was equal on both ends and the access list was read back.
  The container's access entry was set by hand for this proof. A one-off raised task started the runner with the user's
  ordinary rights through `lazymkv-dev menu user-start`.
  - The end record says `ok` at `finish` after 2197 seconds. The set-up made the container's profile without raised
    rights, and the menu work folder is the user's own.
  - The map equals the map of that disc from the earlier Windows proof (`step-5-engine-step.md`) outside `made`, and its
    6 pictures and 8 scripts are equal too. `made` names libbluray 1.5.0, Java 1.8.0_471 and this driver's hash.
  - No program and no task was left. The menu work folder held no disc tree, no session, no `kept` and no
    `uncleaned.txt`.
  - The first session's launcher ended with 0, and `launch.txt` of the explorer's first session says `cause=exit`, as
    does each of the 46 session lines. There were 30 sessions of the explorer, 3 of the checker, 12 replays and 1 play,
    and the first session, whose folder the runner removes itself.
  - Over the 46, a launcher's life less its line's `seconds` was at most 0.506 seconds, against the 180 seconds of
    MR3-R17. `peak_mb` was at most 350, and `station` was `new` in all 46. A watch on that machine noted how long each
    launcher process lived, since the runner writes whole seconds, and only for the explorer.
  - 475 files were fetched and compared on both ends.
  - Where it differed from the plan's words: the stand-in agent stood in a folder of its own, since Windows looks in a
    program's own folder first and would have started the menu tool that is not bound to a role; the run's home lay in
    the user's own local data, since the staged folder is closed to the user; the first session's `launch.txt` was not
    there to read; and the two archives' and the driver's hashes are those of `packaging/tools.json` (step 2 changed the
    driver after step 1's notes).
- **The engine and one disc: passed (2026-12-28 UTC), 17 of 17 checks,** on d08 with the stand-in agent. The installed
  engine was the package that CI built on `e8659c5d`. The launcher and `menu-runtime` were laid into its tree by hand,
  as step 4's release will ship them.
  - The install: the engine was away 12.9 seconds, the records of all 21 jobs did not change, and 23 of 23 files were
    equal by hash.
  - The self-test ran three times. With the mode off all 16 rows pass. With the mode on, before a restart, only
    `menu_access` fails, with `missing`. After a restart (away 4.7 seconds) all 16 pass, because the starting engine
    itself set the access entry.
  - The lookup found the runtime and the launcher beside the engine, and Java 1.8.0_471, the home that the registry
    names. No setting named any of the three.
  - The job: from the disc going in to rest about 97 minutes (01:54Z to 03:32Z). Of that the rip took about 52 minutes
    and the agent run 1683 seconds. The map equals the runner's proof's map outside `made` and the job's name. Decide
    used it for the one title. The engine's own run made the container's profile and the menu work folder, which is the
    user's own.
  - There were 46 sessions, each with `cause=exit` and `station=new`, and `peak_mb` was at most 334. Nothing of the run
    was left: no program, no disc tree, no session, no `kept` and no `uncleaned.txt`.
  - 637 files were fetched and were equal on both ends.
  - The job then waited for a review for one reason, `path_collision`: the film was in the test library already, from
    an earlier run. That had been foreseen and is not a fault of the menu step.
  - One read of the script that watched the job had no answer within 300 seconds while the rip ran. Another read, some
    minutes later, took 2.7 seconds. This is not explained. The engine went on.
  - `lazymkvctl menu-remove` was run afterwards from the installed tree, with the user's ordinary rights. It ended with
    0 and said its two lines, and the profile, the menu work folder and the lock file were read back as gone. It left
    the runs' folder and the access entry, as it says. The launcher's own removal had done the same for the profile and
    its lock file after the runner's proof, also not raised.
- **Temurin 8 in place of Oracle's Java 8: passed (2026-12-28 UTC), 8 of 8 checks,** on d08. `lazymkv-dev menu replay`
  played all 7 scripted entries of the disc's map, once each, with the first proof's runtime of the second form and its
  launcher, the user's own menu work folder and Temurin's home, in the signed-in session and not raised.
  - `REPLAY ok entries=7 equal=7`. Each line says `cause=exit` and `rc=0`, and all 7 logs name Temurin's home and no
    other Java.
  - The Java was Temurin 8u514-b01, the JDK's `.msi`, installed for the machine by hand. Oracle's 1.8.0_471 stayed
    installed.
  - The installer put Temurin's `bin` at the first place of the machine's `PATH`, so the plain word `java` and `.jar`
    files went to Temurin. The registry's `JavaSoft` key stayed Oracle's. The machine's `JAVA_HOME` named Temurin
    afterwards, though Adoptium's page does not list that as a default. Whether it was chosen in the installer is not
    known; the lookup does not read `JAVA_HOME`.
  - The lookup took Oracle's Java before the installation and Temurin's after it, by the rule that the highest update
    wins. The registry's key named Oracle's, so Temurin was found on `PATH`.
  - A restart of the engine's task (4.3 seconds away) was enough for the engine to see the new `PATH`, without a new
    sign-in. The self-test then passed all 16 rows, and both `menu_java` and the older row `java` name Temurin.
  - The 7 sessions took 261.7 seconds, against 254.4 with Oracle's Java in step 2. `peak_mb` was 334 to 342, and
    `station` was `joined` in all 7 (recorded, not judged).
  - 38 files were fetched and were equal on both ends.
  - It does not show other discs, a whole agent run with Temurin (only stored scripts were replayed), or a removal of
    Temurin.

## What was not proven

- **Only part of the engine's own wiring has run on the Windows machine.** The tests give the engine made-up parts for
  the registry, the access entry and the start of the runner, and no test goes through the wiring that the shipped
  engine uses. The proof with one disc went through it once, where everything was in order. These were not run there:
  a refusal of the gate, a Java named in `tool_paths.java`, and a job that finds the access entry missing and sets it
  itself (the engine's start had set it). Oracle's folder on that machine's `PATH` is not named `bin`, so that job's
  Java can only have come from the registry. A Java found on `PATH` was seen there through the self-test alone, with
  Temurin; no job has run through the engine with one.
- **Temurin on one disc, by replay only.** No other disc and no whole agent run has played with it, and it was not
  removed again.
- **One disc, a stand-in agent and a tree put together by hand.** No agent program of a user, no second disc and no
  release's own tree has run through this step's wiring there.
- **How long the set-up's own launcher takes** was not seen. The 180 seconds of MR3-R17 were measured against the
  sessions of one run on one disc.
- **Whether a contained program can rename its own session folder** was read from the rights that the launcher grants
  (no right to delete the folder), and not tried.
- **A folder with an access list made to resist deletion** was not tried. It is one of the four tries that step 2 left
  for a Windows machine before a release.
- **How an administrator deletes the menu work folder** is shown in part. A test in CI on Windows ran `rmdir /s /q`
  on a folder that holds two junctions to a folder outside it, one of them a level deeper. The folder and the links
  were removed, and every file outside stayed as it was. The test ran on a hosted runner, whose account is an
  administrator. The log does not show whether the test could also make symbolic links, so nothing is claimed for them.
  A folder whose access list resists deletion was not tried. `agent-harness.md` gives the command and says what to do
  when it is refused.
- **One sentence has no test:** `the menu runtime's folder cannot be used: its path cannot be read`, as the developer's
  verbs say it.

## Known limits

- **A session's logs can be lost without a word** (MR3-E8).
- **A session that left a process has no `launch.txt`** (MR3-E7).
- **An account name with a letter outside ASCII, or a very long one, gives no maps** (MR3-R8). The line says so.
- **A Java 8 on `PATH` in a folder that the user can write is passed over** (MR3-R7). It can be named in
  `tool_paths.java`.
- **After Java is installed the engine must be restarted** when that Java is found on `PATH`, since the engine keeps the
  `PATH` it was started with. With Temurin on the Windows machine a restart of its task was enough.
- **Uninstalling Temurin can leave lazymkv without a Java 8.** Temurin's installer has an optional feature, off by
  default, that writes the registry keys of Oracle's Java (`JavaSoft`). Adoptium's installation page says that after
  Temurin is uninstalled, Oracle's Java has to be reinstalled to get its keys back. In that state the lookup may find no
  Java 8 at all: from `PATH` it takes only a folder that is named `bin` once any link is followed, and Oracle's own
  folder `javapath` is not. The way out is to reinstall Oracle's Java 8, or to name the Java program in a Java 8's own
  `bin` folder in `tool_paths.java`. None of this was tried.
- **Whether the user can write a path is judged for that path alone** (MR3-R4), and only for the signed-in user.
- **Windows passes the access entry on through a link below the folder.** That is why a link there is refused. It is
  looked for at the gate's beginning, and a job may then wait for another job's run before the entry is added; whoever
  could place a link there in between is an administrator already.
- **One link is not seen** (MR3-E13): one outside the agent's work folder that leads to a link inside it, which leads
  out again.
- **`lazymkv-dev menu` options must be written out further than before.** A shortened `--j`, `--l` or `--menu` could now
  mean two options and is refused.
- **`lazymkvctl menu-remove` does not see a job between two sessions** (MR3-E19).
- **The access entry is looked at on the runtime folder's own list only** (MR3-R10). A file below with a protected list,
  a file moved in with its old list, or an engine that is ended while Windows hands the entry on, leaves a tree that the
  self-test calls good and whose first session fails. The way out is to put the release's `menu-runtime` folder there
  anew.
- **A job cut short on a runtime file of the first form can leave files for good.** When lazymkv uses another runtime
  afterwards, nothing removes that job's disc tree and sessions, under `disc` and `run` in the folder that the old
  runtime file names as `root`.

## What step 4 takes from this one

- **The tree.** A release gains `bin\lazymkv-menu-launch.exe` and `menu-runtime\` with the driver, `java\` and
  `runtime.json`, which the assembly writes in the second form (the keys of MR3-R2). The lists to change are in
  `.github/workflows/release.yml`, `packaging/release/assemble.ps1`, `packaging/release/gate.sh`, and
  `scripts/engine-task.ps1` with the test that holds it.
- **The smoke run.** With the mode off the self-test's four rows pass whatever they find. So it must read the path and
  the detail of `menu_runtime` and `menu_launcher`, not whether they pass.
- **From step 2, unchanged:** the launcher's digest in the manifest, the gate's check of it, `verified`, and the
  launcher built in a cargo call of its own. Of the launcher's build of today's digest, only this step's three proofs,
  on one disc, have run on the Windows machine (MR3-R25); step 2's tables have not been run with it.
- **The four tries on a Windows machine before a release.** The rebuild answers two of them from the caller's side: what
  a program leaves, and a folder that cannot be deleted. Still to be tried is whether a folder that takes its owner's
  rights away can be deleted after its access list has been taken back. With it goes one more try: whether the command
  that `agent-harness.md` gives an administrator, `rmdir /s /q`, deletes such a folder. Its result goes into
  "Taking the mode's set-up away" there.
- **For the installer of phase 5.** The launcher's folder must not be writable by the user. The uninstaller calls
  `lazymkvctl menu-remove` as the user, not raised, and before it deletes the programs. The user's lock file lies
  outside the menu work folder.
- **For step 5.** The README, the item "The release's runtime" in `step-5-engine-step.md`, and the spec's row, which
  says "installed by hand" until a release ships the runtime.

## Open with the owner

Nothing of this step. The owner accepted what was built differently from the plan, and MR3-E1 to MR3-E22, on 2026-12-28.
The rulings MR3-R1 to MR3-R28 stood in the plan that the owner approved; beyond the five answers they were not put to
the owner one by one.

- What step 2 left open: its rulings, whether the launcher's known limits are mended now or with its next change, and
  the other twelve discs with the changed launcher.
