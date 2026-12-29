# The menu runtime in a release, step 4: the release ships it

These are the notes of step 4 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-27-menu-runtime-step-4.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). The notes of the steps before are
`runtime-step-1-build.md`, `runtime-step-2-launcher.md` ("the launcher's notes") and `runtime-step-3-engine.md`, beside
this file. The notes are written for the owner and for whoever does step 5.

Some words, as they are used here:

- **The menu runtime**: the driver that plays a disc's Java menu (`menu-drive.exe`), two Java archives of libbluray,
  and `runtime.json`, the file that lists the three with their SHA-256 values.
- **The launcher**: `lazymkv-menu-launch.exe`, which starts the driver inside a Windows container.
- **The package**: the release zip with its source archives and its list of hashes, as CI builds them. **A dry run**
  builds and checks a package and publishes nothing.
- **An inputs' digest**: one SHA-256 value over everything that decides what a build makes, such as its sources and its
  pins. When it changes, the program may have changed.
- **The gate**: `packaging/release/gate.sh`, which says whether a part of the release was proven. **Verified** means
  that the part was checked on the Windows machine and that its inputs' digest is still the one of that day.
- **The containment table** and **the Java table**: the launcher's two lists of tries, each a row with a verdict. The
  probe is the program that makes one try.
- **A ruling**: a decision with its reason and its cost if it is wrong. The plan's are MR4-R1 to MR4-R15; those made
  while building are MR4-E1 to MR4-E9.
- "The Windows machine" is the one the earlier proofs ran on; "the development machine" does not run Windows.

**The result.** The package holds the launcher and the menu runtime, with their licence files and their sources. CI
built it from commit `04578bc3`, and it was checked file by file on the development machine: all eight checks hold (see
"The final package"). **No release can be published:** the gate refuses every tag until the launcher and the menu
runtime were proven on the Windows machine, which is step 5's, and until the sources of the libraries inside
`mkvmerge.exe` are listed and attached, which is a piece of work of its own. There is no tag and no release. Nothing of
this step ran on the Windows machine.
(Later work, since 2026-12-28, lists those sources and attaches them:
[the notes of the libraries' sources](../phase2/mkvmerge-library-sources.md).)

## What was built, and from what

| Part | Where | What it is |
|---|---|---|
| The launcher's build | `packaging/menu-launch/build.sh` | One script for both workflows, an input of the digest |
| The launcher's digest | `packaging/menu-launch/inputs-digest.sh` | Without lazymkv's version, with the build script |
| The self-test of both | `packaging/menu-launch/selftest.sh` | 72 cases |
| The gate | `packaging/release/gate.sh`, `gate-selftest.sh`, `fixtures/` | Three parts in place of one, and the lock on the library sources; 104 cases |
| The manifest | `packaging/tools.json` | `menu_launch.verified` and `mkvtoolnix.library_sources`, both null |
| The tree's list | `packaging/release/tree.ps1` | The 31 files of a release, and the text of `runtime.json` |
| The assembly | `packaging/release/assemble.ps1` | Two inputs, two source archives and eight licence files more; refuses a list of library sources |
| The pinned downloads | `packaging/release/archive.ps1` | Tried again on any error |
| The smoke run | `packaging/release/smoke.ps1` | Asks the launcher, and reads two of the self-test's rows |
| The release workflow | `.github/workflows/release.yml` | Prints the runner's image, builds the launcher alone and first, calls `menu-runtime.yml`, judges three parts |
| The launcher's workflow | `.github/workflows/menu-launch.yml` | Prints the runner's image, builds the shipped launcher with the same script |
| The maintainer's script | `scripts/engine-task.ps1` | Knows six programs, and the thirteen files of a tree that the engine uses |
| The models' credit | `crates/ocr-models/src/lib.rs` | The ocrs project's own line |
| The seven rows | `crates/menu-proof/src/` | Three new words of the probe and seven rows of the containment table |
| The tests | `crates/fake-tools/tests/scripts.rs` | The scripts, the list, the runtime file's text, the workflow |

No file of `crates/menu-launch/` and none of `packaging/menu-runtime/` changed, and no crate was added.

**The tree: 31 files under one folder, `lazymkv-<version>\`.**

| Folder | Files | What |
|---|---|---|
| `bin\` | 6 | `lazymkv-engine.exe`, `lazymkvctl.exe`, `lazymkv-ocr.exe`, `lazymkv-menu-run.exe`, `lazymkv-menu.exe`, `lazymkv-menu-launch.exe` |
| `resources\` | 3 | `mkvmerge.exe`, `ffprobe.exe`, `ffmpeg.exe` |
| `menu-runtime\` | 4 | `runtime.json`, `menu-drive.exe`, `java\libbluray-j2se-1.5.0.jar`, `java\libbluray-awt-j2se-1.5.0.jar` |
| `licenses\` | 18 | three for lazymkv's own programs, seven for the tools (`SOURCES.txt` among them), eight for the menu runtime |

A release has **eleven files**: the zip, five source archives (MKVToolNix, FFmpeg, zlib, libbluray, FreeType),
FFmpeg's build settings, the two ocrs models that read picture subtitles, with their credit, and `SHA256SUMS` over these
ten.

**The three digests on this branch,** as the three `inputs-digest.sh` scripts print them:

| Part | Inputs' digest | The gate says |
|---|---|---|
| FFmpeg | `9304a35ef1b122ee23d6edbc17de72706467b005c4588d87f861966372d22aab` | verified |
| The menu runtime | `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131` | unverified |
| The launcher | `1ed27920dcd7efb88c706d10d50a6ded85a1957a24c36cb7a82e03edf8bb337d` | unverified |

The menu runtime's is the one its programs were proven under in step 2; what is missing is the record in the manifest,
which is made with step 5's proof.

The launcher's moved twice in this step, and no line of the launcher's code changed. It was `ce18a56e…` on `main`. It
was `2e019af1…` in the first package, since the list of its inputs had changed (MR4-R4 and MR4-R5). The last review
changed the build script, which is one of these inputs, so it is `1ed27920…` now (MR4-E8). The two tables were not run
on the Windows machine under any of the three.

## The owner's answers to the seven questions

The owner approved the plan on 2026-12-27 with all seven recommended answers.

1. **May lazymkv's version leave the launcher's digest?** Yes. With the version in it, every release would have voided
   the launcher's proof and asked for the Windows machine.
2. **When is the owed proof run?** At the start of step 5's sitting, with the launcher and the driver out of this step's
   package, so that what is proven is what the package holds. This step leaves both `verified` records empty.
3. **How are the four owed tries made?** As seven rows of the containment table, so that every later proof repeats them.
4. **The sources of the libraries inside `mkvmerge.exe`.** They are attached before release 0.1, as a piece of work that
   gets a plan of its own. This step adds only a lock: no release is published until they are listed, and the assembly
   refuses the list until it attaches them (MR4-E6). The libraries' licence texts are owed in `licenses\` too, and are
   not there yet. One finding for the owner's eye: by its author's build recipes, `mkvmerge.exe` holds libdvdcss, the
   library that undoes the copy protection of DVDs. That was read in the recipe and not in the program. It is the one
   point where a lawyer's answer would be worth more than a program's.
5. **The ocrs models under CC-BY-SA-4.0.** The reading is confirmed: they may ship unmodified with credit, and
   lazymkv's code stays MIT. The credit lazymkv prints is now the ocrs project's own line.
6. **When does building start?** Before step 3 was merged, for all that did not need it.
7. **How is it built?** Task by task, each with a review of its own.

Answers 4 and 5 rest on a reading of licences by a program, from pages read on 2026-12-27. That is not legal advice. The
facts and their sources are in the plan, "The two licence questions".

## The plan's rulings (MR4-R1 to MR4-R15)

As built. None of them is the owner's beyond the seven answers above.

**The gate**

- **MR4-R1 (the manifest).** `packaging/tools.json` has a block `menu_launch` with one key, `verified`. Filled, it holds
  `date` and `inputs_sha256`. `menu_runtime.built.verified` holds `date`, `inputs_sha256` and `files`, the three names
  with the values that were on the machine. Cost: the manifest does not name the launcher's file, so the notes of the
  proof must.
- **MR4-R2 (the gate's words).** `gate.sh status` prints one line for each of the three parts. `gate.sh publish` stops
  at the first part that is not verified. A manifest without one of the blocks is broken and ends with 2, so no part can
  be skipped by leaving it out. Cost: a refused tag names one part and hides the next; `status` shows all three.
- **MR4-R3 (the names).** The runtime's three file names follow from libbluray's version in the manifest, and the gate
  and the assembly take exactly those. Cost: a new version of libbluray needs its names changed in the same commit.
- **MR4-R15 (both records stay empty).** This step fills neither. Every dry run says so in two warnings. Cost: a warning
  that comes each time is easy to stop reading.

**The launcher**

- **MR4-R4 (one script builds it).** The refused variables, the printed versions, the one cargo call and the copy are in
  `packaging/menu-launch/build.sh`, and both workflows call it. Cost: any edit of that script, a comment too, moves the
  digest.
- **MR4-R5 (the version leaves the digest).** Two version lines are left out, the root `Cargo.toml`'s and the launcher's
  in the lock. A source file of the launcher that holds the text `CARGO_PKG_VERSION` is refused, so the launcher cannot
  come to depend on the version unseen. Cost: the launcher's bytes still change with the version, as they do between any
  two builds, so the launcher of a release is never byte-equal to the one that was proven.
- **MR4-R6 (which workflow is called).** `release.yml` calls `menu-runtime.yml` and not `menu-launch.yml`, which calls
  the same workflow and would upload one artifact name twice. Cost: the release's run does not wait for the two tables,
  so a red table must be seen in its own workflow.

**The package**

- **MR4-R7 (the runtime file's text).** The assembly copies the driver and the two archives, hashes the copies, holds
  them to the manifest, and writes those values. The text is fixed to the byte. Cost: a change of the form needs a
  change of the writer and of the file it is compared with.
- **MR4-R8 (one list of the tree).** `tree.ps1` holds the 31 names. The assembly compares the whole tree with it, both
  ways, before it makes the zip, so a test program cannot slip in. Cost: a new file must be added to the list by hand.
- **MR4-R9 (the licence files).** Eight files of the driver's build go into `licenses\` under their names. The ninth,
  `mingw-w64-runtime-copyright.txt`, comes from FFmpeg's build too. The two copies must be equal to the byte, and one is
  shipped. Cost: the package fails when only one of the two builds changes that pinned package.
- **MR4-R10 (the sources).** The archives of libbluray and FreeType are fetched by their pins, listed in `SOURCES.txt`
  and attached. The driver's own source is the repository at the release's tag. Cost: two more downloads in each run.
- **MR4-R11 (the smoke run asks the launcher first).** Started with no argument, the shipped launcher says how it was
  built and makes nothing. A test build, which leaves a protection out, says so in its line and fails the run. Cost:
  this shows only that the launcher in the package is no test build. It does not show that it was built as the proof
  asks, nor that it contains anything, since the smoke run starts no container.
- **MR4-R12 (the smoke run reads the self-test).** With agent mode off, the self-test's menu rows pass whatever they
  find. So the run reads what they found: the runtime beside the engine with its files unchanged, and the launcher. The
  rows on the access entry and on Java are printed and not judged. Cost: a sentence changed in the engine must be
  changed in the script too; a test compares them.

**The maintainer's script and the rows**

- **MR4-R13 (the maintainer's script).** `engine-task.ps1` knows the launcher and the runtime, and checks who may write
  the runtime's two folders. Cost: it refuses a package from before this step and names the first missing file, as in
  `the release tree lacks bin\lazymkv-menu-launch.exe`. Going back to such a package needs the script of that package's
  own commit. The script also removes the tree of an earlier package before it looks into the new one. So when the new
  one is refused, no engine of a package is left on the machine until a deploy succeeds. A wrong hash is found before
  that and leaves the earlier tree, and loose programs of an earlier deploy stay. A deploy without a package copies the
  launcher of a build of the whole workspace: good for a developer's own runtime file, never for a proof.
- **MR4-R14 (the four tries).** Seven rows and three words of the probe. Three rows report and four are judged. What
  they find goes to the owner, and nothing of the launcher or the runner was changed for it. Cost: one of them can leave
  a folder on the Windows machine that only an administrator can remove.

## Rulings made while building (MR4-E1 to MR4-E9), accepted by the owner

The owner accepted them on 2026-12-28 ("Accept all"), after they had been listed in plain words with their costs. The
question also named four small gaps that are left in:

- `gate.sh publish` takes the three digests from the workflow's variables when they are set there, so a wrong edit of the
  workflow could give it a wrong one. The workflow is the repository's own and sets none.
- The menu runtime's notice does not give the address of lazymkv's repository (see "The final package").
- An impossible day in a `verified` record's `date` is not refused.
- `packaging/menu-launch/inputs-digest.sh` does not see a dependency swapped by a dotted key at the top of `Cargo.toml`,
  such as `patch.crates-io.<name> = …`. It refuses the two sections (MR4-E9).

- **MR4-E1 (a pinned download is tried again on any error).** Why: FreeType's address may send a request on to a mirror
  that lacks the file. The hash is still checked. Cost: a few more tries at an address that is really gone.
- **MR4-E2 (a removal that failed says why, once for each way it tried).** Why: a red folder row costs a sitting on the
  Windows machine to repeat. The plan had the last way's code only. Cost: a longer line.
- **MR4-E3 (a folder row counts only when the program made its folder).** Why: the probe's exit code 4 says that it ran
  and could not make the folder, and then nothing was tried. Cost: a row fails where it could have passed.
- **MR4-E4 (the launcher's printed line is read, not its file).** Why: the text `left_out=` stands in the file of the
  shipped build too, so a search of the file says nothing. Cost: none known; the smoke run fails a test build.
- **MR4-E5 (one try is not a row).** `agent-harness.md` gives an administrator a command for a session's folder that
  lazymkv cannot delete, `rmdir /s /q`. Whether it deletes a folder that takes its owner's rights away was never tried.
  It goes to step 5's sitting, by hand. Why: on the Windows machine the table is meant to run without raised rights, so
  it cannot try an administrator's command, and it clears its own folders. Cost: one more try by hand.

The next four came from the last review of the whole step.

- **MR4-E6 (a list of the libraries' sources alone opens no release).** While `mkvtoolnix.library_sources` lists
  anything, `assemble.ps1` fails, before it makes or fetches anything. Why: the gate reads the list and nothing attached
  what it names, so a list would have opened a release without the sources. An empty list passes the assembly, since the
  gate refuses it as it refuses null. Cost: the later work has one check to replace by the attaching. That work replaced
  it on 2026-12-28: the assembly now attaches what is listed, and a list that is missing or empty fails it, so this
  ruling and its sentence in the table below no longer hold
  ([the notes of the libraries' sources](../phase2/mkvmerge-library-sources.md), LS-R7).
- **MR4-E7 (a folder row whose list did not bite counts for nothing without raised rights).** `own.deny_folder` and
  `own.ownerless_folder` say `NOCONTROL` when the folder could be removed but the row's line has no `revoke=failed`, and
  that fails the table. Only a table that is known to run raised keeps its pass, as on the hosted runner. So the table's
  `raw.txt` says `ELEVATED none` when the rights could not be read. Why: such a pass would have been counted on the
  Windows machine and proves nothing. Cost: the table ends with 1 on a machine where such lists do not bite, and that is
  then looked at.
- **MR4-E8 (the launcher's build refuses five more variables).** They are `RUSTUP_TOOLCHAIN`, `RUSTC_BOOTSTRAP`,
  `CARGO_TARGET_..._LINKER`, `LINK` and `_LINK_`, and the names are compared without regard to case. On GitHub the
  script's refusals are annotations too. Why: each of the five can change the shipped program while the digest stays the
  same. Cost: who has such a variable set must clear it first. The digest moved, which cost nothing before the first
  proof and would void one after it.
- **MR4-E9 (the digest refuses what it does not follow).** Its script fails when the launcher depends on another package
  than `windows-sys`, `windows-sys` on another than `windows-link`, or `windows-link` on any, and when the root
  `Cargo.toml` has a `[patch]` or `[replace]` section. Why: such code would come into the launcher and leave the digest
  as it was. Cost: a new dependency asks for an edit of the script.

## Every fixed sentence, and where it is written

| Program | It prints | When |
|---|---|---|
| `packaging/menu-launch/build.sh` | `menu-launch build: these variables would change the shipped launcher's build: <names>` | one of the refused variables is set; exit 1, before cargo is started |
| | `menu-launch build: <file> is there already` | the folder to write to holds a launcher; exit 1 |
| | `::error::` and the same sentence, on a line of its own | the two above on GitHub, beside the line itself |
| `packaging/menu-launch/inputs-digest.sh` | `inputs-digest: the launcher's lock entry depends on <package>, which the digest does not follow`, or the same of `the lock entry of windows-sys` or `the lock entry of windows-link` | MR4-E9; exit 1 |
| | `inputs-digest: Cargo.toml has <section>: cargo would take a dependency from elsewhere, and the digest has no place for it` | a `[patch]` or `[replace]` section; exit 1 |
| `release.yml` and `menu-launch.yml` | `The runner image: <name>, version <version>` | always, before the launcher's build |
| `gate.sh status` | `ffmpeg: verified`, `menu-runtime: verified`, `menu-launch: verified`, or in place of `verified` one of the four below | always three lines, in this order, exit 0 |
| | `unverified: no build is recorded` | the manifest holds no hash of the programs; never for the launcher, which has none recorded |
| | `unverified: the build was never verified on the target machine` | `verified` is null |
| | `unverified: the build's inputs changed after it was verified` | the digest is another one |
| | `unverified: the recorded programs changed after they were verified` | the recorded hashes are others; never for the launcher |
| `gate.sh publish` | `refused: the workspace version is 0.0.0` | the version was not set for a release |
| | `refused: the tag is not v<version>` | |
| | `refused: <part>: unverified: <reason>`, such as `refused: menu-runtime: unverified: the build was never verified on the target machine` | at the first part that is not verified |
| | `refused: the sources of the libraries inside mkvmerge.exe are not listed` | `mkvtoolnix.library_sources` is null or empty |
| `assemble.ps1` | `mkvtoolnix.library_sources lists sources of the libraries inside mkvmerge.exe, and assemble.ps1 does not attach them yet: a list alone opens no release` | the list holds an entry (MR4-E6) |
| the launcher | `SBRUN rc=64 cause=refused reason=usage`, then the seconds and the rest | started with no argument; exit 64 |
| | a word `left_out=` in that line | a test build only |
| `tree.ps1` | `the release tree lacks <file>` | one of the 31 is missing |
| | `the release tree holds <file>, which no release ships` | a file, a folder or a link more |
| `smoke.ps1` | `the self-test did not find what the release ships: see the lines marked above` | one of the two rows is not as MR4-R12 says |

The two rows the smoke run reads end with `agent mode is off; found, files unchanged` (`menu_runtime`) and
`agent mode is off; beside the engine` (`menu_launcher`). A broken manifest makes `gate.sh` end with 2 and print no
line of the table.

## The first package, and the runs of its commit

All of this is of commit `1cc87e40`, the first push, read on 2026-12-28. **That tree did not hold step 3 yet, and its
smoke run did not read the self-test's rows yet.** Its launcher's inputs' digest was `2e019af1…`. The next section has
the package and the runs that count.

| Run | What it said |
|---|---|
| CI | Windows 5991 tests passed, Ubuntu 5858, macOS 5808; none failed |
| [Release 52192385593][r1] | FFmpeg verified, the two others unverified with their two warnings; 31 files in the zip; eleven files uploaded; the launcher's line as above; `SMOKE-DONE status=ok` |
| [Menu launcher 52192380916][r2] | self-test 59 passed; containment 107 passed, 0 failed, 11 reported, 14 skipped of 132; Java 17, 0, 3, 1 of 21; the same with a free and with a held window station |
| Menu runtime, FFmpeg | green |

[r1]: https://github.com/krcm0209/lazymkv/actions/runs/52192385593
[r2]: https://github.com/krcm0209/lazymkv/actions/runs/52192380916

The package was downloaded once and looked at on the development machine:

- Its SHA-256 was the one the upload step printed, and `SHA256SUMS` held for all ten files.
- The zip held exactly the 31 files, under one folder, and no link.
- The three hashes of `runtime.json` were those of the manifest and of the files beside it.
- `ffmpeg.exe` and `ffprobe.exe` had the manifest's hashes. The five lines of `SOURCES.txt` fitted the five archives.
- The models' credit was the ocrs project's line. No text file named a machine's path or an account.
- **The launcher was not byte-equal to the one of the Menu launcher run,** though both had the same inputs' digest. Two
  builds of the same inputs differ here, as step 2 found. So step 5 must prove with the launcher out of the package.

Not looked at then: `mkvmerge.exe` against its pinned archive, and the licence notices row by row.

## The final package

All of this is of commit `04578bc3`, which holds step 3, read on 2026-12-28. Commits after it change documents only.

| Run | What it said |
|---|---|
| [CI 52336641980][r3] | Windows 6504 tests passed, Ubuntu 6363; none failed. The macOS job got no machine from GitHub and ran nothing |
| [Release 52336642076][r4] | FFmpeg verified, the two others unverified with their two warnings; eleven files uploaded; the smoke run as below |
| [Menu launcher 52336636038][r5] | self-test 72 passed; containment 107 passed, 0 failed, 11 reported, 14 skipped of 132; Java 17, 0, 3, 1 of 21; the same with a free and with a held window station |
| Menu runtime | green |

[r3]: https://github.com/krcm0209/lazymkv/actions/runs/52336641980
[r4]: https://github.com/krcm0209/lazymkv/actions/runs/52336642076
[r5]: https://github.com/krcm0209/lazymkv/actions/runs/52336636038

Each row of the two tables has the verdict it had in the first package's run. The hosted Windows image was
`win25-vs2026`, version 20261213.340.1. The smoke run found the menu runtime with its files unchanged and the launcher
beside the engine, and ended with `SMOKE-DONE status=ok`.

The artifact `lazymkv-release-dry-run` (92,987,039 bytes) was downloaded once, and its SHA-256 was the one the upload
step printed, `89f0a369f11c069d884cb54419763fb84ea0473b5e59b797389f89859bc20877`. The eight checks:

1. **The list of hashes: holds.** `SHA256SUMS` fits the ten files beside it, and there are eleven files in all.
2. **The listing: holds.** The zip has the 31 names of `tree.ps1`, no more and no fewer, under the one folder
   `lazymkv-0.0.0`, and no link.
3. **The runtime file: holds.** `runtime.json` names the manifest's three values, and the three files have them.
4. **The three tools: hold.** `ffmpeg.exe` and `ffprobe.exe` have the manifest's hashes. `mkvmerge.exe` is byte for byte
   the one in MKVToolNix's own archive, which was fetched for this and had the manifest's hash:
   `e95ad4c93fc8a070ba7e0f2da070c65b2dd98f9660569f3edea717416fb34c4e`.
5. **The six programs: hold.** The launcher's line was `SBRUN rc=64 cause=refused reason=usage`, with no `left_out=`.
   The log shows its build first and alone, with `windows-sys` and `windows-link` and nothing else, and the other
   programs after it. Its inputs' digest is `1ed27920…`, from the script on this commit and in the Menu launcher run.
   The file's SHA-256 is `115dd68a31e70427cfd42a547b9185496e27341037f61d7ab8094f75dc6596ad`; the Menu launcher run's is
   another one again, as with the first package.
6. **The licence files: hold.** The ones taken from a source archive are byte for byte the attached archive's:
   libbluray's (the LGPL 2.1), ASM's, FreeType's two, zlib's, FFmpeg's two and MKVToolNix's. The runtime's notice names
   libbluray, libudfread, FreeType with its sentence, its copy of zlib, ASM and the two compiler runtimes, and says
   where the sources are. The five lines of `SOURCES.txt` are the five attached archives, each with the manifest's hash.
7. **The notice against the design's part 9: holds,** row by row in the table below.
8. **Nothing private: holds.** The text files name no account and no machine. Their paths are the two builds' fixed
   folders under `/tmp` and a Linux system's own, and the only personal addresses are those in other projects' notices.

| The design's row | In the package |
|---|---|
| libbluray, the C library | named with version and licence; `libbluray-COPYING.txt` |
| libudfread | named, under the same licence; its own copy of the text differs from libbluray's in page breaks and in the closing advice to authors only |
| libbluray's Java part | both archives named, with the repack; the same licence |
| ASM 5.0.4 | named, in the larger archive only, and it is there only; `asm-LICENSE.txt` |
| FreeType | named; the sentence on the FreeType Team; `freetype-LICENSE.TXT` and `freetype-FTL.TXT` |
| FreeType's copy of zlib | named; its text is in `freetype-other-notices.txt` |
| FreeType's other parts | the two font drivers, the hash table and the text-shaping tables, in the same file |
| The Java interface headers | not named; the design asks for nothing here |
| The cross-compiler's runtime and its thread library | named; `mingw-w64-runtime-copyright.txt` |
| The compiler's support library | named; `gcc-runtime-copyright.txt`, which holds the GCC Runtime Library Exception. That was the design's first point "not confirmed" |
| The driver | named, under lazymkv's MIT licence |
| Java | not in the package |

**One thing the notice does not give** is the address of lazymkv's repository, where it says that the driver's source
is. It was left so: the notice is written by the runtime's build script, and a changed script moves the runtime's
digest.

## What the four tries gave so far

*Note of 2026-12-28:* the Windows machine has answered all seven rows since, and both folder rows count there: `x=list`
and `x=named` (`runtime-step-5-acceptance.md`, "The answers of the seven new rows").

The launcher's notes named four things that a disc's program could do with the access list of its own files, from memory
and not tried. An access list says who may do what with a file. The rows ran on a hosted runner, whose account has
raised rights.

| Row | The try | The hosted runner's answer |
|---|---|---|
| `leave.packages` | a file left open to all restricted packages, read by a later session (A-I1) | **it can be read** |
| `leave.object` | the same with an entry for the container in one of the object kinds (A-I1) | refused |
| `leave.nolist` | the same with no list at all (A-I1) | refused |
| `load.own_image` | an image the program wrote and gave itself the right to run (A-M2) | refused, and it loads outside the container |
| `own.deny_folder` | a folder whose list denies the user (A-M1) | does not count, see below |
| `own.ownerless_folder` | a folder that takes its owner's rights away too (B-I1) | does not count, see below |
| `own.folders_after` | a launch once both folders are gone | works |

- **The first answer is a real finding, and it has a cover.** What one session leaves can be open to a later one. The
  runner makes a session's folder anew after each launch, before the next (step 3), so nothing is left there to read.
  lazymkv's safety on this point rests on that rule and not on the launcher.
- **The two folder rows say nothing yet.** With raised rights the lists did not hold the launcher up at all: the line
  shows `revoke=-`, no failed removal. They count only on the Windows machine, without raised rights (`elevated=0`) and
  with `revoke=failed` in the row's line. Without raised rights a row with `revoke=-` says `NOCONTROL` since the last
  review, and the table ends with 1 (MR4-E7). The hosted runner's table is raised, so its two rows still say `PASS`.
- **A folder row that passes can still mean work for a person.** The word `x=` in its line says how the folder was
  removed: `plain` is an ordinary removal, `list` one after the folder's list was set back, and `named` one of the file
  by its name. lazymkv's runner knows the plain way only (`crates/tools/src/menu_run/rebuild.rs`). So with any other
  word than `x=plain` lazymkv cannot delete such a folder by itself. It then plays no session for that user, for any
  disc, until the folder is removed by hand, as "Taking the mode's set-up away" of `agent-harness.md` says. That fails
  closed: jobs go on without a menu map.

## What was not proven

*Note of 2026-12-29:* step 5 has since shown three of these points on the Windows machine, with packages of `main`: the
first two, and the one about `engine-task.ps1` (`runtime-step-5-acceptance.md`). The others stand as they are written
here.

- **Nothing ran on the Windows machine.** No build with the launcher's digest of today has run there, the seven rows
  neither. Both `verified` records are empty.
- **No package has made a menu map.** The smoke run starts no session, no Java and no container.
- **No release was published,** and the publish job never ran, since no tag exists. What its gate answers is tested by
  the gate's self-test alone.
- **`engine-task.ps1` has not deployed a package of this step.** Its checks ran as tests in CI.
- **What is inside `mkvmerge.exe`** was read in recipes and not in the program.
- **The launcher's linker is not part of its digest.** It comes with the hosted runner's image, which GitHub changes
  from time to time, and no file of the repository pins it. So the digest can stay the same while the linker changes.
  Both workflows print the image's name and version before the build since the last review. The first package's run did
  not.

## What step 5 takes from this one

**The files.** A merge into `main` starts no Release run by itself. Step 5 starts one by hand, or takes the pull
request's last package when its tree is `main`'s. CI keeps a package for 14 days. The probe, the table and the test
builds are not in a package: they are the artifact `menu-launch-windows-x64` of a Menu launcher run of the same tree.

**The owed proof, before the engine is started from the package:**

- Both tables, with the seven new rows, and the first disc's replays, all with the launcher and the driver out of the
  package.
- The table's work folder must give the user the right to delete what is in a folder (Full, not Modify), or a folder row
  fails for the wrong reason.
- A table started over a raised connection may show what the hosted runner showed and not what that machine does.
- What the two folder rows must say: `elevated=0` at the table's end, and `revoke=failed` in both lines. `NOCONTROL`
  there means that the list did not hold the launcher up, and the table ends with 1: look at the machine's rights before
  anything else (MR4-E7).
- Then the word `x=` of both lines. Anything but `x=plain` means that lazymkv cannot delete such a folder by itself (see
  "What the four tries gave so far"). It goes to the owner with the last question below.
- A folder that a row leaves behind needs raised rights to be removed by hand.
- The try of MR4-E5. Its result goes into "Taking the mode's set-up away" of `agent-harness.md`.
- Then both `verified` records, in the forms of MR4-R1, by a commit of their own. That commit moves neither digest.

**About that machine:**

- Its present tree was put together by hand in step 3. The package replaces it.
- After a deploy without a package with this step's script, the script of an older commit refuses the
  `lazymkv-menu-launch.exe` that lies in the run folder, until it is removed by hand.

**The documents that wait for a package that has made a map:** the README, whose licence sentence names mkvmerge,
FFmpeg and the models only; "The release's runtime" in `step-5-engine-step.md`; and "Installed by hand" in the row
"Menu runtime" of the lazymkv design (`docs/superpowers/specs/2026-10-04-lazymkv-design.md`).

**Not step 5's, but before the tag of release 0.1:** the sources and the licence texts of the libraries inside
`mkvmerge.exe`, with a plan of its own. And the workspace version, `0.0.0` today: changing it voids no proof. The first
of the two was built on 2026-12-28, and replaced the refusal of MR4-E6
([the notes of the libraries' sources](../phase2/mkvmerge-library-sources.md), which say what has not run yet).

## Open with the owner

*Note of 2026-12-29:* the owner has answered the last two points in step 5 (`runtime-step-5-acceptance.md`, "The owner's
answers"): the launcher stays as it is, and the runner learns the other ways before release 0.1.

- The plan's rulings MR4-R1 to MR4-R15, beyond the seven answers.
- libdvdcss inside `mkvmerge.exe` (answer 4): whether to ask a lawyer before release 0.1. Answered on 2026-12-28: yes,
  before the tag (the notes of the libraries' sources).
- Whether the launcher is changed for the first try's answer, at the price of a moved digest, or stays as it is behind
  step 3's rule. Nothing was changed for it here.
- Whether lazymkv's runner should learn the other ways of deleting a session's folder, when the Windows machine's answer
  is not `x=plain`. Until then such a folder waits for a person, and no menu map is made for that user.
