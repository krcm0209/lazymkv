# Contributing to lazymkv

This file is for people who want to build lazymkv, change it or understand how it is put together. To use it, start
with the [README](README.md).

lazymkv is a Rust workspace. Most of it builds and is tested on Linux, macOS and Windows with no disc and no network;
only the engine itself needs Windows, a drive and MakeMKV.

- [Ways to help](#ways-to-help)
- [Building and running from source](#building-and-running-from-source)
- [Tests](#tests)
- [What CI checks](#what-ci-checks)
- [How the code is laid out](#how-the-code-is-laid-out)
- [Test data, and what never goes in this repository](#test-data-and-what-never-goes-in-this-repository)
- [Bundled tools and their pins](#bundled-tools-and-their-pins)
- [Where the design is written down](#where-the-design-is-written-down)
- [Pull requests](#pull-requests)
- [Releases](#releases)

## Ways to help

- **Tell us about a disc lazymkv got wrong.** Find the job with `lazymkvctl status`, or an older one with `lazymkvctl
  history`, and run `lazymkvctl report JOB`. It writes one text file into the current folder, or to the place you give
  with `--to FILE`, and sends nothing. Read the file, open an issue, and say what you expected. Attach the file, and do
  not paste what the command printed, since that shows your folder.
  - **An issue is public.** The name of your Windows account, your folders, your keys and the text of the subtitles are
    taken out of the file. It does show which disc it is, with every name that is on the disc, also a person's.
    `lazymkvctl report JOB --small` does not name the disc, and we can do less with it.
    [What each form holds](docs/privacy.md#a-problem-report).
  - **Do not post the output of `review --json` or `plan`.** Both hold your folders, and `review --json` also holds
    lines of the subtitles.
  - **No job?** lazymkv makes none for a disc that it could not read at all. Then tell us what the message said, without
    the names of your folders.
  - Never attach anything ripped from a disc, a MakeMKV key or a TMDb token.
- **Tell us what is hard to use,** for example with a screen reader, by keyboard or with large text.
  [ACCESSIBILITY.md](ACCESSIBILITY.md) says what is known, what nobody has tried, and what a change has to keep to.
- **Report a security problem in private.** [SECURITY.md](SECURITY.md) says how.
- **Fix a bug or build something.** For anything that changes what lazymkv decides (which title, which tracks, what
  name), open an issue first. Those rules were settled one by one with their reasons written down, and a change needs
  to be weighed against them. See [Where the design is written down](#where-the-design-is-written-down).

One person looks after lazymkv in their free time, so an answer can take a while, and not every idea fits. The
[code of conduct](CODE_OF_CONDUCT.md) holds for everybody who takes part.

## Building and running from source

You need [rustup](https://rustup.rs/). The toolchain is pinned in `rust-toolchain.toml`, and rustup installs it the
first time you run cargo in the checkout. On Windows you also need the Visual Studio Build Tools with the Windows SDK.

```bash
cargo build --workspace --locked
```

Two things to know about that first build:

- **It downloads the two OCR model files** (about 12 MB) from the ocrs project's model bucket, by pinned URL, and
  checks each file's SHA-256. To build without the network, put `text-detection.onnx` and `text-recognition.onnx` in a
  folder and name it in `LAZYMKV_OCRS_MODELS`.
- **The OCR engine is slow to compile.** Add `--exclude lazymkv-ocr` to leave it out, as CI does on macOS and Windows.
  Nothing else in the workspace links it.

Always pass `--locked`. `Cargo.lock` is committed and changes only on purpose (see
[Pull requests](#pull-requests)).

### Try it without a disc

`lazymkv-dev` runs the decision rules over recorded MakeMKV output, on any system. This plans a disc from one of the
public scan logs in the repository:

```bash
cargo run -q -p lazymkv-dev --locked -- plan "corpus/thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc01.txt"
```

It prints the plan as JSON: how the disc was identified and how sure lazymkv is, which titles it would rip and in
which mode, and anything it would ask about. `lazymkv-dev --help` lists the other commands, and
[`docs/phase1/decision-core.md`](docs/phase1/decision-core.md) describes `plan` and `decide`.

### Run the engine from a source build

On Windows:

```powershell
cargo build --locked --release -p lazymkv-engine -p lazymkv-ocr -p lazymkv-ctl -p lazymkv-tools
```

That gives `lazymkv-engine.exe`, `lazymkv-ocr.exe`, `lazymkvctl.exe`, `lazymkv-menu-run.exe` and `lazymkv-menu.exe` in
`target\release`. The engine starts the OCR worker from its own folder. A source build has no bundled tools, so the
engine looks for ffprobe and ffmpeg in this order:

1. the paths in the `tool_paths` setting (`ffprobe`, `ffmpeg`, `makemkvcon`, `java`);
2. a `resources` folder beside the folder that holds the engine, which is where the release zip puts them;
3. MakeMKV's own install folder, for `makemkvcon`;
4. a folder on `PATH`.

A `resources` or `PATH` folder counts only when a process that is not elevated cannot write to it. From there, start
`target\release\lazymkv-engine.exe` in an elevated PowerShell and leave that window open. Then follow the README's
[Getting started](README.md#getting-started) from step 3, with your `target\release` as the `bin` folder. The
self-test's row for the start at sign-in fails for a source build, since only Setup makes that task.

**The desktop app** is a workspace of its own, which the command above does not build:

```powershell
cargo build --manifest-path crates/ui/Cargo.toml --locked --release
```

That gives `lazymkv.exe` in `crates\ui\target\release`, or in `release` of the folder that `CARGO_TARGET_DIR` names.

**Agent mode from a source build.** Agent mode is off by default, and none of this is needed without it. A source build
has no menu runtime, so name a runtime file in `tool_paths.menu_runtime`
([its two forms](docs/menu-agent/menu-command.md#the-runtime-file)). A file of the second form needs a sixth program
beside the engine, lazymkv's launcher, which is built in a call of its own, as CI builds it:

```powershell
cargo build --locked --release -p lazymkv-menu-launch
```

That gives `lazymkv-menu-launch.exe` in `target\release`. The driver and the Java archives that such a file lists are
the artifact of the **Menu runtime** workflow (`.github/workflows/menu-runtime.yml`). Agent mode refuses programs that a
process that is not elevated can write to, so copy the six programs into a folder that only administrators can write.
You also set the access entry on your runtime's folder yourself:
[What the mode leaves on your machine](docs/menu-agent/agent-harness.md#what-the-mode-leaves-on-your-machine) has the
command. The launcher works on Windows only; on other systems only the tests' stand-in is played.

`lazymkv-engine.exe --data DIR` keeps the engine's data in `DIR`; the default is `%ProgramData%\lazymkv`. Jobs,
`settings.json` and the logs live there.

### Build the release zip

The **Release** workflow (`.github/workflows/release.yml`) builds the zip and the Setup file from one release tree: the
six programs, the desktop app, a minimal FFmpeg built from source, mkvmerge, agent mode's menu runtime, and the
licences. It runs on pull requests that touch the code or the packaging and can be started by hand, and uploads the
artifact `lazymkv-release-dry-run`. A second artifact, `lazymkv-release-library-sources`, holds the sources of the
libraries inside `mkvmerge.exe`, a few hundred megabytes. The Setup file is `lazymkv-<version>-setup.exe`, made with
Inno Setup, which `packaging/tools.json` pins (`inno_setup`), and the job `install` tries it on GitHub's Windows. Its
logs and pictures are the artifacts `lazymkv-install-<part>` ([the installer's notes](docs/phase5/installer.md)). The
files of the zip are listed in `packaging/release/tree.ps1`, and a file more or less fails the build. So a new program,
tool or licence file goes into `tree.ps1`, which names every file, and into `packaging/release/assemble.ps1`, which
copies them (its `$programs`, its FFmpeg files, its licence lists). A file of the menu runtime also goes into
`packaging/tools.json` (`menu_runtime.built.files`) and `packaging/release/gate.sh`. The tests in
`crates/fake-tools/tests/scripts.rs` hold the counts. A file that a release no longer has also needs a line in
`packaging/release/retired.txt`, so that Setup deletes it at an update; `packaging/release/earlier.ps1` fails without
one. Until the first release there is no earlier one to hold it against.

It creates a draft release only for a pushed `v<version>` tag. `packaging/release/gate.sh publish` refuses

- while the workspace version is `0.0.0`;
- while one of the three parts below was not checked on a real Windows machine;
- while the sources of the libraries inside `mkvmerge.exe` are not listed (`library_sources` in `packaging/tools.json`).
  They are listed, and `packaging/release/assemble.ps1` attaches what is listed
  ([notes](docs/phase2/mkvmerge-library-sources.md)).

Today only the first holds, and it is enough: no release can be published yet.

### Scripts you can ignore

`scripts/box.sh` and most of `scripts/phase0/` drive the maintainer's own ripping machine over SSH. They hard-code its
host name and its `C:\lazymkv` folders, and you do not need them.

## Tests

```bash
cargo test --workspace --locked
```

Add `--exclude lazymkv-ocr` to skip the OCR worker's tests. What to expect:

- **No disc, drive or network is needed.** Whole jobs run against stand-ins: `fake-tool` plays the part of
  `makemkvcon`, `ffprobe` and `ffmpeg` by replaying scenarios from `corpus/scenarios/`, and the operating
  system is an in-memory fake. TheDiscDB and TMDb answers are replayed from recordings.
- **Some tests print `skipped: ...` and pass.** They compare against the maintainer's private recordings
  ([below](#test-data-and-what-never-goes-in-this-repository)), which you will not have. That is expected.
- **A second layer runs the real tools.** `cargo test -p fake-tools --locked --test layer2` runs ffprobe and ffmpeg
  (7.0 or later) on generated files. It finds them on `PATH`, or where `LAZYMKV_TEST_FFPROBE` and
  `LAZYMKV_TEST_FFMPEG` point, and skips when they are missing. With `CI` set, a missing tool is a failure.
- **The engine's tests wait on real timers.** On a busy machine some can time out. If a run fails only at waits in the
  `fake-tools` or `lazymkv-engine` tests, run them again with `-- --test-threads=2`.
- **`#[ignore]` tests are not for a normal run.** They are the live checks against TheDiscDB and TMDb and the tests
  that need a real drive, a real share or the Windows credential store. They run on a ripping machine, on purpose.
- **The OCR trial is behind a feature.** `cargo test -p lazymkv-dev --features ocr-trial --locked ocr_trial` builds
  and tests `lazymkv-dev ocr-trial`, the only `lazymkv-dev` build that links the OCR engine.

There is no formatter or linter step in CI and no `rustfmt.toml`. The code is wrapped at 120 columns, which rustfmt's
defaults would rewrite, so do not run `cargo fmt` over files you touch. Match the code around your change.

## What CI checks

Every pull request runs `.github/workflows/ci.yml`. [docs/ci.md](docs/ci.md) says when a job is left out, and why:

| Job | What it does |
|---|---|
| `models` | Decides in which jobs the change is tested, and fetches the two OCR model files once and caches them for the other jobs. |
| `test` | Builds and tests the workspace on Linux and Windows with `--locked`, and on macOS once the change is on `main`, with a real FFmpeg installed for the second layer. Linux also builds the OCR worker, runs the `ocr-trial` tests and checks that the OCR engine is linked into `lazymkv-ocr` only. On Windows the tests are in two jobs. |
| `programs` | Builds the workspace on Windows as a developer does, and keeps agent mode's programs as an artifact. |
| `downloads` | On `main` only: keeps a copy of the files that a release and its builds download, so that a server that is down stops no run. |
| `guard` | Fails if anything under `corpus/owner/` is tracked, if any file holds something shaped like a TMDb token, if a path rule no longer fits the repository, or if `Cargo.toml` names a release version that `CHANGELOG.md` has no text for. |
| `notices` | Regenerates the third-party licence notices with `cargo about` and fails if they differ from `crates/ctl/crate-notices.txt`, or for the desktop app's crates from `crates/ui/crate-notices.txt`. |

A pull request that changes something the desktop app is built from also runs `.github/workflows/app.yml`. Those are
`crates/ui`, `crates/app-model`, `crates/core`, `crates/platform`, the root `Cargo.toml`, the toolchain pin and
`.cargo`. So does a change of the workflow itself or of the two scripts in `.github/scripts` it uses:

| Job | What it does |
|---|---|
| `app` | On Windows only: tests the app, builds it and the trial program, keeps both and pictures of the pages as artifacts, and really starts the trial program and, for a short time, the shipped one. |

A pull request that touches `crates/`, `packaging/`, the manifests or the toolchain pin also runs the Release dry run,
which fetches the sources of the libraries inside `mkvmerge.exe` and holds their list to the program, assembles the zip
and the Setup file, starts the launcher and the engine from the zip on a Windows runner, and tries Setup on three more.
FFmpeg and the menu runtime are built twice each, and the two builds must be identical; a pull request that does not
change what they are built from takes `main`'s finished build. The dry run builds the desktop app too, in a job of its
own, so a change of `crates/ui` or `crates/app-model` runs it as well.

Four things that catch people out:

- **You added or removed a layer-2 test.** `.github/workflows/ffmpeg.yml` requires an exact count
  (`test result: ok. 16 passed; 0 failed`). Change the number there and in the comment above it.
- **You changed a dependency.** The `notices` job fails until `crates/ctl/crate-notices.txt` matches. Download the
  job's `crate-notices` artifact and commit it as that file. For the desktop app it is `crates/ui/crate-notices.txt`,
  from the artifact `app-crate-notices`.
- **You moved a crate that our own crates name directly.** The desktop app has a lock file of its own,
  `crates/ui/Cargo.lock`, and the test `our_crates_use_the_same_versions_in_both_locks` fails until both have the same
  version. It prints the command to run.
- **You changed an OCR model pin.** The two SHA-256 values are repeated in `crates/ocr-models/src/pins.rs`,
  `packaging/tools.json` and the `env` block of all three workflows.

The `main` branch takes changes only through pull requests, with signed commits and a linear history, and CodeQL
scans every pull request.

## How the code is laid out

| Crate | Builds | What it holds |
|---|---|---|
| `crates/core` | library | Every decision, with no I/O: the MakeMKV output parser and disc model, identification, the title planner, the audio and subtitle rules, naming, the check of a rip against its scan, confidence, the job state machine, the review sheet, and the decoders for bitmap subtitles. |
| `crates/platform` | library | What lazymkv asks of the operating system (drives, eject, shares, the credential store, child processes, the named pipe) as traits, with the Windows implementations and in-memory fakes. |
| `crates/tools` | library | Drivers for `makemkvcon`, `ffprobe`, `ffmpeg` and the OCR worker: command lines, watchdogs, parsed output, and finding each tool. |
| `crates/clients` | library | TheDiscDB and TMDb over HTTPS, and a transport that replays recorded answers in tests. |
| `crates/engine` | `lazymkv-engine` | The job owner: the pipeline's steps, persistence, restart, cleanup, notifications and the IPC server. Windows only. |
| `crates/ctl` | `lazymkvctl` | The command line. The engine commands go over the named pipe; `plan`, `decide`, `retune`, `licenses` and `export-models` run locally. |
| `crates/app-model` | library | What the desktop app decides and says, without a window: how it starts, what follows from each event, colors, sizes, and every sentence of the app. |
| `crates/ui` | `lazymkv` | The desktop app's window and icon, on GPUI Kit. A workspace of its own with its own `Cargo.lock`, so no command for the whole workspace builds it. `app.yml` and `release.yml` do. Windows only. |
| `crates/ocr` | `lazymkv-ocr` | The OCR worker process, and the only crate that links the OCR engine (ocrs and rten). |
| `crates/ocr-models` | library | The two ocrs model files, fetched and checked by its build script and embedded. |
| `crates/dev` | `lazymkv-dev` | Developer commands over recordings: `plan`, `decide`, `retune`, `compare-job`, menu maps and the phase 0 analysers. The engine and `lazymkvctl` call its library. |
| `crates/capture` | `lazymkv-capture` | Records a tool's output with its timing, snapshots a disc's file list, ejects. Used to make recordings. |
| `crates/fake-tools` | `fake-tool` | The stand-in for the external tools, and the home of every test that runs a whole job. |

Two rules hold the design together. `core` does no I/O, so every rule can be tested against recorded inputs on any
system. And everything that touches Windows sits behind a trait in `platform`, so the engine's own logic runs in tests
on Linux and macOS, and a port has one place to go.

Elsewhere in the tree:

- `corpus/` holds recorded test inputs ([below](#test-data-and-what-never-goes-in-this-repository)).
- `packaging/` holds the release build: `tools.json` (the pins), `ffmpeg/` (the FFmpeg build), `menu-runtime/` (the menu
  driver's source and build), `menu-launch/` (the launcher's build), `mkvmerge/` (the sources and licence texts of the
  libraries inside `mkvmerge.exe`), `installer/` (Setup's script and its test) and `release/` (the zip's assembly, its
  gate and its smoke test).
- `docs/` holds the design, the plans and the notes of each pull request, and `docs/images/` the README's
  illustrations. Those are hand-written SVG files with light and dark colours in one file; edit them as text and look
  at them in a browser.
- `experiments/ocrs-trial/` is a separate little workspace: the trial that compared the ocrs OCR engine with Tesseract.

## Test data, and what never goes in this repository

[`corpus/README.md`](corpus/README.md) has the full account. In short:

- `corpus/scenarios/` holds replay scenarios for `fake-tool`. `movie-direct/` is a made-up film disc, and each
  `movie-direct-*` folder holds only the files it changes. Every value in them is invented.
- `corpus/thediscdb/` holds real MakeMKV scan logs with human-labelled titles, pinned from
  [TheDiscDB's data repository](https://github.com/TheDiscDb/data) (MIT). `corpus/thediscdb-api/` holds saved API
  answers for the same discs.
- `corpus/owner/` is where the maintainer's own disc recordings are cloned from a private repository. They hold
  navigation files copied from commercial discs and TMDb data that is not ours to republish, so they stay private. The
  folder is ignored by git, and the tests that need it skip without it.

The repository is public. Before you commit, make sure the change holds none of these:

- audio, video or subtitle streams from a disc, or text read from a disc's subtitles;
- a TMDb token, a MakeMKV key, or an `AACS/Unit_Key_RO.inf` file;
- anything under `corpus/owner/`;
- your machine's user name in a recorded path or log. Recordings replace it with `USER`.

`scripts/phase0/check-names.sh` checks the last two and prints nothing when all is well. If you record your own discs
to work on a rule, keep those recordings out of the repository too.

## Bundled tools and their pins

`packaging/tools.json` has four kinds of pin:

1. **What comes from others,** by URL and SHA-256: the MKVToolNix release and its source, the source of each library
   inside `mkvmerge.exe`, the sources of FFmpeg, zlib, libbluray and FreeType, each with its version too, and the two
   OCR models, which have none. The build recipes of `mkvmerge.exe`'s author are pinned by commit and by the SHA-256 of
   git's archive of it. The build machine's packages are pinned by version.
2. **The built FFmpeg,** by the SHA-256 of its two programs. `packaging/ffmpeg/build.sh` builds it from source in
   `.github/workflows/ffmpeg.yml`, twice, and the two results must be byte-identical and match the manifest.
3. **The built menu runtime,** in the same way: the driver and its two Java archives, built by
   `packaging/menu-runtime/build.sh` in `.github/workflows/menu-runtime.yml`.
4. **The menu launcher,** by a digest of its inputs only. Two builds of the same sources give different bytes, so the
   manifest holds no hash of the program. `packaging/menu-launch/inputs-digest.sh` says what the inputs are. lazymkv's
   version is not one of them.

Changing a pin is more than an edit. For each of the last three the manifest also records a check on a real Windows
machine (`verified`), and that record lapses when any input changes: a pin, a build script, the driver's source, the
launcher's source. `bash packaging/release/gate.sh status` says where things stand, one line for each, and a release
cannot be published until all three have been checked. All three have been: the menu runtime and the launcher on
2026-12-28, when the maintainer ran the launcher's tables and a disc's menu with a package's own programs
([the notes](docs/menu-agent/runtime-step-5-acceptance.md)).

So a change to the launcher's code, or to anything the menu driver is built from, asks for that check again, on a
Windows machine with a disc's menu files. The two `inputs-digest.sh` scripts in `packaging/menu-launch/` and
`packaging/menu-runtime/` say exactly which files those are. Say so in the pull request.

**A new MKVToolNix version** changes more than its pins in `packaging/tools.json`: `ci.yml` names the version too, and
the list of the libraries inside `mkvmerge.exe`, with its recipes, marks, licences and texts, must follow the new
program. The job of `.github/workflows/mkvmerge-libraries.yml` fails when it finds a difference, and says what differs.
It does not find all of them: a new version can pass it, and no check in it reads a licence, so a changed licence, a new
notice or a new name in MKVToolNix's `src/` does not fail it. A green job does not replace reading the texts.
[The next change of the MKVToolNix pin](docs/phase2/mkvmerge-library-sources.md#the-next-change-of-the-mkvtoolnix-pin)
has the steps.

lazymkv never downloads a tool, a model or any other program while it runs. Keep it that way.

## Where the design is written down

Almost every decision in lazymkv has a written reason, and the code points at it. A comment such as
`(design part 10.11; T5-R36)` names a part of a design document and a ruling made while building it.

| Where | What is there |
|---|---|
| [`docs/superpowers/specs/2026-10-04-lazymkv-design.md`](docs/superpowers/specs/2026-10-04-lazymkv-design.md) | **Start here.** The design: requirements (R1 to R8), the owner's decisions (D1 to D25), the pipeline, every decision rule, naming, states and failures, settings, and the build phases. |
| `docs/superpowers/specs/` | The design of each phase and feature: the engine, unsure discs and failures, menu maps, the agent mode. |
| `docs/superpowers/plans/` | The step-by-step plan each pull request was built from. |
| `docs/phase0/` | The experiments on real discs that the rules rest on, one report each. |
| `docs/phase1/`, `docs/phase2/`, `docs/phase3/` | The notes of each phase: what was built, how to run it, how it was accepted, and every ruling with its ID. |
| `docs/menu-maps/`, `docs/menu-agent/` | The menu map format, and the notes of the agent mode's steps. |

The letters in a ruling's ID say where to find it. `R` and `D` numbers are in the design. `OR` numbers are the
owner's rulings, and `T<n>-R` and `T<n>-E` numbers are rulings made while planning and while building a pull request;
they are in that phase's notes. Other letters (`P`, `S`, `W`, `Y`, `Z` and more) belong to one phase's design or notes.
When in doubt, search the `docs/` folder for the ID.

Where things stand: phases 0 to 4 are done (the evidence, the decision core, the engine, unsure discs and failures,
TV and editions). Next come a short phase of guards against filing wrongly (4b), then the first version of the desktop
app with an installer and a first test release (5a). Section 16 of the design lists all phases with what each delivers,
and its part 16.1 holds the plan updates cited as `PU` numbers.

## Pull requests

- **One change, with its tests.** Every rule in `core` has a test for its normal case and for each of its guards. A
  change to a rule changes or adds those tests.
- **Say why.** Where a change follows from a design part or a ruling, name it in the comment, as the surrounding code
  does. Where it departs from one, say so in the pull request.
- **Sign your commits.** The `main` branch accepts only signed commits. Pull requests are squash-merged, so the pull
  request's title becomes the commit's title: a plain sentence about what changed, or a `docs:` or `ci:` prefix for a
  small change of that kind.
- **Leave `Cargo.lock` alone** unless the change is a dependency update, and then make that the whole pull request.
  Several crates are pinned exactly on purpose (`ocrs`, `rten`, `windows-sys`); the comments in `Cargo.toml` say why.
- **Leave `CHANGELOG.md` alone.** It is written once for each [release](#releases), so that pull requests do not
  conflict there.
- **Run the checks** in [Test data](#test-data-and-what-never-goes-in-this-repository) before you push.

lazymkv is MIT-licensed, and contributions are accepted under the same licence.

## Releases

Only the maintainer makes a release:

1. **A pull request raises the version** in the root `Cargo.toml` and in both lock files, and gives `CHANGELOG.md` a
   section for it. The heading is the version alone, such as `## 0.1.0`. The section says what is new for somebody who
   uses lazymkv, without phase names or ruling IDs. Links have their full address, and each paragraph or list entry is
   one line, since the text is also shown on the release's page, which keeps line breaks.
2. **A tag `v<version>`** on the merged commit starts the Release workflow. It builds everything again and makes a
   draft release with that section as its text. It makes none, and says why, while something a release needs is
   missing, such as a [bundled tool's](#bundled-tools-and-their-pins) check on a real machine or the sources of the
   libraries inside `mkvmerge.exe`.
3. **The maintainer reads the draft and publishes it.** Nothing is published by itself.
