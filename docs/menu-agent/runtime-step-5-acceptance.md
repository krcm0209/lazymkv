# The menu runtime in a release, step 5: acceptance from the package

These are the notes of step 5 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-28-menu-runtime-step-5.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). The notes of the step before are
`runtime-step-4-release.md`, beside this file; its list of words holds here too. "The Windows machine" is the one the
earlier proofs ran on. A disc is named by its number in the owner's private list, `d01` to `d13`.

The proofs, the install and the clean-up are done. What is left of the plan is the merge and one look at `main` after
it.

## The owner's answers

On 2026-12-28 the owner approved the plan with the recommended answer to each of its six questions:

1. The launcher stays as it is.
2. The engine is started from Program Files by a one-off task that the session makes and starts.
3. The paid run takes `d08`, the disc of the stand-in run and of the earlier paid run.
4. When a disc's program can leave a folder that lazymkv cannot delete, this step goes on, and lazymkv learns the other
   ways of deleting in a pull request of its own before release 0.1.
5. At the end the proven package becomes the installed build, by the maintainer's script, and agent mode is off.
6. One session carries it out, with a fresh reviewer for the scripts and one for the whole branch.

## The package

Everything that this step runs on the Windows machine comes from `main` at commit `1e36db3b`, the merge of step 4, and
was built by CI on 2026-12-28. Nothing was published.

| Run | What it said |
|---|---|
| [Release 52353600562][p1], a dry run | green: the menu runtime built twice, both smoke runs, the package |
| [Menu launcher 52352048314][p2] | self-test 72 passed; containment 107 passed, 0 failed, 11 reported, 14 skipped of 132; Java 17, 0, 3, 1 of 21; containment the same with a held window station |
| [CI 52352048162][p3] | green on Windows (6504 tests passed, none failed), Ubuntu and macOS |

[p1]: https://github.com/krcm0209/lazymkv/actions/runs/52353600562
[p2]: https://github.com/krcm0209/lazymkv/actions/runs/52352048314
[p3]: https://github.com/krcm0209/lazymkv/actions/runs/52352048162

Four artifacts were downloaded to the development machine. Each zip has the SHA-256 that GitHub lists for it, and every
list of hashes inside them checks; `menu-tools-windows` has no such list.

| Artifact | Run | SHA-256 of its zip | Taken from it |
|---|---|---|---|
| `lazymkv-release-dry-run`, 92,987,408 bytes | Release | `6ca41399794d76fe46b7f72d24ff641fc37a9b2d051a055b8b745aa04d5ad503` | the package |
| `menu-launch-windows-x64`, 2,193,638 bytes | Menu launcher | `ac7f7a64d1372d1096fb0606732a92858fb1055640b17d6779d4f86f1b07be0b` | the table, the probe, the six test builds |
| `menu-runtime-windows-x64`, 1,299,901 bytes | Release | `209c45b11bce480c2b32e787cc7843437ab93f32ce58b176d075b71903dbf7ab` | the two test programs of the Java rows |
| `menu-tools-windows`, 27,545,703 bytes | CI | `85fc92c6c4fec7f91c90d2a62732c325760f6ea1b101b8b3bf4e9c7da397cf62` | `lazymkv-dev.exe`, `fake-agent.exe` |

**The package** is `lazymkv-0.0.0-windows-x64.zip`, 53,935,101 bytes, SHA-256
`c109cd62e7fd718f9f852b1d96108247fa293a756aa62408c34379f759e1d1a2`. It was read without running anything of it:

- It holds 31 files under the one folder `lazymkv-0.0.0`: 6 in `bin`, 3 in `resources`, 4 in `menu-runtime`, 18 in
  `licenses`.
- `runtime.json` names the three hashes of `menu_runtime.built.files` in `packaging/tools.json`, and the three files
  have them. They are byte for byte the files of the runtime's own artifact.
- `ffmpeg.exe` and `ffprobe.exe` have the manifest's hashes. `mkvmerge.exe` is the one that step 4 compared with
  MKVToolNix's own archive.
- The two inputs' digests are the ones that `inputs-digest.sh` prints on this commit: `1ed27920…` for the launcher and
  `62f2a6b8…` for the menu runtime.

**The launcher that this step puts to the proof** is this package's, SHA-256
`8b4717158a605b271355f29a429ae150680ea03e00a1d5a659c541e27c311390`. A launcher's bytes differ in every build, so another
package's launcher has another hash; its inputs' digest is what ties the two together.

## The owed proof

The launcher and the menu runtime of this package passed on the Windows machine on 2026-12-28. `packaging/tools.json`
holds both records since, and `gate.sh status` says `verified` for FFmpeg, the menu runtime and the launcher.

The package was extracted below `C:\Program Files` by a raised PowerShell. Its 31 files have the hashes they have in the
zip, all of the tree belongs to Administrators, no one else can write in it, and a contained program can read it. So
the README's extraction step stands as it is. The proof's own programs lay in a second folder there. Every run was a
one-off task of the signed-in user without raised rights (`elevated=0`), on Temurin 8, version 1.8.0_514.

| Table | Rows | Passed | Failed | No control | Reported | Skipped | Seconds |
|---|---|---|---|---|---|---|---|
| Containment | 132 | 119 | 0 | 0 | 13 | 0 | 290 |
| Java | 21 | 18 | 0 | 0 | 3 | 0 | 75 |
| Containment, held window station | 132 | 119 | 0 | 0 | 13 | 0 | 296 |
| Java, held window station | 21 | 18 | 0 | 0 | 3 | 0 | 76 |

- No row was skipped, so the 15 rows that a hosted runner cannot show (14 and 1) were all shown here.
- In all four tables every launch joined the sign-in's window station. The Java table's highest memory was 303 MiB.
- **The replay of `d08`:** `REPLAY ok entries=7 equal=7`. Each of the seven sessions ended with `cause=exit rc=0`, in 33
  to 49 seconds and with 332 to 343 MiB at most; 262 seconds together.
- All 81 files of the results were fetched and are equal on both ends. The tables' texts hold no private value.

**A first containment run did not pass,** and it was set aside because of what it had been given. Of its 132 rows two
did not hold, and both answered for the set-up and not for the launcher:

| Row | It said | What it had been given | What it needs |
|---|---|---|---|
| `read.java_release` | `FAIL`, file not found | the folder `jre` of Temurin's kit | the kit's own folder, which holds the file `release`; CI gives that one |
| `net.gateway_udp` | `NOCONTROL` | a file server's name and port | the numeric address of a name server that answers |

Both were corrected, the owner was asked, and the tables were run again from the first. The containment tables got the
kit's folder, as in CI. The Java tables and the replay got the folder `jre`, which is the one lazymkv itself takes.

### The answers of the seven new rows

Both containment tables gave the same answers, and the run that was set aside gave them too.

| Row | The hosted runner | The Windows machine |
|---|---|---|
| `leave.packages` | it can be read | the same |
| `leave.object` | refused | the same |
| `leave.nolist` | refused | the same |
| `load.own_image` | refused, and it loads outside the container | the same |
| `own.deny_folder` | did not count | counts: `x=list/plain=5/revoke=failed` |
| `own.ownerless_folder` | did not count | counts: `x=named/plain=5/list=5/revoke=failed` |
| `own.folders_after` | works | the same |

**The two folder rows show a real gap in lazymkv, which fails closed.** A disc's program can leave a session folder that
an ordinary removal does not take away (`plain=5`, access denied). The proof could remove both without raised rights:
one after setting the folder's list back, the other by the file's name. lazymkv's runner knows the ordinary way only.
Until such a folder is gone it plays no menu for that user, and its jobs go on without a menu map. By the owner's answer
4 this step goes on, and the runner learns the two other ways in a pull request of its own before release 0.1.

*Since 2026-12-29 (krcm0209/lazymkv#144)* the runner removes the first kind by itself, whatever is in the folder. The
second way does not carry over whole: the proof knew the file's name because it had made the file, and the runner cannot
list such a folder. So it removes one of the second kind only when it is empty. One that holds anything stays noted, no
menu is played until it is gone, and the command below takes it away. The owner chose that on the same day. It was
tested on a hosted runner, with a limited copy of the account's rights, and not on the Windows machine.

**What a person can do until then** was tried as well. The same two folders were made once more, and the launcher could
not remove them. In a command prompt with raised rights the plain `rmdir /s /q` that `agent-harness.md` names took each
of them away at the first try. No other command was needed, so none was tried.

### What was removed

After the fetch the folders of that last try were removed, and `lazymkvctl menu-remove` took away the container's
profile, the menu work folder and the lock file. The installed engine ran on throughout and was not touched.

## The engine from the package

**One disc went through the whole of lazymkv from Program Files, and it passed: 19 checks of 19** (2026-12-28 and 29,
UTC). It was `d08` once more, in the drive, with the stand-in agent, so nothing was paid.

**The change of engines.** The settings, the remembered shows, the sessions and the 22 jobs' records were copied first,
34 files, each equal by hash, into a folder that the user can read and not write ("the closed folder" below). The
installed engine was stopped with `lazymkvctl stop` and its task disabled. A one-off task without a trigger started
`lazymkv-engine.exe --no-window` from the extracted package. No engine ran for 5.4 seconds; the 22 records and all 31
settings were unchanged.

**The self-test,** 16 rows each time:

| When | What it said |
|---|---|
| Agent mode off | all pass; the four rows of the menu begin with `agent mode is off; ` |
| Just switched on | `menu_access` alone fails, with `missing` |
| After a restart of the engine | all pass; the container's one entry stands on the package's `menu-runtime` |

The rows name the launcher and the runtime of the package under Program Files, and Temurin 8, though no setting names
any of them: `tool_paths.menu_runtime` and `tool_paths.java` were empty throughout.

**The disc.** The job took 1 hour 38 minutes: 52 minutes for the rip, 45 for measuring the sound tracks, the menu map
and the decision. Agent mode went off again seven seconds after the job was there, as soon as the job had settings of
its own. The job went on with the agent, and no other job began.

- **The menu run:** `menu map: made in 1733 s`. The run's own last record says `ok` at `finish`, and the
  file that lazymkv keeps about the run in the job's folder says that it ended with a map.
- **The sessions:** 46, each with its script, its log and the launcher's line. All ended with `cause=exit` and joined
  the sign-in's window station, with 345 MiB at most. The explorer had 30, Play's check 1, the checker 3 and the
  replays 12.
- **The map:** equal to step 3's map of this disc in every place outside `made` and the job's name. `made` names
  libbluray 1.5.0, Java 1.8.0_514 and this driver's hash.
- **The decision:** the title has the map's roles, matched by the disc's ID. It equals the one of step 3's job but for
  paths, names and the commands' places. The job is held for `path_collision` alone, as expected: the film lies in the
  test library already.
- **What the run made:** the container's profile, the menu work folder and the lock file were not there before it. They
  are there after it, and the work folder is the user's own.
- **What it left:** no program, disc tree, session folder, `kept`, `uncleaned.txt` or stop file.
- **The other jobs:** 21 records unchanged. One was still waiting for its tuning copy, the copy of a job's evidence that
  lazymkv puts on the share. It was made meanwhile, and only the record's entries about it changed.

All 638 files of the job, the run, the work folder and the engine's log were fetched and are equal on both ends.

## The paid run

**A real agent program made the map of the same disc from the package, and it got every choice right: 6 of 6.** It ran
on 2026-12-29 (UTC), and the owner's yes was for one run. The set-up was the one of the earlier paid run
(`step-5-engine-step.md`, "A real agent program"): the same three role commands, the same version of the program, and
its permission files at a new place. Nothing else was set. The self-test's 16 rows passed first, and agent mode went off
again seven seconds after the disc's job was there.

**Against the key map,** the answer key for this disc, which was made before agent mode was built and holds 3 audio and
3 subtitle choices:

| | Count |
|---|---|
| Right: same kind, same effect and the same label | 6 |
| Same kind and effect, another label | 0 |
| Missing: a key choice the made map does not hold | 0 |
| Wrong: a made choice with an effect the key does not hold | 0 |

Play's effect is right too. Play and the 3 audio choices are at `replayed`, the 3 subtitle choices at `read`, as in the
earlier paid run.

**Seconds and cost,** by the agent program's own figures:

| Role | Seconds | Turns | Sessions | Cost |
|---|---|---|---|---|
| Explorer | 902 | 53 | 18 | 0.88 USD |
| Checker | 135 | 10 | 3 | 0.23 USD |

1.11 USD in all; the earlier run of this disc came to 1.14 USD. The program was signed in with a subscription plan, so
this is its count of the work, drawn from the plan's allowance, and not a charge.

**The checks:** 15 of 15 hold.

- **The job** took 1 hour 33 minutes: 52 minutes for the rip, 17 for measuring the sound tracks, 24 for the menu map
  (`menu map: made in 1431 s`).
- **The sessions:** 34, the explorer's 18, Play's check 1, the checker's 3 and the replays 12. All ended with
  `cause=exit` and joined the sign-in's window station, with 344 MiB at most. No reader was started, since no reading
  was disputed.
- **The decision** is the one of the job before it but for paths, names, the agent's commands and the ids of the map's
  choices. The menu says that one audio track is a commentary, so it is dropped with the reason `menu` and nobody
  is asked. The job is held for `path_collision` alone.
- **What it left:** nothing beyond what the job before it had left.
- **The other jobs:** 22 records unchanged. One got its tuning copy meanwhile, and only its entries about it changed.
- All 523 files were fetched and are equal on both ends.

**The audit of each role's record,** with the earlier run's rules:

- Each role had its own tools (the shell, read and write), its own model, and no server, no skill and no key. Every
  command that ran was a plain `lazymkv-menu` call, and every read and write stayed inside the role's work folder.
- One call of the explorer's was refused by the program's own permission file and did not run: a `lazymkv-menu` command
  piped into another program.
- One flag was raised for both roles, the same as in the earlier run: the start line lists seven plug-ins where the
  audit's rule knows one. All seven are marked as the program's own built-in ones, and nothing of the user's was loaded.

**What this run does not show:** another disc than the one of the earlier paid runs, a role that fails, or a reader at
work.

## What stays on the Windows machine

**The installed build.** The owner was asked for the install by name and took the newest `main`, `aaaea19d`, and not
the package that the proofs ran on. [Release 52540407755][p4], a dry run on that commit, built it: 55,483,322 bytes,
SHA-256 `cc65550c490de780c17e5e2980ecab0d3e72383365c27f3f39ced6cfa6374c03`.

[p4]: https://github.com/krcm0209/lazymkv/actions/runs/52540407755

- **The two packages** hold the same 31 names, and 25 of the files are equal byte for byte, all of `menu-runtime` among
  them. The six programs in `bin` differ. The digests of the inputs are `1ed27920…` and `62f2a6b8…` on both commits, and
  the two launchers differ in 28 bytes: the build's stamp and the number that names its debug file.
- **The install** was the maintainer's: that commit's own `scripts/engine-task.ps1`, on 2026-12-29. It was the script's
  first install of a package that brings the menu runtime with it. The settings and records were copied first, 67 files,
  each equal by hash. No engine ran for 13.7 seconds.
- **After it** the installed tree's 31 files have the hashes they have in the zip, the run folder holds this build
  alone, and the 24 jobs' records and the settings file are unchanged. Six settings read differently under the new
  build, as its own changes say: four are new and two are gone. The engine's task is on again and starts it at
  the sign-in.
- **The self-test's** 16 rows pass; the four rows of the menu say that agent mode is off.
- **What this `main` brings besides:** no new disc starts before the owner has answered the 18 questions on what to
  keep. That belongs to another piece of work. A few hours later no question was open any more.

**The clean-up.** Four things that the proofs had left were put to the owner by name, with what is lost for good, and
the owner allowed all four. They went on 2026-12-29, after the install, in this order:

1. **The disc's two held jobs,** discarded with `lazymkvctl discard`. The engine deleted both folders on the staging
   share, each with a rip of 55.6 GB.
2. **What agent mode had set up.** `lazymkvctl menu-remove`, without raised rights, took away the container's profile,
   the lock file and the work folder. It names what it leaves, the runs' folders among them; the two of this step
   were then deleted, 45 MB. lazymkv's own `run.lock` stays beside them.
3. **The package in Program Files,** the second folder there with what the tables needed, and the one-off task that had
   started the package's engine.
4. **The proof's own folders,** one on the system drive and one of the user's. The tables' work folders, the file with
   the values they were run with and the saved copy of the settings and records had lain in them until then.

Each file that went by 2, 3 and 4 had its copy on the development machine first, equal by hash, 1,195 in all; only the
three that the clean-up itself had written had none. Read back after it: the engine runs from the installed tree, whose
31 files are still the package's; agent mode is off; the engine reports no problem; the other 23 jobs' records are
unchanged; and no folder, one-off task or container profile of this step is left.

## Rulings made while building (MR5-E1 to MR5-E10), accepted by the owner on 2026-12-29

- **MR5-E1 (a run with a wrong input is set aside, and all four tables start again).** The first containment run had
  two inputs that were wrong for its rows; no other table had run yet. Why: a table counts as a whole, and the owner was
  asked before the second run. If wrong: about five minutes of the machine's time were not needed.
- **MR5-E2 (two Java folders).** The containment tables get the kit's own folder, as in CI. The Java tables and the
  replay get the folder `jre`, which lazymkv takes. Why: one row reads a file that only the kit's own folder has. If
  wrong: no containment row speaks for the access list of the folder `jre`; the Java table runs from it.
- **MR5-E3 (a "no" is not tried again).** The proof's scripts repeat a table or a replay that a rip cut off, never one
  that ended with a failed row. Why: a repeat must not hide a failure. If wrong: a person starts it again by hand.
- **MR5-E4 (agent mode goes off while the disc's job goes on).** Why: the job takes a copy of the settings when it
  starts, so no later disc meets the mode. If wrong: a note in the engine's log. Both jobs went on with their agent.
- **MR5-E5 (every session must end with `cause=exit`, in the paid run too).** A real agent program may use up a
  session's time by itself, which would be no fault of the package. Why the check stayed: the owner had approved the
  plan with it, and a check that is changed after the first disc proves less. It held, so nothing hangs on it.
- **MR5-E6 (`docs/privacy.md` is changed too).** The plan's list of documents does not name it. Why: it said that agent
  mode cannot be used with a release's zip alone, which is no longer so. If wrong: two sentences go back.
- **MR5-E7 (an engine that comes up late counts as installed).** The maintainer's install script waits 60 seconds, and
  an engine may take two minutes to answer after its start. Why: starting it is the script's last act. The engine
  answered in time, so nothing hangs on it.
- **MR5-E8 (one read with raised rights has a gap).** The fetch looks for links in the user's folders and then reads
  the files; a program of the user could put a link there in between. Why it stands: what is read goes only to a closed
  folder and to the development machine. If wrong: a copy of a file that the user cannot read lies in a folder that the
  user can read, until the clean-up.
- **MR5-E9 (the packages of the two tests and of the install differ).** The proofs ran on the package of `1e36db3b`, and
  the installed build is `aaaea19d`'s. Why: the owner chose the newer `main`, and the inputs of the launcher and of the
  menu runtime are the same in both. If wrong: the older package is installed; both are kept.
- **MR5-E10 (the one-off task went with the clean-up).** The plan let the task that started the package's engine go
  as soon as the installed engine had passed its self-test. It stayed until its folder went. Why: the owner had been
  told that everything the tests left is asked for. If wrong: a task that nothing starts lay there for a few hours.

## What was not shown

- Another machine. Everything ran on one computer with one user and one version of Windows.
- More discs. One disc went through the package twice, once with the stand-in agent and once with a real one.
- A person's own set-up. A raised PowerShell extracted the zip. Nobody extracted it with the Explorer, and the zip did
  not come through a browser, so it had no mark of the web.
- Another Java than Temurin 8. The release does not allow Java 11 or 17 yet.
- A reader at work, or a role that fails, in a run with a real agent program.
- A folder that a disc's program made impossible to delete, in a run of the engine. The tables show the folder, the
  documents name the command that takes it away, and lazymkv's own answer to it comes before release 0.1. *Since
  2026-12-29 (krcm0209/lazymkv#144)* that answer is there and has tests; no run of the engine has met such a folder.
