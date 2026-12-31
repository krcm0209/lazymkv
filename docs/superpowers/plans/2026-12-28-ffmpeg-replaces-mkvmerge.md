# FFmpeg in mkvmerge's place: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** written on 2026-12-28 on the owner's "Yes, plan it"; approved the same day ("Approve, subagents"): questions 2 to 5 as recommended, a fresh subagent for each task and a review after each. On 2026-12-29 the owner chose the quick check ("Quick check") in place of the full comparison of question 1; the plan was changed to that before Task 4 began. Pull request 1 was merged on 2026-12-30 (krcm0209/lazymkv#130). The same day Tasks 8 to 16 were read against main e29f7cb9 and changed where main had moved on, above all for the extras of krcm0209/lazymkv#151; rulings FM-R25 to FM-R31 come from that.

**Goal:** lazymkv makes, reads and checks its `.mkv` files with the FFmpeg it ships, checks every finished file against the rip before it is filed, and no longer ships or needs MKVToolNix.

**Architecture:** `core` turns `ffprobe`'s JSON into the header shape it already reads from `mkvmerge -J`, so the rules for tracks, names and marks stay as they are. `tools` gets three drivers: the header read, the copy (for the final file and for the subtitle file), and a quick check of the finished file: FFmpeg's own count of what it copied, and short pieces of both files. The engine changes over step by step while `mkvmerge` is still there; the last pull request takes it out of the release.

**Tech Stack:** Rust 1.100.1 and the crates of today's `Cargo.lock`; FFmpeg 9.0.2 as `packaging/ffmpeg/build.sh` builds it, with two parts more. No new crate, no new program.

**Spec:** `docs/phase2/avoiding-the-library-sources.md` ("the report"), option A: its command, its trial and its five conditions. With it `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md` ("the design"), parts 5.7, 5.11 and 11.1 to 11.5, which Task 18 amends.

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 5. The mini PC, the look at the finished files and each merge are asked again by name when it is time.

1. **The check before filing.** The owner's answer (2026-12-29): the quick check. Making and checking the final file of the trial's 29 GiB film takes about 23 minutes in place of 18; most of the difference is FFmpeg's copy.
   - It compares, for each track, what MakeMKV says it wrote with what FFmpeg says it copied; it takes any word of FFmpeg's about a read that stopped or a time that was changed as a failure; and it compares three pieces of a minute each, packet by packet.
   - It does not see damage in the middle of a film that leaves every count, size and message as it should be. Nothing sees that today either.
   - *Not taken:* the full comparison of both files, about 46 minutes. It is still used once, in Task 7's proof.
2. **Three pull requests.** First FFmpeg learns the work beside `mkvmerge` and is proved on the mini PC. Then the engine changes over. Then `mkvmerge` leaves the release. **Recommended: yes.** Until the second is merged, krcm0209/lazymkv#116 stays a draft as the way back.
3. **Rust builds on this Mac:** only the crates a task changes, never the whole workspace, as in the desktop app's plan. **Recommended: yes.** *The other answer:* none at all; then every test waits for a CI run, and the work takes far longer.
4. **GitHub:** a draft pull request for each part, and pushes to its branch as the tasks need CI.
5. **One disc with VC-1 pictures.** Some Blu-rays, mostly from 2006 to 2010, hold their pictures as VC-1. FFmpeg can copy them only if MakeMKV stores their times in decoding order, and nobody here knows whether it does: none of the 108 recorded scans is of such a disc. The plan is safe either way: if not, the copy stops at once and nothing wrong is filed (FM-R12). But then such films could not be filed at all until FFmpeg gets a small patch.
   - **Recommended: Task 7 rips one such disc of yours before the engine changes over.** If you have none, the second pull request goes ahead, and the notes and the release's text say that VC-1 is untried.

Later, by name: the build's proof on the mini PC and three finished files for your players (Task 7), installing the result there (Task 19).

## Global Constraints

- Nothing about which tracks are kept, their order, names, languages or marks changes. The only new outcome for a user is a file that is *not* filed because it differs from the rip.
- The core of the copy's arguments is the report's, letter for letter: `-fflags +noparse` before `-i`; `-copyts -avoid_negative_ts disabled -default_mode passthrough`; `-bsf:v setts=pts=PTS:dts=if(isnan(PREV_OUTDTS)\,PTS-500\,max(PREV_OUTDTS+1\,PTS-500))`, but for VC-1 (FM-R12); from Task 12b on the filter is given to each picture track by itself (FM-R26). Three are new since the trial, `-xerror`, `-copyinkf` and `-fflags -autobsf` for the output (FM-R9, FM-R10); Task 7 tries them on real rips.
- FFmpeg and ffprobe must end with exit code 0, and that alone proves nothing (FM-R9). `mkvmerge`'s "1 is a warning" goes with it.
- A job begun by an older engine goes on: its `mkvmerge.json`, its settings file and its journal still read.
- Nothing private in the repository: no disc titles, job IDs, hosts, paths or user names; made-up names only. Test files are made during the test.
- No code is written from MKVToolNix's source (GPL). Its command line and its output may be compared with.
- The crates are `lazymkv-core`, `lazymkv-tools`, `lazymkv-engine`, `lazymkv-dev` and, without the prefix, `fake-tools`.
- Tests first: each is seen to fail for the stated cause before the code is written. On the Mac `CARGO` below is typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk; of `fake-tools` only the test files a task names. The whole suite runs in CI. A reviewer builds nothing.
- A push cancels the CI run before it. `ci.yml` finishes on Windows before the next push. A macOS job that GitHub cancels for lack of a runner is no failure and is not run again.
- Lines at most 120 columns; doc comments as each crate has them (`Def:`, `Use:`).
- Commits: signed, the owner's identity, no agent lines, none in the pull requests' texts. No push, pull request, merge or work on the mini PC without the owner's word for it.
- Subagents get a model by name: Sonnet for Tasks 1, 8, 9, 10a, 10b, 14, 15, 17 and 18, Opus for the others and for every review.
- No commit between Task 11 and Task 13b is installed anywhere: the rip's chapters are then counted by `ffprobe` and the finished file's by `mkvmerge`, so a film with a repeated chapter mark would fail.
- krcm0209/lazymkv#127 (`job.rs`, message texts) and krcm0209/lazymkv#128 (`selftest.rs`, `steps.rs`, `check_text.rs`) change the same files. The second pull request starts from a main that has both, or is rebased onto it. Names, not line numbers, are given below; they were read at main ad6e9682 and checked against 583b2c8a.

## Review Focus

1. FFmpeg ends with success and the file is wrong: times moved, packets missing, a listing that came back empty, a report of FFmpeg's that is not there. Nothing is filed, the message names the track and what differs, and the rip stays. (Tasks 5, 13)
2. The share fails in the middle of a read. FFmpeg and ffprobe then stop early and still end with 0. Half a subtitle file is never used to decide, and half a piece is never compared. (Tasks 3, 12, 13)
3. The update meets jobs in work and jobs held for review that hold only `mkvmerge.json`. They finish without a second rip. (Tasks 9, 12)
4. An old `settings.json` with `"mkvmerge": null` or a path, and journal lines that name `mkvmerge`. The engine starts and reads them all. (Task 14)
5. A good film with something rare in it: two chapter marks at one time, one short forced subtitle track in a very large film, subtitles in unusual blocks, an empty subtitle track. It is filed. (Tasks 4, 5, 8, 12)

## This plan's rulings (FM-R1 to FM-R31)

Rulings made while building are FM-E1 onwards, in the notes (`docs/phase2/ffmpeg-replaces-mkvmerge.md`).

**Reading a file's header**

- **FM-R1. The header keeps its shape.** `recording::header::file_header` turns `ffprobe`'s answer into today's `MkvmergeIdent`: track number, kind, codec name, language, name, six marks, channels, tags, chapter count, length. So `verify`, `reconcile`, the subtitle index and `lazymkv-dev` stay as they are. Tried on 2026-12-28 against 53 recorded rips that hold both programs' answers, 649 tracks: equal but for FM-R2 and FM-R3. Those rips hold no VC-1, FLAC, PCM, E-AC-3, DTS-HD High Resolution, AAC or MP2, and of the marks only "default" is ever set; for these the made-up tests speak alone. *Cost if wrong:* a rip that passed would be ripped again.
- **FM-R2. Languages are written and read in the form `mkvmerge` uses** (`fre`, `ger`, `chi`), as the Matroska format asks. `ffprobe` gives `fra` for the same track, and FFmpeg writes whatever it is told. `mkvmerge` adds a second, newer language field (`fr`); FFmpeg does not. *Cost if wrong:* a player that shows a code in place of a name; Task 7's look would show it.
- **FM-R3. Two names are lost, both harmless:** "AC-3 Dolby Surround EX" reads as "AC-3", and one "DTS-ES" as "DTS" (5 of 649 tracks). `mkvmerge_names` already accepts either.
- **FM-R4. The header has a file of its own:** `<key>/header.json` for the rip, `<key>/partial-header.json` for the finished file. Every reader takes `header.json` when it is there, else `mkvmerge.json`. Probe and its `ffprobe-streams.json` stay as they are. The header is asked for with `-show_entries`, which gives the same answer as Probe's `-show_streams` under other arguments, so tests and stand-ins can tell the two runs apart. *Cost:* one more short read for each title.
- **FM-R5. Fewer chapters than the scan is a note, no failure,** as long as the file has at least one. FFmpeg leaves out a mark that does not lie after the ones before it. No chapter at all, where the scan has two or more, and more than the scan stay failures. *Cost if wrong:* a rip that lost some chapter marks is filed with a note in the job's log; before, it was ripped again.

**Copying**

- **FM-R6. One builder's common part for both copies,** the final file and the subtitle file of step 10, since the trial copied subtitles with the same options.
- **FM-R7. `-y` always.** Without it FFmpeg finds the old file, says so and ends with exit code **0**, and the old file would be taken for the new one.
- **FM-R8. Every mark is written for every track,** `0` when it has none, so nothing MakeMKV wrote is left over. Name and language likewise, empty or `und`.
- **FM-R9. The end of a read is proved, not believed.** After a read error in the middle of a file both programs end with 0 (tried with a file whose reading fails half-way). So both copies get `-xerror`, and after every copy and listing the recorded errors are searched for `Read error`, `Error during demuxing` and `File ended prematurely`. One of them makes the run a failed read, and so does a record of errors that cannot be read. Only lines that FFmpeg marks as errors are searched (`[error]`, `[fatal]`, `[panic]`; `ffprobe -v error` marks none, so there every line counts), since at `level+verbose` it also prints the tracks' names. Other error lines are no failure: good files give several. For `ffprobe` this is not enough: it says `Read error` only for one kind of error (EIO), and stops without a word for every other (tried on 2026-12-29); `ffmpeg` names them all. So a listing of `ffprobe`'s also has to be as long as something else says: each subtitle listing holds as many packets as FFmpeg reports it wrote (Task 12), and a piece's packets reach past the part that is compared (Task 5). *Cost if wrong:* a rip that `mkvmerge` would have taken cut short is refused; that is meant.
- **FM-R10. `-copyinkf`, and `-fflags -autobsf` for the output.** Without the first FFmpeg leaves out every packet of a track before the first one marked as a place to start from, and ends as if all were well (tried on made-up films: a picture track that lost 2 seconds, a TrueHD track that lost its first packets). Without the second FFmpeg's writer joins subtitle pictures that are spread over several blocks, and the comparison would refuse a good film each time (seen on a made-up file).
- **FM-R11. Progress is `total_size` over the rip's size,** at most 1. The clock (`out_time`) can run ahead of the copy. It comes on standard output (`-progress pipe:1 -stats_period 2`), which needs `pipe` in the build.
- **FM-R12. VC-1 is copied without `setts`, by the times as stored.** FFmpeg takes the times of such a track for decoding times and has no showing times. Tried on made-up files, with and without a VC-1 decoder: times in decoding order come out exactly; in showing order FFmpeg stops within the first pictures with exit code 234 (that is -22; Windows shows it as -22). So nothing wrong is filed. If Task 7 finds showing order, the way out is a patch of a few lines to our own FFmpeg, which reads and writes such times as showing times; it gets a plan of its own.
- **FM-R13. When the final file's copy stands still:** `total_size` has not grown for `stall_timeout_s`. FFmpeg prints its progress on a timer, so a line alone proves nothing.
- **FM-R14. The subtitle copy has a time limit instead,** the `ceiling` that `step10::extract` already gets. With one short forced track FFmpeg may read tens of GB before it writes a byte, so growth says nothing there.
- **FM-R15. Attachments are not carried over.** MakeMKV writes none; `mkvmerge` would have copied them.

**Checking**

- **FM-R16. Counts, for each kept track.** FFmpeg reports at its end how many packets and bytes it read and wrote. Written must equal read, and both must equal the numbers MakeMKV put into the rip's header (`NUMBER_OF_FRAMES`, `NUMBER_OF_BYTES`, in all 649 recorded tracks). Tried on 2026-12-29: MakeMKV's packets were right on all 32 tracks of the trial's four rips that have a recorded header, and on 45 recorded subtitle tracks; its bytes on 44 of these 45, and too high on the one text track. So MakeMKV's bytes are not compared for text. For pictures and sound its bytes are not proved yet; Task 7 does that, and a kind for which they do not hold is left out as text is. A header without the numbers is no failure: then only read and written are compared, and job.log says so; but then a hole in the rip that FFmpeg passes over would go unseen, so for a track without them the error line `invalid as first byte of an EBML number` is a failed read (Task 13). A missing report of FFmpeg's is a failure. *Cost if wrong:* a good film is not filed, and Retry does not help.
- **FM-R17. FFmpeg's words about times.** `replacing by guess` and `Non-monotonic DTS` say that it changed a time (looked for only in lines marked `[warning]` or higher). For the final file each makes the copy a failure. The fault of the trial gives the first one (tried on a made-up film without `setts`); with `-xerror` the second ends the run with exit code 234 (-22 on Windows). This covers the whole film at no cost. **Its price** (whole-branch review, 2026-12-29): one packet of sound or subtitles whose time lies before the one ahead of it, by 1 ms even, makes the film impossible to copy, and Retry does not help. `-xerror` stays all the same: without it FFmpeg moves the time and says nothing at `level+verbose`. How often it happens is counted in Task 7, with `copy-proof --reads` over the rips on staging. If it happens, the way out to try is `setts` for sound and subtitles too, with `max(PREV_OUTDTS, PTS-500)` and no `+1`, since TrueHD has 1200 packets a second. For the same reason pictures more than 500 ms out of order are refused.
- **FM-R18. Three pieces of 60 seconds,** at the start, in the middle and at the end, read from both files with `ffprobe -read_intervals`. A jump lands a little differently in the two files, so the 10 seconds at each inner edge are not compared. Compared are the packets in their order: size, checksum, mark as a place to start from, time, and for subtitles how long each shows. A film of less than 240 seconds is one piece. Tried on a made-up film of ten minutes: equal for a good copy, different for one whose times were 3 ms off.
- **FM-R19. Times in a piece.** A packet of the rip without a time is not compared by time (about a sixth of the TrueHD packets). A time that is missing only in the finished file is a difference. A picture's time is its showing time, or the stored decoding time when there is none (VC-1); a picture with neither is an error. Sound lengths are left out: the header field that gives them is not written for DTS, E-AC-3, TrueHD and PCM (the report).
- **FM-R20. A difference is `FileVerifyFailed`,** like today's wrong header: nothing is filed, the rip stays, Retry copies again. Before it is called a difference, both shares are asked whether they still answer (`share_or_unknown`). The pieces' listings are not stored, since with several TrueHD tracks they would add tens of MB to a job's folder.

**The rest**

- **FM-R21. `ffprobe` takes `mkvmerge`'s place in the rules for a missing tool:** without it no disc is started. Without `ffmpeg` the disc phase runs on and the file phase waits, as now. An old journal line that names `mkvmerge` reads as `ffprobe`.
- **FM-R22. `tool_paths.mkvmerge` is read and dropped,** never written again.
- **FM-R23. The self-test does not look for `setts`,** and the lowest version stays 7.0 (Linux CI runs layer 2 with 7.1). A user's own FFmpeg has the filter unless it was built without; then the copy fails with FFmpeg's own error. *Cost if wrong:* such a user learns it at the first copy, not at the self-test.
- **FM-R24. MKVToolNix's environment variables are still taken away from tools,** and `mkvmerge.json` stays a known name in the problem report: old jobs hold it.

**Made on 2026-12-30, against main e29f7cb9**

- **FM-R25. A disc's extras get the same copy and the same check as the film,** through the same functions. A difference, a missing tool or a layout that cannot be copied leaves the extra out with its sentence; the film is filed already and stays. *Cost if wrong:* a few seconds for each extra.
- **FM-R26. The `setts` filter is given to each picture track by itself** (`-bsf:v:<n>`), to all but VC-1 tracks, and a layout without a picture track is copied without it. An extra is kept whole, so it may hold two kinds of picture or sound alone; today such an extra is filed. This takes the place of FM-E9. *Cost if wrong:* the copy fails and the extra is left out.
- **FM-R27. A file in the library that `ffprobe` cannot read, or did not read.** For `mkvmerge` a code above 1 meant the first. `ffprobe` gives 1 for it, and a run that Windows killed has 1 as well. So the driver says which it was: `Unreadable` when `ffprobe` ended by itself with a code other than 0 and wrote an error line, else `NotRead`. An unreadable file makes the extra take the next name, as today; one that was not read leaves the extra out. *Cost if wrong:* a second file beside an extra, or one extra less.
- **FM-R28. An old job's rip is read again before anything is compared with it:** `header.json` is written, when it is not there, before the film's first copy and before an extra's layout is made. `mkvmerge` and `ffprobe` name five of 649 tracks differently (FM-R3), and an extra without a name of its own is known in the library by its tracks alone. *Cost if wrong:* one file with "(2)" in its name.
- **FM-R29. The stand-ins get a second answer file.** Beside `<tool>.json` a stand-in reads `<tool>-files.json` when it is there, and looks there first. The answers about headers, copies and packets stand in it, so a scenario that lays its own `ffmpeg.json` or `ffprobe.json` over another keeps them. *Cost if wrong:* test code only.
- **FM-R30. The copy's speeds that lazymkv has learned stay.** They come from `mkvmerge`; FFmpeg takes about 1.2 times as long, so the time shown is too short until ten copies were measured. The check's time (10 to 53 s for a film) is in no estimate.
- **FM-R31. A stop that waits still lets the check end** (krcm0209/lazymkv#146), since a restart would copy the film again. A forced stop or a cancel ends it; the cancel is looked for after each header, copy and piece, before that step's error is judged. A restart deletes the partial file and copies again, as today.
- **FM-R32. Withdrawn on 2026-12-30.** It had a piece that comes out short read once more, for a fault in `ffprobe` whose cause was not known. The cause is known now and the last piece has an end (FM-E18 in the notes), so a short piece is judged at once, as FM-R27 says.
- **FM-R33. A title without pictures is compared whole.** FM-R26 lets an extra of sound alone be copied, but a piece of a film has to hold a picture, so the check would leave every such extra out. So `check_copy` takes `Whole` for it, whatever its length: nothing has to be found by a jump, and sound alone is small. Its listing has to hold a packet of a kept track in place of a picture, and no packet of it has to have a time, since sound packets that share a block have none. *Cost if wrong:* a long title of sound alone is read twice in full.
- **FM-R34. A file that is compared whole lists as many packets of each kept track as FFmpeg read or wrote.** `ffprobe` can stop reading without a word (FM-R9). At the start and in the middle of a long film the times of the piece show that; in a file that is read whole nothing does, and two listings that stop at one packet would pass as equal. So the rip's listing is held against FFmpeg's count of what it read, the finished file's against what it wrote, and another number is a failed read of that file, not a difference. `End` stays as it is: FFmpeg's counts cover the whole film. *Cost if wrong:* a good short film is held, or a good extra left out.
- **FM-R35. A rip that lacks something is told as that.** When FFmpeg read and wrote the same number of a track's packets or bytes and only MakeMKV's number is another one, the finished file holds what could be read, and the fault is the rip's: the sentence names both numbers and does not blame the finished file. One Retry is worth it, since the share can have cut the read short; the same numbers again mean that the disc has to be ripped again, and the film's sentence says so. A finished file "differs from the rip" only when read and written are not equal, or a piece differs. *Cost if wrong:* a sentence; nothing is filed either way.
- **FM-R36. A subtitle track that the rip has lost, wholly or in part, is not an empty one.** Where FFmpeg reads fewer packets of a subtitle track than MakeMKV's tags say, the title fails before anything is decided, with FM-R35's words; this holds for each track by itself. A forced track can hold one picture and the packet that clears it: without the picture it looks empty, would be dropped as one without subtitles, and the film filed without it. A track without MakeMKV's number and without a packet is read as empty. *Cost if wrong:* a film is held whose tags are wrong; the two numbers were equal on all 640 tracks of the proof.

## Files

| File | What it gets |
|---|---|
| `packaging/ffmpeg/build.sh`, `packaging/tools.json` | `--enable-bsf=setts`, `pipe`; the new hashes; later no `mkvtoolnix` block |
| `crates/core/src/lang.rs` | `bibliographic` |
| `crates/core/src/recording/header.rs` (new) | `file_header`, `header_in` |
| `crates/core/src/verify.rs`, `codec.rs` | FM-R5; later only names |
| `crates/core/src/{job,settings,toolver}.rs` | no `Tool::Mkvmerge` |
| `crates/core/src/report/{full,tables,lines,small,look}.rs` | the new files' rows and tables, with the task that brings each file |
| `crates/tools/src/run.rs` (new) | the helpers of `mkvmerge.rs`, `run_while_moving`, `cut_short` |
| `crates/tools/src/record.rs` | `Keep` |
| `crates/tools/src/ffprobe.rs` | `header_args`, `header` |
| `crates/tools/src/track_copy.rs` (new) | both copies' arguments, progress and runs |
| `crates/tools/src/copy_check.rs` (new) | FFmpeg's counts, the pieces, the differences |
| `crates/tools/src/mkvmerge.rs` | deleted in Task 14 |
| `crates/engine/src/{steps,step10,selftest,file_phase}.rs` | the engine's steps |
| `corpus/scenarios/`, `crates/fake-tools/tests/` | the stand-ins' answers and the tests |
| `crates/dev/src/cmd/{decide,golden,sheet,exp11,reconcile,report}.rs`, `crates/core/src/subtitle/labels/row14.rs`, `crates/core/src/audio/dataset.rs` | read by FM-R4's rule |
| `packaging/release/*`, `scripts/engine-task.ps1`, `.github/workflows/{ci,ffmpeg,release}.yml` | no MKVToolNix |
| `docs/phase2/ffmpeg-replaces-mkvmerge.md` (new) | the notes |

# Pull request 1: FFmpeg can do it

Branch `claude/ffmpeg-replaces-mkvmerge`, first rebased onto main (author and committer dates kept). `mkvmerge` still does all the work when this is merged.

### Task 1: The build gets `setts` and `pipe`

**Files:** Modify `packaging/ffmpeg/build.sh`, `packaging/tools.json`, `crates/fake-tools/tests/scripts.rs`, and the header comment of `.github/workflows/ffmpeg.yml` if it lists the parts.

**Produces:** an artifact whose `ffmpeg.exe` knows the `setts` filter and the `pipe` protocol.

- [ ] **Step 1: The failing test.** In `scripts.rs`, `the_ffmpeg_build_has_the_parts_the_copy_needs`: the configure block of `build.sh` holds the lines `--enable-bsf=setts` and `--enable-protocol=file,pipe`, and `--enable-muxer=matroska,null,streamhash` and the demuxer line are unchanged.
- [ ] **Step 2:** Run `CARGO test -p fake-tools --test scripts the_ffmpeg_build`. Expected: FAIL, the line is missing.
- [ ] **Step 3:** Add the two parts to the configure arguments. Run again: PASS.
- [ ] **Step 4:** After the owner's word for the draft pull request, push. The build job fails on the hashes and prints the two new ones. Record them in `ffmpeg.built`, with `verified` set to `null`. The gate refuses a release until Task 7 fills it in; `gate.sh status` must say so.
- [ ] **Step 5:** The build job is green: two builds, equal bytes, the recorded hashes. Commit `build: FFmpeg gets setts and the pipe protocol`.

### Task 2: `ffprobe`'s answer as the header lazymkv knows

**Files:** Create `crates/core/src/recording/header.rs`; modify `recording/{mod,files}.rs` (`PartialEq` on `MkvmergeIdent` and its parts), `lang.rs`; test `crates/dev/tests/readers.rs`.

**Interfaces, produces:**

```rust
// lang.rs: "fra" -> "fre" by B_TO_T read backwards; any other code as it is, in lower case.
pub fn bibliographic(code: &str) -> String;
// recording/header.rs. Err: not JSON, or no `chapters` key ("the header holds no chapter list").
pub fn file_header(header: &[u8]) -> Result<MkvmergeIdent, String>;
pub const HEADER: &str = "header.json";
pub const OLD_HEADER: &str = "mkvmerge.json";
// FM-R4: `read` gives a file of the title's folder by name, None when it is not there. HEADER first, then OLD_HEADER.
pub fn header_in(read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Result<MkvmergeIdent, String>>;
```

`FfprobeStreams` stays as it is; the converter reads the file with types of its own.

The codec names, by `codec_name` and then by how `profile` starts:

| ffprobe | lazymkv |
|---|---|
| `hevc`, `h264`, `mpeg2video` and `mpeg1video`, `vc1` | `HEVC/H.265/MPEG-H`, `AVC/H.264/MPEG-4p10`, `MPEG-1/2`, `VC-1` |
| `truehd`; with `Atmos` in the profile | `TrueHD`; `TrueHD Atmos` |
| `dts` with `DTS-HD MA`, `DTS-HD HRA`, `DTS Express`, `DTS-ES`, `DTS 96/24`; any other | `DTS-HD Master Audio`, `DTS-HD High Resolution Audio`, `DTS Express`, `DTS-ES`, `DTS 96/24`; `DTS` |
| `ac3`, `eac3`, `pcm_*`, `flac`, `mp2`, `aac` | `AC-3`, `E-AC-3`, `PCM`, `FLAC`, `MP2`, `AAC` |
| `hdmv_pgs_subtitle`, `dvd_subtitle`, `subrip` | `HDMV PGS`, `VobSub`, `SubRip/SRT` |
| `hdmv_text_subtitle`, `ass` and `ssa`, `webvtt` | `HDMV TextST`, `SubStationAlpha`, `WebVTT` (the names `align::is_text` knows) |
| anything else | `codec_name` as it is |

The rest: `id` is `index`; `subtitle` becomes `subtitles`; streams that are `attachment` or `data`, or have `attached_pic`, are left out; `language` is `bibliographic` of the tag, or `und`; `track_name` only when the title is not empty; `default_track`, `forced_track`, `flag_hearing_impaired`, `flag_original`, `flag_commentary` (from `comment`) and `flag_visual_impaired` always, as true or false; `audio_channels` for sound; every other tag as `tag_` and its name in lower case without a `-eng` at its end; one chapter edition with the number of `chapters`, none for an empty list; `format.duration` in seconds as nanoseconds, rounded.

- [ ] **Step 1: Failing tests** in `header.rs`: `a_header_reads_as_mkvmerge_wrote_it` (a made-up answer with a video, a `DTS-HD MA + DTS:X` track in `fra` named "Main", a forced PGS track; the whole `MkvmergeIdent` written out), `every_codec_name_has_its_row` (each row of the table), `pictures_and_attachments_are_no_tracks`, `an_answer_without_chapters_is_refused`, `the_reader_prefers_the_new_header` (all four cases of `header_in`). In `lang.rs`: `bibliographic("fra") == "fre"`, `("ENG") == "eng"`, `("und") == "und"`, and for each pair of `B_TO_T` back and forth.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core header`. Expected: FAIL, the module is missing.
- [ ] **Step 3:** Write the converter. Run: PASS.
- [ ] **Step 4: The recorded rips.** In `readers.rs`, `recorded_headers_agree`, skipped without the evidence clone like its neighbours: for every rip folder with `mkvmerge.json` and `ffprobe-streams.json`, the latter with an empty `chapters` added gives the same tracks as `mkvmerge.json`, but for `flag_*` keys that `mkvmerge.json` lacks and the two names of FM-R3; lengths within 2 ms. It prints how many pairs it read and fails below 50. A failure names the folder's place in the list, not its name. Run `CARGO test -p lazymkv-dev --test readers recorded_headers`: PASS.
- [ ] **Step 5:** Commit `feat(core): a file's header from ffprobe`.

### Task 3: The header read, and runs that keep no output

**Files:** Create `crates/tools/src/run.rs`; modify `record.rs`, `ffprobe.rs`, `mkvmerge.rs`, `ffmpeg.rs`, `lib.rs`; test `crates/fake-tools/tests/mkvmerge_ffprobe_driver.rs`.

**Interfaces, produces:**

```rust
// record.rs. run_recorded_in is run_kept with Keep::All.
pub enum Keep { All, ErrorsOnly }
pub fn run_kept(ctx: &ToolCtx, spawn: &Spawn, out: &Path, keep: Keep, limit: Option<Duration>,
    on_line: &mut dyn FnMut(&str) -> LineAction) -> io::Result<RunResult>;
// run.rs: code_text, run_paused and run_header move here from mkvmerge.rs unchanged, and:
pub enum Moving { Ended(RunResult), Stalled, Cancelled }
/// Below normal priority, no time limit. `moved` says of each line whether the work moved on; the run is killed once
/// `limits.no_line` has passed since the start or the last line that did.
pub fn run_while_moving(ctx: &ToolCtx, program: &Path, args: &[String], out: &Path, keep: Keep,
    moved: &mut dyn FnMut(&str) -> bool) -> io::Result<Moving>;
/// FM-R9: what `<out>.stderr` says of a read that stopped early: "Read error", "Error during demuxing" or "File ended
/// prematurely" in a line marked as an error or not marked; "the record of its errors cannot be read"; None when it is whole.
pub fn cut_short(out: &Path) -> Option<&'static str>;
// ffprobe.rs: ["-v","error","-show_entries","stream:stream_tags:stream_disposition:format:chapter","-of","json",<file>]
pub fn header_args(file: &Path) -> Vec<String>;
pub fn header(ctx: &ToolCtx, program: &Path, file: &Path, out: &Path) -> io::Result<Result<MkvmergeIdent, String>>;
```

`header` asks `cut_short` after exit code 0, and so does `ffprobe::packets`, which reads the subtitle file back for step 10: today a read error half-way leaves it with part of the packets and exit code 0.

With `Keep::ErrorsOnly` there is no `<out>` and no `<out>.timing.jsonl`, `RunResult.stdout` is empty and `ctx.on_output` is not called for standard output; `<out>.stderr` and `<out>.exit.json` (with the number of lines) are written.

- [ ] **Step 1: Failing tests** with the stand-in: `errors_only_keeps_no_output` (three lines reach `on_line`; no `<out>`, no timing file, empty `stdout`, `"lines":3` in the exit file, the stderr file there), `a_header_is_read_by_ffprobe` (arguments as above, the parsed header, the recorded file), `a_header_read_that_fails_says_so` (exit 1 gives `ffprobe exited with code 1`; no chapter list gives Task 2's sentence after the file's name), `lines_that_do_not_move_end_the_run` (the stand-in prints the same line and hangs; `no_line` 200 ms; `Stalled`), `a_read_cut_short_is_seen` (each of the three texts in a line of FFmpeg's; `Could not find codec parameters` is none), `subtitle_packets_cut_short_are_an_error` (`packets`: exit 0 with `Read error`).
- [ ] **Step 2:** Run `CARGO test -p fake-tools --test mkvmerge_ffprobe_driver`. Expected: FAIL to compile, the names are missing.
- [ ] **Step 3:** Write them; `mkvmerge.rs`'s own `run_gui` becomes a use of `run_while_moving`. Run: PASS, the old tests of the file unchanged.
- [ ] **Step 4:** Commit `feat(tools): the header read by ffprobe, and runs that keep no output`.

### Task 4: The copy

**Files:** Create `crates/tools/src/track_copy.rs`; modify `lib.rs`; test in the module and in `crates/fake-tools/tests/ffmpeg_driver.rs`.

**Consumes:** `run_while_moving`, `lang::bibliographic`. **Produces:**

```rust
pub const COPY_STALLED: &str = "ffmpeg wrote nothing for stall_timeout_s and was killed";
/// `header` is the rip's: its video track's codec decides on `-bsf:v` (FM-R12).
pub fn final_args(partial: &Path, layout: &Layout, staged: &VerifyReport, header: &MkvmergeIdent, raw: &Path)
    -> Result<Vec<String>, String>;
pub fn evidence_args(evidence: &Path, ids: &[i64], raw: &Path) -> Vec<String>;
pub fn copied_bytes(line: &str) -> Option<u64>;   // "total_size=1234"; None for N/A and every other line
/// The final file's copy (FM-R11, FM-R13).
pub fn copy_final(ctx: &ToolCtx, program: &Path, args: &[String], raw_bytes: u64, out: &Path)
    -> io::Result<Result<(), String>>;
/// The subtitle file's copy (FM-R14): past `ceiling` it is killed with `ffmpeg::ceiling_passed`'s sentence.
pub fn copy_subtitles(ctx: &ToolCtx, program: &Path, args: &[String], ceiling: Duration, out: &Path)
    -> io::Result<Result<(), String>>;
```

The arguments, in this order (the final file; `<i>` the rip's track, `<k>` its place in the layout):

```text
-hide_banner -nostdin -y -xerror -loglevel level+verbose -nostats -stats_period 2 -progress pipe:1
-fflags +noparse -i <raw>
-map 0:<i>                                              once for each track, in the layout's order
-c copy -copyinkf -copyts -avoid_negative_ts disabled -default_mode passthrough
-map_chapters 0                                         -1 when the layout keeps none
-bsf:v setts=pts=PTS:dts=if(isnan(PREV_OUTDTS)\,PTS-500\,max(PREV_OUTDTS+1\,PTS-500))    not for VC-1
-metadata:s:<k> language=<code> -metadata:s:<k> title=<name> -disposition:<k> <marks or 0>
-fflags -autobsf -f matroska <partial>
```

The marks are `default`, `forced`, `hearing_impaired`, `original`, and for sound also `comment` and `visual_impaired`, joined by `+`. The evidence file has the subtitle tracks in the order of `ids`, `-map_chapters -1`, no `-bsf:v`, no `-metadata` and no `-disposition`. `final_args` keeps both `Err` sentences of `remux_args`, word for word. Both copies end in `Err` for any exit code but 0 (`ffmpeg exited with code 1`; when `<out>.stderr` holds one of the texts of FM-R9 or FM-R17, the first one follows: `ffmpeg exited with code 234 (Non-monotonic DTS)`), and for exit code 0 with `cut_short`: `ffmpeg could not read <file name> to its end (Read error)`. The final file's copy also ends in `Err` when `<out>.stderr` holds one of FM-R17's two texts: `ffmpeg changed times while it copied (replacing by guess)`. `level+verbose` is there for FFmpeg's report of what it read and wrote (FM-R16).

- [ ] **Step 1: Failing tests:** `the_final_files_arguments` (video, two sound tracks swapped, one forced subtitle track; the whole list written out, `fra` in the layout gives `language=fre`), `no_chapters_and_no_marks`, `vc1_is_copied_without_the_filter`, `a_stream_without_a_track_is_refused`, `the_subtitle_files_arguments`, `copied_bytes` (`total_size=56113`, `total_size=N/A`, `out_time=…`). With the stand-in: `progress_is_bytes_over_the_rips_size` (sizes 25, 50 and 120 of 100 give 0.25, 0.5 and 1.0), `a_copy_that_stands_still_is_killed` (blocks that repeat one `total_size`, then a hang; `COPY_STALLED`), `subtitles_may_take_long_to_begin` (`total_size=0` for longer than `no_line`, then the end: `Ok`; past `ceiling`: killed), `any_exit_code_but_0_fails`, `a_rip_not_read_to_its_end_fails` (exit 0), `a_changed_time_fails_the_final_copy` (exit 0; both texts; not for the subtitle file), `a_cancel_is_a_cancel`.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-tools track_copy` and `CARGO test -p fake-tools --test ffmpeg_driver`. Expected: FAIL to compile.
- [ ] **Step 3:** Write the module. `moved` is true when `copied_bytes` is above the largest value so far. Run both: PASS.
- [ ] **Step 4:** Commit `feat(tools): FFmpeg copies the kept tracks`.

### Task 5: The quick check

**Files:** Create `crates/tools/src/copy_check.rs`; modify `lib.rs`; test in the module and in `ffmpeg_driver.rs`.

**Consumes:** `run_while_moving` with `Keep::ErrorsOnly`, `cut_short`. **Produces:**

```rust
pub struct TrackCount { pub packets: u64, pub bytes: u64 }
/// By the track's number in its file: what FFmpeg read from the rip, and what it wrote.
pub struct CopyCounts { pub read: BTreeMap<u32, TrackCount>, pub written: BTreeMap<u32, TrackCount> }
/// From the text of the copy's `<out>.stderr`.
pub fn copy_counts(stderr: &str) -> CopyCounts;
pub struct TrackPair { pub rip: u32, pub finished: u32, pub kind: StreamKind }
/// `header` is the rip's, with MakeMKV's numbers in its tags.
pub fn count_differences(pairs: &[TrackPair], header: &MkvmergeIdent, counts: &CopyCounts) -> Vec<String>;

pub enum Piece { Whole, Start, Middle, End }
pub fn pieces(seconds: u64) -> &'static [Piece];         // below 240: [Whole], else the other three
/// -v error -fflags +noparse [-read_intervals <interval>]
/// -show_entries packet=stream_index,pts,dts,duration,size,flags,data_hash -show_data_hash murmur3 -of csv=p=0 -- <file>
pub fn piece_args(file: &Path, piece: Piece, seconds: u64) -> Vec<String>;
pub struct PieceListing;                                 // for each wanted stream its packets, in the file's order
/// Of `streams` the first is the video track.
pub fn read_piece(ctx: &ToolCtx, ffprobe: &Path, file: &Path, piece: Piece, seconds: u64, streams: &[u32],
    out: &Path) -> io::Result<Result<PieceListing, String>>;
pub fn piece_differences(pairs: &[TrackPair], piece: Piece, seconds: u64, rip: &PieceListing,
    finished: &PieceListing) -> Vec<String>;
```

`seconds` is the length of the rip's pictures in whole seconds, for both files: MakeMKV's own (`tag_duration` of the video track), the file's where that is missing. On 31 recorded titles the two are at most 0.05 s apart; where they are not, the last pictures and not the file's end say where the last piece lies. FFmpeg's report lines, after any `[…]` before them:

```text
Input stream #0:1 (audio): 17227 packets read (7200182 bytes);
Output stream #0:2 (audio): 17227 packets muxed (7200182 bytes);
```

The intervals and what is compared of them (by the rip's times, `T` = `seconds`):

| Piece | `-read_intervals` | from | to |
|---|---|---|---|
| `Whole` | none | the first packet | the last |
| `Start` | `%+60` | the first packet | 50 s after it |
| `Middle` | `<T/2-30>%<T/2+30>` | T/2-20 s | T/2+20 s |
| `End` | `<T-60>%+86400` (FM-E18) | T-50 s | the last packet |

How a line is read: a line whose first field is no number is skipped (side data); of the others the first seven fields count, `N/A` is a missing time or length, the hash is compared as text, and a number of fields below seven or a number that does not read is an `Err` with the line's number, never its text. The time is `pts`; for the first of `streams`, the video track, it is `dts` when `pts` is missing, and an `Err` when both are (FM-R19). A piece without a picture is an `Err`: `<file name> holds no picture in the piece at its start` (`in its middle`, `at its end`; `holds no picture` for `Whole`). Another track may be empty. In `Start` and `Middle` the last packet of any listed track must lie at or after the end of the part that is compared, in `End` at or after its start, or the read stopped early: `<file name> was not read to the end of the piece at its start` (`in its middle`, `at its end`). Any track, since one picture may stand still for longer than that. In `Middle` and `End` a picture must lie at or before the start of that part (`<file name> holds no picture before the part to compare in its middle`, `at its end`). After the end `cut_short` is asked: `ffprobe could not read <file name> to its end (…)`.

How a track of a piece is compared: the rip's packets from the first with a time in the range to the last with one. The finished file's list must hold a packet with the first one's time and hash; from there on, the same number of packets are compared one by one. For `Whole` and at the film's start and end the finished file must hold no packet before or after them.

The sentences, at most one for each pair and call, the first that holds. Counts: `track 3 (audio): 1200 packets in the rip, 1199 in the file` (the rip's number is MakeMKV's when it is there); `track 3 (audio): 98000 bytes in the rip, 97000 in the file`; `ffmpeg's report does not name track 3 (audio)`. Pieces: `track 3 (audio): the packets at 0:59:12 differ`, where time, hash, size and mark are one; `track 3 (audio): the times differ from 0:59:12 on`, where only the time is another; for subtitles `… the lengths differ from … on`. The track's number is the finished file's, counted from 1.

- [ ] **Step 1: Failing tests** in the module. Counts: `the_report_is_read` (a real report with other lines around it), `equal_counts_have_no_difference`, `a_rip_shorter_than_makemkv_says_is_a_difference`, `text_subtitles_are_not_counted_in_bytes`, `a_header_without_numbers_compares_read_and_written`, `a_report_that_is_missing_is_a_difference`. Pieces: `piece_args` for each piece, `a_short_film_is_one_piece`, `the_edges_of_a_piece_are_not_compared` (the finished file's list starts 0.4 s earlier and ends earlier), `packets_of_two_tracks_may_be_mixed_otherwise`, one test for each sentence, `times_off_by_three_milliseconds_are_seen`, `a_sound_time_missing_in_the_rip_is_not_compared`, `a_time_missing_in_the_file_is_a_difference`, `a_picture_without_a_showing_time_uses_the_stored_one`, `a_picture_without_any_time_is_an_error`, `sound_lengths_are_not_compared`, `a_piece_without_pictures_is_an_error`, `a_piece_that_stops_early_is_an_error`, `an_empty_subtitle_track_is_fine`, `a_line_that_does_not_read_is_an_error`. With the stand-in: the arguments, exit 1 (`ffprobe exited with code 1`), exit 0 with `Read error`, a hang after two lines (`ffprobe printed no packet for stall_timeout_s and was killed`).
- [ ] **Step 2:** Run `CARGO test -p lazymkv-tools copy_check`. Expected: FAIL to compile.
- [ ] **Step 3:** Write it. Run: PASS.
- [ ] **Step 4:** Commit `feat(tools): a quick check of a finished file against its rip`.

### Task 6: The real programs

**Files:** Modify `crates/fake-tools/tests/layer2.rs`, `.github/workflows/ffmpeg.yml` (the count 6 becomes 13, and 14 with the copy into the null device, added after the whole-branch review), `CONTRIBUTING.md` where it gives the count.

The made-up film: `mpeg2video` with `-bf 2` from a moving lavfi picture (`testsrc`, since a black picture gives equal packets), two sound tracks (AC-3 in `fra`, FLAC in `eng`), a text subtitle track, three chapters, 3 seconds, made by the full FFmpeg.

- [ ] **Step 1: Seven failing tests,** all through the drivers of Tasks 3 to 5:
  - `real_ffmpeg_keeps_every_time_of_reordered_pictures`: `copy_final` with `final_args`; `count_differences` and the `Whole` piece's differences are empty. The same for a film whose first pictures are not marked as a place to start from: none is left out (`-copyinkf`).
  - `real_ffmpeg_writes_the_layout_and_ffprobe_reads_it_back`: sound tracks swapped, one dropped, names, marks; `header` gives the order, `fre`, the names, each of the six marks, three chapters, the length within 2 s.
  - `real_ffmpeg_replaces_a_half_written_file`: a partial file with other bytes is there first; exit 0, a good header, the last progress above 0.5.
  - `real_ffmpegs_subtitle_file_reads_as_the_source`: a packed PGS file from `testsupport::mks`, `evidence_args`, then `read_stream` and `packets` give what they give for the source.
  - `real_ffmpeg_copies_vc1_by_the_stored_times`: a small made-up `V_MS/VFW/FOURCC` track with the tag `WVC1`, written by the test itself; times in decoding order come out the same and no difference is found; times in showing order make `copy_final` an `Err`.
  - `real_ffprobe_reads_the_same_pieces_of_both_files`: a film of 300 seconds with a tiny picture, sound tracks swapped by the copy; the three pieces have no difference, and each holds pictures of its own range.
  - `the_check_sees_what_changed`: a copy made with `-t 2` gives the count's sentence, one with `setts=pts=PTS+40` the times', another sound track in the pair the packets'; a copy without `-bsf:v` makes `copy_final` an `Err` with FM-R17's text.
- [ ] **Step 2:** Push. Expected in `ffmpeg.yml`'s smoke job: 13 passed (14 since the whole-branch review) with the small `ffmpeg.exe` and `ffprobe.exe`; in `ci.yml` the same on Linux and Windows (a pull request runs no macOS). To see the first test fail for its cause, run it once in a commit of its own with the `-bsf:v` pair taken out: `copy_final`'s `Err` about changed times, in the smoke job. Then put it back.
- [ ] **Step 3:** Commit `test: the real FFmpeg copies, reads and compares`.

### Task 7: The proof on the mini PC, and the look

Needs the owner's yes by name, for: the build's artifact and a test folder on the mini PC, reading rips on staging, writing copies there, and deleting those copies. Nothing runs beside a rip; only programs this task started are stopped. The rules of the trial hold (`hand-over.md`, `remux-trial.ps1` in the notes folder of the session that ran it).

- [ ] **Step 0: A command for the proof,** `lazymkv-dev copy-proof`, before anything runs there: it copies one rip with `final_args` and `copy_final`, compares the counts, reads the pieces, and prints numbers only. So the proof runs the code that ships, and each later change of the FFmpeg build can repeat it (part 11.3). The trial's script stays the second, independent judge of the whole files.
- [ ] **Step 1: The design's own check** (part 11.3) with the two new programs: `lazymkv-dev golden check`; step 10a's measures over the rip kept for it, compared with phase 0's; `retune`; step 10's listing. Expected: no difference.
- [ ] **Step 2: The copy with our own build.** Whole files, one of each kind still on staging: a DVD, one in HD, one in 4K with Dolby Vision and TrueHD. For each, `lazymkv-dev copy-proof`, then the full comparison, packet by packet, with the trial's script. Expected: no difference, exit code 0 (`-xerror` is new: look for `Non-monotonic DTS` with TrueHD and DTS first), none of the texts of FM-R9 and FM-R17; the number of lines FFmpeg writes at `level+verbose` goes into the notes. The finished file's length is within 2 s of the rip's, as `verify_final` asks (a last subtitle that runs past the film's end would lengthen it). FLAC, MP2, AAC or DTS-HD High Resolution, if a rip with one is there: take it too, and say in the notes which were still never seen.
- [ ] **Step 3: VC-1.** With a disc of the owner's (question 5): `lazymkvctl`'s scan names the pictures "VC-1". Rip its shortest title, list its first pictures' stored times, copy, compare. Decoding order: go on. Showing order: stop here, tell the owner, and plan the patch of FM-R12 before the second pull request. No such disc: say so in the notes.
- [ ] **Step 4: The quick check's own proof.** For every kept track of these files, and of the other rips still on staging (`copy-proof --reads`, the real copy into the null device), MakeMKV's packets and bytes against the ones counted (FM-R16), and how many of the rips FFmpeg refuses (FM-R17); a kind for which its bytes do not hold is left out of that comparison in Task 5's code, before the merge. The six pieces of each file pair: no difference, and the time they take. Then the copy's speed: FFmpeg and `mkvmerge` on one film, each on a file not in memory (in the trial FFmpeg always ran first, so its 1.2 to 1.5 times may be too high).
- [ ] **Step 5: The look.** The three finished files in a folder the owner names. One question for each, in plain words: does it play, does it jump, are the names and languages of the tracks right; for the DVD first, does the picture have the right shape. Wait for the answers.
- [ ] **Step 6:** Fill in `ffmpeg.built.verified` (date, `inputs_sha256` from `inputs-digest.sh`, the two hashes). `gate.sh status` no longer names FFmpeg. Delete the copies after the owner's yes. Write the notes file: the proof, the times, the look, FM-E rulings. Commit `docs: FFmpeg's build with setts is proved`.
- [ ] **Step 7:** A review of the whole branch by a fresh reviewer (Opus). Then ask for the merge.

**If Step 2 or 5 fails and the cause is not found within a day's work,** stop. krcm0209/lazymkv#116 is the way to release 0.1, and the report's option B stays open.

# Pull request 2: the engine uses it

A new branch from a main that holds pull request 1. The tree compiles and the engine's tests pass after each task.

### Task 8: Fewer chapters is a note

**Files:** Modify `crates/core/src/verify.rs`, `crates/engine/src/steps.rs` (`verify_staged` writes each sentence of `unchecked` into job.log; today nothing reads them); test `crates/fake-tools/tests/engine_disc_phase.rs`.

- [ ] **Step 1: Failing tests** for `verify_rip`: scan 22 and file 21 give `chapters_ok`, `ok`, no mismatch, and in `unchecked` the sentence `chapters: the scan counts 22, the file lists 21; a mark at or before the time of an earlier one is left out`; scan 22 and file 0, and scan 22 and file 23, stay mismatches; scan 1 and file 0 stays fine without a sentence. `the_chapter_count_is_read_from_the_first_edition` expects 21 of 22 to fail and changes; `only_a_count_of_one_is_met_by_no_chapter_list` stays. `verify_final` is unchanged: the finished file must hold as many as the rip. In `engine_disc_phase.rs`, `a_repeated_chapter_mark_is_ripped_once`: scan 12, file 11: one rip, the sentence in job.log once. Only `verify_staged` writes the sentences of `unchecked`; `staged_report`, which runs again for each later step, writes none. The older sentence about a codec that the table does not know comes into job.log with it.
- [ ] **Step 2:** Run `CARGO test -p lazymkv-core verify`. Expected: FAIL. Change `rip_chapters_match` into a function with three answers. Run: PASS. Commit `feat(core): a repeated chapter mark is no reason to rip again`.

### Task 9: Every reader takes either header

**Files:** Modify `crates/core/src/recording/files.rs` (`rip_label`), `core/src/audio/dataset.rs`, `core/src/subtitle/labels/row14.rs`; `crates/engine/src/{steps,file_phase,step10}.rs`; `crates/dev/src/cmd/{decide,golden,sheet,exp11,reconcile,report,levels_args}.rs`, `crates/dev/src/cmd/passes/recorded.rs`, `crates/dev/src/{lib,stale}.rs`; their tests, and `crates/fake-tools/tests/report.rs`, which expects the words `<key>/mkvmerge.json is not here`.

**Consumes:** `header_in`. **Produces:** `fn staged_header(&self, key: &str) -> Result<MkvmergeIdent, String>` in `steps.rs` in place of `staged_ident` (three callers, `extra_layout` among them).

Nothing writes `header.json` yet, so nothing changes for a job. This comes first because three of these readers are the engine's own: `read_back_inputs` after a restart before Decide (through `decide.rs`), `engine_decide_inputs` in `file_phase.rs`, and the review sheet's samples (`sheet.rs`).

- `passes/recorded.rs` finds a title's folder by its header: either file will do.
- `rip_label` accepts a folder that holds either file; a sentence that says a file is missing names `header.json` first and `mkvmerge.json` second.
- `report.rs`'s "cannot be decided again" looks for either.
- `step10.rs`'s two sentences about `mkvmerge.json` say `the header of <key>`.
- `reconcile`'s argument `<mkvmerge_json>` becomes `<header>`; a file with a `streams` key is read by `file_header`, any other as `mkvmerge`'s.

- [ ] **Step 1: Failing tests,** one for each reader: its own test's folder with `header.json` in place of `mkvmerge.json` (the text made by hand to say the same) gives the same result; a folder with neither gives today's error. For `read_back_inputs` and the sheet: `engine_restart.rs` and `engine_unsure.rs`, the file swapped in the job folder while the engine is stopped.
- [ ] **Step 2:** `grep -rn '"mkvmerge.json"\|mkvmerge.json"' crates/*/src` afterwards names, outside of tests, only `header.rs`, the report's tables, the one place that writes it (`verify_staged`) and the constants for the finished file's and a found file's header. Run `CARGO test -p lazymkv-core`, `CARGO test -p lazymkv-dev`: PASS. Commit `feat: a rip's header may come from either program`.

### Task 10a: The stand-ins know headers in FFmpeg's form

**Files:** Modify `crates/fake-tools/src/{main,scenario}.rs`, `corpus/scenarios/**` (data only), `crates/fake-tools/tests/common/mod.rs`, `engine_review.rs`, `engine_menu_map.rs`; test `crates/fake-tools/tests/copy_scenarios.rs`.

**Produces:** `<tool>-files.json` (FM-R29), the form of `<tool>.json`; `header-raw.json` (or `header-NN.json`), `header-partial.json`, and a header for each file that a scenario puts into the library.

- The stand-in looks for an answer in `<tool>-files.json` first, then in `<tool>.json`; the runs of each file are counted apart. A scenario folder may hold either file or both.
- 30 scenarios hold a `mkvmerge.json`, and 56 files are headers in `mkvmerge`'s form (`*ident*.json`), eight of them laid over another scenario's without an answer file. Each header gets its twin under a name of the same pattern, so that the laying over still works.
- `ffprobe-files.json` answers `["stream_disposition", "title_tNN.mkv"]`, `["stream_disposition", ".partial"]`, and in `movie-extras`, `movie-extras-copy` and `tv-extras` also `["stream_disposition", "<the library file's name>"]` for each file that `found_at` reads. `-ident-error` and `-partial-ident-error` answer with code 1 and an error line on standard error. `movie-direct-rerip` gives two answers in turn on purpose.

- [ ] **Step 1: Failing test** in `scenario.rs`: an answer in the second file wins, one that is only in the first is found, a missing second file changes nothing. See it fail, write it, PASS.
- [ ] **Step 2:** The headers are changed over by a throwaway Python script in the scratch folder, by Task 2's table read backwards; it stops at a name or key it does not know and prints how many files it wrote.
- [ ] **Step 3:** `both_answers_say_the_same`: for each scenario with both header files, `file_header` of the new one equals the old one parsed, flags that the old one lacks taken as false. It names 56 pairs. Run `CARGO test -p fake-tools --test copy_scenarios`: PASS.
- [ ] **Step 4:** Helpers that write both forms: in `common/mod.rs` `ident_with`, `file_with_one_subtitle`, `file_with_both_subtitles`, `rivals_mkvmerge` (renamed `rivals`); in `engine_review.rs` `harness_with_two_sounds`; in `engine_menu_map.rs` the test that edits the text of the answers. One stand-in header gets the statistics tags as `ffprobe` names them (`BPS-eng`, `_STATISTICS_TAGS-eng` and so on) and the two empty lists that real answers hold, `programs` and `stream_groups`.
- [ ] **Step 5:** The engine tests are unchanged and pass in CI. Commit `test: the stand-ins give headers as ffprobe does`.

### Task 10b: The stand-ins copy as FFmpeg does

**Files:** Modify `corpus/scenarios/**` (data only), `crates/fake-tools/tests/common/mod.rs`; test `copy_scenarios.rs`.

- `ffmpeg-files.json`: `["pipe:1", ".partial"]` gives `copy-progress.txt`, on standard error `copy-report.txt` with FFmpeg's report, and creates the partial file (`"arg_after": "matroska"` finds it, since the arguments end in `-f matroska <file>`); `["pipe:1", ".mks"]` the same for the subtitle file. With several titles the title's key is a needle too. Never `-progress`: the sound-level pass has it as well, with a file named `.partial`, and would get the copy's answer.
- `ffprobe-files.json`: `["-show_data_hash"]` gives `packets.csv`.
- **One packet list serves all scenarios:** tracks 0 to 5, the same packet for each at 0 ms and at 8,000,000 ms, which lies after the longest stand-in film. So the first piece, the last and the whole of a short film hold a packet of every track, whatever the test keeps and in which order. The middle holds none; `layer2.rs` and the unit tests cover that.
- **One report serves all scenarios:** tracks 0 to 5, read and written equal. The four whose headers hold MakeMKV's numbers (`-marked-first`, `-three-audio`, `-two-audio`, `-two-audio-alike`) get a report of their own with these numbers.
- The scenarios for errors and hangs say the same thing with FFmpeg's exit codes: 2 becomes 1. `-remux-hang` and `-two-subs-extract-hang` create the file, print no growing `total_size` and hang. `movie-direct-two-subs-extract-warn` answers 1 from here on in the new form; its folder is renamed in Task 12a, together with the test that names it.

- [ ] **Step 1: Failing test** `no_run_fits_two_answers`: for each scenario laid over its base as the tests lay it, the argument lists of `header_args`, `probe_args`, `packets_args`, `piece_args`, `final_args`, `evidence_args`, the filter pass, `streamhash_args`, `proxy_check_args` and `version_args` each fit one answer, or as many as the old file gives in turn for that run. A scenario that holds a rip has an answer for each of them that its jobs reach.
- [ ] **Step 2:** Write the answers. Run `CARGO test -p fake-tools --test copy_scenarios`: PASS. The engine tests are unchanged and pass in CI. Commit `test: the stand-ins copy as FFmpeg does`.

### Task 11: The rip is checked with `ffprobe`

**Files:** Modify `crates/engine/src/steps.rs` (`verify_staged`, and the `usable(Tool::Mkvmerge)` of RunScan, RipTitle and ExtractTitle), `selftest.rs` (`needed_tools`), `crates/core/src/job.rs` (`tool_missing`); tests `engine_disc_phase.rs`, `engine_file_phase.rs`, `engine_copy.rs`, `engine_unread.rs`, `engine_failures.rs`, `engine_ipc.rs`, `engine_review.rs`, `engine_extras.rs`, `engine_checks.rs`, `engine_menu_map.rs`, `ctl_engine.rs`, `whole_job.rs`, `report.rs`, the unit tests of `job.rs`, `selftest.rs` and `verify.rs`; `crates/core/src/report/{full,tables,look,small}.rs`; `corpus/scenarios/movie-direct-old-tools/`.

**Consumes:** `header`, `staged_header`.

- `verify_staged` writes `<key>/header.json`; no `mkvmerge.json` is written any more.
- `tool_missing`: `Ffprobe` waits in the disc phase and the file phase (today it returns the state unchanged in the disc phase, and a step that needs it would hang); `Ffmpeg` as today.
- `needed_tools`: the disc phase and Extracting need `makemkvcon` and `ffprobe`; the others are unchanged until Tasks 12 and 13.
- The whole-disc copy looks for `makemkvcon` only, as today; RunScan has looked for the other before it.
- `movie-direct-old-tools` holds its job before the scan because its `mkvmerge` is too old. Now its `ffprobe` must be: version 6.1. The case of a version that cannot be judged (`N-121000-…`, that scenario's `ffprobe-version.txt`, read by two tests in `engine_ipc.rs`) moves to a file that the test writes itself.
- Tests that say the opposite today become `ffmpeg`'s, for which the rule stays: `no_ffprobe_lets_the_disc_phase_finish_and_waits_in_awaiting_tool`, `an_old_ffprobe_lets_the_disc_phase_finish_and_holds_the_file_phase`, `a_missing_ffprobe_or_ffmpeg_lets_the_disc_phase_run_on`. `a_makemkv_check_holds_the_disc_phase_token_until_its_listing_ends` and `a_hanging_self_test_listing_frees_the_disc_phase_token_at_the_limit` take `ffprobe` away and wait for a scan; they would now wait for ever, and take `ffmpeg` away instead, or `mkvmerge` where only the count of rows matters.
- DTS-ES needs no code: `ffprobe` gives "DTS-ES" with 7 channels when the rear channel is there and "DTS" with 6 when not, and `verify_rip` takes both. The comments at `dts_es_rear_channel` name both readers; a unit test holds both cases. This rests on FFmpeg's published source, no rip here shows 7 channels.
- In the report, the track names in `header.json` are names of the disc for `look.rs`, as those in `mkvmerge.json` are, and `small.rs` names the call.
- The problem report gets `<t>/header.json` whole in this task, or no stand-in job can be decided again from its report. Its table has the fields of `ffprobe-streams.json`'s, the seven `disposition` fields read (`attached_pic` too), `/format/duration` and `/chapters/*/id` as numbers. The statistics tags keep their names with empty values, as in `mkvmerge.json`'s table: `decide.json` holds the names, and a replay compares them. Language and name go as they do for `mkvmerge.json`; all else is out, `programs` and `stream_groups` by `UNREAD`.

- [ ] **Step 1: Failing tests:** `a_rip_is_checked_with_ffprobe` (a direct movie: `header.json` is there after Ripping, no `mkvmerge` run before the remux); `no_ffprobe_starts_no_disc`, `ffprobe_lost_before_the_rip_waits_without_ripping` and `a_job_waiting_for_ffprobe_scans_once_a_retry_finds_it` (today's three `mkvmerge` tests, for `ffprobe`). In `report.rs`, the tests that decide a job again from its report pass with `header.json` alone; in `values.rs` a header with a film's name in a chapter title and in `format.tags` loses both. In the changed tests the sentences read `ffprobe exited with code 1` and `the rip's header read failed` as before.
- [ ] **Step 2:** See them fail: `CARGO test -p fake-tools --test engine_disc_phase no_ffprobe`. Write the code. Run the named tests: PASS.
- [ ] **Step 3:** Push; the whole suite is green on Windows. Commit `feat(engine): ffprobe checks the rip`.

### Task 12a: The subtitle copy

**Files:** Modify `step10.rs` (`extract`, `extract_into`), `steps.rs` (ExtractSubtitleEvidence), `passes.rs` (`Runs::need`), `selftest.rs` (`needed_tools`); tests `engine_file_phase.rs`, `engine_failures.rs`, `engine_unsure.rs`, `engine_score.rs`, `engine_tv.rs`, `report.rs`, `common/mod.rs`, the unit tests of `passes.rs`; the report's row for the record.

**Consumes:** `evidence_args`, `copy_subtitles`, `copy_counts`.

- The record is `<key>/evidence-ffmpeg.txt`, and `EVIDENCE_OUTPUT` names it, in the sentence too. `extract` takes `ffmpeg: &Path` where it took `mkvmerge` and gives its `ceiling` to the copy; its sentences say `ffmpeg wrote no …`.
- Each listing `sub-<n>.packets.json` must hold as many packets as `copy_counts` of the copy's report says were written for track `n` (FM-R9), else `subtitle stream s:<n>: ffprobe listed <a> packets, ffmpeg wrote <b>`; a report that does not name the track is a failure as well.
- `Runs::need(Ffmpeg)` is true for the subtitle pass too. Today it is true for sound alone, and a job with only that pass due would start a program without a name. `need(Mkvmerge)` goes.
- `needed_tools` for Inspecting and Ejected: `ffprobe` and `ffmpeg`. A missing `ffmpeg` gives `ToolMissing { Ffmpeg }`.
- Tests that find the extraction by its `.mks` file look for `ffmpeg` with `pipe:1`. `engine_score.rs` and `engine_tv.rs` copy a good answer over a hanging one: `ffmpeg-files.json` in place of `mkvmerge.json`. `-extract-warn` is renamed `-extract-exit-1`, with `mkvmerge_exit_1_is_accepted_and_exit_2_fails_the_decision`, which becomes a failure for 1.

- [ ] **Step 1: Failing tests:** `only_the_subtitle_pass_finds_ffmpeg`; `exit_1_fails_the_subtitle_copy`; `subtitles_cut_short_decide_nothing` (the copy ends with 0 and `Read error`: DecisionFailed, or the wait for the share while staging does not answer; no reading of the half file); `a_listing_shorter_than_the_copy_decides_nothing` (`ffprobe` ends with 0, says nothing and lists one packet less than FFmpeg wrote: DecisionFailed).
- [ ] **Step 2:** See them fail, write the code, run the named tests: PASS. Push; green. Commit `feat(engine): FFmpeg copies the subtitles out`.

### Task 12b: The final copy, for films and extras

Needs the answer on VC-1 (Task 7, Step 3).

**Files:** Modify `crates/tools/src/track_copy.rs` (FM-R26), `steps.rs` (`remux`, `run_remux`, `remux_extra`, `mkvmerge_for_extras`, `file_extra`, `ExtrasWork`), `selftest.rs` (`needed_tools`); tests `layer2.rs`, `engine_file_phase.rs`, `engine_failures.rs`, `engine_restart.rs`, `engine_refile.rs`, `engine_unsure.rs`, `engine_copy.rs`, `engine_app.rs`, `engine_extras.rs`, `engine_pace.rs`, `engine_review.rs`, `engine_tv.rs`, `engine_tv_sheet.rs`, `whole_job.rs`, `report.rs`, `common/mod.rs`; the report's row for the record.

**Consumes:** `final_args`, `copy_final`, `COPY_STALLED`, `staged_header`. **Produces:** `fn read_header(&self, key: &str)`, which reads the rip's header into `<key>/header.json` when it is not there; `fn tool_for_extras(work, tool)` in place of `mkvmerge_for_extras`, one cell for each tool, with the sentence `<tool> was not found`.

- The record is `<key>/remux-ffmpeg.txt`, for an extra as for the film: `run_remux` serves both.
- FM-R26 in `final_args`: `-bsf:v:<n>` for each picture track that is not VC-1; no picture track, no filter. An `Err` still when the header does not name a picture track of the layout. `layer2.rs` copies a made-up title with two picture tracks and one with sound alone.
- FM-R28: `remux` calls `read_header` before `staged_report`, `file_extra` before `extra_layout`. A header that cannot be read is classed as the copy's failure is (`share_or_unknown`; for an extra `extra_failed`).
- FM-R31: `check_cancel` (in the extras `not_stopped`) after the header read and after the copy, before the error is judged.
- `needed_tools` for Remuxing and Decided: `mkvmerge`, `ffprobe` and `ffmpeg`. Verified needs none, as today: a tool that the extras miss leaves them out and holds nothing.
- The space check stays: the finished file may be up to 32 MB larger than `mkvmerge`'s, and `write_bytes_needed` adds 5 % to the rip's size. A small extra on a nearly full disk can fail in the copy and is then left out; the notes say so.

Tests that find, hold or count a remux by `--gui-mode` or `--track-order` (`ident_follows_the_next_remux`, `remux_subtitle_tracks`, `remuxes_of`, in `engine_extras.rs` `first_remux` and `hang_the_first_remux`, by hand in others, `engine_pace.rs`' file name) use `pipe:1` with `.partial`. A test that asserts that *no* remux ran must ask for `ffmpeg`, or it passes without checking anything. The job `no-remux` in `report.rs` lacks another tool's version now.

- [ ] **Step 1: Failing tests:** `the_remux_is_ffmpegs` (the run's arguments equal `final_args`, `-y` among them); `an_extra_is_copied_by_ffmpeg`; `a_held_job_of_an_older_engine_is_filed` (held with `mkvmerge.json` only, whose chapter count is one above `ffprobe`'s; approved; Filed, no second rip); `an_old_job_s_extra_is_not_filed_twice` (its `mkvmerge.json` says "AC-3 Dolby Surround EX", its twin is in the library); `exit_1_fails_the_copy`; `an_extra_whose_copy_fails_is_left_out`; `a_copy_that_stands_still_waits_for_the_share` (progress blocks without growth, the library root not answering: the wait, and the sentence after `COPY_STALLED`); in `track_copy.rs` two kinds of picture, VC-1 beside H.264, and no picture.
- [ ] **Step 2:** See them fail, write the code, run the named files: PASS. Push; green. Commit `feat(engine): FFmpeg makes the finished files`.

### Task 13a: No film is filed that differs from the rip

**Files:** Modify `steps.rs` (`verify_partial`), `selftest.rs` (`needed_tools`: Remuxing and Decided need `ffprobe` and `ffmpeg`); create `corpus/scenarios/movie-direct-copy-differs/`; tests `engine_file_phase.rs`, `engine_failures.rs`, `engine_restart.rs`, `engine_review.rs`, `engine_library_folders.rs`, `whole_job.rs`, `report.rs`, `copy_scenarios.rs`, `common/mod.rs`; the report's rows for `<t>/partial-header.json` (the table of `header.json`), `<t>/copy-check.json` (goes in), and `<t>/piece-<n>-rip`, `<t>/piece-<n>-file` (never there themselves, but their exit files need the row; a row with `*` in its name lets no exit file in).

**Consumes:** `header`, `copy_counts`, `count_differences`, `picture_seconds`, `pieces`, `read_piece`, `piece_differences`. **Produces:** `fn check_copy(…)` in `steps.rs`, for one copied title: the counts, the pieces and `copy-check.json`. It answers with a difference, a failed read and the root it belongs to, or a cancel; its caller makes a failure or a left-out extra of it. A sentence about a failed read of the rip says "the rip", not its file name, which may hold the disc's name.

For each main title (`plan.main_titles()`): the header into `<key>/partial-header.json` and `verify_final` as today; then the counts, from `<key>/remux-ffmpeg.txt.stderr`; then the pieces, each read from the rip and from the finished file, one after the other (`<key>/piece-<n>-rip` and `<key>/piece-<n>-file`, of which only `.stderr` and `.exit.json` exist); then `<key>/copy-check.json`: `{"tracks":[{"rip":0,"file":0,"packets":4,"bytes":4000}],"pieces":3,"differences":[]}`. The first step that finds a difference ends the check. The pairs come from the layout and the staged report. Progress goes on under the title's key, a sixth for each read. The rip is read here for the first time in this step, so a missing rip and the staging root are among its failures: a failed read of the rip is classed by the staging root, of the finished file by the library root, a difference by both (`share_or_unknown`). A difference gives `FileVerifyFailed { Unknown }` with `the finished file differs from the rip: ` and the sentences joined by `; `. A header without MakeMKV's numbers gives a line in job.log (FM-R16). A restart or a lost share returns to Remuxing, which deletes the partial file and copies again, as today. Stops and cancels: FM-R31.

Tests that find today's check by `-J` and `.partial` use `stream_disposition` and `.partial`; one that is missed hangs or passes without checking anything. In `movie-direct-copy-differs`, `["-show_data_hash", ".partial"]` stands before `["-show_data_hash"]`: the first piece read from the finished file gets the differing list and ends the check, every one after Retry the equal one, the rip always the equal one. `no_run_fits_two_answers` names this scenario as its one exception.

- [ ] **Step 1: Failing tests:** `no_mkvmerge_runs_in_a_whole_job` (a job without extras); `a_file_that_differs_is_not_filed` (a packet of the `.partial` listing has another hash: Failed, the sentence, no file in the library, the rip there; after Retry with an equal listing: Filed); `a_copy_with_a_packet_too_few_is_not_filed` (the report says one packet fewer than MakeMKV's number); `a_copy_without_a_report_is_not_filed`; `a_hole_in_a_rip_without_makemkvs_numbers_is_a_failed_read`; `an_empty_listing_is_no_pass`; `a_listing_cut_short_waits_for_the_share` (once for each root: exit 0, `Read error`, the root not answering; and while it answers: Failed with the read's sentence, not a difference's); `a_restart_in_the_check_copies_again`; `a_forced_stop_in_the_check_copies_again`; `a_cancel_ends_the_check`; `the_check_keeps_no_listing` (no `piece-1-rip` file, and no line of it in what a connected client gets). `whole_job.rs`: the new files are in the list of a finished job.
- [ ] **Step 2:** See them fail, write the code, run: PASS.
- [ ] **Step 3:** Push; green. Commit `feat(engine): every film is checked against its rip before it is filed`.

### Task 13b: Nor an extra

**Files:** Modify `steps.rs` (`remux_extra`, `found_at`, `run_ident`, `ended_by_itself`), `crates/tools/src/ffprobe.rs` (`header`), `crates/tools/src/copy_check/pieces.rs` (FM-R33); tests `engine_extras.rs`, `engine_library_folders.rs`, `mkvmerge_ffprobe_driver.rs`, `whole_job.rs`, `report.rs`; the report's row for `<t>/found-header.json` (out, as `found-mkvmerge.json`).

**Consumes:** `check_copy`. **Produces:** FM-R27 in `ffprobe::header`: `enum HeaderError { Unreadable(String), NotRead(String) }`.

- `remux_extra` reads the partial file's header with `ffprobe` into `<key>/partial-header.json` and calls `check_copy`. A difference leaves the extra out with its sentence, never `FileVerifyFailed`; a lost root is `Lost`; `not_stopped` stands after the header and each piece.
- FM-R33: an extra without pictures is read whole, in `read_piece` and in `check_copy`.
- `found_at` reads a library file into `<key>/found-header.json`. `Unreadable`: the extra takes the next name. `NotRead`: it is left out, with a sentence. `ended_by_itself` and `run_ident` go.

- [ ] **Step 1: Failing tests:** `an_extra_that_differs_is_left_out_and_the_film_stays`; `a_cancel_in_an_extra_s_check_leaves_it_out`; `no_mkvmerge_runs_in_a_job_with_extras`; `an_extra_of_sound_alone_is_checked_and_filed`, and in `pieces.rs` a listing without pictures that is good, one that is empty and one whose sound differs; in the driver's tests: code 1 with an error line is `Unreadable`; code 1 without one, a run ended at its limit, a cancel and code 0 with `Read error` are `NotRead`. Changed: `an_extra_never_replaces_a_file_it_finds` and the test beside it on a file that was not read in time, and the count of looks into the library.
- [ ] **Step 2:** See them fail, write the code, run: PASS. Push; green. Commit `feat(engine): every extra is checked against its rip`.

### Task 14: `mkvmerge` leaves the engine

**Files:** Delete `crates/tools/src/mkvmerge.rs`; modify `core/src/{job,settings,toolver}.rs`, `tools/src/{lib,lookup}.rs`, `engine/src/{selftest,steps,step10}.rs`, `platform/src/win/host.rs`, `core/src/check_text.rs` (from krcm0209/lazymkv#128), `packaging/release/smoke.ps1` (the self-test's expected rows, or the release's dry run fails on this pull request), `crates/app-model/src/checks.rs` and `status/tests.rs`, `engine/src/pace.rs`, `platform/src/{fakes,win/job}.rs`, `core/src/report/small.rs`, `docs/privacy.md` (what it says lazymkv runs), `layer2.rs`, the tests that still name it, the old answers under `corpus/scenarios/`.

- `Tool::ALL` has four; `#[serde(alias = "mkvmerge")]` stands on `Ffprobe`, and `from_str` does not know the old word.
- `ToolPaths` is read through a struct with the old field (`#[serde(from = "…")]`, `default` and `deny_unknown_fields` on that struct), so a wrong key is still refused.
- `tool_found` gives `ToolFound { Ffprobe }` for a file-phase return.
- The self-test's list is `makemkvcon, ffprobe, ffmpeg, java`, then the folders.
- `CHECK_ROWS` in `check_text.rs` has 17 rows.
- `layer2.rs` loses its three `mkvmerge` tests; `ffmpeg.yml` expects three fewer than before this task. `both_answers_say_the_same` goes with the old answers.
- The stand-in's own tests use `mkvmerge` as their example (`replay.rs`, `ocr_driver.rs`, `tools_record.rs`, `ffmpeg_driver.rs`); they take another tool. `mkvmerge_ffprobe_driver.rs` becomes `ffprobe_driver.rs`.
- The small report's version key `mkvmerge` stays for old jobs; its setting goes.

- [ ] **Step 1: Failing tests:** `an_old_settings_file_with_mkvmerge_loads_and_is_written_without_it` (null, and a path); `a_journal_line_that_names_mkvmerge_reads_as_ffprobe`; in `engine_ipc.rs` the self-test's names; in `engine_failures.rs` each tool's version run, now two tools.
- [ ] **Step 2:** See them fail, write the code. `grep -rni mkvmerge crates corpus/scenarios` afterwards gives only: `MkvmergeIdent` and `mkvmerge_names`, the reading of old jobs, the alias and the old settings field, the environment variables of `security.rs`, the report's rows for old jobs, `lazymkv-dev`'s recorded evidence, and phase 0's names in doc comments. Every other hit is changed or explained in the notes.
- [ ] **Step 3:** Rename `MkvmergeIdent` to `FileHeader` and `mkvmerge_names` to `file_codec_names`, in a commit of its own with nothing else in it.
- [ ] **Step 4:** Push; green, the release's dry run too. Commit `feat: lazymkv no longer runs mkvmerge`.

### Task 15: The failed copy in the problem report

**Files:** Modify `crates/core/src/report/{full,lines,values}.rs`, `crates/fake-tools/tests/report.rs`, `docs/phase5/problem-report.md`.

The files' own rows came with Tasks 11 to 13. This task sets what FFmpeg says when a copy fails:

- `<t>/remux-ffmpeg.txt.stderr` is the failed remux's part, kept when `<t>/remux-ffmpeg.txt.exit.json` holds a code other than 0 or none. Its row stands before `*.stderr`, since the first row that fits counts. For `mkvmerge`'s file 1 stays a good code. Of the file go in the last 20 lines marked as errors or warnings, not the last 20 lines, which can be FFmpeg's report alone. `<t>/remux-ffmpeg.txt` stays out as "how far a copy got"; `<t>/evidence-ffmpeg.txt*` stays out with the subtitles; `<t>/piece-*.stderr` stays out.
- A line of FFmpeg's goes in only in its own form, `[error] …`, `[warning] …`, `[fatal] …`, with or without `[<part> @ 0x…] ` before it, through `sentence`. `[info] …` and `[verbose] …` lines are left out and not counted as unknown, but for the report's lines of FM-R16, which hold numbers only and go in.
- The rows for `mkvmerge`'s files stay.

- [ ] **Step 1: Failing tests:** in `lines.rs` a warning line kept, a path in it cut, a line of any other form counted as unknown; in `report.rs` the failed remux's part.
- [ ] **Step 2:** Write, run `CARGO test -p lazymkv-core report` and `CARGO test -p fake-tools --test report`: PASS. Commit `feat: the problem report knows FFmpeg's words`.
- [ ] **Step 3:** Write the notes. A review of the whole branch (Opus) against this plan and the report. Then ask for the merge.

# Pull request 3: `mkvmerge` leaves the release

A new branch from a main that holds pull request 2.

### Task 16: The tests' machines

**Files:** Modify `.github/workflows/{ci,ffmpeg}.yml`.

- [ ] **Step 1:** Take out MKVToolNix's part of the three installs in `ci.yml` (FFmpeg's stays), `LAZYMKV_TEST_MKVMERGE`, the smoke step "Fetch mkvmerge ..." of `ffmpeg.yml`, both steps "Use main's kept downloads" that then have nothing to do (`ci.yml`'s on Windows, `ffmpeg.yml`'s in the smoke job), and `archive.ps1` from the paths that start `ffmpeg.yml`. The comments of the headers and steps say what is so now; the runner's pin to `ubuntu-24.04` stays, with FFmpeg's package as its reason. `Get-Pinned` stays, `ci.yml` fetches FFmpeg with it.
- [ ] **Step 2:** `grep -ni "mkvtoolnix\|mkvmerge" .github/workflows/ci.yml .github/workflows/ffmpeg.yml` gives nothing; `actionlint` passes. Push: green on both systems, layer 2 with 16 passed. Commit `ci: no MKVToolNix`.

### Task 17: The package

**Files:** Modify `packaging/tools.json`, `packaging/release/{assemble,archive,smoke,tree}.ps1`, `{gate,gate-selftest}.sh`, `fixtures/*.json`, `packaging/{ffmpeg,menu-runtime}/inputs-digest.sh` (comments), `.github/workflows/release.yml`, `.github/actions/kept-downloads/action.yml`, `scripts/engine-task.ps1` (its own list of the tree's files), `crates/fake-tools/tests/scripts.rs`, `crates/ctl/src/tests.rs` (a comment).

krcm0209/lazymkv#157 puts the desktop app into the release and changes six of these files. Main is merged into the branch after it, before this task is pushed.

*Note of 2026-12-31:* krcm0209/lazymkv#167, the installer, reached `main` before this pull request. `scripts/engine-task.ps1` is deleted there, with its list of files and the tests of it, and a release has one attachment more, the Setup file: ten and `SHA256SUMS`.

- [ ] **Step 1: Failing tests** in `scripts.rs`: the tree's list has no `resources\mkvmerge.exe` and no `licenses\mkvtoolnix-COPYING.txt`, 34 files in place of 36 (without krcm0209/lazymkv#157: 29 in place of 31), and `engine-task.ps1`'s list 13 in place of 14 (12 in place of 13); the manifest has no `mkvtoolnix` key; the test of MR4-E6 (the lock on `library_sources`) goes with its rule.
- [ ] **Step 2:** Take out: the `mkvtoolnix` block of the manifest and of each fixture; the fixture `no-library-sources.json`, `library_sources_listed` and the cases about it in the gate's self-test; `Get-Mkvmerge`, `Select-TopEntry` and `Get-ArchiveEntries` in `archive.ps1`; in `assemble.ps1` the check MR4-E6, the COPYING file with what only it used, and the source asset with its line in `SOURCES.txt`; the name in `smoke.ps1`'s list of access rights; `resources\mkvmerge.exe` in `engine-task.ps1`; `.mkvtoolnix.library_sources` in the action `kept-downloads`. The counts in comments and checks follow.
- [ ] **Step 3:** On the Mac: `gate-selftest.sh` prints `67 passed`, `notes-selftest.sh` and the action's own self-test pass, `gate.sh status` says three times `verified`. `grep -rni "mkvtoolnix\|mkvmerge" .github packaging scripts/engine-task.ps1` gives nothing. Push: the release workflow's dry run ends green, its zip is about 10.6 MB smaller, and it has nine assets and `SHA256SUMS`, none of MKVToolNix. Commit `build: the release holds no MKVToolNix`.

### Task 18: The documents

**Files:** Modify `README.md`, `CONTRIBUTING.md`, `docs/ci.md`, `docs/privacy.md`, `corpus/README.md`, `docs/phase2/engine.md`, `docs/phase5/what-to-keep.md`, `docs/phase5/app-engine.md`, the two design specs (`2026-10-04-lazymkv-design.md`, `2026-10-21-phase-2-engine-design.md`: every place that says what is so now, not parts 5 and 11 alone), the report, the notes. After krcm0209/lazymkv#157, which changes six of them.

- [ ] **Step 1:** Each place that says what lazymkv does *now* says FFmpeg. In the specs an amendment is marked as such with its date; the owner's answer of 2026-12-27 on the libraries' sources gets the line that it is no longer needed. The older spec's two sentences that the chapter count is exact (the rip's check) get FM-R5's rule. Rulings and notes of finished work keep their words. `CHANGELOG.md` is left alone: only the pull request that raises the version writes it.
- [ ] **Step 2:** `grep -rni "mkvmerge\|mkvtoolnix" README.md CONTRIBUTING.md docs/privacy.md docs/ci.md corpus/README.md` gives only what is said about old jobs. Commit `docs: FFmpeg does mkvmerge's work`.

### Task 19: One disc, start to finish

Needs the owner's yes by name: the package on the mini PC, one disc, and the engine's restart.

*Note of 2026-12-31:* step 1 was done with the package of `3ca60afc`, before the installer came in and `scripts/engine-task.ps1` went. A later package is installed with its Setup file.

- [x] **Step 1:** Install the dry run's package as the last one was installed, with the `engine-task.ps1` of the same commit: an older one refuses a package without `resources\mkvmerge.exe` (stop the engine first; `ffmpeg.exe` and `ffprobe.exe` must be the new ones). `lazymkvctl selftest`: every line good, no `mkvmerge` line.
- [x] **Step 2:** One disc of the owner's choice goes through by itself and is filed. Note the times of the copy and of the check. The owner plays the file. (2026-12-31: filed without a question, copy 45 minutes, check 56 seconds; the notes have the rest. The owner's look is written in the pull request.)
- [ ] **Step 3:** A review of the whole branch. Ask for the merge. After it: tell the session of krcm0209/lazymkv#116 that it is not needed, and ask the owner whether to close it.

## Coverage of the report's five conditions

| Condition | Where |
|---|---|
| 1. The same packets and times for every kind lazymkv meets | Tasks 6, 7; for kinds never seen, the check of Tasks 13a and 13b on every file; VC-1 is question 5 |
| 2. Nothing that matters missing from the header | Tasks 2, 6; FM-R2 adds the language form |
| 3. The files play in the owner's players | Task 7, Step 5; Task 19 |
| 4. Every finished file compared before it is filed | Tasks 5, 13a, 13b: the quick check, by the owner's choice of 2026-12-29 |
| 5. Our own FFmpeg does what the trial's did | Tasks 1, 6, 7 |

## Not in this plan

Reading the finished file for damage in the rip itself (both programs pass it on in silence, as today); packing subtitles to save the 2 to 32 MB; the full comparison of every file, and a setting to switch the check off; a check that goes on where a restart ended it; the patch for VC-1, unless Task 7 asks for it; the report's option B.
