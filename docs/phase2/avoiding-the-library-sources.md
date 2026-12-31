# How lazymkv can avoid the 359 MB of library sources

**Since 2026-12-30: option A is built.** FFmpeg does `mkvmerge`'s work (krcm0209/lazymkv#130 and
krcm0209/lazymkv#156), and krcm0209/lazymkv#166 takes MKVToolNix out of the release and the tests, so a release holds
no `mkvmerge.exe` and owes no library sources. Of the three points left open below: the owner played the three whole
copies and found nothing wrong (nobody has yet seen Dolby Vision or Atmos come on in a player), a film and an extra
with VC-1 pictures were copied with the same packets and times, and our own FFmpeg with `setts` was built and proven.
See [ffmpeg-replaces-mkvmerge.md](ffmpeg-replaces-mkvmerge.md). The rest of this report is kept as it was written on
2026-12-28: its "today" is that day, and the fallbacks it describes were not needed.

**The recommendation.** Stop shipping MKVToolNix's `mkvmerge.exe`, and let the FFmpeg that lazymkv ships already do
its work. lazymkv uses `mkvmerge` for one job only: it takes the one `.mkv` file that MakeMKV made and writes it again
with fewer tracks, in another order, with other names and marks. That job needs none of the heavy libraries that
`mkvmerge` brings along, and our small FFmpeg can nearly do it today. It needs one tiny part more. Then:

- the 359 MB file is gone from every release, and so is MKVToolNix's own 11 MB source file;
- the download shrinks by 10.6 MB, from 54.0 to about 43.5 MB, and nothing new is bundled;
- both open licence questions about `mkvmerge` are gone too: libdvdcss, and OpenSSL beside the GPL 2.

**It has passed its trial on real rips** (run with the owner's yes on 2026-12-28; the results are under option A). On
13 ripped files FFmpeg's copy held the same packets with the same times as the rip, and five of them were copied
whole. Three things are still open: how the files look in the owner's players, VC-1, which no rip at hand holds, and
our own FFmpeg with the added part, which is not built yet.

If one of these fails, a small copier of our own is the second choice. **If neither is ready when release 0.1 is
due,** ship the official program once more, put its sources in a release of their own, and take Boost's smaller
official archive. Then a lazymkv release attaches nothing of the 359 MB, and one page per MKVToolNix version holds
about 212 MB.

This is an evaluation of 2026-12-28, with the trial of the same night. Nothing in lazymkv was changed and no winner
was built. **It is a reading of licences and programs by a program. It is not legal advice.**

**The owner's yardstick** (2026-12-28, while this was written): lazymkv bundles everything it needs, within reason
(MakeMKV is not bundled), and nothing it does not need. A program with many features that lazymkv does not use, whose
features pull in heavy libraries of their own, is to be avoided. This decides between options that are otherwise
close.

**The check.** The first draft recommended a copier of our own and ranked FFmpeg second, since FFmpeg had changed
picture times. A fresh reviewer that tried to refute the draft found the simple cure for that fault, and corrected
several numbers. Its points were tried again here before the text was changed.

How sure a statement is: **[M]** measured or counted for this report, **[R]** read in a source or on a page, **[G]** a
guess or from memory.

## The options side by side

"Sources" is what must be attached because of `mkvmerge`: today 359.4 MB of libraries and 11.2 MB of MKVToolNix,
together 370.6 MB. The last size column takes ten lazymkv releases over two MKVToolNix versions as an example.

| | Option | User's download (54.0 MB now) | Sources on each lazymkv release | Sources over ten releases | Licence position | Work and upkeep | Risk to rips | Fits the yardstick |
|---|---|---|---|---|---|---|---|---|
| 0 | As built: official program, all sources each time | 0 | 370.6 MB | 3,706 MB | Clear on the sources; libdvdcss and OpenSSL open | None now; the list at every MKVToolNix change | None new | No |
| **A** | **The FFmpeg we ship already (recommended)** | **-10.6 MB** | **0** | **0** | **No GPL program left; both questions gone** | **Middle once, FFmpeg's proof again; then less than now** | **Small after the trial; players and VC-1 open** | **Yes: nothing new** |
| **B** | **Our own small copier (if A fails)** | about -10 MB [G] | **0** | **0** | As A | The largest once, then small | Real; needs the same trial | Yes |
| C | Our own slimmed `mkvmerge` | -3 to -5 MB [G] | 139 MB, or 61 MB repacked | 1,389 or 606 MB; 278 or 121 MB with D | libdvdcss and OpenSSL gone, the rest as now | Large, and again at every update | Small | No: Qt, Boost and GMP stay |
| **D** | **Official program, sources in one release of their own (the fallback)** | 0 | **0** | 741 MB; **424 MB with E** | Good by the GPL's text and its FAQ; the two questions stay | Small | None | No |
| E | Official program, Boost's own archive without documentation | 0 | 212 MB | 2,119 MB | Good; documentation is no part of the program | Very small | None | No |
| F | Official program, sources repacked without tests, documentation and examples | 0 | 72 MB | 723 MB; 145 MB with D | Good by the text; each trimmed tree must be shown to build | Middle, at every update | None | No |
| G | Do not ship it: install or download it | -10.6 MB | 0 | 0 | lazymkv passes nothing on | Small | Small: other versions | No: against D17 and the yardstick |

Nobody who downloads lazymkv downloads the sources in any of these. They only sit on the release page. GitHub sets no
limit on a release's total size or traffic, and 2 GiB on one file [R]. So the 359 MB costs users nothing; it is a
matter of keeping things lean, and of what the program inside the zip drags along.

## What lazymkv needs from `mkvmerge`

This list decides most options. It is read from the code [R] and counted in the recorded jobs [M].

**The input is always one Matroska file that MakeMKV made.** All 62 recorded headers name MakeMKV's library as their
writer [M]. lazymkv never gives `mkvmerge` a DVD, a Blu-ray folder, a sound file, a text subtitle, a chapter file or a
tag file.

| Need | How it is asked today | Where |
|---|---|---|
| The header of the ripped file | `-J <file>` | `crates/tools/src/mkvmerge.rs`, `ident` |
| A small file with some subtitle tracks only | `--gui-mode -o <file.mks> -D -A -s <ids> <file>` | the same file, `extract_args` |
| The remux | `--gui-mode -o <file>`; for each track `--language`, `--track-name`, `--default-track-flag`, `--forced-display-flag`, `--hearing-impaired-flag`, `--original-flag`; for sound also `--commentary-flag`, `--visual-impaired-flag`; then `--audio-tracks` or `--no-audio`, `--subtitle-tracks` or `--no-subtitles`, `--no-chapters` if chapters go, `--track-order` | the same file, `remux_args` |
| The header of the finished file | `-J <partial file>` | `crates/engine/src/steps.rs` |
| Progress | lines `#GUI#progress N%`; 300 seconds without one stop the run | `gui_progress`, `run_gui` |
| The version | `--version`; at least 65.0 | `crates/core/src/toolver.rs` |

Exit codes 0 and 1 count as success. From `-J` the code uses these fields for decisions: the tracks' number, type,
codec name, language, name, channels and marks, the number of chapters, and the duration. It never uses the track's
identity number, statistics, attachments, warnings or the file's title.

**All of that is in the file's header, but for one thing:** the codec's display name, such as "DTS-HD Master Audio".
The file itself only says "DTS". `ffprobe`, which lazymkv ships and already runs on the same file, tells them apart.
In 53 recorded jobs both programs looked at the same file, 649 tracks in all. **They agree on every track's type,
name, default mark, forced mark and channels, and on every duration within 2 milliseconds** [M]. Two rare sound names
(AC-3 with Surround EX, DTS-ES) are missing from `ffprobe`; lazymkv's check accepts the plain names there already
(`crates/core/src/codec.rs`, `mkvmerge_names`, since 2026-12-30 `file_codec_names`). Languages differ only in spelling
(`fre` and `fra`), which lazymkv already folds.

Three gaps remain. The recordings hold no VC-1, E-AC-3, PCM, FLAC, MP2, AAC or DTS-HD High Resolution track, and the
other four marks were not compared. Chapters need the option `-show_chapters`, and FFmpeg leaves out a chapter that
does not start later than the one before it, where `mkvmerge` counts every entry [R: `libavformat/matroskadec.c`].
lazymkv's check of the count is exact, so such a disc needs a rule.

**What the finished file is checked for today is its header only** (`verify_final` in `crates/core/src/verify.rs`):
order, type, codec, channels, language, name, marks, chapters and duration. `mkvmerge` writes the duration from what
it wrote, so a file cut short is caught. Pictures and sound are not compared, so other damage would not be seen.

**What `mkvmerge` does without being asked** [M, 62 ripped and 33 finished headers]: it gives every track a new
identity number (in ripped files that is just the track's number, 761 of 761), adds subtitles to the index (0 of 440
ripped subtitle tracks are in it, 37 of 37 finished ones), packs subtitles (no ripped one, all 37 finished ones) and
writes new statistics. The new identity numbers are there for MakeMKV's files on purpose [R: its NEWS, 84.0]. It also
cleans up some picture data and works out VC-1's key pictures anew, because MakeMKV once marked every picture as one
[R: NEWS, 4.8.0, of 2011]. Whether MakeMKV still does is not known.

No document gives a reason for choosing `mkvmerge` over another program, and none compares them [R]. It was the
obvious choice, not a measured one.

## The options

### A. The FFmpeg we ship already (recommended)

**What it is.** lazymkv's own `ffmpeg.exe` holds FFmpeg's Matroska reader and writer and little else [R]. FFmpeg can
copy tracks without touching pictures or sound. The writer knows all the marks, the names and Dolby Vision's settings
[R: `libavformat/matroskaenc.c`]. `ffprobe`, which lazymkv ships too, takes over the header reading.

**It needs one small part more.** lazymkv's FFmpeg has no picture decoders. Without them FFmpeg guesses the order in
which pictures are decoded, and moves picture times to fit its guess. Matroska does not even store that order. On a
made-up film with reordered pictures, Homebrew's FFmpeg 8.1.2 with all decoders forbidden changed the times of 82 of
480 pictures, and of 309 when its picture parsers were off too, as they are in our build [M]. It warns of it, but ends
as if all were well.

The cure is FFmpeg's filter `setts`, which hands it an order that never forces a change, and four options. The first
one stands before the input:

```text
-fflags +noparse
-copyts -avoid_negative_ts disabled -default_mode passthrough
-bsf:v "setts=pts=PTS:dts=if(isnan(PREV_OUTDTS)\,PTS-500\,max(PREV_OUTDTS+1\,PTS-500))"
```

With it, and still without decoders and parsers, on made-up files [M]:

- Every packet of every track had the same bytes, time, length and key-picture mark as in the source, and there was no
  warning about times. That held for H.264, HEVC with HDR and MPEG-2, all with reordered pictures; for TrueHD, DTS,
  AC-3, E-AC-3 and FLAC; for PGS and text subtitles; for a file that starts at 1.5 seconds; and for sound times that
  are a millisecond uneven.
- lazymkv's whole job in one call came out right: a track dropped, order, names, languages and marks. So did the small
  file with one subtitle track.
- FFmpeg wrote the duration it had really written, new identity numbers and subtitles in the index, as `mkvmerge`
  does.

**The trial on real rips** (2026-12-28, on the owner's Windows machine, against the `mkvmerge` 104.0 that lazymkv
ships) [M]. FFmpeg 9.0.2 was a full build, held to the decoders of ours and with its parsers off. The rips were only
read, and every copy was deleted.

| | What was copied | Result with FFmpeg |
|---|---|---|
| Whole files | Five rips of 2.2 to 29.2 GiB: two DVDs, two in HD, one in 4K with Dolby Vision and TrueHD Atmos; 38 tracks | All 8,201,816 packets the same in bytes, times and key marks; chapters and the file's title the same |
| The first 60 to 120 seconds | Twelve rips, four of them among the five: DVD, HD, 4K with HDR10 and Dolby Vision, up to 49 tracks | The same |
| The picture after a jump | Three places in each copy | The same picture every time |

Between them the rips hold H.264, HEVC and MPEG-2; AC-3, E-AC-3, DTS, DTS-HD Master Audio, DTS:X, TrueHD and PCM; PGS,
VobSub and text subtitles. Order, names, languages and marks came out as asked. One limit of the check: `ffprobe`
gives no time for about a sixth of the TrueHD frames in a rip. There the copy's times lie within half a millisecond of
an even spacing.

What the trial taught:

- **The filter is needed.** The `ffmpeg.exe` that lazymkv ships today has no `setts`. On six rips it changed the times
  of more than half of the pictures, by up to 0.29 seconds. On five of them the jumps were tried too: 11 of 15 showed
  another picture. It ended with success. Sound and subtitles were right.
- **So is `-fflags +noparse`.** Without it FFmpeg works out TrueHD's times anew, up to 2 ms off, and marks only the
  main frames as places to start from. `mkvmerge` does the same, up to 3 ms off.
- **`mkvmerge` changes more than FFmpeg does.** It leaves 6 bytes out of every H.264 picture, moves DTS and TrueHD
  times by up to 3 ms, regroups PCM and rewrites text subtitles. None of that is known to do harm.
- **FFmpeg takes longer:** 1.2 to 1.5 times as long as `mkvmerge`, 22.5 against 18.4 minutes for the 29 GiB film. It
  always ran first, so `mkvmerge` may have gained from data still in memory.
- **The files grow a little,** since subtitles stay unpacked: 2 to 32 MB more than `mkvmerge`'s.
- **Damage in the source passes in silence, in both.** With a made-up rip cut short, or with 20 kB of zeros in it,
  both programs ended with success. A full disk stops FFmpeg with an error.
- **One option more, found on 2026-12-29 while building:** `-copyinkf`. Without it FFmpeg leaves out the packets of a
  track before the first one marked as a place to start from, and ends with success. None of the trial's rips began
  like that; two made-up films did, and lost up to 2 seconds [M].

**What differs in the header** [M, reasons R: `libavformat/matroskaenc.c`]:

- The length of one sound frame is not written for DTS, E-AC-3, TrueHD and PCM. The field is optional.
- AC-3, E-AC-3 and DTS get a sample size of 32 bits, where the rip states none.
- A DVD's picture shape is written as "4x3" and not as "640x480". `ffprobe` reads the same shape from both.
- One reserved bit in HEVC's set-up data is cleared, as the standard asks. `mkvmerge` leaves it as MakeMKV wrote it.
  The rest of that data is the same.
- The language. FFmpeg writes the code it is given and nothing more. `mkvmerge` turns `fra` into `fre`, the form the
  Matroska format asks for, and adds the newer language field (`fr`). lazymkv has to hand FFmpeg the right form itself
  (seen while the plan was written, on a made-up file) [M].

**What it costs and what it frees:**

- **Size.** The download loses `mkvmerge.exe` (10,454,739 bytes in the zip) and two licence files (100,562 bytes) [M].
  The filter adds next to nothing [G]. The release page goes from 453.4 MB to about 72 MB [M].
- **Licence.** No GPL program is passed on any more, so section 3 of the GPL 2 asks for nothing. libdvdcss, OpenSSL,
  Qt, Boost and nine others are gone, with their texts; zlib and the compiler's parts stay, through FFmpeg. FFmpeg
  stays under the LGPL, with its source attached as now. `mkvmerge` may still be used in tests: the GPL does not
  restrict running a program (section 0).
- **Work.** `--enable-bsf=setts` changes the inputs of FFmpeg's build, so its proof on the Windows machine is owed
  again [R: phase 2 design, part 11.3]. The engine gets new arguments for the remux and the subtitle file, reads
  headers from `ffprobe`, and reads FFmpeg's progress. Our build cannot write that to a pipe, only to a file, unless
  `--enable-protocol=pipe` is added too [M]. Its count of bytes is the better measure: the clock can run ahead of the
  copy [M]. About 15 engine test files and the stand-in tools speak `mkvmerge`'s options [R] and change with it. The
  recorded jobs keep their `mkvmerge` answers, and replaying them needs only those files [R].
- **Upkeep.** Less than now: no MKVToolNix pin, no list of 15 libraries, no recipes. A new FFmpeg version needs its
  proof, as today, with the remux in it.

**What has to be true, and where it stands.**

1. On ripped files of every kind lazymkv meets, the new file has the same packets with the same times as the rip.
   **Shown,** but for VC-1, FLAC, MP2, AAC and DTS-HD High Resolution. The staging folder holds no VC-1 rip, and none
   of the 108 recorded scans is of a disc with VC-1.
   VC-1 needs a command of its own. FFmpeg takes the times of such a track for decoding times, and with the trial's
   filter it writes wrong times and still ends with success. Without the filter, times in decoding order come out
   exactly, and times in showing order make it stop with an error (made-up files) [M]. Which of the two MakeMKV writes
   is not known.
2. Nothing that matters is missing from the header: colour, HDR and Dolby Vision settings, picture shape, chapters.
   **Shown,** with the five differences above.
3. The finished files play, jump and show their tracks in the players the owner uses. **Open.** Jumps were tried with
   FFmpeg only. The DVD shape is the point to look at first.
4. Every finished file is compared with the rip, packet by packet, before it is filed. **Today's check does not do
   that; it is new work.** It reads the finished file once more over the network: 11.7 minutes for the 29 GiB film,
   and 11.3 more if the rip is read again too [M].
   **Changed on 2026-12-29:** the owner chose a quick check in its place. It takes MakeMKV's own count of each track's
   packets, FFmpeg's report of what it copied, its warnings about changed times, and three pieces of a minute from both
   files (the plan, FM-R16 to FM-R20). The full comparison stays for the proof of our own build.
5. Our own FFmpeg, built with `setts`, gives the same result as the program of the trial. **Open;** it is part of that
   build's proof.

The rip is kept for `retention_days` (7 by default) after filing, so a fault found in that time can be undone [R].

**What speaks against it.**

- *`mkvmerge` was made for this, FFmpeg's program was not.* It has already shown one way to change a file while it
  ends as if all were well. That is why a check against the rip is a condition and not an extra. With it, the library is
  guarded better than it is today. There is a second way: after a read error in the middle of a file FFmpeg and
  `ffprobe` stop early and still end with success [M]. Their error lines have to be searched for it.
- *Finished files are for keeps.* This is the strongest objection. It was the reason for the trial, and it is the
  reason for the check against the rip.
- *It is work before release 0.1,* more than D and E together. If the size of the release page were the only point, D
  with E would be the better answer. The yardstick, the smaller download and the two licence questions tip it.

### B. Our own small copier (if A fails)

A small program in Rust, or a part of the engine. Input and output are both Matroska, so it need not understand
pictures or sound: it leaves out the pieces of the tracks that go and writes the others as they are. Only the track
list is written anew.

A throwaway sketch of 98 lines in Python passed the same tests on made-up files as A, packet for packet, the harder
ones included [M]. The real program is perhaps 1,000 to 1,500 lines and as many of tests [G]: files of 50 GB, a full
disk, a lost share, cancelling, progress. lazymkv's own Matroska reader for subtitles is a start
(`crates/core/src/subtitle/bitmap/mkv.rs`, about 400 lines of code).

- **Better than A:** it changes nothing that it was not told to change, so no part of the header can get lost.
- **Worse than A:** lazymkv would write files that are for keeps with a program that nobody else uses. The sketch
  shows the danger: it copied the old duration, so a file cut short would have passed today's check. It also left
  subtitles out of the index and kept MakeMKV's identity numbers. The real program must do all three as `mkvmerge`
  does.
- It must be written from the public Matroska standard, **not from MKVToolNix's source**, or it could fall under the
  GPL itself.
- Size, licence and packet comparison are as in A, and it needs a trial of its own. So the work on those is not lost
  if A fails.

A small program on libEBML and libMatroska (LGPL, C++, without Qt and Boost) is possible too. It adds a second
language and its build for something that 98 lines could sketch.

### C. Our own slimmed `mkvmerge`

MKVToolNix's build has switches to leave out libdvdread with libdvdcss (`--without-dvdread`), gettext
(`--without-gettext`), FLAC and the graphical program (`--disable-gui`) [R: `configure.ac`, `ac/`]. OpenSSL is inside
only because the author's recipe for Qt turns it on; `mkvmerge` never calls it [R, M]. A Qt built without OpenSSL and
zstd loses both.

**It cannot get rid of what is heavy.** Qt's core, Boost (one compiled part and headers), GMP, Ogg, Vorbis, zlib and
libiconv are hard requirements [R]. The author wrote in 2021 that there is no way to build the command-line programs
without Qt and "that won't change" [R: [issue 3171](https://codeberg.org/mbunkus/mkvtoolnix/issues/3171)]. FLAC should
stay, since MakeMKV can write it.

- **Size.** The program would be 15 to 20 MB instead of 28.3 [G]. Sources still owed: 141.6 MB with Boost's smaller
  archive, 127.7 without the author's recipes, and 49.4 MB repacked without tests and documentation [M, sums of
  measured archives], plus MKVToolNix's 11.2 MB each time. All three count on the copy of pcre2 inside Qt's source.
- **Work.** A script on Ubuntu like the one for FFmpeg is the closest fit. Build time 30 to 60 minutes [G]; a
  comparable project with the same kind of recipes takes 49 to 214 minutes for each job [R]. MSYS2's ready-made Qt has
  OpenSSL inside and its own sources to give, so it gains nothing [R]. Fedora offers only shared parts of Qt 6 for
  Windows, as far as could be read [R].
- **Upkeep.** Again at every update. MKVToolNix releases every 48 days on average [M]; lazymkv need not follow each,
  but 104.0's neighbour 101.0 fixed memory faults [R].
- **Proof.** This is C's best side. `mkvmerge` has `--deterministic <seed>` [R], so both programs should write the
  same file byte for byte. That is expected, not tried.

C answers the two licence questions, but it keeps Qt, Boost and GMP for work that lazymkv does not need. A costs less
and gives more. No trial build was started; it would take about 340 MB of downloads less what is on the machine, and
an hour or more [G].

### D. The sources in one release of their own (the fallback)

One release per MKVToolNix version in lazymkv's own repository, named for instance `mkvtoolnix-104.0-sources` and
marked so that it never shows as the latest [R: GitHub's `make_latest`]. Each lazymkv release links to it beside the
download and in `licenses\SOURCES.txt`.

**What the texts say.** The GPL 2, section 3, last paragraph: "offering equivalent access to copy the source code from
the same place counts as distribution of the source code". LGPL 2.1 says the same in sections 4 and 6d. The Free
Software Foundation's questions and answers on the GPL 2 go further. Another site is enough, it says, if you arrange
for the source to stay there and put a link next to the program; "we think that qualifies". It must stay "for as long
as you keep the binaries available". (Read in a [copy at the University of
Southampton](https://www.southampton.ac.uk/~qs2g22/mirror/www.gnu.org/licenses/old-licenses/gpl-2.0-faq.html), because
gnu.org did not answer from here.) A second release in the same repository is closer than another site.

- **Size.** Nothing on a lazymkv release after that. Each MKVToolNix version costs its sources once.
- **Work.** Small. The release job no longer attaches the file. Before it makes a draft, it checks that the sources'
  release is there with the right hash. Pull request krcm0209/lazymkv#116 already makes and checks the file.
- **Risk.** If someone deletes that one release, every lazymkv release that needs it is at fault at once. The check
  before each release, and GitHub's setting that locks a published release [G], guard against it.
- **What it does not do.** `mkvmerge.exe` stays with everything inside it, and so do the two licence questions.

### E. Boost's own archive without documentation

Boost is 199 MB of the 359, most of it documentation. The Boost project also publishes
[`boost-1.92.0-b2-nodocs.tar.xz`](https://github.com/boostorg/boost/releases/tag/boost-1.92.0): 52,633,196 bytes,
SHA-256 `ea7b982002cc9dfbe59b0b217b206f470dc75f3de0bb2973d844118934d82411` [R].

- **Size.** The file goes from 359.4 to 213.0 MB. Packing the author's recipes, which are attached unpacked now, saves
  12.3 MB more (13.8 to 1.5 MB [M]): **200.6 MB**.
- **It keeps the good rule** that each archive is its publisher's own, with its published hash.
- **Licence.** Section 3 of the GPL 2 asks for "all the source code for all modules it contains, plus any associated
  interface definition files, plus the scripts used to control compilation and installation of the executable".
  Documentation is none of these.
- **What has to be true.** The files must be the same as in the full archive. That was not compared, since it needs a
  download of 53 MB. A sign that they are: the full archive without its documentation, packed the same way here, takes
  49.9 MB [M]. The check that holds each hash to the author's recipe needs an exception for Boost.
- A smaller step without any argument: Boost's full archive as `.7z` is 144.3 MB [R], and the file would be 304.6 MB.

### F. Repacked: no tests, no documentation, no examples

Measured on the archives themselves, repacked with `xz` [M]:

| Library | Attached now | Repacked and trimmed | | Library | Attached now | Repacked and trimmed |
|---|---|---|---|---|---|---|
| Boost | 199.0 MB | 16.0 MB | | zstd | 2.5 MB | 0.6 MB |
| OpenSSL | 55.7 | 5.4 | | pcre2 | 2.2 | 1.1 |
| Qt's base | 51.2 | 19.0 | | GMP | 2.1 | 1.6 |
| The recipes | 13.8 | 1.5 | | Vorbis | 1.7 | 0.5 |
| mingw-w64 | 11.2 | 9.5 | | zlib | 1.3 | 0.3 |
| gettext | 10.3 | 2.4 | | FLAC, Ogg | 1.7 | 1.0 |
| libiconv | 5.9 | 1.5 | | libdvdread, libdvdcss | 0.8 | 0.6 |

**Together 61.1 MB instead of 359.4.** gettext is its runtime part alone here, though the recipe also uses its tools
while building; zlib and zstd are without their extras. Going further, to the 677 Boost headers that MKVToolNix can
reach (0.8 MB with Boost's compiled parts) and Qt's core alone (5.5 MB), gives 32.3 MB. That is about the floor for
the official program.

The price: no archive is its publisher's any more, and none can be held to a published hash. And a trimmed tree may
not build with the recipes as they are. The first cut of OpenSSL left out a folder that its set-up script loads [R];
it is back in the number above, and no tree was built. Section 3 also asks for the scripts that build the program, so
each trimmed tree would have to be built once at every update to show it is complete. **With D in place the file is
stored once for each version, and this saves about 140 MB there. That is not worth the argument.** Better compression
alone, with nothing left out, gives about 282 MB [M for the seven largest].

### G. Do not ship it

lazymkv or its installer would fetch the official archive from [the author's
site](https://mkvtoolnix.download/downloads.html) with a pinned hash, or the user installs MKVToolNix. The engine
already looks in its usual folder [R].

- **Licence.** lazymkv then passes no copy on, so it owes no source. This is the cleanest position for the official
  program.
- **Why not.** Decision D17 says that users install nothing by hand but MakeMKV and that nothing is downloaded at run
  time, because fetching is a risk. The owner's yardstick of 2026-12-28 says the same again. There is also a
  dependence on one person's server at the user's first minute, no use without a network, and with `winget` another
  version than the tested one: it had 103.0 on 2026-12-28 [R]. `winget` itself can be missing on Windows 10 [R].
- The release gate and the smoke run could go on as they are, since they fetch the program themselves.

## What goes together

- **A alone, or B alone,** needs none of the others. The header reading, the trial and the packet comparison are the
  same for both.
- **D with E** is the fallback: 0 MB on each lazymkv release, and 212 MB (200.6 and MKVToolNix's 11.2) once for each
  MKVToolNix version.
- **C with D** is what is left if the lawyer says no to libdvdcss or OpenSSL, and both A and B fail.
- **Doing nothing (0)** is lawful as far as the sources go, and costs no more work. It fails the yardstick.

**The order.** The trial of A came first and passed. What follows is FFmpeg's build with `setts`, one finished file of
each kind in the owner's players, then the engine's change with the check against the rip. D and E are built only if 0.1
cannot wait for that.

**What it means for pull request krcm0209/lazymkv#116.** It is the base of the fallback, and it is built and has run.
With A decided it need not be merged. Without it, `main`'s release job refuses to publish, which is right as long as
no release is due. It should stay open as a draft until A is in lazymkv, since the fallback needs it.

## Dead ends

| Idea | Why it is dead |
|---|---|
| Leave out the sources of Boost, OpenSSL and the other freely licensed libraries | Alone they ask for no source: Boost's licence frees "machine-executable object code" even from its notice. But they are linked into a GPL program, and the GPL 2 asks for "all modules it contains". The exception for parts of the operating system does not cover them: they are not parts of Windows, and they come with the program |
| A written offer in place of the files (section 3b) | Three years, to "any third party", "on a medium customarily used for software interchange". The owner would have to answer requests and still keep every file. Rejected before in P13 |
| Pass on somebody else's offer (section 3c) | Only noncommercially, and only with such an offer in hand. MKVToolNix's source and its download page hold none [R]; its Windows archive was not looked at |
| Link to Boost's, Qt's and the others' own sites, or to the author's recipes | The Foundation's answer names this case: "it is not enough to find some site that happens to have the appropriate source code today" |
| Ask MKVToolNix's author to host the library sources | It would do, by arrangement. But a release would hang on another person's site. The author publishes MKVToolNix's source and the recipes, not the libraries [R] |
| An older official `mkvmerge` with fewer libraries | Versions from 59.0 on need Qt [R]; 65.0 is lazymkv's lowest. Old ones lack the memory fixes of 101.0 |
| `mkvmerge` from MSYS2 | A set of shared libraries with Qt and ICU, larger than the one file, each with its own sources to give |
| Cut the unused input formats out of MKVToolNix | No switch for it; it saves 1 to 2 MB [G] and leaves a private fork |
| Change only the header of the ripped file, with no remux | All 33 recorded remuxes dropped tracks [M]. That needs a new file |
| Let MakeMKV make the final file by ripping only the wanted tracks | The choice is made from the ripped tracks. The disc would have to be ripped twice |
| `mkvpropedit`, `mkvextract` | Parts of the same MKVToolNix, with the same libraries [G] |
| Split the file, or move it to another kind of GitHub storage | The same bytes, the same duty |

## What a lawyer would have to answer

**If A or B is chosen:** nothing about `mkvmerge` before release 0.1. FFmpeg stays under the LGPL as now. The test
packages would stop carrying libdvdcss too.

**If the official program ships (0, D, E, F):**

1. libdvdcss undoes the copy protection of DVDs. May lazymkv pass it on, inside `mkvmerge.exe` and as source?
2. MKVToolNix is under the GPL 2 alone, OpenSSL under the Apache License 2.0. The Apache foundation itself writes that
   the Free Software Foundation never held the two to fit together
   ([apache.org](https://apache.org/licenses/GPL-compatibility.html)) [R]. Is there permission to pass on a program
   that holds both?
3. For D: is another release in the same repository, linked beside the download, "the same place"?
4. For E and F: may documentation, tests and examples be left out of "complete source code"?

**If C is chosen:** 3 and 4, and whether our build script is enough as "the scripts used to control compilation".

## What was not checked

- Nothing was played on a player.
- lazymkv's own FFmpeg with `setts` was not built. The trial's program was a full build of the same version, held to
  the same decoders.
- No VC-1, FLAC, MP2, AAC or DTS-HD High Resolution rip was at hand. FLAC and VC-1 were tried on made-up files only.
- Eight of the 13 rips were copied for their first minute or two only, not whole.
- The sketch of our own copier was not tried on a real rip.
- No trial build of `mkvmerge` or Qt was made. Its sizes and times are guesses.
- Boost's archive without documentation was not downloaded.
- gnu.org could not be read; its text comes from a copy of unknown age.
- Whether players gain from packed subtitles is not known.
