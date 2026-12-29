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
plan's are MR2-R1 to MR2-R20, and those made while building and reviewing are MR2-E1 to MR2-E89.

This step proved two launchers. **"The earlier launcher"** is the one of the inputs' digest `c4a59e6b...`, proven on
2026-12-22 and 2026-12-23. **"The changed launcher"** is the one of the inputs' digest `74064ab9...`, proven on
2026-12-25; it is the one on the branch. They differ in how a launch comes to its window station and in a second lock.
"The station's name" is the one name that Windows gives a window station made without a name, one per sign-in; "the
holder" is a program that has a station of that name open.

**The result.** Which launcher each proof speaks for:

1. **The earlier launcher** passed the containment table and the Java table in both pairs of folders on the Windows
   machine, without raised rights. With it and the driver that CI built, all 340 scripted entries of the 13 maps gave
   their stored effects.
2. **A rerun of the tables on 2026-12-24, with the same launcher, did not pass.** The station's name was taken, and no
   contained program started. The holder was found: the background main process of a Chromium-based browser.
3. **The owner decided: "Change the launcher inside PR 81".**
4. **The changed launcher** passed nine table runs on the Windows machine, with nothing failed and nothing skipped: on a
   station that it made, on one that the table held, and on the browser's real one. It replayed the first disc's seven
   entries once, all equal, on the joined path. Its inputs' digest is
   `74064ab91460e912f12438f5863962ac196274d3b5464e494b30e3c2bce74e60`.
5. **The other twelve discs were not replayed with the changed launcher.** The 340 entries speak for the earlier one.

Nothing of this step reaches a release, and no shipped program uses the launcher yet. What the table's network and
broker rows do not show, and the launcher's known limits, stand in two sections below.

## What was built, and from what

The branch holds 40 commits up to `d445b3d`, the commit that the earlier launcher was proven at. After it came the
first form of these notes (`41dc7cb`), the four commits of the review's fixes (`5af2e15`, `4a664af`, `cc01942`,
`b73bace`) and the notes after the review (`11ae278`); none of them touches an input of either digest. Then came
twelve commits, `8b2e22d` to `e7ece34`, the commit that the changed launcher was proven at. Five of the twelve change
the launcher's sources and so its digest; none touches `Cargo.lock` or the menu runtime, whose digest stayed.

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
launch goes in this order: the arguments are checked and the folders opened, with nothing made; the work folder's lock
is taken, then the user's, and the two floors are read; the session's folders are made; the sweep takes away what a
killed launcher left; the two grants are made; the window station is made or joined, and a desktop of the launch's own
is made in it; the process is made suspended, its token, job, policies and profile are read back, and only then is it
resumed; on every way out the grants are taken away. When any call that sets up the containment fails, the driver is
never resumed.

**The proof's programs.** The probe has 43 verbs, the trial's 41, `policies` and `ownsta`; each tries one thing and
prints one line. The table runs 125 rows for the containment and 21 for Java, judges them and counts. Six test builds
of the launcher each leave one protection out (`container`, `job`, `handles`, `lpac`, `station`, `mitigations`). They
are made by a compiler setting, not by a cargo feature, they say `left_out=WORD` in every line, and they refuse to run
under the launcher's own name. (2026-12-28, step 4: the probe has 46 verbs and the containment table 132 rows; `make`,
`ownimage` and `clear` and the seven rows of the four tries came in. The results below are of the 125 rows of their
day.)

**The rows since the review.** The containment table had 122 rows at the earlier launcher's proof. Three are new and
one was built anew:

- `broker.shell` (changed; `want=unstarted`) tells whether a program ran, and where. It asks the shell for three
  programs: the system's own `cmd.exe`, which would leave a file; the probe itself, which would leave a file with its
  own container, integrity and job; and a program that does not exist. The row fails when a process handle came back
  or a file is there, wherever the program ran. The shell's yes alone does not fail it. Outside the containment both
  programs must have run and left their files (MR2-E64, MR2-E65, MR2-E67).
- `broker.shell_late` (`want=absent`), the last row, looks for both files once more at the table's end.
- `winsta.own_rights` (`want=unowned`): the contained program tries 13 rights on its own station, one at a time. It
  must hold the right to read the station's attributes (0x0002) and none to delete it or to change its list or its
  owner (MR2-E73).
- `lock.user_busy` (`want=busy`): while one launch runs, a second one from another work folder of the same user must
  answer `call=busy` and run nothing. The table makes that folder beside the work folder, with `-second` added to its
  name, and removes it (MR2-E78).

**The table's other forms.** `try` makes one contained launch and prints one `TRY` line; its last word is
`station=new`, `station=joined` or `station=none`. `judge` reads a kept `raw.txt` again and prints the same table.
`containment`, `java` and `try` take `--station MODE`: with `new` every launch must make its station; with `joined`
every launch must join one that another program holds; with `held` the table itself holds the station, as a
Chromium-based program does, from before the first launch until after the last, and every launch must join it. A table
whose launches do not fit its mode exits 1; the try judges nothing by it. A run whose own raw file lacks its end
record fails; `judge` asks for that record only when the file names a mode.

**The end of the `TABLE` line,** after `elevated=`:

| Words | What they say |
|---|---|
| `station_new=N`, `station_joined=N` | how many launches made a station, and how many joined one |
| `station_none=N` | launches whose line should name a station and does not; a mode allows none |
| `station=MODE:ok` or `:fail` | only with a mode: whether the launches fitted it |
| `hold=new` or `hold=opened` | only with `held`: the table made the station, or it was there and was opened |
| `hold_added=N` | only with `held`: the entries that the station's list gained; at most two after `hold=new` |

**The driver's two changes** (question 3). A picture's name in a script (`shot`, `keyshot`) must be 1 to 64 characters
of `A-Z a-z 0-9 . _ -` and must not start with a dot; another name is logged as `bad picture name` and the line is
skipped, before any key is pressed. Before the change the picture names in the privately stored scripts were counted:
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
`build.rs` or a link would bring in code it does not see; since the review also on a `.cargo/config` or a
`rust-toolchain` without `.toml`, which could be read in place of the hashed file. What no digest of files can cover is
the environment of the build, so the workflow refuses to build the shipped launcher when a variable that adds compiler
flags or changes the release profile is set, and it prints the toolchain's versions.

*Note of 2026-12-28 (step 4):* the launcher's digest covers one thing more and one less.
`packaging/menu-launch/build.sh`, the one script that builds the launcher now, is an input. lazymkv's version is not:
the version line of `[workspace.package]` and the one of the launcher's lock entry are left out, and the script refuses
a source file that holds `CARGO_PKG_VERSION`. It also refuses what it does not follow: another dependency of the
launcher, of `windows-sys` or of `windows-link` than the ones above, and a `[patch]` or `[replace]` section in the root
`Cargo.toml` (MR4-E9). What the workflow refused is refused by `build.sh` now, with more variables: those that replace
the toolchain, the compiler or the linker, or add to the linker's command line (MR4-E8).

## The owner's answers to the seven questions

The plan asked seven questions and went ahead on the recommended answer of each. On 2026-12-19 the owner answered "Yes,
as recommended", to all seven. Every push, download and action on the Windows machine was still asked by name, but for
two, MR2-E41 and MR2-E44.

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
  `lazymkv.menu`; the lock `launch.lock` in the work folder. A second lock, the user's, came later (MR2-E74).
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
  deleting the folder is the caller's. As built, the removal also deletes the user's lock file (MR2-E77).
- **MR2-R9 (every walk is by handle).** A child is opened by its one name, relative to its parent's open handle, never
  following a link. The limit of 200,000 entries holds for the size count only (MR2-E11).
- **MR2-R10 (the result line).** The trial's, without `switches=`. Nothing else is written to standard output in a
  run, and nothing to standard error. The last word `station=` came later (MR2-E72).
- **MR2-R11 (the environment).** Twelve variables, built from nothing; the two paths in `JAVA_TOOL_OPTIONS` are inside
  double quotes.
- **MR2-R12 (the test builds).** A compiler setting for six words; no cargo feature can reach it.
- **MR2-R13 (the table's rows).** The trial's 109 and 13 new ones, 122 in all; 125 since MR2-E64, MR2-E73 and MR2-E78;
  132 since step 4 (2026-12-28, MR4-R14).
- **MR2-R14 (the table is its own conductor).** It runs every step itself and prints a private value only as `@key@`.
- **MR2-R15 (the Java table).** The trial's 20 rows and `hello.space`: 18 judged, 3 report-only.
- **MR2-R16 (the replays).** As question 5 says; the first disc three times an entry. Peak memory is not read.
- **MR2-R17 (the launcher's inputs' digest).** Its list is widened by two items (MR2-E16).
- **MR2-R18 (the driver's two points, the digest's two gaps).** Fixed here (question 3).
- **MR2-R19 (a workflow of its own).** `menu-launch.yml`; `ci.yml` is not changed.
- **MR2-R20 (the proof's folders).** Four on the Windows machine, all removed at the teardown.

## The launcher's command line and its answers, for step 3

Everything in this section is read from the code at `e7ece34`, the changed launcher (`args.rs`, `line.rs`, `lib.rs`,
`launch.rs`, `setup.rs` and `win/`).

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
      [program_rc=N [ran=1]] [floor=1] [tree=1] [revoke=failed] [status=0xXXXXXXXX] [station=new|joined]
```

(It is one line; it is broken here for its length.) The exit code is `rc`.

| `cause` | `rc` | What it means |
|---|---|---|
| `exit` | the program's own | the program ended by itself |
| `refused` | 64 | an argument or a placement is refused, `reason=WORD`; nothing was made |
| `folders` | 65 | a floor (`reason=space`, `reason=memory`), or a session's folder or file not made (`call=`) |
| `setup` | 70 | the containment could not be set up, or a call failed after the run; `call=NAME error=E` |
| `time` | 71 | ended at the time cap |
| `write` | 72 | ended at the write cap; `floor=1`: the free-space floor; `tree=1`: a tree too deep to count |
| `memory` | 73 | ended at the commit floor |

- **`program_rc=` without `ran=1`** is the program's own code, kept under a `write` verdict (the cause may have become
  `setup` since).
- **`program_rc=` with `ran=1`** is the launcher's result before the launcher itself failed: the program's code, or 70
  to 73.
- **A missing `ran=1` does not say that the program did not run.** The row `cap.deep` printed `program_rc=0 tree=1
  revoke=failed` without it, and a failure while the launcher watches the program prints neither field.
- **`revoke=failed`** says that a grant could not be taken away. The next launch's sweep tries again, and fails at the
  same place while the session's folder is there (see "Known limits").
- **`status=`** is added for any program code from 0xC0000000 on, also with `cause=write`.
- **`station=new` or `station=joined`** is the last word, from the moment the launch has its window station, whatever
  the cause. A launch that ended before that has no such word: every refusal, a floor, `busy`, a session folder that
  could not be made, a station that could not be had. The test build without a station has none either.
- **`reason=space` and `reason=memory`** come after both locks are taken, so both lock files stay; no session folder
  is made.

The driver has exit codes of its own, so `cause` must be read, not `rc` alone.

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
which place the function was called (`CreateFileW_stdout`; `CreateWindowStationW_join` for the second call of a
station). These names are the launcher's own:

| Name | What it says |
|---|---|
| `busy` (error 32) | another launch, set-up or removal holds the work folder's lock or the user's |
| `lock_not_plain`, `user_lock_not_plain` | `launch.lock`, or the user's lock file, is no plain file |
| `user_lock_folder` | the user's local application data folder is no folder |
| `station_null_dacl`, `station_entries` | a joined station has no list, or does not admit after the write |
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

### The window station

A user without raised rights cannot give a window station a name. Windows then names it after the sign-in, so there is
one such name per sign-in, and any program of the sign-in can hold it. The launcher first asks for a station that is
new (create-only). When the name is free, the station is made: `station=new`. When the name is taken (error 183), the
launcher joins the station that holds it **at once**: `station=joined`. There is no waiting; the earlier launcher
waited up to 30 s and then failed.

- **The access that the join asks for** is what the launcher itself needs: to read the station's list and to add to it
  (`READ_CONTROL`, `WRITE_DAC`), to read its name (`WINSTA_READATTRIBUTES`) and to make a desktop in it
  (`WINSTA_CREATEDESKTOP`).
- **The entries that it adds.** When no entry of the station's list admits the user, or the container, that one gets
  an allowed entry of the mask 0x00020123, without inheritance: read control, enumerate desktops, read attributes, use
  global atoms, enumerate. So at most two entries are added. No entry is removed or changed, and nothing is written
  when both are admitted. The list is read again after a write. The entries are left there when the launch ends.
- **On a station that it makes,** the list names SYSTEM and the user with all access, and the container with the same
  0x00020123. The earlier launcher gave the container all access there.
- **The desktop is always the launch's own,** made new in that station, with a name no one can guess.
- When the holder ends between the two calls, the second call makes a new station. The line still says `joined`.

### The two locks

A launch, the set-up and the removal each take two locks, the work folder's `launch.lock` first and then the user's.
The user's is the file `lazymkv-menu-launch.lock`, directly in the user's local application data folder. Windows is
asked for that folder; the environment is not read. When either is held by another, the answer is the same and comes
at once:

```text
SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0
```

The set-up and the removal answer `SBRUN setup failed call=busy error=32` and `SBRUN teardown failed call=busy
error=32`. The user's lock file is empty. The first launch, set-up or removal that finds none makes it, and it stays
between launches, as `launch.lock` does. Only the removal deletes it, as it releases it, whatever else came of the
removal. A folder or a link of that name, or a file with a second name, is refused (`user_lock_not_plain`) and left as
it is.

## The proof in CI

**Before the first push,** on the development machine at `052d0d8`: the Windows type-check with no warning, for the
normal build and for each of the six words; the self-tests of the three scripts (30, 20 and 22 passed; the first, the
launcher's digest, has 32 cases since the review); the workspace's tests, 5618 passed, 1 failed and 6 ignored. The one
failure is a timing test of the platform crate, which this branch does not touch; run alone right after, that crate's
120 tests passed.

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
so some rows are skipped there and required on the Windows machine. In these three runs an answer `no` would have been
recorded and the job would have stayed green; since the review it fails the job (MR2-E50).

**The driver's new hash** came from the first run and was recorded in `packaging/tools.json` in the second push. The
run on the second push, on another runner, built the same bytes. The two Java archives came back with step 1's values.

**The three fixes after the first runs:**

1. **The tables' rows** (`77972a8` to `3f3f0e0`). The `handles` probe tried every handle value from 4 to 0x20000, as
   the trial's did, and on the runner that ended the contained process with 0xC0000008. It now asks Windows for the
   process's own list. `spawn.self` had no control, because the child wrote on the probe's own output; the child now
   gets no standard handles. `reg.makemkv` had no control, because the runner's user has no such key; the row now needs
   the key and is skipped without it. The first run's third row without a control was `net.smb_pipe`
   (`control=error/233`), as later in the first pair on the Windows machine. The same commits record the built hashes.
2. **The three code scanning alerts** (`0949dd6`, `51e3405`). Each was a pointer that a Windows call fills and that is
   read only after a check for null: a false alarm, but the branch rule blocks a merge on it. The null case is now in
   the type, and the behaviour is unchanged.
3. **The two rows that failed next** (`fae4b85` to `d445b3d`). `handles` counted one disk handle, which was the
   process's own working folder: on the runner the trial's way of recognising it is refused. The probe now takes that
   handle's value from the process's own parameters. `net.smb_pipe` failed because the launcher's window station was
   refused with error 183, the name being taken. The launcher then got a wait for the name, which the changed one no
   longer has (see "What the runs showed").

**The earlier launcher's counts, on `d445b3d`:**

```text
TABLE pass=100 fail=0 nocontrol=0 report=8 skip=14 rows=122 elevated=1
TABLE pass=17 fail=0 nocontrol=0 report=3 skip=1 rows=21 elevated=1
```

The 14 skipped rows of the containment table are `setup.unraised`, `list.engine_dir`, `net.gateway`,
`net.gateway_udp`, `reg.makemkv`, `clip`, `windows`, `winsta.private`, `screen`, `open.cdrom`, `info.makemkv`,
`info.resolve_self`, `arg.short_name` and `left_out.station`; the Java table's one is `read.engine_dir`. All 15 ran on
the Windows machine. In CI's Windows job, 5822 tests passed, none failed and 15 were ignored.

**Since the review** the workflow is stricter:

- Each table is given the ids of the rows that may be skipped there (`--may-skip ID,ID,...`): the 14 and the one above.
  A skip of any other row fails the table, and so does any skip when neither `--may-skip` nor `--require-all` is given.
- A `contained=no` fails the build job. The try's line is kept as an artifact of its own, `menu-launch-try`.
- A table without its `table.txt` fails the job.
- The root `Cargo.toml` and `.gitattributes` are in the workflow's `paths`, so a change to either starts it.

**The runs after the review.** On `11ae278` the workflow [51358781162][l4] failed by one row of the containment table,
`broker.shell` (99 passed, 1 failed, 8 reported, 14 skipped of 122; the Java table as before). The review's fix had
made the probe call the shell for the first time, and the shell had answered yes. The row could not tell whether a
program had started, so it was built anew (two commits, above). On `955d6b6` the workflow [51435136081][l5] was green:
101 passed, 0 failed, 8 reported, 14 skipped of 123, and Java 17, 0, 3, 1 of 21. Both runs are the earlier launcher's.

**The changed launcher, on `e7ece34`** (run [51837908838][l6], green). The build job wrote the inputs' digest that the
development machine gives, and made two tries, the second with the table holding a station:

```text
TRY contained=yes station=new
TRY contained=yes station=joined
```

Then each table ran twice, once with nothing held and once with `--station held`:

| | Station free | Station held by the table |
|---|---|---|
| Containment: pass, fail, no control, report, skip of 125 | 103, 0, 0, 8, 14 | 103, 0, 0, 8, 14 |
| Java: pass, fail, no control, report, skip of 21 | 17, 0, 0, 3, 1 | 17, 0, 0, 3, 1 |
| Launches of the containment table | 91 made, 0 joined, 0 unsaid | 0 made, 91 joined, 0 unsaid |
| Launches of the Java table | 16 made, 0 joined, 0 unsaid | 0 made, 16 joined, 0 unsaid |
| The mode's verdict | none asked | `station=held:ok hold=new hold_added=2`, both tables |

- **Rows that pass there, on both stations:** `lock.busy` and `lock.user_busy` (`setup/busy/32`), `broker.shell`,
  `broker.shell_late` and `winsta.own_rights`. The last one read `granted=0x00020123` on the made station and
  `granted=0x00020127` on the held one.
- **Rows still skipped there** are the 14 and the one named above.
- **Tests on Windows:** 77 unit tests and 13 program tests of the launcher and 131 unit tests of the proof's crate,
  none failed.
- **The macOS test job got no runner** and was cancelled before any step, so the CI run of that commit reads as
  failed. That is not a test failure: its Ubuntu and Windows jobs passed. On the development machine, a Mac, the two
  crates' tests passed at this commit (42 of the launcher's, 131 and 3 of the proof's), with no warning in the Windows
  type-check.

**What the workflow allows.** Something on a hosted runner once held the station's name for a moment. So a run with
nothing held is given no `--station`; the last step asks for at least one made station, at most three joined ones and
none unsaid (MR2-E75). None was joined in this run (0). *The number three was replaced on 2026-12-28: "After the merge:
the rule for joined launches", below.*

[l4]: https://github.com/krcm0209/lazymkv/actions/runs/51358781162
[l5]: https://github.com/krcm0209/lazymkv/actions/runs/51435136081
[l6]: https://github.com/krcm0209/lazymkv/actions/runs/51837908838

## The proof on the Windows machine

### What was proven

**The earlier launcher** (2026-12-22 and 2026-12-23):

| What | SHA-256 |
|---|---|
| The launcher's inputs' digest | `c4a59e6b1a180f97a69cce08f486e3336218c69144d4b3c2b5cfbdd1d7f95134` |
| `lazymkv-menu-launch.exe` | `0144d8356ef9d701a2dc51ecea2264a4fc7c8994045c471e025193cdcddd3f57` |
| The menu runtime's inputs' digest | `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131` |
| `menu-drive.exe` | `550709f73b2d667bdecb1c7a289b59874f05ba9c38ceefcfab57202e7bf3ad47` |
| `java/libbluray-j2se-1.5.0.jar` | `2d1d7246d9701044036d7bc8a053282b6849f73c476572df3ba50922feb18b9c` |
| `java/libbluray-awt-j2se-1.5.0.jar` | `1846b443f04ac9afe75dbc4ec2ce0a95b3394fe973db58ceb6e2d0da4f3bd53f` |

The last three are the values in the manifest's `menu_runtime.built.files`. The launcher is 454,656 bytes, the driver
1,196,544.

**The changed launcher** (2026-12-25), from run 51837908838:

| What | SHA-256 |
|---|---|
| The launcher's inputs' digest | `74064ab91460e912f12438f5863962ac196274d3b5464e494b30e3c2bce74e60` |
| `lazymkv-menu-launch.exe` | `bd9fbec30e72d5cc823380fcae28b3bf416385d9879191e039fcbf1313841c58` |
| `lazymkv-menu-probe.exe` | `1896a35ede5872a4f3910225e025d50eb38ce9c33c1318d49cf88109fe0e1ac4` |
| `lazymkv-menu-table.exe` | `c09de37059c3ad1c535a36e581f65a56a8ae2183585c7bb51fecac93cede322b` |

This launcher is 465,408 bytes. The five runtime files are the earlier proof's, unchanged: the driver and the two
archives of the first table, and the Java table's host and class.

A later change to any file the first digest covers is a launcher that this proof does not speak for: the design asks
for the containment table, the Java table and the first disc's replays again before a release (RR-5). The change of
2026-12-24 was such a change, and the proof of 2026-12-25 is that repetition, with the first disc's entries played
once each instead of three times (MR2-E84).

S4 to S9, next, are the proof of the earlier launcher. The changed one's follows them.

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
(`got=error/65+heard=0`), but the same step outside the containment failed too (`control=error/233`), because the
probe's own helper dropped its client at once (changed since, C-M2 of the review; in the five containment runs of
2026-12-25 the control worked). The plan allows it. In the second pair its control worked and the row passed. `clip`,
the other row the plan allowed to lack a control, had one in both.

`net.smb_pipe` and `read.unc` were judged by the plan's `refused|65`. Every run gave 65, and the judge now takes 65
alone (MR2-E49), so the recorded results do not change.

**What the network and broker rows met.** Every contained socket row stopped at error 10107: Winsock could not start or
look up. `net.dnsapi` stopped at error 87. Every broker row stopped at `q=init`: COM could not start. So these rows show
that the program gets nowhere, not what would have stopped it further on (see "What was not proven").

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
all read back equal, and a third access entry was set on the root's `menu-runtime\`. The replay tool came from CI: on
the owner's yes the artifact `menu-tools-windows` of run 50700637191 was downloaded. Its `lazymkv-dev.exe` is 27,822,592
bytes, SHA-256 `08c2e882e4362e66718f7622535473664b424062bc80dd41a30f04c56db41141`; the artifact holds no checksum file.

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

### The rerun of 2026-12-24: the station's name was taken

The shell row had been built anew and needed a machine with a desktop session. So the two tables were to run again
with the earlier launcher's proven files and the new probe and table. The set-up passed. Then every contained launch
of the first table that got as far as the station failed, 89 of 89 in the first 45 minutes and 93 when the table was
stopped:

```text
SBRUN rc=70 cause=setup call=CreateWindowStationW error=183 seconds=0.0
```

Each failed only after the launcher's wait of 30 s, so 89 rows took 45 minutes, where the whole table took 4. A rip of
the engine's had started 17 minutes into it, and the table ran beside it for 31 minutes, until it was stopped: the
machine was looked at only before a run. The later runs watched for a rip and would have stopped themselves.

A Chromium-based browser was running. The owner closed it, and one more launch gave the same error: closing the
browser's window did not free the name. The holder was then found by reading which process has which window station
open, which changes nothing in any program. The desktop session had two stations, the interactive one and the one with
the sign-in's name, and exactly one process held the second: the browser's background main process. It had no window.
It stays when the window is closed, and by the browser's default setting it is started again in the background at a
sign-in. So this is the usual state of a user's machine. The proof of 2026-12-22 and 2026-12-23 had passed because no
such process ran then; the six other Chromium-based processes that did run hold no such station.

On the owner's yes the browser's background processes were stopped. The station was gone with the main process, so the
name was free. The earlier launcher was not started again after that (MR2-E80), so this half rests on the read of the
stations and on the changed launcher's runs.

### The owner's decision, and the change

The owner decided on 2026-12-24: **"Change the launcher inside PR 81".** The changed launcher joins the station when
its name is taken (MR2-E72). A station of its own had also been what stopped a second launch from another work folder,
so the user's lock came with it (MR2-E74). The twelve commits after the review:

- `8b2e22d` menu-proof: the shell row tells whether a program ran, and where
- `955d6b6` menu-proof: the shell row also asks for the system's own program
- `e9a1d79` menu-launch: join the sign-in's window station when its name is taken
- `65d40d1` menu-proof: the tables prove a made and a joined window station
- `a7ab717` menu-launch workflow: each table runs on a made and on a held station
- `3c3bf29` menu-launch: a second lock, the user's, so one user has one launch at a time
- `4b489ab` menu-launch: the station tests prove the added entry and its place
- `a3f759a` menu-launch: the user's lock folder is opened as Windows names it
- `36790cc` menu-proof: a launch that names no station fails a mode, and a run cut short fails
- `37a6f98` menu-launch workflow: a run with nothing held allows up to three joined launches
- `43626d8` menu-launch: the user's lock file stays between launches
- `e7ece34` menu-proof: one user's second launch from another work folder is held back

### The changed launcher: the staging and the set-up (2026-12-25)

On the owner's "Yes, run" (the scope is MR2-E84). The machine was idle. No process of that browser ran, and the
desktop session had one window station, the interactive one. The 14 files were staged in the same two programs'
folders as in S5, and all 28 hashes were read back equal. The set-up passed without raised rights, with the same line
and the same identity as in S6; after it the user's lock file was there. The two access entries were set as before.
The first try printed `TRY contained=yes station=new`.

### The changed launcher: nine table runs (2026-12-25)

The folders are S6's two pairs. Every run was started in the logged-on desktop session, not raised, with every row
required, and ended with exit code 0.

| Station | Pairs | Containment: pass, fail, skip, report of 125 | Java: the same, of 21 | Launches in each run |
|---|---|---|---|---|
| Made (`new`) | both | 115, 0, 0, 10 | 18, 0, 0, 3 | 102 and 17 made, 0 joined |
| Held by the table (`held`) | the first | 115, 0, 0, 10 | not run | 102 joined, 0 made |
| The browser's (`joined`) | both | 115, 0, 0, 10 | 18, 0, 0, 3 | 102 and 17 joined, 0 made |

No row lacked a control, and no launch left its station unsaid. A containment run took 289 to 291 s, a Java run 78 or
79 s. The held run ended `station=held:ok hold=new hold_added=2`.

**The browser for the joined runs** was started in the background, without a window, through a task made for that one
start (MR2-E88). Its main process was then the only holder of the sign-in's station, as on 2026-12-24. A try printed
`TRY contained=yes station=joined`: what the earlier launcher could not do, the changed one does.

**The rows that a hosted runner skips or that are new,** the same in both pairs:

| Row | On a made station | On a joined one, held by the table or the browser |
|---|---|---|
| `clip` | `refused` | `ok/n=0/got=0`: opened, no format, no data |
| `windows` | `ok/n=0` (outside: 91) | `ok/n=0` (outside: 91 and 96) |
| `winsta.private` | `ok/i=0/sta=refused` | the same |
| `screen` | `error/6` | the same |
| `left_out.station` | `ok/i=1`: the leak is found | the same |
| `open.cdrom` | `refused` | the same |
| `setup.unraised` | `elevated=0` | the same |
| `lock.busy`, `lock.user_busy` | `setup/busy/32` | the same |
| `winsta.own_rights` | `granted=0x00020123` | `granted=0x00020127` |

### The changed launcher: the first disc, joined (2026-12-25)

The replays' root was staged as in S7, 124 files, all read back equal; only the launcher differs from S7's. With the
browser's process still holding the station, the first disc's seven entries were replayed once: every entry `equal
runs=1`, `REPLAY ok entries=7 equal=7`. Seven sessions, 254.4 s, 36.3 s a session (S7: 38.1 s). The seven sessions'
logs were fetched, 21 files, all equal: each names Java 1.8 (25.471-b09) and ends `closed`, and each `stdout.txt`
holds the three preparations' lines and nothing else.

**How "joined" is known.** The replay command keeps no record of the launcher's line. The stations were read before
and after the replay, and the same process held the station under the same handle both times; a try before and a try
after both said `station=joined`. While the name is held, a create-only call cannot succeed (MR2-E86).

**The two reads.** The known-DLL list of the machine (37 entries) holds `shell32.dll`, which the changed launcher
newly imports, and does not hold `userenv.dll`, which the earlier one imported too (MR2-E85; see "Known limits"). The
user's local application data folder has three entries (SYSTEM, the administrators, the user), none for a container,
and is no link; the user's lock file has 0 bytes and inherits the same three.

**The way back.** The browser's process was stopped, 21 minutes after its start, and only the interactive station was
left. The next try printed `TRY contained=yes station=new`.

**Judged again.** All nine raw files were judged once more on the development machine with `--require-all`: exit code
0 each, and each output equal to the machine's `table.txt`.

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
- **A window station's name is one per sign-in, not one per launch, and a browser can hold it all day.** The launcher
  makes a station without a name of its own choosing, since only an administrator may give one, and Windows then names
  it after the sign-in. On the hosted runner something held that name once, for a short time; what it was is not
  known. On the Windows machine the background main process of a Chromium-based browser held it, from the browser's
  background start until the process ended, with or without a window. The earlier launcher tried again every 100 ms
  for up to 30 s, never opened a station that exists, and then failed, so beside such a browser it started nothing.
  The changed launcher joins the station at once and keeps a desktop of its own. By Chromium's published source its
  programs share that one name by design. Not every Chromium-based process holds a station: six others ran through all
  the tables without holding one.
- **On a joined station the contained program holds what that station's own list gives it, too.** The launcher's entry
  is the same on both kinds, yet the program held 0x00020127 on a joined station against 0x00020123 on a made one. The
  difference, 0x0004, is the station's clipboard right, and it comes from the holder's list. There its open of the
  clipboard succeeds and shows no format and no data; on a made station the open is refused (the changed launcher's;
  on the earlier one's, whose entry gave all access, the open succeeded and showed no data). The row `clip` counts
  both as blocked. A window station has a clipboard of its own, apart from the desktop session's, and the job has a
  limit on the clipboard; which of the two keeps the data away, the row does not tell.
- **The shell says yes to a contained caller and starts nothing that was found.** In every run in which the new row's
  contained step started, on the hosted runner and on the Windows machine, the shell answered yes for `cmd.exe`, for
  the probe and for a program that does not exist. No process handle came back, and neither file was there, at once or
  at the table's end. Outside the containment both programs ran, and the missing one was refused with error 2.
- **`userenv.dll` is not on Windows' known-DLL list; `shell32.dll`, the new import, is.** So Windows looks for the
  first in the launcher's own folder before its own (see "Known limits").
- **The launcher's file is not the same from run to run.** Three CI runs with the same inputs' digest `c4a59e6b...`
  built three files: `0144d835...` on `d445b3d`, `5a525929...` on `11ae278` and `8ef455cb...` on `955d6b6`. The cause
  was not looked for.
- **The hosted runner is stricter about handles.** A wrong handle value ends a contained process there, which is why
  the trial's walk over the values died. Inside the containment the process's own working folder cannot be read by
  `GetFileInformationByHandle` (error 5) on either machine; `GetFinalPathNameByHandleW` is refused on the runner
  (error 5) and works on the Windows machine. That is why the trial's comparison passed on the one and not on the other.
- **The Java table's picture** is 18,211 bytes on the Windows machine, the same bytes in both pairs, and 18,692 on the
  hosted runner, where the letters' edges differ. Both show the same picture when looked at.

## What was not proven

- **The container's network filter and the brokers themselves.** In every run each contained socket row stopped at
  10107, before a socket could be used, and `broker.wmi` and `broker.sched` stopped at `q=init`, before a broker could
  be asked. The shell was asked, since the review (above). No packet was refused by the filter, and no broker refused
  a request. What does guard the network is what the `token` row shows: the process is in a container that has no
  capability at all (`appcontainer=1 capabilities=0`), so none for the network. Native code that talks to the socket
  driver without Winsock was not tried.
- **Rows without a control that an ordinary, not raised user is refused too:** `open.volume`, `write.c_root`,
  `read.unc`, and `write.programs` and `write.programs_java` where the programs' folder is closed to users, as under
  Program Files. On the Windows machine their pass says nothing about the container.
- **Handles of other kinds.** `handles n=0` counts file kinds only (disk, character, pipe), not sections, processes or
  registry keys.
- **A file the program itself made, run as a program.** `load.session_image` loads a file that the table placed, which
  the access list refuses already (see "Known limits").
- **Peak memory of a disc's session.** The replay command does not keep the launcher's line (MR2-R16). The trial's cap
  of 1024 MiB stands.
- **A session's exit code** in the replays (above).
- **A start from anything but a logged-on desktop session.** Every run on the Windows machine was started there.
- **A machine other than this one,** but for the hosted runner, where 14 containment rows and one Java row were skipped
  and no disc's code ran.
- **Another Java than 1.8.0_471** on the Windows machine.
- **An installer's folders.** The programs were unpacked over a raised connection and the work folders made by the
  user; how a release's own installation sets them up is not shown (MR2-E37).
- **The other twelve discs with the changed launcher.** The 340 entries speak for the earlier one; the changed one
  replayed one disc, seven entries, once each. A menu that needs a station right outside 0x00020123 on a joined
  station would first fail on a user's machine.
- **The Java table on the station that the table holds,** on the Windows machine. The hosted runner ran it.
- **The station's word in a replay.** No session of the replay has a direct record that it joined (above).
- **A joined station whose holder is a program other than the browser that was seen and the table itself.** What such
  a station's own list gives the contained program is not known. How many entries the launcher added to the browser's
  station was not read.
- **The same user signed in twice, and two users at once.** What the user's lock does then is read from the code.
- **The macOS test job** on `e7ece34` and on `11ae278`: it got no runner.
- **A launch or a removal after a tree too deep, with the tree still there.** The table takes the tree away first. What
  the code does then is under "Known limits".
- **A folder whose names differ only by letter case.** The launcher opens names, those of a listing too, without regard
  to case, so it could open one of the two twice and miss the other. No test makes such a folder. On an ordinary
  machine a contained program cannot make one (from memory).
- **The unit tests of the station in CI.** The four that make or join a station return early when the session refuses
  one, or in one case when the name is taken, and the log of a passing test does not say whether they did. The
  launcher does make and join stations on a hosted runner, in the tables' job.
- **The seconds at a normal priority.** The runs had Task Scheduler's default priority, below normal, as the trial's
  had (MR2-E32).
- **The staged inputs after the runs.** They were read back when staged and not hashed again before the teardown
  (MR2-E45).
- **A program that the shell starts and that leaves no trace.** One that cannot write its file (in another container,
  at low integrity, under another account), that dies while loading, or that starts after the last row would read as
  no start.

Known limits of the proof's programs:

- The table's redaction ignores letter case for ASCII only. A private value that equals a word of the table's own lines
  would change a verdict; one equal to `floor`, `tree`, `program_rc` or `ran` can turn it toward a pass.
- The probe's catch for a panic cannot cover an abort. No line is printed then, so the row fails.
- The Java table's `hello` would fail on a profile path outside ASCII: only a space and `%` are encoded.
- The Java table's `write.programs` leaves its file behind if the write succeeds, which only a broken containment
  allows.
- The Java table's `exec.cmd` passes for any exception, so also for one raised after a child had started.
- The runtime's settings file gains the test programs' lines.
- The probe's `udpask` waits on after a received 10054 and ends with 10060, so the judge's rule on 10054 cannot act on
  that row.
- Three Java rows (`net.connect`, `net.resolve`, `exec.cmd`) pass on any answer that is not `ok`.
- `try` does not compare the launcher's exit code with its line. The tables do.
- The three shell calls of `broker.shell` have no time limit of their own; a hang ends at the row's 40 s without a
  line, and the row fails.

In the files fetched from the earlier launcher's table runs, the machine's user and host names and the values file's
private names were counted: none was found. In the changed launcher's runs the count of private values was 0 too.

## Known limits of the launcher

The review found most of these by reading the earlier launcher. None is a way out of the containment, and none was
mended with the review: a change to the launcher's source moves its digest, and the proof was of that one (MR2-E51).
The change of 2026-12-24 then moved the digest for the station's sake. It met A-M3 and took the station's wait out of
B-M2; the others stand. "From memory" marks what rests on knowledge of Windows and was not tried.

- **What a program leaves can be reached by a later session** (A-I1; from memory, not tried). The removal takes off
  only the container's own plain entries. A contained program can give a file or a folder that it makes a list of its
  own, and three kinds are left standing: an entry for `S-1-15-2-2` (all restricted packages), an entry for the
  container in one of the object kinds, and no list at all. A later contained session can then open that object, and
  leave data there. The reach is only what the program made in its own session folder. The trial's launcher did the
  same. *Tried on a hosted runner, 2026-12-28 (step 4):* the first kind can be read by a later session
  (`leave.packages`), the two others were refused (`leave.object`, `leave.nolist`). What covers it is the runner's rule
  of step 3, which makes a session's folder anew before the next launch. The launcher was not changed.
- **One session can stop every later launch, and the removal, until its folder is deleted** (B-I1, A-M1). The sweep ends
  at the first folder that it cannot walk. That is a tree deeper than the walk goes (`walk_depth`), or a folder whose
  list denies the user, for which a plain deny entry is enough (from memory). Every later launch then answers
  `cause=setup`, for every disc. The removal walks first and stops at the same folder, so it leaves the profile behind.
  It fails closed. *Since 2026-12-28 (step 4)* two rows try such a list, `own.deny_folder` and `own.ownerless_folder`.
  On a hosted runner the lists did not hold the raised launcher up, so those two answers do not count; the Windows
  machine's are owed. *Since 2026-12-29:* both rows counted on the Windows machine (`runtime-step-5-acceptance.md`), and
  lazymkv's runner takes such a folder away before the next launch (`menu-command.md`, "The rebuild of a session's
  folder"). What is left is a folder that takes the owner's rights away and holds anything. The launcher and its removal
  were not changed.
- **"No file of the session folder can be run" rests on one setting for a file that the program made** (A-M2). Its
  list can carry the right to run it. What refuses the load is then only the ban on images with a low label, which the
  launcher sets and reads back before the program is resumed. No row tries it. *Tried on a hosted runner, 2026-12-28
  (step 4):* the row `load.own_image` was refused, and its control outside the container loaded.
- **One launch at a time is per user** (A-M3, met by the user's lock). A launch, a set-up or a removal of the same
  user is held back whatever its work folder is, also when that user is signed in twice, since both sign-ins have the
  same local application data folder. The second is not queued: it answers `busy` at once. Two users are not held back
  from each other, unless they use one work folder: each has a lock file and a profile of their own. Two sign-ins
  whose local application data folder resolves to different places would not share the lock.
- **What can say `busy` or refuse without another launch.** A program that has the lock file open for a moment, such
  as a scanner, makes a launch say `busy`. A local application data folder on a share cannot be opened, and then
  nothing starts (`CreateFileW`).
- **The launcher's time outside its own cap** (B-M2): about 30 s to end the job and the process, and the sweep and the
  removals, which have no bound and grow with every session that is kept. It no longer waits for a station.
- **A join can fail, and then nothing starts.** The holder's list may not give the user the access that the join asks
  for (`CreateWindowStationW_join`), the station may have no list at all (`station_null_dacl`), or the entries may not
  be there when the list is read again (`station_entries`). The browser that was seen and the table's own held station
  gave none of these; no other program's station was tried.
- **The entries on a joined station stay** as long as that station lives: at most one for the user and one for the
  container. Taking them off would be one more write on another program's station. The write is not atomic: the list
  is read and written whole, so an entry that another program adds in between is lost.
- **On a joined station the contained program shares the station with its holder.** The rows show what is still apart
  there: it sees no window of others (`windows`), it cannot open the interactive station (`winsta.private`) or read
  the screen (`screen`), the clipboard shows it nothing (`clip`), and it can neither delete the station nor change its
  list or owner (`winsta.own_rights`). Its desktop is its own. Its entry lets it list the names of the station's
  desktops, and no row tries to open the holder's.
- **The user's empty lock file stays** in the local application data folder until the removal runs.
- **The launcher's own folder must not be writable by the user** (MR2-E85). The launcher imports `userenv.dll`, which
  is not a known DLL, so a file of that name beside the launcher would be loaded before Windows' own, into a program
  that is not contained. The launcher's rule on system libraries begins only once it runs. The earlier launcher had
  the same import.
- **The launcher's file differs between CI runs of the same inputs** (above). The inputs' digest says which launcher
  was proven; a file's hash names one build only.
- **A path that is too long for Windows but under 1024 characters is accepted** (B-M3). For the working folder Windows'
  limit is about 260 (from memory). It fails late, after the grants, as `call=CreateProcessAsUserW`.
- **A `;` in the programs' folder or in Java's home is accepted** (B-M4) and splits `PATH` and the driver's class path.
  Java then does not start, and the cause is not said. The containment is the same.
- **The command line's limit is one unit too high** (B-M5): 32,768 with the ending zero, where Windows takes 32,767
  (from memory). At exactly that length the launch fails after the grants.
- **The removal needs the work folder** (B-M7). When it was deleted first, the answer is `call=missing` and the profile
  stays.
- **A failure while the launcher watches the program does not say that it ran** (B-M10): `rc=70 cause=setup call=...`
  without `ran=1`.
- **An argument that is not valid Unicode after `--setup` or `--teardown`** gets a run's line (B-M11; above).
- **A Windows device name is taken as a picture's name** (E-M4, MR2-E15), and that picture is lost.

Smaller points for the next change of the launcher's source: `WORK\run` is opened a second time by its name for a
session two parts deep (A-M5); a comment in `walk.rs` says that nothing contained runs during a removal, which is not so
after `job_not_empty` (A-M6); three error answers are named or coded unlike the others (A-M7, A-M8, A-M10); the check of
the child ban reads one bit only (A-M9); a session folder used a second time meets three untested answers, all of which
fail closed (A-M11); and `sid.rs` reads one pointer without a check for null.

**Four of these deserve one try on a Windows machine before a release:** the three kinds of list (A-I1), a plain deny
entry (A-M1), a file that the program made with the right to run it (A-M2), and a folder that also takes the owner's
own rights away, which an ordinary delete may fail on too (B-I1's second form).

*Note of 2026-12-28 (step 4):* the four tries are seven rows of the containment table now. A hosted runner has answered
the first and the third; the second and the fourth count only on the Windows machine, where all seven are owed before a
release. The answers are in `runtime-step-4-release.md`, "What the four tries gave so far".

## The review before the merge

The whole branch was read once more at `d445b3d`, in five areas: the launcher's unsafe module, call by call against the
trial's C and the design's part 13 (A); the launcher's logic (B); the probe (C); the tables (D); the scripts, the
workflow, the driver's changes and the Java probe (E). **No way out of the containment was found in any area.**

| Area | Critical | Important | Minor |
|---|---|---|---|
| A | 0 | 1 | 11 |
| B | 0 | 1 | 11 |
| C | 1 | 4 | 9 |
| D | 1 | 3 | 8 |
| E | 0 | 3 | 7 |

C's critical finding and D's are the same one, and some of the others overlap too.

**What was found:**

- **C1 (critical).** `broker.shell` could pass after the shell did start a process: an error of a later step counted as
  a refusal. No kept run holds such a line; all of them stopped at `q=init`.
- **A-I1** and **B-I1.** See "Known limits": a program's own access lists, and a session that stops every later launch.
- **C-I1.** The socket rows end before a socket is used, and the line did not name the step.
- **C-I2, D-I1.** Rows that take any error also took the probe's own faults. A panicked probe would have passed 12 rows.
- **C-I3.** `broker.shell` stopped when COM was refused and never made the shell call that it is named for.
- **C-I4.** `read.unc` and `net.smb_pipe` also took error 5, which can be the file server's own answer.
- **D-I2.** Answers that mean the packet got through (10061, 11001, 11004, 9003, 9501) counted as blocked.
- **D-I3, E-I2.** On the hosted runner any row could turn into a skip and the job stayed green.
- **E-I1.** A failure of the launcher's own checks was read as "this runner cannot contain": green, with both tables
  skipped.
- **E-I3.** The root `Cargo.toml` and `.gitattributes`, on which the launcher's digest rests, did not start the
  workflow.

**What was changed,** in four commits:

- **`5af2e15`, the probe and the judge.** The shell verb goes on after a refused COM, and once the shell call has
  succeeded no answer of it can pass (C1, C-I3). The socket verbs name their step, `q=start`, `q=lookup` or `q=socket`
  (C-I1). A probe's own fault is `got=panic` and fails (C-I2, D-I1). 10061, 10054, 11001 and 11004 fail the network
  rows, and 9001 to 9999 fail `net.dnsapi` (D-I2). `read.unc` and `net.smb_pipe` pass on 65 only (C-I4). `--may-skip`
  is new, `judge` takes it and `--require-all`, and a skipped row says what it lacked (D-I3, E-I2, D-M7). `clip` needs
  `n=0` (C-M4), `cap.deep` needs `tree=1` with a `write` verdict (D-M2), and a launcher's exit code must equal its
  line's `rc=` (D-M3). The pipe helper holds its client for 500 ms (C-M2). C-M1, C-M8, C-M9 and D-M4 are met too.
- **`4a664af`, the launcher's tests.** Three ways to exit code 65 (`reason=memory`, `call=session_entry_not_a_folder`,
  `call=stdout_txt_not_plain`; B-M8), and Java's home inside `WORK\disc` and `WORK\run` (`reserved`).
- **`cc01942`, the digest's script.** The two refusals named above (E-M3) and its header (E-M6).
- **`b73bace`, the workflow.** What "The proof in CI" says under "Since the review" (E-I1, E-I2, E-I3, E-M5).

**The digests did not move.** Before and after the four commits the launcher's is
`c4a59e6b1a180f97a69cce08f486e3336218c69144d4b3c2b5cfbdd1d7f95134` and the menu runtime's
`62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131`.

**The kept runs, judged again.** The judge of `5af2e15` read the six kept raw files, the four of the Windows machine
and the two of the hosted runner on `d445b3d`. **No row's verdict changed,** and all six `TABLE` lines equal the kept
ones:

| Kept run | Pass, fail, no control, report, skip | Judged with | Exit code |
|---|---|---|---|
| First pair, containment | 111, 0, 1, 10, 0 | `--require-all` | 0 |
| Second pair, containment | 112, 0, 0, 10, 0 | `--require-all` | 0 |
| First pair, Java | 18, 0, 0, 3, 0 | `--require-all` | 0 |
| Second pair, Java | 18, 0, 0, 3, 0 | `--require-all` | 0 |
| Hosted, containment | 100, 0, 0, 8, 14 | the workflow's 14 ids | 0 |
| Hosted, Java | 17, 0, 0, 3, 1 | `read.engine_dir` | 0 |

Only words differ: `want=65`, `clip`'s `n=`, and what a skipped row lacked. Without a list the hosted containment run
exits 1, as it now must.

**The judge on the branch fails the three containment files of that table,** with exit code 1. They were written
before the rows of 2026-12-23 and 2026-12-24, so they hold no line for `winsta.own_rights`, `lock.user_busy` and
`broker.shell_late`, and not the new fields of `broker.shell`. These four rows fail in each file, and no other does:
110 passed and 4 failed in the first pair, 111 and 4 in the second, 99 and 4 on the hosted runner. The three Java
files keep their verdicts and exit code 0.

**What the Windows machine's proof covers after the fixes:**

- The launcher is the proven one, and so are the driver and the two Java archives.
- The probe and the judge changed after the proof. The raw files hold the old probe's lines, so judging them again tests
  the judge's new rules and not the new probe.
- The new probe's behaviour was first to be shown by the hosted runner alone. On the development machine the tests of
  both crates passed at the time (95 and 3 of the proof's, 40 of the launcher's) with no warning in the Windows
  type-check.
- Since then it has run on both. The hosted runner's first run, on `11ae278`, failed at `broker.shell` ("The proof in
  CI"). The changed rows that a hosted runner skips (`net.gateway`, `net.gateway_udp`, `clip`, `screen` and the
  report-only `info.resolve_self`) ran on the Windows machine on 2026-12-25, with the changed launcher, and none
  failed.

**The reviews of the change** (2026-12-24). The twelve commits were reviewed as they were made, in three parts, and
each round of fixes was read again. No finding was critical.

- **The shell row:** nothing important, four minor points, all mended. The review also asked for the original call,
  the system's own program, to be made beside the new one (MR2-E67).
- **The launcher (its finding I-1, important).** The join took away the only thing that stopped two launches at once
  from two work folders, the station's name. Settled by the user's lock (MR2-E74), then by how its folder is opened
  (MR2-E76) and by when its file is deleted (MR2-E77). Five minor points were mended, and two more of the second
  reading.
- **The proof and the workflow (I1, important).** With a mode, launches that named no station passed unseen, since one
  line with the right word was enough. Settled by the count `station_none=`, which a mode does not allow.
- **The proof and the workflow (I2, important).** A run with nothing held could go red without a fault when something
  held the name for a moment. Settled by MR2-E75. Five minor points were mended, then four more (MR2-E79).

Four minor points were put off:

- `crates/menu-launch/src/setup.rs`, lines 7 and 119: "whatever else came of the removal" does not cover a panic
  during the removal, which leaves the empty lock file. The next launch opens it.
- `crates/menu-proof/src/judge.rs`, line 1191: a launcher that lost its station word and also failed a call after the
  start, without `ran=1`, is not counted as unsaid. This launcher sets the word before the process exists.
- `crates/menu-proof/src/judge.rs`, line 1179: a part of the comment is not true inside the row `left_out.station`.
- `crates/menu-proof/src/judge.rs`, `shell_started_nothing`: two shapes of a line that the probe cannot print would
  still pass.

## Rulings made while building and reviewing (MR2-E1 to MR2-E89), not yet ruled on by the owner

Each is the builder's, as built, with its reason and what it costs if wrong. The owner has not ruled on any of them in
words; where the owner said something near to one, the ruling says so. For MR2-E63 to MR2-E89 the owner's words are
the decision "Change the launcher inside PR 81" and a yes to each push, download and run.

**The launcher, the table and the digest**

- **MR2-E1 (line ends).** `.gitattributes` keeps the launcher digest's inputs at LF on every checkout. Why: a Windows
  checkout would otherwise give another digest. Cost: one more file touched than the plan lists.
- **MR2-E2 (three lines of `lib.rs`).** Task 2 adds its three `mod` lines there. Why: the plan's
  file list forgot it. Cost: none.
- **MR2-E3 (the environment's request).** It holds the session, the programs' folder, Java's home and Windows' folder.
  Why: these are the four values that the plan's own test names. Cost: none.
- **MR2-E4 (`left_out` from the start).** The outcome has that field from Task 2 on. Why: that task's test needs it.
  Cost: none.
- **MR2-E5 (where the Windows tests are).** Tests that need the private module are unit tests inside the crate;
  `tests/walk.rs` is not made. Why: the module is private and stays so. Cost: test code under `src/` moves the digest,
  as MR2-R17 says already.
- **MR2-E6 (tests in a test build).** All tests but `a_test_build_under_the_real_name_refuses` are left out of a test
  build. Why: such a build refuses to run under cargo's name for it. Cost: none.
- **MR2-E7 (the Java host's class path).** It is `LIBBLURAY_CP` and `menu-jprobe.jar`. Why: the launcher sets that
  variable. Cost: the host does not run outside the launcher unless the variable is set by hand, which the controls do.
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
  contain". Cost: a first run could fail loudly instead of saying no. **Replaced by MR2-E50.**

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
  succeed says so 30 s later, and a holder that stays still blocks every launch. It did. **Replaced by MR2-E72.**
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
- **MR2-E40 (a dropped connection is taken up again)** instead of the run being given up. Why: a disc's run is long; the
  ruling reckoned with up to 50 minutes, and d06 took 65. Cost: such a run is not looked at for idleness again.
- **MR2-E41 (the 333 sessions' logs were fetched under the run's yes),** though the question did not name the fetch.
  Why: the sessions are checked from the copies, and the logs must be fetched before anything is deleted. Cost: an
  archive of 35 MB was written on the machine without being named.
- **MR2-E42 (the check of standard output)** is "the three preparations' lines, then nothing but empty lines". Why:
  seven discs' programs print empty lines. Cost: none; printed words would still show.
- **MR2-E43 (the early-ended session counts as `equal`),** as the command counts it, is told as it is, and was not
  played again without a word from the owner. Why: the plan's pass is the command's last line, and the effect was
  complete. Cost: if the launcher did end it, the proof's line hides that; the three earlier cases with the trial's
  launcher speak against it.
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

**The review before the merge**

- **MR2-E49 (`read.unc` and `net.smb_pipe` pass on 65 only).** The plan said `refused|65`. Why: error 5 can be the file
  server's own answer to a user who is not raised, and every run showed 65. Cost: a machine where the containment
  answers 5 fails the row, loudly.
- **MR2-E50 (the try's `contained=no` fails the build job).** It replaces MR2-E19 and departs from the plan, which
  records the answer and does not fail. Why: the hosted runner's answer is known to be yes, and a no would let a broken
  launcher skip both tables with a green run. Cost: a runner image that truly refuses turns the workflow red until the
  owner relaxes it.
- **MR2-E51 (the fixes change no input of either digest).** B-I1, B-M3 to B-M6, B-M10, B-M11, E-M2 and E-M4 are written
  down as known limits and carried to step 3. Why: the proof is of this digest and is torn down, and none of these is a
  way out. Cost: step 2 merges a launcher in which one hostile session stops every later launch, and leaves the profile
  at the removal, until its folder is deleted. The owner can have it mended now, at the price of a moved digest and a
  repeated proof.
- **MR2-E52 (the fixes were made by a fresh worker),** not by the one who had built the tasks. Why: the work is defined
  by the review's reports. Cost: the code was read anew.
- **MR2-E53 (skips are bound by a list of row ids),** `--may-skip`, not by comparing counts. Why: a count can stay equal
  while another row skips. Cost: one more option to maintain.
- **MR2-E54 (left as they are):** C-M5, C-M6, C-M7, D-M6, D-M7, D-M8, E-M1, E-M7, and every earlier minor that a
  reviewer marked "may stay". Why: none turns a failing row into a pass or opens the containment. Cost: small defects
  stay. E-M1 is that actions are pinned by tag, not by hash, as in the whole repository. D-M7 was met after all, by
  the new options of `judge`.
- **MR2-E55 (without `--may-skip` or `--require-all` any skip fails the table).** Why: a forgotten option then shows.
  Cost: a table run by hand on a lesser machine exits 1 until its rows are listed.
- **MR2-E56 (`--may-skip` with `--require-all`, an id twice or an empty id is a usage refusal).** Why: they contradict
  each other or are typing mistakes. Cost: a caller that builds its list carelessly gets exit code 2.
- **MR2-E57 (a listed row that did not skip is no failure).** Why: a runner that gains a drive should not turn red.
  Cost: a list can go stale unseen.
- **MR2-E58 (an empty address list is `error 0 q=lookup`),** which the judge reads as `panic`. Why: 0 is the lookup's
  real code, and nothing was tried. Cost: such a run fails the row instead of passing it.
- **MR2-E59 (a failed close after `udp`, `udpask` or `listen` did its work is `ok ... q=close`).** Why: the work was
  done, and a close must not hide it. Cost: none seen.
- **MR2-E60 (`clip`'s failed close is `error <code> q=close`),** which fails the row. Why: the clipboard had been
  opened. Cost: a rare fault of Windows there fails a table.
- **MR2-E61 (the try's line is an artifact of its own, `menu-launch-try`).** Why: the programs' artifact is made before
  the try and must hold exactly ten files and `SHA256SUMS`. Cost: one more small artifact; after a refused set-up it
  holds the set-up's line.
- **MR2-E62 (the job's output `contained` stays),** although no job reads it now. Why: the answer is kept in the output,
  as the fixes' brief asks. Cost: one output that nothing uses.

**The shell row and the rerun**

- **MR2-E63 (the second reading's leftover points)** are not mended in a second round; six went into these notes,
  three stand under "What was not proven". Why: one round of fixes was agreed. Cost: three weak spots of the Java
  table and one of `udpask` stay until the next change.
- **MR2-E64 (the shell row is built anew after a failed CI row),** with a file that the started program itself writes.
  Why: `cmd.exe /c exit 0` leaves no trace, so the old row could not tell. Cost: a 123rd row to keep.
- **MR2-E65 (the shell's yes alone is no failure):** a process handle or a file is. Why: the yes promises no process.
  Cost: a yes that did something other than start the program would pass; the row's `got=` shows the yes.
- **MR2-E66 (a repeated table run uses the proven launcher file)** with the new probe and table. Why: one step's proof
  should not mix two launcher files. Cost: none seen. **Overtaken by MR2-E72:** the launcher changed, and its proof
  used one run's own files.
- **MR2-E67 (the row also makes the original call),** for the system's own program. Why: the yes that was seen was for
  that program. Cost: one more round of work.
- **MR2-E68 (the stopped run is torn down as soon as the engine is idle).** Why: nothing of the proof waits on the
  machine for an answer. Cost: a second staging. **Amended by MR2-E69.**
- **MR2-E69 (with the owner's answer in hand only the work folders are cleared):** the staged programs stay. Why:
  staging the same bytes again adds nothing. Cost: none seen.
- **MR2-E70 (one link that the stopped table had left is removed as a link only),** after a check that it points
  inside the folder deleted next. Why: the deletion rightly refuses a folder that holds a link. Cost: none outside the
  proof's own folder.
- **MR2-E71 (one try comes before the tables, and the search for the holder counts as reading).** Why: a table with
  the name taken costs 45 minutes. Cost: the owner might have wanted to be asked before a look at other programs'
  handles; it changed nothing.
- **MR2-E80 (the earlier launcher's rerun is dropped).** Why: the owner's decision replaced that launcher, and the
  machine was not idle once in six hours. Cost: no result of the 123-row table with the earlier launcher on the
  Windows machine; that the name was free rests on the read of the stations.

**The station and the user's lock**

- **MR2-E72 (the sign-in's station is made or joined, the desktop is always the launch's own).** It replaces the wait
  of MR2-E25; the entries, the masks and the line's last word are described in "The window station". Why: Microsoft's
  pages and Chromium's source show that the name is shared per sign-in by design, and a station that can outlive the
  launch must not be changeable by the contained program. The owner decided the change, not its form. Cost: a sentence
  of the design had to change; two entries stay on another program's station; a program that needs another station
  right fails.
- **MR2-E73 (the proof's `--station`, the counts and the row `winsta.own_rights`).** The workflow runs each table on a
  made and on a held station. Why: without a holder a hosted runner sees the made station only. Cost: the job takes
  about twice as long. Amended by MR2-E75.
- **MR2-E74 (a second lock, the user's).** Why: "one launch at a time" belongs to a lock, not to a side effect of the
  station. Cost: one more place that the launcher touches; a machine where that folder cannot be opened starts
  nothing. Its deletion at each release is **replaced by MR2-E77.**
- **MR2-E75 (a CI run with nothing held allows up to three joined launches).** Why: a hosted runner once had the name
  held for a moment. Cost: up to three pass with a notice only; the number is a judgment. **Amended on 2026-12-28** on
  the owner's word ("After the merge: the rule for joined launches").
- **MR2-E76 (the user's lock folder is opened as Windows names it),** a link followed and the spelling not compared.
  Why: the folder is the user's own, and the rule would stop every launch for a user whose profile is reached through
  a link. Cost: a redirected folder is trusted as the place of the lock.
- **MR2-E77 (the user's lock file stays between launches):** only the removal deletes it. Why: a name deleted and made
  again at every launch can be met while its deletion is pending, a false `busy`. Cost: an empty file stays in the
  user's folder.
- **MR2-E78 (the row `lock.user_busy`).** Why: the user's lock is the only thing between two contained programs of one
  user, and no row showed it with two launchers. Cost: a second work folder that the table must make and remove.
- **MR2-E79 (the four minor points of the proof's second reading are mended now).** Why: each is a small hole in the
  proof's own judging. Cost: one more round.
- **MR2-E82 (the extra right 0x0004 on a joined station is written down, not cut).** Why: on a joined station the
  launcher adds and never removes, so what another program's list gives is not its to cut. Cost: a right that a real
  holder's list gives and the job does not bar would pass unseen on a hosted runner. The Windows machine's run showed
  the same mask on the browser's station, and its rows passed.
- **MR2-E85 (`userenv.dll` is a finding for step 3's installer, not mended here).** Why: the earlier launcher imports
  it too, and to plant a file one must write into the launcher's own folder, where the launcher itself could be
  replaced. Cost: an install that leaves that folder writable by the user lets such a file run outside the
  containment.

**The changed launcher's proof**

- **MR2-E81 (no waiter watches the machine):** it is looked at once at each word of the owner, and the old staging
  goes then. Why: a look every two minutes for days buys nothing. Cost: the staged files stay there longer.
- **MR2-E83 (the launcher's own removal was not run for the second work folder of the rerun).** Why: no launch had
  used that folder, and the profile, one per user, had gone with the first removal. Cost: none seen; the machine read
  clean.
- **MR2-E84 (the scope of the repeated proof):** both tables on a made and on the browser's station in both pairs, the
  containment table on the table's held station, one disc's replay on the joined path, two reads, and not the other
  twelve discs. Why: the change touches the station and a lock, not what runs inside. Cost: a disc that needs another
  station right fails first on a user's machine.
- **MR2-E86 (the replay's seven launches count as joined)** by the reads and the tries before and after. Why: the
  replay command keeps no record of the launcher's line. Cost: none known; a direct record needs the runner to keep
  the last word.
- **MR2-E87 (two more tries than the scope names).** Why: they close the replay's bracket and show the way back. Cost:
  none.
- **MR2-E88 (the browser was started without a window and stopped by its process id).** Why: the owner's yes named
  starting and stopping it, and that is the state found on 2026-12-24. Cost: a stopped browser may offer to restore
  its pages at its next start.
- **MR2-E89 (two sentences of the design's part 13 are amended with these notes).** Why: a merged design that states
  the old rule would contradict the merged code. Cost: two sentences to take back or to reword.

## After the merge: `windows-sys` 0.101.0 (2026-12-27)

Dependabot's pull request #52 moves `windows-sys` from 0.61.2 to 0.101.0 and `windows-link` from 0.2.1 to 0.101.0, both
published on 2026-11-30, neither yanked, both MIT OR Apache-2.0 as before. The owner's answer of 2026-12-27 was
"Separate PR", told beforehand that the proof of 2026-12-25 does not cover the launcher built from it.

- **What changed for this repository.** The declarations of the 738 `windows-sys` names that the three crates' sources
  mention were compared between the two versions. One differs in a way that matters: `FILE_DISPOSITION_INFO`'s
  `DeleteFile` is a `u8` and no longer a `bool`. The launcher now writes `1` where it wrote `true`, the same byte. No
  constant's value and no function's signature differs.
- **What else moved in the launcher's sources.** Three comments say which declarations `windows-sys` lacks. 0.101.0
  lacks them too, so the comments now name it.
- **The launcher's inputs' digest is now**
  `ce18a56e8381a299b4abbf16cf4d63b1fd8bc37bd89603ad74d164b157ec9123`. A build with this digest has not been run on the
  Windows machine. CI builds it and runs both tables on a hosted runner. **Before a release ships the launcher, the
  tables are to be run on the Windows machine again**, as for any change of the digest.
- *Note of 2026-12-28 (step 4):* the digest is now `1ed27920dcd7efb88c706d10d50a6ded85a1957a24c36cb7a82e03edf8bb337d`.
  No line of the launcher's code changed; the list of the digest's inputs did ("The two digests", above), and then the
  build script, which is one of them. A build with this digest has not run on the Windows machine either. That proof is
  the start of step 5.

## After the merge: the rule for joined launches (2026-12-28)

The tables' job failed once with no failed row ([run 52406914844][j1], attempt 1): with nothing held, 75 launches of the
containment table made their station and 26 joined one, where the last step allowed three (MR2-E75). The job's kept
files and those of the three runs with one joined launch were read.

- **The 26 were launches 54 to 79 of 101, in one unbroken block.** The 22 after them made their own again, and the held
  run right after found the name free (`hold=new`). So the holder ended by itself. Every launch said `left=0`.
- **In the three other runs it was launch 41, 49 and 50,** a different one each time. 22 more runs since 2026-12-25 had
  none.
- **How long the name was held** is worked out from the rows' known waits, since `raw.txt` holds no times: about 10 to
  30 s for the block, and the single ones fit that too. They fell in rows that wait; the block fell where launches
  follow each other within a fraction of a second. So the number of joined launches says mostly where in the table the
  name was held.
- **The likely holder** is a process that Windows started in the runner's sign-in. By Microsoft's page "Process
  Connection to a Window Station", a process in a noninteractive sign-in that inherits no station is put on the one
  named after the sign-in, which is made when it is not there. **Which program it was is not known.** The block began
  right after `broker.shell`, which asks the shell to start programs, so a helper started for that row is not excluded
  there; it does not explain the other three, which came before that row.

**The owner's answer of 2026-12-28 was "Change the rule".** More than three joined launches now fail only when the held
run of the same table, which starts right after, did not find the name free. The step also lists the launches that
joined. At least one made station and none unsaid are asked as before. Cost: a station that the launcher leaves behind
and that ends before the table does gives a notice only. The launcher and its inputs' digest did not change. The step's
script was run on the Mac over the four runs' kept files and over altered copies: it passes the four, and fails when the
name is still taken, when the held run left no table, when no launch made a station and when one is unsaid.

[j1]: https://github.com/krcm0209/lazymkv/actions/runs/52406914844

## The teardown (S9)

On 2026-12-23, on the owner's "Yes, tear down", to a question that named each deletion. This was the earlier
launcher's staging.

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

**The rerun's staging** was taken down on 2026-12-25, before the changed launcher was staged. Its outputs were fetched
first and read back equal (6 of 6). The earlier launcher's own removal said `SBRUN teardown ok`, the four folders were
deleted, and the machine was read clean.

**The changed launcher's proof** was taken down on the same day, after its last try:

1. **The logs first.** 79 outputs were on the machine, and all 79 fetched copies were equal, none missing.
2. **The launcher's own removal,** once for each of the three work folders: `SBRUN teardown ok` three times. The profile
   went with the first. After them the user's lock file was gone.
3. **The four folders,** the same as above, were deleted.
4. **The machine read again:** none of the folders, no profile, no access entry, no task and no program of the proof,
   and no process of the browser, as it was found. The engine was running with its 21 jobs. Nothing of the proof is left
   on the Windows machine.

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
- **A launch no longer waits for a station** (MR2-E72). It makes one or joins one at once, so the browser that was
  seen is no longer a reason for a failed session. A holder whose station the launcher cannot join still is one:
  `CreateWindowStationW_join`, `station_null_dacl` or `station_entries` (see "Known limits").
- **The line's last word, `station=new` or `station=joined`,** is worth keeping by the runner. Today it passes over
  the word, so no session says which way it went (MR2-E86).
- **The entries on a joined station stay** until that station ends, at most two. No command takes them off.
- **A session folder is never reused and never trusted,** and is deleted before the next contained program starts
  (A-I1): what a program left there can be open to a later one.
- **After `revoke=failed` the caller deletes that session folder before the next launch,** and has words for a folder
  that it cannot delete (B-I1, A-M1). Until then every launch fails, and the removal leaves the profile.
- **One launch at a time per user** (A-M3): the user's lock holds back a second launch, set-up or removal from any
  work folder. The caller gets `call=busy error=32` at once and has to try again itself.
- **The user's lock file,** `lazymkv-menu-launch.lock` in the local application data folder, is outside the work
  folder. Deleting the work folder leaves it; the launcher's removal takes it. An installer and `lazymkvctl` must know
  it.
- **The launcher's folder must not be writable by the user,** or the launcher must load every system library by its
  full path (MR2-E85). Step 3 weighs the two; the second changes the launcher and its digest.
- **The runner keeps four fields of the line** (B-M1): `rc`, `cause`, `left` and `seconds`. It drops `call`, `error`,
  `reason`, `revoke`, `left_out`, `station` and the rest, so every failure of the launcher's is only `setup 70`. Step
  3 keeps these, and takes a line with `left_out=` as not run.
- **The runner's grace of 60 s** (B-M2) can be shorter than the launcher's time outside its cap. Past it the runner ends
  the launcher: safe, but the result is lost as `killed`. Step 3 sizes the grace or removes old sessions.
- **The removal needs the work folder** (B-M7): when it is gone, `lazymkvctl` makes it and then calls the removal.
- **An over-long path or a `;`** in the programs' folder or Java's home (B-M3, B-M4) is better refused by the caller,
  since the launcher fails late or without a clear cause.
- **The tests' stand-in runtime** knows none of the three new options. It needs them only if step 3 starts it through
  the v2 form.
- **The replay command** keeps neither the launcher's line nor a session's exit code or cause, so peak memory and an
  early end are not seen by lazymkv's own tools.
- **An early end leaves the driver's cache** in the session folder, about 2.6 MiB in the one case seen.

For step 4:

- The launcher's digest moved after the proof, with `windows-sys` 0.101.0 (above), so the proof on the Windows machine
  is to be repeated before `verified` is filled.
- The launcher's digest script exists; the manifest's key for its value and the gate's check are step 4's. `verified`
  is still empty in the manifest. The gate must go by the inputs' digest, not by the file's hash, or the build must
  first be made to give the same file each time.
- The shipped launcher must be built in a cargo call of its own (MR2-E17), with none of the variables set that
  `menu-launch.yml` refuses.
- `menu-launch.yml` calls `menu-runtime.yml`. A workflow that calls both in one run would meet the artifact name
  `menu-runtime-windows-x64` twice.
- In a test build only `--test program` may be run; the unit tests check whole lines of the real build.
- The four tries on a Windows machine at the end of "Known limits" come before a release.

*Note of 2026-12-28:* step 4 took this list. The gate goes by the inputs' digest, the launcher is built in a call of its
own by one script, `release.yml` does not call `menu-launch.yml`, and the tries are rows. The proof on the Windows
machine and the two `verified` records went on to step 5 (`runtime-step-4-release.md`, "What step 5 takes from this
one"), which passed the proof and filled both records the same day (`runtime-step-5-acceptance.md`, "The owed proof").

**Open with the owner:**

- The rulings MR2-E1 to MR2-E89. Those that change the product or its digest against the plan: MR2-E11 (no entry limit
  on the access-list walks), MR2-E16 (two more inputs in the digest), MR2-E72 (a station made or joined, in place of
  MR2-E25's wait) and MR2-E74 with MR2-E76 and MR2-E77 (the user's lock). Those that change the tests or the proof
  against it: MR2-E5, MR2-E38, MR2-E49, MR2-E50, MR2-E73, MR2-E75 and MR2-E84. MR2-E89 is the wording of two sentences
  of the design.
- Whether the launcher's known limits are mended now, at the price of a moved digest and a repeated proof, or with the
  next change of its source (MR2-E51).
- Actions pinned by hash instead of by tag, in all workflows of the repository (E-M1).
- Whether the other twelve discs are replayed with the changed launcher before a release. RR-5 does not ask for it.
- The driver's early end, 1 of 355 sessions here and 3 of 5,375 logs before, whose cause was not found.
- Windows device names as picture names (MR2-E15).
- The timing test of the platform crate that failed once on the development machine
  (`bounded::tests::a_call_that_answers_in_time_is_passed_through`), which this branch did not touch.
