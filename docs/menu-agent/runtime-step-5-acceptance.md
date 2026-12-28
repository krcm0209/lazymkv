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
