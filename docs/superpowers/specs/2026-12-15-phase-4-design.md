# lazymkv phase 4: editions and TV

Date: 2026-12-15.
Status: the owner answered seven questions in the design conversation of 2026-12-15 (Y4-1 to Y4-7, part 2); the rest is the designer's, with every call listed in part 17 for the owner to check. The owner approved this document on 2026-12-15. The spec's amendments (part 16) are applied with pull request 1. Two calls, Z4-34 and Z4-35, were added after the approval, while those amendments were written and reviewed, with the sentences of parts 8.4 and 10 they correct and one clause of part 8.3 (a remembered decision's episode numbers); they are marked in part 17, and the owner accepted both on 2026-12-15.

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`; "the phase 2 design" is `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md`; "the phase 3 design" is `docs/superpowers/specs/2026-11-24-phase-3-design.md`; "the notes" are the files under `docs/phase3/`. Y4-1 to Y4-7 are the owner's answers of 2026-12-15 and Z4-1 to Z4-35 the designer's calls, both recorded here. The phase 3 design's Y and Z numbers keep their meaning.

## 1. Purpose

Phase 4 is spec section 16, row 4: cuts as editions; TheDiscDB-mapped TV; season sessions.

Why now. After phase 3 a film disc ends filed whatever lazymkv is unsure about. A TV disc does not: it is ripped, held, and can only be kept or discarded (the phase 3 design's Z12; `docs/phase3/unsure-discs.md`, T34-R10; `docs/phase3/whole-disc-copy.md`, T36-R20). `docs/phase3/acceptance.md` lists what phase 3 left for this phase: episode roles, season answers and TV filing, and with them which show a TV job is (T34-E27); TheDiscDB-mapped TV and season sessions; a TV plan in copy mode; naming cuts automatically and cuts as editions; A2's TV half.

Phase 4 makes lazymkv file TV discs, the ones TheDiscDB maps by themselves and the others with the owner's answer, and finishes the cuts.

## 2. The owner's answers of 2026-12-15 (Y4-1 to Y4-7)

- **Y4-1, a TV disc TheDiscDB does not know.** Suggest, and the owner confirms. The disc is ripped and held. The sheet lists each title with a suggested episode and a path to play; Enter accepts, or the owner changes a number. A disc TheDiscDB maps files by itself. No new source of evidence in phase 4: the dialogue evidence of spec 16's later-features item 2 stays later.
- **Y4-2, where it files.** The test library still. Phase 4 adds a test Shows folder beside the test Movies folder and is accepted there. Moving to the owner's real libraries is its own decision afterwards.
- **Y4-3, two cuts that nothing names.** Ask, but pre-fill. The job is still held. The cut whose length matches TMDb's running time is proposed as the film, the sheet shows how much longer or shorter the other is, and the owner types only the other cut's name. Nothing is filed under a guessed name.
- **Y4-4, the unit.** The disc. One disc is one job; its episodes are filed together or held together (part 5).
- **Y4-5, the order.** Known TV first, then TV on the review sheet, then cuts and leftovers, then acceptance (part 14).
- **Y4-6, acceptance.** The five real-disc items of part 15.2.
- **Y4-7, A2's second limit.** Kept. On 2026-11-24 the owner accepted it "until TV is built (phase 4)": a disc whose TMDb identity is a TV entry but which holds one long title is identified as a film that shares its name and passes the runtime check, at step 4, with no review. Asked again now that TV is built, the owner keeps it: it needs three coincidences at once, closing it would put a second record into the lookup chain, and a fix-after can now give such a filed film its show while the rip is kept (part 8.7).

The owner was told these calls in the conversation and raised no objection; they stay the designer's calls and are listed in part 17: a disc taken for TV can be answered as a film and the reverse (Z4-8, Z4-9), one TMDb match with a fitting running time overrules the structural guess of the disc's kind (Z4-10), one track answer covers every episode with the same tracks (Z4-11), and the order of the suggestions is measured before it is fixed (Z4-4).

## 3. Goals, non-goals and anti-goals

Goals:

- A TV disc that TheDiscDB maps goes from insertion to episodes filed under the Shows folder with no command, as a known film does.
- A TV disc it does not map is ripped, ejected and held (D1), and is settled from the terminal in about a minute: the show, the season, one line per title.
- The discs of a season can be put in one after another. Each unknown disc's suggestions start where the one before ended.
- No disc is left with only "discard". A disc lazymkv took for TV can be answered as a film, and a disc it took for a film as a show.
- A pair of cuts that nothing names costs the owner one typed name.

Non-goals (each has a later home in part 18):

- Dialogue evidence for an unknown TV disc, and splitting one title into episodes at chapters (spec 16, later-features item 2; Y4-1).
- The owner's real libraries (Y4-2): finding a film or a show that is already in a library under another folder name (the phase 2 design's LIB-7).
- Filing some episodes of a disc while others are held (part 5's approach B).
- More than one version of an episode. One file is filed per episode.
- A disc that holds both a film and episodes, or two shows. A job has one identity.
- New track rules. Spec 8.6 and 8.7 decide each episode's tracks as they decide a film's.
- Naming a cut from its length (Y4-3), and new rows in spec 8.3's label table.
- The app window (phase 5).

Anti-goals, which would make phase 4 a failure even if it worked:

- An episode filed under a number the owner never saw and no database gave. A suggestion made from the order of titles never files by itself: `tv_unmapped` and its 0.60 stand.
- A sheet that asks the same track question once per episode.
- A season session that blocks or misleads. A session only suggests. It never refuses an answer, never raises a review reason and never decides what is filed.
- A prompt that uses the tool's internal words (the phase 3 design's part 3).
- The title of one of the owner's discs in the repository.

## 4. Constraints

- The repository is public: no disc title, job ID, fingerprint, host, share or user name in it. Slugs only.
- `core` stays pure (RP19): no I/O, tested on recorded inputs on every OS.
- Every transition is persisted before its actions run (spec 10.1).
- The engine never overwrites a library file it did not create in the same job, never lists a library root, and deletes nothing inside a library root except what spec 7 names (part 8.7 adds one item).
- Nothing is fetched at run time except database answers (D17).
- TMDb's answers are kept in slim form with their fetch date and for six months at most (spec 8.1). A season session holds no TMDb text: IDs, numbers and fingerprints only.
- Over SSH the share is denied; only the engine, in the desktop session, reaches it.
- A job folder, a remembered file and a review answers file written before phase 4 still load.
- Builds and tests run on the Mac, and Windows is covered by CI; the mini PC runs real discs from a release zip.
- The frozen OCR paths (T5-R54) are not touched.

## 5. Approaches considered

**The unit that is held or filed: three choices.**

- *A, the disc* (chosen, Y4-4). One disc is one job, as for films. All its episodes are ripped, decided and then filed together, or held together. A season session is a small side record that the engine stores and hands to the planner. The review sheet gains a show, a season and one line per title. It reuses the engine, the review, fix-after and copy mode as built, and `core` already plans this way. Cost: one doubtful episode, say a commentary on two of six, holds the whole disc until the owner answers; part 8.5 keeps that to one answer.
- *B, each episode.* A disc with five sure episodes and one doubtful one files five and holds one. More lands without the owner, but the job's states, notifications, retention and fix-after are all per job today and each would need a per-title form: about twice the work, and a half-filed disc is harder to reason about.
- *C, the season.* The discs of a season collect into one job reviewed once at the end. Nothing files until the last disc, a job is keyed by one disc everywhere, and it breaks the walk-away after each disc (D1). Dropped.

**A TV disc TheDiscDB does not know: three choices.**

- *Suggest, the owner confirms* (chosen, Y4-1): part 8.
- *Dialogue matching too*: lazymkv would fetch reference subtitles for the season and match each title's text to an episode. It about doubles the phase, needs a provider whose terms nobody has read, and is unmeasured (spec 16, later-features item 2).
- *Known discs only*: an unknown TV disc stays held with only "discard". Dropped: three of the four discs it would strand are not TV at all (below).

**Two cuts that nothing names: three choices.** *Ask, but pre-fill* (chosen, Y4-3): part 9. *Name by length*: the longer cut is filed as "Extended Cut" by itself, which is wrong when it is a director's cut or an unrated cut. *Leave as built*: the owner answers with nothing proposed.

**The order: three choices**, all building the same five pull requests. *Known TV first* (chosen, Y4-5): the first build pull request already files most of the owner's TV discs, and the review work builds on stored sessions. *Cuts first*: a small quick win, but no TV disc files until the second build pull request. *Review sheet first*: it would be built before sessions are stored, and partly redone.

**What moved the choices**, gathered on 2026-12-15:

- TheDiscDB's public data repository holds a folder for 4 of the 5 TV sets on the owner's collection list of 2026-11-06, with 61 discs under the releases of the owner's kind. The fifth, a 2026 release, has no entry. Whether the owner's pressings are the ones recorded is known only when each disc is in the drive.
- MakeMKV's title order is not the episode order. Of the 5 mapped TV discs at hand with two or more episode titles (4 saved answers in `corpus/thediscdb-api` and the owner's `the-office-2005-s3d3-bluray`), the episodes are in title order on 3 and in the order of their source file names on all 5. On `the-office-2005-s3d3-bluray` the titles run episode 16, 15, 14, 12 and 13 together, 18, 17. That disc also holds a 27-minute reel of deleted scenes, which is episode-length. Five discs are not a measurement; part 8.3 asks for one.
- Of the four captured discs that planned as TV with no map on structure alone (the phase 3 design's part 5), three are films: `jard-02`, `jard-03` and `jard-04` each hold three feature-length titles of nearly one length, which spec 8.2 reads as three episodes. Today such a disc is ripped three times and can only be discarded. The fourth, `o11-bd-01`, is a TV disc: six titles of about 22 minutes and a season marker in its name.

## 6. What exists and what is new

| Piece | Exists (where) | New in phase 4 |
|---|---|---|
| The TV plan of spec 8.5: the mapped plan, the suggestions, play-all titles | `core::plan::tv`, `core::plan::kind` | the suggestions' order and marks (part 8.3); the kind's new sources (parts 8.4, 10) |
| Season sessions: the record, `find`, `suggest`, `assign`, `close` | `core::plan::tv`, as pure functions | stored by the engine and handed to the planner; released on discard; two commands (part 7.3) |
| Episode paths, multi-episode files, specials | `core::naming::tv_path`, `core::decision` | nothing in `core`; a Shows folder is set for the first time (part 7.1) |
| The show's record and its seasons | `clients`, the engine's lookup chain (the phase 2 design's part 8.2, A5) | the record is chosen again once the kind is known (part 7.4) |
| Answers: an identity of either kind, a season, an episode role | `core::remembered::Overrides`, `TitleRole::Episodes` | the engine and the sheet accept them (part 8) |
| The review document | `lazymkv review document v2`, film items; a TV job that cannot be filed gets `ONLY_DISCARD`, which is every TV job while `tv_root` is unset | v3: the show, the season, episode lines, proposals, grouped track points |
| Remembered TV roles | `core::remembered` | written for a TV job as for a film; a file that holds an identity alone (part 8.4) |
| Cuts as editions | `core::plan::movie`, `core::decision` (spec 8.4), `LibraryFacts`, the review's "named cut" (Z11) | the pre-fill (part 9) |
| Whole-disc copy | films (`docs/phase3/whole-disc-copy.md`) | a TV plan's sheet and extraction (part 11) |

Cuts as editions are therefore mostly built: phase 1 names and files them, phase 3's review lets the owner name one, and phase 3's acceptance filed two cuts from the disc's own labels as two versions of one film. TV is planned and named in `core` and fetched in `clients`, but nothing stores a session, the engine passes the planner no session, no run has set `tv_root`, and the review refuses a TV identity, a season and an episode role (T34-E27, T34-E12, T34-R10).

## 7. Known TV (pull request 2)

### 7.1 The Shows folder

`tv_root` exists as a setting with the checks of `movies_root`. Phase 4 sets it for the first time, to a Shows folder beside the test library's Movies folder (Y4-2). Partial files go to its `.lazymkv-partial`, the space checks already take the root of the plan's kind, and the self-test gains a probe of it when it is set (today it probes the staging, tuning and Movies roots only).

For an episode the engine reads the library once: whether the final path exists (`path_collision`). It makes no listing of the show's folder, since spec 8.4's edition facts are a film's (Z4-19).

As built in pull request 2 (2026-12-16): `tv_root` is always one of the self-test's checks, after `movies_root`, so there are twelve. Set, it is probed inside its `.lazymkv-partial` like `movies_root`; unset, the check passes and says `tv_root is not set; a TV disc is held until it is` (T42-R16). The notes are `docs/phase4/known-tv.md`.

### 7.2 The path of a mapped disc

1. Detect, fingerprint and job lookup, as for any disc.
2. Lookups: TheDiscDB by fingerprint answers with a series; its TMDb ID gives the show's record and the season answers (built in phase 2).
3. Plan: the kind is TV by TheDiscDB; every title it marks as an episode is planned, in episode order; play-all titles and extras are not (spec 8.5). Title confidence 0.98, identity 0.95 or 0.99, Direct mode.
4. Rip, verify, eject, `disc_done`.
5. File phase, per title as for a film: inspect, subtitle evidence where two or more English streams exist, the tuning pass, Decide by spec 8.6 and 8.7. Each title's final path is `tv_path`'s.
6. The gate. With no review reason the job goes on: each title is remuxed, verified and filed, and one `filed` notification is sent for the job.

A mapped job is held, as now, when a track rule raises a reason, when a final path exists already, or when a title has no path: TheDiscDB gave no season and the disc's name has none. Part 8 lets the owner answer each of these.

**An episode TMDb does not list (Z4-6).** TheDiscDB's numbers and TMDb's can disagree, for example disc order against aired order. A mapped plan in which the season answer is in hand and does not list an episode the plan names gets a new review reason, `episode_unlisted`, on the titles point, with the title's line open. Title confidence stays 0.98; the reason holds the job. Without this the episode would be filed under a number TMDb does not have, with TheDiscDB's name, where a media server that reads TMDb cannot match it, and nobody would have seen it.

`status`, `history` and the `filed` notification name the show and the range of episodes, in a plain sentence (Z4-24; the words are the builder's, read by the owner before pull request 2 is done).

As built in pull request 2 (2026-12-16): the owner answered the plan's question on 2026-12-15, so `episode_unlisted` is checked at Decide, title by title, and never at plan time. Before Decide the engine makes sure the season answer of every season the plan names is in hand, and while TMDb does not answer the job waits in `AwaitingLookup`. The reason is on the title's decision, which also holds what the sheet's line needs (an optional key `unlisted`, T42-E3). Until pull request 3 the sheet shows the point as open and not answerable, and `approve JOB` files the job as it stands (T42-R2). "In hand" is T42-R1's: a season the show's record does not list at all holds the title; a season whose answer holds no episode, and a record that lists no season, raise nothing. `status` and `history` name the show and the episodes in a new key of a TV job's row, `episodes`, and name only mapped or answered episodes, never an unknown disc's suggestions (T42-R18, T42-E20). The sheet's line writes `season 0` where that key writes `specials`.

### 7.3 Season sessions, stored

The record is `core`'s `SeasonSession`: the show's TMDb ID, the season, the fingerprints of the discs seen, each assigned episode with the disc and title it came from, TMDb's episode count, and whether it is closed. It is stored at spec 5's path, `%ProgramData%\lazymkv\sessions\<tmdb show id>-s<NN>.json`, with the format string `lazymkv session v1`, written as `state.json` is (a temporary file, a flush, a write-through replace).

**What a session is for.** It tells the planner and the sheet which season a disc with no season in its name belongs to, and at which episode an unknown disc's suggestions start. Nothing else reads it. It is advice (Z4-2): two discs that claim one episode meet at the library, where the second one's final path exists and raises `path_collision` as today.

**When it is written (Z4-1).** `core`'s first plan carries a session with the disc's episodes assigned only for a mapped disc whose identity is confirmed, and a plan made again after the rip keeps the earlier plan's session (`made_again`). So the engine does not write `Plan.session`. A new pure function in `core` works the sessions out from the plan in force: it takes the show's stored sessions and the plan's wanted episode titles, releases the disc's entries from every session of the show, and assigns each title's episodes to the session of its season, making one where none is stored. The engine writes its result at two moments, never at plan time:

- when a TV job leaves the gate towards filing: it passed with no hold, or its approval was accepted;
- when a fix-after on a filed TV job is accepted.

Because the disc's entries are released first, a disc moved to another season by a fix-after leaves nothing behind. A session is written when the answers are accepted, not when the files land, so that the owner can review the next disc of the season at once.

**When it is released.** When a job is discarded, its disc's entries are released from the show's sessions, by the same function's first half, `release`. A failed job keeps them until it is retried or discarded.

**The disc's own entries (Z4-25).** When suggestions are made for a disc, the entries its own fingerprint holds do not count as taken, so a disc ripped again is not pushed past its own episodes.

**Closing.** A session closes when every episode of TMDb's count is assigned (`core`, today). The owner can close or forget one: `lazymkvctl sessions` lists each session with its show, season, episodes taken of how many, and whether it is open; `sessions close ID` closes it; `sessions forget ID` deletes its file (Z4-17). An ID is the file's stem, `<tmdb show id>-s<NN>`. Closing matters only for a disc whose name gives no season: spec 8.5 takes the show's single open session for it.

**The replay (Z4-18).** The job folder keeps `sessions.json`, the show's sessions as the plan in force read them, beside the lookup answers the plan used. The relayed `plan --job` hands it to the `dev` library through a new `--sessions FILE`, so `compare-job` compares like with like.

As built in pull request 2 (2026-12-16), where it differs from the paragraphs above. A disc is released from every stored session, not only the show's (T42-R4). The engine writes at one persisted transition, a `DecisionDone` whose actions hold `CheckSpace`, which is also the re-decide after a restart (T42-R8). A discard does not release the disc when a newer job of the same disc with a TV plan is past the gate: that job's episodes are assigned again (T42-R9, T42-E21). A session file that cannot be read is skipped, logged and listed with its error, and fails no job (T42-R11); `sessions forget ID` removes only a file named in the engine's own form (T42-E14). The job's `sessions.json` holds only the sessions of the plan's show, and a copy that cannot be read is treated as absent (T42-R10, T42-E13). Its format string is `lazymkv sessions v1`.

### 7.4 The show's record (A2's TV half, Z4-14)

Today the lookup chain chooses the TMDb record while the scan runs, before the plan gives the disc's kind: of several plausible results it takes the one film when every other is TV (ruling A2). A TV disc whose show shares its name with exactly one film therefore gets the film's record and stays at spec 8.1's step 5.

Phase 4: once the first plan has given the kind, the choice is made again with it. When the kind is TV and the plausible results hold exactly one show and otherwise only films, the show's record and its seasons are asked for in the next lookup round. The show's record takes the job's one record slot in place of the film's, as the record of an identity the owner gives does today, and `lookup-status.txt` keeps both lines (Z4-32). The choice is a pure function of the saved search and the plan's kind, so a replay makes it again. The plan's identity is refreshed from the saved answers before Decide, as the phase 2 design's part 8.4 already does, and `core`'s step rule, which is symmetric (T7-E15), gives step 4 at 0.90 when the TV runtime check passes. While the show's record is pending the job waits in `AwaitingLookup` like any other.

What stays: a name several shows share is step 5, held, and the owner picks the show on the sheet (part 8.2). A2's second limit stays too (Y4-7, part 18).

As built in pull request 2 (2026-12-16): the planner makes the choice again with its own kind and marks the TMDb lookup pending only when the kind is what changed the choice, so a reviewed or remembered identity is left as phase 3 left it (T42-R14, T42-E7). "`lookup-status.txt` keeps both lines" is built as one `tmdb <kind>/<id>` line for the record in the slot and one `tmdb-replaced movie/<id> 200` line for the film's, so a reader of "the `tmdb` line" still finds exactly one (T42-R15). That second line is written whenever a round replaces an answered record with one of another identity (T42-E9).

## 8. TV on the review sheet (pull request 3)

### 8.1 What the document gains

The review document becomes `lazymkv review document v3`. `ONLY_DISCARD` and the refusals behind it go. For a TV job it holds:

- **the show**, on the identity point, answerable on every plan (part 8.2);
- **the season**, on the titles point: the season as it stands, with where it came from (the disc's name, a session, TheDiscDB), or "not known";
- **one line per ripped title**: its length, the episode it stands for or is suggested as, that episode's name and TMDb's running time, a mark when the length does not fit, and the answers allowed;
- **the folder to play from**, once for the point, and each title's file name on its line;
- **track points grouped** over the titles that share them (part 8.5).

For an unknown disc (the names are made up, and `<job>` stands where a job ID goes):

```
$ lazymkvctl review <job>

Held since 14 Dec. A TV disc that TheDiscDB does not know. Two points need your answer.

1. Which show: TMDb has two shows and one film called "Made Up".
   1  TV show  Made Up (2005)   9 seasons   <- the show of the last disc you filed with this name
   2  TV show  Made Up (2001)   2 seasons
   3  film     Made Up (1999)
   Which one?  a number   s search by name     [Enter = 1]

2. Episodes: 7 titles are long enough to be episodes.
   The disc's name says season 3. The suggestions follow the order of the disc's playlists
   and start after episode 11, the last one taken by the disc before.
   To check one, play it from: <folder of the ripped files on the share>

   Season?     [Enter = 3]
   title 3   44:10   episodes 12-13   "Made Up Twelve" / "Made Up Thirteen"   TMDb 22 + 22 min
   title 2   22:05   episode 14       "Made Up Fourteen"                       TMDb 22 min
   title 1   21:40   episode 15       "Made Up Fifteen"                        TMDb 22 min
   title 0   22:12   episode 16       "Made Up Sixteen"                        TMDb 22 min
   title 7   21:58   episode 17       "Made Up Seventeen"                      TMDb 22 min
   title 6   30:02   episode 18       "Made Up Eighteen"                       TMDb 30 min
   title 5   27:15   episode 19       "Made Up Nineteen"                       TMDb 22 min   length does not fit
   Each title:  Enter = as shown   a number, or 12-13 for two   n not wanted

Files as: Shows\Made Up (2005) {tmdb-0}\Season 03\Made Up (2005) - S03E12-E13 - ... .mkv  and 5 more
File it now?  y yes   n not yet   x discard the job     [Enter = n]
```

The rules of the phase 3 design's part 6.3 hold: an answer that is not one shown is asked again; after the last point the sheet shows what would be filed and asks once; "not yet" saves nothing; the one-line form `--answer ... --yes` gives the same answers; and the owner reads the sheet of one real TV job, and the wording is corrected from that reading, before pull request 3 is done.

### 8.2 Which show (T34-E27)

The identity point takes a film or a show on any plan: a number of its list, `movie <id>`, `tv <id>`, or a name to search with `identity_search`, which already lists both kinds. T34-E27's refusal and the rule that an identity must be a film (pull request 4's question 1) are lifted. The point is open when a review reason raises it, as now.

**The sheet is asked for in two steps (Z4-31).** The episode lines need the show's record and the season's answer, and the owner may pick the show, or change the season, on the sheet itself. So when the show or the season is open, `lazymkvctl` asks those first and then asks the engine for the document again with them: the `review` request takes an optional identity and season, and the sheet is built as if they stood. The engine fetches the show's record and that season then, on a worker thread as `identity_search` runs, and keeps them in memory for the approval that follows; nothing is saved until an approval is accepted. When TMDb does not answer, the sheet says so and the lines show lengths only: the owner can still type numbers, or come back later. Without a terminal the sheet is built for the identity and season as they stand, and `--answer` with a show and no `--yes` prints it for that show.

An approval that names a show whose record is not in hand, as the one-line form can, fetches it before it is accepted and is refused when TMDb does not reply, as for a film (Z22).

**The default (Z4-7).** Among the plausible results, a show that has a stored session is listed first, is the Enter default, and is marked as the show of the last disc filed with this name; of several, the one whose session was written last. So the discs of a box set ask "which show" with the answer already in place. It is a default on a held sheet and raises no confidence.

### 8.3 The suggestions

**When they are made (Z4-3).** The suggestions on the sheet are made when the sheet is built, from the sessions as they stand then, by `core`'s `unmapped` over the job's scan. A plan's own suggestions are what a sheet at plan time would have shown, and may be stale: two unknown discs of a season can be ripped one after the other before either is reviewed. When the owner accepts a suggestion, `lazymkvctl` sends it as an explicit episode answer. The engine files only numbers it was sent, a database gave or a remembered decision holds. `approve JOB`, which accepts a job as it stands, is therefore refused while an episodes point is open, with a sentence that names `review`.

**The order (Z4-4).** Today the suggestions follow MakeMKV's title order. Before it is fixed, pull request 3's first task measures the candidates on TheDiscDB's public series data (MIT, read at a pinned commit, counts only in the notes): for every disc with two or more episode titles, whether the episodes are in order by title number and by source file name, by format (DVD, Blu-ray, UHD); and how often a disc holds an episode-length title that is not an episode. The suggestions then follow the order that is right most often for the disc's format, the sheet says which order it used, and the notes record the shares. If no order is right on at least half the discs of a format, the designer's reading is still to use the best one, since a suggestion never files by itself, and the notes say so.

**Where they start.** At the session's next free episode, or at 1 with the sentence that no earlier disc of the season is known. A title takes the next free episode, or the next two when its length fits their sum and not the first alone (`core`, today).

Since PU-15, a later disc when no known disc holds episode 1 is asked for its first episode instead (`docs/phase6/episode-suggestions.md`).

**Marks (Z4-5).** A title whose length is not within 15% of TMDb's running time for the suggested episode, or for the sum of two, gets "length does not fit" on its line. It is a mark, not a decision. A title that is plainly not an episode is left out of the suggestions by one of two rules (amended on 2026-12-17, after the owner's reading of one real sheet; notes `docs/phase4/titles-left-out.md`). The picture rule leaves out a title whose picture is smaller than the other titles', or whose data rate is far lower, in the form that a measurement on public data set for the disc's format. The running-time rule, where TMDb lists the season, leaves out a title when that removes more titles whose length does not fit than it leaves titles out. A title left out is suggested as not wanted, with its reason on its line, and the episode numbers go to the other titles. It is still ripped and shown, and is filed as an episode when the owner types a number on its line. "Length does not fit" stays a mark for every other title: an episode-length extra that neither rule leaves out, or a play-all title on a DVD, where spec 8.5's test is not applied, is suggested like any other title, and the owner types `n`. (Since PU-16 a DVD's play-all found by its length is suggested as not wanted: the main design, 8.5.)

**Answers.** Enter takes the line as shown. A number is an episode of the season on the sheet; `12-13` is a title that holds two; `s2e5` names another season; `0` as the season is the specials; `n` is not wanted. Once one title is given a role every title needs one, as for films (T34-R8). Two titles that name one episode are refused, since they would be one file (Z4-12). A number that TMDb's season does not list is accepted, and the sheet says before filing that the file will carry no episode name (Z4-27).

As built in the extra pull request after pull request 3 (2026-12-17; notes `docs/phase4/titles-left-out.md`): the suggestions of the plan and of the sheet come from one function, `suggest_titles`. The picture rule has four forms, set per disc format from a measurement of TheDiscDB's public series data: a DVD none, a Blu-ray height or data rate, a UHD height. It never leaves every title out. The running-time rule takes the answer with the fewest misfits plus titles left out, and a tie keeps the earlier title. The review document's episode line gains the optional key `left_out` (`picture`, `rate` or `lengths`), the sheet reads `not wanted?` with the reason and counts such titles on one line, and Enter on that line in `lazymkvctl review` answers not wanted, as a typed `n` does.

### 8.4 "This is a film", "this is a show"

The kind of the identity the owner gives decides the roles the titles point offers (Z4-8): a film gives the phase 3 roles (the film, a named cut, not wanted), a show gives episodes. An answer set that mixes them is refused. `core`'s first plan already makes the disc TV when the assigned titles are all episodes and a film when they are all features. The plan made again after the rip keeps the earlier plan's kind today (`made_again`); phase 4 makes it follow the answers in the same way, since the kind picks the library root, the space check and the sheet.

- **A TV plan answered as a film.** The ripped titles take film roles, with part 9's proposal. This is what unsticks a disc like `jard-02`. Only episode-length titles were ripped, and on a Blu-ray or UHD no play-all-shaped one (spec 8.2, 8.5). When the film is a title that was not ripped, the owner discards the job with the film remembered, as below for a show, and the disc is planned as a film when it is put in again (Z4-35).
- **A film plan answered as a show (Z4-9).** Only the film's candidates were ripped (D1's limit, spec 8.8). They take episode roles. When the scan lists episode-length titles that were not ripped, the sheet says how many and offers two ways: file what was ripped; or discard the job and remember the show, so that the disc is planned as TV when it is put in again. The second writes a remembered file that holds the identity alone and no title, through `discard` with an identity (part 12). It costs one wasted rip and a second insertion, and it needs no new state in the reducer.

**The kind follows the owner (Z4-10, first half).** At planning, the kind of a remembered or reviewed identity is the disc's kind, before TheDiscDB's and before structure. A remembered file with a show and no title therefore gives a TV plan: every episode-length title is planned and suggested, the job is held with `tv_unmapped`, and its sheet has the show in place.

### 8.5 One track answer for like episodes (Z4-11)

A commentary on some episodes, or two English subtitle tracks on all of them, would otherwise ask the same question per title. The titles of a TV job whose audio streams (for an audio point) or subtitle streams (for a subtitle point) have the same signatures in the same order (spec 5's signature) and got the same verdicts and reasons form one group. The point shows a group once: which episodes it covers, the tracks, the evidence of its first title (for subtitles the three lines of text, Z3), and one question per track. The answer applies to every title of the group.

`lazymkvctl` expands a group's answer into one entry per title and stream, so `Overrides`, `review.json` and the remembered file keep their form. `--all`, or the letter the point offers for it, asks each title of a group by itself. Titles with other tracks or other verdicts are other groups, so an episode whose third stream is not a commentary is never answered with one whose third stream is.

### 8.6 What an approval does

The engine checks the answers against the job as in the phase 3 design's part 6.4, with these for TV: a show answer's record is in hand; every wanted title has a season and at least one episode; no two titles name one episode; no answer mixes film and episode roles. A season answer alone (T34-E12, lifted) fills the titles that have none.

Once the answers name one title, the job is planned again from a role for every title. The engine therefore completes answers that leave titles out before it saves them, the same way for `approve` and for `refinalise`: on a show's sheet a title left out keeps what its line stands as (not wanted, or numbers that a database gave, a remembered decision holds or the job was filed with), and at a hold after the copy it is not wanted (T36-R9, T44-R19). It refuses the request, and saves nothing, where nothing stands: a show's line that is a suggestion or empty (T43-E55), and any title of a film's sheet, held or filed (T34-R8). Until 2026-12-27 `refinalise` was checked by these rules but saved as sent, and the job ended `Failed` (finding F1, `docs/phase4/acceptance.md`).

It then plans again with the answers, writes the session (part 7.3), decides every wanted title, and files or holds again, as the phase 3 design's part 6.5 says. A job is held again, with a sentence saying what is missing, when a title still has no path: no show, no season, or no Shows folder set.

Remember is automatic, as for a film (Z6): once the job is filed, its episode roles and track answers are stored against the fingerprint, and the same disc later files by itself.

### 8.7 Fix-after on a filed TV job

Every item of a filed TV job can be changed while its rip is kept: the show, the season, an episode number, not wanted, a track. Filing follows spec 7's replace rules, which need nothing new: a changed number or show is a different path, so the new file is filed first and the job's old file is then deleted. The session is written again (part 7.3). A filed film can be given a show in the same way, and a filed TV job a film, with part 8.4's roles for the titles that were ripped.

**Empty folders (Z4-16).** Moving a job's last file out of a season or show folder leaves the folder empty, and a media server may then show a show with no episodes. After it has deleted its own old file, the engine removes that file's folder, and then the folder above it, when each is empty and neither is the library root, with a call that cannot remove a folder that holds anything. The same holds for a film's folder after a fix-after gave the film another identity. This is one new deletion inside a library root, and spec 7 is amended to name it.

## 9. Cuts (pull request 4, Y4-3)

Names still come from TheDiscDB's item, from spec 8.3's label table, or from an earlier filed copy; spec 8.4's rules still decide when the main cut carries "Theatrical Cut". What is new is a proposal on the sheet.

**The pre-fill.** On the titles point of a film job where two or more ripped titles have no settled role (`title_ambiguous`, `multiple_features`, `unnamed_cut`) and TMDb gives a running time:

- when exactly one title's length is within 3% of it (the tolerance of spec 8.1's runtime check), that title is proposed as the film, and its line reads `[Enter = film]`;
- every other title's line shows the difference, for example "9 min longer than TMDb's 124 min", and is proposed as a named cut: Enter asks for the name at once, with no default and an example in the prompt;
- when no title or more than one fits, nothing is proposed and only the differences are shown.

The proposal is made in `core` with the review document, from the plan and the record, and is part of the document, so the app shows the same. It changes the phase 3 rule "Enter always keeps an item as it stands" to "Enter takes what the line shows" (Z4-13): where a line shows a proposal, the proposal is what Enter gives, and `lazymkvctl` sends it as an explicit answer. Nothing is proposed that would file two titles as one file.

No name is ever proposed (Y4-3), and the label table gains no row here (Z4-23): an unknown suffix is still `unnamed_cut`, now with the pre-fill.

As built in pull request 4 (2026-12-18; notes `docs/phase4/cuts-and-leftovers.md`): the proposal is made only on a film's sheet of a job held at the gate, never at a hold after the copy or on a filed job (T44-R1). "No settled role" is a ripped title that stands as the film or as an episode (a TV plan answered as a film); a named cut, a title not wanted and a title never extracted are settled (T44-R2). TMDb's running time is used only when the record is the film the sheet is built for (T44-R3). Every unsettled title with a length shows its difference, rounded to whole minutes, and when one of them has no length nothing is proposed (T44-R4, T44-R5). The document's title item gains two optional keys, `proposed` (`feature` or `cut`) and `tmdb_diff`, which `check` does not read (T44-R6), and the titles point gains one sentence that says what TMDb gives and why a title is or is not suggested. The line reads `[Enter = f]` or `[Enter = c]`, the letter of the question's choice, for `[Enter = film]` above; the name prompt gives two examples, and Enter on an empty name goes back to the title's question (T44-R7). When the owner picks at the identity question a film other than the one the sheet was built for, `lazymkvctl` asks the sheet again for it, so the differences and the proposals are that film's (T44-E7).

## 10. The kind of a disc (pull requests 3 and 4, Z4-10)

Spec 8.2 takes the kind from TheDiscDB, else from structure and the name's season marker. That fails both ways: three near-equal feature-length titles are read as TV (`jard-02`), and a TV disc with a two-episode title and no season marker is read as a film, since its lengths differ by more than 15% (`the-office-2005-s3d3-bluray` is TV only through its name and TheDiscDB). Phase 4 puts two sources in front and one between:

1. **The owner.** The kind of a reviewed or remembered identity (part 8.4; pull request 3).
2. **TheDiscDB**, as now.
3. **One TMDb match that fits** (pull request 4), used only when TheDiscDB has no record of the disc. When the name's search leaves exactly one plausible result, its record is in hand when the plan is made, and its runtime check passes under its own kind (a film: a candidate group within 3% of the running time; a show: spec 8.1's TV check, 15%, on the episode-length groups), the disc's kind is that result's kind.
4. **Structure and the season marker**, as now.

Planning still never waits for a lookup. When the record is not in hand at plan time, source 3 is skipped, the plan is made as today, and a kind that then disagrees with the identity is held at 0.60 as today, with a sheet that part 8.4 now lets the owner answer.

Whether source 3 was open depends on when an answer arrived, so the plan records it (Z4-33): the kind's source names the TMDb match when it was used, and when the name's record was not in hand the plan says so, as it marks a pending lookup today. A replay follows that record, not the answers saved later, so `compare-job` does not depend on timing. A later plan of the job keeps the first plan's kind unless the owner's answers change it.

**The play-all rule (Z4-34).** Spec 8.3's rule 3.1 makes a movie disc TV when a group is a play-all of episode-length parts. It is structure too, so it applies only to a kind from source 4. A kind from sources 1 to 3 stands, and when it is a film, rule 3 runs without 3.1, as it does today for a disc TheDiscDB knows as a movie (F4). Rule 3.5's hold on a film whose only feature is a play-all of other titles is unchanged, and only TheDiscDB's movie is exempt from it. Without this a film made of two long clips that MakeMKV also lists would stay TV whatever the owner or TMDb says, and its film title, being play-all shaped, would not even be ripped.

**Source 3 never files what was held (Z4-34).** Rule 3 does not by itself keep such a disc from filing. Three groups of 100, 101 and 115 minutes are TV by structure; as a film they have one rival, since rule 3's rival band is 10%, and with a fitting film of 115 minutes the disc would file with nobody having seen it. The same holds for a disc that a season marker or a play-all made TV. So where source 3 gives a film and source 4 or rule 3.1 would have made the disc TV, the plan is held: title confidence 0.60 with `title_ambiguous`, whatever spec 8.3's rules find, and the owner confirms the film on a film's sheet. Where source 3 gives a show and source 4 a film, the plan is an unmapped TV plan, which is held. Nothing therefore files by itself under source 3 that did not before. The gain is that the right titles are ripped and the right sheet is shown.

As built in pull request 4 (2026-12-18; notes `docs/phase4/cuts-and-leftovers.md`): source 3 is `KindSource::TmdbMatch`, written `tmdb_match`, named whenever it gives the kind, also where structure would have said the same (T44-R9). It is read only when no TheDiscDB record of either kind is in hand and no lookup is pending (T44-R10). The plan records what it did with the match in two optional keys of its evidence, `kind_lookup_pending` (the match could not be read, with its sentence) and `kind_match_fit` (it was read and gave the kind), since a plan made again with the owner's answers turns the source to `owner`; a plan made again and a replay follow that record (T44-E2, which amends T44-R12). A replay is told the record by a new option of `lazymkv-dev plan` and `decide`, `--planned FILE` (a job's `state.json`), which the engine's relay and its own replays pass whenever the job has a plan (T44-R15). The hold of a film that only the match made a film is put on after spec 8.3's rule 4 and carries its own evidence sentence (T44-R13). Two limits: a plan made again whose recorded fit no longer fits keeps the match's kind with structure's evidence, so an answered job can be held again; and a late TheDiscDB answer still changes a replay's kind, as before. The planner run over the recordings changed no plan, and source 3 fires on none of them.

## 11. A TV plan in whole-disc copy mode (pull request 4, T36-R20)

A TV plan reaches copy mode only with no planned title (T34-R1). It is copied and held, and today it can only be kept or discarded. Phase 4 (Z4-20): its sheet offers every title the copy's scan lists (Z28), with episode roles or film roles by the identity's kind, and the approval extracts the titles given a role, as a film's does. Suggestions are made over the titles of episode length. A whole job on stand-ins covers it, which needs the new family of scenarios the notes named. A DVD is still never copied (T36-R25).

As built in pull request 4 (2026-12-18; notes `docs/phase4/cuts-and-leftovers.md`): the sheet's kind at a hold after the copy is the identity's, as at the gate, and a TV plan with no identity gets a show's sheet (T44-R16); nothing stands on it (T44-R17). Suggestions go to the offered titles that the copy's scan holds, that pass spec 8.2's candidate filter and whose group is of episode length, in the gate's order and by its rules, and among them a play-all of other episode-length titles is not suggested (T44-E6, which amends T44-R18). With no identity the lines carry numbers and no names, as at the gate (T44-E3). A title the answers do not name is not wanted and is not extracted (the owner's answer of 2026-12-18 to the plan's question 2, T44-R19). `lazymkvctl` asks the show, the season and each line, and no track and no last question (T44-R21); each row names its file of the copy to play (T44-R22). The engine needed no change beyond the document (T44-R23). Sentence 28 (no Shows folder) is not shown at a copy hold (T44-E4), and the one-line form without an identity is extracted and then held again at the gate for its identity (T44-E8).

## 12. IPC and lazymkvctl

The protocol stays at `v` 1; an older client ignores the new fields and gets an error for no request it knows (Z4-26).

| Request | Payload | Answer |
|---|---|---|
| `review` | as now, and optionally an identity and a season to build the sheet for (part 8.2) | the review document, v3 |
| `review_action` | as now; `overrides` may hold a show, a season and episode roles | as now, with part 8.6's refusals |
| `discard` | `job`, and optionally `remember`, an identity | as now; with `remember`, accepted only for a held job, and the identity is stored for the disc with no title (part 8.4) |
| `sessions` (new) | none | every stored session: ID, show, season, episodes taken, count, open or closed |
| `session_action` (new) | `id`, `action` (`close` or `forget`) | `ok`, or an error for an ID that is not stored |

| Command | What it does |
|---|---|
| `review JOB` | parts 8 and 9; on a filed TV job, part 8.7 |
| `approve JOB` | as now; refused while an episodes point is open (part 8.3) |
| `sessions`, `sessions close ID`, `sessions forget ID` | part 7.3 |
| `plan`, `decide` | gain `--sessions FILE`; the relayed forms pass the job's `sessions.json` |

Exit codes follow the phase 2 design's part 9.6.

As built in pull request 2 (2026-12-16): a row of `sessions` has the keys `id`, `show_id`, `show`, `season`, `episodes`, `count`, `discs` and `closed`; `show` is the title of the newest job whose plan names that show, or null, and a file that cannot be read is a row of `id` and `error` (T42-R12, T42-E19). `session_action` refuses an ID that is not stored or not of the form `<digits>-s<two or more digits>` with `no session <id>`, and an action other than `close` or `forget` with `session_action takes close or forget, not <action>` (T42-R13). The job summary of `status` and `history` gains the optional key `episodes` (T42-R18).

As built in pull request 3 (2026-12-16): the `review` request takes the payload keys `identity` (an object `{"kind": "tv" or "movie", "id": n}`) and `season` (a number), both optional; an `identity` that is not an object is refused with `the review payload does not fit: ...`. The sheet is built on a worker for that identity and season, from the show's record and the season fetched there, and asking saves nothing; with neither key nothing is fetched (T43-R22). The engine keeps the record of the last sheet asked for, one per job, in memory until an approval is accepted, the job's data is deleted or the engine restarts (T43-R14). `review_action` with `approve` checks its answers against a sheet built for their own identity and season, with the items `identity` (`tv <id>`), `season` and one `episode` item per title. It fetches the show's record and every season the answers name when they are not in hand, and is refused, saving nothing, when TMDb does not answer; a season TMDb answers 404 for is accepted and its files carry no episode name (T43-R13, T43-E39). Once one title is answered, a title left out is filled only from a line that stands (not wanted, or numbers a database gave, a remembered decision holds or the job was filed with), and the answers are refused with `job <job>: title <n> has no episode. Give every title an episode number, or mark it not wanted.` otherwise (T43-E55). A season answer beside titles left to the fill that already stand in another season is refused (T43-E56; a title answered as it stands is kept, T43-E62), and so is a film identity with no title that is the film where a title still stands as an episode (T43-E61). With no answers, `approve` is refused only where a wanted title has no episode number that stands (T43-R12), and on a job held for `tv_unmapped` whose sheet cannot be built it is refused with the build's error (T43-E58). `refinalise`, the action of a filed job, takes the same answers, a season and a TV identity included, and files every wanted title again (T43-E44). `discard` takes `remember`, an object like `identity` (`null` is the same as no key; another value is refused with `the discard payload does not fit: ...`). It is accepted only for a held job with a disc fingerprint: any other job is refused with `job <id> is <State>: only a held job can be discarded with an identity to remember`, a job with no fingerprint with `job <id> has no disc fingerprint, so nothing can be remembered for it`. The remembered file, with the identity and no title, is written before the job is discarded; a write that fails refuses the discard and leaves the job as it was, and TMDb is not asked (T43-R18). `lazymkvctl review` asks the show and the season, asks `review` again with them when they differ from what the sheet was built for, asks each title's line, and sends `review_action` with an explicit episode answer for every ripped title once the episodes point was asked (T43-R11, T43-E47), and refuses before sending an answer that names only some titles beside suggestions (exit 2, T43-E55); `lazymkvctl discard JOB --remember "KIND ID"` sends `discard` with `remember`, as does `r` at the last question of `review`, after the same size preview and typed word as `x` (T43-E46). A document that is not v3 is not read: `lazymkvctl` exits 4 with `lazymkvctl: the engine's review document is not one this version of lazymkvctl reads`.

As built in pull request 4 (2026-12-18; notes `docs/phase4/cuts-and-leftovers.md`): no request and no payload key is new. The review document's title item gains the optional keys `proposed` and `tmdb_diff` (part 9). At a show's hold after the copy, `review` takes the identity and the season and `review_action` takes the show, the season and episode answers as at the gate, refused in T44-R20's order. `lazymkvctl review` takes a proposal with Enter, asks the sheet again for another film picked on a held film's sheet (T44-E7), and at a show's copy hold asks the show, the season and each line, and says `Not answered: which titles are episodes. Nothing is extracted until one is answered.` and sends nothing when every line is answered not wanted. `plan` and `decide` gain `--planned FILE`, and `lazymkvctl` makes a relayed `decide`'s `--planned` path absolute (T44-R15).

## 13. Changes in core

- `plan::tv`: the suggestions' order as measured, the marks, the disc's own entries left out, `release`, and the function that gives the sessions of a plan in force (part 7.3).
- `plan::made_again`: the kind follows the answers' roles (part 8.4).
- `plan::kind`: `disc_kind` takes the owner's identity and the fitting TMDb match; `KindSource` gains two values, the plan records when the name's record was not in hand, rule 3.1's play-all yields to a kind from the first three sources, and a film that only the TMDb match made a film is held (part 10).
- `lookup`: the record choice takes the kind once it is known (part 7.4).
- `review`: the reason `episode_unlisted`, on the titles point.
- `review_doc`: v3 and its builder, which takes the sessions; the proposals of part 9; the grouped track points; `check` with part 8.6's rules; `ONLY_DISCARD` and the TV refusals removed.
- `remembered`: a file with an identity and no title is valid and gives the kind.
- The IPC types of part 12.
- The reducer gains no state and no row.

Unlike phase 3, phase 4 changes rules of spec section 8: the kind (8.2), the record choice (8.1), and in 8.5 the suggestions' order, the moment they are made, and `episode_unlisted`. Each has its tests on recorded scans, and the planner is run over every recording and captured scan before and after, with every plan that changed listed in the pull request's notes.

## 14. The pull requests (Y4-5)

One implementation plan per pull request, as phase 3's pull requests 3 to 7 had. Each branches from `main` after the one before merges, ends with whole jobs on stand-ins and green CI on the three systems, and lists any new crate for approval before it is fetched; none is expected.

1. **Design.** This document and the spec's amendments (part 16).
2. **Known TV.** Part 7: the Shows folder, the stored sessions with their two commands and the replay file, the record chosen again by kind, `episode_unlisted`, and the show and episodes in `status`, `history` and `filed`. Ends with: a stand-in TV disc that TheDiscDB maps, with a two-episode title, a play-all title and an extra, goes from insertion to filed episodes with no command, and its session is stored; a second stand-in disc of the season joins it.
3. **TV on the review sheet.** Part 8, with the owner's kind of part 10: the measurement first, then the show, the season, the episode lines, the film and show answers, the grouped track points, the approval, fix-after, and the empty folders. Ends with: an unknown stand-in TV disc is held, answered and filed; the next disc's sheet starts at the next episode; a fix-after changes an episode number and the file moves; a disc planned as TV is answered as a film and filed; the owner has read one real TV job's sheet.
4. **Cuts and leftovers.** Parts 9, 10's TMDb source and 11. Ends with: two unnamed rivals are held, the sheet proposes the film, the owner names the other, and two editions file; a scan of `jard-02`'s shape with a film's record plans as a film; a TV plan with no title is copied, answered, extracted and filed.
5. **Acceptance.** Part 15.2, its results and the spec facts it verifies, written into `docs/phase4/` notes.

## 15. Testing and acceptance

### 15.1 Tests

- **`core`:** the kind's sources on recorded and made-up scans; the suggestions' order on the pinned TheDiscDB TV fixtures; sessions, with `release` and the disc's own entries; the review document as goldens, one per TV point kind and one per proposal case; `check`'s refusals; the new reason.
- **Whole jobs on stand-ins** (every CI system): each pull request's ending above. The scenarios gain a mapped TV disc, an unknown TV disc with a second disc of its season, a film of `jard-02`'s shape, and a TV plan in copy mode. The captured scans are private, so the public scenarios are made up to their shape, and the planner is run over the private captures by hand with the counts in the notes.
- **`lazymkvctl review`:** scripted input for the show, the season, the episode lines, a group's answer and its split, and the proposals; the one-line form giving the same request as the guided answers.
- **Real tools on small files:** none new. Filing an episode is the rename a film's filing is.

### 15.2 Acceptance on real discs (Y4-6)

On the mini PC, from a release zip, filing into the test library with its Shows folder. `retention_days` is 30.

1. **`the-office-2005-s3d3-bluray`**, which TheDiscDB knows by fingerprint. Exactly its six episode titles are ripped, not the 27-minute extra. Seven episodes file in six files, one of them a two-episode file, with no command, or after one hold for a track reason that one answer per group settles. The owner checks Jellyfin: the season shows episodes 12 to 18 with their names.
   Result (2026-12-22, pull request 5): passed; the six titles filed seven episodes in six files after one hold for a
   track reason that one answer settled, and Jellyfin shows episodes 12 to 18 with their names.
2. **One UHD season disc that TheDiscDB lists**, of the owner's choice (D10: UHD is the primary case). It files by itself, or after one hold.
   Result (2026-12-24, pull request 5): passed; the first disc tried was mapped, and its two episodes filed with no hold
   and no command.
3. **Two consecutive discs of a season TheDiscDB does not know**, the owner's 2026 set. Both are put in one after the other and ripped before either is reviewed. The first is held with suggestions; the owner confirms the show, the season and the episodes, and it files. The second's sheet then starts at the next episode, and it files. If TheDiscDB knows the set by then, another disc it does not know is taken, or this item is accepted on stand-ins and the difference recorded.
   Amended 2026-12-23 by the owner's ruling "Disc 2 alone": the set has only two discs and disc 1 was filed on
   2026-12-18, so one unknown disc is run after disc 1, and "both ripped before either is reviewed" stays proven on
   stand-ins. This departs from the words above.
   Result (2026-12-23, pull request 5): passed on that one disc; the sheet's suggestions started after disc 1's last
   episode, the owner changed none of the three numbers, and the three episodes filed and completed the season.
4. **`jard-02`** ends as a filed film. If TheDiscDB knows the disc, this shows only that its kind wins; the kind rule and the film answer on a TV plan are then accepted on stand-ins and on the disc's captured scan without its database answer.
   Result (2026-12-25, pull request 5): passed by the path where TheDiscDB knows the disc and its kind wins (T45-R6's
   first path), after a fault of the index guard had failed the first try and was fixed. On the captured scan alone the
   film answer on a TV plan was shown; the kind by a TMDb match was not, because the search with the disc's own name
   found nothing (T45-E15), so that rule stays accepted on stand-ins.
5. **A fix-after on a filed TV job** of item 1 or 3: one episode's number is changed, the file moves, `filed` arrives again, and the owner checks Jellyfin.
   Result (2026-12-23, pull request 5): passed on item 1's job, with one episode's number changed and then changed back;
   the file moved both times, `filed` arrived both times, and the owner checked Jellyfin after each.

The cut pre-fill is accepted on a real disc only if one of the owner's plans two unnamed rivals with its database answers, checked with `lazymkv-dev plan` on its capture first (phase 3's item 2 showed that structure alone misleads here). Otherwise it is accepted on recorded scans and stand-ins.
Result (2026-12-20, pull request 5): none of the 23 recorded plans holds two unnamed rivals (T45-R7), so it is accepted
on recorded scans and stand-ins.

It passes when every item ends as described, `compare-job` finds no difference on each filed job's own recording with its answers and its sessions, every notification arrives, and nothing was written outside the engine's staging and tuning folders, its own data folder and the test library.

Settled by pull request 5 (2026-12-25, `docs/phase4/acceptance.md`): the acceptance ran from 2026-12-20 to 2026-12-25
from the zips of three heads, since two faults of lazymkv were fixed during the run. `compare-job` found no difference
on any filed job. Two notifications of item 4 are recorded from the engine only, because Home Assistant's history was
not read for them (T45-E16).

## 16. Spec amendments, applied with pull request 1

| Where | Change |
|---|---|
| 4.5 | add `sessions` and `session_action`; `discard` takes an identity to remember; `review` may name an identity and a season |
| 5 | the session file's format string and when it is written and released (part 7.3); the job folder's `sessions.json`; a remembered file may hold an identity alone |
| 6.1, step 5 | the kind's third source reads the TMDb match |
| 7, "Overwriting" | a folder that the engine's own deletion left empty is removed (part 8.7) |
| 8.1 | the record is chosen again once the kind is known (part 7.4); A2's second limit is kept by the owner's answer of 2026-12-15 (Y4-7), no longer "until TV is built" |
| 8.2 | the four sources of the kind, in part 10's order; where rule 3.1's play-all stands among them, and the hold on a film that only the TMDb match made a film (Z4-34) |
| 8.3, rule 3.1 | it yields to a kind from 8.2's first three sources |
| 8.4 | the proposal of part 9; names are never proposed |
| 8.5 | the suggestions' order as measured and the moment they are made; the marks; `episode_unlisted`; "cannot be filed before phase 4" goes; when a disc joins and leaves a session, and that a session is advice |
| 8.8 | `episode_unlisted` in the table of reasons; `title_ambiguous` also from 8.2 |
| 11 | Set identity takes a show; Assign titles takes episodes and the kind answers of part 8.4; a group's track answer; Enter takes what the line shows; what Discard and Re-finalise do for a TV job |
| 12 | `filed` for a TV job |
| 16, row 4 | points to this document; acceptance as part 15.2 |
| 16, later-features item 2 | phase 4 designs TV; the suggestion comes from the titles' order and the session; the DVD guard it names is still open (built since as PU-16) |

## 17. The designer's calls, for the owner to check

- **Z4-1.** A session is written when a TV job leaves the gate towards filing and when a fix-after is accepted, never at plan time; a discard releases the disc's entries.
- **Z4-2.** A session is advice only: it raises no reason and refuses nothing. Two discs that claim one episode meet as a `path_collision`.
- **Z4-3.** Suggestions are made when the sheet is built and sent as explicit answers; `approve JOB` is refused while an episodes point is open.
- **Z4-4.** The suggestions' order is fixed by a measurement on TheDiscDB's public series data, the first task of pull request 3; the best order is used even when it is right on fewer than half the discs.
- **Z4-5.** "Length does not fit" is a mark only; it never leaves a title out by itself, and a DVD gets no play-all guard. Amended on 2026-12-17 on the owner's word ("Yes, plan it", then "Yes, as recommended" to the plan): a title is left out of the suggestions, as not wanted, by the picture rule or by the running-time rule of part 8.3, and `length does not fit` stays a mark for every other title (notes `docs/phase4/titles-left-out.md`). Cost: a real episode with a smaller picture or far less data per minute than the others, or one that the other titles fit TMDb's running times without, is suggested as not wanted, and the owner types its number. PU-16 later added a DVD's play-all guard by length (the main design, 8.5).
- **Z4-6.** A new review reason, `episode_unlisted`, holds a mapped disc that names an episode TMDb's season does not list. Cost: a hold on every disc where TheDiscDB and TMDb number a season differently. Since phase 4b (PU-2), a mapped episode's name and length are checked too ([8.5 of the design](2026-10-04-lazymkv-design.md#85-tv)).
- **Z4-7.** The show with a stored session is the default on the "which show" point.
- **Z4-8.** The kind of the identity the owner gives decides the roles offered; a mix is refused.
- **Z4-9.** A film plan answered as a show files what was ripped, or is discarded with the show remembered so that the next insertion plans TV. No job goes back to its disc phase.
- **Z4-10.** The kind's sources, in order: the owner's identity, TheDiscDB, one TMDb match whose runtime check passes, structure and the name.
- **Z4-11.** Track points of a TV job are grouped over titles with the same streams and verdicts; one answer covers a group, and a group can be split.
- **Z4-12.** Two titles that name one episode are refused. One file per episode.
- **Z4-13.** The proposal needs exactly one title within 3% of TMDb's running time. Enter takes what the line shows, which amends the phase 3 rule that Enter keeps an item as it stands.
- **Z4-14.** A2's TV half: the record is chosen again with the kind after the first plan, at the cost of one more lookup round on such a disc.
- **Z4-15.** Not a designer's call any more: whether A2's second limit stays was put to the owner, who kept it (Y4-7).
- **Z4-16.** The engine removes a season, show or film folder that its own deletion left empty.
- **Z4-17.** Three commands: `sessions`, `sessions close`, `sessions forget`.
- **Z4-18.** The job folder keeps `sessions.json` for the replay. It holds other discs' fingerprints, as the plan in `state.json` does already, so it is private data like the rest of a recording.
- **Z4-19.** For an episode the library is read only at its final path; no show folder is listed.
- **Z4-20.** A TV plan in copy mode follows the film's path, with every title of the copy's scan on the sheet.
- **Z4-21.** LIB-7's question, whether the real Movies library uses `{tmdb-ID}` folder names, was to be asked before phase 4. Y4-2 keeps phase 4 in the test library, so it is asked when the real libraries are taken up.
- **Z4-22.** Dialogue evidence, splitting a title at chapters and more than one version of an episode are not built.
- **Z4-23.** The label table gains no row in phase 4.
- **Z4-24.** `status`, `history` and `filed` name the show and the episode range.
- **Z4-25.** A disc's own session entries do not count as taken when its suggestions are made.
- **Z4-26.** The review document is v3; the protocol stays at `v` 1.
- **Z4-27.** An episode number the owner gives that TMDb's season does not list is accepted, with a sentence before filing.
- **Z4-28.** Acceptance item 3 falls back to another unknown disc or to stand-ins if TheDiscDB gains the set; item 4 is accepted on stand-ins and the captured scan if TheDiscDB knows the disc.
- **Z4-29.** One implementation plan per pull request, not one for the phase.
- **Z4-30.** Phase 4 changes rules of spec section 8 (8.1, 8.2, 8.5), and each such pull request lists every recorded or captured plan it changed.
- **Z4-31.** The sheet is asked for in two steps when the show or the season is open, so the episode lines carry the names and running times of the show the owner picked. The engine fetches that show's record for the sheet and saves nothing until an approval is accepted.
- **Z4-32.** A job has one TMDb record. The show's record of part 7.4 replaces the film's, as an identity answer's does.
- **Z4-33.** The plan records whether a TMDb match was in hand for the kind, and a replay follows that record.
- **Z4-34** (added after the approval, with the spec's amendments; accepted by the owner on 2026-12-15). Spec 8.3's rule 3.1, a play-all that makes a movie disc TV, applies only to a kind that structure and the name gave; the owner's kind, TheDiscDB's and a fitting TMDb match's stand. And a film that only the TMDb match made a film, on a disc that structure, a season marker or a play-all would have made TV, is always held (0.60, `title_ambiguous`). The review of the amendments found that without this hold part 10's sentence, that nothing files by itself under the TMDb source that did not before, was false for those three shapes of disc. Cost: such a film is held even when spec 8.3 finds one feature; it was held before too, as TV. The TMDb source is used only when TheDiscDB has no record of the disc.
- **Z4-35** (added after the approval, with the spec's amendments; accepted by the owner on 2026-12-15). A TV plan answered as a film whose film title was not ripped (only episode-length titles are, and on a Blu-ray or UHD no play-all-shaped one) is discarded with the film remembered, as Z4-9 does for a show. Part 8.4 said before that the film is always among the ripped titles.

2026-12-16, pull request 2 (known TV): Z4-1, Z4-2, Z4-6, Z4-14, Z4-17 to Z4-19, Z4-24, Z4-25 and Z4-32 are built, and Z4-30's list is empty (no recorded or captured plan changed). Where the build is narrower or wider than a call's words, parts 7 and 12 say so above, and `docs/phase4/known-tv.md` gives each ruling with its reason and its cost.

2026-12-18, pull request 4 (cuts and leftovers): Z4-10's third source, Z4-13, Z4-20, Z4-33 and Z4-34's hold are built, and Z4-30's list is empty (no recorded plan changed). Z4-13's `[Enter = film]` is written `[Enter = f]`; Z4-33's record is two optional keys of the plan's evidence (T44-E2); Z4-20's sheet suggests no play-all (T44-E6), and a title not answered there is not wanted. Parts 9 to 12 say where the build is narrower or wider than the words above, and `docs/phase4/cuts-and-leftovers.md` gives each ruling with its reason and its cost.

## 18. Left to the builder, and left for later

Left to the builder: the v3 document's field names and the answer grammar of `--answer` for the show, the season, episodes and groups, fixed as serde types and tests in pull request 3; the letter that splits a group; the words of the new sentences, read by the owner on one real job; the layout of `sessions.json`; how the measurement reads TheDiscDB's data and which commit it pins; how the engine learns that a folder is empty without listing a library root; the stand-in scenarios' names.

Left for later:

- **The real libraries** (Y4-2): the move itself, LIB-7's question, and finding a film or show filed under another folder name.
- **Phase 5:** the app's review screen over the same document; Preview that opens a player.
- **No phase yet:** dialogue evidence and splitting a title at chapters (spec 16, later-features item 2), with the DVD play-all guard it names (the guard is since built as PU-16, `docs/phase6/episode-suggestions.md`); filing sure episodes while others are held (approach B); versions of an episode; A2's second limit (Y4-7); new rows of the label table; a job that goes back to its disc to rip more titles; and the phase 3 design's "no phase yet" items, which phase 4 does not touch.
