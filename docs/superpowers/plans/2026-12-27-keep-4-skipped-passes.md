# What to Keep, 4 of 6: Skipped Passes. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lazymkv measures a title only where the result can change what is kept or asked, and says why it skips one.

**Architecture:** A pure table in `core::keep::passes` says, from the answers and the file's own facts, which passes a
title needs. The engine writes the result to `<key>/passes.json` before the first pass, runs what is due, and follows
that file after a restart. Decide makes the table again, reads only what is due, and asks where that is missing.

**Tech Stack:** Rust (the workspace toolchain, `serde`), `ffmpeg`, `ffprobe`, `mkvmerge`, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"): part 10, 9.2, 9.3
(`audio_reference_unclear`), 12 (pull request 4), 13, 14, KC-19, KC-26, KC-28. Beside it `2026-10-04-lazymkv-design.md`
("the spec"), 6.4, 7, 8.6, 8.7, 17 row 13, and `2026-12-04-menu-agent-mode-design.md` ("the agent design"), 8.4, 8.8, 9.

**When:** after plans 1 to 3 and the menu runtime's step 3. PU-5, phase 4b and plan 5 touch `steps.rs` or `owner.rs`
too; whoever is second merges main first. Line numbers are those of main `4b199eef`.

**Words.** *Levels*: how loud a sound track is, every 20 ms; they tell a commentary from the film's sound. *Main track*:
the one the others are measured against. *Checksum*: a number equal for two tracks with the same data. *Compact copy*:
the small sound file kept as *the evidence*, the setting `keep_tuning_evidence`. *Dub*: the sound in another language.

## Global Constraints

- The Mac's command prefix, written `CARGO` below: `env RUSTUP_AUTO_INSTALL=0 CARGO_INCREMENTAL=0
  CARGO_PROFILE_DEV_DEBUG=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
  Every run adds `--locked --offline`. Never shorten it.
- Few local builds: only the crate a task changes, with a test filter, never `--workspace`. The whole suite, clippy and
  rustfmt are CI's. One `target` folder, never shared with another worktree.
- `Cargo.lock` does not change, the protocol stays at `v` 1, and `core` stays pure (RP19).
- The controller commits, one signed commit per task, without an attribution line, never `--no-gpg-sign` or
  `--no-verify`. `git log -1 --format='%G? %an <%ae> %cn <%ce>%n%B'` then shows `G` and the noreply address.
- No push, pull request, merge, install on the mini PC or read of the tuning share without the owner's word for it.
- Every subagent is given a `model`: sonnet for Tasks 1 and 4, opus for the others and for the reviews.
- The repository is public: no title of the owner's discs, job ID, fingerprint, host, share, path or user name.
  `scripts/phase0/check-names.sh` exits 0 before every commit.
- With `before_choices`, as in older jobs, today's passes run and no document changes. A user reads "movie", not "film".
- Plain short sentences, no long dashes, no Mermaid. Rulings made while building are KP4-E1 and so on, in the ledger
  `.superpowers/sdd/2026-12-27-keep-4/progress.md` (git-ignored).

## Questions for the owner

"Yes, as recommended" takes both.

1. **The trial on dubs.** Can lazymkv tell a dub from a commentary by its levels? No recording proves it yet. No disc is
   needed: the compact copies hold the dubs. One of them is on the Mac already.
   - (a) **Copy three more from your tuning share to the Mac** (*recommended*), 1 to 2 GB each, deleted after.
   - (b) Only the one on the Mac. One film alone cannot pass the trial, so Task 1's "no" is built.
2. **The proof on your own recordings.** A skipped pass must never change a decision. CI does not have your recordings.
   - (a) **One test run on the Mac over all of them** (*recommended*), with one build of the tool crate.
   - (b) No such run: CI's made-up titles alone prove it.

## This plan's rulings

A pass is skipped only when it is certain that nothing it finds changes what is kept or asked. In doubt it runs.

- **KP4-R1. The second row of 10.1 follows 9.2.** 10.1 measures against any track in a language left out; 9.2 and plan
  1's `reference()` know only the film's own there. So the row is due when `reference()` is in a language that is not
  chosen (KP1-R10). If wrong: a lone German commentary is kept unasked where the disc lacks the film's own Japanese.
- **KP4-R2. "Open" and "would be kept"** leave `sound_tracks` aside. A simpler copy, which is no second copy itself
  (KP1-R5), and a track the user answered for are never measured. While nobody knows the film's own language, every
  language counts as chosen, and the first open track stands in for a missing `reference()`. If the list then names
  neither the own language nor every one, the second row counts as due, against the disc's first open track in a
  language not named. A list with the own language can never need that row. Found in the final review of plan 1:
  `decide_audio` counts verdicts only when they were measured against `reference()`, so it must take that stand-in as
  the reference too. Else every such job is held, or a lone commentary is filed unasked. `core/src/tracks/audio.rs`
  joins the files of the task that builds this row, with a test: `List([deu])`, own language unknown, English (1),
  German (2).
- **KP4-R3. Events from the file's counts:** half the frames, rounded up, for a Blu-ray's subtitles (PGS), the frames
  for every other kind. The rules get them unless the answers are `before_choices`.
- **KP4-R4. Full English tracks without measured times,** as when every kind is kept, form one dialogue group: the
  fewest events are ordinary, the most for the deaf, the others `Further`. If wrong: a commentary shows by itself.
- **KP4-R5. In other languages** the file's counts only name and flag (9.2), and no pass is due for them: an unmarked
  short track under 150 events is the one for foreign parts, and of exactly two unmarked full ones the longer is for the
  deaf. Three or more keep the plain name. All of them stay, as a "no_mark" one does (KP2-R4).
- **KP4-R6. One decode serves both.** With the evidence on and the levels due, the asked main track is the level
  folder's, and today's main track and candidates are candidates beside the asked ones. The rule is given only the asked
  ones. If wrong: a tuning folder can have another main track than today.
- **KP4-R7. The table is made again** each time the measuring step runs, and in every Decide for its plan: a name found
  late, an answer in review or a late description of TheDiscDB can change it. If what was measured does not cover it,
  the step measures the title again. Decide cannot, since an answer in review starts Decide alone: it raises
  `audio_reference_unclear` for the levels and the checksums, `subtitle_ambiguous` for the subtitles, and the new note
  `pass_missing`, as for a due pass without results. If wrong: a job is asked about once too often.
- **KP4-R8. A tool is asked for only when a pass needs it.** Today every job waits for `ffmpeg` and `ffprobe` here. A
  file whose tracks do not match the disc's listing measures nothing; its job is held for that already.
- **KP4-R9. A menu map that is not made** holds no job. It has a line in `job.log` and the note `menu_map_not_needed`.
- **KP4-R10. The self-test passes an unset `tuning_root` while the evidence is off,** as it will be for new users.
- **KP4-R11. If the trial says no** (Task 1): no second row, and in the first a candidate must be in the main track's
  language, in English or in the film's own, as today. A verdict on any other track, a dub, is not read.
- **KP4-R12. A menu map checks both kinds of choice,** as today. 10.1 wants only those left out. But a menu that calls
  the main track a commentary drops nothing (EO-11), so a narrower check could drop what the whole one keeps. If wrong:
  a replay or two more for who keeps one of the two kinds.
- **KP4-R13. When the menu can matter although every kind is kept.** Always with a main track in a language left out:
  the menu can say that the one kept track is a commentary. Also with one in another language than the film's own beside
  a track without a language (KP1-R8). Never for a title with one sound track, simpler copies aside: the menu could only
  doubt the one sound there is. The price (KO-5): when nothing else needs the menu, a kept commentary that only the menu
  would name keeps an ordinary name and place, and can play first.

## Where each part is built

| The design says | Task | The test that pins it |
|---|---|---|
| Dubs first (10.3, KC-26) | 1 | Task 1's outcome rule, in the ledger and the notes |
| The table, every cell (10.1, 10.4) | 2 | `every_answer_and_every_title_shape_gives_the_cell_written_here` |
| The lone commentary (9.3, 10.1 second row) | 2 | `the_second_row_is_a_reference_in_a_language_left_out` |
| The file's own counts (10.2) | 2, 3 | `counts_say_what_is_full_and_short_where_nothing_was_measured` |
| Levels without a compact copy (10.3) | 4 | `the_level_pass_alone_writes_the_same_series_as_the_whole_pass` |
| Only due passes are read (10.1, 10.3, KC-28) | 5 | `a_result_measured_for_the_evidence_is_not_read` |
| A missing measure is never read as an empty track (10.3) | 5 | `a_due_pass_without_a_result_is_asked_about` |
| Fixed before the first pass, restart (10.3) | 6 | `a_restart_follows_passes_json_not_the_setting` |
| The menu map (10.1, KC-19) | 7 | `a_map_that_can_change_nothing_starts_no_agent` |
| The player's languages (9.2) | 7 | `the_player_gets_the_first_languages_and_an_english_menu` |
| A skip is safe (10.4) | 8 | `taking_away_what_is_not_due_changes_nothing` |

## Review Focus

1. A film named only while its job waits: what it needs is measured first. Task 6,
   `a_film_named_while_the_job_waits_gets_the_passes_it_needs`.
2. One named only in review: Decide uses what was measured, or asks. Task 5,
   `a_film_named_in_review_is_measured_or_asked_about`.
3. The engine stops in the level pass: no half series is read. Task 6, `a_stop_in_the_level_pass_measures_again`.
4. No `ffmpeg`, and nothing is due: the film is filed. Task 6, `a_job_with_nothing_to_measure_asks_for_no_tool`.
5. The evidence on and off: the same tracks and questions. Task 6, `the_evidence_setting_changes_no_decision`.

## File structure

| File | Change |
|---|---|
| `crates/core/src/keep/passes.rs`, `keep/passes/proof.rs` (new) | the table, `PassesFile`, the menu's languages; the second proof |
| `crates/core/src/recording/files.rs`, `tracks/mod.rs`, `tracks/subtitle.rs`, `audio/pass.rs`, `audio/rule.rs` | the file's counts and the rule that uses them; the levels alone |
| `crates/core/src/decision.rs`, `review.rs` | the question and the note of a missing pass; the note of a map not needed |
| `crates/dev/src/cmd/passes.rs` (new), `decide.rs` | the passes of a title; reading only what is due |
| `crates/engine/src/passes.rs` (new), `steps.rs`, `step10a.rs`, `staged.rs`, `file_phase.rs`, `selftest.rs` | fixing, running, restarting; `tuning_root` |
| `crates/engine/src/menu_map.rs` | the gate, the player's languages |
| `corpus/scenarios/movie-direct-two-audio`, `-two-audio-alike`, `-two-audio-commentary`, `-marked-first`, `-three-audio` (new, made up) | two English sound tracks: unlike, equal in size, the second with a commentary's levels; a lossless one marked as a commentary before two plain ones, so that today's main track is not the asked one; an English and two French ones, whose lookup answers late |

### Task 0: Start (controller)

- [ ] **Step 1:** The two answers go into the ledger; another one than recommended is worked into the plan first. Merge
  `origin/main`. Look up in the merged code every name this plan takes from plans 1 to 3 and write each difference to
  the ledger. Then `CARGO build -p lazymkv-dev --locked --offline`, for Task 1.

### Task 1: The trial on dubs (controller, a sonnet subagent for the runs)

- [ ] **Step 1: Stop for the owner's word** to read three compact copies from the tuning share (question 1), chosen by
  their `audio-proxy.json`: whole films with their own track and dubs in two languages or more; one full of talk, one
  not English, two with a marked commentary. Copy each `audio-proxy.mka` and its JSON to `dubs/<n>/` beside the ledger.
- [ ] **Step 2: Measure** each film twice, with `lazymkv-dev levels-from-proxy dubs/<n>/audio-proxy.mka dubs/<n>/<run>
  --main <main> --cand <list>`, then `lazymkv-dev audio-report dubs/<n>/<run>`:
  - `own`: the film's own track is the main one, against a dub in each other language and the marked commentary.
  - `dub`, the second row's case: one dub is the main track, against the other dubs and the marked commentary. The
    film's own track stays out, since beside it a commentary in its language is only noted.
- [ ] **Step 3: Judge.** The ledger gets each verdict with its measures. Where the position veto holds, the verdict is
  the one the report gives as "rows 3 to 9 alone", so that the veto alone never makes a "no". **Yes** needs all three:
  at least three dubs as candidates, in two languages, from two films, none of them `commentary`,
  `commentary-cross-language` or `reference-unclear`; in an `own` run a marked commentary that is `commentary`; in a
  `dub` run a marked commentary that is `commentary-cross-language`. Anything else is **no**, also one failing dub.
- [ ] **Step 4: On "no"** KP4-R11 holds. Task 2 takes its cells for "no", writes the second row's test as
  `a_dub_is_not_judged`, and makes plan 1's rule in `tracks/audio.rs` pass over a verdict on a dub. Task 9 corrects the
  design's 10.1 and KC-26. Nothing else changes. Delete `dubs/`.

### Task 2: The table

**Files.** Create `crates/core/src/keep/passes.rs`; modify `keep/mod.rs`, `tracks/mod.rs`, `recording/files.rs`.
**Interfaces.** Consumes plan 1's `Answers`, `own_language`, `decide_audio`, `reference`, plan 2's
`Languages::of_subtitles`, and `tracks::subtitle::step10_runs`. Produces, with `Clone, Debug, PartialEq`:
```rust
// keep/passes.rs, but for `Counts`, in tracks/mod.rs: what the file says of one track. Copy, Default.
pub struct Counts { pub frames: Option<u64>, pub bytes: Option<u64> }
// recording/files.rs: `tag_number_of_frames` and `tag_number_of_bytes`, digits in a string, or a number
impl MkvTrack { pub fn counts(&self) -> Counts; }
pub enum Pass { Levels, Checksums, Subtitles, MenuMap }  // Copy; `ALL`; `name()`, below
pub struct Due { pub due: bool, pub why: &'static str }  // Copy
pub enum Standing {  // Copy; before anything is measured (KP4-R2)
    Open, NoLanguage, NotChosen,  // not marked: in a chosen language, without one, in one that is not chosen
    Settled,                      // kept whatever is measured: marked and kept by its answer, or the user said "keep"
    Out,                          // left out whatever is measured
    Simpler,                      // a simpler copy, kept or not: it counts with its track
}
pub enum MainIs { Own, LeftOut, Other }  // Copy; its language: the film's own; one not chosen; another chosen one
/// `language`: by `lang::norm_lang`. `format`: the file's name for it, before there is a file the scan's.
pub struct Sound { pub stream: u32, pub standing: Standing, pub language: Option<String>, pub format: String,
                   pub counts: Counts }
/// `timed`: English subtitles are chosen, and `step10_runs` holds.
pub struct TitleFacts { pub sound: Vec<Sound>, pub main: Option<(u32, MainIs)>, pub timed: bool }
/// By scan stream: the file's format name (`MkvTrack.codec`) and its counts. Empty before there is a file.
pub type FileTracks = BTreeMap<u32, (String, Counts)>;
impl TitleFacts { pub fn read(title: &Title, work: &Wanted, audio: &AudioFacts<'_>, removed: &BTreeSet<u32>,
                              file: &FileTracks, answers: &Answers) -> TitleFacts; }
pub fn passes(answers: &Answers, facts: &TitleFacts) -> Vec<(Pass, Due)>;  // one for each pass, in `ALL`'s order
/// The main track and the tracks in question, when the levels are due.
pub fn level_streams(answers: &Answers, facts: &TitleFacts) -> Option<(u32, Vec<u32>)>;
pub fn counted_events(codec: &Codec, counts: Counts) -> Option<usize>;  // KP4-R3
```

L is "`commentaries` out, or `first`"; M is "either kind out, or `first`"; C is "`same_track_twice` out"; T is "not
every kind of subtitles is kept", `both` for the deaf included: the text can make any kind doubtful (plan 2).

| Pass, its `name()` | When | `why` |
|---|---|---|
| "sound levels" | `commentaries: leave_out` | "a commentary that nothing marks would be left out, and one of these tracks could be one" |
| | else `sound_tracks: first` | "only one track of each language stays, and it must not be a commentary" |
| | else the second row | "the movie's own language is left out or not known, and a commentary must not pass for the movie's sound" |
| "sound checksums" | due | "two tracks have the same format and size, and a second copy would be left out" |
| "subtitle timing and reading" | due | "there are two or more tracks, and the answers do not keep every kind" |
| "menu map" | M | "the menu can name a track that the answers leave out" |
| | else due | "the menu can say that a kept track is not the movie's sound" |
| any, not due | L, C, T or M is false, or no English is chosen | "the answers treat all it could tell apart alike" |
| any, not due | else | "this title has no tracks it could tell apart" |

- [ ] **Step 1: Write the failing tests** in `keep/passes.rs`:
  - `every_answer_and_every_title_shape_gives_the_cell_written_here`: the cells stand in the test as literal tables.
    Sound: the 16 combinations of `sound_tracks`, `commentaries`, `sound_for_blind` and `same_track_twice`. "Alike" is
    the same format, bytes and frames, or a missing count; R is the main track, open and `Own` unless said:

    | Shape | Levels | Checksums | Menu map |
    |---|---|---|---|
    | R alone; R and its simpler copy, alike | never | never | never |
    | R, one open; the same, alike | L | never; C | M |
    | R, one settled, alike | never | C | M |
    | R, one without a language; R, one out, alike; no R, two without a language | never | never | M |
    | R `Other`, one without a language | never | never | always |
    | R `LeftOut`, one open | always | never | always |
    | R `LeftOut`, one settled; R `LeftOut`, one without a language | never | never | always |

    For the trial's "no" (KP4-R11) the levels are never due for R and one open in a third language, nor for R `LeftOut`;
    L holds for one in R's language, in English or in the film's own.
    Subtitles: the 24 combinations of `subtitles_for_deaf`, `foreign_parts`, `special_subtitles`, `further_subtitles`. T
    for a full track beside a full one, a short one, the forced-only one made from it, or one without a language. Never
    for one track, for two of which MakeMKV removed one, or where English is not chosen.
  - `the_second_row_is_a_reference_in_a_language_left_out`: a Spanish film, `List([deu])`, all else kept, a Spanish and
    two German tracks: the Spanish one against both. Without it: not due.
  - `an_unknown_own_language_is_measured_in_doubt`: a German track (1), a Spanish one (2), all else kept: `List([deu])`
    gives `LeftOut` and `(2, [1])`, `List([own])` and `Every` no levels; `List([own])` without commentaries `(1, [2])`.
  - `what_the_title_says_of_each_track`: a marked commentary, a track the user dropped, one they kept, a simpler copy.
  - `events_from_the_file_s_counts`: PGS with 2001 frames 1001, VobSub and closed captions with 900 frames 900, none
    None; `counts_are_read_from_mkvmerge_s_properties`: `"1234"`, `1234`, `""` and an absent key.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline keep::passes`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `TitleFacts::read` asks `decide_audio` for the marks, with these answers but `sound_tracks:
  Every`, and without checksums, verdicts and menu; while the own language is unknown also with every language. A kept
  track without a `kind` is `Open` or `NoLanguage`; one with a `kind`, or with the user's "keep", is `Settled`; one
  dropped as `UnwantedLanguage` is `NotChosen`; a simpler copy is `Simpler`; every other is `Out`. The candidates are
  the other `Open` ones: a verdict on a marked track is not read (plan 1). PASS. **Commit** `core: which passes a title
  needs`.

### Task 3: The file's own counts where nothing was measured

**Files.** Modify `crates/core/src/tracks/subtitle.rs` (30, `events_of` 637, `decide_subtitles` 713), its
`tests/choices.rs`, `crates/core/src/subtitle/labels/row14.rs` and `crates/dev/src/cmd/decide.rs`. **Interfaces.**
Produces `SubtitleFacts.counts: BTreeMap<u32, Option<usize>>`, by scan stream: `counted_events` of each subtitle track
of the file, None when the file does not say. Empty with `before_choices` (KP4-R3) and, until Task 5 fills the second,
in the two literals `row14.rs` 547 and `decide.rs` 1059. `decided_by` is "count" for a name by count.

- [ ] **Step 1: Write the failing tests**, with chosen answers:
  - `counts_say_what_is_full_and_short_where_nothing_was_measured`: every kind kept, no `events`, counts 1000, 1300 and
    40: "English", "English (SDH)", "English (Forced)", no review.
  - `full_tracks_without_times_are_one_dialogue`: counts 1000, 1100, 1300: `Regular`, `Further`, `Sdh`. 1000 and None:
    `Regular`, `Further`. None twice: the first is `Regular`.
  - `a_track_without_a_count_is_never_called_empty`: in `counts` with None and without `events`: no `NoEvents`, for each
    of Task 2's 24 combinations. A count of 0 is `NoEvents`. 12 measured starts beside a count of 900: a short track.
  - `counts_only_name_a_track_in_another_language`: German chosen, no mark, counts 1000, 1300 and 40: "German", "German
    (SDH)", "German (Forced)", all kept under every answer. Three full ones, or one without a count: "German".
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline tracks::subtitle`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** A stream's count is its measured events, else its counted ones. One in `counts` with None
  and not measured is full. When a full track has no measured times, no pair is compared and KP4-R4 holds. Run again:
  PASS, today's tests unchanged. **Commit** `core: the file's counts say which subtitles are full`.

### Task 4: The levels alone

**Files.** Modify `crates/core/src/audio/pass.rs` (beside `graph` 247, `ffmpeg_args` 300), `audio/rule.rs` (`results`
548), `crates/fake-tools/tests/layer2.rs`, `.github/workflows/ffmpeg.yml` 185 to 196. **Interfaces.** `graph` cannot
serve: it opens a branch for the compact copy on every sound stream. Produces:
```rust
// audio/pass.rs: `graph`'s level branches alone. Only `main` and `cands` are decoded, and `proxy` is empty.
pub fn level_graph(streams: &[PassStream], main: i64, cands: &[i64], layouts: &Layouts) -> Graph;
/// Each series of `level_graph` to a null output; `hashes` adds `streamhash.txt` over those streams, copied.
pub fn level_args(file: &str, graph: &Graph, hashes: Option<&[PassStream]>) -> Vec<String>;
// audio/rule.rs: what the rule may read of a level folder; `md5`: whether checksums count
pub struct Only { pub main: i64, pub cands: Vec<i64>, pub md5: bool }
/// `results`, given only what `only` names; None is `results`. Err `OTHER_MAIN` when the folder's main is another one.
pub fn results_of(tree: &dyn Tree, folder: &PathKey, rule: &Rule, consts: &Constants, analyse_fn: &mut dyn AnalyseFn,
                  only: Option<&Only>) -> Result<FolderResults, String>;
pub const OTHER_MAIN: &str = "measured against another track than the one asked for";
```

- [ ] **Step 1: Write the failing tests:**
  - `the_level_graph_decodes_only_the_asked_streams`: four streams, main 1 with a centre channel, candidate 3: the text
    names `[0:1]` and `[0:3]` only, with `graph`'s chains for `main-mix`, `main-fc` and `cand-3`, and no `peak-`.
  - `the_level_arguments_write_checksums_only_when_asked`: None: neither `streamhash` nor `flac`. Some: one `-map 0:<n>`
    for every sound stream, then `-c copy -f streamhash -hash md5 streamhash.txt`.
  - `the_rule_reads_only_the_asked_candidates`: candidates 2, 3 and 4, `cands: [3]`: one result, that of a folder made
    with 3 alone. With `md5: false` none is `Duplicate`. Another `main`: Err `OTHER_MAIN`.
  - In `layer2.rs`, `the_level_pass_alone_writes_the_same_series_as_the_whole_pass`: over `lavfi_mkv`'s file, byte for
    byte. `ffmpeg.yml` counts seven of these tests, not six, in the comment, the `grep` and the message.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline audio::`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `only` is applied to the manifest right after `read_manifest`, before anything is judged.
- [ ] **Step 4: Run** the same command, then `CARGO test -p fake-tools --locked --offline --test layer2 level_pass` with
  `LAZYMKV_TEST_FFMPEG` and `LAZYMKV_TEST_FFPROBE` naming the Mac's programs. Expected: PASS. **Commit** `core: a level
  pass without the compact copy, and a rule that reads what it is given`.

### Task 5: `passes.json`, and a decision that reads only what was due

**Files.** Create `crates/dev/src/cmd/passes.rs`; modify `crates/core/src/keep/passes.rs`, `decision.rs`
(`DecisionInputs`, `decide`), `review.rs` (`Note` 177), `crates/dev/src/cmd/mod.rs`, `decide.rs` (`DecideDoc` 182,
`DecideInputs` 373, `read_decide_inputs` 435, `audio_section`, `subtitle_section`, `decision_section` 971),
`crates/engine/src/file_phase.rs` (`engine_decide_inputs` 364, `read_back_inputs` 438). **Interfaces.** Produces:
```rust
// core: keep/passes.rs, serde, unknown keys refused
pub const PASSES_FILE: &str = "passes.json"; pub const PASSES_FORM: &str = "lazymkv passes v1";
pub struct Entry { pub due: bool, pub why: String }
/// `main` and `candidates` are the file's own track numbers, left out when the levels are not due.
pub struct LevelsEntry { pub due: bool, pub why: String, pub main: Option<i64>, pub candidates: Vec<i64> }
pub struct PassesFile { pub form: String, pub levels: LevelsEntry, pub checksums: Entry, pub subtitles: Entry,
                        pub menu_map: Entry }
impl PassesFile {
    /// `track`: the file's own number of a scan stream. Plan 5, before there is a file, gives the scan's number.
    pub fn of(answers: &Answers, facts: &TitleFacts, track: &dyn Fn(u32) -> i64) -> PassesFile;
    /// Enough was measured for `now`: the same main track, no further candidate, no pass due only there. Not the menu.
    pub fn covers(&self, now: &PassesFile) -> bool;
}
// core: decision.rs, `DecisionInputs`: the due passes without a result (KP4-R7); empty in the four literals of today
pub missing: Vec<Pass>,
// dev: cmd/passes.rs
pub fn read_passes(tree: &dyn Tree, label_dir: &PathKey) -> Result<Option<PassesFile>, String>;
pub fn title_passes(inputs: &DecideInputs) -> Result<Option<PassesFile>, String>;  // None with `before_choices`
/// The facts without those of a pass that is not due in `now`; without `now`, all of them.
pub fn due_facts(facts: FileFacts, now: Option<&PassesFile>) -> FileFacts;
/// The decision document's last key, `passes`; absent with `before_choices`.
pub struct PassWords { pub levels: String, pub checksums: String, pub subtitles: String }
```

`DecideInputs` gains `measured: Result<Option<PassesFile>, String>`, what `read_passes` gives, and `now:
Option<PassesFile>`, what `title_passes` gives for the plan it holds. All three of its builders fill both, then make the
`audio` and `subtitles` sections with `now`, so a replay equals the engine's document (R-B1). What is read follows
`now`. **Missing** is a pass that is due in `now` and either not covered by `measured` or without results: no level
folder with that main track and all candidates; a sound track without a checksum; no `subs/index.json`. An Err covers
nothing. Without the file, as in a recording, what is there counts. `decide` raises KP4-R7's reason and the note:

- "the sound levels were not measured for these tracks, so a commentary could pass for the movie's sound"
- "the sound tracks were not compared, so one of them could be there twice"
- "the subtitles were not timed and read, so only their number of lines says what they are"

`PassWords` says "ran", "skipped: nothing it finds can change what is kept", "due, but not measured: asked about
instead", or, when a pass is not due and its files are there, "ran for the tuning evidence only, not read". But for
"ran" the sections hold their `Skipped` form with these words. For a file that does not match (KP4-R8) the first three
passes are not due, `why` "the file's tracks do not match the disc's listing".

- [ ] **Step 1: Write the failing tests** (the first two in `core`):
  - `an_older_measure_covers_a_smaller_question`: `[2, 3]` cover `[3]`, not `[4]` nor another main track, as when
    TheDiscDB's late answer calls the old one a commentary.
  - `a_missing_pass_is_a_question_and_a_note`: each pass alone in `missing`: its reason, its sentence, held.
  - `today_s_answers_read_everything`: a made-up folder with level series, checksums and subtitle times,
    `before_choices`: the document is byte for byte as before this task, and `counts` is empty.
  - `a_result_measured_for_the_evidence_is_not_read`: that folder with every kind kept and a file that calls nothing
    due: nothing of them in `FactsSummary`, no review from them, three times the last words, `counts` filled. With
    candidates 2 and 3 measured and only 3 asked for: one verdict.
  - `a_due_pass_without_a_result_is_asked_about`: commentaries left out, the level folder taken away:
    `[AudioReferenceUnclear]`; no `subs/index.json`: `[SubtitleAmbiguous]`; a `passes.json` that does not read: both,
    and no Err. Without `passes.json` and with all results: neither.
  - `a_film_named_in_review_is_measured_or_asked_about`: `List([deu])`, all else kept, a German track (1), a Spanish one
    (2). Measured while nobody knew the film: 1 against 2. The user names a Spanish film: with a commentary's levels on
    1 `[NoWantedAudio]`, with a dub's nothing. If the film was first taken for a German one, nothing was measured:
    `[AudioReferenceUnclear]` and "due, but not measured: asked about instead"; after "keep" for 1 no reason.
  - `the_passes_of_a_title_come_from_its_file_and_answers`: a second English track, commentaries left out: levels due,
    with the file's track numbers, not the scan's. `a_file_that_does_not_match_the_listing_measures_nothing`.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-dev --locked --offline cmd::passes`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** The half of `decision_section` that gathers a title's facts becomes `fn gathered(inputs,
  plan, doc) -> Result<Gathered, String>`, which `title_passes` and Task 8 use too.
- [ ] **Step 4: Run** the same command, `CARGO test -p lazymkv-dev --locked --offline cmd::decide` and `CARGO test -p
  lazymkv-core --locked --offline -- keep::passes decision`: PASS. **Commit** `decide: read only due passes`.

### Task 6: The engine runs what is due

**Files.** Create `crates/engine/src/passes.rs` and the five scenarios; modify `crates/engine/src/steps.rs`
(`extract_subtitle_evidence` 2871), `step10a.rs` (`PassInputs` 58, `run_pass` 179), `staged.rs` (`staged_state` 134),
`selftest.rs` (978, 1067), `crates/fake-tools/tests/engine_file_phase.rs`, `engine_restart.rs`, `engine_ipc.rs`.
**Interfaces.** Produces, in `engine::passes`:
```rust
pub(crate) enum AudioRun {  // what step 10a does for one title
    Nothing, NoAudio,                                     // NoAudio, as today: an empty streamhash.txt
    Evidence { asked: Option<(i64, Vec<i64>)> },          // as today, with the asked main track and candidates (KP4-R6)
    Levels { main: i64, cands: Vec<i64>, hashes: bool },  // the job folder only
    Hashes { staged: bool },                              // staged: into the staged folder too, as today
}
pub(crate) struct Runs { pub step10: bool, pub audio: AudioRun }
/// `today`: whether step 10 runs by `needs_step10`. `audio`: the title has a sound track. Plan 5's `passes_to_come` is
/// the second user: before `passes.json` is there it gives a `PassesFile::of` over the scan's facts.
pub(crate) fn runs(passes: Option<&PassesFile>, evidence: bool, audio: bool, today: bool) -> Runs;
```

`staged_state(tuning: &Path, label_dir: &Path, runs: &Runs) -> Staged` takes `Runs` in place of the setting:

| `passes.json` | Evidence | `step10` | `audio`, and its marker, written last |
|---|---|---|---|
| none | on | `today` | `Evidence { asked: None }`: the staged level folder's `audio-proxy.json`, as today |
| none | off | `today` | `Hashes { staged: true }`: the staged `streamhash.txt`, as today |
| there | on | `today` | `Evidence`, `asked` when the levels are due: as today |
| there | off | due | levels due: `Levels`, `hashes` when the checksums are: the job folder's level folder with `manifest.txt` |
| there | off | due | only the checksums due: `Hashes { staged: false }`: the job folder's `<key>/streamhash.txt`; neither due: `Nothing`, no marker |

A title without a sound track is `NoAudio` in the first three rows, else `Nothing`. `step10`'s marker stays the staged
`subs-ocr/summary.json`. The level folder of `Levels`, `<key>/audio-levels-20ms-<main>-<cands>/`, holds `streams.json`,
the series (`main-mix.txt`, `main-fc.txt` for a centre channel, a `cand-<n>.txt` each), `graph.txt`, `command.txt`,
`ffmpeg.txt`, `ffprobe.txt`, `streamhash.txt` when `hashes`, and `manifest.txt`, copied last.

`staged_state` finds that folder by the name `level_folder` gives for the file's main track and candidates. It asks for
the staged folder only where a marker is there (`step10`, `Evidence`, `NoAudio`, `Hashes { staged: true }`); a missing
one is then `Absent` and all is measured again, as today. Elsewhere, the normal case with the evidence off, its absence
says nothing: the marker in the job folder gives `Complete`, else `Incomplete` when `unit_outputs_left` holds, or
`Absent`. With no marker to expect it is `Complete`.

- [ ] **Step 1: Write the failing tests** in `engine_file_phase.rs`, evidence off, today's answers unless said:
  - In `engine::passes`, `what_runs_follows_the_table`: each row above, with and without a sound track.
  - `one_sound_track_is_not_measured`: `movie-direct`: no spawn with `-/filter_complex` or `streamhash`; four lines.
  - `the_levels_alone_go_into_the_job_folder`: `-two-audio`: exactly the files above but `streamhash.txt`; nothing
    staged; track 2's verdict and "ran" in `decide.json`.
  - `checksums_run_with_the_levels_or_alone`: `-two-audio-alike`: one decode, with `streamhash.txt`; with commentaries
    kept only the checksum pass. With every kind kept and two subtitle tracks: no `ffmpeg`, no extraction, no reader.
  - `the_evidence_setting_changes_no_decision`: each of the five scenarios, on and off, also with every kind kept: same
    tracks, names and reviews. `-marked-first`, on: the level folder is `audio-levels-20ms-2-1-3`, one verdict, on 3.
  - `a_job_with_nothing_to_measure_asks_for_no_tool`: `ffmpeg` missing, `movie-direct`: filed.
    `a_missing_ffmpeg_waits_as_tool_missing` moves to `-two-audio`.
  - `a_film_named_while_the_job_waits_gets_the_passes_it_needs`: `-three-audio`, only the film's own language chosen,
    until it waits in `AwaitingLookup`: 2 and 3 against 1. Named a French film: 3 against 2, measured.
    `a_later_name_that_asks_no_more_measures_nothing_again`: named an English film: the measured entries stay.
    `a_passes_json_that_does_not_read_measures_again`.
  - In `engine_restart.rs`: `a_restart_follows_passes_json_not_the_setting`: the levels alone, no staged folder: nothing
    runs again. `a_stop_in_the_level_pass_measures_again`: a level folder without `manifest.txt` is made anew.
    `a_job_from_before_the_update_goes_on_as_it_began`: settings without `keep`: today's runs, no `passes.json`.
  - In `selftest.rs`: `an_unset_tuning_root_passes_while_the_evidence_is_off`: "tuning_root is not set; it is only
    needed while keep_tuning_evidence is on". With it on: fails as today.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_file_phase`. Expected: FAIL.
- [ ] **Step 3: Implement.** The step fixes the passes of all its titles, then asks for tools, then runs. For each title
  it always makes the table, by `title_passes` over `engine_decide_inputs` with Probe's probe and the plan Decide would
  use: `refreshed_plan` while `lookup_pending`, the job's own when that fails. Then, by the file there:
  - It covers the table: its entries for the levels, the checksums and the subtitles stay, also when the new ones are
    smaller, and only `menu_map` is written anew. Runs and markers go by these entries, so nothing is measured again.
  - It does not, or `read_passes` gives Err: `clear_incomplete`, which never deletes the file itself, then the new table
    is written and measured. An Err has the line "`<key>: passes.json does not read, so this title is measured again:
    <reason>`"; in Decide it raises the questions of Task 5.

  `write_atomic` writes the file. `job.log` gets four lines, one for each pass: "`<key>: <name>: due: <why>`" or "`..
  skipped: <why>`". `step10` needs `ffprobe`, `mkvmerge` and the reader; sound needs `ffmpeg`, `Evidence` both.
- [ ] **Step 4: Make today's tests fit.** Those that expect a sound pass for one track move to `-two-audio` or turn the
  evidence on; the report lists each. No assertion is weakened.
- [ ] **Step 5: Run** the same command, then the test files `engine_tuning`, `engine_restart`, `engine_ipc`. Expected:
  PASS. **Commit** `engine: measure only what can change what is kept`.

### Task 7: The menu map, only when it can change something

**Files.** Modify `crates/engine/src/menu_map.rs` (`profile` 267, `make_with` 326), `steps.rs` (`make_menu_map` 2973),
`crates/core/src/keep/passes.rs`, `review.rs` (`Note::MenuMapNotNeeded` after `MenuMapNotUsed`); the test
`engine_menu_map.rs`. The runner, its job plan and the choices it checks stay (KP4-R12). **Interfaces.** Produces:
```rust
// core: keep/passes.rs. `first_language` and `first_subtitles` by `lang::norm_lang`; "eng" for "none" and for an
// unknown own language
pub fn menu_languages(answers: &Answers, work: &Wanted) -> (String, String);
// engine: menu_map.rs; `make_for_job` takes `wanted: Option<&MapWanted>` after `settings` and returns `MapNotes`
pub struct MapWanted { pub audio_lang: String, pub pg_lang: String }
pub struct MapNotes { pub not_used: NoteChange, pub not_needed: NoteChange }
```

- [ ] **Step 1: Write the failing tests:**
  - `a_map_that_can_change_nothing_starts_no_agent`: agent mode on, `-two-audio`, every kind and track kept: no runner,
    no mark, the one line "`menu map: not made: nothing in the disc's menu can change what you keep`", the note
    `menu_map_not_needed` with that line in the job's status, no `menu_map_not_used`. The same with one sound track.
  - `one_title_that_needs_it_is_enough`: the runner starts. `a_run_that_was_started_is_still_brought_in`: a mark in
    state `started`, nothing due. `a_job_from_before_the_update_makes_its_map_as_before`: `eng` three times.
  - `the_player_gets_the_first_languages_and_an_english_menu`: a French film, `first_language: own`, `first_subtitles:
    "none"`: the job plan's profile is `menu_lang` eng, `audio_lang` fra, `pg_lang` eng; `"deu"` gives deu.
- [ ] **Step 2: Run** `CARGO test -p fake-tools --locked --offline --test engine_menu_map`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `make_menu_map` builds `MapWanted` when any title's `menu_map` is due, and with `eng` twice
  for `before_choices`. The gate stands in `make_with` after the mark's block. Today's tests use `-two-audio`.
- [ ] **Step 4: Run** the same command. Expected: PASS. **Commit** `agent mode: no menu map without a use`.

### Task 8: The proof that a skip is safe

**Files.** Create `crates/core/src/keep/passes/proof.rs` (tests only); modify `crates/dev/src/cmd/passes.rs` (one test).
Sound and subtitles are decided apart, so their answers are not multiplied. Sound: 6 lists of languages (every one; own;
English; own and English; own and another; that one alone) times Task 2's 16 combinations: 96. Subtitles: every
language, none, English, own, times Task 2's 24: 96.

Each case is decided with all facts and with only the due ones. The kept tracks, their order, names, kinds, default and
forced flags, and the reviews must be equal. In two cases, the price of KO-5, only the set of kept tracks and the
reviews: the menu names a track while no map is due (KP4-R13); two English tracks while every kind is kept (KP4-R4).

- [ ] **Step 1: Write the test for CI,** `taking_away_what_is_not_due_changes_nothing`, on made-up titles.
  - Sound: eight titles of at most six tracks: three English films, three Spanish ones, two whose own language nobody
    knows. Between them: the own track, a dub, a third language, a marked and an unmarked commentary, a track without a
    language, a simpler copy, two tracks of equal size. What is found, for each title:
    - Levels, against the table's main track: none; all `Keep`; one candidate with each of `Commentary`
      (`CommentaryCrossLanguage` where the languages differ), `ReferenceUnclear`, `NoteCommentary` and `AdPattern`, the
      others `Keep`; the veto, with `ReferenceUnclear` on all; all `Keep` against another main track. So a veto or
      another main track always comes with a verdict, as in `content_verdicts`.
    - The menu: silent; one unmarked track called a commentary or a description; the main track and one more called
      commentaries. Play's track is the first unmarked one. It never names the only sound track (KP4-R13).
    - The two equal tracks are one track or not.
    - The user's word: none; "keep", "commentary" or "drop" on the second unmarked track.

    Without the user's word the first three are multiplied; with one, only one of them speaks. The test counts its pairs
    of decisions, prints the number and fails above 400,000, which is about 500 for each title and answer.
  - Subtitles: one full track; two with the same, other and in-between times; three; and a full one beside a short one,
    its forced-only one, a director's comment, a DVD's captions, one without a language. Each with texts that agree or
    not, with and without counts, with the user's words on the second track: at most 20,000 pairs.
- [ ] **Step 2: Run** `CARGO test -p lazymkv-core --locked --offline keep::passes::proof`: PASS. A case that differs is
  a fault of the table or of a rule and is fixed there.
- [ ] **Step 3: Write the test for the Mac,** `recorded_titles_decide_the_same_without_what_is_not_due`, in
  `cmd/passes.rs`: for every recorded title with a `mkvmerge.json` and a rip or extract summary, and for each of the 96
  and 96 answers, the decision from `gathered` with everything and with `due_facts` and `results_of` over
  `title_passes`, compared as above; `missing` stays empty on both sides, since old recordings lack some passes. Where
  the asked main track is not the recorded one, the sound of that pair is left out and counted. A level folder's results
  are computed once for each main track, candidates and `md5`. It asserts no difference and prints one line: titles,
  those with level series, pairs, pairs left out, differences, and for how many titles the owner's answers call step 10,
  the levels and the checksums due. A failure names a title by its place in the list, never by its slug. Without the
  evidence clone it calls `skip`, as `recorded_scans.rs` does.
- [ ] **Step 4: Run it on the Mac** (question 2): `LAZYMKV_EVIDENCE=<the clone> CARGO test -p lazymkv-dev --locked
  --offline recorded_titles_decide -- --nocapture`. Expected: PASS with 0 differences. The counts go to the ledger
  beside the design's: of its 13 film files, step 10 due for 7 and the checksums for 3. Another number is explained.
  **Commit** `test: a skipped pass never changes what is kept or asked`.

### Task 9: The review, the documents, the close (controller)

- [ ] **Step 1: The whole-branch review:** one fresh reviewer on opus; one fix wave, reviewed too.
- [ ] **Step 2: The notes:** a part "Skipped passes" in `docs/phase5/what-to-keep.md`: what runs when, `passes.json`, a
  job folder with the evidence off, a missing pass, the trial's result, the proof's counts, the rulings.
- [ ] **Step 3: The spec.** 6.4 steps 10 and 10a and part 7: the passes, their file, measuring apart from keeping. D16,
  D19 and P3: the reading runs only where it is due. 8.6 and 8.7: only due passes are read, and the file's counts. 17
  row 13 gets the trial as an observation; a dub counts there only once a person has listened to it (D23).
- [ ] **Step 4: The agent design,** each dated: AM-3 (a role drops a track only when the answers leave its kind out),
  8.8 (the player's languages), 9 (no agent without a use). The design's 10.1 where it still differs.
- [ ] **Step 5: The problem report.** Its table, if merged, gets rows for `passes.json` (shown whole: track numbers and
  fixed words), the key `passes` of `decide.json` and the two new notes. If not, a line in the side notes says so.
  **Commit** `docs: passes that can change nothing are skipped`.
- [ ] **Step 6:** Delete the `target` folder. **Stop for the owner:** the word to push the branch and open the draft
  pull request. Report the trial's result and every KP4-E ruling.
- [ ] **Step 7: Read CI** on the pushed head, `ffmpeg.yml` with its seven tests included, and fix what it finds; a new
  push is asked for again. Then ask to mark the pull request ready. The merge is the owner's.

## Not in this plan

- Any question or setting: plan 3. Expected times and progress: plan 5, which calls `engine::passes::runs`.
- The levels of a held `tv_unmapped` job (PU-18, phase 7). A real disc with the evidence off (the design, part 13).
