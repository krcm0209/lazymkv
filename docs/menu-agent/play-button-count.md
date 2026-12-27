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
many of them name another playlist for Play, or none. A disc scanned more than once counts once, by the folder that holds
the recorded lookup answers when one does.

**Copied whole.** Over every recorded disc, with or without a map: how many are open films, and how many would be copied
whole at the default `direct_candidates_max`.
