# Release 0.1: empty forced-only subtitle tracks that MakeMKV drops without a word

These are the design and the notes of a fix for release 0.1, built on 2026-12-31 on the branch
`claude/elated-ishizaka-f934b1` (krcm0209/lazymkv#171). "Ruling" means a decision with its reason and its cost if it is
wrong. The owner accepted all of them, EF-R1 to EF-R9, on 2026-12-31.

A **forced-only stream** here is one that MakeMKV makes itself: it takes a subtitle stream of the disc and keeps only
the pictures marked as forced. The scan lists it right after the stream it was made from, with the flags 4096 and 2048.

## The fault

On most discs a forced-only stream turns out empty, and MakeMKV leaves it out of the file. lazymkv knew this only from
the message `MSG:4047` in the rip's log. Without the message it expected the track, found the file short, ripped the
title a second time and then held it with `verify_failed`.

MakeMKV writes the message only under some of its own settings. Measured on 2026-12-31 with a freshly installed MakeMKV
2.1.0 on Windows 11, one Blu-ray title and lazymkv's own profile. The file was the same in every run, with exit code 0:

| MakeMKV's settings | `MSG:4007` and `MSG:4047` |
|---|---|
| as installed | none |
| as installed, with `--debug` | none |
| `app_ShowAVSyncMessages` = 1 alone | none |
| `app_ShowAVSyncMessages` and `app_ExpertMode` = 1, with or without `app_ShowDebug` = 1 | one `MSG:4007`, and one `MSG:4047` for each dropped track |

A whole film with five such streams was ripped twice for this. Every recording that lazymkv was built on came from one
PC whose MakeMKV has these settings, so no test showed it.

## What decides now

1. **The log names a removal.** Then the log is the whole answer, as before.
2. **It names none.** Then the file is read. lazymkv compares the scan's subtitle streams with the file's subtitle
   tracks, in order. Only forced-only streams may be missing. Every other subtitle stream has to be there.
3. **One reading fits.** Those forced-only streams count as removed. The title is verified if the rest of the file is
   right too, and `job.log` says once for each rip: "subtitles: the file lacks the forced-only streams 5, 7, and no
   message says so; they count as empty".
4. **Several readings fit.** None is taken. The title fails its verification, is ripped once more and then goes the way
   of every such title: the film or episode is held for the owner, an extra is left out. The sentence is
   "subtitles: the file lacks 2 of the 3 forced-only tracks, and nothing shows which".
5. **No reading fits.** The title fails as before, with the same sentences as before.

A reading fits when each track has its stream's codec and language, and when the tracks' sources agree:

- MakeMKV writes the disc's stream that a track came from into the file (the tag `SOURCE_ID`). A forced-only track has
  the same source as the track before it, because that is the one it was made from. Any other subtitle track has a
  source of its own.
- So a track with the source of the one before it is a forced-only track, and a track with another source is not.
- A track without the tag, or with a blank one, says nothing.

When all forced-only tracks are missing, which is the usual case, order alone gives one reading, whatever the languages
are. The source is needed only when some of them stayed. It also shows a loss that order would hide: a real subtitle
missing while the forced-only track of another subtitle in the same language is there. One such loss it can't show
(EF-R9).

The scan's stream numbers, the subtitle reading, the choice of tracks and the remux all follow the same answer
(`removed_scan_streams` in `crates/core/src/verify/removed.rs`).

## What the recordings say

The rule was tried on all 64 recorded rips. They hold 402 forced-only streams that were dropped and 16 that stayed, in
5 rips. So recordings of kept forced-only tracks do exist, unlike what the task for this fix assumed. With the
`MSG:4047` lines taken out, every rip gives the same report as with them, but for the new sentence. Every track in all
64 files has a `SOURCE_ID`.

Then it was tried on a real rip without the message: the film of "The fault", ripped by MakeMKV 2.1.0 as installed.
lazymkv had failed its verification. With this fix the rip verifies at once, and its five missing forced-only streams
count as removed. They are the same five that the message names in a second rip of the title, made with the two settings
on. Every subtitle track in both files has a `SOURCE_ID`. This was a check of the recorded files, not a run of the
engine.

A language and a codec alone would not do. In more than half of the different subtitle lists with forced-only streams,
taking out one or another of them leaves the same order of languages.

## Rulings

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| EF-R1 | lazymkv works with any settings of MakeMKV. It neither changes them nor asks a person to | the message would have to be switched on for each user, in a program that is not ours |
| EF-R2 | A forced-only stream that the file lacks counts as removed without a message. Nothing else does: a missing sound track or plain subtitle still fails, but for EF-R9 | a forced-only track that got lost for another reason goes unnoticed, but for the line in `job.log`. What it showed is also in the plain track |
| EF-R3 | One `MSG:4047` removal in the log makes the log the whole answer, so nothing changes for a rip that has them | a MakeMKV that names some removals and not others would still be ripped twice and held |
| EF-R4 | The source decides which track is which, then language and codec. Sizes and counts of pictures do not: they would be a guess with a limit to choose | with a MakeMKV that writes other sources, rips that kept some forced-only tracks fail as they did before. Two plain subtitles are never mixed up, since their order stays |
| EF-R5 | When several readings fit, lazymkv asks. It rips once more first, as after every failed verification | a second rip that can't help. It takes a file without sources that also kept some forced-only tracks, and none is recorded |
| EF-R6 | The sentence goes to `job.log` and to `decide.json`. The sheet does not show it: there is nothing to do about it | a person who wonders about a missing forced-only track has to look there |
| EF-R7 | The section `reconcile` in `decide.json` keeps the first phase's rule, which knows only the message (ruling RP6). For a rip without the message it still calls the dropped streams missing. Nothing in the engine acts on it. The command `decide` does: it ends with exit code 1 for such a rip, though the decision is right | a reader of `decide.json` sees two answers. The one under `decision`, `verify` counts |
| EF-R8 | The same rule holds where there is no rip log at all | as EF-R2 |
| EF-R9 | One loss stays unseen: a plain subtitle is gone and its own forced-only track is there. The track then reads as the plain one, since both have the same language, codec and source. Only its size would tell: the 16 recorded ones have at most 3.8% of the packets of their plain track. A limit on that would hold good discs: the film above has a plain French subtitle with 72 packets beside one with 1,888, which is 3.8% too. And no recorded rip has lost a plain subtitle this way | the film is filed with a subtitle that shows only the forced lines. Before, a rip without the message failed here too, but so did every good one |

## Known limits

- EF-R9. Without a `SOURCE_ID` in the file it also hides the loss of another subtitle of the same language. Every
  recorded file has the tag.
- An empty sound track that MakeMKV dropped without a message would still fail. None is recorded, and it is not known
  whether the message for it depends on the same settings.
- A title held under EF-R5 can't be remuxed after an approval, because no track is known for certain. That is so for
  every title whose tracks don't match.

## Tests

| Where | What it shows |
|---|---|
| `crates/core/src/verify.rs` | all dropped, some dropped, two subtitles of one language, no sources, blank sources, a plain subtitle missing, the loss of EF-R9, a sound track missing, a log that names some, converted captions |
| `crates/dev/tests/verify.rs`, `every_recorded_rip_verifies_the_same_without_the_removal_messages` | all recorded rips with the message taken out. It needs the evidence repository |
| `crates/fake-tools/tests/engine_disc_phase.rs`, two tests named `forced_only_tracks_…` | the engine with a stand-in for MakeMKV that drops a track and prints nothing: one rip, verified, filed. And the case that is held |
| `crates/fake-tools/tests/engine_file_phase.rs`, `a_forced_only_stream_dropped_without_a_message_is_not_extracted` | the subtitle step does not count the dropped stream |

## What only a real disc can show

- the whole way from the rip to a filed film with MakeMKV as installed, with one rip, for a short title and a film;
- a disc of which MakeMKV keeps some forced-only tracks and drops others without a message, best with two plain
  subtitles of one language.
