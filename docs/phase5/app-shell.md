# Phase 5a: the desktop app's shell

These are the notes of the desktop app's first pull request, krcm0209/lazymkv#98. The design is
`docs/superpowers/specs/2026-12-27-tray-app-design.md`, the plan
`docs/superpowers/plans/2026-12-27-tray-app-shell.md`.

## The app's lock file

The app is a workspace of its own, `crates/ui`, with its own `crates/ui/Cargo.lock`. That file was made on 2026-12-28
from GPUI Kit's own lock file at `v1.1.0` (commit `69b14e8f8481e4e675b179c38dfff33e29b304f5`), without compiling
anything and without fetching a crate's source.

The counts below come from the lock file and from crates.io's index, read on 2026-12-28, not from a build.

| Counted | Crates |
|---|---|
| In GPUI Kit's lock file | 1230 |
| In the app's lock file, for every system | 807: 803 from crates.io and our own 4 |
| Of these, used by a build of the app for Windows | 341, of which 23 only by build scripts |
| From git, or from anywhere else | 0 |
| Withdrawn on crates.io | 0 |

**Compared with the kit's lock file.** No crate is older than the kit has it. Four are newer, since our own crates use
the newer version in the root's `Cargo.lock`:

| Crate | In the kit's lock file | In the app's | Released |
|---|---|---|---|
| `regex` | 1.13.1 | 1.13.2 | 2026-11-18 |
| `regex-automata` | 0.4.18 | 0.4.19 | 2026-11-18 |
| `regex-syntax` | 0.8.11 | 0.8.12 | 2026-11-18 |
| `serde_json` | 1.0.151 | 1.0.157 | 2026-12-07 |

Four are there for our own crates and not in the kit's file in this version: `fancy-regex` 0.20.2 (2026-11-11),
`unicode-normalization` 0.1.26 (2026-10-16), `windows-sys` 0.101.0 and `windows-link` 0.101.0 (both 2026-11-30).

**Younger than 14 days.** 17 of the 803 were released after 2026-12-14, all on 2026-12-21. Every other crate is from
2026-12-14 or before.

- `gpui-kit` 1.1.0 and `gpui-base` 1.1.0 are built into the app. They are two parts of GPUI Kit, released together.
  The kit asks for `gpui-base` from 1.1.0 on, so no older version fits. Both are allowed by the owner's exception of
  2026-12-28 from the 14-day rule: it covers the kit, the crates the kit pins exactly, and `gpui-base`.
- 15 are only named in the lock file. They belong to features of the kit that the app leaves off: `gpui-component`,
  `gpui-component-macros` and `gpui-kit-assets` 1.1.0, and the twelve `gpui-fast` crates 0.1.24. The exception does not
  cover them. They may stay in the file as long as no build for Windows uses them, and none does.

`gpui` 0.3.0 and the crates that belong to it were released on 2026-12-09.

**`serde` moved in the root's lock file too.** The root's `Cargo.lock` had `serde`, `serde_core` and `serde_derive`
1.0.229. That version was withdrawn on crates.io on 2026-12-08, with no reason given, and cargo does not move a lock
file to a withdrawn version. The app's lock file has 1.0.230, released on the same day, as the kit's has. With the
owner's yes of 2026-12-28 the root moved to 1.0.230 as well: the version and the checksum of these three entries, and
nothing else in the file.

So both files give our own crates the same version of every crate they name. The test
`our_crates_use_the_same_versions_in_both_locks` compares the nine crates they name and passes.

## The app's CI job

The first run of `app.yml`, on 2026-12-28 and without a cache, with one window that shows only the name:

| Step | Time |
|---|---|
| The tests, with everything compiled for the first time | 4 min 24 s |
| The tests with the feature `demo` | 9 s |
| The program | 8 min 38 s |
| The trial program | 6 s |
| The whole job | 14 min 7 s |

The cache it saved has 1.2 GB; GitHub keeps 10 GB for the whole repository. The program is 5.1 MB as a zipped
artifact.

One licence came that the root's list does not have: BSD-2-Clause, for `arrayref`, as the plan expected.
