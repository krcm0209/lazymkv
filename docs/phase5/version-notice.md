# Phase 5a, PU-10: the notice about a new version

These are the notes of the installer's third pull request (krcm0209/lazymkv#152), built on the branch
`claude/installer-pr3-version-notice`. The plan is
`docs/superpowers/plans/2026-12-29-installer-pr3-version-notice.md` ("the plan"). The design is
`docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), part 6.6. The notes of the two pull requests
before it are `docs/phase5/small-protections.md` and `docs/phase5/stopping-and-coming-back.md`.

"The data folder" is `C:\ProgramData\lazymkv`, or the folder that `--data` names.

## What was built

| Part | Where | What it does |
|---|---|---|
| The numbers | `crates/core/src/new_version.rs` | Reads a version, compares two, and decides when to ask and what to tell |
| The question | `crates/clients/src/releases.rs` | Asks GitHub for the newest release and gives back its number or a reason |
| The setting | `version_check` in `crates/core/src/settings.rs` | Turns it off; on by default |
| The look and the message | `look_for_version` and `on_version_answer` in `crates/engine/src/owner.rs`; `words.rs` | Asks once a day, and tells once for each version |
| The record | `version-check.json`, in `crates/engine/src/store.rs` | When GitHub was asked last, the newest version, the one that was told |

## How it works

**When it asks.** The engine looks 5 minutes after its start and then every hour. A look reads the settings and the
time of the last request, and nothing else. A request goes out only when all of these hold:

- the last one is a day old or older, or lies in the future;
- `version_check` is on;
- the set-up is finished (`setup_done`);
- `version-check.json` could be written with the new time.

A program with the version 0.0.0, which is every build that is not a release, does not look at all.

**What it asks.** `GET https://api.github.com/repos/krcm0209/lazymkv/releases/latest`, with the program's name and
version as in every request. No redirect is followed. GitHub leaves out drafts and pre-releases. Of the answer only
`tag_name` is read, which has to be three numbers, with or without a `v` before them.

**What it tells.** A version that is newer than the program's own, and newer than the last one that was told, is one
message, `new_version`, with the number in the field `version`:

> lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. Nothing is installed by
> itself.

The webhooks that are on get it at once. While the desktop app is connected, every client gets it as a `notice`, as
with other messages. Otherwise it is kept for the app until its `hello`, and a newer one takes its place. The
`overview` and the `snapshot` hold the number as `new_version` for as long as it is newer, or `null`. `lazymkvctl
status` prints it with the rest.

**An own version with an ending,** such as `0.1.0-rc.1`, counts as older than `0.1.0`.

**When something is wrong**

| What | What happens |
|---|---|
| No answer, or one without a version | `GitHub gave no version number: <reason>` in `engine.log`; the next try is a day later |
| `version-check.json` can't be written before the request | `version-check.json could not be written, so GitHub is not asked: <reason>`; the next try is a day later |
| It can't be written after the answer | `version-check.json could not be written: <reason>`; the message goes out |
| It does not read at the start | `version-check.json is dropped, so GitHub is asked anew: <reason>` |
| The notice is switched off while the answer is on its way | the answer is dropped |
| The engine stops while the answer is on its way | the answer is lost; the next request is a day after that one |

## Rulings

VN-R1 to VN-R16 stand in the plan. None of them was changed. These were made while it was built. **The owner has not
ruled on them yet.**

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| VN-E1 | The look does not ask by itself whether `settings.json` reads (VN-R6). One that does not read gives the settings a program starts with, in which the set-up is not finished, so nothing is asked. A test holds that. | A change that lets such a file count as a finished set-up would ask GitHub although the user had switched it off. The test would fail. |
| VN-E2 | A message that is kept for the app is still given to it when the user has switched the notice off in between. The webhooks have had it by then. | One message that is no longer wanted. |

## What is not known

These can't be checked before there is a release.

- GitHub's real answer to a release of lazymkv. On 2026-12-29 the address answers 404, since there is none. The
  connection is made by the same code that asks TMDb.
- That an installed `0.1.0-rc.1` hears of `0.1.0`. This is part of the release's own test (design, 9.3).

## What others take

| Who | What it takes from here |
|---|---|
| Pull request 4, the set-up commands | `version-check.json` belongs on the list of what the engine writes. The backup does not take it (VN-R15) |
| The desktop app | `new_version` of the `overview` for the line in Help, the setting `version_check` for the switch, and the fixed address `https://github.com/krcm0209/lazymkv/releases/latest` for the link, never one from an answer (IC-21). Its `match` over the events needs an arm for `new_version`, and each `Overview` that it builds needs the field |
| The first release | It has to be published as a full one. Nobody hears of a pre-release or a draft |
