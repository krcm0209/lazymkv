# What Only Repeats Among a Disc's Extras. Design

Date: 2026-12-30. The owner approved it on that day, with the change to ruling KP6-R11 ("No pass reads an extra"). It
amends `2026-12-27-what-to-keep-design.md` ("the choices design"), part 9.5. The plan is
`docs/superpowers/plans/2026-12-30-repeated-extras.md`.

## Why

The first real disc whose extras were kept, a movie's Blu-ray with eight of them, showed two faults:

- **One sound many times in one file.** Each extra held one sound 5 to 11 times: the disc lists it once for each
  language of its menu. The copies made up 602 MB of 2,994 MB.
- **Whole extras twice.** Three of the eight had the picture and the sound of another one and differed only in their
  subtitles. The disc has a set for each part of the world, made of different clips, so the segment maps do not show it.
  TheDiscDB named one of each pair.

With this design the same disc gives five files and about 1,330 MB.

## Goals

- An extra holds each sound once, and the same subtitles once, where the user's answers say so for the movie.
- Of two extras with the same picture and sound one is filed, and no subtitles in a language the user chose are lost.
- Nothing about an extra holds, delays or fails the movie, as before.

## Not goals

- Leaving out tracks of an extra by language or kind. An extra still keeps every track that is not a copy of another.
- Judging whether two sounds are alike. Only the same packets count.
- Finding an extra that repeats a title of the movie, or a cut or lengthened version of another extra.

## Approaches

| | Trade-off |
|---|---|
| **Compare checksums of the tracks, once the movie is filed** (picked) | Reads some extras once more, about a minute on that disc. Proves that two tracks are the same. |
| Compare the counts of frames and bytes in the file's header | Reads nothing. But on that disc the deleted scenes with and without a commentary have the same counts for picture and sound, so it would lose the commentary. |
| Compare before the movie is filed | The movie would wait for its extras. |
| Put the subtitles of both extras into one file | Loses nothing at all, but needs a new way of copying, in the code that FFmpeg takes over from `mkvmerge`. |

## How it works

1. **What is read.** The headers in the job folder give each track's frames and bytes. An extra is read only when they
   leave open that a track of it is a copy, or that it is the same as another extra. FFmpeg gives an MD5 checksum of
   each track's packets. The result stays in the job folder, so a later filing does not read again.
2. **A sound that is there more than once.** One copy stays, as for a movie: the first in a language the user chose,
   else the first. The languages of the copies do not matter, since the sound is the same. This follows the answer
   `same_track_twice`.
3. **Subtitles that are there more than once.** Of copies in one language the first stays. This follows the answer
   `further_subtitles`.
4. **An extra that repeats another.** It is left out when the picture, the sounds and the length are the same and the
   other one has each of its subtitles in a language the user chose. Subtitles without a language count as chosen. When
   each lacks something the other has, both stay.
5. **Which one stays.** The one with all the chosen subtitles, and the first on the disc when both have them. When only
   the other one has a name from TheDiscDB, the one that stays takes that name and its folder. Two extras with different
   names there both stay, since a described title is believed (KP6-R1).
6. **What the user reads.** The note `extra_left_out` names the extra that stays and what is missing in it: `left out:
   same picture and sound as Deleted Scenes; only its Japanese subtitles are missing there`. `job.log` has a line for
   the tracks left out inside an extra.
7. **When something fails.** An extra that cannot be read is filed whole, as today. One is left out as a repeat only
   once the other is in the library. When that one cannot be filed, the repeat takes its place.
8. **Filing again** gives the same choice. When the job had filed the repeat earlier, its own unchanged file goes.
9. **A second disc.** An extra that was filed before this change, with every track, is still recognized as the same one.

With "Everything" all tracks stay, and two extras with different subtitles both stay. Two that are the same in every
track are one, as two titles with one segment map are today.

## Calls made here, not put to the owner

- Chapters do not count: a repeat with other chapters is a repeat.
- It holds for DVDs and for the extras of a show too.
- The user's word `extra` on two titles does not stop the rule.
- The number in the name of an extra without a name counts as today, also over those left out, so gaps stay.
- When a job is filed again, an extra it had filed with other tracks than it would get now is made again in its place.
  Otherwise this change would do nothing for an extra that was filed before it.
- When the job had filed the repeat under the name that the other extra takes over, the new file takes the place of that
  file. Otherwise it would be called "(2)".

## Limits

- The expected time of a job in the library does not count the reading.
- Two recordings of the same scene that were compressed separately are two extras.
