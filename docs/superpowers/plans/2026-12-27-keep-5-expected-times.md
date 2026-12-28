# What to Keep, 5 of 6: Expected Times and Progress. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv says when a disc is expected out of the drive and when its film is expected in the library, from the
speeds it measured itself on this PC. The long steps after the disc is out show how far they are.

**Architecture:** A new pure module `core::pace` holds the measured speeds (`Pace`), what a job still has to do
(`to_come`) and the estimate over all jobs (`estimate`): inputs in, a time or "not known" out. The steps tell the owner
thread when a piece of work begins and ends, with the program's own running time. The owner thread keeps the speeds in
`pace.json` in the data folder and puts two times and one sentence into each job's summary. A small watcher reads the
files that `ffmpeg` and the subtitle reader write, to report progress.

**Tech Stack:** Rust (the workspace toolchain, `serde`), GitHub Actions (`ci.yml`, `ffmpeg.yml`), `ffmpeg`, `mkvmerge`.

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"): part 11 whole, KC-20, part 14's
rows for these. Beside it `docs/superpowers/specs/2026-10-04-lazymkv-design.md` ("the spec"), 6.4, 13, 16.1 (PU-8).

**When:** it needs none of the other five plans. It changes `steps.rs` and `owner.rs`, as the menu runtime's step 3
does, which goes first. Phase 4b, the unreadable title (PU-5) and plan 4 change them too; whoever is second merges main
first. Line numbers are those of main `4b199eef`.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
  Every run adds `--locked --offline`. Never shorten it.
- Few local builds (the owner, 2026-12-27): only the crate a task changes, with a test filter, never `--workspace`. All
  else is CI's, clippy and rustfmt too. One `target` folder, never shared, deleted when the work waits.
- No new crate: `Cargo.lock` does not change. The protocol stays at `v` 1; every new key is optional. `core` stays pure
  (RP19): no file, clock, process or network; the time now and the local time are handed in.
- Commits are signed through the global git config as it stands, with no attribution line of any kind, never with
  `--no-gpg-sign` or `--no-verify`. The controller commits, one commit per task, and checks each with `git log -1
  --format='%G? %an <%ae> %cn <%ce>%n%B'`: `G` and the owner's noreply identity.
- Nothing is pushed, opened, marked ready, started on GitHub, merged or installed on the mini PC without the owner's
  word for that one thing. Every subagent is given a `model`: sonnet for Tasks 1 and 3, opus for all else.
- The repository is public: no title of the owner's discs, job ID, fingerprint, host, share, path or user name.
  `scripts/phase0/check-names.sh` exits 0 before every commit.
- No test asserts that something was fast or waits for a stretch of real time. It waits for a condition (`h.wait`, a
  push) and moves the harness's clock with `h.host().set_now_ms`.
- Documents: plain short sentences, no long dashes, at most 120 columns, no Mermaid diagrams. Rulings made while
  building are KP5-E1, KP5-E2 and so on, in the ledger `.superpowers/sdd/2026-12-27-keep-5/progress.md` (git-ignored).

## Questions for the owner

"Yes, as recommended" takes both.

1. **How `lazymkvctl status` says it.** Today it prints one block of data (JSON) for programs, with no sentence in it.
   - (a) **A key `expected` in each job's data** (*recommended*): "Disc out at about 21:40. In the library at about
     22:50, if nothing has to be asked." The tray app shows it later.
   - (b) `status` prints readable lines and the data moves behind `status --json`. Scripts that read it have to change.
2. **The very first film.** The design gives the first job no estimate, but also uses a running step's own speed.
   - (a) **Show the running rip's own time** (*recommended*): "Disc out at about 21:40. No estimate yet for the
     library."
   - (b) Nothing until the first film is in the library.

## This plan's rulings

- **KP5-R1. The engine writes the sentence**, because `lazymkvctl` has no clock and no local time, and the engine has
  both (`Host::local_time`) on the same PC. The two numbers are exact, the sentence is rounded to the nearest five
  minutes. If wrong: a client on another PC would read the engine's local time; there is none.
- **KP5-R2. A waiting job's sentence names the kind of wait.** The exact message is in the summary only for a failed job
  today, and comes with phase 4b. If wrong: two sentences about one wait.
- **KP5-R3. What is measured.** Nine kinds of work, each one run of one program for one title (the disc copy: for the
  disc), by that run's own clock. Only a run that ended well counts; a cancelled, killed, failed or restarted one leaves
  nothing. For the rip and the disc copy "ten of each kind" is ten of each drive and kind of disc. Steps of seconds are
  not counted (scan, checks, probe, decision, rename), and before the plan there is no estimate.
- **KP5-R4. "Size" is the title's size in bytes as the scan gives it**, for every kind that reads a whole title: known
  from the plan to the end without asking a share. The disc copy takes the disc's size, the reading its events (one is
  one subtitle on the screen), the menu map none. If wrong: a film with many dropped tracks is remuxed sooner than said.
- **KP5-R5. "Middle speed" is the median** of the samples, each scaled to the new size; one odd run moves it little.
  Until the reading's events are counted, which takes the extracted subtitles, the median of the plain times counts.
- **KP5-R6. A fraction that falls starts the count anew, and counts only after two minutes.** MakeMKV's total begins
  again for each of its tasks. In 39 recorded rips it showed 1.0 within 2 seconds, fell to 0, rose to between 0.12 and
  0.97 while the disc was opened, and fell to 0 again when the saving began, up to 86 seconds later. Until then the
  middle speed counts down. If wrong: a disc that opens for longer shows far too early a time until the next fall.
- **KP5-R7. The jobs ahead.** The file phase has `file_phase_concurrency` places, first come first served, and a job
  keeps its place while it waits. So a job behind a waiting one has no time and says so. A job whose disc is still in
  joins the end of the line. Two jobs never make a menu map at once: the second counts its own run in full, not the rest
  of the first's. If wrong: with more than one place, its time is early by that rest.
- **KP5-R8. A job that copies the whole disc** is always held for the user after the copy, so it has a disc time only. A
  disc in a second drive has no job, and so no times, until the first is done with its disc.
- **KP5-R9. No timer and no new message.** Times are worked out when a snapshot, a `job_update` or a `progress` is made.
  One more `job_update` goes out when an estimate became known, became unknown or moved by five minutes or more since it
  was last sent. If wrong: a client that hears no news shows an old time.
- **KP5-R10. `ffmpeg` writes its progress into a file, not a pipe.** lazymkv's own `ffmpeg` knows the `file` protocol
  alone (`packaging/ffmpeg/build.sh:198`). A pipe would pass CI, whose `ffmpeg` is a full one, and fail in the release.
- **KP5-R11. `progress` gains two optional keys.** `part` names the piece in the one step that has several
  (`ExtractSubtitleEvidence`); `fraction` is then that piece's. `limit_s` is the menu step's time limit, 14 400 seconds,
  beside `fraction` 0. That line is the step's only one, so it goes out even within a second of the last.
- **KP5-R12. A `pace.json` that does not read is dropped** with one line in `engine.log`, also a newer version's; it is
  earned again. Nothing is taken from old job folders either.
- **KP5-R13. The PC's clock.** Set back, it starts the running piece's count anew from there. A jump forward, by hand or
  by sleep, counts as work; lazymkv keeps the PC awake while a job works. If wrong: that one piece shows too late a
  time. Its sample comes from the program's own running time.

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| Two optional keys in the snapshot and in status | 1, 5, 6 | `a_summary_without_an_estimate_is_what_it_was`, `status_carries_the_expected_times` |
| Kind, size, seconds in `pace.json`, ten of each; the rip's drive and disc | 1, 5 | `ten_of_each_kind_stay_and_rips_are_kept_by_drive_and_disc` |
| The running step's rest at its own speed, after a twentieth | 2, 5 | `a_running_piece_uses_its_own_speed_after_a_twentieth`, `a_rip_that_opens_the_disc_has_no_speed_yet` |
| Each later due step at the middle speed of its kind | 1, 2 | `the_middle_is_scaled_and_one_odd_run_does_not_move_it`, `what_is_to_come_in_every_state` |
| The jobs ahead in the file phase | 2, 6 | `one_place_first_come_first_served`, `a_job_behind_another_counts_it` |
| "No estimate yet", never a built-in guess (KC-20) | 2, 6 | `the_first_film_never_shows_a_guess` |
| To five minutes, in local time; a held or waiting job says what for | 2, 6 | `the_sentences`, `the_second_film_has_both_times_from_the_start`, `a_copy_job_has_a_disc_time_only` |
| Steps 10 and 10a report progress, the menu step its limit | 3, 4, 6 | `the_levels_report_ffmpeg_s_progress`, `the_reading_reports_its_events`, `the_menu_step_says_its_limit_and_counts_down` |

## Review Focus

1. **A job in the file phase waits for a share, and another film is behind it.** The one behind has no time and says
   that a job ahead waits; with two places it uses the free one. Tasks 2 and 6,
   `a_waiting_job_in_a_place_leaves_those_behind_without_a_time`, `a_job_behind_a_waiting_job_has_no_time`.
2. **A title is ripped again after a failed check.** Until the second rip begins the title counts as done; then the disc
   time moves back once, by one rip. Task 5, `a_title_ripped_again_counts_whole_from_its_second_start`.
3. **The engine stops in the middle of a rip and starts again.** No sample from the broken run, a speed from the new run
   alone. Task 6, `a_restart_leaves_no_sample_and_begins_the_piece_again`.
4. **`pace.json` is damaged, empty, or holds a sample of size 0.** One line in the log, no estimate for the next film, a
   good file after the first finished rip. The owner thread catches no panic. Tasks 1, 2 and 6,
   `what_does_not_read_is_an_error`, `sums_saturate`, `a_damaged_pace_json_is_dropped_and_replaced`.
5. **A rip's fraction falls, or the PC's clock is set back in the middle of a piece.** No "out now", and no time that is
   far too early. Task 5, `a_rip_that_opens_the_disc_has_no_speed_yet`, `a_clock_set_back_counts_anew`.

## File structure

| File | What changes |
|---|---|
| `crates/core/src/pace.rs`, `pace/tests.rs` (new), `lib.rs`, `ipc.rs` | the speeds, the estimate, the sentence, the keys |
| `crates/tools/src/ffmpeg.rs`; `crates/engine/src/look.rs` (new), `step10.rs`, `step10a.rs`, `menu_map.rs`, `steps.rs`, `lib.rs`, `testkit.rs` | what the steps report and measure |
| `crates/engine/src/pace.rs` (new), `owner.rs`, `ipc_server.rs`, `file_phase.rs`, `store.rs` | the owner's part |
| `crates/fake-tools/tests/engine_pace.rs` (new), `common/mod.rs`, others; three scenarios | the whole engine |
| `docs/phase5/what-to-keep.md`, `docs/phase2/engine.md`, the spec, `README.md` | the notes and the plan's places |

### Task 0: Start (controller)

- [ ] **Step 1:** Write the owner's answers into the ledger. For an answer (b), change the task first. Question 1: Task
  6 and `crates/ctl` print the lines. Question 2: Task 2 uses a step's own speed only when `Pace` has a sample of its
  kind, and every test with an empty `Pace` expects `NotYet` in place of a time.
- [ ] **Step 2:** `git fetch origin`, merge `origin/main`, read `git diff 4b199eef -- crates/engine/src
  crates/core/src/ipc.rs crates/tools/src/ffmpeg.rs`, and write into the ledger what moved in the places named below,
  and whether `crates/core/src/keep/passes.rs` is there. If it is, Task 5 builds `passes_to_come` in its second form.

### Task 1: The measured speeds, and the keys on the wire

- **Files:** Create `crates/core/src/pace.rs`, `pace/tests.rs`. Modify `crates/core/src/lib.rs`, `ipc.rs`, and
  `crates/engine/src/owner.rs` (`on_progress` gives the two new fields None, so that it compiles).
- **Interfaces:** Consumes `plan::tv::DiscFormat`, `record::check_format`. Produces:
```rust
pub const PACE_KEPT: usize = 10; // and PACE_FORMAT, "lazymkv pace v1"
pub enum PaceKind { Rip, Copy, Extract, Subtitles, Reading, Levels, Checksums, MenuMap, Remux } // serde snake_case
pub struct Work { pub kind: PaceKind, pub title: Option<String>, pub size: Option<u64> }
pub struct Origin { pub drive: String, pub disc: DiscFormat } // the drive's ID and the kind of disc
pub struct Sample { pub kind: PaceKind, pub drive: Option<String>, pub disc: Option<DiscFormat>,
                    pub size: Option<u64>, pub ms: u64 }      // a None is left out of the file
pub struct Pace { pub format: String, pub samples: Vec<Sample> } // oldest first; Default is the empty one
// its methods; `add` is true when the sample was kept, `middle` gives milliseconds
pub fn read(document: &[u8]) -> Result<Pace, String>;  pub fn add(&mut self, sample: Sample) -> bool;
pub fn middle(&self, work: &Work, origin: Option<&Origin>) -> Option<u64>;
```
In `ipc.rs`, each left out of the JSON when None, as `episodes` is: `JobSummary.expected_disc_out_unix: Option<u64>`,
`.expected_in_library_unix: Option<u64>`, `.expected: Option<String>`, in this order after `struggling`; `Progress.part:
Option<PaceKind>`, `.limit_s: Option<u64>` after `fraction`. `job_summary` gives None for its three.

| Test | What it asserts |
|---|---|
| `the_file_reads_back_as_written` | a rip of 4096 bytes in 3600 s and a menu map of 840 s are `{"format":"lazymkv pace v1","samples":[{"kind":"rip","drive":"tok0","disc":"blu_ray","size":4096,"ms":3600000},{"kind":"menu_map","ms":840000}]}` and read back equal. |
| `what_does_not_read_is_an_error` | no bytes, `{`, the format `lazymkv pace v2`, the kind `"dance"`, a remux with `"size":0`, one without a size, a rip without a drive, one without a disc: each `Err`. |
| `ten_of_each_kind_stay_and_rips_are_kept_by_drive_and_disc` | 11 rips in `tok0` from Blu-ray, 1 in `tok0` from `Uhd`, 1 in `tok1`, 11 remuxes: 10, 1, 1 and 10 stay; the first rip and the first remux are gone. |
| `a_sample_that_tells_nothing_is_not_kept` | a remux without a size or of size 0, a rip without a drive or a kind of disc: false, and the list stays empty. A menu map without a size is kept. |
| `the_middle_is_scaled_and_one_odd_run_does_not_move_it` | remuxes (100, 1000), (200, 2000), (100, 90000), as (size, ms), for a size of 300: 3000. With a fourth, (100, 2000): the mean of 3000 and 6000, 4500. Readings (50, 1000), (900, 3000), (10, 2000) for a work without a size: 2000. A remux (1, `u64::MAX`) for a size of 2: `u64::MAX`. |
| `a_rip_in_another_drive_tells_nothing` | samples of `tok0` from Blu-ray: None for `tok1`, for a `Dvd` in `tok0` and without an origin. A remux is found without an origin. |
| `ipc.rs`, `a_summary_without_an_estimate_is_what_it_was` | the text in `a_summary_nests_the_state_as_it_serialises` stays as it is and reads back with None three times. |
| `ipc.rs`, `a_summary_with_an_estimate_carries_three_keys` | the text ends in `"struggling":false,"expected_disc_out_unix":1800003600,"expected_in_library_unix":1800006600,"expected":"No estimate yet."}`. |
| `ipc.rs`, `progress_names_its_part_and_its_limit` | it ends in `"fraction":0.5,"part":"reading"}` and in `"fraction":0.0,"limit_s":14400}`. |

- [ ] **Step 1: Write the failing tests** of the table, in `pace/tests.rs` where it names no other file. **Run** `CARGO
  test -p lazymkv-core --locked --offline -- pace ipc`. Expected: it does not compile.
- [ ] **Step 2: Implement.** `add` removes the oldest sample of the same kind (for `Rip` and `Copy`: the same kind,
  drive and disc) while there are more than `PACE_KEPT`. `read` hands every sample to `add`; one that `add` refuses is
  an Err. `middle` scales with `ms * size / sample.size` in `u128`, at most `u64::MAX`, then sorts. Run the same
  command, then `CARGO check -p lazymkv-engine --locked --offline`. Expected: PASS, clean. **Commit** `core: the speeds
  lazymkv measured, and room for the expected times`.

### Task 2: What is still to come, and when it ends

- **Files:** Modify `crates/core/src/pace.rs`, `pace/tests.rs`. **Interfaces:** Consumes Task 1, `job::State`,
  `plan::Mode`. Produces:
```rust
pub struct TitleWork { pub key: String, pub size: Option<u64>, pub out: bool, pub wanted: bool,
                       pub passes: Vec<PaceKind> }
pub struct JobWork { pub mode: Mode, pub disc_bytes: Option<u64>, pub titles: Vec<TitleWork>, pub menu: bool }
/// `disc` is None when the disc is out, `library` when the user is asked first.
pub struct ToCome { pub disc: Option<Vec<Work>>, pub library: Option<Vec<Work>> }
pub enum Wait { Share, Space, Makemkv, Network, Lookup, Tool, Answers, Disc }
pub enum Stage { Planning, Disc, File, Waits(Wait) }
pub fn stage(state: &State) -> Option<Stage>;                    // None: filed, failed, discarded
pub fn to_come(state: &State, work: &JobWork) -> Option<ToCome>; // None unless the stage is Disc or File
pub struct Running { pub work: Work, pub fraction: Option<f64>, pub from: f64, pub elapsed_ms: u64 }
pub struct JobLine { pub id: String, pub origin: Option<Origin>, pub stage: Stage,
                     pub running: Option<Running>, pub to_come: Option<ToCome> }
pub struct Places { pub count: usize, pub holders: Vec<String>, pub queue: Vec<String> }
pub enum When { At(u64), NotYet, Behind }                        // At: Unix seconds
pub enum Expected { Times { disc: Option<When>, library: Option<When> }, Waits(Wait) }
pub fn estimate(now_ms: u64, pace: &Pace, jobs: &[JobLine], places: &Places) -> BTreeMap<String, Expected>;
pub fn moved(sent: &Expected, now: &Expected) -> bool;  pub fn five_minutes(unix: u64) -> u64;
pub fn sentence(expected: &Expected, now_unix: u64, local: &dyn Fn(u64) -> String) -> String;
```
`TitleWork.out`: the title's rip or extraction is done. `passes`: any of `Subtitles`, `Reading`, `Levels`, `Checksums`.
`to_come` gives whole pieces; the caller takes out what is done or runs (Task 5). `local` gives `yyyy-MM-dd HH:mm`.

| State | Stage | `disc` | `library` |
|---|---|---|---|
| `Planned{Direct}`, `Ripping`, `RipVerified{after_copy: false}` | `Disc` | a `Rip` for each title not `out` | the file pieces |
| `Planned{Copy}`, `Copying` | `Disc` | one `Copy` of `disc_bytes` | None |
| `RipVerified{after_copy: true}`, `Ejected{after_copy: true}` | `Disc` | None | None |
| `Ejected{after_copy: false}`, `Inspecting` | `File` | None | the file pieces |
| `Extracting` | `File` | None | an `Extract` for each wanted title not `out`, then the file pieces |
| `Decided`, `Remuxing` | `File` | None | a `Remux` for each wanted title |
| `Verified` | `File` | None | an empty list |

The file pieces: each title's `passes` (`Mode::Copy`: the wanted ones'), a `MenuMap` when `menu` is set, a `Remux` for
each wanted one.

**How long a piece takes.** The running one, with fraction `f`, and `e` the time since its count began at the fraction
`b` (`elapsed_ms`, `from`; Task 5): when `f - b` is at least 0.05 and `e` is above 0, `e * (1 - f) / (f - b)`. Else,
with a middle `m`: `m * (1 - f)`, or without a fraction `m - e`, never below 0. A later one: its middle. Else it is
unknown, and every sum with it. Times are rounded to the millisecond, `At` down to the second. Sums saturate; a `count`
of 0 is 1.

**The places.** The body is given because the order matters:
```text
End = At(ms) < NotYet < Waits                                  (derived order)
ends = for each holder: Waits when its stage waits, At(now + its sum) when that is known, else NotYet
line = the queued jobs in order, ready at now; then the jobs of stage Disc as given, ready at their disc time
for each job of line, a job whose library is None left out:
    start = ready when ends.len() < count, else max(ready, sorted(ends)[ends.len() - count])
    end   = start when start is NotYet or Waits; else start + its library sum, NotYet when that is not known
    push end to ends
library: At -> At, NotYet -> NotYet, Waits -> Behind
```
A job of stage `Planning`, one without `to_come`, and one of stage `File` that neither holds a place nor is queued have
`NotYet` for each time that is still to come.

| Test | What it asserts |
|---|---|
| `a_running_piece_uses_its_own_speed_after_a_twentieth` | 0.5 after 600 s: `At(600)`; 0.049 with a middle of 3600 s: `At(3423)`; 0.049 without a middle: `NotYet`; 0.05 after 100 s without a middle: `At(1900)`; 0.5 from 0.3 after 600 s: `At(1500)`; with a middle of 3600 s, 0.5 from 0.48 after 600 s and 0.5 after 0 s: `At(1800)`. |
| `a_piece_without_a_fraction_counts_down_and_stops_at_nothing` | a menu map, middle 840 s: after 300 s 540 are left, after 900 s none. |
| `the_first_film_never_shows_a_guess` | an empty `Pace`, a rip without a fraction: `NotYet` twice. At 0.5 after 600 s: disc `At(600)`, library `NotYet`. |
| `the_running_rip_says_nothing_of_the_rips_after_it` | a season's disc with sizes 100, 100, 200, the first at 0.5 after 600 s, an empty `Pace`: disc `NotYet`. With one sample (100, 1200 s) and the second just begun: `At(3600)`. |
| `sums_saturate` | two remuxes to come, one sample of `u64::MAX` ms of their size: `At(u64::MAX / 1000)`. `Places` with a `count` of 0 and one holder gives what a `count` of 1 gives. |
| `what_is_to_come_in_every_state` | every row of the table, its stage included, for a film and a title not wanted, in both modes (in `Direct` the second is ripped and gets its passes, never a remux); None for every other state. |
| `one_place_first_come_first_served` | A holds the place with 1000 s left, B is queued with 500 s, C's disc is out in 200 s and needs 300 s more: library 1000, 1500, 1800. |
| `two_places_and_more_holders_than_places` | the same with two places: 1000, 500, 800. One place, two holders with 1000 s and 400 s, one queued with 100 s: 1100. |
| `a_waiting_job_in_a_place_leaves_those_behind_without_a_time` (Review Focus 1) | A holds the only place and waits for a share: A `Waits(Share)`, B `Behind`, C has its disc time and library `Behind`. With two places B has its time. When A runs and only its sum is not known, B is `NotYet`. |
| `a_copy_job_has_its_disc_time_and_moves_nobody` | disc `At`, library None; a queued job's time stays the same. |
| `moved_from_five_minutes_on` | `At(1000)` to 1299 and to 701 false, to 1300 and to 700 true; any other change of a `When`, a `Wait` or a None true; equal ones false. |
| `the_sentences` | every row of the table below, letter by letter, and one time a day ahead. `five_minutes`: 149 gives 0, 150 and 449 give 300. |

- [ ] **Step 1: Write the failing tests** of the table. In all of them `now_ms` is 0, and so is `from` where none is
  named. **Run** `CARGO test -p lazymkv-core --locked --offline pace`. Expected: it does not compile.
- [ ] **Step 2: Implement**, with the sentences below, and run the same command. Expected: PASS. **Commit** `core: when
  a disc is out and when its film is in the library`.

| `Expected` | The sentence |
|---|---|
| disc `At`, library `At` | `Disc out at about 21:40. In the library at about 22:50, if nothing has to be asked.` |
| disc `At`, library `NotYet` | `Disc out at about 21:40. No estimate yet for the library.` |
| disc `At`, library `Behind` | `Disc out at about 21:40. No time yet for the library: a job ahead of this one waits.` |
| disc `At`, library None | `Disc out at about 21:40. Then lazymkv needs your answers.` |
| disc None, library `At` | `In the library at about 22:50, if nothing has to be asked.` |
| disc None, library `Behind` | `No time yet: a job ahead of this one waits.` |
| disc None, library None | `lazymkv needs your answers next.` |
| any other `Times` | `No estimate yet.` |
| `Waits(..)` | `No time while it waits for ` and: `a share that does not answer.` (`Share`), `free space.` (`Space`), `MakeMKV: its licence or its version.` (`Makemkv`), `the internet: the disc needs a key.` (`Network`), `an answer about its title.` (`Lookup`), `a program that is missing.` (`Tool`), `your answers.` (`Answers`), `the disc in the drive.` (`Disc`) |

A time is `five_minutes` of the estimate through `local`, its last five characters. When the estimate lies 86 400
seconds or more after `now_unix`, ` on ` and the first ten characters follow: `21:40 on 2026-10-24`.

### Task 3: `ffmpeg`'s progress in a file

- **Files:** Modify `crates/tools/src/ffmpeg.rs`, `crates/fake-tools/tests/layer2.rs`. **Interfaces:** Produces:
```rust
pub const PROGRESS_FILE: &str = "progress.txt";
pub fn progress_args() -> Vec<String>; // put before a pass's own arguments
/// How far a pass over `seconds` of film is, by what its progress file holds; None while that says nothing.
pub fn progress_fraction(text: &str, seconds: u64) -> Option<f64>;
```

| Test in `ffmpeg.rs` | What it asserts |
|---|---|
| `progress_goes_to_a_file_and_never_to_a_pipe` | `["-progress", "progress.txt", "-stats_period", "5"]`; its comment names `packaging/ffmpeg/build.sh:198` and KP5-R10. |
| `the_last_whole_line_counts` | for 100 seconds, `out_time_us=25000000\nprogress=continue\nout_time_us=50000000\n`: 0.5. The same with `out_time_us=9900` and no line end after it, and with `out_time_us=N/A\n` after it: 0.5. |
| `the_end_is_the_end` | `out_time_us=99000000\nprogress=end\n` and `out_time_us=200000000\n`, of 100 seconds: 1.0. |
| `nothing_is_said_without_a_length` | `seconds` 0 with any text, an empty text, `out_time_us=-5\n`: None. |

- [ ] **Step 1: Write the failing tests** of the table. **Run** `CARGO test -p lazymkv-tools --locked --offline ffmpeg`.
  Expected: it does not compile. Implement, then run it again. Expected: PASS.
- [ ] **Step 2: Layer 2** (the tests with real programs, which CI runs). In
  `real_ffmpeg_streamhash_pass_lists_every_audio_stream` and in the test of the levels pass above it, put
  `progress_args()` before the pass's arguments. Assert that `progress.txt` in the work folder has a line `out_time_us=`
  with digits only after it, and that `progress_fraction(&text, 3)` is `Some(1.0)`. The count of tests in `ffmpeg.yml`
  stays. If CI shows only `N/A`, stop and report it: these passes then have no progress before their end. **Commit**
  `tools: ffmpeg says how far it is, in a file`.

### Task 4: The steps say what they do

- **Files:** Create `crates/engine/src/look.rs`. Modify `crates/engine/src/step10.rs`, `step10a.rs`, `menu_map.rs`,
  `steps.rs`, `lib.rs`, `owner.rs` (`TestHooks`, `start_until`), `testkit.rs`,
  `crates/fake-tools/tests/engine_file_phase.rs` (the exact arguments at 456 to 460). **Interfaces:** Consumes Tasks 1
  and 3. Produces:
```rust
// look.rs: runs `work` on this thread; another one calls `look` every `every`, never after `work` returned or panicked
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(5);
pub(crate) fn while_looking<R>(every: Duration, look: &(dyn Fn() + Sync), work: impl FnOnce() -> R) -> R;
pub enum News { Began(Work), Done { work: Work, ms: Option<u64> } } // steps.rs; ms None: nothing was measured
pub type PaceFn = Arc<dyn Fn(&str, u64, News) + Send + Sync>;       // the job, its generation, the news
// steps.rs, RealSteps, for `start_until`: without the first the news go nowhere; None is LOOK_EVERY
pub fn with_pace(self, pace: PaceFn) -> RealSteps;
pub(crate) fn with_look_every(self, every: Option<Duration>) -> RealSteps;
// step10.rs: read_streams gains `look: Duration`, `told: &(dyn Fn(u64, u64) + Sync)` (events read, events in all)
pub(crate) struct TitleRead { pub streams: BTreeMap<i64, StreamRead>, pub measured: Option<u64> } // its result
// step10a.rs: PassInputs gains
pub seconds: u64, pub look: Duration, pub began: &'a dyn Fn(), pub ended: &'a dyn Fn(Option<u64>)
// menu_map.rs: make_for_job gains `began: &dyn Fn()`, called once, just before STARTED_LINE is logged
// owner.rs: TestHooks gains, 20 ms in the harness
pub(crate) look_every: Option<Duration>
```

| Kind | `Began`; the size is `PlannedTitle.size` unless said here | `Done` with its time |
|---|---|---|
| `rip` | before every `rip` call in `rip_title`, so a moved index begins it again | `RipOutcome::Ripped`: `ripped.run.elapsed_ms` |
| `copy` | before the run in `copy_whole`, size `meta.json`'s `total_bytes` | `CopyOutcome::Copied`: `copied.run.elapsed_ms` |
| `extract` | before every run in `extract_title` | the run that gave the title: `extracted.run.elapsed_ms` |
| `subtitles` | before `step10::extract` | it returned Ok: `exit_file` of `<key>/evidence-mkvmerge.txt` |
| `reading` | at `told(0, all)`, size `all` | `TitleRead.measured` |
| `levels`, `checksums` | `PassInputs.began`: before the pass, and again before the second one at -30 dB | `ended`: the first pass's `elapsed_ms`; None after the second |
| `menu_map` | `began`; no title, no size | the mark says `Outcome::Map`: the time since `began`, by `Instant` |
| `remux` | before each title's `mkvmerge` | the run gave the file: its `elapsed_ms` |

`Began` goes out before the run's `run` line is written to job.log (`self.started`, `run_line`), for every kind
(`reading`: its first worker's), since the tests wait for that line. A pass (`subtitles`, `reading`, `levels`,
`checksums`) that ended without a time sends its `Done` with `ms` None at once. At the end of each title in
`extract_subtitle_evidence`, also of one skipped as complete, a `Done` with `ms` None goes out for all four, always; a
second `Done` changes nothing. `make_menu_map` always ends with a `Done` for `MenuMap`. A rip, copy, extraction or remux
that gave no file sends no `Done`. Progress:

- **Step 10.** The extraction gets the title's progress callback in place of `no_progress`; `mkvmerge`'s own lines flow
  already. `read_streams` first counts the events of all streams (`packet_events` over each packet list) and calls
  `told(0, all)` when `all` is above 0. Each worker runs inside `while_looking`, which calls `told(before + lines,
  all)`: `lines` is the number of line feeds in `<title_work>/s<n>/sub-<n>.ocr.jsonl`, at most the stream's events.
  After a stream `before` grows by its events, read or not. The step sends `read / all`. `measured` is the sum of the
  `wall_ms` when every stream was read and `all` is above 0.
- **Step 10a.** `Runner::run` puts `progress_args()` before the arguments of the levels pass, its second pass and the
  checksum pass only. It runs them inside `while_looking`, reads `PROGRESS_FILE` in the run's folder and sends
  `progress_fraction` with `seconds`; an unreadable file is no news. `command.txt` stays as `ffmpeg_args` gives it.
- **The menu step** sends one progress at `began`: no title, fraction 0.

| Test | What it asserts |
|---|---|
| `look.rs`, `it_looks_while_the_work_runs` | every 1 ms; the work waits on a channel that the third look fills. |
| `look.rs`, `it_never_looks_after_the_work` | an `every` of one hour and a work that returns at once: the call returns with 0 looks; with a work that panics, `catch_unwind` around the call gives the panic. |
| `menu_map.rs`, `began_is_called_once_and_only_for_a_run` | once for a run that makes a map; never with the agent off, with a mark that says ended, and without the folder of menu files. |
| `engine_file_phase.rs`, `with_the_setting_off_step_10a_writes_only_streamhash_txt_in_both_places` | as today, and the pass's exact arguments begin with the four of `progress_args()`. |

- [ ] **Step 1: Write the failing tests** of the table. **Run** `CARGO test -p lazymkv-engine --locked --offline look`.
  Expected: it does not compile.
- [ ] **Step 2: Implement.** The sender that ends the watcher lives in the frame that runs `work`, so a panic ends it
  too. Run `CARGO test -p lazymkv-engine --locked --offline -- look menu_map step10`, then `CARGO test -p fake-tools
  --locked --offline --test engine_file_phase -- --test-threads=2`. Expected: PASS. **Commit** `engine: the long steps
  say how far they are`.

### Task 5: The owner thread keeps the pace

- **Files:** Create `crates/engine/src/pace.rs`. Modify `crates/engine/src/owner.rs`, `ipc_server.rs`, `file_phase.rs`,
  `store.rs`, `lib.rs`, `steps.rs` (`needs_step10`), `step10.rs` (`ocr_streams`). **Interfaces:** Consumes Tasks 1 to 4,
  `SlotQueue`, `slot_events`, `placed`, `job::reduce`, `menu_map::{MARK_FILE, RUNNER_SECONDS}`, and the `AgentSeam` that
  the menu runtime's step 3 puts into the owner's `CheckEnv` (`agent`). Produces, all `pub(crate)`:
```rust
// pace.rs: the one place that knows which passes are to come
fn passes_to_come(scan: &Scan, typed: &Disc, planned: &PlannedTitle, settings: &Settings)
    -> Result<Vec<PaceKind>, String>;
fn menu_to_come(agent: &AgentSeam, host: &dyn Host, job_dir: &Path, record: &JobRecord, settings: &Settings) -> bool;
pub(crate) struct Watch { .. } // by job, in memory: the running piece, the done ones, the facts; SETTLE_MS is 120_000
fn began(&mut self, job: &str, work: Work, now_ms: u64); // also takes the piece out of the done ones
fn fraction(&mut self, job: &str, fraction: f64, now_ms: u64);  fn ended(&mut self, job: &str, work: &Work);
fn stopped(&mut self, job: &str); /* nothing runs */  fn forget(&mut self, job: &str);
fn running(&self, job: &str) -> Option<PaceKind>;
fn line(&mut self, job_dir: &Path, record: &JobRecord, settings: &Settings, state: &State, now_ms: u64)
    -> Option<JobLine>;
// menu_map.rs, for make_with too: its checks from the disc ID to HOME, before the lock, moved unchanged
fn ready(seam: &AgentSeam, host: &dyn Host, record: &JobRecord, settings: &Settings) -> Result<Ready, String>;
// steps.rs, for needs_step10 too; step10.rs, for ocr_streams too (None, "", eng, en, und)
fn step10_due(scan: &Scan, typed: &Disc, planned: &PlannedTitle, rip_log: Option<&str>) -> Result<bool, String>;
fn read_language(language: Option<&str>) -> bool;
// file_phase.rs, SlotQueue; store.rs, Store; owner.rs, where Msg::Progress gains `generation` too
fn places(&self) -> Places;
fn pace(&self) -> Result<Pace, String>;  fn write_pace(&self, pace: &Pace) -> io::Result<()>;
Msg::Pace { job: String, generation: u64, news: News }
```

**Which passes are to come** is known here and nowhere else:

- *Plan 4 not merged:* `Subtitles` when `step10_due` without a rip log, and then `Reading` when the title has a subtitle
  stream with a `read_language` whose codec is not text (`is_text_codec`). For a title with sound, `Levels` when
  `keep_tuning_evidence` is on, else `Checksums`.
- *Plan 4 merged:* `passes_to_come` also takes the job folder and asks plan 4's `engine::passes::runs`, which says what
  runs, due or asked for as evidence: with `<key>/passes.json`, and until that is there with one filled from
  `keep::passes` over the scan's facts. `step10` gives `Subtitles` and `Reading` as above, `Evidence` and `Levels` give
  `Levels`, `Hashes` gives `Checksums`, the others nothing. A pass counted and then passed over leaves at the end of its
  title (Task 4). `menu_to_come` also asks for `Pass::MenuMap`. Whoever comes second makes this one change, with the
  test `a_pass_that_does_not_run_is_not_counted`: one with nothing due, the evidence off and then on.
- `menu_to_come` asks what `make_with` asks before it refuses: `menu_agent_command` is not off, there is no `MARK_FILE`,
  the job folder has the folder of menu files, and `ready` is Ok (a disc ID, a runtime, the programs, HOME). So a job
  that will get no map waits for no speed of maps.

| Where | What the owner thread does |
|---|---|
| start | `start_until` wires `with_pace` to `Msg::Pace` as it wires `with_struggling`. `Store::pace` is read once; an absent file is the empty one. Err: the empty one, and the line `pace.json is dropped, so the expected times begin anew: <reason>`. |
| `Msg::Pace` | A `Done` with a time becomes a sample whatever its generation, for `Rip` and `Copy` with the job's drive and `disc_format`; a kept one is written at once by `write_pace`, as `write_drives` writes but without `refuse_foreign`. An error is the line `pace.json could not be written: <reason>`, and the engine goes on. |
| generations | All else in `Msg::Pace`, and every `Msg::Progress`, counts only for the generation whose worker runs, as in `on_struggling`. |
| `on_progress` | gives `Watch` every finite fraction, held to 0 to 1, also without a client, but never one of `MakeMenuMap`: its 0 would stop the count down. `part` is the running kind in the step `ExtractSubtitleEvidence`. For `MakeMenuMap`, `limit_s` is `RUNNER_SECONDS` and the gate is not asked. |
| `quiet_message` | `Msg::Pace` has its own arm: a `Done` with a time is kept as above, all else is dropped. A forced shutdown makes the generation of every step it cancels stale (`shutdown`, 5595), so their progress stops too, and the function's comment says so. |
| the end of a step | `on_step_done` calls `stopped`. A persisted transition into a state without `to_come` calls `forget`. |
| `Watch::line` | takes the running and the done pieces out of `to_come`. `TitleWork.out` is `is_done`. The facts come from `scan.txt` and `meta.json` in the job folder, are kept with the plan they were read for, and are read again when the record's plan differs; `ready` is asked once with them, the mark every time. Facts that could not be read are not tried again before that, and `to_come` is then None. |
| the count | `began` starts it: now, at the fraction 0. A fraction below the last one, or a `now_ms` below the last one seen (in `fraction` or `line`), starts it anew: now, at the newest fraction. `line` gives the time since then as `elapsed_ms` and that fraction as `from`; `fraction` is None until `SETTLE_MS` have passed since then. |
| the state | the record's; for a job in `slot_events` the one `reduce` gives for its event. A job in `placed` has the stage `Waits(Disc)`. Jobs go to `estimate` by (`created_unix`, `id`). |
| the summary | `Owner::expected(&mut self) -> BTreeMap<String, Expected>` alone calls `estimate`. `snapshot_jobs` and `publish` put the two times and the `sentence` in; `history_page` puts none. `local` is `Host::local_time` of the seconds times 1000 (saturating), cut to its first 16 characters. `publish` and `snapshot` become `&mut self`, since `Watch` keeps facts. |
| `publish` | keeps what it sent. After a persisted transition, an admitted progress and a `Msg::Pace`, and only with a client, it runs for every job whose `Expected` has `moved` since. A snapshot keeps what it showed only for jobs with no entry yet. |

| Test | What it asserts |
|---|---|
| `the_passes_to_come_follow_today_s_rules` | `movie-direct` with the evidence kept: `[Levels]`, else `[Checksums]`; `movie-direct-two-subs`: `[Subtitles, Reading, Checksums]`; `movie-direct-no-audio`: neither sound pass. |
| `the_menu_map_is_to_come_only_when_it_will_run` | true with an agent, the folder, a disc ID, a runtime, the programs and no mark; false when any one is missing, and with the mark. |
| `a_piece_that_is_done_or_runs_is_not_to_come` | three rips, the first `ended`, the second `began`: `disc` holds the third alone. After `stopped` without `ended` the second is in it again (an unread title, PU-5). A levels pass that `ended`, `began` again and `ended` is not to come. |
| `a_rip_that_opens_the_disc_has_no_speed_yet` (Review Focus 5) | `began` at 0 s; fractions 1.0 at 2 s, 0 at 6 s, 0.6 at 90 s, 0 at 92 s, 0.1 at 200 s, `line` after each and at 211 s: no fraction. At 212 s: 0.1, `from` 0, 120 s. |
| `a_clock_set_back_counts_anew` (Review Focus 5) | `began` at 1000 s, 0.5 at 1600 s. `line` at 1300 s: no fraction, 0 s. 0.6 at 1500 s, `line` at 1500 s: 0.6, `from` 0.5, 200 s. |
| `a_title_ripped_again_counts_whole_from_its_second_start` (Review Focus 2) | `ended`, the record not verified yet: not to come; `began` again: it runs from the new time without a fraction. |
| `another_plan_is_read_again` | the same job with a plan of other titles gives those. Without `scan.txt`: `to_come` None; with the file back and the same plan: None still; with another plan: its pieces. |
| `store.rs`, `pace_json_is_replaced_whatever_it_held` | `{` gives Err; after `write_pace`, `pace` gives what was written. |
| `file_phase.rs`, `places_shows_the_holders_and_the_line_in_order` | two holders, two queued, a capacity of 2: `Places` with all three. |

- [ ] **Step 1: Write the failing tests** of the table, in `pace.rs` where it names no other file, with the scans under
  `corpus/scenarios`. **Run** `CARGO test -p lazymkv-engine --locked --offline pace`. Expected: it does not compile.
- [ ] **Step 2: Implement.** Run the same command, then `CARGO test -p fake-tools --locked --offline --test engine_ipc
  -- --test-threads=2`. Expected: PASS, with `engine_ipc.rs` unchanged. **Commit** `engine: the expected times`.

### Task 6: The whole engine

- **Files:** Create `engine_pace.rs` in `crates/fake-tools/tests` and three scenarios under `corpus/scenarios`. Modify
  `common/mod.rs`, `engine_restart.rs`, `ctl_engine.rs`, `engine_menu_map.rs`.

| Scenario | What it is |
|---|---|
| `movie-direct-rip-half` | `movie-direct-hang` with `hang_after_line` 4: the rip stands at one half |
| `movie-direct-levels-half` | `movie-direct`'s `ffmpeg.json`, its levels pass with `creates_first` for a `progress.txt` that holds `out_time_us=3575000000` (half of 1:59:10) and `hang_after_line` 0 |
| `movie-direct-two-subs-half` | `movie-direct-two-subs`' `lazymkv-ocr.json`, its second stream with `creates_first` for a `sub-1.ocr.jsonl` of one line and `hang_after_line` 0 |

**Helpers** in `common/mod.rs`: `hang_without_the_stall_rule`, moved from `engine_restart.rs`, where it raises `no_line`
alone. A rip that hangs is ended after `exit_wait` without a line and marked after `stall`, so these two become 600 s
too. Every test here calls it. `with_pace(&h)` writes a `pace.json` with ten equal samples each of a rip in `tok0` from
`blu_ray` (3600 s), checksums (1200 s) and a remux (1800 s), all of 4096 bytes, the size of `movie-direct`'s title, and
restarts the engine. Ten keep a stand-in's few milliseconds out of the median. `seen(&h, id)` gives the job from a new
client's snapshot. The harness's clock stands still at 2026-10-24 00:00:00 ("the start"); its local time is UTC.

| Test | What it asserts |
|---|---|
| `the_first_film_shows_the_rip_s_own_time` | `rip-half`, no `pace.json`. When job.log has the rip's `run` line, `seen` has neither number and says `No estimate yet.` The clock moves 600 s. Wait until `seen` has a disc time: the start plus 1200, no library time, `Disc out at about 00:20. No estimate yet for the library.` |
| `the_second_film_has_both_times_from_the_start` | `with_pace`, `movie-direct-hang`, in `Ripping`: the start plus 3600 and plus 6600, `Disc out at about 01:00. In the library at about 01:50, if nothing has to be asked.` |
| `a_job_behind_another_counts_it` | `with_pace`, `movie-direct-remux-hang`: A in `Remuxing`, then `disc-b` until its job is `Ejected`: A the start plus 1800, B plus 4800. |
| `a_job_behind_a_waiting_job_has_no_time` (Review Focus 1) | A becomes `AwaitingShare` as in `engine_file_phase.rs:587`, then the share answers again. The clock stands still, so A goes on waiting. `disc-b` until `Ejected`: B has no number and says `No time yet: a job ahead of this one waits.`; A says `No time while it waits for a share that does not answer.` |
| `a_copy_job_has_a_disc_time_only` | `copy_only()`, a `pace.json` with one copy in `tok0` from `blu_ray` of size 1 in 1000 ms. The `job_update` for `Copying` has the start plus as many seconds as `meta.json`'s `total_bytes`, no library time, and a sentence that ends in `Then lazymkv needs your answers.` Held: no number, `No time while it waits for your answers.` |
| `a_restart_leaves_no_sample_and_begins_the_piece_again` (Review Focus 3) | `rip-half`, the clock moves 600 s, `h.restart()`: no `pace.json`. When job.log has the second `run` line and `seen` has answered once, the clock moves 120 s. Wait until `seen` has a disc time: now plus 120. |
| `a_damaged_pace_json_is_dropped_and_replaced` (Review Focus 4) | a rip of `"size":0` in the file, `h.restart()`, `movie-direct` until `Filed`: `engine.log` has one line that begins with `pace.json is dropped`, and the file reads through `Pace::read` with one `rip`, one `checksums` and one `remux` of 4096 bytes each. |
| `a_moved_estimate_is_told_once_and_a_still_one_is_not` | `with_pace`, `movie-direct-remux-hang`, A in `Remuxing`, a client. The clock moves 600 s; `disc-b` until `Ejected`: no push is a `job_update` of A, whose end is still the start plus 1800. The clock moves to the start plus 2400 and `disc-c` goes in: one `job_update` of A, the start plus 2400. |
| `the_levels_report_ffmpeg_s_progress` | `levels-half`, `keep_tuning_evidence` on: wait for a `progress` with `step` `ExtractSubtitleEvidence`, `part` `levels`, the title's key and 0.5. |
| `a_second_levels_pass_leaves_no_sample` | `movie-direct-clip`, `keep_tuning_evidence` on, until `Filed`: `pace.json` holds one `levels`. |
| `the_reading_reports_its_events` | `two-subs-half`: the same with `part` `reading` and 0.75, three events of four. |
| `engine_menu_map.rs`, `the_menu_step_says_its_limit_and_counts_down` | `with_pace` and ten `menu_map` of 840 s, the explorer's plan `{"fault": "hang"}`: a `progress` with `step` `MakeMenuMap`, `fraction` 0, `limit_s` 14400 and `title` null. The clock moves 300 s: the library time is still the start plus 2640. |
| `engine_menu_map.rs`, `a_map_that_was_made_leaves_a_sample` | `pace.json` holds one `menu_map` without a size. |
| `ctl_engine.rs`, `status_carries_the_expected_times` | `status` for the second film prints both numbers and the sentence. |

- [ ] **Step 1: Write the failing tests** of the table, in `engine_pace.rs` where it names no other file.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_pace -- --test-threads=2`, the same
  with `--test engine_menu_map`, and with `--test ctl_engine status`. A failure is a fault of Task 4 or 5: repair it
  there. Expected at the end: PASS. **Commit** `tests: the expected times through the whole engine`.

### Task 7: Documents and close (controller)

- [ ] **Step 1:** One fresh opus reviewer reads the whole branch (`git diff origin/main...HEAD`) against this plan, the
  design's part 11 and the Review Focus. One wave of fixes, then the same reviewer looks once more.
- [ ] **Step 2: The notes.** A part "Expected times" in `docs/phase5/what-to-keep.md` (create it when plan 1 has not),
  in the form of `docs/phase3/failures.md`, with a made-up `pace.json`, the sentences, the rulings and "For the owner to
  check". In `docs/phase2/engine.md`: the keys and `pace.json`. If the problem report (`crates/core/src/report.rs`) is
  on main, it gets rows for `pace.json` (it holds no title) and the three keys; else the notes say so.
- [ ] **Step 3: The spec.** 6.4: steps 10 and 10a report their progress; status names the two times (line 235). 13,
  Status: the two times and the sentence. 16.1, PU-8: this half is built, with the pull request's number.
  `README.md:243`: "Every job with its expected times, the settings and the self-test, at this moment". **Commit**
  `docs: the expected times`. Then **stop for the owner's word** to push, to open the draft pull request, and to start
  `ffmpeg.yml` by hand on the branch once: it runs Task 3's layer 2 with lazymkv's own `ffmpeg`.
- [ ] **Step 4:** Read both results, repair what fails, ask again before each push. Report the KP5-E rulings. When all
  is green, ask for the word to mark it ready.

## Not in this plan

- Skipping a pass (plan 4), and how the times look in the tray app (phase 5a's app reads the two numbers).
- Times in notifications, for a disc that waits in a second drive, and for a job before its plan.
- The exact sentences of held, waiting and failed jobs (phase 4b).
- Extras: they have no `passes` in `TitleWork`; plan 6's Task 6 adds `to_file` there, for their `Remux` in `Verified`.
