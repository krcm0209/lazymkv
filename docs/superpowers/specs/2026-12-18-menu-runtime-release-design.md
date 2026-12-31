# The menu runtime in a release: design

Date: 2026-12-18.
Status: a design only; nothing is built. Approved by the owner in the design conversation of 2026-12-18, in which
the owner answered six questions (RR-1 to RR-6, part 3). The rest is the designer's, with every call listed in part
18 for the owner to check; the approval is of the document as a whole, and no call was ruled on one by one. Every
push, pull request, download and step on the Windows machine is asked of the owner by name, each time.

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`; "the phase 2 design" is
`docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`; "the agent mode design" is
`docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`; "the notes" are the files under `docs/menu-agent/`.
"The trial" is agent mode's Windows step (the agent mode design, part 12, step 2), whose code is on a local branch
and was never published.

## 1. Intent

Agent mode lets a user's own agent program read a Blu-ray's Java menu and make a menu map. All of it is on main,
and none of it can run: the engine's step needs a menu runtime, `tool_paths.menu_runtime` names one that someone
installed by hand, and the only Windows runtime that ever existed was built by hand for the proofs and deleted after
them. The notes list "the release's runtime, its design and its licences" as held by no step.

The spec's decision D17 says how a tool reaches a user: it ships inside the release with its licence and its version
pin, the user installs no sidecar by hand, and nothing is downloaded at run time. This design applies D17 to the menu
runtime, so that a user who wants agent mode sets the agent command and nothing else.

## 2. What exists today

- **The engine's side is built.** The step `MakeMenuMap`, the runner `lazymkv-menu-run`, the menu tool
  `lazymkv-menu`, the runtime file and the layout of a session's folders (`docs/menu-agent/menu-command.md`). The
  runner is started with the logged-on user's own rights in that user's desktop session, and it starts everything
  else.
- **A runtime file** (form `lazymkv menu runtime v1`) names a root folder, a launcher and a driver below it, how the
  launcher reports, and the SHA-256 of every file that must not change. Everything a session touches is under that
  root.
- **The trial's runtime** was four files: a launcher and a driver, both C programs cross-built by hand, and
  libbluray's two Java archives. With them the scripts of 13 menu maps were replayed on one Windows 11 machine, 317
  of 317 entries equal to the Mac's, and later a rip job made its map with a real agent program. The trial's
  results are in the notes (`step-4-session-tool.md`, `step-5-engine-step.md`).
- **The release** is a zip with `bin\`, `resources\` and `licenses\`, assembled by `.github/workflows/release.yml`
  from a manifest of pins, `packaging/tools.json`. FFmpeg is the model for a tool built from source: built on a
  fixed Linux runner with a pinned cross-compiler, twice, kept only when both builds are byte-identical, its
  hashes recorded in the manifest, and published only once a check on the Windows machine has set `verified`.

Four facts about the trial's launcher decide much of this design. It is trial code, one C file for 64-bit Intel. It
expects its programs and its work in one folder that the calling user fully controls. It refuses any path that holds
a space. It reads the place of Java from a file beside itself.

## 3. The owner's answers of 2026-12-18 (RR-1 to RR-6)

- **RR-1, Java.** Found, Java 8: the Java 8 the user installed for MakeMKV is used in place, and nothing of Java is
  shipped. A user with only a newer Java gets no agent mode until 11 and 17 have each been measured on the Windows
  machine.
- **RR-2, the container profile.** Made with the user's own rights at the first run that needs it, and kept. It is
  removed by one `lazymkvctl` command, and later by the uninstaller.
- **RR-3, disk space.** The first release ships with the limit the trial found: a disc's program can take disk space
  for up to half a second before it is ended. The mode's "Before you turn it on" text says so in plain words.
- **RR-4, the launcher's language.** The product's launcher is ported to Rust before anything ships. The trial's C
  launcher does not ship.
- **RR-5, the launcher and `verified`.** After its first proof, a change to the launcher's code needs the
  containment table, the Java table and the first disc's replays on the Windows machine before a release, and the
  gate refuses to publish until that is recorded for the launcher's sources as they are. All 13 discs run again
  only when libbluray or FreeType changes version.
- **RR-6, the access entry.** The engine, which runs raised, adds the one access entry on the release's
  `menu-runtime\` folder itself when the mode is on and the entry is missing. A user runs nothing for it.

RR-5 and RR-6 answer two questions that a reviewer's reading of this document raised.

Amended 2026-12-27: a seventh answer, given after steps 1 and 2 were merged.

- **RR-7, the recommended Java.** Eclipse Temurin 8, a free build of OpenJDK, becomes the Java 8 that the documents
  recommend, on the condition that it has first played one real disc's menu on the Windows machine. RR-1 stands: Java
  is found and never shipped, and exactly Java 8 is accepted. Part 10 says what is known and what is not.

## 4. Goals, non-goals and anti-goals

Goals:

- A release zip holds everything agent mode needs except Java and the user's agent program.
- With the zip installed as the spec says, a user who sets `menu_agent_command` gets maps. No other setting, no
  file to copy, no command to run.
- Every shipped part has a pin, a checksum, its licence text in `licenses\`, and its source beside the release.
- What the user sees when the runtime cannot run is one plain line that says which thing is missing.

Non-goals:

- macOS and Linux. The Mac's runtime stays what it is, a developer's set-up.
- DVDs, and Blu-ray menus without Java. Amended 2026-12-27: they are planned after this design's five steps, as steps 6
  and 7 of the agent mode design (its part 12).
- Java other than 8 (RR-1), Windows on ARM, 32-bit Windows.
- A Java shipped by lazymkv, a fixed-size volume for sessions (RR-3), code signing (the phase 2 design's P15).
- Any change to how a map is made, checked or used.

Anti-goals, each a failure even if the mode then works:

- A disc's code that runs with less containment than the trial proved.
- Raised rights for anything that touches a disc's code or the agent.
- A release published with a runtime that was never run on a real Windows machine.
- Anything fetched at run time, or a step the user must do by hand beyond installing Java 8.

## 5. Constraints

- **D17** (the spec): shipped with licence and pin, nothing by hand, nothing downloaded at run time.
- **The contained program starts only from a logged-on desktop session** (the trial). From a service or a remote
  logon it dies at start. The runner already runs in the user's session.
- **The engine runs raised and the runner does not.** Nothing a user can write may be started raised (the phase 2
  design's rule for `resources\` and `PATH`).
- **The repository is public.** No disc title, person's name, host, share or user name, and no agent program or
  model name, in any committed file, commit message or pull request text.
- **The licence of libbluray** asks that a user can change the library and link the driver again (part 9), so the
  driver's source must be public.
- **The owner's machine is the only place the containment has ever run**, and each use of it needs the owner's yes.

## 6. Approaches considered

How a release provides the runtime:

| | Approach | What it costs | |
|---|---|---|---|
| A | Built in CI from pinned sources, shipped in the release tree, Java found | A second build job; the driver's C source in the public repository; a check on the Windows machine for every pin | chosen |
| B | As A, and a pinned Java shipped too | Roughly 40 to 50 MiB more in the zip (not measured), a source duty for Java on every release, and lazymkv owns Java's updates | not chosen (RR-1) |
| C | Not shipped: the user builds a runtime by a document | Against D17; nobody but the owner could use the mode | dropped |
| D | A pinned archive someone else built | libbluray's own download folder for 1.5.0 holds the source archive and its checksums only, so the binary would be a third party's, of a version they choose, and not reproducible; the driver still has to be built | dropped |

The launcher: the trial's C launcher with the changes a release needs, or a port to Rust. The C launcher is proven
by a 109-row table and more than a thousand sessions; a port is new security code that has to earn the same table from
nothing. The owner chose the port (RR-4): one language and one toolchain for a program the project will maintain.

Where the programs sit on a user's machine:

- **In the release folder, with the work in the user's folder** (chosen, RD-5). Programs are never writable by the
  user. The launcher has to tell its programs' folder from its work folder, which the trial's did not.
- **Copied into the user's folder at first use.** The trial's layout as it was, and no access entry to set. But
  unsigned programs copied into a user's data folder and started from there are what security software looks for,
  each user gets a copy to keep in step with the release, and the copies are writable by the user.

## 7. What the runtime is made of

| Part | What it is | Whose code | Where it sits |
|---|---|---|---|
| The launcher | A Rust program of lazymkv's (RR-4). It starts the driver inside the containment and reports how the session ended. It is the only way a disc's code is started | lazymkv's | `bin\`, beside the engine |
| The driver | A C program that plays a disc's Java menu headlessly from a key script through libbluray and writes a log and pictures. libbluray, libudfread and FreeType are linked into it | lazymkv's, with three libraries | `menu-runtime\` |
| The prep code | Part of the driver: three preparations that let Java 8 start inside the containment (the trial's finding) | lazymkv's | inside the driver |
| libbluray's Java part | Two Java archives built from libbluray's source: its player classes, and its own classes for drawing | libbluray's | `menu-runtime\java\` |
| The runtime file | One JSON file that names the driver and pins every file of the runtime by SHA-256 | written by the release's assembly | `menu-runtime\runtime.json` |
| Java 8 | The user's own (RR-1) | not lazymkv's | where the user installed it |

**One runtime file, exactly.** `tool_paths.menu_runtime` names one JSON file. The release's file has a second form,
`lazymkv menu runtime v2` (RD-7):

```json
{
 "form": "lazymkv menu runtime v2",
 "result": "last-line",
 "driver": "menu-drive.exe",
 "libbluray": "1.5.0",
 "files": {
  "menu-drive.exe": "<sha256>",
  "java/libbluray-j2se-1.5.0.jar": "<sha256>",
  "java/libbluray-awt-j2se-1.5.0.jar": "<sha256>"
 }
}
```

- It has no `root`: the programs' folder is the folder the file is in. A file in a release cannot know an absolute
  path.
- It has no `launcher`: the launcher is the one beside the engine, held to the same rule as the runner and the menu
  tool (it stands beside the engine and the user cannot write it).
- The work is not under the programs' folder. The runner gives the launcher a work folder of the user's own
  (part 11).
- `files` is checked before every session, as today.
- `libbluray` is the library's version. With Java's version, which the engine reads and hands to the runner in the plan
  file, it fills the two versions a map's `made` block lacks today. (amended 2026-12-27 by step 3, MR3-R20: see
  `docs/menu-agent/runtime-step-3-engine.md`; the text said that the runner reads Java's version)
- The v1 form stays readable and keeps today's contract whole, for a developer's own runtime and for the tests'
  stand-in (RD-7): its `root` with the work under it, its own `launcher` and `launcher_options`, and today's
  arguments, as `menu-command.md` describes them. The runner therefore knows two layouts and two argument lists
  (RD-25).

The names of the keys and of the files are the plan's to settle.

## 8. Who builds it, and from what

**The launcher** is a member of the Rust workspace and is built with the release's other programs by
`cargo build --locked --release` on the Windows runner. It adds no crate: `windows-sys` is in the lock already. The
plan lists what the lock gains (the new member itself) for the owner's yes.

cargo's output is not held to a pinned hash, so the manifest cannot name the launcher's bytes ahead of a build.
It names a digest of the launcher's inputs instead: its source files, the unsafe module among them, the
toolchain's pin and the lock's entry for `windows-sys`. What exactly the digest covers is the plan's; a change to
any code the launcher is built from must move it (RR-5).

Amended 2026-12-28 by step 4 (`docs/menu-agent/runtime-step-4-release.md`), two points:

- **The launcher is built alone and first,** not with the release's other programs, by one script that both workflows
  call, `packaging/menu-launch/build.sh`. A build together with other packages can change its bytes.
- **What the digest covers.** The launcher's own `Cargo.toml` and every file of its `src` folder; the build script;
  `rust-toolchain.toml` and `.cargo/config.toml`; the lock's entries of the launcher, `windows-sys` and `windows-link`;
  and from the root `Cargo.toml` the section `[workspace.package]`, the `windows-sys` line and every section of the
  release profile. **lazymkv's version is not in it** (the owner's answer of 2026-12-27): its two lines, in the root
  `Cargo.toml` and in the lock's entry of the launcher, are left out, or every release would void the proof. The
  digest's script refuses a launcher whose source reads the version. It also refuses a dependency that it does not
  follow, and a `[patch]` or `[replace]` section in the root `Cargo.toml`.

**The driver and the two Java archives** are built from pinned sources in a build job of their own, as FFmpeg is
(RD-3, RD-4):

- **The pins** are a new block in `packaging/tools.json`:
  - libbluray 1.5.0, the newest release (read 2026-12-18): the source archive at VideoLAN's download folder, by URL
    and SHA-256. The checksum file beside it gives
    `f676408e91a5d321abf8b8d4dfdae36205c297dab5c54c3ec519639025f474a2`.
  - FreeType 2.15.0: the source archive at its download folder, by URL and SHA-256. The copy the trial used is
    `93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5`.
  - the runner `ubuntu-24.04` and its apt packages at exact versions: the cross-compiler packages the FFmpeg job
    already pins, and meson, ninja, pkg-config, a Java compiler and ant.
  - `built`: the SHA-256 of the driver and of each archive once two builds agree, and `verified`, set by a check on
    the Windows machine.
  The build script checks each archive against its pin before it unpacks anything. Both values above are confirmed
  by that check, not by this document.
- **The build** is `packaging/menu-runtime/build.sh`, the authority for every option, as `packaging/ffmpeg/build.sh`
  is for FFmpeg. FreeType is built static with its own zlib and nothing else. libbluray is built static with its
  own libudfread, with FreeType, without libxml2 and fontconfig, and with its tools, developer tools and examples
  off (RD-18). The driver is compiled from `packaging/menu-runtime/` and linked against both. The Java archives are
  built by libbluray's own build for its Java part.
- **Twice, byte-identical, or nothing is kept** (the phase 2 design's K4). What can differ between two builds
  (paths, link time, the dates inside a Java archive) is held fixed by the script. If the archives cannot be made
  byte-identical, the step stops and the owner is asked.
- **The gate.** `packaging/release/gate.sh` learns the new block: the built files' hashes must equal the manifest's,
  and the publish job refuses a release whose runtime is not `verified` (RD-14). `verified` has two parts, each
  set by a check on the Windows machine and each tied to a digest of inputs:
  - for the driver and the archives: a change of any pin, of the script or of a pinned package moves the digest
    and empties it. The check is the two tables and all 13 discs when libbluray or FreeType changes version, and
    the two tables and the first disc otherwise (RD-28).
  - for the launcher: a change to its code moves the digest and empties it. The check is the containment table,
    the Java table and the first disc's replays (RR-5).

  The gate computes both digests from the checkout it publishes. (as built 2026-12-28 by step 4: the gate judges both
  parts beside FFmpeg, and both `verified` records are empty until step 5)
- **libbluray is built unchanged.** A patch, if one is ever needed, is a file in `packaging/menu-runtime/`, named in
  the notice of part 9.

The trial built with another cross-compiler on the Mac, and its C runtime was the newer of Windows' two; step 1
reads which one the runner's packages link. The driver's bytes will differ from the trial's either way. The replays
on the Windows machine decide whether its behaviour does (part 15, step 2).

## 9. Licences

Each licence below was read in the pinned source itself (the trial's copies of the two archives on the Mac) or on
the upstream page named. Nothing here is stated from memory.

| Part | Licence | Read in | May it ship | What it asks |
|---|---|---|---|---|
| libbluray 1.5.0, the C library | LGPL 2.1 or later | `COPYING`, and the header of every C file under `src/libbluray`, `src/util` and `src/file` | yes | below |
| libudfread, inside libbluray's archive | LGPL 2.1 or later | `contrib/libudfread/COPYING` and its files' headers | yes | as libbluray |
| libbluray's Java part | LGPL 2.1 or later | the header of 700 of its 702 Java files; the two without a header are libbluray's own and fall under `COPYING` | yes | as libbluray |
| The bytecode library inside the larger Java archive (ASM 5.0.4, core) | BSD, three clauses | `contrib/asm/LICENSE.txt` | yes | its notice in the documentation |
| FreeType 2.15.0 | The FreeType License, chosen from its two (the other is GPL 2) | `LICENSE.TXT` and `docs/FTL.TXT` in the archive | yes | a sentence in the documentation that the software is based in part on the work of the FreeType Team |
| FreeType's own copy of zlib | zlib's licence | `LICENSE.TXT` names it and points at `src/gzip/zlib.h` | yes | its text ships, as zlib's does for FFmpeg |
| Parts of FreeType under other permissive licences (two font drivers, a hash table, tables taken from a text-shaping library) | each its own, which `LICENSE.TXT` calls compatible with FreeType's two | `LICENSE.TXT` | yes | their notices ship with FreeType's texts; step 1 collects them from the archive, or builds FreeType without the modules libbluray does not need |
| The Java interface headers libbluray carries | MPL 1.1, GPL 2.0 or LGPL 2.1, the user's choice | the headers | compile time only | nothing beyond libbluray's |
| The cross-compiler's runtime, linked into the driver | Zope Public License 2.1, with parts marked public domain, BSD or LGPL; its thread library MIT with a BSD part | the runtime's `COPYING` files upstream | yes | its notices in binary form; the release ships that file already, for FFmpeg |
| The compiler's own support library | GPL 3 with the GCC Runtime Library Exception | the exception's text on GCC's documentation site | yes, see "Not confirmed" | nothing, when the program was compiled by GCC alone |
| The driver, the prep code, the launcher | MIT, lazymkv's | `LICENSE` | yes | nothing new |
| Java | not shipped | | | nothing |

libbluray's archive also holds one developer tool under the plain GPL and a copy of `getopt` under a BSD licence.
Neither is compiled into the library or the driver; the build keeps the tools off so that it stays so (RD-18).

**What the LGPL asks of a program linked statically with the library** (its section 6): a prominent notice that the
library is used and is under that licence; a copy of the licence; and the library's source together with what a
user needs to link the program again with a changed library. lazymkv meets it the way it meets FFmpeg's (the
phase 2 design's P13):

- libbluray's source archive is attached to every release, beside the zip, with FreeType's.
- The driver's source and the build script are in the public repository at the release's tag, and the build
  settings file ships in `licenses\`. A user can change libbluray, run the script and get a new driver.
- The source is in the same place as the binary, so there is no written offer and no request to answer later.

**New files in `licenses\`:** libbluray's `COPYING`; the bytecode library's licence; FreeType's `LICENSE.TXT` and
`FTL.TXT`; a notice, `menu-runtime-notice.txt`, that says what the driver and the Java archives hold and at which
versions, that libbluray and libudfread are used under the LGPL, the FreeType sentence, and where the sources are;
and `menu-runtime-build-settings.txt`, the build script as run with the tools' versions. `SOURCES.txt` gains the two
archives by name and SHA-256.

**`lazymkvctl licenses`** prints every file of `licenses\` under the heading `Bundled tool licence: <name>` today.
The new files appear the same way, with no new code in `lazymkvctl`; the assembly step's check that the folder
holds exactly the expected files, each printed once, is extended by them. A program built with cargo has no
`licenses\` folder and no runtime, as today.

**Not confirmed, and who confirms it:**

- That the compiler's support library carries the exception's notice in the runner's package. The GNU pages refused
  the read on 2026-12-18; the exception's text was read on GCC's documentation site. FFmpeg's build already links
  the same library from the same packages. Step 1 reads the package's own copyright file and ships it if it is not
  already the one in `licenses\`.
- That the archives CI fetches are byte for byte the trial's. Step 1's pin check settles it.

No part of the runtime is barred from shipping.

## 10. Java

- **Found, never shipped (RR-1).** The spec's table row for Java stays "not shipped".
- **Which.** Exactly Java 8, 64-bit, at any update. It is the version the trial measured on Windows (17 of 17 rows
  of the Java table, 317 of 317 entries), the one found on the Windows machine, and the one java.com offers for
  Windows today (Version 8 Update 513, read 2026-12-18).
- **Why 8 is safe at any update.** The wall is the container, not Java. The containment's table was run with native
  code, so it holds against a program that breaks out of an old Java. No lowest update is set (RD-9).
- **Why not newer, yet.** libbluray 1.5.0 installs its security manager by a public call up to Java 17, only by a
  private method from 18 to 23, and not at all from 24. Java 8 needed three preparations that only measuring found,
  so 11 and 17 are each accepted only after the Java table has run with them on the Windows machine. Each is a
  later step with a download and the owner's yes.
- **How it is found.** Java for the menu gets a lookup of its own, run by the engine (RD-26). The lookup that
  exists (`find_tool` in `crates/tools/src/lookup.rs`) answers whether MakeMKV has a Java, and it is not changed:
  it tries the setting `tool_paths.java`, then `resources\`, which never holds Java, then `PATH`, and it has no
  install-folder step for Java. The menu's lookup tries the same setting, then the entry Java's installer writes
  in the machine's registry, which is where libbluray itself looks, then `PATH` under the rule the other tools
  have (no folder or file that a user without raised rights could write). The home is the folder above the
  program's `bin`, and it must hold the Java library the driver loads; a program on `PATH` that is only a pointer
  to Java, outside any Java home, is not taken.
- **Who reads the version.** The engine, before a run, and without starting Java raised; from what is the plan's.
  The engine hands the home to the runner in the job's plan file, which gets a new form for the one new key. The
  first session's own log records the version that Java reports. (amended 2026-12-27 by step 3, MR3-R9 and MR3-R20: the
  form has four new keys, and no session's log records Java's version; a map names the version that the engine read. See
  `docs/menu-agent/runtime-step-3-engine.md`)
- **It must be where the container can read.** The container reads Windows' own folders and the Program Files
  trees and nothing of the user's. Java's installer puts it there. lazymkv adds no access entry to a Java folder
  (RD-10); a Java elsewhere fails the first session and the job says so.
- **The preparations are a standing cost.** They replace the start of two Windows functions inside the contained
  process, they fail closed, and a Windows update or another Java 8 update can break them. Every run plays one
  session of 60 seconds before the agent is started, so a break costs maps and never tokens.

Amended 2026-12-27 (RR-7): which Java 8 the documents recommend.

- **Eclipse Temurin 8, 64-bit,** once the condition below is met. It is a recommendation and not a rule: any 64-bit
  Java 8 is accepted, whoever built it, and lazymkv does not check the vendor.
- **Why this one.** It is free for any use (GPL 2 with the Classpath Exception), while Oracle licenses its own Java 8
  from update 211 on, outside a paid contract, for personal, development and a few other uses only. It is still
  maintained: the newest update is 8u514 of November 2026, and Adoptium names December 2032 as the earliest end, later
  than for Java 17 (January 2029). It has an ordinary Windows installer. All of it was read on 2026-12-27 on Adoptium's
  support, installation and FAQ pages and in Oracle's licensing FAQ.
- **What is shown.** The hosted runner's Java 8 is Temurin. On 8u514 the Java table gave 17 passed, 0 failed, 3 reported
  and 1 skipped of 21, with the changed launcher and on both stations
  ([run 51837908838](https://github.com/krcm0209/lazymkv/actions/runs/51837908838)). So it starts inside the
  containment, with the three preparations.
- **What is not shown.** No disc's menu has been played with it on Windows. Every replay on the Windows machine used
  the Java 8 that was installed there, 1.8.0_471.
- **The condition.** Step 3 replays the first disc with Temurin 8 on the Windows machine (part 15). Until every entry
  gives its stored effect, the documents say "Java 8 (64-bit)" and name no build. If one does not, the recommendation
  is dropped and the owner is told what differed.
- **What the lookup must handle.** Temurin's installer adds its `bin` to `PATH` by default. It writes the registry
  entry that the lookup tries before `PATH` only when the user picks that feature. So a default installation is found
  by the lookup's last step, and an engine that was already running sees the new `PATH` only after a restart. On a
  machine that also has Oracle's Java 8, the registry's entry wins, so the older of the two may be the one that runs;
  `tool_paths.java` names the other. Step 3's plan decides whether that order stays.

Amended 2026-12-27 (step 3, the owner's answer to its question 5): that order does not stay. When `tool_paths.java`
names no Java, the lookup judges every Java 8 it finds, in the registry and on `PATH`, and takes the one with the
highest update; of two equal ones the registry's goes first. So the newer of two installations runs, whichever way it is
found. The plan file's new form has four new keys and not one (MR3-R9). See `docs/menu-agent/runtime-step-3-engine.md`.

## 11. Where it sits, and how the engine finds it

```text
lazymkv-<version>\
  bin\
    lazymkv-engine.exe  lazymkvctl.exe  lazymkv-ocr.exe
    lazymkv-menu-run.exe  lazymkv-menu.exe
    <the launcher>.exe                       new
  resources\
    ffmpeg.exe  ffprobe.exe  mkvmerge.exe    (mkvmerge.exe left 2026-12-30)
  menu-runtime\                              new
    runtime.json
    menu-drive.exe
    java\
      libbluray-j2se-1.5.0.jar
      libbluray-awt-j2se-1.5.0.jar
  licenses\
```

- **The lookup** for the runtime file follows the spec's order: the setting, then the release. With
  `tool_paths.menu_runtime` empty, the engine takes `menu-runtime\runtime.json` beside its own `bin\`. That folder,
  or a file in it, that a process of the user without raised rights could write is skipped, as `resources\` is
  (RD-8). (amended 2026-12-27 by step 3: such a folder is refused with a line of its own and not skipped; see the note
  below the table in part 12) So a user sets nothing but the agent command, and a named file still wins.
- **The work folder** is the user's own: `%LOCALAPPDATA%\lazymkv\menu-work\`, beside the run folders agent mode keeps
  today. The runner makes it. It holds the disc trees, the sessions, the runner's session lock and the launcher's own
  lock, laid out as `menu-command.md` says. A second lock of the launcher's, one for each user, is a file outside it:
  `lazymkv-menu-launch.lock` in the user's local application data folder. (amended 2026-12-27 by step 3, accepted by the
  owner: see `docs/menu-agent/runtime-step-3-engine.md`) A user's folder can hold a space, so the launcher takes such
  paths (part 13).
- **Who installs.** A user extracts the zip into a folder only administrators can write, such as one under Program
  Files, and starts the engine raised (the README). `scripts/engine-task.ps1` is the maintainer's route on one
  machine: it is not in the zip, and it installs outside Program Files. No install program exists before phase 5.
- **The container's right to read `menu-runtime\`.** The contained driver must read and run from that folder. The
  engine, which runs raised, adds one access entry to the folder, read and execute for the container's identity
  and inherited by its files, when the mode is on and the entry is missing (RR-6). It does so only on the
  release's own folder, which the lookup accepted because no process without raised rights can write it, and
  never on the folder of a runtime file that a setting names (RD-11). The identity follows from the profile's name
  alone, so the entry can be set before any profile exists. Under Program Files the container can read without
  it (the trial saw it read there), but one explicit entry makes every folder behave the same and leaves nothing
  to prove about what a folder inherits. Whether the entry works is known from the first session.

## 12. The set-up on a user's machine

**What it is.** Windows will not start a contained program without a container profile registered for the user. A
profile is a per-user record with a folder and a registry key of its own. The launcher's set-up makes the profile
and takes every entry of the container off the profile's folder and key, so that the profile gives a disc's program
nowhere to write.

**Who, when, with which rights (RR-2).** The runner asks the launcher for it at the first run that needs it, with
the logged-on user's own rights, in that user's desktop session. Later runs find it there. Microsoft's page for the
call says it makes the profile for the calling user and names no privilege. The trial always ran its set-up raised,
because its root folder was an administrator's; here the work folder is the user's own. Step 2 proves the set-up
without raised rights. If Windows refuses it there, the step stops and the owner is asked; the fallback to weigh
then is the raised engine making the profile, which reaches the right user only when the engine runs as the user
who is logged on.

**What stays on the machine:** the profile (one name, the same for every release, RD-12), the work folder, the user's
empty lock file in the local application data folder, the one access entry on `menu-runtime\`, and at most two entries
on a window station that the launcher joined, which go when that station ends. (amended 2026-12-27 by step 3, accepted
by the owner: see `docs/menu-agent/runtime-step-3-engine.md`)

**Who removes it.** One command of `lazymkvctl`, run by the user without raised rights: it makes the work folder when it
is gone, takes the container's entries off it, deletes the profile and the user's lock file, and removes the work folder
(RD-13). (amended 2026-12-27 by step 3, accepted by the owner: see `docs/menu-agent/runtime-step-3-engine.md`) The
uninstaller of phase 5 calls it. The access entry on `menu-runtime\` goes when the folder does.

**What a user sees when it cannot be made.** The job goes on without a map, as today, and `job.log` gets one line
in the form the step has, `menu map: not made: <reason>`. The wording is the plan's; the cases are:

| Case | What the line says | What the user does |
|---|---|---|
| No runtime beside the engine (a cargo build) | no menu runtime was found | installs the release as the spec says |
| The runtime beside the engine is in a folder the user can write | the menu runtime beside the engine can be changed without administrator rights | installs the release into a folder only administrators can write |
| The engine could not set the access entry | the menu runtime's folder could not be opened to the container, with Windows' code | runs the engine raised, as the spec says |
| A file of the runtime changed | the runtime's files changed (as today) | installs again |
| No Java, or not Java 8, or not 64-bit | no Java 8 was found, and which version was | installs Java 8, or names it in `tool_paths.java` |
| Windows refused the profile | the container profile could not be made, with Windows' code | nothing in lazymkv; the code goes into a report |
| The container cannot read the runtime or Java, or the preparations no longer work | the menu runtime did not play a first session (as today), with the launcher's cause in the run's end record | restarts the engine, which sets the access entry again; installs Java where its installer puts it |

Amended 2026-12-27 by step 3 (MR3-R6): the table's first row was one row for two cases. A runtime folder that the user
can write is not passed over in silence, as part 11 and RD-8 say, but refused with a sentence of its own. The third row
is new. Every line as built is in `docs/menu-agent/agent-harness.md`.

The self-test gains rows for what can be known without starting a contained program: the runtime found and its
files unchanged, the launcher beside the engine, the access entry there, Java 8 found. The engine is raised and
starts no contained program, so whether the containment works is known only from a job's first session.

## 13. The launcher in Rust

**What it must do, as the trial's did.** These are the launcher's rules; the table of step 2 has a row for each.

- The driver runs in a container of the less-privileged kind with no capability, from a restricted copy of the
  caller's token (the Administrators group and the logon group for deny only, no privilege but the traverse one),
  on a desktop of its own, on a window station the launcher makes or, when the sign-in's station name is already
  taken, joins, in a job of one process with every user-interface restriction, with
  the child-process ban and the three process mitigations, with no console, with only its three standard handles,
  with an environment built from nothing, and with the session folder as its working folder.
  (amended 2026-12-25 by step 2: see `docs/menu-agent/runtime-step-2-launcher.md`)
- The container may read the disc tree and list its folders; read, write, make and delete inside the session
  folder; read and run the runtime; nothing else lazymkv gives it. No file of the disc tree or the session folder
  can be run. The grants on the disc tree and the session folder are made before a launch and taken away after it,
  and the next launch sweeps what a killed launcher left.
- Before the driver runs, its token, its job and the container are read back and checked on the suspended process.
  A mismatch ends it with nothing run.
- The caps: time; memory, by the job's limit and by a floor on the machine's free commit; written bytes, by the
  job's count, by the session folder's size and by a floor on the drive's free space. The trial's values stand
  (1024 MiB, a 2048 MiB commit floor, 2048 MiB written, a 4096 MiB free floor) until a step measures otherwise.
- One launch at a time for a user. (amended 2026-12-25 by step 2: see
  `docs/menu-agent/runtime-step-2-launcher.md`) System libraries that the launcher loads once it runs are loaded from
  Windows' own folder only. One library, `userenv.dll`, is loaded for it by Windows before that and is looked for beside
  the launcher first, so the rule holds only where the user cannot write the launcher's folder; the engine's gate and
  `lazymkvctl` refuse a launcher whose file or folder the user can write. (amended 2026-12-27 by step 3, accepted by the
  owner: see `docs/menu-agent/runtime-step-3-engine.md`) When any call that sets up the containment fails, the driver is
  never resumed.
- The last line of its standard output is the trial's `SBRUN rc=N cause=WORD ...` line, which the menu tool reads
  today, and the driver's own output never reaches that stream.
- Nothing inside a session folder is followed: no link, no file with more than one name.

**What changes for a release.**

1. The programs' folder and the work folder are two folders. The driver and the Java archives are read where the
   release put them; disc trees and sessions are under the work folder.
2. Java's home is an argument, held to the trial's spelling rules, and no longer a file beside the launcher.
3. Paths may hold a space. The trial refused them because it joined its arguments without quoting.
4. The profile has the product's name.
5. Every walk opens a child relative to its parent's open handle. The trial walked by path and noted this as owed
   to the product.
6. The set-up works without raised rights on a folder the user owns.
7. The mitigations are always on, and the switch that showed the driver's output is gone (RD-16).

**Where the unsafe code lives.** Calls into Windows need unsafe Rust. They stay in one module with a safe face,
beside the platform crate's process guard and user start, and the launcher's program is the rules above written on
that face. The split is the plan's.

**Its proof.** A probe program in Rust (native code, test only) tries one thing and prints one line, contained and,
as a control, uncontained. A table runs every probe and counts. Test builds of the launcher that each leave one
protection out must be caught, by the launcher's own check or by the probe. The table is one command on a Windows
machine, in the logged-on session; the trial conducted its table from the Mac. It runs twice: with the programs in
a folder without a space, and with them under Program Files, where the README puts a release and a path holds a
space (RD-27). The launcher passes when the table has the trial's rows with none failing (97 as expected of 109, 2
without a control, 10 report-only) and a row for each change above that a probe can show, the Java table passes
(17 of 17), and the 13 maps' stored scripts give their stored effects (317 entries). A row the port fails that the
trial's launcher passed is a defect of the port. The trial's C launcher stays on its local branch as the reference
and is not published (RD-21).

**After the first proof (RR-5).** A change to the launcher's code is proven again by the containment table, the
Java table and the first disc's replays before a release. Part 8 says how the gate holds a release to it.

## 14. Size, CI, and what is out of scope

**Size.** The trial's driver is 3.1 MiB and the two archives 0.8 and 0.07 MiB: about 4 MiB in the tree before
compression, plus the launcher, whose size is not known yet. `licenses\` gains six small files or a few more. Beside
the zip, each release gains libbluray's source archive (0.5 MiB) and FreeType's (2.6 MiB).

**CI without a disc.** No disc's code ever runs in CI, and this design makes no made-up disc (RD-17).

- Linux: the driver and the archives are built twice and compared; their hashes are held to the manifest.
- Windows, in cargo's tests: the launcher's rules on arguments and paths, the reading of both runtime file forms,
  the lookup, the Java version rule, the set-up's refusals. The tests' stand-in runtime keeps playing its made-up
  menu for everything above the launcher.
- Windows, the table: a contained program does start on a hosted runner, where a job runs raised and has no desktop
  session (step 2 found it). The table and the made-up Java class run there on every change to the launcher. 14 rows of
  the containment table and one of the Java table need what a runner's job lacks; they are skipped there and are
  required on the Windows machine, before `verified` is set. (amended 2026-12-27 by step 3, accepted by the owner: see
  `docs/menu-agent/runtime-step-3-engine.md`)
- The release's smoke run: the engine's self-test finds the runtime and its files unchanged.

**Out of scope:** macOS and Linux; DVDs; menus without Java; Java other than 8; Windows on ARM and 32-bit; a
machine where the user who installs is not the user who rips, and a user without administrator rights (neither was
ever tried); a user's own player profile; holding disk space (RR-3); code signing. A program that is not signed can
be blocked where Smart App Control is on, as the phase 2 design says of the engine.

## 15. The steps

Each step has its own plan and its own pull request, and the plan is approved by the owner before anything is
built. Inside every step, each push, pull request, download and action on the Windows machine is asked by name. Since
2026-12-27 steps 3 to 5 have a place in the main plan: before the installer of phase 5a (the spec, 16).

**Step 1: the driver and the Java archives, built in CI.** The driver's and the prep code's source move from the
trial's branch into `packaging/menu-runtime/`, with every name the public repository must not hold taken out. The
manifest block, the build script, the build job (twice, byte-identical), the licence files collected into the
artifact. Nothing reaches the release yet.
*The stop before it:* the owner's yes that the driver's source becomes public, and the plan's list of the runner's
new packages.
*It ends with:* two equal builds, their hashes, and the answer to part 9's two open points.

**Step 2: the launcher in Rust, and its proof.** The launcher, the probe, the table as a command, the test builds.
Then, on the Windows machine with CI's programs and step 1's driver: the table in both folders (part 13), the Java
table, the set-up without raised rights, the first disc three times an entry, then the 13 maps. The 13 discs' kept
files and the 13 maps with their scripts are held privately on the development machine and never in this
repository; the Windows machine's copies went in the trial's teardown, so they are staged again.
*The stop before it:* the plan, with the lock's delta. Before the Windows machine: the download of CI's programs,
the staging of the 13 discs' kept files, the set-up, each by name. After the first disc: the owner decides whether
the other twelve run (about six hours, the machine logged on).
*It ends with:* the table's counts, the replays' counts, and the teardown. When no launcher in Rust passes the
table, nothing ships and the owner is told what failed.

**Step 3: lazymkv finds and uses it.** The v2 runtime file beside an unchanged v1, the lookup beside the engine,
the launcher in the engine's gate, the menu's own Java lookup and its version rule, the plan file's new form with
Java's home, the access entry set by the engine, the set-up at first use by the runner, the `lazymkvctl` command
that removes it, the job's lines, the self-test's rows, the two versions in a map's `made` block, and the documents
(`agent-harness.md` gains the disk-space limit and Java 8 under "Before you turn it on").
*The stop before it:* the plan.
*It ends with:* the whole job with the mode on passing with the stand-ins, and one job on the Windows machine with a
runtime staged by hand in the release's layout.
*Amended 2026-12-27 (RR-7):* it also ends with the first disc's entries replayed on the Windows machine with Temurin 8,
installed there with its installer's defaults. Installing it is asked of the owner by name. That machine has another
Java 8 already, whose registry entry the lookup would take first, so the plan says how Temurin is chosen there and how
the lookup is shown to find it where it is the only Java. When every entry gives its stored effect, `agent-harness.md`
and the README name Temurin 8 as the recommended Java 8.

**Step 4: the release ships it.** The assembly step adds `menu-runtime\`, writes the runtime file, the licence
files and the sources' list; the smoke run; the gate's two parts of `verified`. Every place that fixes what a tree
holds changes with it:

- `.github/workflows/release.yml`: the cargo build's list of packages, and the new build job's artifact;
- `packaging/release/assemble.ps1`: its list of five programs, and its exact list of the ten files of `licenses\`;
- `scripts/engine-task.ps1`, the maintainer's script: its five required programs and its eight files of a release
  tree;
- `packaging/release/gate.sh` and `packaging/tools.json`: the new block and the launcher's digest.

*Amended 2026-12-28 by step 4, as built:*

- **The tree's exact list** is in one file, `packaging/release/tree.ps1`, with 31 names: six programs in `bin\`, three
  tools in `resources\`, four files in `menu-runtime\`, and 18 files in `licenses\` in place of ten. The assembly
  refuses a tree with a file more or less. The maintainer's script asks for the thirteen that the engine uses.
- **The four tries that step 2 owed before a release** (`docs/menu-agent/runtime-step-2-launcher.md`, "Known limits of
  the launcher") are seven rows of the containment table, which has 132 rows now. Their answers on a hosted runner are
  in `docs/menu-agent/runtime-step-4-release.md`. The answers that count are the Windows machine's, in step 5.
- **The proof of the launcher is owed again** and is run at the start of step 5, with the package's own programs.

*The stop before it:* the plan.
*It ends with:* a dry-run package that holds the runtime, checked file by file.

**Step 5: acceptance from the package.** The dry-run package is extracted on the Windows machine as the README
says, into a folder under Program Files, the engine is started from that tree, and only the agent command is set.
How the engine is started from there on that machine is the plan's. One disc with the stand-in agent, which costs
nothing; then one paid run, on the owner's word. Both parts of `verified` are recorded.
*The stop before it:* the install, and the paid run, each by name.
*It ends with:* a map made by a job that was given nothing but the command, and the mode's entry in the spec's
table changed from "installed by hand" to "shipped".
*Done 2026-12-28 and 29:* `docs/menu-agent/runtime-step-5-acceptance.md` says what was run and what it showed.

Java 11 and Java 17 are each a later step of the same shape as the Java table's part of step 2.

## 16. Risks and known limits

- **The port.** A rewrite of security code can lose a protection that the C code had by accident of its form. The
  table, the test builds that leave a protection out, and the 13 maps are the guard; none of them proves the
  absence of a hole.
- **One machine.** The containment has run on one Windows 11 machine, with one user who is an administrator. The
  lowest Windows version it works on is not known: Microsoft's pages date the container to Windows 8 and give no
  version for the less-privileged kind. The launcher checks what it set up and fails closed, so an older Windows
  gets no maps and no uncontained run.
- **Disk space is not held (RR-3).** A disc's program can take the drive's free space in one call; the floor ends
  it at its next look and the space returns when the session folder is removed. Until then another program's write
  can fail.
- **More is readable than the runtime.** Windows' own folders and both Program Files trees can be read by the
  contained program. Nothing of the user's can.
- **The wall is the Windows kernel,** which the container can still reach.
- **The preparations** for Java 8 can be broken by an update (part 10).
- **A raised engine changes an access list (RR-6).** One entry, on its own folder, for an identity that can only
  read and run there. It stays until the folder is deleted.
- **A hosted runner skips 15 rows,** so those rows' regression test lives on the owner's machine. (amended 2026-12-27 by
  step 3, accepted by the owner: see `docs/menu-agent/runtime-step-3-engine.md`)
- **Unsigned programs** (the phase 2 design's P15).
- **The compilers differ from the trial's,** for the driver. Step 2's replays are the check.

## 17. What this changes in other documents

Made by the step that builds the thing, not by this design's commit.

- The spec, 4.4: a row for the menu runtime (shipped in `menu-runtime\`, built by CI from libbluray 1.5.0 and
  FreeType 2.15.0, LGPL 2.1 or later and the FreeType License); the Java row gains agent mode as a second use and
  "Java 8"; the lookup sentence names the runtime file. Part 14's row for `tool_paths.menu_runtime` gets its
  default.
- The phase 2 design, 11.4 and 11.5: the new assets and the new folder.
- The agent mode design, 8.2 and 12: a dated note that the runtime's parts and its launcher are as this document
  says.
- `docs/menu-agent/menu-command.md`: the v2 form, the two folders, the launcher as lazymkv's own program, the plan
  file's new form.
- `docs/menu-agent/agent-harness.md` and the README: "lazymkv ships none" goes; Java 8 and the disk-space limit
  come in. Amended 2026-12-27: Java 8 is named with Temurin 8 as the recommended build, once RR-7's condition is met.
- `docs/menu-agent/step-5-engine-step.md`, "What no step holds yet": the first item goes.

## 18. The designer's calls, for the owner to check

Each with what it costs if wrong.

- **RD-1.** The driver stays C, as the trial proved it. Cost: C in a Rust repository; a second build job.
- **RD-2.** libbluray and FreeType are linked into the driver statically, as proven. Cost: the LGPL's duty is met by
  source and script and not by a library file the user can swap.
- **RD-3.** Built from pinned sources, not taken from someone's archive (approach D). Cost: build time, and a Java
  compiler and ant on the runner.
- **RD-4.** The build runs on the FFmpeg job's runner with its pinned cross-compiler. Cost: the driver's bytes and
  its C runtime differ from the trial's, and only step 2's replays show whether that matters.
- **RD-5.** Programs stay in the release folder; the work is in the user's folder. Cost: the launcher must handle
  two folders, which is new, and the release's folder needs one access entry (RR-6).
- **RD-6.** The launcher stands in `bin\` beside the engine. Cost: the engine's gate and every list of a tree's
  programs (part 15, step 4) gain one more.
- **RD-7.** A v2 runtime file without `root` and `launcher`; v1 stays readable. Cost: two forms to read and test.
- **RD-8.** With the setting empty, the engine takes the release's runtime file, and skips a folder the user can
  write. Cost: a user who extracted the zip into their own folder gets "no menu runtime was found". (amended 2026-12-27
  by step 3: it is refused with a line of its own and not skipped; see the note below the table in part 12)
- **RD-9.** Exactly Java 8, 64-bit, any update. Cost: a user whose only Java is newer gets no agent mode.
- **RD-10.** lazymkv never adds an access entry to a Java folder. Cost: a Java outside Program Files does not work.
- **RD-11.** Replaced by RR-6. What is left of it as a call: the engine sets the entry only on the release's own
  folder, never on the folder of a runtime file that a setting names. Cost: a developer's own runtime outside
  Program Files needs its entry set by hand.
- **RD-12.** One profile name for every release. Cost: two releases installed side by side share a profile.
- **RD-13.** Removal is one `lazymkvctl` command run by the user. Cost: until phase 5's uninstaller, a user who
  deletes the folder leaves the profile behind. It holds nothing and gives nothing access.
- **RD-14.** No release is published with a runtime that is not `verified` on the Windows machine. Cost: every
  change of a pin, the script, a pinned package or, by RR-5, the launcher's code needs the owner's machine again.
- **RD-15.** The port is accepted on the trial's table, the Java table and the 13 maps, the whole of it. Cost: about
  a day of the Windows machine, logged on, and the 13 discs' kept files staged there again.
- **RD-16.** The mitigations are always on and the output switch is removed. Cost: none known.
- **RD-17.** CI plays no menu, and no made-up disc is built. Cost: the driver and libbluray's Java part are first run
  together on the Windows machine.
- **RD-18.** libbluray is built unchanged, with its tools, developer tools and examples off. Cost: none known; it
  keeps a GPL-only file out of the build.
- **RD-19.** FreeType is taken under the FreeType License. Cost: one sentence in the documentation.
- **RD-20.** The driver's source reaches a user through the repository at the release's tag, not as an attached
  archive of its own. Cost: the duty leans on the tag's archive staying beside the release.
- **RD-21.** The trial's C launcher, its probe and its table are not published. The port is written from part 13
  and from that code as a reference. Cost: a reader of the public repository cannot compare the two.
- **RD-22.** The self-test shows only what is known without a contained start. Cost: a broken containment is first
  seen in a job.
- **RD-23.** Five steps, the build first and the launcher second. Cost: the CI-built driver is first run under the
  new launcher, so a fault in step 2 has two suspects; the trial's launcher can be staged to tell them apart, with
  the owner's yes.
- **RD-24.** The other documents are amended by the steps, not now. Cost: until step 5 the spec's table still says
  the runtime is installed by hand.
- **RD-25.** The v1 runtime file keeps today's contract whole, and the v2 form has its own layout and arguments.
  Cost: two layouts and two argument lists in the runner. It keeps the tests' stand-in, a developer's runtime and
  RD-23's staging of the trial's launcher working unchanged.
- **RD-26.** Java for the menu has its own lookup, run by the engine; MakeMKV's check of Java is untouched; the
  plan file gets a new form that carries Java's home. Cost: one setting, `tool_paths.java`, serves both, so a user
  who names a newer Java there for MakeMKV gets no agent mode.
- **RD-27.** The table runs in two folders, one under Program Files, and step 5 accepts from a tree extracted
  there as the README says. Cost: a folder under Program Files on the Windows machine for both, by the owner's
  yes, and the engine started from it once outside the maintainer's script.
- **RD-28.** After a change that is not a new libbluray or FreeType version (a pinned package, the build script),
  the check that sets `verified` again is the two tables and the first disc, as RR-5 says for the launcher. Cost:
  a changed compiler package is not replayed on all 13 discs.
- **RD-29** (2026-12-27). RR-7's test is the first disc, once an entry, in step 3. Cost: a menu that behaves otherwise
  under Temurin on another disc is first seen on a user's machine. A difference that comes and goes fails the replays
  and costs a map; only one that repeats every time could reach a map.

## 19. Left to the builder, and left for later

Left to the builder: the launcher's and the driver's file names, the profile's name, the command's name in
`lazymkvctl`, the keys of the v2 form, the job's and the self-test's exact sentences, how two builds of a Java
archive are made equal, the apt packages' versions, where the unsafe module sits, the table's row names, what the
launcher's digest covers, the moment at which the engine sets the access entry, the v2 form's arguments, the plan
file's new form, from what the engine reads Java's version, how step 5 starts the engine from Program Files.

Left for later, each its own design: Java 11 and 17; a made-up disc for CI; a fixed-size volume for sessions; a
user's own player profile; macOS and Linux; a Java shipped by lazymkv, if found Java turns out to cost users more
than it saves.
