# Phase 3, pull request 7: acceptance

These are the notes of pull request 7 of phase 3, the draft pull request krcm0209/lazymkv#60, branch
`phase-3-acceptance`. It was cut at `5b96bcc` (main `1b5d9d0` and the plan), and main `49c8d31` was merged into it as
`8113562`. The design is `docs/superpowers/specs/2026-11-24-phase-3-design.md` ("the design"), part 14.2, and the plan
is `docs/superpowers/plans/2026-12-10-phase-3-pr7-acceptance.md` ("the plan"). The notes of the earlier pull requests
are `docs/phase3/review.md` (2), `docs/phase3/fix-after.md` (3), `docs/phase3/unsure-discs.md` (4),
`docs/phase3/failures.md` (5) and `docs/phase3/whole-disc-copy.md` (6). These notes are written for the owner and for
whoever builds phase 4. "Ruling" below means a decision with its reason and its cost if it is wrong. The plan's own
rulings are named T37-R1 to T37-R15. The rulings made while the work ran are named T37-E1 to T37-E10: T37-E1 to T37-E7
are rulings on the run, and T37-E8 to T37-E10 are rulings on the process of closing it. The owner's rulings of
2026-12-14 on the open points of the run are named OR-1 to OR-14. The run was recorded in a ledger in the git-ignored
folder `.superpowers/sdd/2026-12-10-phase-3-pr7-acceptance/`; these notes carry everything of it that matters. The
private recordings of the run (job folders, listings, tool output) are kept out of this repository.

The owner approved the plan on 2026-12-10 with the recommended answer to each of its three questions. The run took
three sittings: sitting 1 on 2026-12-10, sitting 2 on 2026-12-11, and sitting 3 from 2026-12-11 (the copy) to
2026-12-14 (the answer, the extraction and the filing). On 2026-12-14, after the pull request was marked ready, the
owner answered every open point as fourteen questions, each with the recommended answer (OR-1 to OR-14, see "The
owner's rulings of 2026-12-14"). By them every finding is ruled, and the rulings T37-E1 to T37-E10 are accepted (T37-E5
by OR-1, the others by OR-14).

Discs are named by slug only. A film's file is written `<folder> - 2160p.mkv`, where `<folder>` is the film's folder
name. Times of sitting 1 and of item 3 are in UTC, marked `Z`, as the ledger has them. Times of sittings 2 and 3 are
the mini PC's clock, which is UTC minus five hours.

## What was accepted

The five items of design part 14.2, on real discs, on the mini PC, from the release workflow's zip, filing into the
test library, with `retention_days` 30:

| Item | Disc | Result | `compare-job` | Notifications |
|---|---|---|---|---|
| 1 the disc again | `fama-05` | passes (sitting 1) | exit 0, no difference | four of four arrived |
| 2 two cuts | `cuts-01` | passes, with T37-E5 (held for identity) | exit 0, no difference | three of three arrived |
| 3 discard | three failed jobs | passes (before sitting 1) | not filed, none | none due, none sent |
| 4 share drop | `ctrm-01` | passes, with AC-2 | exit 1, 3 differences | four of five; `waiting` dropped (T37-R4) |
| 5 whole-disc copy | `pixelogic-03` | passes (sitting 3) | exit 0, no difference | three of three arrived |

Two points of the pass sentence were put to the owner (see "Findings for the owner's ruling"), and both are ruled:
item 2, which ran on a disc from the owner's collection that was held for its identity, not for its cuts, is accepted
as run (OR-1, "Accept as run"); item 4's three comparison lines are accepted as the known limit T32-E12 (OR-2, "Accept
as known limit").

Nothing was written outside the engine's staging and tuning folders and the test library. The last listing of the
share (2026-12-14 12:07, after the last filing) against the one before the run: gone are the three staging folders of
item 3's discarded jobs; new are four job folders under the staging root, the jobs' folders under the tuning root's
`dataset` (four) and `recordings` (six, the two cancelled candidates of item 2 among them), and in the test library one
new film folder (`pixelogic-03`), one new folder with two files (`cuts-01`) and one new file in an existing folder
(`ctrm-01`, the copy label); changed is `fama-05`'s film file (replaced in sitting 1). Nothing else. The pulled job
folders name no other path: every share path in their `state.json`, `transitions.jsonl` and `job.log` is under the
staging root's engine folder or the test library's film root, and every local path is in the engine's data folder, the
release tree or MakeMKV's program folder (run, not written to).

The order was T37-R2's: the rehearsal with item 3, then item 1, then item 2's candidates with item 4 inside the third
of them, then item 2 on another disc, then item 5.

### What this pull request delivers besides the run

- **An engine fix of pull request 6** (commit `561b8b3`, T37-E1 and T37-E3). The dataset copy of a copy-mode job took
  its keys from every title of the plan. A title that was not wanted was never extracted and had no staged tuning
  folder, so the copy failed on it and stayed pending for good, and a pending copy keeps retention from deleting the
  job's staging folder, the whole-disc copy included. The copy now takes the plan's titles, in plan order, whose record
  has a staged file (`staged_keys` in `crates/engine/src/steps.rs`, on `has_staged_file`, T36-E21). Two focused tests
  in `crates/fake-tools/tests/engine_copy.rs`: `a_copy_mode_job_with_a_title_not_wanted_lands_its_tuning_copy` and
  `a_title_extracted_and_then_not_wanted_keeps_its_tuning_data`.
- **Six `compare-job` tests on stand-ins** (commit `7eec979`, `crates/fake-tools/tests/compare_job.rs`), the shapes the
  run met for the first time: a job ripped again that replaced the earlier file; that job filed again after a track
  change; a title ripped again after the share came back; a copy-mode job; a copy whose title has another number in
  the copy than on the disc (T37-E2); and a copy with hash errors, which differs only in its decision's reviews and
  disposition (T37-R9). Shared helpers moved to `crates/fake-tools/tests/common/mod.rs`.
- **These notes**, and the closing amendments of the design (part 14.2), the spec (section 10.2's `Output` row,
  section 16 row 3, section 17 row 4, and by T37-E7 section 10.4's and section 18's sentences on a share drop), the
  notes of pull requests 4, 5 and 6, and the README.

## The zip

The `lazymkv-release-dry-run` artifact of Release run 48603161860 on the head `7eec979`. The run built GitHub's merge
commit `07fb736` (`7eec979` merged into main `49c8d31`), as every pull request run does, so the zip carries agent mode
step 3 (pull request krcm0209/lazymkv#59), which does nothing while `menu_agent_command` is empty, and it is empty
here. `lazymkv-0.0.0-windows-x64.zip` is 48,109,530 bytes with SHA-256
`2c7edef05a36dcb7e08c62f7aabdecc6696acace490f6f13383ce03c33071ade`, equal to its line in `SHA256SUMS` on the Mac and
again on the mini PC. Main was then merged into the branch as `8113562`, whose tree equals the tree of `07fb736`, so the
installed zip is the build of the branch's head before these notes (T37-E4).

As of 2026-12-14 main has gained `26691b3` (agent mode step 4, part 1, pull request krcm0209/lazymkv#61, 2026-12-10)
and nothing after it. It is not in the accepted build and is not merged into this branch. The two merge without a
conflict, and that commit touches none of the files this pull request changes.

The install, on the owner's "Yes, install": the mini PC's copy of `scripts/engine-task.ps1` was an older text that
would have refused this zip, and it was replaced by the repository's file (T37-R13). `engine-task.ps1 -Zip ... -Sha256
... -AcceptWritableBuild` ended `ENGINE-TASK-DONE status=ok`; the task ran one engine process. `retention_days` was set
from 7 to 30; no other setting changed (`direct_candidates_max` 4, `auto_threshold` 0.85, `movies_root` the test
library's `Movies`, `tv_root` unset, `keep_tuning_evidence` on, both FFmpeg tool paths unset, `menu_agent_command`
empty). `selftest`: eleven checks ok, among them MakeMKV 2.1.0, mkvmerge 104.0, ffprobe and ffmpeg 9.0.2 from the
tree's `resources`, Java 1.8.0, the three roots, TMDb and the Home Assistant webhook.

## The rehearsal, without a disc

On the jobs the mini PC already held from phase 2's build (Review Focus 1):

- `status`: exit 0, no problem, seven jobs, four `Filed` and three `Failed` with class `Unknown` from `Ripping`.
  `engine.log` names no job folder it could not read. PASS.
- `review` of phase 2's filed `fama-05` job (`--json`): format `lazymkv review document v2`, held `filed`, and its
  `cannot_refile` sentence says the rip was kept until 1 Dec and is deleted, so the job cannot be filed again, and
  names `rip-again`. PASS.
- `compare-job` on that job, with `plan --job` and `decide --job --title t00-00801` relayed through the new build:
  exit 1 with 2 differences, both in settings an older build could not have written:
  `decide t00-00801: /plan/settings/direct_candidates_max` and `decide t00-00801: /plan/settings/menu_agent_command`.
  No path line: the new build names the film at the path phase 2's file is at. Read as a pass by the controller; it was
  listed for the owner (AC-12) and accepted (OR-14).

## Item 3: discard

On the owner's "All three", at about 18:00Z on 2026-12-10: `discard <id> --yes` three times, for the two cancelled
jobs of phase 2's acceptance (`fama-05`'s first try and `hdmv-01`) and, by T37-R12, the failed job of 2026-11-12
(`walk-03`). Each printed `Discarded. Job <id>'s rip will be deleted (now, or when the staging share answers).` and
exited 0.

- `history`: seven jobs, the three `Discarded`, the four others `Filed`. The data folder still holds the seven job
  folders: a discard marks the job, and the cleanup deletes its data on the share (design Z9).
- `engine.log`: three lines within two seconds, `cleanup: <id>: deleted its staging folder`.
- The share: the three staging folders are gone (134,217,728, 1,308,622,848 and 1,040,187,392 bytes), and free space
  rose by 2,483,027,968 bytes, their sum. No other line of the listing changed.
- No notification is sent for a discard, and none was: the owner's notifications automation shows no run between
  17:00Z and 19:16Z.

ITEM 3 PASSES.

## Item 1: `fama-05` again (sitting 1, 2026-12-10)

`rip-again` was armed on the filed job of phase 2 (exit 0; its record shows `"rip_again": true`), and the owner put
the disc in.

- **The plan:** identity `tmdb_one`, mode `direct`, one title `t00-00801`, role feature.
- **The disc phase:** 18:07:06Z `Detected`, 18:07:47Z `Scanned`, `Planned`, `Ripping`; 19:15:58Z `TitleRipped`,
  19:16:00Z `RipVerified` (a rip of 68 minutes, as in phase 2), 19:16:07Z `Ejected` with `disc_done`.
- **The hold:** 20:24:27Z `DecisionDone`, disposition `needs_review`, reasons `subtitle_ambiguous` and `path_collision`
  together in one hold, with `needs_review` carrying both. `Inspecting` took 4,100 s (phase 2: 4,121 s). The sheet
  (document v2, held at the gate) had two answerable points: the subtitles, English streams 9 and 33 with three
  sample lines each, both standing as regular; and the collision with the earlier file (64,536,103,608 bytes), with
  the answers `keep_both` and `replace`. Audio 1 (TrueHD Atmos 7.1) stood as default and audio 8 (Dolby Digital 2.0)
  as kept.
- **The answers,** on the owner's "Yes, send", at 20:26:39Z: `--answer "sub 33=commentary" --answer collision=replace
  --yes`, exit 0, `Accepted. The job is queued to file; watch it with: lazymkvctl watch`.
- **Filed:** `ReviewApproved` with the overrides stream 33 dropped and the collision replace; 20:26:44Z
  `DecisionDone` and `Remuxing`; 21:01:02Z `RemuxDone` (2,058 s; phase 2: 2,033 s); 21:01:05Z `Filed` with `filed`.
  `review-labels.json` holds one entry, subtitle 33 `commentary`. `decide.json` keeps subtitle stream 9 only, not
  default and not forced, and audio streams 1 (default) and 8. `job.log` says the earlier file was moved to the job's
  `replaced` folder before filing, and that the replace answers were used and forgotten. On the share the `replaced`
  folder holds the old file (64,536,103,608 bytes) and the film's folder one new file of 64,507,146,250 bytes. The
  remembered folder holds one file for this disc, and `tuning_copy` is done.
- **Jellyfin, first look:** playback failed, because Jellyfin's stored record still had the old file's five streams and
  asked for subtitle stream 4, which the new file does not have (`Stream specifier ':4' ... matches no streams`).
  ffmpeg's own read in the same log showed the new file: four streams, one English subtitle track, 20 chapters. After a
  metadata refresh the film played (AC-6). The owner heard that audio 8, the Dolby Digital 2.0 track, is an audio
  commentary; the engine had kept it as a plain track with the note `possible_commentary` (AC-10).
- **The change after filing,** on the owner's "Label commentary", at 21:11:19Z: `--answer "audio 8=commentary" --yes`,
  exit 0, `Accepted. The job is queued to file again; watch it with: lazymkvctl watch`. 21:11:19Z `ReFinalise` from
  `Filed`; 21:11:24Z `DecisionDone` and `Remuxing`; 21:44:42Z `RemuxDone` (1,998 s); 21:44:45Z `Filed` with `filed`. No
  hold. `job.log`: the path held the job's earlier file, which was replaced. `review-labels.json` holds two entries,
  subtitle 33 and audio 8, both `commentary`. `decide.json` keeps audio stream 1 (default) and subtitle stream 9. The
  file at the same path is 64,362,810,770 bytes, 144,335,480 bytes less: the stereo track. The `replaced` folder did
  not change.
- **Jellyfin, second look:** the owner answered "Yes" to whether the film plays, after a rescan, with only the Atmos
  audio track.
- **`compare-job`** (the dev tool built from `8113562`; `plan --job` and `decide --job --title t00-00801` relayed, both
  exit 0 with empty standard error; the job folder pulled, 318 files): `compare-job: no difference`, exit 0.
- **Notifications** (the history of the owner's notifications automation, read with both filter options off; each
  within a second of the engine's time): `disc_done` 19:16:08Z, `needs_review` 20:24:28Z, `filed` 21:01:06Z, `filed`
  21:44:46Z. No other run.
- **Paths:** 14 distinct share paths, every one under the staging root's engine folder or the test library's `Movies`;
  36 distinct local paths, 33 in the release tree and 3 the MakeMKV program.

ITEM 1 PASSES.

## Item 2: two cuts (sitting 2, 2026-12-11)

### The recorded candidates

From structure alone three recorded discs plan two feature titles: `walk-06` and `walk-03` with `multiple_features`,
and `ctrm-01` with `title_ambiguous`. With the live lookups on the mini PC none of them did (AC-1):

- **`walk-06`** (job created 09:52:43, `Ripping` at 09:53:19): identity `discdb_one` 0.95, title rule `database`, title
  confidence 0.98, one title with the role feature, no review. Its two candidate titles of 6543 s differ only in their
  first segment: one cut twice, behind two openings. Cancelled and discarded by T37-R10 at 09:55.
- **`walk-03`** (created 10:03:55, `Ripping` at 10:04:21): the same, two candidate titles of 7248 s and 7249 s that
  share one segment and differ in the other. Cancelled at 10:07:31 and discarded.
- **`ctrm-01`** (created 10:10:14, `Ripping` at 10:10:41): identity `discdb_one` 0.95, title rule `database`, title
  confidence 0.98, mode `direct`, one title `t00-00100` (8888 s, 91,395,354,624 bytes), no review; its two candidate
  titles have one segment list. T37-R7 names no cancel for it, so its job ran, and item 4 was made on its only rip.

Each cancel took the job from `Ripping` into `Failed` with a `failed` notification (for `walk-06`, `TitleRipFailed`
class `Unknown`, after makemkvcon exited 1 at 134 s), and each `discard --yes` deleted the job's staging folder at
once. Their scan records stay under the tuning root (61 files for `walk-06`).

### `cuts-01`

The owner answered "I don't know" to whether they own a disc with two real cuts. Their collection list was read for
discs that hold two cuts on one disc, and two were checked by a web search: `cuts-01` (two cuts of about 99 and 101
minutes) and `cuts-02` (about 117 and 116). Neither is in the recorded corpus. The owner chose `cuts-01`.

- **The plan** (12:09:55 `Detected`, 12:10:44 `Scanned`, `Planned`, `Ripping`): mode `direct`, two titles, both
  feature: `t00-00040`, 5977 s, edition `Theatrical Cut`, theatrical; and `t01-00041`, 6069 s, edition `Extended Cut`.
  Title rule `labels`: the disc's own playlist labels name the two cuts. TheDiscDB had no record. Title confidence
  0.9. Reviews: `identity_ambiguous` only (`tmdb_several`, 0.5: five of fifteen search results plausible, two of them
  films). No `multiple_features`. The job was kept (T37-E5).
- **The rips:** the first title in 3,286.8 s, verified at 13:05:40; the second in 3,329.6 s, verified at 14:01:17,
  each with one attempt and no read error. 14:01:23 `Ejected` with `disc_done`.
- **The hold:** 15:27:46 `DecisionDone`, `needs_review`, reasons `identity_ambiguous` only, no path yet (the file
  phase took 86 min 22 s for two titles). The sheet had one open point, the identity: five candidates of one name,
  three TV and two films. The title items stood, `t00-00040` feature and `t01-00041` cut `Extended Cut`, each offering
  feature, cut and not wanted. No titles point was open.
- **The naming the owner asked for.** The owner's answer asked that the cuts be named the way Jellyfin expects. The
  mini PC's `edition_style` is `jellyfin` (spec 8.9): one film folder, each file named with the folder's name, then
  ` - `, the resolution and the cut. Jellyfin's page on multiple versions asks for exactly that, and experiment 9 had
  shown the layout on the owner's Jellyfin with stand-in files.
- **The answers,** at 15:38:02: `--answer identity=2 --answer "t00-00040 title=feature" --answer "t01-00041 title=cut
  Extended Cut" --yes`, exit 0. `ReviewApproved` with the identity override and an empty titles list: both title
  answers equalled what stood, and a word equal to what stands gives nothing (AC-5). The identity became `reviewed`
  1.0. 15:38:12 `DecisionDone` `auto_file`. The two names: `<folder> - 2160p Theatrical Cut.mkv` and `<folder> - 2160p
  Extended Cut.mkv`.
- **Filed:** 16:33:38 `RemuxDone` (1,650.6 s and 1,674.6 s), 16:33:41 `Filed` with `filed` once. The two files are
  55,111,711,314 and 55,960,832,919 bytes. `tuning_copy` done.
- **Jellyfin:** the owner answered "Yes, they both play", with a screenshot of one film whose Version list holds
  `2160p Theatrical Cut` (first, and ticked) and `2160p Extended Cut` (AC-6).
- **`compare-job`** (plan and both decides relayed, all exit 0 with empty standard error; 374 files pulled):
  `compare-job: no difference`, exit 0.
- **Notifications:** `disc_done` 14:01:24, `needs_review` 15:27:47 (one, before the answer), `filed` 16:33:42.

ITEM 2 PASSES, with the difference T37-E5 records: both cuts were ripped, the job was held once, the owner confirmed the
disc's names for the cuts and named the film, both cuts filed, and Jellyfin shows two versions of one film that both
play. The hold asked the film, not the cuts.

## Item 4: the share drop (sitting 2, 2026-12-11, on `ctrm-01`)

The sitting ran on a share connection the owner made by hand in an elevated prompt (AC-3). Before the pull the only
network adapter up was the wired one, so the cable cut the share. A one-off watcher in the owner's desktop session
(T37-R5) waited to copy the job's `state.json`. From the pull until the owner's "back" nothing was sent over ssh, and
`retry` was never sent.

### The transitions and the two durations

- 10:10:46.9 the rip's run started.
- 10:18:01 the owner pulled the cable (Windows' network profile log: "Network Disconnected"), 434 s into the run.
- 10:18:37 `TitleRipFailed`, class `Output`, output `share_unreachable`, into `AwaitingShare` with `return_to`
  `Ripping` and the action `Notify waiting` (reason `share`), 36 s after the pull.
- 10:18:42 `engine.log`: the `waiting` notification was not delivered, the connection failed after 3 attempts.
- 10:31:03 the cable was back ("Network Connected").
- 10:31:07 `ShareBack` into `Ripping`, with `EmptyTitleDirectory`, `RipTitle` and `Notify resumed`, 4 s after the
  cable, with no command. `job.log`: the earlier attempt was moved to the title's `attempt-1` folder, and the rip ran
  again.
- 10:31:19 to 11:56:31 the second run, exit 0 after 5,111.7 s. 11:56:31 `TitleRipped`, 11:56:32 `TitleVerified`,
  11:56:38 `Ejected` with `disc_done`.

The cable was out for 13 min 2 s. The job waited in AwaitingShare for 12 min 30 s.

While it waited, the watcher's copy of `state.json` showed `AwaitingShare` with `return_to` `Ripping`, the message
`MakeMKV reported the title failed (exit code 0)` and no notes (AC-4).

### What `makemkvcon` printed

The first run's `rip.txt` (5,792 lines, kept whole in the private recordings with its timing, debug log, exit record
and empty standard error):

- at 448.5 s `MSG:2008`: MakeMKV reads faster than it can write (seen with the share up too, see "MakeMKV's
  slow-write message");
- at 465.1 s, 31 s after the pull, `MSG:2018`, with "OS error - The network path was not found", while writing the
  title's file;
- at 469.6 s, 35.5 s after the pull, `MSG:5003` (failed to save title 1), `MSG:5004` "0 titles saved, 1 failed",
  and `MSG:5037` "Copy complete. 0 titles saved, 1 failed.";
- exit code 0 after 470.1 s, 36 s after the pull.

Codes and counts: 1004, 1005, 1011, 2008, 2018, 3007, 5003, 5004, 5011, 5015, 5037 and 5085 once each; 3307 four times;
3025 thirty-two times. So MakeMKV's write failed 31 s after the pull and MakeMKV failed the title itself, and the
engine's stall check (300 s) did not act: the engine classed the failure by its share check. This is the share-drop half
of experiment 4.

### The rest of the job

- **The hold:** 12:45:17 `DecisionDone`, `needs_review`, reason `path_collision` only (the file phase took 48 min
  38 s). The file in the way was a small stand-in of an earlier test (34,252,261 bytes, dated 2026-10-22). The sheet
  offered `keep_both` and `replace`; every other item stood (title feature; audio 1 default, audio 3 kept; subtitle
  20 regular).
- **The answer,** on the owner's "Keep both", at 12:54:38: `--answer collision=keep_both --yes`, exit 0.
- **Filed:** 13:41:30 `RemuxDone` (2,805.7 s), 13:41:31 `Filed` with `filed`. The file is the film's folder's
  `<folder> - 2160p 2.mkv` (copy label 2), 70,785,037,870 bytes: audio 1 (DTS-HD MA 5.1, default) and audio 3 (Dolby
  Digital 5.1), subtitle 20 (English, regular, not default).
- **The title's record:** `attempts` 1, verified, no read error (AC-4).
- **Jellyfin:** four screenshots of one film with two versions, `2160p` (the old stand-in) and `2160p 2` (the new
  file, its tracks as decided), and then "played".
- **`compare-job`** (plan and decide relayed, both exit 0 with empty standard error; 103 files pulled): exit 1,
  `compare-job: 3 difference(s)`, all three in the title's decision: `/decision/decision/path/components/1` and
  `/decision/decision/path/path` (the engine's name ends ` - 2160p 2.mkv`, the replay's ` - 2160p.mkv`) and
  `/decision/decision/copy` (2, absent in the replay). Nothing else differs. The cause is the known limit T32-E12 of
  `docs/phase3/review.md`, "A replay of a collision job": the replay does not look at the library, so it cannot
  reproduce a copy-labelled path (AC-2).
- **Notifications** (the history read once, from 09:30): `failed` 09:55:49 (`walk-06`'s cancel), `failed` 10:07:31
  (`walk-03`'s cancel), `resumed` 10:31:07, `disc_done` 11:56:38, `needs_review` 12:45:17, `filed` 13:41:31, each at
  the engine's time. No run between 10:18 and 10:31: `waiting` is only in the engine's own record, which by the owner's
  answer to the plan's question 2 counts for it (T37-R4).

ITEM 4 PASSES: the job waited in AwaitingShare, returned by itself once the cable was back, ripped the title again from
its start and finished.

## Item 5: whole-disc copy (sitting 3, `pixelogic-03`)

### The lever and the plan (2026-12-11)

On the owner's "Yes, set it", with the drive empty, `direct_candidates_max` was set to 0 at 16:52, and back to 4 at
18:12:28 once the disc was ejected, again with the drive empty. No other setting changed. As T37-R6 found it, 0 sends a
film to copy mode only when its title confidence is below `auto_threshold` (0.85) and the disc is not remembered;
`pixelogic-03`, the first candidate, planned copy.

- 16:53:39 `Detected`; 16:54:17 `Scanned`, `PlanDone` mode `copy`, `SpaceOk`, `Copying`.
- The plan: identity `discdb_one` 0.95; title rule `database`, 9 of 9 titles match the database's record; two titles,
  `t00-00802` (scan title 0, 6124 s, feature, edition `Theatrical Cut` from the playlist) and `t01-00278` (scan title
  8, the same length and size, one stream file, feature with no edition); review `unnamed_cut`; title confidence 0.60.
  Its sentence: `title confidence 0.60, 2 candidate titles (limit 0): whole-disc copy mode (6.3)`. The plan expected 1
  candidate title (AC-7).

### The copy against its stand-in

- `backup.txt`: exit 0 after 4,606.9 s (76.8 min), 121,999 lines, empty standard error. 18:11:26 `CopyDone` with
  `scan_listed_titles` true and `hash_errors` false, into `RipVerified` with `after_copy`; 18:11:31 `Ejected` with
  `disc_done`; 18:11:31 `HoldForReview`, reason `unnamed_cut`, into `NeedsReview` held `after_copy` with
  `needs_review`. Each title's `copy_index` equals its scan title (0 and 8). During the hold no job was in a disc-phase
  state and the drive was empty.
- The copy's message codes, in order: 1005, 1004, 1011, 5072, 5085, 5070, 5081. The stand-in's `copy.txt` has 1005,
  5070, 5081. The real copy adds 1004 (the debug log), 1011 (LibreDrive), 5072 ("Backing up disc into folder") and
  5085 (the hash table loaded). No `MSG:5079` and no `MSG:5069`.
- The copy's scan against the disc's scan: 9 titles each, every title equal in number, chapters, length, bytes and
  source file; `MSG:3309` once in each. Only the disc's scan has 3007, 1011 and 5085; only the copy's has 3006.
- The copy on the share: 205 files, 81,066,666,474 bytes (pull request 6 expected about 85 minutes and 90 GB).

### The hold after the copy and the guided run

The sheet (document v2, held `after_copy`): identity `discdb_one` 0.95, no identity point; one titles point, reason
`unnamed_cut`, with two titles and nothing standing for either. Both name the same stream file of the copy to play:
`t00-00802`, 1:42:04, 16 chapters, 65.5 GB; `t01-00278`, 1:42:04, no chapters, 65.5 GB. So the second is the same
stream without the playlist's chapters.

The owner did the guided run at the mini PC on 2026-12-14 (`f` at the first title, `n` at the second) and answered
"Done". The hold lasted from 2026-12-11 18:11:31 to 2026-12-14 10:12:39. The mini PC did not restart in that time, and
the hand-made share connection held. 10:12:39 `ReviewApproved` with the titles title 0 feature and title 8 ignored, no
identity, track or collision answer; into `Extracting`, `SpaceOk`, `ExtractTitle`. Asked how the guided run read, with
no last "are you sure" question, the owner answered "Fine as it is".

### The extraction and the filing (2026-12-14)

- `extract.txt` of `t00-00802`: exit 0 after 1,199.1 s (20.0 min), 25,462 lines, empty standard error. 10:32:38
  `TitleExtracted`, 10:32:41 `TitleVerified` into `Inspecting`. Only the wanted title was extracted.
- Its codes in order: 1005, 1004, 3006, 3344, 3025 and 3307 mixed (24 and 9 times), 3309 once, 5011, 5015, 2008 (5
  times), 4047 (3 times), 5005 ("1 titles saved"), 5036 ("Copy complete. 1 titles saved."). The stand-in's
  `extract-00.txt` has 1005, 3006, 3307, 5011, 5015, 5005, 5036. The real extraction adds 1004, 3344 (the Java
  runtime), 3025, 3309, 2008 and 4047 (an empty forced subtitle track removed, for streams 7, 9 and 11). The end codes
  equal the stand-in's.
- No second hold: 11:33:03 `DecisionDone` `auto_file`, no reasons. 12:04:36 `RemuxDone` (1,892.4 s), 12:04:38 `Filed`
  with `filed` once. `<folder> - 2160p.mkv`, 60,832,615,544 bytes, no collision, no edition in the name (AC-7).
  `tuning_copy` done.
- The decision: audio stream 1 (English TrueHD Atmos 7.1, default) kept; 2 (derived) and 3, 4, 5 (described,
  commentary) dropped. Subtitles 6 (regular) and 8 (SDH) kept; 7 and 9 (forced-only and empty) and 10 and 11 (another
  language) dropped. Confidences: identity 0.95, title 1.0, track 0.85.
- `job.log`: `t01-00278: not wanted; nothing is filed for it and its rip is kept` (pull request 6's `NOT_WANTED_LINE`,
  for a title that was never extracted). That title has no folder, no `decide.json`, `attempts` 0.
- Jellyfin: the owner answered "Yes, plays" (one audio track, two English subtitle tracks, regular and SDH).
- **`compare-job`** (plan and the one decide relayed, both exit 0 with empty standard error; 126 files pulled):
  `not compared: title t01-00278 has no decide.json` and `compare-job: no difference`, exit 0. No `MSG:5079`, so
  T37-R9's two pointers did not arise.
- **Notifications:** `disc_done` and `needs_review` at 18:11:32 on 2026-12-11, `filed` at 12:04:39 on 2026-12-14,
  matching the engine's three. No second `needs_review`, as there was no second hold.
- **Paths:** new under the staging root only the job's folder (3,345 files, 143,692,976,842 bytes), with the copy and
  the extract (61,786,552,110 bytes); under the tuning root the job's folders; in the test library one new film folder.

ITEM 5 PASSES.

## MakeMKV's slow-write message

`MSG:2008` ("Program reads data faster than it can write to disk") is the slow-write message spec section 17 row 4
asks about. Counted in every MakeMKV output of the four pulled job folders (scans, rips, the copy, its scan and the
extraction):

| Kind of run | Disc and run | `MSG:2008` lines |
|---|---|---|
| Direct rip to the share | `fama-05`, `t00-00801` | 0 |
| Direct rip to the share | `cuts-01`, first title `t00-00040` | 10 |
| Direct rip to the share | `cuts-01`, second title `t01-00041` | 0 |
| Direct rip to the share | `ctrm-01`, first run (ended by the share drop) | 1, at 448.5 s, 14.5 s after the pull |
| Direct rip to the share | `ctrm-01`, second run | 0 |
| Whole-disc copy to the share | `pixelogic-03`, `backup.txt` | 0 |
| Extraction from the copy on the share to the share | `pixelogic-03`, `t00-00802` | 5 |

No scan printed it. So MakeMKV did warn of slow writes to the share, in one of four direct rips with the share up and
in the extraction; the warning ended no run.

## The owner's words

Each answer as the ledger has it, with its date and the question it answered. Where a film's title was in the words,
its slug stands in its place in square brackets.

- 2026-12-10, "Approve it", to "Approve the plan with its three recommended answers?": question 1, chat with one
  guided run at the hold after the copy; question 2, the engine's own record counts for item 4's `waiting`;
  question 3, subagent-driven.
- 2026-12-10, "Yes, install", to "Install the acceptance zip on the mini PC once CI is green?": the tree, the task
  registered again and started, `retention_days` 30.
- 2026-12-10, "Eject it for me": a disc left in the drive was ejected by a one-off script.
- 2026-12-10, "Go on, assuming the macos cancelled result after 15m is fine": the macOS CI job cancelled for lack of a
  runner.
- 2026-12-10, "All three", to "Which of the three failed jobs do I discard?".
- 2026-12-10, "Start now", to "Start sitting 1 ([`fama-05`] again, about four hours) now?".
- 2026-12-10, "I turned it on", and later "Try again": the Mac's VPN to the mini PC, which had stopped.
- 2026-12-10, "Yes, send", to "Send the answers: stream 33 is the commentary, replace the filed film?".
- 2026-12-10, after the first look in Jellyfin: "After refreshing metadata, it played the commentary audio by default,
  and no subtitles. But there is an option for English subtitles present, as well as the main audio".
- 2026-12-10, on why Jellyfin played the stereo track first: "This might be a side effect of the old copy having been
  tested before, and my leaving it off with the stereo track selected."
- 2026-12-10, "Label commentary", to "Which change do I send for the Dolby Digital 2.0 track?".
- 2026-12-10, "Yes", to "After a rescan, does [`fama-05`] play with only the Atmos audio track?".
- 2026-12-10, "tomorrow", to "When do we start sitting 2?".
- 2026-12-11, "let's go": sitting 2 starts.
- 2026-12-11, "Signed in": at the mini PC's own screen.
- 2026-12-11: File Explorer on the mini PC opened the share "just fine without any login prompt".
- 2026-12-11, "Back in": signed out of Windows on the mini PC and in again.
- 2026-12-11, "Restart it": a plain restart of the mini PC by the controller, then the owner's own sign-in.
- 2026-12-11: "the net use command says it completed successfully": the share connection made by hand in an elevated
  prompt.
- 2026-12-11, "Disc is in": `walk-06`.
- 2026-12-11, "[`walk-03`] is in".
- 2026-12-11, "[`ctrm-01`] is in".
- 2026-12-11, "back": the cable is in again.
- 2026-12-11, "I don't know", to whether they own a disc with two real cuts.
- 2026-12-11, "Yes, [`cuts-01`]": item 2 runs that day on `cuts-01`.
- 2026-12-11, "It's in": `cuts-01`.
- 2026-12-11, "Keep both", to what should happen to the old test file at `ctrm-01`'s library path.
- 2026-12-11: four screenshots of `ctrm-01`'s film page in Jellyfin, with no word; then "played", to whether the new
  version also played.
- 2026-12-11, "Yes, send. Ensure `lazymkv` is capable of sending these using the way Jellyfin expects these format
  differences to be encoded into the name", to the three answers of `cuts-01`'s sheet.
- 2026-12-11, "Yes, they both play": Jellyfin for `cuts-01`.
- 2026-12-11, "Start now", to when the whole-disc copy sitting should run.
- 2026-12-11, "Yes, set it", to "May I set direct_candidates_max to 0 now, and back to 4 once the disc is ejected?".
- 2026-12-11, "It's in": `pixelogic-03`.
- 2026-12-14, "Done": the guided run at the mini PC.
- 2026-12-14, "Fine as it is", to "How did the guided run read, with no last 'are you sure' question?".
- 2026-12-14, "Yes, plays", to "Does <the film> show once in Jellyfin's test library and play?".
- 2026-12-14, "Leave all", to "Leave everything the run left as it is, with `retention_days` at 30?": nothing is
  removed, and `retention_days` stays 30.
- 2026-12-14, "Yes, then mark", to "Mark it ready myself once the notes are pushed, reviewed and CI is green?": it
  covers marking the pull request ready for review only, with no merge.
- 2026-12-14, after the pull request was marked ready, the owner asked for the open rulings as questions and answered
  fourteen of them, each with the recommended answer:
  - "Accept as run", on AC-1 and T37-E5 (OR-1).
  - "Accept as known limit", on AC-2 (OR-2).
  - "Design a fix next", on AC-3, the share login after a restart (OR-3).
  - "Yes, at sign-in", on AC-3, the task's trigger (OR-4).
  - "Fix the sentence", on AC-4 (OR-5).
  - "Accept the limit", on AC-5 (OR-6).
  - "Note it in the README", on AC-6, Jellyfin after a replace (OR-7).
  - "No", on AC-6, whether the order of versions matters (OR-8).
  - "Leave it", on AC-7 (OR-9).
  - "Start with no window", on AC-8 (OR-10).
  - "New words", on AC-9 (OR-11).
  - "Leave it a note", on AC-10 (OR-12).
  - "Leave it", on AC-11 (OR-13).
  - "Accept all", on AC-12 and the rulings T37-E1 to T37-E4 and T37-E6 to T37-E10 (OR-14).

The owner accepted the execution rulings T37-E1 to T37-E10 on 2026-12-14 (T37-E5 by OR-1, the others by OR-14) and
ruled on every finding below.

## Rulings

Each ruling has what was decided, why, and what it costs if it is wrong. The plan's rulings are given with how the run
applied them.

### The plan's rulings (T37-R1 to T37-R15)

- **T37-R1 (the zip).** The release artifact of the head after Task 1, checked against `SHA256SUMS`. Applied: Release
  run 48603161860 on `7eec979`. CI on `7eec979` passed on Linux and Windows, and its macOS job was cancelled with no
  step run, which the owner accepted; CI on `8113562`, whose tree equals the zip's, then passed on the three systems.
- **T37-R2 (the order).** Kept, with item 4 made on the third of item 2's candidates, before item 2's own disc.
- **T37-R3 (the cable's moment).** Five minutes into the second title's rip, out for ten minutes. `ctrm-01` had one
  title, so the pull came in its only rip, as the ruling provides for that case. The pull came later and lasted longer
  than the ruling's five and ten minutes: 434 s (7 min 14 s) into the rip, and the cable was out for 13 min 2 s.
- **T37-R4 (item 4's notification).** As question 2's answer says: the engine's own record counts for `waiting`.
- **T37-R5 (the watcher).** Ran; it copied `state.json` while the job waited and was removed after.
- **T37-R6 (item 5's lever and disc).** Held: the first candidate, `pixelogic-03`, planned copy at title confidence
  0.60. `auto_threshold` was not touched.
- **T37-R7 (item 2's disc).** `walk-06`, then `walk-03`, then `ctrm-01`; none planned two feature titles. Item 2 then
  ran on `cuts-01`, proposed by the controller from the owner's collection list and chosen by the owner ("Yes,
  [`cuts-01`]"); T37-E5 kept its job although it did not plan `multiple_features`.
- **T37-R8 (the change after filing).** It asked for an answer that writes no label. The proposal `audio 8=drop` was
  changed to `audio 8=commentary`, which writes a label, because the label is the owner's own hearing, not a made-up
  one; the owner chose it.
- **T37-R9 (`copy_hash_errors`).** No real copy printed `MSG:5079`, so the shape pinned by Task 1 was not met. It stays
  a known limit.
- **T37-R10 (a candidate that plans otherwise).** Applied to `walk-06` and `walk-03`. Each `failed` notification
  arrived.
- **T37-R11 (the settings).** `retention_days` 30 for the whole run; `direct_candidates_max` 0 only from 16:52 to
  18:12:28 on 2026-12-11, with the drive empty at both changes.
- **T37-R12 (the third failed job).** Discarded on the owner's "All three".
- **T37-R13 (the install script).** The mini PC's copy differed and was replaced by the repository's file.
- **T37-R14 (identity and title roles together).** Not covered (AC-5). The limit stays.
- **T37-R15 (an open identity point).** `cuts-01`'s sheet had a list. The controller read it from `review --json`
  and proposed `identity=2` with the two title answers; the owner's "Yes, send" approved them.

### The execution rulings on the run (T37-E1 to T37-E7)

All are accepted by the owner: T37-E5 by OR-1, the others by OR-14.

- **T37-E1 (the engine is at fault).** Task 1's comparison tests found that a copy-mode job with a title not wanted
  kept its dataset copy pending for good (see "What this pull request delivers besides the run"). It is fixed in this
  pull request before any disc, with a focused test first. Why: pull request 6 already had the rule for which titles
  have a staged file, and the plan's Task 1 says a fix is its own task with its test first. If wrong: a title's tuning
  data is left out of the dataset. Its first rule (`staged_titles`) was replaced by T37-E3.
- **T37-E2 (a sixth comparison test).** The reordered copy (`movie-direct-copy-reordered`) is compared too. Why: the
  plan's Review Focus names a title with another number in the copy than on the disc, which the brief's scenario did
  not give. If wrong: one more test than the plan names.
- **T37-E3 (which titles the dataset copy takes).** The plan's titles, in plan order, whose record `has_staged_file`
  (T36-E21), with a second focused test for a title extracted and then not wanted. Why: it is the engine's own rule
  for "has a staged file", and it keeps such a title's evidence as direct mode keeps an unwanted title's. If wrong: a
  title with a `rip_index` and no tuning folder would keep the copy pending, a case no flow reaches as far as read.
- **T37-E4 (the installed zip stays).** The zip is the build of the merge commit `07fb736`. Main was merged into the
  branch, so the Mac's tools and its whole run are of the same tree, and a head whose merged tree equals `07fb736`'s
  needs no new install. Why: a merge of main changes no file of the built tree, and agent mode step 3 does nothing
  while `menu_agent_command` is empty. If wrong: one more install before sitting 1.
- **T37-E5 (`cuts-01`'s job is kept).** It planned `identity_ambiguous`, not `multiple_features`. Why: design part
  14.2's item 2 asks that both cuts are ripped, the job is held once, both file and Jellyfin shows two versions, and
  says that if a disc plans otherwise "another unsure disc is taken and the difference recorded"; this disc does all of
  that, and no disc known to us plans `multiple_features` with live lookups. The difference: the hold asks the film's
  identity, and the cuts' names come from the disc, so "the owner names them" becomes "the owner confirms or changes
  them" if the sheet offers it. If wrong: the owner rules that a titles point must be seen on a real disc; this job
  still stands as the evidence for two editions filed from one disc, and the titles sheet stays proven on stand-ins.
- **T37-E6 (sitting 3 across 17:30).** Sitting 3 started before 17:30 and ran across it, against the plan's "ends
  before 17:30 or starts after it". Why: the owner said "Start now" knowing it runs into the evening, no restart was
  pending, and the restart of 2026-12-10 came at 19:14, so waiting for 17:30 bought little. If wrong: a restart during
  the copy ends the engine and the hand-made share connection; the owner runs `net use` again, the task is started,
  and the copy is made again (about an hour lost). No restart came.
- **T37-E7 (the spec's two other share-drop sentences).** Besides the three rows of the plan's Step 3, the spec's two
  other sentences that said a share drop is "not yet verified (EXP-04: not run)" (section 10.4, on whether
  `makemkvcon` exits after a share drop, and section 18's network cost) are amended in place and marked too. They say
  only what was seen once: with the network cable pulled at the mini PC, `makemkvcon` exited with code 0 after
  470.1 s, and other ways a share can drop are not verified. `cache_mb`'s own "not yet verified" stays: the run did
  not measure it. Why: with only the three rows amended, the spec would contradict itself on the same fact. If wrong:
  two sentences to put back.

### The process rulings (T37-E8 to T37-E10)

All are accepted by the owner (OR-14).

- **T37-E8 (the task review's minor findings).** The eight Minor findings of the review of these notes went to the
  same fix round as its two Important ones. Why: most are facts in notes for a public repository, each a one-line
  change, and a known wrong fact should not be pushed and fixed later. If wrong: a larger fix for the scoped
  re-review; any left open would have gone to the whole-branch review.
- **T37-E9 (where the run's private recordings go).** The recordings of the run are kept in a folder of the private
  evidence clone, two levels above any job folder, not as top-level job folders, and are not pushed without the
  owner's word. Why: the dev tools read the clone's top-level folders, and the copy trial's T36-E11 showed that a
  rip-shaped folder one level down is counted. If wrong: one move inside the private clone.
- **T37-E10 (which CI run's counts these notes give).** The whole-branch review's wording fixes were committed only
  when CI's run on `ade85e8` had ended, and "Tests" gives that run's counts. Why: a push cancels the run in progress
  on the branch, and the counts of the last head's own run can never be written into that head. If wrong: the counts
  given are of the head before the last wording fixes; no code and no test differs between the two.

## Findings for the owner's ruling

Each finding is kept as it was put to the owner, with the owner's ruling of 2026-12-14 after it.

- **AC-1. Item 2 ran on a disc from the owner's collection, held for identity, not for cuts (T37-E5).** All three
  recorded candidates (`walk-06` and `walk-03` with `multiple_features`, `ctrm-01` with `title_ambiguous`, each from
  structure alone) plan one title with the disc database's answers. So
  `multiple_features` was never seen on a real disc, and the titles point of an unsure two-cuts disc stays proven on
  stand-ins. `cuts-01` showed two cuts named by the disc's labels, filed as two versions of one film. The choice:
  accept item 2 as run, or ask for a titles point on a real disc later. Ruled: OR-1, "Accept as run".
- **AC-2. Item 4's `compare-job` ends with exit 1 and 3 differences** (the path's copy label ` 2` and the `copy`
  field), all from the "keep both" answer. That is the known limit T32-E12: the replay does not look at the library.
  The pass sentence asks for no difference on each filed job. The controller recommended "keep both" to the owner
  without first checking the known limits; with "replace" the comparison would have had no such lines, as sitting 1
  showed. `compare-job` and the replay were not changed during the run. The choice: accept the three lines as the known
  limit, or have the replay take the library facts (a change of the dev tool). Ruled: OR-2, "Accept as known limit".
- **AC-3. Since a Windows update the elevated half of the logon has no usable saved login for the share.** The mini PC
  restarted on 2026-12-10 at 19:14, not at 17:30, installing the 2026-12 security update, with no restart pending at
  16:52. Afterwards the engine was down (its task has no trigger, so it does not come back at a logon) and, once
  started, could not reach the share: error 1326 for the three roots. A program at limited level in the owner's session
  reads the share and the saved logins; an elevated one, like the engine (its task runs at the highest level, as MakeMKV
  needs), lists no saved login (Windows error 1312) and cannot store one. An unlock, a sign-out and sign-in, and a plain
  restart with the owner's own sign-in each left it so. The Windows cause is not known; the update is the only change
  seen. So the plan's "the owner is asked to log on there, and the job resumes" did not hold, twice over. Sittings 2 and
  3 ran on a connection the owner made by hand with `net use` in an elevated prompt; it lasts until the next sign-out or
  restart, and Windows used it again after the cable came back. lazymkv's own stored share credential (design part 6.1)
  cannot be stored on this build by `secret set`, which runs through the elevated engine. The choice: how the engine
  gets the share after a restart (a stored credential written from the limited side, a connection made at each start, or
  the owner's step after each restart), and whether the engine's task gets a trigger. Ruled: OR-3, "Design a fix next",
  and OR-4, "Yes, at sign-in".
- **AC-4. A waiting job's sentence names the failed rip.** While `ctrm-01`'s job waited for the share, its message
  read `MakeMKV reported the title failed (exit code 0)`, which says neither that the share is gone nor that the job
  waits. In the code this is the rip's own sentence, left standing: `rip_outcome` (`crates/tools/src/makemkv.rs`)
  writes it for a run whose summary says the title failed and classes the failure by the staging share's health
  (here `Output`), and the engine's owner thread stores a step's message as the job's message when the job enters a
  waiting state. Sentence 13 of pull request 5 (`<root> does not answer (<why>)`) is added only by the steps T35-R14
  lists, and the rip is not among them; only a rip the engine itself ends for a lost share gets sentence 8. Pull
  request 5's notes do not say what the sentence should be for a rip MakeMKV failed itself. And after two runs the
  title's `attempts` reads 1: in `rip_title` (`crates/engine/src/steps.rs`) the count is raised only when a rip ends
  `Ripped`, so a run that failed, for any class, is not counted. The choice: leave both, or give a waiting rip a
  sentence that names the share. Ruled: OR-5, "Fix the sentence".
- **AC-5. T37-R14 is not covered.** On `cuts-01` both title answers equalled what stood, so they were dropped by design
  (a word equal to what stands gives nothing), no title override was recorded, and `compare-job` ran on a job with an
  identity answer only. The known limit "identity and title roles together" stays. Only a cut name other than the
  disc's would have covered it. The choice: accept the limit, or cover it later with a job answered with a cut name
  that differs from the disc's. Ruled: OR-6, "Accept the limit".
- **AC-6. Jellyfin after a replace, and the order of versions.** After a replace at the same path Jellyfin kept the old
  file's stream list until a metadata refresh, and playing with a stream of the old list failed; it may also keep a
  viewer's earlier track choices (the owner's reading; not tested). And for `cuts-01` Jellyfin listed the Theatrical Cut
  first, where the controller had forecast the Extended Cut first (alphabetical, by Jellyfin's page). Which version
  Jellyfin plays by default is not settled by the screenshot. The choice: whether lazymkv should ask Jellyfin to rescan,
  or tell the owner, after a replace; and whether the version order matters. Ruled: OR-7, "Note it in the README", and
  OR-8, "No".
- **AC-7. Item 5's plan named 2 candidate titles, not 1, and the film filed with no edition name.** The disc database
  names a second main movie with no edition: the same stream without the playlist's chapters. Before the copy the plan
  named the playlist title "Theatrical Cut"; the owner's `f` answered plain film, so the file name has no edition. The
  choice: leave it, or keep a playlist's edition name when the owner answers "film". Ruled: OR-9, "Leave it".
- **AC-8. The engine's console window can be closed at the desktop.** On 2026-12-11 the engine stopped at 09:46:33
  with "engine stopped", most likely because its window was closed while the owner opened the elevated prompt. Not
  asked. The choice: leave it, or start the engine with no window. Ruled: OR-10, "Start with no window".
- **AC-9. The `NOT_WANTED_LINE` met for real.** Pull request 6's open point 3: `job.log` says `its rip is kept` for
  `pixelogic-03`'s title that was never extracted, where no rip exists. The choice is pull request 6's point 3: new
  words for a title that was never extracted, or leave it. Ruled: OR-11, "New words".
- **AC-10. A commentary kept as a plain track.** `fama-05`'s Dolby Digital 2.0 track is an audio commentary by the
  owner's ear; the engine kept it with the note `possible_commentary` and no review reason. The owner's label now
  records it, for the tuning of the audio rule. The choice: leave it as a note, or let such a note raise a review.
  Ruled: OR-12, "Leave it a note".
- **AC-11. `subtitle_ambiguous` stays on a filed job.** `fama-05`'s filed job's `status` and `decide.json` still carry
  the reason, approved. The choice: leave it, or leave an approved reason out of `status`. Ruled: OR-13, "Leave it".
- **AC-12. The rehearsal's two differences.** `compare-job` on phase 2's filed `fama-05` job found two settings an
  older build could not have written (`direct_candidates_max`, `menu_agent_command`). The controller read them as a
  pass. The choice: accept them as explained. Ruled: OR-14, "Accept all".

## The owner's rulings of 2026-12-14

On 2026-12-14, after the pull request was marked ready, the owner asked for the open rulings as questions and answered
fourteen of them in the app. Every answer was the recommended one. Nothing of OR-3, OR-4, OR-5, OR-10 and OR-11 is
built in this pull request: they are later work, not tied to a phase. Only OR-7 is done here, by a sentence in the
README.

- **OR-1 (on AC-1 and T37-E5): "Accept as run".** Item 2 stays passed as it ran. The question that asks the owner to
  name the cuts stays proven on stand-ins.
- **OR-2 (on AC-2): "Accept as known limit".** Item 4's three comparison lines are accepted as the known limit
  T32-E12. Nothing changes.
- **OR-3 (on AC-3, the share login): "Design a fix next".** It becomes its own small task: first a trial on the mini
  PC of which way Windows allows (the engine connects at each start with its own stored login, or a login is stored
  from the non-elevated side), then the build. Until then the owner runs `net use` in an elevated prompt after a
  restart or a sign-out.
- **OR-4 (on AC-3, the task's trigger): "Yes, at sign-in".** The engine's task gets a sign-in trigger. It is a
  standing change on the mini PC, made at the next install.
- **OR-5 (on AC-4): "Fix the sentence".** A job that waits for the share will say that the share does not answer. The
  `attempts` count stays as it is. A small later pull request.
- **OR-6 (on AC-5): "Accept the limit".** T37-R14 stays a known limit, proven on stand-ins only.
- **OR-7 (on AC-6, after a replace): "Note it in the README".** No code change. The README says to refresh the item
  in Jellyfin after a replace.
- **OR-8 (on AC-6, the order of versions): "No".** The order of versions in Jellyfin does not matter to the owner.
  Nothing to do.
- **OR-9 (on AC-7): "Leave it".** Answering "film" files a plain film with no edition name.
- **OR-10 (on AC-8): "Start with no window".** The task will start the engine hidden: a small change to the start
  script, in effect at the next install.
- **OR-11 (on AC-9): "New words".** A title that was never extracted will get its own log line. A small later pull
  request.
- **OR-12 (on AC-10): "Leave it a note".** No review is raised. The owner's label feeds the tuning of the audio rule.
- **OR-13 (on AC-11): "Leave it".** An approved reason stays in `status`.
- **OR-14 (on AC-12 and the rulings T37-E1 to T37-E4 and T37-E6 to T37-E10): "Accept all".** They stand as recorded.
  T37-E5 is accepted by OR-1.

## Known limits

- **What cannot be provoked.** No read error, no stall, no hung `makemkvcon` and no deletion for space happened for
  real in the run (`read_errors` empty on every title). They stay accepted on stand-ins, and the first real one is
  recorded when it happens (design part 14.2).
- **`copy_hash_errors` (T37-R9).** The replay never adds the reason, so a real copy with `MSG:5079` would compare as
  different in `/decision/decision/reviews` and `/decision/decision/disposition`. Task 1 pins that shape. No real copy
  has printed `MSG:5079`.
- **Identity and title roles together (T37-R14).** Not covered by a real job (AC-5); accepted as a limit (OR-6).
- **A replay of a collision job (T32-E12).** It cannot reproduce a copy-labelled path (AC-2); accepted as a known
  limit (OR-2).
- **A title never extracted is not compared.** `compare-job` prints `not compared: title <key> has no decide.json`.
- **`waiting` over a pulled cable.** It cannot arrive; the engine drops it after three attempts and nothing sends it
  later. Only the engine's own record shows it.
- **Free RAM at `cache_mb` 1024 and a NAS-to-NAS remux** (the rest of experiment 4) were not measured.

## What happened besides

- **The Mac lost its way to the mini PC** for a while in sitting 1 (its VPN had stopped). The engine went on by
  itself; the owner turned the VPN on.
- **Home Assistant's history needs both filter options off.** The first read after the discards used the default
  filter (significant changes only), which hides an automation's runs, so it proved nothing. Read again with the
  filters off, from 17:00Z, it shows no run at the discards. The result stands.
- **A disc was in the drive before the install.** The engine takes a disc in a drive at its start as an arrival; on the
  owner's "Eject it for me" a one-off script opened the tray.
- **The share's free space read lower** after two cancelled rips' folders were deleted than before them; the NAS
  counts freed space late. Not followed.

## What the run left

- **Share, staging root:** four job folders, 488.5 GB: `fama-05` 134.3 GB (the rip 68.2, the replaced file 64.5),
  `ctrm-01` 95.2 GB, `cuts-01` 115.3 GB, `pixelogic-03` 143.7 GB (the whole-disc copy 81.1, the extract 61.8). The
  engine deletes each by itself when its 30 days end.
- **Share, tuning root:** `dataset` grew from 2.8 GB to 11.8 GB, `recordings` from 0.05 GB to 0.14 GB.
- **Test library:** `fama-05` 64.4 GB (in place of the earlier file), `ctrm-01`'s second version 70.8 GB, `cuts-01`'s
  two files 111.1 GB, `pixelogic-03` 60.8 GB.
- **Mini PC:** the acceptance zip's tree installed in place of phase 2's; `retention_days` 30 (7 before; design Z18
  says 30 from the acceptance on); six job folders of the run (about 90 MB); four remembered files (65 KB), one for
  each filed disc; `C:\lazymkv\tmp\pr7-p3` (the zip, `retention30.json`, `copy0.json`, `max4.json`,
  `awaiting-share-state.json`); the owner's hand-made connection to the share in the elevated half, until the next
  sign-out or restart.
- **Share free:** 39.05 TB (39.78 TB before the run).

On 2026-12-14 the owner answered "Leave all" to "Leave everything the run left as it is, with `retention_days` at
30?". So nothing was removed on the share or the mini PC, `retention_days` stays 30 (design Z18), and the engine
deletes each staging folder by itself when its 30 days end.

The run left the mini PC so: the engine up, its task `Running` with one engine process, no `makemkvcon`, the drive
empty, 13 jobs (8 `Filed`, 5 `Discarded`), nothing active.

## What is left for phase 4

From the design (part 17) and the spec (section 16, row 4):

- episode roles, season answers and TV filing, and with them which show a TV job is (T34-E27); TheDiscDB-mapped TV and
  season sessions;
- a TV plan in copy mode, which is copied and held and can until then only be kept or discarded (T36-R20);
- naming cuts automatically, and cuts as editions;
- A2's TV half.

2026-12-16: phase 4's pull request 2 (krcm0209/lazymkv#72) built TheDiscDB-mapped TV filing, season sessions and A2's
TV half; its notes are `docs/phase4/known-tv.md`. Season answers, episode roles on the sheet and which show a TV job is
are phase 4's pull request 3.

Not tied to a phase: the five pieces of later work the owner ruled on 2026-12-14, none built in this pull request: the
share login after a restart (OR-3), the task's sign-in trigger (OR-4), the waiting rip's sentence (OR-5), the engine
started with no window (OR-10) and the words for a title never extracted (OR-11). Also not tied to a phase: a second
extraction from a kept copy (T36-R21); a DVD in copy mode (T36-R25); a replay that takes the library facts (T32-E12) or
adds `copy_hash_errors` (T37-R9); the rest of experiment 4; and the design's "no phase yet" items (timing pairing and
menu-map labels on the sheet, answers saved between sittings, forcing copy mode for one disc, the message texts of the
three uncaptured failure classes, the text rule's tuning on `fama-05`).

## Tests

The whole run on the Mac:

```
env CI=1 cargo test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge
```

`cargo` here is the Mac's prefix: `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH"
LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`. This pull request adds no layer-2 test.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `5b96bcc` (Task 0) | 4308 | 0 | 5 |
| Task 1, before the fix | 4311 | 2 | 5 |
| Task 1, after the fix and its second round (`7eec979`) | 4316 | 0 | 5 |
| Main merged, `8113562` | 4381 | 0 | 5 |
| These notes | 4381 | 0 | 5 |
| These notes with the whole-branch review's fixes | 4381 | 0 | 5 |

Task 1's two failures before the fix were its own tests 4 and 5, which waited for the dataset copy that T37-E1 found
stuck. The jump at `8113562` is main's agent mode step 3. `Cargo.lock` did not change in this pull request.

CI on `8113562` (run 48612094577, the head before these notes): every check passed, the guards, the crate notices,
the OCR models, CodeQL, and the Release run's package, FFmpeg build and smoke. Its three test jobs, each job's test
steps together: ubuntu-24.04 4423 passed, 0 failed, 5 ignored; macos-latest 4384 passed, 0 failed, 5 ignored (12 min
59 s); windows-latest 4497 passed, 0 failed, 13 ignored.

CI on `ade85e8` (run 49351714356, these notes before the whole-branch review's wording fixes, T37-E10): ubuntu-24.04
4670 passed, 0 failed, 5 ignored; windows-latest 4743 passed, 0 failed, 13 ignored. The other checks passed, except
the macos-latest job: it was cancelled after 15 minutes because GitHub gave it no runner, so it ran no test, and the
run is shown as failed. A pull request's run builds GitHub's merge commit with main, and main had gained `26691b3` by
then, so these counts include that commit's tests (247 more on Linux and 246 more on Windows than on `8113562`). CI on
the later commits is shown on the pull request.
