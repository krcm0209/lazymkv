# Phase 4 Pull Request 5: Acceptance Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove phase 4 on real discs with a release zip's programs, by the five items of design part 15.2, and write
the results into `docs/phase4/acceptance.md`.

**Architecture:** One code task comes first. It compares stand-in jobs of the TV and film shapes the acceptance meets
for the first time (a TV job answered on its sheet, the next disc of its season, a filed TV job changed afterwards, a
TV plan answered as a film, a film planned by its TMDb match, a mapped disc with a two-episode title), so a difference
shows before a disc is ripped. That task changes `crates/`, so the Release workflow builds the zip on this pull
request's head. Then the run on the mini PC: an install and a rehearsal with no disc; four sittings with discs, and a
fifth if one of the owner's captures calls for it; the close; and the notes.

**Tech Stack:** Rust (the workspace toolchain), Windows PowerShell 5.1, bash and ssh from the Mac, GitHub Actions
(`ci.yml`, `release.yml`), Home Assistant's history for the notifications.

**Spec:** `docs/superpowers/specs/2026-12-15-phase-4-design.md`, part 15.2 (the checklist and when it passes) and
part 14 (pull request 5). What earlier pull requests hand over is in `docs/phase4/known-tv.md`,
`tv-on-the-sheet.md` and `cuts-and-leftovers.md`, each under its "What pull request ... take(s) from this one". The
precedent is phase 3's acceptance: `docs/superpowers/plans/2026-12-10-phase-3-pr7-acceptance.md` and
`docs/phase3/acceptance.md`.

## Global Constraints

- Rust is built and tested on the Mac and by CI. Nothing is built on the mini PC. The Mac's command prefix, written
  `CARGO` below and always typed in full:
  `env RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`
  The whole run is `env CI=1 CARGO test --workspace --exclude lazymkv-ocr --locked --offline --no-fail-fast -- --skip
  real_mkvmerge --test-threads=2`, with `LAZYMKV_EVIDENCE` set to the private evidence clone. No `cargo fmt`, no
  clippy. Every subagent gets the prefix in full and an explicit model.
- The acceptance runs the release workflow's zip, never a mini PC build (phase 2's decision A1), and only a zip of a
  head whose CI is green on the three systems.
- Commits are signed, as `krcm0209 <17315774+krcm0209@users.noreply.github.com>`, with no attribution line in a commit
  or in the pull request's body. The controller makes every commit; an implementer never commits. After each commit
  `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` shows `G`, that identity and no agent line. New commits only.
- The repository is public. No title of the owner's discs, no show or film name, job ID, fingerprint, host, share,
  user name or drive serial goes into the repository, the ledger or the notes. Discs are named by slug. A disc that
  has no slug yet gets one from the controller (`uhd-tv-01`, `set26-d2` and so on); which disc a slug names is kept
  only in the private evidence clone. A job ID lives in a shell variable and in folder names under the git-ignored
  `.superpowers/pr5-p4/jobs/` only. Before each commit, `scripts/phase0/check-names.sh` (no argument) exits 0, run
  from the worktree root with `LAZYMKV_BOX` exported from the main checkout's `scripts/phase0/box.env`.
- No subtitle text in any file. A sheet's output is never redirected into a file. `lazymkvctl status`, `selftest`,
  `settings get`, `sessions` and `history` print JSON that holds titles, job IDs or share paths: their output is
  parsed, and only counts, states, check names and fixed words are printed or written down.
- The mini PC's ssh target is `$BOX`, read from the main checkout's git-ignored `scripts/phase0/box.env`
  (`LAZYMKV_BOX`). `scripts/box.sh` is never run. The machine is shared: one `makemkvcon` at a time, and any linked
  session that uses it is asked before a standing change. The LAN name is never pinged.
- The ssh logon cannot read the share. The share is read by a job in the owner's desktop session
  (`scripts/phase0/job.sh <script.ps1> <log> [args]`, then `scripts/phase0/wait.sh <log>`; exit 3 means run `wait.sh`
  again). A one-off script is copied to `C:\lazymkv\src\scripts\phase0\`, run, and removed again.
- During the run the engine's roots are its own staging folder, its own tuning folder and the test library's `Movies`
  and `Shows` folders. The real libraries are never a root. Nothing is deleted on the share by hand without the
  owner's yes after the folder was listed. A job's logs are fetched to the Mac and read back before anything of that
  job is deleted.
- A standing change on the mini PC (the task's registration, a setting, a discard, a stored session closed or
  forgotten) runs only after the owner's yes for that step. What the yes to this plan covers is listed below.
- `compare-job`'s rules and the replay do not change once Task 3 has started. A difference is ruled on by the owner.
- A change of settings makes the engine read every disc in a drive anew, so a setting changes only with the drive
  empty.
- Notifications are read in Home Assistant by the state history of the owner's notifications automation, with its
  attributes (the entity's name is in the private ledger). That automation's config and traces are never read.
- Windows Update restarts the mini PC about half an hour after an update installs, at any time of day. Before a disc
  goes in, a pending restart is looked for and the owner is told of one. After a restart the engine starts at the
  owner's sign-in; `selftest` is run before the next disc.
- A file the owner is asked to judge in Jellyfin is closed there before a change after filing is sent: a player that
  holds the file open makes the replacing fail.
- CI is read through the app's pull request tools and is never polled.
- Rulings made while executing are labelled T45-E1, T45-E2 and so on in the ledger
  `.superpowers/sdd/2026-12-19-phase-4-pr5-acceptance/progress.md`, each as what was decided, why, and what it costs
  if wrong, and are carried into the notes by Task 9. This plan's own rulings are T45-R1 to T45-R15.
- Documents: plain short sentences, no long dashes, no Mermaid, lines of at most 120 columns.

## What the owner's yes to this plan covers

Covered: Task 0's branch, push and draft pull request; Task 1's code and its pushes; reading the private evidence
clone on the Mac; downloading the zip from the release workflow's own run; reading the mini PC over ssh; listing the
engine's four roots on the share with a read-only desktop job; copying the zip and one command file into
`C:\lazymkv\tmp\pr5-p4`, and the install script and the one-off listing script to where they run, the one-off one
removed after use; pulling job folders to the Mac; cancelling and discarding a candidate disc's job that plans
otherwise (T45-R5, T45-R10); the commits of the notes.

Not covered, each asked at its step: installing the zip; changing a setting; every review answer; every change after
filing; closing or forgetting a stored session; removing anything the run left; marking the pull request ready.

## Owner prerequisites and decisions

1. Answers to this plan's four questions. Before Task 0.
2. Yes to installing the zip behind the task. The owner is signed in at the mini PC; a locked session is enough.
   Task 2, Step 4.
3. The test library's `Shows` folder is a TV library in Jellyfin, beside the test `Movies` library. If it is not yet,
   the owner adds it before sitting 1. Task 2, Step 9.
4. Sitting 1: insert `the-office-2005-s3d3-bluray`; a track answer if the job is held; Jellyfin; yes to one episode
   number changed and to changing it back; Jellyfin twice more. Task 3.
5. Sitting 2: insert the two discs of the 2026 set one after the other; answer the first sheet, then the second;
   Jellyfin. Task 4.
6. Sitting 3: name up to three UHD season discs to try and insert the first; a track answer if held; Jellyfin. Task 5.
7. Sitting 4: insert `jard-02`; say which title is the film and what the others are; Jellyfin. Task 6.
8. Sitting 5, only if Task 1 finds one of the owner's discs that plans two unnamed rival cuts: insert it; type the
   other cut's name; Jellyfin. Task 7.
9. What to remove of what the run left. Task 8.
10. Marking the pull request ready for review. Task 9.

Time: each sitting is hours of engine time, with the owner needed only at the points named. Task 2 gives an estimate
for each sitting from the discs' sizes and the share's free space.

## Questions for the owner

1. **Which two discs of the 2026 set does item 3 take?** Disc 1 was ripped, answered and filed on 2026-12-18, and
   its episodes are in the stored season.
   - **Discs 2 and 3 (recommended).** The first sheet must then start after disc 1's last episode, which also shows
     that a stored season is used days later and by a newer build. Nothing already filed is touched.
   - **Disc 1 again and disc 2.** This is the design's wording most literally, but disc 1's job is filed, so its
     second rip meets its own files in the library and needs a "replace" answer first.
   - **The set has only two discs.** Then disc 2 alone is the unknown disc after disc 1, and "two discs ripped
     before either is reviewed" stays proven on stand-ins. The design allows stand-ins for item 3 only when
     TheDiscDB has come to know the set, so this answer departs from it and is recorded as the owner's ruling.
2. **Who types the review answers?** `lazymkvctl review` asks its questions only at a terminal on the mini PC, in an
   elevated window. The same answers can be sent as one line over ssh.
   - **Chat, with item 3's two sheets as guided runs (recommended).** The design's goal for an unknown TV disc is
     the guided run: the show, the season, Enter on each line, in about a minute. The owner does those two at the
     mini PC from a command file the controller leaves there, and says how long each took. Every other sheet is
     printed into this chat, the owner answers in a word, and the controller sends the line. A sheet's subtitle
     lines then pass through the chat: they go into no file, but the session's own transcript on the Mac keeps them.
   - **All in chat.** The guided TV questions then stay proven on stand-ins and on the one real job of 2026-12-18.
   - **All at the mini PC.** Up to six guided runs in an elevated window.
3. **Which filed job does item 5 change?**
   - **Item 1's job (recommended).** One episode is given a number that is free in the test library, the file moves,
     and a second change gives it its right number back, so the library and the stored season end right. This
     leaves the 2026 set's stored season alone. A change after filing has only been tried on a job answered on
     its sheet, so on a job TheDiscDB mapped it is new; if the sheet refuses it there, item 3's second job is taken.
   - **Item 3's second job.** The shape the stand-ins already cover.
4. **How is the plan run?** Subagent-driven is recommended: Task 1 gets a fresh implementer and a fresh reviewer,
   the whole branch a final review, and Tasks 2 to 9 are the controller's own work with the owner in any case.

## This plan's rulings

- **T45-R1 (the zip).** The zip is the `lazymkv-release-dry-run` artifact of the Release run on this pull request's
  head after Task 1, checked against that run's `SHA256SUMS` on the Mac. Why: A1, and only a head with green CI is
  installed. If wrong: a second install. If a later fix changes the head, the new head's zip is installed by Task
  2's Steps 1, 5 and 6.
- **T45-R2 (the order).** The rehearsal; item 1 with item 5; item 3; item 2; item 4. Why: the best-known disc first;
  the phase's main goal second; the UHD disc before `jard-02`, whose three long rips take the most room and whose
  result has three allowed paths. If wrong: only time.
- **T45-R3 (item 5's job and its two changes).** As question 3's answer says. The first change gives one episode a
  number that TMDb lists for the season and that no file in the test library has. The second gives the right number
  back. Why: the design asks for one changed number and a moved file; the second change keeps a wrong number out of
  the library and out of the stored season. If wrong: one more re-filing of one episode.
- **T45-R4 (item 3's discs).** As question 1's answer says. Until answered, the recommended answer holds. If
  TheDiscDB knows the set by then, the job files by itself; that is recorded, and the owner is asked for another
  disc TheDiscDB does not know, or item 3 is accepted on stand-ins with the difference recorded (design 15.2).
- **T45-R5 (item 2's candidates).** The owner names up to three UHD season discs. A candidate passes the first check
  when its plan, minutes after insertion, has the kind `tv` from TheDiscDB and episode numbers on its titles. A
  candidate that plans otherwise is cancelled and discarded (T45-R10) and the next goes in. Why: whether TheDiscDB
  lists a pressing is known only from the disc's own scan. If wrong: a few minutes per candidate. If none of the
  candidates is mapped, item 2 has not passed: design 15.2 gives it no other way. The controller stops and the owner
  rules: more candidates, now or on another day; or a departure from the design, recorded as one, in which the last
  candidate is ripped, answered on its sheet and filed as an unknown UHD disc.
- **T45-R6 (item 4's three paths).** `jard-02` passes when it ends as a filed film. Which path it takes is recorded, and
  each is allowed: TheDiscDB knows the disc and its kind wins; or TMDb's one fitting match makes it a film
  (`kind_source` `tmdb_match`) and the job is held for which title is the film; or it is planned as TV from its
  structure, ripped, held, and answered as a film on its sheet. With the first path the kind rule and the film answer on
  a TV plan are accepted on stand-ins (Task 1) and on the disc's captured scan without its database answer (Task 6, Step
  9; Z4-28), as design 15.2 says. If the job is held with three titles that all fit TMDb's running time, the sheet
  proposes nothing (as built), and the owner says which is the film and names or drops the others.
- **T45-R7 (the cut pre-fill).** Task 1's Step 5 runs `lazymkv-dev plan` over the private captures with their
  recorded database answers and counts the plans that hold two rival feature titles with no name from the disc. With
  one or more, the pre-fill is accepted on that real disc: it gets the fifth sitting (Task 7), at a time the owner
  names. With none, it is accepted on recorded scans and stand-ins, as design 15.2's last paragraph says. If
  `jard-02`'s sheet shows the lines that set each title against TMDb's running time, that is recorded as those lines
  seen on a real disc; it does not stand in for the fifth sitting.
- **T45-R8 (who answers).** As question 2's answer says. A guided run's command file holds one line that runs
  `lazymkvctl review` on the job and is removed after use. The controller never types an answer the owner has not
  given in this chat or at the mini PC.
- **T45-R9 (the settings).** `retention_days` stays 30. `tv_root` stays the test library's `Shows` folder and
  `movies_root` its `Movies` folder. No setting changes during the run. The settings before the run are saved under
  `.superpowers/pr5-p4/`.
- **T45-R10 (a candidate that plans otherwise).** `cancel` once the job shows `Ripping` (it is refused while the room
  check runs; then it is sent again), then `discard --yes`. A cancelled job does not eject, so the owner takes the
  disc out by hand. Its `failed` notification, "cancelled by the owner", is expected and is listed with the
  sitting's others. The slug and why go to the ledger.
- **T45-R11 (the real TV job already filed).** Disc 1 of the 2026 set, filed 2026-12-18 by main `bc73967`'s build, is
  not an acceptance item. In the rehearsal its sheet is read and its saved outputs are compared, as phase 3's
  rehearsal did with phase 2's job: an older build made it, so differences are listed by pointer only, and what
  counts is that no decided path differs. It is not ripped again unless question 1's second answer is chosen.
- **T45-R12 (the sessions in a comparison).** The saved outputs come from the relays (`lazymkvctl plan --job` and
  `decide --job --title`), which hand the job's own `sessions.json` to the planner. `compare-job` then runs on the
  pulled job folder, which holds that file. No `sessions.json` is edited or copied by hand.
- **T45-R13 (both discs before either sheet).** In sitting 2 the second disc goes in as soon as the first is
  ejected, and no sheet is answered until both jobs are held. Before the first answer the second job's sheet is read
  once with `--json` and only its suggested numbers are noted; it is read again after the first job has filed.
  Why: design 15.2's words, and the stand-in
  `two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow`.
- **T45-R14 (new sentences).** The two sentences pull request 4 left open (a missing Shows folder at a copy hold,
  T44-E4; the second hold of the one-line form, T44-E8) are not part of the acceptance. The owner is asked about
  them at the close, and a yes is its own later change.
- **T45-R15 (a title that is not an episode).** If a disc of item 3 holds a title of episode length that is no
  episode, the sheet is expected to suggest it as not wanted (pull request 75). The owner's Enter then leaves it
  unfiled; what the sheet showed is recorded by counts.

## Review Focus

1. A job record and a stored season written by an older build, read by the new engine: `status` must list every old
   job with no problem, `sessions` must list the season of 2026-12-18 with its three episodes, and the old filed TV
   job's sheet must print. Checked in Task 2, Steps 7 to 10, before any disc.
2. A TV job answered on its sheet: the replay must take the show, the season and each episode from the saved
   answers, and its plan must equal the engine's plan made again after the answer. Test in Task 1.
3. The second disc of a season, planned before the first was answered and decided after it filed: both sides must
   read the same `sessions.json`. Test in Task 1.
4. A filed TV job changed twice (a number moved and moved back): the comparison after the second change must show no
   difference, and no file of the first change may be left. Test in Task 1.
5. Outputs saved too early: before the job's last decision, or before `"tuning_copy": "done"`, a relayed `decide`
   lacks `--text` and differs. Tasks 3 to 7 save only after both, and as bytes over ssh.

---

### Task 0: Start (controller)

**Files:**
- Create: `.superpowers/sdd/2026-12-19-phase-4-pr5-acceptance/progress.md` (git-ignored ledger)
- Create: `.superpowers/pr5-p4/` (git-ignored private evidence)

- [ ] **Step 1: Branch.** `git switch -c phase-4-acceptance` from the commit that holds this plan, on top of the
  freshly fetched `origin/main`.
- [ ] **Step 2: Baseline.** The whole run of Global Constraints. Expected: 0 failed. The three numbers go to the
  ledger as N0.
- [ ] **Step 3: Push and open the draft pull request** against `main`, titled "Phase 4 pull request 5: acceptance".
  The body names this plan and design part 15.2 and carries no attribution line. Bind it with the app's pull request
  tools and read its CI. Expected: green on three systems, CodeQL 0 on its four languages.

### Task 1: Stand-in comparisons of the shapes the acceptance meets first

**Files:**
- Modify: `crates/fake-tools/tests/compare_job.rs`
- Modify: `crates/fake-tools/tests/common/mod.rs` and `crates/fake-tools/tests/engine_tv_sheet.rs`, only to move a
  helper that two test files now share

**Interfaces:**
- Consumes, in `compare_job.rs`: `Harness::with_shows`, `settled_as`, `saved`, `outputs`, `compared`,
  `no_difference`, `Decided`, `wait_filed`, `client`, and the two TV tests there as patterns
  (`compare_job_agrees_on_a_tv_job_that_read_a_session`,
  `a_tv_disc_copied_whole_and_filed_as_three_episodes_compares_with_no_difference`). In `common/mod.rs`: `held`,
  `tv_harness`, `tv_held`, `SKETCHES`, `EPISODE_KEYS`, `three_episodes`, `stored_session`, `entries_of`. File-local
  helpers of `engine_tv_sheet.rs` to follow or move: `harness`, `every_title`, `filed_tv`, `refile`, `episodes`,
  `two_discs`, and the tests `an_unknown_tv_disc_is_held_answered_and_filed`,
  `two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow`,
  `a_fix_after_changes_an_episode_number_and_the_file_moves`, `a_disc_planned_as_tv_is_answered_as_a_film_and_filed`.
  Scenarios: `tv-unknown-season` and `tv-unknown-season-d2` (the unknown season's two discs; the first is also the
  disc `a_disc_planned_as_tv_is_answered_as_a_film_and_filed` answers as a film), `tv-mapped-season` (episodes 1,
  2 and 3 in one title, and 4, with a play-all and a 27-minute extra), `movie-direct-three-alike` (a film by
  `tmdb_match`, held for its titles), `command-relay`. `EPISODE_KEYS` exists in `compare_job.rs` and in
  `common/mod.rs` with different values; each test names the one it means.
- Produces: seven tests and no change outside the tests folder. Amended 2026-12-20 (T45-E3): the fourth test found
  a fault, fixed as its own commit with its test first in `crates/core`: one rule (`plan::kept_episode`), called by
  `plan::answered_title` and `decision::filed_role` (T45-E6). A title whose answered episodes equal what a database
  gave it keeps the plan's episode with its name.

Each job runs to `Filed` with `keep_tuning_evidence` on, waits for `TuningCopy::Done`, and the engine is restarted,
as `settled_as` does, before `outputs` and `compared` are called. Every relayed `plan --job` and `decide --job
--title` of a TV job must carry `--sessions` with the job's own `sessions.json`, asserted as the first TV test there
asserts it. A path is joined with `Path::join`, never with a `/` inside a literal, so the tests hold on Windows.

- [ ] **Step 1: Write the tests.**

```rust
/// Item 3, first disc: an unknown TV disc held, answered with its show, season 1 and its suggested episodes,
/// filed. Asserts the saved plan's `/plan/kind` is "tv" and `compared(...) == no_difference()`.
#[test] fn an_unknown_tv_job_answered_on_its_sheet_compares_with_no_difference()
/// Item 3, second disc: both discs of `two_discs` are ripped before either is answered; the first is answered and
/// filed, then the second with the numbers its sheet then suggests. The second job's own `sessions.json` was
/// written at its plan, before the first answer, and is not rewritten. Asserts that the filed episodes of the
/// second job follow the first job's, that the relays hand over that file as it is, and no difference.
#[test] fn the_next_disc_of_a_season_ripped_before_the_first_was_answered_compares_with_no_difference()
/// Item 5 on an answered job: `filed_tv`, then `refile` with one episode's number changed, compared; then `refile`
/// with the number changed back, compared again. Asserts no difference both times and that the Shows folder holds
/// exactly the files of the first filing at the end.
#[test] fn a_tv_job_filed_again_with_an_episode_number_changed_and_changed_back_compares_with_no_difference()
/// Item 5 on a mapped job (T45-R3): a disc of `tv-mapped-season` filed with no command, then the same two changes,
/// sent as `lazymkvctl review` sends them: every title named as it stands, one changed. Asserts that the file of a
/// title the owner did not change keeps TheDiscDB's name after the first change (amended 2026-12-20, T45-E1 and
/// T45-E3: the first form of this test found that the name was lost).
#[test] fn a_mapped_tv_job_filed_again_with_an_episode_number_changed_and_changed_back_compares_with_no_difference()
/// Item 1: the mapped disc whose scan has a two-episode title, a play-all and an extra, filed with no command.
/// Asserts one filed file names two episodes, the extra and the play-all have no `decide.json`, and no difference.
#[test] fn a_mapped_tv_job_with_a_two_episode_title_compares_with_no_difference()
/// Item 4, the TV path: a disc planned as TV with no map, held, answered as a film with one title the film and
/// the others not wanted, filed under the Movies folder. Asserts the first plan's `kind_source`, whatever the
/// stand-in gives, in the test's own words, and no difference.
#[test] fn a_disc_planned_as_tv_and_answered_as_a_film_compares_with_no_difference()
/// Item 4, the match path: `movie-direct-three-alike` planned as a film by `tmdb_match`, held for its titles,
/// answered the same way, filed. Asserts `tmdb_match` on the first plan, `owner` on the saved plan (title answers
/// make the kind the owner's, T43-R16; amended 2026-12-20, T45-E4) and no difference.
#[test] fn a_film_of_three_alike_titles_planned_by_its_tmdb_match_compares_with_no_difference()
```

- [ ] **Step 2: Run them.** `CARGO test -p fake-tools --locked --offline --test compare_job -- --test-threads=2`.
  Expected: all pass. A failure of one is the finding this task exists for. Then: stop, write the differing pointers
  to the ledger (never their values), and bring it to the controller. The controller rules whether the engine or the
  replay is at fault. A fix is its own task with its test first, and the owner hears of it before any disc is
  ripped.
- [ ] **Step 3: Run the whole workspace** (Global Constraints). Expected: N0's passed count plus seven, 0 failed.
- [ ] **Step 4: Commit and push** (controller): `tests: compare-job on answered TV jobs, a changed episode and a TV
  plan filed as a film (phase 4 pull request 5)`. Expected in CI: green on three systems; the Release workflow runs
  on this head and uploads `lazymkv-release-dry-run`.
- [ ] **Step 5: The captures, for the cut pre-fill (controller, T45-R7).** With a build of this head,
  `lazymkv-dev plan` is run over each recording of the private evidence clone that has its database answers, by the
  method of pull request 4's "The plans that changed". Only counts are printed: the plans run, and how many hold two
  rival feature titles with no name from the disc and a title the sheet would propose as the film. The count and,
  if it is not 0, the discs' slugs go to the ledger. Nothing is committed.

### Task 2: Install the zip and rehearse (controller; no disc)

**Files:**
- Create (git-ignored): `.superpowers/pr5-p4/zip/<short sha>/`, `.superpowers/pr5-p4/settings-before.json`,
  `.superpowers/pr5-p4/listings/`

Shell variables for Tasks 2 to 8: `BOX`; `CTL='C:\lazymkv\run\release\lazymkv-0.0.0\bin\lazymkvctl.exe'`; `ID` the
job in hand; `OLD` the TV job filed on 2026-12-18; `P=.superpowers/pr5-p4`. Every `$CTL ...` below is
`ssh "$BOX" "$CTL ..."`, and an answer with a space keeps its quotes through ssh as `--answer \"season=1\"`. In zsh,
take `$?` before any pipe. `STATE` is `ssh "$BOX" "type C:\\ProgramData\\lazymkv\\jobs\\$ID\\state.json"`, read
through a filter that prints only the fields a step names.

The listing script, `list-run.ps1`, is written in the Mac's scratch folder, copied to
`C:\lazymkv\src\scripts\phase0\` for its run, and not committed. It names no share: it reads `staging_root`,
`tuning_root`, `movies_root` and `tv_root` from `C:\ProgramData\lazymkv\settings.json`, and prints, for each folder
directly under each root and for each folder one and two levels below that, a number in place of its name, its file
count and its bytes; then the free bytes of each root's volume. It writes nothing. The names stay on the mini PC.

- [ ] **Step 1: Fetch the zip.** `gh run list --workflow release.yml --branch phase-4-acceptance --limit 5` gives the
  run on Task 1's head. `gh run download <run> -n lazymkv-release-dry-run -D $P/zip/<short sha>`. The zip's line in
  `SHA256SUMS` equals `shasum -a 256` of `lazymkv-0.0.0-windows-x64.zip`. CI on the same head is green on three
  systems. Ledger: the run's number, the commit, the hash.
- [ ] **Step 2: Read the mini PC, changing nothing.** The state of the task `lazymkv-engine` (expected: Running, on
  main `bc73967`'s build); the count of job folders with each state; free space on `C:`; the MakeMKV version
  (expected 2.1.0); whether a restart is pending; whether a disc is in the drive (expected: none); the sleep
  timeout on mains power; processes of other sessions (`makemkvcon`, `java`). Any linked session that uses the mini
  PC is asked whether it is free.
- [ ] **Step 3: List the share.** Run `list-run.ps1` by `job.sh`, keep its log under `$P/listings/before.txt`.
  Expected: the test `Shows` folder holds one show folder with one season folder and three files; the staging root
  holds the folders of jobs not yet past their 30 days. The free bytes are set against the whole run: four sittings
  write the rips of seven or eight discs' titles and their filed files, and with `retention_days` 30 nothing is
  deleted meanwhile. From the sizes in phase 3's listing and the discs' kinds the controller gives the owner an
  estimate for each sitting in bytes and hours. If it does not fit, the owner is asked now what may go.
- [ ] **Step 4: Ask the owner** (prerequisite 2), listing the standing changes: the zip's tree replaces the one under
  `C:\lazymkv\run`; the engine is stopped with `lazymkvctl stop`, the task is registered again at the new tree and
  started. Proceed only on a yes.
- [ ] **Step 5: Copy.** Create `C:\lazymkv\tmp\pr5-p4` and `scp` the zip into it. Hash
  `C:\lazymkv\src\scripts\engine-task.ps1` there against the repository's file; if it is missing or differs, `scp`
  that one file.
- [ ] **Step 6: Install.** With no job running: `$CTL stop` (the install script refuses while the task runs). Then
  `ssh "$BOX" 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\lazymkv\src\scripts\engine-task.ps1 -Zip
  C:\lazymkv\tmp\pr5-p4\lazymkv-0.0.0-windows-x64.zip -Sha256 <hash> -AcceptWritableBuild'` (one line).
  Expected last line: `ENGINE-TASK-DONE status=ok`. Any other outcome: stop, read the refusal, and do not retry with
  other flags without a ruling.
- [ ] **Step 7: The old records.** `$CTL status`: `problems` is empty, and the counts of jobs by state equal Step 2's.
  The end of `C:\ProgramData\lazymkv\engine.log` names no job folder that could not be read. If a record is not
  listed: stop; it is a fault of the new build on old records, fixed with its test first before anything else.
- [ ] **Step 8: Settings and self-test.** `$CTL settings get`, saved to `$P/settings-before.json` on the Mac. It shows
  `retention_days` 30, `direct_candidates_max` 4, `auto_threshold` 0.85, `keep_tuning_evidence` true, `movies_root`
  and `tv_root` both set, and `menu_agent_command` empty. `$CTL selftest`: twelve checks, each `ok`, `tv_root`
  among them as taking a write, a rename and a delete.
- [ ] **Step 9: The stored season and Jellyfin.** `$CTL sessions`: one stored season, open, holding one disc and
  three episodes. **Owner** (prerequisite 3): the test `Shows` folder is a TV library in Jellyfin, and the season
  filed on 2026-12-18 shows there with three episodes: yes or no.
- [ ] **Step 10: The old filed TV job** (T45-R11). `ssh "$BOX" "$CTL review $OLD --json"` piped on the Mac into a
  filter that prints only the document's `format`, `held`, the count of its items by kind, and `cannot_refile`.
  Expected: `lazymkv review document v3`, `filed`, and four episode items, three with a number and one standing as
  not wanted (the feature of 2026-12-17's reading). Then save `$CTL plan --job $OLD` and one
  `$CTL decide --job $OLD --title <key>` per filed title as bytes under `$P/jobs/$OLD/saved/`, pull that job folder
  with `scp -r`, and run `target/debug/lazymkv-dev compare-job $P/jobs/$OLD/job --plan ... --decide <key>=...`.
  Differences are listed by pointer in the ledger. What counts: no line is a `/decision/decision/path` line. If a
  path differs: stop and bring it to the owner before sitting 1.
- [ ] **Step 11: Leave the engine up**, the task Running, nothing active. Tell any session asked in Step 2. Ledger.
  No commit.

### Task 3: Sitting 1, the mapped Blu-ray and the change after filing (items 1 and 5)

The owner's steps are marked **Owner**. A wait for a job's next state is a background command on the Mac that asks
`$CTL status` once a minute and ends when the job's state changes. If `status` exits 4, the engine is down, as after
a restart of the mini PC: the owner is asked to sign in there, and the job resumes.

- [ ] **Step 1: Before the disc.** No restart is pending. The drive is empty. `status` shows nothing active.
  `settings get` is as Task 2's Step 8 left it.
- [ ] **Step 2: The disc.** **Owner:** insert `the-office-2005-s3d3-bluray` and give no command. Within minutes the
  job's `STATE` shows the plan. Expected: `kind` `tv` with `kind_source` `discdb`, `mode` `direct`, and exactly
  six titles to rip, each with a season and episode numbers, seven episodes in all, one title holding two; the
  27-minute extra is not among them. If the plan is otherwise: no answer is sent, the plan's fields are set against
  the recording's plan, and the owner is asked.
- [ ] **Step 3: The rip and the decision.** Expected: six rips, `disc_done` and the eject, then either `Filed` with
  no command, or `NeedsReview` at `disposition_gate` for a track reason and one `needs_review`. Recorded: whether
  `episode_unlisted` was raised (expected: not), which is the first real season answer that check has read.
- [ ] **Step 4: If held.** The sheet groups the episodes that have the same tracks. **Owner:** one answer per group,
  by question 2's answer. The line: `ssh "$BOX" "$CTL review $ID --answer \"<item>=<word>\" --yes"`. Expected:
  `Accepted. The job is queued to file; watch it with: lazymkvctl watch`. A second hold for a reason not yet shown
  is answered the same way and recorded; more than one question for one group of like episodes is a finding.
- [ ] **Step 5: Filed.** Expected: `Filed`, and `filed` arrives, naming the show and the episodes. From the pulled
  job folder and a listing: six files in one season folder of the test `Shows` folder, one of them named for two
  episodes; every ripped title has a `decide.json`; `$CTL sessions` shows a stored season for this show with one
  disc and seven episodes.
- [ ] **Step 6: Jellyfin.** **Owner:** the season shows episodes 12 to 18 with their names, and one of them plays:
  yes or no.
- [ ] **Step 7: The comparison.** When `STATE` shows `"tuning_copy": "done"`: save `$CTL plan --job $ID` and one
  `decide` per title as bytes under `$P/jobs/$ID/saved/`, pull the job folder, and run `compare-job` with one
  `--decide` per title. Expected: `compare-job: no difference`, exit 0.
- [ ] **Step 8: Item 5, the first change** (T45-R3). The controller names one episode and a free number from the sheet's
  `--json`. **Owner:** leave the show's page in Jellyfin; then yes. The line gives that title its new number: `ssh
  "$BOX" "$CTL review $ID --answer \"<key> episode=<n>\" --yes"`. Expected: `Accepted. The job is queued to file again;
  watch it with: lazymkvctl watch`; the job files again; `job.log` has one line that starts `<key>: deleted the job's
  earlier file`; `filed` arrives a second time; the season folder holds six files, one under the new number; `$CTL
  sessions` shows the new number in place of the old. If the sheet or the engine refuses the change on this job: the
  words are recorded and item 5 moves to Task 4's second job (question 3's fallback).
- [ ] **Step 9: Jellyfin again.** **Owner:** after a library scan the episode shows under the new number and plays:
  yes or no.
- [ ] **Step 10: The second change.** **Owner:** leave the show's page; then yes. The line gives the title its right
  number back. Expected: as Step 8, `filed` a third time, and the six files of Step 5 again. The five files the
  owner did not change keep their names through both changes (T45-E3). The changed title's file now takes TMDb's
  name of the episode; where that differs from TheDiscDB's title, the one difference is recorded.
  **Owner:** Jellyfin shows episodes 12 to 18 again: yes or no.
- [ ] **Step 11: The comparison again**, after `"tuning_copy": "done"` and the last filing: saved outputs again,
  `compare-job`. Expected: no difference.
- [ ] **Step 12: Notifications and paths.** Home Assistant's history holds, in order and at the times of
  `transitions.jsonl`: `disc_done`, `needs_review` only if the job was held, `filed`, `filed`, `filed`. Every share
  path the job wrote to, read from `state.json`, `transitions.jsonl` and `job.log`, is under the engine's staging or
  tuning folder or the test library; every local path is in the engine's data folder. Ledger.

### Task 4: Sitting 2, two discs of a season TheDiscDB does not know (item 3)

`D1` and `D2` are the two discs by question 1's answer, in the season's order; `ID1` and `ID2` their jobs.

- [ ] **Step 1: Before the discs.** As Task 3's Step 1. `$CTL sessions` shows the 2026 set's stored season as Task
  2's Step 9 found it. The share's free bytes cover both rips and both filings (Task 2, Step 3).
- [ ] **Step 2: The first disc.** **Owner:** insert `D1` and give no command. Within minutes `STATE` shows the plan.
  Expected: `kind` `tv`, no map from TheDiscDB, the titles of episode length to rip. If TheDiscDB now knows the disc
  and the plan carries episode numbers: T45-R4. Then the rip, `disc_done`, the eject, and `NeedsReview` with one
  `needs_review`. The job is not answered yet.
- [ ] **Step 3: The second disc.** **Owner:** take `D1` out, insert `D2`, give no command. Expected: as Step 2, with
  `ID1` still held and untouched. Both jobs are now held.
- [ ] **Step 4: The second sheet, read early** (T45-R13). `ssh "$BOX" "$CTL review $ID2 --json"` through a filter
  that prints only each title's suggested season and episode numbers and its "not wanted" mark. Recorded: the
  numbers, and whether they already follow the numbers `ID1`'s sheet suggests.
- [ ] **Step 5: The first sheet.** By question 2's answer the owner does a guided run at the mini PC: the controller
  writes `C:\lazymkv\tmp\pr5-p4\review.cmd`, one line that runs `lazymkvctl review` on `ID1`. **Owner:** open an
  elevated command window, run that file, confirm the show and the season, press Enter on each line that is right
  or type the right number, and send. Then say how long it took and one sentence on how it read. Expected on the
  sheet: the show named from the stored season with no search; the suggestions start after disc 1's last episode;
  a title that is no episode is suggested as not wanted (T45-R15). Without a guided run, the sheet is printed into
  the chat and the line is `ssh "$BOX" "$CTL review $ID1 --answer \"identity=<n>\" --answer \"season=<s>\"
  --answer \"<key> episode=<n>\" ... --yes"`, with one episode answer per title (`episode=n` for a title that is
  not wanted). Recorded for the notes: how many titles the sheet listed, how many suggested numbers the owner
  changed, and how many it had marked as not wanted. That is the suggestions' order measured on a real disc.
- [ ] **Step 6: The first job files.** Expected: `Filed`, `filed`; the season folder gains one file per accepted
  episode; `$CTL sessions` shows the stored season with two discs and the new episodes.
- [ ] **Step 7: The second sheet.** Read again as in Step 4. Expected: its suggestions start at the episode after
  `ID1`'s last filed one. Then the owner answers it as in Step 5 (a new `review.cmd` for `ID2`) and says how long it
  took. Expected: `Filed`, `filed`; `$CTL sessions` shows three discs.
- [ ] **Step 8: Jellyfin.** **Owner:** the season shows every filed episode of the three discs once, in order, with
  its name, and one episode of each new disc plays: yes or no.
- [ ] **Step 9: The comparisons.** After `"tuning_copy": "done"` on each: saved outputs and `compare-job` for `ID1`
  and for `ID2`, one `--decide` per title that has a `decide.json`. Expected: no difference on both.
- [ ] **Step 10: Notifications and paths.** In order: `disc_done` and `needs_review` for `ID1`, the same for `ID2`,
  then `filed` for `ID1` and `filed` for `ID2`. Paths as in Task 3's Step 12. Remove `review.cmd`. Ledger.

### Task 5: Sitting 3, a UHD season disc TheDiscDB lists (item 2)

- [ ] **Step 1: Before the disc.** As Task 3's Step 1. **Owner:** name up to three UHD season discs to try, in the
  order to try them. The controller gives each a slug; the names go to the private evidence clone only.
- [ ] **Step 2: The first candidate.** **Owner:** insert it and give no command. Within minutes `STATE` shows the
  plan. Expected for a pass of the first check (T45-R5): `kind` `tv` with `kind_source` `discdb`, and season and
  episode numbers on the titles to rip. Otherwise: `$CTL cancel $ID` once the job is `Ripping`,
  `$CTL discard $ID --yes`, the owner takes the disc out, the ledger gets the slug and why, and the next candidate
  goes in. If none is mapped: stop, and the owner rules as T45-R5 says.
- [ ] **Step 3: The rip and the decision.** Expected: the rips, `disc_done`, the eject, then `Filed` with no command
  or one hold for a track reason, answered as in Task 3's Step 4. Recorded: the minutes of each rip and any
  slow-write message of MakeMKV, since UHD is the primary case (D10).
- [ ] **Step 4: Filed.** Expected: `Filed`, `filed`; one file per episode title in the show's season folder of the
  test `Shows` folder; a stored season for the show.
- [ ] **Step 5: Jellyfin.** **Owner:** the season shows the disc's episodes with their names, and one plays with the
  picture and sound the controller names from its `decide.json`: yes or no.
- [ ] **Step 6: The comparison**, after `"tuning_copy": "done"`. Expected: no difference.
- [ ] **Step 7: Notifications and paths.** In order: `disc_done`, `needs_review` only if held, `filed`; before them
  one `failed` for each candidate cancelled by T45-R10. Paths as before. Ledger.

### Task 6: Sitting 4, `jard-02` (item 4)

- [ ] **Step 1: Before the disc.** As Task 3's Step 1. The share's free bytes cover three feature-length rips and the
  filed film.
- [ ] **Step 2: The disc.** **Owner:** insert `jard-02` and give no command. Within minutes `STATE` shows the plan.
  Recorded, as fixed words only: `kind`, `kind_source`, `mode`, the count of titles to rip, and the plan's review
  reasons. This names the path of T45-R6.
- [ ] **Step 3: The rip and the hold.** Expected: the rips, `disc_done`, the eject, and then, by the path: `Filed`
  with no command (TheDiscDB named the film's titles); or `NeedsReview` with one `needs_review`.
- [ ] **Step 4: The sheet and the answers.** The sheet is printed into the chat. On a film plan it lists the titles,
  each with a file to watch and, when TMDb gave a running time, how far it is from it. On a TV plan it asks for a
  show and offers the film answer. **Owner:** which title is the film; for each other title, a cut's name or "not
  wanted"; and on a TV plan, that this is a film and which. The line, with full item IDs:
  `ssh "$BOX" "$CTL review $ID --answer \"identity=movie <TMDb ID>\" --answer \"<key 1> title=feature\" --answer
  \"<key 2> title=not_wanted\" ... --yes"`, with `title=cut <name>` for a named cut and the identity's answer only
  where the sheet asks it. If the job is held again until another point is answered, that sheet is answered the
  same way and recorded. Expected: `Accepted. The job is queued to file; watch it with: lazymkvctl watch`.
- [ ] **Step 5: Filed.** Expected: `Filed`, `filed`; the film's folder in the test `Movies` folder holds one file per
  title the owner kept, each named cut with its edition; nothing of this job is under the test `Shows` folder; no
  stored season was written for it.
- [ ] **Step 6: Jellyfin.** **Owner:** the film shows once, with as many versions as were kept, and plays: yes or no.
- [ ] **Step 7: The comparison**, after `"tuning_copy": "done"`: one `--decide` per title that has a `decide.json`.
  Expected: no difference. With the path through `tmdb_match`, the plan of Step 2 holds `tmdb_match`; the saved plan
  after the owner's title answers holds `owner` on both sides (T43-R16; amended 2026-12-20, T45-E4).
- [ ] **Step 8: Notifications and paths.** In order: `disc_done`, `needs_review` if held, a second `needs_review`
  only if the job was held again, `filed`. Paths as before. Ledger.
- [ ] **Step 9: Only if TheDiscDB knew the disc** (T45-R6's first path). On the Mac, with a build of the installed
  head, two runs of `lazymkv-dev plan` on `jard-02`'s captured scan file alone, so that no TheDiscDB answer is read.
  First with `--tmdb-search` and `--tmdb-record` taken from this sitting's pulled job folder: expected `kind` `movie`
  with `kind_source` `tmdb_match`, which is the kind rule. Then with no TMDb file and with `--overrides` holding a
  film answer (the film's identity, one title the feature, the others not wanted): the plan without the answer is
  `tv`, and with it a film plan of those roles. Only the fixed words and counts go to the ledger. If the recording
  has no scan file that `plan` takes, that is recorded and the owner is told that this half stays on stand-ins.

### Task 7: Sitting 5, the cut pre-fill (only if Task 1's Step 5 found a disc)

`CUT` is the disc Task 1's Step 5 found, by its slug. With no such disc this task is skipped and Task 8 says so.

- [ ] **Step 1: Before the disc.** As Task 3's Step 1. The owner names the day.
- [ ] **Step 2: The disc.** **Owner:** insert `CUT` and give no command. Within minutes `STATE` shows the plan.
  Expected, as its capture planned: a film, `mode` `direct`, two titles with the role `feature`, and
  `multiple_features` among the plan's reviews. If the live database answers plan it otherwise: T45-R10, and the
  pre-fill is then accepted on recorded scans and stand-ins, with the difference recorded.
- [ ] **Step 3: The hold.** Both titles are ripped; `disc_done`, the eject, `NeedsReview` and one `needs_review`.
- [ ] **Step 4: The sheet.** Printed into the chat. Expected: each title's line says how far it is from TMDb's
  running time; exactly one fits and is proposed as the film, the other as a cut whose name is to be typed.
  **Owner:** is the proposal right, and what is the other cut called. The line:
  `ssh "$BOX" "$CTL review $ID --answer \"<key 1> title=feature\" --answer \"<key 2> title=cut <name>\" --yes"`.
  If the proposal is wrong, the owner's own answer is sent and the proposal's miss is a finding.
- [ ] **Step 5: Filed.** Expected: `Filed`, `filed`; two files in one film folder of the test `Movies` folder, each
  named with its edition.
- [ ] **Step 6: Jellyfin.** **Owner:** one film with two versions, each plays: yes or no.
- [ ] **Step 7: The comparison**, after `"tuning_copy": "done"`, one `--decide` per title. Expected: no difference.
- [ ] **Step 8: Notifications and paths.** In order: `disc_done`, `needs_review`, `filed`. Paths as before. Ledger.

### Task 8: Close the run (controller and the owner)

- [ ] **Step 1: The pass rule, item by item.** A table in the ledger: each of the five items with its result and the
  path it took; each filed job's `compare-job` exit code, with its sessions; each notification with whether it
  arrived; "nothing outside the engine's folders and the test library", from the pulled job folders and a last
  `list-run.ps1` (`$P/listings/after.txt`) set against `before.txt`.
- [ ] **Step 2: The cut pre-fill.** One line in the table: accepted on the real disc of Task 7, or, with no such
  disc, on recorded scans and stand-ins (T45-R7).
- [ ] **Step 3: What stays on stand-ins.** A TV disc copied whole, a DVD season, a disc with a play-all and no single
  episodes, and two shows on one disc were not met unless a disc of the run turned out to be one; if one was, it is
  recorded with what the owner saw.
- [ ] **Step 4: The open words.** **Owner:** the two sentences of T45-R14, wanted or not; and how the guided runs
  read. The answers go to the notes.
- [ ] **Step 5: What the run left.** The logs of every job of the run are on the Mac and read back first. Then list
  for the owner by slug: the shows and the film in the test library, the staging and tuning folders with bytes, the
  job folders, the stored seasons, `C:\lazymkv\tmp\pr5-p4`. **Owner** (prerequisite 9): what to remove. Each removal
  on the share is done only after that yes, by a desktop job, and listed again. A stored season is closed or
  forgotten only on the owner's word.
- [ ] **Step 6: Leave the engine up** with nothing active, the task Running, and tell any session asked in Task 2.

**When a step fails:** stop the sitting at that step. A fault in lazymkv is a fix task with its test first, a new
zip (T45-R1), and the disc again with `rip-again`. A fault in a tool or a disc is a finding for the owner. A result
that differs from this plan's expectation but is right by the design is a ruling in the ledger and a line in the
notes. A job left half done is cancelled or discarded only on the owner's word, apart from T45-R10's candidates.
A filing that fails with `could not replace` (a program held the file open) is sent `retry` on the owner's word,
once the page is closed, and recorded as a ruling.

### Task 9: The notes, and closing phase 4

**Files:**
- Create: `docs/phase4/acceptance.md`
- Modify: `docs/superpowers/specs/2026-12-15-phase-4-design.md` (part 15.2, amended in place and marked)
- Modify: `docs/superpowers/specs/2026-10-04-lazymkv-design.md` (section 16 row 4)
- Modify: `docs/phase4/known-tv.md`, `docs/phase4/tv-on-the-sheet.md`, `docs/phase4/cuts-and-leftovers.md` (one dated
  line each under what pull request 5 takes, saying what was done)
- Modify: `README.md` (the TV row and phase 4's state)

- [ ] **Step 1: `docs/phase4/acceptance.md`**, in the form of the other phase 4 notes: what was accepted; the zip's
  run number, commit and SHA-256; the rehearsal; each item with its result by slug, the path it took, its times and
  its notifications; the two guided runs with the owner's minutes and words; the change after filing in full; each
  `compare-job` result; the owner's answers to this plan's questions; this plan's rulings and the ledger's T45-E
  rulings; the findings, each with a choice; the cut pre-fill's standing; what stays a known limit; what is left for
  later (the real libraries, phase 5); the counts of CI's three jobs on the final head.
- [ ] **Step 2: The design, amended in place and marked** as earlier pull requests marked theirs: each item of part
  15.2 with its result in one sentence, item 3's discs as question 1 settled them, item 4's path.
- [ ] **Step 3: The spec and the README.** Section 16 row 4 gains its result in one sentence. The README's TV row
  says what is proven on real discs and what on stand-ins only.
- [ ] **Step 4: Check the documents.** `check-names.sh` exits 0. No line is over 120 columns. The whole run of Global
  Constraints passes (tests read some documents).
- [ ] **Step 5: Commit and push** (controller): `docs: phase 4's acceptance, results and notes (pull request 5)`.
  Read CI's three counts from the run of this head; if they differ from Step 1's, correct them in one more commit.
- [ ] **Step 6: The whole-branch review**, one Opus reviewer over `main..HEAD`, told what the notes may not hold.
  Its fixes are their own commits. Then the pull request's final body, and the question to the owner whether to mark
  it ready for review (prerequisite 10). The private recordings of the run go into the evidence clone as one signed
  commit, not pushed without the owner's word.
