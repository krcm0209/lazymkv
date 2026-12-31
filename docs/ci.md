# CI: what runs when, and why

This page is for whoever changes a workflow. The goal is that a pull request is checked as fast as it can be without
losing a check.

## What runs

| Change | On the pull request | On `main` |
|---|---|---|
| Code, or any file no rule names | Tests on Linux and Windows, the menu programs, the notices, the guards | The same, and the tests on macOS |
| Only the lazymkv design, `docs/phase1/rust-port-tests.md`, `docs/phase5/app-status-words.md` or `docs/phase5/review-words.md`, with or without files no test needs | Tests on Linux, the notices, the guards | Everything |
| Only files no test needs | The guards | Everything |
| Something the desktop app is built from | The app job too (`app.yml`) | The app job too |
| Something the release is built from | The Release dry run too, with its install job (`release.yml`) | No dry run; FFmpeg or the menu runtime when its inputs changed |

GitHub's CodeQL runs on every pull request, whatever it changes: the rules of `main` let nothing in without its
result. It takes about 13 minutes, so a pull request cannot be ready sooner than that.

A run on `main` goes on to its end when the next change is merged. Of the merges that wait meanwhile, GitHub keeps only
the newest, so a commit in between may have no run of its own. The next run tests its changes too.

To run the tests on all three systems for a branch, macOS included, start the **CI** workflow by hand on it.

## The path rules

`.github/scripts/scope.sh` holds the rules for `ci.yml`.

- **It lists what may be skipped, not what must run.** A new file or a new crate is tested without a change here.
- **The list comes from the tests.** Removing `docs/`, `experiments/`, the readmes and `scripts/` and running every
  test shows which of them a test needs: `scripts/`, the lazymkv design, `rust-port-tests.md`,
  `app-status-words.md` and `review-words.md`. The design, the port table and the app's words are read as text, so
  one system is enough. `scripts/` is not on the list: some of its tests run on Windows only.
- **A test that begins to need a skipped file fails at once.** Each test job deletes the files on the list before it
  builds, so the test fails on the pull request that adds it. The fix is to take the file off the list. The four
  documents that are tested on Linux only have no such check: keep the tests that read them free of Windows.
- **A few tests read more when the private evidence repository is there.** CI does not have it and skips them, so the
  list is right for CI and says nothing about a run on a developer's machine.
- **The rules have a self-test.** The guard job runs it on every change. It also fails when a crate has no job that
  tests it, when the app is built from a crate that `app.yml`'s paths lack, and when `app-start.ps1` does not start the
  shipped app as the engine starts it.

`app.yml` keeps a list of paths, since the app is built from few of them. Its job deletes everything else first, so it
fails when the list is too short.

The other workflows run for these reasons:

- **`release.yml`** runs for the crates and the packaging, because its scripts read what the programs print. The desktop
  app is in the release, so a change of it runs the dry run too, and its `app` job builds it once more. The trial run of
  the zip fails when the engine does not start the app. The zip is unpacked directly below `%ProgramFiles%` for that,
  since the engine starts no app from below a folder that an ordinary program could change. The same run makes the Setup
  file, and a second one for the test. Then the job `install` tries them with `packaging/installer/install-test.ps1`, in
  three parts that run at the same time, each on a fresh Windows with a limit of 30 minutes: `update`, `refused` and
  `window`. On 2026-12-31 the script itself took 64 s, 25 s and 137 s. The job that publishes a release waits for all
  three ([what each part tries](phase5/installer.md#the-install-test)).
- **`ffmpeg.yml` and `menu-runtime.yml`** run on their own only on `main`. On a pull request the Release dry run calls
  them, and a second run beside it would check nothing more.
- **`mkvmerge-libraries.yml`** is called by the Release dry run too. On its own it runs only on `main`, where it saves
  what it downloaded.
- **`menu-launch.yml`** runs for the launcher's own inputs, on any branch.

## Why the tests are fast enough

- **Windows has two test jobs.** One takes the test files whose names begin with an e, the engine's among them; the
  other takes everything else. Each half runs for about as long as the other. The two patterns cannot leave a file out.
- **The menu programs have a job of their own.** No test needs them, and they took minutes after the Windows tests. The
  job builds the workspace as a developer does, so the two Windows test jobs build only what their tests need.
- **The tests' temporary folders are on drive D:.** The runner's own folder is on drive C:, which the tests kept busy
  with many small files while D: was idle.
- **`.github/cargo-ci.toml`** has the other settings. They are not in `Cargo.toml`, because the launcher's digest covers
  that file and a developer wants debug information.
- **Two waits in the engine's test harness end sooner.** A scan no longer waits five seconds for lookups that have
  already ended unanswered.
- **A failed test does not stop the others** (`--no-fail-fast`), so one run shows all that is wrong.

What it gave, in minutes on GitHub's standard runners. "Before" is the median of the runs of 2026-12-28, "after" the
runs of the pull request that made the change, one or two of each:

| | Before | After |
|---|---|---|
| A pull request that changes code: `ci.yml` without macOS, from start to end | 34 | 13 |
| The Windows tests | 32 | 11 and 7, beside each other |
| The Linux tests | 14 | 10 to 12 |
| The crate notices | 3 | 1 |
| The Release dry run, from start to end | 16 | 11 |
| A pull request that changes only documents: `ci.yml` without macOS, from start to end | 34 | 1 |

Both Windows jobs together ran the 7,231 tests by name that the one job ran on `main` for the same code.

The settings were chosen by a trial on 2026-12-28, on GitHub's standard Windows runner, each once, in seconds:

| Settings | Build | Build the tests | Run the tests |
|---|---|---|---|
| Before | 73 | 235 | 1292 |
| Temporary folders on drive D: | 123 | 339 | 1102 |
| And no debug information, not incremental | 67 | 156 | 893 |
| And crates.io crates at `opt-level = 1` | 97 | 121 | 740 |
| All crates at `opt-level = 1` | 250 | 706 | 731 |

The trial compares settings and is not a record of green runs. It ran its steps in Git Bash, and 11 tests fail there.
The third row's run also lacked the files of `scripts/`, so their tests ended early. The fourth row's run linked with
Rust's own linker, which CI does not use.

## Caches

GitHub keeps 10 GB for the repository, drops first what no run has read for the longest time, and drops what nobody
read for seven days. The 10 GB are nearly always full: on 2026-12-30 an entry that no run read lasted about 40 hours.

- **Only `main` saves**, with one exception. What a pull request saves is of no use to any other, and the app's cache
  alone is nearly 2 GB. The exception is the OCR models: a pull request that changes them must save them for its own
  jobs.
- **FFmpeg and the menu runtime** are saved under a digest of everything they are built from. A pull request takes them
  from there; their files must still have the SHA-256 values in `packaging/tools.json`. **A run for a `v*` tag never
  reads them.** It builds from the sources. A run started by hand builds them too.
- **A release reads three caches: the OCR models, the library sources and the kept downloads.** The build compares both
  models with the SHA-256 values in the source, and the release's assembly does so again. The library sources are the
  downloads that `mkvmerge-libraries.yml` makes, the sources of the libraries inside `mkvmerge.exe` and MKVToolNix's
  own two files, about 400 MB: each is compared with its SHA-256 value in `packaging/tools.json` before it is used. The
  next part is about the kept downloads.
- **The Release dry run of a pull request reads the app's cache too**, which `app.yml` saves, so that the desktop app is
  not built from nothing there. A run for a `v*` tag and a run started by hand do not read it: what a release holds of
  the app is compiled in the run that makes it.
- **When a saved build is gone**, pull requests build FFmpeg and the menu runtime twice again. That costs minutes and
  nothing else. Starting the **FFmpeg** and **Menu runtime** workflows by hand on `main` saves them again.

## When a download server is down

`main` keeps one copy of each file that `packaging/tools.json` names by its address and SHA-256: MKVToolNix, the source
archives and Inno Setup, about 75 MB together. The action `.github/actions/kept-downloads` restores them, and a job goes
to the address only when it has no good copy.

- **The library sources and their build recipes are not among these copies.** The sources are too large, and the
  recipes come out of a git repository. Both have the cache named above. When that is gone, `mkvmerge-libraries.yml`
  downloads them, and fails while one of their servers is down, as Codeberg was on 2026-12-30.
- **A copy is checked like a download.** Every use compares the file with its SHA-256 in the manifest, wherever it came
  from. A copy with other bytes is not used.
- **The two build scripts do not know of the copies.** They are inputs of the digests that the proofs on the Windows
  machine are recorded under, so changing them would undo those proofs. The jobs put a small program named `curl` in
  front of the real one. It hands a script the copy, and the script checks the SHA-256 as ever.
- **Only `main` saves the copies**, in a job of `ci.yml` that looks for them on every push. When a server is down just
  then, nothing is saved, the run stays green, and the next push tries again. Starting **CI** by hand on `main` does the
  same.
- **When the copies are gone**, a pull request or a release downloads from the addresses, with six more tries over 90
  seconds or longer. It can then fail while a server is down.
- **When the manifest changes**, a pull request uses the old copies for what did not change and downloads the rest.

These still come from outside on every run that needs them:

| What | From | Where |
|---|---|---|
| The Rust toolchain and the crates | static.rust-lang.org, crates.io | Nearly every job |
| Actions, and the tests' FFmpeg | GitHub | Nearly every job; the tests |
| MKVToolNix for the tests, the cross-compilers | Ubuntu's package servers | The Linux tests; the builds of FFmpeg and the menu runtime |
| The FFmpeg that makes layer 2's input files | Chocolatey | `ffmpeg.yml`, which the Release dry run and a release call |
| FFmpeg and MKVToolNix | Homebrew | The macOS tests |

## What was tried or looked at and left out

- **More tries alone, for a server that is down.** On 2026-12-29 and 2026-12-30 the server of FreeType's sources failed
  four tries over one to three minutes.
- **A second address for FreeType's sources.** The address is an input of the menu runtime's digest, so a new one would
  undo its proof on the Windows machine.
- **Skipping CodeQL for documents.** The pull request would stay blocked.
- **Caching compiled crates for the tests.** The crates.io crates compile in under a minute.
- **More test threads.** Eight in place of four saved 90 seconds, and some of the engine's tests depend on time.
- **The release gate's self-test beside the release build, on one runner.** The self-test took nearly twice as long
  there, and the job saved 80 seconds. It has a job of its own.
- **Excluding folders from the virus scanner, or a developer drive.** The scanner is already off on these runners, and
  the drive saved less than a minute.
- **Not testing `main` when the pull request tested the same files.** That was so for about half of the merges, and it
  would leave `main` without a result of its own.
