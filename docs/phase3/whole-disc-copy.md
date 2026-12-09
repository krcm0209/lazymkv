# Phase 3, pull request 6: whole-disc copy

These are the notes of pull request 6 of phase 3, branch `phase-3-whole-disc-copy`. It was cut at `d8385a2` (main
`d627a87` and the plan). The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"), part 10,
and the plan is `docs/superpowers/plans/2026-12-08-phase-3-pr6-whole-disc-copy.md` ("the plan"). These notes are
written for the owner and for whoever builds copy mode. "Ruling" below means a decision with its reason and its cost
if it is wrong. The plan's own rulings are named T36-R1 to T36-R29, and the rulings made while the work ran are named
T36-E1 and up.

The owner approved the plan on 2026-12-08 with the recommended answer to each of its two questions: the trial's two
UHDs are two discs captured before, and a DVD is in the trial.

This note holds the trial. The build's part is added when the build ends.

## The trial

The design asks for a trial on real discs before any copy-mode code (part 10, Z19). It ran on the owner's mini PC,
with the drive listed as "BD-RE PIONEER BD-RW BDR-XS07U", firmware 1.01. Staging is a folder on a network share. The
two UHDs are named here `copy-trial-a` and `copy-trial-b`. Their recordings are kept in the private evidence
repository, not here.

The trial ran on two days and under two versions of MakeMKV (Windows, 64 bit):

- **2026-12-08, MakeMKV v2.0.0.** Both discs were scanned and copied. MakeMKV crashed scanning both copies.
- **2026-12-09, MakeMKV v2.1.0.** The owner said yes to the update. The two kept copies were scanned again, disc B
  was scanned again, and the film was extracted from each copy.

### The verdict

**Under MakeMKV 2.0.0 the trial did not pass.** On both UHDs the whole-disc copy worked, and on both MakeMKV crashed
while it scanned the copy. By the plan's ruling T36-R1 this is the case "both scans fail", and the result went to
the owner, who chose to try MakeMKV 2.1.0.

**Under MakeMKV 2.1.0 both copies scan, and the film extracted from each copy agrees with its disc's scan.** Point
by point, by T36-R1:

| T36-R1's point | Disc A | Disc B |
|---|---|---|
| The copy ended with `MSG:5070` and no `MSG:5069` | yes | yes |
| The copy's scan ended with `MSG:5011` and a `TCOUNT` line | yes | yes |
| Every title of the disc's scan is matched by one title of the copy's scan | 12 of 13 | 24 of 24 |
| The extracted title reconciles with every verdict yes | yes | yes |
| The disc passes | not by the rule as written | yes |

Disc B passes. Disc A meets every point but one. Its thirteenth title, the film, has another source file name in
the copy's scan than in the disc's scan. Each scan says, in its own `MSG:3309` line, that the other name is an equal
title which it skipped. The two have the same segment map, the same duration and the same 51 streams, and the film
extracted from the copy reconciles against the disc's title.

T36-R1 sends "a scan that lists titles which do not match" to the owner. So the result went to the owner once more,
with one proposal (T36-E9 below): count two titles as matched when MakeMKV itself calls their source files equal.
With that rule disc A passes too. **The owner answered "Yes, build it" on 2026-12-09**, so the build goes on with
that rule.

### The copy (facts F1, F2, F7), made by MakeMKV 2.0.0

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

Both copies were made by 2.0.0. Disc B was then copied once more by 2.1.0 (T36-E8): see "Disc B once more, every
step under MakeMKV 2.1.0".

### The scan of the copy under MakeMKV 2.0.0 (fact F3)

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

Every run that scanned crashed with the same code in the same stage. Under 2.0.0 the crash does not depend on
chance, on a flag, on robot mode or on how the path is written. `robot` says nothing about the crash: MakeMKV ended
before it opened the copy.

**The cause.** MakeMKV's own list of changes for version 2.1.0, dated the first day of this trial, names among its
fixes "Version 2.0.0 could crash reading unprotected discs". A decrypted copy has no `AACS` folder. Version 2.1.0
scans both copies (below), so this entry fits the crash.

### The update to MakeMKV 2.1.0

- The installer is `Setup_MakeMKV_v2.1.0.exe`, 15,161,167 bytes, from the link on MakeMKV's own download page. Its
  SHA-256 equals the one in MakeMKV's signed list for 2.1.0. The file carries no Windows signature; 2.0.0's
  programs carry none either.
- Before the install, 2.0.0's program folder was copied whole to `C:\lazymkv\makemkv-2.0.0` (28 files, every hash
  equal). 2.1.0 replaced 2.0.0 in its folder. Going back to 2.0.0 was not tried.
- The engine's setting `makemkv_min_version` is "2.0.0", a floor. Nothing in the code names 2.0.0 as the only
  version.
- **Disc B's own scan under 2.1.0** (113.1 s, 24 titles) equals its scan under 2.0.0 line for line, progress lines
  apart. Only the banner differs, and 2.0.0's notice of a newer version is gone. This is the one check made of
  2.1.0 against what the earlier phases read. No rip of a disc was made under 2.1.0.

### The scan of the copy under MakeMKV 2.1.0 (fact F3)

Same command, same flags, on the copies that 2.0.0 made.

| | Disc A | Disc B |
|---|---|---|
| Exit code | 0 | 0 |
| Time | 35.5 s | 63.8 s |
| Lines printed | 4,634 | 4,225 |
| `MSG:5011` | yes | yes |
| `TCOUNT` | 13, as the disc's scan | 24, as the disc's scan |

On disc B the copy's scan was compared with the disc's scan line by line, both under 2.1.0, progress lines apart.
The copy's scan lacks four lines and adds one, and every other line is the same:

- It lacks `MSG:1011` (LibreDrive), `MSG:3007` (direct disc access) and `MSG:5085` (the content hash table).
- It lacks `CINFO:32`, the disc's volume name. Disc A's copy lacks it too.
- It adds `MSG:3006`, "Opening files on harddrive".

### The two scans compared (fact F5)

| | Disc A | Disc B |
|---|---|---|
| The disc's scan made by | 2.0.0 | 2.1.0 (and 2.0.0, which gives the same) |
| The copy's scan made by | 2.1.0 | 2.1.0 |
| Titles in each scan | 13 and 13 | 24 and 24 |
| Matched by source file, segment map and duration | 12 | 24 |
| Matched only through MakeMKV's "equal title" line | 1, the film | 0 |
| Matched pairs with the same number in both scans | 11 of 13 | 24 of 24 |
| Matched pairs with the same stream list, every attribute | 13 of 13 | 24 of 24 |

Disc A in detail:

- The disc holds two playlists that play the same single stream file in full. MakeMKV keeps one of two equal titles
  and skips the other with `MSG:3309`, "Title X is equal to title Y and was skipped".
- The disc's scan keeps the higher-numbered playlist as title 0 and skips the lower one. The copy's scan keeps the
  lower one as title 0 and skips the higher one. Each scan's `MSG:3309` line names both.
- The disc's scan does not add its playlists in the order of their names. The copy's scan does. So two more titles
  have the numbers 1 and 2 on the disc and 2 and 1 in the copy.
- All else agrees: segment maps, durations, sizes and every stream attribute of all 13 pairs. Between the two
  scans the source file name differs on that one title and the output file name on these three, and nothing else.

**What causes this is not known.** Disc A's scan was made by 2.0.0 and its copy's scan by 2.1.0, so the version or
the copy may be the cause. On disc B neither changed anything. Disc A was not in the drive on the second day. A
scan of disc A under 2.1.0, which takes a minute, would tell.

What this says for the build:

- **A title's number in the copy's scan can differ from its number in the disc's scan.** The record's
  `copy_index` (T36-R11) is needed, as planned.
- **A title's source file name can differ too**, when the disc holds equal playlists. T36-R12 as written leaves
  such a title unmatched, and an unmatched title cannot be extracted. On disc A that title is the film. Ruling
  T36-E9 proposes the change.
- **The copy's scan has no volume name.** Nothing may read `CINFO:32` from a copy's scan.

### The extraction (facts F4, F8)

The command is `mkv file:<the copy> <title number in the copy's scan> <staging folder>`, with the scan's flags,
under 2.1.0. The film was taken from each copy: title 0 of disc A's copy, title 17 of disc B's.

| Fact | Disc A | Disc B |
|---|---|---|
| Exit code | 0 | 0 |
| Time | 1,573 s (26 minutes) | 1,313 s (22 minutes) |
| The file | 68,149,091,398 bytes, 30 tracks | 64,653,298,863 bytes, 14 tracks |
| Speed | 41.3 MB/s | 47 MB/s |
| `MSG:5011` (the run's own scan of the copy is done) | after 29.3 s | after 62.3 s |
| Longest time between two lines | 10.6 s, at the start | 30.9 s, in the run's own scan |
| Longest time between two lines after `MSG:5011` | 8.6 s | 3.5 s |
| `MSG:3307` | once for each title kept, 13 | once for each title added, 26 |
| `MSG:5015`, `5005`, `5036` | each once, in this order | each once, in this order |
| `MSG:3308`, `3028`, `5014`, `5003`, `5004`, `5037` | none | none |
| `MSG:4047` (an empty forced subtitle track left out) | 21 | 2 |
| `MSG:2008` (reads faster than it can write) | 10 | 1 |
| Read errors, write errors | 0, 0 | 0, 0 |
| The source file `MSG:3307` names for the title | the one the copy's scan names | the one the copy's scan names |

What this says for the build:

- **F4.** An extraction first scans the copy itself, and prints the title lines of a scan: `MSG:3307` for each
  title it adds, `MSG:3309` and `MSG:3025` for those it skips, then `MSG:5011`. Then come `MSG:5015`, the saving,
  `MSG:5005` and `MSG:5036`. So the lines the index guard reads are there (T36-R17: the guard stays).
- The run's own scan takes as long as the scan of the copy, half a minute to a minute, before any byte is saved.
  Its longest silence was 30.9 s. The rip's watchdogs fit.
- **F8.** An extraction from the share to the share ran at 41 to 47 MB/s, two and a half to three times the speed
  of the copy from the disc.

### The extracted film against the disc's scan (fact F6)

`lazymkv-dev reconcile` of the extracted file against the title of the disc's own scan, with the extraction's log.

| | Disc A | Disc B |
|---|---|---|
| The disc's title | title 0, by its other playlist name | title 17 |
| Streams the scan lists, streams MakeMKV left out | 51, 21 | 16, 2 |
| Track count | yes, 30 and 30 | yes, 14 and 14 |
| Order | yes | yes |
| Video | yes | yes |
| Chapters | yes, 20 and 20 | yes, 16 and 16 |
| Duration | yes, 6001 s and 6002.0 s | yes, 7812 s and 7813.0 s |
| Exit code | 0 | 0 |

Disc B's file reconciles the same against the disc's scan of either version. Disc A's file comes from the playlist
the copy's scan kept, and it reconciles against the equal playlist the disc's scan kept.

No direct rip of the same title was made, so the trial compares an extracted film with the scan, not with a rip.

### Disc B once more, every step under MakeMKV 2.1.0

Ruling T36-E8, slug `copy-trial-b2`. The scripts ran with their defaults: the disc's scan, the copy, the copy's scan,
the extraction of title 17.

| Step | Exit code | Time | Lines printed | Result |
|---|---|---|---|---|
| The disc's scan | 0 | 115.8 s | 3,918 | 24 titles |
| The copy | 0 | 5,030 s | 138,957 | 894 files, 87,287,559,842 bytes, 16.5 MB/s |
| The copy's scan | 0 | 56.4 s | 4,207 | `MSG:5011`, 24 titles |
| The extraction of title 17 | 0 | 1,312 s | 29,405 | 64,653,298,863 bytes, 14 tracks, 47 MB/s |

- **F1 under 2.1.0.** The copy's messages, in order: 1005, 1004, 1011, 5072, 5085, 5070, 5081. It ends with
  `MSG:5070`, then `MSG:5081`, and exit 0, as under 2.0.0. The longest silence was 9.1 s.
- **F2 and F7 under 2.1.0.** The copy's file list, with every size, equals the list of the copy that 2.0.0 made of
  the same disc: 894 files, the same bytes. 2.0.0 took 5,046 s.
- **F3 and F5.** The copy's scan equals the 2.1.0 scan of the copy that 2.0.0 made. The disc's scan equals the
  earlier 2.1.0 scan of the disc. Both were compared line by line, without the progress lines and the lines that
  name a path, a version or the drive. Against the disc's scan the copy's scan pairs 24 of 24 titles by source file,
  with the same numbers and the same stream lists.
- **F4.** The extraction scanned the copy first: `MSG:5011` came after 58.1 s. Its messages have the order the first
  extractions had. The longest silence was 26.1 s.
- **F6.** The extracted file was reconciled against the disc's title 17: every verdict is yes, and the output equals
  the first extraction's. The file has the size of the film extracted from the copy that 2.0.0 made.

So what the copies made by 2.0.0 showed holds for a copy made by 2.1.0, on this one disc.

### What was not run

- **The DVD (F9).** It needs a third disc from the owner. T36-R25 keeps the form the plan gives it for "no DVD's
  copy was seen to scan": copy mode makes no copy of a DVD.
- **A scan of disc A under 2.1.0.** See "The two scans compared".
- **A rip of a disc under 2.1.0.** The first job of the engine under 2.1.0 will be one.

### What happened besides

- Windows Update restarted the mini PC between the two discs on the first day, 28 minutes after disc A's copy had
  ended and 24 minutes after its last run. No run was cut. The mini PC was unreachable for two hours, until the
  owner logged on. One scan of disc A's copy was run again after the restart, with the same crash.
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
  a new copy costs 85 minutes with the disc in. Staging had room for both many times over. This is what made the
  second day's runs possible without a disc. If wrong: the copies stay in use until the owner says to delete them.
- **T36-E6.** `rescan-copy.ps1` gained `-Tag`. With it a recording is named `rescan-<variant>-<tag>.txt`, so
  2.1.0's scans stand beside 2.0.0's. Why: both are evidence. If wrong: nothing.
- **T36-E7.** `extract-from-copy.ps1` gained `-CopyScan`, the name of a later scan of the copy. Without it the
  script refuses a copy whose summary does not say ok, and both summaries say so because 2.0.0's scan crashed. With
  it the copy is used when its own part is good (`MSG:5070`, no failure code) and the scan named is a finished one.
  Why: a new copy of each disc would cost three hours and say nothing more about the extraction. If wrong: nothing;
  the script's default is as before.
- **T36-E8.** Disc B is copied a second time, under a new slug, with every step under 2.1.0 and the scripts'
  defaults: record, copy, the copy's scan, extraction. Why: both first copies were made by 2.0.0, and the engine
  will copy with 2.1.0, so F1, F2 and F7 should be seen under 2.1.0 once. The disc was in the drive and the owner
  need do nothing. If wrong: two hours of the mini PC and 152 GB on staging until they are deleted.
- **T36-E9, with the owner's yes of 2026-12-09.** T36-R12 gains one case. When no title of the copy's scan has
  the same source file, a title of the disc's scan is also matched by a title of the copy's scan when their segment
  maps agree, their durations are within 2 s, and one scan's `MSG:3309` line says that the one source file is equal
  to the other and was skipped. Still exactly one title of the copy's scan must fit. Why: MakeMKV itself calls the
  two titles equal, the trial found every stream of the pair the same, and without the rule the film of disc A
  cannot be extracted from its copy. If wrong: the rule is one function, and such a title stays unmatched.
- **T36-E10.** The index guard of an extraction expects, under the title's number in the copy's scan, the source
  file the copy's scan lists there, not the one the disc's scan lists. Why: an extraction prints the copy's scan's
  names (F4), and for a title matched through T36-E9 the two names differ, so the plan's wording would have
  failed every such extraction as a mismatch. If wrong: one argument.

- **T36-E11.** In the private evidence clone the trial's extraction evidence is kept one folder down, in
  `<slug>/backup/extract/`, with a note in each slug. Why: at `<slug>/extract/` the tuning report counted each
  extracted film as a rip missing from the tuning dataset, and one golden of the clone failed. The films are not
  tuning evidence. If wrong: one move back and a golden recorded again.

### What is on staging now

In the trial's folders: the two copies (91 GB and 87 GB), the two extracted films (68 GB and 65 GB), and the second
copy of disc B with its extracted film (87 GB and 65 GB). That is about 463 GB. All of it is deleted when the owner
says so, after the folders are listed.

### What the build takes from the trial

The plan carries these under "What the trial gave": T36-R6 as written; T36-R12 widened by T36-E9; the index guard
kept (T36-R17) with the copy's scan's file (T36-E10); no copy of a DVD (T36-R25); and no `CINFO:32` in a copy's
scan.
