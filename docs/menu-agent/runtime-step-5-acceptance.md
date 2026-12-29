# The menu runtime in a release, step 5: acceptance from the package

These are the notes of step 5 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-28-menu-runtime-step-5.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). The notes of the step before are
`runtime-step-4-release.md`, beside this file; its list of words holds here too. "The Windows machine" is the one the
earlier proofs ran on. A disc is named by its number in the owner's private list, `d01` to `d13`.

The work goes on. This file says what was done so far, and each part is added when it is done.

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

- No row was skipped, so the 14 rows that a hosted runner cannot show were all shown here.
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

**What a person can do until then** was tried as well. The same two folders were made once more, and the launcher could
not remove them. In a command prompt with raised rights the plain `rmdir /s /q` that `agent-harness.md` names took each
of them away at the first try. No other command was needed, so none was tried.

### What was removed

After the fetch the proof's work folders were removed, and `lazymkvctl menu-remove` took away the container's profile,
the menu work folder and the lock file. The installed engine ran on throughout and was not touched.

## The engine from the package

**One disc went through the whole of lazymkv from Program Files, and it passed: 19 checks of 19** (2026-12-28 and 29,
UTC). It was `d08` once more, in the drive, with the stand-in agent, so nothing was paid.

**The change of engines.** The settings, the remembered shows, the sessions and the 22 jobs' records were copied into a
closed folder first, 34 files, each equal by hash. The installed engine was stopped with `lazymkvctl stop` and its task
disabled. A one-off task without a trigger started `lazymkv-engine.exe --no-window` from the extracted package. No
engine ran for 5.4 seconds; the 22 records and all 31 settings were unchanged.

**The self-test,** 16 rows each time:

| When | What it said |
|---|---|
| Agent mode off | all pass; the four rows of the menu begin with `agent mode is off; ` |
| Just switched on | `menu_access` alone fails, with `missing` |
| After a restart of the engine | all pass; the container's one entry stands on the package's `menu-runtime` |

The rows name the launcher and the runtime of the package under Program Files, and Temurin 8, though no setting names
any of them: `tool_paths.menu_runtime` and `tool_paths.java` were empty throughout.

**The disc.** The job took 1 hour 38 minutes: 52 minutes for the rip, 45 for the subtitle evidence, the menu map and the
decision. Agent mode went off again seven seconds after the job was there, as soon as the job had settings of its own.
The job went on with the agent, and no other job began.

- **The menu run:** `menu map: made in 1733 s`. The end record says `ok` at `finish`, and the mark says ended with a
  map.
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
- **The other jobs:** 21 records unchanged. In one the entries of a tuning copy that was still owed changed, and nothing
  else.

All 638 files of the job, the run, the work folder and the engine's log were fetched and are equal on both ends.
