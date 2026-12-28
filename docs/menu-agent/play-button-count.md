# How often the disc's own Play button would decide anything (PU-17, first step)

PU-17 of the design (`docs/superpowers/specs/2026-10-04-lazymkv-design.md`, section 16.1) would open the review sheet
with "The disc's own Play button starts this one" and fold the other titles, with agent mode on. Its first step is a
count over the menu maps that exist: with a low count it is not built. This note holds the rule of that count and the
count. Nothing of PU-17 is built.

## The rule, written before the count

The rule was committed before the command that counts was written or run (PBC-1).

**Play.** A map has exactly one Play: its `play` section, "what plain Play does with no choice made"
(`docs/menu-maps/format.md`, Fields). A choice whose label happens to read PLAY is not it. A map whose `play.effect` is
null has no Play to count.

**Play points at one playlist.** That is `play.effect.playlist`. It is tied to the scan title whose source file is
`<playlist>.mpls`, ASCII case ignored, as the format ties streams. When no title has that file but MakeMKV's scan says
that it skipped the file as equal to one it kept (`MSG:3309`), the kept file's title is meant.

**What the planner did.** The plan is made from the recorded scan and the recorded lookup answers, at the default
settings, with no answer of the owner. A disc is one of:

- TV: the plan's kind is TV. PU-17 is about a film, so such a disc is counted and left out.
- Settled: a film, the title confidence is at or above `auto_threshold`, and no title reason (`title_ambiguous`,
  `multiple_features`, `unnamed_cut`) is raised.
- Open: a film that is not settled, and the plan lists two or more titles. The plan lists the whole candidate set
  (design 8.8), so these are the titles the sheet would show.
- Held with one title or none: a film that is not settled, with fewer than two titles listed. There is nothing to choose
  between.

**Where Play points**, the first that fits:

1. a planned title: one the plan lists;
2. the same content: not listed, but in one 8.2 group with a listed title (an untruncated segment map);
3. another film-length title: in the scan, at least `feature_min_minutes` long and past the candidate filter of 8.2;
4. a shorter title: any other title of the scan;
5. not in the scan: no title has the playlist.

Play "starts something that is not the film" in cases 4 and 5. Play "agrees" when the disc is settled and case 1 or 2
fits.

**Would decide.** The disc is open and Play points at a planned title (case 1). Case 2 on an open disc is counted beside
it, not in it. Of the discs it would decide, three more counts are made:

- how many have a Play confirmed by replays (level `replayed`);
- how many have a menu in which another choice starts another of the listed titles. There the menu itself offers more
  than one of them, so Play names the menu's default and not the only film, and folding the others would hide a cut;
- how many would be copied whole (the plan's mode is `copy`), where the map would have to be made before the sheet.

**One disc, one count.** Maps of one disc are told by `disc_id_sha1`. The first map found counts, with the folders read
in the order they are given, so the checked maps are given first. Further maps of the same disc are only compared: how
many of them name another playlist for Play, or none. A disc scanned more than once counts once, by the folder that
holds the recorded lookup answers when one does.

**Copied whole.** Over every recorded disc, with or without a map: how many are open films, and how many would be copied
whole at the default `direct_candidates_max`.

Two amendments, made after the first run and before the counts below:

- PBC-2: when the planner refuses a disc's best folder, the disc's next folder is planned. Fourteen private recordings
  hold a `tmdb.json` with the film's language only, which `plan` refuses, so 11 of the 18 mapped discs were first left
  unplanned; all of them also have a capture with a scan.
- PBC-3: a disc that is TV by the scan's structure alone, with no listed title shorter than 75 minutes, is counted on a
  line of its own. Without a lookup, a film in three near-equal versions looks like TV to 8.2, and the rule above would
  have hidden the very discs PU-17 is about. The 75 minutes were chosen after seeing the discs.

A third came from the review of the command (PBC-4). It changed none of the counts below:

- a disc is one Play would decide only when Play's playlist is exactly one of the listed titles;
- the line of PBC-3 also takes a film listed whole and in its halves (8.3's play-all rule), and says how many of its
  discs list more titles than `direct_candidates_max`: as a film such a disc would be copied whole, but as TV it is not;
- the command tells how many discs were planned from a further folder, are known by a fingerprint only, or lie in a
  folder that could not be listed.

## The count of 2026-12-27

`lazymkv-dev play-count --maps DIR ... --scans DIR ...` (`crates/dev/src/cmd/play_count.rs`) prints it, counts only. It
was run on the Mac at main `4b199eef`, over every recorded scan, the 13 checked maps and the 18 maps of the last run of
agent mode's trial. An earlier run's map of one of the same discs was left out.

The maps: 18 discs, all UHD films. 13 have a checked map; 5 have only the map the agent program made in the trial.
Every one has a Play with one playlist.

The first column takes the checked map where there is one. The second takes the agent program's own maps for the same 18
discs, which is what a user of agent mode would have.

| | Checked maps first | Agent's maps alone |
|---|---|---|
| Discs with a map | 18 | 18 |
| No Play in the map | 0 | 0 |
| Play starts something that is not the film | 0 | 1 |
| The planner settled the film and Play agrees | 15 | 14 |
| The planner left two or more titles open | 3 | 3 |
| Play would decide between them | **3** | **3** |

In the one miss the agent's map names a playlist of 28 seconds, too short to be a title of the scan, so the sheet would
have said nothing there.

The three it would decide:

- Each is a choice between **two** titles of the same length to within a second. None is a film among many decoys.
- In all three Play is confirmed by replays, and no other choice in the map starts the other title.
- One had TheDiscDB's answer, which marks both titles as main movies of the same content. That disc was a real job, held
  for review, and the owner's answer was the title Play starts.
- Two were planned from the scan alone. No lookup was recorded for them, so a real job might have settled them. This
  count has no confirmed answer for them.

The recorded discs, with or without a map: 44, of which 37 are films and 7 are TV as planned.

| | Discs |
|---|---|
| Films with two or more titles open | 3, the same three |
| Films that would be copied whole | 0 |
| TV by structure alone that is likely a film in several versions (PBC-3) | 2, neither with a map |
| Of those two, with enough titles to be copied whole as a film | 0 |

28 of the 37 films were planned without a TheDiscDB answer. Of the 9 with one recorded, 1 is open. A further capture
looks like the two of PBC-3 by its scan alone, and there TheDiscDB's answer settled the film at 0.98.

13 of the 44 discs were planned from a further folder (PBC-2); no refused folder held an answer of TheDiscDB. Two discs
are known by a fingerprint only.

## What this shows, and what it cannot

- Play agreed with the planner on 15 discs and with the owner on 1; for 2 there is no confirmed answer here. It never
  named a title known to be wrong. That is partly by design: the agent's instructions (`explorer.md`, step 2) tell it to
  give the film's playlist for Play and not a short one that the disc plays first.
- It would seldom be asked: on 3 of 18 discs, and on 1 of the 9 films whose lookups were recorded.
- The case PU-17 is described for, a disc copied whole because of its many decoys, did not occur once in 44 discs. So
  nothing here speaks for making the map before the sheet, which is the costly half of PU-17. For the three open discs
  that half is not needed: they are ripped directly, and there the map is made before Decide and so before the sheet.
- 18 maps are few. They were made to study commentary and audio description tracks, not films among decoys, and all are
  UHDs of one owner. The count cannot say how often other users' discs have decoys, nor whether Play finds the film on
  such a disc, nor anything about Blu-ray discs and DVDs.
- The plans were made without the TMDb search a real job makes, so a few discs may be planned otherwise there.
- Three scan folders do not say which disc they are of and are not counted. Two are captures without a disc ID; each
  plans as a settled film. The third is a second scan kept beside a recorded one.

## Recommendation, and the owner's ruling

**Wait for more maps.** Do not build PU-17 in phase 6 on this count, and do not drop it. The owner ruled so on
2026-12-27: "Wait for more maps".

PU-17 says that with a low count it is not built, and no number for "low" was set before the count. 3 of 18 is read as
low here because each of the three is a choice between two titles, only one of them is known to have needed the owner,
and no disc is the case PU-17 describes. It is not a reason to drop PU-17, because the discs counted hardly test that
case.

Run the command again when there are new maps. Two things would speak for building it: a second disc whose lookups were
answered and whose film is still open, or the first film with enough titles to be copied whole. The two discs of PBC-3
are the best next maps, since they are the only recorded discs without a map that look hard. Making them needs paid
agent runs.
