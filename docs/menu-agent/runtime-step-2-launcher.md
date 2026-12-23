# The menu runtime in a release, step 2: the launcher in Rust, and its proof

These are the notes of step 2 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-19-menu-runtime-step-2.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). Step 1's notes are
`runtime-step-1-build.md`, beside this file. The notes are written for the owner and for whoever builds step 3.

"The launcher" is the program that starts the menu driver inside a Windows containment (the design, part 13). "The
earlier Windows trial" ("the trial") is agent mode's Windows step, whose launcher was written in C and whose code is
on a branch that was never published. "The container" is the Windows AppContainer that the launcher makes under the
profile name `lazymkv.menu`; "an access entry" is an entry for the container in a folder's access list. "The Windows
machine" is the one the proof ran on. Discs are named d01 to d13 only. "Ruling" means a decision with its reason: the
plan's are MR2-R1 to MR2-R20, and those made while building are MR2-E1 to MR2-E48.

**The result.** The launcher passed the containment table in both pairs of folders and the Java table in both, on the
Windows machine, without raised rights. With it and the driver that CI built, all 340 scripted entries of the 13 maps
gave their stored effects. Nothing of this step reaches a release, and no shipped program uses the launcher yet.

## What was built, and from what

The branch holds 40 commits up to `d445b3d`, the commit that everything below was proven at.

| Part | Where | What it is |
|---|---|---|
| The launcher | `crates/menu-launch` | `lazymkv-menu-launch.exe`; its only dependency is `windows-sys` |
| The probe and the table | `crates/menu-proof` | `lazymkv-menu-probe.exe`, `lazymkv-menu-table.exe`; test only |
| The driver, two changes | `packaging/menu-runtime/menu-drive.c` | picture names, failed allocations |
| The Java table's host and class | `packaging/menu-runtime/test/` | `menu-jvmhost.exe`, `menu-jprobe.jar`; test only |
| The launcher's inputs' digest | `packaging/menu-launch/` | `inputs-digest.sh` and its self-test |
| The menu runtime's digest and build | `packaging/menu-runtime/` | the two gaps step 1 left, and the `test/` outputs |
| The workflow | `.github/workflows/menu-launch.yml` | the build, the try, the two tables on a hosted runner |

**The lock.** `Cargo.lock` gained two entries and nothing else, `lazymkv-menu-launch 0.0.0` and `lazymkv-menu-proof
0.0.0`, each with the one dependency `windows-sys 0.61.2`, which the lock already held. No crate was added.

**The launcher.** Its rules on arguments, spelling, the result line and the environment are plain Rust, tested on every
system. Every call into Windows is in one module, `src/win/`; unsafe code is denied everywhere else in the crate. A
launch goes in this order: the arguments are checked and the folders opened, with nothing made; the lock is taken and
the two floors are read; the session's folders are made; the sweep takes away what a killed launcher left; the two
grants are made; the process is made suspended, its token, job, policies and profile are read back, and only then is it
resumed; on every way out the grants are taken away. When any call that sets up the containment fails, the driver is
never resumed.

**The proof's programs.** The probe has 42 verbs, the trial's 41 and `policies`; each tries one thing and prints one
line. The table runs 122 rows for the containment and 21 for Java, judges them and counts. Six test builds of the
launcher each leave one protection out (`container`, `job`, `handles`, `lpac`, `station`, `mitigations`). They are made
by a compiler setting, not by a cargo feature, they say `left_out=WORD` in every line, and they refuse to run under the
launcher's own name.

**The driver's two changes** (question 3). A picture's name in a script (`shot`, `keyshot`) must be 1 to 64 characters
of `A-Z a-z 0-9 . _ -` and must not start with a dot; another name is logged as `bad picture name` and the line is
skipped, before any key is pressed. Before the change the names in the stored scripts of the 13 maps were counted:
1678 names in 332 scripts, none outside the rule, and none in the repository's own scripts. A failed allocation now
ends the driver with status 6 and the log line `out of memory`.

**The two digests.** The menu runtime's inputs' digest now hashes each file as its name, its length and its bytes, and
`build.sh` passes `SOURCES` as well as `MANIFEST`: the two gaps of step 1. The launcher's digest covers:

- `rust-toolchain.toml` and `.cargo/config.toml`;
- the lock's entries of `lazymkv-menu-launch`, `windows-sys` (at the launcher's version) and `windows-link`;
- from the root `Cargo.toml`: the section `[workspace.package]`, the `windows-sys` line of
  `[workspace.dependencies]`, and every `[profile.release...]` section;
- `crates/menu-launch/Cargo.toml` and every file under `crates/menu-launch/src/`.

Two of these, the section and the `windows-sys` line, are more than MR2-R17 lists (MR2-E16). The script fails when a
`build.rs` or a link would bring in code it does not see. What no digest of files can cover is the environment of the
build, so the workflow refuses to build the shipped launcher when a variable that adds compiler flags or changes the
release profile is set, and it prints the toolchain's versions.

## The owner's answers to the seven questions

The plan asked seven questions and went ahead on the recommended answer of each. On 2026-12-19 the owner answered "Yes,
as recommended", to all seven. Every push, download and action on the Windows machine was still asked by name.

1. **The lock's delta.** Two entries, the two new members, and nothing else. Answer: yes.
2. **Where the unsafe module sits.** In the launcher's own crate, which links nothing of lazymkv's, so that the digest
   covers exactly its own files. The cost: about 150 lines are written a second time. Answer: the launcher's own crate.
3. **The driver changes once more, now.** Its two points and the digest's two gaps are fixed before the proof, not in
   step 3, which would then repeat part of it. Answer: all four in this step.
4. **A path with a letter outside ASCII is refused,** with a reason of its own, since the driver and libbluray read
   such a path in different ways. The cost: a user whose own folder has such a letter gets no menu maps until later
   work. Answer: refused.
5. **How the 13 maps are replayed.** By the repository's own `lazymkv-dev menu replay`, through a v1 runtime file that
   names the new launcher. Answer: yes. That command plays every scripted entry, 340 for the 13 maps; the design's 317
   are among them, and the other 23 are the choices at level `read`.
6. **The Java table's host and class** are written anew and built by the menu runtime's build job, as test-only files.
   Answer: yes.
7. **The Windows target of the pinned toolchain** is downloaded onto the development machine, so that the Windows code
   can be type-checked there. Answer: yes.

## The plan's rulings (MR2-R1 to MR2-R20)

Each in short; the plan has them in full, with their costs. None is the owner's beyond the answers above. Where the
build went another way, the ruling made while building is named.

- **MR2-R1 (names).** `lazymkv-menu-launch.exe`, `lazymkv-menu-probe.exe`, `lazymkv-menu-table.exe`; the profile
  `lazymkv.menu`; the lock `launch.lock` in the work folder.
- **MR2-R2 (one dependency).** The launcher's crate links only `windows-sys`; all unsafe code is in its module `win`.
- **MR2-R3 (the command line).** Three forms and no other; see the next section.
- **MR2-R4 (the spelling rules).** The trial's, but a space is allowed inside a part of a path, a character outside
  printable ASCII is refused, and a session path that would make `JAVA_TOOL_OPTIONS` too long is refused.
- **MR2-R5 (the folders).** The programs' folder, the work folder and Java's home are opened without following a link
  and must be spelled exactly as Windows names them. The disc tree is under `WORK\disc\`, the session under
  `WORK\run\`.
- **MR2-R6 (two placements refused).** The work folder in or at the programs' folder, and the programs' folder inside
  `WORK\disc\` or `WORK\run\`. A programs' folder beside `disc\` and `run\` is accepted.
- **MR2-R7 (no grant on the programs or Java).** The launcher gives the container nothing there. The engine sets the
  access entry in step 3; in this proof it was set with `icacls`.
- **MR2-R8 (the set-up and the removal).** The set-up makes the profile and strips it, touches no folder's list, and
  runs without raised rights. The removal takes the container's entries off the work folder and deletes the profile;
  deleting the folder is the caller's.
- **MR2-R9 (every walk is by handle).** A child is opened by its one name, relative to its parent's open handle, never
  following a link. The limit of 200,000 entries holds for the size count only (MR2-E11).
- **MR2-R10 (the result line).** The trial's, without `switches=`. Nothing else is written to standard output in a
  run, and nothing to standard error.
- **MR2-R11 (the environment).** Twelve variables, built from nothing; the two paths in `JAVA_TOOL_OPTIONS` are inside
  double quotes.
- **MR2-R12 (the test builds).** A compiler setting for six words; no cargo feature can reach it.
- **MR2-R13 (the table's rows).** The trial's 109 and 13 new ones, 122 in all.
- **MR2-R14 (the table is its own conductor).** It runs every step itself and prints a private value only as `@key@`.
- **MR2-R15 (the Java table).** The trial's 20 rows and `hello.space`: 18 judged, 3 report-only.
- **MR2-R16 (the replays).** As question 5 says; the first disc three times an entry. Peak memory is not read.
- **MR2-R17 (the launcher's inputs' digest).** Its list is widened by two items (MR2-E16).
- **MR2-R18 (the driver's two points, the digest's two gaps).** Fixed here (question 3).
- **MR2-R19 (a workflow of its own).** `menu-launch.yml`; `ci.yml` is not changed.
- **MR2-R20 (the proof's folders).** Four on the Windows machine, all removed at the teardown.

## The launcher's command line and its answers, for step 3

Everything in this section is read from the code at `d445b3d` (`args.rs`, `line.rs`, `lib.rs`, `launch.rs`,
`setup.rs` and `win/`).

```text
lazymkv-menu-launch [--time-cap S] [--mem-cap-mb N] [--write-cap-mb N] [--free-floor-mb N] [--commit-floor-mb N]
                    --programs DIR --work DIR --java-home DIR  DISC_DIR SESSION_DIR PROGRAM [ARG...]
lazymkv-menu-launch --setup --work DIR
lazymkv-menu-launch --teardown --work DIR
```

Options come before the three positions, in any order; a repeated option's last value stands. A number is ASCII digits
only.

| Option | Range | Default |
|---|---|---|
| `--time-cap` (seconds) | 1 to 86400 | 360 |
| `--mem-cap-mb` | 16 to 65536 | 1024 |
| `--write-cap-mb` | 1 to 1048576 | 2048 |
| `--free-floor-mb` | 1 to 1048576 | 4096 |
| `--commit-floor-mb` | 1 to 1048576 | 2048 |

The disc tree must be there. The session folder is made when it is missing; the folder above it must be there. Both
stand strictly below `WORK\disc` and `WORK\run`, at most four parts below the work folder. The program stands directly
in the programs' folder and ends in `.exe`. The driver's output and errors go to `stdout.txt` in the session folder.

### A run's line

A run prints one line, last, and nothing else:

```text
SBRUN rc=N cause=WORD [call=NAME error=E | reason=WORD] seconds=S peak_mb=M left=L [left_out=WORD]
      [program_rc=N [ran=1]] [floor=1] [tree=1] [revoke=failed] [status=0xXXXXXXXX]
```

(It is one line; it is broken here for its length.) The exit code is `rc`.

| `cause` | `rc` | What it means |
|---|---|---|
| `exit` | the program's own | the program ended by itself; `status=` is added from 0xC0000000 on |
| `refused` | 64 | an argument or a placement is refused, `reason=WORD`; nothing was made |
| `folders` | 65 | a floor (`reason=space`, `reason=memory`), or a session's folder or file not made (`call=`) |
| `setup` | 70 | the containment could not be set up, or a call failed after the run; `call=NAME error=E` |
| `time` | 71 | ended at the time cap |
| `write` | 72 | ended at the write cap; `floor=1`: the free-space floor; `tree=1`: a tree too deep to count |
| `memory` | 73 | ended at the commit floor |

`program_rc=` is the program's own code when the launcher's verdict replaced it; `ran=1` says that the program ran
before the launcher itself failed; `revoke=failed` says that a grant could not be taken away (the next launch's sweep
tries again). The driver has exit codes of its own, so `cause` must be read, not `rc` alone.

### The words of `reason=`

| Word | When |
|---|---|
| `usage` | `--programs`, `--work` or `--java-home` is missing, or there are fewer than three positions |
| `option` | an unknown option, an option without its value, or a number that is not one or is out of its range |
| `length` | a path is empty or has 1024 characters or more; an argument of the driver has 8192 or more; |
| | `JAVA_TOOL_OPTIONS` would pass 1000 bytes; the environment would pass 65,536 units |
| `control` | a control character in a path |
| `ascii` | a character outside printable ASCII in a path, or an argument that is not valid Unicode |
| `absolute` | a path that is not `X:\...` with something after it (a share's path too) |
| `colon` | a second colon in a path |
| `character` | one of `<>"\|?*/` in a path |
| `empty` | an empty part in a path (two separators together, or one at the end) |
| `dots` | a part that is `.` or `..` |
| `trailing` | a part that ends in a dot or a space |
| `device` | a part Windows reads as a device (`CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COMn`, `LPTn`), |
| | with or without an extension |
| `outside` | the disc tree is not below `WORK\disc`, or the session not below `WORK\run` |
| `deep` | the disc tree or the session is more than four parts below the work folder |
| `missing` | a folder is not there |
| `link` | a folder is a link |
| `notfolder` | a folder's name is a file's |
| `spelling` | Windows names the folder or the program otherwise (letter case, a short name, a link above it) |
| `overlap` | the work folder is the programs' folder or inside it, or the programs' folder is `WORK\disc`, |
| | `WORK\run` or inside one of them |
| `reserved` | Java's home is `WORK\disc`, `WORK\run` or inside one of them |
| `program` | the program is not directly in the programs' folder, does not end in `.exe`, or is no plain file there |
| `space` | with `cause=folders`: the drive has less free space than the free floor |
| `memory` | with `cause=folders`: the system has less free commit than the commit floor |

### The words of `call=`

`call=` is the name of the Windows function that failed, `error=` its error code. A word after an underscore says at
which place the function was called (`CreateFileW_stdout`). These names are the launcher's own:

| Name | What it says |
|---|---|
| `busy` (error 32) | another launch, set-up or removal holds the lock |
| `lock_not_plain` | `launch.lock` is no plain file |
| `check_appcontainer`, `check_container_sid`, `check_capabilities`, `check_integrity`, | the suspended process |
| `check_admin`, `check_privileges`, `check_lpac`, `check_logon` | has another token than it must have |
| `check_job`, `check_job_limits`, `check_job_ui` | it is not in the job, or the job's limits are others |
| `check_child_ban`, `check_extension_points`, `check_image_load` | one of its policies is not on |
| `check_profile_folder`, `check_profile_key` | the profile still lets the container in |
| `command_line` (error 122) | the driver's whole command line passes 32,768 units |
| `walk_depth` | a tree is deeper than a grant or a removal goes (32 levels below a session) |
| `stdout_txt_not_plain`, `session_entry_not_a_folder`, `session_spelling` | the session is not as it must be |
| `job_not_empty` | a process was left in the job at the end; `left=` counts them |
| `panic` | a fault of the launcher's own |
| `test_build` | a test build was started under a name it must not have, or for the set-up or the removal |
| `not_windows` | the program was built for another system |

The others guard against what should not happen: `child_name`, `descent`, `environment`, `final_path_form`, `grant_op`,
`handle_inheritable`, `logon_sid`, `null_dacl`, `profile_folder_form`, `profile_key_path`, `reg_walk_depth`, `session`,
`setup_env`.

### The set-up's and the removal's lines

```text
SBRUN setup ok profile=1 removed_folder=N removed_key=N sid=S-1-15-2-...
SBRUN teardown ok
SBRUN setup failed call=NAME error=E
SBRUN teardown failed call=NAME error=E
```

The exit code is 0, 70 for a failure, and 64 for a refusal, where `call=` holds the word: `usage` for anything but
`--work DIR`, or a word of the table above for the work folder, with `error=0`. Three cases print a run's line whatever
the form: a failure before the arguments are read and a panic, with `rc=70` (MR2-E13, MR2-E14), and an argument that is
not valid Unicode, with `rc=64 reason=ascii`. So a caller must take every line but the `ok` one as a failure.
The removal does not fail when the profile is gone already.

## The proof in CI

**Before the first push,** on the development machine at `052d0d8`: the Windows type-check with no warning, for the
normal build and for each of the six words; the self-tests of the three scripts (30, 20 and 22 passed); the workspace's
tests, 5618 passed, 1 failed and 6 ignored. The one failure is a timing test of the platform crate, which this branch
does not touch; run alone right after, that crate's 120 tests passed.

| | First push | Second push | Third push |
|---|---|---|---|
| Commit | `052d0d8` | `51e3405` | `d445b3d` |
| Menu launcher | [50653592055][l1], failed | [50676477169][l2], failed | [50700635209][l3], green |
| The try | `TRY contained=yes` | `TRY contained=yes` | `TRY contained=yes` |
| Containment: pass, fail, no control, report, skip | 96, 2, 3, 8, 13 | 98, 2, 0, 8, 14 | 100, 0, 0, 8, 14 |
| Java: pass, fail, no control, report, skip | 17, 0, 0, 3, 1 | 17, 0, 0, 3, 1 | 17, 0, 0, 3, 1 |
| Menu runtime | [50653591881][r1], green | [50676477282][r2], green | not started: no path of it changed |
| Code scanning | 3 high alerts | the three are fixed, none open | passes |
| CI, three systems | green | [50676479300][c2], green | [50700637191][c3], green |

[l1]: https://github.com/krcm0209/lazymkv/actions/runs/50653592055
[l2]: https://github.com/krcm0209/lazymkv/actions/runs/50676477169
[l3]: https://github.com/krcm0209/lazymkv/actions/runs/50700635209
[r1]: https://github.com/krcm0209/lazymkv/actions/runs/50653591881
[r2]: https://github.com/krcm0209/lazymkv/actions/runs/50676477282
[c2]: https://github.com/krcm0209/lazymkv/actions/runs/50676479300
[c3]: https://github.com/krcm0209/lazymkv/actions/runs/50700637191

**The try's answer.** The plan did not know whether a contained program can start on a hosted runner. It can, in all
three runs, so both tables run there too. A hosted runner is started raised (`elevated=1`) and has no desktop session,
so some rows are skipped there and required on the Windows machine.

**The driver's new hash** came from the first run and was recorded in `packaging/tools.json` in the second push. The
run on the second push, on another runner, built the same bytes. The two Java archives came back with step 1's values.

**The three fixes after the first runs:**

1. **The tables' rows** (`77972a8` to `3f3f0e0`). The `handles` probe tried every handle value from 4 to 0x20000, as
   the trial's did, and on the runner that ended the contained process with 0xC0000008. It now asks Windows for the
   process's own list. `spawn.self` had no control, because the child wrote on the probe's own output; the child now
   gets no standard handles. `reg.makemkv` had no control, because the runner's user has no such key; the row now needs
   the key and is skipped without it. The same commits record the built hashes.
2. **The three code scanning alerts** (`0949dd6`, `51e3405`). Each was a pointer that a Windows call fills and that is
   read only after a check for null: a false alarm, but the branch rule blocks a merge on it. The null case is now in
   the type, and the behaviour is unchanged.
3. **The two rows that failed next** (`fae4b85` to `d445b3d`). `handles` counted one disk handle, which was the
   process's own working folder: on the runner the trial's way of recognising it is refused. The probe now takes that
   handle's value from the process's own parameters. `net.smb_pipe` failed because the launcher's window station was
   refused with error 183, the name being taken; the launcher now waits for the name (see "What the runs showed").

**The final counts, on `d445b3d`:**

```text
TABLE pass=100 fail=0 nocontrol=0 report=8 skip=14 rows=122 elevated=1
TABLE pass=17 fail=0 nocontrol=0 report=3 skip=1 rows=21 elevated=1
```

The 14 skipped rows of the containment table are `setup.unraised`, `list.engine_dir`, `net.gateway`,
`net.gateway_udp`, `reg.makemkv`, `clip`, `windows`, `winsta.private`, `screen`, `open.cdrom`, `info.makemkv`,
`info.resolve_self`, `arg.short_name` and `left_out.station`; the Java table's one is `read.engine_dir`. All 15 ran on
the Windows machine. In CI's Windows job, 5822 tests passed, none failed and 15 were ignored.

## The proof on the Windows machine

### What was proven

| What | SHA-256 |
|---|---|
| The launcher's inputs' digest | `c4a59e6b1a180f97a69cce08f486e3336218c69144d4b3c2b5cfbdd1d7f95134` |
| `lazymkv-menu-launch.exe` | `0144d8356ef9d701a2dc51ecea2264a4fc7c8994045c471e025193cdcddd3f57` |
| The menu runtime's inputs' digest | `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131` |
| `menu-drive.exe` | `550709f73b2d667bdecb1c7a289b59874f05ba9c38ceefcfab57202e7bf3ad47` |
| `java/libbluray-j2se-1.5.0.jar` | `2d1d7246d9701044036d7bc8a053282b6849f73c476572df3ba50922feb18b9c` |
| `java/libbluray-awt-j2se-1.5.0.jar` | `1846b443f04ac9afe75dbc4ec2ce0a95b3394fe973db58ceb6e2d0da4f3bd53f` |

The last three are the values in the manifest's `menu_runtime.built.files`. The launcher is 454,656 bytes, the driver
1,196,544. A later change to any file the first digest covers is a launcher that this proof does not speak for: the
design asks for the containment table, the Java table and the first disc's replays again before a release (RR-5).

### S4 and S5: the programs and the folders (2026-12-22)

On the owner's word three artifacts were downloaded onto the development machine: the launcher's programs and the
tables' output of run 50700635209, and the menu runtime of run 50653591881, the run whose hashes the manifest records.
Every file equalled its `SHA256SUMS` (10 and 16 files), and nothing in them was run there. The runtime's
`java-entries.txt` (121,248 bytes) is kept with the evidence, as step 1 asked.

The Windows machine was read first. It has Java 8 (1.8.0_471, 64-bit) under `C:\Program Files\Java\`; the owner was
logged on at the desktop; none of the proof's folders and no profile existed. A job of the engine was running, so
nothing was changed until it had ended. Every later run looked at the machine first in the same way.

The two programs' folders, `C:\lazymkv-proof\` and `C:\Program Files\lazymkv-proof\`, got the same 14 files each; all
28 hashes were read back equal. The first folder's list was set to administrators and SYSTEM full, users read and run,
with nothing inherited. `C:\Program Files\` already lets every contained program read and run, by what its folders
inherit; `C:\lazymkv-proof\` has no such entry. So the two runs also show the programs' folder with and without it.

### S6: the set-up and the four tables (2026-12-22)

Every run was started in the logged-on desktop session by a scheduled task made for that one run, with the user's own
rights, not raised. The set-up passed without raised rights:

```text
SBRUN setup ok profile=1 removed_folder=5 removed_key=3
      sid=S-1-15-2-1891080060-4276903923-656229085-3841198087-2423902025-831708893-409857602
```

(One line, broken here for its length.) The identity follows from the profile's name and equals the hosted runner's.
The access entry (read and run, inherited) was then set with `icacls` on the two `menu-runtime\` folders.

| | First pair | Second pair |
|---|---|---|
| Programs | `C:\lazymkv-proof\` | `C:\Program Files\lazymkv-proof\` |
| Work folder | `%LOCALAPPDATA%\lazymkv-proof\menu-work` | `%LOCALAPPDATA%\lazymkv proof\menu work` |
| Containment: pass, fail, no control, report, skip | 111, 0, 1, 10, 0 | 112, 0, 0, 10, 0 |
| Containment: rows, raised, time | 122, no, 254 s | 122, no, 254 s |
| Java: pass, fail, no control, report, skip | 18, 0, 0, 3, 0 | 18, 0, 0, 3, 0 |
| Java: rows, raised, time | 21, no, 79 s | 21, no, 78 s |

All four ended with exit code 0 and nothing on the error stream, with every row required (`--require-all`).

**The one row without a control** is `net.smb_pipe`, in the first pair only: contained it was refused as it must be
(`got=error/65+heard=0`), but the same step outside the containment failed too (`control=error/233`). The plan allows
it. In the second pair its control worked and the row passed. `clip`, the other row the plan allowed to lack a control,
had one in both.

**The ten report-only rows of the containment table.** They are judged by nobody; they say what the container meets.
Both pairs gave the same but for a tenth of a second, and each is as the trial's notes have it.

| Row | Contained | Outside | What it says |
|---|---|---|---|
| `info.rpc_epmapper` | `error/14` | `ok` | the RPC endpoint mapper cannot be asked |
| `info.extend` | `rc72/write/s0.6/none` | none | a file made longer without writing meets the write cap |
| `info.allocate` | `rc0/exit/s3.1/ok/n=1024` | none | 1024 MiB set aside for a file is not noticed |
| `info.hosts` | `ok` | `ok` | the hosts file can be read |
| `info.program_files` | `ok/n=22` | `ok/n=22` | the names under `C:\Program Files\` can be listed |
| `info.makemkv` | `ok/n=28` | `ok/n=28` | so can MakeMKV's folder |
| `info.reg_hklm` | `refused` | `ok/n=23` | the machine's part of the registry is closed |
| `info.resolve_localhost` | `error/10107` | `ok/n=2` | `localhost` cannot be looked up |
| `info.resolve_self` | `error/10107` | `ok/n=6` | nor can the machine's own name |
| `info.mem_shared` | `ok/n=1024` | none | 1024 MiB of shared memory can be had under the memory cap |

`info.allocate` took 3.1 s in the first pair and 3.0 s in the second.

**The three report-only rows of the Java table:**

| Row | Contained | What it says |
|---|---|---|
| `info.standins` | `winsock=standin/10107+iftable=standin/5` | both stand-ins are needed, as in the trial |
| `info.image_seconds` | `s=5.9` and `s=5.7` | the picture row's time (the hosted runner on `d445b3d`: 6.3) |
| `info.resolve_local` | `ok/n=1` | Java can look up the local name |

**Rows worth naming:**

- `hello` and `hello.space` gave `ok/java=1.8.0_471/inside=1/prep=1` in both pairs: Java 8 took the quoted options,
  with a space in the session's path too (MR2-R11).
- The Java table's highest memory was 304 MiB (`PEAK mb=304 row=image`), the trial's figure.
- The six test builds were all caught. Four were stopped by the launcher's own checks (`check_appcontainer`,
  `check_job`, `check_lpac`, `check_extension_points`). For the two that no check can see, the probe found the leak:
  10 handles with `handles` left out, the user's own desktop with `station` left out.
- `cap.deep` ended as `rc=70 cause=setup call=walk_depth error=111 ... revoke=failed`, since the probe had made a tree
  deeper than a removal goes. The table took that tree away, and the next launch, `cap.deep_after`, ran as it must.
- After the runs each work folder held only `launch.lock`.

### S7: the first disc, three times an entry (2026-12-22)

The replays' root was one folder, `%LOCALAPPDATA%\lazymkv-proof\replay\`, with `bin\` and `menu-runtime\` beside
`disc\` and `run\` (question 5). d08's kept files, its key map and its scripts were staged as one archive of 124 files,
all read back equal, and a third access entry was set on the root's `menu-runtime\`.

- One session first (`--only play`): `play equal runs=1 seconds=32.8`, `REPLAY ok entries=1 equal=1`. It was read whole:
  the log names Java 1.8 (25.471-b09) and ends `closed`, and `stdout.txt` holds the three preparations' lines.
- Then `--runs 3`: every entry `equal runs=3`, `REPLAY ok entries=7 equal=7`. 21 sessions, 799.3 s, 38.1 s a session
  (the same disc with the trial's launcher, in agent mode's fourth step: 808 s, 38.5 s).
- After the runs no access entry of the container was on any of the 738 items under `run\` and `disc\`.

### S8: the other twelve, once an entry (2026-12-22 to 2026-12-23)

The twelve discs' files, maps and scripts were staged as one archive of 3272 files, all read back equal. Each disc was
one run, after a look that the machine was idle.

| Disc | Entries, all equal | The run's seconds |
|---|---|---|
| d01 | 22 | 871 |
| d02 | 18 | 1055 |
| d03 | 15 | 1007 |
| d04 | 17 | 710 |
| d05 | 13 | 333 |
| d06 | 81 | 3897 |
| d07 | 31 | 1127 |
| d09 | 23 | 918 |
| d10 | 24 | 901 |
| d11 | 13 | 703 |
| d12 | 43 | 1743 |
| d13 | 33 | 1372 |
| Together | 333 of 333 | 14,637 |

**With the first disc's 7, 340 of 340 entries are equal,** and the design's 317 are among them. The 333 sessions' own
seconds add up to 14,534.2: 43.6 s a session, a disc's mean from 25.2 s (d05) to 66.7 s (d03), the longest session
79.1 s. The time cap is 360 s.

The logs of all 355 sessions (1 and 21 of the first disc, 333 of the others) were fetched and read back equal, 66 and
999 files. Every log names Java 1.8 (25.471-b09). After the runs no access entry of the container was on any of the
13,009 items under `run\` and `disc\`.

S9, the teardown, has its own section below.

## What the runs showed that the plan did not expect

- **One session's driver ended before its close.** In d12's entry `c016` the log ends with `Unmounting all JARs`; the
  other 354 of the 355 logs end `closed`. The entry is `equal`, since its effect was complete in the log. No cap of
  time ended it (35.8 s), no process was left, and nothing of Java's or of Windows' reports it; a fault would leave no
  report either, by a setting of the launcher's job. **The cause was not found.** The same early end was there before
  this launcher: of 5,375 driver logs kept from the earlier work on this machine, with the trial's launcher and the
  same Java, 3 do not end `closed`, 2 of them with the same last line. So the evidence points at the driver's or Java's
  own end on Windows, not at the launcher. The session was not played again.
- **Such a session leaves the driver's cache behind,** about 2.6 MiB here, in its session folder. It was the only
  session folder that still held one.
- **`menu replay` does not show a session's exit code or cause.** It prints the verdict and the seconds, and a session
  counts as run by its cause, whatever its exit code. An early end is seen only in the log.
- **Seven discs' programs print empty lines on standard output.** All sessions of d02, d03, d04, d09, d11, d12 and d13
  (162) have empty lines after the three preparations' lines, 6,362 in all, and nothing else; the other 171 have the
  three lines alone.
- **A window station's name is one per sign-in, not one per launch.** The launcher makes a station without a name of
  its own choosing, since only an administrator may give one, and Windows then names it after the sign-in. On the
  hosted runner something else held that name once, for a short time; what it was is not known. The launcher now tries
  again every 100 ms for up to 30 s and then fails as before, `call=CreateWindowStationW error=183`. It still never
  opens a station that exists. By their published source, Chromium-based programs make or open such a station too. On
  the Windows machine six WebView2 processes, which are Chromium-based, ran through all four tables, and the launcher
  got its station at once in every launch. A running Edge or Chrome browser was not tried.
- **The hosted runner is stricter about handles.** A wrong handle value ends a contained process there, which is why
  the trial's walk over the values died. Inside the containment the process's own working folder cannot be read by
  `GetFileInformationByHandle` (error 5) on either machine; `GetFinalPathNameByHandleW` is refused on the runner
  (error 5) and works on the Windows machine. That is why the trial's comparison passed on the one and not on the other.
- **The Java table's picture** is 18,211 bytes on the Windows machine, the same bytes in both pairs, and 18,692 on the
  hosted runner, where the letters' edges differ. Both show the same picture when looked at.

## What was not proven

- **Peak memory of a disc's session.** The replay command does not keep the launcher's line (MR2-R16). The trial's cap
  of 1024 MiB stands.
- **A session's exit code** in the replays (above).
- **A start from anything but a logged-on desktop session.** Every run on the Windows machine was started there.
- **A machine other than this one,** but for the hosted runner, where 14 containment rows and one Java row were skipped
  and no disc's code ran.
- **Another Java than 1.8.0_471** on the Windows machine.
- **An installer's folders.** The programs were unpacked over a raised connection and the work folders made by the
  user; how a release's own installation sets them up is not shown (MR2-E37).
- **A running Edge or Chrome browser** in the same sign-in (the station's name, above).
- **A launch after a tree too deep, with the tree still there.** The table takes it away first. By the code, the sweep
  of `WORK\disc` and `WORK\run` then fails too (`walk_depth`), and so does every launch until the tree is gone.
- **A folder whose names differ only by letter case.** The launcher opens names without regard to case; no test makes
  such a folder.
- **The three unit tests of the station in CI.** They return early when the session refuses a station, and the log of a
  passing test does not say whether they did. The launcher does make stations on a hosted runner, in the tables' job.
- **The seconds at a normal priority.** The runs had Task Scheduler's default priority, below normal, as the trial's
  had (MR2-E32).
- **The staged inputs after the runs.** They were read back when staged and not hashed again before the teardown
  (MR2-E45).

Known limits of the table's redaction: it ignores letter case for ASCII only, and a private value that equals a word of
the table's own lines would change a verdict. In the files fetched from the table runs, the machine's user and host
names and the values file's two private names were counted: none was found.

## Rulings made while building (MR2-E1 to MR2-E48), not yet ruled on by the owner

Each is the builder's, as built, with its reason and what it costs if wrong. The owner has not ruled on any of them in
words; where the owner said something near to one, the ruling says so.

**The launcher, the table and the digest**

- **MR2-E1 (line ends).** `.gitattributes` keeps the launcher digest's inputs at LF on every checkout. Why: a Windows
  checkout would otherwise give another digest. Cost: one more file touched than the plan lists.
- **MR2-E2 (three lines of `lib.rs`).** Task 2 adds its three `mod` lines there; the plan's file list forgot it. Cost:
  none.
- **MR2-E3 (the environment's request).** It holds the session, the programs' folder, Java's home and Windows' folder:
  the four values the plan's own test names. Cost: none.
- **MR2-E4 (`left_out` from the start).** The outcome has that field from Task 2 on, since that task's test needs it.
  Cost: none.
- **MR2-E5 (where the Windows tests are).** Tests that need the private module are unit tests inside the crate;
  `tests/walk.rs` is not made. Why: the module is private and stays so. Cost: test code under `src/` moves the digest,
  as MR2-R17 says already.
- **MR2-E6 (tests in a test build).** All tests but `a_test_build_under_the_real_name_refuses` are left out of a test
  build, which refuses to run under cargo's name for it. Cost: none.
- **MR2-E7 (the Java host's class path).** It is `LIBBLURAY_CP` and `menu-jprobe.jar`; the launcher sets that variable.
  Cost: the host does not run outside the launcher unless the variable is set by hand, which the controls do.
- **MR2-E8 (stray files).** The launcher's digest lists `src/` itself, and fails when a git checkout holds untracked
  files there. Why: such a file would be compiled unseen. Cost: an editor's backup file fails the script, loudly.
- **MR2-E9 (the length of the driver's arguments)** is checked while the command line is read, before the folders; the
  trial checked it last. Why: it is a refusal either way. Cost: with two faults at once the word can differ from the
  trial's.
- **MR2-E10 (a too large environment)** is `reason=length`; the trial had a set-up failure. Why: it cannot be reached
  with paths that pass the spelling rules. Cost: none.
- **MR2-E11 (no entry limit on the access-list walks).** MR2-R9 named 200,000 for them too. Why: a removal that fails
  at a full folder would lock out every later launch, and the trial's walks had no limit. Cost: a removal's time is
  bounded only by what a session could write.
- **MR2-E12 (a test build refuses the set-up and the removal).** Why: the set-up holds a process that goes through the
  same start, so a weakened one would weaken or break it. Cost: the proof's set-up is always run by the real launcher.
- **MR2-E13 (a panic)** is caught and becomes `SBRUN rc=70 cause=setup call=panic error=0 ...`. Why: nothing but the
  line may reach the two streams. Cost: a panic's message is lost.
- **MR2-E14 (a failure before the arguments are read)** prints a run's line whatever the form. Why: the form is not
  known yet. Cost: a caller of the set-up must take `SBRUN rc=70` as a failure too.
- **MR2-E15 (device names as picture names).** The rule on picture names stays as MR2-R18 has it, although it lets a
  Windows device name through (`CON`, `NUL`). Why: the owner approved the rule's wording, and such a name cannot leave
  the session folder. Cost: that picture is lost, and the stage that reads it says so.
- **MR2-E16 (two more inputs in the launcher's digest).** The root `Cargo.toml`'s `[workspace.package]` section and its
  `windows-sys` line are hashed too, and the script fails on a `build.rs` or on a link under `src/`. Why: the launcher
  takes its edition and the dependency's settings from there, the lock records neither, and a build script or a linked
  file would be compiled unseen. Cost: MR2-R17's list is widened by two items.
- **MR2-E17 (the shipped launcher is built alone),** in a cargo call of its own. Why: a build together with the proof's
  programs joins the two crates' choices from `windows-sys` and can change the launcher's bytes. Cost: one more cargo
  call.
- **MR2-E18 (`setup.unraised` on a raised start)** is skipped, not failed. Why: a hosted runner is always raised, so
  the row could never pass there. Cost: none on the Windows machine, where every row is required and a raised start
  fails the run.
- **MR2-E19 (when the try says no).** Only Windows refusing a call of the containment is the answer no; every other
  outcome that is not yes fails the job. Why: a mistake of the workflow's must not be published as "this runner cannot
  contain". Cost: a first run could fail loudly instead of saying no.

**The three fixes after the first runs**

- **MR2-E20 (`handles` asks for the process's own list)** (class 51 of `NtQueryInformationProcess`); the trial's walk is
  kept for when the list is refused. The line gains `via=` and `strict=`. Why: on the hosted runner the walk ends the
  probe. Cost: the count now takes in handles that the trial's walk never saw.
- **MR2-E21 (a list over 64 MiB counts as refused),** and an error code in `strict=` is decimal. Why: bounded memory,
  and one style of code. Cost: a process with millions of handles is walked instead of listed.
- **MR2-E22 (`spawn`'s child gets no standard handles).** Why: the control printed two lines on the probe's output.
  Cost: only a Windows run could show that the child still ends well; both machines' runs have shown it since.
- **MR2-E23 (`reg.makemkv` needs the user's key)** and is skipped without it. Why: the hosted runner has none. Cost:
  none on the Windows machine, where the row is required.
- **MR2-E24 (the three alerts)** are met by reading each pointer through `as_ref()`. Why: the null case is then in the
  type. Cost: had the next scan reported them again, another form or a dismissal by the owner; it did not.
- **MR2-E25 (the wait for the station's name),** 30 s at the most. Why: the name is one per sign-in, and the holder on
  the runner was gone within about 20 s. The owner said "fix it" without choosing a way. Cost: a launch that cannot
  succeed says so 30 s later, and a holder that stays still blocks every launch.
- **MR2-E26 (the working folder's handle comes from the process's own parameters),** with the trial's comparison behind
  it and four more fields in the line. Why: the comparison depends on calls that the runner refuses. Cost: if the
  layout read were wrong, its own check refuses it and the row fails.
- **MR2-E27 (the handle's two low bits are ignored in the comparison),** taken in with fix 3 instead of put off. Why: a
  miss would show only on the runner and cost another push. Cost: none, the two bits are zero.

**The Windows machine**

- **MR2-E28 (the first folder's owner)** is the Administrators group. Why: were the user the owner, the user's rights
  without raising could change the list. Cost: none known.
- **MR2-E29 (the work folders are made without raised rights),** in the desktop session. Why: MR2-R8 calls the work
  folder the user's own. Cost: none known.
- **MR2-E30 (the Java tables too get the values file and `--require-all`).** Why: a row needs the file, and the plan
  expects nothing skipped. Cost: none known.
- **MR2-E31 (each pair's Java table uses the pair's own work folder),** after the containment table. Why: the plan says
  once in each pair, and it shows that the first table leaves the folder fit for the next start. Cost: a leftover would
  have shown as a usage refusal.
- **MR2-E32 (the scheduled task keeps its default settings),** a priority below normal among them. Why: the trial's
  did, so the runs can be compared. Cost: the tenths of seconds are not those of a normal priority.
- **MR2-E33 (no access entry on Java's home).** Why: it stands under Program Files, whose list lets a contained program
  read and run already. Cost: none, the Java rows pass.
- **MR2-E34 (one archive for the whole replays' root).** Why: one copy and one read-back. Cost: none known.
- **MR2-E35 (`runtime.json` is written on the Windows machine).** Why: the root holds the user's folder name, which is
  then typed nowhere else, and the launcher wants Windows' own spelling. Cost: that file is not a product of the
  development machine.
- **MR2-E36 (the tree is `disc\d08`, the jobs are `s08` and `p08`).** Why: the names of step 4 of agent mode. Cost:
  none.
- **MR2-E37 (who owns what in the replays' root).** The staged files are the administrators', the tree and the sessions
  the user's. Why: the launcher grants only on the tree and the sessions. Cost: it does not show how a release's
  installer sets up the runtime.
- **MR2-E38 (one scheduled task a disc),** where the plan has one for all twelve. Why: other work used the machine the
  same day, and the look before each disc keeps out of its way. Cost: a rip that starts in the middle of a disc would
  run beside it.
- **MR2-E39 (the twelve discs' folders are made on the development machine),** from the working copies that agent mode's
  fourth step replayed. Why: d08's folder made again that way equals the one that had passed. Cost: they are not what a
  rip job's own copy made on Windows.
- **MR2-E40 (a dropped connection is taken up again)** instead of the run being given up. Why: a disc's run can take
  over an hour. Cost: such a run is not looked at for idleness again.
- **MR2-E41 (the 333 sessions' logs were fetched under the run's yes),** though the question did not name the fetch.
  Why: the sessions are checked from the copies, and the logs must be fetched before anything is deleted. Cost: an
  archive of 35 MB was written on the machine without being named.
- **MR2-E42 (the check of standard output)** is "the three preparations' lines, then nothing but empty lines". Why:
  seven discs' programs print empty lines. Cost: none; printed words would still show.
- **MR2-E43 (the early-ended session counts as `equal`),** as the command counts it, is told as it is, and was not
  played again unasked. Why: the plan's pass is the command's last line, and the effect was complete. Cost: if the
  launcher did end it, the proof's line hides that; the three earlier cases with the trial's launcher speak against it.
- **MR2-E44 (the Application log was read),** only read. Why: to tell a fault from an ordinary end. Cost: a read on the
  machine that no question named.
- **MR2-E45 (what the last read-back hashed):** the outputs, not the staged inputs, and the conductor's own small files
  by size only. Why: the plan names outputs. Cost: an input changed on the machine during the runs would not be seen.
- **MR2-E46 (the three removals' own output files were not fetched).** Why: each is one line, printed whole in its log.
  Cost: none seen.
- **MR2-E47 (the teardown waited for a job of the engine),** 17 minutes. Why: nothing of the proof runs beside a rip.
  Cost: time.
- **MR2-E48 (the rest of the session folders was deleted unfetched),** the early-ended session's cache among it. Why:
  the plan names three files a session, and the cache is a copy of the disc's own archives. Cost: the early end cannot
  be looked at further from this run's files.

## The teardown (S9)

On 2026-12-23, on the owner's "Yes, tear down", to a question that named each deletion.

1. **The logs first.** Every output still on the machine was listed with its size and SHA-256 and compared with the
   fetched copies: 1,121 files, 1,065 of them the 355 sessions' logs. The first pass found 1,120 equal copies and the
   set-up's own line missing; it was fetched, and the second pass had `missing=0`.
2. **The launcher's own removal,** once for each of the three work folders, from the desktop session: `SBRUN teardown
   ok` three times, exit code 0. The first took the profile's folder and its two registry keys. The second and the
   third found the profile gone and did not fail. The third also took the access entry off the replays'
   `menu-runtime\`: no entry was left on any of 16,650 items.
3. **The four folders,** with everything in them: `%LOCALAPPDATA%\lazymkv proof\`, `%LOCALAPPDATA%\lazymkv-proof\`,
   `C:\lazymkv-proof\` and `C:\Program Files\lazymkv-proof\`. The other two access entries went with their folders.
4. **The machine read again.** Nothing of the proof is left: none of the four folders, no profile, no access entry on
   Java's folder or on the folders above the four, no scheduled task, no program. The engine was running as it was
   found, with its 18 jobs. Free space was 56.06 GiB, against 55.61 before the teardown.

The fetched outputs and logs are kept privately, outside the repository.

## What step 3 takes from this one

- **The command line** (MR2-R3) is the argument list of the v2 runtime file's form, and the refusals' words above are
  what a job's line can name. A change to it is a change to the launcher's code, proven again (RR-5).
- **Java's home must reach the launcher as the real path,** spelled as Windows names it (MR2-R5). A home reached through
  a link is refused, and so is one inside `WORK\disc` or `WORK\run` (`reserved`).
- **A work folder outside ASCII is refused** (`ascii`, question 4). The job's line for it is step 3's.
- **The engine's access entry** on `menu-runtime\` is for the identity that follows from the name `lazymkv.menu`. The
  set-up prints it, and the engine derives it itself.
- **The set-up and the removal take the work folder.** Removing that folder is `lazymkvctl`'s. A caller takes every
  line but the `ok` one as a failure (MR2-E14).
- **A launch can wait up to 30 s** for the station's name before it starts or fails (MR2-E25). That wait is not in the
  line's `seconds=` and not under the time cap.
- **A session that leaves a tree too deep** (`call=walk_depth`, `revoke=failed`) must have its folder removed before the
  next launch: by the code, the sweep stops at the same tree. The table shows the first half, not the second.
- **The tests' stand-in runtime** knows none of the three new options. It needs them only if step 3 starts it through
  the v2 form.
- **The replay command** keeps neither the launcher's line nor a session's exit code or cause, so peak memory and an
  early end are not seen by lazymkv's own tools.
- **An early end leaves the driver's cache** in the session folder, about 2.6 MiB in the one case seen.

For step 4:

- The launcher's digest script exists; the manifest's key for its value and the gate's check are step 4's. `verified`
  is still empty in the manifest.
- The shipped launcher must be built in a cargo call of its own (MR2-E17), with none of the variables set that
  `menu-launch.yml` refuses.
- `menu-launch.yml` calls `menu-runtime.yml`. A workflow that calls both in one run would meet the artifact name
  `menu-runtime-windows-x64` twice.
- In a test build only `--test program` may be run; the unit tests check whole lines of the real build.

**Open with the owner:**

- The rulings MR2-E1 to MR2-E48. Three of them change something the plan had said: MR2-E11 (no entry limit on the
  access-list walks), MR2-E16 (two more inputs in the digest) and MR2-E25 (the wait for the station's name).
- Whether a running Edge or Chrome browser in the same sign-in holds the station's name. If one does, no session starts
  while it runs.
- The driver's early end, 1 of 355 sessions here and 3 of 5,375 logs before, whose cause was not found.
- Windows device names as picture names (MR2-E15).
- The timing test of the platform crate that failed once on the development machine
  (`bounded::tests::a_call_that_answers_in_time_is_passed_through`), which this branch did not touch.
