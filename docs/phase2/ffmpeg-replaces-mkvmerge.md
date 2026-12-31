# FFmpeg in mkvmerge's place: notes

These notes belong to the plan [2026-12-28-ffmpeg-replaces-mkvmerge.md](../superpowers/plans/2026-12-28-ffmpeg-replaces-mkvmerge.md) and to the report [avoiding-the-library-sources.md](avoiding-the-library-sources.md). They hold what was decided while building (FM-E1 onwards; the plan's own rulings are FM-R1 to FM-R36, of which FM-R32 is withdrawn), the proof on real rips, and what the new way does not do. None of the rulings FM-E was put to the owner by itself; each says what it costs if it is wrong.

## The first pull request: FFmpeg can do it

`mkvmerge` still does all the work after this pull request. New are the two parts of the FFmpeg build (`setts` and the `pipe` protocol), the header read with `ffprobe`, the copy with FFmpeg for the final file and for the subtitle file, the quick check, and `lazymkv-dev copy-proof`, which runs exactly this code on one rip and prints numbers only.

### The proof on real rips

The proof ran on the mini PC on 2026-12-29 and 2026-12-30, with the two programs that ship (built by CI, their hashes equal to `ffmpeg.built` in `packaging/tools.json`). Everything that was measured passed, and the owner found nothing wrong in the three finished films.

**The build itself.** `ffmpeg-check.ps1` (part 11.3 of the design) found it equal to phase 0's results in every part that decides: the level series, the sound hashes, the proxy's packets, the six rows of packet listings, and the output of `golden check` and `retune` before and after. As with the build before it, 13 keys of the picture track differ in the listing, since the build has no decoder for pictures; nothing reads them.

**The counts, over every rip on the staging share.** 49 rips were there. 41 were read; the other eight have exactly the size of one that was read, and were left out as second copies. `lazymkv-dev copy-proof --reads` did the real copy into the null device for 38 of them, and the three below were copied whole.

| | |
|---|---|
| Rips | 41 (2 DVDs, 11 in HD, 28 in 4K), 1519 GiB |
| Tracks | 640, with 178 million packets |
| Tracks whose packets equal the number in the rip's header | 640 |
| Tracks whose bytes equal the number in the rip's header | 640 |
| Rips FFmpeg refused (`Non-monotonic DTS`) | 0 |
| Rips with one of the texts of FM-R9 or FM-R17 | 0 |

MakeMKV wrote these numbers for 635 of the tracks; the other five are in one file that `mkvmerge` had made, with `mkvmerge`'s numbers. By kind: 353 PGS, 147 AC-3, 44 DTS, 28 HEVC, 24 DTS-HD Master Audio, 18 TrueHD (all with Atmos), 11 H.264, 7 VobSub, 4 E-AC-3, 2 MPEG-2, 1 PCM, 1 SubRip. The bytes hold for every kind of picture, sound and picture subtitle seen, so none of these is left out of that comparison. They hold for the one text track too, but text stays left out: on an earlier rip MakeMKV's bytes for it were too high (FM-R16). The two kinds of warning FFmpeg gave are harmless: a PGS track without a stated size, and a guess that one sound channel is mono. At `level+verbose` it wrote between 190 and 1667 lines for one rip; the number grows with the tracks.

**Three whole copies,** one of each kind, made by `copy-proof` and then compared with the rip packet by packet by the trial's script, which shares no code with lazymkv:

| Rip | Size | Tracks | The copy | The quick check's three pieces |
|---|---|---|---|---|
| DVD | 3.57 GiB | 13 | 4.5 min | 10 s |
| HD, DTS-HD Master Audio | 4.94 GiB | 6 | 4.2 min | 26 s |
| 4K, Dolby Vision and TrueHD Atmos | 29.23 GiB | 7 | 22.2 min | 53 s |

All 26 tracks have the same packets with the same times, 7.6 million in all; so do the chapters, the container's title and the marks that were asked for. Three jumps into each film land on the same picture. For TrueHD the rip states no time of their own for 968,235 packets; in the copy they lie at most 0.5 ms off the line between their neighbours. `mkvmerge` took 18.5 minutes for the 4K rip, before any of the file was in memory, so FFmpeg needs about 1.2 times as long. That is one film, and FFmpeg read it second, so the true figure may be a little higher.

What differs in the headers, and why it is left so:

- A PGS track's length is 9 to 18 ms longer, and on two of the three films the film's too; it is the last subtitle's length.
- The DTS and TrueHD tracks no longer state the length of one packet, and AC-3 and DTS state 32 bits for a sample. Players take both from the sound itself.
- The index for jumping has another number of entries for 15 of the 26 tracks. The jumps land on the same pictures.
- One reserved bit of the HEVC set-up data is 0 in place of 1.
- The DVD's picture shape is written as the ratio 4:3 in place of 640x480. The owner's player shows it as 4:3.

**The look.** The owner played the three copies from a folder on the staging share. The DVD's was played on 2026-12-29: its picture is 4:3. The other two were played on 2026-12-30 in VLC on a Mac, and both play fine. VLC shows neither Dolby Vision nor Atmos, so nobody has yet seen those two come on in a player; that the copy has them is known from the marks and the packets, which are equal to the rip's.

**VC-1, on 2026-12-30.** A Blu-ray of the owner's with VC-1 pictures was ripped by lazymkv: the film and eight extras. MakeMKV stores the times of all nine in decoding order, FM-R12's good case: more than half of the pictures looked at are of the kind that is shown before one stored ahead of it, and no stored time is at or before the one ahead of it. The film (19.50 GiB, 31 tracks, 27 chapters) and the smallest extra (0.11 GiB, 30 tracks) were copied and compared as above: all 61 tracks have the same packets with the same times, and the three jumps into each land on the same picture. The film's copy took 21 minutes, its quick check 45 s. The copy is 55 MB, 0.26 %, bigger than the rip. The bitmap header in the VC-1 track's set-up data says 0 pixels per metre in place of 1, a field no player uses for a film. FFmpeg needs no patch for VC-1.

**Never seen in a rip:** FLAC, AAC, MP2 and DTS-HD High Resolution.

### What is not checked, and what cannot be filed

- Damage in the middle of a film that leaves every count, size and message as it should be is not seen (question 1 of the plan). `mkvmerge` did not see it either.
- Two sound tracks that change places, with equal counts and equal packets in all three pieces, cannot be told apart.
- A hole in the rip that FFmpeg passes over is seen by MakeMKV's numbers. When the rip has none for a track, only FFmpeg's line `invalid as first byte of an EBML number` says so; the second pull request makes that line a failed read.
- The picture's set-up data is compared by `copy-proof`, not by the engine.
- A dropped track of the rip that begins 50 to 60 seconds before every kept one leaves the first piece without a packet to compare, and the film is not filed. No such disc has been seen.
- FFmpeg refuses a film in which one sound or subtitle packet lies before the one ahead of it in time, or in which pictures are more than 500 ms out of order (FM-E16).
- FFmpeg's file is a little larger than the rip. The most seen is 55 MB, 0.26 %, for the VC-1 film above. The space check asks for the rip's size and 5 % more, which is enough for a film. A small extra on a nearly full disk can still run out of room in its copy: it is then left out with a note, and the film stays filed.

### Rulings

- **FM-E1. Text subtitles have their names too.** The table of codec names got rows for `hdmv_text_subtitle`, `ass`, `ssa` and `webvtt`, since FM-R1 promises that the subtitle index stays as it is. *Cost if wrong:* none seen.
- **FM-E2. Six helpers of `lazymkv-tools` are public** (`Keep`, `run_kept`, `Moving`, `run_while_moving`, `cut_short`, `mark_and_text`), since their tests, and `copy-proof` for the last one, live in other crates. The third pull request makes them narrower where it can. *Cost:* six more names.
- **FM-E3. A header read asks `cut_short` as well.** A header cut short by the share would make a good rip look bad, and it would be ripped again.
- **FM-E4. Only lines marked as errors count as a read that stopped early.** At `level+verbose` FFmpeg also prints the tracks' names. *Cost if wrong:* a text printed at a lower level is missed; all three texts are printed as errors.
- **FM-E5. A track name with a line break that holds one of these texts would refuse a good copy.** Left as it is: no disc is expected to have one. *Cost:* such a film waits for a person.
- **FM-E6. A listing of `ffprobe`'s is counted.** `ffprobe` names one kind of read error only and stops without a word at every other. So the packets of the first and the middle piece have to reach past the part that is compared; in the last piece, and in a short film, a silent stop shows as a difference. (Since FM-R34, 2026-12-30, a file that is compared whole is held against FFmpeg's counts, so in a short film a silent stop is a read that failed.) The second pull request compares each subtitle listing with the number of packets FFmpeg says it wrote. *Cost:* a header cut short without a word can still make a good rip look bad; it is ripped or checked again, and nothing wrong is filed.
- **FM-E7. A header without MakeMKV's numbers is no failure.** One of two proofs is lost: FFmpeg's own read of the whole rip still names a read error, and what it does not name is under "What is not checked" above. The second pull request writes a line about it into the job's log. `copy-proof` is stricter: there a track without the numbers fails the proof.
- **FM-E8. The reason found in FFmpeg's lines stands behind the exit code:** `ffmpeg exited with code 234 (Non-monotonic DTS)`.
- **FM-E9. Replaced by FM-R26.** Here one VC-1 track left the filter out for every picture track, and a layout without a picture track was refused. A film has at most one other picture track, Dolby Vision's, but an extra is kept with all its tracks: it can hold two kinds of picture, or sound alone, and `mkvmerge` filed such an extra. So since the second pull request each picture track that is not VC-1 has a filter of its own (`-bsf:v:<n>`), and a layout without pictures is copied without one. A picture track that the rip's header does not name is still refused.
- **FM-E10. `-copyinkf` joined the arguments.** Without it FFmpeg leaves out a track's packets before the first one marked as a place to start from, and says nothing.
- **FM-E11. The middle piece ends at a fixed time,** so the place where a jump lands does not shorten it.
- **FM-E12. FFmpeg's read and written bytes are compared for text too;** only MakeMKV's bytes are left out there.
- **FM-E13. The last packet of any listed track says how far a read got,** also of a track that is not kept. A still picture that stands for ten seconds and more would otherwise refuse a good film each time. *Cost:* a read that stops without a word between two tracks' last packets shows as a difference, not as a failed read.
- **FM-E14. That the check can fail is a test of its own,** not a commit that is taken back: `the_check_sees_what_changed` makes the copy without the filter and with other faults, and expects each to be named. It runs in the smoke job with the programs that ship.
- **FM-E15. The proof has a command, `lazymkv-dev copy-proof`.** So the proof runs the code that ships and can be repeated for each later FFmpeg build. `--reads` is the same copy into the null device: it finds what the real copy would refuse and writes no file. *Cost:* about 660 lines of developer code, most of them the rules for what it may delete and print, and about 850 lines of tests.
- **FM-E16. `-xerror` stays, although one step back in time makes a film impossible to file.** Without it FFmpeg moves the packet's time and says nothing. None of the 41 rips above has such a packet. If one ever comes, the way out to try is the `setts` filter for sound and subtitles too, with `max(PREV_OUTDTS, PTS-500)` and no `+1`. *Cost if wrong:* such a film waits for a person until then.
- **FM-E17. The subtitle copy reports no progress.** FFmpeg's count says nothing while few subtitles are found. *Cost:* the bar stands still for that step.
- **FM-E18. The last piece is read with an end, a day later (`7141%+86400`).** With none (`7141%`), `ffprobe` now and then listed no packet at all and still ended with 0, without a word. It failed two test runs on GitHub's Windows on 2026-12-30, and 3 of about 1,100 reads on a real Windows PC. The cause is in FFmpeg 9.0.2 and 8.1.2: `parse_read_intervals` in `ffprobe.c` does not clear the memory it keeps an interval in, and an interval without an end leaves three fields of it unset, which `read_interval_packets` then reads. With that memory filled on purpose, `2%` lists 0 of 23,107 packets every time and `2%+86400` lists them all.

## The second pull request: FFmpeg does it

FFmpeg makes the final file and the subtitle file, and `ffprobe` reads the headers of the rip and of the new file. No job runs `mkvmerge`.

### The check of a finished film

No film is filed without it. It has three steps, and the first step that finds something wrong is the last.

1. The header of the new file is read into `partial-header.json` and held against what was decided.
2. The counts. FFmpeg's report of the copy says how many packets and bytes it read and wrote of each track. The two must be equal, and equal to the numbers MakeMKV put into the rip's header. MakeMKV's bytes are not compared for text subtitles.
3. The pieces. Three pieces of a minute, at the start, in the middle and at the end, are listed from the rip and from the new file and compared packet by packet. A film shorter than 240 seconds, and a title without pictures, is compared whole (FM-R33). A file that is compared whole must also list as many packets as FFmpeg read or wrote (FM-R34).

What comes of a fault:

- **The header is not as decided** (step 1). The user reads only what does not match, such as `chapters: expected 12, file 0`. An extra is left out with `the partial file's verification failed: ...`. No share is asked, so the job fails and does not wait.
- **A difference** (steps 2 and 3). The user reads `the finished file differs from the rip: ...`, with the track and what differs. Nothing is filed and the rip stays. lazymkv does not try a second time by itself: Retry deletes the new file and copies again. When a share does not answer at that moment, the job waits for the share instead.
- **The rip lacks a part** (step 2, FM-R35). FFmpeg wrote what it read, and only MakeMKV's number is another one. This is told as the rip's fault; see "A hole in the rip" below. When the new file differs from the rip as well, that is the fault told, with all the sentences.
- **The rip cannot be read, or the new file cannot.** The sentence says which of the two, and no difference is claimed. The job fails, or waits when that file's share does not answer.
- **A cancel** ends the check and blames nobody. A stop that waits lets the check end (FM-R31). After a forced stop or a restart the film is copied again.

`copy-check.json` in the title's folder holds, for each track, its number in both files and what FFmpeg wrote of it, how many pieces were compared, and the differences. It is written when the check passes and when step 2 or 3 finds a difference or a rip that lacks a part. It is not written when the header is not as decided, when a read fails, when a hole is known by FFmpeg's line alone, or when the check is stopped. When it cannot be written, job.log says so and the film goes on. The listings of the pieces are not kept.

A rip can lack MakeMKV's numbers. Then job.log says how many tracks lack them, and their packets are compared only between what FFmpeg read and what it wrote.

### A hole in the rip

FFmpeg passes over a damaged place, ends with exit code 0, and reads and writes fewer packets. With MakeMKV's numbers in the header, which is the normal case, the counts show it. The new file holds what could be read, so the user reads `the rip lacks a part of track 1 (video): MakeMKV wrote 240 packets, ffmpeg could read 121` (FM-R35). When FFmpeg read more than MakeMKV says, the sentence gives the two numbers alone. For a film it goes on: Retry copies the same rip once more, and if the numbers stay the same, the disc has to be ripped again. One Retry is worth it, since the share can have cut the read short. When the staging share does not answer at that moment, the job waits for it. An extra is left out with the first sentence.

For a track without the numbers only FFmpeg's line `invalid as first byte of an EBML number` shows it, and that line then fails the film. The line names no track. So one kept track without the numbers is enough for it to fail the film, also when the counts of all the others agree with MakeMKV's. That is the safe side, and rare. The user reads that FFmpeg could not read a part of the rip and that the disc has to be ripped again. Retry copies the same rip and fails the same way; Rip again, with the disc, is the way out.

### Subtitle tracks without a packet

A subtitle track that looks empty is either empty from the start or one that the rip has lost. One lost packet can be enough for that: a forced track can hold one picture and the packet that clears it (some recorded tracks hold just that), and without the picture it looks empty. MakeMKV's number in the header tells the two apart, for each track by itself (FM-R36):

- **FFmpeg read fewer packets than MakeMKV wrote:** the rip has lost the track or a part of it, also when the title's other tracks are whole. The title fails in step 10, before anything is listed or decided, and nothing is filed. The user reads `the rip lacks subtitle stream s:0: MakeMKV wrote 1200 packets, ffmpeg could read 0`, or `a part of subtitle stream s:0` when some packets were read, with every such track in the one sentence, and then the same words about Retry as for a film ("A hole in the rip" above). Retry copies the subtitles from the same rip again. When the staging share does not answer at that moment, the job waits for it.
- **FFmpeg read as many or more, or the header has no number:** the title goes on, and a track without a packet is an empty one.

In the proof on the real rips the two numbers were equal on all 640 tracks, 361 of them subtitles, so a whole rip is not expected to fail this way.

The numbers are held against each other when the subtitles are copied out. A title whose measuring is complete already, also by an older engine, goes on with the listings that it has.

When no subtitle track of a title has a packet and none is lost, FFmpeg writes a subtitle file without a block, which `ffprobe` refuses. So where FFmpeg's report says of every one of these tracks that no packet was read and none written, and no line of it tells of a damaged place, lazymkv writes empty listings and does not run `ffprobe`. The title goes on as one that has an empty track beside a full one. In every other case `ffprobe` is run, and when it refuses the file, the title fails.

### Extras

Extras are copied and checked by the same code as the film, after the film is filed (FM-R25). A difference, a read that fails or a missing tool leaves the extra out with a note, and the film stays filed. An extra that already has a file in the library keeps it. A lost share makes the job wait, and the extra is made and checked again.

- Before an extra takes a place in the library, a file that is in the way is looked at with `ffprobe`. When `ffprobe` ended by itself and said what is wrong, the file cannot be read and the extra takes the next name. When the read did not come to its end, the extra is left out (FM-R27). **The cost:** a passing read error that ends `ffprobe` this way can put a second file beside the first.
- An extra of an older job needs `ffprobe` and its rip, to read the rip's header anew (FM-R28), also when its file already stands in its place. Without them it is noted as left out, and the file stays.
- An extra of sound alone is compared whole, however long it is, and both listings are held in memory. By an estimate, not measured, that is about 1 GB for each hour of TrueHD.
- A silent picture gallery of four minutes or more, whose pictures each stand for long, can be left out. No packet comes while a picture stands, so the listing of a piece seems to stop before the piece ends.
- How long the check takes for a disc with many extras has not been measured.

### Time and room

- **The final copy has no time limit.** It is ended when the new file has not grown for `stall_timeout_s`. A listing of the check is ended when no packet has come for as long.
- **The subtitle copy and its listings have one:** the longer of `exit_wait_min` and the title's own running time (FM-R14). So a subtitle copy that is slower than the film plays is ended, unless `exit_wait_min` is raised. And one that hangs on a dead share is ended only after the film's length.
- **The time shown for a copy is wrong at first,** too short for the final copy. The speeds lazymkv learned are `mkvmerge`'s, for the final copy and for the subtitle copy, and FFmpeg took 1.2 times as long for the one 4K film timed. lazymkv keeps the last ten times of a kind and takes the middle one, so the old speeds stop counting once more than half of the ten are FFmpeg's. The check's time is in no estimate (FM-R30), and its progress starts again from nothing.
- **What the check reads,** beside the copy: for a film six listings of about a minute each, three from the rip on the staging share and three from the new file in the library. A film shorter than 240 seconds, and a title without pictures, is read whole from both.
- **A full disk.** An extra asks for room, its rip's size and 5 % more, before it is copied, and is left out when there is none. When the disk fills up during a copy, FFmpeg says so in its errors, and lazymkv says `there was no room left where ffmpeg was writing the new file` in place of the exit code. That holds for the final copy and for the subtitle copy. A film's job fails with this sentence. An extra is left out with it, and the film stays filed. Nothing waits for room for an extra.

### The problem report

A report now has the lines of a copy that failed: FFmpeg's errors and warnings, the last twenty of them, without what names the disc, and its counts for each track. [problem-report.md](../phase5/problem-report.md) says what goes in. A copy that FFmpeg ended with exit code 0 and lazymkv then refused adds no lines of FFmpeg's, and the report says that the copy ended with code 0. For a difference and for a rip that lacks a part, `copy-check.json` holds the sentences. After a read that was cut short (FM-R9), a changed time (FM-R17), a hole known by FFmpeg's line alone or a header that is not as decided there is no `copy-check.json`, and the report has lazymkv's own sentence alone: in the job's message, or in the note of an extra.

### Where mkvmerge is still named

Jobs and settings of an older version are read: the name in a job's journal, the old header files, the old rows of a report and the old `tool_paths.mkvmerge`. The developer tool reads recorded evidence that has `mkvmerge`'s answers. MKVToolNix's option variables are still taken away from the tools lazymkv starts, which does no harm (FM-R24). The release still ships `mkvmerge.exe`; the third pull request takes it out. (Done on 2026-12-30, below.)

### Old jobs and old settings

- A job that waited for `mkvmerge` reads as waiting for `ffprobe`, and goes on when the tools of its step are there.
- A settings file with `tool_paths.mkvmerge` loads, and is written without it (FM-R22).
- A client and an engine of different versions read each other's settings. An older app that asks the newer engine for the self-test row `mkvmerge` alone is told that there is no such row.
- The problem report of an old job keeps its `mkvmerge` files.

### Tests that went with the old answers

No test holds the stand-ins' headers and counts against what `mkvmerge` said of the same files any more, and none reads a file that the real `mkvmerge` wrote. The tests of its driver went with the driver; FFmpeg's driver has its own. One test with real programs, which replaced a filed file after a second copy, is gone too.

### Rulings

- **FM-E19. `ffprobe` is looked for before the film is copied,** since the check needs it, and a `header.json` that does not read is removed before that. *Cost:* none seen.
- **FM-E20. A hole in a rip without MakeMKV's numbers is judged before the counts,** and only an error of FFmpeg's counts: a line marked `[error]`, `[fatal]` or `[panic]`, or one without a mark. *Cost if wrong:* another sentence, and another share asked. The order never decides whether a film is filed; the line itself does, for a track without the numbers.
- **FM-E21. `copy-check.json` is for the user and for a report.** Nothing reads it again, so one that cannot be written stops nothing. *Cost:* a report may lack it.
- **FM-E22. An older app's change of `tool_paths.mkvmerge` is taken and dropped without a word.** *Cost:* its user is not told that the path does nothing.
- **FM-E23. `mark_and_text` lives in `lazymkv-core`,** where the problem report needs it, and `lazymkv-tools` passes it on. This changes FM-E2's list only in where the helper stands. *Cost:* none seen.
- **FM-E24. Of a failed copy the report takes only lines it knows:** those FFmpeg marks as errors (also `[fatal]` and `[panic]`) or warnings, cleaned as every sentence is, and the count lines of the tracks. Every other line stays behind, and so does a line with a byte that is not UTF-8. *Cost:* a line that would have helped may be missing.
- **FM-E25. That subtitle tracks are empty is taken from FFmpeg's report,** never from a refusal of `ffprobe`'s, and all of them have to be named as empty, both as read and as written. A track of which FFmpeg read fewer packets than MakeMKV wrote is never an empty one (FM-R36). *Cost if wrong:* in a rip without MakeMKV's numbers, a subtitle track that was lost without a word from FFmpeg is read as an empty one, and nothing later shows it. A lost track beside a full one is read so also when FFmpeg did report a damaged place, since its line names no track and only a title without any packet is looked at for it.
- **FM-E26. A full disk is known by FFmpeg's text `No space left on device`.** *Cost if wrong:* where a system or a share gives another error for it, the user reads the exit code, as before. FFmpeg's text was seen on a full disk of a Mac, not on Windows and not on a share.

## The third pull request: MKVToolNix leaves

Nothing has run `mkvmerge` since the second pull request. This one (krcm0209/lazymkv#166) takes MKVToolNix off the tests' machines, out of the release and out of the documents. The engine does not change.

### The tests' machines

- `ci.yml` installs FFmpeg alone, on all three systems. The tests are handed `LAZYMKV_TEST_FFPROBE` and `LAZYMKV_TEST_FFMPEG`; nothing reads `LAZYMKV_TEST_MKVMERGE` any more.
- The smoke job of `ffmpeg.yml` runs the layer 2 tests with the two programs that ship and fetches no `mkvmerge.exe`; Chocolatey's full FFmpeg still only makes the input files. So a change of `packaging/release/archive.ps1` no longer starts that workflow.
- What FFmpeg and the menu runtime are built from did not change: their inputs' digests are the recorded ones, and all three parts stay verified.

### The release

- **The tree** has no `mkvmerge.exe` and no licence text of MKVToolNix: 34 files in place of 36 (7 in `bin\`, 2 in `resources\`, 4 in `menu-runtime\`, 21 in `licenses\`).
- **The assets** are the zip, the Setup file, the source archives of FFmpeg, zlib, libbluray and FreeType, the FFmpeg build settings, the two models, their attribution and `SHA256SUMS`. MKVToolNix's source archive is gone.
- **The download** is 10.5 MB smaller. The zip of this pull request's dry run of 2026-12-31 (UTC), made before krcm0209/lazymkv#157 was in the branch, has 46,667,078 bytes; that of the last run of krcm0209/lazymkv#156 had 57,128,907.
- **The manifest**, `packaging/tools.json`, has no `mkvtoolnix` block. `archive.ps1` keeps only the pinned download, which `assemble.ps1`, `ci.yml`'s Windows tests and the installer's `build.ps1` use. The steps of `assemble.ps1` keep their numbers, so there is no step 2.
- **Setup** takes the tree's files from `Get-ReleaseFiles`, so it installs no `mkvmerge.exe` either. `retired.txt` needs no line for the two files that went, since no release is out. `scripts/engine-task.ps1`, which installed a package before the installer came (krcm0209/lazymkv#167), is deleted. No text of it that `main` ever had accepts a package without `resources\mkvmerge.exe`.

### The gate

- The check that the sources of the libraries inside `mkvmerge.exe` are listed is gone, with the list. The publish job no longer refuses for it.
- The gate still refuses a wrong tag, the version `0.0.0` and any of the three parts that is not verified, and it stops at a broken manifest. The 38 cases of its self-test that judged the list are gone with it.
- **What keeps a tag from making a draft release now** is the workspace version `0.0.0`. A tag has to name the version, all three parts have to be verified, which they are, and `CHANGELOG.md` needs a section for the version.
- The owner's answer of 2026-12-27, that the libraries' sources are attached too, is no longer needed. The two licence questions about `mkvmerge.exe`, libdvdcss and OpenSSL beside the GPL 2, fall away with it.
- A test on every system fails when the release's scripts, the installer's, the workflow or the gate name MKVToolNix or `mkvmerge` again, or when the manifest gets a `mkvtoolnix` block. It takes the place of the test that held the assembly to the list (MR4-E6).

### One disc, start to finish

On 2026-12-31 a 4K disc of the owner's went through the installed engine by itself, from the drive into the test library, without a question. The package was the dry run's of `3ca60afc`, which holds no `mkvmerge.exe`; its self-test had 17 good lines of 17. The film has Dolby Vision and TrueHD Atmos. The owner's settings leave extras out, so this run copied none.

| Step | Time |
|---|---|
| The rip: 64.7 GiB, 8 picture and sound tracks, 9 subtitle tracks, 16 chapters | 69 min |
| The measuring of the sound tracks | 36 min |
| FFmpeg's copy: 4 tracks, 61.6 GiB | 45 min |
| The quick check: the header, the counts and three pieces | 56 s |

The copy ran at 1.4 GiB a minute, about as fast as the 4K film of the first pull request's proof (1.3). The check found no difference: 10.3 million packets were read and written, as many as MakeMKV had counted.

The filed film was then compared with the rip from another computer. Three jumps land on the same pictures. At four places the sound was decoded from both, two seconds each: all samples are equal, 383,808 in all, and the place where a jump cuts the sound differs by 0.8 to 1.3 ms, also near the end, so nothing drifts. What the owner says of the picture and the sound is in the pull request.

### What stayed

- What the second pull request says under "Where mkvmerge is still named" holds, but for the release.
- The six helpers of FM-E2 stay public. Tests of another crate, the engine and `copy-proof` use them, so none could be made narrower.
- A maintainer's two scripts still need MKVToolNix installed on the machine they run on: `scripts/phase0/probe-title.ps1` and `scripts/phase0/extract-from-copy.ps1` stop with `mkvmerge.exe not found` without it. A message of `lazymkv-core`'s audio dataset sends a developer to the first one. No user meets them.
