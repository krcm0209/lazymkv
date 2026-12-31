# The sources of the libraries inside `mkvmerge.exe`

These are the notes of the work that attaches the sources and the licence texts of the libraries inside `mkvmerge.exe`
to every lazymkv release. The plan is
[`2026-12-28-mkvmerge-library-sources.md`](../superpowers/plans/2026-12-28-mkvmerge-library-sources.md) ("the plan").
The owner decided on 2026-12-27 that the sources are attached
([step 4's plan](../superpowers/plans/2026-12-27-menu-runtime-step-4.md), "The two licence questions"). The notes are
written for the owner, for whoever reads the first run in CI and for whoever changes the MKVToolNix pin next.

**This is a reading of licences and programs by a program. It is not legal advice.**

Some words, as they are used here:

- **`mkvmerge.exe`**: the program of MKVToolNix that lazymkv ships unchanged, out of the official 64-bit Windows
  archive of MKVToolNix 104.0. Its author built it with the libraries inside it ("statically linked").
- **The recipes**: the author's copy of the MXE build recipes. A recipe names a library's version, the SHA-256 of its
  archive and what else it needs.
- **The manifest**: the block `mkvtoolnix` of [`packaging/tools.json`](../../packaging/tools.json).
- **A mark**: a text that `mkvmerge.exe` must hold when a library is in it.
- **The libraries' archive**: `mkvmerge-104.0-library-sources.tar`, their sources.
- **The texts' file**: `mkvmerge-libraries.txt`, their licence texts. A **block** is its part for one library.
- **A ruling**: a decision with its reason and its cost if it is wrong. The plan's are LS-R1 to LS-R9; those made while
  building are LS-E1 to LS-E9.

**The result.** The list is filled, a script checks it and writes the two files, the release workflow calls it, and the
assembly attaches them. **All of it but the publish job ran in CI on 2026-12-28,** on Ubuntu and Windows; the macOS
tests ran later the same day and passed. The test package was looked at file by file. There is no tag and no release.
See "What was not proven" and "The first run in CI".

Since krcm0209/lazymkv#156, merged on 2026-12-30, lazymkv no longer runs `mkvmerge.exe`: FFmpeg does its work
([ffmpeg-replaces-mkvmerge.md](ffmpeg-replaces-mkvmerge.md)). The release still ships the program, so its sources still
belong to it. krcm0209/lazymkv#166 is to take the program out, and then this work is not needed.

## What was built

| Part | Where | What it is |
|---|---|---|
| The list | `packaging/tools.json` | `recipes` (their address is `repository`, not `url`: the action that keeps downloads would fetch a `url` as one file), 15 entries of `library_sources`, 11 of `not_inside`, 11 of `own_libraries` (8 with a `folder`) |
| The script | `packaging/mkvmerge/libraries.sh` | `list`, `fetch`, `check` and `bundle` |
| Its self-test | `packaging/mkvmerge/selftest.sh`, `fixtures/` | 171 cases over made-up files, without a network |
| Its workflow | `.github/workflows/mkvmerge-libraries.yml` | Self-test, fetch, check, write the two files, upload them |
| The release workflow | `.github/workflows/release.yml` | Calls it, uploads two artifacts; the publish job checks the draft |
| The assembly | `packaging/release/assemble.ps1` | A parameter `-MkvmergeLibraries`; attaches the two files |
| The tree's list | `packaging/release/tree.ps1` | 37 files; `Get-LibrarySourcesText` and `Get-LibrarySourcesProblem` for the libraries' archive |
| The gate | `packaging/release/gate.sh` | A comment only |
| The tests | `crates/fake-tools/tests/scripts.rs` | The list, the assembly, the tree and both workflows |

No Rust program changed and no crate was added. This work leaves the three inputs' digests (FFmpeg, the menu runtime,
the launcher) as they were in [step 4's notes](../menu-agent/runtime-step-4-release.md), so it asks for no proof on the
Windows machine. FFmpeg's digest has changed since, on `main`, with a proof of its own
([the notes](ffmpeg-replaces-mkvmerge.md)).

**What a release gets now.** Thirteen files: the zip, the Setup file (since krcm0209/lazymkv#167), six source archives
(MKVToolNix, FFmpeg, zlib, libbluray, FreeType and the libraries' archive), FFmpeg's build settings, the two ocrs models
with their credit, and `SHA256SUMS` over the other twelve. The zip has 37 files, 23 of them in `licenses\`; this work's
is `mkvmerge-libraries.txt`. The list in `licenses\SOURCES.txt` has six lines.

- **The libraries' archive** holds one folder, `mkvmerge-104.0-library-sources`: the 15 archives as their publishers
  made them, the recipes as `mxe-122c9fd6c.tar`, `SOURCES.txt` and `README.txt`. It is not compressed again. By the
  files' sizes it is about 360 MB.
- **The texts' file** holds a first paragraph, the notices and the credit of LS-E9, and 26 blocks: the 15 libraries of
  `library_sources` and the 11 of `own_libraries`, which are inside MKVToolNix's own source. A block gives the
  library's name, its licence, where its source is and its texts, byte for byte.

The texts' file begins with this, and after it come the notices of LS-E9:

```text
These are the licence texts of the libraries inside mkvmerge.exe 104.0, the official 64-bit Windows program of
MKVToolNix, which lazymkv ships unchanged. The sources of those libraries are in
mkvmerge-104.0-library-sources.tar, a file of the same release; those of the libraries in MKVToolNix's own source are
in mkvtoolnix-104.0.tar.xz, another file of it. The program also holds parts of GCC's runtime libraries, whose notice
is gcc-runtime-copyright.txt. The holders of the copyright in the libraries under the GPL and the LGPL are named in
their sources.
```

`README.txt` in the libraries' archive says:

```text
These are the sources of the libraries inside mkvmerge.exe 104.0, the official 64-bit Windows program of MKVToolNix,
which lazymkv ships unchanged. Each archive is the one that the author's build recipes name, unchanged. SOURCES.txt
lists them with their SHA-256 values.
The recipes and their patches are in mxe-122c9fd6c.tar: https://codeberg.org/mbunkus/mxe, branch master-20261101-a6738d9d9-qt-12-0, commit 122c9fd6c09ed837d9b307d74ca9ed4e0d8ca490.
MKVToolNix's own source is a file of its own in the same release: mkvtoolnix-104.0.tar.xz.
```

## What was found (2026-12-28)

The plan's "What was found" has the table of the 15 libraries with their versions, sizes and marks. The program looked
at is the `mkvmerge.exe` of an earlier dry-run package, SHA-256
`e95ad4c93fc8a070ba7e0f2da070c65b2dd98f9660569f3edea717416fb34c4e`.

- **The program names its recipes.** It holds the folder `/opt/mxe/usr-master-20261101-a6738d9d9-qt-12-0/` 64 times,
  and no other folder of that kind. The recipes' `build.sh` names that folder after the branch.
- **Which commit built it is an inference.** The pinned commit, `122c9fd6c`, is the last one of that branch, from
  2026-11-07; the program is from 2026-11-22. The branch's name is what the program holds, not the commit.
- **libdvdcss is in the program**, the library that undoes the copy protection of DVDs. Step 4's plan had read this in
  the recipe only; now texts of libdvdcss's own were found in the program.
- **OpenSSL 4.1.0 is in the program.** The recipe for Qt's core asks for it. Step 4's plan missed it.
- **zstd is in the program and cmark is not.**
- **Every version the program tells is the recipes' version.** Six libraries tell none (Boost, Ogg, GMP, gettext,
  libiconv and libdvdcss); for them the branch's name counts.

## The owner's answers (2026-12-28)

The owner answered the plan's five questions with "Approve as recommended". The plan writes each out. In short:

1. **libdvdcss.** The official program stays, this work is built, and a lawyer answers before the tag of release 0.1.
2. **OpenSSL beside the GPL 2.** The owner sends the note at the end of the plan to MKVToolNix's author. Release 0.1
   does not wait for the answer.
3. **When to build.** After pull request krcm0209/lazymkv#100 was merged.
4. **Downloads on the development machine.** Yes.
5. **How to build.** Task by task, each with a review of its own.

## The plan's rulings (LS-R1 to LS-R9), as built

None of them is the owner's beyond the five answers above. The plan gives each with its cost.

- **LS-R1 (the list).** As planned. `library_sources` stays a list with more in each entry; `recipes`, `not_inside` and
  `own_libraries` stand beside it. The gate judges it as before.
- **LS-R2 (three checks).** The list must agree with the recipes, with the program and with itself. As planned, but how
  the recipes are read changed: LS-E1. `ogg` has no mark; its entry says why.
- **LS-R3 (one file).** As planned.
- **LS-R4 (all recipes).** As planned: the whole tree of the commit, 1,329 files, 13,834,240 bytes, pinned by the
  SHA-256 of what `git archive` makes of it.
- **LS-R5 (the compiler's parts).** As planned: mingw-w64's source is attached; for GCC's runtime libraries there is the
  notice and no source.
- **LS-R6 (one file of texts).** As planned, with one library more and other texts: LS-E2 and LS-E3.
- **LS-R7 (the assembly's half of the lock).** As planned, and stricter: LS-E7.
- **LS-R8 (two artifacts).** As planned: `lazymkv-release-dry-run` holds eleven files, twelve since the Setup file is
  among them, and `lazymkv-release-library-sources` the libraries' archive alone, both for 14 days. The publish job does
  more than planned: LS-E6.
- **LS-R9 (the cache).** As planned, except the key: LS-E5.

## Rulings made while building (LS-E1 to LS-E9)

- **LS-E1 (how a recipe's needs are read).** Every line that assigns to `$(PKG)_DEPS`, or in `build.sh` to
  `MKVTOOLNIX_DEPENDENCIES`, is read by itself, indented or not. Only make's balanced `$(...)` groups are taken out,
  with what is glued to them; `cc`, the compiler, and `$(PKG)_DEPS_$(BUILD)`, the build machine's own needs, are passed
  over as planned. A form the script does not know, or a `$(` that is not closed, is a difference. Why: the plan left
  out everything after the first `$(if` and read only lines that begin with the variable, and both rules could hide a
  library that nobody listed. Cost: a harmless new form in a recipe stops a release once, until somebody looks.

  **What is still not read, without a word:** `${PKG}_DEPS` written with braces; a literal `<name>_DEPS`; assignments in
  other files of the recipes; whatever stands inside a `$(...)` group; and a line that begins with `override` or
  `export` whose name goes on with a `-` or a `.`. None of the fifteen recipes uses the first two, as read on
  2026-12-28.
- **LS-E2 (26 blocks, not 25).** `own_libraries` has eleven entries. The eleventh, `wavpack`, is a block for
  `src/common/wavpack.cpp` with the GPL 2. Why: the file says that it is based on a software from David Bryant, and the
  block names him (see "Open with the owner"). Cost: none known.
- **LS-E3 (texts added after the archives were read).** Why: each names a holder or carries a notice that the licence
  file does not. Cost: a longer texts' file.

  | Block | Added | What it says that was missing |
  |---|---|---|
  | `vorbis` | `lib/lpc.c` | A second notice, of Degener and Bormann, which is to be kept |
  | `mingw-w64` | `mingw-w64-libraries/winpthreads/src/spinlock.c` | Intel's copyright and notice |
  | `nlohmann-json` | the headers `to_chars.hpp` and `serializer.hpp` | Florian Loitsch and Björn Hoehrmann; the MIT text names Niels Lohmann only |
  | `avilib` | `README.avilib` | Its holder |
  | `librmff` | `lib/librmff/README` | Its author |
  | `pugixml` | `lib/pugixml/src/pugiconfig.hpp` | Kristen Wegner, whose pugxml it is based on, and later years. Added after the first run in CI |
  | `base64` | `COPYING` | The licence line was corrected from MIT to `MIT AND GPL-2.0-or-later`: the decoding half is under the GPL |

  zstd's `lib/common/threading.c`, with a copyright line of Tino Reichardt, was left out. It belongs to the part that
  compresses, of which a review found no trace in the program, and it is under the licence in zstd's `LICENSE`.
- **LS-E4 (holders under the GPL and the LGPL).** They are named in the attached sources, and the texts' file says so.
  No holder lines are gathered by hand. Cost if a licence asks for them beside the program: a list to be written.
- **LS-E5 (the cache key).** It takes the list and also the SHA-256 of MKVToolNix's portable archive and of its source,
  which are cached too. Why: a change of those two alone would have left the key as it was. Cost: none.
- **LS-E6 (the publish job and the draft).** It makes no draft when a release or a draft of the tag is there already,
  and after `gh release create` it compares the draft's file names with the folder's. It deletes nothing: an incomplete
  draft is deleted by hand. Why: an upload that breaks off can leave a draft that lacks files, and with two drafts of a
  tag the wrong one could be read. Cost: after a broken upload the owner deletes the draft before the job runs again.
- **LS-E7 (the assembly looks first).** The libraries' folder is refused, and the archive is unpacked and held to the
  manifest, before anything is downloaded. `README.txt` must be in the archive, and an empty texts' file is refused.
  Why: a wrong archive then fails in seconds. Cost: none. The unpacked folder is held to the manifest by a function of
  `tree.ps1`, `Get-LibrarySourcesProblem`, so that a test can run it.
- **LS-E8 (where from, and how often).** GMP is fetched from `ftp.gnu.org`; its recipe names `gmplib.org`. The hash is
  the recipe's, so the file is the same. Why: `gmplib.org` was said to refuse the addresses of GitHub's machines. That
  was not tested. `curl` tries each file four times. It gives a try up when it has no connection after 30 seconds, or
  when less than 1000 bytes a second come for a minute. git tries to fetch the recipes seven times, 15 seconds apart,
  and gives a try up when nothing comes for two minutes. Until 2026-12-30 it was three times, five seconds apart, with
  no time-out; that day the recipes' server refused about every second request for hours, and the job failed on it. Why:
  a server that hangs could hold the job until its 30 minutes are over. Cost: a very slow server is given up sooner, and
  a server that is really down is noticed some minutes later.
- **LS-E9 (two notices of GCC's C++ library, and a credit).** Hewlett-Packard's of 1994 and Silicon Graphics' of 1996
  stand in the texts' file, after its first paragraph. Why: they ask to "appear in supporting documentation", the
  program names `stl_vector.h` and `stl_stack.h`, which carry them, and `gcc-runtime-copyright.txt` leaves them out. No
  path in the list could bring them, since GCC's source is not attached (LS-R5), so `libraries.sh` holds the text. It
  was copied from `stl_vector.h` of another build of the same GCC version, 16.2.0. A last sentence names
  iso639-3.sil.org as the source of the language codes. MKVToolNix's source takes its table from there, and that site's
  terms ask for the credit (read on 2026-12-28). Cost: no check sees it when GCC or that site changes its terms.

## MKVToolNix's own source: files that name others

The first comments of the files under `src/common`, `src/input`, `src/output`, `src/merge` and `src/mpegparser` were
read, and those folders were searched for other names. These are what was found and what was done with it.

| File | What it says | Block |
|---|---|---|
| `common/base64.cpp` | MIT (Bob Trower) and, for the decoder, the GPL 2 or later | `base64` |
| `mpegparser/*`, six files | John Cannon, GPL 2 or later | `mpegparser` |
| `common/wavpack.h`, `common/wavpack.cpp` | "Based on a software from David Bryant" | `wavpack` |
| `common/bswap.h`, `common/checksums/crc.cpp`, `common/ac3.cpp`, `common/truehd.cpp` | Taken from FFmpeg; under MKVToolNix's GPL 2 | none |
| `input/r_dv.cpp` | "Probe code from ffmpeg's libavformat" | none, like the other parts from FFmpeg |
| `input/r_qtmp4.cpp`, `input/r_vobsub.cpp` | Parts from MPlayer, GPL | none |
| `common/checksums/md5.cpp` | A public-domain source | none |
| `input/teletext_to_srt_packet_converter.cpp` | Colour handling from CCExtractor's `telxcc.c` | none |
| `common/bit_reader.h`, `common/ogmstreams.h`, `common/ape.*`, `common/kate.*`, `common/math.h` | A contributor, a format's description, adapted code of MKVToolNix, a Stack Overflow link | none |

Other files name their writers under MKVToolNix's usual header; they are contributors to MKVToolNix.

## Every fixed sentence, and where it is written

The sentences of `libraries.sh check` are in the next section, with what to do about each.

| Program | It prints | When |
|---|---|---|
| `libraries.sh` | `usage: bash packaging/mkvmerge/libraries.sh list \| fetch <downloads> \| check <downloads> <mkvmerge.exe> \| bundle <downloads> <out>` | a wrong call; exit 2 |
| | `libraries: <what is wrong> in <manifest>`, such as `libraries: two entries are named <name> in <manifest>` | a broken manifest; exit 2 |
| | `libraries: <file> is not a file`, `libraries: <tool> is not on PATH` and other `libraries: ...` sentences | a missing file or tool, or a tool that failed; exit 2 |
| | `<file>: could not be fetched from <url>` | `fetch`, after four tries; exit 1 |
| | `<file>: what <url> serves has SHA-256 <got>, the manifest <want>` | `fetch`; exit 1 |
| | `<tar>: git could not fetch <commit> from <url>` | `fetch`, the recipes, after seven tries; exit 1 |
| | `<tar>: git could not make the archive of <commit>` | `fetch`, the recipes; exit 1 |
| | `<tar>: what git archive makes of <commit> has SHA-256 <got>, the manifest <want>` | `fetch`, the recipes; exit 1 |
| | `<file>: has SHA-256 <got>, the manifest <want>` | `check` and `bundle`, before a download is used; exit 1 |
| | `<name>: <file> holds no text <path>` | `bundle`: a text is not there or is empty; exit 1 |
| | `<name>: <path> is not UTF-8` | `bundle`; exit 1 |
| | `mkvtoolnix-<version> holds lib/<folder>, which own_libraries does not name` | `bundle`; exit 1 |
| | `own_libraries names lib/<folder>, which mkvtoolnix-<version> does not hold` | `bundle`; exit 1 |
| | `libraries: <out> is not an empty folder` | `bundle`; exit 2 |
| `gate.sh publish` | `refused: the sources of the libraries inside mkvmerge.exe are not listed` | unchanged: the list is null or empty |
| `assemble.ps1` | `mkvtoolnix.library_sources lists nothing, and a release attaches the sources of the libraries inside mkvmerge.exe` | first of all, dry runs too |
| | `<folder> holds no <file>` | one of the two files is missing |
| | `<folder> holds '<names>', not the two files mkvmerge-<version>-library-sources.tar and mkvmerge-libraries.txt alone, neither of them a link` | a file more, or a link |
| | `<file> is empty` | the texts' file |
| | `7z could not unpack <archive> (exit <n>)` | |
| | `the archive of the library sources lacks <name>` | its folder, `SOURCES.txt`, `README.txt` or a listed file |
| | `the archive of the library sources holds <name>, which the list does not name` | |
| | `the archive of the library sources holds another list than packaging/tools.json` | its `SOURCES.txt` differs |
| | `the archive of the library sources holds <file> with SHA-256 <got>, not the manifest's <want>` | |
| | `the libraries' archive: SOURCES.txt as the manifest lists, <n> files as it pins them` | all of the above holds |
| `release.yml`, publish | `a release or a draft of <tag> is there already. An incomplete draft must be deleted by hand first; this job deletes nothing.` | before the draft is made |
| | `the draft's files could not be read; gh release create ended with status <n>. A draft, if there is one, must be deleted by hand; this job deletes nothing.` | |
| | `the draft's files are not the folder's. Not in the draft: <names>. Only in the draft: <names>. Delete the draft by hand; this job deletes nothing.` | |
| | `gh release create ended with status <n>. If it left a draft, delete the draft by hand; this job deletes nothing.` | |

The four of the publish job begin with `::error::`, which makes them annotations on GitHub. The assembly's two older
sentences now count one file more: `not the twenty-three files` and `not the twelve assets`.

## The next change of the MKVToolNix pin

For 104.0 the list and the program agree. A version built from another branch of the recipes will not: the job fails and
no package is made. A version built from a branch of the same name can pass, and the job reads the pinned commit, not
the branch's newest one. No check reads a licence, so a changed licence, a new notice or a new name in MKVToolNix's
`src/` does not fail the job. A green job does not replace step 2, or the reading of the texts in step 5.

**The steps.**

1. In `packaging/tools.json`, change `mkvtoolnix.version`, `portable` and `source`. In `.github/workflows/ci.yml`,
   change `MKVTOOLNIX_VERSION` (macOS), `MKVTOOLNIX_URL` and `MKVTOOLNIX_SHA256` (Windows).
2. Find the recipes' branch: the new `mkvmerge.exe` names it, as `usr-master-...`. Pin `mkvtoolnix.recipes`: the branch,
   the commit (the branch's last one, unless the author says otherwise) and the SHA-256. For a commit that is new to the
   manifest, `fetch` prints the SHA-256 that `git archive` makes of it; take that one. When the hash of a commit that is
   pinned already does not fit, another git may be the cause: compare the two archives before changing the manifest
   ("What was not proven").
3. Run the two commands until the second one agrees, and change the list by the table below. It fetches about 400 MB.

   ```bash
   bash packaging/mkvmerge/libraries.sh fetch <downloads>
   bash packaging/mkvmerge/libraries.sh check <downloads> <mkvmerge.exe>
   ```

   When `check` agrees, run `fetch` once more, into an empty folder: that proves the addresses, which `check` does not.
   A file that is there with the right hash is kept, and its address is not tried.

4. A new mark must not stand in MKVToolNix's own `src/` or `lib/`, or in another library, or it proves nothing.
5. Write the two files with `bash packaging/mkvmerge/libraries.sh bundle <downloads> <out>`. The script sees a text that
   is gone and a new folder under `lib/`. It does not see the rest: read each block whose library changed, confirm its
   `Licence:` line, look for new notices in the library's sources, and read the first comments of MKVToolNix's `src/`
   for new names. `avilib`'s folder has the version in its name.
6. When the number of libraries changes, change `the_manifest_lists_each_library_once` in `scripts.rs`, which holds 15.
   The same test holds the `zlib` entry equal to the zlib that FFmpeg is built from. If the recipes move to another
   zlib, one of the two must change.
7. Change the version in parts 11.1 and 11.4 of the phase 2 design, in part 4.4 of the lazymkv design
   (`2026-10-04-lazymkv-design.md`), and in the notes that name the new files.

**What differs, and what to do.**

| What the job says | What to do |
|---|---|
| `mkvmerge.exe names the recipe folders <found>, not usr-<branch>` | pin that branch and its commit |
| `<name>: the recipe says <version> <sha256>, the manifest <version> <sha256>` | take the recipe's version and hash, and change the entry's `url` and `file` to that version's archive; `check` compares neither |
| `mkvmerge.exe does not hold <name>'s mark "<mark>"` | look in the program: another version, or not in it any more |
| `<name> needs <other>, which is neither in library_sources nor in not_inside` (`<name>` is `mkvmerge` for `build.sh`) | look in the program, then list it on one side |
| `mkvmerge.exe holds "<mark>", and <name> is in not_inside` | it is in the program now: list it in `library_sources` |
| `<name> stands for <other>, which library_sources does not list` | list it, or change `instead` |
| `<name>: the recipes hold no <recipe>` | find the recipe's new place |
| `<name>: <recipe> has no $(PKG)_VERSION line` (or `CHECKSUM`, or `DEPS`) | read the recipe; the script may need the new form |
| `<name>: <recipe> has a line on its needs that is not read: <line>` | read the line, then teach the script or list what it names |
| `<name>: <recipe> has a $( that is not closed: <line>` | the same |
| `mkvmerge: the recipes hold no build.sh`, `mkvmerge: build.sh has no MKVTOOLNIX_DEPENDENCIES line` | find where the author names the program's needs now |
| `mkvtoolnix-<version> holds lib/<folder>, which own_libraries does not name` | list it, with its texts |
| The program names no branch, or `git` cannot fetch the commit | ask MKVToolNix's author; the owner sends it. No release with the new version until then |

`check` also ends with `mkvmerge.exe and the recipes agree with the list: <n> libraries` when nothing differs.

## What was not proven

- **No macOS test ran on the first commit in CI.** GitHub gave the job no machine, and the owner chose to go on without
  it. They passed on a later commit, `82cb6e70` ([CI](https://github.com/krcm0209/lazymkv/actions/runs/52410428993)).
  Before that, by hand, on the development machine with macOS's bash 3.2 and BSD tools, the self-test, `check` and
  `bundle` passed, and so did `fetch` without Boost, Qt and OpenSSL.
- **The cache has not been used yet.** Only a run on `main` fills it. The first run fetched everything.
- **No check reads a licence line.** The texts of all 26 blocks were held to their archives, byte for byte. That a
  `Licence:` line names the right licence is a reading.
- **The recipes' hash is of git's own output.** git 2.54.0 on the development machine and git 2.56.1 on the runner made
  the same bytes. A later git may not. If `fetch` fails on that hash, compare the two archives before changing the
  manifest. `fetch` keeps no archive with a wrong hash, so the runner's has to be saved by a run made for that.
- **A mark proves that some code of a library is there,** not which parts. `ogg` has none.
- **Not every file of every library was read** for notices. One in a file that nobody opened would be missing.
- **Two licence lines are simpler than the sources.** Two files of libdvdread allow the GPL "version 2 or version 3"
  and no later one, and its block says `GPL-2.0-or-later`. vorbis's block says `BSD-3-Clause` and holds the other notice
  of `lib/lpc.c` too.
- **GCC's notice is the menu driver's.** `gcc-runtime-copyright.txt` is taken from the compiler that built
  `menu-drive.exe`, not from the one that built `mkvmerge.exe`.
- **Some of the assembly's refusals have not run.** The Windows test `the_library_sources_check_names_the_first_problem`
  ran and passed; it calls `Get-LibrarySourcesProblem` on made-up folders. No test runs the refusals that stay in
  `assemble.ps1`: of the folder of the two files, and of an archive that does not hold its one folder alone. Most of
  them are held as text.
- **The publish job has never run,** since no tag exists. Its second download, its look for an earlier draft and its
  comparison of the names first run at the first tag. It looks at the 100 newest releases.
- **The libraries' archive is not the same from run to run.** The files in it are pinned; the archive holds their times
  and the name of the account that made it, which is the runner's in CI.

## The first run in CI: 2026-12-28

| What | Measured |
|---|---|
| Commit and runs | `11c69189`: [CI](https://github.com/krcm0209/lazymkv/actions/runs/52383443954), [Release](https://github.com/krcm0209/lazymkv/actions/runs/52383443835) |
| The check's line | `mkvmerge.exe and the recipes agree with the list: 15 libraries` |
| Time of the job `mkvmerge libraries` | 2 min 0 s, of which the fetch 33 s (nothing cached) and the two files 51 s |
| Time of the package job; of the whole Release run | 10 min 14 s; 22 min 51 s |
| `mkvmerge-104.0-library-sources.tar`; `mkvmerge-libraries.txt` | 359,372,800 bytes; 501,829 bytes |
| The two artifacts, `lazymkv-release-dry-run` and `lazymkv-release-library-sources` | 93,094,599 bytes; 359,372,982 bytes |
| The release zip | 54,045,399 bytes, 32 files |
| Tests | Windows: 6674 passed, 17 ignored. Ubuntu: 6471 passed, 6 ignored. None failed. macOS: not run on this commit |
| The two self-tests | 165 passed (this work's), 104 passed (the gate's) |
| The smoke run's last line | `SMOKE-DONE status=ok` |

The biggest archives are Boost's (199 MB), OpenSSL's (56 MB) and Qt's (51 MB).

**The package, file by file.** Both artifacts were downloaded, and their digests were GitHub's. A script written for
this look, not the repository's own, held the files to each other:

- `SHA256SUMS` holds for its eleven files. `licenses\SOURCES.txt` has six lines, with the same hashes.
- The libraries' archive holds the 15 archives, the recipes, `README.txt` and `SOURCES.txt`, and nothing else. Each
  archive has the hash of the manifest, of `SOURCES.txt` and of its recipe's `$(PKG)_CHECKSUM`.
- `mkvmerge-libraries.txt` is its first paragraph and 26 blocks with 58 texts, each byte for byte the file in its
  archive. That includes Boost's one text, OpenSSL's one and Qt's 23.
- `mkvmerge.exe` is the file that the job checked (`e95ad4c9…`).
- No private name stands in any text of the package.

**A review of the package** looked for a missing library, text or notice, with Qt, OpenSSL and Boost first. It found no
library outside the three lists, and Qt's 23 texts complete. What was missing was added after this run: pugixml's second
holder (LS-E3), the two notices of GCC's C++ library, and the credit for the language codes (LS-E9). It could not check
which parts of mingw-w64 are in the program, or GCC 16.2.0's own list of notices.

## Open with the owner

- **libdvdcss** (answer 1): a lawyer's answer before the tag of release 0.1. Some countries have laws on passing on
  tools that undo copy protection (general knowledge, not read for this work). The test packages of this public
  repository hold the program already. From this work's first push on they hold libdvdcss's source too, for anyone
  signed in to GitHub. The owner did not say that the push should wait for the lawyer. The push is asked for by name.
- **OpenSSL beside the GPL 2** (answer 2): the two licences may not go together in one program. The note to
  MKVToolNix's author is the owner's to send, and the question goes to the lawyer too.
- **WavPack.** `src/common/wavpack.h` and `wavpack.cpp` say that they are "based on a software from David Bryant".
  Whether code of WavPack's, which is under a BSD licence, was copied is not known. No BSD text of WavPack is in any
  file. This is a question for MKVToolNix's author. The draft of the note in the plan does not ask it.
- **The commit of the recipes** is an inference, and the draft note asks about it.
- The rulings LS-R1 to LS-R9 and LS-E1 to LS-E9, beyond the five answers.
