# FFmpeg in mkvmerge's place: notes

These notes belong to the plan [2026-12-28-ffmpeg-replaces-mkvmerge.md](../superpowers/plans/2026-12-28-ffmpeg-replaces-mkvmerge.md) and to the report [avoiding-the-library-sources.md](avoiding-the-library-sources.md). They hold what was decided while building (FM-E1 onwards; the plan's own rulings are FM-R1 to FM-R24), the proof on real rips, and what the new way does not do. None of the rulings FM-E1 to FM-E17 was put to the owner by itself; each says what it costs if it is wrong.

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

**VC-1, on 2026-12-30.** A Blu-ray of the owner's with VC-1 pictures was ripped by lazymkv: the film and eight extras. MakeMKV stores the times of all nine in decoding order, FM-R12's good case: more than half of the pictures looked at are of the kind that is shown before one stored ahead of it, and no stored time is at or before the one ahead of it. The film (19.50 GiB, 31 tracks, 27 chapters) and the smallest extra (0.11 GiB, 30 tracks) were copied and compared as above: all 61 tracks have the same packets with the same times, and the three jumps into each land on the same picture. The film's copy took 21 minutes, its quick check 45 s. The bitmap header in the VC-1 track's set-up data says 0 pixels per metre in place of 1, a field no player uses for a film. FFmpeg needs no patch for VC-1.

**Never seen in a rip:** FLAC, AAC, MP2 and DTS-HD High Resolution.

### What is not checked, and what cannot be filed

- Damage in the middle of a film that leaves every count, size and message as it should be is not seen (question 1 of the plan). `mkvmerge` did not see it either.
- Two sound tracks that change places, with equal counts and equal packets in all three pieces, cannot be told apart.
- A hole in the rip that FFmpeg passes over is seen by MakeMKV's numbers. When the rip has none for a track, only FFmpeg's line `invalid as first byte of an EBML number` says so; the second pull request makes that line a failed read.
- The picture's set-up data is compared by `copy-proof`, not by the engine.
- A dropped track of the rip that begins 50 to 60 seconds before every kept one leaves the first piece without a packet to compare.
- FFmpeg refuses a film in which one sound or subtitle packet lies before the one ahead of it in time, or in which pictures are more than 500 ms out of order (FM-E16).
- FFmpeg's file is a little larger than the rip. The most seen is 55 MB, 0.3 %, for a film copied on 2026-12-30. The space check asks for the rip's size and 5 % more, which is enough for a film. A small extra on a nearly full disk can still run out of room in its copy: it is then left out with a note, and the film stays filed.

### Rulings

- **FM-E1. Text subtitles have their names too.** The table of codec names got rows for `hdmv_text_subtitle`, `ass`, `ssa` and `webvtt`, since FM-R1 promises that the subtitle index stays as it is. *Cost if wrong:* none seen.
- **FM-E2. Six helpers of `lazymkv-tools` are public** (`Keep`, `run_kept`, `Moving`, `run_while_moving`, `cut_short`, `mark_and_text`), since their tests, and `copy-proof` for the last one, live in other crates. The third pull request makes them narrower where it can. *Cost:* six more names.
- **FM-E3. A header read asks `cut_short` as well.** A header cut short by the share would make a good rip look bad, and it would be ripped again.
- **FM-E4. Only lines marked as errors count as a read that stopped early.** At `level+verbose` FFmpeg also prints the tracks' names. *Cost if wrong:* a text printed at a lower level is missed; all three texts are printed as errors.
- **FM-E5. A track name with a line break that holds one of these texts would refuse a good copy.** Left as it is: no disc is expected to have one. *Cost:* such a film waits for a person.
- **FM-E6. A listing of `ffprobe`'s is counted.** `ffprobe` names one kind of read error only and stops without a word at every other. So the packets of the first and the middle piece have to reach past the part that is compared; in the last piece, and in a short film, a silent stop shows as a difference. The second pull request compares each subtitle listing with the number of packets FFmpeg says it wrote. *Cost:* a header cut short without a word can still make a good rip look bad; it is ripped or checked again, and nothing wrong is filed.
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
