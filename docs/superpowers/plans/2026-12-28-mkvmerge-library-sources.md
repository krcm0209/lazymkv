# The Sources of the Libraries Inside `mkvmerge.exe` — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every lazymkv release attaches the sources of the libraries inside `mkvmerge.exe`, with the recipes they were
built by, and the zip holds their licence texts. A CI job checks the list against the program itself.

**Architecture:** `packaging/tools.json` lists each library with its version, address, hash and a mark that the program
must hold. One script, `packaging/mkvmerge/libraries.sh`, fetches the archives, checks the list against the recipes and
the program, and writes two files: one archive of all sources and one file of all licence texts. Its own workflow runs
it, `release.yml` calls that workflow, and `assemble.ps1` attaches the two files where it refuses the list today.

**Tech Stack:** bash, jq, git and tar on the hosted Ubuntu runner; PowerShell 7 on the hosted Windows runner; Rust for
the script tests only. No new crate, no change to `Cargo.lock`.

**Spec:** the section "The libraries inside `mkvmerge.exe` (item 21)" of
`docs/superpowers/plans/2026-12-27-menu-runtime-step-4.md` ("step 4's plan"), the owner's answer 4 and ruling MR4-E6 in
`docs/menu-agent/runtime-step-4-release.md`, and part 11.4 of the phase 2 design
(`docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`).

**This is a reading of licences and programs by a program. It is not legal advice.**

## Five questions for the owner

Nothing is built before the owner approves this plan. Every push, pull request and download is asked by name.

**The owner answered on 2026-12-28: "Approve as recommended".** That approves the plan and takes the recommended answer
to each question; each is written out below.

1. **`mkvmerge.exe` does hold libdvdcss, the library that undoes the copy protection of DVDs. May release 0.1 pass it
   on?** lazymkv never uses it: only `mkvmerge` reading chapters straight from a DVD does. Its licence, the GPL, is met
   by this plan. The open point is another one: some countries, the United States among them, have laws on passing on
   tools that undo copy protection (general knowledge, not read for this plan). A program cannot answer that.
   - **Recommended: keep the official program, build this plan now, and have a lawyer answer this one question before
     the tag of release 0.1.** No release is published by itself: the job makes a draft that only the owner publishes.
   - But two things go out earlier. The test packages of this public repository hold the program today (14 days each,
     for anyone signed in to GitHub). From this plan's first push on they hold libdvdcss's source too, and so does a
     release. If that should wait for the lawyer as well, the push of Task 6 waits.
   - Or accept it without asking, as MKVToolNix's author does with the same program.
   - Or build our own `mkvmerge` without it. MKVToolNix has a switch for that (`--without-dvdread`). It means building
     Boost, Qt's core and nine or so more libraries in CI, a proof on the Windows machine, and the same again at every
     update. Most of this plan would still be needed. It would get a plan of its own.
   - Leaving `mkvmerge.exe` out would go against decision D17: users install nothing by hand but MakeMKV.
   - **Answer: as recommended.** The official program stays, this plan is built, and a lawyer answers before the tag of
     release 0.1. The owner did not say that the push of Task 6 should wait for the lawyer; Stop 4 asks for that push by
     name and says again that libdvdcss's source goes out with it.
2. **`mkvmerge.exe` also holds OpenSSL, which step 4's plan did not list. Send its author a question?** MKVToolNix is
   under the GPL 2, OpenSSL under the Apache License 2.0, and the Free Software Foundation holds that the two do not go
   together in one program. The author can speak for his own code; parts of MKVToolNix and libdvdread belong to others.
   - **Recommended: the owner sends the note at the end of this plan, and release 0.1 does not wait for the answer.**
     The risk: if the two licences do conflict, lazymkv passes on a program that it has no clear permission to pass on.
     The question goes to the lawyer of question 1 too, if there is one.
   - Or wait for the answer before release 0.1, or send nothing.
   - The two questions hang together: a `mkvmerge` of our own (question 1) could probably leave OpenSSL out as well.
   - **Answer: as recommended.** The owner sends the note; release 0.1 does not wait for the reply.
3. **When does building start?** This plan changes files that pull request krcm0209/lazymkv#100 changes.
   - **Recommended: after that pull request is merged.**
   - **Answer: as recommended.**
4. **May the sources be downloaded on the development machine, about 90 MB, to write and try the script?** That is
   the small libraries, the recipes and MKVToolNix's two archives. Boost, OpenSSL and Qt (306 MB) are left out there; CI
   fetches everything.
   - **Recommended: yes.** No means that each try is a push and a CI run.
   - **Answer: yes,** so Stop 3 is passed.
5. **How is it built?**
   - **Recommended: subagent-driven,** a fresh reviewer for each task. A wrong licence list is a mistake that no user
     would report.
   - **Answer: as recommended.**

## What was found (read on 2026-12-28)

The program looked at is `mkvmerge.exe` out of an earlier dry-run package, SHA-256 `e95ad4c9…`, the value step 4's notes
give for MKVToolNix's own archive. "Recipes" are the author's copy of the MXE build recipes,
`https://codeberg.org/mbunkus/mxe`, branch `master-20261101-a6738d9d9-qt-12-0`, commit
`122c9fd6c09ed837d9b307d74ca9ed4e0d8ca490`.

- **The program names its recipes.** It holds the folder name `/opt/mxe/usr-master-20261101-a6738d9d9-qt-12-0/` 64
  times. The recipes' `build.sh` names that folder after the branch. The branch's last commit is from 2026-11-07 and the
  program from 2026-11-22. This settles the branch, which step 4's plan left open. That its last commit is the one that
  built the program is an inference, and the note to the author asks it.
- **libdvdcss is in the program,** with texts out of its own files: `disc reports copyright information 0x%x`, `This
  file is a cache directory tag created by libdvdcss.` and the setting `DVDCSS_METHOD`.
- **OpenSSL 4.1.0 is in the program.** The recipe for Qt's core asks for it. Step 4's plan missed it.
- **zstd is in it, cmark is not** (no text of it, and only the graphical program uses it).
- **Every version the program tells is the recipes' version.** Six libraries tell none; for them the branch name counts.

| `name` | Version | Bytes | Licence | What the program holds (`marks`) |
|---|---|---|---|---|
| `boost` | 1.92.0 | 199,030,664 | BSL-1.0 | `include/boost/multiprecision/gmp.hpp` under the branch's folder; no version |
| `qt6-qtbase` | 6.12.0 | 51,220,268 | GPL-2.0-only, of the choices Qt gives | `Qt 6.12.0 (x86_64-little_endian-llp64 static release build` |
| `openssl` | 4.1.0 | 55,738,000 | Apache-2.0 | `OpenSSL Default Provider`; `4.1.0` |
| `pcre2` | 10.49 | 2,185,271 | BSD-3-Clause with an exception | `10.49 2026-09-28` |
| `zstd` | 1.5.7 | not told | BSD-3-Clause, of its two | `Restored data doesn't match checksum`; `1.5.7` |
| `zlib` | 1.3.2 | 1,320,064 | Zlib | ` deflate 1.3.2 Copyright` |
| `flac` | 1.5.0 | 1,078,872 | BSD-3-Clause (the library) | `reference libFLAC 1.5.0 20250211` |
| `ogg` | 1.3.6 | 604,469 | BSD-3-Clause | none: it has no text of its own, see LS-R2 |
| `vorbis` | 1.3.7 | 1,658,963 | BSD-3-Clause | `Xiph.Org libVorbis 1.3.7` |
| `gmp` | 6.3.0 | 2,094,196 | GPL-2.0-or-later, of its two | `GNU MP assertion failed: %s`; no version |
| `gettext` | 1.0 | 10,261,665 | LGPL-2.1-or-later (libintl) | `nplurals=`; no version |
| `libiconv` | 1.19 | 5,921,103 | LGPL-2.1-or-later (the library) | `STRK1048-2002`; no version |
| `libdvdread` | 6.1.3 | 395,439 | GPL-2.0-or-later | `/libdvdread-6.1.3/src/ifo_read.c` |
| `libdvdcss` | 1.4.3 | 388,404 | GPL-2.0-or-later | `cache directory tag created by libdvdcss`; no version |
| `mingw-w64` | 14.0.0 | 11,163,292 | its own notices | `/mingw-w64-v14.0.0/mingw-w64-crt/` |

Versions and hashes are the recipes', sizes the servers'. The licence column is general knowledge, except for Qt's,
FLAC's and those named in the repositories' own files; Task 2 holds each to the text in its archive. Together 343 MB,
zstd (a few MB) not counted; with the recipes about 360 MB in one file.

A mark must not stand in MKVToolNix's own source, or in another library's, or it proves nothing. The marks above were
looked for in MKVToolNix's `src/` and `lib/` on 2026-12-28: only `4.1.0` is there, in the change log of `fmt`, which is
no part of a program.

## This plan's rulings (LS-R1 to LS-R9)

Each is the plan's own call, with its cost if wrong. None is the owner's until the owner says so.

- **LS-R1 (the list).** `mkvtoolnix.library_sources` stays a list, as the gate asks, with more in each entry (Task 1).
  Beside it stand `recipes`, `not_inside` and `own_libraries`. `gate.sh` does not change its judgement.
- **LS-R2 (three checks).** The list must agree with the recipes (version and hash), with the program (the marks), and
  with itself: whatever a listed library's recipe needs is listed too, or is in `not_inside` with a reason. The third
  check is the one that would have found OpenSSL. Cost: a mark is text, and proves that some code of the library is
  there, not all of it. `ogg` has no mark: its four bytes `OggS` stand in MKVToolNix's own code too. Its entry says so
  in `why` and rests on the recipes of `flac` and `vorbis`, which need it.
- **LS-R3 (one file).** `mkvmerge-<version>-library-sources.tar` holds the archives as their publishers made them, the
  recipes as `mxe-<first nine digits of the commit>.tar`, `SOURCES.txt` and `README.txt`. It is not compressed again,
  and no archive is trimmed, so each can be held to its publisher's hash. Cost: 199 MB of Boost for the parts in use.
- **LS-R4 (all recipes).** The whole tree at that commit goes in, not only the fifteen recipes and their patches: the
  makefiles use each other. It is pinned by its commit, and by the hash of what `git archive` makes of it.
- **LS-R5 (the compiler's parts).** The source of mingw-w64 is attached and its notices are given: 11 MB is cheaper than
  an argument on whether the GPL excepts it. GCC's runtime libraries come under GCC's own exception, so there is a
  notice (`gcc-runtime-copyright.txt`, in the zip already) and no source, as for FFmpeg and the menu driver.
- **LS-R6 (one file of texts).** The licence texts go into one file, `licenses\mkvmerge-libraries.txt`, a block for
  each library, so the zip's list grows by one name and not by twenty. The eight libraries inside MKVToolNix's own
  archive get their blocks there too: the zip lacks their texts today. So do two parts of its own `src/` that come from
  others and that its README does not list: the Base64 functions (MIT) and the MPEG parser (GPL 2 or later).
- **LS-R7 (the assembly's half of the lock).** The check of MR4-E6 is replaced by the attaching. An empty or missing
  list fails the assembly from now on, dry runs too. The assembly unpacks the archive and hashes every file in it
  against the manifest. So the list and what is attached cannot differ.
- **LS-R8 (two artifacts).** The dry run uploads the big file as an artifact of its own,
  `lazymkv-release-library-sources`, so the package that is copied to a test machine stays at 93 MB. A release then has
  twelve files, and `SHA256SUMS` names the eleven others. The publish job fetches both artifacts and checks
  `SHA256SUMS`, which fails when the big file is not there. Cost: whoever checks the small artifact alone needs
  `sha256sum --check --ignore-missing`.
- **LS-R9 (the cache).** The downloads are cached, saved from `main` only, under a key made of the list itself. Every
  file is hashed on each use. Cost: about 0.4 GB of the repository's 10 GB; 2.9 GB are in use. Until the list is on
  `main`, every push of its pull request fetches everything again, so pushes are few.

## When the list and the program differ

For 104.0 they do not. At the next change of the MKVToolNix pin they will, and the job then fails, so no package is
made.

| What differs | What the job says | What to do |
|---|---|---|
| The program names another branch | `mkvmerge.exe names the recipe folders <found>, not usr-<branch>` | pin that branch and its commit |
| A version in the recipes | `<name>: the recipe says <version> <sha256>, the manifest <version> <sha256>` | take the recipe's |
| A mark is missing | `mkvmerge.exe does not hold <name>'s mark "<mark>"` | look in the program: another version, or not in it any more |
| A library nobody listed | `<name> needs <other>, which is neither in library_sources nor in not_inside` | look in the program, then list it on one side |
| A folder under MKVToolNix's `lib/` that nobody listed | `mkvtoolnix-<version> holds lib/<folder>, which own_libraries does not name` | list it, with its text |
| The program names no branch, or the branch is gone | the first line, or `git` fails | ask MKVToolNix's author; the owner sends it. No release with the new version until then |

## Size and time

- A release page: one more file of about 360 MB; GitHub allows 2 GB a file. The zip grows by one text file.
- The new job runs beside the FFmpeg job, which takes six minutes, so it should add no waiting. It fetches about 400 MB,
  with MKVToolNix's two archives, on every push until the list is on `main`, and nothing after that while the cache
  holds.
- Each Release run keeps the big file once for 14 days; the copy that passes between the two jobs is kept one day.
- The package job (12 minutes of an 18-minute run on 2026-12-28) gets the big file, hashes it and uploads it again.
  Estimate: one to two minutes. Not measured; Task 6 writes down the real numbers.
- **No digest moves.** The three `inputs-digest.sh` scripts were run on the tree of pull request krcm0209/lazymkv#100
  with the `mkvtoolnix` block as it is and changed: FFmpeg `9304a35e…`, menu runtime `62f2a6b8…` and launcher
  `1ed27920…` both times. No proof on the Windows machine is owed for this work.

## Global Constraints

- The three digests stay `9304a35ef1b122ee23d6edbc17de72706467b005c4588d87f861966372d22aab`,
  `62f2a6b80b28c53a09771c8c18b501bf6b1f2f00ebbcbfba6f082f5057676131` and
  `1ed27920dcd7efb88c706d10d50a6ded85a1957a24c36cb7a82e03edf8bb337d`.
- `mkvmerge.exe` is shipped unchanged, and no source archive is changed.
- Nothing is fetched without a hash that is checked before use.
- Scripts: `set -euo pipefail` in bash; every jq output through `tr -d '\r'`; PowerShell files are ASCII. LF line ends.
- Actions are pinned by tag. No step writes an event value into a script.
- No Rust is compiled on the development machine: CI runs `crates/fake-tools`' tests. A test is still written first; the
  implementer checks by reading, and with `grep` for a test that only reads text, that it fails on the old file.
- Nothing private in the repository: no disc title, job, host, path or user name.
- Commits are signed as the owner. No commit and no pull request text names an agent.

## Review Focus

1. **The MKVToolNix pin is changed and the list forgotten.** Expected: no package, and a sentence that names what
   differs (Task 1, cases 5 to 8).
2. **A library is inside that nobody listed,** as OpenSSL was. Expected: the check names it (Task 1, case 8).
3. **A server is down, or serves other bytes.** Expected: the job names the file and stops; a file with a wrong hash in
   the cache is fetched again, never used (Task 1, cases 2 and 3).
4. **Everything is green and the release page lacks the big file.** Expected: the publish job stops, before
   the draft is made and after it (Task 4).
5. **A licence text is missing, empty or not readable as UTF-8,** and `lazymkvctl licenses` breaks on the user's
   machine. Expected: the job names the text and stops (Task 2, cases 3 and 4).

## File structure

| File | What it is for after this work |
|---|---|
| `packaging/mkvmerge/libraries.sh` (create) | `list`, `fetch`, `check` and `bundle` over the manifest |
| `packaging/mkvmerge/selftest.sh`, `fixtures/` (create) | its cases, over a made-up manifest, program, recipes and archives |
| `packaging/tools.json` | the filled list |
| `packaging/release/assemble.ps1`, `tree.ps1` | the attaching; 32 files |
| `packaging/release/gate.sh`, `gate-selftest.sh` | comments only |
| `.github/workflows/mkvmerge-libraries.yml` (create), `release.yml` | the job; its call; two artifacts |
| `crates/fake-tools/tests/scripts.rs` | the pins of the lists and of the order |
| `docs/phase2/mkvmerge-library-sources.md` (create) and the documents of Task 5 | the notes |

---

### Task 0: The stops

- [x] **Stop 1:** the owner approved this plan and answered the five questions. Write the answers under the questions.
- [ ] **Stop 2:** pull request krcm0209/lazymkv#100 is merged. Bring this branch up to `main` and check that
  `assemble.ps1` still holds the MR4-E6 check and `gate.sh` still holds `library_sources_listed`.
- [x] **Stop 3 (Task 1):** the downloads on the development machine, if question 4 is a yes.
- [ ] **Stop 4 (Task 6):** the push and the pull request, asked by name.

### Task 1: The list, and the check against recipes and program

**Files:** create `packaging/mkvmerge/libraries.sh`, `packaging/mkvmerge/selftest.sh`,
`packaging/mkvmerge/fixtures/tools.json`, `packaging/mkvmerge/fixtures/SOURCES.txt`; modify `packaging/tools.json`; test
`crates/fake-tools/tests/scripts.rs`.

**Interfaces — produces:**

- The manifest's form, all inside `mkvtoolnix`:

```json
"recipes": { "branch": "master-20261101-a6738d9d9-qt-12-0",
             "commit": "122c9fd6c09ed837d9b307d74ca9ed4e0d8ca490",
             "url": "https://codeberg.org/mbunkus/mxe", "sha256": "<of mxe-122c9fd6c.tar>" },
"library_sources": [
  { "name": "openssl", "version": "4.1.0", "recipe": "src/openssl.mk", "file": "openssl-4.1.0.tar.gz",
    "url": "https://github.com/openssl/openssl/releases/download/openssl-4.1.0/openssl-4.1.0.tar.gz",
    "sha256": "50c17baf54cb008f6ce42d50deb4b28050a1aad711636cabd4b241c7e90cc2fd",
    "marks": ["OpenSSL Default Provider", "4.1.0"], "licence": "Apache-2.0", "texts": ["LICENSE.txt"] } ],
"not_inside": [ { "name": "cmark", "why": "only the graphical program uses it", "marks": ["CommonMark"] },
                { "name": "pthreads", "why": "a name only", "marks": [], "instead": "mingw-w64" } ],
"own_libraries": [ { "name": "libEBML", "folder": "lib/libebml", "licence": "LGPL-2.1-or-later",
                     "texts": ["lib/libebml/LICENSE.LGPL"] } ]
```

  An entry of `library_sources` with empty `marks` has a `why`; `ogg` is the only one. A `not_inside` entry with
  `instead` stands for that library, which must then be in `library_sources`.

- `libraries.sh list` prints one line `<sha256>  <file>` for each entry in the manifest's order, then the recipes' line.
- `libraries.sh fetch <downloads>` leaves there every listed file, `mxe-<commit9>.tar`, and MKVToolNix's portable
  archive and source under the last part of their addresses. A file whose hash is right is kept, any other is fetched
  again. At most four downloads at a time, with `--retry 3 --retry-all-errors`.
- `libraries.sh check <downloads> <mkvmerge.exe>` prints every problem in the words of "When the list and the program
  differ" and exits 1, or prints `mkvmerge.exe and the recipes agree with the list: <n> libraries` and exits 0.
- A broken manifest is exit 2. `MANIFEST` names the manifest, as in `gate.sh`.

**The values.** `library_sources` holds the fifteen rows of the table above, in its order. `recipe` is `src/<name>.mk`,
but `src/qt/qt6/qt6-qtbase.mk` for Qt. `version` and `sha256` are copied from the recipe at the pinned commit. The
addresses are the recipes' own, with three that need care: zlib's is `ffmpeg.zlib.url`, zstd is
`https://github.com/facebook/zstd/archive/v1.5.7.tar.gz` with `file` `zstd-1.5.7.tar.gz`, and mingw-w64 is
`https://downloads.sourceforge.net/project/mingw-w64/mingw-w64/mingw-w64-release/mingw-w64-v14.0.0.tar.bz2`. `file` is
else the address's last part. `not_inside`:

| `name` | `why` | `marks` |
|---|---|---|
| `cmark` | only the graphical program uses it | `CommonMark` |
| `bzip2`, `expat` | only parts of Boost that mkvmerge does not use need them | `bzip2`; `expat_` |
| `freetype`, `harfbuzz`, `jpeg`, `libpng`, `mesa` | only Qt's graphical parts need them | `QGuiApplication` for each |
| `qt6-qtmultimedia` | only the graphical program uses it | `QtMultimedia` |
| `qt6` | a name for all parts of Qt; `instead` is `qt6-qtbase` | none |
| `pthreads` | a name only; the code is mingw-w64's winpthreads, so `instead` is `mingw-w64` | none |

All these marks were looked for on 2026-12-28 and are not in the program.

- [ ] **Step 1: Write `selftest.sh` and the fixtures.** The fixture manifest has two libraries, `made-a` (needs
  `made-b`) and `made-b`, one `not_inside`, one `own_libraries`. The script makes the archives, a recipes repository
  with the two `.mk` files and a `build.sh` (its needs on two lines, `=` and `+=`, as in the real one), and a made-up
  program in a temporary folder, and fills their hashes and `file://` addresses into a copy of the manifest. It needs no
  network. Cases, each with its exact output and exit status:
  1. `list` over the fixture equals `fixtures/SOURCES.txt` byte for byte.
  2. `fetch` into an empty folder leaves all five files; a second `fetch` with the addresses gone still passes.
  3. A file of the right name and wrong bytes is replaced; an address that serves wrong bytes is exit 1 and names it.
  4. `check` over the matching set exits 0 with `… agree with the list: 2 libraries`.
  5. The program names `usr-master-other`: exit 1 and the first sentence of the table.
  6. The recipe's version differs, and in another run its hash: exit 1 and the second sentence.
  7. A mark is taken out of the program: the third. A `not_inside` mark is put in: exit 1 and
     `mkvmerge.exe holds "<mark>", and <name> is in not_inside`.
  8. `made-a`'s recipe needs `made-c` too: the fourth sentence. The same for a new name in `build.sh`'s
     `MKVTOOLNIX_DEPENDENCIES`, once on the `=` line and once on the `+=` line, with `mkvmerge` in place of `<name>`. A
     `not_inside` entry whose `instead` is not listed: `<name> stands for <other>, which library_sources does not list`.
  9. Two problems at once: both lines are printed.
  10. An entry without `file`, two entries of one `file`, a `file` with a `/`, a `not_inside` entry without `why`, a
      listed entry with empty `marks` and no `why`: exit 2.
- [ ] **Step 2: Run it.** `bash packaging/mkvmerge/selftest.sh`. Expected: it fails, `libraries.sh` is missing.
- [ ] **Step 3: Write `libraries.sh` with `list`, `fetch` and `check`.** What the cases leave open:
  - The recipes: `git init`, `git fetch --depth 1 <url> <commit>`, then
    `git archive --format=tar --prefix=mxe-<commit9>/ <commit>`. The hash of that file is `recipes.sha256`.
  - A recipe's fields are its lines `$(PKG)_VERSION :=`, `$(PKG)_CHECKSUM :=` and `$(PKG)_DEPS :=`, the last with its
    continued lines joined. In the needs, `cc`, everything from the first `$(if` on, and words that begin with `$(` are
    left out: they are the compiler, the shared build and the build machine's own tools.
  - The program's own needs: in the recipes' `build.sh` the words of every line that begins with
    `MKVTOOLNIX_DEPENDENCIES=` or `MKVTOOLNIX_DEPENDENCIES+=`. Today `qt6` and `qt6-qtmultimedia` stand on the second.
  - The program's folders: `LC_ALL=C grep -aoE 'usr-master-[A-Za-z0-9._-]+' | sort -u` must give one line,
    `usr-<branch>`. Marks: `LC_ALL=C grep -aqF -- "$mark"`.
- [ ] **Step 4: Fill `packaging/tools.json`** and run `fetch` and `check` for real (Stop 3; without it, in Task 6's
  first run). For the real run on the development machine, make a copy of the manifest without `boost`, `openssl` and
  `qt6-qtbase`, for `fetch` alone; `check` needs only the recipes and the program and takes the whole list. Expected:
  `mkvmerge.exe and the recipes agree with the list: 15 libraries`.
- [ ] **Step 5: Add the test `the_manifest_lists_each_library_once`** to `scripts.rs`, on every system: fifteen entries;
  `name` and `file` each once; no name on both sides; each with a non-empty `licence` and `texts`, and with
  `marks` or a `why`; `zlib`'s `url` and `sha256` equal `ffmpeg.zlib`'s.
- [ ] **Step 6: Run** the self-test, `shellcheck` on both scripts, `bash packaging/release/gate-selftest.sh` (still
  `104 passed`) and the three `inputs-digest.sh`. Expected: all pass, the three digests of the Global Constraints.
- [ ] **Step 7: Commit** `build: list the libraries inside mkvmerge.exe and check the list against the program`.

### Task 2: The two files a release gets

**Files:** modify `packaging/mkvmerge/libraries.sh`, `packaging/mkvmerge/selftest.sh`, `packaging/tools.json` (`texts`).

**Interfaces — consumes:** `list` and a filled `<downloads>`. **Produces:** `libraries.sh bundle <downloads> <out>`,
which leaves in the empty or missing folder `<out>` exactly `mkvmerge-<version>-library-sources.tar`, with one top
folder of that name without `.tar`, and `mkvmerge-libraries.txt`.

`README.txt`, with the manifest's values in place of the words in angle brackets:

```text
These are the sources of the libraries inside mkvmerge.exe <version>, the official 64-bit Windows program of MKVToolNix,
which lazymkv ships unchanged. Each archive is the one that the author's build recipes name, unchanged. SOURCES.txt
lists them with their SHA-256 values.
The recipes and their patches are in mxe-<commit9>.tar: <url>, branch <branch>, commit <commit>.
MKVToolNix's own source is a file of its own in the same release: mkvtoolnix-<version>.tar.xz.
```

`mkvmerge-libraries.txt`: a first paragraph (which program, that the sources are in
`mkvmerge-<version>-library-sources.tar`, that the program also holds parts of GCC's runtime libraries, whose notice is
`gcc-runtime-copyright.txt`), then for each entry of `library_sources` and then of `own_libraries` a block: a line of 80
`=`, `<name> <version>`, `Licence: <licence>`, `Source: <file>` (for the second kind `inside
mkvtoolnix-<version>.tar.xz`), and each text's bytes under a line `--- <path> ---`.

- [ ] **Step 1: Add the cases.** 1. The archive holds the top folder with exactly the listed files, the recipes,
  `SOURCES.txt` equal to `list` and `README.txt`. 2. The texts' file for the fixture has both kinds of block in order,
  each text byte for byte. 3. A path in `texts` that its archive lacks, and an empty text: exit 1, `<name>: <file> holds
  no text <path>`. 4. A text that is not UTF-8: exit 1, `<name>: <path> is not UTF-8`. 5. A download with a wrong hash:
  exit 1, and no file in `<out>`. 6. A folder more under `lib/` in MKVToolNix's source than `own_libraries` names: exit
  1 and the sentence of the table.
- [ ] **Step 2: Run the self-test.** Expected: the new cases fail.
- [ ] **Step 3: Write `bundle`.** `texts` are paths below the archive's one top folder. `own_libraries` are read from
  MKVToolNix's source archive, whose folders directly under `lib/` must be exactly the `folder` values. gettext's
  archive is `.tar.lz`, so the runner needs `lzip` (Task 4).
- [ ] **Step 4: Fill `texts`,** each path looked up in the archive itself. Start from what the projects' repositories
  show: `boost` `LICENSE_1_0.txt`; `openssl` `LICENSE.txt`; `pcre2` `LICENCE.md`; `zstd` `LICENSE`; `flac`
  `COPYING.Xiph`; `ogg`, `vorbis`, `libdvdread`, `libdvdcss` `COPYING`; `zlib` `LICENSE`. For `gmp` the text of the GPL
  2, for `gettext` the one of `gettext-runtime/intl`, for `libiconv` the library's, for `mingw-w64` the runtime's and
  winpthreads'. For `qt6-qtbase`: `LICENSES/GPL-2.0-only.txt`, `LICENSES/Unicode-3.0.txt`, `LICENSES/Apache-2.0.txt`
  (the MIME data), and for the parts of others in Qt's core the licence files under `src/3rdparty/` of `blake2`,
  `double-conversion`, `easing`, `rfc6234`, `sha3` and `tinycbor`, and the files `qt_attribution.json` of these, of
  `md4`, `md5`, `sha1` and `siphash`, and of `src/corelib/global`, `src/corelib/mimetypes/3rdparty` and
  `src/corelib/text`: some name the copyright holder and nothing else does. `own_libraries` are the eight of
  MKVToolNix's README, part 6: avilib, libEBML, libMatroska, librmff, nlohmann's JSON, pugixml, utf8-cpp and fmt; avilib
  has no text of its own and names `COPYING`. Two more have no `folder`: `base64`, MIT, text `src/common/base64.cpp`
  (the licence is its first comment), and `mpegparser`, GPL-2.0-or-later, texts `src/mpegparser/M2VParser.cpp` and
  `COPYING`. The implementer looks through the first comments of MKVToolNix's `src/` for further names of others, and
  lists what the program holds.
- [ ] **Step 5: Hold the licence column to the texts.** For each of the 25 blocks the implementer opens the text and
  confirms or corrects `licence`; the reviewer does the same from the archives, not from the plan. Where only CI has the
  archive (Boost, OpenSSL, Qt), it is done on Task 6's artifact.
- [ ] **Step 6: Run** the self-test and `shellcheck`. Expected: pass.
- [ ] **Step 7: Commit** `build: one archive of the libraries' sources and one file of their licences`.

### Task 3: The assembly attaches them

**Files:** modify `packaging/release/assemble.ps1`, `packaging/release/tree.ps1`, `packaging/release/gate.sh` and
`gate-selftest.sh` (comments), `crates/fake-tools/tests/scripts.rs`.

**Interfaces — consumes:** the two files of Task 2. **Produces:** the parameter `-MkvmergeLibraries <dir>` (mandatory),
and in `tree.ps1` `Get-LibrarySourcesText($Manifest)`, which returns what `libraries.sh list` prints.

- [ ] **Step 1: Write the tests.**
  - `the_assembly_refuses_listed_library_sources` becomes `the_assembly_attaches_the_library_sources` (textual, every
    system). It holds that the text `does not attach them yet` is gone; that right after the manifest is read an empty
    or missing list throws `mkvtoolnix.library_sources lists nothing, and a release attaches the sources of the
    libraries inside mkvmerge.exe`; that the comparison with `Get-LibrarySourcesText` and the hashing of the unpacked
    files come before the first `Copy-Bytes` into `$Out`; and that `$wanted` holds the archive's name.
  - `the_library_sources_text_is_the_scripts` (Windows): `Get-LibrarySourcesText` over
    `packaging/mkvmerge/fixtures/tools.json` equals `fixtures/SOURCES.txt` byte for byte, compared inside PowerShell as
    `the_assembly_writes_the_runtime_file_byte_for_byte` does.
  - `the_release_list_holds_thirty_one_files` becomes `…_thirty_two_files`: 32 in all, 19 in `licenses\`, with
    `licenses\mkvmerge-libraries.txt`.
- [ ] **Step 2: Check** with `grep` that each textual test fails on the old files.
- [ ] **Step 3: Change `assemble.ps1`.** The folder must hold exactly the two files, no link. Unpack the archive with
  7-Zip into `unpacked\mkvmerge-libraries`; its `SOURCES.txt` must equal `Get-LibrarySourcesText`; every named file must
  have its hash; besides them only `SOURCES.txt` and `README.txt` may be there. Each failure names the file: `the
  archive of the library sources holds another list than packaging/tools.json`, `… lacks <file>`, `… holds <file>, which
  the list does not name`, `<file> in it has SHA-256 <got>, not the manifest's <want>`. Then: a sixth line in
  `licenses\SOURCES.txt`; `mkvmerge-libraries.txt` into `licenses\` and `$bundledTexts`; the archive into `$Out` and
  `$wanted`, which makes eleven assets and `SHA256SUMS`. Correct the counts, in the comments (twelve files in `-Out`)
  and in the two thrown messages (`not the eighteen files`, now nineteen; `not the ten assets`, now eleven), and drop
  the comments on MR4-E6.
- [ ] **Step 4: Change `tree.ps1`** (32 files, the new name and function) **and the comments of `gate.sh` and
  `gate-selftest.sh`** that describe the assembly's half: it now attaches what is listed and fails on an empty list.
- [ ] **Step 5: Run** `bash packaging/release/gate-selftest.sh` (`104 passed`) and check that the PowerShell files are
  ASCII.
- [ ] **Step 6: Commit** `build: a release attaches the sources of the libraries inside mkvmerge.exe`.

### Task 4: The workflows

**Files:** create `.github/workflows/mkvmerge-libraries.yml`; modify `.github/workflows/release.yml`,
`crates/fake-tools/tests/scripts.rs`.

**Interfaces — produces:** the artifact `mkvmerge-libraries` (the two files of Task 2), and the release's two artifacts
`lazymkv-release-dry-run` (eleven files) and `lazymkv-release-library-sources` (one file).

- [ ] **Step 1: Write the tests** (textual, every system). In `the_release_workflow_builds_the_launcher_first_and_alone`
  the `needs:` line becomes `needs: [ffmpeg, menu-runtime, mkvmerge-libraries]`. New,
  `the_release_workflow_attaches_the_library_sources`: the call of `mkvmerge-libraries.yml` stands once; its path is in
  the `paths:` list; the assembly gets `-MkvmergeLibraries`; the first upload's paths leave out
  `mkvmerge-*-library-sources.tar`, the second holds only it, both with `if-no-files-found: error`; the publish job
  downloads both artifacts into one folder before `sha256sum --check --strict SHA256SUMS`, and that line comes before
  `gate.sh publish`; after `gh release create` the draft's asset names are compared with the folder's.
- [ ] **Step 2: Write the new workflow.** `on: workflow_call`, `workflow_dispatch`, and `push` to `main` with the paths
  `packaging/tools.json`, `packaging/mkvmerge/**` and the workflow itself (a pull request runs it through
  `release.yml`). `ubuntu-24.04`, `contents: read`, 30 minutes. Steps: checkout; `sudo apt-get install -y lzip`; the
  self-test; restore the cache with the key `mkvmerge-libraries-<SHA-256 of what libraries.sh list prints>`; `fetch`;
  save the cache only on a miss and on `refs/heads/main`; `7z e` of `mkvmerge.exe` out of the portable archive; `check`;
  `bundle`; upload with `compression-level: 0` and one day (a package job that is run again later needs this job run
  again too).
- [ ] **Step 3: Change `release.yml`:** the job `mkvmerge-libraries` that calls it, the download, the parameter, the two
  uploads (the big one with `compression-level: 0` and 14 days), the second download in the publish job, and the
  comments. After `gh release create`, the same step reads the names with `gh release view "$GITHUB_REF_NAME" --json
  assets --jq '.assets[].name'`, sorts them, and fails if they are not the folder's twelve: an upload that breaks off
  can leave a draft that lacks files. The job's limit goes from 15 to 30 minutes.
- [ ] **Step 4: Check** the tests by reading, and run `bash packaging/release/gate-selftest.sh` and the three digests.
- [ ] **Step 5: Commit** `ci: build, check and attach the sources of mkvmerge's libraries`.

### Task 5: The documents

**Files:** create `docs/phase2/mkvmerge-library-sources.md`; modify the phase 2 design (parts 11.4, 11.5, and 15's item
21), `docs/phase2/engine.md` (the dry run's line, T6-R11), `docs/menu-agent/runtime-step-4-release.md`,
`CONTRIBUTING.md`.

- [ ] **Step 1: Write the notes:** the findings, the owner's answers, the rulings as built, every fixed sentence, "When
  the list and the program differ" as the steps for the next change of the MKVToolNix pin, and what was not proven.
- [ ] **Step 2: Change the others.** Design 11.4: the new asset, the new licence file, "It is not done" replaced, and
  that libdvdcss and OpenSSL were read in the program. 11.5: 32 files, 19 in `licenses\`, the third called workflow.
  Item 21: done, with the date. Step 4's notes: under MR4-E6 and in "Not step 5's", that this work replaced it; the old
  counts stay, as they are of that package. `CONTRIBUTING.md`: the third refusal and its last sentence, "Today all three
  hold", the first kind of pin, and the files of a new MKVToolNix version.
- [ ] **Step 3: Check** with `grep -rnE '31 files|eighteen|ten assets|the eleven|eleven files|does not attach|all three
  hold' docs packaging .github CONTRIBUTING.md` that each hit left is a record of an earlier package.
- [ ] **Step 4: Commit** `docs: the sources of the libraries inside mkvmerge.exe`.

### Task 6: The first package, and the review

- [ ] **Step 1: Stop 4,** then push and open the pull request.
- [ ] **Step 2: When CI has run, read it.** The new job says `… agree with the list: 15 libraries`. The Release run made
  both artifacts, and its smoke run ended with `SMOKE-DONE status=ok`. The test counts of the three systems. Write down
  the real times and sizes beside this plan's estimates.
- [ ] **Step 3: Look at the package file by file,** after the owner's yes to the download (about 93 MB and 360 MB):
  `SHA256SUMS` holds for eleven files over both artifacts; the zip has 32 files; the six lines of `SOURCES.txt`; every
  archive inside the big file has the recipe's `$(PKG)_CHECKSUM`; the 25 blocks of `mkvmerge-libraries.txt` against the
  archives; no private name in any text.
- [ ] **Step 4: One review of the whole branch** by a fresh reviewer on Opus, who gets the diff, this plan and the
  package, and is asked for one thing above all: a library, a licence text or a notice that is missing.
- [ ] **Step 5: Report** to the owner: the pull request, the numbers, the answers still open (questions 1 and 2), and
  that after the merge only the two `verified` records, the version and the tag stand before release 0.1.

---

## The note to MKVToolNix's author (a draft, not sent)

> Hello, and thank you for MKVToolNix. I ship the unchanged mkvmerge.exe of your 64-bit Windows build of 104.0 with an
> open-source program of mine, and I want to attach the full sources that belong to it.
>
> Two short questions:
>
> 1. By the paths inside the program it was built with your MXE branch master-20261101-a6738d9d9-qt-12-0. Is commit
>    122c9fd6c the right one to attach?
> 2. The program holds OpenSSL 4.1.0, which comes in through Qt's core. OpenSSL is under the Apache License 2.0, and the
>    FSF does not see that licence as compatible with the GPL 2. Do you allow MKVToolNix to be passed on linked with
>    OpenSSL, as far as your own code goes? One sentence from you would help everyone who ships your build.

## Self-review

- **The task's five points:** 1 is Task 1 and "When the list and the program differ"; 2 is Tasks 1 to 4; 3 is Tasks 2
  and 3; 4 is question 1; 5 is "Size and time".
- **Not certain:** the texts' paths inside the archives (looked up in Task 2, and a wrong one stops the job); the size
  of zstd's archive and of the recipes; the added minutes. That the six libraries without a version are the recipes'
  versions rests on the branch name in the program.
- **Reviewed once by a fresh reviewer** on 2026-12-28, before the owner saw it: thirteen findings, all taken up. One
  check that followed from them changed a third mark (`libiconv`).
- **Not proposed:** a build of `mkvmerge` of our own, and a source archive for GCC.
