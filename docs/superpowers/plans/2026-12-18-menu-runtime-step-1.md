# Menu Runtime Step 1: The Driver and the Java Archives, Built in CI — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** CI builds the menu runtime's driver, `menu-drive.exe`, and libbluray's two Java archives from pinned
sources, twice, byte-identical, with their licence files, and keeps them as a workflow artifact. Nothing reaches a
release in this step.

**Architecture:** A second build of the FFmpeg kind. A new block in `packaging/tools.json` pins libbluray 1.5.0,
FreeType 2.15.0, the runner and its apt packages. `packaging/menu-runtime/build.sh` is the authority for every
option. A workflow of its own builds twice in one fixed folder, compares the two results, holds the three shipped
files to the manifest through `packaging/release/gate.sh`, uploads the first build, and starts the driver once on a
Windows runner with no disc and no Java. The driver's source moves from the trial's unpublished branch into
`packaging/menu-runtime/` with its code unchanged; only comments change.

**Tech Stack:** bash and jq, meson and ninja, the mingw-w64 cross-compiler the FFmpeg job pins, OpenJDK 17 and Ant
(on the runner only), one Java source file run by that JDK, GitHub Actions. No Rust code, no new crate, no change to
`Cargo.lock`.

**Spec:** `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"), parts 7, 8, 9, 14, 15
(step 1), 18 and 19. The model this step follows: `packaging/tools.json`, `packaging/ffmpeg/build.sh`,
`packaging/ffmpeg/inputs-digest.sh`, `packaging/release/gate.sh`, `packaging/release/gate-selftest.sh`,
`.github/workflows/ffmpeg.yml`, and the phase 2 design
(`docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`), K4 and part 11. "The trial" is agent mode's Windows
step; its code is on a local branch that was never published, frozen at commit `e2572dc`, and is read with
`git show e2572dc:<path>`. That branch is never checked out here and never pushed.

## Eight questions for the owner

The plan goes ahead on the recommended answer of each; an answer in review changes it. Questions 1 and 2 are the two
stops the design sets before anything is built, so each needs its own yes. Every push, pull request and download
is still asked by name at its own stop (Tasks 7 to 10).

**The owner's answers, 2026-12-18:** "Yes, as recommended", to all eight. That holds the yes to question 1 (the
driver's source becomes public) and to question 2 (the runner's packages), so both stops of Task 0 are passed.

1. **May the driver's C source become public?** Three files, 1,245 lines: the driver (1,063), the prep code (170)
   and its header (12). All three were read whole for this plan: they hold no disc title, no person's name, no
   host, share or user name, and no agent program or model name. What does change is listed in MR1-R2: comments
   that point at the trial's files and at rulings the public repository does not hold.
   - **Recommended: yes.** libbluray's licence asks for it (the design, part 9), and the code is what 317 of 317
     entries were replayed with.
   - No means the driver cannot ship, and this step and the four after it stop.
2. **May the runner install these packages?** On the hosted Linux runner only, never on a machine of yours. The
   four cross-compiler packages are the ones the FFmpeg job pins, at the same versions. New, all from Ubuntu
   24.04's own archive: `meson=1.3.2-1ubuntu1`, `ninja-build=1.11.1-2`, `pkg-config=1.8.1-2build1` and
   `pkgconf-bin=1.8.1-2build1` (the runner image already lists `pkg-config` at this version, and the second is
   the package that holds its program),
   `openjdk-17-jdk-headless=17.0.11+9-1` with `openjdk-17-jre-headless=17.0.11+9-1` (the same version, which the
   first depends on), and `ant=1.10.14-1`. Versions read from Launchpad on 2026-12-18.
   - **Recommended: yes.**
3. **Which version of the Java compiler is pinned?** OpenJDK 17 is the major that built the trial's archives, and it
   writes class files of the same form (for Java 7, which Java 8 loads).
   - **Recommended: Ubuntu 24.04's release version, `17.0.11+9-1`.** A release version stays in Ubuntu's index for
     the life of 24.04, so the pin keeps working. The compiler only compiles libbluray's own source on the runner;
     it never runs on a user's machine.
   - The other answer, today's update `17.0.21.1+2-1~24.04.1`, is replaced about every three months. Each time, the
     build fails until the pin moves, and a moved pin empties `verified`, which needs the check on the Windows
     machine again (RD-28).
4. **May the two Java archives be repacked after libbluray's build?** libbluray's build makes them with Ant, which
   writes the build's time into every entry and takes the entries in whatever order the folder gives. libbluray is
   built unchanged (RD-18), so its build file cannot be told otherwise.
   - **Recommended: yes, by one small Java program of lazymkv's, run on the pinned compiler's own Java.** The same
     entries, byte for byte, in a fixed order with a fixed date, stored without compression. The program checks
     that every entry's bytes are unchanged. Cost: the archives are about 1.5 MiB on disk in place of 0.9 MiB
     (the release's zip compresses them again), and their bytes can never equal the trial's (they could not
     anyway: the trial's hold the trial's build time).
   - The other answers: a patch to libbluray's build file (against RD-18), or archives that are not held to byte
     identity (against K4).
5. **FreeType's four other notices: collected, or built out?** FreeType's `LICENSE.TXT` names four parts under
   other permissive licences: the BDF and PCF font drivers, a hash table, and tables taken from HarfBuzz. Its own
   copy of zlib is a fifth.
   - **Recommended: collect them into one file, `freetype-other-notices.txt`, and build FreeType with all its
     default modules, as the trial did.**
   - The other answer builds FreeType without those modules, by a patch to its module list. That FreeType was
     never run with a disc.
6. **May CI start the driver once on a Windows runner?** With no argument: the driver runs its three preparations,
   prints its usage line and ends. No Java is started and no disc's code is read. It shows that the program
   starts on Windows at all with the runner's C runtime, weeks before step 2 puts it on the Windows machine.
   - **Recommended: yes.** RD-17 says CI plays no menu; this plays none.
7. **How much does the release gate learn in this step?**
   - **Recommended: one check, the three built files against the manifest.** `gate.sh publish` is not changed:
     it starts asking for the runtime's `verified` in step 4, when a release holds the runtime. Until then a
     release has no runtime to refuse.
   - The other answer teaches `publish` now. Then no release could be published before steps 2 to 5 are done,
     though it would not hold the runtime.
8. **How is this plan built?** Subagent-driven (a fresh implementer and a fresh reviewer for each task, then a
   whole-branch review) or native (one session builds all of it, one review at the end).
   - **Recommended: subagent-driven.** Eleven tasks, and the build script's first real run is in CI, so a mistake
     found late costs a push each.

## What was read for this plan

Each fact with where it was read, on 2026-12-18. Nothing below is from memory.

| Fact | Read in |
|---|---|
| The driver prints `menu_drive start: ...` as its first log line, and lazymkv's menu tool looks for those words | the trial's `menu/menu_drive.c`; `crates/tools/src/menu_run/shown.rs` on main |
| The driver's Windows message code needs a `/` in the file name libbluray compiles into its messages | the trial's `menu/menu_drive.c`, the block "Windows: the file part of a library message" |
| The driver uses POSIX threads (`pthread.h`, `__thread`) | the same file |
| The trial's driver: 3,226,493 bytes, not stripped, GCC 16.2.0 with the POSIX thread model, the newer C runtime (it imports `api-ms-win-crt-*.dll`), and besides those only `ADVAPI32.dll`, `GDI32.dll`, `KERNEL32.dll`, `SHELL32.dll`, `USER32.dll` | `objdump -p` on the trial's private copy |
| The trial's libbluray `config.h` defines exactly `HAVE_DIRENT_H`, `HAVE_FT2`, `HAVE_LIBUDFREAD`, `HAVE_STRINGS_H`, `HAVE_SYS_TIME_H`, `JAVA_ARCH "amd64"`, `JDK_HOME ""`, `VERSION "1.5.0"` | the trial's private build folder |
| The trial's Windows build did not build the Java part (`-Dbdj_jar=disabled`); its two archives were built on the development machine with Java 17.0.21 and Ant 1.10.18, class files of version 51, 856 and 44 entries, 1,345,946 and 149,641 bytes uncompressed | the trial's `win/build.sh`; the archives' manifests and entries |
| The trial's archives: `493a409ec7e833c564bc4093b3d8fc5e611e6bd50299ed6cc7091e8ca69c7867` and `f1e8acd2523e9bb33e5cc97bcffc8ab63260e79d7e651d10170276cec611aa25` | the trial's private copies |
| libbluray 1.5.0's build: the options below; the Java part is one Ant target; the class-file version follows the compiler (18 and later: 1.8; 12 to 17: 1.7; 9 to 11: 1.6; 8: 1.4 and 1.5); the default build type is `debugoptimized` at optimisation 3; on Windows it links `ssp` and `gdi32` | `meson.build`, `meson_options.txt`, `src/libbluray/bdj/meson.build`, `src/libbluray/bdj/build.xml` of the trial's copy of the source |
| The trial's copy of libbluray's source is an unpacked tree of 951 files, not the archive | the trial's private copy |
| FreeType 2.15.0's options: `brotli`, `bzip2`, `harfbuzz`, `mmap`, `png`, `tests`, `zlib`, `hvf`, `error_strings`; its notices | `meson_options.txt` and `LICENSE.TXT` in the trial's copy of the archive |
| Ubuntu 24.04 package versions, by pocket | Launchpad's API, `getPublishedBinaries` for the amd64 series |
| The runner image (version 20261129.29.1) holds Java 8, 11, 17 (the default), 21 and 25, Ant 1.10.14, Ninja 1.13.2 outside apt, `pkg-config 1.8.1-2build1`, and no meson | the image's own list in `actions/runner-images` |
| VideoLAN's checksum file for `libbluray-1.5.0.tar.xz` gives `f676408e91a5d321abf8b8d4dfdae36205c297dab5c54c3ec519639025f474a2`; the archive is 473,072 bytes | `download.videolan.org/pub/videolan/libbluray/1.5.0/` |
| `freetype-2.15.0.tar.xz` is listed at Savannah and at SourceForge; SourceForge's page gives the SHA-256 `93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5`, which is the trial's copy's | the two download pages; `shasum` on the trial's copy |
| meson takes the Java compiler from the machine file's entry `java`, else `javac` on `PATH` | `mesonbuild/compilers/detect.py` of meson 1.12.1 on the development machine; the runner's meson is 1.3.2, so Task 7 confirms it |

## This plan's rulings (MR1-R1 to MR1-R17)

Each is the plan's own call unless a question above asks it. None is the owner's until the owner says so.

- **MR1-R1 (what moves).** Three files move into `packaging/menu-runtime/`: the trial's `menu/menu_drive.c` as
  `menu-drive.c`, `win/jvmprep.c` as `jvmprep.c`, `win/jvmprep.h` as `jvmprep.h`. Their code does not change by one
  token: with comments removed, each file equals the trial's (Task 1 proves it). So the program still prints
  `menu_drive` in its usage line and its first log line, which the menu tool reads.
- **MR1-R2 (what is taken out).** Only comments, and all of these: the driver's header, which names the trial's
  earlier programs (`bdj_drive2`, `bdj_drive.c`); every path under `experiments/menu-spike/`; the words "the Mac"
  and "the Mac's"; the trial plan's ruling and task numbers (`T4-3`, `WT-8`, "Task 5"); the trial's host program
  `jvmhost.exe`; the example path `../../../src/libbluray-1.5.0/...`, which becomes this build's
  `../libbluray-1.5.0/...`. In their place the comments say what the code does and point at the design and at
  `packaging/menu-runtime/build.sh`.
- **MR1-R3 (what does not move).** The trial's launcher, its probe, its two tables, its Java host program, its
  clip maker and its test class stay on the local branch (RD-21). Step 2 writes its own.
- **MR1-R4 (the manifest block).** Its key is `menu_runtime`. `built.files` uses the names the v2 runtime file
  uses (the design, part 7), so step 4 can copy the three values into `runtime.json`.
- **MR1-R5 (one compiler pin, not two).** The four cross-compiler pins are written in both blocks, and the
  self-test fails when the two blocks disagree on any of them.
- **MR1-R6 (one build of libbluray).** The Java part is built in the same cross setup as the library
  (`-Dbdj_jar=enabled`), by libbluray's own Ant target, with the pinned compiler named in the cross file.
- **MR1-R7 (the repack).** Question 4. The date is the build's `SOURCE_DATE_EPOCH`.
- **MR1-R8 (threads).** The pinned compiler is the variant with Windows' own thread model, which does not link a
  POSIX thread library by itself. The driver is linked with `-lpthread`, which `-static` resolves to the static
  winpthreads library of the pinned `mingw-w64-x86-64-dev`. The trial's compiler linked the same library by
  itself (its link line names no thread library, and its driver imports none). Task 5 checks that the mingw-w64
  copyright file, which the release ships already, names that library.
- **MR1-R9 (what is held fixed).** The build folder is always `/tmp/lazymkv-menu-runtime`, removed first; the
  driver's three source files are copied into it and compiled there, so no path of the checkout reaches a
  program; `SOURCE_DATE_EPOCH` is the modification time of `ChangeLog` in libbluray's archive; the link has
  `-Wl,--no-insert-timestamp` and `-s`; `LC_ALL=C`, `TZ=UTC`, `umask 022`.
- **MR1-R10 (the build type).** libbluray is built with `--buildtype release`. The trial took libbluray's default,
  `debugoptimized`. Both compile at optimisation 3 with assertions on; the difference is debug information, which
  `-s` removes anyway.
- **MR1-R11 (nothing else is fetched).** Both meson setups get `--wrap-mode nodownload`, and libudfread comes from
  libbluray's archive (`--force-fallback-for=libudfread`). pkg-config sees only the build's own prefix.
- **MR1-R12 (the pinned tools are the ones used).** The script calls `/usr/bin/meson`, `/usr/bin/ninja`,
  `/usr/bin/ant` and `/usr/bin/pkg-config` by path, sets `NINJA=/usr/bin/ninja`, and sets `JAVA_HOME` and the front
  of `PATH` to `/usr/lib/jvm/java-17-openjdk-amd64`. It then checks that each archive's manifest says
  `Created-By: 17.0.11`, so an archive made by the image's own Java fails the build.
- **MR1-R13 (the inputs' digest).** The SHA-256 of the line
  `jq -cS '[.menu_runtime.libbluray, .menu_runtime.freetype, .menu_runtime.runner, .menu_runtime.apt]'` prints,
  followed by the bytes of `build.sh`, `RepackJar.java`, `menu-drive.c`, `jvmprep.c` and `jvmprep.h`, in that
  order. A change to any pin, to the script, to the repack program or to the driver's code moves it.
- **MR1-R14 (the gate).** Question 7.
- **MR1-R15 (the two builds are compared whole).** Every file of the two out folders must be equal, the settings
  file included, since step 4 ships it.
- **MR1-R16 (the smoke run).** Question 6.
- **MR1-R17 (the notes).** This step's results go into a new file, `docs/menu-agent/runtime-step-1-build.md`.
  No other document changes: the design's part 17 gives each amendment to the step that builds the thing, and
  step 1 puts nothing into a release.

## Global Constraints

- The repository is public: no disc title, person's name, host, share or user name, and no agent program or
  model name, in any committed file, commit message or pull request text.
- The trial's private folder on the development machine is read only and is never listed plainly. The trial's
  local branch is read with `git show` only, never checked out, never pushed.
- Every push, pull request and download is asked of the owner by name, each time. Nothing is done on the Windows
  machine in this step.
- Commits are signed, by the owner's identity alone, with no line that credits an agent.
- libbluray 1.5.0, source archive SHA-256 `f676408e91a5d321abf8b8d4dfdae36205c297dab5c54c3ec519639025f474a2`.
  FreeType 2.15.0, source archive SHA-256 `93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5`.
- The runner is the fixed label `ubuntu-24.04`, never `ubuntu-latest`.
- FreeType: static, its own zlib, nothing else. libbluray: static, its own libudfread, with FreeType, without
  libxml2 and fontconfig, tools, developer tools and examples off, built unchanged (RD-18).
- Twice, byte-identical, or nothing is kept (K4). If the Java archives cannot be made byte-identical, the step
  stops and the owner is asked.
- No disc's code runs in CI and no made-up disc is built (RD-17). Java 8 is never shipped (RR-1).
- `packaging/**` is LF on every checkout (`.gitattributes`), so the digest is the same on every system.
- No Mermaid diagram.

## Review Focus

The failure modes the design implies and no task's own tests would otherwise meet, most likely first. Each has its
check in the task named.

1. **A static link that is not.** The driver imports a library that is not Windows' own
   (`libwinpthread-1.dll`, `libgcc_s_seh-1.dll`, `libssp-0.dll`) and does not start on a user's machine. Check:
   Task 5's import list, and Task 6's smoke run.
2. **Something unpinned gets in.** meson downloads a dependency, or the image's own Java builds the archives.
   Check: Task 5's `--wrap-mode nodownload`, the `Created-By` line, the exact list of `config.h`.
3. **The runner image moves under the pins.** A pinned version leaves the index, or the image holds a newer
   package and apt refuses to go back. Check: Task 5 prints `apt-cache policy` for every pin first and fails with
   the package's name; the pin is never loosened without the owner.
4. **Archives equal on one machine and different on the next.** The order in which a folder lists its files
   differs between machines and could reach the compiler. Check: Task 8's run, on another machine, must give the
   recorded hashes, and the per-entry lists show which class differs.
5. **The message path loses its `/`.** The driver's Windows code tells libbluray's own messages from a disc's by
   the `/` in the file name compiled into them. Check: Task 5 looks for `/src/libbluray/bluray.c` in the driver.

## File structure

| File | What it is |
|---|---|
| `packaging/menu-runtime/menu-drive.c` | the driver (create, from the trial) |
| `packaging/menu-runtime/jvmprep.c`, `jvmprep.h` | the prep code (create, from the trial) |
| `packaging/menu-runtime/build.sh` | the build, the authority for every option (create) |
| `packaging/menu-runtime/RepackJar.java` | repacks one Java archive (create) |
| `packaging/menu-runtime/inputs-digest.sh` | prints the digest of MR1-R13 (create) |
| `packaging/menu-runtime/selftest.sh` | the tests that need no cross-compiler (create) |
| `packaging/tools.json` | the new block `menu_runtime` (modify) |
| `packaging/release/gate.sh` | the new check `menu-runtime-hashes` (modify) |
| `packaging/release/gate-selftest.sh`, `packaging/release/fixtures/menu-*.json` | its cases (modify, create) |
| `.github/workflows/menu-runtime.yml` | the build job and the smoke job (create) |
| `docs/menu-agent/runtime-step-1-build.md` | this step's notes (create) |

Not touched: `packaging/ffmpeg/`, `packaging/release/assemble.ps1`, `.github/workflows/release.yml`,
`.github/workflows/ffmpeg.yml`, every crate, `Cargo.lock`.

---

### Task 0: The two stops (the owner's)

Nothing is written before both are answered.

- [x] **Step 1:** The owner's yes to question 1, the driver's source becoming public. Given 2026-12-18.
- [x] **Step 2:** The owner's yes to question 2, the list of the runner's packages. Given 2026-12-18.

### Task 1: The driver's source moves

**Files:**
- Create: `packaging/menu-runtime/menu-drive.c`, `packaging/menu-runtime/jvmprep.c`,
  `packaging/menu-runtime/jvmprep.h`

**Interfaces:**
- Consumes: `git show e2572dc:experiments/menu-spike/menu/menu_drive.c`, `.../win/jvmprep.c`, `.../win/jvmprep.h`.
- Produces: the three files, which Task 3's digest and Task 5's build read by these names. `menu-drive.c` includes
  `"jvmprep.h"`; `int jvmprep(FILE *out)` is unchanged.

- [ ] **Step 1: Write the check that must pass at the end, and see it fail.** A script in the scratch folder, not
  committed. For each of the three pairs it writes the trial's file with `git show`, and compares

  ```bash
  diff <(x86_64-w64-mingw32-gcc -fpreprocessed -dD -E -P -x c "$old") \
       <(x86_64-w64-mingw32-gcc -fpreprocessed -dD -E -P -x c "$new")
  ```

  (`-fpreprocessed -E` removes comments and expands nothing; the development machine has this compiler). Then it
  requires that

  ```bash
  grep -nE 'experiments/|menu-spike|bdj_drive|jvmhost|the Mac|Task [0-9]|T4-[0-9]|WT-[0-9]|\.\./\.\./\.\./src' \
    packaging/menu-runtime/*.c packaging/menu-runtime/*.h
  ```

  prints nothing. Run it: it fails, since the files are not there.
- [ ] **Step 2: Copy the three files under their new names**, byte for byte. Run the check: the three `diff`s
  pass, the `grep` fails on the comments of MR1-R2.
- [ ] **Step 3: Rewrite the comments of MR1-R2, and nothing else.** The driver's header says what the program is
  (lazymkv's menu driver: plays a Blu-ray's Java menu headlessly through libbluray from a key script, writes a log
  and pictures), its usage and options as they are, that it is MIT and is linked statically with libbluray under
  the LGPL, and that `packaging/menu-runtime/build.sh` builds it. The comment on the Windows block names that
  script. The comment on the message path gives `../libbluray-1.5.0/src/libbluray/bluray.c` as the example.
  `jvmprep.c` and `jvmprep.h` point at the design's part 10 ("The preparations are a standing cost") in place of
  the trial's ruling, and say "the driver" where they named the trial's host program.
- [ ] **Step 4: Run the check.** Expected: three empty `diff`s, an empty `grep`.
- [ ] **Step 5: Commit.** `packaging: the menu driver's source`. The check's output goes into the task's report.

### Task 2: The manifest block

**Files:**
- Modify: `packaging/tools.json` (a new top-level key after `ffmpeg`)
- Create: `packaging/menu-runtime/selftest.sh`

**Interfaces:**
- Produces: the block below, read by Tasks 3, 5 and 6 with jq; and `selftest.sh`, which Tasks 3 and 4 extend. It
  prints `menu-runtime self-test: N passed` and exits 0, or names the first failing case and exits 1.

The block, exactly:

```json
"menu_runtime": {
  "libbluray": { "version": "1.5.0",
                 "url": "https://download.videolan.org/pub/videolan/libbluray/1.5.0/libbluray-1.5.0.tar.xz",
                 "sha256": "f676408e91a5d321abf8b8d4dfdae36205c297dab5c54c3ec519639025f474a2" },
  "freetype": { "version": "2.15.0",
                "url": "https://download.savannah.gnu.org/releases/freetype/freetype-2.15.0.tar.xz",
                "sha256": "93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5" },
  "runner": "ubuntu-24.04",
  "apt": ["gcc-mingw-w64-x86-64-win32=13.2.0-6ubuntu1+26.1",
          "binutils-mingw-w64-x86-64=2.41.90.20240122-1ubuntu1+11.4",
          "mingw-w64-x86-64-dev=11.0.1-3build1", "mingw-w64-common=11.0.1-3build1",
          "meson=1.3.2-1ubuntu1", "ninja-build=1.11.1-2",
          "pkg-config=1.8.1-2build1", "pkgconf-bin=1.8.1-2build1",
          "openjdk-17-jdk-headless=17.0.11+9-1", "openjdk-17-jre-headless=17.0.11+9-1",
          "ant=1.10.14-1"],
  "built": { "files": { "menu-drive.exe": null,
                        "java/libbluray-j2se-1.5.0.jar": null,
                        "java/libbluray-awt-j2se-1.5.0.jar": null },
             "verified": null }
}
```

`verified` stays `null` in this step; what it holds is step 4's to settle.

- [ ] **Step 1: Write `selftest.sh` with the block's cases, and see them fail.** The cases, each one jq call over
  `packaging/tools.json` (or the file `MANIFEST` names):
  - `libbluray.url` ends with `libbluray-<libbluray.version>.tar.xz`, `freetype.url` with
    `freetype-<freetype.version>.tar.xz`; both `sha256` are 64 lower-case hex digits;
  - `runner` is `ubuntu-24.04`; every `apt` entry has the form `name=version`, and no name is listed twice;
  - each of `gcc-mingw-w64-x86-64-win32`, `binutils-mingw-w64-x86-64`, `mingw-w64-x86-64-dev` and
    `mingw-w64-common` is in `.menu_runtime.apt` with exactly the string `.ffmpeg.apt` has (MR1-R5);
  - the two `openjdk-17-*` entries have the same version;
  - `built.files` has exactly the three keys `menu-drive.exe`, `java/libbluray-j2se-<version>.jar` and
    `java/libbluray-awt-j2se-<version>.jar`, each `null` or 64 lower-case hex digits, and all three `null` or none.
- [ ] **Step 2: Run `bash packaging/menu-runtime/selftest.sh`.** Expected: it fails at the first case, since the
  manifest has no `menu_runtime`.
- [ ] **Step 3: Add the block.**
- [ ] **Step 4: Run the self-test, and FFmpeg's gate.** Expected: `menu-runtime self-test: 5 passed`;
  `bash packaging/release/gate-selftest.sh` still prints `gate self-test: 17 passed`;
  `bash packaging/release/gate.sh status` still prints `verified` (the FFmpeg digest does not read the new block).
- [ ] **Step 5: Commit.** `packaging: the menu runtime's pins`.

### Task 3: The inputs' digest

**Files:**
- Create: `packaging/menu-runtime/inputs-digest.sh`
- Modify: `packaging/menu-runtime/selftest.sh`

**Interfaces:**
- Consumes: the block of Task 2; the three files of Task 1; `build.sh` and `RepackJar.java`, which do not exist
  yet. Until Tasks 4 and 5 are done the script fails with `the file <path> is not a file`, as it must.
- Produces: `bash packaging/menu-runtime/inputs-digest.sh` prints 64 lower-case hex digits and a newline. `MANIFEST`
  names the manifest (default `packaging/tools.json`); `SOURCES` names the folder of the five files (default the
  script's own folder), which exists for the tests. Exit 0, 1 on any failure with what failed on stderr, 2 on a
  usage error. The digest is MR1-R13's, built as `packaging/ffmpeg/inputs-digest.sh` builds its own: jq's line
  through `tr -d '\r'`, its newline put back, then the files' bytes, through `sha256sum` or `shasum -a 256`.

- [ ] **Step 1: Add the cases to `selftest.sh`, and see them fail.** The self-test makes a temporary folder with
  five made-up files of those names and a copy of the manifest, and requires: two runs print the same 64 hex
  digits; one byte appended to each of the five files in turn changes the digest each time; a changed
  `menu_runtime.apt` entry changes it; a changed `menu_runtime.built.files` value does not; a changed
  `ffmpeg.version` does not; a missing file exits 1 and names it; a manifest without `menu_runtime.freetype` exits
  1.
- [ ] **Step 2: Run the self-test.** Expected: it fails, `inputs-digest.sh` is missing.
- [ ] **Step 3: Write `inputs-digest.sh`** to the interface above.
- [ ] **Step 4: Run the self-test.** Expected: `menu-runtime self-test: 12 passed`.
- [ ] **Step 5: Commit.** `packaging: the menu runtime's inputs digest`.

### Task 4: The repack program

**Files:**
- Create: `packaging/menu-runtime/RepackJar.java`
- Modify: `packaging/menu-runtime/selftest.sh`

**Interfaces:**
- Produces: `"$JAVA_HOME/bin/java" packaging/menu-runtime/RepackJar.java <in.jar> <out.jar> <epoch seconds>`,
  one class with a `main`, no package, standard library only, source that Java 11 and later run as a file. It
  prints `repacked <n> entries` and exits 0. It exits 1 with one line on stderr, and leaves no `<out.jar>`, when:
  the argument count is not three; `<out.jar>` exists; `<in.jar>` has no `META-INF/MANIFEST.MF`; a name is there
  twice; a name holds a character outside `0x20` to `0x7e`; or the written archive, read back, does not have the
  same names with the same bytes as `<in.jar>`.

What it writes, so that the bytes depend on the entries and the date alone:
- entries in this order: `META-INF/` if the input has it, `META-INF/MANIFEST.MF`, then every other name sorted by
  `String.compareTo`;
- each entry stored (`ZipEntry.STORED`) with its size, compressed size and CRC-32 set before it is written, its
  time set with `setTimeLocal(LocalDateTime.ofEpochSecond(epoch, 0, ZoneOffset.UTC))`, no extra field, no comment;
  a folder's entry has size 0;
- no archive comment.

- [ ] **Step 1: Add the cases to `selftest.sh`, and see them fail.** They need `JAVA_HOME` to name a Java of 11 or
  later with `jar`; without one the self-test fails and says so. From one temporary folder with a manifest and
  three small files in two folders, it makes two archives with `jar`, the second after `touch`ing every file to
  another time and with the files named in another order. It requires:
  - repacked with the same date, the two results are equal (`cmp`);
  - repacked with a date two seconds later, they differ;
  - the result's names, as `unzip -Z1` lists them, are `META-INF/`, `META-INF/MANIFEST.MF`, then the rest sorted;
  - every file's bytes in the result equal the folder's (`unzip -p` against the file);
  - an archive made with `jar --no-manifest` is refused, exit 1, no output file;
  - an existing output file is refused, exit 1, and is left as it was.
- [ ] **Step 2: Run the self-test.** Expected: it fails, `RepackJar.java` is missing.
- [ ] **Step 3: Write `RepackJar.java`** to the interface above.
- [ ] **Step 4: Run the self-test** with `JAVA_HOME` set to a Java 17. Expected:
  `menu-runtime self-test: 18 passed`.
- [ ] **Step 5: Commit.** `packaging: repack a Java archive reproducibly`.

### Task 5: The build script

**Files:**
- Create: `packaging/menu-runtime/build.sh`

**Interfaces:**
- Consumes: the block of Task 2; the sources of Task 1; `inputs-digest.sh`; `RepackJar.java`.
- Produces: `bash packaging/menu-runtime/build.sh <out dir>`. `<out dir>` must not exist or be empty. It ends with
  exactly these files in it, which Task 6 compares, hashes and uploads:

  | File | From |
  |---|---|
  | `menu-drive.exe` | the driver |
  | `java/libbluray-j2se-1.5.0.jar`, `java/libbluray-awt-j2se-1.5.0.jar` | libbluray's Java part, repacked |
  | `java-entries.txt` | one line an entry of both archives, `<sha256>  <archive>!<entry>`, in the archives' order |
  | `libbluray-COPYING.txt` | `COPYING` of libbluray's archive |
  | `asm-LICENSE.txt` | `contrib/asm/LICENSE.txt` of libbluray's archive |
  | `freetype-LICENSE.TXT`, `freetype-FTL.TXT` | `LICENSE.TXT` and `docs/FTL.TXT` of FreeType's archive |
  | `freetype-other-notices.txt` | collected from FreeType's archive, below |
  | `mingw-w64-runtime-copyright.txt` | `/usr/share/doc/mingw-w64-common/copyright`, as the FFmpeg build takes it |
  | `gcc-runtime-copyright.txt` | the cross-compiler package's own copyright file, below |
  | `menu-runtime-notice.txt` | the text below |
  | `menu-runtime-build-settings.txt` | below |
  | `inputs-sha256.txt` | `inputs-digest.sh`'s line |

The script has no test it can run off the runner: it refuses any system but the manifest's, as FFmpeg's does. Its
tests are its own checks, each of which ends the build with one line `build.sh: <what is wrong>`, and Task 7's run.
The script follows `packaging/ffmpeg/build.sh` in form: `set -euo pipefail`, `fail()`, `pin()`, the out folder
made absolute, outside the build folder and empty, the runner check, the apt install and its version check,
`fetch <url> <sha256> <file>` before anything is unpacked.

- [ ] **Step 1: The start.** Usage and pins as FFmpeg's script, with `.menu_runtime` for `.ffmpeg`.
  `root=/tmp/lazymkv-menu-runtime`, `prefix=$root/prefix`, `cross=x86_64-w64-mingw32-`,
  `jdk=/usr/lib/jvm/java-17-openjdk-amd64`. Unset `CFLAGS`, `CPPFLAGS`, `LDFLAGS`, `PKG_CONFIG_PATH`, `CLASSPATH`,
  `JAVA_TOOL_OPTIONS`, `_JAVA_OPTIONS`, `ANT_OPTS`, `ANT_ARGS`, `GIT_DIR`, `GIT_WORK_TREE`. Before the install,
  print `apt-cache policy <name>` for every pinned name (Review Focus 3). After it, the checks: every pin's
  installed version; the cross tools `gcc`, `ld`, `ar`, `strip`, `windres`, `objdump`, `strings` on `PATH`; the
  thread model
  `win32`; `"$jdk/bin/javac" -version` prints `javac 17.0.11`; `/usr/bin/meson --version` prints `1.3.2`;
  `/usr/bin/ninja --version` prints `1.11.1`. Then export `JAVA_HOME="$jdk"`, `PATH="$jdk/bin:$PATH"`,
  `NINJA=/usr/bin/ninja`, `LC_ALL=C`, `TZ=UTC`, `umask 022`.
- [ ] **Step 2: Fetch, check, unpack.** Both archives into `$root/downloads`, each SHA-256 checked first; unpacked
  into `$root/libbluray-<version>` and `$root/freetype-<version>`, each of which must then exist with a
  `meson.build`. `SOURCE_DATE_EPOCH` is `stat -c %Y` of libbluray's `ChangeLog`; `GIT_CEILING_DIRECTORIES="$root"`.
  For each tree, compute its digest as
  `(cd <tree> && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) | sha256sum`
  and its count of files, and print both; they go into the settings file.
- [ ] **Step 3: The cross file**, written to `$root/cross.ini`:

  ```ini
  [binaries]
  c = 'x86_64-w64-mingw32-gcc'
  ar = 'x86_64-w64-mingw32-ar'
  strip = 'x86_64-w64-mingw32-strip'
  windres = 'x86_64-w64-mingw32-windres'
  pkg-config = '/usr/bin/pkg-config'
  pkgconfig = '/usr/bin/pkg-config'
  java = '/usr/lib/jvm/java-17-openjdk-amd64/bin/javac'
  javac = '/usr/lib/jvm/java-17-openjdk-amd64/bin/javac'
  ant = '/usr/bin/ant'

  [properties]
  pkg_config_libdir = ['/tmp/lazymkv-menu-runtime/prefix/lib/pkgconfig']

  [host_machine]
  system = 'windows'
  cpu_family = 'x86_64'
  cpu = 'x86_64'
  endian = 'little'
  ```

  (`pkg-config` and `pkgconfig` are the entry's new and old names; meson 1.3 reads either.)
- [ ] **Step 4: FreeType.** The trial's options, with the two it left to detection named, and MR1-R11.
  Corrected while building (the whole-branch review found it, and FreeType 2.15.0's `meson.build` confirms it):
  this step first said `-Dmmap=disabled`, which is not the trial's build. `mmap` is a feature option with the
  default `auto`; `disabled` compiles `src/base/ftsystem.c` (plain stdio), while `auto` on a Windows host compiles
  FreeType's own Windows file layer, `builds/windows/ftsystem.c`, which is what the trial built. So the option is
  `auto`, and the script checks which of the two files the build names. `hvf` only does something on Apple
  systems, so `disabled` is what the trial's `auto` came to.

  ```bash
  /usr/bin/meson setup --cross-file "$root/cross.ini" --prefix "$prefix" --libdir lib \
    --default-library static --buildtype release --wrap-mode nodownload \
    -Dzlib=internal -Dbzip2=disabled -Dpng=disabled -Dharfbuzz=disabled -Dbrotli=disabled \
    -Dhvf=disabled -Dmmap=auto \
    "$root/freetype-build" "$root/freetype-$freetype_version"
  /usr/bin/ninja -C "$root/freetype-build" install
  ```

  Check: `$prefix/lib/libfreetype.a` and `$prefix/lib/pkgconfig/freetype2.pc` exist, and
  `freetype-build/build.ninja` names `builds/windows/ftsystem.c` and not `src/base/ftsystem.c`.
- [ ] **Step 5: libbluray, with its Java part.** The trial's options, with the Java part on (MR1-R6), the build
  type of MR1-R10, the three defaults named, and MR1-R11:

  ```bash
  /usr/bin/meson setup --cross-file "$root/cross.ini" --prefix "$prefix" --libdir lib \
    --default-library static --buildtype release --wrap-mode nodownload \
    --force-fallback-for=libudfread \
    -Dbdj_jar=enabled -Dbdj_type=j2se -Djdk_home= -Dbdj_bootclasspath= \
    -Dfreetype=enabled -Dlibxml2=disabled -Dfontconfig=disabled -Dembed_udfread=true \
    -Denable_tools=false -Denable_devtools=false -Denable_examples=false -Denable_docs=false \
    "$root/libbluray-build" "$root/libbluray-$libbluray_version"
  /usr/bin/ninja -C "$root/libbluray-build" install
  ```

  Each setup's output is kept in a file and printed; on failure the script prints the last 80 lines of
  `meson-logs/meson-log.txt` first. Checks after the install:
  - the `#define` lines of `$root/libbluray-build/config.h`, sorted, are exactly the eight of the trial
    (`HAVE_DIRENT_H 1`, `HAVE_FT2 1`, `HAVE_LIBUDFREAD 1`, `HAVE_STRINGS_H 1`, `HAVE_SYS_TIME_H 1`,
    `JAVA_ARCH "amd64"`, `JDK_HOME ""`, `VERSION "<libbluray version>"`); any other line fails, and so does a
    missing one (Review Focus 2);
  - `$root/libbluray-build/contrib/libudfread` exists, so libudfread was built from libbluray's archive;
  - `$prefix/lib/libbluray.a` exists, and `find "$prefix" -name '*.exe'` prints nothing (no tool was built);
  - the two archives exist under `$prefix/share/java`.
  meson's summary is printed and kept for the settings file; no check reads it, since its wording is meson's.
- [ ] **Step 6: The driver.** The trial's line, compiled in a folder of the build's own, with MR1-R8 and MR1-R9:

  ```bash
  mkdir "$root/driver" && cp "$here/menu-drive.c" "$here/jvmprep.c" "$here/jvmprep.h" "$root/driver/"
  cd "$root/driver"
  "${cross}gcc" -O2 -Wall -Werror -static -D_FILE_OFFSET_BITS=64 -D__USE_MINGW_ANSI_STDIO=1 \
    -I. -I"$prefix/include" -o menu-drive.exe menu-drive.c jvmprep.c \
    -L"$prefix/lib" -lbluray -lfreetype -lssp -lgdi32 -lws2_32 -liphlpapi -lpthread \
    -Wl,--no-insert-timestamp -s
  ```

  Checks:
  - the file starts with `MZ`, and `"${cross}objdump" -f` says `pei-x86-64`;
  - the imports, `"${cross}objdump" -p menu-drive.exe | sed -n 's/^\s*DLL Name: //p' | sort -u`, compared
    without regard to case: no name starts with `lib`, and every name is one of `ADVAPI32.dll`, `GDI32.dll`,
    `KERNEL32.dll`, `SHELL32.dll`, `USER32.dll`, `WS2_32.dll`, `IPHLPAPI.DLL`, `msvcrt.dll`, or starts with
    `api-ms-win-crt-` (Review Focus 1). A name outside the list fails the build and goes to the owner;
  - the C runtime, read from that list: `msvcrt` when `msvcrt.dll` is there, `ucrt` when a name starts with
    `api-ms-win-crt-`; both, or neither, fails. The word goes into the settings file;
  - `"${cross}strings" menu-drive.exe | grep -c '/src/libbluray/bluray.c'` is not 0 (Review Focus 5).
- [ ] **Step 7: The archives.** For each of the two, `RepackJar.java` from `$prefix/share/java/<name>` to
  `$out/java/<name>` with `SOURCE_DATE_EPOCH`. Checks, on the repacked file:
  - its `META-INF/MANIFEST.MF` holds a line that starts `Created-By: 17.0.11` and a line
    `Ant-Version: Apache Ant 1.10.14` (MR1-R12);
  - bytes 7 and 8 of `org/videolan/Libbluray.class` in the larger and of `java/awt/BDGraphics.class` in the
    smaller are `00 33` (class files of version 51);
  - the smaller has no entry under `sun/awt/CausedFocusEvent` or `java/awt/event/FocusEvent`, which libbluray's
    build leaves out; the larger has none under `java/awt/` or `sun/`.
  Then `java-entries.txt`, in the form of the table above.
- [ ] **Step 8: The licence files.** Copy the five that are single files; each must exist or the build fails.
  `freetype-other-notices.txt` is made of five parts, each under a line `== <path in FreeType's archive>`:
  `src/bdf/README` and `src/pcf/README` whole, then the top of `src/base/fthash.c`, of `src/autofit/ft-hb-ft.c`
  and of `src/gzip/zlib.h`, each from its first line up to, not including, its first line that starts with `#`.
  Checks: each of the first four parts holds `Permission is hereby granted`, and the last holds
  `Permission is granted to anyone to use this software`.
  `mingw-w64-runtime-copyright.txt` must hold the word `winpthreads`, in any case (MR1-R8).
  `gcc-runtime-copyright.txt` is `/usr/share/doc/gcc-mingw-w64-x86-64-win32/copyright`, links followed, or, when
  that is not a file, `/usr/share/doc/gcc-mingw-w64-base/copyright`; with neither the build fails. Check: it holds
  `GCC Runtime Library Exception`; when it does not, the build fails with
  `the cross-compiler package's copyright file does not name the GCC Runtime Library Exception: this goes to the
  owner` (the design's first open point).
- [ ] **Step 9: The notice.** `menu-runtime-notice.txt`, exactly, with the two versions from the manifest:

  ```text
  lazymkv's menu runtime

  menu-drive.exe is lazymkv's own program, under lazymkv's MIT licence. Linked into it, statically, are:

    libbluray <version>, with the libudfread inside its source archive, used under the GNU Lesser General Public
    License, version 2.1 or later (libbluray-COPYING.txt). libbluray is built unchanged.

    FreeType <version>, used under the FreeType License (freetype-FTL.TXT, freetype-LICENSE.TXT), with FreeType's
    own copy of zlib and the parts named in freetype-other-notices.txt.

    The mingw-w64 runtime and its thread library (mingw-w64-runtime-copyright.txt), and GCC's support library
    (gcc-runtime-copyright.txt).

  The menu runtime is based in part on the work of the FreeType Team (https://freetype.org).

  java/libbluray-j2se-<version>.jar and java/libbluray-awt-j2se-<version>.jar are libbluray's Java part, built by
  libbluray's own build and used under the same licence as libbluray. The larger one also holds the ASM bytecode
  library, version 5.0.4 (asm-LICENSE.txt). Both were repacked after the build: the same entries, byte for byte,
  in a fixed order with a fixed date, stored without compression.

  Sources. libbluray: <url>, SHA-256 <sha256>. FreeType: <url>, SHA-256 <sha256>. The driver's source, the
  program that repacks the archives and the script that builds all of this are in lazymkv's repository, in
  packaging/menu-runtime/. menu-runtime-build-settings.txt is that script as it ran.
  ```

- [ ] **Step 10: The settings file.** `menu-runtime-build-settings.txt`, with nothing that differs between two
  runs (no date, no path of the runner's or the checkout's): the two pins with URL and SHA-256; the runner,
  `SOURCE_DATE_EPOCH` and the inputs' digest; each source tree's count of files and digest; the script's text;
  `RepackJar.java`'s text; the cross file; the two `meson setup` lines and the driver's compile line as run; the
  versions of GCC, binutils, meson, ninja, javac and Ant, and every apt pin; both meson summaries; libbluray's
  `config.h`; the driver's imported libraries and the line `C runtime: msvcrt` or `C runtime: ucrt`.
- [ ] **Step 11: The end.** Check that `$out` holds exactly the files of the table, print them with their sizes and
  the three shipped files' SHA-256.
- [ ] **Step 12: Run what can be run here.** `bash -n packaging/menu-runtime/build.sh`; with no argument it prints
  its usage and exits 2; on the development machine it fails with
  `build.sh: this system is ..., not the manifest's runner ubuntu-24.04` before it installs or fetches anything.
  `bash packaging/menu-runtime/selftest.sh` still passes, and `bash packaging/menu-runtime/inputs-digest.sh` now
  prints a digest.
- [ ] **Step 13: Commit.** `packaging: the menu runtime's build script`.

### Task 6: The gate's check, and the workflow

**Files:**
- Modify: `packaging/release/gate.sh`, `packaging/release/gate-selftest.sh`
- Create: `packaging/release/fixtures/menu-none.json`, `menu-recorded.json`, `menu-half.json`, `menu-other.json`
- Create: `.github/workflows/menu-runtime.yml`

**Interfaces:**
- Consumes: Task 5's out folder; the block's `built.files`.
- Produces: `bash packaging/release/gate.sh menu-runtime-hashes <dir>`. It takes the names from
  `.menu_runtime.built.files`, in the manifest's order, and hashes `<dir>/<name>` for each.
  - While every value is `null`: it prints `<name> <sha256>` for each and then `not recorded yet`, exit 0.
  - When every value equals its file's: it prints nothing, exit 0.
  - Otherwise: for each name, on stderr, `<name>: the file's SHA-256 is <sha256>, the manifest records <value>`,
    exit 1. One value recorded and another `null` is this case.
  - A manifest without `menu_runtime.built.files`, a name that starts with `/` or holds `..`, or a missing file:
    exit 2 with what is wrong, as the gate's other errors.
  `status`, `hashes` and `publish` do not change (MR1-R14). The usage line gains the new form.

- [ ] **Step 1: The fixtures and the cases, and see them fail.** Each fixture is `verified.json` with a
  `menu_runtime` block added; the hashes are made up. The self-test writes three made-up files into its temporary
  folder, `menu/menu-drive.exe`, `menu/java/libbluray-j2se-1.5.0.jar` and `menu/java/libbluray-awt-j2se-1.5.0.jar`,
  each holding `lazymkv gate self-test: a made-up <file name without its folder>` and a newline. Their SHA-256
  values are `9d0afc2766f0eae46cefa91092e5726fa22a2f09a58998dc17e65a0970c5e719`,
  `dc6a263c2b381980a3c0ae078ce36a72fd33b11b84f660f74535031c7f42d73e` and
  `01ea627e0ee0ed3f2217506f2d300712a44681694eded8517964bfd3416a6bf5`. The five new cases:
  - `menu-none.json` (three `null`): the three `<name> <sha256>` lines and `not recorded yet`, exit 0;
  - `menu-recorded.json` (those three values): no output, exit 0;
  - `menu-half.json` (the first value recorded, the others `null`): the three stderr lines, exit 1;
  - `menu-other.json` (three other values): the three stderr lines, exit 1;
  - `verified.json` (no block): `gate: the manifest ... has no menu_runtime.built.files`, exit 2.
  Run `bash packaging/release/gate-selftest.sh`: it fails at case 18.
- [ ] **Step 2: Write the check in `gate.sh`.** Run the self-test. Expected: `gate self-test: 22 passed`; its
  header comment says 22, and the script also runs `packaging/menu-runtime/inputs-digest.sh` twice over the real
  manifest, as it does FFmpeg's.
- [ ] **Step 3: Commit.** `packaging: the gate checks the menu runtime's files`.
- [ ] **Step 4: Write the workflow**, in the form of `ffmpeg.yml`: `permissions: contents: read`; it runs on a
  push to any branch that changes `packaging/tools.json`, `packaging/menu-runtime/**`, `packaging/release/gate.sh`,
  `packaging/release/gate-selftest.sh`, `packaging/release/fixtures/**` or the workflow's own file, by hand, and
  when another workflow calls it. Its header comment says what it does and why, as `ffmpeg.yml`'s does.

  Job `build`, `runs-on: ubuntu-24.04`, 60 minutes:
  1. checkout;
  2. `bash packaging/release/gate-selftest.sh`;
  3. `bash packaging/menu-runtime/selftest.sh`, with `JAVA_HOME` set from the image's `JAVA_HOME_17_X64` (the
     self-test tests the repack program's rules; the build below uses the pinned Java);
  4. first build into `$RUNNER_TEMP/out1`; second build, from clean, into `$RUNNER_TEMP/out2`;
  5. "The two builds are byte-identical": `diff -rq out1 out2`. For each file that differs, a line
     `::error::the two builds differ: <file>` and both SHA-256 values; for an archive also
     `diff` of the two `java-entries.txt`, which names the entries. Exit 1 when any file differs (MR1-R15);
  6. `bash packaging/release/gate.sh menu-runtime-hashes "$RUNNER_TEMP/out1"`;
  7. print `out1/java-entries.txt` and `out1/menu-runtime-build-settings.txt` inside two `::group::` blocks, so
     Task 9 reads them from the run's log;
  8. `SHA256SUMS` over every file of `out1`, the folder `java/` included, names sorted with `LC_ALL=C`;
  9. upload `out1` as the artifact `menu-runtime-windows-x64`, 14 days, `if-no-files-found: error`.

  Job `smoke`, `runs-on: windows-latest`, `needs: build`, 15 minutes (MR1-R16):
  1. download the artifact; `sha256sum --check --strict SHA256SUMS`;
  2. run `./menu-drive.exe` with no argument, its error stream into a file. Required: exit status 64; the file's
     lines, CR removed, are exactly `JHOST prober ok`, `JHOST winsock ok`, `JHOST iftable ok` and one line that
     starts `usage: menu_drive <disc> <outdir> <script>`. Anything else: `::error::` with the status and the file.
- [ ] **Step 5: Check what can be checked here.** The workflow file parses as YAML; every `run:` block of more
  than one line starts with `set -euo pipefail`; no step writes an event's value into a script.
- [ ] **Step 6: Commit.** `ci: build the menu runtime twice and compare`.

### Task 7: The first run (stops: the push, then the pull request)

- [ ] **Step 1: Before the push,** on the development machine: both self-tests pass; the workspace is untouched
  (`git diff --stat origin/main -- crates Cargo.toml Cargo.lock` is empty); the comment check of Task 1 passes
  again; the controller checks the branch's whole diff and its commit messages against the private list of names
  the public repository must not hold, which is kept outside the repository.
- [ ] **Step 2: Ask the owner, by name, for the push** of this branch. The question says that the push makes the
  driver's source public. Then push.
- [ ] **Step 3: Read the run.** The push starts this workflow and, because the manifest changed, the FFmpeg
  workflow, which must stay green with its hashes unchanged. For each failure of this workflow, the table below
  says what the run shows and what is done. A fix is one commit; each later push is asked by name.

  | What fails | What the run shows | What is done |
  |---|---|---|
  | A pin's version is not in the index, or the image holds a newer one | `apt-cache policy`, then `build.sh: apt-get could not install the pinned packages ...` or `<name> is at version X, not the pinned Y` | stop; the package and both versions go to the owner |
  | An archive is not the pinned one | `build.sh: <url> has SHA-256 X, not the pinned Y` | stop; to the owner. A download that merely failed is run again |
  | meson cannot set up (the Java compiler in a cross build, a missing `ssp` or thread library, an option's name) | the setup's output and the end of `meson-log.txt` | a fault of the cross file or of an option's spelling is fixed here; a missing library is a package question for the owner |
  | A warning stops the driver's compile | GCC's line | stop; to the owner. The code does not change in this step |
  | `config.h`, an import, the `Created-By` line or a licence check | `build.sh: <which check>` with what was found | stop; to the owner |
  | The two builds differ | `::error::the two builds differ: <file>`, both hashes, the entries that differ | for the driver or a text file, the cause is found and fixed in the script. For an archive whose classes differ: stop, and the owner is asked (the design, part 8) |
  | The smoke run | the status and the driver's lines | stop; to the owner |

- [ ] **Step 4: When the run is green,** ask the owner, by name, for a draft pull request, and open it. Its text
  holds what this step is, the three hashes the run printed, and that nothing reaches a release. The pull request
  also starts the release's dry run, which must pass unchanged.

### Task 8: Record the hashes, and build again on another machine

**Files:**
- Modify: `packaging/tools.json` (`menu_runtime.built.files`)

- [ ] **Step 1: Write the three values** the green run printed under "not recorded yet" into `built.files`.
  `bash packaging/menu-runtime/selftest.sh` passes; `bash packaging/menu-runtime/inputs-digest.sh` prints the
  same digest as before the change (the built values are not inputs).
- [ ] **Step 2: Commit** (`packaging: the menu runtime's built hashes`), ask for the push by name, push.
- [ ] **Step 3: Read the run.** It runs on a new machine. Expected: the two builds equal, and
  `gate.sh menu-runtime-hashes` silent, which means that machine built the recorded bytes (Review Focus 4). If it
  does not: the entries that differ are in the log; stop, and the owner is asked.

### Task 9: The two open points, the C runtime, and the trial's archives

Everything here is read from the green run's log (Task 6, step 7). Nothing is downloaded.

- [ ] **Step 1: The compiler support library's notice** (the design, part 9, first open point). The build passed
  its check, so the cross-compiler package's copyright file names the GCC Runtime Library Exception. The notes
  quote the file's lines that name it, and say that `gcc-runtime-copyright.txt` is not the file `licenses\` holds
  today (that one is the mingw-w64 runtime's). Follow-up for step 4, which fills `licenses\`: the same file
  covers `ffmpeg.exe` and `ffprobe.exe`, which link the same library.
- [ ] **Step 2: CI's source archives against the trial's** (second open point). FreeType: the pin is the trial's
  copy's own SHA-256 and the build checked it, so the archive is the trial's, byte for byte. libbluray: the trial
  kept an unpacked tree, so the comparison is of trees. The settings file gives CI's count of files and digest;
  the trial's tree gives 951 files and
  `a531fc2b68c906d3cafbc4d9a478a670cb1e8cb7a254e139c020c4a75b611f33` by the same command (read only, on the
  development machine, with `shasum -a 256` for `sha256sum`). Equal: the trial's source is the pinned archive's.
  Not equal: the files that differ are found by the same list on both sides, and their count and names (they are
  libbluray's own file names) go to the owner.
- [ ] **Step 3: CI's Java archives against the trial's.** From `java-entries.txt` in the log and the same list
  made from the trial's two archives: how many entries are in both, how many have equal bytes, and which do not.
  The manifests differ by design (another Java build, another Ant). Counts only, into the notes. This tells step 2
  how much of the Java part is literally what the 317 entries were replayed with.
- [ ] **Step 4: The C runtime.** The line `C runtime:` of the settings file, and the imported libraries, against
  the trial's (the newer runtime; the list is in "What was read for this plan"). The notes say which one the
  runner's packages link and what follows for step 2: the driver's own printing goes through mingw-w64's
  functions either way (`__USE_MINGW_ANSI_STDIO`), and whether the behaviour differs is decided by step 2's
  replays, as the design says.
- [ ] **Step 5: Write the notes,** `docs/menu-agent/runtime-step-1-build.md`: what was built and from what; the
  rulings MR1-R1 to MR1-R17 with the owner's answers; the three hashes, the inputs' digest and the run that made
  them; steps 1 to 4 above; the sizes against the design's part 14; what the first run showed that this plan did
  not expect; what step 2 takes (below). Commit, ask for the push by name, push.

### Task 10: Review and merge (the owner's)

- [ ] **Step 1:** A whole-branch review of the diff against the design's parts 8 and 9 and this plan's Review
  Focus. Its fixes are commits, each push asked by name.
- [ ] **Step 2:** CI's results go into the pull request's text. The pull request is marked ready on the owner's
  word, and the owner merges it.

## What this step hands to step 2

- The artifact `menu-runtime-windows-x64` of the run on main after the merge: the driver, the two archives, their
  SHA-256 values in the manifest, and `inputs-sha256.txt`. Step 2's proof on the Windows machine is tied to those
  values.
- Whether the driver's C runtime is the older or the newer one, and how much of the Java part equals the trial's.
- The workflow is callable (`workflow_call`), for step 4's release job.
- Not done here, by design: `verified`, the release tree, `assemble.ps1`, `SOURCES.txt`, the launcher, the runtime
  file, any run of a disc.
