# The menu runtime in a release, step 1: the driver and the Java archives, built in CI

These are the notes of step 1 of shipping agent mode's menu runtime in a release. The plan is
`docs/superpowers/plans/2026-12-18-menu-runtime-step-1.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` ("the design"). The notes are written for the
owner and for whoever builds step 2. "The menu runtime" is what plays a disc's Java menu for agent mode: a small C
program, the driver `menu-drive.exe`, with libbluray, libudfread and FreeType linked into it, and libbluray's two
Java archives (the design, part 7). "The earlier Windows trial" ("the trial") is agent mode's Windows step, which
built the driver by hand on the development machine and replayed 317 of 317 entries with it on the Windows machine;
its code is on a branch that was never published. "Ruling" below means a decision with its reason. The plan's
rulings are named MR1-R1 to MR1-R17; the rulings made while building are named MR1-E1 to MR1-E16 in their own place
below.

Nothing of this step reaches a release. It ends, as the design's part 15 says, with two equal builds, their hashes,
and the answer to the design's two open points (part 9).

## What was built, and from what

**The pins** are a new block, `menu_runtime`, in `packaging/tools.json`:

| Pin | Value |
|---|---|
| libbluray 1.5.0 | `https://download.videolan.org/pub/videolan/libbluray/1.5.0/libbluray-1.5.0.tar.xz`, SHA-256 `f676408e91a5d321abf8b8d4dfdae36205c297dab5c54c3ec519639025f474a2` |
| FreeType 2.15.0 | `https://download.savannah.gnu.org/releases/freetype/freetype-2.15.0.tar.xz`, SHA-256 `93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5` |
| The runner | `ubuntu-24.04` |
| The cross-compiler (the FFmpeg job's four pins) | `gcc-mingw-w64-x86-64-win32=13.2.0-6ubuntu1+26.1`, `binutils-mingw-w64-x86-64=2.41.90.20240122-1ubuntu1+11.4`, `mingw-w64-x86-64-dev=11.0.1-3build1`, `mingw-w64-common=11.0.1-3build1` |
| The other packages | `meson=1.3.2-1ubuntu1`, `ninja-build=1.11.1-2`, `pkg-config=1.8.1-2build1`, `pkgconf-bin=1.8.1-2build1`, `openjdk-17-jdk-headless=17.0.11+9-1`, `openjdk-17-jre-headless=17.0.11+9-1`, `ant=1.10.14-1` |
| `built.files` | the three values below; `verified` is empty, as the design wants until step 2's check on the Windows machine |

**The build** is `packaging/menu-runtime/build.sh`, the authority for every option, run on the hosted Linux runner
only. It installs the pinned packages and checks their versions, fetches the two source archives and checks each
against its pin before unpacking, builds FreeType static with its own zlib and nothing else, then builds libbluray
static with its own libudfread and with FreeType, and its Java part with it, by libbluray's own Ant target and the
pinned Java compiler. It compiles the driver from `packaging/menu-runtime/` (`menu-drive.c`, `jvmprep.c`,
`jvmprep.h`) and links it statically against both, then repacks the two Java archives with
`packaging/menu-runtime/RepackJar.java` into a fixed order with a fixed date, stored without compression. It
collects the licence files and writes a notice and a settings file that records the build as run.
`SOURCE_DATE_EPOCH` is the modification time of libbluray's `ChangeLog`, 1784282151.

**The workflow**, `.github/workflows/menu-runtime.yml`, runs the build twice in the same fixed folder, compares the
two out folders file by file, holds the three shipped files to the manifest with `gate.sh menu-runtime-hashes`, and
uploads the first build as the artifact `menu-runtime-windows-x64` (kept 14 days), with a `SHA256SUMS` file added. A
second job starts the driver once on a `windows-latest` runner, with no argument, no disc and no Java. The workflow
can also be called by another workflow, for step 4's release job.

**The out folder** holds 14 files, 3,174,950 bytes:

| File | Bytes |
|---|---|
| `menu-drive.exe` | 1,195,008 |
| `java/libbluray-j2se-1.5.0.jar` | 1,476,231 |
| `java/libbluray-awt-j2se-1.5.0.jar` | 155,350 |
| `java-entries.txt` | 121,248 |
| `libbluray-COPYING.txt` | 24,478 |
| `asm-LICENSE.txt` | 1,598 |
| `freetype-LICENSE.TXT` | 2,149 |
| `freetype-FTL.TXT` | 6,743 |
| `freetype-other-notices.txt` | 13,453 |
| `mingw-w64-runtime-copyright.txt` | 37,808 |
| `gcc-runtime-copyright.txt` | 75,729 |
| `menu-runtime-notice.txt` | 1,676 |
| `menu-runtime-build-settings.txt` | 63,414 |
| `inputs-sha256.txt` | 65 |

`java-entries.txt` lists every entry of the two archives with the SHA-256 of its bytes. `inputs-sha256.txt` holds
the inputs' digest (below).

The tools the settings file records: `x86_64-w64-mingw32-gcc (GCC) 13-win32`, GNU ld 2.41.90.20240122, meson 1.3.2,
ninja 1.11.1, `javac 17.0.11`, Apache Ant 1.10.14. libbluray's `config.h` defines exactly the eight names the build
expects. FreeType's summary: zlib internal; Bzip2, Png, HarfBuzz, Brotli and HVF off; `mmap` at `auto`.
libbluray's summary: the Java archive built, `javac` 17.0.11, Java binary version 1.7, font support on, libxml2 off,
libudfread from its own subproject.

## The owner's answers to the eight questions

The plan asked eight questions and went ahead on the recommended answer of each. On 2026-12-18 the owner answered
"Yes, as recommended", to all eight. Questions 1 and 2 were the two stops the design sets before anything is built,
so that answer passed both. Every push, pull request and download is still asked by name at its own stop.

1. **May the driver's C source become public?** Recommended: yes, since libbluray's licence asks for it (the design,
   part 9) and the code is what the trial's 317 entries were replayed with. The other answer: no, and then the driver
   cannot ship, and this step and the four after it stop. Answer: yes. The three files were 1,245 lines as read for
   the plan, before their comments were rewritten (MR1-R2); as committed in `packaging/menu-runtime/` they are 1,253
   lines (`menu-drive.c` 1,067, `jvmprep.c` 172, `jvmprep.h` 14).
2. **May the runner install these packages?** On the hosted Linux runner only, never on a machine of the owner's.
   Recommended: yes; the plan put no other answer. Answer: yes, the list in the table above.
3. **Which version of the Java compiler is pinned?** Recommended: Ubuntu 24.04's release version, `17.0.11+9-1`,
   which stays in Ubuntu's index for the life of 24.04. The other answer: the update of the day,
   `17.0.21.1+2-1~24.04.1`, which is replaced about every three months; each time the build would fail until the pin
   moves, and a moved pin empties `verified`, which needs the check on the Windows machine again. Answer: the
   release version.
4. **May the two Java archives be repacked after libbluray's build?** Recommended: yes, by one small Java program of
   lazymkv's, run on the pinned compiler's own Java: the same entries, byte for byte, in a fixed order with a fixed
   date, stored without compression, the program checking that every entry's bytes are unchanged. Its cost: the
   archives are about 1.5 MiB on disk in place of 0.9 MiB (the release's zip compresses them again), and their bytes
   can never equal the trial's. The other answers: a patch to libbluray's build file (against building libbluray
   unchanged), or archives that are not held to byte identity (against twice, byte-identical). Answer: the repack.
5. **FreeType's four other notices: collected, or built out?** Recommended: collect them into one file,
   `freetype-other-notices.txt`, and build FreeType with all its default modules, as the trial did. The other answer:
   build FreeType without those modules, by a patch to its module list; that FreeType was never run with a disc.
   Answer: collected.
6. **May CI start the driver once on a Windows runner?** With no argument, so that no Java is started and no disc's
   code is read. Recommended: yes, since the design's rule that CI plays no menu holds: this plays none. The plan put
   no other answer. Answer: yes.
7. **How much does the release gate learn in this step?** Recommended: one check, the three built files against the
   manifest; `gate.sh publish` is not changed until step 4, when a release holds the runtime. The other answer:
   teach `publish` now, and then no release could be published before steps 2 to 5 are done, though it would not
   hold the runtime. Answer: the one check.
8. **How is this plan built?** Recommended: one fresh worker and one fresh reviewer for each task, then a review of
   the whole branch, since the plan has eleven tasks and the build script's first real run is in CI, so a mistake
   found late costs a push each. The other answer: one session that builds everything, with one review at the end.
   Answer: the recommended one.

## The plan's rulings (MR1-R1 to MR1-R17)

Each is given as the plan states it. None is the owner's beyond the answers above. Where the build went another way,
the rulings made while building say so (MR1-E7 is the one such case).

- **MR1-R1 (what moves).** The trial's driver and prep code move into `packaging/menu-runtime/` as `menu-drive.c`,
  `jvmprep.c` and `jvmprep.h`, with their code unchanged by one token. The program still prints `menu_drive` in its
  usage line and its first log line, which lazymkv's menu tool reads.
- **MR1-R2 (what is taken out).** Only comments: the names of the trial's earlier programs, its paths, the name of
  the development machine, the trial plan's ruling and task numbers, the trial's host program, and an example path.
  The comments now say what the code does and point at the design and at `build.sh`.
- **MR1-R3 (what does not move).** The trial's launcher, probe, two tables, Java host program, clip maker and test
  class stay on the trial's branch. Step 2 writes its own.
- **MR1-R4 (the manifest block).** Its key is `menu_runtime`; `built.files` uses the names of the v2 runtime file
  (the design, part 7), so step 4 can copy the three values.
- **MR1-R5 (one compiler pin, not two).** The four cross-compiler pins are written in both blocks, FFmpeg's and this
  one, and the self-test fails when the two disagree.
- **MR1-R6 (one build of libbluray).** The Java part is built in the same cross setup as the library, by libbluray's
  own Ant target, with the pinned compiler named in the cross file.
- **MR1-R7 (the repack).** Question 4. The date is the build's `SOURCE_DATE_EPOCH`.
- **MR1-R8 (threads).** The pinned compiler is the variant with Windows' own thread model, so the driver is linked
  with `-lpthread`, which `-static` resolves to the static winpthreads library. The build checks that the mingw-w64
  copyright file names winpthreads.
- **MR1-R9 (what is held fixed).** The build folder `/tmp/lazymkv-menu-runtime`, removed first; the driver's source
  copied into it; `SOURCE_DATE_EPOCH` from libbluray's `ChangeLog`; the link with `-Wl,--no-insert-timestamp` and
  `-s`; `LC_ALL=C`, `TZ=UTC`, `umask 022`.
- **MR1-R10 (the build type).** libbluray is built with `--buildtype release`, where the trial took the default
  `debugoptimized`. Both compile at optimisation 3; the difference is debug information, which `-s` removes anyway.
- **MR1-R11 (nothing else is fetched).** Both meson setups get `--wrap-mode nodownload`; libudfread comes from
  libbluray's archive; pkg-config sees only the build's own prefix.
- **MR1-R12 (the pinned tools are the ones used).** meson, ninja, ant and pkg-config are called by path, and Java is
  the pinned one; each archive's manifest must say `Created-By: 17.0.11`.
- **MR1-R13 (the inputs' digest).** The SHA-256 of the pins' line followed by the bytes of `build.sh`,
  `RepackJar.java`, `menu-drive.c`, `jvmprep.c` and `jvmprep.h`. A change to any pin, to the script, to the repack
  program or to the driver's code moves it.
- **MR1-R14 (the gate).** Question 7.
- **MR1-R15 (the two builds are compared whole).** Every file of the two out folders must be equal, the settings
  file included, since step 4 ships it.
- **MR1-R16 (the smoke run).** Question 6.
- **MR1-R17 (the notes).** This file. No other document changes in this step.

## The recorded values and the two runs

The three values in `menu_runtime.built.files`:

| File | SHA-256 |
|---|---|
| `menu-drive.exe` | `ec415f70ac2e1c1463adaf5d64159594f0676d21204f061e7cd35165d18bdf9e` |
| `java/libbluray-j2se-1.5.0.jar` | `2d1d7246d9701044036d7bc8a053282b6849f73c476572df3ba50922feb18b9c` |
| `java/libbluray-awt-j2se-1.5.0.jar` | `1846b443f04ac9afe75dbc4ec2ce0a95b3394fe973db58ceb6e2d0da4f3bd53f` |

The inputs' digest (`packaging/menu-runtime/inputs-digest.sh`, MR1-R13) is
`b3904f2f2acab0343ef6e93e30cc26886de6035a0124e488256b509dfc255d8a`. It is the same on both commits below, because
the built values are not inputs, and both runs' logs print it.

| | Run 1 | Run 2 |
|---|---|---|
| Workflow run | [50396220376](https://github.com/krcm0209/lazymkv/actions/runs/50396220376) | [50398003445](https://github.com/krcm0209/lazymkv/actions/runs/50398003445) |
| Commit | `b251172`, the first push | `4594873`, which records the three values in the manifest |
| Runner image | `ubuntu-24.04`, image version 20261129.29.1 | a fresh hosted runner, the same image version |
| The build job, by the job's start and end times | 83 seconds | 103 seconds |
| The two builds | byte-identical | byte-identical |
| `gate.sh menu-runtime-hashes` | printed the three values and `not recorded yet`, exit 0 | silent, exit 0: this machine built the recorded bytes |
| The smoke job on `windows-latest` | status 64; `JHOST prober ok`, `JHOST winsock ok`, `JHOST iftable ok`, the usage line | the same |

Run 1 made the three values; they were copied from its log into the manifest by hand, in one commit (MR1-E11). Run
2, on a second hosted runner of the same image version, built the same bytes again, and the gate said nothing. That
shows the build gives the same bytes again on a fresh machine of the same kind; it does not show it on another
toolchain or another image.

The FFmpeg workflow ran on `b251172` too, because the manifest changed
([50396220004](https://github.com/krcm0209/lazymkv/actions/runs/50396220004)), and passed with its recorded hashes
unchanged. On `4594873`, three more runs passed:

- the FFmpeg workflow, with its recorded hashes unchanged:
  [50398003341](https://github.com/krcm0209/lazymkv/actions/runs/50398003341);
- the pull request's CI, with the three test jobs on Windows, Ubuntu and macOS, and the crate notices, OCR models
  and repository guards jobs: [50398006728](https://github.com/krcm0209/lazymkv/actions/runs/50398006728);
- the Release workflow's dry run on the pull request, with FFmpeg's build and smoke run and the Windows package's
  dry run (the publish job is skipped on a pull request):
  [50398006796](https://github.com/krcm0209/lazymkv/actions/runs/50398006796).

The build job's times in the table are the job's own start and end times as the run's page gives them; by the log's
first and last time stamps, the job's steps took 81 and 101 seconds.

## The compiler support library's notice (the design's first open point)

The design's part 9 left open whether the cross-compiler's support library, which the driver links, carries the
notice of the GCC Runtime Library Exception in the runner's package. The build copies the copyright file of the
cross-compiler's package into the out folder as `gcc-runtime-copyright.txt` (75,729 bytes) and fails unless that
file names "GCC Runtime Library Exception", matched with case and line breaks ignored (MR1-E6). The check passed in
both runs, so the package's own copyright file names the exception.

The run's log does not print the file's lines, so they were read from run 2's artifact, downloaded on the owner's
word on 2026-12-18 for this quotation. The downloaded artifact's `SHA256SUMS` matched all 14 files, and its
`menu-drive.exe` and two Java archives have the three recorded values. In it, `gcc-runtime-copyright.txt` is 75,729
bytes and 1,714 lines, SHA-256 `a481f772f7a53335f13b32c6c54eb1c8577ce97704edd3757ab7ed4287a8e96a`. Its lines 110 to
115 are these; the list goes on with other libraries after them:

```text
The following runtime libraries are licensed under the terms of the
GNU General Public License (v3 or later) with version 3.1 of the GCC
Runtime Library Exception (included in this file):

 - libgcc (libgcc/, gcc/libgcc2.[ch], gcc/unwind*, gcc/gthr*,
   gcc/coretypes.h, gcc/crtstuff.c, gcc/defaults.h, gcc/dwarf2.h,
```

libgcc, the first item of that list, is the cross-compiler's support library that the driver links. The file also
carries the exception's own text in full, headed by its lines 251 and 253:

```text
GCC RUNTIME LIBRARY EXCEPTION

Version 3.1, 31 March 2009
```

The five lines of the file that name the exception are 112, 251, 260, 601 and 605.

`gcc-runtime-copyright.txt` is not the file `licenses\` holds today. That one is the mingw-w64 runtime's, which this
build also collects as `mingw-w64-runtime-copyright.txt`. **For step 4**, which fills `licenses\`: the same support
library is linked into `ffmpeg.exe` and `ffprobe.exe`, so the new file covers them as well.

## The source archives against the trial's (the design's second open point)

- **FreeType.** The pin is the SHA-256 of the trial's own copy of the archive, and the build checked the archive
  against it, so CI's archive is the trial's, byte for byte. CI's unpacked tree: 886 files, digest
  `aadefb4e8c8dec5044e0e144a4ac3baf6af37b47deda74854e44a0395ed88f38`, in both runs.
- **libbluray.** The trial kept an unpacked tree, not the archive, so the comparison is of trees, by the same list of
  files with their SHA-256 on both sides. CI's tree, in both runs: 950 files, digest
  `698d1fc6effc37455a9dd18d14bd7c330c111ce086dc14e430e3de2477f95791`. The trial's tree: 951 files, digest
  `a531fc2b68c906d3cafbc4d9a478a670cb1e8cb7a254e139c020c4a75b611f33`.

**The one difference.** The trial's tree holds one file that the archive does not: `contrib/.wraplock`, an empty
file (0 bytes). Its name is that of the lock file of meson's handling of subprojects, so it was most likely left by
the trial's own meson run (a newer meson than the pinned 1.3.2); this is not confirmed. Without that
one file the trial's list gives 950 files and the digest
`698d1fc6effc37455a9dd18d14bd7c330c111ce086dc14e430e3de2477f95791`, which is CI's. So every file of the trial's
libbluray source is byte for byte the pinned archive's, and the one extra file is empty and not libbluray's. CI's tree
does not hold it after its build: the build takes the tree's digest again at the end, and it was unchanged.
The plan sends any difference to the owner; this one was judged equal while building (MR1-E12) and is not yet ruled on.

## The Java archives against the trial's

CI's `java-entries.txt` (900 lines, from run 1's log) was compared with the same list made from the trial's two
archives (one SHA-256 for every entry's bytes).

| Archive | Entries in CI's | Entries in the trial's | In both | Equal bytes | Differ |
|---|---|---|---|---|---|
| `libbluray-j2se-1.5.0.jar` | 856 (96 folders, 759 class files) | 856 | 856 | 855 | 1: `META-INF/MANIFEST.MF` |
| `libbluray-awt-j2se-1.5.0.jar` | 44 (10 folders, 33 class files) | 44 | 44 | 43 | 1: `META-INF/MANIFEST.MF` |

No entry is in one and not in the other, and all 792 class files are byte-equal. The two manifests differ by design:
the trial's name Ant 1.10.18 and a Java 17.0.21 build; CI's are made by Ant 1.10.14 and the pinned Java 17.0.11, and
the build checks both lines. The archives' own bytes differ, as question 4 said they must: the trial's are compressed
(806,693 and 73,936 bytes), CI's are stored, with a fixed order and date (1,476,231 and 155,350 bytes). So the Java
part is, class for class, what the trial's 317 entries were replayed with.

## The C runtime

| | CI's driver | The trial's driver |
|---|---|---|
| Size | 1,195,008 bytes, stripped | 3,226,493 bytes, not stripped |
| Compiler | GCC 13, the package with Windows' own thread model; binutils 2.41.90.20240122 | GCC 16.2.0 with the POSIX thread model |
| C runtime | the older one, `msvcrt.dll` (the settings file: `C runtime: msvcrt`) | the newer one (`api-ms-win-crt-*.dll`) |
| Other imported libraries | `ADVAPI32.dll`, `GDI32.dll`, `KERNEL32.dll`, `SHELL32.dll`, `USER32.dll` | the same five |

So the imported Windows libraries are the same five, and the runner's packages link the older C runtime where the
trial had the newer. The link line names `-lws2_32` and `-liphlpapi`, but neither is imported: `jvmprep.c` loads
those two libraries at run time (`LoadLibraryExW`, from the system folder only), so the linker keeps no import. The
smoke job's lines `JHOST winsock ok` and `JHOST iftable ok` show that both were reached on the hosted Windows runner.

**What follows for step 2.** The driver's own printing goes through mingw-w64's functions either way, since it is
compiled with `__USE_MINGW_ANSI_STDIO`. Whether the driver's behaviour differs from the trial's is decided by step
2's replays, as the design's part 8 says.

## The sizes against the design's part 14

Part 14 expected, from the trial: the driver 3.1 MiB and the two archives 0.8 and 0.07 MiB, about 4 MiB in the tree
before compression; and `licenses\` gaining six small files or a few more.

- **The driver** is 1,195,008 bytes, stripped, against the trial's 3,226,493, not stripped and built by another
  compiler (see the C runtime above).
- **The two archives** are 1,476,231 and 155,350 bytes, larger than the trial's 806,693 and 73,936, because they are
  stored without compression (question 4 foresaw about 1.5 MiB in place of 0.9 MiB; the release's zip compresses them
  again).
- **The notices and licences** collected are `libbluray-COPYING.txt`, `asm-LICENSE.txt`, `freetype-LICENSE.TXT`,
  `freetype-FTL.TXT`, `freetype-other-notices.txt`, `gcc-runtime-copyright.txt`, `menu-runtime-notice.txt` and
  `menu-runtime-build-settings.txt`, besides `mingw-w64-runtime-copyright.txt`, which the release ships already.
  Which of them step 4 puts into `licenses\` is step 4's.
- **The whole out folder** is 3,174,950 bytes, `java-entries.txt` and `inputs-sha256.txt` included.

Part 14 also counts the launcher, whose size it gives as not known yet, and the two source archives attached beside
the zip (libbluray's 0.5 MiB and FreeType's 2.6 MiB). Neither is built or attached by this step: the launcher is a
later step's and the source archives are step 4's, so they are not compared here.

## What the first run showed that the plan did not expect

- **It passed at the first try.** The plan had a table of seven likely failures (its Task 7); none of them happened,
  in either run.
- **A build takes under two minutes.** Run 1's first build, by its log's group times rounded to whole seconds:
  installing the pinned packages
  21 s, fetching and unpacking 2 s, FreeType 8 s, libbluray with its Java part 10 s, the driver 1 s, the repack
  3 s; the whole first build 45 s, and the second 26 s, since the packages are installed already. The job's limit is
  60 minutes.
- **The log does not hold the copyright file's lines**, which the plan had assumed; they were quoted from the
  artifact (see the first open point above).
- **The trial's libbluray tree holds meson's lock file**, `contrib/.wraplock` (see the second open point above).
- **The Winsock and network-interface libraries are not imports** of the driver (see the C runtime above).
- **The Java archives' classes are all byte-equal to the trial's**, although the trial's were built by another Java
  update and another Ant. The plan had left this open.

## Rulings made while building (MR1-E1 to MR1-E16), not yet ruled on by the owner

Each is the builder's, as built, with its reason. The owner has not ruled on any of them.

- **MR1-E1 (the comment check).** The check that the driver's code did not change (MR1-R1) compares the three files
  with the trial's after comments and blank lines are removed, so the code's tokens are compared. If wrong: a
  difference of blank lines alone would not show.
- **MR1-E2 (no test of `build.sh` off the runner).** The script refuses any system but the pinned runner, as
  planned, so CI's run is its test.
- **MR1-E3 (the repack program's limits).** `RepackJar.java` refuses a date outside 1980-01-01 to 2107-12-31, since
  outside it Java writes a time field that depends on the machine's time zone. It writes with `ZipOutputStream`, not
  `JarOutputStream`, which adds a field to the first entry.
- **MR1-E4 (the helpers twice).** The small helpers (`fail`, the pin reader, the fetch, the runner and package checks)
  exist in both build scripts, FFmpeg's and this one: `packaging/ffmpeg/` is not touched, and each script is hashed
  whole into its own inputs' digest.
- **MR1-E5 (meson's summary).** The settings file keeps meson's output from the last "Build targets in project:" line
  on, since a subproject's summary can come before the main heading.
- **MR1-E6 (the exception's check).** The check for the GCC Runtime Library Exception ignores case and line breaks,
  since such files write headings in capitals and wrap lines.
- **MR1-E7 (a defect of the plan, corrected).** Found by the review of the whole branch before the first push: the
  plan named FreeType's option `mmap` as `disabled`, but the trial had left it at its default `auto`, which on a
  Windows host compiles FreeType's own Windows file layer (`builds/windows/ftsystem.c`), where `disabled` compiles
  the plain one (`src/base/ftsystem.c`). The script now passes `auto` and checks which file the build names; the
  plan's Task 5 step 4 carries the correction. Run 1's settings file shows `mmap : auto`, and the check found
  `builds/windows/ftsystem.c`.
- **MR1-E8 (how a failing command is reported).** A failing command that has no check of its own is reported by a
  trap at the script's exit, not by an error trap: a function does not inherit an error trap, and making it inherit
  would fire inside checked command substitutions.
- **MR1-E9 (one round of fixes).** The review's small findings marked "before merge" were fixed together with those
  marked "before the first push", in one round, since no hash was recorded yet.
- **MR1-E10 (left as built).** Four small findings of a review: the out folder is made before the runner check (as
  FFmpeg's script does); the ASM version in the notice is fixed text, a point for the next pin change; the gate's
  self-test does not tell its two output streams apart, as its older cases do not; the gate's name check refuses
  `/...` and `..` but not a backslash or a drive letter, and the self-test holds the manifest to exactly three names.
- **MR1-E11 (the values copied by hand).** The three recorded values were copied from run 1's log into the manifest
  by hand, in one commit. Run 2's gate, on a second hosted runner of the same image version, is the check, and it
  was silent.
- **MR1-E12 (the lock file).** The trial's libbluray tree holds one file more than the archive, the empty
  `contrib/.wraplock`, most likely left by the trial's own meson run; judged equal (see the second open point
  above).
- **MR1-E13 (the quotation added later).** The plan assumed the run's log would print the copyright file's lines;
  it does not. The notes were first written without the quotation, and it was added in its own commit after the
  owner allowed the artifact's download on 2026-12-18 (see the first open point above).
- **MR1-E14 (how much is quoted).** The notes quote the paragraph that names the exception for libgcc and the
  exception's heading, not its whole text: the plan asks for the lines that name it, and the whole text is in the
  artifact's file.
- **MR1-E15 (the inputs digest is left as it is in this step).** The two gaps the review found (no boundary between
  the files; `SOURCES` left to the environment) go to step 2's plan, before `verified` is first recorded: MR1-R13's
  wording is the owner's approved ruling, two runs confirmed the digest as it is, and nothing is tied to it yet. If
  wrong: step 2 carries one small script change and one more CI run before its proof.
- **MR1-E16 (the review's other points).** The three small points of `build.sh` are left as built, with the reasons
  given in "The review before the merge" below; the gate's list of names goes to step 4, and the entry list and the
  driver's two code points to step 2 or 3 (see "What step 2 takes from this one").

### The review before the merge

The whole branch was reviewed against the design's parts 8, 9 and 14 and the plan's Review Focus before the merge.
The review found no point that must be fixed and seven small ones. Nothing in parts 8, 9 or 14 is missing or left
unassigned: what is not built here is left to a later step by the plan.

Left as built, each with its reason:

- **Seven reads of the manifest in `build.sh`** (`x="$(pin ...)"`) have no check of their own, so a manifest without
  a pin gives two lines where the script's header promises one. Both lines show, neither is folded into a log group,
  and the self-test's first case guards the manifest; a change would move the inputs' digest for a cosmetic gain.
- **The package check words a package held only as configuration files** as "installed at another version". It only
  words a build that already fails, and the package tool's own output above the line shows the true state.
- **`build.sh`'s second line and the settings file's heading cite the design's parts 8 and 9** without part 14.
  Part 14 is CI's part, and the workflow's header cites it.

**`build.sh`'s failure paths.** The two runs took only the path without a failure. The reviewer copied the script's
patterns (the exit trap, the flag that `fail` sets, the helper that logs a command) into a test script and ran them
under bash 3.2, where they behave as the script's header says. Two things rest on knowledge of bash 5 without a
run: an empty array under `set -u`, and which command the trap names.

## What step 2 takes from this one

- The artifact `menu-runtime-windows-x64` of the run on main after the merge: the driver, the two archives, their
  SHA-256 values in the manifest, and `inputs-sha256.txt`. Step 2's proof on the Windows machine is tied to those
  values.
- The answers this step found: the driver's C runtime is the older one, `msvcrt.dll`, where the trial's was the newer;
  and every class file of the two Java archives equals the trial's, so only the manifests differ.
- The workflow can be called by another workflow, for step 4's release job.
- **Before `verified` is first recorded: the inputs' digest.** Two small gaps, both of which move the digest when
  fixed, so they are cheapest before any proof is tied to it (MR1-E15):
  - `inputs-digest.sh` hashes the manifest's line and then the five files joined, with no boundary between them.
    Bytes moved from the end of one file to the start of the next leave the digest unchanged, against MR1-R13's "a
    change to any ... moves it". This is contrived, since both files would be broken; the fix is to hash each file's
    name and length before its bytes, with a self-test case that moves a byte across a boundary.
  - `build.sh` runs `inputs-digest.sh` with `MANIFEST` set but leaves `SOURCES` to the environment, so a job with a
    `SOURCES` variable of its own would hash other files or fail. The fix is to pass `SOURCES` too.

  They are not fixed here because MR1-R13's wording is the owner's approved ruling, two runs have confirmed the
  digest as it is, and nothing is tied to it until step 2's proof.
- **Keep the entry list.** The recorded build's `java-entries.txt` exists only in the two runs' logs (kept 90 days
  by default) and in artifacts kept 14 days. Step 2 downloads the artifact of the run on main after the merge; it
  should keep that artifact's `java-entries.txt` with its evidence, so that a later build of other bytes can be
  compared entry by entry.
- Not done here, by design: `verified`, the release tree, `assemble.ps1`, `SOURCES.txt`, the launcher, the runtime
  file, any run of a disc.

For later steps:

- **For step 2 or 3: two points in the driver's code**, which MR1-R1 freezes in this step. `menu-drive.c` builds a
  picture's path from the name a key script gives (its `shot` and `keyshot` lines) without a check, so a name with
  `../` in it writes the picture outside the out folder; step 2's containment is what limits that today. And one
  `calloc` result is used without a check, which means a crash on failure, not a corruption.
- **For step 4: the gate holds no list of names.** `gate.sh menu-runtime-hashes` checks whichever names the
  manifest's `built.files` holds; with a name deleted from the manifest it is silent and exits 0. Today the menu
  runtime's self-test (its case 5) runs in the same job and refuses such a manifest. When step 4 makes the gate the
  release's authority, the gate should refuse it on its own.
- **For the first change of libbluray's pin:** the ASM version in `menu-runtime-notice.txt` is fixed text in
  `build.sh`; the plan of that change should check it against the new archive.
