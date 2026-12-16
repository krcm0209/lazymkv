# Phase 4, pull request 3: TV on the review sheet

These are the notes of pull request 3 of phase 4, branch `claude/phase-4-tv-on-the-sheet`. The design is
`docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), part 8 with part 10's source 1, and the plan is
`docs/superpowers/plans/2026-12-16-phase-4-pr3-tv-on-the-sheet.md` ("the plan"). "Ruling" below means a decision with
its reason and its cost if it is wrong. The plan's own rulings are named T43-R1 onward.

## The order of episode suggestions, measured

When TheDiscDB does not map a TV disc, lazymkv suggests an episode number for each episode-length title. The design
left open in which order the titles take the numbers (part 18): by MakeMKV's title number, as before this pull
request, or by the source (the playlist's file name on a Blu-ray or a UHD, the DVD's own title number on a DVD;
T43-R3). This pull request measured both on public data and set the order per disc format from the counts.

### What was measured

- **The data.** TheDiscDB's public data, repository `TheDiscDb/data`, folder `data/series`, at commit
  `b54d1922080fb1947912500db126cf95dcdfaa45` (the commit the pinned corpus under `corpus/thediscdb/` names; T43-R1).
  Only the disc records and their scan logs were fetched (2781 records, 393 MB). The run was made on 2026-12-16.
- **The command.** `lazymkv-dev episode-order <folder>`, a developer's command this pull request adds. It prints
  counts only: no title, path or disc name of the data.
- **How a disc is counted (T43-R2).** Each disc record is read with its scan log through lazymkv's own scan reader,
  candidate filter, groups, play-all rule and title matching, so a disc is counted as lazymkv would see it. The
  episode-length groups that would get a suggestion are put in each order, and the order counts as right when the
  episode numbers TheDiscDB gives those titles then rise strictly. Only a disc with two or more such episodes can
  tell the orders apart.
- **The format** is the one lazymkv reads from the scan (T43-R5): a DVD, or a Blu-ray whose main title is 2000 lines
  high or more (a UHD), or a Blu-ray.

### The counts

| Format | Discs read | With 2+ episodes | Title order right | Source order right | Both | Neither |
|---|---|---|---|---|---|---|
| DVD | 634 | 583 | 547 | 547 | 547 | 36 |
| Blu-ray | 1950 | 1766 | 842 | 1444 | 807 | 287 |
| UHD | 188 | 172 | 58 | 161 | 55 | 8 |
| All | 2772 | 2521 | 1447 | 2152 | 1409 | 331 |

Skipped: 1 record with no scan log, 6 whose record or log could not be read, 0 with no title matched. TheDiscDB names
another format than the scan on 16 discs. On 657 of the discs with one or more episodes (109 DVD, 499 Blu-ray, 49
UHD) a title that would get a suggestion is one TheDiscDB does not mark as an episode; such a title pushes the
numbers after it by one under either order, and the owner corrects it on the sheet.

### The table that was set (T43-R4)

The rule: for each format, the order that is right on more of its discs with two or more episodes is used; a tie
keeps the title number; a format with fewer than 20 such discs takes the order that wins over all formats together.

| Format | Title order | Source order | Used | The used order is right on |
|---|---|---|---|---|
| DVD | 547 of 583 | 547 of 583 | title number (a tie) | 93.8 % |
| Blu-ray | 842 of 1766 (47.7 %) | 1444 of 1766 (81.8 %) | source | 81.8 % |
| UHD | 58 of 172 (33.7 %) | 161 of 172 (93.6 %) | source | 93.6 % |

Every format has more than 20 such discs, and the used order is right on more than half in each. On a DVD the two
orders agreed on every disc where either was right. The table is `SUGGEST_ORDER` in `crates/core/src/plan/tv.rs`.

What this means for the owner: on a Blu-ray or a UHD the suggested numbers now follow the playlist's file name, which
was right on about four discs of five (Blu-ray) and nine of ten (UHD) in the data, against about half and a third
for the title number. On about one Blu-ray in six neither order is right, so a suggestion stays a suggestion: the
sheet shows it and the owner confirms or changes it.
