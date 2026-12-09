# Phase 3, pull request 6: whole-disc copy

These are the notes of pull request 6 of phase 3, branch `phase-3-whole-disc-copy`. It was cut at `d8385a2` (main
`d627a87` and the plan). The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"), part 10,
and the plan is `docs/superpowers/plans/2026-12-08-phase-3-pr6-whole-disc-copy.md` ("the plan"). These notes are
written for the owner and for whoever builds copy mode. "Ruling" below means a decision with its reason and its cost
if it is wrong. The plan's own rulings are named T36-R1 to T36-R29, and the rulings made while the work ran are named
T36-E1 and up.

The owner approved the plan on 2026-12-08 with the recommended answer to each of its two questions: the trial's two
UHDs are two discs captured before, and a DVD is in the trial.

So far only the trial has run. Nothing of copy mode is built.

## The trial

The design asks for a trial on real discs before any copy-mode code (part 10, Z19). It ran on 2026-12-08 on the
owner's mini PC, with MakeMKV v2.0.0 (Windows, 64 bit) and the drive listed as "BD-RE PIONEER BD-RW BDR-XS07U",
firmware 1.01. Staging is a folder on a network share. The two UHDs are named here `copy-trial-a` and
`copy-trial-b`. Their recordings are kept in the private evidence repository, not here.

### The verdict

**The trial did not pass.** On both UHDs the whole-disc copy worked, and on both MakeMKV crashed while it scanned
the copy. By the plan's ruling T36-R1 this is the case "both scans fail", which is the design's own rule: the
result goes to the owner before anything else is built. No title could be extracted from a copy, so the trial's
second question (does a title extracted from a copy equal a rip) is not answered.

### The copy (facts F1, F2, F7)

The command is `backup --decrypt disc:0 <staging folder>`, with `-r --messages=-stdout --progress=-same --debug
--cache=1024`.

| Fact | Disc A (`copy-trial-a`) | Disc B (`copy-trial-b`) |
|---|---|---|
| The disc's own scan | exit 0, 36.4 s, 13 titles | exit 0, 116.5 s, 24 titles |
| Files on the disc | 802 | 855 |
| The copy's exit code | 0 | 0 |
| `MSG:5070` | once, as the last message but one | once, as the last message but one |
| `MSG:5069`, `5079`, `2003`, `2019` | none | none |
| Messages in order | 1005, 1004, 1011, 5072, 5085, 5070, 5081 | 1005, 1004, 5075, 1011, 5072, 5085, 5070, 5081 |
| Lines printed | 127,309 | 137,368 |
| Time | 5,271 s (88 minutes) | 5,046 s (84 minutes) |
| Size | 90,986,657,083 bytes in 943 files | 87,287,559,842 bytes in 894 files |
| Speed | 16.5 MB/s | 16.5 MB/s |
| Longest time between two lines | 8.1 s | 8.3 s |
| Longest time with progress not moving | 8.1 s | 9.1 s |
| Longest time with the total alone not moving | 34.0 s, at the start | 30.2 s, at the start |
| Top level of the copy | `BDMV`, `CERTIFICATE`, `MAKEMKV` | `BDMV`, `CERTIFICATE`, `MAKEMKV` |
| `BDMV/STREAM` files with the disc's size | 140 of 140 | 36 of 36 |
| Files of the disc with another size in the copy | none | none |
| Files of the disc not in the copy | the 22 under `AACS` | the 22 under `AACS`, and 2 under `BDMV/JAR` |
| Files only in the copy | 163 under `MAKEMKV` | 63 under `MAKEMKV` |

What this says for the build:

- **F1.** A copy that worked ends with exit 0 and `MSG:5070`, followed by `MSG:5081`. `MSG:5075` is MakeMKV's
  notice of a newer version; it can come in any run.
- **F2.** Progress lines come all through a copy. The longest silence was 8.3 s and the longest time without
  movement 9.1 s, far below `stall_timeout_s` (300). The watchdogs of a rip fit a copy as they are.
- **F7.** The copy holds every stream file at the disc's size. The path to play (T36-R19) can be built from the
  disc's own file listing. The two files of disc B that are not in the copy are listed by the disc with one and the
  same size of about 1 GB each. The trial did not read them.

### The scan of the copy (fact F3)

The command is `info file:<the copy>`, with the flags of the disc's own scan (`-r --messages=-stdout
--progress=-same --debug --minlength=120 --cache=1024 --profile=<all tracks>`).

| | Disc A | Disc B |
|---|---|---|
| Exit code | -1073741819 (0xC0000005) | -1073741819 (0xC0000005) |
| Time until the crash | 28.7 s | 47.7 s |
| Lines printed | 421 | 379 |
| `MSG:5011`, `TCOUNT` | neither | neither |
| Messages before the crash | 1005, 1004, 5075, 3006, 3344 | 1005, 1004, 5075, 3006, 3344, then 3025 nine times |
| Last stage named | "Processing titles" (3103) | "Processing titles" (3103) |
| Last lines | progress lines only | progress lines only |

Both scans pass "Processing AV clips", "Processing movie playlists", "Decrypting" and "Processing BD+ code", name the
Java runtime (3344), start "Processing titles" and crash there. This is the code and the stage of phase 0's crash on
a third UHD (EXP-03). So MakeMKV 2.0.0 has crashed on every copy of a UHD it was given here: three of three.

**The scan was run again** on the kept copies, with no disc needed, to tell what the crash depends on (ruling
T36-E4). A new script does it, `scripts/phase0/rescan-copy.ps1`.

| Variant | What differs | Disc A | Disc B |
|---|---|---|---|
| `same` | nothing | crash, 29.0 s; again after a restart of the mini PC: crash, 33.6 s | crash, 54.9 s |
| `bare` | no `--debug`, `--minlength`, `--cache`, `--profile` | crash, 21.1 s | crash, 55.1 s |
| `long` | `--minlength=3600` | crash, 21.2 s | crash, 51.6 s |
| `plain` | no flag at all, output for people | crash, 21.8 s | not run |
| `mapped` | the copy named through a drive letter, not `\\server\share` | not run | crash, 53.3 s |
| `robot` | `-r` only | exit -2 after 6.9 s, two lines, no scan | not run |

Every run that scanned crashed with the same code in the same stage. The crash does not depend on chance, on a
flag, on robot mode or on how the path is written. `robot` says nothing about the crash: MakeMKV ended before it
opened the copy.

Not tried: a copy on a local disk (the mini PC's disk is smaller than a UHD), a copy made without `--decrypt`, and
another version of MakeMKV.

**A possible cause.** MakeMKV's own list of changes for version 2.1.0, which is dated the day of this trial, names
among its fixes "Version 2.0.0 could crash reading unprotected discs". A decrypted copy has no `AACS` folder, so
MakeMKV may read it as an unprotected disc. Whether that entry is this crash is not known. Version 2.1.0 was not
installed and not tried: installing it is the owner's decision, and every earlier phase was checked on 2.0.0.

### What was not run

- **The comparison of the two scans (F5)**, **the extraction (F4, F8)** and **its check against the disc's scan
  (F6)**: there is no scan of a copy to take a title from. T36-R12 and T36-R17 keep the forms the plan gives them
  for "the trial does not say".
- **The DVD (F9).** It does not change the verdict, so the owner was not asked for a third disc before the result.
  It can still be run.

### What happened besides

- Windows Update restarted the mini PC between the two discs, 28 minutes after disc A's copy had ended and 24
  minutes after its last run. No run was cut. The mini PC was unreachable for two hours, until the owner logged on.
  One scan of disc A's copy was run again after the restart, with the same crash.
- The engine's scheduled task was found not running before the trial and was left so (ruling T36-E1).

### The trial's rulings

- **T36-E1.** The plan says to stop the engine's task before the trial and to start it after. It was found not
  running. It is left as found. If wrong: the owner starts it with one command.
- **T36-E4.** The crashed scan was run again under other flags, with a new script, before the next disc. Why: the
  design's question is whether MakeMKV scans a copy at all, and one run does not say whether a flag or chance is
  the cause. The copies were there and no disc was needed. T36-R2 allows a changed script in the trial's commit.
  If wrong: ten minutes.
- **T36-E5.** Neither copy was deleted (T36-R4 says to delete disc A's copy before disc B's is made). Why: a
  crashed scan can be tried again on a kept copy without its disc, for example with another version of MakeMKV, and
  a new copy costs 85 minutes with the disc in. Staging had room for both many times over. If wrong: 178 GB stay in
  use until the owner says to delete them.

### What is on staging now

The two copies, 91 GB and 87 GB, each in its own trial folder. They are deleted when the owner says so.

### The choices this leaves

The design names the case: "ripping the most likely candidates directly would then be all that copy mode can do."
The owner decides between:

1. **Try MakeMKV 2.1.0 on the two kept copies.** Each scan takes a minute and needs no disc. If the scans work,
   the trial goes on with the extraction, and the gate is applied again. It needs the owner's yes to a download and
   an install on the mini PC. Whether 2.1.0 can stand beside 2.0.0 is not checked; if it replaces it, the engine
   runs on a version no earlier phase was checked on.
2. **Build copy mode without the copy.** A plan in copy mode rips its `direct_candidates_max` most likely
   candidates directly, with the note `direct_mode_fallback` (Z20's fallback as the only path). A plan with no
   candidate fails as it does now, with the disc left in.
3. **Leave copy mode unbuilt for now.** A plan in copy mode keeps failing with the disc left in, as in phase 2,
   until a MakeMKV that scans a copy is in use.
