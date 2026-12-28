# Menu Runtime Step 4: The Release Ships It — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The release zip holds the menu launcher and the menu runtime, with their licence files and sources, and no
release can be published until both were proven on the Windows machine. It ends with a dry-run package from CI,
checked file by file.

**Architecture:** The release workflow gains two inputs: the launcher, built alone by one shared script, and the
artifact of the driver's build job. The assembly step copies them into the tree, writes `runtime.json`, adds the
licence files and the two source archives, and holds the whole tree to one exact list. The release gate judges
three parts (FFmpeg, the driver with its Java archives, the launcher), each by a digest of its inputs. Two
follow-ups of step 2 come with it: the launcher's digest stops moving with lazymkv's version, and the four tries
that the launcher's notes owe before a release become rows of the containment table.

**Tech Stack:** bash and jq; PowerShell 7 on the release runner, and Windows PowerShell 5.1 for what runs on the
Windows machine; GitHub Actions; Rust 1.100.1 for the tests, the proof programs and one constant. No new crate and
no change to `Cargo.lock`.

**Spec:** `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"), parts 7, 8, 9, 11, 13,
14 and 15 (step 4). The hand-overs: `docs/menu-agent/runtime-step-1-build.md` ("What step 2 takes from this one",
"For later steps") and `docs/menu-agent/runtime-step-2-launcher.md` ("For step 4"). Step 3's plan, "What this step
hands to step 4", on step 3's branch until it is merged. The release as it stands: the phase 2 design
(`docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`), parts 11.4 and 11.5.

## Seven questions for the owner

**Answered on 2026-12-27:** the owner approved the plan with the recommended answer to all seven, built by subagents.

The plan goes ahead on the recommended answer of each. Every push, pull request and download is still asked by name
at its own stop (Task 0). Questions 4 and 5 are items 21 and 22 of part 15 of the phase 2 design; their facts are in
"The two licence questions" below.

1. **May lazymkv's version number leave the launcher's digest?** The digest covers two lines that hold the version:
   the root `Cargo.toml`'s and the launcher's entry in the lock. In a copy of the tree, changing only `0.0.0` to
   `0.1.0` in the first moved the digest from `ce18a56e…` to `934b2677…`. So every release would void the launcher's
   proof, and every release would need the two tables and the first disc on the Windows machine. RR-5 asks for that
   after a change of the launcher's code only.
   - **Recommended: yes, leave the two lines out.** The script then refuses a launcher whose source reads the
     version. The digest moves once more now, which costs nothing: the proof is owed again anyway, since the
     `windows-sys` change.
   - No means a proof on the Windows machine before every release.
2. **When is the owed proof run?** The launcher's digest moved after its proof, and Task 1 moves it again. The two
   tables and the first disc's replays are to be run on the Windows machine before a release.
   - **Recommended: at the start of step 5's sitting, with the launcher and driver out of step 4's package.** The
     design records both parts of `verified` in step 5. The machine is then used once, and the files proven are the
     files shipped. Step 4 needs nothing on the Windows machine and leaves both parts empty, so a release is refused
     until step 5.
   - The other answer runs the proof inside step 4: one more staging and teardown.
3. **How are the four owed tries made?** Step 2's notes name four things a disc's program could do with the access
   list of its own files, "from memory, not tried", and ask for one try of each before a release.
   - **Recommended: seven rows of the containment table (Task 8).** CI's Windows runner gives a first answer in this
     step, the Windows machine the one that counts in step 5, and every later proof repeats them. The launcher's
     code and digest do not change. One of the seven may leave a folder that only administrator rights can remove. On
     the Windows machine that would be one removal by hand, and a fault of the launcher that we want to know.
   - The other answer is four tries by hand on the Windows machine, once.
4. **The sources of the libraries inside `mkvmerge.exe`.** Must a release attach them too, or is
   MKVToolNix's own source archive enough?
   - **Recommended: attach them.** The GPL's text asks for the source of "all modules it contains", and the archive
     holds only some of them. This is a piece of work of its own, before release 0.1 and not in this step: the exact
     versions must be found first, and it has nothing to do with menus. This step adds one lock: `gate.sh publish`
     refuses until the libraries' sources are listed (Task 7).
   - The other answer is that the archive alone is enough. Then no sources are added, and the reading is written down as
     the owner's. The libraries' licence texts are owed in `licenses\` on either answer.
   - One finding needs the owner's eye whichever way: by its author's build recipes, `mkvmerge.exe` holds libdvdcss,
     the library that undoes the copy protection of DVDs.
5. **The text-recognition models under CC-BY-SA-4.0.**
   - **Recommended: confirm the reading, and use the ocrs project's own credit line.** They may ship unmodified with
     credit, and lazymkv's code stays MIT. The credit lazymkv prints today should change: since 2026-10-31 the
     project publishes the line it wants, and the page lazymkv names holds files of other bytes.
6. **When does building start?** Tasks 1 to 9 touch no file that step 3's plan changes. Tasks 10 to 12 need step 3 on
   `main`.
   - **Recommended: start Tasks 1 to 9 now, and leave the pull request a draft until step 3 is merged.**
   - The other answer is to start after step 3's merge: the finished package comes later by those nine tasks.
7. **How is it built?** Subagent-driven (a fresh implementer and a fresh reviewer for each task, one review of the
   whole branch at the end) or native (one session builds all, one review at the end).
   - **Recommended: subagent-driven.** Most tasks do not depend on each other, and a mistake in a licence list or
     the gate is one that no user would report.

## The two licence questions

**This is a reading of licences and of their publishers' own pages by a program. It is not legal advice.** Where a
sentence is a judgement and not a fact read in a source, it says so. All pages were read on 2026-12-27.

### The libraries inside `mkvmerge.exe` (item 21)

What lazymkv does today: the zip holds `mkvmerge.exe` out of MKVToolNix 104.0's official Windows archive, and a
release attaches MKVToolNix's own source archive. `licenses\` holds the GPL's text and none of the libraries' own.

| Fact | Read in |
|---|---|
| A program under the GPL 2 is given on with its "complete" source: "all the source code for all modules it contains", and the build's scripts. What comes with the operating system's main parts, the compiler among them, is excepted, unless it accompanies the program | the GPL 2, section 3 |
| Whoever gives on an unchanged program must give the source too. It may lie on another site only by an arrangement with that site; a link to a page that has it today is not enough. The newer FAQ is easier on this, but by a section of the GPL 3; MKVToolNix is under the GPL 2 | the GNU project's FAQ on version 2, and its newer FAQ |
| Inside MKVToolNix's source archive: avilib, libEBML, libMatroska, librmff, fmt, pugixml, a JSON and a UTF-8 library | MKVToolNix 104.0's README, part 6 |
| Not inside it, but named to the linker for `mkvmerge`: Boost, FLAC, Ogg, Vorbis, zlib, GMP, gettext's libintl, libiconv, Qt's core, libdvdread, cmark. Qt's core brings PCRE2, and perhaps zstd | 104.0's `Rakefile`; the recipe for Qt |
| The official Windows build is a static one; its libraries come from the author's own copy of the MXE recipes, each with a version, an address and a SHA-256 | `setup_cross_compilation_env.sh`; `codeberg.org/mbunkus/mxe` |
| The recipe for libdvdread links libdvdcss into it ("We directly link to the library here"). `mkvmerge` uses libdvdread to read chapters from DVDs | that recipe; MKVToolNix's `NEWS.md` |
| 104.0 is from 2026-11-22. The recipes changed on 2026-12-06, but the dated branch from before, last changed on 2026-11-07, is still there and names every version. No page says that this branch built 104.0 | the two repositories (`master-20261101-a6738d9d9-qt-12-0`, commit `122c9fd6`) |
| The archives of that branch are about 280 MB together, 199 MB of them Boost | the servers' sizes |
| The licence texts in the official archive cover what is inside MKVToolNix's own archive, less one. There is none for FLAC, Ogg, Vorbis, zlib or PCRE2 | `populate_installer_dir.sh`, `doc/licenses` |
| The compiler's support libraries have an exception of their own, linked statically or not | the GNU project's FAQ on that exception |

**Recommendation: attach them.** By judgement: the GPL's sentence leaves little room, most of these libraries are not in
the one archive we attach, and none of them comes with Windows. The strict reading costs one more file on the release
page. The work, with its own short plan before release 0.1:

1. Take the versions from that dated branch, and look for them in the program itself, in a CI job that has the pinned
   archive already. Where the two differ or the program does not tell, ask MKVToolNix's author.
2. Pin each source in `packaging/tools.json`, and attach them as one file, with that branch's recipes and patches.
3. Add the libraries' licence texts to `licenses\`. Several ask for their notice in a program's documents, and the
   zip lacks them today.

**About libdvdcss.** Its licence, the GPL, is met like the others'. The other side is not a licence question: some
countries, the United States among them, have laws on passing on tools that undo copy protection (general knowledge,
not read for this plan). That it is in 104.0's program is read from the dated branch's recipe and not from the
program; step 1 of the work settles it. **This is the one
point where a lawyer's answer would be worth more than a program's.** The ways out, if the owner does not want to pass
it on, are a build of `mkvmerge` of our own without libdvdread, or a user who installs MKVToolNix, which the engine
finds already. Both change decision D17's table and are not proposed here.

**Not settled by any page read:** which commit of the recipes built 104.0, and whether the linker kept cmark and zstd.

### The models (item 22)

What lazymkv does today: the two model files are inside `lazymkv-ocr.exe` and `lazymkvctl.exe`, unchanged.
`lazymkvctl licenses` prints a credit and the whole licence text, `lazymkvctl export-models` writes the two files out
byte for byte, and every release attaches the two files with `ocrs-models.txt`.

| Fact | Read in |
|---|---|
| The ocrs project says its models inherit CC BY-SA 4.0 from the HierText data they were trained on, and gives a "suitable attribution": the project's address, HierText by Google Research, the licence. The file is from 2026-10-31; when phase 0 looked, there was none | `github.com/robertknight/ocrs-models`, `LICENSE.md` and its history |
| The Hugging Face page that lazymkv's credit names is tagged `cc-by-sa-4.0` too, but its two `.onnx` files are of other sizes (2,518,158 and 9,713,787 bytes) than the two that lazymkv ships (2,499,479 and 9,713,177), which are from the project's download address | the page's file list; the pins in `crates/ocr-models` |
| The licence lets anyone share the material, whole and in any format. Changing the format alone never makes "Adapted Material" | the legal code, 2(a)(1) and 2(a)(4) |
| Whoever shares it keeps the creator's name and requested credit, the copyright and licence notices and a link, says whether it was changed, and names the licence with its text or a link | 3(a) |
| The share-alike duty applies to Adapted Material that one makes and shares | 3(b) |
| No added terms and no technical lock may take the licence's rights from those who receive the material | 2(a)(5) |
| A collection may carry a licence of its own while the work inside keeps its own | Creative Commons' FAQ |

**Recommendation: confirm the reading.** By judgement: a copy of unchanged bytes inside a program is a collection and
not an adaptation, so the share-alike duty does not reach lazymkv's MIT code. The two files stay under CC-BY-SA-4.0,
which the credit says. The export command and the attached files answer 2(a)(5).

One doubt of phase 0 is left, and it is a judgement too: the project's licence file says "the models" and names no
file. That it covers the two files lazymkv ships rests on two facts. The same repository's README says it holds the
two models that the ocrs engine uses, and the engine's own program downloads exactly these two addresses.

**Change the credit (Task 7):** the project's own line, the two addresses the files come from, and one sentence that
lazymkv's MIT licence does not cover them.

**Not settled by any page read:** whether a trained model has a copyright at all, whether training makes an
adaptation of the data, and a Creative Commons page on a file embedded in a program. Following the licence the
project states is the safe side of the first two.

## Global Constraints

- The programs in `bin\`: `lazymkv-engine.exe`, `lazymkvctl.exe`, `lazymkv-ocr.exe`, `lazymkv-menu-run.exe`,
  `lazymkv-menu.exe`, `lazymkv-menu-launch.exe`. Six.
- The runtime's folder is `menu-runtime\` beside `bin\`, with `runtime.json`, `menu-drive.exe`,
  `java\libbluray-j2se-1.5.0.jar` and `java\libbluray-awt-j2se-1.5.0.jar`.
- `runtime.json` has the form `lazymkv menu runtime v2` with exactly the keys `form`, `result`, `driver`,
  `libbluray`, `files`. `result` is `last-line`.
- "libbluray is built unchanged" and so is the driver: no file of `packaging/menu-runtime/` changes in this step, so
  the driver's digest stays `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131`. No file of
  `crates/menu-launch/` changes.
- "The gate computes both digests from the checkout it publishes." No release is published with a part that is not
  `verified`.
- The gate goes by the launcher's inputs, never by the launcher's file hash: CI's builds of the same inputs differ.
- CI plays no menu, and no made-up disc is built (RD-17).
- Actions are pinned by tag, as in the repository's other workflows. No step writes an event value into a script.
- Scripts: `set -euo pipefail` in bash; PowerShell files are ASCII. `packaging/**` has LF line ends.
- Few local Rust builds (the owner's rule of 2026-12-27). On the development machine cargo runs for
  `lazymkv-menu-proof` alone (Task 8), into one `target` folder of this worktree that no other worktree uses and that
  is deleted at the end, with `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0`. Never `--workspace`, never a
  release build. The tests of `fake-tools` and `lazymkv-ctl` pull in most of the workspace, and `lazymkv-ocr-models`
  would download its models, so CI runs them, with the whole test set and every release build. Such a test is still
  written before the code. Until CI runs it (Task 9), the implementer checks by reading, and with `grep` for a test
  that only reads a file's text, that it fails on the old file and holds on the new one, and says so in the report.
- Nothing private in the repository: no disc title, no job, no host, path or user name. Discs are `d01` to `d13`,
  machines "the Windows machine" and "the development machine".
- The build's own notes and downloaded packages go to `.superpowers/sdd/2026-12-27-menu-runtime-step-4/`, which git
  ignores.
- Commits are signed as the owner. No commit and no pull request text names an agent.

## Review Focus

1. **A test program or a stray file gets into the zip.** The driver's artifact holds a `test\` folder with two
   programs that must never ship. Expected: the assembly refuses a tree that holds one file more or less than its
   list (Tasks 3 and 4).
2. **The launcher in the zip is not the one that is proven.** `cargo build --workspace`, or a build of it together
   with other packages, gives other bytes, and a stray compiler flag can leave a protection out. Expected: only the
   shared script's output is shipped, and the script refuses any such variable (Tasks 1 and 5); the smoke run asks
   the shipped file itself (Task 5).
3. **A release's version bump, or a change of nothing that matters, asks for the Windows machine.** Expected: the
   digest stays (Task 1).
4. **A name goes missing from the manifest, and the gate stays quiet.** It would do so today. Expected: a broken
   manifest, exit 2 (Task 2).
5. **An older package after this step.** `engine-task.ps1` holds a zip to the new list, so it refuses a package from
   before this step. Expected: the refusal names the first missing file. As today, the script does not start while the
   engine runs, and a tree it extracted earlier is gone by then: going back to an older package needs the script of
   that package's own commit (Task 6, and a line in the notes).

## This plan's rulings (MR4-R1 to MR4-R15)

Each is the plan's own call unless a question above asks it. None is the owner's until the owner says so.

- **MR4-R1 (the manifest).** `packaging/tools.json` gains one block, `"menu_launch": { "verified": null }`. When it is
  filled (step 5) it is `{ "date", "inputs_sha256" }`. `menu_runtime.built.verified`, null today, is then
  `{ "date", "inputs_sha256", "files" }` with the three names and values that were on the machine. The launcher's
  file hash is not recorded in the manifest; the notes of the proof name it.
- **MR4-R2 (the gate's words).** `gate.sh status` prints three lines, `ffmpeg: …`, `menu-runtime: …`,
  `menu-launch: …`, each `verified` or `unverified: <reason>` with today's four reasons. `gate.sh publish` refuses at
  the first part that is not verified, in that order: `refused: menu-runtime: unverified: <reason>`. A manifest
  without one of the blocks is broken (exit 2), so no part can be skipped by leaving it out.
- **MR4-R3 (the names).** The three names of `menu_runtime.built.files` follow from `menu_runtime.libbluray.version`.
  The gate requires exactly those three, and so does the assembly.
- **MR4-R4 (one script builds the launcher).** `packaging/menu-launch/build.sh` holds what `menu-launch.yml` does
  today: the refused variables, the printed versions, the one cargo call, the copy. Both workflows call it. It
  becomes an input of the digest, since a flag added there would change the launcher unseen.
- **MR4-R5 (question 1).** The two version lines leave the digest. A file under `crates/menu-launch/src/` that holds
  the text `CARGO_PKG_VERSION` fails the script. The compiler still mixes the version into the names it gives
  symbols, so the file's bytes change with it, as they do between any two builds.
- **MR4-R6 (which workflow is called).** `release.yml` calls `menu-runtime.yml` and not `menu-launch.yml`, which calls
  the same workflow and would upload the same artifact name twice in one run. The tables stay in `menu-launch.yml`.
- **MR4-R7 (what is written to `runtime.json`).** The assembly copies the driver and the two archives, hashes the
  copies, holds them to the manifest, and writes those values. The text is fixed: the keys in the design's order, one
  space of indent a level as in the design's part 7, line feeds, no byte order mark, one line feed at the end.
- **MR4-R8 (one list of the tree).** `packaging/release/tree.ps1` holds the list of a release tree's 31 files: 6 in
  `bin\`, 3 in `resources\`, 4 in `menu-runtime\`, 18 in `licenses\`. The assembly compares the whole tree with
  it, both ways, before it makes the zip.
- **MR4-R9 (the licence files).** Eight files of the driver's artifact go into `licenses\` under their names:
  `libbluray-COPYING.txt`, `asm-LICENSE.txt`, `freetype-LICENSE.TXT`, `freetype-FTL.TXT`,
  `freetype-other-notices.txt`, `gcc-runtime-copyright.txt`, `menu-runtime-notice.txt` and
  `menu-runtime-build-settings.txt`. The ninth, `mingw-w64-runtime-copyright.txt`, is there already from FFmpeg's
  artifact. Both jobs pin the same package, so the two copies must be byte-equal; the assembly fails when they are
  not, and ships one.
- **MR4-R10 (the sources).** `libbluray-1.5.0.tar.xz` and `freetype-2.15.0.tar.xz` are fetched by their pins as the
  other three are, listed in `SOURCES.txt`, and attached to the release. The dry-run artifact then holds eleven files
  in place of nine. The driver's own source is the repository at the release's tag (RD-20).
- **MR4-R11 (the smoke run asks the launcher first).** Started with no argument, the shipped launcher prints one line
  that begins `SBRUN rc=64 cause=refused reason=usage` and exits 64. It makes nothing. A test build's line holds
  `left_out=`, and that fails the smoke run.
- **MR4-R12 (the smoke run's self-test rows, after step 3).** With the mode off the rows pass either way, so the run
  reads what they found: `menu_runtime` with `found` `resources`, the tree's own `runtime.json` as `path`, and the
  detail `agent mode is off; found, files unchanged`; `menu_launcher` with the detail
  `agent mode is off; beside the engine`. The rows `menu_access` and `menu_java` are printed and not judged.
- **MR4-R13 (the maintainer's script).** `$required` gains the launcher, so a deploy of loose programs copies it too.
  That one comes from a build of the whole workspace: good for a developer's own runtime file, never for a proof.
  `$treeFiles` gains five files, and the check for writers gains `menu-runtime\` and `menu-runtime\java\`.
- **MR4-R14 (the four tries, question 3).** Seven rows and three words of the probe (Task 8). Three rows report, four
  are judged. What they find goes to the owner; nothing of the launcher or the runner is changed for it in this step.
- **MR4-R15 (both parts stay empty).** This step fills neither `verified`. Every dry run says so in two warnings, and
  the publish job refuses every tag until step 5.

## What can be built before step 3 is merged

| Task | Before step 3's merge | Why |
|---|---|---|
| 1 to 8 | yes | `packaging/`, two workflows, `engine-task.ps1` and its tests, `crates/ocr-models`, `crates/menu-proof`: step 3's plan changes none of them |
| 9 (first push, first package) | yes | today's engine does not look for the folder, so the package works as before |
| 10 (the self-test's rows, the reader's test, the documents) | **no** | the four rows, the reader of the v2 form and three shared documents are step 3's |
| 11 (the final package, file by file) | **no** | its smoke run is Task 10's |
| 12 (the review, the hand-over) | **no** | it reviews the whole |

## File structure

| File | What it is for after this step |
|---|---|
| `packaging/menu-launch/build.sh` (create) | the one way the shipped launcher is built |
| `packaging/menu-launch/inputs-digest.sh`, `selftest.sh` | the digest without the version, with the build script; the cases of both scripts |
| `.github/workflows/menu-launch.yml` | calls the build script |
| `packaging/tools.json` | the `menu_launch` block |
| `packaging/release/gate.sh`, `gate-selftest.sh`, `fixtures/*.json` | three judged parts |
| `packaging/release/tree.ps1` (create) | what a release tree holds: the names, the list, the runtime file's text |
| `packaging/release/fixtures/runtime.json` (create) | the runtime file's text for made-up values, read by the writer's test and by the reader's |
| `packaging/release/assemble.ps1` | the two new inputs, the eight licence files, the two sources, the whole tree checked |
| `packaging/release/smoke.ps1` | the launcher's answer; the two rows |
| `.github/workflows/release.yml` | the driver's job, the launcher's build, the gate's three parts |
| `scripts/engine-task.ps1`, `crates/fake-tools/tests/scripts.rs` | the maintainer's lists, and the pins of every list |
| `crates/ocr-models/src/lib.rs` | the models' credit |
| `crates/menu-proof/src/` | the seven rows |
| `docs/menu-agent/runtime-step-4-release.md` (create), phase 2 design 11.4, 11.5 and 15, `docs/phase2/engine.md`, `CONTRIBUTING.md`, the design | the documents |

---

### Task 0: The stops

No code. Each needs the owner's word at that moment, naming the thing.

| Stop | Before | What is asked |
|---|---|---|
| S1 | Task 1 | this plan, with the seven questions |
| S2 | Task 9 | the push of the branch; it starts the workflows Menu launcher, Menu runtime and FFmpeg |
| S3 | Task 9 | opening a **draft** pull request; it starts CI and Release (dry run) |
| S4 | Task 9 | the download of the artifact `lazymkv-release-dry-run` (about 90 MB) to the development machine, for the first look |
| S5 | Task 11 | the push after the merge of `main`; it starts CI and Release (which builds FFmpeg and the menu runtime itself). And a run of Menu launcher started by hand on the branch, since this push changes none of its files |
| S6 | Task 11 | the download of the final `lazymkv-release-dry-run` and of `menu-launch-tables` |
| S7 | Task 12 | the push of the review's fixes, when there are any; the pull request's text and marking it ready |
| — | — | the merge is the owner's |

A push after a red run is asked again, with what failed. Nothing is done on the Windows machine in this step, no tag
is pushed, and no release is made.

### Task 1: The launcher's build script, and a digest without the version

**Files:**
- Create: `packaging/menu-launch/build.sh`
- Modify: `packaging/menu-launch/inputs-digest.sh`, `packaging/menu-launch/selftest.sh`,
  `.github/workflows/menu-launch.yml` (step "Build the shipped launcher, alone")

**Interfaces:**
- Produces: `bash packaging/menu-launch/build.sh <out dir>`: refuses (exit 1) when a variable of the names that
  `menu-launch.yml` refuses today is set, or `CARGO_TARGET_DIR` or `CARGO_BUILD_TARGET_DIR` (an older program could then
  lie where it copies from), printing the names and no value; prints `rustc -Vv` and `cargo -V`; runs
  `cargo build --release --locked -p lazymkv-menu-launch` once, in the repository's root; copies
  `target/release/lazymkv-menu-launch.exe` into the out folder, which it makes and which must not hold the file yet.
  `ROOT` names another tree, for the self-test. Exit 2 on a usage error.
- Produces: `inputs-digest.sh` with one new item, `packaging/menu-launch/build.sh`, after
  `crates/menu-launch/Cargo.toml`; the line `version = "…"` left out of the items `Cargo.lock#lazymkv-menu-launch` and
  `Cargo.toml#workspace.package`.

- [ ] **Step 1: Write the failing cases in `selftest.sh`.** The made-up tree gains
  `version = "0.0.0"` in `[workspace.package]` and a `packaging/menu-launch/build.sh`. New cases:
  - `0.0.0` changed to `0.1.0` in `[workspace.package]` **stays**; in the launcher's lock entry **stays**; in both
    **stays**;
  - another `version` of `windows-sys` still **moves** it (in the made-up lock that has one `windows-sys` and a bare
    dependency line; in the other the script refuses the change), and so does `windows-link`'s;
  - `edition` in `[workspace.package]` still **moves** it (the case is there);
  - a byte appended to `build.sh` **moves** it; a missing `build.sh` is **refused**, naming it;
  - `env!("CARGO_PKG_VERSION")` written into a file under `src/`, in a sub-folder too, is **refused**, naming the
    file.
  - For `build.sh`, with a stand-in `cargo` and `rustc` first on `PATH` that write their arguments to a file and make
    the program: one cargo call with exactly `build --release --locked -p lazymkv-menu-launch`; the program copied;
    each of the refused names in turn (`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`,
    `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS`, `CARGO_PROFILE_RELEASE_LTO`, `RUSTC`, `RUSTC_WRAPPER`,
    `RUSTC_WORKSPACE_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER`, `CARGO_BUILD_TARGET`, `CARGO_TARGET_DIR`,
    `CARGO_BUILD_TARGET_DIR`) set to `secret-value` gives exit 1,
    no cargo call, the name on standard error and `secret-value` nowhere; a program already in the out folder is
    refused.
- [ ] **Step 2: Run `bash packaging/menu-launch/selftest.sh`.** Expected: it stops at the first new case.
- [ ] **Step 3: Implement** both scripts. The awk that takes the two sections drops a line that matches
  `^version = "` in the section itself, and nothing in `windows-sys`'s or `windows-link`'s entries.
- [ ] **Step 4: Run it again.** Expected: `menu-launch self-test: <n> passed`, `<n>` being 32 and the new cases.
  Then on the real tree: `inputs-digest.sh` prints a new value; change the version in a copy of the tree (never in
  the checkout) and see the same value.
- [ ] **Step 5: `menu-launch.yml`** calls the script in place of its own lines; its other steps stay. Its header says
  where the build is. Run `bash -n` on both scripts and read the workflow as YAML with `python3` and `yaml`, when the
  module is there, else with `gh`'s next run.
- [ ] **Step 6: Commit** (`menu launcher: one build script, and a digest that a version bump does not move`).

### Task 2: The gate judges three parts

**Files:**
- Modify: `packaging/tools.json`, `packaging/release/gate.sh`, `packaging/release/gate-selftest.sh`,
  `packaging/release/fixtures/*.json`

**Interfaces:**
- Consumes: `packaging/menu-launch/inputs-digest.sh` (Task 1), `packaging/menu-runtime/inputs-digest.sh`.
- Produces: `gate.sh status` and `gate.sh publish` by MR4-R2; `gate.sh menu-runtime-hashes <dir>` with the check of
  the three names. The variables `MENU_RUNTIME_INPUTS_SHA256` and `MENU_LAUNCH_INPUTS_SHA256` beside
  `INPUTS_SHA256`, each the digest to judge by in place of the script's, for the self-test.

- [ ] **Step 1: Write the failing cases.** Every fixture gains the two blocks, verified, so that a case still fails
  for its own reason only; the four `menu-*` fixtures get `verified` null in both. New fixtures and what they give:

  | Fixture | `status`'s line for the part | `publish` |
  |---|---|---|
  | `verified.json` | three times `verified` | exit 0, no output |
  | `runtime-unverified.json` (null) | `menu-runtime: unverified: the build was never verified on the target machine` | `refused: menu-runtime: unverified: …`, exit 1 |
  | `runtime-stale.json` (another `inputs_sha256`) | `…: the build's inputs changed after it was verified` | refused |
  | `runtime-rehashed.json` (another value in `verified.files`) | `…: the recorded programs changed after they were verified` | refused |
  | `runtime-unbuilt.json` (a null in `built.files`) | `…: no build is recorded` | refused |
  | `launch-unverified.json`, `launch-stale.json` | the first two reasons | refused, naming `menu-launch` |
  | `no-launch.json` (no block), `no-runtime.json` | exit 2, `gate: the manifest … has no menu_launch` or `… no menu_runtime.built.files` | exit 2 |
  | `runtime-two-names.json` (one name deleted) | exit 2 | exit 2 |
  | `runtime-other-version.json` (libbluray `1.6.0`, the names of 1.5.0) | exit 2 | exit 2 |
  | `runtime-verified-two.json` (`verified.files` lacks one) | exit 2 | exit 2 |

  Today's last case takes `verified.json` for a manifest without the block; it moves to `no-runtime.json`.
  `menu-runtime-hashes` with `runtime-two-names.json`: exit 2,
  `gate: menu_runtime.built.files in <manifest> does not name exactly menu-drive.exe, java/libbluray-j2se-1.5.0.jar
  and java/libbluray-awt-j2se-1.5.0.jar` on one line. The launcher's digest script joins the loop at the end that
  runs each digest script twice.
- [ ] **Step 2: Run `bash packaging/release/gate-selftest.sh`; it fails at the first changed case.**
- [ ] **Step 3: Implement.** One function judges a part by its name and leaves the reason; `status` and `publish` go
  through the three in order. The version read from the manifest must match `^[0-9]+(\.[0-9]+)*$` before a name is made
  from it.
- [ ] **Step 4: Run the self-test; it passes with its new count,** and the header's sentence says that count. Run
  `bash packaging/release/gate.sh status` on the real manifest: `ffmpeg: verified`, and twice
  `unverified: the build was never verified on the target machine`. Run
  `bash packaging/release/gate.sh publish refs/tags/v9.9.9 9.9.9`: refused at `menu-runtime`.
- [ ] **Step 5: Read the two tests of the manifest in `crates/ctl/src/tests.rs`** against the new block: neither may
  need a change (`menu_launch.verified` null holds no SHA-256 key). CI runs them.
- [ ] **Step 6: Commit** (`release gate: the menu runtime and the launcher must be verified too`).

### Task 3: What a release tree holds, in one file

**Files:**
- Create: `packaging/release/tree.ps1`, `packaging/release/fixtures/runtime.json`
- Test: `crates/fake-tools/tests/scripts.rs`

**Interfaces:**
- Produces, dot-sourced like `archive.ps1` (functions only, nothing runs, parses in PowerShell 5.1 and 7):
  - `Get-RuntimeNames([string]$Version)`: `menu-drive.exe`, `java/libbluray-j2se-<v>.jar`,
    `java/libbluray-awt-j2se-<v>.jar`; throws on a version that is not digits and dots or is longer than 16.
  - `Get-RuntimeText([string]$Version, [string[]]$Hashes)`: the text of `runtime.json` by MR4-R7, the hashes in the
    names' order; throws on a count other than three or a value that is not 64 lower-case hex digits.
  - `Get-ReleaseFiles([string]$Version)`: the 31 relative paths with `\`, sorted ordinally. `$Version` is libbluray's.
  - `Get-ReleaseProblem([string]$Tree, [string]$Version)`: `''`, or `the release tree lacks <path>`, or
    `the release tree holds <path>, which no release ships`; a link anywhere, or an empty folder, is the second kind.

- [ ] **Step 1: Write the failing tests.** `fixtures/runtime.json` is, for version `1.5.0` and three made-up values
  (64 times `1`, `2` and `3`):

  ```json
  {
   "form": "lazymkv menu runtime v2",
   "result": "last-line",
   "driver": "menu-drive.exe",
   "libbluray": "1.5.0",
   "files": {
    "menu-drive.exe": "1111111111111111111111111111111111111111111111111111111111111111",
    "java/libbluray-j2se-1.5.0.jar": "2222222222222222222222222222222222222222222222222222222222222222",
    "java/libbluray-awt-j2se-1.5.0.jar": "3333333333333333333333333333333333333333333333333333333333333333"
   }
  }
  ```

  In `scripts.rs`, on every system: `the_runtime_files_text_is_the_designs` (the fixture has no carriage return and no
  byte order mark, ends with one line feed, and its keys and names are those above, the names built from
  `packaging/tools.json`'s version). On Windows, through `define_and_call`:
  `the_assembly_writes_the_runtime_file_byte_for_byte` (PowerShell itself compares the text's UTF-8 bytes with the
  fixture's and prints `equal`, since the helper trims what is printed and would hide the last line feed);
  `the_runtime_files_writer_refuses_a_wrong_value` (two hashes, an upper-case one, a version `1.5.0-rc1`);
  `the_release_list_holds_thirty_one_files` (the count of each folder: 6, 3, 4, 18; no path twice; no path with
  `test`); `the_tree_check_finds_a_missing_and_an_extra_file` (a made-up tree with all; without `asm-LICENSE.txt`;
  with `menu-runtime\test\menu-jprobe.jar`; with a junction). `tree.ps1` joins the names in
  `the_release_scripts_parse_without_errors`.
- [ ] **Step 2: Check the first test by reading: it fails while the fixture is not there.** All of them first run in CI
  (Task 9), the Windows ones on its Windows job alone.
- [ ] **Step 3: Write the file.** The text is built from fixed lines, not with `ConvertTo-Json`, whose spacing differs
  between PowerShell's versions.
- [ ] **Step 4: Check the fixture:** `python3 -m json.tool` reads it, `file` finds no carriage return and no byte order
  mark, and the last byte is one line feed.
- [ ] **Step 5: Commit** (`release: one list of what a release tree holds, and the runtime file's text`).

### Task 4: The assembly

**Files:**
- Modify: `packaging/release/assemble.ps1`
- Test: `crates/fake-tools/tests/scripts.rs` (textual); the workflow's own run (Task 9)

**Interfaces:**
- Consumes: Task 3's functions; the folder of Task 1's build; the artifact `menu-runtime-windows-x64`.
- Produces: `assemble.ps1 -Bin <dir> -Ffmpeg <dir> -MenuLaunch <dir> -MenuRuntime <dir> -Out <dir>`, all required.
  `-Out` ends with eleven files.

- [ ] **Step 1: Write the failing test** `the_assembly_takes_the_launcher_from_its_own_build_alone`, textual, on every
  system: `$programs` holds the five programs and not the launcher; the launcher's name is joined to `$MenuLaunch`
  and nowhere to `$Bin`; `Get-ReleaseProblem` is called once, after the last file is copied into the tree and before
  `7z a -tzip`.
- [ ] **Step 2: Check with `grep` that it fails on today's script.**
- [ ] **Step 3: Implement,** in the order of the script's own steps:
  1. The checks at the start: the launcher's folder holds exactly `lazymkv-menu-launch.exe`; the runtime's folder
     holds the driver, the two archives by `Get-RuntimeNames`, and the nine notice files.
  2. `$sources` gains the two archives with the names `libbluray-<v>.tar.xz` and `freetype-<v>.tar.xz`. The number
     and order of `SOURCES.txt`'s lines follow `$sources`.
  3. The launcher joins the byte check for `VCRUNTIME140` and `MSVCP140`; its messages say six.
  4. `menu-runtime\`: the three files copied, their copies hashed and held to `menu_runtime.built.files`, then
     `runtime.json` written with `[IO.File]::WriteAllBytes` and read back equal.
  5. `licenses\`: the eight files copied; the two `mingw-w64-runtime-copyright.txt` compared as bytes; `$bundledTexts`
     gains the eight names, so step 5's check (each printed once by `lazymkvctl licenses`) covers them. The message
     "not the ten files" says the new count.
  6. `Get-ReleaseProblem` over the tree, then the zip.
  7. The assets: the two source archives; the message "not the eight assets" becomes ten.

  The header's lists and counts follow the code.
- [ ] **Step 4: Check with `grep` that it holds now.** Read every number in the header against the code.
- [ ] **Step 5: Commit** (`release: the zip holds the launcher and the menu runtime`).

### Task 5: The release workflow, and the smoke run's first question

**Files:**
- Modify: `.github/workflows/release.yml`, `packaging/release/smoke.ps1`
- Test: `crates/fake-tools/tests/scripts.rs` (textual)

**Interfaces:**
- Consumes: Tasks 1, 2 and 4.
- Produces: the artifact `lazymkv-release-dry-run` with eleven files.

- [ ] **Step 1: Write the failing test** `the_release_workflow_builds_the_launcher_first_and_alone`: in
  `release.yml`, `packaging/menu-launch/build.sh` stands before `cargo build --locked --release -p lazymkv-engine`;
  that line does not name `lazymkv-menu-launch`; `uses: ./.github/workflows/menu-runtime.yml` is there once and no
  `uses:` names `menu-launch.yml`; the package job needs both jobs; the `pull_request` paths hold
  `.github/workflows/menu-runtime.yml`; `gate.sh menu-runtime-hashes` stands before `assemble.ps1`. And
  `the_smoke_run_asks_the_shipped_launcher`: `smoke.ps1` holds `reason=usage`, `left_out=` and `64`, before the
  engine is started.
- [ ] **Step 2: Check with `grep` that both fail on today's files.**
- [ ] **Step 3: The workflow.**
  - A job `menu-runtime` that calls `menu-runtime.yml`; `package` needs `[ffmpeg, menu-runtime]`.
  - After the toolchain and before the five programs: the launcher by `build.sh` into
    `$RUNNER_TEMP/menu-launch`.
  - After FFmpeg's download, the same for `menu-runtime-windows-x64`: its `SHA256SUMS` with
    `sha256sum --check --strict`; its `inputs-sha256.txt` equal to `packaging/menu-runtime/inputs-digest.sh` computed
    here; `gate.sh menu-runtime-hashes` on the folder.
  - The gate's step reads three lines: `verified` passes, `unverified: …` is a `::warning::` that names the part, and
    anything else, or a count other than three, fails the job.
  - `assemble.ps1` with the two new folders. The header's sentences follow.
- [ ] **Step 4: The smoke run.** `lazymkv-menu-launch.exe` joins the programs that the tree must hold. After the tree's
  access list is read back and before the engine starts, `Invoke-Program` runs it with no argument (30 s): exit 64,
  one line on standard output that begins as MR4-R11 says, no `left_out=`, nothing on standard error. The line is
  printed.
- [ ] **Step 5: Check with `grep` that both hold now.** `bash -n` on every script the workflow calls.
- [ ] **Step 6: Commit** (`release workflow: the launcher and the menu runtime, gated and asked once`).

### Task 6: The maintainer's deploy script

**Files:**
- Modify: `scripts/engine-task.ps1`
- Test: `crates/fake-tools/tests/scripts.rs`

**Interfaces:**
- Consumes: `Get-ReleaseFiles` (Task 3).
- Produces: `$required` with six names, `$treeFiles` with 13 in the order `bin\` (six), `resources\` (three),
  `menu-runtime\` (four: `runtime.json`, the driver, the two archives).

- [ ] **Step 1: Change the tests first.** `the_task_script_requires_lazymkv_ocr` pins the six names and the 13 files,
  with libbluray's version taken from `packaging/tools.json`, so that a new libbluray fails here until the script
  follows. `the_tree_check_names_the_first_file_a_tree_lacks` makes `menu-runtime\java` too, and gains one line: a
  tree without `menu-runtime\runtime.json` gives `the release tree lacks menu-runtime\runtime.json`. New, on Windows:
  `the_task_scripts_tree_is_the_releases_without_its_licences` (`$treeFiles`, sorted, equals `Get-ReleaseFiles`
  without `licenses\`). New, textual: `the_task_script_checks_the_runtimes_folders_for_writers`.
- [ ] **Step 2: Check with `grep` that the textual ones fail on today's script.**
- [ ] **Step 3: Implement** MR4-R13. Every comment and message that counts ("five programs", "eight files") follows;
  `grep -n "five\|eight" scripts/engine-task.ps1` shows none that is wrong.
- [ ] **Step 4: Check with `grep` that the textual ones hold now.** The Windows ones run in CI (Task 9).
- [ ] **Step 5: Commit** (`engine-task: a release tree has thirteen files the engine uses`).

### Task 7: What the licence answers change

Only what the owner's answers to questions 4 and 5 ask for.

**Files:**
- Modify: `crates/ocr-models/src/lib.rs` (`ATTRIBUTION` and its test)
- Modify, on a yes to question 4: `packaging/tools.json`, `packaging/release/gate.sh`, `gate-selftest.sh`, its fixtures

**Interfaces:**
- Produces, on that yes: `mkvtoolnix.library_sources`, null until the work of its own fills it with a list of
  `{ "name", "url", "sha256" }`. `gate.sh publish` refuses while it is null or empty, after the three parts:
  `refused: the sources of the libraries inside mkvmerge.exe are not listed`. A missing key is a broken manifest
  (exit 2). The key is looked at only after the three parts passed, so that every other fixture still fails for its own
  reason. `gate.sh status` does not name it. On a no, there is no key and no refusal.

- [ ] **Step 1: Change the credit's test first:** `ATTRIBUTION` holds these lines, and no line names
  `huggingface.co`:

  ```text
  Ocrs models (https://github.com/robertknight/ocrs-models), trained on the HierText dataset by Google Research. Licensed under CC BY-SA 4.0.
  Source: https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx
  Source: https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx
  They keep their own licence: lazymkv's MIT licence does not cover them.
  ```

  The first is the project's own line, as one line. The two addresses are `DETECTION_URL` and `RECOGNITION_URL`, and
  the test compares them with those constants. The sentences that lazymkv embeds the two models and that
  `lazymkvctl export-models` writes them out unchanged stay. The sentence on synthetic data goes, in the text and in the
  test: only the Hugging Face page says it.
- [ ] **Step 2: Change the constant,** and check each line of the test against it by reading. CI runs the test, and
  those of `lazymkv-ctl`, which use the constant and follow.
- [ ] **Step 3: On a yes to question 4, the gate's cases first:** `verified.json` gains a list of one made-up source and
  still passes `publish`; `no-library-sources.json` (null) is refused with the sentence above, exit 1; the same with
  an empty list; a manifest without the key gives exit 2. Run `bash packaging/release/gate-selftest.sh`, see the first
  one fail, implement, and see all pass.
- [ ] **Step 4: Commit** (`licences: the owner's answers on the models and on mkvmerge's libraries`).

### Task 8: The four owed tries, as rows of the containment table

**Files:**
- Modify: `crates/menu-proof/src/probe.rs`, `rows.rs`, `judge.rs`, `win/files.rs`, `win/mod.rs`
- Test: the unit tests of `probe.rs`, `rows.rs` and `judge.rs` (every system); the tables in CI (Task 9)

**Interfaces:**
- Produces three words of the probe:
  - `make PATH KIND`: makes a file (the first three kinds) or a folder with the one file `f.txt` in it (the last two),
    with the whole access list given in the call that makes it. Windows asks a contained program for a right of the
    user's and one of the container's, so each list names both:

    | Kind | The list |
    |---|---|
    | `packages` | user: all; the container: all; `S-1-15-2-2` (all restricted packages): read |
    | `object` | user: all; the container: all, as an entry of the object kind |
    | `nolist` | no list at all (a null one) |
    | `deny` | user: listing denied; user: all; the container: all |
    | `ownerless` | user: listing denied; `S-1-3-4` (owner rights): read; user: only to add a file, pass through and read the attributes; the container: all |

  - `ownimage FROM PATH`: copies FROM's bytes into a new file whose list gives the user and the container every right,
    the right to run among them, then loads it as an image, as `loadlib` does. The uncontained control has no container:
    its list has the user's entry alone.
  - `clear PATH`: run by the user, not contained. It tries four ways in turn and prints which one worked: `x=plain`, an
    ordinary removal; `x=list`, the list set back to the inherited one, then a removal; `x=named`, `f.txt` deleted by
    its name, then the emptied folder; `x=raised`, the ownership taken with a raised program's privilege, then a
    removal. The last is tried only when the program is raised. When none works it prints the last code. A deny entry
    should end at `list`; `ownerless` takes away the right that `list` needs, so it should end at `named`. Neither was
    tried yet.
- Produces seven rows, 132 in all. The three `own.*` rows stand after `cap.deep_after` and before `broker.shell_late`,
  because a folder that stays ends every later launch in its work folder.

| Row | Step 2's point | Steps | Verdict |
|---|---|---|---|
| `leave.packages`, `leave.object`, `leave.nolist` | A-I1: what a program leaves can be open to a later one | contained `make`; then a contained `read` of it from another session | reported, with `+made=` as the `link.*` rows print it, so that a failed making does not look like a refusal |
| `load.own_image` | A-M2: a file the program made with the right to run it | contained `ownimage` of the probe; the same uncontained as the control | must be `refused`, the control `ok`; stopped with another code than 5 the row fails, and the code goes to the owner |
| `own.deny_folder` | A-M1: a plain deny entry | contained `make … deny`; then `clear` | passes when a user without raised rights can remove the folder (`plain`, `list`, `named`); fails on `raised` or on a refusal; the row prints the way and whether the launcher said `revoke=failed`, so that a list that did not bite is seen |
| `own.ownerless_folder` | B-I1's second form: the owner's own rights taken away | the same with `ownerless` | the same |
| `own.folders_after` | both: every later launch would fail | a contained read of `disc\a\a.txt` | `ok` |

- [ ] **Step 1: Write the failing tests.** `rows.rs`:
  `the_table_has_132_rows_117_judged_2_that_may_lack_a_control_and_13_reported` in place of the 125 one, and the test
  on the last ids. `probe.rs`: the three words parse, and refuse a missing or an unknown kind; `VERBS` has 46.
  `judge.rs`, with made-up raw lines: `clear` with `ok` and `x=plain`, `x=list` or `x=named` passes and shows the way;
  `x=raised` fails; a refused `clear` fails; a folder that was never made fails (the contained program must have run:
  `ran=1` or `program_rc`, since the launcher's own line may be `revoke=failed` there); `load.own_image` with `ok`
  fails; with the control refused it is `NOCONTROL`; the three `leave.*` rows report whatever they say. The pins that
  follow: `conduct.rs:1266`'s count of rows; `FRESH` (38 today, all in use: one more for each new launch), with
  `rows.rs`'s head comment and `conduct.rs:1445`.
- [ ] **Step 2: Run `cargo test -p lazymkv-menu-proof`; they fail.**
- [ ] **Step 3: Implement.** The user for the entries is read from the program's own token. `clear` is each folder row's
  own step, and `cleanup_dirs` names the folder once more. When `clear` fails on a machine whose table is not raised,
  the folder stays: `own.folders_after`, the run's own removal and the launcher's teardown fail too, and the folder
  needs raised rights by hand. The notes for step 5 say so beside the command that removes it.
- [ ] **Step 4: Run the tests and the Windows type-check; both pass:**
  `cargo check -p lazymkv-menu-proof --target x86_64-pc-windows-msvc --locked --offline`. The launcher's digest is
  unchanged by this task.
- [ ] **Step 5: Commit** (`menu proof: the four tries owed before a release, as rows`).

### Task 9: The first push, and the first package

- [ ] **Step 1: Stop S2 and S3.** Push, and open the draft pull request against `main` with a text that says what the
  step does, that it waits for step 3, and that both parts of `verified` are empty.
- [ ] **Step 2: When the owner says the runs ended,** read them: CI (the Windows job holds Task 3's and Task 6's
  Windows tests), Release (its two warnings, the gate's three lines, the launcher's line, `SMOKE-DONE status=ok`),
  Menu launcher (both tables, the seven new rows, the skipped rows still the 14 and the one), Menu runtime, FFmpeg.
  A red run is read to its cause before anything is changed.
- [ ] **Step 3: The four tries' first answers** are written into the notes with the runner's facts (its account is
  raised, so the folder rows' answers count only from the Windows machine). A new row that fails makes Menu launcher
  red. That is an answer and not a mistake to mend: it goes to the owner, with what the launcher would need, before
  anything else is built on it.
- [ ] **Step 4: Stop S4.** Download the artifact into the ledger's private folder and look at the tree once
  (Task 11's Step 3 is the full check).
- [ ] **Step 5: Fix what the runs showed,** each fix with its test, and ask for each further push.

### Task 10: What waits for step 3

**Starts when step 3 is on `main`.** `git fetch`, then merge `origin/main` into the branch.

**Files:**
- Modify: `packaging/release/smoke.ps1`, `crates/fake-tools/tests/menu_runtime.rs` (or the test file step 3 leaves
  for the reader), `crates/fake-tools/tests/scripts.rs`
- Create: `docs/menu-agent/runtime-step-4-release.md`
- Modify: the documents of the table below

**Interfaces:**
- Consumes: step 3's `parse_runtime_file(bytes: &[u8], file: &Path) -> Result<RuntimeFile, String>`; the self-test's
  rows `menu_runtime` and `menu_launcher` with their details. Read both in the merged code first: when a name or a
  sentence is another than MR4-R12 says, the code's stands, and the notes say so.

- [ ] **Step 1: Write the failing tests.** `the_menu_tool_reads_the_runtime_file_a_release_writes`:
  `parse_runtime_file` takes `packaging/release/fixtures/runtime.json` and gives the driver `menu-drive.exe`,
  libbluray `1.5.0` and the three names with their values. `the_smoke_run_reads_what_the_menu_rows_found`, textual:
  `smoke.ps1` holds the two details of MR4-R12 whole, and the engine's source holds their parts, `agent mode is off; `,
  `found, files unchanged` and `beside the engine`, which it joins.
- [ ] **Step 2: Check by reading and with `grep`.** The first should pass at once (it holds the two steps together from
  here on); the second fails on the script as it is.
- [ ] **Step 3: Implement MR4-R12.** The row's `path` is compared as a full path, ignoring case. When a row misses,
  the access lists of `menu-runtime\` and its files are printed with the tools'.
- [ ] **Step 4: The documents.**

  | Document | What changes |
  |---|---|
  | The phase 2 design, 11.4 and 15 | the sources' and the licence files' lists gain the runtime's; the sentence on the models' credit; the owner's answers, with their dates, at "One point is contested" and at items 21 and 22 |
  | The same, 11.5 | the tree, the release job's steps (six programs, the launcher built alone, the gate's three parts) |
  | The design, 8 and 15 | dated notes: what the launcher's digest covers and that the version is not in it; the tree's exact list; the four tries as rows |
  | `docs/phase2/engine.md` | the bullets on `gate.sh`, `release.yml`, `assemble.ps1`, `smoke.ps1`, `engine-task.ps1` |
  | `CONTRIBUTING.md` | "Build the release zip"; "Bundled tools and their pins": the third and fourth kind of pin, and that a change of the launcher's code or the driver's inputs asks for a check on the Windows machine |
  | `docs/menu-agent/agent-harness.md` | "the five programs of a release" |
  | `docs/menu-agent/runtime-step-2-launcher.md` | dated notes at the digest's value, at the table's count, and at the four tries |
  | `docs/menu-agent/runtime-step-4-release.md` | what was built, the owner's answers, MR4-R and MR4-E, the package's check with its counts, what the tries gave, what step 5 takes |

  Not here: the README, "The release's runtime" in `step-5-engine-step.md`, and the spec's "installed by hand", which
  are step 5's, when a package has made a map.
- [ ] **Step 5: Run the two bash self-tests; both pass.** CI runs the Rust tests (Task 11). Every fixed sentence of
  MR4-R2 and MR4-R11 is found in a document by `grep -F`.
- [ ] **Step 6: Commit** (`release: the smoke run reads what the self-test found; the step's documents`).

### Task 11: The final package, checked file by file

- [ ] **Step 1: Stop S5.** Push, and start Menu launcher on the branch (`gh workflow run menu-launch.yml --ref
  <branch>`). Read CI, Release and that run as in Task 9.
- [ ] **Step 2: Stop S6.** Download `lazymkv-release-dry-run` and `menu-launch-tables` from the runs of the head
  commit.
- [ ] **Step 3: Check the package on the development machine.** Each line's outcome goes into the notes:
  1. `SHA256SUMS` over the eleven files.
  2. The zip's listing equals the list of 31, no more and no less, under one folder.
  3. `runtime.json` equals the text made from the manifest's three values; the three files in the zip have those
     values. So has the `built` record.
  4. The three tools in `resources\`: the two FFmpeg values of the manifest, and mkvmerge's from the pinned archive.
  5. The six programs: `lazymkv-menu-launch.exe` holds no `left_out=` word of a test build; the run's log shows the
     launcher built alone, and its digest equals `packaging/menu-launch/inputs-digest.sh` on the commit.
  6. The licence files, each read: libbluray's licence is the LGPL 2.1; the notice names libbluray, libudfread, ASM,
     FreeType with its sentence, zlib, the two runtimes, and where the sources are; `SOURCES.txt`'s lines equal the
     attached archives.
  7. The notices of the notice file against the design's part 9 table, row by row.
  8. Nothing private in the text files: no path of a machine, no account.
- [ ] **Step 4: Commit the notes** (`docs: step 4's package, checked file by file`).

### Task 12: The review, and the hand-over

- [ ] **Step 1: One review of the whole branch** by a fresh reviewer (Opus), given the design's parts, this plan and
  the diff, asked for: a way to publish an unproven part; a file that ships and is not listed, or the reverse; a
  licence duty of part 9 not met; a claim in a document that the code does not hold.
- [ ] **Step 2: Fix, each with its test.** Rulings made on the way are MR4-E1 onwards, in the notes.
- [ ] **Step 3: Stop S7:** the push, the pull request's final text, marking it ready. The merge is the owner's.
- [ ] **Step 4: Remove the downloaded packages and this worktree's `target` folder** from the development machine once
  the notes hold what they gave.

**What step 5 takes from this one:**

- A package. No Release run starts by itself on `main`: either one is started by hand there, asked by name, or the pull
  request's last package is taken when its tree equals `main`'s. CI keeps a package for 14 days. With it, from a Menu
  launcher run of the same tree, `menu-launch-windows-x64`, which holds the probe, the table and the test builds.
- The owed proof, before the engine is started from the package: both tables, with the seven new rows, in the two
  folders; the first disc's replays; with the launcher and the driver out of the package.
- Then both parts of `verified` in the manifest, in the forms of MR4-R1, by a commit of its own. That commit moves
  neither digest.
- The README, the spec's row, "The release's runtime". The README's sentence on what the release bundles names
  mkvmerge and FFmpeg only.
- Not step 5's, but before release 0.1's tag: the sources and licence texts of `mkvmerge.exe`'s libraries (question 4),
  a piece of work with its own plan.
- For the tag itself: `gate.sh publish` refuses `0.0.0`, and by question 1 the version's change voids nothing.

## Self-review

- **The design's step 4, item by item:** `menu-runtime\` and the runtime file (Tasks 3, 4); the licence files and the
  sources' list (Task 4, MR4-R9, R10); the smoke run (Tasks 5, 10); the gate's two parts of `verified` (Task 2);
  `release.yml` (Task 5); `assemble.ps1`'s two lists (Task 4); `engine-task.ps1`'s two lists (Task 6); `gate.sh` and
  `tools.json` (Task 2); the dry-run package checked file by file (Task 11).
- **What the earlier steps left to this one:** the digest's key and check (Task 2); the launcher built alone, with
  the refused variables (Task 1); the artifact name met twice (MR4-R6); only `--test program` in a test build (this
  step runs none); the names deleted from the manifest (Task 2); the four tries (Task 8); the proof owed again
  (question 2); the smoke run's rows (Task 10); which copyright file covers the compiler's support library (MR4-R9).
- **Not in this step:** a new libbluray or FreeType, the ASM version in the notice's fixed text (for the plan of that
  change), actions pinned by hash, the launcher's known limits, code signing, the installer.
