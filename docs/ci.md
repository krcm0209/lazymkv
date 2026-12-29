# CI: what runs when, and why

This page is for whoever changes a workflow. The goal is that a pull request is checked as fast as it can be without
losing a check. `main` always runs everything.

## What runs

| Change | On the pull request | On `main` |
|---|---|---|
| Code, or any file no rule names | Tests on Linux and Windows, the menu programs, the notices, the guards | The same, and the tests on macOS |
| Only the lazymkv design or `docs/phase1/rust-port-tests.md`, with or without files no test reads | Tests on Linux, the notices, the guards | Everything |
| Only files no test reads | The guards | Everything |
| Something the desktop app is built from | The app job too (`app.yml`) | The app job too |
| Something the release is built from | The Release dry run too (`release.yml`) | No dry run; FFmpeg or the menu runtime when its inputs changed |

GitHub's CodeQL runs on every pull request, whatever it changes: the rules of `main` let nothing in without its
result. It takes about 13 minutes, so a pull request cannot be ready sooner than that.

To run the tests on all three systems for a branch, macOS included, start the **CI** workflow by hand on it.

## The path rules

`.github/scripts/scope.sh` holds the rules for `ci.yml`.

- **It lists what may be skipped, not what must run.** A new file or a new crate is tested without a change here.
- **The list comes from the tests.** Removing `docs/`, `experiments/`, the readmes and `scripts/` and running every
  test shows which of them a test reads: `scripts/`, the lazymkv design and `rust-port-tests.md`. The design and the
  port table are read as text, so one system is enough. `scripts/` is not on the list: some of its tests run on
  Windows only.
- **A wrong rule fails at once.** Each test job deletes the files on the list before it builds. A test that begins to
  read one of them fails on the pull request that adds the test. The fix is to take the file off the list.
- **The rules have a self-test.** The guard job runs it on every change. It also fails when a crate has no job that
  tests it, and when the app is built from a crate that `app.yml`'s paths lack.

`app.yml` keeps a list of paths, since the app is built from few of them. Its job deletes everything else first, so it
fails when the list is too short.

The other workflows run for these reasons:

- **`release.yml`** runs for the crates and the packaging, because its scripts read what the programs print.
- **`ffmpeg.yml` and `menu-runtime.yml`** run on their own only on `main`. On a pull request the Release dry run calls
  them, and a second run beside it would check nothing more.
- **`menu-launch.yml`** runs for the launcher's own inputs, on any branch.

## Why the tests are fast enough

Measured on 2026-12-28 on GitHub's standard runners, each setting once, in seconds:

| Windows | Build | Build the tests | Run the tests |
|---|---|---|---|
| Before | 73 | 235 | 1292 |
| Temporary folders on drive D: | 123 | 339 | 1102 |
| And no debug information, not incremental | 67 | 156 | 893 |
| And crates.io crates at `opt-level = 1` (with Rust's own linker, which CI does not use) | 97 | 121 | 740 |
| All crates at `opt-level = 1` (without that linker) | 250 | 706 | 731 |

- **Drive C: was the limit.** The runner's temporary folder is there, and the tests write many small files.
- **`.github/cargo-ci.toml`** has the other settings. They are not in `Cargo.toml`, because the launcher's digest covers
  that file and a developer wants debug information.
- **The menu programs have a job of their own.** No test needs them, and they took minutes after the Windows tests.
- **Two waits in the engine's test harness end sooner.** A scan no longer waits five seconds for lookups that have
  already ended unanswered.

## Caches

GitHub keeps 10 GB for the repository and drops the oldest.

- **Only `main` saves**, with one exception. What a pull request saves is of no use to any other, and the app's cache
  alone is nearly 2 GB. The exception is the OCR models: a pull request that changes them must save them for its own
  jobs, and every build checks their SHA-256.
- **FFmpeg and the menu runtime** are saved under a digest of everything they are built from. A pull request takes them
  from there; their files must still have the SHA-256 values in `packaging/tools.json`. **A run for a `v*` tag never
  reads them.** It builds from the sources, so no release depends on a cache. A run started by hand builds them too.

## What was tried or looked at and left out

- **Skipping CodeQL for documents.** The pull request would stay blocked.
- **Caching compiled crates for the tests.** The crates.io crates compile in under a minute.
- **More test threads.** Eight in place of four saved 90 seconds, and some of the engine's tests depend on time.
- **Two Windows test jobs.** They would end in about nine minutes, sooner than CodeQL does. It is the next step if the
  tests grow.
- **Excluding folders from the virus scanner, or a developer drive.** The scanner is already off on these runners, and
  the drive saved less than a minute.
- **Not testing `main` when the pull request tested the same files.** That was so for about half of the merges, and it
  would leave `main` without a result of its own.
