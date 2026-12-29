# Phase 4, pull request 5: acceptance

These are the notes of pull request 5 of phase 4, pull request krcm0209/lazymkv#80 (a draft while the run lasted),
branch `phase-4-acceptance`. It was cut on 2026-12-20 at `dd33a191` (main `a75adedd` and the plan). The design is
`docs/superpowers/specs/2026-12-15-phase-4-design.md` ("the design"), parts 14 and 15.2, and the plan is
`docs/superpowers/plans/2026-12-19-phase-4-pr5-acceptance.md` ("the plan"). The notes of the earlier pull requests are
`docs/phase4/known-tv.md` (2), `docs/phase4/tv-on-the-sheet.md` (3), `docs/phase4/titles-left-out.md` (the extra one)
and `docs/phase4/cuts-and-leftovers.md` (4). These notes are written for the owner and for whoever builds phase 5.
"Ruling" below means a decision with its reason and its cost if it is wrong. The plan's rulings are named T45-R1 to
T45-R15 and the rulings made while the work ran T45-E1 to T45-E21. The findings are numbered F1 to F16, in the order
they were found. The run was recorded in a ledger in the git-ignored folder
`.superpowers/sdd/2026-12-19-phase-4-pr5-acceptance/`; these notes carry everything of it that matters. The private
recordings of the run (job folders, listings, tool output) are kept out of this repository.

The owner answered the plan's four questions on 2026-12-20 with "Yes, as recommended". The run took four sittings:
sitting 1 on 2026-12-22 and 2026-12-23, sitting 2 on 2026-12-23, sitting 3 on 2026-12-24, and sitting 4 on 2026-12-24
(stopped at a fault) and 2026-12-25.

Discs are named by slug, or by their kind where no committed file gives them a slug. "The 2026 set" is a season on two
UHD discs that TheDiscDB does not know. Times are in UTC, marked `Z`.

## What was accepted

The five items of design part 15.2, on real discs, on the mini PC, from the release workflow's zips, filing into the
test library with its Shows folder, with `retention_days` 30:

| Item | Disc | Result | `compare-job` | Notifications |
|---|---|---|---|---|
| 1 a mapped Blu-ray | `the-office-2005-s3d3-bluray` | passes (sitting 1), one hold | no difference | three of three |
| 2 a mapped UHD season disc | a UHD season disc | passes (sitting 3), no hold | no difference | two of two |
| 3 an unknown season | disc 2 of the 2026 set | passes on one disc (sitting 2) | no difference | three of three |
| 4 a film that looks like TV | `jard-02` | passes (sitting 4), after a fix | no difference | not all read (T45-E16) |
| 5 a change after filing | item 1's job, twice | passes (sitting 1) | no difference | two of two |

Three points of the pass rule need a word:

- **Item 3 ran on one disc, not two.** The set has only two discs and the first was filed on 2026-12-18. The owner
  ruled "Disc 2 alone". "Two discs ripped before either is reviewed" was not shown on real discs. It stays proven on
  stand-ins, which departs from the design.
- **Item 4 failed at its first try,** by a fault in lazymkv's index guard (F12). The fault was fixed in this pull
  request, the fix was installed, and the job was sent `retry` and filed by itself.
- **Item 4's last two notifications were not read in Home Assistant** (T45-E16). The engine sent them and recorded no
  refusal.

Nothing was found written outside the engine's staging and tuning folders, its own data folder and the test library.
Each sitting ended with a listing of the four roots and a check of every path in the job's `state.json`,
`transitions.jsonl` and `job.log`: every share path is under one of the four roots, and every local path is in the
release tree, the engine's data folder or a program folder that is run and not written to.

The last listing, taken after sitting 4 filed, against the one before the run: four new job folders under the staging
root, one a sitting; four new folders under each of the tuning root's two; one new film folder in the test Movies
folder; and in the test Shows folder two new shows and three more files in the 2026 set's folder. Nothing else.

The order was T45-R2's: the rehearsal, item 1 with item 5, item 3, item 2, item 4. The fifth sitting, for the cut
pre-fill, was not needed (see "The cut pre-fill").

### Which build each item ran on

Three zips were installed, because two faults were fixed during the run. Items 1, 3 and 5 ran on `c6e57d72`, item 2 on
`1d1d3418`, and item 4 was planned and failed on `1d1d3418` and filed on `2967c083`. Items 1, 2, 3 and 5 were not run
again on the last build.

Two commits of code came after the last zip, from the whole-branch review (`bc71a08e` and `1cef99e0`). No item ran on
them, and the mini PC still runs the zip of `2967c083`.

### What this pull request delivers besides the run

- **Four fixes of lazymkv, each with its test first:**
  - A title that a database named keeps its episode name when the owner changes another title of the job (`dfbc7841`,
    F2), and only while the show is the same (`bc71a08e`, from the whole-branch review).
  - A share call leaves the running calls before its answer is heard (`c6e57d72`, F4).
  - A title of one chapter verifies against a file with no chapter list (`1d1d3418`, F11).
  - The index guard counts out a title that MakeMKV added and then skipped (`4b8d72d2`), and refuses a title list it
    cannot number (`2967c083`) (F12).
- **Seven `compare-job` tests on stand-ins** (`58472381`, `crates/fake-tools/tests/compare_job.rs`), the shapes the
  run met for the first time: an unknown TV job answered on its sheet; the next disc of its season, ripped before the
  first was answered; an answered TV job changed and changed back; the same on a mapped job; a mapped job with a
  two-episode title; a disc planned as TV and answered as a film; and a film of three alike titles planned by its TMDb
  match. All compare with no difference.
- **Steadier tests.** The comparison helper requires a `decide.json` for every wanted title (`d41beb00`), and a scan
  of the stand-in waits for a record that the test answered itself (`1d4150d4`, T45-E7).
- **The whole-branch review's small points** (`1cef99e0`): two comments of the chapter check, and a guard test for a
  line with no number.
- **These notes**, and the closing amendments of the design (part 15.2), the spec (6.2 steps 6 and 7, 8.9, 9.4, section
  16 row 4 and section 17 rows 2 and 4), experiment 2's report, the notes of pull requests 2, 3 and 4, and the README.

## The zips

Each zip is `lazymkv-0.0.0-windows-x64.zip` from the `lazymkv-release-dry-run` artifact of the Release run on that
head (T45-R1). CI was green on the three systems for each head before its zip was installed. Each zip's SHA-256
equalled its line in the run's `SHA256SUMS` on the Mac, and was read back equal on the mini PC.

| Head | Release run | Installed | SHA-256 |
|---|---|---|---|
| `c6e57d72` | 50677229822 | 2026-12-20 | `0d3bb099deb1aabd3f3946e94e5efd64a9c8990bf17bb4f45da277d103ca7cc8` |
| `1d1d3418` | 51613327590 | 2026-12-24 | `79b12097b11c8e25107eb291060ce91a2076d24d22cf159f963c0402fc03a21c` |
| `2967c083` | 51661723956 | 2026-12-24 | `7cb270819cd77515b90db5da65e647ddb0de6431b4f72d8b37ae629be37f57d6` |

Each install was asked and had the owner's yes. Each time the engine was stopped with `lazymkvctl stop`, and
`engine-task.ps1` with `-Zip`, `-Sha256` and `-AcceptWritableBuild` ended `ENGINE-TASK-DONE status=ok`. After each,
`status` listed the same jobs in the same states with no problem, the settings were unchanged, and the self-test's
twelve checks were ok. Before the first install the mini PC's copy of `engine-task.ps1` differed from the repository's
file and was replaced by it.

At the third install the failed job's disc was still in the drive. The restarted engine started no new job for it, as
the spec's 10.3 says, so `retry` could use the disc.

## The rehearsal, without a disc (2026-12-20)

- **Old records.** The new build listed all 17 jobs of the builds before it (9 `Filed`, 5 `Discarded`, 3
  `NeedsReview`) with the same state each and no problem. `engine.log` names no folder that could not be read.
- **Settings and self-test.** `retention_days` 30, `direct_candidates_max` 4, `auto_threshold` 0.85,
  `keep_tuning_evidence` on, the four roots set and distinct, `menu_agent_command` empty. Twelve checks, twelve ok,
  `tv_root` among them.
- **The stored season.** `sessions` listed the season of 2026-12-18: open, one disc, episodes 1 to 3 of 6. The owner
  confirmed on 2026-12-22 that Jellyfin shows the test Shows library with the three episodes ("Yes, it shows").
- **The old filed TV job** (T45-R11), disc 1 of the 2026 set, filed by main `bc73967b`'s build. Its sheet reads as
  `lazymkv review document v3`, held `filed`, with four episode items: three with the numbers 1, 2 and 3, and one
  standing as not wanted. `compare-job` with the new build's outputs: exit 0, no difference.

## Item 1: `the-office-2005-s3d3-bluray` (sitting 1, 2026-12-22)

- **The plan.** The job was created at 13:51:08Z. Kind `tv` from `discdb`, mode `direct`, identity step `discdb_one`
  at 0.95, title confidence 0.98, no review reason. Exactly six titles to rip, all episodes of season 3: one title
  with episodes 12 and 13, and one each with 14, 15, 16, 17 and 18. The 27-minute extra was not among them.
- **The rips.** Six rips, each verified at the first attempt with no read error, in about 32 minutes. The disc was
  ejected with `disc_done` at 14:24:09Z.
- **The hold.** 14:39:04Z, `needs_review`, for one reason, `commentary_detected`, with one question: the second
  English track of episode 16. `episode_unlisted` was not raised. This was the first real season answer that check has
  read.
- **The answer.** The owner said "Commentary". Sent at 17:10:41Z as `--answer "t03-00005 audio 3=commentary" --yes`,
  exit 0, `Accepted`. This answer drops the track, which the controller had described wrongly to the owner (F8). The
  owner then chose "Leave it dropped".
- **Filed** at 17:30:18Z with `filed`. Six files in one season folder, 31.65 GB, one of them named for two episodes.
  The stored season reads season 3, one disc, episodes 12 to 18 of 23, open.
- **Jellyfin.** "Yes, all good", to whether season 3's episodes 12 to 18 show with their names and one plays.
- **`compare-job`** with the plan and six decides: `compare-job: no difference`, exit 0.
- **Notifications.** `disc_done`, `needs_review` and `filed`, each in Home Assistant's history at the engine's time.

ITEM 1 PASSES: it filed after one hold for a track reason that one answer settled, which the design allows.

## Item 5: the change after filing (sitting 1, 2026-12-23)

On item 1's job, as the answer to question 3 says. TheDiscDB had mapped the job, so this shape was new. The title of
episode 17 was given the free number 19, and then its right number back (T45-R3).

- **The first change.** On the owner's "Yes, send it", at 01:16:13Z: `--answer "t04-00006 episode=19" --yes`, exit 0,
  `Accepted`, `queued to file again`. Filed again at 01:35:57Z with `filed`. The file moved from `S03E17` to `S03E19`
  with a new name, in the same folder and with the same size. `job.log` has one line that starts `t04-00006: deleted
  the job's earlier file`. The other five files kept their names, and each was replaced by a file of the same name and
  size (F9). The stored season read episodes 12 to 16, 18 and 19.
- **Jellyfin.** "Yes, all good", to whether episode 19 shows in place of 17 and plays.
- **The second change.** On the owner's "Yes, send it", at 13:25:27Z: `episode=17`. Filed again at 13:45:09Z with
  `filed`. All six paths equal those of the first filing. The changed title's file takes TMDb's name of the episode,
  which equals the name the first plan had, so there is no difference to record. The stored season reads 12 to 18
  again.
- **Jellyfin.** "Yes, all good", to whether episodes 12 to 18 show again, with 17 back and no 19.
- **`compare-job`** after the second change: `compare-job: no difference`, exit 0. The saved plan now names the owner
  as the source of the kind (F10).
- **Notifications.** The history of the sitting holds five runs in order: `disc_done`, `needs_review`, `filed`,
  `filed`, `filed`.

ITEM 5 PASSES.

## Item 3: disc 2 of the 2026 set (sitting 2, 2026-12-23)

### The discs

The owner's first answer took discs 2 and 3 of the set. Asked how many discs the set has, the owner said "Only two".
Two ways were put: disc 2 alone, or the set started over with disc 1 ripped again. The owner ruled "Disc 2 alone". So
one unknown disc was run after disc 1, which had filed five days before on an older build. The parts of the plan that
need a second held job (Task 4, Steps 3 and 7) were not run.

### The run

- **The plan.** Kind `tv` from `tmdb_match`, no map from TheDiscDB, mode `direct`, identity step `tmdb_one` at 0.9,
  title confidence 0.6, reason `tv_unmapped`. Six titles to rip: three with the suggested episodes 4, 5 and 6, and
  three with no number. The numbers start after disc 1's last stored episode.
- **The rips.** 92 minutes. The three episodes took 23.7, 24.7 and 20.6 minutes. The three other titles, of one
  chapter each (3.1, 3.6 and 4.5 minutes), were each ripped twice, because the check of the chapter count failed on a
  good rip (F11). `disc_done` and the eject at 16:13:08Z.
- **The hold.** 16:47:02Z, `needs_review`, reasons `tv_unmapped` and `verify_failed`. The sheet named season 1 and
  suggested episodes 4, 5 and 6, each with a fitting length. It offered the other three titles as not wanted, by the
  picture rule. It also carried three warnings about the rip of those titles, all false.
- **The plan's rule for a fault** is a fix, a new zip and the disc again. The owner was asked and answered the sheet
  on the installed build instead. The three false warnings were about titles offered as not wanted, so the filed
  result is the same.
- **The guided run.** The owner answered the sheet at the mini PC with `lazymkvctl review`, from a command file that
  was removed afterwards. Approved at 20:52:31Z.
- **Filed** at 21:30:13Z with `filed`: three files, 64.14 GB. The stored season reads season 1, two discs, episodes 1
  to 6 of 6. It closed by itself, because the season was complete.
- **Jellyfin.** "Yes, all good", to whether season 1's episodes 1 to 6 show with their names and one of 4 to 6 plays.
- **`compare-job`**, with the plan and three decides: exit 0, `compare-job: no difference`, and three lines `not
  compared: title <key> has no decide.json`, for the titles answered as not wanted. It ran with the development tool
  of the build that made the job (`c6e57d72`), since the fixed build raises no `verify_failed` and would differ.
- **Notifications.** `disc_done`, `needs_review` and `filed`, each at the engine's time.

### The guided run, measured

The sheet listed six titles. The owner changed none of the three suggested numbers. Three titles were offered as not
wanted, and the owner left all three so (T45-R15). That is the suggestions' order, and Enter on a `not wanted?` line,
seen on a real disc. The plan expected two guided runs. There was one, since there was one disc.

How long the sheet took, and how it read: not given. Asked at the close on 2026-12-25, the owner said: "I'm not super
concerned about this since we will eventually build a UI using GPUI and also have rich notification options. Users
should likely not need to interact via the terminal when all is said and done." So the time of a guided run, about a
minute in the design, was not measured on a real disc.

ITEM 3 PASSES on one disc, by the owner's ruling "Disc 2 alone".

## Item 2: a UHD season disc that TheDiscDB lists (sitting 3, 2026-12-24)

The first candidate passed the first check (T45-R5), so no second one was needed.

- **The plan**, 36 seconds after the disc was detected (17:35:37Z): kind `tv` from `discdb`, mode `direct`, identity
  step `discdb_one` at 0.95, title confidence 0.98, no review reason. Two titles, episodes 1 and 2 of season 1.
- **The rips.** 37.4 minutes at 14.0 MB/s and 22.5 minutes at 15.1 MB/s, each verified at the first attempt with no
  read error. MakeMKV printed no slow-write message. `disc_done` and the eject at 18:36:27Z.
- **Filed** at 19:30:56Z with `filed`, with no hold and no command, 1 h 55 min after the disc went in. Two files,
  50.75 GB. A new stored season holds one disc with episodes 1 and 2, open.
- **Kept in each file:** the video (HEVC, 2160p, with Dolby Vision), the English TrueHD Atmos track and one English
  subtitle track.
- **Jellyfin.** "Yes, all good", to whether episodes 1 and 2 show with their names and one plays.
- **`compare-job`** with the plan and two decides: `compare-job: no difference`, exit 0.
- **Notifications.** `disc_done` and `filed`, each at the engine's time. No `needs_review` and no `failed`.

The titles have 11 and 8 chapters, so this disc did not try the fix of F11.

ITEM 2 PASSES.

## Item 4: `jard-02` (sitting 4, 2026-12-24 and 2026-12-25)

### The plan and the first try

- **The plan**, 28 seconds after the disc was detected (19:53:10Z on 2026-12-24): kind `movie` from `discdb`, mode
  `direct`, identity step `discdb_one` at 0.95, title confidence 0.98. One title to rip, `t00-00800`, the feature,
  5767 s. No review reason. This is T45-R6's first path: TheDiscDB knows the disc and its kind wins.
- **The failure.** At 19:56:30Z the job ended `Failed`, class `Unknown`, with `the index guard found t00-00800 moved
  three times`, and `failed` was sent. The engine had started the rip three times, with a new scan before the second
  and the third, and had stopped each run at the saving message, so nothing was written. The disc had not changed. The
  guard's rule was wrong for it (F12).
- **The sitting was stopped,** as the plan says. The owner left the disc in the drive.

### The fix and the retry

The fix was built with its tests first, reviewed, and pushed on the owner's "Yes, push". Its zip was installed on
"Yes, install". On "Yes, retry" the job was sent `lazymkvctl retry` at 19:22:45Z on 2026-12-25 (T45-E13).

- **The guard on the real disc.** One run of `makemkvcon`, not stopped. Its output holds five `MSG:3307` lines, one
  `MSG:3309` and one `MSG:5015`, and no `MSG:3308`. There was no rescan.
- **The rip.** 45.3 minutes, 45.64 GB, 16.8 MB/s, verified at the first attempt with no read error and 35 chapters
  of 35. `disc_done` and the eject at 20:08:20Z. MakeMKV printed its slow-write message (`MSG:2008`) once, 36.8
  minutes into the rip. It is in no other rip output kept from the run.
- **Filed** at 21:00:02Z with `filed`: no hold, no sheet, and no command after the retry. One file of 43.15 GB in one
  new folder under the test Movies folder. Nothing was added under the test Shows folder and no season was stored.
- **Jellyfin.** "Yes, all good", to whether the film shows once and plays in 4K with sound.
- **`compare-job`** with the plan and one decide, by a tool built at `2967c083`: `compare-job: no difference`, exit 0.
- **Notifications.** The engine sent `failed` (2026-12-24), `disc_done` and `filed` (2026-12-25), in that order. Home
  Assistant's history shows a run for `failed`. For the two of 2026-12-25 it was **not read**, because the connection
  to it was gone from the session (T45-E16). `engine.log` has no line for a refused notification.

### The disc's captured scan without its database answer

TheDiscDB knew the disc, so the kind rule and the film answer were tried on the Mac, on the disc's captured scan alone
(the plan's Task 6, Step 9), with `lazymkv-dev plan` built at `2967c083`.

- **The film answer on a TV plan: shown.** With no database answer the plan is `tv` from `structure`, with
  `identity_unknown` and `tv_unmapped`. With the owner's film answer handed in, it is a `movie` plan whose kind is
  from `owner`, with one title the feature and no review.
- **The kind by a TMDb match: NOT shown on this disc.** With TMDb's answers of this sitting the plan is again `tv`
  from `structure`, not `movie` from `tmdb_match`. The saved search has no result, because the disc's own name carries
  a format phrase that the cleaning does not remove (F15, T45-E15). This half stays accepted on stand-ins and tests.

ITEM 4 PASSES: the disc ended as a filed film, by T45-R6's first path.

## The cut pre-fill

**Accepted on recorded scans and stand-ins, not on a real disc.** `lazymkv-dev plan` at `d41beb00` ran over 23
recordings with their database answers. Two plans hold two or more features, and in both the disc names the cuts. No
plan holds two rivals that nothing names (T45-R7: count 0). So the plan's Task 7, a fifth sitting, was skipped, as the
last paragraph of design part 15.2 allows. `jard-02` had no sheet, so the sheet's lines about TMDb's running time were
not seen on a real disc either.

## The owner's answers to the plan's questions (2026-12-20, "Yes, as recommended")

1. **Which two discs does item 3 take?** Discs 2 and 3 of the 2026 set. Replaced on 2026-12-23: the set has "Only
   two", and the owner ruled "Disc 2 alone".
2. **Who types the review answers?** The chat, with item 3's sheets as guided runs by the owner at the mini PC, timed.
3. **Which filed job does item 5 change?** Item 1's job.
4. **How is the plan run?** Subagent-driven, with a fresh reviewer.

## The owner's words

Each answer as the ledger has it, with its date and what it answered.

- 2026-12-20, "Yes, as recommended": the plan's four questions.
- 2026-12-20, "Yes, install when green": the first install.
- 2026-12-20, "find out why, fix it, and push": the Ubuntu test that failed in CI (F4).
- 2026-12-20, "CI is green".
- 2026-12-22, "Yes, it shows": Jellyfin's test Shows library before the run.
- 2026-12-22, "Disc is in", and "Commentary", on episode 16's second track.
- 2026-12-22, "Leave it dropped": that track, once the owner knew that the answer had dropped it.
- 2026-12-22, "Yes, all good": Jellyfin after item 1.
- 2026-12-22, in the evening, "Yes, send it": the first change of item 5.
- 2026-12-23, "Yes, all good", "Yes, send it" and "Yes, all good": Jellyfin, the second change, Jellyfin.
- 2026-12-23, "Only two", and then "Disc 2 alone": item 3's discs.
- 2026-12-23, "Disc is in", "Sheet is sent" and "Yes, all good": sitting 2.
- 2026-12-24, "Yes, push", "CI is green" and "Yes, install": the second build.
- 2026-12-24, "Stop being vague about which discs are which": in the chat each disc is named by its real title from
  then on. In this repository it is named by slug or kind.
- 2026-12-24, "Disc is in" and "Yes, all good": sitting 3.
- 2026-12-24, "Disc is in", "Yes, push", "CI is green" and "Yes, install": sitting 4 and the third build.
- 2026-12-25, "Yes, retry" and "Yes, all good": sitting 4 again, and Jellyfin after it.
- 2026-12-25, "Leave all (Recommended)": nothing of what the run left is removed.
- 2026-12-25, "Neither (Recommended)": T45-R14's two sentences are not built.
- 2026-12-25, on how the guided run read and how long it took: the words quoted under "The guided run, measured".
- 2026-12-25, "Accept all four (Recommended)": the four fixes (F2, F4, F11, F12).
- 2026-12-25, "All six (Recommended)": the six later changes (F1, F6, F8's first point, F9, F14, F15).
- 2026-12-25, "Leave all five (Recommended)": the five observations left as they are (F3, F5, F7, F10, F13).
- 2026-12-25, "Accept all (Recommended)": the execution rulings T45-E1 to T45-E16.
- 2026-12-27, "Yes, push both": the push of these notes with the review's commits, and of one more commit of
  documents with CI's counts.
- 2026-12-27, "Yes, commit": the run's private recordings as one commit in the private evidence clone, not pushed.
- 2026-12-27, "CI is green", and then "Record two counts (Recommended)": the macOS job had no runner (see "Tests").
- 2026-12-27, "Later work, test first (Recommended)": F16.
- 2026-12-27, "Accept all (Recommended)": the narrowing of F2's fix and the execution rulings T45-E17 to T45-E20.
- 2026-12-27, "Post and mark ready (Recommended)": the pull request's final text, and marking it ready for review.

## Rulings

### The plan's rulings (T45-R1 to T45-R15), and how the run applied them

- **T45-R1 (the zip).** Applied three times, each on a head whose CI was green.
- **T45-R2 (the order).** Kept.
- **T45-R3 (item 5's two changes).** On item 1's job, 17 to 19 and back.
- **T45-R4 (item 3's discs).** Settled by the owner as disc 2 alone. TheDiscDB did not know it.
- **T45-R5 (item 2's candidates).** The first candidate was mapped.
- **T45-R6 (item 4's three paths).** The first path. Of the two rules it leaves to other proof, the film answer was
  shown on the captured scan and the kind rule stays on stand-ins.
- **T45-R7 (the cut pre-fill).** Count 0, so recorded scans and stand-ins.
- **T45-R8 (who answers).** One guided run; the other answers went through the chat.
- **T45-R9 (the settings).** No setting changed during the run.
- **T45-R10 (a candidate that plans otherwise).** Not needed.
- **T45-R11 (the TV job already filed).** Read and compared in the rehearsal, with no difference.
- **T45-R12 (the sessions in a comparison).** Kept. No `sessions.json` was edited or copied by hand.
- **T45-R13 (both discs before either sheet).** Not applied, since there was one disc.
- **T45-R14 (two new sentences).** Asked at the close. The owner's answer: "Neither (Recommended)". Both stay known
  limits.
- **T45-R15 (a title that is not an episode).** Met on disc 2 of the 2026 set: three titles offered as not wanted, and
  left so.

### The execution rulings (T45-E1 to T45-E21)

The owner accepted T45-E1 to T45-E16 as recorded on 2026-12-25, and T45-E17 to T45-E20 on 2026-12-27 ("Accept all
(Recommended)" both times). T45-E21 was answered by the owner the same day.

- **T45-E1.** The comparison of a changed mapped job sends what `lazymkvctl review` sends: every title as it stands,
  one changed. Why: the sheet is the only client. If wrong: one test's payload.
- **T45-E2.** The fault F1 is not fixed here (it is fixed since 2026-12-27). Why: no path of the acceptance reaches it.
  If wrong: a later client meets a job that ends `Failed` after an accepted answer.
- **T45-E3.** A title whose answered episode equals the plan's keeps the plan's episode name (F2). Why: the change of
  one episode should move one file. If wrong: one small commit to take out. Narrowed after the owner's answer to the
  same show only (T45-E19).
- **T45-E4.** A plan made again with the owner's title answers names the owner as the source of the kind, so the test
  of a film planned by its TMDb match asserts `tmdb_match` on the first plan and `owner` on the saved one. If wrong:
  one test.
- **T45-E5.** A test of two unknown discs that sometimes failed under load now records the film answer it was waiting
  for. If wrong: one line.
- **T45-E6.** T45-E3's rule is one function, called by the plan and by the filing decision. Why: the decision dropped
  the name a second time. If wrong: the same commit to take out.
- **T45-E7.** Two new tests failed on Windows because the stand-in scan did not wait for a record the test had
  answered itself. Fixed in the test support, not in the engine. If wrong: the Windows job fails again and shows it.
- **T45-E8.** The fault F4 is fixed here, although this branch had not touched that code. Why: the owner asked for the
  failure to be found, fixed and pushed. If wrong: for an instant two threads can exist for one share root.
- **T45-E9.** The controller's own error: the answer `commentary` drops a track, and the owner had been told that it
  keeps and labels it (F8). The owner's words on the track: "Leave it dropped". The two points it raises are ruled
  under F8.
- **T45-E10.** A scan count of one chapter is met by a file with no chapter entry or with one; every other count stays
  exact (F11). If wrong: a title that lost its one chapter for another reason would pass.
- **T45-E11.** A small notification server of another piece of work ran on the mini PC beside the engine from the
  evening of 2026-12-23, so through sittings 3 and 4. It touches no setting, task, folder or drive of the engine. If
  wrong: an unexplained slow rip or share failure has one more possible cause; none was seen.
- **T45-E12.** The index guard counts out a title that was added and then skipped (F12). If wrong: a rip of a wrong
  index, which the rip's verification then refuses.
- **T45-E13.** After a failure in the rip the way back is `retry`, not the plan's `rip-again`. Why: the job had not
  left its disc phase, where `rip-again` is refused. If wrong: nothing is lost. Sent on the owner's "Yes, retry".
- **T45-E14.** The index guard reports a mismatch when it cannot number the title list, and counts two skips of one
  name twice (F12). If wrong: a disc with an unreadable number fails after three tries, with a message. No recorded
  log has one.
- **T45-E15.** That a TMDb match did not decide the kind on `jard-02`'s captured scan is right by the design as
  written, so it is recorded and not fixed here (F15). If wrong: a gap of the spec is left where the owner would have
  wanted a fix in this pull request.
- **T45-E16.** Item 4's notifications of 2026-12-25 are recorded on the engine's evidence, since Home Assistant's
  history could not be read. If wrong: a notification that Home Assistant accepted and did not show goes unseen here.
- **T45-E17.** The whole-branch review ran before the push of these notes, not after it as the plan's Task 9 has it, so
  that one push carries the notes and the review's fixes and CI runs once. If wrong: nothing; CI's counts are read on
  the final head either way.
- **T45-E18.** The plan's limit of 120 columns is kept in these notes and in every wrapped file. The amended table rows
  and one-line paragraphs of the spec and the README's table row are longer, as those files already are. If wrong: those
  lines to wrap.
- **T45-E19.** The whole-branch review's fault is fixed in this pull request, although the owner had accepted F2's fix
  as built an hour before. Why: this branch introduced it, and it files a wrong name with no hold. If wrong: code after
  the acceptance that no item ran on, and a build on the mini PC that does not have it.
- **T45-E20.** The older case, an answer with the show alone, is fixed with it under the same condition. Why: a failing
  whole-job test showed it, and the two ways of answering another show would otherwise file different names. If wrong: a
  behaviour of pull request 3 changed that this plan did not ask for; one condition to take out.
- **T45-E21.** The push of the commit with CI's counts was held and the owner asked, because the macOS job had been
  cancelled without a runner while the owner's word was "CI is green". Why: a push is approved on what is true. If
  wrong: one more question. The owner's answer (2026-12-27, "Record two counts (Recommended)"): the two counts are
  recorded and the job is not run again.

## Findings, with the owner's rulings

Four of these are faults of lazymkv that are fixed in this pull request (F2, F4, F11, F12). One is a fault that this
pull request left open (F1); it is fixed since 2026-12-27. One was read in the code and not tested in this pull request;
a test then showed it, and it is fixed (F16). The others are observations.

The owner ruled on F1 to F15 on 2026-12-25, in four answers: "Accept all four (Recommended)" for the four fixes,
"All six (Recommended)" for six later changes (F1, F6, F8, F9, F14 and F15), and "Leave all five (Recommended)" for
five observations (F3, F5, F7, F10 and F13). The fourth answer accepted the execution rulings. The owner ruled on F16
on 2026-12-27. Nothing of the later work is built in this pull request.

- **F1. A change that names one title of an unanswered job is accepted and then fails (T45-E2).** Seen on stand-ins on
  2026-12-20: the request `refinalise` with one title, on a job that TheDiscDB mapped and nobody has answered, is
  accepted, and the job ends `Failed` with `the owner's Assign titles does not name title 0`. `lazymkvctl review` always
  names every title, so it cannot cause this. Why it matters: another client, such as phase 5's app, could. The choice:
  have the engine refuse or complete such a request before another client exists, or leave it. Recommended: fix it
  before phase 5's app sends its first answer. The owner's ruling (2026-12-25, "All six (Recommended)"): later work, to
  be done before phase 5's app sends its first answer.

  Fixed on 2026-12-27, with its tests first: the engine completes such a request. The cause was one missing step. An
  approval and a `refinalise` pass the same check, which accepts a show's answers that leave out a title whose line
  stands (T43-R11, T43-E55), and an approval then names every such title as it stands before it saves. A `refinalise`
  saved the answers as they were sent. It now goes through the approval's own function (`named_answers`). Why complete
  and not refuse: the check already says that these answers are enough, a title whose numbers a database gave needs no
  word from the owner, and one request then means the same before and after filing. What cannot be completed is refused
  as before, and nothing is saved: a show's title whose line is a suggestion or empty (sentence 20), and a film's sheet
  with a title left out (T34-R8, sentence 14). The requests that carry title answers are `approve` at the gate,
  `approve` after a copy (a title left out is not wanted, T44-R19) and `refinalise`; a test pins each.
- **F2. A change after filing renamed files the owner had not changed (T45-E3, T45-E6; fixed, `dfbc7841`).** Seen on
  stand-ins: on a mapped job, changing one episode's number made every other file lose the name TheDiscDB gave it. A
  two-episode file lost its name, and a one-episode file took TMDb's. Why it matters: a small correction renamed good
  files. After the fix the five unchanged files kept their names through both changes of item 5. The choice: accept the
  fix, or take it out. Recommended: accept it. The owner's ruling (2026-12-25, "Accept all four (Recommended)"): the fix
  is accepted. After that answer the whole-branch review found that the fix as built also kept the name when the owner's
  answer names another show. `bc71a08e` narrows it to the same show (see "The whole-branch review"). The owner accepted
  the narrowing on 2026-12-27 ("Accept all (Recommended)").
- **F3. A TV job planned while a lookup still runs has no `sessions.json`.** Seen in CI on Windows, in the search for
  T45-E7's cause. The first plan is then made without the show's record, and nothing writes that file later. The engine
  and a replay read the same folder, so they agree. Why it matters: such a job's folder does not show which stored
  seasons were known. The choice: leave it, or write the file when the show is known. Recommended: leave it. The owner's
  ruling (2026-12-25, "Leave all five (Recommended)"): left as it is.
- **F4. A share call could hand out an old answer (T45-E8; fixed, `c6e57d72`).** Seen as one failed test on Ubuntu in
  CI. A call's answer was published before the call left the list of running calls, so a caller that asked just then got
  the answer of a call that had already returned. Why it matters: for a moment the engine could take a lost share for a
  reachable one. The choice: accept the fix, or take it out. Recommended: accept it. The owner's ruling (2026-12-25,
  "Accept all four (Recommended)"): the fix is accepted.
- **F5. Two like tracks were treated differently (observation a).** On `the-office-2005-s3d3-bluray` the titles of
  episodes 12 and 13 and of episode 16 each have a second English Dolby Digital 2.0 track. The commentary check raised a
  question for episode 16 only. The other title's track was kept with the note `possible_commentary`, and nobody was
  asked. Why it matters: a commentary can stay in a file unlabelled. The choice: leave it a note, as the owner ruled for
  phase 3's like case (OR-12), or have the question on one title ask about the like tracks of the job's other titles.
  Recommended: leave it, and use this disc's measurements when the audio rule is next tuned. The owner's ruling
  (2026-12-25, "Leave all five (Recommended)"): left a note; the measurements are kept for the next tuning of the audio
  rule.
- **F6. A two-episode file's name joins two names with nothing between them (observation b).** TheDiscDB gives the two
  names with a slash, and the slash is removed, so the file ends `S03E12-E13 - <first name><second name>.mkv`. This is
  as built (spec 8.9), and was seen on a real disc for the first time. Why it matters: the name is hard to read in a
  folder. The choice: leave it, or put a separator such as ` & ` in the slash's place. Recommended: a separator, as a
  small later change. The owner's ruling (2026-12-25, "All six (Recommended)"): a separator, as later work.

  Built on 2026-12-27, with its tests first: ` & ` takes the slash's place, so the file ends
  `S03E12-E13 - <first name> & <second name>.mkv` (spec 8.9). In TheDiscDB's public data (commit `b54d1922`), 192 episode titles have a range of
  episode numbers, and 59 of them have a slash: in 58 it stands between names, with spaces around it or without, and in
  one it is inside a word pair. The rule reads all 59 rightly. Of the other 13459 episode titles 16 have a slash, half
  of them inside the episode's own name, so a file of one episode is named as before. The limits:
  - The rule reads the slashes, not the names. When no slash has spaces around it and their number does not give one
    name to each episode, the name keeps the old form (`One/Two` for three episodes), and so does a slash without spaces
    before a lower-case letter. Two episodes that share one name with such a slash before a capital letter get ` & ` in
    it.
  - A file already filed keeps its name. Only a change sent to its job files it again, under the new name. A second rip
    of that disc finds no file at the new path, so it is filed beside the old file with no question.
  - A job decided by an older build and still held shows the old name on its sheet until its next decision, and is filed
    under the new one. `compare-job` over an older recording with such a title reports the two paths as a difference.
- **F7. A length that does not fit is only a mark (observation c).** The sheet marks the title of episodes 12 and 13 and
  the title of episode 18 as longer than TMDb's minutes. Both are right, and no reason was raised. Why it matters: it
  shows that the mark can be wrong about a right title, so it should not hold a job. The choice: leave it a mark, or
  give it a reason of its own. Recommended: leave it, as design call Z4-5 says. The owner's ruling (2026-12-25, "Leave
  all five (Recommended)"): left a mark.

  Changed on 2026-12-27, when the owner approved the phase 4b plan (PU-2): on a disc TheDiscDB maps, a title more
  than 50% longer or shorter than TMDb's minutes holds the job (`episode_length_off`), and under that it stays a
  mark. The count behind it, over TheDiscDB's public data (`lazymkv-dev guards episodes`): of 2,523 discs that would
  be filed by themselves without these checks, 63 have such a title. 6 of them are among the 1,977 whose every name
  is the listed episode's own, and 47 are not among those and are missed by the check of the names.
- **F8. The word `commentary` drops a track, and not every sheet says so (T45-E9).** The controller told the owner that
  the answer keeps and labels the track. It drops it. The guided question says `commentary (dropped)`, but the sheet
  printed without a terminal names the answer words and not what each does. No answer keeps a track and labels it a
  commentary. Why it matters: an answer sent from such a sheet can drop a track the owner wanted. The owner's words on
  the track itself: "Leave it dropped". The choice: (1) say what each word does wherever the answers are listed, or not;
  (2) add an answer that keeps and labels a commentary, or not. Recommended: do the first in phase 5's app, since the
  owner expects users not to need the terminal, and leave the second until it is wanted. The owner's ruling (2026-12-25,
  "All six (Recommended)"): the first point is later work, in phase 5's app. The second point was not put to the owner
  and stays as built.
- **F9. A change of one title files every title of the job again (observation e).** Each change of item 5 wrote all six
  files again: 20 minutes and 31.65 GB for one new number. The five others were replaced in place by files of the same
  name and size. This is as built. The controller had told the owner that the other files are not touched, and corrected
  it. Why it matters: a small change costs the time of a whole filing, and a player that holds any of the files open can
  make it fail. The choice: leave it, or have a later change file only the titles whose result differs. Recommended: the
  later change, not tied to a phase. The owner's ruling (2026-12-25, "All six (Recommended)"): later work, not tied to a
  phase.
- **F10. A changed job does not go back to `discdb` (observation f).** After the second change, back to the first
  number, the saved plan still names the owner as the source of the kind, with title confidence 1.0 and every title
  marked as remembered. The files' names are the same as at first. Why it matters: `kind_source` in a changed job no
  longer says that TheDiscDB mapped the disc. The choice: leave it, or keep the first source in the record. Recommended:
  leave it, since the owner did answer. The owner's ruling (2026-12-25, "Leave all five (Recommended)"): left as it is.
- **F11. A title of one chapter failed the rip's check (T45-E10; fixed, `1d1d3418`).** On disc 2 of the 2026 set three
  titles were ripped twice each, about 12 minutes more, and held with `verify_failed`: `chapters: expected 1, file 0`.
  MakeMKV 2.1.0 writes no chapter list for a title of one chapter, and the check wanted the exact count. Why it matters:
  good rips are made twice, and the sheet carries a false warning that the owner can only accept. The fixed build, run
  on that job's recorded files, verifies the three titles and changes nothing for a title of five chapters. **The fix
  has not met a real rip of a one-chapter title:** the titles of sittings 3 and 4 have 8, 11 and 35 chapters. The
  choice: accept the fix on the recorded files and the tests, or have the disc ripped again. Recommended: accept it, and
  record the first real one when it comes. The owner's ruling (2026-12-25, "Accept all four (Recommended)"): the fix is
  accepted on the recorded files and the tests. The first real rip of a one-chapter title is still to be recorded (see
  "Known limits").
- **F12. The index guard failed a disc on which nothing had moved (T45-E12, T45-E14; fixed, `4b8d72d2` and
  `2967c083`).** Before a rip saves anything, the guard checks that the planned title still has the number the scan gave
  it. It read the number in MakeMKV's `MSG:3307` line ("File X was added as title #N"). On `jard-02` MakeMKV adds one
  playlist as title 0 and then skips it as equal to another (`MSG:3309`), so the feature is added as title 4 and is
  title 3 of the scan. The guard called that a move three times, and the job failed. Over the 75 recorded logs that hold
  both a title list and `3307` lines, the old rule fails in 11, from two discs, and the corrected rule holds in all 75.
  All 2116 `3307` lines of 156 recorded logs carry a readable number, so the stricter half of the fix refuses none of
  them. Why it matters: on a disc of this shape every title added after the skipped one failed to rip, whatever the
  owner did. The fixed guard passed on the real disc. Experiment 2 had said that its disc had no duplicate titles. The
  choice: accept the fix, or ask for another disc of this shape first. Recommended: accept it. The owner's ruling
  (2026-12-25, "Accept all four (Recommended)"): the fix is accepted.
- **F13. A likely audio description was kept as a plain track (observation g).** On `jard-02` one of the two English
  Dolby Digital 2.0 tracks measures like an audio description. The rule keeps it with the note `possible_commentary` and
  asks nothing. This is phase 2's audio rule, not phase 4's, and nothing was changed. Why it matters: the film has a
  plainly named English stereo track that may be a description. The choice: leave it a note (OR-12), or let such a
  measurement ask. Recommended: leave it, and use the measurement when the audio rule is next tuned. The owner's ruling
  (2026-12-25, "Leave all five (Recommended)"): left a note; the measurement is kept for the next tuning of the audio
  rule.
- **F14. Only the last of the guard's stopped runs keeps its output (observation h).** The guard's second and third runs
  write over the title's `rip.txt`, so of the three stopped runs of 2026-12-24 only the third's output is kept. Why it
  matters: it is evidence for a fault like F12. Here one run was enough to find the cause. The choice: leave it, or keep
  each run's output under its own name. Recommended: a small later change, not tied to a phase. The owner's ruling
  (2026-12-25, "All six (Recommended)"): later work, not tied to a phase. **Done 2026-12-27:** before the guard's next
  run, the stopped run's `rip.txt` and the files beside it are renamed to `rip-stopped-1.txt`, then `rip-stopped-2.txt`,
  and `job.log` says so. `rip.txt` is always the last run's, so everything that reads it is unchanged; after three
  stopped runs it is the third's. The guard of an extraction from the disc's copy had the same fault with `extract.txt`,
  and it is fixed the same way (`extract-stopped-1.txt`). An output that cannot be renamed is written over as before,
  with a line in `job.log`; the title goes on.
- **F15. A format phrase in the disc's name made the TMDb search find nothing (T45-E15).** The disc's own name on
  `jard-02` is the film's name followed by a hyphen and a two-word format phrase with a trademark sign. Spec 8.1's
  cleaning removes only the format tags on its list, and this phrase is not on it, so TMDb was asked for the whole and
  answered nothing. Item 4 did not need the search, because TheDiscDB named the film. Why it matters: a disc like this
  that TheDiscDB does not know would be held as unknown. Of 13 disc-name files in the owner's recordings, 3 carry the
  phrase. The choice: leave it; or have the cleaning drop such a phrase and the sign; or search with the volume label
  when the first name finds nothing. Recommended: the cleaning, as a small later change with its test first. The owner's
  ruling (2026-12-25, "All six (Recommended)"): the cleaning, as later work with its test first. Done since as the first
  part of PU-14: `docs/phase6/untidy-disc-names.md`.

- **F16. A first plan with another show remembered took TheDiscDB's episode names (a fault; fixed after this pull
  request, with its tests first).**
  Found by reading on 2026-12-25, while the review's fault was fixed. A disc that TheDiscDB maps, planned for the first
  time while another show is remembered for it (a job discarded with its show remembered), appears to take TheDiscDB's
  titles with their names under the remembered show. The second reviewer read the same. The sheet would show the same
  names, since the remembered show is the plan's own identity. No test shows it and nothing was changed. Why it matters:
  it would be the wrong names of the review's fault on a rarer path, with no hold. The choice: leave it; or settle it by
  a test and fix it if the test shows it. Recommended: later work, with the test first. The owner's ruling (2026-12-27,
  "Later work, test first (Recommended)"): later work, with the test first.

  The tests were written on 2026-12-27, and they showed the fault: on the stand-in, a disc that TheDiscDB maps to one
  show, put in while another show was remembered for it, was filed by itself under the other show with the first show's
  three episode names. Now the map gives its names only when the show the owner gave, remembered or in review, is the
  one TheDiscDB names. Under another show each title keeps its season and numbers, and its file is named as on a disc no
  database maps. With the same show remembered every name stays. Three tests are at plan level, one of them on
  TheDiscDB's two records of a disc, and two are whole jobs whose filed names equal their sheet's. A consequence: when
  TheDiscDB's records have no TMDb ID, nothing says that its names are the given show's, so none is kept.

## The whole-branch review (2026-12-25)

One reviewer read the whole branch before the push (T45-E17). Its verdict: ready to merge with fixes, with no
Critical finding, two Important and six Minor.

- **The episode name under another show (Important; fixed, `bc71a08e`).** F2's fix kept a title's episode name whenever
  the owner named the title as it stood. It did not look at the show. On a disc that TheDiscDB mapped to one show, an
  answer naming another show would have filed the titles under the new show with the first show's episode names, while
  the sheet showed other names. An answer with the show alone did the same; that part is older than this pull request.
  Now a plan made again keeps an episode's name only while its TMDb identity is the same. Under another identity the
  episode keeps its season and numbers and is filed with the name the sheet shows. The tests came first: four at plan
  level, and two whole jobs on the stand-in whose filed names equal their sheet's. No job of the run was given another
  show, so no item of the run was on this path (T45-E19, T45-E20).
- **The time of the repeated rips (Important; corrected in these notes).** The draft of F11 said about 24 minutes. The
  job's record gives about 12.
- **The small points.** The rule above is now a sentence of the spec's 8.9. Two comments of the chapter check say what
  the check does since `1d1d3418`, and the index guard has a test for a `3307` or `3308` line with no number
  (`1cef99e0`). Two further lines were judged able to stay: the two readers of `MSG:3309`, and a `MSG` line of fewer
  than four fields, which fails safe.
- **The fix was reviewed again,** by a second reviewer on the two commits alone: every finding is addressed, and the fix
  broke nothing.
- **Seen while fixing, and left:** F16 above, and three consequences of the rule that are listed under "Known limits".
- **The owner's answer (2026-12-27, "Accept all (Recommended)"):** the narrowing and T45-E17 to T45-E20 are accepted.

## Open with the owner

Nothing waits for a ruling. On 2026-12-27 the owner ruled on F16, accepted the narrowing of F2's fix and T45-E17 to
T45-E20, and said to post the pull request's final text and to mark it ready for review. One point was not put to the
owner: F8's second, an answer that keeps a track and labels it a commentary. Merging is the owner's.

## Known limits

- **Two discs of a season ripped before either is reviewed** stay on stand-ins
  (`two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow`, and one of the seven new
  comparisons), by the owner's ruling on item 3.
- **The kind by a TMDb match on a film that looks like TV** stays on stand-ins (T45-E15). Sitting 2's plan did take
  the kind `tv` from a TMDb match on a real disc.
- **The two-rivals sheet with its proposal** stays on recorded scans and stand-ins (T45-R7).
- **Not met by any disc of the run,** so on stand-ins only: a TV disc copied whole, a DVD season, a disc with a
  play-all and no single episodes, and two shows on one disc.
- **The fix for a title of one chapter** has not met a real rip (F11).
- **Two sentences are not there,** by the owner's "Neither": a warning of the missing Shows folder at a copy hold
  (T44-E4), and a line that names the second hold of the one-line form (T44-E8).
- **The time of a guided run** was not measured on a real disc.
- **Angle titles.** No `MSG:3308` line is in any recording, so the index guard is not verified on a disc with angles.
- **Phase 0's reconciler still compares the chapter count exactly.** `lazymkv-dev reconcile` and `lazymkv-dev decide`
  therefore show `chapters=no` and exit 1 for a title of one chapter. The engine takes its review reasons from another
  check, so no job is held by it.
- **Two readers of `MSG:3309` take its names from different parameters.** On the real lines both agree. Left as it is.
- **A title answered as not wanted is not compared.** Its `decide.json` is removed with the answer.
- **Under another show, names follow the sheet and do not come back.** A two-episode file then has no name, as on a disc
  no database maps. A plan with no TMDb identity counts as another identity once the owner gives one. After an answer to
  another show is decided, answering the first show again gives TMDb's names, because the saved plan no longer holds
  TheDiscDB's.
- **A held mapped job given another show has no test of its own.** The two whole-job tests answer a filed mapped job,
  since the stand-in's mapped disc files by itself. A held job's approval runs the same decision.
- **The installed build does not have the review's fix.** The mini PC runs the zip of `2967c083`.

## What happened besides

- **No restart.** The mini PC did not restart during the run.
- **CI found two problems before the first install:** the test support on Windows (T45-E7) and the share call on
  Ubuntu (F4).
- **An unrelated notification server** ran beside the engine through sittings 3 and 4 (T45-E11).

## What the run left

As the ledger has it after sitting 4, on 2026-12-25:

- **Test library, Shows:** 14 files. Three are of 2026-12-18; the run added six (31.65 GB), three (64.14 GB) and two
  (50.75 GB). There is also one empty folder that was there before the run.
- **Test library, Movies:** one new film folder with one file, 43.15 GB.
- **Staging root:** the job folder of each of the four jobs, 38.1, 77.8, 52.5 and 47.0 GB by sitting. The engine
  deletes each by itself 30 days after its filing.
- **Tuning root:** four new folders under each of its two, 4.4 GB in all.
- **Stored seasons:** three. The 2026 set's is closed, with 6 of 6 episodes; the other two are open.
- **Mini PC:** the zip of `2967c083` installed, `retention_days` 30, no setting changed, 21 jobs (13 `Filed`, 5
  `Discarded`, 3 `NeedsReview`; those three are older than the run and were left alone), and `C:\lazymkv\tmp\pr5-p4`
  with the three zips.
- **Share free:** 38.33 TB (38.7 TB before the run).

The engine was left up, its task running, with nothing active and the drive empty.

On 2026-12-25 the owner answered "Leave all (Recommended)" to what to remove. So nothing was removed, `retention_days`
stays 30, and the library roots stay the test library's.

The private recordings of the run are one commit in the private evidence clone since 2026-12-27 (the owner's "Yes,
commit"), kept two levels above any job folder. It is not pushed without the owner's word.

## What is left for later

Since 2026-12-27 the main design gives these a place (its section 16): the real libraries (PU-7) in phase 5a, F8 in the
app's review page (in phase 5a since 2026-12-29), F9 and F15 in phase 6 (PU-13, PU-14). F16 has its own fix,
[krcm0209/lazymkv#85](https://github.com/krcm0209/lazymkv/pull/85). F1 (PU-9) is fixed, and F6 and F14 are built, since
2026-12-27.

- **The real libraries** (design Y4-2), with LIB-7's question about folder names. Phase 4 files into the test library.
- **Phase 5:** the desktop app and start at sign-in, with the app's review screen over the same document. **In that
  app:** each answer word says what it does (F8).
- **Not tied to a phase,** a small change with its test first: a change after filing files only the titles whose result
  differs (F9). Also the design's "no phase yet" items (part 18).
- **Done since,** each with its test first. F1, which was to be done before phase 5's app sends its first answer: the
  engine completes a change that names only some of a show's titles. F6: ` & ` stands between the two names. F14: each
  stopped run of the index guard keeps its output. F15: `docs/phase6/untidy-disc-names.md`. F16: a test showed the
  fault, and it is fixed.

## Tests

The whole run on the Mac, for the first three rows and the fifth, with the plan's command (`cargo test --workspace
--exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip real_mkvmerge --test-threads=2`). The fourth ran
`cargo test --workspace --locked --offline --no-fail-fast -- --test-threads=2`, without the two exclusions, so its
count is not one to one with the others.

| Stage | Passed | Failed | Ignored |
|---|---|---|---|
| The base, `dd33a191` | 5532 | 0 | 6 |
| Task 1, `7c7c79bc` | 5548 | 0 | 6 |
| The first build, `c6e57d72` | 5551 | 0 | 6 |
| The third build, `2967c083` (the wider command) | 5602 | 0 | 6 |
| The review's fixes, `1cef99e0` | 5571 | 0 | 6 |

On the second build, `1d1d3418`, only three crates were run on the Mac: `lazymkv-core` 2475 passed, `lazymkv-dev` 643
and `lazymkv-engine` 508, with none failed. CI ran everything on it.

CI on `c6e57d72` (run 50677229804), each job's test steps together: Ubuntu 5604 passed, 0 failed, 6 ignored; macOS
5554 passed, 0 failed, 6 ignored; Windows 5661 passed, 0 failed, 15 ignored. CI on `1d1d3418` was green on the three
systems.

CI on `2967c083` (run 51661723922), the last head before these notes, counted the same way: Ubuntu 5618 passed, 0
failed, 6 ignored; macOS 5568 passed, 0 failed, 6 ignored; Windows 5675 passed, 0 failed, 15 ignored.

After that head come these notes (`b7a9fc33`), the review's two commits (`bc71a08e` and `1cef99e0`), which add six tests
and one case, and the notes' closing commit (`a14226ac`).

CI on `a14226ac` (run 52141411853), counted the same way: Ubuntu 5624 passed, 0 failed, 6 ignored; Windows 5681 passed,
0 failed, 15 ignored. Each is six more than on `2967c083`. The macOS job has no count: it was cancelled 15 minutes after
the run began, with no runner and before any step, which is not a test failure. Every other check of that head passed.
The owner's answer (2026-12-27, "Record two counts (Recommended)"): the two counts are recorded and the job is not run
again. The Mac's own whole run on `1cef99e0` is the fifth row of the table above.

The commit that adds these counts and the owner's answers of 2026-12-27 comes after `a14226ac` and changes documents
only.
